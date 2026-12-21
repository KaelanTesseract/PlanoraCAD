//! Fensterliste der 3D-Ansicht (TP 8 E2). Jedes Fenster hat seine eigene Kamera; vorerst gibt
//! es genau eines, die Liste wächst mit den Mehrfenster-Ansichten.

use crate::viewport::REGION_TOLERANCE_DEG;
use glam::Quat;
use planora_feature::{CameraMode, ViewCam};
use planora_math::{DQuat, DVec3, Frame};
use planora_render::{CubeRegion, OrbitCamera, Projection, VisualStyle, current_region};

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

/// Liste der Ansichtsfenster mit dem aktiven.
#[derive(Clone, Debug)]
pub struct ViewPanes {
    panes: Vec<ViewPane>,
    active: usize,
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
