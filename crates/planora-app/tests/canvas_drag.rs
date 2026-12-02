//! Ziehen und Fangen auf der Zeichenfläche (Plug-ins Etappe 3, Task 11): Fangpunkte vor dem
//! Gitter, der Versatz fängt den Anker, das Netz des Ziehens entsteht einmal bei Beginn.

use egui::{Event, Modifiers, PointerButton, Pos2, Rect, pos2, vec2};
use planora_app::canvas::drag::{Drag, anchor_of};
use planora_app::canvas::registry::intern;
use planora_app::canvas::snap::{SnapSettings, snap};
use planora_app::canvas::store::CanvasStore;
use planora_app::canvas::tool::{self, CanvasUi, CanvasViewState};
use planora_app::canvas::xform::CanvasXform;
use planora_app::plugin_canvas::CanvasShared;
use planora_plugin_api::draw::{Color, ColorRole, Element, Geometry, Style, Units};
use planora_plugin_host::runtime::{CanvasEvent, SnapKind};

fn an() -> SnapSettings {
    SnapSettings::default()
}

fn mit_fangpunkt(p: [f64; 2]) -> CanvasStore {
    let mut s = CanvasStore::default();
    s.set_snap_points("a", vec![p]).unwrap();
    s
}

fn linie(id: u64, a: [f64; 2], b: [f64; 2]) -> Element {
    Element {
        id,
        style: Style {
            color: Color::Role(ColorRole::Foreground),
            width: 1.0,
            width_units: Units::Screen,
            dashed: false,
            fill: None,
        },
        geometry: Geometry::Line { a, b },
    }
}

#[test]
fn snap_prefers_points() {
    let s = mit_fangpunkt([10.0, 10.0]);
    assert_eq!(
        snap([10.3, 9.8], &s, 5.0, 1.0, an()),
        ([10.0, 10.0], SnapKind::Point)
    );
    assert_eq!(
        snap([7.4, 2.6], &s, 5.0, 1.0, an()),
        ([5.0, 5.0], SnapKind::Grid)
    );
    assert_eq!(
        snap(
            [7.4, 2.6],
            &s,
            5.0,
            1.0,
            SnapSettings {
                grid: false,
                points: true
            }
        ),
        ([7.4, 2.6], SnapKind::None)
    );
    // Ohne Fangpunkte fängt auch ein naher Punkt nur das Gitter.
    let ohne = SnapSettings {
        grid: true,
        points: false,
    };
    assert_eq!(
        snap([10.3, 9.8], &s, 5.0, 1.0, ohne),
        ([10.0, 10.0], SnapKind::Grid)
    );
}

#[test]
fn snap_ignores_hidden_layers() {
    let mut s = mit_fangpunkt([10.0, 10.0]);
    s.upsert("a", vec![linie(1, [0.0, 0.0], [1.0, 0.0])])
        .unwrap();
    let mut info = s.layers()[0].info.clone();
    info.visible = false;
    s.set_layers(vec![info]).unwrap();
    assert_eq!(
        snap([10.3, 9.8], &s, 5.0, 1.0, an()),
        ([10.0, 10.0], SnapKind::Grid)
    );
}

#[test]
fn drag_offset_snaps_anchor() {
    let s = mit_fangpunkt([10.0, 10.0]);
    let d = Drag::begin(vec![1], [0.0, 0.0], [0.0, 0.0]);
    assert_eq!(
        d.moved_to([4.6, 0.2], &s, 5.0, 1.0, an()).offset,
        [5.0, 0.0]
    );
    // Der Anker (nicht der Druckpunkt) fängt am Fangpunkt.
    let d = Drag::begin(vec![1], [1.0, 1.0], [2.0, 2.0]);
    let m = d.moved_to([9.2, 8.9], &s, 5.0, 1.0, an());
    assert_eq!(m.offset, [8.0, 8.0]);
    assert_eq!(m.snap, SnapKind::Point);
}

#[test]
fn anchor_is_nearest_corner_or_press() {
    let mut s = CanvasStore::default();
    s.upsert("a", vec![linie(1, [0.0, 0.0], [10.0, 0.0])])
        .unwrap();
    assert_eq!(anchor_of(&s, &[1], [9.6, 0.1], 1.0), [10.0, 0.0]);
    assert_eq!(anchor_of(&s, &[1], [5.0, 0.1], 1.0), [5.0, 0.1]);
}

fn rect() -> Rect {
    Rect::from_min_size(Pos2::ZERO, vec2(200.0, 200.0))
}

