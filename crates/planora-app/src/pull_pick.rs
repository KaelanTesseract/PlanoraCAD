//! Wahl der Zugrichtung (Entformung 10g, Task 8): Welches Feld eines Analysefensters mit
//! Richtung (Entformschräge, Zugänglichkeit) bekommt die Klicks aus Ansicht und Browser, und
//! was taugt als Richtung (gerade Kante, ebene, zylindrische oder kegelige Fläche, Ebene,
//! Ursprungsachse, Konstruktionsachse).
//!
//! Die Körperwahl läuft weiter über den Wahlmodus des Fensters
//! ([`crate::inspect_windows::pick_input`]); [`PickField`] schaltet nur, welches Feld die Klicks
//! bekommt.

use crate::plane_dialog::PlaneClick;
use crate::state::{AppState, PickFilter};
use planora_drawing::BodyKey;
use planora_feature::planes::PlaneBase;
use planora_feature::{DirectionRef, EdgeRef, FaceRef, PullDirection, UcsPart, direction_kind_ok};
use planora_i18n::tr;
use planora_render::Pick;

/// Feld, das den nächsten Klick bekommt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PickField {
    Bodies,
    Direction,
}

/// Zustand der Richtungswahl eines offenen Fensters, den Ansicht und Browser sehen.
#[derive(Clone, Debug, PartialEq)]
pub struct PullPick {
    /// Das aktive Feld.
    pub field: PickField,
    /// Die zuletzt angeklickte Richtung, die das Fenster noch nicht abgeholt hat.
    pub clicked: Option<DirectionRef>,
    /// Der letzte Klick taugte nicht als Richtung (Meldung in der Statuszeile).
    pub rejected: bool,
    /// Körper und Richtung der Eingaben für den Pfeil in der Ansicht (das Fenster setzt sie je
    /// Bild; `None` ohne Richtung).
    pub arrow: Option<(Vec<BodyKey>, PullDirection)>,
    /// Zusätzlich der umgekehrte Pfeil (Zugänglichkeit „Beide“).
    pub arrow_both: bool,
    /// Gehört dem Fenster eines Zeitleistenschritts (TP 13 Etappe 3): Klicks der Ansicht holt es
    /// über [`AppState::plane_pick`] ab, hier kommen nur die des Browsers an.
    pub step: bool,
}

impl PullPick {
    /// Wahl für das Feld `field`, noch ohne Klick.
    pub fn new(field: PickField) -> PullPick {
        PullPick {
            field,
            clicked: None,
            rejected: false,
            arrow: None,
            arrow_both: false,
            step: false,
        }
    }
}

/// Was ein Klick in der Ansicht für das Feld `field` treffen kann: Körper wie bei der normalen
/// Auswahl, die Richtung nur Ebenen, Kanten und Flächen (keine Skizzenelemente).
pub fn filter_for(field: PickField) -> PickFilter {
    match field {
        // Körperwahl: keine Achsen (Achsen sind nur in Achsfeldern wählbar).
        PickField::Bodies => PickFilter {
            axes: false,
            points: false,
            ucs: false,
            ucs_axes: false,
            ..PickFilter::SELECT
        },
        PickField::Direction => PickFilter {
            planes: true,
            vertices: false,
            edges: true,
            faces: true,
            sketch_points: false,
            sketch_curves: false,
            axes: true,
            points: false,
            ucs: false,
            ucs_axes: false,
        },
    }
}

/// Wählt gerade jemand eine Richtung (das Feld „Richtung“ eines offenen Fensters ist aktiv)?
pub fn picking_direction(state: &AppState) -> bool {
    state
        .pull_pick
        .as_ref()
        .is_some_and(|p| p.field == PickField::Direction)
}

/// Meldet dem Browser, ob das Richtungsfeld eines Zeitleistenschritts wartet.
pub fn publish_step(state: &mut AppState, picking: bool) {
    let own = state.pull_pick.as_ref().is_some_and(|p| p.step);
    if picking && !own {
        state.pull_pick = Some(PullPick {
            step: true,
            ..PullPick::new(PickField::Direction)
        });
    } else if !picking && own {
        state.pull_pick = None;
    }
}

/// Die im Browser gewählte Richtung für das Fenster eines Zeitleistenschritts.
pub fn take_step_direction(state: &mut AppState) -> Option<DirectionRef> {
    let pick = state.pull_pick.as_mut().filter(|p| p.step)?;
    pick.clicked.take()
}

