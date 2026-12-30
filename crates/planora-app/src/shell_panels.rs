//! Schwebende Felder (Graphit, Etappe B): oben Menü und Tabs, links der Feature-Baum (mit den
//! Zeichnungen, über die ganze Spalte; die Projekte stehen im Fenster „Projekte“), rechts
//! Eigenschaften oder Versionen, links unten die Statuszeile und bei alten Versionen ein
//! schmaler Hinweis unter dem oberen Feld. Jedes Feld ist ein `egui::Area` an der Stelle aus
//! [`shell::layout_in_mode`]; die Inhalte zeichnen die bisherigen Bereichsfunktionen. Im
//! Skizzenmodus (Etappe C) bleibt der Baum links wie in Fusion, Eigenschaften und Befehlsfeld
//! entfallen; Leiste, Skizzenfeld und Fuß zeichnet `sketch_panel::show` an den hier berechneten
//! Rechtecken. Im Zeichnungsmodus bleibt
//! der Baum links; Werkzeugfeld, Ansichtsfeld (statt Eigenschaften) und Hinweisfeld (statt des
//! Befehlsfelds) zeichnet `drawing_view::show_with` an den hier berechneten Rechtecken. Im Modell
//! steht über dem Befehlsfeld die Verlaufsleiste (`history_bar::show_with`).
//!
//! Breiten und Höhen kommen aus der Geometrie (keine Rückkopplung über die Feldgröße). Status und
//! Hinweis werden vorab gesetzt (der Hinweis bis zu zwei Zeilen, der Status bis zu drei und er
//! wächst nach oben). Das obere und das untere Feld messen ihre Wunschbreite und ihre
//! Mindestbreite; beide werden für das nächste Bild gemerkt. Ändert sich eine Breite, oder
//! läuft gerade der unsichtbare erste Größen-Durchgang eines Felds, wird der Durchgang verworfen
//! und sofort wiederholt (wie bei `prompts::window`), damit kein Feld ein Bild lang falsch steht.
//!
//! Das Befehlsfeld unten lässt dem Status die Breite, die dessen Text in zwei Zeilen braucht:
//! Es wird bei langen Meldungen schmaler (der Inhalt rollt), aber nie unter die drei Chips mit
//! Trennstrich. Reicht der Rest dem Status nicht, bricht er in bis zu drei Zeilen um.

use egui::{Vec2, vec2};

use crate::app::{self, CreateKind, PlanoraApp};
use crate::detach::{self, DetachState, Head, Place, WindowEvent, WindowSpec};
use crate::dialog::DockButton;
use crate::drawing_state::WorkArea;
use crate::keymap::{self, Action};
use crate::shell::{self, RightTab, ShellMode, ShellRects};
use crate::state::AppState;
use crate::workarea_switcher::Choice;
use crate::{browser, history_bar, icons, logo, properties, tabs, theme, versions_panel, viewport};
use planora_i18n::tr;
use planora_kernel::BoolOp;
use planora_plugin_host::command_places::CommandPlace;

/// Breite, bis zu der die Tab-Leiste nicht umbricht (sie rollt waagerecht statt dessen).
const TABS_UNWRAPPED: f32 = 100_000.0;

fn top_id() -> egui::Id {
    egui::Id::unique("planora-field-top")
}

fn left_id() -> egui::Id {
    egui::Id::unique("planora-field-left")
}

fn right_id() -> egui::Id {
    egui::Id::unique("planora-field-right")
}

fn status_id() -> egui::Id {
    egui::Id::unique("planora-field-status")
}

/// Kennung des Texts der Statuszeile (Tab-Halt für die Bedienhilfe).
pub fn status_text_id() -> egui::Id {
    status_id().with("text")
}

fn bottom_id() -> egui::Id {
    egui::Id::unique("planora-field-bottom")
}

fn banner_id() -> egui::Id {
    egui::Id::unique("planora-field-banner")
}

/// Werkzeugleiste des Skizzenmodus (gezeichnet von [`crate::sketch_panel::show`]).
pub(crate) fn sketch_strip_id() -> egui::Id {
    egui::Id::unique("planora-field-sketch-strip")
}

/// Skizzenfeld rechts (gezeichnet von [`crate::sketch_panel::show`]).
pub(crate) fn sketch_side_id() -> egui::Id {
    egui::Id::unique("planora-field-sketch-side")
}

/// Fußfeld des Skizzenmodus (gezeichnet von [`crate::sketch_panel::show`]).
pub(crate) fn sketch_foot_id() -> egui::Id {
    egui::Id::unique("planora-field-sketch-foot")
}

/// Werkzeugfeld der Zeichnung (gezeichnet von [`crate::drawing_view::show_with`]).
pub(crate) fn drawing_tool_id() -> egui::Id {
    egui::Id::unique("planora-field-drawing-tool")
}

/// Ansichtsfeld der Zeichnung rechts (gezeichnet von [`crate::drawing_view::show_with`]).
pub(crate) fn drawing_view_id() -> egui::Id {
    egui::Id::unique("planora-field-drawing-view")
}

/// Hinweisfeld der Zeichnung unten (gezeichnet von [`crate::drawing_view::show_with`]).
pub(crate) fn drawing_hint_id() -> egui::Id {
    egui::Id::unique("planora-field-drawing-hint")
}

/// Gemerkte Wunschbreite des Werkzeugfelds der Zeichnung (beide Zeilen ohne Rollen, mit Rand).
pub(crate) fn drawing_tool_width_key() -> egui::Id {
    drawing_tool_id().with("wanted")
}

/// Hinweis zu den Tasten im Skizzenmodus; steht nur beim Überfahren der Statuszeile da.
pub fn sketch_keys_hint() -> String {
    tr!("shell-sketch-keys-hint")
}

/// Gemerkte Wunschbreite des Fußfelds (Hinweis, Status, „Skizze fertig stellen“, Rand).
pub(crate) fn sketch_foot_width_key() -> egui::Id {
    sketch_foot_id().with("wanted")
}

/// Gemerkte Mindestbreite des Fußfelds (Status, „Skizze fertig stellen“, Rand; der Hinweis kürzt sich).
pub(crate) fn sketch_foot_min_key() -> egui::Id {
    sketch_foot_id().with("min")
}

/// Modus der Oberfläche für den Zustand eines Tabs: offene Skizze, sonst Zeichnung oder Modell.
pub fn mode_of(state: &AppState) -> ShellMode {
    if state.sketch_session.is_some() {
        ShellMode::Sketch
    } else if matches!(
        state.drawing_ui.area,
        crate::drawing_state::WorkArea::Drawing(_)
    ) {
        ShellMode::Drawing
    } else if state.canvas_workspace().is_some() {
        ShellMode::Canvas
    } else {
        ShellMode::Model
    }
}

/// Gemerkte Wunschbreite des oberen Felds (außen).
fn top_width_key() -> egui::Id {
    top_id().with("wanted")
}

/// Gemerkte Breite, die das obere Feld neben dem Programmzeichen braucht (außen).
fn top_base_key() -> egui::Id {
    top_id().with("base")
}

/// Mindestbreite des Hinweisfelds der Zeichnung (außen); ein langer Status bricht dann um.
const DRAWING_HINT_MIN_W: f32 = 2.0 * shell::MIN_FIELD_W;

/// Platz, den die Tab-Leiste neben dem Menü mindestens bekommt (etwa ein Tab).
const MIN_TABS_W: f32 = 120.0;

/// Platz, den die Tab-Leiste samt „Neu“ neben dem Programmzeichen mindestens behält (etwa zwei
/// Tabs); mit weniger Platz fehlt das Zeichen, damit der aktive Tab ganz zu sehen bleibt.
const ICON_TABS_W: f32 = 2.0 * MIN_TABS_W;

/// Gemerkte Mindestbreite des oberen Felds: Menü, Trennstrich, [`MIN_TABS_W`], Rand.
fn top_min_key() -> egui::Id {
    top_id().with("min")
}

/// Gemerkte Breite der Menüknöpfe im oberen Feld.
fn menu_width_key() -> egui::Id {
    top_id().with("menu")
}

/// Gemerkte Wunschbreite des unteren Befehlsfelds (Aufgabe 5).
fn bottom_width_key() -> egui::Id {
    bottom_id().with("wanted")
}

/// Gemerkte Mindestbreite des Befehlsfelds (drei Chips, Trennstrich, Rand).
fn bottom_min_key() -> egui::Id {
    bottom_id().with("min")
}

pub(crate) fn stored(ctx: &egui::Context, key: egui::Id) -> Option<f32> {
    ctx.data(|d| d.get_temp::<f32>(key))
}

/// Verwirft den Durchgang. Lehnt egui das ab (höchstens `max_passes` Durchgänge je Bild), wird
/// wenigstens sofort ein neues Bild angefordert, damit kein veraltetes Bild stehen bleibt.
#[doc(hidden)]
pub fn discard(ctx: &egui::Context, reason: &'static str) {
    ctx.request_discard(reason);
    if !ctx.will_discard() {
        ctx.request_repaint();
    }
}

/// Merkt sich eine gemessene Breite; weicht sie von der zuletzt gemerkten ab, wird der Durchgang
/// verworfen und mit der neuen Breite wiederholt.
pub(crate) fn remember_width(ui: &egui::Ui, key: egui::Id, width: f32) {
    let old = stored(ui.ctx(), key);
    ui.ctx().data_mut(|d| d.insert_temp(key, width));
    if old.is_some_and(|o| (o - width).abs() > 0.5) {
        discard(ui.ctx(), "Panel: width changed");
    }
}

/// Aktiver Tab und Tabzahl, zu denen die Tab-Leiste zuletzt gerollt wurde.
fn revealed_key() -> egui::Id {
    top_id().with("revealed")
}

/// Breite des Symbols „Neu“ hinter der Tab-Leiste im letzten Bild.
fn new_tab_width_key() -> egui::Id {
    top_id().with("new-tab")
}

/// Höchstzahl der Zeilen in Status und Hinweis; erst darüber endet der Text mit „…“.
const MAX_ROWS: usize = 2;

/// Höchstzahl der Zeilen im Status: bei schmalem Platz (Befehlsfeld daneben) bis zu drei.
const STATUS_ROWS: usize = 3;
/// So viel Breite behält der Text der Statuszeile neben der ganzen Knopfleiste mindestens: genug
/// für rund 160 Zeichen in [`STATUS_ROWS`] Zeilen.
const STATUS_MIN_W: f32 = 360.0;

