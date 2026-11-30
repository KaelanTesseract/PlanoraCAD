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

/// Final-Review M3: Ein Dev-Ordner, dessen Name kein UTF-8 ist (unter Ubuntu möglich), lässt das
/// Speichern nicht scheitern; er fällt beim Schreiben weg, die übrigen bleiben.
#[cfg(unix)]
#[test]
fn ordner_ohne_utf8_laesst_speichern_gelingen() {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;
    let kaputt = PathBuf::from(OsStr::from_bytes(b"/home/x/pl\xffugin"));
    assert!(kaputt.to_str().is_none());
    let mut c = Config::default();
    c.plugin_dev.enabled = true;
    c.plugin_dev.folders = vec![
        PathBuf::from("/home/x/a"),
        kaputt,
        PathBuf::from("/home/x/b"),
    ];
    let p = temp_file("utf8");
    c.save_to(&p).unwrap();
    let gelesen = Config::read_from(&p).unwrap();
    assert!(gelesen.plugin_dev.enabled);
    assert_eq!(
        gelesen.plugin_dev.folders,
        vec![PathBuf::from("/home/x/a"), PathBuf::from("/home/x/b")]
    );
}

/// Wie oben unter Windows: ein Pfad mit einem einzelnen Ersatzzeichen (kein gültiges UTF-16).
#[cfg(windows)]
#[test]
fn ordner_ohne_utf8_laesst_speichern_gelingen_windows() {
    use std::ffi::OsString;
    use std::os::windows::ffi::OsStringExt;
    let mut name: Vec<u16> = "C:/x/pl".encode_utf16().collect();
    name.push(0xD800);
    let kaputt = PathBuf::from(OsString::from_wide(&name));
    assert!(kaputt.to_str().is_none());
    let mut c = Config::default();
    c.plugin_dev.enabled = true;
    c.plugin_dev.folders = vec![PathBuf::from("C:/x/a"), kaputt];
    let p = temp_file("utf16");
    c.save_to(&p).unwrap();
    let gelesen = Config::read_from(&p).unwrap();
    assert_eq!(gelesen.plugin_dev.folders, vec![PathBuf::from("C:/x/a")]);
}
