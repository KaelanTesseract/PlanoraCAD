//! Die Lizenzliste `licenses.toml`: Schreiben, Lesen, und dass sie nie das Lesen eines Pakets
//! verhindert.

use planora_plugin_package::license_list::{LICENSES_NAME, MAX_LICENSES};
use planora_plugin_package::{
    Coded, Library, LicenseList, Licenses, Package, PackageError, PluginFiles, read_licenses,
    write_package, write_zip,
};
use std::collections::BTreeMap;

const MANIFEST: &str =
    "id = \"ex.hallo\"\nname = \"Hallo\"\nversion = \"0.1.0\"\napi = \"0.6\"\nlicense = \"MIT\"\n";

fn liste() -> LicenseList {
    LicenseList {
        libraries: vec![
            Library {
                name: "a".into(),
                version: "1.0.0".into(),
                license: "MIT".into(),
                text: "MIT License\n\nCopyright \"x\"\n".into(),
            },
            Library {
                name: "b".into(),
                version: "0.2.1".into(),
                license: "Apache-2.0 OR MIT".into(),
                text: String::new(),
            },
        ],
    }
}

fn paket_mit(licenses: Option<&[u8]>) -> Vec<u8> {
    let mut eintraege: Vec<(&str, &[u8])> = vec![
        ("plugin.toml", MANIFEST.as_bytes()),
        ("plugin.wasm", b"\0asm"),
    ];
    if let Some(l) = licenses {
        eintraege.push((LICENSES_NAME, l));
    }
    write_zip(&eintraege)
}

#[test]
fn lizenzliste_hin_und_zurueck() {
    let l = liste();
    assert_eq!(LicenseList::parse(&l.to_toml()).unwrap(), l);
    // Der genaue Text: eine Tabelle `[[library]]` je Bibliothek, mehrzeilige Texte als `"""`.
    assert_eq!(
        l.to_toml(),
        r#"[[library]]
name = "a"
version = "1.0.0"
license = "MIT"
text = """
MIT License

Copyright "x"
"""

[[library]]
name = "b"
version = "0.2.1"
license = "Apache-2.0 OR MIT"
text = ""
"#
    );
    assert!(l.to_toml().contains("[[library]]"));
}

