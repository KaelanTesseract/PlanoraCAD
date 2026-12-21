// Weltstriche mit Breite (TP 10 Nacharbeit, N8): Eine Instanz ist eine Strecke in Weltkoordinaten,
// `vs_world_stroke` spannt daraus sechs Ecken (zwei Dreiecke) in Bildschirmbreite auf. Spiegel von
// `expand_cpu` in world_stroke.rs; Breite, Tiefenversatz und Kantenglättung wie der CPU-Weg
// (stroke.rs, stroke.wgsl).

// Muss zu STROKE_FEATHER_PX in stroke.rs passen.
const STROKE_FEATHER_PX: f32 = 0.5;
// Muss zu W_EPSILON in stroke.rs passen.
const W_EPSILON: f32 = 0.0001;
// Muss zu WORLD_CUT_EPS (= SLICE_EPS) in world_stroke.rs passen.
const WORLD_CUT_EPS: f32 = 0.001;
// Muss zu SEGMENT_KEEP_CUT in world_stroke.rs passen.
const SEGMENT_KEEP_CUT: u32 = 1u;
// Muss zu SEGMENT_CUT_BY_A in world_stroke.rs passen.
const SEGMENT_CUT_BY_A: u32 = 2u;

struct WorldUniform {
    view_proj: mat4x4<f32>,
    // Wie section_plane (stroke.rs): [n, -n·o - SLICE_EPS]. Die Seite mit
    // n·p + d > WORLD_CUT_EPS wird verworfen.
    cut: vec4<f32>,
    size_px: vec2<f32>,
    pixels_per_point: f32,
    depth_bias: f32,
    // Parallelprojektion: linearer Versatz in NDC-Tiefe; < 0 = perspektivisch.
    ortho_bias: f32,
    _pad0: f32,
    _pad1: f32,
    _pad2: f32,
};

@group(0) @binding(0) var<uniform> u: WorldUniform;

struct SegmentIn {
    @location(0) a: vec3<f32>,
    @location(1) b: vec3<f32>,
    @location(2) color: vec4<f32>,
    @location(3) width_pt: f32,
    @location(4) flags: u32,
};

struct WorldOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) color: vec4<f32>,
    // Quer zur Linie -1...1 (Rand des Saums); im Bild linear, nicht perspektivisch.
    @location(1) @interpolate(linear) edge: f32,
    @location(2) world: vec3<f32>,
    @location(3) @interpolate(flat) flags: u32,
};

// Abstand von der Beschneidungsebene: 0 = w >= epsilon, 1 = Nahebene (z >= 0).
fn plane_distance(c: vec4<f32>, plane: i32) -> f32 {
    if plane == 0 {
        return c.w - W_EPSILON;
    }
    return c.z;
}

// Wie `clip_segment` in stroke.rs; die Weltpunkte laufen mit, damit die Schnittebene am
// gekürzten Ende stimmt. Ergebnis false = ganz außerhalb.
fn clip_segment(
    ca: ptr<function, vec4<f32>>,
    cb: ptr<function, vec4<f32>>,
    wa: ptr<function, vec3<f32>>,
    wb: ptr<function, vec3<f32>>,
) -> bool {
    for (var plane = 0; plane < 2; plane++) {
        let da = plane_distance(*ca, plane);
        let db = plane_distance(*cb, plane);
        if da < 0.0 && db < 0.0 {
            return false;
        }
        if da < 0.0 {
            let t = da / (da - db);
            *ca = *ca + (*cb - *ca) * t;
            *wa = *wa + (*wb - *wa) * t;
        } else if db < 0.0 {
            let t = da / (da - db);
            *cb = *ca + (*cb - *ca) * t;
            *wb = *wa + (*wb - *wa) * t;
        }
    }
    return true;
}

// Tiefe nach Verschiebung um depth_bias * w zur Kamera (wie `biased_depth` in stroke.rs).
fn biased_depth(d: f32) -> f32 {
    if u.ortho_bias >= 0.0 {
        return d - u.ortho_bias;
    }
    let k = u.depth_bias;
    if k == 0.0 {
        return d;
    }
    return d - k / (1.0 - k) * max(1.0 - d, 0.0);
}

@vertex
fn vs_world_stroke(@builtin(vertex_index) index: u32, seg: SegmentIn) -> WorldOut {
    var out: WorldOut;
    out.color = seg.color;
    out.edge = 0.0;
    out.world = seg.a;
    out.flags = seg.flags;
    // Leeres Dreieck, falls nichts zu zeichnen ist (alle Ecken am selben Punkt außerhalb).
    out.clip = vec4<f32>(2.0, 2.0, 2.0, 1.0);

    // Kammzahn mit Fuß `a` auf der weggeschnittenen Seite: ganz weg (sonst bleibt er ganz).
    if (seg.flags & SEGMENT_CUT_BY_A) != 0u && dot(u.cut.xyz, seg.a) + u.cut.w > WORLD_CUT_EPS {
        return out;
    }

    var ca = u.view_proj * vec4<f32>(seg.a, 1.0);
    var cb = u.view_proj * vec4<f32>(seg.b, 1.0);
    var wa = seg.a;
    var wb = seg.b;
    if !clip_segment(&ca, &cb, &wa, &wb) {
        return out;
    }
    let half_size = u.size_px * 0.5;
    let na = ca.xyz / ca.w;
    let nb = cb.xyz / cb.w;
    let pa = na.xy * half_size;
    let pb = nb.xy * half_size;
    let delta = pb - pa;
    if length(delta) == 0.0 {
        return out;
    }
    let dir = normalize(delta);

    // Ecken wie im CPU-Weg: a_hi, a_lo, b_hi, b_hi, a_lo, b_lo.
    var at_b = array<bool, 6>(false, false, true, true, false, true);
    var side = array<f32, 6>(1.0, -1.0, 1.0, 1.0, -1.0, -1.0);
    let use_b = at_b[index];
    let s = side[index];

    let width_px = seg.width_pt * u.pixels_per_point;
    let half_width = width_px * 0.5;
    let normal = vec2<f32>(-dir.y, dir.x) * (half_width + STROKE_FEATHER_PX);
    // Längs um die halbe Linienbreite verlängert (eckiger Abschluss statt Verbindungsstücken).
    var p = pa - dir * half_width;
    var depth = biased_depth(na.z);
    var w = ca.w;
    var world = wa;
    if use_b {
        p = pb + dir * half_width;
        depth = biased_depth(nb.z);
        w = cb.w;
        world = wb;
    }
    p = p + normal * s;
    let ndc = p / half_size;
    out.clip = vec4<f32>(ndc * w, depth * w, w);
    out.edge = s;
    out.world = world;
    return out;
}

@fragment
fn fs_world_stroke(input: WorldOut) -> @location(0) vec4<f32> {
    // Wie `fs_stroke` (Kantenglättung über `edge`); die Ableitungen vor dem Verwerfen.
    let g = max(length(vec2<f32>(dpdx(input.edge), dpdy(input.edge))), 0.0001);
    let a = clamp((1.0 - abs(input.edge)) / g, 0.0, 1.0);
    if (input.flags & SEGMENT_KEEP_CUT) == 0u
        && dot(u.cut.xyz, input.world) + u.cut.w > WORLD_CUT_EPS {
        discard;
    }
    return vec4<f32>(input.color.rgb, input.color.a * a);
}
