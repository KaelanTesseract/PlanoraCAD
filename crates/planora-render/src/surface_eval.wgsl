// Exakte Flächenauswertung für die Zebra-Analyse (Spec Zebra, Plan Task 5). Wird dem
// Analyse-Shader und den Compute-Proben vorangestellt; Gruppe 1, Bindungen 1–3. Analytische
// Flächen wie `Surface::point`/`Surface::normal` im Kernel, NURBS rational über Basis und erste
// Ableitung (Piegl/Tiller A2.2). Rechnung relativ zu `origin` der Flächenzeile (f32).

const FACE_PLANE: u32 = 0u;
const FACE_CYLINDER: u32 = 1u;
const FACE_CONE: u32 = 2u;
const FACE_SPHERE: u32 = 3u;
const FACE_TORUS: u32 = 4u;
const FACE_NURBS: u32 = 5u;
const FACE_MESH: u32 = 6u;

// Entartet: |S_u × S_v| ≤ DEGENERATE_SIN · |S_u| · |S_v| (wie `analysis::DEGENERATE_SIN`).
const DEGENERATE_SIN: f32 = 0.000001;
// Pol einer NURBS-Fläche: eine Tangente, die über den ganzen Parameterbereich hochgerechnet
// unter POLE_TANGENT_RATIO · örtliche Größe der Steuerpunkte bleibt, ist Rundungsrauschen
// (wie `analysis::POLE_TANGENT_RATIO`, Gegenstück zum Pol-Test im Kernel).
const POLE_TANGENT_RATIO: f32 = 0.0001;
// Spielraum des Newton-Schritts um den uv-Bereich der Fläche (wie `analysis::UV_MARGIN`).
const UV_MARGIN: f32 = 0.001;
// Newton-Schritte je Pixel (wie `analysis::NEWTON_STEPS`).
const NEWTON_STEPS: u32 = 2u;
// Höchster NURBS-Grad je Richtung (wie `analysis::MAX_GPU_DEGREE`); Felder unten haben 8 Plätze.
const MAX_GPU_DEGREE: u32 = 7u;

const PERIODIC_U: u32 = 1u;
const PERIODIC_V: u32 = 2u;

// Eine Zeile der Flächentabelle, Byte für Byte wie `analysis::GpuFace` (128 Byte).
struct GpuFace {
    kind: u32,
    sign: f32,
    a: f32,
    b: f32,
    origin: vec4<f32>,
    x: vec4<f32>,
    y: vec4<f32>,
    z: vec4<f32>,
    uv_min: vec2<f32>,
    uv_max: vec2<f32>,
    // Steuerpunkt-Offset, Knoten-u-Offset, Knoten-v-Offset, Bits (1 = periodisch u, 2 = v).
    nurbs: vec4<u32>,
    // grad_u, grad_v, nu, nv.
    nurbs_dims: vec4<u32>,
}

@group(1) @binding(1) var<storage, read> faces: array<GpuFace>;
// Homogene Steuerpunkte [w·(P − origin), w], Index i·nv + j.
@group(1) @binding(2) var<storage, read> controls: array<vec4<f32>>;
// Knoten je Richtung, um den ersten Knoten verschoben.
@group(1) @binding(3) var<storage, read> knots: array<f32>;

// Punkt (relativ zu `origin`) und erste Ableitungen nach u und v.
struct SurfEval {
    p: vec3<f32>,
    su: vec3<f32>,
    sv: vec3<f32>,
}

fn finite(x: f32) -> bool {
    return x == x && abs(x) < 3.0e38;
}

fn finite2(v: vec2<f32>) -> bool {
    return finite(v.x) && finite(v.y);
}

fn finite3(v: vec3<f32>) -> bool {
    return finite(v.x) && finite(v.y) && finite(v.z);
}

// Richtung in der Grundebene des Rahmens unter dem Winkel u und ihre Ableitung nach u.
fn radial(f: GpuFace, u: f32) -> vec3<f32> {
    return f.x.xyz * cos(u) + f.y.xyz * sin(u);
}

