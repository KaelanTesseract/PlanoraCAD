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
fn hole_profile_180_has_ten_faces() {
    // r 10..30, z 0..20, Loch r 15..25, z 5..15; Fusion 18,8496 cm³
    let s = k().revolve_sweep(&holed(), &Frame::WORLD, 0.0, PI).unwrap();
    assert!(validate(&s).is_ok());
    assert_eq!(faces(&s), 10);
    assert_vol(&s, 6000.0 * PI); // 18849.56 mm³
}

#[test]
fn hole_profile_full_has_eight_faces() {
    // Volle Drehung: das Loch wird zum eingeschlossenen Hohlraum (zweite Schale).
    for sw in [TAU, TAU - 1e-12] {
        let s = sweep(&holed(), 0.0, sw);
        assert_eq!(faces(&s), 8);
        assert_eq!(s.shells.len(), 2);
        assert!(is_watertight(&mesh(&s), 1e-6));
        assert_vol(&s, 12000.0 * PI); // 37699.11 mm³
    }
}

#[test]
fn hole_touching_the_outer_edge_is_rejected_without_panic() {
    // Loch r 10..20, z 5..15 im Profil r 10..30, z 0..20: der Lochrand fällt auf den Außenrand.
    let p = Profile {
        outer: ProfileLoop::rectangle(DVec2::new(10.0, 0.0), DVec2::new(30.0, 20.0)),
        holes: vec![ProfileLoop::rectangle(
            DVec2::new(10.0, 5.0),
            DVec2::new(20.0, 15.0),
        )],
    };
    for sw in [PI / 2.0, TAU] {
        match k().revolve_sweep(&p, &Frame::WORLD, 0.0, sw) {
            Err(e) => assert!(!e.to_string().is_empty()),
            Ok(s) => panic!("Winkel {sw}: erwartet Fehler, bekam {} Flächen", faces(&s)),
        }
    }
}

fn circle(center: DVec2, r: f64) -> Profile {
    Profile {
        outer: ProfileLoop::circle(center, r),
        holes: vec![],
    }
}

#[test]
fn circle_profile_full_is_a_torus_with_one_face() {
    // Kreis Mitte (30, 0), Radius 10; Volumen 2π²·R·r²
    let s = sweep(&circle(DVec2::new(30.0, 0.0), 10.0), 0.0, TAU);
    assert_eq!(faces(&s), 1);
    assert_eq!(count_kind(&s, SurfaceKind::Torus), 1);
    assert!(is_watertight(&mesh(&s), 1e-6));
    assert_vol(&s, 6000.0 * PI * PI); // 59217.63 mm³, gleich make_torus(30, 10)
    let reference =
        mass_properties(&mesh(&planora_kernel::primitives::make_torus(30.0, 10.0))).volume;
    let got = mass_properties(&mesh(&s)).volume;
    assert!(
        ((got - reference) / reference).abs() < 1e-3,
        "{got} != {reference}"
    );
    // Zwei Nähte wie `make_torus`: eine Ecke, zwei geschlossene Kanten.
    assert_eq!(s.vertices.iter().count(), 1);
    assert_eq!(s.edges.iter().count(), 2);
}

#[test]
fn circle_profile_off_center_height_and_hole_direction() {
    // Beliebiger Mittelpunkt (auch z ≠ 0) und Kreis im Uhrzeigersinn: dasselbe Volumen.
    let mut p = circle(DVec2::new(30.0, 7.0), 10.0);
    p.outer = p.outer.try_reversed().unwrap();
    let s = sweep(&p, 0.0, TAU);
    assert_eq!(faces(&s), 1);
    assert_vol(&s, 6000.0 * PI * PI);
}

#[test]
fn circle_profile_90_degrees_is_torus_patch_with_two_discs() {
    let s = sweep(&circle(DVec2::new(30.0, 0.0), 10.0), 0.0, PI / 2.0);
    assert_eq!(faces(&s), 3);
    assert_eq!(count_kind(&s, SurfaceKind::Torus), 1);
    assert_eq!(count_kind(&s, SurfaceKind::Plane), 2);
    assert!(is_watertight(&mesh(&s), 1e-6));
    assert_vol(&s, 1500.0 * PI * PI); // 14804.41 mm³
}

