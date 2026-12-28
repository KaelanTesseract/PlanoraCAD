//! Zeitleiste: Körperspitzen, Ketten und die Frage, ob ein Schritt vor dem Marker steht.
//! Es gibt nur den einen Marker; aktiv ist ein Schritt vor ihm. Dazu das Umordnen
//! ([`Document::check_move`], [`Document::move_steps`], Spec Zeitleiste wie Fusion §4.4, §5.4).

use crate::error::FeatureError;
use crate::face_edit::{OffsetFacesSpec, ReplaceFacesSpec};
use crate::face_move::MoveFacesSpec;
use crate::model::{BodyRef, Document, FeatureId, FeatureKind, FeatureStatus};
use crate::recompute::RecomputeReport;
use crate::taper::TaperSpec;
use crate::timeline_groups::{TimelineGroupId, TimelineGroups};
use planora_i18n::tr;
use planora_kernel::BoolOp;
use std::collections::{BTreeSet, HashMap, HashSet};

/// Wohin die gezogenen Schritte kommen: vor einen Schritt oder ans Ende der Zeitleiste.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DropTarget {
    Before(FeatureId),
    End,
}

/// In welche Gruppe die gezogenen Schritte kommen. `Into(g)`: Die Schritte werden Mitglieder
/// von `g`; das Ziel muss in der Klammer oder an ihrem Innenrand liegen. `Outside`: Die Schritte
/// verlassen ihre Gruppe. Ganze Gruppen (alle Mitglieder gewählt) wandern in beiden Fällen
/// unverändert mit; eine andere ganze Gruppe in `g` ist verschachtelt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DropGroup {
    Outside,
    Into(TimelineGroupId),
}

/// Warum ein Umordnen nicht geht ([`Document::check_move`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MoveRefusal {
    /// Der Marker steht nicht am Ende (Spec §4.4: kein automatischer Sprung).
    MarkerNotAtEnd,
    /// Leere, doppelte oder unbekannte Schritte, unbekanntes Ziel, unbekannte Gruppe oder ein
    /// Ziel, das eine Gruppe zerrisse (in eine Gruppe außerhalb ihrer Klammer, außen mitten in
    /// eine Klammer).
    Unknown,
    /// Das Ziel liegt in der eigenen Auswahl.
    TargetInSelection,
    /// Ein gezogener Schritt käme hinter einen seiner Eltern nicht mehr: `step` braucht `parent`
    /// davor.
    ParentAfter { step: FeatureId, parent: FeatureId },
    /// Ein anderer Schritt verlöre seinen Elternteil: `child` braucht `step` davor.
    ChildBefore { step: FeatureId, child: FeatureId },
    /// `reader` liest einen Körper, den `consumer` verbraucht, und stünde dahinter.
    BodyConsumed {
        reader: FeatureId,
        consumer: FeatureId,
    },
    /// Eine ganze Gruppe in eine Gruppe.
    NestedGroup,
    /// Reihenfolge und Gruppen blieben gleich: kein Fehler, aber auch kein Rückgängig-Schritt.
    /// (Gleiche Reihenfolge mit anderen Gruppen, etwa ein Randmitglied an derselben Stelle aus
    /// der Klammer gezogen, ist kein `NoChange`, sondern eine reine Gruppenänderung.)
    NoChange,
}

impl MoveRefusal {
    /// Meldung für Tooltip und Statuszeile, mit den Namen der Schritte aus `doc`.
    pub fn message(&self, doc: &Document) -> String {
        self.message_with(|id| {
            doc.feature(id)
                .map_or_else(|| format!("#{}", id.0), |f| f.name.clone())
        })
    }

    /// Wie [`MoveRefusal::message`], die Namen liefert `name`. `NoChange` ist kein Fehler und
    /// hat keine Meldung (leer).
    pub(crate) fn message_with(&self, name: impl Fn(FeatureId) -> String) -> String {
        match self {
            MoveRefusal::MarkerNotAtEnd => tr!("history-move-needs-end"),
            MoveRefusal::Unknown => tr!("timeline-refuse-unknown"),
            MoveRefusal::TargetInSelection => tr!("timeline-refuse-target"),
            MoveRefusal::ParentAfter { step, parent } => tr!(
                "timeline-refuse-parent",
                step = name(*step),
                parent = name(*parent)
            ),
            MoveRefusal::ChildBefore { step, child } => tr!(
                "timeline-refuse-child",
                child = name(*child),
                step = name(*step)
            ),
            MoveRefusal::BodyConsumed { reader, consumer } => tr!(
                "timeline-refuse-body",
                reader = name(*reader),
                consumer = name(*consumer)
            ),
            MoveRefusal::NestedGroup => tr!("timeline-refuse-nested"),
            MoveRefusal::NoChange => String::new(),
        }
    }
}

