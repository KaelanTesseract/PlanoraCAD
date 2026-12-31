//! Griffe und Vorschau des Fensters „Extrudieren“ (TP 5a, Task 9, Spec §6 und §7): Pfeil je Seite
//! und Drehgriff für den Konuswinkel setzen ihre Werte (gerastert auf den Schritt des Zooms bzw. 0,5°) ins Feld,
//! eine Formel weicht dem Wert, der Vorschlag der Operation folgt dem Zug, die Vorschau läuft im
//! Hintergrund, bricht bei neuer Eingabe ab und meldet ein Scheitern wie das Übernehmen. Die
//! Zugmathematik headless gegen eine feste Kamera (keine GUI).

mod common;

use egui::{Pos2, Rect, pos2};
use planora_app::extrude_dialog::{DirectionKind, ExtrudeForm, StartKind};
use planora_app::extrude_grip::value_label;
use planora_app::extrude_grip::{
    ANGLE_STEP, ExtrudeGripSpec, ExtrudeGrips, GripMove, LENGTH_STEP, Pointer, grip_input,
    grip_point, snap, world_for,
};
use planora_app::extrude_preview::{ExtrudePreview, PreviewKey, PreviewSpec, Shown};
use planora_app::state::*;
use planora_feature::planes::PlaneBase;
use planora_feature::{
    BodyOp, FaceRef, FeatureId, FeatureKind, FieldKey, Formulas, ParamEdit, ParamUnit, ProfileSel,
    SketchPlane, StandardPlane,
};
use planora_math::{DVec2, DVec3, Tolerance};
use planora_render::OrbitCamera;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

const RECT: Rect = Rect {
    min: pos2(0.0, 0.0),
    max: pos2(1920.0, 1080.0),
};

// ---- Hilfen ---------------------------------------------------------------------------------

fn look_at(s: &mut AppState, target: glam::Vec3) {
    *s.camera_mut() = OrbitCamera::from_yaw_pitch(target, 90.0, 0.6, 0.5);
    s.camera_mut().set_viewport(RECT.width(), RECT.height());
}

fn quader(s: &mut AppState, origin: DVec3) -> FeatureId {
    let id = s
        .document
        .add_feature(
            "Quader",
            FeatureKind::Box {
                size: DVec3::splat(10.0),
                origin,
            },
        )
        .unwrap();
    s.refresh();
    id
}

fn top_face(s: &AppState, q: FeatureId) -> FaceRef {
    let solid = s
        .document
        .body(planora_feature::BodyRef {
            feature: q,
            index: 0,
        })
        .unwrap();
    let (id, _) = solid
        .faces
        .iter()
        .find(|(f, _)| {
            planora_sketch::plane_of_face(solid, *f).is_some_and(|fr| fr.z.dot(DVec3::Z) > 0.999)
        })
        .unwrap();
    FaceRef::from_face(solid, id, &Tolerance::default()).unwrap()
}

fn rect_sketch(s: &mut AppState, plane: SketchPlane, a: DVec2, b: DVec2) -> FeatureId {
    let sk = s.add_sketch(plane).unwrap();
    s.open_sketch(sk).unwrap();
    s.session_sketch_mut()
        .unwrap()
        .1
        .add_rectangle(a, b)
        .unwrap();
    s.close_sketch();
    sk
}

/// Ein Quader (10 mm) mit einer Skizze auf seiner Oberseite; das Fenster dazu mit den Griffen
/// im Bild.
fn on_face() -> (AppState, ExtrudeForm, FeatureId) {
    let mut s = AppState::new();
    let q = quader(&mut s, DVec3::ZERO);
    let face = top_face(&s, q);
    let sk = rect_sketch(
        &mut s,
        SketchPlane::OnFace(face),
        DVec2::new(2.0, 2.0),
        DVec2::new(8.0, 8.0),
    );
    look_at(&mut s, glam::Vec3::new(5.0, 5.0, 10.0));
    let mut f = ExtrudeForm::new_create(&s, sk, None);
    f.publish_grip(&mut s);
    (s, f, sk)
}

/// Zieht den Griff `i` auf den Wert `to` (Zeiger drücken, bewegen, loslassen); der Wert des
/// Zugs.
fn drag(s: &mut AppState, i: usize, to: f64) -> Option<GripMove> {
    let p0 = grip_point(s, RECT, i).expect("Griff im Bild");
    let p1 = world_for(s, RECT, i, p0, to).expect("Ziel im Bild");
    press(s, p0);
    let m = grip_input(s, RECT, Some(p1), held(p1));
    grip_input(s, RECT, Some(p1), Pointer::default());
    m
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
            ..held(p)
        },
    );
}

fn param(s: &mut AppState, name: &str, formula: &str) {
    let id = s.add_parameter().unwrap();
    s.edit_parameter(
        id,
        ParamEdit {
            name: name.into(),
            formula: formula.into(),
            unit: ParamUnit::Length,
            comment: String::new(),
        },
    )
    .unwrap();
}

// ---- Griffe ---------------------------------------------------------------------------------

