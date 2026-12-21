//! Fensterliste der 3D-Ansicht (TP 8 E2). Jedes Fenster hat seine eigene Kamera; es gibt eines
//! oder vier (2×2, Spec §5.8).

use crate::viewport::REGION_TOLERANCE_DEG;
use glam::Quat;
use planora_feature::{CameraMode, ViewCam};
use planora_math::{DQuat, DVec3, Frame};
use planora_render::{CubeRegion, OrbitCamera, Projection, ViewFace, VisualStyle, current_region};

/// Rechtecke von `count` Fenstern in der Ansichtsfläche `area`: eines füllt sie ganz, vier
/// teilen sie 2×2 gleich groß (links oben, rechts oben, links unten, rechts unten) mit 1 px
/// Trennlinie dazwischen. Andere Anzahlen zählen wie eines.
pub fn pane_rects(area: egui::Rect, count: usize) -> Vec<egui::Rect> {
    if count != 4 {
        return vec![area];
    }
    // Linke Spalte bzw. obere Zeile bis zur Mitte (abgerundet), dann 1 px Trenner.
    let lx = area.min.x + ((area.width() - 1.0) / 2.0).floor();
    let ty = area.min.y + ((area.height() - 1.0) / 2.0).floor();
    let xs = [(area.min.x, lx), (lx + 1.0, area.max.x)];
    let ys = [(area.min.y, ty), (ty + 1.0, area.max.y)];
    ys.iter()
        .flat_map(|&(y0, y1)| {
            xs.iter().map(move |&(x0, x1)| {
                egui::Rect::from_min_max(egui::pos2(x0, y0), egui::pos2(x1, y1))
            })
        })
        .collect()
}

/// Gespeicherter Zustand eines Ansichtsfensters.
#[derive(Clone, Debug)]
pub struct ViewPane {
    /// Kamera dieses Fensters.
    pub camera: OrbitCamera,
    /// Bildschirmbereich des Fensters im letzten Bild; vor dem ersten Bild leer.
    pub rect: egui::Rect,
    /// Kameraart dieses Fensters (Ansichtszustand, nicht im Rückgängig-Verlauf).
    pub mode: CameraMode,
    /// Darstellungsstil dieses Fensters (Ansichtszustand, nicht im Rückgängig-Verlauf).
    pub style: VisualStyle,
    /// Drehpunkt des Orbits (Klick im Orbit-Werkzeug); `None`: das Ziel. Ansichtszustand.
    pub pivot: Option<planora_math::DVec3>,
}

/// Ein Fenster, wie es in einem Bild gezeichnet und befragt wird: Kamera und Bildschirmbereich.
/// Zeichnen und Wählen für ein Fenster nehmen dies (oder die Kamera allein) als Parameter, statt
/// still die aktive Kamera zu lesen; so kann jedes Fenster mit der eigenen Kamera rechnen.
#[derive(Clone, Copy, Debug)]
pub struct PaneView {
    /// Kamera des Fensters.
    pub camera: OrbitCamera,
    /// Bildschirmbereich des Fensters in diesem Bild.
    pub rect: egui::Rect,
}

/// Ausrichtung des Würfels (Würfel nach Welt) aus dem Rahmen „Vorne“ des Dokuments; ohne Rahmen
/// die Einheit (Weltachsen).
pub fn frame_quat(frame: Option<&Frame>) -> Quat {
    match frame {
        Some(f) => {
            let col = |v: DVec3| glam::Vec3::new(v.x as f32, v.y as f32, v.z as f32);
            Quat::from_mat3(&glam::Mat3::from_cols(col(f.x), col(f.y), col(f.z))).normalize()
        }
        None => Quat::IDENTITY,
    }
}

/// Die Kamera des Fensters als gespeicherte Ansicht (Ziel, Abstand, Ausrichtung, Kameraart).
pub fn view_cam(pane: &ViewPane) -> ViewCam {
    let c = &pane.camera;
    let q = c.rotation();
    ViewCam {
        target: c.target.as_dvec3(),
        distance: f64::from(c.distance),
        rotation: DQuat::from_xyzw(
            f64::from(q.x),
            f64::from(q.y),
            f64::from(q.z),
            f64::from(q.w),
        )
        .normalize(),
        mode: pane.mode,
    }
}

impl ViewPane {
    /// Setzt Ziel, Abstand, Ausrichtung und Kameraart aus einer gespeicherten Ansicht; der
    /// Drehpunkt fällt auf das Ziel zurück. Die Projektion zieht der Aufrufer nach
    /// ([`Self::sync_projection`], sie hängt vom Würfelrahmen ab).
    pub fn apply_view_cam(&mut self, cam: &ViewCam) {
        let q = cam.rotation;
        self.camera.target = cam.target.as_vec3();
        self.camera.distance = cam.distance as f32;
        self.camera.set_rotation(Quat::from_xyzw(
            q.x as f32, q.y as f32, q.z as f32, q.w as f32,
        ));
        self.mode = cam.mode;
        self.pivot = None;
    }

