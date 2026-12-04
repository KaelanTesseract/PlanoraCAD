//! Oberfläche der Zeitleiste: Abspielknöpfe, Schrittreihe, Marker und Stand.

use super::drag;
use super::model::{
    SelectMods, StepState, StepView, clear_selection, click_step, effective_selection,
    find_in_browser, marker_here, marker_position, move_marker, move_steps, status as status_line,
    steps,
};
use crate::icons::{self, Icon, IconSource};
use crate::shell::{self, ShellMode, ShellState};
use crate::state::AppState;
use crate::{browser, properties, shell_panels, theme, viewport};
use egui::{Rect, pos2, vec2};
use planora_feature::{DropTarget, FeatureId, FeatureKind};
use planora_i18n::{DisplayUnit, tr};

/// Kante eines Schrittsymbols.
pub(super) const STEP_SIZE: f32 = 30.0;
/// Rand zwischen Schrittfläche und gezeichnetem Symbol.
pub(super) const STEP_PAD: f32 = 7.0;
/// Kante des Warnzeichens an einem Schritt mit Fehler.
const WARN_SIZE: f32 = 12.0;
/// Abstand zwischen zwei Schritten; in seiner Mitte steht der Marker.
const STEP_GAP: f32 = theme::SPACE_1;
/// Breite des Markers (Fläche zum Ziehen; gezeichnet wird eine Linie mit Griff).
const MARKER_W: f32 = 12.0;
/// So breit bleibt die Schrittreihe mindestens, bevor der Stand rechts kürzer wird oder entfällt
/// (drei Schritte mit Marker).
const MIN_STRIP: f32 = 3.0 * (STEP_SIZE + STEP_GAP) + MARKER_W;
/// Takt beim Abspielen in Sekunden.
const PLAY_INTERVAL: f64 = 0.6;
/// Höchstzahl der Maße im Hinweis zu einem Schritt.
const HOVER_ROWS: usize = 2;

/// Kennung des Felds (auch für [`crate::shell_panels::field_rects`]).
pub(crate) fn bar_id() -> egui::Id {
    egui::Id::unique("planora-field-history")
}

fn rects_key() -> egui::Id {
    bar_id().with("rects")
}

/// Laufendes Abspielen (höchstens eines): Tab und Zeit des letzten Schritts.
#[derive(Clone, Copy)]
struct Playing {
    instance: u64,
    last: f64,
}

fn play_key() -> egui::Id {
    bar_id().with("play")
}

/// Läuft gerade ein Abspielen? Die Anwendung zählt das als Geste für Rückgängig: Die ganze
/// Wiedergabe wird höchstens ein Schritt, sonst würden die Schritte der Wiedergabe den echten
/// Rückgängig-Verlauf aus der Liste drängen.
#[doc(hidden)]
pub fn is_playing(ctx: &egui::Context) -> bool {
    playing(ctx).is_some()
}

fn playing(ctx: &egui::Context) -> Option<Playing> {
    ctx.data(|d| d.get_temp::<Playing>(play_key()))
}

fn stop_playing(ctx: &egui::Context) {
    ctx.data_mut(|d| d.remove::<Playing>(play_key()));
}

/// Markerstelle, zu der die Reihe im Tab `instance` zuletzt gerollt wurde.
fn revealed_key(instance: u64) -> egui::Id {
    bar_id().with(("revealed", instance))
}

fn marker_id(instance: u64) -> egui::Id {
    bar_id().with(("marker", instance))
}

/// Lage der Leiste und ihrer Teile im letzten Bild (für Tests und die Lage der Felder).
#[derive(Clone, Debug)]
pub struct BarRects {
    /// Das ganze Feld.
    pub bar: Rect,
    /// Sichtbarer Ausschnitt der Schrittreihe (sie rollt waagerecht).
    pub strip: Rect,
    /// Je Schritt die Fläche des Symbols (auch außerhalb des sichtbaren Ausschnitts).
    pub steps: Vec<(FeatureId, Rect)>,
    /// Fläche des Markers; leer ohne Schritte.
    pub marker: Rect,
    /// Abgeblendete Schritte (hinter dem Marker, unterdrückt oder übersprungen).
    pub dimmed: Vec<FeatureId>,
    /// Knöpfe: Beschriftung, Fläche, bedienbar.
    pub buttons: Vec<(String, Rect, bool)>,
    /// Stand rechts; leer, wenn er entfällt.
    pub status: Rect,
}

impl Default for BarRects {
    fn default() -> Self {
        BarRects {
            bar: Rect::NOTHING,
            strip: Rect::NOTHING,
            steps: Vec::new(),
            marker: Rect::NOTHING,
            dimmed: Vec::new(),
            buttons: Vec::new(),
            status: Rect::NOTHING,
        }
    }
}

