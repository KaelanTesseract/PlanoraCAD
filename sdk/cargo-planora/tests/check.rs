//! `cargo planora check`: Komponenten entstehen aus WIT-Text ohne Rust-Bau
//! (`wit_component::dummy_module` + `ComponentEncoder`), Ordner im Temp-Ordner.

use cargo_planora::check::symbol_pruefen;
use cargo_planora::{Befund, check_component, check_dir};
use planora_plugin::WIT;
use planora_plugin_package::licenses::license_ok;
use std::path::Path;
use wit_component::{ComponentEncoder, StringEncoding};
use wit_parser::{LiftLowerAbi, ManglingAndAbi, Resolve};

mod common;
use common::Temp;

/// Eine Komponente, die die Welt `plugin` aus `wit` erfüllt (Funktionen ohne Inhalt).
fn dummy(wit: &str) -> Vec<u8> {
    let mut r = Resolve::default();
    let pkg = r.push_str("plugin.wit", wit).unwrap();
    let welt = r.select_world(&[pkg], Some("plugin")).unwrap();
    let mut modul =
        wit_component::dummy_module(&r, welt, ManglingAndAbi::Legacy(LiftLowerAbi::Sync));
    wit_component::embed_component_metadata(&mut modul, &r, welt, StringEncoding::UTF8, false)
        .unwrap();
    ComponentEncoder::default()
        .module(&modul)
        .unwrap()
        .validate(true)
        .encode()
        .unwrap()
}

/// Die WIT des SDK mit einer Ersetzung (die es geben muss).
fn wit_mit(alt: &str, neu: &str) -> String {
    assert!(WIT.contains(alt), "{alt}");
    WIT.replacen(alt, neu, 1)
}

fn codes(b: &[Befund]) -> Vec<&'static str> {
    b.iter().map(|b| b.code).collect()
}

fn wert<'a>(b: &'a Befund, name: &str) -> &'a str {
    b.args
        .iter()
        .find(|(n, _)| *n == name)
        .map(|(_, w)| w.as_str())
        .unwrap_or_else(|| panic!("{name} fehlt in {b:?}"))
}

fn finde<'a>(b: &'a [Befund], code: &str) -> &'a Befund {
    b.iter()
        .find(|b| b.code == code)
        .unwrap_or_else(|| panic!("{code} fehlt in {b:?}"))
}

/// Ein PNG-Kopf mit Breite und Höhe (Signatur, IHDR; der Rest zählt für die Prüfung nicht).
fn png(breite: u32, hoehe: u32) -> Vec<u8> {
    let mut b = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
    b.extend(breite.to_be_bytes());
    b.extend(hoehe.to_be_bytes());
    b.extend([8, 6, 0, 0, 0, 0, 0, 0, 0]);
    b
}

const MANIFEST: &str = "id = \"local.pruef\"\nname = \"Prüf\"\nversion = \"0.1.0\"\napi = \"1.1\"\n\
author = \"A\"\nlicense = \"MIT\"\ndescription = \"D\"\n";

/// Ein vollständiger, gültiger Entwicklerordner.
fn ordner(t: &Temp) -> &Path {
    let d = t.path();
    std::fs::write(d.join("plugin.toml"), MANIFEST).unwrap();
    std::fs::write(d.join("plugin.wasm"), dummy(WIT)).unwrap();
    std::fs::create_dir_all(d.join("languages")).unwrap();
    std::fs::write(d.join("languages/de.ftl"), "a = A\nb = B\n").unwrap();
    std::fs::write(d.join("languages/en.ftl"), "a = A\nb = B\n").unwrap();
    std::fs::create_dir_all(d.join("icons")).unwrap();
    std::fs::write(d.join("icons/plugin.png"), png(32, 32)).unwrap();
    d
}

#[test]
fn passende_komponente_ohne_befund() {
    let b = check_component(&dummy(WIT));
    assert!(b.iter().all(|b| !b.fehler), "{b:?}");
    assert!(b.is_empty(), "{b:?}");
}

