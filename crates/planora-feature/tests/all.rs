//! Alle Integrationstests dieses Crates in EINEM Testprogramm (schneller zu bauen und zu
//! linken). Die Dateien bleiben in `tests/`; neue Dateien mit
//! `python tools/bundle-tests.py` in die Liste unten eintragen.
//!
//! Einzelne Datei ausführen: `cargo nextest run -p planora-feature -E 'test(/^datei::/)'`
//! oder `cargo test -p planora-feature --test all datei::`.

// Jede Datei bindet ihre Hilfsmodule (`mod common;`) selbst ein, so wie früher als eigenes
// Programm. Gebündelt liegen sie darum mehrfach vor; das ist hier gewollt.
#![allow(clippy::duplicate_mod)]

// --- BEGIN Testliste (tools/bundle-tests.py) ---
#[path = "ahead.rs"]
mod ahead;
#[path = "align.rs"]
mod align;
#[path = "app_perf_timing.rs"]
mod app_perf_timing;
#[path = "appearances.rs"]
mod appearances;
#[path = "axes.rs"]
mod axes;
#[path = "axis_segment_rule.rs"]
mod axis_segment_rule;
#[path = "balloons.rs"]
mod balloons;
#[path = "blend_features.rs"]
mod blend_features;
#[path = "body_copy.rs"]
mod body_copy;
#[path = "body_moves.rs"]
mod body_moves;
#[path = "body_scale.rs"]
mod body_scale;
#[path = "canvas.rs"]
mod canvas;
#[path = "chain.rs"]
mod chain;
#[path = "clearance.rs"]
mod clearance;
#[path = "clipboard.rs"]
mod clipboard;
#[path = "combine_step.rs"]
mod combine_step;
#[path = "compute.rs"]
mod compute;
#[path = "conic_extrude.rs"]
mod conic_extrude;
#[path = "control_spline_extrude.rs"]
mod control_spline_extrude;
#[path = "cosmetic_threads.rs"]
mod cosmetic_threads;
#[path = "cross_hole_sketch.rs"]
mod cross_hole_sketch;
#[path = "curvature_analysis.rs"]
mod curvature_analysis;
#[path = "custom_threads.rs"]
mod custom_threads;
#[path = "dimensions.rs"]
mod dimensions;
#[path = "draft_access_model.rs"]
mod draft_access_model;
#[path = "drawing_units.rs"]
mod drawing_units;
#[path = "drawings.rs"]
mod drawings;
#[path = "elliptic.rs"]
mod elliptic;
#[path = "expr.rs"]
mod expr;
#[path = "expr_units.rs"]
mod expr_units;
#[path = "extrude_directions.rs"]
mod extrude_directions;
#[path = "extrude_extent.rs"]
mod extrude_extent;
#[path = "extrude_hand_samples.rs"]
mod extrude_hand_samples;
#[path = "extrude_handtest.rs"]
mod extrude_handtest;
#[path = "extrude_model.rs"]
mod extrude_model;
#[path = "extrude_ops.rs"]
mod extrude_ops;
#[path = "extrude_profiles.rs"]
mod extrude_profiles;
#[path = "extrude_taper.rs"]
mod extrude_taper;
#[path = "face_bodies.rs"]
mod face_bodies;
#[path = "face_edit.rs"]
mod face_edit;
#[path = "face_move.rs"]
mod face_move;
#[path = "feature_speaks_english.rs"]
mod feature_speaks_english;
#[path = "foreign_ids.rs"]
mod foreign_ids;
#[path = "formulas.rs"]
mod formulas;
#[path = "formulas_blend.rs"]
mod formulas_blend;
#[path = "formulas_ops.rs"]
mod formulas_ops;
#[path = "formulas_sketch.rs"]
mod formulas_sketch;
#[path = "georef.rs"]
mod georef;
#[path = "hole.rs"]
mod hole;
#[path = "hole_any_target.rs"]
mod hole_any_target;
#[path = "hole_bodies.rs"]
mod hole_bodies;
#[path = "hole_formulas.rs"]
mod hole_formulas;
#[path = "hole_placed.rs"]
mod hole_placed;
#[path = "hole_profile.rs"]
mod hole_profile;
#[path = "hole_refs.rs"]
mod hole_refs;
#[path = "hole_shell.rs"]
mod hole_shell;
#[path = "hole_target.rs"]
mod hole_target;
#[path = "include_3d.rs"]
mod include_3d;
#[path = "isocurve_model.rs"]
mod isocurve_model;
#[path = "isocurves.rs"]
mod isocurves;
#[path = "isoparametric.rs"]
mod isoparametric;
#[path = "lost_projections.rs"]
mod lost_projections;
#[path = "many_holes.rs"]
mod many_holes;
#[path = "materials.rs"]
mod materials;
#[path = "mesh_bodies.rs"]
mod mesh_bodies;
#[path = "mirror_bodies.rs"]
mod mirror_bodies;
#[path = "modeled_threads.rs"]
mod modeled_threads;
#[path = "move_edit.rs"]
mod move_edit;
#[path = "named_views.rs"]
mod named_views;
#[path = "nurbs_features.rs"]
mod nurbs_features;
#[path = "ops.rs"]
mod ops;
#[path = "param_error_kind.rs"]
mod param_error_kind;
#[path = "parameters.rs"]
mod parameters;
#[path = "parts.rs"]
mod parts;
#[path = "parts_sheets.rs"]
mod parts_sheets;
#[path = "parts_sheets_languages.rs"]
mod parts_sheets_languages;
#[path = "pattern_bodies.rs"]
mod pattern_bodies;
#[path = "pattern_construct.rs"]
mod pattern_construct;
#[path = "pattern_faces.rs"]
mod pattern_faces;
#[path = "pattern_features.rs"]
mod pattern_features;
#[path = "pattern_holes.rs"]
mod pattern_holes;
#[path = "pattern_layout.rs"]
mod pattern_layout;
#[path = "pattern_path.rs"]
mod pattern_path;
#[path = "pattern_thread_lines.rs"]
mod pattern_thread_lines;
#[path = "pattern_threads.rs"]
mod pattern_threads;
#[path = "placement.rs"]
mod placement;
#[path = "plane_size.rs"]
mod plane_size;
#[path = "planes.rs"]
mod planes;
#[path = "plugin_bodies.rs"]
mod plugin_bodies;
#[path = "plugin_compound.rs"]
mod plugin_compound;
#[path = "plugin_sections.rs"]
mod plugin_sections;
#[path = "points.rs"]
mod points;
#[path = "points_as_refs.rs"]
mod points_as_refs;
#[path = "profiles.rs"]
mod profiles;
#[path = "projection.rs"]
mod projection;
#[path = "properties.rs"]
mod properties;
#[path = "pull_direction.rs"]
mod pull_direction;
#[path = "recompute.rs"]
mod recompute;
#[path = "redefine.rs"]
mod redefine;
#[path = "ref_cache.rs"]
mod ref_cache;
#[path = "refs.rs"]
mod refs;
#[path = "restore.rs"]
mod restore;
#[path = "revolve_build.rs"]
mod revolve_build;
#[path = "revolve_extent.rs"]
mod revolve_extent;
#[path = "revolve_hand_samples.rs"]
mod revolve_hand_samples;
#[path = "revolve_model.rs"]
mod revolve_model;
#[path = "revolve_ops.rs"]
mod revolve_ops;
#[path = "section_analysis.rs"]
mod section_analysis;
#[path = "selection_sets.rs"]
mod selection_sets;
#[path = "shape_comb.rs"]
mod shape_comb;
#[path = "sheet_info.rs"]
mod sheet_info;
#[path = "shell_bodies.rs"]
mod shell_bodies;
#[path = "shell_feature.rs"]
mod shell_feature;
#[path = "shell_followups.rs"]
mod shell_followups;
#[path = "sketch_display.rs"]
mod sketch_display;
#[path = "sketch_dxf.rs"]
mod sketch_dxf;
#[path = "sketch_groups.rs"]
mod sketch_groups;
#[path = "sketch_height.rs"]
mod sketch_height;
#[path = "sketch_text.rs"]
mod sketch_text;
#[path = "sketch_transfer_data.rs"]
mod sketch_transfer_data;
#[path = "snapshot.rs"]
mod snapshot;
#[path = "split.rs"]
mod split;
#[path = "spun_profile.rs"]
mod spun_profile;
#[path = "step_bodies.rs"]
mod step_bodies;
#[path = "surface_project.rs"]
mod surface_project;
#[path = "taper.rs"]
mod taper;
#[path = "taper_chamfer.rs"]
mod taper_chamfer;
#[path = "text_refs.rs"]
mod text_refs;
#[path = "thread_feature.rs"]
mod thread_feature;
#[path = "thread_library.rs"]
mod thread_library;
#[path = "thread_placed.rs"]
mod thread_placed;
#[path = "thread_split.rs"]
mod thread_split;
#[path = "timeline.rs"]
mod timeline;
#[path = "timeline_groups.rs"]
mod timeline_groups;
#[path = "timeline_move.rs"]
mod timeline_move;
#[path = "ucs.rs"]
mod ucs;
#[path = "ucs_as_refs.rs"]
mod ucs_as_refs;
#[path = "visibility_layers.rs"]
mod visibility_layers;
#[path = "weak_refs.rs"]
mod weak_refs;
#[path = "zebra_analysis.rs"]
mod zebra_analysis;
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