/// Lage der Leiste aus dem letzten Bild; leer, wenn sie nicht gezeigt wurde.
pub fn bar_rects(ctx: &egui::Context) -> BarRects {
    ctx.data(|d| d.get_temp(rects_key())).unwrap_or_default()
}

/// Die Leiste ist in diesem Bild nicht da (Skizze, Zeichnung): keine alte Lage melden, und ein
/// laufendes Abspielen endet (es geht nach der Rückkehr nicht von selbst weiter).
pub(crate) fn forget(ctx: &egui::Context) {
    ctx.data_mut(|d| d.remove::<BarRects>(rects_key()));
    stop_playing(ctx);
}

/// Lage der Leiste in einem Fenster `content` ohne gemessene Felder (Geometrie des Modells mit
/// leeren Breiten).
#[doc(hidden)]
pub fn default_rect(content: Rect) -> Rect {
    shell::layout_in_mode(
        content,
        ShellMode::Model,
        &ShellState::default(),
        (0.0, 0.0),
        0.0,
        0.0,
        false,
        crate::shell::Undocked::default(),
    )
    .history
    .unwrap_or(Rect::NOTHING)
}

/// Zeichnet die Leiste an der Stelle aus der Lage der Felder (ohne Felder, etwa in Tests, aus
/// [`default_rect`]); nicht gesperrt.
pub fn show(ctx: &egui::Context, state: &mut AppState) {
    let rect = shell_panels::last_layout(ctx)
        .and_then(|r| r.history)
        .unwrap_or_else(|| default_rect(ctx.content_rect()));
    show_with(ctx, state, rect, None);
}

/// Was ein Bedienelement der Leiste auslöst; ausgeführt nach dem Zeichnen.
#[derive(Clone)]
enum Action {
    /// Klick auf einen Schritt (mit Strg/Umschalt: Mehrfachauswahl, Spec §4.7).
    Click(FeatureId, SelectMods),
    /// Klick ins Leere der Leiste oder Esc: die Auswahl leeren.
    ClearSelection,
    /// „Marker hierhin“ (Kontextmenü).
    MarkerHere(FeatureId),
    /// „Im Browser suchen“ (Kontextmenü; gilt für die ganze Auswahl, wenn der Schritt darin liegt).
    FindInBrowser(FeatureId),
    /// Doppelklick: Einstellungen bzw. Skizze öffnen.
    Open(FeatureId),
    Go(usize),
    Play,
    Pause,
    /// Kontextmenü eines Schritts (wie früher die Zeilen im Feature-Baum).
    Rename(FeatureId),
    ToggleSuppress(FeatureId),
    Delete(FeatureId),
    /// „Skizzenebene neu festlegen“ (nur bei Skizzen).
    RedefinePlane(FeatureId),
    /// „Verlorene Projektionen verwalten“ (nur bei Skizzen mit verlorenen Projektionen).
    ManageLostProjections(FeatureId),
    /// Ziehen: die Schritte an das Ziel verschieben (ein Rückgängig-Schritt, Task 9).
    MoveSteps(Vec<FeatureId>, DropTarget),
    /// Ziehen darf nicht beginnen: der Grund kommt in die Statuszeile.
    Hint(String),
}

/// Stand der Leiste: alle Features des Dokuments und der eine Marker.
struct Bar {
    instance: u64,
    steps: Vec<StepView>,
    /// [`marker_position`].
    pos: usize,
    /// [`status_line`].
    status: String,
}

impl Bar {
    fn len(&self) -> usize {
        self.steps.len()
    }
}

/// Zeichnet die Leiste in `rect`. `lock` (offene Rückfrage, alte Version; wie beim Befehlsfeld)
/// sperrt alle Bedienelemente und hält das Abspielen an; beim Überfahren steht der Grund.
pub fn show_with(ctx: &egui::Context, state: &mut AppState, rect: Rect, lock: Option<&str>) {
    // Während ein Schritt bearbeitet wird (Markersprung, Spec §4.10), ist die Leiste gesperrt:
    // kein Abspielen, kein Ziehen, kein Setzen des Markers.
    let editing = state.edit_lock();
    let lock = lock.or(editing.as_deref());
    let dark = state.dark;
    let instance = state.instance;
    let bar = Bar {
        instance,
        steps: steps(state),
        pos: marker_position(state),
        status: status_line(state),
    };
    let playing = playing(ctx).is_some_and(|p| p.instance == instance) && lock.is_none();
    let frame = theme::panel_frame(dark).inner_margin(egui::Margin::symmetric(
        theme::SPACE_3 as i8,
        theme::SPACE_1 as i8,
    ));
    let inner = shell_panels::inner_size(&frame, rect.size());
    let mut out = BarRects {
        bar: rect,
        ..BarRects::default()
    };
    let mut action = None;
    let view: &AppState = state;
    shell_panels::field(ctx, bar_id(), rect.min, frame, |ui| {
        ui.set_width(inner.x);
        ui.set_height(inner.y);
        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = theme::SPACE_1;
            ui.spacing_mut().button_padding.x = theme::SPACE_1;
            ui.add_enabled_ui(lock.is_none(), |ui| {
                let controls = (&bar, playing, lock);
                playback(ui, controls, &mut out, &mut action);
                ui.separator();
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let fit = status_fit(ui, &bar);
                    status(ui, &bar, dark, fit, &mut out);
                    if fit != Fit::Hidden {
                        ui.separator();
                    }
                    let w = ui.available_width().max(0.0);
                    ui.allocate_ui_with_layout(
                        vec2(w, inner.y),
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| {
                            strip(ui, view, &bar, inner.y, &mut out, &mut action);
                        },
                    );
                });
            });
        });
    });
    ctx.data_mut(|d| d.insert_temp(rects_key(), out));
    // Die einmaligen Wünsche gelten für dieses Bild.
    state.timeline_reveal = None;
    if std::mem::take(&mut state.timeline_play_toggle) && lock.is_none() && action.is_none() {
        action = Some(if playing { Action::Pause } else { Action::Play });
    }
    if let Some(action) = action {
        run(ctx, state, &bar, action);
    }
    tick(ctx, state, lock);
}

