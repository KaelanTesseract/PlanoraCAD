//! Eckenschleifen (TP 5a): Ecke eines Körpers im Inneren einer Fläche des anderen. Masse,
//! Flächenwerte und Abstände übergehen die Kante der Länge 0.

use planora_kernel::*;
use planora_math::*;
use planora_measure::*;
use std::sync::Arc;

fn k() -> AnalyticKernel {
    AnalyticKernel::default()
}

fn cube(size: f64) -> Solid {
    k().make_box(DVec3::splat(size)).unwrap()
}

/// Würfel 10 ∪ Würfel 10, dessen Ecke (über die Raumdiagonale +x) die Mitte von x = 10 berührt.
fn touching() -> Solid {
    let q = DQuat::from_rotation_arc(DVec3::ONE.normalize(), DVec3::X);
    let tip = k().transform(&cube(10.0), &DMat4::from_quat(q)).unwrap();
    let tip = k()
        .transform(&tip, &DMat4::from_translation(DVec3::new(10.0, 5.0, 5.0)))
        .unwrap();
    k().boolean(&cube(10.0), &tip, BoolOp::Union).unwrap()
}

fn never() -> bool {
    false
}

#[test]
fn measuring_ignores_the_vertex_loop() {
    let s = touching();
    let (fid, _) = s
        .faces
        .iter()
        .find(|(_, f)| f.inner.iter().any(|l| s.is_vertex_loop(l)))
        .unwrap();
    let m = mass_properties(&s, 1e-6, &never).unwrap();
    assert!((m.volume - 2000.0).abs() < 1e-6, "{}", m.volume);
    assert!((m.area - 1200.0).abs() < 1e-6, "{}", m.area);
    assert!((face_area(&s, fid) - 100.0).abs() < 1e-9);
    assert!((loop_length(&s, fid) - 40.0).abs() < 1e-9);
    let s = Arc::new(s);
    let face = Element::Face {
        solid: s.clone(),
        face: fid,
    };
    let c = closest(&face, &Element::Point(DVec3::new(9.0, 2.0, 2.0)), &never).unwrap();
    assert!((c.distance - 1.0).abs() < 1e-9, "{c:?}");
    let far = Element::Body {
        solid: Arc::new(
            k().transform(
                &cube(1.0),
                &DMat4::from_translation(DVec3::new(-3.0, 0.0, 0.0)),
            )
            .unwrap(),
        ),
    };
    let c = closest(&Element::Body { solid: s }, &far, &never).unwrap();
    assert!((c.distance - 2.0).abs() < 1e-9, "{c:?}");
}

/// Quadratisches Prisma (Seite 5, Höhe `h`), um 45° um z gedreht, Kante bei (10, 5, `z`).
fn prism(h: f64, z: f64) -> Solid {
    let r = DMat4::from_rotation_z(std::f64::consts::FRAC_PI_4);
    let b = k().make_box(DVec3::new(5.0, 5.0, h)).unwrap();
    let c = k().transform(&b, &r).unwrap();
    let corner = r.transform_point3(DVec3::new(0.0, 5.0, 0.0));
    k().transform(
        &c,
        &DMat4::from_translation(DVec3::new(10.0, 5.0, z) - corner),
    )
    .unwrap()
}

/// Schlitz (TP 5a): Die Berührkante liegt im Inneren von x = 10 bzw. läuft vom Rand hinein.
/// Masse und Flächenwerte wie ohne Schlitz; der Schlitz zählt zur Randlänge zweimal (Fusion).
#[test]
fn measuring_a_body_with_a_slit() {
    for (h, z, vol, area, inner) in [
        (5.0, 2.0, 1125.0, 750.0, true),
        (10.0, 5.0, 1250.0, 850.0, false),
    ] {
        let s = k()
            .boolean(&cube(10.0), &prism(h, z), BoolOp::Union)
            .unwrap();
        let (fid, f) = s
            .faces
            .iter()
            .find(|(_, f)| match &f.surface {
                Surface::Plane { frame } => {
                    frame.z.x.abs() > 0.99 && (frame.origin.x - 10.0).abs() < 1e-9
                }
                _ => false,
            })
            .unwrap();
        assert_eq!(f.inner.len(), usize::from(inner));
        let m = mass_properties(&s, 1e-6, &never).unwrap();
        assert!((m.volume - vol).abs() < 1e-6, "{}", m.volume);
        assert!((m.area - area).abs() < 1e-6, "{}", m.area);
        assert!((face_area(&s, fid) - 100.0).abs() < 1e-9);
        let c = closest(
            &Element::Face {
                solid: Arc::new(s.clone()),
                face: fid,
            },
            &Element::Point(DVec3::new(9.0, 2.0, 2.0)),
            &never,
        )
        .unwrap();
        assert!((c.distance - 1.0).abs() < 1e-9, "{c:?}");
    }
}
