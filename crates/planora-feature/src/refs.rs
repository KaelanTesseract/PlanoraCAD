//! Stabile Verweise auf Flächen und Kanten (Rolle + Herkunft, Hinweispunkt als zweite Stufe).
//!
//! Ein Verweis nennt die Marke ([`FaceTag`]) einer Fläche. Gibt es nach einer Neuberechnung
//! mehrere Flächen mit derselben Marke (etwa weil eine Boolesche Operation eine Fläche geteilt
//! hat), entscheidet der Abstand ihres Prüfpunkts zum gespeicherten Hinweispunkt.

use planora_i18n::tr;
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap};
use std::marker::PhantomData;
use std::rc::Rc;

use crate::error::FeatureError;
use planora_kernel::{Edge, Face, FaceTag, Id, Solid, edge_probe_point, face_probe_point};
use planora_math::{DVec3, Tolerance};

thread_local! {
    static FACE_PROBES: Cell<u64> = const { Cell::new(0) };
}

/// Zahl der Prüfpunkt-Berechnungen für Flächen (`face_probe_point`) in diesem Thread seit
/// Programmstart. Nur für Tests, die prüfen, dass teure Prüfpunkte nicht mehrfach berechnet
/// werden (zählt im aufrufenden Thread, deshalb unabhängig von parallel laufenden Tests).
#[doc(hidden)]
pub fn face_probe_calls() -> u64 {
    FACE_PROBES.with(Cell::get)
}

/// Prüfpunkt einer Fläche; jede Berechnung wird gezählt ([`face_probe_calls`]).
fn probe_face(solid: &Solid, face: Id<Face>, tol: &Tolerance) -> Option<DVec3> {
    FACE_PROBES.with(|c| c.set(c.get() + 1));
    face_probe_point(solid, face, tol)
}

type EdgeUses = BTreeMap<Id<Edge>, Vec<Id<Face>>>;
/// Schlüssel einer Fläche im Speicher: Adresse des Körpers und Fläche.
type FaceKey = (*const Solid, Id<Face>);

/// Zwischenspeicher für Verweise und ihre Auflösung: Prüfpunkte der Flächen und die
/// Kantenverwendungen je Körper. Der Prüfpunkt einer großen Fläche mit vielen Bohrungen kostet
/// Zehntelsekunden; ohne Speicher würde er für jede angrenzende Kante neu berechnet.
///
/// Die Ergebnisse sind dieselben wie ohne Speicher. Ein Speicher gilt für Körper, die sich
/// während seiner Lebensdauer nicht ändern (die Lebensdauer `'a` stellt das sicher: alle
/// Körper sind für `'a` geteilt geliehen) und für eine Toleranz; er wird je Durchgang (ein
/// Vorschlag, ein Klick, eine Auflösung aller Maße) neu angelegt. Schlüssel ist die Adresse des
/// Körpers.
#[derive(Default)]
pub struct RefCache<'a> {
    probes: RefCell<HashMap<FaceKey, Option<DVec3>>>,
    uses: RefCell<HashMap<*const Solid, Rc<EdgeUses>>>,
    /// Achsbereiche von Zylinderflächen (siehe `georef`).
    pub(crate) axial: RefCell<HashMap<FaceKey, Option<(f64, f64)>>>,
    _solids: PhantomData<&'a Solid>,
}

impl<'a> RefCache<'a> {
    pub fn new() -> RefCache<'a> {
        RefCache::default()
    }

    /// Prüfpunkt der Fläche (einmal je Körper und Fläche berechnet).
    pub(crate) fn face_probe(
        &self,
        solid: &'a Solid,
        face: Id<Face>,
        tol: &Tolerance,
    ) -> Option<DVec3> {
        let key = (solid as *const Solid, face);
        if let Some(p) = self.probes.borrow().get(&key) {
            return *p;
        }
        let p = probe_face(solid, face, tol);
        self.probes.borrow_mut().insert(key, p);
        p
    }

    /// Kantenverwendungen des Körpers (einmal je Körper berechnet).
    fn edge_uses(&self, solid: &'a Solid) -> Rc<EdgeUses> {
        let key = solid as *const Solid;
        if let Some(u) = self.uses.borrow().get(&key) {
            return Rc::clone(u);
        }
        let u = Rc::new(edge_uses(solid));
        self.uses.borrow_mut().insert(key, Rc::clone(&u));
        u
    }
}

/// Verweis auf eine Fläche über ihre Marke und einen Hinweispunkt.
#[derive(Clone, Debug, PartialEq)]
pub struct FaceRef {
    pub origin: u64,
    pub role: String,
    pub hint: DVec3,
}