/// Ein Verstoß einer Reihenfolge gegen die Regeln 1–3 (Spec §4.4).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Violation {
    /// `parent` steht nicht vor `step`.
    Parent { step: FeatureId, parent: FeatureId },
    /// `consumer` verbraucht einen Körper, den `reader` liest, und steht vor ihm.
    Body {
        reader: FeatureId,
        consumer: FeatureId,
    },
}

/// Was die Regeln über die heutige Reihenfolge wissen müssen (einmal gebaut, dann für die heutige
/// und die neue Reihenfolge benutzt).
struct OrderFacts {
    /// Eltern je Schritt: harte Bezüge immer, schwache und lose nur, wenn heute intakt.
    parents: Vec<(FeatureId, Vec<FeatureId>)>,
    /// Gelesene Körperstände je Leser.
    reads: Vec<(FeatureId, Vec<BodyRef>)>,
    /// Wer welchen Stand verbraucht.
    consumers: HashMap<BodyRef, Vec<FeatureId>>,
}

/// Die einmal gebauten Fakten einer Prüfung ([`Document::move_check`]): Eltern, gelesene Stände
/// und die Verstöße der heutigen Reihenfolge. Spart beim Ziehen die Neuberechnung je Lücke.
pub struct MoveCheck {
    facts: OrderFacts,
    before: BTreeSet<Violation>,
}

impl MoveCheck {
    /// Wie [`Document::check_move`], mit den gemerkten Fakten. `doc` muss das Dokument sein, aus
    /// dem [`Document::move_check`] kam, und darf sich seither nicht geändert haben.
    pub fn check(
        &self,
        doc: &Document,
        ids: &[FeatureId],
        to: DropTarget,
        group: DropGroup,
    ) -> Result<(), MoveRefusal> {
        doc.move_candidate(Some(self), ids, to, group).map(|_| ())
    }
}

/// Erzeugt die Art einen Körper (Skizzen und Konstruktionsebenen nicht)?
pub(crate) fn produces_body(kind: &FeatureKind) -> bool {
    // Leinwände (Skizzen 9) sind nur Zeichenhilfe und erzeugen keinen Körper; ein Plug-in-Körper
    // aus einem Netz ebenso wenig (kein Kernel-Körper).
    match kind {
        FeatureKind::PluginBody(b) => {
            !matches!(b.recipe, crate::plugin_bodies::PluginRecipe::Mesh { .. })
        }
        _ => !matches!(
            kind,
            FeatureKind::Sketch(_)
                | FeatureKind::Plane(_)
                | FeatureKind::Axis(_)
                | FeatureKind::Point(_)
                | FeatureKind::Ucs(_)
                | FeatureKind::Canvas(_)
                | FeatureKind::RemoveBody { .. }
        ),
    }
}

impl Document {
    /// Schritte, die einen Körper erzeugen und von keinem späteren Schritt verbraucht werden
    /// (Vereinigen, Verschieben, Verrunden, Extrusion mit Operation), in Listenordnung. Hängt von
    /// den Arten ab, nicht vom Status: Ein zurückgesetzter Körper behält seine Spitze (hinter dem
    /// Marker bleibt das Ergebnis). Ausnahme bewusst: Eine Extrusion mit `Auto` verbraucht nur,
    /// was ihre letzte gelungene Berechnung berührt hat ([`Document::consumed_by`]); nach einem
    /// Fehler oder beim Unterdrücken (kein Ergebnis) verbraucht sie nichts, die Körper davor
    /// sind dann wieder Spitzen, so wie sie auch sichtbar sind.
    ///
    /// „Entfernen“ verbraucht einen Körper, ohne selbst Spitze zu werden, und nur, wenn es wirkt.
    /// Gezählt wird je Körper ([`Document::body_ends`]): Ein Schritt mit mehreren Körpern bleibt
    /// Spitze, solange einer davon übrig ist. Eine Kopie oder ein Körper aus einer Skizze auf
    /// seiner Fläche führt ihn nicht fort.
    pub fn body_tips(&self) -> Vec<FeatureId> {
        let mut tips: Vec<FeatureId> = self.body_ends().open().iter().map(|r| r.feature).collect();
        // Die Körper eines Schritts stehen beieinander.
        tips.dedup();
        tips
    }

    /// `tip` und alles, wovon er (auch über Umwege) abhängt, in Listenordnung; Skizzen
    /// eingeschlossen. Schwache Bezüge zählen mit, soweit die Quelle existiert und vor dem
    /// Feature steht ([`Document::present_weak_dependencies`]). Für ein unbekanntes Feature eine
    /// leere Liste.
    pub fn chain(&self, tip: FeatureId) -> Vec<FeatureId> {
        let Some(end) = self.index_of(tip) else {
            return Vec::new();
        };
        let pos = self.position_map();
        // Verweise zeigen nur nach vorn: ein Durchlauf rückwärts reicht.
        let mut needed: HashSet<FeatureId> = HashSet::from([tip]);
        for (idx, f) in self.features[..=end].iter().enumerate().rev() {
            if needed.contains(&f.id) {
                needed.extend(f.kind.dependencies());
                needed.extend(weak_before(&f.kind, idx, &pos));
                // Verbrauchte Körper ohne gespeicherten Bezug (Extrusion mit `Auto`).
                needed.extend(self.consumed_by(f.id).into_iter().map(|r| r.feature));
            }
        }
        self.features[..=end]
            .iter()
            .filter(|f| needed.contains(&f.id))
            .map(|f| f.id)
            .collect()
    }

