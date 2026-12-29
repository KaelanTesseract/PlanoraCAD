//! Einordnen von Punkten und Flächenstücken relativ zu einem Körper (innen, außen, bündig).
//!
//! Punkte werden mit dem Strahlverfahren eingeordnet: Ein Strahl in einer festen, „unrunden“
//! Richtung zählt die Durchstoßpunkte durch die Flächen des Körpers (ungerade = innen). Trifft
//! der Strahl eine Kante, eine Naht oder berührt er eine Fläche nur, ist das Ergebnis mehrdeutig
//! und es wird die nächste Richtung versucht.

use super::compare::shortcuts;
use super::error::BooleanError;
use super::index::BoxIndex;
use super::roots::{CurveSurface, curve_surface_roots};
use super::seg::{SOUND_BOX_SLACK, Seg, box_distance, union_box};
use super::split::Region;
use super::uv::{
    Containment, FaceAccel, FaceGeom, MAX_ARC_REFINE, arc_band, face_geom, face_polys, loop_points,
    loop_points_refined, point_in_face, point_in_face_at, point_in_face_at_with,
    point_in_face_with, points_to_uv, poly_box, rim_size, samples, winding, winding_in_box,
};
use super::{face_is_freeform, seg_is_freeform};
use crate::geometry::{Curve, Surface};
use crate::ids::Id;
use crate::nurbs_surface::{NurbsSurfaceData, RAY_GRAZING_COS};
use crate::topology::{Edge, Face, Solid};
use crate::validate::point_surface_tol;
use planora_i18n::tr;
use planora_math::{DVec2, DVec3, Tolerance};
use std::cell::OnceCell;

/// Lage eines Flächenstücks relativ zum anderen Körper.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Class {
    Inside,
    Outside,
    /// Auf einer Fläche des anderen Körpers, gleiche Außenrichtung.
    OnSame,
    /// Auf einer Fläche des anderen Körpers, entgegengesetzte Außenrichtung.
    OnOpposite,
}

/// Lage eines Punkts relativ zu einem Körper.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Location {
    Inside,
    Outside,
    OnBoundary,
}

/// Geometrie aller Flächen eines Körpers.
pub fn solid_faces(s: &Solid) -> Vec<FaceGeom> {
    s.faces.iter().map(|(id, _)| face_geom(s, id)).collect()
}

/// Weitere feste Richtungen, die gegen Körper mit Freiformfläche nach den sechs gewöhnlichen
/// versucht werden (dort sind wegen Randband, Polen und Streifschüssen mehr Strahlen mehrdeutig;
/// rein analytische Körper nutzen nur die sechs, unverändert).
fn more_directions() -> [DVec3; 6] {
    [
        DVec3::new(0.3187, 0.8714, -0.3729),
        DVec3::new(-0.8236, -0.4417, -0.3555),
        DVec3::new(0.5521, -0.6639, 0.5043),
        DVec3::new(-0.2771, -0.1913, -0.9416),
        DVec3::new(0.6894, 0.6181, 0.3778),
        DVec3::new(-0.7149, 0.5338, -0.4517),
    ]
    .map(|d| d.normalize())
}

/// Feste, „unrunde“ Strahlrichtungen für das Strahlverfahren.
fn directions() -> [DVec3; 6] {
    [
        DVec3::new(0.7321, 0.4123, 0.5471),
        DVec3::new(-0.3911, 0.8312, 0.3977),
        DVec3::new(0.2214, -0.5731, 0.7893),
        DVec3::new(-0.6123, -0.2987, 0.7311),
        DVec3::new(0.9120, -0.2210, -0.3412),
        DVec3::new(-0.1731, 0.3490, -0.9205),
    ]
    .map(|d| d.normalize())
}

fn outward_normal(g: &FaceGeom, p: DVec3) -> DVec3 {
    let (u, v) = g.surface.project(p);
    g.surface.normal(u, v) * if g.same_sense { 1.0 } else { -1.0 }
}

/// Sicherer Quader einer Ebene oder eines Zylinders mit Freiformkanten aus den Kontrollpunkten der
/// Kanten (mit der weiten Toleranz als Zuschlag); sonst `None`. Durch jeden Punkt dieser Flächen
/// läuft eine Gerade der Trägerfläche, die nach beiden Seiten am Rand endet: Der Punkt liegt
/// zwischen zwei Randpunkten, also im Quader des Rands.
pub(super) fn rim_box(g: &FaceGeom) -> Option<(DVec3, DVec3)> {
    if !matches!(g.surface, Surface::Plane { .. } | Surface::Cylinder { .. }) {
        return None;
    }
    let edges: Vec<_> = g.loops.iter().flatten().map(Seg::sound_box).collect();
    let (lo, hi) = union_box(&edges)?;
    let margin = DVec3::splat(super::NURBS_NODE_TOL);
    (lo.is_finite() && hi.is_finite()).then_some((lo - margin, hi + margin))
}

/// Einmal je Boolescher Operation berechnete Hilfen zum anderen Körper: die Hüllquader seiner
/// Flächen (gleiche Reihenfolge wie die Flächen), ob sie sicher sind, und die Randpunkte für
/// [`reach`].
pub(crate) struct Prefilter {
    boxes: Vec<(DVec3, DVec3)>,
    /// Ist der Quader der Fläche sicher? Nur bei analytischen Flächen mit analytischen Rändern:
    /// Er kommt aus Abtastpunkten des Randes (`breaks::bbox`), und nur deren Sehnenabweichung
    /// deckt der Zuschlag. Eine Freiformkante (etwa die Schnittkurve zweier Zylinder) kann sich
    /// zwischen zwei Abtastpunkten weiter hinauswölben (Gesamtreview I2). Für Ebenen und Zylinder
    /// mit solchen Kanten gilt darum der Quader aus [`rim_box`]; alle anderen Flächen mit
    /// Freiformbeteiligung prüft der Vorfilter nicht, wie [`face_is_freeform`] beim Einprägen.
    safe: Vec<bool>,
    rim: Vec<DVec3>,
    /// Hilfen für Punkt-in-Fläche je Fläche (gleiche Reihenfolge wie die Flächen), erst beim
    /// ersten Gebrauch aufgebaut und nur mit den Abkürzungen benutzt.
    accel: Vec<FaceAccel>,
    /// Index über `boxes`.
    faces: BoxIndex,
    /// Nummern der unsicheren Flächen (`!safe[i]`), aufsteigend: immer Kandidaten.
    unsafe_faces: Vec<usize>,
}

impl Prefilter {
    /// `boxes` gehören in derselben Reihenfolge zu `faces` (mit eigenen, leeren Hilfen).
    #[cfg(test)]
    pub(crate) fn new(faces: &[FaceGeom], boxes: Vec<(DVec3, DVec3)>) -> Self {
        let accel = faces.iter().map(|_| FaceAccel::new()).collect();
        Self::with_accel(faces, boxes, accel)
    }

    /// Wie [`Self::new`], mit schon vorhandenen Hilfen je Fläche (gleiche Reihenfolge, etwa aus
    /// dem Einprägen); sie entstehen erst beim ersten Gebrauch (siehe [`FaceAccel`]).
    pub(crate) fn with_accel(
        faces: &[FaceGeom],
        mut boxes: Vec<(DVec3, DVec3)>,
        accel: Vec<FaceAccel>,
    ) -> Self {
        assert_eq!(faces.len(), boxes.len(), "one box per face");
        assert_eq!(faces.len(), accel.len(), "one accel per face");
        let safe: Vec<bool> = faces
            .iter()
            .zip(&mut boxes)
            .map(|(g, b)| {
                let sound = if face_is_freeform(g) {
                    rim_box(g)
                } else {
                    Some(*b)
                };
                if let Some((lo, hi)) = sound {
                    *b = (b.0.min(lo), b.1.max(hi));
                }
                sound.is_some()
            })
            .collect();
        Prefilter {
            faces: BoxIndex::new(&boxes),
            unsafe_faces: (0..safe.len()).filter(|&i| !safe[i]).collect(),
            boxes,
            safe,
            rim: rim_points(faces).collect(),
            accel,
        }
    }

