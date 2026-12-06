//! Befehl „Interferenz“ (Prüfen → Interferenz …, Kollision, Spec „Ablauf wie Fusion“): Das
//! Eingabefenster hat eine Körperliste und das Kästchen „Berührende Flächen einbeziehen“. Solange
//! es offen ist, nehmen Klicks auf Körper in Ansicht und Browser den Körper in die Liste auf oder
//! heraus ([`InterferencePick`], wie beim Schwerpunkt). „Berechnen“ startet einen [`Job`], der
//! alle Paare der prüfbaren Körper nacheinander rechnet ([`crate::interference_job`]); die
//! Oberfläche bleibt bedienbar, der Balken zählt fertige Paare.
//!
//! Der Befehl ändert das Dokument nie: Kein Eintrag, kein Rückgängig-Schritt, kein „•“ am Tab.
//! Das Fenster liegt am Tab ([`crate::workspace::DocTab::interference_dialog`]); wechselt der Tab,
//! läuft der Auftrag weiter und das Fenster ist beim Zurückkehren wieder da.
//!
//! Dieser Teil endet mit dem Ergebnis: Mit Treffern entsteht [`Stage::Results`] (die Gruppen
//! nummeriert), ohne [`Stage::NothingFound`]. Das Ergebnisfenster selbst ist hier nur ein Platzhalter.

use crate::dialog::{Dialog, DialogSize};
use crate::interference_job::{PairOutcome, candidate_pairs, check_pair};
use crate::jobs::{Job, Poll};
use crate::mass_cache::body_index;
use crate::state::{AppState, BodyKind};
use crate::theme;
use crate::workspace::{DocTab, Workspace};
use egui::{Rect, Shape, Stroke};
use planora_drawing::BodyKey;
use planora_exchange::Progress;
use planora_i18n::tr;
use planora_kernel::Solid;
use planora_math::{DVec3, Tolerance};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// Klicks auf Körper für das Feld „Körper“ des offenen Fensters.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct InterferencePick {
    /// Angeklickte Körper (Indizes in `bodies`), noch nicht vom Fenster abgeholt.
    pub clicked: Vec<usize>,
    /// Körper unter dem Zeiger (Hervorhebung).
    pub hover: Option<usize>,
    /// Die Körper in der Liste (das Fenster setzt sie je Bild): Umrisse in der Ansicht.
    pub chosen: Vec<usize>,
}

/// Wovon ein Ergebnis abhängt: ändert sich eines davon, ist es veraltet.
#[derive(Clone, Debug, PartialEq)]
pub struct ResultKey {
    /// Die gewählten Körper.
    pub bodies: Vec<BodyKey>,
    /// Das Kästchen „Berührende Flächen einbeziehen“.
    pub include_contacts: bool,
    /// Stand der Körperliste ([`AppState::bodies_revision`]).
    pub revision: u64,
    /// Stand der Zeitleiste (`Document::marker`).
    pub marker: usize,
}

/// Spalten der Ergebnisliste (die Oberfläche folgt in Task 6).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Column {
    Group,
    BodyA,
    BodyB,
    Volume,
}

/// Eine Gruppe: ein Körperpaar mit Durchdringung, Berührung oder Fehler.
#[derive(Clone, Debug)]
pub struct Group {
    /// Nummer ab 1 (Überlappungen nach Volumen absteigend, dann Fehler, dann Berührungen).
    pub number: usize,
    pub a: BodyKey,
    pub b: BodyKey,
    pub outcome: PairOutcome,
}

/// Ergebnis einer Rechnung mit Treffern.
#[derive(Clone, Debug)]
pub struct Results {
    pub key: ResultKey,
    pub groups: Vec<Group>,
    /// Namen der Netzkörper, die nicht geprüft wurden.
    pub skipped_meshes: Vec<String>,
    /// Die Berührprüfung kannte bei mindestens einem Paar nicht alle Flächenarten.
    pub contact_unsupported: bool,
    /// Sortierung der Liste: Spalte und aufsteigend.
    pub sort: (Column, bool),
    /// „Alle Interferenzen zeigen“.
    pub show_all: bool,
    /// Die gewählte Gruppe (Index in `groups`).
    pub selected: Option<usize>,
}

