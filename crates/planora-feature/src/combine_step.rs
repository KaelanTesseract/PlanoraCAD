//! Schritt „Kombinieren“ (Teilprojekt 13 Etappe 3, Entwurf §7.2): ein Zielkörper mit mehreren
//! Werkzeugkörpern. Das Ergebnis steht am Platz des Ziels; weitere Stücke stehen dahinter und haben
//! eine feste Kennung.

use crate::combine::{merge_piece, piece_key};
use crate::compute::{Computed, boolean_error, check_volume, visible_body};
use crate::error::FeatureError;
use crate::model::{BodyRef, Document, FeatureId};
use crate::shell::ordered;
use planora_i18n::tr;
use planora_kernel::{
    AnalyticKernel, BoolOp, BooleanError, FaceTag, Kernel, Solid, gather_lumps,
    merge_same_faces_at, split_lumps,
};

/// So viele Werkzeugkörper nimmt ein Schritt höchstens auf.
pub const MAX_COMBINE_TOOLS: usize = 1024;

/// Herkunft der Werkzeugflächen während der Rechnung. Kein Feature hat sie.
const MARK: u64 = u64::MAX;

#[derive(Clone, Debug, PartialEq)]
pub struct CombineSpec {
    pub target: BodyRef,
    pub tools: Vec<BodyRef>,
    pub op: BoolOp,
    /// „Werkzeuge beibehalten“: Die Werkzeugkörper bleiben stehen.
    pub keep_tools: bool,
}

impl CombineSpec {
    /// Ziel und Werkzeuge.
    pub(crate) fn bodies(&self) -> Vec<BodyRef> {
        std::iter::once(self.target)
            .chain(self.tools.iter().copied())
            .collect()
    }

    pub(crate) fn consumed(&self) -> Vec<BodyRef> {
        if self.keep_tools {
            vec![self.target]
        } else {
            self.bodies()
        }
    }

    pub(crate) fn check(&self) -> Result<(), FeatureError> {
        let invalid = |m: String| Err(FeatureError::InvalidInput(m));
        if self.tools.is_empty() {
            return invalid(tr!("feature-combine-no-tool"));
        }
        if self.tools.len() > MAX_COMBINE_TOOLS {
            let max = MAX_COMBINE_TOOLS.to_string();
            return invalid(tr!("feature-shell-too-many", max = max));
        }
        if self.tools.contains(&self.target) {
            return invalid(tr!("feature-target-tool"));
        }
        if (1..self.tools.len()).any(|i| self.tools[..i].contains(&self.tools[i])) {
            return invalid(tr!("feature-shell-body-twice"));
        }
        Ok(())
    }
}

/// Rolle einer Schnittfläche, deren Werkzeug `number` (ab 1) stehen bleibt.
fn kept_role(number: usize, role: &str) -> String {
    format!("tool#{number}/{role}")
}

/// Nummer des Werkzeugs und Rolle seiner Fläche (Umkehrung von [`kept_role`]).
pub(crate) fn kept_tool(role: &str) -> Option<(usize, &str)> {
    let (number, rest) = role.strip_prefix("tool#")?.split_once('/')?;
    Some((number.parse().ok()?, rest))
}

/// Merkt sich die Marken eines Werkzeugs, während seine Flächen [`MARK`] tragen.
struct Marked {
    solid: Solid,
    tags: Vec<Option<FaceTag>>,
}

impl Marked {
    /// `number`: Nummer des Werkzeugs (ab 1). Bleibt das Werkzeug stehen (`keep`), bekommen die
    /// Schnittflächen eigene Marken von `id`, sonst gäbe es zwei Flächen mit demselben Namen.
    fn new(tool: &Solid, id: FeatureId, number: usize, keep: bool) -> Marked {
        let mut solid = tool.clone();
        let mut tags = Vec::new();
        let ids: Vec<_> = solid.faces.iter().map(|(f, _)| f).collect();
        for f in ids {
            let old = solid.faces[f].tag.replace(FaceTag {
                origin: MARK,
                role: tags.len().to_string(),
            });
            tags.push(match old {
                Some(t) if keep => Some(FaceTag {
                    origin: id.0,
                    role: kept_role(number, &t.role),
                }),
                old => old,
            });
        }
        Marked { solid, tags }
    }

    fn restore(&self, s: &mut Solid) {
        let ids: Vec<_> = s.faces.iter().map(|(f, _)| f).collect();
        for f in ids {
            let tag = &mut s.faces[f].tag;
            let place = tag.as_ref().filter(|t| t.origin == MARK);
            if let Some(n) = place.and_then(|t| t.role.parse::<usize>().ok()) {
                *tag = self.tags.get(n).cloned().flatten();
            }
        }
    }
}

fn is_marked(s: &Solid) -> bool {
    s.faces
        .iter()
        .any(|(_, f)| f.tag.as_ref().is_some_and(|t| t.origin == MARK))
}

