// Ersatz für surface_eval.wgsl ohne Speicherpuffer (Geräte ohne Speicherpuffer im
// Fragment-Shader): die Analyse nimmt die interpolierte Netznormale.

fn face_normal(face: u32, uv: vec2<f32>, world: vec3<f32>, fallback: vec3<f32>) -> vec3<f32> {
    return normalize(fallback);
}
