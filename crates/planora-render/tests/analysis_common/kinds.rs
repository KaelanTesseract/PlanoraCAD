//! Analysearten für Messung und Vergleich. Arten wie `p.mode.x`: 0 Zebra, 1–4 Krümmung (Gauß,
//! Minimum, Maximum, Minimalradius), 5 Entformschräge, 6 Zugänglichkeit. Das Programm baut je
//! Gruppe eine Pipeline (`analysis::analysis_group_source`, TP 10 Rest Task 4); die Varianten
//! der Messung aus Task 3 (ein Über-Shader, `override KIND`, gekürzte Quelle je Art) stehen in
//! der Git-Geschichte (Commit 4a94af1a).

use planora_render::analysis::ANALYSIS_KINDS;

/// Zahl der Analysearten (Modusstufen 0..=6).
pub const KIND_COUNT: u32 = ANALYSIS_KINDS as u32;

/// Namen der Arten für Ausgaben der Messung.
pub const KIND_NAMES: [&str; KIND_COUNT as usize] = [
    "zebra",
    "gauss",
    "principal-min",
    "principal-max",
    "min-radius",
    "draft",
    "access",
];

/// Ersetzt `from` in `text` durch `to`; `from` muss genau einmal vorkommen (sonst hat sich der
/// Shader geändert und die Messung muss nachgezogen werden).
fn replace_once(text: &str, from: &str, to: &str) -> String {
    let count = text.matches(from).count();
    assert_eq!(
        count, 1,
        "expected exactly one {from:?} in the analysis shader, found {count}"
    );
    text.replacen(from, to, 1)
}

/// Hängt eine Kennung an das Ende von `fs_analysis`, die den erzeugten Code ändert, nicht aber
/// das Bild (`p.flags.w` ist immer 0): jeder Messlauf bekommt so andere SPIR-V, und kein
/// Treiber-Cache auf der Platte kann sie schon kennen.
pub fn with_nonce(source: &str, nonce: u32) -> String {
    replace_once(
        source,
        "    return vec4<f32>(mix(rgb, input.tint.rgb, input.tint.a), 1.0);",
        &format!(
            "    return vec4<f32>(mix(rgb, input.tint.rgb, input.tint.a), 1.0 + p.flags.w * {nonce}.0);"
        ),
    )
}
