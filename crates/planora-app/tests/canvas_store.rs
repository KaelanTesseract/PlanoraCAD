//! Der Ebenenspeicher der Zeichenflächen (Plug-ins Etappe 3, Task 6).

use planora_app::canvas::registry::{intern, key, name};
use planora_app::canvas::store::{
    CanvasError, CanvasStore, LayerColor, LayerInfo, MAX_LAYERS, MAX_SNAP_POINTS,
    MAX_WORKSPACE_ELEMENTS, MAX_WORKSPACE_POINTS, MAX_WORKSPACE_TEXT_BYTES,
};
use planora_app::msg::Msg;
use planora_app::plugin_canvas::CanvasShared;
use planora_plugin_api::draw::{Color, ColorRole, Element, Geometry, Style, Units};
use planora_plugin_host::canvas::CanvasCall;
use planora_plugin_host::runtime::{
    ColorRole as HostRole, LayerColor as HostColor, LayerInfo as HostLayer,
};
use std::collections::BTreeSet;

fn style() -> Style {
    Style {
        color: Color::Layer,
        width: 1.0,
        width_units: Units::Screen,
        dashed: false,
        fill: None,
    }
}

fn linie(id: u64, x: f64) -> Element {
    Element {
        id,
        style: style(),
        geometry: Geometry::Line {
            a: [x, 0.0],
            b: [x + 1.0, 1.0],
        },
    }
}

fn punkt(id: u64) -> Element {
    Element {
        id,
        style: style(),
        geometry: Geometry::Circle {
            center: [0.0, 0.0],
            radius: 1.0,
        },
    }
}

fn info(id: &str, order: i32, visible: bool, selectable: bool) -> LayerInfo {
    LayerInfo {
        id: id.into(),
        label: id.into(),
        order,
        visible,
        selectable,
        color: LayerColor::Role(ColorRole::Foreground),
    }
}

fn host_layer(color: HostColor) -> HostLayer {
    HostLayer {
        id: "l".into(),
        label_key: "key".into(),
        order: 3,
        visible: true,
        selectable: true,
        color,
    }
}

fn upsert(ws: &str, layer: &str, id: u64) -> CanvasCall {
    CanvasCall::Upsert {
        workspace: ws.into(),
        layer: layer.into(),
        elements: vec![linie(id, 0.0)],
    }
}

#[test]
fn upsert_replaces_by_id() {
    let mut s = CanvasStore::default();
    s.upsert("a", vec![linie(1, 0.0), linie(2, 0.0)]).unwrap();
    s.upsert("a", vec![linie(1, 5.0)]).unwrap();
    assert_eq!(s.len(), 2);
    assert_eq!(s.element(1).unwrap().1.bounds()[0][0], 5.0);
}

#[test]
fn ids_unique_across_layers() {
    let mut s = CanvasStore::default();
    s.upsert("a", vec![linie(1, 0.0)]).unwrap();
    assert_eq!(
        s.upsert("b", vec![linie(2, 0.0), linie(1, 0.0)]),
        Err(CanvasError::DuplicateId(1))
    );
    assert_eq!(s.len(), 1);
    // Auch die neue Ebene "b" entsteht nicht halb.
    assert_eq!(s.layers().len(), 1);
    assert!(s.element(2).is_none());
}

#[test]
fn id_zero_is_kept_but_not_selectable() {
    let mut s = CanvasStore::default();
    s.upsert("a", vec![linie(0, 0.0), linie(0, 1.0)]).unwrap();
    assert_eq!(s.len(), 2);
    assert!(!s.set_selection(&[0]));
    assert!(s.element(0).is_none());
}

