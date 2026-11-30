use cargo_planora::{Fehler, SdkQuelle, new, new_mit};
use planora_plugin_package::Manifest;
use std::collections::BTreeSet;
use std::process::Command;

mod common;
use common::{Temp, sdk_pfad};

fn schluessel(ftl: &str) -> BTreeSet<String> {
    ftl.lines()
        .filter(|l| !l.starts_with('#') && !l.starts_with(' '))
        .filter_map(|l| l.split_once(" = ").map(|(k, _)| k.trim().to_string()))
        .collect()
}

#[test]
fn new_legt_geruest_an() {
    let t = Temp::neu();
    let dir = new("mein-plugin", t.path(), Some(&sdk_pfad())).unwrap();
    for f in [
        "Cargo.toml",
        "plugin.toml",
        "src/lib.rs",
        "tests/befehl.rs",
        "languages/de.ftl",
        "languages/en.ftl",
        "icons/plugin.png",
    ] {
        assert!(dir.join(f).is_file(), "{f}");
    }
    let m = Manifest::parse(&std::fs::read_to_string(dir.join("plugin.toml")).unwrap()).unwrap();
    assert_eq!(m.id, "local.mein-plugin");
    assert_eq!(m.api, planora_plugin::API_VERSION);
    let cargo = std::fs::read_to_string(dir.join("Cargo.toml")).unwrap();
    assert!(cargo.contains(r#"crate-type = ["cdylib", "rlib"]"#));
    assert!(cargo.contains("name = \"mein-plugin\""));
    assert!(cargo.contains("path = "), "{cargo}");
    assert!(!cargo.contains('@'), "{cargo}");
    let test = std::fs::read_to_string(dir.join("tests/befehl.rs")).unwrap();
    assert!(test.contains("use mein_plugin::MyPlugin;") && !test.contains('@'));
    let de = schluessel(&std::fs::read_to_string(dir.join("languages/de.ftl")).unwrap());
    let en = schluessel(&std::fs::read_to_string(dir.join("languages/en.ftl")).unwrap());
    assert!(!de.is_empty());
    assert_eq!(de, en);
    let png = std::fs::read(dir.join("icons/plugin.png")).unwrap();
    assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"));
}

#[test]
fn new_ohne_angabe_nimmt_die_crates_io_version_und_mit_git_den_tag() {
    let t = Temp::neu();
    let dir = new("a", t.path(), None).unwrap();
    let cargo = std::fs::read_to_string(dir.join("Cargo.toml")).unwrap();
    let erwartet = format!("planora-plugin = '{}'", env!("CARGO_PKG_VERSION"));
    assert!(cargo.contains(&erwartet), "{cargo}");
    let q = SdkQuelle::Git {
        url: "https://example.org/sdk.git".into(),
        tag: Some("v1.0.0".into()),
    };
    let dir = new_mit("b", t.path(), &q).unwrap();
    let cargo = std::fs::read_to_string(dir.join("Cargo.toml")).unwrap();
    let erwartet = "git = 'https://example.org/sdk.git', tag = 'v1.0.0'";
    assert!(cargo.contains(erwartet), "{cargo}");
    assert!(cargo.contains("features = [\"test-host\"]"));
}

#[test]
fn new_lehnt_vorhandenen_ordner_ab() {
    let t = Temp::neu();
    std::fs::create_dir(t.path().join("da")).unwrap();
    let e: Fehler = new("da", t.path(), None).unwrap_err();
    assert_eq!(e.code, "dir-exists");
    // Der vorhandene Ordner bleibt unberührt.
    assert_eq!(std::fs::read_dir(t.path().join("da")).unwrap().count(), 0);
}

#[test]
fn new_lehnt_schlechte_namen_ab() {
    let t = Temp::neu();
    let zu_lang = "a".repeat(58);
    for n in [
        "", "Gross", "1abc", "a b", "a_b", "-a", "../x", "ä", &zu_lang,
    ] {
        assert_eq!(
            new(n, t.path(), None).unwrap_err().code,
            "bad-name",
            "{n:?}"
        );
    }
    assert!(new(&"a".repeat(57), t.path(), None).is_ok());
    assert!(new("ok-1", t.path(), None).is_ok());
}

#[test]
fn new_lehnt_gesperrte_namen_und_bindestrich_am_ende_ab() {
    let t = Temp::neu();
    for n in ["con", "nul", "core", "std", "test"] {
        assert_eq!(
            new(n, t.path(), None).unwrap_err().code,
            "name-reserved",
            "{n}"
        );
        assert!(!t.path().join(n).exists(), "{n}");
    }
    for n in ["a-", "abc--"] {
        assert_eq!(
            new(n, t.path(), None).unwrap_err().code,
            "name-ends-with-dash",
            "{n}"
        );
    }
    // Ähnliche Namen gehen.
    assert!(new("tester", t.path(), None).is_ok());
    assert!(new("my-core", t.path(), None).is_ok());
}

/// Das Gerüst muss ohne Eingriff laufen: `cargo test` ist grün und der Test darin läuft wirklich
/// (der Test-Host prüft die Anmeldung streng wie das Programm), danach baut `build` das Paket.
#[test]
#[ignore = "baut mit Cargo (Cache nötig) und braucht das Ziel wasm32-wasip2"]
fn new_dann_test_und_build() {
    let t = Temp::neu();
    let dir = new("kette", t.path(), Some(&sdk_pfad())).unwrap();
    let out = Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()))
        .args(["test", "--manifest-path"])
        .arg(dir.join("Cargo.toml"))
        .output()
        .unwrap();
    let text =
        String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{text}");
    assert!(
        text.contains("test gruss_meldet_den_namen ... ok"),
        "{text}"
    );
    assert!(text.contains("test result: ok. 1 passed"), "{text}");

    let g = cargo_planora::build(Some(&dir.join("Cargo.toml")), false).unwrap();
    assert_eq!(g.id, "local.kette");
    assert_eq!(g.version, "0.1.0");
    assert!(g.wasm_bytes > 0);
    assert_eq!(
        g.dir.canonicalize().unwrap(),
        dir.join("target/planora/local.kette")
            .canonicalize()
            .unwrap()
    );
    for f in [
        "plugin.toml",
        "plugin.wasm",
        "languages/de.ftl",
        "languages/en.ftl",
        "icons/plugin.png",
    ] {
        assert!(g.dir.join(f).is_file(), "{f}");
    }
    let wasm = std::fs::metadata(g.dir.join("plugin.wasm")).unwrap();
    assert_eq!(wasm.len(), g.wasm_bytes);
}
