//! „In Fenster suchen“, „In Browser suchen“ und „In Zeitachse suchen“ (TP 8 E3, Spec §8).
//!
//! Alle drei ändern das Dokument nicht und sind kein Rückgängig-Schritt; sie gelten auch in alten
//! Versionen (`Action::selection_tool`). Ziele sind die Auswahl in der Ansicht, sonst die Wahl im
//! Browser oder in der Zeitleiste; aus einem Kontextmenü die Zeile bzw. der Schritt.
//!
//! - **In Fenster suchen** passt das aktive Ansichtsfenster (auch in der Vierfachansicht) auf die
//!   Hülle der Ziele ein, mit derselben Rechnung wie „Einpassen“
//!   ([`planora_render::OrbitCamera::frame_bounds`]), und wählt sie. Ausgeblendete und
//!   wegisolierte Ziele werden eingepasst und bleiben ausgeblendet; nicht auswählbare werden
//!   eingepasst und gewählt wie im Browser.
//! - **In Browser suchen** klappt den Browser zu den Zeilen der Ziele auf und rollt hin; aus der
//!   Ansicht bleibt die Auswahl, aus der Zeitleiste wählt es die Zeilen (wie bisher).
//! - **In Zeitachse suchen** wählt die Schritte: bei Körpern die Kette ihrer Spitze, sonst den
//!   Schritt selbst. Grundebenen haben keinen Schritt.

use crate::construct_object::ConstructKind;
use std::collections::HashSet;

use crate::history_bar;
use crate::keymap::Action;
use crate::nav_tool::LookTarget;
use crate::selection::SelectMode;
use crate::state::AppState;
use planora_feature::planes::{PlaneBase, PlaneDef};
use planora_feature::{BodyRef, FeatureId, FeatureKind, StandardPlane, UcsPart};
use planora_i18n::tr;
use planora_math::{DVec2, DVec3};
use planora_render::Pick;

/// Kleinste Kante der eingepassten Hülle in mm: Ein Punkt, eine winzige Kurve oder eine flache
/// Fläche zoomt nicht ins Unendliche (wie `MIN_SKETCH_VIEW_MM` beim Öffnen einer Skizze).
pub const MIN_FIND_MM: f64 = 10.0;

/// Wohin gesucht wird.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FindIn {
    Browser,
    Window,
    Timeline,
}

impl FindIn {
    /// Die Aktion des Befehlskatalogs.
    pub fn action(self) -> Action {
        match self {
            FindIn::Browser => Action::FindInBrowser,
            FindIn::Window => Action::FindInWindow,
            FindIn::Timeline => Action::FindInTimeline,
        }
    }

    /// Die Suchaktion zu `a`, falls `a` eine ist.
    pub fn of(a: Action) -> Option<FindIn> {
        match a {
            Action::FindInBrowser => Some(FindIn::Browser),
            Action::FindInWindow => Some(FindIn::Window),
            Action::FindInTimeline => Some(FindIn::Timeline),
            _ => None,
        }
    }

    /// Der Name im Menü: derselbe Text wie im Katalog, im Markierungsmenü und in den Einstellungen.
    pub fn label(self) -> String {
        self.action().label()
    }
}

/// Wovon ein Kontextmenü aus sucht.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FindRow {
    /// Körperzeile des Browsers: Spitze und, wenn berechnet, Index in `bodies`.
    Body(FeatureId, Option<usize>),
    /// Zeile einer Skizze, Konstruktionsebene, -achse, eines -punkts oder einer Leinwand.
    Feature(FeatureId),
    /// Grundebene im Ordner „Ursprung“.
    Origin(StandardPlane),
    /// Schritt der Zeitleiste.
    Step(FeatureId),
}

/// Ein Sucheintrag eines Kontextmenüs: wohin, Text und der Grund, falls er gesperrt ist.
#[derive(Clone, Debug, PartialEq)]
pub struct FindEntry {
    pub to: FindIn,
    pub label: String,
    pub blocked: Option<String>,
}

/// Ein Ziel: ein Element der Ansicht oder eine ganze Skizze (Browserzeile, Zeitleistenschritt).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Target {
    Pick(Pick),
    Sketch(FeatureId),
}

