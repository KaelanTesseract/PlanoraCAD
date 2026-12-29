//! Schritte „Körper teilen“, „Fläche teilen“ und „Silhouette geteilt“ (Teilprojekt 13 Etappe 3,
//! Entwurf §7.2).

use crate::combine::piece_key;
use crate::compute::{Computed, input_sketch, visible_body};
use crate::error::FeatureError;
use crate::face_edit::{FacePick, check_picks, pick_bodies, pick_dependencies};
use crate::model::{BodyRef, Document, FeatureId, FeatureKind};
use crate::planes::{PlaneBase, edge_dependencies, resolve_plane_base};
use crate::pull_direction::{DirectionRef, resolve_direction};
use crate::refs::{FaceRef, find_face};
use crate::shell::ordered;
use crate::surface_project::{
    CurveSource, DocView, FaceTarget, ProjectError, ProjectType, SurfaceProjection,
    project_to_surface, recompute_budget,
};
use planora_i18n::tr;
use planora_kernel::boolean::Seg;
use planora_kernel::face_ops::{
    Cutter, FaceCutter, FaceOpError, SilhouetteKind, silhouette_split, split_body, split_faces,
};
use planora_kernel::geometry::Curve;
use planora_kernel::{AnalyticKernel, Face, Id, ProfileLoop, Segment, Solid, segment_end};
use planora_math::nurbs::NurbsCurve;
use planora_math::{DVec2, DVec3, Frame, Tolerance};
use planora_sketch::helpers::Included;
use planora_sketch::model::CurveId;
use planora_sketch::offset::OffsetProblem;
use std::f64::consts::TAU;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

/// So viele Körper oder Werkzeuge nimmt ein Schritt höchstens auf.
pub const MAX_SPLIT_PICKS: usize = 1024;

/// Womit geteilt wird.
#[derive(Clone, Debug, PartialEq)]
pub enum SplitTool {
    Plane(PlaneBase),
    Face(FaceRef),
    /// Skizzenkurve; mit `chain` der ganze verbundene Linienzug. „Körper teilen“ nimmt ihn immer.
    Curve {
        sketch: FeatureId,
        curve: CurveId,
        chain: bool,
    },
    Body(BodyRef),
}

impl SplitTool {
    pub(crate) fn dependencies(&self, out: &mut Vec<FeatureId>) {
        match self {
            SplitTool::Plane(b) => b.dependencies(out),
            SplitTool::Face(f) => out.push(FeatureId(f.origin)),
            SplitTool::Curve { sketch, .. } => out.push(*sketch),
            SplitTool::Body(b) => out.push(b.feature),
        }
    }
}

/// Die Körper unter den Werkzeugen.
pub(crate) fn tool_bodies(tools: &[SplitTool]) -> impl Iterator<Item = BodyRef> {
    tools.iter().filter_map(|t| match t {
        SplitTool::Body(b) => Some(*b),
        _ => None,
    })
}

pub(crate) fn tool_bodies_mut(tools: &mut [SplitTool]) -> impl Iterator<Item = &mut BodyRef> {
    tools.iter_mut().filter_map(|t| match t {
        SplitTool::Body(b) => Some(b),
        _ => None,
    })
}

/// Schritte, von denen die Werkzeuge und die Richtung einer Teilung abhängen, ohne die Körper unter
/// den Werkzeugen ([`tool_bodies`]); bei anderen Arten leer.
pub(crate) fn tool_dependencies(kind: &FeatureKind) -> Vec<FeatureId> {
    let mut out = Vec::new();
    let tools: &[SplitTool] = match kind {
        FeatureKind::SplitBody(s) => &s.tools,
        FeatureKind::SplitFace(s) => {
            if let FaceSplitKind::Vector(d) = &s.kind {
                direction_dependencies(d, &mut out);
            }
            &s.tools
        }
        FeatureKind::SilhouetteSplit(s) => {
            direction_dependencies(&s.view, &mut out);
            &[]
        }
        FeatureKind::Taper(s) => {
            out.extend(s.tool_dependencies());
            &[]
        }
        _ => &[],
    };
    for t in tools {
        if !matches!(t, SplitTool::Body(_)) {
            t.dependencies(&mut out);
        }
    }
    out
}

/// Körper teilen.
#[derive(Clone, Debug, PartialEq)]
pub struct SplitBodySpec {
    pub bodies: Vec<BodyRef>,
    pub tools: Vec<SplitTool>,
    /// „Teilungswerkzeug(e) erweitern“.
    pub extend: bool,
}

