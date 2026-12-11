//! E4-001 (Restpunkte Task 5): Felder oberster Ebene in `config.json`, die dieser Programmstand
//! nicht kennt (aus einer neueren Version), gehen beim Schreiben nicht mehr verloren. Eine Datei
//! ohne solche Felder bleibt bytegleich. Nur mit eigenen Dateien im Temp-Ordner.

use planora_project::config::Config;
use std::path::PathBuf;

fn temp_file(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!(
        "planora-cfg-extra-{}-{name}",
        planora_project::fsutil::new_id()
    ));
    std::fs::create_dir_all(&d).unwrap();
    d.join("config.json")
}

#[test]
fn config_keeps_unknown_fields() {
    let p = temp_file("unbekannt");
    let text = r#"{
  "root": "C:/Projekte",
  "panel_transparency": 30,
  "zukunft": {
    "a": 1,
    "b": [true, null, "x"]
  },
  "neue_zahl": 12.5
}"#;
    std::fs::write(&p, text).unwrap();
    let c = Config::update_at(&p, |c| c.panel_transparency = 10).unwrap();
    assert_eq!(c.extra.len(), 2, "{:?}", c.extra);
    let back: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&p).unwrap()).unwrap();
    assert_eq!(back["panel_transparency"], 10);
    assert_eq!(back["root"], "C:/Projekte");
    assert_eq!(
        back["zukunft"],
        serde_json::json!({ "a": 1, "b": [true, null, "x"] })
    );
    assert_eq!(back["neue_zahl"], 12.5);
    // Ein zweiter Durchlauf ändert nichts mehr.
    let vorher = std::fs::read(&p).unwrap();
    Config::update_at(&p, |_| {}).unwrap();
    assert_eq!(std::fs::read(&p).unwrap(), vorher);
    let _ = std::fs::remove_dir_all(p.parent().unwrap());
}

/// Ohne unbekannte Felder schreibt das Programm genau das, was es vorher schrieb (Text aus dem
/// Stand vor E4-001, Commit 27ab58c1, mit denselben Werten erzeugt); neu ist nur der Abschnitt
/// `materials` mit der Genauigkeit „Niedrig“, die eine neue Konfiguration schreibt (Task 11).
#[test]
fn config_without_extras_is_byte_identical() {
    let p = temp_file("bytegleich");
    let c = Config {
        root: Some(PathBuf::from("C:/Projekte")),
        favorites: vec![PathBuf::from("C:/Fav")],
        panel_transparency: 20,
        language: Some("en".to_string()),
        ..Config::default()
    };
    c.save_to(&p).unwrap();
    let geschrieben = std::fs::read_to_string(&p).unwrap();
    assert_eq!(geschrieben, ERWARTET);
    // Lesen und wieder schreiben: bytegleich.
    Config::update_at(&p, |_| {}).unwrap();
    assert_eq!(std::fs::read_to_string(&p).unwrap(), ERWARTET);
    let _ = std::fs::remove_dir_all(p.parent().unwrap());
}

const ERWARTET: &str = "{
  \"root\": \"C:/Projekte\",
  \"favorites\": [
    \"C:/Fav\"
  ],
  \"panel_transparency\": 20,
  \"language\": \"en\",
  \"materials\": {
    \"accuracy\": \"low\"
  }
}";
