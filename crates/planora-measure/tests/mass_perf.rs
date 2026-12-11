//! Laufzeit von `mass_properties` bei „Hoch“ (nur im Release sinnvoll, Spec §10):
//! `cargo test -p planora-measure --release --test mass_perf -- --ignored --nocapture --test-threads=1`.
//!
//! Ziele: Quader, Zylinder, Kugel < 5 ms; Teil mit rund 500 Flächen < 1 s. Gemessen werden alle
//! STEP-Proben aus `planora-step/tests/data` (darunter die selbst erzeugte Freiformplatte
//! `freiform_platte_500.step`, 490 Flächen, davon 484 NURBS) und eine Platte mit 22 × 22
//! Bohrungen (490 Flächen).

use planora_exchange::Progress;
use planora_kernel::primitives::{make_box, make_cylinder, make_sphere};
use planora_kernel::{Profile, ProfileLoop, Segment, Solid, Surface, extrude};
use planora_material::Accuracy;
use planora_math::nurbs::NurbsCurve;
use planora_math::{DMat3, DVec2, DVec3, Frame, PI, Tolerance};
use planora_measure::{BodyMass, mass_properties};
use planora_step::{ImportOptions, ReadLimits, StepFile, import_bodies};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

fn never() -> bool {
    false
}

/// Kürzeste von `runs` Laufzeiten.
fn best(s: &Solid, runs: usize) -> Duration {
    let tol = Accuracy::High.tolerance();
    (0..runs)
        .map(|_| {
            let t = Instant::now();
            let m = mass_properties(s, tol, &never).expect("Masse");
            assert!(m.reached);
            t.elapsed()
        })
        .min()
        .unwrap()
}

#[test]
#[ignore = "Laufzeitmessung, nur im Release"]
fn mass_perf_primitives() {
    let tol = Tolerance::default();
    for (name, s) in [
        (
            "Quader",
            make_box(DVec3::new(10.0, 20.0, 30.0), &tol).unwrap(),
        ),
        ("Zylinder", make_cylinder(5.0, 10.0, &tol).unwrap()),
        ("Kugel", make_sphere(5.0, &tol).unwrap()),
    ] {
        let t = best(&s, 20);
        eprintln!("{name}: {t:?}");
        assert!(t < Duration::from_millis(5), "{name}: {t:?}");
    }
}

/// Platte 230 × 230 × 10 mit `n × n` Bohrungen r 3 im Raster 10.
fn perforated_plate(n: usize) -> Solid {
    let size = 10.0 * (n as f64 + 1.0);
    let holes = (0..n)
        .flat_map(|i| (0..n).map(move |j| (i, j)))
        .map(|(i, j)| {
            ProfileLoop::circle(
                DVec2::new(10.0 * (i + 1) as f64, 10.0 * (j + 1) as f64),
                3.0,
            )
        })
        .collect();
    let profile = Profile {
        outer: ProfileLoop::rectangle(DVec2::ZERO, DVec2::splat(size)),
        holes,
    };
    extrude(&profile, &Frame::WORLD, 10.0, &Tolerance::default()).unwrap()
}

#[test]
#[ignore = "Laufzeitmessung, nur im Release"]
fn mass_perf_500_faces() {
    let s = perforated_plate(22);
    let faces = s.faces.len();
    let t = best(&s, 3);
    let m = mass_properties(&s, Accuracy::High.tolerance(), &never).unwrap();
    let v = 230.0 * 230.0 * 10.0 - 484.0 * PI * 9.0 * 10.0;
    assert!((m.volume - v).abs() <= 1e-8 * v, "{} statt {v}", m.volume);
    eprintln!("Lochplatte, {faces} Flächen: {t:?}");
    assert!(t < Duration::from_secs(1), "{faces} Flächen: {t:?}");
}

