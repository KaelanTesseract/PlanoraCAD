//! Auswahl, Vorschau und Griffe des Fensters „Bohrung“ (TP 11, Spec §3 und §6). Das aktive Feld
//! ([`HoleField`]) nimmt die Klicks der Ansicht: Fläche und Punkt bzw. Skizzenpunkte, Bezugskanten
//! oder das Ziel von „Bis“.
//!
//! Ohne Fläche stellt ein Skizzenpunkt auf „Aus Skizze“, ohne Skizzenpunkt eine
//! Körperfläche auf „An Punkt“.
//!
//! „An Punkt“ rastet auf Ecken, Mitten gerader Kanten und Mittelpunkte runder Kanten ein und
//! speichert sie als Bezug; daneben gilt der Klickort in der Ebene. Dafür braucht die Ansicht den
//! Zeiger, sie liest ihn über [`HolePick`] ([`view_input`]). Die übrigen Felder wählen über
//! [`AppState::plane_pick`] wie „Drehen“. Aufgeräumt wird mit
//! [`ExtrudeForm::finish`](crate::extrude_dialog::ExtrudeForm::finish).

use crate::extrude_dialog::NOTHING;
use crate::hole_choice::{HoleExtentKind, HoleTapKind, HoleValues, as_shown};
use crate::hole_dialog::{HoleField, HoleForm, HolePlacementKind};
use crate::hole_grip::{HoleGripMove, HoleGripSpec, HoleGrips};
use crate::msg::Msg;
use crate::plane_dialog::{
    PlaneClick, SlotKind, SlotValue, base_of_click, convert_raw, is_later, uses_later_geometry,
};
use crate::state::{AppState, PickFilter};
use glam::Vec2;
use planora_feature::planes::{PlaneBase, PointRef};
use planora_feature::{
    AxisEdgeRef, BodyRef, CenterRef, EdgeRef, FaceRef, FeatureId, FieldKey, HoleAxis, HoleEdge,
    HoleExtent, HoleFeature, HolePlacement, HolePoint, HoleShape, HoleTap, HoleTarget,
    Participants, RefCache, curve_center,
};
use planora_kernel::{Curve, Edge, Face, Id, Solid};
use planora_math::{DVec2, DVec3, Frame};
use planora_render::Pick;
use planora_sketch::model::PointId;
use planora_sketch::plane_of_face;
use std::sync::Arc;

/// Fangabstand zu Ecken, Kantenmitten und Mittelpunkten in Pixeln.
const SNAP_PX: f32 = 10.0;
/// Zwei Fangpunkte näher als das (mm) gelten als dieselbe Stelle.
const SAME_PLACE: f64 = 1e-7;
/// Sinus des Winkels, bis zu dem zwei Skizzenebenen als parallel gelten.
const PARALLEL: f64 = 1e-6;

/// Fläche und Punkt von „An Punkt“. Gerade Kanten zählen nur, wo eine Fläche unter dem Zeiger
/// liegt oder ein Fangpunkt nah ist.
const POINT_FILTER: PickFilter = PickFilter {
    planes: true,
    edges: true,
    faces: true,
    sketch_points: true,
    points: true,
    ..NOTHING
};

/// „Aus Skizze“ ohne Punkt: Skizzenpunkte und Körperflächen, keine Ebenen.
const FACE_FILTER: PickFilter = PickFilter {
    planes: false,
    points: false,
    ..POINT_FILTER
};

/// Eine Stelle für „An Punkt“.
#[derive(Clone, Debug, PartialEq)]
pub struct HoleHit {
    /// Die Ebene, in der die Stelle liegt; `None`: Es bleibt die gewählte.
    pub plane: Option<PlaneBase>,
    /// Der Bezug, auf den der Zeiger einrastet; `None` heißt frei an `pos`.
    pub point: Option<HolePoint>,
    pub pos: DVec3,
}

/// Wozu gemerkte Fangpunkte gelten: Fläche, Stand des Dokuments und der Körper, Bearbeitung.
type SnapKey = (planora_render::FaceRef, u64, u64, Option<FeatureId>);

/// Maßlinie eines Abstands zu einer Bezugskante (Messung A3).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HoleEdgeLine {
    pub from: DVec3,
    /// Fußpunkt auf der Kante.
    pub to: DVec3,
    /// Der Abstand wie im Feld (mm).
    pub distance: f64,
}

/// Was Ansicht und Fenster „Bohrung“ teilen, solange es offen ist.
#[derive(Clone, Debug, Default)]
pub struct HolePick {
    /// Nimmt die Ansicht Fläche und Punkt? Auch bei „Aus Skizze“ ohne Punkt: Eine Fläche stellt
    /// dann auf „An Punkt“ um.
    pub active: bool,
    /// Zählen dabei nur Körperflächen, keine Ebenen („Aus Skizze“ ohne Punkt)?
    faces_only: bool,
    /// Die gewählten Bohrungspunkte (hervorgehoben gezeichnet).
    pub marks: Vec<DVec3>,
    /// Maßlinien von der Bohrung zu ihren Bezugskanten.
    pub edge_lines: Vec<HoleEdgeLine>,
    /// Fangpunkte der Fläche unter dem Zeiger.
    pub hits: Arc<[HoleHit]>,
    /// Die Stelle, die ein Klick jetzt nimmt.
    pub hover: Option<HoleHit>,
    /// Der letzte Klick, den das Fenster noch nicht abgeholt hat.
    pub clicked: Option<HoleHit>,
    plane: Option<PlaneBase>,
    editing: Option<FeatureId>,
    cache: Vec<(SnapKey, Arc<[HoleHit]>)>,
}

