// Exakte Flächenauswertung für die Analyse (Zebra: Normale, Krümmung: Hauptkrümmungen). Wird
// dem Analyse-Shader und den Compute-Proben vorangestellt (hinter `analysis_params.wgsl`, das
// `CurvEval` liefert); Gruppe 1, Bindungen 1–3. Analytische Flächen wie `Surface::point`,
// `Surface::normal` und `Surface::curvature` im Kernel, NURBS rational über Basis und Ableitungen
// bis zur zweiten Ordnung (Piegl/Tiller A2.3). Rechnung relativ zu `origin` der Flächenzeile
// (f32).

const FACE_PLANE: u32 = 0u;
const FACE_CYLINDER: u32 = 1u;
const FACE_CONE: u32 = 2u;
const FACE_SPHERE: u32 = 3u;
const FACE_TORUS: u32 = 4u;
const FACE_NURBS: u32 = 5u;
const FACE_MESH: u32 = 6u;
// `a` einer Netzkörper-Zeile: `uv` der Ecken trägt die diskreten Hauptkrümmungen (k1, k2).
// Gleich `analysis::MESH_VERTEX_CURVATURE`.
const MESH_VERTEX_CURVATURE: f32 = 1.0;

// Entartet: |S_u × S_v| ≤ DEGENERATE_SIN · |S_u| · |S_v| (wie `analysis::DEGENERATE_SIN` und
// `planora_kernel::curvature::DEGENERATE_SIN`, Test `curvature_constants_match_kernel`).
const DEGENERATE_SIN: f32 = 0.000001;
// Pol einer NURBS-Fläche: eine Tangente, die über den ganzen Parameterbereich hochgerechnet
// unter POLE_TANGENT_RATIO · Pol-Maß (`NurbsEval::scale`) bleibt, ist Rundungsrauschen (wie
// `analysis::POLE_TANGENT_RATIO` und der Pol-Test in `planora_kernel::curvature`).
const POLE_TANGENT_RATIO: f32 = 0.0001;
// Kegelspitze: |ρ| ≤ APEX_RATIO · max(|radius|, 1) ist entartet (wie
// `planora_kernel::curvature::APEX_RATIO`).
const APEX_RATIO: f32 = 0.000001;
// Grenzwert-Regel an einem entarteten NURBS-Punkt (Pol, Winkeltest), wie
// `planora_kernel::curvature`: Normale aus den Ableitungen am Pol (in `nurbs_walk`),
// Krümmung um LIMIT_STEP des Wegs zur Flächenmitte verschoben (wie `analysis::LIMIT_STEP` und
// `planora_kernel::curvature::LIMIT_STEP`); scheitert auch das, Netznormale bzw. grau.
const LIMIT_STEP: f32 = 0.01;
// Größter Winkel (rad), um den Grenz-Normalen längs der Pollinie abweichen dürfen (wie
// `analysis::LIMIT_NORMAL_SPREAD` und `planora_kernel::curvature::LIMIT_NORMAL_SPREAD`); darüber
// laufen sie auseinander (Spitze), kein Grenzwert.
const LIMIT_NORMAL_SPREAD: f32 = 0.001;
// Spielraum des Newton-Schritts um den uv-Bereich der Fläche (wie `analysis::UV_MARGIN`).
const UV_MARGIN: f32 = 0.001;
// Newton-Schritte je Pixel (wie `analysis::NEWTON_STEPS`).
const NEWTON_STEPS: u32 = 2u;
// Höchster NURBS-Grad je Richtung (wie `analysis::MAX_GPU_DEGREE`); Felder unten haben 11 Plätze.
const MAX_GPU_DEGREE: u32 = 10u;

const SURFACE_TAU: f32 = 6.283185307179586;

const PERIODIC_U: u32 = 1u;
const PERIODIC_V: u32 = 2u;

// Eine Zeile der Flächentabelle, Byte für Byte wie `analysis::GpuFace`. Sie muss genau 128 Byte
// bleiben: Ein neues Feld kann den llvmpipe-Fehler (siehe `basis_d2`) zurückbringen;
// `analysis_scene.rs` und `analysis_shader.rs` prüfen die Größe.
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

// Richtung der Normalen in der Grundebene: `radial`, bei elliptischen Flächen (`y` um k gestaucht,
// `y.w` = 1/k² − 1, rund 0) mit dem Anteil entlang y mal 1/k statt k.
fn radial_normal(f: GpuFace, u: f32) -> vec3<f32> {
    return f.x.xyz * cos(u) + f.y.xyz * (sin(u) * (1.0 + f.y.w));
}