impl FaceRef {
    pub fn tag(&self) -> FaceTag {
        FaceTag {
            origin: self.origin,
            role: self.role.clone(),
        }
    }

    /// Verweis auf `face` von `solid`. Die Fläche muss eine Marke mit zugewiesener Herkunft
    /// (`origin != 0`) und einen Prüfpunkt haben.
    pub fn from_face(
        solid: &Solid,
        face: Id<Face>,
        tol: &Tolerance,
    ) -> Result<FaceRef, FeatureError> {
        FaceRef::from_face_cached(solid, face, tol, &RefCache::new())
    }

    /// Wie [`FaceRef::from_face`], mit Prüfpunkten aus `cache`.
    pub fn from_face_cached<'a>(
        solid: &'a Solid,
        face: Id<Face>,
        tol: &Tolerance,
        cache: &RefCache<'a>,
    ) -> Result<FaceRef, FeatureError> {
        let tag = assigned_tag(solid, face).ok_or(FeatureError::UntaggedFace)?;
        let hint = cache
            .face_probe(solid, face, tol)
            .ok_or_else(|| FeatureError::InvalidInput(tr!("feature-face-no-check-point")))?;
        Ok(FaceRef {
            origin: tag.origin,
            role: tag.role.clone(),
            hint,
        })
    }
}

/// Ergebnis von [`resolve_face`]: Körperindex, Fläche und der aktualisierte Hinweispunkt.
#[derive(Clone, Copy, Debug)]
pub struct ResolvedFace {
    pub body: usize,
    pub face: Id<Face>,
    pub hint: DVec3,
}

/// Sucht die Fläche, auf die `r` verweist, in allen `solids`.
///
/// Keine Fläche mit der Marke → [`FeatureError::FaceNotFound`]; mehrere → die mit dem kleinsten
/// Abstand ihres Prüfpunkts zum Hinweispunkt (Gleichstand: kleinerer Körperindex, dann kleinere
/// Flächen-Id). Flächen ohne Prüfpunkt kommen nur zum Zug, wenn keine andere einen hat.
pub fn resolve_face(
    solids: &[&Solid],
    r: &FaceRef,
    tol: &Tolerance,
) -> Result<ResolvedFace, FeatureError> {
    resolve_face_cached(solids, r, tol, &RefCache::new())
}

/// Wie [`resolve_face`], aber nur Körperindex und Fläche: Trägt genau eine Fläche die Marke, ist
/// sie es, und ihr Prüfpunkt wird nicht gerechnet (bei einer Fläche mit hunderten Löchern kostet
/// er über 200 ms). Bei mehreren entscheidet wie dort der Abstand.
pub(crate) fn find_face(
    solids: &[&Solid],
    r: &FaceRef,
    tol: &Tolerance,
) -> Result<FoundFace, FeatureError> {
    let tag = r.tag();
    let mut tagged = solids.iter().enumerate().flat_map(|(body, s)| {
        s.faces_with_tag(&tag)
            .into_iter()
            .map(move |face| FoundFace { body, face })
    });
    if let (Some(only), None) = (tagged.next(), tagged.next()) {
        return Ok(only);
    }
    resolve_face(solids, r, tol).map(|f| FoundFace {
        body: f.body,
        face: f.face,
    })
}

/// Eine gefundene Fläche ohne Prüfpunkt ([`find_face`]).
#[derive(Clone, Copy, Debug)]
pub(crate) struct FoundFace {
    pub(crate) body: usize,
    pub(crate) face: Id<Face>,
}

/// Wie [`resolve_face`], mit Prüfpunkten aus `cache`.
pub(crate) fn resolve_face_cached<'a>(
    solids: &[&'a Solid],
    r: &FaceRef,
    tol: &Tolerance,
    cache: &RefCache<'a>,
) -> Result<ResolvedFace, FeatureError> {
    // Kandidaten in aufsteigender Reihenfolge (Körper, Fläche); `min_by` behält bei
    // Gleichstand den ersten und erfüllt damit die Gleichstandsregel.
    let candidates = face_candidates_cached(solids, r, tol, cache);
    let best = candidates
        .iter()
        .min_by(|a, b| distance(a.2, r.hint).total_cmp(&distance(b.2, r.hint)))
        .ok_or_else(|| FeatureError::FaceNotFound {
            origin: r.origin,
            role: r.role.clone(),
        })?;
    Ok(ResolvedFace {
        body: best.0,
        face: best.1,
        hint: best.2.unwrap_or(r.hint),
    })
}

