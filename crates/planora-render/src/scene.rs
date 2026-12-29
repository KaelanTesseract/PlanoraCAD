use crate::cap::BodyRange;
use bytemuck::{Pod, Zeroable};
use glam::Vec3;
use planora_feature::{FeatureId, StandardPlane, UcsPart};
use planora_kernel::{Edge, Face, Id};
use planora_material::Gloss;
use planora_mesh::Mesh;
use planora_sketch::model::{CurveId, PointId};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FaceRef {
    pub body: usize,
    pub face: Id<Face>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct EdgeRef {
    pub body: usize,
    pub edge: Id<Edge>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Pick {
    Face(FaceRef),
    Edge(EdgeRef),
    /// Konstruktionsebene (Skizzen 6); gezeichnet als Overlay der App, nicht in der Szene.
    Plane(FeatureId),
    /// Konstruktionsachse (TP 5c); gezeichnet als Overlay der App, nicht in der Szene.
    Axis(FeatureId),
    /// Konstruktionspunkt (TP 7 E2); gezeichnet als Overlay der App (Kreis mit Mittelpunkt in
    /// Bildschirmgröße), nicht in der Szene.
    Point(FeatureId),
    /// Benutzerkoordinatensystem (TP 7 E3); gezeichnet als Overlay der App (Dreibein in
    /// Bildschirmgröße), nicht in der Szene.
    Ucs(FeatureId),
    /// Eingeblendetes Kind eines Benutzerkoordinatensystems (Ursprung, Achse oder Ebene);
    /// gezeichnet wie die eigene Konstruktionsgeometrie.
    UcsPart(FeatureId, UcsPart),
    /// Eckpunkt eines Körpers: Anfang (`end == false`) oder Ende der Kante `edge`. Wählbar in
    /// der normalen Auswahl (Filter „Körperecken“, TP 8) und bei der Punktwahl („Ebene durch drei
    /// Punkte“).
    Vertex {
        body: usize,
        edge: Id<Edge>,
        end: bool,
    },
    /// Kurve einer fertigen Skizze in der 3D-Ansicht (Skizzen 12). Wählbar und hervorgehoben,
    /// aber nur die Skizze, nie ein Körper.
    SketchCurve {
        sketch: FeatureId,
        curve: CurveId,
    },
    /// Punkt einer fertigen Skizze in der 3D-Ansicht (Skizzen 12).
    SketchPoint {
        sketch: FeatureId,
        point: PointId,
    },
    /// Ganzer Körper (TP 8): färbt alle seine Flächen mit der Auswahlfarbe.
    Body(usize),
    /// Grundebene des Ursprungs (TP 8).
    OriginPlane(StandardPlane),
    /// Canvas-Feature (TP 8).
    Canvas(FeatureId),
}

/// Hervorhebung der Szene: ein Element unter dem Zeiger und die Menge der gewählten Elemente.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Highlight {
    pub hover: Option<Pick>,
    pub selected: Arc<[Pick]>,
    /// Weitere Elemente in der Hover-Farbe: die Vorschau einer laufenden Fenster-, Freihand- oder
    /// Malauswahl (TP 8).
    pub previews: Arc<[Pick]>,
}

impl Highlight {
    /// Hervorhebung mit höchstens einem gewählten Element.
    pub fn single(hover: Option<Pick>, selected: Option<Pick>) -> Self {
        Self {
            hover,
            selected: selected.into_iter().collect(),
            previews: Arc::from([]),
        }
    }

    /// Wird `pick` in der Hover-Farbe gezeichnet (unter dem Zeiger oder in der Vorschau)?
    pub fn is_hovered(&self, pick: &Pick) -> bool {
        self.hover == Some(*pick) || self.previews.contains(pick)
    }

    /// Gehört `pick` zur Auswahl?
    pub fn is_selected(&self, pick: &Pick) -> bool {
        self.selected.contains(pick)
    }
}

/// Eine gezeichnete Ecke: Kante, Ende (`true`: Endpunkt), Farbe.
type VertexMark = (Id<Edge>, bool, [f32; 4]);

/// [`Highlight`] und Markierung als Mengen, einmal vor dem Aufbau der Szene gebildet: Auswahl,
/// Markierung und Vorschau können tausende Elemente haben (Fenster über ein großes Modell), die
/// Abfrage je Fläche und Kante bleibt dann konstant statt linear (Abschlussprüfung TP 8).
pub(crate) struct HighlightSets {
    /// Auswahl und Markierung (Auswahlfarbe).
    selected: std::collections::HashSet<Pick>,
    /// Element unter dem Zeiger und Vorschau (Hover-Farbe).
    hovered: std::collections::HashSet<Pick>,
    /// Gewählte und gezeigte Ecken je Körper: Kante, Ende, Farbe (Auswahl vor Hover).
    vertices: std::collections::HashMap<usize, Vec<VertexMark>>,
}

impl HighlightSets {
    pub(crate) fn new(highlight: &Highlight, marked: &[Pick], palette: &Palette) -> Self {
        let selected: std::collections::HashSet<Pick> = highlight
            .selected
            .iter()
            .chain(marked.iter())
            .copied()
            .collect();
        let hovered: std::collections::HashSet<Pick> = highlight
            .hover
            .iter()
            .chain(highlight.previews.iter())
            .copied()
            .collect();
        let mut vertices: std::collections::HashMap<usize, Vec<_>> = Default::default();
        let marks = highlight
            .selected
            .iter()
            .map(|p| (p, palette.edge_selected))
            .chain(
                highlight
                    .hover
                    .iter()
                    .chain(highlight.previews.iter())
                    .map(|p| (p, palette.edge_hover)),
            );
        for (pick, color) in marks {
            if let Pick::Vertex { body, edge, end } = *pick {
                vertices.entry(body).or_default().push((edge, end, color));
            }
        }
        HighlightSets {
            selected,
            hovered,
            vertices,
        }
    }

    fn is_selected(&self, pick: &Pick) -> bool {
        self.selected.contains(pick)
    }

    fn is_hovered(&self, pick: &Pick) -> bool {
        self.hovered.contains(pick)
    }
}

/// Farben in sRGB-Werten (0..1); egui zeichnet ohne zusätzliche Gamma-Umrechnung.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    pub face_base: [f32; 4],
    pub face_hover: [f32; 4],
    pub face_selected: [f32; 4],
    pub edge_base: [f32; 4],
    /// Kanten ohne Hervorhebung in den Drahtkörper-Stilen: dort liegt der Fensterhintergrund
    /// dahinter, nicht die Fläche (Handtest TP 8 E2).
    pub edge_wire: [f32; 4],
    pub edge_hover: [f32; 4],
    pub edge_selected: [f32; 4],
    pub grid: [f32; 4],
    /// Jede fünfte Rasterlinie (kräftiger als `grid`).
    pub grid_major: [f32; 4],
    pub axis_x: [f32; 4],
    pub axis_y: [f32; 4],
    pub axis_z: [f32; 4],
}

