//! Maßfelder am Zeiger beim Zeichnen (wie Fusion): Die Felder der aktuellen Stufe folgen dem Zeiger,
//! nehmen keine Mausereignisse an, und das aktive hat die Tastatur, solange kein anderes Eingabefeld
//! sie hat. Die Felder der Anordnung stehen fest; ein Klick in eines gibt ihm die Tastatur. Bis zum ersten Zeichen zeigen sie den aktuellen Wert gerundet; Getipptes sperrt
//! ([`SketchSession::type_field`]), Tab wechselt das Feld, Eingabe setzt den Punkt, Esc bricht ab.

use crate::formula_field::FormulaField;
use crate::sketch_input::FieldKind;
use crate::sketch_state::SketchSession;
use crate::sketch_view::{format_number, parse_number, pointer_radius};
use crate::state::AppState;
use crate::{theme, viewport};
use egui::{Event, ImeEvent, Key, Modifiers, Order, Pos2, Rect, Vec2, pos2};
use planora_feature::SketchFeature;

/// Abstand des ersten Felds vom Zeiger, je Richtung.
const POINTER_GAP: f32 = 24.0;
/// Abstand der Felder untereinander.
const ROW_STEP: f32 = 30.0;
/// Breite des Textes im Feld.
const FIELD_WIDTH: f32 = 72.0;
/// Breite eines Felds samt Name, solange es noch nicht gemessen ist.
const ROW_WIDTH_GUESS: f32 = 200.0;

/// Stellen, die jedes gültige Rho im Bereich halten (die Grenzen liegen bei 0,000001 und 0,999999).
const RHO_MAX_DECIMALS: usize = 6;

fn kind_index(kind: FieldKind) -> usize {
    kind as usize
}

/// Die Rechtecke der Eingabefelder der laufenden Eingabe aus dem letzten Bild.
pub(crate) fn field_rects(ctx: &egui::Context, se: &SketchSession) -> Vec<egui::Rect> {
    se.input
        .fields
        .iter()
        .filter_map(|f| ctx.memory(|m| m.area_rect(area_id(f.kind))))
        .collect()
}

fn area_id(kind: FieldKind) -> egui::Id {
    egui::Id::unique("planora-draw-field-area").with(kind_index(kind))
}

/// Unter diesem Schlüssel steht die Kennung des Textfelds, sobald es einmal gezeichnet wurde.
fn widget_id_key(kind: FieldKind) -> egui::Id {
    egui::Id::unique("planora-draw-field-widget").with(kind_index(kind))
}

fn widget_id(ctx: &egui::Context, kind: FieldKind) -> Option<egui::Id> {
    ctx.data(|d| d.get_temp(widget_id_key(kind)))
}

/// Linke obere Ecke des Felds `row` von `rows` für den Zeiger `anchor`: rechts unterhalb des
/// Zeigers, am Rand nach links beziehungsweise oben geklappt. Läge der Block der Felder über
/// einer schwebenden Leiste aus `avoid`, wechselt er die Seite des Zeigers, wenn er dort frei ist.
pub fn field_pos(
    rect: Rect,
    anchor: Pos2,
    width: f32,
    row: usize,
    rows: usize,
    avoid: &[Rect],
) -> Pos2 {
    let right = anchor.x + POINTER_GAP;
    let left = anchor.x - POINTER_GAP - width;
    let block = rows as f32 * ROW_STEP;
    let top = if anchor.y + POINTER_GAP + block > rect.bottom() {
        anchor.y - POINTER_GAP - block
    } else {
        anchor.y + POINTER_GAP
    };
    let covers = |x: f32| {
        let r = Rect::from_min_size(pos2(x, top), egui::vec2(width, block));
        avoid.iter().any(|a| a.intersects(r))
    };
    let mut x = if right + width > rect.right() {
        left
    } else {
        right
    };
    let other = if x == right { left } else { right };
    let other_fits = other >= rect.left() && other + width <= rect.right();
    if covers(x) && other_fits && !covers(other) {
        x = other;
    }
    pos2(x, top + row as f32 * ROW_STEP)
}

