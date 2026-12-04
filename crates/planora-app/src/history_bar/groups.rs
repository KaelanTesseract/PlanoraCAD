//! Gruppen der Zeitleiste in der Oberfläche (Spec §4.5): die Einträge der Leiste, Erstellen,
//! Auf- und Zuklappen, Umbenennen in der Klammer, Auflösen und die Rückfrage „Löschen“.
//!
//! Das Modell der Gruppen (Kennungen, Namen, Prüfung, Rückgängig) liegt in `planora-feature`
//! (`timeline_groups.rs`). Hier steht nur, was die Bedienung braucht. Der Klappzustand
//! (`AppState::timeline_expanded`) gehört zum Tab, ist kein Rückgängig-Schritt und wird nicht
//! gespeichert.

use super::model::{
    GroupView, SelectMods, StepState, StepView, TimelineItem, click_step, effective_selection,
    find_in_browser, steps,
};
use crate::dialog::{Dialog, DialogSize, escape_pressed};
use crate::state::AppState;
use crate::theme;
use planora_feature::{Document, FeatureId, TimelineGroupId};
use planora_i18n::tr;
use std::collections::{BTreeSet, HashMap};

/// Die Einträge der Zeitleiste in Listenordnung, flach: Gruppen stehen als ein Eintrag mit ihren
/// Mitgliedern darin (auch aufgeklappt).
pub fn items(state: &AppState) -> Vec<TimelineItem> {
    items_of(state, steps(state))
}

/// Wie [`items`], aus bereits berechneten Schritten (die Leiste braucht beide Formen und
/// berechnet die Farben nur einmal je Bild).
pub(crate) fn items_of(state: &AppState, steps: Vec<StepView>) -> Vec<TimelineItem> {
    let groups = state.document.timeline_groups();
    if groups.is_empty() {
        return steps.into_iter().map(TimelineItem::Step).collect();
    }
    let owner: HashMap<FeatureId, TimelineGroupId> = groups
        .groups
        .iter()
        .flat_map(|g| g.members.iter().map(|m| (*m, g.id)))
        .collect();
    let mut out: Vec<TimelineItem> = Vec::with_capacity(steps.len());
    for v in steps {
        let Some(g) = owner.get(&v.id).copied() else {
            out.push(TimelineItem::Step(v));
            continue;
        };
        // Die Mitglieder stehen lückenlos hintereinander: Sie gehören an den offenen Eintrag.
        if let Some(TimelineItem::Group(open)) = out.last_mut()
            && open.id == g
        {
            open.members.push(v);
            continue;
        }
        let name = groups.group(g).map(|x| x.name.clone()).unwrap_or_default();
        out.push(TimelineItem::Group(GroupView {
            id: g,
            name,
            members: vec![v],
            expanded: state.timeline_expanded.contains(&g),
            worst: StepState::Active,
        }));
    }
    for item in &mut out {
        if let TimelineItem::Group(g) = item {
            g.worst = worst(&g.members);
        }
    }
    out
}

/// Der schlechteste Zustand: der erste Fehler, sonst die erste Warnung, sonst abgeblendet (wenn
/// alle es sind), sonst aktiv.
fn worst(members: &[StepView]) -> StepState {
    let pick = |f: fn(&StepState) -> bool| members.iter().find(|m| f(&m.state));
    if let Some(m) = pick(|s| matches!(s, StepState::Error(_))) {
        return m.state.clone();
    }
    if let Some(m) = pick(|s| matches!(s, StepState::Warning(_))) {
        return m.state.clone();
    }
    if !members.is_empty() && members.iter().all(|m| m.state == StepState::Inactive) {
        return StepState::Inactive;
    }
    StepState::Active
}

/// Steht der Marker zwischen zwei Mitgliedern der Gruppe `g`? Position `p` heißt, die ersten `p`
/// Schritte sind aktiv: Zwischen den Mitgliedern liegen die Stellen vom zweiten Mitglied an bis
/// hinter dem vorletzten, also `erster < p <= letzter` (Indizes der Mitglieder).
pub(crate) fn marker_inside(doc: &Document, g: TimelineGroupId) -> bool {
    let Some(group) = doc.timeline_groups().group(g) else {
        return false;
    };
    let (Some(first), Some(last)) = (group.members.first(), group.members.last()) else {
        return false;
    };
    let (Some(a), Some(b)) = (doc.index_of(*first), doc.index_of(*last)) else {
        return false;
    };
    let p = doc.marker();
    a < p && p <= b
}

