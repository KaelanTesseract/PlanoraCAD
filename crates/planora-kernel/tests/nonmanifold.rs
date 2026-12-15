//! Nicht-mannigfaltige Kanten und Ecken: Prüfung und Schalen-Zusammenhang (TP 5a, Task 1).
//!
//! Die Körper werden direkt als `Solid` zusammengesetzt (ohne Boolean): Ecken gleicher Lage und
//! Kanten zwischen denselben Ecken werden verschweißt.

use planora_kernel::topology::{connected_shells, nonmanifold_edges, nonmanifold_vertices};
use planora_kernel::*;
use planora_math::*;
use std::collections::HashMap;

fn k() -> AnalyticKernel {
    AnalyticKernel::default()
}

fn cube(size: f64) -> Solid {
    k().make_box(DVec3::splat(size)).unwrap()
}

fn moved(s: &Solid, v: DVec3) -> Solid {
    k().transform(s, &DMat4::from_translation(v)).unwrap()
}

/// Setzt die Teile zu einem `Solid` zusammen. Ecken mit gleicher Lage werden eine Ecke, Kanten
/// zwischen denselben Ecken eine Kante. Jede Fläche bekommt die Marke `(Teil + 1, "f<i>")`.
/// Schalen: [`connected_shells`].
fn glue(parts: &[Solid]) -> Solid {
    let mut out = Solid::new();
    let mut verts: Vec<Id<Vertex>> = Vec::new();
    let mut edge_of: HashMap<(usize, usize), Id<Edge>> = HashMap::new();
    for (pi, part) in parts.iter().enumerate() {
        let mut vmap: HashMap<Id<Vertex>, Id<Vertex>> = HashMap::new();
        for (vid, v) in part.vertices.iter() {
            let found = verts
                .iter()
                .copied()
                .find(|&w| out.vertices[w].point.distance(v.point) < 1e-9);
            let w = found.unwrap_or_else(|| {
                let w = out.add_vertex(v.point);
                verts.push(w);
                w
            });
            vmap.insert(vid, w);
        }
        // Je Kante des Teils: Kante im Ergebnis und ob sie gleich herum läuft.
        let mut emap: HashMap<Id<Edge>, (Id<Edge>, bool)> = HashMap::new();
        for (eid, e) in part.edges.iter() {
            let (s, t) = (vmap[&e.start], vmap[&e.end]);
            if let Some(&o) = edge_of.get(&(s.index(), t.index())) {
                emap.insert(eid, (o, true));
            } else if let Some(&o) = edge_of.get(&(t.index(), s.index())) {
                emap.insert(eid, (o, false));
            } else {
                let o = out.add_edge(e.curve.clone(), e.t0, e.t1, s, t);
                edge_of.insert((s.index(), t.index()), o);
                emap.insert(eid, (o, true));
            }
        }
        let map_loop = |lp: &Loop| Loop {
            half_edges: lp
                .half_edges
                .iter()
                .map(|he| {
                    let (edge, same) = emap[&he.edge];
                    HalfEdge {
                        edge,
                        forward: he.forward == same,
                    }
                })
                .collect(),
        };
        for (fi, (_, f)) in part.faces.iter().enumerate() {
            out.add_face(Face {
                surface: f.surface.clone(),
                same_sense: f.same_sense,
                outer: map_loop(&f.outer),
                inner: f.inner.iter().map(map_loop).collect(),
                patch: f.patch,
                tag: Some(FaceTag {
                    origin: pi as u64 + 1,
                    role: format!("f{fi}"),
                }),
            });
        }
    }
    out.shells = connected_shells(&out);
    out
}

/// Zwei 10-mm-Würfel, die sich die senkrechte Kante x = y = 10 teilen.
fn edge_sharing_cubes() -> Solid {
    glue(&[cube(10.0), moved(&cube(10.0), DVec3::new(10.0, 10.0, 0.0))])
}

/// Zwei 10-mm-Würfel, die sich die Ecke (10, 10, 10) teilen.
fn corner_sharing_cubes() -> Solid {
    glue(&[cube(10.0), moved(&cube(10.0), DVec3::splat(10.0))])
}

/// Dasselbe `Solid` ohne die Fläche `skip` (Schalen neu).
fn without_face(s: &Solid, skip: Id<Face>) -> Solid {
    let mut out = s.clone();
    out.faces = Arena::new();
    for (fid, f) in s.faces.iter() {
        if fid != skip {
            out.add_face(f.clone());
        }
    }
    out.shells = connected_shells(&out);
    out
}

/// Die Flächen, die die Kante `e` benutzen (mit Wiederholung).
fn faces_using(s: &Solid, e: Id<Edge>) -> Vec<Id<Face>> {
    let mut out = Vec::new();
    for (fid, f) in s.faces.iter() {
        for lp in std::iter::once(&f.outer).chain(f.inner.iter()) {
            for he in &lp.half_edges {
                if he.edge == e {
                    out.push(fid);
                }
            }
        }
    }
    out
}

/// Die einzige Klemmkante des Körpers mit den Kanten zweier Würfel.
fn pinch_edge(s: &Solid) -> Id<Edge> {
    let nm = nonmanifold_edges(s);
    assert_eq!(nm.len(), 1);
    nm[0]
}

#[test]
fn edge_sharing_cubes_validate() {
    let s = edge_sharing_cubes();
    let r = validate(&s).unwrap();
    assert_eq!(r.nonmanifold_edges, 1);
    assert_eq!(r.nonmanifold_vertices, 0);
    assert_eq!((r.faces, r.edges, r.vertices), (12, 23, 14));
    assert_eq!(r.genus, 0);
    assert_eq!(s.shells.len(), 1);
    assert_eq!(faces_using(&s, pinch_edge(&s)).len(), 4);
}

#[test]
fn corner_sharing_cubes_validate() {
    let s = corner_sharing_cubes();
    let r = validate(&s).unwrap();
    assert_eq!((r.faces, r.edges, r.vertices), (12, 24, 15));
    assert_eq!(r.nonmanifold_edges, 0);
    assert_eq!(r.nonmanifold_vertices, 1);
    assert_eq!(r.genus, 0);
    assert_eq!(s.shells.len(), 1);
    assert!(nonmanifold_edges(&s).is_empty());
    assert_eq!(nonmanifold_vertices(&s).len(), 1);
}

