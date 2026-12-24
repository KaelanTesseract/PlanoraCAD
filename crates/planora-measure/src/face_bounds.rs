//! Sichere Hüllquader von Flächen und Kanten: Jeder Punkt der echten Geometrie liegt darin (nicht
//! nur die Abtastpunkte). Grundlage der Suche, die Flächen erst vernetzt, wenn ihr Quader nah genug
//! ist, und Hülle der Flächen ohne garantiertes Netz.

use planora_kernel::{Curve, Edge, Face, Id, Solid, Surface, UvRect};
use planora_math::{DVec3, Frame, TAU};

/// Rundungszuschlag der Quader in Einheiten von `f64::EPSILON · Lage`. Die Suche behandelt
/// Schranken, die sich um weniger als die Zuschläge zweier Quaderpaare unterscheiden, als gleich
/// (`closest::tie_width`): Ein gefundener Abstand schneidet dann alle gleich weiten Flächenpaare
/// ab, auch weit vom Ursprung.
pub(crate) const PAD_ULPS: f64 = 4.0;

/// Achsparalleler Quader, der jeden Punkt der Fläche enthält (bis auf Rundung: Der Zuschlag
/// hängt an den Koordinaten des Quaders, nicht an Zwischengrößen wie einem fernen Flächenursprung;
/// der Rest liegt weit unter der Kerntoleranz).
///
/// - Freiform: Kontrollpunkte (konvexe Hülle bei positiven Gewichten).
/// - Analytische Flächen: Quader aus Patch-Rechteck und Flächenart (Kreisbögen genau, Kugel und
///   Ring ganz), dazu die Kantenquader.
/// - Ebene, elliptischer Zylinder und Kegel: Vereinigung der Kantenquader (die Fläche
///   liegt in der konvexen Hülle ihres Rands).
///
/// Zuschlag für Rundung: [`PAD_ULPS`] Einheiten der letzten Stelle des größten Koordinatenbetrags
/// (mindestens 1). Nicht endliche Eingaben geben den ganzen Raum.
pub(crate) fn face_box(solid: &Solid, face: Id<Face>) -> (DVec3, DVec3) {
    let f = &solid.faces[face];
    let mut b = Bounds::EMPTY;
    let mut seen: Vec<Id<Edge>> = Vec::new();
    for he in std::iter::once(&f.outer)
        .chain(f.inner.iter())
        .flat_map(|l| l.half_edges.iter())
    {
        if !seen.contains(&he.edge) {
            seen.push(he.edge);
            b.join(edge_box(solid, he.edge));
        }
    }
    match &f.surface {
        // Elliptischer Zylinder und Kegel: Jeder Punkt liegt auf einer Mantellinie zwischen zwei
        // Randpunkten, also ebenfalls in der konvexen Hülle des Rands.
        Surface::Plane { .. } | Surface::EllipticCylinder { .. } | Surface::EllipticCone { .. } => {
        }
        Surface::Nurbs(d) => b.join(d.control_bounds()),
        Surface::Cylinder { frame, radius } => {
            let (u, v) = rect(f.patch, &b, frame);
            b.join(cone_box(frame, *radius, 0.0, u, v));
        }
        Surface::Cone {
            frame,
            radius,
            slope,
        } => {
            let (u, v) = rect(f.patch, &b, frame);
            b.join(cone_box(frame, *radius, *slope, u, v));
        }
        Surface::Sphere { frame, radius } => {
            b.join((
                frame.origin - DVec3::splat(radius.abs()),
                frame.origin + DVec3::splat(radius.abs()),
            ));
        }
        Surface::Torus {
            frame,
            major,
            minor,
        } => {
            let (rad, ax) = (major.abs() + minor.abs(), minor.abs());
            let e = DVec3::from_array(
                [0, 1, 2].map(|i| rad * planar_extent(frame, i) + ax * frame.z[i].abs()),
            );
            b.join((frame.origin - e, frame.origin + e));
        }
    }
    b.padded()
}