impl Palette {
    pub fn dark() -> Self {
        Self {
            face_base: [0.62, 0.68, 0.78, 1.0],
            face_hover: [0.45, 0.72, 1.0, 1.0],
            face_selected: [1.0, 0.62, 0.20, 1.0],
            edge_base: [0.06, 0.07, 0.09, 1.0],
            edge_wire: [0.86, 0.88, 0.92, 1.0],
            edge_hover: [0.30, 0.80, 1.0, 1.0],
            edge_selected: [1.0, 0.55, 0.10, 1.0],
            grid: [0.24, 0.26, 0.30, 1.0],
            grid_major: [0.40, 0.43, 0.49, 1.0],
            axis_x: [0.85, 0.28, 0.28, 1.0],
            axis_y: [0.35, 0.75, 0.35, 1.0],
            axis_z: [0.30, 0.50, 0.95, 1.0],
        }
    }

    pub fn light() -> Self {
        Self {
            face_base: [0.70, 0.76, 0.86, 1.0],
            face_hover: [0.40, 0.65, 0.95, 1.0],
            face_selected: [0.95, 0.55, 0.15, 1.0],
            edge_base: [0.12, 0.13, 0.16, 1.0],
            edge_wire: [0.12, 0.13, 0.16, 1.0],
            edge_hover: [0.10, 0.50, 0.85, 1.0],
            edge_selected: [0.90, 0.45, 0.05, 1.0],
            grid: [0.78, 0.80, 0.84, 1.0],
            grid_major: [0.60, 0.63, 0.69, 1.0],
            axis_x: [0.80, 0.20, 0.20, 1.0],
            axis_y: [0.25, 0.65, 0.25, 1.0],
            axis_z: [0.20, 0.40, 0.90, 1.0],
        }
    }

