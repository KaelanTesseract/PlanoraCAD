//! Alle Integrationstests dieses Crates in EINEM Testprogramm (schneller zu bauen und zu
//! linken). Die Dateien bleiben in `tests/`; neue Dateien mit
//! `python tools/bundle-tests.py` in die Liste unten eintragen.
//!
//! Einzelne Datei ausführen: `cargo nextest run -p planora-sketch -E 'test(/^datei::/)'`
//! oder `cargo test -p planora-sketch --test all datei::`.

// Jede Datei bindet ihre Hilfsmodule (`mod common;`) selbst ein, so wie früher als eigenes
// Programm. Gebündelt liegen sie darum mehrfach vor; das ist hier gewollt.
#![allow(clippy::duplicate_mod)]

// --- BEGIN Testliste (tools/bundle-tests.py) ---
#[path = "angle_supplement.rs"]
mod angle_supplement;
#[path = "arrangement.rs"]
mod arrangement;
#[path = "blend.rs"]
mod blend;
#[path = "clipboard.rs"]
mod clipboard;
#[path = "comb.rs"]
mod comb;
#[path = "conic.rs"]
mod conic;
#[path = "constraints.rs"]
mod constraints;
#[path = "constraints_3d.rs"]
mod constraints_3d;
#[path = "constraints_s5.rs"]
mod constraints_s5;
#[path = "control_spline.rs"]
mod control_spline;
#[path = "control_spline_degree.rs"]
mod control_spline_degree;
#[path = "control_spline_edit.rs"]
mod control_spline_edit;
#[path = "data.rs"]
mod data;
#[path = "degenerate.rs"]
mod degenerate;
#[path = "dimension_plan.rs"]
mod dimension_plan;
#[path = "drag.rs"]
mod drag;
#[path = "drag_analysis.rs"]
mod drag_analysis;
#[path = "dual.rs"]
mod dual;
#[path = "e2e.rs"]
mod e2e;
#[path = "ellipse_spline.rs"]
mod ellipse_spline;
#[path = "elliptic_arc.rs"]
mod elliptic_arc;
#[path = "end_tangent.rs"]
mod end_tangent;
#[path = "extend_break.rs"]
mod extend_break;
#[path = "fillet_constraints.rs"]
mod fillet_constraints;
#[path = "fillet_plan.rs"]
mod fillet_plan;
#[path = "fix_toggle.rs"]
mod fix_toggle;
#[path = "fixed_spline.rs"]
mod fixed_spline;
#[path = "hardening_s5.rs"]
mod hardening_s5;
#[path = "helpers.rs"]
mod helpers;
#[path = "import.rs"]
mod import;
#[path = "import_perf.rs"]
mod import_perf;
#[path = "intersections.rs"]
mod intersections;
#[path = "linalg.rs"]
mod linalg;
#[path = "model.rs"]
mod model;
#[path = "nurbs_profiles.rs"]
mod nurbs_profiles;
#[path = "offset_constraints.rs"]
mod offset_constraints;
#[path = "offset_perf.rs"]
mod offset_perf;
#[path = "offset_plan.rs"]
mod offset_plan;
#[path = "pattern.rs"]
mod pattern;
#[path = "pattern_cycles.rs"]
mod pattern_cycles;
#[path = "pattern_edit.rs"]
mod pattern_edit;
#[path = "pattern_path.rs"]
mod pattern_path;
#[path = "pattern_perf.rs"]
mod pattern_perf;
#[path = "profile.rs"]
mod profile;
#[path = "profile_key.rs"]
mod profile_key;
#[path = "profile_perf.rs"]
mod profile_perf;
#[path = "profile_ref.rs"]
mod profile_ref;
#[path = "projection.rs"]
mod projection;
#[path = "properties.rs"]
mod properties;
#[path = "query.rs"]
mod query;
#[path = "reproject.rs"]
mod reproject;
#[path = "shapes.rs"]
mod shapes;
#[path = "shapes_constraints.rs"]
mod shapes_constraints;
#[path = "sketch_check.rs"]
mod sketch_check;
#[path = "sketch_speaks_english.rs"]
mod sketch_speaks_english;
#[path = "smooth_g2.rs"]
mod smooth_g2;
#[path = "snap.rs"]
mod snap;
#[path = "snap_perf.rs"]
mod snap_perf;
#[path = "solver.rs"]
mod solver;
#[path = "solver_fixed_points.rs"]
mod solver_fixed_points;
#[path = "solver_free_parts.rs"]
mod solver_free_parts;
#[path = "solver_timings.rs"]
mod solver_timings;
#[path = "sparse_linalg.rs"]
mod sparse_linalg;
#[path = "sparse_solver.rs"]
mod sparse_solver;
#[path = "spline_curvature_handle.rs"]
mod spline_curvature_handle;
#[path = "spline_handles.rs"]
mod spline_handles;
#[path = "spline_handles_edit.rs"]
mod spline_handles_edit;
#[path = "spline_handles_ui.rs"]
mod spline_handles_ui;
#[path = "tangent_circles.rs"]
mod tangent_circles;
#[path = "tangent_circles_perf.rs"]
mod tangent_circles_perf;
#[path = "text_3d.rs"]
mod text_3d;
#[path = "text_box.rs"]
mod text_box;
#[path = "text_data.rs"]
mod text_data;
#[path = "text_dependents.rs"]
mod text_dependents;
#[path = "text_edit.rs"]
mod text_edit;
#[path = "text_explode.rs"]
mod text_explode;
#[path = "text_path.rs"]
mod text_path;
#[path = "text_profile.rs"]
mod text_profile;
#[path = "text_profile_perf.rs"]
mod text_profile_perf;
#[path = "three_d.rs"]
mod three_d;
#[path = "three_d_lift.rs"]
mod three_d_lift;
#[path = "three_d_perf.rs"]
mod three_d_perf;
#[path = "transform.rs"]
mod transform;
#[path = "transform_3d.rs"]
mod transform_3d;
#[path = "triangulate.rs"]
mod triangulate;
#[path = "trim.rs"]
mod trim;
#[path = "trim_perf.rs"]
mod trim_perf;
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
