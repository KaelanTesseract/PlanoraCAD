//! Befehlsbox (Taste S, TP 8 E3, Spec §6), Fusion „S-Box“: am Zeiger ein Titel, eine Reihe
//! angehefteter Befehle als Symbole, ein Suchfeld mit Fokus und darunter die Trefferliste (bei
//! leerem Feld die angehefteten Befehle). Ausgeführt wird wie aus dem Menü
//! ([`crate::commands::run_action_from`] mit [`Origin::Menu`]).
//!
//! Die Box ist kein Fenster aus dem Dialog-Rahmen, sondern eine eigene `egui::Area` (Popup am
//! Zeiger, wie Rad und Liste): Sie braucht keinen Platz in `detach::DIALOG_KEYS`, lässt sich
//! nicht abdocken und meldet sich nie als laufender Befehl.
//!
//! Die angehefteten Befehle stehen getrennt für Modell und Skizze in der Programmkonfiguration
//! (`verknuepfungen_modell`, `verknuepfungen_skizze`), mit den festen Namen der Aktionen wie in
//! der Tastenbelegung und nur, wenn sie von der Vorgabe abweichen. Unbekannte Namen (etwa ein
//! entferntes Plug-in) werden übersprungen, aber behalten.

use crate::app::MenuRequest;
use crate::commands::{self, Origin};
use crate::icons::{self, IconSource};
use crate::keymap::{self, Action, Area, Binding, Keymap};
use crate::running_command::RunningKind;
use crate::state::AppState;
use crate::workspace::Workspace;
use egui::{Color32, Key, Modifiers, Pos2, Rect, Sense, vec2};
use planora_i18n::tr;
use planora_plugin_host::command_places::CommandPlace;
use planora_project::config::Config;

/// Höchstzahl der Treffer (Spec §6).
pub const MAX_HITS: usize = 12;
/// Breite der Box: mindestens `BOX_W`; lange Treffer machen sie breiter, bis `BOX_W_MAX`. Was dann
/// noch nicht passt, endet mit „…“ und steht ganz im Hinweis.
pub const BOX_W: f32 = 300.0;
pub const BOX_W_MAX: f32 = 520.0;
/// Höhe einer Trefferzeile; links Symbol und Abstand bis zum Namen, rechts Abstand vor den Tasten.
const ROW_H: f32 = 22.0;
const ROW_TEXT_X: f32 = 4.0 + 16.0 + 8.0;
const KEYS_GAP: f32 = 12.0;

/// Vorgabe der angehefteten Befehle im Modell: Extrusion und Abrunden (Fusions übrige drei sind
/// Komponentenbefehle, die PlanoraCAD nicht hat).
pub const MODEL_PINS: &[Action] = &[Action::ExtrudeSketch, Action::Fillet];

/// Vorgabe der angehefteten Befehle in der Skizze: Linie, Rechteck mit zwei Punkten, Kreis
/// Mittelpunkt-Durchmesser.
pub const SKETCH_PINS: &[Action] = &[
    Action::SketchLine,
    Action::SketchRectangle,
    Action::SketchCircle,
];

/// Was ein Treffer ausführt: eine Aktion der Tastenbelegung oder einen Plug-in-Befehl. Einen
/// eigenen Typ für Plug-in-Befehle gibt es nicht; ihre Kennung ist die volle Id
/// `"<plug-in>.<befehl>"` wie in der Tastenbelegung (`PluginCommand::full_id`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HitAction {
    App(Action),
    Plugin(String),
}

impl HitAction {
    /// Der feste Name in der Konfiguration (Aktions-Id bzw. volle Id des Plug-in-Befehls).
    pub fn id(&self) -> &str {
        match self {
            HitAction::App(a) => a.id(),
            HitAction::Plugin(id) => id,
        }
    }
}

/// Ein Treffer der Suche (oder ein angehefteter Befehl): was er tut, sein Name und ob er gerade
/// geht (`Err`: Grund in der Sprache der Oberfläche, Tooltip am grauen Eintrag).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hit {
    pub action: HitAction,
    pub label: String,
    pub enabled: Result<(), String>,
}

