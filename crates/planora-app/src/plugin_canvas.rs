//! Die Zeichenflächen der Plug-ins im laufenden Programm (Plug-ins Etappe 3, Task 6): je Tab und
//! Arbeitsbereich ein [`CanvasStore`], gefüllt aus den Aufrufen `canvas.*` des Plug-ins.
//!
//! Wie bei den Dokumentdiensten ([`crate::plugin_document`]) ruft der Host [`HostServices`]
//! synchron aus einem Aufruf des Plug-ins heraus, während der Arbeitsbereich belegt ist. Darum
//! liegt der Stand hinter einem `Arc<Mutex<…>>` ([`CanvasShared`]), den Arbeitsbereich und
//! Dienste teilen. Der Mutex wird nie über einen Aufruf des Plug-ins hinweg gehalten.
//!
//! Ziel eines Aufrufs ist immer der aktive Tab ([`CanvasShared::set_active_tab`], gesetzt von
//! [`crate::plugin_document::sync`]). Die Speicher sind reiner Zwischenspeicher: nie im
//! `Snapshot`, nie in der Datei.
//!
//! Die Ereignisse der Fläche ans Plug-in (Task 9) sammelt [`crate::canvas::tool`] je Tab in der
//! `outbox`; [`deliver`] stellt sie zu, [`end_tools`] beendet laufende Werkzeuge (Befehl,
//! Rückgängig, Tab-Wechsel).

use crate::canvas::registry::{WsRef, intern, name};
use crate::canvas::store::{CanvasError, CanvasStore, LayerColor, LayerInfo};
use crate::canvas::tooltip::TooltipCache;
use crate::drawing_state::WorkArea;
use crate::msg::Msg;
use crate::plugins::MessageOrigin;
use crate::workspace::Workspace;
use planora_i18n::tr;
use planora_plugin_api::draw::ColorRole as DrawRole;
use planora_plugin_host::EntryState;
use planora_plugin_host::canvas::{CanvasCall, CanvasMode};
use planora_plugin_host::runtime::{
    CanvasEvent, ClipTarget, ColorRole, CommandContext, LayerColor as HostColor,
    LayerInfo as HostLayer, MenuKind, ToolEnd,
};
use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::sync::{Arc, Mutex, MutexGuard};

/// Der gemeinsame Stand: der aktive Tab, die Speicher je (Tab, Arbeitsbereich) und der Hinweis am
/// Zeiger je Plug-in (schon übersetzt).
#[derive(Default)]
pub struct CanvasBridge {
    pub active_tab: Option<u64>,
    pub stores: HashMap<(u64, WsRef), CanvasStore>,
    pub cursor_hint: BTreeMap<String, String>,
    /// Die Antworten auf `tooltip` je Tab ([`crate::canvas::tooltip`]).
    pub tooltips: HashMap<u64, TooltipCache>,
    /// Die Beschriftung der Arbeitsbereiche, wie sie zuletzt zu sehen waren
    /// ([`CanvasShared::remember_labels`]): Fällt ein Arbeitsbereich aus, nennt die Meldung seinen
    /// Namen, den der Host dann nicht mehr kennt.
    pub labels: HashMap<WsRef, String>,
}

/// Der Stand, geteilt zwischen Arbeitsbereich und Diensten.
#[derive(Clone, Default)]
pub struct CanvasShared(Arc<Mutex<CanvasBridge>>);

fn role(r: ColorRole) -> DrawRole {
    match r {
        ColorRole::Foreground => DrawRole::Foreground,
        ColorRole::Muted => DrawRole::Muted,
        ColorRole::Selection => DrawRole::Selection,
        ColorRole::Highlight => DrawRole::Highlight,
        ColorRole::Grid => DrawRole::Grid,
        ColorRole::Warning => DrawRole::Warning,
        ColorRole::Error => DrawRole::Error,
    }
}

/// Die Ebene des Hosts als Ebene des Speichers. `rgba` ist wie im Byteformat der Elemente
/// ([`planora_plugin_api::draw`]) die Zahl der Bytes R, G, B, A in dieser Reihenfolge
/// (little-endian: R ist das niedrigste Byte). `label` bleibt der Schlüssel; übersetzt wird beim
/// Anzeigen.
fn layer_info(l: HostLayer) -> LayerInfo {
    LayerInfo {
        id: l.id,
        label: l.label_key,
        order: l.order,
        visible: l.visible,
        selectable: l.selectable,
        color: match l.color {
            HostColor::Role(r) => LayerColor::Role(role(r)),
            HostColor::Rgba(v) => LayerColor::Rgba(v.to_le_bytes()),
        },
    }
}

