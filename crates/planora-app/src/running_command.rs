//! Laufender Befehl (TP 8 E3, Spec §5.2): Welcher Befehl gerade läuft (das zuletzt begonnene
//! Befehlsfenster, der Wahlmodus ohne Fenster, das Zeichenwerkzeug der Skizze oder das
//! Navigationswerkzeug) und „OK“/„Abbrechen“ von außen (Rad, Tastenbelegung).
//!
//! Ablauf je Bild: [`AppState::begin_running_frame`] (vor Tasten und Dialogen) macht aus einer
//! Anfrage ([`AppState::request_confirm`]) die Anfrage dieses Bilds und legt sie für die Dialoge
//! in `ctx.data`. Der Dialog-Rahmen ([`crate::dialog::Dialog`]) meldet jedes Befehlsfenster, das
//! er zeigt ([`shown`]); die Enter-/Esc-Stellen der Fenster lesen die Anfrage über ihre Id
//! ([`crate::dialog::ok_requested`], [`crate::dialog::escape_pressed`]). Werkzeuge und Wahlmodi
//! lesen sie an ihrer Enter-/Esc-Stelle ([`AppState::confirm_for`]).
//! [`AppState::end_running_frame`] (nach allen Dialogen) übernimmt die gemeldeten Fenster
//! ([`AppState::note_window`]).
//!
//! Die Anfrage wirkt wie ein Tastendruck: Sie gilt im Durchgang des Hauptfensters, in dem sie
//! ankommt, nur für ihr Ziel. Ein verworfener und wiederholter Durchgang sieht sie nicht mehr
//! (wie egui Tasten nur dem ersten Durchgang gibt); ein abgedocktes Fenster sieht sie in dem
//! Durchgang seines Fensters, in dem es sie zuerst liest, in jedem weiteren nicht.

use crate::state::AppState;
use egui::{Id, ViewportId};

/// Art des laufenden Befehls.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RunningKind {
    /// Ein Befehlsfenster mit seiner Id (Features, Konstruktion, Einfügen, Messen, Prüfen,
    /// Auswahlwerkzeuge).
    Window(egui::Id),
    /// Wahlmodus ohne Fenster ([`crate::state::PendingPick`], etwa „Skizze erstellen“).
    PickMode,
    /// Ein Zeichenwerkzeug der offenen Skizze (nicht „Auswählen“).
    SketchTool,
    /// Ein Navigationswerkzeug (Orbit, Schwenken, Zoom …).
    NavTool,
}

/// Der laufende Befehl: das zuletzt begonnene; `ok_ready`: geht OK (wie Enter) gerade?
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RunningCommand {
    pub kind: RunningKind,
    pub ok_ready: bool,
}

/// OK oder Abbrechen von außen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Confirm {
    Ok,
    Cancel,
}

/// Fenster mit Platz in [`crate::detach::DIALOG_KEYS`], die kein Befehl sind (Spec §5.2), je mit
/// Grund (englisch wie `command_catalog::NOT_IN_CATALOG`). Jeder andere Schlüssel ist ein Befehlsfenster: Ein neues Fenster zählt so von selbst,
/// bis es hier steht.
pub const NOT_COMMANDS: &[(&str, &str)] = &[
    ("about", "info window"),
    ("material", "material (spec 5.2)"),
    ("material_edit", "material (spec 5.2)"),
    ("appearance", "appearance (spec 5.2)"),
    ("appearance_custom", "appearance (spec 5.2)"),
    ("properties", "properties (spec 5.2)"),
    ("interference_results", "result list (spec 5.2)"),
    ("parameters", "parameters (spec 5.2)"),
    ("projects", "projects (spec 5.2)"),
    ("settings", "settings (spec 5.2)"),
    ("shortcuts", "shortcut overview, like settings"),
    ("addins", "add-in management, like settings"),
    ("plugin_settings", "plug-in settings (spec 5.2)"),
    ("plugin_log", "log, a result list"),
    ("feedback", "feedback to the maker, no model command"),
    ("update_done", "notice after an update"),
    ("export", "writes a file, no model command"),
    ("sketch_dxf", "writes a file, no model command"),
    ("mesh_import", "file chooser, like Open"),
    ("step_import", "file chooser, like Open"),
    ("curvature_display", "display setting, like appearance"),
    ("lost_projections", "management list, like a result list"),
    ("tree_rename", "browser prompt (rename)"),
    ("tree_group_rename", "browser prompt (rename)"),
    ("tree_analysis_rename", "browser prompt (rename)"),
    ("tree_delete", "browser prompt (delete)"),
    ("drawing_rename", "drawing (spec non-goals)"),
    ("drawing_delete", "drawing (spec non-goals)"),
    ("dimension_delete", "drawing (spec non-goals)"),
    ("dimension_edit", "drawing (spec non-goals)"),
    ("drawing_text", "drawing (spec non-goals)"),
    ("drawing_move", "drawing (spec non-goals)"),
    ("drawing_new", "drawing (spec non-goals)"),
    ("sheet_info", "drawing (spec non-goals)"),
];

