//! Versatzfläche von ovalen und Freiformflächen als Freiformfläche mit gemessener Fehlergrenze.
//!
//! Die genaue Versatzfläche `O(u, v) = S(u, v) + d · n(u, v)` ist weder oval noch ein NURBS. Hier
//! entsteht eine kubische Annäherung **mit denselben Parametern**; so lässt sich der Fehler Punkt
//! gegen Punkt messen. Bei ovalen Zylindern und Kegeln ist die Normale längs jeder Mantellinie
//! gleich: Dort ist die Fläche längs der Mantellinien gerade, und genähert wird nur rundum.
//!
//! Der Fehlernachweis ist eine dichte Messung auf zwei verschiedenen Rastern, kein Beweis: Eine
//! strenge Schranke bräuchte dritte Ableitungen von `S` (wie im Kopf von `blend/march.rs`).

use crate::blend::section::FREEFORM_CURVATURE_MARGIN;
use crate::boolean::{BooleanError, NURBS_FIT_TOL, budget};
use crate::curvature::{nurbs_curvature_scaled, pole_scale};
use crate::curvature_bound::nurbs_max_in_range;
use crate::error::KernelError;
use crate::geometry::{Surface, UvRect};
use crate::nurbs_surface::NurbsSurfaceData;
use planora_i18n::tr;
use planora_math::nurbs::NurbsSurface;
use planora_math::{DVec2, DVec3, DVec4, TAU};
use std::sync::Arc;

/// Größter Fehler an den inneren Stellen jedes Stücks (mm), dieselbe Reserve wie bei Rundungen.
const FIT_TOL: f64 = 0.5 * NURBS_FIT_TOL;
/// Größter Fehler auf dem zweiten Raster.
const CHECK_TOL: f64 = 0.75 * NURBS_FIT_TOL;
/// Innere Stellen je Stück und Richtung beim Teilen und bei der Gegenprobe.
const FIT_SITES: usize = 4;
const CHECK_SITES: usize = 5;
/// Höchstzahl der Stücke je Richtung und insgesamt.
const MAX_SPANS: usize = 512;
const MAX_CELLS: usize = 16_384;
/// So oft wird höchstens geteilt.
const MAX_ROUNDS: usize = 14;
/// Weite der Differenzen für die Ableitungen der Normale, als Anteil des Stücks.
const DIFFERENCE: f64 = 1e-3;
/// Winkel, unter dem zwei Normalen an derselben Stelle gleich sind.
const SAME_NORMAL: f64 = 1e-6;
/// Ab diesem Anteil am kleinsten gefundenen Radius wird dessen sichere Schranke gesucht.
const NARROW: f64 = 0.95;
/// Bis zu diesem Radius gehört die Spitze eines Kegels zum Bereich.
const MIN_RADIUS: f64 = 1e-6;
/// Stücke je Umlauf, mit denen ein Oval beginnt.
const OVAL_START: f64 = 16.0;

/// Angenäherte Versatzfläche.
#[derive(Clone, Debug)]
pub struct OffsetFit {
    /// Freiformfläche mit den Parametern der alten; ihre natürliche Normale zeigt zur selben Seite.
    pub surface: Surface,
    /// Größter gemessener Abstand zur genauen Versatzfläche (mm).
    pub error: f64,
    /// Zahl der Stücke in u und v.
    pub spans: (usize, usize),
}

/// Warum es keine Versatzfläche gibt.
#[derive(Clone, Debug, PartialEq)]
pub enum OffsetError {
    /// Der Versatz erreicht bei `at` den Krümmungsradius `radius`; die Fläche klappte dort um.
    Curvature { at: DVec3, radius: f64 },
    /// Spitze: Dort gibt es keine eindeutige Normale.
    Pole,
    /// Knick mitten in der Fläche.
    Kink,
    /// Die Fehlergrenze wird nicht erreicht.
    Inaccurate,
    /// Es bräuchte zu viele Stücke.
    TooExpensive,
    /// Vom Benutzer abgebrochen.
    Cancelled,
    /// Die Fläche reicht nicht so weit, wie sie gebraucht wird.
    Range(KernelError),
}