    /// Gedämpfte Farben für den Hintergrund des Skizzen-Modus: Flächen- und Kantenfarben zu
    /// [`DIM_AMOUNT`] in Richtung Mittelgrau gemischt, Raster und Achsen bleiben.
    pub fn dimmed(&self) -> Palette {
        let mix = Self::dim_color;
        Palette {
            face_base: mix(self.face_base),
            face_hover: mix(self.face_hover),
            face_selected: mix(self.face_selected),
            edge_base: mix(self.edge_base),
            edge_wire: mix(self.edge_wire),
            edge_hover: mix(self.edge_hover),
            edge_selected: mix(self.edge_selected),
            ..*self
        }
    }
}

impl Palette {
    /// Eine Farbe so gedämpft wie in [`Palette::dimmed`] (für Körperfarben im Skizzen-Modus).
    pub fn dim_color(c: [f32; 4]) -> [f32; 4] {
        let m = |v: f32| (DIM_GREY + (v - DIM_GREY) * (1.0 - DIM_AMOUNT)).clamp(0.0, 1.0);
        [m(c[0]), m(c[1]), m(c[2]), c[3]]
    }

    /// Ein Glanzwert so gedämpft wie die Farben in [`Palette::dimmed`]: im Skizzen-Modus
    /// treten auch die Glanzlichter der Körper zurück (Matt bleibt 0).
    pub fn dim_gloss(g: f32) -> f32 {
        (g * (1.0 - DIM_AMOUNT)).clamp(0.0, 1.0)
    }
}

/// Glanzwert je Ecke zur Glanzstufe eines Materials oder Erscheinungsbilds (0 = kein
/// Glanzlicht, 1 = volles Glanzlicht). Stärke und Schärfe des Glanzlichts folgen im Shader
/// (`fs_face`) diesem Wert.
pub fn gloss_value(g: Gloss) -> f32 {
    match g {
        Gloss::Matte => 0.0,
        Gloss::Satin => 0.35,
        Gloss::Glossy => 1.0,
    }
}

/// Farbe (sRGB, RGBA) und Glanzwert ([`gloss_value`]) einer Quelle des Aussehens.
pub type Look = ([f32; 4], f32);

