//! Navigationsleiste (TP 8 E2, Spec §5.3): unten mittig im freien Rechteck der Ansicht, wie in
//! Fusion. Reihenfolge: Orbit ▸ (frei, eingeschränkt), Blick auf, Schwenken, Zoom ▸ (Zoom,
//! Fenster-Zoom), Einpassen, Anzeigeeinstellungen ▸ (Darstellungsstil ▸, Kamera ▸,
//! Objektsichtbarkeit ▸ aus TP 7 E3). Jeder Knopf und jeder Eintrag führt denselben Ansichtsbefehl
//! aus wie seine Aktion ([`Action::view_command`]). Zuletzt Ansichtsfenster ▸ (Einzelansicht,
//! Mehrere Ansichten, Ansichten synchronisieren, Ansichten zurücksetzen; Task 21).
//!
//! Die Leiste schwebt über der Ansicht, ohne das freie Rechteck zu verschieben; Klicks auf ihr
//! erreichen die Ansicht nicht (eigenes Feld mit Zeigerschutz wie die übrigen Felder).

use crate::icons::{self, HandIcon, Icon, IconSource};
use crate::keymap::{self, Action, Keymap};
use crate::nav_tool::{NavTool, OrbitKind};
use crate::object_visibility::{ObjectKind, ObjectVisibility};
use crate::state::AppState;
use crate::{commands, theme};
use egui::{Rect, Sense, pos2, vec2};
use planora_feature::CameraMode;
use planora_i18n::tr;
use planora_render::VisualStyle;

/// Kantenlänge eines Symbolknopfs.
const BUTTON: f32 = 28.0;
/// Breite des Pfeils am Knopf einer Gruppe mit Aufklappliste.
const ARROW_W: f32 = 12.0;
/// Abstand zwischen den Gruppen.
const GAP: f32 = 4.0;
/// Innenabstand der Leiste.
const PAD: f32 = 6.0;
/// Abstand der Leiste zur Unterkante des freien Rechtecks.
pub const MARGIN: f32 = 12.0;

/// Die Knöpfe der Leiste (auch für Tests: [`button_rect`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NavButton {
    /// Orbit mit der gewählten Art.
    Orbit,
    /// Pfeil am Orbit: die Liste Orbit frei / eingeschränkt.
    OrbitMenu,
    /// Blick auf.
    LookAt,
    /// Schwenken.
    Pan,
    /// Zoom mit der gewählten Art.
    Zoom,
    /// Pfeil am Zoom: die Liste Zoom / Fenster-Zoom.
    ZoomMenu,
    /// Einpassen.
    Fit,
    /// Anzeigeeinstellungen: Darstellungsstil und Kamera.
    Display,
    /// Ansichtsfenster: Einzelansicht, Mehrere Ansichten, Synchronisieren, Zurücksetzen.
    Viewports,
}

/// Breite der ganzen Leiste.
fn bar_width() -> f32 {
    // Orbit und Zoom mit Pfeil, Anzeigeeinstellungen und Ansichtsfenster mit Pfeil, dazu Blick
    // auf, Schwenken, Einpassen.
    let groups = [
        BUTTON + ARROW_W,
        BUTTON,
        BUTTON,
        BUTTON + ARROW_W,
        BUTTON,
        BUTTON + ARROW_W,
        BUTTON + ARROW_W,
    ];
    groups.iter().sum::<f32>() + GAP * (groups.len() - 1) as f32 + 2.0 * PAD
}

/// Größe der Leiste.
pub fn bar_size() -> egui::Vec2 {
    vec2(bar_width(), BUTTON + 2.0 * PAD)
}

/// Lage der Leiste der Größe `size`: waagerecht in der Mitte des freien Rechtecks `free`, mit
/// [`MARGIN`] über dessen Unterkante. Die Leiste schwebt; `free` bleibt, wie es ist.
pub fn bar_rect(free: Rect, size: egui::Vec2) -> Rect {
    Rect::from_min_size(
        pos2(
            free.center().x - size.x / 2.0,
            free.bottom() - MARGIN - size.y,
        ),
        size,
    )
}

fn id() -> egui::Id {
    egui::Id::unique("planora-nav-bar")
}

fn rects_key() -> egui::Id {
    id().with("rects")
}

/// Lage des Knopfs `button` im letzten Bild (für Tests); `None`, solange die Leiste nicht stand.
#[doc(hidden)]
pub fn button_rect(ctx: &egui::Context, button: NavButton) -> Option<Rect> {
    ctx.data(|d| d.get_temp::<Vec<(NavButton, Rect)>>(rects_key()))
        .and_then(|v| v.into_iter().find(|(b, _)| *b == button).map(|(_, r)| r))
}

