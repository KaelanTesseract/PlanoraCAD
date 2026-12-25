//! Fußpunktsuche an einem Pol. Dort fällt die u-Richtung zu einem Punkt zusammen, eine Suche in
//! `(u, v)` ist singulär: Sie bleibt stehen oder springt auf die Gegenseite. Gesucht wird deshalb
//! in der Karte `c = (v − Pol) · T(u)` mit der Meridianrichtung `T` am Pol. In ihr ist die Fläche
//! glatt, auch über den Pol hinweg.

use super::NurbsSurfaceData;
use planora_math::DVec3;

/// Prüfstellen für die Meridianrichtung und Schritte ihrer Verfeinerung.
const MERIDIANS: usize = 16;
const MERIDIAN_STEPS: usize = 60;
/// Nähe zum Pol (Anteil der größten Rasterzelle) und Fußpunktabstand (Anteil des Polabstands), ab
/// denen auch auf gewöhnlichen Flächen am Pol nachgeprüft wird.
const NEAR_POLE: f64 = 0.1;
const DOUBT: f64 = 1e-6;
/// Abstand (mm) zum Pol, bis zu dem ein Fußpunkt als Pol gilt: so genau (`NURBS_EDGE_TOL`)
/// liegen Schnittkanten durch ihn.
const ON_POLE: f64 = 1e-5;
/// Schritte der Suche und Halbierungen je Schritt.
const STEPS: usize = 30;
const HALVINGS: usize = 12;

struct Chart<'a> {
    data: &'a NurbsSurfaceData,
    pv: f64,
    /// +1, wenn die Fläche oberhalb des Polwerts liegt, sonst −1.
    inward: f64,
    normal: DVec3,
    /// `T` an gleichmäßig verteilten Stellen.
    samples: Vec<(f64, DVec3)>,
}

impl<'a> Chart<'a> {
    fn new(data: &'a NurbsSurfaceData, pv: f64) -> Option<Self> {
        let ((u0, u1), (v0, _)) = data.surface.domain();
        let mut chart = Chart {
            data,
            pv,
            inward: if pv <= v0 { 1.0 } else { -1.0 },
            normal: DVec3::ZERO,
            samples: Vec::new(),
        };
        chart.samples = (0..=MERIDIANS)
            .map(|k| u0 + (u1 - u0) * k as f64 / MERIDIANS as f64)
            .map(|u| (u, chart.meridian(u)))
            .collect();
        let turn: DVec3 = chart.samples.windows(2).map(|w| w[0].1.cross(w[1].1)).sum();
        // Eine Spitze (Kegel, Spindel) hat keine Tangentialebene, aber eine Achse.
        chart.normal = turn.try_normalize()?;
        Some(chart)
    }

    fn meridian(&self, u: f64) -> DVec3 {
        self.data.surface.derivs(u, self.pv, 1)[0][1] * self.inward
    }

    fn flat(&self, p: DVec3) -> DVec3 {
        p - self.normal * self.normal.dot(p)
    }

    /// Parameter zum Kartenpunkt `c`; `None`, wenn in seine Richtung kein Meridian läuft.
    fn params(&self, c: DVec3) -> Option<(f64, f64)> {
        let side = |t: DVec3| self.normal.dot(t.cross(c));
        let (mut a, mut b) = self.samples.windows(2).find_map(|w| {
            let (sa, sb) = (side(w[0].1), side(w[1].1));
            let toward = w[0].1.dot(c) + w[1].1.dot(c) > 0.0;
            (toward && sa * sb <= 0.0 && sa != sb).then_some(((w[0].0, sa), (w[1].0, sb)))
        })?;
        // Regula falsi (Illinois): die Seite wechselt genau am gesuchten Meridian.
        let mut u = a.0;
        for _ in 0..MERIDIAN_STEPS {
            u = (a.0 * b.1 - b.0 * a.1) / (b.1 - a.1);
            let s = side(self.meridian(u));
            if s == 0.0 || (b.0 - a.0).abs() <= 1e-15 * (b.0.abs() + a.0.abs()) {
                break;
            }
            if s * b.1 < 0.0 {
                a = b;
            } else {
                a.1 *= 0.5;
            }
            let last = b.0;
            b = (u, s);
            if (last - u).abs() <= 1e-15 * u.abs() {
                break;
            }
        }
        let length = self.flat(self.meridian(u)).length();
        let (v0, v1) = self.data.surface.domain().1;
        let v = self.pv + self.inward * self.flat(c).length() / length;
        v.is_finite().then(|| (u, v.clamp(v0, v1)))
    }