/// Der Klick, der eine Fläche gewählt hat: Mit ihr als Vorauswahl beginnt die Bohrung dort.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FaceClick {
    face: planora_render::FaceRef,
    at: DVec3,
    bodies: u64,
}

impl AppState {
    /// Merkt die Stelle, an der ein Klick bei `cursor` das Element `pick` wählt (nur Flächen).
    pub fn note_face_click(&mut self, pick: Pick, cursor: Vec2, viewport: Vec2) {
        self.face_click = match pick {
            Pick::Face(face) => self
                .face_point_under(cursor, viewport)
                .filter(|(body, f, _)| (*body, *f) == (face.body, face.face))
                .map(|(_, _, at)| FaceClick {
                    face,
                    at,
                    bodies: self.bodies_revision,
                }),
            _ => None,
        };
    }

    pub(crate) fn clicked_on(&self, face: planora_render::FaceRef) -> Option<DVec3> {
        self.face_click
            .filter(|c| c.face == face && c.bodies == self.bodies_revision)
            .map(|c| c.at)
    }
}

// ---- Fangen ---------------------------------------------------------------------------------

fn solid_of(state: &AppState, body: usize) -> Option<&Solid> {
    let b = state.bodies.get(body).filter(|_| !state.is_mesh(body))?;
    Some(&b.solid)
}

fn flat_face(state: &AppState, body: usize, face: Id<Face>) -> Option<FaceRef> {
    let solid = solid_of(state, body)?;
    plane_of_face(solid, face)?;
    FaceRef::from_face(solid, face, &state.kernel.tolerance).ok()
}

/// Die Fangpunkte der ebenen Fläche `f`: Mittelpunkte runder Kanten, dann Mitten gerader Kanten,
/// dann Ecken; jede Stelle einmal. Beim Bearbeiten fehlen Kanten, die es davor noch nicht gibt.
fn face_hits(
    state: &AppState,
    f: planora_render::FaceRef,
    editing: Option<FeatureId>,
) -> Vec<HoleHit> {
    let (Some(plane), Some(solid)) = (flat_face(state, f.body, f.face), solid_of(state, f.body))
    else {
        return Vec::new();
    };
    let shape = &solid.faces[f.face];
    let cache = RefCache::new();
    let tol = &state.kernel.tolerance;
    let [mut centers, mut mids, mut corners] = [const { Vec::new() }; 3];
    let loops = std::iter::once(&shape.outer).chain(&shape.inner);
    for half in loops.flat_map(|l| l.without_slits().half_edges) {
        let edge = &solid.edges[half.edge];
        let Ok(r) = EdgeRef::from_edge_cached(solid, half.edge, tol, &cache) else {
            continue;
        };
        if uses_later_geometry(
            state,
            editing,
            &SlotValue::Edge(AxisEdgeRef::Body(r.clone())),
        ) {
            continue;
        }
        let [a, b] = [edge.start, edge.end].map(|v| solid.vertices[v].point);
        match &edge.curve {
            Curve::Circle { frame, .. } | Curve::Ellipse { frame, .. } => {
                centers.push((HolePoint::Center(CenterRef::Edge(r.clone())), frame.origin))
            }
            Curve::Line { .. } => mids.push((HolePoint::EdgeMid(r.clone()), (a + b) / 2.0)),
            Curve::Nurbs(_) => {}
        }
        if edge.start != edge.end {
            for (end, pos) in [(false, a), (true, b)] {
                let edge = r.clone();
                corners.push((HolePoint::At(PointRef::EdgeEnd { edge, end }), pos));
            }
        }
    }
    let mut hits: Vec<HoleHit> = Vec::new();
    for (point, pos) in centers.into_iter().chain(mids).chain(corners) {
        if hits.iter().all(|h| h.pos.distance(pos) > SAME_PLACE) {
            hits.push(HoleHit {
                plane: Some(PlaneBase::Face(plane.clone())),
                point: Some(point),
                pos,
            });
        }
    }
    hits
}

impl HolePick {
    fn hits_of(&mut self, state: &AppState, f: planora_render::FaceRef) -> Arc<[HoleHit]> {
        let edits = state.document.edit_count();
        let key = (f, edits, state.bodies_revision, self.editing);
        if let Some((_, hits)) = self.cache.iter().find(|(k, _)| *k == key) {
            return Arc::clone(hits);
        }
        let hits: Arc<[HoleHit]> = face_hits(state, f, self.editing).into();
        // Höchstens die Fläche unter dem Zeiger, die gewählte und die beiden an einer Kante.
        if self.cache.len() >= 4 {
            self.cache.remove(0);
        }
        self.cache.push((key, Arc::clone(&hits)));
        hits
    }

