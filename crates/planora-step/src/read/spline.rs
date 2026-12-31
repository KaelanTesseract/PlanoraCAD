//! Freiformkurven und -flächen, Dreh- und Strangflächen aus STEP (STEP-Import, Aufgabe 5).
//!
//! STEP schreibt Knoten als Werte mit Vielfachheiten oder nur als Art (gleichförmig, fast
//! gleichförmig, Bézier); der Kernel verlangt geklemmte Knotenvektoren (je Grad + 1 gleiche
//! Endknoten). Ungeklemmte Vektoren werden deshalb durch Knoteneinfügen (Boehm, Piegl/Tiller A5.1,
//! auf homogenen Punkten) geklemmt: Der Bereich `[k[p], k[n]]` und die Kurve bleiben dieselben.
//!
//! Dreh- und Strangflächen (P8) werden, wo das exakt geht, analytisch (Ebene, Zylinder, Kegel,
//! Kugel, Torus), sonst als NURBS übernommen. Ob die natürliche Normale des Kernels gegen die
//! Normale von STEP zeigt (`flipped`), wird an einem Probepunkt gemessen: STEP-Normale aus der
//! Definition `σ(u, v)` (Ableitungen per zentraler Differenz), Kernel-Normale am Fußpunkt. Nach
//! ISO 10303-42 ist bei der Drehfläche u der Drehwinkel und v der Kurvenparameter (wie in
//! Open CASCADE und `NurbsSurface::revolve`), bei der Strangfläche u der Kurvenparameter.
//!
//! Die Hilfen [`expand_knots`], [`implicit_knots`], [`clamp_knots`] und [`normalize_weights`]
//! liefern im Fehlerfall nur den Grund; der Resolver setzt „Eine Freiformfläche lässt sich nicht
//! übernehmen: …“ (bzw. „…kurve…“) und die Zeile davor. Die übrigen liefern ganze Sätze.

use crate::read::extent::{self, EdgePiece};
use crate::read::geom::{Skip, SurfaceGeom};
use planora_i18n::tr;
use planora_kernel::{Curve, KernelError, Surface};
use planora_math::nurbs::{MAX_DEGREE, MIN_KNOT_GAP_RATIO, MIN_WEIGHT, NurbsCurve, NurbsSurface};
use planora_math::{DVec3, Frame, TAU, Tolerance};
use std::ops::{Add, Mul};

/// Höchstzahl Knoten je Richtung (Summe der Vielfachheiten).
pub const MAX_KNOTS: usize = 10_000;

/// Abstand, bis zu dem erste und letzte Kontrollreihe als gleich gelten (wie im Kernel).
const SAME_ROW: f64 = 1e-9;

/// Gewichte gelten als gleich bis zu diesem Anteil; beim Mitteln bis zu [`CLOSE_WEIGHT`].
const SAME_WEIGHT: f64 = 1e-9;
const CLOSE_WEIGHT: f64 = 1e-6;

/// Zwei Einheitsrichtungen sind parallel bzw. senkrecht bis zu diesem Wert (Kreuz- bzw.
/// Skalarprodukt).
const ANGLE_EPS: f64 = 1e-10;

/// Abstand (relativ zu `1 + Abstand zur Achse`), bis zu dem ein Punkt auf der Achse liegt bzw.
/// eine Gerade die Achse schneidet.
const LINEAR_EPS: f64 = 1e-9;

/// Schrittweite der zentralen Differenzen, bezogen auf den Parameterbereich.
const DIFF_STEP: f64 = 1e-6;

/// Rand der Strangfläche über die Schleifen hinaus, bezogen auf deren Ausdehnung.
const EXTRUSION_MARGIN: f64 = 1e-6;

/// Ein Torus, dessen kleiner Radius bis auf diesen Anteil an den großen heranreicht, gilt als
/// Horntorus (klein ≥ groß nach Rundung).
const TORUS_REL: f64 = 1e-9;

fn skip(m: impl Into<String>) -> Skip {
    Skip(m.into())
}

/// Knoten aus Vielfachheiten und Werten (STEP-Form); Summen > 10 000 oder fallende Werte → Skip.
pub fn expand_knots(mults: &[i64], values: &[f64]) -> Result<Vec<f64>, Skip> {
    if mults.len() != values.len() {
        return Err(skip(tr!("step-r-knot-lists")));
    }
    if values.iter().any(|v| !v.is_finite()) {
        return Err(skip(tr!("step-r-knot-not-finite")));
    }
    if values.windows(2).any(|w| w[1] < w[0]) {
        return Err(skip(tr!("step-r-knots-decreasing")));
    }
    let mut total: usize = 0;
    for m in mults {
        let Ok(m) = usize::try_from(*m) else {
            return Err(skip(tr!("step-r-multiplicity")));
        };
        if m == 0 {
            return Err(skip(tr!("step-r-multiplicity")));
        }
        total = total.saturating_add(m);
        if total > MAX_KNOTS {
            return Err(skip(tr!("step-r-too-many-knots")));
        }
    }
    let mut out = Vec::with_capacity(total);
    for (m, v) in mults.iter().zip(values) {
        // `m` ist oben geprüft (1 ≤ m ≤ 10 000).
        out.extend(std::iter::repeat_n(*v, *m as usize));
    }
    Ok(out)
}