#[test]
fn million_limit() {
    let mut s = CanvasStore::default();
    s.upsert(
        "a",
        (1..=MAX_WORKSPACE_ELEMENTS as u64).map(punkt).collect(),
    )
    .unwrap();
    let r = s.upsert("a", vec![punkt(u64::MAX)]);
    assert!(matches!(r, Err(CanvasError::TooMany { .. })));
    assert_eq!(s.len(), MAX_WORKSPACE_ELEMENTS);
    // Ersetzen zählt nicht doppelt, Elemente ohne Kennung schon.
    s.upsert("a", vec![punkt(7)]).unwrap();
    assert!(matches!(
        s.upsert("a", vec![punkt(0)]),
        Err(CanvasError::TooMany { .. })
    ));
    // Frei werdender Platz zählt wieder.
    s.remove("a", &[1]);
    s.upsert("a", vec![punkt(0)]).unwrap();
    assert_eq!(s.len(), MAX_WORKSPACE_ELEMENTS);
}

#[test]
fn limit_counts_across_calls_and_layers() {
    let mut s = CanvasStore::default();
    s.upsert(
        "a",
        (1..=MAX_WORKSPACE_ELEMENTS as u64 - 1).map(punkt).collect(),
    )
    .unwrap();
    s.upsert("b", vec![punkt(u64::MAX)]).unwrap();
    assert!(matches!(
        s.upsert("c", vec![punkt(u64::MAX - 1)]),
        Err(CanvasError::TooMany { .. })
    ));
    assert_eq!(s.layers().len(), 2);
}

#[test]
fn selection_filters_hidden_and_locked() {
    let mut s = CanvasStore::default();
    s.upsert("a", vec![linie(1, 0.0)]).unwrap();
    s.upsert("b", vec![linie(2, 0.0)]).unwrap();
    s.upsert("c", vec![linie(3, 0.0)]).unwrap();
    s.set_layers(vec![
        info("a", 0, false, true),
        info("b", 1, true, false),
        info("c", 2, true, true),
    ])
    .unwrap();
    assert!(s.set_selection(&[1, 2, 3, 99]));
    assert_eq!(s.selection, BTreeSet::from([3]));
    assert!(!s.set_selection(&[3]));
}

#[test]
fn set_layers_keeps_unlisted_layers_orders_and_prunes() {
    let mut s = CanvasStore::default();
    s.upsert("a", vec![linie(1, 0.0)]).unwrap();
    s.upsert("b", vec![linie(2, 0.0)]).unwrap();
    s.set_selection(&[1, 2]);
    s.set_layers(vec![info("b", 0, true, true), info("a", 5, true, false)])
        .unwrap();
    let ids: Vec<_> = s.layers().iter().map(|l| l.info.id.as_str()).collect();
    assert_eq!(ids, ["b", "a"]);
    assert_eq!(s.len(), 2);
    assert_eq!(s.selection, BTreeSet::from([2]));
    // Eine nicht genannte Ebene behält Elemente, Fangpunkte und Angaben und folgt den genannten.
    s.set_snap_points("a", vec![[1.0, 2.0]]).unwrap();
    s.set_layers(vec![info("b", 0, true, true)]).unwrap();
    assert_eq!(s.len(), 2);
    assert!(s.element(1).is_some());
    assert_eq!(s.snap_points().collect::<Vec<_>>(), [[1.0, 2.0]]);
    let ids: Vec<_> = s.layers().iter().map(|l| l.info.id.as_str()).collect();
    assert_eq!(ids, ["b", "a"]);
    assert_eq!(s.layers()[1].info.order, 5);
    assert!(!s.layers()[1].info.selectable);
    // Die Kennung bleibt belegt.
    assert_eq!(
        s.upsert("b", vec![linie(1, 0.0)]),
        Err(CanvasError::DuplicateId(1))
    );
    // Genannte stehen vorn, auch mit größerer `order`; nicht genannte behalten ihre Reihenfolge.
    s.upsert("c", vec![linie(3, 0.0)]).unwrap();
    s.set_layers(vec![info("c", 99, true, true)]).unwrap();
    let ids: Vec<_> = s.layers().iter().map(|l| l.info.id.as_str()).collect();
    assert_eq!(ids, ["c", "b", "a"]);
    assert_eq!(s.len(), 3);
}