/// Zustand der offenen Box (Sitzungszustand des Tabs, nie gespeichert).
#[derive(Clone, Debug, PartialEq)]
pub struct CommandBox {
    /// Modell oder Skizze (Titel, Vorgaben, Suche).
    pub area: Area,
    /// Text des Suchfelds.
    pub query: String,
    /// Gewählter Treffer (Pfeiltasten, Enter).
    pub selected: usize,
    /// Linke obere Ecke (Zeiger beim Öffnen); `None` bis zum ersten Bild.
    pub pos: Option<Pos2>,
    /// Rechteck der Box im letzten Bild (Klick daneben schließt).
    rect: Option<Rect>,
    /// Hat das Suchfeld den Fokus schon bekommen?
    focused: bool,
}

impl CommandBox {
    /// Eine neue, leere Box für den Bereich `area`.
    pub fn new(area: Area) -> CommandBox {
        CommandBox {
            area,
            query: String::new(),
            selected: 0,
            pos: None,
            rect: None,
            focused: false,
        }
    }

    /// Rechteck der Box im letzten Bild.
    pub fn rect(&self) -> Option<Rect> {
        self.rect
    }

    /// Die Aktion, die die Box im Bereich `area` öffnet (S-Belegung, Titel).
    pub fn action_of(area: Area) -> Action {
        if area == Area::Sketch {
            Action::SketchCommandBox
        } else {
            Action::CommandBox
        }
    }
}

// ---- Öffnen ---------------------------------------------------------------------------------

/// Warum die Box gerade nicht aufgeht (`None`: sie geht). Nicht, solange ein Befehl läuft; ein
/// Zeichenwerkzeug der Skizze ohne begonnene Form zählt nicht (Spec §6, wie in Fusion).
pub fn open_block(state: &AppState) -> Option<String> {
    let running = state.running_command()?;
    if running.kind == RunningKind::SketchTool
        && state
            .sketch_session
            .as_ref()
            .is_some_and(|se| se.nothing_drawn_yet() && !se.in_gesture())
    {
        return None;
    }
    Some(tr!("command-box-busy"))
}

/// Öffnet die Box im Bereich `area` (der Ort folgt im nächsten Bild aus dem Zeiger). Gibt es
/// einen Grund dagegen ([`open_block`]), bleibt alles, wie es ist.
pub fn open(state: &mut AppState, area: Area) -> bool {
    if open_block(state).is_some() {
        return false;
    }
    state.command_box = Some(CommandBox::new(area));
    true
}

// ---- Suche ----------------------------------------------------------------------------------

