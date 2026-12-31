//! Sperre („Nicht auswählbar“) und Isolierung als eigene Schichten der Sichtbarkeit (TP 8
//! Etappe 3 Task 2): Sie ändern nie die Augen und nie die Stücklistenblätter; Verweise auf
//! gelöschte Objekte fallen weg, mit dem letzten isolierten Körper endet die Isolierung.

use planora_drawing::sheet_info::Stamp;
use planora_drawing::{BodyKey, DrawingKind, Paper, Sheet};
use planora_feature::*;
use planora_math::{DVec3, Frame, Tolerance};
use planora_sketch::Sketch;
use std::collections::BTreeSet;

const A4_QUER: Sheet = Sheet {
    paper: Paper::A4,
    landscape: true,
};

fn stamp() -> Stamp {
    Stamp {
        date: "2026-12-21".into(),
        user: "dennis".into(),
    }
}

fn cube(d: &mut Document, name: &str) -> FeatureId {
    d.add_feature(
        name,
        FeatureKind::Box {
            size: DVec3::splat(10.0),
            origin: DVec3::ZERO,
        },
    )
    .unwrap()
}

fn sketch(d: &mut Document, name: &str) -> FeatureId {
    d.add_feature(
        name,
        FeatureKind::Sketch(SketchFeature {
            sketch: Sketch::new(Frame::WORLD, name, Tolerance::default()),
            plane: SketchPlane::Standard(StandardPlane::XY),
            copies: vec![],
            formulas: Default::default(),
            text_formulas: TextFormulas::new(),
        }),
    )
    .unwrap()
}

fn key(f: FeatureId) -> BodyKey {
    BodyKey {
        feature: f.0,
        index: 0,
    }
}

fn pages(d: &Document) -> Vec<u32> {
    d.parts_sheets()
        .iter()
        .map(|id| match d.drawing(*id).unwrap().kind {
            DrawingKind::PartsList { page } => page,
            DrawingKind::Views => panic!("kein Stücklistenblatt"),
        })
        .collect()
}

fn isolate(d: &mut Document, isolated: &[FeatureId], hidden: &[FeatureId]) {
    let mut v = d.visibility().clone();
    v.isolation = Some(Isolation {
        isolated: isolated.iter().map(|f| key(*f)).collect(),
        hidden_bodies: hidden.iter().map(|f| key(*f)).collect(),
        hidden_features: BTreeSet::new(),
        hidden_groups: BTreeSet::new(),
        hidden_origin: [false; 3],
        hidden_origin_parts: [false; 4],
    });
    d.set_visibility(v);
}

#[test]
fn isolation_does_not_touch_parts_sheets() {
    // Eine Stückliste über zwei Blätter (A4 quer: 26 Zeilen je Blatt) …
    let mut d = Document::new();
    let ids: Vec<FeatureId> = (1..=27)
        .map(|i| cube(&mut d, &format!("Teil {i}")))
        .collect();
    d.add_parts_sheets(A4_QUER, &stamp()).unwrap();
    assert_eq!(pages(&d), [1, 2]);
    // … die nach dem Laden nicht abgeglichen ist (nur noch eine Zeile, aber zwei Blätter): Ein
    // Abgleich würde das Folgeblatt löschen.
    let mut s = d.snapshot();
    s.features.truncate(1);
    s.marker = 1;
    let mut d = Document::from_snapshot(s, 0.05).unwrap();
    assert_eq!(pages(&d), [1, 2]);
    let sheets = d.parts_sheets();
    let drawings = d.drawings().to_vec();
    let edits = d.edit_count();
    let model = d.model_edit_count();

    // Isolieren: eine eigene Schicht, ein Schritt, kein Abgleich, kein Neurechnen.
    isolate(&mut d, &[ids[0]], &[]);
    assert!(d.visibility().isolation.is_some());
    assert_eq!(d.parts_sheets(), sheets);
    assert_eq!(d.drawings(), &drawings[..]);
    assert_eq!(d.edit_count(), edits + 1);
    assert_eq!(d.model_edit_count(), model);

    // Sperren ebenso.
    let mut v = d.visibility().clone();
    v.locked.bodies.insert(key(ids[0]));
    d.set_visibility(v);
    assert_eq!(d.parts_sheets(), sheets);
    assert_eq!(d.drawings(), &drawings[..]);
    assert_eq!(d.edit_count(), edits + 2);

    // Die Augen bleiben, wie sie waren; `body_shown` kennt die Isolierung nicht.
    assert!(d.visibility().bodies.is_empty());
    assert!(!d.visibility().folders.bodies);
    assert!(d.body_shown(BodyRef {
        feature: ids[0],
        index: 0
    }));

    // Erst ein Auge gleicht die Blätter ab (wie bisher).
    let mut v = d.visibility().clone();
    v.bodies.insert(key(ids[0]));
    d.set_visibility(v);
    assert_eq!(pages(&d), [1]);
}

