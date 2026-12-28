//! Modell der Zeitleiste ohne Oberfläche: Schritte, Markerstelle, Bewegen, Farbe.

use crate::browser::Folder;
use crate::icons::FeatureIcon;
use crate::state::AppState;
pub use crate::theme::BodyColor;
use crate::workspace::Workspace;
use planora_feature::{
    BodyRef, FeatureId, FeatureKind, FeatureStatus, PluginRecipe, TimelineGroupId,
};
use planora_i18n::tr;
use std::collections::HashSet;

/// Zustand eines Schritts in der Leiste.
#[derive(Clone, Debug, PartialEq)]
pub enum StepState {
    /// Wird berechnet.
    Active,
    /// Hinter dem Marker, unterdrückt oder
    /// übersprungen.
    Inactive,
    /// Berechnung fehlgeschlagen; der Text nennt den Grund.
    Error(String),
    /// Berechnet, aber mit Warnung (Skizzen 6: verlorener Bezug einer Projektion); der Text ist
    /// die Warnung.
    Warning(String),
}

/// Ein Schritt der Leiste (aus dem Dokument kopiert).
#[derive(Clone, Debug, PartialEq)]
pub struct StepView {
    pub id: FeatureId,
    pub name: String,
    pub icon: FeatureIcon,
    /// Kennung des Plug-ins, wenn der Schritt ein Plug-in-Körper ist: die Leiste zeigt dann das
    /// Symbol des Plug-ins statt des Körpersymbols.
    pub plugin: Option<String>,
    pub state: StepState,
    /// Farbe des Symbols, siehe [`step_color`].
    pub color: BodyColor,
}

/// Ein Eintrag der Zeitleiste: ein Schritt oder eine ganze Gruppe (Spec §4.5).
#[derive(Clone, Debug, PartialEq)]
pub enum TimelineItem {
    Step(StepView),
    Group(GroupView),
}

/// Eine Zeitleistengruppe samt ihren Mitgliedern in Listenordnung.
#[derive(Clone, Debug, PartialEq)]
pub struct GroupView {
    pub id: TimelineGroupId,
    pub name: String,
    pub members: Vec<StepView>,
    /// Aufgeklappt: die Mitglieder stehen einzeln in der Leiste; sonst ein Eintrag für alle.
    pub expanded: bool,
    /// Der schlechteste Zustand der Mitglieder (Fehler vor Warnung vor abgeblendet vor aktiv):
    /// das Abzeichen des zugeklappten Eintrags.
    pub worst: StepState,
}

/// Die Schritte der Zeitleiste: ein Eintrag je Feature in Listenordnung (Skizzen, Ebenen und
/// Leinwände eingeschlossen), ohne Rücksicht auf den Körper.
pub fn steps(state: &AppState) -> Vec<StepView> {
    let doc = &state.document;
    let colors = Colors::of(state);
    doc.features()
        .iter()
        .map(|f| {
            let step_state = if !doc.is_active(f.id) {
                StepState::Inactive
            } else {
                match &f.status {
                    FeatureStatus::Ok => match f.warning() {
                        Some(w) => StepState::Warning(w.to_string()),
                        None => StepState::Active,
                    },
                    FeatureStatus::Error(e) => StepState::Error(e.clone()),
                    FeatureStatus::Skipped(_)
                    | FeatureStatus::Suppressed
                    | FeatureStatus::NotComputed => StepState::Inactive,
                }
            };
            StepView {
                id: f.id,
                name: f.name.clone(),
                icon: FeatureIcon::of(&f.kind),
                plugin: match &f.kind {
                    FeatureKind::PluginBody(b) => Some(b.owner.clone()),
                    _ => None,
                },
                state: step_state,
                color: colors.of_feature(state, f.id),
            }
        })
        .collect()
}

/// Farben der Schritte, einmal je Aufruf berechnet: Körperspitzen in Baumreihenfolge
/// ([`body_root`] aufsteigend) mit Farbe und Kette.
struct Colors {
    tips: Vec<(BodyColor, HashSet<FeatureId>)>,
}