    /// Hilfen für Punkt-in-Fläche der Fläche `i`.
    pub(crate) fn face_accel(&self, i: usize) -> &FaceAccel {
        &self.accel[i]
    }

    /// Index über die Flächenquader (für die Weitergabe der Lage, [`super::propagate`]).
    pub(super) fn index(&self) -> &BoxIndex {
        &self.faces
    }

    /// Je Fläche: Ist ihr Quader sicher (siehe Feld `safe`)?
    pub(super) fn safe(&self) -> &[bool] {
        &self.safe
    }

    /// Kandidaten aus dem Index (`out`, aufsteigend) samt allen unsicheren Flächen, aufsteigend
    /// und ohne Doppelte. Eine Fläche, die [`Self::excludes_point`] bzw. [`Self::excludes_ray`]
    /// nicht ausschließt, ist immer dabei: Ist sie sicher, trifft ihr Quader die Anfrage, und der
    /// Index liefert eine Obermenge dieser Treffer (gleiche Formeln); sonst ist sie unsicher.
    fn with_unsafe(&self, out: &mut Vec<usize>) {
        if self.unsafe_faces.is_empty() {
            return;
        }
        out.extend_from_slice(&self.unsafe_faces);
        out.sort_unstable();
        out.dedup();
    }

    /// Kandidaten für [`on_surface_face`] bei `p` (siehe [`Self::with_unsafe`]).
    fn faces_at(&self, p: DVec3) -> Vec<usize> {
        let mut out = Vec::new();
        self.faces.near_point(p, 0.0, &mut out);
        self.with_unsafe(&mut out);
        out
    }

    /// Kandidaten für [`cast`] längs des Strahls (siehe [`Self::with_unsafe`]).
    fn faces_along(&self, p: DVec3, dir: DVec3, reach: f64) -> Vec<usize> {
        let mut out = Vec::new();
        self.faces.along_ray(p, dir, reach, &mut out);
        self.with_unsafe(&mut out);
        out
    }

    /// Hilfen zu Fläche `i`, wenn die Abkürzungen gelten (sonst der alte Weg).
    fn accel(&self, i: usize) -> Option<&FaceAccel> {
        shortcuts().then(|| &self.accel[i])
    }

    /// Liegt `p` sicher nicht auf Fläche `i` (sicherer Quader, `p` außerhalb)?
    fn excludes_point(&self, i: usize, p: DVec3) -> bool {
        self.safe[i] && !in_box(&self.boxes[i], p)
    }

    /// Trifft der Strahl Fläche `i` sicher nicht (sicherer Quader, den er verfehlt)?
    fn excludes_ray(&self, i: usize, p: DVec3, dir: DVec3, reach: f64) -> bool {
        self.safe[i] && !ray_meets_box(&self.boxes[i], p, dir, reach)
    }
}

pub(crate) type Pre<'a> = Option<&'a Prefilter>;

/// Liegt `p` im Quader `b`?
pub(super) fn in_box(b: &(DVec3, DVec3), p: DVec3) -> bool {
    p.cmpge(b.0).all() && p.cmple(b.1).all()
}

/// Trifft der Strahl `p + t · dir`, `t ∈ [0, reach]`, den Quader `b` (Brammenverfahren)?
pub(super) fn ray_meets_box(b: &(DVec3, DVec3), p: DVec3, dir: DVec3, reach: f64) -> bool {
    let (mut t0, mut t1) = (0.0_f64, reach);
    for k in 0..3 {
        if dir[k] == 0.0 {
            if p[k] < b.0[k] || p[k] > b.1[k] {
                return false;
            }
            continue;
        }
        let (a, c) = ((b.0[k] - p[k]) / dir[k], (b.1[k] - p[k]) / dir[k]);
        t0 = t0.max(a.min(c));
        t1 = t1.min(a.max(c));
        if t0 > t1 {
            return false;
        }
    }
    true
}

/// Die Fläche von `other`, auf der `p` liegt (siehe [`on_surface`]).
/// Mit `pre` entfallen analytische Flächen mit analytischem Rand, deren Quader `p` nicht enthält
/// (dort liegt `p` sicher nicht; Flächen mit Freiformfläche oder -kante bleiben dabei).
fn on_surface_face<'a>(
    other: &'a [FaceGeom],
    pre: Pre,
    p: DVec3,
    tol: &Tolerance,
) -> Option<&'a FaceGeom> {
    let test = |i: usize| {
        let g = &other[i];
        if pre.is_some_and(|f| f.excludes_point(i, p)) {
            return None;
        }
        let inside = |p| match pre.and_then(|f| f.accel(i)) {
            Some(a) => point_in_face_with(g, a, p, tol),
            None => point_in_face(g, p, tol),
        };
        // Sicher neben allen Flicken einer Freiformfläche: spart die Fußpunktsuche.
        if let Surface::Nurbs(d) = &g.surface
            && shortcuts()
            && !d.may_meet_box((p, p), point_surface_tol(&g.surface, tol) + SOUND_BOX_SLACK)
        {
            return None;
        }
        (g.surface.implicit(p).abs() <= point_surface_tol(&g.surface, tol)
            && inside(p) != Containment::Outside)
            .then_some(g)
    };
    // Mit den Abkürzungen nur die Kandidaten aus dem Index (samt unsicheren Flächen),
    // aufsteigend: Jede Fläche, die der alte Weg prüft, ist dabei, also derselbe erste Treffer.
    match pre.filter(|_| shortcuts()) {
        Some(f) => f.faces_at(p).into_iter().find_map(test),
        None => (0..other.len()).find_map(test),
    }
}

/// Strahllänge, die sicher aus dem Körper hinausreicht (von `p` aus gemessen).
fn reach(rim: impl Iterator<Item = DVec3>, p: DVec3) -> f64 {
    rim.map(|q| q.distance(p)).fold(0.0_f64, f64::max) * 2.0 + 1.0
}

/// Randpunkte aller Flächen (für [`reach`]).
fn rim_points(other: &[FaceGeom]) -> impl Iterator<Item = DVec3> + '_ {
    other
        .iter()
        .flat_map(|g| g.loops.iter().flat_map(|l| loop_points(l)))
}

/// Sicherheitsfaktor auf den Sehnenpfeil: Die Randpolygone entstehen im Parameterraum, dessen
/// Abbildung den Pfeil verzerren kann.
pub(super) const SAG_SAFETY: f64 = 2.0;

/// Größter Abstand zwischen einem Randstück und dem Sehnenpolygon, mit dem `point_in_face` es
/// annähert (Bögen: `r·(1 − cos(Δt/2))` bei der Schrittweite `Δt` der Abtastung, für Ellipsen mit
/// der großen Halbachse als obere Schranke; Geraden: 0; Freiformkurven: gemessen, siehe
/// [`nurbs_chord_sag`]).
pub(super) fn chord_sag(s: &Seg) -> f64 {
    let r = match &s.curve {
        Curve::Line { .. } => return 0.0,
        Curve::Circle { radius, .. } => radius.abs(),
        Curve::Ellipse { major, minor, .. } => major.abs().max(minor.abs()),
        Curve::Nurbs(_) => return nurbs_chord_sag(s),
    };
    let half_step = (s.t1 - s.t0).abs() / samples(s) as f64 / 2.0;
    r * (1.0 - half_step.min(std::f64::consts::PI).cos())
}

/// Probestellen je Sehne bei der Messung des Sehnenpfeils einer Freiformkurve.
const SAG_PROBES_PER_CHORD: usize = 4;

