//! Auswahl für „Messen“ (Teilprojekt 10a, Spec §5 und §12.1–12.3, §12.5, §12.9): was ein Klick
//! mit dem Messfilter trifft ([`MeasureTarget`]), die Fangpunkte
//! (Endpunkte, Kantenmitte, Kreismittelpunkt, Mitte kreisförmiger Flächen) und die Umwandlung in
//! ein [`Element`] von `planora-measure`. Alles in Weltkoordinaten.
//!
//! `Pick` aus dem Render-Crate bleibt unverändert: Das Ergebnis entsteht aus
//! [`AppState::pick_with`] mit [`PickFilter::MEASURE`] plus eigenen Treffertests (Körper der
//! getroffenen Fläche, Profil unter dem Zeiger).

use crate::jobs::{Job, Poll};
use crate::sketch_state::Item;
use crate::state::{AppState, BodyKind, PICK_EDGE_PX, PICK_VERTEX_PX, PickFilter};
use glam::Vec2;
use planora_feature::{BodyRef, FeatureId, StandardPlane, UcsPart};
use planora_kernel::{Curve, Edge, Id, ProfileLoop, Segment, Solid, Surface, segment_end};
use planora_math::{DVec2, DVec3, Frame, TAU, Tolerance};
use planora_measure::{Element, SectionContour, rings_contain};
use planora_mesh::Mesh;
use planora_render::{EdgeRef, FaceRef, Pick, PlaneRect, edges_near, pick_edge_boxed};
use planora_sketch::ExtractedProfiles;
use planora_sketch::model::{CurveId, PointId, Sketch};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::sync::Arc;

/// Auswahlfilter des Fensters „Messen“ (wie Fusion).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum MeasureFilter {
    /// Fläche, Kante, Punkt (Vorgabe); nur hier gibt es Fangpunkte.
    #[default]
    FaceEdgeVertex,
    /// Ganze Körper.
    Body,
    /// Komponente: immer gesperrt (PlanoraCAD hat keine Komponenten).
    Component,
}

/// Woher eine Skizzenauswahl stammt.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SketchSource {
    /// Fertige Skizze des Features.
    Finished(FeatureId),
    /// Die gerade geöffnete Skizze (ihr Entwurf, Task 8).
    Open,
}

/// Art eines Fangpunkts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SnapKind {
    /// Endpunkt einer Kante oder Kurve.
    End,
    /// Mitte einer Kante oder Kurve (nach Bogenlänge).
    Mid,
    /// Mittelpunkt von Kreis, Bogen, Ellipse oder einer kreisförmigen Fläche.
    Center,
}

/// Element, dessen Fangpunkt gewählt wurde.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SnapOn {
    Edge(EdgeRef),
    Face(FaceRef),
    SketchCurve {
        sketch: SketchSource,
        curve: CurveId,
    },
    /// Kante `edge` der Schnittkontur des Körpers `body` (Querschnittanalyse).
    SectionEdge {
        body: usize,
        edge: usize,
    },
}

impl SnapOn {
    /// Das Element als Messauswahl.
    pub fn target(self) -> MeasureTarget {
        match self {
            SnapOn::Edge(r) => MeasureTarget::Edge(r),
            SnapOn::Face(r) => MeasureTarget::Face(r),
            SnapOn::SketchCurve { sketch, curve } => MeasureTarget::SketchCurve { sketch, curve },
            SnapOn::SectionEdge { body, edge } => MeasureTarget::SectionEdge { body, edge },
        }
    }
}

/// Woher ein gewählter Punkt stammt (Spec §12.8): Nach einer Änderung wird er daraus neu
/// gerechnet; gibt es die Herkunft nicht mehr, ist die Auswahl weg.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PointOrigin {
    /// Eckpunkt: Anfang (`end == false`) oder Ende der Kante `edge` des Körpers `body`.
    Vertex {
        body: usize,
        edge: Id<Edge>,
        end: bool,
    },
    /// Fangpunkt der Art `kind` des Elements `on`; `nth` zählt bei mehreren derselben Art (die
    /// beiden Enden einer Kante: 0 = Anfang, 1 = Ende).
    Snap { on: SnapOn, kind: SnapKind, nth: u8 },
    /// Punkt einer Skizze.
    SketchPoint {
        sketch: SketchSource,
        point: PointId,
    },
}

/// Was ein Klick zum Messen gewählt hat.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MeasureTarget {
    /// Eckpunkt, Skizzenpunkt oder Fangpunkt (`snap` sagt, welcher). `at` ist der Ort beim
    /// Wählen bzw. nach der letzten Neuprüfung; `origin` sagt, woraus er neu gerechnet wird
    /// (`None`: ein fester Punkt).
    Point {
        at: DVec3,
        snap: Option<SnapKind>,
        origin: Option<PointOrigin>,
    },
    Edge(EdgeRef),
    Face(FaceRef),
    /// Ganzer Körper (Index in `AppState::bodies`), auch jeder Netz-Körper.
    Body(usize),
    /// Konstruktionsebene.
    Plane(FeatureId),
    /// Eingeblendete Kinderebene eines Benutzerkoordinatensystems (TP 7 E3).
    UcsPlane(FeatureId, StandardPlane),
    SketchCurve {
        sketch: SketchSource,
        curve: CurveId,
    },
    /// Geschlossenes Profil (Index in `Sketch::profiles()`).
    SketchProfile {
        sketch: SketchSource,
        profile: usize,
    },
    /// Das Schwerpunktsymbol der Analyse `id` (Material 10b): ein Punkt wie ein Eckpunkt, dessen
    /// Ort der Schwerpunkt der Analyse im jetzigen Stand ist.
    CenterOfMass(u32),
    /// Kante `edge` (Index in `SectionContour::edges`) der genauen Schnittkontur des Körpers
    /// `body` (Index in `AppState::bodies`) im aktuellen Ergebnis des Querschnitts (10c). Kein
    /// Modellelement: nur für „Messen“.
    SectionEdge {
        body: usize,
        edge: usize,
    },
    /// Gefüllte Region `region` (Index in `SectionContour::regions`, Kontur samt Löchern) der
    /// Schnittkontur des Körpers `body`, gemessen wie ein ebenes Profil.
    SectionRegion {
        body: usize,
        region: usize,
    },
}

/// Gehaltene Tasten beim Klick: Strg rastet auf den nächsten Fangpunkt ein, Umschalt blendet
/// Fangpunkte aus.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Mods {
    pub ctrl: bool,
    pub shift: bool,
}

/// Profile der fertigen Skizzen je Feature und Stand, damit das Überfahren nicht in jedem Bild
/// die Profile neu sucht (der `ProfileCache` des Zustands hält nur eine Skizze).
#[derive(Debug, Default)]
pub struct MeasureProfiles {
    entries: RefCell<HashMap<FeatureId, (ProfileKey, Arc<ExtractedProfiles>)>>,
}

#[derive(Debug, PartialEq)]
struct ProfileKey {
    revision: u64,
    frame: Frame,
    tolerance: Tolerance,
}

impl MeasureProfiles {
    /// Die Profile der Skizze `sk` des Features `id`, aus dem Speicher, wenn Stand, Ebene und
    /// Toleranz gleich geblieben sind.
    pub fn get(&self, id: FeatureId, sk: &Sketch) -> Arc<ExtractedProfiles> {
        let key = ProfileKey {
            revision: sk.revision(),
            frame: *sk.frame(),
            tolerance: *sk.tolerance(),
        };
        if let Some((k, p)) = self.entries.borrow().get(&id)
            && *k == key
        {
            return Arc::clone(p);
        }
        let p = Arc::new(sk.profiles());
        self.entries.borrow_mut().insert(id, (key, Arc::clone(&p)));
        p
    }

    /// Vergisst die Profile der Skizzen, die es in `doc` nicht mehr gibt (P1-33).
    pub fn prune(&self, doc: &planora_feature::Document) {
        self.entries
            .borrow_mut()
            .retain(|&id, _| doc.sketch_of(id).is_some());
    }

    /// Hält der Speicher Profile der Skizze `id`?
    pub fn holds(&self, id: FeatureId) -> bool {
        self.entries.borrow().contains_key(&id)
    }
}

/// Ein Körper für die Messung, geteilt: exakter Körper oder volles Netz in Weltlage.
#[derive(Clone, Debug)]
pub enum SharedBody {
    Solid(Arc<Solid>),
    Mesh(Arc<Mesh>),
}

/// Volles Netz eines Netz-Körpers in Weltlage: entsteht im Hintergrund oder ist fertig.
enum Placed {
    Running(Job<Mesh>),
    Ready(Arc<Mesh>),
    /// Der Auftrag ging verloren (Panik, kein Thread): kein Netz für diesen Stand, und kein
    /// Neustart in jedem Bild. Neu versucht wird erst nach einer Änderung des Körpers (neuer
    /// Stempel) oder nach dem Schließen des Fensters.
    Lost,
}

