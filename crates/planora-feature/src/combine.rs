//! Operation der Extrusion (TP 5a, Spec §6 und §6.1): Verbinden, Ausschneiden und Schnittmenge
//! der Werkzeugkörper mit den beteiligten Körpern, wie Fusion in einem Schritt der Zeitleiste.
//!
//! Ergebnis `i` gehört zum beteiligten Körper `participants[i]` (Kennung und Namen folgen ihm,
//! siehe [`Document::body_key`]); zerfällt ein Körper in getrennte Stücke, bleibt das größte an
//! seinem Platz, die übrigen kommen als neue Körper hinten an.

use crate::compute::{boolean_error, check_volume, visible_body, volume};
use crate::error::FeatureError;
use crate::extrude_options::{BodyOp, Participants};
use crate::model::{BodyRef, Document, FeatureId, FeatureKind};
use planora_i18n::tr;
use planora_kernel::boolean::BooleanError;
use planora_kernel::{AnalyticKernel, BoolOp, Kernel, Solid, split_lumps};
use planora_math::DVec3;
use planora_mesh::{TessellationOptions, mass_properties, tessellate};

/// Relative Volumenänderung, unter der ein Ausschnitt den Körper nicht berührt (nur Fläche an
/// Fläche oder gar nicht).
const UNTOUCHED_REL: f64 = 1e-6;

/// Ergebnis von [`combine`].
#[derive(Debug)]
pub(crate) struct Combined {
    /// Erst je Platz eines Beteiligten ein Körper, danach die neuen Körper.
    pub bodies: Vec<Solid>,
    /// Beteiligte mit eigenem Platz: `bodies[i]` gehört zu `participants[i]`.
    pub participants: Vec<BodyRef>,
    /// Beim Verbinden in einem anderen Platz aufgegangene Beteiligte (ebenfalls verbraucht).
    pub absorbed: Vec<BodyRef>,
    /// Warnung bei festen Beteiligten, die das Werkzeug nicht berührt.
    pub warning: Option<String>,
}

/// Ausgang je Kandidat.
enum Outcome {
    /// Das Werkzeug berührt den Körper nicht (Volumen unverändert bzw. nichts gemeinsam).
    Untouched,
    /// Ausgeschnitten bzw. Schnittmenge.
    Changed(Solid),
    /// Beim Verbinden in die Vereinigung aufgenommen.
    Joined,
}

/// Achsparallele Hülle eines Körpers (aus der Vernetzung, auch für gekrümmte Flächen).
#[derive(Clone, Copy, Debug)]
struct Hull {
    lo: DVec3,
    hi: DVec3,
}

impl Hull {
    fn of(doc: &Document, s: &Solid) -> Result<Hull, FeatureError> {
        let options = TessellationOptions {
            chord_tolerance: doc.chord_tolerance,
        };
        let mesh = tessellate(s, &options).map_err(|e| FeatureError::Kernel(e.to_string()))?;
        let (lo, hi) = mass_properties(&mesh).bbox;
        Ok(Hull { lo, hi })
    }

    /// Schneiden oder berühren sich die Hüllen (mit Spielraum `eps` gegen Sehnenfehler)?
    fn meets(&self, other: &Hull, eps: f64) -> bool {
        (0..3).all(|k| self.lo[k] <= other.hi[k] + eps && other.lo[k] <= self.hi[k] + eps)
    }

    fn join(&self, other: &Hull) -> Hull {
        Hull {
            lo: self.lo.min(other.lo),
            hi: self.hi.max(other.hi),
        }
    }
}

