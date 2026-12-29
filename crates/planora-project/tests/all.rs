//! Alle Integrationstests dieses Crates in EINEM Testprogramm (schneller zu bauen und zu
//! linken). Die Dateien bleiben in `tests/`; neue Dateien mit
//! `python tools/bundle-tests.py` in die Liste unten eintragen.
//!
//! Einzelne Datei ausführen: `cargo nextest run -p planora-project -E 'test(/^datei::/)'`
//! oder `cargo test -p planora-project --test all datei::`.

// Jede Datei bindet ihre Hilfsmodule (`mod common;`) selbst ein, so wie früher als eigenes
// Programm. Gebündelt liegen sie darum mehrfach vor; das ist hier gewollt.
#![allow(clippy::duplicate_mod)]

// --- BEGIN Testliste (tools/bundle-tests.py) ---
#[path = "base64.rs"]
mod base64;
#[path = "blend_roundtrip.rs"]
mod blend_roundtrip;
#[path = "canvas_format.rs"]
mod canvas_format;
#[path = "centerline_format.rs"]
mod centerline_format;
#[path = "config_catalog_hint.rs"]
mod config_catalog_hint;
#[path = "config_detached.rs"]
mod config_detached;
#[path = "config_drawing_author.rs"]
mod config_drawing_author;
#[path = "config_favorites.rs"]
mod config_favorites;
#[path = "config_hidden_objects.rs"]
mod config_hidden_objects;
#[path = "config_keys.rs"]
mod config_keys;
#[path = "config_language.rs"]
mod config_language;
#[path = "config_length_unit.rs"]
mod config_length_unit;
#[path = "config_main_window.rs"]
mod config_main_window;
#[path = "config_material.rs"]
mod config_material;
#[path = "config_measure.rs"]
mod config_measure;
#[path = "config_plugin_dev.rs"]
mod config_plugin_dev;
#[path = "config_plugins.rs"]
mod config_plugins;
#[path = "config_sketch_grid.rs"]
mod config_sketch_grid;
#[path = "config_theme.rs"]
mod config_theme;
#[path = "config_unknown_fields.rs"]
mod config_unknown_fields;
#[path = "config_update.rs"]
mod config_update;
#[path = "config_verbose.rs"]
mod config_verbose;
#[path = "custom_threads.rs"]
mod custom_threads;
#[path = "dimensions_format.rs"]
mod dimensions_format;
#[path = "docstore.rs"]
mod docstore;
#[path = "drawings_format.rs"]
mod drawings_format;
#[path = "elliptic_arc_format.rs"]
mod elliptic_arc_format;
#[path = "fillet_format.rs"]
mod fillet_format;
#[path = "format.rs"]
mod format;
#[path = "format16.rs"]
mod format16;
#[path = "format18_text.rs"]
mod format18_text;
#[path = "format2.rs"]
mod format2;
#[path = "format20.rs"]
mod format20;
#[path = "format21.rs"]
mod format21;
#[path = "format22.rs"]
mod format22;
#[path = "format3.rs"]
mod format3;
#[path = "format43.rs"]
mod format43;
#[path = "format44.rs"]
mod format44;
#[path = "format45.rs"]
mod format45;
#[path = "format_17.rs"]
mod format_17;
#[path = "format_23.rs"]
mod format_23;
#[path = "format_25.rs"]
mod format_25;
#[path = "format_27.rs"]
mod format_27;
#[path = "format_28.rs"]
mod format_28;
#[path = "format_29.rs"]
mod format_29;
#[path = "format_30.rs"]
mod format_30;
#[path = "format_31.rs"]
mod format_31;
#[path = "format_32.rs"]
mod format_32;
#[path = "format_33.rs"]
mod format_33;
#[path = "format_34.rs"]
mod format_34;
#[path = "format_35.rs"]
mod format_35;
#[path = "format_35_revolve.rs"]
mod format_35_revolve;
#[path = "format_36_axes.rs"]
mod format_36_axes;
#[path = "format_37_selection_sets.rs"]
mod format_37_selection_sets;
#[path = "format_38_planes.rs"]
mod format_38_planes;
#[path = "format_39_points.rs"]
mod format_39_points;
#[path = "format_40_named_views.rs"]
mod format_40_named_views;
#[path = "format_41_ucs.rs"]
mod format_41_ucs;
#[path = "format_42_axes.rs"]
mod format_42_axes;
#[path = "format_46_hole.rs"]
mod format_46_hole;
#[path = "format_47_bodies.rs"]
mod format_47_bodies;
#[path = "format_48_split.rs"]
mod format_48_split;
#[path = "format_49_thread.rs"]
mod format_49_thread;
#[path = "format_50_move_faces.rs"]
mod format_50_move_faces;
#[path = "format_51_taper.rs"]
mod format_51_taper;
#[path = "format_52_pattern.rs"]
mod format_52_pattern;
#[path = "format_53_modeled.rs"]
mod format_53_modeled;
#[path = "format_54_drawing_tools.rs"]
mod format_54_drawing_tools;
#[path = "format_54_kept_points.rs"]
mod format_54_kept_points;
#[path = "format_54_projected_axis.rs"]
mod format_54_projected_axis;
#[path = "format_voll.rs"]
mod format_voll;
#[path = "fsutil.rs"]
mod fsutil;
#[path = "library.rs"]
mod library;
#[path = "main_branch_label.rs"]
mod main_branch_label;
#[path = "nurbs_roundtrip.rs"]
mod nurbs_roundtrip;
#[path = "offset_format.rs"]
mod offset_format;
#[path = "parameter_format.rs"]
mod parameter_format;
#[path = "parts_format.rs"]
mod parts_format;
#[path = "plugin_koerper.rs"]
mod plugin_koerper;
#[path = "plugin_sections.rs"]
mod plugin_sections;
#[path = "profile_format.rs"]
mod profile_format;
#[path = "project_speaks_english.rs"]
mod project_speaks_english;
#[path = "rollbacks_format.rs"]
mod rollbacks_format;
#[path = "s5_format.rs"]
mod s5_format;
#[path = "section_format.rs"]
mod section_format;
#[path = "sheet_format.rs"]
mod sheet_format;
#[path = "step_format.rs"]
mod step_format;
#[path = "units_format.rs"]
mod units_format;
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
