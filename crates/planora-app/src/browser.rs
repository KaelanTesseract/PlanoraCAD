//! Feature-Baum als Körper-Übersicht: oben das Dokument, darunter die Ordner „Körper“ (je
//! Körper eine Zeile mit Auge und einem Quadrat in der Körperfarbe der Verlaufsleiste),
//! „Skizzen“, „Zeichnungen“ und „Ursprung“; Kontextmenü je Zeile. Die einzelnen Schritte stehen
//! in der Verlaufsleiste ([`crate::history_bar`]). Die Zustandsfunktionen (Löschen mit Folgen,
//! Unterdrücken, globaler Marker) sind ohne Oberfläche testbar.

use crate::construct_object::{ConstructKind, ConstructObject};
use crate::dialog::{Dialog, DialogSize};
use crate::find_in::FindRow;
use crate::icons::{FeatureIcon, Icon, IconSource, paint_feature_icon, paint_source};
use crate::plane_dialog::PlaneClick;
use crate::selection::SelectMode;
use crate::sketch_state::ProjectFilter;
use crate::state::{
    AppState, AxisPick, IncludePick, PickFilter, PointPick, ProjectTarget, SketchRequest,
};
use crate::theme;
use egui::{Color32, Sense, vec2};
use planora_drawing::BodyKey;
use planora_feature::planes::{PlaneBase, StdAxis};
use planora_feature::{
    BodyRef, DirectionRef, FeatureId, FeatureKind, FeatureStatus, GroupItem, NamedViewId,
    SelectionSetId, SketchGroupId, SketchPlane, StandardPlane, UcsPart,
};
use planora_i18n::tr;
use planora_plugin_host::runtime::TreeEvent;
use planora_render::{Pick, ViewFace};
use std::collections::{HashMap, HashSet};

/// Zeilenhöhe (Graphit: 24).
const ROW_HEIGHT: f32 = theme::ROW_H;
/// Einrückung der Zeilen unter einem Eintrag (Ansichten unter ihrer Zeichnung).
const BODY_INDENT: f32 = 22.0;
/// Einrückung des Inhalts eines Ordners.
const FOLDER_INDENT: f32 = 14.0;
/// Abstand zwischen Name und Status in einer Zeile.
const STATUS_GAP: f32 = 10.0;
/// Größe der Zeilensymbole.
const ICON_SIZE: f32 = 16.0;
/// Größe des Warnzeichens an einer Skizzenzeile mit Warnung, als Anteil der Symbolgröße.
const WARN_BADGE: f32 = 0.7;
/// Größe des Pfeils vor einem Ordner.
const CARET: f32 = 8.0;
/// Breite des Auges vor einer Körperzeile und Größe seines Symbols.
const EYE_W: f32 = 20.0;
const EYE_ICON: f32 = 14.0;
/// Deckkraft des Auges, das eine ausgeblendete Gruppe verdeckt.
const COVERED_EYE: f32 = 0.5;
/// Kantenlänge des Farbquadrats einer Körperzeile.
const SWATCH: f32 = 10.0;
/// Rot für Fehler im dunklen Thema (Wert aus der Palette); die Oberfläche nutzt `error_color`.
pub const ERROR_COLOR: Color32 = theme::DARK.error;

/// Fehlerfarbe des Themas.
pub fn error_color(dark: bool) -> Color32 {
    theme::palette(dark).error
}

fn tree_ink_id() -> egui::Id {
    egui::Id::unique("planora-browser-tree-ink")
}

/// Schriftfarben des durchsichtigen Baums, solange [`show_in_panel`] zeichnet, sonst `None`.
fn tree_ink(ui: &egui::Ui) -> Option<theme::TreeInk> {
    ui.ctx().data(|d| d.get_temp(tree_ink_id()))
}

/// Schrift- und Symbolfarbe einer Zeile: aktiv (gewählt, überfahren, Ordner) oder in Ruhe. Sonst
/// wie [`crate::icons::stroke_color`], im durchsichtigen Baum aus [`theme::tree_ink`].
pub(crate) fn row_ink(ui: &egui::Ui, active: bool) -> Color32 {
    match tree_ink(ui) {
        Some(i) if active => i.active,
        Some(i) => i.rest,
        None => crate::icons::stroke_color(ui.visuals().dark_mode, active),
    }
}

/// Fehlerfarbe einer Zeile: sonst [`error_color`], im durchsichtigen Baum aus
/// [`theme::tree_ink`].
pub(crate) fn row_error(ui: &egui::Ui) -> Color32 {
    tree_ink(ui).map_or_else(|| error_color(ui.visuals().dark_mode), |i| i.error)
}
/// Kurze Statustexte rechts in den Zeilen.
fn status_words() -> [String; 4] {
    [
        tr!("tree-status-error"),
        tr!("tree-status-skipped"),
        tr!("tree-status-suppressed"),
        tr!("tree-status-not-computed"),
    ]
}

// ---- Zustandsfunktionen -----------------------------------------------------------------------

/// Was „Löschen“ für ein Feature bedeutet: das Feature selbst, die abhängigen Features (in
/// der Reihenfolge der Zeitleiste) und ihre Anzeigenamen „„Name“ (Art)“.
#[derive(Clone, Debug, PartialEq)]
pub struct DeletePlan {
    pub target: FeatureId,
    /// Alle gewählten Ziele in Listenordnung (bei einem Ziel nur `target`); `target` ist das erste.
    pub targets: Vec<FeatureId>,
    pub dependents: Vec<FeatureId>,
    pub names: Vec<(String, FeatureKind)>,
    /// Name des Features selbst.
    pub target_name: String,
    /// Hinweis zu Skizzen auf Flächen, die nicht mitgelöscht werden, aber danach woanders
    /// liegen können (siehe [`delete_plan`]).
    pub note: Option<Vec<String>>,
    /// Kopien, die nur entfernt werden ([`crate::body_delete`]); ihre Namen stehen mit in
    /// `target_name`.
    pub remove: Vec<BodyRef>,
}

impl DeletePlan {
    /// Text der Rückfrage.
    pub fn text(&self) -> String {
        let mut t = if self.dependents.is_empty() {
            tr!("tree-delete-single", name = self.target_name.as_str())
        } else {
            let list: Vec<String> = self
                .names
                .iter()
                .map(|(name, kind)| {
                    tr!("tree-plan-item", name = name.as_str(), kind = kind.label())
                })
                .collect();
            tr!(
                "tree-delete-with-dependents",
                name = self.target_name.as_str(),
                count = self.dependents.len(),
                list = list.join(", ")
            )
        };
        if let Some(sketches) = &self.note {
            let quoted: Vec<String> = sketches
                .iter()
                .map(|n| tr!("tree-quoted-name", name = n.as_str()))
                .collect();
            t.push_str("\n\n");
            t.push_str(&tr!("tree-face-note", names = quoted.join(", ")));
        }
        t
    }

    /// Ist eine Rückfrage nötig? Ja, wenn mehr als das Feature selbst gelöscht wird oder ein
    /// Hinweis zu Skizzen auf Flächen besteht.
    pub fn needs_confirmation(&self) -> bool {
        !self.dependents.is_empty() || self.note.is_some()
    }
}

/// Plant das Löschen von `id` (ändert nichts). Eine Skizze auf einer Fläche hängt nur von dem
/// Feature ab, das die Fläche erzeugt hat (Marke der Fläche), nicht von späteren Operationen
/// wie Vereinigen oder Verschieben: Wird eine solche Operation gelöscht, bleibt die Skizze und
/// liegt danach auf der Fläche des ursprünglichen Körpers. Das nennt der Hinweis.
pub fn delete_plan(state: &AppState, id: FeatureId) -> DeletePlan {
    let doc = &state.document;
    let dependents = doc.dependents(id);
    let label = |f: &planora_feature::Feature| (f.name.clone(), f.kind.clone());
    let names = dependents
        .iter()
        .filter_map(|d| doc.feature(*d))
        .map(label)
        .collect();
    let target_name = doc.feature(id).map_or_else(String::new, |f| f.name.clone());
    let operation = doc.feature(id).is_some_and(|f| {
        matches!(
            f.kind,
            FeatureKind::Boolean { .. }
                | FeatureKind::Move { .. }
                | FeatureKind::MoveBodies(_)
                | FeatureKind::ScaleBodies(_)
                | FeatureKind::Verrunden { .. }
                | FeatureKind::Hole(_)
                | FeatureKind::Shell(_)
                | FeatureKind::OffsetFaces(_)
                | FeatureKind::Thread(_)
                | FeatureKind::ReplaceFaces(_)
                | FeatureKind::MoveFaces(_)
                | FeatureKind::Combine(_)
                | FeatureKind::SplitBody(_)
                | FeatureKind::SplitFace(_)
                | FeatureKind::Taper(_)
                | FeatureKind::SilhouetteSplit(_)
        )
    });
    let note = if operation {
        let start = doc.index_of(id).unwrap_or(0);
        let face_sketches: Vec<String> = doc.features()[start..]
            .iter()
            .filter(|f| !dependents.contains(&f.id))
            .filter(|f| {
                matches!(&f.kind, FeatureKind::Sketch(s) if matches!(s.plane, SketchPlane::OnFace(_)))
            })
            .map(|f| f.name.clone())
            .collect();
        (!face_sketches.is_empty()).then_some(face_sketches)
    } else {
        None
    };
    DeletePlan {
        target: id,
        targets: vec![id],
        dependents,
        names,
        target_name,
        note,
        remove: Vec::new(),
    }
}

/// Plant das Löschen mehrerer Schritte auf einmal (ändert nichts): die vorhandenen Ziele in
/// Listenordnung, dazu alle Abhängigen, die nicht selbst Ziel sind. Bei einem Ziel gleich
/// [`delete_plan`].
pub fn delete_plan_many(state: &AppState, ids: &[FeatureId]) -> DeletePlan {
    let doc = &state.document;
    let mut targets: Vec<FeatureId> = ids
        .iter()
        .copied()
        .filter(|id| doc.feature(*id).is_some())
        .collect();
    targets.sort_by_key(|id| doc.index_of(*id));
    targets.dedup();
    if targets.len() <= 1 {
        return delete_plan(state, targets.first().copied().unwrap_or(FeatureId(0)));
    }
    let singles: Vec<DeletePlan> = targets.iter().map(|t| delete_plan(state, *t)).collect();
    let mut dependents: Vec<FeatureId> = singles
        .iter()
        .flat_map(|p| p.dependents.iter().copied())
        .filter(|d| !targets.contains(d))
        .collect();
    dependents.sort_by_key(|id| doc.index_of(*id));
    dependents.dedup();
    let names = dependents
        .iter()
        .filter_map(|d| doc.feature(*d))
        .map(|f| (f.name.clone(), f.kind.clone()))
        .collect();
    let target_name = singles
        .iter()
        .map(|p| p.target_name.as_str())
        .collect::<Vec<_>>()
        .join(", ");
    let mut note: Vec<String> = singles
        .iter()
        .filter_map(|p| p.note.clone())
        .flatten()
        .collect();
    note.dedup();
    DeletePlan {
        target: targets[0],
        targets,
        dependents,
        names,
        target_name,
        note: (!note.is_empty()).then_some(note),
        remove: Vec::new(),
    }
}

/// Wie [`delete_plan_many`]; dazu werden die Kopien `remove` entfernt.
fn delete_plan_with(state: &AppState, ids: &[FeatureId], remove: &[BodyRef]) -> DeletePlan {
    let mut plan = delete_plan_many(state, ids);
    for r in remove {
        plan.target_name.push_str(", ");
        plan.target_name.push_str(&state.body_ref_name(*r));
    }
    plan.remove = remove.to_vec();
    plan
}

/// Führt einen Löschplan aus (das Feature samt Folgen) und schließt die Rückfrage.
///
/// Die Rückfrage kann veraltet sein (etwa weil inzwischen eine Skizze eine Kante des Features
/// kopiert hat). Deshalb wird eine offene Skizze erst beendet und der Plan neu berechnet:
/// Weichen die Folgen vom gezeigten Plan ab, wird nichts gelöscht und die Rückfrage zeigt die
/// neue Liste.
pub fn apply_delete(state: &mut AppState, plan: &DeletePlan) -> Result<(), String> {
    state.message = None;
    if state.document.feature(plan.target).is_none() {
        state.pending_delete = None;
        return state.fail(tr!("tree-feature-gone"));
    }
    leave_edit_to_delete(state, &[])?;
    if let Err(e) = state.end_sketch_before_delete(plan.target) {
        state.pending_delete = None;
        return Err(e);
    }
    let current = delete_plan_with(state, &plan.targets, &plan.remove);
    if current.dependents != plan.dependents || current.note != plan.note {
        state.pending_delete = Some(current);
        return state.fail(tr!("tree-plan-changed"));
    }
    state.pending_delete = None;
    // Die Kennungen finden die Kopien nach dem Löschen wieder (oder nicht, wenn sie mitgingen).
    let copies: Vec<_> = plan
        .remove
        .iter()
        .map(|r| state.document.body_key(*r))
        .collect();
    // Alles in einem Bild: ein Rückgängig-Schritt. Ein Ziel kann schon als Folge eines früheren
    // gegangen sein.
    // Scheitert ein Teil, bleibt alles stehen.
    let before = state.document.snapshot();
    let done = delete_parts(state, &plan.targets, &copies);
    if let Err(e) = done {
        let _ = state.document.restore(before);
        state.refresh();
        return state.fail(e);
    }
    Ok(())
}

/// Löscht die Schritte `targets` und entfernt danach die übrigen Körper `copies`.
fn delete_parts(
    state: &mut AppState,
    targets: &[FeatureId],
    copies: &[BodyKey],
) -> Result<(), String> {
    for target in targets {
        if state.document.feature(*target).is_some() {
            state.delete_feature_with_dependents(*target)?;
        }
    }
    if copies.is_empty() {
        return Ok(());
    }
    let left = state.visible_with_keys(copies);
    state.remove_body_refs(&left)
}

/// „Löschen“ für sichtbare Körper: die Schritte, die sie erzeugt haben; eine von mehreren Kopien
/// eines Schritts wird nur entfernt ([`crate::body_delete`]). Mit einer gemeinsamen Rückfrage,
/// wenn etwas davon abhängt.
pub fn request_delete_bodies(state: &mut AppState, bodies: &[BodyRef]) {
    let Ok(bodies) = leave_edit_to_delete(state, bodies) else {
        return;
    };
    let parts = crate::body_delete::split(state, &bodies);
    if !parts.remove.is_empty()
        && let Some(why) = state.insert_lock()
    {
        // Das Entfernen einer Kopie ist ein neuer Schritt.
        state.message = Some(why);
        return;
    }
    if parts.remove.is_empty() {
        request_delete_many(state, &parts.steps);
    } else if parts.steps.is_empty() {
        state.message = None;
        let _ = state.remove_body_refs(&parts.remove);
    } else {
        request_delete_with(state, &parts.steps, &parts.remove);
    }
}

/// „Löschen“ für eine gemischte Auswahl aus Körpern und den Schritten `steps` (Ebenen, Achsen,
/// Punkte, Skizzen …): alles zusammen, ein Rückgängig-Schritt. Wie in Fusion ohne Rückfrage
/// (4832), solange nichts verschwindet, das nicht gewählt ist.
pub fn request_delete_mixed(state: &mut AppState, steps: &[FeatureId], bodies: &[BodyRef]) {
    let Ok(bodies) = leave_edit_to_delete(state, bodies) else {
        return;
    };
    let parts = crate::body_delete::split(state, &bodies);
    if !parts.remove.is_empty()
        && let Some(why) = state.insert_lock()
    {
        state.message = Some(why);
        return;
    }
    let ids: Vec<FeatureId> = steps.iter().chain(&parts.steps).copied().collect();
    request_delete_with(state, &ids, &parts.remove);
}

/// Löschen beendet eine Bearbeitung wie jeder andere Befehl ([`AppState::leave_edit`]) und
/// liefert `bodies` in ihrem Stand danach. Eine offene Skizze endet erst, wenn feststeht, ob sie
/// mit gelöscht wird; ein Plug-in behält seine Bearbeitung.
fn leave_edit_to_delete(state: &mut AppState, bodies: &[BodyRef]) -> Result<Vec<BodyRef>, String> {
    if state.open_sketch_id().is_some() || state.insert_lock().is_some() {
        return Ok(bodies.to_vec());
    }
    state.leave_edit_with(bodies)
}

/// „Entfernen“ im Kontextmenü einer Körperzeile, für die Körper an den Stellen `bodies`.
#[doc(hidden)]
pub fn remove_rows(state: &mut AppState, bodies: Vec<usize>) {
    state.set_body_selection(bodies);
    state.message = None;
    // Einen Fehler zeigt die Statuszeile (`message`).
    let _ = state.remove_bodies();
}

/// „Löschen“ für mehrere Schritte: wie [`request_delete`], mit einer gemeinsamen Rückfrage.
pub fn request_delete_many(state: &mut AppState, ids: &[FeatureId]) {
    let plan = delete_plan_many(state, ids);
    if plan.targets.len() <= 1 {
        if let Some(id) = plan.targets.first() {
            request_delete(state, *id);
        }
        return;
    }
    request_delete_with(state, ids, &[]);
}

fn request_delete_with(state: &mut AppState, ids: &[FeatureId], remove: &[BodyRef]) {
    if leave_edit_to_delete(state, &[]).is_err() {
        return;
    }
    let plan = delete_plan_with(state, ids, remove);
    state.message = None;
    // Eine offene Skizze, die mit gelöscht wird, bleibt offen; sonst wird sie genau einmal
    // beendet (scheitert das, bleibt alles unverändert und die Skizze offen).
    let open = state.open_sketch_id();
    let goes = open.is_some_and(|o| plan.targets.contains(&o) || plan.dependents.contains(&o));
    if !goes && state.close_sketch_as_step().is_err() {
        return;
    }
    let plan = delete_plan_with(state, ids, remove);
    if plan.needs_confirmation() {
        state.pending_delete = Some(plan);
    } else {
        let _ = apply_delete(state, &plan);
    }
}

/// „Unterdrücken“/„Aktivieren“ für mehrere Schritte in einem Zug (ein Rückgängig-Schritt).
/// Betrifft es die geöffnete Skizze, bleibt alles unverändert.
pub fn set_suppressed_many(
    state: &mut AppState,
    ids: &[FeatureId],
    suppressed: bool,
) -> Result<(), String> {
    state.message = None;
    let ids: Vec<FeatureId> = ids
        .iter()
        .copied()
        .filter(|id| state.document.feature(*id).is_some())
        .collect();
    for id in &ids {
        state.end_sketch_for(Some(*id))?;
    }
    // Eine Neuberechnung und ein Zähler für alle; der Rückgängig-Stand kommt aus dem Dokument.
    if let Err(e) = state.document.set_suppressed_many(&ids, suppressed) {
        state.refresh();
        return state.fail(e.to_string());
    }
    state.refresh();
    Ok(())
}

/// Umschalten für mehrere Schritte: sind alle unterdrückt, werden alle aktiviert, sonst werden
/// alle unterdrückt (ein Rückgängig-Schritt). Abhängige werden wie bisher übersprungen, nicht
/// mitunterdrückt (Spec A10).
pub fn toggle_suppress_many(state: &mut AppState, ids: &[FeatureId]) -> Result<(), String> {
    let known: Vec<FeatureId> = ids
        .iter()
        .copied()
        .filter(|id| state.document.feature(*id).is_some())
        .collect();
    if known.is_empty() {
        return Ok(());
    }
    let all_suppressed = known
        .iter()
        .all(|id| state.document.feature(*id).is_some_and(|f| f.suppressed));
    set_suppressed_many(state, &known, !all_suppressed)
}

/// „Löschen“ im Kontextmenü: beendet eine offene Skizze, die nicht mitgelöscht wird (damit
/// Kantenkopien aus ihrem Entwurf als Folgen erscheinen), plant das Löschen und löscht sofort,
/// wenn es keine Folgen gibt; sonst steht die Rückfrage in `pending_delete`.
pub fn request_delete(state: &mut AppState, id: FeatureId) {
    if state.document.feature(id).is_none() || leave_edit_to_delete(state, &[]).is_err() {
        return;
    }
    state.message = None;
    if state.end_sketch_before_delete(id).is_err() {
        return;
    }
    let plan = delete_plan(state, id);
    if plan.needs_confirmation() {
        state.pending_delete = Some(plan);
    } else {
        let _ = apply_delete(state, &plan);
    }
}

/// „Unterdrücken“/„Aktivieren“. Betrifft es die geöffnete Skizze, bleibt alles unverändert
/// („Zuerst die Skizze fertig stellen“); eine andere offene Skizze wird vorher beendet.
pub fn toggle_suppress(state: &mut AppState, id: FeatureId) -> Result<(), String> {
    state.message = None;
    let Some(suppressed) = state.document.feature(id).map(|f| f.suppressed) else {
        return state.fail(tr!("tree-feature-gone"));
    };
    state.end_sketch_for(Some(id))?;
    if let Err(e) = state.document.set_suppressed(id, !suppressed) {
        return state.fail(e.to_string());
    }
    state.refresh();
    Ok(())
}

/// Globaler Marker hinter `id` (ohne eigene Bedienung im Baum; die Zeitleiste setzt ihn).
pub fn roll_back_to(state: &mut AppState, id: FeatureId) -> Result<(), String> {
    state.message = None;
    let Some(idx) = state.document.index_of(id) else {
        return state.fail(tr!("tree-feature-gone"));
    };
    state.end_sketch_for(Some(id))?;
    set_marker(state, idx + 1)
}

/// „Zum Ende“: alle Features werden wieder berechnet.
pub fn roll_to_end(state: &mut AppState) -> Result<(), String> {
    state.message = None;
    state.end_sketch_for(None)?;
    set_marker(state, state.document.features().len())
}

fn set_marker(state: &mut AppState, n: usize) -> Result<(), String> {
    // Während ein Schritt bearbeitet wird, gehört der Marker der Bearbeitung (Spec §4.10).
    if let Some(why) = state.edit_lock() {
        return state.fail(why);
    }
    if let Err(e) = state.document.set_marker(n) {
        return state.fail(e.to_string());
    }
    state.refresh();
    Ok(())
}

/// Übernimmt den Namen aus dem Fenster „Umbenennen“. Bei einem ungültigen Namen bleibt das
/// Fenster offen (die Meldung steht in `message`).
pub fn apply_rename(state: &mut AppState) -> Result<(), String> {
    let Some((id, name)) = state.rename_draft.take() else {
        return Ok(());
    };
    // Ein Rest aus einem abgebrochenen Fenster gilt nie einem anderen Schritt.
    let copy = state.rename_copy.take().filter(|r| r.feature == id);
    let renamed = match copy {
        Some(r) => state.rename_body_ref(r, name.trim()),
        None => state.rename_feature(id, name.trim()),
    };
    match renamed {
        Ok(()) => {
            state.message = None;
            Ok(())
        }
        Err(e) => {
            state.rename_draft = Some((id, name));
            state.rename_copy = copy;
            Err(e)
        }
    }
}

/// Warnung der Skizzenzeile `id` im Browser (Hinweistext neben dem Warnzeichen): die Warnung
/// des Features bei sonst gelungener Berechnung, etwa verlorener Bezug einer Projektion
/// (Skizzen 6).
pub fn sketch_row_warning(state: &AppState, id: FeatureId) -> Option<String> {
    state
        .document
        .feature(id)
        .and_then(|f| f.warning())
        .map(str::to_string)
}

/// Hat die Skizzenzeile `id` das rote Schloss (Skizzen 11a, A4)? Für die offene Skizze zählt der
/// Bericht der Sitzung (er folgt jeder Änderung), sonst der letzte Rechenstand des Features. Die
/// Zeitleiste zeigt kein Schloss.
pub fn sketch_row_locked(state: &AppState, id: FeatureId) -> bool {
    if let Some(se) = state.sketch_session.as_ref().filter(|s| s.sketch == id)
        && let Some(r) = &se.last_report
        && let Some(sk) = state.session_sketch()
    {
        return sk.is_locked(r);
    }
    state
        .document
        .feature(id)
        .is_some_and(|f| f.sketch_locked())
}

/// Text für die Statuszeile: der Fehler des ersten Features mit Status `Error`.
pub fn status_text(state: &AppState) -> Option<String> {
    state
        .document
        .features()
        .iter()
        .find_map(|f| match &f.status {
            FeatureStatus::Error(e) => Some(tr!(
                "tree-status-line",
                name = f.name.as_str(),
                error = e.as_str()
            )),
            _ => None,
        })
}

// ---- Ordner ----------------------------------------------------------------------------------

/// Ordner des Feature-Baums, von oben nach unten.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Folder {
    /// Die Körper des Dokuments (je Körper eine Zeile, nicht je Schritt).
    Bodies,
    /// Die Skizzen.
    Sketches,
    /// Die Leinwände (Skizzen 9); nur, wenn es eine gibt (wie Fusion).
    Canvases,
    /// Die Konstruktionsebenen (Skizzen 6); nur, wenn es eine gibt (wie Fusion).
    Construction,
    /// Die Analysen (Schwerpunkt, 10b); nur, wenn es eine gibt (wie Fusion).
    Analysis,
    /// Die Zeichnungen mit ihren Ansichten.
    Drawings,
    /// Die benannten Ansichten (TP 8): Oben, Vorne, Rechts, Start und die eigenen; steht immer
    /// da (wie Fusion), vor „Ursprung“. Ohne Auge.
    NamedViews,
    /// Die drei Grundebenen.
    Origin,
    /// Die Auswahlsätze (TP 8); nur, wenn es einen gibt (wie Fusion). Ohne Auge.
    SelectionSets,
}

impl Folder {
    /// Alle Ordner in der Reihenfolge des Baums.
    pub const ALL: [Folder; 9] = [
        Folder::Bodies,
        Folder::Sketches,
        Folder::Canvases,
        Folder::Construction,
        Folder::Analysis,
        Folder::Drawings,
        Folder::NamedViews,
        Folder::Origin,
        Folder::SelectionSets,
    ];

