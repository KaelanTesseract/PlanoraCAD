//! Messtest der Zeichenfläche (nur Release): `cargo test -p planora-app --release --test
//! canvas_perf -- --ignored`. Task 8 ergänzt den Aufbau der Netze.

use planora_app::canvas::store::CanvasStore;
use planora_plugin_api::draw::{
    Align, Color, ColorRole, Element, Geometry, MAX_WORKSPACE_ELEMENTS, Style, Units, Writer,
    read_elements,
};
use std::time::{Duration, Instant};

/// `n` Elemente in gemischten Arten.
fn gemischt(n: u64) -> Vec<Element> {
    let style = Style {
        color: Color::Role(ColorRole::Foreground),
        width: 0.2,
        width_units: Units::World,
        dashed: false,
        fill: None,
    };
    (1..=n)
        .map(|i| {
            let x = (i % 100) as f64;
            let y = (i / 100) as f64;
            let geometry = match i % 5 {
                0 => Geometry::Line {
                    a: [x, y],
                    b: [x + 1.0, y + 1.0],
                },
                1 => Geometry::Circle {
                    center: [x, y],
                    radius: 0.4,
                },
                2 => Geometry::Polyline {
                    points: vec![[x, y], [x + 1.0, y], [x + 1.0, y + 1.0], [x, y + 1.0]],
                    closed: true,
                },
                3 => Geometry::Arc {
                    center: [x, y],
                    radius: 0.5,
                    start_deg: 0.0,
                    end_deg: 270.0,
                },
                _ => Geometry::Text {
                    at: [x, y],
                    text: format!("R{i}"),
                    height: 1.0,
                    height_units: Units::World,
                    align: Align::BottomLeft,
                    rotation_deg: 0.0,
                },
            };
            Element {
                id: i,
                style,
                geometry,
            }
        })
        .collect()
}

#[test]
#[ignore = "Messtest: nur im Release"]
fn upsert_2000_under_5ms() {
    let b = Writer::from(&gemischt(2000)).finish();
    let t = Instant::now();
    let els = read_elements(&b, MAX_WORKSPACE_ELEMENTS).unwrap();
    let mut s = CanvasStore::default();
    s.upsert("a", els).unwrap();
    assert!(t.elapsed() <= Duration::from_millis(5), "{:?}", t.elapsed());
}
