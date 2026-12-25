//! Rahmen gestreckter Kugeln und Tori gegen unabhängig gerechnete Ausdehnungen. Ein Wert mit
//! `reached` steht im Fenster „Eigenschaften“ als genau; dann muss er es sein.

use planora_kernel::primitives::{make_box, make_sphere, make_torus};
use planora_kernel::{AnalyticKernel, BoolOp, Kernel, Solid};
use planora_math::{DMat4, DQuat, DVec3, TAU, Tolerance};
use planora_measure::{BodyMass, mass_properties};

const TOL: Tolerance = Tolerance {
    linear: 1e-6,
    angular: 1e-9,
};
const K: AnalyticKernel = AnalyticKernel { tolerance: TOL };
const NEAR: f64 = 1e-6;

/// Grobes Ziel für die Integrale: `reached` soll hier nur vom Rahmen abhängen.
fn mass(s: &Solid) -> BodyMass {
    mass_properties(s, 1e-3, &|| false).unwrap()
}

/// Zufall mit festem Startwert (SplitMix64).
struct Rng(u64);

impl Rng {
    fn f(&mut self, a: f64, b: f64) -> f64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        a + (b - a) * (z >> 11) as f64 / (1u64 << 53) as f64
    }

    fn dir(&mut self) -> DVec3 {
        loop {
            let v = DVec3::new(self.f(-1.0, 1.0), self.f(-1.0, 1.0), self.f(-1.0, 1.0));
            if (0.1..1.0).contains(&v.length()) {
                return v.normalize();
            }
        }
    }

    fn at(&mut self, r: f64) -> DVec3 {
        DVec3::new(self.f(-r, r), self.f(-r, r), self.f(-r, r))
    }

    /// Oft nur wenige Grad gekippt: Dann liegt der Hochpunkt nah am Pol.
    fn tilt(&mut self) -> DQuat {
        let small = self.f(0.0, 1.0) < 0.5;
        let angle = if small {
            self.f(1e-4, 0.15)
        } else {
            self.f(0.15, 3.0)
        };
        DQuat::from_axis_angle(self.dir(), angle)
    }

    fn factors(&mut self) -> DVec3 {
        let mut one = || self.f(-1.3, 1.3).exp();
        DVec3::new(one(), one(), one())
    }
}

/// Kugel oder Torus (`major == 0`: Kugel) um `center`, Achse `axis`.
#[derive(Clone, Copy, Debug)]
struct Round {
    major: f64,
    minor: f64,
    center: DVec3,
    turn: DQuat,
}

impl Round {
    fn random(r: &mut Rng, torus: bool) -> Round {
        let minor = r.f(1.0, 7.0);
        Round {
            major: if torus { minor * r.f(1.2, 3.0) } else { 0.0 },
            minor,
            center: r.at(5.0),
            turn: r.tilt(),
        }
    }

    fn solid(&self) -> Solid {
        let s = if self.major > 0.0 {
            make_torus(self.major, self.minor)
        } else {
            make_sphere(self.minor, &TOL).unwrap()
        };
        let pose = DMat4::from_rotation_translation(self.turn, self.center);
        s.transformed(&pose).unwrap()
    }

    /// Größtes `e · p` über den ganzen Körper.
    fn whole(&self, e: DVec3) -> f64 {
        let z = self.turn * DVec3::Z;
        self.center.dot(e) + self.major * e.cross(z).length() + self.minor
    }