impl CanvasShared {
    fn lock(&self) -> MutexGuard<'_, CanvasBridge> {
        // Ein Abbruch mitten in einer Änderung lässt nur Zwischenspeicher zurück.
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Merkt die Beschriftungen der laufenden Arbeitsbereiche (je Bild aus `sync_areas`).
    pub fn remember_labels(&self, list: &[(WsRef, String)]) {
        let mut b = self.lock();
        for (w, label) in list {
            if b.labels.get(w) != Some(label) {
                b.labels.insert(*w, label.clone());
            }
        }
    }

    /// Die zuletzt gemerkte Beschriftung des Arbeitsbereichs `w`.
    pub fn label_of(&self, w: WsRef) -> Option<String> {
        self.lock().labels.get(&w).cloned()
    }

    /// Setzt den Tab, an den die Aufrufe der Plug-ins gehen.
    pub fn set_active_tab(&self, tab: u64) {
        self.lock().active_tab = Some(tab);
    }

    /// Vergisst alle Speicher eines geschlossenen Tabs.
    pub fn forget_tab(&self, tab: u64) {
        let mut b = self.lock();
        b.stores.retain(|(t, _), _| *t != tab);
        b.tooltips.remove(&tab);
        if b.active_tab == Some(tab) {
            b.active_tab = None;
        }
    }

    /// Arbeitet auf dem Speicher von (Tab, Arbeitsbereich); er entsteht bei Bedarf leer.
    pub fn with_store<T>(&self, tab: u64, w: WsRef, f: impl FnOnce(&mut CanvasStore) -> T) -> T {
        f(self.lock().stores.entry((tab, w)).or_default())
    }

    /// Beendet die laufenden Werkzeuge der Arbeitsbereiche im Tab `tab`, für die `which` gilt
    /// (`tool = false`), und nennt ihre Arbeitsbereiche (aufsteigend).
    pub fn take_tools(&self, tab: u64, which: impl Fn(WsRef) -> bool) -> Vec<WsRef> {
        let mut b = self.lock();
        let mut out: Vec<WsRef> = b
            .stores
            .iter_mut()
            .filter(|((t, w), s)| *t == tab && s.tool && which(*w))
            .map(|((_, w), s)| {
                s.tool = false;
                *w
            })
            .collect();
        out.sort();
        out
    }

    /// Läuft im Tab `tab` ein Werkzeug auf einer Fläche des Plug-ins `plugin`?
    pub fn tool_running(&self, tab: u64, plugin: &str) -> bool {
        self.lock()
            .stores
            .iter()
            .any(|((t, w), s)| *t == tab && s.tool && name(*w).is_some_and(|(p, _)| p == plugin))
    }

    /// Die gemerkte Antwort auf `tooltip` für das Element `id`: `None` noch nicht gefragt,
    /// `Some(None)` kein Tooltip.
    pub fn tooltip_peek(&self, tab: u64, w: WsRef, id: u64) -> Option<Option<String>> {
        self.lock().tooltips.get(&tab)?.peek(w, id).cloned()
    }

    /// Antwort auf `tooltip` aus dem Speicher oder über `fetch` (einmal je Kennung bis zum
    /// Leeren). Der Mutex wird während `fetch` nicht gehalten: das Plug-in darf in seinem Aufruf
    /// Dienste der Fläche rufen.
    pub fn tooltip(
        &self,
        tab: u64,
        w: WsRef,
        id: u64,
        fetch: impl FnOnce() -> Option<String>,
    ) -> Option<String> {
        if let Some(answer) = self.tooltip_peek(tab, w, id) {
            return answer;
        }
        let print = |b: &CanvasBridge| {
            let s = b.stores.get(&(tab, w))?;
            let (l, e) = s.element(id)?;
            Some(crate::canvas::tooltip::fingerprint(&l.info.id, e))
        };
        let before = print(&self.lock());
        let answer = fetch();
        let mut b = self.lock();
        // Gemerkt wird nur eine Antwort zum jetzigen Inhalt: Hat das Plug-in das Element während
        // der Frage geändert (oder gibt es keines), wird beim nächsten Mal neu gefragt.
        if let Some(p) = before
            && print(&b) == Some(p)
        {
            b.tooltips
                .entry(tab)
                .or_default()
                .insert(w, id, answer.clone(), p);
        }
        answer
    }

    /// Leert die gemerkten Tooltips ganz (die Umgebung hat gewechselt: Design, Einheit, Sprache;
    /// Task 11 ruft es bei `on-environment`).
    pub fn clear_tooltips(&self) {
        self.lock()
            .tooltips
            .values_mut()
            .for_each(TooltipCache::clear);
    }

    /// Leert die gemerkten Tooltips des Arbeitsbereichs `w` in allen Tabs (Bereichswechsel).
    pub fn forget_tooltips(&self, w: WsRef) {
        self.lock()
            .tooltips
            .values_mut()
            .for_each(|c| c.forget_workspace(w));
    }