/// Aussehen eines Körpers in der Szene (Spec Erscheinungsbild §8). `base` gilt für alle Flächen
/// (`None`: `Palette::face_base` ohne Glanz), ein Eintrag in `faces` ersetzt es für diese Fläche.
/// Flächen, die das Netz nicht kennt, bleiben ohne Wirkung. Hervorhebungen gehen vor.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BodyStyle {
    pub base: Option<Look>,
    pub faces: Vec<(Id<Face>, [f32; 4], f32)>,
    /// Offener oder gekürzt angezeigter Netzkörper: der Querschnitt blendet ihn nur aus und füllt
    /// ihn nie ([`BodyRange::cap`]).
    pub no_cap: bool,
    /// Bei bündigen Flächen vor den anderen Körpern (das rote Werkzeug beim Abziehen).
    pub front: bool,
    /// Kantenfarbe je Kante (etwa rote scharfe Kanten der Minimalradius-Analyse). Auswahl,
    /// Markierung und Hover gehen vor; ohne Eintrag gilt `palette.edge_base`.
    pub edges: Vec<(Id<Edge>, [f32; 4])>,
    /// Eigene Hervorhebungsfarbe gewählter oder markierter Flächen statt
    /// `palette.face_selected` (Teilungswerkzeug und zu teilende Flächen bei „Fläche teilen“).
    /// Ohne Markierung wirkt sie nicht.
    pub marks: Vec<(Id<Face>, [f32; 4])>,
}

impl BodyStyle {
    fn mark_of(&self, face: Id<Face>) -> Option<[f32; 4]> {
        self.marks.iter().find(|m| m.0 == face).map(|m| m.1)
    }

    /// Stil aus den Quellen in ihrem Vorrang: Flächen-Überschreibungen vor der Körper-
    /// Überschreibung `body` vor dem Material `material` vor dem Graublau der Palette.
    pub fn layered(
        material: Option<Look>,
        body: Option<Look>,
        faces: Vec<(Id<Face>, [f32; 4], f32)>,
    ) -> BodyStyle {
        BodyStyle {
            base: body.or(material),
            faces,
            no_cap: false,
            front: false,
            edges: Vec::new(),
            marks: Vec::new(),
        }
    }

    /// Der Stil im Skizzen-Modus: Farben wie [`Palette::dim_color`], Glanz wie
    /// [`Palette::dim_gloss`].
    pub fn dimmed(&self) -> BodyStyle {
        let dim = |(c, g): Look| (Palette::dim_color(c), Palette::dim_gloss(g));
        BodyStyle {
            base: self.base.map(dim),
            faces: self
                .faces
                .iter()
                .map(|&(f, c, g)| {
                    let (c, g) = dim((c, g));
                    (f, c, g)
                })
                .collect(),
            no_cap: self.no_cap,
            front: self.front,
            // Kantenfarben bleiben auch im Skizzen-Modus unverändert.
            edges: self.edges.clone(),
            marks: self.marks.clone(),
        }
    }
}

/// Grauwert, zu dem `Palette::dimmed` die Farben mischt.
const DIM_GREY: f32 = 0.5;
/// Anteil der Mischung zum Grau in `Palette::dimmed` (60 %).
const DIM_AMOUNT: f32 = 0.6;

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct FaceVertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub color: [f32; 4],
    /// Glanzwert 0..1 ([`gloss_value`]); 0 heißt kein Glanzlicht (auch bei Hervorhebung).
    pub gloss: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct LineVertex {
    pub position: [f32; 3],
    pub color: [f32; 4],
}

/// Fertig aufbereitete Daten für die Grafikkarte.
#[derive(Clone, Debug, Default)]
pub struct SceneData {
    pub face_vertices: Vec<FaceVertex>,
    pub face_indices: Vec<u32>,
    /// Linienliste: je zwei aufeinanderfolgende Einträge bilden eine Linie.
    pub line_vertices: Vec<LineVertex>,
    /// Ein Eintrag je gezeichnetem Körper in Körperreihenfolge; leere Netze (ausgeblendete
    /// Körper) fehlen, [`BodyRange::body`] bleibt der Index in der Körperliste.
    pub bodies: Vec<BodyRange>,
    /// Je Körper mit Kanten sein Index und der Bereich seiner `line_vertices`, lückenlos in
    /// Pufferreihenfolge.
    pub line_ranges: Vec<(usize, std::ops::Range<u32>)>,
    /// Farbe der Kanten ohne Hervorhebung ([`Palette::edge_base`]) …
    pub edge_base: [f32; 4],
    /// … und die, die ein Fenster im Drahtkörper-Stil statt ihrer zeichnet
    /// ([`Palette::edge_wire`]). Die Szene teilen sich Fenster mit verschiedenen Stilen, darum
    /// tauscht erst der Shader.
    pub edge_wire: [f32; 4],
    /// Bereiche von `face_indices` gewählter und überfahrener Flächen mit der Farbe ihres
    /// Umrisses im Drahtkörper ([`crate::silhouette`]).
    pub outline_marks: Vec<(std::ops::Range<u32>, [f32; 4])>,
}

