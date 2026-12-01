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

/// Die Pfade von Arbeitsbereich und CARGO_HOME werden auf feste Platzhalter umgeschrieben; die
/// Flags der Umgebung bleiben, die neuen kommen dahinter (spätere gehen bei rustc vor).
#[test]
fn remap_flags_join_existing_flags() {
    use cargo_planora::build::{Flags, flags_fuer, remap_flags};
    let neu = remap_flags(Path::new("/w/plugin"), Some(Path::new("/h/.cargo")));
    assert_eq!(
        neu,
        vec![
            "--remap-path-prefix=/h/.cargo=/cargo".to_string(),
            "--remap-path-prefix=/w/plugin=/plugin".to_string(),
        ]
    );
    assert_eq!(
        remap_flags(Path::new("/w"), None),
        vec!["--remap-path-prefix=/w=/plugin".to_string()]
    );
    // Ein Windows-Pfad mit Leerzeichen bleibt ein Flag; in `--config` steht der Backslash
    // verdoppelt (JSON, zugleich gültiges TOML).
    let win = remap_flags(
        Path::new("D:\\Mein Plugin"),
        Some(Path::new("C:\\Users\\Max Mustermann\\.cargo")),
    );
    assert_eq!(
        flags_fuer(&win, None, None),
        Flags::Config(
            "build.rustflags=[\"--remap-path-prefix=C:\\\\Users\\\\Max Mustermann\\\\.cargo=/cargo\",\
             \"--remap-path-prefix=D:\\\\Mein Plugin=/plugin\"]"
                .into()
        )
    );
    // Ohne Flags in der Umgebung über `--config` (fügt sich zu den Konfigurationsdateien).
    assert_eq!(
        flags_fuer(&neu, None, None),
        Flags::Config(
            "build.rustflags=[\"--remap-path-prefix=/h/.cargo=/cargo\",\
             \"--remap-path-prefix=/w/plugin=/plugin\"]"
                .into()
        )
    );
    // RUSTFLAGS (Leerzeichen) und CARGO_ENCODED_RUSTFLAGS (0x1f, geht vor): angehängt.
    let a = "--remap-path-prefix=/h/.cargo=/cargo\u{1f}--remap-path-prefix=/w/plugin=/plugin";
    assert_eq!(
        flags_fuer(&neu, None, Some("-C  opt-level=s ".into())),
        Flags::Umgebung(format!("-C\u{1f}opt-level=s\u{1f}{a}"))
    );
    assert_eq!(
        flags_fuer(&neu, Some("-Ca b".into()), Some("-X".into())),
        Flags::Umgebung(format!("-Ca b\u{1f}{a}"))
    );
    assert_eq!(
        flags_fuer(&neu, Some(String::new()), None),
        Flags::Umgebung(a.into())
    );
}

/// Steht `build.rustflags` in der Cargo-Konfiguration als Text, lehnt Cargo das Zusammenführen mit
/// `--config build.rustflags=[…]` ab: `config_pruefen` erkennt das (dann baut `cargo planora`
/// ohne Umschreiben der Pfade statt zu scheitern). Als Liste oder ohne Eintrag geht es.
#[test]
fn rustflags_as_string_skips_remap() {
    use cargo_planora::build::{Flags, config_pruefen, flags_fuer, ist_merge_fehler, remap_flags};
    let t = Temp::neu();
    std::fs::create_dir_all(t.path().join("src")).unwrap();
    std::fs::create_dir_all(t.path().join(".cargo")).unwrap();
    std::fs::write(
        t.path().join("Cargo.toml"),
        "[package]\nname = \"probe\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[workspace]\n",
    )
    .unwrap();
    std::fs::write(t.path().join("src/lib.rs"), "").unwrap();
    let manifest = t.path().join("Cargo.toml");
    let Flags::Config(c) = flags_fuer(&remap_flags(t.path(), None), None, None) else {
        panic!("ohne Umgebung über --config");
    };
    let config = t.path().join(".cargo/config.toml");
    assert_eq!(
        config_pruefen(&manifest, &c, t.path()),
        Ok(()),
        "ohne Konfiguration"
    );
    std::fs::write(
        &config,
        "[build]\nrustflags = [\"-C\", \"debug-assertions\"]\n",
    )
    .unwrap();
    assert_eq!(config_pruefen(&manifest, &c, t.path()), Ok(()), "als Liste");
    std::fs::write(&config, "[build]\nrustflags = \"-C debug-assertions\"\n").unwrap();
    let e = config_pruefen(&manifest, &c, t.path()).unwrap_err();
    assert!(ist_merge_fehler(&e), "{e}");
    assert!(e.contains("expected string, but found array"), "{e}");
    // Andere Fehler (etwa eine kaputte Cargo.toml) meldet erst der Bau selbst.
    std::fs::write(&config, "").unwrap();
    std::fs::write(&manifest, "kaputt").unwrap();
    assert_eq!(config_pruefen(&manifest, &c, t.path()), Ok(()));
    assert!(!ist_merge_fehler("error: could not compile"));
}