/// Sehnenpfeil einer Freiformkurve: größter Abstand von Kurvenpunkten zwischen den Abtaststellen
/// (je Sehne `SAG_PROBES_PER_CHORD` innere Proben) zur jeweiligen Sehne. Eine Messung, keine
/// strenge Schranke; `SAG_SAFETY` deckt den Rest ab.
fn nurbs_chord_sag(s: &Seg) -> f64 {
    let n = samples(s);
    let mut sag = 0.0_f64;
    for k in 0..n {
        let (f0, f1) = (k as f64 / n as f64, (k + 1) as f64 / n as f64);
        let (a, b) = (s.at(f0), s.at(f1));
        let ab = b - a;
        let len2 = ab.length_squared();
        for j in 1..=SAG_PROBES_PER_CHORD {
            let q = s.at(f0 + (f1 - f0) * j as f64 / (SAG_PROBES_PER_CHORD + 1) as f64);
            let t = if len2 > 0.0 {
                ((q - a).dot(ab) / len2).clamp(0.0, 1.0)
            } else {
                0.0
            };
            sag = sag.max(q.distance(a + ab * t));
        }
    }
    sag
}

/// Liegt `p` so nah am Rand der Fläche, dass das Randpolygon von `point_in_face` hier nicht
/// verlässlich zwischen innen und außen unterscheidet (Toleranz plus Sehnenpfeil)?
fn near_boundary(g: &FaceGeom, p: DVec3, tol: &Tolerance) -> bool {
    g.loops
        .iter()
        .flatten()
        .any(|s| s.closest(p).1 <= tol.linear + SAG_SAFETY * chord_sag(s))
}

/// Breite des Bands um die Randkanten (und Pole) einer Freiformfläche, als Bruchteil der
/// Strahllänge und zugleich der Diagonale der Fläche (das Kleinere zählt): Ein Treffer darin ist
/// unsicher (Randpolygone im Parameterraum, deren Sehnenpfeil bei 5°-Abtastung unter
/// `1e-3 ·` Krümmungsradius bleibt, und die Rückrechnung), es wird die nächste Richtung versucht.
/// Nur auf die Strahllänge bezogen wuchs das Band mit dem ganzen Körper: Bei einer Platte von
/// 1000 mm mit einer Bohrung r = 2 lag jeder Treffer auf der Bohrung im Band.
const FREEFORM_BOUNDARY_BAND: f64 = 0.01;

/// Untergrenze des Bands (mm): die Knotentoleranz der Pipeline mit Freiformbeteiligung.
const FREEFORM_BAND_FLOOR: f64 = super::NURBS_NODE_TOL;

/// Je Freiformfläche des anderen Körpers einmal je Einordnung berechnet: Randpolygone im
/// Parameterraum und die Diagonale des Hüllquaders ihrer Randpunkte.
struct FreeformFace {
    /// Erst bei Bedarf berechnet (mit den Hilfen des Vorfilters entfällt die Rechnung).
    polys: OnceCell<Vec<Vec<DVec2>>>,
    size: f64,
}

impl FreeformFace {
    /// Mit den Hilfen `accel` kommt die Größe von dort (einmal je Operation statt je Einordnung).
    fn new(g: &FaceGeom, accel: Option<&FaceAccel>) -> Self {
        FreeformFace {
            polys: OnceCell::new(),
            size: accel.map_or_else(|| rim_size(g), |a| a.rim_size(g)),
        }
    }

    /// Bandbreite für einen Strahl der Länge `reach`.
    fn band(&self, reach: f64) -> f64 {
        (FREEFORM_BOUNDARY_BAND * reach.min(self.size)).max(FREEFORM_BAND_FLOOR)
    }
}

/// Liegt der Treffer `hit` auf der Freiformfläche `g` im Band `band` um eine Randkante?
fn near_freeform_boundary(g: &FaceGeom, hit: DVec3, band: f64) -> bool {
    g.loops.iter().flatten().any(|s| s.closest(hit).1 <= band)
}

/// Läuft der Strahl `p + t·dir` im Band `band` an einem Pol vorbei, und zwar vorwärts
/// (nächste Annäherung bei `0 < t ≤ reach`)? Ein Treffer am Pol kann der Strahlrechnung entgehen
/// (siehe `ray_hits_checked`); dann soll das Band greifen, auch wenn kein Treffer gefunden wurde.
/// Ein Strahl, der von einem Startpunkt im Band vom Pol weg läuft, zählt nicht (Runde 1 begrenzte
/// `t` auf `[0, reach]`: dann galt von einem Punkt nahe am Pol jede Richtung als ungeeignet).
fn passes_a_pole(d: &NurbsSurfaceData, p: DVec3, dir: DVec3, reach: f64, band: f64) -> bool {
    let u0 = d.surface().domain().0.0;
    d.poles_v().iter().any(|pv| {
        let q = d.point(u0, *pv);
        let t = (q - p).dot(dir);
        t > 0.0 && t <= reach && q.distance(p + dir * t) <= band
    })
}

/// Strahlverfahren: `Some(true)` = innen, `Some(false)` = außen, `None` = mehrdeutig
/// (Treffer auf oder dicht an einem Rand oder einer Naht, Berührung, Strahl liegt in einer Fläche).
///
/// Freiformflächen: Strahlschnitt über [`NurbsSurfaceData::ray_hits_checked`]; unsichere Blätter,
/// Streifschüsse (`|dir · n| <` [`RAY_GRAZING_COS`]), ein Strahl im Band an einem Pol vorbei und
/// Treffer im Randband [`near_freeform_boundary`] machen den Strahl mehrdeutig. `cache` hält je
/// Freiformfläche Randpolygone und Größe (beim ersten Gebrauch berechnet).
fn cast(
    other: &[FaceGeom],
    pre: Pre,
    cache: &[OnceCell<FreeformFace>],
    p: DVec3,
    dir: DVec3,
    reach: f64,
    tol: &Tolerance,
) -> Option<bool> {
    let ray = Curve::Line { origin: p, dir };
    let mut hits = 0;
    // Mit den Abkürzungen nur die Kandidaten aus dem Index (samt unsicheren, also allen
    // Freiformflächen), aufsteigend: Jede Fläche, die der alte Weg nicht über `excludes_ray`
    // überspringt, ist dabei, in derselben Reihenfolge; Treffer und frühes `None` bleiben gleich.
    let faces: Vec<usize> = match pre.filter(|_| shortcuts()) {
        Some(f) => f.faces_along(p, dir, reach),
        None => (0..other.len()).collect(),
    };
    for i in faces {
        let g = &other[i];
        let accel = pre.and_then(|f| f.accel(i));
        if let Surface::Nurbs(d) = &g.surface {
            let info = cache[i].get_or_init(|| FreeformFace::new(g, accel));
            let at = |hit, uv| match accel {
                Some(a) => point_in_face_at_with(g, a, hit, uv, tol),
                None => point_in_face_at(g, info.polys.get_or_init(|| face_polys(g)), hit, uv, tol),
            };
            let band = info.band(reach);
            if passes_a_pole(d, p, dir, reach, band) {
                return None;
            }
            for (t, u, v) in d.ray_hits_checked(p, dir, reach)? {
                let hit = p + dir * t;
                if t <= tol.linear {
                    // Der Startpunkt liegt auf der Fläche, ohne dass `on_surface` ihn erkannt
                    // hat (etwa dicht an einem Pol, wo die Rückrechnung von `u` unsicher ist):
                    // Liegt der Treffer in der Fläche, ist die Zählung unsicher; außerhalb der
                    // beschnittenen Fläche zählt er wie bisher nicht.
                    if at(hit, (u, v)) != Containment::Outside {
                        return None;
                    }
                    continue;
                }
                let n = d.normal(u, v);
                if n == DVec3::ZERO || (dir.dot(n) / n.length()).abs() < RAY_GRAZING_COS {
                    return None;
                }
                if near_freeform_boundary(g, hit, band) {
                    return None;
                }
                match at(hit, (u, v)) {
                    Containment::Boundary => return None,
                    Containment::Inside => hits += 1,
                    Containment::Outside => {}
                }
            }
            continue;
        }
        // Analytische Fläche mit analytischem Rand, deren Quader der Strahl verfehlt: Ihre
        // Treffer lägen außerhalb der Fläche und zählten nicht; ihr Rand ist weit weg.
        if pre.is_some_and(|f| f.excludes_ray(i, p, dir, reach)) {
            continue;
        }
        match curve_surface_roots(&ray, 0.0, reach, &g.surface, tol) {
            CurveSurface::Lies => return None,
            CurveSurface::Roots(rs) => {
                for r in rs {
                    if r.t <= tol.linear {
                        continue;
                    }
                    let hit = p + dir * r.t;
                    // Treffer im Pfeilband eines Randbogens: innen/außen unsicher, nächste Richtung.
                    if near_boundary(g, hit, tol) {
                        return None;
                    }
                    let c = match accel {
                        Some(a) => point_in_face_with(g, a, hit, tol),
                        None => point_in_face(g, hit, tol),
                    };
                    match c {
                        Containment::Boundary => return None,
                        Containment::Inside => {
                            if r.touching {
                                return None;
                            }
                            hits += 1;
                        }
                        Containment::Outside => {}
                    }
                }
            }
        }
    }
    Some(hits % 2 == 1)
}

