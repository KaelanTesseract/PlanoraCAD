//! Auswahlfilter, Priorität und Auswahlwerkzeug der 3D-Ansicht (TP 8, Spec §4, §5.4, §5.5).
//! Gilt je App-Sitzung für alle Tabs, wird nicht gespeichert und steht nie im Rückgängig.

use crate::state::PickFilter;
use planora_render::Pick;

/// Auswahlwerkzeug (Fusion: Fenster, Freihand, Malen).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SelectTool {
    #[default]
    Window,
    Freehand,
    Paint,
}

/// Auswahlfilter wie in Fusion („Auswahlfilter“): was ein Klick oder Fenster treffen darf.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SelectFilter {
    /// „Durch alles wählen“: auch Verdecktes (wirkt nur beim Fenster).
    pub through: bool,
    pub bodies: bool,
    pub body_edges: bool,
    pub body_faces: bool,
    pub body_vertices: bool,
    pub canvas: bool,
    pub mesh_bodies: bool,
    pub sketch_curves: bool,
    pub sketch_points: bool,
    /// Konstruktionsgeometrie: Ebenen, Achsen und Punkte.
    pub construction: bool,
}

impl Default for SelectFilter {
    /// Alles an außer „Durch alles wählen“.
    fn default() -> Self {
        SelectFilter {
            through: false,
            bodies: true,
            body_edges: true,
            body_faces: true,
            body_vertices: true,
            canvas: true,
            mesh_bodies: true,
            sketch_curves: true,
            sketch_points: true,
            construction: true,
        }
    }
}

impl SelectFilter {
    /// „Alles auswählen“: alle Arten an; „Durch alles wählen“ bleibt wie es ist.
    pub fn all_on(&mut self) {
        *self = SelectFilter {
            through: self.through,
            ..SelectFilter::default()
        };
    }

    /// Alle Arten aus (`through` bleibt).
    fn all_off(&self) -> SelectFilter {
        SelectFilter {
            through: self.through,
            bodies: false,
            body_edges: false,
            body_faces: false,
            body_vertices: false,
            canvas: false,
            mesh_bodies: false,
            sketch_curves: false,
            sketch_points: false,
            construction: false,
        }
    }

    /// Der Filter für die Trefferprüfung. Ist nur „Körper“ an (ohne Flächen und Kanten),
    /// liefern Flächen und Kanten den Treffer, den [`Self::resolve`] zum Körper macht;
    /// ausgeschaltete Flächen verdecken weiter, was hinter ihnen liegt.
    pub fn to_pick_filter(&self) -> PickFilter {
        PickFilter {
            planes: self.construction,
            vertices: self.body_vertices,
            edges: self.body_edges || (self.bodies && !self.body_faces),
            faces: self.body_faces || self.bodies,
            sketch_points: self.sketch_points,
            sketch_curves: self.sketch_curves,
            axes: self.construction,
            points: self.construction,
            ucs: self.construction,
            ucs_axes: false,
        }
    }
}

impl SelectFilter {
    /// Macht aus einem Treffer von [`Self::to_pick_filter`] das, was gewählt wird: Flächen und
    /// Kanten, deren Art aus ist, aber bei „Körper“ an, werden zum ganzen Körper; sonst fällt
    /// der Treffer weg (er hat nur verdeckt).
    pub fn resolve(&self, pick: Pick) -> Option<Pick> {
        let (body, allowed) = match pick {
            Pick::Face(f) => (f.body, self.body_faces),
            Pick::Edge(e) => (e.body, self.body_edges),
            _ => return Some(pick),
        };
        if allowed {
            Some(pick)
        } else if self.bodies {
            Some(Pick::Body(body))
        } else {
            None
        }
    }
}

/// Auswahlpriorität (Fusion: „Auswahlpriorität“): immer nur eine.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Priority {
    Body,
    Face,
    Edge,
}

/// Auswahlwerkzeug, Filter und Priorität zusammen: ein Wert je App-Sitzung.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SelectionTools {
    pub tool: SelectTool,
    pub filter: SelectFilter,
    pub priority: Option<Priority>,
    /// Die Filter vor dem Einschalten der Priorität.
    pub saved: Option<SelectFilter>,
}

impl SelectionTools {
    /// Schaltet die Priorität um: dieselbe erneut hebt sie auf und stellt die Filter von vorher
    /// wieder her (Änderungen von Hand dazwischen gehen verloren); eine andere merkt die Filter
    /// (falls noch keine Priorität lief) und schaltet nur den passenden Filter an.
    pub fn set_priority(&mut self, priority: Option<Priority>) {
        if priority == self.priority {
            // Gleiche erneut oder `None` ohne Priorität: aufheben.
            if self.priority.is_some() {
                self.clear_priority();
            }
            return;
        }
        let Some(p) = priority else {
            self.clear_priority();
            return;
        };
        let base = self.saved.unwrap_or(self.filter);
        self.saved = Some(base);
        let mut f = base.all_off();
        match p {
            Priority::Body => f.bodies = true,
            Priority::Face => f.body_faces = true,
            Priority::Edge => f.body_edges = true,
        }
        self.filter = f;
        self.priority = Some(p);
    }

    fn clear_priority(&mut self) {
        if let Some(saved) = self.saved.take() {
            // „Durch alles wählen“ ist keine Art und gehört nicht zur Priorität.
            self.filter = SelectFilter {
                through: self.filter.through,
                ..saved
            };
        }
        self.priority = None;
    }

    pub fn select_tool(&mut self, tool: SelectTool) {
        self.tool = tool;
    }
}