    /// Leert die gemerkten Tooltips aller Arbeitsbereiche von `plugin` (es wurde gestoppt oder
    /// hat eine neue Instanz).
    pub fn forget_plugin_tooltips(&self, plugin: &str) {
        for w in crate::canvas::registry::refs_of(plugin) {
            self.forget_tooltips(w);
        }
    }

    /// Der Hinweis am Zeiger, den `plugin` zuletzt gesetzt hat.
    pub fn cursor_hint(&self, plugin: &str) -> Option<String> {
        self.lock().cursor_hint.get(plugin).cloned()
    }

    /// Setzt einen Aufruf des Plug-ins `plugin` im aktiven Tab um.
    pub fn apply(&self, plugin: &str, call: CanvasCall) -> Result<(), String> {
        let mut guard = self.lock();
        let b = &mut *guard;
        let Some(tab) = b.active_tab else {
            return Err(tr!("plugin-doc-none"));
        };
        // Der Speicher des Arbeitsbereichs im aktiven Tab (legt ihn beim ersten Mal an).
        macro_rules! store {
            ($workspace:expr) => {
                b.stores
                    .entry((tab, intern(plugin, &$workspace)))
                    .or_default()
            };
        }
        let r: Result<(), CanvasError> = match call {
            CanvasCall::Upsert {
                workspace,
                layer,
                elements,
            } => {
                // Nur Antworten zu Elementen mit anderem Inhalt vergessen: Ein Plug-in, das alles
                // unverändert neu schreibt, lässt den Tooltip stehen (E4-023).
                let w = intern(plugin, &workspace);
                if let Some(c) = b.tooltips.get_mut(&tab) {
                    c.forget_changed(w, &layer, &elements);
                }
                store!(workspace).upsert(&layer, elements)
            }
            CanvasCall::Remove {
                workspace,
                layer,
                ids,
            } => {
                if let Some(c) = b.tooltips.get_mut(&tab) {
                    c.forget(intern(plugin, &workspace), &ids);
                }
                store!(workspace).remove(&layer, &ids);
                Ok(())
            }
            CanvasCall::ClearLayer { workspace, layer } => {
                if let Some(c) = b.tooltips.get_mut(&tab) {
                    c.forget_workspace(intern(plugin, &workspace));
                }
                store!(workspace).clear_layer(&layer);
                Ok(())
            }
            CanvasCall::SetLayers { workspace, layers } => {
                if let Some(c) = b.tooltips.get_mut(&tab) {
                    c.forget_workspace(intern(plugin, &workspace));
                }
                store!(workspace).set_layers(layers.into_iter().map(layer_info).collect())
            }
            CanvasCall::SetSnapPoints {
                workspace,
                layer,
                points,
            } => store!(workspace).set_snap_points(&layer, points),
            CanvasCall::SetDragLayer { workspace, ids } => {
                store!(workspace).set_drag_layer(&ids);
                Ok(())
            }
            CanvasCall::SetSelection { workspace, ids } => {
                store!(workspace).set_selection(&ids);
                Ok(())
            }
            CanvasCall::FitView { workspace } => {
                store!(workspace).fit_pending = true;
                Ok(())
            }
            CanvasCall::SetGrid { workspace, spacing } => store!(workspace).set_grid(spacing),
            CanvasCall::WantHover { workspace, on } => {
                store!(workspace).hover = on;
                Ok(())
            }
            CanvasCall::BeginTool { workspace } => {
                store!(workspace).tool = true;
                Ok(())
            }
            CanvasCall::EndTool { workspace } => {
                store!(workspace).tool = false;
                Ok(())
            }
            // Der Hinweis gehört zum Plug-in, nicht zu einem Arbeitsbereich.
            CanvasCall::SetCursorHint { text } => {
                match text {
                    Some(t) => b.cursor_hint.insert(plugin.to_string(), t),
                    None => b.cursor_hint.remove(plugin),
                };
                Ok(())
            }
        };
        r.map_err(|e| Msg::from(e).text())
    }
}

/// Beendet die laufenden Werkzeuge im Tab `tab` mit `end`: `tool = false`, was ihr Arbeitsbereich
/// noch bekommen sollte, entfällt, und `tool-ended(end)` kommt in die `outbox` des Tabs –
/// `cancelled` (Rückgängig, Tab-Wechsel) nur lesend, damit der Abbruch nichts hinterlässt.
/// Zugestellt wird mit [`deliver`]. Ein laufendes Ziehen im Tab bricht still ab (Befehl,
/// Rückgängig und Tab-Wechsel sind Abbruch wie Esc). Gibt an, ob ein Werkzeug lief.
pub fn end_tools(ws: &mut Workspace, tab: u64, end: ToolEnd) -> bool {
    end_tools_where(ws, tab, end, |_| true)
}