    /// Beschriftung im Baum.
    pub fn label(self) -> String {
        match self {
            Folder::Bodies => tr!("tree-folder-bodies"),
            Folder::Sketches => tr!("tree-folder-sketches"),
            Folder::Canvases => tr!("tree-folder-canvases"),
            Folder::Construction => tr!("tree-folder-construction"),
            Folder::Analysis => tr!("tree-folder-analysis"),
            Folder::Drawings => tr!("tree-folder-drawings"),
            Folder::NamedViews => tr!("tree-folder-named-views"),
            Folder::Origin => tr!("tree-folder-origin"),
            Folder::SelectionSets => tr!("tree-folder-selection-sets"),
        }
    }

    fn index(self) -> usize {
        self as usize
    }
}

/// Auf- und zugeklappte Ordner eines Tabs (steht im Zustand des Tabs, jedes Tab hat seinen
/// eigenen). Anfangs ist alles offen außer „Benannte Ansichten“ und „Ursprung“
/// (wie Fusion).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FolderState {
    open: [bool; 9],
}

impl Default for FolderState {
    fn default() -> Self {
        FolderState {
            open: [true, true, true, true, true, true, false, false, true],
        }
    }
}

impl FolderState {
    /// Ist der Ordner aufgeklappt?
    pub fn is_open(&self, f: Folder) -> bool {
        self.open[f.index()]
    }

    /// Klappt den Ordner auf (`true`) oder zu.
    pub fn set_open(&mut self, f: Folder, open: bool) {
        self.open[f.index()] = open;
    }

    /// Klappt den Ordner um.
    pub fn toggle(&mut self, f: Folder) {
        self.open[f.index()] ^= true;
    }
}

// ---- Zeichnen ---------------------------------------------------------------------------------

/// Text im Ordner „Körper“, solange es keinen Körper gibt.
pub fn empty_text() -> String {
    tr!("tree-empty")
}

/// Text im Ordner „Skizzen“, solange es keine Skizze gibt.
pub fn no_sketches() -> String {
    tr!("tree-no-sketches")
}

/// Die drei Grundebenen im Ordner „Ursprung“.
/// Name der Grundebene `p` wie im Ordner „Ursprung“.
pub fn origin_plane_name(p: StandardPlane) -> String {
    match p {
        StandardPlane::XY => tr!("tree-plane-xy"),
        StandardPlane::XZ => tr!("tree-plane-xz"),
        StandardPlane::YZ => tr!("tree-plane-yz"),
    }
}

fn planes() -> [String; 3] {
    [
        tr!("tree-plane-xy"),
        tr!("tree-plane-xz"),
        tr!("tree-plane-yz"),
    ]
}

/// Rahmen des Feldes, in dem der Baum steht (die einzige Stelle, an der er festgelegt wird):
/// das Panel, zu `percent` Prozent durchsichtig (Einstellungen → Darstellung).
pub fn tree_frame(dark: bool, percent: u8) -> egui::Frame {
    theme::panel_frame_translucent(dark, percent)
}

/// Wie [`show_with`] im durchsichtigen Panel: hinter alle Zeilen (vom Kopf bis zur letzten
/// Zeile) kommt die Mindestfläche aus [`theme::row_backing`], damit die Schrift über jedem
/// 3D-Hintergrund lesbar bleibt. Der freie Platz darunter und die Ränder bleiben durchsichtig.
pub fn show_in_panel(ui: &mut egui::Ui, state: &mut AppState, read_only: bool, percent: u8) {
    let dark = ui.visuals().dark_mode;
    let backing = theme::row_backing(dark, percent);
    // Platz in der Zeichenliste vor den Zeilen; gefüllt wird, wenn ihre Höhe feststeht.
    let slot = ui.painter().add(egui::Shape::Noop);
    let top = ui.cursor().min;
    // Kräftigere Schrift im durchsichtigen Baum: Zeilen holen sie über [`row_ink`] und
    // [`row_error`], schwacher Text (auch `ui.weak`) über den Stil. Danach gilt wieder alles wie
    // beim Aufrufer.
    let tree = theme::tree_ink(dark);
    let saved = ui.style().clone();
    ui.style_mut().visuals.weak_text_color = Some(tree.weak);
    ui.ctx().data_mut(|d| d.insert_temp(tree_ink_id(), tree));
    show_with(ui, state, read_only);
    ui.ctx()
        .data_mut(|d| d.remove::<theme::TreeInk>(tree_ink_id()));
    ui.set_style(saved);
    if backing != Color32::TRANSPARENT {
        let rect = egui::Rect::from_min_max(
            top,
            egui::pos2(ui.max_rect().right(), ui.min_rect().bottom()),
        );
        ui.painter().set(
            slot,
            egui::epaint::RectShape::filled(rect, theme::RADIUS_SM, backing),
        );
    }
}

/// Befehl aus einer Zeile (wird nach dem Zeichnen ausgeführt).
enum Action {
    Select(FeatureId),
    /// „In Fenster suchen“ bzw. „In Zeitachse suchen“ einer Zeile (TP 8 E3, Spec §8).
    Find(crate::find_in::FindRow, crate::find_in::FindIn),
    /// Körperzeile: Spitze für die Verlaufsleiste und, falls sichtbar, Index in `bodies`.
    SelectBody(FeatureId, Option<usize>),
    ToggleHidden(usize),
    /// „Isolieren“ im Kontextmenü eines Körpers: diese Körper (Indizes in `bodies`).
    Isolate(Vec<usize>),
    /// „Isolierung aufheben“ im Kontextmenü des isolierten Körpers.
    Unisolate,
    /// „Auswählbar/Nicht auswählbar“ (Spec §8): Körper (Indizes in `bodies`) und Features.
    ToggleSelectable(Vec<usize>, Vec<FeatureId>),
    /// „Löschen“ an der Zeile einer Kopie ([`request_delete_bodies`]).
    DeleteBody(BodyRef),
    /// „Entfernen“ für die Körper (Indizes in `bodies`).
    RemoveBodies(Vec<usize>),
    /// „Verschieben/Kopieren“ für die Körper (Indizes in `bodies`).
    MoveBodies(Vec<usize>),
    /// „Maßstab“ für die Körper (Indizes in `bodies`).
    ScaleBodies(Vec<usize>),
    /// „Ausrichten“ im Kontextmenü dieses Körpers.
    AlignBody(usize),
    /// Auge einer Skizze oder Konstruktionsebene (Handtest Skizzen 6).
    ToggleFeatureHidden(FeatureId),
    /// Haken „Maße anzeigen“ im Kontextmenü einer fertigen Skizze.
    ToggleSketchDimensions(FeatureId),
    /// Pfeil eines Benutzerkoordinatensystems: auf- oder zuklappen (nur die Ansicht).
    FoldUcs(FeatureId),
    /// Klick auf ein Kind eines Benutzerkoordinatensystems.
    SelectUcsPart(FeatureId, UcsPart),
    /// Auge eines Kinds eines Benutzerkoordinatensystems.
    ToggleUcsPart(FeatureId, UcsPart),
    /// „Skizze erstellen“ auf einer Kinderebene eines Benutzerkoordinatensystems.
    SketchOnUcsPlane(FeatureId, StandardPlane),
    /// Auge einer Grundebene im Ordner „Ursprung“.
    ToggleOrigin(StandardPlane),
    /// Auge am Kopf eines Ordners.
    ToggleFolder(Folder),
    /// Klick auf eine Grundebene im Ordner „Ursprung“.
    SelectOrigin(StandardPlane),
    /// „Skizze erstellen“ auf einer Grundebene.
    SketchOnOrigin(StandardPlane),
    Fold(Folder),
    Edit(FeatureId),
    Rename(FeatureId),
    /// Einen kopierten Körper umbenennen (nicht seinen Schritt).
    RenameCopy(BodyRef),
    ToggleSuppress(FeatureId),
    Extrude(FeatureId),
    Revolve(FeatureId),
    Delete(FeatureId),
    /// „Skizze erstellen“ auf einer Konstruktionsebene.
    SketchOnPlane(FeatureId),
    /// Grundebene für das aktive Feld eines Ebenen-Fensters oder für „Skizzenebene neu
    /// festlegen“.
    PickStandard(StandardPlane),
    /// „Skizzenebene neu festlegen“ für diese Skizze (Wahlmodus).
    RedefinePlane(FeatureId),
    /// „Verlorene Projektionen verwalten“ dieser Skizze (Skizzen 11a).
    ManageLostProjections(FeatureId),
    /// „Als DXF speichern“ dieser Skizze (Skizzen 11b); ändert das Dokument nicht.
    SaveAsDxf(FeatureId),
    /// Material auf eine Körperzeile gezogen (10b): Index in `bodies` und Material.
    AssignMaterial(usize, planora_material::Material),
    /// Material auf den Dokumentknoten gezogen: Standardmaterial des Dokuments.
    DefaultMaterial(planora_material::Material),
    /// „Physisches Material …“ im Kontextmenü eines Körpers: Körper wählen, Fenster öffnen.
    OpenMaterial(FeatureId, Option<usize>),
    /// „Material entfernen“ bzw. „Standardmaterial entfernen“ (Spec §6).
    RemoveMaterial(crate::material_dialog::MaterialRemoval),
    /// Erscheinungsbild auf eine Körperzeile gezogen (Task 5): Index in `bodies`.
    AssignAppearance(usize, planora_material::Appearance),
    /// „Erscheinungsbild …“ im Kontextmenü eines Körpers: Körper wählen, Fenster öffnen.
    OpenAppearance(FeatureId, Option<usize>),
    /// „Erscheinungsbild entfernen“ (Körper und ihre Flächen).
    RemoveAppearance(Vec<planora_drawing::BodyKey>),
    /// Zeile im Ordner „Analyse“ (10b): wählen, Auge, Bearbeiten, Umbenennen, Löschen.
    SelectAnalysis(u32),
    ToggleAnalysis(u32),
    EditAnalysis(u32),
    RenameAnalysis(u32),
    DeleteAnalysis(u32),
    /// Strg-Klick auf eine Körperzeile (R4): Körper in die Mehrfachauswahl oder heraus.
    ToggleBody(usize),
    /// „Eigenschaften“ im Kontextmenü eines Körpers: für die Auswahl, wenn er dazugehört, sonst
    /// den Körper wählen; dann das Fenster.
    OpenProperties(FeatureId, Option<usize>),
    /// „Kalibrieren“ dieser Leinwand (Klickmodus in der Ansicht).
    Calibrate(FeatureId),
    /// Strg-Klick auf eine Skizzenzeile: in die Mehrfachwahl oder heraus (Skizzen 11b).
    ToggleSketch(FeatureId),
    /// Strg-Klick auf eine Konstruktionsebene, -achse oder einen -punkt: in die Auswahl oder
    /// heraus, neben Körpern und Skizzen (4832).
    ToggleStep(FeatureId),
    /// Klick auf eine Gruppenzeile.
    SelectGroup(SketchGroupId),
    /// Pfeil einer Gruppenzeile: auf- oder zuklappen (nur die Ansicht).
    FoldGroup(SketchGroupId),
    /// Auge einer Gruppe.
    ToggleGroupHidden(SketchGroupId),
    /// „Gruppe erstellen“ aus dem Menü dieser Skizzenzeile.
    CreateGroup(FeatureId),
    /// „Umbenennen“ einer Gruppe.
    RenameGroup(SketchGroupId),
    /// „Gruppe auflösen“ oder „Löschen“ einer Gruppe.
    Ungroup(SketchGroupId),
    /// Abgelegt nach dem Ziehen: in diese Gruppe (`None`: oben in den Ordner „Skizzen“).
    MoveToGroup(GroupItem, Option<SketchGroupId>),
    /// „Daten entfernen …“ am Knoten eines fehlenden Plug-ins (Kennung); die Rückfrage stellt
    /// der Arbeitsbereich.
    RemovePluginData(String),
    /// Zweig eines Plug-in-Baums auf- oder zuklappen (Schlüssel `PluginTreeNode::fold`).
    PluginFold(u64),
    /// Klick auf eine Auswahlsatz-Zeile oder „Auswählen“ (TP 8): Inhalt wählen.
    SelectSet(SelectionSetId, SelectMode),
    /// „Aktualisieren“: Inhalt durch die aktuelle Auswahl ersetzen.
    UpdateSet(SelectionSetId),
    /// „Umbenennen“: Namensfeld in der Zeile.
    RenameSet(SelectionSetId),
    /// „Löschen“ eines Auswahlsatzes (nur der Satz).
    DeleteSet(SelectionSetId),
    /// Enter im Namensfeld eines Auswahlsatzes.
    CommitSetRename,
    /// Esc oder Fokusverlust ohne Enter im Namensfeld.
    CancelSetRename,
    /// „Neue benannte Ansicht“ (Ordnermenü): Kamera speichern, Name in der Zeile bearbeiten.
    NewNamedView,
    /// „Anwenden“ oder Doppelklick auf eine eigene benannte Ansicht.
    ApplyNamedView(NamedViewId),
    /// „Anwenden“ oder Doppelklick auf Oben, Vorne oder Rechts.
    ApplyStandardView(ViewFace),
    /// „Anwenden“ oder Doppelklick auf Start.
    ApplyHome,
    /// „Umbenennen“ einer eigenen benannten Ansicht: Namensfeld in der Zeile.
    RenameNamedView(NamedViewId),
    /// „Löschen“ einer eigenen benannten Ansicht.
    DeleteNamedView(NamedViewId),
    /// Enter im Namensfeld einer benannten Ansicht.
    CommitNamedViewRename,
    /// Esc oder Fokusverlust ohne Enter im Namensfeld einer benannten Ansicht.
    CancelNamedViewRename,
    /// „Aktuelle Ansicht als Start festlegen“ (mit Einpassen oder festem Abstand).
    SetHome(bool),
    /// „Start zurücksetzen“.
    ResetHome,
    /// „Auswahlsatz erstellen“ im Kontextmenü eines Körpers: Gehört er nicht zur Auswahl, wird
    /// er erst gewählt (wie „Eigenschaften“).
    CreateSetFromBody(FeatureId, Option<usize>),
    /// „Auswahlsatz erstellen“ im Kontextmenü einer Ebene, Achse, Leinwand oder Grundebene: Gehört
    /// das Element nicht zur Auswahl, wird es erst gewählt.
    CreateSetFromRow(Pick),
    /// „Auswahlsatz erstellen“ im Kontextmenü einer Skizzenzeile: aus der aktuellen Auswahl (eine
    /// ganze Skizze ist kein Element eines Satzes).
    CreateSet,
    /// Klappt den Unterordner (Besitzer, Name) der Plug-in-Körper um.
    PluginBodyFolder(String, String),
    /// Klick, Auge oder Befehl auf einem Plug-in-Knoten (Task 6).
    PluginTree(crate::plugin_tree::TreeRequest),
    /// Befehl eines Plug-ins im Kontextmenü eines Körpers (Plug-in, Befehl, Ersteller des Körpers).
    PluginCommand(String, String, FeatureId),
}

/// Angaben einer Skizzenzeile (aus dem Dokument kopiert, damit danach geändert werden darf).
struct SketchRow {
    id: FeatureId,
    name: String,
    suppressed: bool,
    status: FeatureStatus,
    /// Warnung bei sonst gelungener Berechnung (Skizzen 6: verlorener Bezug einer Projektion).
    warning: Option<String>,
    /// Gerade ausgeblendet (auch über den Ordner).
    hidden: bool,
    /// Das Auge der Zeile selbst steht auf „aus“.
    own_hidden: bool,
    /// Voll bestimmt: rotes Schloss (Skizzen 11a, A4).
    locked: bool,
}

/// Angaben einer Körperzeile: ein sichtbarer Körper oder, wenn von einem Körper gerade nichts
/// zu sehen ist (unterdrückt, Fehler), seine Spitze.
struct BodyRow {
    /// Spitze des Körpers ([`planora_feature::Document::body_tips`]).
    tip: FeatureId,
    /// Ursprung des Körpers (das Feature, das ihn erzeugt hat): Ziel von Bearbeiten,
    /// Umbenennen, Unterdrücken und Löschen.
    target: FeatureId,
    /// Ist der Körper eine Kopie (TP 9), ihr Platz im Kopierschritt: Umbenennen gilt nur ihr.
    copy: Option<BodyRef>,
    /// Das Feature, das den Körper angelegt hat ([`planora_feature::Document::body_creator`],
    /// folgt auch Booleschen Operationen): die Körper-Kennung der Plug-ins (Festlegung 2).
    creator: FeatureId,
    /// Index in `bodies`, wenn der Körper sichtbar ist.
    index: Option<usize>,
    name: String,
    icon: FeatureIcon,
    color: Color32,
    /// Gerade ausgeblendet (auch über den Ordner).
    hidden: bool,
    /// Das Auge der Zeile selbst steht auf „aus“.
    own_hidden: bool,
    suppressed: bool,
    status: FeatureStatus,
    /// Angaben eines Plug-in-Körpers (Ordner, Hinweis); `None` bei Körpern des Nutzers.
    plugin: Option<RowPlugin>,
}

/// Was die Zeile eines Plug-in-Körpers über sein Plug-in weiß.
#[derive(Clone, Debug, PartialEq)]
struct RowPlugin {
    /// Kennung des Plug-ins, dem der Körper gehört.
    owner: String,
    /// Der Unterordner unter „Körper“ (`props.folder`).
    folder: Option<String>,
    /// Hinweis (Tooltip), wenn das Plug-in nicht läuft; `None`, solange es läuft.
    hint: Option<String>,
}

/// Extrusion oder Drehung, die an vorhandenen Körpern arbeitet. Eine Bohrung zählt nicht: Ihre
/// Zeile steht immer für den gebohrten Körper und trägt seinen Namen.
fn is_cut_step(kind: &FeatureKind) -> bool {
    kind.combine_data().is_some() && !matches!(kind, FeatureKind::Hole(_))
}

/// Die unterdrückten Körper, an denen der übersprungene Schritt `step` arbeiten soll (auch über
/// weitere übersprungene Schritte dazwischen). Leer, wenn `step` nicht deshalb übersprungen ist.
fn suppressed_bases(doc: &planora_feature::Document, step: FeatureId) -> Vec<BodyRef> {
    let mut found = Vec::new();
    let mut open = vec![step];
    let mut seen = HashSet::new();
    while let Some(id) = open.pop() {
        let skipped = doc
            .feature(id)
            .is_some_and(|f| matches!(f.status, FeatureStatus::Skipped(_)) && is_cut_step(&f.kind));
        if !skipped || !seen.insert(id) {
            continue;
        }
        for r in doc.consumed_by(id) {
            match doc.feature(r.feature).map(|f| &f.status) {
                Some(FeatureStatus::Suppressed) if !found.contains(&r) => found.push(r),
                _ => open.push(r.feature),
            }
        }
    }
    found
}

/// Die Körperzeilen in der Reihenfolge des Entstehens ([`planora_feature::Document::body_birthplace`]:
/// spätere Schritte ändern den Platz nicht, „Kombinieren“ steht am Platz des Zielkörpers): je
/// sichtbarem Körper eine Zeile (nach einem zurückgesetzten Vereinigen also beide
/// Eingangskörper), sonst eine Zeile für die Spitze. Ein Körper, der in einem Vereinigen
/// aufgegangen ist, erscheint nicht mehr einzeln.
fn body_rows(state: &AppState, dark: bool) -> Vec<BodyRow> {
    let doc = &state.document;
    let ends = doc.body_ends();
    // Der erste Körperschritt je Kette (Farbe), einmal je Kette gerechnet.
    let mut roots: HashMap<BodyRef, Option<FeatureId>> = HashMap::new();
    let mut root = |end: BodyRef| {
        *roots
            .entry(doc.chain_key(end))
            .or_insert_with_key(|k| crate::history_bar::body_root(state, *k))
    };
    // Je Zeile das Ende der Körperlinie und der sichtbare Körper.
    let mut lines: Vec<(BodyRef, Option<usize>)> = state
        .bodies
        .iter()
        .enumerate()
        .map(|(j, b)| (ends.end(b.source), Some(j)))
        .collect();
    let shown: HashSet<FeatureId> = lines.iter().map(|(end, _)| end.feature).collect();
    let mut hidden_tips: HashSet<FeatureId> = HashSet::new();
    for end in ends.open() {
        // Ein Schritt ohne Wirkung an einem Körper, der anders weitergeht, bekommt keine Zeile.
        let idle = doc.feature(end.feature).is_some_and(|f| {
            matches!(
                f.status,
                FeatureStatus::Suppressed | FeatureStatus::NotComputed
            )
        });
        let elsewhere = || {
            let used = doc.consumed_by(end.feature);
            used.iter().any(|r| ends.end(*r).feature != end.feature)
        };
        // Ebenso eine Anordnung oder Spiegelung ohne Ergebnis: Ihre Originale stehen schon da. Nur
        // wenn ein Körper in ihr weiterläuft, steht sie für ihn.
        let copies = || {
            let step = doc.feature(end.feature);
            step.is_some_and(|f| matches!(f.kind, FeatureKind::Pattern(_) | FeatureKind::Mirror(_)))
                && (elsewhere() || doc.consumed_by(end.feature).is_empty())
        };
        // Ein Ausschneiden oder Schneiden, das scheitert oder übersprungen wird, weil davor gar
        // kein Körper steht (der Grundkörper ist unterdrückt), hat nichts, wofür es eine Zeile
        // bräuchte.
        let no_target = || {
            doc.feature(end.feature).is_some_and(|f| {
                let stuck = match f.status {
                    FeatureStatus::Error(_) => f.kind.combine_data().is_some(),
                    FeatureStatus::Skipped(_) => is_cut_step(&f.kind),
                    _ => false,
                };
                stuck && doc.visible_bodies_before(end.feature).is_empty()
            })
        };
        // Nennt das übersprungene Ausschneiden seinen Körper ausdrücklich, endet dessen Linie bei
        // ihm: Die Zeile steht für den unterdrückten Körper selbst.
        let bases = suppressed_bases(doc, end.feature);
        if !bases.is_empty() && !shown.contains(&end.feature) {
            for base in bases {
                if hidden_tips.insert(base.feature) {
                    lines.push((base, None));
                }
            }
            continue;
        }
        if !shown.contains(&end.feature)
            && !hidden_tips.contains(&end.feature)
            && !(idle && elsewhere())
            && !copies()
            && !no_target()
        {
            hidden_tips.insert(end.feature);
            lines.push((*end, None));
        }
    }
    // Feste Reihenfolge nach der Entstehung, damit Verschieben oder Bearbeiten nicht umsortiert.
    // Ein sichtbarer Körper zählt in seinem Stand: Hinter ihm kann ein Schritt ruhen.
    lines.sort_by_cached_key(|(end, j)| {
        let shown = j.map_or(*end, |j| state.bodies[j].source);
        let born = doc.body_birthplace(shown);
        // Ohne Ergebnis und mit „Automatisch“ ist der Körper offen: hinter den, an dem der Schritt
        // liegt.
        let stuck = doc
            .feature(born.feature)
            .is_some_and(|f| f.kind.combines_bodies() && doc.body(born).is_none());
        match root(born).filter(|_| stuck) {
            Some(first) => (first, 0, Some(born.feature), *j),
            None => (born.feature, born.index, None, *j),
        }
    });
    let mut rows = Vec::new();
    for (end, visible) in lines {
        let tip = end.feature;
        let Some(tip_feature) = doc.feature(tip) else {
            continue;
        };
        let color = crate::history_bar::root_color(root(end)).get(dark);
        let mut push = |r: BodyRef, index: Option<usize>, name: String, icon: FeatureIcon| {
            let target = doc.naming_origin(r).feature;
            let suppressed = doc.feature(target).is_some_and(|f| f.suppressed);
            let status = if suppressed {
                FeatureStatus::Suppressed
            } else {
                tip_feature.status.clone()
            };
            let creator = doc.body_creator(r);
            let plugin = doc.plugin_body(creator).map(|b| RowPlugin {
                owner: b.owner.clone(),
                folder: crate::plugin_look::folder_of(b).map(str::to_string),
                hint: crate::plugin_look::missing_hint(state, b),
            });
            let copy = doc
                .feature(target)
                .is_some_and(|f| {
                    matches!(
                        f.kind,
                        FeatureKind::CopyBodies(_)
                            | FeatureKind::Pattern(_)
                            | FeatureKind::Mirror(_)
                    )
                })
                .then(|| doc.naming_origin(r));
            rows.push(BodyRow {
                tip,
                target,
                copy,
                creator,
                index,
                name,
                icon,
                color,
                hidden: index.is_some_and(|j| state.is_body_hidden(j)),
                own_hidden: index.is_some_and(|j| state.own_body_hidden(j)),
                suppressed,
                status,
                plugin,
            });
        };
        if let Some(j) = visible {
            let b = &state.bodies[j];
            push(b.source, visible, b.name.clone(), FeatureIcon::Body(b.kind));
        } else {
            let r = end;
            let origin = doc.shape_origin(r).feature;
            let name = doc
                .body_display_name(r)
                .unwrap_or_else(|| tip_feature.name.clone());
            let icon = doc
                .feature(origin)
                .map_or(FeatureIcon::of(&tip_feature.kind), |f| {
                    FeatureIcon::of(&f.kind)
                });
            push(r, None, name, icon);
        }
    }
    rows
}

/// Kurzer Statustext rechts in der Zeile, seine Farbe (`None`: normal) und der Grund für den
/// Tooltip.
fn status_view(
    status: &FeatureStatus,
    weak: Color32,
    error: Color32,
) -> (Option<String>, Option<Color32>, Option<String>) {
    let [error_word, skipped_word, suppressed_word, not_computed_word] = status_words();
    match status {
        FeatureStatus::Ok => (None, None, None),
        FeatureStatus::Error(e) => (Some(error_word), Some(error), Some(e.clone())),
        FeatureStatus::Skipped(why) => (Some(skipped_word), Some(weak), Some(why.clone())),
        FeatureStatus::Suppressed => (
            Some(suppressed_word),
            Some(weak),
            Some(tr!("tree-suppressed-hint")),
        ),
        FeatureStatus::NotComputed => (
            Some(not_computed_word),
            Some(weak),
            Some(tr!("tree-not-computed-hint")),
        ),
    }
}