/// Bricht `text` (Textstil `Body`) bei `max_width` um, höchstens `rows` Zeilen.
pub(crate) fn wrapped(
    ctx: &egui::Context,
    text: &str,
    color: egui::Color32,
    max_width: f32,
    rows: usize,
) -> std::sync::Arc<egui::Galley> {
    let font = egui::TextStyle::Body.resolve(&ctx.global_style());
    let mut job = egui::text::LayoutJob::single_section(
        text.to_owned(),
        egui::TextFormat::simple(font, color),
    );
    job.wrap = egui::text::TextWrapping {
        max_width,
        max_rows: rows,
        break_anywhere: false,
        overflow_character: Some('…'),
    };
    ctx.fonts_mut(|f| f.layout_job(job))
}

/// Breite von `text` in einer Zeile (Textstil `Body`).
fn natural_width(ctx: &egui::Context, text: &str) -> f32 {
    wrapped(
        ctx,
        text,
        egui::Color32::PLACEHOLDER,
        f32::INFINITY,
        MAX_ROWS,
    )
    .size()
    .x
    .ceil()
}

/// Schmalste Breite, in der `text` ohne Kürzung in höchstens [`MAX_ROWS`] Zeilen passt.
fn two_row_width(ctx: &egui::Context, text: &str) -> f32 {
    let full = natural_width(ctx, text);
    let (mut lo, mut hi) = (0.0_f32, full);
    for _ in 0..12 {
        let mid = (lo + hi) / 2.0;
        if wrapped(ctx, text, egui::Color32::PLACEHOLDER, mid, MAX_ROWS).elided {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    hi.ceil()
}

/// Was ein Klick auf einen Zusatz der Statuszeile auslöst.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum StatusAction {
    /// Die Meldung zum Update öffnen.
    UpdateNotice,
    /// Der Knopf einer Plug-in-Meldung: den Befehl des Plug-ins ausführen.
    PluginCommand { plugin: String, command: String },
    /// „Abbrechen“ neben dem Balken eines Jobs: den gezeigten Job abbrechen.
    CancelJob { plugin: String, id: u64 },
}

/// Ein Zusatz rechts neben dem Text der Statuszeile: der Knopf einer Plug-in-Meldung, der
/// Fortschrittsbalken der Plug-ins (bei einem Job mit „Abbrechen“, dann „+n“), der Hinweis auf
/// ein Update (anklickbar: öffnet die Meldung) oder „Update wird vorbereitet …“.
#[derive(Clone, Debug)]
pub(crate) struct StatusExtra {
    pub text: String,
    /// Anklickbar mit dieser Wirkung.
    pub action: Option<StatusAction>,
    /// Gesperrt (gedämpft, ohne Wirkung) mit diesem Grund beim Überfahren.
    pub locked: Option<String>,
    /// Ein Fortschrittsbalken mit `text` als Beschriftung: Anteil (`None`: unbestimmt).
    pub progress: Option<Option<f32>>,
}

impl StatusExtra {
    fn text(text: String, action: Option<StatusAction>) -> StatusExtra {
        StatusExtra {
            text,
            action,
            locked: None,
            progress: None,
        }
    }
}

/// Mindestbreite eines Fortschrittsbalkens in der Statuszeile.
const PROGRESS_W: f32 = 140.0;

/// Zusätze der Statuszeile: der Knopf der aktuellen Plug-in-Meldung und der jüngste Balken der
/// Plug-ins ([`crate::plugin_status`]), dann der Stand der Meldung zum Update
/// ([`crate::update_dialog`]): nach „Jetzt aktualisieren“ der Stand des Updates
/// ([`crate::update_install::status_text`]; bei geschlossener Meldung anklickbar, er öffnet sie
/// wieder), sonst solange ein Update vorgemerkt und die Meldung zu ist „Update verfügbar: <Version>“.
fn status_extra(app: &PlanoraApp, now: f64) -> Vec<StatusExtra> {
    let mut out = Vec::new();
    let log = &app.ws.plugins.status;
    if let Some(e) = plugin_status_shown(app, now)
        && let Some((label, command)) = &e.button
    {
        let locked = if log.current_button_enabled(now) {
            crate::plugin_places::lock(&app.ws)
        } else {
            Some(tr!("status-button-stopped"))
        };
        out.push(StatusExtra {
            locked,
            ..StatusExtra::text(
                label.clone(),
                Some(StatusAction::PluginCommand {
                    plugin: e.plugin.clone(),
                    command: command.clone(),
                }),
            )
        });
    }
    if let Some((bar, n)) = log.shown_progress() {
        out.push(StatusExtra {
            progress: Some(bar.fraction),
            ..StatusExtra::text(bar.label.clone(), None)
        });
        // Ein Job lässt sich abbrechen (nur der gezeigte; „Alle abbrechen“ gibt es nicht); ist er
        // fertig und wartet nur noch sein Ergebnis, gibt es nichts mehr abzubrechen.
        if let Some(id) = bar.cancellable.filter(|_| !bar.waits) {
            out.push(StatusExtra::text(
                tr!("status-cancel-job"),
                Some(StatusAction::CancelJob {
                    plugin: bar.plugin.clone(),
                    id,
                }),
            ));
        }
        if n > 1 {
            out.push(StatusExtra::text(
                tr!("status-progress-more", count = n - 1),
                None,
            ));
        }
    }
    let notice = &app.update_dialog;
    if notice.installing {
        // Erst nach der Rückfrage: solange sie offen ist, startet noch nichts neu.
        let restarting = app.restart_locked();
        out.push(StatusExtra::text(
            crate::update_install::status_text(app.installer.state(), restarting),
            (!notice.open).then_some(StatusAction::UpdateNotice),
        ));
    } else if let Some(update) = app.pending_notice.as_ref().filter(|_| !notice.open) {
        out.push(StatusExtra::text(
            crate::update_dialog::status_hint(&update.latest.version),
            Some(StatusAction::UpdateNotice),
        ));
    }
    out
}

/// Breite eines Zusatzes (ein Balken mindestens [`PROGRESS_W`]).
fn one_extra_width(ctx: &egui::Context, e: &StatusExtra) -> f32 {
    let text = natural_width(ctx, &e.text);
    match e.progress {
        Some(_) => PROGRESS_W.max(text + 2.0 * theme::SPACE_3),
        None => text,
    }
}

/// Breite der Zusätze samt Abstand davor (0 ohne Zusatz).
fn extra_width(ctx: &egui::Context, extras: &[StatusExtra]) -> f32 {
    extras
        .iter()
        .map(|e| one_extra_width(ctx, e) + theme::SPACE_3)
        .sum()
}

/// Was in einem Textfeld angeklickt wurde.
#[derive(Default)]
struct FieldClicks {
    /// Ein Zusatz mit seiner Wirkung.
    extra: Option<StatusAction>,
    /// Der Text (nur mit `history`: er öffnet den Verlauf).
    text: Option<egui::Response>,
    /// Der Zeiger liegt auf dem Feld (auch auf einem Zusatz).
    hovered: bool,
}

/// Feld mit Text in bis zu zwei Zeilen: mindestens `min_h` hoch, sonst so hoch wie der Text.
/// `(grow_up, rows)`: höchstens `rows` Zeilen; `grow_up`: die Unterkante von `rect` bleibt fest (Status), sonst die Oberkante (Hinweis).
/// Wird der Text gekürzt, zeigt er sich beim Überfahren ganz. Die Zusätze `extras` stehen in
/// einer Zeile rechts neben dem Text, in der Akzentfarbe, wenn sie anklickbar sind; liefert, was
/// angeklickt wurde. Mit `history` ist der Text anklickbar (er öffnet den Verlauf der Plug-ins).
#[allow(clippy::too_many_arguments)]
fn text_field(
    ctx: &egui::Context,
    id: egui::Id,
    rect: egui::Rect,
    min_h: f32,
    (grow_up, rows): (bool, usize),
    dark: bool,
    (text, color, hover, extras): (String, egui::Color32, Option<String>, Vec<StatusExtra>),
    history: bool,
) -> FieldClicks {
    let frame = bar_frame(dark, min_h);
    let margin = frame.total_margin().sum();
    let inner_w = (rect.width() - margin.x).max(0.0);
    let extra_w = extra_width(ctx, &extras);
    let galley = wrapped(ctx, &text, color, (inner_w - extra_w).max(0.0), rows);
    let mut clicked = FieldClicks::default();
    let h = min_h.max(galley.size().y + margin.y);
    let y = if grow_up {
        rect.bottom() - h
    } else {
        rect.top()
    };
    field(ctx, id, egui::pos2(rect.left(), y), frame, |ui| {
        ui.set_width(inner_w);
        ui.set_height(h - margin.y);
        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
            let (r, _) = ui.allocate_exact_size(galley.size(), egui::Sense::hover());
            // Ziel für Hover und Bedienhilfe ist das ganze Feld samt Rand, nicht nur die Textzeile.
            let whole = ui
                .max_rect()
                .expand2(egui::vec2(margin.x / 2.0, margin.y / 2.0));
            // Für die Statuszeile ist das `status_text_id()`.
            let sense = if history {
                egui::Sense::click()
            } else {
                egui::Sense::focusable_noninteractive()
            };
            let response = ui.interact(whole, id.with("text"), sense);
            clicked.hovered = ui.rect_contains_pointer(whole);
            // Tab-Halt nur zum Vorlesen: der Fokus hier sperrt keine Tasten der Ansicht und ist
            // als Fokusrahmen sichtbar.
            viewport::focus_is_not_typing(ctx, response.id);
            theme::focus_ring(ui, &response);
            let enabled = ui.is_enabled();
            // Der Tastenhinweis steht auch im Namen für die Bedienhilfe, der sichtbare Text bleibt kurz.
            let label = match hover {
                Some(ref h) => format!("{text}. {h}"),
                None => text.clone(),
            };
            response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, enabled, &label));
            let elided = galley.elided;
            ui.painter().galley(r.min, galley, color);
            if history {
                clicked.text = Some(response.clone());
            }
            if elided {
                response.on_hover_text(text);
            } else if let Some(h) = hover {
                response.on_hover_text(h);
            }
            for extra in extras {
                ui.add_space(theme::SPACE_3);
                if let Some(fraction) = extra.progress {
                    progress_bar(ui, ctx, &extra, fraction);
                    continue;
                }
                if let Some(action) = extra_label(ui, dark, extra) {
                    clicked.extra = Some(action);
                }
            }
        });
    });
    clicked
}