/// Wie [`end_tools`], nur für die Arbeitsbereiche, für die `which` gilt (die übrigen, etwa die
/// Fläche in einem eigenen Fenster, arbeiten weiter). Gibt an, ob ein Werkzeug lief.
pub fn end_tools_where(
    ws: &mut Workspace,
    tab: u64,
    end: ToolEnd,
    which: impl Fn(WsRef) -> bool,
) -> bool {
    let ended = ws.plugins.document.canvas.take_tools(tab, &which);
    let any = !ended.is_empty();
    if any {
        // Bearbeitete ein Plug-in mit diesem Werkzeug seinen Körper, endet das Bearbeiten
        // (Ruling F2).
        crate::plugin_bodies::settle_edits(ws);
    }
    let Some(i) = ws.tab_index(tab) else {
        return any;
    };
    for (_, v) in ws.tabs[i]
        .state
        .canvas_ui
        .views
        .iter_mut()
        .filter(|(w, _)| which(**w))
    {
        v.cancel_drag();
    }
    if ended.is_empty() {
        return false;
    }
    let mode = if matches!(end, ToolEnd::Cancelled) {
        CanvasMode::ReadOnly
    } else {
        CanvasMode::Write
    };
    // Es entfallen nur die Ereignisse des Werkzeugs; Ansicht und Auswahl hat das Plug-in noch
    // nicht erfahren und bekommt sie weiter (E3-033). Nach `cancelled` nur lesend: Ein `commit`
    // darin hinterließe sonst nach dem Abbruch doch einen Schritt.
    let outbox = &mut ws.tabs[i].state.canvas_ui.outbox;
    outbox.retain_mut(|(w, e, m)| {
        if !ended.contains(w) {
            return true;
        }
        if mode == CanvasMode::ReadOnly {
            *m = CanvasMode::ReadOnly;
        }
        survives_tool_end(e)
    });
    outbox.extend(
        ended
            .into_iter()
            .map(|w| (w, CanvasEvent::ToolEnded(end), mode)),
    );
    true
}

/// Gehört das wartende Ereignis nicht dem Werkzeug, sondern der Fläche: Auswahl und Ansicht
/// haben sich geändert, oder der Arbeitsbereich wurde gezeigt oder verlassen.
fn survives_tool_end(e: &CanvasEvent) -> bool {
    matches!(
        e,
        CanvasEvent::SelectionChanged(_)
            | CanvasEvent::ViewChanged(_)
            | CanvasEvent::WorkspaceActivated
            | CanvasEvent::WorkspaceDeactivated
    )
}

/// Ein Befehl des Programms (etwa über eine Taste) beendet die laufenden Werkzeuge im Tab `tab`
/// (dem Tab des Fensters, aus dem die Taste kam, auch einer Fläche im eigenen Fenster) wie ein
/// anderes Werkzeugkürzel in der Skizze: `tool-ended(switched)` (schreibend), sofort zugestellt,
/// damit das Plug-in sein Ergebnis noch vor dem Befehl übernehmen kann. Ohne Werkzeug tut es
/// nichts.
pub fn switch_tools(ws: &mut Workspace, tab: u64) {
    end_tools(ws, tab, ToolEnd::Switched);
    deliver(ws);
}

/// Was Strg+C, Strg+X und Strg+V an ein Plug-in schicken (`on-copy`, `on-cut`, `on-paste`).
#[derive(Clone, Debug, PartialEq)]
pub enum Clip {
    Copy,
    Cut,
    /// Der Text der Systemzwischenablage.
    Paste(String),
}

/// Schickt Kopieren, Ausschneiden oder Einfügen an das Plug-in der Fläche, die im aktiven Tab den
/// Tastaturfokus hat (`had_focus`) oder die im eigenen Fenster ([`Workspace::clip_canvas`]); ohne
/// sie tut es nichts (Dialoge siehe [`crate::plugins::Plugins`]). Das Plug-in darf dabei in
/// die Zwischenablage schreiben und wie bei einem Ereignis der Fläche das Dokument ändern (ein
/// Schritt).
pub fn clipboard(ws: &mut Workspace, clip: Clip) {
    // Eine Fläche im eigenen Fenster hat der Aufrufer schon als fokussiert erkannt; sonst die
    // gezeigte Fläche (ob die Taste ihr gehört, entscheidet der Verteiler: Fokus der Fläche oder
    // kein anderer Fokus, [`crate::keymap::clipboard_keys::canvas_clip_free`]).
    if let Some(w) = ws.clip_canvas.or_else(|| clip_target(ws)) {
        clipboard_to(ws, w, clip);
    }
}

/// Die Fläche, für die Kopieren, Ausschneiden und Einfügen gelten (Tasten und Menü
/// „Bearbeiten“): die gezeigte Fläche des aktiven Tabs, wenn ihr Plug-in läuft und die
/// Zwischenablage kennt; ihren Tastaturfokus braucht es nicht (Handtest F6).
pub fn clip_target(ws: &Workspace) -> Option<WsRef> {
    let w = ws.active_tab().state.canvas_workspace()?;
    let (plugin, _) = name(w)?;
    ws.plugins.has_clipboard(&plugin).then_some(w)
}