fn radial_du(f: GpuFace, u: f32) -> vec3<f32> {
    return f.y.xyz * cos(u) - f.x.xyz * sin(u);
}

// Parameter einer NURBS-Richtung in den Bereich [lo, hi]: geschlossene Richtungen falten
// (wie `NurbsSurfaceData::wrap`), sonst klemmen (wie die Spannensuche im Kernel).
fn fold_param(t: f32, lo: f32, hi: f32, periodic: bool) -> f32 {
    if !finite(t) {
        return lo;
    }
    var s = t;
    if periodic && (s < lo || s > hi) {
        let w = hi - lo;
        s = lo + (s - lo) - floor((s - lo) / w) * w;
    }
    return clamp(s, lo, hi);
}

// Spanne `span` mit knots[off + span] ≤ t < knots[off + span + 1], p ≤ span < n
// (Binärsuche über knots[off + p .. off + n]); am Bereichsende die letzte Spanne.
fn find_span(off: u32, p: u32, n: u32, t: f32) -> u32 {
    if t >= knots[off + n] {
        return n - 1u;
    }
    var lo = p;
    var hi = n;
    while hi - lo > 1u {
        let mid = (lo + hi) / 2u;
        if t < knots[off + mid] {
            hi = mid;
        } else {
            lo = mid;
        }
    }
    return lo;
}

struct Basis {
    n: array<f32, 8>,
    d: array<f32, 8>,
}

// Piegl/Tiller A2.2; vor dem letzten Schritt (j == p) die Werte vom Grad p−1 sichern.
fn basis_d1(off: u32, span: u32, p: u32, t: f32) -> Basis {
    var b: Basis;
    var left: array<f32, 8>;
    var right: array<f32, 8>;
    var lower: array<f32, 8>;
    b.n[0] = 1.0;
    for (var j = 1u; j <= p; j++) {
        if j == p {
            for (var k = 0u; k < p; k++) {
                lower[k] = b.n[k];
            }
        }
        left[j] = t - knots[off + span + 1u - j];
        right[j] = knots[off + span + j] - t;
        var saved = 0.0;
        for (var r = 0u; r < j; r++) {
            let tmp = b.n[r] / (right[r + 1u] + left[j - r]);
            b.n[r] = saved + right[r + 1u] * tmp;
            saved = left[j - r] * tmp;
        }
        b.n[j] = saved;
    }
    // N'_{i,p} = p·(N_{i,p−1}/(k_{i+p}−k_i) − N_{i+1,p−1}/(k_{i+p+1}−k_{i+1})), i = span−p+r,
    // lower[k] = N_{span−p+1+k, p−1}; Nenner 0 → Term 0; p == 0 → d = 0.
    for (var r = 0u; r <= p; r++) {
        let i = off + span - p + r;
        var d = 0.0;
        if r >= 1u {
            let den = knots[i + p] - knots[i];
            if den != 0.0 {
                d += lower[r - 1u] / den;
            }
        }
        if r < p {
            let den = knots[i + p + 1u] - knots[i + 1u];
            if den != 0.0 {
                d -= lower[r] / den;
            }
        }
        b.d[r] = f32(p) * d;
    }
    return b;
}

// Auswertung einer NURBS-Zeile samt Größen für den Pol-Test: `scale` = größtes Maß aus der
// Diagonale des Hüllquaders der wirkenden Steuerpunkte und ihrem größten Koordinatenbetrag
// (relativ zu `origin`), `width` = Breite des Parameterbereichs je Richtung.
struct NurbsEval {
    e: SurfEval,
    scale: f32,
    width: vec2<f32>,
}

