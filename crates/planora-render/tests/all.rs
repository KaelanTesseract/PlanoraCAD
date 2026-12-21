//! Alle Integrationstests dieses Crates in EINEM Testprogramm (schneller zu bauen und zu
//! linken). Die Dateien bleiben in `tests/`; neue Dateien mit
//! `python tools/bundle-tests.py` in die Liste unten eintragen.
//!
//! Einzelne Datei ausführen: `cargo nextest run -p planora-render -E 'test(/^datei::/)'`
//! oder `cargo test -p planora-render --test all datei::`.

// Jede Datei bindet ihre Hilfsmodule (`mod common;`) selbst ein, so wie früher als eigenes
// Programm. Gebündelt liegen sie darum mehrfach vor; das ist hier gewollt.
#![allow(clippy::duplicate_mod)]

// --- BEGIN Testliste (tools/bundle-tests.py) ---
#[path = "access_gpu.rs"]
mod access_gpu;
#[path = "analysis_gpu.rs"]
mod analysis_gpu;
#[path = "analysis_pipeline.rs"]
mod analysis_pipeline;
#[path = "analysis_reference.rs"]
mod analysis_reference;
#[path = "analysis_scene.rs"]
mod analysis_scene;
#[path = "analysis_shader.rs"]
mod analysis_shader;
#[path = "camera.rs"]
mod camera;
#[path = "camera_look.rs"]
mod camera_look;
#[path = "camera_orient.rs"]
mod camera_orient;
#[path = "camera_ortho.rs"]
mod camera_ortho;
#[path = "camera_visible.rs"]
mod camera_visible;
#[path = "curvature_colors.rs"]
mod curvature_colors;
#[path = "draft_gpu.rs"]
mod draft_gpu;
#[path = "overlay.rs"]
mod overlay;
#[path = "pick.rs"]
mod pick;
#[path = "pick_ortho.rs"]
mod pick_ortho;
#[path = "pipeline_timing.rs"]
mod pipeline_timing;
#[path = "plane_pick.rs"]
mod plane_pick;
#[path = "render_speaks_english.rs"]
mod render_speaks_english;
#[path = "scene.rs"]
mod scene;
#[path = "scene_marks.rs"]
mod scene_marks;
#[path = "scene_style.rs"]
mod scene_style;
#[path = "section_cap.rs"]
mod section_cap;
#[path = "section_cap_gpu.rs"]
mod section_cap_gpu;
#[path = "section_clip.rs"]
mod section_clip;
#[path = "slice.rs"]
mod slice;
#[path = "stroke.rs"]
mod stroke;
#[path = "view_panes_gpu.rs"]
mod view_panes_gpu;
#[path = "viewcube_regions.rs"]
mod viewcube_regions;
#[path = "visual_style_gpu.rs"]
mod visual_style_gpu;
#[path = "world_stroke.rs"]
mod world_stroke;
#[path = "world_stroke_gpu_timing.rs"]
mod world_stroke_gpu_timing;
#[path = "zebra_stripes.rs"]
mod zebra_stripes;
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
