//! Dateiformat 25 (Material 10b, Aufgabe 3): Material je Körper, Standardmaterial, Kopien im
//! Entwurf und Schwerpunkt-Analysen. Nur ein Dokument mit solchen Daten wird mit Format 25
//! geschrieben; alle anderen bleiben bytegleich im alten Format.

use planora_drawing::BodyKey;
use planora_feature::*;
use planora_material::{Material, MaterialGroup, builtin};
use planora_math::DVec3;
use planora_project::{
    FORMAT_VERSION, ProjectError, decode_version, encode_version, required_format,
};

fn format_of(text: &str) -> u64 {
    let v: serde_json::Value = serde_json::from_str(text).unwrap();
    v["format"].as_u64().unwrap()
}

fn lib(id: &str) -> Material {
    builtin(id).unwrap().clone()
}

fn user(id: &str, name: &str, density: f64) -> Material {
    Material {
        id: id.into(),
        name: name.into(),
        group: MaterialGroup::Custom,
        density,
        source: None,
        color: planora_material::DEFAULT_COLOR,
        gloss: planora_material::DEFAULT_GLOSS,
    }
}

/// Zwei Quader; die Schlüssel ihrer Körper.
fn document() -> (Document, Vec<BodyKey>) {
    let mut d = Document::new();
    let mut keys = vec![];
    for n in ["A", "B"] {
        let f = d
            .add_feature(
                n,
                FeatureKind::Box {
                    size: DVec3::new(40.0, 20.0, 10.0),
                    origin: DVec3::ZERO,
                },
            )
            .unwrap();
        keys.push(BodyKey {
            feature: f.0,
            index: 0,
        });
    }
    (d, keys)
}

fn value(text: &str) -> serde_json::Value {
    serde_json::from_str(text).unwrap()
}

fn load_err(v: &serde_json::Value) -> ProjectError {
    decode_version(&v.to_string(), "x.json").unwrap_err()
}

#[test]
fn format_version_is_27() {
    assert_eq!(FORMAT_VERSION, 27);
}

/// Jede vorhandene Testdatei (Format <= 24) lädt ohne Material (kein Eintrag heißt kein
/// Material) und wird bytegleich wieder geschrieben.
#[test]
fn old_files_stay_bytewise() {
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
            assert!(snap.materials.is_default(), "{name}");
            let back = encode_version(&snap).unwrap();
            assert_eq!(back, text, "{name}");
            assert!(format_of(&back) <= 24, "{name}");
            assert!(!back.contains("\"materialien\""), "{name}");
            seen += 1;
        }
    }
    assert!(seen >= 17, "{seen}");
}

#[test]
fn steel_default_is_saved_when_set() {
    let (mut d, keys) = document();
    let plain = encode_version(&d.snapshot()).unwrap();
    // Ohne Material bleibt das Dokument im alten Format.
    assert!(required_format(&d.snapshot()) <= 24);
    assert!(!plain.contains("materialien"));
    // Bewusst gesetztes Stahl ist jetzt ein Eintrag (Spec §6): Format 25 mit Standard „steel“.
    d.set_default_material(&lib("steel"));
    let s = d.snapshot();
    assert_eq!(required_format(&s), 25);
    let text = encode_version(&s).unwrap();
    assert_eq!(format_of(&text), 25);
    assert_eq!(value(&text)["materialien"]["standard"], "steel");
    let back = decode_version(&text, "x.json").unwrap();
    assert_eq!(back.materials, s.materials);
    let loaded = Document::from_snapshot(back, 0.05).unwrap();
    assert_eq!(loaded.default_material().unwrap().id, "steel");
    assert_eq!(loaded.body_material(keys[1]).unwrap().id, "steel");
    // Nach „Standardmaterial entfernen“ bleibt nur die (unbenutzte) Kopie im Entwurf: auch sie
    // wird gespeichert, ohne Standard.
    d.clear_default_material();
    let text = encode_version(&d.snapshot()).unwrap();
    assert_eq!(format_of(&text), 25);
    assert!(value(&text)["materialien"].get("standard").is_none());
}

#[test]
fn format25_unassigned_bodies_have_no_material() {
    // Eine Format-25-Datei (10b) mit Zuweisung an A, ohne Standard: B war dort still Stahl und
    // hat jetzt kein Material (Spec §6, bewusst hingenommen).
    let (mut d, keys) = document();
    d.assign_material(&[keys[0]], &lib("pla"));
    let mut v = value(&encode_version(&d.snapshot()).unwrap());
    assert_eq!(v["format"], 25);
    v["materialien"].as_object_mut().unwrap().remove("standard");
    let snap = decode_version(&v.to_string(), "x.json").unwrap();
    assert_eq!(
        snap.materials.default, None,
        "fehlender Standard heißt keiner"
    );
    let loaded = Document::from_snapshot(snap, 0.05).unwrap();
    assert_eq!(loaded.body_material(keys[0]).unwrap().id, "pla");
    assert_eq!(loaded.body_material(keys[1]), None);
    assert_eq!(loaded.default_material(), None);
    // Ein Standard „steel“ in der Datei bleibt Stahl.
    v["materialien"]["standard"] = serde_json::json!("steel");
    let snap = decode_version(&v.to_string(), "x.json").unwrap();
    let loaded = Document::from_snapshot(snap, 0.05).unwrap();
    assert_eq!(loaded.body_material(keys[1]).unwrap().id, "steel");
}

