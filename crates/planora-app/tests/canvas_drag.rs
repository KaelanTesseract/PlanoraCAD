//! Ziehen und Fangen auf der Zeichenfläche (Plug-ins Etappe 3, Task 11): Fangpunkte vor dem
//! Gitter, der Versatz fängt den Anker, das Netz des Ziehens entsteht einmal bei Beginn.

use egui::{Pos2, Rect, pos2, vec2};
use planora_app::canvas::drag::{Drag, anchor_of};
use planora_app::canvas::snap::{SnapSettings, snap};
use planora_app::canvas::store::CanvasStore;
use planora_app::canvas::tool::CanvasViewState;
use planora_app::canvas::xform::CanvasXform;
use planora_plugin_api::draw::{Color, ColorRole, Element, Geometry, Style, Units};
use planora_plugin_host::runtime::SnapKind;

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
