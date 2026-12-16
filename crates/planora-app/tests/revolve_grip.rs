//! Winkelgriffe und Vorschau des Fensters „Drehen“ (TP 5b, Task 9, Spec §7): ein Pfeil je Seite
//! setzt den Winkel (gerastert auf 0,5°, über 360° hinaus weiterzählend) ins Feld, eine Formel
//! weicht dem Wert; die Vorschau der Drehung läuft im Hintergrund, zeigt Werkzeug und Ergebnis,
//! blendet die Beteiligten aus und meldet ein Scheitern wie das Übernehmen. Die Zugmathematik
//! headless gegen eine feste Kamera (keine GUI).

mod common;

use egui::{Pos2, Rect, pos2};
use planora_app::extrude_grip::Pointer;
use planora_app::extrude_preview::{ExtrudePreview, PreviewKey, PreviewSpec, Shown};
use planora_app::revolve_dialog::{RevolveDirectionKind, RevolveForm, RevolveKind};
use planora_app::revolve_grip::{
    RevolveGripMove, RevolveGripSpec, angle_from_pointer, grip_input, grip_point, value_label,
    world_for,
};
use planora_app::state::*;
use planora_feature::{
    BodyOp, BodyRef, FeatureId, FeatureKind, FieldKey, Formulas, Participants, ProfileSel,
    ROTATION_SIGN, RevolveOptions, SketchPlane, StandardPlane,
};
use planora_math::{DVec2, DVec3};
use planora_render::OrbitCamera;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

const RECT: Rect = Rect {
    min: pos2(0.0, 0.0),
    max: pos2(1920.0, 1080.0),
};

// ---- Hilfen ---------------------------------------------------------------------------------

/// Achse y durch den Ursprung, Winkel 0 in +x, Radius 10.
fn spec_y() -> RevolveGripSpec {
    RevolveGripSpec {
        axis_origin: DVec3::ZERO,
        axis_dir: DVec3::Y,
        zero_dir: DVec3::X,
        radius: 10.0,
        angle1: 0.0,
        angle2: None,
        symmetric: false,
    }
}

/// Strahl von oben (entlang −y) auf den Punkt der Ebene bei `deg` Grad in Drehrichtung.
fn ray_at(spec: &RevolveGripSpec, deg: f64) -> (DVec3, DVec3) {
    let q = glam::DQuat::from_axis_angle(spec.axis_dir, (ROTATION_SIGN * deg).to_radians());
    let p = spec.axis_origin + q * (spec.zero_dir * spec.radius);
    (p + spec.axis_dir * 50.0, -spec.axis_dir)
}

fn look_at(s: &mut AppState, target: glam::Vec3) {
    s.camera = OrbitCamera {
        target,
        distance: 60.0,
        pitch: 0.5,
        yaw: 0.6,
        ..OrbitCamera::default()
    };
    s.camera.set_viewport(RECT.width(), RECT.height());
}

/// Skizze in der XY-Ebene mit einem Rechteck `a`–`b` und der Achse (Konstruktionslinie) auf der
/// y-Achse.
fn sketch(s: &mut AppState, a: DVec2, b: DVec2) -> FeatureId {
    let sk = s
        .add_sketch(SketchPlane::Standard(StandardPlane::XY))
        .unwrap();
    s.open_sketch(sk).unwrap();
    {
        let session = s.session_sketch_mut().unwrap().1;
        session.add_rectangle(a, b).unwrap();
        let p = session.add_point(0.0, -2.0).unwrap();
        let q = session.add_point(0.0, 12.0).unwrap();
        let axis = session.add_line(p, q).unwrap();
        session.set_construction(axis, true).unwrap();
    }
    s.close_sketch();
    sk
}

/// Fenster „Drehen“ mit Typ „Teilweise“ und den Griffen im Bild.
fn partial() -> (AppState, RevolveForm) {
    let mut s = AppState::new();
    let sk = sketch(&mut s, DVec2::new(5.0, 0.0), DVec2::new(10.0, 10.0));
    look_at(&mut s, glam::Vec3::new(0.0, 5.0, 0.0));
    let mut f = RevolveForm::new_create(&s, sk, None);
    f.set_kind(RevolveKind::Angle);
    f.publish_grip(&mut s);
    (s, f)
}