#[test]
fn assignment_requires_25() {
    let (mut d, keys) = document();
    d.assign_material(&[keys[0]], &lib("steel"));
    let s = d.snapshot();
    assert_eq!(required_format(&s), 25, "auch eine Zuweisung von Stahl");
    let text = encode_version(&s).unwrap();
    assert_eq!(format_of(&text), 25);
    assert_eq!(
        decode_version(&text, "x.json").unwrap().materials,
        s.materials
    );
}

#[test]
fn default_pla_requires_25() {
    let (mut d, keys) = document();
    d.init_default_material(&lib("pla"));
    let s = d.snapshot();
    assert_eq!(required_format(&s), 25);
    let text = encode_version(&s).unwrap();
    assert_eq!(format_of(&text), 25);
    let loaded = Document::from_snapshot(decode_version(&text, "x.json").unwrap(), 0.05).unwrap();
    assert_eq!(loaded.default_material().unwrap().id, "pla");
    assert_eq!(loaded.body_material(keys[1]).unwrap().id, "pla");
}

#[test]
fn analyses_require_25() {
    let (d, keys) = document();
    let mut s = d.snapshot();
    s.materials.analyses.push(CenterOfMassAnalysis {
        id: 1,
        name: "Analyse 1".into(),
        bodies: vec![keys[0], keys[1]],
        visible: false,
    });
    s.materials.next_analysis = 2;
    assert_eq!(required_format(&s), 25);
    let text = encode_version(&s).unwrap();
    assert_eq!(
        decode_version(&text, "x.json").unwrap().materials,
        s.materials
    );
    // Auch ein vergebener Zähler ohne Analyse (alle gelöscht) bleibt erhalten.
    s.materials.analyses.clear();
    assert_eq!(required_format(&s), 25);
    let text = encode_version(&s).unwrap();
    assert_eq!(
        decode_version(&text, "x.json")
            .unwrap()
            .materials
            .next_analysis,
        2
    );
}

/// Eine Analyse allein (kein Material, kein Standard) verlangt Format 25; ohne Analyse bleibt das
/// Dokument im alten Format (Task 6, über die Setter des Dokuments).
#[test]
fn analysis_alone_requires_25() {
    let (mut d, keys) = document();
    assert_ne!(required_format(&d.snapshot()), 25);
    let id = d.add_center_of_mass(vec![keys[0], keys[1]]);
    assert_eq!(id, 1);
    let s = d.snapshot();
    assert!(s.materials.assigned.is_empty() && s.materials.default.is_none());
    assert_eq!(required_format(&s), 25);
    let text = encode_version(&s).unwrap();
    assert_eq!(format_of(&text), 25);
    // Alle Analysen gelöscht: der vergebene Zähler hält das Format 25 (Kennung nie wieder).
    d.delete_analysis(id);
    assert_eq!(required_format(&d.snapshot()), 25);
}

/// Speichern und Laden erhalten Name, Körper, Auge und den Zähler; die nächste Analyse bekommt
/// eine neue Kennung und den nächsten Namen.
#[test]
fn center_of_mass_roundtrip_keeps_name_bodies_eye_and_counter() {
    let (mut d, keys) = document();
    let a = d.add_center_of_mass(vec![keys[0]]);
    let b = d.add_center_of_mass(vec![keys[0], keys[1], keys[1]]);
    assert_eq!((a, b), (1, 2));
    d.rename_analysis(a, "Mein Punkt".into());
    d.set_analysis_visible(b, false);
    d.edit_center_of_mass(a, vec![keys[1]]);
    let analyses = &d.materials().analyses;
    assert_eq!(analyses[0].name, "Mein Punkt");
    assert_eq!(analyses[1].name, "Schwerpunkt2");
    assert_eq!(analyses[1].bodies, vec![keys[0], keys[1]], "ohne Doppelte");
    let text = encode_version(&d.snapshot()).unwrap();
    let back = decode_version(&text, "x.json").unwrap();
    assert_eq!(back.materials, d.snapshot().materials);
    assert_eq!(
        encode_version(&back).unwrap(),
        text,
        "zweiter Lauf bytegleich"
    );
    let mut loaded = Document::from_snapshot(back, 0.05).unwrap();
    assert_eq!(loaded.materials().analyses[0].bodies, vec![keys[1]]);
    assert!(!loaded.materials().analyses[1].visible);
    // Gelöscht und neu: Kennung 3, nicht wieder 2.
    loaded.delete_analysis(2);
    assert_eq!(loaded.add_center_of_mass(vec![keys[0]]), 3);
    assert_eq!(loaded.materials().analyses[1].name, "Schwerpunkt3");
}