/// Achsparalleler Quader, der jeden Punkt der Kante auf `[t0, t1]` enthält.
pub(crate) fn edge_box(solid: &Solid, edge: Id<Edge>) -> (DVec3, DVec3) {
    let e = &solid.edges[edge];
    let mut b = Bounds::EMPTY;
    // Eckpunkte (sie können innerhalb der Toleranz neben der Kurve liegen).
    b.add(solid.vertices[e.start].point);
    b.add(solid.vertices[e.end].point);
    b.join(curve_box(&e.curve, e.t0, e.t1));
    b.0
}

/// Achsparalleler Quader eines Kurvenstücks.
pub(crate) fn curve_box(curve: &Curve, t0: f64, t1: f64) -> (DVec3, DVec3) {
    let mut b = Bounds::EMPTY;
    match curve {
        Curve::Line { .. } => {
            b.add(curve.point(t0));
            b.add(curve.point(t1));
        }
        Curve::Circle { frame, radius } => {
            b.join(ellipse_box(frame, *radius, *radius, (t0, t1)));
        }
        Curve::Ellipse {
            frame,
            major,
            minor,
        } => b.join(ellipse_box(frame, *major, *minor, (t0, t1))),
        // Freiform: Kontrollpunkte (das ganze Kurvenstück liegt in ihrer konvexen Hülle).
        Curve::Nurbs(c) => {
            for p in c.control_points() {
                b.add(*p);
            }
        }
    }
    b.0
}

/// Wertebereich von `a cos t + b sin t` für `t` in `[t0, t1]` (genau: Ränder und innere Extrema).
fn trig_range(a: f64, b: f64, (t0, t1): (f64, f64)) -> (f64, f64) {
    let (t0, t1) = if t0 <= t1 { (t0, t1) } else { (t1, t0) };
    let amp = a.hypot(b);
    if t1 - t0 >= TAU || !(t1 - t0).is_finite() {
        return (-amp, amp);
    }
    let f = |t: f64| a * t.cos() + b * t.sin();
    let (mut lo, mut hi) = (f(t0).min(f(t1)), f(t0).max(f(t1)));
    // Maximum bei t = φ + 2kπ, Minimum bei φ + π + 2kπ.
    let phi = b.atan2(a);
    for (base, is_max) in [(phi, true), (phi + std::f64::consts::PI, false)] {
        let k = ((t0 - base) / TAU).ceil();
        let t = base + k * TAU;
        if t <= t1 {
            if is_max {
                hi = hi.max(amp);
            } else {
                lo = lo.min(-amp);
            }
        }
    }
    (lo, hi)
}

/// Quader von `origin + a cos t · x + b sin t · y` auf dem Parameterbereich.
fn ellipse_box(frame: &Frame, a: f64, b: f64, t: (f64, f64)) -> (DVec3, DVec3) {
    let mut lo = frame.origin;
    let mut hi = frame.origin;
    for i in 0..3 {
        let (l, h) = trig_range(a * frame.x[i], b * frame.y[i], t);
        lo[i] += l;
        hi[i] += h;
    }
    (lo, hi)
}

/// Größter Betrag der Achse `i` über alle Richtungen in der xy-Ebene des Rahmens.
fn planar_extent(frame: &Frame, i: usize) -> f64 {
    frame.x[i].hypot(frame.y[i])
}

/// Parameterrechteck einer Zylinder- oder Kegelfläche: das Patch, sonst voller Winkel und die
/// Höhe aus dem Quader der Kanten (die Höhe `v` ist auf der Fläche linear, ihr Extrem liegt also
/// auf dem Rand).
fn rect(patch: Option<UvRect>, edges: &Bounds, frame: &Frame) -> ((f64, f64), (f64, f64)) {
    if let Some(r) = patch {
        return ((r.u0, r.u1), (r.v0.min(r.v1), r.v0.max(r.v1)));
    }
    let (lo, hi) = edges.0;
    let (mut v0, mut v1) = (f64::INFINITY, f64::NEG_INFINITY);
    for k in 0..8 {
        let c = DVec3::new(
            if k & 1 == 0 { lo.x } else { hi.x },
            if k & 2 == 0 { lo.y } else { hi.y },
            if k & 4 == 0 { lo.z } else { hi.z },
        );
        let v = (c - frame.origin).dot(frame.z);
        v0 = v0.min(v);
        v1 = v1.max(v);
    }
    ((0.0, TAU), (v0, v1))
}