#[test]
fn dragging_arrow_changes_distance_field() {
    let (mut s, mut f, _) = on_face();
    assert_eq!(f.text(FieldKey::Hoehe), Some("10"));
    let m = drag(&mut s, 0, 12.34);
    assert_eq!(m, Some(GripMove::Side1(12.0)), "Schritt 1 mm hier");
    assert!(f.take_grip(&mut s));
    assert_eq!(f.text(FieldKey::Hoehe), Some("12"));
    assert_eq!(f.spec(&s).unwrap().height, 12.0);
    // Der Pfeil sitzt jetzt am neuen Ende.
    f.publish_grip(&mut s);
    let g = f.grip().unwrap();
    assert_eq!(g.side1, 12.0);
    assert!(!f.take_grip(&mut s), "nichts mehr abzuholen");
}

/// E2-043, in Fusion gemessen: In der Nähe einer Körperhöhe springt der Pfeil genau dorthin und
/// meldet „Objektfang: 20“; ausgeblendete Körper zählen nicht.
#[test]
fn the_arrow_catches_the_height_of_a_body() {
    let (mut s, mut f, _) = on_face();
    let kind = FeatureKind::Box {
        size: DVec3::new(10.0, 10.0, 30.04),
        origin: DVec3::new(20.0, 0.0, 0.0),
    };
    let tall = s.document.add_feature("Hoch", kind).unwrap();
    s.refresh();
    look_at(&mut s, glam::Vec3::new(5.0, 5.0, 10.0));
    f.publish_grip(&mut s);
    let Some(GripMove::Side1(v)) = drag(&mut s, 0, 20.2) else {
        panic!("Pfeil")
    };
    assert!((v - 20.04).abs() < 1e-9, "{v}");
    assert_eq!(drag(&mut s, 0, 14.32), Some(GripMove::Side1(14.0)));
    let j = s.bodies.iter().position(|b| b.source.feature == tall);
    s.set_body_hidden(j.unwrap(), true);
    assert_eq!(drag(&mut s, 0, 20.2), Some(GripMove::Side1(20.0)));
}

#[test]
fn dragging_into_body_switches_suggested_op_to_cut() {
    let (mut s, mut f, _) = on_face();
    assert_eq!(f.op(), BodyOp::Join, "heraus: Verbinden");
    assert_eq!(drag(&mut s, 0, -5.0), Some(GripMove::Side1(-5.0)));
    assert!(f.take_grip(&mut s));
    assert_eq!(f.op(), BodyOp::Cut, "hinein: Ausschneiden");
    assert_eq!(f.spec(&s).unwrap().options.op, BodyOp::Cut);
    // Wieder heraus: der Vorschlag folgt, solange der Nutzer nichts gewählt hat.
    f.publish_grip(&mut s);
    assert_eq!(drag(&mut s, 0, 6.0), Some(GripMove::Side1(6.0)));
    f.take_grip(&mut s);
    assert_eq!(f.op(), BodyOp::Join);
    // Hat der Nutzer die Operation gewählt, bleibt sie.
    f.set_op(BodyOp::Join);
    f.publish_grip(&mut s);
    drag(&mut s, 0, -5.0);
    f.take_grip(&mut s);
    assert_eq!(f.op(), BodyOp::Join, "selbst gewählt: kein Vorschlag mehr");
}

#[test]
fn taper_handle_sets_angle() {
    let (mut s, mut f, _) = on_face();
    assert!(f.grip().unwrap().taper_handle);
    assert_eq!(drag(&mut s, 2, 7.3), Some(GripMove::Taper(7.5)), "0,5°");
    assert!(f.take_grip(&mut s));
    assert_eq!(f.text(FieldKey::Verjuengung), Some("7,5"));
    assert_eq!(f.spec(&s).unwrap().taper, 7.5);
    f.publish_grip(&mut s);
    assert_eq!(f.grip().unwrap().taper, 7.5);
    assert_eq!(drag(&mut s, 2, 7.2), Some(GripMove::Taper(7.0)));
}

#[test]
fn snapping_rounds_to_tenth_millimetre_and_half_degree() {
    assert_eq!(snap(12.34, LENGTH_STEP), 12.3);
    assert_eq!(snap(12.36, LENGTH_STEP), 12.4);
    assert_eq!(snap(-0.04, LENGTH_STEP), 0.0);
    assert!(snap(-0.04, LENGTH_STEP).is_sign_positive(), "nie „-0“");
    assert_eq!(snap(7.3, ANGLE_STEP), 7.5);
    assert_eq!(snap(7.2, ANGLE_STEP), 7.0);
    assert_eq!(snap(-7.3, ANGLE_STEP), -7.5);
}

