//! Gruppen der Zeitleiste (Spec Zeitleiste wie Fusion §4.5, §5.3). Eine Gruppe fasst
//! zusammenhängende Schritte zusammen; Gruppen werden nicht verschachtelt. Sie liegen am
//! Dokument, nicht in den Features, und zählen nicht zum Modell (wie die Skizzengruppen):
//! [`Document::edit_count`] steigt, [`Document::model_edit_count`] nicht.

use crate::error::FeatureError;
use crate::model::{Document, FeatureId};
use planora_i18n::tr;
use std::collections::{HashMap, HashSet};

/// Höchstlänge eines Gruppennamens in Zeichen.
pub const MAX_TIMELINE_GROUP_NAME_CHARS: usize = 200;
/// Höchstzahl der Zeitleistengruppen (dieselbe Grenze wie bei den Skizzengruppen, Vorprüfung
/// F16).
pub const MAX_TIMELINE_GROUPS: usize = 10_000;

/// Kennung einer Zeitleistengruppe. Sie wird nicht gespeichert (beim Laden neu vergeben) und
/// dient nur Rückgängig und dem Klappzustand je Tab.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TimelineGroupId(pub u64);

/// Eine Gruppe: Name und Mitglieder in Listenordnung, lückenlos hintereinander.
#[derive(Clone, Debug, PartialEq)]
pub struct TimelineGroup {
    pub id: TimelineGroupId,
    pub name: String,
    pub members: Vec<FeatureId>,
}

/// Alle Gruppen der Zeitleiste in Listenordnung und die nächste zu vergebende Kennung.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct TimelineGroups {
    pub groups: Vec<TimelineGroup>,
    pub next: u64,
}

impl TimelineGroups {
    /// Keine Gruppe (dann bleibt das Dateiformat, wie es war).
    pub fn is_empty(&self) -> bool {
        self.groups.is_empty()
    }

    /// Die Gruppe mit der Kennung `id`.
    pub fn group(&self, id: TimelineGroupId) -> Option<&TimelineGroup> {
        self.groups.iter().find(|g| g.id == id)
    }

    /// Die Gruppe, in der der Schritt `f` steht.
    pub fn group_of(&self, f: FeatureId) -> Option<TimelineGroupId> {
        self.groups
            .iter()
            .find(|g| g.members.contains(&f))
            .map(|g| g.id)
    }

    /// Prüft die Stimmigkeit gegen die Reihenfolge `order` der Schritte: Anzahl begrenzt,
    /// Kennungen eindeutig und unter `next`, Name nicht leer und nicht zu lang, Mitglieder nicht
    /// leer, vorhanden, je Schritt höchstens eine Gruppe, lückenlos in Listenordnung; Gruppen in
    /// Listenordnung. Ein Zustand, der das nicht erfüllt, darf nicht ins Dokument.
    pub fn check(&self, order: &[FeatureId]) -> Result<(), FeatureError> {
        let bad = FeatureError::InvalidInput;
        if self.groups.len() > MAX_TIMELINE_GROUPS {
            return Err(bad(tr!(
                "feature-tg-too-many",
                count = self.groups.len(),
                max = MAX_TIMELINE_GROUPS
            )));
        }
        let pos: HashMap<FeatureId, usize> =
            order.iter().enumerate().map(|(i, f)| (*f, i)).collect();
        let mut ids = HashSet::new();
        let mut seen = HashSet::new();
        let mut last_start: Option<usize> = None;
        for g in &self.groups {
            if !ids.insert(g.id) {
                return Err(bad(tr!("feature-tg-twice", id = g.id.0)));
            }
            if g.id.0 >= self.next {
                return Err(bad(tr!("feature-tg-next", next = self.next, id = g.id.0)));
            }
            if g.name.trim().is_empty() {
                return Err(bad(tr!("timeline-group-name-empty")));
            }
            if g.name.chars().count() > MAX_TIMELINE_GROUP_NAME_CHARS {
                return Err(bad(tr!(
                    "timeline-group-name-long",
                    max = MAX_TIMELINE_GROUP_NAME_CHARS
                )));
            }
            let mut at: Option<usize> = None;
            for m in &g.members {
                let Some(&p) = pos.get(m) else {
                    return Err(bad(tr!("feature-tg-member", id = g.id.0, feature = m.0)));
                };
                if !seen.insert(*m) {
                    return Err(bad(tr!("feature-tg-member-twice", feature = m.0)));
                }
                if at.is_some_and(|a| p != a + 1) {
                    return Err(bad(tr!("timeline-group-not-contiguous")));
                }
                at = Some(p);
            }
            let Some(first) = g.members.first() else {
                return Err(bad(tr!("feature-tg-empty", id = g.id.0)));
            };
            let start = pos[first];
            if last_start.is_some_and(|s| start <= s) {
                return Err(bad(tr!("feature-tg-order", id = g.id.0)));
            }
            last_start = Some(start);
        }
        Ok(())
    }

