use cargo_planora::{ZielStand, build, build_mit};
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
        "id = \"Falsch\"\nname = \"x\"\nversion = \"1.0.0\"\napi = \"1.0\"\nlicense = \"MIT\"\n";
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

/// Fehlt das Ziel, bricht der Bau vor Cargo mit eigener Kennung ab; die Prüfung bekommt den
/// Ordner der Crate (dort läuft `rustup`).
#[test]
fn fehlendes_ziel_meldet_target_missing() {
    let t = Temp::neu();
    let dir = cargo_planora::new("ziel", t.path(), Some(&sdk_pfad())).unwrap();
    let gesehen = std::cell::RefCell::new(None);
    let e = build_mit(Some(&dir.join("Cargo.toml")), false, &|d| {
        *gesehen.borrow_mut() = Some(d.to_path_buf());
        ZielStand::Fehlt
    })
    .unwrap_err();
    assert_eq!(e.code, "target-missing");
    let gesehen = gesehen.into_inner().unwrap();
    assert_eq!(gesehen.canonicalize().unwrap(), dir.canonicalize().unwrap());
    // Es entstand kein Entwicklerordner.
    assert!(!dir.join("target").exists());
}

/// Ohne `rustup` bleibt offen, ob das Ziel fehlt: scheitert der Bau, steht der Hinweis dabei.
#[test]
#[ignore = "baut mit Cargo (Cache nötig)"]
fn bau_ohne_rustup_scheitert_mit_hinweis() {
    let t = Temp::neu();
    let dir = cargo_planora::new("kaputtbau", t.path(), Some(&sdk_pfad())).unwrap();
    std::fs::write(dir.join("src/lib.rs"), "kein rust {").unwrap();
    let manifest = dir.join("Cargo.toml");
    let e = build_mit(Some(&manifest), false, &|_| ZielStand::Unbekannt).unwrap_err();
    assert_eq!(e.code, "build-failed-no-rustup");
    let e = build_mit(Some(&manifest), false, &|_| ZielStand::Da).unwrap_err();
    assert_eq!(e.code, "cargo-build-failed");
}
