//! Spätere Schnitte an langen modellierten Gewinden (TP 11 Etappe 3): längs halbieren, abflachen,
//! Längsnut, Querbohrung. Die Reihe mit 20 Gängen misst im Release gegen eine Zeitgrenze, dieselben
//! Schnitte laufen immer mit weniger Gängen. Dazu: gleiches Ergebnis bei jeder Zahl der Threads,
//! Abbruch.

use planora_kernel::boolean::{
    BooleanError, boolean_cancellable, boolean_limited, cancel_at_check_for_tests, checks_for_tests,
};
use planora_kernel::thread_form::{ThreadCut, ThreadForm, insert_thread, thread_body};
use planora_kernel::*;
use planora_math::nurbs::evaluations;
use planora_math::{DMat4, DVec3, Frame, PI, Tolerance};
use std::f64::consts::FRAC_PI_2;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// M10x1,5 außen.
const FORM: ThreadForm = ThreadForm {
    crest: 4.925,
    root: 4.0705,
    flank: 4.464,
    pitch: 1.5,
    half_angle: PI / 6.0,
    right_handed: true,
};

fn block(lo: DVec3, hi: DVec3) -> Solid {
    let k = AnalyticKernel::default();
    let b = k.make_box(hi - lo).unwrap();
    k.transform(&b, &DMat4::from_translation(lo)).unwrap()
}

/// Werkzeug samt dem Winkel, den es auf dem Kreis mit dem Radius `r` um die Achse abdeckt.
struct Lengthwise {
    tool: Solid,
    covered: Box<dyn Fn(f64) -> f64>,
}

fn halving(length: f64) -> Lengthwise {
    Lengthwise {
        tool: block(
            DVec3::new(-20.0, 0.0, -1.0),
            DVec3::new(20.0, 20.0, length + 1.0),
        ),
        covered: Box::new(|_| PI),
    }
}

fn flat(length: f64) -> Lengthwise {
    let at = 0.8 * FORM.crest;
    Lengthwise {
        tool: block(
            DVec3::new(at, -20.0, -1.0),
            DVec3::new(20.0, 20.0, length + 1.0),
        ),
        covered: Box::new(move |r| 2.0 * (at / r).min(1.0).acos()),
    }
}

fn groove(length: f64) -> Lengthwise {
    let (floor, half) = (0.5 * FORM.crest, 0.2 * FORM.crest);
    Lengthwise {
        tool: block(
            DVec3::new(floor, -half, -1.0),
            DVec3::new(20.0, half, length + 1.0),
        ),
        covered: Box::new(move |r| {
            2.0 * (floor / r).min(1.0).acos().min((half / r).min(1.0).asin())
        }),
    }
}

/// Vierkant: ein Klotz mit quadratischem Loch nimmt alles außerhalb weg.
fn square(length: f64) -> Lengthwise {
    let at = 0.85 * FORM.crest;
    let (lo, hi) = (
        DVec3::new(-20.0, -20.0, -1.0),
        DVec3::new(20.0, 20.0, length + 1.0),
    );
    let hole = block(DVec3::new(-at, -at, -2.0), DVec3::new(at, at, length + 2.0));
    Lengthwise {
        tool: AnalyticKernel::default()
            .boolean(&block(lo, hi), &hole, BoolOp::Difference)
            .unwrap(),
        covered: Box::new(move |r| 8.0 * (at / r).min(1.0).acos()),
    }
}

/// Inhalt, den ein Längsschnitt je Höhe im Mittel über ganze Gänge wegnimmt: Der Querschnitt dreht
/// sich einmal ganz, jeder Punkt des Materials liegt also gleich oft in jeder Richtung.
fn removed_area(covered: &dyn Fn(f64) -> f64) -> f64 {
    let n = 200_000;
    let step = FORM.crest / f64::from(n);
    (0..n)
        .map(|i| {
            let r = (f64::from(i) + 0.5) * step;
            let material = if r < FORM.root {
                1.0
            } else {
                FORM.half_width(r) / PI
            };
            material * covered(r) * r * step
        })
        .sum()
}

fn volume(s: &Solid) -> f64 {
    planora_measure::mass_properties(s, 1e-6, &|| false)
        .unwrap()
        .volume
}