/// „Bearbeiten → Einfügen“ in der Fläche `w`: fragt den Text der Systemzwischenablage an; er
/// kommt in einem der nächsten Bilder als `Event::Paste` ([`take_menu_paste`]).
pub fn request_menu_paste(ctx: &egui::Context, ws: &mut Workspace, w: WsRef) {
    ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaste);
    ws.menu_paste = Some((w, MENU_PASTE_FRAMES));
}

/// So viele Bilder wartet „Bearbeiten → Einfügen“ auf den Text (leere Zwischenablage: es kommt
/// keiner).
const MENU_PASTE_FRAMES: u8 = 10;

/// Nimmt den angefragten Text von „Bearbeiten → Einfügen“ aus der Eingabe dieses Bilds und fügt
/// ihn in die Fläche ein (ein Schritt); vor den Tasten, damit er nicht noch einmal als Strg+V
/// zählt. Genommen wird nur das erste `Event::Paste` nach der Anfrage, und nur, solange niemand
/// tippt (sonst gehört es dem Textfeld, und die Anfrage verfällt). Kommt keines, wartet es
/// höchstens [`MENU_PASTE_FRAMES`] Bilder; eine leere Zwischenablage meldet nichts.
pub fn take_menu_paste(ctx: &egui::Context, ws: &mut Workspace) {
    let Some((w, left)) = ws.menu_paste.take() else {
        return;
    };
    if crate::viewport::typing(ctx) {
        return;
    }
    let text = ctx.input_mut(|i| {
        let at = i
            .events
            .iter()
            .position(|e| matches!(e, egui::Event::Paste(_)))?;
        match i.events.remove(at) {
            egui::Event::Paste(t) => Some(t),
            _ => None,
        }
    });
    match text {
        Some(t) => clipboard_to(ws, w, Clip::Paste(t)),
        None if left > 1 => ws.menu_paste = Some((w, left - 1)),
        None => {}
    }
}

/// Schickt Kopieren, Ausschneiden oder Einfügen an das Plug-in der Fläche `w` im aktiven Tab
/// (Tasten und Menü „Bearbeiten“ gehen beide hierher).
pub fn clipboard_to(ws: &mut Workspace, w: WsRef, clip: Clip) {
    let tab = ws.active_tab().id;
    let Some((plugin, workspace)) = name(w) else {
        return;
    };
    let target = ClipTarget::Canvas(workspace);
    crate::plugin_document::publish_tab(ws, tab);
    match clip {
        Clip::Copy => ws.plugins.host.copy(&plugin, target),
        Clip::Cut => ws.plugins.host.cut(&plugin, target),
        Clip::Paste(text) => ws.plugins.host.paste(&plugin, target, &text),
    }
    crate::plugin_document::apply_commits(ws);
}

/// Die Arbeitsbereiche der laufenden Plug-ins als (Griff, Beschriftung) in der Reihenfolge des
/// Hosts ([`planora_plugin_host::PluginHost::workspaces`]).
pub fn running_workspaces(ws: &Workspace) -> Vec<(WsRef, String)> {
    ws.plugins
        .host
        .workspaces()
        .into_iter()
        .map(|w| (intern(&w.plugin, &w.id), w.label))
        .collect()
}

/// Die Arbeitsbereiche der laufenden Plug-ins für den Umschalter, mit dem Symbol aus dem Paket
/// (`icons/<Schlüssel>`, Varianten für dunkel und hohe DPI wählt das Zeichnen), wenn es eines gibt.
pub fn switcher_spaces(ws: &Workspace) -> Vec<crate::workarea_switcher::Space> {
    let host = &ws.plugins.host;
    host.workspaces()
        .into_iter()
        .map(|w| {
            let icon = w
                .icon
                .as_deref()
                .and_then(|key| ws.plugins.icons.get(host, &w.plugin, key));
            crate::workarea_switcher::Space {
                ws: intern(&w.plugin, &w.id),
                label: w.label,
                icon,
            }
        })
        .collect()
}