/// Knoten für UNIFORM/QUASI_UNIFORM/BEZIER/PIECEWISE_BEZIER-Formen (knot_type ohne Liste).
/// `kind` ist der Name der Knotenart (`UNIFORM_KNOTS`, `QUASI_UNIFORM_KNOTS`, `BEZIER_KNOTS`,
/// `PIECEWISE_BEZIER_KNOTS`), `count` die Zahl der Kontrollpunkte (ISO 10303-42).
pub fn implicit_knots(kind: &str, degree: usize, count: usize) -> Result<Vec<f64>, Skip> {
    if degree == 0 || degree > MAX_DEGREE {
        return Err(skip(tr!(
            "step-r-degree-not-allowed-d",
            degree = degree,
            max = MAX_DEGREE
        )));
    }
    if count < degree + 1 {
        return Err(skip(tr!("step-r-too-few-points")));
    }
    if count + degree + 1 > MAX_KNOTS {
        return Err(skip(tr!("step-r-too-many-knots")));
    }
    let p = degree;
    match kind {
        // −p, −p + 1, …, count: gleiche Abstände, ungeklemmt.
        "UNIFORM_KNOTS" => Ok((0..count + p + 1).map(|i| i as f64 - p as f64).collect()),
        // p + 1 Nullen, dann 1, 2, …, zuletzt p + 1-mal count − p.
        "QUASI_UNIFORM_KNOTS" => {
            let last = (count - p) as f64;
            let mut k = vec![0.0; p + 1];
            k.extend((1..count - p).map(|i| i as f64));
            k.extend(std::iter::repeat_n(last, p + 1));
            Ok(k)
        }
        // Bézier-Stücke: Ränder p + 1-fach, innen p-fach, Werte 0, 1, 2, …
        "BEZIER_KNOTS" | "PIECEWISE_BEZIER_KNOTS" => {
            if !(count - 1).is_multiple_of(p) {
                return Err(skip(tr!("step-r-bezier-count")));
            }
            let segments = (count - 1) / p;
            let mut k = vec![0.0; p + 1];
            for s in 1..segments {
                k.extend(std::iter::repeat_n(s as f64, p));
            }
            k.extend(std::iter::repeat_n(segments as f64, p + 1));
            Ok(k)
        }
        other => Err(skip(tr!("step-r-knot-type", other = other))),
    }
}

/// Prüft Grad und Knoten (vor dem Klemmen): Grad 1 bis 9, passende Zahl, nicht fallend, Bereich
/// `[k[p], k[n]]` nicht leer, keine innere Vielfachheit über dem Grad, kein Knotenabstand unter
/// `MIN_KNOT_GAP_RATIO` · Bereich.
pub fn check_knots(degree: usize, knots: &[f64], count: usize) -> Result<(), Skip> {
    if degree == 0 || degree > MAX_DEGREE {
        return Err(skip(tr!(
            "step-r-degree-not-allowed-d",
            degree = degree,
            max = MAX_DEGREE
        )));
    }
    if count < degree + 1 {
        return Err(skip(tr!("step-r-too-few-points")));
    }
    if knots.len() != count + degree + 1 {
        return Err(skip(tr!("step-r-knot-count")));
    }
    if knots.iter().any(|k| !k.is_finite()) {
        return Err(skip(tr!("step-r-knot-not-finite")));
    }
    if knots.windows(2).any(|w| w[1] < w[0]) {
        return Err(skip(tr!("step-r-knots-decreasing")));
    }
    let (a, b) = (knots[degree], knots[count]);
    if b <= a {
        return Err(skip(tr!("step-r-param-range-empty")));
    }
    let mut run = 1;
    for w in knots.windows(2) {
        run = if w[1] == w[0] { run + 1 } else { 1 };
        if run > degree && w[0] > a && w[0] < b {
            return Err(skip(tr!("step-r-inner-knot")));
        }
    }
    let gap = knots[degree..=count]
        .windows(2)
        .map(|w| w[1] - w[0])
        .filter(|g| *g > 0.0)
        .fold(f64::INFINITY, f64::min);
    if gap < MIN_KNOT_GAP_RATIO * (b - a) {
        return Err(skip(tr!("step-r-knots-close")));
    }
    Ok(())
}

/// Fügt `u` einmal ein (Boehm, A5.1); `k`: letzter Index mit `knots[k] <= u`, `s`: Vielfachheit
/// von `u`. Verlangt `knots[k] <= u < knots[k + 1]`.
fn insert_once<V>(p: usize, knots: &mut Vec<f64>, control: &mut Vec<V>, u: f64)
where
    V: Copy + Add<Output = V> + Mul<f64, Output = V>,
{
    let k = knots.iter().rposition(|x| *x <= u).unwrap_or(0);
    let s = knots.iter().filter(|x| **x == u).count();
    let n = control.len();
    let mut q = Vec::with_capacity(n + 1);
    for i in 0..=n {
        let v = if i + p <= k {
            control[i]
        } else if i + s <= k {
            let alpha = (u - knots[i]) / (knots[i + p] - knots[i]);
            control[i] * alpha + control[i - 1] * (1.0 - alpha)
        } else {
            control[i - 1]
        };
        q.push(v);
    }
    knots.insert(k + 1, u);
    *control = q;
}

/// Klemmt den Anfang: `a = knots[p]` bis zur Vielfachheit `p` einfügen, dann vorne so viele
/// Knoten und Kontrollpunkte weglassen, dass genau `p + 1` Knoten `a` am Anfang stehen.
fn clamp_start<V>(p: usize, knots: &mut Vec<f64>, control: &mut Vec<V>)
where
    V: Copy + Add<Output = V> + Mul<f64, Output = V>,
{
    let a = knots[p];
    if knots[..=p].iter().all(|k| *k == a) && knots.get(p + 1).is_some_and(|k| *k > a) {
        return;
    }
    let s = knots.iter().filter(|k| **k == a).count();
    for _ in s..p {
        insert_once(p, knots, control, a);
    }
    let last = knots.iter().rposition(|k| *k == a).unwrap_or(p);
    let start = last - p;
    knots.drain(..start);
    knots[0] = a;
    control.drain(..start);
}

/// Klemmt einen Knotenvektor durch Knoteneinfügen (Boehm, A5.1, homogen): Bereich
/// [k[p], k[n]] bleibt, Kurve unverändert, danach geklemmt (je p+1 gleiche Endknoten).
/// `V` ist der homogene Punkt `(w·P, w)` (z. B. `DVec3::extend`), bei Flächen eine Reihe davon.
pub fn clamp_knots<V>(
    degree: usize,
    knots: &[f64],
    control: &[V],
) -> Result<(Vec<f64>, Vec<V>), Skip>
where
    V: Copy + Add<Output = V> + Mul<f64, Output = V>,
{
    check_knots(degree, knots, control.len())?;
    let p = degree;
    let mut k = knots.to_vec();
    let mut c = control.to_vec();
    clamp_start(p, &mut k, &mut c);
    // Das Ende über die gespiegelte Folge (Negieren ist exakt).
    let mut mk: Vec<f64> = k.iter().rev().map(|x| -x).collect();
    c.reverse();
    clamp_start(p, &mut mk, &mut c);
    let k: Vec<f64> = mk.iter().rev().map(|x| -x).collect();
    c.reverse();
    Ok((k, c))
}