// Hauptkrümmung quer zur Mantellinie eines elliptischen Zylinders oder Kegels mit der großen
// Halbachse `rho` auf dieser Höhe. Die Fläche ist abwickelbar, die andere ist 0; die Krümmung ist
// darum L·G / (E·G − F²).
fn elliptic_curvature(f: GpuFace, u: f32, rho: f32) -> f32 {
    let s = sin(wrap_angle(u));
    let c = cos(wrap_angle(u));
    let inv = 1.0 + f.y.w;
    let g = 1.0 + f.b * f.b * (c * c + s * s / inv);
    let m = sqrt(c * c + s * s * inv + f.b * f.b);
    return g * inv / (rho * m * m * m);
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

// Basisfunktionen einer Spanne oder ihre Ableitungen (MAX_GPU_DEGREE + 1 Plätze).
alias BasisRow = array<f32, 11>;

// Quotient der Basisrekursion; Nenner 0 (wiederholte Knoten) ergibt 0.
fn knot_div(a: f32, b: f32) -> f32 {
    return select(a / b, 0.0, b == 0.0);
}

// Piegl/Tiller A2.3 bis zur 2. Ableitung (Ableitungen über dem Grad p sind 0). `ndu` hält
// unten die Knotenabstände, oben die Basisfunktionen aller Grade bis p; `a` die Koeffizienten
// der k-ten Ableitung in zwei Zeilen im Wechsel. Ergebnis: `n` die Basisfunktionen der Spanne
// `span`, `d` und `dd` ihre erste und zweite Ableitung.
//
// Drei einzelne Felder statt einer zurückgegebenen Struktur: Eine Struktur aus drei Feldern mit
// 11 Plätzen (132 Byte) rechnet Mesa llvmpipe über OpenGL falsch (NURBS-Normalen bis 2.5e-2 rad
// daneben, Linux-Prüflauf), mit 10 Plätzen (120 Byte) richtig; der erzeugte GLSL-Text
// unterscheidet sich dabei nur in den Feldgrößen. Belegt ist die Grenze nur für diese
// Rückgabestruktur (132 Byte falsch, 120 Byte richtig); für Tabellenzeilen ist sie nicht geprüft.
fn basis_d2(
    off: u32,
    span: u32,
    p: u32,
    t: f32,
    n: ptr<function, BasisRow>,
    d: ptr<function, BasisRow>,
    dd: ptr<function, BasisRow>,
) {
    var ndu: array<array<f32, 11>, 11>;
    var left: array<f32, 11>;
    var right: array<f32, 11>;
    ndu[0][0] = 1.0;
    for (var j = 1u; j <= p; j++) {
        left[j] = t - knots[off + span + 1u - j];
        right[j] = knots[off + span + j] - t;
        var saved = 0.0;
        for (var r = 0u; r < j; r++) {
            ndu[j][r] = right[r + 1u] + left[j - r];
            let tmp = knot_div(ndu[r][j - 1u], ndu[j][r]);
            ndu[r][j] = saved + right[r + 1u] * tmp;
            saved = left[j - r] * tmp;
        }
        ndu[j][j] = saved;
    }
    for (var j = 0u; j <= p; j++) {
        (*n)[j] = ndu[j][p];
    }
    let top = min(p, 2u);
    var a: array<array<f32, 11>, 2>;
    for (var r = 0u; r <= p; r++) {
        var s1 = 0u;
        var s2 = 1u;
        a[0][0] = 1.0;
        for (var k = 1u; k <= top; k++) {
            var dr = 0.0;
            let rk = i32(r) - i32(k);
            let pk = p - k;
            if r >= k {
                a[s2][0] = knot_div(a[s1][0], ndu[pk + 1u][r - k]);
                dr = a[s2][0] * ndu[r - k][pk];
            }
            // j1 = rk ≥ −1 ? 1 : −rk;  j2 = r − 1 ≤ pk ? k − 1 : p − r.
            var j1 = 1u;
            if rk < -1 {
                j1 = u32(-rk);
            }
            var j2 = p - r;
            if r <= pk + 1u {
                j2 = k - 1u;
            }
            for (var j = j1; j <= j2; j++) {
                let i = u32(rk + i32(j));
                a[s2][j] = knot_div(a[s1][j] - a[s1][j - 1u], ndu[pk + 1u][i]);
                dr += a[s2][j] * ndu[i][pk];
            }
            if r <= pk {
                a[s2][k] = knot_div(-a[s1][k - 1u], ndu[pk + 1u][r]);
                dr += a[s2][k] * ndu[r][pk];
            }
            if k == 1u {
                (*d)[r] = dr;
            } else {
                (*dd)[r] = dr;
            }
            let swap = s1;
            s1 = s2;
            s2 = swap;
        }
    }
    // Faktoren p bzw. p·(p − 1).
    let f1 = f32(p);
    let f2 = f32(p) * f32(max(p, 1u) - 1u);
    for (var j = 0u; j <= p; j++) {
        (*d)[j] *= f1;
        (*dd)[j] *= f2;
    }
}

// Auswertung einer NURBS-Zeile samt Größen für den Pol-Test: `scale` = Pol-Maß des Kernels
// (`planora_kernel::curvature::pole_scale`, in `GpuFace::a`), `width` = Breite des
// Parameterbereichs je Richtung.
//
// Warum das Maß des Kernels und nicht das der hier wirkenden Steuerpunkte: Nur mit derselben
// Zahl werten Kernel und GPU dieselben Punkte als Pol (grau gezeichnet hier, gezählt und
// protokolliert über `degenerate_curvature_faces` dort). Das Maß des ganzen Netzes (dazu der
// größte Weltkoordinatenbetrag) ist nie kleiner als das örtliche, die Schwelle also eher
// strenger; das f32-Rauschen am Pol (relativ zu `origin`) bleibt sicher darunter.
struct NurbsEval {
    e: SurfEval,
    scale: f32,
    width: vec2<f32>,
}

// Dazu die zweiten Ableitungen (Punkt relativ zu `origin`).
struct NurbsEval2 {
    n: NurbsEval,
    suu: vec3<f32>,
    suv: vec3<f32>,
    svv: vec3<f32>,
}

// Rationale NURBS-Fläche: A = Σ Nu·Nv·Pw, A_u = Σ dNu·Nv·Pw, A_v = Σ Nu·dNv·Pw (zweite analog);
//   S    = A.xyz/w,                  S_u = (A_u.xyz − w_u·S)/w,  S_v analog,
//   S_uu = (A_uu.xyz − 2·w_u·S_u − w_uu·S)/w,  S_vv analog,
//   S_uv = (A_uv.xyz − w_u·S_v − w_v·S_u − w_uv·S)/w.
// `second == false` lässt die zweiten Ableitungen weg (Normalen der Zebra-Analyse).
fn nurbs_eval_order(f: GpuFace, uv: vec2<f32>, second: bool) -> NurbsEval2 {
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
    var bu_n: BasisRow;
    var bu_d: BasisRow;
    var bu_dd: BasisRow;
    var bv_n: BasisRow;
    var bv_d: BasisRow;
    var bv_dd: BasisRow;
    basis_d2(ku, su, p, u, &bu_n, &bu_d, &bu_dd);
    basis_d2(kv, sv, q, v, &bv_n, &bv_d, &bv_dd);
    var a = vec4<f32>(0.0);
    var au = vec4<f32>(0.0);
    var av = vec4<f32>(0.0);
    var auu = vec4<f32>(0.0);
    var auv = vec4<f32>(0.0);
    var avv = vec4<f32>(0.0);
    for (var r = 0u; r <= p; r++) {
        let row = f.nurbs.x + (su - p + r) * nv + (sv - q);
        for (var s = 0u; s <= q; s++) {
            let c = controls[row + s];
            a += (bu_n[r] * bv_n[s]) * c;
            au += (bu_d[r] * bv_n[s]) * c;
            av += (bu_n[r] * bv_d[s]) * c;
            if second {
                auu += (bu_dd[r] * bv_n[s]) * c;
                auv += (bu_d[r] * bv_d[s]) * c;
                avv += (bu_n[r] * bv_dd[s]) * c;
            }
        }
    }
    var res: NurbsEval2;
    let pt = a.xyz / a.w;
    let tu = (au.xyz - au.w * pt) / a.w;
    let tv = (av.xyz - av.w * pt) / a.w;
    res.n.e.p = pt;
    res.n.e.su = tu;
    res.n.e.sv = tv;
    res.n.scale = f.a;
    res.n.width = vec2<f32>(u1 - u0, v1 - v0);
    if second {
        res.suu = (auu.xyz - 2.0 * au.w * tu - auu.w * pt) / a.w;
        res.svv = (avv.xyz - 2.0 * av.w * tv - avv.w * pt) / a.w;
        res.suv = (auv.xyz - au.w * tv - av.w * tu - auv.w * pt) / a.w;
    }
    return res;
}

// Punkt und erste Ableitungen (dünner Aufruf von `nurbs_eval_order`).
fn nurbs_eval(f: GpuFace, uv: vec2<f32>) -> NurbsEval {
    return nurbs_eval_order(f, uv, false).n;
}

// Punkt, erste und zweite Ableitungen.
fn nurbs_eval2(f: GpuFace, uv: vec2<f32>) -> NurbsEval2 {
    return nurbs_eval_order(f, uv, true);
}

// Punkt relativ zu `origin` und Ableitungen einer analytischen Fläche (Ebene, Zylinder, Kegel,
// Kugel, Torus) bei `uv`. NURBS-Zeilen wertet nur `nurbs_walk` aus, Netzzeilen haben keine
// Fläche: beide hier alles 0.
//
// Warum NURBS nicht hier: Der D3D12-Shaderübersetzer FXC bettet jeden Aufruf ein und gibt jeder
// eingebetteten `basis_d2` eigene Registerfelder (eine Auswertung rund 300 der 4096 Register je
// Shader). Mit einer Auswertung je Aufrufstelle (Newton, Normale, Grenzwert-Regel, Krümmung) lag
// der Analyse-Shader weit darüber, FXC brach ab („compilation aborted unexpectedly“, X4505;
// CI-Lauf 49165227374). Darum hat `nurbs_walk` genau eine Aufrufstelle von `nurbs_eval_order`
// und rechnet die Schritte nacheinander in einer Schleife; die Rechnung ist dieselbe.
// `if`-Ketten statt `switch`: FXC bricht auch bei Schleifen in `switch`-Zweigen ab.
fn surf_eval(f: GpuFace, uv: vec2<f32>) -> SurfEval {
    var e: SurfEval;
    let u = uv.x;
    let v = uv.y;
    if f.kind == FACE_PLANE {
        e.p = f.x.xyz * u + f.y.xyz * v;
        e.su = f.x.xyz;
        e.sv = f.y.xyz;
    } else if f.kind == FACE_CYLINDER {
        e.p = radial(f, u) * f.a + f.z.xyz * v;
        e.su = radial_du(f, u) * f.a;
        e.sv = f.z.xyz;
    } else if f.kind == FACE_CONE {
        let r = f.a + f.b * v;
        e.p = radial(f, u) * r + f.z.xyz * v;
        e.su = radial_du(f, u) * r;
        e.sv = radial(f, u) * f.b + f.z.xyz;
    } else if f.kind == FACE_SPHERE {
        let ru = radial(f, u);
        e.p = (ru * cos(v) + f.z.xyz * sin(v)) * f.a;
        e.su = radial_du(f, u) * (cos(v) * f.a);
        e.sv = (f.z.xyz * cos(v) - ru * sin(v)) * f.a;
    } else if f.kind == FACE_TORUS {
        let ru = radial(f, u);
        e.p = ru * (f.a + f.b * cos(v)) + f.z.xyz * (f.b * sin(v));
        e.su = radial_du(f, u) * (f.a + f.b * cos(v));
        e.sv = (f.z.xyz * cos(v) - ru * sin(v)) * f.b;
    }
    return e;
}

// Ein Newton-Schritt ab `uv` zum nächsten Flächenpunkt von `world`, mit der Auswertung `e` bei
// `uv`; außerhalb des erweiterten uv-Bereichs oder bei entarteter Ableitung bleibt `uv`.
fn newton_from(f: GpuFace, uv: vec2<f32>, world: vec3<f32>, e: SurfEval) -> vec2<f32> {
    let d = (world - f.origin.xyz) - e.p;
    var a = dot(e.su, e.su);
    var b = dot(e.su, e.sv);
    if f.y.w > 0.0 {
        // Elliptisch: Am flachen Ende ist die Krümmung groß gegen die Sehnenhöhe, erst mit den
        // zweiten Ableitungen (S_uu, S_uv) reichen NEWTON_STEPS Schritte.
        a += (f.a + f.b * uv.y) * dot(radial(f, uv.x), d);
        b -= f.b * dot(radial_du(f, uv.x), d);
    }
    let c = dot(e.sv, e.sv);
    let det = a * c - b * b;
    let r = vec2<f32>(dot(e.su, d), dot(e.sv, d));
    var next = uv + vec2<f32>(c * r.x - b * r.y, a * r.y - b * r.x) / det;
    let span = f.uv_max - f.uv_min;
    let lo = f.uv_min - UV_MARGIN * span;
    let hi = f.uv_max + UV_MARGIN * span;
    if f.y.w > 0.0 && f.kind == FACE_CONE && finite2(next) {
        // Am flachen Ende eines elliptischen Kegels wandert der Fußpunkt über den Rand hinaus; die
        // Normale hängt nur an u, darum bleibt dieser Schritt.
        next.y = clamp(next.y, lo.y, hi.y);
    }
    if !(det > 0.0) || !finite2(next) || any(next < lo) || any(next > hi) {
        return uv;
    }
    return next;
}

// Ein Newton-Schritt einer analytischen Fläche (`surf_eval`).
fn newton_uv(f: GpuFace, uv: vec2<f32>, world: vec3<f32>) -> vec2<f32> {
    return newton_from(f, uv, world, surf_eval(f, uv));
}

// Welche Tangente am entarteten Punkt zusammenfällt (wie `collapsed_u` in
// `planora_kernel::curvature`): 1 = `S_u` (Pol bei festem v), 2 = `S_v`, 0 = keine (parallele,
// endliche Tangenten).
fn nurbs_collapsed(ne: NurbsEval) -> u32 {
    let lim = POLE_TANGENT_RATIO * ne.scale;
    let ru = length(ne.e.su) * ne.width.x;
    let rv = length(ne.e.sv) * ne.width.y;
    if ru < lim && (!(rv < lim) || ru <= rv) {
        return 1u;
    }
    if rv < lim {
        return 2u;
    }
    return 0u;
}

// Stelle der Grenzwert-Regel: um LIMIT_STEP des Wegs zur Mitte des uv-Bereichs der Zeile
// verschoben, und zwar wie der Ring des Kernels nur in der entarteten Richtung (`collapsed` 1:
// nur v, 2: nur u). Ohne zusammengefallene Tangente beide Richtungen; der Kernel mittelt dort
// über einen kleinen Kreis um den Punkt (bewusste Abweichung, eine Auswertung je Pixel).
fn limit_uv(f: GpuFace, uv: vec2<f32>, collapsed: u32) -> vec2<f32> {
    let center = 0.5 * (f.uv_min + f.uv_max);
    let shifted = uv + (center - uv) * LIMIT_STEP;
    if collapsed == 1u {
        return vec2<f32>(uv.x, shifted.y);
    }
    if collapsed == 2u {
        return vec2<f32>(shifted.x, uv.y);
    }
    return shifted;
}

// Natürliche Einheitsnormale einer NURBS-Zeile aus ihrer Auswertung `ne` als (n, 1);
// (0, 0, 0, 0) an einem entarteten Punkt. Pol: eine Tangente im Rundungsrauschen (f32 rauscht
// dort in beliebiger Richtung, der Winkeltest allein fängt das nicht).
fn nurbs_normal_from(ne: NurbsEval) -> vec4<f32> {
    let e = ne.e;
    let reach = min(length(e.su) * ne.width.x, length(e.sv) * ne.width.y);
    if !(reach >= POLE_TANGENT_RATIO * ne.scale) {
        return vec4<f32>(0.0);
    }
    let c = cross(e.su, e.sv);
    let len = length(c);
    if !(len > DEGENERATE_SIN * length(e.su) * length(e.sv)) {
        return vec4<f32>(0.0);
    }
    return vec4<f32>(c / len, 1.0);
}

// Normale `±(S_uv × S_v)` (bzw. `±(S_u × S_uv)`) einer Ecke `uv` der Pollinie aus der Auswertung
// `ne` bei `uv`, Vorzeichen zur Flächenmitte; (0, 0, 0) ohne Richtung.
fn pole_line_from(f: GpuFace, uv: vec2<f32>, collapsed: u32, ne: NurbsEval2) -> vec3<f32> {
    let center = 0.5 * (f.uv_min + f.uv_max);
    var c: vec3<f32>;
    if collapsed == 1u {
        c = cross(ne.suv, ne.n.e.sv) * select(-1.0, 1.0, center.y >= uv.y);
    } else {
        c = cross(ne.n.e.su, ne.suv) * select(-1.0, 1.0, center.x >= uv.x);
    }
    let len = length(c);
    if !(len > 0.0) || !finite3(c / len) {
        return vec3<f32>(0.0);
    }
    return c / len;
}

// Zweiter Punkt der Pollinie zu `uv`: halbe Spanne weiter in der nicht entarteten Richtung, in
// den uv-Bereich gefaltet.
fn pole_other(f: GpuFace, uv: vec2<f32>, collapsed: u32) -> vec2<f32> {
    let k = select(1u, 0u, collapsed == 1u);
    let lo = f.uv_min[k];
    let span = f.uv_max[k] - lo;
    var other = uv;
    if span > 0.0 {
        // Komponente über `select` statt `other[k] = …`: FXC kann einen Vektor nicht mit
        // laufzeitabhängigem Index beschreiben (X3500, „not natively addressable“).
        let moved = lo + fract((uv[k] - lo) / span + 0.5) * span;
        other = select(vec2<f32>(uv.x, moved), vec2<f32>(moved, uv.y), k == 0u);
    }
    return other;
}

// Krümmung einer NURBS-Zeile aus ihrer Auswertung `ne` (mit zweiten Ableitungen); Pol- und
// Winkeltest wie `nurbs_normal_from`, dann ungültig.
fn nurbs_curvature_from(f: GpuFace, ne: NurbsEval2) -> CurvEval {
    let e = ne.n.e;
    let reach = min(length(e.su) * ne.n.width.x, length(e.sv) * ne.n.width.y);
    if !(reach >= POLE_TANGENT_RATIO * ne.n.scale) {
        return curv_invalid();
    }
    let c = cross(e.su, e.sv);
    let len = length(c);
    if !(len > DEGENERATE_SIN * length(e.su) * length(e.sv)) {
        return curv_invalid();
    }
    let n = c / len;
    let fe = dot(e.su, e.su);
    let ff = dot(e.su, e.sv);
    let fg = dot(e.sv, e.sv);
    let fl = -dot(ne.suu, n);
    let fm = -dot(ne.suv, n);
    let fn2 = -dot(ne.svv, n);
    // EG − F² = |S_u × S_v|², so ohne Auslöschung in f32.
    let det = len * len;
    let a11 = (fl * fg - fm * ff) / det;
    let a12 = (fm * fg - fn2 * ff) / det;
    let a21 = (fm * fe - fl * ff) / det;
    let a22 = (fn2 * fe - fm * ff) / det;
    let h = 0.5 * (a11 + a22);
    let half_diff = 0.5 * (a11 - a22);
    let s = sqrt(max(half_diff * half_diff + a12 * a21, 0.0));
    return curv_result(h + s, h - s, f.sign);
}

// Ergebnis von `nurbs_walk`: Normale als (n, 1) bzw. (0, 0, 0, 0), oder die Krümmung.
struct NurbsWalk {
    normal: vec4<f32>,
    curv: CurvEval,
}

// Schritte von `nurbs_walk`; jeder wertet die Zeile genau einmal aus.
const WALK_NEWTON: u32 = 0u;
const WALK_POINT: u32 = 1u;
const WALK_LIMIT: u32 = 2u;
const WALK_POLE_1: u32 = 3u;
const WALK_POLE_2: u32 = 4u;
const WALK_CURV_LIMIT: u32 = 5u;

// Normale (`curvature == false`) bzw. Krümmung einer NURBS-Zeile: erst `steps` Newton-Schritte
// ab `uv` zum Flächenpunkt nächst `world` (Schutzregeln von `newton_from`), dann am Punkt `t`:
//
// - Normale: die natürliche Normale bei `t`; ist der Punkt entartet, die Grenz-Normale. Fällt
//   `S_u` zusammen (Pol bei festem v), ist `S_u(u, v + t) ≈ t · S_uv`, die Normale also
//   `±(S_uv × S_v)` mit dem Vorzeichen der Richtung zur Flächenmitte (entsprechend für `S_v`);
//   dieselbe Regel wie `planora_kernel::curvature::limit_normal`. Wie dort muss sie längs der
//   Pollinie übereinstimmen: geprüft bei `t` und um die halbe Spanne versetzt (`pole_other`; die
//   CPU prüft einen Ring aus 8 Punkten); weichen beide um mehr als LIMIT_NORMAL_SPREAD ab
//   (Spitze eines NURBS-Kegels), gibt es keinen Grenzwert. Ohne zusammengefallene Tangente
//   (parallele Tangenten): Normale an `limit_uv`.
// - Krümmung: die Krümmung bei `t`; ist der Punkt entartet, nur wenn es eine Grenz-Normale gibt
//   (an einer Spitze bleibt sie ungültig, wie im Kernel), die Krümmung an `limit_uv`.
//
// Eine Schleife mit genau einer Auswertung (`nurbs_eval_order`) je Durchlauf, siehe `surf_eval`.
// Die erste Ordnung einer Auswertung mit zweiten Ableitungen ist dieselbe Rechnung wie ohne.
fn nurbs_walk(f: GpuFace, uv: vec2<f32>, world: vec3<f32>, steps: u32, curvature: bool) -> NurbsWalk {
    var out: NurbsWalk;
    out.normal = vec4<f32>(0.0);
    out.curv = curv_invalid();
    var stage = WALK_POINT;
    if steps > 0u {
        stage = WALK_NEWTON;
    }
    var done_steps = 0u;
    var t = uv;
    var collapsed = 0u;
    var other = uv;
    var n1 = vec3<f32>(0.0);
    loop {
        var at = t;
        var second = false;
        if stage == WALK_POINT {
            second = curvature;
        } else if stage == WALK_LIMIT {
            at = limit_uv(f, t, 0u);
        } else if stage == WALK_POLE_1 {
            second = true;
        } else if stage == WALK_POLE_2 {
            at = other;
            second = true;
        } else if stage == WALK_CURV_LIMIT {
            at = limit_uv(f, t, collapsed);
            second = true;
        }
        let ne = nurbs_eval_order(f, at, second);
        if stage == WALK_NEWTON {
            t = newton_from(f, t, world, ne.n.e);
            done_steps += 1u;
            if done_steps >= steps {
                stage = WALK_POINT;
            }
            continue;
        }
        if stage == WALK_POINT {
            if curvature {
                let c = nurbs_curvature_from(f, ne);
                if c.valid {
                    out.curv = c;
                    break;
                }
            } else {
                let r = nurbs_normal_from(ne.n);
                if r.w >= 0.5 {
                    out.normal = r;
                    break;
                }
            }
            // Entartet: Grenzwert-Regel.
            collapsed = nurbs_collapsed(ne.n);
            if collapsed == 0u {
                stage = WALK_LIMIT;
            } else {
                other = pole_other(f, t, collapsed);
                stage = WALK_POLE_1;
            }
            continue;
        }
        if stage == WALK_LIMIT {
            let r = nurbs_normal_from(ne.n);
            if !curvature {
                out.normal = r;
                break;
            }
            if r.w < 0.5 {
                break;
            }
            stage = WALK_CURV_LIMIT;
            continue;
        }
        if stage == WALK_POLE_1 {
            n1 = pole_line_from(f, t, collapsed, ne);
            stage = WALK_POLE_2;
            continue;
        }
        if stage == WALK_POLE_2 {
            let n2 = pole_line_from(f, other, collapsed, ne);
            let agree = length(cross(n1, n2)) <= LIMIT_NORMAL_SPREAD && dot(n1, n2) > 0.0;
            if !agree {
                break;
            }
            if !curvature {
                out.normal = vec4<f32>(n1, 1.0);
                break;
            }
            stage = WALK_CURV_LIMIT;
            continue;
        }
        // WALK_CURV_LIMIT
        out.curv = nurbs_curvature_from(f, ne);
        break;
    }
    return out;
}

// Natürliche Einheitsnormale der Zeile `f` mal `sign`, nach `steps` Newton-Schritten ab `uv` zum
// Flächenpunkt nächst `world` (nur NURBS; analytische Flächen bekommen sie vorher über
// `newton_steps`); Rückfall bei Netzzeilen, entarteten oder nicht endlichen Normalen.
fn normal_after(f: GpuFace, uv: vec2<f32>, world: vec3<f32>, steps: u32, fallback: vec3<f32>) -> vec3<f32> {
    let u = uv.x;
    let v = uv.y;
    var n: vec3<f32>;
    if f.kind == FACE_PLANE {
        n = f.z.xyz;
    } else if f.kind == FACE_CYLINDER {
        n = radial_normal(f, u);
    } else if f.kind == FACE_CONE {
        n = (radial_normal(f, u) - f.z.xyz * f.b) / sqrt(1.0 + f.b * f.b);
    } else if f.kind == FACE_SPHERE || f.kind == FACE_TORUS {
        n = radial(f, u) * cos(v) + f.z.xyz * sin(v);
    } else if f.kind == FACE_NURBS {
        if f.nurbs_dims.x > MAX_GPU_DEGREE || f.nurbs_dims.y > MAX_GPU_DEGREE {
            return normalize(fallback);
        }
        // Entartet: Grenzwert-Regel, erst dann Netznormale.
        let r = nurbs_walk(f, uv, world, steps, false).normal;
        if r.w < 0.5 {
            return normalize(fallback);
        }
        n = r.xyz;
    } else {
        return normalize(fallback);
    }
    n = normalize(n);
    if !finite3(n) {
        return normalize(fallback);
    }
    return n * f.sign;
}

// Natürliche Einheitsnormale der Zeile `f` bei `uv` mal `sign` (ohne Newton-Schritt).
fn normal_of(f: GpuFace, uv: vec2<f32>, fallback: vec3<f32>) -> vec3<f32> {
    return normal_after(f, uv, vec3<f32>(0.0), 0u, fallback);
}

// Normale der Fläche `face` bei `uv` (ohne Newton-Schritt), mal `sign`, ohne Drehung zum
// Betrachter.
fn face_normal_raw(face: u32, uv: vec2<f32>, fallback: vec3<f32>) -> vec3<f32> {
    if face >= arrayLength(&faces) {
        return normalize(fallback);
    }
    return normal_of(faces[face], uv, fallback);
}

// NEWTON_STEPS Newton-Schritte einer analytischen Fläche ab `uv` zum Flächenpunkt nächst
// `world`, jeder mit den Schutzregeln von `newton_from` (NURBS: dieselbe Schleife in
// `nurbs_walk`).
fn newton_steps(f: GpuFace, uv: vec2<f32>, world: vec3<f32>) -> vec2<f32> {
    var t = uv;
    for (var i = 0u; i < NEWTON_STEPS; i++) {
        t = newton_uv(f, t, world);
    }
    return t;
}

// Ausgangspunkt der Auswertung bei `face_normal` und `face_curvature`: analytische Flächen nach
// `newton_steps`, NURBS unverändert (ihre Schritte rechnet `nurbs_walk`), Ebenen und Netzzeilen
// ohne Newton.
fn newton_start(f: GpuFace, uv: vec2<f32>, world: vec3<f32>) -> vec2<f32> {
    if f.kind == FACE_PLANE || f.kind >= FACE_NURBS {
        return uv;
    }
    return newton_steps(f, uv, world);
}

// Newton-Schritte, die `nurbs_walk` selbst rechnet: NEWTON_STEPS bei NURBS, sonst keine.
fn walk_steps(f: GpuFace) -> u32 {
    return select(0u, NEWTON_STEPS, f.kind == FACE_NURBS);
}

// Normale der Fläche `face` am Flächenpunkt nächst `world`: NEWTON_STEPS Newton-Schritte ab dem
// interpolierten `uv`, dann wie `face_normal_raw`. Ebenen und Netzzeilen ohne Newton.
fn face_normal(face: u32, uv: vec2<f32>, world: vec3<f32>, fallback: vec3<f32>) -> vec3<f32> {
    if face >= arrayLength(&faces) {
        return normalize(fallback);
    }
    let f = faces[face];
    return normal_after(f, newton_start(f, uv, world), world, walk_steps(f), fallback);
}

// Krümmung (Krümmung Task 5): Formeln wie `planora_kernel::curvature` (Festlegungen des Plans).

// Entartete oder nicht auswertbare Stelle (grau).
fn curv_invalid() -> CurvEval {
    return CurvEval(0.0, 0.0, 0.0, false);
}

// Zwei Hauptkrümmungen bezogen auf die natürliche Normale: nach Größe ordnen, dann `sign`
// anwenden (−1: (k1, k2) → (−k2, −k1), Gauß bleibt). Nicht endlich → ungültig.
fn curv_result(ka: f32, kb: f32, sign: f32) -> CurvEval {
    if !(finite(ka) && finite(kb)) {
        return curv_invalid();
    }
    var k1 = max(ka, kb);
    var k2 = min(ka, kb);
    if sign < 0.0 {
        let t = k1;
        k1 = -k2;
        k2 = -t;
    }
    let g = k1 * k2;
    if !finite(g) {
        return curv_invalid();
    }
    return CurvEval(k1, k2, g, true);
}

// Winkel nach [−π, π]: nur dort sagt WGSL für `cos` 2⁻¹¹ absolut zu (Torus-Netze laufen in v
// über [0, 2π]).
fn wrap_angle(a: f32) -> f32 {
    return a - SURFACE_TAU * round(a / SURFACE_TAU);
}

// Krümmung der Zeile `f`, bezogen auf die nach außen zeigende Normale, nach `steps`
// Newton-Schritten ab `uv` (nur NURBS, wie `normal_after`). Analytisch geschlossen; NURBS aus
// dem Formoperator I⁻¹·II (Eigenwerte wie im Kernel, nicht über H² − K: das löscht sich an
// Nabelpunkten in f32 zu stark aus), Pol- und Winkeltest und Grenzwert-Regel in `nurbs_walk`;
// Kegelspitze wie `APEX_RATIO`, Torus auf der Achse wie `DEGENERATE_SIN`. Netzkörper-Zeilen
// (`a = MESH_VERTEX_CURVATURE`) lesen die interpolierten Eckenwerte aus `uv` (wie das
// Ersatzmodul); andere Netzzeilen (Rückfall über Grenzen) sind ungültig.
fn curvature_after(f: GpuFace, uv: vec2<f32>, world: vec3<f32>, steps: u32) -> CurvEval {
    // `if`-Kette statt `switch` (siehe `surf_eval`).
    if f.kind == FACE_PLANE {
        return curv_result(0.0, 0.0, f.sign);
    }
    if f.kind == FACE_CYLINDER {
        if f.y.w > 0.0 {
            return curv_result(elliptic_curvature(f, uv.x, f.a), 0.0, f.sign);
        }
        return curv_result(1.0 / f.a, 0.0, f.sign);
    }
    if f.kind == FACE_CONE {
        let rho = f.a + f.b * uv.y;
        if !(abs(rho) > APEX_RATIO * max(abs(f.a), 1.0)) {
            return curv_invalid();
        }
        if f.y.w > 0.0 {
            return curv_result(elliptic_curvature(f, uv.x, rho), 0.0, f.sign);
        }
        return curv_result(1.0 / (rho * sqrt(1.0 + f.b * f.b)), 0.0, f.sign);
    }
    if f.kind == FACE_SPHERE {
        return curv_result(1.0 / f.a, 1.0 / f.a, f.sign);
    }
    if f.kind == FACE_TORUS {
        let c = cos(wrap_angle(uv.y));
        let w = f.a + f.b * c;
        // Spindel-/Horntorus auf der Achse: entartet wie die Kegelspitze (wie
        // `planora_kernel::curvature::torus_on_axis`).
        if !(abs(w) > DEGENERATE_SIN * (abs(f.a) + abs(f.b))) {
            return curv_invalid();
        }
        return curv_result(1.0 / f.b, c / w, f.sign);
    }
    if f.kind == FACE_NURBS {
        if f.nurbs_dims.x > MAX_GPU_DEGREE || f.nurbs_dims.y > MAX_GPU_DEGREE {
            return curv_invalid();
        }
        return nurbs_walk(f, uv, world, steps, true).curv;
    }
    if f.kind == FACE_MESH && f.a == MESH_VERTEX_CURVATURE {
        return vertex_curvature(uv);
    }
    return curv_invalid();
}

// Krümmung der Zeile `f` bei `uv` (bei NURBS verschobene Parameter, ohne Newton-Schritt).
fn curvature_of(f: GpuFace, uv: vec2<f32>) -> CurvEval {
    return curvature_after(f, uv, vec3<f32>(0.0), 0u);
}

// Krümmung der Fläche `face` bei `uv` (ohne Newton-Schritt); Index außerhalb der Tabelle ist
// ungültig.
fn face_curvature_raw(face: u32, uv: vec2<f32>) -> CurvEval {
    if face >= arrayLength(&faces) {
        return curv_invalid();
    }
    return curvature_of(faces[face], uv);
}

// Krümmung der Fläche `face` am Flächenpunkt nächst `world`: NEWTON_STEPS Newton-Schritte ab
// dem interpolierten `uv`, dann wie `face_curvature_raw`. Ebenen und Netzzeilen ohne Newton.
fn face_curvature(face: u32, uv: vec2<f32>, world: vec3<f32>) -> CurvEval {
    if face >= arrayLength(&faces) {
        return curv_invalid();
    }
    let f = faces[face];
    return curvature_after(f, newton_start(f, uv, world), world, walk_steps(f));
}

// Analyse-Eckpunkt: der exakte Weg nimmt Netznormale und Flächenparameter unverändert (der
// Ersatz `surface_stub.wgsl` liest hier seine Eckenwerte).
fn vertex_surface(index: u32, normal: vec3<f32>, uv: vec2<f32>) -> VertexSurface {
    return VertexSurface(normal, uv);
}
