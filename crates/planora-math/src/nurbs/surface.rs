//! Rationale B-Spline-Fläche (NURBS) mit Prüfung im Konstruktor, Ableitungen nach A4.4,
//! Knoteneinfügen und Zerlegung in rationale Bézier-Flicken.

use super::bezier::{cartesian, check_insertion, decompose_row, homogeneous, insert_row};
use super::curve::binom;
use super::{
    BezierPatch, KnotVector, MAX_BEZIER_PATCHES, MAX_CONTROL_POINTS, MAX_CONTROL_TOTAL, MAX_COORD,
    MAX_WEIGHT, MIN_WEIGHT, NurbsCurve, NurbsError,
};
use crate::DVec3;
use glam::DVec4;
use planora_i18n::tr;

/// Höchste Ableitungsordnung von `NurbsSurface::derivs` (harte Grenze; größere Werte werden
/// auf diese Ordnung begrenzt).
pub const MAX_SURFACE_DERIV: usize = 2;

/// Ist `|S_u × S_v|` kleiner als dieser Bruchteil von `|S_u|·|S_v|`, gilt die Normale als
/// entartet (Pol, zusammenfallende Kontrollpunkte) und `normal` liefert `DVec3::ZERO`.
const DEGENERATE_NORMAL_RATIO: f64 = 1e-14;
/// Ist eine Tangente, mal Länge des Parameterbereichs, kleiner als dieser Bruchteil der örtlichen
/// Größe der Kontrollpunkte (`local_scale`), gilt sie als null (Pol einer Kugel o. Ä., an dem
/// zusammengefallene Kontrollpunkte nur Rundungsrauschen liefern) und `normal` liefert
/// `DVec3::ZERO`. Rauschen liegt bei etwa 1e-16 · Betrag, echte Tangenten weit darüber.
const DEGENERATE_TANGENT_RATIO: f64 = 1e-10;
/// Untergrenze für das Produkt der Tangentenlängen im Entartungstest (verhindert 0 · Schranke).
const DEGENERATE_NORMAL_FLOOR: f64 = 1e-300;

#[derive(Clone, Debug, PartialEq)]
pub struct NurbsSurface {
    knots_u: KnotVector,
    knots_v: KnotVector,
    nu: usize,
    nv: usize,
    /// Kontrollpunkte, Index `i * nv + j` (`i` in u-, `j` in v-Richtung).
    control: Vec<DVec3>,
    weights: Vec<f64>,
}

