//! Fensterliste der 3D-Ansicht (TP 8 E2). Jedes Fenster hat seine eigene Kamera; vorerst gibt
//! es genau eines, die Liste wächst mit den Mehrfenster-Ansichten.

use planora_render::OrbitCamera;

/// Gespeicherter Zustand eines Ansichtsfensters.
#[derive(Clone, Debug)]
pub struct ViewPane {
    /// Kamera dieses Fensters.
    pub camera: OrbitCamera,
    /// Bildschirmbereich des Fensters im letzten Bild; vor dem ersten Bild leer.
    pub rect: egui::Rect,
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
