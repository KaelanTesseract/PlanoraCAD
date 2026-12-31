use crate::geometry::{Curve, nurbs_divisions};
use planora_math::{DVec3, TAU};

/// Obergrenze für die Zahl der Stützstellen einer Abtastung (schützt vor riesigen Parameterbereichen).
pub(crate) const MAX_SAMPLES: usize = 4096;

/// Orientiertes Stück einer 3D-Kurve: Parameter `t0 → t1` (auch absteigend erlaubt).
#[derive(Clone, Debug)]
pub struct Seg {
    pub curve: Curve,
    pub t0: f64,
    pub t1: f64,
}

impl Seg {
    pub fn new(curve: Curve, t0: f64, t1: f64) -> Self {
        Self { curve, t0, t1 }
    }

    /// Kurvenparameter am Bruchteil `f` ∈ [0, 1] des Stücks.
    pub fn param(&self, f: f64) -> f64 {
        self.t0 + (self.t1 - self.t0) * f
    }

    pub fn at(&self, f: f64) -> DVec3 {
        self.curve.point(self.param(f))
    }

    pub fn start(&self) -> DVec3 {
        self.at(0.0)
    }

    pub fn end(&self) -> DVec3 {
        self.at(1.0)
    }

    pub fn reversed(&self) -> Seg {
        Seg {
            curve: self.curve.clone(),
            t0: self.t1,
            t1: self.t0,
        }
    }

    /// Teilstück zwischen den Bruchteilen `f0` und `f1`.
    pub fn sub(&self, f0: f64, f1: f64) -> Seg {
        Seg {
            curve: self.curve.clone(),
            t0: self.param_in_domain(f0),
            t1: self.param_in_domain(f1),
        }
    }

    /// Wie [`Seg::param`], bei offenen Freiformkurven aber nie außerhalb ihres Bereichs.
    ///
    /// `t0 + (t1 − t0) · f` landet auch bei `f = 1` durch Rundung oft ein ulp hinter dem Ende.
    /// Eine Kante mit so einem Parameter wiese die Eingangsprüfung der nächsten Rechnung ab. Für
    /// ein Stück im Bereich und `f` ∈ [0, 1] liegt der genaue Wert im Bereich; ein Überhang ist
    /// also immer reine Rundung und das Bereichsende der richtige Wert (derselbe Kurvenpunkt).
    /// Geschlossene Kurven dürfen über die Naht reichen und bleiben unverändert.
    fn param_in_domain(&self, f: f64) -> f64 {
        let t = self.param(f);
        let Some((a, b)) = self.curve.domain() else {
            return t;
        };
        let inside = |t: f64| (a..=b).contains(&t);
        if inside(t)
            || !(0.0..=1.0).contains(&f)
            || !(inside(self.t0) && inside(self.t1))
            || self.curve.period().is_some()
        {
            return t;
        }
        t.clamp(a, b)
    }

    /// Tangente in Laufrichtung des Stücks (nicht normiert).
    pub fn tangent_at(&self, f: f64) -> DVec3 {
        let d = self.curve.tangent(self.param(f));
        if self.t1 >= self.t0 { d } else { -d }
    }

    /// Länge, aus einem Streckenzug mit 48 Abschnitten geschätzt (Freiformkurven: mindestens
    /// 48, sonst nach ihrer Gestalt wie [`curve_sample_count`]).
    pub fn length(&self) -> f64 {
        let n = match self.curve {
            Curve::Nurbs(_) => curve_sample_count(&self.curve, self.t0, self.t1, 72, 48),
            _ => 48,
        };
        (0..n)
            .map(|i| {
                self.at(i as f64 / n as f64)
                    .distance(self.at((i + 1) as f64 / n as f64))
            })
            .sum()
    }

    /// Achsenparalleler Quader, der eine Freiformkurve sicher ganz enthält (Hülle der
    /// Kontrollpunkte: bei positiven Gewichten liegt die Kurve in deren konvexer Hülle, also auch
    /// jedes Stück). `None` für analytische Kurven (dort ist [`Seg::closest`] ohnehin billig).
    pub(crate) fn freeform_hull(&self) -> Option<(DVec3, DVec3)> {
        let Curve::Nurbs(c) = &self.curve else {
            return None;
        };
        Some(bounds(c.control_points().iter().copied()))
    }