#[test]
#[ignore = "Laufzeitmessung, nur im Release"]
fn mass_perf_step_samples() {
    let dir = step_data();
    let mut measured = Vec::new();
    let mut names: Vec<PathBuf> = std::fs::read_dir(&dir)
        .unwrap()
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "step"))
        .collect();
    names.sort();
    for path in names {
        let text = std::fs::read(&path).unwrap();
        let file = StepFile::parse(text, &ReadLimits::DEFAULT, &Progress::new()).unwrap();
        let imp = import_bodies(&file, &ImportOptions::default(), &Progress::new()).unwrap();
        for body in &imp.bodies {
            let Ok(nb) = &body.outcome else { continue };
            let faces = nb.solid.faces.len();
            let t0 = Instant::now();
            let r = mass_properties(&nb.solid, Accuracy::High.tolerance(), &never);
            let t = t0.elapsed();
            let file = path.file_name().unwrap().to_string_lossy();
            match r {
                Ok(m) => eprintln!(
                    "{file} „{}“: {faces} Flächen, {t:?}, V {:.6}, erreicht {}",
                    body.name, m.volume, m.reached
                ),
                Err(e) => eprintln!("{file} „{}“: {faces} Flächen, {t:?}, {e:?}", body.name),
            }
            assert!(t < Duration::from_secs(1), "{file}: {t:?}");
            measured.push(file.into_owned());
        }
    }
    assert!(
        measured.iter().any(|f| f == PLATE_500),
        "{PLATE_500} not measured: {measured:?}"
    );
}

/// Selbst erzeugte Probe mit 484 NURBS-Mantelflächen und 6 Ebenen (`write_freeform_plate_sample`
/// in `planora-step/tests/stage3.rs`).
const PLATE_500: &str = "freiform_platte_500.step";

/// Ordner der STEP-Proben.
fn step_data() -> PathBuf {
    [
        env!("CARGO_MANIFEST_DIR"),
        "..",
        "planora-step",
        "tests",
        "data",
    ]
    .iter()
    .collect()
}

/// P1-40: Die Freiformplatte aus STEP (rund 500 Flächen) in unter 1 s bei „Hoch“ (Median aus 5).
#[test]
#[ignore = "Laufzeitmessung, nur im Release"]
fn mass_perf_freeform_plate_500() {
    let text = std::fs::read(step_data().join(PLATE_500)).unwrap();
    let file = StepFile::parse(text, &ReadLimits::DEFAULT, &Progress::new()).unwrap();
    let imp = import_bodies(&file, &ImportOptions::default(), &Progress::new()).unwrap();
    assert_eq!(imp.bodies.len(), 1);
    let s = &imp.bodies[0].outcome.as_ref().expect("imported").solid;
    let nurbs_faces = s
        .faces
        .iter()
        .filter(|(_, f)| matches!(f.surface, Surface::Nurbs(_)))
        .count();
    assert!(nurbs_faces >= 480, "{nurbs_faces} NURBS faces");
    let (t, m) = median(s, 5);
    let v = 225.0 * 225.0 * 5.0 - 484.0 * PI * 4.0 * 5.0;
    assert!(
        (m.volume - v).abs() <= Accuracy::High.tolerance() * v,
        "{} instead of {v}",
        m.volume
    );
    eprintln!(
        "{PLATE_500}: {} Flächen ({nurbs_faces} NURBS), Median {t:?}, V {:.6}",
        s.faces.len(),
        m.volume
    );
    assert!(t < Duration::from_secs(1), "{t:?}");
}

/// Gerade Freiformstrecke (rational, also ungleichmäßig im Parameter) von `a` nach `b`.
fn straight_nurbs(a: DVec2, b: DVec2, mid: f64, w: f64) -> Segment {
    let m = a + (b - a) * mid;
    let c = NurbsCurve::new(
        2,
        vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
        vec![
            DVec3::new(a.x, a.y, 0.0),
            DVec3::new(m.x, m.y, 0.0),
            DVec3::new(b.x, b.y, 0.0),
        ],
        vec![1.0, w, 1.0],
    )
    .unwrap();
    Segment::Nurbs { curve: Arc::new(c) }
}

