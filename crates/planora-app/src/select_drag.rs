//! Ziehauswahl der 3D-Ansicht (TP 8, Spec §5.3, §5.4, §5.8): Fensterauswahl, Freihandauswahl
//! und Malauswahl mit der linken Taste, dazu die Befehle des Menüs „Auswählen“.
//!
//! Ablauf: Linksziehen im Modell ohne offenen Wahlmodus ([`AppState::view_select_blocked`])
//! startet ab [`DRAG_THRESHOLD`] das aktive Werkzeug ([`AppState::begin_drag_select`]); jede
//! Bewegung führt es fort ([`AppState::drag_select_to`]), Loslassen wendet das Ergebnis mit den
//! Umschalttasten vom Beginn des Ziehens an ([`AppState::finish_drag_select`]); Esc oder
//! Rechtsklick brechen ohne Änderung ab ([`AppState::cancel_drag_select`]). Die Eingabe der
//! Ansicht dazu steht in [`input`].
//!
//! Vorschau: Während des Ziehens steht in [`DragSelect::picks`], was gewählt würde (beim Malen:
//! was schon gesammelt ist); die Szene zeichnet es in der Hover-Farbe. Fenster und Freihand
//! rechnen die Vorschau mit [`window_select::find`], solange ein Aufruf unter
//! [`PREVIEW_BUDGET`] bleibt; dauert einer länger, zeigt der Rest dieses Ziehens nur den Rahmen.

use std::time::{Duration, Instant};

use egui::{Pos2, Rect, Shape, Stroke, pos2};
use glam::Vec2;
use planora_render::Pick;

use crate::keymap::{self, Action};
use crate::select_filter::{Priority, SelectTool};
use crate::selection::SelectMode;
use crate::state::AppState;
use crate::window_select::{self, Region};

/// Ab dieser Strecke in Bildpunkten wird aus dem Drücken ein Ziehen (wie am Würfel).
pub const DRAG_THRESHOLD: f32 = 4.0;

/// Größter Abstand der Abtastpunkte der Malauswahl in Bildpunkten (Spec §5.3).
pub const PAINT_STEP: f32 = 4.0;

/// Kleinster Abstand neuer Punkte der Freihandauswahl in Bildpunkten (dünnt den Linienzug aus).
pub const LASSO_STEP: f32 = 2.0;

/// Zeitbudget je Vorschau-Rechnung von Fenster und Freihand: darüber nur noch der Rahmen
/// (Entscheidung im Bau von TP 8 Task 5).
pub const PREVIEW_BUDGET: Duration = Duration::from_millis(8);

/// Eine laufende Ziehauswahl. Nicht gespeichert, nie im Rückgängig.
#[derive(Clone, Debug, PartialEq)]
pub struct DragSelect {
    /// Werkzeug beim Beginn des Ziehens.
    pub tool: SelectTool,
    /// Punkte in Ansichtskoordinaten (Ursprung oben links in der Ansicht): Fenster Start und
    /// Ende, Freihand der Linienzug, Malen der Weg bis zum letzten Abtastpunkt.
    pub points: Vec<Vec2>,
    /// Wie das Ergebnis die Auswahl ändert (Umschalttasten beim Beginn des Ziehens).
    pub mode: SelectMode,
    /// Vorschau (Fenster, Freihand) bzw. bisher gesammelte Treffer (Malen), in der Hover-Farbe.
    pub picks: Vec<Pick>,
    /// Hat eine Vorschau-Rechnung [`PREVIEW_BUDGET`] überschritten? Dann bis zum Ende dieses
    /// Ziehens nur der Rahmen.
    pub preview_off: bool,
    /// Mit Esc oder Rechtsklick abgebrochen: Bis zum Loslassen geschieht nichts mehr.
    pub cancelled: bool,
}

impl DragSelect {
    /// Der Bereich von Fenster bzw. Freihand; beim Malen und bei zu wenigen Punkten keiner.
    pub fn region(&self) -> Option<Region> {
        match self.tool {
            SelectTool::Window => {
                let (a, b) = (*self.points.first()?, *self.points.last()?);
                Some(Region::Rect { a, b })
            }
            SelectTool::Freehand => {
                (self.points.len() >= 3).then(|| Region::Lasso(self.points.clone()))
            }
            SelectTool::Paint => None,
        }
    }
}

