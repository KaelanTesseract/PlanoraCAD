//! `cargo planora pack`: packt das Gerüst zu `<id>-<version>.pcplugin`.

use cargo_planora::pack;
use planora_plugin_package::{Licenses, Package};

mod common;
use common::{Temp, sdk_pfad};

#[test]
fn pack_ohne_cargo_toml_schreibt_nichts() {
    let t = Temp::neu();
    let out = t.path().join("aus");
    let e = pack(Some(&t.path().join("Cargo.toml")), Some(&out)).unwrap_err();
    assert_eq!(e.code, "no-manifest");
    assert!(!out.exists());
}

#[test]
fn pack_mit_kaputter_plugin_toml_schreibt_nichts() {
    let t = Temp::neu();
    let dir = cargo_planora::new("kaputt", t.path(), Some(&sdk_pfad())).unwrap();
    std::fs::write(dir.join("plugin.toml"), "id = \"Falsch\"\n").unwrap();
    let out = t.path().join("aus");
    let e = pack(Some(&dir.join("Cargo.toml")), Some(&out)).unwrap_err();
    assert!(e.code.starts_with("manifest-"), "{e}");
    assert!(!out.exists());
}

#[test]
#[ignore = "baut mit Cargo (Cache nötig) und braucht das Ziel wasm32-wasip2"]
fn pack_ist_bytegleich() {
    let t = Temp::neu();
    let dir = cargo_planora::new("x", t.path(), Some(&sdk_pfad())).unwrap();
    let out = t.path().join("aus");
    let manifest = dir.join("Cargo.toml");
    let a = pack(Some(&manifest), Some(&out)).unwrap();
    assert_eq!(a.file_name().unwrap(), "local.x-0.1.0.pcplugin");
    let erste = std::fs::read(&a).unwrap();
    let b = pack(Some(&manifest), Some(&out)).unwrap();
    assert_eq!(a, b);
    assert_eq!(erste, std::fs::read(&b).unwrap());

    let p = Package::read(&erste).unwrap();
    assert_eq!(p.manifest.id, "local.x");
    assert!(p.languages.contains_key("de") && p.languages.contains_key("en"));
    assert!(p.icons.contains_key("plugin.png"));
    let Licenses::List(liste) = &p.licenses else {
        panic!("{:?}", p.licenses);
    };
    // Das Plug-in selbst steht nicht in der Liste, seine Bibliotheken schon.
    assert!(!liste.libraries.is_empty());
    assert!(
        liste
            .libraries
            .iter()
            .all(|l| l.name != "local-x" && l.name != "x")
    );
    assert!(liste.libraries.iter().any(|l| l.name == "wit-bindgen"));
    // Ohne `--out` landet das Paket neben dem Entwicklerordner.
    let c = pack(Some(&manifest), None).unwrap();
    assert_eq!(c.file_name().unwrap(), "local.x-0.1.0.pcplugin");
    assert_eq!(c.parent().unwrap().file_name().unwrap(), "planora");
}

/// `pack` prüft wie `check`: ein Fehler (hier fehlt `en.ftl`) bricht ab, es entsteht keine Datei.
#[test]
#[ignore = "baut mit Cargo (Cache nötig) und braucht das Ziel wasm32-wasip2"]
fn pack_bricht_bei_pruefungsfehler_ab() {
    let t = Temp::neu();
    let dir = cargo_planora::new("ohneen", t.path(), Some(&sdk_pfad())).unwrap();
    std::fs::remove_file(dir.join("languages/en.ftl")).unwrap();
    let out = t.path().join("aus");
    let e = pack(Some(&dir.join("Cargo.toml")), Some(&out)).unwrap_err();
    assert_eq!(e.code, "language-missing");
    assert_eq!(e.args, [("lang", "en".to_string())]);
    assert!(!out.exists());
}