// ---- Ziele ------------------------------------------------------------------------------------

/// Die Körper (Indizes in `bodies`), deren Ende in der Zeitleiste `keep` erfüllt.
fn bodies_ending(state: &AppState, keep: impl Fn(BodyRef) -> bool) -> Vec<usize> {
    let ends = state.document.body_ends();
    let bodies = state.bodies.iter().enumerate();
    bodies
        .filter(|(_, b)| keep(ends.end(b.source)))
        .map(|(j, _)| j)
        .collect()
}

/// Die eigenen Körper des Schritts `id` (Indizes in `bodies`) am Ende ihrer Linie; sie können
/// getrennte Wege gehen ([`planora_feature::Document::ends_of_step`]).
fn bodies_of_feature(state: &AppState, id: FeatureId) -> Vec<usize> {
    let of_step: HashSet<BodyRef> = state.document.ends_of_step(id).into_iter().collect();
    bodies_ending(state, |end| of_step.contains(&end))
}

/// Die Ziele eines Features (Browserzeile oder Schritt): eigene Zeilen für sich, Körperschritte
/// die Körper ihrer Kette. Ohne berechneten Körper leer.
fn feature_targets(state: &AppState, id: FeatureId) -> Vec<Target> {
    match state.construct_kind(id) {
        Some(ConstructKind::Plane) => return vec![Target::Pick(Pick::Plane(id))],
        Some(ConstructKind::Axis) => return vec![Target::Pick(Pick::Axis(id))],
        Some(ConstructKind::Point) => return vec![Target::Pick(Pick::Point(id))],
        Some(ConstructKind::Ucs) | None => {}
    }
    match state.document.feature(id).map(|f| &f.kind) {
        None => Vec::new(),
        Some(FeatureKind::Sketch(_)) => vec![Target::Sketch(id)],
        Some(FeatureKind::Canvas(_)) => vec![Target::Pick(Pick::Canvas(id))],
        Some(_) => bodies_of_feature(state, id)
            .into_iter()
            .map(|j| Target::Pick(Pick::Body(j)))
            .collect(),
    }
}

/// Die Ziele einer Zeile oder eines Schritts.
fn row_targets(state: &AppState, row: FindRow) -> Vec<Target> {
    match row {
        FindRow::Body(_, Some(j)) if j < state.bodies.len() => vec![Target::Pick(Pick::Body(j))],
        // Ohne sichtbaren Körper: nur Körper, die hier enden, nicht ihre Nachbarn.
        FindRow::Body(tip, _) => bodies_ending(state, |end| end.feature == tip)
            .into_iter()
            .map(|j| Target::Pick(Pick::Body(j)))
            .collect(),
        FindRow::Feature(id) | FindRow::Step(id) => feature_targets(state, id),
        FindRow::Origin(p) => vec![Target::Pick(Pick::OriginPlane(p))],
    }
}

/// Die Ziele des Befehls ohne Zeile: die Auswahl der Ansicht; ohne sie der gewählte Körper, die
/// gewählten Schritte der Zeitleiste, die gewählten Skizzen oder das gewählte Feature des
/// Browsers.
fn current_targets(state: &AppState) -> Vec<Target> {
    if !state.selection.is_empty() {
        return state
            .selection
            .items()
            .iter()
            .map(|p| Target::Pick(*p))
            .collect();
    }
    if let Some(b) = state.selected_body.filter(|b| *b < state.bodies.len()) {
        return vec![Target::Pick(Pick::Body(b))];
    }
    let steps = history_bar::effective_selection(state);
    if !steps.is_empty() {
        let mut out: Vec<Target> = Vec::new();
        for t in steps.iter().flat_map(|id| feature_targets(state, *id)) {
            if !out.contains(&t) {
                out.push(t);
            }
        }
        return out;
    }
    let sketches = state.browser_sketch_selection();
    if !sketches.is_empty() {
        return sketches.into_iter().map(Target::Sketch).collect();
    }
    state
        .selected_feature
        .map(|id| feature_targets(state, id))
        .unwrap_or_default()
}

