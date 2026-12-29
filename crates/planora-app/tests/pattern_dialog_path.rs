//! Fenster „Anordnung“ mit Typ Pfad (TP 12 Etappe 2): Pfad wählen und abwählen, Laufrichtung,
//! Werte, Griffe, Bearbeiten und Abbrechen.

mod common;

use common::window_rig::*;
use egui::{Key, Pos2, Rect};
use planora_app::create_dialog::CreateDialog;
use planora_app::extrude_grip::Pointer;
use planora_app::face_edit_step::FaceWindow;
use planora_app::keymap::Action;
use planora_app::pattern_dialog::{PatternForm, PatternType};
use planora_app::pattern_grip::{PatternGripMove, count_point, grip_input, value_point};
use planora_app::plane_dialog::PlaneClick;
use planora_app::state::AppState;
use planora_feature::pattern::layout::{Spread, Way};
use planora_feature::pattern::step::{PathRow, PatternLayout};
use planora_feature::{
    FeatureId, FeatureKind, FeatureStatus, FieldKey, SketchFeature, SketchPlane, StandardPlane,
};
use planora_math::{DVec3, Frame, Tolerance};
use planora_render::{EdgeRef, OrbitCamera, Pick};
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

/// Offenes Fenster mit Quader 40×30×20 (Mitte 20|15|10) und dem Pfad aus Linie und Bogen, der
/// an seinem Anfang beginnt.
fn open() -> (Rig, Track) {
    let (mut rig, t) = open_preset();
    form(&mut rig).set_text(FieldKey::Anteil, "0");
    rig.settle();
    (rig, t)
}