    /// Die Stelle unter dem Zeiger und das Element, das dafür hervorgehoben wird.
    fn find(
        &mut self,
        state: &AppState,
        pointer: Vec2,
        viewport: Vec2,
    ) -> (Option<PlaneClick>, Option<HoleHit>) {
        self.hits = Arc::default();
        let filter = if self.faces_only {
            FACE_FILTER
        } else {
            POINT_FILTER
        };
        let click = state.plane_click_at(pointer, viewport, filter);
        let under = state
            .face_point_under(pointer, viewport)
            .and_then(|(body, face, at)| {
                let plane = PlaneBase::Face(flat_face(state, body, face)?);
                Some((planora_render::FaceRef { body, face }, plane, at))
            });
        let hit = match click {
            Some(PlaneClick::View(
                Pick::SketchPoint { .. }
                | Pick::Point(_)
                | Pick::UcsPart(_, planora_feature::UcsPart::Origin),
            )) => {
                // Die Fläche dahinter zählt nur, wenn der Punkt auf ihr liegt.
                named_point(state, click).map(|(point, pos)| HoleHit {
                    plane: under
                        .filter(|(_, plane, _)| {
                            let frame = frame_of(state, plane, None);
                            frame.is_some_and(|f| {
                                (pos - f.origin).dot(f.z).abs() <= state.kernel.tolerance.linear
                            })
                        })
                        .map(|(_, plane, _)| plane),
                    point: Some(HolePoint::At(point)),
                    pos,
                })
            }
            Some(
                c
                @ (PlaneClick::Standard(_) | PlaneClick::View(Pick::Plane(_) | Pick::UcsPart(..))),
            ) => base_of_click(state, c).ok().and_then(|plane| {
                let f = frame_of(state, &plane, None)?;
                Some(HoleHit {
                    pos: on_plane(state, &f, pointer, viewport)?,
                    plane: Some(plane),
                    point: None,
                })
            }),
            _ => {
                let edge = match click {
                    Some(PlaneClick::View(Pick::Edge(e))) => Some(e),
                    _ => None,
                };
                let shown = under.as_ref().map(|u| u.0);
                self.snapped(state, pointer, viewport, shown, edge)
                    .or_else(|| {
                        under.map(|(_, plane, pos)| HoleHit {
                            plane: Some(plane),
                            point: None,
                            pos,
                        })
                    })
            }
        };
        (click, hit)
    }

    /// Der Fangpunkt am Zeiger: auf der Fläche darunter, sonst auf der gewählten (die Mitte einer
    /// runden Kante liegt über dem Loch), sonst an der Kante unter dem Zeiger. Auf einer runden
    /// Kante ist es überall ihr Mittelpunkt.
    fn snapped(
        &mut self,
        state: &AppState,
        pointer: Vec2,
        viewport: Vec2,
        under: Option<planora_render::FaceRef>,
        edge: Option<planora_render::EdgeRef>,
    ) -> Option<HoleHit> {
        let mut faces: Vec<planora_render::FaceRef> = under.into_iter().collect();
        if let Some(PlaneBase::Face(r)) = &self.plane {
            faces.extend(find_face(state, r));
        }
        let mut center = None;
        if let Some(e) = edge
            && let Some(solid) = solid_of(state, e.body)
        {
            let at_edge = solid.faces.iter().filter(|(_, x)| {
                let mut loops = std::iter::once(&x.outer).chain(&x.inner);
                loops.any(|l| l.half_edges.iter().any(|h| h.edge == e.edge))
            });
            faces.extend(at_edge.map(|(face, _)| planora_render::FaceRef { body: e.body, face }));
            center = solid.edges.get(e.edge).and_then(|x| curve_center(&x.curve));
        }
        let mut seen = Vec::new();
        for f in faces {
            if seen.contains(&f) {
                continue;
            }
            seen.push(f);
            let hits = self.hits_of(state, f);
            if Some(f) == under {
                self.hits = Arc::clone(&hits);
            }
            let found = match center {
                Some(c) => hits
                    .iter()
                    .find(|h| h.pos.distance(c) <= SAME_PLACE)
                    .cloned(),
                None => nearest(state, pointer, viewport, &hits),
            };
            if found.is_some() {
                return found;
            }
        }
        None
    }
}

/// Der nächste freie Fangpunkt in Reichweite des Zeigers.
fn nearest(state: &AppState, pointer: Vec2, viewport: Vec2, hits: &[HoleHit]) -> Option<HoleHit> {
    let cam = state.camera();
    hits.iter()
        .filter_map(|h| {
            let d = cam.project(h.pos.as_vec3(), viewport)?.distance(pointer);
            (d <= SNAP_PX).then_some((h, d))
        })
        .filter(|(h, _)| state.point_unoccluded(cam, h.pos, viewport))
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(h, _)| h.clone())
}

/// Körper und Fläche der Ansicht zum Bezug `r`.
fn find_face(state: &AppState, r: &FaceRef) -> Option<planora_render::FaceRef> {
    (0..state.bodies.len()).find_map(|body| {
        let solid = solid_of(state, body)?;
        let found = planora_feature::resolve_face(&[solid], r, &state.kernel.tolerance).ok()?;
        Some(planora_render::FaceRef {
            body,
            face: found.face,
        })
    })
}

/// Skizzenpunkt, Konstruktionspunkt oder Ursprung eines BKS mit seiner Lage.
fn named_point(state: &AppState, click: Option<PlaneClick>) -> Option<(PointRef, DVec3)> {
    let value = convert_raw(state, SlotKind::Point, click?, &|_| Ok(())).ok()?;
    let SlotValue::Point(p) = value else {
        return None;
    };
    let pos = match &p {
        PointRef::SketchPoint { sketch, point } => sketch_point(state, *sketch, *point)?,
        PointRef::Construction(id) => state.document.point_pos(*id)?,
        PointRef::Ucs(id) => state.document.ucs_frame(*id)?.origin,
        PointRef::Origin | PointRef::EdgeEnd { .. } => return None,
    };
    Some((p, pos))
}

fn sketch_point(state: &AppState, sketch: FeatureId, point: PointId) -> Option<DVec3> {
    let sk = state.document.sketch_of(sketch)?;
    let p = sk.point_xyz(point).ok()?;
    Some(sk.frame().point(p.x, p.y, p.z))
}