/// Linke obere Ecke des Felds `row` von `rows` am festen Platz der Anordnung: vom Anker `anchor`
/// aus in die Bildschirmrichtung `away` (je Achse nur das Vorzeichen), in `rect` gehalten. Nach
/// links stehen die Felder bündig mit der geschätzten Breite, damit eine längere Zeile (etwa mit
/// Fehler) die anderen nicht verschiebt. Die Lage hängt nur vom Anker ab, nie von der Vorschau.
pub fn pattern_field_pos(
    rect: Rect,
    anchor: Pos2,
    away: Vec2,
    width: f32,
    row: usize,
    rows: usize,
) -> Pos2 {
    let x = if away.x < 0.0 {
        anchor.x - POINTER_GAP - ROW_WIDTH_GUESS
    } else {
        anchor.x + POINTER_GAP
    };
    let block = rows as f32 * ROW_STEP;
    let top = if away.y < 0.0 {
        anchor.y - POINTER_GAP - block
    } else {
        anchor.y + POINTER_GAP
    };
    let x = x.min(rect.right() - width).max(rect.left());
    let top = top.min(rect.bottom() - block).max(rect.top());
    pos2(x, top + row as f32 * ROW_STEP)
}

/// Steht `p` auf einem der Felder, die gerade zu sehen sind (Lage aus dem letzten Bild)? Ein Klick
/// dort gehört dem Feld, nicht der Zeichnung: Er wählt etwa kein Exemplar einer Anordnung ab.
pub fn over_field(ctx: &egui::Context, se: &SketchSession, p: Pos2) -> bool {
    se.input.fields.iter().any(|f| {
        ctx.memory(|m| m.area_rect(area_id(f.kind)))
            .is_some_and(|r| r.contains(p))
    })
}

/// Der aktuelle Wert gerundet, wie ihn das Feld vor dem ersten Zeichen zeigt: Länge wie
/// [`planora_i18n::fmt_len`] ohne Einheit, Winkel mit einer Stelle, die Seitenzahl ganz.
pub fn suggestion(se: &SketchSession, sf: &SketchFeature, kind: FieldKind) -> String {
    match se.field_value(&sf.sketch, kind) {
        Some(v)
            if matches!(
                kind,
                FieldKind::Sides
                    | FieldKind::PatternCount1
                    | FieldKind::PatternCount2
                    | FieldKind::PatternCount
            ) =>
        {
            format!("{v:.0}")
        }
        Some(v)
            if matches!(
                kind,
                FieldKind::Angle
                    | FieldKind::Sweep
                    | FieldKind::MoveAngle
                    | FieldKind::MoveAngleX
                    | FieldKind::MoveAngleY
                    | FieldKind::PatternAngle
            ) =>
        {
            format_number(v.to_degrees(), 1)
        }
        // Faktor und Rho haben keine Einheit: Zoll darf sie nicht umrechnen.
        Some(v) if matches!(kind, FieldKind::ScaleFactor | FieldKind::PatternStart) => {
            format_factor(v)
        }
        Some(v) if kind == FieldKind::Rho => format_rho(v),
        Some(v) => planora_i18n::fmt_len_num(v),
        None => String::new(),
    }
}

/// Eine Zahl ohne Einheit (Maßstab, Startpunkt, Anzahl), ohne überflüssige Nullen.
pub(crate) fn format_factor(v: f64) -> String {
    trimmed_number(v, 4)
}

/// Rho als Zahl ohne Einheit, mit so vielen Stellen, dass das Feld den gezeigten Wert auch annimmt:
/// 0,00004 zeigte mit vier Stellen „0“ und 0,99999 „1“, beide außerhalb des Bereichs.
pub(crate) fn format_rho(v: f64) -> String {
    (4..=RHO_MAX_DECIMALS)
        .map(|decimals| trimmed_number(v, decimals))
        .find(|text| parse_number(text).is_some_and(planora_sketch::conic_rho_ok))
        .unwrap_or_else(|| trimmed_number(v, RHO_MAX_DECIMALS))
}

/// `v` mit `decimals` Nachkommastellen, ohne überflüssige Nullen.
fn trimmed_number(v: f64, decimals: usize) -> String {
    let text = format_number(v, decimals);
    if text.contains(['.', ',']) {
        text.trim_end_matches('0')
            .trim_end_matches(['.', ','])
            .to_string()
    } else {
        text
    }
}