impl NurbsSurface {
    /// Geprüfter Konstruktor; feindliche Daten ergeben einen Fehler, nie einen Absturz.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        degree_u: usize,
        degree_v: usize,
        knots_u: Vec<f64>,
        knots_v: Vec<f64>,
        nu: usize,
        nv: usize,
        control: Vec<DVec3>,
        weights: Vec<f64>,
    ) -> Result<Self, NurbsError> {
        let knots_u = KnotVector::new(degree_u, knots_u)?;
        let knots_v = KnotVector::new(degree_v, knots_v)?;
        if nu > MAX_CONTROL_POINTS || nv > MAX_CONTROL_POINTS {
            return Err(NurbsError::Control(tr!(
                "math-control-per-direction",
                max = MAX_CONTROL_POINTS.to_string()
            )));
        }
        let total = nu
            .checked_mul(nv)
            .filter(|t| *t <= MAX_CONTROL_TOTAL)
            .ok_or_else(|| {
                NurbsError::Control(tr!(
                    "math-control-total",
                    max = MAX_CONTROL_TOTAL.to_string()
                ))
            })?;
        if knots_u.basis_count() != nu || knots_v.basis_count() != nv {
            return Err(NurbsError::Knots(tr!("math-knot-count")));
        }
        if control.len() != total {
            return Err(NurbsError::Control(tr!(
                "math-control-expected",
                nu = nu.to_string(),
                nv = nv.to_string(),
                total = total.to_string(),
                got = control.len().to_string()
            )));
        }
        if weights.len() != total {
            return Err(NurbsError::Weights(tr!("math-weights-count")));
        }
        if weights
            .iter()
            .any(|w| !(MIN_WEIGHT..=MAX_WEIGHT).contains(w))
        {
            return Err(NurbsError::Weights(tr!(
                "math-weights-range",
                min = MIN_WEIGHT.to_string(),
                max = MAX_WEIGHT.to_string()
            )));
        }
        if control
            .iter()
            .any(|p| !p.is_finite() || p.abs().max_element() > MAX_COORD)
        {
            return Err(NurbsError::Control(tr!(
                "math-coords-range",
                max = MAX_COORD.to_string()
            )));
        }
        Ok(NurbsSurface {
            knots_u,
            knots_v,
            nu,
            nv,
            control,
            weights,
        })
    }

    pub fn degree_u(&self) -> usize {
        self.knots_u.degree()
    }

    pub fn degree_v(&self) -> usize {
        self.knots_v.degree()
    }

    pub fn knots_u(&self) -> &KnotVector {
        &self.knots_u
    }

    pub fn knots_v(&self) -> &KnotVector {
        &self.knots_v
    }

    /// Anzahl der Kontrollpunkte `(nu, nv)`.
    pub fn counts(&self) -> (usize, usize) {
        (self.nu, self.nv)
    }

    /// Anzahl der Bézier-Flicken, die `bezier_patches` liefern würde (Produkt der Zahl
    /// nichtleerer Knotenabschnitte in u und v; ohne Rechnung, sättigend).
    pub fn bezier_patch_count(&self) -> usize {
        span_count(&self.knots_u).saturating_mul(span_count(&self.knots_v))
    }

    /// Kontrollpunkt `(i, j)`; Panik, wenn `i >= nu` oder `j >= nv` (Programmierfehler,
    /// keine Nutzereingabe – die Grenzen liefert `counts`).
    pub fn control_at(&self, i: usize, j: usize) -> DVec3 {
        self.control[i * self.nv + j]
    }

    /// Gewicht `(i, j)`; Panik bei Index außerhalb wie `control_at`.
    pub fn weight_at(&self, i: usize, j: usize) -> f64 {
        self.weights[i * self.nv + j]
    }

    /// `((u0, u1), (v0, v1))`.
    pub fn domain(&self) -> ((f64, f64), (f64, f64)) {
        (self.knots_u.domain(), self.knots_v.domain())
    }

    fn hom(&self, i: usize, j: usize) -> DVec4 {
        homogeneous(self.control_at(i, j), self.weight_at(i, j))
    }

    /// Punkt bei `(u, v)` (außerhalb begrenzt, nicht endliche Parameter ergeben den Anfang).
    pub fn point(&self, u: f64, v: f64) -> DVec3 {
        self.derivs(u, v, 0)[0][0]
    }

    /// `S[k][l] = ∂^(k+l) S / ∂u^k ∂v^l` für `k + l ≤ d` (übrige Einträge 0), nach A4.4:
    /// homogene Summen `A[k][l] = ΣΣ Nu^(k)·Nv^(l)·w·P`, `W[k][l] = ΣΣ Nu^(k)·Nv^(l)·w`, dann
    /// `S[k][l] = (A[k][l] − Σ_j C(l,j)·W[0][j]·S[k][l−j] − Σ_i C(k,i)·W[i][0]·S[k−i][l]
    ///            − Σ_i C(k,i) Σ_j C(l,j)·W[i][j]·S[k−i][l−j]) / W[0][0]`.
    /// `d` wird auf `MAX_SURFACE_DERIV` begrenzt.
    pub fn derivs(&self, u: f64, v: f64, d: usize) -> Vec<Vec<DVec3>> {
        super::work::count();
        let d = d.min(MAX_SURFACE_DERIV);
        let (p, q) = (self.degree_u(), self.degree_v());
        let ((u0, u1), (v0, v1)) = self.domain();
        let u = if u.is_finite() { u.clamp(u0, u1) } else { u0 };
        let v = if v.is_finite() { v.clamp(v0, v1) } else { v0 };
        let su = self.knots_u.find_span(u);
        let sv = self.knots_v.find_span(v);
        let nu = self.knots_u.basis_with_derivs(su, u, d);
        let nv = self.knots_v.basis_with_derivs(sv, v, d);

        // Homogene Ableitungen A (xyz) und W (w) gemeinsam als DVec4.
        const R: usize = MAX_SURFACE_DERIV + 1;
        let mut h = [[DVec4::ZERO; R]; R];
        for k in 0..=d {
            for l in 0..=d - k {
                let mut sum = DVec4::ZERO;
                for (a, nuk) in nu[k].iter().take(p + 1).enumerate() {
                    let i = su - p + a;
                    let mut row = DVec4::ZERO;
                    for (b, nvl) in nv[l].iter().take(q + 1).enumerate() {
                        row += self.hom(i, sv - q + b) * *nvl;
                    }
                    sum += row * *nuk;
                }
                h[k][l] = sum;
            }
        }
        let w = |k: usize, l: usize| h[k][l].w;
        let mut s = [[DVec3::ZERO; R]; R];
        for k in 0..=d {
            for l in 0..=d - k {
                let mut val = h[k][l].truncate();
                for j in 1..=l {
                    val -= s[k][l - j] * (binom(l, j) * w(0, j));
                }
                for i in 1..=k {
                    val -= s[k - i][l] * (binom(k, i) * w(i, 0));
                    let mut v2 = DVec3::ZERO;
                    for j in 1..=l {
                        v2 += s[k - i][l - j] * (binom(l, j) * w(i, j));
                    }
                    val -= v2 * binom(k, i);
                }
                s[k][l] = val / w(0, 0);
            }
        }
        s.iter().take(d + 1).map(|row| row[..=d].to_vec()).collect()
    }

    /// Die Rechnung von `derivs` mit den heap-belegenden Basisableitungen (Bezug für den Test,
    /// dass die Felder-Fassung dieselben Bits liefert).
    #[cfg(test)]
    fn derivs_reference(&self, u: f64, v: f64, d: usize) -> Vec<Vec<DVec3>> {
        let d = d.min(MAX_SURFACE_DERIV);
        let (p, q) = (self.degree_u(), self.degree_v());
        let ((u0, u1), (v0, v1)) = self.domain();
        let u = if u.is_finite() { u.clamp(u0, u1) } else { u0 };
        let v = if v.is_finite() { v.clamp(v0, v1) } else { v0 };
        let su = self.knots_u.find_span(u);
        let sv = self.knots_v.find_span(v);
        let nu = self.knots_u.basis_derivs(su, u, d);
        let nv = self.knots_v.basis_derivs(sv, v, d);

        // Homogene Ableitungen A (xyz) und W (w) gemeinsam als DVec4.
        let mut h = vec![vec![DVec4::ZERO; d + 1]; d + 1];
        for k in 0..=d {
            for l in 0..=d - k {
                let mut sum = DVec4::ZERO;
                for (a, nuk) in nu[k].iter().enumerate() {
                    let i = su - p + a;
                    let mut row = DVec4::ZERO;
                    for (b, nvl) in nv[l].iter().enumerate() {
                        row += self.hom(i, sv - q + b) * *nvl;
                    }
                    sum += row * *nuk;
                }
                h[k][l] = sum;
            }
        }
        let w = |k: usize, l: usize| h[k][l].w;
        let mut s = vec![vec![DVec3::ZERO; d + 1]; d + 1];
        for k in 0..=d {
            for l in 0..=d - k {
                let mut val = h[k][l].truncate();
                for j in 1..=l {
                    val -= s[k][l - j] * (binom(l, j) * w(0, j));
                }
                for i in 1..=k {
                    val -= s[k - i][l] * (binom(k, i) * w(i, 0));
                    let mut v2 = DVec3::ZERO;
                    for j in 1..=l {
                        v2 += s[k - i][l - j] * (binom(l, j) * w(i, j));
                    }
                    val -= v2 * binom(k, i);
                }
                s[k][l] = val / w(0, 0);
            }
        }
        s
    }

    /// Punkt und erste Ableitungen `[S, S_u, S_v]` ohne Heap-Zuweisung: dasselbe wie
    /// `derivs(u, v, 1)` (gleiche Rechnung, gleiche Bits), aber für Aufrufe, die es tausendfach
    /// brauchen (Flächeninhalt). Zählt als eine Auswertung.
    pub fn first_derivs(&self, u: f64, v: f64) -> [DVec3; 3] {
        super::work::count();
        let (p, q) = (self.degree_u(), self.degree_v());
        let ((u0, u1), (v0, v1)) = self.domain();
        let u = if u.is_finite() { u.clamp(u0, u1) } else { u0 };
        let v = if v.is_finite() { v.clamp(v0, v1) } else { v0 };
        let su = self.knots_u.find_span(u);
        let sv = self.knots_v.find_span(v);
        let nu = self.knots_u.basis_with_derivs(su, u, 1);
        let nv = self.knots_v.basis_with_derivs(sv, v, 1);
        // Homogene Ableitungen (0,0), (1,0), (0,1), in der Reihenfolge von `derivs`.
        let hom_sum = |k: usize, l: usize| {
            let mut sum = DVec4::ZERO;
            for (a, nuk) in nu[k].iter().take(p + 1).enumerate() {
                let i = su - p + a;
                let mut row = DVec4::ZERO;
                for (b, nvl) in nv[l].iter().take(q + 1).enumerate() {
                    row += self.hom(i, sv - q + b) * *nvl;
                }
                sum += row * *nuk;
            }
            sum
        };
        let (h00, h10, h01) = (hom_sum(0, 0), hom_sum(1, 0), hom_sum(0, 1));
        let w = h00.w;
        let s00 = h00.truncate() / w;
        let s10 = (h10.truncate() - s00 * (1.0 * h10.w)) / w;
        let s01 = (h01.truncate() - s00 * (1.0 * h01.w)) / w;
        [s00, s10, s01]
    }

    /// Einheitsnormale `S_u × S_v`; `DVec3::ZERO` an entarteten Stellen (Pole).
    pub fn normal(&self, u: f64, v: f64) -> DVec3 {
        let d = self.derivs(u, v, 1);
        let (su, sv) = (d[1][0], d[0][1]);
        // Pol-Test: eine Tangente, die (auf den ganzen Parameterbereich hochgerechnet) im
        // Rundungsrauschen der örtlichen Kontrollpunkte liegt, gilt als null. Das Rauschen wächst
        // mit dem Koordinatenbetrag, daher zählt auch der größte Betrag, nicht nur die Ausdehnung.
        let ((u0, u1), (v0, v1)) = self.domain();
        let reach = (su.length() * (u1 - u0)).min(sv.length() * (v1 - v0));
        if reach.is_nan() || reach < DEGENERATE_TANGENT_RATIO * self.local_scale(u, v) {
            return DVec3::ZERO;
        }
        let n = su.cross(sv);
        let len = n.length();
        let limit =
            DEGENERATE_NORMAL_RATIO * (su.length() * sv.length()).max(DEGENERATE_NORMAL_FLOOR);
        if !len.is_finite() || len == 0.0 || len < limit {
            return DVec3::ZERO;
        }
        n / len
    }

    /// Größenmaß der Kontrollpunkte, die bei `(u, v)` wirken: das Maximum aus der Diagonale
    /// ihres Hüllquaders und ihrem größten Koordinatenbetrag.
    fn local_scale(&self, u: f64, v: f64) -> f64 {
        let (p, q) = (self.degree_u(), self.degree_v());
        let ((u0, u1), (v0, v1)) = self.domain();
        let u = if u.is_finite() { u.clamp(u0, u1) } else { u0 };
        let v = if v.is_finite() { v.clamp(v0, v1) } else { v0 };
        let (su, sv) = (self.knots_u.find_span(u), self.knots_v.find_span(v));
        let mut lo = DVec3::splat(f64::INFINITY);
        let mut hi = DVec3::splat(f64::NEG_INFINITY);
        for i in su - p..=su {
            for j in sv - q..=sv {
                let c = self.control_at(i, j);
                lo = lo.min(c);
                hi = hi.max(c);
            }
        }
        (hi - lo).length().max(lo.abs().max(hi.abs()).max_element())
    }

    /// Affine Abbildung der Kontrollpunkte; die Prüfung läuft erneut.
    pub fn transformed(&self, f: impl Fn(DVec3) -> DVec3) -> Result<NurbsSurface, NurbsError> {
        NurbsSurface::new(
            self.degree_u(),
            self.degree_v(),
            self.knots_u.knots().to_vec(),
            self.knots_v.knots().to_vec(),
            self.nu,
            self.nv,
            self.control.iter().map(|p| f(*p)).collect(),
            self.weights.clone(),
        )
    }

    /// Dieselbe Fläche mit umgekehrter u-Richtung (gleicher Bereich); die Normale kehrt sich um.
    /// Fehler, wenn beim Spiegeln der Knoten Rundung Knoten verschmelzen ließe.
    pub fn reversed_u(&self) -> Result<NurbsSurface, NurbsError> {
        let knots_u = self.knots_u.mirrored()?;
        let mut control = Vec::with_capacity(self.control.len());
        let mut weights = Vec::with_capacity(self.weights.len());
        for i in (0..self.nu).rev() {
            for j in 0..self.nv {
                control.push(self.control_at(i, j));
                weights.push(self.weight_at(i, j));
            }
        }
        Ok(NurbsSurface {
            knots_u,
            knots_v: self.knots_v.clone(),
            nu: self.nu,
            nv: self.nv,
            control,
            weights,
        })
    }

    /// Homogene Kontrollpunkte als Gitter `[i][j]`.
    fn grid(&self) -> Vec<Vec<DVec4>> {
        (0..self.nu)
            .map(|i| (0..self.nv).map(|j| self.hom(i, j)).collect())
            .collect()
    }

    /// Baut aus einem homogenen Gitter `[i][j]` eine geprüfte Fläche.
    fn from_grid(
        degree_u: usize,
        degree_v: usize,
        knots_u: Vec<f64>,
        knots_v: Vec<f64>,
        grid: &[Vec<DVec4>],
    ) -> Result<NurbsSurface, NurbsError> {
        let nu = grid.len();
        let nv = grid.first().map_or(0, Vec::len);
        let (control, weights) = grid.iter().flatten().map(|h| cartesian(*h)).unzip();
        NurbsSurface::new(
            degree_u, degree_v, knots_u, knots_v, nu, nv, control, weights,
        )
    }

    /// Fügt den u-Knoten `u` `times`-mal ein (A5.3, homogen, spaltenweise); die Fläche ändert
    /// sich nicht. Fehler, wenn `u` nicht im Inneren liegt oder die Vielfachheit den Grad
    /// übersteigen würde.
    pub fn insert_knot_u(&self, u: f64, times: usize) -> Result<NurbsSurface, NurbsError> {
        let p = self.degree_u();
        let knots = self.knots_u.knots();
        check_insertion(knots, p, u, times)?;
        let grid = self.grid();
        let mut new_knots = Vec::new();
        let mut out = vec![vec![DVec4::ZERO; self.nv]; self.nu + times];
        for j in 0..self.nv {
            let col: Vec<DVec4> = grid.iter().map(|row| row[j]).collect();
            let (kn, qw) = insert_row(p, knots, &col, u, times);
            for (i, h) in qw.into_iter().enumerate() {
                out[i][j] = h;
            }
            new_knots = kn;
        }
        NurbsSurface::from_grid(
            p,
            self.degree_v(),
            new_knots,
            self.knots_v.knots().to_vec(),
            &out,
        )
    }

    /// Fügt den v-Knoten `v` `times`-mal ein (zeilenweise); sonst wie `insert_knot_u`.
    pub fn insert_knot_v(&self, v: f64, times: usize) -> Result<NurbsSurface, NurbsError> {
        let q = self.degree_v();
        let knots = self.knots_v.knots();
        check_insertion(knots, q, v, times)?;
        let mut new_knots = Vec::new();
        let mut out = Vec::with_capacity(self.nu);
        for row in self.grid() {
            let (kn, qw) = insert_row(q, knots, &row, v, times);
            out.push(qw);
            new_knots = kn;
        }
        NurbsSurface::from_grid(
            self.degree_u(),
            q,
            self.knots_u.knots().to_vec(),
            new_knots,
            &out,
        )
    }

    /// Isokurve `u = const` über den ganzen v-Bereich, exakt (Skizzen 11b, Isoparametrische
    /// Kurve): Im Inneren wird `u` bis zur vollen Vielfachheit (Grad) eingefügt; dann ist die
    /// Kurve die zugehörige Kontrollzeile samt Gewichten mit den v-Knoten. Am Rand ist es die
    /// Randzeile ohne Einfügen. Fehler, wenn `u` nicht endlich ist oder außerhalb des Bereichs
    /// liegt.
    pub fn iso_curve_u(&self, u: f64) -> Result<NurbsCurve, NurbsError> {
        let (i, s) = iso_row(&self.knots_u, u, |u, r| self.insert_knot_u(u, r))?;
        let s = s.as_ref().unwrap_or(self);
        let nv = s.nv;
        NurbsCurve::new(
            s.degree_v(),
            s.knots_v.knots().to_vec(),
            (0..nv).map(|j| s.control_at(i, j)).collect(),
            (0..nv).map(|j| s.weight_at(i, j)).collect(),
        )
    }

    /// Isokurve `v = const` über den ganzen u-Bereich, exakt; sonst wie `iso_curve_u`.
    pub fn iso_curve_v(&self, v: f64) -> Result<NurbsCurve, NurbsError> {
        let (j, s) = iso_row(&self.knots_v, v, |v, r| self.insert_knot_v(v, r))?;
        let s = s.as_ref().unwrap_or(self);
        let nu = s.nu;
        NurbsCurve::new(
            s.degree_u(),
            s.knots_u.knots().to_vec(),
            (0..nu).map(|i| s.control_at(i, j)).collect(),
            (0..nu).map(|i| s.weight_at(i, j)).collect(),
        )
    }

    /// Zerlegung in rationale Bézier-Flicken: alle inneren Knoten werden bis Vielfachheit Grad
    /// eingefügt (erst u, dann v); je ein Flicken pro nichtleerem Knotenrechteck, Reihenfolge
    /// u-Abschnitt außen, v-Abschnitt innen.
    ///
    /// Fehler `NurbsError::TooLarge`, wenn mehr als `MAX_BEZIER_PATCHES` Flicken entstünden;
    /// die Prüfung läuft vor jeder Rechnung oder Speicheranforderung.
    pub fn bezier_patches(&self) -> Result<Vec<BezierPatch>, NurbsError> {
        let count = self.bezier_patch_count();
        if count > MAX_BEZIER_PATCHES {
            return Err(NurbsError::TooLarge(tr!(
                "math-patches-too-many",
                count = count.to_string(),
                max = MAX_BEZIER_PATCHES.to_string()
            )));
        }
        let (p, q) = (self.degree_u(), self.degree_v());
        let grid = self.grid();
        // u-Richtung: jede Spalte zerlegen.
        let mut breaks_u = Vec::new();
        let mut cols: Vec<Vec<DVec4>> = Vec::with_capacity(self.nv);
        for j in 0..self.nv {
            let col: Vec<DVec4> = grid.iter().map(|row| row[j]).collect();
            let (br, cp) = decompose_row(p, self.knots_u.knots(), &col);
            breaks_u = br;
            cols.push(cp);
        }
        let nu2 = cols.first().map_or(0, Vec::len);
        // v-Richtung: jede neue Zeile zerlegen.
        let mut breaks_v = Vec::new();
        let mut rows: Vec<Vec<DVec4>> = Vec::with_capacity(nu2);
        for i in 0..nu2 {
            let row: Vec<DVec4> = cols.iter().map(|c| c[i]).collect();
            let (br, cp) = decompose_row(q, self.knots_v.knots(), &row);
            breaks_v = br;
            rows.push(cp);
        }
        let mut patches = Vec::new();
        for (a, wu) in breaks_u.windows(2).enumerate() {
            for (b, wv) in breaks_v.windows(2).enumerate() {
                let mut control = Vec::with_capacity((p + 1) * (q + 1));
                let mut weights = Vec::with_capacity((p + 1) * (q + 1));
                for row in &rows[a * p..=a * p + p] {
                    for h in &row[b * q..=b * q + q] {
                        let (c, w) = cartesian(*h);
                        control.push(c);
                        weights.push(w);
                    }
                }
                patches.push(BezierPatch {
                    u: (wu[0], wu[1]),
                    v: (wv[0], wv[1]),
                    degree_u: p,
                    degree_v: q,
                    control,
                    weights,
                });
            }
        }
        Ok(patches)
    }
}