/// Platte 100 × `t` × 100, deren große Seiten Freiformflächen sind (dieselben Flächen für jede
/// Dicke).
fn freeform_plate(t: f64) -> Solid {
    let outer = ProfileLoop {
        start: DVec2::ZERO,
        segments: vec![
            straight_nurbs(DVec2::ZERO, DVec2::new(100.0, 0.0), 0.3, 2.0),
            Segment::Line {
                to: DVec2::new(100.0, t),
            },
            straight_nurbs(DVec2::new(100.0, t), DVec2::new(0.0, t), 0.6, 0.5),
            Segment::Line { to: DVec2::ZERO },
        ],
    };
    let profile = Profile {
        outer,
        holes: vec![],
    };
    let s = extrude(&profile, &Frame::WORLD, 100.0, &Tolerance::default()).unwrap();
    let freeform = s
        .faces
        .iter()
        .filter(|(_, f)| matches!(f.surface, Surface::Nurbs(_)))
        .count();
    assert_eq!(freeform, 2, "large sides must be freeform faces");
    s
}

/// Median von `runs` Laufzeiten bei „Hoch“ und das Ergebnis.
fn median(s: &Solid, runs: usize) -> (Duration, BodyMass) {
    let tol = Accuracy::High.tolerance();
    let mut times = Vec::with_capacity(runs);
    let mut last = None;
    for _ in 0..runs {
        let t = Instant::now();
        let m = mass_properties(s, tol, &never).expect("mass");
        times.push(t.elapsed());
        assert!(m.reached);
        last = Some(m);
    }
    times.sort();
    (times[runs / 2], last.unwrap())
}

/// Ergebnis wie vor Task 10 (zweiter Durchlauf für dünne Körper) auf `tol` genau: Quader
/// 100 × `t` × 100, Ecke im Ursprung.
fn check_plate(m: &BodyMass, t: f64) {
    let tol = Accuracy::High.tolerance();
    let v = 100.0 * t * 100.0;
    let area = 2.0 * (100.0 * 100.0 + 2.0 * 100.0 * t);
    let near = |a: f64, b: f64, scale: f64, what: &str| {
        assert!(
            (a - b).abs() <= tol * scale,
            "{what} (t {t}): {a} instead of {b}"
        );
    };
    near(m.volume, v, v, "volume");
    near(m.area, area, area, "area");
    let diag = (2.0 * 100.0f64 * 100.0 + t * t).sqrt();
    let c = DVec3::new(50.0, 0.5 * t, 50.0);
    near((m.centroid - c).length(), 0.0, diag, "centroid");
    let want = DMat3::from_diagonal(DVec3::new(
        v * (t * t + 100.0 * 100.0) / 12.0,
        v * (100.0 * 100.0 + 100.0 * 100.0) / 12.0,
        v * (100.0 * 100.0 + t * t) / 12.0,
    ));
    let scale = want.y_axis.y;
    for (a, b) in m
        .inertia_cm
        .to_cols_array()
        .iter()
        .zip(want.to_cols_array().iter())
    {
        near(*a, *b, scale, "inertia");
    }
}

/// P1-22: Ein dünner Freiformkörper braucht höchstens 1,3-mal so lange wie ein dicker mit
/// denselben Flächen, und beide höchstens 10 ms (vorher rechneten beide zweimal).
#[test]
#[ignore = "Laufzeitmessung, nur im Release"]
fn thin_freeform_body_at_most_1_3_times_a_thick_one() {
    let (thin_body, thick_body) = (freeform_plate(0.5), freeform_plate(20.0));
    // Einmal vorweg: Caches und Seitenfehler zählen nicht mit.
    median(&thin_body, 1);
    median(&thick_body, 1);
    let (thin, m_thin) = median(&thin_body, 5);
    let (thick, m_thick) = median(&thick_body, 5);
    check_plate(&m_thin, 0.5);
    check_plate(&m_thick, 20.0);
    eprintln!(
        "Freiformplatte 0,5 mm: {thin:?}, 20 mm: {thick:?}, Verhältnis {:.2}",
        thin.as_secs_f64() / thick.as_secs_f64()
    );
    assert!(
        thin <= thick.mul_f64(1.3),
        "thin {thin:?} vs thick {thick:?}"
    );
    // Absolute Schranke mit Reserve: gemessen (Task 10) 3,9 ms und 4,6 ms, vorher mit zweitem
    // Durchlauf 6,9 ms und 7,0 ms.
    let limit = Duration::from_millis(10);
    assert!(
        thin <= limit && thick <= limit,
        "thin {thin:?}, thick {thick:?} > {limit:?}"
    );
}