#[test]
fn falscher_vertrag() {
    let wit = wit_mit(
        "package planora:plugin@1.1.0;",
        "package planora:plugin@0.5.0;",
    );
    let b = check_component(&dummy(&wit));
    let f = finde(&b, "component-wrong-contract");
    assert!(f.fehler);
    assert_eq!(wert(f, "have"), "0.5.0");
    // Einmal je Version, nicht je Schnittstelle.
    assert_eq!(codes(&b), ["component-wrong-contract"]);
}

#[test]
fn vertrag_folgt_der_versionsregel() {
    // Gleicher Major und Minor höchstens der des SDK (1.1) lädt; ein neuerer Minor oder ein
    // anderer Major nicht.
    for (neu, ok) in [
        ("1.0.0", true),
        ("1.0.7", true),
        ("1.1.0", true),
        ("1.1.3", true),
        ("1.2.0", false),
        ("2.0.0", false),
    ] {
        let wit = wit_mit(
            "package planora:plugin@1.1.0;",
            &format!("package planora:plugin@{neu};"),
        );
        let b = check_component(&dummy(&wit));
        assert_eq!(
            !codes(&b).contains(&"component-wrong-contract"),
            ok,
            "{neu}: {b:?}"
        );
    }
}

#[test]
fn fehlender_export() {
    let wit = wit_mit(
        "export tooltip: func(workspace: string, id: u64) -> option<string>;",
        "",
    );
    let b = check_component(&dummy(&wit));
    let f = finde(&b, "component-missing-export");
    assert!(f.fehler);
    assert_eq!(wert(f, "func"), "tooltip");
    assert_eq!(codes(&b), ["component-missing-export"]);
}

#[test]
fn andere_signatur() {
    let wit = wit_mit(
        "message: func(level: level, text: string);",
        "message: func(level: level, text: string, extra: u32);",
    );
    let b = check_component(&dummy(&wit));
    let f = finde(&b, "component-signature");
    assert!(f.fehler);
    assert_eq!(wert(f, "func"), "ui.message");
    assert_eq!(codes(&b), ["component-signature"]);
}

#[test]
fn andere_signatur_eines_exports() {
    let wit = wit_mit(
        "export tooltip: func(workspace: string, id: u64) -> option<string>;",
        "export tooltip: func(workspace: string, id: u32) -> option<string>;",
    );
    let b = check_component(&dummy(&wit));
    assert_eq!(codes(&b), ["component-signature"]);
    assert_eq!(wert(&b[0], "func"), "tooltip");
}

#[test]
fn fremder_import() {
    let wit = wit_mit(
        "world plugin {",
        "interface extra { f: func(); }\nworld plugin {\n  import extra;",
    );
    let b = check_component(&dummy(&wit));
    let f = finde(&b, "component-unknown-import");
    assert_eq!(wert(f, "name"), "planora:plugin/extra@1.1.0");
}

#[test]
fn keine_komponente() {
    // Ein leeres Kern-Modul.
    let b = check_component(b"\0asm\x01\0\0\0");
    assert_eq!(codes(&b), ["not-a-component"]);
    assert!(b[0].fehler);
    let b = check_component(b"kein wasm");
    assert_eq!(codes(&b), ["not-a-component"]);
}

#[test]
fn gueltiger_ordner_ohne_befund() {
    let t = Temp::neu();
    let b = check_dir(ordner(&t));
    assert!(b.is_empty(), "{b:?}");
}

#[test]
fn sprachen_mit_verschiedenen_schluesseln() {
    let t = Temp::neu();
    let d = ordner(&t);
    std::fs::write(d.join("languages/de.ftl"), "a = A\nb = B\n").unwrap();
    std::fs::write(d.join("languages/en.ftl"), "a = A\n").unwrap();
    let b = check_dir(d);
    assert_eq!(codes(&b), ["language-keys-differ"]);
    assert!(b[0].fehler);
    assert_eq!(wert(&b[0], "keys"), "b");
    assert_eq!(wert(&b[0], "lang"), "de");
}

#[test]
fn sprache_fehlt_und_syntaxfehler() {
    let t = Temp::neu();
    let d = ordner(&t);
    std::fs::remove_file(d.join("languages/en.ftl")).unwrap();
    std::fs::write(d.join("languages/de.ftl"), "a = A\n= kaputt\n").unwrap();
    let b = check_dir(d);
    assert_eq!(codes(&b), ["language-syntax", "language-missing"]);
    assert_eq!(wert(&b[0], "lang"), "de");
    assert_eq!(wert(&b[1], "lang"), "en");
}