/// Was die Rechnung liefert: die Paare mit Befund und ob die Berührprüfung Lücken hatte.
struct Output {
    hits: Vec<(BodyKey, BodyKey, PairOutcome)>,
    contact_unsupported: bool,
}

/// Eine laufende Rechnung.
pub struct Run {
    job: Job<Option<Output>>,
    cancel: Arc<AtomicBool>,
    key: ResultKey,
    skipped_meshes: Vec<String>,
}

impl Run {
    /// Anteil fertiger Paare (0 bis 1).
    pub fn fraction(&self) -> f32 {
        self.job.fraction()
    }

    /// Bricht ab: der Kernel prüft das Zeichen bei jedem Rechenschritt.
    fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
        self.job.cancel();
    }
}

impl Drop for Run {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

impl std::fmt::Debug for Run {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Run").field("key", &self.key).finish()
    }
}

/// Wo das Fenster steht.
#[derive(Debug)]
pub enum Stage {
    /// Körper wählen.
    Input,
    /// Die Paare werden gerechnet.
    Running(Run),
    /// Es gibt Treffer.
    Results(Results),
    /// Die Rechnung fand nichts: die Meldung steht im Eingabefenster.
    NothingFound,
}

/// Befehlsfenster „Interferenz“ eines Tabs.
#[derive(Debug)]
pub struct InterferenceDialog {
    /// Die gewählten Körper (Liste „Körper“).
    pub bodies: Vec<BodyKey>,
    /// „Berührende Flächen einbeziehen“ (am Anfang aus).
    pub include_contacts: bool,
    pub stage: Stage,
}

// ---- Auswahl im Befehlsfenster ----------------------------------------------------------------

/// Eingabe der Ansicht, solange das Eingabefenster offen ist: Der Körper unter dem Zeiger wird
/// Hover, ein Klick darauf nimmt ihn in die Liste auf oder heraus.
pub fn pick_input(response: &egui::Response, rect: Rect, state: &mut AppState) {
    let mut hover = None;
    let mut clicked = None;
    if let Some(p) = response.hover_pos() {
        let cursor = glam::Vec2::new(p.x - rect.left(), p.y - rect.top());
        let viewport = glam::Vec2::new(rect.width(), rect.height());
        hover = state
            .pick_with(cursor, viewport, crate::state::PickFilter::GEOMETRY)
            .and_then(crate::state::pick_body_of);
        if response.clicked() {
            clicked = hover;
        }
    }
    if let Some(pick) = state.interference_pick.as_mut() {
        pick.hover = hover;
        if let Some(b) = clicked {
            pick.clicked.push(b);
        }
    }
}

/// Umrisse der Körper in der Liste des Eingabefensters.
pub fn pick_outlines(state: &AppState, rect: Rect) -> Vec<Shape> {
    let Some(pick) = &state.interference_pick else {
        return Vec::new();
    };
    let stroke = Stroke::new(2.0, theme::accent(state.dark));
    pick.chosen
        .iter()
        .copied()
        .chain(pick.hover)
        .filter(|&b| b < state.bodies.len() && !state.is_body_hidden(b))
        .flat_map(|b| crate::material_dialog::body_outline(state, rect, b, stroke))
        .collect()
}

// ---- Rechnung ---------------------------------------------------------------------------------

/// Die prüfbaren Körper der Liste (Indizes in `bodies`; ohne Netzkörper und ohne ausgeblendete)
/// und die Namen der Netzkörper, die nicht geprüft werden.
fn checkable(state: &AppState, keys: &[BodyKey]) -> (Vec<usize>, Vec<String>) {
    let (mut ok, mut meshes) = (Vec::new(), Vec::new());
    for &k in keys {
        let Some(i) = body_index(state, k) else {
            continue;
        };
        if state.bodies[i].kind == BodyKind::Mesh {
            meshes.push(state.bodies[i].name.clone());
        } else if !state.is_body_hidden(i) {
            ok.push(i);
        }
    }
    (ok, meshes)
}

