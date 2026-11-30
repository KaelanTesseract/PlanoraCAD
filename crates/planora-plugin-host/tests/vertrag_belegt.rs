//! Beweis vor dem Einfrieren (Plug-ins Etappe 7, Task 18): Jeder Import und jeder Export des
//! Vertrags ist in einem Test des Programms aufgerufen und geprüft.
//!
//! `tests/data/vertrag-belegt.toml` ordnet jeder WIT-Funktion mindestens einen Test zu
//! (`"<schnittstelle>.<funktion>"` für Importe, `"export.<name>"` für Exporte, Namen ohne `%`).
//! Die Funktionen liest `wit-parser` aus [`planora_plugin_api::WIT`]; so zählen Klammern in
//! Kommentaren oder `%`-Namen nicht falsch.
//!
//! Als Beweis zählen nur Tests des Programms (`crates/planora-app/tests`,
//! `crates/planora-plugin-host/tests`), deren Datei ein echtes Plug-in lädt (ein Beispiel oder
//! `test-faelle`, über einen der Lade-Helfer in [`LADE_HELFER`]). Tests des Test-Hosts (`sdk/`,
//! `plugins/*/tests`) zählen nicht: Sie prüfen das Plug-in, nicht das Programm.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// Ordner, deren Tests als Beweis zählen (relativ zur Wurzel des Arbeitsbereichs).
const BEWEIS_ORDNER: &[&str] = &[
    "crates/planora-app/tests/",
    "crates/planora-plugin-host/tests/",
];

/// Die erlaubten Lade-Helfer: Eine Datei mit einem Beweis ruft mindestens einen davon auf. Jeder
/// installiert oder lädt ein Paket aus `tests/data` (ein Beispiel oder `test-faelle`) in das
/// echte Programm (`PluginHost`, `Instance` oder die App).
const LADE_HELFER: &[&str] = &[
    // planora-plugin-host/tests
    "laden(",
    "starten(",
    "gestartet(",
    "paket(",
    "faelle(",
    "faelle_von(",
    "faelle_gestartet(",
    "faelle_mit_diensten(",
    // planora-app/tests (je Datei eigene Helfer oder `common::plugin_rig`)
    "orte(",
    "arbeitsbereich(",
    "arbeitsbereich_mit(",
    "harness(",
    "rig(",
    "rig_with(",
    "rig_mit(",
    "rig_pakete(",
    "rig_modellrecht(",
    "rig_fenster(",
    "flaeche(",
    "zahnrad(",
];

/// Die Wurzel des Arbeitsbereichs.
fn wurzel() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap()
}

/// Alle Funktionen des Vertrags: Importe als `schnittstelle.funktion`, Exporte als
/// `export.name`.
fn vertrag() -> BTreeSet<String> {
    let mut resolve = wit_parser::Resolve::default();
    let paket = resolve
        .push_str("plugin.wit", planora_plugin_api::WIT)
        .unwrap();
    let welt = resolve.select_world(&[paket], Some("plugin")).unwrap();
    let welt = &resolve.worlds[welt];
    let mut out = BTreeSet::new();
    for item in welt.imports.values() {
        if let wit_parser::WorldItem::Interface { id, .. } = item {
            let i = &resolve.interfaces[*id];
            let name = i.name.clone().unwrap();
            for f in i.functions.keys() {
                out.insert(format!("{name}.{f}"));
            }
        }
    }
    for item in welt.exports.values() {
        match item {
            wit_parser::WorldItem::Function(f) => {
                out.insert(format!("export.{}", f.name));
            }
            other => panic!("unerwarteter Export {other:?}"),
        }
    }
    out
}

/// Die Tabelle der Belege.
fn tabelle() -> BTreeMap<String, Vec<String>> {
    let pfad = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/vertrag-belegt.toml");
    toml::from_str(&std::fs::read_to_string(pfad).unwrap()).unwrap()
}

