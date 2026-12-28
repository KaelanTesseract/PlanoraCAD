//! Werkzeugkörper der Drehung wie in Fusion (TP 5b, Spec §4 und §6): Profile aus der Skizze oder
//! aus ebenen Körperflächen, Achse aus den Optionen oder der Skizze, Winkel je Seite (Zahl oder
//! „Auf Objekt“). Das Ergebnis sind die Werkzeugkörper als neue Körper (einer je Profil bzw.
//! Gruppe sich berührender Profile); Operation und beteiligte Körper kommen später.

use crate::compute::{BaseRef, checked, input_sketch, resolve_base_frame, selected_profiles};
use crate::error::FeatureError;
use crate::extrude_build::{face_profiles, merge_profile_tools};
use crate::extrude_options::ExtentTarget;
use crate::model::{BodyRef, Document, FeatureId, FeatureKind, ProfileSel};
use crate::pattern::home::Home;
use crate::planes::{AxisRef, PlaneBase, resolve_axis, sketch_turn_normal};
use crate::refs::{resolve_edge, resolve_face};
use crate::revolve_options::{RevolveAxisRef, RevolveDirection, RevolveExtent, RevolveOptions};
use planora_i18n::tr;
use planora_kernel::{
    AnalyticKernel, KernelError, Profile, ProfileLoop, SampledLoop, Solid, Surface, axis_profile,
    revolve_about_line, revolve_offset_axis,
};
use planora_math::{DVec2, DVec3, Frame, TAU, Tolerance};
use planora_sketch::{CurveId, CurveKind, Sketch};

/// Drehsinn eines positiven Winkels gegenüber der Rechtsdrehung um die Achsrichtung (+1: gleich,
/// −1: umgekehrt). Gegen Fusion gemessen (2026-12-16): Profil x 10..20 mm auf XY, Achse +y,
/// +90° ergibt z 0..+20 mm – also gegen die Rechtsdrehung (die bei +y nach −z dreht).
///
/// Zuerst wird die Achsrichtung so gewählt (siehe [`oriented`]), dass ein positiver Winkel das
/// Profil zur Drehnormalen (der Skizzennormalen wie in Fusion, [`turn_normal`]) schwenkt; erst
/// danach gilt dieses Vorzeichen. Volle Drehungen werden nie umorientiert.
pub const ROTATION_SIGN: f64 = -1.0;

/// Winkelspanne (Grad), ab der die Drehung als voll gilt, und kleinste Spanne, die noch ein
/// Körper ist.
const FULL_TURN_DEG: f64 = 360.0;
const SPAN_EPS_DEG: f64 = 1e-9;

/// Eine Richtung gilt als parallel zur Normalen, wenn der Rest nach dem Projizieren so klein ist.
const AXIS_DIR_EPS: f64 = 1e-6;

/// Bereich der Drehung: voll oder von `lo` bis `hi` (Grad, `lo < hi`, Rechtsdrehung um die
/// Achsrichtung positiv).
enum Span {
    Full,
    Part { lo: f64, hi: f64 },
}

/// Prüft die Zahlen der Optionen (vor jeder Rechnung): Winkel müssen endlich sein.
pub(crate) fn check_options(o: &RevolveOptions) -> Result<(), FeatureError> {
    let bad = |a: f64| !a.is_finite();
    let side1 = o.extent == RevolveExtent::Angle && bad(o.angle);
    let side2 = o
        .side2()
        .is_some_and(|s| s.extent == RevolveExtent::Angle && bad(s.angle));
    if side1 || side2 {
        return Err(FeatureError::InvalidInput(tr!("revolve-angle-invalid")));
    }
    Ok(())
}

fn feature_name(doc: &Document, id: FeatureId) -> String {
    doc.feature(id).map_or_else(String::new, |f| f.name.clone())
}

fn kernel_err(e: impl std::fmt::Display) -> FeatureError {
    FeatureError::Kernel(e.to_string())
}

fn invalid(key: String) -> FeatureError {
    FeatureError::InvalidInput(key)
}