impl Placed {
    /// Holt ein fertiges Netz ab.
    fn poll(&mut self) {
        let Placed::Running(job) = self else {
            return;
        };
        match job.poll() {
            Poll::Pending => {}
            Poll::Ready(m) => *self = Placed::Ready(Arc::new(m)),
            Poll::Lost => *self = Placed::Lost,
        }
    }
}

/// Geteilte Körper für die Messung. Exakte Körper teilt schon [`crate::state::Body::solid`]
/// (derselbe `Arc`, solange sich der Körper nicht ändert); hier liegen nur die vollen Netze der
/// Netz-Körper je `(Quelle, Stempel)`. Sie entstehen im Hintergrund ([`Job`]), damit ein großes
/// Netz die Oberfläche nicht anhält; bis dahin liefert [`MeasureBodies::get`] `None` und
/// [`MeasureBodies::is_pending`] `true`. Solange sich ein Körper nicht ändert, liefert
/// [`to_element`] dieselben `Arc`s (kein Kopieren, und die Zwischenspeicher von
/// `planora-measure`, die an der Identität hängen, greifen über mehrere Aufrufe).
#[derive(Default)]
pub struct MeasureBodies {
    meshes: RefCell<HashMap<(BodyRef, u64), Placed>>,
    /// Schlüssel der zuletzt angefragten Netz-Körper je Index in `AppState::bodies`.
    index: RefCell<HashMap<usize, (BodyRef, u64)>>,
    /// Stand der Körperliste beim letzten Aufräumen.
    revision: Cell<Option<u64>>,
}

impl std::fmt::Debug for MeasureBodies {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MeasureBodies")
            .field("meshes", &self.meshes.borrow().len())
            .finish()
    }
}

impl MeasureBodies {
    /// Gibt alle Netze frei (das Fenster „Messen“ schließt).
    pub fn clear(&self) {
        self.meshes.borrow_mut().clear();
        self.index.borrow_mut().clear();
        self.revision.set(None);
    }

    /// Hält der Speicher kein Netz (fertig oder im Entstehen)?
    pub fn is_empty(&self) -> bool {
        self.meshes.borrow().is_empty()
    }

    /// Der geteilte Körper `body` von `state`. Exakt: `Arc::clone(&b.solid)`, O(1). Netz-Körper:
    /// das volle Netz aus dem Dokument (nicht die Vorschau der Ansicht), einmal je
    /// `(Quelle, Stempel)` im Hintergrund platziert; `None`, solange es entsteht.
    pub fn get(&self, state: &AppState, body: usize) -> Option<SharedBody> {
        let b = state.bodies.get(body)?;
        if b.kind != BodyKind::Mesh {
            return Some(SharedBody::Solid(Arc::clone(&b.solid)));
        }
        self.forget_old(state);
        let key = (b.source, b.stamp);
        self.index.borrow_mut().insert(body, key);
        let mut meshes = self.meshes.borrow_mut();
        let placed = match meshes.entry(key) {
            Entry::Occupied(e) => e.into_mut(),
            Entry::Vacant(e) => {
                let (mesh, place) = state.document.mesh_body(b.source.feature)?;
                let mesh = Arc::clone(mesh);
                e.insert(Placed::Running(Job::spawn(move |_| mesh.placed(&place))))
            }
        };
        placed.poll();
        match placed {
            Placed::Ready(m) => Some(SharedBody::Mesh(Arc::clone(m))),
            Placed::Running(_) | Placed::Lost => None,
        }
    }

    /// Entsteht das Netz des Körpers `body` (zuletzt über [`MeasureBodies::get`] angefragt)
    /// noch im Hintergrund?
    pub fn is_pending(&self, body: usize) -> bool {
        let Some(key) = self.index.borrow().get(&body).copied() else {
            return false;
        };
        let mut meshes = self.meshes.borrow_mut();
        let Some(placed) = meshes.get_mut(&key) else {
            return false;
        };
        placed.poll();
        matches!(placed, Placed::Running(_))
    }

    /// Nach einer Neuberechnung: Netze von Körpern, die es so nicht mehr gibt (andere Quelle
    /// oder anderer Stempel), freigeben; laufende Aufträge brechen dabei ab.
    fn forget_old(&self, state: &AppState) {
        if self.revision.get() == Some(state.bodies_revision) {
            return;
        }
        self.revision.set(Some(state.bodies_revision));
        let live: std::collections::HashSet<(BodyRef, u64)> = state
            .bodies
            .iter()
            .filter(|b| b.kind == BodyKind::Mesh)
            .map(|b| (b.source, b.stamp))
            .collect();
        self.meshes.borrow_mut().retain(|k, _| live.contains(k));
        self.index.borrow_mut().clear();
    }
}

// ---- Auswahl ----------------------------------------------------------------------------------

/// Was ein Klick an `cursor` (Pixel, Ursprung oben links im Viewport der Größe `viewport`) mit
/// dem Filter `filter` wählt. Fangpunkte nur bei [`MeasureFilter::FaceEdgeVertex`] und
/// `snap_on`: Ohne Taste wählt ein Klick innerhalb von [`PICK_VERTEX_PX`] eines Fangpunkts des
/// Elements unter dem Zeiger oder einer Nachbarkante diesen Punkt (Nachbarn bis
/// [`PICK_VERTEX_PX`]); Strg nimmt zusätzlich den nächsten Fangpunkt des Elements unter dem
/// Zeiger, egal wie weit, und Nachbarn bis [`SNAP_NEIGHBOUR_PX`] (12 px). Sichtbares geht
/// Verdecktem vor ([`choose_snap`]); Umschalt nie einen. Netz-Körper werden immer als ganzer
/// Körper gewählt (Spec §12.3).
///
/// Bei offener Skizze (Task 8, Spec §12.1) gehen deren Punkte und Kurven über ihren eigenen
/// Treffertest ([`crate::sketch_view::sketch_item_under`], wie ein Klick im Auswahlwerkzeug)
/// allem anderen vor; ihre Profile zählen wie die fertiger Skizzen.
pub fn measure_pick(
    state: &AppState,
    cursor: Vec2,
    viewport: Vec2,
    filter: MeasureFilter,
    snap_on: bool,
    mods: Mods,
) -> Option<MeasureTarget> {
    match filter {
        MeasureFilter::Component => None,
        MeasureFilter::Body => {
            let bodies = PickFilter {
                planes: false,
                vertices: false,
                edges: true,
                faces: true,
                sketch_points: false,
                sketch_curves: false,
                axes: false,
                points: false,
                ucs: false,
                ucs_axes: false,
            };
            match state.pick_with(cursor, viewport, bodies)? {
                Pick::Face(FaceRef { body, .. })
                | Pick::Edge(EdgeRef { body, .. })
                | Pick::Vertex { body, .. } => Some(MeasureTarget::Body(body)),
                _ => None,
            }
        }
        MeasureFilter::FaceEdgeVertex => {
            // Das Schwerpunktsymbol liegt vorn: Es gewinnt vor allem, was hinter ihm liegt.
            if let Some(id) = crate::center_of_mass::glyph_at(state, cursor, viewport) {
                return Some(MeasureTarget::CenterOfMass(id));
            }
            let target = open_sketch_item(state, cursor, viewport)
                .or_else(|| with_section(state, cursor, viewport));
            with_snap(state, cursor, viewport, target, snap_on, mods)
        }
    }
}

/// Punkt oder Kurve der offenen Skizze unter dem Zeiger (Abhängigkeiten zählen nicht). Die
/// Abbildung rechnet im Viewport selbst (Ursprung oben links), wie `cursor`.
fn open_sketch_item(state: &AppState, cursor: Vec2, viewport: Vec2) -> Option<MeasureTarget> {
    let se = state.sketch_session.as_ref()?;
    let sk = state.session_sketch()?;
    let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(viewport.x, viewport.y));
    let pointer = egui::pos2(cursor.x, cursor.y);
    let map = crate::sketch_view::mapper(rect, state)?;
    match crate::sketch_view::sketch_item_under(se, sk, &map, pointer)? {
        Item::Point(point) => {
            let origin = PointOrigin::SketchPoint {
                sketch: SketchSource::Open,
                point,
            };
            Some(MeasureTarget::Point {
                at: origin_point(state, origin)?,
                snap: None,
                origin: Some(origin),
            })
        }
        Item::Curve(curve) => Some(MeasureTarget::SketchCurve {
            sketch: SketchSource::Open,
            curve,
        }),
        Item::Constraint(_) => None,
    }
}