/// „Teilungstyp“ von Fläche teilen.
#[derive(Clone, Debug, PartialEq)]
pub enum FaceSplitKind {
    /// „Mit Fläche trennen“; `extend`: „Teilungswerkzeug dehnen“.
    Surface { extend: bool },
    /// „Entlang eines Vektors“.
    Vector(DirectionRef),
    /// „Nächstgelegener Punkt“.
    Closest,
}

/// Fläche teilen.
#[derive(Clone, Debug, PartialEq)]
pub struct SplitFaceSpec {
    pub faces: Vec<FacePick>,
    pub tools: Vec<SplitTool>,
    pub kind: FaceSplitKind,
}

/// Silhouette geteilt.
#[derive(Clone, Debug, PartialEq)]
pub struct SilhouetteSpec {
    pub body: BodyRef,
    pub view: DirectionRef,
    pub kind: SilhouetteKind,
}

fn invalid(text: String) -> FeatureError {
    FeatureError::InvalidInput(text)
}

fn check_tools(tools: &[SplitTool]) -> Result<(), FeatureError> {
    if tools.is_empty() {
        return Err(invalid(tr!("feature-split-no-tool")));
    }
    check_count(tools.len())
}

pub(crate) fn check_count(n: usize) -> Result<(), FeatureError> {
    if n > MAX_SPLIT_PICKS {
        let max = MAX_SPLIT_PICKS.to_string();
        return Err(invalid(tr!("feature-shell-too-many", max = max)));
    }
    Ok(())
}

pub(crate) fn direction_dependencies(d: &DirectionRef, out: &mut Vec<FeatureId>) {
    match d {
        DirectionRef::Axis(_) => {}
        DirectionRef::Plane(b) => b.dependencies(out),
        DirectionRef::Edge(e) => edge_dependencies(e, out),
        DirectionRef::Face(f) => out.push(FeatureId(f.origin)),
        DirectionRef::ConstructionAxis(id) | DirectionRef::UcsAxis(id, _) => out.push(id.owner()),
    }
}

impl SplitBodySpec {
    pub(crate) fn check(&self) -> Result<(), FeatureError> {
        if self.bodies.is_empty() {
            return Err(invalid(tr!("feature-split-no-body")));
        }
        check_count(self.bodies.len())?;
        if (1..self.bodies.len()).any(|i| self.bodies[..i].contains(&self.bodies[i])) {
            return Err(invalid(tr!("feature-shell-body-twice")));
        }
        check_tools(&self.tools)?;
        if tool_bodies(&self.tools).any(|b| self.bodies.contains(&b)) {
            return Err(invalid(tr!("feature-target-tool")));
        }
        Ok(())
    }

    pub(crate) fn dependencies(&self) -> Vec<FeatureId> {
        let mut out: Vec<_> = self.bodies.iter().map(|b| b.feature).collect();
        self.tools.iter().for_each(|t| t.dependencies(&mut out));
        out
    }
}

impl SplitFaceSpec {
    pub(crate) fn check(&self) -> Result<(), FeatureError> {
        check_picks(&self.faces)?;
        check_tools(&self.tools)?;
        let curves = |t: &SplitTool| matches!(t, SplitTool::Curve { .. });
        if !matches!(self.kind, FaceSplitKind::Surface { .. }) && !self.tools.iter().all(curves) {
            return Err(invalid(tr!("feature-split-curves-only")));
        }
        Ok(())
    }

    pub(crate) fn dependencies(&self) -> Vec<FeatureId> {
        let mut out = pick_dependencies(&self.faces);
        self.tools.iter().for_each(|t| t.dependencies(&mut out));
        if let FaceSplitKind::Vector(d) = &self.kind {
            direction_dependencies(d, &mut out);
        }
        out
    }
}

impl SilhouetteSpec {
    pub(crate) fn dependencies(&self) -> Vec<FeatureId> {
        let mut out = vec![self.body.feature];
        direction_dependencies(&self.view, &mut out);
        out
    }
}

/// Was alle drei Schritte lesen.
#[derive(Clone, Copy)]
pub(crate) struct Env<'a> {
    pub(crate) doc: &'a Document,
    pub(crate) visible: &'a [BodyRef],
    pub(crate) id: FeatureId,
    pub(crate) kernel: &'a AnalyticKernel,
    pub(crate) cancel: Option<&'a AtomicBool>,
}