// Rationale NURBS-Fläche: A = Σ Nu·Nv·Pw, A_u = Σ dNu·Nv·Pw, A_v = Σ Nu·dNv·Pw;
// S = A.xyz/A.w, S_u = (A_u.xyz − A_u.w·S)/A.w, S_v = (A_v.xyz − A_v.w·S)/A.w.
fn nurbs_eval(f: GpuFace, uv: vec2<f32>) -> NurbsEval {
    let p = min(f.nurbs_dims.x, MAX_GPU_DEGREE);
    let q = min(f.nurbs_dims.y, MAX_GPU_DEGREE);
    let nu = f.nurbs_dims.z;
    let nv = f.nurbs_dims.w;
    let ku = f.nurbs.y;
    let kv = f.nurbs.z;
    let u0 = knots[ku + p];
    let u1 = knots[ku + nu];
    let v0 = knots[kv + q];
    let v1 = knots[kv + nv];
    let u = fold_param(uv.x, u0, u1, (f.nurbs.w & PERIODIC_U) != 0u);
    let v = fold_param(uv.y, v0, v1, (f.nurbs.w & PERIODIC_V) != 0u);
    let su = find_span(ku, p, nu, u);
    let sv = find_span(kv, q, nv, v);
    let bu = basis_d1(ku, su, p, u);
    let bv = basis_d1(kv, sv, q, v);
    var a = vec4<f32>(0.0);
    var au = vec4<f32>(0.0);
    var av = vec4<f32>(0.0);
    var lo = vec3<f32>(3.0e38);
    var hi = vec3<f32>(-3.0e38);
    for (var r = 0u; r <= p; r++) {
        let row = f.nurbs.x + (su - p + r) * nv + (sv - q);
        for (var s = 0u; s <= q; s++) {
            let c = controls[row + s];
            a += (bu.n[r] * bv.n[s]) * c;
            au += (bu.d[r] * bv.n[s]) * c;
            av += (bu.n[r] * bv.d[s]) * c;
            let point = c.xyz / c.w;
            lo = min(lo, point);
            hi = max(hi, point);
        }
    }
    var res: NurbsEval;
    res.e.p = a.xyz / a.w;
    res.e.su = (au.xyz - au.w * res.e.p) / a.w;
    res.e.sv = (av.xyz - av.w * res.e.p) / a.w;
    let far = max(abs(lo), abs(hi));
    res.scale = max(length(hi - lo), max(far.x, max(far.y, far.z)));
    res.width = vec2<f32>(u1 - u0, v1 - v0);
    return res;
}

// Punkt relativ zu `origin` und Ableitungen der Fläche bei `uv` (bei NURBS verschobene
// Parameter). Netzzeilen haben keine Fläche: alles 0.
fn surf_eval(f: GpuFace, uv: vec2<f32>) -> SurfEval {
    var e: SurfEval;
    let u = uv.x;
    let v = uv.y;
    switch f.kind {
        case FACE_PLANE: {
            e.p = f.x.xyz * u + f.y.xyz * v;
            e.su = f.x.xyz;
            e.sv = f.y.xyz;
        }
        case FACE_CYLINDER: {
            e.p = radial(f, u) * f.a + f.z.xyz * v;
            e.su = radial_du(f, u) * f.a;
            e.sv = f.z.xyz;
        }
        case FACE_CONE: {
            let r = f.a + f.b * v;
            e.p = radial(f, u) * r + f.z.xyz * v;
            e.su = radial_du(f, u) * r;
            e.sv = radial(f, u) * f.b + f.z.xyz;
        }
        case FACE_SPHERE: {
            let ru = radial(f, u);
            e.p = (ru * cos(v) + f.z.xyz * sin(v)) * f.a;
            e.su = radial_du(f, u) * (cos(v) * f.a);
            e.sv = (f.z.xyz * cos(v) - ru * sin(v)) * f.a;
        }
        case FACE_TORUS: {
            let ru = radial(f, u);
            e.p = ru * (f.a + f.b * cos(v)) + f.z.xyz * (f.b * sin(v));
            e.su = radial_du(f, u) * (f.a + f.b * cos(v));
            e.sv = (f.z.xyz * cos(v) - ru * sin(v)) * f.b;
        }
        case FACE_NURBS: {
            e = nurbs_eval(f, uv).e;
        }
        default: {}
    }
    return e;
}

