//! Alle Integrationstests dieses Crates in EINEM Testprogramm (schneller zu bauen und zu
//! linken). Die Dateien bleiben in `tests/`; neue Dateien mit
//! `python tools/bundle-tests.py` in die Liste unten eintragen.
//!
//! Einzelne Datei ausführen: `cargo nextest run -p planora-kernel -E 'test(/^datei::/)'`
//! oder `cargo test -p planora-kernel --test all datei::`.

// Jede Datei bindet ihre Hilfsmodule (`mod common;`) selbst ein, so wie früher als eigenes
// Programm. Gebündelt liegen sie darum mehrfach vor; das ist hier gewollt.
#![allow(clippy::duplicate_mod)]

// --- BEGIN Testliste (tools/bundle-tests.py) ---
#[path = "blend_analytic.rs"]
mod blend_analytic;
#[path = "blend_api.rs"]
mod blend_api;
#[path = "blend_build.rs"]
mod blend_build;
#[path = "blend_chain.rs"]
mod blend_chain;
#[path = "blend_corner.rs"]
mod blend_corner;
#[path = "blend_face_crossing.rs"]
mod blend_face_crossing;
#[path = "blend_freeform.rs"]
mod blend_freeform;
#[path = "blend_freeform_adaptive.rs"]
mod blend_freeform_adaptive;
#[path = "blend_freeform_knots.rs"]
mod blend_freeform_knots;
#[path = "blend_freeform_oracle.rs"]
mod blend_freeform_oracle;
#[path = "blend_freeform_seam.rs"]
mod blend_freeform_seam;
#[path = "blend_freeform_series.rs"]
mod blend_freeform_series;
#[path = "blend_march.rs"]
mod blend_march;
#[path = "blend_miter.rs"]
mod blend_miter;
#[path = "blend_open_end.rs"]
mod blend_open_end;
#[path = "blend_oval.rs"]
mod blend_oval;
#[path = "blend_seams.rs"]
mod blend_seams;
#[path = "blend_section.rs"]
mod blend_section;
#[path = "blend_spine.rs"]
mod blend_spine;
#[path = "blend_stage1_fixes.rs"]
mod blend_stage1_fixes;
#[path = "blend_topo.rs"]
mod blend_topo;
#[path = "blend_vanish.rs"]
mod blend_vanish;
#[path = "boolean_basic.rs"]
mod boolean_basic;
#[path = "boolean_cancel.rs"]
mod boolean_cancel;
#[path = "boolean_chain_freeform.rs"]
mod boolean_chain_freeform;
#[path = "boolean_cone_sphere.rs"]
mod boolean_cone_sphere;
#[path = "boolean_cross_hole.rs"]
mod boolean_cross_hole;
#[path = "boolean_flat_arc.rs"]
mod boolean_flat_arc;
#[path = "boolean_gap_stress.rs"]
mod boolean_gap_stress;
#[path = "boolean_thin_wall.rs"]
mod boolean_thin_wall;
#[path = "bounds.rs"]
mod bounds;
#[path = "bounds_timing.rs"]
mod bounds_timing;
#[path = "classify.rs"]
mod classify;
#[path = "contact.rs"]
mod contact;
#[path = "curvature.rs"]
mod curvature;
#[path = "elliptic_intersections.rs"]
mod elliptic_intersections;
#[path = "elliptic_surfaces.rs"]
mod elliptic_surfaces;
#[path = "exact_quadric_flag.rs"]
mod exact_quadric_flag;
#[path = "extrude.rs"]
mod extrude;
#[path = "extrude_taper.rs"]
mod extrude_taper;
#[path = "face_edit_closed.rs"]
mod face_edit_closed;
#[path = "face_edit_detail.rs"]
mod face_edit_detail;
#[path = "face_edit_elliptic.rs"]
mod face_edit_elliptic;
#[path = "face_edit_move.rs"]
mod face_edit_move;
#[path = "face_edit_replace.rs"]
mod face_edit_replace;
#[path = "face_edit_review.rs"]
mod face_edit_review;
#[path = "face_edit_sharp.rs"]
mod face_edit_sharp;
#[path = "face_merge.rs"]
mod face_merge;
#[path = "face_offset_free.rs"]
mod face_offset_free;
#[path = "face_ops_arrange.rs"]
mod face_ops_arrange;
#[path = "face_ops_skin.rs"]
mod face_ops_skin;
#[path = "face_oval.rs"]
mod face_oval;
#[path = "face_paste.rs"]
mod face_paste;
#[path = "face_profile.rs"]
mod face_profile;
#[path = "face_reblend.rs"]
mod face_reblend;
#[path = "face_skins.rs"]
mod face_skins;
#[path = "face_taper.rs"]
mod face_taper;
#[path = "geometry.rs"]
mod geometry;
#[path = "ids.rs"]
mod ids;
#[path = "imprint.rs"]
mod imprint;
#[path = "input_hardening.rs"]
mod input_hardening;
#[path = "kernel_speaks_english.rs"]
mod kernel_speaks_english;
#[path = "lumps.rs"]
mod lumps;
#[path = "mesh_curvature.rs"]
mod mesh_curvature;
#[path = "min_radius.rs"]
mod min_radius;
#[path = "min_radius_timing.rs"]
mod min_radius_timing;
#[path = "nonmanifold.rs"]
mod nonmanifold;
#[path = "nonmanifold_sharp.rs"]
mod nonmanifold_sharp;
#[path = "nurbs_budget.rs"]
mod nurbs_budget;
#[path = "nurbs_geometry.rs"]
mod nurbs_geometry;
#[path = "nurbs_ray.rs"]
mod nurbs_ray;
#[path = "nurbs_ssi.rs"]
mod nurbs_ssi;
#[path = "nurbs_ssi_stress.rs"]
mod nurbs_ssi_stress;
#[path = "offset_fit.rs"]
mod offset_fit;
#[path = "parting.rs"]
mod parting;
#[path = "parting_free.rs"]
mod parting_free;
#[path = "profile.rs"]
mod profile;
#[path = "properties.rs"]
mod properties;
#[path = "quadric_cones.rs"]
mod quadric_cones;
#[path = "quadric_cylinders.rs"]
mod quadric_cylinders;
#[path = "quadric_spheres.rs"]
mod quadric_spheres;
#[path = "revolve.rs"]
mod revolve;
#[path = "revolve_offset.rs"]
mod revolve_offset;
#[path = "revolve_sweep.rs"]
mod revolve_sweep;
#[path = "revolve_sweep_freeform.rs"]
mod revolve_sweep_freeform;
#[path = "roles.rs"]
mod roles;
#[path = "roots.rs"]
mod roots;
#[path = "scale.rs"]
mod scale;
#[path = "section_cone.rs"]
mod section_cone;
#[path = "seg_closest.rs"]
mod seg_closest;
#[path = "shell_free.rs"]
mod shell_free;
#[path = "shell_fusion.rs"]
mod shell_fusion;
#[path = "shell_guard.rs"]
mod shell_guard;
#[path = "shell_timing.rs"]
mod shell_timing;
#[path = "spindle_project.rs"]
mod spindle_project;
#[path = "spindle_torus.rs"]
mod spindle_torus;
#[path = "split.rs"]
mod split;
#[path = "split_body.rs"]
mod split_body;
#[path = "split_faces.rs"]
mod split_faces;
#[path = "split_oval.rs"]
mod split_oval;
#[path = "stretched_corner_cases.rs"]
mod stretched_corner_cases;
#[path = "surface_ops.rs"]
mod surface_ops;
#[path = "surfsurf.rs"]
mod surfsurf;
#[path = "tags.rs"]
mod tags;
#[path = "tags_boolean.rs"]
mod tags_boolean;
#[path = "tangent_corners.rs"]
mod tangent_corners;
#[path = "thread_end_blend.rs"]
mod thread_end_blend;
#[path = "thread_form.rs"]
mod thread_form;
#[path = "thread_fusion.rs"]
mod thread_fusion;
#[path = "thread_insert.rs"]
mod thread_insert;
#[path = "thread_later_cuts.rs"]
mod thread_later_cuts;
#[path = "thread_resize.rs"]
mod thread_resize;
#[path = "thread_trimmed.rs"]
mod thread_trimmed;
#[path = "topology.rs"]
mod topology;
#[path = "touching_curved.rs"]
mod touching_curved;
#[path = "transform.rs"]
mod transform;
#[path = "uv.rs"]
mod uv;
#[path = "validate_layout.rs"]
mod validate_layout;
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