impl Colors {
    fn of(state: &AppState) -> Colors {
        let doc = &state.document;
        // Körper eines Schritts mit derselben Kette zählen einmal.
        let mut ends: Vec<BodyRef> = doc
            .body_ends()
            .open()
            .iter()
            .map(|r| doc.chain_key(*r))
            .collect();
        ends.dedup();
        let mut tips: Vec<(FeatureId, BodyColor, HashSet<FeatureId>)> = ends
            .into_iter()
            .filter_map(|end| {
                let chain = doc.body_chain(end);
                let root = body_root(state, end)?;
                Some((root, root_color(Some(root)), chain.into_iter().collect()))
            })
            .collect();
        tips.sort_by_key(|(root, _, _)| *root);
        Colors {
            tips: tips.into_iter().map(|(_, c, chain)| (c, chain)).collect(),
        }
    }

    fn of_feature(&self, state: &AppState, id: FeatureId) -> BodyColor {
        let Some(f) = state.document.feature(id) else {
            return crate::theme::STEP_NEUTRAL;
        };
        match &f.kind {
            FeatureKind::Sketch(_)
            | FeatureKind::Plane(_)
            | FeatureKind::Axis(_)
            | FeatureKind::Point(_)
            | FeatureKind::Ucs(_)
            | FeatureKind::Canvas(_) => crate::theme::STEP_NEUTRAL,
            // Netz-Plug-in-Körper sind keine Körperspitze: eigene Farbe aus der Reihe.
            FeatureKind::PluginBody(b) if matches!(b.recipe, PluginRecipe::Mesh { .. }) => {
                let colors = &crate::theme::BODY_COLORS;
                colors[(id.0 % colors.len() as u64) as usize]
            }
            _ => self
                .tips
                .iter()
                .find(|(_, chain)| chain.contains(&id))
                .map_or(crate::theme::STEP_NEUTRAL, |(c, _)| *c),
        }
    }
}

/// Farbe eines Schritts: Skizzen, Ebenen und Leinwände neutral ([`crate::theme::STEP_NEUTRAL`]),
/// Netz-Plug-in-Körper in einer eigenen Farbe aus der Reihe, sonst die Farbe der ersten
/// Körperspitze (in Baumreihenfolge), in deren Kette der Schritt liegt; ohne Treffer neutral.
pub fn step_color(state: &AppState, id: FeatureId) -> BodyColor {
    Colors::of(state).of_feature(state, id)
}

/// Stand der Leiste: „Schritt n von m“ bzw. „Vor Schritt 1“, wenn noch kein Schritt aktiv ist.
pub fn status(state: &AppState) -> String {
    let pos = marker_position(state);
    if pos == 0 {
        tr!("history-before-step-one")
    } else {
        tr!(
            "history-step-of",
            pos = pos,
            len = state.document.features().len()
        )
    }
}

/// Anzahl der aktiven Schritte von vorn: der globale Marker des Dokuments.
pub fn marker_position(state: &AppState) -> usize {
    state.document.marker()
}

/// Setzt den globalen Marker auf `position` (Anzahl der aktiven Schritte; die Anzahl der Features
/// heißt ganz am Ende). Eine offene Skizze wird vorher beendet (wie bei `browser::roll_back_to`);
/// betrifft die Stelle die geöffnete Skizze selbst, bleibt alles unverändert. Danach einmal
/// `refresh`.
pub fn move_marker(state: &mut AppState, position: usize) -> Result<(), String> {
    state.message = None;
    let len = state.document.features().len();
    if position > len {
        return state.fail(tr!("history-no-such-place"));
    }
    let target = state.document.features().get(position).map(|f| f.id);
    state.end_sketch_for(target)?;
    // Während ein Schritt bearbeitet wird, gehört der Marker der Bearbeitung (Spec §4.10).
    if let Some(why) = state.edit_lock() {
        return state.fail(why);
    }
    if let Err(e) = state.document.set_marker(position) {
        return state.fail(e.to_string());
    }
    // Landet der Marker in einer zugeklappten Gruppe („Marker hierhin“ im Browser), klappt
    // `refresh` sie auf (`AppState::open_marker_group`, Spec §4.2).
    state.refresh();
    Ok(())
}

