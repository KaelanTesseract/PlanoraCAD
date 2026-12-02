//! Zwischenspeicher der Netze, Raster, Treffer und Auswahl (Plug-ins Etappe 3, Task 8).

use egui::{Event, Modifiers, PointerButton, Pos2, Rect, pos2, vec2};
use planora_app::canvas::index::SpatialIndex;
use planora_app::canvas::mesh::LayerCache;
use planora_app::canvas::registry::intern;
use planora_app::canvas::select::{BoxMode, box_mode, boxed, click, hit, in_box};
use planora_app::canvas::store::{CanvasStore, LayerColor, LayerInfo};
use planora_app::canvas::tool::{self, CanvasUi};
use planora_app::canvas::xform::CanvasXform;
use planora_app::plugin_canvas::CanvasShared;
use planora_plugin_api::draw::{Align, Color, ColorRole, Element, Geometry, Style, Units};
use std::collections::BTreeSet;
use std::time::{Duration, Instant};

fn style(width_units: Units, fill: bool) -> Style {
    Style {
        color: Color::Role(ColorRole::Foreground),
        width: 0.01,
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
    s.set_layers(infos.clone()).unwrap();
    assert_eq!(c.update(&s, 4.0, Instant::now()), 0);
    assert!(c.get("a").is_none());
    infos[0].visible = true;
    s.set_layers(infos).unwrap();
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
    assert_eq!(hit(&s, &i, [5.0, 0.1], 0.5, 4.0), Some(2));
    // Näher an Linie 1.
    assert_eq!(hit(&s, &i, [5.0, 0.04], 0.5, 4.0), Some(1));
    assert_eq!(hit(&s, &i, [5.0, 3.0], 0.5, 4.0), None);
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
    assert_eq!(hit(&s, &i, [1.0, 1.0], 0.1, 4.0), Some(1));
    assert_eq!(hit(&s, &i, [5.0, 5.0], 0.1, 4.0), None, "im Loch");
    assert_eq!(
        hit(&s, &i, [20.0, 0.0], 0.1, 4.0),
        None,
        "Mitte des Kreises"
    );
    assert_eq!(hit(&s, &i, [23.0, 0.0], 0.1, 4.0), Some(2));
}

#[test]
fn window_vs_crossing() {
    let mut s = CanvasStore::default();
    s.upsert("a", vec![linie(1, 0.0)]).unwrap();
    let i = SpatialIndex::build(&s);
    let r = [[-1.0, -1.0], [5.0, 1.0]];
    assert!(in_box(&s, &i, r, BoxMode::Window, 4.0).is_empty());
    assert_eq!(in_box(&s, &i, r, BoxMode::Crossing, 4.0), vec![1]);
    assert_eq!(
        in_box(&s, &i, [[-1.0, -1.0], [11.0, 1.0]], BoxMode::Window, 4.0),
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
    assert!(in_box(&s, &i, [[-1.0, -1.0], [1.0, 1.0]], BoxMode::Crossing, 4.0).is_empty());
    assert_eq!(
        in_box(&s, &i, [[9.0, -1.0], [11.0, 1.0]], BoxMode::Crossing, 4.0),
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
    assert_eq!(hit(&s, &i, [5.0, 1.0], 0.1, 4.0), None, "Kennung 0");
    assert_eq!(hit(&s, &i, [5.0, 0.0], 0.1, 4.0), Some(1));
    infos[1].visible = false;
    infos[0].selectable = false;
    infos[0].color = LayerColor::Rgba([1, 2, 3, 255]);
    s.set_layers(infos).unwrap();
    let i = SpatialIndex::build(&s);
    assert!(i.is_empty());
    assert_eq!(hit(&s, &i, [5.0, 0.0], 0.1, 4.0), None);
    assert_eq!(hit(&s, &i, [5.0, 2.0], 0.1, 4.0), None);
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

fn kreis(id: u64, x: f64) -> Element {
    Element {
        id,
        style: style(Units::World, false),
        geometry: Geometry::Circle {
            center: [x, 0.0],
            radius: 3.0,
        },
    }
}

#[test]
fn curve_layer_rebuilds_on_zoom_in_but_not_out() {
    let mut s = CanvasStore::default();
    s.upsert("a", vec![kreis(1, 0.0)]).unwrap();
    let mut c = LayerCache::build(&s, 4.0);
    assert!(c.get("a").unwrap().curves && !c.get("a").unwrap().screen_units);
    let t0 = Instant::now();
    assert_eq!(c.update(&s, 6.0, t0 + ms(100)), 0, "1,5-fach");
    assert_eq!(c.update(&s, 1.0, t0 + ms(200)), 0, "Verkleinern");
    assert_eq!(c.update(&s, 12.0, t0 + ms(300)), 1, "3-fach");
    assert_eq!(c.get("a").unwrap().built_px_per_mm, 12.0);
    assert_eq!(c.update(&s, 12.0, t0 + ms(400)), 0);
}

#[test]
fn throttled_rebuild_reports_the_wait() {
    let s = zwei_ebenen();
    let mut c = LayerCache::build(&s, 4.0);
    let t0 = Instant::now();
    assert_eq!(c.update(&s, 4.5, t0), 0);
    assert_eq!(c.pending(), None);
    assert_eq!(c.update(&s, 8.0, t0), 1);
    assert_eq!(c.pending(), None);
    assert_eq!(c.update(&s, 16.0, t0 + ms(10)), 0);
    assert_eq!(c.pending(), Some(ms(40)));
    assert_eq!(c.update(&s, 16.0, t0 + ms(60)), 1);
    assert_eq!(c.pending(), None);
}

#[test]
fn screen_height_text_hits_inside_its_body() {
    use planora_plugin_api::draw::Align;
    let mut s = CanvasStore::default();
    s.upsert(
        "a",
        vec![Element {
            id: 1,
            style: style(Units::World, false),
            geometry: Geometry::Text {
                at: [0.0, 0.0],
                text: "ABCDEFGHIJ".into(),
                height: 12.0,
                height_units: Units::Screen,
                align: Align::BottomLeft,
                rotation_deg: 0.0,
            },
        }],
    )
    .unwrap();
    let i = SpatialIndex::build(&s);
    // Bei 4 px/mm: 3 mm hoch, etwa 10 * 0,55 * 3 = 16,5 mm breit.
    assert_eq!(hit(&s, &i, [8.0, 1.5], 0.1, 4.0), Some(1));
    assert_eq!(hit(&s, &i, [30.0, 1.5], 0.1, 4.0), None);
    // Bei 40 px/mm ist derselbe Text zehnmal kleiner (0,3 mm hoch).
    assert_eq!(hit(&s, &i, [8.0, 0.15], 0.01, 40.0), None);
    assert_eq!(hit(&s, &i, [0.5, 0.15], 0.01, 40.0), Some(1));
    assert_eq!(
        in_box(&s, &i, [[-1.0, -1.0], [20.0, 5.0]], BoxMode::Window, 4.0),
        vec![1]
    );
    assert!(in_box(&s, &i, [[-1.0, -1.0], [5.0, 5.0]], BoxMode::Window, 4.0).is_empty());
    assert_eq!(
        in_box(&s, &i, [[10.0, 0.0], [12.0, 1.0]], BoxMode::Crossing, 4.0),
        vec![1]
    );
}

#[test]
fn world_stroke_counts_with_half_its_width() {
    let mut s = CanvasStore::default();
    let mut dick = linie(1, 0.0);
    dick.style.width = 2.0;
    s.upsert("a", vec![dick]).unwrap();
    let i = SpatialIndex::build(&s);
    // Linie y = 0, 2 mm breit: sichtbar bis y = 1.
    assert_eq!(hit(&s, &i, [5.0, 0.95], 0.05, 4.0), Some(1));
    assert_eq!(hit(&s, &i, [5.0, 1.2], 0.05, 4.0), None);
    // Der Rahmen knapp neben dem Strich berührt ihn, ganz drin ist er nicht.
    let r = [[2.0, 0.9], [4.0, 3.0]];
    assert_eq!(in_box(&s, &i, r, BoxMode::Crossing, 4.0), vec![1]);
    assert!(in_box(&s, &i, [[2.0, 1.1], [4.0, 3.0]], BoxMode::Crossing, 4.0).is_empty());
}

fn two_line_store() -> CanvasStore {
    let mut s = CanvasStore::default();
    let mut a = linie(1, 0.0);
    a.style.color = Color::Rgba([255, 0, 0, 255]);
    let mut b = linie(2, 5.0);
    b.style.color = Color::Rgba([0, 255, 0, 255]);
    s.upsert("a", vec![a]).unwrap();
    s.upsert("b", vec![b]).unwrap();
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
    s
}

#[test]
fn paint_order_follows_layers_text_above_its_mesh_overlay_last() {
    use egui::epaint::Shape;
    use egui::{Rect, vec2};
    use planora_app::canvas::mesh::{paint, paint_overlay};
    use planora_app::canvas::xform::CanvasXform;
    let s = two_line_store();
    let c = LayerCache::build(&s, 4.0);
    let x = CanvasXform::default();
    let rect = Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 600.0));
    let ctx = egui::Context::default();
    let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
        let painter = ui.painter().clone();
        paint(&painter, &c, &s, &x, rect, &|_| None);
        paint_overlay(
            &painter,
            &s,
            &[1, 7],
            planora_plugin_api::draw::ColorRole::Selection,
            (&x, rect),
            false,
        );
    });
    out.textures_delta.clear();
    // Reihenfolge: Netz a (rot), Netz b (grün), Schrift t, Hervorhebung.
    let mine: Vec<&Shape> = out
        .shapes
        .iter()
        .map(|cs| &cs.shape)
        .filter(|sh| matches!(sh, Shape::Mesh(_) | Shape::Text(_)))
        .collect();
    let tint = |sh: &Shape| match sh {
        Shape::Mesh(m) => m.vertices.first().map(|v| v.color.to_array()),
        _ => None,
    };
    assert_eq!(mine.len(), 4, "{}", mine.len());
    assert_eq!(tint(mine[0]).unwrap()[0], 255);
    assert_eq!(tint(mine[1]).unwrap()[1], 255);
    assert!(matches!(mine[2], Shape::Text(_)));
    assert!(matches!(mine[3], Shape::Mesh(_)));
    assert_ne!(tint(mine[3]), tint(mine[0]));
    // Die Umrechnung liegt am Netz, nicht an den Punkten.
    let at = out
        .shapes
        .iter()
        .find(|cs| matches!(&cs.shape, Shape::Mesh(m) if m.vertices.first().is_some_and(|v| v.color.r() == 255 && v.color.g() == 0)))
        .unwrap();
    assert!((at.transform_after_tessellation.scaling - 1.0).abs() < 1e-6);
}

