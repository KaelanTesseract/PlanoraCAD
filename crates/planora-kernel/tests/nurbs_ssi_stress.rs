use planora_kernel::boolean::{
    NURBS_FIT_TOL, SsiOutcome, SsiSabotage, intersect_nurbs, set_ssi_sabotage_for_tests,
    ssi_restarts_for_tests,
};
use planora_kernel::{Curve, Surface};
use planora_math::nurbs::{NurbsCurve, NurbsSurface};
use planora_math::{DMat3, DVec3, Frame, PI, TAU, Tolerance};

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

fn place(rng: &mut Rng, s: NurbsSurface, pu: bool, pv: bool) -> Surface {
    let rot = DMat3::from_axis_angle(rng.unit(), rng.range(0.0, TAU));
    let t = DVec3::new(
        rng.range(-1.0, 1.0),
        rng.range(-1.0, 1.0),
        rng.range(-1.0, 1.0),
    );
    Surface::nurbs(s.transformed(|p| rot * p + t).unwrap(), pu, pv).unwrap()
}

fn nurbs_kind(rng: &mut Rng, k: usize) -> (String, Surface) {
    match k % 6 {
        0 => {
            let (r, h) = (rng.range(1.0, 3.0), rng.range(4.0, 10.0));
            let l = NurbsCurve::new(
                1,
                vec![0.0, 0.0, 1.0, 1.0],
                vec![DVec3::new(r, 0.0, -h / 2.0), DVec3::new(r, 0.0, h / 2.0)],
                vec![1.0; 2],
            )
            .unwrap();
            let s =
                NurbsSurface::revolve(&l, DVec3::ZERO, DVec3::Z, rng.range(0.0, TAU), TAU).unwrap();
            ("cyl".into(), place(rng, s, true, false))
        }
        1 => {
            let (r0, r1, h) = (
                rng.range(0.5, 2.0),
                rng.range(1.0, 3.5),
                rng.range(3.0, 8.0),
            );
            let l = NurbsCurve::new(
                1,
                vec![0.0, 0.0, 1.0, 1.0],
                vec![DVec3::new(r0, 0.0, -h / 2.0), DVec3::new(r1, 0.0, h / 2.0)],
                vec![1.0; 2],
            )
            .unwrap();
            let s =
                NurbsSurface::revolve(&l, DVec3::ZERO, DVec3::Z, rng.range(0.0, TAU), TAU).unwrap();
            ("cone".into(), place(rng, s, true, false))
        }
        2 => {
            let r = rng.range(1.0, 3.0);
            let c =
                NurbsCurve::elliptic_arc(DVec3::ZERO, DVec3::X * r, DVec3::Z * r, -PI / 2.0, PI)
                    .unwrap();
            let s =
                NurbsSurface::revolve(&c, DVec3::ZERO, DVec3::Z, rng.range(0.0, TAU), TAU).unwrap();
            ("sph".into(), place(rng, s, true, false))
        }
        3 => {
            let (big, r) = (rng.range(2.0, 4.0), rng.range(0.5, 1.2));
            let c = NurbsCurve::elliptic_arc(
                DVec3::X * big,
                DVec3::X * r,
                DVec3::Z * r,
                rng.range(0.0, TAU),
                TAU,
            )
            .unwrap();
            let s =
                NurbsSurface::revolve(&c, DVec3::ZERO, DVec3::Z, rng.range(0.0, TAU), TAU).unwrap();
            ("tor".into(), place(rng, s, true, true))
        }
        5 => {
            // Welle: 40 × 40 Kontrollpunkte über 6 × 6 mm, Höhe ±0,3
            let n = 40usize;
            let mut kn = vec![0.0; 4];
            for i in 1..=(n - 4) {
                kn.push(i as f64 / (n - 3) as f64);
            }
            kn.extend([1.0; 4]);
            let (fx, fy) = (rng.range(0.3, 1.2), rng.range(0.3, 1.2));
            let mut c = Vec::new();
            for i in 0..n {
                for j in 0..n {
                    let (x, y) = (i as f64 * 6.0 / 39.0 - 3.0, j as f64 * 6.0 / 39.0 - 3.0);
                    c.push(DVec3::new(
                        x,
                        y,
                        0.3 * (fx * x * 3.0).sin() * (fy * y * 3.0).cos(),
                    ));
                }
            }
            let s = NurbsSurface::new(3, 3, kn.clone(), kn, n, n, c, vec![1.0; n * n]).unwrap();
            ("wave40".into(), place(rng, s, false, false))
        }
        _ => {
            let n = 13usize;
            let mut kn = vec![0.0; 4];
            for i in 1..=(n - 4) {
                kn.push(i as f64 / (n - 3) as f64);
            }
            kn.extend([1.0; 4]);
            let mut c = Vec::new();
            for i in 0..n {
                for j in 0..n {
                    c.push(DVec3::new(
                        i as f64 * 6.0 / 12.0 - 3.0,
                        j as f64 * 6.0 / 12.0 - 3.0,
                        rng.range(-0.8, 0.8),
                    ));
                }
            }
            let s = NurbsSurface::new(3, 3, kn.clone(), kn, n, n, c, vec![1.0; n * n]).unwrap();
            ("bump".into(), place(rng, s, false, false))
        }
    }
}

fn analytic_kind(rng: &mut Rng, k: usize) -> (String, Surface) {
    let o = DVec3::new(
        rng.range(-1.5, 1.5),
        rng.range(-1.5, 1.5),
        rng.range(-1.5, 1.5),
    );
    let f = Frame::from_origin_normal(o, rng.unit());
    match k % 5 {
        0 => ("plane".into(), Surface::Plane { frame: f }),
        1 => (
            "sphere".into(),
            Surface::Sphere {
                frame: f,
                radius: rng.range(0.5, 4.0),
            },
        ),
        2 => (
            "cyl".into(),
            Surface::Cylinder {
                frame: f,
                radius: rng.range(0.5, 3.0),
            },
        ),
        3 => (
            "cone".into(),
            Surface::Cone {
                frame: f,
                radius: rng.range(0.5, 2.0),
                slope: rng.range(-0.6, 0.6),
            },
        ),
        _ => (
            "torus".into(),
            Surface::Torus {
                frame: f,
                major: rng.range(1.5, 3.5),
                minor: rng.range(0.3, 1.0),
            },
        ),
    }
}