/// Ist das Fenster mit dem Platz `key` ein Befehl?
pub fn is_command_key(key: &str) -> bool {
    !NOT_COMMANDS.iter().any(|(k, _)| *k == key)
}

/// Ein laufender Befehl mit der Reihenfolge seines Beginns.
#[derive(Clone, Debug)]
struct Entry {
    kind: RunningKind,
    /// Platz des Fensters (nur bei Fenstern aus dem Dialog-Rahmen).
    key: Option<&'static str>,
    ok_ready: bool,
    /// Laufende Nummer des Beginns: die größte ist das zuletzt begonnene.
    started: u64,
    /// In diesem Bild gemeldet (Fenster).
    seen: bool,
}

/// Anfrage dieses Bilds: gilt im Durchgang `pass` des Hauptfensters für `target`.
#[derive(Clone, Copy, Debug)]
struct Now {
    pass: u64,
    confirm: Confirm,
    target: RunningKind,
}

/// Laufende Befehle eines Tabs und die Anfrage OK/Abbrechen (Sitzungszustand, nicht im
/// Dokument, nicht im Rückgängig).
#[derive(Clone, Debug, Default)]
pub struct RunningLog {
    entries: Vec<Entry>,
    next: u64,
    pending: Option<Confirm>,
    now: Option<Now>,
    /// Durchgang des Hauptfensters, in dem [`AppState::begin_running_frame`] zuletzt lief.
    pass: u64,
}

impl RunningLog {
    fn begin(&mut self) -> u64 {
        self.next += 1;
        self.next
    }

    /// Nimmt die Werkzeuge und den Wahlmodus nach ihrem Stand auf: neu aktive bekommen die
    /// nächste Nummer, beendete fallen weg.
    fn refresh_tools(&mut self, tools: &[(RunningKind, Option<bool>)]) {
        for &(kind, ready) in tools {
            let at = self.entries.iter().position(|e| e.kind == kind);
            match (at, ready) {
                (Some(i), Some(ok)) => self.entries[i].ok_ready = ok,
                (Some(i), None) => {
                    self.entries.remove(i);
                }
                (None, Some(ok)) => {
                    let started = self.begin();
                    self.entries.push(Entry {
                        kind,
                        key: None,
                        ok_ready: ok,
                        started,
                        seen: true,
                    });
                }
                (None, None) => {}
            }
        }
    }

    fn note(&mut self, id: Id, key: Option<&'static str>, ok_ready: bool) {
        let kind = RunningKind::Window(id);
        if let Some(e) = self.entries.iter_mut().find(|e| e.kind == kind) {
            e.ok_ready = ok_ready;
            e.seen = true;
            if key.is_some() {
                e.key = key;
            }
            return;
        }
        let started = self.begin();
        self.entries.push(Entry {
            kind,
            key,
            ok_ready,
            started,
            seen: true,
        });
    }
}

impl AppState {
    /// Die Werkzeuge und der Wahlmodus ohne Fenster mit ihrem Stand: `Some(ok_ready)`, wenn
    /// aktiv.
    fn running_tools(&self) -> [(RunningKind, Option<bool>); 3] {
        let sketch = self
            .sketch_session
            .as_ref()
            .filter(|se| se.tool != crate::sketch_state::Tool::Select)
            // Mitten in einem Griff oder Rahmen gilt Enter nicht (wie in der Skizze).
            .map(|se| !se.in_gesture());
        [
            // „Skizze erstellen“ und „Skizzenebene neu festlegen“ wählen nur per Klick: OK grau.
            // Ebenso „Kalibrieren“ und „Im Modell wählen“ eines Plug-ins (TP 8 E3: der Rechtsklick
            // bricht sie nicht mehr ab, „Abbrechen“ im Rad tut es).
            (
                RunningKind::PickMode,
                (self.pending_pick.is_some()
                    || self.calibrate.is_some()
                    || self.model_pick.as_ref().is_some_and(|p| p.done.is_none()))
                .then_some(false),
            ),
            (RunningKind::SketchTool, sketch),
            // Ein Navigationswerkzeug hat nichts zu übernehmen: OK beendet es wie Esc.
            (
                RunningKind::NavTool,
                self.nav_tool.is_some().then_some(true),
            ),
        ]
    }