/// Ein Fortschrittsbalken der Statuszeile mit Beschriftung (ohne Anteil: unbestimmt, bewegt).
fn progress_bar(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    extra: &StatusExtra,
    fraction: Option<f32>,
) {
    let bar = egui::ProgressBar::new(fraction.unwrap_or(0.0))
        .desired_width(one_extra_width(ctx, extra))
        .desired_height(theme::ROW_H)
        .text(extra.text.clone())
        .animate(fraction.is_none());
    ui.add(bar);
}

/// Ein Zusatz als Text: anklickbar in der Akzentfarbe, gesperrt gedämpft mit dem Grund beim
/// Überfahren, sonst in `text_secondary`. Liefert die Wirkung eines Klicks.
fn extra_label(ui: &mut egui::Ui, dark: bool, extra: StatusExtra) -> Option<StatusAction> {
    let p = theme::palette(dark);
    let action = extra.action.filter(|_| extra.locked.is_none());
    let (ink, sense) = match (&action, &extra.locked) {
        (Some(_), _) => (p.accent, egui::Sense::click()),
        (None, Some(_)) => (p.text_muted, egui::Sense::hover()),
        (None, None) => (p.text_secondary, egui::Sense::hover()),
    };
    let response = ui.add(
        egui::Label::new(egui::RichText::new(extra.text).color(ink))
            .extend()
            .selectable(false)
            .sense(sense),
    );
    if let Some(reason) = extra.locked {
        response.on_hover_text(reason);
        return None;
    }
    let action = action?;
    theme::focus_ring(ui, &response);
    response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
        .then_some(action)
}

/// Innenmaß eines Felds mit Rahmen `frame` und Außenmaß `outer` (Rand und Strich abgezogen).
pub(crate) fn inner_size(frame: &egui::Frame, outer: Vec2) -> Vec2 {
    (outer - frame.total_margin().sum()).max(Vec2::ZERO)
}

/// Rahmen einer einzeiligen Leiste der Höhe `height`: wie [`theme::panel_frame`], der Rand oben
/// und unten so, dass genau eine Zeile ([`theme::ROW_H`]) hineinpasst.
pub(crate) fn bar_frame(dark: bool, height: f32) -> egui::Frame {
    let frame = theme::panel_frame(dark);
    let v = ((height - 2.0 * frame.stroke.width - theme::ROW_H) / 2.0).max(0.0);
    frame.inner_margin(egui::Margin::symmetric(theme::SPACE_3 as i8, v as i8))
}

/// Inhalt eines Seitenfelds in genau `inner.x` Breite und höchstens `inner.y` Höhe. Ein Feld ist
/// so groß wie sein Inhalt; wäre ein Inhalt breiter (egui bricht z. B. Zeilen in waagerechten
/// Reihen nicht um), wüchse das Feld über seine Spalte und deckte den Navigationswürfel ab.
/// Deshalb belegt der Inhalt eine eigene Fläche, deren Größe nicht in das Feld zurückwirkt, und
/// wird am Innenrand des Rahmens (`margin`) abgeschnitten. Die Inhalte selbst sind so gesetzt,
/// dass sie in die Breite passen (Hand-Prüfung Haltepunkt 2).
pub(crate) fn side_column<R>(
    ui: &mut egui::Ui,
    inner: Vec2,
    margin: f32,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    let rect = egui::Rect::from_min_size(ui.cursor().min, inner);
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect)
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    child.set_clip_rect(rect.expand(margin).intersect(ui.clip_rect()));
    let r = add_contents(&mut child);
    let height = child.min_rect().height().min(inner.y);
    ui.advance_cursor_after_rect(egui::Rect::from_min_size(rect.min, vec2(inner.x, height)));
    r
}

/// Ein Feld: Area an `pos` mit Rahmen `frame`. Der erste, unsichtbare Größen-Durchgang eines
/// neuen Felds wird verworfen, damit es schon im ersten Bild sichtbar an seiner Stelle steht.
///
/// Rand: egui sucht Widgets in einem Kreis (`interact_radius`) um den Zeiger und lässt die
/// Ebenen darunter mitzählen, solange kein Widget der oberen Ebene den ganzen Kreis abdeckt.
/// Knapp innerhalb des Feldrands galt so der 3D-Bereich (bzw. die Skizze) darunter noch als
/// „hovered“: Mausrad, Ziehen und Vorschau gingen durch. Ein unsichtbares Widget (nur Hover)
/// über dem Feld, um `interact_radius` vergrößert, deckt den Kreis ab, sobald der Zeiger im Feld
/// ist. Knapp außerhalb deckt es ihn nicht ab: dort bleibt der Bereich darunter erreichbar.
pub(crate) fn field<R>(
    ctx: &egui::Context,
    id: egui::Id,
    pos: egui::Pos2,
    frame: egui::Frame,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    theme::field_area(id, pos)
        .show(ctx, |ui| {
            if ui.is_sizing_pass() {
                discard(ui.ctx(), "Panel: first sizing pass");
            }
            let shown = frame.show(ui, add_contents);
            let radius = ui.style().interaction.interact_radius;
            ui.interact(
                shown.response.rect.expand(radius),
                id.with("rand"),
                egui::Sense::hover(),
            );
            shown.inner
        })
        .inner
}

/// Welche Plätze gerade im eigenen Fenster liegen. Während eines Bilds liegt der Zustand in
/// `ctx.data` ([`crate::detach::install`]), sonst (Tests) in `app.ws.detach`. Gefragt wird nur
/// nach den Plätzen, die der Modus zeigt (Baum, dazu Skizzenfeld oder rechte Spalte):
/// So prüft [`crate::detach::is_undocked`] den Monitor beim Wechsel in den Modus neu, nicht
/// laufend.
pub fn undocked_places(ctx: &egui::Context, app: &PlanoraApp) -> shell::Undocked {
    use crate::detach::{DetachState, Place, is_undocked, with_state};
    let sketch = mode_of(&app.ws.active_tab().state) == ShellMode::Sketch;
    // Der Baum bleibt beim Wechsel in die Skizze und zurück stehen; seinen Monitor prüft der
    // Wechsel trotzdem.
    let last = egui::Id::unique("planora-undocked-mode");
    if ctx.data_mut(|d| std::mem::replace(d.get_temp_mut_or(last, sketch), sketch)) != sketch {
        crate::detach::recheck(ctx, Place::Tree);
    }
    let of = |s: &DetachState| shell::Undocked {
        tree: is_undocked(ctx, s, Place::Tree),
        right: !sketch && is_undocked(ctx, s, Place::Right),
        sketch_side: sketch && is_undocked(ctx, s, Place::SketchSide),
    };
    with_state(ctx, |s| of(s)).unwrap_or_else(|| of(&app.ws.detach))
}