/// Grenze für eine stille Lücke: Ein Kreuzungspunkt der Bodenwahrheit, der weiter als diese
/// Strecke von jeder ausgegebenen Kurve liegt, fehlt im Ergebnis. Deutlich unter der Größe der
/// beobachteten Lücken (1e-3 … 3e-3 mm), deutlich über der Kurvengenauigkeit `NURBS_FIT_TOL`.
const GAP_TOL: f64 = 10.0 * NURBS_FIT_TOL;

/// Ein verfeinerter Kreuzungspunkt liegt auf beiden Flächen, wenn beide Implizitfunktionen
/// betragsmäßig darunter bleiben: weit unter `GAP_TOL`, damit die Lückenmessung nicht vom
/// Verfeinern abhängt.
const ON_BOTH: f64 = 1e-3 * GAP_TOL;

/// Newton auf die beiden Implizitfunktionen F_a, F_b (Gradienten aus zentralen Differenzen,
/// Schritt kleinster Länge, der beide linearisierten Gleichungen erfüllt). `Some` nur, wenn der
/// Punkt danach auf beiden Flächen liegt (|F| ≤ `ON_BOTH`) und dabei höchstens `GAP_TOL` gewandert
/// ist; sonst (Newton läuft weg, Punkt fällt aus einer Fläche, Flächen berühren sich) `None`.
fn refine(a: &Surface, b: &Surface, x0: DVec3) -> Option<DVec3> {
    // Differenzenschritt: klein gegen die Krümmungsradien (≥ 0,3 mm), groß gegen die Rundung
    let h = 1e-6;
    let grad = |s: &Surface, x: DVec3| {
        DVec3::new(
            s.implicit(x + DVec3::X * h) - s.implicit(x - DVec3::X * h),
            s.implicit(x + DVec3::Y * h) - s.implicit(x - DVec3::Y * h),
            s.implicit(x + DVec3::Z * h) - s.implicit(x - DVec3::Z * h),
        ) / (2.0 * h)
    };
    let mut x = x0;
    for _ in 0..12 {
        let (fa, fb) = (a.implicit(x), b.implicit(x));
        if fa.abs().max(fb.abs()) <= 1e-3 * ON_BOTH {
            break;
        }
        let (ga, gb) = (grad(a, x), grad(b, x));
        // (J Jᵀ) λ = −F, Δx = Jᵀ λ mit J = [ga; gb]
        let (m11, m12, m22) = (ga.dot(ga), ga.dot(gb), gb.dot(gb));
        let det = m11 * m22 - m12 * m12;
        if det.is_nan() || det <= 1e-12 * m11 * m22 {
            return None;
        }
        let l1 = (-fa * m22 + fb * m12) / det;
        let l2 = (-fb * m11 + fa * m12) / det;
        x += ga * l1 + gb * l2;
        if !x.is_finite() || x.distance(x0) > GAP_TOL {
            return None;
        }
    }
    (a.implicit(x).abs().max(b.implicit(x).abs()) <= ON_BOTH).then_some(x)
}

/// Bodenwahrheit auf einem `n × n`-Raster von a: Kreuzungen von F_b (auf |F_b| < 1e-6
/// nachgehalbiert, dann mit [`refine`] auf beide Flächen gezogen), ihr kleinster Schnittwinkel und
/// die Zahl der Kreuzungen, die sich nicht verfeinern ließen, und die Zahl der Sprünge: Stellen,
/// an denen F_b nach dem Halbieren nicht nahe 0 ist (F_b springt dort, etwa neben dem Rand einer
/// Freiformfläche b). Sprünge auf dem Rand von b sind keine Kreuzungen; die übrigen meldet
/// `Truth::inner_jumps`.
///
/// Blinder Fleck: Kreuzt die Schnittkurve dieselbe Rasterkante zweimal (zwei Äste in einer
/// Zelle, etwa ein kleiner Ast dicht neben einem anderen), heben sich die Vorzeichenwechsel auf
/// und keiner wird gefunden. Diese Fehlerform prüft `a_small_loop_next_to_a_closed_loop_is_found`
/// gezielt.
fn truth(a: &Surface, b: &Surface, n: usize) -> Truth {
    let Surface::Nurbs(d) = a else { panic!() };
    let ((u0, u1), (v0, v1)) = d.surface().domain();
    let at = |i: usize, j: usize| {
        (
            u0 + (u1 - u0) * i as f64 / n as f64,
            v0 + (v1 - v0) * j as f64 / n as f64,
        )
    };
    let f: Vec<Vec<f64>> = (0..=n)
        .map(|i| {
            (0..=n)
                .map(|j| {
                    let (u, v) = at(i, j);
                    b.implicit(d.point(u, v))
                })
                .collect()
        })
        .collect();
    let mut pts = Vec::new();
    let mut min_angle = f64::INFINITY;
    let mut rejected = 0;
    let (mut jumps, mut inner_jumps, mut border_hit, mut border_clear) = (0, 0, 0, 0);
    let mut border_open = Vec::new();
    for i in 0..=n {
        for j in 0..=n {
            for (i2, j2) in [(i + 1, j), (i, j + 1)] {
                if i2 > n || j2 > n {
                    continue;
                }
                let (fa, fb) = (f[i][j], f[i2][j2]);
                if fa * fb < 0.0 {
                    let (ua, va) = at(i, j);
                    let (ub, vb) = at(i2, j2);
                    let g = |s: f64| {
                        let (u, v) = (ua + (ub - ua) * s, va + (vb - va) * s);
                        b.implicit(d.point(u, v))
                    };
                    let (mut lo, mut hi) = (0.0, 1.0);
                    for _ in 0..50 {
                        let m = 0.5 * (lo + hi);
                        if (g(m) < 0.0) == (fa < 0.0) {
                            lo = m
                        } else {
                            hi = m
                        }
                    }
                    let s = 0.5 * (lo + hi);
                    let (u, v) = (ua + (ub - ua) * s, va + (vb - va) * s);
                    let x = d.point(u, v);
                    if b.implicit(x).abs() > 1e-6 {
                        jumps += 1;
                        match rate_border_jump(a, b, x) {
                            BorderJump::Inner => inner_jumps += 1,
                            BorderJump::Hit(y) => {
                                border_hit += 1;
                                pts.push(y);
                            }
                            BorderJump::Clear => border_clear += 1,
                            BorderJump::Open(y) => border_open.push(y),
                        }
                        continue;
                    }
                    let Some(x) = refine(a, b, x) else {
                        rejected += 1;
                        continue;
                    };
                    let na = d.normal(u, v);
                    let (bu, bv) = b.project(x);
                    let nb = b.normal(bu, bv);
                    let ang = na.dot(nb).abs().clamp(0.0, 1.0).acos();
                    min_angle = min_angle.min(ang);
                    pts.push(x);
                }
            }
        }
    }
    Truth {
        pts,
        min_angle,
        rejected,
        jumps,
        inner_jumps,
        border_hit,
        border_clear,
        border_open,
    }
}