/// Das Feature (Browserzeile bzw. Schritt) hinter einem Ziel; Grundebenen haben keins.
fn target_feature(state: &AppState, t: Target) -> Option<FeatureId> {
    let body = |j: usize| state.bodies.get(j).map(|b| b.source.feature);
    match t {
        Target::Sketch(id) => Some(id),
        Target::Pick(p) => match p {
            Pick::Body(j) => body(j),
            Pick::Face(f) => body(f.body),
            Pick::Edge(e) => body(e.body),
            Pick::Vertex { body: j, .. } => body(j),
            // Der Schritt einer Kopie ist ihre Anordnung.
            Pick::Plane(id) | Pick::Axis(id) | Pick::Point(id) | Pick::Canvas(id) => {
                Some(id.owner())
            }
            // Ein Kind eines BKS hat keinen eigenen Schritt: Es gilt das BKS.
            Pick::Ucs(id) | Pick::UcsPart(id, _) => Some(id),
            Pick::SketchCurve { sketch, .. } | Pick::SketchPoint { sketch, .. } => Some(sketch),
            Pick::OriginPlane(_) => None,
        },
    }
}

/// Der Körper (Index in `bodies`), zu dem das Ziel gehört.
fn target_body(t: Target) -> Option<usize> {
    match t {
        Target::Pick(p) => crate::state::pick_body_of(p),
        Target::Sketch(_) => None,
    }
}

/// Alle Schritte, die den Körper `j` bilden, bis zu seinem Ende in der Zeitleiste.
fn body_steps(state: &AppState, j: usize) -> Vec<FeatureId> {
    let doc = &state.document;
    let Some(b) = state.bodies.get(j) else {
        return Vec::new();
    };
    doc.body_chain(doc.body_ends().end(b.source))
}

/// Die Schritte der Zeitleiste zu den Zielen: bei Körpern die Kette ihrer Spitze (wie die
/// Körperzeile im Browser), sonst der Schritt selbst.
fn timeline_steps(state: &AppState, targets: &[Target]) -> Vec<FeatureId> {
    let mut steps = Vec::new();
    for t in targets {
        let Some(id) = target_feature(state, *t) else {
            continue;
        };
        if own_row(t) {
            steps.push(id);
        } else if let Some(j) = target_body(*t) {
            steps.extend(body_steps(state, j));
        } else if let Some(tip) = history_bar::browser_row_of(state, id) {
            steps.extend(state.document.chain(tip));
        }
    }
    steps
}

/// Ist das Ziel selbst ein Schritt (Skizze, Konstruktionsgeometrie, Leinwand, Skizzenelement)?
/// Sonst gilt die Kette der Körperspitze.
fn own_row(t: &Target) -> bool {
    matches!(t, Target::Sketch(_))
        || matches!(
            t,
            Target::Pick(
                Pick::Plane(_)
                    | Pick::Axis(_)
                    | Pick::Point(_)
                    | Pick::Ucs(_)
                    | Pick::UcsPart(..)
                    | Pick::Canvas(_)
                    | Pick::SketchCurve { .. }
                    | Pick::SketchPoint { .. }
            )
        )
}

/// Hat das Ziel mindestens einen Schritt in [`timeline_steps`]? Gleichwertig zu „die Schritte
/// sind nicht leer“, aber ohne Ketten: `browser_row_of` liefert für jedes vorhandene Feature eine
/// Zeile, und deren Kette enthält immer die Zeile selbst. Die Sperre fragt das je Bild für alle
/// gewählten Ziele; die Ketten kosteten bei 1000 Körpern rund 10 s (Messtest
/// `bedienung_timing`).
fn has_timeline_step(state: &AppState, t: &Target) -> bool {
    target_feature(state, *t).is_some_and(|id| own_row(t) || state.document.feature(id).is_some())
}

// ---- Hülle ------------------------------------------------------------------------------------

