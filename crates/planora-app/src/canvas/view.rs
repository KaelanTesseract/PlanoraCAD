//! Die Zeichenfläche eines Plug-in-Arbeitsbereichs im Programm (Plug-ins Etappe 3, Task 12): setzt
//! die Bausteine der Tasks 6 bis 11 zusammen. Sie malt über das ganze Fenster (die schwebenden
//! Felder liegen darüber) und rechnet in der freien Fläche zwischen den Feldern: Hintergrund,
//! Gitter, Ebenen, Auswahl, Hervorhebung, Auswahlrahmen, das gezogene Netz, Fangmarke, Fadenkreuz,
//! Lineale; Koordinaten und Hinweis am Zeiger stehen in der Statuszeile
//! ([`super::tool::CanvasUi::status`]).
//!
//! Die Fläche ruft das Plug-in nie selbst auf: Eingaben landen in der `outbox`
//! ([`super::tool::frame_input`]), zugestellt wird nach dem Malen
//! ([`crate::plugin_canvas::deliver`]). Was sie zeigt, ist der Speicher dieses Tabs; nach einem
//! Wechsel zeigt sie bis zum nächsten `workspace-activated` den letzten Stand des Tabs.

use super::context_menu::{self, MenuOutcome};
use super::registry::{WsRef, name};
use super::store::CanvasStore;
use super::tool::{self, CanvasViewState};
use super::tooltip::RestState;
use super::xform::{self, CanvasXform};
use super::{mesh, paper, select, snap};
use crate::plugin_canvas::CanvasShared;
use crate::state::AppState;
use crate::theme;
use egui::{Color32, Event, Painter, Pos2, Rect, Sense, Stroke, StrokeKind, pos2, vec2};
use planora_plugin_api::draw::ColorRole;
use std::path::PathBuf;
use std::time::Instant;

/// Breite des senkrechten und Höhe des waagerechten Lineals.
const RULER_PX: f32 = 18.0;
/// Länge der großen und kleinen Striche des Lineals.
const TICK_MAJOR: f32 = 8.0;
const TICK_MINOR: f32 = 4.0;
/// Fläche, die beim Einpassen mindestens gezeigt wird, wenn alles in einem Punkt liegt (mm).
const MIN_FIT_MM: f64 = 5.0;
/// Höhe der Schrift im Lineal.
const RULER_FONT_PX: f32 = 10.0;

fn package_dir_id() -> egui::Id {
    egui::Id::unique("planora-canvas-package-dir")
}

/// Legt das Verzeichnis des Plug-in-Pakets ab, aus dem die Bilder der Fläche kommen (die App setzt
/// es in jedem Bild vor [`show_in`]).
pub fn set_package_dir(ctx: &egui::Context, dir: Option<PathBuf>) {
    ctx.data_mut(|d| match dir {
        Some(p) => {
            d.insert_temp(package_dir_id(), p);
        }
        None => d.remove::<PathBuf>(package_dir_id()),
    });
}

/// Die freie Fläche aus dem Layout der Shell dieses Bilds, sonst (ohne Shell, in Tests, und im
/// eigenen Fenster: die Felder liegen im Hauptfenster) die ganze Fläche `paint`.
fn work_rect(ctx: &egui::Context, paint: Rect) -> Rect {
    if ctx.viewport_id() != egui::ViewportId::ROOT {
        return paint;
    }
    crate::shell_panels::last_layout(ctx)
        .filter(|r| r.tool.is_some())
        .map_or(paint, |r| r.free)
        .intersect(paint)
}

/// Die Grenzen zum Einpassen: bei einem einzigen Punkt eine kleine Umgebung.
fn fit_bounds(mut b: [[f64; 2]; 2]) -> [[f64; 2]; 2] {
    if (b[1][0] - b[0][0]).abs() < 1e-9 && (b[1][1] - b[0][1]).abs() < 1e-9 {
        b = [
            [b[0][0] - MIN_FIT_MM, b[0][1] - MIN_FIT_MM],
            [b[1][0] + MIN_FIT_MM, b[1][1] + MIN_FIT_MM],
        ];
    }
    b
}