/// Rechnet alle Paare der Körper nacheinander; `None`, wenn abgebrochen. Der Fortschritt zählt
/// fertige Paare.
fn compute(
    bodies: Vec<(BodyKey, Solid, (DVec3, DVec3))>,
    include_contacts: bool,
    mass_tol: f64,
    cancel: &AtomicBool,
    progress: &Progress,
) -> Option<Output> {
    let bounds: Vec<_> = bodies.iter().map(|b| b.2).collect();
    let pairs = candidate_pairs(&bounds, Tolerance::default().linear);
    progress.set_total(pairs.len() as u64);
    let mut out = Output {
        hits: Vec::new(),
        contact_unsupported: false,
    };
    for (i, j) in pairs {
        if progress.is_cancelled() || cancel.load(Ordering::Relaxed) {
            return None;
        }
        let check = check_pair(
            &bodies[i].1,
            &bodies[j].1,
            include_contacts,
            mass_tol,
            cancel,
        )?;
        out.contact_unsupported |= check.contact_unsupported;
        if !matches!(check.outcome, PairOutcome::Clear) {
            out.hits.push((bodies[i].0, bodies[j].0, check.outcome));
        }
        progress.advance(1);
    }
    Some(out)
}

/// Startet die Rechnung über die prüfbaren Körper der Liste; `None`, wenn weniger als zwei
/// übrig sind.
fn start(ctx: &egui::Context, state: &AppState, dialog: &InterferenceDialog) -> Option<Run> {
    let (ok, skipped_meshes) = checkable(state, &dialog.bodies);
    if ok.len() < 2 {
        return None;
    }
    let bodies: Vec<_> = ok
        .iter()
        .map(|&i| {
            let b = &state.bodies[i];
            (state.document.body_key(b.source), b.solid.clone(), b.bounds)
        })
        .collect();
    let key = ResultKey {
        bodies: dialog.bodies.clone(),
        include_contacts: dialog.include_contacts,
        revision: state.bodies_revision,
        marker: state.document.marker(),
    };
    let include_contacts = dialog.include_contacts;
    // Wie im Fenster „Eigenschaften“: Das Volumen rechnet mit der Genauigkeit der Einstellung.
    let mass_tol = state.mass_cache.accuracy.tolerance();
    let cancel = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&cancel);
    let repaint = ctx.clone();
    let job = Job::spawn_notify(
        Arc::new(Progress::new()),
        move || repaint.request_repaint(),
        move |progress| compute(bodies, include_contacts, mass_tol, &flag, progress),
    );
    Some(Run {
        job,
        cancel,
        key,
        skipped_meshes,
    })
}

/// Baut aus dem Befund die Gruppen: Überlappungen nach Volumen absteigend, dann Fehler, dann
/// Berührungen, durchnummeriert ab 1. Paare ohne Befund kommen nicht vor.
fn groups_of(hits: Vec<(BodyKey, BodyKey, PairOutcome)>) -> Vec<Group> {
    let rank = |o: &PairOutcome| match o {
        PairOutcome::Overlap { .. } => 0,
        PairOutcome::Failed(_) => 1,
        _ => 2,
    };
    let volume = |o: &PairOutcome| match o {
        PairOutcome::Overlap { volume, .. } => *volume,
        _ => 0.0,
    };
    let mut hits: Vec<_> = hits
        .into_iter()
        .filter(|h| !matches!(h.2, PairOutcome::Clear))
        .collect();
    hits.sort_by(|x, y| {
        rank(&x.2)
            .cmp(&rank(&y.2))
            .then_with(|| volume(&y.2).total_cmp(&volume(&x.2)))
    });
    hits.into_iter()
        .enumerate()
        .map(|(n, (a, b, outcome))| Group {
            number: n + 1,
            a,
            b,
            outcome,
        })
        .collect()
}

/// Stand nach der Rechnung: mit Treffern die Ergebnisse, sonst „nichts gefunden“.
fn finish(run: Run, out: Output) -> Stage {
    let groups = groups_of(out.hits);
    if groups.is_empty() {
        return Stage::NothingFound;
    }
    Stage::Results(Results {
        key: run.key.clone(),
        groups,
        skipped_meshes: run.skipped_meshes.clone(),
        contact_unsupported: out.contact_unsupported,
        sort: (Column::Group, true),
        show_all: true,
        selected: None,
    })
}