impl<'a> Env<'a> {
    pub(crate) fn tol(&self) -> &'a Tolerance {
        &self.kernel.tolerance
    }

    pub(crate) fn solids(&self) -> Vec<&'a Solid> {
        let doc = self.doc;
        self.visible.iter().filter_map(|r| doc.body(*r)).collect()
    }

    /// Die Kurven des Werkzeugs: der verbundene Linienzug oder nur die eine Kurve.
    fn curves(
        &self,
        sketch: FeatureId,
        curve: CurveId,
        chain: bool,
    ) -> Result<Vec<CurveId>, FeatureError> {
        let sk = input_sketch(self.doc, sketch)?;
        if sk.curve(curve).is_none() {
            return Err(invalid(tr!("feature-split-curve-lost")));
        }
        Ok(if chain {
            sk.connected_chain(curve)
        } else {
            vec![curve]
        })
    }

    pub(crate) fn cutter(&self, tool: &SplitTool, whole: bool) -> Result<Cutter<'a>, FeatureError> {
        let solids = self.solids();
        Ok(match tool {
            SplitTool::Plane(b) => {
                Cutter::Plane(resolve_plane_base(self.doc, b, &solids, self.tol())?)
            }
            SplitTool::Face(r) => {
                let found = find_face(&solids, r, self.tol())?;
                Cutter::Face {
                    solid: solids[found.body],
                    face: found.face,
                }
            }
            SplitTool::Curve {
                sketch,
                curve,
                chain,
            } => {
                let sk = input_sketch(self.doc, *sketch)?;
                let curves = self.curves(*sketch, *curve, *chain || whole)?;
                Cutter::Sweep {
                    frame: *sk.frame(),
                    chain: sweep_chain(sk, &curves, *curve)?,
                }
            }
            SplitTool::Body(b) => Cutter::Body(visible_body(self.doc, self.visible, *b)?),
        })
    }

    fn cutters(&self, tools: &[SplitTool], whole: bool) -> Result<Vec<Cutter<'a>>, FeatureError> {
        tools.iter().map(|t| self.cutter(t, whole)).collect()
    }
}

fn sweep_chain(
    sk: &planora_sketch::Sketch,
    curves: &[CurveId],
    picked: CurveId,
) -> Result<ProfileLoop, FeatureError> {
    let chains = sk.ordered_chains(curves).map_err(|e| {
        invalid(match e {
            OffsetProblem::Branching => tr!("feature-split-curve-branches"),
            _ => tr!("feature-split-curve-unusable"),
        })
    })?;
    let chain = chains
        .iter()
        .find(|c| c.items.iter().any(|(id, _)| *id == picked))
        .ok_or_else(|| invalid(tr!("feature-split-curve-unusable")))?;
    sk.chain_loop(chain)
        .map_err(|e| FeatureError::Kernel(e.to_string()))
}

fn kernel_error(e: &FaceOpError) -> FeatureError {
    match e {
        FaceOpError::Cancelled => FeatureError::Cancelled,
        e => FeatureError::Kernel(e.to_string()),
    }
}

/// Trifft das Werkzeug diesen Körper nicht? Dann zählt nur, ob es einen anderen trifft.
pub(crate) fn is_miss(e: &FaceOpError) -> bool {
    matches!(e, FaceOpError::NoIntersection | FaceOpError::ToolTooShort)
}

/// Merkt sich je Werkzeug, ob es etwas getroffen hat, und sonst den hilfreicheren Grund.
pub(crate) struct Hits(Vec<Result<(), FaceOpError>>);

impl Hits {
    pub(crate) fn new(n: usize) -> Hits {
        Hits(vec![Err(FaceOpError::NoIntersection); n])
    }

    pub(crate) fn hit(&mut self, tool: usize) {
        self.0[tool] = Ok(());
    }

    pub(crate) fn miss(&mut self, tool: usize, e: FaceOpError) {
        if self.0[tool].is_err() && matches!(e, FaceOpError::ToolTooShort) {
            self.0[tool] = Err(e);
        }
    }

    pub(crate) fn check(self) -> Result<(), FeatureError> {
        self.0
            .into_iter()
            .collect::<Result<(), _>>()
            .map_err(|e| kernel_error(&e))
    }
}

