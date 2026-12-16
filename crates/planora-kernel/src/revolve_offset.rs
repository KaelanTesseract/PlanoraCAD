//! Drehen eines ebenen Profils um eine Achse, die parallel zur Profilebene liegt, aber nicht in
//! ihr (TP 5c, Task 2). Im Gegensatz zu [`crate::revolve_sweep`] liegt die Achse nicht in der
//! Profilebene, die Drehung läuft also auf einem Kreis um die Achse, dessen Radius sich aus dem
//! Abstand `x` von der Fußlinie (Projektion der Achse in die Ebene) und dem Achsabstand `d`
//! ergibt: `r = √(x² + d²)`.
//!
//! Erlaubt sind nur Linien parallel oder senkrecht zur Achse. Eine Linie parallel zur Achse
//! wird ein Zylinderstück, eine Linie senkrecht zur Achse ein ebenes Stück (zwei Linien, zwei
//! Kreisbögen). Bei voller Drehung wird das Profil in die (r, z)-Halbebene abgebildet; die
//! Linien bleiben Linien und [`revolve_sweep`] baut den Körper.

use crate::error::KernelError;
use crate::geometry::{Curve, Surface, UvRect};
use crate::ids::Id;
use crate::profile::{
    Profile, ProfileLoop, Segment, check_hole_layout, check_loop_input, check_self_intersection,
};
use crate::revolve_sweep::revolve_sweep;
use crate::topology::{Edge, Face, FaceTag, HalfEdge, Loop, Solid, Vertex, connected_shells};
use crate::validate::validate;
use planora_i18n::tr;
use planora_math::{DVec2, DVec3, Frame, TAU, Tolerance};

/// Höchste Abweichung von der Parallelität der Achse zur Profilebene (Betrag des Skalarprodukts
/// aus Achsrichtung und Ebenennormale).
const PARALLEL_LIMIT: f64 = 1e-6;

/// Lage eines Profilpunkts zur Achse: `x` Abstand von der Fußlinie, `t` Lage entlang der Achse.
#[derive(Clone, Copy)]
struct Pos {
    x: f64,
    t: f64,
}

/// Richtung einer Profillinie zur Achse.
#[derive(Clone, Copy, PartialEq)]
enum Dir {
    /// Parallel zur Achse: Zylinderstück.
    Parallel,
    /// Senkrecht zur Achse: ebenes Stück.
    Perpendicular,
}

/// Achssystem der Drehung: `ex` zeigt von der Fußlinie zum Profil, `u1 = a × ex`, `a` ist die
/// Achsrichtung. `h` ist der feste Abstand des Profils von der Achse senkrecht zur Fußlinie.
struct AxisSystem {
    p: DVec3,
    a: DVec3,
    ex: DVec3,
    u1: DVec3,
    h: f64,
    /// Vorzeichen von `frame.z · u1`: +1, wenn die Drehung das Profil entlang `frame.z` bewegt.
    s: f64,
}

impl AxisSystem {
    fn radius(&self, q: Pos) -> f64 {
        q.x.hypot(self.h)
    }

    /// Polarwinkel eines Punkts um die Achse bei Drehung 0, gemessen von `ex` zu `u1`.
    fn phi0(&self, q: Pos) -> f64 {
        self.h.atan2(q.x)
    }

    /// Punkt `q` nach der Drehung um `angle`.
    fn point(&self, q: Pos, angle: f64) -> DVec3 {
        let (sin, cos) = (self.phi0(q) + angle).sin_cos();
        self.p + self.a * q.t + (self.ex * cos + self.u1 * sin) * self.radius(q)
    }

    /// Vektor `v` um die Achse um `angle` gedreht (Rechtsdrehung um `a`).
    fn rotate_dir(&self, v: DVec3, angle: f64) -> DVec3 {
        let (sin, cos) = angle.sin_cos();
        v * cos + self.a.cross(v) * sin + self.a * (self.a.dot(v) * (1.0 - cos))
    }

