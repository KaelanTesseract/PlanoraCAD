// Ersatz für surface_eval.wgsl ohne Speicherpuffer (Geräte ohne Speicherpuffer im
// Fragment-Shader). Die CPU wertet je Netzecke exakt aus (`analysis::VertexEval`, Grenzwert an
// Polen) und lädt das als Textur hoch; der Eckpunkt-Shader liest seine Ecke per `textureLoad`,
// der Rasterer interpoliert die Werte baryzentrisch über das Dreieck. Normale: die
// interpolierte exakte Eckennormale; Krümmung: die interpolierten Hauptkrümmungen, die in `uv`
// ankommen (`uv` braucht der Ersatz sonst nicht). Steht hinter `analysis_params.wgsl`
// (`CurvEval`, `VertexSurface`, `VERTEX_INVALID_K`, `vertex_curvature`).

// Eckenwerte, zwei Schichten (`gpu::vertex_eval_texels`): 0 = (Normale xyz, k1), 1 = (k2,
// Krümmung gültig 1/0, 0, 0). Ecke i bei (i % Breite, i / Breite). Normale (0, 0, 0): keine,
// dann die Netznormale.
@group(1) @binding(6) var vertex_evals: texture_2d_array<f32>;

fn vertex_surface(index: u32, normal: vec3<f32>, uv: vec2<f32>) -> VertexSurface {
    let size = textureDimensions(vertex_evals);
    let at = vec2<u32>(index % size.x, index / size.x);
    if at.y >= size.y {
        return VertexSurface(normal, vec2<f32>(VERTEX_INVALID_K));
    }
    let a = textureLoad(vertex_evals, at, 0, 0);
    let b = textureLoad(vertex_evals, at, 1, 0);
    var n = normal;
    if dot(a.xyz, a.xyz) > 0.25 {
        n = a.xyz;
    }
    var k = vec2<f32>(VERTEX_INVALID_K);
    if b.y > 0.5 {
        k = vec2<f32>(a.w, b.x);
    }
    return VertexSurface(n, k);
}

fn face_normal(face: u32, uv: vec2<f32>, world: vec3<f32>, fallback: vec3<f32>) -> vec3<f32> {
    return normalize(fallback);
}

// `uv` sind hier die interpolierten Hauptkrümmungen (`vertex_curvature` im Parametermodul).
fn face_curvature_raw(face: u32, uv: vec2<f32>) -> CurvEval {
    return vertex_curvature(uv);
}

fn face_curvature(face: u32, uv: vec2<f32>, world: vec3<f32>) -> CurvEval {
    return face_curvature_raw(face, uv);
}