/// Wie [`open`], „Startpunkt“ steht aber noch auf der Vorbelegung.
fn open_preset() -> (Rig, Track) {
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
    // Vorbelegung wie im Fenster von Fusion: 3 Stück, „Ausdehnung“ 0, „Identisch“.
    assert_eq!((f.path_spread(), f.path_way), (Spread::Extent, Way::One));
    assert!(!f.along && !f.suppress);
    let g = rig.st().pattern_grip.as_ref().expect("Pfeil ohne Abstand");
    assert!(g.spec.values[0].is_some() && g.spec.counts[0].is_none());
    let f = form(&mut rig);
    f.set_text(FieldKey::Abstand1, "40");
    wait_ready(&mut rig);
    let preview = rig.st().extrude_preview.as_ref().unwrap();
    assert_eq!((preview.error(), preview.result_count()), (None, 2));
    let steps = rig.tab().history().undo_len();
    let (id, row) = finish(&mut rig);
    assert_eq!(rig.tab().history().undo_len(), steps + 1);
    assert_eq!((row.count, row.value, row.start), (3.0, 40.0, 0.0));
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

/// M-D1: „Startpunkt“ ist eine Zahl von 0 bis 1 und beginnt an der Stelle, die den Objekten am
/// nächsten liegt, gleich welches Stück man anklickt. Was man einträgt, bleibt.
#[test]
fn the_start_point_begins_next_to_the_objects() {
    // Die Mitte des Quaders liegt über x = 20 der 40 mm langen Linie; dahinter kommt der Bogen.
    let want = 20.0 / (40.0 + 10.0 * std::f64::consts::PI);
    let (mut rig, t) = open_preset();
    let start = |rig: &mut Rig| -> f64 {
        let text = form(rig).start_text();
        text.replace(',', ".").parse().unwrap()
    };
    assert!((start(&mut rig) - want).abs() < 1e-3);
    // Dasselbe über den Bogen gewählt.
    click(&mut rig, t.sketch, t.arc);
    click(&mut rig, t.sketch, t.line);
    assert!(form(&mut rig).path().0.is_empty());
    click(&mut rig, t.sketch, t.arc);
    assert!((start(&mut rig) - want).abs() < 1e-3);
    // Andersherum bleibt die Stelle, gezählt wird vom anderen Ende.
    rig.click_text(TITLE, "Umkehren");
    rig.settle();
    assert!((start(&mut rig) - (1.0 - want)).abs() < 1e-3);
    form(&mut rig).set_text(FieldKey::Anteil, "0.1");
    rig.settle();
    rig.click_text(TITLE, "Umkehren");
    rig.settle();
    assert!((start(&mut rig) - 0.1).abs() < 1e-9);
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
    // Der Abstand steht anfangs auf 0: Das ist ein Hinweis und noch kein Fehler.
    assert!(has(&seen, "Gib einen Abstand ein."), "{}", all(&seen));
    assert!(!all(&seen).contains("Ungültige Eingabe"), "{}", all(&seen));
    // Der Startpunkt ist ein Anteil des Pfads und hat keine Einheit; mm steht nur am Abstand.
    assert_eq!(all(&seen).matches("| mm").count(), 1, "{}", all(&seen));
    // Ein leerer oder zu großer Startpunkt hält das Übernehmen auf.
    form(&mut rig).set_text(FieldKey::Abstand1, "20");
    wait_ready(&mut rig);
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
    f.set_text(FieldKey::Abstand1, "60");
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
    f.set_text(FieldKey::Abstand1, "60");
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
    form(&mut rig).set_text(FieldKey::Abstand1, "20");
    wait_ready(&mut rig);
    rig.press(Key::Escape);
    assert_clean(&mut rig, &before, steps);
    assert!(rig.st().pattern_grip.is_none());
}

/// Zahl in einem Feld, wie sie der Schritt bekäme.
fn made(rig: &mut Rig) -> PathRow {
    let f = form(rig).clone();
    let step = f.step(rig.st()).expect("Schritt");
    let FeatureKind::Pattern(p) = step.kind else {
        panic!()
    };
    let PatternLayout::Path(row) = p.layout else {
        panic!()
    };
    row
}

#[test]
fn a_click_takes_the_whole_sketch_path_but_only_smooth_body_edges() {
    let (mut rig, t) = open();
    let mut s = Sketch::new(Frame::WORLD, "Skizze 2", Tolerance::default());
    let p = [(0.0, -50.0), (40.0, -50.0), (40.0, -90.0), (80.0, -90.0)];
    let p = p.map(|(x, y)| s.add_point(x, y).unwrap());
    let lines = [0, 1, 2].map(|i| s.add_line(p[i], p[i + 1]).unwrap());
    let kind = FeatureKind::Sketch(SketchFeature {
        sketch: s,
        plane: SketchPlane::Standard(StandardPlane::XY),
        copies: vec![],
        formulas: Default::default(),
        text_formulas: Default::default(),
    });
    let id = rig.st().add_feature(None, kind).unwrap();
    rig.settle();
    click(&mut rig, id, lines[1]);
    assert_eq!(form(&mut rig).path().0.len(), 3, "über beide Ecken");
    click(&mut rig, id, lines[2]);
    assert_eq!(
        form(&mut rig).path().0.len(),
        2,
        "ein Klick nimmt eine heraus"
    );
    click(&mut rig, t.sketch, t.apart);
    assert_eq!(form(&mut rig).path().0.len(), 1);
    let edge = rig.st().bodies[0].solid.edges.iter().next().unwrap().0;
    let edge = PlaneClick::View(Pick::Edge(EdgeRef { body: 0, edge }));
    rig.st().plane_pick.as_mut().unwrap().clicked = Some(edge);
    rig.settle();
    assert_eq!(form(&mut rig).path().0.len(), 1, "Würfelkante bis zur Ecke");
}

#[test]
fn switching_the_spread_keeps_the_copies_in_place() {
    let (mut rig, t) = open();
    click(&mut rig, t.sketch, t.apart);
    form(&mut rig).set_text(FieldKey::Abstand1, "80");
    let change = |rig: &mut Rig, spread| {
        let mut f = form(rig).clone();
        f.set_path_spread(rig.st(), spread);
        *form(rig) = f;
        rig.settle();
        made(rig).value
    };
    // In Fusion gemessen: 80 ↔ 40 bei 3 Stück.
    assert_eq!(change(&mut rig, Spread::Spacing), 40.0);
    assert_eq!(change(&mut rig, Spread::Extent), 80.0);
    // Pfad 200 mm, Startpunkt bei 50.
    form(&mut rig).set_text(FieldKey::Anteil, "0.25");
    assert_eq!(change(&mut rig, Spread::Spacing), 65.0);
    form(&mut rig).path_way = Way::Symmetric;
    assert_eq!(change(&mut rig, Spread::Extent), 65.0);
}

#[test]
fn dragging_behind_the_start_point_turns_the_row_round() {
    let full = Rect::from_min_size(Pos2::ZERO, SIZE);
    let held = |p: Pos2, pressed| Pointer {
        down: true,
        pressed,
        pos: Some(p),
        ..Pointer::default()
    };
    let (mut rig, t) = open();
    click(&mut rig, t.sketch, t.apart);
    let s = rig.st();
    let target = glam::Vec3::new(80.0, 15.0, 10.0);
    *s.camera_mut() = OrbitCamera::from_yaw_pitch(target, 900.0, 0.3, 1.2);
    s.camera_mut().set_viewport(SIZE.x, SIZE.y);
    form(&mut rig).set_text(FieldKey::Anteil, "0.25");
    let arrow = |rig: &mut Rig, text: &str| {
        form(rig).set_text(FieldKey::Abstand1, text);
        rig.settle();
        value_point(rig.st(), full, 0).expect("Pfeil")
    };
    let (far, from) = (arrow(&mut rig, "130"), arrow(&mut rig, "90"));
    let mut f = form(&mut rig).clone();
    let s = rig.st();
    let row = |f: &PatternForm, s: &AppState| {
        let FeatureKind::Pattern(p) = f.step(s).expect("Schritt").kind else {
            panic!()
        };
        let PatternLayout::Path(row) = p.layout else {
            panic!()
        };
        row
    };
    let before = row(&f, s);
    grip_input(s, full, Some(from), held(from, true));
    let mut drag = |f: &mut PatternForm, mm: f32| {
        let to = from + (far - from) * (mm / 40.0);
        grip_input(s, full, Some(to), held(to, false));
        f.take_input(s);
        f.publish(s);
        row(f, s)
    };
    // Pfad 200 mm, Startpunkt bei 50: 60 zurück ist 20 dahinter, vom anderen Ende bei 170.
    let back = drag(&mut f, -60.0);
    assert_eq!((back.flip, back.start), (!before.flip, 0.75));
    assert!((back.value - 170.0).abs() < 8.0, "{}", back.value);
    // Im selben Zug wieder zurück.
    let again = drag(&mut f, -20.0);
    assert_eq!((again.flip, again.start), (before.flip, 0.25));
    assert!((again.value - 70.0).abs() < 8.0, "{}", again.value);
    // Esc stellt alles wieder her.
    let esc = Pointer {
        esc: true,
        ..held(from, false)
    };
    let s = rig.st();
    grip_input(s, full, Some(from), esc);
    f.take_input(s);
    assert_eq!(row(&f, s), before);
}

/// M-D5: Ein von Hand umgekehrter Pfad bleibt umgekehrt, wenn danach eine Kurve dazukommt oder
/// herausfällt.
#[test]
fn a_manual_reverse_survives_another_pick() {
    let (mut rig, t) = open();
    assert_eq!(form(&mut rig).path().0.len(), 2, "Linie und Bogen");
    let auto = form(&mut rig).path().1;
    rig.click_text(TITLE, "Umkehren");
    assert_eq!(form(&mut rig).path().1, !auto, "von Hand umgekehrt");
    // Die Kette hatte die Linie und den Bogen; der Klick auf den Bogen nimmt ihn heraus.
    click(&mut rig, t.sketch, t.arc);
    rig.settle();
    assert_eq!(form(&mut rig).path().0.len(), 1);
    assert_eq!(
        form(&mut rig).path().1,
        !auto,
        "bleibt, wie der Nutzer es wollte"
    );
}

/// Ein geschlossener Pfad wird als solcher im Schritt vermerkt; öffnet ihn später eine gerundete
/// Ecke, beginnt er am freien Ende der ersten Linie (M-D6).
#[test]
fn a_closed_path_is_remembered_in_the_step() {
    let (mut rig, t) = open();
    form(&mut rig).set_text(FieldKey::Abstand1, "10");
    assert!(!made(&mut rig).closed);
    let mut s = Sketch::new(Frame::WORLD, "Skizze 2", Tolerance::default());
    let p = [(0.0, -50.0), (40.0, -50.0), (40.0, -90.0), (0.0, -90.0)];
    let p = p.map(|(x, y)| s.add_point(x, y).unwrap());
    let lines = [0, 1, 2, 3].map(|i| s.add_line(p[i], p[(i + 1) % 4]).unwrap());
    let kind = FeatureKind::Sketch(SketchFeature {
        sketch: s,
        plane: SketchPlane::Standard(StandardPlane::XY),
        copies: vec![],
        formulas: Default::default(),
        text_formulas: Default::default(),
    });
    let id = rig.st().add_feature(None, kind).unwrap();
    rig.settle();
    click(&mut rig, id, lines[0]);
    assert_eq!(form(&mut rig).path().0.len(), 4);
    assert!(made(&mut rig).closed);
    click(&mut rig, id, lines[2]);
    assert!(!made(&mut rig).closed, "eine Linie herausgenommen");
    click(&mut rig, t.sketch, t.line);
    assert!(!made(&mut rig).closed);
}