impl std::fmt::Display for OffsetError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&match self {
            OffsetError::Curvature { radius, .. } => {
                // Abgerundet auf drei Stellen, damit der genannte Wert nie zu groß ist.
                let mm = (radius * 1e3 + 1e-6).floor() / 1e3;
                tr!(
                    "kernel-face-op-offset-curvature",
                    mm = planora_i18n::len_arg(mm, crate::blend::show_num(mm)),
                    unit = planora_i18n::unit_symbol()
                )
            }
            OffsetError::Pole | OffsetError::Kink => tr!("kernel-face-op-offset-corner"),
            OffsetError::Inaccurate | OffsetError::TooExpensive => {
                tr!("kernel-face-op-offset-inaccurate")
            }
            OffsetError::Cancelled => BooleanError::Cancelled.to_string(),
            OffsetError::Range(e) => e.to_string(),
        })
    }
}

impl std::error::Error for OffsetError {}

/// Die um `d` nach außen (vom Material weg, `same_sense` wie bei der Fläche) versetzte Fläche über
/// dem Bereich `range` von `s`, als Freiform. Entweder hält sie die Fehlergrenze, oder es kommt ein
/// Grund. Nur für ovale und Freiformflächen; die übrigen
/// versetzt [`super::offset_surface`] genau.
///
/// Eine geschlossene Richtung wird immer ganz genommen. Ragt `range` sonst über eine Freiformfläche
/// hinaus, wird sie verlängert ([`extended`]).
pub fn offset_fitted(
    s: &Surface,
    same_sense: bool,
    d: f64,
    range: UvRect,
) -> Result<OffsetFit, OffsetError> {
    let along = if same_sense { d } else { -d };
    let (s, range) = prepared(s, range)?;
    // Die sichere Schranke kostet viel; gefragt ist sie nur, wenn es knapp wird.
    let most = |bounded| {
        tightest(&s, along, range, bounded)
            .map(|(r, at)| (r, at, r * (1.0 - FREEFORM_CURVATURE_MARGIN)))
    };
    let mut limit = most(false);
    if limit.is_some_and(|(r, ..)| along.abs() >= NARROW * r) {
        limit = most(true);
    }
    if let Some((radius, at, most)) = limit
        && along.abs() >= most
    {
        let at = s.point(at.x, at.y);
        return Err(OffsetError::Curvature { at, radius });
    }
    let exact = Exact {
        s: &s,
        d: along,
        range,
    };
    let mut us = exact.start_u();
    let mut vs = exact.start_v();
    let (marked_u, marked_v) = (exact.breaks(true)?, exact.breaks(false)?);
    exact.check_poles()?;
    for _ in 0..MAX_ROUNDS {
        let cells = (us.len() - 1, vs.len() - 1);
        if cells.0 > MAX_SPANS || cells.1 > MAX_SPANS || cells.0 * cells.1 > MAX_CELLS {
            return Err(OffsetError::TooExpensive);
        }
        let fit = exact.fit(&us, &vs, &marked_u, &marked_v)?;
        let (mut split_u, mut split_v) = (vec![false; cells.0], vec![false; cells.1]);
        let mut worst = exact.measure(
            &fit,
            &us,
            &vs,
            FIT_SITES,
            FIT_TOL,
            &mut split_u,
            &mut split_v,
        )?;
        if worst <= FIT_TOL {
            let sites = CHECK_SITES;
            let again =
                exact.measure(&fit, &us, &vs, sites, CHECK_TOL, &mut split_u, &mut split_v)?;
            worst = worst.max(again);
            if again <= CHECK_TOL {
                return Ok(OffsetFit {
                    surface: Surface::Nurbs(Arc::new(fit)),
                    error: worst,
                    spans: cells,
                });
            }
        }
        us = halved(&us, &split_u);
        vs = halved(&vs, &split_v);
    }
    Err(OffsetError::Inaccurate)
}

/// Kleinster Krümmungsradius von `s` im Bereich zu der Seite, nach der `side` zeigt (positiv: vom
/// Material weg). So weit und nicht weiter lässt sich die Fläche dorthin versetzen. `None`: Sie ist
/// dorthin nirgends gewölbt.
///
/// Der Wert liegt höchstens so hoch wie der wahre kleinste Radius, soweit eine Schranke bekannt ist:
/// bei ovalen Zylindern genau, bei Freiformflächen über `curvature_bound`, wenn die engste Stelle zu
/// dieser Seite zeigt. Ist die Fläche zur anderen Seite enger gewölbt, ist es der kleinste gemessene.
pub fn least_radius(s: &Surface, same_sense: bool, side: f64, range: UvRect) -> Option<f64> {
    let side = if same_sense { side } else { -side };
    tightest(s, side, range, true).map(|(r, _)| r)
}

