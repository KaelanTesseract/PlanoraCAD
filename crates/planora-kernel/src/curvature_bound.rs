//! Größte Krümmung `max(|k1|, |k2|)` einer NURBS-Fläche mit oberer Schranke (kleinster Radius,
//! TP 10 Paket 3, P3-12).
//!
//! Die Rastersuche ([`NurbsSearch`]) liefert einen Startwert. Danach zerlegt ein Branch-and-Bound
//! den Parameterbereich (Hüllrechteck der begrenzten Fläche) in Teilrechtecke. Je Teilrechteck
//! gibt es eine beweisbare obere Schranke der Krümmung; das Teilrechteck mit der größten Schranke
//! wird halbiert, bis keine Schranke mehr `rel` über dem besten gefundenen Wert liegt. Die
//! Mittelpunkte der Teilrechtecke heben den besten Wert (untere Schranke).
//!
//! **Schranke je Teilrechteck.** An einer regulären Stelle gilt `max|k| ≤ U` genau dann, wenn
//! die beiden 2×2-Matrizen `A±(U) = U·P ∓ Q` positiv semidefinit sind, mit `P = |c|·I`,
//! `Q = II'`, `c = S_u × S_v`, `I` der ersten Grundform und `II'` der zweiten Grundform zur
//! unnormierten Normale `c` (also `II' = |c|·II`; die Hauptkrümmungen sind die Eigenwerte von
//! `I⁻¹·II`). Über dem Teilrechteck wird jede Größe als Taylor-Modell zweiter Ordnung in
//! `ε_u, ε_v ∈ [−1, 1]` (halbe Breiten eingerechnet) mit einer Restschranke geführt; Produkte,
//! Kehrwert und Wurzel schieben alle Glieder über der zweiten Ordnung beweisbar in die
//! Restschranke. Damit ist `A(p) = A₀ + Σ ε-Glieder·Aᵢ + R` und nach Weyl
//! `λ_min(A(p)) ≥ λ_min(A₀) − Σ‖Aᵢ‖ − ‖R‖`. Wer den Test besteht, ist eine echte Schranke für
//! alle Stellen des Teilrechtecks; das kleinste solche `U` sucht eine Bisektion. Anders als
//! Intervalle behalten die Modelle den Zusammenhang der Größen (eine Tangente, die sich über dem
//! Teilrechteck dreht, behält ihre Länge), und an einer Stelle mit gleich großer Krümmung ringsum
//! (Kugel, Rundung) wird `A` selbst klein wie `U − k`: Dort entscheidet nur die Restschranke
//! dritter Ordnung, und die Suche wird in wenigen Teilrechtecken eng. Die Matrizen werden vorher
//! mit `T = L⁻¹` aus `I(Mitte) = L·Lᵀ` umgeformt (positiv semidefinit bleibt erhalten), damit
//! sehr ungleiche Tangenten (nahe einem Pol) den Test nicht verzerren.
//!
//! **Eingangsgrößen.** Die Fläche zerfällt in rationale Bézier-Flicken. Der homogene Zähler
//! `X = w·S` und das Gewicht `w` sind Polynome; ihre Ableitungen sind wieder Bézier-Flicken,
//! deren Kontrollpunkte (per de Casteljau auf das Teilrechteck geschnitten) nach der
//! Konvexe-Hülle-Eigenschaft jede Komponente einschließen. Das Taylor-Modell von `X` (verschoben
//! um `w·S(Mitte)`, damit die Lage der Fläche im Raum nicht eingeht) und `w` samt Ableitungen bis
//! zur zweiten Ordnung kommt aus den Werten in der Mitte (bis zur vierten Ordnung) und den
//! Hüllen der Ableitungen bis zur fünften Ordnung (Restglied). `S` und seine Ableitungen folgen
//! aus der Leibniz-Regel `∂^α X = Σ C(α,β)·∂^β w·∂^(α−β) S` in Modellrechnung. Rundungsfehler
//! deckt ein kleiner relativer Zuschlag.
//!
//! **Was zählt**, ist wie in der Rastersuche: Stellen innerhalb der Randpolygone im Parameterraum
//! (Windungszahl); entartete Stellen (Pol, parallele Tangenten, siehe
//! [`crate::curvature::DEGENERATE_SIN`] und [`crate::curvature::POLE_TANGENT_RATIO`]) zählen
//! nicht. Teilrechtecke ganz außerhalb der Fläche oder nur aus entarteten Stellen fallen weg.

use crate::boolean::{Containment, FaceGeom, winding_containment};
use crate::curvature::{
    Cancelled, DEGENERATE_SIN, FLAT_CURVATURE, NurbsSearch, POLE_TANGENT_RATIO, nurbs_curvature_of,
    pole_scale,
};
use crate::geometry::{Surface, UvRect};
use crate::nurbs_surface::NurbsSurfaceData;
use planora_math::DVec2;
use planora_math::nurbs::BezierPatch;
use std::cmp::Ordering;
use std::collections::BinaryHeap;

/// Erlaubter relativer Abstand zwischen gefundenem Wert und oberer Schranke am Ende der Suche:
/// Der wahre kleinste Radius liegt höchstens 1 % unter dem gemeldeten.
pub const BOUND_REL: f64 = 0.01;

/// Höchstzahl der halbierten Teilrechtecke je Fläche. Wird sie erreicht, endet die Suche mit dem
/// besten Wert und der bis dahin erreichten (echten, aber weiteren) Schranke.
pub const BOUND_MAX_CELLS: usize = 1 << 16;

/// Protokollzeile, wenn `BOUND_MAX_CELLS` erreicht wurde (einmal je Fläche).
pub const BOUND_NOT_REACHED: &str = "min radius bound not reached";

/// Größte Krümmung `value` an der Stelle `at` (Flächenparameter) und obere Schranke `upper`:
/// `value ≤ wahres Maximum ≤ upper`. Am Ende der Suche gilt `upper ≤ value·(1 + rel)`, außer die
/// Fläche ist eben (`upper ≤ FLAT_CURVATURE`) oder `BOUND_MAX_CELLS` wurde erreicht.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BoundedMax {
    pub value: f64,
    pub upper: f64,
    pub at: (f64, f64),
}