fn p3(p: planora_math::DVec3) -> [f32; 3] {
    [p.x as f32, p.y as f32, p.z as f32]
}

/// Hüllquader der Punkte in `f32` (leer: umgekehrter Quader aus `MAX`/`MIN`).
fn bounds(points: &[planora_math::DVec3]) -> (Vec3, Vec3) {
    points.iter().fold(
        (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)),
        |(lo, hi), p| {
            let p = Vec3::from(p3(*p));
            (lo.min(p), hi.max(p))
        },
    )
}

/// Aussehen der Fläche `face` von Körper `body` ohne Hervorhebung (Flächen-Überschreibung vor
/// `style.base` vor `palette.face_base` ohne Glanz) und die Hervorhebungsfarbe, falls die Fläche
/// gewählt, markiert (beides `face_selected` bzw. [`BodyStyle::marks`]) oder unter dem Mauszeiger ist (`face_hover`).
pub(crate) fn face_look(
    body: usize,
    face: Id<Face>,
    sets: &HighlightSets,
    style: &BodyStyle,
    palette: &Palette,
) -> (Look, Option<[f32; 4]>) {
    let look = match style.faces.iter().find(|f| f.0 == face) {
        Some(&(_, c, g)) => (c, g),
        None => style.base.unwrap_or((palette.face_base, 0.0)),
    };
    let this = Pick::Face(FaceRef { body, face });
    let mark = if sets.is_selected(&this) || sets.is_selected(&Pick::Body(body)) {
        Some(style.mark_of(face).unwrap_or(palette.face_selected))
    } else if sets.is_hovered(&this) || sets.is_hovered(&Pick::Body(body)) {
        Some(palette.face_hover)
    } else {
        None
    };
    (look, mark)
}

/// Kanten, die im Drahtkörper wegen einer gewählten oder überfahrenen Fläche des Körpers `body`
/// leuchten, mit ihrer Farbe (Auswahl vor Hover). Eine Kante leuchtet, wenn eine ihrer
/// angrenzenden Flächen ([`planora_mesh::EdgeLine::faces`]) oder der ganze Körper gewählt bzw.
/// überfahren ist: je Kante nur ein paar Mengen-Abfragen, unabhängig von der Netzgröße.
fn face_highlight_edges(
    body: usize,
    mesh: &Mesh,
    sets: &HighlightSets,
    style: &BodyStyle,
    palette: &Palette,
) -> std::collections::HashMap<Id<Edge>, [f32; 4]> {
    let whole = Pick::Body(body);
    let (body_selected, body_hovered) = (sets.is_selected(&whole), sets.is_hovered(&whole));
    let mut out = std::collections::HashMap::new();
    for line in &mesh.edge_lines {
        let of = |f: &Id<Face>| Pick::Face(FaceRef { body, face: *f });
        let chosen = line.faces.iter().find(|f| sets.is_selected(&of(f)));
        let color = if body_selected || chosen.is_some() {
            let own = chosen.and_then(|f| style.mark_of(*f));
            own.unwrap_or(palette.edge_selected)
        } else if body_hovered || line.faces.iter().any(|f| sets.is_hovered(&of(f))) {
            palette.edge_hover
        } else {
            continue;
        };
        out.insert(line.edge, color);
    }
    out
}

