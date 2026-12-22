//! Das Markierungsmenü in der Ansicht (TP 8 E3, Spec §5.1–§5.6): Ein Rechtsklick ohne Zug öffnet
//! Rad und Liste; ein Rechtszug wählt einen Platz des Rads, sobald die Taste losgelassen wird. Ein
//! Zug ändert nie die Auswahl: Er wirkt nur auf das Gewählte, nie auf das Objekt unter dem Zeiger.
//!
//! Ablauf je Bild in der Ansicht: [`take_escape`] (vor Werkzeugen und Dialogen), [`input`] (Drücken,
//! Ziehen, Loslassen der rechten Taste) und am Ende [`show`] (Rad, Liste, Klicks darauf). Den Stand
//! hält [`AppState::marking`]; graue Plätze, den Namen hinter „Wiederholen“ und die Liste mit den
//! angehefteten Befehlen trägt der Arbeitsbereich je Bild ein
//! ([`crate::workspace::Workspace::refresh_list_grey`]).
//!
//! Ausgeführt wird über den Arbeitsbereich ([`AppState::list_request`], noch im selben `update`):
//! OK und Abbrechen über [`AppState::request_confirm`], alles andere wie aus einem Menü
//! (`run_action_from(.., Origin::Menu)`). Ein Zeichenbefehl des Skizzenrads ohne offene Skizze
//! beginnt „Skizze erstellen“; das Werkzeug folgt, sobald die Skizze offen ist
//! ([`AppState::marking_sketch_tool`]).

use super::gesture::{Gesture, GestureEnd, HOLD_SECS};
use super::list::{self, ListItem};
use super::wheel::{Dir, Slot, Wheel, dir_of, slot, slot_action};
use crate::command_box::HitAction;
use crate::keymap::Action;
use crate::running_command::Confirm;
use crate::sketch_state::Item;
use crate::state::AppState;
use egui::{Color32, Id, LayerId, Order, Pos2, Rect, Sense, Vec2, pos2, vec2};
use planora_i18n::tr;
use planora_render::Pick;

/// Breite eines Platzes im Rad: mindestens `SLOT_W`, sonst so breit wie der längste Name des Rads
/// (Fusion zeigt die Namen ganz), höchstens `SLOT_W_MAX` (darüber wird der Name gekappt). Höhe.
const SLOT_W: f32 = 190.0;
const SLOT_W_MAX: f32 = 340.0;
const SLOT_H: f32 = 26.0;
/// Schrift der Plätze.
const SLOT_FONT_PX: f32 = 13.0;
/// Links im Platz: Rand, Symbol, Abstand zum Text; rechts: Rand. Platz für den Pfeil hinter
/// „Skizze“.
const SLOT_TEXT_X: f32 = 8.0 + 16.0 + 6.0;
const SLOT_PAD_R: f32 = 12.0;
const ARROW_W: f32 = 12.0;
/// Abstand der Plätze O/W von der Mitte über die halbe Platzbreite hinaus, ebenso der schrägen
/// Plätze waagrecht (bei 190 px Breite 140 und 120 px); N/S und die schrägen senkrecht.
const RX_EXTRA: f32 = 45.0;
const RY: f32 = 66.0;
const RD_X_EXTRA: f32 = 25.0;
const RD_Y: f32 = 33.0;
/// So lange (Sekunden) muss der Zeiger auf „Skizze ▾“ stehen, bis das Skizzenrad aufgeht (Fusion:
/// Zeiger auf „Skizze“ öffnet es; die Zeit ist nicht gemessen). Wer zügig über den Platz hinweg zur
/// Liste darunter fährt, wechselt das Rad so nicht.
pub const SKETCH_HOVER_SECS: f64 = 0.25;
/// Halbmesser der Mitte (Zurück im Skizzenrad).
const CENTER_R: f32 = 16.0;
/// Abstand zwischen Rad und Liste.
const LIST_GAP: f32 = 8.0;
const ROW_H_GUESS: f32 = 22.0;

/// Wo das Menü steht.
#[derive(Clone, Debug)]
pub enum Phase {
    /// Die rechte Taste ist gedrückt; der Zug läuft. `drag`: Der Zug darf einen Platz wählen
    /// (nicht, wenn Schwenken oder Drehen auf der rechten Taste liegt).
    Pressed { gesture: Gesture, drag: bool },
    /// Rad und Liste sind offen, um `center` (Ort des Rechtsklicks).
    Open { center: Pos2, wheel: Wheel },
}

/// Was beim Öffnen gewählt war: verschwindet es (Rückgängig, Löschen), schließt das Menü.
#[derive(Clone, Debug, PartialEq)]
struct Target {
    picks: Vec<Pick>,
    sketch: Vec<Item>,
}