/// Der Klappzustand nach dem Öffnen eines Dokuments: nur die Gruppe, in der der Marker zwischen
/// zwei Mitgliedern steht, ist aufgeklappt (Spec §4.5).
pub fn initial_expanded(doc: &Document) -> BTreeSet<TimelineGroupId> {
    doc.timeline_groups()
        .groups
        .iter()
        .filter(|g| marker_inside(doc, g.id))
        .map(|g| g.id)
        .collect()
}

/// Die Schritte, auf die „Gruppe erstellen“ wirkt: die Zeitleistenwahl, sonst der gewählte
/// Schritt allein (auch ein einzelner Schritt darf eine Gruppe bilden).
fn grouping_ids(state: &AppState) -> Vec<FeatureId> {
    let selection = effective_selection(state);
    if !selection.is_empty() {
        return selection;
    }
    state.selected_feature.into_iter().collect()
}

/// Darf aus `ids` eine Gruppe werden? Der Grund steht im Tooltip des gesperrten Menüpunkts.
pub(crate) fn can_group_ids(doc: &Document, ids: &[FeatureId]) -> Result<(), String> {
    if ids.is_empty() {
        return Err(tr!("tree-group-no-items"));
    }
    let mut at: Vec<usize> = ids.iter().filter_map(|i| doc.index_of(*i)).collect();
    at.sort_unstable();
    at.dedup();
    if at.is_empty() {
        return Err(tr!("tree-group-no-items"));
    }
    if at.windows(2).any(|w| w[1] != w[0] + 1) {
        return Err(tr!("timeline-group-not-contiguous"));
    }
    let groups = doc.timeline_groups();
    if ids.iter().any(|i| groups.group_of(*i).is_some()) {
        return Err(tr!("timeline-refuse-nested"));
    }
    Ok(())
}

/// Geht „Gruppe erstellen“ mit der jetzigen Wahl? Sonst der Grund (Tooltip des gesperrten
/// Menüpunkts).
pub fn can_group(state: &AppState) -> Result<(), String> {
    can_group_ids(&state.document, &grouping_ids(state))
}

/// Gruppe aus der Wahl, ein Rückgängig-Schritt. Die neue Gruppe ist aufgeklappt, ihr Name steht
/// im Umbenennen (Enter übernimmt, Esc lässt den Namen „Gruppe n“). Die Reihenfolge ändert sich
/// nicht. Nicht erlaubt: nichts ändert sich, der Grund steht in `state.message`.
pub fn create_group(state: &mut AppState) -> Result<TimelineGroupId, String> {
    state.message = None;
    if let Some(why) = state.edit_lock() {
        return state.fail(why);
    }
    let ids = grouping_ids(state);
    if let Err(why) = can_group_ids(&state.document, &ids) {
        return state.fail(why);
    }
    match state.document.create_timeline_group(&ids) {
        Ok(g) => {
            let name = state
                .document
                .timeline_groups()
                .group(g)
                .map(|x| x.name.clone())
                .unwrap_or_default();
            state.timeline_expanded.insert(g);
            state.timeline_group_rename = Some((g, name));
            state.refresh();
            Ok(g)
        }
        Err(e) => state.fail(e.to_string()),
    }
}

/// Klappt die Gruppe `g` auf oder zu. Kein Rückgängig-Schritt. Zuklappen geht nicht, solange der
/// Marker zwischen zwei Mitgliedern steht (Spec A3); der Grund steht in `state.message`.
pub fn set_expanded(state: &mut AppState, g: TimelineGroupId, open: bool) -> Result<(), String> {
    state.message = None;
    if state.document.timeline_groups().group(g).is_none() {
        return state.fail(tr!("timeline-group-unknown"));
    }
    if open {
        state.timeline_expanded.insert(g);
        return Ok(());
    }
    if marker_inside(&state.document, g) {
        return state.fail(tr!("timeline-group-marker-inside"));
    }
    state.timeline_expanded.remove(&g);
    // Ein Umbenennen in der Klammer endet mit dem Zuklappen, ohne Spur.
    if state
        .timeline_group_rename
        .as_ref()
        .is_some_and(|r| r.0 == g)
    {
        state.timeline_group_rename = None;
    }
    Ok(())
}