/// Anzahl der nichtleeren Knotenabschnitte (verschiedene Knotenwerte minus eins).
fn span_count(knots: &KnotVector) -> usize {
    let k = knots.knots();
    k.windows(2).filter(|w| w[1] > w[0]).count()
}

/// Zeile der Isokurve bei `t` in einer Richtung mit den Knoten `knots`: Index der Kontrollzeile
/// und (im Inneren, wenn nötig) die Fläche mit `t` auf voller Vielfachheit (`insert`). Die Zahl
/// der Knoten unter `t` ändert sich beim Einfügen nicht; bei voller Vielfachheit ist die Zeile
/// die vor dem ersten Knoten `t`.
fn iso_row(
    knots: &KnotVector,
    t: f64,
    insert: impl FnOnce(f64, usize) -> Result<NurbsSurface, NurbsError>,
) -> Result<(usize, Option<NurbsSurface>), NurbsError> {
    let (a, b) = knots.domain();
    if !t.is_finite() || t < a || t > b {
        return Err(NurbsError::Input(tr!(
            "math-iso-outside",
            t = t.to_string(),
            a = a.to_string(),
            b = b.to_string()
        )));
    }
    if t == a {
        return Ok((0, None));
    }
    if t == b {
        return Ok((knots.basis_count() - 1, None));
    }
    let p = knots.degree();
    let k = knots.knots();
    let s = k.iter().filter(|x| **x == t).count();
    let below = k.iter().filter(|x| **x < t).count();
    let r = p.saturating_sub(s);
    let surface = if r > 0 { Some(insert(t, r)?) } else { None };
    Ok((below - 1, surface))
}

