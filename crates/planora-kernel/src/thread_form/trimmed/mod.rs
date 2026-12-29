//! Gewinde an einer Wand mit Querlöchern, Nuten oder Abflachungen: Die Gänge werden an den
//! Aussparungen durchgeschnitten.
//!
//! Läge die Spitze des Gewindekörpers beim Schnitt auf der Wand, berührten sich beide Flächen nur.
//! Die Wand rückt deshalb vorher ein Stück vom Material weg, die Aussparungen wachsen mit. Danach
//! schneidet der Gewindekörper Spitze, Flanken und Grund in einem Zug. Steht die Wand schon weit
//! genug über der Spitze, entfällt das Wegrücken ([`insert_direct`]); nur so gehen gerundete Kanten
//! an der Wand.
//!
//! 1. Das Stück mit der Wand vom übrigen Körper trennen, sodass die Wand an beiden Enden an einer
//!    freien Ebene aufhört. Fasen, Köpfe und Bohrgründe liegen dann im übrigen Körper und bleiben,
//!    wie sie sind; ebenso der glatte Rest, wenn dort Material vorsteht.
//! 2. Die Wand wegrücken und mit dem Gewindekörper schneiden. Er umfasst auch die glatten Reste und
//!    steht an beiden Enden über, damit keine Ebene am Rand seiner Freiformflächen liegt. Im Loch
//!    ist er ein Ring: Ein Zapfen oder Stift darin bleibt stehen.
//! 3. Beide Stücke wieder vereinigen. Sie berühren sich nur in Ebenen, innen dazu auf einem
//!    Zylinder neben dem Ende.
//!
//! Material, das vor der Wand im Weg des Rings steht, ginge verloren. [`Trimmer::obstacles`] sucht
//! es vor dem Schnitt; im Bereich des Gewindes ist es ein Fehler.
//!
//! Alle Flächen tragen dabei vorläufige Marken; am Ende bekommt jede ihre eigene zurück.

mod parts;
mod trimmer;
mod wall;

pub(super) use parts::{
    mark, origin, own_index, prism, provisional, raise_cones, rejoined, same_plane, source,
    without_split_edges,
};
pub(super) use trimmer::{CLEARANCE, MARGIN, SEAM_ANGLE, Trimmer};
pub(super) use wall::{CutWall, face_heights, points};
pub use wall::{WholeWall, whole_wall};

use crate::boolean::BooleanError;
use crate::face_ops::FaceOpError;
use crate::face_ops::detail::Details;
use crate::ids::Id;
use crate::thread_form::build::{FLANK_ROLES, check_length};
use crate::thread_form::direct::insert_direct;
use crate::thread_form::{ThreadCut, ThreadForm, ThreadFormError};
use crate::topology::{Face, Solid, edge_uses};
use planora_i18n::tr;
use planora_math::Tolerance;
use std::sync::atomic::AtomicBool;

/// So weit (Anteil des Radius) rückt die Wand vom Material weg. Scheitert der Schnitt, etwa weil sich
/// zwei Aussparungen dort ungünstig treffen, folgen die weiteren Werte.
const RAISES: [f64; 3] = [0.05, 0.02, 0.08];
/// Ab diesem Abstand (Anteil des Radius) zwischen Wand und Spitze ist kein Wegrücken nötig.
const CLEAR_SURPLUS: f64 = 0.001;

/// Bis zu diesem Überstand (in Steigungen) schneidet [`insert_direct`] eine Wand mit gerundeten Kanten.
/// Die Rundungen bleiben dabei auf dem alten Maß; bei großem Überstand verschwänden sie still.
/// Auf Nennmaß stehen die Gewinde der Bibliothek bis zu 0,103 Steigungen ab.
const MAX_ROUNDED_SURPLUS: f64 = 0.105;
/// Vorläufige Marken: Fläche des Körpers mit ihrer Nummer, Schnittfläche beim Trennen.
pub(super) const OWN: u64 = u64::MAX;
pub(super) const CUT: u64 = u64::MAX - 1;
/// Neue Spitze und glatter Rest, mit der Nummer des Wandstücks.
pub(super) const CREST: u64 = u64::MAX - 2;