/// Verrechnet die Werkzeuge `tools` der Extrusion `id` mit der Operation `op` (≠ Neuer Körper
/// liefert die Werkzeuge unverändert). `participants`: feste Liste oder `Auto` (alle vor dem
/// Feature vorhandenen, nicht verbrauchten Körper aus `visible`, die das Werkzeug berührt, in
/// Reihenfolge der Zeitleiste; das Auge im Baum spielt keine Rolle, Spec §6.1).
///
/// Feste Liste: Ein verbrauchter oder fehlender Körper ist ein Fehler (`BodyNotFound`); einen
/// Körper, den das Werkzeug nicht berührt, gibt es unverändert weiter, mit Warnung. Bei `Auto`
/// fällt er weg. Ausschneiden und Schnittmenge ohne jede Berührung (auch bei leerer Liste) sind
/// ein Fehler; Verbinden ohne Berührung legt wie Fusion neue Körper an.
pub(crate) fn combine(
    doc: &Document,
    kernel: &AnalyticKernel,
    id: FeatureId,
    op: BodyOp,
    tools: Vec<Solid>,
    participants: &Participants,
    visible: &[BodyRef],
) -> Result<Combined, FeatureError> {
    let bool_op = match op {
        BodyOp::NewBody => {
            return Ok(Combined {
                bodies: tools,
                participants: Vec::new(),
                absorbed: Vec::new(),
                warning: None,
            });
        }
        BodyOp::Join => BoolOp::Union,
        BodyOp::Cut => BoolOp::Difference,
        BodyOp::Intersect => BoolOp::Intersection,
    };
    let auto = matches!(participants, Participants::Auto);
    let eps = kernel.tolerance.linear.max(doc.chord_tolerance);
    let tool_hulls = tools
        .iter()
        .map(|t| Hull::of(doc, t))
        .collect::<Result<Vec<_>, _>>()?;
    let Some(tools_hull) = tool_hulls.iter().copied().reduce(|a, b| a.join(&b)) else {
        return Err(no_target());
    };
    // Die Kandidaten mit ihrem Körper und ihrer Hülle.
    let mut candidates: Vec<(BodyRef, &Solid, Hull)> = Vec::new();
    match participants {
        Participants::Auto => {
            for r in visible {
                let Ok(s) = visible_body(doc, visible, *r) else {
                    continue; // Netz-Körper nehmen nicht teil.
                };
                let hull = Hull::of(doc, s)?;
                if hull.meets(&tools_hull, eps) {
                    candidates.push((*r, s, hull));
                }
            }
        }
        Participants::Fixed(list) => {
            for r in list {
                if candidates.iter().any(|(c, _, _)| c == r) {
                    continue;
                }
                let s = visible_body(doc, visible, *r)?;
                candidates.push((*r, s, Hull::of(doc, s)?));
            }
        }
    }

    // Je Kandidat das Ergebnis, falls das Werkzeug ihn wirklich berührt.
    let mut results: Vec<Outcome> = Vec::with_capacity(candidates.len());
    let mut united: Option<Solid> = None;
    match bool_op {
        BoolOp::Difference => {
            for (_, s, hull) in &candidates {
                let mut current: Option<Solid> = None;
                for (t, th) in tools.iter().zip(&tool_hulls) {
                    if !hull.meets(th, eps) {
                        continue;
                    }
                    let before = current.as_ref().unwrap_or(s);
                    let cut = kernel
                        .boolean(before, t, BoolOp::Difference)
                        .map_err(|e| boolean_error(before, t, &e))?;
                    let (v0, v1) = (volume(doc, before)?, volume(doc, &cut)?);
                    if (v0 - v1).abs() <= UNTOUCHED_REL * v0.abs().max(1.0) {
                        continue; // keine echte Berührung
                    }
                    check_volume(doc, BoolOp::Difference, before, t, &cut)?;
                    current = Some(cut);
                }
                results.push(current.map_or(Outcome::Untouched, Outcome::Changed));
            }
        }
        BoolOp::Intersection => {
            let all = unite(doc, kernel, &tools)?;
            for (_, s, hull) in &candidates {
                if !hull.meets(&tools_hull, eps) {
                    results.push(Outcome::Untouched);
                    continue;
                }
                match kernel.boolean(s, &all, BoolOp::Intersection) {
                    Ok(common) => {
                        check_volume(doc, BoolOp::Intersection, s, &all, &common)?;
                        results.push(Outcome::Changed(common));
                    }
                    // Nichts gemeinsam (auch nur Fläche an Fläche): nicht berührt.
                    Err(BooleanError::EmptyResult) => results.push(Outcome::Untouched),
                    Err(e) => return Err(boolean_error(s, &all, &e)),
                }
            }
        }
        BoolOp::Union => {
            let mut acc = unite(doc, kernel, &tools)?;
            let mut acc_hull = tools_hull;
            for (_, s, hull) in &candidates {
                if !hull.meets(&acc_hull, eps) {
                    results.push(Outcome::Untouched);
                    continue;
                }
                let joined = kernel
                    .boolean(&acc, s, BoolOp::Union)
                    .map_err(|e| boolean_error(&acc, s, &e))?;
                if lumps(kernel, &joined) < lumps(kernel, &acc) + lumps(kernel, s) {
                    check_volume(doc, BoolOp::Union, &acc, s, &joined)?;
                    acc = joined;
                    acc_hull = acc_hull.join(hull);
                    results.push(Outcome::Joined);
                } else {
                    results.push(Outcome::Untouched);
                }
            }
            united = Some(acc);
        }
    }

    // Plätze, Aufgegangene und Warnung.
    let mut bodies: Vec<Solid> = Vec::new();
    let mut slots: Vec<BodyRef> = Vec::new();
    let mut absorbed: Vec<BodyRef> = Vec::new();
    let mut extra: Vec<Solid> = Vec::new();
    let mut untouched: Vec<String> = Vec::new();
    let mut join_placed = false;
    for ((r, s, _), result) in candidates.iter().zip(results) {
        let solid = match result {
            Outcome::Untouched if auto => continue,
            Outcome::Untouched => {
                untouched.push(doc.body_display_name(*r).unwrap_or_default());
                slots.push(*r);
                bodies.push((*s).clone());
                continue;
            }
            Outcome::Joined if join_placed => {
                absorbed.push(*r);
                continue;
            }
            Outcome::Joined => {
                // Das vereinigte Ergebnis kommt an den Platz des ersten berührten Körpers.
                join_placed = true;
                match united.take() {
                    Some(acc) => acc,
                    None => continue,
                }
            }
            Outcome::Changed(solid) => solid,
        };
        let mut pieces = largest_first(doc, kernel, id, solid)?.into_iter();
        if let Some(first) = pieces.next() {
            slots.push(*r);
            bodies.push(first);
        }
        extra.extend(pieces);
    }
    if !join_placed && bool_op == BoolOp::Union {
        // Verbinden ohne Berührung: die Werkzeuge als neue Körper (Fusion).
        if let Some(acc) = united.take() {
            extra.extend(largest_first(doc, kernel, id, acc)?);
        }
    }
    if bool_op != BoolOp::Union && untouched.len() == slots.len() {
        return Err(no_target());
    }
    bodies.extend(extra);
    let warning = (!untouched.is_empty()).then(|| {
        untouched
            .iter()
            .map(|name| tr!("extrude-body-untouched", name = name.as_str()))
            .collect::<Vec<_>>()
            .join("; ")
    });
    Ok(Combined {
        bodies,
        participants: slots,
        absorbed,
        warning,
    })
}