/// Knöpfe Anfang, zurück, Abspielen (beim Abspielen: Anhalten), vor, Ende. `controls`: Stand,
/// ob es gerade abspielt, Sperrgrund.
fn playback(
    ui: &mut egui::Ui,
    (bar, playing, lock): (&Bar, bool, Option<&str>),
    out: &mut BarRects,
    action: &mut Option<Action>,
) {
    let dark = ui.visuals().dark_mode;
    let (pos, len) = (bar.pos, bar.len());
    let (play_icon, play_label, play_action) = if playing {
        (Icon::HistoryPause, tr!("history-pause"), Action::Pause)
    } else {
        (Icon::HistoryPlay, tr!("history-play"), Action::Play)
    };
    let entries = [
        (
            Icon::HistoryStart,
            tr!("history-to-start"),
            pos > 0,
            Action::Go(0),
        ),
        (
            Icon::HistoryBack,
            tr!("history-step-back"),
            pos > 0,
            Action::Go(pos.saturating_sub(1)),
        ),
        (play_icon, play_label, playing || len > 0, play_action),
        (
            Icon::HistoryForward,
            tr!("history-step-forward"),
            pos < len,
            Action::Go(pos + 1),
        ),
        (
            Icon::ToTimelineEnd,
            tr!("history-to-end"),
            pos < len,
            Action::Go(len),
        ),
    ];
    let reason = lock.map(str::to_string);
    for (icon, label, possible, act) in entries {
        let on = possible;
        let r = ui
            .add_enabled_ui(on, |ui| {
                icons::source_icon_button(ui, IconSource::Font(icon), &label, dark)
            })
            .inner;
        let r = match &reason {
            Some(why) => r.on_disabled_hover_ui(|ui| {
                ui.strong(&label);
                ui.label(why);
            }),
            None => r.on_hover_text(&label),
        };
        if r.clicked() {
            *action = Some(act);
        }
        out.buttons.push((label, r.rect, on && ui.is_enabled()));
    }
}

/// Wie viel vom Stand rechts Platz hat, ohne die Schrittreihe unter [`MIN_STRIP`] zu drücken.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Fit {
    /// „Schritt 2 von 3“.
    Full,
    /// „2/3“.
    Short,
    /// Ohne Stand.
    Hidden,
}

/// Breite eines Textes in der Schrift der Beschriftungen.
fn text_width(ui: &egui::Ui, text: &str) -> f32 {
    let font = egui::TextStyle::Body.resolve(ui.style());
    ui.painter()
        .layout_no_wrap(text.to_string(), font, egui::Color32::PLACEHOLDER)
        .size()
        .x
}

/// Texte des Stands: lang und kurz.
fn status_texts(bar: &Bar) -> (String, String) {
    (bar.status.clone(), format!("{}/{}", bar.pos, bar.len()))
}

/// Wählt die längste Form des Stands, neben der die Schrittreihe noch [`MIN_STRIP`] breit
/// bleibt. Erst wird der Text kürzer, dann entfällt er, bevor die Reihe schrumpft.
fn status_fit(ui: &egui::Ui, bar: &Bar) -> Fit {
    let gap = ui.spacing().item_spacing.x;
    // Trennstrich mit Abständen.
    let sep = 2.0 * gap + 1.0;
    let avail = ui.available_width();
    let fits = |w: f32| avail - w - sep >= MIN_STRIP;
    let (long, short) = status_texts(bar);
    if fits(text_width(ui, &long)) {
        Fit::Full
    } else if fits(text_width(ui, &short)) {
        Fit::Short
    } else {
        Fit::Hidden
    }
}

