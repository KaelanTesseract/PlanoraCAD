// Compute-Probe der Streifenfunktion (Zebra Task 6): wird hinter stripes.wgsl gehängt. Je
// Anfrage die Streifenkoordinate, der Streifenwert und das Band wie im Analyse-Shader.

struct StripeQuery {
    world: vec4<f32>,
    // Flächennormale; bei `direct == 1` schon die Spiegelrichtung `r`.
    normal: vec4<f32>,
    // Ableitungen der Spiegelrichtung je Pixel (hohe Qualität).
    r_dx: vec4<f32>,
    r_dy: vec4<f32>,
    w: f32,
    direct: u32,
    s_in: f32,
    _pad: f32,
}

@group(0) @binding(0) var<storage, read> params: array<AnalysisParams>;
@group(0) @binding(1) var<storage, read> queries: array<StripeQuery>;
@group(0) @binding(2) var<storage, read_write> out: array<vec4<f32>>;

@compute @workgroup_size(64)
fn cs_stripes(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = id.x;
    if i >= arrayLength(&queries) || i >= arrayLength(&params) || i >= arrayLength(&out) {
        return;
    }
    let p = params[i];
    let q = queries[i];
    var r = q.normal.xyz;
    if q.direct != 1u {
        r = stripe_reflect(q.world.xyz, q.normal.xyz, p);
    }
    let s = stripe_coordinate(r, p);
    out[i] = vec4<f32>(s, stripe_value(r, q.r_dx.xyz, q.r_dy.xyz, q.w, p), stripe_band(q.s_in, q.w), 0.0);
}
