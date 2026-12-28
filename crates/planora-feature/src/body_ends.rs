//! Linie jedes einzelnen Körpers durch die Zeitleiste (TP 9): was aus ihm wird
//! ([`BodyEnds::end`]) und woraus er entstanden ist ([`Document::body_chain`]). Ein Schritt kann
//! mehrere Körper haben, die danach getrennte Wege gehen; darum zählt hier der Körper, nicht der
//! Schritt.

use std::collections::{HashMap, HashSet};

use crate::face_refs::for_each_face_ref;
use crate::model::{
    BodyRef, CopySource, Document, Feature, FeatureId, FeatureKind, FeatureStatus, VertexRef,
};
use crate::pattern::{copy_names, placed_parts};
use crate::planes::AxisRef;
use crate::refs::FaceRef;
use crate::split::{SplitBodySpec, SplitFaceSpec};
use crate::spun_profile::{SpunAxis, SpunSelection};
use crate::surface_project::{CurveSource, FaceTarget, IntersectTarget};
use crate::timeline::{produces_body, weak_before};
use planora_kernel::Solid;

/// Die Nachfolger aller Körper und die Körper am Ende ihrer Linie, einmal je Dokumentstand
/// berechnet ([`Document::body_ends`]).
#[derive(Clone, Debug, Default)]
pub struct BodyEnds {
    /// Verbrauchter Körper → der Körper, der ihn fortführt.
    next: HashMap<BodyRef, BodyRef>,
    open: Vec<BodyRef>,
}

impl BodyEnds {
    /// Die Körper, die kein Schritt verbraucht, in Listenordnung. Hängt von den Arten ab, nicht
    /// vom Status (siehe [`Document::body_tips`]); ein unterdrückter Schritt behält seine Körper.
    pub fn open(&self) -> &[BodyRef] {
        &self.open
    }

    /// Der Körper, in den `r` am Ende mündet; ohne späteren Schritt `r` selbst. Eine Kopie führt
    /// ihr Original nicht fort.
    pub fn end(&self, mut r: BodyRef) -> BodyRef {
        // Ein Nachfolger steht später in der Liste: Der Weg ist höchstens so lang wie die Karte.
        for _ in 0..self.next.len() {
            match self.next.get(&r) {
                Some(n) => r = *n,
                None => break,
            }
        }
        r
    }
}

/// Bei Schritten mit einem Ergebnis je Körper: die Körper in der Ordnung der Ergebnisse. Ein
/// abgetrenntes Stück (Schale, geänderte Flächen, Teilen) steht dahinter.
fn bodies_by_place(kind: &FeatureKind) -> Option<Vec<BodyRef>> {
    match kind {
        FeatureKind::MoveBodies(m) => Some(m.bodies.clone()),
        FeatureKind::ScaleBodies(s) => Some(s.bodies.clone()),
        FeatureKind::CopyBodies(c) => Some(c.bodies().collect()),
        FeatureKind::Shell(_)
        | FeatureKind::OffsetFaces(_)
        | FeatureKind::MoveFaces(_)
        | FeatureKind::ReplaceFaces(_)
        | FeatureKind::Taper(_)
        | FeatureKind::Thread(_)
        | FeatureKind::SplitBody(_)
        | FeatureKind::SplitFace(_)
        | FeatureKind::SilhouetteSplit(_) => Some(kind.consumed_bodies()),
        _ => None,
    }
}

/// Zahl der Körper, die der Schritt hat oder nach seiner Art hätte (ohne Ergebnis); mindestens 1.
/// Nur eine Anordnung kann gelingen und keinen eigenen Körper haben: Es bleibt das Original.
fn body_count(f: &Feature) -> usize {
    if let (Some(_), Some(r)) = (copy_names(&f.kind), &f.result) {
        return r.bodies.len();
    }
    let planned = bodies_by_place(&f.kind).map_or(1, |b| b.len());
    f.result.as_ref().map_or(0, |r| r.bodies.len()).max(planned)
}

/// Die eigenen Körper des Schritts, auch die geplanten ohne Ergebnis; leer, wenn seine Art keine
/// Körper erzeugt. Ein Netz aus einem Plug-in zählt mit: kein Kernel-Körper, aber ein sichtbarer
/// ([`Document::visible_meshes`]).
fn own_bodies(f: &Feature) -> impl Iterator<Item = BodyRef> + use<> {
    let count = if produces_body(&f.kind) || f.kind.mesh_ref().is_some() {
        body_count(f)
    } else {
        0
    };
    let feature = f.id;
    (0..count).map(move |index| BodyRef { feature, index })
}

