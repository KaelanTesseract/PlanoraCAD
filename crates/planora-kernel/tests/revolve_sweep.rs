//! Drehen mit Teilwinkel, Startwinkel und Profilen ohne Achskante (TP 5b, Task 1).
//! Sollwerte aus Fusion (cm³ × 1000 = mm³), Profil in (r, z), Drehachse = z von `Frame::WORLD`.

use planora_kernel::*;
use planora_math::*;
use planora_mesh::{TessellationOptions, is_watertight, mass_properties, tessellate};

const PI: f64 = std::f64::consts::PI;

fn k() -> AnalyticKernel {
    AnalyticKernel::default()
}

fn rect_profile(r0: f64, z0: f64, r1: f64, z1: f64) -> Profile {
    Profile {
        outer: ProfileLoop::rectangle(DVec2::new(r0, z0), DVec2::new(r1, z1)),
        holes: vec![],
    }
}

/// r 10..20, z 0..10, berührt die Achse nicht.
fn ring() -> Profile {
    rect_profile(10.0, 0.0, 20.0, 10.0)
}

/// r 0..20, z 0..10, eine Kante auf der Achse.
fn touching() -> Profile {
    rect_profile(0.0, 0.0, 20.0, 10.0)
}

/// Dreieck mit Spitze auf der Achse.
fn triangle() -> Profile {
    Profile {
        outer: ProfileLoop::polygon(&[
            DVec2::new(0.0, 0.0),
            DVec2::new(10.0, -5.0),
            DVec2::new(10.0, 5.0),
        ])
        .unwrap(),
        holes: vec![],
    }
}

