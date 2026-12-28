//! Versetzte Trägerflächen und die Fußpunkte eines Punkts auf einer Fläche (Entwurf §5.1, §5.2).

use crate::blend::chain::CHAIN_ANGLE;
use crate::blend::topo::outward_normal;
use crate::boolean::{FaceGeom, Seg};
use crate::geometry::{Curve, Surface, UvRect};
use crate::ids::Id;
use crate::topology::{Edge, Face, FaceTag, Solid, edge_uses};
use planora_math::{DVec3, Frame, PI, TAU, Tolerance};

/// Kleinster Radius, den eine versetzte Fläche haben darf (mm).
const MIN_RADIUS: f64 = 1e-6;

/// Steigung, unter der ein Kegel beim Versetzen wie ein Zylinder behandelt wird (seine Spitze
/// liegt zu weit weg, um ihn an ihr entlang zu schieben).
const FLAT_SLOPE: f64 = 1e-6;

/// Die um `d` nach außen (vom Material weg) versetzte Fläche; `d < 0` geht in das Material.
/// Ebene, Zylinder, Kegel, Kugel und Torus behalten ihre Art. `None`: Der Radius wird null oder
/// schlägt um, oder die Fläche ist elliptisch (ihr Versatz ist keine elliptische Fläche mehr) oder
/// eine Freiformfläche.
pub fn offset_surface(s: &Surface, same_sense: bool, d: f64) -> Option<Surface> {
    // Entlang der natürlichen Normale.
    let d = if same_sense { d } else { -d };
    let shifted = |frame: &Frame, by: f64| Frame {
        origin: frame.origin + frame.z * by,
        ..*frame
    };
    let radius_ok = |r: f64| (r > MIN_RADIUS).then_some(r);
    Some(match s {
        Surface::Plane { frame } => Surface::Plane {
            frame: shifted(frame, d),
        },
        Surface::Cylinder { frame, radius } => Surface::Cylinder {
            frame: *frame,
            radius: radius_ok(radius + d)?,
        },
        Surface::Cone {
            frame,
            radius,
            slope,
        } => {
            let dr = d * (1.0 + slope * slope).sqrt();
            if slope.abs() < FLAT_SLOPE || radius + dr > MIN_RADIUS {
                Surface::Cone {
                    frame: *frame,
                    radius: radius_ok(radius + dr)?,
                    slope: *slope,
                }
            } else {
                // Derselbe Kegel, entlang der Achse geschoben; der Bezugsradius bleibt positiv.
                Surface::Cone {
                    frame: shifted(frame, -dr / slope),
                    radius: *radius,
                    slope: *slope,
                }
            }
        }
        Surface::Sphere { frame, radius } => Surface::Sphere {
            frame: *frame,
            radius: radius_ok(radius + d)?,
        },
        Surface::Torus {
            frame,
            major,
            minor,
        } => Surface::Torus {
            frame: *frame,
            major: *major,
            minor: radius_ok(minor + d)?,
        },
        Surface::EllipticCylinder { .. } | Surface::EllipticCone { .. } | Surface::Nurbs(_) => {
            return None;
        }
    })
}

/// Alle Lotfußpunkte von `p` auf der ganzen Trägerfläche (nicht nur der nächste). Punkte auf
/// einer Achse haben unendlich viele; dann steht einer für alle. Bei Freiformflächen nur der nächste.
pub(crate) fn feet(s: &Surface, p: DVec3) -> Vec<DVec3> {
    let l = s.frame().to_local(p);
    let u = l.y.atan2(l.x);
    let rho = l.x.hypot(l.y);
    // Beide Hälften der Meridianebene: `(Winkel, Achsabstand mit Vorzeichen)`.
    let halves = [(u, rho), (u + PI, -rho)];
    match s {
        Surface::Plane { .. } => vec![s.point(l.x, l.y)],
        Surface::Cylinder { .. } => halves.iter().map(|&(u, _)| s.point(u, l.z)).collect(),
        Surface::Cone { radius, slope, .. } => halves
            .iter()
            .map(|&(u, rho)| (u, (l.z + slope * (rho - radius)) / (1.0 + slope * slope)))
            .filter(|(_, v)| radius + slope * v >= 0.0)
            .map(|(u, v)| s.point(u, v))
            .collect(),
        Surface::Sphere { .. } => {
            let v = l.z.atan2(rho);
            vec![s.point(u, v), s.point(u + PI, -v)]
        }
        Surface::Torus { major, .. } => halves
            .iter()
            .flat_map(|&(u, rho)| {
                let v = l.z.atan2(rho - major);
                [s.point(u, v), s.point(u, v + PI)]
            })
            .collect(),
        // Nur der nächste Punkt; am Rand des Parameterbereichs ist er kein Fußpunkt, und dort zählt
        // die Kante.
        Surface::Nurbs(_) => {
            let (u, v) = s.project(p);
            vec![s.point(u, v)]
        }
        Surface::EllipticCylinder { .. } | Surface::EllipticCone { .. } => s
            .elliptic_stationary_points(p)
            .into_iter()
            .map(|(u, v)| s.point(u, v))
            .collect(),
    }
}