/// Teilt alle Gewichte durch das größte; kleinstes danach < MIN_WEIGHT → Skip.
pub fn normalize_weights(w: &mut [f64]) -> Result<(), Skip> {
    if w.iter().any(|x| !(x.is_finite() && *x > 0.0)) {
        return Err(skip(tr!("step-r-weight-not-positive")));
    }
    let max = w.iter().copied().fold(0.0, f64::max);
    if max <= 0.0 {
        return Err(skip(tr!("step-r-no-weights")));
    }
    for x in w.iter_mut() {
        *x /= max;
    }
    if w.iter().any(|x| *x < MIN_WEIGHT) {
        return Err(skip(tr!("step-r-weights-spread")));
    }
    Ok(())
}

/// Kurve des Kernels als NURBS über [t0, t1] (Gerade Grad 1, Kreis/Ellipse rational Grad 2).
/// Eine Freiformkurve wird ganz übernommen (ihr eigener Bereich; `t0`, `t1` zählen nicht).
pub fn curve_to_nurbs(c: &Curve, t0: f64, t1: f64) -> Result<NurbsCurve, Skip> {
    let why =
        |e: planora_math::nurbs::NurbsError| skip(tr!("step-r-curve-not-taken", e = e.to_string()));
    match c {
        Curve::Line { .. } => NurbsCurve::new(
            1,
            vec![0.0, 0.0, 1.0, 1.0],
            vec![c.point(t0), c.point(t1)],
            vec![1.0, 1.0],
        )
        .map_err(why),
        Curve::Circle { frame, radius } => NurbsCurve::elliptic_arc(
            frame.origin,
            frame.x * *radius,
            frame.y * *radius,
            t0,
            t1 - t0,
        )
        .map_err(why),
        Curve::Ellipse {
            frame,
            major,
            minor,
        } => NurbsCurve::elliptic_arc(
            frame.origin,
            frame.x * *major,
            frame.y * *minor,
            t0,
            t1 - t0,
        )
        .map_err(why),
        Curve::Nurbs(n) => Ok((**n).clone()),
    }
}

/// Teile einer Fläche: Grade, Knoten, Zahl und Kontrollpunkte samt Gewichten (Index `i·nv + j`).
struct Parts {
    du: usize,
    dv: usize,
    ku: Vec<f64>,
    kv: Vec<f64>,
    nu: usize,
    nv: usize,
    control: Vec<DVec3>,
    weights: Vec<f64>,
}

impl Parts {
    fn of(s: &NurbsSurface) -> Parts {
        let (nu, nv) = s.counts();
        let mut control = Vec::with_capacity(nu * nv);
        let mut weights = Vec::with_capacity(nu * nv);
        for i in 0..nu {
            for j in 0..nv {
                control.push(s.control_at(i, j));
                weights.push(s.weight_at(i, j));
            }
        }
        Parts {
            du: s.degree_u(),
            dv: s.degree_v(),
            ku: s.knots_u().knots().to_vec(),
            kv: s.knots_v().knots().to_vec(),
            nu,
            nv,
            control,
            weights,
        }
    }

    fn build(self) -> Result<NurbsSurface, Skip> {
        NurbsSurface::new(
            self.du,
            self.dv,
            self.ku,
            self.kv,
            self.nu,
            self.nv,
            self.control,
            self.weights,
        )
        .map_err(|e| skip(e.to_string()))
    }

    /// u und v getauscht (Kontrollpunkt `(i, j)` wird `(j, i)`).
    fn transposed(self) -> Parts {
        let mut control = Vec::with_capacity(self.control.len());
        let mut weights = Vec::with_capacity(self.weights.len());
        for j in 0..self.nv {
            for i in 0..self.nu {
                control.push(self.control[i * self.nv + j]);
                weights.push(self.weights[i * self.nv + j]);
            }
        }
        Parts {
            du: self.dv,
            dv: self.du,
            ku: self.kv,
            kv: self.ku,
            nu: self.nv,
            nv: self.nu,
            control,
            weights,
        }
    }

    /// Indizes der ersten und letzten Reihe in u (`along_u`) bzw. v, paarweise.
    fn edge_pairs(&self, along_u: bool) -> Vec<(usize, usize)> {
        let (nu, nv) = (self.nu, self.nv);
        if along_u {
            (0..nv).map(|j| (j, (nu - 1) * nv + j)).collect()
        } else {
            (0..nu).map(|i| (i * nv, i * nv + nv - 1)).collect()
        }
    }

    /// Geschlossen in dieser Richtung: erste und letzte Reihe gleich (≤ 1e-9) → ja; bis `weld_tol`
    /// → beide Reihen auf ihren Mittelwert gesetzt, dann ja; sonst nein.
    fn close(&mut self, along_u: bool, weld_tol: f64) -> bool {
        let pairs = self.edge_pairs(along_u);
        let mut dist: f64 = 0.0;
        let mut wrel: f64 = 0.0;
        for &(a, b) in &pairs {
            dist = dist.max(self.control[a].distance(self.control[b]));
            let (wa, wb) = (self.weights[a], self.weights[b]);
            wrel = wrel.max((wa - wb).abs() / wa.max(wb));
        }
        if dist <= SAME_ROW && wrel <= SAME_WEIGHT {
            return true;
        }
        if dist <= weld_tol && wrel <= CLOSE_WEIGHT {
            for (a, b) in pairs {
                let p = (self.control[a] + self.control[b]) * 0.5;
                let w = 0.5 * (self.weights[a] + self.weights[b]);
                self.control[a] = p;
                self.control[b] = p;
                self.weights[a] = w;
                self.weights[b] = w;
            }
            return true;
        }
        false
    }

