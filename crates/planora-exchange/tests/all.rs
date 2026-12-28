//! Alle Integrationstests dieses Crates in EINEM Testprogramm (schneller zu bauen und zu
//! linken). Die Dateien bleiben in `tests/`; neue Dateien mit
//! `python tools/bundle-tests.py` in die Liste unten eintragen.
//!
//! Einzelne Datei ausführen: `cargo nextest run -p planora-exchange -E 'test(/^datei::/)'`
//! oder `cargo test -p planora-exchange --test all datei::`.

// Jede Datei bindet ihre Hilfsmodule (`mod common;`) selbst ein, so wie früher als eigenes
// Programm. Gebündelt liegen sie darum mehrfach vor; das ist hier gewollt.
#![allow(clippy::duplicate_mod)]

// --- BEGIN Testliste (tools/bundle-tests.py) ---
#[path = "basics.rs"]
mod basics;
#[path = "bytes.rs"]
mod bytes;
#[path = "check.rs"]
mod check;
#[path = "dxf_read.rs"]
mod dxf_read;
#[path = "dxf_robust.rs"]
mod dxf_robust;
#[path = "exchange_speaks_english.rs"]
mod exchange_speaks_english;
#[path = "gltf.rs"]
mod gltf;
#[path = "image_read.rs"]
mod image_read;
#[path = "modeled_thread.rs"]
mod modeled_thread;
#[path = "obj.rs"]
mod obj;
#[path = "seam_zero.rs"]
mod seam_zero;
#[path = "shade.rs"]
mod shade;
#[path = "stage1.rs"]
mod stage1;
#[path = "stage2.rs"]
mod stage2;
#[path = "stl.rs"]
mod stl;
#[path = "svg_read.rs"]
mod svg_read;
#[path = "threemf.rs"]
mod threemf;
#[path = "zip.rs"]
mod zip;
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
