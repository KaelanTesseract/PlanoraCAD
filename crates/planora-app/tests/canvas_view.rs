//! Ansicht der Zeichenfläche (Plug-ins Etappe 3, Task 7): Umrechnung, Zoom, Gitter, Lineal.

use egui::{Event, Modifiers, PointerButton, Pos2, Rect, pos2, vec2};
use planora_app::canvas::paper::{
    coords_text, grid_step, paint_crosshair, paint_grid, ruler_ticks, ruler_ticks_vertical,
};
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

/// Das senkrechte Lineal nutzt dieselben Schritte wie das waagerechte, läuft aber nach oben.
#[test]
fn vertical_ruler_uses_the_same_steps() {
    let x = xf();
    let h = ruler_ticks(&x, rect(), DisplayUnit::Millimeter);
    let v = ruler_ticks_vertical(&x, rect(), DisplayUnit::Millimeter);
    let labels = |t: &[(f32, Option<String>)]| -> Vec<String> {
        t.iter().filter_map(|(_, s)| s.clone()).collect()
    };
    assert!(!v.is_empty());
    // Maßstab 2 px/mm, Mitte (10, 5): Beschriftungen stehen auf der y-Achse nach oben größer.
    let big: Vec<(f32, String)> = v
        .iter()
        .filter_map(|(p, s)| s.clone().map(|s| (*p, s)))
        .collect();
    assert!(big.windows(2).all(|w| w[0].0 > w[1].0), "{big:?}");
    // Der Strich bei y = 0 mm liegt 5 mm (10 px) unter der Mitte der Fläche.
    let null = v.iter().find(|(_, s)| s.as_deref() == Some("0 mm"));
    assert!(
        null.is_some_and(|(p, _)| (*p - 160.0).abs() < 1e-3),
        "{v:?}"
    );
    // Gleiche Schrittweite: der Abstand der Beschriftungen in Pixeln stimmt überein.
    let gap = |t: &[(f32, Option<String>)]| {
        let p: Vec<f32> = t
            .iter()
            .filter(|(_, s)| s.is_some())
            .map(|(p, _)| *p)
            .collect();
        (p[1] - p[0]).abs()
    };
    assert!((gap(&h) - gap(&v)).abs() < 1e-3);
    assert!(!labels(&v).is_empty());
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
    // Rad nach vorn zoomt heraus (wie Fusion).
    assert!(x.px_per_mm < 2.0, "{}", x.px_per_mm);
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

/// Malt mit `clip` kleiner als `rect` und liefert die gemalten Formen.
fn painted(clip: Rect, f: impl Fn(&egui::Painter)) -> Vec<egui::epaint::ClippedShape> {
    let ctx = egui::Context::default();
    let mut out = Vec::new();
    ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(rect()),
            ..Default::default()
        },
        |ui| {
            let layer = egui::LayerId::background();
            let p = egui::Painter::new(ui.ctx().clone(), layer, clip);
            f(&p);
            out = ui
                .ctx()
                .graphics_mut(|g| g.entry(layer).all_entries().cloned().collect());
        },
    )
    .drop_without_applying_deltas();
    out
}

#[test]
fn grid_dots_match_clip_when_clip_is_smaller_than_rect() {
    let x = xf();
    let r = rect();
    let clip = Rect::from_min_max(pos2(260.0, 20.0), pos2(380.0, 130.0));
    let shapes = painted(clip, |p| {
        paint_grid(p, r, &x, 1.0, egui::Color32::WHITE);
    });
    let mut dots = Vec::new();
    for s in &shapes {
        if let egui::Shape::Mesh(m) = &s.shape {
            for q in m.vertices.chunks(4) {
                dots.push(q.iter().fold(egui::Vec2::ZERO, |a, v| a + v.pos.to_vec2()) / 4.0);
            }
        }
    }
    let step = grid_step(x.px_per_mm, 1.0);
    let mut expected = 0;
    let v = x.visible(r);
    let (i0, i1) = (
        (v[0][0] / step).floor() as i64,
        (v[1][0] / step).ceil() as i64,
    );
    let (j0, j1) = (
        (v[0][1] / step).floor() as i64,
        (v[1][1] / step).ceil() as i64,
    );
    for i in i0..=i1 {
        for j in j0..=j1 {
            if clip.contains(x.to_screen(r, [i as f64 * step, j as f64 * step])) {
                expected += 1;
            }
        }
    }
    assert!(expected > 0);
    assert_eq!(dots.len(), expected, "fehlende oder überzählige Punkte");
    assert!(dots.iter().all(|d| clip.contains(d.to_pos2())));
}

#[test]
fn crosshair_spans_rect_through_point() {
    let r = rect();
    let at = pos2(120.0, 80.0);
    let shapes = painted(r, |p| paint_crosshair(p, r, at, egui::Color32::RED));
    let lines: Vec<[Pos2; 2]> = shapes
        .iter()
        .filter_map(|s| match &s.shape {
            egui::Shape::LineSegment { points, .. } => Some(*points),
            _ => None,
        })
        .collect();
    assert_eq!(lines.len(), 2);
    assert!(lines.contains(&[pos2(0.0, 80.0), pos2(400.0, 80.0)]));
    assert!(lines.contains(&[pos2(120.0, 0.0), pos2(120.0, 300.0)]));
}
