//! TP 8 Task 7: Auswahlsätze im Dokument (Spec §5.6). Ein Satz merkt sich Name und stabile
//! Bezüge; er gehört zu Datei und Rückgängig, zählt aber nicht zum Modell (keine Neuberechnung).
//! Löschen eines Features löscht keinen Satz (der Bezug ist dann verloren, eine Warnung).

use planora_feature::*;
use planora_math::DVec3;
use planora_sketch::{CurveId, PointId};

fn boxed(d: &mut Document, name: &str) -> FeatureId {
    d.add_feature(
        name,
        FeatureKind::Box {
            size: DVec3::new(10.0, 20.0, 5.0),
            origin: DVec3::ZERO,
        },
    )
    .unwrap()
}

fn face(origin: u64, role: &str) -> FaceRef {
    FaceRef {
        origin,
        role: role.into(),
        hint: DVec3::new(1.0, 2.0, 3.0),
    }
}

fn edge(origin: u64) -> EdgeRef {
    EdgeRef {
        a: face(origin, "top"),
        b: face(origin, "front"),
        hint: DVec3::new(0.5, 0.0, 10.0),
    }
}

/// Je ein Element jeder Art.
fn every_item(f: FeatureId) -> Vec<SetItem> {
    vec![
        SetItem::Body(BodyRef {
            feature: f,
            index: 0,
        }),
        SetItem::Face(face(f.0, "top")),
        SetItem::Edge(edge(f.0)),
        SetItem::Vertex(VertexRef {
            edge: edge(f.0),
            end: true,
        }),
        SetItem::SketchCurve {
            sketch: f,
            curve: CurveId::from_index(2),
        },
        SetItem::SketchPoint {
            sketch: f,
            point: PointId::from_index(1),
        },
        SetItem::Plane(f),
        SetItem::Axis(f),
        SetItem::OriginPlane(StandardPlane::XZ),
        SetItem::OriginAxis(planes::StdAxis::Z),
        SetItem::Canvas(f),
        SetItem::Mesh(MeshId(4)),
    ]
}

#[test]
fn default_names_count_up() {
    let mut s = SelectionSets::default();
    assert!(s.is_empty());
    assert_eq!(s.next_default_name("Auswahlsatz"), "Auswahlsatz1");
    let n = s.next_default_name("Auswahlsatz");
    let a = s.create(&n, Vec::new()).unwrap();
    assert_eq!(s.next_default_name("Auswahlsatz"), "Auswahlsatz2");
    let n = s.next_default_name("Auswahlsatz");
    let b = s.create(&n, Vec::new()).unwrap();
    assert_ne!(a, b);
    assert_eq!(s.get(a).unwrap().name, "Auswahlsatz1");
    assert_eq!(s.get(b).unwrap().name, "Auswahlsatz2");
    assert_eq!(s.next_default_name("Selection Set"), "Selection Set1");
    // Ein umbenannter Satz gibt seine Zahl frei; die kleinste freie wird genommen.
    assert!(s.rename(a, "Halter"));
    assert_eq!(s.next_default_name("Auswahlsatz"), "Auswahlsatz1");
    // Kennungen werden nicht wiederverwendet.
    assert!(s.remove(b));
    let c = s.create("X", Vec::new()).unwrap();
    assert!(c != a && c != b);
}

#[test]
fn update_replaces_items() {
    let mut s = SelectionSets::default();
    let f = FeatureId(7);
    let id = s.create("A", every_item(f)).unwrap();
    assert_eq!(s.get(id).unwrap().items.len(), 12);
    assert!(s.update(id, vec![SetItem::Plane(FeatureId(9))]));
    assert_eq!(s.get(id).unwrap().items, vec![SetItem::Plane(FeatureId(9))]);
    assert!(!s.update(SelectionSetId(999), Vec::new()));
    assert!(!s.rename(SelectionSetId(999), "B"));
    assert!(!s.remove(SelectionSetId(999)));
}

#[test]
fn rename_keeps_old_name_when_empty() {
    let mut s = SelectionSets::default();
    let id = s.create("A", Vec::new()).unwrap();
    assert!(!s.rename(id, "   "));
    assert_eq!(s.get(id).unwrap().name, "A");
    let long: String = "x".repeat(MAX_SELECTION_SET_NAME_CHARS + 1);
    assert!(!s.rename(id, &long));
    assert!(s.rename(id, "  B "));
    assert_eq!(s.get(id).unwrap().name, "B");
}

