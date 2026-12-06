struct Uniforms {
    view_proj: mat4x4<f32>,
    light_dir: vec4<f32>,
    // Slice (Skizzen 12): Ebene n·p + d = 0, Kameraseite positiv; nur bei slice_on > 0,5.
    slice: vec4<f32>,
    // Augenpunkt der Kamera (Welt) für das Glanzlicht; Lage wie in `gpu.rs` (Test dort).
    eye: vec4<f32>,
    slice_on: f32,
    // Querschnitt (10c): Ebene n·p + d = 0, feste Seite (n zeigt zur ausgeblendeten); nur bei
    // section_on > 0,5. Lage wie in `gpu.rs`.
    section: vec4<f32>,
    section_on: f32,
};

@group(0) @binding(0) var<uniform> u: Uniforms;

// Muss zu `SLICE_EPS` in `stroke.rs` passen (Test in `gpu.rs`).
const SLICE_EPS: f32 = 0.001;

// Liegt `p` auf der Kameraseite vor der Schnittebene? Dann fällt der Bildpunkt weg.
fn sliced(p: vec3<f32>) -> bool {
    return u.slice_on > 0.5 && dot(u.slice.xyz, p) + u.slice.w > SLICE_EPS;
}

// Liegt `p` auf der ausgeblendeten Seite der Querschnittebene?
fn sectioned(p: vec3<f32>) -> bool {
    return u.section_on > 0.5 && dot(u.section.xyz, p) + u.section.w > SLICE_EPS;
}

struct FaceOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) normal: vec3<f32>,
    @location(1) color: vec4<f32>,
    @location(2) world: vec3<f32>,
    @location(3) gloss: f32,
};

@vertex
fn vs_face(
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec4<f32>,
    @location(3) gloss: f32,
) -> FaceOut {
    var out: FaceOut;
    out.clip = u.view_proj * vec4<f32>(position, 1.0);
    out.normal = normal;
    out.color = color;
    out.world = position;
    out.gloss = gloss;
    return out;
}

// Glanzlicht (Blinn-Phong): Stärke und Schärfe wachsen mit dem Glanzwert der Ecke
// (`gloss_value` in `scene.rs`: matt 0, seidig 0,35, glänzend 1). Glanz 0 ergibt kein
// Glanzlicht, seidig einen breiten, schwachen Schimmer, glänzend einen klaren, engen Fleck.
const SPECULAR_STRENGTH: f32 = 0.55;
const SHININESS_MIN: f32 = 8.0;
const SHININESS_MAX: f32 = 96.0;

@fragment
fn fs_face(input: FaceOut) -> @location(0) vec4<f32> {
    if sliced(input.world) || sectioned(input.world) {
        discard;
    }
    var n = normalize(input.normal);
    let light = normalize(u.light_dir.xyz);
    let diffuse = abs(dot(n, light));
    let intensity = 0.30 + 0.70 * diffuse;
    var rgb = input.color.rgb * intensity;
    if input.gloss > 0.0 {
        // Flächen sind zweiseitig: die Normale zeigt für das Glanzlicht zum Betrachter.
        let view = normalize(u.eye.xyz - input.world);
        if dot(n, view) < 0.0 {
            n = -n;
        }
        let half_vec = normalize(light + view);
        let shininess = mix(SHININESS_MIN, SHININESS_MAX, input.gloss);
        let spec = pow(max(dot(n, half_vec), 0.0), shininess) * SPECULAR_STRENGTH * input.gloss;
        rgb = min(rgb + vec3<f32>(spec), vec3<f32>(1.0));
    }
    return vec4<f32>(rgb, input.color.a);
}

struct LineOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) color: vec4<f32>,
    @location(1) world: vec3<f32>,
};

@vertex
fn vs_line(
    @location(0) position: vec3<f32>,
    @location(1) color: vec4<f32>,
) -> LineOut {
    var out: LineOut;
    out.clip = u.view_proj * vec4<f32>(position, 1.0);
    out.color = color;
    out.world = position;
    return out;
}

// Kanten der Körper: Slice schneidet sie wie die Flächen.
@fragment
fn fs_line(input: LineOut) -> @location(0) vec4<f32> {
    if sliced(input.world) || sectioned(input.world) {
        discard;
    }
    return input.color;
}

// Überlagerung der Kollisionsergebnisse (10d): Farbe unverändert, kein Slice.
@fragment
fn fs_overlay(input: LineOut) -> @location(0) vec4<f32> {
    return input.color;
}

// Raster und Achsen: gehören nicht zu den Körpern, Slice schneidet sie nicht.
@fragment
fn fs_grid(input: LineOut) -> @location(0) vec4<f32> {
    return input.color;
}

// Querschnitt (10c), Füllung der Schnittflächen: Rechteck in der Ebene je geschnittenem Körper,
// gezeichnet nur, wo der Stencil den Körper markiert hat (`cap.rs`, Pipeline `cap_fill`).
// Unbeleuchtet; Slice schneidet es wie die Körper, die Querschnittebene selbst nicht.

// Müssen zu den Konstanten in `cap.rs` passen (Test in `tests/section_cap.rs`).
const HATCH_SPACING_PX: f32 = 8.0;
const HATCH_DARKEN: f32 = 0.7;

// Liegt der Bildpunkt (Mitte `p` in Bildpunkten) auf einer Schraffurlinie? 45°, Abstand
// HATCH_SPACING_PX, 1 px breit; dieselbe Formel wie `hatch_on` in `cap.rs` (Test).
fn hatch_on(p: vec2<f32>) -> bool {
    let s = floor(p.x + p.y);
    return s - HATCH_SPACING_PX * floor(s / HATCH_SPACING_PX) < 1.0;
}

// Markieren (Pipeline `cap_mark`, Flächenecken): nur die Querschnittseite fällt weg, Slice
// nicht. Sonst begänne die gezählte Strecke an der Slice-Ebene und die Parität im Stencil wäre
// falsch. Schreibt keine Farbe.
@fragment
fn fs_cap_mark(input: FaceOut) -> @location(0) vec4<f32> {
    if sectioned(input.world) {
        discard;
    }
    return input.color;
}

struct CapOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) color: vec4<f32>,
    @location(1) world: vec3<f32>,
    @location(2) hatch: f32,
};

@vertex
fn vs_cap(
    @location(0) position: vec3<f32>,
    @location(1) color: vec4<f32>,
    @location(2) hatch: f32,
) -> CapOut {
    var out: CapOut;
    out.clip = u.view_proj * vec4<f32>(position, 1.0);
    out.color = color;
    out.world = position;
    out.hatch = hatch;
    return out;
}

@fragment
fn fs_cap(input: CapOut) -> @location(0) vec4<f32> {
    if sliced(input.world) {
        discard;
    }
    var rgb = input.color.rgb;
    if input.hatch > 0.5 && hatch_on(input.clip.xy) {
        rgb = rgb * HATCH_DARKEN;
    }
    return vec4<f32>(rgb, 1.0);
}

// Zurücksetzen (Pipeline `cap_reset`): dasselbe Rechteck ohne Verwerfen, setzt nur den Stencil
// auf 0. Schreibt keine Farbe.
@fragment
fn fs_cap_reset(input: CapOut) -> @location(0) vec4<f32> {
    return input.color;
}
