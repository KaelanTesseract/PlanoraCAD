//! Operation der Extrusion (TP 5a, Spec §6 und §6.1): Verbinden, Ausschneiden und Schnittmenge
//! der Werkzeugkörper mit den beteiligten Körpern, wie Fusion in einem Schritt der Zeitleiste.
//!
//! Ergebnis `i` gehört zum beteiligten Körper `participants[i]` (Kennung und Namen folgen ihm,
//! siehe [`Document::body_key`]); zerfällt ein Körper in getrennte Stücke, bleibt das größte an
//! seinem Platz, die übrigen kommen als neue Körper mit eigener, fester Kennung hinten an.
//! Spätere Bezüge folgen der Kennung ([`Document::follow_body_keys`]), nie still dem Platz.

use crate::compute::{boolean_error, check_volume, visible_body, volume};
use crate::error::FeatureError;
use crate::extrude_options::{BodyOp, Participants};
use crate::model::{BodyRef, Document, FeatureId, FeatureKind};
use planora_drawing::parts::BodyKey;
use planora_i18n::tr;
use planora_kernel::boolean::BooleanError;
use planora_kernel::bounds::exact_bounds;
use planora_kernel::{AnalyticKernel, BoolOp, Kernel, Solid, split_lumps};
use planora_math::DVec3;
use planora_mesh::{TessellationOptions, mass_properties, tessellate};

/// Oberes Bit des Index: Kennung eines abgetrennten Stücks (nie ein Ergebnis-Index).
const PIECE_KEY_BIT: u32 = 0x8000_0000;

/// Ergebnis von [`combine`].
#[derive(Debug)]
pub(crate) struct Combined {
    /// Erst je Platz eines Beteiligten ein Körper, danach die neuen Körper.
    pub bodies: Vec<Solid>,
    /// Beteiligte mit eigenem Platz: `bodies[i]` gehört zu `participants[i]`.
    pub participants: Vec<BodyRef>,
    /// Beim Verbinden in einem anderen Platz aufgegangene Beteiligte (ebenfalls verbraucht).
    pub absorbed: Vec<BodyRef>,
    /// Platz der Vereinigung beim Verbinden (dorthin folgen Bezüge auf `absorbed`).
    pub joined: Option<usize>,
    /// Kennungen der neuen Körper hinter den Plätzen (`bodies[participants.len() + k]`).
    pub piece_keys: Vec<BodyKey>,
    /// Warnung bei festen Beteiligten, die das Werkzeug nicht berührt.
    pub warning: Option<String>,
}

/// Achsparallele Hülle eines Körpers.
#[derive(Clone, Copy, Debug)]
struct Hull {
    lo: DVec3,
    hi: DVec3,
    /// Spielraum beim Vergleich: die lineare Toleranz, bei einer von innen genäherten Hülle
    /// (Freiform) mindestens die Sehnentoleranz des Netzes.
    slack: f64,
}

impl Hull {
    /// Genaue Hülle aus Ecken, Kanten und Flächen-Extrempunkten; nur mit Freiformflächen (dort
    /// ist sie von innen genähert) zusätzlich die Hülle des Netzes.
    fn of(doc: &Document, kernel: &AnalyticKernel, s: &Solid) -> Result<Hull, FeatureError> {
        let exact = exact_bounds(s, &[], &kernel.tolerance);
        if let Some(b) = exact.filter(|b| b.exact) {
            return Ok(Hull {
                lo: b.min,
                hi: b.max,
                slack: kernel.tolerance.linear,
            });
        }
        let options = TessellationOptions {
            chord_tolerance: doc.chord_tolerance,
        };
        let mesh = tessellate(s, &options).map_err(|e| FeatureError::Kernel(e.to_string()))?;
        let (mut lo, mut hi) = mass_properties(&mesh).bbox;
        if let Some(b) = exact {
            lo = lo.min(b.min);
            hi = hi.max(b.max);
        }
        Ok(Hull {
            lo,
            hi,
            slack: kernel.tolerance.linear.max(doc.chord_tolerance),
        })
    }

    /// Schneiden oder berühren sich die Hüllen (mit dem größeren Spielraum der beiden)?
    fn meets(&self, other: &Hull) -> bool {
        let eps = self.slack.max(other.slack);
        (0..3).all(|k| self.lo[k] <= other.hi[k] + eps && other.lo[k] <= self.hi[k] + eps)
    }
}