#[test]
fn dragging_replaces_formula_with_value_and_escape_restores_it() {
    let (mut s, _, sk) = on_face();
    param(&mut s, "breite", "7");
    let mut f = ExtrudeForm::new_create(&s, sk, None);
    assert!(f.set_text(FieldKey::Hoehe, "breite * 2"));
    f.publish_grip(&mut s);
    assert_eq!(f.grip().unwrap().side1, 14.0);
    // Ziehen: Der Wert ersetzt die Formel.
    drag(&mut s, 0, 20.0);
    f.take_grip(&mut s);
    assert_eq!(f.text(FieldKey::Hoehe), Some("20"));
    let spec = f.spec(&s).unwrap();
    assert_eq!(spec.height, 20.0);
    assert!(
        !spec.formulas.contains_key(&FieldKey::Hoehe),
        "keine Formel mehr"
    );
    // Esc mitten im Zug stellt Wert und Formel von vorher zurück.
    let mut f = ExtrudeForm::new_create(&s, sk, None);
    f.set_text(FieldKey::Hoehe, "breite * 2");
    f.publish_grip(&mut s);
    let p0 = grip_point(&s, RECT, 0).unwrap();
    let p1 = world_for(&s, RECT, 0, p0, 30.0).unwrap();
    press(&mut s, p0);
    grip_input(&mut s, RECT, Some(p1), held(p1));
    f.take_grip(&mut s);
    assert_eq!(f.text(FieldKey::Hoehe), Some("30"), "während des Zugs");
    grip_input(
        &mut s,
        RECT,
        Some(p1),
        Pointer {
            esc: true,
            ..held(p1)
        },
    );
    assert!(
        s.extrude_grip.as_ref().unwrap().esc_taken(),
        "Fenster bleibt"
    );
    assert!(f.take_grip(&mut s));
    assert_eq!(f.text(FieldKey::Hoehe), Some("breite * 2"));
    assert!(f.spec(&s).unwrap().formulas.contains_key(&FieldKey::Hoehe));
    assert_eq!(f.spec(&s).unwrap().height, 14.0);
}

#[test]
fn click_without_motion_changes_nothing() {
    let (mut s, mut f, _) = on_face();
    f.set_text(FieldKey::Hoehe, "10,04");
    f.publish_grip(&mut s);
    let p0 = grip_point(&s, RECT, 0).unwrap();
    press(&mut s, p0);
    grip_input(&mut s, RECT, Some(p0), held(p0));
    grip_input(&mut s, RECT, Some(p0), Pointer::default());
    assert!(!f.take_grip(&mut s));
    assert_eq!(
        f.text(FieldKey::Hoehe),
        Some("10,04"),
        "nicht auf 10,0 gerastert"
    );
}

#[test]
fn two_sides_give_second_arrow_and_start_offset_moves_origin() {
    let (mut s, mut f, _) = on_face();
    f.set_direction(DirectionKind::TwoSides);
    f.publish_grip(&mut s);
    let g = f.grip().unwrap();
    assert!(g.side2.is_some());
    assert_eq!(drag(&mut s, 1, 4.0), Some(GripMove::Side2(4.0)));
    assert!(f.take_grip(&mut s));
    assert_eq!(f.text(FieldKey::Abstand2), Some("4"));
    // Start „Versatz“: Der Ursprung wandert mit.
    let base = f.grip().unwrap().origin;
    f.set_start(StartKind::Offset);
    f.set_text(FieldKey::StartVersatz, "3");
    f.publish_grip(&mut s);
    let moved = f.grip().unwrap().origin;
    assert!((moved - base - f.grip().unwrap().dir * 3.0).length() < 1e-9);
}

#[test]
fn start_object_and_edited_face_profile_give_a_grip() {
    let mut s = AppState::new();
    let q = quader(&mut s, DVec3::ZERO);
    let face = top_face(&s, q);
    let sk = rect_sketch(
        &mut s,
        SketchPlane::Standard(StandardPlane::XY),
        DVec2::new(2.0, 2.0),
        DVec2::new(8.0, 8.0),
    );
    // Start „Objekt“: die Oberseite des Quaders (z = 10) ist die Ebene des Ursprungs.
    let mut f = ExtrudeForm::new_create(&s, sk, None);
    assert!(f.grip().is_some());
    f.set_start(StartKind::Object);
    assert!(f.grip().is_none(), "ohne Objekt keine Lage");
    f.set_start_object(PlaneBase::Face(face.clone()));
    // Neu rechnen lassen (wie jedes Bild des Fensters).
    f.publish_grip(&mut s);
    let g = f.grip().expect("Griff bei Start Objekt");
    assert!((g.origin.z - 10.0).abs() < 1e-9, "{:?}", g.origin);
    // Fläche als Profil, dann Bearbeiten: die Lage kommt aus dem Körper.
    let mut spec = ExtrudeSpec {
        sketch: q,
        profiles: ProfileSel::Faces(vec![face]),
        height: 3.0,
        taper: 0.0,
        options: Default::default(),
        formulas: Formulas::new(),
    };
    spec.options.op = BodyOp::Join;
    let e = s.create_extrude(spec).unwrap();
    let f = ExtrudeForm::edit(&s, e).unwrap();
    let g = f
        .grip()
        .expect("Griff beim Bearbeiten einer Flächen-Extrusion");
    assert!((g.dir - DVec3::Z).length() < 1e-9);
    assert!((g.origin.z - 10.0).abs() < 1e-9, "{:?}", g.origin);
    assert_eq!(g.side1, 3.0);
}