    /// Ist das Feature aktiv: vor dem Marker? Für ein unbekanntes Feature `false`.
    pub fn is_active(&self, id: FeatureId) -> bool {
        self.index_of(id.owner())
            .is_some_and(|idx| idx < self.marker)
    }

    /// Die schwachen Bezüge ([`FeatureKind::weak_dependencies`]) des Features an `idx`, deren
    /// Quelle existiert und vor `idx` steht; aufsteigend sortiert. Für eine Stelle außerhalb der
    /// Liste leer.
    pub fn present_weak_dependencies(&self, idx: usize) -> Vec<FeatureId> {
        let Some(f) = self.features.get(idx) else {
            return Vec::new();
        };
        f.kind
            .weak_dependencies()
            .into_iter()
            .filter(|id| self.index_of(*id).is_some_and(|i| i < idx))
            .collect()
    }

    /// Schreibt hinter `new_idx` jeden `BodyRef`, der einen von N verbrauchten Stand meint, auf
    /// den neuen Stand von N um; liefert die umgeschriebenen Features (je neue Version).
    ///
    /// N ist das Feature an `new_idx` (eben am Marker eingefügt, Spec §4.3). Neuer Stand ist bei
    /// Verschieben, Maßstab und Verrunden je Körper das Ergebnis, das ihn fortführt
    /// ([`FeatureKind::carried_body`]), sonst `BodyRef { feature: N, index: 0 }`: bei
    /// Vereinigen für das Ziel und – nur bei [`BoolOp::Union`] – für das Werkzeug; sonst ist das
    /// Werkzeug weg und Verbraucher dahinter werden rot wie in Fusion. Eine Kopie verbraucht
    /// nichts und bekommt darum nie einen Bezug ab. Umgeschrieben werden nur Verbraucher
    /// (Vereinigen, Verschieben, Maßstab, Verrunden) und Kopien; Leser (Skizze auf Fläche, Ebene an
    /// Körper, Leinwand auf Fläche, Kopierquellen) tragen `FaceRef`/`EdgeRef` mit `origin` und
    /// finden ihre Fläche über die sichtbaren Körper an ihrer Stelle, folgen also von selbst.
    pub(crate) fn rewire_consumers(&mut self, new_idx: usize) -> Vec<FeatureId> {
        let Some(new) = self.features.get(new_idx) else {
            return Vec::new();
        };
        let result = |index| BodyRef {
            feature: new.id,
            index,
        };
        // Alter Stand → neuer Stand.
        let map: HashMap<BodyRef, BodyRef> = match &new.kind {
            FeatureKind::Boolean { target, tool, op } => {
                if *op == BoolOp::Union {
                    HashMap::from([(*target, result(0)), (*tool, result(0))])
                } else {
                    HashMap::from([(*target, result(0))])
                }
            }
            kind => (0..kind.consumed_bodies().len())
                .filter_map(|i| Some((kind.carried_body(i)?, result(i))))
                .collect(),
        };
        if map.is_empty() {
            return Vec::new();
        }
        let mut changed = Vec::new();
        for idx in new_idx + 1..self.features.len() {
            let mut hit = false;
            for r in body_refs_mut(&mut self.features[idx].kind) {
                if let Some(new) = map.get(r) {
                    *r = *new;
                    hit = true;
                }
            }
            if hit {
                let v = self.bump();
                let f = &mut self.features[idx];
                f.version = v;
                changed.push(f.id);
            }
        }
        changed
    }

