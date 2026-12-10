//! Das SDK hängt von keiner GPL-Crate ab: Plug-in-Autoren dürfen es ohne GPL einbinden. Das
//! Merkmal `kern` ist die einzige Ausnahme (Pfad-Abhängigkeiten auf den Kern des Programms, nur im
//! Repo): Es ist aus, solange die Abhängigkeiten geprüft werden; ein zweiter Test stellt sicher,
//! dass nur dieses Merkmal die GPL-Crates holt.

use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::process::Command;

#[test]
fn sdk_haengt_von_keiner_gpl_crate_ab() {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR")).join("../Cargo.toml");
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
    // Erst ohne Netz aus dem Cache (so scheitert der Test nicht an fehlendem Netz); fehlt dort
    // etwas, ein zweiter Versuch mit Netz. `--locked`: Beide prüfen genau die Fassungen aus
    // `sdk/Cargo.lock`, keiner löst neu auf.
    let aufruf = |offline: bool| {
        let mut c = Command::new(&cargo);
        c.args([
            "metadata",
            "--format-version",
            "1",
            "--features",
            "test-host",
            "--locked",
            "--manifest-path",
        ])
        .arg(&manifest);
        if offline {
            c.arg("--offline");
        }
        c.output().expect("cargo metadata startet")
    };
    let offline = aufruf(true);
    let out = if offline.status.success() {
        offline
    } else {
        let online = aufruf(false);
        assert!(
            online.status.success(),
            "ohne Netz:\n{}\nmit Netz:\n{}",
            String::from_utf8_lossy(&offline.stderr),
            String::from_utf8_lossy(&online.stderr)
        );
        online
    };
    let meta: Value = serde_json::from_slice(&out.stdout).expect("JSON");

    // Name und Lizenz je Paketkennung.
    let mut pakete: HashMap<&str, (&str, Option<&str>)> = HashMap::new();
    for p in meta["packages"].as_array().unwrap() {
        pakete.insert(
            p["id"].as_str().unwrap(),
            (p["name"].as_str().unwrap(), p["license"].as_str()),
        );
    }
    // Knoten mit ihren normalen Abhängigkeiten (Entwicklungs- und Bauabhängigkeiten zählen nicht).
    let mut kanten: HashMap<&str, Vec<&str>> = HashMap::new();
    for n in meta["resolve"]["nodes"].as_array().unwrap() {
        let normal = n["deps"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|d| {
                d["dep_kinds"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|k| k["kind"].is_null())
            })
            .map(|d| d["pkg"].as_str().unwrap())
            .collect();
        kanten.insert(n["id"].as_str().unwrap(), normal);
    }

    let start = *pakete
        .iter()
        .find(|(_, (name, _))| *name == "planora-plugin")
        .expect("planora-plugin im Arbeitsbereich")
        .0;
    let mut besucht: HashSet<&str> = HashSet::new();
    let mut offen = vec![start];
    while let Some(id) = offen.pop() {
        if !besucht.insert(id) {
            continue;
        }
        let (name, lizenz) = pakete[id];
        let lizenz = lizenz.unwrap_or_else(|| panic!("{name} ohne Lizenzangabe"));
        assert!(!lizenz.contains("GPL"), "{name} steht unter {lizenz}");
        if name == "planora-plugin" || name == "planora-plugin-draw" {
            assert_eq!(lizenz, "MIT OR Apache-2.0", "{name}");
        }
        offen.extend(kanten[id].iter().copied());
    }
    let namen: HashSet<&str> = besucht.iter().map(|id| pakete[id].0).collect();
    assert!(namen.contains("planora-plugin-draw"));
    assert!(!namen.contains("planora-plugin-package"));
    // Ohne das Merkmal `kern` kommt keine Crate des Programms hinein.
    for gpl in [
        "planora-compound",
        "planora-kernel",
        "planora-math",
        "planora-measure",
    ] {
        assert!(!namen.contains(gpl), "{gpl} gehört nur zum Merkmal kern");
    }
}