/// Rechts der Stand: „Schritt n von m“, am Anfang „Vor Schritt 1“.
fn status(ui: &mut egui::Ui, bar: &Bar, dark: bool, fit: Fit, out: &mut BarRects) {
    let p = theme::palette(dark);
    let (long, short) = status_texts(bar);
    let text = match fit {
        Fit::Full => long,
        Fit::Short => short,
        Fit::Hidden => return,
    };
    let r = ui.label(egui::RichText::new(text).color(p.text_secondary));
    out.status = r.rect;
}

/// Die Schritte in einer waagerecht rollenden Reihe und der Marker darüber.
fn strip(
    ui: &mut egui::Ui,
    state: &AppState,
    bar: &Bar,
    height: f32,
    out: &mut BarRects,
    action: &mut Option<Action>,
) {
    // Ohne Mindestbreite: Die Reihe bleibt in ihrem Platz und läuft nicht unter den Stand.
    let area = egui::ScrollArea::horizontal()
        .id_salt(bar_id().with(("strip", bar.instance)))
        .min_scrolled_width(0.0)
        .auto_shrink([false, false]);
    let scroll = theme::scroll_area(ui, area, |ui| {
        ui.set_height(height);
        ui.spacing_mut().item_spacing.x = STEP_GAP;
        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
            // Platz für den Marker vor dem ersten und hinter dem letzten Schritt.
            ui.add_space(MARKER_W / 2.0);
            // Erst die Lage der Schritte, dann die Fläche des Markers, dann die Schritte selbst:
            // Sie liegen damit über dem Marker und bekommen Klicks an ihrem Rand, den die Fläche
            // des Markers überdeckt (gezogen wird der Marker dort trotzdem).
            let rects: Vec<(FeatureId, Rect)> = bar
                .steps
                .iter()
                .map(|v| {
                    let size = vec2(STEP_SIZE, STEP_SIZE);
                    (v.id, ui.allocate_exact_size(size, egui::Sense::hover()).0)
                })
                .collect();
            ui.add_space(MARKER_W / 2.0);
            let row = ui.max_rect();
            // Ein Klick ins Leere leert die Auswahl; die Fläche liegt unter Marker und Schritten.
            let background = ui.interact(
                row,
                bar_id().with(("background", bar.instance)),
                egui::Sense::click(),
            );
            if background.clicked() {
                *action = Some(Action::ClearSelection);
            }
            let hit = marker(ui, bar, &rects, row, action);
            let busy = drag::busy(ui.ctx(), bar.instance);
            let mut pressed = None;
            let mut clicks: Vec<(FeatureId, bool, bool)> = Vec::new();
            for (v, (_, rect)) in bar.steps.iter().zip(&rects) {
                let r = step_button(ui, state, v, *rect, bar);
                if r.is_pointer_button_down_on() {
                    pressed = Some(v.id);
                }
                if r.double_clicked() || r.clicked() {
                    clicks.push((v.id, r.double_clicked(), r.clicked()));
                }
                // Während eines Ziehens öffnet der Rechtsklick kein Menü, er bricht ab.
                if !busy {
                    step_menu(&r, state, v.id, action);
                }
                // „In Zeitleiste suchen“: ohne Gleiten zum Schritt rollen (einmalig).
                if state.timeline_reveal == Some(v.id) {
                    ui.scroll_to_rect_animation(
                        *rect,
                        Some(egui::Align::Center),
                        egui::style::ScrollAnimation::none(),
                    );
                }
                if v.state == StepState::Inactive {
                    out.dimmed.push(v.id);
                }
            }
            // Ziehen (Task 9): erst entscheiden, ob der Mausdruck ein Klick oder ein Zug ist.
            let outcome = drag::update(
                ui,
                state,
                &drag::Strip {
                    instance: bar.instance,
                    steps: &bar.steps,
                    gaps: &gaps(&rects),
                    row,
                    view: ui.clip_rect(),
                    pressed,
                },
            );
            match outcome {
                drag::Outcome::None => {
                    for (id, double, single) in clicks {
                        if double {
                            *action = Some(Action::Open(id));
                        } else if single {
                            let mods = ui.input(|i| SelectMods {
                                ctrl: i.modifiers.command || i.modifiers.ctrl,
                                shift: i.modifiers.shift,
                            });
                            *action = Some(Action::Click(id, mods));
                            // Danach bewegen die Pfeiltasten den Marker.
                            ui.memory_mut(|m| m.request_focus(marker_id(bar.instance)));
                        }
                    }
                }
                drag::Outcome::Taken => {}
                drag::Outcome::Hint(text) => *action = Some(Action::Hint(text)),
                drag::Outcome::Drop(ids, to) => *action = Some(Action::MoveSteps(ids, to)),
            }
            if let Some(hit) = &hit {
                paint_marker(ui, hit, row);
            }
            out.marker = hit.map_or(Rect::NOTHING, |h| h.rect);
            out.steps = rects;
        });
    });
    out.strip = scroll.inner_rect;
}