/// Bewertung eines Sprungs von F_b (siehe [`rate_border_jump`]).
enum BorderJump {
    /// Fußpunkt nicht auf einem Rand von b: ungeklärter Sprung im Inneren.
    Inner,
    /// Auf einer Randkurve von b liegt ein Punkt auf a (|F_a| ≤ `ON_BOTH`): echte Kreuzung.
    Hit(DVec3),
    /// Keine Kreuzung gefunden, und der Randfußpunkt liegt weiter als `GAP_TOL` neben a.
    Clear,
    /// Keine Kreuzung gefunden, aber der Randfußpunkt liegt höchstens `GAP_TOL` neben a: Dort
    /// muss ein Kurvenende der Ausgabe liegen (prüft `run_set`).
    Open(DVec3),
}

/// Randkurven von b durch den Fußpunkt von `p`: (u fest?, fester Wert, Parameter des Fußpunkts
/// auf der Randkurve, Parameterbereich). Leer, wenn der Fußpunkt auf keinem Rand liegt.
fn borders(s: &Surface, p: DVec3) -> Vec<(bool, f64, f64, f64, f64)> {
    let Surface::Nurbs(d) = s else {
        return Vec::new();
    };
    let ((u0, u1), (v0, v1)) = d.surface().domain();
    let (u, v) = d.project(p);
    let near = |x: f64, a: f64, b: f64| (x - a).min(b - x) < 1e-6 * (b - a);
    let side = |x: f64, a: f64, b: f64| if x - a < b - x { a } else { b };
    let mut out = Vec::new();
    if !d.is_periodic_u() && near(u, u0, u1) {
        out.push((true, side(u, u0, u1), v, v0, v1));
    }
    if !d.is_periodic_v() && near(v, v0, v1) {
        out.push((false, side(v, v0, v1), u, u0, u1));
    }
    out
}

/// Bewertet einen Sprung von F_b am Punkt `x` auf a. Ein Sprung entsteht neben dem Rand einer
/// Freiformfläche b, wo der Abstand das Vorzeichen wechselt, ohne durch 0 zu gehen. Endet die
/// Schnittkurve dort am Rand von b, liegt der Endpunkt auf der Randkurve: Newton auf F_a entlang
/// jeder Randkurve durch den Fußpunkt von `x` sucht ihn.
fn rate_border_jump(a: &Surface, b: &Surface, x: DVec3) -> BorderJump {
    let Surface::Nurbs(d) = b else {
        return BorderJump::Inner;
    };
    let bs = borders(b, x);
    let Some(&(fu0, fx0, t00, _, _)) = bs.first() else {
        return BorderJump::Inner;
    };
    let along = |fix_u: bool, fixed: f64, t: f64| {
        if fix_u {
            d.point(fixed, t)
        } else {
            d.point(t, fixed)
        }
    };
    for &(fix_u, fixed, t0, lo, hi) in &bs {
        let g = |t: f64| a.implicit(along(fix_u, fixed, t));
        let h = 1e-7 * (hi - lo);
        let mut t = t0;
        for _ in 0..40 {
            let gt = g(t);
            if gt.abs() <= 1e-3 * ON_BOTH {
                break;
            }
            let dg =
                (g((t + h).min(hi)) - g((t - h).max(lo))) / ((t + h).min(hi) - (t - h).max(lo));
            if !(dg.is_finite() && dg != 0.0) {
                break;
            }
            t = (t - gt / dg).clamp(lo, hi);
        }
        if g(t).abs() <= ON_BOTH {
            return BorderJump::Hit(along(fix_u, fixed, t));
        }
    }
    let foot = along(fu0, fx0, t00);
    if a.implicit(foot).abs() > GAP_TOL {
        BorderJump::Clear
    } else {
        BorderJump::Open(foot)
    }
}

/// Ergebnis von [`truth`].
struct Truth {
    pts: Vec<DVec3>,
    min_angle: f64,
    rejected: usize,
    jumps: usize,
    inner_jumps: usize,
    border_hit: usize,
    border_clear: usize,
    border_open: Vec<DVec3>,
}

/// Absichtlich verfälschte Ausgabe für den Selbsttest des Lückenmelders.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Sabotage {
    /// Ausgabe unverändert (alle normalen Läufe).
    Off,
    /// Die erste Kurve weglassen.
    DropCurve,
    /// Aus der ersten Kurve 1 % des Parameterbereichs in der Mitte ausschneiden.
    CutMiddle,
}