/// Ring r 10..20, z 0..10, Ecke oben außen als Viertelkreis mit Radius 3 (Torusstück).
fn ring_with_arc_corner() -> Profile {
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
                Segment::Arc {
                    center: DVec2::new(17.0, 7.0),
                    sweep: PI / 2.0,
                },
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

fn faces(s: &Solid) -> usize {
    s.faces.iter().count()
}

fn count_kind(s: &Solid, kind: SurfaceKind) -> usize {
    s.faces
        .iter()
        .filter(|(_, f)| f.surface.kind() == kind)
        .count()
}

fn mesh(s: &Solid) -> planora_mesh::Mesh {
    tessellate(
        s,
        &TessellationOptions {
            chord_tolerance: 1e-3,
        },
    )
    .unwrap()
}

fn assert_vol(s: &Solid, want: f64) {
    let got = mass_properties(&mesh(s)).volume;
    assert!(
        ((got - want) / want).abs() < 1e-3,
        "Volumen {got}, erwartet {want}"
    );
}

fn sweep(p: &Profile, start: f64, sweep: f64) -> Solid {
    let s = k().revolve_sweep(p, &Frame::WORLD, start, sweep).unwrap();
    assert!(validate(&s).is_ok(), "{:?}", validate(&s));
    s
}

#[test]
fn ring_full_turn_has_four_faces_no_pole() {
    let s = k().revolve_sweep(&ring(), &Frame::WORLD, 0.0, TAU).unwrap();
    assert!(validate(&s).is_ok());
    assert_eq!(faces(&s), 4); // 2 Ebenen, 2 Zylinder, keine Stirnflächen
    assert_eq!(count_kind(&s, SurfaceKind::Cylinder), 2);
    assert_eq!(validate(&s).unwrap().genus, 1);
    assert_vol(&s, 3000.0 * PI); // Fusion 3π cm³ = 9424.78 mm³
}

#[test]
fn ring_90_degrees_has_six_faces() {
    let s = sweep(&ring(), 0.0, PI / 2.0);
    assert_eq!(faces(&s), 6);
    assert_vol(&s, 750.0 * PI); // 2356.19
}

#[test]
fn start_angle_moves_the_begin() {
    // θ 90°..180°
    let s = sweep(&ring(), PI / 2.0, PI / 2.0);
    let pts: Vec<DVec3> = s.vertices.iter().map(|(_, v)| v.point).collect();
    assert!(!pts.is_empty());
    for p in &pts {
        assert!(
            p.x <= 1e-9 && p.y >= -1e-9,
            "Ecke {p:?} außerhalb 90°..180°"
        );
    }
    assert!(pts.iter().any(|p| (p.y - 20.0).abs() <= 1e-9));
}

#[test]
fn ring_start_minus_90_sweep_180_is_symmetric_90() {
    let s = sweep(&ring(), -PI / 2.0, PI);
    assert_vol(&s, 1500.0 * PI); // 4712.39
}

#[test]
fn start_minus_45_sweep_135_is_two_sides_90_and_45() {
    let s = sweep(&ring(), -PI / 4.0, 3.0 * PI / 4.0);
    assert_vol(&s, 1125.0 * PI); // 3534.29
}

#[test]
fn sweep_full_within_angular_tolerance_is_full() {
    let s = sweep(&ring(), 0.0, TAU - 1e-12);
    assert_eq!(faces(&s), 4);
    assert_vol(&s, 3000.0 * PI);
}

#[test]
fn profile_touching_the_axis_90_has_five_faces() {
    let s = sweep(&touching(), 0.0, PI / 2.0);
    assert_eq!(faces(&s), 5);
    assert_vol(&s, 1000.0 * PI); // 3141.59
}

#[test]
fn profile_touching_the_axis_full_equals_old_revolve() {
    let s = sweep(&touching(), 0.0, TAU);
    let chain = ProfileLoop {
        start: DVec2::new(0.0, 0.0),
        segments: vec![
            Segment::Line {
                to: DVec2::new(20.0, 0.0),
            },
            Segment::Line {
                to: DVec2::new(20.0, 10.0),
            },
            Segment::Line {
                to: DVec2::new(0.0, 10.0),
            },
        ],
    };
    let old = k().revolve(&chain, &Frame::WORLD).unwrap();
    let v_new = mass_properties(&mesh(&s)).volume;
    let v_old = mass_properties(&mesh(&old)).volume;
    assert!(((v_new - v_old) / v_old).abs() < 1e-6, "{v_new} != {v_old}");
    assert_vol(&s, 4000.0 * PI); // 12566.37
}

#[test]
fn triangle_apex_on_axis_full_has_three_faces() {
    let s = sweep(&triangle(), 0.0, TAU);
    assert_eq!(faces(&s), 3);
    assert_vol(&s, 2000.0 * PI / 3.0); // 2094.40
}

#[test]
fn bad_sweep_is_named_error() {
    for bad in [0.0, -1.0, f64::NAN, TAU + 0.1, f64::INFINITY] {
        let r = k().revolve_sweep(&ring(), &Frame::WORLD, 0.0, bad);
        assert!(
            matches!(r, Err(KernelError::RevolveAngle)),
            "Winkel {bad}: {r:?}"
        );
    }
    assert!(!KernelError::RevolveAngle.to_string().is_empty());
}

#[test]
fn axis_profile_without_axis_edge_is_accepted_old_chain_is_not() {
    let (pa, pb) = (DVec2::new(0.0, 0.0), DVec2::new(0.0, 10.0));
    let p = rect_profile(10.0, 0.0, 20.0, 10.0);
    assert!(matches!(
        revolve_chain(&p, pa, pb, &Frame::WORLD, 1e-6),
        Err(KernelError::RevolveNoAxisEdge)
    ));
    let (rz, _) = axis_profile(&p, pa, pb, &Frame::WORLD, 1e-6).unwrap();
    let pts = rz.outer.chain_points();
    assert_eq!(rz.outer.segments.len(), 4);
    for q in &pts {
        assert!(q.x >= 10.0 - 1e-9 && q.x <= 20.0 + 1e-9, "{q:?}");
        assert!(q.y >= -1e-9 && q.y <= 10.0 + 1e-9, "{q:?}");
    }
}

#[test]
fn axis_profile_profile_on_negative_side_gives_same_volume() {
    let (pa, pb) = (DVec2::new(0.0, 0.0), DVec2::new(0.0, 10.0));
    let p = rect_profile(-20.0, 0.0, -10.0, 10.0);
    let (rz, frame) = axis_profile(&p, pa, pb, &Frame::WORLD, 1e-6).unwrap();
    assert!(frame.x.distance(-DVec3::X) < 1e-12, "{:?}", frame.x);
    let s = k().revolve_sweep(&rz, &frame, 0.0, TAU).unwrap();
    assert!(validate(&s).is_ok());
    assert_vol(&s, 3000.0 * PI);
}

#[test]
fn axis_profile_crossing_the_axis_is_named_error() {
    let (pa, pb) = (DVec2::new(0.0, 0.0), DVec2::new(0.0, 10.0));
    let p = rect_profile(-10.0, 0.0, 20.0, 10.0);
    let r = axis_profile(&p, pa, pb, &Frame::WORLD, 1e-6);
    assert!(matches!(r, Err(KernelError::RevolveBothSides)), "{r:?}");
    assert!(!KernelError::RevolveBothSides.to_string().is_empty());
}

#[test]
fn partial_cone_and_torus_patches_have_the_right_volume() {
    // Dreieck 90°: ein Viertel des vollen Körpers (Kegel mit Teilwinkel).
    let s = sweep(&triangle(), 0.0, PI / 2.0);
    assert_eq!(faces(&s), 5);
    assert_vol(&s, 2000.0 * PI / 3.0 / 4.0);
    // Ring mit Eckenviertelkreis: ein Viertel des vollen Körpers (Torusstück mit Teilwinkel).
    let full = sweep(&ring_with_arc_corner(), 0.0, TAU);
    let quarter = sweep(&ring_with_arc_corner(), 0.3, PI / 2.0);
    assert_eq!(count_kind(&quarter, SurfaceKind::Torus), 1);
    assert_eq!(faces(&quarter), 7);
    let v_full = mass_properties(&mesh(&full)).volume;
    assert!(v_full > 9182.1 && v_full < 9218.5, "{v_full}");
    assert_vol(&quarter, v_full / 4.0);
}

#[test]
fn partial_bodies_tessellate_watertight() {
    let bodies = [
        sweep(&ring(), 0.0, PI / 2.0),
        sweep(&touching(), 0.0, PI / 2.0),
        sweep(&triangle(), 0.0, TAU),
        sweep(&triangle(), 0.0, PI / 2.0),
        sweep(&ring_with_arc_corner(), 0.0, TAU),
        sweep(&ring_with_arc_corner(), 0.3, PI / 2.0),
        sweep(&ring(), 1.0, 3.0 * PI / 2.0),
    ];
    for (i, s) in bodies.iter().enumerate() {
        assert!(validate(s).is_ok(), "Körper {i}: {:?}", validate(s));
        assert!(is_watertight(&mesh(s), 1e-6), "Körper {i} ist nicht dicht");
    }
}

#[test]
fn face_roles_name_sides_and_caps() {
    let s = sweep(&ring(), 0.0, PI / 2.0);
    let mut roles: Vec<String> = s
        .faces
        .iter()
        .filter_map(|(_, f)| f.tag.as_ref().map(|t| t.role.clone()))
        .collect();
    roles.sort();
    assert_eq!(
        roles,
        [
            "Anfang",
            "Ende",
            "Fläche 1",
            "Fläche 2",
            "Fläche 3",
            "Fläche 4"
        ]
    );
}

/// r 10..30, z 0..20 mit Loch r 15..25, z 5..15.
fn holed() -> Profile {
    Profile {
        outer: ProfileLoop::rectangle(DVec2::new(10.0, 0.0), DVec2::new(30.0, 20.0)),
        holes: vec![ProfileLoop::rectangle(
            DVec2::new(15.0, 5.0),
            DVec2::new(25.0, 15.0),
        )],
    }
}

#[test]
fn hole_profile_full_turn_is_named_rejection_not_invalid_body() {
    // Der Hohlraum (zweite Schale) fehlt noch: benannt ablehnen statt Ok(ungültig).
    for sw in [TAU, TAU - 1e-12] {
        let r = k().revolve_sweep(&holed(), &Frame::WORLD, 0.0, sw);
        match r {
            Err(e @ KernelError::UnsupportedSegment(_)) => assert!(!e.to_string().is_empty()),
            other => panic!("Winkel {sw}: erwartet benannte Ablehnung, bekam {other:?}"),
        }
    }
    // Mit Teilwinkel öffnet sich das Loch zu den Stirnflächen: gültiger Körper.
    let s = sweep(&holed(), 0.0, PI);
    assert_eq!(faces(&s), 10);
    assert_vol(&s, 6000.0 * PI);
}