pub(crate) fn compute_combine(
    doc: &Document,
    visible: &[BodyRef],
    id: FeatureId,
    spec: &CombineSpec,
    kernel: &AnalyticKernel,
) -> Result<Computed, FeatureError> {
    let target = visible_body(doc, visible, spec.target)?;
    let mut tools = Vec::with_capacity(spec.tools.len());
    for (n, r) in spec.tools.iter().enumerate() {
        let s = visible_body(doc, visible, *r)?;
        tools.push(Marked::new(s, id, n + 1, spec.keep_tools));
    }
    let run = Run { doc, kernel };
    let (body, untouched) = match spec.op {
        BoolOp::Union => run.join(target, &tools)?,
        BoolOp::Difference => run.cut(target, &tools)?,
        BoolOp::Intersection => (run.common(target, &tools)?, Vec::new()),
    };

    let mut out = Computed {
        participants: vec![spec.target],
        ..Computed::default()
    };
    let mut pieces = match spec.op {
        // An einer Kante verbundene Teile sind wie in Fusion ein Körper.
        BoolOp::Union => vec![body],
        _ => ordered(doc, split_lumps(&body, &kernel.tolerance))?,
    };
    for p in &mut pieces {
        p.assign_origin(id.0);
    }
    let mut pieces = pieces.into_iter();
    out.bodies.extend(pieces.next());
    if !spec.keep_tools {
        for (n, r) in spec.tools.iter().enumerate() {
            if spec.op == BoolOp::Union && untouched.contains(&n) {
                // Das Werkzeug berührt nichts: Es bleibt ein eigener Körper mit eigenem Platz.
                out.participants.push(*r);
                out.bodies
                    .extend(visible_body(doc, visible, *r).ok().cloned());
            } else {
                out.absorbed.push(*r);
            }
        }
        out.joined = (spec.op == BoolOp::Union).then_some(0);
    }
    let owner = doc.body_key(spec.target);
    for (n, piece) in pieces.enumerate() {
        out.piece_keys
            .push(piece_key(id, owner, n + 1, &out.piece_keys));
        out.bodies.push(piece);
    }
    let names: Vec<String> = untouched
        .iter()
        .map(|n| {
            let name = doc.body_display_name(spec.tools[*n]).unwrap_or_default();
            tr!("feature-combine-untouched", name = name)
        })
        .collect();
    out.warning = (!names.is_empty()).then(|| names.join("; "));
    Ok(out)
}

struct Run<'a> {
    doc: &'a Document,
    kernel: &'a AnalyticKernel,
}

impl Run<'_> {
    /// Vereinigt das Ziel mit allen Werkzeugen, die es berühren, auch über andere Werkzeuge. Dazu
    /// die Nummern der übrigen.
    fn join(&self, target: &Solid, tools: &[Marked]) -> Result<(Solid, Vec<usize>), FeatureError> {
        let mut body = target.clone();
        let mut open: Vec<usize> = (0..tools.len()).collect();
        loop {
            let before = open.len();
            let mut rest = Vec::new();
            for n in open {
                let tool = &tools[n];
                let Ok(joined) =
                    merge_piece(self.doc, self.kernel, vec![body.clone()], &tool.solid)?
                else {
                    rest.push(n);
                    continue;
                };
                let joined = match <[Solid; 1]>::try_from(joined) {
                    Ok([one]) => one,
                    Err(many) => gather_lumps(&many),
                };
                body = merge_same_faces_at(&joined, &self.kernel.tolerance, Some(MARK))
                    .unwrap_or(joined);
                tool.restore(&mut body);
            }
            if rest.is_empty() || rest.len() == before {
                return Ok((body, rest));
            }
            open = rest;
        }
    }

    /// Schneidet alle Werkzeuge aus. Dazu die Nummern derer, die nichts wegnehmen.
    fn cut(&self, target: &Solid, tools: &[Marked]) -> Result<(Solid, Vec<usize>), FeatureError> {
        let mut body = target.clone();
        let mut untouched = Vec::new();
        for (n, tool) in tools.iter().enumerate() {
            match self.kernel.boolean(&body, &tool.solid, BoolOp::Difference) {
                Ok(mut cut) if is_marked(&cut) => {
                    check_volume(self.doc, BoolOp::Difference, &body, &tool.solid, &cut)?;
                    tool.restore(&mut cut);
                    body = cut;
                }
                // Nur Berührung, auch gekrümmt tangential: nichts weggenommen.
                Ok(_) | Err(BooleanError::AmbiguousContact) => untouched.push(n),
                Err(BooleanError::EmptyResult) => return Err(nothing_left()),
                Err(e) => return Err(boolean_error(&body, &tool.solid, &e)),
            }
        }
        Ok((body, untouched))
    }

    /// Was das Ziel mit der Vereinigung der Werkzeuge gemeinsam hat.
    fn common(&self, target: &Solid, tools: &[Marked]) -> Result<Solid, FeatureError> {
        let mut parts: Vec<Solid> = Vec::new();
        for tool in tools {
            let mut part = match self
                .kernel
                .boolean(target, &tool.solid, BoolOp::Intersection)
            {
                Ok(p) => p,
                Err(BooleanError::EmptyResult | BooleanError::AmbiguousContact) => continue,
                Err(e) => return Err(boolean_error(target, &tool.solid, &e)),
            };
            check_volume(self.doc, BoolOp::Intersection, target, &tool.solid, &part)?;
            tool.restore(&mut part);
            parts = match merge_piece(self.doc, self.kernel, parts, &part)? {
                Ok(joined) => joined,
                Err(mut apart) => {
                    apart.push(part);
                    apart
                }
            };
        }
        match parts.len() {
            0 => Err(nothing_left()),
            1 => Ok(parts.remove(0)),
            _ => Ok(gather_lumps(&parts)),
        }
    }
}

fn nothing_left() -> FeatureError {
    FeatureError::InvalidInput(tr!("feature-combine-nothing-left"))
}
