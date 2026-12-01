//! Manifest und Paket (Plug-ins Etappe 1, Task 1).

use planora_exchange::{ZipWriter, crc32};
use planora_plugin_host::manifest::{Manifest, Right};
use planora_plugin_host::package::{Package, PackageError, Signature};
use planora_plugin_host::texts;
use planora_plugin_package::{Coded, ManifestError, ZipReadError};
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

const MANIFEST: &str = r#"
id = "planora.beispiel-hallo"
name = "Hallo"
version = "0.1.0"
api = "0.1"
author = "Dennis Guse"
license = "GPL-3.0-only"
description = "Sagt Hallo."
rights = ["net"]
net-hosts = ["example.org"]
"#;

/// Manifest mit einer Zeile ersetzt (`alt` kommt in [`MANIFEST`] vor).
fn changed(alt: &str, neu: &str) -> String {
    assert!(MANIFEST.contains(alt), "{alt}");
    MANIFEST.replace(alt, neu)
}

#[test]
fn manifest_ok() {
    let m = Manifest::parse(MANIFEST).unwrap();
    assert_eq!(m.id, "planora.beispiel-hallo");
    assert_eq!(m.name, "Hallo");
    assert_eq!(m.version, semver::Version::new(0, 1, 0));
    assert_eq!(m.api, "0.1");
    assert_eq!(m.author, "Dennis Guse");
    assert_eq!(m.license, "GPL-3.0-only");
    assert_eq!(m.description, "Sagt Hallo.");
    assert_eq!(m.rights, BTreeSet::from([Right::Net]));
    assert_eq!(m.net_hosts, vec!["example.org".to_string()]);
    assert_eq!(m.memory_mb, 512);
    assert_eq!(m.document_schema, None);
    let m = Manifest::parse(&format!("{MANIFEST}document-schema = 3\n")).unwrap();
    assert_eq!(m.document_schema, Some(3));
    assert_eq!(Right::Net.id(), "net");
    assert_eq!(Right::FsFolder.id(), "fs-folder");
    assert_eq!(Right::ModelRead.id(), "model-read");
    assert_eq!(Right::ModelWrite.id(), "model-write");
}

#[test]
fn manifest_unknown_keys_are_tolerated() {
    let text = format!("{MANIFEST}\nzukunft = 1\n");
    assert!(Manifest::parse(&text).is_ok());
}

#[test]
fn manifest_rejects() {
    let long_id = format!("id = \"a.{}\"", "b".repeat(63));
    let cases: Vec<(String, &str)> = vec![
        (
            changed("planora.beispiel-hallo", "Planora.Hallo"),
            "Kennung",
        ),
        (changed("planora.beispiel-hallo", "planora"), "Kennung"),
        (
            changed("id = \"planora.beispiel-hallo\"", &long_id),
            "Kennung",
        ),
        (changed("version = \"0.1.0\"", "version = \"1\""), "Version"),
        (changed("[\"net\"]", "[\"kamera\"]"), "kamera"),
        (changed("net-hosts = [\"example.org\"]\n", ""), "net-hosts"),
        (changed("rights = [\"net\"]", "rights = []"), "net-hosts"),
        (changed("example.org", "https://x.org"), "x.org"),
        (changed("example.org", "x.org/a"), "x.org/a"),
        // Zahlen- und Hex-Adressen sind keine Rechnernamen.
        (changed("example.org", "127.0.0.1"), "127.0.0.1"),
        (changed("example.org", "2130706433"), "2130706433"),
        (changed("example.org", "0x7f000001"), "0x7f000001"),
        (changed("example.org", "0X7F.1"), "0X7F.1"),
        (changed("example.org", "example.123"), "example.123"),
        (changed("example.org", "127.0x1"), "127.0x1"),
        (changed("example.org", "127.0.0.0x1"), "127.0.0.0x1"),
        (changed("example.org", "0177.0x1"), "0177.0x1"),
        (changed("example.org", "example.0X1"), "example.0X1"),
        (format!("{MANIFEST}memory-mb = 0\n"), "memory-mb"),
        (format!("{MANIFEST}memory-mb = 4097\n"), "memory-mb"),
        (changed("GPL-3.0-only", ""), "license"),
        ("kein toml [".to_string(), "plugin.toml"),
    ];
    for (text, hint) in cases {
        let err = Manifest::parse(&text).err().unwrap_or_else(|| {
            panic!("sollte abgelehnt werden ({hint}): {text}");
        });
        let msg = texts::coded(&err);
        assert!(!msg.is_empty());
        assert!(msg.contains(hint), "Meldung nennt {hint}: {msg}");
    }
    // Rechnernamen mit Ziffern oder `0x` vorn in einem Label bleiben erlaubt.
    for host in ["example.org", "a1.example.org", "0xdead.example.org"] {
        let m = Manifest::parse(&changed("example.org", host))
            .unwrap_or_else(|e| panic!("{host}: {e}"));
        assert_eq!(m.net_hosts, [host]);
    }
    // Obergrenze gilt, 4096 ist erlaubt.
    let m = Manifest::parse(&format!("{MANIFEST}memory-mb = 4096\n")).unwrap();
    assert_eq!(m.memory_mb, 4096);
}

