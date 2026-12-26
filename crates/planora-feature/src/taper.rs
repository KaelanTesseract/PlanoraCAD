//! Schritt „Verjüngung“ (TP 13 Etappe 4): Flächen gegen die Zugrichtung neigen, um eine feste Ebene
//! oder an einer Trennfuge. Messung in Fusion: `2026-12-26-tp13-verjuengung-messung.md`.

use crate::compute::Computed;
use crate::error::FeatureError;
use crate::face_edit::{FacePick, check_picks, compute, kernel_error, pick_dependencies};
use crate::model::{Document, FeatureId};
use crate::planes::{PlaneBase, edge_dependencies, resolve_plane_base};
use crate::refs::{EdgeRef, resolve_edge, resolve_face};
use crate::split::{Env, Hits, SplitTool, check_count, is_miss};
use planora_i18n::tr;
use planora_kernel::face_ops::{
    FaceCutter, FaceOpError, MovingSide, TaperKind, TaperMode, TaperRequest, TaperSides,
    split_faces, tangent_faces, taper_faces,
};
use planora_kernel::{Edge, Face, Id, Solid, Surface};
use planora_math::{DVec3, Tolerance};
use std::cell::RefCell;

/// Größter Winkel in Grad, in beide Richtungen.
pub const MAX_TAPER_ANGLE_DEG: f64 = 89.0;

/// Verjüngungsseiten: eine Seite der festen Ebene oder Fuge, beide, oder beide mit einem Winkel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TaperExtent {
    One,
    Two,
    Symmetric,
}

/// Trennwerkzeug: wie beim Teilen von Flächen (ohne ganze Körper) oder eine Körperkante.
#[derive(Clone, Debug, PartialEq)]
pub enum PartingTool {
    Tool(SplitTool),
    Edge(EdgeRef),
}

