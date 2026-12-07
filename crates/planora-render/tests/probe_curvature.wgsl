// Compute-Probe der Krümmung (Krümmung Task 5): hinter analysis_params.wgsl und dem
// Flächenmodul (surface_eval.wgsl oder surface_stub.wgsl). Je Anfrage die Krümmung, die auch
// der Analyse-Shader nähme: `face_curvature` (mit Newton-Schritten) oder bei `newton == 0`
// `face_curvature_raw` direkt am interpolierten (u, v). Ergebnis [k1, k2, gauss, gültig 1/0].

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