fn rows_id() -> egui::Id {
    egui::Id::unique("planora-browser-rows")
}

fn folders_id() -> egui::Id {
    egui::Id::unique("planora-browser-folders")
}

fn eyes_id() -> egui::Id {
    egui::Id::unique("planora-browser-eyes")
}

fn carets_id() -> egui::Id {
    egui::Id::unique("planora-browser-carets")
}

/// Die im letzten Bild gezeichneten Dreiecke aufklappbarer Zeilen (Name der Zeile, Rechteck).
#[doc(hidden)]
pub fn caret_rects(ctx: &egui::Context) -> Vec<(String, egui::Rect)> {
    ctx.data(|d| d.get_temp(carets_id())).unwrap_or_default()
}

/// Namen und Rechtecke (volle Zeilenbreite) der im letzten Bild gezeichneten Zeilen: Körper,
/// Skizzen, Zeichnungen und Ansichten, Ebenen, Maße und Positionen, von oben nach unten (ohne
/// Dokument und Ordner, siehe [`folder_rects`]).
#[doc(hidden)]
pub fn row_rects(ctx: &egui::Context) -> Vec<(String, egui::Rect)> {
    ctx.data(|d| d.get_temp(rows_id())).unwrap_or_default()
}

/// Die im letzten Bild gezeichneten Ordnerköpfe mit ihren Rechtecken.
#[doc(hidden)]
pub fn folder_rects(ctx: &egui::Context) -> Vec<(Folder, egui::Rect)> {
    ctx.data(|d| d.get_temp(folders_id())).unwrap_or_default()
}

/// Die im letzten Bild gezeichneten Augen (Name der Körperzeile, Rechteck).
#[doc(hidden)]
pub fn eye_rects(ctx: &egui::Context) -> Vec<(String, egui::Rect)> {
    ctx.data(|d| d.get_temp(eyes_id())).unwrap_or_default()
}

fn remember<T: Clone + Send + Sync + 'static>(ui: &egui::Ui, id: egui::Id, item: T) {
    ui.ctx()
        .data_mut(|d| d.get_temp_mut_or_default::<Vec<T>>(id).push(item));
}

/// Einrückung der Zeilen unter einem Eintrag.
pub(crate) const fn body_indent() -> f32 {
    BODY_INDENT
}

/// Eine Zeile mit Symbol, Name, optionalem Zusatz hinter dem Namen und optionalem Status
/// rechts (nur wenn er neben den ganzen Namen passt, sonst im Hinweis); liefert die Antwort für
/// Klicks.
#[allow(
    clippy::too_many_arguments,
    reason = "eine Zeile hat so viele Bestandteile"
)]
pub(crate) fn row(
    ui: &mut egui::Ui,
    indent: f32,
    selected: bool,
    name: &str,
    color: Option<Color32>,
    status: Option<(&str, Color32)>,
    detail: Option<&str>,
    paint_icon: impl FnOnce(&egui::Painter, egui::Rect, Color32),
) -> egui::Response {
    row_lead(
        ui, indent, 0.0, selected, name, color, status, detail, paint_icon,
    )
}

/// Wie [`row`], mit `lead` Pixeln Platz vor dem Symbol (für Auge und Farbquadrat, die der
/// Aufrufer in die Zeile zeichnet).
#[allow(
    clippy::too_many_arguments,
    reason = "eine Zeile hat so viele Bestandteile"
)]
fn row_lead(
    ui: &mut egui::Ui,
    indent: f32,
    lead: f32,
    selected: bool,
    name: &str,
    color: Option<Color32>,
    status: Option<(&str, Color32)>,
    detail: Option<&str>,
    paint_icon: impl FnOnce(&egui::Painter, egui::Rect, Color32),
) -> egui::Response {
    let (full, response) =
        ui.allocate_exact_size(vec2(ui.available_width(), ROW_HEIGHT), Sense::click());
    remember(ui, rows_id(), (name.to_string(), full));
    let rect = egui::Rect::from_min_max(full.min + vec2(indent, 0.0), full.max);
    // Graphit: in Ruhe ohne Fläche und in text_secondary; überfahren bg_field, gewählt bg_active
    // (neutral, kein Akzent), beide mit text_primary.
    let dark = ui.visuals().dark_mode;
    let p = theme::palette(dark);
    let hovered = response.hovered() && ui.is_enabled();
    if selected {
        ui.painter()
            .rect_filled(rect, theme::RADIUS_SM, p.bg_active);
    } else if hovered {
        ui.painter().rect_filled(rect, theme::RADIUS_SM, p.bg_field);
    }
    let active = selected || hovered;
    // Text und gezeichnetes Symbol in derselben Farbe (Symbolfarbe wie bei allen Handsymbolen).
    let color = color.unwrap_or(row_ink(ui, active));
    let icon_rect = egui::Rect::from_center_size(
        egui::pos2(
            rect.min.x + theme::SPACE_2 + lead + ICON_SIZE / 2.0,
            rect.center().y,
        ),
        vec2(ICON_SIZE, ICON_SIZE),
    );
    paint_icon(ui.painter(), icon_rect, color);
    // Der Name bekommt die ganze Breite. Der Status rechts braucht nur seinen eigenen Platz;
    // passen beide nicht nebeneinander, wird der Name mit „…“ gekürzt und der Status steht nur
    // im Hinweis.
    let name_x = icon_rect.right() + theme::SPACE_2;
    let right = rect.max.x - theme::SPACE_2;
    let font = theme::label_font();
    let name_w = ui
        .painter()
        .layout_no_wrap(name.to_string(), font.clone(), color)
        .size()
        .x;
    let status_w = status.map(|(t, c)| {
        ui.painter()
            .layout_no_wrap(t.to_string(), theme::value_font(), c)
            .size()
            .x
    });
    let show_status = status_w.is_some_and(|w| name_x + name_w + STATUS_GAP + w <= right);
    let name_end = match status_w {
        Some(w) if show_status => right - w - STATUS_GAP,
        _ => right,
    };
    let name_clip =
        egui::Rect::from_min_max(rect.min, egui::pos2(name_end.max(rect.min.x), rect.max.y));
    let name_rect = if name_x + name_w <= name_end {
        ui.painter().text(
            egui::pos2(name_x, rect.center().y),
            egui::Align2::LEFT_CENTER,
            name,
            font,
            color,
        )
    } else {
        let mut job = egui::text::LayoutJob::simple_singleline(name.to_string(), font, color);
        job.wrap = egui::text::TextWrapping {
            max_width: (name_end - name_x).max(0.0),
            max_rows: 1,
            break_anywhere: true,
            overflow_character: Some('…'),
        };
        let galley = ui.painter().layout_job(job);
        let pos = egui::pos2(name_x, rect.center().y - galley.size().y / 2.0);
        let r = egui::Rect::from_min_size(pos, galley.size());
        ui.painter()
            .with_clip_rect(name_clip)
            .galley(pos, galley, color);
        r
    };
    // Kleiner, schwacher Zusatz hinter dem Namen (Blatt und Projektion, Maßstab).
    if let Some(detail) = detail {
        ui.painter().with_clip_rect(name_clip).text(
            egui::pos2(name_rect.right() + 8.0, rect.center().y),
            egui::Align2::LEFT_CENTER,
            detail,
            theme::value_font(),
            ui.visuals().weak_text_color(),
        );
    }
    match status {
        Some((text, c)) if show_status => {
            ui.painter().text(
                egui::pos2(right, rect.center().y),
                egui::Align2::RIGHT_CENTER,
                text,
                theme::value_font(),
                c,
            );
        }
        Some((text, _)) => return response.on_hover_text(text),
        None => {}
    }
    response
}

/// Auge im Kopf des Ordners `folder` (zwischen Pfeil und Ordnersymbol).
fn folder_eye(
    ui: &mut egui::Ui,
    state: &AppState,
    folder: Folder,
    head: egui::Rect,
    read_only: bool,
) -> bool {
    let eye = egui::Rect::from_min_size(
        egui::pos2(
            head.min.x + theme::SPACE_1 + CARET + theme::SPACE_1,
            head.min.y,
        ),
        vec2(EYE_W, ROW_HEIGHT),
    );
    let hidden = state.is_folder_hidden(folder);
    let texts = (tr!("tree-show-folder"), tr!("tree-hide-folder"));
    eye_at(
        ui,
        eye,
        ("eye-folder", folder.index()),
        &folder.label(),
        (hidden, hidden || read_only),
        texts,
    )
}

/// Kopf eines Ordners: Pfeil (zu: nach rechts, offen: nach unten), Platz für das Auge,
/// Ordnersymbol, Name. Ein Klick klappt ihn um.
fn folder_header(ui: &mut egui::Ui, folder: Folder, open: bool) -> egui::Response {
    let (rect, response) =
        ui.allocate_exact_size(vec2(ui.available_width(), ROW_HEIGHT), Sense::click());
    remember(ui, folders_id(), (folder, rect));
    let enabled = ui.is_enabled();
    response.widget_info(|| {
        egui::WidgetInfo::selected(
            egui::Role::DisclosureTriangle,
            enabled,
            open,
            folder.label(),
        )
    });
    let dark = ui.visuals().dark_mode;
    let p = theme::palette(dark);
    let hovered = response.hovered() && enabled;
    if hovered {
        ui.painter().rect_filled(rect, theme::RADIUS_SM, p.bg_field);
    }
    let color = row_ink(ui, true);
    let caret_c = egui::pos2(rect.min.x + theme::SPACE_1 + CARET / 2.0, rect.center().y);
    let h = CARET / 2.0;
    let points = if open {
        vec![
            caret_c + vec2(-h, -h / 2.0),
            caret_c + vec2(h, -h / 2.0),
            caret_c + vec2(0.0, h / 2.0 + 1.0),
        ]
    } else {
        vec![
            caret_c + vec2(-h / 2.0, -h),
            caret_c + vec2(h / 2.0 + 1.0, 0.0),
            caret_c + vec2(-h / 2.0, h),
        ]
    };
    ui.painter().add(egui::Shape::convex_polygon(
        points,
        row_ink(ui, hovered),
        egui::Stroke::NONE,
    ));
    let icon_rect = egui::Rect::from_center_size(
        egui::pos2(
            rect.min.x + theme::SPACE_1 + CARET + theme::SPACE_1 + EYE_W + ICON_SIZE / 2.0,
            rect.center().y,
        ),
        vec2(ICON_SIZE, ICON_SIZE),
    );
    paint_source(
        ui.painter(),
        icon_rect,
        IconSource::Font(Icon::Folder),
        color,
    );
    ui.painter().text(
        egui::pos2(icon_rect.right() + theme::SPACE_2, rect.center().y),
        egui::Align2::LEFT_CENTER,
        folder.label(),
        theme::label_font(),
        color,
    );
    response.on_hover_text(if open {
        tr!("tree-fold-close")
    } else {
        tr!("tree-fold-open")
    })
}

/// Zeile des Dokuments ganz oben (Name des Tabs).
fn document_row(ui: &mut egui::Ui, name: &str) -> egui::Response {
    // Klickbar für das Rechtsklickmenü („Standardmaterial entfernen“).
    let (rect, resp) =
        ui.allocate_exact_size(vec2(ui.available_width(), ROW_HEIGHT), Sense::click());
    drop_mark(ui, &resp, false);
    let color = row_ink(ui, true);
    let icon_rect = egui::Rect::from_center_size(
        egui::pos2(
            rect.min.x + theme::SPACE_2 + ICON_SIZE / 2.0,
            rect.center().y,
        ),
        vec2(ICON_SIZE, ICON_SIZE),
    );
    paint_source(ui.painter(), icon_rect, IconSource::Font(Icon::File), color);
    ui.painter().text(
        egui::pos2(icon_rect.right() + theme::SPACE_2, rect.center().y),
        egui::Align2::LEFT_CENTER,
        name,
        theme::label_font(),
        color,
    );
    resp
}

/// Wird gerade eine Nutzlast der Art `P` gezogen? `Response::dnd_release_payload` nimmt jede
/// Nutzlast weg, auch eine andere Art; vorher prüfen, damit ein Erscheinungsbild nicht an der
/// Prüfung auf ein Material verloren geht und umgekehrt.
fn released_payload<P: std::any::Any + Send + Sync>(ui: &egui::Ui) -> bool {
    egui::DragAndDrop::has_payload_of_type::<P>(ui.ctx())
}

/// Rahmen um eine Zeile, über der gerade ein Material aus „Physisches Material“ (10b) bzw. mit
/// `appearance` ein Erscheinungsbild im Modus „Körper“ gezogen wird; `true`, wenn der Zeiger
/// darüber ist.
fn drop_mark(ui: &egui::Ui, resp: &egui::Response, appearance: bool) -> bool {
    let over = resp
        .dnd_hover_payload::<crate::material_dialog::MaterialDrag>()
        .is_some()
        || (appearance
            && resp
                .dnd_hover_payload::<crate::appearance_dialog::AppearanceDrag>()
                .is_some_and(|p| !p.faces));
    if over {
        ui.painter().rect_stroke(
            resp.rect,
            egui::CornerRadius::same(theme::RADIUS_XS),
            egui::Stroke::new(1.5, theme::accent(ui.visuals().dark_mode)),
            egui::StrokeKind::Inside,
        );
    }
    over
}

/// Inhalt eines Ordners, um [`FOLDER_INDENT`] eingerückt.
fn indented<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let mut rect = ui.available_rect_before_wrap();
    rect.min.x += FOLDER_INDENT;
    ui.scope_builder(
        egui::UiBuilder::new().max_rect(rect).layout(*ui.layout()),
        add,
    )
    .inner
}

/// Feature-Baum mit Kontextmenü, Fenster „Umbenennen“ und Rückfrage beim Löschen: das Dokument,
/// darunter die Ordner „Körper“, „Skizzen“, „Zeichnungen“ (mit den Maßen und Positionen der
/// geöffneten Zeichnung) und „Ursprung“.
pub fn show(ui: &mut egui::Ui, state: &mut AppState) {
    show_with(ui, state, false);
}

/// Wie [`show`]; `read_only` (alte Version) sperrt alle Änderungen an Körpern, Skizzen und
/// Zeichnungen, lässt aber das Auf- und Zuklappen der Ordner und das Wählen und Öffnen von
/// Zeichnungen zu.
pub fn show_with(ui: &mut egui::Ui, state: &mut AppState, read_only: bool) {
    state.read_only_view = read_only;
    ui.ctx().data_mut(|d| {
        d.insert_temp(rows_id(), Vec::<(String, egui::Rect)>::new());
        d.insert_temp(folders_id(), Vec::<(Folder, egui::Rect)>::new());
        d.insert_temp(eyes_id(), Vec::<(String, egui::Rect)>::new());
        d.insert_temp(carets_id(), Vec::<(String, egui::Rect)>::new());
    });
    // Stand der Rückfragen vor den Zeilen: was danach offen ist, kam aus dem Baum.
    let before = open_prompts(state);
    theme::section_header(ui, &tr!("tree-header"), theme::HEADER_H);
    ui.add_space(theme::SPACE_1);
    // Im Arbeitsbereich eines Plug-ins zeigt das Feld nur dessen Baum (`plugin_nodes` enthält
    // dann die Knoten des Arbeitsbereichs).
    if state.canvas_workspace().is_some() {
        let mut action = None;
        indented(ui, |ui| {
            ui.add_enabled_ui(!read_only, |ui| plugin_rows(ui, state, &mut action));
        });
        if let Some(a) = action {
            run(state, a);
        }
        return;
    }
    let name = state.document_name.clone();
    let doc = document_row(ui, &name);
    let mut action = None;
    // Material auf den Dokumentknoten gezogen: Standardmaterial (10b, wie Fusions
    // Stammkomponente). Alte Versionen ziehen nicht (das Fenster gibt keine Nutzlast).
    if !read_only
        && released_payload::<crate::material_dialog::MaterialDrag>(ui)
        && let Some(p) = doc.dnd_release_payload::<crate::material_dialog::MaterialDrag>()
    {
        action = Some(Action::DefaultMaterial(p.material.clone()));
    }
    // Rechtsklick auf den Dokumentknoten: „Standardmaterial entfernen“ (Spec §6), gesperrt ohne
    // gesetztes Standardmaterial und in alten Versionen.
    doc.context_menu(|ui| {
        let can = !read_only && state.document.materials().default.is_some();
        if ui
            .add_enabled(can, egui::Button::new(tr!("menu-remove-default-material")))
            .clicked()
        {
            action = Some(Action::RemoveMaterial(
                crate::material_dialog::MaterialRemoval::Default,
            ));
            ui.close();
        }
    });
    indented(ui, |ui| {
        for folder in Folder::ALL {
            if (folder == Folder::Construction && !has_construction(state))
                || (folder == Folder::Canvases && !state.has_canvases())
                || (folder == Folder::Analysis && state.document.materials().analyses.is_empty())
                || (folder == Folder::SelectionSets && state.document.selection_sets().is_empty())
            {
                continue;
            }
            let open = state.tree_folders.is_open(folder);
            let head = folder_header(ui, folder, open);
            if folder == Folder::NamedViews {
                // Kontextmenü des Ordners: „Neue benannte Ansicht“ (gesperrt wie die Befehle).
                let lock = state.view_edit_lock();
                head.context_menu(|ui| {
                    let new = egui::Button::new(tr!("named-view-new"));
                    if ui.add_enabled(lock.is_none(), new).clicked() {
                        action = Some(Action::NewNamedView);
                        ui.close();
                    }
                });
            }
            // Auge am Ordner (Zeichnungen erscheinen nicht in der 3D-Ansicht); auf einer alten
            // Version gesperrt wie die Augen der Zeilen, nur im Ordner „Analyse“ nicht: dessen
            // Zeilen-Augen gehen dort auch.
            let locked = read_only && folder != Folder::Analysis;
            let eye = !matches!(
                folder,
                Folder::Drawings | Folder::SelectionSets | Folder::NamedViews
            ) && folder_eye(ui, state, folder, head.rect, locked)
                && !locked;
            // Skizzen 11b: Eine Skizze oder Gruppe auf der Ordnerzeile „Skizzen“ geht nach oben.
            let dropped = (folder == Folder::Sketches && !read_only)
                .then(|| head.dnd_release_payload::<GroupItem>())
                .flatten()
                .map(|p| *p)
                .filter(|p| crate::sketch_tree::drop_target_ok(&state.document, *p, None));
            if let Some(item) = dropped {
                action = Some(Action::MoveToGroup(item, None));
            } else if eye {
                action = Some(Action::ToggleFolder(folder));
            } else if head.clicked() {
                action = Some(Action::Fold(folder));
            }
            if !open {
                continue;
            }
            indented(ui, |ui| match folder {
                Folder::Bodies => {
                    ui.add_enabled_ui(!read_only, |ui| bodies(ui, state, &mut action));
                }
                Folder::Sketches => {
                    ui.add_enabled_ui(!read_only, |ui| sketches(ui, state, &mut action));
                }
                Folder::Canvases => {
                    ui.add_enabled_ui(!read_only, |ui| canvases(ui, state, &mut action));
                }
                // Auge und Auswahl gehen auch auf einer alten Version; Bearbeiten, Umbenennen und
                // Löschen sind dort gesperrt (in der Zeile).
                Folder::Analysis => analyses(ui, state, read_only, &mut action),
                Folder::Construction => {
                    ui.add_enabled_ui(!read_only, |ui| construction(ui, state, &mut action));
                }
                Folder::Drawings => {
                    crate::drawing_browser::show(ui, state, read_only);
                    // Maße und Positionen der geöffneten Zeichnung gehören zu den Zeichnungen.
                    crate::dimension_browser::show(ui, state, read_only);
                    crate::balloon_browser::show(ui, state, read_only);
                }
                Folder::NamedViews => named_views(ui, state, &mut action),
                Folder::Origin => origin(ui, state, read_only, &mut action),
                Folder::SelectionSets => selection_sets(ui, state, read_only, &mut action),
            });
        }
        // Plug-ins: je Plug-in mit Daten im Dokument ein Knoten unter den Ordnern.
        ui.add_enabled_ui(!read_only, |ui| plugin_rows(ui, state, &mut action));
    });
    // Körperzeile unter einem gezogenen Material: die Ansicht hebt den Körper hervor.
    if let Some(j) = ui
        .ctx()
        .data_mut(|d| d.remove_temp::<usize>(drop_hover_id()))
    {
        if state.appearance_drag.is_some() {
            state.appearance_drop = Some(crate::appearance_dialog::AppearanceDrop::Body(j));
        } else {
            state.material_drop = Some(j);
        }
    }
    // Der Rollwunsch „In Browser suchen“ gilt für dieses eine Bild.
    state.tree_reveal = None;
    if let Some(a) = action {
        run(state, a);
    }
    tree_prompts(ui.ctx(), state, before);
}

/// Körperzeile, über der in diesem Bild ein Material gezogen wird (Index in `bodies`).
fn drop_hover_id() -> egui::Id {
    egui::Id::unique("planora-tree-material-drop")
}

/// Fenster und Rückfragen des Baums: Umbenennen und Löschen von Features, Zeichnungen und
/// Maßen. Sie gehören dem Fenster, aus dem sie kamen: Ist der Baum abgedockt, erscheint eine
/// Rückfrage aus dem Baum als Unterdialog über dem Baumfenster, dieselbe Rückfrage aus dem
/// Hauptfenster (etwa die Lösch-Rückfrage aus der Zeichnungsansicht, Umbenennen aus der
/// Verlaufsleiste) im Hauptfenster ([`main_window_prompts`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum TreePrompt {
    Rename,
    Delete,
    DrawingRename,
    DrawingDelete,
    DimensionDelete,
    /// Umbenennen einer Skizzengruppe (Skizzen 11b).
    GroupRename,
    /// Umbenennen einer Schwerpunkt-Analyse (10b).
    AnalysisRename,
}

impl TreePrompt {
    const ALL: [TreePrompt; 7] = [
        TreePrompt::Rename,
        TreePrompt::Delete,
        TreePrompt::DrawingRename,
        TreePrompt::DrawingDelete,
        TreePrompt::DimensionDelete,
        TreePrompt::GroupRename,
        TreePrompt::AnalysisRename,
    ];

    fn is_open(self, state: &AppState) -> bool {
        match self {
            TreePrompt::Rename => state.rename_draft.is_some(),
            TreePrompt::Delete => state.pending_delete.is_some(),
            TreePrompt::DrawingRename => state.rename_drawing_draft.is_some(),
            TreePrompt::DrawingDelete => state.pending_delete_drawing.is_some(),
            TreePrompt::DimensionDelete => state.pending_delete_dimension.is_some(),
            TreePrompt::GroupRename => state.group_rename_draft.is_some(),
            TreePrompt::AnalysisRename => state.analysis_rename_draft.is_some(),
        }
    }

    fn show(self, ctx: &egui::Context, state: &mut AppState) {
        match self {
            TreePrompt::Rename => rename_window(ctx, state),
            TreePrompt::Delete => delete_window(ctx, state),
            TreePrompt::DrawingRename => crate::drawing_browser::rename_window(ctx, state),
            TreePrompt::DrawingDelete => crate::drawing_browser::delete_window(ctx, state),
            TreePrompt::DimensionDelete => crate::dimension_browser::windows(ctx, state),
            TreePrompt::GroupRename => group_rename_window(ctx, state),
            TreePrompt::AnalysisRename => analysis_rename_window(ctx, state),
        }
    }
}

/// Welche Rückfragen gerade offen sind (Reihenfolge wie [`TreePrompt::ALL`]).
type PromptSet = [bool; 7];

fn open_prompts(state: &AppState) -> PromptSet {
    TreePrompt::ALL.map(|p| p.is_open(state))
}

/// Rückfragen, die im abgedockten Baum entstanden sind, je Tab (`instance`; bleibt, bis sie zu
/// sind, auch über einen Tab-Wechsel).
fn tree_hosted_id(state: &AppState) -> egui::Id {
    egui::Id::unique(("planora-tree-prompts-in-tree-window", state.instance))
}

fn tree_hosted(ctx: &egui::Context, state: &AppState) -> PromptSet {
    ctx.data(|d| d.get_temp::<PromptSet>(tree_hosted_id(state)))
        .unwrap_or_default()
}

/// Merkt die Rückfragen aus dem Baumfenster; geschlossene fallen heraus.
fn store_tree_hosted(ctx: &egui::Context, state: &AppState, mut hosted: PromptSet) {
    for (h, open) in hosted.iter_mut().zip(open_prompts(state)) {
        *h &= open;
    }
    ctx.data_mut(|d| d.insert_temp(tree_hosted_id(state), hosted));
}

/// Zeigt die Rückfragen am Ende des Baums. Angedockt alle (wie bisher); im abgedockten
/// Baumfenster nur die dort entstandenen (in diesem Bild neu gegenüber `before`, Stand vor den
/// Zeilen des Baums), als Unterdialog über dem Baumfenster.
fn tree_prompts(ctx: &egui::Context, state: &mut AppState, before: PromptSet) {
    let in_tree_window = crate::detach::host_place(ctx) == Some(crate::detach::Place::Tree);
    let mut hosted = tree_hosted(ctx, state);
    if in_tree_window {
        for ((h, was), now) in hosted.iter_mut().zip(before).zip(open_prompts(state)) {
            *h |= now && !was;
        }
    }
    for (p, h) in TreePrompt::ALL.into_iter().zip(hosted) {
        if !in_tree_window || h {
            p.show(ctx, state);
        }
    }
    store_tree_hosted(ctx, state, hosted);
}

/// Stand der Rückfragen des Baums zu einem Zeitpunkt (für [`mark_tree_hosted`]), je Tab.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct OpenTreePrompts {
    instance: u64,
    open: PromptSet,
}

/// Merkt, welche Rückfragen des Baums gerade offen sind.
pub fn open_tree_prompts(state: &AppState) -> OpenTreePrompts {
    OpenTreePrompts {
        instance: state.instance,
        open: open_prompts(state),
    }
}