impl Target {
    fn of(state: &AppState) -> Target {
        Target {
            picks: state.selection.items().to_vec(),
            sketch: state
                .sketch_session
                .as_ref()
                .map(|se| se.selection.clone())
                .unwrap_or_default(),
        }
    }
}

/// Das Markierungsmenü des Tabs ([`AppState::marking`]).
#[derive(Clone, Debug)]
pub struct MarkingMenu {
    pub phase: Phase,
    /// Das Fenster der Ansicht, in dem es gilt; Rad und Liste bleiben ganz darin.
    pub rect: Rect,
    /// Beim Öffnen war eine Skizze offen (Skizzenfassung der Plätze und der Liste).
    pub in_sketch: bool,
    /// Graue Plätze mit Grund (Arbeitsbereich je Bild).
    pub grey: Vec<(Slot, String)>,
    /// Name des Befehls hinter „Wiederholen“ (Arbeitsbereich je Bild).
    pub repeat: Option<String>,
    /// Die Liste samt angehefteten Befehlen (Arbeitsbereich je Bild); ohne Arbeitsbereich gilt
    /// [`list::list_for`].
    pub list: Option<Vec<ListItem>>,
    /// Waren beim Öffnen Fenster offen? Geht danach eines auf, schließt das Menü (App).
    pub windows_at_open: Option<bool>,
    /// Lage von Rad und Liste im letzten Bild.
    pub wheel_rect: Option<Rect>,
    pub list_rect: Option<Rect>,
    /// Die Plätze des Rads im letzten Bild (Feld, Lage).
    pub slot_rects: Vec<(Slot, Rect)>,
    target: Option<Target>,
    list_size: Option<Vec2>,
    /// Seit wann der Zeiger auf „Skizze ▾“ steht (offenes Hauptrad).
    sketch_hover: Option<f64>,
    /// Zeiger im ersten Bild des offenen Menüs, und ob er sich seither bewegt hat: Erst dann zählt
    /// das Verweilen auf „Skizze ▾“ (am unteren Rand schiebt sich das Rad sonst unter den
    /// ruhenden Zeiger und das Skizzenrad ginge von selbst auf).
    open_pointer: Option<Pos2>,
    pointer_moved: bool,
}

impl MarkingMenu {
    fn pressed(at: Pos2, t: f64, drag: bool, rect: Rect, in_sketch: bool) -> MarkingMenu {
        MarkingMenu {
            phase: Phase::Pressed {
                gesture: Gesture::new(at, t),
                drag,
            },
            rect,
            in_sketch,
            grey: Vec::new(),
            repeat: None,
            list: None,
            windows_at_open: None,
            wheel_rect: None,
            list_rect: None,
            slot_rects: Vec::new(),
            target: None,
            list_size: None,
            sketch_hover: None,
            open_pointer: None,
            pointer_moved: false,
        }
    }

    /// Rad und Liste sind offen (nicht nur ein laufender Zug).
    pub fn is_open(&self) -> bool {
        matches!(self.phase, Phase::Open { .. })
    }

    /// Das gerade geltende Rad.
    pub fn wheel(&self) -> Wheel {
        match &self.phase {
            Phase::Pressed { gesture, .. } => gesture.wheel(),
            Phase::Open { wheel, .. } => *wheel,
        }
    }

    /// Warum `s` grau ist, falls es grau ist.
    pub fn grey_reason(&self, s: Slot) -> Option<&str> {
        self.grey
            .iter()
            .find(|(x, _)| *x == s)
            .map(|(_, why)| why.as_str())
    }
}

/// Öffnet Rad und Liste um `at` in der Ansicht `rect`, wie ein Rechtsklick ohne Zug (ohne die
/// Auswahl zu ändern); für Befehle und Tests.
pub fn open(state: &mut AppState, at: Pos2, rect: Rect) {
    let in_sketch = state.sketch_session.is_some();
    let mut m = MarkingMenu::pressed(at, 0.0, true, rect, in_sketch);
    m.phase = Phase::Open {
        center: at,
        wheel: Wheel::Main,
    };
    state.marking = Some(m);
}

/// Die Ebene der Fläche hinter dem offenen Menü: Sie nimmt Klicks in der Ansicht auf, damit ein
/// Klick daneben nur schließt und nichts wählt.
fn backdrop_layer() -> LayerId {
    LayerId::new(Order::Foreground, Id::unique("planora-marking-backdrop"))
}

