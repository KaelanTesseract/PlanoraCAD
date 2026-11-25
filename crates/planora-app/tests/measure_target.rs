//! Messen (10a), Task 5: Auswahl `MeasureTarget` mit Messfilter, Trefferpunkt und Fangpunkten
//! (Strg rastet ein, Umschalt blendet aus, 8 px), Umwandlung in `planora_measure::Element`.
//! Kamera fest, Bild 1920 × 1080.

use glam::{Vec2, Vec3};
use planora_app::measure_target::{
    MeasureFilter, MeasureTarget, Mods, SketchSource, SnapKind, hit_point, measure_pick,
    snap_points, to_element,
};
use planora_app::state::{AppState, StandardPlane};
use planora_exchange::ExchangeMesh;
use planora_feature::SketchPlane;
use planora_kernel::Curve;
use planora_math::{DVec2, DVec3};
use planora_measure::Element;
use std::sync::Arc;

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
    s.camera.set_viewport(VIEW.x, VIEW.y);
    s.camera.target = Vec3::new(target.x as f32, target.y as f32, target.z as f32);
    s.camera.distance = distance;
    s.camera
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
    s.camera
        .project(Vec3::new(p.x as f32, p.y as f32, p.z as f32), VIEW)
        .expect("im Bild")
}

fn pick(s: &AppState, p: Vec2, filter: MeasureFilter, mods: Mods) -> Option<MeasureTarget> {
    measure_pick(s, p, VIEW, filter, true, mods)
}

fn point_of(t: Option<MeasureTarget>) -> (DVec3, Option<SnapKind>) {
    match t {
        Some(MeasureTarget::Point { at, snap }) => (at, snap),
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
    // Die Fläche ist die Deckfläche: Trefferpunkt auf z = 10, genau unter dem Zeiger.
    let hp = hit_point(&s, c, VIEW, &MeasureTarget::Face(r)).unwrap();
    assert!((hp.z - 10.0).abs() < 1e-9, "{hp}");
    assert!(hp.distance(DVec3::new(5.0, 5.0, 10.0)) < 0.05, "{hp}");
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
    // Trefferpunkt auf der Kante: Lot des Strahls auf die Gerade, genau auf ihr.
    let hp = hit_point(&s, off, VIEW, &MeasureTarget::Edge(r)).unwrap();
    assert!(hp.y.abs() < 1e-9 && (hp.z - 10.0).abs() < 1e-9, "{hp}");
    assert!((hp.x - 3.0).abs() < 0.05, "{hp}");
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
    // Trefferpunkt auf der Kreiskante: auf dem Kreis.
    let hp = hit_point(&s, p, VIEW, &MeasureTarget::Edge(r)).unwrap();
    assert!(
        ((hp - c).truncate().length() - 5.0).abs() < 1e-9,
        "{hp} {c} {}",
        (hp - c).truncate().length() - 5.0
    );
    assert!((hp.z - 10.0).abs() < 1e-9, "{hp}");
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

#[test]
fn hit_point_on_the_cylinder_mantle_lies_on_the_radius() {
    let (s, c) = cylinder();
    let side = c + toward_camera() * 5.0 + DVec3::Z * 5.0;
    let p = at(&s, side);
    let t = pick(&s, p, MeasureFilter::FaceEdgeVertex, NONE).unwrap();
    assert!(matches!(t, MeasureTarget::Face(_)), "{t:?}");
    let hp = hit_point(&s, p, VIEW, &t).unwrap();
    assert!(
        ((hp - c).truncate().length() - 5.0).abs() < 1e-9,
        "{hp} {c} {}",
        (hp - c).truncate().length() - 5.0
    );
    assert!(hp.distance(side) < 0.05, "{hp}");
    // Mit dem Körperfilter: derselbe Punkt auf der echten Fläche.
    let hp = hit_point(&s, p, VIEW, &MeasureTarget::Body(0)).unwrap();
    assert!(
        ((hp - c).truncate().length() - 5.0).abs() < 1e-9,
        "{hp} {c} {}",
        (hp - c).truncate().length() - 5.0
    );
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
    let Some(Element::MeshBody { mesh }) = to_element(&s, &MeasureTarget::Body(0)) else {
        panic!("kein Netz-Körper");
    };
    // Das volle Netz in Weltlage (Maßstab 10).
    assert_eq!(mesh.indices.len(), 36);
    let hi = mesh
        .positions
        .iter()
        .fold(DVec3::splat(f64::MIN), |a, p| a.max(*p));
    assert!(hi.distance(DVec3::splat(10.0)) < 1e-9, "{hi}");
    // Trefferpunkt auf der Deckfläche des Netzes.
    let c = at(&s, DVec3::new(5.0, 5.0, 10.0));
    let hp = hit_point(&s, c, VIEW, &MeasureTarget::Body(0)).unwrap();
    assert!((hp.z - 10.0).abs() < 1e-6, "{hp}");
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
    let hp = hit_point(&s, inside, VIEW, &t.unwrap()).unwrap();
    assert!(hp.z.abs() < 1e-9 && hp.distance(DVec3::new(-25.0, -17.0, 0.0)) < 0.05);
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
    assert!(c.point(t0).y + 20.0 < 1e-9);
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