/// Ein Eintrag für [`zip_file`].
struct Item<'a> {
    name: &'a str,
    data: &'a [u8],
    deflate: bool,
}

/// Schreibt eine ZIP-Datei mit beliebigen Namen (auch unzulässigen); optional deflate.
fn zip_file(items: &[Item]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut central = Vec::new();
    for it in items {
        let packed = if it.deflate {
            miniz_oxide::deflate::compress_to_vec(it.data, 6)
        } else {
            it.data.to_vec()
        };
        let method: u16 = if it.deflate { 8 } else { 0 };
        let crc = crc32(it.data);
        let offset = out.len() as u32;
        let head = |sig: u32, central: bool| {
            let mut h = Vec::new();
            h.extend_from_slice(&sig.to_le_bytes());
            if central {
                h.extend_from_slice(&20u16.to_le_bytes());
            }
            h.extend_from_slice(&20u16.to_le_bytes());
            h.extend_from_slice(&0u16.to_le_bytes());
            h.extend_from_slice(&method.to_le_bytes());
            h.extend_from_slice(&0u32.to_le_bytes());
            h.extend_from_slice(&crc.to_le_bytes());
            h.extend_from_slice(&(packed.len() as u32).to_le_bytes());
            h.extend_from_slice(&(it.data.len() as u32).to_le_bytes());
            h.extend_from_slice(&(it.name.len() as u16).to_le_bytes());
            h.extend_from_slice(&0u16.to_le_bytes());
            if central {
                h.extend_from_slice(&[0u8; 6]);
                h.extend_from_slice(&0u32.to_le_bytes());
                h.extend_from_slice(&offset.to_le_bytes());
            }
            h.extend_from_slice(it.name.as_bytes());
            h
        };
        out.extend(head(0x0403_4b50, false));
        out.extend(&packed);
        central.extend(head(0x0201_4b50, true));
    }
    let dir_at = out.len() as u32;
    out.extend(&central);
    out.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
    out.extend_from_slice(&[0u8; 4]);
    out.extend_from_slice(&(items.len() as u16).to_le_bytes());
    out.extend_from_slice(&(items.len() as u16).to_le_bytes());
    out.extend_from_slice(&(central.len() as u32).to_le_bytes());
    out.extend_from_slice(&dir_at.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out
}

fn it<'a>(name: &'a str, data: &'a [u8]) -> Item<'a> {
    Item {
        name,
        data,
        deflate: true,
    }
}

/// Ein vollständiges Paket mit dem `ZipWriter` gebaut.
fn full_package() -> Vec<u8> {
    let mut w = ZipWriter::new(Vec::new());
    let files: [(&str, &[u8]); 5] = [
        ("plugin.toml", MANIFEST.as_bytes()),
        ("plugin.wasm", b"\0asm\x01\0\0\0"),
        ("languages/de.ftl", b"hallo = Hallo\n"),
        ("icons/a.svg", b"<svg/>"),
        ("signature", b"sig"),
    ];
    for (name, data) in files {
        w.add_entry(name, &|o| o.write_all(data)).unwrap();
    }
    w.finish().unwrap()
}

#[test]
fn package_ok() {
    let p = Package::read(&full_package()).unwrap();
    assert_eq!(p.manifest.id, "planora.beispiel-hallo");
    assert_eq!(p.wasm, b"\0asm\x01\0\0\0");
    assert_eq!(p.languages["de"], "hallo = Hallo\n");
    assert_eq!(p.icons["a.svg"], b"<svg/>");
    assert_eq!(p.signature, Signature::Present);
}

#[test]
fn package_ok_deflate_without_signature() {
    let data = zip_file(&[
        it("plugin.toml", MANIFEST.as_bytes()),
        it("plugin.wasm", b"\0asm\x01\0\0\0"),
    ]);
    let p = Package::read(&data).unwrap();
    assert_eq!(p.signature, Signature::None);
    assert!(p.languages.is_empty());
    assert!(p.icons.is_empty());
}

fn wasm_ok() -> Item<'static> {
    it("plugin.wasm", b"\0asm\x01\0\0\0")
}

