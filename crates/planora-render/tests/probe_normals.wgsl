// Compute-Probe der Flächenauswertung (Zebra Task 5): wird hinter surface_eval.wgsl gehängt.
// Je Anfrage die Normale, die auch der Analyse-Shader nähme: `face_normal` (mit Newton-Schritt)
// oder bei `newton == 0` `face_normal_raw` direkt am interpolierten (u, v).

struct Query {
    face: u32,
    newton: u32,
    uv: vec2<f32>,
    world: vec4<f32>,
    fallback: vec4<f32>,
}

@group(0) @binding(0) var<storage, read> queries: array<Query>;
@group(0) @binding(1) var<storage, read_write> out: array<vec4<f32>>;

@compute @workgroup_size(64)
fn cs_normals(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = id.x;
    if i >= arrayLength(&queries) || i >= arrayLength(&out) {
        return;
    }
    let q = queries[i];
    var n: vec3<f32>;
    if q.newton == 0u {
        n = face_normal_raw(q.face, q.uv, q.fallback.xyz);
    } else {
        n = face_normal(q.face, q.uv, q.world.xyz, q.fallback.xyz);
    }
    out[i] = vec4<f32>(n, 0.0);
}
