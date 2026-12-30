//! Die Fläche eines Plug-in-Arbeitsbereichs im eigenen Fenster (Plug-ins Etappe 3, Task 13), nach
//! dem Vorbild der übrigen abgedockten Plätze ([`crate::detach`], Platz [`Place::Canvas`]).
//!
//! Wie bei Feldern und Dialogen ist der Eintrag in [`crate::detach::DetachState`] unter
//! `canvas:<plug-in>/<arbeitsbereich>` das Merkmal „abgedockt“ und zugleich Lage und Größe: Er
//! steht in `config.json`, also öffnet die Fläche nach einem Neustart wieder abgedockt, sobald ihr
//! Plug-in läuft und der gemerkte Platz auf einem Bildschirm liegt; sonst bleibt sie zu und der
//! Eintrag bleibt. Der Bildschirm wird nur beim ersten Bild und bei geänderter Monitorliste
//! gefragt ([`detach::monitor_signature`]); verschwindet er unter einer abgedockten Fläche, dockt
//! sie an wie bei „Andocken“. Andocken entfernt den Eintrag. Abdocken ist eine
//! Einstellung der Oberfläche, keine Änderung am Dokument: kein Schritt, nichts in der Datei.
//!
//! Das Fenster zeigt die Leiste und die Fläche des Arbeitsbereichs im aktiven Tab, auch während
//! das Hauptfenster einen anderen Bereich zeigt; so sind zwei Flächen eines Plug-ins zugleich zu
//! sehen. [`CanvasUi::detached`] ist nur der in jedem Bild abgeleitete Stand ([`sync`]) für die
//! Teile ohne Abdock-Zustand (Meldungen an die Plug-ins, Ende der Werkzeuge, Umschalter).
//!
//! Die Ereignisse der Fläche gehen wie im Hauptfenster in die `outbox` des Tabs; Tasten, die die
//! Fläche nicht selbst liest, laufen am Ende des Bilds über denselben Verteiler wie im
//! Hauptfenster, mit Bereich „Fläche“ und den Befehlen dieses Arbeitsbereichs
//! ([`window_of`], `PlanoraApp::shortcuts_from_children`).
//!
//! [`CanvasUi::detached`]: super::tool::CanvasUi::detached

use super::registry::{WsRef, name};
use super::{toolbar, view};
use crate::detach::{self, DetachState, Head, Place, WindowEvent, WindowSpec};
use crate::drawing_state::WorkArea;
use crate::plugin_canvas::{self, CanvasShared};
use crate::state::AppState;
use crate::workspace::Workspace;
use planora_i18n::tr;
use planora_plugin_host::{PluginCommand, PluginWorkspace};
use planora_project::config::DetachedWindow;
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

/// Größe des Fensters, wenn nichts gemerkt ist und das Hauptfenster keine freie Fläche kennt.
const WINDOW_SIZE: egui::Vec2 = egui::vec2(900.0, 640.0);

/// Der Platz der Fläche von `w`.
pub fn place(w: WsRef) -> Place {
    Place::Canvas(w.0)
}

/// Steht `w` (nach dem Stand dieses Bilds, [`sync`]) in einem eigenen Fenster?
pub fn is_detached(state: &AppState, w: WsRef) -> bool {
    state.canvas_ui.detached.contains(&w)
}

/// Holt das Fenster von `w` nach vorn.
pub fn raise(ctx: &egui::Context, w: WsRef) {
    ctx.send_viewport_cmd_to(detach::viewport_id(place(w)), egui::ViewportCommand::Focus);
}

/// Arbeitet auf dem Abdock-Zustand: im Bild auf dem an `ctx` verliehenen, sonst (zwischen den
/// Bildern) auf dem des Arbeitsbereichs.
fn with_detach<R>(
    ctx: &egui::Context,
    ws: &mut Workspace,
    f: impl FnOnce(&mut DetachState) -> R,
) -> R {
    if detach::is_installed(ctx) {
        let mut f = Some(f);
        if let Some(r) = detach::with_state(ctx, |ds| (f.take().expect("einmal"))(ds)) {
            return r;
        }
        return (f.take().expect("nicht gelaufen"))(&mut ws.detach);
    }
    f(&mut ws.detach)
}

/// Was die Prüfung der Monitore zuletzt ergab ([`detached_now`]), im Gedächtnis des Kontexts.
#[derive(Clone, Default)]
struct ScreenMemo {
    /// Die Liste der Monitore bei der letzten Prüfung ([`detach::monitor_signature`]); `None`
    /// vor der ersten.
    signature: Option<u64>,
    /// Die Flächen mit gemerktem Platz, die angedockt blieben, mit dem Platz, der geprüft wurde
    /// (der Platz lag auf keinem Bildschirm): Sie werden erst bei neuer Monitorliste oder neuem
    /// Platz noch einmal gefragt.
    judged: BTreeMap<WsRef, DetachedWindow>,
}

