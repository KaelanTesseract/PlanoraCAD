//! Schnittkonturen eines Körpers mit einer Ebene: Kanten, Regionen mit Löchern, Fehlerfälle.

use planora_kernel::blend::blend;
use planora_kernel::boolean::{BoolOp, SectionError, SsiSabotage, set_ssi_sabotage_for_tests};
use planora_kernel::primitives::{make_box, make_cone, make_cylinder};
use planora_kernel::thread_form::{ThreadCut, ThreadForm, insert_thread};
use planora_kernel::{
    AnalyticKernel, BlendEdge, BlendKind, BlendRequest, Curve, Kernel, Profile, ProfileLoop,
    Segment, Solid, Surface, extrude,
};
use planora_math::nurbs::NurbsCurve;
use planora_math::{DMat4, DVec2, DVec3, Frame, PI, TAU, Tolerance};
use planora_measure::{
    Center, ContourError, Element, center, closest, contour_from_pieces, curve_length, full_turn,
    profile_area, profile_length, rings_contain, section_contour, section_contour_partial,
    section_polylines_for_tests,
};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

fn tol() -> Tolerance {
    Tolerance::default()
}

fn k() -> AnalyticKernel {
    AnalyticKernel::default()
}

fn moved(s: &Solid, by: DVec3) -> Solid {
    k().transform(s, &DMat4::from_translation(by)).unwrap()
}

fn rel(a: f64, b: f64, eps: f64) {
    assert!((a - b).abs() <= eps * b.abs().max(1.0), "{a} statt {b}");
}

fn at_z(z: f64) -> Frame {
    Frame::from_origin_normal(DVec3::new(0.0, 0.0, z), DVec3::Z)
}

#[test]
fn box_gives_one_region_with_four_edges() {
    let b = make_box(DVec3::new(40.0, 20.0, 10.0), &tol()).unwrap();
    let plane = at_z(5.0);
    let c = section_contour(&b, &plane, &tol()).unwrap();
    assert_eq!(c.edges.len(), 4);
    assert_eq!(c.regions.len(), 1);
    assert_eq!(c.regions[0].loops.len(), 1);
    rel(profile_area(&c.regions[0].loops, &c.frame), 800.0, 1e-9);
}

#[test]
fn cylinder_with_bore_gives_ring_region() {
    let (big, small) = (10.0, 4.0);
    let cyl = make_cylinder(big, 20.0, &tol()).unwrap();
    let bore = moved(
        &make_cylinder(small, 30.0, &tol()).unwrap(),
        DVec3::new(0.0, 0.0, -5.0),
    );
    let ring = k().boolean(&cyl, &bore, BoolOp::Difference).unwrap();
    let c = section_contour(&ring, &at_z(10.0), &tol()).unwrap();
    assert_eq!(c.regions.len(), 1);
    let r = &c.regions[0];
    assert_eq!(r.loops.len(), 2);
    rel(
        profile_area(&r.loops, &c.frame),
        PI * (big * big - small * small),
        1e-9,
    );
    let edge = |l: &Vec<(Curve, f64, f64)>| {
        let (curve, t0, t1) = l[0].clone();
        Element::Curve { curve, t0, t1 }
    };
    let d = closest(&edge(&r.loops[0]), &edge(&r.loops[1]), &|| false).unwrap();
    rel(d.distance, big - small, 1e-6);
}

#[test]
fn oblique_plane_through_box_closed() {
    // Neigung 30° um die x-Achse durch die Mitte: Parallelogramm (vier Ecken), 40 × 20.
    let b = make_box(DVec3::new(40.0, 20.0, 10.0), &tol()).unwrap();
    let a = 30f64.to_radians();
    let plane = Frame::from_origin_normal(
        DVec3::new(20.0, 10.0, 5.0),
        DVec3::new(0.0, -a.sin(), a.cos()),
    );
    let c = section_contour(&b, &plane, &tol()).unwrap();
    assert_eq!(c.edges.len(), 4);
    assert_eq!(c.regions.len(), 1);
    rel(profile_area(&c.regions[0].loops, &c.frame), 800.0, 1e-9);

    // Würfel 10, Ebene x + y + z = 15: regelmäßiges Sechseck mit Seite 5·√2.
    let cube = make_box(DVec3::splat(10.0), &tol()).unwrap();
    let hex = Frame::from_origin_normal(DVec3::splat(5.0), DVec3::ONE);
    let c = section_contour(&cube, &hex, &tol()).unwrap();
    assert_eq!(c.edges.len(), 6);
    assert_eq!(c.regions.len(), 1);
    rel(
        profile_area(&c.regions[0].loops, &c.frame),
        3.0 * 3f64.sqrt() / 2.0 * 50.0,
        1e-9,
    );
}

