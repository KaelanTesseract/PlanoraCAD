//! Nachbarschaft, Kantenwinkel und konvex/konkav (Teilprojekt 8, Task 1).

use planora_kernel::blend::BlendError;
use planora_kernel::blend::topo::*;
use planora_kernel::*;
use planora_math::{DMat4, DVec2, DVec3, Frame, PI};

fn k() -> AnalyticKernel {
    AnalyticKernel::default()
}

/// Kante zwischen den Flächen mit den Rollen `a` und `b` (Reihenfolge egal).
fn edge_between(s: &Solid, a: &str, b: &str) -> Id<Edge> {
    s.edges
        .iter()
        .map(|(id, _)| id)
        .find(|&id| {
            let names: Vec<String> = edge_uses(s, id)
                .iter()
                .map(|u| face_name(s, u.face))
                .collect();
            names.len() == 2
                && ((names[0] == a && names[1] == b) || (names[0] == b && names[1] == a))
        })
        .unwrap_or_else(|| panic!("keine Kante zwischen {a} und {b}"))
}

fn extrude_polygon(points: &[DVec2], h: f64) -> Solid {
    let profile = Profile {
        outer: ProfileLoop::polygon(points).unwrap(),
        holes: vec![],
    };
    k().extrude(&profile, &Frame::WORLD, h).unwrap()
}

/// L-Profil: konkave senkrechte Kante bei (4, 4) zwischen „Wand 3“ und „Wand 4“.
fn l_profile() -> Solid {
    extrude_polygon(
        &[
            DVec2::new(0.0, 0.0),
            DVec2::new(10.0, 0.0),
            DVec2::new(10.0, 4.0),
            DVec2::new(4.0, 4.0),
            DVec2::new(4.0, 10.0),
            DVec2::new(0.0, 10.0),
        ],
        5.0,
    )
}

#[test]
fn a_box_edge_has_two_sides_and_a_right_convex_angle() {
    let s = k().make_box(DVec3::splat(10.0)).unwrap();
    let e = edge_between(&s, "Deckel", "Wand 1");
    let sides = edge_sides(&s, e, None).unwrap();
    assert_ne!(sides.a.face, sides.b.face);
    let angle = edge_angle(&s, e, &sides).unwrap();
    assert!(angle.convex);
    assert!(
        (angle.interior - PI / 2.0).abs() < 1e-12,
        "{}",
        angle.interior
    );
    // Richtungen in die Flächen hinein stehen senkrecht auf der Kante und zeigen ins Material.
    let edge = &s.edges[e];
    let (wa, wb) = inward_directions(&s, e, &sides, 0.5 * (edge.t0 + edge.t1));
    let dir = edge.curve.tangent(edge.t0).normalize();
    assert!(wa.dot(dir).abs() < 1e-12 && wb.dot(dir).abs() < 1e-12);
    let mid = DVec3::new(5.0, 0.0, 10.0);
    for w in [wa, wb] {
        let p = mid + w * 0.1;
        assert!(p.x > 0.0 && p.y >= -1e-12 && p.z <= 10.0 + 1e-12, "{p:?}");
    }
}

#[test]
fn the_first_face_decides_which_side_is_a() {
    let s = k().make_box(DVec3::splat(10.0)).unwrap();
    let e = edge_between(&s, "Deckel", "Wand 1");
    let uses = edge_uses(&s, e);
    let first = uses[1].face;
    let sides = edge_sides(&s, e, Some(first)).unwrap();
    assert_eq!(sides.a.face, first);
    let unchanged = edge_sides(&s, e, None).unwrap();
    assert_eq!(unchanged.a.face, uses[0].face);
}

#[test]
fn the_inner_edge_of_an_l_profile_is_concave() {
    let s = l_profile();
    let e = edge_between(&s, "Wand 3", "Wand 4");
    let sides = edge_sides(&s, e, None).unwrap();
    let angle = edge_angle(&s, e, &sides).unwrap();
    assert!(!angle.convex);
    assert!(
        (angle.interior - 1.5 * PI).abs() < 1e-12,
        "{}",
        angle.interior
    );
    let outer = edge_between(&s, "Wand 1", "Wand 2");
    let sides = edge_sides(&s, outer, None).unwrap();
    assert!(edge_angle(&s, outer, &sides).unwrap().convex);
}