/// Größte Krümmung der begrenzten NURBS-Fläche `face` mit Schranke (relativer Abstand `rel`).
/// `Ok(None)`: keine NURBS-Fläche oder keine zählende Stelle. `cancel` wird je Teilrechteck
/// gefragt; liefert es `true`, endet die Suche mit [`Cancelled`].
pub fn nurbs_max_curvature_bounded(
    face: &FaceGeom,
    rel: f64,
    cancel: &dyn Fn() -> bool,
) -> Result<Option<BoundedMax>, Cancelled> {
    match &face.surface {
        Surface::Nurbs(d) => nurbs_max(face, d, &[], rel, BOUND_MAX_CELLS, cancel),
        _ => Ok(None),
    }
}

/// Rastersuche (mit Netz-Startwerten `seeds`) als Startwert, danach Schrankensuche mit höchstens
/// `max_cells` Halbierungen.
pub(crate) fn nurbs_max(
    geom: &FaceGeom,
    data: &NurbsSurfaceData,
    seeds: &[DVec2],
    rel: f64,
    max_cells: usize,
    cancel: &dyn Fn() -> bool,
) -> Result<Option<BoundedMax>, Cancelled> {
    let mut search = NurbsSearch::new(data, geom);
    search.run(seeds, cancel)?;
    Bound::new(&search).run(rel, max_cells, cancel)
}

/// Größte Krümmung einer NURBS-Fläche über dem ganzen Rechteck `range` (ohne Berandung), mit
/// Schranke. `None`: keine NURBS-Fläche oder keine zählende Stelle.
pub(crate) fn nurbs_max_in_range(
    surface: &Surface,
    range: UvRect,
    rel: f64,
    max_cells: usize,
) -> Option<BoundedMax> {
    let Surface::Nurbs(data) = surface else {
        return None;
    };
    let geom = FaceGeom {
        surface: surface.clone(),
        same_sense: true,
        domain: Some(range),
        loops: vec![],
        tag: None,
    };
    let mut search = NurbsSearch::new(data, &geom);
    // Ein Hauch größer: Auch die Stellen auf dem Rand zählen.
    let (lo, hi) = (search.lo, search.hi);
    let (a, b) = (lo - (hi - lo) * 1e-6, hi + (hi - lo) * 1e-6);
    search.polys = vec![vec![a, DVec2::new(b.x, a.y), b, DVec2::new(a.x, b.y)]];
    search.run(&[], &|| false).ok()?;
    let found = Bound::new(&search).run(rel, max_cells, &|| false);
    found.ok().flatten()
}

// ---------------------------------------------------------------------------------------------
// Intervalle (für die Hüllen und die Tests auf entartete Teilrechtecke)

/// Intervall `[lo, hi]`.
#[derive(Clone, Copy, Debug)]
struct I {
    lo: f64,
    hi: f64,
}

const ZERO: I = I { lo: 0.0, hi: 0.0 };

impl I {
    fn new(lo: f64, hi: f64) -> I {
        I { lo, hi }
    }

    fn add(self, o: I) -> I {
        I::new(self.lo + o.lo, self.hi + o.hi)
    }

    fn sub(self, o: I) -> I {
        I::new(self.lo - o.hi, self.hi - o.lo)
    }

    fn mul(self, o: I) -> I {
        let p = [
            self.lo * o.lo,
            self.lo * o.hi,
            self.hi * o.lo,
            self.hi * o.hi,
        ];
        I::new(
            p.iter().copied().fold(f64::INFINITY, f64::min),
            p.iter().copied().fold(f64::NEG_INFINITY, f64::max),
        )
    }

    fn scale(self, k: f64) -> I {
        if k >= 0.0 {
            I::new(self.lo * k, self.hi * k)
        } else {
            I::new(self.hi * k, self.lo * k)
        }
    }

    /// Division durch ein positives Intervall (`o.lo > 0`).
    fn div_pos(self, o: I) -> I {
        self.mul(I::new(1.0 / o.hi, 1.0 / o.lo))
    }

    fn abs_max(self) -> f64 {
        self.lo.abs().max(self.hi.abs())
    }

    /// Kleinster Betrag (0, wenn das Intervall die 0 enthält).
    fn abs_min(self) -> f64 {
        if self.lo > 0.0 {
            self.lo
        } else if self.hi < 0.0 {
            -self.hi
        } else {
            0.0
        }
    }
}

/// Intervallvektor (je Komponente ein Intervall).
type V = [I; 3];

fn cross(a: V, b: V) -> V {
    [
        a[1].mul(b[2]).sub(a[2].mul(b[1])),
        a[2].mul(b[0]).sub(a[0].mul(b[2])),
        a[0].mul(b[1]).sub(a[1].mul(b[0])),
    ]
}

/// Kleinster und größter Betrag eines Vektors aus dem Intervallquader.
fn norm(a: V) -> I {
    let lo: f64 = a.iter().map(|c| c.abs_min().powi(2)).sum();
    let hi: f64 = a.iter().map(|c| c.abs_max().powi(2)).sum();
    I::new(lo.sqrt(), hi.sqrt())
}

// ---------------------------------------------------------------------------------------------
// Bézier-Netze der Ableitungen

/// Homogener Punkt `(w·x, w·y, w·z, w)`.
type H = [f64; 4];

/// Höchste Ableitungsordnung der Netze (Restglied der Modelle für zweite Ableitungen).
const MAX_ORDER: usize = 5;

/// Ableitungsordnungen `(a, b)` (nach u, v) bis `MAX_ORDER`, nach Gesamtordnung geordnet (die
/// Leibniz-Rekursion braucht nur frühere Einträge).
const ORDERS: [(usize, usize); 21] = [
    (0, 0),
    (1, 0),
    (0, 1),
    (2, 0),
    (1, 1),
    (0, 2),
    (3, 0),
    (2, 1),
    (1, 2),
    (0, 3),
    (4, 0),
    (3, 1),
    (2, 2),
    (1, 3),
    (0, 4),
    (5, 0),
    (4, 1),
    (3, 2),
    (2, 3),
    (1, 4),
    (0, 5),
];

/// Ordnungen bis zur zweiten (die ersten sechs Einträge von [`ORDERS`]): die Größen, die als
/// Modell gebraucht werden.
const LOW: usize = 6;