/// Was der Filter Fläche/Kante/Punkt ohne Fangpunkte trifft: Körper, Ebenen, fertige Skizzen und
/// ein Profil davor.
fn model_target(state: &AppState, cursor: Vec2, viewport: Vec2) -> Option<MeasureTarget> {
    let target = state
        .pick_with(cursor, viewport, PickFilter::MEASURE)
        .and_then(|p| from_pick(state, p));
    with_profile(state, cursor, viewport, target)
}

/// Querschnitt (10c): Eine Schnittkante unter dem Zeiger geht allem aus [`model_target`] vor,
/// nur einer Kante des Modells nicht, wenn diese im Bild näher am Zeiger liegt (bei gleichem
/// Abstand gewinnt die Schnittkante). Eine Schnittregion geht einer Fläche, einem Körper, einer
/// Ebene, einem Profil oder der leeren Stelle vor (Kanten, Ecken und Skizzenkurven des Modells
/// bleiben vorn). Beides nur, wenn es nicht hinter der ersten sichtbaren Körperfläche liegt.
fn with_section(state: &AppState, cursor: Vec2, viewport: Vec2) -> Option<MeasureTarget> {
    let target = model_target(state, cursor, viewport);
    if let Some((section_px, edge)) = section_edge_under(state, cursor, viewport) {
        return match target {
            Some(MeasureTarget::Edge(r))
                if !section_edge_wins(
                    section_px,
                    model_edge_distance(state, cursor, viewport, r),
                ) =>
            {
                target
            }
            _ => Some(edge),
        };
    }
    match section_region_under(state, cursor, viewport) {
        Some(t) => match target {
            None
            | Some(MeasureTarget::Face(_))
            | Some(MeasureTarget::Body(_))
            | Some(MeasureTarget::Plane(_) | MeasureTarget::UcsPlane(..))
            | Some(MeasureTarget::SketchProfile { .. }) => Some(t),
            other => other,
        },
        None => target,
    }
}

/// Gewinnt die Schnittkante gegen eine Modellkante? Nur, wenn sie im Bild nicht weiter vom Zeiger
/// entfernt ist; bei Gleichstand die Schnittkante. Ohne bekannten Abstand der Modellkante bleibt
/// es bei der Schnittkante.
fn section_edge_wins(section_px: f32, model_px: Option<f32>) -> bool {
    model_px.is_none_or(|m| section_px <= m)
}

/// Bildabstand des Zeigers zur Modellkante `r`.
fn model_edge_distance(state: &AppState, cursor: Vec2, viewport: Vec2, r: EdgeRef) -> Option<f32> {
    let b = state.bodies.get(r.body)?;
    pick_edge_boxed(
        &b.mesh,
        &b.edge_boxes,
        state.camera(),
        viewport,
        cursor,
        PICK_EDGE_PX,
        None,
        state.active_cuts(),
    )
    .filter(|h| h.edge == r.edge)
    .map(|h| h.pixel_distance)
}

/// Kontur (genau oder Teilkontur) des Körpers `body` im aktuellen Ergebnis des Querschnitts;
/// `None` ohne Ergebnis (Auftrag läuft, gezogen wird, kein Querschnitt) oder wenn der Körper keine
/// Kontur hat.
pub fn section_contour_of(state: &AppState, body: usize) -> Option<&Arc<SectionContour>> {
    state.section_cache.result()?.bodies.get(&body)?.contour()
}

/// Schnittkante (nach Bildabstand, höchstens [`PICK_EDGE_PX`]) unter dem Zeiger mit ihrem
/// Bildabstand, nur aus den Konturen des aktuellen Ergebnisses (Linienzüge aus dem Cache) und
/// nicht hinter der ersten sichtbaren Körperfläche.
fn section_edge_under(
    state: &AppState,
    cursor: Vec2,
    viewport: Vec2,
) -> Option<(f32, MeasureTarget)> {
    let result = state.section_cache.result()?;
    let (o, d) = ray(state, cursor, viewport)?;
    let front = state
        .body_hit_distance(o, d, state.active_cuts())
        .unwrap_or(f64::INFINITY);
    let visible = |t: f64| t > 0.0 && t <= front + depth_tolerance(state, t);
    // Kanten: nächster sichtbarer Linienzug im Bild.
    let mut best: Option<(f32, MeasureTarget)> = None;
    // Gesperrte Körper (Spec §8) bieten keine Schnittkanten an.
    for &body in result.bodies.keys().filter(|&&b| !state.is_body_locked(b)) {
        for (edge, path) in state.section_cache.edge_paths(body).iter().enumerate() {
            let screen: Vec<Option<Vec2>> = path
                .iter()
                .map(|p| state.camera().project(p.as_vec3(), viewport))
                .collect();
            for (i, w) in path.windows(2).enumerate() {
                let (Some(a), Some(b)) = (screen[i], screen[i + 1]) else {
                    continue;
                };
                let (dist, f) = segment_distance(cursor, a, b);
                if dist > PICK_EDGE_PX || best.is_some_and(|(d, _)| d <= dist) {
                    continue;
                }
                let p = w[0].lerp(w[1], f64::from(f));
                if visible((p - o).dot(d) / d.length_squared()) {
                    best = Some((dist, MeasureTarget::SectionEdge { body, edge }));
                }
            }
        }
    }
    best
}

/// Schnittregion (Strahl auf die Ebene, [`rings_contain`] über die Ringe aus dem Cache) unter dem
/// Zeiger, nur aus den Konturen des aktuellen Ergebnisses und nicht hinter der ersten sichtbaren
/// Körperfläche.
fn section_region_under(state: &AppState, cursor: Vec2, viewport: Vec2) -> Option<MeasureTarget> {
    let result = state.section_cache.result()?;
    let (o, d) = ray(state, cursor, viewport)?;
    let front = state
        .body_hit_distance(o, d, state.active_cuts())
        .unwrap_or(f64::INFINITY);
    let visible = |t: f64| t > 0.0 && t <= front + depth_tolerance(state, t);
    // Regionen: Strahl auf die Schnittebene.
    let t = ray_plane(o, d, &result.frame)?;
    if !visible(t) {
        return None;
    }
    let p = o + d * t;
    result.bodies.iter().find_map(|(&body, c)| {
        if state.is_body_locked(body) {
            return None;
        }
        let c = c.contour()?;
        state
            .section_cache
            .region_rings(body)
            .iter()
            .position(|rings| rings_contain(rings, &c.frame, p))
            .map(|region| MeasureTarget::SectionRegion { body, region })
    })
}