/// Ein Schritt in `rect`: Symbol in der Körperfarbe (abgeblendet, wenn er nicht berechnet wird),
/// bei einem Fehler mit Warnzeichen; gewählt mit Fläche. Beim Überfahren Name, die wichtigsten
/// Maße, gegebenenfalls der Fehler und der Hinweis auf den Doppelklick.
fn step_button(
    ui: &mut egui::Ui,
    state: &AppState,
    v: &StepView,
    rect: Rect,
    bar: &Bar,
) -> egui::Response {
    let dark = ui.visuals().dark_mode;
    let p = theme::palette(dark);
    let color = v.color.get(dark);
    let id = bar_id().with(("step", bar.instance, v.id));
    // Klicken und Ziehen (Umordnen, Task 9): erst ab [`drag::DRAG_THRESHOLD_PX`] Weg wird ein Zug.
    let response = ui.interact(rect, id, egui::Sense::click_and_drag());
    let enabled = ui.is_enabled();
    // Die Zeitleistenwahl gilt, solange `selected_feature` darin liegt; sonst die Baumwahl.
    let selection = effective_selection(state);
    let selected = if selection.is_empty() {
        state.selected_feature == Some(v.id)
    } else {
        selection.contains(&v.id)
    };
    let label = step_label(state, v);
    response
        .widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, enabled, selected, &label));
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        let radius = egui::CornerRadius::same(theme::RADIUS_SM);
        if selected {
            painter.rect_filled(rect, radius, p.bg_active);
        } else if enabled && response.hovered() {
            painter.rect_filled(rect, radius, p.bg_field);
        }
        let mut ink = color;
        if v.state == StepState::Inactive {
            ink = ink.gamma_multiply(theme::HISTORY_DIM_ALPHA);
        }
        if !enabled {
            ink = ink.gamma_multiply(theme::DISABLED_ALPHA);
        }
        let icon_rect = rect.shrink(STEP_PAD);
        match &v.plugin {
            // Plug-in-Körper: das Symbol des Plug-ins (unverfärbt, wie im Baum der Plug-ins; bei
            // einem nicht berechneten Schritt abgeblendet), ohne Symbol der allgemeine Stecker.
            Some(owner) => {
                let texture = state
                    .plugin_owners
                    .get(owner)
                    .and_then(|o| o.icon.as_ref())
                    .and_then(|i| crate::plugin_icons::texture(ui.ctx(), i, dark));
                match texture {
                    Some(t) => {
                        let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
                        let tint = egui::Rgba::from_white_alpha(f32::from(ink.a()) / 255.0);
                        painter.image(t.id(), icon_rect, uv, tint.into());
                    }
                    None => icons::paint_plugin_icon(painter, icon_rect, ink),
                }
            }
            None => icons::paint_feature_icon(painter, icon_rect, v.icon, ink),
        }
        // Fehler rot, Warnung gelb (Skizzen 6), je mit Warnzeichen in der Ecke.
        let badge = match v.state {
            StepState::Error(_) => Some(p.error),
            StepState::Warning(_) => Some(p.warning),
            StepState::Active | StepState::Inactive => None,
        };
        if let Some(badge) = badge {
            let warn = Rect::from_min_size(
                pos2(rect.right() - WARN_SIZE, rect.top()),
                vec2(WARN_SIZE, WARN_SIZE),
            );
            icons::paint_source(painter, warn, IconSource::Font(Icon::Warning), badge);
        }
    }
    theme::focus_ring(ui, &response);
    response.on_hover_ui(|ui| {
        ui.strong(&v.name);
        if let Some(f) = state.document.feature(v.id) {
            for (label, value) in hover_rows(state, &f.kind) {
                ui.label(format!("{label}: {value}"));
            }
        }
        // Ein Plug-in-Körper nennt sein Plug-in.
        if let Some(b) = state.document.plugin_body(v.id) {
            ui.label(
                egui::RichText::new(tr!(
                    "history-plugin-body-owner",
                    name = crate::plugin_look::owner_name(state, b)
                ))
                .color(p.text_secondary),
            );
        }
        match &v.state {
            StepState::Error(e) => {
                ui.colored_label(p.error, e);
            }
            StepState::Warning(w) => {
                ui.colored_label(p.warning, w);
            }
            StepState::Inactive => {
                ui.label(egui::RichText::new(tr!("history-rolled-back")).color(p.text_secondary));
            }
            StepState::Active => {}
        }
        let hint = match state.document.feature(v.id).map(|f| &f.kind) {
            Some(FeatureKind::Sketch(_)) => tr!("history-double-click-sketch"),
            _ => tr!("history-double-click-settings"),
        };
        ui.label(egui::RichText::new(hint).color(p.text_secondary));
        // Umordnen geht nur am Ende der Zeitleiste.
        if marker_position(state) != state.document.features().len() {
            ui.label(egui::RichText::new(tr!("history-move-hint")).color(p.text_secondary));
        }
    })
}