/// Führt die Ansichtsaktion `action` im aktiven Fenster aus: dieselbe Funktion wie Taste und
/// Menü ([`Action::view_command`]).
fn run(state: &mut AppState, action: Action) {
    if let Some(cmd) = action.view_command() {
        commands::timed(&crate::diag::in_english(|| action.label()), || {
            cmd.run(state)
        });
    }
}

fn orbit_action(kind: OrbitKind) -> Action {
    match kind {
        OrbitKind::Free => Action::ViewOrbitFree,
        OrbitKind::Constrained => Action::ViewOrbitConstrained,
    }
}

fn orbit_icon(kind: OrbitKind) -> HandIcon {
    match kind {
        OrbitKind::Free => HandIcon::NavOrbit,
        OrbitKind::Constrained => HandIcon::NavOrbitConstrained,
    }
}

fn zoom_action(window: bool) -> Action {
    if window {
        Action::ViewWindowZoom
    } else {
        Action::ViewZoomTool
    }
}

fn zoom_icon(window: bool) -> HandIcon {
    if window {
        HandIcon::NavWindowZoom
    } else {
        HandIcon::NavZoom
    }
}

/// Hinweistext „Name (Taste)“.
fn hint(km: &Keymap, action: Action, text: &str) -> String {
    keymap::with_hint(km, action, text)
}

/// Auswahlzeile einer Liste (Darstellungsstil, Kamera): gewählt mit Haken, rechts die Taste (leer:
/// keine). Gemeinsam für Leiste und Menü „Ansicht“.
pub(crate) fn choice_entry(
    ui: &mut egui::Ui,
    selected: bool,
    label: &str,
    keys: &str,
) -> egui::Response {
    let mut button = egui::Button::selectable(selected, label.to_owned());
    if !keys.is_empty() {
        button = button.shortcut_text(egui::RichText::new(keys).font(theme::kbd_font()));
    }
    theme::entry(ui, true, button)
}

/// Die Liste der „Objektsichtbarkeit“ in Fusions Reihenfolge: „Alle Arbeitselemente“ (an, wenn
/// alle an sind), Trenner, dann die Einträge mit Haken. Gibt die Aktion des gewählten zurück.
pub fn object_visibility_entries(
    ui: &mut egui::Ui,
    km: &Keymap,
    current: ObjectVisibility,
) -> Option<Action> {
    let mut chosen = None;
    let all = Action::ObjectVisibilityAll;
    let keys = keymap::shortcut_hint(km, all);
    // Ein- und Ausschalter wie in Fusion mit Kästchen und Haken, nicht als Auswahl einer Liste.
    if crate::app::check_entry(ui, current.all_on(), &tr!("object-visibility-all"), keys) {
        chosen = Some(all);
        ui.close();
    }
    ui.separator();
    for kind in ObjectKind::ALL {
        let action = kind.action();
        let keys = keymap::shortcut_hint(km, action);
        if crate::app::check_entry(ui, current.get(kind), &kind.label(), keys) {
            chosen = Some(action);
            ui.close();
        }
    }
    chosen
}

/// Die Liste der Darstellungsstile mit dem aktuellen des aktiven Fensters. Gibt den gewählten
/// Eintrag zurück.
pub(crate) fn style_entries(
    ui: &mut egui::Ui,
    km: &Keymap,
    current: VisualStyle,
) -> Option<Action> {
    let mut chosen = None;
    for style in VisualStyle::ALL {
        let action = style_action(style);
        let keys = keymap::shortcut_hint(km, action);
        if choice_entry(ui, current == style, &style.label(), &keys).clicked() {
            chosen = Some(action);
            ui.close();
        }
    }
    chosen
}

/// Die Liste der Kameraarten mit der aktuellen des aktiven Fensters.
pub(crate) fn camera_entries(
    ui: &mut egui::Ui,
    km: &Keymap,
    current: CameraMode,
) -> Option<Action> {
    let mut chosen = None;
    for (mode, action, label) in [
        (
            CameraMode::Orthographic,
            Action::CameraOrthographic,
            tr!("camera-orthographic"),
        ),
        (
            CameraMode::Perspective,
            Action::CameraPerspective,
            tr!("camera-perspective"),
        ),
        (
            CameraMode::PerspectiveOrthoFaces,
            Action::CameraPerspectiveOrthoFaces,
            tr!("camera-perspective-ortho-faces"),
        ),
    ] {
        let keys = keymap::shortcut_hint(km, action);
        if choice_entry(ui, current == mode, &label, &keys).clicked() {
            chosen = Some(action);
            ui.close();
        }
    }
    chosen
}