/// Ausgang je Kandidat.
enum Outcome {
    /// Das Werkzeug berührt den Körper nicht.
    Untouched,
    /// Ausgeschnitten bzw. Schnittmenge.
    Changed(Solid),
    /// Beim Verbinden in die Vereinigung aufgenommen.
    Joined,
}

/// Verrechnet die Werkzeuge `tools` der Extrusion `id` mit der Operation `op` (Neuer Körper
/// liefert die Werkzeuge unverändert). `participants`: feste Liste oder `Auto` (alle vor dem
/// Feature vorhandenen, nicht verbrauchten Körper aus `visible`, die ein Werkzeug selbst
/// berührt, in Reihenfolge der Zeitleiste; das Auge im Baum spielt keine Rolle, Spec §6.1).
///
/// Berührt heißt: Ausschneiden hinterlässt Flächen mit der Herkunft der Extrusion; die
/// Schnittmenge ist nicht leer; beim Verbinden hängt der Körper mit einem Werkzeug zu einem
/// Stück zusammen. Feste Liste: Ein verbrauchter oder fehlender Körper ist ein Fehler
/// (`BodyNotFound`); einen nicht berührten gibt es unverändert weiter, mit Warnung. Bei `Auto`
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
                joined: None,
                piece_keys: Vec::new(),
                warning: None,
            });
        }
        BodyOp::Join => BoolOp::Union,
        BodyOp::Cut => BoolOp::Difference,
        BodyOp::Intersect => BoolOp::Intersection,
    };
    let auto = matches!(participants, Participants::Auto);
    let tool_hulls = tools
        .iter()
        .map(|t| Hull::of(doc, kernel, t))
        .collect::<Result<Vec<_>, _>>()?;
    if tool_hulls.is_empty() {
        return Err(no_target());
    }
    // Die Kandidaten mit ihrem Körper und ihrer Hülle; bei `Auto` nur, wenn die Hülle die eines
    // Werkzeugs trifft (die eigentliche Prüfung folgt topologisch).
    let mut candidates: Vec<(BodyRef, &Solid, Hull)> = Vec::new();
    match participants {
        Participants::Auto => {
            for r in visible {
                let Ok(s) = visible_body(doc, visible, *r) else {
                    continue; // Netz-Körper nehmen nicht teil.
                };
                let hull = Hull::of(doc, kernel, s)?;
                if tool_hulls.iter().any(|th| hull.meets(th)) {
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
                candidates.push((*r, s, Hull::of(doc, kernel, s)?));
            }
        }
    }

    // Je Kandidat das Ergebnis, falls ein Werkzeug ihn wirklich berührt.
    let mut results: Vec<Outcome> = Vec::with_capacity(candidates.len());
    let mut united: Option<Solid> = None;
    match bool_op {
        BoolOp::Difference => {
            for (_, s, hull) in &candidates {
                let mut current: Option<Solid> = None;
                for (t, th) in tools.iter().zip(&tool_hulls) {
                    if !hull.meets(th) {
                        continue;
                    }
                    let before = current.as_ref().unwrap_or(s);
                    let cut = kernel
                        .boolean(before, t, BoolOp::Difference)
                        .map_err(|e| boolean_error(before, t, &e))?;
                    // Ohne Fläche des Werkzeugs im Ergebnis hat es den Körper nicht berührt
                    // (nur Fläche an Fläche oder gar nicht); auch ein winziger Schnitt zählt.
                    if current.is_none() && !has_origin(&cut, id) {
                        continue;
                    }
                    check_volume(doc, BoolOp::Difference, before, t, &cut)?;
                    current = Some(cut);
                }
                results.push(current.map_or(Outcome::Untouched, Outcome::Changed));
            }
        }
        BoolOp::Intersection => {
            let (all, _) = unite(doc, kernel, &tools)?;
            for (_, s, hull) in &candidates {
                if !tool_hulls.iter().any(|th| hull.meets(th)) {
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
            // Jeder Kandidat wird gegen die Werkzeuge geprüft, nicht gegen die wachsende
            // Vereinigung: Das Ergebnis hängt nicht von der Reihenfolge ab, und ein Körper, der
            // nur einen anderen Beteiligten berührt, bleibt draußen.
            let (all, all_lumps) = unite(doc, kernel, &tools)?;
            let mut acc: Option<Solid> = None;
            for (_, s, hull) in &candidates {
                if !tool_hulls.iter().any(|th| hull.meets(th)) {
                    results.push(Outcome::Untouched);
                    continue;
                }
                let with_tools = kernel
                    .boolean(&all, s, BoolOp::Union)
                    .map_err(|e| boolean_error(&all, s, &e))?;
                if lumps(kernel, &with_tools) >= all_lumps + lumps(kernel, s) {
                    results.push(Outcome::Untouched);
                    continue;
                }
                check_volume(doc, BoolOp::Union, &all, s, &with_tools)?;
                acc = Some(match acc {
                    None => with_tools,
                    // Berührt das Werkzeug, berührt er auch die Vereinigung, die es enthält.
                    Some(prev) => {
                        let joined = kernel
                            .boolean(&prev, s, BoolOp::Union)
                            .map_err(|e| boolean_error(&prev, s, &e))?;
                        check_volume(doc, BoolOp::Union, &prev, s, &joined)?;
                        joined
                    }
                });
                results.push(Outcome::Joined);
            }
            united = Some(acc.unwrap_or(all));
        }
    }

    // Plätze, Aufgegangene, neue Stücke und Warnung.
    let mut bodies: Vec<Solid> = Vec::new();
    let mut slots: Vec<BodyRef> = Vec::new();
    let mut absorbed: Vec<BodyRef> = Vec::new();
    let mut joined: Option<usize> = None;
    let mut extra: Vec<Solid> = Vec::new();
    let mut piece_keys: Vec<BodyKey> = Vec::new();
    let mut untouched: Vec<String> = Vec::new();
    for ((r, s, _), result) in candidates.iter().zip(results) {
        let solid = match result {
            Outcome::Untouched if auto => continue,
            Outcome::Untouched => {
                untouched.push(doc.body_display_name(*r).unwrap_or_default());
                slots.push(*r);
                bodies.push((*s).clone());
                continue;
            }
            Outcome::Joined if joined.is_some() => {
                absorbed.push(*r);
                continue;
            }
            Outcome::Joined => {
                // Die Vereinigung kommt an den Platz des ersten berührten Körpers.
                joined = Some(slots.len());
                match united.take() {
                    Some(acc) => acc,
                    None => continue,
                }
            }
            Outcome::Changed(solid) => solid,
        };
        let mut pieces = largest_first(doc, kernel, id, solid)?.into_iter();
        let Some(first) = pieces.next() else { continue };
        slots.push(*r);
        bodies.push(first);
        let owner = doc.body_key(*r);
        for (n, piece) in pieces.enumerate() {
            piece_keys.push(piece_key(id, owner, n + 1, &piece_keys));
            extra.push(piece);
        }
    }
    if joined.is_none()
        && bool_op == BoolOp::Union
        && let Some(acc) = united.take()
    {
        // Verbinden ohne Berührung: die Werkzeuge als neue Körper (Fusion).
        let owner = BodyKey {
            feature: id.0,
            index: u32::MAX,
        };
        for (n, piece) in largest_first(doc, kernel, id, acc)?.into_iter().enumerate() {
            piece_keys.push(piece_key(id, owner, n, &piece_keys));
            extra.push(piece);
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
        joined,
        piece_keys,
        warning,
    })
}

fn no_target() -> FeatureError {
    FeatureError::InvalidInput(tr!("extrude-no-target"))
}

/// Trägt der Körper Flächen mit der Herkunft `id`?
fn has_origin(s: &Solid, id: FeatureId) -> bool {
    s.faces
        .iter()
        .any(|(_, f)| f.tag.as_ref().is_some_and(|t| t.origin == id.0))
}

/// Zahl der getrennten Stücke eines Körpers.
fn lumps(kernel: &AnalyticKernel, s: &Solid) -> usize {
    split_lumps(s, &kernel.tolerance).len()
}

/// Feste Kennung des `n`-ten abgetrennten Stücks des Beteiligten `owner` (FNV-1a über Feature,
/// Beteiligten und Nummer, oberes Bit gesetzt): Sie hängt nicht vom Platz in der Liste ab, ein
/// Bezug bleibt also beim Stück desselben Beteiligten, auch wenn andere Beteiligte sich ändern.
/// Die Nummer folgt der Größenfolge der Stücke (Spec §6.1: das größte bleibt am Platz, die
/// übrigen dahinter); tauschen zwei Stücke desselben Körpers ihre Größenfolge, tauschen sie
/// auch ihre Kennung (vermerkt in offene-punkte.md). Bei einem Zusammenstoß innerhalb des
/// Features weicht sie auf die nächste freie Zahl aus.
fn piece_key(id: FeatureId, owner: BodyKey, n: usize, taken: &[BodyKey]) -> BodyKey {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let words = [id.0, owner.feature, u64::from(owner.index), n as u64];
    for w in words {
        for b in w.to_le_bytes() {
            h ^= u64::from(b);
            h = h.wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
    let mut index = PIECE_KEY_BIT | (h as u32 & !PIECE_KEY_BIT);
    while taken.iter().any(|k| k.index == index) {
        index = PIECE_KEY_BIT | (index.wrapping_add(1) & !PIECE_KEY_BIT);
    }
    BodyKey {
        feature: id.0,
        index,
    }
}

/// Vereinigt die Werkzeuge zu einem Körper (getrennte Werkzeuge bleiben getrennte Schalen) und
/// liefert die Zahl seiner Stücke; die Volumenprobe gilt nur für Paare, die sich berühren.
fn unite(
    doc: &Document,
    kernel: &AnalyticKernel,
    tools: &[Solid],
) -> Result<(Solid, usize), FeatureError> {
    let mut iter = tools.iter();
    let Some(first) = iter.next() else {
        return Err(no_target());
    };
    let mut acc = first.clone();
    let mut acc_lumps = lumps(kernel, &acc);
    for t in iter {
        let joined = kernel
            .boolean(&acc, t, BoolOp::Union)
            .map_err(|e| boolean_error(&acc, t, &e))?;
        let n = lumps(kernel, &joined);
        if n < acc_lumps + lumps(kernel, t) {
            check_volume(doc, BoolOp::Union, &acc, t, &joined)?;
        }
        acc = joined;
        acc_lumps = n;
    }
    Ok((acc, acc_lumps))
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

/// Wem ein Ergebnis einer Extrusion mit Operation gehört.
pub(crate) enum Owner {
    /// Platz eines beteiligten Körpers.
    Participant(BodyRef),
    /// Neuer Körper (abgetrenntes Stück) mit fester Kennung.
    Piece(BodyKey),
}

impl Document {
    /// Körper, die das Feature `id` verbraucht (ersetzt): wie
    /// [`FeatureKind::consumed_bodies`], bei einer Extrusion mit Operation die beteiligten
    /// Körper ihrer letzten gelungenen Berechnung. Ohne Ergebnis (Fehler, unterdrückt) gilt bei
    /// fester Liste diese, bei `Auto` nichts: Ohne Rechnung weiß niemand, was `Auto` berührt.
    /// Für ein unbekanntes Feature leer.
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

    /// Wem das Ergebnis `r` einer Extrusion mit Operation gehört (Spec §6.1); `None` für andere
    /// Arten, ohne Ergebnis und für einen Index außerhalb.
    pub(crate) fn owner_of(&self, r: BodyRef) -> Option<Owner> {
        let f = self.feature(r.feature)?;
        if !f.kind.combines_bodies() {
            return None;
        }
        let res = f.result.as_ref()?;
        if let Some(p) = res.participants.get(r.index) {
            return Some(Owner::Participant(*p));
        }
        res.piece_keys
            .get(r.index - res.participants.len())
            .map(|k| Owner::Piece(*k))
    }

    /// Hängt die Körperbezüge des Features an `idx` um, deren Kennung (`body_key`) sich seit der
    /// letzten gelungenen Berechnung geändert hat, weil eine Extrusion mit Operation ihre Plätze
    /// neu verteilt hat (Spec §6.1): auf das Ergebnis derselben Extrusion mit der gemerkten
    /// Kennung, bei einem beim Verbinden aufgegangenen Körper auf die Vereinigung. Gibt es keins,
    /// ist das ein Fehler mit dem Namen des Körpers, nie still ein anderer Körper. Verglichen wird
    /// je Bezug: Nur ein vom Nutzer geänderter Bezug hat keinen gemerkten Eintrag und wird nach
    /// der nächsten gelungenen Berechnung neu gemerkt; die übrigen werden weiter geprüft.
    pub(crate) fn follow_body_keys(&mut self, idx: usize) -> Result<(), FeatureError> {
        let f = &self.features[idx];
        if f.body_keys.is_empty() {
            return Ok(());
        }
        let refs = crate::timeline::body_refs(&f.kind);
        let mut new_refs = refs.clone();
        for (i, r) in refs.iter().enumerate() {
            let Some(key) = f.body_keys.iter().find(|(s, _)| s == r).map(|(_, k)| *k) else {
                continue;
            };
            let Some(producer) = self.feature(r.feature) else {
                continue;
            };
            if !producer.kind.combines_bodies() {
                continue;
            }
            let Some(res) = producer.result.as_ref() else {
                continue; // Fehler oder unterdrückt: meldet der normale Weg.
            };
            if r.index < res.bodies.len() && self.body_key(*r) == key {
                continue;
            }
            let found = (0..res.bodies.len())
                .map(|index| BodyRef {
                    feature: r.feature,
                    index,
                })
                .find(|c| self.body_key(*c) == key)
                .or_else(|| {
                    let into = res.joined?;
                    res.absorbed
                        .iter()
                        .any(|a| self.body_key(*a) == key)
                        .then_some(BodyRef {
                            feature: r.feature,
                            index: into,
                        })
                });
            match found {
                Some(c) => new_refs[i] = c,
                None => {
                    let name = self
                        .body_display_name(BodyRef {
                            feature: FeatureId(key.feature),
                            index: key.index as usize,
                        })
                        .unwrap_or_else(|| {
                            self.feature(r.feature)
                                .map_or_else(String::new, |f| f.name.clone())
                        });
                    return Err(FeatureError::InvalidInput(tr!(
                        "feature-body-key-lost",
                        name = name
                    )));
                }
            }
        }
        if new_refs == refs {
            return Ok(());
        }
        let version = self.bump();
        let f = &mut self.features[idx];
        for (slot, new) in crate::timeline::body_refs_mut(&mut f.kind)
            .into_iter()
            .zip(&new_refs)
        {
            *slot = *new;
        }
        f.version = version;
        // Die gemerkten Kennungen bleiben (auch nach dem Folgen in eine Vereinigung); nur der
        // Bezug des Eintrags wandert mit.
        for (old, new) in refs.iter().zip(&new_refs) {
            if old != new
                && let Some(e) = f.body_keys.iter_mut().find(|(s, _)| s == old)
            {
                e.0 = *new;
            }
        }
        Ok(())
    }

    /// Merkt nach einer gelungenen Berechnung je Körperbezug des Features an `idx` dessen
    /// Kennung. Schon gemerkte Einträge bleiben (je Bezug verglichen), Einträge für nicht mehr
    /// vorhandene Bezüge fallen weg. Gespeichert (Bild, Datei) werden davon nur die Einträge für
    /// Bezüge auf Extrusionen mit Operation ([`Document::stored_body_keys`]).
    pub(crate) fn remember_body_keys(&mut self, idx: usize) {
        let refs = crate::timeline::body_refs(&self.features[idx].kind);
        let old = &self.features[idx].body_keys;
        let keys: Vec<(BodyRef, BodyKey)> = refs
            .iter()
            .map(|r| match old.iter().find(|(s, _)| s == r) {
                Some(e) => *e,
                None => (*r, self.body_key(*r)),
            })
            .collect();
        self.features[idx].body_keys = keys;
    }

    /// Die gemerkten Kennungen des Features `f`, die ins Bild und in die Datei gehören: nur für
    /// Bezüge auf eine Extrusion mit Operation (nur dort verteilen sich Plätze neu). Alte
    /// Dokumente haben solche Bezüge nicht und bleiben bytegleich.
    pub(crate) fn stored_body_keys(&self, f: &crate::model::Feature) -> Vec<(BodyRef, BodyKey)> {
        f.body_keys
            .iter()
            .filter(|(r, _)| {
                self.feature(r.feature)
                    .is_some_and(|p| p.kind.combines_bodies())
            })
            .copied()
            .collect()
    }
}
