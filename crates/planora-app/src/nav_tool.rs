//! Navigationswerkzeuge der 3D-Ansicht (TP 8 E2, Spec §5.4): Orbit, Schwenken und Zoom mit der
//! linken Maustaste sowie der Drehpunkt („Um Punkt drehen“). Ansichtszustand der Sitzung: weder
//! „geändert“ noch im Rückgängig-Verlauf, nicht im Dokument. Ein offener Befehl bleibt offen;
//! startet aber ein anderer Befehl, endet das Werkzeug wie in Fusion ([`CommandMark`]).

use crate::construct_object::ConstructKind;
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
    /// Fenster-Zoom: ein Rechteck aufziehen, der Ausschnitt füllt danach das Fenster. Bleibt
    /// aktiv bis Esc oder Rechtsklick.
    WindowZoom,
    /// Blick auf: ein Klick auf eine ebene Fläche, Konstruktions- oder Grundebene oder Skizze
    /// blickt senkrecht darauf und passt ein; danach endet das Werkzeug.
    LookAt,
    /// „Orbitmittelpunkt festlegen“ (O-A8): Der nächste Klick auf Körper, Skizze oder Ebene setzt
    /// den Drehpunkt des Orbits.
    OrbitCenter,
}

/// Das Ziel von „Blick auf“ ([`AppState::look_at`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LookTarget {
    /// Eine ebene Körperfläche; geblickt wird von ihrer Außennormale.
    Face(planora_render::FaceRef),
    /// Eine Konstruktionsebene.
    Plane(planora_feature::FeatureId),
    /// Eine Grundebene des Ursprungs.
    OriginPlane(planora_feature::StandardPlane),
    /// Eine Kinderebene eines Benutzerkoordinatensystems (TP 7 E3), wie eine Konstruktionsebene.
    UcsPlane(planora_feature::FeatureId, planora_feature::StandardPlane),
    /// Eine Skizze (fertig oder offen), von der Seite ihrer Normalen `+z`.
    Sketch(planora_feature::FeatureId),
}

/// Was an Befehlen gerade läuft: Fenster, Wahlmodi, offene Skizze und ihr Werkzeug. Startet
/// etwas Neues (ein Fenster geht auf, ein anderer Wahlmodus, eine Skizze öffnet, wechselt oder
/// endet, ein anderes Skizzenwerkzeug), endet ein Navigationswerkzeug wie in Fusion
/// ([`AppState::watch_nav_tool`]). So fängt eine Stelle alle Wege, auf denen ein Befehl beginnt
/// (Taste, Menü, Leiste, Browser), auch die ohne [`crate::commands::run_action`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CommandMark {
    /// Ist ein Erzeugen- oder Bearbeiten-Fenster oder eine Rückfrage offen
    /// ([`crate::workspace::DocTab::dialog_open`])?
    dialog: bool,
    /// Art des laufenden Wahlmodus ohne Fenster.
    pick: Option<std::mem::Discriminant<crate::state::PendingPick>>,
    /// Läuft eine andere Wahl in der Ansicht (Profil, Ebene, Kalibrieren, Kanten)?
    other_pick: bool,
    /// Die offene Skizze.
    sketch: Option<planora_feature::FeatureId>,
    /// Das Werkzeug der offenen Skizze.
    sketch_tool: Option<std::mem::Discriminant<crate::sketch_state::Tool>>,
}

