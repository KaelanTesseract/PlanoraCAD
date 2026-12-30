//! Fenster „Maßstab“ (TP 9 E3, Messung O19 bis O22): streckt Körper um einen Punkt, der liegen
//! bleibt, mit einem Faktor oder je einem entlang der Weltachsen.
//!
//! Den Punkt belegt das Fenster vor (F5): die Ecke der angeklickten Fläche, die dem Klick am
//! nächsten liegt, sonst die erste Ecke des Körpers. Ein selbst gewählter Punkt bleibt. Punkte
//! gelten der Lage im Dokument; solange das Feld auf einen wartet, ruht die Vorschau.
//!
//! Die Vorschau ist eine Matrix beim Zeichnen ([`AppState::move_preview`], wie bei
//! „Verschieben/Kopieren“); erst „OK“ rechnet den Körper, als ein Rückgängig-Schritt.

use std::collections::{HashMap, HashSet};

use planora_feature::planes::PointRef;
use planora_feature::{
    AlignRef, BodyRef, BodyScale, FeatureId, FeatureKind, FieldKey, Formulas, ParamUnit,
    ScaleFactors, SnapRef, snap_frame,
};
use planora_i18n::{localize_decimal, tr};
use planora_kernel::{Edge, Face, Id};
use planora_math::{DMat4, DVec3};
use planora_render::Pick;

use crate::align_dialog::{ALIGN_CATCH_PX, in_view, seams, snap_choice};
use crate::browser::error_color;
use crate::dialog::{Dialog, DialogSize};
use crate::formula_field::{FormulaField, names_hint, resolve_kept, stored_text, value_field_text};
use crate::keymap::Action;
use crate::move_dialog::{MoveDialog, MovePreview, moves, request_preview_frame};
use crate::msg::Msg;
use crate::plane_dialog::{
    PlaneClick, PlanePick, SlotKind, SlotValue, describe, extra_choice, solids,
};
use crate::scale_grip::ScaleGrip;
use crate::snap_pick::{
    SnapHit, SnapPick, face_snap_at, on_ucs_center, only_too_late, snap_candidates,
};
use crate::state::{AppState, PickFilter};
use crate::step_edit::{StepEdit, StepWindow as _, any_later, body_lost};

/// Die Auswahlfelder des Fensters.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ScaleSlot {
    /// „Objekte“.
    Bodies,
    /// „Punkt“, der beim Strecken liegen bleibt.
    Point,
}

impl ScaleSlot {
    fn label(self) -> String {
        match self {
            ScaleSlot::Bodies => tr!("scale-slot-bodies"),
            ScaleSlot::Point => tr!("move-slot-point"),
        }
    }

    fn prompt(self) -> String {
        match self {
            ScaleSlot::Bodies => tr!("move-pick-bodies"),
            ScaleSlot::Point => tr!("scale-pick-point"),
        }
    }
}

/// „Skalierungstyp“.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScaleType {
    Uniform,
    NonUniform,
}

impl ScaleType {
    pub const ALL: [ScaleType; 2] = [ScaleType::Uniform, ScaleType::NonUniform];

    pub fn label(self) -> String {
        match self {
            ScaleType::Uniform => tr!("scale-type-uniform"),
            ScaleType::NonUniform => tr!("scale-type-non-uniform"),
        }
    }

    /// Die Faktorfelder des Typs.
    fn keys(self) -> &'static [FieldKey] {
        match self {
            ScaleType::Uniform => &[FieldKey::Massstab],
            ScaleType::NonUniform => &[
                FieldKey::MassstabX,
                FieldKey::MassstabY,
                FieldKey::MassstabZ,
            ],
        }
    }
}

/// Eine Zeile des Fensters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScaleField {
    Slot(ScaleSlot),
    Type,
    Factor(FieldKey),
}

/// Woher der Punkt kommt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PointFrom {
    /// Vorbelegt mit einer Ecke dieses Körpers; er folgt dem ersten Körper der Liste.
    Corner(BodyRef),
    /// Selbst gewählt oder aus dem Schritt: Er bleibt.
    Chosen,
}

/// Ein Faktorfeld.
#[derive(Clone, Debug, PartialEq)]
struct Factor {
    text: String,
    /// Gespeicherter Wert und seine Formel, zu denen `text` gehört.
    value: f64,
    formula: Option<String>,
}

/// Offenes Fenster „Maßstab“.
#[derive(Clone, Debug)]
pub struct ScaleDialog {
    /// `None` beim Anlegen.
    editing: Option<StepEdit>,
    bodies: Vec<BodyRef>,
    point: Option<(PointRef, PointFrom)>,
    /// Letzte vergebliche Suche nach einer Ecke für `point`.
    no_corner: Option<NoCorner>,
    kind: ScaleType,
    /// Berührte Faktorfelder; die übrigen stehen auf 1.
    factors: HashMap<FieldKey, Factor>,
    /// Feld, das den nächsten Klick bekommt.
    active: ScaleSlot,
    pub(crate) grip: ScaleGrip,
    /// Felder und Meldung beim Greifen, für den Abbruch des Zugs.
    before_drag: Option<(HashMap<FieldKey, Factor>, Option<Msg>)>,
    error: Option<Msg>,
}