/// Kehrt den Klappzustand der Gruppe `g` um (Plus/Minus am Eintrag).
pub fn toggle_expanded(state: &mut AppState, g: TimelineGroupId) -> Result<(), String> {
    let open = state.timeline_expanded.contains(&g);
    set_expanded(state, g, !open)
}

/// Beginnt das Umbenennen der Gruppe `g` in der Klammer (klappt sie auf). Nichts steht im
/// Verlauf, bis Enter den Namen übernimmt.
pub fn begin_group_rename(state: &mut AppState, g: TimelineGroupId) {
    state.message = None;
    let Some(name) = state
        .document
        .timeline_groups()
        .group(g)
        .map(|x| x.name.clone())
    else {
        return;
    };
    state.timeline_expanded.insert(g);
    state.timeline_group_rename = Some((g, name));
}

/// Übernimmt den getippten Namen (Enter): ein Rückgängig-Schritt „Gruppe umbenennen“, wenn er
/// sich ändert; leer heißt alter Name, ohne Schritt. Ein Fehler (zu lang) lässt das Umbenennen
/// offen; der Grund steht in `state.message`.
pub fn commit_group_rename(state: &mut AppState) -> Result<(), String> {
    state.message = None;
    let Some((g, name)) = state.timeline_group_rename.take() else {
        return Ok(());
    };
    if let Some(why) = state.edit_lock() {
        // Der getippte Name bleibt stehen.
        state.timeline_group_rename = Some((g, name));
        return state.fail(why);
    }
    if let Err(e) = state.document.rename_timeline_group(g, &name) {
        state.timeline_group_rename = Some((g, name));
        return state.fail(e.to_string());
    }
    state.refresh();
    Ok(())
}

/// Bricht das Umbenennen ab (Esc, Fokusverlust ohne Enter): Der Name bleibt, es entsteht nichts.
pub fn cancel_group_rename(state: &mut AppState) {
    state.timeline_group_rename = None;
}

/// Löst die Gruppe `g` auf („Nur Gruppe löschen“): Die Schritte bleiben, wo sie sind. Ein
/// Rückgängig-Schritt.
pub fn dissolve_group(state: &mut AppState, g: TimelineGroupId) -> Result<(), String> {
    state.message = None;
    if let Some(why) = state.edit_lock() {
        return state.fail(why);
    }
    if let Err(e) = state.document.dissolve_timeline_group(g) {
        return state.fail(e.to_string());
    }
    state.timeline_expanded.remove(&g);
    state.refresh();
    Ok(())
}

/// Die Mitglieder der Gruppe `g` in Listenordnung.
pub fn group_members(state: &AppState, g: TimelineGroupId) -> Vec<FeatureId> {
    state
        .document
        .timeline_groups()
        .group(g)
        .map(|x| x.members.clone())
        .unwrap_or_default()
}

/// „Gruppe und Inhalt löschen“: wie das Löschen mehrerer Schritte, samt Rückfrage zu den
/// Abhängigen. Die Gruppe fällt mit ihren Mitgliedern weg.
pub fn delete_group_with_content(state: &mut AppState, g: TimelineGroupId) {
    let members = group_members(state, g);
    if !members.is_empty() {
        crate::browser::request_delete_many(state, &members);
    }
}

/// „Löschen“ an der Gruppe: öffnet die Rückfrage „Nur Gruppe löschen“ oder „Gruppe und Inhalt
/// löschen“.
pub fn request_group_delete(state: &mut AppState, g: TimelineGroupId) {
    if state.document.timeline_groups().group(g).is_some() {
        state.pending_timeline_group_delete = Some(g);
    }
}

/// Unterdrücken bzw. Aktivieren aller Mitglieder (Spec A6): sind alle unterdrückt, werden alle
/// aktiviert, sonst werden alle unterdrückt; ein Rückgängig-Schritt.
pub fn suppress_group(state: &mut AppState, g: TimelineGroupId) -> Result<(), String> {
    let members = group_members(state, g);
    crate::browser::toggle_suppress_many(state, &members)
}

/// „Im Browser suchen“ an der Gruppe: alle Mitglieder.
pub fn find_group_in_browser(state: &mut AppState, g: TimelineGroupId) {
    let members = group_members(state, g);
    find_in_browser(state, &members);
}