#[test]
fn grips_follow_keeps_drag_between_frames() {
    let spec = ExtrudeGripSpec {
        origin: DVec3::ZERO,
        dir: DVec3::Z,
        side1: 5.0,
        side2: None,
        taper_handle: true,
        taper: 0.0,
        catch: true,
    };
    let a = ExtrudeGrips::follow(None, spec);
    assert!(a.grip(0).is_some() && a.grip(2).is_some() && a.grip(1).is_none());
    let b = ExtrudeGrips::follow(
        Some(a),
        ExtrudeGripSpec {
            side2: Some(2.0),
            ..spec
        },
    );
    assert!(b.grip(1).is_some());
}

// ---- Vorschau -------------------------------------------------------------------------------

fn free_spec(s: &mut AppState) -> (FeatureId, ExtrudeSpec) {
    let sk = rect_sketch(
        s,
        SketchPlane::Standard(StandardPlane::XY),
        DVec2::ZERO,
        DVec2::new(4.0, 3.0),
    );
    let f = ExtrudeForm::new_create(s, sk, None);
    (sk, f.spec(s).unwrap())
}

fn key_of(spec: &ExtrudeSpec) -> PreviewKey {
    PreviewKey {
        spec: PreviewSpec::Extrude(spec.clone()),
        editing: None,
        model: 0,
    }
}

#[test]
fn preview_is_cancelled_on_new_input() {
    let mut s = AppState::new();
    let (_, spec) = free_spec(&mut s);
    let saw_cancel = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&saw_cancel);
    let mut pv = ExtrudePreview::new();
    // Eine „lange“ Rechnung, die erst mit dem Abbruch endet.
    pv.request_with(key_of(&spec), BodyOp::NewBody, move |progress| {
        let start = Instant::now();
        while !progress.is_cancelled() && start.elapsed() < Duration::from_secs(20) {
            std::thread::sleep(Duration::from_millis(5));
        }
        flag.store(progress.is_cancelled(), Ordering::SeqCst);
        Ok(Shown::default())
    });
    assert!(pv.busy());
    // Neue Eingabe: der laufende Auftrag wird abgebrochen, ein neuer läuft.
    let mut spec2 = spec.clone();
    spec2.height = 25.0;
    assert!(
        pv.request(&s, spec2.clone(), None),
        "neue Eingabe, neuer Auftrag"
    );
    let t = Instant::now();
    while !saw_cancel.load(Ordering::SeqCst) && t.elapsed() < Duration::from_secs(10) {
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(
        saw_cancel.load(Ordering::SeqCst),
        "alter Auftrag abgebrochen"
    );
    assert_eq!(pv.key().unwrap().spec.as_extrude().unwrap().height, 25.0);
    pv.settle(&s);
    assert!(!pv.busy());
    assert_eq!(pv.mesh_count(), 1, "nur die neue Rechnung zählt");
    assert!(pv.error().is_none());
    // Gleiche Eingabe am gleichen Stand: kein neuer Auftrag.
    assert!(!pv.request(&s, spec2, None));
}

#[test]
fn preview_shows_tool_in_body_color_for_join_and_red_for_cut() {
    let mut s = AppState::new();
    let q = quader(&mut s, DVec3::ZERO);
    let face = top_face(&s, q);
    let sk = rect_sketch(
        &mut s,
        SketchPlane::OnFace(face),
        DVec2::new(2.0, 2.0),
        DVec2::new(8.0, 8.0),
    );
    let f = ExtrudeForm::new_create(&s, sk, None);
    let mut spec = f.spec(&s).unwrap();
    assert_eq!(spec.options.op, BodyOp::Join);
    let eye = DVec3::new(50.0, 50.0, 50.0);
    let mut pv = ExtrudePreview::new();
    pv.request(&s, spec.clone(), None);
    pv.settle(&s);
    assert!(pv.error().is_none(), "{:?}", pv.error());
    let join = pv.overlay(true, eye);
    assert!(!join.triangles.is_empty() && !join.lines.is_empty());
    assert!(
        join.triangles.iter().all(|v| v.color[3] < 1.0),
        "halbdurchsichtig"
    );
    assert!(
        join.triangles
            .iter()
            .any(|v| (v.color[3] - 0.45).abs() < 1e-6),
        "Werkzeug"
    );
    assert!(
        join.triangles
            .iter()
            .any(|v| (v.color[3] - 0.35).abs() < 1e-6),
        "Ergebnis"
    );
    let body = planora_app::extrude_preview::color_of(BodyOp::Join, true);
    assert_eq!(join.triangles[0].color[..3], body[..3], "Körperfarbe");
    // Ausschneiden: rot und halbdurchsichtig.
    spec.height = -3.0;
    spec.options.op = BodyOp::Cut;
    spec.options.participants =
        planora_feature::Participants::Fixed(vec![planora_feature::BodyRef {
            feature: q,
            index: 0,
        }]);
    pv.request(&s, spec, None);
    pv.settle(&s);
    assert!(pv.error().is_none(), "{:?}", pv.error());
    let cut = pv.overlay(true, eye);
    let red = planora_app::extrude_preview::color_of(BodyOp::Cut, true);
    assert!(
        cut.triangles.iter().any(|v| v.color[..3] == red[..3]),
        "Werkzeug rot"
    );
    assert!(red[0] > red[1] && red[0] > red[2], "rot");
    assert!(
        cut.triangles.iter().all(|v| v.color[3] < 1.0),
        "halbdurchsichtig"
    );
}

