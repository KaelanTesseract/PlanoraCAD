//! Fenster „Anordnung“ mit Typ Pfad (TP 12 Etappe 2): Pfad wählen und abwählen, Laufrichtung,
//! Werte, Griffe, Bearbeiten und Abbrechen.

mod common;

use common::window_rig::*;
use egui::{Key, Pos2, Rect};
use planora_app::create_dialog::CreateDialog;
use planora_app::extrude_grip::Pointer;
use planora_app::keymap::Action;
use planora_app::pattern_dialog::{PatternForm, PatternType};
use planora_app::pattern_grip::{PatternGripMove, count_point, grip_input, value_point};
use planora_app::plane_dialog::PlaneClick;
use planora_feature::pattern::layout::{Spread, Way};
use planora_feature::pattern::step::{PathRow, PatternLayout};
use planora_feature::{
    FeatureId, FeatureKind, FeatureStatus, FieldKey, SketchFeature, SketchPlane, StandardPlane,
};
use planora_math::{DVec3, Frame, Tolerance};
use planora_render::{OrbitCamera, Pick};
use planora_sketch::model::{CurveId, Sketch};

const TITLE: &str = "Anordnung";

struct Track {
    sketch: FeatureId,
    line: CurveId,
    arc: CurveId,
    apart: CurveId,
}

/// Linie 40 mm in X, tangential daran ein Viertelbogen r = 20, und eine Linie weit weg.
fn track(rig: &mut Rig) -> Track {
    let mut sk = Sketch::new(Frame::WORLD, "Skizze 1", Tolerance::default());
    let at = |sk: &mut Sketch, x, y| sk.add_point(x, y).unwrap();
    let [a, b, c, e] =
        [(0.0, 0.0), (40.0, 0.0), (40.0, 20.0), (60.0, 20.0)].map(|(x, y)| at(&mut sk, x, y));
    let line = sk.add_line(a, b).unwrap();
    let arc = sk.add_arc(c, b, e).unwrap();
    // Das ferne Ende hat den Startpunkt der Linie.
    let (p, q) = (at(&mut sk, 300.0, 0.0), at(&mut sk, 100.0, 0.0));
    let apart = sk.add_line(p, q).unwrap();
    let kind = FeatureKind::Sketch(SketchFeature {
        sketch: sk,
        plane: SketchPlane::Standard(StandardPlane::XY),
        copies: vec![],
        formulas: Default::default(),
        text_formulas: Default::default(),
    });
    Track {
        sketch: rig.st().add_feature(None, kind).unwrap(),
        line,
        arc,
        apart,
    }
}

fn form(rig: &mut Rig) -> &mut PatternForm {
    let tab = rig.tab();
    if let Some(CreateDialog::Pattern(f)) = tab.dialog.as_mut() {
        return f;
    }
    let d = tab.feature_dialog.as_mut().expect("Fenster offen");
    d.pattern_form_mut().expect("Anordnung")
}

fn click(rig: &mut Rig, sketch: FeatureId, curve: CurveId) {
    let pick = Pick::SketchCurve { sketch, curve };
    rig.st().plane_pick.as_mut().expect("wählt").clicked = Some(PlaneClick::View(pick));
    rig.settle();
}

/// Offenes Fenster mit Quader 40×30×20 (Mitte 20|15|10) und dem Pfad aus Linie und Bogen.
fn open() -> (Rig, Track) {
    let (mut rig, _) = box_rig();
    let t = track(&mut rig);
    rig.st().selection.add(Pick::Body(0));
    run_action(&mut rig, Action::PatternPath);
    assert_eq!(form(&mut rig).kind(), PatternType::Path);
    click(&mut rig, t.sketch, t.line);
    (rig, t)
}