/// Text eines Faktors: mindestens zwei Nachkommastellen („1,00“), beim Ziehen bis zu drei (O21).
fn factor_text(value: f64) -> String {
    let mut text = value_field_text(value, ParamUnit::Number);
    if text.contains(['e', 'E']) {
        return text;
    }
    match text.find([',', '.']) {
        None => text += &localize_decimal(".00"),
        Some(i) if text.len() - i == 2 => text.push('0'),
        Some(_) => {}
    }
    text
}

/// Ein Eckpunkt über eine seiner Kanten: Kante, Ende und Lage.
type Corner = (Id<Edge>, bool, DVec3);

/// Die Ecken eines Körpers in der Reihenfolge seiner Kanten, mit `face` nur die dieser Fläche.
/// Eine Ecke liegt an einer Kante zwischen zwei Flächen: Kugel und Torus haben keine. Die Naht
/// eines Kreises zählt nur, wenn der Körper sonst keine Ecke hat (Zylinder, O20).
fn corners(state: &AppState, body: usize, face: Option<Id<Face>>) -> Vec<Corner> {
    let Some(solid) = state.bodies.get(body).map(|b| &*b.solid) else {
        return Vec::new();
    };
    let mut faces: HashMap<Id<Edge>, HashSet<Id<Face>>> = HashMap::new();
    for (id, f) in solid.faces.iter() {
        for h in std::iter::once(&f.outer)
            .chain(&f.inner)
            .flat_map(|l| &l.half_edges)
        {
            faces.entry(h.edge).or_default().insert(id);
        }
    }
    let between = |id: &Id<Edge>| faces.get(id).is_some_and(|f| f.len() > 1);
    let edges = solid.edges.iter();
    let mut all: Vec<_> = edges
        .filter(|(id, e)| between(id) && !e.is_point())
        .flat_map(|(id, e)| [(id, false, e.start), (id, true, e.end)])
        .collect();
    let seams = seams(solid);
    if all.iter().any(|(.., v)| !seams.contains(v)) {
        all.retain(|(.., v)| !seams.contains(v));
    }
    if let Some(face) = face {
        all.retain(|(id, ..)| faces.get(id).is_some_and(|f| f.contains(&face)));
    }
    let place = |(id, end, v)| (id, end, solid.vertices[v].point);
    all.into_iter().map(place).collect()
}

/// Die vorbelegte Ecke des Körpers `body` (F5); `clicked`: angeklickte Fläche und Stelle an ihr.
fn first_corner(
    state: &AppState,
    body: usize,
    clicked: Option<(Id<Face>, DVec3)>,
) -> Option<PointRef> {
    let usable = |found: Vec<Corner>| {
        found.into_iter().find_map(|(edge, end, _)| {
            let hits = snap_candidates(state, &Pick::Vertex { body, edge, end });
            hits.into_iter().find_map(|h| match h.snap {
                SnapRef::Point(p) => Some(p),
                _ => None,
            })
        })
    };
    let on_face = clicked.and_then(|(face, at)| {
        let mut found = corners(state, body, Some(face));
        found.sort_by(|a, b| a.2.distance(at).total_cmp(&b.2.distance(at)));
        usable(found)
    });
    on_face.or_else(|| usable(corners(state, body, None)))
}

/// Körper und Stand, zu denen es keine Ecke gibt: Dieselbe Suche lohnt nicht noch einmal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct NoCorner {
    body: BodyRef,
    edits: u64,
    bodies: u64,
    editing: Option<FeatureId>,
}

impl NoCorner {
    fn of(state: &AppState, body: BodyRef) -> NoCorner {
        NoCorner {
            body,
            edits: state.document.edit_count(),
            bodies: state.bodies_revision,
            editing: state.construct_editing,
        }
    }
}

/// Der Punkt zu `pick`; sonst sagt die Meldung, warum er hier nicht geht.
fn point_of(state: &AppState, pick: Pick) -> Result<PointRef, Msg> {
    if crate::state::pick_body_of(pick).is_some_and(|j| state.is_mesh(j)) {
        return Err(crate::msg!("state-mesh-locked"));
    }
    let wrong = || crate::msg!("scale-error-pick");
    if matches!(
        pick,
        Pick::Body(_) | Pick::Face(_) | Pick::Edge(_) | Pick::SketchCurve { .. }
    ) {
        return Err(wrong());
    }
    let hit = snap_candidates(state, &pick).into_iter().next();
    match hit.map(|h| h.snap) {
        Some(SnapRef::Point(p)) => Ok(p),
        None if only_too_late(state, state.construct_editing, &pick) => {
            Err(crate::msg!("scale-later-geometry"))
        }
        _ => Err(wrong()),
    }
}

/// Lage von `point`.
fn position_of(state: &AppState, point: &PointRef) -> Result<DVec3, Msg> {
    let (snap, tol) = (SnapRef::Point(point.clone()), &state.kernel.tolerance);
    snap_frame(&state.document, &snap, &solids(state), tol)
        .map(|f| f.origin)
        .map_err(|e| Msg::Raw(e.to_string()))
}

impl ScaleDialog {
    /// Neues Fenster mit den gewählten Körpern.
    pub fn new(state: &AppState) -> ScaleDialog {
        let mut d = ScaleDialog::with(state.selected_body_refs());
        d.place_point(state, None);
        d.advance();
        d
    }

