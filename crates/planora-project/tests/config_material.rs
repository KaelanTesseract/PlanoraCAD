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
    assert_eq!(c.materials, MaterialConfig::default());
    assert!(c.materials.custom.is_empty());
    assert_eq!(c.materials.default, None, "ab Werk kein Material");
    assert_eq!(c.materials.accuracy, "high");
    assert_eq!(c.materials.accuracy(), Accuracy::High);
    assert_eq!(c.materials.default_material(), None);
    cleanup(&p);
}

#[test]
fn default_section_is_not_written() {
    let p = temp_file("leer");
    Config::update_at(&p, |c| c.root = Some(PathBuf::from("D:/P"))).unwrap();
    let text = std::fs::read_to_string(&p).unwrap();
    assert!(!text.contains("materials"), "{text}");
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
    assert_eq!(c.materials, MaterialConfig::default());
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
