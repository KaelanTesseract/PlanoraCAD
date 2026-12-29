//! Oberfläche der Zeitleiste: Abspielknöpfe, Schrittreihe, Marker und Stand.

use super::drag;
use super::groups::{
    begin_group_rename, can_group_ids, cancel_group_rename, click_group, commit_group_rename,
    create_group, find_group_in_browser, group_label, items_of, marker_inside,
    request_group_delete, show_delete_prompt, suppress_group, toggle_expanded,
};
use super::model::{
    GroupView, SelectMods, StepState, StepView, TimelineItem, clear_selection, click_step,
    effective_selection, find_in_browser, marker_here, marker_position, move_marker, move_steps,
    status as status_line, step_target, steps,
};
use crate::background;
use crate::icons::{self, Icon, IconSource};
use crate::shell::{self, ShellMode, ShellState};
use crate::state::AppState;
use crate::{browser, properties, shell_panels, theme, viewport};
use egui::{Rect, pos2, vec2};
use planora_feature::{DropGroup, DropTarget, FeatureId, FeatureKind, TimelineGroupId};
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
    /// Je Gruppe ihre Flächen (Kopf, Plus bzw. Minus, Klammer).
    pub groups: Vec<GroupBox>,
    /// Fläche des Markers; leer ohne Schritte.
    pub marker: Rect,
    /// Abgeblendete Schritte (hinter dem Marker, unterdrückt oder übersprungen).
    pub dimmed: Vec<FeatureId>,
    /// Knöpfe: Beschriftung, Fläche, bedienbar.
    pub buttons: Vec<(String, Rect, bool)>,
    /// Stand rechts; leer, wenn er entfällt.
    pub status: Rect,
}

/// Die Flächen einer Gruppe in der Leiste (für Tests und die Lage der Felder).
#[derive(Clone, Debug)]
pub struct GroupBox {
    pub id: TimelineGroupId,
    /// Kopf: zugeklappt der ganze Eintrag, aufgeklappt Plus bzw. Minus und Name.
    pub head: Rect,
    /// Plus (zugeklappt) bzw. Minus (aufgeklappt).
    pub toggle: Rect,
    /// Kopf und Mitglieder zusammen.
    pub whole: Rect,
    pub expanded: bool,
}

