//! Ziehen in der Leiste (Zeitleiste wie Fusion, Spec §4.4): Schritte per Maus umordnen.
//!
//! Gezogen wird der Schritt unter der Maus, bzw. die ganze Auswahl, wenn er in ihr liegt. Ab
//! [`DRAG_THRESHOLD_PX`] Weg beginnt das Ziehen (darunter bleibt es ein Klick); es geht nur, wenn
//! der Marker am Ende steht ([`can_start_drag`]). Beim Ziehen zeigt eine Einfügelinie die Lücke:
//! in der Akzentfarbe, wenn das Ziel erlaubt ist, sonst rot mit dem Zeiger „nicht erlaubt“ und dem
//! Grund als Tooltip. [`Document::move_check`](planora_feature::Document::move_check) läuft einmal
//! je Zug und danach nur beim Wechsel der Lücke. Esc und Rechtsklick brechen ab und hinterlassen
//! nichts; Loslassen auf einem erlaubten Ziel verschiebt in einem Rückgängig-Schritt.

use super::model::{StepState, StepView, effective_selection, marker_position};
use crate::icons;
use crate::state::AppState;
use crate::theme;
use egui::{Pos2, Rect, pos2, vec2};
use planora_feature::{DropGroup, DropTarget, FeatureId, MoveCheck, MoveRefusal};
use planora_i18n::tr;
use std::sync::Arc;

/// Ab diesem Weg (in Punkten) wird aus dem Drücken auf einen Schritt ein Ziehen, vorher ein Klick.
pub const DRAG_THRESHOLD_PX: f32 = 4.0;

/// Breite des Randstreifens, in dem die Reihe beim Ziehen rollt.
const EDGE_ZONE: f32 = 28.0;

/// Rollgeschwindigkeit am Rand (Punkte je Bild).
const EDGE_SPEED: f32 = 10.0;

/// Wie weit der Zeiger über oder unter der Reihe sein darf, ohne dass das Ziel verfällt.
const VERTICAL_SLACK: f32 = 30.0;

/// Das Ziehen: welche Schritte, wo es anfing und ob es schon läuft (egui-Speicher je Leiste).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct DragState {
    pub ids: Vec<FeatureId>,
    pub start: Pos2,
    pub active: bool,
}

/// Alles, was ein Zug über das Ziehen hinaus merkt.
#[derive(Clone)]
struct DragRun {
    drag: DragState,
    /// Das Ziehen darf nicht beginnen (Meldung ist schon ausgegeben).
    refused: bool,
    /// Esc oder Rechtsklick: nichts mehr tun, bis die Taste losgelassen wird.
    cancelled: bool,
    /// Die Fakten der Prüfung, einmal je Zug gebaut.
    check: Option<Arc<MoveCheck>>,
    /// Die Lücke unter dem Zeiger und ihr Urteil (`None`: keine Lücke, etwa weit weg von der Reihe).
    gap: Option<usize>,
    verdict: Option<Result<(), MoveRefusal>>,
    /// Nummer des letzten Bildes, in dem der Zug gezeichnet wurde (fehlt ein Bild, ist die Leiste
    /// nicht mehr da: anderer Tab, Skizze, verdeckt).
    frame: u64,
    /// Dokumentstand bei Beginn des Zugs; ändert er sich (Strg+Z mitten im Zug), ist das Urteil
    /// veraltet.
    stand: Option<(u64, Vec<FeatureId>)>,
}

/// Der Dokumentstand, an dem ein Zug erkennt, dass sich unter ihm etwas geändert hat.
fn stand(state: &AppState) -> (u64, Vec<FeatureId>) {
    (
        state.document.edit_count(),
        state.document.features().iter().map(|f| f.id).collect(),
    )
}

/// Lebt der gespeicherte Zug noch? Nur, wenn die Leiste im Bild davor gezeichnet wurde.
fn is_live(ctx: &egui::Context, run: &DragRun) -> bool {
    run.frame + 1 >= ctx.cumulative_frame_nr()
}

/// Was das Ziehen in diesem Bild bewirkt.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Outcome {
    /// Nichts; Klicks gelten wie sonst.
    None,
    /// Das Ziehen hat den Mausdruck verbraucht: kein Klick auf den Schritt.
    Taken,
    /// Das Ziehen darf nicht beginnen; der Grund gehört in die Statuszeile.
    Hint(String),
    /// Losgelassen auf einem erlaubten Ziel.
    Drop(Vec<FeatureId>, DropTarget),
}

