// Ersatz für surface_eval.wgsl ohne Speicherpuffer (Geräte ohne Speicherpuffer im
// Fragment-Shader): die Analyse nimmt die interpolierte Netznormale, die Krümmung ist ungültig
// (grau; kein Netz-Rückfall). Steht hinter `analysis_params.wgsl` (`CurvEval`).

fn face_normal(face: u32, uv: vec2<f32>, world: vec3<f32>, fallback: vec3<f32>) -> vec3<f32> {
    return normalize(fallback);
}

fn face_curvature_raw(face: u32, uv: vec2<f32>) -> CurvEval {
    return CurvEval(0.0, 0.0, 0.0, false);
}

fn face_curvature(face: u32, uv: vec2<f32>, world: vec3<f32>) -> CurvEval {
    return face_curvature_raw(face, uv);
}