/// Abstand von `x` zur Kurve `c`, deren Punkte `samples` (Parameter, Punkt) gleichmäßig im
/// Parameter abtasten: Goldener Schnitt auf beiden Nachbarintervallen jedes Abtastpunkts, der um
/// höchstens den größten Abtastabstand weiter weg liegt als der nächste. So zählt auch das
/// zweite Ende einer geschlossenen Kurve, deren erster und letzter Abtastpunkt zusammenfallen.
fn curve_distance(c: &Curve, samples: &[(f64, DVec3)], x: DVec3) -> f64 {
    let d: Vec<f64> = samples.iter().map(|(_, p)| p.distance(x)).collect();
    let d0 = d.iter().copied().fold(f64::INFINITY, f64::min);
    let spacing = samples
        .windows(2)
        .map(|w| w[0].1.distance(w[1].1))
        .fold(0.0, f64::max);
    let f = |t: f64| c.point(t).distance(x);
    let golden = |mut lo: f64, mut hi: f64| {
        let g = 0.5 * (5f64.sqrt() - 1.0);
        let (mut t1, mut t2) = (hi - g * (hi - lo), lo + g * (hi - lo));
        let (mut f1, mut f2) = (f(t1), f(t2));
        for _ in 0..80 {
            if f1 < f2 {
                hi = t2;
                (t2, f2) = (t1, f1);
                t1 = hi - g * (hi - lo);
                f1 = f(t1);
            } else {
                lo = t1;
                (t1, f1) = (t2, f2);
                t2 = lo + g * (hi - lo);
                f2 = f(t2);
            }
        }
        f1.min(f2)
    };
    let mut best = d0;
    for i in 0..samples.len() {
        if d[i] > d0 + spacing {
            continue;
        }
        if i > 0 {
            best = best.min(golden(samples[i - 1].0, samples[i].0));
        }
        if i + 1 < samples.len() {
            best = best.min(golden(samples[i].0, samples[i + 1].0));
        }
    }
    best
}

/// Liegt `p` auf dem Rand des Parameterbereichs von `s` (nur Freiformflächen, nur nicht
/// periodische Richtungen; analytische Flächen sind unbegrenzt)?
fn on_border(s: &Surface, p: DVec3) -> bool {
    let Surface::Nurbs(d) = s else { return false };
    let ((u0, u1), (v0, v1)) = d.surface().domain();
    let (u, v) = d.project(p);
    let near = |x: f64, a: f64, b: f64| (x - a).min(b - x) < 1e-6 * (b - a);
    (!d.is_periodic_u() && near(u, u0, u1)) || (!d.is_periodic_v() && near(v, v0, v1))
}

/// Auswertung einer Zufallsmenge.
#[derive(Default, Debug)]
struct Stats {
    /// Falsch: Rasterkreuzung weiter als 0,05 mm von jeder Kurve, Kurvenpunkt (`samples` je Kurve)
    /// mehr als `NURBS_FIT_TOL` neben einer Fläche oder `None` trotz Kreuzung.
    wrong: usize,
    /// je Paarart (Freiform–analytisch, Freiform–Freiform): abgelehnt / gesamt, und bei
    /// Schnittwinkel über 10°: abgelehnt / gesamt
    refused: [usize; 2],
    total: [usize; 2],
    refused_steep: [usize; 2],
    steep: [usize; 2],
    /// Stille Lücken: Kreuzungspunkte der Bodenwahrheit weiter als `GAP_TOL` von jeder
    /// ausgegebenen Kurve (Summe über alle Fälle), und die Fälle, in denen das vorkommt.
    silent_gap: usize,
    gap_cases: Vec<usize>,
    /// Rasterkreuzungen, die sich nicht auf beide Flächen verfeinern ließen.
    unrefined: usize,
    /// Sprünge von F_b, davon: nicht auf dem Rand von b (ungeklärt), am Rand mit gefundener
    /// Kreuzung (als Kreuzung gemessen), am Rand weit neben a, am Rand nahe a mit Kurvenende
    /// innerhalb `GAP_TOL`, am Rand nahe a ohne Kurvenende (auch in `silent_gap` gezählt).
    jumps: usize,
    inner_jumps: usize,
    border_hit: usize,
    border_clear: usize,
    border_end: usize,
    border_missing: usize,
    /// Randsprünge nahe a in abgelehnten Fällen (keine Ausgabe zum Messen).
    border_refused: usize,
    /// TP 6 Task 7: Fälle, in denen die Vollständigkeitsprüfung des Rechners einen zweiten
    /// Versuch auslöste, und davon die mit der Meldung `kernel-ssi-incomplete`.
    restarts: usize,
    incomplete: usize,
}

