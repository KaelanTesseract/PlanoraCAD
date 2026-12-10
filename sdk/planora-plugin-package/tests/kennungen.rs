//! Fehler sind feste Kennungen mit Werten; `write_zip` schreibt Pakete, die sich lesen lassen.

use planora_plugin_package::{
    Coded, Manifest, ManifestError, Package, PackageError, ZipRead, ZipReadError, ZipReadLimits,
    api_supported, write_zip,
};

const MANIFEST: &str =
    "id = \"ex.hallo\"\nname = \"Hallo\"\nversion = \"0.1.0\"\napi = \"1.0\"\nlicense = \"MIT\"\n";

fn args(e: &dyn Coded) -> Vec<(&'static str, String)> {
    e.args()
}

#[test]
fn manifest_fehler_haben_kennung_und_werte() {
    let e = Manifest::parse(&MANIFEST.replace("ex.hallo", "X")).unwrap_err();
    assert_eq!(e.code(), "manifest-bad-id");
    assert_eq!(args(&e), [("id", "X".to_string())]);
    assert_eq!(e.to_string(), "manifest-bad-id (id=X)");

    let e = ManifestError::NetWithoutHosts;
    assert_eq!(e.code(), "manifest-net-without-hosts");
    assert!(e.args().is_empty());
    assert_eq!(e.to_string(), "manifest-net-without-hosts");
}

#[test]
fn alle_manifestkennungen_sind_fest() {
    let faelle: [(ManifestError, &str, &[&str]); 10] = [
        (ManifestError::Toml("x".into()), "manifest-toml", &["error"]),
        (ManifestError::BadId("x".into()), "manifest-bad-id", &["id"]),
        (
            ManifestError::BadVersion("x".into()),
            "manifest-bad-version",
            &["version"],
        ),
        (
            ManifestError::UnknownRight("x".into()),
            "manifest-unknown-right",
            &["right"],
        ),
        (
            ManifestError::NetWithoutHosts,
            "manifest-net-without-hosts",
            &[],
        ),
        (
            ManifestError::HostsWithoutNet,
            "manifest-hosts-without-net",
            &[],
        ),
        (
            ManifestError::BadHost("x".into()),
            "manifest-bad-host",
            &["host"],
        ),
        (
            ManifestError::BadMemory(0),
            "manifest-bad-memory",
            &["value"],
        ),
        (ManifestError::BadData(0), "manifest-bad-data", &["value"]),
        (ManifestError::Empty("name"), "manifest-empty", &["field"]),
    ];
    for (e, code, names) in faelle {
        assert_eq!(e.code(), code);
        let got: Vec<&str> = e.args().iter().map(|(n, _)| *n).collect();
        assert_eq!(got, names, "{code}");
    }
}

#[test]
fn paket_fehler_reicht_zip_kennung_durch() {
    let e = Package::read(b"kein zip").unwrap_err();
    assert!(matches!(e, PackageError::Zip(ZipReadError::BadZip)));
    assert_eq!(e.code(), "zip-read-bad");
    assert!(e.args().is_empty());
}

#[test]
fn paket_fehler_reicht_manifest_kennung_durch() {
    let zip = write_zip(&[
        ("plugin.toml", MANIFEST.replace("ex.hallo", "X").as_bytes()),
        ("plugin.wasm", b"\0asm"),
    ]);
    let e = Package::read(&zip).unwrap_err();
    assert_eq!(e.code(), "manifest-bad-id");
    assert_eq!(args(&e), [("id", "X".to_string())]);
}

#[test]
fn paket_fehlt_und_nicht_utf8() {
    let zip = write_zip(&[("plugin.toml", MANIFEST.as_bytes())]);
    let e = Package::read(&zip).unwrap_err();
    assert_eq!(e.code(), "package-missing");
    assert_eq!(args(&e), [("file", "plugin.wasm".to_string())]);

    let zip = write_zip(&[("plugin.toml", &[0xff, 0xfe]), ("plugin.wasm", b"x")]);
    let e = Package::read(&zip).unwrap_err();
    assert_eq!(e.code(), "package-not-utf8");
    assert_eq!(args(&e), [("file", "plugin.toml".to_string())]);
}

#[test]
fn paket_zu_gross() {
    let data = vec![0u8; (64 << 20) + 1];
    let e = Package::read(&data).unwrap_err();
    assert_eq!(e, PackageError::TooLarge);
    assert_eq!(e.code(), "package-too-large");
    assert_eq!(args(&e), [("max_mib", "64".to_string())]);
}

#[test]
fn zip_kennungen_mit_werten() {
    let e = ZipReadError::Method {
        name: "a".into(),
        method: 12,
    };
    assert_eq!(e.code(), "zip-read-method");
    assert_eq!(
        args(&e),
        [("name", "a".to_string()), ("method", "12".to_string())]
    );
    assert_eq!(e.to_string(), "zip-read-method (name=a, method=12)");
    let e = ZipReadError::TooManyEntries { max: 5 };
    assert_eq!(e.code(), "zip-read-too-many");
    assert_eq!(args(&e), [("max", "5".to_string())]);
}