    /// Setzt die Projektion der Kamera aus der Kameraart. Bei „Perspektivisch mit orthogonalen
    /// Flächen“ ist sie genau dann parallel, wenn die Kamera auf eine Fläche des Würfels in seiner
    /// Ausrichtung `frame` blickt ([`frame_quat`], Spec §5.2/§5.5). Einmal je Bild für jedes
    /// Fenster, vor Eingabe und Zeichnen.
    pub fn sync_projection(&mut self, frame: Quat) {
        self.camera.projection = match self.mode {
            CameraMode::Orthographic => Projection::Orthographic,
            CameraMode::Perspective => Projection::Perspective,
            CameraMode::PerspectiveOrthoFaces => {
                if matches!(
                    current_region(&self.camera.in_frame(frame), REGION_TOLERANCE_DEG),
                    Some(CubeRegion::Face(_))
                ) {
                    Projection::Orthographic
                } else {
                    Projection::Perspective
                }
            }
        };
    }

    /// Die Sicht dieses Fensters für ein Bild.
    pub fn view(&self) -> PaneView {
        PaneView {
            camera: self.camera,
            rect: self.rect,
        }
    }
}

/// Startbelegung der vier Fenster aus der Einzelansicht `single` (Spec §5.8), noch nicht
/// eingepasst: links oben Oben, rechts oben Vorne, links unten Rechts, je orthografisch mit Ziel
/// und Abstand der Einzelansicht, Blickrichtungen im Würfelrahmen `frame`; rechts unten die
/// Einzelansicht selbst. Alle mit deren Stil.
fn start_layout(single: &ViewPane, frame: Quat) -> Vec<ViewPane> {
    let mut panes: Vec<ViewPane> = [ViewFace::Top, ViewFace::Front, ViewFace::Right]
        .into_iter()
        .map(|face| {
            let mut camera = single.camera;
            camera.set_view_framed(face, frame);
            camera.projection = Projection::Orthographic;
            ViewPane {
                camera,
                rect: egui::Rect::NOTHING,
                mode: CameraMode::Orthographic,
                style: single.style,
                pivot: None,
            }
        })
        .collect();
    panes.push(single.clone());
    panes
}

/// Übernimmt Seitenverhältnis und freies Rechteck von `from` (dieselbe Fensterlage) in `cam`.
pub(crate) fn keep_view_size(cam: &mut OrbitCamera, from: &OrbitCamera) {
    cam.aspect = from.aspect;
    cam.ndc_offset = from.ndc_offset;
    cam.visible_aspect = from.visible_aspect;
    cam.visible_height_fraction = from.visible_height_fraction;
}

/// Liste der Ansichtsfenster mit dem aktiven.
#[derive(Clone, Debug)]
pub struct ViewPanes {
    panes: Vec<ViewPane>,
    /// Immer `< panes.len()`.
    active: usize,
    /// Die Einzelansicht vor dem Aufteilen (für „Ansichten zurücksetzen“); `None` mit einem
    /// Fenster.
    single: Option<ViewPane>,
    /// „Ansichten synchronisieren“ (Spec §5.8): Schwenken und Zoomen im aktiven Fenster wirken
    /// auf alle ([`Self::sync_from_active`]). Ansichtszustand je Tab.
    pub synchronized: bool,
}

impl ViewPanes {
    /// Ein einziges Fenster mit dieser Kamera.
    pub fn single(camera: OrbitCamera) -> ViewPanes {
        ViewPanes {
            panes: vec![ViewPane {
                camera,
                rect: egui::Rect::NOTHING,
                mode: CameraMode::default(),
                style: VisualStyle::default(),
                pivot: None,
            }],
            active: 0,
            single: None,
            synchronized: false,
        }
    }

    /// Teilt die Einzelansicht in vier Fenster (Spec §5.8): links oben Oben, rechts oben Vorne,
    /// links unten Rechts, je orthografisch mit Ziel und Abstand der Einzelansicht, danach `fit`;
    /// rechts unten Kamera und Kameraart der Einzelansicht. Alle mit deren Stil; aktiv ist das
    /// Fenster rechts unten. Die Blickrichtungen gelten im Würfelrahmen `frame`
    /// ([`frame_quat`]). Die Einzelansicht wird gemerkt ([`Self::single_view`]). Mit schon vier
    /// Fenstern nichts.
    pub fn split_four(&mut self, frame: Quat, mut fit: impl FnMut(&mut OrbitCamera)) {
        if self.panes.len() != 1 {
            return;
        }
        let single = self.panes[0].clone();
        // Größe eines Viertels aus dem letzten Bild, damit `fit` mit dem richtigen
        // Seitenverhältnis rechnet; das freie Rechteck setzt das nächste Bild.
        let quarter = single
            .rect
            .is_positive()
            .then(|| pane_rects(single.rect, 4)[0]);
        let mut panes = start_layout(&single, frame);
        for pane in &mut panes[..3] {
            if let Some(q) = quarter {
                pane.camera.clear_visible();
                pane.camera.set_viewport(q.width(), q.height());
            }
            fit(&mut pane.camera);
        }
        self.panes = panes;
        self.active = 3;
        self.single = Some(single);
    }