/// Meldung, wenn gegen einen Körper mit Freiformfläche keine zwei Strahlrichtungen eindeutig sind.
pub(crate) fn freeform_grazing() -> String {
    tr!("kernel-freeform-grazing")
}

/// Meldung, wenn sich zwei eindeutige Strahlrichtungen gegen einen Körper mit Freiformfläche
/// widersprechen (ein Treffer wurde übersehen oder doppelt gezählt).
pub(crate) fn freeform_rays_disagree() -> String {
    tr!("kernel-freeform-rays-disagree")
}

/// Strahlverfahren mit allen festen Richtungen, bis eine eindeutig ist.
///
/// Hat der Körper eine Freiformfläche, werden nach den sechs gewöhnlichen noch sechs weitere
/// Richtungen versucht, und **zwei** eindeutige Richtungen müssen dasselbe ergeben
/// (Gegenprobe gegen einen übersehenen Treffer der numerischen Strahlrechnung); widersprechen sie
/// sich: [`freeform_rays_disagree`]; gibt es keine zwei eindeutigen: [`freeform_grazing`].
/// Rein analytische Körper: unverändert die erste eindeutige Richtung.
fn cast_all(other: &[FaceGeom], pre: Pre, p: DVec3, tol: &Tolerance) -> Result<bool, BooleanError> {
    let reach = match pre {
        Some(h) => reach(h.rim.iter().copied(), p),
        None => reach(rim_points(other), p),
    };
    let cache: Vec<OnceCell<FreeformFace>> = other.iter().map(|_| OnceCell::new()).collect();
    if !other.iter().any(|g| matches!(g.surface, Surface::Nurbs(_))) {
        return directions()
            .into_iter()
            .find_map(|d| cast(other, pre, &cache, p, d, reach, tol))
            .ok_or(BooleanError::AmbiguousClassification);
    }
    let mut first: Option<bool> = None;
    for d in directions().into_iter().chain(more_directions()) {
        let Some(inside) = cast(other, pre, &cache, p, d, reach, tol) else {
            continue;
        };
        match first {
            None => first = Some(inside),
            Some(f) if f == inside => return Ok(inside),
            Some(_) => return Err(BooleanError::FreeformLimit(freeform_rays_disagree())),
        }
    }
    Err(BooleanError::FreeformLimit(freeform_grazing()))
}

/// Lage eines Punkts relativ zu einem Körper (gegeben durch seine Flächen).
pub fn solid_contains(
    other: &[FaceGeom],
    p: DVec3,
    tol: &Tolerance,
) -> Result<Location, BooleanError> {
    solid_contains_in(other, None, p, tol)
}

/// Wie [`solid_contains`], mit den Hilfen `pre` zum Körper (für viele Punkte gegen denselben
/// Körper). Das Ergebnis ist dasselbe.
pub(crate) fn solid_contains_in(
    other: &[FaceGeom],
    pre: Pre,
    p: DVec3,
    tol: &Tolerance,
) -> Result<Location, BooleanError> {
    if !p.is_finite() {
        return Err(BooleanError::InvalidInput(tr!(
            "kernel-boolean-point-not-finite"
        )));
    }
    if on_surface_face(other, pre, p, tol).is_some() {
        return Ok(Location::OnBoundary);
    }
    Ok(if cast_all(other, pre, p, tol)? {
        Location::Inside
    } else {
        Location::Outside
    })
}

/// Verschiebungen um eine Periode, mit denen ein Punkt gegen aufgerollte Polygone geprüft wird.
fn shifts(surface: &Surface) -> Vec<DVec2> {
    let around = |period: Option<f64>| match period {
        Some(t) => vec![-t, 0.0, t],
        None => vec![0.0],
    };
    let (us, vs) = (around(surface.u_period()), around(surface.v_period()));
    us.iter()
        .flat_map(|&du| vs.iter().map(move |&dv| DVec2::new(du, dv)))
        .collect()
}

/// Ein Punkt im Inneren der Region mit möglichst großem Abstand zum Rand (auch zu Nähten, die
/// keine echten Kanten sind: dort wären Randtests mehrdeutig).
///
/// Die Suche läuft über Randpolygone. Liegt der gefundene Punkt dem Rand näher, als das Polygon
/// neben einem Bogen liegen kann ([`arc_band`]), kann er außerhalb der Region liegen (schmaler
/// Streifen zwischen zwei flachen Bögen): dann noch einmal mit feineren Polygonen.
pub(crate) fn interior_point(face: &FaceGeom, region: &Region, tol: &Tolerance) -> Option<DVec3> {
    let band = std::iter::once(&region.outer)
        .chain(&region.holes)
        .flatten()
        .map(|s| arc_band(&face.surface, s))
        .fold(0.0, f64::max);
    let mut refine = 1;
    loop {
        let best = interior_point_refined(face, region, refine, tol);
        let sure = band / (refine * refine) as f64;
        if band == 0.0 || refine >= MAX_ARC_REFINE || best.is_some_and(|(_, d)| d > sure) {
            return best.map(|(q, _)| q);
        }
        refine *= 4;
    }
}