fn rod(turns: u32) -> (Solid, f64) {
    let length = f64::from(turns) * FORM.pitch;
    let s = thread_body(&FORM, &Frame::WORLD, 0.0, length, 0.0).unwrap();
    (s, length)
}

/// Schneidet und misst; `seconds` ist die Zeitgrenze des Schnitts allein.
fn cut(name: &str, s: &Solid, tool: &Solid, seconds: Option<f64>) -> Solid {
    let (start, before) = (Instant::now(), evaluations());
    let result = AnalyticKernel::default().boolean(s, tool, BoolOp::Difference);
    let (took, used) = (start.elapsed().as_secs_f64(), evaluations() - before);
    println!("{name}: {took:.2} s, {used} Auswertungen");
    let result = result.unwrap_or_else(|e| panic!("{name}: {e}"));
    validate(&result).unwrap_or_else(|e| panic!("{name}: {e}"));
    let options = planora_mesh::TessellationOptions {
        chord_tolerance: 0.05,
    };
    let mesh = planora_mesh::tessellate(&result, &options).unwrap();
    assert!(
        planora_mesh::is_watertight(&mesh, 1e-6),
        "{name}: Netz ist nicht dicht"
    );
    if let Some(limit) = seconds {
        assert!(took < limit, "{name}: {took:.1} s, erlaubt {limit} s");
    }
    result
}

fn lengthwise(name: &str, turns: u32, make: fn(f64) -> Lengthwise, seconds: Option<f64>) {
    let (s, length) = rod(turns);
    let Lengthwise { tool, covered } = make(length);
    let removed = volume(&s) - volume(&cut(name, &s, &tool, seconds));
    let want = removed_area(&*covered) * length;
    assert!(
        (removed - want).abs() <= 2e-5 * want,
        "{name}: {removed} weggenommen, erwartet {want}"
    );
}

fn cross_hole(turns: u32, seconds: Option<f64>) {
    let (s, length) = rod(turns);
    let r = 0.2 * FORM.crest;
    let k = AnalyticKernel::default();
    let tool = k
        .transform(
            &k.make_cylinder(r, 40.0).unwrap(),
            &(DMat4::from_translation(DVec3::new(-20.0, 0.0, 0.47 * length))
                * DMat4::from_rotation_y(FRAC_PI_2)),
        )
        .unwrap();
    let removed = volume(&s) - volume(&cut("Querbohrung", &s, &tool, seconds));
    // zwischen einer Bohrung durch einen Stab mit dem Radius des Grunds und der Spitze
    let through = |rod: f64| {
        let n = 2000;
        let step = 2.0 * r / f64::from(n);
        (0..n)
            .map(|i| -r + (f64::from(i) + 0.5) * step)
            .map(|y| 4.0 * (rod * rod - y * y).sqrt() * (r * r - y * y).sqrt() * step)
            .sum::<f64>()
    };
    assert!(
        through(FORM.root) < removed && removed < through(FORM.crest),
        "{removed} weggenommen"
    );
}

#[test]
fn halving_a_thread_works() {
    lengthwise("Halbieren", 6, halving, None);
}

#[test]
fn flattening_a_thread_works() {
    lengthwise("Abflachen", 6, flat, None);
}

#[test]
fn grooving_a_thread_works() {
    lengthwise("Längsnut", 6, groove, None);
}

#[test]
fn drilling_across_a_thread_works() {
    cross_hole(6, None);
}

/// Zählerstände und Ergebnis eines Schnitts, bei jeder Rechnung gleich.
fn outcome(s: &Solid, tool: &Solid, limit: u64) -> (String, u64, u64) {
    let (checks, before) = (checks_for_tests(), evaluations());
    let result = boolean_limited(s, tool, BoolOp::Difference, &Tolerance::default(), limit);
    let text = format!("{result:?}");
    (text, checks_for_tests() - checks, evaluations() - before)
}