impl Document {
    /// Nachfolger und Enden aller Körper. „Entfernen“ führt keinen Körper fort und verbraucht ihn
    /// nur, wenn es wirkt (vor dem Marker, ohne Fehler). Verbrauchen zwei Schritte denselben
    /// Körper, gilt der erste nicht unterdrückte.
    pub fn body_ends(&self) -> BodyEnds {
        let mut next = HashMap::new();
        let mut consumed: HashSet<BodyRef> = HashSet::new();
        for suppressed in [false, true] {
            let steps = self.features.iter().enumerate();
            for (idx, f) in steps.filter(|(_, f)| f.suppressed == suppressed) {
                let used = self.consumed_by(f.id);
                if matches!(f.kind, FeatureKind::RemoveBody { .. }) {
                    if idx < self.marker && f.status == FeatureStatus::Ok {
                        consumed.extend(used);
                    }
                    continue;
                }
                for r in used {
                    consumed.insert(r);
                    next.entry(r).or_insert_with(|| self.carried_into(f, r));
                }
            }
        }
        let open = self.bodies_except(&consumed);
        BodyEnds { next, open }
    }

    /// Alle Körper (auch unterdrückter Schritte), die kein wirksamer Schritt verbraucht, wenn der
    /// Marker auf `marker` steht: Unterdrückte Schritte und solche dahinter verbrauchen nichts,
    /// ebenso solche ohne Ergebnis. Hinter dem Marker behält ein Schritt sein letztes Ergebnis; hat
    /// er keines, ist er zuletzt gescheitert oder noch nie gerechnet.
    pub fn open_bodies_at(&self, marker: usize) -> Vec<BodyRef> {
        let steps = self.features.iter().take(marker);
        let consumed = steps
            .filter(|f| !f.suppressed && f.result.is_some())
            .flat_map(|f| self.consumed_by(f.id))
            .collect();
        self.bodies_except(&consumed)
    }

    /// Die Körper aller Schritte ohne die in `consumed`.
    fn bodies_except(&self, consumed: &HashSet<BodyRef>) -> Vec<BodyRef> {
        self.features
            .iter()
            .filter(|f| produces_body(&f.kind))
            .flat_map(|f| {
                (0..body_count(f)).map(|index| BodyRef {
                    feature: f.id,
                    index,
                })
            })
            .filter(|r| !consumed.contains(r))
            .collect()
    }

    /// Das Ergebnis von `f`, das den verbrauchten Körper `r` fortführt.
    fn carried_into(&self, f: &Feature, r: BodyRef) -> BodyRef {
        let index = match (bodies_by_place(&f.kind), &f.result) {
            (Some(bodies), _) => bodies.iter().position(|b| *b == r),
            // Aufgenommene Körper (nicht beteiligt) stecken in der Vereinigung.
            (None, Some(res)) if f.kind.combines_bodies() => {
                let place = res.participants.iter().position(|b| *b == r);
                place.or_else(|| res.heir_of(r))
            }
            _ => None,
        };
        BodyRef {
            feature: f.id,
            index: index.unwrap_or(0),
        }
    }

    /// Der Körper am Ende der Linie, zu der der Schritt `id` gehört: der erste seiner Körper, der
    /// noch weitergeht, sonst das erste Ende, in dessen Kette `id` liegt.
    pub fn end_of_step(&self, id: FeatureId) -> Option<BodyRef> {
        let f = self.feature(id)?;
        let ends = self.body_ends();
        let own = own_bodies(f)
            .map(|r| ends.end(r))
            .find(|r| ends.open.contains(r));
        own.or_else(|| {
            let mut seen = HashSet::new();
            ends.open
                .iter()
                .copied()
                .filter(|r| seen.insert(self.chain_key(*r)))
                .find(|r| self.body_chain(*r).contains(&id))
        })
    }