/// Bildabstand von `p` zur Strecke `a`–`b` und der Anteil des nächsten Punkts (0 = `a`).
fn segment_distance(p: Vec2, a: Vec2, b: Vec2) -> (f32, f32) {
    let ab = b - a;
    let len2 = ab.length_squared();
    let f = if len2 > 0.0 {
        ((p - a).dot(ab) / len2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    ((a + ab * f).distance(p), f)
}

/// `target` oder ein Fangpunkt seines Elements (nur mit `snap_on` und ohne Umschalt).
fn with_snap(
    state: &AppState,
    cursor: Vec2,
    viewport: Vec2,
    target: Option<MeasureTarget>,
    snap_on: bool,
    mods: Mods,
) -> Option<MeasureTarget> {
    if !snap_on || mods.shift {
        return target;
    }
    match target {
        // Kante, Fläche, Schnittkante oder nichts: dazu zählen Nachbarkandidaten (N2).
        None
        | Some(
            MeasureTarget::Edge(_) | MeasureTarget::Face(_) | MeasureTarget::SectionEdge { .. },
        ) => snapped_near(state, cursor, viewport, target.as_ref(), mods.ctrl).or(target),
        // Skizzenkurve, Profil, Symbol und so weiter: nur das Element selbst.
        Some(t) => Some(snapped(state, cursor, viewport, &t, mods.ctrl).unwrap_or(t)),
    }
}

/// Rechteck einer gewählten Konstruktionsebene oder Kinderebene eines BKS; sonst `None`.
pub(crate) fn plane_target_rect(state: &AppState, t: &MeasureTarget) -> Option<PlaneRect> {
    match *t {
        MeasureTarget::Plane(id) => state.plane_rect(id),
        MeasureTarget::UcsPlane(id, p) => state.ucs_plane_rect(id, p),
        _ => None,
    }
}

/// Ein `Pick` als Messauswahl; Netz-Körper als ganzer Körper.
fn from_pick(state: &AppState, pick: Pick) -> Option<MeasureTarget> {
    let mesh = |body: usize| state.is_mesh(body);
    Some(match pick {
        Pick::Vertex { body, .. } | Pick::Edge(EdgeRef { body, .. }) if mesh(body) => {
            MeasureTarget::Body(body)
        }
        Pick::Face(FaceRef { body, .. }) if mesh(body) => MeasureTarget::Body(body),
        Pick::Vertex { body, edge, end } => {
            let origin = PointOrigin::Vertex { body, edge, end };
            MeasureTarget::Point {
                at: origin_point(state, origin)?,
                snap: None,
                origin: Some(origin),
            }
        }
        Pick::Edge(r) => MeasureTarget::Edge(r),
        Pick::Face(r) => MeasureTarget::Face(r),
        Pick::Plane(id) => MeasureTarget::Plane(id),
        Pick::UcsPart(id, UcsPart::Plane(p)) => MeasureTarget::UcsPlane(id, p),
        // Konstruktionsachsen misst „Messen“ nicht (der Filter wählt sie nicht).
        // Körper-, Ursprungsebenen- und Canvas-Wahl folgen mit TP 8 (Task 2/3).
        // Konstruktionspunkte, Benutzerkoordinatensysteme und ihre Achsen und Ursprünge ebenso.
        Pick::Axis(_)
        | Pick::Point(_)
        | Pick::Ucs(_)
        | Pick::UcsPart(..)
        | Pick::Body(_)
        | Pick::OriginPlane(_)
        | Pick::Canvas(_) => return None,
        Pick::SketchCurve { sketch, curve } => MeasureTarget::SketchCurve {
            sketch: SketchSource::Finished(sketch),
            curve,
        },
        Pick::SketchPoint { sketch, point } => {
            let origin = PointOrigin::SketchPoint {
                sketch: SketchSource::Finished(sketch),
                point,
            };
            MeasureTarget::Point {
                at: origin_point(state, origin)?,
                snap: None,
                origin: Some(origin),
            }
        }
    })
}

/// Ein Profil unter dem Zeiger ersetzt eine Fläche, Ebene oder leere Stelle, wenn es nicht hinter
/// ihr liegt (eine Skizze auf einer Fläche oder Ebene gewinnt). Kanten, Ecken und Skizzenkurven
/// gehen bei gleicher Tiefe vor (der Rand einer Skizze auf einer Fläche bleibt wählbar); liegt
/// das Profil deutlich vor ihnen, gewinnt es (P1-33: eine Kante hinter dem Profil wird nicht durch
/// das Profil hindurch gewählt).
fn with_profile(
    state: &AppState,
    cursor: Vec2,
    viewport: Vec2,
    target: Option<MeasureTarget>,
) -> Option<MeasureTarget> {
    let in_front_of = match target {
        None => f64::INFINITY,
        Some(MeasureTarget::Face(_)) | Some(MeasureTarget::Body(_)) => {
            let (o, d) = ray(state, cursor, viewport)?;
            state
                .body_hit_distance(o, d, state.active_cuts())
                .unwrap_or(f64::INFINITY)
        }
        Some(t @ (MeasureTarget::Plane(_) | MeasureTarget::UcsPlane(..))) => {
            let (o, d) = ray(state, cursor, viewport)?;
            let rect = plane_target_rect(state, &t)?;
            planora_render::pick_plane(&planora_render::Ray { origin: o, dir: d }, &rect)
                .unwrap_or(f64::INFINITY)
        }
        Some(
            t @ (MeasureTarget::Edge(_)
            | MeasureTarget::Point { .. }
            | MeasureTarget::SketchCurve { .. }),
        ) => {
            let Some((sketch, profile, _)) = profile_under(state, cursor, viewport) else {
                return target;
            };
            let behind = sketch_of(state, sketch).is_some_and(|sk| {
                hit_point(state, cursor, viewport, &t)
                    .is_some_and(|(o, p)| behind_plane(state, o, p, sk.frame()))
            });
            return if behind {
                Some(MeasureTarget::SketchProfile { sketch, profile })
            } else {
                target
            };
        }
        _ => return target,
    };
    match profile_under(state, cursor, viewport) {
        Some((sketch, profile, t)) if t <= in_front_of + depth_tolerance(state, t) => {
            Some(MeasureTarget::SketchProfile { sketch, profile })
        }
        _ => target,
    }
}

/// Augpunkt und der Punkt von `t`, den der Zeiger trifft: ein Punkt selbst, bei Kante und
/// Skizzenkurve der Punkt ihres Linienzugs, der im Bild am nächsten am Zeiger liegt.
fn hit_point(
    state: &AppState,
    cursor: Vec2,
    viewport: Vec2,
    t: &MeasureTarget,
) -> Option<(DVec3, DVec3)> {
    let (o, _) = ray(state, cursor, viewport)?;
    if let MeasureTarget::Point { at, .. } = *t {
        return Some((o, at));
    }
    let paths = crate::measure_overlay::element_paths(&to_element(state, t)?);
    let screen = |p: DVec3| state.camera().project(p.as_vec3(), viewport);
    let mut best: Option<(f32, DVec3)> = None;
    for path in &paths {
        for w in path.windows(2) {
            let (Some(a), Some(b)) = (screen(w[0]), screen(w[1])) else {
                continue;
            };
            let (dist, f) = segment_distance(cursor, a, b);
            if dist.is_finite() && best.is_none_or(|(bd, _)| dist < bd) {
                best = Some((dist, w[0].lerp(w[1], f as f64)));
            }
        }
    }
    best.map(|(_, p)| (o, p))
}

/// Liegt `p`, vom Augpunkt `o` aus gesehen, deutlich hinter der Ebene `frame`? Verglichen wird
/// der Abstand zur Ebene (nicht die Strahllänge am Zeiger): Ein Punkt in der Ebene, etwa der Rand
/// einer Skizze auf einer Fläche, liegt nie dahinter, auch wenn der Zeiger ein paar Pixel neben
/// ihm steht. Spielraum wie [`depth_tolerance`] nach der Entfernung vom Auge.
fn behind_plane(state: &AppState, o: DVec3, p: DVec3, frame: &Frame) -> bool {
    let eye = (o - frame.origin).dot(frame.z);
    let at = (p - frame.origin).dot(frame.z);
    // Hinter der Ebene: auf der anderen Seite als das Auge.
    let beyond = if eye >= 0.0 { -at } else { at };
    beyond > depth_tolerance(state, p.distance(o))
}

/// Spielraum beim Vergleich zweier Strahllängen (Skizze in der Ebene einer Fläche): 0,1 % des
/// Abstands vom Auge plus 0,01. `t` ist die Strahllänge ab dem Ursprung von `ray`; parallel
/// liegt der weit hinter dem virtuellen Auge, dort zählt [`OrbitCamera::eye_depth`].
///
/// [`OrbitCamera::eye_depth`]: planora_render::OrbitCamera::eye_depth
fn depth_tolerance(state: &AppState, t: f64) -> f64 {
    1.0e-3 * state.camera().eye_depth(t).abs() + 0.01
}

/// Das Profil einer fertigen, sichtbaren Skizze oder der offenen Skizze (ihr Entwurf, Task 8)
/// unter dem Zeiger: Quelle, Index und Strahllänge bis zur Skizzenebene; das vorderste gewinnt.
fn profile_under(
    state: &AppState,
    cursor: Vec2,
    viewport: Vec2,
) -> Option<(SketchSource, usize, f64)> {
    profile_among(state, cursor, viewport, &|_| true)
}

/// Das vorderste Profil unter dem Zeiger aus den fertigen, sichtbaren Skizzen, die `accept`
/// zulässt (Skizze und Profilnummer), wenn kein Körper davor liegt; ein Profil in der Ebene einer
/// Fläche gewinnt (Regel und Spielraum wie [`with_profile`]). Für den Fangpunkt des BKS (TP 7 E3).
pub(crate) fn visible_profile_under(
    state: &AppState,
    cursor: Vec2,
    viewport: Vec2,
    accept: &dyn Fn(FeatureId) -> bool,
) -> Option<(FeatureId, usize)> {
    let finished = |src| matches!(src, SketchSource::Finished(id) if accept(id));
    let (src, index, t) = profile_among(state, cursor, viewport, &finished)?;
    let SketchSource::Finished(sketch) = src else {
        return None;
    };
    let (o, d) = ray(state, cursor, viewport)?;
    let body = state.body_hit_distance(o, d, state.active_cuts());
    body.is_none_or(|b| t <= b + depth_tolerance(state, t))
        .then_some((sketch, index))
}

/// Wie [`profile_under`], nur mit den Skizzen, die `accept` zulässt.
fn profile_among(
    state: &AppState,
    cursor: Vec2,
    viewport: Vec2,
    accept: &dyn Fn(SketchSource) -> bool,
) -> Option<(SketchSource, usize, f64)> {
    let (o, d) = ray(state, cursor, viewport)?;
    let open = state.open_sketch_id();
    let finished = state
        .sketch_features()
        .into_iter()
        .map(|(id, _)| id)
        // Gesperrte Skizzen („Nicht auswählbar“, Spec §8) zählen nicht.
        .filter(|&id| {
            open != Some(id) && !state.feature_hidden_in_view(id) && !state.is_feature_locked(id)
        })
        .filter_map(|id| {
            let sk = state.document.sketch_of(id)?;
            Some((SketchSource::Finished(id), sk))
        });
    let drafted = state.session_sketch().map(|sk| (SketchSource::Open, sk));
    let mut best: Option<(SketchSource, usize, f64)> = None;
    for (src, sk) in finished.chain(drafted).filter(|(src, _)| accept(*src)) {
        let frame = sk.frame();
        let Some(t) = ray_plane(o, d, frame) else {
            continue;
        };
        if best.is_some_and(|(_, _, b)| b <= t) {
            continue;
        }
        let local = frame.to_local(o + d * t);
        let profiles = match src {
            SketchSource::Finished(id) => state.measure_profiles.get(id, sk),
            SketchSource::Open => state.profile_cache.get(sk),
        };
        if let Some(i) = profiles.profile_at(DVec2::new(local.x, local.y)) {
            best = Some((src, i, t));
        }
    }
    best
}

/// Fangpunkt statt `t`: mit `ctrl` der nächste (in Pixeln), sonst der nächste innerhalb von
/// [`PICK_VERTEX_PX`]. `None`, wenn keiner in Frage kommt.
fn snapped(
    state: &AppState,
    cursor: Vec2,
    viewport: Vec2,
    t: &MeasureTarget,
    ctrl: bool,
) -> Option<MeasureTarget> {
    if matches!(t, MeasureTarget::Point { .. }) {
        return None;
    }
    let reach = if ctrl { f32::INFINITY } else { PICK_VERTEX_PX };
    snap_candidates(state, t)
        .into_iter()
        .filter_map(|(p, kind, origin)| {
            let s = state.camera().project(p.as_vec3(), viewport)?;
            let d = s.distance(cursor);
            (d.is_finite() && d <= reach).then_some((d, p, kind, origin))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, at, kind, origin)| MeasureTarget::Point {
            at,
            snap: Some(kind),
            origin,
        })
}

/// Reichweite der Nachbarkandidaten mit Strg (Pixel); ohne Strg gilt [`PICK_VERTEX_PX`].
const SNAP_NEIGHBOUR_PX: f32 = 12.0;
/// Um so viele Pixel darf ein sichtbarer Kandidat weiter vom Zeiger liegen als der beste und
/// gewinnt trotzdem vor einem verdeckten.
const SNAP_VISIBLE_SLACK_PX: f32 = 4.0;
/// Liegen zwei Kandidaten im Bild höchstens so viele Pixel auseinander (Abstand zum Zeiger),
/// gelten sie als übereinander (z. B. Kreismitten von Boden und Schnitt in einer perspektivischen
/// Draufsicht); dann gewinnt der näher zur Kamera. Unter [`SNAP_VISIBLE_SLACK_PX`] gewählt, damit
/// zwei bewusst nebeneinander liegende Punkte (Ecke und Mitte einer kurzen Kante) nicht
/// verwechselt werden. Handtest 2026-12-13.
const SNAP_STACKED_PX: f32 = 3.0;
/// So viele gleich verteilte Punkte eines Kreises prüfen, ob seine Mitte sichtbar ist.
const CIRCLE_VISIBILITY_SAMPLES: usize = 16;

/// Spielraum (Pixel) zwischen der Kurve einer NURBS-Kante und ihrem Linienzug im Bild.
const SNAP_CURVE_MARGIN_PX: f32 = 1.0;

/// Ein Fangkandidat für die Wahl in [`choose_snap`]: Bildabstand zum Zeiger, ob der Punkt zu sehen
/// ist, und seine Tiefe (Strahllänge vom Auge, kleiner = näher an der Kamera).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SnapCandidate {
    pub px: f32,
    pub visible: bool,
    pub depth: f64,
}

/// Der gewählte Kandidat (Index in `c`). Bester = kleinster `px`; unter allen mit
/// `px <= best + 4` gewinnen die sichtbaren; darunter gewinnt der kleinste `px`, bei einem
/// Unterschied von höchstens 3 px (fast übereinander) der mit kleinerem `depth`. Ist im Fenster keiner sichtbar,
/// gilt derselbe Vergleich über alle darin (ein einzelner verdeckter Punkt bleibt fangbar).
#[doc(hidden)]
pub fn choose_snap(c: &[SnapCandidate]) -> Option<usize> {
    let best = c
        .iter()
        .map(|x| x.px)
        .filter(|p| p.is_finite())
        .min_by(f32::total_cmp)?;
    let window: Vec<usize> = (0..c.len())
        .filter(|&i| c[i].px.is_finite() && c[i].px <= best + SNAP_VISIBLE_SLACK_PX)
        .collect();
    let visible: Vec<usize> = window.iter().copied().filter(|&i| c[i].visible).collect();
    let pool = if visible.is_empty() { window } else { visible };
    let nearest = pool.iter().map(|&i| c[i].px).min_by(f32::total_cmp)?;
    pool.into_iter()
        .filter(|&i| c[i].px <= nearest + SNAP_STACKED_PX)
        .min_by(|&a, &b| c[a].depth.total_cmp(&c[b].depth))
}

/// Woher ein Fangpunkt seine Sichtbarkeit nimmt.
enum Presence {
    /// Punkt einer Schnittkante: liegt auf der Schnittfläche und gilt als sichtbar.
    Always,
    /// Punkt auf der Geometrie (Ende, Mitte): wird an sich selbst geprüft.
    Point,
    /// Mittelpunkt eines Kreises oder Bogens: sichtbar, wenn einer von
    /// [`CIRCLE_VISIBILITY_SAMPLES`] gleich verteilten Punkten der Kurve (Parameter `t0..t1`)
    /// sichtbar ist.
    Circle(Curve, f64, f64),
}

/// Ein Fangpunkt im Rennen um den Zeiger, mit seiner Lage im Bild.
struct SnapCand {
    at: DVec3,
    kind: SnapKind,
    origin: Option<PointOrigin>,
    presence: Presence,
    px: f32,
}

/// Die Fangpunkte, unter denen [`snapped_near`] wählt.
struct SnapPool<'a> {
    state: &'a AppState,
    cursor: Vec2,
    viewport: Vec2,
    out: Vec<SnapCand>,
}