/// Rückfragen, die seit `before` aufgingen, kamen aus dem abgedockten Baum, ohne dass seine
/// Zeilen sie öffneten: Tastenkürzel aus dem Baumfenster wirken erst am Ende des Bilds
/// (`PlanoraApp::shortcuts_from_children`), weitergereichte Tasten (fest gelesenes Entf) erst
/// im nächsten Bild im Hauptfenster. Sie erscheinen wie die aus den Zeilen als Unterdialog über
/// dem Baumfenster. Gilt nur im selben Tab wie `before`.
pub fn mark_tree_hosted(ctx: &egui::Context, state: &AppState, before: OpenTreePrompts) {
    if before.instance != state.instance {
        return;
    }
    let mut hosted = tree_hosted(ctx, state);
    for ((h, was), now) in hosted.iter_mut().zip(before.open).zip(open_prompts(state)) {
        *h |= now && !was;
    }
    store_tree_hosted(ctx, state, hosted);
}

/// Bei abgedocktem Baum: die Rückfragen des Baums, die nicht aus dem Baumfenster kamen, im
/// Hauptfenster (Aufruf dort, wo sonst der Baum gezeichnet wird).
pub fn main_window_prompts(ctx: &egui::Context, state: &mut AppState) {
    let hosted = tree_hosted(ctx, state);
    for (p, h) in TreePrompt::ALL.into_iter().zip(hosted) {
        if !h && p.is_open(state) {
            p.show(ctx, state);
        }
    }
    store_tree_hosted(ctx, state, hosted);
}

/// Misst die Statustexte einmal aus: Das legt ihre Zeichen schon im ersten Bild in den
/// Schriftatlas, sodass das Erscheinen eines Status später keine Texturänderung braucht.
fn prime_status_words(ui: &egui::Ui) {
    let weak = ui.visuals().weak_text_color();
    for t in status_words().into_iter() {
        let _ = ui.painter().layout_no_wrap(t, theme::value_font(), weak);
    }
}

/// Ein Eintrag unter „Körper“: eine Zeile oder ein Unterordner eines Plug-ins.
enum TreeEntry {
    Row(BodyRow),
    /// Unterordner `name` des Plug-ins `owner` (`props.folder`) mit seinen Körperzeilen.
    Folder {
        owner: String,
        name: String,
        rows: Vec<BodyRow>,
    },
}

/// Ordnet die Körperzeilen: Plug-in-Körper mit Ordner stehen in einem Unterordner je (Besitzer,
/// Ordnername); der Unterordner steht an der Stelle seines ersten Körpers, die übrigen Zeilen
/// behalten ihre Reihenfolge.
fn group_body_rows(rows: Vec<BodyRow>) -> Vec<TreeEntry> {
    let mut out: Vec<TreeEntry> = Vec::new();
    for r in rows {
        let key = r
            .plugin
            .as_ref()
            .and_then(|p| p.folder.clone().map(|f| (p.owner.clone(), f)));
        let Some((owner, name)) = key else {
            out.push(TreeEntry::Row(r));
            continue;
        };
        let known = out.iter_mut().find_map(|e| match e {
            TreeEntry::Folder {
                owner: o,
                name: n,
                rows,
            } if *o == owner && *n == name => Some(rows),
            _ => None,
        });
        match known {
            Some(rows) => rows.push(r),
            None => out.push(TreeEntry::Folder {
                owner,
                name,
                rows: vec![r],
            }),
        }
    }
    out
}

/// Ein Eintrag der Körperliste für Tests ([`body_tree`]).
#[doc(hidden)]
#[derive(Clone, Debug, PartialEq)]
pub enum BodyTreeEntry {
    Row(BodyTreeRow),
    Folder {
        owner: String,
        name: String,
        rows: Vec<BodyTreeRow>,
    },
}

/// Eine Körperzeile für Tests: Name, Ersteller, Hinweis (Tooltip) ohne laufendes Plug-in.
#[doc(hidden)]
#[derive(Clone, Debug, PartialEq)]
pub struct BodyTreeRow {
    pub name: String,
    pub creator: FeatureId,
    pub hint: Option<String>,
}

/// Eine Körperzeile für Tests: woher Status, Farbe und Kette kommen.
#[doc(hidden)]
#[derive(Clone, Debug, PartialEq)]
pub struct BodyRowFacts {
    pub name: String,
    pub tip: FeatureId,
    pub index: Option<usize>,
    pub status: FeatureStatus,
    pub color: Color32,
    pub icon: FeatureIcon,
}

/// Alle Körperzeilen des Baums ([`BodyRowFacts`]).
#[doc(hidden)]
pub fn body_row_facts(state: &AppState) -> Vec<BodyRowFacts> {
    body_rows(state, state.dark)
        .into_iter()
        .map(|r| BodyRowFacts {
            name: r.name,
            tip: r.tip,
            index: r.index,
            status: r.status,
            color: r.color,
            icon: r.icon,
        })
        .collect()
}

/// Die Körperliste, wie der Baum sie zeigt (mit den Unterordnern der Plug-ins), ohne Oberfläche.
#[doc(hidden)]
pub fn body_tree(state: &AppState) -> Vec<BodyTreeEntry> {
    let plain = |r: BodyRow| BodyTreeRow {
        hint: r.plugin.and_then(|p| p.hint),
        name: r.name,
        creator: r.creator,
    };
    group_body_rows(body_rows(state, state.dark))
        .into_iter()
        .map(|e| match e {
            TreeEntry::Row(r) => BodyTreeEntry::Row(plain(r)),
            TreeEntry::Folder { owner, name, rows } => BodyTreeEntry::Folder {
                owner,
                name,
                rows: rows.into_iter().map(plain).collect(),
            },
        })
        .collect()
}

/// Kopf eines Unterordners der Plug-in-Körper (Dreieck, Ordnersymbol, Name); `true` bei einem
/// Klick (klappt ihn um). Der Tooltip nennt das Plug-in.
fn body_folder_header(
    ui: &mut egui::Ui,
    state: &AppState,
    owner: &str,
    name: &str,
    open: bool,
) -> bool {
    let resp = row_lead(
        ui,
        0.0,
        CARET + theme::SPACE_1,
        false,
        name,
        None,
        None,
        None,
        |p, rect, c| paint_source(p, rect, IconSource::Font(Icon::Folder), c),
    );
    let c = egui::pos2(
        resp.rect.min.x + theme::SPACE_2 + CARET / 2.0,
        resp.rect.center().y,
    );
    let h = CARET / 2.0;
    let points = if open {
        vec![
            c + vec2(-h, -h / 2.0),
            c + vec2(h, -h / 2.0),
            c + vec2(0.0, h / 2.0 + 1.0),
        ]
    } else {
        vec![
            c + vec2(-h / 2.0, -h),
            c + vec2(h / 2.0 + 1.0, 0.0),
            c + vec2(-h / 2.0, h),
        ]
    };
    ui.painter().add(egui::Shape::convex_polygon(
        points,
        row_ink(ui, resp.hovered()),
        egui::Stroke::NONE,
    ));
    let plugin = state
        .plugin_owners
        .get(owner)
        .and_then(|o| o.name.clone())
        .unwrap_or_else(|| owner.to_string());
    resp.on_hover_text(tr!(
        "tree-plugin-body-folder-hint",
        name = name,
        plugin = plugin
    ))
    .clicked()
}

/// Ordner „Körper“: je Körper Auge, Farbquadrat, Symbol, Name und Status.
fn bodies(ui: &mut egui::Ui, state: &AppState, action: &mut Option<Action>) {
    let dark = ui.visuals().dark_mode;
    let weak = ui.visuals().weak_text_color();
    prime_status_words(ui);
    let rows = body_rows(state, dark);
    // Gewählte Körper (mit der Mehrfachauswahl per Strg-Klick, R4).
    let chosen = state.body_selection();
    if rows.is_empty() {
        ui.weak(empty_text());
    }
    for entry in group_body_rows(rows) {
        match entry {
            TreeEntry::Row(r) => body_row(ui, state, action, r, &chosen, weak),
            // Unterordner eines Plug-ins: Kopfzeile mit Dreieck, darunter seine Körper.
            TreeEntry::Folder { owner, name, rows } => {
                let key = (owner.clone(), name.clone());
                let open = !state.plugin_body_folders_closed.contains(&key);
                if body_folder_header(ui, state, &owner, &name, open) {
                    *action = Some(Action::PluginBodyFolder(owner, name));
                }
                if open {
                    indented(ui, |ui| {
                        for r in rows {
                            body_row(ui, state, action, r, &chosen, weak);
                        }
                    });
                }
            }
        }
    }
}

/// Eine Körperzeile mit Auge, Farbquadrat, Symbol, Name und Status; ein Plug-in-Körper ohne
/// laufendes Plug-in trägt rechts ein Hinweis-Zeichen und den Hinweis im Tooltip.
fn body_row(
    ui: &mut egui::Ui,
    state: &AppState,
    action: &mut Option<Action>,
    r: BodyRow,
    chosen: &[usize],
    weak: Color32,
) {
    let selected = r.index.is_some_and(|j| chosen.contains(&j))
        || state
            .selected_feature
            .is_some_and(|f| f == r.target || f == r.tip);
    let (status, mut color, reason) = status_view(&r.status, weak, row_error(ui));
    if r.hidden && color.is_none() {
        color = Some(weak);
    }
    let icon = r.icon;
    let locked = r.index.is_some_and(|j| state.is_body_locked(j));
    let resp = row_lead(
        ui,
        0.0,
        EYE_W + SWATCH + theme::SPACE_1,
        selected,
        &r.name,
        color,
        status.as_deref().zip(color),
        None,
        |p, rect, c| {
            paint_feature_icon(p, rect, icon, c);
            if locked {
                paint_pick_lock(p, rect, c);
            }
        },
    );
    if state
        .tree_reveal
        .is_some_and(|t| t == r.tip || t == r.target)
    {
        resp.scroll_to_me(Some(egui::Align::Center));
    }
    let full = resp.rect;
    let hint = r.plugin.as_ref().and_then(|p| p.hint.clone());
    if hint.is_some() {
        // Hinweis-Zeichen am rechten Rand der Zeile (ohne eigenen Platz).
        let rect = egui::Rect::from_center_size(
            egui::pos2(
                full.max.x - theme::SPACE_2 - ICON_SIZE / 2.0,
                full.center().y,
            ),
            vec2(ICON_SIZE, ICON_SIZE),
        );
        let warn = theme::palette(ui.visuals().dark_mode).warning;
        paint_source(ui.painter(), rect, IconSource::Font(Icon::Warning), warn);
    }
    let resp = resp.on_hover_text(match (reason, hint) {
        (Some(a), Some(b)) => format!("{a}\n{b}"),
        (Some(a), None) => a,
        (None, Some(b)) => b,
        (None, None) => tr!("tree-body-hint"),
    });
    // Ein Plug-in-Körper: Bearbeiten geht an den Ersteller (die Kennung der Plug-ins).
    let edit_id = body_edit_id(&state.document, r.creator, r.target);
    if resp.double_clicked() {
        *action = Some(Action::Edit(edit_id));
    } else if resp.clicked() {
        // Strg-Klick nimmt den Körper in die Auswahl auf oder heraus (R4, wie Fusion).
        let ctrl = ui.input(|i| i.modifiers.command || i.modifiers.ctrl);
        *action = Some(match r.index {
            Some(j) if ctrl => Action::ToggleBody(j),
            _ => Action::SelectBody(r.tip, r.index),
        });
    }
    let target = r.target;
    let suppressed = r.suppressed;
    let tip = r.tip;
    let copy = r.copy;
    resp.context_menu(|ui| {
        let no_edit = step_body_edit_block(state, target);
        feature_menu(ui, action, target, suppressed, None, no_edit);
        if let (Some(Action::Rename(_)), Some(copy)) = (&*action, copy) {
            *action = Some(Action::RenameCopy(copy));
        }
        if let Some(j) = r.index {
            // Eine Kopie geht für sich, nicht mit dem ganzen Kopierschritt.
            if copy.is_some() && matches!(action, Some(Action::Delete(_))) {
                *action = Some(Action::DeleteBody(state.bodies[j].source));
            }
            move_entry(ui, state, action, j, chosen);
            align_entry(ui, state, action, j);
            scale_entry(ui, state, action, j, chosen);
            remove_entry(ui, state, action, j, chosen);
        }
        // TP 8 E3: „Isolieren“, beim isolierten Körper „Isolierung aufheben“ (wie Fusion).
        if let Some(j) = r.index {
            isolate_entry(ui, state, action, j, chosen);
            // Spec §8: „Auswählbar/Nicht auswählbar“ in derselben Gruppe.
            let bodies = if chosen.contains(&j) {
                chosen.to_vec()
            } else {
                vec![j]
            };
            selectable_entry(ui, state, action, bodies, Vec::new());
        }
        // Spec §4.6 und §8: einpassen bzw. zu den Schritten des Körpers in der Zeitleiste.
        find_entries(ui, state, action, FindRow::Body(tip, r.index));
        // Nur „Bearbeiten“ geht an den Ersteller (Plug-in-Körper); Umbenennen,
        // Unterdrücken und Löschen bleiben beim Ursprung der Zeile.
        if matches!(action, Some(Action::Edit(t)) if *t == target) {
            *action = Some(Action::Edit(edit_id));
        }
        ui.separator();
        let km = crate::keymap::mouse::current(ui.ctx());
        if crate::material_dialog::material_entry(ui, &km).clicked() {
            *action = Some(Action::OpenMaterial(r.tip, r.index));
            ui.close();
        }
        if let Some(j) = r.index {
            let keys = crate::material_dialog::removal_targets(state, j);
            if crate::material_dialog::remove_entry(ui, state, &keys, state.read_only_view) {
                *action = Some(Action::RemoveMaterial(
                    crate::material_dialog::MaterialRemoval::Bodies(keys),
                ));
                ui.close();
            }
        }
        // Erscheinungsbild (Task 5): Fenster und „Erscheinungsbild entfernen“.
        if crate::appearance_dialog::appearance_entry(ui, &km).clicked() {
            *action = Some(Action::OpenAppearance(r.tip, r.index));
            ui.close();
        }
        if let Some(j) = r.index {
            let keys = crate::material_dialog::removal_targets(state, j);
            if crate::appearance_dialog::remove_entry(ui, state, &keys, state.read_only_view) {
                *action = Some(Action::RemoveAppearance(keys));
                ui.close();
            }
        }
        if r.index.is_some() && crate::properties_dialog::properties_entry(ui, &km).clicked() {
            *action = Some(Action::OpenProperties(r.tip, r.index));
            ui.close();
        }
        // TP 8: „Auswahlsatz erstellen“ (wie Fusion im Kontextmenü der Auswahl).
        if r.index.is_some() && selection_set_create_entry(ui, !state.read_only_view) {
            *action = Some(Action::CreateSetFromBody(r.tip, r.index));
            ui.close();
        }
        // Befehle der Plug-ins an `tree.body` (Ziel: das Feature, das den Körper angelegt hat).
        if let Some((plugin, command)) = crate::plugin_places::body_menu(ui, state) {
            *action = Some(Action::PluginCommand(plugin, command, r.creator));
            ui.close();
        }
    });
    // Material aus „Physisches Material“ auf die Zeile gezogen (10b).
    if let Some(j) = r.index {
        if drop_mark(ui, &resp, true) {
            ui.ctx().data_mut(|d| d.insert_temp(drop_hover_id(), j));
        }
        // `dnd_release_payload` nimmt jede Nutzlast weg, deshalb erst die Art prüfen.
        if released_payload::<crate::material_dialog::MaterialDrag>(ui)
            && let Some(p) = resp.dnd_release_payload::<crate::material_dialog::MaterialDrag>()
        {
            *action = Some(Action::AssignMaterial(j, p.material.clone()));
        }
        // Erscheinungsbild im Modus „Körper“ (im Modus „Flächen“ ist die Zeile kein Ziel).
        if released_payload::<crate::appearance_dialog::AppearanceDrag>(ui)
            && let Some(p) = resp.dnd_release_payload::<crate::appearance_dialog::AppearanceDrag>()
            && !p.faces
        {
            *action = Some(Action::AssignAppearance(j, p.appearance.clone()));
        }
    }
    // Farbquadrat in der Körperfarbe (wie die Schritte in der Leiste).
    let lead_x = full.min.x + theme::SPACE_2;
    let swatch = egui::Rect::from_center_size(
        egui::pos2(lead_x + EYE_W + SWATCH / 2.0, full.center().y),
        vec2(SWATCH, SWATCH),
    );
    let ink = if r.hidden {
        r.color.gamma_multiply(theme::HISTORY_DIM_ALPHA)
    } else {
        r.color
    };
    ui.painter()
        .rect_filled(swatch, egui::CornerRadius::same(2), ink);
    // Auge: nur für sichtbare Körper (sonst gibt es nichts aus- oder einzublenden).
    if let Some(j) = r.index {
        let texts = (tr!("tree-show-body"), tr!("tree-hide-body"));
        let eye = (r.own_hidden, r.hidden);
        if eye_button(ui, full, ("eye", r.tip, j), &r.name, eye, texts) {
            *action = Some(Action::ToggleHidden(j));
        }
    }
}

/// Einträge „Isolieren“ und „Isolierung aufheben“ im Kontextmenü des Körpers `j`. „Isolieren“
/// fehlt beim isolierten Körper; es wirkt auf die gewählten Körper, wenn `j` dazugehört, sonst
/// auf `j` allein, und wechselt eine laufende Isolierung. „Isolierung aufheben“ steht, solange
/// eine Isolierung läuft, an jeder Körperzeile: auch dann, wenn der isolierte Körper nicht mehr
/// da ist (verbraucht oder zurückgerollt), bleibt so ein Ausweg. Grau mit Grund wie im
/// Befehlskatalog.
fn isolate_entry(
    ui: &mut egui::Ui,
    state: &AppState,
    action: &mut Option<Action>,
    j: usize,
    chosen: &[usize],
) {
    use crate::keymap::Action as Key;
    let read_only = state.read_only_view;
    if !state.is_isolated(j) {
        let targets = if chosen.contains(&j) {
            chosen.to_vec()
        } else {
            vec![j]
        };
        let block = read_only.then(|| tr!("shell-old-version-readonly"));
        menu_entry(ui, action, Key::Isolate, block, Action::Isolate(targets));
    }
    if state.isolation_active() {
        let block = crate::isolate::unisolate_block(state, read_only, false);
        menu_entry(ui, action, Key::Unisolate, block, Action::Unisolate);
    }
}

/// Eintrag „Entfernen“ (TP 9) am Körper `j`; ist er gewählt, gilt er allen gewählten Körpern.
/// Nur Netz-Körper: grau mit Grund.
fn remove_entry(
    ui: &mut egui::Ui,
    state: &AppState,
    action: &mut Option<Action>,
    j: usize,
    chosen: &[usize],
) {
    let (targets, block) = body_targets(state, j, chosen);
    let key = crate::keymap::Action::RemoveBody;
    menu_entry(ui, action, key, block, Action::RemoveBodies(targets));
}

/// Eintrag „Verschieben/Kopieren“ (TP 9) am Körper `j`, sonst wie [`remove_entry`].
fn move_entry(
    ui: &mut egui::Ui,
    state: &AppState,
    action: &mut Option<Action>,
    j: usize,
    chosen: &[usize],
) {
    let (targets, block) = body_targets(state, j, chosen);
    let key = crate::keymap::Action::MoveCopy;
    let entry = (crate::icons::move_copy_entry().0, key);
    named_menu_entry(ui, action, entry, block, Action::MoveBodies(targets));
}

/// Eintrag „Ausrichten“ (TP 9) am Körper `j`; er gilt immer nur diesem.
fn align_entry(ui: &mut egui::Ui, state: &AppState, action: &mut Option<Action>, j: usize) {
    let (_, block) = body_targets(state, j, &[]);
    let key = crate::keymap::Action::Align;
    let entry = (crate::icons::align_entry().0, key);
    named_menu_entry(ui, action, entry, block, Action::AlignBody(j));
}

/// Eintrag „Maßstab“ (TP 9) am Körper `j`, sonst wie [`remove_entry`].
fn scale_entry(
    ui: &mut egui::Ui,
    state: &AppState,
    action: &mut Option<Action>,
    j: usize,
    chosen: &[usize],
) {
    let (targets, block) = body_targets(state, j, chosen);
    let key = crate::keymap::Action::Scale;
    let entry = (crate::icons::scale_entry().0, key);
    named_menu_entry(ui, action, entry, block, Action::ScaleBodies(targets));
}

/// Die Körper, denen ein Eintrag am Körper `j` gilt (ist er gewählt, allen gewählten), und der
/// Grund, warum er grau ist: alte Version, offene Zeichnung oder nur Netz-Körper.
fn body_targets(state: &AppState, j: usize, chosen: &[usize]) -> (Vec<usize>, Option<String>) {
    let targets = if chosen.contains(&j) {
        chosen.to_vec()
    } else {
        vec![j]
    };
    let block = if state.read_only_view {
        Some(tr!("shell-old-version-readonly"))
    } else if matches!(
        crate::keymap::dispatch::current_area(state),
        crate::keymap::Area::Drawing | crate::keymap::Area::Canvas
    ) {
        Some(tr!("catalog-not-in-drawing"))
    } else {
        targets
            .iter()
            .all(|t| state.is_mesh(*t))
            .then(crate::state::mesh_locked_hint)
    };
    (targets, block)
}

/// Eintrag „Auswählbar/Nicht auswählbar“ (Spec §8) für die Körper `bodies` (Indizes in
/// `bodies`) und die Features `features`, mit Häkchen wie Fusion: angehakt heißt auswählbar. Ein
/// Klick schaltet um; in alten Versionen grau mit Grund.
fn selectable_entry(
    ui: &mut egui::Ui,
    state: &AppState,
    action: &mut Option<Action>,
    bodies: Vec<usize>,
    features: Vec<FeatureId>,
) {
    let Some(mut on) = state.targets_selectable(&bodies, &features) else {
        return;
    };
    // Leinwände schalten ihr Feature um: nicht, solange eine Skizze offen ist.
    let canvas = features.iter().any(|id| state.is_canvas(*id));
    let block = if state.read_only_view {
        Some(tr!("shell-old-version-readonly"))
    } else if canvas {
        state.canvas_lock()
    } else {
        None
    };
    let key = crate::keymap::Action::ToggleSelectable;
    let resp = ui.add_enabled(block.is_none(), egui::Checkbox::new(&mut on, key.label()));
    let resp = match block {
        Some(why) => resp.on_disabled_hover_text(why),
        None => resp,
    };
    if resp.clicked() {
        *action = Some(Action::ToggleSelectable(bodies, features));
        ui.close();
    }
}

/// Die Sucheinträge der Zeile `row` (Spec §5.5, §8; [`crate::find_in::row_entries`]): gesperrt
/// gedämpft mit dem Grund als Hinweis.
fn find_entries(ui: &mut egui::Ui, state: &AppState, action: &mut Option<Action>, row: FindRow) {
    for e in crate::find_in::row_entries(state, row) {
        let resp = ui.add_enabled(e.blocked.is_none(), egui::Button::new(&e.label));
        let resp = match &e.blocked {
            Some(why) => resp.on_disabled_hover_text(why),
            None => resp,
        };
        if resp.clicked() {
            *action = Some(Action::Find(row, e.to));
            ui.close();
        }
    }
}

/// Sperrzeichen „Nicht auswählbar“ (Spec §8) oben links über dem Symbol `rect` in der Farbe der
/// Zeile; das Schloss „Voll bestimmt“ der Skizzen sitzt rot unten links.
fn paint_pick_lock(p: &egui::Painter, rect: egui::Rect, color: Color32) {
    let size = rect.width() * WARN_BADGE;
    let badge = egui::Rect::from_min_size(
        rect.left_top() + vec2(-size * 0.25, -size * 0.25),
        vec2(size, size),
    );
    paint_source(p, badge, IconSource::Font(Icon::Lock), color);
}

/// Menüeintrag der Aktion `key` mit Taste aus der Keymap; grau mit Grund `block`.
fn menu_entry(
    ui: &mut egui::Ui,
    action: &mut Option<Action>,
    key: crate::keymap::Action,
    block: Option<String>,
    act: Action,
) {
    named_menu_entry(ui, action, (key.label(), key), block, act);
}

/// Wie [`menu_entry`] mit eigener Beschriftung (Befehle mit Fenster enden mit „…“).
fn named_menu_entry(
    ui: &mut egui::Ui,
    action: &mut Option<Action>,
    (label, key): (String, crate::keymap::Action),
    block: Option<String>,
    act: Action,
) {
    let km = crate::keymap::mouse::current(ui.ctx());
    let keys = crate::keymap::shortcut_hint(&km, key);
    let mut button = egui::Button::new(label);
    if !keys.is_empty() {
        button = button.shortcut_text(egui::RichText::new(keys).font(theme::kbd_font()));
    }
    let resp = ui.add_enabled(block.is_none(), button);
    let resp = match block {
        Some(why) => resp.on_disabled_hover_text(why),
        None => resp,
    };
    if resp.clicked() {
        *action = Some(act);
        ui.close();
    }
}

/// Auge am linken Rand der Zeile `full`; siehe [`eye_at`].
fn eye_button(
    ui: &mut egui::Ui,
    full: egui::Rect,
    key: impl std::hash::Hash + std::fmt::Debug,
    name: &str,
    state: (bool, bool),
    texts: (String, String),
) -> bool {
    eye_button_covered(ui, full, key, name, state, false, texts)
}

/// Wie [`eye_button`]; `covered`: eine ausgeblendete Gruppe darüber verdeckt das Auge.
fn eye_button_covered(
    ui: &mut egui::Ui,
    full: egui::Rect,
    key: impl std::hash::Hash + std::fmt::Debug,
    name: &str,
    state: (bool, bool),
    covered: bool,
    texts: (String, String),
) -> bool {
    let eye = egui::Rect::from_min_size(
        egui::pos2(full.min.x + theme::SPACE_2 - theme::SPACE_1, full.min.y),
        vec2(EYE_W, ROW_HEIGHT),
    );
    eye_at_covered(ui, eye, key, name, state, covered, texts)
}

