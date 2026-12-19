//! Dateiformat 29 (Querschnittanalyse 10c, Task 2): die Liste `querschnitte`. Nur ein Dokument
//! mit einem Querschnitt wird mit Format 29 geschrieben; alle anderen bleiben bytegleich im
//! alten Format. Querschnitte und Schwerpunkte teilen sich Kennungen und Zähler.

use planora_drawing::BodyKey;
use planora_feature::planes::PlaneBase;
use planora_feature::*;
use planora_kernel::Solid;
use planora_math::{DVec3, Tolerance};
use planora_project::{
    FORMAT_VERSION, ProjectError, decode_version, encode_version, required_format,
};

fn value(text: &str) -> serde_json::Value {
    serde_json::from_str(text).unwrap()
}

fn format_of(text: &str) -> u64 {
    value(text)["format"].as_u64().unwrap()
}

fn load_err(v: &serde_json::Value) -> ProjectError {
    decode_version(&v.to_string(), "x.json").unwrap_err()
}

fn document() -> (Document, FeatureId) {
    let mut d = Document::new();
    let id = d
        .add_feature(
            "Quader1",
            FeatureKind::Box {
                size: DVec3::new(40.0, 20.0, 10.0),
                origin: DVec3::ZERO,
            },
        )
        .unwrap();
    (d, id)
}

fn solid(d: &Document, f: FeatureId) -> &Solid {
    d.body(BodyRef {
        feature: f,
        index: 0,
    })
    .unwrap()
}

fn top_face(s: &Solid) -> FaceRef {
    let (id, _) = s
        .faces
        .iter()
        .find(|(f, _)| {
            planora_sketch::plane_of_face(s, *f).is_some_and(|fr| fr.z.dot(DVec3::Z) > 0.999)
        })
        .expect("Fläche fehlt");
    FaceRef::from_face(s, id, &Tolerance::default()).unwrap()
}

fn section_of(snap: &Snapshot, id: u32) -> SectionDef {
    snap.materials
        .analyses
        .iter()
        .find(|a| a.id == id)
        .and_then(|a| a.section().cloned())
        .unwrap()
}

fn section_json(id: u64, aus: bool) -> serde_json::Value {
    let mut v = serde_json::json!({
        "kennung": id, "name": format!("Q{id}"),
        "ebene": { "typ": "standard", "ebene": "xy" },
        "abstand": 0.0, "winkel": 0.0, "schraffur": true
    });
    if aus {
        v["aus"] = true.into();
    }
    v
}

/// Gespeicherter Stand mit einem Querschnitt als JSON, den Tests von Hand ändern.
fn one_section_value() -> serde_json::Value {
    let (mut d, _) = document();
    d.add_section(SectionDef::new(PlaneBase::Standard(StandardPlane::XY)));
    value(&encode_version(&d.snapshot()).unwrap())
}

#[test]
fn newest_format_is_29() {
    assert_eq!(FORMAT_VERSION, 37);
}

#[test]
fn section_document_is_format_29() {
    let (mut d, _) = document();
    d.add_section(SectionDef::new(PlaneBase::Standard(StandardPlane::XZ)));
    let snap = d.snapshot();
    assert_eq!(required_format(&snap), 29);
    let text = encode_version(&snap).unwrap();
    assert_eq!(format_of(&text), 29);
    let m = &value(&text)["materialien"];
    assert_eq!(m["querschnitte"].as_array().unwrap().len(), 1);
    // Nie als Eintrag der alten Analyseliste.
    assert!(m.get("analysen").is_none());
}

/// Zwei Schwerpunkte, Ausgabe von `encode_version` im Format 25 vor Format 29 (eingebettet).
const TWO_CENTERS_OF_MASS: &str = r#"{
  "format": 25,
  "marker": 1,
  "naechste_id": 2,
  "features": [
    {
      "id": 1,
      "name": "Quader1",
      "unterdrueckt": false,
      "art": {
        "typ": "quader",
        "groesse": [
          40.0,
          20.0,
          10.0
        ],
        "ursprung": [
          0.0,
          0.0,
          0.0
        ]
      }
    }
  ],
  "materialien": {
    "analysen": [
      {
        "kennung": 1,
        "name": "Schwerpunkt A",
        "koerper": [
          [
            1,
            0
          ]
        ]
      },
      {
        "kennung": 2,
        "name": "Schwerpunkt B",
        "koerper": [
          [
            1,
            0
          ]
        ]
      }
    ],
    "naechste_analyse": 3
  }
}"#;

