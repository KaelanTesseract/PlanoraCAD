//! TP 6 Task 2: Zufällige Körperpaare mit Freiformflächen, gerechnet als Differenz A − B.
//!
//! Körper A ist eine „Vase“ (Drehkörper aus einem natürlichen Spline, wie in `boolean_cancel` und
//! `nurbs_budget`), Körper B ein analytischer Grundkörper (Freiform–analytisch) oder eine zweite
//! Vase (Freiform–Freiform), zufällig gedreht und so verschoben, dass er A trifft. Gleiche
//! Zufallsfolge und Saat wie die Schnittprüfung in `nurbs_ssi_stress`.
//!
//! Ein Ergebnis ist entweder ein Fehler (abgelehnt) oder ein Körper, dessen Volumen zur
//! Bodenwahrheit passt (relative Abweichung höchstens `VOLUME_REL`). Bodenwahrheit: Integral in
//! den Zylinderkoordinaten von A über die Strahlen vom Drehachsenpunkt bis zur Wand von A; auf
//! jedem Strahl werden die Stücke in B (Vorzeichenwechsel der Abstandsfunktion von B,
//! nachgehalbiert) exakt abgezogen.
//!
//! Grenze dieser Prüfung: Sie sieht nur grobe Fehler (falsch zugeordnete Flächen, fehlende
//! Teile). Eine stille Lücke im µm-Bereich in einer Schnittkurve ändert das Volumen weit weniger als
//! `VOLUME_REL` und bleibt hier unsichtbar. Ein grüner Lauf heißt also nicht „lückenfrei“; das
//! prüfen `nurbs_ssi_stress` (`silent_gap`) und später die Vollständigkeitsprüfung (Task 7).

use planora_kernel::boolean::boolean;
use planora_kernel::{AnalyticKernel, BoolOp, Kernel, ProfileLoop, Segment, Solid, revolve};
use planora_math::nurbs::NurbsCurve;
use planora_math::{DMat3, DMat4, DVec2, DVec3, Frame, TAU, Tolerance};
use std::sync::Arc;

/// Zulässige relative Abweichung des Ergebnisvolumens von der Bodenwahrheit (Brief Task 2).
const VOLUME_REL: f64 = 1e-3;

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> f64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }
    fn range(&mut self, a: f64, b: f64) -> f64 {
        a + (b - a) * self.next()
    }
    fn unit(&mut self) -> DVec3 {
        loop {
            let v = DVec3::new(
                self.range(-1.0, 1.0),
                self.range(-1.0, 1.0),
                self.range(-1.0, 1.0),
            );
            if v.length() > 0.2 && v.length() < 1.0 {
                return v.normalize();
            }
        }
    }
}

/// Drehkörper um die z-Achse, Höhe `h`, Radius `r(z)` aus einem natürlichen Spline durch
/// `n` Punkte mit Radien in `[r0, r1]` und gleichen Höhenabständen.
struct Vase {
    spline: NurbsCurve,
    h: f64,
}

impl Vase {
    fn random(rng: &mut Rng, n: usize, h: f64, r0: f64, r1: f64) -> Vase {
        let pts: Vec<DVec3> = (0..n)
            .map(|i| DVec3::new(rng.range(r0, r1), h * i as f64 / (n - 1) as f64, 0.0))
            .collect();
        let params: Vec<f64> = (0..n).map(|i| i as f64).collect();
        let spline = NurbsCurve::natural_cubic(&pts, &params).unwrap();
        let v = Vase { spline, h };
        // Die Höhe ist linear im Parameter (Spline durch lineare Daten), der Radius bleibt positiv.
        let (t0, t1) = v.spline.domain();
        for i in 0..=100 {
            let z = h * i as f64 / 100.0;
            let p = v.spline.point(t0 + (t1 - t0) * z / h);
            assert!((p.y - z).abs() < 1e-9, "spline height is not linear");
            assert!(p.x > 0.3, "vase radius too small");
        }
        v
    }

    /// Radius der Wand auf Höhe `z` (`z` wird auf `[0, h]` beschnitten).
    fn radius(&self, z: f64) -> f64 {
        let (t0, t1) = self.spline.domain();
        let z = z.clamp(0.0, self.h);
        self.spline.point(t0 + (t1 - t0) * z / self.h).x
    }

    fn solid(&self) -> Solid {
        let (t0, t1) = self.spline.domain();
        let first = self.spline.point(t0);
        let last = self.spline.point(t1);
        let chain = ProfileLoop {
            start: DVec2::ZERO,
            segments: vec![
                Segment::Line {
                    to: DVec2::new(first.x, 0.0),
                },
                Segment::Nurbs {
                    curve: Arc::new(self.spline.clone()),
                },
                Segment::Line {
                    to: DVec2::new(0.0, last.y),
                },
            ],
        };
        revolve(
            &chain,
            &Frame::from_origin_normal(DVec3::ZERO, DVec3::Z),
            &Tolerance::default(),
        )
        .unwrap()
    }