/// Jede Änderung ist genau ein Schritt (ein Zählerstand mehr), eine Nichtänderung keiner.
#[test]
fn analysis_setters_count_one_step_each() {
    let (mut d, keys) = document();
    let n0 = d.edit_count();
    let m0 = d.model_edit_count();
    let id = d.add_center_of_mass(vec![keys[0]]);
    assert_eq!(d.edit_count(), n0 + 1);
    d.edit_center_of_mass(id, vec![keys[0]]);
    d.rename_analysis(id, "  ".into());
    d.set_analysis_visible(id, true);
    d.delete_analysis(99);
    d.set_all_analyses_visible(true);
    assert_eq!(d.edit_count(), n0 + 1, "nichts geändert");
    d.set_analysis_visible(id, false);
    d.rename_analysis(id, "X".into());
    d.edit_center_of_mass(id, vec![]);
    d.delete_analysis(id);
    assert_eq!(d.edit_count(), n0 + 5);
    assert_eq!(d.model_edit_count(), m0, "kein Neuaufbau");
}

#[test]
fn roundtrip_materials_and_default() {
    let (mut d, keys) = document();
    d.set_default_material(&lib("petg"));
    d.assign_material(&[keys[0]], &user("user-fremd-1", "Eigenes Harz", 1180.5));
    d.assign_material(&[keys[1]], &lib("oak"));
    d.edit_design_material("user-fremd-1", "Eigenes Harz B".into(), 1190.25);
    let mut s = d.snapshot();
    s.materials.analyses.push(CenterOfMassAnalysis {
        id: 3,
        name: "Schwerpunkt".into(),
        bodies: vec![keys[1]],
        visible: true,
    });
    s.materials.next_analysis = 4;
    let text = encode_version(&s).unwrap();
    assert_eq!(format_of(&text), 25);
    // Bibliotheksmaterial: Kennung und Dichte, kein Name.
    let v = value(&text);
    let entwurf = v["materialien"]["entwurf"].as_array().unwrap();
    let oak = entwurf.iter().find(|m| m["kennung"] == "oak").unwrap();
    assert!(oak.get("name").is_none());
    assert_eq!(oak["dichte"], lib("oak").density);
    let own = entwurf
        .iter()
        .find(|m| m["kennung"] == "user-fremd-1")
        .unwrap();
    assert_eq!(own["name"], "Eigenes Harz B");
    let back = decode_version(&text, "x.json").unwrap();
    assert_eq!(back.materials, s.materials);
    // Zweiter Durchlauf ist bytegleich.
    assert_eq!(encode_version(&back).unwrap(), text);
    // Und das Dokument rechnet damit.
    let loaded = Document::from_snapshot(back, 0.05).unwrap();
    assert_eq!(loaded.body_material(keys[0]).unwrap().density, 1190.25);
    assert_eq!(loaded.body_material(keys[1]).unwrap().id, "oak");
    assert_eq!(loaded.default_material().unwrap().id, "petg");
}

#[test]
fn library_density_in_file_wins_over_library() {
    // Die Kopie im Dokument gilt, auch wenn die Bibliothek dieses Programms einen anderen Wert hat.
    let (mut d, keys) = document();
    d.assign_material(&[keys[0]], &lib("pla"));
    let text = encode_version(&d.snapshot()).unwrap();
    let mut v = value(&text);
    v["materialien"]["entwurf"][0]["dichte"] = serde_json::json!(999.0);
    let snap = decode_version(&v.to_string(), "x.json").unwrap();
    let loaded = Document::from_snapshot(snap, 0.05).unwrap();
    assert_eq!(loaded.body_material(keys[0]).unwrap().density, 999.0);
    assert_eq!(
        loaded.body_material(keys[0]).unwrap().display_name(),
        lib("pla").display_name()
    );
}