/// `n_na` Fälle Freiform–analytisch und `n_nn` Fälle Freiform–Freiform aus dem Zufallsgenerator
/// mit `seed`, Bodenwahrheit auf einem `grid × grid`-Raster, `samples` Prüfpunkte je Kurve.
/// `sabotage` verfälscht die Ausgabe absichtlich (nur für den Selbsttest, sonst `Sabotage::Off`).
fn run_set(
    seed: u64,
    n_na: usize,
    n_nn: usize,
    grid: usize,
    samples: usize,
    sabotage: Sabotage,
) -> Stats {
    let tol = Tolerance::default();
    let mut rng = Rng(seed);
    let mut st = Stats::default();
    for k in 0..n_na + n_nn {
        let nn = k >= n_na;
        let (na, a) = nurbs_kind(&mut rng, k);
        let (nb, b) = if nn {
            nurbs_kind(&mut rng, k / 5 + k)
        } else {
            analytic_kind(&mut rng, k / 5 + k)
        };
        let before = ssi_restarts_for_tests();
        let r = intersect_nurbs(&a, &b, &tol);
        if ssi_restarts_for_tests() > before {
            st.restarts += 1;
            println!("{k} {na}-{nb}: zweiter Versuch der Vollständigkeitsprüfung");
        }
        if matches!(&r, SsiOutcome::Unsupported(m) if *m == planora_i18n::tr!("kernel-ssi-incomplete"))
        {
            st.incomplete += 1;
        }
        let Truth {
            pts: cross,
            min_angle: ang,
            rejected,
            jumps,
            inner_jumps,
            border_hit,
            border_clear,
            border_open,
        } = truth(&a, &b, grid);
        st.unrefined += rejected;
        st.jumps += jumps;
        st.inner_jumps += inner_jumps;
        st.border_hit += border_hit;
        st.border_clear += border_clear;
        if rejected > 0 || inner_jumps > 0 {
            println!(
                "{k} {na}-{nb}: {rejected} Rasterkreuzungen nicht verfeinert, \
                 {inner_jumps} Sprünge von F_b im Inneren"
            );
        }
        if let SsiOutcome::Curves(cs) = &r {
            // Kurvenstücke (Kurve, Parameterbereich), gegebenenfalls verfälscht
            let mut pieces: Vec<(&Curve, f64, f64)> = cs
                .iter()
                .map(|c| {
                    let (t0, t1) = c.domain().unwrap();
                    (c, t0, t1)
                })
                .collect();
            match sabotage {
                Sabotage::Off => {}
                Sabotage::DropCurve => {
                    if !pieces.is_empty() {
                        pieces.remove(0);
                    }
                }
                Sabotage::CutMiddle => {
                    if let Some(&(c, t0, t1)) = pieces.first() {
                        let (m, h) = (0.5 * (t0 + t1), 0.005 * (t1 - t0));
                        pieces[0] = (c, t0, m - h);
                        pieces.push((c, m + h, t1));
                    }
                }
            }
            let sampled: Vec<Vec<(f64, DVec3)>> = pieces
                .iter()
                .map(|&(c, t0, t1)| {
                    (0..=samples)
                        .map(|i| {
                            let t = t0 + (t1 - t0) * i as f64 / samples as f64;
                            (t, c.point(t))
                        })
                        .collect()
                })
                .collect();
            let dist: Vec<f64> = cross
                .iter()
                .map(|x| {
                    pieces
                        .iter()
                        .zip(&sampled)
                        .map(|(&(c, _, _), sm)| curve_distance(c, sm, *x))
                        .fold(f64::INFINITY, f64::min)
                })
                .collect();
            let gap = dist.iter().copied().fold(0.0, f64::max);
            let off = sampled
                .iter()
                .flatten()
                .map(|(_, p)| a.implicit(*p).abs().max(b.implicit(*p).abs()))
                .fold(0.0, f64::max);
            if gap > 0.05 || off > NURBS_FIT_TOL {
                st.wrong += 1;
                println!("FALSCH {k} {na}-{nb}: Lücke {gap:.2e}, Abweichung {off:.1e}");
            }
            let missing: Vec<DVec3> = cross
                .iter()
                .zip(&dist)
                .filter(|(_, d)| **d > GAP_TOL)
                .map(|(x, _)| *x)
                .collect();
            // Randsprünge nahe a: dort muss eine Kurve enden
            let ends: Vec<DVec3> = pieces
                .iter()
                .flat_map(|&(c, t0, t1)| [c.point(t0), c.point(t1)])
                .collect();
            let mut missing = missing;
            for y in &border_open {
                if ends.iter().any(|e| e.distance(*y) <= GAP_TOL) {
                    st.border_end += 1;
                } else {
                    st.border_missing += 1;
                    println!("RANDLÜCKE {k} {na}-{nb}: kein Kurvenende bei {y:?}");
                    missing.push(*y);
                }
            }
            if !missing.is_empty() {
                st.silent_gap += missing.len();
                st.gap_cases.push(k);
                report_gap(k, &na, &nb, &a, &b, &pieces, &missing, gap);
            }
        } else if matches!(r, SsiOutcome::None) && !(cross.is_empty() && border_open.is_empty()) {
            st.wrong += 1;
            println!(
                "FALSCH {k} {na}-{nb}: None trotz {} Kreuzungen",
                cross.len()
            );
        }
        let refused = matches!(r, SsiOutcome::Unsupported(_));
        if !matches!(r, SsiOutcome::Curves(_)) {
            // ohne Kurven: abgelehnt zählt für sich, sonst fehlt das Kurvenende
            if refused {
                st.border_refused += border_open.len();
            } else {
                st.border_missing += border_open.len();
            }
        }
        let i = usize::from(nn);
        st.total[i] += 1;
        st.refused[i] += usize::from(refused);
        if !cross.is_empty() && ang.to_degrees() > 10.0 {
            st.steep[i] += 1;
            st.refused_steep[i] += usize::from(refused);
        }
        if let SsiOutcome::Unsupported(m) = &r {
            println!(
                "{k} {na}-{nb}: abgelehnt ({m}), Winkel {:.1}°",
                ang.to_degrees()
            );
        }
    }
    println!("{st:?}");
    st
}