fn run_key(instance: u64) -> egui::Id {
    super::view::bar_id().with(("drag", instance))
}

/// Läuft in dieser Leiste gerade ein Ziehen (auch ein abgebrochenes bis zum Loslassen)? Dann
/// gehören Esc und Rechtsklick dem Ziehen.
pub(crate) fn busy(ctx: &egui::Context, instance: u64) -> bool {
    ctx.data(|d| d.get_temp::<DragRun>(run_key(instance)))
        .is_some_and(|run| is_live(ctx, &run))
}

/// Zielort für die Lücke `gap` (0 = vor dem ersten Schritt, `steps.len()` = ganz am Ende).
pub(crate) fn gap_target(steps: &[StepView], gap: usize) -> DropTarget {
    steps
        .get(gap)
        .map_or(DropTarget::End, |s| DropTarget::Before(s.id))
}

/// Darf ein Ziehen beginnen? Der Marker muss am Ende stehen, es darf keine Skizze offen sein, kein
/// Schritt bearbeitet und kein Wahlmodus laufen, und die Version darf nicht schreibgeschützt sein.
/// Der Fehler ist der Grund für die Statuszeile.
pub fn can_start_drag(state: &AppState) -> Result<(), String> {
    if let Some(why) = state.edit_lock() {
        return Err(why);
    }
    if state.read_only_view {
        return Err(tr!("shell-old-version-readonly"));
    }
    if state.sketch_session.is_some() {
        return Err(crate::state::sketch_open_lock());
    }
    if state.pending_pick.is_some() {
        return Err(tr!("project-pick-running"));
    }
    if marker_position(state) != state.document.features().len() {
        return Err(tr!("history-move-needs-end"));
    }
    Ok(())
}

/// Die Lage der Reihe in diesem Bild, wie [`update`] sie braucht.
pub(crate) struct Strip<'a> {
    pub instance: u64,
    pub steps: &'a [StepView],
    /// Lücken (x der Einfügelinie) vor jedem Schritt und hinter dem letzten.
    pub gaps: &'a [f32],
    /// Zeile der Schritte (für die Höhe der Linie).
    pub row: Rect,
    /// Sichtbarer Ausschnitt der Reihe (für das Rollen am Rand).
    pub view: Rect,
    /// Der Schritt, auf dem die Maus gerade gedrückt ist.
    pub pressed: Option<FeatureId>,
}

/// Der Weg des Zeigers und die Tasten dieses Bildes.
struct Pointer {
    pos: Option<Pos2>,
    down: bool,
    origin: Option<Pos2>,
    right_click: bool,
}

fn read_pointer(ctx: &egui::Context) -> Pointer {
    ctx.input(|i| Pointer {
        pos: i.pointer.latest_pos(),
        down: i.pointer.primary_down(),
        origin: i.pointer.press_origin(),
        right_click: i.pointer.button_pressed(egui::PointerButton::Secondary),
    })
}

/// Nächste Lücke zum Zeiger; `None`, wenn er zu weit über oder unter der Reihe ist.
fn gap_at(strip: &Strip, pos: Pos2) -> Option<usize> {
    if pos.y < strip.row.top() - VERTICAL_SLACK || pos.y > strip.row.bottom() + VERTICAL_SLACK {
        return None;
    }
    strip
        .gaps
        .iter()
        .enumerate()
        .min_by(|a, b| (a.1 - pos.x).abs().total_cmp(&(b.1 - pos.x).abs()))
        .map(|(i, _)| i)
}