impl SnapPool<'_> {
    /// Nimmt die Fangpunkte `list` auf, deren Bildabstand zum Zeiger höchstens `reach` ist. Mit
    /// `cuts` fallen weggeschnittene Punkte weg; schon vorhandene Herkunft kommt nicht doppelt.
    fn add(
        &mut self,
        list: Vec<(DVec3, SnapKind, Option<PointOrigin>)>,
        reach: f32,
        cuts: Option<planora_render::Cuts>,
        presence: impl Fn(SnapKind) -> Presence,
    ) {
        for (at, kind, origin) in list {
            if cuts.is_some_and(|c| c.cuts(at)) {
                continue;
            }
            let Some(s) = self.state.camera().project(at.as_vec3(), self.viewport) else {
                continue;
            };
            let px = s.distance(self.cursor);
            if !px.is_finite() || px > reach {
                continue;
            }
            if origin.is_some() && self.out.iter().any(|c| c.origin == origin) {
                continue;
            }
            self.out.push(SnapCand {
                at,
                kind,
                origin,
                presence: presence(kind),
                px,
            });
        }
    }
}

/// Sichtbarkeit eines Kreismittelpunkts: die Kurve der Kante, sonst nur der Punkt selbst.
fn edge_presence(state: &AppState, r: EdgeRef, kind: SnapKind) -> Presence {
    if kind != SnapKind::Center {
        return Presence::Point;
    }
    solid_of(state, r.body)
        .and_then(|s| s.edges.get(r.edge))
        .map_or(Presence::Point, |e| {
            Presence::Circle(e.curve.clone(), e.t0, e.t1)
        })
}

/// Sichtbarkeit der Mitte einer Kreisfläche: über ihren Randkreis.
fn face_presence(state: &AppState, r: FaceRef, kind: SnapKind) -> Presence {
    if kind != SnapKind::Center {
        return Presence::Point;
    }
    solid_of(state, r.body)
        .and_then(|s| circular_face_circle(s, r))
        .map_or(Presence::Point, |(frame, radius)| {
            Presence::Circle(Curve::Circle { frame, radius }, 0.0, TAU)
        })
}