fn held(p: Pos2) -> Pointer {
    Pointer {
        down: true,
        pos: Some(p),
        ..Pointer::default()
    }
}

fn press(s: &mut AppState, p: Pos2) {
    grip_input(
        s,
        RECT,
        Some(p),
        Pointer {
            pressed: true,
            down: true,
            pos: Some(p),
            ..Pointer::default()
        },
    );
}

/// Zieht den Griff `i` auf den Winkel `to`; der Wert des Zugs.
fn drag(s: &mut AppState, i: usize, to: f64) -> Option<(RevolveGripMove, f64)> {
    let p0 = grip_point(s, RECT, i).expect("Griff im Bild");
    let p1 = world_for(s, RECT, i, to).expect("Ziel im Bild");
    press(s, p0);
    let m = grip_input(s, RECT, Some(p1), held(p1));
    grip_input(s, RECT, Some(p1), Pointer::default());
    m
}

fn param(s: &mut AppState, name: &str, formula: &str) {
    use planora_feature::{ParamEdit, ParamUnit};
    let id = s.add_parameter().unwrap();
    s.edit_parameter(
        id,
        ParamEdit {
            name: name.into(),
            formula: formula.into(),
            unit: ParamUnit::Angle,
            comment: String::new(),
        },
    )
    .unwrap();
}

// ---- Zugmathematik --------------------------------------------------------------------------

#[test]
fn pointer_on_the_plus_90_ray_gives_90_degrees() {
    let spec = spec_y();
    let got = angle_from_pointer(&spec, RevolveGripMove::Angle1, ray_at(&spec, 90.0));
    assert_eq!(got, Some(90.0));
    // Seite 2 zählt in der Gegenrichtung: derselbe Strahl ist dort −90°.
    let spec = RevolveGripSpec {
        angle2: Some(0.0),
        ..spec
    };
    let got = angle_from_pointer(&spec, RevolveGripMove::Angle2, ray_at(&spec, 90.0));
    assert_eq!(got, Some(-90.0));
}

#[test]
fn pointer_snaps_to_half_degrees() {
    let spec = spec_y();
    let got = angle_from_pointer(&spec, RevolveGripMove::Angle1, ray_at(&spec, 44.7));
    assert_eq!(got, Some(44.5));
    let got = angle_from_pointer(&spec, RevolveGripMove::Angle1, ray_at(&spec, 44.8));
    assert_eq!(got, Some(45.0));
}

#[test]
fn pointer_beyond_a_full_turn_keeps_counting_and_negative_flips_direction() {
    // Der Griff steht schon bei 380°: Der Zeiger bei 40° meint 400°, nicht 40°.
    let spec = RevolveGripSpec {
        angle1: 380.0,
        ..spec_y()
    };
    let got = angle_from_pointer(&spec, RevolveGripMove::Angle1, ray_at(&spec, 40.0));
    assert_eq!(got, Some(400.0));
    // Gegen die Drehrichtung: negativer Winkel.
    let spec = spec_y();
    let got = angle_from_pointer(&spec, RevolveGripMove::Angle1, ray_at(&spec, -90.0));
    assert_eq!(got, Some(-90.0));
}

#[test]
fn symmetric_pointer_never_goes_below_zero() {
    let spec = RevolveGripSpec {
        symmetric: true,
        angle1: 30.0,
        ..spec_y()
    };
    // Gegen die Drehrichtung wäre −90°; bei „Symmetrisch“ bleibt es bei 0°.
    let got = angle_from_pointer(&spec, RevolveGripMove::Angle1, ray_at(&spec, -90.0));
    assert_eq!(got, Some(0.0));
    // In Drehrichtung zählt der Winkel weiter wie sonst.
    let got = angle_from_pointer(&spec, RevolveGripMove::Angle1, ray_at(&spec, 60.0));
    assert_eq!(got, Some(60.0));
}

