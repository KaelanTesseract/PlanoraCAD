//! Drehen um eine Achse parallel zur Profilebene, aber nicht in ihr (TP 5c, Task 2).
//! Profil in `Frame::WORLD` (Ebene z = 0), Achse durch (0, 0, 10) in Richtung −Y.

use planora_kernel::*;
use planora_math::*;
use planora_mesh::{TessellationOptions, is_watertight, mass_properties, tessellate};

const PI: f64 = std::f64::consts::PI;

fn tol() -> Tolerance {
    Tolerance::default()
}

fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> ProfileLoop {
    ProfileLoop::rectangle(DVec2::new(x0, y0), DVec2::new(x1, y1))
}

fn plain(x0: f64, y0: f64, x1: f64, y1: f64) -> Profile {
    Profile {
        outer: rect(x0, y0, x1, y1),
        holes: vec![],
    }
}

fn axis_point() -> DVec3 {
    DVec3::new(0.0, 0.0, 10.0)
}

fn axis_dir() -> DVec3 {
    DVec3::new(0.0, -1.0, 0.0)
}

fn run(p: &Profile, sweep: f64) -> Result<Solid, KernelError> {
    revolve_offset_axis(
        p,
        &Frame::WORLD,
        axis_point(),
        axis_dir(),
        0.0,
        sweep,
        &tol(),
    )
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

fn hull(s: &Solid) -> (DVec3, DVec3) {
    let m = mesh(s);
    let mut lo = DVec3::splat(f64::INFINITY);
    let mut hi = DVec3::splat(f64::NEG_INFINITY);
    for p in &m.positions {
        lo = lo.min(*p);
        hi = hi.max(*p);
    }
    (lo, hi)
}

fn near(a: f64, b: f64) {
    assert!((a - b).abs() < 2e-3, "{a} != {b}");
}

#[test]
fn measured_case_quarter_turn() {
    let s = run(&plain(10.0, 0.0, 20.0, 10.0), PI / 2.0).unwrap();
    assert!(validate(&s).is_ok(), "{:?}", validate(&s));
    assert_eq!(s.faces.iter().count(), 6);
    assert!(is_watertight(&mesh(&s), 1e-6));
    assert_vol(&s, 750.0 * PI);
    let (lo, hi) = hull(&s);
    near(lo.x, 10.0);
    near(hi.x, 22.361);
    near(lo.z, 0.0);
    near(hi.z, 30.0);
}

#[test]
fn full_turn_maps_to_a_meridian_revolve() {
    let s = run(&plain(10.0, 0.0, 20.0, 10.0), TAU).unwrap();
    assert!(validate(&s).is_ok(), "{:?}", validate(&s));
    assert_vol(&s, 3000.0 * PI);
    let (lo, hi) = hull(&s);
    near(lo.x, -22.361);
    near(hi.x, 22.361);
    near(lo.z, -12.361);
    near(hi.z, 32.361);
}

#[test]
fn profile_with_hole_quarter_turn() {
    let p = Profile {
        outer: rect(10.0, 0.0, 30.0, 10.0),
        holes: vec![rect(15.0, 2.0, 25.0, 8.0)],
    };
    let s = run(&p, PI / 2.0).unwrap();
    assert!(validate(&s).is_ok(), "{:?}", validate(&s));
    assert!(is_watertight(&mesh(&s), 1e-6));
    assert_vol(&s, 1400.0 * PI);
}

#[test]
fn arcs_and_slanted_lines_are_refused() {
    let circle = Profile {
        outer: ProfileLoop::circle(DVec2::new(15.0, 5.0), 5.0),
        holes: vec![],
    };
    let r = run(&circle, PI / 2.0);
    assert!(matches!(r, Err(KernelError::RevolveOffsetShape)), "{r:?}");
    let tri = Profile {
        outer: ProfileLoop::polygon(&[
            DVec2::new(10.0, 0.0),
            DVec2::new(20.0, 0.0),
            DVec2::new(10.0, 10.0),
        ])
        .unwrap(),
        holes: vec![],
    };
    let r = run(&tri, PI / 2.0);
    assert!(matches!(r, Err(KernelError::RevolveOffsetShape)), "{r:?}");
}

#[test]
fn profile_over_the_foot_line_is_refused() {
    for (x0, x1) in [(-5.0, 5.0), (0.0, 10.0)] {
        let r = run(&plain(x0, 0.0, x1, 10.0), PI / 2.0);
        assert!(matches!(r, Err(KernelError::RevolveOffsetSide)), "{r:?}");
    }
}

#[test]
fn self_overlapping_sweep_is_refused() {
    let r = run(&plain(10.0, 0.0, 20.0, 10.0), TAU - 0.01);
    assert!(matches!(r, Err(KernelError::RevolveOffsetOverlap)), "{r:?}");
}

#[test]
fn axis_in_or_through_the_plane_is_refused() {
    let p = plain(10.0, 0.0, 20.0, 10.0);
    let cases = [
        (DVec3::ZERO, DVec3::new(0.0, 1.0, 0.0)),
        (axis_point(), DVec3::new(0.0, 0.0, 1.0)),
    ];
    for (pt, dir) in cases {
        let r = revolve_offset_axis(&p, &Frame::WORLD, pt, dir, 0.0, PI / 2.0, &tol());
        assert!(
            matches!(r, Err(KernelError::RevolveOffsetPlacement)),
            "{r:?}"
        );
    }
}

#[test]
fn invalid_sweeps_are_refused() {
    let p = plain(10.0, 0.0, 20.0, 10.0);
    for bad in [0.0, -1.0, f64::NAN, TAU + 0.1] {
        let r = run(&p, bad);
        assert!(matches!(r, Err(KernelError::RevolveAngle)), "{bad}: {r:?}");
    }
}

#[test]
fn clockwise_profile_and_start_angle_give_the_same_volume() {
    // Gegen den Uhrzeigersinn gelesene Eingabe und ein Startwinkel ändern das Volumen nicht.
    let cw = Profile {
        outer: ProfileLoop::polygon(&[
            DVec2::new(10.0, 0.0),
            DVec2::new(10.0, 10.0),
            DVec2::new(20.0, 10.0),
            DVec2::new(20.0, 0.0),
        ])
        .unwrap(),
        holes: vec![],
    };
    let s = revolve_offset_axis(
        &cw,
        &Frame::WORLD,
        axis_point(),
        axis_dir(),
        0.5,
        PI / 2.0,
        &tol(),
    )
    .unwrap();
    assert!(validate(&s).is_ok(), "{:?}", validate(&s));
    assert!(is_watertight(&mesh(&s), 1e-6));
    assert_vol(&s, 750.0 * PI);
}

#[test]
fn flipped_axis_on_the_other_side_works() {
    // Achse unter der Ebene, Profil auf der negativen Seite der Fußlinie.
    let s = revolve_offset_axis(
        &plain(-20.0, 0.0, -10.0, 10.0),
        &Frame::WORLD,
        DVec3::new(0.0, 0.0, -10.0),
        DVec3::new(0.0, 1.0, 0.0),
        0.0,
        1.0,
        &tol(),
    )
    .unwrap();
    assert!(validate(&s).is_ok(), "{:?}", validate(&s));
    assert!(is_watertight(&mesh(&s), 1e-6));
    assert_vol(&s, 1.0 * 1500.0);
}

#[test]
fn opposite_axis_direction_swings_to_the_other_side() {
    // Achse +Y statt −Y: das Profil schwenkt nach unten (andere Vorzeichenlage der Flächen).
    let p = Profile {
        outer: rect(10.0, 0.0, 30.0, 10.0),
        holes: vec![rect(15.0, 2.0, 25.0, 8.0)],
    };
    let s = revolve_offset_axis(
        &p,
        &Frame::WORLD,
        axis_point(),
        DVec3::new(0.0, 1.0, 0.0),
        0.3,
        PI / 2.0,
        &tol(),
    )
    .unwrap();
    assert!(validate(&s).is_ok(), "{:?}", validate(&s));
    assert!(is_watertight(&mesh(&s), 1e-6));
    assert_vol(&s, 1400.0 * PI);
    let (lo, hi) = hull(&s);
    assert!(hi.z < 10.0 + 1e-6 && lo.z < 0.0, "{lo:?} {hi:?}");
}

/// Jeder Eckpunkt, der auf einer Fläche mit Patch liegt, muss im Patch liegen (v relativ zum
/// Flächenrahmen, nicht zur Achse).
fn assert_vertices_inside_patches(s: &Solid) {
    let mut checked = 0;
    for (_, f) in s.faces.iter() {
        let Some(patch) = f.patch else { continue };
        for (_, v) in s.vertices.iter() {
            let (u, w) = f.surface.project(v.point);
            if (f.surface.point(u, w) - v.point).length() > 1e-6 {
                continue; // Punkt liegt nicht auf dieser Fläche
            }
            checked += 1;
            let u = if u > patch.u1 + 1e-6 { u - TAU } else { u };
            assert!(
                u >= patch.u0 - 1e-6 && u <= patch.u1 + 1e-6,
                "u {u} außerhalb {}..{}",
                patch.u0,
                patch.u1
            );
            assert!(
                w >= patch.v0 - 1e-6 && w <= patch.v1 + 1e-6,
                "v {w} außerhalb {}..{}",
                patch.v0,
                patch.v1
            );
        }
    }
    assert!(checked >= 4, "zu wenige Eckpunkte geprüft: {checked}");
}

#[test]
fn patches_contain_the_edges_of_their_faces() {
    let s = run(&plain(10.0, 0.0, 20.0, 10.0), PI / 2.0).unwrap();
    assert_vertices_inside_patches(&s);
    let p = Profile {
        outer: rect(10.0, 0.0, 30.0, 10.0),
        holes: vec![rect(15.0, 2.0, 25.0, 8.0)],
    };
    assert_vertices_inside_patches(&run(&p, PI / 2.0).unwrap());
}

#[test]
fn full_turn_with_hole_makes_a_cavity() {
    let p = Profile {
        outer: rect(10.0, 0.0, 30.0, 10.0),
        holes: vec![rect(15.0, 2.0, 25.0, 8.0)],
    };
    let s = run(&p, TAU).unwrap();
    assert!(validate(&s).is_ok(), "{:?}", validate(&s));
    assert_eq!(s.shells.len(), 2);
    // V = 2π · ∫x dA = 2π · 2800
    assert_vol(&s, 2.0 * PI * 2800.0);
}
