//! Körper teilen (Teilprojekt 13, Etappe 3). Sollwerte aus Fusion: Entwurf §9, Fälle P.

mod shell_common;

use planora_kernel::face_ops::{Cutter, FaceOpError, split_body};
use planora_kernel::*;
use planora_math::{DVec2, DVec3, Frame, PI, Tolerance, nurbs::NurbsCurve};
use shell_common::*;
use std::sync::Arc;

type Parts = Result<(Vec<Solid>, Vec<Solid>), FaceOpError>;

fn split(s: &Solid, c: &Cutter<'_>, extend: bool) -> Parts {
    let r = split_body(s, c, extend, &Tolerance::default(), None)?;
    Ok((r.inside, r.outside))
}

fn volumes(list: &[Solid]) -> Vec<f64> {
    let mut v: Vec<f64> = list.iter().map(volume).collect();
    v.sort_by(|a, b| b.total_cmp(a));
    v
}

/// Vergleicht die Volumen beider Seiten (1e-6 relativ) und prüft jeden Körper.
fn expect(name: &str, got: Parts, inside: &[f64], outside: &[f64]) -> (Vec<Solid>, Vec<Solid>) {
    let (a, b) = got.unwrap_or_else(|e| panic!("{name}: {e} ({e:?})"));
    let near = |x: &[f64], y: &[f64]| {
        x.len() == y.len() && x.iter().zip(y).all(|(p, q)| (p - q).abs() <= 1e-6 * q)
    };
    let (va, vb) = (volumes(&a), volumes(&b));
    assert!(
        near(&va, inside) && near(&vb, outside),
        "{name}: innen {va:?}, außen {vb:?}; erwartet {inside:?}, {outside:?}"
    );
    for s in a.iter().chain(&b) {
        k().validate(s)
            .unwrap_or_else(|e| panic!("{name}: ungültig, {e}"));
    }
    (a, b)
}

fn expect_none(name: &str, got: Parts) {
    match got {
        Err(FaceOpError::NoIntersection) => {}
        other => panic!(
            "{name}: {:?}",
            other.map(|(a, b)| (volumes(&a), volumes(&b)))
        ),
    }
}

fn expect_short(name: &str, got: Parts) {
    match got {
        Err(FaceOpError::ToolTooShort) => {}
        other => panic!(
            "{name}: {:?}",
            other.map(|(a, b)| (volumes(&a), volumes(&b)))
        ),
    }
}

fn plane(origin: DVec3, n: DVec3) -> Cutter<'static> {
    Cutter::Plane(Frame::from_origin_normal(origin, n))
}

fn level(z: f64) -> Cutter<'static> {
    plane(v3(3.0, 4.0, z), DVec3::Z)
}

fn face_where(s: &Solid, test: impl Fn(&Surface, DVec3) -> bool) -> Id<Face> {
    let tol = Tolerance::default();
    s.faces
        .iter()
        .find(|(id, f)| {
            boolean::face_probe_point(s, *id, &tol).is_some_and(|p| test(&f.surface, p))
        })
        .map(|(id, _)| id)
        .expect("Fläche fehlt")
}

fn round_face(s: &Solid) -> Id<Face> {
    face_where(s, |f, _| !matches!(f, Surface::Plane { .. }))
}

fn flat_at(s: &Solid, test: impl Fn(DVec3) -> bool) -> Id<Face> {
    face_where(s, |f, p| matches!(f, Surface::Plane { .. }) && test(p))
}

/// U-Form: Boden z 0…5, zwei Schenkel von 10 mm Breite bis z = 20.
fn u_shape() -> Solid {
    minus(
        &quader(),
        &extrude_at(rect(10.0, -5.0, 30.0, 35.0), 5.0, 20.0),
    )
}

/// L-Stufe: für x > 20 nur 8 mm hoch.
fn low_step() -> Solid {
    minus(
        &quader(),
        &extrude_at(rect(20.0, -5.0, 45.0, 35.0), 8.0, 20.0),
    )
}