impl Default for BarRects {
    fn default() -> Self {
        BarRects {
            bar: Rect::NOTHING,
            strip: Rect::NOTHING,
            steps: Vec::new(),
            groups: Vec::new(),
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
    /// „In Browser suchen“ (Kontextmenü; gilt für die ganze Auswahl, wenn der Schritt darin liegt).
    FindInBrowser(FeatureId),
    /// „In Fenster suchen“ (Kontextmenü, TP 8 E3; wie „In Browser suchen“ für die ganze Auswahl).
    FindInWindow(FeatureId),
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
    /// Ziehen: die Schritte an das Ziel verschieben, in eine Gruppe oder aus ihr heraus (ein
    /// Rückgängig-Schritt, Task 9 und 13).
    MoveSteps(Vec<FeatureId>, DropTarget, DropGroup),
    /// Ziehen darf nicht beginnen: der Grund kommt in die Statuszeile.
    Hint(String),
    /// „Gruppe erstellen“ (Kontextmenü eines Schritts).
    CreateGroup,
    /// Plus bzw. Minus an einer Gruppe.
    ToggleGroup(TimelineGroupId),
    /// Klick auf den Kopf einer Gruppe: sie zählt als ihre Mitglieder.
    ClickGroup(TimelineGroupId, SelectMods),
    /// „Umbenennen“ an einer Gruppe: das Namensfeld im Kopf.
    RenameGroup(TimelineGroupId),
    /// Enter im Namensfeld.
    CommitGroupRename,
    /// Esc oder Fokusverlust im Namensfeld.
    CancelGroupRename,
    /// „Unterdrücken“ bzw. „Aktivieren“ an einer Gruppe (alle Mitglieder).
    SuppressGroup(TimelineGroupId),
    /// „In Browser suchen“ an einer Gruppe (alle Mitglieder).
    FindGroup(TimelineGroupId),
    /// „Löschen“ an einer Gruppe: die Rückfrage.
    DeleteGroup(TimelineGroupId),
}

/// Stand der Leiste: alle Features des Dokuments und der eine Marker.
struct Bar {
    instance: u64,
    steps: Vec<StepView>,
    /// Die Einträge: Schritte und Gruppen (Spec §4.5).
    items: Vec<TimelineItem>,
    /// [`marker_position`].
    pos: usize,
    /// Die Markerstelle einen Schritt zurück bzw. vor ([`step_target`]: über zugeklappte Gruppen
    /// hinweg).
    prev: usize,
    next: usize,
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
    let all = steps(state);
    let bar = Bar {
        instance,
        items: items_of(state, all.clone()),
        steps: all,
        pos: marker_position(state),
        prev: step_target(state, false),
        next: step_target(state, true),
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
    // Das Namensfeld einer Gruppe schreibt in diese Kopie; danach geht sie zurück in den Zustand,
    // bevor die Aktion läuft (Enter übernimmt den Namen daraus).
    let mut rename = state.timeline_group_rename.clone();
    if rename.is_none() {
        ctx.data_mut(|d| d.remove::<u64>(bar_id().with("rename-started")));
    }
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
                            strip(ui, view, &bar, inner.y, &mut out, &mut action, &mut rename);
                        },
                    );
                });
            });
        });
    });
    ctx.data_mut(|d| d.insert_temp(rects_key(), out));
    state.timeline_group_rename = rename;
    // Die einmaligen Wünsche gelten für dieses Bild.
    state.timeline_reveal = None;
    if std::mem::take(&mut state.timeline_play_toggle) && lock.is_none() && action.is_none() {
        action = Some(if playing { Action::Pause } else { Action::Play });
    }
    if let Some(action) = action {
        run(ctx, state, &bar, action);
    }
    // Die Rückfrage „Löschen“ an einer Gruppe.
    show_delete_prompt(ctx, state);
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
            Action::Go(bar.prev),
        ),
        (play_icon, play_label, playing || len > 0, play_action),
        (
            Icon::HistoryForward,
            tr!("history-step-forward"),
            pos < len,
            Action::Go(bar.next),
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

/// Lage der Einträge der Reihe in diesem Bild: sichtbare Schritte, Gruppen und die Lücken.
struct Layout<'a> {
    /// Die sichtbaren Schritte (ohne die Mitglieder zugeklappter Gruppen) mit ihrer Fläche.
    rects: Vec<(&'a StepView, Rect)>,
    /// Je Gruppe ihre Flächen.
    groups: Vec<GroupRect<'a>>,
    /// Lücken (x der Einfügelinie) vor jedem Feature und hinter dem letzten, also eine mehr als
    /// Features. Innerhalb einer zugeklappten Gruppe gibt es keine Lücke (`INFINITY`: nie die
    /// nächste zum Zeiger).
    gaps: Vec<f32>,
    /// Wie `gaps`, aber innerhalb einer zugeklappten Gruppe die Mitte ihres Eintrags: Dort steht
    /// ein Marker, der aus anderem Grund hineinkam.
    marker_gaps: Vec<f32>,
    /// Die Ziele beim Ziehen (x der Einfügelinie) in der Folge von [`drag::drop_slots`]: an einer
    /// aufgeklappten Gruppe Außen- und Innenrand getrennt, in einer zugeklappten keine.
    drop_gaps: Vec<f32>,
}

/// Die Flächen einer Gruppe in der Reihe.
struct GroupRect<'a> {
    view: &'a GroupView,
    /// Kopf (zugeklappt der ganze Eintrag).
    head: Rect,
    /// Plus bzw. Minus im Kopf.
    toggle: Rect,
    /// Kopf und Mitglieder zusammen (die Klammer).
    whole: Rect,
}

/// Breite des Plus- und Minusknopfs einer Gruppe.
const GROUP_TOGGLE: f32 = 16.0;
/// Längste Breite des Namens am Eintrag einer Gruppe.
const GROUP_NAME_MAX: f32 = 120.0;
/// Breite des Namensfelds beim Umbenennen.
const GROUP_EDIT_W: f32 = 120.0;
/// Freiraum in der Klammer hinter dem letzten Mitglied: Er trennt den Innenrand hinten (Ziehen
/// in die Gruppe) vom Außenrand (dahinter).
const GROUP_TAIL: f32 = 10.0;