    /// Quader, die das Stück einer Freiformkurve zusammen sicher enthalten: je Knotenabschnitt,
    /// den das Stück berührt, die Hülle der `p + 1` Kontrollpunkte, von denen die Kurve dort
    /// abhängt (bei positiven Gewichten liegt sie in deren konvexer Hülle; ohne Zerlegung, linear
    /// in der Zahl der Abschnitte). Reicht das Stück über den Bereich hinaus (gefaltete Parameter
    /// geschlossener Kurven), die Hülle der ganzen Kurve.
    pub(crate) fn piece_boxes(&self) -> Option<Vec<(DVec3, DVec3)>> {
        let Curve::Nurbs(c) = &self.curve else {
            return None;
        };
        let (lo, hi) = (self.t0.min(self.t1), self.t0.max(self.t1));
        let (a, b) = c.domain();
        if !(lo >= a && hi <= b) {
            return self.freeform_hull().map(|h| vec![h]);
        }
        let (knots, p, cp) = (c.knots().knots(), c.degree(), c.control_points());
        Some(
            (p..cp.len())
                .filter(|&k| knots[k] < knots[k + 1] && knots[k + 1] >= lo && knots[k] <= hi)
                .map(|k| bounds(cp[k - p..=k].iter().copied()))
                .collect(),
        )
    }

    /// Quader, der das Stück sicher enthält: Gerade über ihre Enden, Kreis und Ellipse über
    /// Mittelpunkt ± größte Halbachse, Freiformkurve über [`Seg::freeform_hull`] (billig).
    pub(crate) fn sound_box(&self) -> (DVec3, DVec3) {
        match &self.curve {
            Curve::Line { .. } => {
                let (a, b) = (self.start(), self.end());
                (a.min(b), b.max(a))
            }
            Curve::Circle { frame, radius } => (
                frame.origin - DVec3::splat(radius.abs()),
                frame.origin + DVec3::splat(radius.abs()),
            ),
            Curve::Ellipse {
                frame,
                major,
                minor,
            } => {
                let r = major.abs().max(minor.abs());
                (
                    frame.origin - DVec3::splat(r),
                    frame.origin + DVec3::splat(r),
                )
            }
            Curve::Nurbs(_) => self
                .freeform_hull()
                .unwrap_or((DVec3::splat(f64::NEG_INFINITY), DVec3::splat(f64::INFINITY))),
        }
    }

    /// Sicher weiter als `d` von `p` entfernt, ohne Suche: `p` liegt mehr als `d` neben der
    /// Hülle einer Freiformkurve. `false` heißt „nicht entschieden“.
    pub(crate) fn surely_farther(&self, p: DVec3, d: f64) -> bool {
        self.freeform_hull()
            .is_some_and(|(lo, hi)| box_distance(lo, hi, p) > d)
    }

    /// Wie [`Seg::within`], mit vorab berechneten [`Seg::piece_boxes`] (enger als die Hülle
    /// der ganzen Kurve; lohnt, wenn dasselbe Stück gegen viele Punkte geprüft wird).
    pub(crate) fn within_boxes(&self, boxes: Option<&[(DVec3, DVec3)]>, p: DVec3, d: f64) -> bool {
        !boxes.is_some_and(|bx| boxes_distance(bx, p) > d) && self.closest(p).1 <= d
    }

    /// Sicher weiter als `d` von `p` entfernt, ohne Suche: `p` liegt mehr als `d` (plus
    /// `SOUND_BOX_SLACK` gegen Rundung) neben [`Seg::sound_box`]. Gilt für alle Kurvenarten, weil
    /// der Quader das Stück sicher enthält; `false` heißt „nicht entschieden“.
    pub(crate) fn surely_beyond(&self, p: DVec3, d: f64) -> bool {
        let (lo, hi) = self.sound_box();
        box_distance(lo, hi, p) > d + SOUND_BOX_SLACK
    }