#[test]
fn planes() {
    let q = quader();
    expect("P1", split(&q, &level(8.0), true), &[9600.0], &[14400.0]);
    expect(
        "P1 ohne",
        split(&q, &level(8.0), false),
        &[9600.0],
        &[14400.0],
    );
    expect(
        "P1 gedreht",
        split(&q, &plane(v3(0.0, 0.0, 8.0), -DVec3::Z), true),
        &[14400.0],
        &[9600.0],
    );
    let u = u_shape();
    expect("P3", split(&u, &level(10.0), true), &[9000.0], &[3000.0; 2]);
    expect("P25", split(&u, &level(5.0), true), &[6000.0], &[4500.0; 2]);
    expect_none("P1b", split(&q, &level(30.0), true));
    expect_none("P20", split(&q, &level(20.0), true));
    let a = 15f64.to_radians();
    expect(
        "P21",
        split(
            &q,
            &plane(v3(0.0, 0.0, 10.0), v3(a.sin(), 0.0, a.cos())),
            true,
        ),
        &[5598.076211353316],
        &[18401.923788646684],
    );
    let hollow = minus(&q, &extrude_at(rect(2.0, 2.0, 38.0, 28.0), 2.0, 16.0));
    let (a, b) = expect(
        "P24",
        split(&hollow, &level(10.0), true),
        &[4512.0],
        &[4512.0],
    );
    assert_eq!((k().counts(&a[0]).0, k().counts(&b[0]).0), (11, 11));
}

#[test]
fn touching() {
    let q = quader();
    let n = v3(1.0, 0.0, 1.0).normalize();
    expect_none("Kante", split(&q, &plane(v3(40.0, 0.0, 20.0), n), true));
    expect_none(
        "Ecke",
        split(&q, &plane(v3(40.0, 30.0, 20.0), v3(1.0, 1.0, 1.0)), true),
    );
    expect(
        "Diagonale",
        split(&q, &plane(DVec3::ZERO, v3(-1.0, 0.0, 2.0)), true),
        &[12000.0],
        &[12000.0],
    );
}

#[test]
fn faces() {
    let q = quader();
    let by = |tool: &Solid, face, extend| split(&q, &Cutter::Face { solid: tool, face }, extend);
    let rod = extrude_at(ProfileLoop::circle(DVec2::new(20.0, 15.0), 5.0), -5.0, 30.0);
    let core = 25.0 * PI * 20.0;
    for extend in [true, false] {
        expect(
            "P2",
            by(&rod, round_face(&rod), extend),
            &[core],
            &[24000.0 - core],
        );
    }
    let plate = extrude_at(rect(15.0, 10.0, 25.0, 20.0), 2.0, 10.0);
    let top = flat_at(&plate, |p| (p.z - 12.0).abs() < 1e-6);
    expect("P4", by(&plate, top, true), &[14400.0], &[9600.0]);
    expect_short("P4b", by(&plate, top, false));
    let (r0, r1) = (12.0, 2.0);
    let chain = ProfileLoop::polygon(&[
        DVec2::ZERO,
        DVec2::new(r0, 0.0),
        DVec2::new(r1, 24.0),
        DVec2::new(0.0, 24.0),
    ])
    .unwrap();
    let chain = ProfileLoop {
        start: chain.start,
        segments: chain.segments[..3].to_vec(),
    };
    let frame = Frame {
        origin: v3(20.0, 15.0, -2.0),
        ..Frame::WORLD
    };
    let cone = revolve(&chain, &frame, &Tolerance::default()).unwrap();
    expect(
        "P22",
        by(&cone, round_face(&cone), true),
        &[3442.3711],
        &[20557.6289],
    );
    let ball = k()
        .transform(
            &primitives::make_sphere(10.0, &Tolerance::default()).unwrap(),
            &planora_math::DMat4::from_translation(v3(40.0, 30.0, 20.0)),
        )
        .unwrap();
    let eighth = 4.0 / 3.0 * PI * 1000.0 / 8.0;
    expect(
        "P23",
        by(&ball, round_face(&ball), true),
        &[eighth],
        &[24000.0 - eighth],
    );
    let drum = extrude_at(ProfileLoop::circle(DVec2::new(40.0, 15.0), 15.0), 5.0, 10.0);
    let half = 225.0 * PI * 10.0;
    expect(
        "P28",
        by(&drum, round_face(&drum), true),
        &[half],
        &[24000.0 - half],
    );
    expect_short("P28b", by(&drum, round_face(&drum), false));
}

