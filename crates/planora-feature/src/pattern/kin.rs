//! Welche Körper führen einen veränderten Körper fort? Zwischen dem gewählten Schritt und der
//! Anordnung kann er geteilt werden oder in einem anderen aufgehen.

use planora_drawing::parts::BodyKey;
use planora_kernel::BoolOp;

use crate::combine::piece_owners;
use crate::model::{BodyRef, Document, Feature, FeatureId, FeatureKind};

/// `keys` und alle Kennungen, unter denen diese Körper vom Schritt `from` an bis vor den Schritt
/// `until` weiterleben: Stücke und Vereinigungen.
pub(super) fn heirs(
    doc: &Document,
    from: FeatureId,
    until: FeatureId,
    keys: &[BodyKey],
) -> Vec<BodyKey> {
    let mut all = keys.to_vec();
    let start = doc.index_of(from).unwrap_or(0);
    let end = doc.index_of(until).unwrap_or(doc.features.len());
    for f in doc.features.get(start..end).unwrap_or_default() {
        if !f.suppressed {
            for key in passed_on(doc, f, &all) {
                if !all.contains(&key) {
                    all.push(key);
                }
            }
        }
    }
    all
}

/// Die Kennungen, die der Schritt `f` den Körpern `known` hinzufügt.
fn passed_on(doc: &Document, f: &Feature, known: &[BodyKey]) -> Vec<BodyKey> {
    let Some(res) = &f.result else {
        return Vec::new();
    };
    let knows = |r: &BodyRef| known.contains(&doc.body_key(*r));
    if let FeatureKind::Boolean { target, tool, op } = &f.kind {
        let joins = *op == BoolOp::Union && knows(tool);
        return joins.then(|| doc.body_key(*target)).into_iter().collect();
    }
    let into = res.joined.and_then(|n| res.participants.get(n));
    let mut out: Vec<BodyKey> = into
        .filter(|_| res.absorbed.iter().any(knows))
        .map(|r| doc.body_key(*r))
        .into_iter()
        .collect();
    let owners: Vec<BodyKey> = res.participants.iter().map(|r| doc.body_key(*r)).collect();
    let copies = matches!(f.kind, FeatureKind::Pattern(_) | FeatureKind::Mirror(_));
    let by_key = piece_owners(f.id, &owners, &res.piece_keys);
    for (n, key) in res.piece_keys.iter().enumerate() {
        // Kopien sind keine Stücke: Nur ein Stück nennt einen Beteiligten als Quelle.
        let owner = if copies {
            let of = res.piece_sources.get(n).copied().flatten();
            of.and_then(|of| res.participants.iter().position(|r| *r == of))
        } else {
            by_key[n]
        };
        let owner = owner.map(|o| owners[o]);
        if owner.is_some_and(|o| known.contains(&o) || out.contains(&o)) {
            out.push(*key);
        }
    }
    out
}
