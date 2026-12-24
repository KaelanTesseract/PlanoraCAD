//! Fangpunkte der 3D-Ansicht für das Fenster „Benutzerkoordinatensystem (BKS)“ (TP 7 E3, Spec 7
//! und Abgleich E3): Unter dem Zeiger bietet jede Geometrie ihre Punkte an, ein Klick nimmt den
//! nächsten.
//! - Ecke, Skizzenpunkt, Konstruktionspunkt, Ursprung eines früheren BKS: der Punkt selbst.
//! - Kante, Skizzenkurve: Anfang, Mitte, Ende; geschlossener Kreis, geschlossene Ellipse: nur der
//!   Mittelpunkt.
//! - Skizzenprofil: die Mitte seines Begrenzungsrechtecks. Punkte, Kanten und Skizzenkurven gehen
//!   vor; gegen eine Körperfläche gewinnt es, wenn sie nicht vor ihm liegt.
//! - Ebene Fläche (und Freiform): Flächenmitte und die Punkte ihrer Kanten; Zylinder und Kegel:
//!   Anfang, Mitte, Ende der Achse; Kugel und Torus: der Mittelpunkt.
//!
//! Konstruktionsebenen und -achsen sind keine Fangpunkte (Fusion lehnt sie ab). Mit gehaltener
//! Strg-Taste gilt nur die Fläche, die beim Drücken unter dem Zeiger lag.
//!
//! Alle Lagen kommen aus [`planora_feature::snap_frame`], derselben Rechnung wie das Feature: Wo
//! ein Punkt gezeigt wird, landet das BKS. Gerechnet wird nur für die Geometrie unter dem Zeiger
//! und nur, wenn sie oder das Dokument sich ändert ([`SnapCache`]).

use crate::plane_dialog::{is_later, solids};
use crate::state::{AppState, PICK_VERTEX_PX, PickFilter, ProfileHover};
use glam::Vec2;
use planora_feature::axes::AxisEdgeRef;
use planora_feature::planes::PointRef;
use planora_feature::{
    CurveAt, EdgeRef, FaceAt, FeatureId, ProfileSel, RefCache, SnapRef, UcsFeature, UcsPart,
};
use planora_kernel::{Edge, Id, Solid, Surface};
use planora_math::{DMat4, DVec3};
use planora_render::{FaceRef, Pick};
use std::cell::{Cell, RefCell};
use std::sync::Arc;

/// Was die Fangwahl in der Ansicht treffen kann. Ebenen und Achsen zählen nicht und verdecken
/// nichts.
pub const SNAP_FILTER: PickFilter = PickFilter {
    sketch_points: true,
    sketch_curves: true,
    points: true,
    ucs: true,
    ucs_axes: false,
    ..PickFilter::POINTS
};

/// Zwei Fangpunkte näher als das (mm) gelten als dieselbe Stelle.
const SAME_PLACE: f64 = 1e-7;

/// Ein Fangpunkt: sein Bezug und seine Lage in der Welt (mm).
#[derive(Clone, Debug, PartialEq)]
pub struct SnapHit {
    pub snap: SnapRef,
    pub pos: DVec3,
    /// Bewegung der Vorschau, in der `pos` liegt ([`AppState::placed_pick`]); `None`: `pos` ist die
    /// Lage im Dokument.
    pub moved: Option<DMat4>,
}

/// Was Ansicht und Fenster „Benutzerkoordinatensystem (BKS)“ teilen, solange es offen ist
/// (zusammen mit [`AppState::plane_pick`]).
#[derive(Clone, Debug, Default)]
pub struct SnapPick {
    /// Ist „Fangpunkt“ das aktive Feld? Sonst nimmt die Ansicht Achsrichtungen (`plane_pick`).
    pub active: bool,
    /// Die mit Strg gehaltene Fläche.
    pub held: Option<FaceRef>,
    /// Steht die gehaltene Fläche an ihrer Stelle in der Vorschau?
    pub(crate) held_moved: bool,
    /// Die Fangpunkte der Geometrie unter dem Zeiger (als Punktsymbole gezeichnet).
    pub hits: Arc<[SnapHit]>,
    /// Das Profil unter dem Zeiger, dessen Mitte der Fangpunkt ist (hervorgehoben).
    pub profile: Option<ProfileHover>,
    /// Der Fangpunkt, den ein Klick jetzt nimmt (hervorgehoben).
    pub hover: Option<SnapHit>,
    /// Der letzte Klick, den das Fenster noch nicht abgeholt hat.
    pub clicked: Option<SnapHit>,
}