/// Die Körper vor der Bohrung, wie die Berechnung sie sieht.
fn bodies_before(state: &AppState, editing: Option<FeatureId>) -> Vec<BodyRef> {
    let doc = &state.document;
    let list = match editing {
        Some(id) => doc.visible_bodies_before(id),
        None => doc.visible_bodies(),
    };
    list.iter().map(|v| v.body).collect()
}

fn frame_of(state: &AppState, plane: &PlaneBase, editing: Option<FeatureId>) -> Option<Frame> {
    let doc = &state.document;
    let before = bodies_before(state, editing);
    let solids: Vec<&Solid> = before.iter().filter_map(|r| doc.body(*r)).collect();
    planora_feature::planes::resolve_plane_base(doc, plane, &solids, &state.kernel.tolerance).ok()
}

/// Punkt der Ebene `f` unter dem Zeiger.
fn on_plane(state: &AppState, f: &Frame, pointer: Vec2, viewport: Vec2) -> Option<DVec3> {
    let ndc = Vec2::new(
        2.0 * pointer.x / viewport.x - 1.0,
        1.0 - 2.0 * pointer.y / viewport.y,
    );
    let (o, d) = state.camera().ray(ndc);
    let (o, d) = (o.as_dvec3(), d.as_dvec3());
    let along = d.dot(f.z);
    (along.abs() > 1e-9).then(|| o + d * ((f.origin - o).dot(f.z) / along))
}

fn flat(f: &Frame, p: DVec3) -> DVec2 {
    let v = p - f.origin;
    DVec2::new(v.dot(f.x), v.dot(f.y))
}

/// Die Stelle, die ein Klick am Zeiger für „An Punkt“ nähme (Zeiger und Ansicht in logischen
/// Punkten).
pub fn hit_at(state: &AppState, pointer: Vec2, viewport: Vec2) -> Option<HoleHit> {
    let mut pick = state.hole_pick.clone().unwrap_or_default();
    pick.find(state, pointer, viewport).1
}

/// Eingaben der Ansicht, solange „An Punkt“ Fläche und Punkt nimmt: Fangpunkte zeigen, der Klick
/// nimmt die Stelle unter dem Zeiger. Was keine ergibt, geht als gewöhnlicher Klick ans Fenster,
/// das den Grund nennt.
pub(crate) fn view_input(response: &egui::Response, rect: egui::Rect, state: &mut AppState) {
    let Some(mut pick) = state.hole_pick.take() else {
        return;
    };
    let viewport = Vec2::new(rect.width(), rect.height());
    let pointer = response
        .hover_pos()
        .map(|p| Vec2::new(p.x - rect.left(), p.y - rect.top()));
    let (click, hit) = pointer.map_or((None, None), |p| pick.find(state, p, viewport));
    if pointer.is_none() {
        pick.hits = Arc::default();
    }
    crate::viewport::hover_plane_click(state, click);
    if response.clicked() {
        if hit.is_some() {
            pick.clicked.clone_from(&hit);
        } else if let Some(p) = state.plane_pick.as_mut() {
            p.clicked = click;
            p.missed = click.is_none();
        }
    }
    pick.hover = hit;
    state.hole_pick = Some(pick);
}

// ---- Fenster --------------------------------------------------------------------------------

/// Dieselbe Ebene? Flächen zählen nach ihrer Marke: Der Hinweispunkt ändert sich beim Bearbeiten
/// mit der Bohrung selbst.
fn same_plane(a: &PlaneBase, b: &PlaneBase) -> bool {
    match (a, b) {
        (PlaneBase::Face(a), PlaneBase::Face(b)) => (a.origin, &a.role) == (b.origin, &b.role),
        _ => a == b,
    }
}

fn same_edge(a: &EdgeRef, b: &EdgeRef) -> bool {
    a.hint.distance(b.hint) <= SAME_PLACE
}

/// Ziel von „Bis“ aus einem Klick: Fläche (auch gewölbt), Ebene, Ecke oder Konstruktionspunkt.
fn target_of_click(
    state: &AppState,
    click: PlaneClick,
    editing: Option<FeatureId>,
) -> Result<HoleTarget, Msg> {
    let target = match click {
        PlaneClick::View(Pick::Face(f)) => {
            let solid = solid_of(state, f.body).ok_or_else(|| crate::msg!("plane-mesh"))?;
            let r = FaceRef::from_face(solid, f.face, &state.kernel.tolerance);
            HoleTarget::Base(PlaneBase::Face(r.map_err(|e| Msg::Raw(e.to_string()))?))
        }
        PlaneClick::View(
            Pick::Vertex { .. }
            | Pick::Point(_)
            | Pick::UcsPart(_, planora_feature::UcsPart::Origin),
        ) => match convert_raw(state, SlotKind::Point, click, &|_| Ok(()))? {
            SlotValue::Point(p) => HoleTarget::Point(p),
            _ => return Err(crate::msg!("hole-pick-target")),
        },
        _ => HoleTarget::Base(base_of_click(state, click)?),
    };
    let value = match &target {
        HoleTarget::Base(b) => SlotValue::Base(b.clone()),
        HoleTarget::Point(p) => SlotValue::Point(p.clone()),
    };
    check_earlier(state, editing, &value)?;
    Ok(target)
}

