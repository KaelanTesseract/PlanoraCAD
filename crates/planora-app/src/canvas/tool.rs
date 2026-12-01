//! Werkzeuge der Plug-ins und die Verteilung der Eingaben auf der Zeichenfläche (Plug-ins
//! Etappe 3, Task 9).
//!
//! Ob ein Werkzeug läuft, steht in [`CanvasStore::tool`] (gesetzt über `begin-tool`/`end-tool`).
//! Läuft eines, gehen Zeiger ans Plug-in statt an Auswahl und Rahmen; Esc beendet es mit
//! `tool-ended(escape)`, ein Rechtsklick mit `tool-ended(context)`. Ohne Werkzeug wählt das
//! Programm (Klick, Umschalt/Strg, Rahmen wie Fusion), meldet jede Änderung als
//! `selection-changed`, Esc leert die Auswahl und geht als `escape` hinaus, ein Rechtsklick als
//! `context`. Bewegungen bekommt das Plug-in nur mit Werkzeug oder `want-hover`; das Aufleuchten
//! unter dem Zeiger rechnet das Programm allein. Ein Druck auf die Auswahl, gezogen, verschiebt
//! sie im Programm ([`super::drag`]). Zeiger ans Plug-in sind gefangen ([`super::snap`]). Was
//! hinausgeht, sammelt [`CanvasUi::outbox`]; zugestellt wird nach dem Malen
//! ([`crate::plugin_canvas::deliver`]).

use super::context_menu::CanvasMenu;
use super::drag::{Drag, DragMesh};
use super::index::SpatialIndex;
use super::input::{self, FrameEvents, ViewKey};
use super::mesh::LayerCache;
use super::registry::WsRef;
use super::select;
use super::snap::{self, SnapSettings};
use super::store::CanvasStore;
use super::tooltip::Rest;
use super::xform::CanvasXform;
use crate::plugin_canvas::CanvasShared;
use egui::{Event, Pos2, Rect};
use planora_plugin_host::canvas::CanvasMode;
use planora_plugin_host::runtime::{CanvasEvent, Modifiers, Pointer, ToolEnd};
use std::collections::{BTreeSet, HashMap};

/// Bis zu so vielen Bildpunkten zwischen Druck und Zeiger bleibt ein Druck ein Klick; erst
/// darüber wird er ein Rahmen oder (auf der Auswahl) ein Ziehen. Eine Schwelle für beides, wie in
/// Fusion (und wie `egui::InputOptions::max_click_dist`).
pub const CLICK_SLOP_PX: f32 = 6.0;

/// Der Zustand der Flächen eines Tabs.
#[derive(Debug, Default)]
pub struct CanvasUi {
    /// Ansicht je Arbeitsbereich.
    pub views: HashMap<WsRef, CanvasViewState>,
    /// Was nach dem Malen ans Plug-in geht, in Reihenfolge.
    pub outbox: Vec<(WsRef, CanvasEvent, CanvasMode)>,
    /// Arbeitsbereiche in einem eigenen Fenster (Task 13).
    pub detached: BTreeSet<WsRef>,
    /// Der Arbeitsbereich eines Plug-ins, dessen Fläche gerade die Arbeitsfläche des Tabs ist
    /// (bis Task 12 den Bereich setzt, setzen ihn Tests); bestimmt Bereich und Arbeitsbereich der
    /// Tastenbelegung ([`crate::keymap::dispatch::current_area`]).
    pub active: Option<WsRef>,
    /// Die Fläche, aus deren eigenem Fenster die Tasten gerade ausgeführt werden (nur während
    /// `PlanoraApp::shortcuts_from_children`); [`crate::state::AppState::canvas_workspace`]
    /// liefert dann sie, auch bei offener Skizze im Hauptfenster.
    pub key_window: Option<WsRef>,
    /// Der Arbeitsbereich, dem zuletzt `workspace-activated` gemeldet wurde
    /// ([`crate::plugin_canvas::sync_areas`]).
    pub announced: Option<WsRef>,
    /// Die Flächen in eigenen Fenstern, denen zuletzt `workspace-activated` gemeldet wurde.
    pub announced_detached: BTreeSet<WsRef>,
    /// Text für die Statuszeile (Koordinaten, Hinweis am Zeiger), solange der Zeiger über der
    /// Fläche steht ([`super::view`]).
    pub status: Option<String>,
    /// Befehle, die im Kontextmenü gewählt wurden: Fläche, Befehl, Ziel (das erste Element unter
    /// dem Zeiger); [`crate::plugin_canvas::deliver`] führt sie nach dem Malen aus.
    pub chosen: Vec<(WsRef, String, Option<u64>)>,
    /// Warum Plug-ins das Dokument gerade nicht ändern dürfen ([`crate::plugin_places::lock`]),
    /// von [`crate::plugin_canvas::deliver`] je Bild aufgefrischt; sperrt die Menübefehle.
    pub lock: Option<String>,
}