/// Esc schließt ein offenes Menü (oder bricht einen Zug ab) und wird dabei verbraucht, bevor
/// Werkzeuge und Dialoge es sehen. `true`, wenn so verbraucht.
pub fn take_escape(ctx: &egui::Context, state: &mut AppState) -> bool {
    if state.marking.is_none() || !ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        return false;
    }
    ctx.input_mut(|i| {
        let m = i.modifiers;
        i.consume_key(m, egui::Key::Escape)
    });
    state.marking = None;
    ctx.request_repaint();
    true
}

/// Eingabe der rechten Taste in der Ansicht `rect` (aktives Fenster, Ebene `layer`), nach den
/// Werkzeugen des Bildes und vor dem Wählen. `blocked`: Der Zeiger steht über einem eigenen Ziel der rechten
/// Taste (Würfel, Home-Knopf, Triade). Liefert den Ort eines Rechtsklicks ohne Zug, der eben Rad
/// und Liste geöffnet hat: Dort wählt die Ansicht das Objekt unter dem Zeiger (Spec §5.1).
pub fn input(
    ui: &egui::Ui,
    layer: LayerId,
    rect: Rect,
    state: &mut AppState,
    blocked: bool,
) -> Option<Pos2> {
    let ctx = ui.ctx().clone();
    let (sec_pressed, sec_down, prim_down, prim_pressed, mid_pressed, pos, t) = ui.input(|i| {
        (
            i.pointer.button_pressed(egui::PointerButton::Secondary),
            i.pointer.secondary_down(),
            i.pointer.primary_down(),
            i.pointer.primary_pressed(),
            i.pointer.button_pressed(egui::PointerButton::Middle),
            i.pointer.latest_pos(),
            i.time,
        )
    });
    if crate::keymap::settings_ui::is_capturing(&ctx) {
        return None;
    }
    let phase = state.marking.as_ref().map(|m| m.phase.clone());
    match phase {
        Some(Phase::Pressed { mut gesture, drag }) => {
            // Linke Taste bricht den Zug ab (Esc in `take_escape`).
            if prim_pressed {
                state.marking = None;
                return None;
            }
            let p = pos.unwrap_or_else(|| gesture.origin());
            if sec_down {
                gesture.update(p, t);
                let visible = gesture.wheel_visible(t);
                if let Some(m) = state.marking.as_mut() {
                    m.phase = Phase::Pressed { gesture, drag };
                }
                if !visible {
                    ctx.request_repaint_after(std::time::Duration::from_secs_f64(HOLD_SECS));
                } else {
                    ctx.request_repaint();
                }
                return None;
            }
            // Ohne Zug steht das Hauptrad noch am Ort des Drückens.
            let start = gesture.origin();
            let grey = state
                .marking
                .as_ref()
                .map(|m| m.grey.clone())
                .unwrap_or_default();
            match gesture.release(p, t) {
                GestureEnd::Click => {
                    if let Some(m) = state.marking.as_mut() {
                        m.phase = Phase::Open {
                            center: start,
                            wheel: Wheel::Main,
                        };
                    }
                    ctx.request_repaint();
                    return Some(start);
                }
                GestureEnd::Chose(w, d) if drag => {
                    state.marking = None;
                    let running = state.running_command().is_some();
                    run_slot(state, slot(w, d, running), &grey);
                }
                _ => state.marking = None,
            }
            return None;
        }
        Some(Phase::Open { .. }) => {
            if mid_pressed {
                state.marking = None;
                return None;
            }
            if !sec_pressed {
                return None;
            }
            // Ein neuer Rechtsklick schließt das Menü; in der Ansicht beginnt er ein neues.
            state.marking = None;
        }
        None => {}
    }
    if !sec_pressed || blocked {
        return None;
    }
    let p = pos.filter(|p| rect.contains(*p))?;
    // Nur, wenn nichts über der Ansicht liegt (Fenster, Leisten); die Fläche hinter dem eben
    // geschlossenen Menü zählt als Ansicht.
    let top = ctx.layer_id_at(p);
    if top.is_some_and(|l| l != layer && l != backdrop_layer()) {
        return None;
    }
    // Ein Linkszug läuft (Ziehauswahl, Griff, Punkt): Die rechte Taste bricht nur ihn ab (das tut
    // er selbst), das Rad öffnet nicht.
    if prim_down || state.drag_select.is_some() || state.drag_right_abort {
        return None;
    }
    let km = crate::keymap::mouse::current(&ctx);
    let drag = !crate::keymap::mouse::right_drag_navigates(&km, ui);
    let in_sketch = state.sketch_session.is_some();
    state.marking = Some(MarkingMenu::pressed(p, t, drag, rect, in_sketch));
    ctx.request_repaint_after(std::time::Duration::from_secs_f64(HOLD_SECS));
    None
}

