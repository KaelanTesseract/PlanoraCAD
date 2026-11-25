//! Auswahl für „Messen“ (Teilprojekt 10a, Spec §5 und §12.1–12.3, §12.5, §12.9): was ein Klick
//! mit dem Messfilter trifft ([`MeasureTarget`]), der genaue Trefferpunkt, die Fangpunkte
//! (Endpunkte, Kantenmitte, Kreismittelpunkt, Mitte kreisförmiger Flächen) und die Umwandlung in
//! ein [`Element`] von `planora-measure`. Alles in Weltkoordinaten.
//!
//! `Pick` aus dem Render-Crate bleibt unverändert: Das Ergebnis entsteht aus
//! [`AppState::pick_with`] mit [`PickFilter::MEASURE`] plus eigenen Treffertests (Körper der
//! getroffenen Fläche, Profil unter dem Zeiger).

use crate::sketch_state::Item;
use crate::state::{AppState, BodyKind, PICK_VERTEX_PX, PickFilter};
use glam::Vec2;
use planora_feature::FeatureId;
use planora_kernel::{Curve, ProfileLoop, Segment, Solid, Surface, segment_end};
use planora_math::{DVec2, DVec3, Frame, Tolerance};
use planora_measure::Element;
use planora_mesh::Mesh;
use planora_render::{EdgeRef, FaceRef, Pick, PlaneRect};
use planora_sketch::ExtractedProfiles;
use planora_sketch::model::{CurveId, Sketch};
use std::cell::RefCell;
use std::collections::HashMap;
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

/// Was ein Klick zum Messen gewählt hat.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MeasureTarget {
    /// Eckpunkt, Skizzenpunkt oder Fangpunkt (`snap` sagt, welcher).
    Point {
        at: DVec3,
        snap: Option<SnapKind>,
    },
    Edge(EdgeRef),
    Face(FaceRef),
    /// Ganzer Körper (Index in `AppState::bodies`), auch jeder Netz-Körper.
    Body(usize),
    /// Konstruktionsebene.
    Plane(FeatureId),
    SketchCurve {
        sketch: SketchSource,
        curve: CurveId,
    },
    /// Geschlossenes Profil (Index in `Sketch::profiles()`).
    SketchProfile {
        sketch: SketchSource,
        profile: usize,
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
}

/// Ein Körper für die Messung, geteilt: exakter Körper oder volles Netz in Weltlage.
#[derive(Clone, Debug)]
pub enum SharedBody {
    Solid(Arc<Solid>),
    Mesh(Arc<Mesh>),
}

/// Geteilte Körper je Index in `AppState::bodies` und Stand der Körperliste
/// ([`AppState::bodies_revision`]): Solange sich die Körper nicht ändern, liefert
/// [`to_element`] dieselben `Arc`s (kein Kopieren, und die Zwischenspeicher von
/// `planora-measure`, die an der Identität hängen, greifen über mehrere Aufrufe).
#[derive(Debug, Default)]
pub struct MeasureBodies {
    entries: RefCell<HashMap<usize, (u64, SharedBody)>>,
}

impl MeasureBodies {
    /// Der geteilte Körper `body` von `state`; beim ersten Aufruf je Stand einmal kopiert
    /// (Netz-Körper: das volle Netz aus dem Dokument, nicht die Vorschau der Ansicht).
    pub fn get(&self, state: &AppState, body: usize) -> Option<SharedBody> {
        let rev = state.bodies_revision;
        let mut entries = self.entries.borrow_mut();
        // Einträge eines älteren Stands freigeben (sie halten sonst ganze Körper fest).
        entries.retain(|_, (r, _)| *r == rev);
        if let Some((_, shared)) = entries.get(&body) {
            return Some(shared.clone());
        }
        let b = state.bodies.get(body)?;
        let shared = if b.kind == BodyKind::Mesh {
            let (mesh, place) = state.document.mesh_body(b.source.feature)?;
            SharedBody::Mesh(Arc::new(mesh.placed(&place)))
        } else {
            SharedBody::Solid(Arc::new(b.solid.clone()))
        };
        entries.insert(body, (rev, shared.clone()));
        Some(shared)
    }
}

// ---- Auswahl ----------------------------------------------------------------------------------