/// Warum Umordnen gesperrt ist, solange im Tab ein Erzeugen- oder Bearbeiten-Dialog oder eine
/// Rückfrage offen ist (Spec §4.4, [`AppState::dialog_open`]); `None`: nicht gesperrt.
pub fn dialog_lock(state: &AppState) -> Option<String> {
    state.dialog_open.then(|| tr!("history-move-dialog-open"))
}

/// Verschiebt `ids` zusammenhängend an `to` (Ziehen in der Leiste); `group` sagt, ob sie
/// Mitglieder einer Gruppe werden ([`planora_feature::DropGroup`]). Ein Rückgängig-Schritt
/// „Schritte verschieben“. Abgelehnt oder gesperrt: nichts ändert sich, der Grund steht in
/// `state.message`. Gleiche Reihenfolge: `Ok`, ohne Änderung.
pub fn move_steps(
    state: &mut AppState,
    ids: &[FeatureId],
    to: planora_feature::DropTarget,
    group: planora_feature::DropGroup,
) -> Result<(), String> {
    state.message = None;
    if let Some(why) = state.edit_lock().or_else(|| dialog_lock(state)) {
        return state.fail(why);
    }
    match state.document.move_steps(ids, to, group) {
        Ok(_) => {
            state.refresh();
            Ok(())
        }
        Err(planora_feature::FeatureError::MoveRefused(r)) => {
            let why = r.message(&state.document);
            state.fail(why)
        }
        Err(e) => {
            state.refresh();
            state.fail(e.to_string())
        }
    }
}

/// Die Markerstelle einen Schritt vor (`forward`) oder zurück; am Anfang bzw. Ende bleibt sie.
/// Eine zugeklappte Gruppe zählt als ein Schritt (Spec A3): Der Marker springt über alle ihre
/// Mitglieder und landet vor bzw. hinter ihr, nie in ihr.
pub fn step_target(state: &AppState, forward: bool) -> usize {
    let doc = &state.document;
    let len = doc.features().len();
    let pos = marker_position(state);
    let next = if forward {
        (pos + 1).min(len)
    } else {
        pos.saturating_sub(1)
    };
    // Innen heißt `erster < next <= letzter` (wie `marker_inside`); Gruppen überlappen nicht,
    // eine Korrektur genügt.
    for g in &doc.timeline_groups().groups {
        if state.timeline_expanded.contains(&g.id) {
            continue;
        }
        let first = g.members.first().and_then(|m| doc.index_of(*m));
        let last = g.members.last().and_then(|m| doc.index_of(*m));
        if let (Some(a), Some(b)) = (first, last)
            && a < next
            && next <= b
        {
            return if forward { b + 1 } else { a };
        }
    }
    next
}

/// Ein Schritt vor (`forward`) oder zurück ([`step_target`]); am Anfang bzw. Ende bleibt der
/// Marker stehen.
pub fn step(state: &mut AppState, forward: bool) -> Result<(), String> {
    let pos = marker_position(state);
    let next = step_target(state, forward);
    if next == pos {
        return Ok(());
    }
    move_marker(state, next)
}

/// Marker vor den ersten Schritt: nichts ist aktiv.
pub fn to_start(state: &mut AppState) -> Result<(), String> {
    move_marker(state, 0)
}

/// Marker ganz ans Ende: alle Schritte sind aktiv.
pub fn to_end(state: &mut AppState) -> Result<(), String> {
    let len = state.document.features().len();
    move_marker(state, len)
}

/// Marker hinter den Schritt `id` („Marker hierher“): Index des Schritts plus 1.
pub fn marker_here(state: &mut AppState, id: FeatureId) -> Result<(), String> {
    state.message = None;
    let Some(idx) = state.document.index_of(id) else {
        return state.fail(tr!("tree-feature-gone"));
    };
    move_marker(state, idx + 1)
}

