//! TP 10 Rest Task 3: Referenzbilder des Analyse-Shaders. Jede der 7 Modusstufen (0 Zebra,
//! 1–4 Krümmung, 5 Entformschräge, 6 Zugänglichkeit) wird in der festen Szene aus
//! `analysis_common::render` gezeichnet und mit `analysis_common/reference/mode_<n>.rgba`
//! verglichen (rohes RGBA8, 128×128, Zeilen von oben); je Kanal höchstens 1/255 Abweichung.
//! Die Dateien entstanden mit dem Über-Shader vor der Aufteilung je Art (Task 4).
//!
//! Fehlt eine Datei, schreibt der Test sie bei `PLANORA_WRITE_REFERENCE=1`, sonst schlägt er
//! fehl. Die Bilder gelten nur für die Grafikkarte, mit der sie entstanden (`adapter.txt`
//! daneben); auf anderen Geräten (z. B. llvmpipe unter Linux) runden Rasterung und
//! Gleitkomma anders, dort wird der Vergleich übersprungen. Läuft nur mit Grafikkarte und exaktem Weg; ohne Adapter scheitert er, außer
//! `PLANORA_NO_GPU=1`.

mod analysis_common;

use analysis_common::kinds::{KIND_COUNT, override_source, trimmed_source};
use analysis_common::render::{
    REFERENCE_SIZE, adapter_label, exact_supported, render_analysis_mode,
};
use planora_render::analysis::analysis_shader_source;
use std::path::PathBuf;

/// Größte erlaubte Abweichung je Kanal (in Stufen von 1/255).
const TOLERANCE: u8 = 1;

fn reference_path(mode: u32) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/analysis_common/reference")
        .join(format!("mode_{mode}.rgba"))
}

/// Ob der Test laufen kann: GPU da und exakter Weg möglich (die Referenzen gelten nur dafür).
fn usable() -> bool {
    match exact_supported() {
        None => return false,
        Some(true) => {}
        Some(false) => {
            eprintln!("skipped: device has no exact analysis path");
            return false;
        }
    }
    let Some(label) = adapter_label() else {
        return false;
    };
    let path = reference_path(0).with_file_name("adapter.txt");
    match std::fs::read_to_string(&path) {
        Ok(made_on) if made_on.trim() == label => true,
        Ok(made_on) => {
            eprintln!(
                "skipped: references were made on {}, this device is {label}",
                made_on.trim()
            );
            false
        }
        Err(_) if std::env::var("PLANORA_WRITE_REFERENCE").as_deref() == Ok("1") => {
            std::fs::create_dir_all(path.parent().unwrap()).expect("reference folder");
            std::fs::write(&path, format!("{label}\n")).expect("write adapter.txt");
            true
        }
        Err(e) => panic!(
            "{} missing ({e}); set PLANORA_WRITE_REFERENCE=1",
            path.display()
        ),
    }
}

/// Vergleicht das Bild `got` mit der Referenz der Stufe `mode`; Text des Fehlers oder `None`.
/// Nur mit `may_write` (Bild des Über-Shaders) darf eine fehlende Referenz entstehen.
fn compare(mode: u32, got: &[u8], what: &str, may_write: bool) -> Option<String> {
    let path = reference_path(mode);
    let expected = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(_) if may_write && std::env::var("PLANORA_WRITE_REFERENCE").as_deref() == Ok("1") => {
            std::fs::create_dir_all(path.parent().unwrap()).expect("reference folder");
            std::fs::write(&path, got).expect("write reference");
            eprintln!("wrote {}", path.display());
            return None;
        }
        Err(e) => {
            return Some(format!(
                "mode {mode}: reference {} missing ({e}); set PLANORA_WRITE_REFERENCE=1",
                path.display()
            ));
        }
    };
    let size = (REFERENCE_SIZE * REFERENCE_SIZE * 4) as usize;
    assert_eq!(expected.len(), size, "reference {} size", path.display());
    assert_eq!(got.len(), size, "{what}: image size");
    let mut worst = (0u8, 0usize);
    let mut bad = 0usize;
    for (i, (&a, &b)) in got.iter().zip(&expected).enumerate() {
        let d = a.abs_diff(b);
        if d > TOLERANCE {
            bad += 1;
        }
        if d > worst.0 {
            worst = (d, i);
        }
    }
    (bad > 0).then(|| {
        let (d, i) = worst;
        let px = i / 4;
        format!(
            "{what} mode {mode}: {bad} channels off by more than {TOLERANCE}/255, worst {d}/255 \
             at pixel ({}, {}) channel {}",
            px % REFERENCE_SIZE as usize,
            px / REFERENCE_SIZE as usize,
            i % 4
        )
    })
}

/// Anteil der Pixel, die nicht Hintergrund (schwarz) sind: die Szene muss das Bild füllen.
fn covered(pixels: &[u8]) -> f64 {
    let n = pixels.len() / 4;
    let hit = pixels.chunks(4).filter(|p| p[..3] != [0, 0, 0]).count();
    hit as f64 / n as f64
}

#[test]
fn reference_images_match_current_shader() {
    if !usable() {
        return;
    }
    let source = analysis_shader_source(true);
    let mut failures = Vec::new();
    for mode in 0..KIND_COUNT {
        let got = render_analysis_mode(mode, &source);
        let share = covered(&got);
        assert!(
            share > 0.2,
            "mode {mode}: scene covers only {share:.2} of the image"
        );
        failures.extend(compare(mode, &got, "current shader", true));
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// Die Stufen sehen verschieden aus (sonst prüften die Referenzen wenig).
#[test]
fn reference_modes_differ() {
    let images: Vec<Vec<u8>> = (0..KIND_COUNT)
        .filter_map(|m| std::fs::read(reference_path(m)).ok())
        .collect();
    if images.len() < KIND_COUNT as usize {
        // Fehlende Dateien meldet `reference_images_match_current_shader`.
        return;
    }
    for a in 0..images.len() {
        for b in a + 1..images.len() {
            assert_ne!(
                images[a], images[b],
                "modes {a} and {b} render the same image"
            );
        }
    }
}

/// Die Varianten je Art für Task 4 (b: `override KIND`, c: gekürzte Quelle) zeichnen wie der
/// Über-Shader. Baut 14 Pipelines, darum nur auf Abruf:
/// `cargo nextest run --release -p planora-render --run-ignored only
/// -E 'test(/^analysis_reference::kind_variants_match_reference/)'`
#[test]
#[ignore = "baut 14 Pipelines, nur auf Abruf"]
fn kind_variants_match_reference() {
    if !usable() {
        return;
    }
    let mut failures = Vec::new();
    for mode in 0..KIND_COUNT {
        let b = render_analysis_mode(mode, &override_source(mode));
        failures.extend(compare(mode, &b, "override KIND", false));
        let c = render_analysis_mode(mode, &trimmed_source(mode));
        failures.extend(compare(mode, &c, "trimmed source", false));
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
