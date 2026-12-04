//! Dateiformat 28 (Zeitleiste wie Fusion, §5.3): Zeitleistengruppen. Nur Dokumente mit
//! mindestens einer Gruppe werden mit Format 28 geschrieben; alle anderen bleiben bytegleich im
//! alten Format. Kennungen gehen nie in die Datei, das Lesen vergibt 1..n.

use planora_feature::*;
use planora_math::DVec3;
use planora_project::{
    FORMAT_VERSION, ProjectError, decode_version, encode_version, required_format,
};

fn format_of(text: &str) -> u64 {
    value(text)["format"].as_u64().unwrap()
}

fn value(text: &str) -> serde_json::Value {
    serde_json::from_str(text).unwrap()
}

fn load_err(v: &serde_json::Value) -> ProjectError {
    decode_version(&v.to_string(), "x.json").unwrap_err()
}

/// Vier Quader A bis D in dieser Listenordnung; ihre Kennungen.
fn document() -> (Document, Vec<FeatureId>) {
    let mut d = Document::new();
    let ids = ["A", "B", "C", "D"]
        .iter()
        .map(|n| {
            d.add_feature(
                *n,
                FeatureKind::Box {
                    size: DVec3::new(40.0, 20.0, 10.0),
                    origin: DVec3::ZERO,
                },
            )
            .unwrap()
        })
        .collect();
    (d, ids)
}

/// Dokument mit der Gruppe {B, C}.
fn grouped() -> (Document, Vec<FeatureId>) {
    let (mut d, ids) = document();
    d.create_timeline_group(&ids[1..3]).unwrap();
    (d, ids)
}

/// Die gespeicherte Fassung des Dokuments mit der Gruppe {B, C} als JSON.
fn grouped_value() -> (serde_json::Value, Vec<FeatureId>) {
    let (d, ids) = grouped();
    (value(&encode_version(&d.snapshot()).unwrap()), ids)
}

#[test]
fn neuestes_format_ist_28() {
    assert_eq!(FORMAT_VERSION, 28);
}

/// Jede vorhandene Testdatei lädt ohne Gruppen und wird bytegleich geschrieben (ohne
/// `fixtures_format11`: dort fällt `rueckrollstellen` weg, Spec §5.2).
#[test]
fn ohne_gruppen_bytegleich() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests");
    let mut seen = 0;
    for dir in [
        "data",
        "fixtures",
        "fixtures_format18",
        "fixtures_old_smooth",
        "fixtures_format21",
        "fixtures_format22",
        "step_fixtures",
    ] {
        let mut entries: Vec<_> = std::fs::read_dir(root.join(dir))
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| p.extension().is_some_and(|x| x == "json"))
            .collect();
        entries.sort();
        for p in entries {
            let name = p.display().to_string();
            let raw = std::fs::read_to_string(&p).unwrap().replace("\r\n", "\n");
            let text = raw.trim_end_matches('\n');
            let snap = decode_version(text, &name).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert!(snap.timeline_groups.groups.is_empty(), "{name}");
            let back = encode_version(&snap).unwrap();
            assert_eq!(back, text, "{name}");
            assert!(format_of(&back) < 28, "{name}");
            assert!(!back.contains("zeitleistengruppen"), "{name}");
            seen += 1;
        }
    }
    assert!(seen >= 17, "{seen}");
}

#[test]
fn mit_gruppe_format_28_hin_und_zurueck() {
    let (d, ids) = grouped();
    let snap = d.snapshot();
    assert_eq!(required_format(&snap), 28);
    let text = encode_version(&snap).unwrap();
    assert_eq!(format_of(&text), 28);
    // Nur Name und Schritte stehen in der Datei, keine Kennung und kein Zähler.
    let g = &value(&text)["zeitleistengruppen"];
    assert_eq!(g.as_array().unwrap().len(), 1);
    assert_eq!(g[0].as_object().unwrap().len(), 2);
    assert_eq!(g[0]["schritte"], serde_json::json!([ids[1].0, ids[2].0]));
    let back = decode_version(&text, "x.json").unwrap();
    let (a, b) = (&back.timeline_groups, &snap.timeline_groups);
    assert_eq!(a.groups[0].members, b.groups[0].members);
    assert_eq!(a.groups[0].name, b.groups[0].name);
    assert_eq!(a.groups[0].id, TimelineGroupId(1));
    assert_eq!(a.next, 2);
    assert_eq!(encode_version(&back).unwrap(), text);
}