/// Klein geschrieben, Leerraum zu einem Leerzeichen zusammengefasst.
fn norm(s: &str) -> String {
    s.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// Rang eines Namens zur Anfrage: 0 Name beginnt so, 1 ein Wort beginnt so, 2 Teilwort.
fn rank(label: &str, query: &str) -> u8 {
    if label.starts_with(query) {
        return 0;
    }
    let word_start = label.match_indices(query).any(|(i, _)| {
        label[..i]
            .chars()
            .next_back()
            .is_some_and(|c| !c.is_alphanumeric())
    });
    if word_start { 1 } else { 2 }
}

/// Die Plug-in-Befehle, die die Suche im Bereich `area` zeigt: nur im Modell, nur die des Menüs
/// (ohne eigenen Arbeitsbereich) und nicht die verborgenen.
fn plugin_commands(ws: &Workspace, area: Area) -> Vec<(String, String)> {
    if area != Area::Model {
        return Vec::new();
    }
    ws.plugins
        .host
        .commands()
        .into_iter()
        .filter(|c| c.workspace.is_none() && !c.places.contains(&CommandPlace::Hidden))
        .map(|c| (c.full_id, c.label))
        .collect()
}

/// Geht der Treffer `a` gerade?
fn enabled(ws: &Workspace, a: &HitAction) -> Result<(), String> {
    match a {
        HitAction::App(a) => crate::command_catalog::availability(ws, *a),
        HitAction::Plugin(_) => Ok(()),
    }
}

/// Sucht `query` in den Namen der Befehle des Bereichs `area` (Spec §6): ohne Groß-/
/// Kleinschreibung, alle Wörter der Anfrage müssen vorkommen (im Namen oder in den weiteren
/// Suchwörtern des Befehls, [`crate::command_catalog::search_words`]). Ordnung: verfügbar vor grau, dann
/// Name beginnt mit der Anfrage, ein Wort beginnt so, Teilwort; darin nach Name. Höchstens
/// [`MAX_HITS`]. Eine leere Anfrage findet nichts.
pub fn search(query: &str, area: Area, ws: &Workspace) -> Vec<Hit> {
    let q = norm(query);
    if q.is_empty() {
        return Vec::new();
    }
    let words: Vec<&str> = q.split(' ').collect();
    let apps = crate::command_catalog::searchable(area).map(|a| (HitAction::App(a), a.label()));
    let plugins = plugin_commands(ws, area)
        .into_iter()
        .map(|(id, label)| (HitAction::Plugin(id), label));
    let mut found: Vec<(bool, u8, String, Hit)> = apps
        .chain(plugins)
        .filter_map(|(action, label)| {
            let low = norm(&label);
            let more = match &action {
                HitAction::App(a) => norm(&crate::command_catalog::search_words(*a)),
                HitAction::Plugin(_) => String::new(),
            };
            if !words.iter().all(|w| low.contains(w) || more.contains(w)) {
                return None;
            }
            let enabled = enabled(ws, &action);
            Some((
                enabled.is_err(),
                rank(&low, &q),
                low,
                Hit {
                    action,
                    label,
                    enabled,
                },
            ))
        })
        .collect();
    found.sort_by(|a, b| (a.0, a.1, &a.2).cmp(&(b.0, b.1, &b.2)));
    found.truncate(MAX_HITS);
    found.into_iter().map(|(.., h)| h).collect()
}

// ---- Anheften -------------------------------------------------------------------------------

/// Die Vorgabe der Namen im Bereich `area`.
fn default_names(area: Area) -> Vec<String> {
    let list = if area == Area::Sketch {
        SKETCH_PINS
    } else {
        MODEL_PINS
    };
    list.iter().map(|a| a.id().to_string()).collect()
}

/// Das Feld der Konfiguration zum Bereich `area`.
fn field(cfg: &mut Config, area: Area) -> &mut Option<Vec<String>> {
    if area == Area::Sketch {
        &mut cfg.verknuepfungen_skizze
    } else {
        &mut cfg.verknuepfungen_modell
    }
}

/// Die gespeicherten Namen (samt unbekannten) im Bereich `area`, ohne Eintrag die Vorgabe.
fn names(cfg: &Config, area: Area) -> Vec<String> {
    let stored = if area == Area::Sketch {
        &cfg.verknuepfungen_skizze
    } else {
        &cfg.verknuepfungen_modell
    };
    stored.clone().unwrap_or_else(|| default_names(area))
}

/// Schreibt `list` zurück: gleich der Vorgabe → kein Eintrag (die Datei bleibt bytegleich).
fn store(cfg: &mut Config, area: Area, list: Vec<String>) {
    *field(cfg, area) = (list != default_names(area)).then_some(list);
}

/// Die angehefteten Befehle im Bereich `area`, in der Reihenfolge der Symbolreihe. Unbekannte
/// Namen und Aktionen eines anderen Bereichs werden übersprungen (bleiben aber gespeichert);
/// Plug-in-Befehle kommen als [`HitAction::Plugin`], ob es sie gibt, prüft die Anzeige.
pub fn pins(cfg: &Config, area: Area) -> Vec<HitAction> {
    let mut out: Vec<HitAction> = Vec::new();
    for name in names(cfg, area) {
        let hit = if let Some(a) = Action::from_id(&name) {
            match crate::command_catalog::entry(a) {
                Some(e) if e.areas.contains(&area) => HitAction::App(a),
                _ => continue,
            }
        } else if Keymap::is_plugin_id(&name) && area == Area::Model {
            HitAction::Plugin(name)
        } else {
            continue;
        };
        if !out.contains(&hit) {
            out.push(hit);
        }
    }
    out
}

/// Heftet `a` im Bereich `area` an (hinten an die Reihe; schon angeheftet: nichts).
pub fn pin(cfg: &mut Config, area: Area, a: HitAction) {
    let mut list = names(cfg, area);
    if !list.iter().any(|n| n == a.id()) {
        list.push(a.id().to_string());
    }
    store(cfg, area, list);
}

/// Löst `a` im Bereich `area`; die übrigen Namen (auch unbekannte) bleiben.
pub fn unpin(cfg: &mut Config, area: Area, a: HitAction) {
    let mut list = names(cfg, area);
    list.retain(|n| n != a.id());
    store(cfg, area, list);
}

/// Die angehefteten Befehle als Treffer (Symbolreihe, Liste bei leerem Feld); Plug-in-Befehle,
/// die es gerade nicht gibt, fehlen.
pub fn pinned_hits(ws: &Workspace, area: Area) -> Vec<Hit> {
    let plugins = plugin_commands(ws, area);
    pins(&ws.config, area)
        .into_iter()
        .filter_map(|action| {
            let label = match &action {
                HitAction::App(a) => a.label(),
                HitAction::Plugin(id) => plugins.iter().find(|(p, _)| p == id)?.1.clone(),
            };
            let enabled = enabled(ws, &action);
            Some(Hit {
                action,
                label,
                enabled,
            })
        })
        .collect()
}

// ---- Ausführen ------------------------------------------------------------------------------

/// Führt den Treffer `a` aus wie aus dem Menü (graue tun nichts) und schließt die Box.
pub fn run_hit(ws: &mut Workspace, a: &HitAction) -> MenuRequest {
    ws.active_tab_mut().state.command_box = None;
    if enabled(ws, a).is_err() {
        return MenuRequest::None;
    }
    match a {
        HitAction::App(a) => commands::run_action_from(ws, *a, Origin::Menu),
        HitAction::Plugin(id) => {
            crate::plugins::run_keys(ws, std::slice::from_ref(id));
            MenuRequest::None
        }
    }
}

/// Heftet `a` an bzw. löst es und speichert die Konfiguration.
fn toggle_pin(ws: &mut Workspace, area: Area, a: &HitAction, pinned: bool) {
    if pinned {
        unpin(&mut ws.config, area, a.clone());
    } else {
        pin(&mut ws.config, area, a.clone());
    }
    ws.pins_pending = true;
    ws.try_persist_config();
}

// ---- Anzeige --------------------------------------------------------------------------------

/// Wurde eine Belegung von `action` (nur Tasten) in diesem Bild gedrückt?
fn binding_pressed(i: &egui::InputState, km: &Keymap, action: Action) -> bool {
    km.bindings(action).iter().any(|b| {
        let Binding::Key(c) = b else { return false };
        i.events.iter().any(|e| {
            matches!(
                e,
                egui::Event::Key { key, pressed: true, modifiers, .. }
                    if *key == c.key
                        && (modifiers.ctrl || modifiers.command) == c.ctrl
                        && modifiers.shift == c.shift
                        && modifiers.alt == c.alt
            )
        })
    })
}

/// Tastentext des Treffers (erste Belegung, leer ohne).
fn keys_of(km: &Keymap, a: &HitAction) -> String {
    match a {
        HitAction::App(a) => keymap::shortcut_hint(km, *a),
        HitAction::Plugin(id) => km
            .plugin_bindings(id)
            .first()
            .map(keymap::text::binding_text)
            .unwrap_or_default(),
    }
}

/// Zeichnet das Symbol des Treffers in `rect` (Plug-in-Befehle: das allgemeine Plug-in-Symbol).
fn paint_icon(painter: &egui::Painter, rect: Rect, a: &HitAction, color: Color32) {
    let source: Option<IconSource> = match a {
        HitAction::App(a) => crate::command_catalog::entry(*a).map(|e| e.icon),
        HitAction::Plugin(_) => None,
    };
    match source {
        Some(s) => icons::paint_source(painter, rect, s, color),
        None => icons::paint_plugin_icon(painter, rect, color),
    }
}

/// Was die Anzeige in einem Bild ausgelöst hat.
enum Act {
    Run(HitAction),
    TogglePin(HitAction, bool),
    Close,
}

/// Zeigt die Box des aktiven Tabs (einmal je Bild, vor den Ansichten: Esc, Enter und Pfeile
/// gehören ihr). Schließt sie bei Esc, Klick daneben, ihrer Taste bei leerem Feld, Tabwechsel,
/// einem davor aufgehenden Fenster (`windows_open`) oder einem inzwischen laufenden Befehl.
/// Liefert die Anfrage des ausgeführten Befehls (etwa ein Fenster des Programms).
pub fn show(ctx: &egui::Context, ws: &mut Workspace, windows_open: bool) -> MenuRequest {
    // Tabwechsel: Boxen anderer Tabs sind zu.
    let active = ws.active;
    for (i, tab) in ws.tabs.iter_mut().enumerate() {
        if i != active {
            tab.state.command_box = None;
        }
    }
    let state = &ws.active_tab().state;
    let Some(bx) = state.command_box.clone() else {
        return MenuRequest::None;
    };
    if windows_open || ws.prompt.is_some() || open_block(state).is_some() {
        ws.active_tab_mut().state.command_box = None;
        return MenuRequest::None;
    }
    let mut bx = bx;
    let popup_open = egui::Popup::is_any_open(ctx);
    let first_pass = ctx.current_pass_index() == 0;
    let mut act: Option<Act> = None;

    let pinned = pinned_hits(ws, bx.area);
    let list = |q: &str| {
        if q.trim().is_empty() {
            pinned.clone()
        } else {
            search(q, bx.area, ws)
        }
    };
    let mut hits = list(&bx.query);

    // Tasten vor dem Suchfeld (es soll Pfeile, Enter und Esc nicht selbst nehmen).
    if first_pass && !popup_open {
        let box_action = CommandBox::action_of(bx.area);
        ctx.input_mut(|i| {
            if i.consume_key(Modifiers::NONE, Key::Escape) {
                act = Some(Act::Close);
            } else if bx.query.is_empty() && binding_pressed(i, &ws.keymap, box_action) {
                // Die eigene Taste bei leerem Feld schließt; ihr Text kommt nicht ins Feld.
                i.events
                    .retain(|e| !matches!(e, egui::Event::Key { .. } | egui::Event::Text(_)));
                act = Some(Act::Close);
            } else {
                if i.consume_key(Modifiers::NONE, Key::ArrowDown) && !hits.is_empty() {
                    bx.selected = (bx.selected + 1).min(hits.len() - 1);
                }
                if i.consume_key(Modifiers::NONE, Key::ArrowUp) {
                    bx.selected = bx.selected.saturating_sub(1);
                }
                if i.consume_key(Modifiers::NONE, Key::Enter)
                    && let Some(h) = hits.get(bx.selected)
                    && h.enabled.is_ok()
                {
                    act = Some(Act::Run(h.action.clone()));
                }
            }
        });
    }

    let pos = *bx.pos.get_or_insert_with(|| {
        ctx.pointer_latest_pos()
            .unwrap_or_else(|| ctx.content_rect().center())
    });
    let title = CommandBox::action_of(bx.area).label();
    let dark = ws.active_tab().state.dark;
    let km = &ws.keymap;
    let pinned_ids: Vec<HitAction> = pinned.iter().map(|h| h.action.clone()).collect();
    let resp = egui::Area::new(egui::Id::unique("planora-command-box"))
        .order(egui::Order::Foreground)
        .fixed_pos(pos)
        .constrain(true)
        .show(ctx, |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                ui.set_width(box_width(ui, &hits, km));
                ui.label(egui::RichText::new(&title).strong());
                // Angeheftete Befehle als Symbole.
                if !pinned.is_empty() {
                    ui.horizontal_wrapped(|ui| {
                        for h in &pinned {
                            let r = ui
                                .add_enabled_ui(h.enabled.is_ok(), |ui| {
                                    icon_button(ui, &h.action, dark)
                                })
                                .inner;
                            let r = match &h.enabled {
                                Ok(()) => r.on_hover_text(&h.label),
                                Err(why) => r.on_disabled_hover_text(format!("{}\n{why}", h.label)),
                            };
                            if r.clicked() {
                                act = Some(Act::Run(h.action.clone()));
                            }
                            r.context_menu(|ui| {
                                if ui.button(tr!("command-box-unpin")).clicked() {
                                    act = Some(Act::TogglePin(h.action.clone(), true));
                                }
                            });
                        }
                    });
                }
                let edit = crate::theme::text_field(
                    ui,
                    egui::TextEdit::singleline(&mut bx.query)
                        .id(search_id())
                        .hint_text(tr!("command-box-search"))
                        .desired_width(f32::INFINITY),
                );
                if !bx.focused {
                    edit.request_focus();
                    bx.focused = true;
                }
                if edit.changed() {
                    bx.selected = 0;
                    hits = list(&bx.query);
                }
                if hits.is_empty() {
                    if !bx.query.trim().is_empty() {
                        ui.weak(tr!("command-box-no-hits"));
                    }
                    return;
                }
                bx.selected = bx.selected.min(hits.len() - 1);
                ui.separator();
                for (i, h) in hits.iter().enumerate() {
                    let pinned_now = pinned_ids.contains(&h.action);
                    match hit_row(ui, h, i == bx.selected, &keys_of(km, &h.action), pinned_now) {
                        RowAct::Run => act = Some(Act::Run(h.action.clone())),
                        RowAct::Pin => act = Some(Act::TogglePin(h.action.clone(), pinned_now)),
                        RowAct::Hover => bx.selected = i,
                        RowAct::None => {}
                    }
                }
            });
        });
    bx.rect = Some(resp.response.rect);

    // Klick daneben schließt (nicht, solange ein Menü der Box offen ist: das schließt zuerst).
    if act.is_none() && !popup_open {
        let outside = ctx.input(|i| {
            i.pointer.any_pressed()
                && i.pointer
                    .press_origin()
                    .is_some_and(|p| !resp.response.rect.contains(p))
        });
        if outside {
            act = Some(Act::Close);
        }
    }

    match act {
        Some(Act::Close) => {
            ctx.memory_mut(|m| m.surrender_focus(search_id()));
            ws.active_tab_mut().state.command_box = None;
            MenuRequest::None
        }
        Some(Act::Run(a)) => {
            ctx.memory_mut(|m| m.surrender_focus(search_id()));
            run_hit(ws, &a)
        }
        Some(Act::TogglePin(a, pinned)) => {
            toggle_pin(ws, bx.area, &a, pinned);
            ws.active_tab_mut().state.command_box = Some(bx);
            MenuRequest::None
        }
        None => {
            ws.active_tab_mut().state.command_box = Some(bx);
            MenuRequest::None
        }
    }
}