#[test]
fn remove_and_clear_update_counts_and_selection() {
    let mut s = CanvasStore::default();
    s.upsert("a", vec![linie(1, 0.0), linie(2, 0.0), linie(0, 0.0)])
        .unwrap();
    s.upsert("b", vec![linie(3, 0.0)]).unwrap();
    s.set_selection(&[1, 2, 3]);
    s.remove("a", &[1, 3, 0]); // 3 gehört zu b, 0 bleibt
    assert_eq!(s.len(), 3);
    assert_eq!(s.selection, BTreeSet::from([2, 3]));
    s.clear_layer("a");
    assert_eq!(s.len(), 1);
    assert_eq!(s.selection, BTreeSet::from([3]));
    assert_eq!(s.layers().len(), 2);
}

#[test]
fn revision_grows_on_each_change() {
    let mut s = CanvasStore::default();
    let r0 = s.revision;
    s.upsert("a", vec![linie(1, 0.0)]).unwrap();
    let r1 = s.revision;
    assert!(r1 > r0);
    let l1 = s.layers()[0].revision;
    s.remove("a", &[1]);
    assert!(s.revision > r1);
    assert!(s.layers()[0].revision > l1);
}

#[test]
fn bounds_cover_visible_layers() {
    let mut s = CanvasStore::default();
    assert_eq!(s.bounds(), None);
    s.upsert("a", vec![linie(1, 0.0)]).unwrap();
    s.upsert("b", vec![linie(2, 10.0)]).unwrap();
    assert_eq!(s.bounds(), Some([[0.0, 0.0], [11.0, 1.0]]));
    s.set_layers(vec![info("a", 0, true, true), info("b", 1, false, true)])
        .unwrap();
    assert_eq!(s.bounds(), Some([[0.0, 0.0], [1.0, 1.0]]));
}

#[test]
fn grid_must_be_positive_and_finite() {
    let mut s = CanvasStore::default();
    for bad in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        assert_eq!(s.set_grid(bad), Err(CanvasError::BadGrid));
    }
    s.set_grid(2.5).unwrap();
    assert_eq!(s.grid_mm, 2.5);
}

#[test]
fn stores_are_per_tab() {
    let c = CanvasShared::default();
    let w = intern("p", "a");
    c.set_active_tab(1);
    c.apply("p", upsert("a", "l", 1)).unwrap();
    c.set_active_tab(2);
    assert_eq!(c.with_store(2, w, |s| s.len()), 0);
    assert_eq!(c.with_store(1, w, |s| s.len()), 1);
    c.forget_tab(1);
    assert_eq!(c.with_store(1, w, |s| s.len()), 0);
}

#[test]
fn stores_are_per_workspace() {
    let c = CanvasShared::default();
    c.set_active_tab(1);
    c.apply("p", upsert("w1", "l", 1)).unwrap();
    c.apply("p", upsert("w2", "l", 1)).unwrap();
    assert_eq!(c.with_store(1, intern("p", "w1"), |s| s.len()), 1);
    assert_eq!(c.with_store(1, intern("p", "w2"), |s| s.len()), 1);
}

#[test]
fn apply_without_tab_fails_and_errors_become_text() {
    let c = CanvasShared::default();
    assert!(c.apply("p", upsert("a", "l", 1)).is_err());
    c.set_active_tab(1);
    c.apply("p", upsert("e", "l", 1)).unwrap();
    let e = c.apply("p", upsert("e", "m", 1)).unwrap_err();
    assert!(e.contains('1'), "{e}");
    let grid = CanvasCall::SetGrid {
        workspace: "e".into(),
        spacing: 0.0,
    };
    assert!(!c.apply("p", grid).unwrap_err().is_empty());
}

