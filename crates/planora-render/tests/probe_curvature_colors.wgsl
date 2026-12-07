// Compute-Probe der Krümmungsfarben (Krümmung Task 6): hinter analysis_params.wgsl, dem
// Flächenmodul und curvature.wgsl. Je Anfrage eigene Parameter; Ergebnis
// [Farbe rgb, gauss_c(gauss, p.mode.z)].

struct ColorQuery {
    k1: f32,
    k2: f32,
    gauss: f32,
    valid: u32,
}

@group(0) @binding(0) var<storage, read> params: array<AnalysisParams>;
@group(0) @binding(1) var<storage, read> queries: array<ColorQuery>;
@group(0) @binding(2) var<storage, read_write> out: array<vec4<f32>>;

@compute @workgroup_size(64)
fn cs_colors(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = id.x;
    if i >= arrayLength(&queries) || i >= arrayLength(&params) || i >= arrayLength(&out) {
        return;
    }
    let q = queries[i];
    let p = params[i];
    let rgb = curvature_rgb(CurvEval(q.k1, q.k2, q.gauss, q.valid != 0u), p);
    out[i] = vec4<f32>(rgb, gauss_c(q.gauss, p.mode.z));
}