/// Körper, Meldung und Zählung hängen nicht von der Zahl der Threads ab und sind dieselben wie
/// seriell, auch wenn die Grenze unterwegs erreicht wird.
#[test]
fn result_and_work_do_not_depend_on_the_threads() {
    let (s, length) = rod(2);
    let tool = groove(length).tool;
    let serial = |limit| {
        // Solange dieser Wächter lebt, rechnet dieser Thread seriell.
        let _guard = cancel_at_check_for_tests(u64::MAX);
        outcome(&s, &tool, limit)
    };
    let whole = serial(u64::MAX / 2);
    assert!(whole.0.starts_with("Ok"), "{}", whole.0);
    let used = whole.2;
    let limits = [u64::MAX / 2, used, used / 2, used / 4, used / 10, 0];
    let expected: Vec<_> = limits.iter().map(|&l| serial(l)).collect();
    assert!(expected[2..].iter().all(|e| e.0 == "Err(TooExpensive)"));
    for threads in [1, 3, 8] {
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(threads)
            .build()
            .unwrap();
        for (&limit, want) in limits.iter().zip(&expected) {
            let got = pool.install(|| outcome(&s, &tool, limit));
            assert!(
                got == *want,
                "{threads} Threads, Grenze {limit}: {:?} statt {:?}",
                (got.1, got.2),
                (want.1, want.2)
            );
        }
    }
}

/// Der Abbruch wirkt an der Prüfstelle, an der er kommt.
#[test]
fn cancel_stops_a_long_cut() {
    let (s, length) = rod(6);
    let tool = halving(length).tool;
    let at = checks_for_tests() + 40;
    let _guard = cancel_at_check_for_tests(at);
    let flag = AtomicBool::new(false);
    let r = boolean_cancellable(&s, &tool, BoolOp::Difference, &Tolerance::default(), &flag);
    assert!(matches!(r, Err(BooleanError::Cancelled)));
    assert!(checks_for_tests() <= at + 1);
}

/// Der Abbruch erreicht auch die Arbeits-Threads. Im Release dauert der ganze Schnitt nur etwa 3 s;
/// dort sagt nur die Prüfung auf `Cancelled` etwas aus, die Zeitgrenze erst in Debug.
#[test]
fn cancel_reaches_the_worker_threads() {
    let (s, length) = rod(20);
    let tool = square(length).tool;
    let flag = AtomicBool::new(false);
    let wait = Duration::from_millis(300);
    let start = Instant::now();
    let r = std::thread::scope(|scope| {
        scope.spawn(|| {
            std::thread::sleep(wait);
            flag.store(true, Ordering::Relaxed);
        });
        boolean_cancellable(&s, &tool, BoolOp::Difference, &Tolerance::default(), &flag)
    });
    let took = start.elapsed();
    assert!(matches!(r, Err(BooleanError::Cancelled)), "{:?}", r.err());
    assert!(took < wait + Duration::from_secs(5), "{took:?}");
}

/// Zeitgrenze je Schnitt mit 20 Gängen.
const SECONDS: f64 = 10.0;

#[test]
#[ignore = "Messtest, nur mit --release --ignored"]
fn halving_twenty_turns_is_fast() {
    lengthwise("Halbieren", 20, halving, Some(SECONDS));
}

#[test]
#[ignore = "Messtest, nur mit --release --ignored"]
fn flattening_twenty_turns_is_fast() {
    lengthwise("Abflachen", 20, flat, Some(SECONDS));
}

#[test]
#[ignore = "Messtest, nur mit --release --ignored"]
fn grooving_twenty_turns_is_fast() {
    lengthwise("Längsnut", 20, groove, Some(SECONDS));
}

#[test]
#[ignore = "Messtest, nur mit --release --ignored"]
fn drilling_across_twenty_turns_is_fast() {
    cross_hole(20, Some(SECONDS));
}

/// Der aufwendigste gemessene Schnitt (viele kleine Reststücke der Flächen).
#[test]
#[ignore = "Messtest, nur mit --release --ignored"]
fn squaring_twenty_turns_stays_within_the_limit() {
    lengthwise("Vierkant", 20, square, Some(SECONDS));
}

/// Gewinde mit fünf Gängen an einer ganzen Wand. Die Nutmitte liegt am unteren Ende auf −Y.
fn on_a_bolt(f: ThreadForm) -> Solid {
    let bolt = AnalyticKernel::default()
        .make_cylinder(f.crest, 5.0 * f.pitch)
        .unwrap();
    let wall = bolt
        .faces
        .iter()
        .find(|(_, face)| matches!(face.surface, Surface::Cylinder { .. }))
        .unwrap()
        .0;
    let cut = ThreadCut {
        form: f,
        start: 0.0,
        end: 5.0 * f.pitch,
    };
    insert_thread(&bolt, wall, &cut, &Tolerance::default(), None).unwrap()
}

