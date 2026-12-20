//! Navigationswerkzeuge der 3D-Ansicht (TP 8 E2, Spec §5.4): Orbit, Schwenken und Zoom mit der
//! linken Maustaste sowie der Drehpunkt („Um Punkt drehen“). Ansichtszustand der Sitzung: weder
//! „geändert“ noch im Rückgängig-Verlauf, nicht im Dokument. Ein offener Befehl bleibt offen.

use crate::state::AppState;
use egui::{Pos2, Rect};
use glam::Vec2;
use planora_math::DVec3;
use planora_render::OrbitCamera;

/// Zoomfaktor des Zoom-Werkzeugs: Punkte Rad je gezogenem Bildpunkt (nach oben = näher).
const ZOOM_TOOL_GAIN: f32 = 2.0;

/// Radius der Drehpunktmarkierung in Bildpunkten (Durchmesser 6 px).
pub const PIVOT_MARK_RADIUS: f32 = 3.0;

/// Ein Navigationswerkzeug: Solange es aktiv ist, tut die linke Maustaste in der Ansicht das.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NavTool {
    /// Orbit; die Art steht in [`AppState::orbit_kind`], ein Klick setzt den Drehpunkt.
    Orbit,
    /// Schwenken wie Mitte ziehen.
    Pan,
    /// Zoomen: nach oben ziehen = näher.
    Zoom,
    /// Fenster-Zoom (kommt mit Task 14; bis dahin ohne Wirkung).
    WindowZoom,
    /// Blick auf (kommt mit Task 14; bis dahin ohne Wirkung).
    LookAt,
}

/// Art des Orbits (Spec §5.4).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OrbitKind {
    /// Trackball um den Drehpunkt; „oben“ darf kippen.
    #[default]
    Free,
    /// Um die Welt-Z-Achse und die waagerechte Bildachse; „oben“ bleibt Z.
    Constrained,
}

impl AppState {
    /// Startet ein Navigationswerkzeug (ersetzt ein laufendes). Ein offener Befehl bleibt offen.
    /// Fenster-Zoom und Blick auf haben bis Task 14 keine Wirkung: Der Aufruf endet sofort.
    pub fn start_nav_tool(&mut self, tool: NavTool) {
        self.nav_tool = match tool {
            NavTool::Orbit | NavTool::Pan | NavTool::Zoom => Some(tool),
            NavTool::WindowZoom | NavTool::LookAt => None,
        };
    }

    /// Beendet das Navigationswerkzeug (Esc, Rechtsklick). Befehle und Dialoge bleiben offen.
    pub fn end_nav_tool(&mut self) {
        self.nav_tool = None;
    }

    /// Setzt den Drehpunkt des aktiven Fensters zurück (Ziel = Bildmitte).
    pub fn reset_pivot(&mut self) {
        self.panes_mut().active_mut().pivot = None;
    }

    /// Der Punkt der Fläche, Konstruktions- oder Grundebene, den ein Klick bei `cursor` trifft
    /// (vorderster Treffer; Strahl der Kamera `cam`), als Drehpunkt. `None` ins Leere. Kanten und
    /// Skizzenkurven ohne Fläche oder Ebene dahinter ergeben keinen Punkt.
    pub fn pivot_point_in(&self, cam: &OrbitCamera, cursor: Vec2, viewport: Vec2) -> Option<DVec3> {
        if viewport.x < 1.0 || viewport.y < 1.0 {
            return None;
        }
        let ndc = Vec2::new(
            2.0 * cursor.x / viewport.x - 1.0,
            1.0 - 2.0 * cursor.y / viewport.y,
        );
        let (origin, dir) = cam.ray(ndc);
        let face = self
            .nearest_face_hit(cam, cursor, viewport)
            .map(|(_, h)| f64::from(h.distance));
        let plane = self
            .nearest_plane_hit(cam, cursor, viewport)
            .map(|(_, t)| t);
        let origin_plane = self
            .nearest_origin_hit_where(cam, cursor, viewport, |p| self.is_origin_plane_shown(p))
            .map(|(_, t)| t);
        let t = [face, plane, origin_plane]
            .into_iter()
            .flatten()
            .min_by(f64::total_cmp)?;
        Some(origin.as_dvec3() + dir.as_dvec3() * t)
    }
}