#[test]
fn preview_failure_shows_message_in_dialog() {
    let mut s = AppState::new();
    // Ein Körper weit weg: Ausschneiden ohne Berührung scheitert.
    quader(&mut s, DVec3::new(100.0, 100.0, 100.0));
    let sk = rect_sketch(
        &mut s,
        SketchPlane::Standard(StandardPlane::XY),
        DVec2::ZERO,
        DVec2::new(4.0, 3.0),
    );
    look_at(&mut s, glam::Vec3::new(2.0, 2.0, 5.0));
    let mut f = ExtrudeForm::new_create(&s, sk, None);
    f.set_op(BodyOp::Cut);
    let spec = f.spec(&s).expect("Eingaben sind vollständig");
    let mut pv = ExtrudePreview::new();
    pv.request(&s, spec, None);
    pv.settle(&s);
    let preview_msg = pv.error().expect("Vorschau scheitert").to_string();
    assert!(!preview_msg.is_empty());
    assert_eq!(pv.mesh_count(), 0);
    // Dieselbe Meldung wie beim Übernehmen.
    let before = s.document.features().len();
    assert!(!f.run(&mut s), "Übernehmen scheitert");
    assert_eq!(f.error().as_deref(), Some(preview_msg.as_str()));
    assert_eq!(s.document.features().len(), before, "nichts angelegt");
    // Das Fenster zeigt sie: sync_preview + ein Bild.
    let mut f = ExtrudeForm::new_create(&s, sk, None);
    f.set_op(BodyOp::Cut);
    f.sync_preview(&mut s);
    let mut pv = s.extrude_preview.take().unwrap();
    pv.settle(&s);
    s.extrude_preview = Some(pv);
    let ctx = egui::Context::default();
    ctx.set_fonts(planora_app::fonts::definitions());
    planora_app::theme::apply(&ctx, true);
    let mut seen = String::new();
    for _ in 0..3 {
        let raw = egui::RawInput {
            screen_rect: Some(RECT),
            ..Default::default()
        };
        let out = ctx.run_ui(raw, |ui| {
            f.show(ui.ctx(), &mut s);
        });
        seen.clear();
        for c in &out.shapes {
            collect(&c.shape, &mut seen);
        }
        out.drop_without_applying_deltas();
    }
    assert!(seen.contains(&preview_msg), "{seen}");
    // Schließen räumt Griffe und Vorschau weg.
    ExtrudeForm::finish(&mut s);
    assert!(s.extrude_preview.is_none() && s.extrude_grip.is_none());
}

fn collect(shape: &egui::epaint::Shape, out: &mut String) {
    match shape {
        egui::epaint::Shape::Vec(v) => v.iter().for_each(|s| collect(s, out)),
        egui::epaint::Shape::Text(t) => {
            out.push_str(t.galley.text());
            out.push('\n');
        }
        _ => {}
    }
}

// ---- Fix-Runde 1 ------------------------------------------------------------------------------

fn height_spec(base: &ExtrudeSpec, h: f64) -> ExtrudeSpec {
    ExtrudeSpec {
        height: h,
        ..base.clone()
    }
}

#[test]
fn many_quick_inputs_run_at_most_one_job_and_end_at_the_last_value() {
    let mut s = AppState::new();
    let (_, base) = free_spec(&mut s);
    let mut pv = ExtrudePreview::new();
    // Beim Ziehen: viele Werte hintereinander, kein Bild bleibt stehen.
    for i in 0..40 {
        pv.request(&s, height_spec(&base, 5.0 + i as f64 * 0.1), None);
        pv.tick(&s, true);
        assert!(pv.live_jobs() <= 1, "Lauf {i}");
    }
    assert!(pv.started() <= 1, "Ruhe beim Ziehen: {}", pv.started());
    // Ohne Ruhe-Wartezeit: Wunsch, Start, neuer Wunsch (bricht ab), Start erst nach dem Ende.
    for i in 0..30 {
        pv.request(&s, height_spec(&base, 20.0 + i as f64), None);
        pv.tick(&s, false);
        assert!(pv.live_jobs() <= 1, "Lauf {i}");
    }
    pv.settle(&s);
    assert!(!pv.busy());
    assert_eq!(pv.key().unwrap().spec.as_extrude().unwrap().height, 49.0);
    assert_eq!(pv.mesh_count(), 1);
    assert!(pv.error().is_none());
    // Die Vorschau gehört zum letzten Wert: Ihre Höhe ist 49 mm (Hülle des Werkzeugs).
    let top = pv.overlay(true, DVec3::new(50.0, 50.0, 50.0));
    let max_z = top
        .lines
        .iter()
        .map(|v| v.position[2])
        .fold(f32::MIN, f32::max);
    assert!((max_z - 49.0).abs() < 1e-3, "{max_z}");
    assert!(pv.started() < 30, "zusammengefasst: {}", pv.started());
}

