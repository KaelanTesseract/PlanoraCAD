//! Freie Texte (O-A9) in SVG, DXF und PDF. Ohne Texte bleiben die Ausgaben, wie sie waren (die
//! goldenen Dateien der anderen Tests).

use planora_drawing::dxf::dxf_string;
use planora_drawing::pdf::{PdfMeta, pdf_bytes};
use planora_drawing::sheet::{SheetModel, build_sheet};
use planora_drawing::sheet_text::{SheetText, TextAlign, TextId};
use planora_drawing::svg::svg_string;
use planora_drawing::{Drawing, DrawingId, Paper, Projection, Sheet};
use planora_i18n::tr;
use planora_math::DVec2;
use std::collections::BTreeMap;

fn sheet(text: &str, width: f64) -> SheetModel {
    let sheet = Sheet {
        paper: Paper::A4,
        landscape: true,
    };
    let mut d = Drawing::new(DrawingId(1), "Z".into(), sheet, Projection::First);
    if !text.is_empty() {
        d.add_text(SheetText {
            id: TextId(0),
            pos: DVec2::new(30.0, 100.0),
            width,
            text: text.into(),
            height: 5.0,
            align: TextAlign::Left,
        });
    }
    build_sheet(&d, &BTreeMap::new())
}

#[test]
fn every_line_is_in_all_three_outputs() {
    let m = sheet("Alpha & Omega\nZweite", 120.0);
    let svg = svg_string(&m).unwrap();
    assert!(svg.contains("Alpha &amp; Omega") && svg.contains("Zweite"));
    let group = tr!("drawing-group-texts");
    assert!(svg.contains(&format!("id=\"{group}\"")), "{svg}");

    let dxf = dxf_string(&m).unwrap();
    let layer = tr!("drawing-layer-texts");
    assert!(dxf.contains("Alpha & Omega") && dxf.contains("Zweite"));
    assert!(
        dxf.lines().filter(|l| *l == layer).count() >= 3,
        "Tabelle und zwei Zeilen"
    );

    let meta = PdfMeta {
        title: "Z".into(),
        author: None,
        date: None,
    };
    let with = pdf_bytes(&[&m], &meta).unwrap();
    let without = pdf_bytes(&[&sheet("", 0.0)], &meta).unwrap();
    assert!(with.len() > without.len());
}

#[test]
fn without_texts_there_is_no_group_and_no_layer() {
    let m = sheet("", 0.0);
    let group = format!("id=\"{}\"", tr!("drawing-group-texts"));
    assert!(!svg_string(&m).unwrap().contains(&group));
    let layer = tr!("drawing-layer-texts");
    assert!(!dxf_string(&m).unwrap().lines().any(|l| l == layer));
}

#[test]
fn long_lines_with_umlauts_fit_the_dxf_limit() {
    let m = sheet(&"ä".repeat(1000), 1.0e4);
    dxf_string(&m).unwrap();
}