#[test]
fn seams_and_tangent_edges_are_named() {
    // Naht des Zylindermantels: dieselbe Fläche auf beiden Seiten.
    let c = k().make_cylinder(3.0, 5.0).unwrap();
    let seam = c
        .edges
        .iter()
        .find(|(_, e)| matches!(e.curve, Curve::Line { .. }))
        .map(|(id, _)| id)
        .unwrap();
    assert_eq!(edge_sides(&c, seam, None), Err(BlendError::SeamEdge));
    // Langloch: Gerade geht tangential in den Bogen über.
    let profile = Profile {
        outer: ProfileLoop {
            start: DVec2::ZERO,
            segments: vec![
                Segment::Line {
                    to: DVec2::new(10.0, 0.0),
                },
                Segment::Arc {
                    center: DVec2::new(10.0, 2.0),
                    sweep: PI,
                },
                Segment::Line {
                    to: DVec2::new(0.0, 4.0),
                },
                Segment::Line { to: DVec2::ZERO },
            ],
        },
        holes: vec![],
    };
    let slot = k().extrude(&profile, &Frame::WORLD, 3.0).unwrap();
    let e = edge_between(&slot, "Wand 1", "Wand 2");
    let sides = edge_sides(&slot, e, None).unwrap();
    match edge_angle(&slot, e, &sides) {
        Err(BlendError::NearlyTangent { angle_deg }) => {
            assert!((angle_deg - 180.0).abs() < 1e-6, "{angle_deg}")
        }
        other => panic!("{other:?}"),
    }
    let msg = BlendError::NearlyTangent { angle_deg: 180.0 }.to_string();
    assert!(msg.contains("tangential") && msg.contains("180.0"), "{msg}");
}

#[test]
fn foreign_edges_and_vertices_are_reported() {
    let s = k().make_box(DVec3::ONE).unwrap();
    assert_eq!(
        edge_sides(&s, Id::from_index(999), None),
        Err(BlendError::EdgeNotFound)
    );
    // Jede Ecke eines Quaders hat drei Kanten und drei Flächen.
    for (v, _) in s.vertices.iter() {
        assert_eq!(vertex_edges(&s, v).len(), 3);
        assert_eq!(vertex_faces(&s, v).len(), 3);
    }
}

fn approx(a: DVec3, b: DVec3) -> bool {
    (a - b).length() < 1e-9
}

/// Kante, die zwischen den benannten Flächen liegt und deren Kurve ein Kreis ist.
fn circle_edge_between(s: &Solid, a: &str, b: &str) -> Id<Edge> {
    s.edges
        .iter()
        .map(|(id, _)| id)
        .find(|&id| {
            let e = &s.edges[id];
            let names: Vec<String> = edge_uses(s, id)
                .iter()
                .map(|u| face_name(s, u.face))
                .collect();
            !matches!(e.curve, Curve::Line { .. })
                && names.len() == 2
                && ((names[0] == a && names[1] == b) || (names[0] == b && names[1] == a))
        })
        .unwrap_or_else(|| panic!("keine Kreiskante zwischen {a} und {b}"))
}

fn angle_of(s: &Solid, e: Id<Edge>) -> EdgeAngle {
    let sides = edge_sides(s, e, None).unwrap();
    edge_angle(s, e, &sides).unwrap()
}

