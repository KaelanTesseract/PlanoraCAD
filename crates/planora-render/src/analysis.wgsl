// Analyse-Pipelines (Zebra, Krümmungskarte, Minimalradius, Entformschräge, Zugänglichkeit):
// Flächen analysierter Körper, gemeinsamer Teil aller Gruppen. Davor stehen `common.wgsl`,
// `analysis_params.wgsl`, die Flächenauswertung (`surface_eval.wgsl` oder `surface_stub.wgsl`)
// und das Modul der Gruppe (`stripes.wgsl`, `curvature.wgsl`, `draft.wgsl` oder `access.wgsl`);
// dahinter `fs_analysis` der Gruppe (`analysis_<gruppe>.wgsl`,
// `analysis::analysis_group_source`). Je Gruppe eine eigene Pipeline: ein Über-Shader für alle
// Arten brauchte kalt auf NVIDIA rund 67 s (TP 10 Rest Task 3/4).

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

// Anteil der Beleuchtung an der Analysefarbe (Krümmung, Entformschräge, Zugänglichkeit).
// Gleichlautend mit `ANALYSIS_LIGHT` in `analysis.rs` (Test `colors_match_cpu`).
const ANALYSIS_LIGHT: f32 = 0.5;

// Analysefarbe `a` zur Hälfte beleuchtet (`ANALYSIS_LIGHT`) und nach Deckkraft `p.mode.w` über
// die beleuchtete Körperfarbe `shaded` gemischt. Der Auswahlton kommt danach in `fs_analysis`.
fn analysed_rgb(a: vec3<f32>, shaded: vec3<f32>, n: vec3<f32>, world: vec3<f32>, p: AnalysisParams) -> vec3<f32> {
    let analysed = mix(a, lit(a, 0.0, n, world), ANALYSIS_LIGHT);
    return mix(shaded, analysed, p.mode.w);
}