#[test]
fn mesh_clip_is_screen_clip_and_transform_matches_the_view() {
    use egui::epaint::Shape;
    use egui::{Rect, vec2};
    use planora_app::canvas::mesh::paint;
    use planora_app::canvas::xform::CanvasXform;
    let s = two_line_store();
    let c = LayerCache::build(&s, 4.0);
    // Maßstab anders als beim Bauen: Skalierung 2, Verschiebung zum Weltpunkt der Ebene.
    let x = CanvasXform {
        px_per_mm: 8.0,
        center_mm: [1.0, 2.0],
        fit_pending: false,
    };
    let rect = Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 600.0));
    let screen_clip = Rect::from_min_max(pos2(100.0, 150.0), pos2(500.0, 400.0));
    let ctx = egui::Context::default();
    let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
        let painter = ui.painter().with_clip_rect(screen_clip);
        paint(&painter, &c, &s, &x, rect, &|_| None);
    });
    out.textures_delta.clear();
    let m = c.get("a").unwrap();
    let cs = out
        .shapes
        .iter()
        .find(|cs| matches!(&cs.shape, Shape::Mesh(sh) if sh.vertices.first().is_some_and(|v| v.color.r() == 255 && v.color.g() == 0)))
        .unwrap();
    let want = screen_clip.intersect(rect);
    let got = cs.clip_rect;
    for (a, b) in [
        (got.min.x, want.min.x),
        (got.min.y, want.min.y),
        (got.max.x, want.max.x),
        (got.max.y, want.max.y),
    ] {
        assert!((a - b).abs() < 0.01, "{got:?} gegen {want:?}");
    }
    let t = cs.transform_after_tessellation;
    assert!((t.scaling - 2.0).abs() < 1e-6, "{}", t.scaling);
    let o = x.to_screen(rect, m.origin);
    assert!((t.translation.x - o.x).abs() < 0.01 && (t.translation.y - o.y).abs() < 0.01);
}

