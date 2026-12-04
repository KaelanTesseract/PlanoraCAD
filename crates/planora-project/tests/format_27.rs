//! Dateiformat 27 (Erscheinungsbild, Spec §9; Ruling R4: 26 ist von den Plug-ins belegt):
//! Körper- und Flächen-Überschreibungen, Kopien der Erscheinungsbilder, eigene Farben und
//! abweichende Farbe/Glanz einer Material-Kopie. Nur solche Dokumente werden mit Format 27
//! geschrieben; alle anderen bleiben bytegleich im alten Format.

use planora_drawing::BodyKey;
use planora_feature::*;
use planora_kernel::{Face, Id};
use planora_material::{Gloss, Material, MaterialGroup, builtin, builtin_appearance};
use planora_math::{DVec3, Tolerance};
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

/// Zwei Quader; ihre Feature-Kennungen und Körperschlüssel.
fn document() -> (Document, Vec<FeatureId>, Vec<BodyKey>) {
    let mut d = Document::new();
    let mut ids = vec![];
    for n in ["A", "B"] {
        ids.push(
            d.add_feature(
                n,
                FeatureKind::Box {
                    size: DVec3::new(40.0, 20.0, 10.0),
                    origin: DVec3::ZERO,
                },
            )
            .unwrap(),
        );
    }
    let keys = ids
        .iter()
        .map(|f| BodyKey {
            feature: f.0,
            index: 0,
        })
        .collect();
    (d, ids, keys)
}

/// Erste Fläche des Quaders `f` mit ihrer stabilen Marke.
fn face(d: &Document, f: FeatureId) -> (Id<Face>, FaceRef) {
    let s = d
        .body(BodyRef {
            feature: f,
            index: 0,
        })
        .unwrap();
    let (id, _) = s.faces.iter().next().unwrap();
    (
        id,
        FaceRef::from_face(s, id, &Tolerance::default()).unwrap(),
    )
}

/// Ein Dokument mit allen Arten von Erscheinungsbild-Daten.
fn full() -> (Document, Vec<FeatureId>, Vec<BodyKey>) {
    let (mut d, ids, keys) = document();
    let red = builtin_appearance("paint-red").unwrap().clone();
    d.assign_appearance(&[keys[0]], &red);
    let (_, r) = face(&d, ids[1]);
    let own = d.add_custom_appearance("Meine Farbe".into(), [12, 34, 56], Gloss::Glossy);
    let own = d
        .appearances()
        .in_design
        .iter()
        .find(|a| a.id == own)
        .unwrap()
        .clone();
    d.assign_face_appearance(&[(keys[1], r)], &own);
    // Ersetzen an einer Bibliotheks-Kopie: sie weicht danach von der Bibliothek ab.
    d.replace_appearance("paint-red", builtin_appearance("paint-green").unwrap());
    (d, ids, keys)
}

#[test]
fn format_version_is_27() {
    assert_eq!(FORMAT_VERSION, 28);
}

#[test]
fn roundtrip() {
    let (d, ids, keys) = full();
    let s = d.snapshot();
    assert_eq!(required_format(&s), 27);
    let text = encode_version(&s).unwrap();
    assert_eq!(format_of(&text), 27);
    let v = value(&text);
    assert!(v["erscheinungsbilder"]["entwurf"].is_array());
    let back = decode_version(&text, "x.json").unwrap();
    assert_eq!(back.appearances, s.appearances);
    assert_eq!(back.materials, s.materials);
    // Ein zweites Schreiben ist bytegleich.
    assert_eq!(encode_version(&back).unwrap(), text);
    let loaded = Document::from_snapshot(back, 0.05).unwrap();
    let body = loaded.body_appearance(keys[0]).unwrap();
    assert_eq!(body.id, "paint-red");
    assert_eq!(body.color, builtin_appearance("paint-green").unwrap().color);
    let (fid, _) = face(&loaded, ids[1]);
    let f = loaded.face_appearance(keys[1], fid).unwrap();
    assert_eq!(
        (f.name.as_str(), f.color, f.gloss),
        ("Meine Farbe", [12, 34, 56], Gloss::Glossy)
    );
    // Bibliotheks-Kopien stehen ohne Namen in der Datei (er kommt aus der Sprache).
    let entwurf = v["erscheinungsbilder"]["entwurf"].as_array().unwrap();
    let red = entwurf
        .iter()
        .find(|e| e["kennung"] == "paint-red")
        .unwrap();
    assert!(red.get("name").is_none());
    // Material-Einträge als Überschreibung: keine eigene Kopie, die Kennung reicht.
    let (mut d, _, keys) = document();
    let steel = builtin("steel").unwrap().clone();
    d.assign_material(&[keys[0]], &steel);
    d.assign_appearance(&[keys[1]], &steel.appearance());
    let text = encode_version(&d.snapshot()).unwrap();
    assert_eq!(format_of(&text), 27);
    let loaded = Document::from_snapshot(decode_version(&text, "x.json").unwrap(), 0.05).unwrap();
    assert_eq!(loaded.body_appearance(keys[1]).unwrap().id, "mat:steel");
}