#[test]
fn inward_directions_are_pinned_to_the_faces() {
    let s = k().make_box(DVec3::splat(10.0)).unwrap();
    let e = edge_between(&s, "Deckel", "Wand 1");
    let edge = &s.edges[e];
    let t = 0.5 * (edge.t0 + edge.t1);
    for first in [None, Some(edge_uses(&s, e)[1].face)] {
        let sides = edge_sides(&s, e, first).unwrap();
        let (wa, wb) = inward_directions(&s, e, &sides, t);
        let (top, wall) = if face_name(&s, sides.a.face) == "Deckel" {
            (wa, wb)
        } else {
            (wb, wa)
        };
        assert!(approx(top, DVec3::Y), "{top:?}");
        assert!(approx(wall, -DVec3::Z), "{wall:?}");
        let a = edge_angle(&s, e, &sides).unwrap();
        assert!(a.convex && (a.interior - PI / 2.0).abs() < 1e-12);
    }
    // Tauschen der ersten Fläche tauscht A und B und lässt Winkel und Konvexität unverändert.
    let s1 = edge_sides(&s, e, None).unwrap();
    let s2 = edge_sides(&s, e, Some(s1.b.face)).unwrap();
    assert_eq!((s2.a, s2.b), (s1.b, s1.a));
    assert_eq!(
        edge_angle(&s, e, &s1).unwrap(),
        edge_angle(&s, e, &s2).unwrap()
    );
    let (a1, b1) = inward_directions(&s, e, &s1, t);
    let (a2, b2) = inward_directions(&s, e, &s2, t);
    assert!(approx(a1, b2) && approx(b1, a2));
}

#[test]
fn inward_directions_of_a_concave_edge_point_into_the_material_sides() {
    // Konkave Kante des L-Profils bei (4, 4): Wand 3 liegt bei y = 4 (Innenseite zeigt nach -y),
    // Wand 4 bei x = 4 (Innenseite der Fläche zeigt nach +x).
    let s = l_profile();
    let e = edge_between(&s, "Wand 3", "Wand 4");
    let edge = &s.edges[e];
    let sides = edge_sides(&s, e, None).unwrap();
    let (wa, wb) = inward_directions(&s, e, &sides, 0.5 * (edge.t0 + edge.t1));
    let (w3, w4) = if face_name(&s, sides.a.face) == "Wand 3" {
        (wa, wb)
    } else {
        (wb, wa)
    };
    assert!(approx(w3, DVec3::X), "{w3:?}");
    assert!(approx(w4, DVec3::Y), "{w4:?}");
}

#[test]
fn a_stale_first_face_is_refused() {
    let s = k().make_box(DVec3::splat(10.0)).unwrap();
    let e = edge_between(&s, "Deckel", "Wand 1");
    let adjacent: Vec<_> = edge_uses(&s, e).iter().map(|u| u.face).collect();
    let other = s
        .faces
        .iter()
        .map(|(id, _)| id)
        .find(|id| !adjacent.contains(id))
        .unwrap();
    assert!(matches!(
        edge_sides(&s, e, Some(other)),
        Err(BlendError::InvalidInput(m)) if m.contains("grenzt nicht")
    ));
}

#[test]
fn a_cylinder_rim_is_convex_at_a_right_angle() {
    let c = k().make_cylinder(3.0, 5.0).unwrap();
    for cap in ["Boden", "Deckel"] {
        let a = angle_of(&c, circle_edge_between(&c, "Wand 1", cap));
        assert!(a.convex, "{cap}");
        assert!(
            (a.interior - PI / 2.0).abs() < 1e-9,
            "{cap}: {}",
            a.interior
        );
    }
}