/// Texte in Bildschirmhöhe werden als `labels` beim Malen gesetzt, nicht ins Netz: Zoomen baut
/// ihre Ebene nicht neu (E3-029), auch nicht mit Strichbreite in Bildschirmpunkten.
#[test]
fn screen_text_no_rebuild_on_zoom() {
    let text = |id: u64, width_units: Units| Element {
        id,
        style: style(width_units, false),
        geometry: Geometry::Text {
            at: [0.0, 0.0],
            text: "Maß".into(),
            height: 12.0,
            height_units: Units::Screen,
            align: Align::BottomLeft,
            rotation_deg: 0.0,
        },
    };
    let mut s = CanvasStore::default();
    s.upsert("t", vec![text(1, Units::World), text(2, Units::Screen)])
        .unwrap();
    let mut c = LayerCache::build(&s, 4.0);
    assert_eq!(c.layer_builds(), 1);
    assert!(!c.get("t").unwrap().screen_units);
    let t0 = Instant::now();
    assert_eq!(c.update(&s, 40.0, t0 + ms(500)), 0);
    assert_eq!(c.update(&s, 0.4, t0 + ms(1000)), 0);
    assert_eq!(c.layer_builds(), 1);
}

/// Die Fläche in 200 x 200 Bildpunkten, 10 px je mm, Mitte im Ursprung: Weltpunkt (x, y) liegt
/// bei (100 + 10 x, 100 - 10 y).
fn flaeche() -> Rect {
    Rect::from_min_size(Pos2::ZERO, vec2(200.0, 200.0))
}