/// Klick auf den Eintrag einer Gruppe: Sie zählt als ihre Mitglieder (Spec §4.7). Ohne Taste
/// wählt er alle Mitglieder; Strg nimmt sie hinzu oder heraus; Umschalt reicht die Wahl bis zur
/// Gruppe.
pub fn click_group(state: &mut AppState, g: TimelineGroupId, mods: SelectMods) {
    let members = group_members(state, g);
    let (Some(&first), Some(&last)) = (members.first(), members.last()) else {
        return;
    };
    if mods.ctrl {
        let all = members.iter().all(|m| state.timeline_selection.contains(m));
        for m in &members {
            let there = state.timeline_selection.contains(m);
            // Alle heraus, wenn alle drin sind; sonst die fehlenden hinein.
            if there == all {
                click_step(state, *m, mods);
            }
        }
    } else if mods.shift {
        // Zum näheren Rand der Gruppe hin wächst die Wahl; ohne Anker nur die Gruppe.
        let anchor = state
            .timeline_anchor
            .and_then(|a| state.document.index_of(a));
        let from = state.document.index_of(first).unwrap_or(0);
        let end = if anchor.is_some_and(|a| a < from) {
            last
        } else {
            first
        };
        if anchor.is_none() {
            click_step(state, first, SelectMods::default());
            click_step(state, last, mods);
        } else {
            click_step(state, end, mods);
        }
    } else {
        click_step(state, first, SelectMods::default());
        if last != first {
            click_step(
                state,
                last,
                SelectMods {
                    shift: true,
                    ..Default::default()
                },
            );
        }
    }
}

/// Der Name der Gruppe für Screenreader: Name, Zahl der Schritte, auf- oder zugeklappt.
pub fn group_label(g: &GroupView) -> String {
    let open = if g.expanded {
        tr!("timeline-group-open")
    } else {
        tr!("timeline-group-closed")
    };
    tr!(
        "timeline-group-label",
        name = g.name.clone(),
        count = g.members.len(),
        open = open
    )
}

/// Die Rückfrage „Löschen“ an einer Gruppe: „Nur Gruppe löschen“ (die Schritte bleiben),
/// „Gruppe und Inhalt löschen“ (wie Löschen mehrerer Schritte) oder „Abbrechen“ (Esc, ✕). Ein
/// fester Dialog ohne eigenes Fenster-Andocken.
pub fn show_delete_prompt(ctx: &egui::Context, state: &mut AppState) {
    let Some(g) = state.pending_timeline_group_delete else {
        return;
    };
    let Some(group) = state.document.timeline_groups().group(g) else {
        state.pending_timeline_group_delete = None;
        return;
    };
    let text = tr!(
        "timeline-group-delete-text",
        name = group.name.clone(),
        count = group.members.len()
    );
    let dark = state.dark;
    #[derive(PartialEq)]
    enum Choice {
        Only,
        All,
        Cancel,
    }
    let mut choice = None;
    let mut open = true;
    Dialog::new(tr!("timeline-group-delete-title"), DialogSize::Prompt)
        .id(egui::Id::unique("planora_zeitleiste_gruppe_loeschen"))
        .fixed()
        .center_on_open()
        .open(&mut open)
        .show_with_footer(
            ctx,
            |ui| {
                ui.add(egui::Label::new(&text).wrap());
            },
            |ui| {
                ui.add_space(theme::SPACE_2);
                ui.horizontal_wrapped(|ui| {
                    let r = ui.add(theme::primary_button(
                        &tr!("timeline-group-delete-only"),
                        dark,
                    ));
                    theme::focus_ring(ui, &r);
                    if r.clicked() {
                        choice = Some(Choice::Only);
                    }
                    let r = ui.add(egui::Button::new(tr!("timeline-group-delete-all")));
                    theme::focus_ring(ui, &r);
                    if r.clicked() {
                        choice = Some(Choice::All);
                    }
                    let r = ui.add(egui::Button::new(tr!("common-cancel")));
                    theme::focus_ring(ui, &r);
                    if r.clicked() {
                        choice = Some(Choice::Cancel);
                    }
                });
                if choice.is_none() && escape_pressed(ui, true) {
                    choice = Some(Choice::Cancel);
                }
            },
        );
    if !open && choice.is_none() {
        choice = Some(Choice::Cancel);
    }
    let Some(choice) = choice else {
        return;
    };
    state.pending_timeline_group_delete = None;
    match choice {
        Choice::Only => {
            let _ = dissolve_group(state, g);
        }
        Choice::All => delete_group_with_content(state, g),
        Choice::Cancel => {}
    }
}