#[derive(Clone, Debug, PartialEq)]
pub enum TaperType {
    /// Feste Ebene: Die Ebene der Zugrichtung bleibt stehen.
    Plane { absolute: bool, sides: TaperExtent },
    /// Trennfuge fixieren.
    Fixed {
        tools: Vec<PartingTool>,
        sides: TaperExtent,
    },
    /// Trennfuge verschieben; `fixed` sind die festen Kanten.
    Moving {
        tools: Vec<PartingTool>,
        side: MovingSide,
        fixed: Vec<EdgeRef>,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct TaperSpec {
    pub picks: Vec<FacePick>,
    /// Nimmt glatt anschließende Flächen mit ([`taper_chain`]).
    pub tangent_chain: bool,
    /// Zugrichtung: die Normale dieser Ebene, bei einer Körperfläche die äußere.
    pub pull: PlaneBase,
    /// Neigt in die Gegenrichtung. Die Seiten für `angle` und `angle2` bleiben (Fusion, B7).
    pub flip: bool,
    pub kind: TaperType,
    /// Grad. Bei zwei Seiten gilt er in Zugrichtung.
    pub angle: f64,
    /// Grad, nur bei [`TaperExtent::Two`].
    pub angle2: f64,
}

/// Die gewählten Flächen, mit `chain` samt allen glatt anschließenden. Ebenen quer zur Zugrichtung
/// (der Deckel hinter einer Rundung) kommen nur mit, wenn sie selbst gewählt sind: Sie lassen sich
/// nicht neigen.
pub fn taper_chain(
    solid: &Solid,
    faces: &[Id<Face>],
    chain: bool,
    pull: DVec3,
    tol: &Tolerance,
) -> Vec<Id<Face>> {
    let mut out = faces.to_vec();
    if !chain {
        return out;
    }
    let across = |f: Id<Face>| match &solid.faces[f].surface {
        Surface::Plane { frame } => frame.z.cross(pull).length() < tol.angular,
        _ => false,
    };
    for f in faces {
        for g in tangent_faces(solid, *f, tol) {
            if !out.contains(&g) && !across(g) {
                out.push(g);
            }
        }
    }
    out
}

fn invalid(text: String) -> FeatureError {
    FeatureError::InvalidInput(text)
}

impl PartingTool {
    fn dependencies(&self, out: &mut Vec<FeatureId>) {
        match self {
            PartingTool::Tool(t) => t.dependencies(out),
            PartingTool::Edge(e) => edge_dependencies(e, out),
        }
    }
}

impl TaperType {
    pub fn tools(&self) -> &[PartingTool] {
        match self {
            TaperType::Plane { .. } => &[],
            TaperType::Fixed { tools, .. } | TaperType::Moving { tools, .. } => tools,
        }
    }

    pub(crate) fn tools_mut(&mut self) -> &mut [PartingTool] {
        match self {
            TaperType::Plane { .. } => &mut [],
            TaperType::Fixed { tools, .. } | TaperType::Moving { tools, .. } => tools,
        }
    }

    pub fn fixed_edges(&self) -> &[EdgeRef] {
        match self {
            TaperType::Moving { fixed, .. } => fixed,
            _ => &[],
        }
    }

    /// Gibt es einen zweiten Winkel?
    pub fn two_angles(&self) -> bool {
        matches!(
            self,
            TaperType::Plane {
                sides: TaperExtent::Two,
                ..
            } | TaperType::Fixed {
                sides: TaperExtent::Two,
                ..
            }
        )
    }
}

impl TaperSpec {
    /// Alle Flächen, die der Schritt an `solid` neigt, wenn `pick` dort liegt. `solids` sind die
    /// Körper vor dem Schritt (für den Bezug der Zugrichtung).
    pub fn leaned(
        &self,
        doc: &Document,
        solids: &[&Solid],
        solid: &Solid,
        pick: &FacePick,
        tol: &Tolerance,
    ) -> Vec<Id<Face>> {
        let found = pick.faces.iter();
        let found = found.filter_map(|r| Some(resolve_face(&[solid], r, tol).ok()?.face));
        let faces: Vec<_> = found.collect();
        match resolve_plane_base(doc, &self.pull, solids, tol) {
            Ok(frame) => taper_chain(solid, &faces, self.tangent_chain, frame.z, tol),
            Err(_) => faces,
        }
    }

    pub(crate) fn check(&self) -> Result<(), FeatureError> {
        check_picks(&self.picks)?;
        let steep = |a: f64| !a.is_finite() || a.abs() > MAX_TAPER_ANGLE_DEG;
        if steep(self.angle) || self.kind.two_angles() && steep(self.angle2) {
            let max = MAX_TAPER_ANGLE_DEG.to_string();
            return Err(invalid(tr!("feature-taper-angle", max = max)));
        }
        if !matches!(self.kind, TaperType::Plane { .. }) {
            let tools = self.kind.tools();
            if tools.is_empty() {
                return Err(invalid(tr!("feature-taper-no-tool")));
            }
            check_count(tools.len())?;
            check_count(self.kind.fixed_edges().len())?;
            let body = |t: &PartingTool| matches!(t, PartingTool::Tool(SplitTool::Body(_)));
            if tools.iter().any(body) {
                return Err(invalid(tr!("feature-taper-no-body-tool")));
            }
        }
        Ok(())
    }

    pub(crate) fn dependencies(&self) -> Vec<FeatureId> {
        let mut out = pick_dependencies(&self.picks);
        out.extend(self.tool_dependencies());
        out
    }

    /// Schritte unter Zugrichtung, Trennwerkzeug und festen Kanten.
    pub(crate) fn tool_dependencies(&self) -> Vec<FeatureId> {
        let mut out = Vec::new();
        self.pull.dependencies(&mut out);
        for t in self.kind.tools() {
            t.dependencies(&mut out);
        }
        for e in self.kind.fixed_edges() {
            edge_dependencies(e, &mut out);
        }
        out
    }

    /// Winkel in rad, mit „Umkehren“.
    fn sides(&self, extent: TaperExtent) -> TaperSides {
        let turn = if self.flip { -1.0 } else { 1.0 };
        let (a, b) = (
            self.angle.to_radians() * turn,
            self.angle2.to_radians() * turn,
        );
        match extent {
            TaperExtent::One => TaperSides::One(a),
            TaperExtent::Two => TaperSides::Two(a, b),
            TaperExtent::Symmetric => TaperSides::Two(a, a),
        }
    }
}

pub(crate) fn compute_taper(env: Env<'_>, spec: &TaperSpec) -> Result<Computed, FeatureError> {
    let tol = env.tol();
    let solids = env.solids();
    let frame = resolve_plane_base(env.doc, &spec.pull, &solids, tol)?;
    let mut cutters: Vec<FaceCutter<'_>> = Vec::new();
    let mut edges = Vec::new();
    for t in spec.kind.tools() {
        match t {
            PartingTool::Tool(t) => cutters.push(FaceCutter::Surface {
                cutter: env.cutter(t, false)?,
                extend: false,
            }),
            PartingTool::Edge(e) => edges.push(resolve_edge(&solids, e, tol)?),
        }
    }
    let fixed = spec
        .kind
        .fixed_edges()
        .iter()
        .map(|e| resolve_edge(&solids, e, tol))
        .collect::<Result<Vec<_>, _>>()?;
    let own = |list: &[crate::refs::ResolvedEdge], s: &Solid| -> Vec<Id<Edge>> {
        let here = list.iter().filter(|e| std::ptr::eq(solids[e.body], s));
        here.map(|e| e.edge).collect()
    };
    // Mit mehreren Körpern muss jedes Werkzeug nur einen davon treffen.
    let hits = RefCell::new(Hits::new(cutters.len()));
    let out = compute(
        env.doc,
        env.visible,
        env.id,
        &spec.picks,
        env.kernel,
        &|s, faces| {
            let faces = taper_chain(s, &faces, spec.tangent_chain, frame.z, tol);
            let edges = own(&edges, s);
            let mut used = Vec::new();
            let mut missed = FaceOpError::TaperCut;
            for (n, c) in cutters.iter().enumerate() {
                match split_faces(s, &faces, std::slice::from_ref(c), tol, env.cancel) {
                    Ok(_) => {
                        hits.borrow_mut().hit(n);
                        used.push(c.clone());
                    }
                    Err(e) if is_miss(&e) => {
                        hits.borrow_mut().miss(n, e.clone());
                        missed = e;
                    }
                    Err(e) => return Err(kernel_error(e)),
                }
            }
            let parting = !matches!(spec.kind, TaperType::Plane { .. });
            if parting && used.is_empty() && edges.is_empty() {
                return Err(kernel_error(missed));
            }
            let kind = match &spec.kind {
                TaperType::Plane { absolute, sides } => TaperKind::Plane {
                    frame,
                    mode: if *absolute {
                        TaperMode::Absolute
                    } else {
                        TaperMode::Relative
                    },
                    sides: spec.sides(*sides),
                },
                TaperType::Fixed { sides, .. } => TaperKind::Fixed {
                    cutters: used,
                    edges,
                    sides: spec.sides(*sides),
                },
                TaperType::Moving { side, .. } => TaperKind::Moving {
                    cutters: used,
                    edges,
                    angle: spec.angle.to_radians() * if spec.flip { -1.0 } else { 1.0 },
                    side: *side,
                    fixed: own(&fixed, s),
                },
            };
            let request = TaperRequest {
                faces,
                pull: frame.z,
                kind,
            };
            taper_faces(s, &request, tol, env.cancel).map_err(kernel_error)
        },
    )?;
    hits.into_inner().check()?;
    Ok(out)
}