/// Lehnt Geometrie ab, die es beim Bearbeiten vor der Bohrung noch nicht gibt.
fn check_earlier(state: &AppState, editing: Option<FeatureId>, v: &SlotValue) -> Result<(), Msg> {
    let later = match v {
        SlotValue::Base(PlaneBase::Plane(id)) => is_later(state, editing, *id),
        _ => uses_later_geometry(state, editing, v),
    };
    if later {
        Err(crate::msg!("hole-later-geometry"))
    } else {
        Ok(())
    }
}

/// Die Lage und die Achsen der Bohrungen dazu, mit dem Stand, zu dem sie gehören.
pub(crate) type AxesFor = ((HolePlacement, bool, u64), Vec<HoleAxis>);

impl HoleForm {
    /// Übernimmt die Auswahl beim Öffnen: Skizzenpunkte ergeben „Aus Skizze“, eine ebene Fläche
    /// „An Punkt“ dort, wo sie angeklickt wurde.
    pub(crate) fn preselect(&mut self, state: &AppState) {
        let points: Vec<_> = state
            .selection
            .items()
            .iter()
            .filter_map(|p| match p {
                Pick::SketchPoint { sketch, point } => Some((*sketch, *point)),
                _ => None,
            })
            .collect();
        if !points.is_empty() {
            self.set_placement_kind(HolePlacementKind::FromSketch);
            let results: Vec<_> = points
                .into_iter()
                .map(|(sketch, point)| self.toggle_sketch_point(state, sketch, point))
                .collect();
            // Neue Eingaben nehmen eine alte Meldung mit, darum erst danach.
            self.refresh(state);
            self.error = results.into_iter().find_map(Result::err);
        } else if let Some(Pick::Face(f)) = state.primary_pick()
            && let Some(plane) = flat_face(state, f.body, f.face)
        {
            let plane = PlaneBase::Face(plane);
            self.point = state.clicked_on(f).and_then(|at| {
                let frame = frame_of(state, &plane, None)?;
                Some(HolePoint::Free(flat(&frame, at)))
            });
            self.plane = Some(plane);
            self.placement = HolePlacementKind::AtPoint;
            self.fresh = false;
        }
    }

    /// Ein Klick auf einen Skizzenpunkt nimmt ihn auf, der zweite nimmt ihn weg. Punkte mehrerer
    /// Skizzen gehen nur, wenn deren Ebenen parallel sind.
    pub fn toggle_sketch_point(
        &mut self,
        state: &AppState,
        sketch: FeatureId,
        point: PointId,
    ) -> Result<(), Msg> {
        if let Some(i) = self.points.iter().position(|p| *p == (sketch, point)) {
            self.points.remove(i);
            return Ok(());
        }
        let r = PointRef::SketchPoint { sketch, point };
        check_earlier(state, self.editing(), &SlotValue::Point(r))?;
        let normal = |id| Some(state.document.sketch_of(id)?.frame().z);
        if sketch_point(state, sketch, point).is_none() {
            return Err(crate::msg!("hole-error-no-point"));
        }
        let first = self.points.iter().find_map(|(s, _)| normal(*s));
        if let (Some(a), Some(b)) = (first, normal(sketch))
            && a.cross(b).length() > PARALLEL
        {
            return Err(crate::msg!("hole-error-planes-parallel"));
        }
        self.points.push((sketch, point));
        Ok(())
    }

    /// Wählt nur diesen Skizzenpunkt und stellt dafür auf „Aus Skizze“; dort nimmt ein zweiter
    /// Klick ihn wieder weg.
    fn take_sketch_point(
        &mut self,
        state: &AppState,
        sketch: FeatureId,
        point: PointId,
    ) -> Result<(), Msg> {
        if self.placement == HolePlacementKind::FromSketch {
            let taken = self.toggle_sketch_point(state, sketch, point);
            self.fresh &= taken.is_err();
            return taken;
        }
        // Früher gewählte Punkte sind nicht zu sehen und zählen nicht mit.
        let old = std::mem::take(&mut self.points);
        let taken = self.toggle_sketch_point(state, sketch, point);
        if taken.is_ok() {
            self.set_placement_kind(HolePlacementKind::FromSketch);
        } else {
            self.points = old;
        }
        taken
    }

    /// Nach welcher Platzierung sich ein Klick richtet: Im unberührten Fenster geht alles.
    fn acting(&self) -> HolePlacementKind {
        if self.fresh {
            HolePlacementKind::AtPoint
        } else {
            self.placement
        }
    }

    /// Zählt ein Klick auf einen Skizzenpunkt für „Aus Skizze“? Auch bei „An Punkt“, solange die
    /// Fläche fehlt; danach ist er ein Punktbezug.
    fn wants_sketch_point(&self) -> bool {
        self.placement == HolePlacementKind::FromSketch || self.plane.is_none()
    }

    /// Nimmt ein Klick auf eine Fläche die Platzierung „An Punkt“? Bei „Aus Skizze“ nur ohne Punkt
    /// und nur eine Körperfläche: Ein Klick neben den Punkt soll nicht die Ebene seiner Skizze nehmen.
    fn wants_face(&self) -> bool {
        self.placement == HolePlacementKind::AtPoint || self.points.is_empty()
    }

    /// Nimmt eine Stelle aus der Ansicht und stellt dafür, wenn nötig, die Platzierung um.
    fn take_hit(&mut self, state: &AppState, hit: HoleHit) -> Result<(), Msg> {
        if let Some(HolePoint::At(PointRef::SketchPoint { sketch, point })) = hit.point
            && self.wants_sketch_point()
        {
            return self.take_sketch_point(state, sketch, point);
        }
        let from_sketch = self.acting() == HolePlacementKind::FromSketch;
        if from_sketch && !(self.wants_face() && matches!(hit.plane, Some(PlaneBase::Face(_)))) {
            return Err(crate::msg!("hole-error-no-point"));
        }
        self.take_point(state, hit)?;
        self.placement = HolePlacementKind::AtPoint;
        self.fresh = false;
        self.await_target();
        Ok(())
    }

