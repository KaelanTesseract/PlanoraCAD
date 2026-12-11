//! Abschnitt `materials` der Konfiguration (Fenster „Physisches Material“, 10b): Vorgaben,
//! Rundlauf, nachsichtiges Lesen, nichts geschrieben im Grundzustand.

use planora_material::{Accuracy, MaterialGroup};
use planora_project::config::{Config, CustomMaterial, MaterialConfig};
use std::path::PathBuf;

fn temp_file(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!(
        "planora-cfg-material-{}-{name}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d.join("config.json")
}

fn cleanup(p: &std::path::Path) {
    let _ = std::fs::remove_dir_all(p.parent().unwrap());
}

#[test]
fn old_file_without_materials_gets_defaults() {
    let p = temp_file("alt");
    std::fs::write(&p, r#"{ "root": "D:/P" }"#).unwrap();
    let c = Config::load_from(&p);
    assert_eq!(c.materials, MaterialConfig::legacy());
    assert!(c.materials.custom.is_empty());
    assert_eq!(c.materials.default, None, "ab Werk kein Material");
    assert_eq!(c.materials.accuracy, "high");
    assert_eq!(c.materials.accuracy(), Accuracy::High);
    assert_eq!(c.materials.default_material(), None);
    cleanup(&p);
}

#[test]
fn new_config_is_written_with_its_accuracy_and_reads_back() {
    // Eine neue Konfiguration beginnt mit „Niedrig“; das muss in der Datei stehen, sonst läse
    // sie sich als „Hoch“.
    let p = temp_file("leer");
    Config::update_at(&p, |c| c.root = Some(PathBuf::from("D:/P"))).unwrap();
    let text = std::fs::read_to_string(&p).unwrap();
    assert!(text.contains("\"accuracy\": \"low\""), "{text}");
    assert_eq!(Config::load_from(&p).materials.accuracy(), Accuracy::Low);
    cleanup(&p);
}

#[test]
fn new_config_defaults_to_low_accuracy() {
    assert_eq!(Config::default().materials.accuracy(), Accuracy::Low);
    assert_eq!(MaterialConfig::default().accuracy(), Accuracy::Low);
}

#[test]
fn existing_config_without_accuracy_reads_as_high() {
    let p = temp_file("ohne-genauigkeit");
    std::fs::write(&p, r#"{"language":"de"}"#).unwrap();
    assert_eq!(Config::load_from(&p).materials.accuracy(), Accuracy::High);
    std::fs::write(&p, r#"{"materials":{"default":"pla"}}"#).unwrap();
    assert_eq!(Config::load_from(&p).materials.accuracy(), Accuracy::High);
    cleanup(&p);
}

#[test]
fn unreadable_existing_config_reads_as_high() {
    // Eine vorhandene, aber kaputte Datei stammt meist aus einer älteren Fassung: Hoch wie
    // jede vorhandene Datei ohne Angabe, sonst alles Vorgabe. Fehlt die Datei: Niedrig.
    let p = temp_file("unlesbar");
    std::fs::write(&p, "{ kein json").unwrap();
    let c = Config::load_from(&p);
    assert_eq!(c.materials, MaterialConfig::legacy());
    assert_eq!(c.materials.accuracy(), Accuracy::High);
    assert_eq!(c.root, None);
    assert_eq!(
        Config::load_from(&p.with_file_name("fehlt.json"))
            .materials
            .accuracy(),
        Accuracy::Low
    );
    cleanup(&p);
}

#[test]
fn pin_writes_high_once() {
    let p = temp_file("pin");
    std::fs::write(&p, r#"{"language":"de"}"#).unwrap();
    assert!(Config::pin_legacy_accuracy_at(&p).unwrap());
    let first = std::fs::read(&p).unwrap();
    let text = String::from_utf8(first.clone()).unwrap();
    assert!(text.contains("\"accuracy\": \"high\""), "{text}");
    assert!(text.contains("\"de\""), "{text}");
    assert!(!Config::pin_legacy_accuracy_at(&p).unwrap());
    assert_eq!(
        std::fs::read(&p).unwrap(),
        first,
        "second call leaves the file alone"
    );
    assert_eq!(Config::load_from(&p).materials.accuracy(), Accuracy::High);
    cleanup(&p);
}

#[test]
fn pin_keeps_a_chosen_accuracy() {
    let p = temp_file("pin-low");
    let text = r#"{"materials":{"accuracy":"low"}}"#;
    std::fs::write(&p, text).unwrap();
    assert!(!Config::pin_legacy_accuracy_at(&p).unwrap());
    assert_eq!(std::fs::read_to_string(&p).unwrap(), text);
    // Ein ungültiger Wert zählt als fehlend und wird auf „high“ festgehalten.
    std::fs::write(&p, r#"{"materials":{"accuracy":"ultra"}}"#).unwrap();
    assert!(Config::pin_legacy_accuracy_at(&p).unwrap());
    assert_eq!(Config::load_from(&p).materials.accuracy(), Accuracy::High);
    cleanup(&p);
}

#[test]
fn pinning_does_not_create_a_missing_file() {
    let p = temp_file("pin-fehlt");
    assert!(!Config::pin_legacy_accuracy_at(&p).unwrap());
    assert!(!p.exists());
    cleanup(&p);
}

#[test]
fn readonly_config_without_accuracy_still_reads_high() {
    let p = temp_file("pin-readonly");
    let text = r#"{"language":"de"}"#;
    std::fs::write(&p, text).unwrap();
    let mut perm = std::fs::metadata(&p).unwrap().permissions();
    perm.set_readonly(true);
    std::fs::set_permissions(&p, perm.clone()).unwrap();
    assert!(Config::pin_legacy_accuracy_at(&p).is_err());
    assert_eq!(Config::load_from(&p).materials.accuracy(), Accuracy::High);
    assert_eq!(std::fs::read_to_string(&p).unwrap(), text);
    #[allow(clippy::permissions_set_readonly_false)]
    perm.set_readonly(false);
    std::fs::set_permissions(&p, perm).unwrap();
    cleanup(&p);
}

#[test]
fn materials_survive_the_round_trip() {
    let p = temp_file("rundlauf");
    Config::update_at(&p, |c| {
        c.materials.custom.push(CustomMaterial {
            id: "user-abc".into(),
            name: "Mein PLA".into(),
            density: 1250.0,
            color: [0x12, 0x34, 0x56],
            gloss: planora_material::Gloss::Matte,
        });
        c.materials.default = Some("user-abc".into());
        c.materials.accuracy = "very_high".into();
    })
    .unwrap();
    let c = Config::load_from(&p);
    assert_eq!(c.materials.custom.len(), 1);
    assert_eq!(c.materials.custom[0].name, "Mein PLA");
    assert_eq!(c.materials.custom[0].density, 1250.0);
    assert_eq!(c.materials.custom[0].color, [0x12, 0x34, 0x56]);
    assert_eq!(c.materials.custom[0].gloss, planora_material::Gloss::Matte);
    assert_eq!(c.materials.accuracy(), Accuracy::VeryHigh);
    let m = c.materials.default_material().unwrap();
    assert_eq!(m.id, "user-abc");
    assert_eq!(m.group, MaterialGroup::Custom);
    assert_eq!(m.name, "Mein PLA");
    let all = c.materials.custom_materials();
    assert_eq!(all[0].density, 1250.0);
    cleanup(&p);
}

#[test]
fn broken_entries_fall_back_one_by_one() {
    let p = temp_file("kaputt");
    std::fs::write(
        &p,
        r#"{ "root": "D:/P", "materials": {
            "custom": [
                { "id": "user-1", "name": "Gut", "density": 900 },
                { "id": "user-2", "name": "", "density": 900 },
                { "id": "user-3", "name": "Negativ", "density": -1 },
                { "id": "steel", "name": "Falsche Kennung", "density": 900 },
                { "id": "user-1", "name": "Doppelt", "density": 900 },
                "Unsinn"
            ],
            "default": 7,
            "accuracy": "ultra"
        } }"#,
    )
    .unwrap();
    let c = Config::load_from(&p);
    assert_eq!(c.root, Some(PathBuf::from("D:/P")));
    let names: Vec<&str> = c.materials.custom.iter().map(|m| m.name.as_str()).collect();
    assert_eq!(names, ["Gut"]);
    assert_eq!(c.materials.default, None);
    assert_eq!(c.materials.accuracy, "high");
    cleanup(&p);
}

#[test]
fn unknown_default_means_no_material() {
    // Eine unbekannte Kennung (etwa ein gelöschtes eigenes Material) gibt kein Material, nicht
    // mehr still Stahl.
    let p = temp_file("unbekannt");
    std::fs::write(&p, r#"{ "materials": { "default": "user-weg" } }"#).unwrap();
    let c = Config::load_from(&p);
    assert_eq!(c.materials.default_material(), None);
    cleanup(&p);
}

#[test]
fn setting_default_is_no_material() {
    // Spec §6: Einstellung „Standardmaterial“ ab Werk „Kein Material“; gewählt und wieder
    // auf „Kein Material“ gestellt, schreibt sie keinen Eintrag.
    assert_eq!(MaterialConfig::default().default, None);
    assert_eq!(MaterialConfig::default().default_material(), None);
    let p = temp_file("kein-material");
    Config::update_at(&p, |c| c.materials.default = Some("pla".into())).unwrap();
    assert_eq!(
        Config::load_from(&p)
            .materials
            .default_material()
            .unwrap()
            .id,
        "pla"
    );
    Config::update_at(&p, |c| c.materials.default = None).unwrap();
    let text = std::fs::read_to_string(&p).unwrap();
    assert!(!text.contains("\"default\""), "{text}");
    assert_eq!(Config::load_from(&p).materials.default, None);
    // Ein ausdrückliches `null` heißt ebenfalls kein Material.
    std::fs::write(&p, r#"{ "materials": { "default": null } }"#).unwrap();
    assert_eq!(Config::load_from(&p).materials.default, None);
    cleanup(&p);
}

#[test]
fn old_steel_setting_still_valid() {
    // Alte Einstellungen (10b) schrieben „steel“ in den Abschnitt; das bleibt gültig: neue
    // Dokumente bekommen Stahl als Standardmaterial.
    let p = temp_file("alt-stahl");
    std::fs::write(
        &p,
        r#"{ "materials": { "default": "steel", "accuracy": "low" } }"#,
    )
    .unwrap();
    let c = Config::load_from(&p);
    assert_eq!(c.materials.default.as_deref(), Some("steel"));
    assert_eq!(c.materials.default_material().unwrap().id, "steel");
    // Und es wird wieder so geschrieben.
    Config::update_at(&p, |c| c.root = Some(PathBuf::from("D:/P"))).unwrap();
    let text = std::fs::read_to_string(&p).unwrap();
    assert!(text.contains("\"steel\""), "{text}");
    cleanup(&p);
}

#[test]
fn section_that_is_no_object_gives_defaults() {
    let p = temp_file("kein-objekt");
    std::fs::write(&p, r#"{ "root": "D:/P", "materials": [1, 2] }"#).unwrap();
    let c = Config::load_from(&p);
    assert_eq!(c.materials, MaterialConfig::legacy());
    assert_eq!(c.root, Some(PathBuf::from("D:/P")));
    cleanup(&p);
}

#[test]
fn missing_or_broken_color_and_gloss_fall_back_to_grey_satin() {
    let p = temp_file("farbe");
    std::fs::write(
        &p,
        r##"{ "root": "D:/P", "materials": { "custom": [
            { "id": "user-1", "name": "Alt", "density": 900 },
            { "id": "user-2", "name": "Kaputt", "density": 900, "color": "rot", "gloss": "nass" },
            { "id": "user-3", "name": "Gut", "density": 900, "color": "#FF8000", "gloss": "glaenzend" }
        ] } }"##,
    )
    .unwrap();
    let c = Config::load_from(&p);
    let m = &c.materials.custom;
    assert_eq!(m.len(), 3);
    for old in &m[..2] {
        assert_eq!(old.color, [0x9a, 0xa3, 0xad]);
        assert_eq!(old.gloss, planora_material::Gloss::Satin);
    }
    assert_eq!(m[2].color, [0xff, 0x80, 0x00]);
    assert_eq!(m[2].gloss, planora_material::Gloss::Glossy);
    cleanup(&p);
}

/// P1-35: Zwei eigene Materialien mit gleichem Namen (handbearbeitete Datei): Der zweite bekommt
/// „ (2)“, `renamed` meldet es; nichts fällt weg.
#[test]
fn duplicate_names_get_a_suffix_and_are_reported() {
    let p = temp_file("doppelt");
    std::fs::write(
        &p,
        r#"{ "materials": { "custom": [
            { "id": "user-a", "name": "PLA rot", "density": 1240 },
            { "id": "user-b", "name": "PLA rot", "density": 1250 },
            { "id": "user-c", "name": "pla ROT", "density": 1260 },
            { "id": "user-d", "name": "PETG", "density": 1270 }
        ] } }"#,
    )
    .unwrap();
    let c = Config::load_from(&p);
    let names: Vec<&str> = c.materials.custom.iter().map(|m| m.name.as_str()).collect();
    assert_eq!(names, ["PLA rot", "PLA rot (2)", "pla ROT (3)", "PETG"]);
    assert_eq!(
        c.materials.renamed,
        vec![
            ("PLA rot".to_string(), "PLA rot (2)".to_string()),
            ("pla ROT".to_string(), "pla ROT (3)".to_string()),
        ]
    );
    assert_eq!(c.materials.custom[1].id, "user-b", "Kennung bleibt");
    // Ohne doppelte Namen meldet nichts.
    std::fs::write(
        &p,
        r#"{ "materials": { "custom": [
            { "id": "user-a", "name": "PLA rot", "density": 1240 }
        ] } }"#,
    )
    .unwrap();
    assert!(Config::load_from(&p).materials.renamed.is_empty());
    cleanup(&p);
}

/// P1-35 (Korrektur 1): Das Festschreiben der Genauigkeit beim Start läuft vor dem Laden. Es
/// ändert nur `materials.accuracy`, nicht die Namen: Doppelte Namen meldet danach das Laden.
#[test]
fn pinning_keeps_duplicate_names_for_the_report() {
    let p = temp_file("pin-doppelt");
    std::fs::write(
        &p,
        r#"{ "language": "de", "unbekannt": { "x": 1 }, "materials": { "custom": [
            { "id": "user-a", "name": "PLA rot", "density": 1240 },
            { "id": "user-b", "name": "PLA rot", "density": 1250 }
        ] } }"#,
    )
    .unwrap();
    assert!(Config::pin_legacy_accuracy_at(&p).unwrap());
    let text = std::fs::read_to_string(&p).unwrap();
    assert_eq!(text.matches("\"PLA rot\"").count(), 2, "{text}");
    assert!(text.contains("\"unbekannt\""), "{text}");
    let c = Config::load_from(&p);
    assert_eq!(c.materials.accuracy(), Accuracy::High);
    assert_eq!(
        c.materials.renamed,
        vec![("PLA rot".to_string(), "PLA rot (2)".to_string())]
    );
    cleanup(&p);
}