#[test]
fn lizenz_nur_hinweis() {
    let t = Temp::neu();
    let d = ordner(&t);
    let toml = MANIFEST.replace("license = \"MIT\"", "license = \"Proprietary\"");
    std::fs::write(d.join("plugin.toml"), toml).unwrap();
    let b = check_dir(d);
    assert_eq!(codes(&b), ["license-not-gpl-compatible"]);
    assert!(!b[0].fehler);
    assert_eq!(wert(&b[0], "license"), "Proprietary");
}

/// `check` urteilt über die Lizenz wie das Programm (`licenses::license_ok`): Was der
/// Installationsdialog anmahnt, ist hier ein Hinweis, sonst nichts.
#[test]
fn lizenz_wie_das_programm() {
    for lizenz in [
        "MIT",
        "MIT OR Apache-2.0",
        "Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT",
        "(MIT OR Apache-2.0) AND Unicode-3.0",
        "GPL-3.0-only",
        "MPL-2.0",
        "LGPL-3.0-only",
        "AGPL-3.0-only",
        "Unlicense",
        "MIT WITH Foo-exception",
        "MIT or Apache-2.0",
        "Proprietary",
        "GPL-2.0-only",
        "MIT AND Proprietary",
        "(MIT",
    ] {
        let mut out = Vec::new();
        let toml = MANIFEST.replace("license = \"MIT\"", &format!("license = \"{lizenz}\""));
        cargo_planora::check::manifest_pruefen(&toml, &mut out);
        let hinweis = out.iter().any(|b| b.code == "license-not-gpl-compatible");
        assert_eq!(hinweis, !license_ok(lizenz), "{lizenz}: {out:?}");
        assert!(out.iter().all(|b| !b.fehler), "{lizenz}: {out:?}");
    }
    // Stichproben, damit der Test nicht nur sich selbst bestätigt.
    assert!(license_ok("MIT OR Apache-2.0"));
    assert!(!license_ok("MPL-2.0"));
}

/// Ein kaputtes Kernmodul in einer sonst gültigen Komponente: Der Host lehnt es beim Übersetzen
/// ab, `check` auch.
#[test]
fn kaputtes_kernmodul() {
    let mut wasm = dummy(WIT);
    let mut stelle = None;
    for p in wasmparser::Parser::new(0).parse_all(&wasm) {
        if let wasmparser::Payload::CodeSectionEntry(body) = p.unwrap() {
            stelle = Some(body.get_operators_reader().unwrap().original_position());
            break;
        }
    }
    let stelle = usize::try_from(stelle.expect("die Komponente hat Kerncode")).unwrap();
    // `unreachable` wird zu `i32.add` ohne Werte auf dem Stapel.
    assert_eq!(wasm[stelle], 0x00);
    wasm[stelle] = 0x6a;
    let b = check_component(&wasm);
    assert_eq!(codes(&b), ["component-invalid"]);
    assert!(b[0].fehler);
    assert!(!wert(&b[0], "error").is_empty());
}

#[test]
fn leere_felder_und_falsche_api() {
    let t = Temp::neu();
    let d = ordner(&t);
    let toml = MANIFEST
        .replace("author = \"A\"\n", "")
        .replace("description = \"D\"", "description = \" \"")
        .replace("api = \"1.1\"", "api = \"0.5\"");
    std::fs::write(d.join("plugin.toml"), toml).unwrap();
    let b = check_dir(d);
    assert_eq!(codes(&b), ["field-empty", "field-empty", "api-wrong"]);
    assert_eq!((wert(&b[0], "field"), b[0].fehler), ("author", false));
    assert_eq!((wert(&b[1], "field"), b[1].fehler), ("description", false));
    assert!(b[2].fehler);
    assert_eq!(wert(&b[2], "have"), "0.5");
    assert_eq!(wert(&b[2], "want"), planora_plugin::API_VERSION);
}

#[test]
fn kaputtes_manifest_meldet_seine_kennung() {
    let t = Temp::neu();
    let d = ordner(&t);
    std::fs::write(d.join("plugin.toml"), "id = \"Falsch\"\n").unwrap();
    let b = check_dir(d);
    assert!(b[0].code.starts_with("manifest-"), "{b:?}");
    assert!(b[0].fehler);
}