/// Gehört das Ereignis in diesem Bild der Fläche? Zeiger zählen, solange sie über ihr (nicht über
/// einem Feld oder Fenster) stehen oder ein Druck in ihr begann; Tasten nur, wenn die Fläche den
/// Tastaturfokus hat (Esc auch, wenn egui ihn in diesem Bild wegen Esc losgelassen hat).
fn belongs(
    ctx: &egui::Context,
    layer: egui::LayerId,
    e: &Event,
    pressed: bool,
    keys: (bool, bool),
) -> bool {
    let over = |p: &Pos2| pressed || ctx.layer_id_at(*p) == Some(layer);
    match e {
        Event::PointerMoved(p) => over(p),
        Event::PointerButton { pos, .. } => over(pos),
        Event::PointerGone => true,
        // Esc darf auch kommen, wenn egui den Fokus in diesem Bild wegen Esc gerade losgelassen hat.
        Event::Key {
            key: egui::Key::Escape,
            ..
        } => keys.0 || keys.1,
        Event::Key { .. } => keys.0,
        _ => false,
    }
}

/// Löst einen Pfad im Paket zu einer Textur auf.
pub(crate) fn image_of(
    ctx: &egui::Context,
    dir: Option<&PathBuf>,
    path: &str,
) -> Option<egui::TextureHandle> {
    let file = crate::plugin_tree::package_image(dir?, path)?;
    crate::plugin_tree::icon_texture(ctx, &file, 256)
}

/// Zeichnet und bedient die Fläche des Arbeitsbereichs `w` im Tab `tab`. `enabled = false` (alte
/// Version) lässt nur Ansehen zu: Zoom, Schwenken und Einpassen, keine Eingaben ans Plug-in.
pub fn show_in(
    ui: &mut egui::Ui,
    state: &mut AppState,
    shared: &CanvasShared,
    w: WsRef,
    tab: u64,
    enabled: bool,
) {
    let ctx = ui.ctx().clone();
    let dark = state.dark;
    let paint = ui.max_rect();
    let rect = work_rect(&ctx, paint);
    let id = ui.scope_id().with(("plugin-canvas", w));
    let response = ui.interact(paint, id, Sense::click_and_drag());
    // Die Fläche kann den Fokus haben, liest aber keinen Text: die Tasten der Belegung (auch
    // Strg+C/X/V für das Plug-in) gelten dann.
    crate::viewport::focus_is_not_typing(&ctx, response.id);
    if response.clicked() || response.drag_started() || response.secondary_clicked() {
        response.request_focus();
    }
    let km = crate::keymap::mouse::current(&ctx);
    let unit = planora_i18n::current_unit();
    let plugin = name(w).map(|(p, _)| p).unwrap_or_default();

    // Ansicht: Einpassen (erste Daten, `fit-view`, F6), Zoom und Schwenken.
    let (asked, bounds) =
        shared.with_store(tab, w, |s| (std::mem::take(&mut s.fit_pending), s.bounds()));
    let view = state.canvas_ui.views.entry(w).or_default();
    if asked {
        view.xform.fit_pending = true;
    }
    if view.xform.fit_pending
        && rect.width() > 10.0
        && rect.height() > 10.0
        && let Some(b) = bounds
    {
        view.xform.fit(rect, fit_bounds(b));
    }
    xform::input(ui, &response, rect, &km, &mut view.xform);

    // Eingaben: nur, was dieser Fläche gehört (sonst läse `collect_from` Esc aus allen Ereignissen
    // des Bilds und Zeiger über Feldern und Fenstern).
    let focus = response.has_focus();
    let dropped = view.had_focus && !focus && ctx.memory(|m| m.focused().is_none());
    view.had_focus = focus;
    if focus {
        crate::keymap::clipboard_keys::note_canvas_focus(&ctx);
    }
    let keys = (focus, dropped);
    let pressed = view.pressed;
    let layer = ui.layer_id();
    let mut events: Vec<Event> = if enabled {
        // Erst die Ereignisse holen: `layer_id_at` sperrt den Kontext, das darf nicht innerhalb von
        // `ctx.input` geschehen.
        let all = ctx.input(|i| i.events.clone());
        all.into_iter()
            .filter(|e| belongs(&ctx, layer, e, pressed, keys))
            .collect()
    } else {
        Vec::new()
    };
    // Ein offenes Kontextmenü schließt beim ersten Esc oder Primärdruck; dieses Ereignis gehört
    // dann nicht mehr der Fläche (keine Auswahländerung, kein `escape`, kein Rahmen).
    let menu_open = state
        .canvas_ui
        .views
        .get(&w)
        .is_some_and(|v| v.menu.is_some());
    if menu_open {
        let closes = |e: &Event| {
            matches!(
                e,
                Event::Key {
                    key: egui::Key::Escape,
                    pressed: true,
                    ..
                } | Event::PointerButton {
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    ..
                }
            )
        };
        let esc = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        if esc || events.iter().any(closes) {
            events.retain(|e| !closes(e));
            if let Some(v) = state.canvas_ui.views.get_mut(&w) {
                v.menu = None;
            }
        }
    }
    tool::frame_input(&mut state.canvas_ui, shared, tab, w, rect, &events);

    // Malen.
    let painter = ui.painter_at(paint);
    painter.rect_filled(paint, 0, theme::viewport_background(dark));
    let pointer = ctx.input(|i| i.pointer.latest_pos());
    let over = pointer.filter(|p| rect.contains(*p) && ctx.layer_id_at(*p) == Some(layer));
    refresh_hover(state, shared, (tab, w), rect, over);
    let dir = ctx.data(|d| d.get_temp::<PathBuf>(package_dir_id()));
    let canvas_ui = &mut state.canvas_ui;
    let view = canvas_ui.views.entry(w).or_default();
    let status = shared.with_store(tab, w, |store| {
        paint_store(&painter, view, store, rect, (dark, unit), over, |p| {
            image_of(&ctx, dir.as_ref(), p)
        })
    });
    if let Some(d) = view.cache.pending() {
        ctx.request_repaint_after(d);
    }
    // Statuszeile: Koordinaten und Hinweis des Plug-ins, solange der Zeiger über der Fläche steht.
    canvas_ui.status = status.map(|(at, _)| {
        let mut text = paper::coords_text(at, unit);
        if let Some(h) = shared.cursor_hint(&plugin) {
            text = format!("{text}   {h}");
        }
        text
    });
    // Das Kontextmenü des Plug-ins; ein laufendes Werkzeug oder gesperrte Eingaben schließen es.
    let tool = shared.with_store(tab, w, |s| s.tool);
    let tool::CanvasUi {
        views,
        chosen,
        lock,
        ..
    } = canvas_ui;
    let view = views.entry(w).or_default();
    if tool || !enabled {
        view.menu = None;
    }
    if let Some(menu) = &mut view.menu {
        menu.locked.clone_from(lock);
        let target = menu.target;
        match context_menu::show(ui, menu, &|k| menu.label(k)) {
            MenuOutcome::Open => {}
            MenuOutcome::Closed => view.menu = None,
            MenuOutcome::Chosen(command) => {
                chosen.push((w, command, target));
                view.menu = None;
            }
        }
    }
    show_tooltip(
        ui,
        shared,
        (tab, w),
        view,
        response.id,
        over,
        tool || !enabled,
    );
}