    /// Nimmt die Stelle `hit` als Fläche und Punkt. Auf derselben Ebene messen die Bezugskanten
    /// ihren Abstand und ihre Seite neu; auf einer anderen entfallen sie.
    pub fn take_point(&mut self, state: &AppState, hit: HoleHit) -> Result<(), Msg> {
        let editing = self.editing();
        if let Some(HolePoint::At(p)) = &hit.point {
            check_earlier(state, editing, &SlotValue::Point(p.clone()))?;
        }
        let same = match (&hit.plane, &self.plane) {
            (Some(a), Some(b)) => same_plane(a, b),
            (None, Some(_)) => true,
            _ => false,
        };
        if let Some(plane) = &hit.plane {
            check_earlier(state, editing, &SlotValue::Base(plane.clone()))?;
        }
        let plane = hit.plane.or_else(|| self.plane.clone());
        let point = match (hit.point, &plane) {
            (Some(p), _) => p,
            (None, Some(plane)) => {
                let frame = frame_of(state, plane, editing);
                let frame = frame.ok_or_else(|| crate::msg!("hole-pick-face"))?;
                HolePoint::Free(flat(&frame, hit.pos))
            }
            (None, None) => return Err(crate::msg!("hole-pick-face")),
        };
        if !same {
            self.edges.clear();
        } else if let Some(plane) = &plane {
            let before = bodies_before(state, editing);
            let doc = &state.document;
            // Erst alle Abstände messen: Scheitert eine Kante, bleibt die Wahl, wie sie war.
            let measured: Vec<HoleEdge> = self
                .edges
                .iter()
                .map(|e| {
                    planora_feature::hole_edge_at(doc, plane, &point, e.edge.clone(), &before)
                        .map_err(|e| Msg::Raw(e.to_string()))
                })
                .collect::<Result<_, _>>()?;
            let scope = state.document.param_scope();
            for (e, at) in self.edges.iter_mut().zip(measured) {
                e.distance.set_value(as_shown(at.distance), &scope);
                e.opposite = at.opposite;
            }
        }
        self.plane = plane;
        self.point = Some(point);
        Ok(())
    }

    /// Eine Ebene ohne Stelle (aus dem Browser): Ein freier Punkt zählt nur in seiner Ebene.
    fn take_plane(&mut self, state: &AppState, click: PlaneClick) -> Result<(), Msg> {
        let plane = base_of_click(state, click)?;
        check_earlier(state, self.editing(), &SlotValue::Base(plane.clone()))?;
        if self.plane.as_ref().is_none_or(|p| !same_plane(p, &plane)) {
            self.edges.clear();
            self.point.take_if(|p| matches!(p, HolePoint::Free(_)));
        }
        self.plane = Some(plane);
        Ok(())
    }

    /// Eine gerade Körperkante wird Bezugskante mit dem Abstand, den die Bohrung jetzt zu ihr hat;
    /// eine schon gewählte entfällt.
    fn take_edge(&mut self, state: &AppState, click: PlaneClick) -> Result<(), Msg> {
        let PlaneClick::View(Pick::Edge(e)) = click else {
            return Err(crate::msg!("hole-pick-edge"));
        };
        let solid = solid_of(state, e.body).ok_or_else(|| crate::msg!("plane-mesh"))?;
        let straight = |x: &Edge| matches!(x.curve, Curve::Line { .. });
        if !solid.edges.get(e.edge).is_some_and(straight) {
            return Err(crate::msg!("hole-pick-edge"));
        }
        let raw = |e: planora_feature::FeatureError| Msg::Raw(e.to_string());
        let edge = EdgeRef::from_edge(solid, e.edge, &state.kernel.tolerance).map_err(raw)?;
        if let Some(i) = self.edges.iter().position(|x| same_edge(&x.edge, &edge)) {
            self.remove_edge(i);
            return Ok(());
        }
        let editing = self.editing();
        let value = SlotValue::Edge(AxisEdgeRef::Body(edge.clone()));
        check_earlier(state, editing, &value)?;
        let plane = self.plane.clone();
        let plane = plane.ok_or_else(|| crate::msg!("hole-pick-face"))?;
        let point = self.point.clone();
        let point = point.ok_or_else(|| crate::msg!("hole-pick-point"))?;
        // Der gemerkte Punkt gilt nur ohne Bezugskanten; mit ihnen zählt, wo die Bohrung steht.
        self.update_axes(state);
        let now = self.first_axis().map(|a| a.origin);
        let now = now.zip(frame_of(state, &plane, editing));
        let point = now.map_or(point, |(p, f)| HolePoint::Free(flat(&f, p)));
        let before = bodies_before(state, editing);
        let doc = &state.document;
        let found = planora_feature::hole_edge_at(doc, &plane, &point, edge, &before);
        let mut found = found.map_err(raw)?;
        found.distance = as_shown(found.distance);
        self.add_edge(state, found);
        Ok(())
    }