#[cfg(test)]
mod array_tests {
    use super::*;

    fn knots(degree: usize, n: usize) -> Vec<f64> {
        let mut k = vec![0.0; degree + 1];
        for i in 1..=(n - degree - 1) {
            k.push(i as f64 / (n - degree) as f64);
        }
        k.extend(vec![1.0; degree + 1]);
        k
    }

    fn surface(p: usize, q: usize, nu: usize, nv: usize) -> NurbsSurface {
        let mut c = Vec::new();
        let mut w = Vec::new();
        for i in 0..nu {
            for j in 0..nv {
                c.push(DVec3::new(
                    i as f64 * 2.0 + 0.1 * j as f64,
                    j as f64 * 1.5,
                    ((i * 3 + j * 5) % 7) as f64 * 0.3,
                ));
                w.push(1.0 + ((i + 2 * j) % 3) as f64 * 0.5);
            }
        }
        NurbsSurface::new(p, q, knots(p, nu), knots(q, nv), nu, nv, c, w).unwrap()
    }

    /// Die Fassung mit festen Feldern liefert dieselben Bits wie die mit Heap-Zuweisung.
    #[test]
    fn derivs_in_fixed_arrays_are_bitwise_the_reference() {
        for s in [
            surface(1, 1, 3, 3),
            surface(2, 2, 5, 4),
            surface(3, 3, 5, 6),
            surface(1, 3, 4, 7),
            surface(3, 2, 6, 5),
            surface(9, 9, 11, 12),
        ] {
            let ((u0, u1), (v0, v1)) = s.domain();
            for i in 0..=13 {
                for j in 0..=11 {
                    let u = u0 + (u1 - u0) * i as f64 / 13.0;
                    let v = v0 + (v1 - v0) * j as f64 / 11.0;
                    for d in 0..=3 {
                        let (new, old) = (s.derivs(u, v, d), s.derivs_reference(u, v, d));
                        assert_eq!(new.len(), old.len());
                        for (rn, ro) in new.iter().zip(&old) {
                            for (a, b) in rn.iter().zip(ro) {
                                assert_eq!(
                                    [a.x.to_bits(), a.y.to_bits(), a.z.to_bits()],
                                    [b.x.to_bits(), b.y.to_bits(), b.z.to_bits()],
                                    "u={u} v={v} d={d}"
                                );
                            }
                        }
                    }
                }
            }
        }
    }
}
