//! Querschnitt der Verrundung an einem Kantenpunkt (Spec §3.1, R3, R5): Der Kugelmittelpunkt
//! wird per Newton aus den vorzeichenbehafteten Abständen beider Flächen bestimmt (keine
//! Versatzfläche als Objekt); die Berührpunkte sind die Fußpunkte. Fasen: Punkt im
//! Sehnenabstand auf jeder Fläche oder Abstand und Winkel.

use super::error::BlendError;
use crate::geometry::Surface;
use crate::topology::Face;
use planora_i18n::tr;
use planora_math::DVec3;

/// Höchstzahl Newton-Schritte je Querschnitt (deterministische Arbeitsgrenze).
pub const SECTION_NEWTON_STEPS: usize = 60;
/// Restfehler der Abstandsgleichungen relativ zum Maßstab `1 + |o| + r`, unter dem Newton
/// endet. Weit unter `tol.linear`; analytische Flächen erreichen ihn nach wenigen Schritten.
pub const SECTION_RESIDUAL_REL: f64 = 1e-12;
/// Kleinster Betrag der Jacobi-Determinante; darunter sind die Flächen im Querschnitt parallel.
const MIN_JACOBIAN: f64 = 1e-12;
/// Größter Newton-Schritt in Vielfachen des Maßes (Dämpfung gegen Sprünge auf fremde Lagen).
const MAX_STEP_FACTOR: f64 = 0.5;
/// Untergrenze für `1 + nA · nB` beim Startpunkt; darunter stehen die Normalen fast
/// entgegengesetzt (Schneide), der Start wäre unendlich weit weg.
const MIN_BISECTOR: f64 = 1e-6;
/// Kleinster Betrag von `∇B · Richtung` beim Strahl der Winkelfase; darunter läuft der Strahl
/// fast parallel zur Fläche B.
const MIN_RAY_SLOPE: f64 = 1e-9;
/// Spielraum der Krümmungsprüfung (relativ): Ein Radius gleich dem Krümmungsradius ist schon
/// zu groß (die Kugel fiele zu einem Punkt).
const CURVATURE_MARGIN: f64 = 1e-9;

/// Eine Seite der Kante: Trägerfläche mit Außenrichtung.
#[derive(Clone, Copy, Debug)]
pub struct Side<'a> {
    pub surface: &'a Surface,
    pub same_sense: bool,
    /// Flächen, in die sie an ihren Rändern glatt übergeht (nur für Fasen, siehe [`Beyond`]).
    pub beyond: [Option<Beyond<'a>>; 2],
}

/// Glatte Fortsetzung einer Fläche jenseits einer geraden Grenze. Eine Fase misst ihren Abstand
/// auf der Fläche, die an der Stelle wirklich liegt; steht die Grenze schräg zur Kante, ist das
/// für den Kantenpunkt und den Berührpunkt desselben Querschnitts nicht immer dieselbe.
#[derive(Clone, Copy, Debug)]
pub struct Beyond<'a> {
    pub surface: &'a Surface,
    pub same_sense: bool,
    /// Punkt auf der Grenze.
    pub at: DVec3,
    /// Quer zur Grenze, zur anderen Fläche hin.
    pub toward: DVec3,
}

