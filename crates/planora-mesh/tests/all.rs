//! Alle Integrationstests dieses Crates in EINEM Testprogramm (schneller zu bauen und zu
//! linken). Die Dateien bleiben in `tests/`; neue Dateien mit
//! `python tools/bundle-tests.py` in die Liste unten eintragen.
//!
//! Einzelne Datei ausführen: `cargo nextest run -p planora-mesh -E 'test(/^datei::/)'`
//! oder `cargo test -p planora-mesh --test all datei::`.

// Jede Datei bindet ihre Hilfsmodule (`mod common;`) selbst ein, so wie früher als eigenes
// Programm. Gebündelt liegen sie darum mehrfach vor; das ist hier gewollt.
#![allow(clippy::duplicate_mod)]

// --- BEGIN Testliste (tools/bundle-tests.py) ---
#[path = "blend_build_volume.rs"]
mod blend_build_volume;
#[path = "blend_chain_volume.rs"]
mod blend_chain_volume;
#[path = "blend_corner_volume.rs"]
mod blend_corner_volume;
#[path = "blend_corners_general.rs"]
mod blend_corners_general;
#[path = "blend_freeform_holes.rs"]
mod blend_freeform_holes;
#[path = "blend_freeform_volume.rs"]
mod blend_freeform_volume;
#[path = "blend_mixed.rs"]
mod blend_mixed;
#[path = "blend_notch.rs"]
mod blend_notch;
#[path = "blend_stage1.rs"]
mod blend_stage1;
#[path = "blend_stage1_fixes.rs"]
mod blend_stage1_fixes;
#[path = "blend_stage2.rs"]
mod blend_stage2;
#[path = "blend_stage3.rs"]
mod blend_stage3;
#[path = "blend_variable.rs"]
mod blend_variable;
#[path = "boolean_curved.rs"]
mod boolean_curved;
#[path = "boolean_planar.rs"]
mod boolean_planar;
#[path = "boolean_properties.rs"]
mod boolean_properties;
#[path = "coarse_outline.rs"]
mod coarse_outline;
#[path = "general_position.rs"]
mod general_position;
#[path = "inside.rs"]
mod inside;
#[path = "inside_timing.rs"]
mod inside_timing;
#[path = "known_mesh_bugs.rs"]
mod known_mesh_bugs;
#[path = "mass.rs"]
mod mass;
#[path = "mesh_speaks_english.rs"]
mod mesh_speaks_english;
#[path = "mesh_uv.rs"]
mod mesh_uv;
#[path = "narrow_strip.rs"]
mod narrow_strip;
#[path = "nonmanifold_mesh.rs"]
mod nonmanifold_mesh;
#[path = "nurbs_boolean.rs"]
mod nurbs_boolean;
#[path = "nurbs_boolean_full.rs"]
mod nurbs_boolean_full;
#[path = "nurbs_boolean_robust.rs"]
mod nurbs_boolean_robust;
#[path = "nurbs_extrude.rs"]
mod nurbs_extrude;
#[path = "nurbs_mesh.rs"]
mod nurbs_mesh;
#[path = "nurbs_mesh_fins.rs"]
mod nurbs_mesh_fins;
#[path = "properties.rs"]
mod properties;
#[path = "scale_boolean.rs"]
mod scale_boolean;
#[path = "tessellate.rs"]
mod tessellate;
#[path = "tessellate_golden.rs"]
mod tessellate_golden;
#[path = "thread_flanks.rs"]
mod thread_flanks;
#[path = "thread_mesh.rs"]
mod thread_mesh;
#[path = "thread_seams.rs"]
mod thread_seams;
#[path = "transforms.rs"]
mod transforms;
#[path = "trimmed.rs"]
mod trimmed;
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
