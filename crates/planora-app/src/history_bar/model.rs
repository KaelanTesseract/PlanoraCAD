//! Modell der Zeitleiste ohne Oberfläche: Schritte, Markerstelle, Bewegen, Farbe, Sperre.

use crate::icons::FeatureIcon;
use crate::state::AppState;
pub use crate::theme::BodyColor;
use crate::workspace::Workspace;
use planora_feature::{FeatureId, FeatureKind, FeatureStatus, PluginRecipe};
use planora_i18n::tr;
use std::collections::HashSet;

/// Hinweis, wenn eine neue Aktion an einem zurückgesetzten Körper gesperrt ist.
pub fn lock_hint() -> String {
    tr!("history-lock-hint")
}

/// Zustand eines Schritts in der Leiste.
#[derive(Clone, Debug, PartialEq)]
pub enum StepState {
    /// Wird berechnet.
    Active,
    /// Hinter dem Marker (oder von einer alten Rückrollstelle erfasst), unterdrückt oder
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
        let mut tips: Vec<(FeatureId, BodyColor, HashSet<FeatureId>)> = doc
            .body_tips()
            .into_iter()
            .filter_map(|tip| {
                let root = body_root(state, tip)?;
                Some((
                    root,
                    body_color(state, tip),
                    doc.chain(tip).into_iter().collect(),
                ))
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
            FeatureKind::Sketch(_) | FeatureKind::Plane(_) | FeatureKind::Canvas(_) => {
                crate::theme::STEP_NEUTRAL
            }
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
    if let Err(e) = state.document.set_marker(position) {
        return state.fail(e.to_string());
    }
    state.refresh();
    Ok(())
}

/// Ein Schritt vor (`forward`) oder zurück; am Anfang bzw. Ende bleibt der Marker stehen.
pub fn step(state: &mut AppState, forward: bool) -> Result<(), String> {
    let len = state.document.features().len();
    let pos = marker_position(state);
    let next = if forward {
        (pos + 1).min(len)
    } else {
        pos.saturating_sub(1)
    };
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

/// Farbe des Körpers: aus der Reihe [`crate::theme::BODY_COLORS`], Index aus der kleinsten
/// Kennung der Körperschritte der Kette (Skizzen zählen nicht, sonst hätten zwei Körper aus
/// einer Skizze dieselbe Farbe) modulo Länge. Ändert sich nicht, wenn andere Körper gelöscht
/// werden; ein unbekannter Körper bekommt die erste Farbe.
pub fn body_color(state: &AppState, tip: FeatureId) -> BodyColor {
    let colors = &crate::theme::BODY_COLORS;
    let first = body_root(state, tip).map_or(0, |id| id.0);
    colors[(first % colors.len() as u64) as usize]
}

/// Der erste Körperschritt der Kette von `tip` (kleinste Kennung, Skizzen und Ebenen zählen
/// nicht): Grundlage der Körperfarbe und der festen Reihenfolge im Feature-Baum. `None` für einen
/// unbekannten Körper.
pub fn body_root(state: &AppState, tip: FeatureId) -> Option<FeatureId> {
    let doc = &state.document;
    doc.chain(tip)
        .into_iter()
        .filter(|id| {
            doc.feature(*id)
                // Konstruktionsebenen (Skizzen 6) erzeugen wie Skizzen keinen Körper.
                .is_some_and(|f| !matches!(f.kind, FeatureKind::Sketch(_) | FeatureKind::Plane(_)))
        })
        .min()
}

/// Ist der Körper zurückgesetzt (eine Rückrollstelle in seiner Kette)? Dann sind neue Aktionen
/// an ihm gesperrt ([`lock_hint`]).
pub fn is_locked(state: &AppState, tip: FeatureId) -> bool {
    state.document.rollback_in_chain(tip).is_some()
}

/// Die zentrale Prüfung der Sperre: Warum eine neue Aktion mit den Eingaben `inputs` gerade nicht
/// geht. Eingaben sind die Kennungen, auf denen das neue Feature aufbaut
/// ([`FeatureKind::all_dependencies`]: Körper, Skizzen, Herkunft von Flächen und Kanten).
/// [`lock_hint`], wenn eine davon in der Kette eines zurückgesetzten Körpers liegt
/// ([`is_locked`]); bei mehreren Eingangskörpern reicht einer. Andere Körper und neue
/// freistehende Körper (ohne Eingaben) sind nie gesperrt.
///
/// Eine Skizze, die mehrere Körper verwenden, ist gesperrt, sobald einer davon zurückgesetzt
/// ist (vorsichtig: ein neuer Körper aus ihr gehörte sonst halb zu einem zurückgesetzten Verlauf).
pub(crate) fn lock_reason(state: &AppState, inputs: &[FeatureId]) -> Option<String> {
    let doc = &state.document;
    if doc.rollbacks().is_empty() || inputs.is_empty() {
        return None;
    }
    let locked = doc.body_tips().into_iter().any(|tip| {
        let chain = doc.chain(tip);
        inputs.iter().any(|i| chain.contains(i))
            && doc.rollbacks().iter().any(|r| chain.contains(r))
    });
    locked.then(lock_hint)
}

/// Wie [`lock_reason`] vor einer neuen Aktion: gesperrt steht [`lock_hint`] in `message` und
/// kommt als Fehler zurück (nichts geändert).
pub(crate) fn refuse_if_locked(state: &mut AppState, inputs: &[FeatureId]) -> Result<(), String> {
    match lock_reason(state, inputs) {
        Some(why) => state.fail(why),
        None => Ok(()),
    }
}

/// Doppelklick auf einen Schritt: wählt ihn und öffnet seine Einstellungen wie ein Doppelklick
/// im Feature-Baum (`browser::edit`); eine Skizze öffnet sich zum Bearbeiten, sonst der
/// Dialog „Bearbeiten“ ([`crate::workspace::DocTab::open_edit`]). Das geht auch bei zurückgesetzten Schritten: Der
/// Dialog ändert nur die Werte, der Marker bleibt stehen; die abhängigen Schritte rechnet das
/// Dokument beim Übernehmen neu. In einer alten Version geschieht nichts.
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