impl<'a> Beyond<'a> {
    /// Die Fläche `f`, noch ohne Grenze.
    pub fn of(f: &'a Face) -> Beyond<'a> {
        Beyond {
            surface: &f.surface,
            same_sense: f.same_sense,
            at: DVec3::ZERO,
            toward: DVec3::ZERO,
        }
    }
}

impl<'a> Side<'a> {
    pub fn new(surface: &'a Surface, same_sense: bool) -> Side<'a> {
        Side {
            surface,
            same_sense,
            beyond: [None, None],
        }
    }

    /// Die Fläche, die bei `p` liegt, und das Vorzeichen ihrer Außenrichtung.
    fn there(&self, p: DVec3) -> (&'a Surface, f64) {
        let past = |b: &&Beyond| (p - b.at).dot(b.toward) > 0.0;
        let (surface, same) = match self.beyond.iter().flatten().find(past) {
            Some(b) => (b.surface, b.same_sense),
            None => (self.surface, self.same_sense),
        };
        (surface, if same { 1.0 } else { -1.0 })
    }

    /// Vorzeichenbehafteter Abstand, positiv außerhalb des Materials.
    pub fn outside(&self, p: DVec3) -> f64 {
        let (surface, sign) = self.there(p);
        surface.implicit(p) * sign
    }

    /// Außennormale am Fußpunkt von `p` (Gradient von [`Side::outside`]).
    pub fn normal_at(&self, p: DVec3) -> DVec3 {
        let (surface, sign) = self.there(p);
        let (u, v) = surface.project(p);
        surface.normal(u, v) * sign
    }
}

/// Querschnitt: Kugelmittelpunkt (bei Fasen der Kantenpunkt) und Berührpunkte auf A und B.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Section {
    pub center: DVec3,
    pub pa: DVec3,
    pub pb: DVec3,
}

/// Fasenmaße (Bogenmaß beim Winkel).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ChamferSpec {
    /// Sehnenabstand auf Fläche A und auf Fläche B.
    Distances { a: f64, b: f64 },
    /// Sehnenabstand auf Fläche A und Winkel der Fase zu Fläche A.
    DistanceAngle { distance: f64, angle: f64 },
}

impl ChamferSpec {
    /// Größter Abstand von der Kante auf den Flächen (beim Winkel: das eingegebene Maß).
    pub fn size(&self) -> f64 {
        match *self {
            ChamferSpec::Distances { a, b } => a.max(b),
            ChamferSpec::DistanceAngle { distance, .. } => distance,
        }
    }
}

/// Löst das 2×2-System `M · (x, y) = (f, g)`; `None` bei fast singulärer Matrix.
#[allow(clippy::neg_cmp_op_on_partial_ord)]
fn solve2(m: [[f64; 2]; 2], f: f64, g: f64) -> Option<(f64, f64)> {
    let det = m[0][0] * m[1][1] - m[0][1] * m[1][0];
    if !(det.abs() > MIN_JACOBIAN) {
        return None;
    }
    Some((
        (f * m[1][1] - g * m[0][1]) / det,
        (m[0][0] * g - m[1][0] * f) / det,
    ))
}

/// Begrenzt einen Schritt auf `max` (Länge).
fn damp(step: DVec3, max: f64) -> DVec3 {
    let len = step.length();
    if len > max { step * (max / len) } else { step }
}

/// Rundung: Kugelmittelpunkt in der Ebene durch `o` senkrecht zu `tangent` mit Abstand `radius`
/// zu beiden Flächen, im Material bei konvexen und außerhalb bei konkaven Kanten. `start` ist
/// ein Startwert (etwa der Mittelpunkt des vorigen Querschnitts); ohne ihn gilt die
/// Ebenenformel `c = o − s·r·(nA + nB)/(1 + nA·nB)` mit den Normalen an `o`.
#[allow(clippy::neg_cmp_op_on_partial_ord)]
pub fn fillet_section(
    a: Side,
    b: Side,
    o: DVec3,
    tangent: DVec3,
    convex: bool,
    radius: f64,
    start: Option<DVec3>,
) -> Result<Section, BlendError> {
    let t = tangent.normalize_or_zero();
    if t == DVec3::ZERO || !(radius > 0.0) {
        return Err(BlendError::SpineLost);
    }
    let (b1, b2) = t.any_orthonormal_pair();
    let target = if convex { -radius } else { radius };
    let mut c = match start {
        Some(c) => c - t * (c - o).dot(t),
        None => {
            let (na, nb) = (a.normal_at(o), b.normal_at(o));
            let denom = 1.0 + na.dot(nb);
            if !(denom > MIN_BISECTOR) {
                return Err(BlendError::SpineLost);
            }
            o + (na + nb) * (target / denom)
        }
    };
    let eps = SECTION_RESIDUAL_REL * (1.0 + o.abs().max_element() + radius);
    for _ in 0..SECTION_NEWTON_STEPS {
        let (da, db) = (a.outside(c), b.outside(c));
        let (fa, fb) = (da - target, db - target);
        if !(fa.is_finite() && fb.is_finite()) {
            return Err(BlendError::SpineLost);
        }
        let (ga, gb) = (a.normal_at(c), b.normal_at(c));
        if fa.abs() <= eps && fb.abs() <= eps {
            return Ok(Section {
                center: c,
                pa: c - ga * da,
                pb: c - gb * db,
            });
        }
        let m = [[ga.dot(b1), ga.dot(b2)], [gb.dot(b1), gb.dot(b2)]];
        let (x, y) = solve2(m, fa, fb).ok_or(BlendError::SpineLost)?;
        c -= damp(b1 * x + b2 * y, MAX_STEP_FACTOR * radius);
    }
    Err(BlendError::SpineLost)
}