/// Alle Flächen mit der Marke von `r` als `(Körperindex, Fläche, Prüfpunkt)`, aufsteigend nach
/// Körper und Fläche.
/// Mit Prüfpunkten aus `cache`.
pub(crate) fn face_candidates_cached<'a>(
    solids: &[&'a Solid],
    r: &FaceRef,
    tol: &Tolerance,
    cache: &RefCache<'a>,
) -> Vec<(usize, Id<Face>, Option<DVec3>)> {
    let tag = r.tag();
    solids
        .iter()
        .enumerate()
        .flat_map(|(bi, &s)| {
            s.faces_with_tag(&tag)
                .into_iter()
                .map(move |f| (bi, f, cache.face_probe(s, f, tol)))
        })
        .collect()
}

/// Verweis auf eine Kante über die beiden angrenzenden Flächen und einen Hinweispunkt.
/// Bei einer Naht (die Kante grenzt zweimal an dieselbe Fläche) verweisen `a` und `b` auf
/// dieselbe Fläche.
#[derive(Clone, Debug, PartialEq)]
pub struct EdgeRef {
    pub a: FaceRef,
    pub b: FaceRef,
    pub hint: DVec3,
}

impl EdgeRef {
    /// Verweis auf `edge` von `solid` über die ersten beiden Flächen-Verwendungen der Kante; bei
    /// einer Klemmkante über ein Flächenpaar quer über zwei Materialkeile (nur dort benachbart).
    /// Weniger als zwei Verwendungen oder eine unmarkierte Fläche → [`FeatureError::UntaggedEdge`].
    pub fn from_edge(
        solid: &Solid,
        edge: Id<Edge>,
        tol: &Tolerance,
    ) -> Result<EdgeRef, FeatureError> {
        EdgeRef::from_edge_cached(solid, edge, tol, &RefCache::new())
    }

    /// Wie [`EdgeRef::from_edge`], mit Prüfpunkten und Kantenverwendungen aus `cache` (gleiches
    /// Ergebnis; viele Verweise auf Kanten derselben Flächen berechnen deren Prüfpunkte nur
    /// einmal).
    pub fn from_edge_cached<'a>(
        solid: &'a Solid,
        edge: Id<Edge>,
        tol: &Tolerance,
        cache: &RefCache<'a>,
    ) -> Result<EdgeRef, FeatureError> {
        let uses = cache.edge_uses(solid);
        let faces = uses
            .get(&edge)
            .filter(|u| u.len() >= 2)
            .ok_or(FeatureError::UntaggedEdge)?;
        let hint = edge_probe_point(solid, edge)
            .ok_or_else(|| FeatureError::InvalidInput(tr!("feature-edge-no-check-point")))?;
        // Hat eine angrenzende Fläche keinen eigenen Prüfpunkt (sehr schmale Fläche), dient der
        // Kantenpunkt als ihr Hinweis; er liegt auf dem Rand der Fläche.
        let face_ref = |face: Id<Face>| -> Result<FaceRef, FeatureError> {
            let tag = assigned_tag(solid, face).ok_or(FeatureError::UntaggedEdge)?;
            Ok(FaceRef {
                origin: tag.origin,
                role: tag.role.clone(),
                hint: cache.face_probe(solid, face, tol).unwrap_or(hint),
            })
        };
        let (fa, fb) = if faces.len() > 2 {
            pinch_pair(solid, edge).unwrap_or((faces[0], faces[1]))
        } else {
            (faces[0], faces[1])
        };
        Ok(EdgeRef {
            a: face_ref(fa)?,
            b: face_ref(fb)?,
            hint,
        })
    }
}

