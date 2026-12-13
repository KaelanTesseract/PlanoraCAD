// Zugänglichkeit (Entformung Task 6): Prüfung je Pixel gegen die Tiefenkarten wie bei einer
// Schattenkarte. Steht hinter `analysis_params.wgsl` und vor `analysis.wgsl`
// (`analysis::analysis_group_source`); die Karten entstehen in `access_map.rs`.

// Lage wie `AccessMapsUniform` in `access_map.rs` (Test `access_params_layout`). Je Ebene die
// Abbildung Welt → Karte und `scale = [Texel (mm), s_max − s_min (mm), 0, 0]`; eine Ebene mit
// `scale.y = 0` ist nicht gerendert (auch Ebenen jenseits der Textur, wenn der Speicher nur für
// die frühere Grenze reichte).
struct AccessMaps {
    view_proj: array<mat4x4<f32>, 8>,
    scale: array<vec4<f32>, 8>,
}

// Wie `MAX_ACCESS_LAYERS` in `access_map.rs`.
const ACCESS_MAX_LAYERS: i32 = 8;

// Immer gebunden; ohne Zugänglichkeitsanalyse eine Platzhaltertextur. Die Tiefentextur
// (`Depth32Float`) ist als ungefilterte Gleitkommatextur gebunden, nicht als
// `texture_depth_2d_array`: `textureLoad` aus Tiefentexturen kann naga nicht nach GLSL
// übersetzen (OpenGL-Rechner ohne Vulkan); gelesen wird derselbe Tiefenwert.
@group(1) @binding(4) var access_depth: texture_2d_array<f32>;
@group(1) @binding(5) var<uniform> access_maps: AccessMaps;

// Wie `ACCESS_NORMAL_OFFSET_TEXELS` und `ACCESS_DEPTH_BIAS_TEXELS` in `access_map.rs`.
const ACCESS_NORMAL_OFFSET_TEXELS: f32 = 1.5;
const ACCESS_DEPTH_BIAS_TEXELS: f32 = 1.0;

// Farben (sRGB): erreichbar, verdeckt, ohne Ebene.
const ACCESS_REACHABLE = vec3<f32>(0.15, 0.70, 0.20);
const ACCESS_HIDDEN = vec3<f32>(0.85, 0.12, 0.12);
const ACCESS_GREY = vec3<f32>(0.5, 0.5, 0.5);

// Erreicht ein Werkzeug von der +d-Seite der Ebene `layer` den Punkt `world` mit der
// Normale `n`? Der Punkt rückt 1,5 Texel entlang `n` heraus; außerhalb der Karte oder über
// einem leeren Texel gilt er als erreichbar, sonst wenn er höchstens 1 Texel unter der
// Kartentiefe liegt. Nächstes Texel über `textureLoad`, ohne Vergleichs-Sampler.
fn access_visible(world: vec3<f32>, n: vec3<f32>, layer: i32) -> bool {
    if layer < 0 || layer >= ACCESS_MAX_LAYERS {
        return true;
    }
    let scale = access_maps.scale[layer];
    if scale.y <= 0.0 {
        return true;
    }
    let q = world + n * (ACCESS_NORMAL_OFFSET_TEXELS * scale.x);
    let c = access_maps.view_proj[layer] * vec4<f32>(q, 1.0);
    // Bildzeile 0 liegt bei y = +1.
    let uv = vec2<f32>(c.x * 0.5 + 0.5, 0.5 - c.y * 0.5);
    if any(uv < vec2<f32>(0.0)) || any(uv >= vec2<f32>(1.0)) {
        return true;
    }
    let size = vec2<i32>(textureDimensions(access_depth));
    let texel = min(vec2<i32>(uv * vec2<f32>(size)), size - vec2<i32>(1));
    let map = textureLoad(access_depth, texel, layer, 0).r;
    if map >= 1.0 {
        return true;
    }
    return c.z <= map + ACCESS_DEPTH_BIAS_TEXELS * scale.x / scale.y;
}

// Farbe der Zugänglichkeit: `mode = [6, Ebene A, Ebene B, Deckkraft]`, −1 = keine Ebene. Grün,
// wenn A oder B den Punkt erreicht, sonst rot; ohne Ebene grau. `n` ist die Normale aus
// `face_normal`: genau mit Speicherpuffern, im Rückfall ohne sie die Normale der Eckentextur
// (`vertex_surface` in `surface_stub.wgsl`), nur ohne gültigen Eckenwert die Netznormale.
fn access_pixel(world: vec3<f32>, n: vec3<f32>, p: AnalysisParams) -> vec3<f32> {
    let a = i32(round(p.mode.y));
    let b = i32(round(p.mode.z));
    if a < 0 && b < 0 {
        return ACCESS_GREY;
    }
    // Ohne Karten (Speicher voll, Maßstab 0) ist nichts zu entscheiden: grau.
    if (a >= 0 && a < ACCESS_MAX_LAYERS && access_maps.scale[a].y <= 0.0) || (b >= 0 && b < ACCESS_MAX_LAYERS && access_maps.scale[b].y <= 0.0) {
        return ACCESS_GREY;
    }
    let seen = (a >= 0 && access_visible(world, n, a)) || (b >= 0 && access_visible(world, n, b));
    return select(ACCESS_HIDDEN, ACCESS_REACHABLE, seen);
}