/// Zeichnet alle Felder (Area-basiert) und liefert die freie Fläche; Reihenfolge: Felder vor dem
/// Viewport-Aufruf des Aufrufers.
pub fn show_fields(ctx: &egui::Context, app: &mut PlanoraApp) -> egui::Rect {
    let content = ctx.content_rect();
    let now = ctx.input(|i| i.time);
    // Vor der ersten Messung: oben so breit wie möglich.
    let top_w = stored(ctx, top_width_key()).unwrap_or(content.width());
    let layout = |app: &PlanoraApp| {
        // Der Status ist so breit wie sein Text in einer Zeile (die Geometrie begrenzt ihn).
        let tab = app.ws.active_tab();
        let status = status_line_of(app, now);
        let margin = bar_frame(tab.state.dark, shell::STATUS_H)
            .total_margin()
            .sum()
            .x;
        // Die Zusätze (Knopf, Balken, Hinweis auf ein Update) stehen einzeilig daneben.
        let extra = extra_width(ctx, &status_extra(app, now));
        let status_w = natural_width(ctx, &status.0) + extra + margin;
        // Das Befehlsfeld lässt dem Status die Breite, die sein Text in zwei Zeilen braucht
        // (Meldungen und Hinweise bleiben ganz lesbar); reicht der Platz nicht, rollt das Feld.
        let status_need = two_row_width(ctx, &status.0) + extra + margin;
        let bottom_cap = content.width() - 2.0 * (shell::SHELL_INSET + shell::GAP + status_need);
        // Im Skizzenmodus steht unten das Fußfeld statt des Befehlsfelds (gleiche Regeln).
        let mode = mode_of(&tab.state);
        let (wanted_key, min_key) = if mode == ShellMode::Sketch {
            (sketch_foot_width_key(), sketch_foot_min_key())
        } else {
            (bottom_width_key(), bottom_min_key())
        };
        // Das Feld bleibt immer da: mindestens die drei Chips mit Trennstrich; der Status nimmt
        // den Rest links davon (bis zu drei Zeilen, sonst gekürzt mit vollem Text beim Überfahren).
        // Im Modell verkürzt eine lange Meldung die Knopfleiste nicht, solange neben der ganzen
        // Leiste [`STATUS_MIN_W`] für den Text bleiben: Dann kürzt die Meldung (Handtest dev.10).
        let status_least = STATUS_MIN_W + extra + margin;
        let bottom_cap = if mode == ShellMode::Model {
            let whole = content.width() - 2.0 * (shell::SHELL_INSET + shell::GAP + status_least);
            match stored(ctx, wanted_key) {
                Some(wanted) if wanted <= whole => bottom_cap.max(wanted),
                _ => bottom_cap,
            }
        } else {
            bottom_cap
        };
        let bottom_w = match stored(ctx, wanted_key) {
            // Das Hinweisfeld der Zeichnung nimmt die ganze Breite, die der Status ihm lässt,
            // mindestens aber [`DRAWING_HINT_MIN_W`].
            _ if matches!(mode, ShellMode::Drawing | ShellMode::Canvas) => {
                bottom_cap.max(DRAWING_HINT_MIN_W)
            }
            Some(wanted) => wanted
                .min(bottom_cap)
                .max(stored(ctx, min_key).unwrap_or(0.0)),
            None => 0.0,
        };
        let top_min = stored(ctx, top_min_key()).unwrap_or(0.0);
        let undocked = undocked_places(ctx, app);
        let rects = shell::layout_in_mode(
            content,
            mode,
            &app.shell,
            (top_w, top_min),
            bottom_w,
            status_w,
            tab.read_only,
            undocked,
        );
        let mut rects = rects;
        // Das Werkzeugfeld der Zeichnung ist so breit wie sein Inhalt (mittig, höchstens so breit
        // wie zwischen den Spalten).
        if let (Some(tool), Some(wanted)) = (rects.tool, stored(ctx, drawing_tool_width_key())) {
            rects.tool = Some(shell::fit_tool(tool, wanted));
        }
        (rects, status, tab.state.dark)
    };
    let (rects, _, _) = layout(app);
    let mode_before = mode_of(&app.ws.active_tab().state);
    top_field(ctx, &rects, app);
    // Im Skizzenmodus zeichnet `sketch_panel::show` Leiste, Skizzenfeld und Fuß an `rects`, im
    // Zeichnungsmodus `drawing_view::show_with` Werkzeug-, Ansichts- und Hinweisfeld.
    let undocked = undocked_places(ctx, app);
    if undocked.tree {
        tree_window(ctx, &rects, app);
    } else if rects.left.width() > 0.0 {
        left_field(ctx, &rects, app);
    }
    if mode_before == ShellMode::Canvas {
        canvas_tool_field(ctx, &rects, app);
    }
    if rects.strip.is_none() && rects.tool.is_none() {
        if undocked.right {
            right_window(ctx, &rects, app);
        } else {
            right_field(ctx, &rects, app);
        }
        bottom_field(ctx, &rects, app);
        history_field(ctx, &rects, app);
    } else {
        // Kein Befehlsfeld: auch keine Knopflagen aus einem früheren Bild melden.
        ctx.data_mut(|d| d.remove::<Vec<(String, egui::Rect)>>(buttons_key()));
        history_bar::forget(ctx);
    }
    // Die Felder können den Tab gewechselt oder eine Meldung gesetzt haben: Status und Hinweis
    // zeigen schon den neuen Stand.
    // Wechselte dabei der Modus, stimmen die Felder dieses Durchgangs nicht mehr: verwerfen.
    if mode_of(&app.ws.active_tab().state) != mode_before {
        discard(ctx, "Moduswechsel");
    }
    let (rects, status, dark) = layout(app);
    let hover = (mode_of(&app.ws.active_tab().state) == ShellMode::Sketch
        && app.ws.active_tab().state.message.is_none())
    .then_some(sketch_keys_hint());
    let extra = status_extra(app, now);
    let history = app.ws.plugins.status.history().next().is_some();
    let clicks = text_field(
        ctx,
        status_id(),
        rects.status,
        shell::STATUS_H,
        (true, STATUS_ROWS),
        dark,
        (status.0, status.1, hover, extra),
        history,
    );
    // Solange der Zeiger auf der Statuszeile liegt, läuft die Meldung des Plug-ins nicht ab: ihr
    // Knopf verschwindet nicht unter dem Zeiger (Handtest F3).
    // Gehalten wird nur, was die Zeile gerade zeigt (nicht eine Meldung hinter einem Hinweis
    // des Programms).
    let shown = plugin_status_shown(app, now).is_some();
    app.ws.plugins.status.hover(now, clicks.hovered && shown);
    let state = &mut app.ws.active_tab_mut().state;
    if let Some(left) = state.expire_info(now, clicks.hovered) {
        ctx.request_repaint_after(std::time::Duration::from_secs_f64(left));
    }
    // Ein Klick auf den Text zeigt den Verlauf der Plug-in-Meldungen.
    let mut chosen = clicks.extra;
    if let Some(text) = &clicks.text {
        let lock = crate::plugin_places::lock(&app.ws);
        let log = &app.ws.plugins.status;
        let shown = egui::Popup::from_toggle_button_response(text)
            .id(status_history_id())
            .align(egui::RectAlign::TOP_START)
            .show(|ui| crate::plugin_status::history_ui(ui, log, dark, lock.as_deref()));
        if let Some((plugin, command)) = shown.and_then(|r| r.inner) {
            chosen = Some(StatusAction::PluginCommand { plugin, command });
        }
    }
    // Eine Meldung mit Ablaufzeit verschwindet auch ohne Eingabe.
    if let Some(at) = app.ws.plugins.status.expires_at(now) {
        ctx.request_repaint_after(std::time::Duration::from_secs_f64((at - now).max(0.0)));
    }
    match chosen {
        Some(StatusAction::UpdateNotice) => app.open_update_notice(),
        Some(StatusAction::PluginCommand { plugin, command }) => {
            crate::plugin_status::run_button(&mut app.ws, &plugin, &command);
        }
        Some(StatusAction::CancelJob { plugin, id }) => app.ws.plugins.host.cancel_job(&plugin, id),
        None => {}
    }
    banner_field(ctx, &rects, app);
    ctx.data_mut(|d| d.insert_temp(layout_key(), rects));
    rects.free
}

fn layout_key() -> egui::Id {
    egui::Id::unique("planora-field-layout")
}

/// Geometrie der Felder aus dem letzten Bild (für Tests).
#[doc(hidden)]
pub fn last_layout(ctx: &egui::Context) -> Option<ShellRects> {
    ctx.data(|d| d.get_temp(layout_key()))
}

/// Gemerkte Wunschbreite des Werkzeugfelds der Zeichnung (für Tests).
#[doc(hidden)]
pub fn drawing_tool_wanted(ctx: &egui::Context) -> Option<f32> {
    stored(ctx, drawing_tool_width_key())
}

/// Rechtecke der sichtbaren schwebenden Seitenfelder (links, rechts, Skizzenleiste) aus dem
/// letzten Bild; die Wertefelder am Zeiger weichen ihnen aus.
pub(crate) fn side_rects(ctx: &egui::Context) -> [Option<egui::Rect>; 3] {
    [left_id(), right_id(), sketch_side_id()].map(|id| {
        ctx.memory(|m| {
            m.areas()
                .is_visible(&egui::LayerId::new(egui::Order::Middle, id))
                .then(|| m.area_rect(id))
                .flatten()
        })
    })
}

/// Tatsächlich belegte Rechtecke der sichtbaren Felder, je mit Namen (für Tests). Gelesen wird
/// der Stand, den egui am Ende des vorigen Bildes gespeichert hat; nach einem Bild also die
/// Felder dieses Bildes. Die Seitenfelder sind so hoch wie ihr Inhalt, höchstens wie die Spalte.
#[doc(hidden)]
pub fn field_rects(ctx: &egui::Context) -> Vec<(&'static str, egui::Rect)> {
    [
        ("oben", top_id()),
        ("links", left_id()),
        ("rechts", right_id()),
        ("unten", bottom_id()),
        ("Status", status_id()),
        ("Hinweis", banner_id()),
        ("Leiste", sketch_strip_id()),
        ("Skizze", sketch_side_id()),
        ("Fuß", sketch_foot_id()),
        ("Werkzeugfeld", drawing_tool_id()),
        ("Ansichtsfeld", drawing_view_id()),
        ("Hinweisfeld", drawing_hint_id()),
        ("Verlauf", history_bar::bar_id()),
    ]
    .into_iter()
    .filter(|(_, id)| {
        ctx.memory(|m| {
            m.areas()
                .is_visible(&egui::LayerId::new(egui::Order::Middle, *id))
        })
    })
    .filter_map(|(name, id)| ctx.memory(|m| m.area_rect(id)).map(|r| (name, r)))
    .collect()
}

/// Innenabstand links und rechts der Knöpfe „Rückgängig“ und „Wiederholen“.
const HISTORY_PAD: f32 = 2.0;

fn history_key() -> egui::Id {
    top_id().with("history")
}

/// Beschriftung und Lage der Knöpfe „Rückgängig“ und „Wiederholen“ im oberen Feld im letzten
/// Bild (für Tests).
#[doc(hidden)]
pub fn history_buttons_seen(ctx: &egui::Context) -> Vec<(String, egui::Rect)> {
    ctx.data(|d| d.get_temp::<Vec<(String, egui::Rect)>>(history_key()))
        .unwrap_or_default()
}

/// Knöpfe „Rückgängig“ und „Wiederholen“ (nur Symbole, eng gesetzt): dieselben Wege wie das
/// Menü „Bearbeiten“ (bei offenem Fenster bedienbar, es schließt sich; bei offener Skizze der
/// Skizzenverlauf). Gesperrt wie dort (nichts zu tun, alte Version, Export schreibt) und wie das
/// ganze Feld bei offener Rückfrage; beim Überfahren Name und Grund.
fn history_buttons(ui: &mut egui::Ui, ws: &mut crate::workspace::Workspace, dark: bool) {
    let lock = edit_lock(ws);
    let tab = ws.active_tab();
    let (undo_text, redo_text) = (
        app::undo_menu_text(tab.undo_label().as_deref()),
        app::redo_menu_text(tab.redo_label().as_deref()),
    );
    // Beim Überfahren der Menütext mit der (ersten) Taste aus der Tastenbelegung.
    let hint = |a, text: &str| crate::keymap::with_hint(&ws.keymap, a, text);
    let entries = [
        (
            icons::Icon::Undo,
            crate::keymap::Action::Undo.label(),
            hint(crate::keymap::Action::Undo, &undo_text),
            undo_text,
            tab.undo_blocked(),
            true,
        ),
        (
            icons::Icon::Redo,
            crate::keymap::Action::Redo.label(),
            hint(crate::keymap::Action::Redo, &redo_text),
            redo_text,
            tab.redo_blocked(),
            false,
        ),
    ];
    let mut seen = Vec::new();
    let mut step = None;
    ui.scope(|ui| {
        // Schmal gesetzt (20 px je Knopf), damit das Feld bei 1100 px Fensterbreite noch zwischen
        // die Spalten passt.
        ui.spacing_mut().item_spacing.x = theme::SPACE_1;
        ui.spacing_mut().button_padding.x = HISTORY_PAD;
        for (icon, label, hover, text, own, undo) in entries {
            let reason = lock.clone().or(own);
            let r = ui
                .add_enabled_ui(reason.is_none(), |ui| {
                    icons::source_icon_button(ui, icons::IconSource::Font(icon), &text, dark)
                })
                .inner;
            let r = match reason {
                Some(why) => explain(r, &label, &why),
                None => r.on_hover_text(hover),
            };
            if r.clicked() {
                step = Some(undo);
            }
            seen.push((label.clone(), r.rect));
        }
    });
    ui.ctx().data_mut(|d| d.insert_temp(history_key(), seen));
    match step {
        Some(true) => app::undo_active(ws),
        Some(false) => app::redo_active(ws),
        None => {}
    }
}

