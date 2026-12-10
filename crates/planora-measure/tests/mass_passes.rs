//! P1-22: Freiformkörper, dünn wie dick, brauchen genau einen Durchlauf über alle Flächen (vor
//! Task 10 rechneten sie zweimal). Eigene Datei: Die Zähler sind thread-lokal, gezählt wird die
//! Differenz im eigenen Thread.

use planora_kernel::{Profile, ProfileLoop, Segment, Solid, Surface, extrude};
use planora_material::Accuracy;
use planora_math::nurbs::NurbsCurve;
use planora_math::{DVec2, DVec3, Frame, Tolerance};
use planora_measure::{mass_counters_for_tests, mass_properties};
use std::sync::Arc;

fn never() -> bool {
    false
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

/// Platte 100 × `t` × 100 mit Freiform-Großseiten (wie im Tempotest `mass_perf`).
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
    assert!(
        s.faces
            .iter()
            .any(|(_, f)| matches!(f.surface, Surface::Nurbs(_)))
    );
    s
}

#[test]
fn freeform_bodies_need_one_pass() {
    for t in [0.5, 20.0] {
        let s = freeform_plate(t);
        for acc in [Accuracy::Low, Accuracy::High] {
            let (before, _) = mass_counters_for_tests();
            let m = mass_properties(&s, acc.tolerance(), &never).unwrap();
            let (after, _) = mass_counters_for_tests();
            assert!(m.reached);
            assert_eq!(after - before, 1, "plate {t} mm, {acc:?}: passes");
        }
    }
}