#[test]
fn package_rejects() {
    // Fehlende Pflichtdateien.
    let e = Package::read(&zip_file(&[wasm_ok()])).err().unwrap();
    assert!(
        matches!(e, PackageError::Missing(ref n) if n == "plugin.toml"),
        "{e:?}"
    );
    let e = Package::read(&zip_file(&[it("plugin.toml", MANIFEST.as_bytes())]))
        .err()
        .unwrap();
    assert!(
        matches!(e, PackageError::Missing(ref n) if n == "plugin.wasm"),
        "{e:?}"
    );
    // Unzulässige Namen.
    for name in ["../x", "/x", "C:\\x", "a\\..\\b"] {
        let data = zip_file(&[
            it("plugin.toml", MANIFEST.as_bytes()),
            wasm_ok(),
            it(name, b"x"),
        ]);
        let e = Package::read(&data).err().unwrap();
        assert!(matches!(e, PackageError::Zip(_)), "{name}: {e:?}");
        assert!(!e.to_string().is_empty());
    }
    // Zu viele Einträge.
    let names: Vec<String> = (0..1001).map(|i| format!("icons/{i}.svg")).collect();
    let mut items: Vec<Item> = names.iter().map(|n| it(n, b"x")).collect();
    items.push(it("plugin.toml", MANIFEST.as_bytes()));
    items.push(wasm_ok());
    let e = Package::read(&zip_file(&items)).err().unwrap();
    assert!(matches!(e, PackageError::Zip(_)), "{e:?}");
    // Kaputtes Manifest.
    let data = zip_file(&[it("plugin.toml", b"id = 1"), wasm_ok()]);
    assert!(matches!(
        Package::read(&data).err().unwrap(),
        PackageError::Manifest(_)
    ));
    // Kein ZIP.
    assert!(matches!(
        Package::read(b"kein zip").err().unwrap(),
        PackageError::Zip(_)
    ));
}

/// Doppelte Einträge (auch doppeltes `plugin.wasm` oder dieselbe Sprachdatei zweimal) lehnen das
/// Paket ab, statt dass still der letzte gilt.
#[test]
fn package_rejects_duplicate_entries() {
    for dup in [
        "plugin.toml",
        "plugin.wasm",
        "signature",
        "languages/de.ftl",
        "icons/a.png",
    ] {
        let data = zip_file(&[
            it("plugin.toml", MANIFEST.as_bytes()),
            wasm_ok(),
            it("signature", b"s"),
            it("languages/de.ftl", b"a = b\n"),
            it("icons/a.png", b"i"),
            it(dup, b"\0asm\x01\0\0\0"),
        ]);
        let e = Package::read(&data).err().unwrap();
        assert!(
            matches!(e, PackageError::Duplicate { ref name } if name == dup),
            "{dup}: {e:?}"
        );
        let text = texts::coded(&e);
        assert!(text.contains(dup), "{dup}: {text}");
    }
}

