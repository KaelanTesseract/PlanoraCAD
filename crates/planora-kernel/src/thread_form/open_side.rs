//! Gewinde an einer Wand, neben der die Nut seitlich im Freien liegt: Langloch, gebogenes Langloch,
//! großer Bogen eines Ovals.
//!
//! Neben dem Ende der Wand läuft die Nut noch ein Stück in die glatt anschließenden Nachbarn und
//! dort aus ihnen heraus (Fusion, gemessen am Langloch, T-C5). Diese Nachbarn berühren den Zylinder
//! der Spitze nur. Ein Gewindekörper mit der Spitze genau auf der Wand träfe sie also tangential, und
//! das lässt sich nicht schneiden. Darum steht seine Spitze hier vor der Wand im Freien, mit denselben
//! Flanken: Dann treffen Flanken und Grund alle Flächen in einem klaren Winkel. Die Wand selbst bleibt
//! als Spitze stehen.

use super::build::check_length;
use super::trimmed::{CutWall, Trimmer, resized_with, trim};
use super::under::outline_moved;
use super::{ThreadCut, ThreadForm, ThreadFormError};
use crate::ids::Id;
use crate::topology::{Face, Solid};
use planora_math::Tolerance;
use std::sync::atomic::AtomicBool;

/// So weit (in Steigungen) steht die Spitze des Gewindekörpers vor der Wand. Der Zahn wird dabei
/// schmaler: Bei 60° Flankenwinkel und einer Spitze von einer achtel Steigung bleibt noch die Hälfte.
const AHEAD: f64 = 0.05;

/// Gewinde an der Wand, zu der `face` gehört. Was glatt an sie anschließt, wandert beim Aufmaß mit.
pub(super) fn insert_open(
    solid: &Solid,
    face: Id<Face>,
    cut: &ThreadCut,
    tol: &Tolerance,
    cancel: Option<&AtomicBool>,
) -> Result<Solid, ThreadFormError> {
    let wall = CutWall::new(solid, face, tol).ok_or(ThreadFormError::Wall)?;
    let sized;
    let (solid, face, cut) = if cut.form.surplus(wall.radius, wall.inward, tol)? > tol.linear {
        let (body, face, cut) = resized_with(solid, face, cut, tol, |wall, marked, distance| {
            outline_moved(wall, marked, distance, tol, cancel)
        })?;
        sized = body;
        (&sized, face, cut)
    } else {
        (solid, face, *cut)
    };
    let wall = CutWall::new(solid, face, tol).ok_or(ThreadFormError::Wall)?;
    let (span, reaches) = cut.on_wall([wall.low, wall.high], tol)?;
    check_length(&cut.form, span)?;
    let form = ThreadForm {
        crest: wall.beyond(AHEAD * cut.form.pitch),
        ..cut.form
    };
    form.check().map_err(|_| trim(""))?;
    let never = AtomicBool::new(false);
    Trimmer {
        wall: &wall,
        form,
        span,
        reaches,
        range: [wall.low, wall.high],
        flush: [false; 2],
        crest_ahead: true,
        anchor: wall.low,
        tol,
        cancel: cancel.unwrap_or(&never),
    }
    .run(&[0.0])
}