    /// Rahmen `f` um die Achse um `angle` gedreht.
    fn rotate_frame(&self, f: &Frame, angle: f64) -> Frame {
        Frame {
            origin: self.p + self.rotate_dir(f.origin - self.p, angle),
            x: self.rotate_dir(f.x, angle),
            y: self.rotate_dir(f.y, angle),
            z: self.rotate_dir(f.z, angle),
        }
    }

    /// Kreisrahmen (z = Achse) auf Höhe `t`, dessen x-Achse zum Punkt `q` bei Drehung `angle`
    /// zeigt.
    fn circle_frame(&self, q: Pos, angle: f64) -> Frame {
        let (sin, cos) = (self.phi0(q) + angle).sin_cos();
        let x = self.ex * cos + self.u1 * sin;
        Frame {
            origin: self.p + self.a * q.t,
            x,
            y: self.a.cross(x),
            z: self.a,
        }
    }
}

/// Dreht das ebene Profil `profile` (in `frame`) um die Raumachse durch `axis_point` mit der
/// Richtung `axis_dir`: von `start` um `sweep` (Bogenmaß, Rechtsdrehung um `axis_dir`, 0 = Lage
/// des Profils). `sweep ≥ 2π − tol.angular` gilt als volle Drehung.
///
/// Seitenflächen heißen „Fläche n“ in Eingabereihenfolge der Segmente (erst die Außenschleife,
/// dann die Löcher), die Stirnflächen „Anfang“ (das Profil bei `start`) und „Ende“.
///
/// Fehler: `RevolveAngle` (Winkel nicht endlich oder `sweep` außerhalb von (0, 2π]),
/// `RevolveOffsetPlacement` (Achse nicht parallel zur Ebene oder in der Ebene),
/// `RevolveOffsetShape` (Bogen, Freiformkurve oder Linie, die weder parallel noch senkrecht zur
/// Achse liegt), `RevolveOffsetSide` (Profil berührt oder kreuzt die Fußlinie),
/// `RevolveOffsetOverlap` (der Teilwinkel überdeckt das Profil mit sich selbst), dazu die
/// Fehler der Profilprüfung wie beim Extrudieren.
// Die negierten Vergleiche lehnen absichtlich auch NaN ab.
#[allow(clippy::neg_cmp_op_on_partial_ord)]
pub fn revolve_offset_axis(
    profile: &Profile,
    frame: &Frame,
    axis_point: DVec3,
    axis_dir: DVec3,
    start: f64,
    sweep: f64,
    tol: &Tolerance,
) -> Result<Solid, KernelError> {
    if !(start.is_finite() && sweep.is_finite() && sweep > tol.angular && sweep <= TAU) {
        return Err(KernelError::RevolveAngle);
    }
    if !frame.is_orthonormal(tol.linear) {
        return Err(KernelError::InvalidFrame);
    }

    // Lage der Achse: parallel zur Ebene, mit Abstand.
    let len = axis_dir.length();
    if !(axis_point.is_finite() && axis_dir.is_finite() && len > 0.0) {
        return Err(KernelError::RevolveOffsetPlacement);
    }
    let dir = axis_dir / len;
    if !(dir.dot(frame.z).abs() <= PARALLEL_LIMIT) {
        return Err(KernelError::RevolveOffsetPlacement);
    }
    let a = (dir - frame.z * dir.dot(frame.z)).normalize();
    let distance = (axis_point - frame.origin).dot(frame.z);
    if !(distance.abs() > tol.linear) {
        return Err(KernelError::RevolveOffsetPlacement);
    }

    let loops = || std::iter::once(&profile.outer).chain(profile.holes.iter());
    for lp in loops() {
        check_loop_input(lp, tol)?;
        if !lp.is_closed(tol) {
            return Err(KernelError::ProfileNotClosed);
        }
    }

    // Lage jedes Profilpunkts zur Achse (x noch ohne Vorzeichen der Seite).
    let e_in = frame.z.cross(a);
    let raw = |p: DVec2| {
        let w = frame.origin + frame.x * p.x + frame.y * p.y - axis_point;
        (w.dot(e_in), w.dot(a))
    };

    // Form: nur Linien, parallel oder senkrecht zur Achse.
    let mut all_xs = Vec::new();
    for lp in loops() {
        let pts = lp.chain_points();
        for (seg, w) in lp.segments.iter().zip(pts.windows(2)) {
            if !matches!(seg, Segment::Line { .. }) {
                return Err(KernelError::RevolveOffsetShape);
            }
            let ((x0, t0), (x1, t1)) = (raw(w[0]), raw(w[1]));
            let (dx, dt) = ((x1 - x0).abs(), (t1 - t0).abs());
            let parallel = dx <= tol.linear && dt > tol.linear;
            let perpendicular = dt <= tol.linear && dx > tol.linear;
            if !(parallel || perpendicular) {
                return Err(KernelError::RevolveOffsetShape);
            }
        }
        all_xs.extend(pts[..lp.segments.len()].iter().map(|&p| raw(p).0));
    }
    // Seite: alle Punkte klar auf derselben Seite der Fußlinie.
    let side = if all_xs.iter().all(|&x| x > tol.linear) {
        1.0
    } else if all_xs.iter().all(|&x| x < -tol.linear) {
        -1.0
    } else {
        return Err(KernelError::RevolveOffsetSide);
    };

    let ex = e_in * side;
    let u1 = a.cross(ex);
    let sys = AxisSystem {
        p: axis_point,
        a,
        ex,
        u1,
        h: (frame.origin - axis_point).dot(u1),
        s: if frame.z.dot(u1) >= 0.0 { 1.0 } else { -1.0 },
    };
    let pos = |p: DVec2| {
        let (x, t) = raw(p);
        Pos { x: x * side, t }
    };

    check_self_intersection(profile, tol)?;
    check_hole_layout(profile, tol)?;

    let full = sweep >= TAU - tol.angular;
    if full {
        return revolve_full(profile, &sys, &pos, tol);
    }

    // Teilwinkel: das Profil darf sich im Polarwinkel nicht selbst überdecken.
    let phis: Vec<f64> = loops()
        .flat_map(|lp| {
            lp.chain_points()[..lp.segments.len()]
                .iter()
                .map(|&p| sys.phi0(pos(p)))
                .collect::<Vec<_>>()
        })
        .collect();
    let spread = phis.iter().copied().fold(f64::NEG_INFINITY, f64::max)
        - phis.iter().copied().fold(f64::INFINITY, f64::min);
    if !(sweep + spread < TAU - tol.angular) {
        return Err(KernelError::RevolveOffsetOverlap);
    }

    // Erst prüfen, dann orientieren (wie `revolve_sweep`).
    let reversed: Vec<bool> = std::iter::once(profile.outer.signed_area() < 0.0)
        .chain(profile.holes.iter().map(|h| h.signed_area() > 0.0))
        .collect();
    let oriented = profile.try_oriented()?;
    let oriented_loops: Vec<&ProfileLoop> = std::iter::once(&oriented.outer)
        .chain(oriented.holes.iter())
        .collect();
    for lp in &oriented_loops {
        let area = lp.signed_area();
        if !(area.is_finite() && area.abs() > 1e-12) {
            return Err(KernelError::ZeroAreaProfile);
        }
    }

    let mut solid = Solid::new();
    let mut caps = Vec::with_capacity(oriented_loops.len());
    let mut first_number = 0;
    for (lp, &rev) in oriented_loops.iter().zip(&reversed) {
        let pts: Vec<Pos> = lp.chain_points()[..lp.segments.len()]
            .iter()
            .map(|&p| pos(p))
            .collect();
        caps.push(add_loop(
            &mut solid,
            &sys,
            &pts,
            start,
            sweep,
            rev,
            first_number,
            tol,
        ));
        first_number += lp.segments.len();
    }

    // Stirnflächen: Die Drehung bewegt das Profil entlang `s · frame.z`; die Außennormale des
    // Anfangs ist dagegen, die des Endes dazu. Gespeichert wird die Schleife immer gegen den
    // Uhrzeigersinn um die Außennormale.
    let as_loop = |edges: &[HalfEdge]| Loop {
        half_edges: edges.to_vec(),
    };
    let cap =
        |angle: f64, outward_is_z: bool, which: fn(&CapEdges) -> &Vec<HalfEdge>, role: &str| {
            let plane = sys.rotate_frame(frame, angle);
            let orient = |l: Loop| if outward_is_z { l } else { l.reversed() };
            Face {
                surface: Surface::Plane { frame: plane },
                same_sense: outward_is_z,
                outer: orient(as_loop(which(&caps[0]))),
                inner: caps[1..]
                    .iter()
                    .map(|c| orient(as_loop(which(c))))
                    .collect(),
                patch: None,
                tag: Some(FaceTag {
                    origin: 0,
                    role: role.into(),
                }),
            }
        };
    let start_face = cap(start, sys.s < 0.0, |c| &c.start, "Anfang");
    let end_face = cap(start + sweep, sys.s > 0.0, |c| &c.end, "Ende");
    solid.add_face(start_face);
    solid.add_face(end_face);

    solid.shells = connected_shells(&solid);
    if validate(&solid).is_err() {
        return Err(KernelError::UnsupportedSegment(tr!(
            "kernel-revolve-sweep-invalid"
        )));
    }
    Ok(solid)
}

