//! Schrittweite der Längengriffe (E2-066, in Fusion gemessen am 2026-12-29): Der Pfeil „Abstand“
//! rastet auf Schritte, die vom Zoom abhängen (10 mm bei 1,9 Bildpunkten je mm, 5 mm bei 3,9,
//! 1 mm bei 16). Der Objektfang geht vor, Winkel bleiben auf ihrem eigenen Raster.

use egui::{Pos2, Rect, pos2};
use planora_app::extrude_dialog::ExtrudeForm;
use planora_app::extrude_grip::{GripMove, Pointer, grip_input, grip_point, world_for};
use planora_app::hole_grip::{self, HoleGripMove, HoleGripSpec, HoleGrips};
use planora_app::plane_grip::drag_step_mm;
use planora_app::state::*;
use planora_feature::{CameraMode, FeatureId, FeatureKind, FieldKey, SketchPlane, StandardPlane};
use planora_i18n::{DisplayUnit, with_unit};
use planora_math::{DVec2, DVec3};

const RECT: Rect = Rect {
    min: pos2(0.0, 0.0),
    max: pos2(1920.0, 1080.0),
};

/// Skizze 40 × 40 auf XY mit offenem Fenster „Extrudieren“.
fn form() -> (AppState, ExtrudeForm, FeatureId) {
    let mut s = AppState::new();
    let sk = s
        .add_sketch(SketchPlane::Standard(StandardPlane::XY))
        .unwrap();
    s.open_sketch(sk).unwrap();
    s.session_sketch_mut()
        .unwrap()
        .1
        .add_rectangle(DVec2::ZERO, DVec2::new(40.0, 40.0))
        .unwrap();
    s.close_sketch();
    let f = ExtrudeForm::new_create(&s, sk, None);
    (s, f, sk)
}

/// Blick waagerecht auf die Extrusion (Pfeil unverkürzt), parallel, `per_mm` Bildpunkte je mm.
fn look(s: &mut AppState, per_mm: f64) {
    s.set_camera_mode(CameraMode::Orthographic);
    let at = |distance: f32| {
        let mut c = planora_render::OrbitCamera::from_yaw_pitch(
            glam::Vec3::new(20.0, 20.0, 10.0),
            distance,
            0.6,
            0.0,
        );
        c.set_viewport(RECT.width(), RECT.height());
        c
    };
    *s.camera_mut() = at(100.0);
    let scale = |s: &AppState| {
        let size = glam::Vec2::new(RECT.width(), RECT.height());
        let c = s.camera();
        let p = |z: f32| c.project(glam::Vec3::new(20.0, 20.0, z), size).unwrap();
        f64::from(p(0.0).distance(p(10.0))) / 10.0
    };
    s.set_camera_mode(CameraMode::Orthographic);
    let now = scale(s);
    *s.camera_mut() = at((100.0 * now / per_mm) as f32);
    s.set_camera_mode(CameraMode::Orthographic);
    let now = scale(s);
    assert!((now - per_mm).abs() < 0.02 * per_mm, "{now} statt {per_mm}");
}

fn held(p: Pos2) -> Pointer {
    Pointer {
        down: true,
        pos: Some(p),
        ..Pointer::default()
    }
}

fn drag(s: &mut AppState, i: usize, to: f64) -> Option<GripMove> {
    let p0 = grip_point(s, RECT, i).expect("Griff im Bild");
    let p1 = world_for(s, RECT, i, p0, to).expect("Ziel im Bild");
    let press = Pointer {
        pressed: true,
        ..held(p0)
    };
    grip_input(s, RECT, Some(p0), press);
    let m = grip_input(s, RECT, Some(p1), held(p1));
    grip_input(s, RECT, Some(p1), Pointer::default());
    m
}

#[test]
fn the_step_matches_the_three_measured_zooms() {
    for (per_mm, step) in [(1.9, 10.0), (3.9, 5.0), (16.0, 1.0)] {
        assert_eq!(drag_step_mm(1.0 / per_mm), step, "{per_mm} px je mm");
        // Auch wenn der Pfeil bei der Messung schräg stand (Heimansicht, 0,816 verkürzt).
        assert_eq!(drag_step_mm(0.816 / per_mm), step, "{per_mm} verkürzt");
    }
}