/// Darf das aktive Feld die Tastatur nehmen? Beim Erscheinen der Felder, außer ein anderes
/// Eingabefeld hat sie; danach, wenn sie niemand hat. Wer später mit Absicht auf eine Fläche
/// wechselt, die nur den Fokus annimmt (Statuszeile, Zeichenfläche), behält ihn dort.
fn may_take_keyboard(ctx: &egui::Context, appeared: bool) -> bool {
    viewport::draw_field_has_keyboard(ctx)
        || ctx.memory(|m| m.focused()).is_none()
        || (appeared && !viewport::keyboard_taken(ctx))
}

/// Bringt das Ereignis Text ins Feld? Das erste ersetzt den Vorschlag. Eine Eingabehilfe (IME)
/// liefert statt `Text` ihre Vorschau und das Ergebnis.
fn starts_typing(event: &Event) -> bool {
    match event {
        Event::Text(_) | Event::Paste(_) => true,
        Event::Ime(ImeEvent::Preedit { text, .. } | ImeEvent::Commit(text)) => !text.is_empty(),
        _ => false,
    }
}

/// Zeigt die Felder der aktuellen Stufe und verarbeitet ihre Eingaben. Der Zeiger `pointer` setzt
/// die Lage; ohne ihn bleiben die Felder, wo sie zuletzt standen. `true`: Sperren oder Stufe haben
/// sich geändert, der aufgelöste Zeiger dieses Bilds ist überholt.
pub fn show(ui: &mut egui::Ui, rect: Rect, state: &mut AppState, pointer: Option<Pos2>) -> bool {
    let ctx = ui.ctx().clone();
    let radius = pointer.map_or(0.0, |p| pointer_radius(state, rect, p));
    // Die Anordnung hat einen festen Platz für ihre Felder (wie Fusions Dialog), alle anderen
    // Befehle folgen dem Zeiger.
    let fixed = crate::sketch_view::pattern_field_place(state, rect);
    let Some((se, sk)) = state.session_sketch_mut() else {
        return false;
    };
    se.sync_input(sk);
    if se.input.fields.is_empty() {
        // Sonst sperrte das verschwundene Feld die Kürzel noch ein Bild länger.
        if viewport::draw_field_has_keyboard(&ctx) {
            ctx.memory_mut(|m| {
                if let Some(id) = m.focused() {
                    m.surrender_focus(id);
                }
            });
        }
        return false;
    }
    let scope = state.document.param_scope();
    let Some((se, sf)) = state.session_draft_mut() else {
        return false;
    };

    if viewport::draw_field_has_keyboard(&ctx) {
        // Im Bild nach einer Fokusanforderung gilt die Fokussperre noch nicht: egui hat aus Tab oder
        // einer Pfeiltaste dann schon eine Richtung gemacht und gäbe den Fokus an das nächste
        // Bedienelement weiter (`consume_key` macht das nicht mehr rückgängig).
        ctx.memory_mut(|m| m.move_focus(egui::FocusDirection::None));
        let back = ctx.input_mut(|i| i.consume_key(Modifiers::SHIFT, Key::Tab));
        if back || ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Tab)) {
            se.next_field(back);
            // Vor dem Zeichnen: Ein Zeichen im selben Bild gehört schon dem neuen Feld.
            if let Some(id) = widget_id(&ctx, se.input.fields[se.input.active].kind) {
                ctx.memory_mut(|m| m.request_focus(id));
            }
        }
    }

    let anchor_key = egui::Id::unique("planora-draw-field-anchor");
    let anchor = pointer
        .or_else(|| ctx.data(|d| d.get_temp(anchor_key)))
        .unwrap_or(rect.center());
    ctx.data_mut(|d| d.insert_temp(anchor_key, anchor));

    let frame_key = egui::Id::unique("planora-draw-field-frame");
    let frame = ctx.cumulative_frame_nr();
    let appeared = ctx
        .data(|d| d.get_temp::<u64>(frame_key))
        .is_none_or(|last| last + 1 < frame);
    ctx.data_mut(|d| d.insert_temp(frame_key, frame));

    let place = Place {
        rect,
        anchor,
        fixed,
        avoid: crate::shell_panels::side_rects(&ctx),
    };
    let first = draw_rows(&ctx, se, sf, &scope, place, &[]);
    let (enter, esc, typed) = (first.enter, first.esc, first.typed);
    let drawn = first.drawn;
    // Offene Liste der Arten: Eingabe und Esc gehören ihr, nicht der Form.
    let flyout = crate::sketch_panel::flyout_open(&ctx);
    if enter && !flyout && se.runs_transform() {
        // Fehler stehen in der Meldung der Sitzung und im Feld.
        let _ = se.confirm_transform(sf);
    } else if enter && !flyout && se.runs_pattern() {
        let _ = se.confirm_pattern(sf);
    } else if enter && !flyout {
        // Fehler stehen in der Meldung der Sitzung und im Feld.
        let _ = se.commit_at_cursor(sf, radius, &scope);
    }
    if esc && !flyout {
        se.cancel(&mut sf.sketch);
        return true;
    }
    se.sync_input(&sf.sketch);
    // Hat die Eingabe die Stufe gewechselt (etwa Länge/Winkel → Seitenzahl), stehen die Felder der
    // neuen Stufe schon in diesem Bild: Nur so gibt es das Feld, das gleich den Fokus bekommt, im
    // Bild (Handtest 11a, Fund 7a). Die Felder nehmen dabei keine Eingabe an, sie haben keinen Fokus.
    if se
        .input
        .fields
        .iter()
        .any(|f| !drawn.iter().any(|(k, _)| *k == f.kind))
    {
        let done: Vec<FieldKind> = drawn.iter().map(|(k, _)| *k).collect();
        draw_rows(&ctx, se, sf, &scope, place, &done);
    }
    // Nach dem Bearbeiten: Eingabe und ein Klick neben das Feld nehmen ihm den Fokus. Das nächste
    // Bild soll trotzdem wieder hier tippen; ein anderes Eingabefeld behält seinen. Nur wenn er
    // fehlt: Eine neue Anforderung löschte die Fokussperre, und Tab spränge aus dem Feld.
    if may_take_keyboard(&ctx, appeared)
        && let Some(field) = se.input.fields.get(se.input.active)
        && let Some(id) = widget_id(&ctx, field.kind)
        && !ctx.memory(|m| m.has_focus(id))
    {
        ctx.memory_mut(|m| m.request_focus(id));
    }
    keep_focus_on_drawn(&ctx);
    typed || enter
}