    /// Wie [`Document::rewire_consumers`] für die eben eingefügte oder bearbeitete Extrusion oder
    /// Drehung mit Operation an `at` (Spec TP 5c §6); erst nach ihrer Berechnung, denn erst dann
    /// steht fest, welche Körper beteiligt sind. Ist sie `Ok`, zeigt hinter `at` ein Bezug auf
    /// `participants[i]` danach auf `(N, i)` und einer auf einen beim Verbinden aufgegangenen
    /// Körper auf den Platz der Vereinigung. Ein weggeschnittener Körper (ohne Vereinigung) wird
    /// nicht umgehängt: Der spätere Bezug bleibt ein benannter Fehler, nie still ein anderer
    /// Körper. Die gemerkte Kennung des Bezugs (Spec §6.1) wandert mit oder entsteht hier: Wird
    /// der Körper wieder herausgenommen, findet der Bezug damit zu ihm zurück, auch aus einer
    /// Vereinigung ([`Document::follow_body_keys`]). Liefert die geänderten Features (je neue
    /// Version).
    pub(crate) fn rewire_combined_consumers(&mut self, at: usize) -> Vec<FeatureId> {
        let Some(new) = self.features.get(at) else {
            return Vec::new();
        };
        if !new.kind.combines_bodies() || new.status != FeatureStatus::Ok {
            return Vec::new();
        }
        let Some(res) = new.result.as_ref() else {
            return Vec::new();
        };
        // Alter Stand → neuer Stand.
        let mut map: Vec<(BodyRef, BodyRef)> = res
            .participants
            .iter()
            .enumerate()
            .map(|(index, p)| {
                (
                    *p,
                    BodyRef {
                        feature: new.id,
                        index,
                    },
                )
            })
            .collect();
        if let Some(joined) = res.joined {
            let into = BodyRef {
                feature: new.id,
                index: joined,
            };
            map.extend(res.absorbed.iter().map(|a| (*a, into)));
        }
        if map.is_empty() {
            return Vec::new();
        }
        let mut changed = Vec::new();
        for idx in at + 1..self.features.len() {
            let f = &self.features[idx];
            let mut refs = body_refs(&f.kind);
            let mut keys = crate::combine::keys_by_place(&refs, &f.body_keys);
            let mut hit = false;
            for (r, key) in refs.iter_mut().zip(&mut keys) {
                if let Some((_, to)) = map.iter().find(|(from, _)| from == r) {
                    key.get_or_insert_with(|| self.body_key(*r));
                    *r = *to;
                    hit = true;
                }
            }
            if hit {
                self.set_body_refs(idx, &refs, &keys);
                changed.push(self.features[idx].id);
            }
        }
        changed
    }

    /// Die Verstöße der Reihenfolge `order` gegen die Regeln 1–3 (Spec §4.4). Eltern und gelesene
    /// Körper stammen aus der heutigen Reihenfolge; Schritte, die in `order` fehlen, zählen nicht.
    /// Verbrauchte Körper einer Extrusion mit `Auto` zählen wie in [`Document::body_tips`] nur
    /// nach einer gelungenen Berechnung.
    pub fn order_violations(&self, order: &[FeatureId]) -> BTreeSet<Violation> {
        violations(&self.order_facts(), order)
    }

    /// Prüft, ohne etwas zu ändern, ob sich `ids` an `to` (in `group`) verschieben lassen (für die
    /// Rückmeldung beim Ziehen). Abgelehnt wird nur, wenn die neue Reihenfolge einen Verstoß hat,
    /// den es heute nicht gibt; die Ablehnung nennt den ersten neuen.
    pub fn check_move(
        &self,
        ids: &[FeatureId],
        to: DropTarget,
        group: DropGroup,
    ) -> Result<(), MoveRefusal> {
        self.move_candidate(None, ids, to, group).map(|_| ())
    }

    /// Die Fakten für viele Prüfungen derselben Reihenfolge (Ziehen in der Zeitleiste): einmal je
    /// Zug bauen, dann [`MoveCheck::check`] je Lücke. Gilt, solange sich das Dokument nicht ändert.
    pub fn move_check(&self) -> MoveCheck {
        let facts = self.order_facts();
        let today: Vec<FeatureId> = self.features.iter().map(|f| f.id).collect();
        let before = violations(&facts, &today);
        MoveCheck { facts, before }
    }

    /// Verschiebt `ids` zusammenhängend in ihrer bisherigen Reihenfolge an `to` und rechnet neu:
    /// ein Rückgängig-Schritt. Versionen bleiben, umgehängt wird nicht (`cache_key` merkt
    /// selbst, wo sich Eingänge ändern). Die Gruppen folgen ([`DropGroup`]); leere fallen weg.
    /// Abgelehnt: [`FeatureError::MoveRefused`] und nichts geändert. Gleiche Reihenfolge und
    /// gleiche Gruppen: `Ok` ohne Zähler und ohne Neuberechnung. Gleiche Reihenfolge, nur die
    /// Gruppen anders (ein Randmitglied aus der Klammer gezogen): nur die Gruppen, ohne
    /// Neuberechnung und ohne Modellzähler (Gruppen zählen nicht zum Modell).
    pub fn move_steps(
        &mut self,
        ids: &[FeatureId],
        to: DropTarget,
        group: DropGroup,
    ) -> Result<RecomputeReport, FeatureError> {
        let (order, groups) = match self.move_candidate(None, ids, to, group) {
            Ok(found) => found,
            Err(MoveRefusal::NoChange) => return Ok(RecomputeReport::default()),
            Err(r) => return Err(FeatureError::MoveRefused(r)),
        };
        let same_order = self.features.iter().map(|f| f.id).eq(order.iter().copied());
        self.timeline_groups = groups;
        if same_order {
            self.drawing_edits += 1;
            return Ok(RecomputeReport::default());
        }
        // An Ort und Stelle umstellen (die Liste bleibt dieselbe; Zwischenspeicher erkennen die
        // Änderung am Zähler).
        let at: HashMap<FeatureId, usize> =
            order.iter().enumerate().map(|(i, id)| (*id, i)).collect();
        self.features.sort_by_key(|f| at.get(&f.id).copied());
        self.edits += 1;
        Ok(self.recompute())
    }