    /// Der laufende Befehl: das zuletzt begonnene Befehlsfenster, Wahlmodus oder Werkzeug
    /// (Spec §5.2). Fenster gelten mit dem Stand des letzten Bilds, Werkzeuge mit dem jetzigen.
    pub fn running_command(&self) -> Option<RunningCommand> {
        let log = &self.running;
        let windows = log
            .entries
            .iter()
            .filter(|e| matches!(e.kind, RunningKind::Window(_)))
            .map(|e| (e.started, e.kind, e.ok_ready));
        // Ein eben begonnenes Werkzeug (noch ohne Nummer) ist das neueste.
        let tools = self
            .running_tools()
            .into_iter()
            .filter_map(|(kind, ready)| {
                let ok = ready?;
                let started = log
                    .entries
                    .iter()
                    .find(|e| e.kind == kind)
                    .map_or(u64::MAX, |e| e.started);
                Some((started, kind, ok))
            });
        windows
            .chain(tools)
            .max_by_key(|(started, _, _)| *started)
            .map(|(_, kind, ok_ready)| RunningCommand { kind, ok_ready })
    }

    /// Platz ([`crate::detach::DIALOG_KEYS`]) des laufenden Befehls, wenn er ein Fenster ist.
    pub fn running_window_key(&self) -> Option<&'static str> {
        let RunningKind::Window(id) = self.running_command()?.kind else {
            return None;
        };
        self.running
            .entries
            .iter()
            .find(|e| e.kind == RunningKind::Window(id))
            .and_then(|e| e.key)
    }

    /// OK oder Abbrechen für den laufenden Befehl; wirkt im nächsten Bild ein Bild lang an der
    /// Enter- bzw. Esc-Stelle des Befehls. Ohne laufenden Befehl verfällt die Anfrage.
    pub fn request_confirm(&mut self, c: Confirm) {
        self.running.pending = Some(c);
    }

    /// Ein Befehlsfenster meldet sich (je Bild, solange es offen ist) mit seiner Id und ob OK
    /// gerade geht. Das erste Melden zählt als Beginn.
    pub fn note_window(&mut self, id: egui::Id, ok_ready: bool) {
        self.running.note(id, None, ok_ready);
    }

    /// Die Anfrage dieses Bilds, wenn sie `kind` gilt (für Werkzeuge und Wahlmodi an ihrer
    /// Enter-/Esc-Stelle).
    pub fn confirm_for(&self, kind: RunningKind) -> Option<Confirm> {
        let log = &self.running;
        log.now
            .filter(|n| n.pass == log.pass && n.target == kind)
            .map(|n| n.confirm)
    }

    /// Anfang des Bilds (vor Tasten und Dialogen): nimmt Werkzeuge auf und macht eine Anfrage
    /// zur Anfrage dieses Durchgangs, für ihr Ziel (der laufende Befehl jetzt).
    pub fn begin_running_frame(&mut self, ctx: &egui::Context) {
        let tools = self.running_tools();
        self.running.refresh_tools(&tools);
        let pass = ctx.cumulative_pass_nr_for(ViewportId::ROOT);
        self.running.pass = pass;
        let Some(confirm) = self.running.pending.take() else {
            return;
        };
        let Some(target) = self.running_command().map(|r| r.kind) else {
            return;
        };
        self.running.now = Some(Now {
            pass,
            confirm,
            target,
        });
        if let RunningKind::Window(window) = target {
            ctx.data_mut(|d| {
                d.insert_temp(
                    request_key(),
                    Some(WindowRequest {
                        pass,
                        confirm,
                        window,
                        read_in: None,
                    }),
                )
            });
        }
    }

    /// Ende des Bilds (nach allen Dialogen): übernimmt die gezeigten Befehlsfenster; nicht mehr
    /// gezeigte fallen weg. Eine noch offene Anfrage braucht ein weiteres Bild.
    pub fn end_running_frame(&mut self, ctx: &egui::Context) {
        let pass = ctx.cumulative_pass_nr_for(ViewportId::ROOT);
        let shown = ctx
            .data_mut(|d| d.remove_temp::<ShownWindows>(shown_key()))
            .filter(|s| s.pass == pass)
            .map(|s| s.list)
            .unwrap_or_default();
        for e in &mut self.running.entries {
            if matches!(e.kind, RunningKind::Window(_)) {
                e.seen = false;
            }
        }
        let tools = self.running_tools();
        self.running.refresh_tools(&tools);
        for w in shown {
            self.running
                .note(w.id, Some(w.key), w.ok_ready.unwrap_or(false));
        }
        self.running.entries.retain(|e| e.seen);
        if self.running.pending.is_some() {
            ctx.request_repaint();
        }
    }
}

