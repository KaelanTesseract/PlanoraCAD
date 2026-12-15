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
    assert!(
        matches!(validate(&open), Err(ValidationError::EdgeUseCount(_, n)) if n % 2 == 1),
        "{:?}",
        validate(&open)
    );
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