/// Eine Anfrage nach dem Kontextmenü: ein Rechtsklick ohne Werkzeug. [`crate::plugin_canvas::deliver`]
/// stellt sie nach dem Ereignis `context` dem Plug-in (Vertrag 0.4, `context-menu`).
#[derive(Debug, Clone, PartialEq)]
pub struct ContextAsk {
    /// Der Ort des Klicks im Bild.
    pub screen: Pos2,
    /// Der Ort des Klicks in der Welt (mm, ungefangen).
    pub at: [f64; 2],
    /// Die Treffer unter dem Zeiger, die ausgewählten zuerst.
    pub ids: Vec<u64>,
}

/// Die Ansicht einer Fläche im Tab.
#[derive(Debug, Default)]
pub struct CanvasViewState {
    /// Die Fläche hatte im letzten Bild den Tastaturfokus (egui nimmt ihn bei Esc schon vor dem
    /// Bild weg; Esc soll das Werkzeug trotzdem beenden).
    pub had_focus: bool,
    pub xform: CanvasXform,
    pub cache: LayerCache,
    pub index: SpatialIndex,
    /// Das Element unter dem Zeiger (nur ohne Werkzeug).
    pub hover: Option<u64>,
    /// Ein Rahmen in Arbeit: Druckpunkt, jetziger Punkt (Bildschirm), Umschalt/Strg beim Druck.
    pub boxing: Option<(Pos2, Pos2, bool)>,
    /// Das laufende Ziehen der Auswahl ([`super::drag`]).
    pub drag: Option<Drag>,
    /// Das Netz des laufenden Ziehens, einmal bei Beginn gebaut.
    pub drag_mesh: Option<DragMesh>,
    /// Ein Druck auf die Auswahl (Bildschirm, Welt), der noch nicht über der Ziehschwelle ist.
    pub drag_press: Option<(Pos2, [f64; 2])>,
    /// `drag-finished` liegt in der `outbox`: der Versatz bleibt bis zur Zustellung stehen.
    pub drag_sent: bool,
    pub snap: SnapSettings,
    /// Ein linker Druck begann in der Fläche und ist noch nicht losgelassen.
    pub pressed: bool,
    /// Ausschnitt und Maßstab aus dem letzten `view-changed`.
    pub last_view: Option<ViewKey>,
    /// Ein Rechtsklick ohne Werkzeug wartet auf das Kontextmenü des Plug-ins.
    pub context_ask: Option<ContextAsk>,
    /// Das offene Kontextmenü des Plug-ins ([`super::context_menu`]).
    pub menu: Option<CanvasMenu>,
    /// Ruhe des Zeigers über dem Element unter ihm ([`super::tooltip`]).
    pub rest: Rest,
    /// Der Zeiger ruht lange genug über diesem Element, dessen Tooltip noch nicht gefragt ist;
    /// [`crate::plugin_canvas::deliver`] fragt das Plug-in.
    pub tooltip_ask: Option<u64>,
}

/// Verteilt die Eingaben eines Bildes der Fläche `w` im Tab `tab` (Fläche `rect`) auf Plug-in
/// und Auswahl und legt in `ui.outbox`, was hinausgeht. Ruft das Plug-in nicht auf.
pub fn frame_input(
    ui: &mut CanvasUi,
    shared: &CanvasShared,
    tab: u64,
    w: WsRef,
    rect: Rect,
    events: &[Event],
) {
    let CanvasUi { views, outbox, .. } = ui;
    let view = views.entry(w).or_default();
    let out = shared.with_store(tab, w, |store| route(view, store, rect, events));
    outbox.extend(out.into_iter().map(|e| (w, e, CanvasMode::Write)));
}