fn order_index(a: usize, b: usize) -> usize {
    let n = a + b;
    debug_assert!(n <= MAX_ORDER, "derivative order above five");
    n * (n + 1) / 2 + b
}

fn binom(n: usize, k: usize) -> f64 {
    (0..k).fold(1.0, |acc, i| acc * (n - i) as f64 / (i + 1) as f64)
}

/// Bézier-Netz einer Ableitung des homogenen Flickens über dessen Parameterbereich:
/// `nu × nv` Punkte, Index `i·nv + j`. Leer, wenn die Ableitung verschwindet (Ordnung über dem
/// Grad).
struct Net {
    nu: usize,
    nv: usize,
    pts: Vec<H>,
}

/// Ein Bézier-Flicken der Fläche mit den Netzen aller Ableitungen aus [`ORDERS`].
struct PatchNets {
    u: (f64, f64),
    v: (f64, f64),
    nets: Vec<Net>,
}

fn patch_nets(p: &BezierPatch) -> PatchNets {
    let (nu, nv) = (p.degree_u + 1, p.degree_v + 1);
    let h: Vec<H> = p
        .control
        .iter()
        .zip(&p.weights)
        .map(|(c, w)| [c.x * w, c.y * w, c.z * w, *w])
        .collect();
    let (du, dv) = (p.u.1 - p.u.0, p.v.1 - p.v.0);
    let nets = ORDERS
        .iter()
        .map(|&(a, b)| derive(&h, nu, nv, a, b, du, dv))
        .collect();
    PatchNets {
        u: p.u,
        v: p.v,
        nets,
    }
}

/// Netz der Ableitung `∂^(a+b)/∂u^a ∂v^b` eines Bézier-Flickens (Grad `nu−1`, `nv−1`) über einem
/// Parameterbereich der Breiten `du`, `dv`: Vorwärtsdifferenzen mal `Grad / Breite`.
fn derive(h: &[H], nu: usize, nv: usize, a: usize, b: usize, du: f64, dv: f64) -> Net {
    if a >= nu || b >= nv {
        return Net {
            nu: 0,
            nv: 0,
            pts: Vec::new(),
        };
    }
    let diff = |p: H, q: H, k: f64| -> H {
        [
            (q[0] - p[0]) * k,
            (q[1] - p[1]) * k,
            (q[2] - p[2]) * k,
            (q[3] - p[3]) * k,
        ]
    };
    let (mut pts, mut n_u, mut n_v) = (h.to_vec(), nu, nv);
    for _ in 0..a {
        let k = (n_u - 1) as f64 / du;
        let mut next = Vec::with_capacity((n_u - 1) * n_v);
        for i in 0..n_u - 1 {
            for j in 0..n_v {
                next.push(diff(pts[i * n_v + j], pts[(i + 1) * n_v + j], k));
            }
        }
        pts = next;
        n_u -= 1;
    }
    for _ in 0..b {
        let k = (n_v - 1) as f64 / dv;
        let mut next = Vec::with_capacity(n_u * (n_v - 1));
        for i in 0..n_u {
            for j in 0..n_v - 1 {
                next.push(diff(pts[i * n_v + j], pts[i * n_v + j + 1], k));
            }
        }
        pts = next;
        n_v -= 1;
    }
    Net {
        nu: n_u,
        nv: n_v,
        pts,
    }
}

fn lerp(p: H, q: H, t: f64) -> H {
    [
        p[0] + (q[0] - p[0]) * t,
        p[1] + (q[1] - p[1]) * t,
        p[2] + (q[2] - p[2]) * t,
        p[3] + (q[3] - p[3]) * t,
    ]
}

/// Kontrollpunkte der Bézier-Kurve `c` (über `[0, 1]`) auf `[a, b]` ersetzen (de Casteljau:
/// erst den linken Teil bis `b`, dann davon den rechten ab `a/b`).
fn segment(c: &mut [H], a: f64, b: f64) {
    let n = c.len();
    if b < 1.0 {
        for r in 1..n {
            for i in (r..n).rev() {
                c[i] = lerp(c[i - 1], c[i], b);
            }
        }
    }
    if a > 0.0 {
        let t = if b > 0.0 { a / b } else { 0.0 };
        for r in 1..n {
            for i in 0..n - r {
                c[i] = lerp(c[i], c[i + 1], t);
            }
        }
    }
}

/// Netz `net` auf das Teilrechteck `[s0, s1] × [t0, t1]` (Anteile des Flickenbereichs)
/// zuschneiden; Ergebnis in `out`.
fn sub_net(net: &Net, s: (f64, f64), t: (f64, f64), out: &mut Vec<H>, row: &mut Vec<H>) {
    out.clear();
    out.extend_from_slice(&net.pts);
    let (nu, nv) = (net.nu, net.nv);
    for j in 0..nv {
        row.clear();
        row.extend((0..nu).map(|i| out[i * nv + j]));
        segment(row, s.0, s.1);
        for (i, p) in row.iter().enumerate() {
            out[i * nv + j] = *p;
        }
    }
    for i in 0..nu {
        segment(&mut out[i * nv..(i + 1) * nv], t.0, t.1);
    }
}

/// Wert des Bézier-Netzes (`nu × nv`, über `[0, 1]²`) in der Mitte (de Casteljau bei ½).
fn mid_value(pts: &[H], nu: usize, nv: usize, row: &mut Vec<H>) -> H {
    let half = |c: &mut [H]| {
        let n = c.len();
        for r in 1..n {
            for i in 0..n - r {
                c[i] = lerp(c[i], c[i + 1], 0.5);
            }
        }
        c[0]
    };
    let mut col = Vec::with_capacity(nu);
    for i in 0..nu {
        row.clear();
        row.extend_from_slice(&pts[i * nv..(i + 1) * nv]);
        col.push(half(row));
    }
    half(&mut col)
}