    /// Die neue Reihenfolge und die neuen Gruppen, wenn das Verschieben erlaubt ist
    /// (Reihenfolge der Prüfungen nach Plan Task 8 und 10).
    fn move_candidate(
        &self,
        cached: Option<&MoveCheck>,
        ids: &[FeatureId],
        to: DropTarget,
        group: DropGroup,
    ) -> Result<(Vec<FeatureId>, TimelineGroups), MoveRefusal> {
        if self.marker != self.features.len() {
            return Err(MoveRefusal::MarkerNotAtEnd);
        }
        let selected: HashSet<FeatureId> = ids.iter().copied().collect();
        if ids.is_empty()
            || selected.len() != ids.len()
            || ids.iter().any(|id| self.index_of(*id).is_none())
        {
            return Err(MoveRefusal::Unknown);
        }
        if let DropTarget::Before(x) = to
            && self.index_of(x).is_none()
        {
            return Err(MoveRefusal::Unknown);
        }
        let into = match group {
            DropGroup::Into(g) if self.timeline_groups.group(g).is_none() => {
                return Err(MoveRefusal::Unknown);
            }
            DropGroup::Into(g) => Some(g),
            DropGroup::Outside => None,
        };
        let whole = |g: &crate::timeline_groups::TimelineGroup| {
            g.members.iter().all(|m| selected.contains(m))
        };
        // Ganze Gruppen (alle Mitglieder gewählt) bewegen sich als Einheit, wie in Fusion. Eine
        // andere ganze Gruppe in die Zielgruppe wäre verschachtelt; die Zielgruppe selbst ganz
        // gewählt heißt nur: sie wandert.
        let whole_groups: HashSet<TimelineGroupId> = self
            .timeline_groups
            .groups
            .iter()
            .filter(|g| whole(g))
            .map(|g| g.id)
            .collect();
        if let Some(g) = into
            && whole_groups.iter().any(|w| *w != g)
        {
            return Err(MoveRefusal::NestedGroup);
        }
        if let DropTarget::Before(x) = to
            && selected.contains(&x)
        {
            return Err(MoveRefusal::TargetInSelection);
        }
        let today: Vec<FeatureId> = self.features.iter().map(|f| f.id).collect();
        let (moved, mut order): (Vec<FeatureId>, Vec<FeatureId>) =
            today.iter().partition(|id| selected.contains(id));
        let at = match to {
            DropTarget::Before(x) => order.iter().position(|id| *id == x).unwrap_or(order.len()),
            DropTarget::End => order.len(),
        };
        order.splice(at..at, moved);
        // Gruppen anpassen: Mitglieder ganzer Gruppen behalten ihre Gruppe (sie wandert mit);
        // die übrigen Schritte werden bei `Into(g)` Mitglieder von g und verlassen bei
        // `Outside` ihre Gruppe.
        let mut member = self.timeline_groups.membership();
        for id in ids {
            if member.get(id).is_some_and(|g| whole_groups.contains(g)) {
                continue;
            }
            match into {
                Some(g) => member.insert(*id, g),
                None => member.remove(id),
            };
        }
        let groups = self.timeline_groups.regrouped(&order, &member);
        // Eine zerrissene Gruppe (Ziel außerhalb der Klammer von g, außen mitten in eine
        // Klammer) ist kein gültiges Ziel.
        if groups.check(&order).is_err() {
            return Err(MoveRefusal::Unknown);
        }
        if order == today {
            return if groups == self.timeline_groups {
                Err(MoveRefusal::NoChange)
            } else {
                // Nur die Gruppen ändern sich; die Reihenfolge hat keinen neuen Verstoß.
                Ok((order, groups))
            };
        }
        let owned;
        let check = match cached {
            Some(c) => c,
            None => {
                owned = self.move_check();
                &owned
            }
        };
        let after = violations(&check.facts, &order);
        match after.difference(&check.before).next() {
            None => Ok((order, groups)),
            Some(Violation::Parent { step, parent }) => Err(if selected.contains(step) {
                MoveRefusal::ParentAfter {
                    step: *step,
                    parent: *parent,
                }
            } else {
                MoveRefusal::ChildBefore {
                    step: *parent,
                    child: *step,
                }
            }),
            Some(Violation::Body { reader, consumer }) => Err(MoveRefusal::BodyConsumed {
                reader: *reader,
                consumer: *consumer,
            }),
        }
    }