    /// Gleich `self.closest(p).1 <= d`, aber ohne die teure Suche, wenn die Hülle einer
    /// Freiformkurve schon zeigt, dass `p` weiter als `d` entfernt ist (Ergebnis gleich, weil der
    /// gefundene Abstand nie kleiner als der wahre ist).
    pub(crate) fn within(&self, p: DVec3, d: f64) -> bool {
        !self.surely_farther(p, d) && self.closest(p).1 <= d
    }

    /// Nächster Punkt des Stücks zu `p`: `(Bruchteil f, Abstand)`.
    /// Bei Geraden muss `dir` normiert sein (Länge 1).
    pub fn closest(&self, p: DVec3) -> (f64, f64) {
        if let Curve::Line { origin, dir } = &self.curve {
            let (lo, hi) = (self.t0.min(self.t1), self.t0.max(self.t1));
            let t = (p - *origin).dot(*dir).clamp(lo, hi);
            let span = self.t1 - self.t0;
            let f = if span.abs() < 1e-300 {
                0.0
            } else {
                (t - self.t0) / span
            };
            return (f, (self.curve.point(t) - p).length());
        }
        self.closest_among(&self.search_points(), p)
    }

    /// Stützpunkte der Suche in [`Self::closest`] (leer bei Geraden). Wer viele Punkte gegen
    /// dasselbe Stück prüft, berechnet sie einmal und nimmt [`Self::closest_among`]. Boolesche
    /// Operationen tun das nicht: Ihre Arbeitsgrenze zählt die Stützpunkte jeder Suche.
    pub fn search_points(&self) -> Vec<DVec3> {
        if matches!(self.curve, Curve::Line { .. }) {
            return Vec::new();
        }
        let n = curve_sample_count(&self.curve, self.t0, self.t1, 96, 8);
        (0..=n).map(|i| self.at(i as f64 / n as f64)).collect()
    }

    /// Wie [`Self::closest`] (gleiches Ergebnis) mit den Stützpunkten aus
    /// [`Self::search_points`].
    pub fn closest_among(&self, points: &[DVec3], p: DVec3) -> (f64, f64) {
        if points.is_empty() {
            return self.closest(p);
        }
        let n = points.len() - 1;
        let mut best = (0usize, f64::MAX);
        for (i, q) in points.iter().enumerate() {
            let d = (*q - p).length();
            if d < best.1 {
                best = (i, d);
            }
        }
        let lo = best.0.saturating_sub(1) as f64 / n as f64;
        let hi = (best.0 + 1).min(n) as f64 / n as f64;
        let found = golden_min(lo, hi, |f| (self.at(f) - p).length());
        // Vollkreis oder Vollellipse als ein Stück (Anfang = Ende): Stützstelle 0 und n sind
        // derselbe Punkt, bei Gleichstand gewinnt zufällig eine von beiden. Liegt `p` kurz vor
        // dem Ende, wäre sonst nur am Anfang gesucht und die Naht geliefert worden; deshalb auch
        // den Abschnitt am anderen Ende prüfen und das kleinere Minimum nehmen. Das alte Ergebnis
        // bleibt nur bei bitgleichem Abstand; liegt `p` genau auf der Naht, kann wegen Rundung
        // jetzt f ≈ 1 statt f ≈ 0 herauskommen (derselbe Punkt). Freiformkurven bleiben bewusst
        // bei der alten Suche (ihre Ablehnungen hängen daran).
        if matches!(self.curve, Curve::Circle { .. } | Curve::Ellipse { .. })
            && (best.0 == 0 || best.0 == n)
            && self.start().distance(self.end()) <= 1e-9
        {
            let (lo, hi) = if best.0 == 0 {
                ((n - 1) as f64 / n as f64, 1.0)
            } else {
                (0.0, 1.0 / n as f64)
            };
            let other = golden_min(lo, hi, |f| (self.at(f) - p).length());
            if other.1 < found.1 {
                return other;
            }
        }
        found
    }
}