#[test]
fn drag_mesh_built_once_and_frame_moves() {
    let mut s = CanvasStore::default();
    s.upsert(
        "a",
        vec![
            linie(1, [0.0, 0.0], [10.0, 0.0]),
            linie(2, [0.0, 5.0], [10.0, 5.0]),
        ],
    )
    .unwrap();
    s.set_drag_layer(&[2]);
    let mut v = CanvasViewState {
        xform: CanvasXform {
            px_per_mm: 10.0,
            center_mm: [0.0, 0.0],
            fit_pending: false,
        },
        ..Default::default()
    };
    v.begin_drag(&s, vec![1], [5.0, 0.0]);
    let m = v.drag_mesh.as_ref().unwrap();
    assert_eq!(m.ids, vec![1, 2]);
    let mesh = m.moved.clone();
    let ctx = egui::Context::default();
    ctx.run_ui(egui::RawInput::default(), |ui| {
        let painter = ui.painter().clone();
        // Zeiger bei 8,2/0 (3,2 mm weiter): Gitter 1 mm fängt den Anker auf 8/0.
        v.drag_frame(&painter, &s, rect(), pos2(182.0, 100.0));
    })
    .drop_without_applying_deltas();
    assert_eq!(v.drag.as_ref().unwrap().offset, [3.0, 0.0]);
    // Das Netz bleibt dasselbe (kein Neubau je Bild).
    assert!(std::sync::Arc::ptr_eq(
        &mesh,
        &v.drag_mesh.as_ref().unwrap().moved
    ));
    assert!(v.cancel_drag());
    assert!(v.drag.is_none() && v.drag_mesh.is_none());
}

/// Ein Fangpunkt auf der Ecke des Gezogenen fängt das Ziehen nicht an seiner Ausgangslage fest:
/// 7 px Zug bei 5 px/mm (Toleranz 1,6 mm) ergeben den Gitterschritt 1 mm, nicht 0.
#[test]
fn drag_ignores_own_snap_points() {
    let mut s = CanvasStore::default();
    s.upsert(
        "a",
        vec![
            linie(1, [0.0, 0.0], [10.0, 0.0]),
            linie(2, [0.0, 5.0], [10.0, 5.0]),
        ],
    )
    .unwrap();
    s.set_snap_points("a", vec![[0.0, 0.0], [10.0, 0.0], [3.0, 5.0]])
        .unwrap();
    let mut v = CanvasViewState {
        xform: CanvasXform {
            px_per_mm: 5.0,
            center_mm: [0.0, 0.0],
            fit_pending: false,
        },
        ..Default::default()
    };
    v.begin_drag(&s, vec![1], [0.0, 0.0]);
    let d = v.drag.as_ref().unwrap();
    assert_eq!(d.anchor, [0.0, 0.0]);
    assert_eq!(d.exclude.len(), 2);
    v.drag_to(&s, [1.4, 0.0]);
    let d = v.drag.as_ref().unwrap();
    assert_eq!(d.offset, [1.0, 0.0]);
    assert_eq!(d.snap, SnapKind::Grid);
    // Fremde Fangpunkte fangen weiter: der Anker auf 3/5 (Fangpunkt der Linie 2).
    v.drag_to(&s, [2.6, 4.7]);
    let d = v.drag.as_ref().unwrap();
    assert_eq!(d.offset, [3.0, 5.0]);
    assert_eq!(d.snap, SnapKind::Point);
}

fn malen(v: &mut CanvasViewState, s: &CanvasStore, pointer: Pos2) {
    let ctx = egui::Context::default();
    ctx.run_ui(egui::RawInput::default(), |ui| {
        let painter = ui.painter().clone();
        v.drag_frame(&painter, s, rect(), pointer);
    })
    .drop_without_applying_deltas();
}

/// Zoomt die Ansicht während des Ziehens (`view-changed`), baut das Netz zum neuen Maßstab neu
/// (Strichbreiten in Bildschirmpunkten, Rundungen); ohne Zoom bleibt es dasselbe (E3-032).
#[test]
fn drag_mesh_follows_view_change() {
    let mut s = CanvasStore::default();
    s.upsert("a", vec![linie(1, [0.0, 0.0], [10.0, 0.0])])
        .unwrap();
    let mut v = CanvasViewState {
        xform: CanvasXform {
            px_per_mm: 10.0,
            center_mm: [0.0, 0.0],
            fit_pending: false,
        },
        ..Default::default()
    };
    v.begin_drag(&s, vec![1], [5.0, 0.0]);
    let vorher = v.drag_mesh.as_ref().unwrap().moved.clone();
    malen(&mut v, &s, pos2(130.0, 100.0));
    assert!(std::sync::Arc::ptr_eq(
        &vorher,
        &v.drag_mesh.as_ref().unwrap().moved
    ));
    // Zoom auf 20 px/mm: das nächste Bild baut neu, zum neuen Maßstab.
    v.xform.px_per_mm = 20.0;
    malen(&mut v, &s, pos2(160.0, 100.0));
    let m = v.drag_mesh.as_ref().unwrap();
    assert_eq!(m.built_px_per_mm, 20.0);
    assert!(!std::sync::Arc::ptr_eq(&vorher, &m.moved));
    // Das Ziehen selbst läuft weiter: Zeiger bei 3/0 (60 px bei 20 px/mm), 2 mm links vom Druck.
    assert_eq!(v.drag.as_ref().unwrap().offset, [-2.0, 0.0]);
}