/// Jede vorhandene Testdatei lädt ohne Erscheinungsbild und wird bytegleich geschrieben.
#[test]
fn old_files_bytewise() {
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
            assert!(snap.appearances.is_default(), "{name}");
            let back = encode_version(&snap).unwrap();
            assert_eq!(back, text, "{name}");
            assert!(format_of(&back) < 27, "{name}");
            assert!(!back.contains("erscheinungsbilder"), "{name}");
            assert!(!back.contains("\"farbe\""), "{name}");
            seen += 1;
        }
    }
    assert!(seen >= 17, "{seen}");
}

#[test]
fn material_only_stays_25() {
    let (mut d, _, keys) = document();
    d.assign_material(&[keys[0]], builtin("steel").unwrap());
    let user = Material {
        id: "user-1".into(),
        name: "Eigen".into(),
        group: MaterialGroup::Custom,
        density: 1234.0,
        source: None,
        color: planora_material::DEFAULT_COLOR,
        gloss: planora_material::DEFAULT_GLOSS,
    };
    d.assign_material(&[keys[1]], &user);
    let s = d.snapshot();
    assert_eq!(required_format(&s), 25);
    let text = encode_version(&s).unwrap();
    assert_eq!(format_of(&text), 25);
    assert!(!text.contains("erscheinungsbilder"));
    assert!(!text.contains("\"farbe\"") && !text.contains("\"glanz\""));
    // Eine Kopie, die wieder auf den Bibliothekswert gesetzt wird, bleibt 25.
    let lib = builtin("steel").unwrap();
    d.set_design_material_look("steel", [1, 2, 3], Gloss::Matte);
    assert_eq!(required_format(&d.snapshot()), 27);
    d.set_design_material_look("steel", lib.color, lib.gloss);
    assert_eq!(required_format(&d.snapshot()), 25);
}

#[test]
fn changed_material_look_requires_27() {
    let (mut d, _, keys) = document();
    let steel = builtin("steel").unwrap().clone();
    d.assign_material(&keys, &steel);
    d.replace_appearance("mat:steel", builtin_appearance("metal-gold").unwrap());
    let s = d.snapshot();
    assert_eq!(required_format(&s), 27);
    let text = encode_version(&s).unwrap();
    assert_eq!(format_of(&text), 27);
    let gold = builtin_appearance("metal-gold").unwrap();
    let entry = &value(&text)["materialien"]["entwurf"][0];
    assert_eq!(entry["farbe"], planora_material::format_color(gold.color));
    // Nur das Material weicht ab: kein Abschnitt „erscheinungsbilder“.
    assert!(!text.contains("erscheinungsbilder"));
    let back = decode_version(&text, "x.json").unwrap();
    assert_eq!(back.materials, s.materials);
    let loaded = Document::from_snapshot(back, 0.05).unwrap();
    let m = loaded.body_material(keys[1]).unwrap();
    assert_eq!(
        (m.color, m.gloss, m.density),
        (gold.color, gold.gloss, steel.density)
    );
    // Ein eigenes Material mit eigener Farbe (nicht Grau/Seidig) braucht ebenfalls 27.
    let (mut d, _, keys) = document();
    let user = Material {
        id: "user-9".into(),
        name: "Rot".into(),
        group: MaterialGroup::Custom,
        density: 900.0,
        source: None,
        color: [200, 0, 0],
        gloss: Gloss::Satin,
    };
    d.assign_material(&[keys[0]], &user);
    let text = encode_version(&d.snapshot()).unwrap();
    assert_eq!(format_of(&text), 27);
    let back = decode_version(&text, "x.json").unwrap();
    assert_eq!(back.materials.in_design[0].color, [200, 0, 0]);
    assert_eq!(back.materials.in_design[0].gloss, Gloss::Satin);
}