#[test]
fn symmetric_drag_past_zero_stays_at_zero_and_label_shows_no_minus() {
    let (mut s, mut f) = partial();
    f.set_direction(RevolveDirectionKind::Symmetric);
    assert!(f.set_text(FieldKey::Winkel, "30"));
    f.publish_grip(&mut s);
    assert!(f.grip().unwrap().symmetric);
    let m = drag(&mut s, 0, -60.0);
    assert_eq!(m, Some((RevolveGripMove::Angle1, 0.0)));
    assert!(f.take_grip(&mut s));
    assert_eq!(f.spec(&s).unwrap().options.angle, 0.0);
    assert_eq!(value_label(&f.grip().unwrap(), 0).as_deref(), Some("0°"));
}

#[test]
fn pointer_on_the_axis_gives_none() {
    let spec = spec_y();
    // Der Strahl trifft die Achse selbst.
    let on_axis = (DVec3::new(0.0, 50.0, 0.0), -DVec3::Y);
    assert_eq!(
        angle_from_pointer(&spec, RevolveGripMove::Angle1, on_axis),
        None
    );
    // Der Strahl läuft parallel zur Ebene.
    let flat = (DVec3::new(0.0, 5.0, 0.0), DVec3::X);
    assert_eq!(
        angle_from_pointer(&spec, RevolveGripMove::Angle1, flat),
        None
    );
    // Seite 2 gibt es nicht.
    assert_eq!(
        angle_from_pointer(&spec, RevolveGripMove::Angle2, ray_at(&spec, 10.0)),
        None
    );
}

// ---- Griffe am Fenster ----------------------------------------------------------------------

#[test]
fn drag_replaces_a_formula_by_the_value() {
    let (mut s, mut f) = partial();
    assert!(f.set_text(FieldKey::Winkel, "45+45"));
    f.publish_grip(&mut s);
    assert_eq!(f.grip().unwrap().angle1, 90.0);
    let m = drag(&mut s, 0, 120.0);
    assert_eq!(m, Some((RevolveGripMove::Angle1, 120.0)));
    assert!(f.take_grip(&mut s));
    assert_eq!(f.text(FieldKey::Winkel), Some("120"));
    let spec = f.spec(&s).unwrap();
    assert_eq!(spec.options.angle, 120.0);
    assert!(
        !spec.formulas.contains_key(&FieldKey::Winkel),
        "keine Formel mehr"
    );
    assert_eq!(value_label(&f.grip().unwrap(), 0).as_deref(), Some("120°"));
}

#[test]
fn escape_during_a_drag_restores_the_formula_and_leaves_no_trace() {
    let (mut s, mut f) = partial();
    param(&mut s, "w", "30");
    f.set_text(FieldKey::Winkel, "w * 2");
    f.publish_grip(&mut s);
    let before = s.document.features().len();
    let p0 = grip_point(&s, RECT, 0).unwrap();
    let p1 = world_for(&s, RECT, 0, 100.0).unwrap();
    press(&mut s, p0);
    grip_input(&mut s, RECT, Some(p1), held(p1));
    f.take_grip(&mut s);
    assert_eq!(f.text(FieldKey::Winkel), Some("100"), "während des Zugs");
    grip_input(
        &mut s,
        RECT,
        Some(p1),
        Pointer {
            esc: true,
            ..held(p1)
        },
    );
    assert!(s.revolve_grip.as_ref().unwrap().esc_taken());
    assert!(f.take_grip(&mut s));
    assert_eq!(f.text(FieldKey::Winkel), Some("w * 2"));
    assert!(f.spec(&s).unwrap().formulas.contains_key(&FieldKey::Winkel));
    assert_eq!(s.document.features().len(), before, "nichts angelegt");
}

#[test]
fn no_grips_for_full_and_to_object() {
    let (mut s, mut f) = partial();
    assert!(f.grip().is_some(), "Teilweise hat Griffe");
    f.set_kind(RevolveKind::Full);
    f.publish_grip(&mut s);
    assert_eq!(f.grip(), None);
    assert!(s.revolve_grip.is_none());
    f.set_kind(RevolveKind::ToObject);
    f.publish_grip(&mut s);
    assert_eq!(f.grip(), None);
    assert!(s.revolve_grip.is_none());
}