/// Menü + Rückgängig/Wiederholen + Trennstrich + Tabs (Tabs in waagerechter ScrollArea). Solange
/// eine Rückfrage offen ist, sind Menü, Knöpfe und Tabs gesperrt (sonst könnte z. B. „Speichern“
/// die Rückfrage ersetzen).
fn top_field(ctx: &egui::Context, rects: &ShellRects, app: &mut PlanoraApp) {
    let dark = app.ws.active_tab().state.dark;
    let frame = bar_frame(dark, shell::TOP_H);
    let inner = inner_size(&frame, rects.top.size());
    let margin = frame.total_margin().sum().x;
    let no_prompt = app.ws.prompt.is_none();
    let menu_w = stored(ctx, menu_width_key()).unwrap_or(inner.x);
    // Den aktiven Tab nur dann ins Bild rollen, wenn er oder die Tabzahl gewechselt hat (sonst
    // ließe sich die Leiste nicht frei rollen).
    let shown = (app.ws.active_tab().id, app.ws.tabs.len());
    let reveal = ctx.data(|d| d.get_temp::<(u64, usize)>(revealed_key())) != Some(shown);
    // Platz unter den Tabs für den Rollbalken: der untere Innenrand des Felds.
    let below_tabs = f32::from(frame.inner_margin.bottom);
    let mut switch = None;
    field(ctx, top_id(), rects.top.min, frame, |ui| {
        ui.set_width(inner.x);
        ui.set_height(inner.y);
        ui.horizontal_centered(|ui| {
            // Kleines Programmzeichen links vom Menü; sein Platz (mit Abstand) zählt zur
            // Wunsch- und Mindestbreite des Felds.
            // Es steht nur da, wenn das Feld damit und mit zwei Tabs ([`ICON_TABS_W`]) zwischen
            // die Spalten passt (`shell::top_icon_fits`; mehr Tabs rollen); vor der ersten Messung
            // fehlt es.
            let lead_w = logo::SMALL_SIZE + ui.spacing().item_spacing.x;
            let fits = stored(ctx, top_base_key())
                .is_some_and(|base| shell::top_icon_fits(ctx.content_rect().width(), base, lead_w));
            let image = if fits {
                logo::image(ctx, "top-64", logo::ICON_64, logo::SMALL_SIZE)
            } else {
                None
            };
            if let Some(image) = image {
                ui.add(image);
            }
            let menu = ui.allocate_ui(vec2(menu_w.min(ui.available_width()), inner.y), |ui| {
                ui.add_enabled_ui(no_prompt, |ui| {
                    app::menu_bar_measured(ui, &mut app.ws, &mut app.shell)
                })
                .inner
            });
            let (request, menu_natural) = menu.inner;
            // „Projekte …“, „Einstellungen …“, „Tastenkürzel …“ und „Rückmeldung …“ öffnen
            // Fenster der App.
            app.apply_menu_request(ctx, request);
            // Rückgängig und Wiederholen rechts neben dem Menü, in jedem Modus; ihr Platz zählt
            // zur Wunsch- und Mindestbreite des Felds (über `gap`; die Tabs rollen statt dessen).
            // Sie trennen Menü und Tabs selbst (kein Trennstrich).
            history_buttons(ui, &mut app.ws, dark);
            // Umschalter der Arbeitsbereiche: nur, wenn ein Plug-in Arbeitsbereiche anbietet (und
            // nicht in der Skizze: sie braucht die 3D-Ansicht).
            let list = crate::plugin_canvas::switcher_spaces(&app.ws);
            if !list.is_empty() {
                let free = no_prompt && app.ws.active_tab().state.sketch_session.is_none();
                let state = &mut app.ws.active_tab_mut().state;
                switch = ui
                    .add_enabled_ui(free, |ui| crate::workarea_switcher::show(ui, state, &list))
                    .inner;
            }
            // Das Symbol „Neu“ steht fest rechts hinter der rollenden Tab-Leiste: es bleibt immer
            // sichtbar, die Leiste bekommt die übrige Breite.
            let spacing = ui.spacing().item_spacing.x;
            let new_w = stored(ctx, new_tab_width_key()).unwrap_or(theme::ROW_H) + spacing;
            // Die Tab-Leiste reicht bis in den unteren Rand des Felds: ihr schwebender Rollbalken
            // liegt dort, unter den Namen der Tabs statt über ihnen. Das Feld selbst wird dadurch
            // nicht höher (eigene Fläche, belegt wird nur die Zeilenhöhe).
            let row = ui.max_rect();
            let area_rect = egui::Rect::from_min_max(
                egui::pos2(ui.cursor().left(), row.top()),
                egui::pos2(
                    (row.right() - new_w).max(ui.cursor().left()),
                    row.bottom() + below_tabs,
                ),
            );
            let mut strip = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(area_rect)
                    .layout(egui::Layout::left_to_right(egui::Align::Min)),
            );
            // Das Mausrad rollt die Tabs auch ohne Umschalt.
            strip.style_mut().always_scroll_the_only_direction = true;
            let area = egui::ScrollArea::horizontal()
                .id_salt("planora-field-tabs")
                .auto_shrink([true, true]);
            let tabs = theme::scroll_area(&mut strip, area, |ui| {
                ui.set_max_width(TABS_UNWRAPPED);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    ui.horizontal(|ui| {
                        ui.add_enabled_ui(no_prompt, |ui| {
                            tabs::show_tabs_only(ui, &mut app.ws, reveal)
                        });
                    });
                    ui.add_space(below_tabs);
                });
            });
            ui.advance_cursor_after_rect(egui::Rect::from_min_size(
                area_rect.min,
                vec2(tabs.inner_rect.width(), row.height()),
            ));
            let new_tab = ui
                .add_enabled_ui(no_prompt, |ui| tabs::new_tab_button(ui, &mut app.ws))
                .inner;
            remember_width(ui, new_tab_width_key(), new_tab.rect.width());
            let new_w = new_tab.rect.width() + spacing;
            // Wunschbreite: Menüknöpfe, Rückgängig/Wiederholen mit Abständen, alle Tabs, Symbol
            // „Neu“, Rand (`gap` umfasst die beiden Knöpfe). Die Mindestbreite lässt Tabs und
            // „Neu“ zusammen [`MIN_TABS_W`].
            let gap = tabs.inner_rect.left() - menu.response.rect.right();
            remember_width(ui, menu_width_key(), menu_natural);
            // Das Zeichen zählt nach der Regel mit, auch wenn es in diesem Durchgang noch fehlt:
            // so stehen die gemerkten Breiten schon nach dem ersten Durchgang fest (kein Sprung).
            let base = menu_natural + gap + tabs.content_size.x + new_w + margin;
            // Passen nicht alle Tabs, reicht dem Zeichen Platz für zwei: Weitere rollen.
            let tabs_w = (tabs.content_size.x + new_w).min(ICON_TABS_W);
            let base_min = menu_natural + gap + tabs_w + margin;
            let planned = if shell::top_icon_fits(ctx.content_rect().width(), base_min, lead_w) {
                lead_w
            } else {
                0.0
            };
            remember_width(
                ui,
                top_min_key(),
                planned + menu_natural + gap + MIN_TABS_W + margin,
            );
            remember_width(ui, top_base_key(), base_min);
            remember_width(ui, top_width_key(), planned + base);
            // Erst als erledigt merken, wenn dieser Durchgang gilt (sonst rollt der nächste).
            if !ui.ctx().will_discard() {
                ui.ctx().data_mut(|d| d.insert_temp(revealed_key(), shown));
            }
        });
    });
    match switch {
        Some(Choice::Area(WorkArea::Plugin(w)))
            if crate::canvas::window::is_detached(&app.ws.active_tab().state, w) =>
        {
            crate::canvas::window::raise(ctx, w);
        }
        Some(Choice::Area(to)) => crate::plugin_canvas::switch_area(&mut app.ws, to),
        Some(Choice::Detach(w)) => crate::canvas::window::detach(ctx, &mut app.ws, w),
        None => {}
    }
}

/// Feature-Baum (mit den Zeichnungen) in einer senkrechten ScrollArea über die ganze Höhe der
/// Spalte. Schreibgeschützt ist der Baum gesperrt.
fn left_field(ctx: &egui::Context, rects: &ShellRects, app: &mut PlanoraApp) {
    let dark = app.ws.active_tab().state.dark;
    let percent = app.ws.panel_transparency();
    let frame = browser::tree_frame(dark, percent);
    let inner = inner_size(&frame, rects.left.size());
    let read_only = app.ws.active_tab().read_only;
    let margin = f32::from(frame.inner_margin.left);
    field(ctx, left_id(), rects.left.min, frame, |ui| {
        // Feste Breite und Höchsthöhe aus der Geometrie, nicht aus der Feldgröße des letzten
        // Bildes (das gäbe eine Rückkopplung).
        side_column(ui, inner, margin, |ui| {
            let area = egui::ScrollArea::vertical()
                .id_salt("planora-field-left-scroll")
                .max_height(inner.y)
                .auto_shrink([false, true]);
            theme::scroll_area(ui, area, |ui| {
                let state = &mut app.ws.active_tab_mut().state;
                browser::show_in_panel(ui, state, read_only, percent);
            });
        });
        detach::with_state(ctx, |s| panel_dock_button(ui, Place::Tree, s, rects.left));
    });
}