/// Liegt `p` im Gewindekörper? Nur aus Form, Steigung und Lage der Nut gerechnet.
fn in_the_thread(f: &ThreadForm, p: DVec3) -> bool {
    let turns = (p.y.atan2(p.x) + FRAC_PI_2) / (2.0 * PI);
    let off = (p.z / f.pitch - turns).rem_euclid(1.0);
    let from_groove = off.min(1.0 - off) * f.pitch;
    let r = f.flank + (from_groove - 0.25 * f.pitch) / f.half_angle.tan();
    p.z > 0.0 && p.z < 5.0 * f.pitch && p.truncate().length() < r.clamp(f.root, f.crest)
}

/// Eine Kurve endet am Rand einer Gewindeflanke, weniger als einen Mindestschritt nach dem letzten
/// Punkt. Die Fußpunktsuche blieb dort um 1e-13 vor dem Rand stehen, und der Schnitt scheiterte
/// (10 von 640 zufälligen Querlöchern, diese fünf gehörten dazu). Soll: ausgezählt im Loch.
#[test]
fn a_curve_ends_just_before_the_rim_of_a_flank() {
    // Durchmesser, Steigung, Lochradius, Höhe, Drehung, Neigung, Versatz
    for (d, p, hole, z, turn, tilt, aside) in [
        (
            64.0,
            6.0,
            8.308194978980364,
            23.437950024959985,
            1.554463173368567,
            -0.07461220631420665,
            0.0,
        ),
        (
            64.0,
            6.0,
            16.47638887599785,
            22.33078687104231,
            3.468625765179746,
            0.0,
            0.0,
        ),
        (
            24.0,
            3.0,
            4.0462895702860955,
            8.837095470235422,
            0.848206856894947,
            0.08967165669389919,
            1.3830042180534816,
        ),
        (
            10.0,
            1.5,
            1.6186490629676231,
            4.939854586857938,
            3.6007072071477344,
            0.1466485393074126,
            -0.017479244041203046,
        ),
        (
            24.0,
            3.0,
            6.807865411878151,
            10.301106187280515,
            4.940737959045374,
            0.13277633300252162,
            0.0,
        ),
    ] {
        let r = 0.5 * d;
        let form = ThreadForm {
            crest: r - 0.05 * p,
            root: r - 0.62 * p,
            flank: r - 0.36 * p,
            pitch: p,
            half_angle: PI / 6.0,
            right_handed: true,
        };
        let thread = on_a_bolt(form);
        let place = DMat4::from_rotation_z(turn)
            * DMat4::from_translation(DVec3::new(0.0, aside, z))
            * DMat4::from_rotation_y(FRAC_PI_2 + tilt)
            * DMat4::from_translation(DVec3::new(0.0, 0.0, -3.0 * r));
        let k = AnalyticKernel::default();
        let drill = k
            .transform(&k.make_cylinder(hole, 6.0 * r).unwrap(), &place)
            .unwrap();
        let what = format!("M{d}, Loch r {hole}");
        let result = k
            .boolean(&thread, &drill, BoolOp::Difference)
            .unwrap_or_else(|e| panic!("{what}: {e}"));
        validate(&result).unwrap_or_else(|e| panic!("{what}: {e}"));
        let removed = volume(&thread) - volume(&result);
        let (around, along) = (120, 1200);
        let step = 2.0 * hole / f64::from(around);
        let deep = 3.0 * r / f64::from(along);
        let mut hits = 0u32;
        for i in 0..around {
            for j in 0..around {
                let x = -hole + step * (f64::from(i) + 0.5);
                let y = -hole + step * (f64::from(j) + 0.5);
                if x.hypot(y) >= hole {
                    continue;
                }
                for l in 0..along {
                    let h = 1.5 * r + deep * (f64::from(l) + 0.5);
                    if in_the_thread(&form, place.transform_point3(DVec3::new(x, y, h))) {
                        hits += 1;
                    }
                }
            }
        }
        let want = f64::from(hits) * step * step * deep;
        assert!(
            (removed / want - 1.0).abs() < 1e-3,
            "{what}: {removed} statt {want}"
        );
    }
}
