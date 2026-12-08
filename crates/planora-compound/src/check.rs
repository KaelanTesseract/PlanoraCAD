//! Aufbauprüfung: Regeln der Anleitung, die ohne Geometrie prüfbar sind.

use crate::types::*;

const MIN_SIZE: f64 = 1e-6;

fn key_ok(key: &str) -> bool {
    let n = key.chars().count();
    (1..=MAX_KEY_CHARS).contains(&n)
        && key
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
}

fn grid_ok(count1: u32, count2: u32, step1: f64, step2: f64) -> bool {
    count1 >= 1
        && count2 >= 1
        && step1.is_finite()
        && step2.is_finite()
        && step1 > MIN_SIZE
        && step2 > MIN_SIZE
}

/// Prüft Reihenfolge: leer, Zahl der Schritte, je Schritt Schlüssel, Doppelte, Verknüpfung
/// und Zahlen, zuletzt die Kopien insgesamt. Schrittnummern zählen ab 1.
pub fn check_structure(r: &CompoundRecipe) -> Result<(), CompoundError> {
    if r.steps.is_empty() {
        return Err(CompoundError::new(0, "", ErrorKind::Empty));
    }
    if r.steps.len() > MAX_STEPS {
        return Err(CompoundError::new(0, "", ErrorKind::TooManySteps));
    }
    let mut seen = std::collections::HashSet::new();
    let mut copies = 0usize;
    for (i, step) in r.steps.iter().enumerate() {
        let n = i + 1;
        let key = match step {
            Step::Shape(s) => &s.key,
            Step::Fillet(b) | Step::Chamfer(b) => &b.key,
        };
        let err = |kind| Err(CompoundError::new(n, key, kind));
        if !key_ok(key) {
            return err(ErrorKind::BadKey);
        }
        if !seen.insert(key.as_str()) {
            return err(ErrorKind::DuplicateKey);
        }
        match step {
            Step::Shape(s) => {
                match (i, s.op) {
                    (0, StepOp::New) => {}
                    (0, _) => return err(ErrorKind::FirstNotNew),
                    (_, StepOp::New) => return err(ErrorKind::LaterNew),
                    _ => {}
                }
                match &s.shape {
                    Shape::Extrude {
                        depth, taper_deg, ..
                    } => {
                        if !(depth.is_finite() && *depth > MIN_SIZE) {
                            return err(ErrorKind::BadDepth(*depth));
                        }
                        if !(taper_deg.is_finite() && taper_deg.abs() < MAX_TAPER_DEG) {
                            return err(ErrorKind::BadTaper(*taper_deg));
                        }
                    }
                    Shape::Revolve { .. } => {}
                }
                match &s.copies {
                    Copies::Once => copies = copies.saturating_add(1),
                    Copies::Grid {
                        count1,
                        count2,
                        step1,
                        step2,
                    } => {
                        if !grid_ok(*count1, *count2, *step1, *step2) {
                            return err(ErrorKind::BadGrid);
                        }
                        let total = (*count1 as usize).saturating_mul(*count2 as usize);
                        copies = copies.saturating_add(total);
                    }
                    Copies::At(list) => {
                        if list.is_empty() || !list.iter().all(|p| p.is_finite()) {
                            return err(ErrorKind::BadGrid);
                        }
                        copies = copies.saturating_add(list.len());
                    }
                }
            }
            Step::Fillet(b) | Step::Chamfer(b) => {
                if i == 0 {
                    return err(ErrorKind::FirstIsBlend);
                }
                if b.edges.len() > MAX_EDGE_PICKS {
                    return err(ErrorKind::TooManyEdgePicks);
                }
                if !(b.size.is_finite() && b.size > MIN_SIZE) {
                    return err(ErrorKind::BadSize(b.size));
                }
            }
        }
    }
    if copies > MAX_COPIES {
        return Err(CompoundError::new(0, "", ErrorKind::TooManyCopies));
    }
    Ok(())
}