#[test]
fn cone_section_is_ellipse() {
    // Kegel r = 10, h = 20 (Spitze oben), Ebene um θ geneigt durch (0, 0, 10).
    let cone = make_cone(10.0, 20.0, &tol()).unwrap();
    let theta = 10f64.to_radians();
    let plane = Frame::from_origin_normal(
        DVec3::new(0.0, 0.0, 10.0),
        DVec3::new(theta.sin(), 0.0, theta.cos()),
    );
    let c = section_contour(&cone, &plane, &tol()).unwrap();
    assert_eq!(c.regions.len(), 1);
    assert_eq!(c.regions[0].loops.len(), 1);
    let (kk, d, t) = (0.5, 10.0, theta.tan());
    let x1 = kk * d / (1.0 - kk * t);
    let x2 = -kk * d / (1.0 + kk * t);
    let a = (x1 - x2) / (2.0 * theta.cos());
    let xc = 0.5 * (x1 + x2);
    let b = ((kk * (d + t * xc)).powi(2) - xc * xc).sqrt();
    rel(
        profile_area(&c.regions[0].loops, &c.frame),
        PI * a * b,
        1e-3,
    );
}

#[test]
fn two_separate_regions_when_plane_cuts_u_shape() {
    let b = make_box(DVec3::new(40.0, 20.0, 10.0), &tol()).unwrap();
    let slot = moved(
        &make_box(DVec3::new(10.0, 30.0, 10.0), &tol()).unwrap(),
        DVec3::new(15.0, -5.0, 3.0),
    );
    let u = k().boolean(&b, &slot, BoolOp::Difference).unwrap();
    let c = section_contour(&u, &at_z(6.0), &tol()).unwrap();
    assert_eq!(c.regions.len(), 2);
    assert_eq!(c.edges.len(), 8);
    let total: f64 = c
        .regions
        .iter()
        .map(|r| profile_area(&r.loops, &c.frame))
        .sum();
    rel(total, 2.0 * 15.0 * 20.0, 1e-9);
    // Unterhalb des Schlitzes ist es ein Stück.
    let c = section_contour(&u, &at_z(1.5), &tol()).unwrap();
    assert_eq!(c.regions.len(), 1);
}

#[test]
fn in_plane_face_gives_no_contour() {
    let b = make_box(DVec3::new(40.0, 20.0, 10.0), &tol()).unwrap();
    for z in [10.0, 0.0] {
        let c = section_contour(&b, &at_z(z), &tol()).unwrap();
        assert!(c.edges.is_empty() && c.regions.is_empty(), "z = {z}");
    }
}

#[test]
fn touching_plane_gives_empty() {
    // Zylinder: Ebene tangential an der Mantelfläche, und Ebene ganz daneben.
    let cyl = make_cylinder(5.0, 10.0, &tol()).unwrap();
    for x in [5.0, 50.0] {
        let plane = Frame::from_origin_normal(DVec3::new(x, 0.0, 0.0), DVec3::X);
        let c = section_contour(&cyl, &plane, &tol()).unwrap();
        assert!(c.edges.is_empty() && c.regions.is_empty(), "x = {x}");
    }
}

/// Lässt jeden Freiformschnitt in der Nähe von `center` scheitern, solange `work` läuft.
fn without_freeform<R>(center: DVec3, work: impl FnOnce() -> R) -> R {
    set_ssi_sabotage_for_tests(Some(SsiSabotage {
        center,
        radius: 1.0,
        cut: true,
        on_retry: true,
    }));
    let done = work();
    set_ssi_sabotage_for_tests(None);
    done
}