/// Das Element unter dem Zeiger in diesem Bild (Aufleuchten und Tooltip): ohne Zeiger frei auf
/// der Fläche (`over`) keines, sonst neu gerechnet, auch ohne Bewegung. Die Fläche sieht keine
/// Bewegung über einem Fenster, Menü oder Feld; geht das zu, läge sonst ein Element von vorher
/// „unter dem Zeiger“, und sein Tooltip erschiene fern von ihm (Handtest F5). Mit Werkzeug und
/// beim Ziehen leuchtet nichts auf (wie in [`super::tool`]).
fn refresh_hover(
    state: &mut AppState,
    shared: &CanvasShared,
    (tab, w): (u64, WsRef),
    rect: Rect,
    over: Option<Pos2>,
) {
    let view = state.canvas_ui.views.entry(w).or_default();
    let Some(p) = over else {
        view.hover = None;
        return;
    };
    shared.with_store(tab, w, |store| {
        if store.tool || view.drag.is_some() {
            view.hover = None;
            return;
        }
        if view.index.revision() != Some(store.revision) {
            view.index = super::index::SpatialIndex::build(store);
        }
        let px = f64::from(view.xform.px_per_mm);
        let tol = f64::from(crate::sketch_view::PICK_RADIUS_PX) / px;
        let at = view.xform.to_world(rect, p);
        view.hover = select::hit(store, &view.index, at, tol, px);
    });
}

