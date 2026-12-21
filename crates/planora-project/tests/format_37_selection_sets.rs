//! Dateiformat 37 (TP 8 Task 7): Auswahlsätze. Nur ein Dokument mit mindestens einem Satz wird
//! mit Format 37 geschrieben; alle anderen bleiben bytegleich im alten Format.

use planora_feature::*;
use planora_math::DVec3;
use planora_project::{
    FORMAT_VERSION, ProjectError, decode_version, encode_version, required_format,
};
use planora_sketch::{CurveId, PointId};
use std::path::Path;

fn value(text: &str) -> serde_json::Value {
    serde_json::from_str(text).unwrap()
}

fn format_of(text: &str) -> u64 {
    value(text)["format"].as_u64().unwrap()
}

fn load_err(v: &serde_json::Value) -> ProjectError {
    decode_version(&v.to_string(), "x.json").unwrap_err()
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

/// Je ein Element jeder Art; die Bezüge müssen nicht auflösbar sein (verloren = Warnung).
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
            sketch: FeatureId(77),
            curve: CurveId::from_index(2),
        },
        SetItem::SketchPoint {
            sketch: FeatureId(77),
            point: PointId::from_index(1),
        },
        SetItem::Plane(FeatureId(78)),
        SetItem::Axis(FeatureId(79)),
        SetItem::OriginPlane(StandardPlane::XZ),
        SetItem::OriginPlane(StandardPlane::XY),
        SetItem::OriginPlane(StandardPlane::YZ),
        SetItem::OriginAxis(planes::StdAxis::X),
        SetItem::OriginAxis(planes::StdAxis::Y),
        SetItem::OriginAxis(planes::StdAxis::Z),
        SetItem::Canvas(FeatureId(80)),
        SetItem::Mesh(MeshId(4)),
    ]
}

fn base() -> (Document, FeatureId) {
    let mut d = Document::new();
    let f = d
        .add_feature(
            "Quader",
            FeatureKind::Box {
                size: DVec3::new(40.0, 20.0, 10.0),
                origin: DVec3::ZERO,
            },
        )
        .unwrap();
    (d, f)
}

/// Dokument mit zwei Sätzen, der erste dazwischen gelöscht (Kennungen 2 und 3, nächste 4).
fn with_sets() -> (Document, FeatureId) {
    let (mut d, f) = base();
    let s = d.selection_sets_mut();
    let a = s
        .create("Auswahlsatz1", vec![SetItem::Plane(FeatureId(1))])
        .unwrap();
    s.create("Auswahlsatz2", every_item(f)).unwrap();
    s.create("Leer", Vec::new()).unwrap();
    s.remove(a);
    (d, f)
}

#[test]
fn sets_need_format_37() {
    assert_eq!(FORMAT_VERSION, 39);
    let (d, _) = with_sets();
    let snap = d.snapshot();
    assert_eq!(required_format(&snap), 37);
    let text = encode_version(&snap).unwrap();
    assert_eq!(format_of(&text), 37);
    let v = value(&text);
    let sets = v["auswahlsaetze"].as_array().unwrap();
    assert_eq!(sets.len(), 2);
    assert_eq!(sets[0]["kennung"], 2);
    assert_eq!(sets[0]["name"], "Auswahlsatz2");
    assert_eq!(sets[0]["elemente"][0]["typ"], "koerper");
    assert_eq!(v["naechster_auswahlsatz"], 4);
    // Ohne Satz bleibt das Dokument im alten Format.
    let (d, _) = base();
    assert!(required_format(&d.snapshot()) < 37);
}

#[test]
fn roundtrip_file_with_sets() {
    let (d, _) = with_sets();
    let snap = d.snapshot();
    let text = encode_version(&snap).unwrap();
    let back = decode_version(&text, "x.json").unwrap();
    assert_eq!(back.selection_sets, snap.selection_sets);
    assert_eq!(encode_version(&back).unwrap(), text);
}

#[test]
fn removing_last_set_drops_back_to_old_format() {
    let (d0, _) = base();
    let old = encode_version(&d0.snapshot()).unwrap();
    let (mut d, _) = with_sets();
    let ids: Vec<_> = d.selection_sets().sets.iter().map(|s| s.id).collect();
    for id in ids {
        assert!(d.selection_sets_mut().remove(id));
    }
    let snap = d.snapshot();
    // Der Zähler allein braucht kein neues Format; die Datei ist die des Dokuments ohne Sätze.
    assert!(snap.selection_sets.next_id > 1);
    assert!(required_format(&snap) < 37);
    let text = encode_version(&snap).unwrap();
    assert_eq!(text, old);
    assert!(!text.contains("auswahl"));
}

