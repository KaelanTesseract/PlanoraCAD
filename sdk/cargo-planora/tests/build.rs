use cargo_planora::build;
use std::path::Path;

mod common;
use common::{Temp, sdk_pfad};

#[test]
fn ohne_cargo_toml_meldet_no_manifest() {
    let t = Temp::neu();
    let e = build(Some(&t.path().join("Cargo.toml")), false).unwrap_err();
    assert_eq!(e.code, "no-manifest");
}

#[test]
fn ohne_plugin_toml_meldet_no_plugin_toml() {
    let t = Temp::neu();
    let dir = cargo_planora::new("ohne", t.path(), Some(&sdk_pfad())).unwrap();
    std::fs::remove_file(dir.join("plugin.toml")).unwrap();
    let e = build(Some(&dir.join("Cargo.toml")), false).unwrap_err();
    assert_eq!(e.code, "no-plugin-toml");
}

#[test]
fn kaputte_plugin_toml_meldet_die_kennung_des_manifests() {
    let t = Temp::neu();
    let dir = cargo_planora::new("kaputt", t.path(), Some(&sdk_pfad())).unwrap();
    let toml =
        "id = \"Falsch\"\nname = \"x\"\nversion = \"1.0.0\"\napi = \"0.6\"\nlicense = \"MIT\"\n";
    std::fs::write(dir.join("plugin.toml"), toml).unwrap();
    let e = build(Some(&dir.join("Cargo.toml")), false).unwrap_err();
    assert_eq!(e.code, "manifest-bad-id");
}

/// Liegt das Gerüst in einem Arbeitsbereich, liegt `target/` darüber: die `.wasm` kommt aus der
/// Meldung von Cargo, das Ziel aus `cargo metadata`.
#[test]
#[ignore = "baut mit Cargo (Cache nötig) und braucht das Ziel wasm32-wasip2"]
fn build_findet_ziel_im_arbeitsbereich() {
    let t = Temp::neu();
    std::fs::write(
        t.path().join("Cargo.toml"),
        "[workspace]\nresolver = \"3\"\nmembers = [\"drin\"]\n",
    )
    .unwrap();
    let dir = cargo_planora::new("drin", t.path(), Some(&sdk_pfad())).unwrap();
    let g = build(Some(&dir.join("Cargo.toml")), false).unwrap();
    let erwartet = t.path().join("target/planora/local.drin");
    let gleich = |a: &Path, b: &Path| a.canonicalize().unwrap() == b.canonicalize().unwrap();
    assert!(gleich(&g.dir, &erwartet), "{:?} != {:?}", g.dir, erwartet);
    assert!(erwartet.join("plugin.wasm").is_file());
    assert!(!dir.join("target").exists());
    // Ein zweiter Bau leert den Ordner vorher.
    std::fs::write(erwartet.join("alt.txt"), "x").unwrap();
    build(Some(&dir.join("Cargo.toml")), false).unwrap();
    assert!(!erwartet.join("alt.txt").exists());
}