/// Kennung des Suchfelds (Fokus beim Öffnen, abgeben beim Schließen).
fn search_id() -> egui::Id {
    egui::Id::unique("planora-command-box-search")
}

/// Symbolknopf der Reihe angehefteter Befehle (20 px, Symbol 16 px).
fn icon_button(ui: &mut egui::Ui, a: &HitAction, dark: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(24.0, 24.0), Sense::click());
    if ui.is_rect_visible(rect) {
        let v = ui.style().interact(&resp);
        if resp.hovered() {
            ui.painter().rect_filled(rect, 3.0, v.bg_fill);
        }
        let color = if ui.is_enabled() {
            icons::stroke_color(dark, resp.hovered())
        } else {
            ui.visuals().weak_text_color()
        };
        paint_icon(
            ui.painter(),
            Rect::from_center_size(rect.center(), vec2(16.0, 16.0)),
            a,
            color,
        );
    }
    resp
}

/// Was in einer Zeile der Trefferliste geschah.
enum RowAct {
    None,
    Hover,
    Run,
    Pin,
}

/// Breite der Trefferzeile von `h` ohne Kürzung: Symbol, Name, Kürzel, Pfeil.
fn row_width(ui: &egui::Ui, h: &Hit, keys: &str) -> f32 {
    let w = |t: &str, font: egui::FontId| {
        ui.fonts_mut(|f| {
            f.layout_no_wrap(t.to_string(), font, Color32::PLACEHOLDER)
                .size()
                .x
        })
    };
    let label = w(&h.label, egui::TextStyle::Button.resolve(ui.style()));
    let keys = if keys.is_empty() {
        0.0
    } else {
        KEYS_GAP + w(keys, crate::theme::kbd_font())
    };
    ROW_TEXT_X + label + keys + 4.0 + ROW_H
}