// Ein Newton-Schritt zum nächsten Flächenpunkt von `world`; außerhalb des erweiterten
// uv-Bereichs oder bei entarteter Ableitung bleibt `uv`.
fn newton_uv(f: GpuFace, uv: vec2<f32>, world: vec3<f32>) -> vec2<f32> {
    let e = surf_eval(f, uv);
    let d = (world - f.origin.xyz) - e.p;
    let a = dot(e.su, e.su);
    let b = dot(e.su, e.sv);
    let c = dot(e.sv, e.sv);
    let det = a * c - b * b;
    let r = vec2<f32>(dot(e.su, d), dot(e.sv, d));
    let next = uv + vec2<f32>(c * r.x - b * r.y, a * r.y - b * r.x) / det;
    let span = f.uv_max - f.uv_min;
    let lo = f.uv_min - UV_MARGIN * span;
    let hi = f.uv_max + UV_MARGIN * span;
    if !(det > 0.0) || !finite2(next) || any(next < lo) || any(next > hi) {
        return uv;
    }
    return next;
}

// Natürliche Einheitsnormale der Zeile `f` bei `uv` mal `sign`; Rückfall bei Netzzeilen,
// entarteten oder nicht endlichen Normalen.
fn normal_of(f: GpuFace, uv: vec2<f32>, fallback: vec3<f32>) -> vec3<f32> {
    let u = uv.x;
    let v = uv.y;
    var n: vec3<f32>;
    switch f.kind {
        case FACE_PLANE: {
            n = f.z.xyz;
        }
        case FACE_CYLINDER: {
            n = radial(f, u);
        }
        case FACE_CONE: {
            n = (radial(f, u) - f.z.xyz * f.b) / sqrt(1.0 + f.b * f.b);
        }
        case FACE_SPHERE, FACE_TORUS: {
            n = radial(f, u) * cos(v) + f.z.xyz * sin(v);
        }
        case FACE_NURBS: {
            if f.nurbs_dims.x > MAX_GPU_DEGREE || f.nurbs_dims.y > MAX_GPU_DEGREE {
                return normalize(fallback);
            }
            let ne = nurbs_eval(f, uv);
            let e = ne.e;
            // Pol: eine Tangente im Rundungsrauschen (f32 rauscht dort in beliebiger Richtung,
            // der Winkeltest allein fängt das nicht).
            let reach = min(length(e.su) * ne.width.x, length(e.sv) * ne.width.y);
            if !(reach >= POLE_TANGENT_RATIO * ne.scale) {
                return normalize(fallback);
            }
            let c = cross(e.su, e.sv);
            let len = length(c);
            if !(len > DEGENERATE_SIN * length(e.su) * length(e.sv)) {
                return normalize(fallback);
            }
            n = c / len;
        }
        default: {
            return normalize(fallback);
        }
    }
    n = normalize(n);
    if !finite3(n) {
        return normalize(fallback);
    }
    return n * f.sign;
}

// Normale der Fläche `face` bei `uv` (ohne Newton-Schritt), mal `sign`, ohne Drehung zum
// Betrachter.
fn face_normal_raw(face: u32, uv: vec2<f32>, fallback: vec3<f32>) -> vec3<f32> {
    if face >= arrayLength(&faces) {
        return normalize(fallback);
    }
    return normal_of(faces[face], uv, fallback);
}

// Normale der Fläche `face` am Flächenpunkt nächst `world`: NEWTON_STEPS Newton-Schritte ab
// dem interpolierten `uv` (jeder mit den Schutzregeln von `newton_uv`), dann wie
// `face_normal_raw`. Ebenen und Netzzeilen ohne Newton.
fn face_normal(face: u32, uv: vec2<f32>, world: vec3<f32>, fallback: vec3<f32>) -> vec3<f32> {
    if face >= arrayLength(&faces) {
        return normalize(fallback);
    }
    let f = faces[face];
    if f.kind == FACE_PLANE || f.kind > FACE_NURBS {
        return normal_of(f, uv, fallback);
    }
    var t = uv;
    for (var i = 0u; i < NEWTON_STEPS; i++) {
        t = newton_uv(f, t, world);
    }
    return normal_of(f, t, fallback);
}