#[test]
fn kaputte_lizenzliste_blockiert_nicht() {
    let zu_gross = vec![b'#'; MAX_LICENSES as usize + 1];
    let faelle: [(&str, Vec<u8>, &str); 3] = [
        ("kein TOML", b"kein toml".to_vec(), "licenses-bad"),
        ("zu groß", zu_gross, "licenses-too-large"),
        ("kein UTF-8", vec![0xff, 0xfe, b'a'], "package-not-utf8"),
    ];
    for (was, bytes, code) in faelle {
        let p = Package::read(&paket_mit(Some(&bytes))).unwrap_or_else(|e| panic!("{was}: {e}"));
        assert_eq!(p.manifest.id, "ex.hallo", "{was}");
        assert_eq!(p.wasm, b"\0asm", "{was}");
        match &p.licenses {
            Licenses::Broken(e) => assert_eq!(e.code(), code, "{was}"),
            andere => panic!("{was}: {andere:?}"),
        }
        // Beim Auspacken fehlt die kaputte Datei, der Rest ist da.
        let dir = std::env::temp_dir().join(format!(
            "plugin-package-lizenz-{}-{}",
            std::process::id(),
            code
        ));
        let _ = std::fs::remove_dir_all(&dir);
        p.unpack_to(&dir).unwrap();
        assert!(dir.join("plugin.wasm").is_file());
        assert!(!dir.join(LICENSES_NAME).exists(), "{was}");
        assert!(matches!(read_licenses(&dir), Licenses::Missing));
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[test]
fn riesige_liste_im_ordner_wird_nicht_ganz_gelesen() {
    let dir = std::env::temp_dir().join(format!("plugin-package-gross-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join(LICENSES_NAME),
        vec![b' '; MAX_LICENSES as usize + 10],
    )
    .unwrap();
    assert_eq!(
        read_licenses(&dir),
        Licenses::Broken(PackageError::LicensesTooLarge)
    );
    std::fs::write(dir.join(LICENSES_NAME), "kein toml").unwrap();
    assert!(matches!(
        read_licenses(&dir),
        Licenses::Broken(PackageError::LicensesBad(_))
    ));
    std::fs::write(dir.join(LICENSES_NAME), liste().to_toml()).unwrap();
    assert_eq!(read_licenses(&dir), Licenses::List(liste()));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn paket_ohne_lizenzliste() {
    let p = Package::read(&paket_mit(None)).unwrap();
    assert_eq!(p.licenses, Licenses::Missing);
}

#[test]
fn paket_mit_lizenzliste_packt_aus() {
    let text = liste().to_toml();
    let p = Package::read(&paket_mit(Some(text.as_bytes()))).unwrap();
    assert_eq!(p.licenses, Licenses::List(liste()));
    let dir = std::env::temp_dir().join(format!("plugin-package-aus-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    p.unpack_to(&dir).unwrap();
    assert_eq!(
        std::fs::read_to_string(dir.join(LICENSES_NAME)).unwrap(),
        text
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn write_package_ist_bytegleich_und_liest_sich_zurueck() {
    let files = PluginFiles {
        manifest_text: MANIFEST.to_string(),
        wasm: b"\0asm\x01\0\0\0".to_vec(),
        languages: BTreeMap::from([("de".to_string(), "a = b\n".to_string())]),
        icons: BTreeMap::from([("x.png".to_string(), vec![1, 2, 3])]),
        licenses: Some(liste().to_toml()),
    };
    let a = write_package(&files).unwrap();
    assert_eq!(a, write_package(&files).unwrap());
    let p = Package::read(&a).unwrap();
    assert_eq!(p.languages["de"], "a = b\n");
    assert_eq!(p.icons["x.png"], [1, 2, 3]);
    assert_eq!(p.licenses, Licenses::List(liste()));
    // Reihenfolge: toml, wasm, languages, icons, licenses.
    let zip = planora_plugin_package::ZipRead::open(
        &a,
        &planora_plugin_package::ZipReadLimits {
            max_entries: 10,
            max_entry: 1 << 20,
            max_total: 1 << 20,
        },
    )
    .unwrap();
    let namen: Vec<&str> = (0..zip.len()).map(|i| zip.name(i)).collect();
    assert_eq!(
        namen,
        [
            "plugin.toml",
            "plugin.wasm",
            "languages/de.ftl",
            "icons/x.png",
            "licenses.toml"
        ]
    );
}

#[test]
fn write_package_lehnt_schlechtes_ab() {
    let mut files = PluginFiles {
        manifest_text: MANIFEST.to_string(),
        wasm: b"\0asm".to_vec(),
        ..PluginFiles::default()
    };
    files.licenses = Some("kein toml".into());
    assert_eq!(write_package(&files).unwrap_err().code(), "licenses-bad");
    files.licenses = None;
    files.manifest_text = MANIFEST.replace("ex.hallo", "X");
    assert_eq!(write_package(&files).unwrap_err().code(), "manifest-bad-id");
}

/// Auch eine riesige Angabe (über der Einzelgrenze von 32 MiB oder so, dass die Summe über
/// 64 MiB kommt) lässt das Paket lesen; die Liste wird nie entpackt und gilt als zu groß.
#[test]
fn riesige_lizenzliste_blockiert_das_paket_nicht() {
    for mib in [33usize, 65] {
        let gross = vec![b'#'; mib << 20];
        let p = Package::read(&paket_mit(Some(&gross))).unwrap_or_else(|e| panic!("{mib}: {e}"));
        assert_eq!(p.wasm, b"\0asm", "{mib}");
        assert_eq!(
            p.licenses,
            Licenses::Broken(PackageError::LicensesTooLarge),
            "{mib}"
        );
    }
}

/// Die Ausnahme gilt nur für `licenses.toml`: jeder andere Eintrag behält die Grenzen.
#[test]
fn andere_eintraege_behalten_die_grenzen() {
    let zu_gross = vec![0u8; (32 << 20) + 1];
    let zip = write_zip(&[
        ("plugin.toml", MANIFEST.as_bytes()),
        ("plugin.wasm", &zu_gross),
    ]);
    assert_eq!(
        Package::read(&zip).unwrap_err().code(),
        "zip-read-too-large"
    );
    let gross = vec![b'#'; 40 << 20];
    let zip = write_zip(&[
        ("plugin.toml", MANIFEST.as_bytes()),
        ("plugin.wasm", &[0u8; 30 << 20]),
        ("licenses.toml", &gross),
        ("icons/x.png", &[0u8; 30 << 20]),
    ]);
    // Summe der übrigen Einträge: 60 MiB, plus 40 MiB Liste ohne Wirkung -> liest sich.
    let p = Package::read(&zip).unwrap();
    assert!(matches!(p.licenses, Licenses::Broken(_)));
}

/// Die Liste belastet das Budget der übrigen Einträge nie, auch nicht, wenn sie vorn steht:
/// 3 MiB Liste, 31 MiB wasm, 31 MiB Symbole (zusammen über 64 MiB) lesen sich, die Liste gilt.
#[test]
fn lizenzliste_vorn_belastet_das_budget_nicht() {
    let mut text = liste().to_toml();
    text.push_str(&format!("# {}\n", "x".repeat((3 << 20) - text.len() - 3)));
    assert_eq!(text.len(), 3 << 20);
    let wasm = vec![0u8; 31 << 20];
    let symbole = vec![1u8; 31 << 20];
    let zip = write_zip(&[
        (LICENSES_NAME, text.as_bytes()),
        ("plugin.toml", MANIFEST.as_bytes()),
        ("plugin.wasm", &wasm),
        ("icons/symbole.bin", &symbole),
    ]);
    let p = Package::read(&zip).unwrap();
    assert_eq!(p.wasm.len(), 31 << 20);
    assert_eq!(p.icons["symbole.bin"].len(), 31 << 20);
    assert_eq!(p.licenses, Licenses::List(liste()));
}