impl SnapPick {
    /// Ein Griff nimmt den Zeiger ([`crate::ucs_grip`]): keine Fangpunkte; ein noch nicht
    /// abgeholter Klick bleibt, ebenso die gehaltene Fläche, solange Strg unten ist (`hold`).
    pub(crate) fn release(&mut self, hold: bool) {
        *self = SnapPick {
            active: self.active,
            held: self.held.filter(|_| hold),
            held_moved: self.held_moved,
            clicked: self.clicked.take(),
            ..SnapPick::default()
        };
    }
}

/// Was Fangpunkte hat: Geometrie der Auswahl oder ein Skizzenprofil (dafür gibt es kein
/// [`Pick`]).
#[derive(Clone, Copy, Debug, PartialEq)]
enum Target {
    Pick(Pick),
    Profile(ProfileHover),
}

/// Wozu die gemerkten Fangpunkte gelten.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Key {
    target: Target,
    edits: u64,
    bodies: u64,
    editing: Option<FeatureId>,
}

/// Die Fangpunkte der zuletzt überfahrenen Geometrie; liegt im [`AppState`], nicht im Dokument.
#[derive(Debug, Default)]
pub struct SnapCache {
    entry: RefCell<Option<(Key, Arc<[SnapHit]>)>>,
    computed: Cell<usize>,
}

impl SnapCache {
    /// Wie oft bisher tatsächlich gerechnet wurde (für Tests).
    pub fn computed(&self) -> usize {
        self.computed.get()
    }
}

/// Liegt alles, worauf `uf` verweist, im Verlauf vor `editing`? Ohne Bearbeitung immer. So sind
/// weder das BKS selbst noch seine Kinder oder spätere Features wählbar.
pub(crate) fn builds_on_earlier(
    state: &AppState,
    editing: Option<FeatureId>,
    uf: &UcsFeature,
) -> bool {
    uf.dependencies()
        .into_iter()
        .all(|id| !is_later(state, editing, id))
}

/// Der Fangpunkt `snap`, wenn er für `editing` wählbar ist und das Feature ihn berechnen kann.
fn snap_hit<'a>(
    state: &AppState,
    editing: Option<FeatureId>,
    solids: &[&'a Solid],
    cache: &RefCache<'a>,
    snap: SnapRef,
) -> Option<SnapHit> {
    let uf = UcsFeature::new(snap);
    if !builds_on_earlier(state, editing, &uf) {
        return None;
    }
    let tol = &state.kernel.tolerance;
    let frame =
        planora_feature::snap_frame_cached(&state.document, &uf.snap, solids, tol, cache).ok()?;
    Some(SnapHit {
        snap: uf.snap,
        pos: frame.origin,
        moved: None,
    })
}

/// Der Fangpunkt eines Skizzenprofils: die Mitte.
fn profile_candidate(state: &AppState, p: ProfileHover) -> Option<SnapHit> {
    let sk = state.document.sketch_of(p.sketch)?;
    let profiles = state.measure_profiles.get(p.sketch, sk);
    let snap = SnapRef::Profile {
        sketch: p.sketch,
        profile: ProfileSel::Refs(vec![profiles.refs.get(p.index)?.clone()]),
    };
    // Ein Profil liest keine Körper.
    snap_hit(state, state.construct_editing, &[], &RefCache::new(), snap)
}

/// Hätte `pick` Fangpunkte, wenn es im Verlauf vor `editing` läge? Dann ist es die eigene oder
/// spätere Geometrie, keine falsche Auswahl.
pub(crate) fn only_too_late(state: &AppState, editing: Option<FeatureId>, pick: &Pick) -> bool {
    let id = match *pick {
        Pick::Point(id) | Pick::Ucs(id) | Pick::UcsPart(id, UcsPart::Origin) => Some(id),
        Pick::SketchPoint { sketch, .. } | Pick::SketchCurve { sketch, .. } => Some(sketch),
        _ => None,
    };
    match id {
        // Auch wenn es beim Bearbeiten (Marker davor) gerade nicht berechnet ist.
        Some(id) => is_later(state, editing, id),
        None => {
            editing.is_some()
                && candidates(state, editing, pick).is_empty()
                && !candidates(state, None, pick).is_empty()
        }
    }
}