#[test]
fn center_of_mass_only_stays_format_25() {
    let (mut d, _) = document();
    let keys = vec![BodyKey {
        feature: d.snapshot().features[0].id.0,
        index: 0,
    }];
    let a = d.add_center_of_mass(keys.clone());
    let b = d.add_center_of_mass(keys);
    // Feste Namen: die Vorgabenamen hängen von der Sprache ab.
    d.rename_analysis(a, "Schwerpunkt A".into());
    d.rename_analysis(b, "Schwerpunkt B".into());
    let snap = d.snapshot();
    assert_eq!(required_format(&snap), 25);
    let text = encode_version(&snap).unwrap();
    assert_eq!(format_of(&text), 25);
    assert!(!text.contains("querschnitte"));
    assert_eq!(text, TWO_CENTERS_OF_MASS);
}

/// Jede vorhandene Testdatei lädt und wird bytegleich geschrieben (ohne `fixtures_format11`:
/// dort fällt `rueckrollstellen` weg).
#[test]
fn old_fixtures_stay_byte_identical() {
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
            let back = encode_version(&snap).unwrap();
            assert_eq!(back, text, "{name}");
            assert!(format_of(&back) < 29, "{name}");
            assert!(!back.contains("querschnitte"), "{name}");
            seen += 1;
        }
    }
    assert!(seen >= 17, "{seen}");
}

#[test]
fn sections_round_trip() {
    let (mut d, f) = document();
    let face = top_face(solid(&d, f));
    let a = d.add_section(SectionDef::new(PlaneBase::Standard(StandardPlane::YZ)));
    let b = d.add_section(SectionDef::new(PlaneBase::Face(face)));
    let c = d.add_section(SectionDef::new(PlaneBase::Plane(f)));
    let defs = [
        (
            a,
            SectionDef {
                offset_mm: -12.5,
                angle_deg: -180.0,
                flipped: true,
                color: SectionColor::Custom([10, 20, 30]),
                hatch: false,
                ..SectionDef::new(PlaneBase::Standard(StandardPlane::YZ))
            },
        ),
        (
            b,
            SectionDef {
                angle_deg: 180.0,
                ..SectionDef::new(
                    d.snapshot().materials.analyses[1]
                        .section()
                        .unwrap()
                        .base
                        .clone(),
                )
            },
        ),
        (c, SectionDef::new(PlaneBase::Plane(f))),
    ];
    for (id, def) in &defs {
        d.edit_section(*id, def.clone());
    }
    d.rename_analysis(b, "Mitte".into());
    d.set_analysis_visible(b, true);
    let snap = d.snapshot();
    let text = encode_version(&snap).unwrap();
    let back = decode_version(&text, "x.json").unwrap();
    assert_eq!(back.materials, snap.materials);
    for (id, def) in &defs {
        assert_eq!(&section_of(&back, *id), def);
    }
    assert_eq!(encode_version(&back).unwrap(), text);

    // Löschen und Neuanlegen vergibt die nächste Kennung, nie eine alte.
    let mut d2 = Document::from_snapshot(back, 0.05).unwrap();
    d2.delete_analysis(c);
    let n = d2.add_section(SectionDef::new(PlaneBase::Standard(StandardPlane::XY)));
    assert_eq!(n, c + 1);
    let ids: Vec<u32> = d2
        .snapshot()
        .materials
        .analyses
        .iter()
        .map(|a| a.id)
        .collect();
    assert_eq!(ids, [a, b, n]);
}