    /// Kartenpunkt zu `(u, v)` und sein Newton-Schritt zum Fußpunkt von `p`.
    fn step(&self, p: DVec3, (u, v): (f64, f64)) -> Option<(DVec3, DVec3)> {
        let h = self.inward * (v - self.pv);
        let at_pole = self.data.surface.derivs(u, self.pv, 2);
        let (t, tu) = (at_pole[0][1] * self.inward, at_pole[1][1] * self.inward);
        let d = self.data.surface.derivs(u, v, 2);
        let (su, sv, r) = (d[1][0], d[0][1], p - d[0][0]);
        let (lu, lv) = (su.length(), sv.length());
        let n = su.cross(sv).try_normalize()?;
        // Auf Einheitslängen bezogen: Die Länge von `su` geht am Pol gegen null.
        let off = r.dot(n);
        let a = 1.0 - off * n.dot(d[2][0]) / (lu * lu);
        let b = su.dot(sv) / (lu * lv);
        let mixed = b - off * n.dot(d[1][1]) / (lu * lv);
        let e = 1.0 - off * n.dot(d[0][2]) / (lv * lv);
        let (gu, gv) = (r.dot(su) / lu, r.dot(sv) / lv);
        let solve = |a: f64, b: f64, e: f64| {
            let det = a * e - b * b;
            (det, (e * gu - b * gv) / det, (a * gv - b * gu) / det)
        };
        let (det, x, y) = solve(a, mixed, e);
        let (x, y) = if a > 0.0 && det > 0.0 {
            (x, y)
        } else {
            let (_, x, y) = solve(1.0, b, 1.0);
            (x, y)
        };
        let step = self.flat(tu * (h * x / lu) + t * (self.inward * y / lv));
        step.is_finite().then(|| (self.flat(t * h), step))
    }
}

impl NurbsSurfaceData {
    /// Liegt `p` so nah an einem Pol, dass ein Fußpunkt im Abstand `d` dort hängen geblieben oder
    /// auf die Gegenseite geraten sein kann? Kostet keine Auswertung.
    pub(super) fn pole_doubt(&self, p: DVec3, d: f64) -> bool {
        let g = self.grid();
        !self.at_rounding(p, d)
            && g.poles.iter().any(|pole| {
                let away = pole.distance(p);
                away <= NEAR_POLE * g.cell_reach && d >= DOUBT * away
            })
    }

    /// Ein Fußpunkt innerhalb von [`ON_POLE`] um einen Pol wird der Pol selbst: Wer Parameter
    /// verfolgt (Beschnitt, Boolesche Operationen), erkennt ihn an seinem Parameterwert.
    pub(super) fn on_pole(&self, p: DVec3, foot: (f64, f64, f64)) -> (f64, f64, f64) {
        let poles = &self.grid().poles;
        if !poles.iter().any(|q| q.distance(p) <= foot.2 + ON_POLE) {
            return foot;
        }
        let at = self.surface.point(foot.0, foot.1);
        self.poles_v
            .iter()
            .zip(poles)
            .find(|(_, q)| q.distance(at) <= ON_POLE)
            .map_or(foot, |(pv, q)| (foot.0, *pv, q.distance(p)))
    }

    /// Verbessert den Fußpunkt `best` an den Polen: Der Pol selbst ist ein Kandidat, von ihm aus
    /// führt die Suche in der Karte weiter. Nie ein schlechteres Ergebnis.
    pub(super) fn pole_check(&self, p: DVec3, mut best: (f64, f64, f64)) -> (f64, f64, f64) {
        for (&pv, &pole) in self.poles_v.iter().zip(&self.grid().poles) {
            let away = pole.distance(p);
            if away > self.grid().cell_reach || self.at_rounding(p, best.2) {
                continue;
            }
            // Auch am Pol selbst zählt der Meridian zu `p`: Aufrufer verfolgen `u` weiter.
            let chart = Chart::new(self, pv);
            let start = chart
                .as_ref()
                .and_then(|c| c.params(c.flat(p - pole)).map(|uv| (c, uv)));
            if away < best.2 {
                best = (start.as_ref().map_or(best.0, |s| s.1.0), pv, away);
            }
            let Some((chart, (u, v))) = start else {
                continue;
            };
            let mut here = (u, v, self.surface.point(u, v).distance(p));
            for _ in 0..STEPS {
                if self.at_rounding(p, here.2) {
                    break;
                }
                let Some((c, step)) = chart.step(p, (here.0, here.1)) else {
                    break;
                };
                let next = (0..HALVINGS).find_map(|k| {
                    let (u, v) = chart.params(c + step * 0.5_f64.powi(k as i32))?;
                    let d = self.surface.point(u, v).distance(p);
                    (d < here.2).then_some((u, v, d))
                });
                let Some(next) = next else {
                    break;
                };
                here = next;
            }
            if here.2 < best.2 {
                best = here;
            }
        }
        best
    }
}
