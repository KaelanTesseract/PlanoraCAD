//! Linie jedes einzelnen Körpers durch die Zeitleiste (TP 9): was aus ihm wird
//! ([`BodyEnds::end`]) und woraus er entstanden ist ([`Document::body_chain`]). Ein Schritt kann
//! mehrere Körper haben, die danach getrennte Wege gehen; darum zählt hier der Körper, nicht der
//! Schritt.

use std::collections::{HashMap, HashSet};

use crate::model::{BodyRef, Document, Feature, FeatureId, FeatureKind, FeatureStatus};
use crate::timeline::{produces_body, weak_before};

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

/// Zahl der Körper, die der Schritt hat oder nach seiner Art hätte (ohne Ergebnis); mindestens 1.
fn body_count(f: &Feature) -> usize {
    let planned = match &f.kind {
        FeatureKind::MoveBodies(m) => m.bodies.len(),
        FeatureKind::CopyBodies(c) => c.items.len(),
        _ => 1,
    };
    f.result.as_ref().map_or(0, |r| r.bodies.len()).max(planned)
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
        let open = self
            .features
            .iter()
            .filter(|f| produces_body(&f.kind))
            .flat_map(|f| {
                (0..body_count(f)).map(|index| BodyRef {
                    feature: f.id,
                    index,
                })
            })
            .filter(|r| !consumed.contains(r))
            .collect();
        BodyEnds { next, open }
    }

    /// Das Ergebnis von `f`, das den verbrauchten Körper `r` fortführt.
    fn carried_into(&self, f: &Feature, r: BodyRef) -> BodyRef {
        let index = match (&f.kind, &f.result) {
            (FeatureKind::MoveBodies(m), _) => m.bodies.iter().position(|b| *b == r),
            // Aufgenommene Körper (nicht beteiligt) stecken im ersten Ergebnis.
            (k, Some(res)) if k.combines_bodies() => res.participants.iter().position(|b| *b == r),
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
        let own = (0..if produces_body(&f.kind) {
            body_count(f)
        } else {
            0
        })
            .map(|index| ends.end(BodyRef { feature: id, index }))
            .find(|r| ends.open.contains(r));
        own.or_else(|| self.ends_of_step(id).first().copied())
    }

    /// Alle offenen Enden, in deren [`Document::body_chain`] der Schritt `id` liegt: jeder Körper,
    /// zu dem er beiträgt, auch Kopien davon. Ein Durchlauf vorwärts statt einer Kette je Körper
    /// (Kontextmenüs fragen das je Bild).
    pub fn ends_of_step(&self, id: FeatureId) -> Vec<BodyRef> {
        let Some(start) = self.index_of(id) else {
            return Vec::new();
        };
        let pos = self.position_map();
        // Erreichte Schritte und Körper (als `chain_key`).
        let mut steps = HashSet::from([id]);
        let mut bodies: HashSet<BodyRef> = HashSet::new();
        for (idx, f) in self.features.iter().enumerate().skip(start) {
            let own = |index| BodyRef {
                feature: f.id,
                index,
            };
            let hit = |r: &BodyRef| bodies.contains(&self.chain_key(*r));
            let reached: Vec<BodyRef> = match &f.kind {
                FeatureKind::MoveBodies(m) => {
                    let all =
                        f.id == id || m.motion.dependencies().iter().any(|d| steps.contains(d));
                    let hits = m.bodies.iter().enumerate();
                    hits.filter(|(_, b)| all || hit(b))
                        .map(|(i, _)| own(i))
                        .collect()
                }
                FeatureKind::CopyBodies(c) => {
                    let hits = c.bodies().enumerate();
                    hits.filter(|(_, b)| f.id == id || hit(b))
                        .map(|(i, _)| own(i))
                        .collect()
                }
                kind => {
                    let used = self.consumed_by(f.id);
                    let by_body = |d: &FeatureId| used.iter().any(|b| b.feature == *d);
                    let whole = |d: &FeatureId| !by_body(d) && steps.contains(d);
                    let any = f.id == id
                        || used.iter().any(hit)
                        || kind.dependencies().iter().any(whole)
                        || weak_before(kind, idx, &pos)
                            .into_iter()
                            .any(|d| steps.contains(&d));
                    if any { vec![own(0)] } else { Vec::new() }
                }
            };
            if !reached.is_empty() {
                steps.insert(f.id);
                bodies.extend(reached);
            }
        }
        let ends = self.body_ends();
        let open = ends.open.iter().copied();
        open.filter(|r| bodies.contains(&self.chain_key(*r)))
            .collect()
    }

    /// Wie [`Document::chain`] für den einen Körper `r`: Bei „Verschieben“ und „Kopieren“ mit
    /// mehreren Körpern zählt nur der Körper, zu dem `r` gehört.
    pub fn body_chain(&self, r: BodyRef) -> Vec<FeatureId> {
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
                    whole.extend(m.motion.dependencies());
                    m.bodies.clone()
                }
                FeatureKind::CopyBodies(c) => c.bodies().collect(),
                kind => {
                    let used = self.consumed_by(f.id);
                    let by_body = |d: &FeatureId| used.iter().any(|b| b.feature == *d);
                    whole.extend(kind.dependencies().into_iter().filter(|d| !by_body(d)));
                    whole.extend(weak_before(kind, idx, &pos));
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

    /// Körper mit gleichem Schlüssel haben dieselbe [`Document::body_chain`]: Nur bei
    /// „Verschieben“ und „Kopieren“ hängt sie vom Platz im Schritt ab.
    pub fn chain_key(&self, r: BodyRef) -> BodyRef {
        let by_body = self.feature(r.feature).is_some_and(|f| {
            matches!(
                f.kind,
                FeatureKind::MoveBodies(_) | FeatureKind::CopyBodies(_)
            )
        });
        BodyRef {
            feature: r.feature,
            index: if by_body { r.index } else { 0 },
        }
    }
}
