// Ansicht: Flächen, Kanten, Raster, Überlagerung und Querschnittfüllung. `common.wgsl`
// (Uniforms, `sliced`, `sectioned`, `clipped`, `lit`) wird vorangestellt
// (`gpu::viewport_shader_source`).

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

@fragment
fn fs_face(input: FaceOut) -> @location(0) vec4<f32> {
    if clipped(input.world) {
        discard;
    }
    let n = normalize(input.normal);
    return vec4<f32>(lit(input.color.rgb, input.gloss, n, input.world), input.color.a);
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
    if clipped(input.world) {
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