/// Liegt der Bildpunkt von `p` in einem Rechteck um die Bildpunkte `points`, um `reach` erweitert,
/// das den Zeiger enthält? (Dieselbe Hüllenregel wie [`planora_render::edges_near`].)
fn hull_contains(
    state: &AppState,
    viewport: Vec2,
    cursor: Vec2,
    reach: f32,
    points: &[DVec3],
) -> bool {
    let mut hull: Option<(Vec2, Vec2)> = None;
    for p in points {
        let Some(s) = state.camera().project(p.as_vec3(), viewport) else {
            continue;
        };
        if !s.is_finite() {
            continue;
        }
        hull = Some(hull.map_or((s, s), |(lo, hi)| (lo.min(s), hi.max(s))));
    }
    hull.is_some_and(|(lo, hi)| {
        cursor.x >= lo.x - reach
            && cursor.x <= hi.x + reach
            && cursor.y >= lo.y - reach
            && cursor.y <= hi.y + reach
    })
}

/// Ob `c` zu sehen ist, und seine Tiefe. Der Sehstrahl geht durch den Bildpunkt des Punkts (nicht
/// durch den Zeiger); sichtbar wie in [`section_edge_under`]: `t <= front + depth_tolerance(t)`.
fn snap_visibility(
    state: &AppState,
    viewport: Vec2,
    c: &SnapCand,
    cuts: planora_render::Cuts,
) -> (bool, f64) {
    // Strahl durch den Bildpunkt von `p`, die Tiefe von `p` darauf und die erste Körperfläche.
    let along = |p: DVec3| -> Option<(DVec3, DVec3, f64)> {
        let s = state.camera().project(p.as_vec3(), viewport)?;
        let (o, d) = ray(state, s, viewport)?;
        Some((o, d, (p - o).dot(d) / d.length_squared()))
    };
    let seen = |p: DVec3| -> bool {
        along(p).is_some_and(|(o, d, t)| {
            let front = state.body_hit_distance(o, d, cuts).unwrap_or(f64::INFINITY);
            t > 0.0 && t <= front + depth_tolerance(state, t)
        })
    };
    let depth = along(c.at).map_or(f64::INFINITY, |(_, _, t)| t);
    let visible = match &c.presence {
        Presence::Always => true,
        Presence::Point => seen(c.at),
        Presence::Circle(curve, t0, t1) => (0..CIRCLE_VISIBILITY_SAMPLES).any(|i| {
            let u = t0 + (t1 - t0) * (i as f64 + 0.5) / CIRCLE_VISIBILITY_SAMPLES as f64;
            let p = curve.point(u);
            !cuts.cuts(p) && seen(p)
        }),
    };
    (visible, depth)
}

/// Fangpunkt für `target` (Kante, Fläche, Schnittkante oder nichts unter dem Zeiger) mit
/// Nachbarkandidaten: Dazu zählen die Fangpunkte des Elements unter dem Zeiger (mit Strg ohne
/// Reichweite) und die aller Modellkanten und Schnittkanten, deren Bildhülle den Zeiger umfasst
/// und deren Fangpunkt höchstens [`SNAP_NEIGHBOUR_PX`] (ohne Strg [`PICK_VERTEX_PX`]) entfernt
/// ist. Gewählt wird nach [`choose_snap`]. `None`, wenn kein Kandidat in Reichweite liegt.
fn snapped_near(
    state: &AppState,
    cursor: Vec2,
    viewport: Vec2,
    target: Option<&MeasureTarget>,
    ctrl: bool,
) -> Option<MeasureTarget> {
    let own_reach = if ctrl { f32::INFINITY } else { PICK_VERTEX_PX };
    let near = if ctrl {
        SNAP_NEIGHBOUR_PX
    } else {
        PICK_VERTEX_PX
    };
    let cuts = state.active_cuts();
    let mut pool = SnapPool {
        state,
        cursor,
        viewport,
        out: Vec::new(),
    };
    // Das Element unter dem Zeiger.
    match target {
        Some(&t @ MeasureTarget::Edge(r)) => {
            pool.add(snap_candidates(state, &t), own_reach, Some(cuts), |k| {
                edge_presence(state, r, k)
            })
        }
        Some(&t @ MeasureTarget::Face(r)) => {
            pool.add(snap_candidates(state, &t), own_reach, Some(cuts), |k| {
                face_presence(state, r, k)
            })
        }
        Some(&t @ MeasureTarget::SectionEdge { .. }) => {
            pool.add(snap_candidates(state, &t), own_reach, None, |_| {
                Presence::Always
            });
        }
        _ => {}
    }
    // Nachbarn: Kanten sichtbarer, nicht gesperrter B-Rep-Körper, deren Hülle den Zeiger umfasst.
    for (body, b) in state.bodies.iter().enumerate() {
        if b.kind == BodyKind::Mesh || !state.is_body_pickable(body) {
            continue;
        }
        // Zeilen je Kante, erst bei der ersten NURBS-Kante gebaut.
        let mut lines_of: Option<HashMap<Id<Edge>, Vec<usize>>> = None;
        for edge in edges_near(&b.mesh, state.camera(), viewport, cursor, near, cuts) {
            // Die Mitte einer NURBS-Kante kostet 512 Abtastungen. Alle ihre Fangpunkte liegen
            // auf der Kante; kommt deren Linienzug dem Zeiger nicht nahe, entfällt sie.
            let nurbs = solid_of(state, body)
                .and_then(|s| s.edges.get(edge))
                .is_some_and(|e| matches!(e.curve, Curve::Nurbs(_)));
            if nurbs {
                let lines = lines_of.get_or_insert_with(|| {
                    let mut m: HashMap<Id<Edge>, Vec<usize>> = HashMap::new();
                    for (i, l) in b.mesh.edge_lines.iter().enumerate() {
                        m.entry(l.edge).or_default().push(i);
                    }
                    m
                });
                let close = lines.get(&edge).is_some_and(|ix| {
                    ix.iter().any(|&i| {
                        let pts = &b.mesh.edge_lines[i].points;
                        let screen: Vec<Option<Vec2>> = pts
                            .iter()
                            .map(|p| state.camera().project(p.as_vec3(), viewport))
                            .collect();
                        screen.windows(2).any(|w| match (w[0], w[1]) {
                            (Some(a), Some(c)) => {
                                segment_distance(cursor, a, c).0 <= near + SNAP_CURVE_MARGIN_PX
                            }
                            _ => false,
                        })
                    })
                });
                if !close {
                    continue;
                }
            }
            let r = EdgeRef { body, edge };
            let list = snap_candidates(state, &MeasureTarget::Edge(r));
            pool.add(list, near, Some(cuts), |k| edge_presence(state, r, k));
        }
    }
    // Nachbarn: Schnittkanten (liegen auf der Schnittfläche, nie weggeschnitten).
    if let Some(result) = state.section_cache.result() {
        for &body in result.bodies.keys() {
            for (edge, path) in state.section_cache.edge_paths(body).iter().enumerate() {
                if !hull_contains(state, viewport, cursor, near, path) {
                    continue;
                }
                let t = MeasureTarget::SectionEdge { body, edge };
                pool.add(snap_candidates(state, &t), near, None, |_| Presence::Always);
            }
        }
    }
    let pool = pool.out;
    let best = pool.iter().map(|c| c.px).min_by(f32::total_cmp)?;
    let window: Vec<usize> = (0..pool.len())
        .filter(|&i| pool[i].px <= best + SNAP_VISIBLE_SLACK_PX)
        .collect();
    // Sichtprüfung nur im Fenster (sie braucht je Punkt einen Strahl durch alle Körper).
    let pick = if let [only] = window[..] {
        only
    } else {
        let cands: Vec<SnapCandidate> = window
            .iter()
            .map(|&i| {
                let (visible, depth) = snap_visibility(state, viewport, &pool[i], cuts);
                SnapCandidate {
                    px: pool[i].px,
                    visible,
                    depth,
                }
            })
            .collect();
        window[choose_snap(&cands)?]
    };
    let c = &pool[pick];
    Some(MeasureTarget::Point {
        at: c.at,
        snap: Some(c.kind),
        origin: c.origin,
    })
}

/// Die Fangpunkte von `t` wie [`snap_points`], je mit ihrer Herkunft.
fn snap_candidates(
    state: &AppState,
    t: &MeasureTarget,
) -> Vec<(DVec3, SnapKind, Option<PointOrigin>)> {
    let on = match *t {
        MeasureTarget::Edge(r) => Some(SnapOn::Edge(r)),
        MeasureTarget::Face(r) => Some(SnapOn::Face(r)),
        MeasureTarget::SketchCurve { sketch, curve } => Some(SnapOn::SketchCurve { sketch, curve }),
        MeasureTarget::SectionEdge { body, edge } => Some(SnapOn::SectionEdge { body, edge }),
        _ => None,
    };
    let mut seen: HashMap<SnapKind, u8> = HashMap::new();
    snap_points(state, t)
        .into_iter()
        .map(|(p, kind)| {
            let n = seen.entry(kind).or_default();
            let nth = *n;
            *n += 1;
            (p, kind, on.map(|on| PointOrigin::Snap { on, kind, nth }))
        })
        .collect()
}