    fn with(bodies: Vec<BodyRef>) -> ScaleDialog {
        ScaleDialog {
            editing: None,
            bodies,
            point: None,
            no_corner: None,
            kind: ScaleType::Uniform,
            factors: HashMap::new(),
            active: ScaleSlot::Bodies,
            grip: ScaleGrip::default(),
            before_drag: None,
            error: None,
        }
    }

    /// Fenster „Bearbeiten“ für den Schritt „Maßstab“ `id`; `None` für andere Schritte. Die Ansicht
    /// muss den Stand direkt vor dem Schritt zeigen ([`AppState::begin_edit_marker`]).
    pub fn edit(state: &AppState, id: FeatureId) -> Option<ScaleDialog> {
        let f = state.document.feature(id)?;
        let FeatureKind::ScaleBodies(s) = &f.kind else {
            return None;
        };
        let mut d = ScaleDialog::with(s.bodies.clone());
        d.editing = Some(StepEdit::new(f));
        d.point = Some((s.point.clone(), PointFrom::Chosen));
        let values = match s.factors {
            ScaleFactors::Uniform(f) => vec![f],
            ScaleFactors::Axes(f) => {
                d.kind = ScaleType::NonUniform;
                f.to_array().to_vec()
            }
        };
        let scope = state.document.param_scope();
        for (key, value) in d.kind.keys().iter().zip(values) {
            let formula = f.formulas().get(key).cloned();
            let text = match &formula {
                Some(f) => stored_text(value, Some(f), ParamUnit::Number, &scope),
                None => factor_text(value),
            };
            let factor = Factor {
                text,
                value,
                formula,
            };
            d.factors.insert(*key, factor);
        }
        // Ein verlorener Punkt wartet gleich auf die neue Wahl.
        if d.lost_body(state).is_none() && position_of(state, &s.point).is_err() {
            d.active = ScaleSlot::Point;
        }
        Some(d)
    }

    /// Titel des Fensters.
    pub fn title(&self) -> String {
        match &self.editing {
            Some(e) => tr!("edit-title", name = e.name.as_str()),
            None => Action::Scale.label(),
        }
    }

    /// Der bearbeitete Schritt (`None` beim Anlegen).
    pub fn editing(&self) -> Option<FeatureId> {
        self.editing.as_ref().map(|e| e.id)
    }

    /// Die Zeilen des Fensters von oben nach unten.
    pub fn fields(&self) -> Vec<ScaleField> {
        let head = [
            ScaleField::Slot(ScaleSlot::Bodies),
            ScaleField::Slot(ScaleSlot::Point),
            ScaleField::Type,
        ];
        let factors = self.kind.keys().iter().map(|k| ScaleField::Factor(*k));
        head.into_iter().chain(factors).collect()
    }

    pub fn bodies(&self) -> &[BodyRef] {
        &self.bodies
    }

    pub fn point(&self) -> Option<&PointRef> {
        self.point.as_ref().map(|(p, _)| p)
    }

    pub fn scale_type(&self) -> ScaleType {
        self.kind
    }

    pub fn active(&self) -> ScaleSlot {
        self.active
    }

    /// Macht das Feld `slot` aktiv: Es bekommt den nächsten Klick.
    pub fn set_active(&mut self, slot: ScaleSlot) {
        self.active = slot;
        self.error = None;
    }

    /// Wartet das Feld „Punkt“ auf einen Klick?
    pub(crate) fn picks_point(&self) -> bool {
        self.active == ScaleSlot::Point
    }

    /// Letzte Meldung zu einem Klick oder „OK“.
    pub fn error(&self) -> Option<String> {
        self.error.as_ref().map(Msg::text)
    }

    /// „Skalierungstyp“: Ein Wechsel setzt alle Faktoren auf 1 (O19).
    pub fn set_type(&mut self, kind: ScaleType) {
        if self.kind != kind {
            self.kind = kind;
            self.factors.clear();
            self.error = None;
        }
    }

    fn factor(&self, key: FieldKey) -> Factor {
        self.factors.get(&key).cloned().unwrap_or_else(|| Factor {
            text: factor_text(1.0),
            value: 1.0,
            formula: None,
        })
    }

    /// Text des Faktorfelds `key`.
    pub fn text(&self, key: FieldKey) -> String {
        self.factor(key).text
    }

    /// Setzt den Text des Faktorfelds `key` (Zahl oder Formel).
    pub fn set_text(&mut self, key: FieldKey, text: &str) {
        let mut factor = self.factor(key);
        factor.text = text.to_string();
        self.factors.insert(key, factor);
        self.error = None;
    }

    /// Wert und Formel des Felds `key`; er muss über 0 liegen (S3).
    fn value(&self, state: &AppState, key: FieldKey) -> Result<(f64, Option<String>), Msg> {
        let f = self.factor(key);
        let label = factor_label(key);
        let same = f.formula.is_none() && f.text.trim() == factor_text(f.value);
        let (value, formula) = if same {
            (f.value, None)
        } else {
            let scope = state.document.param_scope();
            let stored = f.formula.as_deref();
            resolve_kept(&f.text, ParamUnit::Number, &scope, f.value, stored).map_err(|error| {
                crate::msg!("field-error", label = label.as_str(), error = error)
            })?
        };
        if value.is_finite() && value > 0.0 {
            return Ok((value, formula));
        }
        Err(crate::msg!(
            "feature-value-scale-positive",
            field = label,
            value = value_field_text(value, ParamUnit::Number)
        ))
    }