/// Die Drehachse einer Skizzenlinie in Koordinaten der Skizze.
fn sketch_axis(sk: &Sketch, curve: CurveId) -> Result<(DVec2, DVec2), FeatureError> {
    let not_line = || invalid(tr!("sketch-err-axis-line"));
    let Some(CurveKind::Line { a, b }) = sk.curve(curve).map(|c| c.kind.clone()) else {
        return Err(not_line());
    };
    let at = |p| sk.point_xy(p).map_err(|_| not_line());
    Ok((at(a)?, at(b)?))
}

/// Die Drehachse der Optionen als Punkt und Richtung im Raum.
fn option_axis(
    doc: &Document,
    id: FeatureId,
    axis: &RevolveAxisRef,
    solids: &[&Solid],
) -> Result<(DVec3, DVec3), FeatureError> {
    let tol = &doc.kernel.tolerance;
    let lost = || invalid(tr!("revolve-axis-lost", name = feature_name(doc, id)));
    match axis {
        RevolveAxisRef::Axis(a) => {
            // Eine Skizzenlinie der Länge 0 meldet wie die Linie der Skizze selbst der Kernel.
            if let AxisRef::SketchLine { sketch, curve } = a
                && let Some(sk) = doc.sketch_of(*sketch)
                && let Some(CurveKind::Line { a, b }) = sk.curve(*curve).map(|c| c.kind.clone())
                && let (Ok(pa), Ok(pb)) = (sk.point_xyz(a), sk.point_xyz(b))
                && pa.distance(pb) <= tol.linear
            {
                return Err(kernel_err(planora_kernel::KernelError::RevolveAxisZero));
            }
            let (p, d, _) = resolve_axis(doc, a, solids, tol).map_err(|_| lost())?;
            Ok((p, d))
        }
        RevolveAxisRef::CylinderFace(r) => {
            let found = resolve_face(solids, r, tol).map_err(|_| lost())?;
            match &solids[found.body].faces[found.face].surface {
                Surface::Cylinder { frame, .. } | Surface::EllipticCylinder { frame, .. } => {
                    Ok((frame.origin, frame.z))
                }
                _ => Err(lost()),
            }
        }
    }
}

/// Die Drehachse relativ zur Profilebene: in der Ebene (Koordinaten des Rahmens) oder parallel
/// zu ihr mit Abstand (Punkt und Richtung im Raum).
#[derive(Clone, Copy, Debug)]
enum PlacedAxis {
    InPlane(DVec2, DVec2),
    Offset { point: DVec3, dir: DVec3 },
}

/// Durchstößt die Gerade durch `point` mit der Richtung `dir` (schräg zur Ebene) eines der
/// Profile (Fläche ohne Löcher)?
fn pierces_profile(
    frame: &Frame,
    point: DVec3,
    dir: DVec3,
    profiles: &[Profile],
    tol: &Tolerance,
) -> bool {
    let local = frame.to_local(point);
    let t = -local.z / dir.dot(frame.z);
    let hit = DVec2::new(
        local.x + t * dir.dot(frame.x),
        local.y + t * dir.dot(frame.y),
    );
    let inside = |lp: &ProfileLoop| SampledLoop::new(lp, 64, tol).contains(hit);
    profiles
        .iter()
        .any(|p| inside(&p.outer) && !p.holes.iter().any(inside))
}