/// T-C8: Ebenen durch modellierte Gänge ergeben geschlossene Konturen mit dem richtigen Inhalt.
#[test]
fn planes_cut_through_modeled_turns() {
    let form = ThreadForm {
        crest: 4.925,
        root: 4.0705,
        flank: 4.464,
        pitch: 1.5,
        half_angle: 30f64.to_radians(),
        right_handed: true,
    };
    let bolt = make_cylinder(form.crest, 12.0, &tol()).unwrap();
    let round = |f: &planora_kernel::Face| matches!(f.surface, Surface::Cylinder { .. });
    let wall = bolt.faces.iter().find(|(_, f)| round(f)).unwrap().0;
    let cut = ThreadCut {
        form,
        start: 0.0,
        end: 12.0,
    };
    let bolt = insert_thread(&bolt, wall, &cut, &tol(), None).unwrap();
    let inside = |plane: &Frame| {
        let c = section_contour(&bolt, plane, &tol()).unwrap();
        assert_eq!(c.regions.len(), 1);
        let loops: Vec<_> = c.regions[0].loops.clone();
        profile_area(&loops, plane)
    };
    // Quer: der Querschnitt des Gewindes, in jeder Höhe gleich.
    let (a, b) = (form.half_width(form.crest), form.half_width(form.root));
    let (r, q) = (form.crest, form.root);
    let across = r * r * a
        + q * q * (PI - b)
        + (q - r).abs() * (r * r + r * q + q * q) / 3.0 * (b - a).abs() / (r - q).abs();
    for z in [2.0, 5.3, 9.9] {
        rel(inside(&at_z(z)), across, 1e-4);
    }
    // Längs durch die Achse: das Band minus beiderseits acht Nuten (Trapez).
    let along = Frame::from_origin_normal(DVec3::ZERO, DVec3::X);
    let depth = r - q;
    let width = |x: f64| form.pitch * (1.0 - form.half_width(x) / PI);
    let groove = depth * 0.5 * (width(r) + width(q));
    rel(inside(&along), 24.0 * r - 16.0 * groove, 2e-3);
    // Daneben und schräg: geschlossen, mehr ist nicht nachgerechnet.
    inside(&Frame::from_origin_normal(
        DVec3::new(0.0, 1.3, 0.0),
        DVec3::Y,
    ));
    let tilt = DVec3::new(0.3, 0.1, 1.0).normalize();
    inside(&Frame::from_origin_normal(DVec3::new(0.0, 0.0, 6.0), tilt));
}

#[test]
fn freeform_body_is_cut_or_returns_section_error() {
    let circle =
        NurbsCurve::elliptic_arc(DVec3::ZERO, DVec3::X * 5.0, DVec3::Y * 5.0, 0.0, TAU).unwrap();
    let profile = Profile {
        outer: ProfileLoop::nurbs_loop(circle).unwrap(),
        holes: vec![],
    };
    let s = extrude(&profile, &Frame::WORLD, 10.0, &tol()).unwrap();
    let whole = section_contour(&s, &at_z(5.0), &tol()).unwrap();
    assert_eq!(whole.regions.len(), 1);
    let on_edge = DVec3::new(-5.0, 0.0, 5.0);
    let err = without_freeform(on_edge, || section_contour(&s, &at_z(5.0), &tol())).unwrap_err();
    assert!(
        matches!(err, ContourError::Section(SectionError::Freeform(_))),
        "{err:?}"
    );
}

/// Quader 40 × 40 × 20 mit Bohrung r 8 (Achse z) und Rundung r 2 an der oberen Bohrungskante.
fn filleted_bore() -> Solid {
    let b = moved(
        &make_box(DVec3::new(40.0, 40.0, 20.0), &tol()).unwrap(),
        DVec3::new(-20.0, -20.0, 0.0),
    );
    let bore = moved(
        &make_cylinder(8.0, 30.0, &tol()).unwrap(),
        DVec3::new(0.0, 0.0, -5.0),
    );
    let drilled = k().boolean(&b, &bore, BoolOp::Difference).unwrap();
    let edge = drilled
        .edges
        .iter()
        .find(|(_, e)| {
            matches!(&e.curve, Curve::Circle { frame, radius }
                if (*radius - 8.0).abs() < 1e-9 && (frame.origin.z - 20.0).abs() < 1e-9)
        })
        .map(|(id, _)| id)
        .expect("upper bore edge");
    let req = BlendRequest {
        edges: vec![BlendEdge {
            edge,
            first_face: None,
        }],
        kind: BlendKind::Fillet { radius: 2.0 },
        tangent_chain: false,
    };
    blend(&drilled, &req, &tol()).unwrap().solid
}

