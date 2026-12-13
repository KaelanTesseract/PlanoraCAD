//! Zeitmessung: Kosten einer Mausbewegung mit Strg-Fang samt Nachbarkandidaten (TP 10 Nacharbeit,
//! Task 9). Nur Messung, kein Zeit-Assert: Das Ziel von unter 4 ms je Bewegung gilt im Release auf
//! dem Rechner des Entwicklers.
//!
//! Nur von Hand im Release-Build:
//! ```text
//! cargo nextest run -p planora-app --cargo-profile release --run-ignored only \
//!     -E 'test(/^snap_timing::/)' --no-capture
//! ```
//!
//! Je Fall 5 Läufe zu 20 Bewegungen; berichtet wird der Median je Bewegung, dazu der Anteil von
//! `edges_near` und die Grundkosten des Auswahlziels (`pick_with`) ohne Fang.
//! - `snap_cost_prism_6000_edges`: Prisma mit 2000 Seiten (6000 Kanten), Blick von oben, Zeiger
//!   auf dem Deckel.
//! - `snap_cost_freeform_plate_500`: `freiform_platte_500.step` (484 NURBS-Flächen), Blick von
//!   oben, Zeiger über einem Bereich mit vielen Kanten.

use glam::{Vec2, Vec3};
use planora_app::measure_target::{MeasureFilter, Mods, measure_pick};
use planora_app::state::AppState;
use planora_exchange::Progress;
use planora_feature::StepShape;
use planora_kernel::{AnalyticKernel, Kernel, Profile, ProfileLoop};
use planora_math::{DVec2, DVec3, Frame};
use planora_render::{Cuts, OrbitCamera, edges_near};
use planora_step::{ImportOptions, ReadLimits, StepFile, import_bodies, normalize};
use std::hint::black_box;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

const VIEW: Vec2 = Vec2::new(1920.0, 1080.0);
const MOVES: usize = 20;
const RUNS: usize = 5;
const CTRL: Mods = Mods {
    ctrl: true,
    shift: false,
};

fn place(s: &mut AppState, target: Vec3, distance: f32) {
    s.camera = OrbitCamera {
        target,
        distance,
        pitch: 1.5,
        ..OrbitCamera::default()
    };
    s.camera.set_viewport(VIEW.x, VIEW.y);
    s.fit_pending = false;
}

fn import(s: &mut AppState, name: &str, solid: planora_kernel::Solid) {
    let box_solid = AnalyticKernel::default()
        .make_box(DVec3::new(1.0, 1.0, 1.0))
        .unwrap();
    let text = normalize(&box_solid, "P").unwrap().text;
    let shape = Arc::new(StepShape::with_solid(text, 1e-6, solid));
    s.import_step(vec![(name.into(), shape)]).unwrap();
}

/// Median der Zeit je Bewegung; die Zeigerpunkte liegen leicht versetzt um `centre`.
fn median_move(s: &AppState, centre: Vec2) -> (Duration, Duration, Duration) {
    let mut runs: Vec<Duration> = (0..RUNS)
        .map(|_| {
            let t = Instant::now();
            for i in 0..MOVES {
                let p = centre + Vec2::new(i as f32 * 0.7, i as f32 * 0.3);
                black_box(measure_pick(
                    s,
                    p,
                    VIEW,
                    MeasureFilter::FaceEdgeVertex,
                    true,
                    CTRL,
                ));
            }
            t.elapsed() / MOVES as u32
        })
        .collect();
    runs.sort();
    // Nur die Hülle der Kanten (`edges_near`) ohne Kandidaten.
    let mut hull: Vec<Duration> = (0..RUNS)
        .map(|_| {
            let t = Instant::now();
            for _ in 0..MOVES {
                for b in &s.bodies {
                    black_box(edges_near(
                        &b.mesh,
                        &s.camera,
                        VIEW,
                        centre,
                        12.0,
                        Cuts::default(),
                    ));
                }
            }
            t.elapsed() / MOVES as u32
        })
        .collect();
    hull.sort();
    // Grundkosten ohne Nachbarn: das Auswahlziel allein (Flächen- und Kantentreffer).
    let mut base: Vec<Duration> = (0..RUNS)
        .map(|_| {
            let t = Instant::now();
            for i in 0..MOVES {
                let p = centre + Vec2::new(i as f32 * 0.7, i as f32 * 0.3);
                black_box(s.pick_with(p, VIEW, planora_app::state::PickFilter::MEASURE));
            }
            t.elapsed() / MOVES as u32
        })
        .collect();
    base.sort();
    (runs[RUNS / 2], hull[RUNS / 2], base[RUNS / 2])
}

