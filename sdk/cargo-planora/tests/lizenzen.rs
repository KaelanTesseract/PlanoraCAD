//! Die Lizenzliste aus `cargo metadata`: Fixtures mit Paketordnern unter `tests/data/`.

use cargo_metadata::Metadata;
use cargo_planora::collect;
use std::path::Path;

fn laden(datei: &str) -> Metadata {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data");
    let wurzel = data.to_string_lossy().replace('\\', "/");
    let text = std::fs::read_to_string(data.join(datei))
        .unwrap()
        .replace("@DATA@/pakete", &format!("{wurzel}/pakete"))
        .replace("@DATA@", &wurzel);
    serde_json::from_str(&text).unwrap()
}

fn plugin(meta: &Metadata) -> &cargo_metadata::PackageId {
    &meta
        .packages
        .iter()
        .find(|p| p.name.as_str() == "plugin")
        .unwrap()
        .id
}

#[test]
fn lizenzliste_aus_metadaten() {
    let meta = laden("metadata.json");
    let liste = collect(&meta, plugin(&meta));
    let namen: Vec<&str> = liste.libraries.iter().map(|l| l.name.as_str()).collect();
    // c (nur Test), bd (nur Bau) und das Plug-in selbst fehlen.
    assert_eq!(namen, ["a", "b"]);
    let a = &liste.libraries[0];
    assert_eq!((a.version.as_str(), a.license.as_str()), ("1.0.0", "MIT"));
    assert_eq!(a.text, "MIT License\n\nCopyright (c) a\n");
    let b = &liste.libraries[1];
    assert_eq!(b.license, "Apache-2.0 OR MIT");
    // Beide Texte, sortiert nach Dateiname, durch eine Leerzeile getrennt; README zählt nicht.
    assert_eq!(b.text, "Apache License text of b\n\nMIT text of b\n");
}

#[test]
fn lizenzliste_ist_stabil() {
    let meta = laden("metadata.json");
    let a = collect(&meta, plugin(&meta));
    assert_eq!(a, collect(&meta, plugin(&meta)));
    assert_eq!(
        a.to_toml(),
        r#"[[library]]
name = "a"
version = "1.0.0"
license = "MIT"
text = """
MIT License

Copyright (c) a
"""

[[library]]
name = "b"
version = "0.2.1"
license = "Apache-2.0 OR MIT"
text = """
Apache License text of b

MIT text of b
"""
"#
    );
}

#[test]
fn bibliothek_ohne_text() {
    let meta = laden("metadata-weitere.json");
    let liste = collect(&meta, plugin(&meta));
    let d = liste.libraries.iter().find(|l| l.name == "d").unwrap();
    assert_eq!(d.text, "");
    assert_eq!(d.license, "");
}

#[test]
fn mittelbare_abhaengigkeit_und_license_file() {
    let meta = laden("metadata-weitere.json");
    let liste = collect(&meta, plugin(&meta));
    let namen: Vec<&str> = liste.libraries.iter().map(|l| l.name.as_str()).collect();
    // f kommt über a; bd ist nur Bau-Abhängigkeit von a.
    assert_eq!(namen, ["a", "d", "f"]);
    let f = &liste.libraries[2];
    assert_eq!(f.text, "Eigene Lizenzdatei von f\n");
}

/// Eine zu große Liste wird nicht abgelehnt: Die längsten Texte werden gekürzt und tragen den
/// Hinweis, kurze bleiben ganz, und das Ergebnis passt in 4 MiB.
#[test]
fn zu_grosse_liste_wird_gekuerzt() {
    use cargo_planora::{HINWEIS_GEKUERZT, kuerzen};
    use planora_plugin_package::license_list::MAX_LICENSES;
    use planora_plugin_package::{Library, LicenseList};
    let lib = |name: &str, text: String| Library {
        name: name.into(),
        version: "1.0.0".into(),
        license: "MIT".into(),
        text,
    };
    let mut libraries: Vec<Library> = (0..12)
        .map(|i| {
            lib(
                &format!("gross{i:02}"),
                "Ä \"x\"
"
                .repeat(60_000),
            )
        })
        .collect();
    libraries.push(lib(
        "klein",
        "MIT kurz
"
        .into(),
    ));
    let mut liste = LicenseList { libraries };
    assert!(liste.to_toml().len() as u64 > MAX_LICENSES);
    assert!(kuerzen(&mut liste, MAX_LICENSES as usize));
    let toml = liste.to_toml();
    assert!(toml.len() as u64 <= MAX_LICENSES, "{}", toml.len());
    // Nicht viel weniger als erlaubt: gekürzt wird nur so viel wie nötig.
    assert!(
        toml.len() as u64 > MAX_LICENSES - (256 << 10),
        "{}",
        toml.len()
    );
    assert_eq!(LicenseList::parse(&toml).unwrap(), liste);
    let klein = liste.libraries.iter().find(|l| l.name == "klein").unwrap();
    assert_eq!(
        klein.text,
        "MIT kurz
"
    );
    for l in liste.libraries.iter().filter(|l| l.name != "klein") {
        assert!(l.text.ends_with(HINWEIS_GEKUERZT), "{}", l.name);
        assert!(
            l.text.starts_with(
                "Ä \"x\"
Ä"
            ),
            "{}",
            l.name
        );
    }
    // Eine kleine Liste bleibt, wie sie ist.
    let mut klein = LicenseList {
        libraries: vec![lib(
            "a",
            "Text
"
            .into(),
        )],
    };
    let vorher = klein.clone();
    assert!(!kuerzen(&mut klein, MAX_LICENSES as usize));
    assert_eq!(klein, vorher);
}