/// Der Name des Schritts für Screenreader: Nummer, Name und Zustand.
fn step_label(state: &AppState, v: &StepView) -> String {
    let n = state.document.index_of(v.id).map_or(0, |i| i + 1);
    let word = match v.state {
        StepState::Active => tr!("timeline-step-state-active"),
        StepState::Inactive => tr!("timeline-step-state-rolled-back"),
        StepState::Error(_) => tr!("timeline-step-state-error"),
        StepState::Warning(_) => tr!("timeline-step-state-warning"),
    };
    tr!(
        "timeline-step-label",
        n = n,
        name = v.name.clone(),
        state = word
    )
}

/// Kontextmenü eines Schritts: Bearbeiten, Umbenennen, Unterdrücken bzw. Aktivieren, Löschen
/// (die Befehle, die früher die Schrittzeilen im Feature-Baum hatten).
fn step_menu(r: &egui::Response, state: &AppState, id: FeatureId, action: &mut Option<Action>) {
    let items = step_menu_items(state, id);
    r.context_menu(|ui| {
        let last = items.len().saturating_sub(1);
        for (i, (label, a)) in items.iter().enumerate() {
            // „Löschen“ steht als letzter Eintrag hinter einer Trennlinie.
            if i == last {
                ui.separator();
            }
            if ui.button(label).clicked() {
                *action = Some(a.clone());
                ui.close();
            }
        }
    });
}

/// Die Schritte, auf die „Unterdrücken“, „Im Browser suchen“ und „Löschen“ wirken: die ganze
/// Auswahl, wenn `id` darin liegt, sonst nur `id` (die Auswahl wird dann dieser Schritt).
fn acting_ids(state: &mut AppState, id: FeatureId) -> Vec<FeatureId> {
    let selection = effective_selection(state);
    if selection.contains(&id) {
        selection
    } else {
        click_step(state, id, SelectMods::default());
        vec![id]
    }
}

/// Die Einträge des Kontextmenüs eines Schritts in der Reihenfolge von Spec §4.6; „Löschen“
/// zuletzt. Ohne „Gruppe erstellen“ (Task 12).
fn step_menu_items(state: &AppState, id: FeatureId) -> Vec<(String, Action)> {
    let suppressed = state.document.feature(id).is_some_and(|f| f.suppressed);
    let sketch = state
        .document
        .feature(id)
        .is_some_and(|f| matches!(f.kind, FeatureKind::Sketch(_)));
    let toggle = if suppressed {
        tr!("history-activate")
    } else {
        tr!("history-suppress")
    };
    let edit = if sketch {
        tr!("history-edit-sketch")
    } else {
        tr!("history-edit")
    };
    let mut items = vec![
        (edit, Action::Open(id)),
        (tr!("history-marker-here"), Action::MarkerHere(id)),
        (tr!("history-rename"), Action::Rename(id)),
        (toggle, Action::ToggleSuppress(id)),
        (tr!("history-find-in-browser"), Action::FindInBrowser(id)),
    ];
    if sketch {
        items.push((tr!("tree-redefine-plane"), Action::RedefinePlane(id)));
    }
    // Nur an Skizzen mit verlorenen Projektionen (Skizzen 11a).
    if crate::lost_projections_dialog::offers(state, id) {
        items.push((
            tr!("action-manage-lost-projections"),
            Action::ManageLostProjections(id),
        ));
    }
    items.push((tr!("history-delete"), Action::Delete(id)));
    items
}

/// Die Texte des Kontextmenüs eines Schritts (für Tests).
#[doc(hidden)]
pub fn step_menu_labels(state: &AppState, id: FeatureId) -> Vec<String> {
    step_menu_items(state, id)
        .into_iter()
        .map(|(label, _)| label)
        .collect()
}

/// Die wichtigsten Maße eines Schritts für den Hinweis: höchstens [`HOVER_ROWS`] Zeilen aus
/// [`properties::parameter_rows`], Maße (Längen, Grad) zuerst; ohne Maße die ersten Zeilen.
#[doc(hidden)]
pub fn hover_rows(state: &AppState, kind: &FeatureKind) -> Vec<(String, String)> {
    let (mut rows, rest): (Vec<_>, Vec<_>) = properties::parameter_rows(state, kind)
        .into_iter()
        .partition(|(_, value)| is_measure(value));
    rows.extend(rest);
    rows.truncate(HOVER_ROWS);
    rows
}

/// Ist `value` ein Maß: Länge mit dem Zeichen einer Anzeigeeinheit („12,50 mm“, „0,492 in“,
/// wie es die Formatierer schreiben) oder Winkel? Hängt nicht an der eingestellten Einheit.
#[doc(hidden)]
pub fn is_measure(value: &str) -> bool {
    value.ends_with('°')
        || [DisplayUnit::Millimeter, DisplayUnit::Zoll]
            .iter()
            .any(|u| value.ends_with(&format!(" {}", u.symbol())))
}