/// Die Punkte (Welt, mm), auf die das Ziel `t` eingepasst wird; leer, wenn es nichts zu zeigen
/// gibt (nicht berechnet). Ebenen zählen mit ihrem Rechteck in Standardgröße (eine unendliche
/// Ebene hat keine Hülle, „Erweitert“ hinge von der Kamera ab).
fn target_points(state: &AppState, t: Target) -> Vec<DVec3> {
    let corners = |(lo, hi): (DVec3, DVec3)| -> Vec<DVec3> {
        (0..8)
            .map(|i| {
                DVec3::new(
                    if i & 1 == 0 { lo.x } else { hi.x },
                    if i & 2 == 0 { lo.y } else { hi.y },
                    if i & 4 == 0 { lo.z } else { hi.z },
                )
            })
            .collect()
    };
    let body = |j: usize| state.bodies.get(j);
    let pts = match t {
        Target::Sketch(id) => state
            .look_frame_and_points(LookTarget::Sketch(id))
            .map(|(_, v)| v.into_iter().map(|p| p.as_dvec3()).collect())
            .unwrap_or_default(),
        Target::Pick(p) => match p {
            Pick::Body(j) => body(j).map(|b| corners(b.bounds)).unwrap_or_default(),
            Pick::Face(f) => body(f.body)
                .and_then(|b| planora_feature::plane_rect::mesh_face_points(&b.mesh, f.face))
                .unwrap_or_default(),
            Pick::Edge(e) => body(e.body)
                .and_then(|b| b.mesh.edge_lines.iter().find(|l| l.edge == e.edge))
                .map(|l| l.points.clone())
                .unwrap_or_default(),
            Pick::Vertex {
                body: j, edge, end, ..
            } => body(j)
                .and_then(|b| b.mesh.edge_lines.iter().find(|l| l.edge == edge))
                .and_then(|l| {
                    if end {
                        l.points.last()
                    } else {
                        l.points.first()
                    }
                })
                .map(|p| vec![*p])
                .unwrap_or_default(),
            Pick::Plane(id) => plane_points(state, id),
            Pick::OriginPlane(p) => {
                let def = PlaneDef::Offset {
                    base: PlaneBase::Standard(p),
                    distance: 0.0,
                    to: None,
                };
                state
                    .plane_rect_for(&def, p.frame())
                    .map(|r| r.corners().to_vec())
                    .unwrap_or_default()
            }
            Pick::Axis(id) => state
                .axis_segment(id)
                .map(|(a, b)| vec![a, b])
                .unwrap_or_default(),
            Pick::Point(id) => state
                .document
                .is_active(id)
                .then(|| state.document.point_pos(id))
                .flatten()
                .into_iter()
                .collect(),
            Pick::Canvas(id) => canvas_points(state, id),
            // BKS: der Ursprung wie ein Konstruktionspunkt (das Dreibein hat Bildschirmgröße);
            // seine Kinder wie Punkt, Achse und Ebene.
            Pick::Ucs(id) | Pick::UcsPart(id, UcsPart::Origin) => state
                .document
                .is_active(id)
                .then(|| state.document.ucs_frame(id))
                .flatten()
                .map(|f| vec![f.origin])
                .unwrap_or_default(),
            Pick::UcsPart(id, UcsPart::Axis(axis)) => state
                .document
                .is_active(id)
                .then(|| state.document.ucs_axis(id, axis))
                .flatten()
                .and_then(|a| state.axis_display(&a))
                .map(|(a, b)| vec![a, b])
                .unwrap_or_default(),
            Pick::UcsPart(id, UcsPart::Plane(plane)) => state
                .ucs_plane_rect(id, plane)
                .map(|r| r.corners().to_vec())
                .unwrap_or_default(),
            Pick::SketchCurve { sketch, curve } => state
                .document
                .sketch_of(sketch)
                .and_then(|sk| {
                    let frame = *sk.frame();
                    let line = sk.curve_polyline(curve, 96)?;
                    Some(line.into_iter().map(|q| frame.point_2d(q)).collect())
                })
                .unwrap_or_default(),
            Pick::SketchPoint { sketch, point } => state
                .document
                .sketch_of(sketch)
                .and_then(|sk| {
                    let q: DVec2 = sk.point_xy(point).ok()?;
                    Some(vec![sk.frame().point_2d(q)])
                })
                .unwrap_or_default(),
        },
    };
    pts.into_iter().filter(|p| p.is_finite()).collect()
}