#[test]
fn own_faces() {
    let s = low_step();
    let own = |face| split(&s, &Cutter::Face { solid: &s, face }, true);
    let tread = flat_at(&s, |p| (p.z - 8.0).abs() < 1e-6);
    expect("P19", own(tread), &[9600.0], &[7200.0]);
    let wall = flat_at(&s, |p| (p.x - 20.0).abs() < 1e-6);
    expect("P19b", own(wall), &[12000.0], &[4800.0]);
}

fn sweep(start: (f64, f64), segments: Vec<Segment>) -> Cutter<'static> {
    Cutter::Sweep {
        frame: Frame::WORLD,
        chain: ProfileLoop {
            start: DVec2::new(start.0, start.1),
            segments,
        },
    }
}

fn to(x: f64, y: f64) -> Segment {
    Segment::Line {
        to: DVec2::new(x, y),
    }
}

#[test]
fn curves() {
    let q = quader();
    let line = sweep((10.0, -10.0), vec![to(25.0, 40.0)]);
    for extend in [true, false] {
        expect("P5", split(&q, &line, extend), &[10500.0], &[13500.0]);
    }
    let short = sweep((10.0, 10.0), vec![to(20.0, 10.0)]);
    expect("P13", split(&q, &short, true), &[16000.0], &[8000.0]);
    expect_short("P13b", split(&q, &short, false));
    let circle = |x| Cutter::Sweep {
        frame: Frame::WORLD,
        chain: ProfileLoop::circle(DVec2::new(x, 15.0), 5.0),
    };
    let core = 25.0 * PI * 20.0;
    for extend in [true, false] {
        expect(
            "P15",
            split(&q, &circle(20.0), extend),
            &[core],
            &[24000.0 - core],
        );
        expect(
            "P15b",
            split(&q, &circle(40.0), extend),
            &[core / 2.0],
            &[24000.0 - core / 2.0],
        );
    }
    let arc = sweep(
        (30.0, 2.0),
        vec![Segment::Arc {
            center: DVec2::new(20.0, 0.0),
            sweep: PI / 3.0,
        }],
    );
    let (a, b) = expect("P16", split(&q, &arc, true), &[7308.3626], &[16691.6374]);
    assert_eq!((k().counts(&a[0]).0, k().counts(&b[0]).0), (7, 9), "P16");
    expect_short("P16b", split(&q, &arc, false));
    let zug = sweep((10.0, 5.0), vec![to(10.0, 15.0), to(30.0, 15.0)]);
    let (a, _) = expect("P27", split(&q, &zug, true), &[9000.0], &[15000.0]);
    let mut cut: Vec<_> = a[0]
        .faces
        .iter()
        .filter_map(|(_, f)| f.tag.clone())
        .filter(|t| t.role.starts_with("Teilung"))
        .collect();
    cut.sort_by(|a, b| a.role.cmp(&b.role));
    assert!(cut.iter().all(|t| t.origin == 0), "{cut:?}");
    let roles: Vec<&str> = cut.iter().map(|t| t.role.as_str()).collect();
    assert_eq!(roles, ["Teilung 1", "Teilung 2"]);
    // Rückwärts gezeichnet ändert sich beim Linienzug nichts.
    let back = sweep((30.0, 15.0), vec![to(10.0, 15.0), to(10.0, 5.0)]);
    expect("P27 zurück", split(&q, &back, true), &[9000.0], &[15000.0]);
    // Zwei Linien in einer Flucht gelten als eine gerade Kurve: links bleibt.
    let two = sweep((10.0, 10.0), vec![to(15.0, 10.0), to(20.0, 10.0)]);
    expect("gerade", split(&q, &two, true), &[16000.0], &[8000.0]);
}