/// Eine Suche von [`interior_point`] mit `refine`-mal so fein abgetasteten Bögen: der Punkt und
/// sein Abstand zum Rand.
fn interior_point_refined(
    face: &FaceGeom,
    region: &Region,
    refine: usize,
    tol: &Tolerance,
) -> Option<(DVec3, f64)> {
    let to_poly = |lp: &[Seg]| {
        points_to_uv(
            &face.surface,
            face.same_sense,
            &loop_points_refined(lp, refine),
        )
    };
    let outer = to_poly(&region.outer);
    let holes: Vec<Vec<DVec2>> = region.holes.iter().map(|h| to_poly(h)).collect();
    if outer.len() < 3 {
        return None;
    }
    let (mut lo, mut hi) = (DVec2::splat(f64::MAX), DVec2::splat(f64::MIN));
    for p in &outer {
        lo = lo.min(*p);
        hi = hi.max(*p);
    }
    let shifts = shifts(&face.surface);
    let sgn = if face.same_sense { 1 } else { -1 };
    let segs = || region.outer.iter().chain(region.holes.iter().flatten());
    // Mit Freiformkurven im Rand ist `Seg::closest` teuer (Abtastung plus Goldener Schnitt je
    // Rasterpunkt): Dann wird der Abstand zum Rand über einen feinen Streckenzug geschätzt und
    // nur für den gewählten Punkt genau nachgerechnet. Ohne Freiformkurven unverändert.
    let polyline: Option<Vec<(DVec3, DVec3)>> = segs().any(seg_is_freeform).then(|| {
        segs()
            .flat_map(|s| {
                let n = samples(s) * INTERIOR_POLYLINE_REFINE;
                (0..n).map(move |k| (s.at(k as f64 / n as f64), s.at((k + 1) as f64 / n as f64)))
            })
            .collect()
    });
    // Randabstand von `q`; liegt er sicher nicht über `floor`, darf die Rechnung früh mit einem
    // Wert ≤ `floor` enden (der Aufrufer übernimmt nur größere Abstände). Stücke, deren sicherer
    // Hüllquader weiter weg liegt als das bisherige Minimum, ändern es nicht und entfallen.
    let boxes: Vec<(DVec3, DVec3)> = segs().map(Seg::sound_box).collect();
    // Mit den Abkürzungen die Stücke je `q` nach Quaderabstand aufsteigend (bei Gleichstand nach
    // Index) durchgehen: Das Minimum ist dasselbe (`f64::min` hängt nicht von der Reihenfolge
    // ab), die nahen Stücke senken `m` früh, und sobald der Quader des nächsten Stücks weiter als
    // `m` (plus Zuschlag) weg ist, gilt das für alle übrigen – die Schleife endet. Endet sie über
    // `floor` früher oder später als auf dem alten Weg, liegt der gelieferte Wert in beiden Fällen
    // ≤ `floor`, und `consider` übernimmt nur Werte `> floor` (= bisher bester Abstand, Vergleich
    // `d > bd`); sonst ist es auf beiden Wegen das Minimum aller Stücke.
    // Liste und Puffer nur auf diesem Weg (der alte Weg baut sie nicht, Gesamtreview Minor).
    // (Ein leerer Puffer reserviert keinen Speicher.)
    let by_box = polyline.is_none() && shortcuts();
    let sorted: Option<Vec<&Seg>> = by_box.then(|| segs().collect());
    let order = std::cell::RefCell::new(Vec::<(f64, usize)>::new());
    // Auch der Streckenzug: benachbarte Strecken bekommen einen gemeinsamen Quader. Bei Hunderten
    // Freiformlöchern liegt fast alles weit weg von `q`.
    let groups: Option<Vec<LineGroup>> = polyline
        .as_deref()
        .filter(|_| shortcuts())
        .map(|lines| lines.chunks(LINES_PER_GROUP).map(LineGroup::new).collect());
    let boundary_distance = |q: DVec3, floor: f64| match (&polyline, &sorted) {
        (Some(_), _) if groups.is_some() => {
            polyline_distance(groups.as_deref().unwrap_or_default(), q, floor)
        }
        (Some(lines), _) => lines
            .iter()
            .map(|(a, b)| segment_distance(q, *a, *b))
            .fold(f64::MAX, f64::min),
        (None, Some(seg_list)) => {
            let mut order = order.borrow_mut();
            order.clear();
            // NaN (nur bei unbrauchbarem `q`) nach vorn: Der alte Weg überspringt solche
            // Stücke nie, also hier auch nicht.
            order.extend(boxes.iter().enumerate().map(|(k, (lo, hi))| {
                let d = box_distance(*lo, *hi, q);
                (if d.is_nan() { f64::NEG_INFINITY } else { d }, k)
            }));
            order.sort_unstable_by(|x, y| x.0.total_cmp(&y.0).then(x.1.cmp(&y.1)));
            let mut m = f64::MAX;
            for &(d, k) in order.iter() {
                if d > m + SOUND_BOX_SLACK {
                    break;
                }
                m = m.min(seg_list[k].closest(q).1);
                if m <= floor {
                    break;
                }
            }
            m
        }
        (None, None) => {
            let mut m = f64::MAX;
            for (s, (lo, hi)) in segs().zip(&boxes) {
                if box_distance(*lo, *hi, q) > m + SOUND_BOX_SLACK {
                    continue;
                }
                m = m.min(s.closest(q).1);
                if m <= floor {
                    break;
                }
            }
            m
        }
    };
    let n = 24;
    let mut best: Option<(DVec3, f64)> = None;
    // Mit den Abkürzungen entfällt ein Loch (samt Versatz), dessen Parameterquader `uv + s`
    // sicher nicht umschließt: Sein Beitrag ist dann 0 (siehe [`outside_poly_box`]).
    let hole_boxes: Option<Vec<(DVec2, DVec2)>> =
        shortcuts().then(|| holes.iter().map(|h| poly_box(h)).collect());
    let hole_winding = |k: usize, q: DVec2| match &hole_boxes {
        Some(b) => winding_in_box(&holes[k], &b[k], q),
        None => winding(&holes[k], q),
    };
    // Übernimmt `uv`, wenn es innen liegt und weiter vom Rand entfernt ist als der bisher beste.
    let consider = |best: &mut Option<(DVec3, f64)>, uv: DVec2| {
        // Löcher können um eine Periode versetzt aufgerollt sein.
        let w = winding(&outer, uv)
            + (0..holes.len())
                .flat_map(|k| shifts.iter().map(move |s| (k, uv + *s)))
                .map(|(k, q)| hole_winding(k, q))
                .sum::<i32>();
        if w * sgn != 1 {
            return;
        }
        let q = face.surface.point(uv.x, uv.y);
        let d = boundary_distance(q, best.map_or(f64::NEG_INFINITY, |(_, bd)| bd));
        if best.is_none_or(|(_, bd)| d > bd) {
            *best = Some((q, d));
        }
    };
    let grid = |k: usize, a: f64, b: f64| a + (b - a) * (k as f64 + 0.5) / n as f64;
    for i in 0..n {
        for j in 0..n {
            consider(
                &mut best,
                DVec2::new(grid(i, lo.x, hi.x), grid(j, lo.y, hi.y)),
            );
        }
    }
    // Schmale Flächen (etwa der Ring einer dünnen Wand um eine große Tasche) können zwischen
    // allen Rasterpunkten liegen. Dann Abtastlinien durch die Rastermitten: je Linie die
    // Schnittpunkte mit allen Rändern (Löcher samt Periodenversatz); jeder Abschnitt zwischen zwei
    // benachbarten Schnittpunkten liegt ganz innen oder ganz außen, seine Mitte also mit dem
    // größten Abstand zu den Rändern auf der Linie. Die Region spannt den Rahmen ihrer äußeren
    // Schleife auf, darum trifft jede Linie ihr Inneres. Nur als Rückfall: Wo das Raster einen
    // brauchbaren Punkt findet, bleibt das Ergebnis bitgleich.
    if best.is_none_or(|(_, d)| d <= tol.linear * 2.0) {
        let polys: Vec<Vec<DVec2>> = std::iter::once(outer.clone())
            .chain(holes.iter().flat_map(|h| {
                shifts
                    .iter()
                    .map(move |s| h.iter().map(|p| *p - *s).collect())
            }))
            .collect();
        // Schnittpunkte der Linie `p[axis] = c` mit allen Rändern, als Lage auf der anderen Achse
        // (Halboffene Regel wie in `winding`).
        let crossings = |axis: usize, c: f64| {
            let mut t: Vec<f64> = polys
                .iter()
                .flat_map(|poly| {
                    (0..poly.len()).filter_map(move |k| {
                        let (a, b) = (poly[k], poly[(k + 1) % poly.len()]);
                        ((a[axis] <= c) != (b[axis] <= c)).then(|| {
                            let s = (c - a[axis]) / (b[axis] - a[axis]);
                            a[1 - axis] + s * (b[1 - axis] - a[1 - axis])
                        })
                    })
                })
                .collect();
            t.sort_by(f64::total_cmp);
            t
        };
        for k in 0..n {
            let v = grid(k, lo.y, hi.y);
            for w in crossings(1, v).windows(2) {
                consider(&mut best, DVec2::new(0.5 * (w[0] + w[1]), v));
            }
            let u = grid(k, lo.x, hi.x);
            for w in crossings(0, u).windows(2) {
                consider(&mut best, DVec2::new(u, 0.5 * (w[0] + w[1])));
            }
        }
    }
    if polyline.is_some() {
        // genauer Abstand des gewählten Punkts
        let exact = |q: DVec3| {
            if !shortcuts() {
                return segs().map(|s| s.closest(q).1).fold(f64::MAX, f64::min);
            }
            // Das Minimum hängt nicht von der Reihenfolge ab: nahe Stücke zuerst, bis der Quader des
            // nächsten weiter weg ist.
            let mut near: Vec<(f64, &Seg)> = segs()
                .zip(&boxes)
                .map(|(s, (lo, hi))| (box_distance(*lo, *hi, q), s))
                .collect();
            near.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut m = f64::MAX;
            for (d, s) in near {
                if d > m + SOUND_BOX_SLACK {
                    break;
                }
                m = m.min(s.closest(q).1);
            }
            m
        };
        best = best.map(|(q, _)| (q, exact(q)));
    }
    best.filter(|(_, d)| *d > tol.linear * 2.0)
}