/// Rechteck der Konstruktionsebene `id` in Standardgröße (wie gezeichnet ohne „Erweitert“).
fn plane_points(state: &AppState, id: FeatureId) -> Vec<DVec3> {
    if id.copy_number().is_some() {
        let rect = state.plane_rect(id);
        return rect.map(|r| r.corners().to_vec()).unwrap_or_default();
    }
    let Some(FeatureKind::Plane(pf)) = state.document.feature(id).map(|f| &f.kind) else {
        return Vec::new();
    };
    if !state.document.is_active(id) {
        return Vec::new();
    }
    state
        .document
        .plane_frame(id)
        .and_then(|frame| state.plane_rect_for(&pf.def, frame))
        .map(|r| r.corners().to_vec())
        .unwrap_or_default()
}

/// Die vier Ecken der Leinwand `id` (berechnet), sonst leer.
fn canvas_points(state: &AppState, id: FeatureId) -> Vec<DVec3> {
    let doc = &state.document;
    let Some(FeatureKind::Canvas(c)) = doc.feature(id).map(|f| &f.kind) else {
        return Vec::new();
    };
    let (Some(frame), Some(img)) = (doc.canvas_frame(id), doc.image(c.image)) else {
        return Vec::new();
    };
    c.corners(&frame, img).to_vec()
}

/// Hüllquader der Ziele, mindestens [`MIN_FIND_MM`] in jeder Richtung um seine Mitte; `None`
/// ohne einen endlichen Punkt.
fn targets_box(state: &AppState, targets: &[Target]) -> Option<(DVec3, DVec3)> {
    let mut pts = targets.iter().flat_map(|t| target_points(state, *t));
    let first = pts.next()?;
    let (lo, hi) = pts.fold((first, first), |(lo, hi), p| (lo.min(p), hi.max(p)));
    let c = (lo + hi) * 0.5;
    let half = ((hi - lo) * 0.5).max(DVec3::splat(MIN_FIND_MM * 0.5));
    Some((c - half, c + half))
}

// ---- Sperren ----------------------------------------------------------------------------------

/// Warum die Suche `to` gerade gar nicht geht: nichts in der Zeichnung; „In Fenster suchen“
/// wählt im Modell und ist darum bei offener Skizze gesperrt (wie die Auswahlwerkzeuge).
fn mode_block(state: &AppState, to: FindIn, in_drawing: bool) -> Option<String> {
    match to {
        FindIn::Window => crate::select_tools::block(state, in_drawing),
        FindIn::Browser | FindIn::Timeline => in_drawing.then(|| tr!("catalog-not-in-drawing")),
    }
}

/// Warum die Suche zu den Zielen `targets` nicht geht (`None`: sie geht).
fn targets_block(state: &AppState, to: FindIn, targets: &[Target]) -> Option<String> {
    if targets.is_empty() {
        return Some(tr!("find-nothing-selected"));
    }
    match to {
        FindIn::Window => targets_box(state, targets)
            .is_none()
            .then(|| tr!("find-not-computed")),
        FindIn::Timeline => (!targets.iter().any(|t| has_timeline_step(state, t)))
            .then(|| tr!("find-no-timeline-step")),
        FindIn::Browser => {
            let any = targets.iter().any(|t| {
                target_feature(state, *t).is_some()
                    || matches!(t, Target::Pick(Pick::OriginPlane(_)))
            });
            (!any).then(|| tr!("find-nothing-selected"))
        }
    }
}

/// Geht der Befehl `to` mit der aktuellen Wahl? Für den Befehlskatalog
/// ([`crate::command_catalog::availability`]); `Err` trägt den Grund.
pub fn availability(state: &AppState, to: FindIn, in_drawing: bool) -> Result<(), String> {
    if let Some(why) = mode_block(state, to, in_drawing) {
        return Err(why);
    }
    // In der offenen Skizze sucht „In Browser suchen“ die Skizze selbst.
    if to == FindIn::Browser && state.sketch_session.is_some() {
        return Ok(());
    }
    match targets_block(state, to, &current_targets(state)) {
        Some(why) => Err(why),
        None => Ok(()),
    }
}

// ---- Ausführen --------------------------------------------------------------------------------