#[test]
fn filleted_bore_oblique_plane_gives_closed_contour() {
    // Schräge Ebene durch die Rundung (Torusfläche) einer Bohrung: Seit TP 10 Paket 2 schneidet
    // der Kern den Torus in allgemeiner Lage (Freiform-Toleranz), die Kontur schließt sich.
    let solid = filleted_bore();
    assert!(
        solid
            .faces
            .iter()
            .any(|(_, f)| matches!(f.surface, Surface::Torus { .. })),
        "fillet must be a torus face"
    );
    let n = DVec3::new(0.3, 0.1, 1.0).normalize();
    let plane = Frame::from_origin_normal(DVec3::new(9.0, 0.0, 19.0), n);
    let c = section_contour(&solid, &plane, &tol()).unwrap();
    assert!(!c.regions.is_empty(), "{c:?}");
    assert!(
        c.edges
            .iter()
            .any(|(curve, _, _)| matches!(curve, Curve::Nurbs(_))),
        "Torusstück über den Freiformweg"
    );
    for (curve, t0, t1) in &c.edges {
        for q in [*t0, *t1] {
            let d = plane.z.dot(curve.point(q) - plane.origin).abs();
            assert!(d < 2e-5, "Abstand {d}");
        }
    }
}

#[test]
fn partial_contour_keeps_open_edges() {
    // 20 × 20 in xy, rechte Seite eine NURBS-Kurve von (20, 0) nach (20, 20), extrudiert 10.
    let curve = NurbsCurve::new(
        3,
        vec![0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0],
        vec![
            DVec3::new(20.0, 0.0, 0.0),
            DVec3::new(25.0, 5.0, 0.0),
            DVec3::new(25.0, 15.0, 0.0),
            DVec3::new(20.0, 20.0, 0.0),
        ],
        vec![1.0; 4],
    )
    .unwrap();
    let profile = Profile {
        outer: ProfileLoop {
            start: DVec2::ZERO,
            segments: vec![
                Segment::Line {
                    to: DVec2::new(20.0, 0.0),
                },
                Segment::Nurbs {
                    curve: Arc::new(curve),
                },
                Segment::Line {
                    to: DVec2::new(0.0, 20.0),
                },
                Segment::Line { to: DVec2::ZERO },
            ],
        },
        holes: vec![],
    };
    let s = extrude(&profile, &Frame::WORLD, 10.0, &tol()).unwrap();
    let plane = Frame::from_origin_normal(DVec3::new(0.0, 10.0, 0.0), DVec3::Y);
    let whole = section_contour_partial(&s, &plane, &tol(), None).unwrap();
    assert!(whole.missing.is_empty());
    assert_eq!(whole.contour.regions.len(), 1);
    // Scheitert die Freiformfläche, bleiben die übrigen Kanten.
    let on_side = DVec3::new(23.75, 10.0, 5.0);
    let p = without_freeform(on_side, || {
        section_contour_partial(&s, &plane, &tol(), None)
    });
    let p = p.unwrap();
    assert_eq!(p.missing.len(), 1, "{:?}", p.missing);
    assert!(matches!(p.missing[0], SectionError::Freeform(_)));
    assert_eq!(p.contour.edges.len(), 3);
    assert!(p.contour.regions.is_empty());
    let err = without_freeform(on_side, || section_contour(&s, &plane, &tol())).unwrap_err();
    assert!(
        matches!(err, ContourError::Section(SectionError::Freeform(_))),
        "{err:?}"
    );
}

#[test]
fn partial_without_missing_faces_is_strict() {
    let b = make_box(DVec3::new(40.0, 20.0, 10.0), &tol()).unwrap();
    let p = section_contour_partial(&b, &at_z(5.0), &tol(), None).unwrap();
    assert!(p.missing.is_empty());
    assert_eq!(p.contour.regions.len(), 1);
    assert_eq!(p.contour.regions[0].loops.len(), 1);
    assert_eq!(p.contour.edges.len(), 4);
    rel(
        profile_area(&p.contour.regions[0].loops, &p.contour.frame),
        800.0,
        1e-9,
    );
}

#[test]
fn cancelled_contour_is_reported() {
    let b = make_box(DVec3::new(40.0, 20.0, 10.0), &tol()).unwrap();
    let cancel = AtomicBool::new(true);
    let err = section_contour_partial(&b, &at_z(5.0), &tol(), Some(&cancel)).unwrap_err();
    assert_eq!(err, ContourError::Cancelled);
}

