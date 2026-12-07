// Farben der Krümmungskarte und des Minimalradius (Spec Krümmung, Darstellung). Bindungsfrei:
// keine globalen Variablen, alles kommt über die Argumente. Steht hinter `analysis_params.wgsl`
// (`AnalysisParams`, `CurvEval`, `SUBSAMPLE_OFFSETS`) und dem Flächenmodul (`face_curvature`
// aus `surface_eval.wgsl` oder `surface_stub.wgsl`). So nutzen der Analyse-Shader
// (`analysis.wgsl`) und die Compute-Proben der Tests (`tests/probe_curvature_colors.wgsl`,
// `tests/probe_curvature.wgsl`) dieselben Formeln.

// Von c = −1 nach c = +1: violett, indigo, blau, grün, gelb, orange, rot (sRGB). Gleichlautend
// mit `CURVATURE_PALETTE` in `analysis.rs` (Test `colors_match_cpu`).
const CURVATURE_PALETTE = array<vec3<f32>, 7>(vec3<f32>(0.55, 0.15, 0.75), vec3<f32>(0.3, 0.2, 0.7), vec3<f32>(0.1, 0.4, 0.9), vec3<f32>(0.1, 0.7, 0.2), vec3<f32>(0.95, 0.85, 0.1), vec3<f32>(0.95, 0.5, 0.1), vec3<f32>(0.9, 0.1, 0.1));
// Entartete oder nicht auswertbare Punkte.
const CURVATURE_GREY = vec3<f32>(0.5, 0.5, 0.5);
// Anteil der Beleuchtung an der Analysefarbe (in `fs_analysis`).
const ANALYSIS_LIGHT: f32 = 0.5;
const CURVATURE_PI: f32 = 3.141592653589793;
// Relative Toleranz der Minimalradius-Grenzen: `1/radius` auf der GPU und der Kehrwert der CPU
// können um wenige ULP abweichen; eine Rundung mit genau dem Minimalradius bleibt gelb.
const MIN_RADIUS_TOLERANCE: f32 = 0.00001;

fn curvature_finite(x: f32) -> bool {
    return x == x && abs(x) < 3.0e38;
}

// Gauß-Krümmung `k` auf [−1, 1]: `c = (2/π) · atan(k · factor)`.
fn gauss_c(k: f32, factor: f32) -> f32 {
    return 2.0 / CURVATURE_PI * atan(k * factor);
}

// Glatter Verlauf: Stützstellen bei c = −1 + i/3, linear dazwischen.
fn palette_smooth(c: f32) -> vec3<f32> {
    var palette = CURVATURE_PALETTE;
    let t = clamp((c + 1.0) * 3.0, 0.0, 6.0);
    let i = min(u32(floor(t)), 5u);
    return mix(palette[i], palette[i + 1u], t - f32(i));
}

// Bänder: 7 gleich breite Stufen über [−1, 1] mit harten Grenzen.
fn palette_bands(c: f32) -> vec3<f32> {
    var palette = CURVATURE_PALETTE;
    let i = u32(clamp(floor((c + 1.0) * 3.5), 0.0, 6.0));
    return palette[i];
}

// Ampel der Hauptkrümmung: grün bei 0, gelb bei 0,5, rot ab 1 (geklemmt).
fn traffic(t: f32) -> vec3<f32> {
    let s = clamp(t, 0.0, 1.0);
    if s < 0.5 {
        return mix(CURVATURE_PALETTE[3], CURVATURE_PALETTE[4], 2.0 * s);
    }
    return mix(CURVATURE_PALETTE[4], CURVATURE_PALETTE[6], 2.0 * s - 1.0);
}