#[test]
fn a_hole_rim_is_convex_and_uses_a_reversed_face() {
    // Quader minus Zylinder: die Lochwand hat same_sense == false.
    let b = k().make_box(DVec3::splat(10.0)).unwrap();
    let cy = k().make_cylinder(2.0, 20.0).unwrap();
    let cy = k()
        .transform(&cy, &DMat4::from_translation(DVec3::new(5.0, 5.0, -5.0)))
        .unwrap();
    let hole = k().boolean(&b, &cy, BoolOp::Difference).unwrap();
    assert!(
        hole.faces
            .iter()
            .any(|(_, f)| !f.same_sense && f.tag.as_ref().is_some_and(|t| t.role == "Wand 1"))
    );
    for cap in ["Deckel", "Boden"] {
        let e = hole
            .edges
            .iter()
            .map(|(id, _)| id)
            .find(|&id| {
                let u = edge_uses(&hole, id);
                u.len() == 2
                    && u.iter().any(|x| {
                        !hole.faces[x.face].same_sense && face_name(&hole, x.face) == "Wand 1"
                    })
                    && u.iter().any(|x| face_name(&hole, x.face) == cap)
            })
            .unwrap();
        let a = angle_of(&hole, e);
        // Der Rand eines Lochs ist eine Außenkante des Materials (90°), also konvex.
        assert!(a.convex, "{cap}");
        assert!(
            (a.interior - PI / 2.0).abs() < 1e-9,
            "{cap}: {}",
            a.interior
        );
        // Auch mit vertauschter Reihenfolge dasselbe Ergebnis.
        let sides = edge_sides(&hole, e, None).unwrap();
        let swapped = edge_sides(&hole, e, Some(sides.b.face)).unwrap();
        assert_eq!(edge_angle(&hole, e, &swapped).unwrap(), a);
    }
}

#[test]
fn a_boss_has_a_concave_foot_and_a_convex_rim() {
    let b = k().make_box(DVec3::splat(10.0)).unwrap();
    let cy = k().make_cylinder(2.0, 4.0).unwrap();
    let cy = k()
        .transform(&cy, &DMat4::from_translation(DVec3::new(5.0, 5.0, 10.0)))
        .unwrap();
    let boss = k().boolean(&b, &cy, BoolOp::Union).unwrap();
    let mut convex = 0;
    let mut concave = 0;
    for (id, e) in boss.edges.iter() {
        if matches!(e.curve, Curve::Line { .. }) {
            continue;
        }
        let u = edge_uses(&boss, id);
        if u.len() != 2 || u[0].face == u[1].face {
            continue;
        }
        let a = angle_of(&boss, id);
        if a.convex {
            assert!((a.interior - PI / 2.0).abs() < 1e-9);
            convex += 1;
        } else {
            assert!((a.interior - 1.5 * PI).abs() < 1e-9);
            concave += 1;
        }
    }
    assert_eq!((convex, concave), (1, 1));
}

#[test]
fn a_cone_rim_has_the_slope_angle() {
    let c = k().make_cone(3.0, 5.0).unwrap();
    let rim = c
        .edges
        .iter()
        .map(|(id, _)| id)
        .find(|&id| {
            let u = edge_uses(&c, id);
            u.len() == 2 && u[0].face != u[1].face
        })
        .unwrap();
    let a = angle_of(&c, rim);
    assert!(a.convex);
    // Zwischen Grundfläche und Mantel liegt der Böschungswinkel atan(h / r).
    assert!(
        (a.interior - (5.0_f64).atan2(3.0)).abs() < 1e-9,
        "{}",
        a.interior
    );
}

#[test]
fn the_sphere_seam_is_named() {
    let s = k().make_sphere(3.0).unwrap();
    let (id, _) = s.edges.iter().next().unwrap();
    assert_eq!(edge_sides(&s, id, None), Err(BlendError::SeamEdge));
}

/// Verrunden an Körpern mit Klemmkanten, Schlitzen und Eckenschleifen (TP 5a, Task 5).
/// Fusion (gemessen): Die Kante an vier Flächen lässt sich nicht verrunden (benannter Fehler),
/// eine gewöhnliche Kante desselben Körpers schon.
mod nonmanifold_blend {
    use super::k;
    use planora_i18n::{english, german, tr, with_lang};
    use planora_kernel::blend::BlendError;
    use planora_kernel::blend::topo::edge_sides;
    use planora_kernel::topology::nonmanifold_edges;
    use planora_kernel::*;
    use planora_math::{DMat4, DQuat, DVec3};

    fn cube(size: f64) -> Solid {
        k().make_box(DVec3::splat(size)).unwrap()
    }

