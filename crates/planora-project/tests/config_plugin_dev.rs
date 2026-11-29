//! Abschnitt `plugin_dev` der Konfiguration (Plug-ins Etappe 7, Task 12): Entwicklermodus,
//! „Bei Änderung neu laden“ und die gemerkten Dev-Ordner. Im Grundzustand nicht geschrieben,
//! nachsichtig gelesen. Nur mit eigenen Dateien im Temp-Ordner.

use planora_project::config::{Config, PluginDevConfig};
use std::path::PathBuf;

fn temp_file(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!(
        "planora-cfg-plugin-dev-{}-{name}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d.join("config.json")
}

#[test]
fn plugin_dev_im_grundzustand_nicht_geschrieben() {
    // Vorgabe: aus, an, leer.
    let v = PluginDevConfig::default();
    assert!(!v.enabled);
    assert!(v.auto_reload);
    assert!(v.folders.is_empty());

    // Grundzustand: kein Feld, Datei bytegleich nach Lesen und Schreiben.
    let p = temp_file("grund");
    Config::default().save_to(&p).unwrap();
    let before = std::fs::read(&p).unwrap();
    assert!(!String::from_utf8_lossy(&before).contains("plugin_dev"));
    let c = Config::read_from(&p).unwrap();
    assert_eq!(c.plugin_dev, PluginDevConfig::default());
    c.save_to(&p).unwrap();
    assert_eq!(std::fs::read(&p).unwrap(), before);

    // Eingeschaltet: hin und zurück gleich.
    let mut c = Config::default();
    c.plugin_dev.enabled = true;
    c.plugin_dev.auto_reload = false;
    c.plugin_dev.folders = vec![PathBuf::from("D:/Entwicklung/hallo")];
    c.save_to(&p).unwrap();
    assert!(String::from_utf8_lossy(&std::fs::read(&p).unwrap()).contains("plugin_dev"));
    assert_eq!(Config::read_from(&p).unwrap(), c);

    // Falscher Typ des ganzen Abschnitts → Vorgabe, die übrigen Felder bleiben.
    std::fs::write(&p, r#"{ "language": "en", "plugin_dev": 5 }"#).unwrap();
    let c = Config::read_from(&p).unwrap();
    assert_eq!(c.language.as_deref(), Some("en"));
    assert_eq!(c.plugin_dev, PluginDevConfig::default());

    // Falsche Einzelwerte → je Feld die Vorgabe, kaputte Ordner fallen einzeln weg.
    std::fs::write(
        &p,
        r#"{ "plugin_dev": { "enabled": "ja", "auto_reload": false,
             "folders": ["D:/a", 7, "", "D:/a", "D:/b"] } }"#,
    )
    .unwrap();
    let c = Config::read_from(&p).unwrap();
    assert!(!c.plugin_dev.enabled);
    assert!(!c.plugin_dev.auto_reload);
    assert_eq!(
        c.plugin_dev.folders,
        vec![PathBuf::from("D:/a"), PathBuf::from("D:/b")]
    );
    let _ = std::fs::remove_dir_all(p.parent().unwrap());
}