/// Weist den Einträgen ihre Flächen zu (waagerecht hintereinander) und sammelt die Lücken. Ein
/// zugeklappte Gruppe belegt einen Eintrag, eine aufgeklappte einen Kopf (Minusknopf und Name)
/// vor ihren Mitgliedern; die Klammer über ihnen wird später gezeichnet.
fn layout_items<'a>(
    ui: &mut egui::Ui,
    bar: &'a Bar,
    renaming: Option<TimelineGroupId>,
) -> Layout<'a> {
    let mut l = Layout {
        rects: Vec::new(),
        groups: Vec::new(),
        gaps: Vec::new(),
        marker_gaps: Vec::new(),
        drop_gaps: Vec::new(),
    };
    let alloc = |ui: &mut egui::Ui, w: f32| {
        ui.allocate_exact_size(vec2(w, STEP_SIZE), egui::Sense::hover())
            .0
    };
    for item in &bar.items {
        match item {
            TimelineItem::Step(v) => {
                let r = alloc(ui, STEP_SIZE);
                let x = r.left() - STEP_GAP / 2.0;
                l.gaps.push(x);
                l.marker_gaps.push(x);
                l.drop_gaps.push(x);
                l.rects.push((v, r));
            }
            TimelineItem::Group(g) => {
                let name_w = if renaming == Some(g.id) {
                    GROUP_EDIT_W
                } else {
                    text_width(ui, &g.name).min(GROUP_NAME_MAX)
                };
                let toggle_w = GROUP_TOGGLE + STEP_GAP;
                let head_w = if g.expanded {
                    toggle_w + name_w + 2.0 * STEP_GAP
                } else {
                    toggle_w + STEP_SIZE + name_w + 2.0 * STEP_GAP
                };
                let head = alloc(ui, head_w);
                let x = head.left() - STEP_GAP / 2.0;
                l.gaps.push(x);
                l.marker_gaps.push(x);
                // Außenrand vorn.
                l.drop_gaps.push(x);
                let toggle = Rect::from_center_size(
                    pos2(head.left() + STEP_GAP + GROUP_TOGGLE / 2.0, head.center().y),
                    vec2(GROUP_TOGGLE, GROUP_TOGGLE),
                );
                let mut whole = head;
                if g.expanded {
                    for (k, m) in g.members.iter().enumerate() {
                        let r = alloc(ui, STEP_SIZE);
                        let x = r.left() - STEP_GAP / 2.0;
                        if k > 0 {
                            l.gaps.push(x);
                            l.marker_gaps.push(x);
                        }
                        // Innenrand vorn bzw. die Lücke zwischen zwei Mitgliedern.
                        l.drop_gaps.push(x);
                        whole = whole.union(r);
                        l.rects.push((m, r));
                    }
                    // Innenrand hinten; der Außenrand ist die Lücke vor dem nächsten Eintrag.
                    let tail = alloc(ui, GROUP_TAIL);
                    l.drop_gaps.push(tail.left() - STEP_GAP / 2.0);
                    whole = whole.union(tail);
                } else {
                    for _ in 1..g.members.len() {
                        l.gaps.push(f32::INFINITY);
                        l.marker_gaps.push(head.center().x);
                    }
                }
                l.groups.push(GroupRect {
                    view: g,
                    head,
                    toggle,
                    whole,
                });
            }
        }
    }
    // Hinter dem letzten Eintrag.
    let end = match (l.groups.last(), l.rects.last()) {
        (Some(g), Some((_, r))) => g.whole.right().max(r.right()),
        (Some(g), None) => g.whole.right(),
        (None, Some((_, r))) => r.right(),
        (None, None) => return l,
    };
    l.gaps.push(end + STEP_GAP / 2.0);
    l.marker_gaps.push(end + STEP_GAP / 2.0);
    l.drop_gaps.push(end + STEP_GAP / 2.0);
    l
}