#[test]
fn ring_with_circular_hole_full_and_partial() {
    // Rechteck r 10..50, z −20..20 mit kreisrundem Loch Mitte (30, 0), r 10.
    let p = Profile {
        outer: ProfileLoop::rectangle(DVec2::new(10.0, -20.0), DVec2::new(50.0, 20.0)),
        holes: vec![ProfileLoop::circle(DVec2::new(30.0, 0.0), 10.0)],
    };
    // 2π · 30 · (40·40 − π·100) = 60π · (1600 − 100π)
    let full = 60.0 * PI * (1600.0 - 100.0 * PI);
    let s = sweep(&p, 0.0, TAU);
    assert_eq!(faces(&s), 5);
    assert_eq!(s.shells.len(), 2);
    assert!(is_watertight(&mesh(&s), 1e-6));
    assert_vol(&s, full);
    let s = sweep(&p, 0.0, PI / 2.0);
    assert_eq!(faces(&s), 7);
    assert!(is_watertight(&mesh(&s), 1e-6));
    assert_vol(&s, full / 4.0);
}

#[test]
fn circle_tangent_to_the_axis_is_a_valid_horn_torus() {
    // Mitte (10, 0), r 10: berührt die Achse in einem Punkt (Horntorus).
    let s = sweep(&circle(DVec2::new(10.0, 0.0), 10.0), 0.0, TAU);
    let got = mass_properties(&mesh(&s)).volume;
    let want = 2000.0 * PI * PI; // 19739.21 mm³
    assert!(
        ((got - want) / want).abs() < 1e-3,
        "Volumen {got}, erwartet {want}"
    );
}

#[test]
fn circle_profile_start_point_does_not_matter() {
    // Derselbe Kreis, beginnend innen, oben oder (Horntorus) im Berührpunkt der Achse: immer
    // eine Torusfläche mit Naht am äußeren Parallelkreis, eine Ecke, Volumen 2π²·R·r².
    for (center, start) in [
        (DVec2::new(30.0, 0.0), DVec2::new(20.0, 0.0)),
        (DVec2::new(30.0, 0.0), DVec2::new(30.0, 10.0)),
        (DVec2::new(10.0, 0.0), DVec2::new(0.0, 0.0)),
        (DVec2::new(10.0, 0.0), DVec2::new(10.0, -10.0)),
    ] {
        let p = Profile {
            outer: ProfileLoop {
                start,
                segments: vec![Segment::Arc { center, sweep: TAU }],
            },
            holes: vec![],
        };
        let want = 2.0 * PI * PI * center.x * 100.0;
        for sw in [TAU, PI / 2.0] {
            let s = sweep(&p, 0.0, sw);
            assert_eq!(
                faces(&s),
                if sw == TAU { 1 } else { 3 },
                "{center:?} {start:?}"
            );
            assert!(is_watertight(&mesh(&s), 1e-6), "{center:?} {start:?} {sw}");
            let got = mass_properties(&mesh(&s)).volume;
            let w = want * sw / TAU;
            assert!(
                ((got - w) / w).abs() < 1e-3,
                "{center:?} {start:?} {sw}: {got} != {w}"
            );
            if sw == TAU {
                let v: Vec<DVec3> = s.vertices.iter().map(|(_, v)| v.point).collect();
                assert_eq!(v.len(), 1);
                assert!(v[0].distance(DVec3::new(center.x + 10.0, 0.0, center.y)) < 1e-9);
            }
        }
    }
}

#[test]
fn half_disc_on_the_axis_full_is_a_sphere_90_has_three_faces() {
    // Halbe Kreisscheibe r 10 an der Achse: Bogen von (0, −10) über (10, 0) nach (0, 10).
    let p = Profile {
        outer: ProfileLoop {
            start: DVec2::new(0.0, -10.0),
            segments: vec![
                Segment::Arc {
                    center: DVec2::ZERO,
                    sweep: PI,
                },
                Segment::Line {
                    to: DVec2::new(0.0, -10.0),
                },
            ],
        },
        holes: vec![],
    };
    let s_full = sweep(&p, 0.0, TAU);
    assert_eq!(faces(&s_full), 1);
    assert_vol(&s_full, 4000.0 * PI / 3.0); // 4188.79 mm³
    let s_90 = sweep(&p, 0.0, PI / 2.0);
    assert_eq!(faces(&s_90), 3);
    assert!(is_watertight(&mesh(&s_90), 1e-6));
    assert_vol(&s_90, 1000.0 * PI / 3.0);
}

