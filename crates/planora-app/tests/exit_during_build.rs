//! TP 10 Rest Task 2: Beenden während des Kaltbaus der Analyse-Pipelines. Kein Test ruft
//! `hard_exit` (es beendet auch den Testlauf); geprüft wird nur, was `finish` mit dem Ergebnis
//! von `prepare_exit` tut. `prepare_exit` selbst und der Hintergrund-Faden sind in
//! `planora-render/tests/analysis_gpu.rs` geprüft.
//!
//! Die Tests schreiben ins gemeinsame Protokoll (prozessweit); cargo-nextest startet jeden Test
//! in einem eigenen Prozess. Gezählt wird trotzdem nur der Zuwachs.

use planora_app::exit::{HARD_EXIT_LOG, finish};
use planora_render::ExitMode;

fn hard_lines() -> usize {
    planora_app::diag::recent_lines(usize::MAX)
        .iter()
        .filter(|l| l.contains(HARD_EXIT_LOG))
        .count()
}

#[test]
fn hard_mode_logs_and_exits_with_zero() {
    let before = hard_lines();
    let mut code = None;
    finish(ExitMode::Hard, |c| code = Some(c));
    assert_eq!(code, Some(0), "hard exit with code 0");
    assert_eq!(hard_lines(), before + 1, "one English log line first");
}

#[test]
fn normal_mode_neither_logs_nor_exits() {
    let before = hard_lines();
    let mut called = false;
    finish(ExitMode::Normal, |_| called = true);
    assert!(!called, "normal exit returns to main");
    assert_eq!(hard_lines(), before);
}