/// Die Fläche `seed` und alle, die über glatte Kanten mit ihr zusammenhängen („Tangentenkette“
/// für Flächen), nach Nummer geordnet. Leer bei unbekannter Fläche.
pub fn tangent_faces(solid: &Solid, seed: Id<Face>, tol: &Tolerance) -> Vec<Id<Face>> {
    if solid.faces.get(seed).is_none() {
        return vec![];
    }
    let uses = edge_uses(solid);
    let mut found = vec![seed];
    let mut next = 0;
    while next < found.len() {
        let f = found[next];
        next += 1;
        for (eid, _) in solid.edges.iter() {
            let u = &uses[eid.index()];
            if !u.iter().any(|&(g, ..)| g == f) {
                continue;
            }
            for &(g, ..) in u {
                if !found.contains(&g) && smooth_between(solid, eid, f, g, tol) {
                    found.push(g);
                }
            }
        }
    }
    found.sort_by_key(|f| f.index());
    found
}

/// Gehen `f` und `g` an der Kante überall glatt ineinander über (gleiche Außennormale)?
pub(crate) fn smooth_between(
    solid: &Solid,
    edge: Id<Edge>,
    f: Id<Face>,
    g: Id<Face>,
    tol: &Tolerance,
) -> bool {
    let e = &solid.edges[edge];
    let limit = CHAIN_ANGLE.max(tol.angular).cos();
    [0.25, 0.5, 0.75].iter().all(|s| {
        let p = e.curve.point(e.t0 + (e.t1 - e.t0) * s);
        outward_normal(&solid.faces[f], p).dot(outward_normal(&solid.faces[g], p)) >= limit
    })
}

/// Kreis der Drehfläche bei `v` mit Radius `r` um die Achse, Höhe `h`; Parameter = `u`.
fn parallel(frame: &Frame, r: f64, h: f64) -> Curve {
    Curve::Circle {
        frame: Frame {
            origin: frame.origin + frame.z * h,
            ..*frame
        },
        radius: r,
    }
}

/// Die Fläche `s`, begrenzt auf den Parameterbereich `r`, mit der natürlichen Normale nach außen.
/// Drehflächen umfassen den ganzen Umlauf (`u0`, `u1` ohne Bedeutung) und haben eine Naht bei
/// `u = 0`; `v` endet spätestens an den Polen.
pub(crate) fn patch_face(s: &Surface, r: UvRect, tag: Option<FaceTag>) -> FaceGeom {
    let line = |a: DVec3, b: DVec3| {
        Seg::new(
            Curve::Line {
                origin: a,
                dir: (b - a).normalize_or_zero(),
            },
            0.0,
            a.distance(b),
        )
    };
    let face = |domain: Option<UvRect>, outer: Vec<Seg>| FaceGeom {
        surface: s.clone(),
        same_sense: true,
        domain,
        loops: vec![outer],
        tag: tag.clone(),
    };
    if let Surface::Plane { .. } = s {
        let c =
            [(r.u0, r.v0), (r.u1, r.v0), (r.u1, r.v1), (r.u0, r.v1)].map(|(u, v)| s.point(u, v));
        return face(None, (0..4).map(|i| line(c[i], c[(i + 1) % 4])).collect());
    }
    let frame = *s.frame();
    let whole_tube = matches!(s, Surface::Torus { major, minor, .. } if major > minor);
    let (mut v0, mut v1) = (r.v0, r.v1);
    let mut poles = (false, false);
    if whole_tube {
        (v0, v1) = (0.0, TAU);
    } else {
        // Der Bereich zwischen den Polen, in dem der Achsabstand positiv ist.
        let mid = match s {
            Surface::Cone { radius, slope, .. } | Surface::EllipticCone { radius, slope, .. }
                if radius + slope * 0.5 * (v0 + v1) <= 0.0 =>
            {
                if *slope > 0.0 {
                    v1
                } else {
                    v0
                }
            }
            Surface::Torus { .. } | Surface::Sphere { .. } => 0.0,
            _ => 0.5 * (v0 + v1),
        };
        for p in s.pole_vs() {
            if p <= mid && v0 <= p {
                (v0, poles.0) = (p, true);
            } else if p >= mid && v1 >= p {
                (v1, poles.1) = (p, true);
            }
        }
    }
    let meridian = match s {
        Surface::Sphere { radius, .. } => Some((frame.origin, *radius)),
        Surface::Torus { major, minor, .. } => Some((frame.origin + frame.x * *major, *minor)),
        _ => None,
    };
    let seam = match meridian {
        Some((origin, radius)) => Seg::new(
            Curve::Circle {
                frame: Frame {
                    origin,
                    x: frame.x,
                    y: frame.z,
                    z: -frame.y,
                },
                radius,
            },
            v0,
            v1,
        ),
        None => line(s.point(0.0, v0), s.point(0.0, v1)),
    };
    let ring = |v: f64| {
        let l = frame.to_local(s.point(0.0, v));
        let curve = match parallel(&frame, l.x, l.z) {
            Curve::Circle { frame, radius } if s.is_elliptic() => Curve::Ellipse {
                frame,
                major: radius,
                minor: radius * s.axis_ratio(),
            },
            round => round,
        };
        Seg::new(curve, 0.0, TAU)
    };
    let mut outer = Vec::new();
    if !poles.0 {
        outer.push(ring(v0));
    }
    outer.push(seam.clone());
    if !poles.1 {
        outer.push(ring(v1).reversed());
    }
    outer.push(seam.reversed());
    face(
        Some(UvRect {
            u0: 0.0,
            u1: TAU,
            v0,
            v1,
        }),
        outer,
    )
}