/// Werkzeugfeld im Arbeitsbereich eines Plug-ins: die Leiste des Arbeitsbereichs. Ein Befehl läuft
/// wie aus dem Menü des Plug-ins ([`crate::plugin_document::run_command`]).
fn canvas_tool_field(ctx: &egui::Context, rects: &ShellRects, app: &mut PlanoraApp) {
    let (Some(rect), Some(w)) = (rects.tool, app.ws.active_tab().state.canvas_workspace()) else {
        return;
    };
    let Some((plugin, workspace)) = crate::canvas::registry::name(w) else {
        return;
    };
    let Some(space) = app
        .ws
        .plugins
        .host
        .workspaces()
        .into_iter()
        .find(|s| s.plugin == plugin && s.id == workspace)
    else {
        return;
    };
    let cmds = app.ws.plugins.host.commands();
    let icons = crate::canvas::toolbar::command_icons(&app.ws, &space, &cmds);
    let tab = app.ws.active_tab();
    let (dark, enabled) = (tab.state.dark, !tab.read_only);
    let prompt = app.ws.prompt.is_some();
    let detachable = detach::can_detach(ctx);
    match crate::canvas::toolbar::field(
        ctx,
        rect,
        dark,
        &space,
        (&cmds, &icons),
        (enabled && !prompt, detachable),
    ) {
        Some(crate::canvas::toolbar::Pick::Command(command)) => {
            let ctx = planora_plugin_host::runtime::CommandContext {
                workspace: Some(workspace.clone()),
                target: None,
            };
            crate::plugin_document::run_command_in(&mut app.ws, &plugin, &command, ctx);
        }
        Some(crate::canvas::toolbar::Pick::Detach) => {
            crate::canvas::window::detach(ctx, &mut app.ws, w);
        }
        None => {}
    }
}

/// Der Baum im eigenen Fenster (abgedockt), sonst wie [`left_field`]; das Fenster ist nicht
/// durchsichtig (dahinter liegt keine 3D-Ansicht). Rückfragen, die nicht aus dem Baumfenster
/// kamen, stehen danach im Hauptfenster.
fn tree_window(ctx: &egui::Context, rects: &ShellRects, app: &mut PlanoraApp) {
    let read_only = app.ws.active_tab().read_only;
    let title = tr!("tree-header");
    panel_window(ctx, Place::Tree, &title, rects.left, |ui| {
        let area = egui::ScrollArea::vertical()
            .id_salt("planora-field-left-scroll")
            .max_height(ui.available_height())
            .auto_shrink([false, true]);
        theme::scroll_area(ui, area, |ui| {
            let state = &mut app.ws.active_tab_mut().state;
            browser::show_in_panel(ui, state, read_only, 0);
        });
    });
    browser::main_window_prompts(ctx, &mut app.ws.active_tab_mut().state);
}

/// Die rechte Spalte (Eigenschaften | Versionen, aktiver Tab) im eigenen Fenster.
fn right_window(ctx: &egui::Context, rects: &ShellRects, app: &mut PlanoraApp) {
    let enabled = !app.ws.active_tab().read_only;
    let title = match app.shell.effective_right_tab() {
        RightTab::Properties => tr!("tab-properties"),
        RightTab::Versions => tr!("tab-versions"),
    };
    panel_window(ctx, Place::Right, &title, rects.right, |ui| {
        right_contents(ui, app, enabled);
    });
}

/// Symbol „Abdocken“ oben rechts im Feld des Platzes `place` (nur mit eigenen Fenstern, siehe
/// [`detach::can_detach`]). Ein Klick dockt das Feld ab: Es springt ab dem nächsten Bild an
/// der Stelle seiner Spalte `rect_points` (Punkte des Hauptfensters) als eigenes Fenster heraus.
pub fn panel_dock_button(
    ui: &mut egui::Ui,
    place: Place,
    state: &mut DetachState,
    rect_points: egui::Rect,
) {
    let ctx = ui.ctx().clone();
    if !detach::can_detach(&ctx) {
        return;
    }
    // Innenfläche des Felds (wie im abgedockten Fenster): dort steht das Symbol an derselben
    // Stelle wie dort „Andocken“.
    let m = theme::panel_frame(ui.visuals().dark_mode).total_margin();
    let area = egui::Rect::from_min_max(
        rect_points.min + vec2(m.left, m.top),
        rect_points.max - vec2(m.right, m.bottom),
    );
    if crate::dialog::corner_dock_icon(ui, area, detach::dock_band(place), DockButton::Undock) {
        let origin = ctx
            .input(|i| i.viewport().inner_rect)
            .map_or(Vec2::ZERO, |r| r.min.to_vec2());
        let ppp = ctx.pixels_per_point();
        state.set(
            place,
            detach::to_physical(rect_points.translate(origin), ppp),
        );
        ctx.request_repaint();
    }
}

/// Zeigt den Inhalt des abgedockten Felds `place` im eigenen Fenster (Größe wie gemerkt,
/// anfangs die Spalte; Höhe und Breite frei änderbar). „Andocken“ und das Schließen durch das
/// Betriebssystem (Alt+F4) docken es wieder an. Nur aufrufen, solange der Modus das Feld zeigt:
/// Ohne Aufruf schließt egui das Fenster selbst.
pub(crate) fn panel_window<R>(
    ctx: &egui::Context,
    place: Place,
    title: &str,
    column: egui::Rect,
    add_contents: impl FnMut(&mut egui::Ui) -> R,
) -> Option<R> {
    detach::with_state(ctx, |state| {
        let ppp = ctx.pixels_per_point();
        let size = state
            .get(place)
            .map_or(vec2(theme::PANEL_WIDTH, column.height()), |w| {
                detach::to_points(w, ppp).size()
            });
        let spec = WindowSpec {
            place,
            title,
            inner_size: size,
            resizable: true,
            focus_on_open: false,
            closable: false,
            head: Head::Overlay {
                band: detach::dock_band(place),
            },
        };
        let (r, event) = detach::show_window(ctx, state, spec, add_contents);
        if event != WindowEvent::None {
            state.undock(place);
            ctx.request_repaint();
        }
        r
    })
    .flatten()
}

/// Umschalter Eigenschaften | Versionen (nur wenn Versionen eingeblendet sind) und darunter der
/// Inhalt in einer senkrechten ScrollArea. Schreibgeschützt sind die Eigenschaften gesperrt.
fn right_field(ctx: &egui::Context, rects: &ShellRects, app: &mut PlanoraApp) {
    let dark = app.ws.active_tab().state.dark;
    let frame = theme::panel_frame(dark);
    let inner = inner_size(&frame, rects.right.size());
    let enabled = !app.ws.active_tab().read_only;
    let margin = f32::from(frame.inner_margin.left);
    field(ctx, right_id(), rects.right.min, frame, |ui| {
        side_column(ui, inner, margin, |ui| right_contents(ui, app, enabled));
        detach::with_state(ctx, |s| panel_dock_button(ui, Place::Right, s, rects.right));
    });
}

/// Inhalt des rechten Felds (siehe [`right_field`]).
fn right_contents(ui: &mut egui::Ui, app: &mut PlanoraApp, enabled: bool) {
    // Mit Umschalter steht der Name des Bereichs dort; ohne ihn zeigt der Inhalt seinen Kopf.
    let switch = app.shell.versions_visible;
    if switch {
        let mut tab = app.shell.effective_right_tab();
        ui.horizontal(|ui| {
            theme::frameless(ui.style_mut());
            for (which, label) in [
                (RightTab::Properties, tr!("tab-properties")),
                (RightTab::Versions, tr!("tab-versions")),
            ] {
                let r = ui.selectable_label(tab == which, label);
                theme::focus_ring(ui, &r);
                if r.clicked() {
                    tab = which;
                }
            }
        });
        app.shell.right_tab = tab;
        ui.add_space(theme::SPACE_2);
    }
    let tab = app.shell.effective_right_tab();
    let area = egui::ScrollArea::vertical()
        .id_salt(("planora-field-right-scroll", tab == RightTab::Versions))
        .max_height(ui.available_height())
        .auto_shrink([false, true]);
    theme::scroll_area(ui, area, |ui| match tab {
        RightTab::Properties => {
            let state = &mut app.ws.active_tab_mut().state;
            ui.add_enabled_ui(enabled, |ui| {
                if switch {
                    properties::show_content(ui, state);
                } else {
                    properties::show(ui, state);
                }
            });
        }
        RightTab::Versions => {
            versions_panel::show_with_header(ui, &mut app.ws, &mut app.versions_ui, !switch);
        }
    });
}

/// Was ein Knopf des Befehlsfelds auslöst; dieselben Funktionen wie im Menü.
#[derive(Clone, Copy)]
enum Command {
    Boolean(BoolOp),
    Create(CreateKind),
    /// `true`: Fase, sonst Verrunden.
    Blend(bool),
    /// Ein Befehl des Menüs „Bearbeiten“.
    Modify(Action),
}

/// Warum Befehlsfeld und Knöpfe Rückgängig/Wiederholen gerade gesperrt sind (wie das Menü).
fn edit_lock(ws: &crate::workspace::Workspace) -> Option<String> {
    let tab = ws.active_tab();
    if ws.prompt.is_some() {
        Some(tr!("menu-answer-prompt-first"))
    } else if tab.read_only {
        Some(tr!("shell-old-version-readonly"))
    } else {
        None
    }
}

fn buttons_key() -> egui::Id {
    bottom_id().with("buttons")
}

/// Beschriftung und Lage aller Knöpfe des Befehlsfelds im letzten Bild (für Tests). Beschriftung
/// wie im Menü, bei den Chips der Name ohne „ …“.
#[doc(hidden)]
pub fn bottom_buttons(ctx: &egui::Context) -> Vec<(String, egui::Rect)> {
    ctx.data(|d| d.get_temp::<Vec<(String, egui::Rect)>>(buttons_key()))
        .unwrap_or_default()
}

/// Chip in den Farben `(Fläche, Schrift)` aus der Palette; beim Überfahren und Drücken wird die
/// Fläche zur Schriftfarbe hin heller bzw. kräftiger ([`theme::chip_fill`]). `pad` ist der Rand
/// links und rechts der Schrift.
fn chip(
    ui: &mut egui::Ui,
    label: &str,
    pad: f32,
    (fill, ink): (egui::Color32, egui::Color32),
) -> egui::Response {
    let enabled = ui.is_enabled();
    let galley = ui.painter().layout_no_wrap(
        label.to_owned(),
        egui::TextStyle::Button.resolve(ui.style()),
        ink,
    );
    let size = vec2(galley.size().x + 2.0 * pad, theme::ROW_H);
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, label));
    if ui.is_rect_visible(rect) {
        let fade = |c: egui::Color32| if enabled { c } else { c.gamma_multiply(0.45) };
        let shown = theme::chip_fill(
            fill,
            ink,
            enabled && response.hovered(),
            enabled && response.is_pointer_button_down_on(),
        );
        ui.painter().rect_filled(
            rect,
            egui::CornerRadius::same(theme::RADIUS_MD),
            fade(shown),
        );
        let pos = rect.center() - galley.size() / 2.0;
        ui.painter().galley(pos, galley, fade(ink));
    }
    theme::focus_ring(ui, &response);
    response
}