/// Die Fangpunkte der Geometrie `pick` in der Reihenfolge der Moduldoku, jede Stelle einmal (bei
/// Flächen gilt an einer Ecke die im Umlauf erste Kante). Leer für alles, was keine hat, und beim
/// Bearbeiten ([`AppState::construct_editing`]) für Geometrie, die nicht davor liegt.
pub fn snap_candidates(state: &AppState, pick: &Pick) -> Vec<SnapHit> {
    candidates(state, state.construct_editing, pick)
}

/// [`snap_candidates`] für das bearbeitete Feature `editing` (`None`: alles ist wählbar).
fn candidates(state: &AppState, editing: Option<FeatureId>, pick: &Pick) -> Vec<SnapHit> {
    let tol = &state.kernel.tolerance;
    let all = solids(state);
    let cache = RefCache::new();
    let hit = |snap: SnapRef| snap_hit(state, editing, &all, &cache, snap);
    // Kurve: Hat sie einen Mittelpunkt (nur geschlossene Kreise und Ellipsen), nur ihn.
    let on_curve = |make: &dyn Fn(CurveAt) -> SnapRef| -> Vec<SnapHit> {
        match hit(make(CurveAt::Center)) {
            Some(center) => vec![center],
            None => [CurveAt::Start, CurveAt::Middle, CurveAt::End]
                .into_iter()
                .filter_map(|at| hit(make(at)))
                .collect(),
        }
    };
    let solid_of = |body: usize| -> Option<&Solid> {
        (!state.is_mesh(body))
            .then(|| state.bodies.get(body).map(|b| &*b.solid))
            .flatten()
    };
    let edge_ref = |body: usize, edge: Id<Edge>| -> Option<EdgeRef> {
        EdgeRef::from_edge_cached(solid_of(body)?, edge, tol, &cache).ok()
    };
    let point = |p: PointRef| hit(SnapRef::Point(p)).into_iter().collect::<Vec<_>>();
    let mut hits = match *pick {
        Pick::Vertex { body, edge, end } => edge_ref(body, edge)
            .map(|edge| point(PointRef::EdgeEnd { edge, end }))
            .unwrap_or_default(),
        Pick::SketchPoint { sketch, point: p } => point(PointRef::SketchPoint { sketch, point: p }),
        Pick::Point(id) => point(PointRef::Construction(id)),
        Pick::Ucs(id) | Pick::UcsPart(id, UcsPart::Origin) => point(PointRef::Ucs(id)),
        Pick::Edge(e) => edge_ref(e.body, e.edge)
            .map(|edge| {
                on_curve(&|at| SnapRef::Curve {
                    curve: AxisEdgeRef::Body(edge.clone()),
                    at,
                })
            })
            .unwrap_or_default(),
        Pick::SketchCurve { sketch, curve } => on_curve(&|at| SnapRef::Curve {
            curve: AxisEdgeRef::Sketch { sketch, curve },
            at,
        }),
        Pick::Face(f) => {
            let Some(solid) = solid_of(f.body) else {
                return Vec::new();
            };
            let Some(shape) = solid.faces.get(f.face) else {
                return Vec::new();
            };
            let Ok(face) = planora_feature::FaceRef::from_face_cached(solid, f.face, tol, &cache)
            else {
                return Vec::new();
            };
            let on_face = |at: FaceAt| SnapRef::Face {
                face: face.clone(),
                at,
            };
            match &shape.surface {
                Surface::Cylinder { .. } | Surface::Cone { .. } => {
                    [FaceAt::AxisStart, FaceAt::AxisMiddle, FaceAt::AxisEnd]
                        .into_iter()
                        .filter_map(|at| hit(on_face(at)))
                        .collect()
                }
                Surface::Sphere { .. } | Surface::Torus { .. } => {
                    hit(on_face(FaceAt::Center)).into_iter().collect()
                }
                _ => {
                    let mut out: Vec<SnapHit> = hit(on_face(FaceAt::Center)).into_iter().collect();
                    let loops = std::iter::once(&shape.outer).chain(&shape.inner);
                    for half in loops.flat_map(|l| l.without_slits().half_edges) {
                        let Some(edge) = edge_ref(f.body, half.edge) else {
                            continue;
                        };
                        out.extend(on_curve(&|at| {
                            on_face(FaceAt::OnEdge {
                                edge: edge.clone(),
                                at,
                            })
                        }));
                    }
                    out
                }
            }
        }
        _ => Vec::new(),
    };
    let mut seen: Vec<DVec3> = Vec::new();
    hits.retain(|h| {
        let new = seen.iter().all(|p| p.distance(h.pos) > SAME_PLACE);
        if new {
            seen.push(h.pos);
        }
        new
    });
    hits
}