    /// Größtes `e · p` über den Teil mit `n · p ≤ h`: der freie Hochpunkt, wenn er dort liegt,
    /// sonst der höchste Punkt der Schnittkurve mit der Ebene.
    fn cut(&self, e: DVec3, n: DVec3, h: f64) -> f64 {
        let inv = self.turn.inverse();
        let (e0, n0) = (inv * e, inv * n);
        let h0 = h - self.center.dot(n);
        let mut best = f64::NEG_INFINITY;
        let point = |u: f64, v: f64| {
            let radial = DVec3::new(u.cos(), u.sin(), 0.0);
            radial * (self.major + self.minor * v.cos()) + DVec3::Z * (self.minor * v.sin())
        };
        let mut take = |p: DVec3| {
            if p.dot(n0) <= h0 + 1e-12 {
                best = best.max(p.dot(e0));
            }
        };
        // Freie Hochpunkte (auch die der Innenseite).
        let u = e0.y.atan2(e0.x);
        let v = e0.z.atan2(e0.x.hypot(e0.y));
        take(point(u, v));
        take(point(u + 0.5 * TAU, 0.5 * TAU - v));
        // Schnittkurve: je `u` gilt `A cos v + B sin v = C`, zwei Lösungen.
        let on_curve = |u: f64, side: f64| -> Option<f64> {
            let a = self.minor * (n0.x * u.cos() + n0.y * u.sin());
            let b = self.minor * n0.z;
            let c = h0 - self.major * (n0.x * u.cos() + n0.y * u.sin());
            let q = c / a.hypot(b);
            (q.abs() <= 1.0).then(|| point(u, b.atan2(a) + side * q.acos()).dot(e0))
        };
        let count = 4000;
        for side in [1.0, -1.0] {
            let at = |k: usize| k as f64 * TAU / count as f64;
            for k in 0..count {
                let Some(f) = on_curve(at(k), side) else {
                    continue;
                };
                best = best.max(f);
                let next = |k: usize| on_curve(at(k), side).unwrap_or(f64::NEG_INFINITY);
                if next(k + 1) > f || next((k + count - 1) % count) > f {
                    continue;
                }
                // Dreiteilung um den besten Rasterpunkt.
                let step = TAU / count as f64;
                let (mut lo, mut hi) = (at(k) - step, at(k) + step);
                let value = |u: f64| on_curve(u, side).unwrap_or(f64::NEG_INFINITY);
                for _ in 0..80 {
                    let (x, y) = (lo + (hi - lo) / 3.0, hi - (hi - lo) / 3.0);
                    if value(x) < value(y) {
                        lo = x;
                    } else {
                        hi = y;
                    }
                }
                best = best.max(value(0.5 * (lo + hi)));
            }
        }
        best + self.center.dot(e)
    }
}

/// Rahmen nach dem Strecken um den Ursprung aus dem größten `e · p` je Richtung davor.
fn stretched(k: DVec3, support: impl Fn(DVec3) -> f64) -> (DVec3, DVec3) {
    let hi = DVec3::AXES.map(&support);
    let lo = DVec3::AXES.map(|e| -support(-e));
    (DVec3::from(lo) * k, DVec3::from(hi) * k)
}

/// Abweichung des Rahmens. Ohne `reached` zählt der Körper in `open`: Manchmal erreichen die
/// Randintegrale für Volumen und Fläche ihr Ziel nicht, der Rahmen stimmt trotzdem.
fn compare(m: &BodyMass, want: (DVec3, DVec3), open: &mut usize) -> f64 {
    *open += usize::from(!m.reached);
    let (lo, hi) = (m.bbox.0 - want.0, m.bbox.1 - want.1);
    lo.abs().max(hi.abs()).max_element()
}

#[test]
fn whole_stretched_spheres_and_tori_have_their_exact_size() {
    let mut r = Rng(1);
    let (mut wrong, mut open) = (Vec::new(), 0);
    for i in 0..120 {
        let round = Round::random(&mut r, i % 2 == 1);
        let k = r.factors();
        let s = round.solid().scaled(DVec3::ZERO, k).unwrap();
        let off = compare(&mass(&s), stretched(k, |e| round.whole(e)), &mut open);
        if off > NEAR {
            wrong.push(format!("{i}: {off:.2e} {round:?} {k}"));
        }
    }
    assert!(wrong.is_empty(), "{}\n{}", wrong.len(), wrong.join("\n"));
    assert!(open <= 24, "nicht gesichert: {open} von 120");
}

/// Körper unterhalb einer schrägen Ebene; `share` ist die Lage der Ebene zwischen Mitte und Rand.
fn below(round: &Round, n: DVec3, h: f64) -> Option<Solid> {
    let side = 200.0;
    let up = DQuat::from_rotation_arc(DVec3::Z, n);
    let corner = n * h - up * DVec3::new(0.5 * side, 0.5 * side, 0.0);
    let block = make_box(DVec3::splat(side), &TOL).unwrap();
    let block = block
        .transformed(&DMat4::from_rotation_translation(up, corner))
        .unwrap();
    K.boolean(&round.solid(), &block, BoolOp::Difference).ok()
}