/// Einträge, die sich nur in der Groß-/Kleinschreibung unterscheiden, landen unter Windows in
/// derselben Datei; sie gelten darum als doppelt.
#[test]
fn package_rejects_duplicates_differing_in_case() {
    for (first, dup) in [
        ("icons/a.png", "icons/A.PNG"),
        ("languages/de.ftl", "languages/DE.ftl"),
    ] {
        let data = zip_file(&[
            it("plugin.toml", MANIFEST.as_bytes()),
            wasm_ok(),
            it(first, b"a = b\n"),
            it(dup, b"a = b\n"),
        ]);
        let e = Package::read(&data).err().unwrap();
        assert!(
            matches!(e, PackageError::Duplicate { ref name } if name == dup),
            "{dup}: {e:?}"
        );
    }
}

/// Namen von Symbolen und Sprachdateien mit ungewöhnlichen Zeichen werden übergangen (wie
/// unbekannte Einträge); das Paket lädt.
#[test]
fn package_skips_unsafe_icon_and_language_names() {
    let data = zip_file(&[
        it("plugin.toml", MANIFEST.as_bytes()),
        wasm_ok(),
        it("icons/ok-1_a.png", b"i"),
        it("icons/ok-dark@2x.png", b"i"),
        it("icons/..x.png", b"x"),
        it("icons/.versteckt", b"x"),
        it("icons/mit leer.png", b"x"),
        it("icons/a$b.png", b"x"),
        it("icons/\u{fc}mlaut.png", b"x"),
        it("languages/de.ftl", b"a = b\n"),
        it("languages/a b.ftl", b"a = b\n"),
        it("languages/..ftl", b"a = b\n"),
        it("languages/.ftl", b"a = b\n"),
        // Windows-Gerätenamen (auch mit Endung, ohne Rücksicht auf die Schreibung) und Namen
        // mit Punkt am Ende würden beim Auspacken auf ein Gerät oder eine andere Datei zeigen.
        it("icons/COM1", b"x"),
        it("icons/nul", b"x"),
        it("icons/LPT1.png", b"x"),
        it("icons/aux.dark.png", b"x"),
        it("icons/Prn.png", b"x"),
        it("icons/a.png.", b"x"),
        it("languages/CON.ftl", b"a = b\n"),
        it("languages/com9.ftl", b"a = b\n"),
        it("languages/en..ftl", b"a = b\n"),
    ]);
    let p = Package::read(&data).unwrap();
    assert_eq!(
        p.icons.keys().collect::<Vec<_>>(),
        ["ok-1_a.png", "ok-dark@2x.png"]
    );
    assert_eq!(p.languages.keys().collect::<Vec<_>>(), ["de"]);
}

#[test]
fn package_too_large_rejected() {
    // Paket über 64 MB (Eingabelänge), schon vor dem Lesen abgelehnt.
    let big = vec![0u8; (64 << 20) + 1];
    assert!(matches!(
        Package::read(&big).err().unwrap(),
        PackageError::TooLarge
    ));
    // Zip-Bombe: 33 MB Nullen als Wasm, deflate gepackt winzig, entpackt über 32 MB.
    let zeros = vec![0u8; 33 << 20];
    let data = zip_file(&[
        it("plugin.toml", MANIFEST.as_bytes()),
        it("plugin.wasm", &zeros),
    ]);
    assert!(data.len() < (1 << 20));
    let e = Package::read(&data).err().unwrap();
    assert!(matches!(e, PackageError::Zip(_)), "{e:?}");
}