#[test]
fn the_step_is_a_round_number_of_the_document_unit() {
    with_unit(DisplayUnit::Zoll, || {
        // 1,9 px je mm sind 48 px je Zoll: 0,5 Zoll sind 24 px, 0,2 Zoll nur 9,7 px.
        assert!((drag_step_mm(1.0 / 1.9) - 0.5 * 25.4).abs() < 1e-9);
        assert!((drag_step_mm(1.0 / 16.0) - 0.05 * 25.4).abs() < 1e-9);
    });
    with_unit(DisplayUnit::Zentimeter, || {
        assert_eq!(drag_step_mm(1.0 / 3.9), 5.0);
    });
}

#[test]
fn the_extrude_arrow_steps_with_the_zoom() {
    for (per_mm, to, want) in [(1.9, 33.0, 30.0), (3.9, 33.0, 35.0), (16.0, 12.4, 12.0)] {
        let (mut s, mut f, _) = form();
        look(&mut s, per_mm);
        f.publish_grip(&mut s);
        assert_eq!(drag(&mut s, 0, to), Some(GripMove::Side1(want)), "{per_mm}");
        assert!(f.take_grip(&mut s));
        assert_eq!(f.spec(&s).unwrap().height, want);
        // Getippt gilt jeder Wert.
        assert!(f.set_text(FieldKey::Hoehe, "12,345"));
        assert_eq!(f.spec(&s).unwrap().height, 12.345);
    }
}

#[test]
fn the_extrude_arrow_steps_in_inches() {
    with_unit(DisplayUnit::Zoll, || {
        let (mut s, mut f, _) = form();
        look(&mut s, 1.9);
        f.publish_grip(&mut s);
        let got = drag(&mut s, 0, 27.0);
        let Some(GripMove::Side1(v)) = got else {
            panic!("{got:?}")
        };
        assert!((v - 25.4).abs() < 1e-6, "{v}");
        assert!(f.take_grip(&mut s));
        assert_eq!(f.text(FieldKey::Hoehe), Some("1"));
    });
}

#[test]
fn a_body_height_goes_before_the_step_and_angles_keep_theirs() {
    let (mut s, mut f, _) = form();
    s.document
        .add_feature(
            "Hoch",
            FeatureKind::Box {
                size: DVec3::new(10.0, 10.0, 23.7),
                origin: DVec3::new(60.0, 0.0, 0.0),
            },
        )
        .unwrap();
    s.refresh();
    look(&mut s, 1.9);
    f.publish_grip(&mut s);
    let got = drag(&mut s, 0, 24.5);
    let Some(GripMove::Side1(v)) = got else {
        panic!("{got:?}")
    };
    assert!((v - 23.7).abs() < 1e-6, "{v}");
    assert_eq!(drag(&mut s, 2, 7.3), Some(GripMove::Taper(7.5)));
}

#[test]
fn hole_grips_step_with_the_zoom_and_never_reach_zero() {
    let (mut s, _, _) = form();
    look(&mut s, 1.9);
    let spec = HoleGripSpec {
        origin: DVec3::new(20.0, 20.0, 40.0),
        dir: -DVec3::Z,
        depth: Some(12.5),
        diameter: Some(30.0),
    };
    let mut go = |i: usize, to: f64| {
        let view = s.camera().view_dir().as_dvec3();
        s.hole_grip = Some(HoleGrips::follow(None, spec, view));
        let p0 = hole_grip::grip_point(&s, RECT, i).unwrap();
        let p1 = hole_grip::screen_for(&s, RECT, i, p0, to).unwrap();
        let press = Pointer {
            pressed: true,
            ..held(p0)
        };
        hole_grip::grip_input(&mut s, RECT, Some(p0), press);
        hole_grip::grip_input(&mut s, RECT, Some(p1), held(p1))
    };
    assert_eq!(go(0, 33.0), Some(HoleGripMove::Depth(30.0)));
    assert_eq!(go(0, 1.0), Some(HoleGripMove::Depth(10.0)));
    // Der Zeiger zieht den Radius: Ein Schritt im Durchmesser ist am Zeiger nur halb so breit.
    assert_eq!(go(1, 47.0), Some(HoleGripMove::Diameter(40.0)));
}