/// Umschalttasten eines Klicks auf einen Schritt (Strg bzw. Befehl, Umschalt).
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct SelectMods {
    pub ctrl: bool,
    pub shift: bool,
}

/// Setzt `selected_feature` wie ein Klick auf die Zeile im Feature-Baum: nur der Schritt ist
/// hervorgehoben, Körper-, Zeichnungs- und Ansichtswahl entfallen.
fn show_selected(state: &mut AppState, id: Option<FeatureId>) {
    state.selected_feature = id;
    state.selected_body = None;
    state.drawing_ui.selected_drawing = None;
    state.set_selection(None);
}

/// Die gewählten Schritte der Zeitleiste in Listenordnung; sie gelten nur, solange
/// `selected_feature` darin liegt (sonst hat die Baumwahl sie abgelöst) und ohne gelöschte.
pub fn effective_selection(state: &AppState) -> Vec<FeatureId> {
    let valid = state
        .selected_feature
        .is_some_and(|f| state.timeline_selection.contains(&f));
    if valid {
        state.timeline_selection.clone()
    } else {
        Vec::new()
    }
}

/// Klick auf einen Schritt der Zeitleiste (Spec §4.7). Ohne Taste wählt er nur diesen Schritt;
/// Strg nimmt ihn hinzu oder heraus; Umschalt wählt den Bereich vom Anker bis hier (ohne Anker
/// nur diesen Schritt). Die Wahl steht in Listenordnung; `selected_feature` bleibt die erste
/// gewählte Kennung in Klickreihenfolge (beim Strg-Klick bleibt es, solange es gewählt ist, beim
/// Umschalt-Klick ist es der Anker).
pub fn click_step(state: &mut AppState, id: FeatureId, mods: SelectMods) {
    let Some(idx) = state.document.index_of(id) else {
        return;
    };
    let order = |state: &AppState, mut ids: Vec<FeatureId>| {
        ids.sort_by_key(|i| state.document.index_of(*i));
        ids.dedup();
        ids
    };
    let first = if mods.shift
        && let Some(anchor) = state.timeline_anchor
        && let Some(a) = state.document.index_of(anchor)
    {
        let (lo, hi) = (a.min(idx), a.max(idx));
        state.timeline_selection = state.document.features()[lo..=hi]
            .iter()
            .map(|f| f.id)
            .collect();
        anchor
    } else if mods.ctrl {
        if let Some(pos) = state.timeline_selection.iter().position(|i| *i == id) {
            state.timeline_selection.remove(pos);
            if state.timeline_anchor == Some(id) {
                // Der Anker geht an den nächsten gewählten Schritt.
                let near = state
                    .timeline_selection
                    .iter()
                    .min_by_key(|i| {
                        state
                            .document
                            .index_of(**i)
                            .map_or(usize::MAX, |j| j.abs_diff(idx))
                    })
                    .copied();
                state.timeline_anchor = near;
            }
        } else {
            let mut list = std::mem::take(&mut state.timeline_selection);
            list.push(id);
            state.timeline_selection = order(state, list);
            state.timeline_anchor = Some(id);
        }
        state
            .selected_feature
            .filter(|f| state.timeline_selection.contains(f))
            .or(state.timeline_anchor)
            .unwrap_or(id)
    } else {
        state.timeline_selection = vec![id];
        id
    };
    if !mods.ctrl && !(mods.shift && state.timeline_anchor.is_some()) {
        state.timeline_anchor = Some(id);
    }
    let shown = if state.timeline_selection.is_empty() {
        None
    } else {
        Some(first)
    };
    show_selected(state, shown);
}

/// Leert die Zeitleistenwahl (Klick ins Leere, Esc). Die Hervorhebung im Baum geht mit, wenn
/// sie von dieser Wahl kam.
pub fn clear_selection(state: &mut AppState) {
    let had = state
        .selected_feature
        .is_some_and(|f| state.timeline_selection.contains(&f));
    state.timeline_selection.clear();
    state.timeline_anchor = None;
    if had {
        show_selected(state, None);
    }
}

