// Gemeinsame, bindungsfreie Teile der Analyse (Zebra, Krümmung, Minimalradius): Parameter je
// Platz, Krümmung je Pixel und die Unterpunkte der hohen Qualität. Steht vor dem Flächenmodul
// (`surface_eval.wgsl` oder `surface_stub.wgsl`), den Streifen und dem Analyse-Shader
// (`analysis::analysis_shader_source`) sowie vor den Compute-Proben der Tests.

// Parameter einer Analyse (ein Platz im Uniform-Feld). Lage wie `AnalysisParams` in
// `analysis.rs` (Test `params_match_wgsl_layout`).
struct AnalysisParams {
    // [Art, a, b, Deckkraft 0..1]. Zebra (0): a = Richtung (0 = senkrecht, 1 = waagerecht),
    // b = Wiederholungen. Gauß (1): a = Bänder 0/1, b = Faktor. Minimum/Maximum (2/3): b =
    // Grenze in 1/mm. Minimalradius (4): a = 1/Minimalradius, b = 1/Werkzeugradius.
    mode: vec4<f32>,
    // [hohe Qualität 0/1, 0, 0, 0]
    flags: vec4<f32>,
    // Augenpunkt der Streifen (Welt, w = 1): aktuelle Kamera oder beim Fixieren gespeichert.
    eye: vec4<f32>,
    // Streifenbasis rechts, oben, nach hinten (Welt, w = 0).
    right: vec4<f32>,
    up: vec4<f32>,
    back: vec4<f32>,
}

// Krümmung an einem Flächenpunkt bezogen auf die nach außen zeigende Normale (konvex positiv,
// `k1 ≥ k2`, `gauss = k1 · k2`). `valid == false`: entartet oder nicht auswertbar (grau); die
// Zahlen sind dann 0.
struct CurvEval {
    k1: f32,
    k2: f32,
    gauss: f32,
    valid: bool,
}

// Eckpunkt nach dem Flächenmodul (`vertex_surface`): Normale und `uv`, die der Fragment-Shader
// interpoliert bekommt. Exakter Weg: unverändert; Ersatz ohne Speicherpuffer: exakte Normale der
// Ecke und in `uv` die Hauptkrümmungen (k1, k2).
struct VertexSurface {
    normal: vec3<f32>,
    uv: vec2<f32>,
}

// Krümmung einer Ecke ohne Wert (Rand eines Netzkörpers, Kegelspitze, Ecke außerhalb der
// Textur): so groß, dass `k1 · k2` überall im Dreieck (bis auf Gewichte unter 1e-11) nicht
// endlich ist, also grau. Gleich `analysis::VERTEX_INVALID_K`.
const VERTEX_INVALID_K: f32 = 1e30;

// Krümmung aus den über das Dreieck interpolierten Hauptkrümmungen der Ecken `k` (k1 ≥ k2, nach
// außen, Vorzeichen schon angewandt): Ersatzmodul und Netzkörper-Zeilen des exakten Wegs.
// Ungültig, wenn eine Ecke ohne Wert beiträgt (Produkt nicht endlich).
fn vertex_curvature(k: vec2<f32>) -> CurvEval {
    let g = k.x * k.y;
    let valid = g == g && abs(g) < 3.0e38 && abs(k.x) < 1.0e29 && abs(k.y) < 1.0e29;
    if !valid {
        return CurvEval(0.0, 0.0, 0.0, false);
    }
    return CurvEval(k.x, k.y, g, true);
}

// Unterpunkte der hohen Qualität in Pixeln (gedrehtes 4er-Raster), für Zebra und Krümmung.
const SUBSAMPLE_OFFSETS = array<vec2<f32>, 4>(vec2(-0.125, -0.375), vec2(0.375, -0.125), vec2(0.125, 0.375), vec2(-0.375, 0.125));
