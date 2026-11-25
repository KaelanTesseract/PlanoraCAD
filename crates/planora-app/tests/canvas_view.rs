//! Ansicht der Zeichenfläche (Plug-ins Etappe 3, Task 7): Umrechnung, Zoom, Gitter, Lineal.

use egui::{Event, Modifiers, PointerButton, Pos2, Rect, pos2, vec2};
use planora_app::canvas::paper::{coords_text, grid_step, ruler_ticks};
use planora_app::canvas::xform::{CanvasXform, input};
use planora_app::keymap::{Keymap, mouse};
use planora_i18n::DisplayUnit;

fn rect() -> Rect {
    Rect::from_min_size(Pos2::ZERO, vec2(400.0, 300.0))
}

fn xf() -> CanvasXform {
    CanvasXform {
        px_per_mm: 2.0,
        center_mm: [10.0, 5.0],
        fit_pending: false,
    }
}

#[test]
fn world_screen_roundtrip_y_up() {
    let x = xf();
    let r = rect();
    assert_eq!(x.to_screen(r, [10.0, 5.0]), pos2(200.0, 150.0));
    assert!(x.to_screen(r, [10.0, 6.0]).y < 150.0);
    let w = x.to_world(r, pos2(37.0, 91.0));
    assert!((x.to_screen(r, w) - pos2(37.0, 91.0)).length() < 1e-3);
}

#[test]
fn zoom_keeps_point_under_cursor() {
    let mut x = xf();
    let r = rect();
    let at = pos2(300.0, 40.0);
    let vorher = x.to_world(r, at);
    x.zoom_about(r, at, 1.7);
    let nachher = x.to_world(r, at);
    assert!((vorher[0] - nachher[0]).abs() < 1e-6 && (vorher[1] - nachher[1]).abs() < 1e-6);
}

#[test]
fn zoom_is_clamped() {
    let mut x = xf();
    x.zoom_about(rect(), pos2(10.0, 10.0), 1e12);
    assert_eq!(x.px_per_mm, 1e4);
    x.zoom_about(rect(), pos2(10.0, 10.0), 1e-30);
    assert_eq!(x.px_per_mm, 1e-3);
}

#[test]
fn fit_shows_bounds() {
    let mut x = CanvasXform::default();
    assert!(x.fit_pending);
    let r = rect();
    x.fit(r, [[-50.0, -10.0], [50.0, 10.0]]);
    assert!(!x.fit_pending);
    let v = x.visible(r);
    assert!(v[0][0] <= -50.0 && v[1][0] >= 50.0 && v[0][1] <= -10.0 && v[1][1] >= 10.0);
}

#[test]
fn tst_matches_to_screen() {
    let x = xf();
    let r = rect();
    let (o, b) = ([3.0, 4.0], 8.0_f32);
    let p = [7.0, 1.0];
    let local = pos2(((p[0] - o[0]) as f32) * b, -((p[1] - o[1]) as f32) * b);
    let s = x.to_tst(r, o, b) * local;
    assert!((s - x.to_screen(r, p)).length() < 1e-3);
}

#[test]
fn grid_step_grows_with_zoom_out() {
    assert_eq!(grid_step(10.0, 1.0), 1.0);
    assert_eq!(grid_step(1.0, 1.0), 10.0);
    assert_eq!(grid_step(3.0, 1.0), 5.0);
}

#[test]
fn ruler_follows_unit() {
    let x = xf();
    let t = ruler_ticks(&x, rect(), DisplayUnit::Zoll);
    assert!(
        t.iter()
            .filter_map(|(_, s)| s.as_ref())
            .any(|s| s.contains("in"))
    );
    let t = ruler_ticks(&x, rect(), DisplayUnit::Millimeter);
    assert!(
        t.iter()
            .filter_map(|(_, s)| s.as_ref())
            .any(|s| s.contains("mm"))
    );
    assert!(t.iter().any(|(_, s)| s.is_none()));
}

#[test]
fn coords_follow_unit() {
    planora_i18n::with_lang(&planora_i18n::english(), || {
        assert!(coords_text([25.4, 0.0], DisplayUnit::Zoll).contains("1.000"));
        assert!(coords_text([25.4, 0.0], DisplayUnit::Millimeter).contains("25.40"));
    });
}

fn frame(
    ctx: &egui::Context,
    km: &Keymap,
    x: &mut CanvasXform,
    events: Vec<Event>,
    mods: Modifiers,
) -> bool {
    let r = rect();
    let mut changed = false;
    let mut all = vec![Event::ModifiersChanged(mods)];
    all.extend(events);
    let raw = egui::RawInput {
        screen_rect: Some(r),
        events: all,
        ..Default::default()
    };
    ctx.run_ui(raw, |ui| {
        mouse::set_current(ui.ctx(), km);
        let resp = ui.allocate_rect(r, egui::Sense::click_and_drag());
        changed |= input(ui, &resp, r, km, x);
    })
    .drop_without_applying_deltas();
    changed
}

#[test]
fn wheel_zooms_by_keymap() {
    let ctx = egui::Context::default();
    let km = Keymap::defaults();
    let mut x = xf();
    let at = pos2(150.0, 100.0);
    frame(
        &ctx,
        &km,
        &mut x,
        vec![Event::PointerMoved(at)],
        Modifiers::NONE,
    );
    let wheel = Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: vec2(0.0, 40.0),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Unknown,
        modifiers: Modifiers::NONE,
    };
    let mut changed = frame(
        &ctx,
        &km,
        &mut x,
        vec![Event::PointerMoved(at), wheel],
        Modifiers::NONE,
    );
    for _ in 0..30 {
        changed |= frame(&ctx, &km, &mut x, vec![], Modifiers::NONE);
    }
    assert!(changed);
    assert!(x.px_per_mm > 2.0, "{}", x.px_per_mm);
}

fn drag(button: PointerButton, mods: Modifiers) -> CanvasXform {
    let ctx = egui::Context::default();
    let km = Keymap::defaults();
    let mut x = xf();
    let (from, to) = (pos2(100.0, 100.0), pos2(160.0, 130.0));
    let ev = |p: Pos2, pressed: bool| Event::PointerButton {
        pos: p,
        button,
        pressed,
        modifiers: mods,
    };
    frame(&ctx, &km, &mut x, vec![], mods);
    frame(&ctx, &km, &mut x, vec![Event::PointerMoved(from)], mods);
    frame(
        &ctx,
        &km,
        &mut x,
        vec![Event::PointerMoved(from), ev(from, true)],
        mods,
    );
    for i in 1..=6 {
        let p = from + (to - from) * (i as f32 / 6.0);
        frame(&ctx, &km, &mut x, vec![Event::PointerMoved(p)], mods);
    }
    frame(&ctx, &km, &mut x, vec![ev(to, false)], mods);
    x
}

#[test]
fn middle_drag_pans_plain_left_does_not() {
    let m = drag(PointerButton::Middle, Modifiers::NONE);
    assert!(
        m.center_mm[0] < 10.0 && m.center_mm[1] > 5.0,
        "{:?}",
        m.center_mm
    );
    let l = drag(PointerButton::Primary, Modifiers::NONE);
    assert_eq!(l.center_mm, [10.0, 5.0]);
}
