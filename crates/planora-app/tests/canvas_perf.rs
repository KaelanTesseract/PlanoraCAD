//! Messtest der Zeichenfläche (nur Release): `cargo test -p planora-app --release --test
//! canvas_perf -- --ignored`.

use planora_app::canvas::mesh::LayerCache;
use planora_app::canvas::store::CanvasStore;
use planora_plugin_api::draw::{
    Align, Color, ColorRole, Element, Geometry, MAX_WORKSPACE_ELEMENTS, Style, Units, Writer,
    read_elements,
};
use std::time::{Duration, Instant};

/// `n` Elemente in gemischten Arten.
fn gemischt(n: u64, width_units: Units) -> Vec<Element> {
    let style = Style {
        color: Color::Role(ColorRole::Foreground),
        width: 0.2,
        width_units,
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
    let b = Writer::from(&gemischt(2000, Units::World)).finish();
    let t = Instant::now();
    let els = read_elements(&b, MAX_WORKSPACE_ELEMENTS).unwrap();
    let mut s = CanvasStore::default();
    s.upsert("a", els).unwrap();
    let _cache = LayerCache::build(&s, 4.0);
    assert!(t.elapsed() <= Duration::from_millis(5), "{:?}", t.elapsed());
}

/// Ein Zoomschritt mit Neubau der einen Ebene mit Bildschirmbreiten (2000 gemischte Elemente).
#[test]
#[ignore = "Messtest: nur im Release"]
fn zoom_step_with_rebuild_under_5ms() {
    let mut s = CanvasStore::default();
    s.upsert("a", gemischt(2000, Units::Screen)).unwrap();
    // Eine Weltebene aus Linien (keine Rundungen): bleibt beim Zoomen unberührt.
    let welt: Vec<Element> = gemischt(1000, Units::World)
        .into_iter()
        .filter(|e| matches!(e.geometry, Geometry::Line { .. }))
        .enumerate()
        .map(|(k, mut e)| {
            e.id = 100_000 + k as u64;
            e
        })
        .collect();
    s.upsert("welt", welt).unwrap();
    let mut c = LayerCache::build(&s, 4.0);
    let t = Instant::now();
    let n = c.update(&s, 8.0, Instant::now() + Duration::from_millis(100));
    let dt = t.elapsed();
    assert_eq!(n, 1);
    assert!(dt <= Duration::from_millis(5), "{dt:?}");
}

/// Ziehen von 200 der 2000 Elemente: je Bild die Programmseite (Fangen, Versatz, Shapes) höchstens
/// 1 ms; das Netz entsteht einmal bei Beginn.
#[test]
#[ignore = "Messtest: nur im Release"]
fn drag_200_of_2000_under_1ms_per_frame() {
    use egui::{Pos2, Rect, pos2, vec2};
    use planora_app::canvas::tool::CanvasViewState;
    use planora_app::canvas::xform::CanvasXform;
    let mut s = CanvasStore::default();
    s.upsert("a", gemischt(2000, Units::Screen)).unwrap();
    // Fangpunkte wie bei einer Platine: einer je Element.
    let punkte = (0..2000)
        .map(|i| [(i % 100) as f64, (i / 100) as f64])
        .collect();
    s.set_snap_points("a", punkte).unwrap();
    let rect = Rect::from_min_size(Pos2::ZERO, vec2(1920.0, 1080.0));
    let mut v = CanvasViewState {
        xform: CanvasXform {
            px_per_mm: 10.0,
            center_mm: [50.0, 10.0],
            fit_pending: false,
        },
        ..Default::default()
    };
    let erste: Vec<u64> = (1..=200).collect();
    v.begin_drag(&s, erste, [0.0, 0.0]);
    assert!(v.drag_mesh.as_ref().is_some_and(|m| !m.moved.is_empty()));
    let ctx = egui::Context::default();
    let mut dt = Duration::ZERO;
    ctx.run_ui(egui::RawInput::default(), |ui| {
        let painter = ui.painter().clone();
        let t = Instant::now();
        for i in 0..100 {
            let p = pos2(400.0 + 3.7 * i as f32, 300.0 + 1.3 * i as f32);
            v.drag_frame(&painter, &s, rect, p);
        }
        dt = t.elapsed() / 100;
    })
    .drop_without_applying_deltas();
    assert!(v.drag.as_ref().is_some_and(|d| d.offset != [0.0, 0.0]));
    assert!(dt <= Duration::from_millis(1), "{dt:?}");
}