    /// Ein Klick in Ansicht oder Browser für das aktive Feld; ein unpassender lässt alles, wie es
    /// ist, und hinterlässt die Meldung.
    pub fn take_click(&mut self, state: &AppState, click: PlaneClick) {
        let result = match (self.active, self.acting()) {
            (HoleField::Points, placement) => match (click, named_point(state, Some(click))) {
                (PlaneClick::View(Pick::SketchPoint { sketch, point }), _)
                    if self.wants_sketch_point() =>
                {
                    self.take_sketch_point(state, sketch, point)
                }
                (_, Some((point, pos))) if placement == HolePlacementKind::AtPoint => self
                    .take_point(
                        state,
                        HoleHit {
                            plane: None,
                            point: Some(HolePoint::At(point)),
                            pos,
                        },
                    ),
                (_, None)
                    if placement == HolePlacementKind::AtPoint
                        || self.wants_face()
                            && matches!(click, PlaneClick::View(Pick::Face(_))) =>
                {
                    self.take_plane(state, click).map(|()| {
                        self.placement = HolePlacementKind::AtPoint;
                        self.fresh = false;
                    })
                }
                _ => Err(crate::msg!("hole-error-no-point")),
            },
            (HoleField::Edges, _) => self.take_edge(state, click),
            (HoleField::Target, _) => target_of_click(state, click, self.editing()).map(|t| {
                self.target = Some(t);
                self.active = HoleField::Points;
            }),
        };
        // Bei „Aus Skizze“ sind weitere Punkte möglich: Dort wählt man das Feld „Ziel“ selbst.
        if result.is_ok() && self.placement == HolePlacementKind::AtPoint {
            self.await_target();
        }
        self.error = result.err();
    }

    /// Holt die Klicks aus Ansicht und Browser ab.
    pub fn take_clicks(&mut self, state: &mut AppState) {
        if let Some(hit) = state.hole_pick.as_mut().and_then(|p| p.clicked.take()) {
            self.error = self.take_hit(state, hit).err();
        }
        if let Some(click) = crate::profile_pick_ui::take_view_click(state) {
            self.take_click(state, click);
        }
        // Ein Klick ins Leere ist die nächste Eingabe: Die Meldung zur letzten Wahl geht.
        if crate::profile_pick_ui::take_missed_click(state) {
            self.error = None;
        }
    }

    /// Was ein Klick in der Ansicht für das aktive Feld treffen kann.
    fn view_filter(&self) -> PickFilter {
        match (self.active, self.acting()) {
            (HoleField::Points, HolePlacementKind::AtPoint) => POINT_FILTER,
            (HoleField::Points, _) if self.wants_face() => FACE_FILTER,
            (HoleField::Points, _) => PickFilter {
                sketch_points: true,
                ..NOTHING
            },
            (HoleField::Edges, _) => PickFilter {
                edges: true,
                ..NOTHING
            },
            (HoleField::Target, _) => PickFilter {
                planes: true,
                vertices: true,
                faces: true,
                points: true,
                ..NOTHING
            },
        }
    }

    /// Meldet den Wahlmodus des aktiven Felds und die gewählten Punkte an die Ansicht (jedes Bild).
    pub fn publish(&mut self, state: &mut AppState) {
        self.update_axes(state);
        state.profile_pick = None;
        crate::profile_pick_ui::publish_filter(state, self.view_filter());
        let mut pick = state.hole_pick.take().unwrap_or_default();
        pick.active = self.active == HoleField::Points && self.wants_face();
        pick.faces_only = self.acting() == HolePlacementKind::FromSketch;
        if !pick.active {
            pick.hits = Arc::default();
            pick.hover = None;
        }
        pick.clicked = None;
        pick.plane = self.plane.clone();
        pick.editing = self.editing();
        let axes = self.axes.iter().flat_map(|(_, all)| all);
        pick.marks = axes.map(|a| a.origin).collect();
        pick.edge_lines = self.edge_lines();
        state.hole_pick = Some(pick);
    }

    fn edge_lines(&self) -> Vec<HoleEdgeLine> {
        let Some(from) = self.first_axis().map(|a| a.origin) else {
            return Vec::new();
        };
        let line = |(foot, e): (&Option<DVec3>, &crate::hole_dialog::EdgeForm)| {
            Some(HoleEdgeLine {
                from,
                to: (*foot)?,
                distance: e.distance.value,
            })
        };
        self.edge_feet
            .iter()
            .zip(&self.edges)
            .filter_map(line)
            .collect()
    }

    /// Die gewählte Lage; `None`, solange Fläche oder Punkt fehlt.
    fn placement_now(&self) -> Option<HolePlacement> {
        match self.placement {
            HolePlacementKind::FromSketch => {
                (!self.points.is_empty()).then(|| HolePlacement::FromSketch(self.points.clone()))
            }
            HolePlacementKind::AtPoint => Some(HolePlacement::AtPoint {
                plane: self.plane.clone()?,
                point: self.point.clone()?,
                edges: self
                    .edges
                    .iter()
                    .map(|e| HoleEdge {
                        edge: e.edge.clone(),
                        distance: e.distance.value,
                        opposite: e.opposite,
                    })
                    .collect(),
            }),
        }
    }