/// Die Drehachse zur Profilebene `frame`: aus den Optionen, sonst die Linie der Skizze. Mit
/// Projektionsachse wird eine Achse außerhalb der Ebene in sie projiziert; ohne sie bleibt eine
/// Achse parallel zur Ebene eine Raumachse (Spec §5.2), eine schräge wird abgelehnt.
fn plane_axis(
    doc: &Document,
    id: FeatureId,
    frame: &Frame,
    options: &RevolveOptions,
    sketch: Option<(&Sketch, CurveId)>,
    profiles: &[Profile],
    solids: &[&Solid],
) -> Result<PlacedAxis, FeatureError> {
    let Some(axis) = &options.axis else {
        return match sketch {
            Some((sk, curve)) => sketch_axis(sk, curve).map(|(a, b)| PlacedAxis::InPlane(a, b)),
            None => Err(invalid(tr!("revolve-axis-missing"))),
        };
    };
    let (point, dir) = option_axis(doc, id, axis, solids)?;
    let dir = dir.normalize_or_zero();
    let local = frame.to_local(point);
    let tol = &doc.kernel.tolerance;
    if options.project_axis {
        let flat = DVec2::new(dir.dot(frame.x), dir.dot(frame.y));
        if flat.length() < AXIS_DIR_EPS {
            return Err(invalid(tr!("revolve-axis-along-normal")));
        }
        let pa = DVec2::new(local.x, local.y);
        return Ok(PlacedAxis::InPlane(pa, pa + flat.normalize()));
    }
    if dir.dot(frame.z).abs() > AXIS_DIR_EPS {
        // Schräg zur Ebene: Trifft die Achse das Profil, gilt dieselbe Meldung wie beim Kreuzen
        // der Achse; sonst gibt es keine Raumachse, um die der Kernel dreht.
        return Err(if pierces_profile(frame, point, dir, profiles, tol) {
            kernel_err(KernelError::RevolveBothSides)
        } else {
            invalid(tr!("revolve-axis-tilted"))
        });
    }
    if local.z.abs() > tol.linear {
        return Ok(PlacedAxis::Offset { point, dir });
    }
    let pa = DVec2::new(local.x, local.y);
    Ok(PlacedAxis::InPlane(
        pa,
        pa + DVec2::new(dir.dot(frame.x), dir.dot(frame.y)),
    ))
}

/// Winkel (Bogenmaß, in Drehrichtung `sigma`, ∈ (0, π) bei einer Ebene, (0, 2π) bei einem Eckpunkt) von der Profilhalbebene bis
/// zum Ziel. `af` ist das Achssystem des Profils (z = Achse, x = Seite des Profils).
#[allow(clippy::too_many_arguments)]
fn target_angle(
    doc: &Document,
    target: &ExtentTarget,
    af: &Frame,
    profile_frame: &Frame,
    solids: &[&Solid],
    sigma: f64,
    home: &Home,
) -> Result<f64, FeatureError> {
    // Für die Kopie einer Anordnung liegt das Ziel am Ort des Originals.
    let back = home.target(target);
    let tol = &doc.kernel.tolerance;
    let axis = af.z;
    match target {
        ExtentTarget::Base(b) => {
            let base = match b {
                PlaneBase::Standard(p) => BaseRef::Standard(*p),
                PlaneBase::Face(r) => BaseRef::Face(r),
                PlaneBase::Plane(id) => BaseRef::Plane(*id),
                PlaneBase::Ucs(id, p) => BaseRef::Ucs(*id, *p),
            };
            let (pf, _) =
                resolve_base_frame(doc, base, solids, || tr!("revolve-target-unsupported"))?;
            let m = back.transform_vector3(pf.z);
            if (af.origin - back.transform_point3(pf.origin)).dot(m).abs() > tol.linear
                || axis.dot(m).abs() > AXIS_DIR_EPS
            {
                return Err(invalid(tr!("revolve-target-not-through-axis")));
            }
            if m.cross(profile_frame.z).length() < AXIS_DIR_EPS {
                return Err(invalid(tr!("revolve-target-in-profile-plane")));
            }
            // Die Zielebene enthält die Achse: Ihre Halbebenen liegen bei ψ und ψ + π.
            let w = axis.cross(m).normalize_or_zero();
            let psi = w.dot(af.y).atan2(w.dot(af.x));
            let alpha = (sigma * psi).rem_euclid(std::f64::consts::PI);
            if alpha < SPAN_EPS_DEG.to_radians() {
                return Err(invalid(tr!("revolve-target-in-profile-plane")));
            }
            Ok(alpha)
        }
        ExtentTarget::Vertex(v) => {
            let found = resolve_edge(solids, &v.edge, tol)?;
            let s = solids[found.body];
            let e = &s.edges[found.edge];
            let p = s.vertices[if v.end { e.end } else { e.start }].point;
            let r = back.transform_point3(p) - af.origin;
            let w = r - axis * r.dot(axis);
            if w.length() <= tol.linear {
                return Err(invalid(tr!("revolve-target-on-axis")));
            }
            let psi = w.dot(af.y).atan2(w.dot(af.x));
            let alpha = (sigma * psi).rem_euclid(TAU);
            if alpha < SPAN_EPS_DEG.to_radians() || alpha > TAU - SPAN_EPS_DEG.to_radians() {
                return Err(invalid(tr!("revolve-angle-zero")));
            }
            Ok(alpha)
        }
    }
}