/// Führt Platz `s` aus. Graue Plätze (`grey`) nennen ihren Grund in der Statuszeile und tun sonst
/// nichts; „Skizze“ öffnet nur das Skizzenrad (das macht der Aufrufer).
fn run_slot(state: &mut AppState, s: Slot, grey: &[(Slot, String)]) {
    if s == Slot::SketchMenu {
        return;
    }
    let why = grey.iter().find(|(x, _)| *x == s).map(|(_, w)| w.clone());
    if let Some(why) = why {
        state.message = None;
        state.info = Some(why);
        return;
    }
    match s {
        Slot::Ok => state.request_confirm(Confirm::Ok),
        Slot::Cancel => state.request_confirm(Confirm::Cancel),
        _ => {
            let in_sketch = state.sketch_session.is_some();
            let Some(a) = slot_action(s, in_sketch) else {
                return;
            };
            if !in_sketch && draws_in_sketch(s) {
                // Ohne offene Skizze: erst „Skizze erstellen“, das Werkzeug folgt (Spec §5.3).
                state.list_request = Some(HitAction::App(Action::CreateSketch));
                state.marking_sketch_tool = Some(a);
            } else {
                state.list_request = Some(HitAction::App(a));
            }
        }
    }
}

/// Zeichenbefehle des Skizzenrads, die ohne offene Skizze über „Skizze erstellen“ beginnen.
pub fn draws_in_sketch(s: Slot) -> bool {
    matches!(
        s,
        Slot::Rectangle | Slot::Spline | Slot::Project | Slot::Line | Slot::Circle
    )
}

/// Versatz eines Platzes der Breite `w` von der Mitte des Rads.
fn offset(d: Dir, w: f32) -> Vec2 {
    let rx = w / 2.0 + RX_EXTRA;
    let rd_x = w / 2.0 + RD_X_EXTRA;
    match d {
        Dir::N => vec2(0.0, -RY),
        Dir::NE => vec2(rd_x, -RD_Y),
        Dir::E => vec2(rx, 0.0),
        Dir::SE => vec2(rd_x, RD_Y),
        Dir::S => vec2(0.0, RY),
        Dir::SW => vec2(-rd_x, RD_Y),
        Dir::W => vec2(-rx, 0.0),
        Dir::NW => vec2(-rd_x, -RD_Y),
    }
}

/// Halbe Ausdehnung des Rads mit Plätzen der Breite `w`.
fn wheel_half(w: f32) -> Vec2 {
    vec2(w + RX_EXTRA, RY + SLOT_H / 2.0)
}

/// Lage des Platzes in Richtung `d` (Breite `w`) um `center`.
fn slot_rect(center: Pos2, d: Dir, w: f32) -> Rect {
    Rect::from_center_size(center + offset(d, w), vec2(w, SLOT_H))
}

/// Platzbreite `w`, gekappt so, dass das ganze Rad in die Ansicht `view` passt (in kleinen
/// Ansichten werden lange Namen dann abgeschnitten); nie unter [`SLOT_W`].
pub fn fit_slot_width(w: f32, view: Rect) -> f32 {
    w.min((view.width() / 2.0 - RX_EXTRA).floor()).max(SLOT_W)
}

/// Richtung des Platzes unter `p` im offenen Rad um `center` (Plätze der Breite `w`): zuerst der
/// Platz, dessen Rechteck `p` enthält (die breiten schrägen Plätze reichen weit in die Sektoren
/// von O und W), sonst nach dem Winkel wie im Zug; `None` in der Mitte.
pub fn hit_dir(center: Pos2, w: f32, p: Pos2) -> Option<Dir> {
    Dir::ALL
        .into_iter()
        .find(|d| slot_rect(center, *d, w).contains(p))
        .or_else(|| dir_of(p - center))
}

/// Alle Plätze des Rads `wheel` um `center` mit ihrer Lage.
fn slot_rects(center: Pos2, w: f32, wheel: Wheel, running: bool) -> Vec<(Slot, Rect)> {
    Dir::ALL
        .into_iter()
        .map(|d| (slot(wheel, d, running), slot_rect(center, d, w)))
        .collect()
}

/// Breite des Texts eines Platzes in der Schrift der Plätze.
pub fn slot_text_width(ui: &egui::Ui, text: &str) -> f32 {
    ui.fonts_mut(|f| {
        f.layout_no_wrap(
            text.to_string(),
            egui::FontId::proportional(SLOT_FONT_PX),
            Color32::PLACEHOLDER,
        )
        .size()
        .x
    })
}

