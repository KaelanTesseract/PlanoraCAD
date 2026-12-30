//! Alle Integrationstests dieses Crates in EINEM Testprogramm (schneller zu bauen und zu
//! linken). Die Dateien bleiben in `tests/`; neue Dateien mit
//! `python tools/bundle-tests.py` in die Liste unten eintragen.
//!
//! Einzelne Datei ausführen: `cargo nextest run -p planora-step -E 'test(/^datei::/)'`
//! oder `cargo test -p planora-step --test all datei::`.

// Jede Datei bindet ihre Hilfsmodule (`mod common;`) selbst ein, so wie früher als eigenes
// Programm. Gebündelt liegen sie darum mehrfach vor; das ist hier gewollt.
#![allow(clippy::duplicate_mod)]

// --- BEGIN Testliste (tools/bundle-tests.py) ---
#[path = "basics.rs"]
mod basics;
#[path = "cone.rs"]
mod cone;
#[path = "curved.rs"]
mod curved;
#[path = "elliptic.rs"]
mod elliptic;
#[path = "entities.rs"]
mod entities;
#[path = "freeform.rs"]
mod freeform;
#[path = "gate.rs"]
mod gate;
#[path = "min_radius_step.rs"]
mod min_radius_step;
#[path = "model.rs"]
mod model;
#[path = "modeled_thread.rs"]
mod modeled_thread;
#[path = "nonmanifold.rs"]
mod nonmanifold;
#[path = "read_assembly.rs"]
mod read_assembly;
#[path = "read_exact_quadric.rs"]
mod read_exact_quadric;
#[path = "read_geometry.rs"]
mod read_geometry;
#[path = "read_heal.rs"]
mod read_heal;
#[path = "read_heal_occ.rs"]
mod read_heal_occ;
#[path = "read_hostile.rs"]
mod read_hostile;
#[path = "read_import.rs"]
mod read_import;
#[path = "read_parse.rs"]
mod read_parse;
#[path = "read_seams.rs"]
mod read_seams;
#[path = "read_seams_cases.rs"]
mod read_seams_cases;
#[path = "read_splines.rs"]
mod read_splines;
#[path = "read_topology.rs"]
mod read_topology;
#[path = "read_weld.rs"]
mod read_weld;
#[path = "reader.rs"]
mod reader;
#[path = "roundtrip.rs"]
mod roundtrip;
#[path = "stage1.rs"]
mod stage1;
#[path = "stage2.rs"]
mod stage2;
#[path = "stage3.rs"]
mod stage3;
#[path = "step_speaks_english.rs"]
mod step_speaks_english;
#[path = "voids.rs"]
mod voids;
#[path = "writer.rs"]
mod writer;
// --- END Testliste ---

/// Schlägt fehl, wenn eine Datei in `tests/` nicht in der Liste oben steht (sie liefe sonst
/// nie). Abhilfe: `python tools/bundle-tests.py`.
#[test]
fn all_test_files_are_listed() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests");
    let listed = include_str!("all.rs");
    let mut missing = Vec::new();
    for entry in std::fs::read_dir(&dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().and_then(|e| e.to_str()) != Some("rs") {
            continue;
        }
        let stem = path.file_stem().unwrap().to_str().unwrap().to_owned();
        if stem == "all" {
            continue;
        }
        let own_allocator = std::fs::read_to_string(&path)
            .unwrap()
            .contains("#[global_allocator]");
        if !own_allocator && !listed.contains(&format!("mod {stem};")) {
            missing.push(stem);
        }
    }
    assert!(
        missing.is_empty(),
        "nicht in tests/all.rs eingetragen: {missing:?} - bitte `python tools/bundle-tests.py`"
    );
}
