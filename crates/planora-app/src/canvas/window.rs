//! Die Fläche eines Plug-in-Arbeitsbereichs im eigenen Fenster (Plug-ins Etappe 3, Task 13), nach
//! dem Vorbild der abgedockten Felder ([`crate::detach`], Platz [`Place::Canvas`]).
//!
//! Abgedockt ist ein Arbeitsbereich, solange er in [`CanvasUi::detached`] des Tabs steht; sein
//! Fenster zeigt die Leiste und die Fläche des Arbeitsbereichs im aktiven Tab, auch während das
//! Hauptfenster einen anderen Bereich zeigt. So sind zwei Flächen eines Plug-ins zugleich zu sehen.
//! Lage und Größe merkt [`crate::detach::DetachState`] unter `canvas:<plug-in>/<arbeitsbereich>`
//! (auch nach dem Andocken, für das nächste Abdocken). Abdocken ist eine Einstellung der
//! Oberfläche, keine Änderung am Dokument: kein Schritt, nichts in der Datei; nach einem Neustart
//! sind alle Flächen angedockt.
//!
//! Die Ereignisse der Fläche gehen wie im Hauptfenster in die `outbox` des Tabs; Tasten, die die
//! Fläche nicht selbst liest, laufen am Ende des Bilds über denselben Verteiler wie im
//! Hauptfenster, mit Bereich „Fläche“ und den Befehlen dieses Arbeitsbereichs
//! ([`window_of`], `PlanoraApp::shortcuts_from_children`).
//!
//! [`CanvasUi::detached`]: super::tool::CanvasUi::detached

use super::registry::{WsRef, name};
use super::{toolbar, view};
use crate::detach::{self, Head, Place, WindowEvent, WindowSpec};
use crate::drawing_state::WorkArea;
use crate::plugin_canvas::{self, CanvasShared};
use crate::state::AppState;
use crate::workspace::Workspace;
use planora_i18n::tr;
use planora_plugin_host::{PluginCommand, PluginWorkspace};
use std::path::PathBuf;

/// Größe des Fensters, wenn nichts gemerkt ist und das Hauptfenster keine freie Fläche kennt.
const WINDOW_SIZE: egui::Vec2 = egui::vec2(900.0, 640.0);

/// Der Platz der Fläche von `w`.
pub fn place(w: WsRef) -> Place {
    Place::Canvas(w.0)
}

/// Steht `w` im Tab in einem eigenen Fenster?
pub fn is_detached(state: &AppState, w: WsRef) -> bool {
    state.canvas_ui.detached.contains(&w)
}

/// Holt das Fenster von `w` nach vorn.
pub fn raise(ctx: &egui::Context, w: WsRef) {
    ctx.send_viewport_cmd_to(detach::viewport_id(place(w)), egui::ViewportCommand::Focus);
}

/// Dockt die Fläche von `w` im aktiven Tab ab: ab dem nächsten Bild steht sie im eigenen Fenster.
/// War sie der Bereich des Hauptfensters, wechselt das Hauptfenster auf einen anderen
/// Arbeitsbereich desselben Plug-ins (der nicht abgedockt ist), sonst auf „Konstruktion“; ihr
/// Werkzeug läuft im Fenster weiter. Ist sie schon abgedockt, kommt ihr Fenster nach vorn. Ohne
/// eigene Fenster (eingebettete Viewports) geschieht nichts.
pub fn detach(ctx: &egui::Context, ws: &mut Workspace, w: WsRef) {
    if !detach::can_detach(ctx) || name(w).is_none() {
        return;
    }
    let state = &mut ws.active_tab_mut().state;
    if !state.canvas_ui.detached.insert(w) {
        raise(ctx, w);
        return;
    }
    if state.drawing_ui.area == WorkArea::Plugin(w) {
        let to = other_area(ws, w);
        plugin_canvas::switch_area(ws, to);
    } else {
        plugin_canvas::sync_areas(ws);
        plugin_canvas::deliver(ws);
    }
    ctx.request_repaint();
}

