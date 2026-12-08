// Compute-Probe der Krümmung (Krümmung Task 5/6): hinter analysis_params.wgsl, dem
// Flächenmodul (surface_eval.wgsl oder surface_stub.wgsl) und curvature.wgsl. `cs_curvature`:
// je Anfrage die Krümmung, die auch der Analyse-Shader nähme: `face_curvature` (mit
// Newton-Schritten) oder bei `newton == 0` `face_curvature_raw` direkt am interpolierten (u, v);
// Ergebnis [k1, k2, gauss, gültig 1/0]. `cs_curvature_pixel`: Farbe eines Pixels über
// `curvature_pixel` mit übergebenen Ableitungen je Pixel; Ergebnis [rgb, 0].

struct CurvQuery {
    face: u32,
    newton: u32,
    uv: vec2<f32>,
    world: vec4<f32>,
}

@group(0) @binding(0) var<storage, read> queries: array<CurvQuery>;
@group(0) @binding(1) var<storage, read_write> out: array<vec4<f32>>;

@compute @workgroup_size(64)
fn cs_curvature(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = id.x;
    if i >= arrayLength(&queries) || i >= arrayLength(&out) {
        return;
    }
    let q = queries[i];
    var c: CurvEval;
    if q.newton == 0u {
        c = face_curvature_raw(q.face, q.uv);
    } else {
        c = face_curvature(q.face, q.uv, q.world.xyz);
    }
    out[i] = vec4<f32>(c.k1, c.k2, c.gauss, select(0.0, 1.0, c.valid));
}

struct PixelQuery {
    face: u32,
    _pad: u32,
    uv: vec2<f32>,
    uv_dx: vec2<f32>,
    uv_dy: vec2<f32>,
    world: vec4<f32>,
    w_dx: vec4<f32>,
    w_dy: vec4<f32>,
}

@group(0) @binding(2) var<storage, read> pixel_params: array<AnalysisParams>;
@group(0) @binding(3) var<storage, read> pixels: array<PixelQuery>;

@compute @workgroup_size(64)
fn cs_curvature_pixel(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = id.x;
    if i >= arrayLength(&pixels) || i >= arrayLength(&pixel_params) || i >= arrayLength(&out) {
        return;
    }
    let q = pixels[i];
    let rgb = curvature_pixel(q.face, q.uv, q.world.xyz, q.uv_dx, q.uv_dy, q.w_dx.xyz, q.w_dy.xyz, pixel_params[i]);
    out[i] = vec4<f32>(rgb, 0.0);
}
