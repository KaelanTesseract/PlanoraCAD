//! Feld „Verjüngungswinkel“ beim Extrudieren (Plug-in-Schnittstelle 1.1, Task 6): Erzeugen-Fenster,
//! Bearbeiten-Fenster, Formeln, Rückgängig und Fehler bei zu großem Winkel.

mod common;

use planora_app::create_dialog::CreateDialog;
use planora_app::feature_dialog::FeatureDialog;
use planora_app::state::*;
use planora_app::workspace::*;
use planora_feature::{
    FeatureId, FeatureKind, FeatureStatus, FieldKey, ParamEdit, ParamUnit, SketchPlane,
    StandardPlane,
};
use planora_math::DVec2;
use planora_project::config::Config;
use planora_project::library::Library;
use std::collections::BTreeMap;

fn ws() -> Workspace {
    let root = common::temp_root("planora-extrude-taper");
    Workspace::new(Some(Library::open(&root).unwrap()), Config::default())
}

/// Quadrat 10 × 10 in einer XY-Skizze.
fn square(s: &mut AppState) -> FeatureId {
    let sk = s
        .add_sketch(SketchPlane::Standard(StandardPlane::XY))
        .unwrap();
    s.open_sketch(sk).unwrap();
    s.session_sketch_mut()
        .unwrap()
        .1
        .add_rectangle(DVec2::new(0.0, 0.0), DVec2::new(10.0, 10.0))
        .unwrap();
    s.close_sketch();
    sk
}

fn param(s: &mut AppState, name: &str, formula: &str, unit: ParamUnit) {
    let id = s.add_parameter().unwrap();
    s.edit_parameter(
        id,
        ParamEdit {
            name: name.into(),
            formula: formula.into(),
            unit,
            comment: String::new(),
        },
    )
    .unwrap();
}

fn taper_of(s: &AppState, id: FeatureId) -> f64 {
    match &s.document.feature(id).unwrap().kind {
        FeatureKind::Extrude { taper, .. } => *taper,
        k => panic!("{k:?}"),
    }
}

fn texts(pairs: &[(FieldKey, &str)]) -> BTreeMap<FieldKey, String> {
    pairs.iter().map(|(k, t)| (*k, t.to_string())).collect()
}

#[test]
fn the_create_window_has_the_taper_field_under_the_height() {
    let mut s = AppState::new();
    let sk = square(&mut s);
    let fields = CreateDialog::extrude_sketch(&s, sk).fields();
    let keys: Vec<FieldKey> = fields.iter().map(|f| f.0).collect();
    assert_eq!(keys, [FieldKey::Hoehe, FieldKey::Verjuengung]);
    assert_eq!(fields[1].1, "Verjüngungswinkel");
    assert_eq!(fields[1].2, 0.0);
}

#[test]
fn the_create_window_takes_a_number_and_a_formula_in_degrees() {
    let mut s = AppState::new();
    let sk = square(&mut s);
    assert!(CreateDialog::extrude_sketch(&s, sk).create_with(
        &mut s,
        &texts(&[(FieldKey::Hoehe, "4"), (FieldKey::Verjuengung, "10")])
    ));
    let e = s.document.features().last().unwrap().id;
    assert_eq!(taper_of(&s, e), 10.0);
    assert_eq!(s.document.feature(e).unwrap().status, FeatureStatus::Ok);

    // Ein Winkel-Parameter als Formel; ein Längen-Parameter ist falsch.
    param(&mut s, "w", "30", ParamUnit::Angle);
    param(&mut s, "l", "5", ParamUnit::Length);
    let sk2 = square(&mut s);
    assert!(CreateDialog::extrude_sketch(&s, sk2).create_with(
        &mut s,
        &texts(&[(FieldKey::Hoehe, "4"), (FieldKey::Verjuengung, "w/2")])
    ));
    let e2 = s.document.features().last().unwrap().id;
    assert_eq!(taper_of(&s, e2), 15.0);
    let bad = CreateDialog::extrude_sketch(&s, sk2);
    let n = s.document.features().len();
    assert!(!bad.create_with(&mut s, &texts(&[(FieldKey::Verjuengung, "l")])));
    assert_eq!(s.document.features().len(), n);
    assert!(s.message.is_some());
}

#[test]
fn a_too_large_angle_in_the_create_window_is_a_message_and_creates_nothing() {
    let mut s = AppState::new();
    let sk = square(&mut s);
    let n = s.document.features().len();
    let ok = CreateDialog::extrude_sketch(&s, sk).create_with(
        &mut s,
        &texts(&[(FieldKey::Hoehe, "20"), (FieldKey::Verjuengung, "-45")]),
    );
    assert!(!ok);
    assert_eq!(s.document.features().len(), n);
    assert!(s.message.is_some());
}

#[test]
fn the_edit_window_changes_the_angle_in_one_undo_step() {
    let mut w = ws();
    let sk = square(&mut w.active_tab_mut().state);
    w.observe_history(false);
    let s = &mut w.active_tab_mut().state;
    let e = s.extrude_sketch(sk, 0, 4.0).unwrap();
    w.observe_history(false);
    let steps = w.active_tab_mut().history().undo_len();

    let s = &mut w.active_tab_mut().state;
    let mut d = FeatureDialog::new(s, e).unwrap();
    assert_eq!(d.labels(), ["Höhe", "Verjüngungswinkel"]);
    assert_eq!(d.text("Verjüngungswinkel"), Some("0"));
    assert!(d.set_text("Verjüngungswinkel", "12,5"));
    d.apply(s).unwrap();
    assert_eq!(taper_of(s, e), 12.5);
    w.observe_history(false);
    assert_eq!(w.active_tab_mut().history().undo_len(), steps + 1);

    w.active_tab_mut().undo().unwrap();
    assert_eq!(taper_of(&w.active_tab_mut().state, e), 0.0);
    assert_eq!(w.active_tab_mut().history().undo_len(), steps);
}

#[test]
fn a_too_large_angle_in_the_edit_window_is_an_error_at_the_feature() {
    let mut s = AppState::new();
    let sk = square(&mut s);
    let e = s.extrude_sketch(sk, 0, 20.0).unwrap();
    let mut d = FeatureDialog::new(&s, e).unwrap();
    assert!(d.set_text("Verjüngungswinkel", "-45"));
    // Übernommen, aber das Feature meldet den Fehler (wie bei anderen unmöglichen Maßen).
    d.apply(&mut s).unwrap();
    match &s.document.feature(e).unwrap().status {
        FeatureStatus::Error(m) => assert!(!m.is_empty()),
        st => panic!("{st:?}"),
    }
    assert!(s.message.is_some());
}

#[test]
fn the_edit_window_keeps_an_angle_formula() {
    let mut s = AppState::new();
    param(&mut s, "w", "30", ParamUnit::Angle);
    let sk = square(&mut s);
    let e = s.extrude_sketch(sk, 0, 4.0).unwrap();
    let mut d = FeatureDialog::new(&s, e).unwrap();
    d.set_text("Verjüngungswinkel", "w/3");
    d.apply(&mut s).unwrap();
    assert_eq!(taper_of(&s, e), 10.0);
    assert_eq!(
        FeatureDialog::new(&s, e).unwrap().text("Verjüngungswinkel"),
        Some("w/3")
    );
}