/// Was ein Klick an `cursor` (Pixel, Ursprung oben links im Viewport der Größe `viewport`) mit
/// dem Filter `filter` wählt. Fangpunkte nur bei [`MeasureFilter::FaceEdgeVertex`] und
/// `snap_on`: Ohne Taste wählt ein Klick innerhalb von [`PICK_VERTEX_PX`] eines Fangpunkts des
/// Elements unter dem Zeiger diesen Punkt; Strg nimmt den nächsten Fangpunkt, egal wie weit;
/// Umschalt nie einen. Netz-Körper werden immer als ganzer Körper gewählt (Spec §12.3).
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
            };
            match state.pick_with(cursor, viewport, bodies)? {
                Pick::Face(FaceRef { body, .. })
                | Pick::Edge(EdgeRef { body, .. })
                | Pick::Vertex { body, .. } => Some(MeasureTarget::Body(body)),
                _ => None,
            }
        }
        MeasureFilter::FaceEdgeVertex => {
            let target = open_sketch_item(state, cursor, viewport)
                .or_else(|| model_target(state, cursor, viewport));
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
        Item::Point(p) => {
            let local = sk.point_xyz(p).ok()?;
            Some(MeasureTarget::Point {
                at: sk.frame().point(local.x, local.y, local.z),
                snap: None,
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

/// `target` oder ein Fangpunkt seines Elements (nur mit `snap_on` und ohne Umschalt).
fn with_snap(
    state: &AppState,
    cursor: Vec2,
    viewport: Vec2,
    target: Option<MeasureTarget>,
    snap_on: bool,
    mods: Mods,
) -> Option<MeasureTarget> {
    match target {
        Some(t) if snap_on && !mods.shift => {
            Some(snapped(state, cursor, viewport, &t, mods.ctrl).unwrap_or(t))
        }
        t => t,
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
            let solid = &state.bodies.get(body)?.solid;
            let e = solid.edges.get(edge)?;
            let v = if end { e.end } else { e.start };
            MeasureTarget::Point {
                at: solid.vertices.get(v)?.point,
                snap: None,
            }
        }
        Pick::Edge(r) => MeasureTarget::Edge(r),
        Pick::Face(r) => MeasureTarget::Face(r),
        Pick::Plane(id) => MeasureTarget::Plane(id),
        Pick::SketchCurve { sketch, curve } => MeasureTarget::SketchCurve {
            sketch: SketchSource::Finished(sketch),
            curve,
        },
        Pick::SketchPoint { sketch, point } => {
            let sk = state.document.sketch_of(sketch)?;
            let local = sk.point_xyz(point).ok()?;
            MeasureTarget::Point {
                at: sk.frame().point(local.x, local.y, local.z),
                snap: None,
            }
        }
    })
}

/// Ein Profil unter dem Zeiger ersetzt eine Fläche, Ebene oder leere Stelle, wenn es nicht hinter
/// ihr liegt (eine Skizze auf einer Fläche oder Ebene gewinnt). Kanten, Ecken und Skizzenkurven
/// gehen vor.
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
                .body_hit_distance(o, d, state.active_slice())
                .unwrap_or(f64::INFINITY)
        }
        Some(MeasureTarget::Plane(id)) => {
            let (o, d) = ray(state, cursor, viewport)?;
            let rect = state.plane_rect(id)?;
            planora_render::pick_plane(&planora_render::Ray { origin: o, dir: d }, &rect)
                .unwrap_or(f64::INFINITY)
        }
        _ => return target,
    };
    match profile_under(state, cursor, viewport) {
        Some((sketch, profile, t)) if t <= in_front_of + depth_tolerance(t) => {
            Some(MeasureTarget::SketchProfile { sketch, profile })
        }
        _ => target,
    }
}

/// Spielraum beim Vergleich zweier Strahllängen (Skizze in der Ebene einer Fläche).
fn depth_tolerance(t: f64) -> f64 {
    1.0e-3 * t.abs() + 0.01
}

