//! „Optimiert“ und Flächen mit modellierten Gewinden (TP 12 E5): Der Kernel setzt die Gänge nicht
//! als Flächen ein. Kopiert wird darum die glatte Wand, und das Gewinde kommt danach hinein.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use planora_kernel::{Face, Id, Solid};
use planora_math::DVec3;

use super::features::{Action, Compute, Play};
use super::step::PlacedObjects;
use super::threads::ThreadSource;
use crate::cosmetic_thread::depth_range;
use crate::error::FeatureError;
use crate::face_edit::FacePick;
use crate::hole::HoleTap;
use crate::model::{Document, FeatureId, FeatureKind, FeatureStatus};
use crate::refs::FaceRef;
use crate::thread::Cylinder;

/// Stände der Zweitfassungen, weit weg von denen echter Dokumente.
static VERSIONS: AtomicU64 = AtomicU64::new(1 << 62);

fn modeled(kind: &FeatureKind) -> bool {
    match kind {
        FeatureKind::Hole(h) => matches!(h.tap, HoleTap::Tapped { modeled: true, .. }),
        FeatureKind::Thread(t) => t.modeled,
        _ => false,
    }
}

/// Die Schritte mit modelliertem Gewinde hinter `steps`, auch in Anordnungen.
pub(super) fn thread_steps(doc: &Document, steps: &[FeatureId], out: &mut Vec<FeatureId>) {
    for step in steps {
        let Some(f) = doc.feature(*step) else {
            continue;
        };
        let objects = match &f.kind {
            FeatureKind::Pattern(p) => Some(&p.objects),
            FeatureKind::Mirror(m) => Some(&m.objects),
            kind => {
                if modeled(kind) && !out.contains(step) {
                    out.push(*step);
                }
                None
            }
        };
        match objects {
            Some(PlacedObjects::Features(set)) => thread_steps(doc, &set.steps, out),
            Some(PlacedObjects::Faces(picks)) => thread_steps(doc, &origins(picks), out),
            _ => {}
        }
    }
}

/// Herkunft der Flächen, jede einmal.
pub(super) fn origins(picks: &[FacePick]) -> Vec<FeatureId> {
    let mut out: Vec<FeatureId> = Vec::new();
    for r in picks.iter().flat_map(|p| &p.faces) {
        if !out.contains(&FeatureId(r.origin)) {
            out.push(FeatureId(r.origin));
        }
    }
    out
}

/// Modellierte Schritte „Gewinde“ vor `id` an Wänden von `steps`, die selbst nicht gewählt sind: Als
/// Flächen am fertigen Körper gehen sie mit.
pub(super) fn guests(doc: &Document, id: FeatureId, steps: &[FeatureId]) -> Vec<FeatureId> {
    let until = doc.index_of(id).unwrap_or(doc.features.len());
    let on = |k: &FeatureKind| match k {
        FeatureKind::Thread(t) if t.modeled => origins(&t.picks).iter().any(|o| steps.contains(o)),
        _ => false,
    };
    doc.features[..until]
        .iter()
        .filter(|f| f.status == FeatureStatus::Ok && !steps.contains(&f.id) && on(&f.kind))
        .map(|f| f.id)
        .collect()
}

/// Das Dokument vor `id`, alle Gewinde darin nicht modelliert: Blieben welche übrig, rechnete jede
/// Anordnung davor wieder so ein Dokument. `None`, wenn dann ein Schritt scheitert, der jetzt gelingt.
pub(super) fn smooth(
    doc: &Document,
    id: FeatureId,
    cancel: Option<&AtomicBool>,
) -> Result<Option<Document>, FeatureError> {
    let until = doc.index_of(id).ok_or(FeatureError::UnknownFeature)?;
    let mut flat = doc.clone();
    flat.marker = until;
    flat.next_version = VERSIONS.fetch_add(1 << 20, Ordering::Relaxed);
    for n in 0..until {
        if !modeled(&flat.features[n].kind) {
            continue;
        }
        let version = flat.bump();
        let f = &mut flat.features[n];
        f.version = version;
        match &mut f.kind {
            FeatureKind::Hole(h) => {
                if let HoleTap::Tapped { modeled, .. } = &mut h.tap {
                    *modeled = false;
                }
            }
            FeatureKind::Thread(t) => t.modeled = false,
            _ => {}
        }
    }
    flat.recompute_features(cancel);
    if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
        return Err(FeatureError::Cancelled);
    }
    let ok = |d: &Document| -> Vec<bool> {
        let all = d.features[..until].iter();
        all.map(|f| f.status == FeatureStatus::Ok).collect()
    };
    Ok((ok(doc) == ok(&flat)).then_some(flat))
}

/// Die Fläche der glatten Wand in `flat`, auf der die Gewindefläche mit dem Prüfpunkt `hint` saß.
pub(super) fn wall_under(flat: &Solid, r: &FaceRef) -> Option<Id<Face>> {
    let walls = flat.faces.iter().filter_map(|(id, f)| {
        let wall = Cylinder::of(f)?;
        let from = r.hint - wall.frame.origin;
        let along = from.dot(wall.frame.z);
        let (lo, hi) = depth_range(flat, std::iter::once(f), wall.frame.origin, wall.frame.z)?;
        let across: DVec3 = from - wall.frame.z * along;
        let off = (across.length() - wall.radius).abs();
        // Kein Gang ist so tief wie ein Viertel des Radius.
        let on = along > lo - 1e-3 && along < hi + 1e-3 && off < wall.radius / 4.0;
        on.then_some((off, id))
    });
    walls.min_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, id)| id)
}

/// Das Gewinde des Schritts `step` am Original.
pub(super) fn thread_play(doc: &Document, step: FeatureId) -> Result<Option<Play>, FeatureError> {
    let kernel = &doc.kernel;
    let source = match doc.feature(step).map(|f| &f.kind) {
        Some(FeatureKind::Hole(h)) => ThreadSource::of_hole(doc, kernel, step, h)?,
        Some(FeatureKind::Thread(t)) => Some(ThreadSource::of_step(doc, kernel, t)?),
        _ => None,
    };
    Ok(source.map(|source| Play {
        step,
        changed: Vec::new(),
        action: Action::Thread {
            source: Arc::new(source),
            moves: vec![Vec::new()],
        },
    }))
}

/// Dreht „Optimiert“ beim Spiegeln die Gangrichtung um?
pub(super) fn turns_hand(moves: &[super::features::Move]) -> bool {
    let flips = moves
        .iter()
        .filter(|m| m.compute == Compute::Optimized && m.matrix.determinant() < 0.0);
    flips.count() % 2 == 1
}