fn finish(rig: &mut Rig) -> (FeatureId, PathRow) {
    wait_ready(rig);
    rig.press(Key::Enter);
    let f = rig.st().document.features().last().unwrap().clone();
    assert_eq!(f.status, FeatureStatus::Ok);
    match f.kind {
        FeatureKind::Pattern(p) => match p.layout {
            PatternLayout::Path(row) => (f.id, row),
            other => panic!("{other:?}"),
        },
        other => panic!("{other:?}"),
    }
}

fn centers(rig: &mut Rig) -> Vec<DVec3> {
    let s = rig.st();
    let mid = |i| {
        let (lo, hi) = bounds(s, i);
        (lo + hi) * 0.5
    };
    (0..s.bodies.len()).map(mid).collect()
}

fn same(got: &[DVec3], want: &[DVec3]) {
    let near = |a: &DVec3| want.iter().any(|b| (*a - *b).length() < 1e-6);
    assert!(got.len() == want.len() && got.iter().all(near), "{got:?}");
}

#[test]
fn a_click_takes_the_tangent_chain_and_ok_places_the_copies() {
    let (mut rig, t) = open();
    let (edges, flip) = form(&mut rig).path();
    assert_eq!((edges.len(), flip), (2, false), "mit dem Bogen");
    let f = form(&mut rig);
    f.set_text(FieldKey::Anzahl1, "3");
    f.set_text(FieldKey::Abstand1, "20");
    f.along = false;
    wait_ready(&mut rig);
    let preview = rig.st().extrude_preview.as_ref().unwrap();
    assert_eq!((preview.error(), preview.result_count()), (None, 2));
    let steps = rig.tab().history().undo_len();
    let (id, row) = finish(&mut rig);
    assert_eq!(rig.tab().history().undo_len(), steps + 1);
    assert_eq!((row.count, row.value, row.start), (3.0, 20.0, 0.0));
    let at = |x| DVec3::new(x, 15.0, 10.0);
    same(&centers(&mut rig), &[at(20.0), at(40.0), at(60.0)]);
    let name = rig.st().document.feature(id).unwrap().name.clone();
    assert_eq!(name, "Anordnung auf Pfad 1");
    assert!(rig.st().document.sketch_of(t.sketch).is_some());
}

#[test]
fn clicks_remove_and_replace_curves() {
    let (mut rig, t) = open();
    click(&mut rig, t.sketch, t.arc);
    assert_eq!(form(&mut rig).path().0.len(), 1);
    // Eine Linie ohne Zusammenhang ist der neue Pfad.
    click(&mut rig, t.sketch, t.apart);
    assert_eq!(form(&mut rig).path().0.len(), 1);
    click(&mut rig, t.sketch, t.apart);
    assert!(form(&mut rig).path().0.is_empty());
    rig.press(Key::Enter);
    let seen = rig.settle();
    assert!(has(&seen, "Es ist kein Pfad gewählt."), "{}", all(&seen));
}

#[test]
fn the_path_starts_next_to_the_objects_until_it_is_reversed() {
    let (mut rig, t) = open();
    click(&mut rig, t.sketch, t.apart);
    assert!(form(&mut rig).path().1, "beginnt am nahen Ende");
    rig.click_text(TITLE, "Umkehren");
    assert!(!form(&mut rig).path().1);
    rig.settle();
    assert!(!form(&mut rig).path().1, "bleibt umgekehrt");
}

#[test]
fn an_axis_is_no_path() {
    let (mut rig, t) = open();
    let before = form(&mut rig).path().0.to_vec();
    rig.st().plane_pick.as_mut().unwrap().clicked =
        Some(PlaneClick::View(Pick::Axis(FeatureId(t.sketch.0))));
    rig.settle();
    assert_eq!(form(&mut rig).path().0, before);
}

