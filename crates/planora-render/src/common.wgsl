// Gemeinsame Teile der Ansicht (`shader.wgsl`) und der Analyse (`analysis.wgsl`): Uniforms der
// Kamera, Slice, Querschnitt und Beleuchtung der Körper. Wird beiden Quellen vorangestellt
// (`gpu::viewport_shader_source`, `analysis::analysis_group_source`), damit beide Wege
// dieselben Bildpunkte verwerfen und gleich beleuchten.

struct Uniforms {
    view_proj: mat4x4<f32>,
    light_dir: vec4<f32>,
    // Slice (Skizzen 12): Ebene n·p + d = 0, Seite der Skizzennormalen positiv; nur bei slice_on > 0,5.
    slice: vec4<f32>,
    // Augenpunkt der Kamera (Welt) für das Glanzlicht; Lage wie in `gpu.rs` (Test dort).
    eye: vec4<f32>,
    slice_on: f32,
    // Querschnitt (10c): Ebene n·p + d = 0, feste Seite (n zeigt zur ausgeblendeten); nur bei
    // section_on > 0,5. Lage wie in `gpu.rs`.
    section: vec4<f32>,
    section_on: f32,
    // Größe des Bildes in physischen Pixeln (x, y); Strichmuster der verdeckten Kanten.
    viewport_px: vec4<f32>,
    // Kantenfarbe der Szene und ihr Ersatz in diesem Fenster (Drahtkörper: hell auf dunklem
    // Grund; sonst gleich).
    edge_base: vec4<f32>,
    edge_wire: vec4<f32>,
    // Vorschau beim Verschieben und Skalieren: Lage der Körper mit Instanznummer 1 (`moved.rs`).
    moved: mat4x4<f32>,
};

@group(0) @binding(0) var<uniform> u: Uniforms;

// Muss zu `SLICE_EPS` in `stroke.rs` passen (Test in `gpu.rs`).
const SLICE_EPS: f32 = 0.001;

// Liegt `p` auf der weggeschnittenen Seite der Slice-Ebene? Dann fällt der Bildpunkt weg.
fn sliced(p: vec3<f32>) -> bool {
    return u.slice_on > 0.5 && dot(u.slice.xyz, p) + u.slice.w > SLICE_EPS;
}

// Liegt `p` auf der ausgeblendeten Seite der Querschnittebene?
fn sectioned(p: vec3<f32>) -> bool {
    return u.section_on > 0.5 && dot(u.section.xyz, p) + u.section.w > SLICE_EPS;
}

// Fällt der Flächenpunkt `p` durch Slice oder Querschnitt weg? Flächen, Kanten und Analyse
// verwerfen über dieselbe Prüfung.
fn clipped(p: vec3<f32>) -> bool {
    return sliced(p) || sectioned(p);
}

// Glanzlicht (Blinn-Phong): Stärke und Schärfe wachsen mit dem Glanzwert der Ecke
// (`gloss_value` in `scene.rs`: matt 0, seidig 0,35, glänzend 1). Glanz 0 ergibt kein
// Glanzlicht, seidig einen breiten, schwachen Schimmer, glänzend einen klaren, engen Fleck.
const SPECULAR_STRENGTH: f32 = 0.55;
const SHININESS_MIN: f32 = 8.0;
const SHININESS_MAX: f32 = 96.0;

// Beleuchtete Körperfarbe am Flächenpunkt `world` mit der (normierten) Normale `n`: Diffus
// 0,30 + 0,70 · |n·Licht|, dazu das Glanzlicht zum aktuellen Auge.
fn lit(color: vec3<f32>, gloss: f32, n: vec3<f32>, world: vec3<f32>) -> vec3<f32> {
    var m = n;
    let light = normalize(u.light_dir.xyz);
    let diffuse = abs(dot(m, light));
    let intensity = 0.30 + 0.70 * diffuse;
    var rgb = color * intensity;
    if gloss > 0.0 {
        // Flächen sind zweiseitig: die Normale zeigt für das Glanzlicht zum Betrachter.
        let view = normalize(u.eye.xyz - world);
        if dot(m, view) < 0.0 {
            m = -m;
        }
        let half_vec = normalize(light + view);
        let shininess = mix(SHININESS_MIN, SHININESS_MAX, gloss);
        let spec = pow(max(dot(m, half_vec), 0.0), shininess) * SPECULAR_STRENGTH * gloss;
        rgb = min(rgb + vec3<f32>(spec), vec3<f32>(1.0));
    }
    return rgb;
}