/// Die Schritte in einer waagerecht rollenden Reihe und der Marker darüber.
fn strip(
    ui: &mut egui::Ui,
    state: &AppState,
    bar: &Bar,
    height: f32,
    out: &mut BarRects,
    action: &mut Option<Action>,
    rename: &mut Option<(TimelineGroupId, String)>,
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
            let layout = layout_items(ui, bar, rename.as_ref().map(|r| r.0));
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
            let hit = marker(ui, bar, &layout, row, action);
            let busy = drag::busy(ui.ctx(), bar.instance);
            let mut pressed = None;
            let mut clicks: Vec<(FeatureId, bool, bool)> = Vec::new();
            for (v, rect) in &layout.rects {
                let r = step_button(ui, state, v, *rect, bar);
                if r.is_pointer_button_down_on() {
                    pressed = Some(drag::Pressed::Step(v.id));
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
            // Die Gruppen: Kopf, Klammer, Plus und Minus, Namensfeld. Klicks auf den Kopf gelten
            // erst, wenn feststeht, dass kein Zug daraus wurde.
            let mut group_clicks: Vec<Action> = Vec::new();
            for gr in &layout.groups {
                let head = group_entry(ui, state, bar, gr, busy, rename, action);
                if head.pressed {
                    pressed = Some(drag::Pressed::Group(
                        gr.view.members.iter().map(|m| m.id).collect(),
                    ));
                }
                group_clicks.extend(head.click);
                if let Some(id) = state.timeline_reveal
                    && !gr.view.expanded
                    && gr.view.members.iter().any(|m| m.id == id)
                {
                    ui.scroll_to_rect_animation(
                        gr.head,
                        Some(egui::Align::Center),
                        egui::style::ScrollAnimation::none(),
                    );
                }
            }
            // Je Ziel genau eine Einfügelinie (gleiche Folge wie `drag::drop_slots`).
            debug_assert!(
                bar.items.is_empty()
                    || drag::drop_slots(&bar.items).len() == layout.drop_gaps.len()
            );
            // Ziehen (Task 9): erst entscheiden, ob der Mausdruck ein Klick oder ein Zug ist.
            let outcome = drag::update(
                ui,
                state,
                &drag::Strip {
                    instance: bar.instance,
                    steps: &bar.steps,
                    items: &bar.items,
                    gaps: &layout.drop_gaps,
                    row,
                    view: ui.clip_rect(),
                    pressed,
                },
            );
            match outcome {
                drag::Outcome::None => {
                    if let Some(click) = group_clicks.pop() {
                        *action = Some(click);
                        ui.memory_mut(|m| m.request_focus(marker_id(bar.instance)));
                    }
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
                drag::Outcome::Drop(ids, to, group) => {
                    *action = Some(Action::MoveSteps(ids, to, group));
                }
            }
            if let Some(hit) = &hit {
                paint_marker(ui, hit, row);
            }
            out.marker = hit.map_or(Rect::NOTHING, |h| h.rect);
            out.groups = layout
                .groups
                .iter()
                .map(|g| GroupBox {
                    id: g.view.id,
                    head: g.head,
                    toggle: g.toggle,
                    whole: g.whole,
                    expanded: g.view.expanded,
                })
                .collect();
            out.steps = layout.rects.iter().map(|(v, r)| (v.id, *r)).collect();
        });
    });
    out.strip = scroll.inner_rect;
}