// Minimalradius mit `kmax = max(|k1|, |k2|)` (R = 1/kmax): rot bei R < Minimalradius, gelb bei
// Minimalradius ≤ R < Werkzeugradius, sonst grün. `inv_min`, `inv_tool` sind die Kehrwerte.
fn min_radius_rgb(kmax: f32, inv_min: f32, inv_tool: f32) -> vec3<f32> {
    if kmax > inv_min * (1.0 + MIN_RADIUS_TOLERANCE) {
        return CURVATURE_PALETTE[6];
    }
    if kmax > inv_tool * (1.0 + MIN_RADIUS_TOLERANCE) {
        return CURVATURE_PALETTE[4];
    }
    return CURVATURE_PALETTE[3];
}

// Analysefarbe der Krümmung `c` nach der Art in `p.mode.x` (1 Gauß, 2 Minimum, 3 Maximum,
// 4 Minimalradius). Ungültig oder nicht endlich: grau.
fn curvature_rgb(c: CurvEval, p: AnalysisParams) -> vec3<f32> {
    if !c.valid || !curvature_finite(c.k1) || !curvature_finite(c.k2) || !curvature_finite(c.gauss) {
        return CURVATURE_GREY;
    }
    let kind = p.mode.x;
    if kind < 1.5 {
        let g = gauss_c(c.gauss, p.mode.z);
        if p.mode.y > 0.5 {
            return palette_bands(g);
        }
        return palette_smooth(g);
    }
    let a1 = abs(c.k1);
    let a2 = abs(c.k2);
    if kind < 2.5 {
        return traffic(min(a1, a2) / p.mode.z);
    }
    if kind < 3.5 {
        return traffic(max(a1, a2) / p.mode.z);
    }
    return min_radius_rgb(max(a1, a2), p.mode.y, p.mode.z);
}

// Farbe an einem Unterpunkt `o` (in Pixeln): `uv` und `world` über ihre Ableitungen je Pixel
// verschoben, dann Newton-Schritte und Krümmung wie in der Pixelmitte.
fn curvature_sample(face: u32, uv: vec2<f32>, world: vec3<f32>, uv_dx: vec2<f32>, uv_dy: vec2<f32>, w_dx: vec3<f32>, w_dy: vec3<f32>, o: vec2<f32>, p: AnalysisParams) -> vec3<f32> {
    let uv_o = uv + uv_dx * o.x + uv_dy * o.y;
    let world_o = world + w_dx * o.x + w_dy * o.y;
    return curvature_rgb(face_curvature(face, uv_o, world_o), p);
}

// Analysefarbe eines Pixels. Hohe Qualität: Mittel der Farben an den 4 Unterpunkten
// `SUBSAMPLE_OFFSETS`. Die Ableitungen je Pixel (`dpdx`/`dpdy` von `uv` und `world`) werden
// übergeben, damit die Probe ohne Fragment-Ableitungen auskommt. An der Naht periodischer
// Flächen springt `dpdx(uv)` um eine Periode; die Unterpunkte (Verschiebung ±0,375 Pixel)
// liegen dann im falschen Parameter. Der Fehler bleibt auf das eine Pixel-Quad an der Naht
// begrenzt.
fn curvature_pixel(face: u32, uv: vec2<f32>, world: vec3<f32>, uv_dx: vec2<f32>, uv_dy: vec2<f32>, w_dx: vec3<f32>, w_dy: vec3<f32>, p: AnalysisParams) -> vec3<f32> {
    if p.flags.x < 0.5 {
        return curvature_rgb(face_curvature(face, uv, world), p);
    }
    let sum = curvature_sample(face, uv, world, uv_dx, uv_dy, w_dx, w_dy, SUBSAMPLE_OFFSETS[0], p)
        + curvature_sample(face, uv, world, uv_dx, uv_dy, w_dx, w_dy, SUBSAMPLE_OFFSETS[1], p)
        + curvature_sample(face, uv, world, uv_dx, uv_dy, w_dx, w_dy, SUBSAMPLE_OFFSETS[2], p)
        + curvature_sample(face, uv, world, uv_dx, uv_dy, w_dx, w_dy, SUBSAMPLE_OFFSETS[3], p);
    return 0.25 * sum;
}