impl AppState {
    /// „In Fenster suchen“ (Spec §8): passt das aktive Ansichtsfenster auf die Hülle von `picks`
    /// ein (dieselbe Rechnung wie „Einpassen“, nur für die Ziele) und wählt sie. Ausgeblendete
    /// Ziele bleiben ausgeblendet und werden trotzdem eingepasst. Kein Rückgängig-Schritt. Ohne
    /// eine Hülle (nichts berechnet) bleiben Kamera und Auswahl.
    pub fn find_in_window(&mut self, picks: &[Pick]) {
        let targets: Vec<Target> = picks.iter().map(|p| Target::Pick(*p)).collect();
        find_targets_in_window(self, &targets);
    }
}

/// Einpassen und Wählen der Ziele; `false`, wenn es nichts einzupassen gab.
fn find_targets_in_window(state: &mut AppState, targets: &[Target]) -> bool {
    let Some((lo, hi)) = targets_box(state, targets) else {
        return false;
    };
    state.camera_mut().frame_bounds(lo.as_vec3(), hi.as_vec3());
    select_targets(state, targets);
    true
}

/// Wählt die Ziele: Elemente der Ansicht über die Auswahl, ganze Skizzen wie ein Klick auf ihre
/// Zeile im Browser. Die Wahl in der Zeitleiste verfällt dabei (wie bei einem Klick im Browser).
fn select_targets(state: &mut AppState, targets: &[Target]) {
    let picks: Vec<Pick> = targets
        .iter()
        .filter_map(|t| match t {
            Target::Pick(p) => Some(*p),
            Target::Sketch(_) => None,
        })
        .collect();
    let sketches: Vec<FeatureId> = targets
        .iter()
        .filter_map(|t| match t {
            Target::Sketch(id) => Some(*id),
            Target::Pick(_) => None,
        })
        .collect();
    state.timeline_selection.clear();
    state.timeline_anchor = None;
    state.drawing_ui.selected_drawing = None;
    if picks.is_empty() {
        state.set_selection(None);
        state.selected_body = None;
        state.selected_feature = sketches.first().copied();
    } else {
        state.apply_selection(&picks, SelectMode::Replace);
        // Eine Grundebene allein wählt kein Feature (wie ein Klick im Ordner „Ursprung“).
        if let Some(Pick::OriginPlane(_)) = state.primary_pick() {
            state.selected_feature = None;
            state.selected_body = None;
        }
    }
    state.browser_sketches = sketches;
    state.browser_group = None;
}

/// „In Browser suchen“ zu den Zielen: Ordner auf, zur ersten Zeile rollen; die Auswahl bleibt.
/// Grundebenen öffnen den Ordner „Ursprung“. Ein Körper hat die Zeile seines Endes, auch wenn
/// andere Körper desselben Schritts anders weitergehen.
fn find_targets_in_browser(state: &mut AppState, targets: &[Target]) {
    let ends = state.document.body_ends();
    let rows: Vec<FeatureId> = targets
        .iter()
        .filter_map(|t| match target_body(*t) {
            Some(j) => state.bodies.get(j).map(|b| ends.end(b.source).feature),
            None => history_bar::browser_row_of(state, target_feature(state, *t)?),
        })
        .collect();
    if targets
        .iter()
        .any(|t| matches!(t, Target::Pick(Pick::OriginPlane(_))))
    {
        state
            .tree_folders
            .set_open(crate::browser::Folder::Origin, true);
    }
    history_bar::reveal_rows(state, &rows);
}

/// Führt die Suche `to` mit der aktuellen Wahl aus (Taste, Menü, Markierungsmenü, Befehlsbox).
/// Gesperrt ([`availability`]) tut sie nichts.
pub fn run(state: &mut AppState, to: FindIn, in_drawing: bool) {
    if availability(state, to, in_drawing).is_err() {
        return;
    }
    if to == FindIn::Browser
        && let Some(id) = state.sketch_session.as_ref().map(|s| s.sketch)
    {
        history_bar::reveal_in_browser(state, &[id]);
        return;
    }
    let targets = current_targets(state);
    match to {
        FindIn::Window => {
            find_targets_in_window(state, &targets);
        }
        FindIn::Browser => find_targets_in_browser(state, &targets),
        FindIn::Timeline => {
            let steps = timeline_steps(state, &targets);
            history_bar::find_steps_in_timeline(state, steps);
        }
    }
}

