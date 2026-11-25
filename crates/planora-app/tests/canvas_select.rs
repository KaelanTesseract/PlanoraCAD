//! Zwischenspeicher der Netze, Raster, Treffer und Auswahl (Plug-ins Etappe 3, Task 8).

use egui::pos2;
use planora_app::canvas::index::SpatialIndex;
use planora_app::canvas::mesh::LayerCache;
use planora_app::canvas::select::{BoxMode, box_mode, boxed, click, hit, in_box};
use planora_app::canvas::store::{CanvasStore, LayerColor, LayerInfo};
use planora_plugin_api::draw::{Color, ColorRole, Element, Geometry, Style, Units};
use std::collections::BTreeSet;
use std::time::{Duration, Instant};

fn style(width_units: Units, fill: bool) -> Style {
    Style {
        color: Color::Role(ColorRole::Foreground),
        width: 1.0,
        width_units,
        dashed: false,
        fill: fill.then_some(Color::Layer),
    }
}

fn linie(id: u64, y: f64) -> Element {
    Element {
        id,
        style: style(Units::World, false),
        geometry: Geometry::Line {
            a: [0.0, y],
            b: [10.0, y],
        },
    }
}

/// Ebene "a" nur mit Weltbreiten, Ebene "b" mit Bildschirmbreiten.
fn zwei_ebenen() -> CanvasStore {
    let mut s = CanvasStore::default();
    s.upsert("a", vec![linie(1, 0.0)]).unwrap();
    let mut b = linie(2, 5.0);
    b.style = style(Units::Screen, false);
    s.upsert("b", vec![b]).unwrap();
    s
}

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

#[test]
fn cache_rebuilds_only_changed_layer() {
    let mut s = zwei_ebenen();
    let mut c = LayerCache::build(&s, 4.0);
    s.upsert("b", vec![linie(9, 1.0)]).unwrap();
    assert_eq!(c.update(&s, 4.0, Instant::now()), 1);
    assert_eq!(c.update(&s, 4.0, Instant::now()), 0);
}

#[test]
fn zoom_rebuild_is_throttled() {
    let s = zwei_ebenen();
    let mut c = LayerCache::build(&s, 4.0);
    let t0 = Instant::now();
    assert_eq!(c.update(&s, 4.5, t0), 0);
    assert_eq!(c.update(&s, 8.0, t0), 1);
    assert_eq!(c.update(&s, 16.0, t0 + ms(10)), 0);
    assert_eq!(c.update(&s, 16.0, t0 + ms(60)), 1);
    assert_eq!(c.get("b").unwrap().built_px_per_mm, 16.0);
}

#[test]
fn world_only_layer_never_rebuilds_on_zoom() {
    let mut s = CanvasStore::default();
    s.upsert("a", vec![linie(1, 0.0)]).unwrap();
    let mut c = LayerCache::build(&s, 4.0);
    assert!(!c.get("a").unwrap().screen_units);
    let t0 = Instant::now();
    assert_eq!(c.update(&s, 400.0, t0 + ms(500)), 0);
}

#[test]
fn hidden_layer_is_not_built_and_comes_back() {
    let mut s = zwei_ebenen();
    let mut c = LayerCache::build(&s, 4.0);
    let mut infos: Vec<LayerInfo> = s.layers().iter().map(|l| l.info.clone()).collect();
    infos[0].visible = false;
    s.set_layers(infos.clone());
    assert_eq!(c.update(&s, 4.0, Instant::now()), 0);
    assert!(c.get("a").is_none());
    infos[0].visible = true;
    s.set_layers(infos);
    assert_eq!(c.update(&s, 4.0, Instant::now()), 1);
    assert!(c.get("a").is_some());
}

#[test]
fn mesh_uses_the_tst_convention() {
    // Linie (0,0)-(10,0) um den Ursprung (5,0): Netzpunkte bei x = +-5 * Maßstab.
    let mut s = CanvasStore::default();
    s.upsert("a", vec![linie(1, 0.0)]).unwrap();
    let c = LayerCache::build(&s, 4.0);
    let m = c.get("a").unwrap();
    assert_eq!(m.origin, [5.0, 0.0]);
    let (lo, hi) = m
        .mesh
        .vertices
        .iter()
        .fold((f32::MAX, f32::MIN), |(a, b), v| {
            (a.min(v.pos.x), b.max(v.pos.x))
        });
    assert!(
        (lo + 20.0).abs() < 1.5 && (hi - 20.0).abs() < 1.5,
        "{lo} {hi}"
    );
}