#[test]
fn rings_contain_matches_contains() {
    let c = section_contour(&tube(), &at_z(10.0), &tol()).unwrap();
    let region = &c.regions[0];
    let before = section_polylines_for_tests();
    let rings = region.rings(&c.frame, &tol());
    assert_eq!(section_polylines_for_tests(), before + 1);
    let mut inside = 0;
    for i in 0..50 {
        let (gx, gy) = (i % 10, i / 10);
        let p = DVec3::new(
            -11.0 + 2.4 * f64::from(gx),
            -9.0 + 4.0 * f64::from(gy),
            10.0,
        );
        let want = region.contains(&c.frame, p, &tol());
        assert_eq!(rings_contain(&rings, &c.frame, p), want, "{p:?}");
        inside += usize::from(want);
    }
    assert!(inside > 0 && inside < 50, "grid must hit ring and outside");
}

#[test]
fn contains_respects_holes() {
    let cyl = make_cylinder(10.0, 20.0, &tol()).unwrap();
    let bore = moved(
        &make_cylinder(4.0, 30.0, &tol()).unwrap(),
        DVec3::new(0.0, 0.0, -5.0),
    );
    let ring = k().boolean(&cyl, &bore, BoolOp::Difference).unwrap();
    let plane = at_z(10.0);
    let c = section_contour(&ring, &plane, &tol()).unwrap();
    let r = &c.regions[0];
    let t = tol();
    assert!(
        !r.contains(&c.frame, DVec3::new(1.0, 1.0, 10.0), &t),
        "Loch"
    );
    assert!(r.contains(&c.frame, DVec3::new(7.0, 0.0, 10.0), &t), "Ring");
    assert!(
        !r.contains(&c.frame, DVec3::new(12.0, 0.0, 10.0), &t),
        "außen"
    );
    assert!(
        r.contains(&c.frame, DVec3::new(-6.0, -3.0, 10.0), &t),
        "Ring 2"
    );
}

/// Gerades Stück von `a` nach `b`.
fn line(a: DVec3, b: DVec3) -> planora_measure::Seg {
    let d = b - a;
    (
        Curve::Line {
            origin: a,
            dir: d.normalize(),
        },
        0.0,
        d.length(),
    )
}

/// Geschlossener Linienzug durch `pts` als Stücke.
fn polygon(pts: &[DVec3]) -> Vec<planora_measure::Seg> {
    (0..pts.len())
        .map(|i| line(pts[i], pts[(i + 1) % pts.len()]))
        .collect()
}

#[test]
fn loops_touching_at_a_vertex_are_not_guessed() {
    // Zwei Quadrate, die sich nur in (1, 1) berühren: An dieser Ecke passen zwei Fortsetzungen.
    let p = |x: f64, y: f64| DVec3::new(x, y, 0.0);
    let a = polygon(&[p(0.0, 0.0), p(1.0, 0.0), p(1.0, 1.0), p(0.0, 1.0)]);
    let b = polygon(&[p(1.0, 1.0), p(2.0, 1.0), p(2.0, 2.0), p(1.0, 2.0)]);
    // Jede Reihenfolge, auch wenn die Kette genau an der Berührecke beginnt.
    for pieces in [
        [a.clone(), b.clone()].concat(),
        [b.clone(), a.clone()].concat(),
        [a[2..].to_vec(), b.clone(), a[..2].to_vec()].concat(),
    ] {
        let err = contour_from_pieces(pieces, &at_z(0.0), &tol()).unwrap_err();
        assert_eq!(err, ContourError::NotClosed);
    }
    // Getrennte Quadrate bleiben zwei Regionen.
    let c = polygon(&[p(3.0, 3.0), p(4.0, 3.0), p(4.0, 4.0), p(3.0, 4.0)]);
    let ok = contour_from_pieces([a, c].concat(), &at_z(0.0), &tol()).unwrap();
    assert_eq!(ok.regions.len(), 2);
}