    /// Abstandsähnliche Funktion (negativ innen, stetig) im eigenen Koordinatensystem.
    fn inside(&self, q: DVec3) -> f64 {
        let rho = q.x.hypot(q.y);
        (-q.z).max(q.z - self.h).max(rho - self.radius(q.z))
    }
}

/// Körper B in seinem eigenen Koordinatensystem (wie die Grundkörper des Kernels liegen).
enum Shape {
    Box(DVec3),
    Cylinder { r: f64, h: f64 },
    Sphere(f64),
    Cone { r: f64, h: f64 },
    Vase(Vase),
}

impl Shape {
    fn name(&self) -> &'static str {
        match self {
            Shape::Box(_) => "box",
            Shape::Cylinder { .. } => "cyl",
            Shape::Sphere(_) => "sphere",
            Shape::Cone { .. } => "cone",
            Shape::Vase(_) => "vase",
        }
    }

    fn solid(&self) -> Solid {
        let k = AnalyticKernel::default();
        match self {
            Shape::Box(s) => k.make_box(*s).unwrap(),
            Shape::Cylinder { r, h } => k.make_cylinder(*r, *h).unwrap(),
            Shape::Sphere(r) => k.make_sphere(*r).unwrap(),
            Shape::Cone { r, h } => k.make_cone(*r, *h).unwrap(),
            Shape::Vase(v) => v.solid(),
        }
    }

    /// Mittelpunkt, der auf den Zielpunkt in A gelegt wird.
    fn center(&self) -> DVec3 {
        match self {
            Shape::Box(s) => *s / 2.0,
            Shape::Cylinder { h, .. } => DVec3::Z * (h / 2.0),
            Shape::Sphere(_) => DVec3::ZERO,
            Shape::Cone { h, .. } => DVec3::Z * (h / 3.0),
            Shape::Vase(v) => DVec3::Z * (v.h / 2.0),
        }
    }

    /// Negativ innen, positiv außen, stetig.
    fn inside(&self, q: DVec3) -> f64 {
        match self {
            Shape::Box(s) => {
                let d = (q - *s / 2.0).abs() - *s / 2.0;
                d.x.max(d.y).max(d.z)
            }
            Shape::Cylinder { r, h } => (q.x.hypot(q.y) - r).max((q.z - h / 2.0).abs() - h / 2.0),
            Shape::Sphere(r) => q.length() - r,
            Shape::Cone { r, h } => {
                let rho = q.x.hypot(q.y);
                (rho - r * (1.0 - q.z / h)).max(-q.z).max(q.z - h)
            }
            Shape::Vase(v) => v.inside(q),
        }
    }
}

/// Ein Fall: A fest (Achse z, Boden im Ursprung), B mit `to_world` gelegt.
struct Case {
    a: Vase,
    b: Shape,
    to_world: DMat4,
}

fn random_case(rng: &mut Rng, k: usize, nn: bool) -> Case {
    let a = Vase::random(rng, 6, 6.0, 2.5, 4.0);
    let b = if nn {
        let h = rng.range(3.0, 8.0);
        Shape::Vase(Vase::random(rng, 5, h, 1.0, 2.2))
    } else {
        match k % 4 {
            0 => Shape::Box(DVec3::new(
                rng.range(1.0, 4.0),
                rng.range(1.0, 4.0),
                rng.range(1.0, 4.0),
            )),
            1 => Shape::Cylinder {
                r: rng.range(0.5, 2.0),
                h: rng.range(3.0, 10.0),
            },
            2 => Shape::Sphere(rng.range(0.8, 2.5)),
            _ => Shape::Cone {
                r: rng.range(1.0, 2.5),
                h: rng.range(2.0, 6.0),
            },
        }
    };
    let rot = DMat3::from_axis_angle(rng.unit(), rng.range(0.0, TAU));
    let (rho, th, z) = (
        rng.range(1.0, 4.0),
        rng.range(0.0, TAU),
        rng.range(0.5, 5.5),
    );
    let target = DVec3::new(rho * th.cos(), rho * th.sin(), z);
    let to_world = DMat4::from_translation(target)
        * DMat4::from_mat3(rot)
        * DMat4::from_translation(-b.center());
    Case { a, b, to_world }
}