/// Auge im Rechteck `eye` (Name `name` für [`eye_rects`]). `state`: Steht es selbst auf „aus“
/// (bestimmt das Zeichen) und ist das Objekt gerade ausgeblendet (dämpft, etwa über den Ordner);
/// `texts`: Hinweis zum Einblenden und zum Ausblenden. Liefert, ob es angeklickt wurde.
fn eye_at(
    ui: &mut egui::Ui,
    eye: egui::Rect,
    key: impl std::hash::Hash + std::fmt::Debug,
    name: &str,
    (hidden, dimmed): (bool, bool),
    texts: (String, String),
) -> bool {
    eye_at_covered(ui, eye, key, name, (hidden, dimmed), false, texts)
}

/// Wie [`eye_at`]; `covered`: eine ausgeblendete Gruppe darüber verdeckt das Auge. Es zeichnet
/// dann deutlich gedämpft (im durchsichtigen Baum ist „schwach“ kaum dunkler als „Ruhe“), bleibt
/// aber schaltbar und behält sein Zeichen; wie jede gedämpfte Zeile ohne eigenen Layout-Bereich.
fn eye_at_covered(
    ui: &mut egui::Ui,
    eye: egui::Rect,
    key: impl std::hash::Hash + std::fmt::Debug,
    name: &str,
    (hidden, dimmed): (bool, bool),
    covered: bool,
    texts: (String, String),
) -> bool {
    let weak = ui.visuals().weak_text_color();
    let e = ui.interact(eye, ui.scope_id().with(key), Sense::click());
    remember(ui, eyes_id(), (name.to_string(), eye));
    let hovered = e.hovered() && ui.is_enabled();
    let glyph = if hidden { Icon::Hidden } else { Icon::Visible };
    let c = row_ink(ui, hovered);
    paint_source(
        ui.painter(),
        egui::Rect::from_center_size(eye.center(), vec2(EYE_ICON, EYE_ICON)),
        IconSource::Font(glyph),
        if covered {
            c.gamma_multiply(COVERED_EYE)
        } else if dimmed {
            weak
        } else {
            c
        },
    );
    let (show, hide) = texts;
    let e = e.on_hover_ui(|ui| {
        let km = crate::keymap::mouse::current(ui.ctx());
        let text = if hidden { show } else { hide };
        ui.label(crate::keymap::with_hint(
            &km,
            crate::keymap::Action::ToggleVisibility,
            &text,
        ));
    });
    e.clicked()
}

/// Ordner „Skizzen“: je Skizze eine Zeile mit den bisherigen Befehlen.
fn sketches(ui: &mut egui::Ui, state: &AppState, action: &mut Option<Action>) {
    prime_status_words(ui);
    // Skizzen 11b: Baum mit Gruppen (erst Gruppen, dann Skizzen je Ebene).
    let rows = crate::sketch_tree::sketch_tree(&state.document, &state.tree_groups_open);
    if rows.is_empty() {
        ui.weak(no_sketches());
    }
    let chosen = state.browser_sketch_selection();
    let folder_hidden = state.is_folder_hidden(Folder::Sketches);
    for r in rows {
        let indent = r.depth as f32 * FOLDER_INDENT;
        match r.item {
            GroupItem::Sketch(id) => {
                sketch_row(ui, state, action, id, indent, chosen.contains(&id));
            }
            GroupItem::Group(g) => group_row(ui, state, action, g, indent, folder_hidden),
        }
    }
}

/// Eine Skizzenzeile, um `indent` eingerückt (Tiefe im Gruppenbaum); `chosen`: in der Wahl.
fn sketch_row(
    ui: &mut egui::Ui,
    state: &AppState,
    action: &mut Option<Action>,
    id: FeatureId,
    indent: f32,
    chosen: bool,
) {
    let Some(f) = state.document.feature(id) else {
        return;
    };
    let r = SketchRow {
        id,
        name: f.name.clone(),
        suppressed: f.suppressed,
        status: f.status.clone(),
        warning: sketch_row_warning(state, id),
        hidden: state.is_feature_hidden(id),
        own_hidden: state.own_feature_hidden(id),
        locked: sketch_row_locked(state, id),
    };
    let weak = ui.visuals().weak_text_color();
    let open = state.open_sketch_id();
    let warn_color = theme::palette(ui.visuals().dark_mode).warning;
    let selected = chosen || open == Some(id);
    let name = if open == Some(id) {
        tr!("tree-in-progress", name = r.name.as_str())
    } else {
        r.name.clone()
    };
    let (status, mut color, reason) = status_view(&r.status, weak, row_error(ui));
    if r.hidden && color.is_none() {
        color = Some(weak);
    }
    // Mit Warnung: Warnzeichen über der Ecke des Symbols, der Text im Hinweis (wie Fusion).
    let warned = r.warning.is_some();
    let locked = r.locked;
    let pick_locked = state.is_feature_locked(id);
    let lock_color = theme::palette(ui.visuals().dark_mode).error;
    let resp = row_lead(
        ui,
        indent,
        EYE_W,
        selected,
        &name,
        color,
        status.as_deref().zip(color),
        None,
        |p, rect, c| {
            paint_feature_icon(p, rect, FeatureIcon::Sketch, c);
            if warned {
                let size = rect.width() * WARN_BADGE;
                let badge = egui::Rect::from_min_size(
                    rect.right_bottom() - vec2(size, size) * 0.75,
                    vec2(size, size),
                );
                paint_source(p, badge, IconSource::Font(Icon::Warning), warn_color);
            }
            // Nicht auswählbar (Spec §8): Schloss oben links in der Farbe der Zeile.
            if pick_locked {
                paint_pick_lock(p, rect, c);
            }
            // Rotes Schloss unten links über dem Symbol (die Warnung sitzt unten rechts).
            if locked {
                let size = rect.width() * WARN_BADGE;
                let badge = egui::Rect::from_min_size(
                    rect.left_bottom() + vec2(-size * 0.25, -size * 0.75),
                    vec2(size, size),
                );
                paint_source(p, badge, IconSource::Font(Icon::Lock), lock_color);
            }
        },
    )
    .on_hover_text(
        reason
            .or(r.warning.clone())
            .or_else(|| locked.then(|| tr!("tree-sketch-locked")))
            .unwrap_or_else(|| tr!("tree-sketch-hint")),
    );
    if state.tree_reveal == Some(id) {
        resp.scroll_to_me(Some(egui::Align::Center));
    }
    // Skizzen 11b: Die Zeile lässt sich auf eine Gruppe oder den Ordner ziehen.
    let resp = resp.interact(Sense::drag());
    resp.dnd_set_drag_payload(GroupItem::Sketch(id));
    // Die geöffnete Skizze bleibt sichtbar: ohne Auge.
    if open != Some(id) {
        let texts = (tr!("tree-show-item"), tr!("tree-hide-item"));
        let eye = (r.own_hidden, r.hidden);
        let lead = resp.rect.with_min_x(resp.rect.min.x + indent);
        let covered = crate::sketch_tree::covered_by_group(&state.document, GroupItem::Sketch(id));
        if eye_button_covered(ui, lead, ("eye-sketch", r.id), &name, eye, covered, texts) {
            *action = Some(Action::ToggleFeatureHidden(id));
        }
    }
    if resp.double_clicked() {
        *action = Some(Action::Edit(id));
    } else if resp.clicked() {
        // Strg-Klick nimmt die Skizze in die Wahl auf oder heraus (Skizzen 11b).
        let ctrl = ui.input(|i| i.modifiers.command || i.modifiers.ctrl);
        *action = Some(if ctrl {
            Action::ToggleSketch(id)
        } else {
            Action::Select(id)
        });
    }
    let lost = crate::lost_projections_dialog::offers(state, id);
    resp.context_menu(|ui| {
        feature_menu(
            ui,
            action,
            id,
            r.suppressed,
            Some((lost, state.sketch_dimension_menu(id))),
            None,
        );
        selectable_entry(ui, state, action, Vec::new(), vec![id]);
        // TP 8 E3 (Spec §5.5): In Fenster suchen, In Zeitachse suchen.
        ui.separator();
        find_entries(ui, state, action, FindRow::Feature(id));
        // TP 8: aus der aktuellen Auswahl (etwa gewählte Skizzenkurven); ohne Auswahl gesperrt.
        ui.separator();
        let can = !state.read_only_view && state.has_set_selection();
        if selection_set_create_entry(ui, can) {
            *action = Some(Action::CreateSet);
            ui.close();
        }
    });
}

/// Zeile einer Skizzengruppe (Skizzen 11b), um `indent` eingerückt: Pfeil (klappt auf und zu),
/// Auge, Ordnersymbol, Name; Ablageziel beim Ziehen und Kontextmenü. `folder_hidden`: der
/// Ordner „Skizzen“ ist ausgeblendet (dämpft wie bei den Skizzen).
fn group_row(
    ui: &mut egui::Ui,
    state: &AppState,
    action: &mut Option<Action>,
    g: SketchGroupId,
    indent: f32,
    folder_hidden: bool,
) {
    let Some(grp) = state.document.sketch_groups().group(g) else {
        return;
    };
    let name = grp.name.clone();
    // Während einer Isolierung zeigt das Auge den wirksamen Stand (TP 8 E3).
    let own_hidden = state.own_group_hidden(g);
    let hidden =
        folder_hidden || own_hidden || crate::sketch_tree::group_hidden(&state.document, g);
    let open = state.tree_groups_open.contains(&g);
    let selected = state.selected_sketch_group() == Some(g);
    let (full, resp) = ui.allocate_exact_size(
        vec2(ui.available_width(), ROW_HEIGHT),
        Sense::click_and_drag(),
    );
    remember(ui, rows_id(), (name.clone(), full));
    let rect = egui::Rect::from_min_max(full.min + vec2(indent, 0.0), full.max);
    let enabled = ui.is_enabled();
    resp.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::DisclosureTriangle, enabled, open, &name)
    });
    let p = theme::palette(ui.visuals().dark_mode);
    let hovered = resp.hovered() && enabled;
    let drop_ok =
        |item: GroupItem| crate::sketch_tree::drop_target_ok(&state.document, item, Some(g));
    let drop_hover = resp
        .dnd_hover_payload::<GroupItem>()
        .is_some_and(|item| drop_ok(*item));
    if selected {
        ui.painter()
            .rect_filled(rect, theme::RADIUS_SM, p.bg_active);
    } else if hovered || drop_hover {
        ui.painter().rect_filled(rect, theme::RADIUS_SM, p.bg_field);
    }
    let weak = ui.visuals().weak_text_color();
    let ink = if hidden {
        weak
    } else {
        row_ink(ui, selected || hovered)
    };
    // Pfeil wie am Ordnerkopf.
    let caret_c = egui::pos2(rect.min.x + theme::SPACE_1 + CARET / 2.0, rect.center().y);
    let h = CARET / 2.0;
    let points = if open {
        vec![
            caret_c + vec2(-h, -h / 2.0),
            caret_c + vec2(h, -h / 2.0),
            caret_c + vec2(0.0, h / 2.0 + 1.0),
        ]
    } else {
        vec![
            caret_c + vec2(-h / 2.0, -h),
            caret_c + vec2(h / 2.0 + 1.0, 0.0),
            caret_c + vec2(-h / 2.0, h),
        ]
    };
    ui.painter()
        .add(egui::Shape::convex_polygon(points, ink, egui::Stroke::NONE));
    let eye_x = rect.min.x + theme::SPACE_1 + CARET + theme::SPACE_1;
    let icon_rect = egui::Rect::from_center_size(
        egui::pos2(eye_x + EYE_W + ICON_SIZE / 2.0, rect.center().y),
        vec2(ICON_SIZE, ICON_SIZE),
    );
    paint_source(ui.painter(), icon_rect, IconSource::Font(Icon::Folder), ink);
    // Ein zu langer Name wird mit „…“ gekürzt (wie bei den Skizzenzeilen), ganz im Hinweis.
    let name_x = icon_rect.right() + theme::SPACE_2;
    let mut job = egui::text::LayoutJob::simple_singleline(name.clone(), theme::label_font(), ink);
    job.wrap = egui::text::TextWrapping {
        max_width: (rect.max.x - theme::SPACE_2 - name_x).max(0.0),
        max_rows: 1,
        break_anywhere: true,
        overflow_character: Some('…'),
    };
    let galley = ui.painter().layout_job(job);
    let shortened = galley.elided;
    let pos = egui::pos2(name_x, rect.center().y - galley.size().y / 2.0);
    ui.painter_at(rect).galley(pos, galley, ink);
    let resp = if shortened {
        resp.on_hover_text(&name)
    } else {
        resp
    };
    // Pfeil und Auge liegen über der Zeile (ohne eigenen Layout-Bereich).
    let caret_rect = egui::Rect::from_min_max(rect.min, egui::pos2(eye_x, rect.max.y));
    let caret = ui.interact(
        caret_rect,
        ui.scope_id().with(("caret-group", g.0)),
        Sense::click(),
    );
    let eye_rect =
        egui::Rect::from_min_size(egui::pos2(eye_x, rect.min.y), vec2(EYE_W, ROW_HEIGHT));
    let texts = (tr!("tree-show-item"), tr!("tree-hide-item"));
    let covered = crate::sketch_tree::covered_by_group(&state.document, GroupItem::Group(g));
    let eye = eye_at_covered(
        ui,
        eye_rect,
        ("eye-group", g.0),
        &name,
        (own_hidden, hidden),
        covered,
        texts,
    );
    resp.dnd_set_drag_payload(GroupItem::Group(g));
    let dropped = resp
        .dnd_release_payload::<GroupItem>()
        .map(|item| *item)
        .filter(|item| drop_ok(*item));
    if let Some(item) = dropped {
        *action = Some(Action::MoveToGroup(item, Some(g)));
    } else if eye {
        *action = Some(Action::ToggleGroupHidden(g));
    } else if caret.clicked() || resp.double_clicked() {
        *action = Some(Action::FoldGroup(g));
    } else if resp.clicked() {
        *action = Some(Action::SelectGroup(g));
    }
    resp.context_menu(|ui| group_menu(ui, action, g));
}

/// Kontextmenü einer Gruppenzeile: „Umbenennen“, „Gruppe auflösen“ und „Löschen“ (löst die
/// Gruppe ebenfalls auf und löscht keine Skizze, **Annahme**).
fn group_menu(ui: &mut egui::Ui, action: &mut Option<Action>, g: SketchGroupId) {
    let km = crate::keymap::mouse::current(ui.ctx());
    let key_button = |label: String, a: crate::keymap::Action| {
        let keys = crate::keymap::shortcut_hint(&km, a);
        let b = egui::Button::new(label);
        if keys.is_empty() {
            b
        } else {
            b.shortcut_text(egui::RichText::new(keys).font(theme::kbd_font()))
        }
    };
    if ui.button(tr!("tree-rename")).clicked() {
        *action = Some(Action::RenameGroup(g));
        ui.close();
    }
    let ungroup = key_button(
        tr!("tree-group-ungroup"),
        crate::keymap::Action::SketchGroupUngroup,
    );
    if ui.add(ungroup).clicked() {
        *action = Some(Action::Ungroup(g));
        ui.close();
    }
    ui.separator();
    let delete = key_button(tr!("tree-delete"), crate::keymap::Action::DeleteSelection);
    if ui.add(delete).clicked() {
        *action = Some(Action::Ungroup(g));
        ui.close();
    }
}

/// Warum „Bearbeiten“ am Körper des Schritts `id` nichts öffnen würde: Ein eingelesener STEP-Körper
/// hat kein Fenster zum Bearbeiten (nur Verschieben, Maßstab usw. als eigene Schritte).
pub fn step_body_edit_block(state: &AppState, id: FeatureId) -> Option<String> {
    matches!(
        state.document.feature(id).map(|f| &f.kind),
        Some(FeatureKind::StepBody { .. })
    )
    .then(|| tr!("tree-edit-step-body"))
}

/// Kontextmenü einer Körper- oder Skizzenzeile für das Feature `id`. `sketch` (nur bei
/// Skizzen): ob sie verlorene Projektionen hat.
fn feature_menu(
    ui: &mut egui::Ui,
    action: &mut Option<Action>,
    id: FeatureId,
    suppressed: bool,
    sketch: Option<(bool, Option<bool>)>,
    edit_block: Option<String>,
) {
    let pick = |action: &mut Option<Action>, a: Action, ui: &mut egui::Ui| {
        *action = Some(a);
        ui.close();
    };
    // Die Tasten der Menüeinträge stehen rechts, wie sie in den Einstellungen belegt sind.
    let km = crate::keymap::mouse::current(ui.ctx());
    let key_button = |label: &str, a: crate::keymap::Action| {
        let keys = crate::keymap::shortcut_hint(&km, a);
        let b = egui::Button::new(label);
        if keys.is_empty() {
            b
        } else {
            b.shortcut_text(egui::RichText::new(keys).font(theme::kbd_font()))
        }
    };
    let edit = ui.add_enabled(edit_block.is_none(), egui::Button::new(tr!("tree-edit")));
    let edit = match edit_block {
        Some(why) => edit.on_disabled_hover_text(why),
        None => edit,
    };
    if edit.clicked() {
        pick(action, Action::Edit(id), ui);
    }
    rename_and_suppress(ui, action, id, suppressed);
    if let Some((lost, dimensions)) = sketch {
        ui.separator();
        for (label, act, key) in [
            (
                tr!("tree-extrude"),
                Action::Extrude(id),
                Some(crate::keymap::Action::ExtrudeSketch),
            ),
            (
                tr!("tree-revolve"),
                Action::Revolve(id),
                Some(crate::keymap::Action::RevolveSketch),
            ),
        ] {
            let button = match key {
                Some(k) => key_button(&label, k),
                None => egui::Button::new(label),
            };
            if ui.add(button).clicked() {
                pick(action, act, ui);
            }
        }
        // Ändert nur die vorhandene Skizze; nicht gesperrt (wie „Bearbeiten“).
        let redefine = key_button(
            &tr!("tree-redefine-plane"),
            crate::keymap::Action::SketchRedefinePlane,
        );
        if ui.add(redefine).clicked() {
            pick(action, Action::RedefinePlane(id), ui);
        }
        // Schreibt nur eine Datei, ändert nichts (Skizzen 11b); nicht gesperrt.
        let save_dxf = key_button(
            &tr!("tree-save-as-dxf"),
            crate::keymap::Action::SketchSaveAsDxf,
        );
        if ui.add(save_dxf).clicked() {
            pick(action, Action::SaveAsDxf(id), ui);
        }
        // Fusion „Gruppe erstellen“ (Skizzen 11b): die gewählten Skizzen und diese Zeile.
        let group = key_button(
            &tr!("tree-group-create"),
            crate::keymap::Action::SketchGroupCreate,
        );
        if ui.add(group).clicked() {
            pick(action, Action::CreateGroup(id), ui);
        }
        // Haken „Maße anzeigen“ der fertigen Skizze (Skizzen 12, Task 9); bei der geöffneten
        // Skizze steht er im Skizzenfeld, hier fehlt er.
        if let Some(on) = dimensions {
            let mut checked = on;
            if ui
                .checkbox(&mut checked, tr!("tree-sketch-show-dimension"))
                .clicked()
            {
                pick(action, Action::ToggleSketchDimensions(id), ui);
            }
        }
        // Nur an Skizzen mit verlorenen Projektionen (Skizzen 11a).
        if lost {
            let manage = key_button(
                &tr!("action-manage-lost-projections"),
                crate::keymap::Action::ManageLostProjections,
            );
            if ui.add(manage).clicked() {
                pick(action, Action::ManageLostProjections(id), ui);
            }
        }
    }
    delete_entry(ui, action, id);
}

/// „Umbenennen“ und „Unterdrücken“/„Aktivieren“ eines Kontextmenüs.
fn rename_and_suppress(
    ui: &mut egui::Ui,
    action: &mut Option<Action>,
    id: FeatureId,
    suppressed: bool,
) {
    if ui.button(tr!("tree-rename")).clicked() {
        *action = Some(Action::Rename(id));
        ui.close();
    }
    let toggle = if suppressed {
        tr!("tree-activate")
    } else {
        tr!("tree-suppress")
    };
    if ui.button(toggle).clicked() {
        *action = Some(Action::ToggleSuppress(id));
        ui.close();
    }
}

/// Trennlinie und „Löschen“ mit der Taste aus der Belegung.
fn delete_entry(ui: &mut egui::Ui, action: &mut Option<Action>, id: FeatureId) {
    ui.separator();
    let km = crate::keymap::mouse::current(ui.ctx());
    let keys = crate::keymap::shortcut_hint(&km, crate::keymap::Action::DeleteSelection);
    let mut b = egui::Button::new(tr!("tree-delete"));
    if !keys.is_empty() {
        b = b.shortcut_text(egui::RichText::new(keys).font(theme::kbd_font()));
    }
    if ui.add(b).clicked() {
        *action = Some(Action::Delete(id));
        ui.close();
    }
}

/// Menüeintrag „Auswahlsatz erstellen“ (TP 8; Rechtsklick in Ansicht und Browser); gesperrt ohne
/// `enabled` (alte Version, nichts gewählt).
pub fn selection_set_create_entry(ui: &mut egui::Ui, enabled: bool) -> bool {
    ui.add_enabled(enabled, egui::Button::new(tr!("selection-set-create")))
        .clicked()
}

/// Warnung einer Auswahlsatz-Zeile: „n Elemente nicht gefunden“, wenn sich Elemente nach dem
/// aktuellen Rechenstand nicht auflösen lassen (verlorener Bezug, kein Fehler); sonst `None`.
pub fn selection_set_warning(state: &AppState, id: SelectionSetId) -> Option<String> {
    let missing = state.set_missing(id);
    (missing > 0).then(|| tr!("selection-set-missing", n = missing))
}

/// Zeilen des Ordners „Auswahlsätze“ (TP 8, Spec §5.6): Klick wählt den Inhalt (Strg schaltet
/// um, Umschalt fügt hinzu), Kontextmenü Auswählen, Aktualisieren, Umbenennen, Löschen. Ein
/// Satz im Umbenennen zeigt statt der Zeile das Namensfeld. Verlorene Elemente: Warnzeichen und
/// Hinweis „n Elemente nicht gefunden“.
fn selection_sets(
    ui: &mut egui::Ui,
    state: &mut AppState,
    read_only: bool,
    action: &mut Option<Action>,
) {
    let rows: Vec<(SelectionSetId, String)> = state
        .document
        .selection_sets()
        .sets
        .iter()
        .map(|s| (s.id, s.name.clone()))
        .collect();
    let warn_color = theme::palette(ui.visuals().dark_mode).warning;
    // Das Namensfeld schreibt in diese Kopie; danach geht sie zurück in den Zustand.
    let mut rename = state.selection_set_rename.clone();
    if rename.is_none() {
        ui.ctx()
            .data_mut(|d| d.remove::<u64>(set_rename_started_id()));
    }
    for (id, name) in rows {
        if let Some((rid, text)) = rename.as_mut()
            && *rid == id
            && !read_only
        {
            set_rename_field(ui, id, text, action);
            continue;
        }
        let warning = selection_set_warning(state, id);
        let resp = row_lead(
            ui,
            0.0,
            EYE_W,
            false,
            &name,
            None,
            warning.as_deref().map(|w| (w, warn_color)),
            None,
            |p, rect, c| match warning {
                Some(_) => paint_source(p, rect, IconSource::Font(Icon::Warning), warn_color),
                None => paint_source(p, rect, IconSource::Font(Icon::ToolSelect), c),
            },
        );
        let resp = match &warning {
            Some(w) => resp.on_hover_text(w),
            None => resp,
        };
        if resp.clicked() {
            // Strg und Umschalt zählen auch, wenn sie nur beim Klick selbst gedrückt waren.
            let m = ui.input(|i| {
                i.events.iter().fold(i.modifiers, |m, e| match e {
                    egui::Event::PointerButton { modifiers, .. } => m | *modifiers,
                    _ => m,
                })
            });
            let (ctrl, shift) = (m.command || m.ctrl, m.shift);
            *action = Some(Action::SelectSet(
                id,
                SelectMode::from_modifiers(ctrl, shift),
            ));
        }
        resp.context_menu(|ui| {
            if ui.button(tr!("selection-set-select")).clicked() {
                *action = Some(Action::SelectSet(id, SelectMode::Replace));
                ui.close();
            }
            ui.add_enabled_ui(!read_only, |ui| {
                if ui.button(tr!("selection-set-update")).clicked() {
                    *action = Some(Action::UpdateSet(id));
                    ui.close();
                }
                if ui.button(tr!("tree-rename")).clicked() {
                    *action = Some(Action::RenameSet(id));
                    ui.close();
                }
                ui.separator();
                if ui.button(tr!("tree-delete")).clicked() {
                    *action = Some(Action::DeleteSet(id));
                    ui.close();
                }
            });
        });
    }
    state.selection_set_rename = rename;
}

fn set_rename_started_id() -> egui::Id {
    egui::Id::unique("planora-tree-set-rename-started")
}

fn named_view_rename_started_id() -> egui::Id {
    egui::Id::unique("planora-tree-named-view-rename-started")
}

/// Namensfeld eines Auswahlsatzes in seiner Zeile (wie das Namensfeld einer Zeitleistengruppe):
/// beim ersten Bild Fokus und ganzer Name gewählt; Enter übernimmt, Esc oder Fokusverlust bricht
/// ab.
fn set_rename_field(
    ui: &mut egui::Ui,
    id: SelectionSetId,
    text: &mut String,
    action: &mut Option<Action>,
) {
    inline_rename_field(
        ui,
        InlineRename {
            field: egui::Id::unique("planora-tree-set-name").with(id.0),
            started: set_rename_started_id(),
            key: id.0,
            limit: planora_feature::MAX_SELECTION_SET_NAME_CHARS,
            hint: tr!("selection-set-rename-label"),
            commit: Action::CommitSetRename,
            cancel: Action::CancelSetRename,
        },
        text,
        action,
    );
}