    /// Nimmt gelöschte Schritte aus den Gruppen; leere Gruppen fallen weg.
    pub(crate) fn forget(&mut self, gone: &[FeatureId]) {
        for g in &mut self.groups {
            g.members.retain(|m| !gone.contains(m));
        }
        self.groups.retain(|g| !g.members.is_empty());
    }

    /// Die Gruppen nach einer neuen Reihenfolge `order` und Zugehörigkeit `member`: Mitglieder
    /// in Listenordnung, leere Gruppen weg, Gruppen nach ihrem ersten Mitglied sortiert. Ob das
    /// Ergebnis lückenlos ist, sagt erst [`TimelineGroups::check`].
    pub(crate) fn regrouped(
        &self,
        order: &[FeatureId],
        member: &HashMap<FeatureId, TimelineGroupId>,
    ) -> TimelineGroups {
        // Ein Durchgang über die Reihenfolge (nicht je Gruppe einer): Das läuft beim Ziehen je
        // Lücke.
        let mut by_group: HashMap<TimelineGroupId, Vec<FeatureId>> = HashMap::new();
        for f in order {
            if let Some(g) = member.get(f) {
                by_group.entry(*g).or_default().push(*f);
            }
        }
        let mut groups: Vec<TimelineGroup> = self
            .groups
            .iter()
            .filter_map(|g| {
                Some(TimelineGroup {
                    id: g.id,
                    name: g.name.clone(),
                    members: by_group.remove(&g.id)?,
                })
            })
            .collect();
        let pos: HashMap<FeatureId, usize> =
            order.iter().enumerate().map(|(i, f)| (*f, i)).collect();
        groups.sort_by_key(|g| pos.get(&g.members[0]).copied());
        TimelineGroups {
            groups,
            next: self.next,
        }
    }

    /// Zugehörigkeit je Schritt.
    pub(crate) fn membership(&self) -> HashMap<FeatureId, TimelineGroupId> {
        self.groups
            .iter()
            .flat_map(|g| g.members.iter().map(move |m| (*m, g.id)))
            .collect()
    }
}

impl Document {
    /// Die Gruppen der Zeitleiste.
    pub fn timeline_groups(&self) -> &TimelineGroups {
        &self.timeline_groups
    }

    fn feature_order(&self) -> Vec<FeatureId> {
        self.features.iter().map(|f| f.id).collect()
    }

    fn timeline_group_exists(&self, id: TimelineGroupId) -> Result<(), FeatureError> {
        match self.timeline_groups.group(id) {
            Some(_) => Ok(()),
            None => Err(FeatureError::InvalidInput(tr!("timeline-group-unknown"))),
        }
    }