/// Punkt auf Fläche `side` in der Ebene durch `o` senkrecht zu `t` im Sehnenabstand `d` von `o`,
/// Startrichtung `w` (in die Fläche hinein).
fn chord_point(side: Side, o: DVec3, t: DVec3, w: DVec3, d: f64) -> Result<DVec3, BlendError> {
    let (b1, b2) = t.any_orthonormal_pair();
    let eps = SECTION_RESIDUAL_REL * (1.0 + o.abs().max_element() + d);
    let mut p = o + w * d;
    for _ in 0..SECTION_NEWTON_STEPS {
        let rel = p - o;
        let (f, g) = (side.outside(p), rel.length() - d);
        if !(f.is_finite() && g.is_finite()) {
            return Err(BlendError::SpineLost);
        }
        if f.abs() <= eps && g.abs() <= eps {
            return Ok(p);
        }
        let n = side.normal_at(p);
        let dir = rel.normalize_or_zero();
        let m = [[n.dot(b1), n.dot(b2)], [dir.dot(b1), dir.dot(b2)]];
        let (x, y) = solve2(m, f, g).ok_or(BlendError::SpineLost)?;
        p -= damp(b1 * x + b2 * y, MAX_STEP_FACTOR * d);
    }
    Err(BlendError::SpineLost)
}

/// Fase: Berührpunkte im Sehnenabstand (Fläche A, Fläche B) oder Punkt auf A im Abstand und
/// Schnitt des Strahls unter dem Winkel zu A mit B. `wa`, `wb` zeigen von der Kante in die
/// Flächen hinein (siehe `topo::inward_directions`).
///
/// Winkel (P4): gemessen im Querschnitt (Ebene senkrecht zur Kante durch den Kantenpunkt)
/// zwischen der Fasenlinie und der Tangente von Fläche A im Berührpunkt `pa`, die zur Kante hin
/// zeigt; die Fase läuft von dort ins Material. Bei ebener Fläche A (und bei Flächen, die im
/// Querschnitt gerade sind, etwa ein Zylinder längs seiner Achse) ist das der Winkel zur Sehne.
#[allow(clippy::too_many_arguments, clippy::neg_cmp_op_on_partial_ord)]
pub fn chamfer_section(
    a: Side,
    b: Side,
    o: DVec3,
    tangent: DVec3,
    convex: bool,
    wa: DVec3,
    wb: DVec3,
    spec: ChamferSpec,
) -> Result<Section, BlendError> {
    let t = tangent.normalize_or_zero();
    if t == DVec3::ZERO {
        return Err(BlendError::SpineLost);
    }
    match spec {
        ChamferSpec::Distances { a: da, b: db } => Ok(Section {
            center: o,
            pa: chord_point(a, o, t, wa, da)?,
            pb: chord_point(b, o, t, wb, db)?,
        }),
        ChamferSpec::DistanceAngle { distance, angle } => {
            let pa = chord_point(a, o, t, wa, distance)?;
            let back = o - pa;
            let na = a.normal_at(pa);
            // Tangente von Fläche A im Querschnitt bei `pa` (senkrecht zu Kante und Normale),
            // zur Kante hin gerichtet; bei Ebenen gleich der Sehnenrichtung zurück zur Kante.
            let mut u = t.cross(na).normalize_or_zero();
            if u.dot(back) < 0.0 {
                u = -u;
            }
            if u == DVec3::ZERO || !na.is_finite() {
                return Err(BlendError::SpineLost);
            }
            let s = if convex { 1.0 } else { -1.0 };
            // Drehung in der Querschnittsebene: `u` und `na` stehen senkrecht aufeinander, der
            // Winkel zwischen Fase und Tangente von A ist genau `angle` (P4).
            let dir = u * angle.cos() - na * (s * angle.sin());
            let misfit = || BlendError::InvalidParameter(tr!("kernel-blend-chamfer-angle-misfit"));
            let eps = SECTION_RESIDUAL_REL * (1.0 + o.abs().max_element() + distance);
            let mut lam = back.length();
            for _ in 0..SECTION_NEWTON_STEPS {
                let q = pa + dir * lam;
                let f = b.outside(q);
                if !f.is_finite() {
                    return Err(misfit());
                }
                if f.abs() <= eps {
                    return if lam > 0.0 {
                        Ok(Section {
                            center: o,
                            pa,
                            pb: q,
                        })
                    } else {
                        Err(misfit())
                    };
                }
                let slope = b.normal_at(q).dot(dir);
                if !(slope.abs() > MIN_RAY_SLOPE) {
                    return Err(misfit());
                }
                lam -= f / slope;
            }
            Err(misfit())
        }
    }
}