#[test]
fn mehrere_gruppen_bekommen_kennungen_eins_bis_n() {
    let (mut d, ids) = document();
    d.create_timeline_group(&ids[2..4]).unwrap();
    d.create_timeline_group(&ids[0..2]).unwrap();
    let back = decode_version(&encode_version(&d.snapshot()).unwrap(), "x.json").unwrap();
    let got: Vec<_> = back
        .timeline_groups
        .groups
        .iter()
        .map(|g| (g.id, g.members.clone()))
        .collect();
    // In Listenordnung: erst {A, B}, dann {C, D}.
    assert_eq!(
        got,
        vec![
            (TimelineGroupId(1), ids[0..2].to_vec()),
            (TimelineGroupId(2), ids[2..4].to_vec())
        ]
    );
    assert_eq!(back.timeline_groups.next, 3);
}

#[test]
fn gruppenfeld_vor_format_28_ist_ein_fehler() {
    let (mut v, _) = grouped_value();
    v["format"] = 27.into();
    let msg = load_err(&v).to_string();
    assert!(msg.contains("28"), "{msg}");
    assert!(msg.contains(&tr_what()), "{msg}");
}

fn tr_what() -> String {
    planora_i18n::tr!("proj-feat-timeline-groups")
}

/// Eine Änderung an der Gruppenliste der Datei (mit den Kennungen der vier Schritte).
type Edit = Box<dyn Fn(&mut serde_json::Value, &[FeatureId])>;

#[test]
fn kaputte_zeitleistengruppen_werden_abgelehnt() {
    let cases: Vec<(&str, Edit)> = vec![
        (
            "nicht zusammenhaengend",
            Box::new(|g, ids| g[0]["schritte"] = serde_json::json!([ids[0].0, ids[2].0])),
        ),
        (
            "unbekannter Schritt",
            Box::new(|g, ids| g[0]["schritte"] = serde_json::json!([ids[1].0, 9999])),
        ),
        (
            "doppelt in einer Gruppe",
            Box::new(|g, ids| g[0]["schritte"] = serde_json::json!([ids[1].0, ids[1].0])),
        ),
        (
            "doppelt in zwei Gruppen",
            Box::new(|g, ids| {
                g.as_array_mut()
                    .unwrap()
                    .push(serde_json::json!({"name": "Zwei", "schritte": [ids[2].0, ids[3].0]}))
            }),
        ),
        (
            "leere Schrittliste",
            Box::new(|g, _| g[0]["schritte"] = serde_json::json!([])),
        ),
        ("leerer Name", Box::new(|g, _| g[0]["name"] = "   ".into())),
        (
            "zu langer Name",
            Box::new(|g, _| g[0]["name"] = "x".repeat(201).into()),
        ),
        (
            "falsche Reihenfolge der Schritte",
            Box::new(|g, ids| g[0]["schritte"] = serde_json::json!([ids[2].0, ids[1].0])),
        ),
        (
            "Gruppen nicht in Listenordnung",
            Box::new(|g, ids| {
                g.as_array_mut().unwrap().insert(
                    0,
                    serde_json::json!({"name": "Spaet", "schritte": [ids[3].0]}),
                )
            }),
        ),
    ];
    for (what, edit) in cases {
        let (mut v, ids) = grouped_value();
        edit(&mut v["zeitleistengruppen"], &ids);
        let e = load_err(&v);
        assert!(matches!(e, ProjectError::Corrupt { .. }), "{what}: {e:?}");
    }
}

#[test]
fn zu_viele_gruppen_werden_abgelehnt() {
    let (mut v, ids) = grouped_value();
    let g = serde_json::json!({"name": "G", "schritte": [ids[3].0]});
    v["zeitleistengruppen"] = serde_json::Value::Array(vec![g; 10_001]);
    assert!(matches!(load_err(&v), ProjectError::Corrupt { .. }));
}

#[test]
fn aufgeloeste_gruppe_bleibt_bytegleich() {
    let (mut d, ids) = document();
    let before = encode_version(&d.snapshot()).unwrap();
    let id = d.create_timeline_group(&ids[1..3]).unwrap();
    assert_eq!(format_of(&encode_version(&d.snapshot()).unwrap()), 28);
    d.dissolve_timeline_group(id).unwrap();
    let after = encode_version(&d.snapshot()).unwrap();
    assert_eq!(after, before);
    assert!(format_of(&after) < 28);
    assert!(!after.contains("zeitleistengruppen"));
}