/// Gewinde an der Wand, zu der `face` gehört; sonst wie [`insert_thread`](crate::thread_form::insert_thread).
pub(super) fn insert_trimmed(
    solid: &Solid,
    face: Id<Face>,
    cut: &ThreadCut,
    tol: &Tolerance,
    cancel: Option<&AtomicBool>,
) -> Result<Solid, ThreadFormError> {
    let wall = CutWall::new(solid, face, tol).ok_or(ThreadFormError::Wall)?;
    let surplus = cut.form.surplus(wall.radius, wall.inward, tol)?;
    let on_size = surplus <= tol.linear;
    let (span, reaches) = cut.on_wall([wall.low, wall.high], tol)?;
    let form = ThreadForm {
        crest: if on_size { wall.radius } else { cut.form.crest },
        ..cut.form
    };
    check_length(&form, span)?;
    if meets_turns(&wall, &form, span, tol) {
        return Err(trim(tr!("kernel-thread-into-bore")));
    }
    let never = AtomicBool::new(false);
    let trimmer = Trimmer {
        wall: &wall,
        form,
        span,
        reaches,
        range: [wall.low, wall.high],
        flush: [false; 2],
        crest_ahead: false,
        anchor: wall.low,
        tol,
        cancel: cancel.unwrap_or(&never),
    };
    // Beim Wegrücken wie beim Aufmaß müssten solche Nachbarn mitwandern.
    let details = Details::find(solid, tol);
    let smooth = wall.smooth_sides(&details, tol);
    let in_thread = |[a, b]: &[f64; 2]| *a < span[1] - tol.linear && *b > span[0] + tol.linear;
    if smooth.iter().any(in_thread) {
        return Err(ThreadFormError::Smooth);
    }
    if on_size {
        return trimmer.run(&RAISES);
    }
    // Wie Fusion erst die Wand auf Maß bringen; was an ihr ansetzt, wandert mit.
    let sized = resized(solid, face, cut, tol, cancel)
        .and_then(|(sized, face, cut)| insert_trimmed(&sized, face, &cut, tol, cancel));
    // [`insert_direct`] ließe die glatten Nachbarn auf dem alten Maß stehen.
    let clear = surplus >= CLEAR_SURPLUS * wall.radius && smooth.is_empty();
    match sized {
        // Der Schnitt nimmt auch den Überstand weg.
        Err(ThreadFormError::Trim(reason)) if clear => {
            let is_far = surplus > MAX_ROUNDED_SURPLUS * cut.form.pitch;
            if is_far && wall.has_rounded_edge(&details, tol) {
                return Err(trim(tr!("kernel-thread-edge-too-far")));
            }
            match insert_direct(solid, face, cut, tol, trimmer.cancel) {
                // Ohne Text kommt der Weg für diesen Körper nicht in Frage; sonst ist es der Schnitt
                // selbst, an dem das Gewinde scheitert, und nicht das Versetzen davor.
                Err(ThreadFormError::Trim(why)) if why.is_empty() => {
                    Err(ThreadFormError::Trim(reason))
                }
                direct => direct,
            }
        }
        sized => sized,
    }
}

/// Stößt die Wand im Bereich `span` an Gänge eines anderen Gewindes, das quer zu ihr liegt? Die Nut
/// müsste deren Flanken schneiden; das gelingt dem Kernel nicht. Eigene frühere Gänge an derselben
/// Achse reichen höchstens bis zum Grund der Nut.
fn meets_turns(wall: &CutWall, form: &ThreadForm, span: [f64; 2], tol: &Tolerance) -> bool {
    let solid = wall.solid;
    let deep = form.crest.max(form.root).max(wall.radius) + 10.0 * tol.linear;
    let local = |p| wall.frame.to_local(p);
    let across = |face: &Face| {
        let tag = face.tag.as_ref().map(|t| t.role.as_str());
        let edges = std::iter::once(&face.outer).chain(&face.inner);
        tag.is_some_and(|t| FLANK_ROLES.iter().any(|r| t.starts_with(r)))
            && edges.flat_map(|l| &l.half_edges).any(|h| {
                local(solid.vertices[solid.edges[h.edge].start].point)
                    .truncate()
                    .length()
                    > deep
            })
    };
    solid
        .edges
        .iter()
        .zip(edge_uses(solid))
        .any(|((_, e), used)| {
            let [a, b] = used[..] else { return false };
            let other = match [a.0, b.0].map(|f| wall.pieces.contains(&f)) {
                [true, false] => b.0,
                [false, true] => a.0,
                _ => return false,
            };
            across(&solid.faces[other])
                && points(e, 8).into_iter().any(|p| {
                    let z = local(p).z;
                    z > span[0] && z < span[1]
                })
        })
}