#[test]
fn nurbs_pieces_close_within_the_node_tolerance_lines_do_not() {
    // Quadrat 10 × 10; die rechte Seite endet je 1,5e-5 neben den Ecken: als NURBS-Stück
    // (numerischer Schnittrechner) schließt sie, als Linie nicht (exakte Stücke: `tol.linear`).
    let p = |x: f64, y: f64| DVec3::new(x, y, 0.0);
    let off = 1.5e-5;
    let rest = vec![
        line(p(0.0, 0.0), p(10.0, 0.0)),
        line(p(10.0, 10.0), p(0.0, 10.0)),
        line(p(0.0, 10.0), p(0.0, 0.0)),
    ];
    let (a, b) = (p(10.0 + off, 0.0), p(10.0, 10.0 - off));
    let nurbs = NurbsCurve::new(1, vec![0.0, 0.0, 1.0, 1.0], vec![a, b], vec![1.0; 2]).unwrap();
    let side = (Curve::Nurbs(Arc::new(nurbs)), 0.0, 1.0);
    let ok = contour_from_pieces([rest.clone(), vec![side]].concat(), &at_z(0.0), &tol()).unwrap();
    assert_eq!(ok.regions.len(), 1);
    let err =
        contour_from_pieces([rest, vec![line(a, b)]].concat(), &at_z(0.0), &tol()).unwrap_err();
    assert_eq!(err, ContourError::NotClosed);
}

#[test]
fn degenerate_ring_is_not_closed_instead_of_panic() {
    // Ein Stück der Länge 0 schließt sich sofort, umschließt aber keine Fläche.
    let p = DVec3::new(1.0, 1.0, 0.0);
    let pieces = vec![(
        Curve::Line {
            origin: p,
            dir: DVec3::X,
        },
        0.0,
        0.0,
    )];
    let err = contour_from_pieces(pieces, &at_z(0.0), &tol()).unwrap_err();
    assert_eq!(err, ContourError::NotClosed);
    // Keine Stücke: leerer Schnitt, kein Fehler.
    let empty = contour_from_pieces(Vec::new(), &at_z(0.0), &tol()).unwrap();
    assert!(empty.edges.is_empty() && empty.regions.is_empty());
}

#[test]
fn edge_paths_follow_the_edges() {
    let cyl = make_cylinder(10.0, 20.0, &tol()).unwrap();
    let c = section_contour(&cyl, &at_z(10.0), &tol()).unwrap();
    let paths = c.edge_paths(0.01);
    assert!(!paths.is_empty());
    for p in paths.iter().flatten() {
        rel(p.truncate().length(), 10.0, 1e-9);
        assert!((p.z - 10.0).abs() < 1e-9);
    }
    // Sehnenabstand 0,01 bei r = 10: mindestens π / acos(1 − 0,001) ≈ 70 Stücke.
    let points: usize = paths.iter().map(Vec::len).sum();
    assert!(points > 70, "{points}");
}

// ---------------------------------------------------------------------------------------------
// Messen auf dem Schnitt (Task 10): Kanten und Regionen als `Element::Curve` und
// `Element::Profile`.
// ---------------------------------------------------------------------------------------------

/// Rohr außen R 10, innen r 8, z 0..20.
fn tube() -> Solid {
    let outer = make_cylinder(10.0, 20.0, &tol()).unwrap();
    let bore = moved(
        &make_cylinder(8.0, 30.0, &tol()).unwrap(),
        DVec3::new(0.0, 0.0, -5.0),
    );
    k().boolean(&outer, &bore, BoolOp::Difference).unwrap()
}

fn curve_element(s: &(Curve, f64, f64)) -> Element {
    let (curve, t0, t1) = s.clone();
    Element::Curve { curve, t0, t1 }
}

#[test]
fn tube_wall_thickness_between_two_section_circles() {
    let c = section_contour(&tube(), &at_z(10.0), &tol()).unwrap();
    let radius = |s: &(Curve, f64, f64)| match &s.0 {
        Curve::Circle { radius, .. } => *radius,
        other => panic!("kein Kreis: {other:?}"),
    };
    let outer = c
        .edges
        .iter()
        .find(|e| (radius(e) - 10.0).abs() < 1e-9)
        .expect("Außenkreis");
    let inner = c
        .edges
        .iter()
        .find(|e| (radius(e) - 8.0).abs() < 1e-9)
        .expect("Innenkreis");
    let d = closest(&curve_element(outer), &curve_element(inner), &|| false).unwrap();
    rel(d.distance, 2.0, 1e-9);
    assert!((d.a.z - 10.0).abs() < 1e-9 && (d.b.z - 10.0).abs() < 1e-9);
}