#[test]
fn million_limit_is_reported_through_apply() {
    let c = CanvasShared::default();
    c.set_active_tab(1);
    let els: Vec<Element> = (1..=MAX_WORKSPACE_ELEMENTS as u64).map(punkt).collect();
    let call = |elements| CanvasCall::Upsert {
        workspace: "big".into(),
        layer: "l".into(),
        elements,
    };
    c.apply("p", call(els)).unwrap();
    let e = c.apply("p", call(vec![punkt(u64::MAX)])).unwrap_err();
    assert!(!e.is_empty());
    assert_eq!(
        c.with_store(1, intern("p", "big"), |s| s.len()),
        MAX_WORKSPACE_ELEMENTS
    );
}

// ---------------------------------------------------------------- Grenzen je Arbeitsbereich

/// Ein Linienzug mit `n` Punkten.
fn zug(id: u64, n: usize) -> Element {
    Element {
        id,
        style: style(),
        geometry: Geometry::Polyline {
            points: (0..n).map(|i| [i as f64, 0.0]).collect(),
            closed: false,
        },
    }
}

#[test]
fn layer_limit_on_every_path() {
    // `upsert` legt unbekannte Ebenen an: höchstens MAX_LAYERS, dann ändert sich nichts.
    let mut s = CanvasStore::default();
    for i in 0..MAX_LAYERS {
        s.upsert(&format!("l{i}"), vec![punkt(i as u64 + 1)])
            .unwrap();
    }
    let rev = s.revision;
    assert_eq!(
        s.upsert("zu-viel", vec![punkt(999)]),
        Err(CanvasError::TooManyLayers { max: MAX_LAYERS })
    );
    assert_eq!(s.revision, rev);
    assert_eq!(s.len(), MAX_LAYERS);
    // Eine vorhandene Ebene nimmt weiter auf.
    s.upsert("l0", vec![punkt(1000)]).unwrap();
    // `set-layers` mit nur einer neuen Ebene darüber hinaus scheitert ganz.
    assert_eq!(
        s.set_layers(vec![info("l0", 0, true, true), info("neu", 1, true, true)]),
        Err(CanvasError::TooManyLayers { max: MAX_LAYERS })
    );
    s.set_layers(vec![info("l0", 5, false, true)]).unwrap();
    // Fangpunkte für mehr als MAX_LAYERS Ebenen.
    let mut s = CanvasStore::default();
    for i in 0..MAX_LAYERS {
        s.set_snap_points(&format!("f{i}"), vec![[0.0, 0.0]])
            .unwrap();
    }
    assert_eq!(
        s.set_snap_points("zu-viel", vec![[0.0, 0.0]]),
        Err(CanvasError::TooManyLayers { max: MAX_LAYERS })
    );
    assert_eq!(s.snap_points().count(), MAX_LAYERS);
    // Leeren und Ersetzen einer vorhandenen gehen.
    s.set_snap_points("f0", vec![[1.0, 1.0], [2.0, 2.0]])
        .unwrap();
    s.set_snap_points("f1", Vec::new()).unwrap();
    s.set_snap_points("neu", vec![[0.0, 0.0]]).unwrap();
}

#[test]
fn snap_points_are_limited_per_workspace() {
    let mut s = CanvasStore::default();
    let half = vec![[0.0, 0.0]; MAX_SNAP_POINTS / 2];
    s.set_snap_points("a", half.clone()).unwrap();
    s.set_snap_points("b", half.clone()).unwrap();
    assert_eq!(
        s.set_snap_points("c", vec![[0.0, 0.0]]),
        Err(CanvasError::TooManySnapPoints {
            max: MAX_SNAP_POINTS
        })
    );
    // Ersetzen zählt die alten Punkte der Ebene nicht mit.
    s.set_snap_points("a", half).unwrap();
    s.set_snap_points("b", Vec::new()).unwrap();
    s.set_snap_points("c", vec![[0.0, 0.0]; 10]).unwrap();
    assert_eq!(s.snap_points().count(), MAX_SNAP_POINTS / 2 + 10);
}