/// Das Profil einer fertigen, sichtbaren Skizze oder der offenen Skizze (ihr Entwurf, Task 8)
/// unter dem Zeiger: Quelle, Index und Strahllänge bis zur Skizzenebene; das vorderste gewinnt.
fn profile_under(
    state: &AppState,
    cursor: Vec2,
    viewport: Vec2,
) -> Option<(SketchSource, usize, f64)> {
    let (o, d) = ray(state, cursor, viewport)?;
    let open = state.open_sketch_id();
    let finished = state
        .sketch_features()
        .into_iter()
        .map(|(id, _)| id)
        .filter(|&id| open != Some(id) && !state.is_feature_hidden(id))
        .filter_map(|id| {
            let sk = state.document.sketch_of(id)?;
            Some((SketchSource::Finished(id), sk))
        });
    let drafted = state.session_sketch().map(|sk| (SketchSource::Open, sk));
    let mut best: Option<(SketchSource, usize, f64)> = None;
    for (src, sk) in finished.chain(drafted) {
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
    snap_points(state, t)
        .into_iter()
        .filter_map(|(p, kind)| {
            let s = state.camera.project(p.as_vec3(), viewport)?;
            let d = s.distance(cursor);
            (d.is_finite() && d <= reach).then_some((d, p, kind))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, at, kind)| MeasureTarget::Point {
            at,
            snap: Some(kind),
        })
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
            let Some((c, t0, t1)) = sketch_of(state, sketch).and_then(|sk| sk.curve_world(curve))
            else {
                return Vec::new();
            };
            let (a, b) = (c.point(t0), c.point(t1));
            let mut out = Vec::new();
            if a.distance(b) > closed_gap(a, b) {
                out.push((a, SnapKind::End));
                out.push((b, SnapKind::End));
                out.push((c.point(mid_param(&c, t0, t1)), SnapKind::Mid));
            }
            out.extend(center_of(&c).map(|p| (p, SnapKind::Center)));
            out
        }
        _ => Vec::new(),
    }
}