/// Baut die Szene aus allen Körpern. Raster und Achsen gehören nicht dazu: sie folgen der
/// Kamera und kommen je Bild aus [`crate::grid_lines`].
pub fn build_scene(meshes: &[&Mesh], highlight: &Highlight, palette: &Palette) -> SceneData {
    build_scene_marked(meshes, highlight, &[], palette)
}

/// Wie [`build_scene`]; `marked` (Mehrfachauswahl) bekommen die Farbe der Auswahl.
pub fn build_scene_marked(
    meshes: &[&Mesh],
    highlight: &Highlight,
    marked: &[Pick],
    palette: &Palette,
) -> SceneData {
    build_scene_styled(meshes, highlight, marked, &[], palette)
}

/// Wie [`build_scene_marked`]; `styles[body]` bestimmt Farbe und Glanz der Flächen dieses
/// Körpers ([`BodyStyle`]), ein fehlender Eintrag heißt: `palette.face_base` ohne Glanz.
/// Auswahl, Markierung und Hover gehen vor und zeichnen ohne Glanz, damit sie klar erkennbar
/// bleiben.
pub fn build_scene_styled(
    meshes: &[&Mesh],
    highlight: &Highlight,
    marked: &[Pick],
    styles: &[BodyStyle],
    palette: &Palette,
) -> SceneData {
    build_scene_view(meshes, highlight, marked, styles, palette, false)
}