/// Platzbreite des Rads `wheel`: Der längste Name passt ganz hinein (samt Symbol und Pfeil),
/// zwischen [`SLOT_W`] und [`SLOT_W_MAX`].
fn slot_width(ui: &egui::Ui, m: &MarkingMenu, wheel: Wheel, running: bool) -> f32 {
    Dir::ALL
        .into_iter()
        .map(|d| {
            let s = slot(wheel, d, running);
            let arrow = if s == Slot::SketchMenu { ARROW_W } else { 0.0 };
            SLOT_TEXT_X + slot_text_width(ui, &slot_text(m, s)) + arrow + SLOT_PAD_R
        })
        .fold(SLOT_W, f32::max)
        .min(SLOT_W_MAX)
        .ceil()
}

/// Verschiebung, die `b` ganz in `r` bringt (so weit möglich; ist `b` größer, bleibt die linke
/// obere Ecke in `r`).
fn shift_into(b: Rect, r: Rect) -> Vec2 {
    let axis = |lo: f32, hi: f32, rlo: f32, rhi: f32| {
        if hi - lo >= rhi - rlo || lo < rlo {
            rlo - lo
        } else if hi > rhi {
            rhi - hi
        } else {
            0.0
        }
    };
    vec2(
        axis(b.min.x, b.max.x, r.min.x, r.max.x),
        axis(b.min.y, b.max.y, r.min.y, r.max.y),
    )
}

/// Lage von Rad und Liste um `center` in `view` (Randlage, Spec §5.1): Die Liste steht unter dem
/// Rad (links bündig); passt das nicht, rechts oder links daneben (in niedrigen Ansichten ab dem
/// oberen Rand). Beides wird zusammen in die Ansicht geschoben.
/// Liefert Mitte, Rad und Liste. Plätze in der Mindestbreite; sonst [`layout_with`].
pub fn layout(center: Pos2, list: Option<Vec2>, view: Rect) -> (Pos2, Rect, Option<Rect>) {
    layout_with(center, SLOT_W, list, view)
}

/// Wie [`layout`], mit Plätzen der Breite `slot_w`.
pub fn layout_with(
    center: Pos2,
    slot_w: f32,
    list: Option<Vec2>,
    view: Rect,
) -> (Pos2, Rect, Option<Rect>) {
    let wheel = Rect::from_center_size(center, wheel_half(slot_w) * 2.0);
    let Some(size) = list else {
        let d = shift_into(wheel, view);
        return (center + d, wheel.translate(d), None);
    };
    // Links bündig mit dem Rad: Die Lage hängt nicht von der Breite der Liste ab (sie ist im
    // ersten Bild nur geschätzt).
    let below = Rect::from_min_size(pos2(wheel.min.x, wheel.max.y + LIST_GAP), size);
    let right = Rect::from_min_size(pos2(wheel.max.x + LIST_GAP, wheel.min.y), size);
    let left = Rect::from_min_size(pos2(wheel.min.x - LIST_GAP - size.x, wheel.min.y), size);
    let fits = |l: Rect| {
        let u = wheel.union(l);
        u.width() <= view.width() && u.height() <= view.height()
    };
    // Passt nichts ganz (niedrige Ansicht), steht die Liste neben dem Rad ab dem oberen Rand: So
    // bleiben die meisten Zeilen sichtbar; nur wenn auch das nicht geht, rollt sie unter dem Rad.
    let beside = |l: Rect| {
        Rect::from_min_size(
            pos2(l.min.x, view.min.y),
            vec2(size.x, size.y.min(view.height())),
        )
    };
    let list = [below, right, left]
        .into_iter()
        .find(|l| fits(*l))
        .or_else(|| {
            [right, left]
                .into_iter()
                .map(beside)
                .find(|l| wheel.union(*l).width() <= view.width())
        })
        .unwrap_or(below);
    let d = shift_into(wheel.union(list), view);
    let list = list.translate(d);
    // Zu hoch für die Ansicht: Die Liste endet am Rand (sie rollt dann).
    let list = Rect::from_min_max(list.min, pos2(list.max.x, list.max.y.min(view.max.y)));
    (center + d, wheel.translate(d), Some(list))
}

/// Der Text eines Platzes (ohne den Pfeil hinter „Skizze“).
pub fn slot_text(m: &MarkingMenu, s: Slot) -> String {
    let in_sketch = m.in_sketch;
    match s {
        Slot::Repeat => match &m.repeat {
            Some(name) => tr!("marking-repeat", name = name.clone()),
            None => tr!("marking-repeat-none-label"),
        },
        Slot::Ok => tr!("common-ok"),
        Slot::Cancel => tr!("common-cancel"),
        Slot::SketchMenu => tr!("marking-sketch"),
        s => slot_action(s, in_sketch)
            .map(Action::label)
            .unwrap_or_default(),
    }
}