    /// Eine Reihe mit festem u-Index fällt zu einem Punkt zusammen (Pol in u-Richtung).
    fn column_collapsed(&self) -> bool {
        (0..self.nu).any(|i| {
            let row = &self.control[i * self.nv..(i + 1) * self.nv];
            row.iter().all(|p| p.distance(row[0]) <= SAME_ROW)
        })
    }
}

fn kernel_reason(e: KernelError) -> Skip {
    match e {
        KernelError::InvalidSurface(m) => Skip(m),
        other => Skip(other.to_string()),
    }
}

/// Freiformfläche des Kernels: geschlossen in u bzw. v genau dann, wenn erste und letzte
/// Kontrollreihe gleich sind (bis `weld_tol` gemittelt); fällt eine Reihe mit festem u-Index
/// zusammen (Pol in u-Richtung, vom Kernel abgelehnt), werden u und v getauscht. Liefert die
/// Fläche und ob getauscht wurde (dann zeigt die natürliche Normale andersherum). Der Fehler ist
/// nur der Grund (Meldung des Kernels).
pub fn finish_nurbs_surface(ns: NurbsSurface, weld_tol: f64) -> Result<(Surface, bool), Skip> {
    let mut parts = Parts::of(&ns);
    let pu = parts.close(true, weld_tol);
    let pv = parts.close(false, weld_tol);
    let collapsed = parts.column_collapsed();
    let s = parts.build()?;
    match Surface::nurbs(s.clone(), pu, pv) {
        Ok(surface) => Ok((surface, false)),
        Err(e) if !collapsed => Err(kernel_reason(e)),
        Err(_) => {
            let t = Parts::of(&s).transposed().build()?;
            Surface::nurbs(t, pv, pu)
                .map(|surface| (surface, true))
                .map_err(kernel_reason)
        }
    }
}

/// Elliptischer Zylinder oder Kegel, wenn `ns` genau das ist: in u ein voller Umlauf aus vier
/// rationalen Vierteln (so schreibt PlanoraCAD den elliptischen Kegel), in v gerade. Dazu, ob seine
/// natürliche Normale gegen die der Freiformfläche zeigt. Runde Flächen bleiben Freiform.
pub fn oval_from_nurbs(ns: &NurbsSurface) -> Option<(Surface, bool)> {
    /// Abweichung der Kontrollpunkte, bezogen auf die Größe der Fläche.
    const FIT: f64 = 1e-10;
    let knots = ns.knots_u().knots();
    let quarters = ns.degree_u() == 2
        && ns.degree_v() == 1
        && ns.counts() == (9, 2)
        && [3, 5, 7].iter().all(|&i| knots[i] == knots[i + 1]);
    if !quarters {
        return None;
    }
    let weights_fit = (0..9).all(|i| {
        let want = [1.0, std::f64::consts::FRAC_1_SQRT_2][i % 2];
        (0..2).all(|j| (ns.weight_at(i, j) - want).abs() <= SAME_WEIGHT)
    });
    if !weights_fit {
        return None;
    }
    // Je Rand: Mitte und zwei konjugierte Halbmesser.
    let rims = [0, 1].map(|j| {
        let at = |i: usize| ns.control_at(i, j);
        let mid = (at(0) + at(4)) * 0.5;
        (mid, at(0) - mid, at(2) - mid)
    });
    let size = rims
        .iter()
        .map(|(m, a, b)| m.length() + a.length() + b.length())
        .fold(1.0, f64::max);
    for (j, (mid, a, b)) in rims.iter().enumerate() {
        const TURN: [(f64, f64); 8] = [
            (1.0, 0.0),
            (1.0, 1.0),
            (0.0, 1.0),
            (-1.0, 1.0),
            (-1.0, 0.0),
            (-1.0, -1.0),
            (0.0, -1.0),
            (1.0, -1.0),
        ];
        let fits = (0..9).all(|i| {
            let (x, y) = TURN[i % 8];
            ns.control_at(i, j).distance(*mid + *a * x + *b * y) <= FIT * size
        });
        if !fits {
            return None;
        }
    }
    // Der größere Rand trägt den Rahmen, der andere ist sein Vielfaches (0 in der Spitze).
    let big = usize::from(rims[1].1.length() > rims[0].1.length());
    let ((mid, a, b), (end, c, d)) = (rims[big], rims[1 - big]);
    let k = c.dot(a) / a.length_squared();
    if !(k.is_finite() && k >= 0.0)
        || c.distance(a * k) > FIT * size
        || d.distance(b * k) > FIT * size
    {
        return None;
    }
    // Hauptachsen aus den konjugierten Halbmessern.
    let turn = 0.5 * (2.0 * a.dot(b)).atan2(a.length_squared() - b.length_squared());
    let (sin, cos) = turn.sin_cos();
    let (p, q) = (a * cos + b * sin, b * cos - a * sin);
    let (x, y) = (p.normalize(), q.normalize());
    let z = x.cross(y);
    let height = (end - mid).dot(z);
    if !(z.is_finite() && height.abs() > FIT * size)
        || (end - mid).distance(z * height) > FIT * size
    {
        return None;
    }
    let frame = Frame {
        origin: mid,
        x,
        y,
        z,
    };
    let tol = Tolerance::default();
    let (major, minor) = (p.length(), q.length());
    let slope = (k - 1.0) * major / height;
    let surface = if (k - 1.0).abs() * major <= FIT * size {
        Surface::elliptic_cylinder(frame, major, minor, &tol)
    } else {
        Surface::elliptic_cone(frame, major, slope, minor / major, &tol)
    }
    .ok()
    .filter(Surface::is_elliptic)?;
    let ((u0, u1), (v0, v1)) = ns.domain();
    let (u, v) = (u0 + 0.3 * (u1 - u0), 0.5 * (v0 + v1));
    let flipped = measured_flip(&surface, ns.point(u, v), ns.normal(u, v)).ok()?;
    Some((surface, flipped))
}

