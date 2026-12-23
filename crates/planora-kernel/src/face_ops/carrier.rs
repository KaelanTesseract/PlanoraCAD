//! Versetzte Trägerflächen und die Fußpunkte eines Punkts auf einer Fläche (Entwurf §5.1, §5.2).

use crate::blend::chain::CHAIN_ANGLE;
use crate::blend::topo::outward_normal;
use crate::geometry::Surface;
use crate::ids::Id;
use crate::topology::{Face, Solid, edge_uses};
use planora_math::{DVec3, Frame, PI, Tolerance};

/// Kleinster Radius, den eine versetzte Fläche haben darf (mm).
const MIN_RADIUS: f64 = 1e-6;

/// Steigung, unter der ein Kegel beim Versetzen wie ein Zylinder behandelt wird (seine Spitze
/// liegt zu weit weg, um ihn an ihr entlang zu schieben).
const FLAT_SLOPE: f64 = 1e-6;

/// Die um `d` nach außen (vom Material weg) versetzte Fläche; `d < 0` geht in das Material.
/// Ebene, Zylinder, Kegel, Kugel und Torus behalten ihre Art. `None`: Der Radius wird null oder
/// schlägt um, oder die Fläche ist eine Freiformfläche.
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
        Surface::Nurbs(_) => return None,
    })
}

/// Alle Lotfußpunkte von `p` auf der ganzen Trägerfläche (nicht nur der nächste). Punkte auf
/// einer Achse haben unendlich viele; dann steht einer für alle. Leer bei Freiformflächen.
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
        Surface::Nurbs(_) => vec![],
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
    edge: Id<crate::topology::Edge>,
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