    /// Legt eine Gruppe aus den Schritten `ids` an (Reihenfolge der Auswahl egal). Die Schritte
    /// müssen zusammenhängen und dürfen noch in keiner Gruppe stehen; ein einzelner Schritt
    /// genügt. Name „Gruppe n“ mit der kleinsten freien Zahl. Ändert keine Reihenfolge, rechnet
    /// nicht neu; zählt wie die Skizzengruppen nicht zum Modell.
    pub fn create_timeline_group(
        &mut self,
        ids: &[FeatureId],
    ) -> Result<TimelineGroupId, FeatureError> {
        if ids.is_empty() {
            return Err(FeatureError::InvalidInput(tr!("tree-group-no-items")));
        }
        let mut at = Vec::with_capacity(ids.len());
        for id in ids {
            at.push(self.index_of(*id).ok_or(FeatureError::UnknownFeature)?);
        }
        at.sort_unstable();
        at.dedup();
        if at.windows(2).any(|w| w[1] != w[0] + 1) {
            return Err(FeatureError::InvalidInput(tr!(
                "timeline-group-not-contiguous"
            )));
        }
        let members: Vec<FeatureId> = at.iter().map(|i| self.features[*i].id).collect();
        if members
            .iter()
            .any(|m| self.timeline_groups.group_of(*m).is_some())
        {
            return Err(FeatureError::InvalidInput(tr!("timeline-refuse-nested")));
        }
        // Kennungen beginnen bei 1, wie nach dem Laden einer Datei.
        let id = TimelineGroupId(self.timeline_groups.next.max(1));
        let next =
            id.0.checked_add(1)
                .ok_or_else(|| FeatureError::InvalidInput(tr!("timeline-group-ids-used")))?;
        // Unter n + 1 Zahlen ist bei n Gruppen eine frei; die Suche endet also immer.
        let taken: HashSet<&str> = self
            .timeline_groups
            .groups
            .iter()
            .map(|g| g.name.as_str())
            .collect();
        let name = (1..=self.timeline_groups.groups.len() + 1)
            .map(|k| tr!("timeline-group-name", n = k))
            .find(|n| !taken.contains(n.as_str()))
            .ok_or_else(|| FeatureError::InvalidInput(tr!("timeline-group-ids-used")))?;
        let mut g = self.timeline_groups.clone();
        g.next = next;
        // An ihre Listenstelle einsortieren (Gruppen in Listenordnung).
        let start = at[0];
        let slot = g
            .groups
            .iter()
            .position(|x| self.index_of(x.members[0]).is_some_and(|p| p > start))
            .unwrap_or(g.groups.len());
        g.groups.insert(slot, TimelineGroup { id, name, members });
        // Erst prüfen, dann übernehmen: bei Fehler bleibt alles, wie es war.
        g.check(&self.feature_order())?;
        self.timeline_groups = g;
        self.drawing_edits += 1;
        Ok(id)
    }

    /// Benennt eine Gruppe um. Leer oder nur Leerzeichen heißt: alter Name (keine Änderung, kein
    /// Fehler); länger als [`MAX_TIMELINE_GROUP_NAME_CHARS`] ist ein Fehler.
    pub fn rename_timeline_group(
        &mut self,
        id: TimelineGroupId,
        name: &str,
    ) -> Result<(), FeatureError> {
        self.timeline_group_exists(id)?;
        let name = name.trim();
        if name.is_empty() {
            return Ok(());
        }
        if name.chars().count() > MAX_TIMELINE_GROUP_NAME_CHARS {
            return Err(FeatureError::InvalidInput(tr!(
                "timeline-group-name-long",
                max = MAX_TIMELINE_GROUP_NAME_CHARS
            )));
        }
        if let Some(g) = self.timeline_groups.groups.iter_mut().find(|g| g.id == id)
            && g.name != name
        {
            g.name = name.to_string();
            self.drawing_edits += 1;
        }
        Ok(())
    }

    /// Löst eine Gruppe auf: Die Schritte bleiben, wo sie sind, nur die Klammer fällt weg. Die
    /// Kennung wird nicht wieder vergeben.
    pub fn dissolve_timeline_group(&mut self, id: TimelineGroupId) -> Result<(), FeatureError> {
        self.timeline_group_exists(id)?;
        self.timeline_groups.groups.retain(|g| g.id != id);
        self.drawing_edits += 1;
        Ok(())
    }

    /// Pflege beim Einfügen am Index `at`, aufgerufen vor dem Einfügen: Der neue Schritt `id`
    /// wird nur Mitglied, wenn die Nachbarn links (`at - 1`) und rechts (`at`) Mitglieder
    /// derselben Gruppe sind (Spec §4.3, A4); am Rand einer Gruppe bleibt er außen.
    pub(crate) fn join_group_between(&mut self, at: usize, id: FeatureId) {
        if at == 0 || self.timeline_groups.is_empty() {
            return;
        }
        let (Some(left), Some(right)) = (self.features.get(at - 1), self.features.get(at)) else {
            return;
        };
        let (left, right) = (left.id, right.id);
        let Some(g) = self.timeline_groups.group_of(left) else {
            return;
        };
        if self.timeline_groups.group_of(right) != Some(g) {
            return;
        }
        if let Some(grp) = self.timeline_groups.groups.iter_mut().find(|x| x.id == g)
            && let Some(i) = grp.members.iter().position(|m| *m == left)
        {
            grp.members.insert(i + 1, id);
        }
    }

    /// Prüft die Zeitleistengruppen eines Bildes vor dem Übernehmen (Laden und Rückgängig).
    pub(crate) fn check_snapshot_timeline_groups(s: &crate::Snapshot) -> Result<(), FeatureError> {
        let order: Vec<FeatureId> = s.features.iter().map(|f| f.id).collect();
        s.timeline_groups.check(&order)
    }
}