/// Bereich der Drehung aus den Enden beider Seiten (Grad, Rechtsdrehung positiv).
fn span_of(e1: f64, e2: f64) -> Result<Span, FeatureError> {
    // Gegenläufige Seiten (oder eine Seite): vom kleineren zum größeren Ende über die Profilebene;
    // gleichläufige: nur die Strecke zwischen den Enden (wie bei der Extrusion).
    let (lo, hi) = if e1 * e2 > 0.0 {
        (e1.min(e2), e1.max(e2))
    } else {
        (0.0_f64.min(e1).min(e2), 0.0_f64.max(e1).max(e2))
    };
    let span = hi - lo;
    if span >= FULL_TURN_DEG - SPAN_EPS_DEG {
        Ok(Span::Full)
    } else if span <= SPAN_EPS_DEG {
        Err(invalid(tr!("revolve-angle-zero")))
    } else {
        Ok(Span::Part { lo, hi })
    }
}

/// Der Bereich der Drehung für ein Profil mit dem Achssystem `af` (nur bei „Auf Objekt“
/// gebraucht).
fn angle_span(
    doc: &Document,
    options: &RevolveOptions,
    profile_frame: &Frame,
    af: Option<&Frame>,
    solids: &[&Solid],
    home: &Home,
) -> Result<Span, FeatureError> {
    if options.extent == RevolveExtent::Full {
        return Ok(Span::Full);
    }
    // Ende einer Seite in Grad: `side` +1 für Seite 1, −1 für Seite 2.
    let end = |extent: &RevolveExtent, angle: f64, side: f64| -> Result<f64, FeatureError> {
        let sigma = side * ROTATION_SIGN;
        match extent {
            // Seite 2 kennt nur Winkel und „Auf Objekt“; „Vollständig“ würde still 0° ergeben.
            RevolveExtent::Full => Err(invalid(tr!("revolve-angle-invalid"))),
            RevolveExtent::Angle => {
                if angle.is_finite() {
                    Ok(sigma * angle)
                } else {
                    Err(invalid(tr!("revolve-angle-invalid")))
                }
            }
            RevolveExtent::ToObject(t) => {
                let af = af.expect("axis frame is built for every to-object side");
                let alpha = target_angle(doc, t, af, profile_frame, solids, sigma, home)?;
                Ok(sigma * alpha.to_degrees())
            }
        }
    };
    let (e1, e2) = match &options.direction {
        RevolveDirection::OneSide => (end(&options.extent, options.angle, 1.0)?, 0.0),
        RevolveDirection::Symmetric => {
            if options.extent != RevolveExtent::Angle {
                return Err(invalid(tr!("revolve-symmetric-needs-angle")));
            }
            let a = end(&options.extent, options.angle, 1.0)?.abs();
            (a, -a)
        }
        RevolveDirection::TwoSides(s2) => (
            end(&options.extent, options.angle, 1.0)?,
            end(&s2.extent, s2.angle, -1.0)?,
        ),
    };
    span_of(e1, e2)
}

/// Braucht eine der Seiten das Achssystem des Profils („Auf Objekt“)?
fn needs_axis_frame(o: &RevolveOptions) -> bool {
    matches!(o.extent, RevolveExtent::ToObject(_))
        || o.side2()
            .is_some_and(|s| matches!(s.extent, RevolveExtent::ToObject(_)))
}