/// Kleinster Radius zur Seite `side` der natürlichen Normale und seine Stelle; `bounded` sucht bei
/// Freiform dazu die sichere Schranke.
fn tightest(s: &Surface, side: f64, range: UvRect, bounded: bool) -> Option<(f64, DVec2)> {
    /// Unter dieser Krümmung (1/mm) gilt die Fläche als eben.
    const FLAT: f64 = 1e-9;
    /// Abstand der sicheren Schranke zum gefundenen Wert.
    const CLOSE: f64 = 1e-3;
    /// Arbeitsgrenze der Schrankensuche. Wird sie erreicht, bleibt es beim gemessenen Wert.
    const BOUND_CELLS: usize = 4096;
    // Das Größenmaß des Pol-Tests nur einmal: Es geht über alle Kontrollpunkte.
    let data = match s {
        Surface::Nurbs(d) => Some((d, pole_scale(d))),
        _ => None,
    };
    let bend = |p: DVec2| {
        let c = match data {
            Some((d, scale)) => nurbs_curvature_scaled(d, scale, &d.surface().derivs(p.x, p.y, 2)),
            None => s.curvature(p.x, p.y),
        };
        match c.is_finite() {
            // Nach außen gewölbt ist positiv und begrenzt den Weg nach innen.
            true if side > 0.0 => -c.k2,
            true => c.k1,
            false => 0.0,
        }
    };
    let (lo, hi) = (
        DVec2::new(range.u0, range.v0),
        DVec2::new(range.u1, range.v1),
    );
    // Raster, danach von der besten Stelle aus mit halbierten Schritten weiter.
    let count = |knots: usize| (4 * knots).clamp(48, 200);
    let (nu, nv) = match data {
        Some((d, _)) => {
            let (nu, nv) = d.surface().counts();
            (count(nu), count(nv))
        }
        // Kegel und Zylinder sind am engsten, wo sie am dünnsten sind.
        None => (360, 1),
    };
    let at = |i: usize, j: usize| {
        lo + (hi - lo) * DVec2::new(i as f64 / nu as f64, j as f64 / nv as f64)
    };
    let mut best = (bend(lo), lo);
    for (i, j) in (0..=nu).flat_map(|i| (0..=nv).map(move |j| (i, j))) {
        let k = bend(at(i, j));
        if k > best.0 {
            best = (k, at(i, j));
        }
    }
    let mut step = (hi - lo) / DVec2::new(nu as f64, nv as f64);
    for _ in 0..60 {
        let from = best;
        for (i, j) in [
            (1, 0),
            (-1, 0),
            (0, 1),
            (0, -1),
            (1, 1),
            (-1, -1),
            (1, -1),
            (-1, 1),
        ] {
            let p = (from.1 + step * DVec2::new(f64::from(i), f64::from(j))).clamp(lo, hi);
            let k = bend(p);
            if k > best.0 {
                best = (k, p);
            }
        }
        if best.1 == from.1 {
            step /= 2.0;
        }
    }
    let (mut k, at) = best;
    if k <= FLAT {
        return None;
    }
    if bounded
        && let Some(m) = nurbs_max_in_range(s, range, CLOSE, BOUND_CELLS)
        && k >= m.value * (1.0 - CLOSE)
        && m.upper <= k * (1.0 + 2.0 * CLOSE)
    {
        k = k.max(m.upper);
    }
    Some((1.0 / k, at))
}

/// Natürliche Fortsetzung einer NURBS-Fläche bis zum Bereich `range`: Das letzte Stück läuft mit
/// derselben Formel weiter, im alten Bereich bleibt die Fläche unverändert. Höchstens um die halbe
/// Länge dieses Stücks, und nur, solange sie nicht umklappt. Geschlossene Richtungen haben kein Ende.
pub fn extended(d: &NurbsSurfaceData, range: UvRect) -> Result<NurbsSurface, KernelError> {
    /// Größte Verlängerung als Anteil des letzten Stücks.
    const MOST: f64 = 0.5;
    /// Kleinste Übereinstimmung der Normale jenseits des Rands mit der am Rand.
    const TURNED: f64 = 0.5;
    let refused = || KernelError::InvalidSurface(tr!("kernel-face-op-extend-freeform"));
    let ((u0, u1), (v0, v1)) = d.surface().domain();
    let mut s = d.surface().clone();
    let ends = [
        (true, false, u0 - range.u0, d.is_periodic_u()),
        (true, true, range.u1 - u1, d.is_periodic_u()),
        (false, false, v0 - range.v0, d.is_periodic_v()),
        (false, true, range.v1 - v1, d.is_periodic_v()),
    ];
    for (in_u, upper, by, closed) in ends {
        if by <= 0.0 || closed {
            continue;
        }
        let end = if upper { v1 } else { v0 };
        if !in_u && d.poles_v().contains(&end) {
            return Err(refused());
        }
        s = lengthened(&s, in_u, upper, by, MOST).ok_or_else(refused)?;
    }
    // Jenseits des alten Rands: Normale wie am nächsten Punkt des alten Bereichs, nur wenig gedreht.
    let ((a0, a1), (b0, b1)) = s.domain();
    const SITES: usize = 24;
    for i in 0..=SITES {
        for j in 0..=SITES {
            let u = a0 + (a1 - a0) * i as f64 / SITES as f64;
            let v = b0 + (b1 - b0) * j as f64 / SITES as f64;
            let (iu, iv) = (u.clamp(u0, u1), v.clamp(v0, v1));
            if (iu, iv) == (u, v) {
                continue;
            }
            if s.normal(u, v).dot(d.normal(iu, iv)) < TURNED {
                return Err(refused());
            }
        }
    }
    Ok(s)
}

