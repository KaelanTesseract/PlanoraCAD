//! Die Kinder eines Benutzerkoordinatensystems (O, X, Y, Z, XY, XZ, YZ) als Eingaben der Fenster
//! und Skizzen (TP 7 E3): ihr Anzeigetext, wann ein Kind wählbar ist und was ein Klick auf seine
//! Zeile im Baum füllt.

use crate::msg::Msg;
use crate::plane_dialog::{PlaneClick, is_later};
use crate::sketch_kinds::ToolKind;
use crate::sketch_state::ProjectFilter;
use crate::spun_profile_dialog::SpunField;
use crate::state::{AppState, AxisPick, IncludePick, PointPick, ProjectTarget};
use crate::surface_project_dialog::{Field, SurfaceDialog, deliver, feature_name};
use planora_feature::planes::{AxisRef, PointRef, StdAxis};
use planora_feature::{FeatureId, PlaneId, UcsPart};
use planora_i18n::tr;
use planora_render::Pick;

/// Steht in [`Pick::UcsPart`] für das Weltsystem: sein Punkt und seine Achsen (Ordner „Ursprung“)
/// werden gezeigt, gewählt und in Felder übernommen wie die Kinder eines BKS. Kein Feature trägt
/// diese Kennung (sie zählen ab 1), und kein Bezug speichert sie: [`axis_ref`], [`point_ref`] und
/// [`include_pick`] übersetzen sie. Seine Ebenen bleiben [`Pick::OriginPlane`].
pub const ORIGIN: FeatureId = FeatureId(0);

/// Achse `a` des BKS `id` oder des Ursprungs als Bezug.
pub(crate) fn axis_ref(id: FeatureId, a: StdAxis) -> AxisRef {
    if id == ORIGIN {
        AxisRef::Standard(a)
    } else {
        AxisRef::Ucs(id, a)
    }
}

/// Punkt des BKS `id` oder des Ursprungs als Bezug.
pub(crate) fn point_ref(id: FeatureId) -> PointRef {
    if id == ORIGIN {
        PointRef::Origin
    } else {
        PointRef::Ucs(id)
    }
}

/// Achse oder Punkt als Ziel von „Projizieren“; `None` für eine Ebene.
pub(crate) fn project_target(id: FeatureId, part: UcsPart) -> Option<ProjectTarget> {
    Some(match part {
        UcsPart::Origin if id == ORIGIN => ProjectTarget::Point(PointPick::Origin),
        UcsPart::Origin => ProjectTarget::Point(PointPick::Ucs(id)),
        UcsPart::Axis(a) if id == ORIGIN => ProjectTarget::Axis(AxisPick::Origin(a)),
        UcsPart::Axis(a) => ProjectTarget::Axis(AxisPick::Ucs(id, a)),
        UcsPart::Plane(_) => return None,
    })
}

/// Text eines Kinds in Feldern und Eigenschaften: Name des BKS und Name des Kinds („BKS 1, XY“).
pub fn part_label(state: &AppState, id: FeatureId, part: UcsPart) -> String {
    label(feature_name(state, id), part)
}

/// Wie [`part_label`] mit dem schon bekannten Namen des BKS.
pub(crate) fn label(ucs: String, part: UcsPart) -> String {
    tr!(
        "ucs-value-part",
        name = ucs,
        part = crate::browser::ucs_part_name(part)
    )
}

/// Ist das BKS `id` berechnet? Nur dann haben seine Kinder eine Lage; ohne Fehler, nicht
/// unterdrückt und nicht hinter dem Marker der Verlaufsleiste.
pub(crate) fn check(state: &AppState, id: FeatureId) -> Result<(), Msg> {
    if id == ORIGIN || state.document.is_active(id) && state.document.ucs_frame(id).is_some() {
        Ok(())
    } else {
        Err(crate::msg!("ucs-part-failed"))
    }
}

/// Wie [`check`]; beim Bearbeiten von `editing` muss das BKS außerdem davor stehen.
pub(crate) fn check_before(
    state: &AppState,
    id: FeatureId,
    editing: Option<FeatureId>,
) -> Result<(), Msg> {
    if id != ORIGIN && is_later(state, editing, id) {
        return Err(crate::msg!("ucs-part-later"));
    }
    check(state, id)
}