/// Lage der Lücken vor jedem Schritt und hinter dem letzten (die möglichen Markerstellen).
fn gaps(rects: &[(FeatureId, Rect)]) -> Vec<f32> {
    let mut gaps: Vec<f32> = rects
        .iter()
        .map(|(_, r)| r.left() - STEP_GAP / 2.0)
        .collect();
    if let Some((_, last)) = rects.last() {
        gaps.push(last.right() + STEP_GAP / 2.0);
    }
    gaps
}

/// Der Marker nach der Bedienung: Fläche, Lage der Linie und ob er den Fokus hat.
#[derive(Clone, Copy)]
struct MarkerHit {
    rect: Rect,
    x: f32,
    focused: bool,
}

/// Bedienung des Markers in der Lücke an der Markerstelle. Ziehen setzt ihn in die nächste Lücke
/// (bis ganz ans Ende); hat er den Fokus, bewegen ihn die Pfeile nach links und
/// rechts. Ändert sich die Stelle, rollt die Reihe, bis er sichtbar ist. `None` ohne Schritte;
/// gezeichnet wird er mit [`paint_marker`] nach den Schritten.
fn marker(
    ui: &mut egui::Ui,
    bar: &Bar,
    rects: &[(FeatureId, Rect)],
    row: Rect,
    action: &mut Option<Action>,
) -> Option<MarkerHit> {
    let gaps = gaps(rects);
    let &x = gaps.get(bar.pos)?;
    let rect = Rect::from_center_size(pos2(x, row.center().y), vec2(MARKER_W, row.height()));
    let response = ui.interact(rect, marker_id(bar.instance), egui::Sense::click_and_drag());
    let enabled = ui.is_enabled();
    response.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::Role::Slider,
            enabled,
            tr!("history-marker-label", pos = bar.pos, len = bar.len()),
        )
    });
    // Der Marker liest nur die Pfeiltasten: Esc, Entf und Eingabe bleiben für die Ansicht.
    viewport::focus_is_not_typing(ui.ctx(), response.id);
    if response.clicked() || response.drag_started() {
        response.request_focus();
    }
    // Esc leert die Auswahl, solange der Marker die Tasten hat (nach einem Klick auf einen Schritt).
    // Während eines Ziehens gehört Esc dem Ziehen (es bricht nur ab).
    if response.has_focus()
        && !drag::busy(ui.ctx(), bar.instance)
        && ui.input(|i| i.key_pressed(egui::Key::Escape))
    {
        *action = Some(Action::ClearSelection);
    }
    if response.dragged()
        && let Some(pointer) = response.interact_pointer_pos()
    {
        let nearest = gaps
            .iter()
            .enumerate()
            .min_by(|a, b| (a.1 - pointer.x).abs().total_cmp(&(b.1 - pointer.x).abs()))
            .map(|(i, _)| i);
        if let Some(i) = nearest.filter(|i| *i != bar.pos) {
            *action = Some(Action::Go(i));
        }
    }
    if response.has_focus() {
        ui.memory_mut(|m| {
            m.set_focus_lock_filter(
                response.id,
                egui::EventFilter {
                    horizontal_arrows: true,
                    // Sonst gibt egui den Fokus bei Esc ab, bevor die Leiste die Auswahl leert.
                    escape: true,
                    ..Default::default()
                },
            );
        });
        let (left, right) = ui.input_mut(|i| {
            (
                i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowLeft),
                i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowRight),
            )
        });
        if left && bar.pos > 0 {
            *action = Some(Action::Go(bar.pos - 1));
        } else if right && bar.pos < bar.len() {
            *action = Some(Action::Go(bar.pos + 1));
        }
    }
    // Nach einer Änderung der Stelle in den sichtbaren Ausschnitt springen
    // (ohne Gleiten: beim Ziehen und Abspielen folgte die Reihe sonst verzögert); erst als
    // erledigt merken, wenn dieser Durchgang gilt.
    let shown = bar.pos;
    let key = revealed_key(bar.instance);
    if ui.ctx().data(|d| d.get_temp::<usize>(key)) != Some(shown) {
        ui.scroll_to_rect_animation(rect, None, egui::style::ScrollAnimation::none());
        if !ui.ctx().will_discard() {
            ui.ctx().data_mut(|d| d.insert_temp(key, shown));
        }
    }
    Some(MarkerHit {
        rect,
        x,
        focused: response.has_focus(),
    })
}