/// Gibt es `fn <name>(` als Test in `datei` (relativ zur Wurzel), und lädt die Datei ein
/// echtes Plug-in? Sonst der Grund.
fn beleg_pruefen(beleg: &str) -> Result<(), String> {
    let (datei, test) = beleg
        .split_once("::")
        .ok_or_else(|| format!("{beleg}: Form „datei::test“ fehlt"))?;
    if !BEWEIS_ORDNER.iter().any(|o| datei.starts_with(o)) || datei.contains("..") {
        return Err(format!(
            "{beleg}: zählt nicht als Beweis (nur Tests in {BEWEIS_ORDNER:?})"
        ));
    }
    let text = std::fs::read_to_string(wurzel().join(datei))
        .map_err(|e| format!("{beleg}: Datei nicht lesbar ({e})"))?;
    // Der Test steht als `fn <name>(` mit `#[test]` davor.
    let kopf = format!("fn {test}(");
    let mut gefunden = false;
    let zeilen: Vec<&str> = text.lines().collect();
    for (i, z) in zeilen.iter().enumerate() {
        if z.trim_start().starts_with(&kopf) {
            let davor = zeilen[..i]
                .iter()
                .rev()
                .take_while(|z| {
                    z.trim_start().starts_with("#[") || z.trim_start().starts_with("//")
                })
                .any(|z| z.trim_start().starts_with("#[test]"));
            if davor {
                gefunden = true;
                break;
            }
        }
    }
    if !gefunden {
        return Err(format!("{beleg}: kein #[test] fn {test}( in {datei}"));
    }
    if !LADE_HELFER.iter().any(|h| {
        text.match_indices(h).any(|(i, _)| {
            // Ein Aufruf, kein Teil eines längeren Namens (`mit_flaeche(` ist nicht `flaeche(`).
            text[..i]
                .chars()
                .next_back()
                .is_none_or(|c| !(c.is_alphanumeric() || c == '_'))
        })
    }) {
        return Err(format!(
            "{beleg}: {datei} lädt kein Plug-in über einen Lade-Helfer ({LADE_HELFER:?})"
        ));
    }
    Ok(())
}

#[test]
fn jeder_aufruf_ist_belegt() {
    let vertrag = vertrag();
    // 75 Importe und 23 Exporte (Vertrag 0.6); ein Parser, der weniger findet, beweist nichts.
    assert_eq!(vertrag.len(), 98, "{vertrag:?}");
    assert!(vertrag.contains("folder.list") && vertrag.contains("bodies.own"));
    assert!(vertrag.contains("export.on-result") && vertrag.contains("ui.progress"));
    let tabelle = tabelle();
    let luecken: Vec<&String> = vertrag
        .iter()
        .filter(|f| tabelle.get(*f).is_none_or(|t| t.is_empty()))
        .collect();
    let fremd: Vec<&String> = tabelle.keys().filter(|k| !vertrag.contains(*k)).collect();
    assert!(
        luecken.is_empty() && fremd.is_empty(),
        "{} Lücken ohne Beleg:\n  {}\nEinträge ohne Funktion im Vertrag: {fremd:?}",
        luecken.len(),
        luecken
            .iter()
            .map(|s| s.as_str())
            .collect::<Vec<_>>()
            .join("\n  ")
    );
}

#[test]
fn belegte_tests_gibt_es() {
    let fehler: Vec<String> = tabelle()
        .values()
        .flatten()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .filter_map(|b| beleg_pruefen(b).err())
        .collect();
    assert!(fehler.is_empty(), "{}", fehler.join("\n"));
}

/// Gegenprobe der Prüfung selbst: Ein Test des Test-Hosts, ein fehlender Test und eine Datei
/// ohne Lade-Helfer zählen nicht.
#[test]
fn beleg_pruefung_lehnt_ab() {
    assert!(beleg_pruefen("sdk/planora-plugin/tests/test_host_ui.rs::irgendwas").is_err());
    assert!(beleg_pruefen("plugins/test-faelle/tests/test_host.rs::irgendwas").is_err());
    assert!(beleg_pruefen("crates/planora-plugin-host/tests/host.rs::gibt_es_nicht").is_err());
    // `package.rs` liest Pakete, startet aber keines.
    assert!(beleg_pruefen("crates/planora-plugin-host/tests/package.rs::manifest_ok").is_err());
    assert!(
        beleg_pruefen("crates/planora-plugin-host/tests/host.rs::start_registers_commands").is_ok()
    );
}
