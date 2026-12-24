//! Alle Integrationstests dieses Crates in EINEM Testprogramm (schneller zu bauen und zu
//! linken). Die Dateien bleiben in `tests/`; neue Dateien mit
//! `python tools/bundle-tests.py` in die Liste unten eintragen.
//!
//! Einzelne Datei ausführen: `cargo nextest run -p planora-measure -E 'test(/^datei::/)'`
//! oder `cargo test -p planora-measure --test all datei::`.

// Jede Datei bindet ihre Hilfsmodule (`mod common;`) selbst ein, so wie früher als eigenes
// Programm. Gebündelt liegen sie darum mehrfach vor; das ist hier gewollt.
#![allow(clippy::duplicate_mod)]

// --- BEGIN Testliste (tools/bundle-tests.py) ---
#[path = "angle.rs"]
mod angle;
#[path = "closest.rs"]
mod closest;
#[path = "closest_cache.rs"]
mod closest_cache;
#[path = "closest_counters.rs"]
mod closest_counters;
#[path = "closest_perf.rs"]
mod closest_perf;
#[path = "elliptic.rs"]
mod elliptic;
#[path = "mass.rs"]
mod mass;
#[path = "mass_passes.rs"]
mod mass_passes;
#[path = "mass_perf.rs"]
mod mass_perf;
#[path = "nonmanifold_mass.rs"]
mod nonmanifold_mass;
#[path = "periodic_holes.rs"]
mod periodic_holes;
#[path = "point_distance.rs"]
mod point_distance;
#[path = "scaled_extent.rs"]
mod scaled_extent;
#[path = "section.rs"]
mod section;
#[path = "values.rs"]
mod values;
#[path = "values_perf.rs"]
mod values_perf;
#[path = "vertex_loop.rs"]
mod vertex_loop;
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