/// Wechselt den Arbeitsbereich des aktiven Tabs auf `to`: ein laufendes Werkzeug endet mit
/// `tool-ended(switched)` (außer in den Flächen in eigenen Fenstern, die bleiben zu sehen), der
/// alte Plug-in-Arbeitsbereich bekommt `workspace-deactivated`, der neue `workspace-activated`
/// (zugestellt wie die übrigen Ereignisse der Fläche). Eine Zeichnung in `to` wird mit
/// [`crate::drawing_state::DrawingUi::show_drawing`] gezeigt.
pub fn switch_area(ws: &mut Workspace, to: WorkArea) {
    let tab = ws.active_tab().id;
    if ws.active_tab().state.drawing_ui.area == to {
        return;
    }
    let detached = ws.active_tab().state.canvas_ui.detached.clone();
    end_tools_where(ws, tab, ToolEnd::Switched, |w| !detached.contains(&w));
    // Die gemerkten Tooltips der Fläche, die man verlässt, gelten nicht weiter.
    if let WorkArea::Plugin(old) = ws.active_tab().state.drawing_ui.area {
        ws.plugins.document.canvas.forget_tooltips(old);
    }
    // Ein offenes Kontextmenü gehört zur Fläche, die man verlässt. (Wechselt der Bereich auf
    // anderem Weg, schließt es [`announce`].)
    for v in ws.active_tab_mut().state.canvas_ui.views.values_mut() {
        v.menu = None;
    }
    let ui = &mut ws.active_tab_mut().state.drawing_ui;
    match to {
        WorkArea::Drawing(id) => ui.show_drawing(id),
        other => ui.area = other,
    }
    announce(ws);
    deliver(ws);
}

/// Meldet in jedem Tab, dessen sichtbare Plug-in-Arbeitsbereiche (der Bereich des Hauptfensters
/// und die Flächen in eigenen Fenstern) sich gegen die letzte Meldung geändert haben,
/// `workspace-deactivated` (nicht mehr zu sehen) und `workspace-activated` (neu zu sehen), wenn
/// der Arbeitsbereich noch läuft. Ein Arbeitsbereich, der nur vom Hauptfenster in sein eigenes
/// Fenster wechselt, bleibt zu sehen und bekommt nichts.
fn announce(ws: &mut Workspace) {
    let alive: Vec<WsRef> = running_workspaces(ws).into_iter().map(|(w, _)| w).collect();
    for t in &mut ws.tabs {
        let now = match t.state.drawing_ui.area {
            WorkArea::Plugin(w) => Some(w),
            _ => None,
        };
        let ui = &mut t.state.canvas_ui;
        if ui.announced == now && ui.announced_detached == ui.detached {
            continue;
        }
        // Die Fläche im Hauptfenster, die nicht mehr zu sehen ist (auf welchem Weg der Bereich auch
        // wechselte): Ihr offenes Kontextmenü und ihr gemerkter Tastenfokus gelten nicht weiter
        // (sonst stünde das Menü beim Zurückkehren wieder da, und Esc ginge ohne Fokus an die
        // Fläche).
        if ui.announced != now
            && let Some(v) = ui.announced.and_then(|old| ui.views.get_mut(&old))
        {
            v.menu = None;
            v.context_ask = None;
            v.had_focus = false;
        }
        let seen = |main: Option<WsRef>, windows: &BTreeSet<WsRef>| -> BTreeSet<WsRef> {
            windows.iter().copied().chain(main).collect()
        };
        let before = seen(ui.announced, &ui.announced_detached);
        let after = seen(now, &ui.detached);
        for old in before.difference(&after).filter(|o| alive.contains(o)) {
            ui.outbox
                .push((*old, CanvasEvent::WorkspaceDeactivated, CanvasMode::Write));
        }
        for new in after.difference(&before).filter(|n| alive.contains(n)) {
            ui.outbox
                .push((*new, CanvasEvent::WorkspaceActivated, CanvasMode::Write));
        }
        ui.announced = now;
        ui.announced_detached.clone_from(&ui.detached);
    }
}

/// Je Bild: Ein Arbeitsbereich, den es nicht mehr gibt (Plug-in fehlt, ist abgeschaltet oder
/// ausgefallen), fällt in jedem Tab auf „Konstruktion“ zurück (Meldung `plugin-workspace-gone`),
/// sein eigenes Fenster schließt;
/// danach gehen `workspace-activated` und `workspace-deactivated` an die Plug-ins, wenn der
/// Bereich auf anderem Weg gewechselt wurde (etwa durch eine Zeichnung im Baum). Zugestellt
/// wird mit [`deliver`].
pub fn sync_areas(ws: &mut Workspace) {
    let running = running_workspaces(ws);
    let alive: Vec<WsRef> = running.iter().map(|(w, _)| *w).collect();
    let shared = ws.plugins.document.canvas.clone();
    shared.remember_labels(&running);
    for t in &mut ws.tabs {
        if let WorkArea::Plugin(w) = t.state.drawing_ui.area
            && !alive.contains(&w)
        {
            t.state.drawing_ui.area = WorkArea::Model;
            // Die Meldung nennt den Namen, wie der Umschalter ihn zeigte, nicht die Kennung.
            let name = shared
                .label_of(w)
                .or_else(|| name(w).map(|(_, ws_id)| ws_id))
                .unwrap_or_default();
            t.state.message = Some(tr!("plugin-workspace-gone", name = name));
        }
        t.state.canvas_ui.detached.retain(|w| alive.contains(w));
    }
    announce(ws);
}