/// Quader der Kegelfläche `origin + radial(u) · (r + s v) + z v` (Zylinder: `s = 0`) über dem
/// Rechteck. Bei festem `u` ist der Punkt linear in `v`: Vereinigung der Quader der beiden
/// Randkreisbögen.
fn cone_box(frame: &Frame, r: f64, s: f64, u: (f64, f64), (v0, v1): (f64, f64)) -> (DVec3, DVec3) {
    let mut b = Bounds::EMPTY;
    for v in [v0, v1] {
        let rv = r + s * v;
        let at = Frame {
            origin: frame.origin + frame.z * v,
            ..*frame
        };
        b.join(ellipse_box(&at, rv, rv, u));
    }
    b.0
}

/// Quader im Aufbau (leer = umgekehrt unendlich).
struct Bounds((DVec3, DVec3));

impl Bounds {
    const EMPTY: Bounds = Bounds((DVec3::INFINITY, DVec3::NEG_INFINITY));

    fn add(&mut self, p: DVec3) {
        self.0 = (self.0.0.min(p), self.0.1.max(p));
    }

    fn join(&mut self, (lo, hi): (DVec3, DVec3)) {
        self.0 = (self.0.0.min(lo), self.0.1.max(hi));
    }

    /// Mit Rundungszuschlag; nicht endlich oder leer → der ganze Raum.
    fn padded(&self) -> (DVec3, DVec3) {
        let (lo, hi) = self.0;
        if !(lo.is_finite() && hi.is_finite()) || lo.cmpgt(hi).any() {
            return (DVec3::NEG_INFINITY, DVec3::INFINITY);
        }
        let pad = PAD_ULPS * f64::EPSILON * lo.abs().max(hi.abs()).max_element().max(1.0);
        (lo - DVec3::splat(pad), hi + DVec3::splat(pad))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use planora_kernel::primitives::{make_box, make_cone, make_cylinder, make_sphere};
    use planora_kernel::{
        AnalyticKernel, BlendEdge, BlendKind, BlendRequest, Face, HalfEdge, Kernel, Loop, Profile,
        ProfileLoop, extrude, validate,
    };
    use planora_math::nurbs::NurbsCurve;
    use planora_math::{DMat4, DVec2, Tolerance};
    use planora_mesh::{TessellationOptions, tessellate};

    fn torus(major: f64, minor: f64) -> Solid {
        let mut s = Solid::new();
        let v = s.add_vertex(DVec3::new(major + minor, 0.0, 0.0));
        let meridian = Frame {
            origin: DVec3::new(major, 0.0, 0.0),
            x: DVec3::X,
            y: DVec3::Z,
            z: -DVec3::Y,
        };
        let circle = |frame, radius| Curve::Circle { frame, radius };
        let e_v = s.add_edge(circle(meridian, minor), 0.0, TAU, v, v);
        let e_u = s.add_edge(circle(Frame::WORLD, major + minor), 0.0, TAU, v, v);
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
        validate(&s).unwrap();
        s
    }

    /// Platte mit Freiform-Ellipsenloch: Mantel des Lochs ist eine beschnittene NURBS-Fläche.
    fn plate_with_nurbs_hole() -> Solid {
        let ellipse = NurbsCurve::elliptic_arc(
            DVec3::new(15.0, 15.0, 0.0),
            DVec3::X * 6.0,
            DVec3::Y * 4.0,
            0.0,
            TAU,
        )
        .unwrap();
        let profile = Profile {
            outer: ProfileLoop::rectangle(DVec2::ZERO, DVec2::new(30.0, 30.0)),
            holes: vec![ProfileLoop::nurbs_loop(ellipse).unwrap()],
        };
        extrude(&profile, &Frame::WORLD, 4.0, &Tolerance::default()).unwrap()
    }

    fn filleted_box() -> Solid {
        let k = AnalyticKernel::default();
        let s = make_box(DVec3::splat(10.0), &Tolerance::default()).unwrap();
        let edges: Vec<BlendEdge> = (0..3)
            .map(|i| BlendEdge {
                edge: Id::from_index(i),
                first_face: None,
            })
            .collect();
        k.blend(
            &s,
            &BlendRequest {
                edges,
                kind: BlendKind::Fillet { radius: 2.0 },
                tangent_chain: false,
            },
        )
        .unwrap()
        .solid
    }

    /// Schräg gestellt, damit die Quader nicht achsparallel zur Geometrie liegen.
    fn tilted(s: &Solid) -> Solid {
        let m = DMat4::from_translation(DVec3::new(3.0, -2.0, 1.0))
            * DMat4::from_rotation_x(0.4)
            * DMat4::from_rotation_z(0.7);
        AnalyticKernel::default().transform(s, &m).unwrap()
    }

    #[test]
    fn face_box_contains_the_whole_face() {
        let tol = Tolerance::default();
        let bodies = [
            ("Quader", make_box(DVec3::new(3.0, 4.0, 5.0), &tol).unwrap()),
            ("Zylinder", make_cylinder(3.0, 7.0, &tol).unwrap()),
            ("Kegel", make_cone(3.0, 5.0, &tol).unwrap()),
            ("Kugel", make_sphere(4.0, &tol).unwrap()),
            ("Torus", torus(5.0, 1.5)),
            ("Freiformloch", plate_with_nurbs_hole()),
            ("verrundeter Quader", filleted_box()),
        ];
        let mut kinds = std::collections::HashSet::new();
        for (name, s) in bodies
            .iter()
            .flat_map(|(n, s)| [(*n, s.clone()), (*n, tilted(s))])
        {
            let m = tessellate(
                &s,
                &TessellationOptions {
                    chord_tolerance: 1e-4,
                },
            )
            .unwrap();
            for r in &m.face_ranges {
                kinds.insert(std::mem::discriminant(&s.faces[r.face].surface));
                let (lo, hi) = face_box(&s, r.face);
                assert!(lo.is_finite() && hi.is_finite(), "{name}: finite box");
                let first = r.first_index as usize;
                for &i in &m.indices[first..first + r.index_count as usize] {
                    let p = m.positions[i as usize];
                    assert!(
                        p.cmpge(lo).all() && p.cmple(hi).all(),
                        "{name}: face {} point {p} outside [{lo}, {hi}]",
                        r.face.index()
                    );
                }
                // Nicht beliebig groß: höchstens doppelt so weit wie die Netzpunkte.
                let first_p = m.positions[m.indices[first] as usize];
                let (mlo, mhi) = m.indices[first..first + r.index_count as usize]
                    .iter()
                    .map(|&i| m.positions[i as usize])
                    .fold((first_p, first_p), |(l, h), p| (l.min(p), h.max(p)));
                let size = (mhi - mlo).length();
                assert!(
                    (hi - lo).length() <= 2.0 * size + 1e-6,
                    "{name}: face {} box too large",
                    r.face.index()
                );
            }
        }
        // Ebene, Zylinder, Kegel, Kugel, Ring, Freiform.
        assert_eq!(kinds.len(), 6);
    }

    #[test]
    fn arc_ranges_are_exact() {
        let (lo, hi) = trig_range(1.0, 0.0, (0.0, 0.5 * std::f64::consts::PI));
        assert!((lo - 0.0).abs() < 1e-15 && (hi - 1.0).abs() < 1e-15);
        let (lo, hi) = trig_range(1.0, 0.0, (3.0, 3.5));
        assert_eq!(lo, -1.0);
        assert!(hi < -0.9);
        let (lo, hi) = trig_range(0.0, 2.0, (-10.0, 10.0));
        assert_eq!((lo, hi), (-2.0, 2.0));
    }
}