/// Ein Bild des Ziehens: Zustand fortschreiben, Linie, Ziehbild und Tooltip zeichnen. Aufzurufen
/// in der Schrittreihe nach den Schritten.
pub(crate) fn update(ui: &mut egui::Ui, state: &AppState, strip: &Strip) -> Outcome {
    let ctx = ui.ctx().clone();
    let key = run_key(strip.instance);
    let mut run = ctx.data(|d| d.get_temp::<DragRun>(key));
    let pointer = read_pointer(&ctx);
    if run.is_none() {
        let (Some(id), true, Some(origin)) = (strip.pressed, pointer.down, pointer.origin) else {
            return Outcome::None;
        };
        let selection = effective_selection(state);
        let ids = if selection.contains(&id) {
            selection
        } else {
            vec![id]
        };
        run = Some(DragRun {
            drag: DragState {
                ids,
                start: origin,
                active: false,
            },
            refused: false,
            cancelled: false,
            check: None,
            gap: None,
            verdict: None,
            frame: ctx.cumulative_frame_nr(),
            stand: None,
        });
    }
    let Some(mut run) = run else {
        return Outcome::None;
    };
    // Fenster ohne Fokus (das Loslassen käme nie an), die Leiste ein Bild lang nicht gezeichnet
    // (anderer Tab) oder das Dokument unter dem Zug geändert (Strg+Z): ohne Spur abbrechen.
    let stale = !is_live(&ctx, &run)
        || !ctx.input(|i| i.focused)
        || run.stand.as_ref().is_some_and(|s| *s != stand(state));
    run.frame = ctx.cumulative_frame_nr();
    if stale && !run.cancelled {
        run.cancelled = true;
        run.drag.active = false;
        run.verdict = None;
    }
    // Esc und Rechtsklick: abbrechen, ohne Spur; erst das Loslassen beendet den Zug. Esc gehört
    // dem Zug (er leert weder die Auswahl noch bricht er etwas anderes ab).
    let esc = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
    if (esc || pointer.right_click) && !run.cancelled {
        run.cancelled = true;
        run.drag.active = false;
        run.verdict = None;
    }
    if run.cancelled || run.refused {
        return finish_or_keep(&ctx, key, run, &pointer, None);
    }
    // Schwelle: darunter bleibt es ein Klick.
    if !run.drag.active
        && pointer.down
        && let Some(pos) = pointer.pos
        && pos.distance(run.drag.start) >= DRAG_THRESHOLD_PX
    {
        match can_start_drag(state) {
            Ok(()) => {
                run.drag.active = true;
                run.check = Some(Arc::new(state.document.move_check()));
                run.stand = Some(stand(state));
            }
            Err(why) => {
                run.refused = true;
                return finish_or_keep(&ctx, key, run, &pointer, Some(Outcome::Hint(why)));
            }
        }
    }
    if !run.drag.active {
        // Noch ein Klick; loslassen lässt ihn gelten.
        if pointer.down {
            ctx.data_mut(|d| d.insert_temp(key, run));
        } else {
            ctx.data_mut(|d| d.remove::<DragRun>(key));
        }
        return Outcome::None;
    }
    // Lücke unter dem Zeiger; die Prüfung läuft nur, wenn sie wechselt.
    let gap = pointer.pos.and_then(|p| gap_at(strip, p));
    if gap != run.gap || (gap.is_some() && run.verdict.is_none()) {
        run.gap = gap;
        run.verdict = gap.zip(run.check.as_ref()).map(|(g, check)| {
            check.check(
                &state.document,
                &run.drag.ids,
                gap_target(strip.steps, g),
                DropGroup::Outside,
            )
        });
    }
    if pointer.down {
        paint(ui, state, strip, &run, pointer.pos);
        edge_scroll(ui, strip, pointer.pos);
        ctx.request_repaint();
        ctx.data_mut(|d| d.insert_temp(key, run));
        return Outcome::None;
    }
    // Losgelassen.
    ctx.data_mut(|d| d.remove::<DragRun>(key));
    match (run.gap, &run.verdict) {
        (Some(g), Some(Ok(()))) => Outcome::Drop(run.drag.ids, gap_target(strip.steps, g)),
        _ => Outcome::Taken,
    }
}

/// Abgebrochen oder abgelehnt: bis zum Loslassen den Zug halten, dann beenden. `now` ist, was das
/// Bild sofort meldet (die Meldung des Ablehnens).
fn finish_or_keep(
    ctx: &egui::Context,
    key: egui::Id,
    run: DragRun,
    pointer: &Pointer,
    now: Option<Outcome>,
) -> Outcome {
    if pointer.down {
        ctx.data_mut(|d| d.insert_temp(key, run));
        now.unwrap_or(Outcome::None)
    } else {
        ctx.data_mut(|d| d.remove::<DragRun>(key));
        // Der Mausdruck gehörte dem Ziehen: kein Klick auf den Schritt.
        now.unwrap_or(Outcome::Taken)
    }
}