#[test]
fn old_message_is_dropped_when_a_new_request_comes() {
    let mut s = AppState::new();
    quader(&mut s, DVec3::new(100.0, 100.0, 100.0));
    let (_, base) = free_spec(&mut s);
    let mut bad = base.clone();
    bad.options.op = BodyOp::Cut;
    let mut pv = ExtrudePreview::new();
    pv.request(&s, bad, None);
    pv.settle(&s);
    assert!(pv.error().is_some());
    pv.request(&s, height_spec(&base, 7.0), None);
    assert!(
        pv.error().is_none(),
        "alte Meldung weg, sobald neue Eingabe da ist"
    );
}

#[test]
fn cut_preview_shows_result_with_hole_and_hides_the_participant() {
    let mut s = AppState::new();
    let q = quader(&mut s, DVec3::ZERO);
    let face = top_face(&s, q);
    let sk = rect_sketch(
        &mut s,
        SketchPlane::OnFace(face),
        DVec2::new(2.0, 2.0),
        DVec2::new(8.0, 8.0),
    );
    look_at(&mut s, glam::Vec3::new(5.0, 5.0, 10.0));
    let mut f = ExtrudeForm::new_create(&s, sk, None);
    f.set_text(FieldKey::Hoehe, "-3");
    f.publish_grip(&mut s);
    assert_eq!(f.op(), BodyOp::Cut);
    let mut pv = ExtrudePreview::new();
    pv.request(&s, f.spec(&s).unwrap(), None);
    pv.settle(&s);
    assert!(pv.error().is_none(), "{:?}", pv.error());
    assert_eq!(pv.result_count(), 1);
    let original = s.bodies[0].mesh.indices.len() / 3;
    assert!(
        pv.result_triangles() > original,
        "Loch: {} gegen {original}",
        pv.result_triangles()
    );
    assert_eq!(pv.mesh_count(), 1, "Werkzeug");
    let r = planora_feature::BodyRef {
        feature: q,
        index: 0,
    };
    assert_eq!(pv.hidden(), &[r][..]);
    // Der Körper wird nicht gezeichnet, solange die Vorschau da ist.
    s.extrude_preview = Some(pv);
    // Nur gezeichnet wird er nicht: Wählen, Fangen, Messen und der Baum sehen ihn weiter.
    assert!(!s.is_body_hidden(0), "Baum und Wählen sehen den Körper");
    s.rebuild_scene();
    let at = planora_app::plane_grip::screen_of(&s, RECT, DVec3::new(5.0, 5.0, 10.0)).unwrap();
    let picked = s.pick(
        glam::Vec2::new(at.x, at.y),
        glam::Vec2::new(RECT.width(), RECT.height()),
    );
    assert!(
        matches!(picked, Some(planora_render::Pick::Face(f)) if f.body == 0),
        "{picked:?}"
    );
    ExtrudeForm::finish(&mut s);
    assert!(!s.is_body_hidden(0));
    // Verbinden: kein Körper verschwindet, aber das Ergebnis erscheint auch.
    let f = ExtrudeForm::new_create(&s, sk, None);
    let mut pv = ExtrudePreview::new();
    pv.request(&s, f.spec(&s).unwrap(), None);
    pv.settle(&s);
    assert_eq!(pv.result_count(), 1);
    assert_eq!(pv.hidden(), &[r][..], "der beteiligte Körper wird ersetzt");
}

#[test]
fn value_label_shows_number_and_unit() {
    let spec = ExtrudeGripSpec {
        origin: DVec3::ZERO,
        dir: DVec3::Z,
        side1: 12.3,
        side2: Some(4.0),
        taper_handle: true,
        taper: 7.5,
        catch: true,
    };
    assert_eq!(value_label(&spec, 0).as_deref(), Some("12,3 mm"));
    assert_eq!(value_label(&spec, 1).as_deref(), Some("4 mm"));
    assert_eq!(value_label(&spec, 2).as_deref(), Some("7,5°"));
    let (mut s, mut f, _) = on_face();
    let p0 = grip_point(&s, RECT, 0).unwrap();
    assert!(s.extrude_grip.as_ref().unwrap().drag_index().is_none());
    press(&mut s, p0);
    assert_eq!(s.extrude_grip.as_ref().unwrap().drag_index(), Some(0));
    f.publish_grip(&mut s);
    assert_eq!(
        s.extrude_grip.as_ref().unwrap().drag_index(),
        Some(0),
        "bleibt"
    );
}

#[test]
fn a_drag_changes_neither_features_nor_undo_state() {
    let (mut s, mut f, _) = on_face();
    let features = s.document.features().len();
    let count = s.document.model_edit_count();
    let edits = s.document.edit_count();
    drag(&mut s, 0, 15.0);
    f.take_grip(&mut s);
    drag(&mut s, 2, 5.0);
    f.take_grip(&mut s);
    assert_eq!(s.document.features().len(), features);
    assert_eq!(s.document.model_edit_count(), count);
    assert_eq!(s.document.edit_count(), edits);
}