/// Protokoll einer stillen Lücke: Ausdehnung der fehlenden Kreuzungspunkte, Zahl und Art der
/// Kurven, offene Kurvenenden im Inneren beider Flächen (nicht auf einem Flächenrand, nicht an
/// ein anderes Kurvenende anschließend) und ihr Abstand zur Lücke. Liegt ein offenes Ende an der
/// Lücke, fehlt ein Teil eines Astes; sonst fehlt ein ganzer kleiner Ast.
#[allow(clippy::too_many_arguments)]
fn report_gap(
    k: usize,
    na: &str,
    nb: &str,
    a: &Surface,
    b: &Surface,
    pieces: &[(&Curve, f64, f64)],
    missing: &[DVec3],
    gap: f64,
) {
    let extent = missing
        .iter()
        .flat_map(|p| missing.iter().map(move |q| p.distance(*q)))
        .fold(0.0, f64::max);
    let ends: Vec<DVec3> = pieces
        .iter()
        .flat_map(|&(c, t0, t1)| [c.point(t0), c.point(t1)])
        .collect();
    let closed = pieces
        .iter()
        .filter(|&&(c, t0, t1)| c.point(t0).distance(c.point(t1)) < 1e-9)
        .count();
    let open: Vec<DVec3> = ends
        .iter()
        .enumerate()
        .filter(|(i, p)| {
            !ends
                .iter()
                .enumerate()
                .any(|(j, q)| j != *i && p.distance(*q) < 1e-6)
        })
        .map(|(_, p)| *p)
        .filter(|p| !on_border(a, *p) && !on_border(b, *p))
        .collect();
    let near_open = open
        .iter()
        .map(|p| {
            missing
                .iter()
                .map(|x| x.distance(*p))
                .fold(f64::INFINITY, f64::min)
        })
        .fold(f64::INFINITY, f64::min);
    let kind = if near_open < 0.05 {
        "Teil eines Astes"
    } else {
        "ganzer kleiner Ast"
    };
    let c = missing[0];
    println!(
        "LÜCKE {k} {na}-{nb}: {} Punkte, größter Abstand {gap:.2e}, Ausdehnung {extent:.2e}, \
         {} Kurven ({closed} geschlossen), offene Enden innen {} (nächstes {near_open:.2e} \
         von der Lücke) -> {kind}; bei ({:.4}, {:.4}, {:.4})",
        missing.len(),
        pieces.len(),
        open.len(),
        c.x,
        c.y,
        c.z
    );
}

fn check(st: &Stats) {
    assert_eq!(st.wrong, 0, "falsche Ergebnisse");
    assert_eq!(
        st.silent_gap, 0,
        "silent gaps (crossings farther than GAP_TOL from every curve) in cases {:?}",
        st.gap_cases
    );
    assert_eq!(
        st.unrefined, 0,
        "grid crossings that could not be refined onto both surfaces"
    );
    assert_eq!(
        st.inner_jumps, 0,
        "jumps of F_b inside surface b (crossings possibly lost)"
    );
    assert_eq!(
        st.jumps,
        st.inner_jumps
            + st.border_hit
            + st.border_clear
            + st.border_end
            + st.border_missing
            + st.border_refused,
        "unrated jumps of F_b"
    );
    assert_eq!(st.border_missing, 0, "border crossings without a curve end");
    assert_eq!(st.refused[0], 0, "Freiform–analytisch abgelehnt");
    assert!(
        st.refused_steep[1] * 10 <= st.steep[1],
        "Freiform–Freiform bei über 10° zu oft abgelehnt: {}/{}",
        st.refused_steep[1],
        st.steep[1]
    );
}

/// Review I-B (klein, auch im Debug-Build): 12 Freiform–analytisch- und 4 Freiform–Freiform-Fälle.
#[test]
fn a_small_random_set_is_never_wrong_and_rarely_refused() {
    check(&run_set(7, 12, 4, 16, 300, Sabotage::Off));
}

/// Review I-B (groß): 200 Freiform–analytisch- und 60 Freiform–Freiform-Fälle gegen die
/// Bodenwahrheit eines 80 × 80-Rasters. Nur im Release-Build
/// (`cargo test --release -- --ignored`, etwa 80 s). TP 6 Task 2: prüft auch stille Lücken
/// (`silent_gap`); gemessen 0 in diesen 260 Fällen und 0 in 1000 + 100 Fällen derselben Saat.
/// TP 6 Task 7: `restarts` zählt die Fälle mit zweitem Versuch der Vollständigkeitsprüfung
/// (gemessen 0, also kein Fehlalarm).
#[test]
#[ignore = "Belastungstest, nur mit --release --ignored (etwa 80 s)"]
fn random_pairs_are_never_wrong_and_rarely_refused() {
    check(&run_set(4242, 200, 60, 80, 3000, Sabotage::Off));
}

/// Selbsttest des Lückenmelders: Fehlt eine ganze Kurve oder 1 % in der Mitte einer Kurve, meldet
/// der kleine Satz stille Lücken.
#[test]
fn the_gap_detector_sees_a_dropped_curve_and_a_cut_out_piece() {
    for sabotage in [Sabotage::DropCurve, Sabotage::CutMiddle] {
        let st = run_set(7, 12, 4, 16, 300, sabotage);
        assert!(st.silent_gap > 0, "{sabotage:?} not detected: {st:?}");
    }
}

/// Freiformfläche über [−1,5; 1,5]² (60 × 60 Kontrollpunkte, bikubisch): breiter Hügel um den
/// Ursprung (Höhe 0,5) und eine schmale Beule bei x = 0,7 (Höhe 0,15), getrennt durch eine Senke.
fn hill_with_bump() -> Surface {
    let n = 60usize;
    let mut kn = vec![0.0; 4];
    for i in 1..=(n - 4) {
        kn.push(i as f64 / (n - 3) as f64);
    }
    kn.extend([1.0; 4]);
    let g = |x: f64, y: f64| {
        0.5 * (-(x * x + y * y) / 0.36).exp() + 0.15 * (-((x - 0.7).powi(2) + y * y) / 0.004).exp()
    };
    let mut c = Vec::new();
    for i in 0..n {
        for j in 0..n {
            let (x, y) = (
                i as f64 * 3.0 / (n - 1) as f64 - 1.5,
                j as f64 * 3.0 / (n - 1) as f64 - 1.5,
            );
            c.push(DVec3::new(x, y, g(x, y)));
        }
    }
    let s = NurbsSurface::new(3, 3, kn.clone(), kn, n, n, c, vec![1.0; n * n]).unwrap();
    Surface::nurbs(s, false, false).unwrap()
}