/// Komponentenweise Hülle der Punkte: `(xyz, w)`.
fn hull(pts: &[H]) -> (V, I) {
    let mut lo = [f64::INFINITY; 4];
    let mut hi = [f64::NEG_INFINITY; 4];
    for p in pts {
        for k in 0..4 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    (
        [
            I::new(lo[0], hi[0]),
            I::new(lo[1], hi[1]),
            I::new(lo[2], hi[2]),
        ],
        I::new(lo[3], hi[3]),
    )
}

// ---------------------------------------------------------------------------------------------
// Taylor-Modelle zweiter Ordnung

/// Monome der Modelle: `1, ε_u, ε_v, ε_u², ε_u·ε_v, ε_v²` (Exponenten).
const MONOMIALS: [(usize, usize); 6] = [(0, 0), (1, 0), (0, 1), (2, 0), (1, 1), (0, 2)];

fn monomial(a: usize, b: usize) -> Option<usize> {
    MONOMIALS.iter().position(|&m| m == (a, b))
}

/// Taylor-Modell `Σ k[i]·Monom_i(ε_u, ε_v) ± e` mit `ε_u, ε_v ∈ [−1, 1]` und Restschranke
/// `e ≥ 0`.
#[derive(Clone, Copy, Debug)]
struct Tm {
    k: [f64; 6],
    e: f64,
}

const TM_ZERO: Tm = Tm {
    k: [0.0; 6],
    e: 0.0,
};

impl Tm {
    /// Größter Betrag des Polynoms ohne festes Glied und Rest.
    fn spread(self) -> f64 {
        self.k[1..].iter().map(|x| x.abs()).sum()
    }

    fn add(self, o: Tm) -> Tm {
        Tm {
            k: std::array::from_fn(|i| self.k[i] + o.k[i]),
            e: self.e + o.e,
        }
    }

    fn sub(self, o: Tm) -> Tm {
        Tm {
            k: std::array::from_fn(|i| self.k[i] - o.k[i]),
            e: self.e + o.e,
        }
    }

    fn scale(self, s: f64) -> Tm {
        Tm {
            k: self.k.map(|x| x * s),
            e: self.e * s.abs(),
        }
    }

    /// Produkt: Glieder bis zur zweiten Ordnung genau, höhere (Betrag ≤ |Koeffizient|) und alle
    /// Restanteile in die Restschranke.
    fn mul(self, o: Tm) -> Tm {
        let mut k = [0.0; 6];
        let mut e = 0.0;
        for (i, &(ai, bi)) in MONOMIALS.iter().enumerate() {
            for (j, &(aj, bj)) in MONOMIALS.iter().enumerate() {
                let p = self.k[i] * o.k[j];
                match monomial(ai + aj, bi + bj) {
                    Some(m) => k[m] += p,
                    None => e += p.abs(),
                }
            }
        }
        let (ba, bb) = (self.k[0].abs() + self.spread(), o.k[0].abs() + o.spread());
        e += ba * o.e + bb * self.e + self.e * o.e;
        Tm { k, e }
    }

    /// `f(x)` aus `f(c)`, `f'(c)`, `f''(c)` und der Restschranke `r3` des Glieds dritter Ordnung
    /// (für `|x − c| ≤ rad`).
    fn compose(self, f0: f64, f1: f64, f2: f64, r3: f64) -> Tm {
        let mut d = self;
        d.k[0] = 0.0;
        let d2 = d.mul(d);
        let mut out = d.scale(f1).add(d2.scale(0.5 * f2));
        out.k[0] += f0;
        out.e += r3;
        out
    }

    /// Kehrwert; `None`, wenn das Modell nicht sicher positiv ist.
    fn recip(self) -> Option<Tm> {
        let c = self.k[0];
        let rad = self.spread() + self.e;
        let lo = c - rad;
        if lo <= 0.0 {
            return None;
        }
        // f''' = −6/ξ⁴: Rest ≤ rad³ / lo⁴.
        let r3 = rad.powi(3) / lo.powi(4);
        Some(self.compose(1.0 / c, -1.0 / (c * c), 2.0 / (c * c * c), r3))
    }

    /// Wurzel; `None`, wenn das Modell nicht sicher positiv ist.
    fn sqrt(self) -> Option<Tm> {
        let c = self.k[0];
        let rad = self.spread() + self.e;
        let lo = c - rad;
        if lo <= 0.0 {
            return None;
        }
        let root = c.sqrt();
        // f''' = 3/8·ξ^(−5/2): Rest ≤ rad³ / (16·lo^(5/2)).
        let r3 = rad.powi(3) / (16.0 * lo.powi(2) * lo.sqrt());
        Some(self.compose(root, 0.5 / root, -0.25 / (c * root), r3))
    }
}

/// Modellvektor.
type TV = [Tm; 3];

fn t_dot(a: TV, b: TV) -> Tm {
    a[0].mul(b[0]).add(a[1].mul(b[1])).add(a[2].mul(b[2]))
}

fn t_cross(a: TV, b: TV) -> TV {
    [
        a[1].mul(b[2]).sub(a[2].mul(b[1])),
        a[2].mul(b[0]).sub(a[0].mul(b[2])),
        a[0].mul(b[1]).sub(a[1].mul(b[0])),
    ]
}

/// Modelle von `S = X/w` und seinen Ableitungen bis zur zweiten Ordnung (Leibniz-Regel);
/// `None`, wenn das Gewicht nicht sicher positiv ist.
fn rational_models(x: &[TV; LOW], w: &[Tm; LOW]) -> Option<[TV; LOW]> {
    let inv = w[0].recip()?;
    let mut s = [[TM_ZERO; 3]; LOW];
    for (k, &(a, b)) in ORDERS.iter().enumerate().take(LOW) {
        let mut acc = x[k];
        for i in 0..=a {
            for j in 0..=b {
                if (i, j) == (0, 0) {
                    continue;
                }
                let f = w[order_index(i, j)].scale(binom(a, i) * binom(b, j));
                let prev = s[order_index(a - i, b - j)];
                for c in 0..3 {
                    acc[c] = acc[c].sub(f.mul(prev[c]));
                }
            }
        }
        s[k] = acc.map(|q| q.mul(inv));
    }
    Some(s)
}

// ---------------------------------------------------------------------------------------------
// Test `A±(U) ⪰ 0`

/// `|c|·I` und `II'` als Modelle über dem Teilrechteck (je Eintrag `[a11, a12, a22]`) und die
/// Kongruenz `t = [t11, t21, t22]` (`T = L⁻¹` aus `I(Mitte) = L·Lᵀ`).
struct Forms {
    p: [Tm; 3],
    q: [Tm; 3],
    t: [f64; 3],
}

impl Forms {
    /// Aus den Modellen von `S_u, S_v, S_uu, S_uv, S_vv`; `None`, wenn `|c|` nicht sicher positiv
    /// ist.
    fn new(su: TV, sv: TV, suu: TV, suv: TV, svv: TV) -> Option<Forms> {
        let c = t_cross(su, sv);
        let s = t_dot(c, c).sqrt()?;
        let (e, f, g) = (t_dot(su, su), t_dot(su, sv), t_dot(sv, sv));
        let l11 = e.k[0].sqrt();
        let l21 = f.k[0] / l11;
        let l22 = (g.k[0] - l21 * l21).sqrt();
        let t = [1.0 / l11, -l21 / (l11 * l22), 1.0 / l22];
        let ok = t.iter().all(|x| x.is_finite());
        ok.then(|| Forms {
            p: [s.mul(e), s.mul(f), s.mul(g)],
            q: [t_dot(c, suu), t_dot(c, suv), t_dot(c, svv)],
            t,
        })
    }

    /// `A±(U) = U·P ∓ Q`, umgeformt: Mitte (mit der halben Summe der quadratischen Glieder, weil
    /// `ε² ∈ [0, 1]`), Normen der übrigen Glieder und Schranke des Rests.
    fn matrix(&self, u: f64, sign: f64) -> ([f64; 3], [f64; 5], f64) {
        let m: [Tm; 3] = std::array::from_fn(|k| self.p[k].scale(u).sub(self.q[k].scale(sign)));
        let coef = |i: usize| congruent(self.t, m.map(|a| a.k[i]));
        let (uu, vv) = (coef(3), coef(5));
        let mut center = coef(0);
        for k in 0..3 {
            center[k] += 0.5 * (uu[k] + vv[k]);
        }
        let norms = [
            norm2(coef(1)),
            norm2(coef(2)),
            0.5 * norm2(uu),
            norm2(coef(4)),
            0.5 * norm2(vv),
        ];
        let err = spectral(congruent_i(self.t, m.map(|a| I::new(-a.e, a.e))));
        (center, norms, err)
    }

    /// Spielraum `λ_min − Störung` für ein Vorzeichen; dazu die linearen Anteile in u und v und
    /// der Rest (quadratische Glieder und Restschranke).
    fn margin(&self, u: f64, sign: f64) -> (f64, [f64; 3]) {
        let (center, n, err) = self.matrix(u, sign);
        let rest = n[2] + n[3] + n[4] + err;
        // Zuschlag für Rundungsfehler der Auswertung.
        let size = center[0].abs() + center[1].abs() + center[2].abs();
        let delta = (n[0] + n[1] + rest) * (1.0 + 1e-9) + 1e-12 * size;
        (lambda_min(center) - delta, [n[0], n[1], rest])
    }

    /// Besteht `U` den Test, ist `max|k| ≤ U` an jeder regulären Stelle des Teilrechtecks.
    fn passes(&self, u: f64) -> bool {
        self.margin(u, 1.0).0 >= 0.0 && self.margin(u, -1.0).0 >= 0.0
    }

    /// Anteile (linear in u, linear in v, Rest) bei `U` für das Vorzeichen mit dem kleinsten
    /// Spielraum (das die Schranke bestimmt), für die Wahl der Teilungsrichtung.
    fn spread(&self, u: f64) -> [f64; 3] {
        let (a, b) = (self.margin(u, 1.0), self.margin(u, -1.0));
        if a.0 <= b.0 { a.1 } else { b.1 }
    }
}

/// `T·M·Tᵀ` für eine symmetrische Matrix `[m11, m12, m22]`.
fn congruent(t: [f64; 3], m: [f64; 3]) -> [f64; 3] {
    [
        t[0] * t[0] * m[0],
        t[0] * (t[1] * m[0] + t[2] * m[1]),
        t[1] * t[1] * m[0] + 2.0 * t[1] * t[2] * m[1] + t[2] * t[2] * m[2],
    ]
}

/// `T·M·Tᵀ` für eine symmetrische Intervallmatrix.
fn congruent_i(t: [f64; 3], m: [I; 3]) -> [I; 3] {
    [
        m[0].scale(t[0] * t[0]),
        m[0].scale(t[0] * t[1]).add(m[1].scale(t[0] * t[2])),
        m[0].scale(t[1] * t[1])
            .add(m[1].scale(2.0 * t[1] * t[2]))
            .add(m[2].scale(t[2] * t[2])),
    ]
}

/// Kleinster Eigenwert der symmetrischen Matrix `[[a0, a1], [a1, a2]]`.
fn lambda_min(a: [f64; 3]) -> f64 {
    0.5 * (a[0] + a[2]) - (0.5 * (a[0] - a[2])).hypot(a[1])
}

/// Spektralnorm der symmetrischen Matrix `[[a0, a1], [a1, a2]]`.
fn norm2(a: [f64; 3]) -> f64 {
    (0.5 * (a[0] + a[2])).abs() + (0.5 * (a[0] - a[2])).hypot(a[1])
}

/// Obere Schranke der Spektralnorm einer symmetrischen Intervallmatrix (Frobenius der Beträge).
fn spectral(m: [I; 3]) -> f64 {
    let (a, b, c) = (m[0].abs_max(), m[1].abs_max(), m[2].abs_max());
    (a * a + 2.0 * b * b + c * c).sqrt()
}

/// Bisektionsschritte für das kleinste `U`, das den Test besteht.
const BISECT_STEPS: usize = 24;

/// Verdopplungen, bis ein `U` den Test besteht; sonst gilt die Schranke als unendlich.
const GROW_STEPS: usize = 120;

/// Kleinstes (bis auf die Bisektion) `U ≥ base`, das den Test besteht; `∞`, wenn keines.
fn smallest_upper(base: f64, forms: &Forms) -> f64 {
    let mut d = (base * 1e-3).max(1e-12);
    let mut fail = base;
    let mut pass = f64::INFINITY;
    for _ in 0..GROW_STEPS {
        let u = base + d;
        if forms.passes(u) {
            pass = u;
            break;
        }
        fail = u;
        d *= 2.0;
    }
    if pass.is_infinite() {
        return pass;
    }
    for _ in 0..BISECT_STEPS {
        let mid = 0.5 * (fail + pass);
        if forms.passes(mid) {
            pass = mid;
        } else {
            fail = mid;
        }
    }
    pass
}

// ---------------------------------------------------------------------------------------------
// Branch-and-Bound

/// Teilrechteck der Suche.
#[derive(Clone, Copy, Debug)]
struct Cell {
    patch: usize,
    u: (f64, f64),
    v: (f64, f64),
    /// Ganz innerhalb der Fläche (kein Randpolygon schneidet das Rechteck).
    inside: bool,
    /// Obere Schranke der Krümmung im Teilrechteck.
    upper: f64,
    /// Beim nächsten Teilen in u halbieren (sonst in v).
    split_u: bool,
    /// Fläche des Teilrechtecks als Anteil des Flickenbereichs.
    area: f64,
}

impl PartialEq for Cell {
    fn eq(&self, o: &Self) -> bool {
        self.cmp(o) == Ordering::Equal
    }
}

impl Eq for Cell {}

impl PartialOrd for Cell {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}

impl Ord for Cell {
    fn cmp(&self, o: &Self) -> Ordering {
        // Gleiche Schranke (vor allem unendlich): das größere Teilrechteck zuerst, damit die
        // Zerlegung gleichmäßig fortschreitet.
        self.upper
            .total_cmp(&o.upper)
            .then(self.area.total_cmp(&o.area))
    }
}

/// Branch-and-Bound über die Teilrechtecke einer Fläche.
struct Bound<'s, 'a> {
    search: &'s NurbsSearch<'a>,
    patches: Option<Vec<PatchNets>>,
    /// Suchbereich (Hüllrechteck der begrenzten Fläche im Flächenbereich).
    lo: DVec2,
    hi: DVec2,
    /// Schwelle des Pol-Tests (`POLE_TANGENT_RATIO · pole_scale`) und Breiten des
    /// Flächenbereichs.
    pole: f64,
    span: DVec2,
    /// Bisher größte Krümmung an einer zählenden Stelle.
    best: Option<(f64, DVec2)>,
    out: Vec<H>,
    row: Vec<H>,
}

impl<'s, 'a> Bound<'s, 'a> {
    fn new(search: &'s NurbsSearch<'a>) -> Self {
        let data = search.data;
        let ((u0, u1), (v0, v1)) = data.surface().domain();
        let surface = search.surface;
        // Geschlossene Richtungen: ganzer Flächenbereich (die Randpolygone können in einer
        // verschobenen Periode liegen). Offene: Flächenbereich ∩ `patch` ∩ Hüllrechteck der
        // Randpolygone.
        let (plo, phi) = search.polys.iter().flatten().fold(
            (DVec2::splat(f64::INFINITY), DVec2::splat(f64::NEG_INFINITY)),
            |(a, b), p| (a.min(*p), b.max(*p)),
        );
        let range = |d: (f64, f64), s: (f64, f64), p: (f64, f64), periodic: bool| {
            if periodic {
                return d;
            }
            let (a, b) = (d.0.max(s.0), d.1.min(s.1));
            let (c, e) = (a.max(p.0), b.min(p.1));
            if c < e { (c, e) } else { (a, b) }
        };
        let (lu, hu) = range(
            (u0, u1),
            (search.lo.x, search.hi.x),
            (plo.x, phi.x),
            surface.u_period().is_some(),
        );
        let (lv, hv) = range(
            (v0, v1),
            (search.lo.y, search.hi.y),
            (plo.y, phi.y),
            surface.v_period().is_some(),
        );
        let patches = data
            .surface()
            .bezier_patches()
            .ok()
            .map(|ps| ps.iter().map(patch_nets).collect());
        Bound {
            search,
            patches,
            lo: DVec2::new(lu, lv),
            hi: DVec2::new(hu, hv),
            pole: POLE_TANGENT_RATIO * pole_scale(data),
            span: DVec2::new(u1 - u0, v1 - v0),
            best: search.best,
            out: Vec::new(),
            row: Vec::new(),
        }
    }

    fn run(
        mut self,
        rel: f64,
        max_cells: usize,
        cancel: &dyn Fn() -> bool,
    ) -> Result<Option<BoundedMax>, Cancelled> {
        let Some(patches) = self.patches.take() else {
            // Zu viele Flicken für die Zerlegung: keine Schranke.
            crate::protokoll::warn(BOUND_NOT_REACHED);
            return Ok(self.result(f64::INFINITY));
        };
        let mut heap = BinaryHeap::new();
        for (i, p) in patches.iter().enumerate() {
            if cancel() {
                return Err(Cancelled);
            }
            let u = (p.u.0.max(self.lo.x), p.u.1.min(self.hi.x));
            let v = (p.v.0.max(self.lo.y), p.v.1.min(self.hi.y));
            if u.0 < u.1
                && v.0 < v.1
                && let Some(c) = self.assess(&patches, i, u, v, false)
            {
                heap.push(c);
            }
        }
        let mut halved = 0;
        loop {
            if cancel() {
                return Err(Cancelled);
            }
            let Some(top) = heap.peek() else { break };
            let best = self.best.map_or(0.0, |b| b.0);
            if top.upper <= best * (1.0 + rel) || top.upper <= FLAT_CURVATURE {
                break;
            }
            if halved >= max_cells {
                crate::protokoll::warn(BOUND_NOT_REACHED);
                break;
            }
            let cell = heap.pop().expect("peeked");
            halved += 1;
            let halves = if cell.split_u {
                let m = 0.5 * (cell.u.0 + cell.u.1);
                [((cell.u.0, m), cell.v), ((m, cell.u.1), cell.v)]
            } else {
                let m = 0.5 * (cell.v.0 + cell.v.1);
                [(cell.u, (cell.v.0, m)), (cell.u, (m, cell.v.1))]
            };
            for (u, v) in halves {
                if let Some(c) = self.assess(&patches, cell.patch, u, v, cell.inside) {
                    let best = self.best.map_or(0.0, |b| b.0);
                    if c.upper > best {
                        heap.push(c);
                    }
                }
            }
        }
        let best = self.best.map_or(0.0, |b| b.0);
        let upper = heap.peek().map_or(best, |c| c.upper.max(best));
        Ok(self.result(upper))
    }

    fn result(&self, upper: f64) -> Option<BoundedMax> {
        self.best.map(|(k, uv)| BoundedMax {
            value: k,
            upper,
            at: (uv.x, uv.y),
        })
    }

    /// Schneidet ein Randpolygon (mit Periodenverschiebungen) das Rechteck?
    fn crosses(&self, u: (f64, f64), v: (f64, f64)) -> bool {
        let surface = self.search.surface;
        let shifts = |period: Option<f64>| match period {
            Some(t) => vec![-t, 0.0, t],
            None => vec![0.0],
        };
        let (us, vs) = (shifts(surface.u_period()), shifts(surface.v_period()));
        // Kleiner Rand gegen Rundung an Punkten genau auf einer Kante.
        let m = 1e-9 * (self.span.x.abs() + self.span.y.abs());
        let lo = DVec2::new(u.0 - m, v.0 - m);
        let hi = DVec2::new(u.1 + m, v.1 + m);
        self.search.polys.iter().any(|poly| {
            (0..poly.len()).any(|i| {
                let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
                us.iter().any(|&du| {
                    vs.iter().any(|&dv| {
                        let s = DVec2::new(du, dv);
                        segment_hits_rect(a + s, b + s, lo, hi)
                    })
                })
            })
        })
    }

    /// Teilrechteck `u × v` des Flickens `patch` bewerten: `None`, wenn es wegfällt (außerhalb
    /// der Fläche oder nur entartete Stellen). Hebt nebenbei den besten Wert mit der Mitte.
    fn assess(
        &mut self,
        patches: &[PatchNets],
        patch: usize,
        u: (f64, f64),
        v: (f64, f64),
        inside: bool,
    ) -> Option<Cell> {
        let geom = self.search.geom;
        let polys = &self.search.polys;
        let center = DVec2::new(0.5 * (u.0 + u.1), 0.5 * (v.0 + v.1));
        let center_inside =
            || winding_containment(geom, polys, (center.x, center.y)) == Containment::Inside;
        let (inside, counts) = if inside {
            (true, true)
        } else if self.crosses(u, v) {
            (false, center_inside())
        } else if center_inside() {
            (true, true)
        } else {
            return None;
        };
        let p = &patches[patch];
        let (pw, ph) = (p.u.1 - p.u.0, p.v.1 - p.v.0);
        let s = ((u.0 - p.u.0) / pw, (u.1 - p.u.0) / pw);
        let t = ((v.0 - p.v.0) / ph, (v.1 - p.v.0) / ph);
        let (hu, hv) = (u.1 - u.0, v.1 - v.0);
        let area = (hu / pw) * (hv / ph);
        // Mitte: genaue Ableitungen, Krümmung wie in der Rastersuche.
        let data = self.search.data;
        let d = data.surface().derivs(center.x, center.y, 2);
        let curv = nurbs_curvature_of(data, &d);
        let kc = if curv.is_finite() {
            curv.max_abs()
        } else {
            0.0
        };
        if counts && curv.is_finite() && self.best.is_none_or(|b| kc > b.0) {
            self.best = Some((kc, center));
        }
        // Hüllen und Mittenwerte aller Netze für `X − w·S(Mitte)` und `w`: Die Ableitungen von
        // `S` sind dieselben, aber der Zähler ist über dem kleinen Teilrechteck selbst klein.
        let origin = d[0][0];
        let mut x = [[ZERO; 3]; ORDERS.len()];
        let mut w = [ZERO; ORDERS.len()];
        let mut xc = [[0.0; 3]; ORDERS.len()];
        let mut wc = [0.0; ORDERS.len()];
        let mut s0 = [ZERO; 3];
        for (k, net) in p.nets.iter().enumerate() {
            if net.pts.is_empty() {
                continue;
            }
            sub_net(net, s, t, &mut self.out, &mut self.row);
            for q in self.out.iter_mut() {
                *q = [
                    q[0] - origin.x * q[3],
                    q[1] - origin.y * q[3],
                    q[2] - origin.z * q[3],
                    q[3],
                ];
            }
            (x[k], w[k]) = hull(&self.out);
            let m = mid_value(&self.out, net.nu, net.nv, &mut self.row);
            xc[k] = [m[0], m[1], m[2]];
            wc[k] = m[3];
            if k == 0 {
                // `S − S(Mitte)` liegt in der konvexen Hülle der kartesischen Kontrollpunkte.
                for q in self.out.iter_mut() {
                    *q = [q[0] / q[3], q[1] / q[3], q[2] / q[3], 1.0];
                }
                s0 = hull(&self.out).0;
            }
        }
        let infinite = Cell {
            patch,
            u,
            v,
            inside,
            upper: f64::INFINITY,
            split_u: hu / pw >= hv / ph,
            area,
        };
        if w[0].lo <= 0.0 {
            // Gewicht nicht beweisbar positiv: keine Schranke, weiter teilen.
            return Some(infinite);
        }
        // Nur entartete Stellen: Pol (Tangentenreichweite unter der Schwelle) oder parallele
        // Tangenten an jeder Stelle. Intervalle von `S_u`, `S_v` aus der Leibniz-Regel.
        let su = first_derivative(x[1], w[1], s0, w[0]);
        let sv = first_derivative(x[2], w[2], s0, w[0]);
        let (nu, nv) = (norm(su), norm(sv));
        let reach = (nu.hi * self.span.x).min(nv.hi * self.span.y);
        let cn = norm(cross(su, sv));
        if reach < self.pole || cn.hi <= DEGENERATE_SIN * nu.lo * nv.lo {
            return None;
        }
        // Ohne Schranke die in der Welt längere Seite teilen (nahe einem Pol also zum Pol hin,
        // bis die Teilrechtecke dort nur noch entartete Stellen enthalten und wegfallen).
        let infinite = Cell {
            split_u: nu.hi * hu >= nv.hi * hv,
            ..infinite
        };
        // Modelle des Zählers und des Gewichts mit Ableitungen bis zur zweiten Ordnung:
        // Taylor-Glieder aus den Mittenwerten bis zur vierten Ordnung, Rest dritter Ordnung aus
        // den Hüllen der Ableitungen `α + β` mit `|β| = 3`.
        let (ru, rv) = (0.5 * hu, 0.5 * hv);
        let model = |k: usize, value: &dyn Fn(usize) -> f64, bound: &dyn Fn(usize) -> f64| -> Tm {
            let (a, b) = ORDERS[k];
            let at = |i: usize, j: usize| order_index(a + i, b + j);
            let mut e = 0.0;
            for i in 0..=3 {
                let j = 3 - i;
                e += binom(3, i) * bound(at(i, j)) * ru.powi(i as i32) * rv.powi(j as i32);
            }
            Tm {
                k: [
                    value(k),
                    value(at(1, 0)) * ru,
                    value(at(0, 1)) * rv,
                    0.5 * value(at(2, 0)) * ru * ru,
                    value(at(1, 1)) * ru * rv,
                    0.5 * value(at(0, 2)) * rv * rv,
                ],
                e: e / 6.0,
            }
        };
        let xm: [TV; LOW] = std::array::from_fn(|k| {
            std::array::from_fn(|i| model(k, &|n| xc[n][i], &|n| x[n][i].abs_max()))
        });
        let wm: [Tm; LOW] = std::array::from_fn(|k| model(k, &|n| wc[n], &|n| w[n].abs_max()));
        let Some(sm) = rational_models(&xm, &wm) else {
            return Some(infinite);
        };
        let Some(forms) = Forms::new(sm[1], sm[2], sm[3], sm[4], sm[5]) else {
            return Some(infinite);
        };
        let upper = smallest_upper(kc, &forms);
        let probe = if upper.is_finite() {
            upper
        } else {
            kc.max(self.best.map_or(0.0, |b| b.0))
        };
        // Teilungsrichtung: die mit dem größeren linearen Anteil; überwiegt der Rest (etwa an
        // einer Kugel, wo die linearen Anteile beim wahren Wert verschwinden), die in der Welt
        // längere Seite.
        let [lu, lv, rest] = forms.spread(probe);
        let split_u = if lu + lv >= rest && (lu + lv).is_finite() {
            lu >= lv
        } else {
            let len = |m: TV| m.iter().map(|c| c.k[0] * c.k[0]).sum::<f64>().sqrt();
            len(sm[1]) * hu >= len(sm[2]) * hv
        };
        Some(Cell {
            upper,
            split_u,
            ..infinite
        })
    }
}

/// Intervall einer ersten Ableitung `S' = (X' − w'·S)/w` (Leibniz-Regel).
fn first_derivative(x1: V, w1: I, s0: V, w0: I) -> V {
    std::array::from_fn(|i| x1[i].sub(w1.mul(s0[i])).div_pos(w0))
}

/// Trifft die Strecke `a`–`b` das Rechteck `[lo, hi]`?
fn segment_hits_rect(a: DVec2, b: DVec2, lo: DVec2, hi: DVec2) -> bool {
    if a.x.max(b.x) < lo.x || a.x.min(b.x) > hi.x || a.y.max(b.y) < lo.y || a.y.min(b.y) > hi.y {
        return false;
    }
    // Alle vier Ecken auf derselben Seite der Geraden: kein Treffer.
    let d = b - a;
    let side = |p: DVec2| d.x * (p.y - a.y) - d.y * (p.x - a.x);
    let s = [
        side(lo),
        side(DVec2::new(hi.x, lo.y)),
        side(hi),
        side(DVec2::new(lo.x, hi.y)),
    ];
    !(s.iter().all(|x| *x > 0.0) || s.iter().all(|x| *x < 0.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn segment_cuts_a_bezier_curve() {
        // Kubische Kurve x(t) = t³ (Kontrollpunkte 0, 0, 0, 1): Ausschnitt [0,25, 0,75].
        let mut c = [
            [0.0, 0.0, 0.0, 1.0],
            [0.0, 0.0, 0.0, 1.0],
            [0.0, 0.0, 0.0, 1.0],
            [1.0, 0.0, 0.0, 1.0],
        ];
        segment(&mut c, 0.25, 0.75);
        // Anfang und Ende des Ausschnitts liegen auf der Kurve.
        assert!((c[0][0] - 0.25f64.powi(3)).abs() < 1e-15);
        assert!((c[3][0] - 0.75f64.powi(3)).abs() < 1e-15);
    }

    #[test]
    fn order_index_matches_the_table() {
        for (k, &(a, b)) in ORDERS.iter().enumerate() {
            assert_eq!(order_index(a, b), k);
        }
        assert_eq!(binom(5, 2), 10.0);
    }

    #[test]
    fn taylor_model_encloses_reciprocal_and_root() {
        // x = 2 + 0,5·ε_u − 0,25·ε_v² (± 0,01) über dem ganzen Quadrat.
        let x = Tm {
            k: [2.0, 0.5, 0.0, 0.0, 0.0, -0.25],
            e: 0.01,
        };
        let (r, q) = (x.recip().unwrap(), x.sqrt().unwrap());
        let value_at = |m: &Tm, a: f64, b: f64| {
            m.k[0] + m.k[1] * a + m.k[2] * b + m.k[3] * a * a + m.k[4] * a * b + m.k[5] * b * b
        };
        for i in 0..=20 {
            for j in 0..=20 {
                let (a, b) = (i as f64 / 10.0 - 1.0, j as f64 / 10.0 - 1.0);
                for d in [-0.01, 0.0, 0.01] {
                    let v = 2.0 + 0.5 * a - 0.25 * b * b + d;
                    assert!(
                        (1.0 / v - value_at(&r, a, b)).abs() <= r.e,
                        "recip at {a} {b}"
                    );
                    assert!(
                        (v.sqrt() - value_at(&q, a, b)).abs() <= q.e,
                        "sqrt at {a} {b}"
                    );
                }
            }
        }
    }

    #[test]
    fn interval_division_by_positive_interval() {
        let q = I::new(-2.0, 4.0).div_pos(I::new(2.0, 4.0));
        assert_eq!((q.lo, q.hi), (-1.0, 2.0));
    }

    #[test]
    fn lambda_min_and_norm_of_diagonal_matrix() {
        assert_eq!(lambda_min([3.0, 0.0, 1.0]), 1.0);
        assert_eq!(norm2([3.0, 0.0, -4.0]), 4.0);
    }
}