    /// Die Enden der eigenen Körper des Schritts `id`, jedes einmal. Kopien davon und Körper, die
    /// nur darauf aufbauen (Skizze auf einer Fläche, Projektion), gehören nicht dazu. Leer für
    /// Schritte ohne eigene Körper (Skizze, BKS, „Entfernen“).
    pub fn ends_of_step(&self, id: FeatureId) -> Vec<BodyRef> {
        let Some(f) = self.feature(id) else {
            return Vec::new();
        };
        let ends = self.body_ends();
        let mut seen = HashSet::new();
        own_bodies(f)
            .map(|r| ends.end(r))
            .filter(|r| seen.insert(*r))
            .collect()
    }

    /// Wie [`Document::chain`] für den einen Körper `r`: Bei „Verschieben“, „Maßstab“ und
    /// „Kopieren“ mit mehreren Körpern zählt nur der Körper, zu dem `r` gehört.
    pub fn body_chain(&self, r: BodyRef) -> Vec<FeatureId> {
        self.chain_of(r, true)
    }

    /// Wie [`Document::body_chain`] ohne die Schritte, die ein bewegter oder skalierter Körper nur
    /// für seine Lage braucht („Nach“, „Achse“, „Punkt“ an einem anderen Körper): Sie machen den
    /// anderen Körper nicht zu seinem Ursprung (Farbe, Platz im Baum).
    pub fn body_origin_chain(&self, r: BodyRef) -> Vec<FeatureId> {
        self.chain_of(r, false)
    }

    /// Schritte, die `kind` neben den Körpern `moved` braucht. Eine Stelle an einem bewegten Körper
    /// selbst zählt nicht: Ihr Schritt kann mehrere Körper haben (Kopien), und zur Kette gehört nur
    /// der eigene.
    fn placement_steps(
        &self,
        kind: &FeatureKind,
        steps: Vec<FeatureId>,
        moved: &[BodyRef],
    ) -> Vec<FeatureId> {
        if steps.is_empty() || moved.is_empty() {
            return steps;
        }
        let solids: Vec<&Solid> = moved.iter().filter_map(|b| self.body(*b)).collect();
        let (mut own, mut foreign) = (HashSet::new(), HashSet::new());
        for_each_face_ref(&mut kind.clone(), &mut |r| {
            let tag = r.tag();
            let here = |s: &&Solid| s.faces.iter().any(|(_, f)| f.tag.as_ref() == Some(&tag));
            if solids.iter().any(here) {
                own.insert(FeatureId(r.origin));
            } else {
                foreign.insert(FeatureId(r.origin));
            }
        });
        let only_own = |id: &FeatureId| own.contains(id) && !foreign.contains(id);
        steps.into_iter().filter(|id| !only_own(id)).collect()
    }

    /// Nimmt die Schritte mit mehreren Körpern aus `steps`, bei denen feststeht, welche davon
    /// `kind` meint, und liefert diese Körper. Flächen und Kanten führen zu einer Kopie, ein
    /// Drehprofil nennt seine Körper selbst.
    fn take_copies(&self, kind: &FeatureKind, steps: &mut Vec<FeatureId>) -> Vec<BodyRef> {
        let copies = |id: FeatureId| match self.feature(id).map(|f| &f.kind) {
            Some(FeatureKind::CopyBodies(c)) => c.items.len(),
            Some(k) if copy_names(k).is_some() => self.feature(id).map_or(0, body_count),
            _ => 0,
        };
        let by_place = |id: &FeatureId| {
            self.feature(*id).is_some_and(|f| {
                bodies_by_place(&f.kind).is_some() || copy_names(&f.kind).is_some()
            })
        };
        if !steps.iter().any(by_place) {
            return Vec::new();
        }
        let mut found = Vec::new();
        let mut lost = HashSet::new();
        let mut take = |r: &FaceRef| {
            let (tag, feature) = (r.tag(), FeatureId(r.origin));
            let mut all = (0..copies(feature)).map(|index| BodyRef { feature, index });
            let here = |s: &Solid| s.faces.iter().any(|(_, f)| f.tag.as_ref() == Some(&tag));
            match all.find(|b| self.body(*b).is_some_and(here)) {
                Some(b) => found.push(b),
                None => {
                    lost.insert(feature);
                }
            }
        };
        for_each_face_ref(&mut kind.clone(), &mut |r| take(r));
        let mut bodies = Vec::new();
        if let FeatureKind::Sketch(s) = kind {
            for c in &s.copies {
                bodies.extend(curve_refs(&c.source, &mut take));
            }
        }
        found.extend(bodies);
        found.retain(|b| !lost.contains(&b.feature));
        steps.retain(|id| !found.iter().any(|b| b.feature == *id));
        found
    }