/// Wie [`snap_candidates`], solange sich weder die Geometrie noch das Dokument ändert, aus dem
/// Speicher.
fn cached(state: &AppState, target: Target) -> Arc<[SnapHit]> {
    let key = Key {
        target,
        edits: state.document.edit_count(),
        bodies: state.bodies_revision,
        editing: state.construct_editing,
    };
    let cache = &state.snap_cache;
    if let Some((k, hits)) = &*cache.entry.borrow()
        && *k == key
    {
        return Arc::clone(hits);
    }
    let hits: Arc<[SnapHit]> = match target {
        Target::Pick(pick) => snap_candidates(state, &pick).into(),
        Target::Profile(p) => profile_candidate(state, p).into_iter().collect(),
    };
    cache.computed.set(cache.computed.get() + 1);
    *cache.entry.borrow_mut() = Some((key, Arc::clone(&hits)));
    hits
}

/// Die Fangpunkte `hits` an ihrer Stelle in der Vorschau, wenn ihr Körper dort getroffen ist
/// (`moved`).
fn placed(state: &AppState, moved: bool, hits: Arc<[SnapHit]>) -> Arc<[SnapHit]> {
    let Some(p) = state.placed_pick().filter(|_| moved) else {
        return hits;
    };
    let at = |h: &SnapHit| SnapHit {
        snap: h.snap.clone(),
        pos: p.matrix.transform_point3(h.pos),
        moved: Some(p.matrix),
    };
    hits.iter().map(at).collect()
}

/// Die Geometrie unter dem Zeiger mit ihren Fangpunkten (und ob ihr Körper an seiner Stelle in
/// der Vorschau getroffen ist). Ein Punkt, ein BKS oder eine Skizze ohne
/// Fangpunkt (beim Bearbeiten: später im Verlauf) steht nicht im Weg, was dahinter liegt, zählt;
/// Körper verdecken wie sonst.
fn hovered(
    state: &AppState,
    pointer: Vec2,
    viewport: Vec2,
) -> Option<(Target, bool, Arc<[SnapHit]>)> {
    let mut filter = SNAP_FILTER;
    loop {
        let found = state.pick_placed_in(state.camera(), pointer, viewport, filter);
        let pick = found.map(|(pick, _)| pick);
        // Nur eine Fläche oder eine leere Stelle weicht einem Profil. Skizzen, die beim Bearbeiten
        // nicht wählbar sind, stehen einem Profil dahinter nicht im Weg.
        if matches!(pick, None | Some(Pick::Face(_))) {
            let earlier = |id| !is_later(state, state.construct_editing, id);
            let profile =
                crate::measure_target::visible_profile_under(state, pointer, viewport, &earlier);
            if let Some((sketch, index)) = profile {
                let target = Target::Profile(ProfileHover { sketch, index });
                let hits = cached(state, target);
                if !hits.is_empty() {
                    return Some((target, false, hits));
                }
            }
        }
        let (pick, moved) = found?;
        // Die Pfeile eines BKS sind keine Fangpunkte: Dort liegt oft eine Kante.
        let on_target = match pick {
            Pick::Ucs(id) => on_ucs_center(state, id, pointer, viewport),
            _ => true,
        };
        if on_target {
            let target = Target::Pick(pick);
            let hits = cached(state, target);
            if !hits.is_empty() {
                return Some((target, moved, placed(state, moved, hits)));
            }
        }
        // Jede Runde schaltet eine Art ab: Die Schleife endet.
        match pick {
            Pick::Point(_) | Pick::UcsPart(..) => filter.points = false,
            Pick::Ucs(_) => filter.ucs = false,
            Pick::SketchPoint { .. } => filter.sketch_points = false,
            Pick::SketchCurve { .. } => filter.sketch_curves = false,
            _ => return None,
        }
    }
}

/// Liegt der Zeiger auf dem Ursprung des BKS `id` und nicht nur auf einem seiner Pfeile?
pub(crate) fn on_ucs_center(
    state: &AppState,
    id: FeatureId,
    pointer: Vec2,
    viewport: Vec2,
) -> bool {
    let frame = state.document.ucs_frame(id);
    frame
        .and_then(|f| state.camera().project(f.origin.as_vec3(), viewport))
        .is_some_and(|c| c.distance(pointer) <= PICK_VERTEX_PX)
}