/// Zeichnet den Marker als senkrechte Linie mit Griff (über den Schritten).
fn paint_marker(ui: &egui::Ui, hit: &MarkerHit, row: Rect) {
    let dark = ui.visuals().dark_mode;
    let p = theme::palette(dark);
    let color = if ui.is_enabled() {
        p.marker
    } else {
        p.marker.gamma_multiply(theme::DISABLED_ALPHA)
    };
    let x = hit.x;
    let painter = ui.painter();
    painter.line_segment(
        [pos2(x, row.top() + 2.0), pos2(x, row.bottom() - 2.0)],
        egui::Stroke::new(2.0, color),
    );
    let handle = Rect::from_center_size(pos2(x, row.top() + 5.0), vec2(10.0, 8.0));
    painter.rect_filled(
        handle,
        egui::CornerRadius::same(theme::RADIUS_XS / 2),
        color,
    );
    if hit.focused {
        painter.rect_stroke(
            hit.rect.expand(1.0),
            egui::CornerRadius::same(theme::RADIUS_XS),
            egui::Stroke::new(2.0, theme::accent(dark)),
            egui::StrokeKind::Outside,
        );
    }
}

/// Führt eine Aktion der Leiste aus. Fehler stehen danach in `state.message`.
fn run(ctx: &egui::Context, state: &mut AppState, bar: &Bar, action: Action) {
    match action {
        // Wie ein Klick auf die Zeile im Feature-Baum; mit Strg oder Umschalt eine Mehrfachwahl.
        Action::Click(id, mods) => click_step(state, id, mods),
        Action::ClearSelection => clear_selection(state),
        Action::MarkerHere(id) => {
            stop_playing(ctx);
            let _ = marker_here(state, id);
        }
        Action::FindInBrowser(id) => {
            let ids = acting_ids(state, id);
            find_in_browser(state, &ids);
        }
        // Wie ein Doppelklick im Feature-Baum; den Dialog öffnet die App aus `edit_request`
        // (siehe [`super::open_step`]).
        Action::Open(id) => {
            stop_playing(ctx);
            browser::edit(state, id);
        }
        Action::Go(position) => {
            stop_playing(ctx);
            let _ = move_marker(state, position);
        }
        Action::Play => {
            // Am Ende beginnt das Abspielen von vorn.
            if bar.pos >= bar.len() && move_marker(state, 0).is_err() {
                return;
            }
            let last = ctx.input(|i| i.time);
            let p = Playing {
                instance: bar.instance,
                last,
            };
            ctx.data_mut(|d| d.insert_temp(play_key(), p));
            ctx.request_repaint_after_secs(PLAY_INTERVAL as f32);
        }
        Action::Pause => stop_playing(ctx),
        // Das Fenster „Umbenennen“ und die Rückfrage zeichnet der Feature-Baum.
        Action::Rename(id) => {
            if let Some(f) = state.document.feature(id) {
                state.rename_draft = Some((id, f.name.clone()));
            }
        }
        Action::ToggleSuppress(id) => {
            stop_playing(ctx);
            let ids = acting_ids(state, id);
            if ids.len() > 1 {
                // Alle bekommen den Zustand, der dem geklickten Schritt bevorsteht.
                let suppress = state.document.feature(id).is_some_and(|f| !f.suppressed);
                let _ = browser::set_suppressed_many(state, &ids, suppress);
            } else {
                let _ = browser::toggle_suppress(state, id);
            }
        }
        Action::Delete(id) => {
            stop_playing(ctx);
            let ids = acting_ids(state, id);
            if ids.len() > 1 {
                browser::request_delete_many(state, &ids);
            } else {
                browser::request_delete(state, id);
            }
        }
        Action::RedefinePlane(id) => {
            stop_playing(ctx);
            let _ = state.start_redefine_sketch_plane(id);
        }
        Action::ManageLostProjections(id) => {
            stop_playing(ctx);
            state.open_lost_projections(id);
        }
        Action::MoveSteps(ids, to) => {
            stop_playing(ctx);
            let _ = move_steps(state, &ids, to);
        }
        Action::Hint(text) => state.message = Some(text),
    }
}

/// Abspielen: alle [`PLAY_INTERVAL`] Sekunden ein Schritt vor; hält am Ende, bei einem Fehler,
/// einem anderen Tab oder einer Sperre an. Nur solange es läuft, wird ein neues Bild angefordert.
fn tick(ctx: &egui::Context, state: &mut AppState, lock: Option<&str>) {
    let Some(Playing { instance, last }) = playing(ctx) else {
        return;
    };
    let stop = || stop_playing(ctx);
    if lock.is_some() || instance != state.instance {
        stop();
        return;
    }
    let len = state.document.features().len();
    if marker_position(state) >= len {
        stop();
        return;
    }
    let now = ctx.input(|i| i.time);
    let waited = now - last;
    if waited < PLAY_INTERVAL {
        ctx.request_repaint_after_secs((PLAY_INTERVAL - waited) as f32);
        return;
    }
    let next = marker_position(state) + 1;
    if move_marker(state, next).is_err() || next >= len {
        stop();
        return;
    }
    let p = Playing {
        instance,
        last: now,
    };
    ctx.data_mut(|d| d.insert_temp(play_key(), p));
    ctx.request_repaint_after_secs(PLAY_INTERVAL as f32);
}