#[test]
fn fehlende_dateien() {
    let t = Temp::neu();
    let b = check_dir(t.path());
    assert_eq!(
        codes(&b),
        [
            "file-missing",
            "file-missing",
            "language-missing",
            "language-missing"
        ]
    );
    assert_eq!(wert(&b[0], "file"), "plugin.toml");
    assert_eq!(wert(&b[1], "file"), "plugin.wasm");
}

/// Ein Lesefehler im Ordner `languages` (hier: eine Datei statt eines Ordners) ist ein Fehler `io`,
/// kein stilles Überspringen; `pack` liest über dieselbe Funktion und meldet dasselbe.
#[test]
fn lesefehler_in_languages_ist_io() {
    let t = Temp::neu();
    let d = ordner(&t);
    std::fs::remove_dir_all(d.join("languages")).unwrap();
    std::fs::write(d.join("languages"), "keine Ordner").unwrap();
    let b = check_dir(d);
    let io = finde(&b, "io");
    assert!(io.fehler);
    assert!(wert(io, "path").ends_with("languages"), "{io:?}");
}

#[test]
fn symbol_zu_gross() {
    let b = symbol_pruefen("gross.png", &png(512, 512)).unwrap();
    assert_eq!(b.code, "icon-too-large");
    assert_eq!(wert(&b, "file"), "icons/gross.png");
    assert!(b.fehler);
    assert!(symbol_pruefen("ok.png", &png(256, 256)).is_none());
    let mut schwer = png(16, 16);
    schwer.resize((256 << 10) + 1, 0);
    assert_eq!(
        symbol_pruefen("s.png", &schwer).unwrap().code,
        "icon-too-large"
    );
    // Im Ordner genauso.
    let t = Temp::neu();
    let d = ordner(&t);
    std::fs::write(d.join("icons/plugin.png"), png(512, 512)).unwrap();
    assert_eq!(codes(&check_dir(d)), ["icon-too-large"]);
}

#[test]
fn symbol_kein_png() {
    let t = Temp::neu();
    let d = ordner(&t);
    std::fs::write(d.join("icons/plugin.png"), b"GIF89a....................").unwrap();
    let b = check_dir(d);
    assert_eq!(codes(&b), ["icon-not-png"]);
    assert_eq!(wert(&b[0], "file"), "icons/plugin.png");
}

#[test]
fn paketgrenzen() {
    let t = Temp::neu();
    let d = ordner(&t);
    for i in 0..1000 {
        std::fs::write(d.join(format!("icons/s{i}.png")), png(1, 1)).unwrap();
    }
    assert_eq!(codes(&check_dir(d)), ["too-many-entries"]);
    let t = Temp::neu();
    let d = ordner(&t);
    let gross = vec![0u8; (32 << 20) + 1];
    std::fs::write(d.join("plugin.wasm"), &gross).unwrap();
    let b = check_dir(d);
    assert_eq!(codes(&b), ["wasm-too-large", "not-a-component"]);
    assert_eq!(wert(&b[0], "max_mib"), "32");
}

#[test]
fn kaputte_lizenzliste_ist_ein_fehler() {
    let t = Temp::neu();
    let d = ordner(&t);
    std::fs::write(d.join("licenses.toml"), "kein toml").unwrap();
    assert_eq!(codes(&check_dir(d)), ["licenses-bad"]);
}

/// Eine Lizenzliste ohne UTF-8 heißt wie im Programm (`Licenses::from_bytes`): `licenses-bad`
/// mit dem Dateinamen im Fehlertext, nicht `package-not-utf8`.
#[test]
fn check_names_license_list_not_utf8() {
    let t = Temp::neu();
    let d = ordner(&t);
    std::fs::write(d.join("licenses.toml"), [0xff, 0xfe, b'x']).unwrap();
    let b = check_dir(d);
    assert_eq!(codes(&b), ["licenses-bad"]);
    assert!(wert(&b[0], "error").starts_with("licenses.toml: "), "{b:?}");
}