#[test]
fn sets_belong_to_snapshot_but_not_to_model() {
    let mut d = Document::new();
    let f = boxed(&mut d, "A");
    let before = d.snapshot();
    let edits = d.edit_count();
    let id = d
        .selection_sets_mut()
        .create("Auswahlsatz1", every_item(f))
        .unwrap();
    assert!(d.edit_count() > edits);
    let after = d.snapshot();
    assert_eq!(after.selection_sets.sets.len(), 1);
    assert!(!after.same_content(&before));
    assert!(after.same_model(&before));
    // Rückgängig: der Satz verschwindet, Wiederholen bringt ihn zurück.
    d.restore(before.clone()).unwrap();
    assert!(d.selection_sets().is_empty());
    d.restore(after.clone()).unwrap();
    assert_eq!(d.selection_sets().get(id).unwrap().items, every_item(f));
    // Aus einem Stand gebaut bleibt der Satz erhalten.
    let built = Document::from_snapshot(after, 0.01).unwrap();
    assert_eq!(built.selection_sets().get(id).unwrap().name, "Auswahlsatz1");
}

#[test]
fn deleting_a_feature_keeps_the_set() {
    let mut d = Document::new();
    let f = boxed(&mut d, "A");
    let id = d.selection_sets_mut().create("S", every_item(f)).unwrap();
    d.delete(f).unwrap();
    assert_eq!(d.selection_sets().get(id).unwrap().items, every_item(f));
}

#[test]
fn broken_counters_are_refused() {
    let mut d = Document::new();
    boxed(&mut d, "A");
    let mut s = d.snapshot();
    s.selection_sets.sets.push(SelectionSet {
        id: SelectionSetId(3),
        name: "S".into(),
        items: Vec::new(),
    });
    s.selection_sets.next_id = 3;
    assert!(Document::from_snapshot(s.clone(), 0.01).is_err());
    s.selection_sets.next_id = 4;
    assert!(Document::from_snapshot(s.clone(), 0.01).is_ok());
    s.selection_sets.sets.push(SelectionSet {
        id: SelectionSetId(3),
        name: "T".into(),
        items: Vec::new(),
    });
    assert!(Document::from_snapshot(s, 0.01).is_err());
}

/// Wie beim Lesen der Datei: Ein leerer oder zu langer Name wird nie angelegt, und ein Stand mit
/// einem solchen Namen wird abgelehnt (sonst ließe sich die gespeicherte Version nicht öffnen).
#[test]
fn invalid_names_are_refused() {
    let mut s = SelectionSets::default();
    let long: String = "x".repeat(MAX_SELECTION_SET_NAME_CHARS + 1);
    for bad in ["", "   ", long.as_str()] {
        assert!(matches!(
            s.create(bad, Vec::new()),
            Err(FeatureError::InvalidInput(_))
        ));
    }
    assert!(s.is_empty());
    assert_eq!(s.next_id, 0);
    // Getrimmt übernommen; genau die Höchstlänge geht noch.
    let id = s.create("  Halter ", Vec::new()).unwrap();
    assert_eq!(s.get(id).unwrap().name, "Halter");
    let max: String = "y".repeat(MAX_SELECTION_SET_NAME_CHARS);
    assert!(s.create(&max, Vec::new()).is_ok());
    assert!(s.check().is_ok());

    // Ein Stand mit leerem oder zu langem Namen fällt bei `check`, `from_snapshot` und `restore`.
    let mut d = Document::new();
    boxed(&mut d, "A");
    for bad in ["", " ", long.as_str()] {
        let mut snap = d.snapshot();
        snap.selection_sets.sets.push(SelectionSet {
            id: SelectionSetId(1),
            name: bad.into(),
            items: Vec::new(),
        });
        snap.selection_sets.next_id = 2;
        assert!(snap.selection_sets.check().is_err());
        assert!(Document::from_snapshot(snap.clone(), 0.01).is_err());
        assert!(d.restore(snap).is_err());
        assert!(d.selection_sets().is_empty());
    }
}

#[test]
fn ids_running_out_is_an_error() {
    let mut s = SelectionSets {
        sets: Vec::new(),
        next_id: u64::MAX - 1,
    };
    assert!(s.create("A", Vec::new()).is_err());
    assert!(s.is_empty());
}