    /// Faktor des Felds `key`; 1, solange es ungültig ist.
    pub(crate) fn factor_or_one(&self, state: &AppState, key: FieldKey) -> f64 {
        self.value(state, key).map_or(1.0, |(v, _)| v)
    }

    /// Die Faktoren und Formeln aller Felder oder die erste Meldung.
    fn factors(&self, state: &AppState) -> Result<(ScaleFactors, Formulas), Msg> {
        let mut formulas = Formulas::new();
        let mut values = Vec::new();
        for key in self.kind.keys() {
            let (value, formula) = self.value(state, *key)?;
            values.push(value);
            if let Some(f) = formula {
                formulas.insert(*key, f);
            }
        }
        let factors = match values[..] {
            [x, y, z] => ScaleFactors::Axes(DVec3::new(x, y, z)),
            _ => ScaleFactors::Uniform(values[0]),
        };
        Ok((factors, formulas))
    }

    /// Belegt den Punkt vor, solange keiner gewählt ist (F5): Er sitzt am ersten Körper und bleibt,
    /// solange es den und die Ecke gibt.
    fn place_point(&mut self, state: &AppState, clicked: Option<(BodyRef, Id<Face>, DVec3)>) {
        let first = self.bodies.first().copied();
        match &self.point {
            Some((_, PointFrom::Chosen)) => return,
            Some((p, PointFrom::Corner(b)))
                if Some(*b) == first && position_of(state, p).is_ok() =>
            {
                return;
            }
            _ => {}
        }
        let now = first.map(|b| NoCorner::of(state, b));
        if now.is_some() && now == self.no_corner {
            self.point = None;
            return;
        }
        self.point = first.and_then(|b| {
            let clicked = clicked.filter(|(body, ..)| *body == b);
            let at = clicked.map(|(_, face, at)| (face, at));
            let corner = first_corner(state, state.body_index(b)?, at)?;
            Some((corner, PointFrom::Corner(b)))
        });
        self.no_corner = now.filter(|_| self.point.is_none());
    }

    /// Fehlt nur noch der Punkt, wartet das Fenster auf ihn.
    fn advance(&mut self) {
        if !self.bodies.is_empty() && self.point.is_none() {
            self.active = ScaleSlot::Point;
        }
    }

    /// Nimmt einen Klick für das aktive Feld. Ein unpassender lässt es, wie es ist, und hinterlässt
    /// eine Meldung. `true`, wenn sich das Feld geändert hat.
    pub fn take_click(&mut self, state: &AppState, click: PlaneClick) -> bool {
        self.take_click_at(state, click, None)
    }

    /// Wie [`ScaleDialog::take_click`]; `at` ist die getroffene Stelle einer Fläche.
    pub fn take_click_at(
        &mut self,
        state: &AppState,
        click: PlaneClick,
        at: Option<DVec3>,
    ) -> bool {
        let result = match self.active {
            ScaleSlot::Bodies => self.click_body(state, click, at),
            ScaleSlot::Point => match click {
                PlaneClick::View(pick) => point_of(state, pick),
                PlaneClick::Standard(_) => Err(crate::msg!("scale-error-pick")),
            }
            .and_then(|p| self.put_point(state, p)),
        };
        self.said(result)
    }

    /// Nimmt `point` in das Feld „Punkt“.
    pub fn take_point(&mut self, state: &AppState, point: PointRef) -> bool {
        let result = self.put_point(state, point);
        self.said(result)
    }

    fn said(&mut self, result: Result<(), Msg>) -> bool {
        self.error = result.err();
        self.error.is_none()
    }

    fn put_point(&mut self, state: &AppState, point: PointRef) -> Result<(), Msg> {
        // Nur der Punkt zählt: Die Körper wählt der Verlauf vor dem Schritt.
        let alone = BodyScale {
            bodies: Vec::new(),
            point: point.clone(),
            factors: ScaleFactors::Uniform(1.0),
        };
        if any_later(state, self.editing.as_ref(), &alone.dependencies()) {
            return Err(crate::msg!("scale-later-geometry"));
        }
        position_of(state, &point)?;
        self.point = Some((point, PointFrom::Chosen));
        self.active = ScaleSlot::Bodies;
        Ok(())
    }

    /// Nimmt den Körper unter dem Klick auf oder heraus.
    fn click_body(
        &mut self,
        state: &AppState,
        click: PlaneClick,
        at: Option<DVec3>,
    ) -> Result<(), Msg> {
        let (index, face) = match click {
            PlaneClick::View(Pick::Face(f)) => (f.body, Some(f.face)),
            PlaneClick::View(Pick::Body(j)) => (j, None),
            _ => {
                let what = ScaleSlot::Bodies.prompt();
                return Err(crate::msg!("plane-wrong-pick", what = what));
            }
        };
        if state.is_mesh(index) {
            return Err(crate::msg!("state-mesh-locked"));
        }
        let Some(body) = state.bodies.get(index).map(|b| b.source) else {
            return Ok(());
        };
        let lost = body_lost(state, self.editing.as_ref(), body);
        self.bodies.retain(|b| state.body_index(*b).is_some());
        match self.bodies.iter().position(|b| *b == body) {
            Some(_) if lost => {}
            Some(i) => {
                self.bodies.remove(i);
            }
            None => self.bodies.push(body),
        }
        if let Some(e) = &mut self.editing
            && self.bodies.contains(&body)
        {
            e.repick(body);
        }
        self.place_point(state, face.zip(at).map(|(face, at)| (body, face, at)));
        self.advance();
        Ok(())
    }