#[test]
fn mixed_kinds_keep_creation_order_and_unique_ids() {
    let (mut d, f) = document();
    let keys = vec![BodyKey {
        feature: f.0,
        index: 0,
    }];
    let c1 = d.add_center_of_mass(keys.clone());
    let s1 = d.add_section(SectionDef::new(PlaneBase::Standard(StandardPlane::XY)));
    let c2 = d.add_center_of_mass(keys);
    let s2 = d.add_section(SectionDef::new(PlaneBase::Standard(StandardPlane::XZ)));
    assert_eq!([c1, s1, c2, s2], [1, 2, 3, 4]);
    let snap = d.snapshot();
    let text = encode_version(&snap).unwrap();
    assert_eq!(format_of(&text), 29);
    let m = &value(&text)["materialien"];
    assert_eq!(m["analysen"].as_array().unwrap().len(), 2);
    assert_eq!(m["querschnitte"].as_array().unwrap().len(), 2);
    let back = decode_version(&text, "x.json").unwrap();
    assert_eq!(back.materials, snap.materials);
    let order: Vec<(u32, bool)> = back
        .materials
        .analyses
        .iter()
        .map(|a| (a.id, a.section().is_some()))
        .collect();
    assert_eq!(order, [(1, false), (2, true), (3, false), (4, true)]);
    assert_eq!(back.materials.next_analysis, 5);
    let mut d2 = Document::from_snapshot(back, 0.05).unwrap();
    assert_eq!(d2.add_center_of_mass(vec![]), 5);
}

#[test]
fn every_section_keeps_its_stored_visibility_on_load() {
    let mut v = one_section_value();
    v["materialien"]["querschnitte"] = serde_json::json!([
        section_json(1, false),
        section_json(2, false),
        section_json(3, true),
    ]);
    v["materialien"]["naechste_analyse"] = 4.into();
    let snap = decode_version(&v.to_string(), "x.json").unwrap();
    let vis: Vec<bool> = snap.materials.analyses.iter().map(|a| a.visible).collect();
    assert_eq!(vis, [true, true, false]);
}

/// Geladen und wieder geschrieben ergibt dieselben Bytes wie die Eingabe, auch mit mehreren
/// sichtbaren Querschnitten.
#[test]
fn several_visible_sections_are_written_back_byte_for_byte() {
    let (mut d, _) = document();
    for _ in 0..3 {
        d.add_section(SectionDef::new(PlaneBase::Standard(StandardPlane::XY)));
    }
    let mut snap = d.snapshot();
    for (a, on) in snap.materials.analyses.iter_mut().zip([true, true, false]) {
        a.visible = on;
    }
    let text = encode_version(&snap).unwrap();
    let back = decode_version(&text, "x.json").unwrap();
    let vis: Vec<bool> = back.materials.analyses.iter().map(|a| a.visible).collect();
    assert_eq!(vis, [true, true, false]);
    assert_eq!(encode_version(&back).unwrap(), text);
}

#[test]
fn duplicate_ids_across_lists_are_rejected() {
    let mut v = one_section_value();
    v["materialien"]["analysen"] = serde_json::json!([
        { "kennung": 1, "name": "S", "koerper": [] }
    ]);
    assert!(load_err(&v).to_string().contains("ungültige Kennung"));
}

#[test]
fn format_28_file_with_sections_is_rejected() {
    let mut v = one_section_value();
    v["format"] = 28.into();
    let e = load_err(&v).to_string();
    assert!(e.contains("29"), "{e}");
    assert!(e.contains("Querschnittanalysen"), "{e}");
}

#[test]
fn angle_200_is_rejected() {
    let mut v = one_section_value();
    v["materialien"]["querschnitte"][0]["winkel"] = 200.0.into();
    let e = load_err(&v).to_string();
    assert!(e.contains("180"), "{e}");
}

#[test]
fn nan_offset_is_rejected() {
    let mut v = one_section_value();
    v["materialien"]["querschnitte"][0]["abstand"] = 1.0.into();
    let text = v
        .to_string()
        .replacen("\"abstand\":1.0", "\"abstand\":1e999", 1);
    assert!(text.contains("1e999"));
    assert!(decode_version(&text, "x.json").is_err());
}

#[test]
fn too_many_sections_are_rejected_before_decoding() {
    let mut v = one_section_value();
    let list: Vec<serde_json::Value> = (1..=10_001).map(|i| section_json(i, false)).collect();
    v["materialien"]["querschnitte"] = list.into();
    let e = load_err(&v).to_string();
    assert!(e.contains("Querschnittanalysen"), "{e}");
}

#[test]
fn older_program_message() {
    let mut v = one_section_value();
    v["format"] = 38.into();
    assert!(load_err(&v).to_string().contains("38"));
}