impl CommandMark {
    /// Hat gegenüber `before` ein Befehl begonnen? Was nur endet (ein Fenster schließt, ein
    /// Wahlmodus ist fertig), zählt nicht; eine Skizze, die endet, schon („Skizze fertig stellen“
    /// ist ein Befehl).
    fn started_since(self, before: CommandMark) -> bool {
        (self.dialog && !before.dialog)
            || (self.pick.is_some() && self.pick != before.pick)
            || (self.other_pick && !before.other_pick)
            || self.sketch != before.sketch
            || (self.sketch_tool.is_some() && self.sketch_tool != before.sketch_tool)
    }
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
    /// „Blick auf“ wirkt sofort, wenn schon etwas Passendes gewählt ist
    /// ([`AppState::look_target_from_selection`]) oder eine Skizze offen ist (dann wie
    /// `look_at_sketch`); sonst wartet das Werkzeug auf einen Klick.
    pub fn start_nav_tool(&mut self, tool: NavTool) {
        self.window_zoom_drag = None;
        // Der Stand der Befehle wird beim nächsten Abgleich neu gemerkt: Was davor begann, bleibt.
        self.nav_mark = None;
        if matches!(tool, NavTool::Zoom | NavTool::WindowZoom) {
            self.zoom_tool = tool;
        }
        if tool == NavTool::LookAt {
            if self.sketch_session.is_some() {
                self.nav_tool = None;
                self.look_at_sketch();
                return;
            }
            if let Some(target) = self.look_target_from_selection() {
                self.nav_tool = None;
                self.look_at(target);
                return;
            }
        }
        self.nav_tool = Some(tool);
    }

    /// Beendet das Navigationswerkzeug (Esc, Rechtsklick). Befehle und Dialoge bleiben offen.
    pub fn end_nav_tool(&mut self) {
        self.nav_tool = None;
        self.window_zoom_drag = None;
        self.nav_mark = None;
    }

    /// Der Stand der Befehle dieses Tabs; `dialog`: ist ein Fenster des Tabs offen
    /// ([`crate::workspace::DocTab::dialog_open`])?
    pub fn command_mark(&self, dialog: bool) -> CommandMark {
        CommandMark {
            dialog,
            pick: self.pending_pick.as_ref().map(std::mem::discriminant),
            other_pick: self.profile_pick.is_some()
                || self.plane_pick.is_some()
                || self.calibrate.is_some()
                || self.edge_picking,
            sketch: self.sketch_session.as_ref().map(|se| se.sketch),
            sketch_tool: self
                .sketch_session
                .as_ref()
                .map(|se| std::mem::discriminant(&se.tool)),
        }
    }

    /// Beendet das Navigationswerkzeug, sobald seit dem letzten Abgleich ein anderer Befehl
    /// begonnen hat ([`CommandMark`]); sonst merkt es sich den Stand. Je Bild vor der Ansicht
    /// ([`crate::workspace::DocTab::watch_nav_tool`]).
    pub fn watch_nav_tool(&mut self, dialog: bool) {
        if self.nav_tool.is_none() {
            return;
        }
        let now = self.command_mark(dialog);
        match self.nav_mark {
            Some(before) if now.started_since(before) => self.end_nav_tool(),
            _ => self.nav_mark = Some(now),
        }
    }

    /// Das Ziel von „Blick auf“ aus der Auswahl: ebene Fläche, Konstruktions-, Kinder- oder Grundebene,
    /// Skizzenkurve oder -punkt, gewählte Skizze oder Ebene im Baum.
    pub fn look_target_from_selection(&self) -> Option<LookTarget> {
        use planora_render::Pick;
        match self.primary_pick() {
            Some(Pick::Face(f)) => {
                return self.face_frame(f).map(|_| LookTarget::Face(f));
            }
            Some(Pick::Plane(id)) => return Some(LookTarget::Plane(id)),
            Some(Pick::OriginPlane(p)) => return Some(LookTarget::OriginPlane(p)),
            Some(Pick::UcsPart(id, planora_feature::UcsPart::Plane(p))) => {
                return Some(LookTarget::UcsPlane(id, p));
            }
            Some(Pick::SketchCurve { sketch, .. } | Pick::SketchPoint { sketch, .. }) => {
                return Some(LookTarget::Sketch(sketch));
            }
            _ => {}
        }
        let id = self.selected_feature?;
        if self.construct_kind(id) == Some(ConstructKind::Plane) {
            return Some(LookTarget::Plane(id));
        }
        match self.document.feature(id)?.kind {
            planora_feature::FeatureKind::Sketch(_) => Some(LookTarget::Sketch(id)),
            _ => None,
        }
    }

    /// Setzt den Drehpunkt des aktiven Fensters zurück (Ziel = Bildmitte).
    pub fn reset_pivot(&mut self) {
        self.panes_mut().active_mut().pivot = None;
    }