/// Am Rand der Reihe rollt sie in Richtung des Zeigers.
fn edge_scroll(ui: &mut egui::Ui, strip: &Strip, pos: Option<Pos2>) {
    let Some(pos) = pos else {
        return;
    };
    let dx = if pos.x < strip.view.left() + EDGE_ZONE {
        EDGE_SPEED
    } else if pos.x > strip.view.right() - EDGE_ZONE {
        -EDGE_SPEED
    } else {
        return;
    };
    ui.scroll_with_delta(vec2(dx, 0.0));
}

/// Einfügelinie, Ziehbild, Zeiger und Tooltip.
fn paint(ui: &egui::Ui, state: &AppState, strip: &Strip, run: &DragRun, pos: Option<Pos2>) {
    let ctx = ui.ctx();
    let dark = ui.visuals().dark_mode;
    let p = theme::palette(dark);
    // Wer nichts ändert (eigene Lücke, Lücke im Gewählten), zeigt keine Linie und keinen Grund.
    let shown = match &run.verdict {
        Some(Err(MoveRefusal::NoChange | MoveRefusal::TargetInSelection)) | None => None,
        Some(v) => Some(v),
    };
    if let (Some(verdict), Some(g)) = (shown, run.gap)
        && let Some(&x) = strip.gaps.get(g)
    {
        let refused = verdict.is_err();
        let color = if refused {
            p.error
        } else {
            theme::accent(dark)
        };
        let line = Rect::from_min_max(
            pos2(x - 1.5, strip.row.top()),
            pos2(x + 1.5, strip.row.bottom()),
        );
        ui.painter().rect_filled(line, 1.5, color);
        let text = match verdict {
            Ok(()) => tr!("timeline-drop-here"),
            Err(r) => tr!("timeline-drop-refused", why = r.message(&state.document)),
        };
        // Für Screenreader: die Linie ist ein Ziel mit dem Text des Tooltips.
        let r = ui.interact(
            line.expand2(vec2(4.0, 0.0)),
            super::view::bar_id().with(("drop-line", strip.instance)),
            egui::Sense::hover(),
        );
        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Splitter, true, &text));
        let tip_id = super::view::bar_id().with(("drop-tip", strip.instance));
        egui::Tooltip::always_open(
            ctx.clone(),
            ui.layer_id(),
            tip_id,
            egui::PopupAnchor::Pointer,
        )
        .show(|ui| {
            let ink = if refused { p.error } else { p.text_secondary };
            ui.label(egui::RichText::new(text).color(ink));
        });
        ctx.set_cursor_icon(if refused {
            egui::CursorIcon::NotAllowed
        } else {
            egui::CursorIcon::Grabbing
        });
    } else {
        ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
    }
    if let Some(pos) = pos {
        ghost(ctx, strip, run, pos, dark);
    }
}

/// Das Ziehbild: die gezogenen Symbole, halbdurchsichtig, am Zeiger (höchstens drei übereinander).
fn ghost(ctx: &egui::Context, strip: &Strip, run: &DragRun, pos: Pos2, dark: bool) {
    let layer = egui::LayerId::new(
        egui::Order::Tooltip,
        super::view::bar_id().with(("ghost", strip.instance)),
    );
    let painter = ctx.layer_painter(layer);
    let p = theme::palette(dark);
    for (n, id) in run.drag.ids.iter().take(3).enumerate() {
        let Some(v) = strip.steps.iter().find(|v| v.id == *id) else {
            continue;
        };
        let offset = n as f32 * 5.0;
        let rect = Rect::from_center_size(
            pos2(pos.x + offset, pos.y + offset),
            vec2(super::view::STEP_SIZE, super::view::STEP_SIZE),
        );
        painter.rect_filled(
            rect,
            egui::CornerRadius::same(theme::RADIUS_SM),
            p.bg_active.gamma_multiply(0.5),
        );
        let mut ink = v.color.get(dark).gamma_multiply(0.6);
        if v.state == StepState::Inactive {
            ink = ink.gamma_multiply(theme::HISTORY_DIM_ALPHA);
        }
        let icon = rect.shrink(super::view::STEP_PAD);
        match &v.plugin {
            Some(_) => icons::paint_plugin_icon(&painter, icon, ink),
            None => icons::paint_feature_icon(&painter, icon, v.icon, ink),
        }
    }
}
