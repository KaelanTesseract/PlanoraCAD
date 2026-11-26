//! Laufzeit von `mass_properties` bei „Hoch“ (nur im Release sinnvoll, Spec §10):
//! `cargo test -p planora-measure --release --test mass_perf -- --ignored --nocapture --test-threads=1`.
//!
//! Ziele: Quader, Zylinder, Kugel < 5 ms; Teil mit rund 500 Flächen < 1 s. Im Repo gibt es keine
//! STEP-Probe dieser Größe (die größte, `void_box.step`, hat 26 Flächen); gemessen werden alle
//! STEP-Proben aus `planora-step/tests/data` und eine Platte mit 22 × 22 Bohrungen (490 Flächen).

use planora_exchange::Progress;
use planora_kernel::primitives::{make_box, make_cylinder, make_sphere};
use planora_kernel::{Profile, ProfileLoop, Solid, extrude};
use planora_material::Accuracy;
use planora_math::{DVec2, DVec3, Frame, PI, Tolerance};
use planora_measure::mass_properties;
use planora_step::{ImportOptions, ReadLimits, StepFile, import_bodies};
use std::path::PathBuf;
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
    let dir: PathBuf = [
        env!("CARGO_MANIFEST_DIR"),
        "..",
        "planora-step",
        "tests",
        "data",
    ]
    .iter()
    .collect();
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
        }
    }
}