/// Prüft einen Klick für das Bearbeiten von `editing`: Trifft er ein Kind, gilt
/// [`check_before`]; alles andere geht durch.
pub(crate) fn check_click(
    state: &AppState,
    click: PlaneClick,
    editing: Option<FeatureId>,
) -> Result<(), Msg> {
    match click {
        PlaneClick::View(Pick::UcsPart(id, _)) => check_before(state, id, editing),
        _ => Ok(()),
    }
}

/// Das Kind als Klick in der offenen Skizze.
pub(crate) fn include_pick(id: FeatureId, part: UcsPart) -> IncludePick {
    match part {
        UcsPart::Origin if id == ORIGIN => IncludePick::Origin,
        UcsPart::Axis(a) if id == ORIGIN => IncludePick::Axis(a),
        UcsPart::Origin => IncludePick::UcsOrigin(id),
        UcsPart::Axis(a) => IncludePick::UcsAxis(id, a),
        UcsPart::Plane(p) => IncludePick::Plane(PlaneId::Ucs(id, p)),
    }
}

/// Ein Klick auf die Zeile des Kinds im Baum: füllt das Feld, das gerade auf einen Klick wartet
/// und ein solches Kind nimmt (Wahlmodus der Skizzenebene, Fenster, Dialog oder Werkzeug der
/// offenen Skizze). `false`, wenn keines wartet; dann wählt der Klick das Kind.
pub(crate) fn fill_from_tree(state: &mut AppState, id: FeatureId, part: UcsPart) -> bool {
    let pick = Pick::UcsPart(id, part);
    let is_plane = matches!(part, UcsPart::Plane(_));
    if state.pending_pick.is_some() && is_plane {
        state.pick_sketch_plane(PlaneClick::View(pick));
        return true;
    }
    if crate::pull_pick::picking_direction(state) && part != UcsPart::Origin {
        // Wie der Klick in der Ansicht: Ein Kind ohne Lage wird mit Meldung abgelehnt.
        let found = crate::pull_pick::direction_from_pick(state, pick);
        if let Some(p) = state.pull_pick.as_mut() {
            p.rejected = found.is_none();
            if found.is_some() {
                p.clicked = found;
            }
        }
        return true;
    }
    if let Some(p) = state.plane_pick.as_mut() {
        let takes = match part {
            UcsPart::Origin => p.filter.points,
            UcsPart::Axis(_) => p.filter.axes,
            UcsPart::Plane(_) => p.filter.planes,
        };
        if takes {
            p.clicked = Some(PlaneClick::View(pick));
        }
        return takes;
    }
    fill_sketch_field(state, id, part)
}

/// [`fill_from_tree`] in der offenen Skizze: „Neu verknüpfen“ einer eingezogenen 3D-Geometrie,
/// das aktive Feld des Dialogs, sonst „3D-Geometrie einbeziehen“.
fn fill_sketch_field(state: &mut AppState, id: FeatureId, part: UcsPart) -> bool {
    let pick = include_pick(id, part);
    let Some(se) = state.sketch_session.as_ref() else {
        return false;
    };
    if let Some(relink) = se.relink.as_ref() {
        let takes = crate::state::relink_picks_like_include(&relink.family);
        if takes {
            // Fehler stehen in der Meldung der Sitzung.
            let _ = state.relink_include_pick(pick);
        }
        return takes;
    }
    let takes = match (state.surface_dialog.as_ref(), part) {
        (Some(SurfaceDialog::Project(d)), UcsPart::Plane(_)) => {
            matches!(d.focus, Field::Faces | Field::Direction)
        }
        (Some(SurfaceDialog::Project(d)), UcsPart::Origin | UcsPart::Axis(_)) => {
            d.focus == Field::Curves
        }
        (Some(SurfaceDialog::Intersection(d)), UcsPart::Plane(_)) => d.focus == Field::Targets,
        (Some(SurfaceDialog::Spun(d)), UcsPart::Axis(_)) => d.focus == SpunField::Axis,
        _ => false,
    };
    if takes {
        deliver(state, pick);
        return true;
    }
    // „Projizieren“ (Filter „Objekte“) nimmt Punkt und Achsen auch aus dem Baum.
    let project = state.surface_dialog.is_none()
        && se.kind_of(se.tool) == Some(ToolKind::Project)
        && se.project.filter == ProjectFilter::Entities;
    if let (true, Some(target)) = (project, project_target(id, part)) {
        let link = se.project.link;
        let _ = state.project_into_sketch(target, link);
        return true;
    }
    let include =
        state.surface_dialog.is_none() && se.kind_of(se.tool) == Some(ToolKind::Include3d);
    if include {
        let _ = state.include_into_sketch(pick);
    }
    include
}