#[test]
fn deleting_last_isolated_body_ends_isolation() {
    let mut d = Document::new();
    let a = cube(&mut d, "A");
    let b = cube(&mut d, "B");
    isolate(&mut d, &[a], &[b]);
    d.delete(a).unwrap();
    assert_eq!(d.visibility().isolation, None);
}

#[test]
fn deleting_one_of_two_keeps_isolation() {
    let mut d = Document::new();
    let a = cube(&mut d, "A");
    let b = cube(&mut d, "B");
    let c = cube(&mut d, "C");
    isolate(&mut d, &[a, b], &[c]);
    d.delete(a).unwrap();
    let iso = d.visibility().isolation.clone().unwrap();
    assert_eq!(iso.isolated, BTreeSet::from([key(b)]));
    assert_eq!(iso.hidden_bodies, BTreeSet::from([key(c)]));
    // Ein ausgeblendeter Körper fällt beim Löschen ebenfalls heraus.
    d.delete(c).unwrap();
    let iso = d.visibility().isolation.clone().unwrap();
    assert!(iso.hidden_bodies.is_empty());
    assert_eq!(iso.isolated, BTreeSet::from([key(b)]));
}

#[test]
fn locked_feature_pruned_on_delete() {
    let mut d = Document::new();
    let a = cube(&mut d, "A");
    let s1 = sketch(&mut d, "Skizze1");
    let s2 = sketch(&mut d, "Skizze2");
    let mut v = d.visibility().clone();
    v.locked.bodies.insert(key(a));
    v.locked.features.extend([s1, s2]);
    // Ein Quader ist kein sperrbares Feature (nur seine Körper): Er fällt weg.
    v.locked.features.insert(a);
    d.set_visibility(v);
    assert_eq!(d.visibility().locked.features, BTreeSet::from([s1, s2]));
    d.delete(s1).unwrap();
    assert_eq!(d.visibility().locked.features, BTreeSet::from([s2]));
    d.delete(a).unwrap();
    assert!(d.visibility().locked.bodies.is_empty());
    // Ohne Sperre und Isolierung ist die Sichtbarkeit wieder im Grundzustand.
    d.delete(s2).unwrap();
    assert!(d.visibility().is_default());
}

#[test]
fn isolation_prunes_features_and_groups() {
    let mut d = Document::new();
    let a = cube(&mut d, "A");
    let s1 = sketch(&mut d, "Skizze1");
    let s2 = sketch(&mut d, "Skizze2");
    let g = d.create_sketch_group(&[GroupItem::Sketch(s2)]).unwrap();
    let mut v = d.visibility().clone();
    v.isolation = Some(Isolation {
        isolated: BTreeSet::from([key(a)]),
        hidden_bodies: BTreeSet::new(),
        hidden_features: BTreeSet::from([s1, s2, a]),
        hidden_groups: BTreeSet::from([g, SketchGroupId(999)]),
        hidden_origin: [true, false, true],
        hidden_origin_parts: [false; 4],
    });
    d.set_visibility(v);
    let iso = d.visibility().isolation.clone().unwrap();
    assert_eq!(iso.hidden_features, BTreeSet::from([s1, s2]));
    assert_eq!(iso.hidden_groups, BTreeSet::from([g]));
    assert_eq!(iso.hidden_origin, [true, false, true]);
    d.delete(s1).unwrap();
    d.ungroup_sketch_group(g).unwrap();
    let iso = d.visibility().isolation.clone().unwrap();
    assert_eq!(iso.hidden_features, BTreeSet::from([s2]));
    assert!(iso.hidden_groups.is_empty());
}

#[test]
fn layers_belong_to_snapshot_and_undo() {
    let mut d = Document::new();
    let a = cube(&mut d, "A");
    let b = cube(&mut d, "B");
    let before = d.snapshot();
    isolate(&mut d, &[a], &[b]);
    let mut v = d.visibility().clone();
    v.locked.bodies.insert(key(b));
    d.set_visibility(v);
    let after = d.snapshot();
    assert_eq!(after.visibility, d.visibility().clone());
    assert!(!after.same_content(&before));
    // Zurück auf den alten Stand und wieder vor.
    d.restore(before.clone()).unwrap();
    assert!(d.visibility().is_default());
    d.restore(after.clone()).unwrap();
    assert_eq!(d.visibility(), &after.visibility);
    let loaded = Document::from_snapshot(after.clone(), 0.05).unwrap();
    assert_eq!(loaded.visibility(), &after.visibility);
}