impl AppState {
    /// Ist die Ziehauswahl der Ansicht gesperrt, weil ein Wahlmodus eines Dialogs, ein Ziehen
    /// (Material, Erscheinungsbild) oder ein anderer Modus die linke Taste braucht? Die eine
    /// Stelle dafür (Task 6 verfeinert sie für Felder mit mehreren Werten).
    pub fn view_select_blocked(&self) -> bool {
        self.pending_pick.is_some()
            || self.pull_pick.is_some()
            || self.plane_pick.is_some()
            || self.extrude_view_pick
            || self.measure_pick.is_some()
            || self.com_pick.is_some()
            || self.interference_pick.is_some()
            || self.zebra_pick.is_some()
            || self.curvature_pick.is_some()
            || self.draft_pick.is_some()
            || self.access_pick.is_some()
            || self.min_radius_pick.is_some()
            || self.iso_pick.is_some()
            || self.comb_pick.is_some()
            || self.profile_pick.is_some()
            || self.model_pick.is_some()
            || self.edge_picking
            || self.material_drag.is_some()
            || self.appearance_drag.is_some()
            || self.calibrate.is_some()
            || self.sketch_session.is_some()
    }

    /// Was in der Hover-Farbe steht, weil es eine laufende Ziehauswahl wählen würde.
    pub fn drag_preview(&self) -> &[Pick] {
        self.drag_select
            .as_ref()
            .map_or(&[], |d| d.picks.as_slice())
    }

    /// Wird `pick` in der Hover-Farbe gezeichnet: unter dem Zeiger oder in der Vorschau einer
    /// Ziehauswahl?
    pub fn is_hovered(&self, pick: &Pick) -> bool {
        self.hover == Some(*pick) || self.drag_preview().contains(pick)
    }

    /// Beginnt eine Ziehauswahl mit dem aktiven Werkzeug, vom Druckpunkt `start` bis `now`
    /// (Ansichtskoordinaten), mit dem Modus aus den Umschalttasten beim Beginn.
    pub fn begin_drag_select(&mut self, start: Vec2, now: Vec2, viewport: Vec2, mode: SelectMode) {
        let tool = self.tools.tool;
        self.set_hover(None);
        self.canvas_hover = None;
        self.drag_select = Some(DragSelect {
            tool,
            points: vec![start],
            mode,
            picks: Vec::new(),
            preview_off: false,
            cancelled: false,
        });
        if tool == SelectTool::Paint {
            self.paint_sample(start, viewport);
        }
        self.drag_select_to(now, viewport);
    }

    /// Führt die Ziehauswahl bis `to` fort: Fenster setzt die Ecke, Freihand verlängert den
    /// Linienzug, Malen tastet die Strecke mit Zwischenpunkten ab. Rechnet danach die Vorschau.
    pub fn drag_select_to(&mut self, to: Vec2, viewport: Vec2) {
        let Some(d) = self.drag_select.as_mut().filter(|d| !d.cancelled) else {
            return;
        };
        let last = *d.points.last().unwrap_or(&to);
        match d.tool {
            SelectTool::Window => {
                if d.points.len() >= 2 && last == to {
                    return;
                }
                d.points.truncate(1);
                d.points.push(to);
            }
            SelectTool::Freehand => {
                if (to - last).length() < LASSO_STEP {
                    return;
                }
                d.points.push(to);
            }
            SelectTool::Paint => {
                let dist = (to - last).length();
                if dist <= 0.0 {
                    return;
                }
                let n = (dist / PAINT_STEP).ceil().max(1.0) as usize;
                for k in 1..=n {
                    let p = last + (to - last) * (k as f32 / n as f32);
                    self.paint_sample(p, viewport);
                }
                if let Some(d) = self.drag_select.as_mut() {
                    d.points.push(to);
                }
                return;
            }
        }
        self.refresh_drag_preview(viewport);
    }

    /// Malen: das Element unter `at` wie bei einem Klick (Nutzerfilter und Priorität, eine
    /// Leinwand vorn gewinnt), einmal in die Sammlung.
    fn paint_sample(&mut self, at: Vec2, viewport: Vec2) {
        let Some(pick) = self.select_pick_at(at, viewport) else {
            return;
        };
        let Some(d) = self.drag_select.as_mut() else {
            return;
        };
        if !d.picks.contains(&pick) {
            d.picks.push(pick);
            self.rebuild_scene();
        }
    }