/// Die Baumzeilen zu `ids`, je Zeile einmal in der Reihenfolge von `ids`. Ein Schritt eines
/// Körpers hat keine eigene Zeile: Es gilt die Zeile der Körperspitze.
fn browser_rows(state: &AppState, ids: &[FeatureId]) -> Vec<FeatureId> {
    let mut rows: Vec<FeatureId> = Vec::new();
    for id in ids {
        let Some(row) = browser_row_of(state, *id) else {
            continue;
        };
        if !rows.contains(&row) {
            rows.push(row);
        }
    }
    rows
}

/// Die Baumzeile des Features `id`: das Feature selbst, wenn es eine eigene Zeile hat (Skizze,
/// Ebene, Achse, Punkt, Leinwand), sonst die Spitze seines ersten Körpers
/// ([`planora_feature::Document::end_of_step`])
/// (ohne einen solchen `id` selbst). `None` für ein unbekanntes Feature.
pub fn browser_row_of(state: &AppState, id: FeatureId) -> Option<FeatureId> {
    let doc = &state.document;
    let f = doc.feature(id)?;
    if has_own_row(&f.kind) {
        return Some(id);
    }
    Some(doc.end_of_step(id).map_or(id, |end| end.feature))
}

/// Hat das Feature eine eigene Zeile im Baum (sonst gilt die Körperspitze)?
fn has_own_row(kind: &FeatureKind) -> bool {
    matches!(
        kind,
        FeatureKind::Sketch(_)
            | FeatureKind::Plane(_)
            | FeatureKind::Axis(_)
            | FeatureKind::Point(_)
            | FeatureKind::Ucs(_)
            | FeatureKind::Canvas(_)
    )
}

/// Klappt die Ordner der Zeilen `rows` auf und lässt den Baum im nächsten Bild zur ersten rollen.
pub(crate) fn reveal_rows(state: &mut AppState, rows: &[FeatureId]) {
    for row in rows {
        let Some(f) = state.document.feature(*row) else {
            continue;
        };
        let folder = match &f.kind {
            FeatureKind::Sketch(_) => Folder::Sketches,
            FeatureKind::Plane(_) | FeatureKind::Axis(_) | FeatureKind::Point(_) => {
                Folder::Construction
            }
            FeatureKind::Canvas(_) => Folder::Canvases,
            // Ein Muster oder eine Spiegelung von Ebenen, Achsen oder Punkten hat seine Kopien
            // unter „Konstruktion“, nicht unter „Körper“.
            _ if state
                .document
                .construction_copies()
                .any(|c| c.id.owner() == *row)
                && state.document.end_of_step(*row).is_none() =>
            {
                Folder::Construction
            }
            _ => Folder::Bodies,
        };
        state.tree_folders.set_open(folder, true);
    }
    state.tree_reveal = rows.first().copied();
}

/// Klappt den Browser zu den Zeilen von `ids` auf und rollt zur ersten, ohne die Auswahl zu
/// ändern („Nach Name wählen“: die Treffer bleiben gewählt).
pub fn reveal_in_browser(state: &mut AppState, ids: &[FeatureId]) {
    let rows = browser_rows(state, ids);
    reveal_rows(state, &rows);
}

/// „In Browser suchen“: wählt die Zeilen des Feature-Baums zu `ids`, klappt ihre Ordner auf und
/// rollt zur ersten. Ein Schritt eines Körpers hat keine eigene Zeile: Es gilt die Zeile der
/// Körperspitze.
pub fn find_in_browser(state: &mut AppState, ids: &[FeatureId]) {
    let rows = browser_rows(state, ids);
    let Some(&first) = rows.first() else {
        return;
    };
    let doc = &state.document;
    let sketches: Vec<FeatureId> = rows
        .iter()
        .copied()
        .filter(|r| {
            doc.feature(*r)
                .is_some_and(|f| matches!(f.kind, FeatureKind::Sketch(_)))
        })
        .collect();
    state.browser_group = None;
    state.browser_sketches = sketches;
    show_selected(state, Some(first));
    reveal_rows(state, &rows);
}