/// Liegt die Kugel auf der gewölbten Innenseite einer gekrümmten Fläche und ist ihr Radius
/// mindestens so groß wie der Krümmungsradius dort, findet sie keine Lage:
/// `CurvatureTooSmall` (Spec §3.4). Ebenen, ovale und Freiformflächen werden hier nicht
/// geprüft (ovale und Freiformflächen: [`check_freeform_curvature`] in der Bahn, Task 15).
pub fn check_curvature(
    side: Side,
    p: DVec3,
    convex: bool,
    radius: f64,
    face: &str,
) -> Result<(), BlendError> {
    // Vorzeichen von `implicit` am Kugelmittelpunkt: < 0 heißt Achsseite (innen gewölbt).
    let ball = if convex { -1.0 } else { 1.0 } * if side.same_sense { 1.0 } else { -1.0 };
    if ball > 0.0 {
        return Ok(());
    }
    let rc = match side.surface {
        Surface::Cylinder { radius, .. } | Surface::Sphere { radius, .. } => Some(*radius),
        Surface::Torus { minor, .. } => Some(*minor),
        Surface::Cone { frame, slope, .. } => {
            let l = frame.to_local(p);
            Some((l.x * l.x + l.y * l.y).sqrt() * (1.0 + slope * slope).sqrt())
        }
        Surface::Plane { .. }
        | Surface::EllipticCylinder { .. }
        | Surface::EllipticCone { .. }
        | Surface::Nurbs(_) => None,
    };
    match rc {
        Some(rc) if radius >= rc * (1.0 - CURVATURE_MARGIN) => {
            Err(BlendError::CurvatureTooSmall { face: face.into() })
        }
        _ => Ok(()),
    }
}

/// Spielraum der Krümmungsprüfung für Freiformflächen (relativ): Der Radius muss unter
/// `(1 − FREEFORM_CURVATURE_MARGIN)` mal dem kleinsten Krümmungsradius zur Kugel hin bleiben.
/// Weiter als bei analytischen Flächen, weil die Krümmung aus zweiten Ableitungen am Fußpunkt der
/// numerischen Projektion stammt und zwischen den Prüfstellen etwas größer sein kann.
pub const FREEFORM_CURVATURE_MARGIN: f64 = 1e-3;
/// Kleinster Wert von `(E·G − F²) / (|S_u|² · |S_v|²)` (Quadrat des Sinus zwischen den
/// Parameterrichtungen); darunter ist die Parametrisierung am Fußpunkt entartet (Pol).
const MIN_PARAM_SIN2: f64 = 1e-12;
/// Meldung, wenn die Krümmung einer Freiformfläche an einem Berührpunkt nicht bestimmbar ist.
pub fn freeform_pole() -> String {
    tr!("kernel-blend-freeform-pole")
}