/// Freiformkurve (Parabelbogen) längs durch den Quader; Sollwert von Hand: ∫ x(y) dy · 20.
#[test]
fn freeform_curve() {
    let c = NurbsCurve::new(
        2,
        vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
        vec![
            v3(10.0, -5.0, 0.0),
            v3(12.0, 15.0, 0.0),
            v3(30.0, 35.0, 0.0),
        ],
        vec![1.0; 3],
    )
    .unwrap();
    // y = −5 + 40t, x = 10 + 4t + 16t²; y ∈ [0, 30] heißt t ∈ [1/8, 7/8].
    let prim = |t: f64| 10.0 * t + 2.0 * t * t + 16.0 / 3.0 * t * t * t;
    let left = 40.0 * (prim(0.875) - prim(0.125)) * 20.0;
    let cut = sweep((10.0, -5.0), vec![Segment::Nurbs { curve: Arc::new(c) }]);
    for extend in [true, false] {
        expect(
            "Spline",
            split(&quader(), &cut, extend),
            &[left],
            &[24000.0 - left],
        );
    }
}

#[test]
fn bodies() {
    let q = quader();
    let post = extrude_at(rect(-5.0, -5.0, 5.0, 5.0), -5.0, 30.0);
    expect(
        "P11",
        split(&q, &Cutter::Body(&post), true),
        &[500.0],
        &[23500.0],
    );
    let cube = extrude_at(rect(15.0, 10.0, 25.0, 20.0), 5.0, 10.0);
    let (_, b) = expect(
        "P12",
        split(&q, &Cutter::Body(&cube), true),
        &[1000.0],
        &[23000.0],
    );
    assert_eq!(b[0].shells.len(), 2);
    let far = extrude_at(rect(60.0, 0.0, 70.0, 10.0), 0.0, 10.0);
    expect_none("daneben", split(&q, &Cutter::Body(&far), true));
}

/// Ein Zug, dessen Verlängerungen sich im Körper kreuzen, wird abgewiesen statt falsch geteilt.
#[test]
fn crossing_extensions_are_refused() {
    let hook = sweep(
        (12.0, 10.0),
        vec![Segment::Arc {
            center: DVec2::new(20.0, 10.0),
            sweep: 1.5 * PI,
        }],
    );
    match split(&quader(), &hook, true) {
        Err(FaceOpError::Unsupported(_)) => {}
        other => panic!("{:?}", other.map(|(a, b)| (volumes(&a), volumes(&b)))),
    }
}

/// Eine Werkzeugfläche mit einem Loch im Inneren des Ziels geht nicht ganz durch.
#[test]
fn a_hole_in_the_tool_face_is_a_gap() {
    let q = quader();
    for (x, y) in [(10.0, 15.0), (20.0, 15.0), (30.0, 8.0)] {
        let rod = extrude_at(ProfileLoop::circle(DVec2::new(x, y), 5.0), -5.0, 30.0);
        let plate = minus(&extrude_at(rect(-10.0, -10.0, 50.0, 40.0), 3.0, 5.0), &rod);
        let face = flat_at(&plate, |p| (p.z - 8.0).abs() < 1e-6);
        let by = |extend| {
            split(
                &q,
                &Cutter::Face {
                    solid: &plate,
                    face,
                },
                extend,
            )
        };
        expect_short("Loch", by(false));
        expect("Loch, verlängert", by(true), &[9600.0], &[14400.0]);
    }
}