/// Die Fangpunkte der Fläche `face` und der nächste davon, höchstens `max_px` vom Zeiger.
pub(crate) fn face_snap_at(
    state: &AppState,
    face: FaceRef,
    pointer: Vec2,
    viewport: Vec2,
    max_px: f32,
) -> (Arc<[SnapHit]>, Option<SnapHit>) {
    let hits = cached(state, Target::Pick(Pick::Face(face)));
    let close = nearest(state, pointer, viewport, &hits).filter(|h| {
        let at = state.camera().project(h.pos.as_vec3(), viewport);
        at.is_some_and(|s| s.distance(pointer) <= max_px)
    });
    (hits, close)
}

/// Der im Bild nächste Fangpunkt (bei Gleichstand der erste).
fn nearest(state: &AppState, pointer: Vec2, viewport: Vec2, hits: &[SnapHit]) -> Option<SnapHit> {
    hits.iter()
        .filter_map(|h| {
            let s = state.camera().project(h.pos.as_vec3(), viewport)?;
            Some((h, s.distance(pointer)))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(h, _)| h.clone())
}

/// Der Fangpunkt unter dem Zeiger; mit `held_face` (Strg gehalten) der nächste dieser Fläche,
/// gleich wo der Zeiger steht. Zeiger und Ansicht in logischen Punkten.
pub fn snap_at(
    state: &AppState,
    pointer: Vec2,
    viewport: Vec2,
    held_face: Option<&FaceRef>,
) -> Option<SnapHit> {
    let hits = match held_face {
        Some(f) => cached(state, Target::Pick(Pick::Face(*f))),
        None => hovered(state, pointer, viewport)?.2,
    };
    nearest(state, pointer, viewport, &hits)
}

/// Eingaben der Ansicht, solange das Feld „Fangpunkt“ aktiv ist: Fangpunkte unter dem Zeiger
/// zeigen, mit Strg die Fläche halten, der Klick nimmt den hervorgehobenen.
pub(crate) fn view_input(
    ui: &egui::Ui,
    response: &egui::Response,
    rect: egui::Rect,
    state: &mut AppState,
) {
    let hold = ui.input(|i| i.modifiers.command);
    let viewport = Vec2::new(rect.width(), rect.height());
    let pointer = response
        .hover_pos()
        .map(|p| Vec2::new(p.x - rect.left(), p.y - rect.top()));
    let mut held = state
        .snap_pick
        .as_ref()
        .and_then(|p| p.held)
        .filter(|_| hold);
    let mut held_moved = state.snap_pick.as_ref().is_some_and(|p| p.held_moved);
    if hold && held.is_none() {
        let found = pointer.and_then(|p| state.nearest_face_placed(state.camera(), p, viewport));
        held_moved = found.is_some_and(|(_, moved, _)| moved);
        held = found
            .map(|(body, _, hit)| FaceRef {
                body,
                face: hit.face,
            })
            .filter(|f| !cached(state, Target::Pick(Pick::Face(*f))).is_empty());
    }
    let found = pointer.and_then(|p| {
        let (target, moved, hits) = match held.map(|f| Target::Pick(Pick::Face(f))) {
            Some(face) => {
                let hits = placed(state, held_moved, cached(state, face));
                (face, held_moved, hits)
            }
            None => hovered(state, p, viewport)?,
        };
        let hover = nearest(state, p, viewport, &hits);
        // Hervorgehoben wird an der Stelle im Dokument: für einen bewegten Körper falsch.
        Some(((!moved).then_some(target), hits, hover))
    });
    let (target, hits, hover) = found.unwrap_or_default();
    let (pick, profile) = match target {
        Some(Target::Pick(pick)) => (Some(pick), None),
        Some(Target::Profile(p)) => (None, Some(p)),
        None => (None, None),
    };
    state.set_hover(pick);
    let clicked = response.clicked();
    if let Some(s) = state.snap_pick.as_mut() {
        if clicked && hover.is_some() {
            s.clicked.clone_from(&hover);
        }
        s.held = held;
        s.held_moved = held_moved;
        s.hits = hits;
        s.profile = profile;
        s.hover = hover;
    }
}