    /// Wo der Körper `r` entstanden ist, für eine feste Reihenfolge: Schritt und Platz darin.
    /// Folgt [`Document::body_key`]; ein abgetrenntes Stück zählt nach seinem Platz, nicht nach
    /// seiner Kennung. Hat ein Schritt kein Ergebnis (Grundkörper unterdrückt), führt seine feste
    /// Körperliste weiter, bei „Automatisch“ endet der Weg an ihm.
    pub fn body_birthplace(&self, mut r: BodyRef) -> BodyRef {
        for _ in 0..self.features().len() {
            let key = self.body_key(r);
            r = BodyRef {
                feature: FeatureId(key.feature),
                index: key.index as usize,
            };
            let Some(f) = self.feature(r.feature) else {
                break;
            };
            if let Some(res) = &f.result {
                if let Some(n) = res.piece_keys.iter().position(|k| *k == key) {
                    r.index = res.participants.len() + n;
                }
                break;
            }
            if !f.kind.combines_bodies() {
                break;
            }
            match self.consumed_by(r.feature).get(r.index) {
                Some(b) => r = *b,
                None => break,
            }
        }
        r
    }

    /// `placement`: auch Schritte, die nur die Lage bestimmen.
    fn chain_of(&self, r: BodyRef, placement: bool) -> Vec<FeatureId> {
        let Some(end) = self.index_of(r.feature) else {
            return Vec::new();
        };
        let pos = self.position_map();
        let mut bodies = HashSet::from([r]);
        // Schritte, von denen nicht nur ein bestimmter Körper gebraucht wird.
        let mut whole: HashSet<FeatureId> = HashSet::new();
        let mut chain = Vec::new();
        // Verweise zeigen nur nach vorn: ein Durchlauf rückwärts reicht.
        for (idx, f) in self.features[..=end].iter().enumerate().rev() {
            let all = whole.contains(&f.id);
            if !all && !bodies.iter().any(|b| b.feature == f.id) {
                continue;
            }
            chain.push(f.id);
            let wanted: Vec<BodyRef> = match &f.kind {
                FeatureKind::MoveBodies(m) => {
                    if placement {
                        let steps = m.motion.dependencies();
                        whole.extend(self.placement_steps(&f.kind, steps, &m.bodies));
                    }
                    m.bodies.clone()
                }
                FeatureKind::ScaleBodies(s) => {
                    if placement {
                        let steps = s.point_dependencies();
                        whole.extend(self.placement_steps(&f.kind, steps, &s.bodies));
                    }
                    s.bodies.clone()
                }
                FeatureKind::CopyBodies(c) => c.bodies().collect(),
                // Jeder Körper stammt von genau einem Original; ist es nicht bekannt, zählen alle.
                kind if let Some((objects, place)) = placed_parts(kind) => {
                    let changed = self.consumed_by(f.id);
                    let objects = if objects.is_empty() {
                        &changed
                    } else {
                        objects
                    };
                    let own = bodies.iter().filter(|b| b.feature == f.id);
                    let from: Option<Vec<_>> = own.map(|b| self.placed_from(*b)).collect();
                    let used = from.filter(|_| !all).unwrap_or_else(|| objects.to_vec());
                    if placement {
                        whole.extend(self.placement_steps(kind, place, &used));
                    }
                    bodies.extend(used);
                    continue;
                }
                // Die gewählten Flächen liegen am Körper selbst. Bei einem abgetrennten Stück
                // steht nicht fest, von welchem Körper es stammt: Dann zählen alle.
                kind @ (FeatureKind::Shell(_)
                | FeatureKind::OffsetFaces(_)
                | FeatureKind::MoveFaces(_)
                | FeatureKind::ReplaceFaces(_)
                | FeatureKind::Taper(_)
                | FeatureKind::Thread(_)
                | FeatureKind::SplitBody(_)
                | FeatureKind::SplitFace(_)
                | FeatureKind::SilhouetteSplit(_))
                    if !bodies
                        .iter()
                        .any(|b| b.feature == f.id && b.index >= kind.consumed_bodies().len()) =>
                {
                    let used = kind.consumed_bodies();
                    // Kanten und Punkte der Bewegung können an anderen Körpern liegen.
                    if let FeatureKind::MoveFaces(s) = kind {
                        whole.extend(self.placement_steps(kind, s.motion.dependencies(), &used));
                    }
                    // Das Ziel bestimmt die Form mit, auch wenn es an einem anderen Körper liegt.
                    if let FeatureKind::ReplaceFaces(s) = kind {
                        whole.extend(self.placement_steps(kind, s.target_dependencies(), &used));
                    }
                    // Ebenso die Werkzeuge und die Richtung einer Teilung.
                    let tools = crate::split::tool_dependencies(kind);
                    whole.extend(self.placement_steps(kind, tools, &used));
                    if let FeatureKind::SplitBody(SplitBodySpec { tools, .. })
                    | FeatureKind::SplitFace(SplitFaceSpec { tools, .. }) = kind
                    {
                        bodies.extend(crate::split::tool_bodies(tools));
                    }
                    used
                }
                kind => {
                    let used = self.consumed_by(f.id);
                    let by_body = |d: &FeatureId| used.iter().any(|b| b.feature == *d);
                    // Die gewählten Kanten und Flächen liegen am eigenen Körper; hinter einer Kopie
                    // nennen sie den Kopierschritt mit allen seinen Körpern.
                    let mut steps = kind.dependencies();
                    steps.retain(|d| !by_body(d));
                    steps.extend(weak_before(kind, idx, &pos));
                    // Eine Skizze oder Ebene auf einer Kopie braucht nur diese Kopie, auch für
                    // ihre Projektionen.
                    if !produces_body(kind) {
                        bodies.extend(self.take_copies(kind, &mut steps));
                    }
                    whole.extend(self.placement_steps(kind, steps, &used));
                    bodies.extend(used);
                    continue;
                }
            };
            for (index, body) in wanted.into_iter().enumerate() {
                let own = BodyRef {
                    feature: f.id,
                    index,
                };
                if all || bodies.contains(&own) {
                    bodies.insert(body);
                }
            }
        }
        chain.reverse();
        chain
    }