    fn moved(s: &Solid, v: DVec3) -> Solid {
        k().transform(s, &DMat4::from_translation(v)).unwrap()
    }

    /// Zwei Würfel 10, Kante an Kante bei x = y = 10 verbunden.
    fn edge_touching_cubes() -> Solid {
        let s = k()
            .boolean(
                &cube(10.0),
                &moved(&cube(10.0), DVec3::new(10.0, 10.0, 0.0)),
                BoolOp::Union,
            )
            .unwrap();
        assert_eq!(nonmanifold_edges(&s).len(), 1);
        s
    }

    /// Die gerade Kante zwischen den Punkten `a` und `b` (Richtung egal).
    fn edge_at(s: &Solid, a: DVec3, b: DVec3) -> Id<Edge> {
        let near = |p: DVec3, q: DVec3| p.distance(q) < 1e-9;
        s.edges
            .iter()
            .find(|(_, e)| {
                let (p, q) = (s.vertices[e.start].point, s.vertices[e.end].point);
                (near(p, a) && near(q, b)) || (near(p, b) && near(q, a))
            })
            .map(|(id, _)| id)
            .unwrap_or_else(|| panic!("keine Kante {a} – {b}"))
    }

    fn request(edge: Id<Edge>, kind: BlendKind) -> BlendRequest {
        BlendRequest {
            edges: vec![BlendEdge {
                edge,
                first_face: None,
            }],
            kind,
            tangent_chain: false,
        }
    }

    fn kinds() -> [BlendKind; 2] {
        [
            BlendKind::Fillet { radius: 1.0 },
            BlendKind::ChamferEqual { distance: 1.0 },
        ]
    }

    fn volume(s: &Solid) -> f64 {
        planora_measure::mass_properties(s, 1e-9, &|| false)
            .unwrap()
            .volume
    }

    /// Ergebnis ist ein gültiger Körper mit einer Schale, oder ein Fehler mit lesbarer Meldung.
    fn valid_or_clear(what: &str, r: Result<Blended, BlendError>) {
        match r.map(|b| b.solid) {
            Ok(s) => {
                validate(&s).unwrap_or_else(|e| panic!("{what}: Prüfung: {e:?}"));
                assert_eq!(s.shells.len(), 1, "{what}");
            }
            Err(e) => {
                let text = e.to_string();
                assert!(!text.trim().is_empty(), "{what}: leere Meldung {e:?}");
            }
        }
    }

    #[test]
    fn a_pinch_edge_has_no_two_sides_and_says_so() {
        let s = edge_touching_cubes();
        let e = nonmanifold_edges(&s)[0];
        for (lang, words) in [
            (
                german(),
                "mehr als zwei Flächen und lässt sich nicht verrunden oder fasen.",
            ),
            (
                english(),
                "more than two faces and cannot be filleted or chamfered.",
            ),
        ] {
            with_lang(&lang, || match edge_sides(&s, e, None) {
                // Keine Eingabe eines ungültigen Körpers (Handtest 3 K6): die Meldung allein.
                Err(err @ BlendError::NotBlendable(_)) => {
                    let m = err.to_string();
                    assert!(m.contains(words), "{m}");
                    assert_eq!(m, tr!("kernel-blend-edge-used-times"));
                }
                other => panic!("{other:?}"),
            });
        }
    }

    #[test]
    fn blending_the_pinch_edge_is_a_named_error() {
        let s = edge_touching_cubes();
        let e = nonmanifold_edges(&s)[0];
        for kind in kinds() {
            with_lang(&german(), || match k().blend(&s, &request(e, kind)) {
                Err(err @ BlendError::NotBlendable(_)) => {
                    assert_eq!(err.to_string(), tr!("kernel-blend-edge-used-times"))
                }
                other => panic!("{:?}", other.map(|_| ())),
            });
        }
    }