/// Das Symbol eines Platzes (Katalog; OK, Abbrechen und „Skizze“ eigens).
fn paint_slot_icon(painter: &egui::Painter, r: Rect, s: Slot, in_sketch: bool, color: Color32) {
    use crate::icons::{self, Icon, IconSource};
    match s {
        Slot::Ok => icons::paint_check(painter, r, color),
        Slot::Cancel => icons::paint_source(painter, r, IconSource::Font(Icon::Close), color),
        Slot::SketchMenu => {
            icons::paint_source(painter, r, IconSource::Font(Icon::SketchOnPlane), color)
        }
        s => {
            if let Some(e) = slot_action(s, in_sketch).and_then(crate::command_catalog::entry) {
                icons::paint_source(painter, r, e.icon, color);
            }
        }
    }
}

/// Zeichnet das Rad um `center` in `painter`, Plätze der Breite `w`; `hot` ist die Richtung unter
/// dem Zeiger.
fn paint_wheel(
    ui: &egui::Ui,
    m: &MarkingMenu,
    center: Pos2,
    w: f32,
    wheel: Wheel,
    hot: Option<Dir>,
    running: bool,
) {
    let painter = ui.painter();
    let visuals = ui.visuals();
    let in_sketch = m.in_sketch;
    let fill = visuals.window_fill;
    let stroke = visuals.window_stroke;
    let hot_fill = visuals.selection.bg_fill;
    let text = visuals.text_color();
    let weak = visuals.weak_text_color();
    // Mitte: ein Ring, im Skizzenrad mit Pfeil zurück.
    painter.circle(center, CENTER_R, fill, stroke);
    if wheel == Wheel::Sketch {
        let r = Rect::from_center_size(center, vec2(14.0, 14.0));
        crate::icons::paint_source(
            painter,
            r,
            crate::icons::IconSource::Font(crate::icons::Icon::Back),
            text,
        );
    }
    if let Some(d) = hot {
        let tip = center + offset(d, w).normalized() * (CENTER_R + 6.0);
        painter.line_segment([center, tip], egui::Stroke::new(2.0, hot_fill));
    }
    for d in Dir::ALL {
        let s = slot(wheel, d, running);
        let r = slot_rect(center, d, w);
        let grey = m.grey_reason(s).is_some();
        let is_hot = hot == Some(d) && !grey;
        painter.rect(
            r,
            SLOT_H / 2.0,
            if is_hot { hot_fill } else { fill },
            stroke,
            egui::StrokeKind::Inside,
        );
        let color = if grey { weak } else { text };
        let icon = Rect::from_min_size(r.min + vec2(8.0, 5.0), vec2(16.0, 16.0));
        paint_slot_icon(painter, icon, s, in_sketch, color);
        let clip = painter.with_clip_rect(r.shrink(2.0));
        let text_r = clip.text(
            pos2(icon.right() + 6.0, r.center().y),
            egui::Align2::LEFT_CENTER,
            slot_text(m, s),
            egui::FontId::proportional(SLOT_FONT_PX),
            color,
        );
        // Der Pfeil hinter „Skizze“ (Fusion „Skizze ▾“) als Dreieck: ▾ fehlt in Montserrat und
        // Roboto und käme als leeres Kästchen (`tests/fonts.rs` lässt solche Zeichen nicht zu).
        if s == Slot::SketchMenu {
            paint_down_arrow(&clip, pos2(text_r.right() + 7.0, r.center().y), color);
        }
    }
}

/// Kleines Dreieck mit der Spitze nach unten um `c` (Pfeil eines Untermenüs).
fn paint_down_arrow(painter: &egui::Painter, c: Pos2, color: Color32) {
    let (hw, hh) = (4.0, 2.5);
    painter.add(egui::Shape::convex_polygon(
        vec![
            pos2(c.x - hw, c.y - hh),
            pos2(c.x + hw, c.y - hh),
            pos2(c.x, c.y + hh),
        ],
        color,
        egui::Stroke::NONE,
    ));
}