/// Volle Drehung: das Profil in die (r, z)-Halbebene abbilden und [`revolve_sweep`] aufrufen.
fn revolve_full(
    profile: &Profile,
    sys: &AxisSystem,
    pos: &impl Fn(DVec2) -> Pos,
    tol: &Tolerance,
) -> Result<Solid, KernelError> {
    let to_rz = |p: DVec2| {
        let q = pos(p);
        DVec2::new(sys.radius(q), q.t)
    };
    let map_loop = |lp: &ProfileLoop| ProfileLoop {
        start: to_rz(lp.start),
        segments: lp.chain_points()[1..]
            .iter()
            .map(|&p| Segment::Line { to: to_rz(p) })
            .collect(),
    };
    let rz = Profile {
        outer: map_loop(&profile.outer),
        holes: profile.holes.iter().map(map_loop).collect(),
    };
    let axis_frame = Frame {
        origin: sys.p,
        x: sys.ex,
        y: sys.u1,
        z: sys.a,
    };
    revolve_sweep(&rz, &axis_frame, 0.0, TAU, tol)
}

/// Halbkanten einer Schleife in den beiden Stirnflächen, in Laufrichtung der orientierten
/// Schleife.
struct CapEdges {
    start: Vec<HalfEdge>,
    end: Vec<HalfEdge>,
}