/// Verlängert die Fläche an einem Ende um `by` (Parameter). `None`: zu weit.
fn lengthened(
    s: &NurbsSurface,
    in_u: bool,
    upper: bool,
    by: f64,
    most: f64,
) -> Option<NurbsSurface> {
    let knots = |s: &NurbsSurface| {
        let k = if in_u { s.knots_u() } else { s.knots_v() };
        k.knots().to_vec()
    };
    let degree = if in_u { s.degree_u() } else { s.degree_v() };
    let old = knots(s);
    let (first, last) = (old[0], old[old.len() - 1]);
    // Innerer Knoten, an dem das letzte Stück beginnt.
    let inner = if upper {
        old.iter().rev().find(|k| **k < last).copied()?
    } else {
        old.iter().find(|k| **k > first).copied()?
    };
    let length = if upper { last - inner } else { inner - first };
    if by > most * length {
        return None;
    }
    // Mit voller Vielfachheit an diesem Knoten bilden die letzten Reihen ein Bézier-Stück.
    let own = old.iter().filter(|k| **k == inner).count();
    let whole = inner == first || inner == last;
    let s = match degree.saturating_sub(own) {
        0 => s.clone(),
        _ if whole => s.clone(),
        n if in_u => s.insert_knot_u(inner, n).ok()?,
        n => s.insert_knot_v(inner, n).ok()?,
    };
    let mut knots = knots(&s);
    let (nu, nv) = s.counts();
    let mut grid: Vec<Vec<DVec4>> = (0..nu)
        .map(|i| {
            let point = |j| {
                let w = s.weight_at(i, j);
                (s.control_at(i, j) * w).extend(w)
            };
            (0..nv).map(point).collect()
        })
        .collect();
    let (rows, lines) = if in_u { (nu, nv) } else { (nv, nu) };
    let from = if upper { rows - degree - 1 } else { 0 };
    let t = 1.0 + by / length;
    for line in 0..lines {
        let cell = |k: usize| if in_u { (k, line) } else { (line, k) };
        let mut row: Vec<DVec4> = (from..=from + degree)
            .map(|k| {
                let (i, j) = cell(k);
                grid[i][j]
            })
            .collect();
        if !upper {
            row.reverse();
        }
        // De Casteljau über das Ende hinaus: das Stück von 0 bis `t`.
        let mut out = vec![row[0]];
        while row.len() > 1 {
            row = row.windows(2).map(|w| w[0].lerp(w[1], t)).collect();
            out.push(row[0]);
        }
        if !upper {
            out.reverse();
        }
        for (k, h) in out.into_iter().enumerate() {
            let (i, j) = cell(from + k);
            grid[i][j] = h;
        }
    }
    let (end, new) = if upper {
        (last, last + by)
    } else {
        (first, first - by)
    };
    knots
        .iter_mut()
        .filter(|k| **k == end)
        .for_each(|k| *k = new);
    let flat = || grid.iter().flatten();
    if flat().any(|h| h.w <= 0.0) {
        return None;
    }
    let (ku, kv) = if in_u {
        (knots, s.knots_v().knots().to_vec())
    } else {
        (s.knots_u().knots().to_vec(), knots)
    };
    NurbsSurface::new(
        s.degree_u(),
        s.degree_v(),
        ku,
        kv,
        nu,
        nv,
        flat().map(|h| h.truncate() / h.w).collect(),
        flat().map(|h| h.w).collect(),
    )
    .ok()
}