    /// Nach einem Schwenken oder Zoomen des aktiven Fensters (Kamera vorher `before`): Mit
    /// [`Self::synchronized`] verschiebt jedes andere Fenster sein Ziel um denselben Weltvektor
    /// und ändert seinen Abstand um denselben Faktor. Drehen wird nie übertragen.
    pub fn sync_from_active(&mut self, before: &OrbitCamera) {
        if !self.synchronized || self.panes.len() < 2 {
            return;
        }
        let now = self.panes[self.active].camera;
        let shift = now.target - before.target;
        let ratio = if before.distance > 0.0 {
            now.distance / before.distance
        } else {
            1.0
        };
        if !ratio.is_finite() || (shift == glam::Vec3::ZERO && ratio == 1.0) {
            return;
        }
        for (i, pane) in self.panes.iter_mut().enumerate() {
            if i != self.active {
                pane.camera.target += shift;
                // Dieselben Grenzen wie `OrbitCamera::zoom`.
                pane.camera.distance = (pane.camera.distance * ratio).clamp(0.01, 1.0e6);
            }
        }
    }

    /// „Ansichten zurücksetzen“ mit vier Fenstern: die Startbelegung wie [`Self::split_four`]
    /// aus der gemerkten Einzelansicht, alle mit `fit` eingepasst; aktiv rechts unten. Mit einem
    /// Fenster nichts (das macht [`crate::state::AppState::reset_views`]).
    pub fn reset(&mut self, frame: Quat, mut fit: impl FnMut(&mut OrbitCamera)) {
        if self.panes.len() == 1 {
            return;
        }
        let single = self
            .single
            .clone()
            .unwrap_or_else(|| self.panes[self.panes.len() - 1].clone());
        // Jedes Fenster behält seine Lage und Bildgröße (aus dem letzten Bild), damit `fit` mit
        // dem richtigen Seitenverhältnis und freien Rechteck rechnet.
        let old = std::mem::take(&mut self.panes);
        let mut panes = start_layout(&single, frame);
        for (pane, was) in panes.iter_mut().zip(&old) {
            pane.rect = was.rect;
            keep_view_size(&mut pane.camera, &was.camera);
            fit(&mut pane.camera);
            // Der Drehpunkt gehörte zur alten Ansicht.
            pane.pivot = None;
        }
        self.panes = panes;
        self.active = 3;
    }

    /// Zurück zur Einzelansicht: nur das aktive Fenster bleibt.
    pub fn join(&mut self) {
        if self.panes.len() == 1 {
            return;
        }
        let keep = self.panes.swap_remove(self.active);
        self.panes = vec![keep];
        self.active = 0;
        self.single = None;
    }

    /// Die Einzelansicht vor dem Aufteilen; `None` mit einem Fenster.
    pub fn single_view(&self) -> Option<&ViewPane> {
        self.single.as_ref()
    }

    /// Das Fenster, dessen Rechteck (aus dem letzten Bild) `p` enthält; auf einer Trennlinie
    /// keines.
    pub fn pane_at(&self, p: egui::Pos2) -> Option<usize> {
        self.panes.iter().position(|v| v.rect.contains(p))
    }

    /// Macht das Fenster `i` aktiv; ein Index außerhalb der Liste ändert nichts.
    pub fn set_active(&mut self, i: usize) {
        if i < self.panes.len() {
            self.active = i;
        }
    }

    /// Das aktive Fenster.
    pub fn active(&self) -> &ViewPane {
        &self.panes[self.active]
    }

    /// Das aktive Fenster, schreibend.
    pub fn active_mut(&mut self) -> &mut ViewPane {
        &mut self.panes[self.active]
    }

    /// Index des aktiven Fensters.
    pub fn active_index(&self) -> usize {
        self.active
    }

    /// Alle Fenster.
    pub fn panes(&self) -> &[ViewPane] {
        &self.panes
    }

    /// Alle Fenster, schreibend.
    pub fn panes_mut(&mut self) -> &mut [ViewPane] {
        &mut self.panes
    }
}