/// Breite des Inhalts der Box: so breit wie der längste Treffer, zwischen [`BOX_W`] und
/// [`BOX_W_MAX`].
pub fn box_width(ui: &egui::Ui, hits: &[Hit], km: &Keymap) -> f32 {
    hits.iter()
        .map(|h| row_width(ui, h, &keys_of(km, &h.action)))
        .fold(BOX_W, f32::max)
        .min(BOX_W_MAX)
        .ceil()
}

/// Eine Zeile der Trefferliste: Symbol, Name, Kürzel; gewählt hervorgehoben, grau mit Grund. Beim
/// Darüberfahren rechts ein Pfeil, der „An Verknüpfungen anheften“ bzw. „Von Verknüpfungen lösen“
/// öffnet.
fn hit_row(ui: &mut egui::Ui, h: &Hit, selected: bool, keys: &str, pinned: bool) -> RowAct {
    let ok = h.enabled.is_ok();
    let height = ROW_H;
    let width = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(vec2(width, height), Sense::click());
    let arrow = Rect::from_min_size(
        Pos2::new(rect.right() - height, rect.top()),
        vec2(height, height),
    );
    let hovered = resp.hovered()
        || ui
            .ctx()
            .pointer_hover_pos()
            .is_some_and(|p| rect.contains(p));
    let visuals = ui.visuals().clone();
    let mut truncated = false;
    if ui.is_rect_visible(rect) {
        if selected {
            ui.painter()
                .rect_filled(rect, 3.0, visuals.selection.bg_fill);
        } else if hovered {
            ui.painter()
                .rect_filled(rect, 3.0, visuals.widgets.hovered.weak_bg_fill);
        }
        let text_color = if !ok {
            visuals.weak_text_color()
        } else if selected {
            visuals.selection.stroke.color
        } else {
            visuals.text_color()
        };
        let icon = Rect::from_min_size(rect.min + vec2(4.0, 3.0), vec2(16.0, 16.0));
        paint_icon(ui.painter(), icon, &h.action, text_color);
        let keys_left = if keys.is_empty() {
            arrow.left()
        } else {
            ui.painter()
                .text(
                    Pos2::new(arrow.left() - 4.0, rect.center().y),
                    egui::Align2::RIGHT_CENTER,
                    keys,
                    crate::theme::kbd_font(),
                    visuals.weak_text_color(),
                )
                .left()
                - KEYS_GAP
        };
        // Der Name endet mit „…“, wenn er nicht bis zu den Tasten passt (Box schon am größten).
        let font = egui::TextStyle::Button.resolve(ui.style());
        let x = icon.right() + 8.0;
        let galley = elided(ui, &h.label, font, text_color, keys_left - x);
        truncated = galley.elided;
        let pos = Pos2::new(x, rect.center().y - galley.size().y / 2.0);
        ui.painter().galley(pos, galley, text_color);
    }
    // Pfeil rechts (nur beim Darüberfahren), öffnet Anheften/Lösen.
    let mut out = RowAct::None;
    let arrow_resp = ui.interact(arrow, resp.id.with("pin"), Sense::click());
    if hovered || egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&arrow_resp)) {
        let c = arrow.center();
        let color = if arrow_resp.hovered() {
            visuals.strong_text_color()
        } else {
            visuals.weak_text_color()
        };
        ui.painter().add(egui::Shape::convex_polygon(
            vec![
                c + vec2(-3.0, -5.0),
                c + vec2(4.0, 0.0),
                c + vec2(-3.0, 5.0),
            ],
            color,
            egui::Stroke::NONE,
        ));
    }
    egui::Popup::menu(&arrow_resp).show(|ui| {
        let text = if pinned {
            tr!("command-box-unpin")
        } else {
            tr!("command-box-pin")
        };
        if ui.button(text).clicked() {
            out = RowAct::Pin;
        }
    });
    if matches!(out, RowAct::Pin) {
        return out;
    }
    let resp = match (&h.enabled, truncated) {
        (Ok(()), false) => resp,
        (Ok(()), true) => resp.on_hover_text(&h.label),
        (Err(why), false) => resp.on_hover_text(why),
        (Err(why), true) => resp.on_hover_text(format!("{}\n{why}", h.label)),
    };
    if resp.clicked() && !arrow_resp.hovered() && ok {
        RowAct::Run
    } else if resp.hovered() && ui.ctx().input(|i| i.pointer.delta() != egui::Vec2::ZERO) {
        RowAct::Hover
    } else {
        out
    }
}

/// `text` in einer Zeile, höchstens `max_w` breit; was nicht passt, endet mit „…“
/// (`Galley::elided`).
pub fn elided(
    ui: &egui::Ui,
    text: &str,
    font: egui::FontId,
    color: Color32,
    max_w: f32,
) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_string(), font, color);
    job.wrap = egui::text::TextWrapping {
        max_width: max_w.max(0.0),
        max_rows: 1,
        break_anywhere: true,
        overflow_character: Some('…'),
    };
    ui.fonts_mut(|f| f.layout_job(job))
}