// ---- Fenster ----------------------------------------------------------------------------------

/// Was der Nutzer im Eingabefenster getan hat.
enum Event {
    None,
    Compute,
    /// „Abbrechen“ in der Eingabe: Fenster schließen.
    Close,
    /// „Abbrechen“ während der Rechnung: zurück zur Eingabe.
    StopRun,
}

impl InterferenceDialog {
    /// Neues Fenster mit der Vorauswahl `bodies`.
    pub fn new(bodies: Vec<BodyKey>) -> InterferenceDialog {
        InterferenceDialog {
            bodies,
            include_contacts: false,
            stage: Stage::Input,
        }
    }

    /// Nimmt den Körper `key` in die Liste auf oder heraus; eine frühere Meldung „Keine
    /// Interferenzen gefunden“ gilt dann nicht mehr.
    pub fn toggle(&mut self, key: BodyKey) {
        match self.bodies.iter().position(|&b| b == key) {
            Some(i) => {
                self.bodies.remove(i);
            }
            None => self.bodies.push(key),
        }
        if matches!(self.stage, Stage::NothingFound) {
            self.stage = Stage::Input;
        }
    }

    /// Zeigt das Eingabefenster (Eingabe, Rechnung, „nichts gefunden“).
    fn show_input(&mut self, ctx: &egui::Context, state: &AppState) -> Event {
        let names: Vec<(BodyKey, String)> = self
            .bodies
            .iter()
            .map(|&k| {
                let name = body_index(state, k)
                    .map(|i| state.bodies[i].name.clone())
                    .unwrap_or_else(|| tr!("analysis-body-gone"));
                (k, name)
            })
            .collect();
        let (ok, meshes) = checkable(state, &self.bodies);
        let can_compute = ok.len() >= 2 && matches!(self.stage, Stage::Input | Stage::NothingFound);
        let running = match &self.stage {
            Stage::Running(run) => Some(run.fraction()),
            _ => None,
        };
        let nothing = matches!(self.stage, Stage::NothingFound);
        let some_bodies = !self.bodies.is_empty();
        let popup_open = egui::Popup::is_any_open(ctx);
        let mut include = self.include_contacts;
        let mut remove = None;
        let (mut compute_clicked, mut cancel, mut esc) = (false, false, false);
        let mut open = true;
        Dialog::new(tr!("interference-title"), DialogSize::Normal)
            .dock_key("interference")
            .id(egui::Id::unique("planora_interference_dialog"))
            .open(&mut open)
            .show_with_footer(
                ctx,
                |ui| {
                    ui.label(egui::RichText::new(tr!("interference-bodies")).strong());
                    if names.is_empty() {
                        ui.weak(tr!("interference-pick-bodies"));
                    }
                    for (k, name) in &names {
                        ui.horizontal(|ui| {
                            ui.label(name);
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    let remove_button =
                                        egui::Button::new(tr!("interference-remove")).small();
                                    if ui.add_enabled(running.is_none(), remove_button).clicked() {
                                        remove = Some(*k);
                                    }
                                },
                            );
                        });
                    }
                    ui.add_enabled(
                        running.is_none(),
                        egui::Checkbox::new(&mut include, tr!("interference-contacts")),
                    );
                    if !meshes.is_empty() {
                        ui.weak(tr!("interference-mesh-note", names = meshes.join(", ")));
                    }
                    if some_bodies && ok.len() < 2 {
                        ui.weak(tr!("interference-too-few"));
                    }
                    if nothing {
                        ui.label(tr!("interference-none-found"));
                    }
                    if let Some(f) = running {
                        ui.add_space(4.0);
                        ui.label(tr!("interference-running"));
                        ui.add(egui::ProgressBar::new(f));
                    }
                    if !popup_open && crate::dialog::escape_pressed(ui, true) {
                        esc = true;
                    }
                },
                |ui| {
                    // Eigene Zeile: sonst belegt die Rechts-nach-links-Anordnung die ganze freie Höhe.
                    ui.horizontal(|ui| {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if running.is_none()
                                && ui
                                    .add_enabled(
                                        can_compute,
                                        egui::Button::new(tr!("interference-compute")),
                                    )
                                    .clicked()
                            {
                                compute_clicked = true;
                            }
                            if ui.button(tr!("common-cancel")).clicked() {
                                cancel = true;
                            }
                        });
                    });
                },
            );
        // Das Kästchen gilt für die nächste Rechnung; eine laufende behält ihren Stand.
        if running.is_none() {
            self.include_contacts = include;
        }
        if let Some(k) = remove {
            self.toggle(k);
        }
        let stop = cancel || esc || !open;
        match (stop, running.is_some()) {
            (true, true) => Event::StopRun,
            (true, false) => Event::Close,
            _ if compute_clicked => Event::Compute,
            _ => Event::None,
        }
    }

    /// Platzhalter für das Ergebnisfenster (Task 6 baut es aus): Zahl der Gruppen und
    /// „Schließen“. `true`, wenn das Fenster geschlossen werden soll.
    fn show_results(ctx: &egui::Context, results: &Results) -> bool {
        let n = results.groups.len();
        let (mut close, mut esc) = (false, false);
        let mut open = true;
        let popup_open = egui::Popup::is_any_open(ctx);
        Dialog::new(tr!("interference-results-title"), DialogSize::Normal)
            .dock_key("interference_results")
            .id(egui::Id::unique("planora_interference_results"))
            .open(&mut open)
            .show_with_footer(
                ctx,
                |ui| {
                    ui.label(tr!("interference-results-count", n = n));
                    if !popup_open && crate::dialog::escape_pressed(ui, true) {
                        esc = true;
                    }
                },
                |ui| {
                    ui.horizontal(|ui| {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button(tr!("interference-close")).clicked() {
                                close = true;
                            }
                        });
                    });
                },
            );
        close || esc || !open
    }
}