/// Profile, ihre Ebene und die Drehachse in dieser Ebene (gemeinsamer Anfang von [`tools`] und
/// [`axis_geometry`]).
#[allow(clippy::too_many_arguments)]
fn profile_and_axis(
    doc: &Document,
    id: FeatureId,
    sketch: FeatureId,
    profiles: &ProfileSel,
    axis: CurveId,
    options: &RevolveOptions,
    visible: &[BodyRef],
    solids: &[&Solid],
) -> Result<(Frame, Vec<Profile>, PlacedAxis, DVec3), FeatureError> {
    let (frame, profiles, sk): (Frame, Vec<Profile>, Option<&Sketch>) = match profiles {
        ProfileSel::Faces(faces) => {
            let (frame, ps) = face_profiles(doc, faces, visible)?;
            (frame, ps, None)
        }
        ProfileSel::Curves(_) => {
            return Err(invalid(tr!("revolve-profile-curves-unsupported")));
        }
        sel => {
            let sk = input_sketch(doc, sketch)?;
            (*sk.frame(), selected_profiles(sk, sel)?, Some(sk))
        }
    };
    let placed = plane_axis(
        doc,
        id,
        &frame,
        options,
        sk.map(|s| (s, axis)),
        &profiles,
        solids,
    )?;
    let normal = turn_normal(
        doc,
        sk.map(|_| sketch),
        &frame,
        solids,
        &doc.kernel.tolerance,
    );
    Ok((frame, profiles, placed, normal))
}

/// Die Drehnormale: Bei einem Profil aus Flächen die Außennormale der Fläche (`frame.z`), bei
/// einer Skizze ±`frame.z` mit dem Vorzeichen der Fusion-Normalen ([`sketch_turn_normal`]); die
/// Rahmen der Ebenen bleiben unverändert (alte Dateien), nur der Drehsinn folgt dieser Normalen.
fn turn_normal(
    doc: &Document,
    sketch: Option<FeatureId>,
    frame: &Frame,
    solids: &[&Solid],
    tol: &Tolerance,
) -> DVec3 {
    sketch.map_or(frame.z, |s| sketch_turn_normal(doc, s, frame, solids, tol))
}

/// Die Achse `(pa, pb)` in der Richtung, in der ein positiver Winkel das Profil zur Drehnormalen
/// `normal` schwenkt (`ROTATION_SIGN · af.y · normal > 0` für das Achssystem `af` des Profils);
/// sonst vertauscht.
fn oriented(
    p: &Profile,
    pa: DVec2,
    pb: DVec2,
    frame: &Frame,
    normal: DVec3,
    tol: f64,
) -> Result<(DVec2, DVec2), FeatureError> {
    let (_, af) = axis_profile(p, pa, pb, frame, tol).map_err(kernel_err)?;
    if ROTATION_SIGN * af.y.dot(normal) < 0.0 {
        Ok((pb, pa))
    } else {
        Ok((pa, pb))
    }
}

/// Lot von der Raumachse (`point`, `dir`) zum ersten Punkt des Profils `p` in der Ebene `frame`.
fn offset_start_radius(point: DVec3, dir: DVec3, p: &Profile, frame: &Frame) -> DVec3 {
    let q = frame.origin + frame.x * p.outer.start.x + frame.y * p.outer.start.y;
    let w = q - point;
    (w - dir * w.dot(dir)).normalize_or_zero()
}