/// Unter diesem Abstand gelten Anfang und Ende einer Kurve als derselbe Punkt (geschlossen).
fn closed_gap(a: DVec3, b: DVec3) -> f64 {
    1.0e-9 * (1.0 + a.abs().max_element().max(b.abs().max_element()))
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
    let f = solid.faces.get(r.face)?;
    let Surface::Plane { .. } = f.surface else {
        return None;
    };
    let mut circle: Option<(DVec3, f64)> = None;
    for he in &f.outer.half_edges {
        let Curve::Circle { frame, radius } = &solid.edges.get(he.edge)?.curve else {
            return None;
        };
        match circle {
            None => circle = Some((frame.origin, *radius)),
            Some((c, rr)) => {
                let tol = 1.0e-9 * (1.0 + rr);
                if c.distance(frame.origin) > tol || (rr - radius).abs() > tol {
                    return None;
                }
            }
        }
    }
    circle.map(|(c, _)| c)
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

// ---- Trefferpunkt -----------------------------------------------------------------------------

/// Der genaue 3D-Punkt von `t` unter dem Zeiger (Spec §12.2): bei Flächen und Körpern der Strahl
/// gegen das Netz der Fläche, dann das Lot auf die echte Fläche (Netz-Körper: auf den
/// Dreiecken); bei Kanten und Skizzenkurven das Lot des Strahls auf die echte Kurve; bei Ebenen
/// und Profilen der Schnitt mit der Ebene; ein Punkt ist er selbst. `None`, wenn der Strahl das
/// Element nicht trifft.
pub fn hit_point(
    state: &AppState,
    cursor: Vec2,
    viewport: Vec2,
    t: &MeasureTarget,
) -> Option<DVec3> {
    let (o, d) = match *t {
        MeasureTarget::Point { at, .. } => return Some(at),
        _ => ray(state, cursor, viewport)?,
    };
    match *t {
        MeasureTarget::Point { at, .. } => Some(at),
        MeasureTarget::Face(r) => face_hit(state, r.body, Some(r.face), o, d),
        MeasureTarget::Body(body) => face_hit(state, body, None, o, d),
        MeasureTarget::Edge(r) => {
            let b = state.bodies.get(r.body)?;
            let e = b.solid.edges.get(r.edge)?;
            let line = b
                .mesh
                .edge_lines
                .iter()
                .find(|l| l.edge == r.edge)
                .map(|l| l.points.clone())
                .unwrap_or_else(|| samples(&e.curve, e.t0, e.t1));
            Some(ray_curve(o, d, &e.curve, e.t0, e.t1, &line))
        }
        MeasureTarget::SketchCurve { sketch, curve } => {
            let (c, t0, t1) = sketch_of(state, sketch)?.curve_world(curve)?;
            let line = samples(&c, t0, t1);
            Some(ray_curve(o, d, &c, t0, t1, &line))
        }
        MeasureTarget::Plane(id) => {
            let frame = state.plane_rect(id)?.frame;
            ray_plane(o, d, &frame).map(|s| o + d * s)
        }
        MeasureTarget::SketchProfile { sketch, .. } => {
            let frame = *sketch_of(state, sketch)?.frame();
            ray_plane(o, d, &frame).map(|s| o + d * s)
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
    let (o, d) = state.camera.ray(ndc);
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

/// Strahl gegen die Dreiecke der Fläche `face` (alle Flächen bei `None`) des Körpers `body`,
/// dann Lot auf die echte Fläche; bei Netz-Körpern der Punkt auf dem Dreieck.
fn face_hit(
    state: &AppState,
    body: usize,
    face: Option<planora_kernel::Id<planora_kernel::Face>>,
    o: DVec3,
    d: DVec3,
) -> Option<DVec3> {
    let b = state.bodies.get(body)?;
    let mesh = &b.mesh;
    let mut best: Option<(f64, planora_kernel::Id<planora_kernel::Face>)> = None;
    for range in mesh
        .face_ranges
        .iter()
        .filter(|r| face.is_none_or(|f| r.face == f))
    {
        let start = range.first_index as usize;
        let end = start + range.index_count as usize;
        let Some(ix) = mesh.indices.get(start..end) else {
            continue;
        };
        for tri in ix.as_chunks::<3>().0 {
            let p = |k: usize| mesh.positions.get(tri[k] as usize).copied();
            let (Some(a), Some(bb), Some(c)) = (p(0), p(1), p(2)) else {
                continue;
            };
            if let Some(s) = ray_triangle(o, d, a, bb, c)
                && best.is_none_or(|(t, _)| s < t)
            {
                best = Some((s, range.face));
            }
        }
    }
    let (s, f) = best?;
    let p = o + d * s;
    if b.kind == BodyKind::Mesh {
        return Some(p);
    }
    let Some(kf) = b.solid.faces.get(f) else {
        return Some(p);
    };
    let (u, v) = kf.surface.project(p);
    let q = kf.surface.point(u, v);
    Some(if q.is_finite() { q } else { p })
}

/// Möller-Trumbore, beidseitig; Strahllänge des Treffers.
fn ray_triangle(o: DVec3, d: DVec3, a: DVec3, b: DVec3, c: DVec3) -> Option<f64> {
    let (e1, e2) = (b - a, c - a);
    let p = d.cross(e2);
    let det = e1.dot(p);
    let scale = e1.length() * e2.length() * d.length();
    if det.is_nan() || det.abs() <= 1.0e-14 * scale {
        return None;
    }
    let inv = 1.0 / det;
    let s = o - a;
    let u = s.dot(p) * inv;
    if !(-1.0e-9..=1.0 + 1.0e-9).contains(&u) {
        return None;
    }
    let q = s.cross(e1);
    let v = d.dot(q) * inv;
    if v < -1.0e-9 || u + v > 1.0 + 1.0e-9 {
        return None;
    }
    let t = e2.dot(q) * inv;
    (t > 0.0).then_some(t)
}

/// Abtastung einer Kurve für den Startwert des Lots.
fn samples(c: &Curve, t0: f64, t1: f64) -> Vec<DVec3> {
    const N: usize = 64;
    (0..=N)
        .map(|i| c.point(t0 + (t1 - t0) * i as f64 / N as f64))
        .collect()
}

/// Lot des Strahls `o + s·d` (s ≥ 0) auf die Kurve `c` im Bereich `t0..t1`: Startwert vom
/// Linienzug `line`, dann abwechselnd Lot auf Kurve und Strahl (Gerade geschlossen).
fn ray_curve(o: DVec3, d: DVec3, c: &Curve, t0: f64, t1: f64, line: &[DVec3]) -> DVec3 {
    let (lo, hi) = (t0.min(t1), t0.max(t1));
    let on_ray = |q: DVec3| o + d * ((q - o).dot(d) / d.length_squared()).max(0.0);
    if let Curve::Line { origin, dir } = c {
        // Kürzeste Verbindung zweier Geraden, Parameter auf den Kantenbereich begrenzt.
        let w = *origin - o;
        let (a, b, cc) = (dir.dot(*dir), dir.dot(d), d.dot(d));
        let (dd, e) = (dir.dot(w), d.dot(w));
        let denom = a * cc - b * b;
        let t = if denom.abs() > 1.0e-12 * a * cc {
            (b * e - cc * dd) / denom
        } else {
            (on_ray(*origin) - *origin).dot(*dir) / a
        };
        // Am Rand: noch einmal das Lot vom nächsten Strahlpunkt (Strahl beginnt bei s = 0).
        let t = t.clamp(lo, hi);
        let t = c.project(on_ray(c.point(t))).clamp(lo, hi);
        return c.point(t);
    }
    let start = line
        .windows(2)
        .map(|w| segment_near_ray(o, d, w[0], w[1]))
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(p, _)| p)
        .or_else(|| line.first().copied())
        .unwrap_or_else(|| c.point(lo));
    let mut t = clamp_param(c, lo, hi, c.project(start));
    for _ in 0..32 {
        let next = clamp_param(c, lo, hi, c.project(on_ray(c.point(t))));
        let done = (next - t).abs() <= 1.0e-15 * (1.0 + t.abs());
        t = next;
        if done {
            break;
        }
    }
    c.point(t)
}

/// Parameter `t` in den Bereich `lo..hi` (periodische Kurven zuerst in die Periode ab `lo`,
/// außerhalb an das nähere Ende).
fn clamp_param(c: &Curve, lo: f64, hi: f64, t: f64) -> f64 {
    match c.period() {
        Some(p) if p > 0.0 => {
            let s = lo + (t - lo).rem_euclid(p);
            if s <= hi {
                s
            } else if s - hi < lo + p - s {
                hi
            } else {
                lo
            }
        }
        _ => t.clamp(lo, hi),
    }
}

/// Punkt der Strecke `a`–`b`, der dem Strahl am nächsten liegt, und sein Abstand zum Strahl.
fn segment_near_ray(o: DVec3, d: DVec3, a: DVec3, b: DVec3) -> (DVec3, f64) {
    let ab = b - a;
    let dist = |p: DVec3| {
        let s = ((p - o).dot(d) / d.length_squared()).max(0.0);
        p.distance(o + d * s)
    };
    let ee = ab.length_squared();
    if ee <= 0.0 {
        return (a, dist(a));
    }
    let w = a - o;
    let (b1, cc) = (ab.dot(d), d.dot(d));
    let (dd, e) = (ab.dot(w), d.dot(w));
    let denom = ee * cc - b1 * b1;
    let u = if denom.abs() > 1.0e-12 * ee * cc {
        ((b1 * e - cc * dd) / denom).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let p = a + ab * u;
    (p, dist(p))
}

// ---- Umwandlung -------------------------------------------------------------------------------

/// `t` als messbares [`Element`] in Weltkoordinaten (Spec §12.9). Netz-Körper mit dem vollen
/// Netz (nicht der Vorschau der Ansicht); Skizzenkurven genau über [`Sketch::curve_world`];
/// Profile als Schleifen genauer Kurvenstücke. `None`, wenn es das Element nicht mehr gibt.
pub fn to_element(state: &AppState, t: &MeasureTarget) -> Option<Element> {
    Some(match *t {
        MeasureTarget::Point { at, .. } => Element::Point(at),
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
        MeasureTarget::Plane(id) => {
            let PlaneRect { frame, .. } = state.plane_rect(id)?;
            Element::Plane { frame }
        }
        MeasureTarget::SketchCurve { sketch, curve } => {
            let (curve, t0, t1) = sketch_of(state, sketch)?.curve_world(curve)?;
            Element::Curve { curve, t0, t1 }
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
        .map(|b| &b.solid)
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