#[test]
fn points_of_elements_and_snap_share_a_budget() {
    let mut s = CanvasStore::default();
    // Linienzüge mit je 100 000 Punkten bis knapp unter die Grenze.
    let per = 100_000;
    let n = MAX_WORKSPACE_POINTS / per;
    for i in 0..n - 1 {
        s.upsert("a", vec![zug(i as u64 + 1, per)]).unwrap();
    }
    // Noch ein Zug passt, dann nicht einmal ein Fangpunkt mehr.
    s.upsert("a", vec![zug(n as u64, per)]).unwrap();
    let rev = s.revision;
    assert_eq!(
        s.set_snap_points("a", vec![[0.0, 0.0]]),
        Err(CanvasError::TooManyPoints {
            max: MAX_WORKSPACE_POINTS
        })
    );
    assert_eq!(
        s.upsert("a", vec![zug(0, 2)]),
        Err(CanvasError::TooManyPoints {
            max: MAX_WORKSPACE_POINTS
        })
    );
    assert_eq!(s.revision, rev);
    // Ersetzen zählt das alte Element nicht mit; Entfernen und Leeren geben Punkte frei.
    s.upsert("a", vec![zug(1, per)]).unwrap();
    assert!(s.upsert("a", vec![zug(1, per + 1)]).is_err());
    s.remove("a", &[1]);
    s.set_snap_points("a", vec![[0.0, 0.0]; per]).unwrap();
    s.clear_layer("a");
    s.upsert("b", vec![zug(0, MAX_WORKSPACE_POINTS - per)])
        .unwrap();
}

fn text(id: u64, bytes: usize) -> Element {
    Element {
        id,
        style: style(),
        geometry: Geometry::Text {
            at: [0.0, 0.0],
            text: "a".repeat(bytes),
            height: 1.0,
            height_units: Units::Screen,
            align: planora_plugin_api::draw::Align::Left,
            rotation_deg: 0.0,
        },
    }
}

fn bild(id: u64, path_bytes: usize) -> Element {
    Element {
        id,
        style: style(),
        geometry: Geometry::Image {
            path: "p".repeat(path_bytes),
            min: [0.0, 0.0],
            size: [1.0, 1.0],
        },
    }
}

const TEXT_MAX: usize = planora_plugin_api::draw::MAX_TEXT_BYTES;

/// Füllt die Ebene "a" mit Texten zu je 4 KiB bis genau an die Grenze; liefert die Anzahl.
fn fill_text(s: &mut CanvasStore) -> u64 {
    let n = (MAX_WORKSPACE_TEXT_BYTES / TEXT_MAX) as u64;
    for i in 1..=n {
        s.upsert("a", vec![text(i, TEXT_MAX)]).unwrap();
    }
    n
}

#[test]
fn text_bytes_are_limited_per_workspace() {
    let mut s = CanvasStore::default();
    let n = fill_text(&mut s);
    // 16 384 Texte zu 4 KiB füllen die 64 MiB genau: der Text nach der Grenze scheitert ganz.
    let rev = s.revision;
    assert_eq!(
        s.upsert("a", vec![text(n + 1, 1)]),
        Err(CanvasError::TooMuchText {
            max: MAX_WORKSPACE_TEXT_BYTES
        })
    );
    assert_eq!(s.revision, rev);
    assert_eq!(s.len(), n as usize);
    assert!(s.element(n + 1).is_none());
    // Ersetzen durch einen größeren Text scheitert, durch einen kleineren gelingt.
    assert!(s.upsert("a", vec![text(1, TEXT_MAX + 1)]).is_err());
    s.upsert("a", vec![text(1, 10)]).unwrap();
    s.upsert("a", vec![text(n + 1, TEXT_MAX - 10)]).unwrap();
    // Ein anderer Tab hat sein eigenes Budget.
    let mut other = CanvasStore::default();
    other.upsert("a", vec![text(1, TEXT_MAX)]).unwrap();
}

