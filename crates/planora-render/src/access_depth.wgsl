// Tiefendurchgang der Zugänglichkeit (Entformung Task 6): nur Eckpunkte, schreibt
// `z = (s_max − s) / (s_max − s_min)` einer Ebene der Tiefenkarte (`access_map::access_frame`).
// Kein Fragment-Shader; Tiefe `Depth32Float`, Vergleich `Less`, ohne Cull.

struct AccessDepthView {
    view_proj: mat4x4<f32>,
}

@group(0) @binding(0) var<uniform> access_view: AccessDepthView;

@vertex
fn vs_access_depth(@location(0) position: vec3<f32>) -> @builtin(position) vec4<f32> {
    return access_view.view_proj * vec4<f32>(position, 1.0);
}