/// Wie [`build_scene_styled`]. Mit `wireframe` (Drahtkörper-Stil des Fensters: die Flächen sind
/// unsichtbar, sie schreiben nur Tiefe) färben Auswahl, Markierung und Hover einer Fläche (oder
/// eines ganzen Körpers) deren Kanten in der Auswahl- bzw. Hoverfarbe; die Fläche selbst sähe man
/// nicht. Auswahl geht vor Hover, wie bei den Flächen.
pub fn build_scene_view(
    meshes: &[&Mesh],
    highlight: &Highlight,
    marked: &[Pick],
    styles: &[BodyStyle],
    palette: &Palette,
    wireframe: bool,
) -> SceneData {
    let mut scene = SceneData {
        edge_base: palette.edge_base,
        edge_wire: palette.edge_wire,
        ..SceneData::default()
    };
    let plain = BodyStyle::default();
    let sets = HighlightSets::new(highlight, marked, palette);

    for (body, mesh) in meshes.iter().enumerate() {
        // Alle Eckpunkte der Szene müssen mit `u32` adressierbar bleiben.
        let fits = scene
            .face_vertices
            .len()
            .checked_add(mesh.positions.len())
            .is_some_and(|n| n <= u32::MAX as usize);
        let (true, Ok(vertex_base)) = (fits, u32::try_from(scene.face_vertices.len())) else {
            eprintln!("Warning: scene too large, body {} is not drawn", body + 1);
            continue;
        };
        let style = styles.get(body).unwrap_or(&plain);
        let (face_base, base_gloss) = style.base.unwrap_or((palette.face_base, 0.0));
        if !mesh.indices.is_empty() {
            let (first_index, index_count) = (
                u32::try_from(scene.face_indices.len()),
                u32::try_from(mesh.indices.len()),
            );
            if let (Ok(first_index), Ok(index_count)) = (first_index, index_count) {
                scene.bodies.push(BodyRange {
                    body,
                    first_index,
                    index_count,
                    bounds: bounds(&mesh.positions),
                    color: face_base,
                    cap: !style.no_cap,
                    front: style.front,
                });
            }
        }
        scene.face_vertices.extend(
            mesh.positions
                .iter()
                .zip(mesh.normals.iter())
                .map(|(p, n)| FaceVertex {
                    position: p3(*p),
                    normal: p3(*n),
                    color: face_base,
                    gloss: base_gloss,
                }),
        );
        for range in &mesh.face_ranges {
            let (look, mark) = face_look(body, range.face, &sets, style, palette);
            let (color, gloss) = match mark {
                Some(c) => (c, 0.0),
                None if style.faces.iter().any(|f| f.0 == range.face) => look,
                None => continue,
            };
            if mark.is_some() && wireframe {
                // Auswahl vor Hover, wie bei den Kanten.
                let outline = if let Some(own) = style.mark_of(range.face) {
                    own
                } else if mark == Some(palette.face_selected) {
                    palette.edge_selected
                } else {
                    palette.edge_hover
                };
                let first = scene.face_indices.len() as u32 + range.first_index;
                scene
                    .outline_marks
                    .push((first..first + range.index_count, outline));
            }
            let start = range.first_index as usize;
            let end = start + range.index_count as usize;
            for &i in &mesh.indices[start..end] {
                let v = &mut scene.face_vertices[(vertex_base + i) as usize];
                v.color = color;
                v.gloss = gloss;
            }
        }
        scene
            .face_indices
            .extend(mesh.indices.iter().map(|i| i + vertex_base));

        let first_line = scene.line_vertices.len() as u32;
        let edge_colors: std::collections::HashMap<Id<Edge>, [f32; 4]> =
            style.edges.iter().copied().collect();
        let face_edge_colors = if wireframe {
            face_highlight_edges(body, mesh, &sets, style, palette)
        } else {
            std::collections::HashMap::new()
        };
        for line in &mesh.edge_lines {
            let this = Pick::Edge(EdgeRef {
                body,
                edge: line.edge,
            });
            let color = if sets.is_selected(&this) {
                palette.edge_selected
            } else if sets.is_hovered(&this) {
                palette.edge_hover
            } else if let Some(&c) = face_edge_colors.get(&line.edge) {
                c
            } else if let Some(&c) = edge_colors.get(&line.edge) {
                c
            } else {
                palette.edge_base
            };
            for seg in line.points.windows(2) {
                for p in seg {
                    scene.line_vertices.push(LineVertex {
                        position: p3(*p),
                        color,
                    });
                }
            }
        }
        // Gewählte und gezeigte Ecken: kleines Kreuz an der Ecke (Auswahl- und Hoverfarbe der
        // Kanten), Größe nach der Körperausdehnung.
        let diag = if mesh.positions.is_empty() {
            0.0
        } else {
            let (lo, hi) = bounds(&mesh.positions);
            (hi - lo).length()
        };
        let arm = diag * 0.02;
        let vertex_marks = sets.vertices.get(&body).map_or(&[][..], Vec::as_slice);
        for &(edge, end, color) in vertex_marks {
            let Some(line) = mesh.edge_lines.iter().find(|l| l.edge == edge) else {
                continue;
            };
            let Some(at) = (if end {
                line.points.last()
            } else {
                line.points.first()
            }) else {
                continue;
            };
            for axis in 0..3 {
                for sign in [-1.0f32, 1.0] {
                    for k in [0.0f32, sign] {
                        let mut q = p3(*at);
                        q[axis] += k * arm;
                        scene.line_vertices.push(LineVertex { position: q, color });
                    }
                }
            }
        }
        let lines = first_line..scene.line_vertices.len() as u32;
        if !lines.is_empty() {
            scene.line_ranges.push((body, lines));
        }
    }

    scene
}

#[cfg(test)]
mod tests {
    use super::*;
    use planora_kernel::{AnalyticKernel, Kernel};
    use planora_math::DVec3;
    use planora_mesh::{TessellationOptions, tessellate};

    fn box_mesh() -> Mesh {
        let solid = AnalyticKernel::default()
            .make_box(DVec3::new(2.0, 3.0, 4.0))
            .unwrap();
        tessellate(&solid, &TessellationOptions::default()).unwrap()
    }