fn knopf(at: Pos2, pressed: bool) -> Event {
    Event::PointerButton {
        pos: at,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::default(),
    }
}

/// Ein Druck mit Loslassen `dx` Bildpunkte weiter rechts auf Linie 1 (ohne Auswahl): liefert die
/// Auswahl danach.
fn druck_mit_bewegung(name: &str, dx: f32) -> BTreeSet<u64> {
    let shared = CanvasShared::default();
    let w = intern("planora.test-klick", name);
    shared.with_store(1, w, |s| s.upsert("a", vec![linie(1, 0.0)]).unwrap());
    let mut ui = CanvasUi::default();
    ui.views.entry(w).or_default().xform = CanvasXform {
        px_per_mm: 10.0,
        center_mm: [0.0, 0.0],
        fit_pending: false,
    };
    let at = pos2(150.0, 100.0);
    let to = pos2(150.0 + dx, 100.0);
    let events = [knopf(at, true), Event::PointerMoved(to), knopf(to, false)];
    tool::frame_input(&mut ui, &shared, 1, w, flaeche(), &events);
    shared.with_store(1, w, |s| s.selection.clone())
}

/// Bis zur gemeinsamen Schwelle `CLICK_SLOP_PX` (6 px) bleibt ein Druck ein Klick (wie Fusion);
/// erst darüber wird er ein Rahmen (E3-037).
#[test]
fn small_move_is_click() {
    assert_eq!(tool::CLICK_SLOP_PX, 6.0);
    // 4 px: Klick, trifft Linie 1.
    assert_eq!(druck_mit_bewegung("vier", 4.0), BTreeSet::from([1]));
    // Genau 6 px: noch ein Klick.
    assert_eq!(druck_mit_bewegung("sechs", 6.0), BTreeSet::from([1]));
    // 7 px: Rahmen von x = 5 bis 5,7 mm; die Linie liegt nicht ganz darin.
    assert_eq!(druck_mit_bewegung("sieben", 7.0), BTreeSet::new());
}
