//! Plug-ins Etappe 3, Task 9: Die Eingaben eines Bildes der Zeichenfläche. Bewegungen werden zur
//! letzten zusammengefasst und gehen nach Drücken und Loslassen hinaus, nur mit Werkzeug oder
//! `want-hover`; Zeiger außerhalb der Fläche zählen nur nach einem Druck in ihr; `view-changed`
//! kommt nur bei Änderung.

use egui::{Event, Key, Modifiers, PointerButton, Pos2, Rect, pos2, vec2};
use planora_app::canvas::input::{collect, collect_from, outgoing, view_changed};
use planora_app::canvas::xform::CanvasXform;
use planora_plugin_host::runtime::{CanvasEvent, MouseButton, SnapKind};

/// 200 × 200 Punkte, 10 Punkte je mm, Mitte im Ursprung: x mm liegt bei 100 + 10·x.
fn r() -> Rect {
    Rect::from_min_size(Pos2::ZERO, vec2(200.0, 200.0))
}

fn x() -> CanvasXform {
    CanvasXform {
        px_per_mm: 10.0,
        center_mm: [0.0, 0.0],
        fit_pending: false,
    }
}

fn kein_fang(p: [f64; 2]) -> ([f64; 2], SnapKind) {
    (p, SnapKind::None)
}

/// Bildschirmpunkt zu x mm (y = 0).
fn bei(mm: f32) -> Pos2 {
    pos2(100.0 + 10.0 * mm, 100.0)
}

fn bewegung(mm: f32) -> Event {
    Event::PointerMoved(bei(mm))
}

fn knopf(mm: f32, button: PointerButton, pressed: bool) -> Event {
    Event::PointerButton {
        pos: bei(mm),
        button,
        pressed,
        modifiers: Modifiers::default(),
    }
}

fn druck(mm: f32) -> Event {
    knopf(mm, PointerButton::Primary, true)
}

fn los(mm: f32) -> Event {
    knopf(mm, PointerButton::Primary, false)
}

fn esc() -> Event {
    Event::Key {
        key: Key::Escape,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::default(),
    }
}

#[test]
fn moves_coalesce_after_discrete() {
    let (r, x) = (r(), x());
    let fe = collect(
        &[
            bewegung(1.0),
            bewegung(2.0),
            druck(3.0),
            bewegung(4.0),
            los(5.0),
            bewegung(6.0),
        ],
        r,
        &x,
        &kein_fang,
    );
    let out = outgoing(fe, true);
    assert!(
        matches!(&out[..], [CanvasEvent::PointerDown(a), CanvasEvent::PointerUp(b), CanvasEvent::PointerMove(m)]
            if a.raw.0 == 3.0 && b.raw.0 == 5.0 && m.raw.0 == 6.0),
        "{out:?}"
    );
}

#[test]
fn no_moves_without_tool_or_hover() {
    let (r, x) = (r(), x());
    assert!(outgoing(collect(&[bewegung(1.0)], r, &x, &kein_fang), false).is_empty());
}

#[test]
fn discrete_keep_order_and_drop_older_move() {
    let (r, x) = (r(), x());
    let fe = collect(
        &[
            bewegung(1.0),
            esc(),
            knopf(2.0, PointerButton::Secondary, true),
            knopf(2.0, PointerButton::Secondary, false),
            druck(3.0),
            bewegung(4.0),
            los(5.0),
        ],
        r,
        &x,
        &kein_fang,
    );
    let out = outgoing(fe, true);
    // Die Bewegung vor dem Loslassen ist überholt: dessen Zeiger ist neuer.
    assert!(
        matches!(&out[..], [CanvasEvent::Escape, CanvasEvent::Context(c), CanvasEvent::PointerDown(_), CanvasEvent::PointerUp(u)]
            if c.button == MouseButton::Right && c.raw.0 == 2.0 && u.raw.0 == 5.0),
        "{out:?}"
    );
}

#[test]
fn outside_only_after_press_inside() {
    let (r, x) = (r(), x());
    // Außerhalb ohne Druck: nichts.
    let draussen = pos2(300.0, 100.0);
    let fe = collect(&[Event::PointerMoved(draussen)], r, &x, &kein_fang);
    assert!(fe.last_move.is_none() && fe.discrete.is_empty());
    // Ein Druck außerhalb zählt nicht, sein Loslassen auch nicht.
    let ev = [
        Event::PointerButton {
            pos: draussen,
            button: PointerButton::Primary,
            pressed: true,
            modifiers: Modifiers::default(),
        },
        los(1.0),
    ];
    assert!(collect(&ev, r, &x, &kein_fang).discrete.is_empty());
    // Druck drinnen: Bewegung und Loslassen draußen zählen, auch im nächsten Bild.
    let mut pressed = false;
    let fe = collect_from(&[druck(1.0)], r, &x, &kein_fang, &mut pressed);
    assert_eq!(fe.discrete.len(), 1);
    assert!(pressed);
    let ev = [
        Event::PointerMoved(draussen),
        Event::PointerButton {
            pos: draussen,
            button: PointerButton::Primary,
            pressed: false,
            modifiers: Modifiers::default(),
        },
        Event::PointerMoved(draussen),
    ];
    let fe = collect_from(&ev, r, &x, &kein_fang, &mut pressed);
    assert!(matches!(&fe.discrete[..], [CanvasEvent::PointerUp(u)] if u.raw.0 == 20.0));
    // Nach dem Loslassen zählt die Bewegung draußen nicht mehr.
    assert!(fe.last_move.is_none());
    assert!(!pressed);
}

#[test]
fn move_carries_button_and_snap() {
    let (r, x) = (r(), x());
    let fang = |p: [f64; 2]| ([p[0].round(), p[1].round()], SnapKind::Grid);
    let mut pressed = false;
    let fe = collect_from(
        &[druck(1.0), Event::PointerMoved(pos2(112.0, 100.0))],
        r,
        &x,
        &fang,
        &mut pressed,
    );
    let m = fe.last_move.unwrap();
    assert_eq!(m.button, MouseButton::Left);
    assert_eq!(m.snap, SnapKind::Grid);
    assert_eq!(m.pos, (1.0, 0.0));
    assert!((m.raw.0 - 1.2).abs() < 1e-6);
}

#[test]
fn view_changed_only_on_change() {
    let r = r();
    let mut x = x();
    let mut last = None;
    let Some(CanvasEvent::ViewChanged(v)) = view_changed(&mut last, r, &x) else {
        panic!("erstes Bild meldet die Ansicht");
    };
    assert_eq!(
        (v.min, v.max, v.px_per_mm),
        ((-10.0, -10.0), (10.0, 10.0), 10.0)
    );
    assert!(view_changed(&mut last, r, &x).is_none());
    x.px_per_mm = 20.0;
    assert!(view_changed(&mut last, r, &x).is_some());
    assert!(view_changed(&mut last, r, &x).is_none());
    // Eine größere Fläche zeigt mehr.
    let gross = Rect::from_min_size(Pos2::ZERO, vec2(400.0, 200.0));
    assert!(view_changed(&mut last, gross, &x).is_some());
}