    /// Eltern, gelesene Stände und Verbraucher aus der heutigen Reihenfolge.
    ///
    /// Eltern: [`FeatureKind::dependencies`] immer; [`FeatureKind::weak_dependencies`] und die
    /// losen Herkünfte der Kopien ([`crate::model::CopySource::loose_origins`]) nur, wenn die
    /// Quelle heute vorhanden ist und davor steht (Spec §4.4, A1): Ein schon verlorener Bezug
    /// hindert nichts.
    ///
    /// Gelesene Stände (Regel 3): bei Vereinigen, Verschieben und Verrunden die `BodyRef`; bei
    /// Flächenlesern (Skizze auf Fläche oder mit Kopien, Ebene an Körper, Leinwand auf Fläche)
    /// jeder heute an ihrer Stelle sichtbare Stand, in dessen Körperlinie ([`Document::body_line`])
    /// die Herkunft einer ihrer Flächen oder Kanten liegt. Skizzen und schwache Bezüge zählen
    /// dabei nicht: Ein neuer Körper aus einer Skizze auf Q ist nicht Q (Fix-Runde 1, wie Fusion).
    fn order_facts(&self) -> OrderFacts {
        let pos = self.position_map();
        let mut parents = Vec::with_capacity(self.features.len());
        let mut reads = Vec::new();
        let mut consumers: HashMap<BodyRef, Vec<FeatureId>> = HashMap::new();
        for (idx, f) in self.features.iter().enumerate() {
            let mut p = f.kind.dependencies();
            p.extend(weak_before(&f.kind, idx, &pos));
            // Verbrauchte Körper sind Eltern, auch ohne gespeicherten Bezug (Extrusion mit `Auto`).
            let consumed = self.consumed_by(f.id);
            p.extend(consumed.iter().map(|r| r.feature));
            if let FeatureKind::Sketch(s) = &f.kind {
                p.extend(
                    s.copies
                        .iter()
                        .flat_map(|c| c.source.loose_origins())
                        .filter(|id| pos.get(id).is_some_and(|&i| i < idx)),
                );
            }
            p.retain(|id| *id != f.id);
            p.sort();
            p.dedup();
            parents.push((f.id, p));
            for b in &consumed {
                consumers.entry(*b).or_default().push(f.id);
            }
            // Sichtbare Körper, zu deren Körperlinie eine der Herkünfte gehört. Nur Körper
            // erzeugende Herkünfte: Eine Skizzenebene auf einer Konstruktionsebene liest keinen
            // Körper.
            let read_through = |sources: Vec<FeatureId>| -> Vec<BodyRef> {
                let origins: HashSet<FeatureId> = sources
                    .into_iter()
                    .filter(|id| {
                        pos.get(id)
                            .is_some_and(|&i| produces_body(&self.features[i].kind))
                    })
                    .collect();
                if origins.is_empty() {
                    return Vec::new();
                }
                self.visible_at(idx)
                    .into_iter()
                    .filter(|b| {
                        self.body_line(b.feature, &pos)
                            .iter()
                            .any(|c| origins.contains(c))
                    })
                    .collect()
            };
            let read: Vec<BodyRef> = match &f.kind {
                FeatureKind::Boolean { .. }
                | FeatureKind::Move { .. }
                | FeatureKind::Verrunden { .. }
                | FeatureKind::RemoveBody { .. } => consumed,
                // Die Punkte, Kanten und Flächen der Bewegung können an anderen Körpern liegen.
                FeatureKind::MoveBodies(m) => {
                    let mut read = read_through(m.motion.dependencies());
                    read.extend(consumed);
                    read
                }
                // Auch der Punkt der Skalierung.
                FeatureKind::ScaleBodies(s) => {
                    let mut read = read_through(s.point_dependencies());
                    read.extend(consumed);
                    read
                }
                FeatureKind::MoveFaces(s) => {
                    let mut read = read_through(s.motion.dependencies());
                    read.extend(consumed);
                    read
                }
                // Auch das Ziel, an einem anderen Körper oder einer Ebene.
                FeatureKind::ReplaceFaces(s) => {
                    let mut read = read_through(s.target_dependencies());
                    read.extend(consumed);
                    read
                }
                // Auch Zugrichtung, Trennwerkzeug und feste Kanten.
                FeatureKind::Taper(s) => {
                    let mut read = read_through(s.tool_dependencies());
                    read.extend(consumed);
                    read
                }
                // Auch Platzierung, Bezugskanten und Ziel der Bohrung.
                FeatureKind::Hole(h) => {
                    let mut read = read_through(h.dependencies());
                    read.extend(consumed);
                    read
                }
                // Eine Kopie liest ihre Originale nur.
                FeatureKind::CopyBodies(c) => c.bodies().collect(),
                FeatureKind::Pattern(p) => {
                    let mut read = read_through(p.axis_dependencies());
                    read.extend(p.objects.bodies());
                    read.extend(consumed);
                    read
                }
                FeatureKind::Mirror(m) => {
                    let mut read = read_through(m.plane_dependencies());
                    read.extend(m.objects.bodies());
                    read.extend(consumed);
                    read
                }
                kind if kind.combines_bodies() => {
                    // Kombinieren und Teilen lesen auch Werkzeuge, die stehen bleiben.
                    let mut all = consumed;
                    all.extend(
                        body_refs(kind)
                            .into_iter()
                            .filter(|b| !all.contains(b))
                            .collect::<Vec<_>>(),
                    );
                    all.extend(read_through(crate::split::tool_dependencies(kind)));
                    all
                }
                kind if Document::reads_visible(kind) => read_through(kind.all_dependencies()),
                _ => Vec::new(),
            };
            if !read.is_empty() {
                reads.push((f.id, read));
            }
        }
        OrderFacts {
            parents,
            reads,
            consumers,
        }
    }