/// Bodenwahrheit: Volumen von A ohne B, und das Volumen von A allein, beide mit demselben
/// Mittelpunktsraster über Höhe (`nz`) und Winkel (`nt`). Auf jedem Strahl wird die
/// Abstandsfunktion von B im Schritt `step` abgetastet; ihre Vorzeichenwechsel werden
/// nachgehalbiert und die Stücke in B exakt abgezogen (∫ ρ dρ).
fn truth(c: &Case, nz: usize, nt: usize, step: f64) -> (f64, f64) {
    let from_world = c.to_world.inverse();
    let g = |p: DVec3| c.b.inside(from_world.transform_point3(p));
    let (dz, dt) = (c.a.h / nz as f64, TAU / nt as f64);
    let (mut full, mut rest) = (0.0, 0.0);
    for iz in 0..nz {
        let z = (iz as f64 + 0.5) * dz;
        let r = c.a.radius(z);
        for it in 0..nt {
            let th = (it as f64 + 0.5) * dt;
            let dir = DVec3::new(th.cos(), th.sin(), 0.0);
            let at = |rho: f64| g(DVec3::new(0.0, 0.0, z) + dir * rho);
            let m = (r / step).ceil() as usize;
            let mut removed = 0.0;
            let mut prev = (0.0, at(0.0));
            let mut enter = (prev.1 < 0.0).then_some(0.0);
            for j in 1..=m {
                let rho = r * j as f64 / m as f64;
                let cur = (rho, at(rho));
                if (cur.1 < 0.0) != (prev.1 < 0.0) {
                    let (mut lo, mut hi) = (prev.0, cur.0);
                    for _ in 0..50 {
                        let mid = 0.5 * (lo + hi);
                        if (at(mid) < 0.0) == (prev.1 < 0.0) {
                            lo = mid;
                        } else {
                            hi = mid;
                        }
                    }
                    let x = 0.5 * (lo + hi);
                    match enter.take() {
                        Some(e) => removed += 0.5 * (x * x - e * e),
                        None => enter = Some(x),
                    }
                }
                prev = cur;
            }
            if let Some(e) = enter {
                removed += 0.5 * (r * r - e * e);
            }
            full += 0.5 * r * r * dt * dz;
            rest += (0.5 * r * r - removed) * dt * dz;
        }
    }
    (rest, full)
}

fn volume(s: &Solid) -> Result<f64, String> {
    planora_measure::mass_properties(s, 1e-6, &|| false)
        .map(|m| m.volume)
        .map_err(|e| format!("{e:?}"))
}

#[derive(Default, Debug)]
struct Stats {
    /// Ergebnis ein Körper, aber Volumen falsch (oder nicht messbar).
    wrong: usize,
    wrong_cases: Vec<usize>,
    /// je Paarart (Freiform–analytisch, Freiform–Freiform): abgelehnt / gesamt
    refused: [usize; 2],
    total: [usize; 2],
}

fn run_set(seed: u64, n_na: usize, n_nn: usize) -> Stats {
    let tol = Tolerance::default();
    let k = AnalyticKernel::default();
    let mut rng = Rng(seed);
    let mut st = Stats::default();
    for i in 0..n_na + n_nn {
        let nn = i >= n_na;
        let c = random_case(&mut rng, i, nn);
        let a = c.a.solid();
        let b = k.transform(&c.b.solid(), &c.to_world).unwrap();
        let (want, full) = truth(&c, 240, 480, 0.02);
        // Selbstprüfung der Bodenwahrheit am Körper A allein
        let va = volume(&a).unwrap();
        assert!(
            (full - va).abs() <= 1e-4 * va,
            "volume truth of A off: {full} vs {va}"
        );
        let kind = usize::from(nn);
        st.total[kind] += 1;
        let t = std::time::Instant::now();
        let r = boolean(&a, &b, BoolOp::Difference, &tol);
        let secs = t.elapsed().as_secs_f64();
        match r {
            Err(e) => {
                st.refused[kind] += 1;
                println!("{i} vase-{}: abgelehnt ({e}), {secs:.1} s", c.b.name());
            }
            Ok(s) => match volume(&s) {
                Ok(v) => {
                    let rel = (v - want).abs() / want;
                    if rel > VOLUME_REL {
                        st.wrong += 1;
                        st.wrong_cases.push(i);
                        println!(
                            "FALSCH {i} vase-{}: Volumen {v:.6}, Bodenwahrheit {want:.6} \
                             (A {va:.6}), relativ {rel:.1e}, {secs:.1} s",
                            c.b.name()
                        );
                    } else {
                        println!("{i} vase-{}: relativ {rel:.1e}, {secs:.1} s", c.b.name());
                    }
                }
                Err(e) => {
                    st.wrong += 1;
                    st.wrong_cases.push(i);
                    println!(
                        "FALSCH {i} vase-{}: Ergebnis nicht messbar ({e}), {secs:.1} s",
                        c.b.name()
                    );
                }
            },
        }
    }
    println!("{st:?}");
    st
}

/// Volumen von A − B gegen die Bodenwahrheit: 160 Freiform–analytisch- und 40
/// Freiform–Freiform-Fälle. Nur im Release-Build (etwa 6 min); gemessen: alle 200 Ergebnisse
/// Körper, größte relative Abweichung 2,7e-5 (das sagt nichts über µm-Lücken, siehe oben).
#[test]
#[ignore = "Belastungstest, nur mit --release --ignored (etwa 6 min)"]
fn random_freeform_differences_match_the_volume_truth() {
    let st = run_set(4242, 160, 40);
    assert_eq!(
        st.wrong, 0,
        "difference volume off the truth in cases {:?}",
        st.wrong_cases
    );
}