/// Anzahl der Abschnitte für einen Parameterbereich: `per_turn` je Vollkreis, mindestens `min`,
/// höchstens [`MAX_SAMPLES`]. Nicht endliche Bereiche liefern `min`.
pub(crate) fn sample_count(t0: f64, t1: f64, per_turn: usize, min: usize) -> usize {
    let span = (t1 - t0).abs();
    if !span.is_finite() {
        return min;
    }
    let n = (span / (TAU / per_turn as f64)).ceil();
    (n as usize).clamp(min, MAX_SAMPLES)
}

/// Wie [`sample_count`], aber Freiformkurven nach ihrer Struktur ([`nurbs_divisions`] mit dem
/// Winkelschritt `TAU / per_turn`) statt nach der Breite des Parameterbereichs; ebenfalls
/// mindestens `min`, höchstens [`MAX_SAMPLES`]. Andere Kurven: genau `sample_count`.
pub(crate) fn curve_sample_count(
    curve: &Curve,
    t0: f64,
    t1: f64,
    per_turn: usize,
    min: usize,
) -> usize {
    match curve {
        Curve::Nurbs(c) => {
            nurbs_divisions(c, t0, t1, TAU / per_turn.max(1) as f64).clamp(min, MAX_SAMPLES)
        }
        _ => sample_count(t0, t1, per_turn, min),
    }
}

/// Dreht eine Schleife um: Reihenfolge umkehren und jedes Stück umdrehen.
pub fn reverse_loop(lp: &[Seg]) -> Vec<Seg> {
    lp.iter().rev().map(Seg::reversed).collect()
}

/// Goldener Schnitt: Minimum von `f` auf `[a, b]` → `(x, f(x))`.
pub(crate) fn golden_min(mut a: f64, mut b: f64, f: impl Fn(f64) -> f64) -> (f64, f64) {
    const R: f64 = 0.618_033_988_749_894_9;
    let mut c = b - R * (b - a);
    let mut d = a + R * (b - a);
    let (mut fc, mut fd) = (f(c), f(d));
    for _ in 0..80 {
        // `fc < fd` ist bei NaN falsch: dann läuft die Suche trotzdem endlich durch.
        if fc < fd {
            b = d;
            d = c;
            fd = fc;
            c = b - R * (b - a);
            fc = f(c);
        } else {
            a = c;
            c = d;
            fc = fd;
            d = a + R * (b - a);
            fd = f(d);
        }
    }
    let x = 0.5 * (a + b);
    (x, f(x))
}

/// Zuschlag auf Abstände zu [`Seg::sound_box`], damit Rundung beim Auswerten der Kurve eine
/// sichere Schranke nie umkehrt (Längen in mm, weit unter jeder Toleranz).
pub(crate) const SOUND_BOX_SLACK: f64 = 1e-9;

/// Abstand von `p` zum Quader `[lo, hi]` (0 innen).
pub(crate) fn box_distance(lo: DVec3, hi: DVec3, p: DVec3) -> f64 {
    (lo - p).max(p - hi).max(DVec3::ZERO).length()
}

/// Abstand zweier Quader (0, wenn sie sich überlappen).
pub(crate) fn box_gap(a: (DVec3, DVec3), b: (DVec3, DVec3)) -> f64 {
    (b.0 - a.1).max(a.0 - b.1).max(DVec3::ZERO).length()
}

/// Hüllquader von Punkten (leer: umgekehrter, unendlicher Quader).
fn bounds(points: impl Iterator<Item = DVec3>) -> (DVec3, DVec3) {
    points.fold(
        (DVec3::splat(f64::INFINITY), DVec3::splat(f64::NEG_INFINITY)),
        |(lo, hi), p| (lo.min(p), hi.max(p)),
    )
}

/// Kleinster Abstand von `p` zu einem der Quader (unendlich ohne Quader).
pub(crate) fn boxes_distance(boxes: &[(DVec3, DVec3)], p: DVec3) -> f64 {
    boxes
        .iter()
        .map(|(lo, hi)| box_distance(*lo, *hi, p))
        .fold(f64::INFINITY, f64::min)
}