/// Das Element unter dem Zeiger `over` (Aufleuchten und Tooltip), je Bild neu gerechnet, auch
/// ohne Bewegung: ohne Zeiger frei auf der Fläche (`None`: verlassen, Fenster, Menü oder Feld
/// darüber) keines, ebenso mit Werkzeug und beim Ziehen. Die Fläche sieht keine Bewegung über
/// einem Fenster; ginge es zu, läge sonst ein Element von vorher „unter dem Zeiger“, und sein
/// Tooltip erschiene fern von ihm (Handtest F5).
pub fn hover_at(view: &mut CanvasViewState, store: &CanvasStore, rect: Rect, over: Option<Pos2>) {
    let Some(p) = over.filter(|_| !store.tool && view.drag.is_none()) else {
        view.hover = None;
        return;
    };
    if view.index.revision() != Some(store.revision) {
        view.index = SpatialIndex::build(store);
    }
    let px = f64::from(view.xform.px_per_mm);
    let tol = f64::from(crate::sketch_view::PICK_RADIUS_PX) / px;
    let at = view.xform.to_world(rect, p);
    view.hover = select::hit(store, &view.index, at, tol, px);
}

/// Die Regeln aus der Moduldoku für ein Bild; liefert die Ereignisse fürs Plug-in.
fn route(
    view: &mut CanvasViewState,
    store: &mut CanvasStore,
    rect: Rect,
    events: &[Event],
) -> Vec<CanvasEvent> {
    if view.index.revision() != Some(store.revision) {
        view.index = SpatialIndex::build(store);
    }
    let x = view.xform.clone();
    let (tol, s) = (view.snap_tol_mm(), view.snap);
    let fang = |p: [f64; 2]| snap::snap(p, store, store.grid_mm, tol, s);
    let fe = input::collect_from(events, rect, &x, &fang, &mut view.pressed);
    let mut out = Vec::new();
    out.extend(input::view_changed(&mut view.last_view, rect, &x));
    let mut discrete = Vec::new();
    for e in fe.discrete {
        if store.tool {
            view.boxing = None;
            view.menu = None;
            match e {
                CanvasEvent::Escape => end(store, ToolEnd::Escape, &mut discrete),
                CanvasEvent::Context(_) => end(store, ToolEnd::Context, &mut discrete),
                e => discrete.push(e),
            }
        } else {
            free(view, store, rect, &x, e, &mut discrete);
        }
    }
    if let Some(m) = &fe.last_move
        && !store.tool
    {
        let raw = [m.raw.0, m.raw.1];
        let now = x.to_screen(rect, raw);
        // Über der Ziehschwelle wird aus dem Druck auf die Auswahl ein Ziehen.
        if let Some((at, start)) = view.drag_press
            && view.pressed
            && at.distance(now) > CLICK_SLOP_PX
        {
            let ids = store.selection.iter().copied().collect();
            view.begin_drag(store, ids, start);
        }
        view.drag_to(store, raw);
    }
    if let (Some(m), Some(b)) = (&fe.last_move, &mut view.boxing) {
        b.1 = x.to_screen(rect, [m.raw.0, m.raw.1]);
    }
    // Das Aufleuchten rechnet die Ansicht je Bild nach dem Malen ([`hover_at`]).
    let wants_moves = store.tool || store.hover;
    out.extend(input::outgoing(
        FrameEvents {
            discrete,
            last_move: fe.last_move,
        },
        wants_moves,
    ));
    out
}

/// Beendet das laufende Werkzeug mit `why`.
fn end(store: &mut CanvasStore, why: ToolEnd, out: &mut Vec<CanvasEvent>) {
    store.tool = false;
    out.push(CanvasEvent::ToolEnded(why));
}

fn extends(p: &Pointer) -> bool {
    p.mods.intersects(Modifiers::SHIFT | Modifiers::CTRL)
}

