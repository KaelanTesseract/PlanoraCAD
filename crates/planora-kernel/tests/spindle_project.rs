//! `Surface::project` beim Spindeltorus (kleiner Radius größer als der große): Rundreise
//! Parameter → Punkt → Parameter → Punkt.

use planora_kernel::Surface;
use planora_math::{Frame, TAU};

#[test]
fn spindle_torus_projection_round_trips_inside_and_outside() {
    let (a, b) = (2.0f64, 5.0f64);
    let s = Surface::Torus {
        frame: Frame::WORLD,
        major: a,
        minor: b,
    };
    for i in 0..24 {
        for j in 0..24 {
            let (u, v) = (TAU * (i as f64 + 0.3) / 24.0, TAU * (j as f64 + 0.2) / 24.0);
            let p = s.point(u, v);
            let (pu, pv) = s.project(p);
            let q = s.point(pu, pv);
            assert!(
                p.distance(q) < 1e-9,
                "u={u} v={v}: {p:?} statt {q:?} (Parameter {pu}, {pv})"
            );
        }
    }
}

#[test]
fn ring_torus_projection_is_unchanged() {
    let s = Surface::Torus {
        frame: Frame::WORLD,
        major: 10.0,
        minor: 2.0,
    };
    let p = s.point(1.0, 4.0);
    assert_eq!(
        s.project(p).1,
        p.z.atan2((p.x * p.x + p.y * p.y).sqrt() - 10.0)
    );
}