/// Gesperrter Knopf: Beschriftung und Grund beim Überfahren.
fn explain(response: egui::Response, label: &str, reason: &str) -> egui::Response {
    response.on_disabled_hover_ui(|ui| {
        ui.strong(label);
        ui.label(reason);
    })
}

/// Unteres Befehlsfeld: Abkürzungen zu Menüaktionen (Boolesche Operationen als Chips, dann die
/// Erzeugen- und Bearbeiten-Aktionen als Symbolknöpfe). Jeder Knopf ruft dieselbe Funktion wie
/// der Menüeintrag und ist wie das Menü gesperrt (alte Version, offene Rückfrage). Im Skizzen-Modus
/// gibt es das Feld nicht (dort steht das Fußfeld der Skizze). Zu schmal für alle Knöpfe, rollt
/// der Inhalt waagerecht.
fn bottom_field(ctx: &egui::Context, rects: &ShellRects, app: &mut PlanoraApp) {
    let dark = app.ws.active_tab().state.dark;
    let p = theme::palette(dark);
    let frame = bar_frame(dark, shell::BOTTOM_H);
    let inner = inner_size(&frame, rects.bottom.size());
    let margin = frame.total_margin().sum().x;
    let lock = edit_lock(&app.ws).or_else(|| app.ws.active_tab().state.insert_lock());
    let boolean_blocked = app.ws.active_tab().state.boolean_blocked();
    let blend_blocked = app.ws.active_tab().state.blend_blocked();
    let mut command = None;
    let mut create_sketch = false;
    // Befehle der Plug-ins in der Leiste: gesperrt wie das Feld und bei gesperrtem Dokument.
    let plugin_lock = lock.clone().or_else(|| crate::plugin_places::lock(&app.ws));
    let mut plugin_pick: Option<(String, String)> = None;
    let mut seen: Vec<(String, egui::Rect)> = Vec::new();
    let mut chips_end = 0.0;
    field(ctx, bottom_id(), rects.bottom.min, frame, |ui| {
        ui.set_width(inner.x);
        ui.set_height(inner.y);
        let scroll = egui::ScrollArea::horizontal()
            .id_salt("planora-field-bottom-scroll")
            .auto_shrink([true, false])
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
            .show(ui, |ui| {
                ui.set_max_width(TABS_UNWRAPPED);
                ui.set_height(inner.y);
                // Eng gesetzt, damit alle Knöpfe schon bei 1100 px Fensterbreite sichtbar sind; in
                // schmalen Fenstern ganz ohne Lücke (seit „Bohrung“ und „Schale“) und mit schmalerem
                // Rand der Chips (seit „Gewinde“). Maß ist das Fenster, nicht das Feld: Dessen Breite
                // folgt dem Inhalt.
                let narrow = ui.ctx().content_rect().width() < 1200.0;
                let (gap, chip_pad) = if narrow {
                    (0.0, 0.75 * theme::SPACE_2)
                } else {
                    (theme::SPACE_1 / 2.0, theme::SPACE_2)
                };
                ui.spacing_mut().item_spacing.x = gap;
                ui.spacing_mut().button_padding.x = theme::SPACE_1;
                let start = ui.cursor().left();
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    for (label, op, colors) in [
                        (tr!("chip-union"), BoolOp::Union, p.chip_bridge),
                        (tr!("chip-subtract"), BoolOp::Difference, p.chip_split),
                        (tr!("chip-intersect"), BoolOp::Intersection, p.chip_boolean),
                    ] {
                        let reason = lock.clone().or(boolean_blocked.clone());
                        let r = ui
                            .add_enabled_ui(reason.is_none(), |ui| {
                                chip(ui, &label, chip_pad, colors)
                            })
                            .inner;
                        let r = match reason {
                            Some(why) => explain(r, &label, &why),
                            None => r.on_hover_text(format!("{label} …")),
                        };
                        if r.clicked() {
                            command = Some(Command::Boolean(op));
                        }
                        seen.push((label.to_owned(), r.rect));
                    }
                    ui.add(egui::Separator::default().spacing(theme::SPACE_1));
                    chips_end = ui.cursor().left() - start;
                    // „Skizze erstellen“ vorn wie in der Werkzeugleiste von Fusion.
                    {
                        let label = Action::CreateSketch.label();
                        let r = ui
                            .add_enabled_ui(lock.is_none(), |ui| {
                                icons::source_icon_button(
                                    ui,
                                    icons::IconSource::Font(icons::Icon::SketchOnPlane),
                                    &label,
                                    dark,
                                )
                            })
                            .inner;
                        let tip = keymap::with_hint(&app.ws.keymap, Action::CreateSketch, &label);
                        let r = match &lock {
                            Some(why) => explain(r, &tip, why),
                            None => r.on_hover_text(tip),
                        };
                        if r.clicked() {
                            create_sketch = true;
                        }
                        seen.push((label, r.rect));
                    }
                    ui.add(egui::Separator::default().spacing(theme::SPACE_1));
                    type Item = (
                        String,
                        icons::IconSource,
                        Command,
                        Option<String>,
                        Option<Action>,
                    );
                    let mut items: Vec<Item> = CreateKind::ALL
                        .iter()
                        .map(|k| {
                            let own = app::create_blocked(&app.ws, *k);
                            (k.label(), k.icon(), Command::Create(*k), own, k.action())
                        })
                        .collect();
                    // Wie „Ändern“ in Fusion ab Werk (T-A14): „Kombinieren“ sind die Chips vorn,
                    // „Fläche versetzen“ und „Fläche ersetzen“ stehen nur im Menü.
                    let modify = |a: Action, (label, source): (String, icons::IconSource)| {
                        let own = crate::command_catalog::availability(&app.ws, a).err();
                        (label, source, Command::Modify(a), own, Some(a))
                    };
                    items.push(modify(Action::PressPull, icons::press_pull_entry()));
                    for (label, source, chamfer) in icons::blend_entries() {
                        let action = (!chamfer).then_some(Action::Fillet);
                        items.push((
                            label,
                            source,
                            Command::Blend(chamfer),
                            blend_blocked.clone(),
                            action,
                        ));
                    }
                    items.push(modify(Action::Shell, icons::shell_entry()));
                    items.push(modify(Action::SplitBody, icons::split_body_entry()));
                    items.push(modify(Action::MoveCopy, icons::move_copy_entry()));
                    for (i, (label, source, cmd, own, action)) in items.into_iter().enumerate() {
                        if i == CreateKind::ALL.len() {
                            // Plug-in-Knöpfe `toolbar.create` hinter den Erstellen-Knöpfen.
                            let picked = crate::plugin_places::toolbar_entries(
                                ui,
                                &app.ws,
                                CommandPlace::ToolbarCreate,
                                plugin_lock.as_deref(),
                                dark,
                                &mut seen,
                            );
                            plugin_pick = picked.or(plugin_pick.take());
                            ui.add(egui::Separator::default().spacing(theme::SPACE_1));
                        }
                        let reason = lock.clone().or(own);
                        let r = ui
                            .add_enabled_ui(reason.is_none(), |ui| {
                                icons::source_icon_button(ui, source, &label, dark)
                            })
                            .inner;
                        // Tooltip mit der Taste aus der Tastenbelegung (etwa „Verrunden … (F)“).
                        let tip = match action {
                            Some(a) => keymap::with_hint(&app.ws.keymap, a, &label),
                            None => label.clone(),
                        };
                        let r = match reason {
                            Some(why) => explain(r, &tip, &why),
                            None => r.on_hover_text(tip),
                        };
                        if r.clicked() {
                            command = Some(cmd);
                        }
                        seen.push((label.to_owned(), r.rect));
                    }
                    // Plug-in-Knöpfe `toolbar.modify` hinter Verrunden/Fase.
                    let picked = crate::plugin_places::toolbar_entries(
                        ui,
                        &app.ws,
                        CommandPlace::ToolbarModify,
                        plugin_lock.as_deref(),
                        dark,
                        &mut seen,
                    );
                    plugin_pick = picked.or(plugin_pick.take());
                });
            });
        remember_width(ui, bottom_min_key(), chips_end + margin);
        remember_width(ui, bottom_width_key(), scroll.content_size.x + margin);
    });
    ctx.data_mut(|d| d.insert_temp(buttons_key(), seen));
    match command {
        Some(Command::Boolean(op)) => {
            // Wie Menü und Befehlsfeld über die Aktion, damit „Wiederholen“ ihn merkt.
            let a = match op {
                planora_kernel::BoolOp::Union => Action::BooleanUnion,
                planora_kernel::BoolOp::Difference => Action::BooleanSubtract,
                planora_kernel::BoolOp::Intersection => Action::BooleanIntersect,
            };
            crate::commands::run_action_from(&mut app.ws, a, crate::commands::Origin::Menu);
        }
        Some(Command::Create(kind)) => app::run_create(&mut app.ws, kind),
        Some(Command::Blend(chamfer)) => app::run_blend(&mut app.ws, chamfer),
        Some(Command::Modify(a)) => {
            use crate::commands::{Origin, run_action_from};
            run_action_from(&mut app.ws, a, Origin::Menu);
        }
        None => {}
    }
    if create_sketch {
        crate::commands::run_action(&mut app.ws, Action::CreateSketch);
    }
    if let Some((plugin, command)) = plugin_pick {
        crate::plugin_places::run(&mut app.ws, &plugin, &command);
    }
}

/// Verlaufsleiste über dem Befehlsfeld (nur im Modell); gesperrt wie das Befehlsfeld (offene
/// Rückfrage, alte Version).
fn history_field(ctx: &egui::Context, rects: &ShellRects, app: &mut PlanoraApp) {
    let Some(rect) = rects.history else {
        history_bar::forget(ctx);
        return;
    };
    let lock = edit_lock(&app.ws);
    // Offene Dialoge sperren nur das Umordnen (Spec §4.4), nicht die ganze Leiste.
    let tab = app.ws.active_tab_mut();
    tab.state.dialog_open = tab.dialog_open();
    history_bar::show_with(
        ctx,
        &mut app.ws.active_tab_mut().state,
        rect,
        lock.as_deref(),
    );
}