/// Alle Dateien unter den vorhandenen Format-Testdaten; `exact` ist `true` für die Ordner, deren
/// Dateien schon bisher Byte für Byte zurückgeschrieben werden.
fn old_files() -> Vec<(String, String, bool)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests");
    let mut out = Vec::new();
    for entry in std::fs::read_dir(&root).unwrap() {
        let dir = entry.unwrap().path();
        let n = dir.file_name().unwrap().to_string_lossy().to_string();
        if !dir.is_dir() || !(n == "data" || n == "step_fixtures" || n.starts_with("fixtures")) {
            continue;
        }
        let exact =
            ["data", "step_fixtures", "fixtures", "fixtures_format18"].contains(&n.as_str());
        let mut files: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| p.extension().is_some_and(|x| x == "json"))
            .collect();
        files.sort();
        for p in files {
            out.push((
                p.display().to_string(),
                std::fs::read_to_string(&p).unwrap().replace("\r\n", "\n"),
                exact,
            ));
        }
    }
    assert!(out.len() >= 14, "{}", out.len());
    out
}

#[test]
fn file_without_sets_is_bytewise_unchanged() {
    for (name, text, exact) in old_files() {
        let text = text.trim_end_matches('\n');
        let snap = decode_version(text, &name).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert!(snap.selection_sets.is_empty(), "{name}");
        let back = encode_version(&snap).unwrap();
        assert!(format_of(&back) <= 36, "{name}");
        assert!(!back.contains("auswahlsaetze"), "{name}");
        if exact {
            assert_eq!(back, text, "{name}");
        }
    }
}

#[test]
fn old_program_rejects_37() {
    // Ein Programm mit Format 36 lehnt die Datei ab; hier: eine Datei aus der Zukunft (40).
    let (d, _) = with_sets();
    let mut v = value(&encode_version(&d.snapshot()).unwrap());
    v["format"] = 40.into();
    assert!(matches!(
        load_err(&v),
        ProjectError::TooNew { found: 40, .. }
    ));
    // Eine Datei mit Sätzen, aber älterer Formatnummer, ist beschädigt.
    v["format"] = 36.into();
    let e = load_err(&v);
    assert!(
        e.to_string().contains(&planora_i18n::tr!(
            "proj-since-format",
            what = planora_i18n::tr!("proj-feat-selection-sets"),
            format = "37"
        )),
        "{e}"
    );
}

#[test]
fn broken_sets_are_refused() {
    let (d, _) = with_sets();
    let good = value(&encode_version(&d.snapshot()).unwrap());
    // Doppelte Kennung.
    let mut v = good.clone();
    v["auswahlsaetze"][1]["kennung"] = 2.into();
    assert!(matches!(load_err(&v), ProjectError::Corrupt { .. }));
    // Kennung 0.
    let mut v = good.clone();
    v["auswahlsaetze"][0]["kennung"] = 0.into();
    assert!(matches!(load_err(&v), ProjectError::Corrupt { .. }));
    // Leerer Name.
    let mut v = good.clone();
    v["auswahlsaetze"][0]["name"] = " ".into();
    assert!(matches!(load_err(&v), ProjectError::Corrupt { .. }));
    // Unbekannte Grundebene.
    let mut v = good.clone();
    v["auswahlsaetze"][0]["elemente"][8]["ebene"] = "ab".into();
    assert!(matches!(load_err(&v), ProjectError::Corrupt { .. }));
    // Unbekannte Ursprungsachse.
    let mut v = good.clone();
    v["auswahlsaetze"][0]["elemente"][11]["achse"] = "w".into();
    assert!(matches!(load_err(&v), ProjectError::Corrupt { .. }));
    // Fehlender Zähler wird aus den Kennungen abgeleitet (größte + 1).
    let mut v = good.clone();
    v.as_object_mut().unwrap().remove("naechster_auswahlsatz");
    let back = decode_version(&v.to_string(), "x.json").unwrap();
    assert_eq!(back.selection_sets.next_id, 4);
    // Ein zu kleiner Zähler ist beschädigt.
    let mut v = good;
    v["naechster_auswahlsatz"] = 3.into();
    assert!(matches!(load_err(&v), ProjectError::Corrupt { .. }));
}
