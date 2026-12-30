// Ansicht: Flächen, Kanten, Raster, Überlagerung und Querschnittfüllung. `common.wgsl`
// (Uniforms, `sliced`, `sectioned`, `clipped`, `lit`) wird vorangestellt
// (`gpu::viewport_shader_source`).

// Ecke eines Körpers in seiner gezeichneten Lage: Instanz 1 ist die Vorschau beim Verschieben und
// Skalieren.
fn placed(p: vec3<f32>, instance: u32) -> vec3<f32> {
    if instance == 0u {
        return p;
    }
    return (u.moved * vec4<f32>(p, 1.0)).xyz;
}

// Normale dazu. Eine je Achse verschiedene Streckung kippt sie anders als die Ecken: Es gilt die
// Matrix der Kofaktoren. Bei einer starren Bewegung ist das die Drehung.
fn placed_normal(n: vec3<f32>, instance: u32) -> vec3<f32> {
    if instance == 0u {
        return n;
    }
    let x = u.moved[0].xyz;
    let y = u.moved[1].xyz;
    let z = u.moved[2].xyz;
    return normalize(cross(y, z) * n.x + cross(z, x) * n.y + cross(x, y) * n.z);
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
    @builtin(instance_index) instance: u32,
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec4<f32>,
    @location(3) gloss: f32,
) -> FaceOut {
    var out: FaceOut;
    let world = placed(position, instance);
    out.clip = u.view_proj * vec4<f32>(world, 1.0);
    out.normal = placed_normal(normal, instance);
    out.color = color;
    out.world = world;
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

// Körperkante ohne Hervorhebung: die Farbe des Fensters statt der Szene.
fn edge_color(color: vec4<f32>) -> vec4<f32> {
    let base = all(abs(color - u.edge_base) < vec4<f32>(0.001));
    return select(color, u.edge_wire, base);
}

@vertex
fn vs_line(
    @builtin(instance_index) instance: u32,
    @location(0) position: vec3<f32>,
    @location(1) color: vec4<f32>,
) -> LineOut {
    var out: LineOut;
    let world = placed(position, instance);
    out.clip = u.view_proj * vec4<f32>(world, 1.0);
    out.color = edge_color(color);
    out.world = world;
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

// Verdeckte Kanten (TP 8, Darstellungsstile): gestrichelt und gedämpft, 1 px breit. Gezeichnet
// mit `depth_compare: Greater`, also nur hinter den Flächen. Muss zu `style.rs` passen (Test in
// `gpu.rs`).
const HIDDEN_DASH_PX: f32 = 6.0;
const HIDDEN_GAP_PX: f32 = 4.0;
const HIDDEN_ALPHA: f32 = 0.5;

struct HiddenLineOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) color: vec4<f32>,
    @location(1) world: vec3<f32>,
    // Abstand vom Streckenanfang in Bildschirmpixeln; linear im Bild, nicht perspektivisch.
    @location(2) @interpolate(linear) along: f32,
};

// Je Strecke zwei Ecken hintereinander (Linienliste ohne Index): gerade Ecken sind Anfänge.
// Jede Ecke kennt den anderen Endpunkt und rechnet so die Länge der Strecke im Bild. `start` ist
// die Weltlänge vom Anfang des Kantenzugs bis zum Anfang der Strecke: Das Muster läuft über
// die kurzen Strecken eines Bogens weiter, statt je Strecke neu zu beginnen.
@vertex
fn vs_hidden_line(
    @builtin(vertex_index) index: u32,
    @builtin(instance_index) instance: u32,
    @location(0) position: vec3<f32>,
    @location(1) other: vec3<f32>,
    @location(2) color: vec4<f32>,
    @location(3) start: f32,
) -> HiddenLineOut {
    var out: HiddenLineOut;
    let first = (index & 1u) == 0u;
    let world = placed(position, instance);
    let c0 = u.view_proj * vec4<f32>(world, 1.0);
    let c1 = u.view_proj * vec4<f32>(placed(other, instance), 1.0);
    // Ortho: w = 1. Perspektive: Ecken hinter dem Auge schneidet die GPU ab; `max` verhindert
    // nur die Division durch 0 (keine NaN). Strecken, die die Nahebene kreuzen, bekommen dann
    // einen falschen Strichabstand.
    let w0 = max(c0.w, 1e-6);
    let w1 = max(c1.w, 1e-6);
    let half_px = u.viewport_px.xy * 0.5;
    let s0 = c0.xy / w0 * half_px;
    let s1 = c1.xy / w1 * half_px;
    // Pixel je Welteinheit quer zur Blickrichtung am Streckenanfang (bei beiden Ecken gleich):
    // Zeile y von view_proj (Länge = Maßstab der Projektion) durch w. Orthografisch genau, in
    // der Perspektive eine Näherung (die Tiefe ändert sich entlang des Zugs).
    let w_start = select(w1, w0, first);
    let row_y = vec3<f32>(u.view_proj[0][1], u.view_proj[1][1], u.view_proj[2][1]);
    let px_per_world = length(row_y) / w_start * half_px.y;
    out.clip = c0;
    out.color = edge_color(color);
    out.world = world;
    out.along = start * px_per_world + select(length(s1 - s0), 0.0, first);
    return out;
}