#[test]
fn tool_color_follows_the_result_not_the_new_request() {
    let mut s = AppState::new();
    let q = quader(&mut s, DVec3::ZERO);
    let face = top_face(&s, q);
    let sk = rect_sketch(
        &mut s,
        SketchPlane::OnFace(face),
        DVec2::new(2.0, 2.0),
        DVec2::new(8.0, 8.0),
    );
    let mut f = ExtrudeForm::new_create(&s, sk, None);
    let mut pv = ExtrudePreview::new();
    pv.request(&s, f.spec(&s).unwrap(), None);
    pv.settle(&s);
    let eye = DVec3::new(50.0, 50.0, 50.0);
    let red = planora_app::extrude_preview::color_of(BodyOp::Cut, true);
    f.set_text(FieldKey::Hoehe, "-3");
    f.publish_grip(&mut s);
    pv.request(&s, f.spec(&s).unwrap(), None);
    pv.tick(&s, false);
    // Der neue Auftrag läuft noch: die alten Netze behalten ihre alte Farbe.
    let o = pv.overlay(true, eye);
    assert!(!o.triangles.is_empty());
    assert!(o.triangles.iter().all(|v| v.color[..3] != red[..3]));
    pv.settle(&s);
    let o = pv.overlay(true, eye);
    assert!(o.triangles.iter().any(|v| v.color[..3] == red[..3]));
}

#[test]
fn replaced_body_is_not_drawn_but_its_selected_face_is() {
    let mut s = AppState::new();
    let q = quader(&mut s, DVec3::ZERO);
    let face = top_face(&s, q);
    let sk = rect_sketch(
        &mut s,
        SketchPlane::OnFace(face),
        DVec2::new(2.0, 2.0),
        DVec2::new(8.0, 8.0),
    );
    let mut f = ExtrudeForm::new_create(&s, sk, None);
    f.set_text(FieldKey::Hoehe, "-3");
    f.publish_grip(&mut s);
    let mut pv = ExtrudePreview::new();
    pv.request(&s, f.spec(&s).unwrap(), None);
    pv.settle(&s);
    assert!(pv.error().is_none());
    let (top, side) = {
        let solid = &s.bodies[0].solid;
        let ids: Vec<_> = solid
            .faces
            .iter()
            .map(|(id, _)| (id, planora_sketch::plane_of_face(solid, id).unwrap().z))
            .collect();
        (
            ids.iter().find(|(_, z)| z.dot(DVec3::Z) > 0.999).unwrap().0,
            ids.iter().find(|(_, z)| z.dot(DVec3::X) > 0.999).unwrap().0,
        )
    };
    let full = s.bodies[0].mesh.indices.len();
    s.extrude_preview = Some(pv);
    // Nichts gewählt: der ersetzte Körper ist nicht in der Szene.
    s.rebuild_scene();
    assert!(s.scene.bodies.is_empty(), "Original nicht gezeichnet");
    // Gewählte Profilfläche: nur sie bleibt als Hervorhebung.
    s.selection
        .set_single(Some(planora_render::Pick::Face(planora_render::FaceRef {
            body: 0,
            face: top,
        })));
    s.rebuild_scene();
    assert_eq!(s.scene.bodies.len(), 1);
    let one = s.scene.bodies[0].index_count as usize;
    assert!(one > 0 && one < full, "{one} von {full}");
    // Hover über einer anderen Fläche ändert nur die Hervorhebung, nie den Körper.
    s.hover = Some(planora_render::Pick::Face(planora_render::FaceRef {
        body: 0,
        face: side,
    }));
    s.rebuild_scene();
    assert_eq!(s.scene.bodies.len(), 1);
    assert!(
        (s.scene.bodies[0].index_count as usize) < full,
        "nicht der ganze Körper"
    );
    s.hover = None;
    s.selection.set_single(None);
    s.rebuild_scene();
    assert!(s.scene.bodies.is_empty());
    // Ohne Vorschau ist er wieder ganz da.
    ExtrudeForm::finish(&mut s);
    s.rebuild_scene();
    assert_eq!(s.scene.bodies[0].index_count as usize, full);
}

// ---- Abschluss-Fixwelle I1: negativer Abstand bei „Neuer Körper, Eine Seite, Abstand“ -------

fn free_rect() -> (AppState, FeatureId) {
    let mut s = AppState::new();
    let sk = rect_sketch(
        &mut s,
        SketchPlane::Standard(StandardPlane::XY),
        DVec2::ZERO,
        DVec2::new(4.0, 3.0),
    );
    look_at(&mut s, glam::Vec3::new(2.0, 1.5, 0.0));
    (s, sk)
}