fn work(name: &str) -> std::path::PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("package-{name}"));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn listing(dir: &Path) -> Vec<String> {
    fn walk(base: &Path, dir: &Path, out: &mut Vec<String>) {
        for e in fs::read_dir(dir).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                walk(base, &p, out);
            } else {
                out.push(
                    p.strip_prefix(base)
                        .unwrap()
                        .to_string_lossy()
                        .replace('\\', "/"),
                );
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, dir, &mut out);
    out.sort();
    out
}

#[test]
fn unpack_writes_only_known() {
    let data = zip_file(&[
        it("plugin.toml", MANIFEST.as_bytes()),
        wasm_ok(),
        it("languages/de.ftl", b"a = b\n"),
        it("icons/a.svg", b"<svg/>"),
        it("signature", b"sig"),
        it("boese.exe", b"MZ"),
        it("languages/tief/x.ftl", b"x"),
        it("anderes/datei.txt", b"x"),
    ]);
    let p = Package::read(&data).unwrap();
    let dir = work("known");
    p.unpack_to(&dir).unwrap();
    assert_eq!(
        listing(&dir),
        vec![
            "icons/a.svg",
            "languages/de.ftl",
            "plugin.toml",
            "plugin.wasm",
            "signature"
        ]
    );
    assert_eq!(fs::read(dir.join("plugin.wasm")).unwrap(), p.wasm);
    // Ohne Signatur wird keine geschrieben.
    let data = zip_file(&[it("plugin.toml", MANIFEST.as_bytes()), wasm_ok()]);
    let dir = work("ohne-signatur");
    Package::read(&data).unwrap().unpack_to(&dir).unwrap();
    assert_eq!(listing(&dir), vec!["plugin.toml", "plugin.wasm"]);
}

#[test]
fn memory_mb_up_to_4096() {
    let m = Manifest::parse(&format!("{MANIFEST}memory-mb = 4096\n")).unwrap();
    assert_eq!(m.memory_mb, 4096);
    assert!(Manifest::parse(&format!("{MANIFEST}memory-mb = 4097\n")).is_err());
}

/// Alle Fehler der Paket-Crate (jede Kennung mindestens einmal, `PackageError::Manifest` und
/// `Zip` mit allen inneren Fehlern).
fn alle_fehler() -> Vec<Box<dyn Coded>> {
    let manifest = [
        ManifestError::Toml("x".into()),
        ManifestError::BadId("x".into()),
        ManifestError::BadVersion("x".into()),
        ManifestError::UnknownRight("x".into()),
        ManifestError::NetWithoutHosts,
        ManifestError::HostsWithoutNet,
        ManifestError::BadHost("x".into()),
        ManifestError::BadMemory(7),
        ManifestError::BadData(7),
        ManifestError::Empty("name"),
    ];
    let zip = [
        ZipReadError::BadZip,
        ZipReadError::Zip64,
        ZipReadError::TooManyEntries { max: 5 },
        ZipReadError::TooLarge { max_mib: 5 },
        ZipReadError::UnsafePath("x".into()),
        ZipReadError::Encrypted("x".into()),
        ZipReadError::Method {
            name: "x".into(),
            method: 12,
        },
    ];
    let mut alle: Vec<Box<dyn Coded>> = vec![
        Box::new(PackageError::TooLarge),
        Box::new(PackageError::Missing("plugin.wasm".into())),
        Box::new(PackageError::NotUtf8("plugin.toml".into())),
        Box::new(PackageError::LicensesBad("x".into())),
        Box::new(PackageError::LicensesTooLarge),
        Box::new(PackageError::Duplicate {
            name: "plugin.wasm".into(),
        }),
    ];
    for e in manifest {
        alle.push(Box::new(e.clone()));
        alle.push(Box::new(PackageError::Manifest(e)));
    }
    for e in zip {
        alle.push(Box::new(e.clone()));
        alle.push(Box::new(PackageError::Zip(e)));
    }
    alle
}