#[test]
fn ring_with_arc_corner_has_a_torus_patch() {
    let s = sweep(&ring_with_arc_corner(), 0.0, TAU);
    assert_eq!(count_kind(&s, SurfaceKind::Torus), 1);
    let v = mass_properties(&mesh(&s)).volume;
    // 3000π minus 2π·r̄·1,9314 mit r̄ ∈ [17, 20]
    assert!(v > 9182.1 && v < 9218.5, "Volumen {v}");
}

fn about(p: &Profile, start: f64, sw: f64) -> Result<Solid, KernelError> {
    revolve_about_line(
        p,
        DVec2::new(0.0, 0.0),
        DVec2::new(0.0, 10.0),
        &Frame::WORLD,
        start,
        sw,
        &Tolerance::default(),
    )
}

fn roles(s: &Solid) -> Vec<String> {
    s.faces
        .iter()
        .map(|(_, f)| f.tag.as_ref().map(|t| t.role.clone()).unwrap_or_default())
        .collect()
}

#[test]
fn about_line_old_path_is_used_where_it_used_to_work() {
    let p = touching();
    let new = about(&p, 0.0, TAU).unwrap();
    let (chain, frame) = revolve_chain(
        &p,
        DVec2::new(0.0, 0.0),
        DVec2::new(0.0, 10.0),
        &Frame::WORLD,
        1e-6,
    )
    .unwrap();
    let old = k().revolve(&chain, &frame).unwrap();
    assert_eq!(roles(&new), roles(&old));
    // Bitgleich: dieselben Ecken, Kanten und Flächen in derselben Reihenfolge.
    assert_eq!(format!("{new:?}"), format!("{old:?}"));
    assert_vol(&new, 4000.0 * PI); // 12566.37
}

#[test]
fn sweep_exactly_at_the_full_threshold_is_full() {
    // Grenze `sweep ≥ TAU − tol.angular` gilt noch als volle Drehung (neuer und alter Weg).
    let sw = TAU - Tolerance::default().angular;
    let s = sweep(&holed(), 0.0, sw);
    assert_eq!(faces(&s), 8);
    assert_eq!(s.shells.len(), 2);
    let old = about(&touching(), 0.0, TAU).unwrap();
    let at = about(&touching(), 0.0, sw).unwrap();
    assert_eq!(format!("{at:?}"), format!("{old:?}"));
}

#[test]
fn about_line_partial_with_axis_edge_uses_the_new_path() {
    let s = about(&touching(), 0.0, PI / 2.0).unwrap();
    assert!(validate(&s).is_ok());
    assert_eq!(faces(&s), 5);
    assert_vol(&s, 1000.0 * PI);
}

#[test]
fn about_line_ring_without_axis_edge_works_where_old_chain_failed() {
    assert!(matches!(
        revolve_chain(
            &ring(),
            DVec2::new(0.0, 0.0),
            DVec2::new(0.0, 10.0),
            &Frame::WORLD,
            1e-6
        ),
        Err(KernelError::RevolveNoAxisEdge)
    ));
    let s = about(&ring(), 0.0, TAU).unwrap();
    assert!(validate(&s).is_ok());
    assert_eq!(faces(&s), 4);
    assert_vol(&s, 3000.0 * PI);
    // Loch: der alte Weg meldet `RevolveHole`, der neue baut den Körper.
    let s = about(&holed(), 0.0, TAU).unwrap();
    assert_eq!(faces(&s), 8);
    assert_vol(&s, 12000.0 * PI);
}

#[test]
fn about_line_forwards_both_sides_error_of_the_old_path() {
    let p = Profile {
        outer: ProfileLoop::polygon(&[
            DVec2::new(0.0, 0.0),
            DVec2::new(10.0, 0.0),
            DVec2::new(10.0, 20.0),
            DVec2::new(0.0, 20.0),
            DVec2::new(0.0, 12.0),
            DVec2::new(-5.0, 10.0),
            DVec2::new(0.0, 8.0),
        ])
        .unwrap(),
        holes: vec![],
    };
    for (start, sw) in [(0.0, TAU), (0.0, PI)] {
        let r = about(&p, start, sw);
        assert!(
            matches!(r, Err(KernelError::RevolveBothSides)),
            "{start}/{sw}: {r:?}"
        );
    }
}