/// Der neue Körper der Extrusion reicht von z = −5 bis 0.
fn assert_reversed_body(s: &AppState) {
    let f = s.document.features().last().unwrap();
    assert!(matches!(f.kind, FeatureKind::Extrude { height, .. } if height == -5.0));
    let solid = s
        .document
        .body(planora_feature::BodyRef {
            feature: f.id,
            index: 0,
        })
        .unwrap();
    let (lo, hi) = solid
        .vertices
        .iter()
        .map(|(_, v)| v.point.z)
        .fold((f64::MAX, f64::MIN), |(lo, hi), z| (lo.min(z), hi.max(z)));
    assert!((lo + 5.0).abs() < 1e-9 && hi.abs() < 1e-9, "[{lo}, {hi}]");
}

#[test]
fn negative_distance_typed_in_window_creates_reversed_body() {
    let (mut s, sk) = free_rect();
    let mut f = ExtrudeForm::new_create(&s, sk, None);
    assert!(f.set_text(FieldKey::Hoehe, "-5"));
    let spec = f.spec(&s).unwrap();
    assert_eq!((spec.height, spec.options.op), (-5.0, BodyOp::NewBody));
    assert!(f.run(&mut s), "{:?} {:?}", f.error(), s.message);
    assert_reversed_body(&s);
}

#[test]
fn negative_distance_by_grip_creates_reversed_body() {
    let (mut s, sk) = free_rect();
    let mut f = ExtrudeForm::new_create(&s, sk, None);
    f.publish_grip(&mut s);
    assert_eq!(drag(&mut s, 0, -5.0), Some(GripMove::Side1(-5.0)));
    assert!(f.take_grip(&mut s));
    assert_eq!(f.spec(&s).unwrap().height, -5.0);
    assert!(f.run(&mut s), "{:?} {:?}", f.error(), s.message);
    assert_reversed_body(&s);
}

/// Handtest F5: der Konusgriff zählt vom aktuellen Wert weiter (auch negativ) und bleibt im
/// gültigen Bereich; ein Wert außerhalb (−89°, 89°) im Feld ist ein benannter Fehler.
#[test]
fn taper_handle_continues_from_value_and_stays_in_range() {
    let (mut s, mut f, _) = on_face();
    assert_eq!(drag(&mut s, 2, 40.0), Some(GripMove::Taper(40.0)));
    assert!(f.take_grip(&mut s));
    f.publish_grip(&mut s);
    assert_eq!(drag(&mut s, 2, 60.0), Some(GripMove::Taper(60.0)));
    assert!(f.take_grip(&mut s));
    f.publish_grip(&mut s);
    assert_eq!(drag(&mut s, 2, -20.0), Some(GripMove::Taper(-20.0)));
    assert!(f.take_grip(&mut s));
    f.publish_grip(&mut s);
    if let Some(GripMove::Taper(v)) = drag(&mut s, 2, 88.9) {
        assert!(v.abs() <= 88.5, "{v}");
    }
    for bad in ["95", "-89", "89"] {
        assert!(f.set_text(FieldKey::Verjuengung, bad));
        let e = f.spec(&s).unwrap_err().text();
        assert!(
            e.contains(&planora_i18n::tr!("extrude-taper-range")),
            "{bad}: {e}"
        );
    }
    assert!(f.set_text(FieldKey::Verjuengung, "88"));
    assert_eq!(f.spec(&s).unwrap().taper, 88.0);
}

/// Abschlussprüfung Minor 4: Von einem Körper, den die Vorschau ersetzt, bleibt die Vorschau einer
/// Ziehauswahl als Hervorhebung stehen (wie Auswahl und Hover).
#[test]
fn drag_preview_on_a_replaced_body_stays_visible() {
    let mut s = AppState::new();
    let q = quader(&mut s, DVec3::ZERO);
    let face = top_face(&s, q);
    let sk = rect_sketch(
        &mut s,
        SketchPlane::OnFace(face),
        DVec2::new(2.0, 2.0),
        DVec2::new(8.0, 8.0),
    );
    look_at(&mut s, glam::Vec3::new(5.0, 5.0, 10.0));
    let mut f = ExtrudeForm::new_create(&s, sk, None);
    f.set_text(FieldKey::Hoehe, "-3");
    f.publish_grip(&mut s);
    let mut pv = ExtrudePreview::new();
    pv.request(&s, f.spec(&s).unwrap(), None);
    pv.settle(&s);
    assert_eq!(pv.hidden().len(), 1, "Körper 0 ersetzt");
    s.extrude_preview = Some(pv);
    s.set_selection(None);
    s.rebuild_scene();
    let drawn = |s: &AppState| {
        s.scene
            .bodies
            .iter()
            .any(|r| r.body == 0 && r.index_count > 0)
    };
    assert!(!drawn(&s), "ohne Hervorhebung nicht gezeichnet");
    s.drag_select = Some(planora_app::select_drag::DragSelect {
        tool: planora_app::select_filter::SelectTool::Window,
        points: Vec::new(),
        mode: planora_app::selection::SelectMode::Replace,
        picks: vec![planora_render::Pick::Body(0)],
        preview_off: false,
        cancelled: false,
        target: None,
        profiles: Vec::new(),
        pane: 0,
    });
    s.rebuild_scene();
    assert!(drawn(&s), "die Vorschau bleibt stehen");
}