/// Ort des Punkts mit der Herkunft `origin` im jetzigen Stand; `None`, wenn es sie nicht mehr
/// gibt (Körper, Kante, Skizze oder Punkt weg).
pub fn origin_point(state: &AppState, origin: PointOrigin) -> Option<DVec3> {
    match origin {
        PointOrigin::Vertex { body, edge, end } => {
            let solid = solid_of(state, body)?;
            let e = solid.edges.get(edge)?;
            let v = if end { e.end } else { e.start };
            Some(solid.vertices.get(v)?.point)
        }
        PointOrigin::Snap { on, .. } => snap_candidates(state, &on.target())
            .into_iter()
            .find(|c| c.2 == Some(origin))
            .map(|c| c.0),
        PointOrigin::SketchPoint { sketch, point } => {
            let sk = sketch_of(state, sketch)?;
            let local = sk.point_xyz(point).ok()?;
            Some(sk.frame().point(local.x, local.y, local.z))
        }
    }
}

// ---- Fangpunkte -------------------------------------------------------------------------------

/// Die Fangpunkte von `t`: Endpunkte und Mitte offener Kanten und Skizzenkurven, Mittelpunkt von
/// Kreis, Bogen und Ellipse, Mitte ebener kreisförmiger Flächen. Punkte, Körper, Ebenen und
/// Profile haben keine.
pub fn snap_points(state: &AppState, t: &MeasureTarget) -> Vec<(DVec3, SnapKind)> {
    match *t {
        MeasureTarget::Edge(r) => {
            let Some(solid) = solid_of(state, r.body) else {
                return Vec::new();
            };
            let Some(e) = solid.edges.get(r.edge) else {
                return Vec::new();
            };
            let ends = (e.start != e.end).then(|| {
                let at = |v| solid.vertices.get(v).map(|v| v.point);
                (at(e.start), at(e.end))
            });
            let mut out = Vec::new();
            if let Some((a, b)) = ends {
                out.extend(a.map(|p| (p, SnapKind::End)));
                out.extend(b.map(|p| (p, SnapKind::End)));
                out.push((
                    e.curve.point(mid_param(&e.curve, e.t0, e.t1)),
                    SnapKind::Mid,
                ));
            }
            out.extend(center_of(&e.curve).map(|c| (c, SnapKind::Center)));
            out
        }
        MeasureTarget::Face(r) => solid_of(state, r.body)
            .and_then(|s| circular_face_center(s, r))
            .map(|c| vec![(c, SnapKind::Center)])
            .unwrap_or_default(),
        MeasureTarget::SketchCurve { sketch, curve } => {
            let Some(curve) = sketch_of(state, sketch).and_then(|sk| sk.curve_world(curve)) else {
                return Vec::new();
            };
            curve_snaps(&curve)
        }
        MeasureTarget::SectionEdge { body, edge } => {
            let Some(curve) = section_contour_of(state, body).and_then(|c| c.edges.get(edge))
            else {
                return Vec::new();
            };
            curve_snaps(curve)
        }
        _ => Vec::new(),
    }
}

/// Unter diesem Abstand gelten Anfang und Ende einer Kurve als derselbe Punkt (geschlossen).
fn closed_gap(a: DVec3, b: DVec3) -> f64 {
    1.0e-9 * (1.0 + a.abs().max_element().max(b.abs().max_element()))
}

/// Fangpunkte einer Kurve mit Parameterbereich: offen = zwei Enden und Mitte, dazu der Mittelpunkt
/// von Kreis, Bogen und Ellipse.
fn curve_snaps(&(ref c, t0, t1): &(Curve, f64, f64)) -> Vec<(DVec3, SnapKind)> {
    let (a, b) = (c.point(t0), c.point(t1));
    let mut out = Vec::new();
    if a.distance(b) > closed_gap(a, b) {
        out.push((a, SnapKind::End));
        out.push((b, SnapKind::End));
        out.push((c.point(mid_param(c, t0, t1)), SnapKind::Mid));
    }
    out.extend(center_of(c).map(|p| (p, SnapKind::Center)));
    out
}

/// Mittelpunkt von Kreis und Ellipse.
fn center_of(c: &Curve) -> Option<DVec3> {
    match c {
        Curve::Circle { frame, .. } | Curve::Ellipse { frame, .. } => Some(frame.origin),
        _ => None,
    }
}

/// Mitte einer ebenen Fläche, deren Außenrand nur aus Kreisstücken um denselben Mittelpunkt mit
/// demselben Radius besteht.
fn circular_face_center(solid: &Solid, r: FaceRef) -> Option<DVec3> {
    circular_face_circle(solid, r).map(|(frame, _)| frame.origin)
}

/// Der Randkreis einer ebenen kreisförmigen Fläche (Lage und Radius), siehe
/// [`circular_face_center`].
fn circular_face_circle(solid: &Solid, r: FaceRef) -> Option<(Frame, f64)> {
    let f = solid.faces.get(r.face)?;
    let Surface::Plane { .. } = f.surface else {
        return None;
    };
    let mut circle: Option<(Frame, f64)> = None;
    for he in &f.outer.half_edges {
        let Curve::Circle { frame, radius } = &solid.edges.get(he.edge)?.curve else {
            return None;
        };
        match circle {
            None => circle = Some((*frame, *radius)),
            Some((c, rr)) => {
                let tol = 1.0e-9 * (1.0 + rr);
                if c.origin.distance(frame.origin) > tol || (rr - radius).abs() > tol {
                    return None;
                }
            }
        }
    }
    circle
}

/// Parameter der Mitte nach Bogenlänge zwischen `t0` und `t1` (Gerade und Kreis genau, sonst
/// über eine feine Abtastung).
fn mid_param(c: &Curve, t0: f64, t1: f64) -> f64 {
    const N: usize = 512;
    match c {
        Curve::Line { .. } | Curve::Circle { .. } => 0.5 * (t0 + t1),
        _ => {
            let ts: Vec<f64> = (0..=N)
                .map(|i| t0 + (t1 - t0) * i as f64 / N as f64)
                .collect();
            let lens: Vec<f64> = ts
                .windows(2)
                .map(|w| c.point(w[0]).distance(c.point(w[1])))
                .collect();
            let half = 0.5 * lens.iter().sum::<f64>();
            let mut acc = 0.0;
            for (i, l) in lens.iter().enumerate() {
                if acc + l >= half && *l > 0.0 {
                    return ts[i] + (ts[i + 1] - ts[i]) * (half - acc) / l;
                }
                acc += l;
            }
            0.5 * (t0 + t1)
        }
    }
}

/// Sehstrahl durch `cursor` in Weltkoordinaten (wie [`AppState::pick_with`]).
fn ray(state: &AppState, cursor: Vec2, viewport: Vec2) -> Option<(DVec3, DVec3)> {
    if viewport.x < 1.0 || viewport.y < 1.0 {
        return None;
    }
    let ndc = Vec2::new(
        2.0 * cursor.x / viewport.x - 1.0,
        1.0 - 2.0 * cursor.y / viewport.y,
    );
    let (o, d) = state.camera().ray(ndc);
    let (o, d) = (o.as_dvec3(), d.as_dvec3());
    (o.is_finite() && d.is_finite() && d.length_squared() > 0.0).then_some((o, d))
}

/// Strahllänge bis zur Ebene `frame` (z = Normale); `None` parallel oder hinter der Kamera.
fn ray_plane(o: DVec3, d: DVec3, frame: &Frame) -> Option<f64> {
    let denom = d.dot(frame.z);
    if !denom.is_finite() || denom.abs() < 1.0e-9 * d.length() {
        return None;
    }
    let s = (frame.origin - o).dot(frame.z) / denom;
    (s.is_finite() && s > 0.0).then_some(s)
}

// ---- Umwandlung -------------------------------------------------------------------------------

/// `t` neu geprüft im jetzigen Stand: die Auswahl (ein Punkt mit seinem neuen Ort) und ihr
/// Element; `None`, wenn es sie nicht mehr gibt.
pub fn resolve(state: &AppState, t: &MeasureTarget) -> Option<(MeasureTarget, Element)> {
    let e = to_element(state, t)?;
    let t = match (*t, &e) {
        (MeasureTarget::Point { snap, origin, .. }, Element::Point(at)) => MeasureTarget::Point {
            at: *at,
            snap,
            origin,
        },
        (t, _) => t,
    };
    Some((t, e))
}