/// Esc beendet ein Navigationswerkzeug und wird dabei verbraucht, bevor Dialoge es sehen (sonst
/// schlösse es den offenen Befehl). Vor allen Dialogen aufrufen; `true`, wenn Esc so verbraucht
/// wurde.
pub fn take_escape(ctx: &egui::Context, state: &mut AppState) -> bool {
    if state.nav_tool.is_none() || !ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        return false;
    }
    ctx.input_mut(|i| {
        let m = i.modifiers;
        i.consume_key(m, egui::Key::Escape)
    });
    state.end_nav_tool();
    ctx.request_repaint();
    true
}

/// Eingabe des aktiven Werkzeugs im Bereich `rect` der 3D-Ansicht (nur Modell, nicht Skizze):
/// Linksziehen dreht, schwenkt oder zoomt; ein Klick ohne Ziehen setzt bei Orbit den Drehpunkt.
/// Rechtsklick und Esc beenden das Werkzeug. Gehört vor die zweite Projektionsangleichung des
/// Bildes, weil die Kamera sich ändert. `true`, solange ein Werkzeug aktiv war: Das Bild wählt
/// und hebt dann nichts hervor.
pub fn input(ui: &egui::Ui, response: &egui::Response, rect: Rect, state: &mut AppState) -> bool {
    let Some(tool) = state.nav_tool else {
        return false;
    };
    let esc = !crate::viewport::typing(ui.ctx()) && ui.input(|i| i.key_pressed(egui::Key::Escape));
    if response.secondary_clicked() || esc {
        state.end_nav_tool();
        return true;
    }
    state.set_hover(None);
    if response.dragged_by(egui::PointerButton::Primary) {
        let d = response.drag_motion();
        let height = rect.height();
        let free = state.orbit_kind == OrbitKind::Free;
        let pane = state.panes_mut().active_mut();
        match tool {
            NavTool::Orbit => orbit(pane, d.x, d.y, free),
            NavTool::Pan => pane.camera.pan(d.x, d.y, height),
            NavTool::Zoom => pane.camera.zoom(-d.y * ZOOM_TOOL_GAIN),
            NavTool::WindowZoom | NavTool::LookAt => {}
        }
    } else if tool == NavTool::Orbit
        && response.clicked_by(egui::PointerButton::Primary)
        && let Some(p) = response.interact_pointer_pos()
    {
        let cursor = Vec2::new(p.x - rect.left(), p.y - rect.top());
        let viewport = Vec2::new(rect.width(), rect.height());
        let cam = state.panes().active().camera;
        let at = state.pivot_point_in(&cam, cursor, viewport);
        state.panes_mut().active_mut().pivot = at;
    }
    true
}

/// Dreht das Fenster `pane` um seinen Drehpunkt (ohne: um das Ziel).
pub fn orbit(pane: &mut crate::view_panes::ViewPane, dx: f32, dy: f32, free: bool) {
    let pivot = pane
        .pivot
        .map(|p| p.as_vec3())
        .unwrap_or(pane.camera.target);
    pane.camera.orbit_about(pivot, dx, dy, free);
}

/// Die Markierung des Drehpunkts auf dem Bildschirm: Mittelpunkt in Bildpunkten, wenn er vor der
/// Kamera liegt.
pub fn pivot_mark(pane: &crate::view_panes::ViewPane, rect: Rect) -> Option<Pos2> {
    let p = pane.pivot?;
    let s = pane
        .camera
        .project(p.as_vec3(), Vec2::new(rect.width(), rect.height()))?;
    Some(Pos2::new(rect.left() + s.x, rect.top() + s.y))
}
