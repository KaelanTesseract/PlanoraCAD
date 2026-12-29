//! Messen (10a), Task 5: Auswahl `MeasureTarget` mit Messfilter und Fangpunkten
//! (Strg rastet ein, Umschalt blendet aus, 8 px), Umwandlung in `planora_measure::Element`.
//! Kamera fest, Bild 1920 × 1080.

use glam::{Vec2, Vec3};
use planora_app::measure_target::{
    MeasureFilter, MeasureTarget, Mods, SketchSource, SnapKind, measure_pick, snap_points,
    to_element,
};
use planora_app::state::{AppState, StandardPlane};
use planora_exchange::ExchangeMesh;
use planora_feature::SketchPlane;
use planora_kernel::Curve;
use planora_math::{DVec2, DVec3};
use planora_measure::Element;
use std::sync::Arc;

mod common;

const VIEW: Vec2 = Vec2::new(1920.0, 1080.0);
const NONE: Mods = Mods {
    ctrl: false,
    shift: false,
};
const CTRL: Mods = Mods {
    ctrl: true,
    shift: false,
};
const SHIFT: Mods = Mods {
    ctrl: false,
    shift: true,
};

/// Feste Kamera: schräg von vorn (−y), rechts (+x) und oben auf `target`.
fn aim(s: &mut AppState, target: DVec3, distance: f32) {
    s.camera_mut().set_viewport(VIEW.x, VIEW.y);
    s.camera_mut().target = Vec3::new(target.x as f32, target.y as f32, target.z as f32);
    s.camera_mut().distance = distance;
    s.camera_mut()
        .look_along(Vec3::new(0.6, -1.0, 0.8).normalize(), Vec3::Z);
}

/// Würfel 10 im Ursprung (0..10 in allen Achsen).
fn cube() -> AppState {
    let mut s = AppState::new();
    s.create_box(DVec3::splat(10.0)).unwrap();
    assert_eq!(s.bodies[0].bounds, (DVec3::ZERO, DVec3::splat(10.0)));
    aim(&mut s, DVec3::splat(5.0), 60.0);
    s
}

fn at(s: &AppState, p: DVec3) -> Vec2 {
    s.camera()
        .project(Vec3::new(p.x as f32, p.y as f32, p.z as f32), VIEW)
        .expect("im Bild")
}

fn pick(s: &AppState, p: Vec2, filter: MeasureFilter, mods: Mods) -> Option<MeasureTarget> {
    measure_pick(s, p, VIEW, filter, true, mods)
}

fn point_of(t: Option<MeasureTarget>) -> (DVec3, Option<SnapKind>) {
    match t {
        Some(MeasureTarget::Point { at, snap, .. }) => (at, snap),
        other => panic!("kein Punkt: {other:?}"),
    }
}

#[test]
fn top_face_center_selects_the_face_or_the_body() {
    let s = cube();
    let c = at(&s, DVec3::new(5.0, 5.0, 10.0));
    let Some(MeasureTarget::Face(r)) = pick(&s, c, MeasureFilter::FaceEdgeVertex, NONE) else {
        panic!("keine Fläche");
    };
    assert_eq!(r.body, 0);
    assert_eq!(
        pick(&s, c, MeasureFilter::Body, NONE),
        Some(MeasureTarget::Body(0))
    );
    // Auch eine Kante wählt mit dem Körperfilter den Körper.
    let e = at(&s, DVec3::new(3.0, 0.0, 10.0));
    assert_eq!(
        pick(&s, e, MeasureFilter::Body, NONE),
        Some(MeasureTarget::Body(0))
    );
    // Komponente ist immer gesperrt.
    assert_eq!(pick(&s, c, MeasureFilter::Component, NONE), None);
    // Daneben: nichts.
    assert_eq!(
        pick(&s, Vec2::new(5.0, 5.0), MeasureFilter::FaceEdgeVertex, NONE),
        None
    );
}

#[test]
fn near_a_corner_selects_the_corner_point() {
    let s = cube();
    let p = at(&s, DVec3::new(10.0, 0.0, 10.0)) + Vec2::new(3.0, -2.0);
    let (q, snap) = point_of(pick(&s, p, MeasureFilter::FaceEdgeVertex, NONE));
    assert!(q.distance(DVec3::new(10.0, 0.0, 10.0)) < 1e-12, "{q}");
    assert_eq!(snap, None);
    // Umschalt blendet nur Fangpunkte aus; die Ecke selbst bleibt wählbar.
    let (q, _) = point_of(pick(&s, p, MeasureFilter::FaceEdgeVertex, SHIFT));
    assert!(q.distance(DVec3::new(10.0, 0.0, 10.0)) < 1e-12, "{q}");
}