    /// Leert die Auswahl der Körper; ein vorbelegter Punkt geht mit.
    pub fn clear_bodies(&mut self) {
        self.bodies.clear();
        if let Some((_, PointFrom::Corner(_))) = self.point {
            self.point = None;
        }
        self.set_active(ScaleSlot::Bodies);
    }

    /// Ein gewählter Körper, den es nicht mehr gibt.
    fn lost_body(&self, state: &AppState) -> Option<BodyRef> {
        let mut bodies = self.bodies.iter().copied();
        bodies.find(|b| body_lost(state, self.editing.as_ref(), *b))
    }

    /// Lage des gewählten Punkts oder die Meldung, warum es keine gibt.
    fn position(&self, state: &AppState) -> Result<DVec3, Msg> {
        let what = ScaleSlot::Point.label();
        let Some(point) = self.point() else {
            return Err(crate::msg!("move-slot-empty", what = what));
        };
        position_of(state, point)
            .map_err(|e| crate::msg!("align-reference-lost", what = what, error = e.text()))
    }

    /// Die Streckung als Matrix, rein berechnet (das Dokument bleibt unverändert).
    pub fn preview(&self, state: &AppState) -> Result<DMat4, Msg> {
        if let Some(b) = self.lost_body(state) {
            let name = state.body_ref_name(b);
            return Err(crate::msg!("move-error-body-missing", name = name));
        }
        let at = self.position(state)?;
        let (factors, _) = self.factors(state)?;
        Ok(DMat4::from_translation(at)
            * DMat4::from_scale(factors.per_axis())
            * DMat4::from_translation(-at))
    }

    /// Der Schritt, den „OK“ schriebe, mit seinen Formeln.
    fn step(&self, state: &AppState) -> Result<(BodyScale, Formulas), Msg> {
        if self.bodies.is_empty() {
            return Err(crate::msg!("move-error-no-body"));
        }
        self.preview(state)?;
        let (factors, formulas) = self.factors(state)?;
        let empty = || crate::msg!("move-slot-empty", what = ScaleSlot::Point.label());
        let scale = BodyScale {
            bodies: self.bodies.clone(),
            point: self.point().cloned().ok_or_else(empty)?,
            factors,
        };
        Ok((scale, formulas))
    }

    fn unchanged(&self, state: &AppState, scale: &BodyScale, formulas: &Formulas) -> bool {
        let edit = self.editing.as_ref();
        edit.is_some_and(|e| e.unchanged(state, scale.clone(), formulas))
    }

    /// Wie [`ScaleDialog::step`]; mit lauter Faktoren 1 nur für einen unveränderten Schritt.
    fn accepted(&self, state: &AppState) -> Result<(BodyScale, Formulas), Msg> {
        let (scale, formulas) = self.step(state)?;
        if scale.factors.per_axis() == DVec3::ONE && !self.unchanged(state, &scale, &formulas) {
            return Err(crate::msg!("scale-factor-one"));
        }
        Ok((scale, formulas))
    }

    /// Geht „OK“?
    pub fn ready(&self, state: &AppState) -> bool {
        self.accepted(state).is_ok()
    }

    /// „OK“: ein Schritt „Maßstab“, ein Rückgängig-Schritt. Beim Bearbeiten ändert es den Schritt
    /// an seiner Stelle; unverändert schreibt es nichts. Geht etwas schief, bleibt das Dokument
    /// unverändert und die Meldung steht im Fenster. Liefert die Körper danach.
    pub fn ok(&mut self, state: &mut AppState) -> Result<Vec<BodyRef>, String> {
        let result = self.ok_msg(state);
        if let Err(e) = &result {
            state.message = Some(e.text());
            self.error = Some(e.clone());
        }
        result.map_err(|m| m.text())
    }

    fn ok_msg(&mut self, state: &mut AppState) -> Result<Vec<BodyRef>, Msg> {
        if let Some(e) = &self.editing {
            e.check_version(state)?;
        }
        let (scale, formulas) = self.accepted(state)?;
        let count = scale.bodies.len();
        let unchanged = self.unchanged(state, &scale, &formulas);
        let Some(step) = &mut self.editing else {
            return state.add_scale(scale, formulas).map_err(Msg::Raw);
        };
        if !unchanged {
            step.apply(state, scale, formulas)?;
        }
        Ok(step.finish(state, count))
    }

