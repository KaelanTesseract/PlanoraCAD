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
    assert_eq!(a.to_toml(), a.to_toml());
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
