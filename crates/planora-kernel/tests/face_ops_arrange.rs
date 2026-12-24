//! Anordnung versetzter Träger zu einem Körper (Teilprojekt 13, Entwurf §5.2).

use planora_kernel::face_ops::{Carrier, arrange};
use planora_kernel::*;
use planora_math::{DVec3, Frame, TAU, Tolerance};

fn tol() -> Tolerance {
    Tolerance::default()
}

fn volume(s: &Solid) -> f64 {
    planora_measure::mass_properties(s, 1e-9, &|| false)
        .unwrap()
        .volume
}

fn near(got: f64, want: f64) {
    assert!(
        (got - want).abs() <= 1e-6 * want.abs(),
        "Volumen {got}, erwartet {want}"
    );
}

fn plane(p: DVec3, n: DVec3) -> Carrier {
    Carrier {
        surface: Surface::Plane {
            frame: Frame::from_origin_normal(p, n),
        },
        patch: UvRect {
            u0: -61.3,
            u1: 60.7,
            v0: -59.9,
            v1: 62.1,
        },
        tag: None,
        extra: vec![],
    }
}

/// Die sechs Ebenen des Quaders (2, 2, 2) bis (38, 28, 20).
fn six() -> Vec<Carrier> {
    let (lo, hi) = (DVec3::splat(2.0), DVec3::new(38.0, 28.0, 20.0));
    [DVec3::X, DVec3::Y, DVec3::Z]
        .into_iter()
        .flat_map(|n| [plane(lo, -n), plane(hi, n)])
        .collect()
}

fn in_box(p: DVec3) -> bool {
    p.cmpgt(DVec3::splat(2.0)).all() && p.cmplt(DVec3::new(38.0, 28.0, 20.0)).all()
}

fn cylinder() -> Carrier {
    Carrier {
        surface: Surface::Cylinder {
            frame: Frame {
                origin: DVec3::new(7.0, 15.0, 0.0),
                ..Frame::WORLD
            },
            radius: 6.0,
        },
        patch: UvRect {
            u0: 0.0,
            u1: TAU,
            v0: -10.3,
            v1: 31.7,
        },
        tag: None,
        extra: vec![],
    }
}

#[test]
fn six_planes_make_a_box() {
    let s = arrange(&six(), &in_box, &tol()).unwrap().unwrap();
    near(volume(&s), 16848.0);
    assert_eq!(s.faces.len(), 6);
    validate(&s).unwrap();
}

#[test]
fn plane_and_cylinder() {
    let mut c = six();
    c.push(cylinder());
    let inside = |p: DVec3| in_box(p) && (p.x - 7.0).hypot(p.y - 15.0) > 6.0;
    let s = arrange(&c, &inside, &tol()).unwrap().unwrap();
    // Kreis r6 um x = 7, davon der Teil rechts von x = 2.
    let half = (5.0f64 / 6.0).acos();
    let area = 36.0 * (std::f64::consts::PI - half) + 5.0 * 11.0f64.sqrt();
    near(volume(&s), 16848.0 - 18.0 * area);
    // Die Wand x = 2 zerfällt in zwei Flächen.
    assert_eq!(AnalyticKernel::default().counts(&s).0, 8);
}

#[test]
fn duplicate_carriers_count_once() {
    let mut c = six();
    c.extend(six());
    let s = arrange(&c, &in_box, &tol()).unwrap().unwrap();
    near(volume(&s), 16848.0);
    assert_eq!(s.faces.len(), 6);
}

#[test]
fn nothing_inside() {
    assert!(arrange(&six(), &|_| false, &tol()).unwrap().is_none());
}