#[test]
fn area_with_hole_leaves_the_hole_empty() {
    let mut s = CanvasStore::default();
    let ring = |a: f64, b: f64| vec![[a, a], [b, a], [b, b], [a, b]];
    s.upsert(
        "a",
        vec![Element {
            id: 1,
            style: Style {
                width: 0.0,
                ..style(Units::World, true)
            },
            geometry: Geometry::Area {
                outer: ring(0.0, 10.0),
                holes: vec![ring(4.0, 6.0)],
            },
        }],
    )
    .unwrap();
    let c = LayerCache::build(&s, 1.0);
    let m = c.get("a").unwrap().mesh.clone();
    let area: f32 = m
        .indices
        .chunks(3)
        .map(|t| {
            let p = |i: u32| m.vertices[i as usize].pos;
            let (a, b, c) = (p(t[0]), p(t[1]), p(t[2]));
            ((b - a).x * (c - a).y - (b - a).y * (c - a).x).abs() / 2.0
        })
        .sum();
    assert!((area - 96.0).abs() < 0.5, "{area}");
}

#[test]
fn hit_prefers_nearest_then_upper_layer() {
    let mut s = CanvasStore::default();
    s.upsert("a", vec![linie(1, 0.0)]).unwrap();
    s.upsert("b", vec![linie(2, 0.2)]).unwrap();
    let i = SpatialIndex::build(&s);
    // Gleich weit von beiden (0,1): die obere Ebene gewinnt.
    assert_eq!(hit(&s, &i, [5.0, 0.1], 0.5), Some(2));
    // Näher an Linie 1.
    assert_eq!(hit(&s, &i, [5.0, 0.04], 0.5), Some(1));
    assert_eq!(hit(&s, &i, [5.0, 3.0], 0.5), None);
}

#[test]
fn filled_area_hits_inside_and_circle_outline_only_on_the_line() {
    let mut s = CanvasStore::default();
    s.upsert(
        "a",
        vec![
            Element {
                id: 1,
                style: style(Units::World, true),
                geometry: Geometry::Area {
                    outer: vec![[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]],
                    holes: vec![vec![[4.0, 4.0], [6.0, 4.0], [6.0, 6.0], [4.0, 6.0]]],
                },
            },
            Element {
                id: 2,
                style: style(Units::World, false),
                geometry: Geometry::Circle {
                    center: [20.0, 0.0],
                    radius: 3.0,
                },
            },
        ],
    )
    .unwrap();
    let i = SpatialIndex::build(&s);
    assert_eq!(hit(&s, &i, [1.0, 1.0], 0.1), Some(1));
    assert_eq!(hit(&s, &i, [5.0, 5.0], 0.1), None, "im Loch");
    assert_eq!(hit(&s, &i, [20.0, 0.0], 0.1), None, "Mitte des Kreises");
    assert_eq!(hit(&s, &i, [23.0, 0.0], 0.1), Some(2));
}

#[test]
fn window_vs_crossing() {
    let mut s = CanvasStore::default();
    s.upsert("a", vec![linie(1, 0.0)]).unwrap();
    let i = SpatialIndex::build(&s);
    let r = [[-1.0, -1.0], [5.0, 1.0]];
    assert!(in_box(&s, &i, r, BoxMode::Window).is_empty());
    assert_eq!(in_box(&s, &i, r, BoxMode::Crossing), vec![1]);
    assert_eq!(
        in_box(&s, &i, [[-1.0, -1.0], [11.0, 1.0]], BoxMode::Window),
        vec![1]
    );
    assert_eq!(box_mode(pos2(10.0, 0.0), pos2(50.0, 0.0)), BoxMode::Window);
    assert_eq!(
        box_mode(pos2(50.0, 0.0), pos2(10.0, 0.0)),
        BoxMode::Crossing
    );
}