/// Misst, ob die natürliche Normale der Fläche im Punkt `p` gegen `step_normal` zeigt.
// Die negierten Vergleiche lehnen absichtlich auch NaN ab.
#[allow(clippy::neg_cmp_op_on_partial_ord)]
pub fn measured_flip(surface: &Surface, p: DVec3, step_normal: DVec3) -> Result<bool, Skip> {
    let unclear = || skip(tr!("step-r-surface-direction"));
    let len = step_normal.length();
    if !(len.is_finite() && len > 0.0) {
        return Err(unclear());
    }
    let (u, v) = surface.project(p);
    let foot = surface.point(u, v);
    if !(foot.distance(p) <= 1e-6 * (1.0 + p.length())) {
        return Err(unclear());
    }
    let d = surface.normal(u, v).dot(step_normal / len);
    if !(d.abs() >= 0.5) {
        return Err(unclear());
    }
    Ok(d < 0.0)
}

/// Breite des Parameterbereichs einer Kurve für die Schrittweite der Differenzen.
fn curve_range(c: &Curve) -> f64 {
    match c {
        Curve::Line { .. } => 1.0,
        Curve::Circle { .. } | Curve::Ellipse { .. } => TAU,
        Curve::Nurbs(n) => {
            let (a, b) = n.domain();
            b - a
        }
    }
}

/// Probestellen auf der Kurve (Gerade: nur `line_t`).
fn curve_samples(c: &Curve, line_t: f64) -> Vec<f64> {
    match c {
        Curve::Line { .. } => vec![line_t],
        Curve::Circle { .. } | Curve::Ellipse { .. } => {
            (0..8).map(|k| k as f64 * TAU / 8.0 + 0.1).collect()
        }
        Curve::Nurbs(n) => {
            let (a, b) = n.domain();
            (1..10).map(|k| a + (b - a) * k as f64 / 10.0).collect()
        }
    }
}

/// Probestellen im Bereich `range` der Kurve (getrimmtes Profil), sonst wie [`curve_samples`].
fn samples_in(c: &Curve, line_t: f64, range: Option<(f64, f64)>) -> Vec<f64> {
    match (c, range) {
        (Curve::Line { .. }, _) | (_, None) => curve_samples(c, line_t),
        (_, Some((a, b))) => (1..10).map(|k| a + (b - a) * k as f64 / 10.0).collect(),
    }
}

/// STEP-Normale `σ_u × σ_v` (Strangfläche: u = Kurvenparameter, v entlang des Vektors) mit
/// zentralen Differenzen; liefert Punkt und Normale an der Stelle mit der längsten Normale unter
/// `samples` (Kurvenparameter), dazu `v = v_at`.
fn step_probe(
    sigma: impl Fn(f64, f64) -> DVec3,
    samples: &[f64],
    hu: f64,
    hv: f64,
    v_at: f64,
) -> Option<(DVec3, DVec3)> {
    samples
        .iter()
        .map(|&u| {
            let su = (sigma(u + hu, v_at) - sigma(u - hu, v_at)) / (2.0 * hu);
            let sv = (sigma(u, v_at + hv) - sigma(u, v_at - hv)) / (2.0 * hv);
            (sigma(u, v_at), su.cross(sv))
        })
        .filter(|(p, n)| p.is_finite() && n.is_finite())
        .max_by(|a, b| a.1.length().total_cmp(&b.1.length()))
}

/// Dreht `x` um die Einheitsachse `axis` um `angle` (rechtshändig).
fn rotate(x: DVec3, axis: DVec3, angle: f64) -> DVec3 {
    let (s, c) = angle.sin_cos();
    x * c + axis.cross(x) * s + axis * (axis.dot(x) * (1.0 - c))
}

/// Frame mit Ursprung `origin`, Achse `z` und `x` (beide Einheitslänge, senkrecht).
fn frame(origin: DVec3, x: DVec3, z: DVec3) -> Frame {
    Frame {
        origin,
        x,
        y: z.cross(x),
        z,
    }
}

/// STEP-Normale einer Drehfläche nach ISO 10303-42 (`surface_of_revolution`): u = Drehwinkel,
/// v = Kurvenparameter, σ(u, v) = C + R_u(λ(v) − C), Normale σ_u × σ_v (wie Open CASCADE und
/// `NurbsSurface::revolve`). Zentrale Differenzen bei u = 0; liefert Punkt und Normale an der
/// Stelle mit der längsten Normale unter `samples` (Kurvenparameter).
fn revolution_probe(
    curve: &Curve,
    origin: DVec3,
    axis: DVec3,
    samples: &[f64],
    ht: f64,
) -> Option<(DVec3, DVec3)> {
    let sigma = |angle: f64, t: f64| origin + rotate(curve.point(t) - origin, axis, angle);
    let ha = DIFF_STEP * TAU;
    samples
        .iter()
        .map(|&t| {
            let su = (sigma(ha, t) - sigma(-ha, t)) / (2.0 * ha);
            let sv = (sigma(0.0, t + ht) - sigma(0.0, t - ht)) / (2.0 * ht);
            (sigma(0.0, t), su.cross(sv))
        })
        .filter(|(p, n)| p.is_finite() && n.is_finite())
        .max_by(|a, b| a.1.length().total_cmp(&b.1.length()))
}

/// Drehfläche (`SURFACE_OF_REVOLUTION`, P8): Kurve `curve` um die Achse durch `origin` mit der
/// Einheitsrichtung `axis`. Gerade parallel → Zylinder, senkrecht → Ebene, die Achse schneidend
/// → [`SurfaceGeom::LineCone`] (die Hälfte des Doppelkegels folgt aus den Schleifen, siehe
/// [`finish_cone`]), schräg daneben → Skip; Kreis in einer Ebene durch die Achse → Kugel (Mitte
/// bis `weld_tol` neben der Achse) bzw. Torus; sonst NURBS (`NurbsSurface::revolve` über die ganze
/// Kurve; ein ebenes Profil darf die Achse nicht um mehr als `weld_tol` kreuzen). `flipped`
/// gemessen (ISO-Normale, [`revolution_probe`]).
pub fn revolution(
    curve: &Curve,
    origin: DVec3,
    axis: DVec3,
    weld_tol: f64,
) -> Result<SurfaceGeom, Skip> {
    revolution_trimmed(curve, None, origin, axis, weld_tol)
}

