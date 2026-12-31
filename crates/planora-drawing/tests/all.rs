//! Alle Integrationstests dieses Crates in EINEM Testprogramm (schneller zu bauen und zu
//! linken). Die Dateien bleiben in `tests/`; neue Dateien mit
//! `python tools/bundle-tests.py` in die Liste unten eintragen.
//!
//! Einzelne Datei ausführen: `cargo nextest run -p planora-drawing -E 'test(/^datei::/)'`
//! oder `cargo test -p planora-drawing --test all datei::`.

// Jede Datei bindet ihre Hilfsmodule (`mod common;`) selbst ein, so wie früher als eigenes
// Programm. Gebündelt liegen sie darum mehrfach vor; das ist hier gewollt.
#![allow(clippy::duplicate_mod)]

// --- BEGIN Testliste (tools/bundle-tests.py) ---
#[path = "c15_general_position.rs"]
mod c15_general_position;
#[path = "drawing_speaks_english.rs"]
mod drawing_speaks_english;
#[path = "elliptic.rs"]
mod elliptic;
#[path = "golden_helper.rs"]
mod golden_helper;
#[path = "hand_samples.rs"]
mod hand_samples;
#[path = "hand_samples_dims.rs"]
mod hand_samples_dims;
#[path = "hand_samples_parts.rs"]
mod hand_samples_parts;
#[path = "hand_samples_pdf.rs"]
mod hand_samples_pdf;
#[path = "hand_samples_section.rs"]
mod hand_samples_section;
#[path = "hand_samples_sheet.rs"]
mod hand_samples_sheet;
#[path = "modeled_thread.rs"]
mod modeled_thread;
#[path = "plain_dxf.rs"]
mod plain_dxf;
#[path = "sheet_text_output.rs"]
mod sheet_text_output;
#[path = "stage10_svg.rs"]
mod stage10_svg;
#[path = "stage11_dxf.rs"]
mod stage11_dxf;
#[path = "stage12_types.rs"]
mod stage12_types;
#[path = "stage13_measure.rs"]
mod stage13_measure;
#[path = "stage14_centerlines.rs"]
mod stage14_centerlines;
#[path = "stage15_annotate.rs"]
mod stage15_annotate;
#[path = "stage16_svg_marks.rs"]
mod stage16_svg_marks;
#[path = "stage17_dxf_marks.rs"]
mod stage17_dxf_marks;
#[path = "stage17_file.rs"]
mod stage17_file;
#[path = "stage18_suggest.rs"]
mod stage18_suggest;
#[path = "stage19_round_arc.rs"]
mod stage19_round_arc;
#[path = "stage1_model.rs"]
mod stage1_model;
#[path = "stage20_sheet_frame.rs"]
mod stage20_sheet_frame;
#[path = "stage21_sheet_info.rs"]
mod stage21_sheet_info;
#[path = "stage22_sheet_output.rs"]
mod stage22_sheet_output;
#[path = "stage23_parts_table.rs"]
mod stage23_parts_table;
#[path = "stage24_balloons.rs"]
mod stage24_balloons;
#[path = "stage25_pdf_font.rs"]
mod stage25_pdf_font;
#[path = "stage26_pdf.rs"]
mod stage26_pdf;
#[path = "stage27_pdf_svg.rs"]
mod stage27_pdf_svg;
#[path = "stage28_section_cut.rs"]
mod stage28_section_cut;
#[path = "stage29_section_region.rs"]
mod stage29_section_region;
#[path = "stage2_strokes.rs"]
mod stage2_strokes;
#[path = "stage30_hatch.rs"]
mod stage30_hatch;
#[path = "stage31_section_model.rs"]
mod stage31_section_model;
#[path = "stage32_section_view.rs"]
mod stage32_section_view;
#[path = "stage33_section_marks.rs"]
mod stage33_section_marks;
#[path = "stage34_section_output.rs"]
mod stage34_section_output;
#[path = "stage3_isect.rs"]
mod stage3_isect;
#[path = "stage4_silhouette.rs"]
mod stage4_silhouette;
#[path = "stage5_ray.rs"]
mod stage5_ray;
#[path = "stage6_visibility.rs"]
mod stage6_visibility;
#[path = "stage7_freeform_silhouette.rs"]
mod stage7_freeform_silhouette;
#[path = "stage8_merge_series.rs"]
mod stage8_merge_series;
#[path = "stage9_sheet.rs"]
mod stage9_sheet;
#[path = "units.rs"]
mod units;
#[path = "vertex_loop.rs"]
mod vertex_loop;
#[path = "views_unchanged.rs"]
mod views_unchanged;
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
