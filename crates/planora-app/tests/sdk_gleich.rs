//! Plug-ins Etappe 7, Task 6: Gleichheitstest Programm ↔ SDK.
//!
//! Das SDK (`planora-plugin`) kennt den Quelltext des Programms nicht und führt darum eine eigene
//! Tabelle der Fehlerkennungen und Grenzen (`planora_plugin::limits`), nach der sich auch sein
//! Test-Host richtet. Dieser Test hält sie gleich mit den Werten des Programms
//! (`planora_app::plugin_contract`) und schlägt bei jeder Abweichung fehl.

use std::collections::{BTreeMap, BTreeSet};

/// Die Kennungen als Menge; doppelte sind schon ein Fehler.
fn set(codes: &[&'static str]) -> BTreeSet<&'static str> {
    let s: BTreeSet<_> = codes.iter().copied().collect();
    assert_eq!(s.len(), codes.len(), "doppelte Kennung in {codes:?}");
    s
}

/// Die Grenzen als Tabelle; doppelte Namen sind schon ein Fehler.
fn map(limits: &[(&'static str, u64)]) -> BTreeMap<&'static str, u64> {
    let m: BTreeMap<_, _> = limits.iter().copied().collect();
    assert_eq!(m.len(), limits.len(), "doppelter Name in {limits:?}");
    m
}

/// Jede Abweichung zweier Tabellen als Zeile: nur im SDK, nur im Programm, oder beide Werte.
fn differences(sdk: &BTreeMap<&str, u64>, program: &BTreeMap<&str, u64>) -> Vec<String> {
    let names: BTreeSet<&str> = sdk.keys().chain(program.keys()).copied().collect();
    names
        .into_iter()
        .filter_map(|n| match (sdk.get(n), program.get(n)) {
            (Some(a), Some(b)) if a == b => None,
            (Some(a), Some(b)) => Some(format!("{n}: SDK {a}, Programm {b}")),
            (Some(a), None) => Some(format!("{n}: SDK {a}, Programm fehlt")),
            (None, Some(b)) => Some(format!("{n}: SDK fehlt, Programm {b}")),
            (None, None) => None,
        })
        .collect()
}

#[test]
fn kennungen_gleich() {
    let sdk = set(planora_plugin::limits::CODES);
    let program = set(planora_app::plugin_contract::CODES);
    let mut bad: Vec<String> = sdk
        .difference(&program)
        .map(|c| format!("{c}: im SDK, Programm fehlt"))
        .collect();
    bad.extend(
        program
            .difference(&sdk)
            .map(|c| format!("{c}: im Programm, SDK fehlt")),
    );
    assert!(
        bad.is_empty(),
        "Kennungen weichen ab (sdk/planora-plugin/src/limits.rs):\n{}",
        bad.join("\n")
    );
    assert_eq!(sdk, program);
}

#[test]
fn grenzen_gleich() {
    let sdk = map(planora_plugin::limits::LIMITS);
    let program = map(planora_app::plugin_contract::LIMITS);
    let bad = differences(&sdk, &program);
    assert!(
        bad.is_empty(),
        "Grenzen weichen ab (sdk/planora-plugin/src/limits.rs):\n{}",
        bad.join("\n")
    );
    assert_eq!(sdk, program);
}

/// Die Grenzen der Verbund-Anleitung im SDK sind die Konstanten der Baufunktion
/// (`planora-compound`), nicht nur die des Vertrags.
#[test]
fn verbund_grenzen_gleich_planora_compound() {
    let sdk = map(planora_plugin::limits::LIMITS);
    let erwartet = [
        ("compound-steps", planora_compound::MAX_STEPS as u64),
        ("compound-copies", planora_compound::MAX_COPIES as u64),
        (
            "compound-edge-picks",
            planora_compound::MAX_EDGE_PICKS as u64,
        ),
        ("compound-key-chars", planora_compound::MAX_KEY_CHARS as u64),
        ("taper-deg", planora_compound::MAX_TAPER_DEG as u64),
    ];
    for (name, wert) in erwartet {
        assert_eq!(sdk.get(name), Some(&wert), "{name}");
    }
}

/// Die Meldung nennt jeden abweichenden Namen mit beiden Werten.
#[test]
fn abweichung_nennt_beide_werte() {
    let sdk = map(&[("max-a", 1), ("max-b", 2), ("max-c", 3)]);
    let program = map(&[("max-a", 1), ("max-b", 5), ("max-d", 4)]);
    assert_eq!(
        differences(&sdk, &program),
        [
            "max-b: SDK 2, Programm 5",
            "max-c: SDK 3, Programm fehlt",
            "max-d: SDK fehlt, Programm 4",
        ]
    );
}

/// Die WIT-Datei teilen SDK und Programm (`planora-plugin-api` bindet die Datei des SDK ein);
/// verglichen werden darum die Fassungen: die des Vertrags in den Namen der Schnittstellen, mit
/// der das Programm die Importe bindet, und `api` (Ruling 10).
#[test]
fn vertrag_gleich() {
    assert_eq!(
        planora_plugin::CONTRACT_VERSION,
        planora_plugin_host::runtime::VERTRAG,
        "Vertragsfassung SDK ↔ Programm"
    );
    assert_eq!(
        planora_plugin::API_VERSION,
        planora_plugin_api::API_VERSION,
        "api SDK ↔ Programm"
    );
    let package = format!(
        "package planora:plugin@{};",
        planora_plugin::CONTRACT_VERSION
    );
    assert!(
        planora_plugin_api::WIT.lines().any(|l| l.trim() == package),
        "die WIT des Programms nennt nicht `{package}`"
    );
}

/// Jeder Eintrag aus `NOT_EMULATED` steht wörtlich im Abschnitt „Test-Host: nicht nachgebildet“
/// der Entwickler-Doku.
#[test]
fn nicht_nachgebildet_steht_in_der_doku() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../docs/plugins/entwickler.md"
    );
    let doc = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{path}: {e}"));
    let start = doc
        .find("## Test-Host: nicht nachgebildet")
        .expect("Abschnitt „Test-Host: nicht nachgebildet“ in docs/plugins/entwickler.md");
    let rest = &doc[start + 3..];
    let section = &rest[..rest.find("\n## ").unwrap_or(rest.len())];
    let missing: Vec<&str> = planora_plugin::test_host::NOT_EMULATED
        .iter()
        .copied()
        .filter(|e| !section.contains(e))
        .collect();
    assert!(
        missing.is_empty(),
        "fehlt im Abschnitt „Test-Host: nicht nachgebildet“:\n{}",
        missing.join("\n")
    );
}