#[test]
fn jede_paketkennung_hat_text_in_de_und_en() {
    let languages = Path::new(env!("CARGO_MANIFEST_DIR")).join("../planora-i18n/languages");
    for (file, lang) in [
        ("de.ftl", planora_i18n::german()),
        ("en.ftl", planora_i18n::english()),
    ] {
        let source = fs::read_to_string(languages.join(file)).unwrap();
        for e in alle_fehler() {
            let key = texts::key_for(e.code());
            assert!(
                source.lines().any(|l| l.starts_with(&format!("{key} = "))),
                "{file}: Schlüssel {key} fehlt"
            );
            let text = planora_i18n::with_lang(&lang, || texts::coded(e.as_ref()));
            assert!(!text.is_empty() && text != key, "{file}: {key} -> {text}");
            for (name, value) in e.args() {
                assert!(
                    text.contains(&value),
                    "{file}: {key} nennt {name}={value} nicht: {text}"
                );
            }
        }
    }
}

/// Rust-Dateien unter `dir` (ohne `target`), rekursiv; ohne Testdateien in `src`
/// (`tests.rs`, `…_tests.rs`, eingebunden über `#[cfg(test)] mod …;`).
fn rust_dateien(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
    let Ok(eintraege) = fs::read_dir(dir) else {
        return;
    };
    for e in eintraege.flatten() {
        let p = e.path();
        if p.is_dir() {
            if p.file_name().is_some_and(|n| n != "target") {
                rust_dateien(&p, out);
            }
        } else if p.extension().is_some_and(|x| x == "rs")
            && !p
                .file_stem()
                .and_then(|s| s.to_str())
                .is_some_and(|s| s == "tests" || s.ends_with("_tests"))
        {
            out.push(p);
        }
    }
}

/// Kein Plug-in-Text des Programms ohne Verwendung: Jeder Schlüssel `plugin-…`, `addins-…` und
/// `zip-read-…` in `de.ftl`/`en.ftl` steht als Zeichenkette im Programmcode (`crates/*/src`, ohne
/// Testmodule) oder ist der Text einer Paketkennung (`texts::coded`, siehe [`alle_fehler`]).
#[test]
fn no_orphan_plugin_ftl_keys() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut dateien = Vec::new();
    for e in fs::read_dir(&crates).unwrap().flatten() {
        rust_dateien(&e.path().join("src"), &mut dateien);
    }
    let mut code = String::new();
    for d in &dateien {
        let text = fs::read_to_string(d).unwrap();
        // Testmodule zählen nicht: Ein Schlüssel, den nur ein Test nennt, ist verwaist.
        code.push_str(text.split("#[cfg(test)]").next().unwrap_or_default());
    }
    assert!(
        code.contains("\"plugin-"),
        "kein Programmcode gefunden ({} Dateien)",
        dateien.len()
    );
    let kennungen: BTreeSet<String> = alle_fehler()
        .iter()
        .map(|e| texts::key_for(e.code()))
        .collect();
    for datei in ["de.ftl", "en.ftl"] {
        let quelle = fs::read_to_string(crates.join("planora-i18n/languages").join(datei)).unwrap();
        let verwaist: Vec<&str> = quelle
            .lines()
            // Nachrichten beginnen am Zeilenanfang (auch mehrzeilige mit `key =` allein).
            .filter(|l| l.starts_with(|c: char| c.is_ascii_lowercase()))
            .filter_map(|l| l.split_once('=').map(|(k, _)| k.trim()))
            .filter(|k| {
                ["plugin-", "addins-", "zip-read-"]
                    .iter()
                    .any(|p| k.starts_with(p))
            })
            .filter(|k| !kennungen.contains(*k) && !code.contains(&format!("\"{k}\"")))
            .collect();
        assert!(
            verwaist.is_empty(),
            "{datei}: verwaiste Schlüssel {verwaist:?}"
        );
    }
}