#[test]
fn side_two_grip_only_for_two_sides() {
    let (mut s, mut f) = partial();
    assert_eq!(f.grip().unwrap().angle2, None, "eine Seite");
    f.set_direction(RevolveDirectionKind::Symmetric);
    assert_eq!(f.grip().unwrap().angle2, None, "symmetrisch");
    f.set_direction(RevolveDirectionKind::TwoSides);
    f.publish_grip(&mut s);
    assert!(f.grip().unwrap().angle2.is_some(), "zwei Seiten");
    assert!(s.revolve_grip.as_ref().unwrap().grip(1).is_some());
    // Seite 2 setzt ihr eigenes Feld.
    let m = drag(&mut s, 1, 60.0);
    assert_eq!(m, Some((RevolveGripMove::Angle2, 60.0)));
    f.take_grip(&mut s);
    assert_eq!(f.text(FieldKey::Winkel2), Some("60"));
    assert_eq!(f.text(FieldKey::Winkel), Some("90"), "Seite 1 bleibt");
}

#[test]
fn a_click_without_motion_changes_nothing() {
    let (mut s, mut f) = partial();
    let p0 = grip_point(&s, RECT, 0).unwrap();
    press(&mut s, p0);
    grip_input(&mut s, RECT, Some(p0), held(p0));
    grip_input(&mut s, RECT, Some(p0), Pointer::default());
    assert!(!f.take_grip(&mut s));
    assert_eq!(f.text(FieldKey::Winkel), Some("90"));
}

// ---- Vorschau -------------------------------------------------------------------------------

fn spec_with(
    sk: FeatureId,
    profiles: ProfileSel,
    axis: planora_sketch::model::CurveId,
) -> RevolveSpec {
    RevolveSpec {
        sketch: sk,
        profiles,
        axis,
        options: RevolveOptions::default(),
        formulas: Formulas::new(),
    }
}

fn profile0(s: &AppState, sk: FeatureId) -> (ProfileSel, planora_sketch::model::CurveId) {
    let refs = s.document.sketch_of(sk).unwrap().profiles().refs;
    let axis = planora_app::create_dialog::axis_candidates(s.document.sketch_of(sk).unwrap())[0].0;
    (ProfileSel::Refs(vec![refs[0].clone()]), axis)
}

#[test]
fn preview_for_revolve_shows_tool_and_result_and_hides_participants() {
    let mut s = AppState::new();
    // Ein Stab, den der Ring von x = 5 bis 8 durchtrennt: links (−3…5) und rechts (8…15) bleiben.
    let stab = s
        .document
        .add_feature(
            "Stab",
            FeatureKind::Box {
                size: DVec3::new(18.0, 2.0, 2.0),
                origin: DVec3::new(-3.0, 1.0, -1.0),
            },
        )
        .unwrap();
    s.refresh();
    let sk = sketch(&mut s, DVec2::new(5.0, 0.0), DVec2::new(8.0, 4.0));
    let (profiles, axis) = profile0(&s, sk);
    let mut spec = spec_with(sk, profiles, axis);
    spec.options.op = BodyOp::Cut;
    spec.options.participants = Participants::Fixed(vec![BodyRef {
        feature: stab,
        index: 0,
    }]);
    let mut pv = ExtrudePreview::new();
    pv.request(&s, spec, None);
    pv.settle(&s);
    assert!(pv.error().is_none(), "{:?}", pv.error());
    assert!(pv.mesh_count() > 0, "Werkzeug");
    assert_eq!(pv.result_count(), 2, "zwei Stücke");
    assert_eq!(
        pv.hidden(),
        &[BodyRef {
            feature: stab,
            index: 0
        }]
    );
    assert!(pv.hides(BodyRef {
        feature: stab,
        index: 0
    }));
    // Ausschneiden: rot und halbdurchsichtig.
    let cut = pv.overlay(true, DVec3::new(50.0, 50.0, 50.0));
    let red = planora_app::extrude_preview::color_of(BodyOp::Cut, true);
    assert!(cut.triangles.iter().any(|v| v.color[..3] == red[..3]));
    assert!(cut.triangles.iter().all(|v| v.color[3] < 1.0));
}

