//! Kleinster Radius auf importierten NURBS-Flächen (Krümmung, Task 2): nie größer als ein fein
//! abgetasteter Vergleichswert (Anti-Ziel der Spec), schnell genug und abbrechbar.

use planora_exchange::Progress;
use planora_kernel::boolean::{face_geom, face_polys, winding};
use planora_kernel::curvature::face_min_radius;
use planora_kernel::{Face, Solid, Surface};
use planora_math::DVec2;
use planora_step::{ImportOptions, ReadLimits, StepFile, import_bodies};
use std::cell::Cell;
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// Zeitgrenze je Fläche.
const FACE_LIMIT: Duration = Duration::from_secs(5);
/// Größter Abstand zwischen zwei Abfragen von `cancel` (Reaktionszeit des Abbruchs).
const CANCEL_GAP: Duration = Duration::from_millis(200);
/// Feines Vergleichsraster je Richtung.
const FINE: usize = 400;

fn data(name: &str) -> String {
    let path: PathBuf = [env!("CARGO_MANIFEST_DIR"), "tests", "data", name]
        .iter()
        .collect();
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn solids(name: &str) -> Vec<Solid> {
    let text = data(name);
    let file = StepFile::parse(
        text.as_bytes().to_vec(),
        &ReadLimits::DEFAULT,
        &Progress::new(),
    )
    .expect("file loads");
    let imp = import_bodies(&file, &ImportOptions::default(), &Progress::new()).expect("import");
    imp.bodies
        .into_iter()
        .filter_map(|b| b.outcome.ok().map(|n| n.solid))
        .collect()
}

/// `1/max|k|` über `FINE × FINE` Rasterpunkte (Zellmitten) über `face.patch` bzw. dem
/// Flächenbereich, nur Punkte innerhalb der Fläche (Windungszahl wie im Kernel, mit
/// Periodenverschiebungen); `None` ohne Punkt innerhalb oder bei ebener Fläche.
fn fine_radius(solid: &Solid, id: planora_kernel::Id<Face>) -> Option<f64> {
    let f = &solid.faces[id];
    let Surface::Nurbs(d) = &f.surface else {
        unreachable!()
    };
    let ((u0, u1), (v0, v1)) = d.surface().domain();
    let (u0, u1, v0, v1) = f
        .patch
        .map_or((u0, u1, v0, v1), |p| (p.u0, p.u1, p.v0, p.v1));
    let g = face_geom(solid, id);
    let polys = face_polys(&g);
    let shifts = |p: Option<f64>| p.map_or(vec![0.0], |t| vec![-t, 0.0, t]);
    let (su, sv) = (shifts(f.surface.u_period()), shifts(f.surface.v_period()));
    let sense = if f.same_sense { 1 } else { -1 };
    let inside = |u: f64, v: f64| {
        let mut w = 0;
        for poly in &polys {
            for du in &su {
                for dv in &sv {
                    w += winding(poly, DVec2::new(u + du, v + dv));
                }
            }
        }
        w * sense >= 1
    };
    let mut best: Option<f64> = None;
    for i in 0..FINE {
        for j in 0..FINE {
            let u = u0 + (u1 - u0) * (i as f64 + 0.5) / FINE as f64;
            let v = v0 + (v1 - v0) * (j as f64 + 0.5) / FINE as f64;
            let (wu, wv) = d.wrap(u, v);
            if !inside(wu, wv) {
                continue;
            }
            let c = f.curvature(wu, wv);
            if c.is_finite() {
                best = Some(best.map_or(c.max_abs(), |b: f64| b.max(c.max_abs())));
            }
        }
    }
    best.filter(|k| *k > 1e-9).map(|k| 1.0 / k)
}

#[test]
fn step_nurbs_never_exceeds_fine_sampling() {
    let mut checked = 0;
    for solid in solids("rational_bspline.step") {
        for (id, f) in solid.faces.iter() {
            if !matches!(f.surface, Surface::Nurbs(_)) {
                continue;
            }
            // Abstand zwischen den Abfragen von `cancel` messen (Reaktionszeit des Abbruchs).
            let last = Cell::new(Instant::now());
            let gap = Cell::new(Duration::ZERO);
            let poll = || {
                let now = Instant::now();
                gap.set(gap.get().max(now - last.get()));
                last.set(now);
                false
            };
            let start = Instant::now();
            let got = face_min_radius(&solid, id, &[], &poll).expect("not cancelled");
            let took = start.elapsed();
            gap.set(gap.get().max(last.get().elapsed()));
            assert!(took < FACE_LIMIT, "face {id:?} took {took:?}");
            assert!(
                gap.get() < CANCEL_GAP,
                "face {id:?}: cancel gap {:?}",
                gap.get()
            );

            let fine = fine_radius(&solid, id);
            match (got, fine) {
                (Some(r), Some(fine)) => {
                    // Eine Spitze (`Sharp`) hat keinen Radius zum Vergleichen.
                    if let Some(radius) = r.radius() {
                        assert!(
                            radius <= fine * (1.0 + 1e-9) && radius >= 0.5 * fine,
                            "face {id:?}: radius {radius} vs fine {fine}"
                        );
                        checked += 1;
                    }
                }
                (None, Some(fine)) => panic!("face {id:?}: flat, fine {fine}"),
                // Feinraster ohne Punkt innerhalb bzw. eben: nichts zu vergleichen.
                (_, None) => {}
            }
        }
    }
    assert!(checked >= 2, "only {checked} NURBS faces compared");
}