/// Hüllquader mehrerer Quader (`None` ohne Quader).
pub(crate) fn union_box(boxes: &[(DVec3, DVec3)]) -> Option<(DVec3, DVec3)> {
    let first = *boxes.first()?;
    Some(
        boxes
            .iter()
            .fold(first, |(lo, hi), (a, b)| (lo.min(*a), hi.max(*b))),
    )
}

/// Zufallsstücke und -punkte für Vergleichstests (alter gegen neuen Weg).
#[cfg(test)]
pub(crate) mod testgen {
    use super::Seg;
    use crate::geometry::Curve;
    use planora_math::nurbs::NurbsCurve;
    use planora_math::{DVec3, Frame, Tolerance};
    use std::sync::Arc;

    /// Kleiner fester Zufallsgenerator (wiederholbar).
    pub(crate) struct Lcg(pub(crate) u64);
    impl Lcg {
        pub(crate) fn next(&mut self) -> f64 {
            self.0 = self
                .0
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (self.0 >> 11) as f64 / (1u64 << 53) as f64
        }

        fn point(&mut self, size: f64) -> DVec3 {
            DVec3::new(self.next(), self.next(), self.next()) * size
        }

        fn dir(&mut self) -> DVec3 {
            DVec3::new(self.next() - 0.5, self.next() - 0.5, self.next() - 0.5)
                .normalize_or(DVec3::X)
        }
    }

    /// `n` Stücke im Würfel `[0, 10]³`: reihum Gerade, Kreisbogen, Ellipsenbogen, NURBS-Kurve.
    pub(crate) fn random_segs(rng: &mut Lcg, n: usize) -> Vec<Seg> {
        (0..n)
            .map(|k| match k % 4 {
                0 => {
                    let (a, b) = (rng.point(10.0), rng.point(10.0));
                    let dir = (b - a).normalize_or(DVec3::X);
                    Seg::new(Curve::Line { origin: a, dir }, 0.0, a.distance(b))
                }
                1 => {
                    let frame = Frame::from_origin_normal(rng.point(10.0), rng.dir());
                    let t0 = rng.next() * 6.0;
                    Seg::new(
                        Curve::Circle {
                            frame,
                            radius: 0.5 + rng.next() * 3.0,
                        },
                        t0,
                        t0 + 0.3 + rng.next() * 4.0,
                    )
                }
                2 => {
                    let frame = Frame::from_origin_normal(rng.point(10.0), rng.dir());
                    let t0 = rng.next() * 6.0;
                    Seg::new(
                        Curve::Ellipse {
                            frame,
                            major: 1.0 + rng.next() * 3.0,
                            minor: 0.3 + rng.next(),
                        },
                        t0 + 0.3 + rng.next() * 4.0,
                        t0,
                    )
                }
                _ => {
                    let a = rng.point(10.0);
                    let cp: Vec<DVec3> = (0..4).map(|_| a + rng.point(4.0)).collect();
                    let c = NurbsCurve::new(
                        3,
                        vec![0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0],
                        cp,
                        vec![1.0; 4],
                    )
                    .unwrap();
                    let (t0, t1) = (rng.next() * 0.4, 0.6 + rng.next() * 0.4);
                    Seg::new(Curve::Nurbs(Arc::new(c)), t0, t1)
                }
            })
            .collect()
    }

    /// `n` Punkte: auf den Stücken, an ihren Enden, knapp neben ihnen (um `tol.linear` herum)
    /// und frei im Würfel.
    pub(crate) fn random_points(
        rng: &mut Lcg,
        segs: &[Seg],
        n: usize,
        tol: &Tolerance,
    ) -> Vec<DVec3> {
        let pick = |rng: &mut Lcg| segs[(rng.next() * segs.len() as f64) as usize].clone();
        (0..n)
            .map(|k| match k % 10 {
                0..=3 => pick(rng).at(rng.next()),
                4 => {
                    let s = pick(rng);
                    let end = if rng.next() < 0.5 { s.start() } else { s.end() };
                    end + rng.dir() * tol.linear * 8.0 * rng.next()
                }
                5 | 6 => {
                    let s = pick(rng);
                    let d = tol.linear * [0.5, 0.999, 1.0, 1.001, 2.0, 4.0][k / 10 % 6];
                    s.at(rng.next()) + rng.dir() * d
                }
                _ => rng.point(10.0),
            })
            .collect()
    }