/// Farbe der letzten Meldung: Meldungen der Plug-ins nach ihrer Stufe (Info wie die Hinweise in
/// `text_secondary`, Warnung in der Warnfarbe, Fehler in der Fehlerfarbe), alle anderen Fehler.
fn message_color(state: &AppState, p: &theme::Palette) -> egui::Color32 {
    use planora_plugin_host::runtime::Level;
    match (&state.message, &state.plugin_message) {
        (Some(m), Some((t, level))) if m == t => match level {
            Level::Info => p.text_secondary,
            Level::Warning => p.warning,
            Level::Error => p.error,
        },
        _ => p.error,
    }
}

/// Kennung des Verlaufs der Plug-in-Meldungen über der Statuszeile.
fn status_history_id() -> egui::Id {
    egui::Id::unique("planora-status-history")
}

/// Die aktuelle Meldung eines Plug-ins ([`crate::plugin_status::StatusLog::current`]), wenn die
/// Statuszeile sie zeigt: Meldungen und Hinweise des Programms gehen vor (letzte Meldung,
/// Wahlmodus, Kalibrieren, Hinweis `info`, Skizzen-Modus, erstes Feature mit Fehler). Vor
/// Koordinaten der Fläche und Körperzahl steht sie.
fn plugin_status_shown(app: &PlanoraApp, now: f64) -> Option<&crate::plugin_status::StatusEntry> {
    let state = &app.ws.active_tab().state;
    let program = state.message.is_some()
        || state.pending_pick.is_some()
        || state.calibrate.is_some()
        || state.info.is_some()
        || state.session_sketch().is_some()
        || browser::status_text(state).is_some();
    if program {
        return None;
    }
    app.ws.plugins.status.current(now)
}

/// Text und Farbe der Statuszeile wie [`status_line`]; ohne Meldung und Hinweis des Programms
/// steht die aktuelle Meldung eines Plug-ins vorn ([`plugin_status_shown`]), in der Farbe ihrer
/// Stufe.
fn status_line_of(app: &PlanoraApp, now: f64) -> (String, egui::Color32) {
    let state = &app.ws.active_tab().state;
    if let Some(e) = plugin_status_shown(app, now) {
        let p = theme::palette(state.dark);
        return (
            e.text.clone(),
            crate::plugin_status::level_color(e.level, p),
        );
    }
    status_line(state, state.dark, crate::zebra::current_pipeline_hint())
}

/// Text und Farbe der Statuszeile. Vorrang: letzte Meldung (Fehlerfarbe), Hinweis eines
/// Wahlmodus ([`crate::state::PendingPick`]), Hinweis `info`
/// (text_secondary; im Skizzen-Modus hinter der Zeile „Skizzen-Modus: …“, damit diese sichtbar
/// bleibt), Skizzen-Modus (text_secondary), erstes Feature mit Fehler (Fehlerfarbe), bei aktiver
/// Analyse der Hinweis `pipeline` zu ihrer Pipeline (text_secondary), Körperzahl (mit Hinweis bei
/// ungenauem Netz in der Warnfarbe, sonst text_secondary).
fn status_line(state: &AppState, dark: bool, pipeline: Option<String>) -> (String, egui::Color32) {
    let p = theme::palette(dark);
    // Über der Fläche eines Plug-ins: Koordinaten und Hinweis am Zeiger.
    if state.message.is_none()
        && state.canvas_workspace().is_some()
        && let Some(t) = &state.canvas_ui.status
    {
        return (t.clone(), p.text_secondary);
    }
    // Ein Wahlmodus ohne Fenster sagt, was zu wählen ist (vor anderen Hinweisen).
    if state.message.is_none() && state.pending_pick.is_some() {
        return (tr!("state-pick-sketch-plane"), p.text_secondary);
    }
    if state.message.is_none()
        && let Some(c) = &state.calibrate
    {
        return (crate::insert::calibrate::status_hint(c), p.text_secondary);
    }
    if state.message.is_none()
        && let Some(info) = &state.info
    {
        return match state.session_sketch() {
            Some(sk) => (
                tr!(
                    "shell-sketch-mode-info",
                    name = sk.name.as_str(),
                    info = info.as_str()
                ),
                p.text_secondary,
            ),
            None => (info.clone(), p.text_secondary),
        };
    }
    match (
        &state.message,
        state.session_sketch(),
        browser::status_text(state),
    ) {
        (Some(m), _, _) => (m.clone(), message_color(state, p)),
        (None, Some(sk), _) => (
            tr!("shell-sketch-mode", name = sk.name.as_str()),
            p.text_secondary,
        ),
        (None, None, Some(e)) => (e, p.error),
        // Hinweis zur Analyse-Pipeline (wird vorbereitet / nicht verfügbar) nur bei aktiver
        // Analyse und nach allen anderen Hinweisen; das Analysefenster zeigt ihn immer.
        (None, None, None) if let Some(hint) = pipeline.filter(|_| state.analysis.is_some()) => {
            (hint, p.text_secondary)
        }
        (None, None, None) => match state.mesh_note() {
            Some(note) => (
                tr!("shell-bodies-note", count = state.bodies.len(), note = note),
                p.warning,
            ),
            None => (
                tr!("shell-bodies", count = state.bodies.len()),
                p.text_secondary,
            ),
        },
    }
}

/// Hinweis unter dem oberen Feld, nur in schreibgeschützten Ansichten alter Versionen; über die
/// ganze Breite zwischen den Spalten, bei schmalen Fenstern zweizeilig.
fn banner_field(ctx: &egui::Context, rects: &ShellRects, app: &mut PlanoraApp) {
    let tab = app.ws.active_tab();
    let Some(rect) = rects.banner.filter(|_| tab.read_only) else {
        return;
    };
    let dark = tab.state.dark;
    let n = tab.based_on.unwrap_or_default();
    let text = tr!("shell-old-version-banner", n = n);
    let color = theme::palette(dark).warning;
    text_field(
        ctx,
        banner_id(),
        rect,
        shell::BANNER_LINE_H,
        (false, MAX_ROWS),
        dark,
        (text, color, None, Vec::new()),
        false,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use planora_feature::{SketchPlane, StandardPlane};

    /// Meldungen der Plug-ins werden nach ihrer Stufe gefärbt, andere bleiben Fehler.
    #[test]
    fn plugin_message_color_follows_level() {
        use planora_plugin_host::runtime::Level;
        let p = theme::palette(true);
        let mut s = AppState::new();
        s.message = Some("Hallo".into());
        assert_eq!(status_line(&s, true, None).1, p.error);
        for (level, color) in [
            (Level::Info, p.text_secondary),
            (Level::Warning, p.warning),
            (Level::Error, p.error),
        ] {
            s.plugin_message = Some(("Hallo".into(), level));
            assert_eq!(status_line(&s, true, None).1, color, "{level:?}");
        }
        // Eine spätere andere Meldung erbt die Stufe nicht.
        s.plugin_message = Some(("Hallo".into(), Level::Info));
        s.message = Some("Anderes".into());
        assert_eq!(status_line(&s, true, None).1, p.error);
    }

    /// Skizzen 6, Task 13: Im Wahlmodus „Skizzenebene neu festlegen“ sagt die Statuszeile, was
    /// zu wählen ist; eine Meldung (etwa „nur ebene Flächen“) hat Vorrang.
    #[test]
    fn pending_pick_shows_its_hint() {
        let mut s = AppState::new();
        let id = s
            .add_sketch(SketchPlane::Standard(StandardPlane::XY))
            .unwrap();
        s.info = Some("Hinweis".into());
        s.start_redefine_sketch_plane(id).unwrap();
        assert_eq!(
            status_line(&s, true, None).0,
            tr!("state-pick-sketch-plane")
        );
        s.message = Some("Meldung".into());
        assert_eq!(status_line(&s, true, None).0, "Meldung");
        s.message = None;
        s.cancel_pending_pick();
        assert_eq!(status_line(&s, true, None).0, "Hinweis");
    }

    /// Schlussreview r2: Der Hinweis zur Analyse-Pipeline steht nur, solange eine Analyse aktiv
    /// ist, und erst nach Wahlmodus, Skizzen-Modus und Meldungen.
    #[test]
    fn pipeline_hint_only_with_an_analysis_and_after_other_hints() {
        let hint = || Some("Analyse nicht verfügbar".to_string());
        let mut s = AppState::new();
        let normal = status_line(&s, true, None);
        assert_eq!(status_line(&s, true, hint()), normal, "no analysis");
        s.analysis = Some(std::sync::Arc::new(Default::default()));
        assert_eq!(status_line(&s, true, hint()).0, "Analyse nicht verfügbar");
        let id = s
            .add_sketch(SketchPlane::Standard(StandardPlane::XY))
            .unwrap();
        s.start_redefine_sketch_plane(id).unwrap();
        assert_eq!(
            status_line(&s, true, hint()).0,
            tr!("state-pick-sketch-plane"),
            "a pick mode wins"
        );
        s.cancel_pending_pick();
        s.message = Some("Meldung".into());
        assert_eq!(status_line(&s, true, hint()).0, "Meldung");
        s.message = None;
        s.open_sketch(id).unwrap();
        assert_ne!(
            status_line(&s, true, hint()).0,
            "Analyse nicht verfügbar",
            "the sketch mode wins"
        );
    }

    /// Skizzen 9, Task 14: Beim Kalibrieren sagt die Statuszeile die Stufe.
    #[test]
    fn calibrate_shows_its_stage() {
        let mut s = AppState::new();
        let mut c = crate::insert::calibrate::Calibrate::new(planora_feature::FeatureId(1));
        s.calibrate = Some(c.clone());
        assert_eq!(status_line(&s, true, None).0, tr!("calibrate-first"));
        c.first = Some(planora_math::DVec2::ZERO);
        s.calibrate = Some(c.clone());
        assert_eq!(status_line(&s, true, None).0, tr!("calibrate-second"));
        c.second = Some(planora_math::DVec2::X);
        s.calibrate = Some(c);
        assert_eq!(status_line(&s, true, None).0, tr!("calibrate-distance"));
        s.cancel_pending_pick();
        assert!(
            s.calibrate.is_none(),
            "ein neuer Wahlmodus beendet das Kalibrieren"
        );
    }
}
