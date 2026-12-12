//! Entformschräge und Zugänglichkeit im Dokument (TP 10g, Aufgabe 2): Vorgaben, Prüfung,
//! Kennung und Name, Bearbeiten, Rückgängig und Snapshot-Prüfung.

use planora_drawing::BodyKey;
use planora_feature::planes::StdAxis;
use planora_feature::*;
use planora_i18n::tr;

fn key(n: u64) -> BodyKey {
    BodyKey {
        feature: n,
        index: 0,
    }
}

fn dir() -> PullDirection {
    PullDirection {
        reference: DirectionRef::Axis(StdAxis::Z),
        flip: false,
    }
}

fn draft(f: impl FnOnce(&mut DraftDef)) -> DraftDef {
    let mut d = DraftDef::new(vec![key(1)], dir());
    f(&mut d);
    d
}

fn access(f: impl FnOnce(&mut AccessibilityDef)) -> AccessibilityDef {
    let mut d = AccessibilityDef::new(vec![key(1)], DirectionRef::Axis(StdAxis::Z));
    f(&mut d);
    d
}

#[test]
fn draft_defaults_match_fusion() {
    let d = DraftDef::new(vec![key(1), key(2), key(1)], dir());
    assert_eq!(d.bodies, vec![key(1), key(2)]);
    assert_eq!(d.direction, dir());
    assert_eq!(d.angle_neg, -2.0);
    assert_eq!(d.angle_pos, 2.0);
    // TP 10 Paket 3 Task 11: Toleranz wie Fusion, Versatz 0,5° zum Winkel, Anzeige an.
    assert!(d.tolerance);
    assert_eq!(d.tolerance_neg, -2.5);
    assert_eq!(d.tolerance_pos, 2.5);
    assert_eq!(d.opacity_pct, 100);
    assert!(!d.high_quality);
    assert!(d.is_valid());
    assert_eq!(DRAFT_ANGLE_DEFAULT, 2.0);
    assert_eq!(DRAFT_TOLERANCE_DEFAULT, 0.5);
    assert_eq!(DRAFT_TOLERANCE_OFFSET_MAX, 5.0);
    assert_eq!(DRAFT_ANGLE_INPUT_MAX, 15.0);
    assert_eq!(DRAFT_ANGLE_MAX, 90.0);
}

#[test]
fn access_defaults() {
    let d = AccessibilityDef::new(vec![key(1), key(1)], DirectionRef::Axis(StdAxis::X));
    assert_eq!(d.bodies, vec![key(1)]);
    assert_eq!(d.direction, DirectionRef::Axis(StdAxis::X));
    assert_eq!(d.sides, AccessSides::One);
    assert_eq!(AccessSides::default(), AccessSides::One);
    assert_eq!(d.opacity_pct, 100);
    assert!(d.is_valid());
}

#[test]
fn draft_validity_bounds() {
    assert!(
        draft(|d| {
            d.angle_neg = -90.0;
            d.angle_pos = 90.0;
            d.tolerance_neg = -90.0;
            d.tolerance_pos = 90.0;
        })
        .is_valid()
    );
    assert!(
        draft(|d| {
            d.angle_neg = 0.0;
            d.angle_pos = 0.0;
            d.tolerance_neg = 0.0;
            d.tolerance_pos = 0.0;
        })
        .is_valid()
    );
    let bad = [
        draft(|d| d.angle_neg = 1.0),
        draft(|d| d.angle_neg = -91.0),
        draft(|d| d.angle_pos = -1.0),
        draft(|d| d.angle_pos = 91.0),
        // Toleranz-Start über dem Start.
        draft(|d| d.tolerance_neg = -1.0),
        draft(|d| d.tolerance_neg = -91.0),
        // Toleranz-Stopp unter dem Stopp.
        draft(|d| d.tolerance_pos = 1.0),
        draft(|d| d.tolerance_pos = 91.0),
        draft(|d| d.angle_neg = f64::NAN),
        draft(|d| d.angle_pos = f64::INFINITY),
        draft(|d| d.tolerance_neg = f64::NAN),
        draft(|d| d.tolerance_pos = f64::NAN),
        draft(|d| d.opacity_pct = 101),
        // Auch bei ausgeschalteter Toleranzzone werden die Werte geprüft.
        draft(|d| {
            d.tolerance = false;
            d.tolerance_neg = 0.0;
        }),
    ];
    for d in &bad {
        assert!(!d.is_valid(), "{d:?}");
    }
    assert!(!access(|d| d.opacity_pct = 101).is_valid());
}