// ---- Kontextmenüs -----------------------------------------------------------------------------

/// Die Sucheinträge des Kontextmenüs der Zeile `row` (Spec §5.5, §8), in dieser Reihenfolge: im
/// Browser „In Fenster suchen“ und „In Zeitachse suchen“ (Grundebenen ohne Zeitachse), an einem
/// Schritt der Zeitleiste „In Browser suchen“ und „In Fenster suchen“. Texte wie im Katalog.
pub fn row_entries(state: &AppState, row: FindRow) -> Vec<FindEntry> {
    let kinds: &[FindIn] = match row {
        FindRow::Body(..) | FindRow::Feature(_) => &[FindIn::Window, FindIn::Timeline],
        FindRow::Origin(_) => &[FindIn::Window],
        FindRow::Step(_) => &[FindIn::Browser, FindIn::Window],
    };
    let targets = row_targets(state, row);
    kinds
        .iter()
        .map(|&to| {
            let blocked = mode_block(state, to, false).or_else(|| match to {
                // „In Browser suchen“ am Schritt gab es schon; es geht immer.
                FindIn::Browser => None,
                // Die Körperzeile springt zur Kette ihrer Spitze, auch wenn der Körper gerade
                // nicht berechnet ist (wie bisher).
                FindIn::Timeline if matches!(row, FindRow::Body(..)) => None,
                FindIn::Timeline => (!targets.iter().any(|t| has_timeline_step(state, t)))
                    .then(|| tr!("find-no-timeline-step")),
                FindIn::Window => targets_box(state, &targets)
                    .is_none()
                    .then(|| tr!("find-not-computed")),
            });
            FindEntry {
                to,
                label: to.label(),
                blocked,
            }
        })
        .collect()
}

/// Führt einen Sucheintrag der Zeile `row` aus; gesperrt tut er nichts. „In Browser suchen“ an
/// einem Schritt wählt wie bisher die Zeilen ([`history_bar::find_in_browser`]).
pub fn run_row(state: &mut AppState, row: FindRow, to: FindIn) {
    let entry = row_entries(state, row).into_iter().find(|e| e.to == to);
    if entry.is_none_or(|e| e.blocked.is_some()) {
        return;
    }
    let targets = row_targets(state, row);
    match to {
        FindIn::Window => {
            find_targets_in_window(state, &targets);
        }
        FindIn::Timeline => match row {
            // Körperzeile: die Kette des Körpers, ohne sichtbaren Körper die ihrer Spitze.
            FindRow::Body(_, Some(j)) => {
                let steps = body_steps(state, j);
                history_bar::find_steps_in_timeline(state, steps);
            }
            FindRow::Body(tip, _) => history_bar::find_in_timeline(state, tip),
            _ => {
                let steps = timeline_steps(state, &targets);
                history_bar::find_steps_in_timeline(state, steps);
            }
        },
        FindIn::Browser => {
            if let FindRow::Step(id) = row {
                history_bar::find_in_browser(state, &[id]);
            }
        }
    }
}

/// „In Fenster suchen“ an Schritten der Zeitleiste (`ids`: die wirkenden Schritte, siehe
/// Kontextmenü der Leiste): passt auf ihre Ziele ein und wählt sie.
pub fn find_steps_in_window(state: &mut AppState, ids: &[FeatureId]) {
    if mode_block(state, FindIn::Window, false).is_some() {
        return;
    }
    let mut targets: Vec<Target> = Vec::new();
    for t in ids.iter().flat_map(|id| feature_targets(state, *id)) {
        if !targets.contains(&t) {
            targets.push(t);
        }
    }
    find_targets_in_window(state, &targets);
}

/// Die Texte der Sucheinträge der Zeile `row` (für Tests).
#[doc(hidden)]
pub fn row_labels(state: &AppState, row: FindRow) -> Vec<String> {
    row_entries(state, row)
        .into_iter()
        .map(|e| e.label)
        .collect()
}