// ---- Arbeitsbereich ---------------------------------------------------------------------------

/// Körper der Auswahl als Schlüssel.
fn selection_keys(tab: &DocTab) -> Vec<BodyKey> {
    tab.state
        .body_selection()
        .into_iter()
        .filter_map(|i| tab.state.bodies.get(i))
        .map(|b| tab.state.document.body_key(b.source))
        .collect()
}

/// Befehl „Interferenz“ (Menü Prüfen): das Fenster mit den gewählten Körpern vorbelegt. Andere
/// Fenster und Wahlmodi schließen (nur eines wählt in der Ansicht); in der Zeichnung und in alten
/// Versionen ohne Wirkung; ein schon offenes Fenster bleibt, wie es ist.
pub fn open(ws: &mut Workspace) {
    let tab = ws.active_tab_mut();
    if tab.read_only
        || tab.interference_dialog.is_some()
        || matches!(
            tab.state.drawing_ui.area,
            crate::drawing_state::WorkArea::Drawing(_) | crate::drawing_state::WorkArea::Plugin(_)
        )
    {
        return;
    }
    tab.close_blend_dialog();
    tab.close_dialogs();
    tab.measure_dialog = None;
    tab.state.measure_pick = None;
    tab.state.profile_pick = None;
    crate::center_of_mass::close(tab);
    let d = InterferenceDialog::new(selection_keys(tab));
    tab.state.interference_pick = Some(InterferencePick::default());
    tab.interference_dialog = Some(d);
}

/// Schließt das Fenster des Tabs (ohne Wirkung auf das Dokument); eine laufende Rechnung bricht ab.
pub fn close(tab: &mut DocTab) {
    tab.interference_dialog = None;
    tab.state.interference_pick = None;
}