    /// Körperlinie von `feature`: das Feature selbst und rückwärts alle Erzeuger der Stände, die
    /// es verbraucht ([`FeatureKind::consumed_bodies`]), also alles, was in denselben Körper
    /// mündet. Skizzen und schwache Bezüge gehören nicht dazu.
    fn body_line(&self, feature: FeatureId, pos: &HashMap<FeatureId, usize>) -> HashSet<FeatureId> {
        let mut line = HashSet::from([feature]);
        let mut todo = vec![feature];
        while let Some(id) = todo.pop() {
            let Some(&i) = pos.get(&id) else { continue };
            for r in self.consumed_by(self.features[i].id) {
                if line.insert(r.feature) {
                    todo.push(r.feature);
                }
            }
        }
        line
    }

    /// Stelle jedes Features in der Liste (einmal gebaut, statt `index_of` in Schleifen).
    pub(crate) fn position_map(&self) -> std::collections::HashMap<FeatureId, usize> {
        self.features
            .iter()
            .enumerate()
            .map(|(i, f)| (f.id, i))
            .collect()
    }
}

/// Die Verstöße von `order` nach `facts` ([`Document::order_violations`]).
fn violations(facts: &OrderFacts, order: &[FeatureId]) -> BTreeSet<Violation> {
    let pos: HashMap<FeatureId, usize> = order.iter().enumerate().map(|(i, id)| (*id, i)).collect();
    let mut out = BTreeSet::new();
    for (step, parents) in &facts.parents {
        let Some(&at) = pos.get(step) else { continue };
        for parent in parents {
            if pos.get(parent).is_some_and(|&p| p > at) {
                out.insert(Violation::Parent {
                    step: *step,
                    parent: *parent,
                });
            }
        }
    }
    for (reader, read) in &facts.reads {
        let Some(&at) = pos.get(reader) else { continue };
        for b in read {
            for consumer in facts.consumers.get(b).into_iter().flatten() {
                if consumer != reader && pos.get(consumer).is_some_and(|&c| c < at) {
                    out.insert(Violation::Body {
                        reader: *reader,
                        consumer: *consumer,
                    });
                }
            }
        }
    }
    out
}

/// Die Körperbezüge (`BodyRef`) einer Art zum Umschreiben; dieselben wie in
/// [`FeatureKind::consumed_bodies`], beim Kopieren die Originale und bei der Extrusion die feste
/// Liste der Beteiligten.
/// Vollständig ausgeschrieben, damit eine neue Art mit Körperbezug hier auffällt. Bei „Neuer
/// Körper“ zählt eine gespeicherte Liste nicht (inaktiv, wie in `dependencies`; TP 5c M3).
pub(crate) fn body_refs_mut(kind: &mut FeatureKind) -> Vec<&mut BodyRef> {
    match kind {
        FeatureKind::Boolean { target, tool, .. } => vec![target, tool],
        FeatureKind::Move { body, .. }
        | FeatureKind::Verrunden { body, .. }
        | FeatureKind::RemoveBody { body } => vec![body],
        FeatureKind::MoveBodies(m) => m.bodies.iter_mut().collect(),
        FeatureKind::ScaleBodies(s) => s.bodies.iter_mut().collect(),
        FeatureKind::CopyBodies(c) => c.items.iter_mut().map(|i| &mut i.body).collect(),
        FeatureKind::Pattern(p) => p.objects.bodies_mut().iter_mut().collect(),
        FeatureKind::Mirror(m) => m.objects.bodies_mut().iter_mut().collect(),
        FeatureKind::SplitBody(s) => s
            .bodies
            .iter_mut()
            .chain(crate::split::tool_bodies_mut(&mut s.tools))
            .collect(),
        FeatureKind::SplitFace(s) => s
            .faces
            .iter_mut()
            .map(|p| &mut p.body)
            .chain(crate::split::tool_bodies_mut(&mut s.tools))
            .collect(),
        FeatureKind::SilhouetteSplit(s) => vec![&mut s.body],
        FeatureKind::Combine(s) => std::iter::once(&mut s.target).chain(&mut s.tools).collect(),
        FeatureKind::Shell(s) => s.targets.iter_mut().map(|t| &mut t.body).collect(),
        FeatureKind::OffsetFaces(OffsetFacesSpec { picks, .. })
        | FeatureKind::MoveFaces(MoveFacesSpec { picks, .. })
        | FeatureKind::Taper(TaperSpec { picks, .. })
        | FeatureKind::ReplaceFaces(ReplaceFacesSpec { picks, .. }) => {
            picks.iter_mut().map(|p| &mut p.body).collect()
        }
        FeatureKind::Thread(t) => t.picks.iter_mut().map(|p| &mut p.body).collect(),
        FeatureKind::Extrude {
            options: Some(o), ..
        } if o.op != crate::extrude_options::BodyOp::NewBody => match &mut o.participants {
            crate::extrude_options::Participants::Fixed(list) => list.iter_mut().collect(),
            crate::extrude_options::Participants::Auto => Vec::new(),
        },
        FeatureKind::Revolve {
            options: Some(o), ..
        } if o.op != crate::extrude_options::BodyOp::NewBody => match &mut o.participants {
            crate::extrude_options::Participants::Fixed(list) => list.iter_mut().collect(),
            crate::extrude_options::Participants::Auto => Vec::new(),
        },
        FeatureKind::Hole(h) => match &mut h.participants {
            crate::extrude_options::Participants::Fixed(list) => list.iter_mut().collect(),
            crate::extrude_options::Participants::Auto => Vec::new(),
        },
        FeatureKind::Sketch(_)
        | FeatureKind::Box { .. }
        | FeatureKind::Cylinder { .. }
        | FeatureKind::Sphere { .. }
        | FeatureKind::Cone { .. }
        | FeatureKind::Extrude { .. }
        | FeatureKind::Revolve { .. }
        | FeatureKind::MeshBody { .. }
        | FeatureKind::StepBody { .. }
        | FeatureKind::PluginBody(_)
        | FeatureKind::Plane(_)
        | FeatureKind::Axis(_)
        | FeatureKind::Point(_)
        | FeatureKind::Ucs(_)
        | FeatureKind::Canvas(_) => Vec::new(),
    }
}