/// Größtes z der Fläche in der Umgebung von (u, v) (Raster, dann immer feiner).
fn local_max_z(s: &Surface, (mut u, mut v): (f64, f64), mut r: f64) -> ((f64, f64), f64) {
    let z = |u: f64, v: f64| s.point(u, v).z;
    let mut best = z(u, v);
    for _ in 0..60 {
        let (u0, v0) = (u, v);
        for i in -5..=5 {
            for j in -5..=5 {
                let (uu, vv) = (u0 + r * i as f64 / 5.0, v0 + r * j as f64 / 5.0);
                if z(uu, vv) > best {
                    (best, u, v) = (z(uu, vv), uu, vv);
                }
            }
        }
        r *= 0.6;
    }
    ((u, v), best)
}

/// Punkte der Höhenlinie z = h um (u, v): in `dirs` Richtungen bis z < h, dann halbiert.
fn contour(s: &Surface, (u, v): (f64, f64), h: f64, reach: f64, dirs: usize) -> Vec<DVec3> {
    (0..dirs)
        .map(|k| {
            let a = TAU * k as f64 / dirs as f64;
            let at = |t: f64| s.point(u + t * a.cos(), v + t * a.sin());
            let m = 2000;
            let j = (1..=m)
                .find(|j| at(reach * *j as f64 / m as f64).z < h)
                .expect("contour leaves the search radius");
            let (mut lo, mut hi) = (
                reach * (j - 1) as f64 / m as f64,
                reach * j as f64 / m as f64,
            );
            for _ in 0..60 {
                let mid = 0.5 * (lo + hi);
                if at(mid).z >= h {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            at(0.5 * (lo + hi))
        })
        .collect()
}

/// TP 6 Task 2 (I3), blinder Fleck der Rasterwahrheit: ein kleiner geschlossener Ast dicht neben
/// einer großen geschlossenen Schnittkurve. Ebene z = h knapp unter der Spitze einer schmalen Beule
/// neben einem Hügel: großer Kreis um den Hügel, kleine Schleife um die Beule (Radius etwa
/// 0,03 … 0,002 mm für h = Spitze − 1e-2 … 1e-4), Abstand der Schleifen etwa 0,2 mm. Die Ebene
/// einmal analytisch, einmal als Freiformfläche. Ablehnen ist erlaubt; liefert der Rechner Kurven,
/// müssen beide Schleifen bis auf `GAP_TOL` darin liegen.
#[test]
fn a_small_loop_next_to_a_closed_loop_is_found() {
    let tol = Tolerance::default();
    let a = hill_with_bump();
    let Surface::Nurbs(d) = &a else { panic!() };
    let ((u0, u1), (v0, v1)) = d.surface().domain();
    let uv = |x: f64, y: f64| {
        (
            u0 + (u1 - u0) * (x + 1.5) / 3.0,
            v0 + (v1 - v0) * (y + 1.5) / 3.0,
        )
    };
    let (top, peak) = local_max_z(&a, uv(0.7, 0.0), 0.03);
    let (centre, _) = local_max_z(&a, uv(0.0, 0.0), 0.03);
    // Senke zwischen Beule und Hügel: die beiden Schleifen sind getrennt
    let dip = (0..=200)
        .map(|i| {
            let t = i as f64 / 200.0;
            a.point(
                top.0 + (centre.0 - top.0) * t,
                top.1 + (centre.1 - top.1) * t,
            )
            .z
        })
        .fold(f64::INFINITY, f64::min);
    let mut bad = Vec::new();
    for delta in [1e-2, 1e-3, 1e-4] {
        let h = peak - delta;
        assert!(dip < h - 0.02, "no dip between bump and hill");
        let small = contour(&a, top, h, 0.05, 16);
        let big = contour(&a, centre, h, 0.4, 32);
        let radius = small
            .iter()
            .map(|p| p.distance(a.point(top.0, top.1)))
            .fold(0.0, f64::max);
        let apart = small
            .iter()
            .flat_map(|p| big.iter().map(move |q| p.distance(*q)))
            .fold(f64::INFINITY, f64::min);
        let plane = Surface::Plane {
            frame: Frame::from_origin_normal(DVec3::Z * h, DVec3::Z),
        };
        let nurbs_plane = Surface::nurbs(
            NurbsSurface::new(
                1,
                1,
                vec![0.0, 0.0, 1.0, 1.0],
                vec![0.0, 0.0, 1.0, 1.0],
                2,
                2,
                vec![
                    DVec3::new(-2.0, -2.0, h),
                    DVec3::new(-2.0, 2.0, h),
                    DVec3::new(2.0, -2.0, h),
                    DVec3::new(2.0, 2.0, h),
                ],
                vec![1.0; 4],
            )
            .unwrap(),
            false,
            false,
        )
        .unwrap();
        for (name, b) in [("Ebene", plane), ("Freiform-Ebene", nurbs_plane)] {
            let r = intersect_nurbs(&a, &b, &tol);
            let label = format!("{name}, Spitze − {delta:.0e}");
            match &r {
                SsiOutcome::Curves(cs) => {
                    let sampled: Vec<Vec<(f64, DVec3)>> = cs
                        .iter()
                        .map(|c| {
                            let (t0, t1) = c.domain().unwrap();
                            (0..=3000)
                                .map(|i| {
                                    let t = t0 + (t1 - t0) * i as f64 / 3000.0;
                                    (t, c.point(t))
                                })
                                .collect()
                        })
                        .collect();
                    let far = |pts: &[DVec3]| {
                        pts.iter()
                            .map(|x| {
                                cs.iter()
                                    .zip(&sampled)
                                    .map(|(c, sm)| curve_distance(c, sm, *x))
                                    .fold(f64::INFINITY, f64::min)
                            })
                            .fold(0.0, f64::max)
                    };
                    let (gs, gb) = (far(&small), far(&big));
                    println!(
                        "{label}: {} Kurven, kleine Schleife Radius {radius:.1e}, Abstand zur \
                         großen {apart:.2e}; größter Abstand klein {gs:.1e}, groß {gb:.1e}",
                        cs.len()
                    );
                    if gs > GAP_TOL || gb > GAP_TOL {
                        bad.push(label);
                    }
                }
                SsiOutcome::Unsupported(m) => println!("{label}: abgelehnt ({m})"),
                other => {
                    println!("{label}: {other:?}");
                    bad.push(label);
                }
            }
        }
    }
    assert!(bad.is_empty(), "loops missing (silent gap): {bad:?}");
}

/// Hügel mit Beule und Ebene z = Spitze der Beule − 1e-2 (siehe
/// `a_small_loop_next_to_a_closed_loop_is_found`): Fläche, Ebene, Punkte der kleinen Schleife um
/// die Beule und der großen um den Hügel (je `dirs` Richtungen).
fn two_loops(dirs: usize) -> (Surface, Surface, Vec<DVec3>, Vec<DVec3>) {
    let a = hill_with_bump();
    let Surface::Nurbs(d) = &a else { panic!() };
    let ((u0, u1), (v0, v1)) = d.surface().domain();
    let uv = |x: f64, y: f64| {
        (
            u0 + (u1 - u0) * (x + 1.5) / 3.0,
            v0 + (v1 - v0) * (y + 1.5) / 3.0,
        )
    };
    let (top, peak) = local_max_z(&a, uv(0.7, 0.0), 0.03);
    let (centre, _) = local_max_z(&a, uv(0.0, 0.0), 0.03);
    let h = peak - 1e-2;
    let small = contour(&a, top, h, 0.05, dirs);
    let big = contour(&a, centre, h, 0.4, dirs);
    let plane = Surface::Plane {
        frame: Frame::from_origin_normal(DVec3::Z * h, DVec3::Z),
    };
    (a, plane, small, big)
}

/// Größter Abstand der Punkte `pts` zur nächsten Kurve aus `cs`.
fn farthest(cs: &[Curve], pts: &[DVec3]) -> f64 {
    let sampled: Vec<Vec<(f64, DVec3)>> = cs
        .iter()
        .map(|c| {
            let (t0, t1) = c.domain().unwrap();
            (0..=3000)
                .map(|i| {
                    let t = t0 + (t1 - t0) * i as f64 / 3000.0;
                    (t, c.point(t))
                })
                .collect()
        })
        .collect();
    pts.iter()
        .map(|x| {
            cs.iter()
                .zip(&sampled)
                .map(|(c, sm)| curve_distance(c, sm, *x))
                .fold(f64::INFINITY, f64::min)
        })
        .fold(0.0, f64::max)
}

/// Schnitt mit Testhaken; liefert das Ergebnis und die Zahl der zweiten Versuche.
fn sabotaged(a: &Surface, b: &Surface, s: SsiSabotage) -> (SsiOutcome, usize) {
    let before = ssi_restarts_for_tests();
    set_ssi_sabotage_for_tests(Some(s));
    let r = intersect_nurbs(a, b, &Tolerance::default());
    set_ssi_sabotage_for_tests(None);
    (r, ssi_restarts_for_tests() - before)
}

/// TP 6 Task 7, erzwungene Lücken (Task 2 fand keinen echten Fall): Der Testhaken unterdrückt
/// (a) alle Startpunkte der kleinen Schleife (ganzer kleiner Ast fehlt) bzw. (b) schneidet ein
/// Stück aus der großen Schleife (die Verfolgung endet an der Kugel, offene Enden). Die
/// Vollständigkeitsprüfung bemerkt die übersprungenen Schnittpunkte, der zweite Versuch ab der
/// Stelle findet das Fehlende; beide Schleifen liegen dann bis auf `GAP_TOL` in den Kurven.
/// Unterdrückt der Haken auch den zweiten Versuch, lautet das Ergebnis `kernel-ssi-incomplete`.
#[test]
fn a_suppressed_branch_or_piece_is_restarted_or_reported() {
    let (a, plane, small, big) = two_loops(64);
    let centre_small = small.iter().copied().sum::<DVec3>() / small.len() as f64;
    // Punkt der großen Schleife fern der Beule (kleinstes x)
    let far = *big.iter().min_by(|p, q| p.x.total_cmp(&q.x)).unwrap();
    let cases = [
        ("ganzer kleiner Ast", centre_small, 0.05, false),
        ("Stück der großen Schleife", far, 0.08, true),
    ];
    for (name, center, radius, cut) in cases {
        // Haken nur im ersten Versuch: der zweite findet das Fehlende
        let hook = SsiSabotage {
            center,
            radius,
            cut,
            on_retry: false,
        };
        let (r, restarts) = sabotaged(&a, &plane, hook);
        let SsiOutcome::Curves(cs) = &r else {
            panic!("{name}: expected curves, got {r:?}");
        };
        let (gs, gb) = (farthest(cs, &small), farthest(cs, &big));
        println!(
            "{name}: {} Kurven, {restarts} zweite Versuche, Abstand klein {gs:.1e}, groß {gb:.1e}",
            cs.len()
        );
        assert!(
            gs <= GAP_TOL && gb <= GAP_TOL,
            "{name}: silent gap (small {gs:.1e}, big {gb:.1e})"
        );
        assert_eq!(
            restarts, 1,
            "{name}: the completeness check did not restart"
        );
        // Haken auch im zweiten Versuch: benannte Meldung statt stiller Lücke
        let (r, restarts) = sabotaged(
            &a,
            &plane,
            SsiSabotage {
                on_retry: true,
                ..hook
            },
        );
        match &r {
            SsiOutcome::Unsupported(m) => {
                assert_eq!(*m, planora_i18n::tr!("kernel-ssi-incomplete"), "{name}")
            }
            other => panic!("{name}: expected kernel-ssi-incomplete, got {other:?}"),
        }
        assert_eq!(restarts, 1, "{name}");
    }
}