#[test]
fn crossing_misses_an_outline_around_an_empty_rect() {
    let mut s = CanvasStore::default();
    s.upsert(
        "a",
        vec![Element {
            id: 1,
            style: style(Units::World, false),
            geometry: Geometry::Circle {
                center: [0.0, 0.0],
                radius: 10.0,
            },
        }],
    )
    .unwrap();
    let i = SpatialIndex::build(&s);
    // Ein Rahmen ganz im Inneren des ungefüllten Kreises berührt ihn nicht.
    assert!(in_box(&s, &i, [[-1.0, -1.0], [1.0, 1.0]], BoxMode::Crossing).is_empty());
    assert_eq!(
        in_box(&s, &i, [[9.0, -1.0], [11.0, 1.0]], BoxMode::Crossing),
        vec![1]
    );
}

#[test]
fn click_rules_like_sketch() {
    let mut sel = BTreeSet::new();
    click(&mut sel, Some(1), false);
    click(&mut sel, Some(2), true);
    assert_eq!(sel, [1, 2].into());
    click(&mut sel, Some(1), true);
    assert_eq!(sel, [2].into());
    click(&mut sel, None, true);
    assert_eq!(sel, [2].into());
    click(&mut sel, None, false);
    assert!(sel.is_empty());
    boxed(&mut sel, vec![3, 4], false);
    boxed(&mut sel, vec![5], true);
    assert_eq!(sel, [3, 4, 5].into());
    boxed(&mut sel, vec![6], false);
    assert_eq!(sel, [6].into());
}

#[test]
fn hidden_and_zero_ids_not_hit() {
    let mut s = CanvasStore::default();
    s.upsert("a", vec![linie(1, 0.0), linie(0, 1.0)]).unwrap();
    s.upsert("b", vec![linie(2, 2.0)]).unwrap();
    let mut infos: Vec<LayerInfo> = s.layers().iter().map(|l| l.info.clone()).collect();
    let i = SpatialIndex::build(&s);
    assert_eq!(i.len(), 2);
    assert_eq!(hit(&s, &i, [5.0, 1.0], 0.1), None, "Kennung 0");
    assert_eq!(hit(&s, &i, [5.0, 0.0], 0.1), Some(1));
    infos[1].visible = false;
    infos[0].selectable = false;
    infos[0].color = LayerColor::Rgba([1, 2, 3, 255]);
    s.set_layers(infos);
    let i = SpatialIndex::build(&s);
    assert!(i.is_empty());
    assert_eq!(hit(&s, &i, [5.0, 0.0], 0.1), None);
    assert_eq!(hit(&s, &i, [5.0, 2.0], 0.1), None);
}

#[test]
fn index_query_has_no_duplicates() {
    let mut s = CanvasStore::default();
    s.upsert("a", (1..=50).map(|i| linie(i, i as f64)).collect())
        .unwrap();
    let i = SpatialIndex::build(&s);
    let all = i.query([[-1.0, -1.0], [20.0, 60.0]]);
    assert_eq!(all, (1..=50).collect::<Vec<_>>());
    assert_eq!(i.query([[-1.0, 24.5], [20.0, 25.5]]), vec![25]);
}

#[test]
fn paint_runs_headless_with_text_overlay_and_transform() {
    use egui::{Id, Rect, vec2};
    use planora_app::canvas::mesh::{paint, paint_overlay};
    use planora_app::canvas::xform::CanvasXform;
    let mut s = zwei_ebenen();
    s.upsert(
        "t",
        vec![Element {
            id: 7,
            style: style(Units::World, false),
            geometry: Geometry::Text {
                at: [2.0, 2.0],
                text: "R7".into(),
                height: 2.0,
                height_units: Units::World,
                align: planora_plugin_api::draw::Align::Center,
                rotation_deg: 30.0,
            },
        }],
    )
    .unwrap();
    let c = LayerCache::build(&s, 4.0);
    let x = CanvasXform::default();
    let rect = Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 600.0));
    let ctx = egui::Context::default();
    let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
        let ctx = ui.ctx();
        paint(ctx, Id::NULL, &c, &s, &x, rect, &|_| None);
        paint_overlay(
            ctx,
            Id::NULL,
            &s,
            &[1, 7],
            planora_plugin_api::draw::ColorRole::Selection,
            (&x, rect),
            false,
        );
    });
    assert!(!out.shapes.is_empty());
    out.textures_delta.clear();
}