/// Bereich der Drehung für das Profil `p` und die Achse, in der der Winkel dann gilt: Bei einer
/// Teildrehung die zur Drehnormalen orientierte Achse (auch für „Auf Objekt“ und beide Seiten),
/// bei einer vollen Drehung die Achse unverändert. Eine Raumachse neben der Ebene kennt „Auf
/// Objekt“ nicht.
#[allow(clippy::too_many_arguments)]
fn span_and_axis(
    doc: &Document,
    options: &RevolveOptions,
    p: &Profile,
    axis: PlacedAxis,
    frame: &Frame,
    normal: DVec3,
    solids: &[&Solid],
    tol: f64,
    home: &Home,
) -> Result<(Span, PlacedAxis), FeatureError> {
    let (pa, pb) = match axis {
        PlacedAxis::InPlane(pa, pb) => (pa, pb),
        PlacedAxis::Offset { point, dir } => {
            if needs_axis_frame(options) {
                return Err(invalid(tr!("revolve-offset-to-object")));
            }
            let span = angle_span(doc, options, frame, None, solids, home)?;
            if matches!(span, Span::Full) {
                return Ok((span, axis));
            }
            // Die Bewegung des ersten Profilpunkts bei positivem Winkel zeigt zur Drehnormalen.
            let r0 = offset_start_radius(point, dir, p, frame);
            let dir = if ROTATION_SIGN * dir.cross(r0).dot(normal) < 0.0 {
                -dir
            } else {
                dir
            };
            return Ok((span, PlacedAxis::Offset { point, dir }));
        }
    };
    let af_of = |a: DVec2, b: DVec2| -> Result<Option<Frame>, FeatureError> {
        if needs_axis_frame(options) {
            Ok(Some(
                axis_profile(p, a, b, frame, tol).map_err(kernel_err)?.1,
            ))
        } else {
            Ok(None)
        }
    };
    let span = angle_span(doc, options, frame, af_of(pa, pb)?.as_ref(), solids, home)?;
    if matches!(span, Span::Full) {
        return Ok((span, axis));
    }
    let (qa, qb) = oriented(p, pa, pb, frame, normal, tol)?;
    if (qa, qb) == (pa, pb) {
        return Ok((span, axis));
    }
    // Die Enden von „Auf Objekt“ hängen am Achssystem: mit der orientierten Achse neu rechnen.
    match angle_span(doc, options, frame, af_of(qa, qb)?.as_ref(), solids, home)? {
        Span::Full => Ok((Span::Full, axis)),
        part => Ok((part, PlacedAxis::InPlane(qa, qb))),
    }
}

/// Lage der Drehachse für die Winkelgriffe des Fensters.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RevolveAxisGeometry {
    /// Ein Punkt der Achse im Raum.
    pub origin: DVec3,
    /// Einheitsvektor der Achse.
    pub axis_dir: DVec3,
    /// Einheitsvektor senkrecht zur Achse zur Seite des Profils (Winkel 0).
    pub zero_dir: DVec3,
    /// Größter Abstand des Profils von der Achse.
    pub radius: f64,
    /// Normale der Profilebene; bei einer Skizze auf einer Körperfläche und bei Flächenprofilen
    /// zeigt sie aus dem Körper heraus.
    pub profile_normal: DVec3,
}

impl RevolveAxisGeometry {
    /// Richtung, in die sich das Profil am Anfang einer Drehung um den Winkel `angle` (Grad,
    /// Seite 1, mit Vorzeichen) bewegt; Null bei Winkel 0.
    pub fn start_direction(&self, angle: f64) -> DVec3 {
        let sign = if angle == 0.0 { 0.0 } else { angle.signum() };
        self.axis_dir.cross(self.zero_dir) * (ROTATION_SIGN * sign)
    }
}

/// Achse und Profilseite der Drehung `kind` mit denselben Regeln wie [`tools`] (für die Griffe).
pub(crate) fn axis_geometry(
    doc: &Document,
    kernel: &AnalyticKernel,
    id: FeatureId,
    kind: &FeatureKind,
    visible: &[BodyRef],
) -> Result<RevolveAxisGeometry, FeatureError> {
    let FeatureKind::Revolve {
        sketch,
        profiles,
        axis,
        options,
    } = kind
    else {
        return Err(invalid(tr!("feature-kind-fixed")));
    };
    let default = RevolveOptions::default();
    let options = options.as_deref().unwrap_or(&default);
    let solids: Vec<&Solid> = visible.iter().filter_map(|r| doc.body(*r)).collect();
    let (frame, profiles, placed, normal) =
        profile_and_axis(doc, id, *sketch, profiles, *axis, options, visible, &solids)?;
    let tol = kernel.tolerance.linear;
    // Die Griffe folgen der orientierten Achse des ersten Profils (außer bei voller Drehung); ein
    // Fehler der Winkel („Auf Objekt“) lässt die Achse, wie sie ist.
    let placed = match profiles.first() {
        Some(p) => span_and_axis(
            doc,
            options,
            p,
            placed,
            &frame,
            normal,
            &solids,
            tol,
            &Home::default(),
        )
        .map_or(placed, |(_, a)| a),
        None => placed,
    };
    let first = profiles
        .first()
        .ok_or_else(|| invalid(tr!("create-pick-profile")))?;
    match placed {
        PlacedAxis::InPlane(pa, pb) => {
            let mut found: Option<Frame> = None;
            let mut radius = 0.0_f64;
            for p in &profiles {
                let (mapped, af) = axis_profile(p, pa, pb, &frame, tol).map_err(kernel_err)?;
                for lp in std::iter::once(&mapped.outer).chain(mapped.holes.iter()) {
                    for q in lp.sample(64) {
                        radius = radius.max(q.x.abs());
                    }
                }
                found.get_or_insert(af);
            }
            let af = found.ok_or_else(|| invalid(tr!("create-pick-profile")))?;
            Ok(RevolveAxisGeometry {
                origin: af.origin,
                axis_dir: af.z,
                zero_dir: af.x,
                radius,
                profile_normal: frame.z,
            })
        }
        PlacedAxis::Offset { point, dir } => {
            // Größter Abstand eines Profilpunkts von der Raumachse.
            let mut radius = 0.0_f64;
            for p in &profiles {
                for lp in std::iter::once(&p.outer).chain(p.holes.iter()) {
                    for q in lp.sample(64) {
                        let w = frame.origin + frame.x * q.x + frame.y * q.y - point;
                        radius = radius.max((w - dir * w.dot(dir)).length());
                    }
                }
            }
            Ok(RevolveAxisGeometry {
                origin: point,
                axis_dir: dir,
                zero_dir: offset_start_radius(point, dir, first, &frame),
                radius,
                profile_normal: frame.z,
            })
        }
    }
}