#[test]
fn removing_text_frees_budget() {
    let mut s = CanvasStore::default();
    let n = fill_text(&mut s);
    assert!(s.upsert("a", vec![text(n + 1, TEXT_MAX)]).is_err());
    s.remove("a", &[1]);
    s.upsert("a", vec![text(n + 1, TEXT_MAX)]).unwrap();
    // Leeren der Ebene gibt alles frei (auch Texte ohne Kennung).
    assert!(s.upsert("a", vec![text(0, 1)]).is_err());
    s.clear_layer("a");
    s.upsert("a", vec![text(0, TEXT_MAX); n as usize]).unwrap();
    assert!(s.upsert("a", vec![text(0, 1)]).is_err());
    s.clear_layer("a");
    s.upsert("b", vec![text(7, MAX_WORKSPACE_TEXT_BYTES + 1)])
        .unwrap_err();
    s.upsert("b", vec![text(7, TEXT_MAX)]).unwrap();
}

#[test]
fn image_paths_count_too() {
    let mut s = CanvasStore::default();
    let per = planora_plugin_api::draw::MAX_PATH_BYTES;
    let n = (MAX_WORKSPACE_TEXT_BYTES / per) as u64;
    for i in 1..=n {
        s.upsert("a", vec![bild(i, per)]).unwrap();
    }
    assert_eq!(
        s.upsert("a", vec![bild(n + 1, 1)]),
        Err(CanvasError::TooMuchText {
            max: MAX_WORKSPACE_TEXT_BYTES
        })
    );
    // Texte und Bildpfade teilen sich das Budget.
    assert!(s.upsert("a", vec![text(0, 1)]).is_err());
    s.remove("a", &[1]);
    s.upsert("a", vec![text(0, per)]).unwrap();
}

/// Über `apply` kommt genau die Meldung „zu viel Text“ an, nicht irgendein Fehler (E5-011).
#[test]
fn too_much_text_apply_reports_kind() {
    let c = CanvasShared::default();
    c.set_active_tab(1);
    let n = MAX_WORKSPACE_TEXT_BYTES / TEXT_MAX;
    let els: Vec<Element> = (1..=n as u64).map(|i| text(i, TEXT_MAX)).collect();
    c.apply(
        "p",
        CanvasCall::Upsert {
            workspace: "w".into(),
            layer: "l".into(),
            elements: els,
        },
    )
    .unwrap();
    let r = c.apply(
        "p",
        CanvasCall::Upsert {
            workspace: "w".into(),
            layer: "l".into(),
            elements: vec![text(n as u64 + 1, 1)],
        },
    );
    let want = Msg::from(CanvasError::TooMuchText {
        max: MAX_WORKSPACE_TEXT_BYTES,
    })
    .text();
    assert_eq!(r, Err(want));
}

#[test]
fn layer_limit_is_reported_through_apply_per_tab() {
    let c = CanvasShared::default();
    c.set_active_tab(1);
    for i in 0..MAX_LAYERS {
        c.apply("p", upsert("w", &format!("l{i}"), i as u64 + 1))
            .unwrap();
    }
    let e = c.apply("p", upsert("w", "zu-viel", 999)).unwrap_err();
    assert!(e.contains(&MAX_LAYERS.to_string()), "{e}");
    // Ein anderer Tab hat seinen eigenen Speicher und seine eigenen Grenzen.
    c.set_active_tab(2);
    c.apply("p", upsert("w", "zu-viel", 999)).unwrap();
    // Fangpunkte über `apply`.
    let snap = |n: usize| CanvasCall::SetSnapPoints {
        workspace: "w".into(),
        layer: "l".into(),
        points: vec![[0.0, 0.0]; n],
    };
    assert!(c.apply("p", snap(MAX_SNAP_POINTS + 1)).is_err());
    c.apply("p", snap(MAX_SNAP_POINTS)).unwrap();
}