// ---- Dialog-Seite (über `ctx.data`, ohne `AppState`) -------------------------------------------

/// Ein in diesem Durchgang gezeigtes Befehlsfenster.
#[derive(Clone, Debug)]
struct Shown {
    id: Id,
    key: &'static str,
    /// Was die Enter-Stelle des Fensters gemeldet hat; `None`: das Fenster liest kein OK (grau).
    ok_ready: Option<bool>,
}

#[derive(Clone, Debug, Default)]
struct ShownWindows {
    pass: u64,
    list: Vec<Shown>,
}

/// Die Anfrage für ein Fenster; `read_in`: Fenster und Durchgang, in dem das Ziel sie zuerst
/// gelesen hat.
#[derive(Clone, Copy, Debug)]
struct WindowRequest {
    pass: u64,
    confirm: Confirm,
    window: Id,
    read_in: Option<(ViewportId, u64)>,
}

fn shown_key() -> Id {
    Id::unique("planora-running-shown")
}

fn request_key() -> Id {
    Id::unique("planora-running-request")
}

fn current_key() -> Id {
    Id::unique("planora-running-current")
}

/// Der Dialog-Rahmen zeigt das Befehlsfenster `id` mit dem Platz `key` (je Durchgang).
pub(crate) fn shown(ctx: &egui::Context, id: Id, key: &'static str) {
    let pass = ctx.cumulative_pass_nr_for(ViewportId::ROOT);
    ctx.data_mut(|d| {
        let s = d.get_temp_mut_or_default::<ShownWindows>(shown_key());
        if s.pass != pass {
            *s = ShownWindows {
                pass,
                list: Vec::new(),
            };
        }
        if !s.list.iter().any(|w| w.id == id) {
            s.list.push(Shown {
                id,
                key,
                ok_ready: None,
            });
        }
    });
}

/// Führt `f` als Inhalt des Fensters `window` aus (`None`: kein Befehlsfenster); danach gilt
/// wieder das äußere.
pub(crate) fn within<R>(ctx: &egui::Context, window: Option<Id>, f: impl FnOnce() -> R) -> R {
    let before = ctx.data_mut(|d| d.get_temp::<Option<Id>>(current_key()).flatten());
    ctx.data_mut(|d| d.insert_temp(current_key(), window));
    let r = f();
    ctx.data_mut(|d| d.insert_temp(current_key(), before));
    r
}

/// Das Befehlsfenster, dessen Inhalt gerade läuft.
pub(crate) fn current(ctx: &egui::Context) -> Option<Id> {
    ctx.data(|d| d.get_temp::<Option<Id>>(current_key()).flatten())
}

/// Die Enter-Stelle des laufenden Fensters meldet, ob OK gerade geht.
pub(crate) fn report_ok_ready(ctx: &egui::Context, ready: bool) {
    let Some(id) = current(ctx) else {
        return;
    };
    let pass = ctx.cumulative_pass_nr_for(ViewportId::ROOT);
    ctx.data_mut(|d| {
        let s = d.get_temp_mut_or_default::<ShownWindows>(shown_key());
        if s.pass == pass
            && let Some(w) = s.list.iter_mut().find(|w| w.id == id)
        {
            w.ok_ready = Some(ready);
        }
    });
}

/// Die Anfrage dieses Durchgangs für das Fenster `id`, wie ein Tastendruck: im Durchgang des
/// Fensters, in dem es sie zuerst liest, sonst nicht.
pub(crate) fn window_request(ctx: &egui::Context, id: Id) -> Option<Confirm> {
    let pass = ctx.cumulative_pass_nr_for(ViewportId::ROOT);
    let here = (ctx.viewport_id(), ctx.cumulative_pass_nr());
    ctx.data_mut(|d| {
        let r = d.get_temp_mut_or_default::<Option<WindowRequest>>(request_key());
        let req = r.as_mut().filter(|q| q.pass == pass && q.window == id)?;
        match req.read_in {
            None => req.read_in = Some(here),
            Some(at) if at == here => {}
            Some(_) => return None,
        }
        Some(req.confirm)
    })
}