pub(crate) fn compute_split_body(
    env: Env<'_>,
    spec: &SplitBodySpec,
) -> Result<Computed, FeatureError> {
    let cutters = env.cutters(&spec.tools, true)?;
    let mut hits = Hits::new(cutters.len());
    let mut out = Computed {
        participants: spec.bodies.clone(),
        ..Computed::default()
    };
    let mut extra = Vec::new();
    // Körper, die ganz bleiben, weil ein Werkzeug nur ein Stück weit hineinreicht.
    let mut whole_bodies = 0;
    for body in &spec.bodies {
        let mut too_short = false;
        // `true`: liegt bisher auf der Innenseite aller Werkzeuge.
        let whole = visible_body(env.doc, env.visible, *body)?.clone();
        let mut pieces = vec![(whole.clone(), true)];
        for (n, cutter) in cutters.iter().enumerate() {
            // Ohne Verlängern zählt der ganze Körper, nicht das Stück, das ein früheres Werkzeug
            // übrig ließ: Sonst hinge das Ergebnis an der Reihenfolge der Werkzeuge.
            if !spec.extend
                && pieces.len() > 1
                && let Err(e @ FaceOpError::ToolTooShort) =
                    split_body(&whole, cutter, false, env.tol(), env.cancel)
            {
                hits.miss(n, e);
                continue;
            }
            let mut next = Vec::with_capacity(pieces.len() * 2);
            for (piece, inner) in pieces {
                match split_body(&piece, cutter, spec.extend, env.tol(), env.cancel) {
                    Ok(cut) => {
                        hits.hit(n);
                        next.extend(cut.inside.into_iter().map(|s| (s, inner)));
                        next.extend(cut.outside.into_iter().map(|s| (s, false)));
                    }
                    Err(e) if is_miss(&e) => {
                        too_short |= matches!(e, FaceOpError::ToolTooShort);
                        hits.miss(n, e);
                        next.push((piece, inner));
                    }
                    Err(e) => return Err(kernel_error(&e)),
                }
            }
            pieces = next;
        }
        whole_bodies += i32::from(too_short && pieces.len() == 1);
        let (inner, outer): (Vec<_>, Vec<_>) = pieces.into_iter().partition(|p| p.1);
        let solids = |v: Vec<(Solid, bool)>| v.into_iter().map(|p| p.0).collect::<Vec<_>>();
        let mut inner = ordered(env.doc, solids(inner))?.into_iter();
        // Das größte Stück der Innenseite behält den Platz.
        let first = inner.next();
        let rest = ordered(env.doc, inner.chain(solids(outer)).collect())?;
        push_pieces(env, *body, first, rest, &mut out, &mut extra);
    }
    hits.check()?;
    out.warning = (whole_bodies > 0).then(|| tr!("feature-split-body-whole", n = whole_bodies));
    out.bodies.extend(extra);
    Ok(out)
}

/// Legt das erste Stück an den Platz von `body`, die übrigen mit fester Kennung nach `extra`.
fn push_pieces(
    env: Env<'_>,
    body: BodyRef,
    first: Option<Solid>,
    rest: Vec<Solid>,
    out: &mut Computed,
    extra: &mut Vec<Solid>,
) {
    let own = |mut s: Solid| {
        s.assign_origin(env.id.0);
        s
    };
    out.bodies.extend(first.map(own));
    let owner = env.doc.body_key(body);
    for (n, piece) in rest.into_iter().enumerate() {
        let key = piece_key(env.id, owner, n + 1, &out.piece_keys);
        out.piece_keys.push(key);
        extra.push(own(piece));
    }
}

