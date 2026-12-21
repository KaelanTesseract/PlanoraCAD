//! Zeitmessung: vier Ansichtsfenster (TP 8 E2, Task 22). Ein Bild `viewport::show_in` mit vier
//! Fenstern darf höchstens 4,5-mal so lange dauern wie mit einem Fenster. Gemessen wird die
//! CPU-Seite (Eingabe, Kameras, Linien und Callbacks je Fenster bauen); gezeichnet wird nicht,
//! die GPU-Zeit bleibt dem Handtest.
//!
//! Nur von Hand im Release-Build:
//! `cargo nextest run -p planora-app --cargo-profile release --run-ignored only -E 'test(/^view_panes_timing::/)' --no-capture`.
//!
//! Szene wie `window_select_occluded_perf` (342 Quader unter einer Platte, 1920×1080); je Fall
//! 5 Läufe zu 100 Bildern, berichtet wird der Median der Läufe je Bild.

use egui::epaint::{ClippedShape, Shape};
use planora_app::state::AppState;
use planora_app::{fonts, viewport};
use std::hint::black_box;
use std::time::{Duration, Instant};

mod window_common;
use window_common::*;

const SCREEN: egui::Rect =
    egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1920.0, 1080.0));
const FRAMES: usize = 100;
const RUNS: usize = 5;

/// Callbacks der 3D-Szene in einem Bild (eines je Fenster).
fn scene_callbacks(shapes: &[ClippedShape]) -> usize {
    fn walk(s: &Shape) -> usize {
        match s {
            Shape::Vec(v) => v.iter().map(walk).sum(),
            Shape::Callback(_) => 1,
            _ => 0,
        }
    }
    shapes.iter().map(|c| walk(&c.shape)).sum()
}

/// Ein Bild der Ansicht ohne Eingabe; liefert die Zahl der Szenen-Callbacks.
fn frame(ctx: &egui::Context, time: &mut f64, s: &mut AppState) -> usize {
    *time += 1.0 / 60.0;
    let raw = egui::RawInput {
        screen_rect: Some(SCREEN),
        time: Some(*time),
        ..Default::default()
    };
    let out = ctx.run_ui(raw, |ui| viewport::show_in(ui, s, Some(SCREEN)));
    let n = scene_callbacks(&out.shapes);
    black_box(&out.shapes);
    out.drop_without_applying_deltas();
    n
}

/// Median je Bild über [`RUNS`] Läufe zu [`FRAMES`] Bildern (nach drei Bildern Anlauf); prüft,
/// dass jedes Bild `callbacks` Szenen-Callbacks baut.
fn measure(what: &str, s: &mut AppState, callbacks: usize) -> Duration {
    let ctx = egui::Context::default();
    ctx.set_fonts(fonts::definitions());
    let mut time = 0.0;
    for _ in 0..3 {
        assert_eq!(frame(&ctx, &mut time, s), callbacks, "{what}");
    }
    let mut runs: Vec<Duration> = (0..RUNS)
        .map(|_| {
            let t = Instant::now();
            for _ in 0..FRAMES {
                assert_eq!(frame(&ctx, &mut time, s), callbacks, "{what}");
            }
            t.elapsed() / FRAMES as u32
        })
        .collect();
    let ms: Vec<f64> = runs.iter().map(|d| d.as_secs_f64() * 1e3).collect();
    runs.sort();
    let median = runs[RUNS / 2];
    println!(
        "{what}: Median {:.4} ms je Bild (Läufe {ms:.4?})",
        median.as_secs_f64() * 1e3
    );
    median
}

#[test]
#[ignore = "Messtest, nur im Release sinnvoll"]
fn four_panes_frame_within_4_5x() {
    let mut s = occluded_scene();
    s.fit_pending = false;
    let t1 = measure("1 Fenster", &mut s, 1);
    s.split_view_four();
    assert_eq!(s.panes().panes().len(), 4);
    let t4 = measure("4 Fenster", &mut s, 4);
    println!(
        "4 Fenster / 1 Fenster: {:.2}",
        t4.as_secs_f64() / t1.as_secs_f64()
    );
    assert!(
        t4.as_secs_f64() <= 4.5 * t1.as_secs_f64(),
        "t1 {t1:?}, t4 {t4:?}"
    );
}
