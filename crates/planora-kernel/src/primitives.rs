use crate::error::KernelError;
use crate::extrude::extrude;
use crate::geometry::{Curve, Surface, UvRect};
use crate::ids::Id;
use crate::profile::{Profile, ProfileLoop, Segment};
use crate::revolve::revolve;
use crate::topology::{Edge, Face, HalfEdge, Loop, Solid};
use crate::validate::validate;
use planora_math::{DVec2, DVec3, Frame, PI, TAU, Tolerance};

fn check(dimension: f64, tol: &Tolerance) -> Result<(), KernelError> {
    if dimension.is_finite() && dimension > tol.linear {
        Ok(())
    } else {
        Err(KernelError::InvalidDimension(dimension))
    }
}

/// Quader mit einer Ecke im Ursprung, ausgedehnt in +x, +y, +z.
pub fn make_box(size: DVec3, tol: &Tolerance) -> Result<Solid, KernelError> {
    check(size.x, tol)?;
    check(size.y, tol)?;
    check(size.z, tol)?;
    let profile = Profile {
        outer: ProfileLoop::rectangle(DVec2::ZERO, DVec2::new(size.x, size.y)),
        holes: vec![],
    };
    extrude(&profile, &Frame::WORLD, size.z, tol)
}

/// Zylinder um die z-Achse, Boden im Ursprung.
pub fn make_cylinder(radius: f64, height: f64, tol: &Tolerance) -> Result<Solid, KernelError> {
    check(radius, tol)?;
    check(height, tol)?;
    let profile = Profile {
        outer: ProfileLoop::circle(DVec2::ZERO, radius),
        holes: vec![],
    };
    extrude(&profile, &Frame::WORLD, height, tol)
}

/// Kugel um den Ursprung (Pole auf der z-Achse).
pub fn make_sphere(radius: f64, tol: &Tolerance) -> Result<Solid, KernelError> {
    check(radius, tol)?;
    let chain = ProfileLoop {
        start: DVec2::new(0.0, -radius),
        segments: vec![Segment::Arc {
            center: DVec2::ZERO,
            sweep: PI,
        }],
    };
    revolve(&chain, &Frame::WORLD, tol)
}

/// Kegel um die z-Achse: Grundkreis (Radius `radius`) im Ursprung, Spitze bei `z = height`.
pub fn make_cone(radius: f64, height: f64, tol: &Tolerance) -> Result<Solid, KernelError> {
    check(radius, tol)?;
    check(height, tol)?;
    let chain = ProfileLoop {
        start: DVec2::ZERO,
        segments: vec![
            Segment::Line {
                to: DVec2::new(radius, 0.0),
            },
            Segment::Line {
                to: DVec2::new(0.0, height),
            },
        ],
    };
    revolve(&chain, &Frame::WORLD, tol)
}

/// Vollring um die z-Achse, Mitte im Ursprung: eine Torusfläche mit zwei Nähten (Meridiankreis bei
/// u = 0, äußerer Parallelkreis bei v = 0). `revolve` kann keinen ganzen Torus bauen, daher von
/// Hand. Panik, wenn der Körper nicht gültig ist (etwa Horn- oder Spindeltorus, `major ≤ minor`).
pub fn make_torus(major: f64, minor: f64) -> Solid {
    assert!(
        minor.is_finite() && minor > 0.0 && major.is_finite() && major > minor,
        "make_torus needs 0 < minor < major, got major = {major}, minor = {minor}"
    );
    let mut s = Solid::new();
    let v = s.add_vertex(DVec3::new(major + minor, 0.0, 0.0));
    // Meridiankreis bei u = 0: Punkt(t) = Torus(u = 0, v = t).
    let meridian = Frame {
        origin: DVec3::new(major, 0.0, 0.0),
        x: DVec3::X,
        y: DVec3::Z,
        z: -DVec3::Y,
    };
    let e_v = s.add_edge(
        Curve::Circle {
            frame: meridian,
            radius: minor,
        },
        0.0,
        TAU,
        v,
        v,
    );
    // Äußerer Parallelkreis bei v = 0: Punkt(t) = Torus(u = t, v = 0).
    let e_u = s.add_edge(
        Curve::Circle {
            frame: Frame::WORLD,
            radius: major + minor,
        },
        0.0,
        TAU,
        v,
        v,
    );
    let he = |edge: Id<Edge>, forward: bool| HalfEdge { edge, forward };
    s.add_face(Face {
        surface: Surface::Torus {
            frame: Frame::WORLD,
            major,
            minor,
        },
        same_sense: true,
        outer: Loop {
            half_edges: vec![he(e_u, true), he(e_v, true), he(e_u, false), he(e_v, false)],
        },
        inner: vec![],
        patch: Some(UvRect {
            u0: 0.0,
            u1: TAU,
            v0: 0.0,
            v1: TAU,
        }),
        tag: None,
    });
    s.seal();
    if let Err(e) = validate(&s) {
        panic!("torus solid is invalid: {e:?}");
    }
    s
}