/// Größte Krümmung einer ovalen Fläche am Punkt `p` zur Seite `toward` hin (positiv: Sie wölbt
/// sich um eine Kugel dort), aus der geschlossenen Formel.
pub fn oval_curvature(side: Side, p: DVec3, toward: DVec3) -> f64 {
    let (u, v) = side.surface.project(p);
    let c = side.surface.curvature(u, v);
    // Bezogen auf die natürliche Normale ist nach außen gewölbt positiv.
    if side.surface.normal(u, v).dot(toward) >= 0.0 {
        -c.k2
    } else {
        c.k1
    }
}

/// Krümmungsprüfung für ovale und Freiformflächen (Spec §3.4): Am Fußpunkt `p` (Punkt auf der Fläche)
/// werden aus erster und zweiter Fundamentalform die Hauptkrümmungen zur Kugel hin (`toward`,
/// Richtung von der Fläche zum Kugelmittelpunkt) bestimmt. Ist die größte positiv (die Fläche
/// wölbt sich um die Kugel) und der Radius nicht deutlich kleiner als ihr Kehrwert, findet die
/// Kugel dort keine Lage: `CurvatureTooSmall`. Andere Flächenarten: keine Prüfung (dafür gibt es
/// [`check_curvature`]).
#[allow(clippy::neg_cmp_op_on_partial_ord)]
pub fn check_freeform_curvature(
    side: Side,
    p: DVec3,
    toward: DVec3,
    radius: f64,
    face: &str,
) -> Result<(), BlendError> {
    if side.surface.is_elliptic() {
        let k_max = oval_curvature(side, p, toward);
        if !k_max.is_finite() {
            return Err(BlendError::Unsupported(freeform_pole()));
        }
        return if k_max > 0.0 && radius * k_max >= 1.0 - FREEFORM_CURVATURE_MARGIN {
            Err(BlendError::CurvatureTooSmall { face: face.into() })
        } else {
            Ok(())
        };
    }
    let Surface::Nurbs(d) = side.surface else {
        return Ok(());
    };
    let (u, v) = d.project(p);
    let (u, v) = d.wrap(u, v);
    let s = d.surface().derivs(u, v, 2);
    let (su, sv, suu, suv, svv) = (s[1][0], s[0][1], s[2][0], s[1][1], s[0][2]);
    let (e, f, g) = (su.dot(su), su.dot(sv), sv.dot(sv));
    let det = e * g - f * f;
    let n = su.cross(sv).normalize_or_zero();
    if !(det > MIN_PARAM_SIN2 * e * g && det.is_finite() && n != DVec3::ZERO) {
        return Err(BlendError::Unsupported(freeform_pole()));
    }
    // Normale zur Kugel hin: positive Krümmung heißt, die Fläche biegt sich zur Kugel.
    let m = if n.dot(toward) >= 0.0 { n } else { -n };
    let (l, mm, nn) = (suu.dot(m), suv.dot(m), svv.dot(m));
    let k_gauss = (l * nn - mm * mm) / det;
    let k_mean = (e * nn - 2.0 * f * mm + g * l) / (2.0 * det);
    let k_max = k_mean + (k_mean * k_mean - k_gauss).max(0.0).sqrt();
    if !k_max.is_finite() {
        return Err(BlendError::Unsupported(freeform_pole()));
    }
    if radius * k_max >= 1.0 - FREEFORM_CURVATURE_MARGIN {
        return Err(BlendError::CurvatureTooSmall { face: face.into() });
    }
    Ok(())
}