#[test]
fn edge_midpoint_snaps_with_ctrl_and_within_eight_pixels() {
    let s = cube();
    let mid = DVec3::new(5.0, 0.0, 10.0);
    // Strg: nächster Fangpunkt der Kante, egal wie weit der Zeiger weg ist.
    let off = at(&s, DVec3::new(3.0, 0.0, 10.0));
    assert!(off.distance(at(&s, mid)) > 8.0);
    let (q, snap) = point_of(pick(&s, off, MeasureFilter::FaceEdgeVertex, CTRL));
    assert_eq!(snap, Some(SnapKind::Mid));
    assert!(q.distance(mid) < 1e-12, "{q}");
    // Ohne Taste und weiter als 8 px weg: die Kante.
    assert!(matches!(
        pick(&s, off, MeasureFilter::FaceEdgeVertex, NONE),
        Some(MeasureTarget::Edge(_))
    ));
    // Ohne Taste innerhalb von 8 px: der Fangpunkt.
    let near = at(&s, mid) + Vec2::new(2.0, 1.0);
    let (q, snap) = point_of(pick(&s, near, MeasureFilter::FaceEdgeVertex, NONE));
    assert_eq!(snap, Some(SnapKind::Mid));
    assert!(q.distance(mid) < 1e-12, "{q}");
    // Umschalt: nie ein Fangpunkt, die ganze Kante.
    let Some(MeasureTarget::Edge(r)) = pick(&s, near, MeasureFilter::FaceEdgeVertex, SHIFT) else {
        panic!("keine Kante");
    };
    // Fangpunkte einer Strecke: beide Enden und die Mitte.
    let snaps = snap_points(&s, &MeasureTarget::Edge(r));
    assert_eq!(snaps.len(), 3, "{snaps:?}");
    assert!(
        snaps
            .iter()
            .any(|(p, k)| *k == SnapKind::Mid && p.distance(mid) < 1e-12)
    );
    assert_eq!(snaps.iter().filter(|(_, k)| *k == SnapKind::End).count(), 2);
    // Ohne „Fangpunkte zeigen“ wirkt auch Strg nicht.
    assert!(matches!(
        measure_pick(&s, off, VIEW, MeasureFilter::FaceEdgeVertex, false, CTRL),
        Some(MeasureTarget::Edge(_))
    ));
}

/// Zylinder r = 5, Höhe 10; liefert den Zustand und den Mittelpunkt der Grundfläche.
fn cylinder() -> (AppState, DVec3) {
    let mut s = AppState::new();
    s.create_cylinder(5.0, 10.0).unwrap();
    // Der erste Körper steht im Ursprung, Achse z (die Hülle kommt vom Netz, nur ungefähr).
    let c = DVec3::ZERO;
    let (lo, hi) = s.bodies[0].bounds;
    assert!(lo.distance(DVec3::new(-5.0, -5.0, 0.0)) < 0.1, "{lo}");
    assert!(hi.distance(DVec3::new(5.0, 5.0, 10.0)) < 0.1, "{hi}");
    aim(&mut s, c + DVec3::Z * 5.0, 60.0);
    (s, c)
}

/// Richtung in der xy-Ebene zur Kamera hin (sichtbare Seite des Zylinders).
fn toward_camera() -> DVec3 {
    DVec3::new(0.6, -1.0, 0.0).normalize()
}

#[test]
fn circle_edge_with_ctrl_snaps_to_the_center() {
    let (s, c) = cylinder();
    let rim = c + toward_camera() * 5.0 + DVec3::Z * 10.0;
    let p = at(&s, rim);
    let Some(MeasureTarget::Edge(r)) = pick(&s, p, MeasureFilter::FaceEdgeVertex, NONE) else {
        panic!("keine Kreiskante");
    };
    let snaps = snap_points(&s, &MeasureTarget::Edge(r));
    assert!(
        snaps
            .iter()
            .any(|(q, k)| *k == SnapKind::Center && q.distance(c + DVec3::Z * 10.0) < 1e-9),
        "{snaps:?}"
    );
    let (q, snap) = point_of(pick(&s, p, MeasureFilter::FaceEdgeVertex, CTRL));
    assert_eq!(snap, Some(SnapKind::Center));
    assert!(q.distance(c + DVec3::Z * 10.0) < 1e-9, "{q}");
    // Deckfläche (kreisförmig): Fangpunkt Mitte.
    let top = at(&s, c + DVec3::Z * 10.0 + toward_camera() * 2.0);
    let Some(MeasureTarget::Face(f)) = pick(&s, top, MeasureFilter::FaceEdgeVertex, SHIFT) else {
        panic!("keine Deckfläche");
    };
    let snaps = snap_points(&s, &MeasureTarget::Face(f));
    assert_eq!(snaps.len(), 1, "{snaps:?}");
    assert_eq!(snaps[0].1, SnapKind::Center);
    assert!(snaps[0].0.distance(c + DVec3::Z * 10.0) < 1e-9);
}