fn memo_id() -> egui::Id {
    egui::Id::unique("planora-canvas-screen-memo")
}

/// Die Flächen, die gerade abgedockt sind: laufende Arbeitsbereiche mit einem Eintrag, dessen
/// Platz auf einem Bildschirm liegt (ohne eigene Fenster keine), und die, die gerade ihren
/// Bildschirm verloren haben (abgedockt im letzten Bild, jetzt auf keinem Bildschirm mehr).
///
/// Der Bildschirm wird nicht in jedem Bild je Fläche gefragt (E3-048), sondern nur, wenn sich die
/// Liste der Monitore geändert hat ([`detach::monitor_signature`]), beim ersten Bild, und wenn ein
/// angedockter Eintrag einen neuen Platz hat. Was abgedockt war und noch auf einem Bildschirm
/// liegt, bleibt es.
fn detached_now(ctx: &egui::Context, ws: &mut Workspace) -> (BTreeSet<WsRef>, Vec<WsRef>) {
    if !detach::can_detach(ctx) {
        return (BTreeSet::new(), Vec::new());
    }
    let alive: Vec<WsRef> = plugin_canvas::running_workspaces(ws)
        .into_iter()
        .map(|(w, _)| w)
        .collect();
    let signature = detach::monitor_signature();
    let memo = ctx
        .data(|d| d.get_temp::<ScreenMemo>(memo_id()))
        .unwrap_or_default();
    let changed = memo.signature != Some(signature);
    let before = ws.active_tab().state.canvas_ui.detached.clone();
    let mut next = ScreenMemo {
        signature: Some(signature),
        judged: BTreeMap::new(),
    };
    let (mut now, mut lost) = (BTreeSet::new(), Vec::new());
    with_detach(ctx, ws, |ds| {
        for w in alive {
            let Some(saved) = ds.get(place(w)) else {
                continue;
            };
            let was = before.contains(&w);
            let known = !changed && (was || memo.judged.get(&w) == Some(&saved));
            let detached = if known {
                was
            } else {
                detach::should_detach(Some(saved), detach::on_screen).is_some()
            };
            match (detached, was) {
                (true, _) => {
                    now.insert(w);
                }
                (false, true) => lost.push(w),
                (false, false) => {
                    next.judged.insert(w, saved);
                }
            }
        }
    });
    ctx.data_mut(|d| d.insert_temp(memo_id(), next));
    (now, lost)
}

/// Je Bild, vor den Feldern und dem Arbeitsbereich: leitet [`CanvasUi::detached`] aller Tabs aus
/// dem Abdock-Zustand ab (beim Start und wenn ein Plug-in später startet, öffnen so die gemerkten
/// Fenster). Zeigt das Hauptfenster eine abgedockte Fläche, wechselt es wie beim Abdocken. Eine
/// Fläche, deren Bildschirm verschwunden ist, dockt an wie bei „Andocken“ ([`dock`]): ihr
/// Werkzeug endet mit `tool-ended(switched)`.
///
/// [`CanvasUi::detached`]: super::tool::CanvasUi::detached
pub fn sync(ctx: &egui::Context, ws: &mut Workspace) {
    let (now, lost) = detached_now(ctx, ws);
    for w in lost {
        dock(ctx, ws, w);
    }
    if ws.tabs.iter().all(|t| t.state.canvas_ui.detached == now) {
        return;
    }
    for t in &mut ws.tabs {
        t.state.canvas_ui.detached.clone_from(&now);
    }
    if let WorkArea::Plugin(w) = ws.active_tab().state.drawing_ui.area
        && now.contains(&w)
    {
        let to = other_area(ws, w);
        plugin_canvas::switch_area(ws, to);
    } else {
        plugin_canvas::sync_areas(ws);
        plugin_canvas::deliver(ws);
    }
}

/// Dockt die Fläche von `w` ab: ab dem nächsten Bild steht sie im eigenen Fenster, an der
/// gemerkten Stelle, wenn die auf einem Bildschirm liegt, sonst an der Stelle der freien Fläche
/// des Hauptfensters (wie ein Feld). War sie der Bereich des Hauptfensters, wechselt das
/// Hauptfenster auf einen anderen Arbeitsbereich desselben Plug-ins (der nicht abgedockt ist),
/// sonst auf „Konstruktion“; ihr Werkzeug läuft im Fenster weiter. Ist sie schon abgedockt, kommt
/// ihr Fenster nach vorn. Ohne eigene Fenster (eingebettete Viewports) geschieht nichts.
pub fn detach(ctx: &egui::Context, ws: &mut Workspace, w: WsRef) {
    if !detach::can_detach(ctx) || name(w).is_none() {
        return;
    }
    if is_detached(&ws.active_tab().state, w) {
        raise(ctx, w);
        return;
    }
    let start = start_rect(ctx);
    let p = place(w);
    with_detach(ctx, ws, |ds| {
        if detach::should_detach(ds.get(p), detach::on_screen).is_none() {
            ds.set(p, start);
        }
    });
    sync(ctx, ws);
    ctx.request_repaint();
}