    /// Holt einen Klick des Browsers oder der Ansicht ab, gibt Filter und Vorschau weiter und
    /// liefert die Streckung (oder warum es keine gibt). Klicks der Ansicht für „Punkt“ nimmt
    /// [`view_input`].
    pub fn sync(&mut self, state: &mut AppState) -> Result<DMat4, Msg> {
        state.construct_editing = self.editing();
        // Ein Körper, den es nicht mehr gibt, fällt aus der Auswahl. Beim Bearbeiten bleibt er
        // stehen und sperrt „OK“: Der Schritt soll ihn nicht still verlieren.
        if self.editing.is_none() {
            self.bodies.retain(|b| state.body_index(*b).is_some());
        }
        self.place_point(state, None);
        let clicked = state.plane_pick.as_mut();
        if let Some((click, at)) = clicked.and_then(|p| Some((p.clicked.take()?, p.hit.take()))) {
            self.take_click_at(state, click, at);
        } else if state.plane_pick.is_some_and(|p| p.missed) {
            self.error = None;
        }
        let filter = match self.active {
            ScaleSlot::Bodies => PickFilter::FACES,
            // Für den Browser: Punkte füllen das Feld, Achsen und Ebenen nennen den Grund.
            ScaleSlot::Point => PickFilter {
                axes: true,
                planes: true,
                points: true,
                ..PickFilter::POINTS
            },
        };
        state.plane_pick = Some(PlanePick {
            filter,
            clicked: None,
            hit: None,
            missed: false,
            preview: None,
            axis_preview: None,
            grip: None,
            second: None,
            point_preview: None,
        });
        if !self.picks_point() {
            state.snap_pick = None;
        }
        state.show_chosen_bodies(&self.bodies);
        let result = self.preview(state);
        self.show_preview(state, &result);
        result
    }

    /// Gibt die Streckung an die Ansicht. Wartet das Feld „Punkt“, stehen dort die Körper des
    /// Dokuments: Ihnen gilt der Klick.
    fn show_preview(&self, state: &mut AppState, result: &Result<DMat4, Msg>) {
        let matrix = result.as_ref().ok().filter(|m| moves(m));
        state.move_preview = matrix
            .filter(|_| !self.bodies.is_empty() && !self.picks_point())
            .map(|matrix| MovePreview {
                keep_original: false,
                bodies: self.bodies.clone(),
                matrix: *matrix,
            });
    }

    /// Punkt und Felder der Pfeile in der Ansicht; `None` ohne Körper oder Punkt.
    pub(crate) fn grips(&self, state: &AppState) -> Option<(DVec3, &'static [FieldKey])> {
        if self.bodies.is_empty() {
            return None;
        }
        Some((self.position(state).ok()?, self.kind.keys()))
    }

    /// Ein Pfeil ist gefasst: merkt den Stand für den Abbruch.
    pub(crate) fn begin_drag(&mut self) {
        self.before_drag = Some((self.factors.clone(), self.error.clone()));
    }

    /// Der Zug steht bei `value`; eine Formel im Feld ist damit fort.
    pub(crate) fn set_drag(&mut self, state: &mut AppState, key: FieldKey, value: f64) {
        let factor = Factor {
            text: factor_text(value),
            value,
            formula: None,
        };
        self.factors.insert(key, factor);
        self.error = None;
        self.show_preview(state, &self.preview(state));
    }

    /// Der Pfeil ist losgelassen: Der Stand gilt.
    pub(crate) fn end_drag(&mut self) {
        self.before_drag = None;
    }

    /// Der Zug ist abgebrochen: Die Felder stehen wieder wie vor dem Greifen.
    pub(crate) fn restore_drag(&mut self, state: &mut AppState) {
        if let Some((factors, error)) = self.before_drag.take() {
            self.factors = factors;
            self.error = error;
            self.show_preview(state, &self.preview(state));
        }
    }

    /// Beendet Auswahl und Vorschau (Fenster geschlossen).
    pub fn finish(state: &mut AppState) {
        MoveDialog::finish(state);
    }

    /// Zeigt das Fenster; `true`, solange es offen bleiben soll.
    pub fn show(&mut self, ctx: &egui::Context, state: &mut AppState) -> bool {
        if self.poll(state) {
            ScaleDialog::finish(state);
            return false;
        }
        // Rechnet der Schritt noch, ist das Fenster gesperrt ([`crate::background`]).
        let busy = crate::background::running(state);
        let before = state.move_preview.clone();
        if !busy {
            let _ = self.sync(state);
        }
        request_preview_frame(ctx, state, before.as_ref());
        let mut open = true;
        let (mut ok, mut cancel, mut escape) = (false, false, false);
        Dialog::new(self.title(), DialogSize::Normal)
            .dock_key("scale_bodies")
            // Eine Kennung für Anlegen und Bearbeiten: Das Fenster öffnet dort, wo es zuletzt
            // stand.
            .id(egui::Id::unique("scale_dialog"))
            .open(&mut open)
            .show(ctx, |ui| {
                if busy {
                    ui.disable();
                }
                // Abgedockt kann die Closure mehrmals je Bild laufen: Ergebnisse neu sammeln.
                ok = false;
                cancel = false;
                let mut keys = crate::dialog_enter::begin(ui);
                let field_enter = self.rows(ui, state);
                let ready = self.ready(state);
                // Beim Faktor 1 ist alles ausgefüllt und doch nichts zu tun: Das sagt der Knopf.
                // Andere Gründe stehen schon an oder unter den Feldern.
                let idle = !ready && self.step(state).is_ok();
                ui.add_space(6.0);
                crate::dialog::button_row(ui, |ui| {
                    let button = egui::Button::new(tr!("common-ok"));
                    let mut button = ui.add_enabled(ready, button);
                    if idle {
                        button = button.on_disabled_hover_text(tr!("scale-factor-one"));
                    }
                    ok = button.clicked();
                    keys.footer(&button);
                    let button = ui.button(tr!("common-cancel"));
                    cancel = button.clicked();
                    keys.footer(&button);
                });
                // Esc bricht ab, Enter übernimmt (wie Fusion, auch direkt im Feld).
                let (enter, esc) = keys.finish(ui, ready);
                ok |= enter || (field_enter && ready);
                escape = esc;
            });
        // Im Zug nimmt Esc nur den Zug zurück, auch aus dem abgedockten Fenster.
        if escape && !self.grip.esc_taken {
            if self.grip.cancel() {
                self.restore_drag(state);
            } else {
                cancel = true;
            }
        }
        if busy && open {
            if cancel {
                crate::background::cancel(state);
            }
            return true;
        }
        let keep = if ok {
            !self.run(state)
        } else {
            let editing = self.editing();
            open && !cancel && editing.is_none_or(|id| state.document.feature(id).is_some())
        };
        if !keep {
            ScaleDialog::finish(state);
        }
        keep
    }

