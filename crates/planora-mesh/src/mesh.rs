use planora_kernel::{Edge, Face, Id};
use planora_math::{DVec2, DVec3};

/// Dreiecksnetz eines Körpers. Jede Fläche besitzt eigene Eckpunkte (kein Teilen über Flächen
/// hinweg), damit Normalen und Zuordnung zur Fläche eindeutig bleiben.
#[derive(Clone, Debug, Default)]
pub struct Mesh {
    pub positions: Vec<DVec3>,
    pub normals: Vec<DVec3>,
    /// Flächenparameter `(u, v)` je Eintrag in `positions`: genau die Werte, mit denen die
    /// Vernetzung Punkt und Normale gerechnet hat (Ebenen: `(p - origin)·x` und `·y` des
    /// Flächenrahmens). Leer bei Netzkörpern (Anzeigenetz), obwohl dort ein `face_ranges`-Eintrag
    /// existiert.
    pub uvs: Vec<DVec2>,
    pub indices: Vec<u32>,
    pub face_ranges: Vec<FaceRange>,
    /// Die sichtbaren und wählbaren Kanten. Meist steht jede an ihrem Kantenindex; bei modellierten
    /// Gewinden fehlen die Nähte ([`Self::seam_lines`]), dann nur Zugriff über [`Mesh::line`].
    pub edge_lines: Vec<EdgeLine>,
    /// Nähte zwischen den Abschnitten modellierter Gewindeflächen
    /// ([`planora_kernel::thread_form::thread_seams`]): Rand der Dreiecke, aber keine Kante der
    /// Ansicht.
    pub seam_lines: Vec<EdgeLine>,
    /// Flächen, auf denen die Sehnentoleranz nicht überall garantiert ist, weil eine Grenze der
    /// Verfeinerung (Rundenzahl, Punktzahl) erreicht wurde. Das Netz ist trotzdem geschlossen und
    /// brauchbar, nur gröber als verlangt; leer im Normalfall.
    pub inexact_faces: Vec<Id<Face>>,
}

impl Mesh {
    /// Der Linienzug der Kante `edge`, auch wenn sie eine Naht ist. `None` für eine Kante eines
    /// anderen Körpers.
    pub fn line(&self, edge: Id<Edge>) -> Option<&EdgeLine> {
        let at_index = self.edge_lines.get(edge.index());
        at_index.filter(|l| l.edge.is_same(edge)).or_else(|| {
            let mut all = self.edge_lines.iter().chain(&self.seam_lines);
            all.find(|l| l.edge.is_same(edge))
        })
    }
}

/// Indexbereich `first_index .. first_index + index_count` gehört zu `face`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FaceRange {
    pub face: Id<Face>,
    pub first_index: u32,
    pub index_count: u32,
}

/// Linienzug einer Kante für die Darstellung.
#[derive(Clone, Debug)]
pub struct EdgeLine {
    pub edge: Id<Edge>,
    pub points: Vec<DVec3>,
    /// Flächen, an die die Kante grenzt (ohne Wiederholung; eine Naht nennt ihre Fläche einmal).
    /// Leer bei Kanten ohne bekannte Topologie (Netzkörper, Überlagerungen).
    pub faces: Vec<Id<Face>>,
}

#[derive(Clone, Copy, Debug)]
pub struct TessellationOptions {
    /// Größte erlaubte Abweichung der Sehne vom Kreisbogen in Millimetern.
    pub chord_tolerance: f64,
}

impl Default for TessellationOptions {
    fn default() -> Self {
        Self {
            chord_tolerance: 0.01,
        }
    }
}
