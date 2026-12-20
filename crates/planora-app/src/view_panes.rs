//! Fensterliste der 3D-Ansicht (TP 8 E2). Jedes Fenster hat seine eigene Kamera; vorerst gibt
//! es genau eines, die Liste wächst mit den Mehrfenster-Ansichten.

use crate::viewport::REGION_TOLERANCE_DEG;
use planora_feature::CameraMode;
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

impl ViewPane {
    /// Setzt die Projektion der Kamera aus der Kameraart. Bei „Perspektivisch mit orthogonalen
    /// Flächen“ ist sie genau dann parallel, wenn die Kamera auf eine Fläche blickt. Einmal je
    /// Bild für jedes Fenster, vor Eingabe und Zeichnen.
    pub fn sync_projection(&mut self) {
        self.camera.projection = match self.mode {
            CameraMode::Orthographic => Projection::Orthographic,
            CameraMode::Perspective => Projection::Perspective,
            CameraMode::PerspectiveOrthoFaces => {
                if matches!(
                    current_region(&self.camera, REGION_TOLERANCE_DEG),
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