    /// Der Punkt, den ein Klick bei `cursor` trifft, als Drehpunkt (Strahl der Kamera `cam`):
    /// getroffen wie beim Klickwählen. Körperkante und Eckpunkt: der Punkt der Kante, der dem
    /// Strahl am nächsten liegt (bzw. die Ecke); Skizzenkurve und -punkt: die Stelle der fertigen
    /// Skizze; sonst der vorderste Punkt von Fläche, Konstruktionsebene oder eingeblendeter
    /// Grundebene. `None` ins Leere.
    pub fn pivot_point_in(&self, cam: &OrbitCamera, cursor: Vec2, viewport: Vec2) -> Option<DVec3> {
        use planora_render::Pick;
        if viewport.x < 1.0 || viewport.y < 1.0 {
            return None;
        }
        let ndc = Vec2::new(
            2.0 * cursor.x / viewport.x - 1.0,
            1.0 - 2.0 * cursor.y / viewport.y,
        );
        let (origin, dir) = cam.ray(ndc);
        let (o, d) = (origin.as_dvec3(), dir.as_dvec3());
        let filter = crate::state::PickFilter {
            vertices: true,
            ..crate::state::PickFilter::SELECT
        };
        match self.pick_with_in(cam, cursor, viewport, filter) {
            Some(Pick::Edge(e)) => {
                if let Some(at) = self.edge_point_near_ray(e.body, e.edge, o, d) {
                    return Some(at);
                }
            }
            Some(Pick::Vertex { body, edge, end }) => {
                let line = self.edge_line(body, edge);
                if let Some(at) = line.and_then(|l| if end { l.last() } else { l.first() }) {
                    return Some(*at);
                }
            }
            Some(Pick::SketchCurve { .. } | Pick::SketchPoint { .. }) => {
                let map = crate::sketch_view::Mapper {
                    camera: *cam,
                    frame: planora_math::Frame::WORLD,
                    rect: Rect::from_min_size(Pos2::ZERO, egui::vec2(viewport.x, viewport.y)),
                };
                if let Some((_, at)) = crate::sketch_view::finished_sketch_hit(
                    self,
                    &map,
                    Pos2::new(cursor.x, cursor.y),
                    self.active_cuts_for(cam),
                    true,
                    true,
                ) {
                    return Some(at);
                }
            }
            _ => {}
        }
        // Der Drehpunkt folgt dem Bild: Auch gesperrte Körper (Spec §8) tragen ihn.
        let face = self
            .nearest_shown_face_hit(cam, cursor, viewport)
            .map(|(_, h)| f64::from(h.distance));
        let plane = self
            .nearest_plane_hit(cam, cursor, viewport)
            .map(|(_, t)| t);
        let origin_plane = self
            .nearest_origin_hit_where(cam, cursor, viewport, |p| self.origin_plane_in_view(p))
            .map(|(_, t)| t);
        let t = [face, plane, origin_plane]
            .into_iter()
            .flatten()
            .min_by(f64::total_cmp)?;
        Some(o + d * t)
    }

    /// Linienzug der Kante `edge` des Körpers `body`.
    fn edge_line(
        &self,
        body: usize,
        edge: planora_kernel::Id<planora_kernel::Edge>,
    ) -> Option<&[DVec3]> {
        self.bodies
            .get(body)?
            .mesh
            .edge_lines
            .iter()
            .find(|l| l.edge == edge)
            .map(|l| l.points.as_slice())
    }

    /// Der Punkt der Kante, der dem Strahl `o` + t · `d` am nächsten liegt.
    fn edge_point_near_ray(
        &self,
        body: usize,
        edge: planora_kernel::Id<planora_kernel::Edge>,
        o: DVec3,
        d: DVec3,
    ) -> Option<DVec3> {
        let line = self.edge_line(body, edge)?;
        let mut best: Option<(f64, DVec3)> = None;
        for seg in line.windows(2) {
            let at = closest_on_segment_to_ray(seg[0], seg[1], o, d);
            let dist = (at - o).cross(d).length_squared() / d.length_squared().max(1e-300);
            if best.is_none_or(|(b, _)| dist < b) {
                best = Some((dist, at));
            }
        }
        best.map(|(_, at)| at).or_else(|| line.first().copied())
    }
}