    /// Stücke bitgleich (gleiche Kurve, `t0`, `t1`).
    pub(crate) fn same_segs(a: &[Seg], b: &[Seg]) -> bool {
        a.len() == b.len()
            && a.iter().zip(b).all(|(x, y)| {
                x.t0.to_bits() == y.t0.to_bits()
                    && x.t1.to_bits() == y.t1.to_bits()
                    && format!("{:?}", x.curve) == format!("{:?}", y.curve)
            })
    }
}

#[cfg(test)]
mod tests {
    use super::Seg;
    use super::testgen::{Lcg, random_points, random_segs};
    use crate::geometry::Curve;
    use planora_math::nurbs::NurbsCurve;
    use planora_math::{DVec3, TAU};

    /// Mit vorab berechneten Stützpunkten kommt bitgleich dasselbe heraus.
    #[test]
    fn closest_among_the_search_points_is_closest() {
        let mut rng = Lcg(7);
        let segs = random_segs(&mut rng, 60);
        let points = random_points(&mut rng, &segs, 80, &planora_math::Tolerance::default());
        for s in &segs {
            let search = s.search_points();
            for p in &points {
                assert_eq!(s.closest_among(&search, *p), s.closest(*p));
            }
        }
    }

    /// Teilstücke einer offenen Freiformkurve bleiben in deren Bereich, auch wo
    /// `t0 + (t1 − t0) · f` durch Rundung dahinter läge; alles andere bleibt bitgleich.
    #[test]
    fn pieces_of_an_open_spline_stay_in_its_domain() {
        let mut rng = Lcg(11);
        let mut rounded_out = 0;
        for _ in 0..2000 {
            let (a, b) = (2.0 * rng.next() - 1.0, 1.5 + 3.0 * rng.next());
            let pts = [DVec3::ZERO, DVec3::new(1.0, 2.0, 0.0), DVec3::X * 3.0];
            let c = NurbsCurve::natural_cubic(&pts, &[a, 0.5 * (a + b), b]).unwrap();
            let whole = Seg::new(Curve::nurbs(c), a, b);
            let f = rng.next();
            for s in [whole.reversed(), whole] {
                for (f0, f1) in [(0.0, 1.0), (0.0, f), (f, 1.0)] {
                    let piece = s.sub(f0, f1);
                    for (t, g) in [(piece.t0, f0), (piece.t1, f1)] {
                        let raw = s.param(g);
                        assert!((a..=b).contains(&t), "{t:?} außerhalb {a:?} … {b:?}");
                        if (a..=b).contains(&raw) {
                            assert_eq!(t.to_bits(), raw.to_bits());
                        } else {
                            rounded_out += 1;
                            assert!((t - raw).abs() <= 4.0 * f64::EPSILON * raw.abs().max(1.0));
                        }
                    }
                }
            }
        }
        assert!(
            rounded_out > 500,
            "Rundungsfall kaum getroffen: {rounded_out}"
        );
    }

    /// Bei einer geschlossenen Freiformkurve darf ein Teilstück weiter über die Naht reichen.
    #[test]
    fn pieces_of_a_closed_spline_may_cross_the_seam() {
        let c = NurbsCurve::elliptic_arc(DVec3::ZERO, DVec3::X * 3.0, DVec3::Y * 2.0, 0.0, TAU);
        let s = Seg::new(Curve::nurbs(c.unwrap()), 0.0, 1.0).sub(0.75, 1.25);
        assert_eq!((s.t0, s.t1), (0.75, 1.25));
    }
}