fn no_target() -> FeatureError {
    FeatureError::InvalidInput(tr!("extrude-no-target"))
}

/// Zahl der getrennten Stücke eines Körpers.
fn lumps(kernel: &AnalyticKernel, s: &Solid) -> usize {
    split_lumps(s, &kernel.tolerance).len()
}

/// Vereinigt die Werkzeuge zu einem Körper (getrennte Werkzeuge bleiben getrennte Schalen);
/// die Volumenprobe gilt nur für Paare, die sich wirklich berühren.
fn unite(doc: &Document, kernel: &AnalyticKernel, tools: &[Solid]) -> Result<Solid, FeatureError> {
    let mut iter = tools.iter();
    let Some(first) = iter.next() else {
        return Err(no_target());
    };
    let mut acc = first.clone();
    for t in iter {
        let joined = kernel
            .boolean(&acc, t, BoolOp::Union)
            .map_err(|e| boolean_error(&acc, t, &e))?;
        if lumps(kernel, &joined) < lumps(kernel, &acc) + lumps(kernel, t) {
            check_volume(doc, BoolOp::Union, &acc, t, &joined)?;
        }
        acc = joined;
    }
    Ok(acc)
}

/// Zerlegt ein Ergebnis in seine Stücke (Hohlräume bleiben bei ihrem Stück), das größte zuerst;
/// neue Flächen tragen die Herkunft der Extrusion.
fn largest_first(
    doc: &Document,
    kernel: &AnalyticKernel,
    id: FeatureId,
    mut solid: Solid,
) -> Result<Vec<Solid>, FeatureError> {
    solid.assign_origin(id.0);
    let pieces = split_lumps(&solid, &kernel.tolerance);
    if pieces.len() <= 1 {
        return Ok(pieces);
    }
    let mut sized = pieces
        .into_iter()
        .map(|p| Ok((volume(doc, &p)?, p)))
        .collect::<Result<Vec<_>, FeatureError>>()?;
    // Stabil: Bei gleichem Volumen bleibt die Reihenfolge des Kernels.
    sized.sort_by(|a, b| b.0.total_cmp(&a.0));
    Ok(sized.into_iter().map(|(_, p)| p).collect())
}

impl Document {
    /// Körper, die das Feature `id` verbraucht (ersetzt): wie
    /// [`FeatureKind::consumed_bodies`], bei einer Extrusion mit Operation die beteiligten
    /// Körper ihrer letzten Berechnung (vor der ersten Berechnung bei fester Liste diese, bei
    /// `Auto` keine). Für ein unbekanntes Feature leer.
    pub fn consumed_by(&self, id: FeatureId) -> Vec<BodyRef> {
        let Some(f) = self.feature(id) else {
            return Vec::new();
        };
        if !f.kind.combines_bodies() {
            return f.kind.consumed_bodies();
        }
        if let Some(r) = &f.result {
            return r.participants.iter().chain(&r.absorbed).copied().collect();
        }
        match &f.kind {
            FeatureKind::Extrude {
                options: Some(o), ..
            } => match &o.participants {
                Participants::Fixed(list) => {
                    let mut out: Vec<BodyRef> = Vec::with_capacity(list.len());
                    for r in list {
                        if !out.contains(r) {
                            out.push(*r);
                        }
                    }
                    out
                }
                Participants::Auto => Vec::new(),
            },
            _ => Vec::new(),
        }
    }

    /// Der beteiligte Körper, dem das Ergebnis `r` einer Extrusion mit Operation gehört (Spec
    /// §6.1); `None` für neue Körper und andere Arten.
    pub(crate) fn participant_of(&self, r: BodyRef) -> Option<BodyRef> {
        let f = self.feature(r.feature)?;
        if !f.kind.combines_bodies() {
            return None;
        }
        f.result.as_ref()?.participants.get(r.index).copied()
    }
}