/// Was ein Namensfeld in einer Browserzeile ausmacht.
struct InlineRename {
    /// Kennung des Textfelds.
    field: egui::Id,
    /// Merker, ob das Feld schon sein erstes Bild hatte.
    started: egui::Id,
    /// Kennung des umbenannten Eintrags (für den Merker).
    key: u64,
    /// Höchstzahl der Zeichen.
    limit: usize,
    /// Hinweistext.
    hint: String,
    /// Aktion bei Enter.
    commit: Action,
    /// Aktion bei Esc oder Fokusverlust.
    cancel: Action,
}

/// Namensfeld in der Zeile des Eintrags `r.key`: beim ersten Bild Fokus und ganzer Name gewählt;
/// Enter gibt `r.commit`, Esc oder Fokusverlust `r.cancel`.
fn inline_rename_field(
    ui: &mut egui::Ui,
    r: InlineRename,
    text: &mut String,
    action: &mut Option<Action>,
) {
    let InlineRename {
        field: field_id,
        started,
        key,
        limit,
        hint,
        commit,
        cancel,
    } = r;
    let first = ui.ctx().data(|d| d.get_temp::<u64>(started)) != Some(key);
    let (full, _) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_HEIGHT), Sense::hover());
    let rect = egui::Rect::from_min_max(
        egui::pos2(full.min.x + theme::SPACE_2 + EYE_W, full.min.y + 1.0),
        egui::pos2(full.max.x - theme::SPACE_2, full.max.y - 1.0),
    );
    let response = ui
        .scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
            theme::text_field(
                ui,
                egui::TextEdit::singleline(text)
                    .id(field_id)
                    .desired_width(rect.width())
                    .char_limit(limit),
            )
        })
        .inner
        .on_hover_text(hint);
    if first {
        response.request_focus();
        if !ui.ctx().will_discard() {
            ui.ctx().data_mut(|d| d.insert_temp(started, key));
        }
        // Der ganze Name ist gewählt: Tippen ersetzt ihn.
        let mut st = egui::TextEdit::load_state(ui.ctx(), field_id).unwrap_or_default();
        let n = text.chars().count();
        st.cursor.set_char_range(Some(egui::text::CCursorRange::two(
            egui::text::CCursor::new(0),
            egui::text::CCursor::new(n),
        )));
        st.store(ui.ctx(), field_id);
        return;
    }
    if response.lost_focus() {
        let (enter, esc) = ui.input(|i| {
            (
                i.key_pressed(egui::Key::Enter),
                i.key_pressed(egui::Key::Escape),
            )
        });
        *action = Some(if enter && !esc { commit } else { cancel });
    }
}

/// Zeilen des Ordners „Benannte Ansichten“ (TP 8, Spec §5.5): Oben, Vorne, Rechts, Start (fest)
/// und die eigenen Ansichten. Doppelklick und „Anwenden“ stellen die Ansicht her (das geht auch
/// auf einer alten Version); „Umbenennen“ und „Löschen“ gibt es nur bei eigenen Ansichten, „Start“
/// hat „Aktuelle Ansicht als Start festlegen“ und „Start zurücksetzen“. Was ändert, ist gesperrt,
/// solange auch der Befehl gesperrt wäre (alte Version, Schritt in Bearbeitung).
fn named_views(ui: &mut egui::Ui, state: &mut AppState, action: &mut Option<Action>) {
    let locked = state.view_edit_lock().is_some();
    let has_home = state.document.named_views().home.is_some();
    let user: Vec<(NamedViewId, String)> = state
        .document
        .named_views()
        .user
        .iter()
        .map(|v| (v.id, v.name.clone()))
        .collect();
    let apply = tr!("named-view-apply");
    // Name, Aktion beim Anwenden, Symbol.
    type Make = fn() -> Action;
    let fixed: [(String, Make, Icon); 4] = [
        (
            tr!("render-face-top"),
            || Action::ApplyStandardView(ViewFace::Top),
            Icon::ViewFace,
        ),
        (
            tr!("render-face-front"),
            || Action::ApplyStandardView(ViewFace::Front),
            Icon::ViewFace,
        ),
        (
            tr!("render-face-right"),
            || Action::ApplyStandardView(ViewFace::Right),
            Icon::ViewFace,
        ),
        (tr!("action-view-home"), || Action::ApplyHome, Icon::Home),
    ];
    for (name, make, icon) in fixed {
        let is_home = matches!(make(), Action::ApplyHome);
        let resp = row_lead(
            ui,
            0.0,
            EYE_W,
            false,
            &name,
            None,
            None,
            None,
            |p, rect, c| paint_source(p, rect, IconSource::Font(icon), c),
        );
        if resp.double_clicked() {
            *action = Some(make());
        }
        resp.context_menu(|ui| {
            if ui.button(&apply).clicked() {
                *action = Some(make());
                ui.close();
            }
            if is_home {
                ui.add_enabled_ui(!locked, |ui| {
                    ui.menu_button(tr!("named-view-set-home"), |ui| {
                        for (fit, text) in [
                            (true, tr!("cube-menu-home-fit")),
                            (false, tr!("cube-menu-home-fixed")),
                        ] {
                            if ui.button(text).clicked() {
                                *action = Some(Action::SetHome(fit));
                                ui.close();
                            }
                        }
                    });
                });
                let reset = egui::Button::new(tr!("cube-menu-reset-home"));
                if ui.add_enabled(!locked && has_home, reset).clicked() {
                    *action = Some(Action::ResetHome);
                    ui.close();
                }
            }
        });
    }
    // Das Namensfeld schreibt in diese Kopie; danach geht sie zurück in den Zustand.
    let mut rename = state.named_view_rename.clone();
    if rename.is_none() {
        ui.ctx()
            .data_mut(|d| d.remove::<u64>(named_view_rename_started_id()));
    }
    for (id, name) in user {
        if let Some((rid, text)) = rename.as_mut()
            && *rid == id
            && !locked
        {
            inline_rename_field(
                ui,
                InlineRename {
                    field: egui::Id::unique("planora-tree-named-view-name").with(id.0),
                    started: named_view_rename_started_id(),
                    key: id.0,
                    limit: planora_feature::MAX_NAMED_VIEW_NAME_CHARS,
                    hint: tr!("named-view-rename"),
                    commit: Action::CommitNamedViewRename,
                    cancel: Action::CancelNamedViewRename,
                },
                text,
                action,
            );
            continue;
        }
        let resp = row_lead(
            ui,
            0.0,
            EYE_W,
            false,
            &name,
            None,
            None,
            None,
            |p, rect, c| paint_source(p, rect, IconSource::Font(Icon::ViewIso), c),
        );
        if resp.double_clicked() {
            *action = Some(Action::ApplyNamedView(id));
        }
        resp.context_menu(|ui| {
            if ui.button(&apply).clicked() {
                *action = Some(Action::ApplyNamedView(id));
                ui.close();
            }
            ui.add_enabled_ui(!locked, |ui| {
                if ui.button(tr!("named-view-rename")).clicked() {
                    *action = Some(Action::RenameNamedView(id));
                    ui.close();
                }
                ui.separator();
                if ui.button(tr!("named-view-delete")).clicked() {
                    *action = Some(Action::DeleteNamedView(id));
                    ui.close();
                }
            });
        });
    }
    state.named_view_rename = rename;
}

/// Ordner „Ursprung“: Punkt, Achsen ([`origin_parts`]) und die drei Grundebenen. Ist ein Ebenen-Fenster offen, füllt ein Klick
/// dessen aktives Feld; im Wahlmodus „Skizzenebene neu festlegen“ setzt er die Skizze auf die
/// Grundebene; wählt ein Fenster eine Richtung, wird sie die Richtung; sonst nur zur
/// Anzeige.
fn origin(ui: &mut egui::Ui, state: &AppState, read_only: bool, action: &mut Option<Action>) {
    let redefining = state.pending_pick.is_some();
    let direction = crate::pull_pick::picking_direction(state);
    let picking = redefining || direction || state.plane_pick.is_some();
    origin_parts(ui, state, read_only, action);
    for (plane, std) in
        planes()
            .into_iter()
            .zip([StandardPlane::XY, StandardPlane::XZ, StandardPlane::YZ])
    {
        let shown = state.is_origin_plane_shown(std);
        let color = (!shown).then(|| ui.visuals().weak_text_color());
        let resp = row_lead(
            ui,
            0.0,
            EYE_W,
            state.selected_origin_plane() == Some(std),
            &plane,
            color,
            None,
            None,
            |p, rect, c| paint_source(p, rect, IconSource::Font(Icon::SketchOnPlane), c),
        )
        .on_hover_text(
            if state.pending_pick == Some(crate::state::PendingPick::NewSketch) {
                tr!("tree-plane-new-sketch-hint")
            } else if redefining {
                tr!("tree-plane-redefine-hint")
            } else if direction {
                tr!("tree-direction-pick-hint")
            } else if picking {
                tr!("tree-plane-pick-hint")
            } else {
                tr!("tree-plane-hint")
            },
        );
        let texts = (tr!("tree-show-item"), tr!("tree-hide-item"));
        let full = resp.rect;
        let key = ("eye-origin", format!("{std:?}"));
        // Eigener Bereich käme mit Abstand im Layout: gesperrt heißt hier gedämpft und ohne Wirkung.
        let eye = eye_button(ui, full, key, &plane, (!shown, !shown || read_only), texts);
        if eye && !read_only {
            *action = Some(Action::ToggleOrigin(std));
        } else if eye {
            // Das Auge auf einer alten Version wählt auch nichts.
        } else if picking && resp.clicked() {
            *action = Some(Action::PickStandard(std));
        } else if resp.clicked() {
            *action = Some(Action::SelectOrigin(std));
        }
        // Auf einer alten Version ist alles im Menü gesperrt.
        resp.context_menu(|ui| {
            if ui
                .add_enabled(!read_only, egui::Button::new(tr!("tree-create-sketch")))
                .clicked()
            {
                *action = Some(Action::SketchOnOrigin(std));
                ui.close();
            }
            // Spec §5.5: Grundebenen ohne „In Zeitachse suchen“; gilt auch in alten Versionen.
            find_entries(ui, state, action, FindRow::Origin(std));
            ui.separator();
            if selection_set_create_entry(ui, !read_only) {
                *action = Some(Action::CreateSetFromRow(Pick::OriginPlane(std)));
                ui.close();
            }
        });
    }
}

/// Punkt und Achsen des Ursprungs als Zeilen über den Grundebenen (Reihenfolge wie in Fusion),
/// jede mit eigenem Auge (Vorgabe: aus). Ein Klick füllt das Feld, das gerade auf einen Punkt oder
/// eine Achse wartet, sonst wählt er sie.
fn origin_parts(ui: &mut egui::Ui, state: &AppState, read_only: bool, action: &mut Option<Action>) {
    use crate::ucs_part::ORIGIN;
    let direction = crate::pull_pick::picking_direction(state);
    let parts = UcsPart::ALL
        .into_iter()
        .filter(|p| !matches!(p, UcsPart::Plane(_)));
    for part in parts {
        let name = ucs_part_name(part);
        let shown = state.is_ucs_part_shown(ORIGIN, part);
        let icon = FeatureIcon::UcsPart(part);
        let resp = row_lead(
            ui,
            0.0,
            EYE_W,
            state.primary_pick() == Some(Pick::UcsPart(ORIGIN, part)),
            &name,
            (!shown).then(|| ui.visuals().weak_text_color()),
            None,
            None,
            |p, rect, c| paint_feature_icon(p, rect, icon, c),
        )
        .on_hover_text(match part {
            UcsPart::Axis(_) if direction => tr!("tree-direction-pick-hint"),
            UcsPart::Origin => tr!("tree-origin-point-hint"),
            _ => tr!("tree-origin-axis-hint"),
        });
        let texts = (tr!("tree-show-item"), tr!("tree-hide-item"));
        let key = ("eye-origin-part", part);
        let eye = eye_button(
            ui,
            resp.rect,
            key,
            &name,
            (!shown, !shown || read_only),
            texts,
        );
        if eye && !read_only {
            *action = Some(Action::ToggleUcsPart(ORIGIN, part));
        } else if !eye && resp.clicked() {
            *action = Some(Action::SelectUcsPart(ORIGIN, part));
        }
    }
}

/// Ist `id` eine Konstruktionsachse?
fn is_axis_feature(state: &AppState, id: FeatureId) -> bool {
    state.construct_kind(id) == Some(ConstructKind::Axis)
}

/// Die Konstruktionsachse oder der Konstruktionspunkt `id` als Wahl für das Werkzeug der offenen
/// Skizze, wenn es gerade danach fragt: „3D-Geometrie einbeziehen“, „Projizieren“ (Achsen und
/// Punkte, Filter „Objekte“) oder das aktive Feld eines Dialogs („Auf Fläche projizieren“, Achse des
/// Drehprofils). Dieselben Regeln wie in der Ansicht.
fn sketch_tool_pick(state: &AppState, id: FeatureId) -> Option<IncludePick> {
    use crate::sketch_kinds::ToolKind;
    let se = state.sketch_session.as_ref()?;
    if se.tool != crate::sketch_state::Tool::ProjectEdge || se.relink.is_some() {
        return None;
    }
    let kind = se.kinds.project;
    let filter = if kind.picks_like_include() {
        crate::spun_profile_dialog::pick_filter(state)
    } else if kind == ToolKind::Project && se.project.filter == ProjectFilter::Entities {
        PickFilter::PROJECT
    } else {
        return None;
    };
    match state.construct_kind(id)? {
        ConstructKind::Axis if filter.axes => Some(IncludePick::ConstructionAxis(id)),
        ConstructKind::Point if filter.points => Some(IncludePick::ConstructionPoint(id)),
        _ => None,
    }
}

/// Gibt die Wahl aus [`sketch_tool_pick`] an das Werkzeug; Fehler stehen in der Meldung der
/// Skizze bzw. im Dialog.
fn take_sketch_tool_pick(state: &mut AppState, pick: IncludePick) {
    use crate::sketch_kinds::ToolKind;
    let Some((kind, link)) = state
        .sketch_session
        .as_ref()
        .map(|se| (se.kinds.project, se.project.link))
    else {
        return;
    };
    match (kind, pick) {
        (ToolKind::Project, IncludePick::ConstructionAxis(id)) => {
            let _ =
                state.project_into_sketch(ProjectTarget::Axis(AxisPick::Construction(id)), link);
        }
        (ToolKind::Project, IncludePick::ConstructionPoint(id)) => {
            let target = ProjectTarget::Point(PointPick::Construction(id));
            let _ = state.project_into_sketch(target, link);
        }
        (ToolKind::Include3d, pick) => {
            let _ = state.include_into_sketch(pick);
        }
        (_, pick) => {
            crate::surface_project_dialog::deliver(state, pick);
        }
    }
}

/// Ist `id` eine Konstruktionsebene?
fn is_plane_feature(state: &AppState, id: FeatureId) -> bool {
    state.construct_kind(id) == Some(ConstructKind::Plane)
}

/// Gibt es eine Konstruktionsebene, -achse, einen -punkt oder ein Benutzerkoordinatensystem (dann
/// steht der Ordner „Konstruktion“ im Baum)?
pub(crate) fn has_construction(state: &AppState) -> bool {
    let copied = state.document.construction_copies().next().is_some();
    copied
        || state.document.features().iter().any(|f| {
            matches!(
                f.kind,
                FeatureKind::Plane(_)
                    | FeatureKind::Axis(_)
                    | FeatureKind::Point(_)
                    | FeatureKind::Ucs(_)
            )
        })
}

/// Ordner „Konstruktion“: je Konstruktionsebene, -achse, -punkt und Benutzerkoordinatensystem (in
/// der Reihenfolge des Verlaufs) eine Zeile mit Status und Kontextmenü (Bearbeiten, Skizze
/// erstellen nur bei Ebenen, Umbenennen, Unterdrücken, Löschen); unter einem aufgeklappten
/// Benutzerkoordinatensystem seine Kinder ([`ucs_parts`]). Kopien aus „Anordnung“ und „Spiegeln“
/// stehen an der Stelle ihres Schritts ([`copy_menu`]).
fn construction(ui: &mut egui::Ui, state: &AppState, action: &mut Option<Action>) {
    let weak = ui.visuals().weak_text_color();
    prime_status_words(ui);
    for ConstructObject { id, kind, name } in state.construct_objects() {
        // Eine Kopie steht nur da, wenn sie berechnet ist.
        let (suppressed, status) = match state.document.feature(id) {
            Some(f) => (f.suppressed, f.status.clone()),
            None => (false, FeatureStatus::Ok),
        };
        let ucs = kind == ConstructKind::Ucs;
        let caret_lead = if ucs { CARET + theme::SPACE_1 } else { 0.0 };
        let selected = state.selected_feature == Some(id);
        let hidden = state.is_feature_hidden(id);
        let (status, mut color, reason) = status_view(&status, weak, row_error(ui));
        if hidden && color.is_none() {
            color = Some(weak);
        }
        let resp = row_lead(
            ui,
            0.0,
            EYE_W + caret_lead,
            selected,
            &name,
            color,
            status.as_deref().zip(color),
            None,
            |p, rect, c| {
                let icon = match kind {
                    ConstructKind::Axis => FeatureIcon::Axis,
                    ConstructKind::Point => FeatureIcon::Point,
                    ConstructKind::Ucs => FeatureIcon::Ucs,
                    ConstructKind::Plane => FeatureIcon::Plane,
                };
                paint_feature_icon(p, rect, icon, c);
                if state.is_feature_locked(id) {
                    paint_pick_lock(p, rect, c);
                }
            },
        )
        .on_hover_text(reason.unwrap_or_else(|| match kind {
            ConstructKind::Axis => tr!("tree-axis-hint"),
            ConstructKind::Point => tr!("tree-point-hint"),
            ConstructKind::Ucs => tr!("tree-ucs-hint"),
            ConstructKind::Plane => tr!("tree-construction-hint"),
        }));
        let texts = (tr!("tree-show-item"), tr!("tree-hide-item"));
        let eye = (state.own_feature_hidden(id), hidden);
        let eye_key = match kind {
            ConstructKind::Axis => "eye-axis",
            ConstructKind::Point => "eye-point",
            ConstructKind::Ucs => "eye-ucs",
            ConstructKind::Plane => "eye-plane",
        };
        if eye_button(ui, resp.rect, (eye_key, id), &name, eye, texts) {
            *action = Some(Action::ToggleFeatureHidden(id));
        }
        let open = ucs && state.tree_ucs_open.contains(&id);
        if resp.double_clicked() {
            *action = Some(Action::Edit(id.owner()));
        } else if resp.clicked() {
            let ctrl = ui.input(|i| i.modifiers.command || i.modifiers.ctrl);
            *action = Some(if ctrl {
                Action::ToggleStep(id)
            } else {
                Action::Select(id)
            });
        }
        if ucs && fold_caret(ui, &resp, EYE_W, ("ucs-caret", id), &name, open) {
            *action = Some(Action::FoldUcs(id));
        }
        let set_entry = |ui: &mut egui::Ui, action: &mut Option<Action>| {
            ui.separator();
            if selection_set_create_entry(ui, !state.read_only_view) {
                let pick = if kind == ConstructKind::Axis {
                    Pick::Axis(id)
                } else {
                    Pick::Plane(id)
                };
                *action = Some(Action::CreateSetFromRow(pick));
                ui.close();
            }
        };
        if id.copy_number().is_some() {
            resp.context_menu(|ui| {
                copy_menu(ui, action, id, kind == ConstructKind::Plane);
                selectable_entry(ui, state, action, Vec::new(), vec![id]);
                find_entries(ui, state, action, FindRow::Feature(id));
                if matches!(kind, ConstructKind::Plane | ConstructKind::Axis) {
                    set_entry(ui, action);
                }
            });
            continue;
        }
        match kind {
            ConstructKind::Axis => {
                resp.context_menu(|ui| {
                    axis_menu(ui, action, id, suppressed);
                    selectable_entry(ui, state, action, Vec::new(), vec![id]);
                    find_entries(ui, state, action, FindRow::Feature(id));
                    set_entry(ui, action);
                });
                continue;
            }
            // Punkt und BKS: dieselben Befehle wie die Achse; Auswahlmengen kennen sie nicht.
            ConstructKind::Point | ConstructKind::Ucs => {
                resp.context_menu(|ui| {
                    axis_menu(ui, action, id, suppressed);
                    selectable_entry(ui, state, action, Vec::new(), vec![id]);
                    find_entries(ui, state, action, FindRow::Feature(id));
                });
                if open {
                    ucs_parts(ui, state, action, id, hidden);
                }
                continue;
            }
            ConstructKind::Plane => {}
        }
        // „Skizze erstellen“ nur auf einer berechneten Ebene.
        let sketch_block = state
            .document
            .plane_frame(id)
            .is_none()
            .then(|| tr!("state-plane-not-computed"));
        resp.context_menu(|ui| {
            plane_menu(ui, action, id, suppressed, sketch_block.clone());
            selectable_entry(ui, state, action, Vec::new(), vec![id]);
            find_entries(ui, state, action, FindRow::Feature(id));
            set_entry(ui, action);
        });
    }
}

/// Name des Kinds `part` eines Benutzerkoordinatensystems (wie in Fusion fest, nicht umbenennbar).
pub fn ucs_part_name(part: UcsPart) -> String {
    match part {
        UcsPart::Origin => tr!("ucs-part-origin"),
        UcsPart::Axis(StdAxis::X) => tr!("ucs-part-x"),
        UcsPart::Axis(StdAxis::Y) => tr!("ucs-part-y"),
        UcsPart::Axis(StdAxis::Z) => tr!("ucs-part-z"),
        UcsPart::Plane(StandardPlane::XY) => tr!("ucs-part-xy"),
        UcsPart::Plane(StandardPlane::XZ) => tr!("ucs-part-xz"),
        UcsPart::Plane(StandardPlane::YZ) => tr!("ucs-part-yz"),
    }
}

/// Die sieben Kinder des Benutzerkoordinatensystems `id` als Zeilen darunter, jede mit eigenem
/// Auge (Vorgabe: aus); die Ebenen bieten „Skizze erstellen“. Umbenennen und Löschen gibt es nicht.
/// `covered`: Das BKS ist ausgeblendet, darum sind auch die Kinder gedämpft; ihre Augen bleiben.
fn ucs_parts(
    ui: &mut egui::Ui,
    state: &AppState,
    action: &mut Option<Action>,
    id: FeatureId,
    covered: bool,
) {
    let weak = ui.visuals().weak_text_color();
    for part in UcsPart::ALL {
        let name = ucs_part_name(part);
        let shown = state.is_ucs_part_shown(id, part);
        let icon = FeatureIcon::UcsPart(part);
        let resp = row_lead(
            ui,
            BODY_INDENT,
            EYE_W,
            state.primary_pick() == Some(Pick::UcsPart(id, part)),
            &name,
            (covered || !shown).then_some(weak),
            None,
            None,
            |p, rect, c| paint_feature_icon(p, rect, icon, c),
        )
        .on_hover_text(match part {
            UcsPart::Plane(_) => tr!("tree-ucs-plane-hint"),
            _ => tr!("tree-ucs-part-hint"),
        });
        let mut full = resp.rect;
        full.min.x += BODY_INDENT;
        let texts = (tr!("tree-show-item"), tr!("tree-hide-item"));
        let eye = (!shown, covered || !shown);
        if eye_button(ui, full, ("eye-ucs-part", id, part), &name, eye, texts) {
            *action = Some(Action::ToggleUcsPart(id, part));
        } else if resp.clicked() {
            *action = Some(Action::SelectUcsPart(id, part));
        }
        if let UcsPart::Plane(plane) = part {
            // „Skizze erstellen“ nur auf einem berechneten BKS.
            let computed = state.document.ucs_plane(id, plane).is_some();
            resp.context_menu(|ui| {
                if ui
                    .add_enabled(computed, egui::Button::new(tr!("tree-create-sketch")))
                    .on_disabled_hover_text(tr!("state-plane-not-computed"))
                    .clicked()
                {
                    *action = Some(Action::SketchOnUcsPlane(id, plane));
                    ui.close();
                }
            });
        }
    }
}

/// Dreieck zum Auf- und Zuklappen in der Zeile `resp` hinter `lead` Pixeln (dort, wo die Zeile
/// `CARET + SPACE_1` Platz vor dem Symbol lässt). Es liegt über der Zeile (ohne eigenen Platz);
/// liefert, ob es angeklickt wurde. `name` für [`caret_rects`].
fn fold_caret(
    ui: &mut egui::Ui,
    resp: &egui::Response,
    lead: f32,
    key: impl std::hash::Hash + std::fmt::Debug,
    name: &str,
    open: bool,
) -> bool {
    let c = egui::pos2(
        resp.rect.min.x + theme::SPACE_2 + lead + CARET / 2.0,
        resp.rect.center().y,
    );
    let hit = egui::Rect::from_center_size(c, vec2(CARET + theme::SPACE_1, ROW_HEIGHT));
    remember(ui, carets_id(), (name.to_string(), hit));
    let caret = ui.interact(hit, ui.scope_id().with(key), Sense::click());
    let h = CARET / 2.0;
    let points = if open {
        vec![
            c + vec2(-h, -h / 2.0),
            c + vec2(h, -h / 2.0),
            c + vec2(0.0, h / 2.0 + 1.0),
        ]
    } else {
        vec![
            c + vec2(-h / 2.0, -h),
            c + vec2(h / 2.0 + 1.0, 0.0),
            c + vec2(-h / 2.0, h),
        ]
    };
    ui.painter().add(egui::Shape::convex_polygon(
        points,
        row_ink(ui, resp.hovered() || caret.hovered()),
        egui::Stroke::NONE,
    ));
    caret.clicked()
}

/// Ob der Knoten `node` eines Plug-in-Baums aufgeklappt ist: Wurzeln, solange der Nutzer sie
/// nicht zugeklappt hat; andere Zweige nur, wenn er sie aufgeklappt hat.
pub fn plugin_fold_open(state: &AppState, node: &crate::plugin_document::PluginTreeNode) -> bool {
    if node.root {
        !state.plugin_tree_closed.contains(&node.fold)
    } else {
        state.plugin_tree_open.contains(&node.fold)
    }
}