/// Wohin das Hauptfenster geht, wenn `w` abdockt: der erste andere, nicht abgedockte
/// Arbeitsbereich desselben Plug-ins, sonst „Konstruktion“.
fn other_area(ws: &Workspace, w: WsRef) -> WorkArea {
    let plugin = name(w).map(|(p, _)| p);
    let state = &ws.active_tab().state;
    plugin_canvas::running_workspaces(ws)
        .into_iter()
        .map(|(o, _)| o)
        .find(|o| *o != w && !is_detached(state, *o) && name(*o).map(|(p, _)| p) == plugin)
        .map_or(WorkArea::Model, WorkArea::Plugin)
}

/// Dockt die Fläche von `w` im aktiven Tab wieder an (Knopf „Andocken“ oder Schließen): das
/// Fenster schließt, ein Werkzeug darin endet mit `tool-ended(switched)`; die Fläche bleibt über
/// den Umschalter erreichbar. Die Lage bleibt für das nächste Abdocken gemerkt.
pub fn dock(ws: &mut Workspace, w: WsRef) {
    let tab = ws.active_tab().id;
    if !ws.active_tab_mut().state.canvas_ui.detached.remove(&w) {
        return;
    }
    plugin_canvas::end_tools_where(
        ws,
        tab,
        planora_plugin_host::runtime::ToolEnd::Switched,
        |o| o == w,
    );
    plugin_canvas::sync_areas(ws);
    plugin_canvas::deliver(ws);
}

/// Die in diesem Bild gezeigten Fenster: (Fenster, Tab, Arbeitsbereich).
#[derive(Clone, Default)]
struct Shown(Vec<(egui::ViewportId, u64, WsRef)>);

fn shown_id() -> egui::Id {
    egui::Id::unique("planora-canvas-windows")
}

/// Tab und Arbeitsbereich der Fläche, die in diesem Bild im Fenster `viewport` stand (für die
/// Tasten, die dort ankamen).
pub fn window_of(ctx: &egui::Context, viewport: egui::ViewportId) -> Option<(u64, WsRef)> {
    ctx.data(|d| d.get_temp::<Shown>(shown_id()))?
        .0
        .into_iter()
        .find(|(v, ..)| *v == viewport)
        .map(|(_, tab, w)| (tab, w))
}

/// Zeigt die abgedockten Flächen des aktiven Tabs, jede im eigenen Fenster. Im Hauptfenster
/// aufrufen, nach dessen Arbeitsbereich und vor [`plugin_canvas::deliver`]. Ohne eigene Fenster
/// docken alle an.
pub fn show_all(ctx: &egui::Context, ws: &mut Workspace) {
    ctx.data_mut(|d| d.insert_temp(shown_id(), Shown::default()));
    let list: Vec<WsRef> = ws
        .active_tab()
        .state
        .canvas_ui
        .detached
        .iter()
        .copied()
        .collect();
    for w in list {
        if detach::can_detach(ctx) {
            show(ctx, ws, w);
        } else {
            dock(ws, w);
        }
    }
}