fn is_running(ws: &Workspace, plugin: &str) -> bool {
    ws.plugins
        .host
        .entries()
        .iter()
        .any(|e| e.id == plugin && e.state == EntryState::Running)
}

/// Führt die im Kontextmenü gewählten Befehle des aktiven Tabs aus: mit dem Arbeitsbereich der
/// Fläche und dem Ziel (dem ersten Element unter dem Zeiger) als Kontext, ein Befehl ein Schritt.
fn run_chosen(ws: &mut Workspace) {
    let chosen = std::mem::take(&mut ws.active_tab_mut().state.canvas_ui.chosen);
    // Ein Wahlmodus oder eine Skizze seit dem Öffnen sperrt das Dokument: dann läuft nichts.
    ws.active_tab_mut().state.canvas_ui.lock = crate::plugin_places::lock(ws);
    if ws.active_tab().state.canvas_ui.lock.is_some() {
        return;
    }
    for (w, command, target) in chosen {
        let Some((plugin, workspace)) = name(w) else {
            continue;
        };
        let ctx = CommandContext {
            workspace: Some(workspace),
            target,
        };
        let origin = origin_of(ws, ws.active_tab().id, w);
        let mark = ws.plugins.status_mark();
        crate::plugin_document::run_command_in(ws, &plugin, &command, ctx);
        ws.plugins.note_origin(mark, origin);
    }
}

/// Woher eine Meldung aus einem Aufruf für die Fläche `w` im Tab `tab` kommt (E4-028): aus
/// ihrem eigenen Fenster oder aus dem Tab im Hauptfenster.
fn origin_of(ws: &Workspace, tab: u64, w: WsRef) -> MessageOrigin {
    let detached = ws
        .tab_index(tab)
        .is_some_and(|i| ws.tabs[i].state.canvas_ui.detached.contains(&w));
    if detached {
        MessageOrigin::Window
    } else {
        MessageOrigin::Tab(tab)
    }
}

/// Beantwortet die Anfrage nach dem Kontextmenü, die ein Rechtsklick ohne Werkzeug hinterlassen
/// hat (`context-menu`, nach dem Ereignis `context`): ein nicht leeres, geprüftes Menü wird das
/// offene Menü der Fläche, mit der Beschriftung und dem Symbol aus der Anmeldung der Befehle.
/// Ohne Antwort, bei Fehler oder Frist gibt es kein Menü; gewartet wird nur die Frist der
/// Oberfläche, und nur im Bild des Klicks. Mit `ok = false` (das Ereignis ist gescheitert) wird
/// nicht gefragt.
fn open_context_menu(ws: &mut Workspace, tab: u64, w: WsRef, at: (&str, &str), ok: bool) {
    let (plugin, workspace) = at;
    let Some(i) = ws.tab_index(tab) else {
        return;
    };
    let Some(ask) = ws.tabs[i]
        .state
        .canvas_ui
        .views
        .get_mut(&w)
        .and_then(|v| v.context_ask.take())
    else {
        return;
    };
    if !ok {
        return;
    }
    let items =
        ws.plugins
            .host
            .context_menu(plugin, workspace, (ask.at[0], ask.at[1]), ask.ids.clone());
    if items.is_empty() {
        return;
    }
    let language = planora_i18n::current().id().to_string();
    let commands = ws.plugins.host.commands();
    let mut labels = BTreeMap::new();
    let mut titles = BTreeMap::new();
    let mut icons = BTreeMap::new();
    for item in &items {
        match &item.kind {
            MenuKind::Command(id) => {
                if let Some(c) = commands
                    .iter()
                    .find(|c| c.plugin == plugin && c.command == *id)
                {
                    labels.insert(id.clone(), c.label.clone());
                    if let Some(icon) = crate::plugin_places::icon_of(ws, c) {
                        icons.insert(id.clone(), icon);
                    }
                }
            }
            MenuKind::Submenu(key) => {
                titles
                    .entry(key.clone())
                    .or_insert_with(|| ws.plugins.host.text(plugin, &language, key));
            }
            MenuKind::Separator => {}
        }
    }
    let menu = crate::canvas::context_menu::CanvasMenu {
        screen: ask.screen,
        target: ask.ids.first().copied(),
        items,
        labels,
        titles,
        locked: crate::plugin_places::lock(ws),
        icons,
    };
    if let Some(v) = ws.tabs[i].state.canvas_ui.views.get_mut(&w) {
        v.menu = Some(menu);
    }
}