    #[test]
    fn fillet_a_normal_edge_of_the_edge_touching_body() {
        let s = edge_touching_cubes();
        // Oberste freie Kante von Würfel 1 bei x = 0, weit weg von der Klemmkante.
        let e = edge_at(&s, DVec3::new(0.0, 0.0, 10.0), DVec3::new(0.0, 10.0, 10.0));
        let r = k()
            .blend(&s, &request(e, BlendKind::Fillet { radius: 1.0 }))
            .unwrap_or_else(|e| panic!("{e:?}"))
            .solid;
        validate(&r).unwrap();
        assert_eq!(r.shells.len(), 1);
        assert_eq!(nonmanifold_edges(&r).len(), 1);
        let removed = (1.0 - std::f64::consts::PI / 4.0) * 10.0;
        let v = volume(&r);
        assert!((v - (2000.0 - removed)).abs() < 1e-3, "{v}");
        // Fase derselben Kante.
        let c = k()
            .blend(&s, &request(e, BlendKind::ChamferEqual { distance: 1.0 }))
            .unwrap_or_else(|e| panic!("{e:?}"))
            .solid;
        validate(&c).unwrap();
        assert!((volume(&c) - 1995.0).abs() < 1e-6);
    }

    #[test]
    fn blend_an_edge_ending_at_the_pinch_vertex() {
        let s = edge_touching_cubes();
        // Oberkante von Würfel 1 auf x = 10, sie endet in der Klemmecke (10, 10, 10); dazu die
        // Kante von Würfel 2 auf y = 10, die dort ebenfalls endet.
        let edges = [
            edge_at(
                &s,
                DVec3::new(10.0, 0.0, 10.0),
                DVec3::new(10.0, 10.0, 10.0),
            ),
            edge_at(
                &s,
                DVec3::new(10.0, 10.0, 10.0),
                DVec3::new(20.0, 10.0, 10.0),
            ),
        ];
        // Fusion (gemessen): Rundung und Fase schlagen dort fehl; eigene, klare Meldung.
        for e in edges {
            for kind in kinds() {
                for (lang, words) in [(german(), "nur berühren"), (english(), "only touch")] {
                    with_lang(&lang, || match k().blend(&s, &request(e, kind.clone())) {
                        Err(err @ BlendError::NotBlendable(_)) => {
                            let m = err.to_string();
                            assert!(m.contains(words), "{m}");
                            assert_eq!(m, tr!("kernel-blend-edge-ends-at-touch"));
                        }
                        other => panic!("{:?}", other.map(|_| ())),
                    });
                }
            }
        }
    }

    /// Quadratisches Prisma (Seite `side`), um 45° um z gedreht, dessen senkrechte Kante bei
    /// (10, 5, `z0` … `z0` + `side`) die Fläche x = 10 von Würfel 10 berührt (Schlitz).
    fn slit_body(side: f64, z0: f64) -> Solid {
        let r = DMat4::from_rotation_z(std::f64::consts::FRAC_PI_4);
        let b = k().make_box(DVec3::splat(side)).unwrap();
        let c = k().transform(&b, &r).unwrap();
        let corner = r.transform_point3(DVec3::new(0.0, side, 0.0));
        let p = moved(&c, DVec3::new(10.0, 5.0, z0) - corner);
        k().boolean(&cube(10.0), &p, BoolOp::Union).unwrap()
    }

    /// Würfel 10 und ein zweiter, gedreht, der mit einer Ecke die Mitte der Fläche x = 10 berührt
    /// (Eckenschleife).
    fn vertex_loop_body() -> Solid {
        let q = DQuat::from_rotation_arc(DVec3::ONE.normalize(), DVec3::X);
        let c = k().transform(&cube(10.0), &DMat4::from_quat(q)).unwrap();
        let c = moved(&c, DVec3::new(10.0, 5.0, 5.0));
        k().boolean(&cube(10.0), &c, BoolOp::Union).unwrap()
    }