fn knopf(at: Pos2, pressed: bool) -> Event {
    Event::PointerButton {
        pos: at,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::default(),
    }
}

/// Die gezogenen Elemente aus `drag-finished` in der `outbox` mit dem Versatz.
fn gezogen(ui: &CanvasUi) -> Vec<(Vec<u64>, f64, f64)> {
    ui.outbox
        .iter()
        .filter_map(|(_, e, _)| match e {
            CanvasEvent::DragFinished((ids, dx, dy)) => Some((ids.clone(), *dx, *dy)),
            _ => None,
        })
        .collect()
}

/// Liegen Druck und Loslassen mehr als die Schwelle auseinander, ist es ein Ziehen von A nach B,
/// auch wenn beides im selben Bild ankommt oder Bewegung und Loslassen zusammen (E3-038).
#[test]
fn press_drag_release_same_frame_drags() {
    let shared = CanvasShared::default();
    let w = intern("planora.test-ziehen", "ein-bild");
    shared.with_store(1, w, |s| {
        s.upsert("a", vec![linie(1, [0.0, 0.0], [10.0, 0.0])])
            .unwrap();
        s.set_selection(&[1]);
    });
    let mut ui = CanvasUi::default();
    ui.views.entry(w).or_default().xform = CanvasXform {
        px_per_mm: 10.0,
        center_mm: [0.0, 0.0],
        fit_pending: false,
    };
    // Rahmen 200 x 200: Weltpunkt (x, y) bei (100 + 10 x, 100 - 10 y).
    let (a, b) = (pos2(150.0, 100.0), pos2(170.0, 100.0));
    let events = [knopf(a, true), Event::PointerMoved(b), knopf(b, false)];
    tool::frame_input(&mut ui, &shared, 1, w, rect(), &events);
    assert_eq!(gezogen(&ui), vec![(vec![1], 2.0, 0.0)], "{:?}", ui.outbox);
    // Die Auswahl bleibt (kein Rahmen).
    assert_eq!(shared.with_store(1, w, |s| s.selection.clone()).len(), 1);

    // Druck in einem Bild, Bewegung und Loslassen im nächsten.
    let w = intern("planora.test-ziehen", "zwei-bilder");
    shared.with_store(1, w, |s| {
        s.upsert("a", vec![linie(1, [0.0, 0.0], [10.0, 0.0])])
            .unwrap();
        s.set_selection(&[1]);
    });
    let mut ui = CanvasUi::default();
    ui.views.entry(w).or_default().xform = CanvasXform {
        px_per_mm: 10.0,
        center_mm: [0.0, 0.0],
        fit_pending: false,
    };
    tool::frame_input(&mut ui, &shared, 1, w, rect(), &[knopf(a, true)]);
    let b = pos2(180.0, 100.0);
    tool::frame_input(
        &mut ui,
        &shared,
        1,
        w,
        rect(),
        &[Event::PointerMoved(b), knopf(b, false)],
    );
    assert_eq!(gezogen(&ui), vec![(vec![1], 3.0, 0.0)], "{:?}", ui.outbox);
}

/// Ausgeschlossen sind nur die Fangpunkte des Gezogenen (seiner Ebene, auf seinen Ecken); ein
/// Fangpunkt einer anderen Ebene genau auf der gezogenen Ecke fängt weiter (E3-039).
#[test]
fn foreign_snap_on_dragged_corner_kept() {
    let mut s = CanvasStore::default();
    s.upsert("a", vec![linie(1, [0.0, 0.0], [10.0, 0.0])])
        .unwrap();
    // Eigene Fangpunkte der Linie in Ebene "a", ein fremder in "b" auf ihrer Ecke 10/0 (etwa
    // der Endpunkt eines anderen Plug-in-Elements).
    s.set_snap_points("a", vec![[0.0, 0.0], [10.0, 0.0]])
        .unwrap();
    s.set_snap_points("b", vec![[10.0, 0.0]]).unwrap();
    let mut v = CanvasViewState {
        xform: CanvasXform {
            px_per_mm: 5.0,
            center_mm: [0.0, 0.0],
            fit_pending: false,
        },
        ..Default::default()
    };
    v.begin_drag(&s, vec![1], [0.0, 0.0]);
    assert_eq!(v.drag.as_ref().unwrap().exclude.len(), 2);
    // Anker 0/0 nach 9,3/0,2: fängt am fremden Punkt 10/0 (Toleranz 1,6 mm), nicht am Gitter.
    v.drag_to(&s, [9.3, 0.2]);
    let d = v.drag.as_ref().unwrap();
    assert_eq!(d.offset, [10.0, 0.0]);
    assert_eq!(d.snap, SnapKind::Point);
}
