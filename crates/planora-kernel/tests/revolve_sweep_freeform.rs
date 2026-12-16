//! Drehen mit Freiformsegmenten (TP 5b, Task 2): ein Viertelkreis als exakte rationale
//! NURBS-Kurve ergibt denselben Körper wie als Bogen.

use planora_kernel::*;
use planora_math::nurbs::NurbsCurve;
use planora_math::*;
use planora_mesh::{TessellationOptions, is_watertight, mass_properties, tessellate};
use std::sync::Arc;

const PI: f64 = std::f64::consts::PI;

/// Ring r 10..20, z 0..10, Ecke oben außen als Viertelkreis r 3 (Mitte (17, 7)), entweder als
/// Bogen oder als rationale quadratische NURBS-Kurve.
fn ring_corner(nurbs: bool) -> Profile {
    let corner = if nurbs {
        let w = std::f64::consts::FRAC_1_SQRT_2;
        Segment::Nurbs {
            curve: Arc::new(
                NurbsCurve::new(
                    2,
                    vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
                    vec![
                        DVec3::new(20.0, 7.0, 0.0),
                        DVec3::new(20.0, 10.0, 0.0),
                        DVec3::new(17.0, 10.0, 0.0),
                    ],
                    vec![1.0, w, 1.0],
                )
                .unwrap(),
            ),
        }
    } else {
        Segment::Arc {
            center: DVec2::new(17.0, 7.0),
            sweep: PI / 2.0,
        }
    };
    Profile {
        outer: ProfileLoop {
            start: DVec2::new(10.0, 0.0),
            segments: vec![
                Segment::Line {
                    to: DVec2::new(20.0, 0.0),
                },
                Segment::Line {
                    to: DVec2::new(20.0, 7.0),
                },
                corner,
                Segment::Line {
                    to: DVec2::new(10.0, 10.0),
                },
                Segment::Line {
                    to: DVec2::new(10.0, 0.0),
                },
            ],
        },
        holes: vec![],
    }
}

fn volume(s: &Solid) -> f64 {
    let m = tessellate(
        s,
        &TessellationOptions {
            chord_tolerance: 1e-3,
        },
    )
    .unwrap();
    assert!(is_watertight(&m, 1e-6));
    mass_properties(&m).volume
}

fn sweep(p: &Profile, start: f64, sw: f64) -> Solid {
    let s = AnalyticKernel::default()
        .revolve_sweep(p, &Frame::WORLD, start, sw)
        .unwrap();
    assert!(validate(&s).is_ok(), "{:?}", validate(&s));
    s
}

#[test]
fn freeform_quarter_circle_ring_matches_the_arc_volume() {
    let arc = volume(&sweep(&ring_corner(false), 0.0, TAU));
    let free_solid = sweep(&ring_corner(true), 0.0, TAU);
    assert_eq!(free_solid.faces.iter().count(), 5);
    let free = volume(&free_solid);
    assert!(((free - arc) / arc).abs() < 1e-3, "{free} != {arc}");
    for v in [arc, free] {
        assert!(v > 9182.1 && v < 9218.5, "Volumen {v}");
    }
}

#[test]
fn freeform_ring_partial_turns_are_a_share_of_the_full_volume() {
    let full = volume(&sweep(&ring_corner(true), 0.0, TAU));
    // 90° (u an einer Segmentgrenze der rationalen Drehfläche) und 100° (dazwischen).
    for (start, sw) in [(0.0, PI / 2.0), (0.3, 100f64.to_radians())] {
        let s = sweep(&ring_corner(true), start, sw);
        assert_eq!(s.faces.iter().count(), 7);
        let v = volume(&s);
        let want = full * sw / TAU;
        assert!(
            ((v - want) / want).abs() < 1e-3,
            "{start}/{sw}: {v} != {want}"
        );
    }
}

#[test]
fn freeform_ending_on_the_axis_snaps_to_a_pole() {
    // Halbe Kreisscheibe r 10 als NURBS (zwei rationale Viertel), Enden auf der Achse.
    let w = std::f64::consts::FRAC_1_SQRT_2;
    let curve = NurbsCurve::new(
        2,
        vec![0.0, 0.0, 0.0, 0.5, 0.5, 1.0, 1.0, 1.0],
        vec![
            DVec3::new(1e-8, -10.0, 0.0),
            DVec3::new(10.0, -10.0, 0.0),
            DVec3::new(10.0, 0.0, 0.0),
            DVec3::new(10.0, 10.0, 0.0),
            DVec3::new(0.0, 10.0, 0.0),
        ],
        vec![1.0, w, 1.0, w, 1.0],
    )
    .unwrap();
    let p = Profile {
        outer: ProfileLoop {
            start: DVec2::new(1e-8, -10.0),
            segments: vec![
                Segment::Nurbs {
                    curve: Arc::new(curve),
                },
                Segment::Line {
                    to: DVec2::new(1e-8, -10.0),
                },
            ],
        },
        holes: vec![],
    };
    let want = 4000.0 * PI / 3.0;
    for sw in [TAU, PI / 2.0] {
        let v = volume(&sweep(&p, 0.0, sw));
        let w = want * sw / TAU;
        assert!(((v - w) / w).abs() < 1e-3, "{sw}: {v} != {w}");
    }
}

/// Vollellipse Mitte (30, 0), Halbachsen 10 (r) und 5 (z), als einzige geschlossene
/// Freiformkurve der Schleife.
fn ellipse_loop() -> ProfileLoop {
    let c = NurbsCurve::elliptic_arc(
        DVec3::new(30.0, 0.0, 0.0),
        DVec3::new(10.0, 0.0, 0.0),
        DVec3::new(0.0, 5.0, 0.0),
        0.0,
        TAU,
    )
    .unwrap();
    ProfileLoop::nurbs_loop(c).unwrap()
}

#[test]
fn closed_freeform_loop_is_one_band_full_and_partial() {
    let p = Profile {
        outer: ellipse_loop(),
        holes: vec![],
    };
    let want = 3000.0 * PI * PI; // 2π · 30 · π · 10 · 5
    for (sw, n) in [(TAU, 1), (PI / 2.0, 3), (100f64.to_radians(), 3)] {
        let s = sweep(&p, 0.0, sw);
        assert_eq!(s.faces.iter().count(), n, "{sw}");
        let v = volume(&s);
        let w = want * sw / TAU;
        assert!(((v - w) / w).abs() < 1e-3, "{sw}: {v} != {w}");
    }
    // Als Loch in einem Rechteck r 15..45, z −10..10: Hohlraum bzw. Loch der Stirnflächen.
    let holed = Profile {
        outer: ProfileLoop::rectangle(DVec2::new(15.0, -10.0), DVec2::new(45.0, 10.0)),
        holes: vec![ellipse_loop()],
    };
    let want = 2.0 * PI * 30.0 * 600.0 - want;
    for sw in [TAU, PI / 2.0] {
        let v = volume(&sweep(&holed, 0.0, sw));
        let w = want * sw / TAU;
        assert!(((v - w) / w).abs() < 1e-3, "Loch {sw}: {v} != {w}");
    }
}