#[test]
fn the_window_shows_the_fields_of_the_path() {
    let (mut rig, _) = open();
    let seen = rig.settle();
    for text in [
        "Pfad",
        "Verteilung",
        "Anzahl",
        "Abstand",
        "Startpunkt",
        "Ausrichtung",
    ] {
        assert!(has(&seen, text), "{text}: {}", all(&seen));
    }
    // Der Startpunkt ist ein Anteil des Pfads und hat keine Einheit; mm steht nur am Abstand.
    assert_eq!(all(&seen).matches("| mm").count(), 1, "{}", all(&seen));
    // Ein leerer oder zu großer Startpunkt hält das Übernehmen auf.
    form(&mut rig).set_text(FieldKey::Anteil, "1.5");
    rig.press(Key::Enter);
    let seen = rig.settle();
    let why = "Der Startpunkt muss zwischen 0 und 1 liegen.";
    assert!(
        rig.tab().dialog.is_some() && all(&seen).contains(why),
        "{}",
        all(&seen)
    );
}

#[test]
fn editing_keeps_direction_and_formulas() {
    let (mut rig, _) = open();
    let f = form(&mut rig);
    f.set_text(FieldKey::Anzahl1, "1+2");
    f.path_spread = Spread::Extent;
    f.path_way = Way::Symmetric;
    f.reverse_path();
    let (id, made) = finish(&mut rig);
    assert!(made.flip && made.way == Way::Symmetric && made.spread == Spread::Extent);
    planora_app::browser::open_editor(rig.st(), id);
    rig.settle();
    assert_eq!(rig.st().bodies.len(), 1, "der Stand vor dem Schritt");
    let f = form(&mut rig);
    assert_eq!((f.path().0.len(), f.path().1), (2, true));
    f.set_text(FieldKey::Anteil, "0.5");
    wait_ready(&mut rig);
    rig.press(Key::Enter);
    let f = rig.st().document.feature(id).unwrap();
    assert_eq!(f.formulas()[&FieldKey::Anzahl1], "1+2");
    let FeatureKind::Pattern(p) = &f.kind else {
        panic!()
    };
    let start = 0.5;
    assert_eq!(p.layout, PatternLayout::Path(PathRow { start, ..made }));
}

#[test]
fn grips_change_distance_and_count() {
    let full = Rect::from_min_size(Pos2::ZERO, SIZE);
    let held = |p: Pos2, pressed| Pointer {
        down: true,
        pressed,
        pos: Some(p),
        ..Pointer::default()
    };
    let (mut rig, _) = open();
    let s = rig.st();
    let target = glam::Vec3::new(40.0, 15.0, 10.0);
    *s.camera_mut() = OrbitCamera::from_yaw_pitch(target, 300.0, 0.6, 0.5);
    s.camera_mut().set_viewport(SIZE.x, SIZE.y);
    form(&mut rig).set_text(FieldKey::Abstand1, "10");
    rig.settle();
    let s = rig.st();
    let from = value_point(s, full, 0).expect("Pfeil");
    let count = count_point(s, full, 0).expect("Schild");
    grip_input(s, full, Some(from), held(from, true));
    let got = grip_input(s, full, Some(count), held(count, false));
    let Some(PatternGripMove::Value(0, v)) = got else {
        panic!("{got:?}")
    };
    assert!(v > 10.0, "{v}");
    grip_input(s, full, Some(count), Pointer::default());
    rig.settle();
    let s = rig.st();
    let from = count_point(s, full, 0).expect("Schild");
    grip_input(s, full, Some(from), held(from, true));
    let to = from + egui::vec2(48.0, 0.0);
    let got = grip_input(s, full, Some(to), held(to, false));
    assert_eq!(got, Some(PatternGripMove::Count(0, 5)));
}

#[test]
fn cancel_leaves_nothing() {
    let (mut rig, _) = box_rig();
    let t = track(&mut rig);
    rig.settle();
    let before = rig.st().document.snapshot();
    let steps = rig.tab().history().undo_len();
    rig.st().selection.add(Pick::Body(0));
    run_action(&mut rig, Action::PatternPath);
    click(&mut rig, t.sketch, t.line);
    wait_ready(&mut rig);
    rig.press(Key::Escape);
    assert_clean(&mut rig, &before, steps);
    assert!(rig.st().pattern_grip.is_none());
}
