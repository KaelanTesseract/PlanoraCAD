// Analyse-Pipeline (Zebra, Krümmungskarte, Minimalradius, Entformschräge, Zugänglichkeit):
// Flächen analysierter Körper. Davor stehen `common.wgsl`, `analysis_params.wgsl`, die
// Flächenauswertung (`surface_eval.wgsl` oder `surface_stub.wgsl`), `stripes.wgsl`,
// `curvature.wgsl`, `draft.wgsl` und `access.wgsl` (`analysis::analysis_shader_source`).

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

// Attribute in der Reihenfolge von `AnalysisVertex`; Normale und `uv` gehen durch
// `vertex_surface` des Flächenmoduls (Eckennummer = Index im Eckpunktpuffer).
@vertex
fn vs_analysis(
    @builtin(vertex_index) index: u32,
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
    let surface = vertex_surface(index, normal, uv);
    out.normal = surface.normal;
    out.uv = surface.uv;
    out.color = color;
    out.tint = tint;
    out.world = position;
    out.gloss = gloss;
    out.face = face;
    out.slot = slot;
    return out;
}

// Analysefarbe über der beleuchteten Körperfarbe, gemischt nach Deckkraft; darüber der
// Auswahlton. Zebra (`mode.x < 0.5`): Streifen; Blickrichtung und Basis der Streifen kommen nur
// aus `params` (aktuelle oder fixierte Kamera). Sonst Krümmungskarte oder Minimalradius
// (1..4, `curvature.wgsl`), Entformschräge (5, `draft.wgsl`) oder Zugänglichkeit (6,
// `access.wgsl`), zur Hälfte beleuchtet (`ANALYSIS_LIGHT`).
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
    let uv_dx = dpdx(input.uv);
    let uv_dy = dpdy(input.uv);
    let w_dx = dpdx(input.world);
    let w_dy = dpdy(input.world);
    if clipped(input.world) {
        discard;
    }
    let shaded = lit(input.color.rgb, input.gloss, n, input.world);
    var rgb: vec3<f32>;
    if p.mode.x < 0.5 {
        let stripe = stripe_value(r, r_dx, r_dy, w, p);
        rgb = mix(shaded, vec3<f32>(stripe), p.mode.w);
    } else {
        var a: vec3<f32>;
        if p.mode.x < 4.5 {
            a = curvature_pixel(input.face, input.uv, input.world, uv_dx, uv_dy, w_dx, w_dy, p);
        } else if p.mode.x < 5.5 {
            a = draft_pixel(input.face, input.uv, input.world, n, input.normal, uv_dx, uv_dy, w_dx, w_dy, p);
        } else if p.mode.x < 6.5 {
            a = access_pixel(input.world, n, p);
        } else {
            // Unbekannte Art: grau.
            a = CURVATURE_GREY;
        }
        let analysed = mix(a, lit(a, 0.0, n, input.world), ANALYSIS_LIGHT);
        rgb = mix(shaded, analysed, p.mode.w);
    }
    return vec4<f32>(mix(rgb, input.tint.rgb, input.tint.a), 1.0);
}