    /// Körper mit gleichem Schlüssel haben dieselbe [`Document::body_chain`]: Nur bei Schritten
    /// mit einem Ergebnis je Körper ([`bodies_by_place`]) und bei Kopien ([`copy_names`]) hängt sie vom Platz im Schritt ab.
    pub fn chain_key(&self, r: BodyRef) -> BodyRef {
        let by_body = self
            .feature(r.feature)
            .is_some_and(|f| bodies_by_place(&f.kind).is_some() || copy_names(&f.kind).is_some());
        BodyRef {
            feature: r.feature,
            index: if by_body { r.index } else { 0 },
        }
    }
}

/// Flächenbezüge der abgeleiteten Kurven, die [`for_each_face_ref`] nicht aufzählt („Auf Fläche
/// projizieren“, Schnittkurve, Drehprofil): Ruft `f` für jeden auf und liefert die Körper, die der
/// Bezug ganz nennt.
fn curve_refs(source: &CopySource, f: &mut dyn FnMut(&FaceRef)) -> Vec<BodyRef> {
    let (mut curves, mut bodies): (&[CurveSource], _) = (&[], Vec::new());
    match source {
        CopySource::OnSurface(p) => {
            curves = &p.sources;
            for t in &p.faces {
                if let FaceTarget::Face(r) = t {
                    f(r);
                }
            }
        }
        CopySource::Intersection(p) => {
            curves = &p.curves;
            for t in &p.targets {
                if let IntersectTarget::Face(r) = t {
                    f(r);
                }
            }
        }
        CopySource::SpunProfile(p) => {
            match &p.selection {
                SpunSelection::Bodies(list) => bodies.clone_from(list),
                SpunSelection::Elements(items) => curves = items,
            }
            if let SpunAxis::Ref(AxisRef::Edge(e)) = &p.axis {
                f(&e.a);
                f(&e.b);
            }
        }
        _ => {}
    }
    for c in curves {
        if let CurveSource::Edge(e) | CurveSource::Vertex(VertexRef { edge: e, .. }) = c {
            f(&e.a);
            f(&e.b);
        }
    }
    bodies
}