/// Fläche und Bereich, wie sie versetzt werden: geschlossene Richtungen ganz, Freiform wenn nötig
/// verlängert.
fn prepared(s: &Surface, mut range: UvRect) -> Result<(Surface, UvRect), OffsetError> {
    match s {
        Surface::Nurbs(d) => {
            let inside = |s: &Surface, range: &mut UvRect| {
                let Surface::Nurbs(d) = s else { return };
                let ((u0, u1), (v0, v1)) = d.surface().domain();
                (range.u0, range.u1) = (range.u0.max(u0), range.u1.min(u1));
                (range.v0, range.v1) = (range.v0.max(v0), range.v1.min(v1));
                if d.is_periodic_u() {
                    (range.u0, range.u1) = (u0, u1);
                }
                if d.is_periodic_v() {
                    (range.v0, range.v1) = (v0, v1);
                }
            };
            let ((u0, u1), (v0, v1)) = d.surface().domain();
            let over = |out: bool, closed: bool| out && !closed;
            let longer = over(range.u0 < u0 || range.u1 > u1, d.is_periodic_u())
                || over(range.v0 < v0 || range.v1 > v1, d.is_periodic_v());
            let s = if longer {
                let long = extended(d, range).map_err(OffsetError::Range)?;
                Surface::nurbs(long, d.is_periodic_u(), d.is_periodic_v())
                    .map_err(OffsetError::Range)?
            } else {
                s.clone()
            };
            inside(&s, &mut range);
            Ok((s, range))
        }
        Surface::EllipticCylinder { .. } | Surface::EllipticCone { .. } => {
            if range.u1 - range.u0 > TAU * (1.0 - 1e-12) {
                range.u1 = range.u0 + TAU;
            }
            let shape = s.elliptic_shape().ok_or(OffsetError::Inaccurate)?;
            let least = [range.v0, range.v1].map(|v| shape.radius + shape.slope * v);
            // In der Spitze gibt es keine Normale, dahinter zeigt sie zur anderen Seite.
            if least[0].min(least[1]) <= MIN_RADIUS {
                return Err(OffsetError::Pole);
            }
            Ok((s.clone(), range))
        }
        _ => Err(OffsetError::Inaccurate),
    }
}

/// Halbiert die gezeichneten Stücke.
fn halved(knots: &[f64], split: &[bool]) -> Vec<f64> {
    let mut out = vec![knots[0]];
    for (w, split) in knots.windows(2).zip(split) {
        if *split {
            out.push(0.5 * (w[0] + w[1]));
        }
        out.push(w[1]);
    }
    out
}

/// Stelle in einer Richtung, wie sie von einem Stück aus gesehen wird: Wert, Seite des Stücks
/// (±1) und seine Länge.
#[derive(Clone, Copy)]
struct Site {
    at: f64,
    side: f64,
    length: f64,
}

/// Kontrollreihe einer Richtung: Stelle und Abstand von ihr (0 oder ein Drittel des Stücks).
type Row = (Site, f64);

/// Versatzfläche mit ihren Ableitungen.
#[derive(Clone, Copy)]
struct Jet {
    p: DVec3,
    u: DVec3,
    v: DVec3,
    uv: DVec3,
}

/// Genaue Versatzfläche von `s` um `d` entlang der natürlichen Normale.
struct Exact<'a> {
    s: &'a Surface,
    d: f64,
    range: UvRect,
}