/// Klappt den Zweig mit dem Schlüssel `key` auf oder zu (Wurzeln über `plugin_tree_closed`).
pub fn toggle_plugin_fold(state: &mut AppState, key: u64) {
    let root = state.plugin_nodes.iter().any(|n| n.fold == key && n.root);
    let set = if root {
        &mut state.plugin_tree_closed
    } else {
        &mut state.plugin_tree_open
    };
    if !set.remove(&key) {
        set.insert(key);
    }
}

/// Die Knoten der Plug-ins ([`AppState::plugin_nodes`]): je laufendem Plug-in mit Knoten eine
/// Wurzel mit seinem Namen und darunter seine Knoten (Auge, wenn das Plug-in eine Sichtbarkeit
/// meldet; Rechtsklick zeigt die Befehle des Knotens; Klick wählt, das Dreieck klappt auf),
/// danach die grauen Knoten fehlender Plug-ins „{id} (nicht installiert)“ mit dem Rechtsklick
/// „Daten entfernen …“. Die Wurzel eines Plug-ins startet aufgeklappt (der Nutzer sieht seine
/// Knoten sofort), tiefere Zweige mit Kindern starten zugeklappt; Zeilen außerhalb des sichtbaren
/// Bereichs werden nur übersprungen (feste Zeilenhöhe), so wächst der Aufwand mit den
/// sichtbaren Zeilen.
fn plugin_rows(ui: &mut egui::Ui, state: &AppState, action: &mut Option<Action>) {
    let weak = ui.visuals().weak_text_color();
    // Unter einem zugeklappten Knoten stehen die Zeilen mit größerer Tiefe.
    let mut skip: Option<u16> = None;
    for node in &state.plugin_nodes {
        if let Some(d) = skip {
            if node.depth > d {
                continue;
            }
            skip = None;
        }
        let open = plugin_fold_open(state, node);
        if node.has_children && !open {
            skip = Some(node.depth);
        }
        // Außerhalb des sichtbaren Bereichs: nur den Platz belegen.
        let cursor = ui.cursor().min;
        let full = egui::Rect::from_min_size(cursor, vec2(ui.available_width(), ROW_HEIGHT));
        if !ui.is_rect_visible(full) {
            ui.allocate_space(full.size());
            continue;
        }
        let color = node.missing.then_some(weak);
        let eye_lead = if node.visible.is_some() { EYE_W } else { 0.0 };
        let caret_lead = if node.has_children {
            CARET + theme::SPACE_1
        } else {
            0.0
        };
        let indent = f32::from(node.depth) * FOLDER_INDENT;
        let dark = state.dark;
        let texture = node
            .icon
            .as_ref()
            .and_then(|i| crate::plugin_icons::texture(ui.ctx(), i, dark));
        let default_icon = if node.root { Icon::Folder } else { Icon::File };
        let resp = row_lead(
            ui,
            indent,
            eye_lead + caret_lead,
            false,
            &node.label,
            color,
            None,
            None,
            |p, rect, c| match &texture {
                Some(t) => {
                    let uv = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
                    // Unverfärbt: das Symbol des Plug-ins behält seine Farben.
                    p.image(t.id(), rect, uv, egui::Rgba::WHITE.into());
                }
                None => paint_source(p, rect, IconSource::Font(default_icon), c),
            },
        );
        let resp = match &node.tooltip {
            Some(text) => resp.on_hover_text(text),
            None => resp,
        };
        let mut folded = false;
        if node.has_children {
            // Nur das Dreieck klappt auf und zu.
            folded = fold_caret(
                ui,
                &resp,
                indent + eye_lead,
                ("plugin-caret", node.fold),
                &node.label,
                open,
            );
        }
        if folded {
            *action = Some(Action::PluginFold(node.fold));
        }
        if node.missing {
            resp.context_menu(|ui| {
                if ui.button(tr!("plugin-data-remove")).clicked() {
                    *action = Some(Action::RemovePluginData(node.plugin.clone()));
                    ui.close();
                }
            });
            continue;
        }
        let Some(id) = &node.node else {
            // Wurzel: ein Klick auf die Zeile klappt ebenfalls auf und zu (sie hat keinen Knoten).
            if resp.clicked() && !folded {
                *action = Some(Action::PluginFold(node.fold));
            }
            continue;
        };
        let request = |event| {
            Action::PluginTree(crate::plugin_tree::TreeRequest {
                plugin: node.plugin.clone(),
                workspace: node.workspace.clone(),
                node: id.clone(),
                event,
            })
        };
        if let Some(visible) = node.visible {
            let texts = (tr!("tree-show-item"), tr!("tree-hide-item"));
            let key = ("eye-plugin", &node.plugin, id);
            if eye_button(ui, resp.rect, key, &node.label, (!visible, !visible), texts) {
                *action = Some(request(TreeEvent::SetVisible(!visible)));
            }
        }
        if resp.clicked() && !folded && action.is_none() {
            *action = Some(request(TreeEvent::Select));
        }
        if !node.commands.is_empty() {
            resp.context_menu(|ui| {
                for c in &node.commands {
                    if ui.button(&c.label).clicked() {
                        *action = Some(request(TreeEvent::Command(c.command.clone())));
                        ui.close();
                    }
                }
            });
        }
    }
}

/// Art einer Analysezeile im Browser (jede Art mit eigenem Symbol, Hinweis und Fenster).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnalysisRow {
    CenterOfMass,
    Section,
    Zebra,
    Curvature,
    MinRadius,
    Draft,
    Accessibility,
    Isocurve,
    CurvatureComb,
}

impl AnalysisRow {
    /// Die Art der Analyse `a`, ausdrücklich je Art (nicht „kein Querschnitt = Schwerpunkt“).
    pub fn of(a: &planora_feature::Analysis) -> AnalysisRow {
        match a.kind {
            planora_feature::AnalysisKind::CenterOfMass { .. } => AnalysisRow::CenterOfMass,
            planora_feature::AnalysisKind::Section(_) => AnalysisRow::Section,
            planora_feature::AnalysisKind::Zebra(_) => AnalysisRow::Zebra,
            planora_feature::AnalysisKind::Curvature(_) => AnalysisRow::Curvature,
            planora_feature::AnalysisKind::MinRadius(_) => AnalysisRow::MinRadius,
            planora_feature::AnalysisKind::Draft(_) => AnalysisRow::Draft,
            planora_feature::AnalysisKind::Accessibility(_) => AnalysisRow::Accessibility,
            planora_feature::AnalysisKind::Isocurve(_) => AnalysisRow::Isocurve,
            planora_feature::AnalysisKind::CurvatureComb(_) => AnalysisRow::CurvatureComb,
        }
    }
}

/// Warnung und Hinweis der Analysezeile `id` der Art `kind` (Hinweis mit dem Text der Art).
#[doc(hidden)]
pub fn analysis_row_hint(state: &AppState, id: u32, kind: AnalysisRow) -> (bool, String) {
    match kind {
        AnalysisRow::Section => {
            let warn = crate::section_analysis::has_warning(state, id);
            let own = crate::section_analysis::row_hint(state, id);
            let hint = if warn {
                own
            } else if own.is_empty() {
                tr!("tree-section-hint")
            } else {
                format!("{own}\n{}", tr!("tree-section-hint"))
            };
            (warn, hint)
        }
        AnalysisRow::CenterOfMass => {
            let warn = crate::center_of_mass::has_warning(state, id);
            let own = crate::center_of_mass::row_hint(state, id);
            let hint = if warn {
                own
            } else {
                format!("{own}\n{}", tr!("tree-analysis-hint"))
            };
            (warn, hint)
        }
        AnalysisRow::Zebra => {
            let warn = crate::zebra::has_warning(state, id);
            let hint = if warn {
                crate::zebra::row_hint(state, id)
            } else {
                tr!("tree-zebra-hint")
            };
            (warn, hint)
        }
        AnalysisRow::Curvature => {
            let warn = crate::zebra::has_warning(state, id);
            // Ohne Warnung kann eine Zugänglichkeit ohne freie Ebene noch einen Hinweis haben
            // (`access-too-many`).
            let own = crate::zebra::row_hint(state, id);
            let hint = if warn || !own.is_empty() {
                own
            } else {
                tr!("tree-curvature-hint")
            };
            (warn, hint)
        }
        AnalysisRow::MinRadius => {
            let warn = crate::zebra::has_warning(state, id);
            let hint = if warn {
                crate::zebra::row_hint(state, id)
            } else {
                tr!("tree-min-radius-hint")
            };
            (warn, hint)
        }
        AnalysisRow::Draft => {
            let warn = crate::zebra::has_warning(state, id);
            let own = crate::zebra::row_hint(state, id);
            let hint = if warn || !own.is_empty() {
                own
            } else {
                tr!("tree-draft-hint")
            };
            (warn, hint)
        }
        AnalysisRow::Accessibility => {
            let warn = crate::zebra::has_warning(state, id);
            // Ohne Warnung kann eine Zugänglichkeit ohne freie Ebene noch einen Hinweis haben
            // (`access-too-many`).
            let own = crate::zebra::row_hint(state, id);
            let hint = if warn || !own.is_empty() {
                own
            } else {
                tr!("tree-access-hint")
            };
            (warn, hint)
        }
        AnalysisRow::Isocurve | AnalysisRow::CurvatureComb => {
            let warn = crate::shape_view::has_warning(state, id);
            let hint = if warn {
                crate::shape_view::row_hint(state, id)
            } else if kind == AnalysisRow::Isocurve {
                tr!("tree-iso-hint")
            } else {
                tr!("tree-comb-hint")
            };
            (warn, hint)
        }
    }
}

/// Ordner „Analyse“ (10b, 10c, 10e): je Analyse, Schwerpunkt, Querschnitt oder Zebra, in der
/// Reihenfolge des Anlegens eine Zeile mit Auge, eigenem Symbol je Art, Warnsymbol bei leerer
/// Körperliste oder ungültiger Ebene und Kontextmenü („Bearbeiten“, „Umbenennen“, „Löschen“).
/// Doppelklick bearbeitet. `read_only` (alte Version): nur Auswahl und Auge.
fn analyses(ui: &mut egui::Ui, state: &AppState, read_only: bool, action: &mut Option<Action>) {
    let weak = ui.visuals().weak_text_color();
    let rows: Vec<(u32, String, bool, AnalysisRow)> = state
        .document
        .materials()
        .analyses
        .iter()
        .map(|a| (a.id, a.name.clone(), a.visible, AnalysisRow::of(a)))
        .collect();
    let chosen = state.selected_analysis_id();
    let dark = ui.visuals().dark_mode;
    for (id, name, visible, kind) in rows {
        let (warn, hint) = analysis_row_hint(state, id, kind);
        let color = if warn {
            Some(error_color(dark))
        } else if !visible {
            Some(weak)
        } else {
            None
        };
        let resp = row_lead(
            ui,
            0.0,
            EYE_W,
            chosen == Some(id),
            &name,
            color,
            None,
            None,
            |p, rect, c| match kind {
                _ if warn => paint_source(p, rect, IconSource::Font(Icon::Warning), c),
                AnalysisRow::Section => {
                    paint_source(p, rect, IconSource::Font(Icon::SectionTool), c);
                }
                AnalysisRow::CenterOfMass => {
                    crate::center_of_mass::paint_row_glyph(p, rect, dark);
                }
                AnalysisRow::Curvature => {
                    crate::curvature_map_dialog::paint_row_glyph(p, rect, dark);
                }
                AnalysisRow::CurvatureComb => {
                    crate::comb_dialog::paint_row_glyph(p, rect, dark);
                }
                AnalysisRow::Isocurve => {
                    crate::iso_dialog::paint_row_glyph(p, rect, dark);
                }
                AnalysisRow::MinRadius => {
                    crate::min_radius_dialog::paint_row_glyph(p, rect, dark);
                }
                AnalysisRow::Draft => {
                    crate::draft_dialog::paint_row_glyph(p, rect, dark);
                }
                AnalysisRow::Accessibility => {
                    crate::access_dialog::paint_row_glyph(p, rect, dark);
                }
                AnalysisRow::Zebra => {
                    crate::zebra_dialog::paint_row_glyph(p, rect, dark);
                }
            },
        );
        let resp = resp.on_hover_text(hint);
        let texts = (tr!("tree-show-item"), tr!("tree-hide-item"));
        let eye = (!visible, !visible);
        if eye_button(ui, resp.rect, ("eye-analysis", id), &name, eye, texts) {
            *action = Some(Action::ToggleAnalysis(id));
        }
        if resp.double_clicked() {
            if !read_only {
                *action = Some(Action::EditAnalysis(id));
            }
        } else if resp.clicked() {
            *action = Some(Action::SelectAnalysis(id));
        }
        resp.context_menu(|ui| {
            let text = if visible {
                tr!("tree-hide-item")
            } else {
                tr!("tree-show-item")
            };
            if ui.button(text).clicked() {
                *action = Some(Action::ToggleAnalysis(id));
                ui.close();
            }
            // Zugänglichkeit nach dem zweiten Speicherfehler der Karten (P3-18): genau ein
            // neuer Versuch je Klick.
            if kind == AnalysisRow::Accessibility
                && crate::access_layers::needs_retry_for(state, id)
                && ui.button(tr!("analysis-retry")).clicked()
            {
                crate::access_layers::request_retry(state);
                // Sofort neu zeichnen: sonst käme ein erneuter Fehlschlag erst nach 5 s.
                ui.ctx().request_repaint();
                ui.close();
            }
            ui.add_enabled_ui(!read_only, |ui| {
                if ui.button(tr!("tree-edit")).clicked() {
                    *action = Some(Action::EditAnalysis(id));
                    ui.close();
                }
                if ui.button(tr!("tree-rename")).clicked() {
                    *action = Some(Action::RenameAnalysis(id));
                    ui.close();
                }
                ui.separator();
                if ui.button(tr!("tree-delete")).clicked() {
                    *action = Some(Action::DeleteAnalysis(id));
                    ui.close();
                }
            });
        });
    }
}

/// Ordner „Leinwände“ (Skizzen 9): je Leinwand eine Zeile mit Auge, Status und Kontextmenü
/// („Leinwand bearbeiten“, „Kalibrieren“, „Umbenennen“, „Löschen“). Doppelklick bearbeitet.
fn canvases(ui: &mut egui::Ui, state: &AppState, action: &mut Option<Action>) {
    let weak = ui.visuals().weak_text_color();
    prime_status_words(ui);
    let rows: Vec<(FeatureId, String, FeatureStatus)> = state
        .document
        .features()
        .iter()
        .filter(|f| matches!(f.kind, FeatureKind::Canvas(_)))
        .map(|f| (f.id, f.name.clone(), f.status.clone()))
        .collect();
    let lock = state.canvas_lock();
    for (id, name, status) in rows {
        let selected = state.selected_feature == Some(id);
        let hidden = state.is_feature_hidden(id);
        let (status, mut color, reason) = status_view(&status, weak, row_error(ui));
        if hidden && color.is_none() {
            color = Some(weak);
        }
        let resp = row_lead(
            ui,
            0.0,
            EYE_W,
            selected,
            &name,
            color,
            status.as_deref().zip(color),
            None,
            |p, rect, c| {
                paint_feature_icon(p, rect, FeatureIcon::Canvas, c);
                // Nicht auswählbar (eigener Schalter der Leinwand, Spec §8).
                if state.is_feature_locked(id) {
                    paint_pick_lock(p, rect, c);
                }
            },
        )
        .on_hover_text(
            reason
                .or_else(|| sketch_row_warning(state, id))
                .unwrap_or_else(|| tr!("tree-canvas-hint")),
        );
        let texts = (tr!("tree-show-item"), tr!("tree-hide-item"));
        let eye = (state.own_feature_hidden(id), hidden);
        if eye_button(ui, resp.rect, ("eye-canvas", id), &name, eye, texts) {
            *action = Some(Action::ToggleFeatureHidden(id));
        }
        if resp.double_clicked() {
            *action = Some(Action::Edit(id));
        } else if resp.clicked() {
            *action = Some(Action::Select(id));
        }
        resp.context_menu(|ui| {
            canvas_menu(ui, action, id, lock.clone());
            selectable_entry(ui, state, action, Vec::new(), vec![id]);
            find_entries(ui, state, action, FindRow::Feature(id));
            ui.separator();
            if selection_set_create_entry(ui, !state.read_only_view) {
                *action = Some(Action::CreateSetFromRow(Pick::Canvas(id)));
                ui.close();
            }
        });
    }
}

/// Kontextmenü einer Leinwand. `lock`: warum Bearbeiten und Kalibrieren gerade gesperrt sind
/// (offene Skizze).
fn canvas_menu(
    ui: &mut egui::Ui,
    action: &mut Option<Action>,
    id: FeatureId,
    lock: Option<String>,
) {
    if ui
        .add_enabled(lock.is_none(), egui::Button::new(tr!("tree-canvas-edit")))
        .on_disabled_hover_text(lock.clone().unwrap_or_default())
        .clicked()
    {
        *action = Some(Action::Edit(id));
        ui.close();
    }
    let km = crate::keymap::mouse::current(ui.ctx());
    let keys = crate::keymap::shortcut_hint(&km, crate::keymap::Action::CanvasCalibrate);
    let mut calibrate = egui::Button::new(tr!("tree-canvas-calibrate"));
    if !keys.is_empty() {
        calibrate = calibrate.shortcut_text(egui::RichText::new(keys).font(theme::kbd_font()));
    }
    if ui
        .add_enabled(lock.is_none(), calibrate)
        .on_disabled_hover_text(lock.unwrap_or_default())
        .clicked()
    {
        *action = Some(Action::Calibrate(id));
        ui.close();
    }
    if ui.button(tr!("tree-rename")).clicked() {
        *action = Some(Action::Rename(id));
        ui.close();
    }
    delete_entry(ui, action, id);
}

/// Kontextmenü einer Konstruktionsachse.
fn axis_menu(ui: &mut egui::Ui, action: &mut Option<Action>, id: FeatureId, suppressed: bool) {
    if ui.button(tr!("tree-edit")).clicked() {
        *action = Some(Action::Edit(id));
        ui.close();
    }
    rename_and_suppress(ui, action, id, suppressed);
    delete_entry(ui, action, id);
}

/// Kontextmenü einer Kopie aus „Anordnung“ oder „Spiegeln“: Unterdrücken und Löschen gibt es nur
/// am Schritt selbst, einzelne Kopien schaltet dort ihr Kästchen aus.
fn copy_menu(ui: &mut egui::Ui, action: &mut Option<Action>, id: FeatureId, plane: bool) {
    if ui.button(tr!("tree-edit")).clicked() {
        *action = Some(Action::Edit(id.owner()));
        ui.close();
    }
    if plane && ui.button(tr!("tree-create-sketch")).clicked() {
        *action = Some(Action::SketchOnPlane(id));
        ui.close();
    }
    if ui.button(tr!("tree-rename")).clicked() {
        *action = Some(Action::Rename(id));
        ui.close();
    }
}

/// Kontextmenü einer Konstruktionsebene.
fn plane_menu(
    ui: &mut egui::Ui,
    action: &mut Option<Action>,
    id: FeatureId,
    suppressed: bool,
    sketch_block: Option<String>,
) {
    if ui.button(tr!("tree-edit")).clicked() {
        *action = Some(Action::Edit(id));
        ui.close();
    }
    if ui
        .add_enabled(
            sketch_block.is_none(),
            egui::Button::new(tr!("tree-create-sketch")),
        )
        .on_disabled_hover_text(sketch_block.unwrap_or_default())
        .clicked()
    {
        *action = Some(Action::SketchOnPlane(id));
        ui.close();
    }
    rename_and_suppress(ui, action, id, suppressed);
    delete_entry(ui, action, id);
}

/// Wählt den Körper wie ein Klick auf seine Zeile (ohne den Abfangzweig des offenen
/// Schwerpunkt-Fensters: Menüeinträge wie „Eigenschaften“ wählen wirklich). Der Körper steht
/// auch in der Auswahl (`Pick::Body`), damit Strg-Klick oder Umschalt-Fenster in der Ansicht ihn
/// behalten (TP 8).
fn select_body_plain(state: &mut AppState, _tip: FeatureId, index: Option<usize>) {
    state.browser_group = None;
    // Zuerst der Körper, dann die Auswahl: Sie beginnt damit eine neue Körperliste (R4).
    state.selected_body = index;
    state.set_selection(index.map(Pick::Body));
    state.selected_feature = None;
    state.drawing_ui.selected_drawing = None;
    state.selected_body = index;
}

/// Führt einen Befehl aus einer Zeile aus. Fehler legt `AppState` in `message` ab.
/// Löscht die Analyse `id` (ein Rückgängig-Schritt) und schließt ihr Umbenennen-Fenster;
/// Kontextmenü „Löschen“ und Taste Entf.
pub(crate) fn delete_analysis(state: &mut AppState, id: u32) {
    state.document.delete_analysis(id);
    if state
        .analysis_rename_draft
        .as_ref()
        .is_some_and(|d| d.0 == id)
    {
        state.analysis_rename_draft = None;
    }
}

/// Der Baum steht auch beim Skizzieren links. Was dort Körper ändert, ein Fenster für Körper oder
/// eine Analyse öffnet oder eine neue Skizze beginnt, stellt die offene Skizze vorher fertig (wie
/// die Befehle im Menü). Löschen, Unterdrücken und Bearbeiten regeln das selbst; Auswählen, Augen,
/// Namen, Gruppen und Ansichten lassen die Skizze offen. `None`: Die Skizze ließ sich nicht
/// beenden (Grund in der Meldung) oder der gemeinte Körper steht danach nicht mehr da.
fn leave_sketch_for(state: &mut AppState, mut action: Action) -> Option<Action> {
    if state.sketch_session.is_none() {
        return Some(action);
    }
    let bodies: &mut [usize] = match &mut action {
        Action::RemoveBodies(b) | Action::MoveBodies(b) | Action::ScaleBodies(b) => b,
        Action::AlignBody(j) => std::slice::from_mut(j),
        Action::SketchOnOrigin(_)
        | Action::SketchOnUcsPlane(..)
        | Action::SketchOnPlane(_)
        | Action::EditAnalysis(_) => &mut [],
        _ => return Some(action),
    };
    // Beim Bearbeiten steht der Marker hinter der Skizze: Danach zählen die Körper anders.
    let refs: Vec<BodyRef> = bodies
        .iter()
        .map(|j| state.bodies.get(*j).map(|b| b.source))
        .collect::<Option<_>>()?;
    state.try_close_sketch().ok()?;
    for (j, r) in bodies.iter_mut().zip(refs) {
        *j = state.bodies.iter().position(|b| b.source == r)?;
    }
    Some(action)
}