/// Die Liste „Ansichtsfenster“ (Spec §5.8, wie Fusion „Viewports“): Einzelansicht und Mehrere
/// Ansichten (gewählt ist die aktuelle Zahl der Fenster), Ansichten synchronisieren (Haken) und
/// Ansichten zurücksetzen. Gemeinsam für Leiste und Menü „Ansicht“. Gibt die Aktion des
/// gewählten Eintrags zurück; die schon gewählte Fensterzahl löst nichts aus.
pub(crate) fn viewport_entries(
    ui: &mut egui::Ui,
    km: &Keymap,
    panes: &crate::view_panes::ViewPanes,
) -> Option<Action> {
    let multiple = panes.panes().len() > 1;
    let toggle = keymap::shortcut_hint(km, Action::ViewMultiToggle);
    let mut chosen = None;
    for (selected, action, label, keys) in [
        (!multiple, None, tr!("viewports-single"), toggle.clone()),
        (multiple, None, tr!("viewports-multiple"), toggle),
        (
            panes.synchronized,
            Some(Action::ViewSync),
            tr!("viewports-sync"),
            keymap::shortcut_hint(km, Action::ViewSync),
        ),
        (
            false,
            Some(Action::ViewReset),
            tr!("viewports-reset"),
            keymap::shortcut_hint(km, Action::ViewReset),
        ),
    ] {
        if choice_entry(ui, selected, &label, &keys).clicked() {
            // Einzelansicht/Mehrere Ansichten: nur umschalten, wenn noch nicht gewählt.
            chosen = action.or((!selected).then_some(Action::ViewMultiToggle));
            ui.close();
        }
    }
    chosen
}

/// Die Aktion zum Stil (Umkehrung von [`Action::view_command`]).
fn style_action(style: VisualStyle) -> Action {
    match style {
        VisualStyle::Shaded => Action::StyleShaded,
        VisualStyle::ShadedHiddenEdges => Action::StyleShadedHidden,
        VisualStyle::ShadedVisibleEdges => Action::StyleShadedVisible,
        VisualStyle::Wireframe => Action::StyleWireframe,
        VisualStyle::WireframeHiddenEdges => Action::StyleWireframeHidden,
        VisualStyle::WireframeVisibleEdges => Action::StyleWireframeVisible,
    }
}

/// Ein Eintrag mit Symbol, Name und Taste in einer Aufklappliste.
fn tool_entry(
    ui: &mut egui::Ui,
    km: &Keymap,
    action: Action,
    icon: IconSource,
    label: &str,
) -> bool {
    let keys = keymap::shortcut_hint(km, action);
    let clicked = icons::source_entry_keys(ui, icon, label, &keys, true).clicked();
    if clicked {
        ui.close();
    }
    clicked
}

/// Ein Knopf der Leiste in `rect`: `source` links (oder füllend), mit `caret` ein kleiner Pfeil
/// rechts (öffnet eine Liste); `active`: das Werkzeug läuft (gedrückt dargestellt).
fn icon_button(
    ui: &mut egui::Ui,
    rect: Rect,
    key: &str,
    source: Option<IconSource>,
    caret: bool,
    active: bool,
    tip: &str,
) -> egui::Response {
    let response = ui.interact(rect, id().with(key), Sense::click());
    let dark = ui.visuals().dark_mode;
    let p = theme::palette(dark);
    let fill = if active {
        Some(p.bg_active)
    } else if response.hovered() {
        Some(p.bg_field)
    } else {
        None
    };
    if let Some(fill) = fill {
        ui.painter()
            .rect_filled(rect, f32::from(theme::RADIUS_SM), fill);
    }
    let color = icons::stroke_color(dark, active || response.hovered());
    if let Some(source) = source {
        // Mit Pfeil steht das Symbol in der linken Knopfbreite.
        let at = if caret {
            pos2(rect.left() + BUTTON / 2.0, rect.center().y)
        } else {
            rect.center()
        };
        icons::paint_source(
            ui.painter(),
            Rect::from_center_size(at, vec2(16.0, 16.0)),
            source,
            color,
        );
    }
    if caret {
        let c = pos2(rect.right() - ARROW_W / 2.0, rect.center().y);
        // Ein Winkel (Spitze oben: die Liste öffnet nach oben), als Linie, nicht als Fläche.
        ui.painter().add(egui::Shape::line(
            vec![c + vec2(-3.0, 1.5), c + vec2(0.0, -1.5), c + vec2(3.0, 1.5)],
            egui::Stroke::new(icons::STROKE_WIDTH, color),
        ));
    }
    let enabled = ui.is_enabled();
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, tip));
    response.on_hover_text(tip)
}