impl Exact<'_> {
    fn point(&self, u: f64, v: f64) -> DVec3 {
        self.s.point(u, v) + self.normal(u, v) * self.d
    }

    fn data(&self) -> Option<&NurbsSurfaceData> {
        match self.s {
            Surface::Nurbs(d) => Some(d),
            _ => None,
        }
    }

    /// Normale; am Pol und in der Spitze der Grenzwert.
    fn normal(&self, u: f64, v: f64) -> DVec3 {
        match self.data() {
            Some(_) if self.is_pole(v) => self.pole_normal(u, v),
            Some(d) => d.surface().normal(u, v),
            None => self.s.normal(u, v),
        }
    }

    fn is_pole(&self, v: f64) -> bool {
        self.data().is_some_and(|d| d.poles_v().contains(&v))
    }

    /// Grenzwert der Normale am Pol längs der Linie `u`.
    fn pole_normal(&self, u: f64, v: f64) -> DVec3 {
        let Some(d) = self.data() else {
            return DVec3::ZERO;
        };
        let knots = d.surface().knots_v().knots();
        let inner = |k: &&f64| (**k - v).abs() > 0.0;
        let next = if v == knots[0] {
            knots.iter().find(inner)
        } else {
            knots.iter().rev().find(inner)
        };
        let h = (next.copied().unwrap_or(v) - v) * DIFFERENCE;
        let n = |k: f64| d.surface().normal(u, v + k * h);
        (n(1.0) * 3.0 - n(2.0) * 3.0 + n(3.0)).normalize_or_zero()
    }

    /// An jedem Pol des Bereichs hat jede Richtung dieselbe Normale.
    fn check_poles(&self) -> Result<(), OffsetError> {
        for v in [self.range.v0, self.range.v1] {
            if !self.is_pole(v) {
                continue;
            }
            let at = |i: usize| self.range.u0 + (self.range.u1 - self.range.u0) * i as f64 / 12.0;
            let first = self.pole_normal(at(0), v);
            let same = |i| self.pole_normal(at(i), v).distance(first) <= SAME_NORMAL;
            if first == DVec3::ZERO || !(1..=12).all(same) {
                return Err(OffsetError::Pole);
            }
        }
        Ok(())
    }

    /// Normale und ihre Ableitung in u, abseits von Polen.
    fn turning(&self, u: f64, v: f64) -> (DVec3, DVec3) {
        let (m, mu) = match (self.data(), self.s.elliptic_shape()) {
            (Some(d), _) => {
                let s = d.surface().derivs(u, v, 2);
                let m = s[1][0].cross(s[0][1]);
                (m, s[2][0].cross(s[0][1]) + s[1][0].cross(s[1][1]))
            }
            (None, Some(e)) => {
                let (sin, cos) = u.sin_cos();
                let (x, y, z) = (e.frame.x, e.frame.y, e.frame.z);
                (
                    x * (e.ratio * cos) + y * sin - z * (e.slope * e.ratio),
                    y * cos - x * (e.ratio * sin),
                )
            }
            _ => (DVec3::ZERO, DVec3::ZERO),
        };
        let size = m.length();
        let n = m / size;
        (n, (mu - n * n.dot(mu)) / size)
    }

    /// Versatzfläche an einer Ecke, mit den Ableitungen aus dem Stück heraus gesehen.
    fn jet(&self, u: Site, v: Site) -> Jet {
        let Some(data) = self.data() else {
            // Oval: Längs v ist alles gerade.
            let e = self.s.elliptic_shape();
            let r = e.map_or(0.0, |e| e.radius + e.slope * v.at);
            let around = e.map_or(DVec3::ZERO, |e| {
                e.frame.y * (e.ratio * u.at.cos()) - e.frame.x * u.at.sin()
            });
            let (n, nu) = self.turning(u.at, v.at);
            return Jet {
                p: self.s.point(u.at, v.at) + n * self.d,
                u: around * r + nu * self.d,
                v: DVec3::ZERO,
                uv: DVec3::ZERO,
            };
        };
        // Ein Hauch in das Stück hinein: An den Knoten von `S` können die Ableitungen springen.
        let (iu, iv) = (
            u.at + u.side * u.length * 1e-9,
            v.at + v.side * v.length * 1e-9,
        );
        let s = data.surface().derivs(iu, iv, 2);
        let h = v.side * v.length * DIFFERENCE;
        // Ableitungen in v aus drei Stellen; am Pol beginnt die Reihe erst daneben.
        let pole = self.is_pole(v.at);
        let first = if pole { 1.0 } else { 0.0 };
        let row = [0.0, 1.0, 2.0].map(|k| self.turning(iu, iv + (first + k) * h));
        let slope = |f: &dyn Fn(usize) -> DVec3| {
            let w = if pole {
                [-2.5, 4.0, -1.5]
            } else {
                [-1.5, 2.0, -0.5]
            };
            (f(0) * w[0] + f(1) * w[1] + f(2) * w[2]) / h
        };
        let nv = slope(&|k| row[k].0);
        let nuv = slope(&|k| row[k].1);
        Jet {
            p: self.point(u.at, v.at),
            u: if pole {
                DVec3::ZERO
            } else {
                s[1][0] + row[0].1 * self.d
            },
            v: s[0][1] + nv * self.d,
            uv: s[1][1] + nuv * self.d,
        }
    }

    fn start_u(&self) -> Vec<f64> {
        let (a, b) = (self.range.u0, self.range.u1);
        match self.data() {
            Some(d) => between(d.surface().knots_u().knots(), a, b),
            None => {
                let n = ((b - a) / TAU * OVAL_START).ceil().max(1.0) as usize;
                (0..=n).map(|i| a + (b - a) * i as f64 / n as f64).collect()
            }
        }
    }

    fn start_v(&self) -> Vec<f64> {
        let (a, b) = (self.range.v0, self.range.v1);
        match self.data() {
            Some(d) => between(d.surface().knots_v().knots(), a, b),
            None => vec![a, b],
        }
    }

    /// Knoten von `S` im Inneren, an denen die Ableitung der Versatzfläche springt. Knickt dort
    /// schon `S`, ist es ein Fehler.
    fn breaks(&self, in_u: bool) -> Result<Vec<f64>, OffsetError> {
        const SITES: usize = 9;
        let Some(d) = self.data() else {
            return Ok(vec![]);
        };
        let s = d.surface();
        let (r, knots, degree) = if in_u {
            (self.range, s.knots_u().knots(), s.degree_u())
        } else {
            (self.range, s.knots_v().knots(), s.degree_v())
        };
        let ((a, b), (c, e)) = if in_u {
            ((r.u0, r.u1), (r.v0, r.v1))
        } else {
            ((r.v0, r.v1), (r.u0, r.u1))
        };
        let nodes = between(knots, a, b);
        let mut out = Vec::new();
        for w in nodes.windows(3) {
            let k = w[1];
            if knots.iter().filter(|x| **x == k).count() + 1 < degree {
                continue;
            }
            let mut jumps = false;
            for i in 0..SITES {
                let x = c + (e - c) * (i as f64 + 0.5) / SITES as f64;
                let across = Site {
                    at: x,
                    side: 1.0,
                    length: e - c,
                };
                let sides = [(-1.0, k - w[0]), (1.0, w[2] - k)].map(|(side, length)| {
                    let own = Site {
                        at: k,
                        side,
                        length,
                    };
                    let near = k + side * length * 1e-9;
                    if in_u {
                        (s.normal(near, x), self.jet(own, across).u)
                    } else {
                        (s.normal(x, near), self.jet(across, own).v)
                    }
                });
                if sides[0].0.distance(sides[1].0) > SAME_NORMAL {
                    return Err(OffsetError::Kink);
                }
                let size = sides[0].1.length().max(sides[1].1.length());
                jumps |= sides[0].1.distance(sides[1].1) > 1e-6 * size;
            }
            if jumps {
                out.push(k);
            }
        }
        Ok(out)
    }

    /// Annäherung auf den Knoten `us` und `vs`: je Stück kubisch mit den genauen Punkten und
    /// Ableitungen an den Ecken, bei Ovalen gerade in v.
    fn fit(
        &self,
        us: &[f64],
        vs: &[f64],
        breaks_u: &[f64],
        breaks_v: &[f64],
    ) -> Result<NurbsSurfaceData, OffsetError> {
        let (rows_u, knots_u) = rows(us, breaks_u);
        let straight = self.data().is_none();
        let (rows_v, knots_v) = if straight {
            let site = |at: f64| Site {
                at,
                side: 1.0,
                length: 1.0,
            };
            let (a, b) = (vs[0], vs[vs.len() - 1]);
            (vec![(site(a), 0.0), (site(b), 0.0)], vec![a, a, b, b])
        } else {
            rows(vs, breaks_v)
        };
        let mut control = Vec::with_capacity(rows_u.len() * rows_v.len());
        for (u, a) in &rows_u {
            budget::check().map_err(|_| OffsetError::Cancelled)?;
            for (v, b) in &rows_v {
                let j = self.jet(*u, *v);
                control.push(j.p + j.u * *a + j.v * *b + j.uv * (a * b));
            }
        }
        let (nu, nv) = (rows_u.len(), rows_v.len());
        // Nähte und Pole schließen genau, nicht nur bis auf Rundung.
        let closed = match self.data() {
            Some(d) => (d.is_periodic_u(), d.is_periodic_v()),
            None => (self.range.u1 - self.range.u0 == TAU, false),
        };
        for j in 0..nv {
            if closed.0 {
                control[(nu - 1) * nv + j] = control[j];
            }
        }
        for i in 0..nu {
            if closed.1 {
                control[i * nv + nv - 1] = control[i * nv];
            }
            for (j, v) in [(0, self.range.v0), (nv - 1, self.range.v1)] {
                if self.is_pole(v) {
                    control[i * nv + j] = control[j];
                }
            }
        }
        let weights = vec![1.0; control.len()];
        let degree_v = if straight { 1 } else { 3 };
        let s = NurbsSurface::new(3, degree_v, knots_u, knots_v, nu, nv, control, weights)
            .map_err(|_| OffsetError::TooExpensive)?;
        NurbsSurfaceData::new(s, closed.0, closed.1).map_err(OffsetError::Range)
    }

    /// Größter Abstand der Annäherung zur genauen Fläche an `sites` × `sites` inneren Stellen je
    /// Stück, Punkt gegen Punkt. Merkt die Stücke über `most` in der Richtung, die schlechter ist.
    #[allow(clippy::too_many_arguments)]
    fn measure(
        &self,
        fit: &NurbsSurfaceData,
        us: &[f64],
        vs: &[f64],
        sites: usize,
        most: f64,
        split_u: &mut [bool],
        split_v: &mut [bool],
    ) -> Result<f64, OffsetError> {
        let straight = self.data().is_none();
        let error = |u: f64, v: f64| fit.surface().point(u, v).distance(self.point(u, v));
        let inner = |a: f64, b: f64, i: usize| a + (b - a) * (i as f64 + 0.5) / sites as f64;
        let mut worst: f64 = 0.0;
        for (i, w) in us.windows(2).enumerate() {
            budget::check().map_err(|_| OffsetError::Cancelled)?;
            for (j, h) in vs.windows(2).enumerate() {
                let mut most_here: f64 = 0.0;
                for k in 0..sites {
                    let u = inner(w[0], w[1], k);
                    for l in 0..sites {
                        let v = inner(h[0], h[1], l);
                        most_here = most_here.max(error(u, v));
                        // Umgeklappt wäre sie eine andere Fläche, auch wenn sie nah liegt.
                        if fit.surface().normal(u, v).dot(self.normal(u, v)) < 0.5 {
                            most_here = f64::INFINITY;
                        }
                    }
                }
                // Auf den Knotenlinien zeigt sich nur der Fehler der anderen Richtung.
                let edge = |in_u: bool| {
                    let ends = if in_u { h } else { w };
                    let along = |k: usize, end: f64| match in_u {
                        true => error(inner(w[0], w[1], k), end),
                        false => error(end, inner(h[0], h[1], k)),
                    };
                    (0..sites)
                        .flat_map(|k| ends.iter().map(move |e| (k, *e)))
                        .map(|(k, e)| along(k, e))
                        .fold(0.0, f64::max)
                };
                let (eu, ev) = (edge(true), if straight { 0.0 } else { edge(false) });
                most_here = most_here.max(eu).max(ev);
                worst = worst.max(most_here);
                if most_here > most {
                    split_u[i] |= straight || eu >= 0.5 * ev;
                    split_v[j] |= !straight && ev >= 0.5 * eu;
                }
            }
        }
        Ok(worst)
    }
}

