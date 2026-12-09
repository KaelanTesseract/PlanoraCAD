// Farben der Entformschräge (Spec Entformung, Darstellung). Bindungsfrei: keine globalen
// Variablen, alles kommt über die Argumente. Steht hinter `analysis_params.wgsl`
// (`AnalysisParams`, `SUBSAMPLE_OFFSETS`) und dem Flächenmodul (`face_normal` aus
// `surface_eval.wgsl` oder `surface_stub.wgsl`). So nutzen der Analyse-Shader (`analysis.wgsl`)
// und die Compute-Probe der Tests (`tests/probe_draft.wgsl`) dieselben Formeln. Gleichlautend
// mit `draft_rgb_cpu` in `analysis.rs` (Test `draft_gpu_matches_cpu`).

// Zonenfarben (sRGB): je Zone Farbe 1 (t = 0) und Farbe 2 (t = 1).
const DRAFT_GREEN = array<vec3<f32>, 2>(vec3<f32>(0.55, 0.85, 0.45), vec3<f32>(0.1, 0.55, 0.15));
const DRAFT_YELLOW = array<vec3<f32>, 2>(vec3<f32>(1.0, 0.9, 0.2), vec3<f32>(0.8, 0.8, 0.1));
const DRAFT_RED = array<vec3<f32>, 2>(vec3<f32>(0.65, 0.05, 0.05), vec3<f32>(0.95, 0.35, 0.3));
const DRAFT_CYAN = array<vec3<f32>, 2>(vec3<f32>(0.25, 0.9, 0.95), vec3<f32>(0.1, 0.7, 0.85));
const DRAFT_BLUE = array<vec3<f32>, 2>(vec3<f32>(0.45, 0.6, 0.95), vec3<f32>(0.1, 0.2, 0.7));

// Anteil `t` von `x` zwischen `lo` (t = 0) und `hi` (t = 1), auf [0, 1] geklemmt. Zone ohne
// Breite: t = 0 (Farbe 1).
fn draft_t(x: f32, lo: f32, hi: f32) -> f32 {
    let width = hi - lo;
    if width == 0.0 {
        return 0.0;
    }
    return clamp((x - lo) / width, 0.0, 1.0);
}

// Entformwinkel in Grad zwischen Fläche und Richtung `d = p.right.xyz`:
// `α = degrees(asin(n · d))`; positiv, wenn die Normale mit der Richtung zeigt.
fn draft_angle(n: vec3<f32>, p: AnalysisParams) -> f32 {
    return degrees(asin(clamp(dot(n, p.right.xyz), -1.0, 1.0)));
}

// Farbe zum Winkel `alpha` (Grad). `p.eye = [Start, Stopp, Toleranz-Start, Toleranz-Stopp]`;
// ohne Toleranzzone (`p.mode.y < 0,5`) gelten Start und Stopp auch als Toleranzgrenzen, dann
// gibt es kein Gelb und kein Türkis. Grenzen: α ≥ Toleranz-Stopp grün, α ≥ Stopp gelb,
// α ≤ Toleranz-Start blau, α ≤ Start türkis, dazwischen rot (dunkel bei 0, hell an Start und
// Stopp). Bei Start = 0 = Stopp gehört 0 zur positiven Seite.
fn draft_rgb(alpha: f32, p: AnalysisParams) -> vec3<f32> {
    let start = p.eye.x;
    let stop = p.eye.y;
    var tol_start = start;
    var tol_stop = stop;
    if p.mode.y > 0.5 {
        tol_start = p.eye.z;
        tol_stop = p.eye.w;
    }
    if alpha >= tol_stop {
        return mix(DRAFT_GREEN[0], DRAFT_GREEN[1], draft_t(alpha, tol_stop, 90.0));
    }
    if alpha >= stop {
        return mix(DRAFT_YELLOW[0], DRAFT_YELLOW[1], draft_t(alpha, stop, tol_stop));
    }
    if alpha <= tol_start {
        return mix(DRAFT_BLUE[0], DRAFT_BLUE[1], draft_t(alpha, tol_start, -90.0));
    }
    if alpha <= start {
        return mix(DRAFT_CYAN[0], DRAFT_CYAN[1], draft_t(alpha, start, tol_start));
    }
    if alpha > 0.0 {
        return mix(DRAFT_RED[0], DRAFT_RED[1], draft_t(alpha, 0.0, stop));
    }
    return mix(DRAFT_RED[0], DRAFT_RED[1], draft_t(alpha, 0.0, start));
}

// Farbe an einem Unterpunkt `o` (in Pixeln): `uv` und `world` über ihre Ableitungen je Pixel
// verschoben, dann die Normale wie in der Pixelmitte.
fn draft_sample(face: u32, uv: vec2<f32>, world: vec3<f32>, fallback: vec3<f32>, uv_dx: vec2<f32>, uv_dy: vec2<f32>, w_dx: vec3<f32>, w_dy: vec3<f32>, o: vec2<f32>, p: AnalysisParams) -> vec3<f32> {
    let uv_o = uv + uv_dx * o.x + uv_dy * o.y;
    let world_o = world + w_dx * o.x + w_dy * o.y;
    let n = face_normal(face, uv_o, world_o, fallback);
    return draft_rgb(draft_angle(n, p), p);
}

// Analysefarbe eines Pixels aus der Normale `n` der Pixelmitte. Hohe Qualität: Mittel der
// Farben an den 4 Unterpunkten `SUBSAMPLE_OFFSETS` (wie `curvature_pixel`); `fallback` ist die
// Netznormale für Flächen ohne genaue Auswertung.
fn draft_pixel(face: u32, uv: vec2<f32>, world: vec3<f32>, n: vec3<f32>, fallback: vec3<f32>, uv_dx: vec2<f32>, uv_dy: vec2<f32>, w_dx: vec3<f32>, w_dy: vec3<f32>, p: AnalysisParams) -> vec3<f32> {
    if p.flags.x < 0.5 {
        return draft_rgb(draft_angle(n, p), p);
    }
    let sum = draft_sample(face, uv, world, fallback, uv_dx, uv_dy, w_dx, w_dy, SUBSAMPLE_OFFSETS[0], p)
        + draft_sample(face, uv, world, fallback, uv_dx, uv_dy, w_dx, w_dy, SUBSAMPLE_OFFSETS[1], p)
        + draft_sample(face, uv, world, fallback, uv_dx, uv_dy, w_dx, w_dy, SUBSAMPLE_OFFSETS[2], p)
        + draft_sample(face, uv, world, fallback, uv_dx, uv_dy, w_dx, w_dy, SUBSAMPLE_OFFSETS[3], p);
    return 0.25 * sum;
}