    /// Die Zeilen und Meldungen; `true`, wenn ein Faktorfeld gerade mit Enter verlassen wurde.
    fn rows(&mut self, ui: &mut egui::Ui, state: &AppState) -> bool {
        let mut enter = false;
        egui::Grid::new("scale_fields")
            .num_columns(2)
            .show(ui, |ui| {
                for field in self.fields() {
                    match field {
                        ScaleField::Slot(slot) => self.slot_row(ui, state, slot),
                        ScaleField::Type => self.type_row(ui),
                        ScaleField::Factor(key) => self.factor_row(ui, state, key, &mut enter),
                    }
                    ui.end_row();
                }
            });
        if let Some(hint) = names_hint(&state.document.param_scope()) {
            ui.weak(hint);
        }
        // Ein leeres Auswahlfeld sagt selbst, was fehlt; andere Gründe stehen darunter.
        let factors = self.kind.keys().iter();
        let wrong = factors.filter_map(|k| self.value(state, *k).err());
        let mut reasons: Vec<String> = wrong.map(|e| e.text()).collect();
        if reasons.is_empty()
            && !self.bodies.is_empty()
            && self.point.is_some()
            && let Err(e) = self.preview(state)
        {
            reasons.push(e.text());
        }
        // „OK“ hat denselben Grund schon gemeldet.
        let error = self.error().filter(|e| !reasons.contains(e));
        let dark = ui.visuals().dark_mode;
        for e in reasons.iter().chain(&error) {
            ui.add_space(4.0);
            ui.colored_label(error_color(dark), e);
        }
        enter
    }

    fn slot_row(&mut self, ui: &mut egui::Ui, state: &AppState, slot: ScaleSlot) {
        ui.label(slot.label());
        ui.push_id(slot, |ui| {
            ui.horizontal(|ui| {
                let filled = match slot {
                    ScaleSlot::Bodies => match self.bodies.len() {
                        0 => None,
                        n => Some(tr!("move-bodies-chosen", n = n)),
                    },
                    ScaleSlot::Point => self
                        .point()
                        .map(|p| describe(state, &SlotValue::Point(p.clone()))),
                };
                let text = filled.unwrap_or_else(|| slot.prompt());
                if ui.selectable_label(self.active == slot, text).clicked() {
                    self.set_active(slot);
                }
                match slot {
                    ScaleSlot::Bodies => {
                        if !self.bodies.is_empty()
                            && ui.small_button(tr!("analysis-remove")).clicked()
                        {
                            self.clear_bodies();
                        }
                    }
                    // Der Ursprung ohne Klick.
                    ScaleSlot::Point => {
                        if let Some(SlotValue::Point(p)) = extra_choice(ui, SlotKind::Point) {
                            self.take_point(state, p);
                        }
                    }
                }
            });
        });
    }

    fn type_row(&mut self, ui: &mut egui::Ui) {
        ui.label(tr!("scale-type"));
        let mut chosen = self.kind;
        egui::ComboBox::from_id_salt("scale-type")
            .selected_text(chosen.label())
            .show_ui(ui, |ui| {
                for k in ScaleType::ALL {
                    ui.selectable_value(&mut chosen, k, k.label());
                }
            });
        self.set_type(chosen);
    }

    fn factor_row(&mut self, ui: &mut egui::Ui, state: &AppState, key: FieldKey, enter: &mut bool) {
        let label = factor_label(key);
        ui.label(label.as_str());
        let mut text = self.text(key);
        let before = text.clone();
        let id = ("scale-field", key.file_key());
        let out = FormulaField::new(id, &mut text, ParamUnit::Number)
            .error_below(false)
            .label(label.as_str())
            .show(ui, &state.document.param_scope());
        *enter |= crate::dialog::left_with_enter(ui, &out.response);
        if text != before {
            self.set_text(key, &text);
        }
    }
}

/// Beschriftung des Faktorfelds `key`.
fn factor_label(key: FieldKey) -> String {
    match key {
        FieldKey::MassstabX => tr!("scale-field-x"),
        FieldKey::MassstabY => tr!("scale-field-y"),
        FieldKey::MassstabZ => tr!("scale-field-z"),
        _ => tr!("scale-field-factor"),
    }
}