/// Ein Eintrag einer Gruppe: der Kopf mit Plus bzw. Minus und Name; zugeklappt dazu das Symbol
/// der Gruppe und das Abzeichen des schlechtesten Mitglieds, aufgeklappt die Klammer über den
/// Mitgliedern. Klick wählt alle Mitglieder; Plus und Minus klappen auf und zu; Rechtsklick öffnet
/// das Menü der Gruppe; beim Umbenennen steht ein Namensfeld im Kopf.
fn group_entry(
    ui: &mut egui::Ui,
    state: &AppState,
    bar: &Bar,
    gr: &GroupRect,
    busy: bool,
    rename: &mut Option<(TimelineGroupId, String)>,
    action: &mut Option<Action>,
) -> HeadInput {
    let g = gr.view;
    let dark = ui.visuals().dark_mode;
    let p = theme::palette(dark);
    let enabled = ui.is_enabled();
    let selection = effective_selection(state);
    let selected = !g.members.is_empty() && g.members.iter().all(|m| selection.contains(&m.id));
    let renaming = rename.as_ref().is_some_and(|r| r.0 == g.id);
    let collapse_blocked = g.expanded && marker_inside(&state.document, g.id);
    let key = bar_id().with(("group", bar.instance, g.id.0));
    let body = ui.interact(gr.head, key, egui::Sense::click());
    let toggle = ui.interact(
        gr.toggle.expand(2.0),
        key.with("toggle"),
        egui::Sense::click(),
    );
    body.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::Button, enabled, selected, group_label(g))
    });
    if ui.is_rect_visible(gr.whole) {
        let painter = ui.painter();
        let radius = egui::CornerRadius::same(theme::RADIUS_SM);
        if selected {
            painter.rect_filled(gr.head, radius, p.bg_active);
        } else if enabled && body.hovered() {
            painter.rect_filled(gr.head, radius, p.bg_field);
        }
        // Plus bzw. Minus (gedämpft, solange Zuklappen gesperrt ist).
        let ink = if enabled && !collapse_blocked {
            p.text_secondary
        } else {
            p.text_secondary.gamma_multiply(theme::DISABLED_ALPHA)
        };
        let c = gr.toggle.center();
        let stroke = egui::Stroke::new(1.5, ink);
        painter.rect_stroke(
            gr.toggle.shrink(2.0),
            egui::CornerRadius::same(2),
            egui::Stroke::new(1.0, ink),
            egui::StrokeKind::Inside,
        );
        painter.line_segment([pos2(c.x - 3.0, c.y), pos2(c.x + 3.0, c.y)], stroke);
        if !g.expanded {
            painter.line_segment([pos2(c.x, c.y - 3.0), pos2(c.x, c.y + 3.0)], stroke);
        }
        let mut text_left = gr.toggle.right() + STEP_GAP;
        if !g.expanded {
            // Symbol der Gruppe in neutralem Grau, bei Fehler oder Warnung mit Abzeichen.
            let icon =
                Rect::from_min_size(pos2(text_left, gr.head.top()), vec2(STEP_SIZE, STEP_SIZE));
            let mut color = theme::STEP_NEUTRAL.get(dark);
            if g.worst == StepState::Inactive {
                color = color.gamma_multiply(theme::HISTORY_DIM_ALPHA);
            }
            if !enabled {
                color = color.gamma_multiply(theme::DISABLED_ALPHA);
            }
            icons::paint_source(
                painter,
                icon.shrink(STEP_PAD),
                IconSource::Font(Icon::Folder),
                color,
            );
            let badge = match g.worst {
                StepState::Error(_) => Some(p.error),
                StepState::Warning(_) => Some(p.warning),
                StepState::Active | StepState::Inactive => None,
            };
            if let Some(badge) = badge {
                let warn = Rect::from_min_size(
                    pos2(icon.right() - WARN_SIZE, icon.top()),
                    vec2(WARN_SIZE, WARN_SIZE),
                );
                icons::paint_source(painter, warn, IconSource::Font(Icon::Warning), badge);
            }
            text_left = icon.right();
        } else {
            // Klammer über den Mitgliedern: ein Strich mit kurzen Enden nach unten.
            let top = gr.whole.top() + 2.0;
            let line = egui::Stroke::new(
                1.5,
                if selected {
                    theme::accent(dark)
                } else {
                    p.text_secondary
                },
            );
            painter.line_segment(
                [pos2(gr.whole.left(), top), pos2(gr.whole.right(), top)],
                line,
            );
            for x in [gr.whole.left(), gr.whole.right()] {
                painter.line_segment([pos2(x, top), pos2(x, top + 6.0)], line);
            }
        }
        if !renaming {
            let font = egui::TextStyle::Body.resolve(ui.style());
            let galley = painter.layout_no_wrap(g.name.clone(), font, p.text_primary);
            let pos = pos2(
                text_left,
                gr.head.center().y - galley.size().y / 2.0 + if g.expanded { 3.0 } else { 0.0 },
            );
            let clip = painter.with_clip_rect(Rect::from_min_max(
                pos2(text_left, gr.head.top()),
                pos2(gr.head.right(), gr.head.bottom()),
            ));
            clip.galley(pos, galley, p.text_primary);
        }
    }
    if renaming {
        group_rename_field(ui, bar, gr, rename, action);
    }
    theme::focus_ring(ui, &body);
    let mut click = None;
    if toggle.clicked() {
        *action = Some(Action::ToggleGroup(g.id));
    } else if body.double_clicked() && !renaming {
        // Doppelklick auf den Namen der Klammer: Umbenennen (Spec §4.5). Wie der Klick gilt er
        // nur, wenn kein Zug daraus wurde (`strip`).
        click = Some(Action::RenameGroup(g.id));
    } else if body.clicked() && !renaming {
        let mods = ui.input(|i| SelectMods {
            ctrl: i.modifiers.command || i.modifiers.ctrl,
            shift: i.modifiers.shift,
        });
        click = Some(Action::ClickGroup(g.id, mods));
    }
    let toggle_tip = if g.expanded {
        tr!("history-group-collapse")
    } else {
        tr!("history-group-expand")
    };
    // Für Screenreader: gesperrt, solange Zuklappen nicht geht.
    let toggle_on = enabled && !collapse_blocked;
    toggle.widget_info(|| {
        egui::WidgetInfo::labeled(egui::Role::Button, toggle_on, toggle_tip.clone())
    });
    // Zuklappen ist gesperrt, solange der Marker in der Gruppe steht (Spec A3): der Grund im
    // Tooltip; ein Klick nennt ihn in der Statuszeile.
    if collapse_blocked {
        toggle.on_hover_ui(|ui| {
            ui.strong(&toggle_tip);
            ui.label(tr!("timeline-group-marker-inside"));
        });
    } else {
        toggle.on_hover_text(toggle_tip);
    }
    if !busy {
        group_menu(&body, state, g, action);
    }
    let head = HeadInput {
        pressed: body.is_pointer_button_down_on() && !renaming,
        click,
    };
    body.on_hover_ui(|ui| {
        ui.strong(&g.name);
        ui.label(egui::RichText::new(group_label(g)).color(p.text_secondary));
        if !g.expanded {
            match &g.worst {
                StepState::Error(e) => {
                    ui.colored_label(p.error, e);
                }
                StepState::Warning(w) => {
                    ui.colored_label(p.warning, w);
                }
                StepState::Inactive | StepState::Active => {}
            }
            ui.label(egui::RichText::new(tr!("history-group-members")).color(p.text_secondary));
            for m in g.members.iter().take(GROUP_HOVER_MEMBERS) {
                ui.label(&m.name);
            }
            if g.members.len() > GROUP_HOVER_MEMBERS {
                ui.label("…");
            }
        }
    });
    head
}

