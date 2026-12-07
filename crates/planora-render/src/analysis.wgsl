// Analyse-Pipeline (Zebra): Flächen analysierter Körper mit Streifen. Davor stehen
// `common.wgsl`, die Flächenauswertung (`surface_eval.wgsl` oder `surface_stub.wgsl`) und
// `stripes.wgsl` (`analysis::analysis_shader_source`).

// Parameter je Analyse-Platz; Zahl der Plätze = `MAX_ANALYSIS_SLOTS` in `analysis.rs` (Test).
@group(1) @binding(0) var<uniform> params: array<AnalysisParams, 32>;

struct AnalysisOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) normal: vec3<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) color: vec4<f32>,
    @location(3) tint: vec4<f32>,
    @location(4) world: vec3<f32>,
    @location(5) gloss: f32,
    @location(6) @interpolate(flat) face: u32,
    @location(7) @interpolate(flat) slot: u32,
};

// Attribute in der Reihenfolge von `AnalysisVertex`.
@vertex
fn vs_analysis(
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) color: vec4<f32>,
    @location(4) tint: vec4<f32>,
    @location(5) gloss: f32,
    @location(6) face: u32,
    @location(7) slot: u32,
) -> AnalysisOut {
    var out: AnalysisOut;
    out.clip = u.view_proj * vec4<f32>(position, 1.0);
    out.normal = normal;
    out.uv = uv;
    out.color = color;
    out.tint = tint;
    out.world = position;
    out.gloss = gloss;
    out.face = face;
    out.slot = slot;
    return out;
}

// Streifen über der beleuchteten Körperfarbe, gemischt nach Deckkraft; darüber der Auswahlton.
// Blickrichtung und Basis der Streifen kommen nur aus `params` (aktuelle oder fixierte Kamera).
@fragment
fn fs_analysis(input: AnalysisOut) -> @location(0) vec4<f32> {
    let p = params[input.slot];
    let n = face_normal(input.face, input.uv, input.world, input.normal);
    let r = stripe_reflect(input.world, n, p);
    let s = stripe_coordinate(r, p);
    // Alle Ableitungen hier: vor `discard` und außerhalb von Verzweigungen über Pixelwerte. Die
    // zweite Breite misst über die Naht von `atan2` hinweg (dort springt `s` um die
    // Wiederholungen), so entsteht an der Naht keine graue Zeile.
    let r_dx = dpdx(r);
    let r_dy = dpdy(r);
    let w = min(fwidth(s), fwidth(fract(s + 0.5)));
    if clipped(input.world) {
        discard;
    }
    let stripe = stripe_value(r, r_dx, r_dy, w, p);
    let shaded = lit(input.color.rgb, input.gloss, n, input.world);
    let rgb = mix(shaded, vec3<f32>(stripe), p.mode.w);
    return vec4<f32>(mix(rgb, input.tint.rgb, input.tint.a), 1.0);
}