#[test]
fn odd_edge_use_is_still_an_error() {
    let s = edge_sharing_cubes();
    let e = pinch_edge(&s);
    // Eine Fläche des zweiten Würfels an der Klemmkante fehlt.
    let skip = *faces_using(&s, e)
        .iter()
        .find(|&&f| s.faces[f].tag.as_ref().unwrap().origin == 2)
        .unwrap();
    let open = without_face(&s, skip);
    assert_eq!(faces_using(&open, e).len(), 3);
    // Gemeldet wird eine wirklich ungerade benutzte Kante mit ihrer echten Zahl.
    match validate(&open) {
        Err(ValidationError::EdgeUseCount(k, n)) => {
            assert_eq!(n % 2, 1);
            assert_eq!(faces_using(&open, Id::from_index(k)).len(), n);
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn unbalanced_edge_is_still_an_error() {
    let mut s = edge_sharing_cubes();
    let e = pinch_edge(&s);
    let flip = *faces_using(&s, e)
        .iter()
        .find(|&&f| s.faces[f].tag.as_ref().unwrap().origin == 2)
        .unwrap();
    let f = &mut s.faces[flip];
    f.same_sense = !f.same_sense;
    f.outer = f.outer.reversed();
    assert!(
        matches!(validate(&s), Err(ValidationError::EdgeOrientation(_))),
        "{:?}",
        validate(&s)
    );
}

#[test]
fn disjoint_cubes_in_one_shell_are_still_an_error() {
    let mut s = glue(&[cube(10.0), moved(&cube(10.0), DVec3::new(30.0, 0.0, 0.0))]);
    assert_eq!(s.shells.len(), 2);
    assert!(validate(&s).is_ok());
    s.seal();
    assert!(
        matches!(
            validate(&s),
            Err(ValidationError::InvalidEulerCharacteristic(_))
        ),
        "{:?}",
        validate(&s)
    );
}

#[test]
fn corner_sharing_cubes_in_one_sealed_shell_validate() {
    let mut s = corner_sharing_cubes();
    s.seal();
    assert!(validate(&s).is_ok());
}

#[test]
fn cavity_stays_its_own_shell() {
    let outer = cube(30.0);
    let cavity = moved(&cube(10.0), DVec3::splat(10.0)).turned_inside_out();
    let s = glue(&[outer, cavity]);
    assert_eq!(s.shells.len(), 2);
    let r = validate(&s).unwrap();
    assert_eq!(r.genus, 0);
    assert_eq!((r.nonmanifold_edges, r.nonmanifold_vertices), (0, 0));

    // Über das Boolean (Nähen): ebenfalls zwei Schalen wie bisher.
    let hollow = k()
        .boolean(
            &cube(30.0),
            &moved(&cube(10.0), DVec3::splat(10.0)),
            BoolOp::Difference,
        )
        .unwrap();
    assert_eq!(hollow.shells.len(), 2);
    assert!(validate(&hollow).is_ok());
}

#[test]
fn edges_between_finds_both_wedges() {
    let s = edge_sharing_cubes();
    let e = pinch_edge(&s);
    let faces = faces_using(&s, e);
    let tag = |f: Id<Face>| s.faces[f].tag.clone().unwrap();
    for origin in [1, 2] {
        let wedge: Vec<FaceTag> = faces
            .iter()
            .map(|&f| tag(f))
            .filter(|t| t.origin == origin)
            .collect();
        assert_eq!(wedge.len(), 2);
        let (t1, t2) = (wedge[0].clone(), wedge[1].clone());
        let found = s.edges_between(|t| *t == t1, |t| *t == t2);
        assert_eq!(found, vec![e], "Keil {origin}");
    }
}

#[test]
fn edge_wedges_pair_the_faces_of_each_cube() {
    let s = edge_sharing_cubes();
    let e = pinch_edge(&s);
    let uses = planora_kernel::topology::edge_uses(&s)[e.index()].clone();
    let wedges = planora_kernel::topology::edge_wedges(&s, e, &uses).unwrap();
    assert_eq!(wedges.len(), 2);
    for [a, b] in wedges {
        let origin = |k: usize| s.faces[uses[k].0].tag.as_ref().unwrap().origin;
        assert_eq!(origin(a), origin(b));
    }
}

/// Vier Würfel im Ring, je zwei benachbarte Kante an Kante: vier Klemmkanten, eine Schale, kein
/// Henkel (die Keile werden nach ihrer Lage aufgeschnitten, nicht kreuzweise).
#[test]
fn ring_of_edge_touching_cubes_has_no_handle() {
    let s = glue(&[
        cube(10.0),
        moved(&cube(10.0), DVec3::new(10.0, 10.0, 0.0)),
        moved(&cube(10.0), DVec3::new(20.0, 0.0, 0.0)),
        moved(&cube(10.0), DVec3::new(10.0, -10.0, 0.0)),
    ]);
    assert_eq!(s.shells.len(), 1);
    let r = validate(&s).unwrap();
    assert_eq!((r.faces, r.edges, r.vertices), (24, 44, 24));
    assert_eq!((r.nonmanifold_edges, r.nonmanifold_vertices), (4, 0));
    assert_eq!(r.genus, 0);
}

/// Drei Würfel, deren drei Klemmkanten in einer Ecke zusammenlaufen: gültig, die Ecke ist über
/// die Klemmkanten verbunden und zählt nicht als Klemmecke.
#[test]
fn three_pinch_edges_meeting_in_a_corner_validate() {
    let s = glue(&[
        cube(10.0),
        moved(&cube(10.0), DVec3::new(10.0, 10.0, 0.0)),
        moved(&cube(10.0), DVec3::new(10.0, 0.0, 10.0)),
    ]);
    assert_eq!(s.shells.len(), 1);
    let r = validate(&s).unwrap();
    assert_eq!((r.faces, r.edges, r.vertices), (18, 33, 19));
    assert_eq!((r.nonmanifold_edges, r.nonmanifold_vertices), (3, 0));
    assert_eq!(r.genus, 0);
}

/// Ebenes Vieleck als Solid ohne Schale: eine Kante je Seite, die Fläche mit der Normale nach
/// der Rechte-Hand-Regel und, mit `both`, dazu die Rückseite (ein Blatt ohne Dicke).
fn polygon(pts: &[DVec3], both: bool) -> Solid {
    let mut s = Solid::new();
    let vs: Vec<Id<Vertex>> = pts.iter().map(|&p| s.add_vertex(p)).collect();
    let n = pts.len();
    let mut hes = Vec::new();
    for i in 0..n {
        let (a, b) = (pts[i], pts[(i + 1) % n]);
        let len = a.distance(b);
        let e = s.add_edge(
            Curve::Line {
                origin: a,
                dir: (b - a) / len,
            },
            0.0,
            len,
            vs[i],
            vs[(i + 1) % n],
        );
        hes.push(HalfEdge {
            edge: e,
            forward: true,
        });
    }
    let normal = (pts[1] - pts[0]).cross(pts[2] - pts[0]).normalize();
    let lp = Loop { half_edges: hes };
    let face = |normal: DVec3, outer: Loop| Face {
        surface: Surface::Plane {
            frame: Frame::from_origin_normal(pts[0], normal),
        },
        same_sense: true,
        outer,
        inner: vec![],
        patch: None,
        tag: None,
    };
    s.add_face(face(normal, lp.clone()));
    if both {
        s.add_face(face(-normal, lp.reversed()));
    }
    s
}

/// Tetraeder mit nach außen zeigenden Normalen.
fn tetra(p: [DVec3; 4]) -> Solid {
    let mut s = Solid::new();
    let vs: Vec<Id<Vertex>> = p.iter().map(|&q| s.add_vertex(q)).collect();
    let mut edges: HashMap<(usize, usize), Id<Edge>> = HashMap::new();
    for i in 0..4 {
        for j in i + 1..4 {
            let len = p[i].distance(p[j]);
            let e = s.add_edge(
                Curve::Line {
                    origin: p[i],
                    dir: (p[j] - p[i]) / len,
                },
                0.0,
                len,
                vs[i],
                vs[j],
            );
            edges.insert((i, j), e);
        }
    }
    let he = |a: usize, b: usize| HalfEdge {
        edge: edges[&(a.min(b), a.max(b))],
        forward: a < b,
    };
    for (i, j, k, l) in [(0, 1, 2, 3), (0, 1, 3, 2), (0, 2, 3, 1), (1, 2, 3, 0)] {
        let (mut a, mut b, c) = (i, j, k);
        let mut n = (p[b] - p[a]).cross(p[c] - p[a]);
        if n.dot(p[l] - p[a]) > 0.0 {
            std::mem::swap(&mut a, &mut b);
            n = -n;
        }
        s.add_face(Face {
            surface: Surface::Plane {
                frame: Frame::from_origin_normal(p[a], n),
            },
            same_sense: true,
            outer: Loop {
                half_edges: vec![he(a, b), he(b, c), he(c, a)],
            },
            inner: vec![],
            patch: None,
            tag: None,
        });
    }
    s.seal();
    s
}

fn assert_wedge_error(s: &Solid) {
    assert!(
        matches!(validate(s), Err(ValidationError::EdgeWedges(_))),
        "{:?}",
        validate(s).map(|r| r.nonmanifold_edges)
    );
}

#[test]
fn face_to_face_cubes_keeping_both_inner_faces_are_an_error() {
    let b = moved(&cube(10.0), DVec3::new(10.0, 0.0, 0.0));
    assert_wedge_error(&glue(&[cube(10.0), b.clone()]));
    assert_wedge_error(&glue(&[b, cube(10.0)]));
}

#[test]
fn cube_with_inside_out_copy_is_an_error() {
    assert_wedge_error(&glue(&[cube(10.0), cube(10.0).turned_inside_out()]));
}

#[test]
fn cube_with_identical_copy_is_an_error() {
    assert_wedge_error(&glue(&[cube(10.0), cube(10.0)]));
}

/// Ein Blatt ohne Dicke (beide Seiten) hängt an einer Würfelkante.
#[test]
fn fin_on_an_edge_is_an_error() {
    let fin = polygon(
        &[
            DVec3::new(10.0, 0.0, 0.0),
            DVec3::new(20.0, 0.0, 0.0),
            DVec3::new(20.0, 0.0, 10.0),
            DVec3::new(10.0, 0.0, 10.0),
        ],
        true,
    );
    let s = glue(&[cube(10.0), fin]);
    assert_eq!(nonmanifold_edges(&s).len(), 1);
    assert_wedge_error(&s);
}

/// Zweiter Würfel um 45° um die gemeinsame Kante gedreht: die Keile überlappen sich.
#[test]
fn overlapping_wedges_are_an_error() {
    let axis = DVec3::new(10.0, 10.0, 0.0);
    let turn = DMat4::from_translation(axis)
        * DMat4::from_rotation_z(std::f64::consts::FRAC_PI_4)
        * DMat4::from_translation(-axis);
    let b = k().transform(&cube(10.0), &turn).unwrap();
    let s = glue(&[cube(10.0), b]);
    assert_eq!(nonmanifold_edges(&s).len(), 1);
    assert_wedge_error(&s);
}

/// Hohlraum (Tetraeder), der die Außenhaut nur in der Würfelecke (0, 0, 0) berührt.
fn cube_with_corner_touching_cavity() -> Solid {
    let cavity = tetra([
        DVec3::ZERO,
        DVec3::new(10.0, 10.0, 4.0),
        DVec3::new(4.0, 10.0, 10.0),
        DVec3::new(10.0, 4.0, 10.0),
    ]);
    glue(&[cube(30.0), cavity.turned_inside_out()])
}

#[test]
fn cavity_touching_the_skin_at_a_corner_is_one_shell_with_the_right_volume() {
    let s = cube_with_corner_touching_cavity();
    assert_eq!(s.shells.len(), 1);
    let r = validate(&s).unwrap();
    assert_eq!((r.nonmanifold_edges, r.nonmanifold_vertices), (0, 1));
    assert_eq!(r.genus, 0);
    let vol = planora_measure::mass_properties(&s, 1e-9, &|| false)
        .unwrap()
        .volume;
    assert!((vol - (27000.0 - 144.0)).abs() < 1e-6, "{vol}");
}

#[test]
fn blend_still_rejects_a_cavity_touching_the_skin_at_a_corner() {
    let s = cube_with_corner_touching_cavity();
    // Eine Außenkante weit weg von der Berührung: oben, x = 30, y von 0 bis 30.
    let e = s
        .edges
        .iter()
        .find(|(_, e)| {
            let (a, b) = (s.vertices[e.start].point, s.vertices[e.end].point);
            a.x == 30.0 && b.x == 30.0 && a.z == 30.0 && b.z == 30.0
        })
        .map(|(id, _)| id)
        .unwrap();
    let req = BlendRequest {
        edges: vec![BlendEdge {
            edge: e,
            first_face: None,
        }],
        kind: BlendKind::Fillet { radius: 1.0 },
        tangent_chain: false,
    };
    match k().blend(&s, &req) {
        Err(BlendError::Unsupported(m)) => assert_eq!(m, planora_kernel::blend::build::cavity()),
        other => panic!("{:?}", other.map(|_| ())),
    }
    // Zwei Würfel Kante an Kante sind kein Hohlraum.
    assert!(!planora_kernel::blend::build::has_cavity(
        &edge_sharing_cubes()
    ));
}

/// Hohlraum (Tetraeder), der die Außenhaut längs der Würfelkante x = y = 0 berührt.
fn cube_with_edge_touching_cavity(cavity_first: bool) -> Solid {
    let cavity = tetra([
        DVec3::ZERO,
        DVec3::new(0.0, 0.0, 30.0),
        DVec3::new(10.0, 5.0, 15.0),
        DVec3::new(5.0, 10.0, 15.0),
    ])
    .turned_inside_out();
    if cavity_first {
        glue(&[cavity, cube(30.0)])
    } else {
        glue(&[cube(30.0), cavity])
    }
}

#[test]
fn cavity_touching_the_skin_along_an_edge_is_still_a_cavity() {
    for cavity_first in [false, true] {
        let s = cube_with_edge_touching_cavity(cavity_first);
        assert_eq!(s.shells.len(), 1);
        let r = validate(&s).unwrap();
        assert_eq!((r.nonmanifold_edges, r.nonmanifold_vertices), (1, 0));
        assert_eq!(r.genus, 0);
        assert!(planora_kernel::blend::build::has_cavity(&s));
        let e = s
            .edges
            .iter()
            .find(|(_, e)| {
                let (a, b) = (s.vertices[e.start].point, s.vertices[e.end].point);
                a.x == 30.0 && b.x == 30.0 && a.z == 30.0 && b.z == 30.0
            })
            .map(|(id, _)| id)
            .unwrap();
        let req = BlendRequest {
            edges: vec![BlendEdge {
                edge: e,
                first_face: None,
            }],
            kind: BlendKind::Fillet { radius: 1.0 },
            tangent_chain: false,
        };
        match k().blend(&s, &req) {
            Err(BlendError::Unsupported(m)) => {
                assert_eq!(m, planora_kernel::blend::build::cavity())
            }
            other => panic!("{:?}", other.map(|_| ())),
        }
    }
}

/// Dreiseitiges Prisma der Höhe 10 um die z-Achse zwischen den Winkeln `a` und `b` (Grad).
fn prism(a: f64, b: f64) -> Solid {
    let p = |deg: f64| DVec2::new(deg.to_radians().cos(), deg.to_radians().sin()) * 10.0;
    let profile = Profile {
        outer: ProfileLoop::polygon(&[DVec2::ZERO, p(a), p(b)]).unwrap(),
        holes: vec![],
    };
    k().extrude(&profile, &Frame::WORLD, 10.0).unwrap()
}

#[test]
fn three_wedges_around_one_edge_validate() {
    let s = glue(&[prism(0.0, 60.0), prism(120.0, 180.0), prism(240.0, 300.0)]);
    let e = pinch_edge(&s);
    assert_eq!(faces_using(&s, e).len(), 6);
    let r = validate(&s).unwrap();
    assert_eq!(r.genus, 0);
    assert!(!planora_kernel::blend::build::has_cavity(&s));
}

#[test]
fn a_third_wedge_overlapping_another_is_an_error() {
    let s = glue(&[prism(0.0, 60.0), prism(120.0, 180.0), prism(150.0, 210.0)]);
    assert_eq!(faces_using(&s, pinch_edge(&s)).len(), 6);
    assert_wedge_error(&s);
}

// --- Task 2: Boolean an geraden Berührungen ---

/// Volumen eines Körpers aus ebenen Flächen mit geraden Kanten (Gaußscher Satz über die
/// Schleifen). `planora_measure` lehnt Kanten mit mehr als zwei Benutzungen noch ab (Task 4).
fn volume(s: &Solid) -> f64 {
    let mut v = 0.0;
    for (_, f) in s.faces.iter() {
        for lp in std::iter::once(&f.outer).chain(&f.inner) {
            let pts: Vec<DVec3> = lp
                .half_edges
                .iter()
                .map(|h| {
                    let e = &s.edges[h.edge];
                    s.vertices[if h.forward { e.start } else { e.end }].point
                })
                .collect();
            for i in 1..pts.len().saturating_sub(1) {
                v += pts[0].dot(pts[i].cross(pts[i + 1])) / 6.0;
            }
        }
    }
    v
}

/// Vereinigung, die ein gültiges `Solid` mit einer Schale und dem Volumen `vol` sein muss.
fn union_one_shell(a: &Solid, b: &Solid, vol: f64) -> Solid {
    let s = k()
        .boolean(a, b, BoolOp::Union)
        .unwrap_or_else(|e| panic!("Vereinigung: {e:?}"));
    validate(&s).unwrap_or_else(|e| panic!("Prüfung: {e:?}"));
    assert_eq!(s.shells.len(), 1);
    let v = volume(&s);
    assert!((v - vol).abs() < 1e-6, "{v}");
    s
}

fn edge_length(s: &Solid, e: Id<Edge>) -> f64 {
    let e = &s.edges[e];
    s.vertices[e.start].point.distance(s.vertices[e.end].point)
}

/// Würfel 10, um 45° um z gedreht und so verschoben, dass seine Kante (0, 10, z) bei
/// (`x`, `y`, z + `z`) liegt; der Würfel liegt dann ganz bei x ≥ `x`.
fn diamond(x: f64, y: f64, z: f64) -> Solid {
    square_prism(10.0, 10.0, DVec3::new(x, y, z))
}

/// Quadratisches Prisma (Seite `side`, Höhe `h`), um 45° um z gedreht, mit seiner Kante
/// (0, `side`, z) bei `at` + (0, 0, z); es liegt dann ganz bei x ≥ `at.x`.
fn square_prism(side: f64, h: f64, at: DVec3) -> Solid {
    let r = DMat4::from_rotation_z(std::f64::consts::FRAC_PI_4);
    let b = k().make_box(DVec3::new(side, side, h)).unwrap();
    let c = k().transform(&b, &r).unwrap();
    let corner = r.transform_point3(DVec3::new(0.0, side, 0.0));
    moved(&c, at - corner)
}

/// Die Schleifen der Fläche, die `e` benutzen, als (Schleife, Zahl der Benutzungen).
fn loops_using(s: &Solid, f: &Face, e: Id<Edge>) -> Vec<(usize, usize)> {
    let _ = s;
    std::iter::once(&f.outer)
        .chain(&f.inner)
        .enumerate()
        .map(|(i, l)| (i, l.half_edges.iter().filter(|h| h.edge == e).count()))
        .filter(|&(_, n)| n > 0)
        .collect()
}

/// Würfel 10, so gedreht, dass seine Raumdiagonale entlang +x zeigt, mit der Ecke (0, 0, 0) bei
/// `p`; der Würfel liegt dann ganz bei x ≥ `p.x` und berührt die Ebene x = `p.x` nur in `p`.
fn corner_first(p: DVec3) -> Solid {
    let q = DQuat::from_rotation_arc(DVec3::ONE.normalize(), DVec3::X);
    let c = k().transform(&cube(10.0), &DMat4::from_quat(q)).unwrap();
    moved(&c, p)
}

#[test]
fn union_edge_on_edge() {
    let s = union_one_shell(
        &cube(10.0),
        &moved(&cube(10.0), DVec3::new(10.0, 10.0, 0.0)),
        2000.0,
    );
    let r = validate(&s).unwrap();
    assert_eq!((r.faces, r.edges, r.vertices), (12, 23, 14));
    assert_eq!(r.nonmanifold_edges, 1);
}

#[test]
fn union_corner_on_corner() {
    let s = union_one_shell(&cube(10.0), &moved(&cube(10.0), DVec3::splat(10.0)), 2000.0);
    assert_eq!(validate(&s).unwrap().nonmanifold_vertices, 1);
}

#[test]
fn union_partial_edge_overlap() {
    let s = union_one_shell(
        &cube(10.0),
        &moved(&cube(10.0), DVec3::new(10.0, 10.0, 5.0)),
        2000.0,
    );
    let e = pinch_edge(&s);
    assert!((edge_length(&s, e) - 5.0).abs() < 1e-9);
    assert_eq!(faces_using(&s, e).len(), 4);
}

#[test]
fn union_edge_inside_foreign_face() {
    // Fusion (gemessen): 13 Flächen, 26 Kanten, 16 Ecken; die Fläche x = 10 zerfällt in zwei
    // Flächen zu je 50 mm².
    let s = union_one_shell(&cube(10.0), &diamond(10.0, 5.0, 0.0), 2000.0);
    let r = validate(&s).unwrap();
    assert_eq!((r.faces, r.edges, r.vertices), (13, 26, 16));
    let e = pinch_edge(&s);
    assert!((edge_length(&s, e) - 10.0).abs() < 1e-9);
    assert_eq!(faces_using(&s, e).len(), 4);
    let mut on_x10: Vec<f64> = s
        .faces
        .iter()
        .filter(|(_, f)| on_plane(f, DVec3::new(10.0, 5.0, 5.0), DVec3::X))
        .map(|(id, _)| planar_area(&s, id))
        .collect();
    on_x10.sort_by(f64::total_cmp);
    assert_eq!(on_x10.len(), 2, "{on_x10:?}");
    assert!(on_x10.iter().all(|a| (a - 50.0).abs() < 1e-9), "{on_x10:?}");
}

#[test]
fn union_edge_strictly_inside_foreign_face() {
    // Fusion (gemessen): Würfel 10 und Prisma (Seite 5, z = 2 … 7) mit der Kante auf x = 10:
    // 1 Schale, 12 Flächen, 24 Kanten, 16 Ecken. Die Fläche x = 10 bleibt ganz (100 mm²) und hat
    // eine innere Schlitzschleife aus der Berührkante (vor- und rückwärts).
    let s = union_one_shell(
        &cube(10.0),
        &square_prism(5.0, 5.0, DVec3::new(10.0, 5.0, 2.0)),
        1125.0,
    );
    let r = validate(&s).unwrap();
    assert_eq!((r.faces, r.edges, r.vertices), (12, 24, 16));
    let e = pinch_edge(&s);
    assert!((edge_length(&s, e) - 5.0).abs() < 1e-9);
    let users = faces_using(&s, e);
    assert_eq!(users.len(), 4);
    let mut distinct = users.clone();
    distinct.sort();
    distinct.dedup();
    assert_eq!(distinct.len(), 3);
    let (fid, f) = s
        .faces
        .iter()
        .find(|(_, f)| on_plane(f, DVec3::new(10.0, 5.0, 5.0), DVec3::X))
        .unwrap();
    assert!((planar_area(&s, fid) - 100.0).abs() < 1e-9);
    assert_eq!((f.outer.half_edges.len(), f.inner.len()), (4, 1));
    assert_eq!(loops_using(&s, f, e), [(1, 2)]);
    // Folge-Booleans: ein ferner Würfel dazu, eine Ecke weggeschnitten.
    let far = moved(&cube(10.0), DVec3::new(50.0, 0.0, 0.0));
    let t = k().boolean(&s, &far, BoolOp::Union).unwrap();
    let r = validate(&t).unwrap();
    assert_eq!((r.faces, r.edges, r.vertices), (18, 36, 24));
    let notch = moved(&cube(2.0), DVec3::new(-1.0, -1.0, -1.0));
    let t = k().boolean(&s, &notch, BoolOp::Difference).unwrap();
    let r = validate(&t).unwrap();
    assert_eq!((r.faces, r.nonmanifold_edges), (15, 1));
    assert_eq!(t.shells.len(), 1);
    assert!((volume(&t) - 1124.0).abs() < 1e-6);
}

/// Die Berührkante endet an einem Ende auf dem Rand der Fläche (Prisma z = 5 … 15 an x = 10):
/// Sie wird ein Schlitz in der äußeren Schleife; 1 Schale, gültig.
#[test]
fn union_edge_from_the_rim_into_a_face_is_a_slit() {
    let s = union_one_shell(
        &cube(10.0),
        &square_prism(5.0, 10.0, DVec3::new(10.0, 5.0, 5.0)),
        1250.0,
    );
    let e = pinch_edge(&s);
    assert!((edge_length(&s, e) - 5.0).abs() < 1e-9);
    let (fid, f) = s
        .faces
        .iter()
        .find(|(_, f)| on_plane(f, DVec3::new(10.0, 5.0, 5.0), DVec3::X))
        .unwrap();
    assert!((planar_area(&s, fid) - 100.0).abs() < 1e-9);
    assert!(f.inner.is_empty());
    assert_eq!(loops_using(&s, f, e), [(0, 2)]);
    assert!(!f.outer.is_slit());
}

/// Skizze auf einer Fläche mit Schlitz: das Quadrat 10 × 10 ohne Loch (der Schlitz umschließt
/// nichts), beim Schlitz im Inneren wie beim Abstecher vom Rand.
#[test]
fn the_profile_of_a_face_with_a_slit_is_the_plain_square() {
    for (h, z) in [(5.0, 2.0), (10.0, 5.0)] {
        let s = k()
            .boolean(
                &cube(10.0),
                &square_prism(5.0, h, DVec3::new(10.0, 5.0, z)),
                BoolOp::Union,
            )
            .unwrap();
        let (fid, _) = s
            .faces
            .iter()
            .find(|(_, f)| on_plane(f, DVec3::new(10.0, 5.0, 5.0), DVec3::X))
            .unwrap();
        let (p, _) = planar_face_profile(&s, fid, &Tolerance::default()).unwrap();
        assert!(p.holes.is_empty());
        assert!((p.outer.signed_area().abs() - 100.0).abs() < 1e-9);
    }
}

#[test]
fn union_corner_on_foreign_edge() {
    let s = union_one_shell(
        &cube(10.0),
        &corner_first(DVec3::new(10.0, 10.0, 5.0)),
        2000.0,
    );
    let r = validate(&s).unwrap();
    assert_eq!((r.faces, r.edges, r.vertices), (12, 25, 16));
    assert_eq!(r.nonmanifold_vertices, 1);
}

#[test]
fn union_corner_inside_foreign_face() {
    let s = union_one_shell(
        &cube(10.0),
        &corner_first(DVec3::new(10.0, 5.0, 5.0)),
        2000.0,
    );
    // Wie Fusion: Die Fläche bleibt ganz und bekommt eine Eckenschleife (eine Kante der Länge 0).
    let r = validate(&s).unwrap();
    assert_eq!((r.faces, r.edges, r.vertices), (12, 25, 16));
    assert_eq!(r.nonmanifold_vertices, 1);
    let (fid, f) = s
        .faces
        .iter()
        .find(|(_, f)| on_plane(f, DVec3::new(10.0, 5.0, 5.0), DVec3::X))
        .unwrap();
    assert_eq!(f.inner.len(), 1);
    assert!(s.is_vertex_loop(&f.inner[0]));
    assert!((planar_area(&s, fid) - 100.0).abs() < 1e-9);
    // Als Profil (Skizze aus der Fläche): ohne Loch.
    let (p, _) = planar_face_profile(&s, fid, &Tolerance::default()).unwrap();
    assert!(p.holes.is_empty());
}

/// Umgedrehte quadratische Pyramide (Grundfläche 10 × 10 bei z = `top`), deren Spitze `apex`
/// nach unten zeigt.
fn inverted_pyramid(apex: DVec3, top: f64) -> Solid {
    let c = DVec3::new(apex.x, apex.y, top);
    let base = [(-5.0, -5.0), (5.0, -5.0), (5.0, 5.0), (-5.0, 5.0)]
        .map(|(x, y)| c + DVec3::new(x, y, 0.0));
    let pts = [base[0], base[1], base[2], base[3], apex];
    convex(
        &pts,
        &[
            &[0, 1, 2, 3],
            &[0, 1, 4],
            &[1, 2, 4],
            &[2, 3, 4],
            &[3, 0, 4],
        ],
    )
}

/// Konvexer Körper aus Ecken und Flächen (Indexlisten); jede Fläche wird nach außen gedreht.
fn convex(p: &[DVec3], faces: &[&[usize]]) -> Solid {
    let mut s = Solid::new();
    let vs: Vec<Id<Vertex>> = p.iter().map(|&q| s.add_vertex(q)).collect();
    let centre = p.iter().copied().sum::<DVec3>() / p.len() as f64;
    let mut edges: HashMap<(usize, usize), Id<Edge>> = HashMap::new();
    for f in faces {
        let mut idx: Vec<usize> = f.to_vec();
        let n = (p[idx[1]] - p[idx[0]]).cross(p[idx[2]] - p[idx[0]]);
        if n.dot(p[idx[0]] - centre) < 0.0 {
            idx.reverse();
        }
        let n = (p[idx[1]] - p[idx[0]]).cross(p[idx[2]] - p[idx[0]]);
        let mut hes = Vec::new();
        for k in 0..idx.len() {
            let (a, b) = (idx[k], idx[(k + 1) % idx.len()]);
            let key = (a.min(b), a.max(b));
            let e = *edges.entry(key).or_insert_with(|| {
                let len = p[key.0].distance(p[key.1]);
                s.add_edge(
                    Curve::Line {
                        origin: p[key.0],
                        dir: (p[key.1] - p[key.0]) / len,
                    },
                    0.0,
                    len,
                    vs[key.0],
                    vs[key.1],
                )
            });
            hes.push(HalfEdge {
                edge: e,
                forward: a < b,
            });
        }
        s.add_face(Face {
            surface: Surface::Plane {
                frame: Frame::from_origin_normal(p[idx[0]], n),
            },
            same_sense: true,
            outer: Loop { half_edges: hes },
            inner: vec![],
            patch: None,
            tag: None,
        });
    }
    s.seal();
    s
}

/// Liegt die ebene Fläche `f` in der Ebene durch `p` mit Normale ±`n`?
fn on_plane(f: &Face, p: DVec3, n: DVec3) -> bool {
    match &f.surface {
        Surface::Plane { frame } => {
            frame.z.cross(n).length() < 1e-9 && (p - frame.origin).dot(frame.z).abs() < 1e-9
        }
        _ => false,
    }
}

/// Inhalt einer ebenen Fläche mit geraden Kanten (Außenschleife minus Löcher).
fn planar_area(s: &Solid, fid: Id<Face>) -> f64 {
    let f = &s.faces[fid];
    let Surface::Plane { frame } = &f.surface else {
        panic!("keine Ebene")
    };
    let n = if f.same_sense { frame.z } else { -frame.z };
    std::iter::once(&f.outer)
        .chain(&f.inner)
        .map(|lp| {
            let pts: Vec<DVec3> = lp
                .half_edges
                .iter()
                .map(|h| {
                    let e = &s.edges[h.edge];
                    s.vertices[if h.forward { e.start } else { e.end }].point
                })
                .collect();
            (0..pts.len())
                .map(|i| pts[i].cross(pts[(i + 1) % pts.len()]))
                .sum::<DVec3>()
                .dot(n)
                / 2.0
        })
        .sum()
}

/// Fusion (gemessen): Würfel 10 und umgedrehte Pyramide, deren Spitze die Mitte der Deckfläche
/// berührt, verbunden: 1 Körper, 1 Schale, 11 Flächen, 21 Kanten, 13 Ecken; die Deckfläche
/// bleibt 100 mm² groß und hat zwei Schleifen, die innere ist eine Eckenschleife.
#[test]
fn union_pyramid_apex_on_top_face_gets_a_vertex_loop() {
    let pyr = inverted_pyramid(DVec3::new(5.0, 5.0, 10.0), 20.0);
    let s = union_one_shell(&cube(10.0), &pyr, 1000.0 + 1000.0 / 3.0);
    let r = validate(&s).unwrap();
    assert_eq!((r.faces, r.edges, r.vertices), (11, 21, 13));
    assert_eq!((r.nonmanifold_vertices, r.genus), (1, 0));
    let (fid, top) = s
        .faces
        .iter()
        .find(|(_, f)| on_plane(f, DVec3::new(5.0, 5.0, 10.0), DVec3::Z))
        .unwrap();
    assert_eq!((top.outer.half_edges.len(), top.inner.len()), (4, 1));
    assert!(s.is_vertex_loop(&top.inner[0]));
    assert!((planar_area(&s, fid) - 100.0).abs() < 1e-9);
    // Folge-Boolean mit einem fernen Würfel: Die Eckenschleife bleibt erhalten.
    let far = moved(&cube(10.0), DVec3::new(50.0, 0.0, 0.0));
    let t = k().boolean(&s, &far, BoolOp::Union).unwrap();
    let r = validate(&t).unwrap();
    assert_eq!((r.faces, r.edges, r.vertices), (17, 33, 21));
    assert_eq!(t.shells.len(), 2);
}

/// Platte mit Durchgangsloch (Quader oder Zylinder); die Spitze berührt die Deckfläche weit weg
/// vom Loch oder knapp daneben: immer eine Schale (Review I1).
#[test]
fn apex_on_a_plate_with_a_through_hole_is_one_shell() {
    let plate = k().make_box(DVec3::new(30.0, 30.0, 10.0)).unwrap();
    let square = moved(
        &k().make_box(DVec3::new(6.0, 6.0, 20.0)).unwrap(),
        DVec3::new(12.0, 12.0, -5.0),
    );
    let round = moved(
        &k().make_cylinder(3.0, 20.0).unwrap(),
        DVec3::new(15.0, 15.0, -5.0),
    );
    for hole in [square, round] {
        let holed = k().boolean(&plate, &hole, BoolOp::Difference).unwrap();
        for apex in [DVec3::new(3.0, 4.0, 10.0), DVec3::new(15.0, 19.0, 10.0)] {
            let s = k()
                .boolean(&holed, &inverted_pyramid(apex, 20.0), BoolOp::Union)
                .unwrap_or_else(|e| panic!("{apex}: {e:?}"));
            validate(&s).unwrap();
            assert_eq!(s.shells.len(), 1, "{apex}");
            assert_eq!(validate(&s).unwrap().nonmanifold_vertices, 1, "{apex}");
        }
    }
}

/// Ein Eckenschleifen-Kante darf nur als einzige Kante einer inneren Schleife vorkommen.
#[test]
fn a_vertex_loop_as_outer_loop_is_an_error() {
    let mut s = Solid::new();
    let v = s.add_vertex(DVec3::ZERO);
    let e = s.add_edge(
        Curve::Line {
            origin: DVec3::ZERO,
            dir: DVec3::X,
        },
        0.0,
        0.0,
        v,
        v,
    );
    s.add_face(Face {
        surface: Surface::Plane {
            frame: Frame::WORLD,
        },
        same_sense: true,
        outer: Loop {
            half_edges: vec![HalfEdge {
                edge: e,
                forward: true,
            }],
        },
        inner: vec![],
        patch: None,
        tag: None,
    });
    s.seal();
    assert!(validate(&s).is_err());
}

/// Abziehen eines nur berührenden Körpers lässt einen gültigen Würfel mit vollem Volumen; die
/// Ecke in der Fläche hinterlässt keine Teilung (sie wird erst beim Nähen eingeprägt).
#[test]
fn subtracting_a_touching_body_keeps_the_cube() {
    let a = cube(10.0);
    for b in [
        corner_first(DVec3::new(10.0, 10.0, 5.0)),
        corner_first(DVec3::new(10.0, 5.0, 5.0)),
        diamond(10.0, 5.0, 0.0),
        moved(&cube(10.0), DVec3::new(10.0, 10.0, 5.0)),
        moved(&cube(10.0), DVec3::new(10.0, 3.0, 2.0)),
    ] {
        // Wie Fusion (Abziehen mit nur berührendem Werkzeug ändert nichts): der Würfel bleibt.
        let s = k().boolean(&a, &b, BoolOp::Difference).unwrap();
        let r = validate(&s).unwrap();
        assert_eq!((r.faces, r.edges, r.vertices), (6, 12, 8));
        assert_eq!(s.shells.len(), 1);
        assert!((volume(&s) - 1000.0).abs() < 1e-6);
    }
    // Kante strikt im Inneren einer Fläche: auch hier keine Teilung.
    let s = k()
        .boolean(
            &cube(10.0),
            &square_prism(5.0, 5.0, DVec3::new(10.0, 5.0, 2.0)),
            BoolOp::Difference,
        )
        .unwrap();
    let r = validate(&s).unwrap();
    assert_eq!((r.faces, r.edges, r.vertices), (6, 12, 8));
}

/// Würfel 10 mit Schlitz (Prisma z = 2 … 7 an x = 10) und das Prisma selbst.
fn slit_body() -> (Solid, Solid) {
    let p = square_prism(5.0, 5.0, DVec3::new(10.0, 5.0, 2.0));
    (k().boolean(&cube(10.0), &p, BoolOp::Union).unwrap(), p)
}

/// Würfel 10 mit Kreuzschlitz auf x = 10: das senkrechte Prisma und ein liegendes, dessen Kante
/// bei z = 5 von y = 7,5 nach y = 2,5 läuft.
fn cross_slit_body() -> Solid {
    let (b, _) = slit_body();
    let lying = k()
        .transform(
            &square_prism(5.0, 5.0, DVec3::ZERO),
            &DMat4::from_rotation_x(std::f64::consts::FRAC_PI_2),
        )
        .unwrap();
    let lying = moved(&lying, DVec3::new(10.0, 7.5, 5.0));
    k().boolean(&b, &lying, BoolOp::Union).unwrap()
}

/// Keine Kante gehört nur einer Fläche (kein Schlitz ohne anliegenden Körper).
fn no_stale_slit(s: &Solid) {
    for (e, _) in s.edges.iter() {
        let mut fs = faces_using(s, e);
        fs.sort();
        fs.dedup();
        assert!(
            fs.len() >= 2 || s.edges[e].is_point(),
            "Kante {} nur in Fläche {:?}",
            e.index(),
            fs
        );
    }
}

/// Fällt der berührende Körper in einem Folge-Boolean weg, verschwindet auch sein Schlitz:
/// wieder der einfache Würfel 6/12/8 (wie die Eckenschleife).
#[test]
fn removing_the_touching_body_removes_the_slit() {
    let (b, p) = slit_body();
    let right = moved(&cube(20.0), DVec3::new(10.0, -5.0, -5.0));
    for (label, s) in [
        ("B − Prisma", k().boolean(&b, &p, BoolOp::Difference)),
        (
            "B − Quader x ≥ 10",
            k().boolean(&b, &right, BoolOp::Difference),
        ),
        (
            "B ∩ Würfel",
            k().boolean(&b, &cube(10.0), BoolOp::Intersection),
        ),
        (
            "X − Quader x ≥ 10",
            k().boolean(&cross_slit_body(), &right, BoolOp::Difference),
        ),
        ("Abstecher − Prisma", {
            let q = square_prism(5.0, 10.0, DVec3::new(10.0, 5.0, 5.0));
            let spur = k().boolean(&cube(10.0), &q, BoolOp::Union).unwrap();
            k().boolean(&spur, &q, BoolOp::Difference)
        }),
    ] {
        let s = s.unwrap();
        let r = validate(&s).unwrap();
        assert_eq!((r.faces, r.edges, r.vertices), (6, 12, 8), "{label}");
        assert!((volume(&s) - 1000.0).abs() < 1e-6, "{label}");
    }
}

/// Fällt nur die obere Hälfte des Prismas weg (z ≥ 4,5), bleibt der Schlitz nur, wo noch Körper
/// anliegt: z = 2 … 4,5.
#[test]
fn removing_half_of_the_touching_body_shortens_the_slit() {
    let (b, _) = slit_body();
    let upper = moved(&cube(20.0), DVec3::new(10.0, -5.0, 4.5));
    let s = k().boolean(&b, &upper, BoolOp::Difference).unwrap();
    validate(&s).unwrap();
    no_stale_slit(&s);
    let e = pinch_edge(&s);
    assert!((edge_length(&s, e) - 2.5).abs() < 1e-9);
    assert_eq!(s.shells.len(), 1);
}

/// Die Fläche x = 10 (Normale ±x durch (10, 5, 5)).
fn face_x10(s: &Solid) -> Id<Face> {
    s.faces
        .iter()
        .find(|(_, f)| on_plane(f, DVec3::new(10.0, 5.0, 5.0), DVec3::X))
        .unwrap()
        .0
}

/// Ein Schlitz umschließt nichts: als äußere Schleife (Rollen getauscht) ist er ein Fehler.
#[test]
fn a_slit_as_outer_loop_is_an_error() {
    let (mut s, _) = slit_body();
    let fid = face_x10(&s);
    let f = &mut s.faces[fid];
    let slit = f.inner.remove(0);
    let outer = std::mem::replace(&mut f.outer, slit);
    f.inner.push(outer);
    assert!(validate(&s).is_err());
}

/// Ein frei stehender Schlitz (an dem keine andere Fläche liegt) ist ein Fehler.
#[test]
fn a_free_standing_slit_is_an_error() {
    let mut s = cube(10.0);
    let fid = face_x10(&s);
    let a = s.add_vertex(DVec3::new(10.0, 3.0, 3.0));
    let b = s.add_vertex(DVec3::new(10.0, 3.0, 7.0));
    let e = s.add_edge(
        Curve::Line {
            origin: DVec3::new(10.0, 3.0, 3.0),
            dir: DVec3::Z,
        },
        0.0,
        4.0,
        a,
        b,
    );
    s.faces[fid].inner.push(Loop {
        half_edges: vec![
            HalfEdge {
                edge: e,
                forward: true,
            },
            HalfEdge {
                edge: e,
                forward: false,
            },
        ],
    });
    assert!(validate(&s).is_err());
}

/// Eine Eckenschleife an einer Ecke, die keine andere Fläche benutzt, ist ein Fehler.
#[test]
fn a_vertex_loop_at_a_loose_vertex_is_an_error() {
    let mut s = cube(10.0);
    let fid = face_x10(&s);
    let p = DVec3::new(10.0, 5.0, 5.0);
    let v = s.add_vertex(p);
    let e = s.add_edge(
        Curve::Line {
            origin: p,
            dir: DVec3::Y,
        },
        0.0,
        0.0,
        v,
        v,
    );
    s.faces[fid].inner.push(Loop {
        half_edges: vec![HalfEdge {
            edge: e,
            forward: true,
        }],
    });
    assert!(validate(&s).is_err());
}

// --- Task 3: Folge-Booleans auf Körpern mit Klemmkante ---

/// Quader von `min` mit Kantenlängen `size`.
fn block(min: DVec3, size: DVec3) -> Solid {
    moved(&k().make_box(size).unwrap(), min)
}

/// Gewöhnliche Booleans (ohne Berührung an Kante oder Ecke) mit ihren Zahlen (Flächen, Kanten,
/// Ecken) vor TP 5a Task 3.
fn ordinary_cases() -> Vec<(&'static str, Solid, Solid, BoolOp)> {
    let c = cube(10.0);
    let o = moved(&cube(10.0), DVec3::splat(5.0));
    vec![
        ("overlap U", c.clone(), o.clone(), BoolOp::Union),
        ("overlap D", c.clone(), o.clone(), BoolOp::Difference),
        ("overlap I", c.clone(), o.clone(), BoolOp::Intersection),
        (
            "stacked",
            c.clone(),
            block(DVec3::new(2.0, 2.0, 10.0), DVec3::new(6.0, 6.0, 10.0)),
            BoolOp::Union,
        ),
        (
            "side by side",
            c.clone(),
            block(DVec3::new(10.0, 0.0, 0.0), DVec3::splat(10.0)),
            BoolOp::Union,
        ),
        (
            "flush inside",
            c.clone(),
            block(DVec3::new(2.0, 2.0, 5.0), DVec3::new(6.0, 6.0, 5.0)),
            BoolOp::Union,
        ),
        (
            "through hole",
            c.clone(),
            block(DVec3::new(3.0, 3.0, -5.0), DVec3::new(4.0, 4.0, 20.0)),
            BoolOp::Difference,
        ),
        (
            "pocket",
            c.clone(),
            block(DVec3::new(3.0, 3.0, 5.0), DVec3::new(4.0, 4.0, 10.0)),
            BoolOp::Difference,
        ),
        (
            "flush step cut",
            c.clone(),
            block(DVec3::new(0.0, 0.0, 5.0), DVec3::new(5.0, 10.0, 5.0)),
            BoolOp::Difference,
        ),
        (
            "cylinder hole",
            c.clone(),
            moved(
                &k().make_cylinder(2.0, 20.0).unwrap(),
                DVec3::new(5.0, 5.0, -5.0),
            ),
            BoolOp::Difference,
        ),
        (
            "cylinder boss",
            c.clone(),
            moved(
                &k().make_cylinder(2.0, 10.0).unwrap(),
                DVec3::new(5.0, 5.0, 5.0),
            ),
            BoolOp::Union,
        ),
    ]
}

/// Gewöhnliche Modelle behalten ihre Zahlen (Stand vor TP 5a Task 3, Commit 64e516ee): Das
/// Zusammenführen geteilter Flächen greift nur an früheren Berührkanten.
#[test]
fn ordinary_booleans_keep_their_counts() {
    let expected = [
        (12, 30, 20),
        (9, 21, 14),
        (6, 12, 8),
        (11, 24, 16),
        (10, 20, 12),
        (7, 16, 12),
        (10, 24, 16),
        (11, 24, 16),
        (8, 18, 12),
        (7, 15, 10),
        (8, 15, 10),
    ];
    let cases = ordinary_cases();
    assert_eq!(cases.len(), expected.len());
    for ((label, a, b, op), want) in cases.into_iter().zip(expected) {
        let s = k().boolean(&a, &b, op).unwrap();
        let r = validate(&s).unwrap();
        assert_eq!((r.faces, r.edges, r.vertices), want, "{label}");
    }
}

/// Würfel 10 und Prisma 45° Kante in der Fläche x = 10 (13/26/16); das Prisma wieder
/// wegschneiden ergibt wie in Fusion den einfachen Würfel 6/12/8: Die beiden Hälften der Fläche
/// x = 10 werden wieder eine Fläche.
#[test]
fn cutting_the_prism_away_merges_the_split_face() {
    let u = union_one_shell(&cube(10.0), &diamond(10.0, 5.0, 0.0), 2000.0);
    let s = k()
        .boolean(
            &u,
            &block(DVec3::new(10.0, -10.0, -10.0), DVec3::new(20.0, 30.0, 30.0)),
            BoolOp::Difference,
        )
        .unwrap();
    let r = validate(&s).unwrap();
    assert_eq!((r.faces, r.edges, r.vertices), (6, 12, 8));
    assert!((volume(&s) - 1000.0).abs() < 1e-6);
    assert!((planar_area(&s, face_x10(&s)) - 100.0).abs() < 1e-9);
}

/// Zwei Würfel Kante an Kante (x = y = 10).
fn nm() -> Solid {
    union_one_shell(
        &cube(10.0),
        &moved(&cube(10.0), DVec3::new(10.0, 10.0, 0.0)),
        2000.0,
    )
}

fn sorted_volumes(parts: &[Solid]) -> Vec<f64> {
    let mut v: Vec<f64> = parts.iter().map(volume).collect();
    v.sort_by(f64::total_cmp);
    v
}

#[test]
fn slot_through_one_cube() {
    let s = k()
        .boolean(
            &nm(),
            &block(DVec3::new(4.5, -10.0, -10.0), DVec3::new(1.0, 40.0, 30.0)),
            BoolOp::Difference,
        )
        .unwrap();
    validate(&s).unwrap();
    let parts = split_lumps(&s, &k().tolerance);
    assert_eq!(parts.len(), 2);
    for p in &parts {
        validate(p).unwrap();
    }
    let v = sorted_volumes(&parts);
    assert!((v[0] - 450.0).abs() < 1e-6, "{v:?}");
    assert!((v[1] - 1450.0).abs() < 1e-6, "{v:?}");
    // Das größere Stück hängt über die Klemmkante zusammen.
    let big = parts.iter().find(|p| volume(p) > 1000.0).unwrap();
    assert_eq!(nonmanifold_edges(big).len(), 1);
}

#[test]
fn cut_one_cube_away() {
    let s = k()
        .boolean(
            &nm(),
            &block(DVec3::new(10.0, 10.0, -10.0), DVec3::new(10.0, 10.0, 30.0)),
            BoolOp::Difference,
        )
        .unwrap();
    let r = validate(&s).unwrap();
    assert_eq!(split_lumps(&s, &k().tolerance).len(), 1);
    assert!((volume(&s) - 1000.0).abs() < 1e-6);
    assert!(nonmanifold_edges(&s).is_empty());
    assert!(nonmanifold_vertices(&s).is_empty());
    assert_eq!((r.faces, r.edges, r.vertices), (6, 12, 8));
}

#[test]
fn third_body_at_pinch_edge() {
    for (a, b) in [
        (nm(), moved(&cube(10.0), DVec3::new(0.0, 10.0, 0.0))),
        (moved(&cube(10.0), DVec3::new(0.0, 10.0, 0.0)), nm()),
    ] {
        let s = union_one_shell(&a, &b, 3000.0);
        assert!(nonmanifold_edges(&s).is_empty());
    }
}

/// Prüft ein Teil aus [`split_into_manifold`]: gültig, ohne Klemmkanten und -ecken.
fn manifold_part(p: &Solid) {
    let r = validate(p).unwrap();
    assert_eq!((r.nonmanifold_edges, r.nonmanifold_vertices), (0, 0));
    assert!(nonmanifold_edges(p).is_empty());
    assert!(nonmanifold_vertices(p).is_empty());
    assert_eq!(p.shells.len(), 1);
}

#[test]
fn split_into_manifold_gives_two_cubes() {
    for s in [nm(), corner_sharing_cubes(), edge_sharing_cubes()] {
        let parts = split_into_manifold(&s).unwrap();
        assert_eq!(parts.len(), 2);
        for p in &parts {
            manifold_part(p);
            assert_eq!(validate(p).unwrap().faces, 6);
        }
        let v = sorted_volumes(&parts);
        assert!(v.iter().all(|v| (v - 1000.0).abs() < 1e-6), "{v:?}");
    }
}

#[test]
fn split_into_manifold_drops_slits_and_vertex_loops() {
    let slit = slit_body().0;
    let apex = k()
        .boolean(
            &cube(10.0),
            &corner_first(DVec3::new(10.0, 5.0, 5.0)),
            BoolOp::Union,
        )
        .unwrap();
    let split = union_one_shell(&cube(10.0), &diamond(10.0, 5.0, 0.0), 2000.0);
    for (label, s, cube_faces) in [("slit", slit, 6), ("apex", apex, 6), ("split", split, 7)] {
        let parts = split_into_manifold(&s).unwrap();
        assert_eq!(parts.len(), 2, "{label}");
        for p in &parts {
            manifold_part(p);
        }
        let c = parts
            .iter()
            .find(|p| (volume(p) - 1000.0).abs() < 1e-6)
            .unwrap_or_else(|| panic!("{label}: {:?}", sorted_volumes(&parts)));
        assert_eq!(validate(c).unwrap().faces, cube_faces, "{label}");
    }
}

/// Ein Körper, der sich selbst an einer Kante berührt (Haken), zerfällt in ein Teil mit zwei
/// getrennten Kanten an der Stelle.
#[test]
fn split_into_manifold_opens_a_self_touching_body() {
    let u = |a: &Solid, b: &Solid| k().boolean(a, b, BoolOp::Union).unwrap();
    let hook = u(
        &u(
            &block(DVec3::new(10.0, 10.0, 0.0), DVec3::splat(10.0)),
            &block(DVec3::new(2.0, 20.0, 0.0), DVec3::new(18.0, 5.0, 10.0)),
        ),
        &block(DVec3::new(2.0, 8.0, 0.0), DVec3::new(6.0, 17.0, 10.0)),
    );
    let s = u(&cube(10.0), &hook);
    validate(&s).unwrap();
    let parts = split_into_manifold(&s).unwrap();
    assert_eq!(parts.len(), 1);
    manifold_part(&parts[0]);
    assert!((volume(&parts[0]) - volume(&s)).abs() < 1e-6);
}

/// Gewöhnliche Körper brauchen keine Trennung und kommen unverändert zurück.
#[test]
fn split_into_manifold_keeps_an_ordinary_body() {
    let c = cube(10.0);
    assert!(!needs_manifold_split(&c));
    let parts = split_into_manifold(&c).unwrap();
    assert_eq!(parts.len(), 1);
    assert_eq!(format!("{:?}", parts[0]), format!("{c:?}"));
    assert!(needs_manifold_split(&edge_sharing_cubes()));
}

/// Lassen sich die Keile nicht bestimmen (Blatt, deckungsgleiche Kopie), gibt es kein Ergebnis
/// statt des ungetrennten Körpers (Task-3-Nachtrag: kein stilles Zurückfallen).
#[test]
fn split_into_manifold_fails_visibly_without_clear_wedges() {
    let fin = polygon(
        &[
            DVec3::new(10.0, 0.0, 0.0),
            DVec3::new(20.0, 0.0, 0.0),
            DVec3::new(20.0, 0.0, 10.0),
            DVec3::new(10.0, 0.0, 10.0),
        ],
        true,
    );
    for (label, s) in [
        ("Blatt", glue(&[cube(10.0), fin])),
        ("Kopie", glue(&[cube(10.0), cube(10.0)])),
    ] {
        assert!(needs_manifold_split(&s), "{label}");
        assert!(split_into_manifold(&s).is_none(), "{label}");
    }
}