#[test]
fn unknown_fields_tolerated() {
    let (mut d, keys) = document();
    d.assign_material(&[keys[0]], &user("user-z", "Z", 1000.0));
    let mut v = value(&encode_version(&d.snapshot()).unwrap());
    v["materialien"]["zukunft"] = serde_json::json!({"x": 1});
    v["materialien"]["entwurf"][0]["farbe"] = serde_json::json!("rot");
    v["materialien"]["zuweisungen"][0]["extra"] = serde_json::json!(true);
    let snap = decode_version(&v.to_string(), "x.json").unwrap();
    assert_eq!(snap.materials, d.snapshot().materials);
    // Ein unbekanntes Material ohne Namen zeigt seine Kennung.
    let mut v = value(&encode_version(&d.snapshot()).unwrap());
    v["materialien"]["entwurf"][0]
        .as_object_mut()
        .unwrap()
        .remove("name");
    let snap = decode_version(&v.to_string(), "x.json").unwrap();
    assert_eq!(snap.materials.in_design[0].name, "user-z");
    // Ein leerer Name gilt wie ein fehlender.
    for empty in ["", "   "] {
        let mut v = value(&encode_version(&d.snapshot()).unwrap());
        v["materialien"]["entwurf"][0]["name"] = serde_json::json!(empty);
        let snap = decode_version(&v.to_string(), "x.json").unwrap();
        assert_eq!(snap.materials.in_design[0].name, "user-z", "{empty:?}");
    }
}

#[test]
fn material_in_old_format_is_corrupt() {
    let (mut d, keys) = document();
    d.assign_material(&[keys[0]], &lib("pla"));
    let mut v = value(&encode_version(&d.snapshot()).unwrap());
    v["format"] = serde_json::json!(24);
    let msg = load_err(&v).to_string();
    assert!(msg.contains("25"), "{msg}");
}

#[test]
fn bad_data_is_corrupt_not_a_panic() {
    let (mut d, keys) = document();
    d.assign_material(&[keys[0]], &user("user-z", "Z", 1000.0));
    let base = value(&encode_version(&d.snapshot()).unwrap());
    // Körper doppelt zugewiesen.
    let mut v = base.clone();
    let z = v["materialien"]["zuweisungen"][0].clone();
    v["materialien"]["zuweisungen"]
        .as_array_mut()
        .unwrap()
        .push(z);
    load_err(&v);
    // Körperindex außerhalb von u32.
    let mut v = base.clone();
    v["materialien"]["zuweisungen"][0]["koerper"] = serde_json::json!([1, 5_000_000_000u64]);
    load_err(&v);
    // Dichte null (nicht endlich) im Text: serde_json liest `null` nicht als Zahl.
    let mut v = base.clone();
    v["materialien"]["entwurf"][0]["dichte"] = serde_json::Value::Null;
    load_err(&v);
    // Analysekennung u32::MAX: Zähler würde überlaufen, Datei gilt als beschädigt.
    let mut v = base.clone();
    v["materialien"]["analysen"] = serde_json::json!([
        {"kennung": 4294967295u64, "name": "A", "koerper": []}
    ]);
    load_err(&v);
    // Pflichtfelder fehlen: Kennung (Material, Analyse), Körper und Material einer Zuweisung.
    let analysis = serde_json::json!([{"kennung": 1, "name": "A", "koerper": [[1, 0]]}]);
    let mut with_analysis = base.clone();
    with_analysis["materialien"]["analysen"] = analysis;
    for (list, field, from) in [
        ("entwurf", "kennung", &base),
        ("zuweisungen", "koerper", &base),
        ("zuweisungen", "material", &base),
        ("analysen", "kennung", &with_analysis),
    ] {
        let mut v = from.clone();
        assert!(
            v["materialien"][list][0]
                .as_object_mut()
                .unwrap()
                .remove(field)
                .is_some(),
            "{list}.{field}"
        );
        assert!(
            matches!(load_err(&v), ProjectError::Corrupt { .. }),
            "{list}.{field} fehlt: beschädigt"
        );
    }
    // Analysekennung 0 vergibt das Programm nie: beschädigt.
    let mut v = base.clone();
    v["materialien"]["analysen"] = serde_json::json!([{"kennung": 0, "name": "A", "koerper": []}]);
    assert!(matches!(load_err(&v), ProjectError::Corrupt { .. }));
    // Zu viele Körper in einer Analyse: schon beim Lesen begrenzt.
    let mut v = base.clone();
    let many = vec![serde_json::json!([1, 0]); MAX_ANALYSIS_BODIES + 1];
    v["materialien"]["analysen"] =
        serde_json::json!([{"kennung": 1, "name": "A", "koerper": many}]);
    assert!(matches!(load_err(&v), ProjectError::Corrupt { .. }));
    // Verweis auf ein unbekanntes Material: Datei lädt, das Dokument aufbauen schlägt sauber fehl.
    let mut v = base;
    v["materialien"]["zuweisungen"][0]["material"] = serde_json::json!("user-weg");
    let snap = decode_version(&v.to_string(), "x.json").unwrap();
    assert!(Document::from_snapshot(snap, 0.05).is_err());
}