#[test]
fn preview_join_shows_the_tool_in_body_color() {
    let mut s = AppState::new();
    let sk = sketch(&mut s, DVec2::new(5.0, 0.0), DVec2::new(8.0, 4.0));
    let (profiles, axis) = profile0(&s, sk);
    let spec = spec_with(sk, profiles, axis);
    let mut pv = ExtrudePreview::new();
    pv.request(&s, spec, None);
    pv.settle(&s);
    assert!(pv.error().is_none(), "{:?}", pv.error());
    assert_eq!(pv.mesh_count(), 1);
    assert_eq!(
        pv.result_count(),
        0,
        "Neuer Körper: das Werkzeug ist das Ergebnis"
    );
    let o = pv.overlay(true, DVec3::new(50.0, 50.0, 50.0));
    let body = planora_app::extrude_preview::color_of(BodyOp::NewBody, true);
    assert_eq!(o.triangles[0].color[..3], body[..3]);
    assert!(o.triangles.iter().all(|v| v.color[3] < 1.0));
}

#[test]
fn preview_error_shows_the_same_text_as_apply() {
    let mut s = AppState::new();
    // Das Profil kreuzt die Achse (x −10…20).
    let sk = sketch(&mut s, DVec2::new(-10.0, 0.0), DVec2::new(20.0, 10.0));
    let (profiles, axis) = profile0(&s, sk);
    let spec = spec_with(sk, profiles, axis);
    let mut pv = ExtrudePreview::new();
    pv.request(&s, spec.clone(), None);
    pv.settle(&s);
    let shown = pv.error().expect("Meldung").to_string();
    assert!(!shown.is_empty());
    let applied = s.create_revolve(spec).unwrap_err();
    assert_eq!(shown, applied);
    assert_eq!(pv.mesh_count(), 0);
}

#[test]
fn new_input_cancels_the_running_preview() {
    let mut s = AppState::new();
    let sk = sketch(&mut s, DVec2::new(5.0, 0.0), DVec2::new(8.0, 4.0));
    let (profiles, axis) = profile0(&s, sk);
    let spec = spec_with(sk, profiles, axis);
    let saw_cancel = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&saw_cancel);
    let mut pv = ExtrudePreview::new();
    // Eine „lange“ Rechnung, die erst mit dem Abbruch endet.
    pv.request_with(
        PreviewKey {
            spec: PreviewSpec::Revolve(spec.clone()),
            editing: None,
            model: 0,
        },
        BodyOp::NewBody,
        move |progress| {
            let start = Instant::now();
            while !progress.is_cancelled() && start.elapsed() < Duration::from_secs(20) {
                std::thread::sleep(Duration::from_millis(5));
            }
            flag.store(progress.is_cancelled(), Ordering::SeqCst);
            Ok(Shown::default())
        },
    );
    assert!(pv.busy());
    let mut spec2 = spec.clone();
    spec2.options = RevolveOptions {
        extent: planora_feature::RevolveExtent::Angle,
        angle: 90.0,
        ..RevolveOptions::default()
    };
    assert!(pv.request(&s, spec2.clone(), None), "neue Eingabe");
    let t = Instant::now();
    while !saw_cancel.load(Ordering::SeqCst) && t.elapsed() < Duration::from_secs(10) {
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(
        saw_cancel.load(Ordering::SeqCst),
        "alter Auftrag abgebrochen"
    );
    assert_eq!(
        pv.key().unwrap().spec.as_revolve().unwrap().options.angle,
        90.0
    );
    pv.settle(&s);
    assert!(!pv.busy());
    assert_eq!(pv.mesh_count(), 1, "nur die neue Rechnung zählt");
    assert!(pv.error().is_none());
    // Gleiche Eingabe am gleichen Stand: kein neuer Auftrag.
    assert!(!pv.request(&s, spec2, None));
}