#[test]
fn write_zip_liest_sich_zurueck() {
    let zip = write_zip(&[
        ("plugin.toml", MANIFEST.as_bytes()),
        ("plugin.wasm", b"\0asm\x01\0\0\0"),
        ("languages/de.ftl", "a = b\n".as_bytes()),
        ("icons/x.svg", b"<svg/>"),
    ]);
    let p = Package::read(&zip).unwrap();
    assert_eq!(p.manifest.id, "ex.hallo");
    assert_eq!(p.wasm, b"\0asm\x01\0\0\0");
    assert_eq!(p.languages["de"], "a = b\n");
    assert_eq!(p.icons["x.svg"], b"<svg/>");
}

#[test]
fn write_zip_ist_bytegleich() {
    let eintraege: [(&str, &[u8]); 2] = [("a.txt", b"aaaaaaaaaa"), ("b/c.bin", &[1, 2, 3])];
    let a = write_zip(&eintraege);
    assert_eq!(a, write_zip(&eintraege));
    // Reihenfolge wie übergeben: die gelesenen Namen in beiden Richtungen.
    let namen = |zip: &[u8]| {
        let limits = ZipReadLimits {
            max_entries: 8,
            max_entry: 1 << 20,
            max_total: 1 << 20,
        };
        let z = ZipRead::open(zip, &limits).unwrap();
        (0..z.len())
            .map(|i| z.name(i).to_string())
            .collect::<Vec<_>>()
    };
    assert_eq!(namen(&a), ["a.txt", "b/c.bin"]);
    let umgekehrt = write_zip(&[eintraege[1], eintraege[0]]);
    assert_eq!(namen(&umgekehrt), ["b/c.bin", "a.txt"]);
}

/// Wortlaut und Wertnamen der Lizenzlisten-Kennungen sind fest (Programm und Werkzeuge bilden
/// danach Schlüssel und Platzhalter).
#[test]
fn lizenzlistenkennungen_sind_fest() {
    use planora_plugin_package::licenses::{CODE_LICENSES_BAD, CODE_LICENSES_TOO_LARGE};
    assert_eq!(CODE_LICENSES_BAD, "licenses-bad");
    assert_eq!(CODE_LICENSES_TOO_LARGE, "licenses-too-large");
    let e = PackageError::LicensesBad("x".into());
    assert_eq!(e.code(), "licenses-bad");
    assert_eq!(args(&e), [("error", "x".to_string())]);
    assert_eq!(e.to_string(), "licenses-bad (error=x)");
    let e = PackageError::LicensesTooLarge;
    assert_eq!(e.code(), "licenses-too-large");
    assert_eq!(args(&e), [("max_mib", "4".to_string())]);
}

#[test]
fn api_unterstuetzt_heute_1_0_und_1_1() {
    assert!(api_supported("1.0"));
    assert!(api_supported("1.1"));
    assert!(!api_supported("0.6"));
    assert!(!api_supported("1.2"));
}

/// Ein doppelter Eintrag (Restpunkte Task 1a) hat die feste Kennung `duplicate-entry` mit dem
/// Namen des Eintrags als Wert.
#[test]
fn doppelter_eintrag_hat_feste_kennung() {
    for doppelt in [
        "plugin.toml",
        "plugin.wasm",
        "signature",
        "licenses.toml",
        "languages/de.ftl",
        "icons/a.png",
    ] {
        let zip = write_zip(&[
            ("plugin.toml", MANIFEST.as_bytes()),
            ("plugin.wasm", b"\0asm\x01\0\0\0"),
            ("signature", b"s"),
            ("licenses.toml", b""),
            ("languages/de.ftl", b"a = b\n"),
            ("icons/a.png", b"i"),
            (doppelt, b"x"),
        ]);
        let e = Package::read(&zip).unwrap_err();
        assert_eq!(
            e,
            PackageError::Duplicate {
                name: doppelt.to_string()
            },
            "{doppelt}"
        );
        assert_eq!(e.code(), "duplicate-entry");
        assert_eq!(args(&e), [("name", doppelt.to_string())]);
    }
}

/// Unsichere Namen von Symbolen und Sprachdateien werden übergangen, das Paket lädt.
#[test]
fn unsichere_namen_werden_uebergangen() {
    let zip = write_zip(&[
        ("plugin.toml", MANIFEST.as_bytes()),
        ("plugin.wasm", b"\0asm\x01\0\0\0"),
        ("icons/ok-1_a.png", b"i"),
        ("icons/ok@2x.png", b"i"),
        ("icons/.versteckt", b"x"),
        ("icons/mit leer.png", b"x"),
        ("icons/a$b.png", b"x"),
        ("icons/\u{fc}mlaut.png", b"x"),
        ("languages/de.ftl", b"a = b\n"),
        ("languages/d e.ftl", b"a = b\n"),
        ("languages/..ftl", b"a = b\n"),
        ("languages/.ftl", b"a = b\n"),
    ]);
    let p = Package::read(&zip).unwrap();
    assert_eq!(
        p.icons.keys().collect::<Vec<_>>(),
        ["ok-1_a.png", "ok@2x.png"]
    );
    assert_eq!(p.languages.keys().collect::<Vec<_>>(), ["de"]);
}