/// Lage beim ersten Abdocken (physische Pixel): die freie Fläche des Hauptfensters.
fn start_rect(ctx: &egui::Context) -> planora_project::config::DetachedWindow {
    let origin = ctx
        .input(|i| i.viewport().inner_rect)
        .map_or(egui::Vec2::ZERO, |r| r.min.to_vec2());
    let rect = crate::shell_panels::last_layout(ctx).map_or_else(
        || egui::Rect::from_min_size(egui::Pos2::ZERO, WINDOW_SIZE),
        |l| l.free,
    );
    detach::to_physical(rect.translate(origin), ctx.pixels_per_point())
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

/// Dockt die Fläche von `w` wieder an (Knopf „Andocken“ oder Schließen): der Eintrag im
/// Abdock-Zustand entfällt (wie bei den Feldern), das Fenster schließt, ein Werkzeug darin endet
/// mit `tool-ended(switched)`; die Fläche bleibt über den Umschalter erreichbar.
pub fn dock(ctx: &egui::Context, ws: &mut Workspace, w: WsRef) {
    with_detach(ctx, ws, |ds| ds.undock(place(w)));
    let tab = ws.active_tab().id;
    let was = ws
        .tabs
        .iter()
        .any(|t| t.state.canvas_ui.detached.contains(&w));
    for t in &mut ws.tabs {
        t.state.canvas_ui.detached.remove(&w);
    }
    if !was {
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
/// aufrufen, nach dessen Arbeitsbereich und vor [`plugin_canvas::deliver`].
pub fn show_all(ctx: &egui::Context, ws: &mut Workspace) {
    ctx.data_mut(|d| d.insert_temp(shown_id(), Shown::default()));
    if !detach::can_detach(ctx) {
        return;
    }
    let list: Vec<WsRef> = ws
        .active_tab()
        .state
        .canvas_ui
        .detached
        .iter()
        .copied()
        .collect();
    for w in list {
        show(ctx, ws, w);
    }
}

/// Das Fenster der Fläche von `w` im aktiven Tab: oben die Leiste des Arbeitsbereichs, darunter
/// die Fläche. Ein Befehl der Leiste läuft wie aus dem Werkzeugfeld; „Andocken“ und Schließen
/// docken an ([`dock`]). Während einer Skizze und in alten Versionen nur zum Ansehen.
pub fn show(ctx: &egui::Context, ws: &mut Workspace, w: WsRef) {
    let Some((plugin, id)) = name(w) else {
        dock(ctx, ws, w);
        return;
    };
    let Some(space) = ws
        .plugins
        .host
        .workspaces()
        .into_iter()
        .find(|s| s.plugin == plugin && s.id == id)
    else {
        dock(ctx, ws, w);
        return;
    };
    let p = place(w);
    let title = tr!("canvas-window-title", name = space.label.clone());
    let cmds = ws.plugins.host.commands();
    let icons = toolbar::command_icons(ws, &space, &cmds);
    let dir = crate::plugin_tree::package_dir(&ws.plugins.host, &plugin);
    let shared = ws.plugins.document.canvas.clone();
    let tab = ws.active_tab().id;
    let enabled = !ws.active_tab().read_only && ws.active_tab().state.sketch_session.is_none();
    let free = enabled && ws.prompt.is_none();
    let ppp = ctx.pixels_per_point();
    let mut command = None;
    let state = &mut ws.active_tab_mut().state;
    let event = detach::with_state(ctx, |ds| {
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
            icons: &icons,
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
        dock(ctx, ws, w);
        ctx.request_repaint();
        return;
    }
    if let Some(c) = command {
        let ctx = planora_plugin_host::runtime::CommandContext {
            workspace: Some(id.clone()),
            target: None,
        };
        crate::plugin_document::run_command_in(ws, &plugin, &c, ctx);
    }
}

/// Was der Inhalt des Fensters braucht.
struct Page<'a> {
    shared: &'a CanvasShared,
    w: WsRef,
    tab: u64,
    space: &'a PluginWorkspace,
    cmds: &'a [PluginCommand],
    icons: &'a toolbar::CommandIcons,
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
            // Sonst reichten die Trennstriche zwischen den Gruppen bis zum unteren Rand des
            // Fensters und nähmen der Zeichenfläche den ganzen Platz.
            ui.set_max_height(toolbar::height(ui));
            chosen = toolbar::show(ui, page.space, page.cmds, page.icons, page.free);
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