/// Der Tooltip des Elements unter dem Zeiger (Vertrag 0.4 `tooltip`): erst nach
/// [`super::tooltip::TOOLTIP_REST`] Sekunden Ruhe, nie mit Werkzeug, Ziehen, Rahmen, offenem Menü oder
/// gedrückter Taste. Gezeichnet wird nur aus dem Speicher; fehlt die Antwort, wird sie vermerkt
/// und nach dem Malen geholt ([`crate::plugin_canvas::deliver`]), im Bild wartet nichts.
fn show_tooltip(
    ui: &egui::Ui,
    shared: &CanvasShared,
    (tab, w): (u64, WsRef),
    view: &mut CanvasViewState,
    widget: egui::Id,
    over: Option<egui::Pos2>,
    blocked: bool,
) {
    let ctx = ui.ctx();
    let allowed = !blocked
        && view.menu.is_none()
        && view.drag.is_none()
        && view.boxing.is_none()
        && view.context_ask.is_none()
        && !view.pressed;
    let id = view.hover.filter(|_| allowed);
    // Ein Druck und jede Änderung der Fläche blenden aus; danach wartet die Ruhe von vorn.
    let changed = view
        .rest
        .note_revision(shared.with_store(tab, w, |s| s.revision));
    let (now, pressed) = ctx.input(|i| (i.time, i.pointer.any_pressed()));
    let disturbed = pressed || changed;
    match view.rest.step(over, id, now, disturbed) {
        RestState::Idle => {}
        RestState::Waiting(left) => ctx.request_repaint_after_secs(left as f32),
        RestState::Ripe(id) => match shared.tooltip_peek(tab, w, id) {
            Some(Some(text)) => {
                egui::Tooltip::always_open(
                    ctx.clone(),
                    ui.layer_id(),
                    widget.with("tooltip"),
                    egui::PopupAnchor::Pointer,
                )
                .show(|ui| {
                    ui.set_max_width(ui.spacing().tooltip_width);
                    ui.add(egui::Label::new(text));
                });
            }
            Some(None) => {}
            None => {
                view.tooltip_ask = Some(id);
                ctx.request_repaint();
            }
        },
    }
}

/// Malt den Speicher in die Fläche; liefert den gefangenen Weltpunkt unter dem Zeiger `over`.
fn paint_store(
    painter: &Painter,
    view: &mut CanvasViewState,
    store: &mut CanvasStore,
    rect: Rect,
    (dark, unit): (bool, planora_i18n::DisplayUnit),
    over: Option<Pos2>,
    images: impl Fn(&str) -> Option<egui::TextureHandle>,
) -> Option<([f64; 2], planora_plugin_host::runtime::SnapKind)> {
    let clipped = painter.with_clip_rect(rect);
    let x = view.xform.clone();
    let colors = theme::sketch_colors(dark);
    if store.grid_mm.is_finite() && store.grid_mm > 0.0 {
        paper::paint_grid(
            &clipped,
            rect,
            &x,
            store.grid_mm,
            crate::canvas::role_color(ColorRole::Grid, dark),
        );
    }
    view.cache.set_dark(dark);
    view.cache.update(store, x.px_per_mm, Instant::now());
    mesh::paint(&clipped, &view.cache, store, &x, rect, &images);
    // Hervorhebung: erst das Element unter dem Zeiger, dann die Auswahl darüber.
    if let Some(h) = view.hover.filter(|h| !store.selection.contains(h)) {
        mesh::paint_overlay(
            &clipped,
            store,
            &[h],
            ColorRole::Highlight,
            (&x, rect),
            dark,
        );
    }
    let selected: Vec<u64> = store.selection.iter().copied().collect();
    if !selected.is_empty() {
        mesh::paint_overlay(
            &clipped,
            store,
            &selected,
            ColorRole::Selection,
            (&x, rect),
            dark,
        );
    }
    // Das Ziehen der Auswahl (Netz, Fangmarke).
    if let Some(p) = over.or_else(|| view.drag.is_some().then(|| rect.center())) {
        view.drag_frame(&clipped, store, rect, p);
    }
    // Der Auswahlrahmen.
    if let Some((start, now, _)) = view.boxing
        && start.distance(now) >= tool::BOX_MIN_PX
    {
        let r = Rect::from_two_pos(start, now);
        let crossing = select::box_mode(start, now) == select::BoxMode::Crossing;
        let stroke = Stroke::new(1.0, colors.selected);
        clipped.rect_filled(r, 0, colors.box_fill);
        if crossing {
            clipped.add(egui::Shape::dashed_line(
                &[
                    r.left_top(),
                    r.right_top(),
                    r.right_bottom(),
                    r.left_bottom(),
                    r.left_top(),
                ],
                stroke,
                6.0,
                4.0,
            ));
        } else {
            clipped.rect_stroke(r, 0, stroke, StrokeKind::Inside);
        }
    }
    // Fangmarke und Fadenkreuz am gefangenen Punkt unter dem Zeiger.
    let snapped = over.map(|p| {
        let raw = x.to_world(rect, p);
        snap::snap(raw, store, store.grid_mm, view.snap_tol_mm(), view.snap)
    });
    if let Some((at, kind)) = snapped
        && store.tool
        && view.drag.is_none()
    {
        let s = x.to_screen(rect, at);
        paper::paint_crosshair(&clipped, rect, s, colors.guide);
        snap::paint_mark(&clipped, s, kind, dark);
    }
    paint_rulers(painter, rect, &x, unit, dark, over);
    snapped
}

