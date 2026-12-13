//! TP 10 Rest Task 3: Quellen des Analyse-Shaders je Analyseart, nur für Messung und Vergleich
//! (das Programm baut weiter den einen Über-Shader aus `analysis_shader_source`).
//!
//! - [`override_source`] (Variante b): eine Quelle für alle Arten; `fs_analysis` und
//!   `curvature_rgb` verzweigen nach `override KIND: u32` statt nach `p.mode.x`.
//! - [`trimmed_source`] (Variante c): je Art eine eigene, gekürzte Quelle; `fs_analysis` enthält
//!   nur den Zweig der Art, nicht gebrauchte Module (Streifen, Krümmung, Entformschräge,
//!   Zugänglichkeit) fehlen.
//!
//! Arten wie `p.mode.x`: 0 Zebra, 1–4 Krümmung (Gauß, Minimum, Maximum, Minimalradius),
//! 5 Entformschräge, 6 Zugänglichkeit.

use planora_render::analysis::{
    ACCESS_WGSL, ANALYSIS_PARAMS_WGSL, ANALYSIS_WGSL, CURVATURE_WGSL, DRAFT_WGSL, STRIPES_WGSL,
    SURFACE_EVAL_WGSL, analysis_shader_source,
};
use planora_render::gpu::COMMON_WGSL;

/// Zahl der Analysearten (Modusstufen 0..=6).
pub const KIND_COUNT: u32 = 7;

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
/// Shader geändert und die Varianten müssen nachgezogen werden).
fn replace_once(text: &str, from: &str, to: &str) -> String {
    let count = text.matches(from).count();
    assert_eq!(
        count, 1,
        "expected exactly one {from:?} in the analysis shader, found {count}"
    );
    text.replacen(from, to, 1)
}

/// Variante b: der exakte Über-Shader, dessen Verzweigung nach der Art `KIND` liest
/// (`override KIND: u32 = default_kind`). Für die Messung setzt die Pipeline `KIND` über
/// `PipelineCompilationOptions::constants`, für Bilder reicht der Vorgabewert.
pub fn override_source(default_kind: u32) -> String {
    let mut s = analysis_shader_source(true);
    s = replace_once(&s, "    if p.mode.x < 0.5 {", "    if KIND == 0u {");
    s = replace_once(&s, "        if p.mode.x < 4.5 {", "        if KIND <= 4u {");
    s = replace_once(&s, "} else if p.mode.x < 5.5 {", "} else if KIND == 5u {");
    s = replace_once(&s, "} else if p.mode.x < 6.5 {", "} else if KIND == 6u {");
    s = replace_once(&s, "    let kind = p.mode.x;", "    let kind = f32(KIND);");
    format!("override KIND: u32 = {default_kind}u;\n{s}")
}

/// Teil von `analysis.wgsl` vor `fs_analysis`: Parameter, `AnalysisOut`, `vs_analysis`.
fn vertex_part() -> &'static str {
    let at = ANALYSIS_WGSL
        .find("@fragment")
        .expect("fs_analysis in analysis.wgsl");
    &ANALYSIS_WGSL[..at]
}

/// Variante c: gekürzte Quelle nur für die Art `kind`. `fs_analysis` rechnet dieselben Werte
/// wie im Über-Shader (Ableitungen vor `discard`), nur ohne die Zweige anderer Arten.
pub fn trimmed_source(kind: u32) -> String {
    assert!(kind < KIND_COUNT, "unknown analysis kind {kind}");
    let head = format!("{COMMON_WGSL}\n{ANALYSIS_PARAMS_WGSL}\n{SURFACE_EVAL_WGSL}");
    // Aus `curvature.wgsl`, wenn das Modul fehlt (Entformschräge, Zugänglichkeit).
    const LIGHT: &str = "const ANALYSIS_LIGHT: f32 = 0.5;";
    let (modules, derivatives, body) = match kind {
        0 => (
            STRIPES_WGSL.to_owned(),
            "    let r = stripe_reflect(input.world, n, p);
    let s = stripe_coordinate(r, p);
    let r_dx = dpdx(r);
    let r_dy = dpdy(r);
    let w = min(fwidth(s), fwidth(fract(s + 0.5)));",
            "    let stripe = stripe_value(r, r_dx, r_dy, w, p);
    let rgb = mix(shaded, vec3<f32>(stripe), p.mode.w);"
                .to_owned(),
        ),
        1..=4 => (
            replace_once(
                CURVATURE_WGSL,
                "    let kind = p.mode.x;",
                &format!("    let kind = {kind}.0;"),
            ),
            UV_WORLD_DERIVATIVES,
            analysed(
                "curvature_pixel(input.face, input.uv, input.world, uv_dx, uv_dy, w_dx, w_dy, p)",
            ),
        ),
        5 => (
            format!("{LIGHT}\n{DRAFT_WGSL}"),
            UV_WORLD_DERIVATIVES,
            analysed(
                "draft_pixel(input.face, input.uv, input.world, n, input.normal, uv_dx, uv_dy, w_dx, w_dy, p)",
            ),
        ),
        _ => (
            format!("{LIGHT}\n{ACCESS_WGSL}"),
            "",
            analysed("access_pixel(input.world, n, p)"),
        ),
    };
    format!(
        "{head}\n{modules}\n{vertex}
@fragment
fn fs_analysis(input: AnalysisOut) -> @location(0) vec4<f32> {{
    let p = params[input.slot];
    let n = face_normal(input.face, input.uv, input.world, input.normal);
{derivatives}
    if clipped(input.world) {{
        discard;
    }}
    let shaded = lit(input.color.rgb, input.gloss, n, input.world);
{body}
    return vec4<f32>(mix(rgb, input.tint.rgb, input.tint.a), 1.0);
}}
",
        vertex = vertex_part()
    )
}

/// Ableitungen der Krümmung und Entformschräge (vor `discard`, wie im Über-Shader).
const UV_WORLD_DERIVATIVES: &str = "    let uv_dx = dpdx(input.uv);
    let uv_dy = dpdy(input.uv);
    let w_dx = dpdx(input.world);
    let w_dy = dpdy(input.world);";

/// Analysefarbe `call`, zur Hälfte beleuchtet und nach Deckkraft über `shaded` gemischt.
fn analysed(call: &str) -> String {
    format!(
        "    let a = {call};
    let analysed = mix(a, lit(a, 0.0, n, input.world), ANALYSIS_LIGHT);
    let rgb = mix(shaded, analysed, p.mode.w);"
    )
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
