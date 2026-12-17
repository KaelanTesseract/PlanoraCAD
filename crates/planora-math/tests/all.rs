//! Alle Integrationstests dieses Crates in EINEM Testprogramm (schneller zu bauen und zu
//! linken). Die Dateien bleiben in `tests/`; neue Dateien mit
//! `python tools/bundle-tests.py` in die Liste unten eintragen.
//!
//! Einzelne Datei ausführen: `cargo nextest run -p planora-math -E 'test(/^datei::/)'`
//! oder `cargo test -p planora-math --test all datei::`.

// Jede Datei bindet ihre Hilfsmodule (`mod common;`) selbst ein, so wie früher als eigenes
// Programm. Gebündelt liegen sie darum mehrfach vor; das ist hier gewollt.
#![allow(clippy::duplicate_mod)]

// --- BEGIN Testliste (tools/bundle-tests.py) ---
#[path = "frame.rs"]
mod frame;
#[path = "math.rs"]
mod math;
#[path = "math_speaks_english.rs"]
mod math_speaks_english;
#[path = "nurbs_build.rs"]
mod nurbs_build;
#[path = "nurbs_curve.rs"]
mod nurbs_curve;
#[path = "nurbs_exact_flag.rs"]
mod nurbs_exact_flag;
#[path = "nurbs_extend_degree.rs"]
mod nurbs_extend_degree;
#[path = "nurbs_iso.rs"]
mod nurbs_iso;
#[path = "nurbs_skin.rs"]
mod nurbs_skin;
#[path = "nurbs_surface.rs"]
mod nurbs_surface;
#[path = "quadrature.rs"]
mod quadrature;
#[path = "radius_law.rs"]
mod radius_law;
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