pub(crate) fn compute_split_face(
    env: Env<'_>,
    spec: &SplitFaceSpec,
) -> Result<Computed, FeatureError> {
    let tol = env.tol();
    let source = match &spec.kind {
        FaceSplitKind::Surface { extend } => Source::Cut(env.cutters(&spec.tools, false)?, *extend),
        // Schräg durchgeschnitten statt auf die Fläche projiziert: Das ist überall exakt, auch
        // dort, wo die Kurve über den Rand der Fläche hinausläuft.
        FaceSplitKind::Vector(d) => {
            let dir = resolve_direction(env.doc, d, &env.solids(), tol)?;
            let cutters = env.cutters(&spec.tools, false)?;
            let slanted: Result<_, _> = cutters.into_iter().map(|c| along(c, dir)).collect();
            Source::Cut(slanted?, false)
        }
        FaceSplitKind::Closest => Source::Closest,
    };
    let surface = matches!(spec.kind, FaceSplitKind::Surface { .. });
    let mut hits = Hits::new(spec.tools.len());
    let mut bodies = Vec::with_capacity(spec.faces.len());
    for pick in &spec.faces {
        let s = visible_body(env.doc, env.visible, pick.body)?;
        let mut faces: Vec<Id<Face>> = Vec::with_capacity(pick.faces.len());
        for r in &pick.faces {
            let face = find_face(&[s], r, tol)?.face;
            if !faces.contains(&face) {
                faces.push(face);
            }
        }
        // Zuerst jedes Werkzeug allein: Nur die treffenden teilen danach gemeinsam.
        let mut used = Vec::new();
        for n in 0..spec.tools.len() {
            let Some(cutter) = source.cutter(env, spec, pick, n)? else {
                hits.miss(n, FaceOpError::NoIntersection);
                continue;
            };
            match split_faces(s, &faces, std::slice::from_ref(&cutter), tol, env.cancel) {
                Ok(_) => {
                    hits.hit(n);
                    used.push(cutter);
                }
                // „Erweitern“ gibt es nur bei „Mit Fläche trennen“.
                Err(FaceOpError::ToolTooShort) if !surface => {}
                Err(e) if is_miss(&e) => hits.miss(n, e),
                Err(e) => return Err(kernel_error(&e)),
            }
        }
        let mut solid = if used.is_empty() {
            s.clone()
        } else {
            split_faces(s, &faces, &used, tol, env.cancel)
                .map_err(|e| kernel_error(&e))?
                .solid
        };
        solid.assign_origin(env.id.0);
        bodies.push(solid);
    }
    hits.check()?;
    Ok(Computed {
        bodies,
        participants: pick_bodies(&spec.faces),
        ..Computed::default()
    })
}

/// Derselbe Kurvenzug, entlang `dir` statt senkrecht zu seiner Skizze gezogen.
fn along(cutter: Cutter<'_>, dir: DVec3) -> Result<Cutter<'_>, FeatureError> {
    let Cutter::Sweep { frame, chain } = cutter else {
        return Err(invalid(tr!("feature-split-curves-only")));
    };
    let dir = if dir.dot(frame.z) < 0.0 { -dir } else { dir };
    if dir.cross(frame.z).length() <= 1e-12 {
        return Ok(Cutter::Sweep { frame, chain });
    }
    let to = Frame::from_origin_normal(frame.origin, dir);
    let flat = |p: DVec2| {
        let q = to.to_local(frame.point_2d(p));
        DVec2::new(q.x, q.y)
    };
    let unusable = || invalid(tr!("feature-split-curve-along"));
    let mut at = chain.start;
    let mut segments = Vec::with_capacity(chain.segments.len());
    for s in &chain.segments {
        segments.push(match s {
            Segment::Line { to: end } => {
                if flat(at).distance(flat(*end)) <= Tolerance::default().linear {
                    return Err(unusable());
                }
                Segment::Line { to: flat(*end) }
            }
            // Ein Bogen wird ein Ellipsenbogen um das Bild seiner Mitte.
            Segment::Arc { center, sweep } => {
                let (c, r) = (flat(*center), at - *center);
                let a = flat(at) - c;
                let b = flat(*center + r.perp()) - c;
                let curve = NurbsCurve::elliptic_arc(
                    c.extend(0.0),
                    a.extend(0.0),
                    b.extend(0.0),
                    0.0,
                    *sweep,
                )
                .map_err(|_| unusable())?;
                Segment::Nurbs {
                    curve: Arc::new(curve),
                }
            }
            Segment::Nurbs { curve } => Segment::Nurbs {
                curve: Arc::new(
                    curve
                        .transformed(|p| flat(DVec2::new(p.x, p.y)).extend(0.0))
                        .map_err(|_| unusable())?,
                ),
            },
        });
        at = segment_end(at, s);
    }
    Ok(Cutter::Sweep {
        frame: to,
        chain: ProfileLoop {
            start: flat(chain.start),
            segments,
        },
    })
}

/// Woher die Teilungslinien kommen.
enum Source<'a> {
    Cut(Vec<Cutter<'a>>, bool),
    Closest,
}

impl<'a> Source<'a> {
    /// Das `n`-te Werkzeug für die Flächen von `pick`; `None`, wenn seine Projektion sie verfehlt.
    fn cutter(
        &self,
        env: Env<'a>,
        spec: &SplitFaceSpec,
        pick: &FacePick,
        n: usize,
    ) -> Result<Option<FaceCutter<'a>>, FeatureError> {
        if let Source::Cut(cutters, extend) = self {
            return Ok(Some(FaceCutter::Surface {
                cutter: cutters[n].clone(),
                extend: *extend,
            }));
        }
        let SplitTool::Curve {
            sketch,
            curve,
            chain,
        } = &spec.tools[n]
        else {
            return Err(invalid(tr!("feature-split-curves-only")));
        };
        let curves = env.curves(*sketch, *curve, *chain)?;
        let projection = SurfaceProjection {
            sources: curves
                .into_iter()
                .map(|curve| CurveSource::SketchCurve {
                    sketch: *sketch,
                    curve,
                })
                .collect(),
            faces: pick.faces.iter().cloned().map(FaceTarget::Face).collect(),
            kind: ProjectType::ClosestPoint,
            exact: false,
        };
        let at = env.doc.index_of(env.id).unwrap_or(usize::MAX);
        let view = DocView::new(env.doc, at, Frame::WORLD);
        match project_to_surface(&view, &projection, env.tol(), recompute_budget()) {
            Ok(found) => {
                let segs: Vec<Seg> = found.into_iter().filter_map(segment).collect();
                Ok((!segs.is_empty()).then_some(FaceCutter::Curves(segs)))
            }
            Err(ProjectError::NoHit) => Ok(None),
            Err(e) => Err(FeatureError::Kernel(e.message())),
        }
    }
}