#[test]
fn bad_data_is_corrupt_not_a_panic() {
    let (d, _, _) = full();
    let good = value(&encode_version(&d.snapshot()).unwrap());
    let corrupt =
        |v: &serde_json::Value| assert!(matches!(load_err(v), ProjectError::Corrupt { .. }), "{v}");
    // Ungültige Farbe.
    let mut v = good.clone();
    v["erscheinungsbilder"]["entwurf"][0]["farbe"] = "rot".into();
    corrupt(&v);
    // Unbekannte Glanzstufe.
    let mut v = good.clone();
    v["erscheinungsbilder"]["entwurf"][0]["glanz"] = "spiegelnd".into();
    corrupt(&v);
    // Ungültiger Körper (Index über u32).
    let mut v = good.clone();
    v["erscheinungsbilder"]["koerper"][0]["koerper"] = serde_json::json!([1, u64::MAX]);
    corrupt(&v);
    // Ein Körper zweimal.
    let mut v = good.clone();
    let first = v["erscheinungsbilder"]["koerper"][0].clone();
    v["erscheinungsbilder"]["koerper"]
        .as_array_mut()
        .unwrap()
        .push(first);
    corrupt(&v);
    // Ungültige Materialfarbe.
    let (mut m, _, keys) = document();
    m.assign_material(&keys, builtin("steel").unwrap());
    m.set_design_material_look("steel", [9, 9, 9], Gloss::Matte);
    let mut v = value(&encode_version(&m.snapshot()).unwrap());
    v["materialien"]["entwurf"][0]["farbe"] = "#12345".into();
    corrupt(&v);
    // Zu viele Einträge: schon beim Lesen begrenzt.
    let mut v = good.clone();
    let e = v["erscheinungsbilder"]["entwurf"][0].clone();
    v["erscheinungsbilder"]["entwurf"] = serde_json::Value::Array(vec![e; 1_001]);
    assert!(decode_version(&v.to_string(), "x.json").is_err());
    // Erscheinungsbild-Daten in einer älteren Datei.
    let mut v = good.clone();
    v["format"] = 26.into();
    corrupt(&v);
    // Eine unbekannte Kennung: Fehler beim Bauen, kein Panic.
    let mut v = good.clone();
    v["erscheinungsbilder"]["koerper"][0]["erscheinungsbild"] = "gibt-es-nicht".into();
    let snap = decode_version(&v.to_string(), "x.json").unwrap();
    assert!(Document::from_snapshot(snap, 0.05).is_err());
    // Neuere Datei.
    let mut v = good.clone();
    v["format"] = 29.into();
    assert!(decode_version(&v.to_string(), "x.json").is_err());
}

#[test]
fn unknown_fields_tolerated() {
    let (d, _, _) = full();
    let s = d.snapshot();
    let mut v = value(&encode_version(&s).unwrap());
    v["erscheinungsbilder"]["kuenftig"] = "x".into();
    v["erscheinungsbilder"]["entwurf"][0]["kuenftig"] = 1.into();
    v["erscheinungsbilder"]["koerper"][0]["kuenftig"] = true.into();
    v["erscheinungsbilder"]["flaechen"][0]["kuenftig"] = "y".into();
    let back = decode_version(&v.to_string(), "x.json").unwrap();
    assert_eq!(back.appearances, s.appearances);
}

/// Befund R1-1: Material nur noch über `mat:<id>` benutzt → bleibt in der Datei, lädt wieder.
#[test]
fn material_kept_for_appearance_reference_survives_file() {
    let (mut d, _, keys) = document();
    let own = Material {
        id: "user-1".into(),
        name: "Harz".into(),
        group: MaterialGroup::Custom,
        density: 1100.0,
        source: None,
        color: [10, 20, 30],
        gloss: Gloss::Matte,
    };
    d.assign_material(&[keys[0]], &own);
    d.assign_appearance(&[keys[1]], &own.appearance());
    d.remove_material(&[keys[0]]);
    assert!(!d.remove_unused_design_material("user-1"));
    let text = encode_version(&d.snapshot()).unwrap();
    let loaded = Document::from_snapshot(decode_version(&text, "x.json").unwrap(), 0.05).unwrap();
    let a = loaded.body_appearance(keys[1]).unwrap();
    assert_eq!((a.id.as_str(), a.color), ("mat:user-1", [10, 20, 30]));
}