#[test]
fn a_drag_changes_neither_features_nor_undo_state() {
    let (mut s, mut f) = partial();
    let features = s.document.features().len();
    let edits = s.document.model_edit_count();
    drag(&mut s, 0, 150.0);
    f.take_grip(&mut s);
    f.sync_preview(&mut s);
    let mut pv = s.extrude_preview.take().unwrap();
    pv.settle(&s);
    s.extrude_preview = Some(pv);
    assert_eq!(s.document.features().len(), features);
    assert_eq!(s.document.model_edit_count(), edits);
    let pv = s.extrude_preview.as_ref().unwrap();
    assert!(pv.error().is_none(), "{:?}", pv.error());
    assert_eq!(pv.mesh_count(), 1);
    // Fenster zu: Griffe und Vorschau sind weg.
    RevolveForm::finish(&mut s);
    assert!(s.revolve_grip.is_none() && s.extrude_preview.is_none());
}

// ---- Ein Befehl zur Zeit, Aufräumen ----------------------------------------------------------

fn workspace() -> planora_app::workspace::Workspace {
    use planora_project::config::Config;
    use planora_project::library::Library;
    let root = common::temp_root("planora-revolve-grip");
    planora_app::workspace::Workspace::new(Some(Library::open(&root).unwrap()), Config::default())
}

/// Arbeitsbereich mit einer Drehung und einer Extrusion (beide aus Skizzen).
fn ws_with_both() -> (planora_app::workspace::Workspace, FeatureId, FeatureId) {
    let mut w = workspace();
    let s = &mut w.active_tab_mut().state;
    let sk = sketch(s, DVec2::new(5.0, 0.0), DVec2::new(8.0, 4.0));
    let (profiles, axis) = profile0(s, sk);
    let rev = s.create_revolve(spec_with(sk, profiles, axis)).unwrap();
    let sk2 = sketch(s, DVec2::new(5.0, 0.0), DVec2::new(8.0, 4.0));
    let f = planora_app::extrude_dialog::ExtrudeForm::new_create(s, sk2, None);
    let ext = s.create_extrude(f.spec(s).unwrap()).unwrap();
    s.selected_feature = Some(sk2);
    (w, rev, ext)
}

#[test]
fn opening_extrude_closes_a_revolve_edit_window_without_traces() {
    use planora_app::app::{self, CreateKind};
    let (mut w, rev, _) = ws_with_both();
    w.active_tab_mut().open_edit(rev);
    assert!(w.active_tab().feature_dialog.is_some());
    let features = w.active_tab().state.document.features().len();
    app::do_create(&mut w, CreateKind::Extrusion);
    let tab = w.active_tab();
    assert!(tab.feature_dialog.is_none(), "Bearbeiten-Fenster zu");
    assert!(tab.dialog.is_some(), "Extrudieren offen");
    assert!(tab.state.edit_marker.is_none(), "Marker zurück");
    assert!(tab.state.revolve_grip.is_none());
    assert_eq!(tab.state.document.features().len(), features);
}

#[test]
fn opening_a_revolve_edit_closes_the_extrude_create_window() {
    use planora_app::app::{self, CreateKind};
    let (mut w, rev, _) = ws_with_both();
    app::do_create(&mut w, CreateKind::Extrusion);
    assert!(w.active_tab().dialog.is_some());
    w.active_tab_mut().open_edit(rev);
    let tab = w.active_tab();
    assert!(tab.dialog.is_none(), "Extrudieren zu");
    assert!(tab.feature_dialog.is_some(), "Bearbeiten offen");
}