/// „In Zeitachse suchen“ (Körperzeile im Baum): wählt die Schritte von `chain(tip)` und rollt
/// zum letzten.
pub fn find_in_timeline(state: &mut AppState, tip: FeatureId) {
    let chain = state.document.chain(tip);
    find_steps_in_timeline(state, chain);
}

/// „In Zeitachse suchen“ für beliebige Schritte (TP 8 E3): wählt `steps` in Listenordnung (ohne
/// Doppelte und Unbekannte) und rollt zum letzten. Ohne einen bekannten Schritt nichts.
pub fn find_steps_in_timeline(state: &mut AppState, mut steps: Vec<FeatureId>) {
    steps.retain(|id| state.document.index_of(*id).is_some());
    steps.sort_by_key(|id| state.document.index_of(*id));
    steps.dedup();
    let (Some(&first), Some(&last)) = (steps.first(), steps.last()) else {
        return;
    };
    state.timeline_selection = steps;
    state.timeline_anchor = Some(last);
    state.timeline_reveal = Some(last);
    show_selected(state, Some(first));
}

/// Farbe des Körpers: aus der Reihe [`crate::theme::BODY_COLORS`], Index aus der kleinsten
/// Kennung der Körperschritte der Kette (Skizzen zählen nicht, sonst hätten zwei Körper aus
/// einer Skizze dieselbe Farbe) modulo Länge. Ändert sich nicht, wenn andere Körper gelöscht
/// werden; ein unbekannter Körper bekommt die erste Farbe.
pub fn body_color(state: &AppState, tip: FeatureId) -> BodyColor {
    let end = BodyRef {
        feature: tip,
        index: 0,
    };
    root_color(body_root(state, end))
}

/// Farbe eines Körpers mit dem ersten Körperschritt `root` ([`body_root`]).
pub fn root_color(root: Option<FeatureId>) -> BodyColor {
    let colors = &crate::theme::BODY_COLORS;
    colors[(root.map_or(0, |id| id.0) % colors.len() as u64) as usize]
}

/// Der erste Körperschritt der Kette des Körpers `end` (kleinste Kennung, Skizzen und Ebenen
/// zählen nicht): Grundlage der Körperfarbe und der festen Reihenfolge im Feature-Baum. `None` für
/// einen unbekannten Körper.
pub fn body_root(state: &AppState, end: BodyRef) -> Option<FeatureId> {
    first_body_step(state, &state.document.body_origin_chain(end))
}

fn first_body_step(state: &AppState, chain: &[FeatureId]) -> Option<FeatureId> {
    let doc = &state.document;
    chain
        .iter()
        .copied()
        .filter(|id| {
            doc.feature(*id)
                // Konstruktionsebenen (Skizzen 6) und -achsen erzeugen wie Skizzen keinen Körper.
                .is_some_and(|f| {
                    !matches!(
                        f.kind,
                        FeatureKind::Sketch(_)
                            | FeatureKind::Plane(_)
                            | FeatureKind::Axis(_)
                            | FeatureKind::Point(_)
                            | FeatureKind::Ucs(_)
                    )
                })
        })
        .min()
}

/// Doppelklick auf einen Schritt: wählt ihn und öffnet seine Einstellungen wie ein Doppelklick
/// im Feature-Baum (`browser::edit`); eine Skizze öffnet sich zum Bearbeiten, sonst der
/// Dialog „Bearbeiten“ ([`crate::workspace::DocTab::open_edit`]). Das geht auch bei
/// zurückgesetzten Schritten: Der Marker springt vorübergehend hinter den Schritt und kehrt beim
/// Bestätigen oder Abbrechen zurück (Spec §4.10); die abhängigen Schritte rechnet das Dokument
/// beim Übernehmen neu. In einer alten Version geschieht nichts.
pub fn open_step(ws: &mut Workspace, id: FeatureId) {
    let tab = ws.active_tab_mut();
    if tab.read_only {
        return;
    }
    crate::browser::edit(&mut tab.state, id);
    if let Some(id) = tab.state.edit_request.take() {
        let dir = ws.exchange_dir.clone();
        ws.active_tab_mut().open_edit_in(id, dir);
    }
}