    /// Was ein Klick der normalen Auswahl an `cursor` wählen würde, als Element der Auswahl:
    /// eine Leinwand vorn (Filter „Leinwand“), sonst [`AppState::select_click_at`] (Grundebenen
    /// als [`Pick::OriginPlane`]).
    pub fn select_pick_at(&mut self, cursor: Vec2, viewport: Vec2) -> Option<Pick> {
        use crate::plane_dialog::PlaneClick;
        if self.tools.filter.canvas
            && let Some(id) = self.canvas_click_at(cursor, viewport)
        {
            return Some(Pick::Canvas(id));
        }
        match self.select_click_at(cursor, viewport)? {
            PlaneClick::View(p) => Some(p),
            PlaneClick::Standard(p) => Some(Pick::OriginPlane(p)),
        }
    }

    /// Vorschau von Fenster und Freihand neu rechnen, solange sie im Zeitbudget bleibt.
    fn refresh_drag_preview(&mut self, viewport: Vec2) {
        let Some(d) = self.drag_select.as_ref() else {
            return;
        };
        if d.preview_off || d.cancelled {
            return;
        }
        let picks = match d.region() {
            Some(region) => {
                let start = Instant::now();
                let found = window_select::find(self, viewport, &region, &self.tools.filter);
                if start.elapsed() > PREVIEW_BUDGET {
                    if let Some(d) = self.drag_select.as_mut() {
                        d.preview_off = true;
                    }
                    Vec::new()
                } else {
                    found
                }
            }
            None => Vec::new(),
        };
        self.set_drag_picks(picks);
    }

    fn set_drag_picks(&mut self, picks: Vec<Pick>) {
        if let Some(d) = self.drag_select.as_mut()
            && d.picks != picks
        {
            d.picks = picks;
            self.rebuild_scene();
        }
    }

    /// Bricht die Ziehauswahl ab (Esc, Rechtsklick): Die Auswahl bleibt unverändert; bis zum
    /// Loslassen der Taste beginnt keine neue.
    pub fn cancel_drag_select(&mut self) {
        if let Some(d) = self.drag_select.as_mut() {
            d.cancelled = true;
            d.points.clear();
        }
        self.set_drag_picks(Vec::new());
    }

    /// Loslassen: Fenster und Freihand wählen, was [`window_select::find`] findet, Malen das
    /// Gesammelte; angewandt mit dem Modus vom Beginn des Ziehens. Ein abgebrochenes Ziehen
    /// endet ohne Änderung.
    pub fn finish_drag_select(&mut self, viewport: Vec2) {
        let Some(d) = self.drag_select.take() else {
            return;
        };
        let changed_preview = !d.picks.is_empty();
        if !d.cancelled {
            let picks = match d.region() {
                Some(region) => window_select::find(self, viewport, &region, &self.tools.filter),
                None if d.tool == SelectTool::Paint => d.picks.clone(),
                None => Vec::new(),
            };
            self.apply_selection(&picks, d.mode);
            self.drawing_ui.selected_drawing = None;
            self.sketch_pick_menu = None;
        }
        if changed_preview {
            self.rebuild_scene();
        }
    }
}

/// Befehle des Menüs „Auswählen“ und ihre Tasten: Werkzeug wählen, Priorität ein- und
/// ausschalten, „Durch alles wählen“ umschalten. Ändert nur [`AppState::tools`] (über
/// [`AppState::set_tools`], damit alle Tabs folgen).
pub fn run_tool_action(state: &mut AppState, a: Action) {
    let mut tools = state.tools.clone();
    match a {
        Action::SelectWindow => tools.select_tool(SelectTool::Window),
        Action::SelectFreehand => tools.select_tool(SelectTool::Freehand),
        Action::SelectPaint => tools.select_tool(SelectTool::Paint),
        Action::SelectPriorityBody => tools.set_priority(Some(Priority::Body)),
        Action::SelectPriorityFace => tools.set_priority(Some(Priority::Face)),
        Action::SelectPriorityEdge => tools.set_priority(Some(Priority::Edge)),
        Action::SelectThrough => tools.filter.through = !tools.filter.through,
        _ => return,
    }
    state.set_tools(tools);
}

