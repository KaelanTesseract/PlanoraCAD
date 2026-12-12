// Zebra-Streifen (Spec Zebra, Darstellung der Streifen). Bindungsfrei: keine globalen
// Variablen, alles kommt über die Argumente; `AnalysisParams` und `SUBSAMPLE_OFFSETS` stehen
// davor in `analysis_params.wgsl`. So nutzen der Analyse-Shader (`analysis.wgsl`) und
// die Compute-Probe der Tests (`tests/probe_stripes.wgsl`) dieselbe Formel; einen CPU-Zwilling
// gibt es nicht.

const STRIPE_TAU: f32 = 6.283185307179586;
const STRIPE_PI: f32 = 3.141592653589793;
// Kleinste Kantenbreite in Streifenkoordinaten (keine Division durch 0).
const STRIPE_MIN_WIDTH: f32 = 0.000001;

// Spiegelrichtung am Flächenpunkt `world` mit Normale `n`: Blick vom Streifen-Auge (nicht vom
// aktuellen Auge, damit fixierte Streifen auf dem Körper stehen bleiben). Das Vorzeichen der
// Normale spielt keine Rolle: `2·(n·v)·n` ist in `n` quadratisch, `n` und `−n` ergeben dieselbe
// Spiegelrichtung. Darum braucht es kein Drehen zum Auge; Rückseiten zeigen dieselben Streifen.
fn stripe_reflect(world: vec3<f32>, n: vec3<f32>, p: AnalysisParams) -> vec3<f32> {
    let v = normalize(p.eye.xyz - world);
    return -v + 2.0 * dot(n, v) * n;
}

// Streifenkoordinate der Spiegelrichtung `r`: Wiederholungen · Anteil am vollen Umlauf um die
// Oben-Achse (senkrecht) bzw. am halben Kreis des Höhenwinkels (waagerecht). Ganze Zahlen
// liegen mitten im weißen Streifen.
//
// Nahe der Oben-Achse gut konditioniert (P3-8): Der Höhenwinkel kommt aus dem Abstand `rho`
// zur Achse, `atan2(y, rho)`, nicht aus `asin(y)`, dessen Ableitung `1/rho` dort jeden
// Rundungsfehler von `y` vervielfacht. Beide sind mathematisch gleich, darum gibt es keinen
// Wechsel der Formel und keine Naht. Genau auf der Achse ist der Umlaufwinkel nicht festgelegt
// (alle senkrechten Streifen laufen dort zusammen); dann gilt die Richtung `back`, sodass
// `atan2` nie bei `(0, 0)` rechnet.
fn stripe_coordinate(r: vec3<f32>, p: AnalysisParams) -> f32 {
    let x = dot(r, p.right.xyz);
    let y = dot(r, p.up.xyz);
    let z = dot(r, p.back.xyz);
    let rho = length(vec2<f32>(x, z));
    let h = select(vec2<f32>(x, z), vec2<f32>(0.0, 1.0), rho <= 0.0);
    let azimuth = atan2(h.x, h.y) / STRIPE_TAU + 0.5;
    let elevation = atan2(y, rho) / STRIPE_PI + 0.5;
    return p.mode.z * select(azimuth, elevation, p.mode.y > 0.5);
}

// Schwarz/weiß bei Streifenkoordinate `s` (1 = weiß), Kante über die Breite `w` weich.
fn stripe_band(s: f32, w: f32) -> f32 {
    return clamp((abs(fract(s) - 0.5) - 0.25) / max(w, STRIPE_MIN_WIDTH) + 0.5, 0.0, 1.0);
}

// Band an einem Unterpunkt `o` (in Pixeln) der hohen Qualität.
fn stripe_sample(r: vec3<f32>, r_dx: vec3<f32>, r_dy: vec3<f32>, o: vec2<f32>, w: f32, p: AnalysisParams) -> f32 {
    let rk = normalize(r + r_dx * o.x + r_dy * o.y);
    return stripe_band(stripe_coordinate(rk, p), w);
}

// Streifenwert der Spiegelrichtung `r` mit Kantenbreite `w`. Hohe Qualität: Mittel aus 4
// Unterpunkten im Pixel (gedrehtes Raster) mit halber Kantenbreite, verschoben über die
// Ableitungen `r_dx`, `r_dy` der Spiegelrichtung je Pixel; sie werden übergeben, damit die Probe
// ohne `dpdx` auskommt.
fn stripe_value(r: vec3<f32>, r_dx: vec3<f32>, r_dy: vec3<f32>, w: f32, p: AnalysisParams) -> f32 {
    if p.flags.x < 0.5 {
        return stripe_band(stripe_coordinate(r, p), w);
    }
    let h = 0.5 * w;
    let sum = stripe_sample(r, r_dx, r_dy, SUBSAMPLE_OFFSETS[0], h, p)
        + stripe_sample(r, r_dx, r_dy, SUBSAMPLE_OFFSETS[1], h, p)
        + stripe_sample(r, r_dx, r_dy, SUBSAMPLE_OFFSETS[2], h, p)
        + stripe_sample(r, r_dx, r_dy, SUBSAMPLE_OFFSETS[3], h, p);
    return 0.25 * sum;
}