/// Wohin die Felder dieses Bilds kommen: an den Zeiger `anchor` oder an den festen Platz `fixed`
/// der Anordnung, beides in `rect`.
#[derive(Clone, Copy)]
struct Place {
    rect: Rect,
    anchor: Pos2,
    fixed: Option<(Pos2, Vec2)>,
    /// Schwebende Leisten, denen die Felder am Zeiger ausweichen.
    avoid: [Option<Rect>; 3],
}

/// Was die Felder eines Durchgangs gemeldet haben.
struct Rows {
    enter: bool,
    esc: bool,
    typed: bool,
    /// Die gezeichneten Felder mit der Kennung ihres Textfelds.
    drawn: Vec<(FieldKind, egui::Id)>,
}

/// Grundregel für den Fokus (Handtest 11a, Fund 7a), sofort nach den Feldern: Ein Feld am Zeiger,
/// das in diesem Bild nicht gezeichnet wurde, darf ihn nicht halten. Sonst zeigte der
/// Barrierefreiheitsbaum (accesskit) auf einen Knoten, den es im Bild nicht gibt, und bräche ab.
/// Für alle anderen Widgets gilt dieselbe Regel am Bildende ([`viewport::remember_keyboard_focus`]);
/// hier greift sie schon, weil die Felder ihre Lage im selben Bild ändern.
fn keep_focus_on_drawn(ctx: &egui::Context) {
    if let Some(id) = ctx.memory(|m| m.focused())
        && viewport::draw_field_has_keyboard(ctx)
        && !viewport::drawn_this_frame(ctx, id)
    {
        ctx.memory_mut(|m| m.surrender_focus(id));
    }
}