/// Was der Kopf einer Gruppe in diesem Bild meldet: gedrückt (vielleicht ein Zug) und ein Klick
/// oder Doppelklick, der erst gilt, wenn kein Zug daraus wurde.
struct HeadInput {
    pressed: bool,
    click: Option<Action>,
}

/// Höchstzahl der Mitglieder im Hinweis zu einer zugeklappten Gruppe.
const GROUP_HOVER_MEMBERS: usize = 8;

/// Das Namensfeld im Kopf einer Gruppe: Enter übernimmt, Esc und Fokusverlust ohne Enter brechen
/// ab. Im ersten Bild bekommt es den Fokus mit ausgewähltem Namen.
fn group_rename_field(
    ui: &mut egui::Ui,
    bar: &Bar,
    gr: &GroupRect,
    rename: &mut Option<(TimelineGroupId, String)>,
    action: &mut Option<Action>,
) {
    let Some((g, text)) = rename.as_mut() else {
        return;
    };
    let id = bar_id().with(("group-name", bar.instance, g.0));
    let started = bar_id().with("rename-started");
    let first = ui.ctx().data(|d| d.get_temp::<u64>(started)) != Some(g.0);
    let left = if gr.view.expanded {
        gr.toggle.right() + STEP_GAP
    } else {
        gr.toggle.right() + STEP_GAP + STEP_SIZE
    };
    // Das Feld ist 26 px hoch ([`theme::text_field`]); der Kopf ist 30 px hoch.
    let rect = Rect::from_min_max(
        pos2(left, gr.head.top() + 2.0),
        pos2(gr.head.right() - STEP_GAP, gr.head.bottom() - 2.0),
    );
    let response = ui
        .scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
            theme::text_field(
                ui,
                egui::TextEdit::singleline(text)
                    .id(id)
                    .desired_width(rect.width())
                    .char_limit(planora_feature::MAX_TIMELINE_GROUP_NAME_CHARS),
            )
        })
        .inner
        .on_hover_text(tr!("timeline-group-rename-label"));
    if first {
        response.request_focus();
        if !ui.ctx().will_discard() {
            ui.ctx().data_mut(|d| d.insert_temp(started, g.0));
        }
        // Der ganze Name ist gewählt: Tippen ersetzt ihn.
        let mut st = egui::TextEdit::load_state(ui.ctx(), id).unwrap_or_default();
        let n = text.chars().count();
        st.cursor.set_char_range(Some(egui::text::CCursorRange::two(
            egui::text::CCursor::new(0),
            egui::text::CCursor::new(n),
        )));
        st.store(ui.ctx(), id);
        return;
    }
    if response.lost_focus() {
        let (enter, esc) = ui.input(|i| {
            (
                i.key_pressed(egui::Key::Enter),
                i.key_pressed(egui::Key::Escape),
            )
        });
        *action = Some(if enter && !esc {
            Action::CommitGroupRename
        } else {
            Action::CancelGroupRename
        });
    }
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
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::Button, enabled, selected, step_label(state, v))
    });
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
            for (label, value) in hover_rows(state, f) {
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
        // Umordnen geht nur ohne offenen Dialog und am Ende der Zeitleiste.
        if let Some(why) = super::model::dialog_lock(state) {
            ui.label(egui::RichText::new(why).color(p.text_secondary));
        } else if marker_position(state) != state.document.features().len() {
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
    r.context_menu(|ui| {
        // Die Einträge entstehen erst bei offenem Menü (die Suchzeilen sind teuer, je Schritt und Bild).
        let items = step_menu_items(state, id);
        let last = items.len().saturating_sub(1);
        for (i, item) in items.iter().enumerate() {
            // „Löschen“ steht als letzter Eintrag hinter einer Trennlinie.
            if i == last {
                ui.separator();
            }
            menu_entry(ui, item, action);
        }
    });
}

/// Ein Eintrag eines Kontextmenüs; gesperrt mit dem Grund als Hinweis.
fn menu_entry(ui: &mut egui::Ui, item: &MenuItem, action: &mut Option<Action>) {
    match &item.blocked {
        Some(why) => {
            ui.add_enabled(false, egui::Button::new(&item.label))
                .on_disabled_hover_text(why);
        }
        None => {
            if ui.button(&item.label).clicked() {
                *action = Some(item.action.clone());
                ui.close();
            }
        }
    }
}

/// Ein Eintrag eines Kontextmenüs: Name, Aktion und, wenn er gesperrt ist, der Grund (Hinweis).
struct MenuItem {
    label: String,
    action: Action,
    blocked: Option<String>,
}

impl MenuItem {
    fn new(label: String, action: Action) -> MenuItem {
        MenuItem {
            label,
            action,
            blocked: None,
        }
    }
}

/// Kontextmenü eines Gruppenkopfs (Spec §4.6): Auf- oder Zuklappen, Umbenennen, Unterdrücken
/// bzw. Aktivieren, In Browser suchen, Löschen; ohne „Marker hierhin“.
fn group_menu(r: &egui::Response, state: &AppState, g: &GroupView, action: &mut Option<Action>) {
    let items = group_menu_items(state, g);
    r.context_menu(|ui| {
        let last = items.len().saturating_sub(1);
        for (i, item) in items.iter().enumerate() {
            if i == last {
                ui.separator();
            }
            menu_entry(ui, item, action);
        }
    });
}

fn group_menu_items(state: &AppState, g: &GroupView) -> Vec<MenuItem> {
    let all_suppressed = !g.members.is_empty()
        && g.members
            .iter()
            .all(|m| state.document.feature(m.id).is_some_and(|f| f.suppressed));
    let fold = if g.expanded {
        tr!("history-group-collapse")
    } else {
        tr!("history-group-expand")
    };
    let toggle = if all_suppressed {
        tr!("history-activate")
    } else {
        tr!("history-suppress")
    };
    vec![
        MenuItem::new(fold, Action::ToggleGroup(g.id)),
        MenuItem::new(tr!("history-rename"), Action::RenameGroup(g.id)),
        MenuItem::new(toggle, Action::SuppressGroup(g.id)),
        MenuItem::new(
            crate::keymap::Action::FindInBrowser.label(),
            Action::FindGroup(g.id),
        ),
        MenuItem::new(tr!("history-delete"), Action::DeleteGroup(g.id)),
    ]
}

/// Die Texte des Kontextmenüs der Gruppe `g` (für Tests).
#[doc(hidden)]
pub fn group_menu_labels(state: &AppState, g: TimelineGroupId) -> Vec<String> {
    items_of(state, steps(state))
        .iter()
        .find_map(|i| match i {
            TimelineItem::Group(x) if x.id == g => Some(group_menu_items(state, x)),
            _ => None,
        })
        .unwrap_or_default()
        .into_iter()
        .map(|i| i.label)
        .collect()
}

/// Die Schritte, auf die „Unterdrücken“, „In Browser suchen“ und „Löschen“ wirken: die ganze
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
/// zuletzt; „In Fenster suchen“ (TP 8 E3) folgt „In Browser suchen“, „Gruppe erstellen“ steht
/// darum als siebter Punkt.
fn step_menu_items(state: &AppState, id: FeatureId) -> Vec<MenuItem> {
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
    // „Gruppe erstellen“ wirkt auf die Wahl, wenn der Schritt darin liegt, sonst auf ihn allein;
    // auch ein einzelner Schritt darf eine Gruppe bilden (Spec §4.5). Gesperrt mit dem Grund.
    let selection = effective_selection(state);
    let acting = if selection.contains(&id) {
        selection
    } else {
        vec![id]
    };
    let mut group = MenuItem::new(tr!("history-group-create"), Action::CreateGroup);
    group.blocked = can_group_ids(&state.document, &acting).err();
    let mut items = vec![
        MenuItem::new(edit, Action::Open(id)),
        MenuItem::new(tr!("history-marker-here"), Action::MarkerHere(id)),
        MenuItem::new(tr!("history-rename"), Action::Rename(id)),
        MenuItem::new(toggle, Action::ToggleSuppress(id)),
    ];
    // Spec §8: „In Browser suchen“ und „In Fenster suchen“ (Texte und Sperren wie im Browser).
    for e in crate::find_in::row_entries(state, crate::find_in::FindRow::Step(id)) {
        let action = match e.to {
            crate::find_in::FindIn::Browser => Action::FindInBrowser(id),
            _ => Action::FindInWindow(id),
        };
        items.push(MenuItem {
            label: e.label,
            action,
            blocked: e.blocked,
        });
    }
    items.push(group);
    if sketch {
        items.push(MenuItem::new(
            tr!("tree-redefine-plane"),
            Action::RedefinePlane(id),
        ));
    }
    // Nur an Skizzen mit verlorenen Projektionen (Skizzen 11a).
    if crate::lost_projections_dialog::offers(state, id) {
        items.push(MenuItem::new(
            tr!("action-manage-lost-projections"),
            Action::ManageLostProjections(id),
        ));
    }
    items.push(MenuItem::new(tr!("history-delete"), Action::Delete(id)));
    items
}

/// Die Texte des Kontextmenüs eines Schritts (für Tests).
#[doc(hidden)]
pub fn step_menu_labels(state: &AppState, id: FeatureId) -> Vec<String> {
    step_menu_items(state, id)
        .into_iter()
        .map(|i| i.label)
        .collect()
}

/// Der Grund, warum „Gruppe erstellen“ im Menü des Schritts `id` gesperrt ist (Hinweis), sonst
/// `None` (für Tests).
#[doc(hidden)]
pub fn group_create_blocked(state: &AppState, id: FeatureId) -> Option<String> {
    step_menu_items(state, id)
        .into_iter()
        .find(|i| matches!(i.action, Action::CreateGroup))
        .and_then(|i| i.blocked)
}

/// Die wichtigsten Maße eines Schritts für den Hinweis: höchstens [`HOVER_ROWS`] Zeilen aus
/// [`properties::feature_rows`], Maße (Längen, Grad) zuerst; ohne Maße die ersten Zeilen.
#[doc(hidden)]
pub fn hover_rows(state: &AppState, f: &planora_feature::Feature) -> Vec<(String, String)> {
    let (mut rows, rest): (Vec<_>, Vec<_>) = properties::feature_rows(state, f)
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
        || DisplayUnit::ALL
            .iter()
            .any(|u| value.ends_with(&format!(" {}", u.symbol())))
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
    layout: &Layout,
    row: Rect,
    action: &mut Option<Action>,
) -> Option<MarkerHit> {
    let gaps = &layout.gaps;
    let &x = layout.marker_gaps.get(bar.pos)?;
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
            *action = Some(Action::Go(bar.prev));
        } else if right && bar.pos < bar.len() {
            *action = Some(Action::Go(bar.next));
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
        Action::FindInWindow(id) => {
            let ids = acting_ids(state, id);
            crate::find_in::find_steps_in_window(state, &ids);
        }
        // Wie ein Doppelklick im Feature-Baum; den Dialog öffnet die App aus `edit_request`
        // (siehe [`super::open_step`]).
        Action::Open(id) => {
            stop_playing(ctx);
            browser::edit(state, id);
        }
        Action::Go(position) => {
            stop_playing(ctx);
            background::run(state, move |state| {
                let _ = move_marker(state, position);
            });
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
                state.rename_copy = None;
            }
        }
        Action::ToggleSuppress(id) => {
            stop_playing(ctx);
            let ids = acting_ids(state, id);
            if ids.len() > 1 {
                // Alle bekommen den Zustand, der dem geklickten Schritt bevorsteht.
                let suppress = state.document.feature(id).is_some_and(|f| !f.suppressed);
                background::run(state, move |state| {
                    let _ = browser::set_suppressed_many(state, &ids, suppress);
                });
            } else {
                background::run(state, move |state| {
                    let _ = browser::toggle_suppress(state, id);
                });
            }
        }
        Action::Delete(id) => {
            stop_playing(ctx);
            let ids = acting_ids(state, id);
            if ids.len() > 1 {
                background::run(state, move |state| {
                    browser::request_delete_many(state, &ids)
                });
            } else {
                background::run(state, move |state| browser::request_delete(state, id));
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
        Action::MoveSteps(ids, to, group) => {
            stop_playing(ctx);
            background::run(state, move |state| {
                let _ = move_steps(state, &ids, to, group);
            });
        }
        Action::Hint(text) => state.message = Some(text),
        Action::CreateGroup => {
            stop_playing(ctx);
            let _ = create_group(state);
        }
        Action::ToggleGroup(g) => {
            let _ = toggle_expanded(state, g);
        }
        Action::ClickGroup(g, mods) => click_group(state, g, mods),
        Action::RenameGroup(g) => begin_group_rename(state, g),
        Action::CommitGroupRename => {
            let _ = commit_group_rename(state);
        }
        Action::CancelGroupRename => cancel_group_rename(state),
        Action::SuppressGroup(g) => {
            stop_playing(ctx);
            background::run(state, move |state| {
                let _ = suppress_group(state, g);
            });
        }
        Action::FindGroup(g) => find_group_in_browser(state, g),
        Action::DeleteGroup(g) => {
            stop_playing(ctx);
            request_group_delete(state, g);
        }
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
    // Eine zugeklappte Gruppe ist ein Schritt (Spec A3).
    let next = step_target(state, true);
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