    /// Kanten von Würfel 1, die an seine Fläche x = 10 grenzen: oben (z = 10) und vorn (y = 0),
    /// auch wenn sie dort geteilt sind.
    fn rim_edges_of_x10(s: &Solid) -> Vec<Id<Edge>> {
        let on =
            |p: DVec3| (p.x - 10.0).abs() < 1e-9 && ((p.z - 10.0).abs() < 1e-9 || p.y.abs() < 1e-9);
        let same_line = |p: DVec3, q: DVec3| {
            ((p.z - 10.0).abs() < 1e-9 && (q.z - 10.0).abs() < 1e-9)
                || (p.y.abs() < 1e-9 && q.y.abs() < 1e-9)
        };
        s.edges
            .iter()
            .filter(|(_, e)| {
                let (p, q) = (s.vertices[e.start].point, s.vertices[e.end].point);
                on(p) && on(q) && same_line(p, q) && p.distance(q) > 1e-9
            })
            .map(|(id, _)| id)
            .collect()
    }

    /// Eine Eckenschleife zählt nicht als Loch (`face_geom` lässt sie weg). Steht sie vor dem Loch
    /// (eigene Körper hängen sie hinten an, eingelesene nicht immer), muss dessen Rand trotzdem
    /// zu seiner Rundung finden: gleiches Volumen in beiden Reihenfolgen.
    #[test]
    fn a_vertex_loop_before_the_hole_does_not_shift_the_rounding() {
        let plate = k().make_box(DVec3::new(30.0, 30.0, 10.0)).unwrap();
        let drill = moved(
            &k().make_cylinder(3.0, 20.0).unwrap(),
            DVec3::new(15.0, 15.0, -5.0),
        );
        let holed = k().boolean(&plate, &drill, BoolOp::Difference).unwrap();
        // Ein auf die Ecke gestellter Würfel berührt die Deckfläche neben dem Loch.
        let q = DQuat::from_rotation_arc(DVec3::ONE.normalize(), DVec3::Z);
        let c = k().transform(&cube(3.0), &DMat4::from_quat(q)).unwrap();
        let c = moved(&c, DVec3::new(5.0, 5.0, 10.0));
        let after = k().boolean(&holed, &c, BoolOp::Union).unwrap();
        let (top, _) = after
            .faces
            .iter()
            .find(|(_, f)| f.inner.iter().any(|l| after.is_vertex_loop(l)))
            .unwrap();
        assert_eq!(after.faces[top].inner.len(), 2);
        let mut before = after.clone();
        before.faces[top].inner.reverse();
        assert_ne!(
            after.is_vertex_loop(&after.faces[top].inner[0]),
            before.is_vertex_loop(&before.faces[top].inner[0])
        );
        for kind in kinds() {
            let volume = |s: &Solid| {
                validate(s).unwrap();
                let rim = s
                    .edges
                    .iter()
                    .find(|(_, e)| {
                        matches!(e.curve, Curve::Circle { .. })
                            && (e.curve.point(e.t0).z - 10.0).abs() < 1e-9
                    })
                    .unwrap()
                    .0;
                let b = k().blend(s, &request(rim, kind.clone())).unwrap();
                validate(&b.solid).unwrap();
                planora_measure::mass_properties(&b.solid, 1e-9, &|| false)
                    .unwrap()
                    .volume
            };
            let (a, b) = (volume(&after), volume(&before));
            assert!((a - b).abs() < 1e-9, "{a} / {b}");
        }
    }

    #[test]
    fn blend_edges_of_a_face_with_a_slit_or_vertex_loop() {
        for (what, s, n) in [
            ("Schlitz innen", slit_body(5.0, 2.0), 2),
            // Die Berührkante läuft z = 5 … 15 und endet auf der Oberkante, die sie teilt.
            ("Schlitz vom Rand", slit_body(10.0, 5.0), 3),
            ("Eckenschleife", vertex_loop_body(), 2),
        ] {
            validate(&s).unwrap();
            let edges = rim_edges_of_x10(&s);
            assert_eq!(edges.len(), n, "{what}");
            for e in edges {
                for kind in kinds() {
                    valid_or_clear(what, k().blend(&s, &request(e, kind)));
                }
            }
        }
    }
}
