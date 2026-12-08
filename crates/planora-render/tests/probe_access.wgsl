// Compute-Probe der Zugänglichkeit (Entformung Task 6): hinter analysis_params.wgsl und
// access.wgsl (Bindungen 4 und 5 der Gruppe 1). Je Anfrage ein Punkt mit Normale und eigene
// Parameter. Ergebnis [Farbe von `access_pixel` rgb, `access_visible` in der Ebene `world.w`
// als 0/1].

struct AccessQuery {
    // xyz = Punkt (Welt), w = Ebene für `access_visible`.
    world: vec4<f32>,
    // xyz = Normale (Einheitsvektor).
    normal: vec4<f32>,
}

@group(0) @binding(0) var<storage, read> access_queries: array<AccessQuery>;
@group(0) @binding(1) var<storage, read> access_params: array<AnalysisParams>;
@group(0) @binding(2) var<storage, read_write> out: array<vec4<f32>>;

@compute @workgroup_size(64)
fn cs_access(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = id.x;
    if i >= arrayLength(&access_queries) || i >= arrayLength(&access_params) || i >= arrayLength(&out) {
        return;
    }
    let q = access_queries[i];
    let visible = access_visible(q.world.xyz, q.normal.xyz, i32(q.world.w));
    out[i] = vec4<f32>(access_pixel(q.world.xyz, q.normal.xyz, access_params[i]), select(0.0, 1.0, visible));
}