/// Öffnet die Liste zum Pfeil `arrow` über der Leiste (die Leiste sitzt unten).
fn flyout<R>(arrow: &egui::Response, add_contents: impl FnOnce(&mut egui::Ui) -> R) -> Option<R> {
    egui::Popup::menu(arrow)
        .align(egui::RectAlign::TOP_START)
        .show(|ui| {
            theme::menu_style(ui.style_mut());
            add_contents(ui)
        })
        .map(|r| r.inner)
}

/// Zeichnet die Leiste unten mittig in `free` und führt Klicks aus.
pub fn show(ui: &mut egui::Ui, state: &mut AppState, free: Rect) {
    let ctx = ui.ctx().clone();
    let size = bar_size();
    let bar = bar_rect(free, size);
    let km = keymap::mouse::current(&ctx);
    let dark = state.dark;
    // Das zuletzt gewählte Zoom-Werkzeug (Leiste, Menü oder Taste; `AppState::zoom_tool`).
    let window_zoom = state.zoom_tool == NavTool::WindowZoom;
    let orbit_kind = state.orbit_kind;
    let tool = state.nav_tool;
    let style = state.panes().active().style;
    let mode = state.panes().active().mode;
    let objects = state.object_visibility;
    let mut rects: Vec<(NavButton, Rect)> = Vec::new();
    let mut chosen: Option<Action> = None;

    theme::field_area(id(), bar.min).show(&ctx, |ui| {
        let frame = theme::section_frame(dark).inner_margin(egui::Margin::same(PAD as i8));
        let shown = frame.show(ui, |ui| {
            let (area, _) =
                ui.allocate_exact_size(vec2(size.x - 2.0 * PAD, BUTTON), Sense::hover());
            let mut x = area.left();
            let mut next = |w: f32| {
                let r = Rect::from_min_size(pos2(x, area.top()), vec2(w, BUTTON));
                x += w + GAP;
                r
            };
            let split = |r: Rect| {
                (
                    Rect::from_min_size(r.min, vec2(BUTTON, BUTTON)),
                    Rect::from_min_size(pos2(r.left() + BUTTON, r.top()), vec2(ARROW_W, BUTTON)),
                )
            };

            // Orbit ▸
            let (main, arrow) = split(next(BUTTON + ARROW_W));
            let action = orbit_action(orbit_kind);
            let tip = hint(&km, action, &action.label());
            let resp = icon_button(
                ui,
                main,
                "orbit",
                Some(IconSource::Hand(orbit_icon(orbit_kind))),
                false,
                tool == Some(NavTool::Orbit),
                &tip,
            );
            if resp.clicked() {
                chosen = Some(action);
            }
            let arrow_resp = icon_button(
                ui,
                arrow,
                "orbit-menu",
                None,
                true,
                false,
                &tr!("menu-view-orbit"),
            );
            flyout(&arrow_resp, |ui| {
                for (kind, label) in [
                    (OrbitKind::Free, tr!("action-view-orbit-free")),
                    (OrbitKind::Constrained, tr!("action-view-orbit-constrained")),
                ] {
                    let a = orbit_action(kind);
                    if tool_entry(ui, &km, a, IconSource::Hand(orbit_icon(kind)), &label) {
                        chosen = Some(a);
                    }
                }
            });
            rects.push((NavButton::Orbit, main));
            rects.push((NavButton::OrbitMenu, arrow));

            // Blick auf
            let r = next(BUTTON);
            let tip = hint(&km, Action::ViewLookAt, &tr!("menu-view-look-at"));
            let resp = icon_button(
                ui,
                r,
                "look-at",
                Some(IconSource::Hand(HandIcon::LookAt)),
                false,
                tool == Some(NavTool::LookAt),
                &tip,
            );
            if resp.clicked() {
                chosen = Some(Action::ViewLookAt);
            }
            rects.push((NavButton::LookAt, r));

            // Schwenken
            let r = next(BUTTON);
            let tip = hint(&km, Action::ViewPanTool, &tr!("action-view-pan-tool"));
            let resp = icon_button(
                ui,
                r,
                "pan",
                Some(IconSource::Hand(HandIcon::NavPan)),
                false,
                tool == Some(NavTool::Pan),
                &tip,
            );
            if resp.clicked() {
                chosen = Some(Action::ViewPanTool);
            }
            rects.push((NavButton::Pan, r));

            // Zoom ▸
            let (main, arrow) = split(next(BUTTON + ARROW_W));
            let action = zoom_action(window_zoom);
            let zoom_label = if window_zoom {
                tr!("menu-view-window-zoom")
            } else {
                tr!("action-view-zoom-tool")
            };
            let tip = hint(&km, action, &zoom_label);
            let zoom_active = matches!(tool, Some(NavTool::Zoom | NavTool::WindowZoom));
            let resp = icon_button(
                ui,
                main,
                "zoom",
                Some(IconSource::Hand(zoom_icon(window_zoom))),
                false,
                zoom_active,
                &tip,
            );
            if resp.clicked() {
                chosen = Some(action);
            }
            let arrow_resp = icon_button(
                ui,
                arrow,
                "zoom-menu",
                None,
                true,
                false,
                &tr!("action-view-zoom-tool"),
            );
            flyout(&arrow_resp, |ui| {
                for (window, label) in [
                    (false, tr!("action-view-zoom-tool")),
                    (true, tr!("menu-view-window-zoom")),
                ] {
                    let a = zoom_action(window);
                    if tool_entry(ui, &km, a, IconSource::Hand(zoom_icon(window)), &label) {
                        chosen = Some(a);
                    }
                }
            });
            rects.push((NavButton::Zoom, main));
            rects.push((NavButton::ZoomMenu, arrow));

            // Einpassen
            let r = next(BUTTON);
            let tip = hint(&km, Action::ViewFit, &tr!("menu-view-fit"));
            let resp = icon_button(
                ui,
                r,
                "fit",
                Some(IconSource::Font(Icon::FitAll)),
                false,
                false,
                &tip,
            );
            if resp.clicked() {
                chosen = Some(Action::ViewFit);
            }
            rects.push((NavButton::Fit, r));

            // Anzeigeeinstellungen ▸ Darstellungsstil ▸ / Kamera ▸ / Objektsichtbarkeit ▸
            let r = next(BUTTON + ARROW_W);
            let display = icon_button(
                ui,
                r,
                "display",
                Some(IconSource::Hand(HandIcon::NavDisplay)),
                true,
                false,
                &tr!("menu-view-display-settings"),
            );
            flyout(&display, |ui| {
                icons::submenu(ui, tr!("menu-view-visual-style"), |ui| {
                    theme::menu_style(ui.style_mut());
                    if let Some(a) = style_entries(ui, &km, style) {
                        chosen = Some(a);
                    }
                });
                icons::submenu(ui, tr!("menu-view-camera"), |ui| {
                    theme::menu_style(ui.style_mut());
                    if let Some(a) = camera_entries(ui, &km, mode) {
                        chosen = Some(a);
                    }
                });
                // Dritter Eintrag wie in Fusion (TP 7 E3).
                icons::submenu(ui, tr!("menu-view-object-visibility"), |ui| {
                    theme::menu_style(ui.style_mut());
                    if let Some(a) = object_visibility_entries(ui, &km, objects) {
                        chosen = Some(a);
                    }
                });
            });
            rects.push((NavButton::Display, r));

            // Ansichtsfenster ▸
            let r = next(BUTTON + ARROW_W);
            let viewports = icon_button(
                ui,
                r,
                "viewports",
                Some(IconSource::Hand(HandIcon::NavViewports)),
                true,
                false,
                &tr!("menu-view-viewports"),
            );
            flyout(&viewports, |ui| {
                if let Some(a) = viewport_entries(ui, &km, state.panes()) {
                    chosen = Some(a);
                }
            });
            rects.push((NavButton::Viewports, r));
        });
        // Ein unsichtbares Widget über der Leiste, um `interact_radius` vergrößert: Knapp
        // innerhalb des Rands gilt die Ansicht darunter nicht als überfahren (wie bei den Feldern).
        let radius = ui.style().interaction.interact_radius;
        // Es trägt auch den Namen der Leiste für Bildschirmleser.
        ui.interact(
            shown.response.rect.expand(radius),
            id().with("rand"),
            Sense::hover(),
        )
        .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Toolbar, true, tr!("nav-bar-label")));
    });

    ctx.data_mut(|d| d.insert_temp(rects_key(), rects));
    if let Some(action) = chosen {
        run(state, action);
    }
}