#[test]
fn apply_maps_all_calls() {
    let c = CanvasShared::default();
    let w = intern("p", "all");
    c.set_active_tab(1);
    let ws = || "all".to_string();
    c.apply("p", upsert("all", "l", 1)).unwrap();
    c.apply(
        "p",
        CanvasCall::SetLayers {
            workspace: ws(),
            layers: vec![host_layer(HostColor::Role(HostRole::Warning))],
        },
    )
    .unwrap();
    let calls = [
        CanvasCall::SetSelection {
            workspace: ws(),
            ids: vec![1],
        },
        CanvasCall::SetDragLayer {
            workspace: ws(),
            ids: vec![1],
        },
        CanvasCall::SetGrid {
            workspace: ws(),
            spacing: 5.0,
        },
        CanvasCall::WantHover {
            workspace: ws(),
            on: true,
        },
        CanvasCall::BeginTool { workspace: ws() },
        CanvasCall::FitView { workspace: ws() },
        CanvasCall::SetSnapPoints {
            workspace: ws(),
            layer: "l".into(),
            points: vec![[1.0, 2.0]],
        },
        CanvasCall::SetCursorHint {
            text: Some("Hinweis".into()),
        },
    ];
    for call in calls {
        c.apply("p", call).unwrap();
    }
    c.with_store(1, w, |s| {
        let l = &s.layers()[0];
        assert_eq!(l.info.label, "key");
        assert_eq!(l.info.color, LayerColor::Role(ColorRole::Warning));
        assert_eq!(s.selection, BTreeSet::from([1]));
        assert_eq!(s.drag_layer, [1]);
        assert_eq!(s.grid_mm, 5.0);
        assert!(s.hover && s.tool && s.fit_pending);
        assert_eq!(s.snap_points().collect::<Vec<_>>(), [[1.0, 2.0]]);
    });
    assert_eq!(c.cursor_hint("p").as_deref(), Some("Hinweis"));
    c.apply("p", CanvasCall::EndTool { workspace: ws() })
        .unwrap();
    c.apply("p", CanvasCall::SetCursorHint { text: None })
        .unwrap();
    assert!(!c.with_store(1, w, |s| s.tool));
    assert_eq!(c.cursor_hint("p"), None);
}

#[test]
fn rgba_layer_color_byte_order() {
    let c = CanvasShared::default();
    let w = intern("p", "rgba");
    c.set_active_tab(1);
    c.apply(
        "p",
        CanvasCall::SetLayers {
            workspace: "rgba".into(),
            layers: vec![host_layer(HostColor::Rgba(0x0403_0201))],
        },
    )
    .unwrap();
    c.with_store(1, w, |s| {
        assert_eq!(s.layers()[0].info.color, LayerColor::Rgba([1, 2, 3, 4]));
    });
}

#[test]
fn registry_is_stable() {
    assert_eq!(intern("p", "a"), intern("p", "a"));
    assert_ne!(intern("p", "a"), intern("p", "b"));
    assert_eq!(key(intern("p", "b")).unwrap(), "canvas:p/b");
    assert_eq!(name(intern("q", "x")).unwrap(), ("q".into(), "x".into()));
}

/// Dieselben Fangpunkte noch einmal gesetzt ändern nichts: die Revision bleibt (E3-031).
#[test]
fn same_snap_points_keep_revision() {
    let mut s = CanvasStore::default();
    s.set_snap_points("a", vec![[1.0, 2.0], [3.0, 4.0]])
        .unwrap();
    let rev = s.revision;
    s.set_snap_points("a", vec![[1.0, 2.0], [3.0, 4.0]])
        .unwrap();
    assert_eq!(s.revision, rev);
    // Leer auf eine Ebene ohne Fangpunkte: ebenfalls nichts.
    s.set_snap_points("b", Vec::new()).unwrap();
    assert_eq!(s.revision, rev);
    // Eine echte Änderung zählt weiter.
    s.set_snap_points("a", vec![[1.0, 2.0]]).unwrap();
    assert_eq!(s.revision, rev + 1);
    s.set_snap_points("a", Vec::new()).unwrap();
    assert_eq!(s.revision, rev + 2);
    assert_eq!(s.snap_points().count(), 0);
}