/// Flächenpaar einer Klemmkante (mehr als zwei Verwendungen) für ihren Bezug: quer über zwei
/// Materialkeile, je Keil seine Fläche mit der kleinsten stabilen Kennung (Herkunft, Rolle), die
/// kleinere zuerst. Ein solches Paar grenzt nur an die Klemmkante; ein Paar desselben Keils
/// grenzt dagegen auch an eine gewöhnliche Verlängerung der Kante, wenn ein Körper dort höher ist
/// (Review I1). Die Keile werden nach (kleinste Kennung, Kennung der Partnerfläche) geordnet und
/// die beiden ersten genommen; die Wahl hängt so nicht von der Flächennummerierung ab.
/// Flächen ohne zugewiesene Marke zählen nicht. `None` ohne Keilpaarung oder mit weniger als
/// zwei Keilen, die eine markierte Fläche haben.
fn pinch_pair(solid: &Solid, edge: Id<Edge>) -> Option<(Id<Face>, Id<Face>)> {
    let uses: Vec<planora_kernel::topology::EdgeUse> = solid
        .faces
        .iter()
        .flat_map(|(fid, f)| {
            std::iter::once(&f.outer)
                .chain(f.inner.iter())
                .enumerate()
                .flat_map(move |(li, lp)| {
                    lp.half_edges
                        .iter()
                        .enumerate()
                        .filter(move |(_, he)| he.edge == edge)
                        .map(move |(hi, _)| (fid, li, hi))
                })
        })
        .collect();
    let wedges = planora_kernel::topology::edge_wedges(solid, edge, &uses)?;
    let key = |f: Id<Face>| assigned_tag(solid, f).map(|t| (t.origin, t.role.as_str()));
    // Je Keil: (kleinste Kennung, Kennung der Partnerfläche, Fläche mit der kleinsten Kennung).
    let mut ranked: Vec<_> = wedges
        .iter()
        .filter_map(|&[i, j]| {
            let (fi, fj) = (uses[i].0, uses[j].0);
            match (key(fi), key(fj)) {
                (Some(ki), Some(kj)) if kj < ki => Some((kj, Some(ki), fj)),
                (Some(ki), kj) => Some((ki, kj, fi)),
                (None, Some(kj)) => Some((kj, None, fj)),
                (None, None) => None,
            }
        })
        .collect();
    ranked.sort_by(|x, y| (x.0, x.1).cmp(&(y.0, y.1)));
    match ranked.as_slice() {
        [first, second, ..] => Some((first.2, second.2)),
        _ => None,
    }
}

/// Ergebnis von [`resolve_edge`]: Körperindex, Kante und der aktualisierte Hinweispunkt.
#[derive(Clone, Copy, Debug)]
pub struct ResolvedEdge {
    pub body: usize,
    pub edge: Id<Edge>,
    pub hint: DVec3,
}

/// Sucht die Kante, auf die `r` verweist: Kandidaten sind Kanten, die von einer Fläche mit der
/// Marke von `a` und (in einer anderen Verwendung) von einer mit der Marke von `b` benutzt
/// werden. Mehrere → kleinster Abstand des Kantenpunkts zum Hinweispunkt (Gleichstand:
/// kleinerer Körperindex, dann kleinere Kanten-Id); keine → [`FeatureError::EdgeNotFound`].
pub fn resolve_edge(
    solids: &[&Solid],
    r: &EdgeRef,
    _tol: &Tolerance,
) -> Result<ResolvedEdge, FeatureError> {
    resolve_edge_cached(solids, r, &RefCache::new())
}

/// Wie [`resolve_edge`], mit Kantenverwendungen aus `cache`.
pub(crate) fn resolve_edge_cached<'a>(
    solids: &[&'a Solid],
    r: &EdgeRef,
    cache: &RefCache<'a>,
) -> Result<ResolvedEdge, FeatureError> {
    let candidates = edge_candidates_cached(solids, r, cache);
    let best = candidates
        .iter()
        .min_by(|a, b| distance(a.2, r.hint).total_cmp(&distance(b.2, r.hint)))
        .ok_or_else(|| FeatureError::EdgeNotFound {
            a: r.a.role.clone(),
            b: r.b.role.clone(),
        })?;
    Ok(ResolvedEdge {
        body: best.0,
        edge: best.1,
        hint: best.2.unwrap_or(r.hint),
    })
}

/// Alle Kanten, auf die `r` passen könnte (Regel siehe [`resolve_edge`]), als
/// `(Körperindex, Kante, Prüfpunkt)`, aufsteigend nach Körper und Kante.
/// Mit Kantenverwendungen aus `cache`.
pub(crate) fn edge_candidates_cached<'a>(
    solids: &[&'a Solid],
    r: &EdgeRef,
    cache: &RefCache<'a>,
) -> Vec<(usize, Id<Edge>, Option<DVec3>)> {
    let (ta, tb) = (r.a.tag(), r.b.tag());
    let mut candidates = Vec::new();
    for (bi, &s) in solids.iter().enumerate() {
        let has = |f: Id<Face>, t: &FaceTag| s.faces.get(f).and_then(|f| f.tag.as_ref()) == Some(t);
        let uses = cache.edge_uses(s);
        for (&edge, faces) in uses.iter() {
            let matches = faces.iter().enumerate().any(|(i, &fa)| {
                has(fa, &ta)
                    && faces
                        .iter()
                        .enumerate()
                        .any(|(j, &fb)| i != j && has(fb, &tb))
            });
            if matches {
                candidates.push((bi, edge, edge_probe_point(s, edge)));
            }
        }
    }
    candidates
}