/// Eingabe der Ansicht beim Wählen einer Richtung (Feld „Richtung“ eines Fensters mit
/// Richtung): Kante, Fläche oder Ebene unter dem Zeiger (auch die Grundebenen, hinter Flächen)
/// wird hervorgehoben, ein Klick setzt die Richtung oder meldet, dass der Treffer nicht taugt.
/// `mode` ist der Wahlmodus des Fensters; seine Körper-Hervorhebung wird dabei gelöscht.
pub fn pick_input(
    response: &egui::Response,
    rect: egui::Rect,
    state: &mut AppState,
    mode: fn(&mut AppState) -> &mut Option<crate::center_of_mass::ComPick>,
) {
    if let Some(p) = mode(state).as_mut() {
        p.hover = None;
    }
    // Wie im Ebenen-Fenster: auch die Grundebenen (hinter Flächen) sind wählbar.
    let hit = response.hover_pos().and_then(|p| {
        let cursor = glam::Vec2::new(p.x - rect.left(), p.y - rect.top());
        let viewport = glam::Vec2::new(rect.width(), rect.height());
        state.plane_click_at(cursor, viewport, filter_for(PickField::Direction))
    });
    crate::viewport::hover_plane_click(state, hit);
    if response.clicked()
        && let Some(h) = hit
    {
        let found = direction_from_click(state, h);
        if let Some(p) = state.pull_pick.as_mut() {
            p.rejected = found.is_none();
            if found.is_some() {
                p.clicked = found;
            }
        }
    }
}

/// Der Richtungsbezug des Treffers `pick`; `None` (mit der Meldung `pull-direction-bad` in der
/// Statuszeile), wenn er nicht als Richtung taugt: gebogene Kante, Kugel-, Torus- oder
/// Freiformfläche, Netzkörper, Skizzenelement, Konstruktionsachse mit Fehler.
pub fn direction_from_pick(state: &mut AppState, pick: Pick) -> Option<DirectionRef> {
    let found = convert(state, pick);
    if found.is_none() {
        state.message = Some(tr!("pull-direction-bad"));
    }
    found
}

/// Der Richtungsbezug eines Klicks in der Ansicht samt Grundebenen ([`AppState::plane_click_at`]);
/// sonst wie [`direction_from_pick`].
pub fn direction_from_click(state: &mut AppState, click: PlaneClick) -> Option<DirectionRef> {
    match click {
        PlaneClick::Standard(p) => Some(DirectionRef::Plane(PlaneBase::Standard(p))),
        PlaneClick::View(pick) => direction_from_pick(state, pick),
    }
}

fn convert(state: &AppState, pick: Pick) -> Option<DirectionRef> {
    let tol = state.kernel.tolerance;
    let solid_of = |body: usize| {
        (!state.is_mesh(body))
            .then(|| state.bodies.get(body).map(|b| &b.solid))
            .flatten()
    };
    match pick {
        Pick::Plane(id) => Some(DirectionRef::Plane(PlaneBase::Plane(id))),
        // Konstruktionsachse: nur eine fehlerfreie hat eine Richtung.
        Pick::Axis(id) => state
            .document
            .axis_line(id)
            .map(|_| DirectionRef::ConstructionAxis(id)),
        // Kind eines BKS: nur ein berechnetes hat eine Lage, der Ursprung keine Richtung.
        Pick::UcsPart(id, part) => {
            crate::ucs_part::check(state, id).ok()?;
            match part {
                UcsPart::Axis(a) if id == crate::ucs_part::ORIGIN => Some(DirectionRef::Axis(a)),
                UcsPart::Axis(a) => Some(DirectionRef::UcsAxis(id, a)),
                UcsPart::Plane(p) => Some(DirectionRef::Plane(PlaneBase::Ucs(id, p))),
                UcsPart::Origin => None,
            }
        }
        Pick::Face(f) => {
            let solid = solid_of(f.body)?;
            if !direction_kind_ok(solid, f.face) {
                return None;
            }
            FaceRef::from_face(solid, f.face, &tol)
                .ok()
                .map(DirectionRef::Face)
        }
        Pick::Edge(e) => {
            let solid = solid_of(e.body)?;
            let straight = solid
                .edges
                .get(e.edge)
                .is_some_and(|edge| matches!(edge.curve, planora_kernel::Curve::Line { .. }));
            if !straight {
                return None;
            }
            EdgeRef::from_edge(solid, e.edge, &tol)
                .ok()
                .map(DirectionRef::Edge)
        }
        Pick::Vertex { .. }
        | Pick::SketchCurve { .. }
        | Pick::SketchPoint { .. }
        | Pick::Point(_)
        | Pick::Ucs(_)
        | Pick::Body(_)
        | Pick::OriginPlane(_)
        | Pick::Canvas(_) => None,
    }
}