/// Die Körperbezüge einer Art in derselben Reihenfolge wie [`body_refs_mut`].
pub(crate) fn body_refs(kind: &FeatureKind) -> Vec<BodyRef> {
    match kind {
        FeatureKind::SplitBody(s) => {
            let mut all = s.bodies.clone();
            all.extend(crate::split::tool_bodies(&s.tools));
            all
        }
        FeatureKind::SplitFace(s) => {
            let mut all = crate::face_edit::pick_bodies(&s.faces);
            all.extend(crate::split::tool_bodies(&s.tools));
            all
        }
        FeatureKind::SilhouetteSplit(s) => vec![s.body],
        FeatureKind::Combine(s) => s.bodies(),
        FeatureKind::Shell(s) => s.bodies(),
        FeatureKind::OffsetFaces(OffsetFacesSpec { picks, .. })
        | FeatureKind::MoveFaces(MoveFacesSpec { picks, .. })
        | FeatureKind::Taper(TaperSpec { picks, .. })
        | FeatureKind::ReplaceFaces(ReplaceFacesSpec { picks, .. }) => {
            crate::face_edit::pick_bodies(picks)
        }
        FeatureKind::Thread(t) => crate::face_edit::pick_bodies(&t.picks),
        FeatureKind::Boolean { target, tool, .. } => vec![*target, *tool],
        FeatureKind::Move { body, .. }
        | FeatureKind::Verrunden { body, .. }
        | FeatureKind::RemoveBody { body } => vec![*body],
        FeatureKind::MoveBodies(m) => m.bodies.clone(),
        FeatureKind::ScaleBodies(s) => s.bodies.clone(),
        FeatureKind::CopyBodies(c) => c.bodies().collect(),
        FeatureKind::Pattern(p) => p.objects.bodies().to_vec(),
        FeatureKind::Mirror(m) => m.objects.bodies().to_vec(),
        FeatureKind::Extrude {
            options: Some(o), ..
        } if o.op != crate::extrude_options::BodyOp::NewBody => match &o.participants {
            crate::extrude_options::Participants::Fixed(list) => list.clone(),
            crate::extrude_options::Participants::Auto => Vec::new(),
        },
        FeatureKind::Revolve {
            options: Some(o), ..
        } if o.op != crate::extrude_options::BodyOp::NewBody => match &o.participants {
            crate::extrude_options::Participants::Fixed(list) => list.clone(),
            crate::extrude_options::Participants::Auto => Vec::new(),
        },
        FeatureKind::Hole(h) => match &h.participants {
            crate::extrude_options::Participants::Fixed(list) => list.clone(),
            crate::extrude_options::Participants::Auto => Vec::new(),
        },
        _ => Vec::new(),
    }
}

/// Die schwachen Bezüge von `kind` an der Stelle `idx`, deren Quelle vor `idx` steht (`pos`:
/// Stelle jedes Features, siehe [`Document::position_map`]).
pub(crate) fn weak_before<'a>(
    kind: &FeatureKind,
    idx: usize,
    pos: &'a std::collections::HashMap<FeatureId, usize>,
) -> impl Iterator<Item = FeatureId> + 'a {
    kind.weak_dependencies()
        .into_iter()
        .filter(move |id| pos.get(id).is_some_and(|&i| i < idx))
}
