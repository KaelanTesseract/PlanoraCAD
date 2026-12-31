//! Körper teilen (Teilprojekt 13, Etappe 3).

use super::cutter::{Cutter, clear_marks, cut_tag, reach_past};
use super::error::FaceOpError;
use super::free_split::{lengthened, split_by_sheet, too_short};
use crate::BoolOp;
use crate::boolean::{BooleanError, boolean, boolean_cancellable, budget};
use crate::lumps::split_lumps;
use crate::topology::Solid;
use planora_math::Tolerance;
use std::sync::atomic::AtomicBool;

/// Die Stücke beider Seiten. Den Platz des alten Körpers behält eines der Innenseite.
#[derive(Clone, Debug)]
pub struct BodySplit {
    pub inside: Vec<Solid>,
    pub outside: Vec<Solid>,
}

/// Teilt `solid` am Werkzeug. `extend` verlängert es bis durch den ganzen Körper; ohne muss es
/// selbst ganz durchgehen ([`FaceOpError::ToolTooShort`]). Bleibt eine Seite leer, trifft das
/// Werkzeug nicht ([`FaceOpError::NoIntersection`]).
pub fn split_body(
    solid: &Solid,
    cutter: &Cutter<'_>,
    extend: bool,
    tol: &Tolerance,
    cancel: Option<&AtomicBool>,
) -> Result<BodySplit, FaceOpError> {
    if let Some(sheet) = cutter.free_face() {
        let _scope = budget::Scope::start(None, cancel);
        let cap = cut_tag();
        if extend && let Some(long) = lengthened(&sheet, reach_past(solid, &sheet, tol)) {
            match split_by_sheet(solid, &long, &cap, tol) {
                Err(FaceOpError::ToolTooShort) => {}
                other => return other,
            }
        }
        return match split_by_sheet(solid, &sheet, &cap, tol) {
            Err(FaceOpError::ToolTooShort) if extend => Err(too_short()),
            other => other,
        };
    }
    let tool = cutter.fill(solid, tol)?;
    let side = |op: BoolOp| -> Result<Vec<Solid>, FaceOpError> {
        let r = match cancel {
            Some(c) => boolean_cancellable(solid, &tool.solid, op, tol, c),
            None => boolean(solid, &tool.solid, op, tol),
        };
        match r {
            Ok(s) => Ok(split_lumps(&s, tol)),
            Err(BooleanError::EmptyResult) => Err(FaceOpError::NoIntersection),
            Err(e) => Err(e.into()),
        }
    };
    let mut inside = side(BoolOp::Intersection)?;
    let mut outside = side(BoolOp::Difference)?;
    if !extend && !inside.iter().all(|s| tool.reaches(s, tol)) {
        return Err(FaceOpError::ToolTooShort);
    }
    inside.iter_mut().chain(&mut outside).for_each(clear_marks);
    Ok(BodySplit { inside, outside })
}