/// `t` als messbares [`Element`] in Weltkoordinaten (Spec §12.9). Netz-Körper mit dem vollen
/// Netz (nicht der Vorschau der Ansicht); Skizzenkurven genau über [`Sketch::curve_world`];
/// Profile als Schleifen genauer Kurvenstücke. `None`, wenn es das Element nicht mehr gibt.
pub fn to_element(state: &AppState, t: &MeasureTarget) -> Option<Element> {
    Some(match *t {
        MeasureTarget::Point { origin, at, .. } => match origin {
            Some(o) => Element::Point(origin_point(state, o)?),
            None => Element::Point(at),
        },
        MeasureTarget::Edge(r) => {
            solid_of(state, r.body)?.edges.get(r.edge)?;
            Element::Edge {
                solid: shared_solid(state, r.body)?,
                edge: r.edge,
            }
        }
        MeasureTarget::Face(r) => {
            solid_of(state, r.body)?.faces.get(r.face)?;
            Element::Face {
                solid: shared_solid(state, r.body)?,
                face: r.face,
            }
        }
        MeasureTarget::Body(i) => match state.measure_bodies.get(state, i)? {
            SharedBody::Solid(solid) => Element::Body { solid },
            SharedBody::Mesh(mesh) => Element::MeshBody { mesh },
        },
        MeasureTarget::Plane(_) | MeasureTarget::UcsPlane(..) => {
            let PlaneRect { frame, .. } = plane_target_rect(state, t)?;
            Element::Plane { frame }
        }
        MeasureTarget::SketchCurve { sketch, curve } => {
            let (curve, t0, t1) = sketch_of(state, sketch)?.curve_world(curve)?;
            Element::Curve { curve, t0, t1 }
        }
        // Ein ausgeblendeter Schwerpunkt ist kein Messpunkt (P1-13): die Auswahl fällt weg.
        MeasureTarget::CenterOfMass(id) => {
            state.document.analysis(id).filter(|a| a.visible)?;
            Element::Point(crate::center_of_mass::point_of(state, id)?)
        }
        MeasureTarget::SectionEdge { body, edge } => {
            let (curve, t0, t1) = section_contour_of(state, body)?.edges.get(edge)?.clone();
            Element::Curve { curve, t0, t1 }
        }
        MeasureTarget::SectionRegion { body, region } => {
            let c = section_contour_of(state, body)?;
            Element::Profile {
                loops: c.regions.get(region)?.loops.clone(),
                frame: c.frame,
            }
        }
        MeasureTarget::SketchProfile { sketch, profile } => {
            let sk = sketch_of(state, sketch)?;
            let profiles = match sketch {
                SketchSource::Finished(id) => state.measure_profiles.get(id, sk),
                SketchSource::Open => state.profile_cache.get(sk),
            };
            let p = profiles.profiles.get(profile)?;
            let frame = *sk.frame();
            let tol = *sk.tolerance();
            let loops = std::iter::once(&p.outer)
                .chain(&p.holes)
                .map(|lp| loop_curves(lp, &frame, &tol))
                .collect::<Option<Vec<_>>>()?;
            Element::Profile { loops, frame }
        }
    })
}

/// Der geteilte exakte Körper des Körpers `body` (keine Netz-Körper).
fn shared_solid(state: &AppState, body: usize) -> Option<Arc<Solid>> {
    match state.measure_bodies.get(state, body)? {
        SharedBody::Solid(s) => Some(s),
        SharedBody::Mesh(_) => None,
    }
}

/// Der exakte Körper des Körpers `body` (keine Netz-Körper).
fn solid_of(state: &AppState, body: usize) -> Option<&Solid> {
    state
        .bodies
        .get(body)
        .filter(|b| b.kind != BodyKind::Mesh)
        .map(|b| &*b.solid)
}

/// Die Skizze einer Auswahl: fertig aus dem Dokument, offen aus dem Entwurf.
fn sketch_of(state: &AppState, src: SketchSource) -> Option<&Sketch> {
    match src {
        SketchSource::Finished(id) => state.document.sketch_of(id),
        SketchSource::Open => state.session_sketch(),
    }
}

/// Eine Profilschleife (Skizzenkoordinaten) als Kurvenstücke in Weltkoordinaten, je mit
/// steigendem Parameterbereich in Schleifenrichtung (das Ende jedes Stücks ist der Anfang des
/// nächsten): Strecke als `Curve::Line`, Bogen als `Curve::Circle` (Lage wie beim Extrudieren;
/// im Uhrzeigersinn mit umgedrehtem `y` und `z`, Winkel `-a0 .. -a0 - sweep`), Freiformstück als
/// `Curve::Nurbs` (Kontrollpunkte in die Welt gelegt, genau). Entartete Stücke (Länge oder
/// Radius unter `tol.linear`) fallen weg; `None` für eine offene Schleife.
pub fn loop_curves(
    lp: &ProfileLoop,
    frame: &Frame,
    tol: &Tolerance,
) -> Option<Vec<(Curve, f64, f64)>> {
    if !lp.is_closed(tol) {
        return None;
    }
    let mut from = lp.start;
    let mut out = Vec::with_capacity(lp.segments.len());
    for seg in &lp.segments {
        let to = segment_end(from, seg);
        match seg {
            Segment::Line { to } => {
                let (a, b) = (frame.point_2d(from), frame.point_2d(*to));
                let len = a.distance(b);
                if len > tol.linear && len.is_finite() {
                    out.push((
                        Curve::Line {
                            origin: a,
                            dir: (b - a) / len,
                        },
                        0.0,
                        len,
                    ));
                }
            }
            &Segment::Arc { center, sweep } => {
                let rel = from - center;
                let radius = rel.length();
                if !(radius.is_finite() && sweep.is_finite())
                    || radius <= tol.linear
                    || sweep.abs() <= tol.angular
                {
                    from = to;
                    continue;
                }
                let a0 = rel.y.atan2(rel.x);
                let origin = frame.point_2d(center);
                // Gegen den Uhrzeigersinn: Lage der Skizze, Winkel a0 .. a0 + sweep. Im
                // Uhrzeigersinn: y und z umgedreht; der Punkt zum Winkel a liegt dort bei −a,
                // also läuft −a0 .. −a0 − sweep steigend in Schleifenrichtung.
                let (circle, t0) = if sweep > 0.0 {
                    (Frame { origin, ..*frame }, a0)
                } else {
                    (
                        Frame {
                            origin,
                            x: frame.x,
                            y: -frame.y,
                            z: -frame.z,
                        },
                        -a0,
                    )
                };
                out.push((
                    Curve::Circle {
                        frame: circle,
                        radius,
                    },
                    t0,
                    t0 + sweep.abs(),
                ));
            }
            Segment::Nurbs { curve } => {
                let world = curve.transformed(|p| frame.point(p.x, p.y, p.z)).ok()?;
                let (lo, hi) = world.domain();
                out.push((Curve::nurbs(world), lo, hi));
            }
        }
        from = to;
    }
    Some(out)
}

#[cfg(test)]
mod section_priority_tests {
    use super::section_edge_wins;

    #[test]
    fn section_edge_closer_wins() {
        assert!(section_edge_wins(1.0, Some(3.0)));
    }

    #[test]
    fn model_edge_clearly_closer_wins() {
        assert!(!section_edge_wins(4.0, Some(1.0)));
    }

    #[test]
    fn equal_distance_goes_to_section_edge() {
        assert!(section_edge_wins(2.5, Some(2.5)));
    }

    #[test]
    fn without_model_distance_section_edge_stays() {
        assert!(section_edge_wins(5.0, None));
    }
}

#[cfg(test)]
mod choose_snap_tests {
    use super::{SnapCandidate, choose_snap};

    fn c(px: f32, visible: bool, depth: f64) -> SnapCandidate {
        SnapCandidate { px, visible, depth }
    }

    #[test]
    fn choose_snap_prefers_visible_within_four_pixels() {
        // Sichtbarer innerhalb von 4 px über dem besten gewinnt.
        assert_eq!(
            choose_snap(&[c(1.0, false, 1.0), c(4.5, true, 9.0)]),
            Some(1)
        );
        // Weiter weg als 4 px: der nähere verdeckte bleibt.
        assert_eq!(
            choose_snap(&[c(1.0, false, 1.0), c(5.5, true, 9.0)]),
            Some(0)
        );
        // Fast übereinander im Bild (Unterschied höchstens 3 px): der näher zur Kamera.
        assert_eq!(
            choose_snap(&[c(2.0, true, 9.0), c(2.3, true, 3.0)]),
            Some(1)
        );
        assert_eq!(
            choose_snap(&[c(2.0, true, 9.0), c(4.9, true, 3.0)]),
            Some(1)
        );
        // Mehr als 3 px Unterschied: der kleinere Bildabstand.
        assert_eq!(
            choose_snap(&[c(2.0, true, 9.0), c(5.5, true, 3.0)]),
            Some(0)
        );
        // Nur Verdeckte: der kleinste Bildabstand.
        assert_eq!(
            choose_snap(&[c(5.0, false, 1.0), c(1.5, false, 9.0)]),
            Some(1)
        );
        assert_eq!(choose_snap(&[]), None);
    }
}