/// Holt die Tooltips, nach denen die Flächen gefragt haben (der Zeiger ruht über einem Element):
/// `tooltip` je Kennung einmal, die Antwort kommt in den Speicher ([`CanvasShared::tooltip`]) und
/// steht im nächsten Bild. Ohne Antwort, bei Fehler oder Frist gibt es keinen Tooltip; gewartet
/// wird nur die Frist der Oberfläche, nie im Zeichnen.
fn answer_tooltips(ws: &mut Workspace) {
    let asks: Vec<(u64, WsRef, u64)> = ws
        .tabs
        .iter_mut()
        .flat_map(|t| {
            let tab = t.id;
            t.state
                .canvas_ui
                .views
                .iter_mut()
                .filter_map(move |(w, v)| v.tooltip_ask.take().map(|id| (tab, *w, id)))
        })
        .collect();
    if asks.is_empty() {
        return;
    }
    let shared = ws.plugins.document.canvas.clone();
    let active = ws.active_tab().id;
    let mut other = false;
    for (tab, w, id) in asks {
        let Some((plugin, workspace)) = name(w) else {
            continue;
        };
        if shared.tooltip_peek(tab, w, id).is_some() {
            continue;
        }
        // Dienste des Plug-ins in diesem Aufruf gehen an den Tab der Fläche.
        if tab != active {
            crate::plugin_document::publish_tab(ws, tab);
            other = true;
        }
        let host = &mut ws.plugins.host;
        shared.tooltip(tab, w, id, || host.tooltip(&plugin, &workspace, id));
    }
    if other {
        crate::plugin_document::publish(ws);
    }
}

/// Stellt die `outbox` aller Tabs der Reihe nach zu ([`PluginHost::canvas_event`], im
/// Oberflächen-Thread), nach dem Malen im selben Bild. Nach jedem Aufruf werden die `commit`s
/// zu Schritten (ein `commit` = ein Schritt). Die Aufrufe des Plug-ins an die Fläche und an das
/// Dokument gehen dabei an den Tab des Ereignisses (nach einem Tab-Wechsel das Ende im alten Tab):
/// Für die Ereignisse eines Tabs werden die Dienste auf ihn umgestellt
/// ([`crate::plugin_document::publish_tab`]), danach wieder auf den aktiven.
///
/// Scheitert ein Ereignis, während ein Werkzeug läuft (Fehler oder Ausfall des Plug-ins), endet
/// das Werkzeug ohne Ergebnis: die übrigen Ereignisse dieses Arbeitsbereichs entfallen, und nur
/// ein weiter laufendes Plug-in bekommt `tool-ended(cancelled)` (nur lesend). Die Meldung zum
/// Fehler schreibt schon der Host; hier kommt keine zweite dazu.
///
/// Danach entfällt jedes zugestellte Ziehen (`drag-finished`): Hat das Plug-in neu geschrieben,
/// zeigt der Speicher den neuen Stand, sonst springt die Auswahl zurück.
///
/// [`PluginHost::canvas_event`]: planora_plugin_host::PluginHost::canvas_event
pub fn deliver(ws: &mut Workspace) {
    run_chosen(ws);
    answer_tooltips(ws);
    if ws.tabs.iter().all(|t| t.state.canvas_ui.outbox.is_empty()) {
        return;
    }
    let shared = ws.plugins.document.canvas.clone();
    let active = ws.active_tab().id;
    let mut other = false;
    let ids: Vec<u64> = ws.tabs.iter().map(|t| t.id).collect();
    for tab in ids {
        let Some(i) = ws.tab_index(tab) else {
            continue;
        };
        let mut queue: VecDeque<_> = std::mem::take(&mut ws.tabs[i].state.canvas_ui.outbox).into();
        if queue.is_empty() {
            continue;
        }
        // Fläche und Dokument dieses Tabs (ein `commit` schreibt seinen Stand dort selbst fort).
        crate::plugin_document::publish_tab(ws, tab);
        other |= tab != active;
        while let Some((w, e, mode)) = queue.pop_front() {
            let Some((plugin, workspace)) = name(w) else {
                continue;
            };
            let was_end = matches!(e, CanvasEvent::ToolEnded(_));
            let asks_menu = matches!(e, CanvasEvent::Context(_));
            let origin = origin_of(ws, tab, w);
            let mark = ws.plugins.status_mark();
            let r = ws.plugins.host.canvas_event(&plugin, &workspace, e, mode);
            ws.plugins.note_origin(mark, origin);
            crate::plugin_document::apply_commits(ws);
            if asks_menu {
                open_context_menu(ws, tab, w, (&plugin, &workspace), r.is_ok());
            }
            if r.is_err() && shared.with_store(tab, w, |s| std::mem::replace(&mut s.tool, false)) {
                queue.retain(|(o, ..)| *o != w);
                if !was_end && is_running(ws, &plugin) {
                    queue.push_front((
                        w,
                        CanvasEvent::ToolEnded(ToolEnd::Cancelled),
                        CanvasMode::ReadOnly,
                    ));
                }
            }
        }
    }
    // Die Dienste gelten wieder dem aktiven Tab.
    if other {
        crate::plugin_document::publish(ws);
    }
    for t in &mut ws.tabs {
        for v in t.state.canvas_ui.views.values_mut() {
            if v.drag_sent {
                v.finish_drag();
            }
        }
    }
}