    /// Rechnet Lage und Richtung der Bohrungen nach (nur nach einer Änderung). Ohne Grenze und
    /// Maße: Punkte und Griffe stehen auch, solange dort noch etwas fehlt.
    fn update_axes(&mut self, state: &AppState) {
        let Some(placement) = self.placement_now() else {
            self.axes = None;
            self.edge_feet.clear();
            return;
        };
        let key = (placement, self.flip, state.document.model_edit_count());
        if self.axes.as_ref().is_some_and(|(k, _)| *k == key) {
            return;
        }
        let probe = HoleFeature {
            placement: key.0.clone(),
            shape: HoleShape::Simple,
            tap: HoleTap::None,
            diameter: 1.0,
            tip_angle: None,
            extent: HoleExtent::Distance(1.0),
            flip: self.flip,
            participants: Participants::Auto,
            kept: Vec::new(),
        };
        let before = bodies_before(state, self.editing());
        let axes = planora_feature::hole_axes(&state.document, &probe, &before);
        let axes = axes.unwrap_or_default();
        self.edge_feet = match (&key.0, axes.first()) {
            (HolePlacement::AtPoint { plane, edges, .. }, Some(a)) => {
                planora_feature::hole_edge_feet(&state.document, plane, a.origin, edges, &before)
            }
            _ => Vec::new(),
        };
        self.axes = Some((key, axes));
    }

    fn first_axis(&self) -> Option<&HoleAxis> {
        self.axes.as_ref().and_then(|(_, all)| all.first())
    }

    /// Lage der Griffe an der ersten Bohrung: Tiefe nur bei „Abstand“, Durchmesser nur bei
    /// „Einfach“.
    pub fn grip(&self) -> Option<HoleGripSpec> {
        let axis = self.first_axis()?;
        let v: &HoleValues = &self.values;
        let depth = (v.extent == HoleExtentKind::Distance).then_some(v.depth.value);
        let diameter = (v.tap == HoleTapKind::Simple).then_some(v.diameter.value);
        (depth.is_some() || diameter.is_some()).then_some(HoleGripSpec {
            origin: axis.origin,
            dir: axis.dir,
            depth,
            diameter,
        })
    }

    /// Meldet die Lage der Griffe an die Ansicht (jedes Bild).
    pub fn publish_grip(&mut self, state: &mut AppState) {
        self.refresh(state);
        self.update_axes(state);
        state.hole_grip = self.grip().map(|spec| {
            let view = state.camera().view_dir().as_dvec3();
            HoleGrips::follow(state.hole_grip, spec, view)
        });
    }

    /// Übernimmt den Wert eines Zugs am Griff in sein Feld (die Zahl ersetzt eine Formel); Esc
    /// stellt das Feld samt Formel zurück. `true`, wenn sich ein Feld geändert hat.
    pub fn take_grip(&mut self, state: &mut AppState) -> bool {
        let Some(g) = state.hole_grip.as_mut() else {
            return false;
        };
        let (cancelled, moved, dragging) = (g.take_cancel(), g.take_move(), g.dragging());
        let mut changed = false;
        if cancelled && let Some(old) = self.grip_backup.take() {
            if let Some(n) = self.number_mut(old.key) {
                *n = old;
            }
            changed = true;
        } else if let Some(m) = moved {
            let (key, v) = match m {
                HoleGripMove::Depth(v) => (FieldKey::Tiefe, v),
                HoleGripMove::Diameter(v) => (FieldKey::Durchmesser, v),
            };
            if self.grip_backup.is_none() {
                self.grip_backup = self.number_mut(key).map(|n| n.clone());
            }
            self.set_value(state, key, as_shown(v));
            self.error = None;
            changed = true;
        }
        if !dragging {
            self.grip_backup = None;
        }
        if changed {
            self.refresh(state);
        }
        changed
    }

    /// Hält die Vorschau zu den Eingaben (jedes Bild): neue brechen den laufenden Auftrag ab, ohne
    /// gültige gibt es keine. Die nächsten Bilder bestellt
    /// [`crate::extrude_preview::request_frames`].
    pub fn sync_preview(&self, state: &mut AppState) {
        let mut pv = state.extrude_preview.take().unwrap_or_default();
        match self.preview_spec(state) {
            Ok(spec) => {
                pv.request(state, spec, self.editing());
            }
            Err(_) => pv.clear(),
        }
        let dragging = state.hole_grip.as_ref().is_some_and(|g| g.dragging());
        pv.tick(state, dragging);
        state.extrude_preview = Some(pv);
    }
}

/// Zeichnet die Maßlinien zu den Bezugskanten mit ihrem Abstand.
pub fn paint_edges(painter: &egui::Painter, rect: egui::Rect, state: &AppState) {
    let Some(pick) = state
        .hole_pick
        .as_ref()
        .filter(|_| state.plane_pick.is_some())
    else {
        return;
    };
    let col = crate::theme::sketch_colors(state.dark);
    let map = crate::plane_grip::Map { state, rect };
    for l in &pick.edge_lines {
        let (Some(a), Some(b)) = (map.to_screen(l.from), map.to_screen(l.to)) else {
            continue;
        };
        let stroke = egui::Stroke::new(1.0, col.text);
        painter.line_segment([a, b], stroke);
        // Querstriche an beiden Enden.
        let across = (b - a).normalized().rot90() * 5.0;
        for p in [a, b] {
            painter.line_segment([p - across, p + across], stroke);
        }
        let text =
            crate::formula_field::value_field_text(l.distance, planora_feature::ParamUnit::Length);
        let unit = planora_i18n::current_unit().symbol();
        let font = egui::FontId::proportional(14.0);
        let galley = painter.layout_no_wrap(format!("{text} {unit}"), font, col.text);
        let at = a + (b - a) * 0.5 - galley.size() / 2.0;
        painter.rect_filled(
            egui::Rect::from_min_size(at, galley.size()).expand(4.0),
            4.0,
            col.label_bg,
        );
        painter.galley(at, galley, col.text);
    }
}