fn trimmed(torus: bool, count: usize, seed: u64) {
    let mut r = Rng(seed);
    let (mut wrong, mut open, mut seen) = (Vec::new(), 0, 0);
    for i in 0..count {
        let round = Round::random(&mut r, torus);
        // Die Ebene geht oft knapp an einem Hochpunkt vorbei: Sie steht fast quer zu einer Achse.
        let n = if i % 2 == 0 {
            (DVec3::AXES[i % 3] + r.at(0.3)).normalize()
        } else {
            r.dir()
        };
        let reach = round.whole(n) - round.center.dot(n);
        let h = round.center.dot(n) + reach * r.f(-0.3, 0.97);
        let k = r.factors();
        let Some(s) = below(&round, n, h) else {
            continue;
        };
        for (s, k) in [
            (s.clone(), DVec3::ONE),
            (s.scaled(DVec3::ZERO, k).unwrap(), k),
        ] {
            seen += 1;
            let want = stretched(k, |e| round.cut(e, n, h));
            let off = compare(&mass(&s), want, &mut open);
            // Schnittkurven am Torus sind Näherungen innerhalb der Modelltoleranz; das Strecken
            // vergrößert ihre Abweichung mit.
            let rim = if torus { 1.0 + k.max_element() } else { 1.0 };
            if off > NEAR * rim {
                wrong.push(format!("{i}: {off:.2e} {round:?} n {n} h {h} k {k}"));
            }
        }
    }
    assert!(seen > count, "zu wenige Fälle: {seen}");
    assert!(wrong.is_empty(), "{}\n{}", wrong.len(), wrong.join("\n"));
    // Am angeschnittenen Torus verfehlen die Randintegrale ihr Ziel oft.
    let share = if torus { 2 } else { 5 };
    assert!(open * share <= seen, "nicht gesichert: {open} von {seen}");
}

#[test]
fn cut_stretched_spheres_have_their_exact_size() {
    trimmed(false, 50, 2);
}

#[test]
fn cut_stretched_tori_have_their_exact_size() {
    trimmed(true, 30, 3);
}

/// Aus der Gesamtprüfung: Der Rasterpunkt lag knapp neben der Fläche, der Rahmen war 0,18 mm zu
/// groß.
#[test]
fn a_box_minus_a_ball_is_not_too_large() {
    let corner = DVec3::new(3.0608, 1.3359, 1.3144);
    let block = make_box(DVec3::new(9.285, 9.992, 8.706), &TOL).unwrap();
    let block = block.transformed(&DMat4::from_translation(corner)).unwrap();
    let at = DVec3::new(3.8351, 2.4998, 0.8648);
    let ball = make_sphere(6.022, &TOL).unwrap();
    let ball = ball.transformed(&DMat4::from_translation(at)).unwrap();
    let s = K.boolean(&block, &ball, BoolOp::Difference).unwrap();
    let k = DVec3::new(0.7777, 0.8909, 1.6644);
    let m = mass(&s.scaled(DVec3::ZERO, k).unwrap());
    let size = m.bbox.1 - m.bbox.0;
    let want = DVec3::new(9.285, 9.992, 8.706) * k;
    assert!(m.reached);
    assert!((size - want).abs().max_element() < NEAR, "{size} {want}");
}

/// Aus der Gesamtprüfung: Nahe am Pol brach die Suche ab, der Rahmen war 0,012 mm zu klein.
#[test]
fn a_tilted_stretched_ball_is_not_too_small() {
    let (r, k) = (6.651, DVec3::new(3.6306, 1.0, 1.0));
    for degrees in 1..=8 {
        let turn = DMat4::from_axis_angle(
            DVec3::new(1.0, 2.0, 0.0).normalize(),
            f64::from(degrees).to_radians(),
        );
        let s = make_sphere(r, &TOL).unwrap().transformed(&turn).unwrap();
        let m = mass(&s.scaled(DVec3::ZERO, k).unwrap());
        assert!(m.reached);
        let off = (m.bbox.1 - k * r).abs().max((m.bbox.0 + k * r).abs());
        assert!(off.max_element() < NEAR, "{degrees}°: {off}");
    }
}
