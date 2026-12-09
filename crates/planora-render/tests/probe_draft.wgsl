// Compute-Probe der Entformschräge (Entformung Task 4): hinter analysis_params.wgsl, dem
// Flächenmodul (`surface_eval.wgsl` oder `surface_stub.wgsl`) und draft.wgsl. Je Anfrage
// eigene Parameter.
// `cs_draft_colors`: Farbe zum vorgegebenen Winkel `alpha`, Ergebnis [Farbe rgb, alpha].
// `cs_draft_angles`: Normale über `face_normal` (wie im Analyse-Shader), Ergebnis
// [Farbe rgb, Winkel in Grad].

struct DraftQuery {
    face: u32,
    alpha: f32,
    uv: vec2<f32>,
    world: vec4<f32>,
    fallback: vec4<f32>,
}

@group(0) @binding(0) var<storage, read> draft_params: array<AnalysisParams>;
@group(0) @binding(1) var<storage, read> draft_queries: array<DraftQuery>;
@group(0) @binding(2) var<storage, read_write> out: array<vec4<f32>>;

fn draft_in_range(i: u32) -> bool {
    return i < arrayLength(&draft_queries) && i < arrayLength(&draft_params) && i < arrayLength(&out);
}

@compute @workgroup_size(64)
fn cs_draft_colors(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = id.x;
    if !draft_in_range(i) {
        return;
    }
    let q = draft_queries[i];
    out[i] = vec4<f32>(draft_rgb(q.alpha, draft_params[i]), q.alpha);
}

@compute @workgroup_size(64)
fn cs_draft_angles(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = id.x;
    if !draft_in_range(i) {
        return;
    }
    let q = draft_queries[i];
    let p = draft_params[i];
    let n = face_normal(q.face, q.uv, q.world.xyz, q.fallback.xyz);
    let a = draft_angle(n, p);
    out[i] = vec4<f32>(draft_rgb(a, p), a);
}