/// Zeichnet ein offenes Menü oder das Rad eines gehaltenen Zugs und nimmt Klicks auf Rad und
/// Liste an. Am Ende des Bildes der Ansicht aufrufen.
pub fn show(ui: &egui::Ui, state: &mut AppState) {
    let Some(mut m) = state.marking.clone() else {
        return;
    };
    let ctx = ui.ctx().clone();
    // Skizze geöffnet oder geschlossen: Das Menü gehört nicht mehr dazu.
    if m.in_sketch != state.sketch_session.is_some() {
        state.marking = None;
        return;
    }
    let running = state.running_command().is_some();
    let (t, pointer) = ui.input(|i| (i.time, i.pointer.latest_pos()));
    match m.phase.clone() {
        Phase::Pressed { gesture, drag } => {
            if !drag || !gesture.wheel_visible(t) {
                return;
            }
            let w = fit_slot_width(slot_width(ui, &m, gesture.wheel(), running), m.rect);
            let (center, wheel_rect, _) = layout_with(gesture.origin(), w, None, m.rect);
            let hot = pointer.and_then(|p| dir_of(p - gesture.origin()));
            egui::Area::new(Id::unique("planora-marking-wheel"))
                .order(Order::Tooltip)
                .fixed_pos(wheel_rect.min)
                .constrain(false)
                .interactable(false)
                .show(&ctx, |ui| {
                    ui.allocate_exact_size(wheel_rect.size(), Sense::hover());
                    paint_wheel(ui, &m, center, w, gesture.wheel(), hot, running);
                });
            if let Some(cur) = state.marking.as_mut() {
                cur.wheel_rect = Some(wheel_rect);
                cur.slot_rects = slot_rects(center, w, gesture.wheel(), running);
            }
        }
        Phase::Open { center, wheel } => {
            // Ziel verschwunden (Rückgängig, Löschen): zu.
            let now = Target::of(state);
            match &m.target {
                Some(t) if *t != now => {
                    state.marking = None;
                    return;
                }
                Some(_) => {}
                None => m.target = Some(now),
            }
            let items = m
                .list
                .clone()
                .unwrap_or_else(|| list::list_for(state, m.in_sketch));
            // Breite aus den gemessenen Zeilen (längster Name samt Kürzel, mit Rahmen und
            // Rollbalken), nicht aus der Schätzung: Sonst brächen lange Namen um und die
            // Breite bliebe für immer so. Die Höhe kommt aus dem letzten Bild.
            let list_w = list::list_width(ui, &items)
                + egui::Frame::popup(ui.style()).total_margin().sum().x
                + ui.style().spacing.scroll.allocated_width();
            let list_w = list_w.min(m.rect.width() - 2.0 * LIST_GAP);
            let guess = vec2(
                list_w,
                m.list_size
                    .map_or_else(|| items.len() as f32 * ROW_H_GUESS + 12.0, |s| s.y),
            );
            let w = fit_slot_width(slot_width(ui, &m, wheel, running), m.rect);
            let (center, wheel_rect, list_rect) = layout_with(center, w, Some(guess), m.rect);
            let list_rect = list_rect.unwrap_or(wheel_rect);
            // Fläche hinter dem Menü: Ein Klick daneben schließt nur.
            let backdrop = egui::Area::new(backdrop_layer().id)
                .order(Order::Foreground)
                .fixed_pos(m.rect.min)
                .constrain(false)
                .show(&ctx, |ui| {
                    ui.allocate_exact_size(m.rect.size(), Sense::click_and_drag())
                        .1
                })
                .inner;
            let mut close = backdrop.clicked() || backdrop.secondary_clicked();
            // Rad.
            // Treffer zuerst über die Rechtecke der Plätze (Klick, Hervorhebung und Verweilen
            // gleich), sonst über die Richtung.
            let hot = pointer
                .filter(|p| wheel_rect.contains(*p))
                .and_then(|p| hit_dir(center, w, p));
            if let Some(p) = pointer {
                match m.open_pointer {
                    None => m.open_pointer = Some(p),
                    Some(q) if q != p => m.pointer_moved = true,
                    Some(_) => {}
                }
            }
            let wheel_resp = egui::Area::new(Id::unique("planora-marking-wheel"))
                .order(Order::Tooltip)
                .fixed_pos(wheel_rect.min)
                .constrain(false)
                .show(&ctx, |ui| {
                    let (_, r) = ui.allocate_exact_size(wheel_rect.size(), Sense::click());
                    paint_wheel(ui, &m, center, w, wheel, hot, running);
                    r
                })
                .inner;
            let mut next_wheel = wheel;
            if let Some(d) = hot {
                let s = slot(wheel, d, running);
                if let Some(why) = m.grey_reason(s) {
                    wheel_resp.clone().on_hover_text_at_pointer(why.to_string());
                }
            }
            // Zeiger auf „Skizze ▾“ (auf dem Platz selbst) öffnet nach kurzem Verweilen das
            // Skizzenrad, wie in Fusion; der Klick darauf bleibt.
            let on_sketch = wheel == Wheel::Main
                && m.pointer_moved
                && m.grey_reason(Slot::SketchMenu).is_none()
                && pointer.is_some_and(|p| slot_rect(center, Dir::S, w).contains(p));
            if on_sketch {
                let since = *m.sketch_hover.get_or_insert(t);
                let left = SKETCH_HOVER_SECS - (t - since);
                if left <= 0.0 {
                    next_wheel = Wheel::Sketch;
                    m.sketch_hover = None;
                    ctx.request_repaint();
                } else {
                    ctx.request_repaint_after(std::time::Duration::from_secs_f64(left));
                }
            } else {
                m.sketch_hover = None;
            }
            if wheel_resp.clicked() {
                let at = wheel_resp.interact_pointer_pos().unwrap_or(center);
                match hit_dir(center, w, at) {
                    // Die Mitte: im Skizzenrad zurück, im Hauptrad zu ohne Änderung (§5.1).
                    None if wheel == Wheel::Sketch => next_wheel = Wheel::Main,
                    None => close = true,
                    Some(d) => {
                        let s = slot(wheel, d, running);
                        if s == Slot::SketchMenu {
                            next_wheel = Wheel::Sketch;
                        } else if m.grey_reason(s).is_none() {
                            run_slot(state, s, &m.grey);
                            close = true;
                        }
                    }
                }
            }
            // Liste.
            let in_sketch = m.in_sketch;
            let grey = move |st: &AppState, a: Action| {
                list::grey_of_state(st, a).or_else(|| {
                    if in_sketch {
                        list::sketch_grey(st, a)
                    } else {
                        None
                    }
                })
            };
            // Je Inhalt eine eigene Fläche: egui merkt sich die Größe einer Fläche, eine längere
            // Liste unter derselben Id bliebe sonst auf die alte Höhe gekappt.
            let list_id = Id::unique("planora-marking-list").with((
                items.len(),
                center.x.round() as i32,
                center.y.round() as i32,
            ));
            let list_out = egui::Area::new(list_id)
                .order(Order::Tooltip)
                .fixed_pos(list_rect.min)
                .constrain(false)
                .show(&ctx, |ui| {
                    // Die Fläche legt sonst in ihrer Größe des letzten Bilds aus.
                    ui.set_max_size(list_rect.size());
                    egui::Frame::popup(ui.style())
                        .show(ui, |ui| {
                            let out = egui::ScrollArea::vertical()
                                .max_height((list_rect.height() - 12.0).max(ROW_H_GUESS))
                                .show(ui, |ui| list::list_ui(ui, state, &items, grey));
                            // Ungekappte Höhe der Zeilen: Sonst bliebe eine einmal gekappte
                            // Liste gekappt (die Lage rechnet mit der gemessenen Größe).
                            let extra = out.content_size.y - out.inner_rect.height();
                            (out.inner, extra.max(0.0))
                        })
                        .inner
                });
            let real = list_out.response.rect;
            let (chosen, hidden) = list_out.inner;
            if let Some(item) = chosen {
                list::apply(state, item);
                close = true;
            }
            // Klick daneben (auch auf Leisten und Fenster) oder mit der mittleren Taste: zu.
            let (prim_pressed, mid_pressed, at) = ui.input(|i| {
                (
                    i.pointer.primary_pressed(),
                    i.pointer.button_pressed(egui::PointerButton::Middle),
                    i.pointer.interact_pos(),
                )
            });
            if mid_pressed
                || (prim_pressed
                    && at.is_some_and(|p| !wheel_rect.contains(p) && !real.contains(p)))
            {
                close = true;
            }
            if close {
                state.marking = None;
                ctx.request_repaint();
                return;
            }
            let size = real.size() + vec2(0.0, hidden);
            if m.list_size != Some(size) {
                ctx.request_repaint();
            }
            m.list_size = Some(size);
            m.wheel_rect = Some(wheel_rect);
            m.slot_rects = slot_rects(center, w, wheel, running);
            m.list_rect = Some(real);
            m.phase = Phase::Open {
                center,
                wheel: next_wheel,
            };
            // Was der Arbeitsbereich in diesem Bild eingetragen hat, bleibt.
            if let Some(cur) = state.marking.as_ref() {
                m.grey = cur.grey.clone();
                m.repeat = cur.repeat.clone();
                m.list = cur.list.clone();
                m.windows_at_open = cur.windows_at_open;
            }
            state.marking = Some(m);
        }
    }
}

/// Je Bild in der App, vor den Fenstern: Rad und Liste anderer Tabs sind zu (Tabwechsel), und ein
/// Fenster, das aufgeht, während das Menü offen ist, schließt es (Spec §10). `windows_open`: Ist
/// gerade ein Fenster offen?
pub fn close_on_change(ws: &mut crate::workspace::Workspace, windows_open: bool) {
    let active = ws.active;
    for (i, tab) in ws.tabs.iter_mut().enumerate() {
        if i != active {
            tab.state.marking = None;
        }
    }
    let state = &mut ws.active_tab_mut().state;
    let Some(m) = state.marking.as_mut() else {
        return;
    };
    match m.windows_at_open {
        None => m.windows_at_open = Some(windows_open),
        Some(false) if windows_open => state.marking = None,
        Some(_) => {}
    }
}