/// Wie [`revolution`] für ein getrimmtes Profil (`TRIMMED_CURVE`): `range` ist der benutzte
/// Bereich `a < b` im Parameter von `curve` (schon in Laufrichtung des Profils). Gemessen wird
/// innerhalb dieses Bereichs (ein Kreis oder eine Ellipse mit Mitte auf der Achse überdeckt die
/// Drehfläche zweimal, mit entgegengesetzter Normale), als NURBS gedreht und auf das Kreuzen der
/// Achse geprüft wird nur dieser Bereich.
pub(crate) fn revolution_trimmed(
    curve: &Curve,
    range: Option<(f64, f64)>,
    origin: DVec3,
    axis: DVec3,
    weld_tol: f64,
) -> Result<SurfaceGeom, Skip> {
    let v = axis;
    let foot = |p: DVec3| origin + v * (p - origin).dot(v);
    let near = |d: f64, p: DVec3| d <= LINEAR_EPS * (1.0 + (p - origin).length());
    // Liegt eine Kreismitte auf der Achse? Bis zur Genauigkeit der Datei.
    let on_axis = |d: f64, p: DVec3| near(d, p) || d <= weld_tol;
    let none = || skip(tr!("step-r-revolution-no-extent"));
    // Probe einer Geraden: ihr Ursprung, liegt er auf der Achse, 1 weiter.
    let line_t = match curve {
        Curve::Line { origin: o, .. } if near((*o - foot(*o)).length(), *o) => 1.0,
        _ => 0.0,
    };
    let surface = match curve {
        Curve::Line { origin: o, dir } => {
            let cross = dir.cross(v);
            let r_o = (*o - foot(*o)).length();
            if cross.length() <= ANGLE_EPS {
                if near(r_o, *o) {
                    return Err(none());
                }
                let f = foot(*o);
                Surface::Cylinder {
                    frame: frame(f, (*o - f) / r_o, v),
                    radius: r_o,
                }
            } else if dir.dot(v).abs() <= ANGLE_EPS {
                let f = foot(*o);
                Surface::Plane {
                    frame: frame(f, v.any_orthonormal_vector(), v),
                }
            } else {
                // Abstand der Geraden von der Achse.
                let n = cross.normalize();
                if !near((*o - origin).dot(n).abs(), *o) {
                    return Err(skip(tr!("step-r-revolution-oblique")));
                }
                return Ok(SurfaceGeom::LineCone {
                    line_origin: *o,
                    dir: *dir,
                    axis_origin: origin,
                    axis: v,
                });
            }
        }
        Curve::Circle { frame: cf, radius } => {
            let c = cf.origin;
            let in_axis_plane =
                cf.z.dot(v).abs() <= ANGLE_EPS && near((c - origin).dot(cf.z).abs(), c);
            if in_axis_plane {
                let fc = foot(c);
                let major = (c - fc).length();
                if on_axis(major, c) {
                    Surface::Sphere {
                        frame: frame(fc, v.any_orthonormal_vector(), v),
                        radius: *radius,
                    }
                } else if *radius >= major * (1.0 - TORUS_REL) {
                    // Auch „gleich nach Rundung“ (Horntorus) und darüber (Spindeltorus).
                    return Err(skip(tr!("step-r-torus-self-intersecting")));
                } else {
                    Surface::Torus {
                        frame: frame(fc, (c - fc) / major, v),
                        major,
                        minor: *radius,
                    }
                }
            } else {
                revolve_nurbs(curve, range, origin, v, weld_tol)?
            }
        }
        _ => revolve_nurbs(curve, range, origin, v, weld_tol)?,
    };
    let width = match (curve, range) {
        (Curve::Line { origin: o, .. }, _) => (*o - origin).length().max(1.0),
        (_, Some((a, b))) => b - a,
        _ => curve_range(curve),
    };
    let (p, n) = revolution_probe(
        curve,
        origin,
        v,
        &samples_in(curve, line_t, range),
        DIFF_STEP * width,
    )
    .ok_or_else(none)?;
    let flipped = measured_flip(&surface, p, n)?;
    Ok(SurfaceGeom::Ready { surface, flipped })
}

/// Kegel aus einer Geraden (Ursprung `line_origin`, Einheitsrichtung `dir`), die die Achse
/// schneidet: Die Hälfte des Doppelkegels ist die, auf der die Schleifenpunkte liegen (reichen
/// sie über die Spitze, ist es keine Fläche). Rahmen am Fußpunkt des am weitesten von der Spitze
/// entfernten Randpunkts, Kegelachse dorthin, wo der Radius wächst; `flipped` gemessen.
// Der negierte Vergleich lehnt absichtlich auch NaN ab.
#[allow(clippy::neg_cmp_op_on_partial_ord)]
pub fn finish_cone(
    line_origin: DVec3,
    dir: DVec3,
    axis_origin: DVec3,
    axis: DVec3,
    loops: &[Vec<DVec3>],
) -> Result<(Surface, bool), Skip> {
    let v = axis;
    let foot = |p: DVec3| axis_origin + v * (p - axis_origin).dot(v);
    // Spitze: Der Anteil senkrecht zur Achse w(s) = w0 + s·dp verschwindet.
    let w0 = line_origin - foot(line_origin);
    let dp = dir - v * dir.dot(v);
    let apex = line_origin + dir * (-w0.dot(dp) / dp.length_squared());
    let along: Vec<f64> = loops
        .iter()
        .flatten()
        .map(|p| (*p - apex).dot(dir))
        .collect();
    let far = along.iter().copied().fold(0.0, |m: f64, s| m.max(s.abs()));
    let tol = LINEAR_EPS * (1.0 + far);
    let (lo, hi) = along
        .iter()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), s| {
            (a.min(*s), b.max(*s))
        });
    if !(far > tol) {
        return Err(skip(tr!("step-r-revolution-no-extent")));
    }
    if lo < -tol && hi > tol {
        return Err(skip(tr!("step-r-cone-beyond-apex")));
    }
    let s_ref = if hi > tol { hi } else { lo };
    let r = apex + dir * s_ref;
    let fr = foot(r);
    let rr = (r - fr).length();
    let e = (r - fr) / rr;
    // Die Kegelachse zeigt von der Spitze zum Bezugspunkt (dort wächst der Radius).
    let z = if (r - apex).dot(v) > 0.0 { v } else { -v };
    let along_v = dir.dot(v).abs();
    let surface = Surface::Cone {
        frame: frame(fr, e, z),
        radius: rr,
        slope: dir.cross(v).length() / along_v,
    };
    let line = Curve::Line {
        origin: line_origin,
        dir,
    };
    let t_ref = (r - line_origin).dot(dir);
    let range = (line_origin - axis_origin).length().max(1.0);
    let (p, n) = revolution_probe(&line, axis_origin, v, &[t_ref], DIFF_STEP * range)
        .ok_or_else(|| skip(tr!("step-r-revolution-no-extent")))?;
    let flipped = measured_flip(&surface, p, n)?;
    Ok((surface, flipped))
}