/// Verfeinerung des Streckenzugs, mit dem `interior_point` den Randabstand bei Freiformkurven
/// schätzt (Vielfaches der gewöhnlichen Abtastung `samples`).
const INTERIOR_POLYLINE_REFINE: usize = 4;

/// So viele aufeinanderfolgende Strecken teilen sich einen Quader.
const LINES_PER_GROUP: usize = 16;

/// Aufeinanderfolgende Strecken eines Streckenzugs mit ihrem Hüllquader.
struct LineGroup<'a> {
    lines: &'a [(DVec3, DVec3)],
    lo: DVec3,
    hi: DVec3,
}

impl<'a> LineGroup<'a> {
    fn new(lines: &'a [(DVec3, DVec3)]) -> LineGroup<'a> {
        let (mut lo, mut hi) = (DVec3::splat(f64::INFINITY), DVec3::splat(f64::NEG_INFINITY));
        for (a, b) in lines {
            (lo, hi) = (lo.min(*a).min(*b), hi.max(*a).max(*b));
        }
        LineGroup { lines, lo, hi }
    }

    fn distance(&self, q: DVec3) -> f64 {
        self.lines
            .iter()
            .map(|(a, b)| segment_distance(q, *a, *b))
            .fold(f64::MAX, f64::min)
    }
}

/// Kleinster Abstand von `q` zu allen Strecken, bitgleich mit der Suche über alle. Liegt er nicht über
/// `floor`, darf ein anderer Wert herauskommen, der es auch nicht tut.
fn polyline_distance(groups: &[LineGroup], q: DVec3, floor: f64) -> f64 {
    let away: Vec<f64> = groups.iter().map(|g| box_distance(g.lo, g.hi, q)).collect();
    let nearest = (0..groups.len()).min_by(|a, b| away[*a].total_cmp(&away[*b]));
    let Some(nearest) = nearest else {
        return f64::MAX;
    };
    let mut m = groups[nearest].distance(q);
    for (g, d) in groups.iter().zip(&away) {
        if m <= floor {
            break;
        }
        // Mit NaN (unbrauchbares `q`) wird nichts übersprungen.
        if *d > m + SOUND_BOX_SLACK {
            continue;
        }
        m = m.min(g.distance(q));
    }
    m
}

/// Abstand von `q` zur Strecke `ab`.
fn segment_distance(q: DVec3, a: DVec3, b: DVec3) -> f64 {
    let ab = b - a;
    let len2 = ab.length_squared();
    let t = if len2 > 0.0 {
        ((q - a).dot(ab) / len2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    q.distance(a + ab * t)
}

/// Ein Punkt im Inneren der Fläche `face` (nicht auf ihrem Rand und nicht auf einer Naht), mit
/// derselben Suche wie bei der Einordnung der Flächenstücke. `None` bei unbekannter Id oder wenn
/// kein Punkt gefunden wird.
///
/// Das Flächenstück ist die ganze Fläche: äußere Schleife und Löcher direkt aus der Fläche. Das
/// ist genau das, was `split_face` ohne Schnitte liefert, umgeht aber dessen Graphaufbau, der für
/// den Prüfpunkt nichts beiträgt. Nähte periodischer Flächen sind gewöhnliche Stücke der äußeren
/// Schleife; `interior_point` hält deshalb auch zu ihnen Abstand.
pub fn face_probe_point(solid: &Solid, face: Id<Face>, tol: &Tolerance) -> Option<DVec3> {
    solid.faces.get(face)?;
    let geom = face_geom(solid, face);
    let mut loops = geom.loops.iter().cloned();
    let region = Region {
        outer: loops.next()?,
        holes: loops.collect(),
    };
    interior_point(&geom, &region, tol)
}

/// Ein Punkt auf der Kante `edge`: Kurvenpunkt in der Mitte ihres Parameterbereichs.
/// `None` bei unbekannter Id.
pub fn edge_probe_point(solid: &Solid, edge: Id<Edge>) -> Option<DVec3> {
    let e = solid.edges.get(edge)?;
    Some(e.curve.point(0.5 * (e.t0 + e.t1)))
}

/// Kleinster Betrag des Kosinus zwischen den Normalen eines Flächenstücks und der Fläche, auf der
/// es (mit Freiformbeteiligung) liegen soll; deckungsgleiche Flächen haben `|cos| ≈ 1`.
const ON_SURFACE_MIN_COS: f64 = 0.5;

/// Meldung, wenn ein Flächenstück eine Freiformfläche nur schräg berührt (siehe
/// [`classify_region`]).
pub(crate) fn oblique_on_freeform() -> String {
    tr!("kernel-oblique-on-freeform")
}

/// Ordnet ein Flächenstück relativ zum anderen Körper ein.
pub fn classify_region(
    face: &FaceGeom,
    region: &Region,
    other: &[FaceGeom],
    tol: &Tolerance,
) -> Result<Class, BooleanError> {
    classify_region_in(face, region, other, None, tol)
}

/// Wie [`classify_region`], mit den Hilfen `pre` zum anderen Körper (sichere Hüllquader seiner
/// Flächen, etwa aus [`imprint`](super::imprint), und seine Randpunkte): Flächen, die der
/// Prüfpunkt bzw. ein Strahl sicher nicht trifft, werden übersprungen. Das Ergebnis ist dasselbe.
pub(crate) fn classify_region_in(
    face: &FaceGeom,
    region: &Region,
    other: &[FaceGeom],
    pre: Pre,
    tol: &Tolerance,
) -> Result<Class, BooleanError> {
    let q = interior_point(face, region, tol).ok_or(BooleanError::AmbiguousClassification)?;
    let n = outward_normal(face, q);
    if let Some(g) = on_surface_face(other, pre, q, tol) {
        let n2 = outward_normal(g, q);
        // Mit Freiformbeteiligung reicht die weitere Toleranz `NURBS_EDGE_TOL` für „liegt auf“:
        // Ein Stück, das die andere Fläche dort nur schräg trifft, ist nicht deckungsgleich (ein
        // fehlender Schnitt oder ein Gebilde unter der Toleranz); OnSame/OnOpposite wären geraten.
        let freeform =
            matches!(face.surface, Surface::Nurbs(_)) || matches!(g.surface, Surface::Nurbs(_));
        if freeform && n.dot(n2).abs() < ON_SURFACE_MIN_COS {
            return Err(BooleanError::FreeformLimit(oblique_on_freeform()));
        }
        return Ok(if n.dot(n2) > 0.0 {
            Class::OnSame
        } else {
            Class::OnOpposite
        });
    }
    Ok(if cast_all(other, pre, q, tol)? {
        Class::Inside
    } else {
        Class::Outside
    })
}

#[cfg(test)]
pub(super) mod tests {
    use super::super::breaks::bbox;
    use super::*;
    use planora_math::Frame;
    use planora_math::nurbs::NurbsCurve;

    fn linie(a: DVec3, b: DVec3) -> Seg {
        let d = b - a;
        Seg::new(
            Curve::Line {
                origin: a,
                dir: d.normalize(),
            },
            0.0,
            d.length(),
        )
    }

    /// Ebene z = 0, oben von einer Freiformkante begrenzt: ein Parabelbogen von (10, 0) über den
    /// Scheitel (5, 50) nach (0, 0), so gewichtet (1, k, k²), dass der Scheitel zwischen den
    /// ersten beiden Abtastpunkten liegt; unten ein Streifen bis y = −1.
    pub(in crate::boolean) fn ebene_mit_beule() -> FaceGeom {
        let k = 1e3;
        let bogen = NurbsCurve::new(
            2,
            vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
            vec![
                DVec3::new(10.0, 0.0, 0.0),
                DVec3::new(5.0, 100.0, 0.0),
                DVec3::ZERO,
            ],
            vec![1.0, k, k * k],
        )
        .unwrap();
        let p = |x: f64, y: f64| DVec3::new(x, y, 0.0);
        FaceGeom {
            surface: Surface::Plane {
                frame: Frame::WORLD,
            },
            same_sense: true,
            domain: None,
            loops: vec![vec![
                linie(p(0.0, -1.0), p(10.0, -1.0)),
                linie(p(10.0, -1.0), p(10.0, 0.0)),
                Seg::new(Curve::nurbs(bogen), 0.0, 1.0),
                linie(p(0.0, 0.0), p(0.0, -1.0)),
            ]],
            tag: None,
        }
    }

    /// Gesamtreview I2: Der Quader einer Ebene mit Freiformkante kommt aus Abtastpunkten und
    /// verfehlt die Beule. Der Vorfilter vertraut ihm darum nicht: Punkt auf der Fläche und
    /// Strahl durch die Beule ergeben mit und ohne Vorfilter dasselbe.
    #[test]
    fn vorfilter_vertraut_dem_quader_einer_freiformkante_nicht() {
        let tol = Tolerance::default();
        let g = ebene_mit_beule();
        let quader = bbox(&g, &tol);
        let scheitel = DVec3::new(5.0, 50.0, 0.0);
        assert!(
            !in_box(&quader, scheitel),
            "Voraussetzung: Der Quader verfehlt die Beule ({quader:?})"
        );
        let flaechen = vec![g];
        let pre = Prefilter::new(&flaechen, vec![quader]);
        assert!(!pre.excludes_point(0, scheitel));

        // Der Scheitel liegt auf der Freiformkante, also auf der Fläche (Rand).
        let ohne = on_surface_face(&flaechen, None, scheitel, &tol).is_some();
        let mit = on_surface_face(&flaechen, Some(&pre), scheitel, &tol).is_some();
        assert!(ohne, "der Scheitel liegt auf dem Rand der Fläche");
        assert_eq!(mit, ohne);

        // Ein Strahl von oben durch die Beule zwischen Abtastpolygon und Kante: Die Lage dort ist
        // unsicher (Pfeilband des Randes), ohne Vorfilter verwirft `cast` die Richtung. Mit
        // Vorfilter darf der Treffer nicht still wegfallen.
        let cache: Vec<OnceCell<FreeformFace>> = vec![OnceCell::new()];
        let start = DVec3::new(5.0, 40.0, 5.0);
        let (dir, reach) = (-DVec3::Z, 10.0);
        assert!(!ray_meets_box(&quader, start, dir, reach));
        let ohne = cast(&flaechen, None, &cache, start, dir, reach, &tol);
        let mit = cast(&flaechen, Some(&pre), &cache, start, dir, reach, &tol);
        assert_eq!(ohne, None);
        assert_eq!(mit, ohne);
    }

    /// Eine Ebene mit analytischem Rand behält den Vorfilter (Quader sicher).
    #[test]
    fn vorfilter_gilt_fuer_analytische_raender() {
        let tol = Tolerance::default();
        let p = |x: f64, y: f64| DVec3::new(x, y, 0.0);
        let g = FaceGeom {
            surface: Surface::Plane {
                frame: Frame::WORLD,
            },
            same_sense: true,
            domain: None,
            loops: vec![vec![
                linie(p(0.0, 0.0), p(10.0, 0.0)),
                linie(p(10.0, 0.0), p(10.0, 10.0)),
                linie(p(10.0, 10.0), p(0.0, 10.0)),
                linie(p(0.0, 10.0), p(0.0, 0.0)),
            ]],
            tag: None,
        };
        let quader = bbox(&g, &tol);
        let pre = Prefilter::new(std::slice::from_ref(&g), vec![quader]);
        assert!(pre.excludes_point(0, DVec3::new(5.0, 50.0, 0.0)));
        assert!(!pre.excludes_point(0, DVec3::new(5.0, 5.0, 0.0)));
        assert!(pre.excludes_ray(0, DVec3::new(5.0, 50.0, 5.0), -DVec3::Z, 10.0));
    }

    /// Kreisbogen um die z-Achse in Höhe `z` (Radius `r`) von `t0` nach `t1`.
    fn bogen(r: f64, z: f64, t0: f64, t1: f64) -> Seg {
        let frame = Frame {
            origin: DVec3::new(0.0, 0.0, z),
            ..Frame::WORLD
        };
        Seg::new(Curve::Circle { frame, radius: r }, t0, t1)
    }

    /// Zylindermantel (Radius 10, Achse z) über `u ∈ [π/2, 3π/2]`, `v ∈ [0, 20]`, also über die
    /// Naht bei `u = ±π` hinweg, mit zwei viereckigen Löchern: eines bei `u = 3π/4` (ohne
    /// Versatz aufgerollt), eines bei `u = 5π/4`, das `points_to_uv` bei `−3π/4` aufrollt (um eine
    /// Periode versetzt). `interior_point` liefert mit und ohne Abkürzungen bitgleich denselben
    /// Punkt.
    #[test]
    fn loch_ueberspringen_mit_periodenversatz() {
        use super::super::compare::legacy_paths_for_tests;
        use super::super::uv::{outside_poly_box, poly_box};
        use std::f64::consts::{FRAC_PI_2, PI};
        let tol = Tolerance::default();
        let r = 10.0;
        let auf = |u: f64, v: f64| DVec3::new(r * u.cos(), r * u.sin(), v);
        let aussen = vec![
            bogen(r, 0.0, FRAC_PI_2, 3.0 * FRAC_PI_2),
            linie(auf(3.0 * FRAC_PI_2, 0.0), auf(3.0 * FRAC_PI_2, 20.0)),
            bogen(r, 20.0, 3.0 * FRAC_PI_2, FRAC_PI_2),
            linie(auf(FRAC_PI_2, 20.0), auf(FRAC_PI_2, 0.0)),
        ];
        // Loch im Uhrzeigersinn (im Parameterraum), Mitte (c, v), halbe Breite 0.3, halbe Höhe 2.
        let loch = |c: f64, v: f64| {
            let ecken = [
                auf(c - 0.3, v - 2.0),
                auf(c - 0.3, v + 2.0),
                auf(c + 0.3, v + 2.0),
                auf(c + 0.3, v - 2.0),
            ];
            (0..4)
                .map(|k| linie(ecken[k], ecken[(k + 1) % 4]))
                .collect::<Vec<Seg>>()
        };
        let loecher = vec![loch(0.75 * PI, 14.0), loch(1.25 * PI, 6.0)];
        let flaeche = FaceGeom {
            surface: Surface::Cylinder {
                frame: Frame::WORLD,
                radius: r,
            },
            same_sense: true,
            domain: None,
            loops: std::iter::once(aussen.clone())
                .chain(loecher.iter().cloned())
                .collect(),
            tag: None,
        };
        let region = Region {
            outer: aussen,
            holes: loecher,
        };

        // Voraussetzung: Das zweite Loch liegt im Parameterraum um eine Periode versetzt; ein
        // Punkt darin wird nur mit dem Versatz −2π getroffen, ohne Versatz liegt er außerhalb
        // des Parameterquaders (dort entfällt das Loch).
        let poly = points_to_uv(&flaeche.surface, true, &loop_points(&region.holes[1]));
        let quader = poly_box(&poly);
        assert!(quader.1.x < 0.0, "Loch bei −3π/4 aufgerollt ({quader:?})");
        let q = DVec2::new(1.25 * PI, 6.0);
        assert!(outside_poly_box(&quader, q));
        assert!(!outside_poly_box(&quader, q - DVec2::new(2.0 * PI, 0.0)));
        assert_eq!(winding(&poly, q - DVec2::new(2.0 * PI, 0.0)), -1);
        // Echt links vom Quader, in seinem v-Bereich: übersprungen, Windungszahl exakt 0. Genau auf
        // der linken Quaderkante (dort auf dem Loch-Rand) wird nicht übersprungen.
        for v in [4.0, 6.0, quader.0.y] {
            let links = DVec2::new(quader.0.x - 0.5, v);
            assert!(outside_poly_box(&quader, links), "{links:?}");
            assert_eq!(winding(&poly, links), 0, "{links:?}");
        }
        assert!(!outside_poly_box(&quader, DVec2::new(quader.0.x, 6.0)));

        let mit = interior_point(&flaeche, &region, &tol).expect("Innenpunkt");
        let ohne = {
            let _alt = legacy_paths_for_tests();
            interior_point(&flaeche, &region, &tol).expect("Innenpunkt")
        };
        assert_eq!(
            mit.to_array().map(f64::to_bits),
            ohne.to_array().map(f64::to_bits)
        );
    }

    /// Lagebestimmung über den Index gleich dem alten Weg: eine Platte mit zwei verjüngten
    /// Taschen gegen ein drittes verjüngtes Werkzeug, das eine Tasche überlappt und deren Boden
    /// berührt. Alle Flächenstücke beider Seiten werden mit und ohne Abkürzungen eingeordnet.
    #[test]
    fn lage_gleich_mit_index() {
        use super::super::compare::legacy_paths_for_tests;
        use super::super::imprint::imprint;
        use super::super::split::split_face;
        use super::super::{BoolOp, boolean};
        use crate::primitives::make_box;
        use crate::{Profile, ProfileLoop, extrude_tapered};
        let tol = Tolerance::default();
        let werkzeug = |min: DVec2, max: DVec2, z: f64, taper: f64| {
            let profil = Profile {
                outer: ProfileLoop::rectangle(min, max),
                holes: vec![],
            };
            let frame = Frame {
                origin: DVec3::new(0.0, 0.0, z),
                ..Frame::WORLD
            };
            extrude_tapered(&profil, &frame, 10.0, taper, &tol).unwrap()
        };
        let platte = make_box(DVec3::new(60.0, 40.0, 10.0), &tol).unwrap();
        let tasche1 = werkzeug(DVec2::new(8.0, 10.0), DVec2::new(24.0, 30.0), 4.0, 5.0);
        let tasche2 = werkzeug(DVec2::new(36.0, 10.0), DVec2::new(52.0, 30.0), 4.0, -5.0);
        let koerper = boolean(&platte, &tasche1, BoolOp::Difference, &tol).unwrap();
        let koerper = boolean(&koerper, &tasche2, BoolOp::Difference, &tol).unwrap();
        let dritte = werkzeug(DVec2::new(18.0, 14.0), DVec2::new(32.0, 26.0), 4.0, 3.0);

        let (work_a, work_b) = imprint(&koerper, &dritte, &tol).unwrap();
        let faces_a = solid_faces(&koerper);
        let faces_b = solid_faces(&dritte);
        let pre_a = Prefilter::new(&faces_a, work_a.iter().map(|w| w.bbox).collect());
        let pre_b = Prefilter::new(&faces_b, work_b.iter().map(|w| w.bbox).collect());
        let einordnen = || {
            let mut out = Vec::new();
            for (works, other, pre) in [(&work_a, &faces_b, &pre_b), (&work_b, &faces_a, &pre_a)] {
                for w in works {
                    for region in split_face(&w.geom, &w.sections, &tol).unwrap() {
                        let c = classify_region_in(&w.geom, &region, other, Some(pre), &tol);
                        out.push(format!("{c:?}"));
                    }
                }
            }
            out
        };
        let mit = einordnen();
        let ohne = {
            let _alt = legacy_paths_for_tests();
            einordnen()
        };
        assert_eq!(mit, ohne);
        // Voraussetzung: Der Fall ist nicht trivial (innen, außen und bündig kommen vor).
        for k in ["Ok(Inside)", "Ok(Outside)", "Ok(On"] {
            assert!(mit.iter().any(|c| c.starts_with(k)), "{k} fehlt: {mit:?}");
        }
    }

    /// Deckfläche einer Platte mit `n` mal `n` ovalen Freiformlöchern, versetzt und verschieden groß.
    fn freeform_holes(n: usize) -> FaceGeom {
        use crate::{Profile, ProfileLoop, extrude};
        use planora_math::nurbs::NurbsCurve;
        let hole = |k: usize| {
            let (i, j) = ((k / n) as f64, (k % n) as f64);
            let size = 1.0 + 0.3 * (k as f64).sin();
            let c = DVec3::new(7.0 + 6.0 * i + 0.4 * j.sin(), 7.0 + 6.0 * j, 0.0);
            let (x, y) = (DVec3::X * size, DVec3::Y * 1.3 * size);
            let curve = NurbsCurve::elliptic_arc(c, x, y, 0.0, std::f64::consts::TAU).unwrap();
            ProfileLoop::nurbs_loop(curve).unwrap()
        };
        let side = 6.0 * n as f64 + 8.0;
        let profile = Profile {
            outer: ProfileLoop::rectangle(DVec2::ZERO, DVec2::splat(side)),
            holes: (0..n * n).map(hole).collect(),
        };
        let plate = extrude(&profile, &Frame::WORLD, 5.0, &Tolerance::default()).unwrap();
        let ids = plate.faces.iter().map(|(id, _)| id);
        ids.map(|id| super::super::uv::face_geom(&plate, id))
            .find(|g| g.loops.len() == n * n + 1)
            .expect("Deckfläche")
    }

    /// Randabstand mit den nächsten Stücken zuerst gleich dem alten Weg: Deckfläche mit 36 Löchern
    /// (ganz und nur mit einem Teil der Löcher), Zylinder- und Kegelmantel. `interior_point`
    /// liefert mit und ohne Abkürzungen bitgleich denselben Punkt (oder beide keinen).
    #[test]
    fn randabstand_naechste_zuerst_gleich() {
        use super::super::compare::legacy_paths_for_tests;
        use super::super::uv::begleiter_tests::{deckflaeche, zylindermantel};
        use super::super::uv::face_geom;
        use crate::primitives::make_cone;
        let tol = Tolerance::default();
        let kegel = make_cone(8.0, 15.0, &tol).unwrap();
        let kegelmantel = kegel
            .faces
            .iter()
            .map(|(id, _)| face_geom(&kegel, id))
            .find(|g| matches!(g.surface, Surface::Cone { .. }))
            .expect("Kegelmantel");
        let platte = deckflaeche();
        let freiform = freeform_holes(9);
        let mut faelle: Vec<(&str, FaceGeom, Region)> = Vec::new();
        for (name, f, loecher) in [
            ("Deckfläche", platte.clone(), 36),
            ("Deckfläche, 7 Löcher", platte, 7),
            ("Zylindermantel", zylindermantel(), usize::MAX),
            ("Kegelmantel", kegelmantel, usize::MAX),
            ("Freiformlöcher", freiform.clone(), usize::MAX),
            ("Freiformlöcher, 30", freiform, 30),
        ] {
            let region = Region {
                outer: f.loops[0].clone(),
                holes: f.loops[1..].iter().take(loecher).cloned().collect(),
            };
            faelle.push((name, f, region));
        }
        for (name, f, region) in &faelle {
            let mit = interior_point(f, region, &tol);
            let ohne = {
                let _alt = legacy_paths_for_tests();
                interior_point(f, region, &tol)
            };
            assert_eq!(
                mit.map(|p| p.to_array().map(f64::to_bits)),
                ohne.map(|p| p.to_array().map(f64::to_bits)),
                "{name}"
            );
            assert!(mit.is_some(), "{name}: Innenpunkt erwartet");
        }
    }
}