/// Das Fenster der Fläche von `w` im aktiven Tab: oben die Leiste des Arbeitsbereichs, darunter
/// die Fläche. Ein Befehl der Leiste läuft wie aus dem Werkzeugfeld; „Andocken“ und Schließen
/// docken an ([`dock`]). Während einer Skizze und in alten Versionen nur zum Ansehen.
pub fn show(ctx: &egui::Context, ws: &mut Workspace, w: WsRef) {
    let Some((plugin, id)) = name(w) else {
        dock(ws, w);
        return;
    };
    let Some(space) = ws
        .plugins
        .host
        .workspaces()
        .into_iter()
        .find(|s| s.plugin == plugin && s.id == id)
    else {
        dock(ws, w);
        return;
    };
    let p = place(w);
    let title = tr!("canvas-window-title", name = space.label.clone());
    let cmds = ws.plugins.host.commands();
    let dir = crate::plugin_tree::package_dir(&ws.plugins.host, &plugin);
    let shared = ws.plugins.document.canvas.clone();
    let tab = ws.active_tab().id;
    let enabled = !ws.active_tab().read_only && ws.active_tab().state.sketch_session.is_none();
    let free = enabled && ws.prompt.is_none();
    let ppp = ctx.pixels_per_point();
    // Erstes Abdocken: an der Stelle der freien Fläche des Hauptfensters (wie ein Feld).
    let origin = ctx
        .input(|i| i.viewport().inner_rect)
        .map_or(egui::Vec2::ZERO, |r| r.min.to_vec2());
    let start = crate::shell_panels::last_layout(ctx).map_or_else(
        || egui::Rect::from_min_size(egui::Pos2::ZERO, WINDOW_SIZE),
        |l| l.free,
    );
    let mut command = None;
    let state = &mut ws.active_tab_mut().state;
    let event = detach::with_state(ctx, |ds| {
        if ds.get(p).is_none() {
            ds.set(p, detach::to_physical(start.translate(origin), ppp));
        }
        let size = ds
            .get(p)
            .map_or(WINDOW_SIZE, |d| detach::to_points(d, ppp).size());
        let spec = WindowSpec {
            place: p,
            title: &title,
            inner_size: size,
            resizable: true,
            focus_on_open: true,
            closable: true,
            head: Head::Title,
        };
        let page = Page {
            shared: &shared,
            w,
            tab,
            space: &space,
            cmds: &cmds,
            dir: dir.as_ref(),
            enabled,
            free,
        };
        let (_, event) = detach::show_window(ctx, ds, spec, |ui| {
            if let Some(c) = contents(ui, state, &page) {
                command = Some(c);
            }
        });
        event
    })
    .unwrap_or(WindowEvent::None);
    ctx.data_mut(|d| {
        d.get_temp_mut_or_default::<Shown>(shown_id())
            .0
            .push((detach::viewport_id(p), tab, w));
    });
    if event != WindowEvent::None {
        dock(ws, w);
        ctx.request_repaint();
        return;
    }
    if let Some(c) = command {
        crate::plugin_document::run_command(ws, &plugin, &c);
    }
}

/// Was der Inhalt des Fensters braucht.
struct Page<'a> {
    shared: &'a CanvasShared,
    w: WsRef,
    tab: u64,
    space: &'a PluginWorkspace,
    cmds: &'a [PluginCommand],
    dir: Option<&'a PathBuf>,
    /// Eingaben an die Fläche (nicht in alten Versionen und während einer Skizze).
    enabled: bool,
    /// Befehle der Leiste (dazu: keine Rückfrage offen).
    free: bool,
}

/// Inhalt des Fensters; liefert den Befehl, den die Leiste gewählt hat.
fn contents(ui: &mut egui::Ui, state: &mut AppState, page: &Page) -> Option<String> {
    view::set_package_dir(ui.ctx(), page.dir.cloned());
    let mut chosen = None;
    egui::ScrollArea::horizontal()
        .id_salt(("planora-canvas-window-toolbar", page.w))
        .auto_shrink([false, true])
        .show(ui, |ui| {
            chosen = toolbar::show(ui, page.space, page.cmds, page.free);
        });
    ui.separator();
    let rest = ui.available_rect_before_wrap();
    ui.scope_builder(egui::UiBuilder::new().max_rect(rest), |ui| {
        // Die Statuszeile gehört dem Hauptfenster, solange der Zeiger nicht über dieser Fläche
        // steht.
        let before = state.canvas_ui.status.take();
        view::show_in(ui, state, page.shared, page.w, page.tab, page.enabled);
        if state.canvas_ui.status.is_none() {
            state.canvas_ui.status = before;
        }
    });
    chosen
}