/// NURBS-Drehfläche über die ganze Kurve (Kreis und Ellipse als voller Umlauf) bzw. über den
/// Bereich `range` eines getrimmten Profils. Liegt das Profil in einer Ebene durch die Achse, darf
/// es nicht (um mehr als `weld_tol`) auf beiden Seiten der Achse liegen.
fn revolve_nurbs(
    curve: &Curve,
    range: Option<(f64, f64)>,
    origin: DVec3,
    axis: DVec3,
    weld_tol: f64,
) -> Result<Surface, Skip> {
    let why = |m: String| skip(tr!("step-r-revolution-not-taken", m = m));
    let c = match (curve, range) {
        (Curve::Nurbs(n), Some((a, b))) => nurbs_between(n, a, b)?,
        (_, Some((a, b))) => curve_to_nurbs(curve, a, b)?,
        _ => curve_to_nurbs(curve, 0.0, TAU)?,
    };
    if crosses_axis(&c, origin, axis, weld_tol) {
        return Err(skip(tr!("step-r-revolution-profile-axis")));
    }
    let ns = NurbsSurface::revolve(&c, origin, axis, 0.0, TAU).map_err(|e| why(e.to_string()))?;
    let (surface, _) = finish_nurbs_surface(ns, weld_tol).map_err(|Skip(m)| why(m))?;
    Ok(surface)
}

/// Liegt ein ebenes Profil (in einer Ebene durch die Achse) auf beiden Seiten der Achse, und zwar
/// um mehr als `weld_tol` (ein Profilende genau auf der Achse ist eine Kugelkappe)?
fn crosses_axis(c: &NurbsCurve, origin: DVec3, axis: DVec3, weld_tol: f64) -> bool {
    const SAMPLES: usize = 256;
    let (a, b) = c.domain();
    let radial: Vec<DVec3> = (0..=SAMPLES)
        .map(|k| {
            let p = c.point(a + (b - a) * k as f64 / SAMPLES as f64);
            let d = p - origin;
            d - axis * d.dot(axis)
        })
        .collect();
    let Some(far) = radial
        .iter()
        .copied()
        .max_by(|x, y| x.length().total_cmp(&y.length()))
    else {
        return false;
    };
    let scale = far.length();
    if scale == 0.0 {
        return false;
    }
    let side = far / scale;
    let tol = (LINEAR_EPS * (1.0 + scale)).max(weld_tol);
    let planar = radial.iter().all(|r| r.cross(side).length() <= tol);
    planar && radial.iter().any(|r| r.dot(side) < -tol)
}

/// Teilstück `[a, b]` einer Freiformkurve (Knoten an beiden Enden bis zur Vielfachheit des
/// Grades eingefügt, dann die Kontrollpunkte dazwischen genommen); dieselbe Kurve auf diesem
/// Bereich (an Probestellen geprüft).
// Die negierten Vergleiche lehnen absichtlich auch NaN ab.
#[allow(clippy::neg_cmp_op_on_partial_ord)]
pub(crate) fn nurbs_between(c: &NurbsCurve, a: f64, b: f64) -> Result<NurbsCurve, Skip> {
    let why = |m: String| skip(tr!("step-r-curve-not-taken-m", m = m));
    let cut = || skip(tr!("step-r-trimmed-profile"));
    let (d0, d1) = c.domain();
    let eps = 1e-12 * (d1 - d0);
    let a = if a <= d0 + eps { d0 } else { a };
    let b = if b >= d1 - eps { d1 } else { b };
    if !(a < b) {
        return Err(cut());
    }
    if a == d0 && b == d1 {
        return Ok(c.clone());
    }
    let p = c.degree();
    let mut cur = c.clone();
    for u in [a, b] {
        if u == d0 || u == d1 {
            continue;
        }
        let m = cur.knots().knots().iter().filter(|k| **k == u).count();
        if m < p {
            cur = cur.insert_knot(u, p - m).map_err(|e| why(e.to_string()))?;
        }
    }
    let k = cur.knots().knots();
    let mut knots = vec![a; p + 1];
    knots.extend(k.iter().copied().filter(|x| *x > a && *x < b));
    knots.extend(std::iter::repeat_n(b, p + 1));
    let count = knots.len() - p - 1;
    // Erster Kontrollpunkt: der am Anfang `a` (Vielfachheit p innen, p + 1 am Rand).
    let first = k
        .iter()
        .filter(|x| **x <= a)
        .count()
        .checked_sub(p + 1)
        .ok_or_else(cut)?;
    let control = cur
        .control_points()
        .get(first..first + count)
        .ok_or_else(cut)?
        .to_vec();
    let weights = cur
        .weights()
        .get(first..first + count)
        .ok_or_else(cut)?
        .to_vec();
    let part = NurbsCurve::new(p, knots, control, weights).map_err(|e| why(e.to_string()))?;
    let scale = c
        .control_points()
        .iter()
        .fold(0.0, |m: f64, q| m.max(q.length()));
    for j in 0..=8 {
        let t = a + (b - a) * j as f64 / 8.0;
        if !(part.point(t).distance(c.point(t)) <= 1e-9 * (1.0 + scale)) {
            return Err(cut());
        }
    }
    Ok(part)
}