/// Das Gerüst von `cargo planora new`, echt gebaut (WASI-Importe von std, alle Exporte des SDK),
/// besteht die Prüfung ohne Fehler und ohne Hinweis (die Vorlage hat einen Platzhalter als Autor).
#[test]
#[ignore = "baut mit Cargo (Cache nötig) und braucht das Ziel wasm32-wasip2"]
fn geruest_besteht_die_pruefung() {
    let t = Temp::neu();
    let dir = cargo_planora::new("pruef", t.path(), Some(&common::sdk_pfad())).unwrap();
    let b = cargo_planora::check(Some(&dir.join("Cargo.toml"))).unwrap();
    assert_eq!(b, []);
}

/// WASI-Importe gelten nach `planora_plugin_package::WASI_INTERFACES` (Fassung 0.2.x).
#[test]
fn wasi_importe_nach_der_liste_des_pakets() {
    let mit = |paket: &str, iface: &str| {
        let (name, version) = paket.split_once('@').unwrap();
        let wit = wit_mit(
            "world plugin {",
            &format!("world plugin {{\n  import {name}/{iface}@{version};"),
        );
        dummy(&format!(
            "{wit}\npackage {paket} {{ interface {iface} {{ f: func(); }} }}\n"
        ))
    };
    assert!(check_component(&mit("wasi:cli@0.2.3", "environment")).is_empty());
    for (paket, iface) in [
        ("wasi:http@0.2.0", "types"),
        ("wasi:cli@0.3.0", "environment"),
    ] {
        let b = check_component(&mit(paket, iface));
        assert_eq!(codes(&b), ["component-unknown-import"], "{paket}");
    }
}

#[test]
fn vertrag_neuer_als_api_ist_ein_fehler() {
    // Die Komponente trägt Vertrag 1.1.0, `plugin.toml` sagt api = "1.0".
    use cargo_planora::check_component_api;
    let wit = wit_mit(
        "package planora:plugin@1.1.0;",
        "package planora:plugin@1.1.0;",
    );
    let b = check_component_api(&dummy(&wit), Some("1.0"));
    let f = finde(&b, "contract-newer-than-api");
    assert!(f.fehler);
    assert_eq!(wert(f, "contract"), "1.1.0");
    assert_eq!(wert(f, "api"), "1.0");
    // Passt `api`, oder ist keins bekannt, meldet es diesen Fehler nicht.
    let wit = wit_mit(
        "package planora:plugin@1.1.0;",
        "package planora:plugin@1.0.0;",
    );
    assert!(
        !codes(&check_component_api(&dummy(&wit), Some("1.0")))
            .contains(&"contract-newer-than-api")
    );
    assert!(!codes(&check_component_api(&dummy(&wit), None)).contains(&"contract-newer-than-api"));
}

/// Restpunkte Task 13 (K-002): SVG-Symbole prüft `check` wie das Programm.
#[test]
fn symbol_svg() {
    let gut = r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16"><rect width="8" height="8" fill="#08f"/></svg>"##;
    assert!(symbol_pruefen("s.svg", gut.as_bytes()).is_none());
    let bild = gut.replace("<rect", r#"<image href="a.png"/><rect"#);
    let b = symbol_pruefen("b.svg", bild.as_bytes()).unwrap();
    assert_eq!(b.code, "icon-svg-unsafe");
    assert_eq!(wert(&b, "file"), "icons/b.svg");
    assert_eq!(wert(&b, "what"), "image");
    assert!(b.fehler);
    let gross = gut.replace("<rect", &format!("<!-- {} --><rect", "x".repeat(256 << 10)));
    assert_eq!(
        symbol_pruefen("g.svg", gross.as_bytes()).unwrap().code,
        "icon-too-large"
    );
    assert_eq!(
        symbol_pruefen("k.svg", b"kein svg").unwrap().code,
        "icon-not-png"
    );
    // Im Ordner: ein gutes SVG ist kein Befund, ein schlechtes wird gefunden.
    let t = Temp::neu();
    let d = ordner(&t);
    std::fs::write(d.join("icons/logo.svg"), gut).unwrap();
    assert_eq!(codes(&check_dir(d)), Vec::<&str>::new());
    std::fs::write(d.join("icons/logo.svg"), bild).unwrap();
    assert_eq!(codes(&check_dir(d)), ["icon-svg-unsafe"]);
}