/// Marke der Fläche, falls vorhanden und einem Feature zugewiesen (`origin != 0`).
fn assigned_tag(solid: &Solid, face: Id<Face>) -> Option<&FaceTag> {
    solid
        .faces
        .get(face)?
        .tag
        .as_ref()
        .filter(|t| t.origin != 0)
}

/// Abstand eines (womöglich fehlenden) Prüfpunkts zum Hinweis; ohne Prüfpunkt unendlich.
pub(crate) fn distance(probe: Option<DVec3>, hint: DVec3) -> f64 {
    probe.map_or(f64::INFINITY, |p| p.distance(hint))
}

/// Für jede Kante die Flächen, deren Schleifen sie benutzen, in der Reihenfolge
/// (Fläche aufsteigend, äußere vor inneren Schleifen, Halbkanten-Reihenfolge). Benutzt eine
/// Fläche die Kante zweimal (Naht), steht sie zweimal in der Liste.
pub(crate) fn edge_uses(solid: &Solid) -> EdgeUses {
    let mut uses: EdgeUses = BTreeMap::new();
    for (fid, face) in solid.faces.iter() {
        for lp in std::iter::once(&face.outer).chain(face.inner.iter()) {
            for he in &lp.half_edges {
                uses.entry(he.edge).or_default().push(fid);
            }
        }
    }
    uses
}

/// Die an `edge` angrenzende Fläche mit der Marke von `r` (Fläche 1 einer Fase, P4); `None`,
/// wenn keine angrenzende Fläche diese Marke trägt.
pub fn first_face(solid: &Solid, edge: Id<Edge>, r: &FaceRef) -> Option<Id<Face>> {
    let tag = r.tag();
    solid.edges.get(edge)?;
    edge_uses(solid)
        .get(&edge)?
        .iter()
        .copied()
        .find(|f| solid.faces.get(*f).and_then(|x| x.tag.as_ref()) == Some(&tag))
}

#[cfg(test)]
mod tests {
    use super::*;
    use planora_kernel::{AnalyticKernel, BoolOp, Kernel};
    use planora_math::DMat4;

    /// Platte 20 × 20 × 5 (Herkunft 1), deren Deckel eine Nut in zwei Stücke teilt.
    fn grooved_plate() -> Solid {
        let k = AnalyticKernel::default();
        let mut plate = k.make_box(DVec3::new(20.0, 20.0, 5.0)).unwrap();
        plate.assign_origin(1);
        let at = DMat4::from_translation(DVec3::new(8.0, -5.0, 3.0));
        let groove = k.make_box(DVec3::new(4.0, 30.0, 2.0)).unwrap();
        let mut groove = k.transform(&groove, &at).unwrap();
        groove.assign_origin(2);
        k.boolean(&plate, &groove, BoolOp::Difference).unwrap()
    }

    /// `find_face` findet dieselbe Fläche wie `resolve_face`: bei einer, bei mehreren (im selben
    /// und in verschiedenen Körpern) und meldet bei keiner denselben Fehler.
    #[test]
    fn find_face_agrees_with_resolve_face() {
        let tol = Tolerance::default();
        let (a, k) = (grooved_plate(), AnalyticKernel::default());
        let far = DMat4::from_translation(DVec3::new(100.0, 0.0, 0.0));
        let b = k.transform(&a, &far).unwrap();
        let solids = [&a, &b];
        let mut several = 0;
        for (body, s) in solids.iter().enumerate() {
            for (id, _) in s.faces.iter() {
                let r = FaceRef::from_face(s, id, &tol).unwrap();
                for of in [&solids[..], &solids[body..=body]] {
                    let want = resolve_face(of, &r, &tol).unwrap();
                    let got = find_face(of, &r, &tol).unwrap();
                    assert_eq!((got.body, got.face), (want.body, want.face), "{r:?}");
                    several += usize::from(s.faces_with_tag(&r.tag()).len() > 1);
                }
            }
        }
        assert!(several > 0, "der geteilte Deckel fehlt");
        let gone = FaceRef {
            origin: 9,
            role: "Deckel".into(),
            hint: DVec3::ZERO,
        };
        assert!(matches!(
            find_face(&solids, &gone, &tol),
            Err(FeatureError::FaceNotFound { origin: 9, .. })
        ));
    }
}