/// Eingabe der Ziehauswahl in der 3D-Ansicht `rect` (nur bei der normalen Auswahl, nicht in der
/// Skizze). Liefert `true`, solange gezogen wird oder das Ziehen in diesem Bild endete: Dann
/// gelten Klick, Hover, Esc und Rechtsklick der Ansicht in diesem Bild nicht.
pub fn input(
    ui: &egui::Ui,
    response: &egui::Response,
    rect: Rect,
    state: &mut AppState,
    km: &keymap::Keymap,
) -> bool {
    let viewport = Vec2::new(rect.width(), rect.height());
    let local = |p: Pos2| Vec2::new(p.x - rect.left(), p.y - rect.top());
    let (primary_down, origin, latest, mods) = ui.input(|i| {
        (
            i.pointer.primary_down(),
            i.pointer.press_origin(),
            i.pointer.latest_pos(),
            i.modifiers,
        )
    });
    if state.drag_select.is_some() {
        if !primary_down {
            // Losgelassen (auch außerhalb der Ansicht).
            state.finish_drag_select(viewport);
            return true;
        }
        let abort = ui.input(|i| {
            i.key_pressed(egui::Key::Escape)
                || i.pointer.button_pressed(egui::PointerButton::Secondary)
        });
        if abort {
            state.cancel_drag_select();
        } else if let Some(p) = latest {
            state.drag_select_to(local(p), viewport);
        }
        ui.ctx().request_repaint();
        return true;
    }
    // Beginnen: Primärtaste auf der Ansicht gedrückt (nicht auf Würfel oder Feldern darüber),
    // weiter als die Schwelle bewegt, keine Ansichtsgeste der Belegung auf der linken Taste.
    if !primary_down
        || !response.is_pointer_button_down_on()
        || state.view_select_blocked()
        || keymap::mouse::primary_navigates(km, ui, &[Action::ViewPan, Action::ViewOrbit])
    {
        return false;
    }
    let (Some(origin), Some(now)) = (origin, latest) else {
        return false;
    };
    if !rect.contains(origin) || origin.distance(now) < DRAG_THRESHOLD {
        return false;
    }
    let mode = SelectMode::from_modifiers(mods.ctrl || mods.command, mods.shift);
    state.begin_drag_select(local(origin), local(now), viewport, mode);
    ui.ctx().request_repaint();
    true
}

/// Rahmen bzw. Linienzug der laufenden Ziehauswahl wie der Auswahlrahmen der Skizze: Fläche und
/// Rand, umschlossen durchgezogen, Kreuzung gestrichelt; Malen nur als Weg.
pub fn shapes(state: &AppState, rect: Rect) -> Vec<Shape> {
    let Some(d) = state.drag_select.as_ref().filter(|d| !d.cancelled) else {
        return Vec::new();
    };
    let col = crate::theme::sketch_colors(state.dark);
    let screen = |p: &Vec2| pos2(rect.left() + p.x, rect.top() + p.y);
    let stroke = Stroke::new(1.0, col.selected);
    let dash = |path: &[Pos2], dashed: bool| {
        if dashed {
            Shape::dashed_line(path, stroke, 6.0, 4.0)
        } else {
            vec![Shape::line(path.to_vec(), stroke)]
        }
    };
    match d.tool {
        SelectTool::Window => {
            let (Some(a), Some(b)) = (d.points.first(), d.points.last()) else {
                return Vec::new();
            };
            let r = Rect::from_two_pos(screen(a), screen(b));
            let corners = [
                r.left_top(),
                r.right_top(),
                r.right_bottom(),
                r.left_bottom(),
                r.left_top(),
            ];
            let crossing = Region::Rect { a: *a, b: *b }.crossing();
            let mut out = vec![Shape::rect_filled(r, 0.0, col.box_fill)];
            out.extend(dash(&corners, crossing));
            out
        }
        SelectTool::Freehand => {
            let mut path: Vec<Pos2> = d.points.iter().map(screen).collect();
            if path.len() < 2 {
                return Vec::new();
            }
            // Nur der geschlossene Rand: egui füllt nur konvexe Vielecke, ein Freihand-Linienzug
            // ist es meist nicht.
            let crossing = window_select::lasso_crossing(&d.points);
            path.push(path[0]);
            dash(&path, crossing)
        }
        SelectTool::Paint => {
            let path: Vec<Pos2> = d.points.iter().map(screen).collect();
            if path.len() < 2 {
                return Vec::new();
            }
            vec![Shape::line(path, stroke)]
        }
    }
}