/// `to_element`, sobald das volle Netz eines Netz-Körpers im Hintergrund entstanden ist.
fn placed_element(s: &AppState, t: &MeasureTarget) -> Option<Element> {
    let start = std::time::Instant::now();
    loop {
        if let Some(e) = to_element(s, t) {
            return Some(e);
        }
        if start.elapsed() > std::time::Duration::from_secs(30) {
            return None;
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
}

fn cube_mesh() -> ExchangeMesh {
    ExchangeMesh {
        positions: vec![
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [1.0, 1.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, 0.0, 1.0],
            [1.0, 0.0, 1.0],
            [1.0, 1.0, 1.0],
            [0.0, 1.0, 1.0],
        ],
        indices: vec![
            0, 2, 1, 0, 3, 2, 4, 5, 6, 4, 6, 7, 0, 1, 5, 0, 5, 4, 3, 7, 6, 3, 6, 2, 0, 4, 7, 0, 7,
            3, 1, 2, 6, 1, 6, 5,
        ],
    }
}

#[test]
fn mesh_body_is_always_selected_as_a_whole() {
    let mut s = AppState::new();
    s.import_mesh("Würfel", Arc::new(cube_mesh()), 10.0)
        .unwrap();
    aim(&mut s, DVec3::splat(5.0), 60.0);
    for p in [
        DVec3::new(5.0, 5.0, 10.0),
        DVec3::new(10.0, 0.0, 10.0),
        DVec3::new(5.0, 0.0, 10.0),
    ] {
        let c = at(&s, p) + Vec2::new(1.0, 1.0);
        for mods in [NONE, CTRL, SHIFT] {
            assert_eq!(
                pick(&s, c, MeasureFilter::FaceEdgeVertex, mods),
                Some(MeasureTarget::Body(0))
            );
        }
        assert_eq!(
            pick(&s, c, MeasureFilter::Body, NONE),
            Some(MeasureTarget::Body(0))
        );
    }
    assert!(snap_points(&s, &MeasureTarget::Body(0)).is_empty());
    let Some(Element::MeshBody { mesh }) = placed_element(&s, &MeasureTarget::Body(0)) else {
        panic!("kein Netz-Körper");
    };
    // Das volle Netz in Weltlage (Maßstab 10).
    assert_eq!(mesh.indices.len(), 36);
    let hi = mesh
        .positions
        .iter()
        .fold(DVec3::splat(f64::MIN), |a, p| a.max(*p));
    assert!(hi.distance(DVec3::splat(10.0)) < 1e-9, "{hi}");
}

#[test]
fn moved_body_converts_in_world_coordinates() {
    let mut s = AppState::new();
    s.create_box(DVec3::splat(10.0)).unwrap();
    s.move_body(0, DVec3::new(20.0, 0.0, 0.0)).unwrap();
    assert_eq!(
        s.bodies[0].bounds,
        (DVec3::new(20.0, 0.0, 0.0), DVec3::new(30.0, 10.0, 10.0))
    );
    aim(&mut s, DVec3::new(25.0, 5.0, 5.0), 60.0);
    let Some(Element::Body { solid }) = to_element(&s, &MeasureTarget::Body(0)) else {
        panic!("kein Körper");
    };
    let (lo, hi) = solid.vertices.iter().fold(
        (DVec3::splat(f64::MAX), DVec3::splat(f64::MIN)),
        |(lo, hi), (_, v)| (lo.min(v.point), hi.max(v.point)),
    );
    assert!(lo.distance(DVec3::new(20.0, 0.0, 0.0)) < 1e-9, "{lo}");
    assert!(hi.distance(DVec3::new(30.0, 10.0, 10.0)) < 1e-9, "{hi}");
    // Ecke und Kantenmitte nach dem Verschieben in Welt.
    let p = at(&s, DVec3::new(30.0, 0.0, 10.0)) + Vec2::new(2.0, 2.0);
    let t = pick(&s, p, MeasureFilter::FaceEdgeVertex, NONE);
    let Some(Element::Point(q)) = to_element(&s, &t.unwrap()) else {
        panic!("kein Punkt");
    };
    assert!(q.distance(DVec3::new(30.0, 0.0, 10.0)) < 1e-12, "{q}");
    let e = at(&s, DVec3::new(23.0, 0.0, 10.0));
    let Some(MeasureTarget::Edge(r)) = pick(&s, e, MeasureFilter::FaceEdgeVertex, NONE) else {
        panic!("keine Kante");
    };
    let Some(Element::Edge { solid, edge }) = to_element(&s, &MeasureTarget::Edge(r)) else {
        panic!("keine Kante als Element");
    };
    let ed = &solid.edges[edge];
    let m = ed.curve.point((ed.t0 + ed.t1) / 2.0);
    assert!(m.distance(DVec3::new(25.0, 0.0, 10.0)) < 1e-9, "{m}");
    let Some(MeasureTarget::Face(f)) = pick(
        &s,
        at(&s, DVec3::new(25.0, 5.0, 10.0)),
        MeasureFilter::FaceEdgeVertex,
        NONE,
    ) else {
        panic!("keine Fläche");
    };
    assert!(matches!(
        to_element(&s, &MeasureTarget::Face(f)),
        Some(Element::Face { face, .. }) if face == f.face
    ));
}

/// Fertige Skizze auf XY mit einem Rechteck 10 × 6 bei (−30, −20).
fn sketch_rect() -> (AppState, planora_feature::FeatureId) {
    let mut s = AppState::new();
    let id = s
        .add_sketch(SketchPlane::Standard(StandardPlane::XY))
        .unwrap();
    s.open_sketch(id).unwrap();
    s.session_sketch_mut()
        .unwrap()
        .1
        .add_rectangle(DVec2::new(-30.0, -20.0), DVec2::new(-20.0, -14.0))
        .unwrap();
    s.close_sketch();
    aim(&mut s, DVec3::new(-25.0, -17.0, 0.0), 60.0);
    (s, id)
}

#[test]
fn sketch_profile_curve_and_point_are_selectable() {
    let (s, id) = sketch_rect();
    // Innen: das Profil.
    let inside = at(&s, DVec3::new(-25.0, -17.0, 0.0));
    let t = pick(&s, inside, MeasureFilter::FaceEdgeVertex, NONE);
    assert_eq!(
        t,
        Some(MeasureTarget::SketchProfile {
            sketch: SketchSource::Finished(id),
            profile: 0
        })
    );
    let Some(Element::Profile { loops, frame }) = to_element(&s, &t.unwrap()) else {
        panic!("kein Profil");
    };
    assert_eq!(loops.len(), 1);
    assert_eq!(loops[0].len(), 4);
    assert!(frame.z.distance(DVec3::Z) < 1e-12);
    for (c, t0, t1) in &loops[0] {
        assert!(matches!(c, Curve::Line { .. }));
        assert!(t1 > t0);
        for t in [*t0, *t1] {
            let p = c.point(t);
            assert!(p.z.abs() < 1e-12);
            assert!((-30.0 - 1e-9..=-20.0 + 1e-9).contains(&p.x), "{p}");
            assert!((-20.0 - 1e-9..=-14.0 + 1e-9).contains(&p.y), "{p}");
        }
    }
    // Auf der unteren Linie (y = −20): die Kurve; mit Strg ihre Mitte.
    let on = at(&s, DVec3::new(-27.0, -20.0, 0.0));
    let Some(MeasureTarget::SketchCurve { sketch, curve }) =
        pick(&s, on, MeasureFilter::FaceEdgeVertex, NONE)
    else {
        panic!("keine Skizzenkurve");
    };
    assert_eq!(sketch, SketchSource::Finished(id));
    let Some(Element::Curve { curve: c, t0, t1 }) =
        to_element(&s, &MeasureTarget::SketchCurve { sketch, curve })
    else {
        panic!("keine Kurve als Element");
    };
    assert!(((t1 - t0) - 10.0).abs() < 1e-9);
    assert!((c.point(t0).y + 20.0).abs() < 1e-9);
    let (q, snap) = point_of(pick(&s, on, MeasureFilter::FaceEdgeVertex, CTRL));
    assert_eq!(snap, Some(SnapKind::Mid));
    assert!(q.distance(DVec3::new(-25.0, -20.0, 0.0)) < 1e-9, "{q}");
    // Auf der Ecke: der Skizzenpunkt.
    let corner = at(&s, DVec3::new(-20.0, -14.0, 0.0)) + Vec2::new(1.0, 1.0);
    let (q, snap) = point_of(pick(&s, corner, MeasureFilter::FaceEdgeVertex, NONE));
    assert_eq!(snap, None);
    assert!(q.distance(DVec3::new(-20.0, -14.0, 0.0)) < 1e-9, "{q}");
    // Der Körperfilter wählt keine Skizzen.
    assert_eq!(pick(&s, inside, MeasureFilter::Body, NONE), None);
}

// ---- Nachbesserung 1: Bögen in Schleifenrichtung, geteilte Körper ---------------------------

use planora_app::measure_target::loop_curves;
use planora_kernel::{ProfileLoop, Segment};
use planora_math::{Frame, Tolerance};

/// Skizzenebene parallel zu XY bei z = 5.
const RAISED: Frame = Frame {
    origin: DVec3::new(0.0, 0.0, 5.0),
    x: DVec3::X,
    y: DVec3::Y,
    z: DVec3::Z,
};

/// Prüft, dass jedes Stück dort beginnt, wo das vorige endet (auch rundherum), und liefert die
/// Fläche (Gaußsche Formel über eine feine Abtastung in Schleifenrichtung) und den Umfang.
fn chain_area_and_length(curves: &[(Curve, f64, f64)]) -> (f64, f64) {
    for (i, (c, _, t1)) in curves.iter().enumerate() {
        let (n, n0, _) = &curves[(i + 1) % curves.len()];
        let gap = c.point(*t1).distance(n.point(*n0));
        assert!(gap < 1e-9, "Lücke {gap} nach Stück {i}");
    }
    let mut pts = Vec::new();
    for (c, t0, t1) in curves {
        for k in 0..4000 {
            pts.push(c.point(t0 + (t1 - t0) * k as f64 / 4000.0));
        }
    }
    let area = 0.5
        * (0..pts.len())
            .map(|i| {
                let (a, b) = (pts[i], pts[(i + 1) % pts.len()]);
                a.x * b.y - b.x * a.y
            })
            .sum::<f64>();
    let len = curves
        .iter()
        .map(|(c, t0, t1)| planora_measure::curve_length(c, *t0, *t1))
        .sum();
    (area, len)
}

#[test]
fn clockwise_first_arc_keeps_the_loop_direction() {
    let tol = Tolerance::default();
    // „D“: Bogen im Uhrzeigersinn von (10,0) über (0,−10) nach (−10,0), dann Strecke zurück.
    let d = ProfileLoop {
        start: DVec2::new(10.0, 0.0),
        segments: vec![
            Segment::Arc {
                center: DVec2::ZERO,
                sweep: -std::f64::consts::PI,
            },
            Segment::Line {
                to: DVec2::new(10.0, 0.0),
            },
        ],
    };
    let curves = loop_curves(&d, &RAISED, &tol).unwrap();
    assert_eq!(curves.len(), 2);
    assert!(curves.iter().all(|(_, t0, t1)| t1 > t0));
    // Das Bogenstück läuft wirklich über (0,−10).
    let (arc, a0, a1) = &curves[0];
    assert!(
        arc.point(0.5 * (a0 + a1))
            .distance(DVec3::new(0.0, -10.0, 5.0))
            < 1e-9
    );
    let (area, len) = chain_area_and_length(&curves);
    // Im Uhrzeigersinn: Fläche negativ, Betrag halbe Kreisfläche 50π.
    assert!((area + 50.0 * std::f64::consts::PI).abs() < 1e-3, "{area}");
    assert!(
        (len - (10.0 * std::f64::consts::PI + 20.0)).abs() < 1e-9,
        "{len}"
    );
    // Offene Schleife: keine Kurven.
    let open = ProfileLoop {
        start: DVec2::new(10.0, 0.0),
        segments: vec![Segment::Arc {
            center: DVec2::ZERO,
            sweep: -std::f64::consts::PI,
        }],
    };
    assert!(loop_curves(&open, &RAISED, &tol).is_none());
    // Bogen mit Radius 0 fällt weg, der Rest bleibt geschlossen.
    let with_dot = ProfileLoop {
        start: DVec2::new(10.0, 0.0),
        segments: vec![
            Segment::Arc {
                center: DVec2::new(10.0, 0.0),
                sweep: 1.0,
            },
            Segment::Arc {
                center: DVec2::ZERO,
                sweep: -std::f64::consts::PI,
            },
            Segment::Line {
                to: DVec2::new(10.0, 0.0),
            },
        ],
    };
    assert_eq!(loop_curves(&with_dot, &RAISED, &tol).unwrap().len(), 2);
}

#[test]
fn profile_with_clockwise_hole_measures_inside_and_outside() {
    let tol = Tolerance::default();
    let pi = std::f64::consts::PI;
    // Außen: Quadrat −10..10 gegen den Uhrzeigersinn; Loch: Kreis r = 3 aus zwei Bögen im
    // Uhrzeigersinn, ein Bogen steht vorn.
    let outer = ProfileLoop::rectangle(DVec2::splat(-10.0), DVec2::splat(10.0));
    let hole = ProfileLoop {
        start: DVec2::new(3.0, 0.0),
        segments: vec![
            Segment::Arc {
                center: DVec2::ZERO,
                sweep: -pi,
            },
            Segment::Arc {
                center: DVec2::ZERO,
                sweep: -pi,
            },
        ],
    };
    let outer_c = loop_curves(&outer, &RAISED, &tol).unwrap();
    let hole_c = loop_curves(&hole, &RAISED, &tol).unwrap();
    let (a_out, l_out) = chain_area_and_length(&outer_c);
    let (a_hole, l_hole) = chain_area_and_length(&hole_c);
    assert!((a_out - 400.0).abs() < 1e-9, "{a_out}");
    assert!((l_out - 80.0).abs() < 1e-9, "{l_out}");
    assert!((a_hole + 9.0 * pi).abs() < 1e-3, "{a_hole}");
    assert!((l_hole - 6.0 * pi).abs() < 1e-9, "{l_hole}");
    let profile = Element::Profile {
        loops: vec![outer_c, hole_c],
        frame: RAISED,
    };
    let dist = |p: DVec3| {
        planora_measure::closest(&Element::Point(p), &profile, &|| false)
            .unwrap()
            .distance
    };
    // Im Material: 0; über dem Material: Höhe; im Loch: Abstand zum Lochrand; außen: Abstand
    // zur Kante. (Genau die Lochmitte meidet der Test: Dort trifft der Innen-Strahl von
    // `planora-measure` die Fuge zweier Bögen auf y = 0, siehe Bericht Nachbesserung 1.)
    assert!(dist(DVec3::new(6.0, 0.0, 5.0)) < 1e-9);
    assert!((dist(DVec3::new(6.0, 0.0, 9.0)) - 4.0).abs() < 1e-9);
    assert!((dist(DVec3::new(0.0, 1.0, 5.0)) - 2.0).abs() < 1e-9);
    assert!((dist(DVec3::new(-1.0, -1.0, 5.0)) - (3.0 - 2f64.sqrt())).abs() < 1e-9);
    assert!((dist(DVec3::new(0.0, -12.0, 5.0)) - 2.0).abs() < 1e-9);
}

#[test]
fn to_element_shares_one_arc_per_unchanged_body() {
    let mut s = cube();
    let solid_of = |s: &AppState, t: MeasureTarget| match to_element(s, &t) {
        Some(Element::Body { solid })
        | Some(Element::Face { solid, .. })
        | Some(Element::Edge { solid, .. }) => solid,
        other => panic!("kein Körper: {other:?}"),
    };
    let a = solid_of(&s, MeasureTarget::Body(0));
    let b = solid_of(&s, MeasureTarget::Body(0));
    assert!(Arc::ptr_eq(&a, &b));
    // Fläche und Kante desselben Körpers teilen denselben Körper.
    let face = s.bodies[0].solid.faces.iter().next().unwrap().0;
    let edge = s.bodies[0].solid.edges.iter().next().unwrap().0;
    let f = solid_of(
        &s,
        MeasureTarget::Face(planora_render::FaceRef { body: 0, face }),
    );
    let e = solid_of(
        &s,
        MeasureTarget::Edge(planora_render::EdgeRef { body: 0, edge }),
    );
    assert!(Arc::ptr_eq(&a, &f) && Arc::ptr_eq(&a, &e));
    // Nach einer Änderung des Körpers ein neuer Körper (in neuer Lage).
    s.move_body(0, DVec3::new(20.0, 0.0, 0.0)).unwrap();
    let c = solid_of(&s, MeasureTarget::Body(0));
    assert!(!Arc::ptr_eq(&a, &c));
    assert!(c.vertices.iter().all(|(_, v)| v.point.x >= 20.0 - 1e-9));
    // Netz-Körper ebenso.
    let mut m = AppState::new();
    m.import_mesh("Würfel", Arc::new(cube_mesh()), 10.0)
        .unwrap();
    let mesh_of = |s: &AppState| match placed_element(s, &MeasureTarget::Body(0)) {
        Some(Element::MeshBody { mesh }) => mesh,
        other => panic!("kein Netz-Körper: {other:?}"),
    };
    let (p, q) = (mesh_of(&m), mesh_of(&m));
    assert!(Arc::ptr_eq(&p, &q));
    // Neu berechnet, aber unverändert (gleiche Quelle, gleicher Stempel): dasselbe Netz.
    m.refresh();
    assert!(Arc::ptr_eq(&p, &mesh_of(&m)));
    // Verschoben: ein neues Netz.
    m.move_body(0, DVec3::new(20.0, 0.0, 0.0)).unwrap();
    assert!(!Arc::ptr_eq(&p, &mesh_of(&m)));
}

/// Gewählte Punkte merken ihre Herkunft (Spec §12.8): Eckpunkt und Fangpunkt werden nach einer
/// Änderung neu gerechnet; gibt es die Herkunft nicht mehr, ist die Auswahl weg.
#[test]
fn chosen_points_follow_their_origin() {
    let mut s = cube();
    let corner = pick(
        &s,
        at(&s, DVec3::new(10.0, 0.0, 10.0)) + Vec2::new(3.0, -2.0),
        MeasureFilter::FaceEdgeVertex,
        NONE,
    )
    .unwrap();
    let mid = pick(
        &s,
        at(&s, DVec3::new(3.0, 0.0, 10.0)),
        MeasureFilter::FaceEdgeVertex,
        CTRL,
    )
    .unwrap();
    assert_eq!(point_of(Some(mid)).1, Some(SnapKind::Mid));
    let old = std::sync::Arc::clone(&s.bodies[0].solid);
    s.move_body(0, DVec3::new(20.0, 0.0, 0.0)).unwrap();
    // Die alten Kennungen gelten im neuen Körper nicht mehr; das Fenster rechnet sie um.
    assert!(to_element(&s, &corner).is_none() && to_element(&s, &mid).is_none());
    let moved = |t| match t {
        MeasureTarget::Point {
            at,
            snap,
            origin: Some(o),
        } => MeasureTarget::Point {
            at,
            snap,
            origin: planora_app::measure_dialog::refound_origin(&old, o, &s.bodies[0].solid),
        },
        other => panic!("{other:?}"),
    };
    let (corner, mid) = (moved(corner), moved(mid));
    let Some(Element::Point(p)) = to_element(&s, &corner) else {
        panic!("Eckpunkt fehlt");
    };
    assert!(
        p.distance(DVec3::new(30.0, 0.0, 10.0)) < 1e-9,
        "Ecke folgt: {p}"
    );
    let Some(Element::Point(p)) = to_element(&s, &mid) else {
        panic!("Kantenmitte fehlt");
    };
    assert!(
        p.distance(DVec3::new(25.0, 0.0, 10.0)) < 1e-9,
        "Mitte folgt: {p}"
    );
    s.delete_body(0).unwrap();
    assert!(to_element(&s, &corner).is_none(), "Körper weg: Ecke weg");
    assert!(to_element(&s, &mid).is_none(), "Körper weg: Mitte weg");
}

// ---- TP 10 Paket 1, Task 9: Profile (P1-33) ----------------------------------------------------

/// Profile einer gelöschten Skizze bleiben nicht im Speicher: Der Abgleich des Fensters räumt sie
/// weg.
#[test]
fn deleted_sketch_profiles_are_pruned() {
    use planora_app::measure_dialog::MeasureDialog;
    use planora_project::config::MeasureConfig;
    let (mut s, id) = sketch_rect();
    let inside = at(&s, DVec3::new(-25.0, -17.0, 0.0));
    let t = pick(&s, inside, MeasureFilter::FaceEdgeVertex, NONE).expect("Profil");
    assert!(to_element(&s, &t).is_some(), "Profil gemessen");
    assert!(s.measure_profiles.holds(id), "Profile im Speicher");
    let mut dialog = MeasureDialog::open(&mut s, &MeasureConfig::default());
    dialog.sync(&mut s);
    assert!(s.measure_profiles.holds(id), "Skizze gibt es noch");
    s.delete_feature(id).unwrap();
    dialog.sync(&mut s);
    assert!(
        !s.measure_profiles.holds(id),
        "Eintrag der gelöschten Skizze weg"
    );
}

/// Ein Profil vor einer Kante (an derselben Bildstelle) gewinnt: Die Kante dahinter wird nicht
/// durch das Profil hindurch gewählt (Tiefenvergleich statt „Kanten gehen immer vor“).
#[test]
fn edge_behind_a_profile_does_not_win() {
    let mut s = AppState::new();
    s.create_box(DVec3::splat(10.0)).unwrap();
    // Würfel hinter die XZ-Ebene (y = 10..20); die Kamera sieht von −y.
    s.move_body(0, DVec3::new(0.0, 10.0, 0.0)).unwrap();
    aim(&mut s, DVec3::new(5.0, 15.0, 5.0), 60.0);
    // Vordere obere Kante (y = 10, z = 10).
    let edge_point = DVec3::new(5.0, 10.0, 10.0);
    let p = at(&s, edge_point);
    assert!(
        matches!(
            measure_pick(&s, p, VIEW, MeasureFilter::FaceEdgeVertex, false, NONE),
            Some(MeasureTarget::Edge(_))
        ),
        "ohne Skizze die Kante"
    );
    // Ein großes Profil in der XZ-Ebene (y = 0) zwischen Kamera und Kante.
    let id = s
        .add_sketch(SketchPlane::Standard(StandardPlane::XZ))
        .unwrap();
    s.open_sketch(id).unwrap();
    s.session_sketch_mut()
        .unwrap()
        .1
        .add_rectangle(DVec2::new(-200.0, -200.0), DVec2::new(200.0, 200.0))
        .unwrap();
    s.close_sketch();
    aim(&mut s, DVec3::new(5.0, 15.0, 5.0), 60.0);
    let p = at(&s, edge_point);
    let profile = Some(MeasureTarget::SketchProfile {
        sketch: SketchSource::Finished(id),
        profile: 0,
    });
    assert_eq!(
        measure_pick(&s, p, VIEW, MeasureFilter::FaceEdgeVertex, false, NONE),
        profile,
        "das Profil liegt vor der Kante"
    );
    // Mit Fangpunkten ebenso (das Profil hat keine).
    assert_eq!(pick(&s, p, MeasureFilter::FaceEdgeVertex, NONE), profile);
}

/// TP 8 Etappe 2 Task 8: Parallel zählen `depth_tolerance` und `behind_plane` vom virtuellen
/// Auge aus (nicht 0,1 % der Strahllänge ab dem weit entfernten Ursprung, das wären hier über
/// 16 mm). Eine Kante 10 mm hinter einem Profil verliert gegen das Profil; ein Profil 3 mm unter
/// einer Platte verliert gegen deren Fläche. Auch hinter dem virtuellen Auge.
#[test]
fn ortho_profile_and_face_keep_their_depth_order() {
    for behind_eye in [false, true] {
        // Kante hinter dem Profil (wie `edge_behind_a_profile_does_not_win`).
        let mut s = AppState::new();
        s.create_box(DVec3::splat(10.0)).unwrap();
        s.move_body(0, DVec3::new(0.0, 10.0, 0.0)).unwrap();
        let id = s
            .add_sketch(SketchPlane::Standard(StandardPlane::XZ))
            .unwrap();
        s.open_sketch(id).unwrap();
        s.session_sketch_mut()
            .unwrap()
            .1
            .add_rectangle(DVec2::new(-200.0, -200.0), DVec2::new(200.0, 200.0))
            .unwrap();
        s.close_sketch();
        aim(&mut s, DVec3::new(5.0, 15.0, 5.0), 60.0);
        common::make_ortho(s.camera_mut(), behind_eye);
        let p = at(&s, DVec3::new(5.0, 10.0, 10.0));
        assert_eq!(
            measure_pick(&s, p, VIEW, MeasureFilter::FaceEdgeVertex, false, NONE),
            Some(MeasureTarget::SketchProfile {
                sketch: SketchSource::Finished(id),
                profile: 0,
            }),
            "Profil vor der Kante (hinter dem Auge: {behind_eye})"
        );

        // Profil unter einer Platte (z 3..5): die Fläche gewinnt.
        let (mut s, _) = sketch_rect();
        s.create_box(DVec3::new(10.0, 6.0, 2.0)).unwrap();
        let lo = s.bodies[0].bounds.0;
        s.move_body(0, DVec3::new(-30.0 - lo.x, -20.0 - lo.y, 3.0 - lo.z))
            .unwrap();
        aim(&mut s, DVec3::new(-25.0, -17.0, 0.0), 60.0);
        common::make_ortho(s.camera_mut(), behind_eye);
        let got = measure_pick(
            &s,
            at(&s, DVec3::new(-25.0, -17.0, 5.0)),
            VIEW,
            MeasureFilter::FaceEdgeVertex,
            false,
            NONE,
        );
        assert!(
            matches!(got, Some(MeasureTarget::Face(_))),
            "Platte vor dem Profil (hinter dem Auge: {behind_eye}): {got:?}"
        );
    }
}

/// Körperfilter: Fläche, Kante, Ecke und Kantenmitte wählen immer den ganzen Körper, auch mit
/// Strg (kein Einrasten) und Umschalt; ein zweiter Körper wird als er selbst gewählt.
#[test]
fn body_filter_picks_whole_bodies_only() {
    let mut s = cube();
    s.create_box(DVec3::splat(10.0)).unwrap();
    let lo = s.bodies[1].bounds.0;
    s.move_body(1, DVec3::new(15.0, 0.0, 0.0) - lo).unwrap();
    aim(&mut s, DVec3::new(12.5, 5.0, 5.0), 90.0);
    for (body, x0) in [(0usize, 0.0), (1, 15.0)] {
        for p in [
            DVec3::new(x0 + 5.0, 5.0, 10.0),  // Deckfläche
            DVec3::new(x0 + 3.0, 0.0, 10.0),  // Kante
            DVec3::new(x0 + 5.0, 0.0, 10.0),  // Kantenmitte (Fangpunkt)
            DVec3::new(x0 + 10.0, 0.0, 10.0), // Ecke
        ] {
            let at = at(&s, p);
            // Mit dem üblichen Filter ist dort kein Körper, sondern ein Element.
            assert!(
                !matches!(
                    pick(&s, at, MeasureFilter::FaceEdgeVertex, NONE),
                    Some(MeasureTarget::Body(_)) | None
                ),
                "{p}"
            );
            for mods in [NONE, CTRL, SHIFT] {
                assert_eq!(
                    pick(&s, at, MeasureFilter::Body, mods),
                    Some(MeasureTarget::Body(body)),
                    "{p} {mods:?}"
                );
            }
        }
    }
    // Ein ganzer Körper hat keine Fangpunkte.
    assert!(snap_points(&s, &MeasureTarget::Body(0)).is_empty());
}

/// Ein einzelner verdeckter Fangpunkt bleibt fangbar (N2): Zeiger auf dem Bild der verdeckten
/// Ecke (0, 10, 0), Strg; das Ziel ist hier die davorliegende Fläche, die Ecke ein
/// Nachbarkandidat.
#[test]
fn a_lone_hidden_point_is_still_snapped() {
    let s = cube();
    let hidden = DVec3::new(0.0, 10.0, 0.0);
    let p = at(&s, hidden);
    // Kein anderer Fangpunkt des Würfels (Ecken und Kantenmitten, ob sichtbar oder nicht) liegt
    // im Umkreis von 12 px: die verdeckte Ecke ist der einzige Kandidat.
    let others: Vec<DVec3> = (0..27)
        .map(|i| DVec3::new((i % 3) as f64, ((i / 3) % 3) as f64, (i / 9) as f64) * 5.0)
        .filter(|q| [q.x, q.y, q.z].iter().filter(|&&c| c == 5.0).count() <= 1)
        .filter(|&q| q != hidden)
        .collect();
    assert_eq!(others.len(), 7 + 12, "corners and edge midpoints");
    assert!(
        others.iter().all(|&q| at(&s, q).distance(p) > 12.0),
        "no other candidate within 12 px"
    );
    let (q, snap) = point_of(pick(&s, p, MeasureFilter::FaceEdgeVertex, CTRL));
    assert_eq!(snap, Some(SnapKind::End));
    assert!(q.distance(hidden) < 1e-9, "{q}");
}

/// Nachbarkandidaten gelten nur für Kante, Fläche, Schnittkante und leere Stelle: Ein Profil
/// unter dem Zeiger bleibt auch mit Strg das Ziel (Aufbau wie
/// `edge_behind_a_profile_does_not_win`).
#[test]
fn neighbour_snaps_do_not_override_a_profile_under_the_cursor() {
    let mut s = AppState::new();
    s.create_box(DVec3::splat(10.0)).unwrap();
    s.move_body(0, DVec3::new(0.0, 10.0, 0.0)).unwrap();
    let id = s
        .add_sketch(SketchPlane::Standard(StandardPlane::XZ))
        .unwrap();
    s.open_sketch(id).unwrap();
    s.session_sketch_mut()
        .unwrap()
        .1
        .add_rectangle(DVec2::new(-200.0, -200.0), DVec2::new(200.0, 200.0))
        .unwrap();
    s.close_sketch();
    aim(&mut s, DVec3::new(5.0, 15.0, 5.0), 60.0);
    // Kantenmitte der vorderen oberen Kante; sie liegt hinter dem Profil.
    let p = at(&s, DVec3::new(5.0, 10.0, 10.0));
    let profile = Some(MeasureTarget::SketchProfile {
        sketch: SketchSource::Finished(id),
        profile: 0,
    });
    assert_eq!(pick(&s, p, MeasureFilter::FaceEdgeVertex, CTRL), profile);
}