#[test]
fn opening_an_extrude_edit_closes_the_revolve_create_window_and_its_grips() {
    use planora_app::app::{self, CreateKind};
    let (mut w, _, ext) = ws_with_both();
    app::do_create(&mut w, CreateKind::Revolution);
    assert!(w.active_tab().dialog.is_some());
    // Griffe und Vorschau des Drehen-Fensters stehen.
    {
        let s = &mut w.active_tab_mut().state;
        let (mut s2, mut f) = partial();
        f.publish_grip(&mut s2);
        s.revolve_grip = s2.revolve_grip;
        assert!(s.revolve_grip.is_some());
    }
    w.active_tab_mut().open_edit(ext);
    let tab = w.active_tab();
    assert!(tab.dialog.is_none(), "Drehen zu");
    assert!(tab.feature_dialog.is_some(), "Bearbeiten offen");
    assert!(tab.state.revolve_grip.is_none(), "Winkelgriffe weg");
    assert!(tab.state.extrude_preview.is_none());
}

#[test]
fn opening_revolve_over_an_extrude_edit_closes_it() {
    use planora_app::app::{self, CreateKind};
    let (mut w, _, ext) = ws_with_both();
    w.active_tab_mut().open_edit(ext);
    assert!(w.active_tab().feature_dialog.is_some());
    app::do_create(&mut w, CreateKind::Revolution);
    let tab = w.active_tab();
    assert!(tab.feature_dialog.is_none());
    assert!(tab.dialog.is_some());
    assert!(tab.state.edit_marker.is_none());
}

#[test]
fn grips_do_not_survive_a_window_closed_on_another_way() {
    let (mut w, _, _) = ws_with_both();
    let (mut s2, mut f) = partial();
    f.publish_grip(&mut s2);
    let tab = w.active_tab_mut();
    tab.state.revolve_grip = s2.revolve_grip;
    assert!(tab.state.revolve_grip.is_some());
    // Kein Fenster mehr offen (Rückgängig, Skizze öffnen, Tabwechsel …): der Aufräumpfad greift.
    planora_app::app::clear_profile_pick_without_dialog(tab);
    assert!(tab.state.revolve_grip.is_none());
}

// ---- Ersetzen eines gleichartigen Fensters ---------------------------------------------------

/// Stellt Winkelgriffe des Drehen-Fensters in den Zustand des Tabs (wie ein offenes Fenster).
fn put_grips(w: &mut planora_app::workspace::Workspace) {
    let (mut s2, mut f) = partial();
    f.publish_grip(&mut s2);
    w.active_tab_mut().state.revolve_grip = s2.revolve_grip;
    assert!(w.active_tab().state.revolve_grip.is_some());
}

fn assert_clean(w: &planora_app::workspace::Workspace, features: usize) {
    let st = &w.active_tab().state;
    assert!(st.revolve_grip.is_none(), "Winkelgriffe weg");
    assert!(st.extrude_grip.is_none() && st.extrude_preview.is_none());
    assert!(st.edit_marker.is_none(), "Marker zurück");
    assert_eq!(st.document.features().len(), features);
}

#[test]
fn create_over_create_cleans_up_in_both_orders() {
    use planora_app::app::{self, CreateKind};
    for (first, second) in [
        (CreateKind::Revolution, CreateKind::Extrusion),
        (CreateKind::Extrusion, CreateKind::Revolution),
    ] {
        let (mut w, _, _) = ws_with_both();
        let features = w.active_tab().state.document.features().len();
        app::do_create(&mut w, first);
        put_grips(&mut w);
        app::do_create(&mut w, second);
        assert!(w.active_tab().dialog.is_some());
        assert_clean(&w, features);
    }
}

#[test]
fn edit_over_edit_cleans_up_in_both_orders() {
    let (mut w, rev, ext) = ws_with_both();
    let features = w.active_tab().state.document.features().len();
    for (first, second) in [(rev, ext), (ext, rev)] {
        w.active_tab_mut().open_edit(first);
        put_grips(&mut w);
        w.active_tab_mut().open_edit(second);
        assert!(w.active_tab().feature_dialog.is_some());
        let st = &w.active_tab().state;
        assert!(st.revolve_grip.is_none(), "Winkelgriffe weg");
        assert!(
            st.edit_marker.is_none_or(|e| e.step == second),
            "Marker des alten Features zurückgesetzt"
        );
        assert_eq!(st.document.features().len(), features);
        w.active_tab_mut().feature_dialog = None;
    }
}