#[test]
#[ignore = "Laufzeit, nur im Release"]
fn snap_cost_prism_6000_edges() {
    let mut s = AppState::new();
    let pts: Vec<DVec2> = (0..2000)
        .map(|i| {
            let a = i as f64 * std::f64::consts::TAU / 2000.0;
            DVec2::new(50.0 * a.cos(), 50.0 * a.sin())
        })
        .collect();
    let profile = Profile {
        outer: ProfileLoop::polygon(&pts).unwrap(),
        holes: vec![],
    };
    let solid = AnalyticKernel::default()
        .extrude(&profile, &Frame::WORLD, 10.0)
        .unwrap();
    let edges = solid.edges.len();
    import(&mut s, "Prisma", solid);
    place(&mut s, Vec3::new(0.0, 0.0, 10.0), 160.0);
    let centre = s
        .camera
        .project(Vec3::new(0.0, 0.0, 10.0), VIEW)
        .expect("im Bild");
    let (all, hull, base) = median_move(&s, centre);
    eprintln!(
        "prism: {edges} Kanten, je Bewegung {all:?} \
         (davon edges_near {hull:?}, Auswahlziel allein {base:?})"
    );
}

#[test]
#[ignore = "Laufzeit, nur im Release"]
fn snap_cost_freeform_plate_500() {
    let path: PathBuf = [
        env!("CARGO_MANIFEST_DIR"),
        "..",
        "planora-step",
        "tests",
        "data",
        "freiform_platte_500.step",
    ]
    .iter()
    .collect();
    let text = std::fs::read(path).unwrap();
    let file = StepFile::parse(text, &ReadLimits::DEFAULT, &Progress::new()).unwrap();
    let imp = import_bodies(&file, &ImportOptions::default(), &Progress::new()).unwrap();
    let solid = imp.bodies[0]
        .outcome
        .as_ref()
        .expect("imported")
        .solid
        .clone();
    let edges = solid.edges.len();
    let nurbs = solid
        .edges
        .iter()
        .filter(|(_, e)| matches!(e.curve, planora_kernel::Curve::Nurbs(_)))
        .count();
    let (lo, hi) = {
        let mut lo = DVec3::splat(f64::INFINITY);
        let mut hi = DVec3::splat(f64::NEG_INFINITY);
        for (_, v) in solid.vertices.iter() {
            lo = lo.min(v.point);
            hi = hi.max(v.point);
        }
        (lo, hi)
    };
    let mid = (lo + hi) / 2.0;
    let size = (hi - lo).max_element() as f32;
    let mut s = AppState::new();
    import(&mut s, "Platte", solid);
    place(
        &mut s,
        Vec3::new(mid.x as f32, mid.y as f32, hi.z as f32),
        size * 1.2,
    );
    let centre = s
        .camera
        .project(Vec3::new(mid.x as f32, mid.y as f32, hi.z as f32), VIEW)
        .expect("im Bild");
    let (all, hull, base) = median_move(&s, centre);
    eprintln!(
        "platte: {edges} Kanten ({nurbs} NURBS), je Bewegung {all:?} \
         (davon edges_near {hull:?}, Auswahlziel allein {base:?})"
    );
}