fn run(state: &mut AppState, action: Action) {
    // Ein Klick auf eine Baumzeile löst die Zeitleistenwahl ab; sonst löschte Entf später die
    // unsichtbare Zeitleistenwahl statt der angeklickten Zeile.
    if matches!(
        action,
        Action::Select(_)
            | Action::SelectBody(..)
            | Action::ToggleBody(_)
            | Action::ToggleSketch(_)
            | Action::ToggleStep(_)
            | Action::SelectUcsPart(..)
    ) {
        state.timeline_selection.clear();
        state.timeline_anchor = None;
    }
    let Some(action) = leave_sketch_for(state, action) else {
        return;
    };
    match action {
        Action::ToggleFolder(f) => state.toggle_folder_hidden(f),
        Action::SelectOrigin(p) => state.select_origin_plane(p),
        Action::SketchOnOrigin(p) => {
            if let Ok(sketch) = state.add_sketch(SketchPlane::Standard(p)) {
                let _ = state.open_sketch(sketch);
            }
        }
        Action::ToggleFeatureHidden(id) => {
            let hidden = state.own_feature_hidden(id);
            state.set_feature_hidden(id, !hidden);
        }
        Action::FoldUcs(id) => {
            if !state.tree_ucs_open.remove(&id) {
                state.tree_ucs_open.insert(id);
            }
        }
        // Wartet ein Feld auf ein solches Kind, füllt der Klick es; sonst wählt er das Kind.
        Action::SelectUcsPart(id, part) => {
            if !crate::ucs_part::fill_from_tree(state, id, part) {
                state.select_ucs_part(id, part);
            }
        }
        Action::ToggleUcsPart(id, part) => {
            let shown = state.is_ucs_part_shown(id, part);
            state.set_ucs_part_shown(id, part, !shown);
        }
        Action::SketchOnUcsPlane(id, p) => {
            if let Ok(sketch) = state.add_sketch(SketchPlane::OnUcs(id, p)) {
                let _ = state.open_sketch(sketch);
            }
        }
        Action::ToggleSketchDimensions(id) => state.toggle_finished_dimensions(id),
        Action::ToggleOrigin(p) => {
            let shown = state.is_origin_plane_shown(p);
            state.set_origin_plane_shown(p, !shown);
        }
        // Wahlmodus „Skizzenebene neu festlegen“: Grundebene oder Konstruktionsebene des Baums.
        Action::PickStandard(plane) if state.pending_pick.is_some() => {
            state.pick_sketch_plane(PlaneClick::Standard(plane));
        }
        Action::Select(id) if state.pending_pick.is_some() && is_plane_feature(state, id) => {
            state.pick_sketch_plane(PlaneClick::View(Pick::Plane(id)));
        }
        Action::RedefinePlane(id) => {
            let _ = state.start_redefine_sketch_plane(id);
        }
        Action::ManageLostProjections(id) => {
            state.open_lost_projections(id);
        }
        Action::SaveAsDxf(id) => {
            state.open_sketch_dxf(id);
        }
        // Offenes Befehlsfenster „Schwerpunkt“: Klicks auf Körper füllen sein Feld.
        Action::SelectBody(_, Some(j)) | Action::ToggleBody(j) if state.com_pick.is_some() => {
            if let Some(p) = state.com_pick.as_mut() {
                p.clicked.push(j);
            }
        }
        // Offenes Befehlsfenster „Nach Begrenzung auswählen“: ein Klick setzt den Schwerpunkt.
        Action::SelectBody(_, Some(j)) | Action::ToggleBody(j) if state.boundary_pick.is_some() => {
            if let Some(p) = state.boundary_pick.as_mut() {
                p.clicked.push(j);
            }
        }
        // Offenes Befehlsfenster „Zebra-Analyse“: ebenso.
        Action::SelectBody(_, Some(j)) | Action::ToggleBody(j) if state.zebra_pick.is_some() => {
            if let Some(p) = state.zebra_pick.as_mut() {
                p.clicked.push(j);
            }
        }
        // Offenes Befehlsfenster „Krümmungskarte“: ebenso.
        Action::SelectBody(_, Some(j)) | Action::ToggleBody(j)
            if state.curvature_pick.is_some() =>
        {
            if let Some(p) = state.curvature_pick.as_mut() {
                p.clicked.push(j);
            }
        }
        // Offenes Befehlsfenster „Entformschräge“: ebenso (zählt nur im Feld „Körper“).
        Action::SelectBody(_, Some(j)) | Action::ToggleBody(j) if state.draft_pick.is_some() => {
            if let Some(p) = state.draft_pick.as_mut() {
                p.clicked.push(j);
            }
        }
        // Offenes Befehlsfenster „Zugänglichkeit“: ebenso.
        Action::SelectBody(_, Some(j)) | Action::ToggleBody(j) if state.access_pick.is_some() => {
            if let Some(p) = state.access_pick.as_mut() {
                p.clicked.push(j);
            }
        }
        // Offenes Befehlsfenster „Minimalradius“: ebenso.
        Action::SelectBody(_, Some(j)) | Action::ToggleBody(j)
            if state.min_radius_pick.is_some() =>
        {
            if let Some(p) = state.min_radius_pick.as_mut() {
                p.clicked.push(j);
            }
        }
        // Offenes Befehlsfenster „Isokurvenanalyse“: ein Klick auf einen Körper wählt den
        // ganzen Körper.
        Action::SelectBody(_, Some(j)) | Action::ToggleBody(j) if state.iso_pick.is_some() => {
            if let Some(p) = state.iso_pick.as_mut() {
                p.clicked.push(crate::iso_dialog::IsoClick::Body(j));
            }
        }
        // Offenes Befehlsfenster „Interferenz“: ebenso.
        Action::SelectBody(_, Some(j)) | Action::ToggleBody(j)
            if state.interference_pick.is_some() =>
        {
            if let Some(p) = state.interference_pick.as_mut() {
                p.clicked.push(j);
            }
        }
        // Offenes Befehlsfenster „Verschieben/Kopieren“: „Auswahl“ nimmt den Körper, die anderen
        // Felder sagen, warum nicht.
        Action::SelectBody(_, Some(j)) | Action::ToggleBody(j) if state.move_dialog.is_some() => {
            state.pick_move_body(j);
        }
        // Offenes Befehlsfenster „Ausrichten“: Ein ganzer Körper ist keine Stelle, das Fenster
        // sagt es.
        Action::SelectBody(_, Some(j)) | Action::ToggleBody(j) if state.align_dialog.is_some() => {
            state.pick_align_body(j);
        }
        // Offenes Befehlsfenster „Maßstab“: „Objekte“ nimmt den Körper, „Punkt“ sagt, warum nicht.
        Action::SelectBody(_, Some(j)) | Action::ToggleBody(j) if state.scale_dialog.is_some() => {
            state.pick_scale_body(j);
        }
        Action::SelectAnalysis(id) => state.select_analysis(id),
        Action::ToggleAnalysis(id) => {
            let on = state
                .document
                .materials()
                .analyses
                .iter()
                .find(|a| a.id == id)
                .map(|a| !a.visible);
            if let Some(on) = on {
                state.document.set_analysis_visible(id, on);
            }
        }
        Action::EditAnalysis(id) => match state.document.analysis(id).map(AnalysisRow::of) {
            Some(AnalysisRow::Section) => state.section_edit_request = Some(id),
            Some(AnalysisRow::CenterOfMass) => state.com_edit_request = Some(id),
            Some(AnalysisRow::Zebra) => state.zebra_edit_request = Some(id),
            Some(AnalysisRow::Curvature) => state.curvature_edit_request = Some(id),
            Some(AnalysisRow::MinRadius) => state.min_radius_edit_request = Some(id),
            Some(AnalysisRow::Draft) => state.draft_edit_request = Some(id),
            Some(AnalysisRow::Accessibility) => state.access_edit_request = Some(id),
            Some(AnalysisRow::Isocurve) => state.iso_edit_request = Some(id),
            Some(AnalysisRow::CurvatureComb) => state.comb_edit_request = Some(id),
            None => {}
        },
        Action::RenameAnalysis(id) => {
            let name = state
                .document
                .materials()
                .analyses
                .iter()
                .find(|a| a.id == id)
                .map(|a| a.name.clone());
            if let Some(name) = name {
                state.analysis_rename_draft = Some((id, name));
            }
        }
        Action::DeleteAnalysis(id) => delete_analysis(state, id),
        Action::AssignMaterial(j, m) => crate::material_dialog::assign_to_body(state, j, &m),
        Action::DefaultMaterial(m) => state.document.set_default_material(&m),
        Action::RemoveMaterial(r) => state.material_removal = Some(r),
        Action::AssignAppearance(j, a) => crate::appearance_dialog::assign_to_body(state, j, &a),
        Action::RemoveAppearance(keys) => {
            state.appearance_removal =
                Some(crate::appearance_dialog::AppearanceRemoval::Bodies(keys));
        }
        Action::OpenAppearance(tip, index) => {
            // Wie „Physisches Material …“: Gehört der Körper zur Auswahl, gilt das Fenster ihr.
            if index.is_some_and(|j| !state.body_selection().contains(&j)) {
                select_body_plain(state, tip, index);
            }
            state.appearance_request = true;
        }
        Action::OpenMaterial(tip, index) => {
            // Wie ein Klick auf die Zeile, dann das Fenster (der Arbeitsbereich öffnet es).
            if index.is_some_and(|j| !state.body_selection().contains(&j)) {
                select_body_plain(state, tip, index);
            }
            state.material_request = true;
        }
        Action::ToggleBody(j) => {
            state.browser_group = None;
            let row = state.selected_feature.and_then(|f| state.construct_pick(f));
            if state.selected_steps().is_empty() && row.is_none() {
                state.toggle_body_selected(j, None);
            } else {
                state.toggle_browser_mixed(Some(Pick::Body(j)), None);
            }
        }
        Action::OpenProperties(tip, index) => {
            // Wie „Physisches Material …“: Gehört der Körper zur Auswahl, gilt das Fenster ihr.
            if index.is_some_and(|j| !state.body_selection().contains(&j)) {
                select_body_plain(state, tip, index);
            }
            state.properties_request = Some(state.body_selection());
        }
        // Fehler (offene Skizze, ausgeblendet) stehen in der Meldung.
        Action::Calibrate(id) => {
            let _ = state.start_calibrate(id);
        }
        // Fenster mit Richtung im Feld „Richtung“ (10g): Grundebene, Ursprungsachse oder
        // Konstruktionsebene des Baums wird die Richtung.
        Action::PickStandard(plane) if crate::pull_pick::picking_direction(state) => {
            if let Some(p) = state.pull_pick.as_mut() {
                p.clicked = Some(DirectionRef::Plane(PlaneBase::Standard(plane)));
            }
        }
        // Konstruktionsachse des Baums: Sie wird die Richtung bzw. füllt das aktive Achsfeld des
        // offenen Fensters (Ebene unter Winkel, Drehen).
        Action::Select(id)
            if is_axis_feature(state, id)
                && (crate::pull_pick::picking_direction(state)
                    || state.plane_pick.as_ref().is_some_and(|p| p.filter.axes)) =>
        {
            if crate::pull_pick::picking_direction(state) {
                // Wie der Klick in der Ansicht: Eine Achse ohne Gerade wird mit Meldung abgelehnt.
                let found = crate::pull_pick::direction_from_pick(state, Pick::Axis(id));
                if let Some(p) = state.pull_pick.as_mut() {
                    p.rejected = found.is_none();
                    if found.is_some() {
                        p.clicked = found;
                    }
                }
            } else if let Some(p) = state.plane_pick.as_mut() {
                p.clicked = Some(PlaneClick::View(Pick::Axis(id)));
            }
        }
        // Konstruktionspunkt des Baums: füllt das aktive Punktfeld des offenen Fensters (TP 7 E2),
        // wie der Klick auf sein Symbol in der Ansicht.
        Action::Select(id)
            if state.construct_kind(id) == Some(ConstructKind::Point)
                && state.plane_pick.as_ref().is_some_and(|p| p.filter.points) =>
        {
            if let Some(p) = state.plane_pick.as_mut() {
                p.clicked = Some(PlaneClick::View(Pick::Point(id)));
            }
        }
        // Achse oder Punkt für das Werkzeug der offenen Skizze, wie der Klick in der Ansicht.
        Action::Select(id) if sketch_tool_pick(state, id).is_some() => {
            if let Some(pick) = sketch_tool_pick(state, id) {
                take_sketch_tool_pick(state, pick);
            }
        }
        Action::Select(id)
            if crate::pull_pick::picking_direction(state) && is_plane_feature(state, id) =>
        {
            if let Some(p) = state.pull_pick.as_mut() {
                p.clicked = Some(DirectionRef::Plane(PlaneBase::Plane(id)));
            }
        }
        // Offenes Ebenen-Fenster: Eine Ebene des Baums füllt sein aktives Feld.
        Action::Select(id) if state.plane_pick.is_some() && is_plane_feature(state, id) => {
            if let Some(p) = state.plane_pick.as_mut() {
                p.clicked = Some(PlaneClick::View(Pick::Plane(id)));
            }
        }
        Action::PickStandard(plane) => {
            if let Some(p) = state.plane_pick.as_mut() {
                p.clicked = Some(PlaneClick::Standard(plane));
            }
        }
        Action::SketchOnPlane(id) => {
            if let Ok(sketch) = state.new_sketch_on_plane(id) {
                let _ = state.open_sketch(sketch);
            }
        }
        Action::Select(id) => {
            let n = state.browser_select.map_or(1, |(n, _)| n + 1);
            state.browser_select = Some((n, id));
            // Nur eines ist hervorgehoben: Feature statt Körper bzw. 3D-Auswahl.
            state.selected_feature = Some(id);
            state.browser_sketches = vec![id];
            state.browser_group = None;
            state.selected_body = None;
            state.drawing_ui.selected_drawing = None;
            state.set_selection(None);
        }
        Action::SelectBody(tip, index) => select_body_plain(state, tip, index),
        Action::SelectSet(id, mode) => {
            state.browser_group = None;
            state.timeline_selection.clear();
            state.timeline_anchor = None;
            state.select_set(id, mode);
        }
        Action::UpdateSet(id) => {
            let _ = state.update_selection_set(id);
        }
        Action::RenameSet(id) => {
            if let Some(set) = state.document.selection_sets().get(id) {
                state.selection_set_rename = Some((id, set.name.clone()));
            }
        }
        Action::DeleteSet(id) => {
            let _ = state.delete_selection_set(id);
        }
        Action::CommitSetRename => {
            let _ = state.commit_selection_set_rename();
        }
        Action::CancelSetRename => state.selection_set_rename = None,
        Action::NewNamedView => {
            // Die Zeile mit dem Namensfeld soll zu sehen sein.
            state.tree_folders.set_open(Folder::NamedViews, true);
            let _ = state.create_named_view();
        }
        Action::ApplyNamedView(id) => {
            state.apply_named_view(id);
        }
        Action::ApplyStandardView(face) => state.apply_standard_named(face),
        Action::ApplyHome => state.go_home(),
        Action::RenameNamedView(id) => {
            if let Some(v) = state.document.named_views().get(id) {
                state.named_view_rename = Some((id, v.name.clone()));
            }
        }
        Action::DeleteNamedView(id) => {
            let _ = state.delete_named_view(id);
        }
        Action::CommitNamedViewRename => {
            let _ = state.commit_named_view_rename();
        }
        Action::CancelNamedViewRename => state.named_view_rename = None,
        Action::SetHome(fit) => {
            let _ = state.set_home_from_view(fit);
        }
        Action::ResetHome => {
            let _ = state.reset_home();
        }
        Action::CreateSetFromBody(tip, index) => {
            if index.is_some_and(|j| !state.body_selection().contains(&j)) {
                select_body_plain(state, tip, index);
            }
            let _ = state.create_selection_set();
        }
        Action::CreateSetFromRow(pick) => {
            state.browser_group = None;
            state.timeline_selection.clear();
            state.timeline_anchor = None;
            if !state.selection.contains(&pick) {
                state.select_set_target(pick);
            }
            let _ = state.create_selection_set();
        }
        Action::CreateSet => {
            let _ = state.create_selection_set();
        }
        Action::ToggleHidden(j) => {
            let hidden = state.own_body_hidden(j);
            state.set_body_hidden(j, !hidden);
        }
        Action::Isolate(bodies) => state.isolate(&bodies),
        Action::Unisolate => state.unisolate(),
        Action::ToggleSelectable(bodies, features) => {
            state.toggle_selectable_items(&bodies, &features)
        }
        Action::Fold(folder) => state.tree_folders.toggle(folder),
        Action::Find(row, to) => crate::find_in::run_row(state, row, to),
        Action::Edit(id) => edit(state, id),
        Action::Rename(id) => {
            let name = state.document.object_name(id).to_string();
            if !name.is_empty() {
                state.rename_draft = Some((id, name));
                state.rename_copy = None;
            }
        }
        Action::RenameCopy(r) => {
            state.rename_draft = Some((r.feature, state.body_ref_name(r)));
            state.rename_copy = Some(r);
        }
        Action::ToggleSuppress(id) => crate::background::run(state, move |state| {
            let _ = toggle_suppress(state, id);
        }),
        // Körper entstehen außerhalb des Skizzen-Modus: die offene Skizze wird vorher beendet.
        Action::Extrude(id) => state.request_sketch_dialog(SketchRequest::Extrude(id)),
        Action::Revolve(id) => state.request_sketch_dialog(SketchRequest::Revolve(id)),
        Action::Delete(id) => {
            crate::background::run(state, move |state| request_delete(state, id));
        }
        Action::DeleteBody(r) => request_delete_bodies(state, &[r]),
        Action::RemoveBodies(bodies) => remove_rows(state, bodies),
        Action::MoveBodies(bodies) => {
            state.set_body_selection(bodies);
            state.move_request = true;
        }
        Action::AlignBody(j) => state.request_align(j),
        Action::ScaleBodies(bodies) => {
            state.set_body_selection(bodies);
            state.scale_request = true;
        }
        Action::ToggleSketch(id) => {
            let steps = state.selected_steps();
            let others = steps.len() > state.browser_sketch_selection().len();
            let row = state.selected_feature.and_then(|f| state.construct_pick(f));
            if others || row.is_some() || !state.body_selection().is_empty() {
                state.browser_group = None;
                state.toggle_browser_mixed(None, Some(id));
            } else {
                state.toggle_browser_sketch(id);
            }
        }
        // Solange ein Fenster wählt, zählt die Zeile wie ohne Strg.
        Action::ToggleStep(id)
            if state.plane_pick.is_some()
                || state.pending_pick.is_some()
                || crate::pull_pick::picking_direction(state) =>
        {
            run(state, Action::Select(id));
        }
        Action::ToggleStep(id) => {
            state.browser_group = None;
            state.toggle_browser_mixed(state.construct_pick(id), None);
        }
        Action::SelectGroup(g) => {
            state.selected_feature = None;
            state.browser_sketches.clear();
            state.selected_body = None;
            state.drawing_ui.selected_drawing = None;
            state.set_selection(None);
            state.browser_group = Some(g);
        }
        Action::FoldGroup(g) => {
            if !state.tree_groups_open.remove(&g) {
                state.tree_groups_open.insert(g);
            }
        }
        Action::ToggleGroupHidden(g) => {
            if state.document.sketch_groups().group(g).is_some() {
                let hidden = state.own_group_hidden(g);
                state.set_sketch_group_hidden(g, !hidden);
            }
        }
        // Fehler stehen in der Meldung.
        Action::CreateGroup(id) => {
            let _ = state.create_sketch_group_from_browser(Some(id));
        }
        Action::RenameGroup(g) => {
            if let Some(grp) = state.document.sketch_groups().group(g) {
                state.group_rename_draft = Some((g, grp.name.clone()));
            }
        }
        Action::Ungroup(g) => {
            let _ = state.ungroup_sketch_group(g);
        }
        Action::MoveToGroup(item, target) => {
            let _ = state.move_to_sketch_group(item, target);
        }
        Action::RemovePluginData(id) => state.plugin_data_request = Some(id),
        Action::PluginFold(key) => toggle_plugin_fold(state, key),
        Action::PluginBodyFolder(owner, name) => {
            let key = (owner, name);
            if !state.plugin_body_folders_closed.remove(&key) {
                state.plugin_body_folders_closed.insert(key);
            }
        }
        Action::PluginTree(r) => state.plugin_tree_events.push(r),
        Action::PluginCommand(p, c, creator) => state.plugin_body_requests.push((p, c, creator)),
    }
}

/// Das Ziel von „Bearbeiten“ für eine Körperzeile: ein Plug-in-Körper (er besteht als eigener
/// Körper) geht an seinen Ersteller, auch nach Verschieben, sonst an den Ursprung der Zeile.
pub fn body_edit_id(
    doc: &planora_feature::Document,
    creator: FeatureId,
    target: FeatureId,
) -> FeatureId {
    if doc.plugin_body_stands(creator) {
        creator
    } else {
        target
    }
}

/// „Bearbeiten“ (Doppelklick im Baum oder in der Verlaufsleiste): wählt das Feature `id`; eine
/// Skizze wird zum Bearbeiten geöffnet, sonst wird der Dialog angefordert (`edit_request`, eine
/// offene Skizze wird vorher beendet). Nicht gesperrt, auch nicht bei zurückgesetzten Körpern.
/// Der Marker springt dabei vorübergehend hinter den Schritt ([`open_editor`]).
pub fn edit(state: &mut AppState, id: FeatureId) {
    state.selected_feature = Some(id);
    state.selected_body = None;
    state.drawing_ui.selected_drawing = None;
    state.set_selection(None);
    open_editor(state, id);
}

/// Das Feature der zuletzt gewählten Fläche (Fusion „Element bearbeiten“ im Markierungsmenü): das
/// Feature, das die Fläche angelegt hat (Flächenmarke). `Err` mit dem Grund, wenn keine Fläche
/// gewählt ist oder die Fläche keinem Feature im Dokument gehört.
pub fn face_feature(state: &AppState) -> Result<FeatureId, String> {
    let Some(Pick::Face(f)) = state
        .selection
        .items()
        .iter()
        .rev()
        .find(|p| matches!(p, Pick::Face(_)))
        .copied()
    else {
        return Err(tr!("catalog-edit-feature-need-face"));
    };
    state
        .bodies
        .get(f.body)
        .and_then(|b| b.solid.faces.get(f.face))
        .and_then(|face| face.tag.as_ref())
        .map(|t| FeatureId(t.origin))
        .filter(|id| id.0 != 0 && state.document.feature(*id).is_some())
        .ok_or_else(|| tr!("catalog-edit-feature-no-owner"))
}

/// Öffnet das Bearbeiten von `id`, ohne die Auswahl zu ändern (gemeinsamer Anfang von Leiste,
/// Baum und Eigenschaften): Der Marker springt vorübergehend hinter den Schritt
/// ([`AppState::begin_edit_marker`], Spec §4.10), dann öffnet sich die Skizze, geht der
/// Plug-in-Körper an sein Plug-in oder wird der Dialog angefordert (`edit_request`). Die Enden
/// (OK, Abbrechen, „Skizze fertig stellen“, Ergebnis oder Abbruch des Plug-ins) setzen den Marker
/// zurück.
pub fn open_editor(state: &mut AppState, id: FeatureId) {
    let sketch = state
        .document
        .feature(id)
        .is_some_and(|f| matches!(f.kind, FeatureKind::Sketch(_)));
    if sketch {
        if state.open_sketch_id() != Some(id) {
            // Zuerst springen: Die Skizze öffnet dann mit ihrem berechneten Stand.
            let before = state.edit_marker;
            let _ = state.begin_edit_marker(id);
            if state.open_sketch(id).is_err() {
                state.restore_edit_marker(before);
            }
        }
    } else if state.document.plugin_body(id).is_some() {
        // Ein Plug-in-Körper wird über sein Plug-in bearbeitet (`on-edit-body`): die App reiht
        // ihn ein ([`crate::plugin_bodies::deliver_edits`]); eine offene Skizze endet vorher.
        if state.try_close_sketch().is_ok() && !state.plugin_edit_requests.contains(&id) {
            let _ = state.begin_edit_marker(id);
            state.plugin_edit_requests.push(id);
        }
    } else if state.is_canvas(id) {
        // Leinwand bearbeiten ist gesperrt, solange eine Skizze offen ist (sie bleibt offen).
        match state.canvas_lock() {
            Some(why) => state.message = Some(why),
            None => {
                let _ = state.begin_edit_marker(id);
                state.edit_request = Some(id);
            }
        }
    } else if state.try_close_sketch().is_ok() {
        // Bearbeiten ändert das Dokument: eine offene Skizze wird vorher beendet.
        let _ = state.begin_edit_marker(id);
        state.edit_request = Some(id);
    }
}

/// Kleines Fenster „Umbenennen“ mit Textfeld.
fn rename_window(ctx: &egui::Context, state: &mut AppState) {
    let field = egui::Id::unique("planora-tree-rename-field");
    let Some((_, name)) = state.rename_draft.as_mut() else {
        crate::dialog::forget_name_field(ctx, field);
        return;
    };
    let (mut apply, mut cancel) = (false, false);
    let mut open = true;
    Dialog::new(tr!("tree-rename"), DialogSize::Prompt)
        .dock_key("tree_rename")
        .open(&mut open)
        .show(ctx, |ui| {
            if crate::dialog::name_field(ui, field, name) {
                apply = true;
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.button(tr!("tree-apply")).clicked() {
                    apply = true;
                }
                if ui.button(tr!("common-cancel")).clicked() {
                    cancel = true;
                }
            });
        });
    if apply {
        let _ = apply_rename(state);
    } else if cancel || !open {
        state.rename_draft = None;
    }
}

/// Übernimmt den Namen aus dem Fenster „Umbenennen“ einer Skizzengruppe (Skizzen 11b). Bei
/// einem ungültigen Namen bleibt das Fenster offen (die Meldung steht in `message`).
pub fn apply_group_rename(state: &mut AppState) -> Result<(), String> {
    let Some((id, name)) = state.group_rename_draft.take() else {
        return Ok(());
    };
    match state.rename_sketch_group(id, name.trim()) {
        Ok(()) => {
            state.message = None;
            Ok(())
        }
        Err(e) => {
            state.group_rename_draft = Some((id, name));
            Err(e)
        }
    }
}

/// Kleines Fenster „Umbenennen“ einer Skizzengruppe mit Textfeld.
fn group_rename_window(ctx: &egui::Context, state: &mut AppState) {
    let field = egui::Id::unique("planora-tree-group-rename-field");
    let Some((_, name)) = state.group_rename_draft.as_mut() else {
        crate::dialog::forget_name_field(ctx, field);
        return;
    };
    let (mut apply, mut cancel) = (false, false);
    let mut open = true;
    Dialog::new(tr!("tree-rename"), DialogSize::Prompt)
        .dock_key("tree_group_rename")
        .open(&mut open)
        .show(ctx, |ui| {
            if crate::dialog::name_field(ui, field, name) {
                apply = true;
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.button(tr!("tree-apply")).clicked() {
                    apply = true;
                }
                if ui.button(tr!("common-cancel")).clicked() {
                    cancel = true;
                }
            });
        });
    if apply {
        let _ = apply_group_rename(state);
    } else if cancel || !open {
        state.group_rename_draft = None;
    }
}

/// Kleines Fenster „Umbenennen“ einer Schwerpunkt-Analyse mit Textfeld (10b). Ein leerer Name
/// ändert nichts.
fn analysis_rename_window(ctx: &egui::Context, state: &mut AppState) {
    let field = egui::Id::unique("planora-tree-analysis-rename-field");
    let Some((_, name)) = state.analysis_rename_draft.as_mut() else {
        crate::dialog::forget_name_field(ctx, field);
        return;
    };
    let (mut apply, mut cancel) = (false, false);
    let mut open = true;
    Dialog::new(tr!("tree-rename"), DialogSize::Prompt)
        .dock_key("tree_analysis_rename")
        .open(&mut open)
        .show(ctx, |ui| {
            if crate::dialog::name_field(ui, field, name) {
                apply = true;
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.button(tr!("tree-apply")).clicked() {
                    apply = true;
                }
                if ui.button(tr!("common-cancel")).clicked() {
                    cancel = true;
                }
            });
        });
    if apply {
        if let Some((id, name)) = state.analysis_rename_draft.take() {
            state.document.rename_analysis(id, name);
        }
    } else if cancel || !open {
        state.analysis_rename_draft = None;
    }
}

/// Rückfrage „Löschen mit Folgen“.
fn delete_window(ctx: &egui::Context, state: &mut AppState) {
    let Some(plan) = state.pending_delete.clone() else {
        return;
    };
    let (mut confirm, mut cancel) = (false, false);
    let mut open = true;
    Dialog::new(tr!("tree-confirm-title"), DialogSize::Prompt)
        .dock_key("tree_delete")
        .open(&mut open)
        .show(ctx, |ui| {
            ui.label(plan.text());
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui
                    .button(
                        egui::RichText::new(tr!("tree-delete"))
                            .color(error_color(ui.visuals().dark_mode)),
                    )
                    .clicked()
                {
                    confirm = true;
                }
                if ui.button(tr!("common-cancel")).clicked() {
                    cancel = true;
                }
            });
        });
    if confirm {
        state.pending_delete = None;
        crate::background::run(state, move |state| {
            let _ = apply_delete(state, &plan);
        });
    } else if cancel || !open {
        state.pending_delete = None;
    }
}