@fragment
fn fs_hidden_line(input: HiddenLineOut) -> @location(0) vec4<f32> {
    if clipped(input.world) {
        discard;
    }
    let period = HIDDEN_DASH_PX + HIDDEN_GAP_PX;
    if input.along - period * floor(input.along / period) > HIDDEN_DASH_PX {
        discard;
    }
    return vec4<f32>(input.color.rgb, input.color.a * HIDDEN_ALPHA);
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

// Markieren (Pipeline `cap_mark`, Flächenecken): nur die Seite des eigenen Schnitts fällt weg
// (hier Querschnitt), der andere nicht. Sonst begänne die gezählte Strecke an der Slice-Ebene und
// die Parität im Stencil wäre falsch. Schreibt keine Farbe.
@fragment
fn fs_cap_mark(input: FaceOut) -> @location(0) vec4<f32> {
    if sectioned(input.world) {
        discard;
    }
    return input.color;
}

// Dasselbe für die Schnittflächen von Slice (Pipeline `cap_mark_slice`).
@fragment
fn fs_cap_mark_slice(input: FaceOut) -> @location(0) vec4<f32> {
    if sliced(input.world) {
        discard;
    }
    return input.color;
}

struct CapOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) color: vec4<f32>,
    @location(1) world: vec3<f32>,
    @location(2) hatch: f32,
    @location(3) slice: f32,
};

@vertex
fn vs_cap(
    @location(0) position: vec3<f32>,
    @location(1) color: vec4<f32>,
    @location(2) hatch: f32,
    @location(3) slice: f32,
) -> CapOut {
    var out: CapOut;
    out.clip = u.view_proj * vec4<f32>(position, 1.0);
    out.color = color;
    out.world = position;
    out.hatch = hatch;
    out.slice = slice;
    return out;
}

@fragment
fn fs_cap(input: CapOut) -> @location(0) vec4<f32> {
    // Nur der andere Schnitt nimmt Teile weg: In der eigenen Ebene entschiede der Rundungsfehler.
    let of_slice = input.slice > 0.5;
    if (of_slice && sectioned(input.world)) || (!of_slice && sliced(input.world)) {
        discard;
    }
    var rgb = input.color.rgb;
    if input.hatch > 0.5 && hatch_on(input.clip.xy) {
        // Slice: schwarze Linien; Querschnitt: abgedunkelte Füllfarbe.
        rgb = select(rgb * HATCH_DARKEN, vec3<f32>(0.0), of_slice);
    }
    return vec4<f32>(rgb, 1.0);
}

// Zurücksetzen (Pipeline `cap_reset`): dasselbe Rechteck ohne Verwerfen, setzt nur den Stencil
// auf 0. Schreibt keine Farbe.
@fragment
fn fs_cap_reset(input: CapOut) -> @location(0) vec4<f32> {
    return input.color;
}

// Deckt das ganze Fenster in der größten Tiefe (Drahtkörper, nach den Kanten).
@vertex
fn vs_depth_reset(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    let x = f32((index << 1u) & 2u) * 2.0 - 1.0;
    let y = f32(index & 2u) * 2.0 - 1.0;
    return vec4<f32>(x, y, 1.0, 1.0);
}

@fragment
fn fs_depth_reset() -> @location(0) vec4<f32> {
    return vec4<f32>(0.0);
}
