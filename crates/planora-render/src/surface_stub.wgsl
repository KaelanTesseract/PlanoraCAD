// Ersatz für surface_eval.wgsl ohne Speicherpuffer (Geräte ohne Speicherpuffer im
// Fragment-Shader). Die CPU wertet je Netzecke exakt aus (`analysis::VertexEval`, Grenzwert an
// Polen) und lädt das als Textur hoch; der Eckpunkt-Shader liest seine Ecke per `textureLoad`,
// der Rasterer interpoliert die Werte baryzentrisch über das Dreieck. Normale: die
// interpolierte exakte Eckennormale; Krümmung: die interpolierten Hauptkrümmungen, die in `uv`
// ankommen (`uv` braucht der Ersatz sonst nicht). Steht hinter `analysis_params.wgsl`
// (`CurvEval`, `VertexSurface`).

// Eckenwerte, zwei Schichten (`gpu::vertex_eval_texels`): 0 = (Normale xyz, k1), 1 = (k2,
// Krümmung gültig 1/0, 0, 0). Ecke i bei (i % Breite, i / Breite). Normale (0, 0, 0): keine,
// dann die Netznormale.
@group(1) @binding(6) var vertex_evals: texture_2d_array<f32>;

// Krümmung einer Ecke ohne Wert (Kegelspitze, Netzflächen, Ecke außerhalb der Textur): so groß,
// dass `k1 · k2` überall im Dreieck (bis auf Gewichte unter 1e-11) nicht endlich ist, also grau.
const VERTEX_INVALID_K: f32 = 1.0e30;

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

// `uv` sind hier die interpolierten Hauptkrümmungen (k1 ≥ k2, nach außen, Vorzeichen schon
// angewandt). Ungültig, wenn eine Ecke ohne Wert beiträgt (Produkt nicht endlich).
fn face_curvature_raw(face: u32, uv: vec2<f32>) -> CurvEval {
    let g = uv.x * uv.y;
    let valid = g == g && abs(g) < 3.0e38 && abs(uv.x) < 1.0e29 && abs(uv.y) < 1.0e29;
    if !valid {
        return CurvEval(0.0, 0.0, 0.0, false);
    }
    return CurvEval(uv.x, uv.y, g, true);
}

fn face_curvature(face: u32, uv: vec2<f32>, world: vec3<f32>) -> CurvEval {
    return face_curvature_raw(face, uv);
}