#[test]
fn region_area_and_perimeter_of_ring() {
    let c = section_contour(&tube(), &at_z(10.0), &tol()).unwrap();
    assert_eq!(c.regions.len(), 1);
    let loops = &c.regions[0].loops;
    rel(profile_area(loops, &c.frame), PI * (100.0 - 64.0), 1e-9);
    rel(profile_length(loops), TAU * (10.0 + 8.0), 1e-9);
    // Als Element: dieselbe Fläche, Abstand zum Außenkreis null.
    let region = Element::Profile {
        loops: loops.clone(),
        frame: c.frame,
    };
    let outer = curve_element(&loops[0][0]);
    let d = closest(&region, &outer, &|| false).unwrap();
    assert!(d.distance < 1e-9, "{}", d.distance);
}

#[test]
fn section_edge_radius_of_arc() {
    // Halber Zylinder (x ≥ 0): die Schnittkante ist ein Halbkreisbogen R 10 und eine Strecke.
    let cyl = make_cylinder(10.0, 20.0, &tol()).unwrap();
    let half = moved(
        &make_box(DVec3::new(20.0, 40.0, 30.0), &tol()).unwrap(),
        DVec3::new(0.0, -20.0, -5.0),
    );
    let body = k().boolean(&cyl, &half, BoolOp::Intersection).unwrap();
    let c = section_contour(&body, &at_z(10.0), &tol()).unwrap();
    assert_eq!(c.edges.len(), 2, "{:?}", c.edges);
    let arc = c
        .edges
        .iter()
        .find(|e| matches!(e.0, Curve::Circle { .. }))
        .expect("Bogen");
    let e = curve_element(arc);
    let Some((Center::Point(m), r)) = center(&e) else {
        panic!("keine Mitte");
    };
    rel(r, 10.0, 1e-9);
    assert!((m - DVec3::new(0.0, 0.0, 10.0)).length() < 1e-9, "{m}");
    rel(curve_length(&arc.0, arc.1, arc.2), PI * 10.0, 1e-9);
    assert!(!full_turn(arc.1, arc.2));
}

/// Handtest Paket 2: Quader mit Bohrung, obere Bohrungskante mit R 2 verrundet (Torusfläche),
/// Schnitt parallel zur Bohrungsachse knapp neben ihr. Die Torus-Stücke kommen aus dem numerischen
/// Schnittrechner und enden nur auf die Freiform-Toleranz genau an den exakten Nachbarkanten; die
/// Kontur muss sich trotzdem schließen.
#[test]
fn filleted_hole_cut_parallel_to_its_axis_closes() {
    let b = moved(&make_box_solid(), DVec3::new(40.0, 0.0, 0.0));
    let c = moved(
        &k().make_cylinder(5.0, 30.0).unwrap(),
        DVec3::new(59.975, 14.99, -5.0),
    );
    let h = k().boolean(&b, &c, BoolOp::Difference).unwrap();
    let rim = h
        .edges
        .iter()
        .find(|(_, e)| {
            matches!(e.curve, Curve::Circle { frame, .. } if (frame.origin.z - 20.0).abs() < 1e-9)
        })
        .map(|(id, _)| id)
        .expect("hole rim on the top face");
    let f = k()
        .blend(
            &h,
            &BlendRequest {
                edges: vec![BlendEdge {
                    edge: rim,
                    first_face: None,
                }],
                kind: BlendKind::Fillet { radius: 2.0 },
                tangent_chain: false,
            },
        )
        .unwrap()
        .solid;
    for y in [13.5, 14.0, 16.0] {
        for n in [DVec3::Y, -DVec3::Y] {
            let frame = Frame::from_origin_normal(DVec3::new(0.0, y, 0.0), n);
            let r = section_contour_partial(&f, &frame, &tol(), None)
                .unwrap_or_else(|e| panic!("y = {y}, n = {n:?}: {e:?}"));
            assert!(r.missing.is_empty(), "y = {y}: {:?}", r.missing);
            assert_eq!(r.contour.regions.len(), 2, "y = {y}, n = {n:?}");
        }
    }
}

fn make_box_solid() -> Solid {
    k().make_box(DVec3::new(40.0, 30.0, 20.0)).unwrap()
}