/// Strangfläche (`SURFACE_OF_LINEAR_EXTRUSION`, P8) der Kurve `curve` entlang der
/// Einheitsrichtung `dir`: Gerade → Ebene, Kreis bzw. Ellipse entlang der Normale → runder bzw.
/// elliptischer Zylinder (alle mit gemessenem `flipped`); sonst [`SurfaceGeom::Extrusion`], deren Bereich die Schleifen
/// bestimmen ([`finish_extrusion`]).
pub fn extrusion(curve: &Curve, dir: DVec3) -> Result<SurfaceGeom, Skip> {
    let none = || skip(tr!("step-r-extrusion-no-extent"));
    let surface = match curve {
        Curve::Line { origin, dir: d } => {
            let y = dir - *d * d.dot(dir);
            if y.length() <= ANGLE_EPS {
                return Err(none());
            }
            Surface::Plane {
                frame: frame(*origin, *d, d.cross(y.normalize())),
            }
        }
        Curve::Circle { frame: cf, radius } if cf.z.cross(dir).length() <= ANGLE_EPS => {
            Surface::Cylinder {
                frame: *cf,
                radius: *radius,
            }
        }
        Curve::Ellipse {
            frame: cf,
            major,
            minor,
        } if cf.z.cross(dir).length() <= ANGLE_EPS => {
            Surface::elliptic_cylinder(*cf, *major, *minor, &Tolerance::default())
                .map_err(kernel_reason)?
        }
        _ => {
            return Ok(SurfaceGeom::Extrusion {
                curve: curve_to_nurbs(curve, 0.0, TAU)?,
                dir,
            });
        }
    };
    let sigma = |t: f64, w: f64| curve.point(t) + dir * w;
    let (p, n) = step_probe(
        sigma,
        &curve_samples(curve, 0.0),
        DIFF_STEP * curve_range(curve),
        DIFF_STEP,
        0.0,
    )
    .ok_or_else(none)?;
    let flipped = measured_flip(&surface, p, n)?;
    Ok(SurfaceGeom::Ready { surface, flipped })
}

/// Verschiebefläche der Kurve von `w0` bis `w1` entlang `d` (Einheit).
fn extrude_between(
    curve: &NurbsCurve,
    d: DVec3,
    w0: f64,
    w1: f64,
    weld_tol: f64,
) -> Result<Surface, Skip> {
    let why = |m: String| skip(tr!("step-r-extrusion-not-taken", m = m));
    let base = curve
        .transformed(|p| p + d * w0)
        .map_err(|e| why(e.to_string()))?;
    let ns = NurbsSurface::extrude(&base, d * (w1 - w0)).map_err(|e| why(e.to_string()))?;
    let (s, _) = finish_nurbs_surface(ns, weld_tol).map_err(|Skip(m)| why(m))?;
    Ok(s)
}

/// Strangfläche über den Bereich der Randkanten `edges` entlang `dir` (Rand 1e-6 relativ). Über
/// einer ebenen Kurve folgt die Höhe jeder Kante unmittelbar; sonst gibt erst eine sichere Hülle
/// (Kanten gegen Kontrollpunkte entlang `dir`) eine vorläufige Fläche, auf der die Fußpunkte den
/// genauen Bereich ergeben. u = Kurvenparameter, v ∈ [0, 1] steigt mit `dir`; geschlossen in u,
/// wenn die Kurve bis `weld_tol` geschlossen ist. Die natürliche Normale ist damit stets
/// `λ'(u) × dir` – genau die Normale von STEP (ISO 10303-42, `surface_of_linear_extrusion`): Die
/// Fläche ist nie gekippt (ein Tausch von u und v kann nicht vorkommen, keine Spalte `P_i, P_i + d`
/// fällt zusammen).
// Der negierte Vergleich lehnt absichtlich auch NaN ab.
#[allow(clippy::neg_cmp_op_on_partial_ord)]
pub fn finish_extrusion(
    curve: &NurbsCurve,
    dir: DVec3,
    edges: &[EdgePiece],
    weld_tol: f64,
) -> Result<Surface, Skip> {
    let d = dir.normalize();
    if !d.is_finite() {
        return Err(skip(tr!("step-r-extrusion-no-extent")));
    }
    if edges.is_empty() {
        return Err(skip(tr!("step-r-face-no-rim")));
    }
    let (lo, hi) = match extent::over_plane(curve, d, edges) {
        Some(range) => range,
        None => {
            let along = curve.control_points().iter().map(|p| p.dot(d));
            let (c0, c1) = along.fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), x| {
                (lo.min(x), hi.max(x))
            });
            let (p0, p1) = extent::hull(edges, d);
            let (w0, w1) = (p0 - c1, p1 - c0);
            let pad = EXTRUSION_MARGIN * (w1 - w0).abs().max(1.0);
            let rough = extrude_between(curve, d, w0 - pad, w1 + pad, weld_tol)?;
            let span = w1 - w0 + 2.0 * pad;
            extent::searched(edges, &|p| w0 - pad + rough.project(p).1 * span)
        }
    };
    if !(hi > lo) {
        return Err(skip(tr!("step-r-extrusion-no-extent")));
    }
    let margin = EXTRUSION_MARGIN * (hi - lo);
    extrude_between(curve, d, lo - margin, hi + margin, weld_tol)
}

/// Eine bis `weld_tol` geschlossene Freiformkurve (Anfang und Ende auseinander, aber nicht
/// weiter als `weld_tol`; die Kurve selbst deutlich länger) mit genau geschlossenen Enden: beide
/// Endpunkte auf ihren Mittelwert. `None`, wenn sie schon geschlossen ist oder es nicht passt.
pub fn close_curve(c: &NurbsCurve, weld_tol: f64) -> Option<NurbsCurve> {
    let pts = c.control_points();
    let (first, last) = (*pts.first()?, *pts.last()?);
    let gap = first.distance(last);
    let extent = pts.iter().map(|p| p.distance(first)).fold(0.0, f64::max);
    if gap <= SAME_ROW || gap > weld_tol || extent <= 10.0 * weld_tol {
        return None;
    }
    let mid = (first + last) * 0.5;
    let mut control = pts.to_vec();
    let n = control.len();
    control[0] = mid;
    control[n - 1] = mid;
    NurbsCurve::new(
        c.degree(),
        c.knots().knots().to_vec(),
        control,
        c.weights().to_vec(),
    )
    .ok()
}