/// Der Punkt unter dem Zeiger: Ecke, Konstruktionspunkt, Ursprung eines BKS oder Skizzenpunkt.
fn point_under(state: &AppState, cursor: glam::Vec2, viewport: glam::Vec2) -> Option<Pick> {
    let mut filter = PickFilter {
        edges: false,
        faces: false,
        points: true,
        ucs: true,
        sketch_points: true,
        ..PickFilter::POINTS
    };
    loop {
        let camera = state.camera();
        match state.pick_within(camera, cursor, viewport, filter, ALIGN_CATCH_PX) {
            // Ein BKS zählt nur an seinem Ursprung; dann ohne diese Art noch einmal.
            Some((Pick::Ucs(id), _)) if !on_ucs_center(state, id, cursor, viewport) => {
                filter.ucs = false;
            }
            found => return found.map(|(pick, _)| pick),
        }
    }
}

/// Eingaben der Ansicht, solange das Feld „Punkt“ wartet: hervorheben, was der Klick nähme, und ihn
/// nehmen. Über einer Fläche stehen ihre Ecken da.
pub(crate) fn view_input(response: &egui::Response, rect: egui::Rect, state: &mut AppState) {
    // Rechnet „OK“ gerade ([`crate::background`]), nimmt das Fenster nichts an.
    if crate::background::running(state) {
        return;
    }
    let Some(mut dialog) = state.scale_dialog.take() else {
        return;
    };
    let pointer = response.hover_pos().map(|p| in_view(rect, p));
    let mut marks = SnapPick::default();
    let mut choice = None;
    let mut hover = None;
    if let Some((cursor, viewport)) = pointer {
        if let Some(pick) = point_under(state, cursor, viewport) {
            let found = point_of(state, pick);
            if found.is_ok() {
                marks.hits = snap_candidates(state, &pick).into();
                marks.hover = marks.hits.first().cloned();
                hover = Some(pick);
            }
            choice = Some(found);
        } else if let Some((pick, _)) = state.pick_within(
            state.camera(),
            cursor,
            viewport,
            PickFilter::GEOMETRY,
            ALIGN_CATCH_PX,
        ) {
            if let Pick::Face(f) = pick {
                let (hits, _) = face_snap_at(state, f, cursor, viewport, ALIGN_CATCH_PX);
                let corner = |h: &&SnapHit| matches!(snap_choice(&h.snap), AlignRef::Point(_));
                marks.hits = hits.iter().filter(corner).cloned().collect();
            }
            choice = Some(point_of(state, pick));
        }
    }
    state.set_hover(hover);
    state.snap_pick = Some(marks);
    if response.clicked() {
        match choice {
            Some(point) => {
                let result = point.and_then(|p| dialog.put_point(state, p));
                dialog.said(result);
            }
            None => {
                // Ebene oder Achse: Der Klick sagt, warum sie nicht geht. Ins Leere nimmt er eine
                // stehende Meldung zurück.
                let bases = PickFilter {
                    axes: true,
                    faces: false,
                    ..PickFilter::BASES
                };
                let base = pointer.and_then(|(c, v)| state.plane_click_at(c, v, bases));
                dialog.error = base.map(|_| crate::msg!("scale-error-pick"));
            }
        }
    }
    state.scale_dialog = Some(dialog);
}

impl AppState {
    /// Grund, warum „Maßstab“ gerade nicht geht: nur Netz-Körper gewählt oder kein Körper da; sonst
    /// `None`.
    pub fn scale_blocked(&self) -> Option<String> {
        self.moving_blocked(|| tr!("scale-no-body"))
    }

    /// Reicht den Klick auf die Browserzeile des Körpers `body` an das offene Fenster weiter.
    pub(crate) fn pick_scale_body(&mut self, body: usize) {
        if let Some(mut dialog) = self.scale_dialog.take() {
            dialog.take_click(self, PlaneClick::View(Pick::Body(body)));
            self.scale_dialog = Some(dialog);
        }
    }

    /// Skaliert die Körper in einem neuen Schritt „Maßstab“ und wählt das Ergebnis. Bei einem
    /// Fehler bleibt das Dokument unverändert.
    fn add_scale(&mut self, scale: BodyScale, formulas: Formulas) -> Result<Vec<BodyRef>, String> {
        self.leave_edit()?;
        self.try_close_sketch()?;
        let before = self.document.snapshot();
        let label = tr!("feature-label-scale");
        let name = self.next_name(&label);
        let count = scale.bodies.len();
        match self.add_checked_named(name, FeatureKind::ScaleBodies(scale), formulas) {
            Ok(feature) => {
                self.count_name(&label);
                self.refresh();
                let done: Vec<_> = (0..count).map(|index| BodyRef { feature, index }).collect();
                self.choose_bodies(&done);
                Ok(done)
            }
            Err(e) => {
                let _ = self.document.restore(before);
                self.refresh();
                self.fail(e)
            }
        }
    }
}

impl crate::step_edit::StepWindow for ScaleDialog {
    fn confirm(&mut self, state: &mut AppState) -> Result<Vec<BodyRef>, String> {
        self.ok(state)
    }

    fn error_slot(&mut self) -> &mut Option<Msg> {
        &mut self.error
    }

    fn step_edit(&mut self) -> Option<&mut StepEdit> {
        self.editing.as_mut()
    }
}