    /// Ecken (gewählt und gezeigt) und der gezeigte Körper sind in der Szene zu sehen.
    #[test]
    fn ecken_und_hover_koerper_sind_sichtbar() {
        let m = box_mesh();
        let palette = Palette::dark();
        let plain = build_scene(&[&m], &Highlight::default(), &palette);
        let edge = m.edge_lines[0].edge;
        let v = Pick::Vertex {
            body: 0,
            edge,
            end: false,
        };
        let sel = Highlight {
            hover: None,
            selected: vec![v].into(),
            previews: Default::default(),
        };
        let scene = build_scene(&[&m], &sel, &palette);
        let extra = &scene.line_vertices[plain.line_vertices.len()..];
        assert_eq!(extra.len(), 12, "Kreuz aus zwei Strecken je Achse");
        assert!(extra.iter().all(|l| l.color == palette.edge_selected));
        let hov = Highlight {
            hover: Some(v),
            selected: Vec::new().into(),
            previews: Default::default(),
        };
        let scene = build_scene(&[&m], &hov, &palette);
        let extra = &scene.line_vertices[plain.line_vertices.len()..];
        assert_eq!(extra.len(), 12);
        assert!(extra.iter().all(|l| l.color == palette.edge_hover));
        // Hover über einen ganzen Körper färbt alle seine Flächen.
        let body = Highlight {
            hover: Some(Pick::Body(0)),
            selected: Vec::new().into(),
            previews: Default::default(),
        };
        let scene = build_scene(&[&m], &body, &palette);
        assert!(
            scene
                .face_vertices
                .iter()
                .all(|f| f.color == palette.face_hover)
        );
    }

    /// Körper 0 bekommt seine eigene Farbe, Körper 1 (kein Eintrag) die Vorgabe; Auswahl geht vor.
    #[test]
    fn farbe_des_koerpers_in_der_szene() {
        let (a, b) = (box_mesh(), box_mesh());
        let palette = Palette::dark();
        let rot = [1.0, 0.0, 0.0, 1.0];
        let scene = build_scene_styled(
            &[&a, &b],
            &Highlight::default(),
            &[],
            &[BodyStyle::layered(Some((rot, 0.0)), None, Vec::new())],
            &palette,
        );
        let n = a.positions.len();
        assert_eq!(scene.face_vertices.len(), n + b.positions.len());
        assert!(scene.face_vertices[..n].iter().all(|v| v.color == rot));
        assert!(
            scene.face_vertices[n..]
                .iter()
                .all(|v| v.color == palette.face_base)
        );
        // Ein `None`-Eintrag heißt ebenfalls Vorgabe.
        let leer = build_scene_styled(
            &[&a],
            &Highlight::default(),
            &[],
            &[BodyStyle::default()],
            &palette,
        );
        assert!(
            leer.face_vertices
                .iter()
                .all(|v| v.color == palette.face_base)
        );
        // Eine gewählte Fläche behält die Auswahlfarbe, der Rest die Körperfarbe.
        let face = a.face_ranges[0].face;
        let hl = Highlight {
            hover: None,
            selected: Arc::from([Pick::Face(FaceRef { body: 0, face })]),
            previews: Default::default(),
        };
        let rot_stil = [BodyStyle::layered(Some((rot, 0.0)), None, Vec::new())];
        let gewaehlt = build_scene_styled(&[&a], &hl, &[], &rot_stil, &palette);
        assert!(
            gewaehlt
                .face_vertices
                .iter()
                .any(|v| v.color == palette.face_selected)
        );
        assert!(gewaehlt.face_vertices.iter().any(|v| v.color == rot));
        // Ohne Körperfarben ist alles wie `build_scene_marked`.
        let plain = build_scene_marked(&[&a, &b], &Highlight::default(), &[], &palette);
        let styled = build_scene_styled(&[&a, &b], &Highlight::default(), &[], &[], &palette);
        assert_eq!(plain.face_vertices.len(), styled.face_vertices.len());
        assert!(
            plain
                .face_vertices
                .iter()
                .zip(&styled.face_vertices)
                .all(|(p, s)| p.color == s.color)
        );
    }
}