/// Projiziertes Stück als Kurvenstück des Kernels; `None` für Punkte.
fn segment(piece: Included) -> Option<Seg> {
    let around = |origin: DVec3, start: DVec3, z: DVec3| {
        let x = (start - origin).normalize();
        Frame {
            origin,
            x,
            y: z.cross(x),
            z,
        }
    };
    let turn = |angle: f64| {
        let a = angle.rem_euclid(TAU);
        if a <= 1e-12 { TAU } else { a }
    };
    Some(match piece {
        Included::Point(_) => return None,
        Included::Line(a, b) => {
            let dir = (b - a).try_normalize()?;
            Seg::new(Curve::Line { origin: a, dir }, 0.0, a.distance(b))
        }
        Included::Circle { c, r, n } => {
            let frame = Frame::from_origin_normal(c, n);
            Seg::new(Curve::Circle { frame, radius: r }, 0.0, TAU)
        }
        Included::Arc { c, start, end, n } => {
            let frame = around(c, start, n);
            let e = frame.to_local(end);
            let radius = c.distance(start);
            Seg::new(Curve::Circle { frame, radius }, 0.0, turn(e.y.atan2(e.x)))
        }
        Included::Ellipse { c, major, minor, n } => {
            let frame = around(c, c + major, n);
            let major = major.length();
            Seg::new(
                Curve::Ellipse {
                    frame,
                    major,
                    minor,
                },
                0.0,
                TAU,
            )
        }
        Included::EllipticArc {
            c,
            major,
            minor,
            start,
            end,
            n,
        } => {
            let frame = around(c, c + major, n);
            let major = major.length();
            let param = |p: DVec3| {
                let q = frame.to_local(p);
                (q.y / minor).atan2(q.x / major)
            };
            let t0 = param(start);
            let curve = Curve::Ellipse {
                frame,
                major,
                minor,
            };
            Seg::new(curve, t0, t0 + turn(param(end) - t0))
        }
        Included::Spline { curve } => {
            let (t0, t1) = curve.domain();
            Seg::new(Curve::Nurbs(Arc::new(curve)), t0, t1)
        }
    })
}

pub(crate) fn compute_silhouette(
    env: Env<'_>,
    spec: &SilhouetteSpec,
) -> Result<Computed, FeatureError> {
    let tol = env.tol();
    let s = visible_body(env.doc, env.visible, spec.body)?;
    let view = resolve_direction(env.doc, &spec.view, &env.solids(), tol)?;
    let pieces =
        silhouette_split(s, view, spec.kind, tol, env.cancel).map_err(|e| kernel_error(&e))?;
    let mut out = Computed {
        participants: vec![spec.body],
        ..Computed::default()
    };
    let mut extra = Vec::new();
    // Das größte Stück der Blickseite behält den Platz.
    let mut front = ordered(env.doc, pieces.outside)?.into_iter();
    let first = front.next();
    let rest = ordered(env.doc, front.chain(pieces.inside).collect())?;
    push_pieces(env, spec.body, first, rest, &mut out, &mut extra);
    out.bodies.extend(extra);
    Ok(out)
}