/// Zeichnet die Felder der laufenden Stufe außer denen in `skip` und verarbeitet ihre Eingaben.
fn draw_rows(
    ctx: &egui::Context,
    se: &mut SketchSession,
    sf: &mut SketchFeature,
    scope: &planora_feature::ParamScope,
    place: Place,
    skip: &[FieldKind],
) -> Rows {
    let Place {
        rect,
        anchor,
        fixed,
        avoid,
    } = place;
    let avoid: Vec<Rect> = avoid.into_iter().flatten().collect();
    let mut drawn = Vec::new();
    se.input.follow_unit(scope);
    let rows = se.input.fields.len();
    let (mut enter, mut esc, mut typed) = (false, false, false);
    for i in 0..rows {
        let (kind, touched) = (se.input.fields[i].kind, se.input.fields[i].touched);
        if skip.contains(&kind) {
            continue;
        }
        let error = se.input.fields[i].error.clone().or_else(|| {
            se.kind_grip
                .over
                .filter(|(f, _)| *f == kind)
                .map(|(_, why)| why.message())
        });
        let has_keys = widget_id(ctx, kind).is_some_and(|id| ctx.memory(|m| m.has_focus(id)));
        let mut text = if touched {
            se.input.fields[i].text.clone()
        } else {
            suggestion(se, sf, kind)
        };
        // Das erste Zeichen ersetzt den Vorschlag, die Rücktaste davor leert das Feld.
        let (replace, wipe) = ctx.input(|input| {
            (
                input.events.iter().any(starts_typing),
                input.key_pressed(Key::Backspace) || input.key_pressed(Key::Delete),
            )
        });
        let wipe = wipe && has_keys && !touched;
        if wipe || (replace && has_keys && !touched) {
            text.clear();
        }
        let width = ctx
            .memory(|m| m.area_rect(area_id(kind)))
            .map_or(ROW_WIDTH_GUESS, |r| r.width());
        let response = egui::Area::new(area_id(kind))
            .fixed_pos(match fixed {
                Some((at, away)) => pattern_field_pos(rect, at, away, width, i, rows),
                None => field_pos(rect, anchor, width, i, rows, &avoid),
            })
            .order(Order::Foreground)
            // Am Zeiger nehmen die Felder keine Maus an (sie liefen ihr sonst in den Weg); am
            // festen Platz der Anordnung setzt ein Klick in ein Feld dort den Fokus (wie Fusion).
            .interactable(fixed.is_some())
            .show(ctx, |ui| {
                let p = theme::palette(ui.visuals().dark_mode);
                egui::Frame::new()
                    .fill(p.bg_panel)
                    .corner_radius(3.0)
                    .inner_margin(1.0)
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(kind.label());
                            let outcome = FormulaField::new(
                                ("planora-draw-field", kind_index(kind)),
                                &mut text,
                                kind.unit(),
                            )
                            .lock_focus(true)
                            .error_below(false)
                            .width(FIELD_WIDTH)
                            .label(kind.label())
                            .show(ui, scope);
                            if let Some(e) = &error {
                                ui.colored_label(p.error, e);
                            }
                            outcome.response
                        })
                        .inner
                    })
                    .inner
            })
            .inner;
        viewport::set_draw_field(ctx, response.id);
        ctx.data_mut(|d| d.insert_temp(widget_id_key(kind), response.id));
        drawn.push((kind, response.id));
        // Ein Klick hat diesem Feld die Tastatur gegeben: Es ist jetzt das aktive (Tab geht von
        // hier weiter, und unten holt sich das alte den Fokus nicht zurück).
        if response.has_focus() {
            se.input.active = i;
        }
        if response.changed() || wipe {
            se.type_field(i, &text, scope);
            typed = true;
        }
        if response.lost_focus() {
            enter |= ctx.input(|input| input.key_pressed(Key::Enter));
            esc |= ctx.input(|input| input.key_pressed(Key::Escape));
        }
    }

    Rows {
        enter,
        esc,
        typed,
        drawn,
    }
}