/// Der Punkt der Strecke `a`–`b`, der dem Strahl `o` + t · `d` am nächsten liegt.
fn closest_on_segment_to_ray(a: DVec3, b: DVec3, o: DVec3, d: DVec3) -> DVec3 {
    let e = b - a;
    let w = a - o;
    let (dd, de, ee) = (d.dot(d), d.dot(e), e.dot(e));
    let (dw, ew) = (d.dot(w), e.dot(w));
    let denom = dd * ee - de * de;
    // Parameter s auf der Strecke (parallel: Mitte).
    let s = if denom.abs() < 1e-12 * dd * ee.max(1e-300) {
        0.5
    } else {
        ((de * dw - dd * ew) / denom).clamp(0.0, 1.0)
    };
    a + e * s
}

/// Esc beendet ein Navigationswerkzeug und wird dabei verbraucht, bevor Dialoge es sehen (sonst
/// schlösse es den offenen Befehl). Vor allen Dialogen aufrufen; `true`, wenn Esc so verbraucht
/// wurde.
///
/// OK und Abbrechen von außen (Rad, TP 8 E3) beenden es hier ebenso: Es hat nichts zu übernehmen.
pub fn take_escape(ctx: &egui::Context, state: &mut AppState) -> bool {
    if state.nav_tool.is_some()
        && state
            .confirm_for(crate::running_command::RunningKind::NavTool)
            .is_some()
    {
        state.end_nav_tool();
        ctx.request_repaint();
        return true;
    }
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
/// Linksziehen dreht, schwenkt oder zoomt (Fenster-Zoom: zieht ein Rechteck auf, Blick auf: ein
/// Klick wählt das Ziel, Orbitmittelpunkt: ein Klick setzt den Drehpunkt, danach endet es); ein
/// Klick ohne Ziehen setzt bei Orbit den Drehpunkt.
/// Esc beendet das Werkzeug (der Rechtsklick öffnet das Markierungsmenü, TP 8 E3). Gehört vor die zweite Projektionsangleichung des
/// Bildes, weil die Kamera sich ändert. `true`, solange ein Werkzeug aktiv war: Das Bild wählt
/// und hebt dann nichts hervor.
pub fn input(ui: &egui::Ui, response: &egui::Response, rect: Rect, state: &mut AppState) -> bool {
    let Some(tool) = state.nav_tool else {
        return false;
    };
    let esc = !crate::viewport::typing(ui.ctx()) && ui.input(|i| i.key_pressed(egui::Key::Escape));
    if esc {
        state.end_nav_tool();
        return true;
    }
    state.set_hover(None);
    match tool {
        NavTool::WindowZoom => {
            window_zoom_input(ui, response, rect, state);
            return true;
        }
        NavTool::LookAt => {
            look_at_input(response, rect, state);
            return true;
        }
        NavTool::OrbitCenter => {
            // Ein Klick ins Leere lässt den alten Punkt stehen und wartet weiter (wie „Blick auf“).
            if let Some(Some(at)) = clicked_pivot(response, rect, state) {
                state.panes_mut().active_mut().pivot = Some(at);
                state.end_nav_tool();
            }
            return true;
        }
        _ => {}
    }
    if response.dragged_by(egui::PointerButton::Primary) {
        let d = response.drag_motion();
        let height = rect.height();
        let free = state.orbit_kind == OrbitKind::Free;
        // Schwenken und Zoomen folgen „Ansichten synchronisieren“, Drehen nicht.
        match tool {
            NavTool::Orbit => orbit(state.panes_mut().active_mut(), d.x, d.y, free),
            NavTool::Pan => state.pan_zoom(|c| c.pan(d.x, d.y, height)),
            NavTool::Zoom => state.pan_zoom(|c| c.zoom(-d.y * ZOOM_TOOL_GAIN)),
            NavTool::WindowZoom | NavTool::LookAt | NavTool::OrbitCenter => {}
        }
    } else if tool == NavTool::Orbit
        && let Some(at) = clicked_pivot(response, rect, state)
    {
        state.panes_mut().active_mut().pivot = at;
    }
    true
}

/// Ein Linksklick in diesem Bild: der Punkt darunter als Drehpunkt
/// ([`AppState::pivot_point_in`]), innen `None` ins Leere; außen `None` ohne Klick.
fn clicked_pivot(response: &egui::Response, rect: Rect, state: &AppState) -> Option<Option<DVec3>> {
    if !response.clicked_by(egui::PointerButton::Primary) {
        return None;
    }
    let p = response.interact_pointer_pos()?;
    let cursor = Vec2::new(p.x - rect.left(), p.y - rect.top());
    let viewport = Vec2::new(rect.width(), rect.height());
    let cam = state.panes().active().camera;
    Some(state.pivot_point_in(&cam, cursor, viewport))
}

/// Fenster-Zoom: Beim Ziehen steht das Rechteck in `window_zoom_drag`, beim Loslassen zoomt die
/// Kamera darauf. Das Werkzeug bleibt aktiv (bis Esc). Der Drehpunkt bleibt: Er ist ein
/// Weltpunkt und gilt nach Schwenken und Zoomen weiter, wie beim Zoom-Werkzeug.
fn window_zoom_input(ui: &egui::Ui, response: &egui::Response, rect: Rect, state: &mut AppState) {
    let local = |p: Pos2| Vec2::new(p.x - rect.left(), p.y - rect.top());
    if response.dragged_by(egui::PointerButton::Primary) {
        let start = ui.input(|i| i.pointer.press_origin());
        if let (Some(a), Some(b)) = (start, response.interact_pointer_pos()) {
            state.window_zoom_drag = Some((local(a), local(b)));
        }
    } else if let Some((a, b)) = state.window_zoom_drag.take() {
        let viewport = Vec2::new(rect.width(), rect.height());
        state.pan_zoom(|c| c.window_zoom(a, b, viewport));
    }
}

/// Blick auf: Ein Klick auf eine ebene Fläche, Konstruktions-, Kinder- oder Grundebene oder
/// Skizze blickt senkrecht darauf; danach endet das Werkzeug. Ein Klick ins Leere oder auf
/// Ungeeignetes lässt es aktiv.
fn look_at_input(response: &egui::Response, rect: Rect, state: &mut AppState) {
    if !response.clicked_by(egui::PointerButton::Primary) {
        return;
    }
    let Some(p) = response.interact_pointer_pos() else {
        return;
    };
    let cursor = Vec2::new(p.x - rect.left(), p.y - rect.top());
    let viewport = Vec2::new(rect.width(), rect.height());
    // Ein Fehlklick (ins Leere, auf eine gekrümmte Fläche, einen Körper) ändert nichts: Das
    // Werkzeug bleibt aktiv und wartet auf den nächsten Klick.
    if let Some(target) = state.look_target_at(cursor, viewport)
        && state.look_at(target)
    {
        state.end_nav_tool();
    }
}

impl AppState {
    /// Das Ziel von „Blick auf“ unter dem Zeiger (Fläche, Ebene, Kinderebene, Grundebene, Skizze).
    pub fn look_target_at(&self, cursor: Vec2, viewport: Vec2) -> Option<LookTarget> {
        use planora_render::Pick;
        let filter = crate::state::PickFilter {
            edges: false,
            axes: false,
            ..crate::state::PickFilter::SELECT
        };
        let cam = *self.camera();
        match self.pick_with_in(&cam, cursor, viewport, filter) {
            Some(Pick::Face(f)) => self.face_frame(f).map(|_| LookTarget::Face(f)),
            Some(Pick::Plane(id)) => Some(LookTarget::Plane(id)),
            Some(Pick::OriginPlane(p)) => Some(LookTarget::OriginPlane(p)),
            Some(Pick::UcsPart(id, planora_feature::UcsPart::Plane(p))) => {
                Some(LookTarget::UcsPlane(id, p))
            }
            Some(Pick::SketchCurve { sketch, .. } | Pick::SketchPoint { sketch, .. }) => {
                Some(LookTarget::Sketch(sketch))
            }
            Some(_) => None,
            None => self
                .nearest_origin_hit_where(&cam, cursor, viewport, |p| self.origin_plane_in_view(p))
                .map(|(p, _)| LookTarget::OriginPlane(p)),
        }
    }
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