/// Bringt die Wand, zu der `face` gehört, auf den Radius der Spitze; Fasen wandern mit. Gibt auch das
/// Stück zurück, das aus `face` wurde, und das Gewinde, gezählt ab dem neuen unteren Ende.
///
/// An einem Kegel oder einer schrägen Fläche verschiebt sich dabei das Ende der Wand. Ein erreichtes
/// Ende bleibt erreicht, jedes andere behält seine Höhe im Körper.
pub(super) fn resized(
    solid: &Solid,
    face: Id<Face>,
    cut: &ThreadCut,
    tol: &Tolerance,
    cancel: Option<&AtomicBool>,
) -> Result<(Solid, Id<Face>, ThreadCut), ThreadFormError> {
    resized_with(solid, face, cut, tol, |wall, marked, distance| {
        wall.moved(marked, distance, false, tol, cancel)
    })
}

/// [`resized`] mit eigenem Weg: `size` versetzt die Wand im markierten Körper um den Abstand.
pub(super) fn resized_with(
    solid: &Solid,
    face: Id<Face>,
    cut: &ThreadCut,
    tol: &Tolerance,
    size: impl FnOnce(&CutWall<'_>, &Solid, f64) -> Result<Solid, ThreadFormError>,
) -> Result<(Solid, Id<Face>, ThreadCut), ThreadFormError> {
    let crest = cut.form.crest;
    let wall = CutWall::new(solid, face, tol).ok_or(ThreadFormError::Wall)?;
    let mut marked = solid.clone();
    mark(&mut marked, |i, _| Some(provisional(OWN, i)));
    let mut sized = size(&wall, &marked, -(wall.radius - crest).abs())?;
    let new = sized
        .faces
        .iter()
        .find(|(_, f)| own_index(f) == Some(face.index()))
        .map(|(id, _)| id)
        .ok_or_else(|| trim(tr!("kernel-thread-cutout-lost")))?;
    for id in sized.faces.iter().map(|(id, _)| id).collect::<Vec<_>>() {
        let face = &mut sized.faces[id];
        face.tag = own_index(face).and_then(|i| solid.faces[solid.faces.nth(i)].tag.clone());
    }
    let (span, reaches) = cut.on_wall([wall.low, wall.high], tol)?;
    let after = CutWall::new(&sized, new, tol).ok_or(ThreadFormError::Wall)?;
    let length = after.high - after.low;
    let above_low = |z: f64| {
        let z = after.frame.to_local(wall.frame.point(0.0, 0.0, z)).z - after.low;
        z.clamp(0.0, length)
    };
    let cut = ThreadCut {
        start: if reaches[0] { 0.0 } else { above_low(span[0]) },
        end: if reaches[1] {
            length
        } else {
            above_low(span[1])
        },
        ..*cut
    };
    Ok((sized, new, cut))
}

pub(super) fn trim(reason: impl ToString) -> ThreadFormError {
    ThreadFormError::Trim(reason.to_string())
}

/// Ein Abbruch bleibt ein Abbruch.
pub(super) fn from_boolean(e: BooleanError) -> ThreadFormError {
    match e {
        BooleanError::Cancelled => ThreadFormError::Cancelled,
        e => trim(e),
    }
}

fn from_face_op(e: FaceOpError) -> ThreadFormError {
    match e {
        FaceOpError::Cancelled => ThreadFormError::Cancelled,
        e => trim(e),
    }
}