/// Zeigt das Fenster des aktiven Tabs und setzt Klicks aus Ansicht und Browser um.
pub fn show_in_ws(ctx: &egui::Context, ws: &mut Workspace) {
    let tab = ws.active_tab_mut();
    let Some(mut dialog) = tab.interference_dialog.take() else {
        tab.state.interference_pick = None;
        return;
    };
    // Ein anderes Fenster oder ein anderer Wahlmodus beendet den Befehl (wie Schwerpunkt).
    let s = &tab.state;
    let other = tab.dialog_open()
        || s.pending_pick.is_some()
        || s.profile_pick.is_some()
        || s.calibrate.is_some()
        || s.plane_pick.is_some()
        || s.edge_picking
        || s.measure_pick.is_some()
        || s.com_pick.is_some();
    if other {
        tab.state.interference_pick = None;
        return;
    }
    // Gewählt wird nur in der Eingabe, nicht während der Rechnung und nicht im Ergebnis.
    let picking = matches!(dialog.stage, Stage::Input | Stage::NothingFound);
    if !picking {
        tab.state.interference_pick = None;
    }
    // Klicks auf Körper aus Ansicht und Browser.
    let clicked = tab
        .state
        .interference_pick
        .as_mut()
        .map(|p| std::mem::take(&mut p.clicked))
        .unwrap_or_default();
    for i in clicked {
        if let Some(b) = tab.state.bodies.get(i) {
            dialog.toggle(tab.state.document.body_key(b.source));
        }
    }
    if picking {
        let chosen: Vec<usize> = dialog
            .bodies
            .iter()
            .filter_map(|&k| body_index(&tab.state, k))
            .collect();
        tab.state
            .interference_pick
            .get_or_insert_with(InterferencePick::default)
            .chosen = chosen;
    }
    // Rechnung abfragen.
    if let Stage::Running(run) = &dialog.stage {
        match run.job.poll() {
            Poll::Pending => ctx.request_repaint_after(Duration::from_millis(50)),
            Poll::Ready(Some(out)) => {
                if let Stage::Running(run) = std::mem::replace(&mut dialog.stage, Stage::Input) {
                    dialog.stage = finish(run, out);
                }
            }
            // Abgebrochen oder verloren: keine Teilergebnisse, zurück zur Eingabe.
            Poll::Ready(None) | Poll::Lost => dialog.stage = Stage::Input,
        }
    }
    if matches!(dialog.stage, Stage::Results(_)) {
        let Stage::Results(results) = &dialog.stage else {
            return;
        };
        if InterferenceDialog::show_results(ctx, results) {
            tab.state.interference_pick = None;
        } else {
            tab.interference_dialog = Some(dialog);
        }
        return;
    }
    match dialog.show_input(ctx, &tab.state) {
        Event::None => {}
        Event::Close => {
            tab.state.interference_pick = None;
            return;
        }
        Event::StopRun => {
            if let Stage::Running(run) = &dialog.stage {
                run.cancel();
            }
            dialog.stage = Stage::Input;
        }
        Event::Compute => {
            if let Some(run) = start(ctx, &tab.state, &dialog) {
                dialog.stage = Stage::Running(run);
            }
        }
    }
    if !matches!(dialog.stage, Stage::Input | Stage::NothingFound) {
        tab.state.interference_pick = None;
    } else {
        tab.state
            .interference_pick
            .get_or_insert_with(InterferencePick::default);
    }
    tab.interference_dialog = Some(dialog);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(n: u32) -> BodyKey {
        BodyKey {
            feature: n as u64,
            index: 0,
        }
    }

    #[test]
    fn groups_are_numbered_overlaps_first_by_volume() {
        let mesh = |v: f64| PairOutcome::Overlap {
            volume: v,
            mesh: planora_mesh::Mesh::default(),
        };
        let hits = vec![
            (key(1), key(2), PairOutcome::Contact { outlines: vec![] }),
            (key(1), key(3), mesh(5.0)),
            (key(2), key(3), PairOutcome::Clear),
            (key(1), key(4), PairOutcome::Failed("x".into())),
            (key(2), key(4), mesh(9.0)),
        ];
        let g = groups_of(hits);
        let order: Vec<_> = g
            .iter()
            .map(|g| (g.number, matches!(g.outcome, PairOutcome::Overlap { .. })))
            .collect();
        assert_eq!(order, [(1, true), (2, true), (3, false), (4, false)]);
        assert!(matches!(g[0].outcome, PairOutcome::Overlap { volume, .. } if volume == 9.0));
        assert!(matches!(g[2].outcome, PairOutcome::Failed(_)));
        assert!(matches!(g[3].outcome, PairOutcome::Contact { .. }));
    }
}