/// Die verschiedenen Knoten im Inneren von `a` bis `b`, mit beiden Enden.
fn between(knots: &[f64], a: f64, b: f64) -> Vec<f64> {
    let small = (b - a) * 1e-9;
    let mut out = vec![a];
    let inner = knots.iter().filter(|k| **k > a + small && **k < b - small);
    for k in inner {
        if out.last() != Some(k) {
            out.push(*k);
        }
    }
    out.push(b);
    out
}

/// Kontrollreihen und Knoten einer kubischen Richtung: an jedem Knoten je eine Reihe zu beiden
/// Seiten; an den Enden und an `breaks` dazu eine auf dem Knoten selbst.
fn rows(nodes: &[f64], breaks: &[f64]) -> (Vec<Row>, Vec<f64>) {
    let last = nodes.len() - 1;
    let (mut rows, mut knots) = (Vec::new(), vec![nodes[0]]);
    for (i, &at) in nodes.iter().enumerate() {
        let before = (i > 0).then(|| Site {
            at,
            side: -1.0,
            length: at - nodes[i - 1],
        });
        let after = (i < last).then(|| Site {
            at,
            side: 1.0,
            length: nodes[(i + 1).min(last)] - at,
        });
        let whole = before.is_none() || after.is_none() || breaks.contains(&at);
        rows.extend(before.map(|s| (s, -s.length / 3.0)));
        if whole {
            rows.extend(after.or(before).map(|s| (s, 0.0)));
        }
        rows.extend(after.map(|s| (s, s.length / 3.0)));
        knots.extend(std::iter::repeat_n(at, if whole { 3 } else { 2 }));
    }
    knots.push(nodes[last]);
    (rows, knots)
}