/// Lineale am oberen und linken Rand der Fläche, mit einer Marke an der Zeigerstelle.
fn paint_rulers(
    painter: &Painter,
    rect: Rect,
    x: &CanvasXform,
    unit: planora_i18n::DisplayUnit,
    dark: bool,
    over: Option<Pos2>,
) {
    if rect.width() < 4.0 * RULER_PX || rect.height() < 4.0 * RULER_PX {
        return;
    }
    let p = theme::palette(dark);
    let back = theme::viewport_background(dark).gamma_multiply(0.85);
    let ink = p.text_tertiary;
    let font = egui::FontId::proportional(RULER_FONT_PX);
    let top = Rect::from_min_size(rect.min, vec2(rect.width(), RULER_PX));
    let left = Rect::from_min_size(rect.min, vec2(RULER_PX, rect.height()));
    painter.rect_filled(top, 0, back);
    painter.rect_filled(left, 0, back);
    let stroke = Stroke::new(1.0, ink);
    let clip = painter.with_clip_rect(rect);
    for (px, label) in paper::ruler_ticks(x, rect, unit) {
        if px < rect.left() + RULER_PX {
            continue;
        }
        let len = if label.is_some() {
            TICK_MAJOR
        } else {
            TICK_MINOR
        };
        clip.line_segment(
            [pos2(px, top.bottom() - len), pos2(px, top.bottom())],
            stroke,
        );
        if let Some(t) = label {
            clip.text(
                pos2(px + 2.0, top.top() + 1.0),
                egui::Align2::LEFT_TOP,
                t,
                font.clone(),
                ink,
            );
        }
    }
    for (py, label) in paper::ruler_ticks_vertical(x, rect, unit) {
        if py < rect.top() + RULER_PX {
            continue;
        }
        let len = if label.is_some() {
            TICK_MAJOR
        } else {
            TICK_MINOR
        };
        clip.line_segment(
            [pos2(left.right() - len, py), pos2(left.right(), py)],
            stroke,
        );
        if let Some(t) = label {
            // Senkrecht gestellt: die Schrift läuft von unten nach oben neben dem Strich.
            let galley = clip.layout_no_wrap(t, font.clone(), ink);
            let at = pos2(left.left() + 1.0, py - 2.0);
            clip.add(
                egui::epaint::TextShape::new(at, galley, ink)
                    .with_angle_and_anchor(-std::f32::consts::FRAC_PI_2, egui::Align2::LEFT_BOTTOM),
            );
        }
    }
    // Marke am Zeiger.
    if let Some(m) = over {
        let c: Color32 = theme::sketch_colors(dark).snap;
        clip.line_segment(
            [pos2(m.x, top.top()), pos2(m.x, top.bottom())],
            Stroke::new(1.0, c),
        );
        clip.line_segment(
            [pos2(left.left(), m.y), pos2(left.right(), m.y)],
            Stroke::new(1.0, c),
        );
    }
}