#[test]
fn add_names_and_ids() {
    let mut doc = Document::new();
    assert_eq!(doc.add_zebra(ZebraDef::new(vec![key(1)])), 1);
    let model = doc.model_edit_count();
    let edits = doc.edit_count();
    let a = doc.add_accessibility(access(|_| {}));
    assert_eq!(a, 2);
    assert_eq!(doc.edit_count(), edits + 1);
    assert_eq!(doc.model_edit_count(), model);
    let x = doc.analysis(a).unwrap();
    assert_eq!(x.name, tr!("analysis-access-name", n = 2));
    assert!(x.visible);
    assert!(x.accessibility().is_some());
    assert!(x.draft().is_none());
    assert!(matches!(x.surface(), Some(SurfaceRef::Accessibility(_))));
    let d = doc.add_draft(DraftDef::new(vec![key(3), key(3)], dir()));
    assert_eq!(d, 3);
    let x = doc.analysis(d).unwrap();
    assert_eq!(x.name, tr!("analysis-draft-name", n = 3));
    assert_eq!(x.draft().unwrap().bodies, vec![key(3)]);
    assert!(x.accessibility().is_none());
    assert!(matches!(x.surface(), Some(SurfaceRef::Draft(_))));
    assert_eq!(x.surface().unwrap().bodies(), &[key(3)]);
    assert_eq!(doc.add_draft(draft(|d| d.opacity_pct = 101)), 0);
    assert_eq!(doc.add_accessibility(access(|d| d.opacity_pct = 101)), 0);
    assert_eq!(doc.materials().analyses.len(), 3);
}

#[test]
fn edit_same_is_noop() {
    let mut doc = Document::new();
    let d = doc.add_draft(draft(|_| {}));
    let a = doc.add_accessibility(access(|_| {}));
    let edits = doc.edit_count();
    doc.edit_draft(d, draft(|_| {}));
    doc.edit_accessibility(a, access(|_| {}));
    assert_eq!(doc.edit_count(), edits);
    doc.edit_draft(d, draft(|x| x.angle_pos = 2.5));
    assert_eq!(doc.edit_count(), edits + 1);
    assert_eq!(doc.analysis(d).unwrap().draft().unwrap().angle_pos, 2.5);
    doc.edit_accessibility(a, access(|x| x.sides = AccessSides::Both));
    assert_eq!(doc.edit_count(), edits + 2);
    assert_eq!(
        doc.analysis(a).unwrap().accessibility().unwrap().sides,
        AccessSides::Both
    );
    // Ungültig, falsche Art, unbekannte Kennung: nichts.
    doc.edit_draft(d, draft(|x| x.angle_neg = 5.0));
    doc.edit_draft(a, draft(|x| x.angle_pos = 2.5));
    doc.edit_accessibility(d, access(|x| x.sides = AccessSides::Flipped));
    doc.edit_draft(99, draft(|x| x.angle_pos = 2.5));
    assert_eq!(doc.edit_count(), edits + 2);
}

#[test]
fn undo_roundtrip() {
    let mut doc = Document::new();
    let before = doc.snapshot();
    let d = doc.add_draft(draft(|_| {}));
    let a = doc.add_accessibility(access(|_| {}));
    let after = doc.snapshot();
    let restored = Document::from_snapshot(after.clone(), 0.05).unwrap();
    assert_eq!(restored.analysis(d), doc.analysis(d));
    assert_eq!(restored.analysis(a), doc.analysis(a));
    let undone = Document::from_snapshot(before, 0.05).unwrap();
    assert!(undone.analysis(d).is_none());
    assert!(undone.analysis(a).is_none());
    assert!(undone.materials().analyses.is_empty());
}

#[test]
fn check_analyses_rejects_invalid_draft() {
    let mut doc = Document::new();
    doc.add_draft(draft(|_| {}));
    doc.add_accessibility(access(|_| {}));
    assert!(Document::from_snapshot(doc.snapshot(), 0.05).is_ok());
    let mut s = doc.snapshot();
    let AnalysisKind::Draft(d) = &mut s.materials.analyses[0].kind else {
        panic!("expected a draft analysis");
    };
    d.angle_neg = 10.0;
    assert!(Document::from_snapshot(s, 0.05).is_err());
    let mut s = doc.snapshot();
    let AnalysisKind::Accessibility(d) = &mut s.materials.analyses[1].kind else {
        panic!("expected an accessibility analysis");
    };
    d.opacity_pct = 101;
    assert!(Document::from_snapshot(s, 0.05).is_err());
}

#[test]
fn tolerance_values_survive_toggle_off() {
    let mut doc = Document::new();
    let id = doc.add_draft(draft(|d| {
        d.tolerance = true;
        d.tolerance_neg = -5.0;
        d.tolerance_pos = 6.0;
    }));
    let mut def = doc.analysis(id).unwrap().draft().unwrap().clone();
    def.tolerance = false;
    doc.edit_draft(id, def.clone());
    let off = doc.analysis(id).unwrap().draft().unwrap();
    assert!(!off.tolerance);
    assert_eq!((off.tolerance_neg, off.tolerance_pos), (-5.0, 6.0));
    def.tolerance = true;
    doc.edit_draft(id, def);
    let on = doc.analysis(id).unwrap().draft().unwrap();
    assert!(on.tolerance);
    assert_eq!((on.tolerance_neg, on.tolerance_pos), (-5.0, 6.0));
}