fn forward(edge: Id<Edge>) -> HalfEdge {
    HalfEdge {
        edge,
        forward: true,
    }
}

/// Ecken, Kreisbögen und Seitenflächen einer orientierten Schleife (das Material liegt links
/// der Laufrichtung). `pts` sind die Ecken in Laufrichtung, `reversed` und `first_number` wie
/// in `revolve_sweep` für die Flächennummern.
#[allow(clippy::too_many_arguments)]
fn add_loop(
    solid: &mut Solid,
    sys: &AxisSystem,
    pts: &[Pos],
    start: f64,
    sweep: f64,
    reversed: bool,
    first_number: usize,
    tol: &Tolerance,
) -> CapEdges {
    let m = pts.len();
    let end = start + sweep;
    let v0: Vec<Id<Vertex>> = pts
        .iter()
        .map(|&q| solid.add_vertex(sys.point(q, start)))
        .collect();
    let v1: Vec<Id<Vertex>> = pts
        .iter()
        .map(|&q| solid.add_vertex(sys.point(q, end)))
        .collect();
    // Je Ecke ein Kreisbogen um die Achse von `start` bis `start + sweep`.
    let arcs: Vec<Id<Edge>> = (0..m)
        .map(|k| {
            solid.add_edge(
                Curve::Circle {
                    frame: sys.circle_frame(pts[k], start),
                    radius: sys.radius(pts[k]),
                },
                0.0,
                sweep,
                v0[k],
                v1[k],
            )
        })
        .collect();

    let mut cap = CapEdges {
        start: Vec::with_capacity(m),
        end: Vec::with_capacity(m),
    };
    for i in 0..m {
        let j = (i + 1) % m;
        let (p, q) = (pts[i], pts[j]);
        // Das Profil bei `start` bzw. `start + sweep`: Linie von Ecke i nach Ecke j.
        let mut line = |angle: f64, a: Id<Vertex>, b: Id<Vertex>| {
            let (pa, pb) = (sys.point(p, angle), sys.point(q, angle));
            let len = (pb - pa).length();
            solid.add_edge(
                Curve::Line {
                    origin: pa,
                    dir: (pb - pa) / len,
                },
                0.0,
                len,
                a,
                b,
            )
        };
        let start_edge = line(start, v0[i], v0[j]);
        let end_edge = line(end, v1[i], v1[j]);
        cap.start.push(forward(start_edge));
        cap.end.push(forward(end_edge));

        let tag = Some(FaceTag {
            origin: 0,
            role: format!(
                "Fläche {}",
                first_number + if reversed { m - i } else { i + 1 }
            ),
        });
        let kind = if (q.x - p.x).abs() <= tol.linear {
            Dir::Parallel
        } else {
            Dir::Perpendicular
        };
        match kind {
            Dir::Parallel => {
                // Zylinderstück mit Radius r um die Achse; Material links der Laufrichtung.
                let along_v = q.t > p.t;
                let (lo, hi) = if along_v {
                    (arcs[i], arcs[j])
                } else {
                    (arcs[j], arcs[i])
                };
                let mut outer = Loop {
                    half_edges: vec![
                        forward(lo),
                        HalfEdge {
                            edge: end_edge,
                            forward: along_v,
                        },
                        HalfEdge {
                            edge: hi,
                            forward: false,
                        },
                        HalfEdge {
                            edge: start_edge,
                            forward: !along_v,
                        },
                    ],
                };
                // Läuft die Linie entlang +a, liegt das Material bei s = +1 weiter außen.
                let dir_sign = if along_v { 1.0 } else { -1.0 };
                let same_sense = sys.s * dir_sign < 0.0;
                if !same_sense {
                    outer = outer.reversed();
                }
                solid.add_face(Face {
                    surface: Surface::Cylinder {
                        // Ursprung bei t = 0, damit v der absoluten Achslage entspricht.
                        frame: Frame {
                            origin: sys.p,
                            ..sys.circle_frame(p, start)
                        },
                        radius: sys.radius(p),
                    },
                    same_sense,
                    outer,
                    inner: vec![],
                    patch: Some(UvRect {
                        u0: 0.0,
                        u1: sweep,
                        v0: p.t.min(q.t),
                        v1: p.t.max(q.t),
                    }),
                    tag,
                });
            }
            Dir::Perpendicular => {
                // Ebenes Stück senkrecht zur Achse zwischen zwei Kreisbögen.
                let outward = q.x > p.x;
                let (big, small) = if outward {
                    (arcs[j], arcs[i])
                } else {
                    (arcs[i], arcs[j])
                };
                let mut outer = Loop {
                    half_edges: vec![
                        forward(big),
                        HalfEdge {
                            edge: end_edge,
                            forward: !outward,
                        },
                        HalfEdge {
                            edge: small,
                            forward: false,
                        },
                        HalfEdge {
                            edge: start_edge,
                            forward: outward,
                        },
                    ],
                };
                // Natürliche Normale = Achsrichtung. Läuft die Linie nach außen, liegt das
                // Material bei s = +1 auf der −a-Seite, die Außennormale ist +a.
                let same_sense = outward == (sys.s > 0.0);
                if !same_sense {
                    outer = outer.reversed();
                }
                solid.add_face(Face {
                    surface: Surface::Plane {
                        frame: Frame {
                            origin: sys.p + sys.a * p.t,
                            x: sys.ex,
                            y: sys.u1,
                            z: sys.a,
                        },
                    },
                    same_sense,
                    outer,
                    inner: vec![],
                    patch: None,
                    tag,
                });
            }
        }
    }
    cap
}