/// Ein Ereignis ohne Werkzeug: Auswahl und Rahmen des Programms.
fn free(
    view: &mut CanvasViewState,
    store: &mut CanvasStore,
    rect: Rect,
    x: &CanvasXform,
    e: CanvasEvent,
    out: &mut Vec<CanvasEvent>,
) {
    match e {
        CanvasEvent::PointerDown(p) => {
            let raw = [p.raw.0, p.raw.1];
            let at = x.to_screen(rect, raw);
            view.boxing = Some((at, at, extends(&p)));
            // Ein Druck auf ein gewähltes Element kann ein Ziehen werden.
            let px = f64::from(x.px_per_mm);
            let tol = f64::from(crate::sketch_view::PICK_RADIUS_PX) / px;
            view.drag_press = (!extends(&p))
                .then(|| select::hit(store, &view.index, raw, tol, px))
                .flatten()
                .filter(|id| store.selection.contains(id))
                .map(|_| (at, raw));
        }
        CanvasEvent::PointerUp(p) => {
            let raw = [p.raw.0, p.raw.1];
            // Druck auf die Auswahl und Loslassen über der Schwelle, ohne dass ein Bild dazwischen
            // das Ziehen begonnen hat (alles im selben Bild oder Bewegung mit dem Loslassen): ein
            // Ziehen vom Druck- zum Loslasspunkt.
            if let Some((at, start)) = view.drag_press.take()
                && view.drag.is_none()
                && at.distance(x.to_screen(rect, raw)) > CLICK_SLOP_PX
            {
                let ids = store.selection.iter().copied().collect();
                view.begin_drag(store, ids, start);
            }
            if view.drag.is_some() && !view.drag_sent {
                view.drag_to(store, raw);
                finish(view, out);
                return;
            }
            let Some((start, _, extend)) = view.boxing.take() else {
                return;
            };
            let now = x.to_screen(rect, raw);
            let px = f64::from(x.px_per_mm);
            let mut sel = store.selection.clone();
            if start.distance(now) <= CLICK_SLOP_PX {
                let tol = f64::from(crate::sketch_view::PICK_RADIUS_PX) / px;
                select::click(
                    &mut sel,
                    select::hit(store, &view.index, raw, tol, px),
                    extend,
                );
            } else {
                let r = [x.to_world(rect, start), raw];
                let mode = select::box_mode(start, now);
                select::boxed(
                    &mut sel,
                    select::in_box(store, &view.index, r, mode, px),
                    extend,
                );
            }
            set_selection(store, &sel, out);
        }
        // Esc und Rechtsklick brechen ein Ziehen ab, ohne etwas zu melden.
        CanvasEvent::Escape | CanvasEvent::Context(_) if view.cancel_drag() => {
            view.boxing = None;
        }
        CanvasEvent::Escape => {
            view.boxing = None;
            set_selection(store, &BTreeSet::new(), out);
            out.push(CanvasEvent::Escape);
        }
        CanvasEvent::Context(p) => {
            view.boxing = None;
            // Ohne Werkzeug fragt das Programm nach dem Kontextmenü: die Treffer unter dem
            // Zeiger, die ausgewählten zuerst.
            let raw = [p.raw.0, p.raw.1];
            let px = f64::from(x.px_per_mm);
            let tol = f64::from(crate::sketch_view::PICK_RADIUS_PX) / px;
            let under = select::hits(store, &view.index, raw, tol, px);
            view.context_ask = Some(ContextAsk {
                screen: x.to_screen(rect, raw),
                at: raw,
                ids: select::selected_first(under, &store.selection),
            });
            view.menu = None;
            out.push(CanvasEvent::Context(p));
        }
        e => out.push(e),
    }
}

/// Das Loslassen eines Ziehens: mit Versatz geht `drag-finished` hinaus und der Versatz bleibt
/// bis zur Zustellung gezeichnet; ohne Versatz endet es still.
fn finish(view: &mut CanvasViewState, out: &mut Vec<CanvasEvent>) {
    view.boxing = None;
    let Some(d) = &view.drag else {
        return;
    };
    if d.offset == [0.0, 0.0] {
        view.finish_drag();
        return;
    }
    out.push(CanvasEvent::DragFinished((
        d.ids.clone(),
        d.offset[0],
        d.offset[1],
    )));
    view.drag_sent = true;
}

/// Setzt die Auswahl; hat sie sich geändert, geht `selection-changed` hinaus.
fn set_selection(store: &mut CanvasStore, sel: &BTreeSet<u64>, out: &mut Vec<CanvasEvent>) {
    let ids: Vec<u64> = sel.iter().copied().collect();
    if store.set_selection(&ids) {
        out.push(CanvasEvent::SelectionChanged(
            store.selection.iter().copied().collect(),
        ));
    }
}