/// Die Werkzeugkörper der Drehung `kind` (ein Körper je Profil bzw. je Gruppe sich berührender
/// Profile, Reihenfolge der Auswahl); `visible` sind die Körper vor dem Feature.
pub(crate) fn tools(
    doc: &Document,
    kernel: &AnalyticKernel,
    id: FeatureId,
    kind: &FeatureKind,
    visible: &[BodyRef],
) -> Result<Vec<Solid>, FeatureError> {
    tools_for(doc, kernel, id, kind, visible, &Home::default())
}

/// Wie [`tools`] für die Kopie einer Anordnung (siehe `extrude_build::tools_for`).
pub(crate) fn tools_for(
    doc: &Document,
    kernel: &AnalyticKernel,
    id: FeatureId,
    kind: &FeatureKind,
    visible: &[BodyRef],
    home: &Home,
) -> Result<Vec<Solid>, FeatureError> {
    let FeatureKind::Revolve {
        sketch,
        profiles,
        axis,
        options,
    } = kind
    else {
        // `compute_unchecked` ruft `tools` nur für `FeatureKind::Revolve` auf.
        unreachable!("revolve_build::tools: only for revolutions");
    };
    let default = RevolveOptions::default();
    let options = options.as_deref().unwrap_or(&default);
    check_options(options)?;
    let solids: Vec<&Solid> = visible.iter().filter_map(|r| doc.body(*r)).collect();
    let (frame, profiles, placed, normal) =
        profile_and_axis(doc, id, *sketch, profiles, *axis, options, visible, &solids)?;
    let tol = &kernel.tolerance;
    let mut out = Vec::with_capacity(profiles.len());
    for p in &profiles {
        let (span, axis) = span_and_axis(
            doc, options, p, placed, &frame, normal, &solids, tol.linear, home,
        )?;
        let (start, sweep) = match span {
            // Volle Drehung: genau 2π, damit der alte Weg des Kernels greift (bitgleich).
            Span::Full => (0.0, TAU),
            Span::Part { lo, hi } => (lo.to_radians(), (hi - lo).to_radians()),
        };
        let solid = match axis {
            PlacedAxis::InPlane(pa, pb) => revolve_about_line(p, pa, pb, &frame, start, sweep, tol),
            PlacedAxis::Offset { point, dir } => {
                revolve_offset_axis(p, &frame, point, dir, start, sweep, tol)
            }
        }
        .map_err(kernel_err)?;
        out.push(checked(doc, solid, id.0)?);
    }
    // Sich berührende Profile werden wie bei der Extrusion ein Körper; die Grundrisse taugen
    // hier nicht zur Trennung (die Körper sind gedreht), die Hüllen und die Vereinigung entscheiden.
    Ok(merge_profile_tools(doc, kernel, out, &profiles, false))
}
