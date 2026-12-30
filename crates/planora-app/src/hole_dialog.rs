//! Fenster „Bohrung“ zum Anlegen und Bearbeiten (TP 11, Spec §3 und §6), gebaut wie „Drehen“
//! ([`crate::revolve_dialog`]): Platzierung, Grenzen, Bohrungstyp, Gewindetyp und Bohrungspunkt mit
//! ihren Maßen, dazu die Körper zum Ausschneiden. Angelegt und übernommen wird über
//! [`AppState::create_hole`] und [`AppState::apply_hole_edit`], je ein Rückgängig-Schritt; Abbrechen
//! ändert nichts. Die Maße starten mit den zuletzt benutzten Werten der Sitzung
//! ([`AppState::hole_last`]), davor Tiefe und Durchmesser mit einem Wert aus dem Ausschnitt
//! ([`start_size`]).
//!
//! Gewinde und kegelige Gewinde aus einer Datei, die die Bibliothek nicht kennt, stehen mit ihrem
//! gespeicherten Text im Fenster und behalten ihre Maße, solange niemand sie ändert.

use crate::background;
use crate::dialog::{Dialog, DialogSize};
use crate::extrude_dialog::{ExtrudeForm, Num, label_of, number_row, unit_of};
use crate::extrude_preview::PreviewSpec;
use crate::formula_field::{FormulaField, names_hint};
use crate::hole_choice::{
    ClearanceChoice, commit, fasteners, quiet_diameter, quiet_fixed, quiet_tip,
};
pub use crate::hole_choice::{
    DEFAULT_DIAMETER, DEFAULT_THREAD_LENGTH, DEFAULT_TIP_ANGLE, HoleExtentKind, HoleMemory,
    HoleShapeKind, HoleTapKind, HoleValues, start_size,
};
use crate::hole_pick::AxesFor;
use crate::hole_state::{HoleBodies, HoleSpec, affected_later_steps_hole, hole_run};
use crate::icons::{ExtrudeIcon, HoleIcon, IconSource};
use crate::msg::Msg;
use crate::operation_ui::{self, OpChoice, combo, icon_combo, icon_combo_blocked};
use crate::plane_dialog::{SlotValue, describe};
use crate::profile_pick_ui;
use crate::state::AppState;
use crate::thread_choice::{choice_rows, modeled_row, standard_row, text_combo};
use planora_feature::clearance::{ClearanceStandard, Fastener, Fit};
use planora_feature::planes::PlaneBase;
use planora_feature::thread_library::ThreadStandard;
use planora_feature::{
    AxisEdgeRef, BodyOp, BodyRef, FeatureId, FeatureKind, FieldKey, Formulas, HoleEdge, HoleExtent,
    HoleFeature, HolePlacement, HolePoint, HoleShape, HoleTap, HoleTarget, ParamScope,
    Participants, ThreadRange, field_keys,
};
use planora_i18n::{DisplayUnit, current_unit, fmt_len, tr};
use planora_sketch::model::PointId;
use std::sync::{Arc, OnceLock};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HolePlacementKind {
    AtPoint,
    FromSketch,
}

/// Auswahlfeld, das die nächsten Klicks bekommt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HoleField {
    /// Fläche und Punkt bzw. die Skizzenpunkte.
    Points,
    /// Bezugskanten.
    Edges,
    /// Ziel der Grenze „Bis“.
    Target,
}

/// Bezeichnung eines Zahlenfelds; die Abstände zählen nach der Stelle der Bezugskante.
/// Die Eingaben beim Bestätigen des Fensters.
#[derive(Clone)]
enum HoleCommand {
    /// Von der Vorschau geprüft, mit den Körpern, die sie trifft.
    Ready(HoleSpec),
    /// Noch nicht gerechnet; `known`: die getroffenen Körper, wenn sie zu `spec` schon bekannt sind,
    /// `touched`: die zuletzt bekannten.
    Unchecked {
        spec: HoleSpec,
        bodies: Box<HoleBodies>,
        known: Option<Vec<BodyRef>>,
        touched: Vec<BodyRef>,
        /// Was das Vorausrechnen ergab; der Befehl am richtigen Tab übernimmt es.
        outcome: Arc<OnceLock<Result<HoleSpec, String>>>,
    },
}

impl HoleCommand {
    /// Die vollständigen Eingaben; ungeprüfte rechnet es zuerst auf einer Kopie. Teuer, läuft darum
    /// einmal im Hintergrund ([`crate::background`]): Der zweite Lauf am richtigen Tab, dessen
    /// Modell noch dasselbe ist, nimmt dessen Ergebnis, auch eine Ablehnung.
    fn checked(self, state: &mut AppState, editing: Option<FeatureId>) -> Result<HoleSpec, String> {
        let (spec, bodies, known, touched, outcome) = match self {
            HoleCommand::Ready(spec) => return Ok(spec),
            HoleCommand::Unchecked {
                spec,
                bodies,
                known,
                touched,
                outcome,
            } => (spec, bodies, known, touched, outcome),
        };
        let compute = || {
            let mut spec = spec;
            let run = hole_run(&state.document, &spec, &bodies, editing, known, &|| false);
            run.result?;
            let touched = run.touched.unwrap_or(touched);
            spec.feature.participants = bodies.participants(&state.document, &touched);
            Ok(spec)
        };
        let checked = outcome.get_or_init(compute).clone();
        if let Err(e) = &checked {
            state.message = Some(e.clone());
        }
        checked
    }
}

fn field_text(key: FieldKey) -> String {
    match key {
        FieldKey::Abstand1 => tr!("blend-field-distance-1"),
        FieldKey::Abstand2 => tr!("blend-field-distance-2"),
        _ => label_of(key),
    }
}

/// Eine Bezugskante mit ihrem Abstandsfeld.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct EdgeForm {
    pub(crate) edge: planora_feature::EdgeRef,
    pub(crate) distance: Num,
    pub(crate) opposite: bool,
}

const EDGE_KEYS: [FieldKey; 2] = [FieldKey::Abstand1, FieldKey::Abstand2];

/// Die bearbeitete Bohrung.
#[derive(Clone, Debug, PartialEq)]
struct Editing {
    id: FeatureId,
    name: String,
    /// Stand des Features beim Öffnen ([`planora_feature::Feature::version`]).
    version: u64,
    /// Die gespeicherten festen Körper; `None` bei automatischer Wahl.
    stored: Option<Vec<BodyRef>>,
}

/// Das Fenster „Bohrung“.
#[derive(Clone, Debug, PartialEq)]
pub struct HoleForm {
    editing: Option<Editing>,
    pub(crate) placement: HolePlacementKind,
    /// Noch nichts gewählt und nichts von Hand umgestellt: Das Fenster steht wie in Fusion auf
    /// „Aus Skizze“, nimmt aber auch Flächen, Ebenen und Körperpunkte; sie stellen auf „An Punkt“.
    pub(crate) fresh: bool,
    /// Platzierung „An Punkt“.
    pub(crate) plane: Option<PlaneBase>,
    pub(crate) point: Option<HolePoint>,
    pub(crate) edges: Vec<EdgeForm>,
    /// Platzierung „Aus Skizze“.
    pub(crate) points: Vec<(FeatureId, PointId)>,
    pub(crate) target: Option<HoleTarget>,
    pub(crate) flip: bool,
    pub(crate) values: HoleValues,
    /// Beteiligte Körper; die Operation ist immer Ausschneiden.
    choice: OpChoice,
    pub(crate) active: HoleField,
    /// Getroffene Körper, zuletzt aus der Vorschau geholt. Bis sie zu neuen Eingaben fertig ist,
    /// bleibt die alte Liste.
    touched: Vec<BodyRef>,
    /// Die Bohrachsen zur gewählten Lage ([`crate::hole_pick`]).
    pub(crate) axes: Option<AxesFor>,
    /// Fußpunkte der ersten Bohrung auf den Bezugskanten, zu `axes`.
    pub(crate) edge_feet: Vec<Option<planora_math::DVec3>>,
    /// Das Feld, wie es vor dem laufenden Zug am Griff war.
    pub(crate) grip_backup: Option<Num>,
    /// Die Meldung des letzten Anlegens, Übernehmens oder Klicks; sie gilt für `inputs`.
    pub(crate) error: Option<Msg>,
    inputs: Option<PreviewSpec>,
    /// Anzeigeeinheit der Texte.
    unit: DisplayUnit,
}

impl HoleForm {
    fn blank(state: &AppState) -> HoleForm {
        let scope = state.document.param_scope();
        let size = start_size(f64::from(state.camera().visible_extent()));
        HoleForm {
            editing: None,
            placement: HolePlacementKind::FromSketch,
            fresh: true,
            plane: None,
            point: None,
            edges: Vec::new(),
            points: Vec::new(),
            target: None,
            flip: false,
            values: HoleValues::new(&scope, size, &state.thread_library),
            choice: OpChoice::stored(BodyOp::Cut, false),
            active: HoleField::Points,
            touched: Vec::new(),
            axes: None,
            edge_feet: Vec::new(),
            grip_backup: None,
            error: None,
            inputs: None,
            unit: current_unit(),
        }
    }

    /// Fenster zum Anlegen mit den zuletzt benutzten Werten; die Lage kommt aus der Auswahl, wenn
    /// sie Skizzenpunkte oder eine ebene Fläche enthält.
    pub fn new_create(state: &AppState) -> HoleForm {
        let mut f = HoleForm::blank(state);
        if let Some(last) = state.hole_last.get() {
            f.values = last.reused(&state.document.param_scope(), &state.thread_library);
        }
        f.preselect(state);
        f
    }

    /// Fenster zum Bearbeiten der Bohrung `id` mit ihren gespeicherten Werten und Formeln;
    /// `None`, wenn `id` keine Bohrung ist.
    pub fn edit(state: &AppState, id: FeatureId) -> Option<HoleForm> {
        let feature = state.document.feature(id)?;
        let FeatureKind::Hole(h) = &feature.kind else {
            return None;
        };
        let scope = state.document.param_scope();
        let formulas = feature.formulas();
        let num = |key: FieldKey, v: f64| Num::new(key, v, formulas.get(&key).cloned(), &scope);
        let mut f = HoleForm::blank(state);
        f.set_placement_with(h.placement.clone(), &num);
        // Ein gelöschter Skizzenpunkt fällt beim Bearbeiten weg (Fusion-Messung A2).
        let there = |(s, p): &(FeatureId, PointId)| {
            let sketch = state.document.sketch_of(*s);
            sketch.is_some_and(|s| s.point_xyz(*p).is_ok())
        };
        f.points.retain(there);
        let v = &mut f.values;
        v.diameter = num(FieldKey::Durchmesser, h.diameter);
        v.clear_diameter = v.diameter.clone();
        match h.shape {
            HoleShape::Simple => {}
            HoleShape::Counterbore { diameter, depth } => {
                v.shape = HoleShapeKind::Counterbore;
                v.bore_diameter = num(FieldKey::SenkDurchmesser, diameter);
                v.bore_depth = num(FieldKey::SenkTiefe, depth);
            }
            HoleShape::Countersink { diameter, angle } => {
                v.shape = HoleShapeKind::Countersink;
                v.sink_diameter = num(FieldKey::SenkDurchmesser, diameter);
                v.sink_angle = num(FieldKey::SenkWinkel, angle);
            }
        }
        match h.tip_angle {
            Some(a) => v.tip = num(FieldKey::SpitzenWinkel, a),
            None => v.flat = true,
        }
        match &h.extent {
            HoleExtent::Distance(d) => v.depth = num(FieldKey::Tiefe, *d),
            HoleExtent::To { target } => {
                v.extent = HoleExtentKind::To;
                f.target = Some(target.clone());
            }
            HoleExtent::All => v.extent = HoleExtentKind::All,
        }
        match &h.tap {
            HoleTap::None => {}
            HoleTap::Clearance {
                standard,
                fastener,
                size,
                fit,
            } => {
                v.tap = HoleTapKind::Clearance;
                let screw = ClearanceChoice {
                    standard: *standard,
                    fastener: *fastener,
                    size: size.clone(),
                    fit: *fit,
                };
                v.set_stored_clearance(screw, &scope);
            }
            HoleTap::Tapped {
                thread,
                range,
                modeled,
            } => {
                v.tap = HoleTapKind::Tapped;
                let t = &mut v.thread;
                t.standard = thread.standard;
                t.designation = thread.designation.clone();
                t.class = thread.class.clone();
                t.right_handed = thread.right_handed;
                t.full = range.is_none();
                t.modeled = *modeled;
                t.stored = Some(thread.clone());
                if let Some(r) = range {
                    v.thread_length = num(FieldKey::GewindeLaenge, r.length);
                    v.thread_offset = num(FieldKey::GewindeVersatz, r.offset);
                }
            }
            HoleTap::Tapered {
                standard,
                designation,
                dims,
            } => {
                v.tap = HoleTapKind::Tapered;
                let t = &mut v.taper;
                t.standard = *standard;
                t.designation = designation.clone();
                t.stored = Some((*standard, designation.clone(), *dims));
            }
        }
        v.keep_sink();
        v.keep_depths();
        v.start(&scope);
        f.flip = h.flip;
        let stored = match &h.participants {
            Participants::Auto => None,
            Participants::Fixed(v) => Some(v.clone()),
        };
        f.choice = OpChoice::stored(BodyOp::Cut, stored.is_none());
        f.touched = state.document.consumed_by(id);
        f.editing = Some(Editing {
            id,
            name: feature.name.clone(),
            version: feature.version(),
            stored,
        });
        f.refresh(state);
        Some(f)
    }

    /// Die bearbeitete Bohrung (`None` beim Anlegen).
    pub fn editing(&self) -> Option<FeatureId> {
        self.editing.as_ref().map(|e| e.id)
    }

    pub fn title(&self) -> String {
        match &self.editing {
            Some(e) => tr!("edit-title", name = &e.name),
            None => tr!("hole-title"),
        }
    }

    /// Platz zum Abdocken; Anlegen und Bearbeiten sind nie zugleich offen und teilen ihn sich.
    pub fn dock_key(&self) -> &'static str {
        "hole"
    }

    pub fn window_id(&self) -> egui::Id {
        match &self.editing {
            Some(e) => egui::Id::unique(("feature_dialog", e.id)),
            None => egui::Id::unique(("create_dialog", "hole")),
        }
    }

    // ---- Lage -------------------------------------------------------------------------------

    pub fn placement_kind(&self) -> HolePlacementKind {
        self.placement
    }

    /// Wechselt die Platzierung; die Auswahl der anderen Art bleibt gemerkt.
    pub fn set_placement_kind(&mut self, k: HolePlacementKind) {
        self.placement = k;
        self.fresh = false;
        self.active = HoleField::Points;
    }

    /// Setzt die ganze Lage; Abstände der Bezugskanten ohne Formel.
    pub fn set_placement(&mut self, p: HolePlacement) {
        let scope = ParamScope::default();
        self.set_placement_with(p, &|key, v| Num::new(key, v, None, &scope));
    }

    fn set_placement_with(&mut self, p: HolePlacement, num: &dyn Fn(FieldKey, f64) -> Num) {
        self.fresh = false;
        match p {
            HolePlacement::AtPoint {
                plane,
                point,
                edges,
            } => {
                self.placement = HolePlacementKind::AtPoint;
                self.plane = Some(plane);
                self.point = Some(point);
                self.edges = edges
                    .into_iter()
                    .zip(EDGE_KEYS)
                    .map(|(e, key)| EdgeForm {
                        edge: e.edge,
                        distance: num(key, e.distance),
                        opposite: e.opposite,
                    })
                    .collect();
            }
            HolePlacement::FromSketch(points) => {
                self.placement = HolePlacementKind::FromSketch;
                self.points = points;
            }
        }
    }

    pub fn plane(&self) -> Option<&PlaneBase> {
        self.plane.as_ref()
    }

    pub fn point(&self) -> Option<&HolePoint> {
        self.point.as_ref()
    }

    pub fn sketch_points(&self) -> &[(FeatureId, PointId)] {
        &self.points
    }

    /// Nimmt eine Bezugskante auf; die dritte ersetzt die zweite samt deren Formel.
    pub fn add_edge(&mut self, state: &AppState, e: HoleEdge) {
        self.edges.truncate(EDGE_KEYS.len() - 1);
        let key = EDGE_KEYS[self.edges.len()];
        self.edges.push(EdgeForm {
            edge: e.edge,
            distance: Num::new(key, e.distance, None, &state.document.param_scope()),
            opposite: e.opposite,
        });
    }

    /// Nimmt die Bezugskante `i` weg; die zweite rückt mit Text und Formel auf.
    pub fn remove_edge(&mut self, i: usize) {
        if i < self.edges.len() {
            self.edges.remove(i);
            for (e, key) in self.edges.iter_mut().zip(EDGE_KEYS) {
                e.distance.key = key;
            }
        }
    }

    pub fn active(&self) -> HoleField {
        self.active
    }

    /// Bestimmt das Feld, das die nächsten Klicks bekommt.
    pub fn set_active(&mut self, f: HoleField) {
        self.active = f;
    }

    pub fn target(&self) -> Option<&HoleTarget> {
        self.target.as_ref()
    }

    pub fn set_target(&mut self, t: HoleTarget) {
        self.target = Some(t);
    }

    pub fn flip(&self) -> bool {
        self.flip
    }

    pub fn set_flip(&mut self, flip: bool) {
        self.flip = flip;
    }

    // ---- Arten und Maße ---------------------------------------------------------------------

    pub fn extent(&self) -> HoleExtentKind {
        self.values.extent
    }

    /// Wählt die Grenze; „Bis“ ohne Ziel wartet auf dessen Klick, sobald die Bohrung steht.
    pub fn set_extent(&mut self, e: HoleExtentKind) {
        self.values.extent = e;
        self.active = HoleField::Points;
        self.await_target();
    }

    /// Gibt den nächsten Klick dem Ziel, wenn „Bis“ noch keines hat und die Bohrung steht. Wie
    /// Fusion: Ohne Fläche und Punkt gilt der erste Klick der Bohrung.
    pub(crate) fn await_target(&mut self) {
        let placed = match self.placement {
            HolePlacementKind::AtPoint => self.plane.is_some() && self.point.is_some(),
            HolePlacementKind::FromSketch => !self.points.is_empty(),
        };
        let wants = self.values.extent == HoleExtentKind::To && self.target.is_none();
        if placed && wants && self.active == HoleField::Points {
            self.active = HoleField::Target;
        }
    }

    pub fn shape(&self) -> HoleShapeKind {
        self.values.shape
    }

    /// Wählt den Bohrungstyp; eine zylindrische Senkung gibt es nicht zum kegeligen Gewinde (wie
    /// Fusion).
    pub fn set_shape(&mut self, state: &AppState, s: HoleShapeKind) {
        let taper = self.values.tap == HoleTapKind::Tapered;
        if s == self.values.shape || taper && s == HoleShapeKind::Counterbore {
            return;
        }
        self.values.set_shape(s, &state.document.param_scope());
    }

    pub fn tap(&self) -> HoleTapKind {
        self.values.tap
    }

    /// Wählt den Gewindetyp ([`HoleValues::set_tap`]). Das kegelige Gewinde gibt es nicht zur
    /// zylindrischen Senkung.
    pub fn set_tap(&mut self, state: &AppState, t: HoleTapKind) {
        let v = &mut self.values;
        let bore = v.shape == HoleShapeKind::Counterbore;
        if t != v.tap && !(bore && t == HoleTapKind::Tapered) {
            v.set_tap(t, &state.document.param_scope());
        }
    }

    /// Wählt die Schraube des Durchgangslochs; Durchmesser und Senkmaße kommen aus der Norm,
    /// soweit sie die Maße hat. Den Bohrungstyp ändert sie nicht.
    pub fn set_clearance(
        &mut self,
        state: &AppState,
        standard: ClearanceStandard,
        fastener: Fastener,
        size: &str,
        fit: Fit,
    ) {
        let screw = ClearanceChoice {
            standard,
            fastener,
            size: size.to_string(),
            fit,
        };
        let scope = state.document.param_scope();
        self.values.set_clearance(screw, &scope);
    }

    /// Wechselt die Norm der Schraube; jede behält ihre letzte Wahl.
    pub fn set_clearance_standard(&mut self, state: &AppState, s: ClearanceStandard) {
        let scope = state.document.param_scope();
        self.values.set_clearance_standard(s, &scope);
    }

    /// Wechselt die Gewindenorm; jede behält ihre letzte Wahl.
    pub fn set_thread_standard(&mut self, s: ThreadStandard) {
        self.values.thread.set_standard(s);
    }

    pub fn set_right_handed(&mut self, right: bool) {
        self.values.thread.right_handed = right;
    }

    /// Gewinde über die ganze Tiefe statt mit Länge und Versatz.
    pub fn set_full_length(&mut self, full: bool) {
        self.values.thread.full = full;
    }

    /// Wechselt die Norm des kegeligen Gewindes; jede behält ihre letzte Wahl.
    pub fn set_taper_standard(&mut self, s: ThreadStandard) {
        self.values.taper.set_standard(s);
    }

    pub fn set_taper_size(&mut self, size: &str) {
        self.values.taper.set_size(size);
    }

    pub fn is_flat(&self) -> bool {
        self.values.flat
    }

    pub fn set_flat(&mut self, flat: bool) {
        self.values.flat = flat;
    }

    /// Setzt den Text eines Zahlenfelds wie getippt; `false`, wenn das Fenster das Feld nicht hat
    /// oder es grau ist.
    pub fn set_text(&mut self, key: FieldKey, text: &str) -> bool {
        if self.values.is_fixed(key) {
            return false;
        }
        if key == FieldKey::SenkDurchmesser && self.values.tap != HoleTapKind::Clearance {
            self.values.keep_sink();
        }
        match self.number_mut(key) {
            Some(n) => {
                n.text = text.to_string();
                true
            }
            None => false,
        }
    }

    /// Setzt einen Wert (mm oder Grad); er ersetzt die Formel (Griffe der Ansicht).
    pub fn set_value(&mut self, state: &AppState, key: FieldKey, v: f64) {
        if let Some(n) = self.number_mut(key) {
            n.set_value(v, &state.document.param_scope());
        }
    }

    /// Der Text eines Zahlenfelds.
    pub fn text(&self, key: FieldKey) -> Option<&str> {
        self.number(key).map(|n| n.text.as_str())
    }

    fn number(&self, key: FieldKey) -> Option<&Num> {
        match EDGE_KEYS.iter().position(|k| *k == key) {
            Some(i) => self.edges.get(i).map(|e| &e.distance),
            None => self.values.number(key),
        }
    }

    pub(crate) fn number_mut(&mut self, key: FieldKey) -> Option<&mut Num> {
        match EDGE_KEYS.iter().position(|k| *k == key) {
            Some(i) => self.edges.get_mut(i).map(|e| &mut e.distance),
            None => self.values.number_mut(key),
        }
    }

    /// Beim Bearbeiten: „Automatisch auswählen“ (`true`) oder die angehakten Körper.
    pub fn set_auto(&mut self, auto: bool) {
        self.choice.set_auto(auto);
    }

    /// Setzt das Häkchen am Körper `r` der Objekte zum Ausschneiden.
    pub fn set_body_checked(&mut self, r: BodyRef, on: bool) {
        self.choice.set_checked(r, on);
    }

    /// Die getroffenen, beim Bearbeiten dazu die gespeicherten Körper mit Häkchen.
    pub fn body_list(&self, state: &AppState) -> Vec<(BodyRef, bool)> {
        self.bodies(state).list(&state.document, &self.touched)
    }

    /// Die Körperwahl, wie sie jetzt eingestellt ist.
    fn bodies(&self, state: &AppState) -> HoleBodies {
        let editing = self.editing.as_ref();
        let stored = editing.and_then(|e| e.stored.clone());
        let choice = self.choice.clone();
        HoleBodies::new(&state.document, choice, editing.is_some(), stored)
    }

    // ---- Eingaben fürs Modell ---------------------------------------------------------------

    /// Die Eingaben mit automatischer Körperwahl (Grundlage für die getroffenen Körper).
    fn base_spec(&self, state: &AppState) -> Result<HoleSpec, Msg> {
        let scope = state.document.param_scope();
        let v = &self.values;
        let mut formulas = Formulas::new();
        let mut keep = |key: FieldKey, (value, formula): (f64, Option<String>)| {
            if let Some(f) = formula {
                formulas.insert(key, f);
            }
            value
        };
        let read = |n: &Num| n.read_as(&field_text(n.key), &scope);
        let placement = match self.placement {
            HolePlacementKind::AtPoint => {
                let plane = self.plane.clone();
                let plane = plane.ok_or_else(|| crate::msg!("hole-pick-face"))?;
                let point = self.point.clone();
                let point = point.ok_or_else(|| crate::msg!("hole-pick-point"))?;
                let mut edges = Vec::new();
                for e in &self.edges {
                    edges.push(HoleEdge {
                        edge: e.edge.clone(),
                        distance: keep(e.distance.key, read(&e.distance)?),
                        opposite: e.opposite,
                    });
                }
                HolePlacement::AtPoint {
                    plane,
                    point,
                    edges,
                }
            }
            HolePlacementKind::FromSketch if self.points.is_empty() => {
                return Err(crate::msg!("hole-error-no-point"));
            }
            HolePlacementKind::FromSketch => HolePlacement::FromSketch(self.points.clone()),
        };
        let mut value = |n: &Num| -> Result<f64, Msg> {
            // Graue Felder sperren nichts.
            let found = if v.is_fixed(n.key) {
                quiet_fixed(n, &scope)
            } else {
                read(n)?
            };
            Ok(keep(n.key, found))
        };
        let shape = match v.shape {
            HoleShapeKind::Simple => HoleShape::Simple,
            HoleShapeKind::Counterbore => HoleShape::Counterbore {
                diameter: value(&v.bore_diameter)?,
                depth: value(&v.bore_depth)?,
            },
            HoleShapeKind::Countersink => HoleShape::Countersink {
                diameter: value(&v.sink_diameter)?,
                angle: value(&v.sink_angle)?,
            },
        };
        let extent = match v.extent {
            HoleExtentKind::Distance => HoleExtent::Distance(value(&v.depth)?),
            HoleExtentKind::To => {
                let target = self.target.clone();
                HoleExtent::To {
                    target: target.ok_or_else(|| crate::msg!("hole-pick-target"))?,
                }
            }
            HoleExtentKind::All => HoleExtent::All,
        };
        // Bei Gewinden zählt der Durchmesser nicht; er bleibt für später gemerkt.
        let diameter = match v.tap {
            HoleTapKind::Simple | HoleTapKind::Clearance => value(v.bore())?,
            HoleTapKind::Tapped | HoleTapKind::Tapered => quiet_diameter(&v.diameter, &scope),
        };
        let tap = match v.tap {
            HoleTapKind::Simple => HoleTap::None,
            HoleTapKind::Clearance => HoleTap::Clearance {
                standard: v.clearance.standard,
                fastener: v.clearance.fastener,
                size: v.clearance.size.clone(),
                fit: v.clearance.fit,
            },
            HoleTapKind::Tapped => HoleTap::Tapped {
                thread: v.thread.spec()?,
                range: if v.thread.full {
                    None
                } else {
                    Some(ThreadRange {
                        length: value(&v.thread_length)?,
                        offset: value(&v.thread_offset)?,
                    })
                },
                modeled: v.thread.modeled,
            },
            HoleTapKind::Tapered => v.taper.tap()?,
        };
        let tip_angle = if v.flat {
            None
        } else if v.extent == HoleExtentKind::All {
            // Das Feld ist ausgeblendet: Sein Text sperrt nichts.
            Some(keep(v.tip.key, quiet_tip(&v.tip, &scope)))
        } else {
            Some(keep(v.tip.key, read(&v.tip)?))
        };
        let mut spec = HoleSpec {
            feature: HoleFeature {
                placement,
                shape,
                tap,
                diameter,
                tip_angle,
                extent,
                flip: self.flip,
                participants: Participants::Auto,
                kept: Vec::new(),
            },
            formulas,
        };
        // Nur Formeln der Felder, die die Bohrung hat (ein verborgenes Feld entfällt).
        let keys = field_keys(&spec.kind());
        spec.formulas.retain(|k, _| keys.contains(k));
        Ok(spec)
    }

    /// Die vollständigen Eingaben für [`AppState::create_hole`] bzw. [`AppState::apply_hole_edit`];
    /// sonst der Grund, warum es noch nicht geht. Die Körper stammen aus der letzten fertigen
    /// Vorschau; [`HoleForm::run`] sorgt vor dem Übernehmen dafür, dass sie zu den Eingaben passen.
    pub fn spec(&self, state: &AppState) -> Result<HoleSpec, Msg> {
        let mut spec = self.base_spec(state)?;
        let bodies = self.bodies(state);
        spec.feature.participants = bodies.participants(&state.document, &self.touched);
        Ok(spec)
    }

    /// Die Eingaben für die Vorschau: dieselbe Rechnung wie beim Anlegen bzw. Übernehmen. Die
    /// getroffenen Körper gehören nicht dazu, sie kommen erst heraus.
    pub(crate) fn preview_spec(&self, state: &AppState) -> Result<PreviewSpec, Msg> {
        Ok(PreviewSpec::Hole {
            spec: self.base_spec(state)?,
            bodies: Box::new(self.bodies(state)),
        })
    }

    /// Meldung zum Stand des Fensters: der Fehler der letzten Eingabe oder des letzten Anlegens
    /// bzw. Übernehmens, sonst der Grund, aus dem die Vorschau die Bohrung nicht rechnen kann (mit
    /// dem Namen des Felds).
    pub fn error(&self, state: &AppState) -> Option<String> {
        let own = self.error.as_ref().map(Msg::text);
        let preview = state.extrude_preview.as_ref();
        own.or_else(|| preview.and_then(|p| p.error()).map(str::to_string))
    }

    /// Wie viele spätere Schritte das Übernehmen umhängt (nur beim Bearbeiten).
    pub fn later_steps(&self, state: &AppState) -> usize {
        match (&self.editing, self.spec(state)) {
            (Some(e), Ok(spec)) => affected_later_steps_hole(state, e.id, &spec.feature),
            _ => 0,
        }
    }

    /// Zieht nach, was von den Eingaben abhängt: gemerkte Werte und, sobald die Vorschau sie
    /// kennt, die getroffenen Körper. Hier wird nichts geschnitten (jede Taste, jeder Klick und
    /// jeder Schritt eines Zugs kommt hier vorbei). Ob sich die Bohrung rechnen lässt, weiß die
    /// Vorschau.
    pub(crate) fn refresh(&mut self, state: &AppState) {
        let scope = state.document.param_scope();
        let numbers = self.values.numbers_mut().into_iter();
        for n in numbers.chain(self.edges.iter_mut().map(|e| &mut e.distance)) {
            if self.unit == current_unit() {
                commit(n, &scope);
            } else {
                // Der Text steht in der alten Einheit: aus dem gemerkten Wert neu schreiben.
                *n = Num::new(n.key, n.value, n.formula.take(), &scope);
            }
        }
        self.unit = current_unit();
        self.values.follow_hole(&scope);
        let inputs = self.preview_spec(state).ok();
        if let Some(PreviewSpec::Hole { spec, .. }) = &inputs
            && let Some(list) = self.known_touched(state, spec)
        {
            self.touched = list;
        }
        if self.inputs != inputs {
            self.error = None;
            self.inputs = inputs;
        }
    }

    /// Die getroffenen Körper zu `base`, wenn die Vorschau sie schon gerechnet hat.
    fn known_touched(&self, state: &AppState, base: &HoleSpec) -> Option<Vec<BodyRef>> {
        let p = state.extrude_preview.as_ref()?;
        p.touched(state, base, self.editing()).map(<[_]>::to_vec)
    }

    /// Was „Erzeugen“ bzw. „Übernehmen“ ausführt. Ist die Vorschau zu diesen Eingaben fertig, sagt
    /// sie, ob sich die Bohrung rechnen lässt und welche Körper sie trifft; sonst (Enter kam
    /// schneller) klärt das der Befehl selbst ([`HoleCommand::checked`]), im Hintergrund. So kommt
    /// nie eine fehlerhafte Bohrung ins Dokument, auch nicht beim Übernehmen.
    fn command(&self, state: &AppState) -> Result<HoleCommand, Msg> {
        let wanted = self.preview_spec(state)?;
        let editing = self.editing();
        let known = state.extrude_preview.as_ref();
        if let Some(v) = known.and_then(|p| p.verdict(state, &wanted, editing)) {
            v.map_err(Msg::Raw)?;
            return self.spec(state).map(HoleCommand::Ready);
        }
        let spec = self.base_spec(state)?;
        Ok(HoleCommand::Unchecked {
            known: self.known_touched(state, &spec),
            spec,
            bodies: Box::new(self.bodies(state)),
            touched: self.touched.clone(),
            outcome: Arc::default(),
        })
    }

    /// Rechnet die Vorschau noch aus, welche Körper die Bohrung trifft?
    fn bodies_pending(&self, state: &AppState) -> bool {
        let Ok(wanted) = self.preview_spec(state) else {
            return false;
        };
        let preview = state.extrude_preview.as_ref();
        preview.is_none_or(|p| p.awaits(state, &wanted, self.editing()))
    }

    /// Räumt auf, was das Fenster in der Ansicht hinterlässt (geschlossen).
    pub fn finish(state: &mut AppState) {
        ExtrudeForm::finish(state);
    }

    /// Legt die Bohrung an bzw. übernimmt die Bearbeitung; `true` bei Erfolg (das Fenster
    /// schließt), sonst steht der Grund im Fenster und in der Statuszeile.
    pub fn run(&mut self, state: &mut AppState) -> bool {
        self.refresh(state);
        state.message = None;
        let command = match self.command(state) {
            Ok(c) => c,
            Err(e) => {
                state.message = Some(e.text());
                self.error = Some(e);
                return false;
            }
        };
        let editing = self.editing.as_ref().map(|e| (e.id, e.version));
        let repicked = self.choice.repicked();
        let done = profile_pick_ui::finish_run(
            state,
            command,
            &mut self.error,
            editing,
            repicked,
            |st, c| {
                let spec = c.checked(st, None)?;
                st.create_hole(spec).map(|_| ())
            },
            |st, c, id, picked| {
                let spec = c.checked(st, Some(id))?;
                st.apply_hole_edit(id, spec, picked).map(|_| ())
            },
        );
        if done {
            self.done(state);
        }
        done
    }

    /// Nach dem Übernehmen: Die nächste neue Bohrung beginnt mit diesen Werten.
    fn done(&self, state: &AppState) {
        if self.editing.is_none() {
            state.hole_last.set(self.values.clone());
        }
    }

    // ---- Fenster ----------------------------------------------------------------------------

    /// Zeigt das Fenster; `true`, solange es offen bleiben soll.
    pub fn show(&mut self, ctx: &egui::Context, state: &mut AppState) -> bool {
        if let Some(e) = &self.editing
            && state.document.feature(e.id).is_none()
        {
            HoleForm::finish(state);
            return false;
        }
        if background::window_done(state, &mut self.error) {
            self.done(state);
            HoleForm::finish(state);
            return false;
        }
        // Rechnet der Befehl noch, ist das Fenster gesperrt ([`background`]).
        let busy = background::running(state);
        // Hat Esc in diesem Bild nur einen Zug am Griff abgebrochen, bleibt das Fenster offen.
        let esc_taken = state.hole_grip.as_ref().is_some_and(|g| g.esc_taken());
        if !busy {
            self.take_clicks(state);
            self.take_grip(state);
        }
        self.refresh(state);
        let later = self.later_steps(state);
        let bodies: Vec<(BodyRef, String, bool)> = self
            .body_list(state)
            .into_iter()
            .map(|(r, on)| (r, state.body_ref_name(r), on))
            .collect();
        let mut open = true;
        let (mut run, mut cancel) = (false, false);
        let mut rows = Rows::default();
        let st: &AppState = state;
        let scope = st.document.param_scope();
        // Breite nach Inhalt (wie „Drehen“): gemessen im vorigen Durchgang.
        let fit_id = self.window_id().with("breite-nach-inhalt");
        let size = ctx
            .data(|d| d.get_temp::<DialogSize>(fit_id))
            .unwrap_or(DialogSize::Normal);
        let mut used: f32 = 0.0;
        Dialog::new(self.title(), size)
            .dock_key("hole")
            .id(self.window_id())
            .open(&mut open)
            .show(ctx, |ui| {
                if busy {
                    ui.disable();
                }
                // Abgedockt läuft der Inhalt mehrmals je Bild: neu sammeln.
                rows = Rows::default();
                let editing = self.editing();
                let pending = self.bodies_pending(st);
                let grid = egui::Grid::new(("hole-grid", editing))
                    .num_columns(2)
                    .spacing([8.0, 6.0])
                    .show(ui, |ui| {
                        self.placement_rows(ui, st, &scope, &mut rows);
                        self.extent_rows(ui, st);
                        self.type_rows(ui, st);
                        self.tap_rows(ui, st, &scope, &mut rows);
                        self.size_rows(ui, &scope, &mut rows);
                    });
                used = grid.response.rect.width();
                let list = ui.scope(|ui| {
                    operation_ui::body_rows(
                        ui,
                        ("hole-bodies", editing),
                        editing.is_some(),
                        &mut self.choice,
                        &bodies,
                        pending,
                    );
                });
                used = used.max(list.response.rect.width());
                if let Some(hint) = names_hint(&scope) {
                    ui.add_space(4.0);
                    ui.weak(hint);
                }
                operation_ui::later_steps_note(ui, later);
                let inputs = self.spec(st);
                let ready = operation_ui::notes(
                    ui,
                    used,
                    operation_ui::Notes {
                        field_errors: &rows.errors,
                        inputs: inputs.as_ref().map(|_| ()),
                        problem: None,
                        own: self.error.as_ref(),
                        preview: st.extrude_preview.as_ref().and_then(|p| p.error()),
                    },
                );
                if let Some(text) = st.extrude_preview.as_ref().and_then(|p| p.warning()) {
                    let color = crate::mesh_body::warning_color(ui.visuals().dark_mode);
                    ui.colored_label(color, text);
                }
                ui.add_space(6.0);
                crate::dialog::button_row(ui, |ui| {
                    let label = if editing.is_some() {
                        tr!("tree-apply")
                    } else {
                        tr!("create-create")
                    };
                    if ui.add_enabled(ready, egui::Button::new(label)).clicked() {
                        run = true;
                    }
                    if ui.button(tr!("common-cancel")).clicked() {
                        cancel = true;
                    }
                    operation_ui::computing_note(ui, st);
                });
                // Wie in Fusion: Eingabe übernimmt (wenn bereit), Esc bricht ab, solange kein
                // Feld tippt.
                let (enter, esc) = crate::surface_project_dialog::keys(ui, ready);
                run |= enter || (rows.enter && ready);
                cancel |= esc && !esc_taken;
            });
        if used > 0.0 {
            let want = DialogSize::fit(used, ctx.global_style().visuals.dark_mode);
            if want != size {
                ctx.data_mut(|d| d.insert_temp(fit_id, want));
                ctx.request_discard("Bohrung: Breite nach Inhalt");
            }
        }
        self.publish(state);
        self.publish_grip(state);
        let was_busy = crate::extrude_preview::busy(state);
        self.sync_preview(state);
        crate::extrude_preview::request_frames(ctx, state, was_busy);
        if busy && open {
            if cancel {
                background::cancel(state);
            }
            return true;
        }
        if run {
            if self.run(state) {
                HoleForm::finish(state);
                return false;
            }
            return true;
        }
        let stays = open && !cancel;
        if !stays {
            HoleForm::finish(state);
            // Abbrechen beim Bearbeiten: Der Marker kehrt zurück.
            if let Some(id) = self.editing() {
                state.end_edit_of(id);
            }
        }
        stays
    }

    /// Auswahlfeld: ein Klick darauf macht es zum Feld, das Klicks bekommt.
    fn slot_row(&mut self, ui: &mut egui::Ui, label: String, text: Option<String>, f: HoleField) {
        self.slot_row_with(ui, label, text, f, None);
    }

    /// Wie [`HoleForm::slot_row`]; mit `clear` steht neben der Wahl ein Löschkreuz mit diesem Namen.
    /// `true`: Es wurde angeklickt.
    fn slot_row_with(
        &mut self,
        ui: &mut egui::Ui,
        label: String,
        text: Option<String>,
        f: HoleField,
        clear: Option<String>,
    ) -> bool {
        ui.label(label);
        let clear = clear.filter(|_| text.is_some());
        let text = text.unwrap_or_else(|| tr!("extrude-slot-empty"));
        let mut cleared = false;
        ui.horizontal(|ui| {
            let slot = ui.selectable_label(self.active == f, text);
            if slot.on_hover_text(tr!("extrude-slot-hint")).clicked() {
                self.active = f;
            }
            if let Some(name) = clear {
                cleared = crate::profile_pick_ui::clear_cross(ui, name);
            }
        });
        ui.end_row();
        cleared
    }

    fn placement_rows(
        &mut self,
        ui: &mut egui::Ui,
        state: &AppState,
        scope: &ParamScope,
        rows: &mut Rows,
    ) {
        ui.label(tr!("hole-placement"));
        let mut kind = self.placement;
        let hole = |i| Some(IconSource::Hole(i));
        if icon_combo(
            ui,
            ("hole-placement", self.editing()),
            &mut kind,
            &[
                (
                    HolePlacementKind::AtPoint,
                    hole(HoleIcon::AtPoint),
                    tr!("hole-placement-point"),
                ),
                (
                    HolePlacementKind::FromSketch,
                    hole(HoleIcon::FromSketch),
                    tr!("hole-placement-sketch"),
                ),
            ],
        ) {
            self.set_placement_kind(kind);
        }
        ui.end_row();
        if self.placement == HolePlacementKind::FromSketch {
            let n = self.points.len();
            let text = (n > 0).then(|| tr!("slot-picked", n = n));
            // Solange nichts gewählt ist, nimmt das Feld auch eine Fläche.
            let label = if n > 0 {
                tr!("hole-sketch-points")
            } else {
                tr!("hole-faces-or-points")
            };
            let clear = Some(tr!("slot-clear"));
            if self.slot_row_with(ui, label, text, HoleField::Points, clear) {
                self.points.clear();
                self.active = HoleField::Points;
                self.error = None;
            }
            return;
        }
        let plane = self.plane.clone().map(SlotValue::Base);
        let text = plane.map(|p| describe(state, &p));
        self.slot_row(ui, tr!("hole-face"), text, HoleField::Points);
        let text = self.point.as_ref().map(|p| point_text(state, p));
        self.slot_row(ui, tr!("hole-point"), text, HoleField::Points);
        let mut removed = None;
        for i in 0..self.edges.len() {
            let edge = SlotValue::Edge(AxisEdgeRef::Body(self.edges[i].edge.clone()));
            let label = tr!("hole-edge", n = i + 1);
            let text = Some(tr!("slot-picked", n = 1));
            let clear = Some(tr!("hole-edge-clear", edge = describe(state, &edge)));
            if self.slot_row_with(ui, label, text, HoleField::Edges, clear) {
                removed = Some(i);
            }
            let e = &mut self.edges[i];
            let key = e.distance.key;
            let label = field_text(key);
            ui.label(&label);
            let out = FormulaField::new(("hole-field", key), &mut e.distance.text, unit_of(key))
                .error_below(false)
                .label(&label)
                .show(ui, scope);
            rows.enter |= crate::dialog::left_with_enter(ui, &out.response);
            if let Some(error) = out.error {
                rows.errors
                    .push(tr!("field-error", label = &label, error = error));
            }
            ui.end_row();
        }
        if self.edges.len() < EDGE_KEYS.len() {
            self.slot_row(ui, tr!("hole-edges"), None, HoleField::Edges);
        }
        if let Some(i) = removed {
            self.remove_edge(i);
        }
    }

    fn extent_rows(&mut self, ui: &mut egui::Ui, state: &AppState) {
        ui.label(tr!("hole-extents"));
        let mut extent = self.values.extent;
        let icon = |i| Some(IconSource::Extrude(i));
        if icon_combo(
            ui,
            ("hole-extents", self.editing()),
            &mut extent,
            &[
                (
                    HoleExtentKind::Distance,
                    icon(ExtrudeIcon::ExtentDistance),
                    tr!("extrude-extent-distance"),
                ),
                (
                    HoleExtentKind::To,
                    icon(ExtrudeIcon::ExtentToObject),
                    tr!("hole-extent-to"),
                ),
                (
                    HoleExtentKind::All,
                    icon(ExtrudeIcon::ExtentAll),
                    tr!("extrude-extent-all"),
                ),
            ],
        ) {
            self.set_extent(extent);
        }
        ui.end_row();
        if self.values.extent == HoleExtentKind::To {
            let text = self.target.clone().map(|t| {
                let value = match t {
                    HoleTarget::Base(b) => SlotValue::Base(b),
                    HoleTarget::Point(p) => SlotValue::Point(p),
                };
                describe(state, &value)
            });
            self.slot_row(ui, tr!("revolve-target"), text, HoleField::Target);
        }
        // Bei „Bis“ gibt das Ziel die Richtung vor (wie Fusion).
        if self.values.extent != HoleExtentKind::To {
            ui.label("");
            ui.checkbox(&mut self.flip, tr!("hole-flip"));
            ui.end_row();
        }
    }

    /// Bohrungstyp, Gewindetyp und Bohrungspunkt.
    fn type_rows(&mut self, ui: &mut egui::Ui, state: &AppState) {
        let hole = |i| Some(IconSource::Hole(i));
        ui.label(tr!("hole-type"));
        let mut shape = self.values.shape;
        let tapered = self.values.tap == HoleTapKind::Tapered;
        if icon_combo_blocked(
            ui,
            ("hole-type", self.editing()),
            &mut shape,
            &[
                (
                    HoleShapeKind::Simple,
                    hole(HoleIcon::Simple),
                    tr!("hole-type-simple"),
                ),
                (
                    HoleShapeKind::Counterbore,
                    hole(HoleIcon::Counterbore),
                    tr!("hole-type-counterbore"),
                ),
                (
                    HoleShapeKind::Countersink,
                    hole(HoleIcon::Countersink),
                    tr!("hole-type-countersink"),
                ),
            ],
            |s| {
                (tapered && *s == HoleShapeKind::Counterbore)
                    .then(|| tr!("hole-taper-no-counterbore"))
            },
        ) {
            self.set_shape(state, shape);
        }
        ui.end_row();
        ui.label(tr!("hole-tap-type"));
        let mut tap = self.values.tap;
        let bore = self.values.shape == HoleShapeKind::Counterbore;
        if icon_combo_blocked(
            ui,
            ("hole-tap-type", self.editing()),
            &mut tap,
            &[
                (
                    HoleTapKind::Simple,
                    hole(HoleIcon::Plain),
                    tr!("hole-type-simple"),
                ),
                (
                    HoleTapKind::Clearance,
                    hole(HoleIcon::Clearance),
                    tr!("hole-tap-clearance"),
                ),
                (
                    HoleTapKind::Tapped,
                    hole(HoleIcon::Tapped),
                    tr!("hole-tap-tapped"),
                ),
                (
                    HoleTapKind::Tapered,
                    hole(HoleIcon::Tapered),
                    tr!("hole-tap-taper"),
                ),
            ],
            |t| (bore && *t == HoleTapKind::Tapered).then(|| tr!("hole-taper-no-counterbore")),
        ) {
            self.set_tap(state, tap);
        }
        ui.end_row();
        // Bei „Alle“ tritt die Spitze hinten aus: Sie ändert nichts.
        if self.values.extent == HoleExtentKind::All {
            return;
        }
        ui.label(tr!("hole-drill-point"));
        icon_combo(
            ui,
            ("hole-drill-point", self.editing()),
            &mut self.values.flat,
            &[
                (true, hole(HoleIcon::TipFlat), tr!("hole-point-flat")),
                (false, hole(HoleIcon::TipAngle), tr!("hole-point-angle")),
            ],
        );
        ui.end_row();
    }

    /// Die Felder zum Gewindetyp.
    fn tap_rows(
        &mut self,
        ui: &mut egui::Ui,
        state: &AppState,
        scope: &ParamScope,
        rows: &mut Rows,
    ) {
        match self.values.tap {
            HoleTapKind::Simple => {}
            HoleTapKind::Clearance => self.clearance_rows(ui, state),
            HoleTapKind::Tapped => self.thread_rows(ui, scope, rows),
            HoleTapKind::Tapered => self.taper_rows(ui),
        }
    }

    fn clearance_rows(&mut self, ui: &mut egui::Ui, state: &AppState) {
        let mut c = self.values.clearance.clone();
        let id = self.editing();
        ui.label(tr!("hole-standard"));
        let standards = [
            (ClearanceStandard::Iso, tr!("hole-clearance-iso")),
            (ClearanceStandard::Asme, tr!("hole-clearance-asme")),
        ];
        if combo(ui, ("hole-standard", id), &mut c.standard, &standards) {
            self.set_clearance_standard(state, c.standard);
            c = self.values.clearance.clone();
        }
        ui.end_row();
        ui.label(tr!("hole-fastener"));
        let iso = c.standard == ClearanceStandard::Iso;
        let mut heads = vec![
            (
                Fastener::SocketHead,
                if iso {
                    tr!("hole-fastener-socket-iso")
                } else {
                    tr!("hole-fastener-socket")
                },
            ),
            (
                Fastener::Countersunk,
                if iso {
                    tr!("hole-fastener-countersunk-iso")
                } else {
                    tr!("hole-fastener-countersunk")
                },
            ),
            (
                Fastener::HexHead,
                if iso {
                    tr!("hole-fastener-hex-iso")
                } else {
                    tr!("hole-fastener-hex")
                },
            ),
        ];
        // Eine unpassende Schraube aus der Datei bleibt sichtbar, bis der Nutzer etwas ändert.
        let now = c.fastener;
        heads.retain(|(f, _)| *f == now || fasteners(self.values.shape).contains(f));
        combo(ui, ("hole-fastener", id), &mut c.fastener, &heads);
        ui.end_row();
        ui.label(tr!("hole-size"));
        let sizes = || self.values.clearance_size_list();
        if let Some(size) = text_combo(ui, ("hole-size", id), &c.size, sizes) {
            c.size = size;
        }
        ui.end_row();
        ui.label(tr!("hole-fit"));
        let mut fits = vec![
            (Fit::Close, tr!("hole-fit-close")),
            (Fit::Normal, tr!("hole-fit-normal")),
            (Fit::Loose, tr!("hole-fit-loose")),
        ];
        let known = crate::hole_choice::fits(&c);
        fits.retain(|(f, _)| known.contains(f));
        combo(ui, ("hole-fit", id), &mut c.fit, &fits);
        ui.end_row();
        if c != self.values.clearance {
            self.set_clearance(state, c.standard, c.fastener, &c.size, c.fit);
        }
    }

    fn thread_rows(&mut self, ui: &mut egui::Ui, scope: &ParamScope, rows: &mut Rows) {
        let id = self.editing();
        let t = &self.values.thread;
        if let Some(s) = standard_row(ui, id, &tr!("hole-standard"), t.standard, t.standard_list())
        {
            self.set_thread_standard(s);
        }
        choice_rows(ui, id, &mut self.values.thread);
        ui.label("");
        ui.checkbox(&mut self.values.thread.full, tr!("hole-full-length"));
        ui.end_row();
        if !self.values.thread.full {
            rows.number(ui, &mut self.values.thread_length, scope);
            rows.number(ui, &mut self.values.thread_offset, scope);
        }
        modeled_row(ui, &mut self.values.thread.modeled);
    }

    fn taper_rows(&mut self, ui: &mut egui::Ui) {
        let id = self.editing();
        let t = self.values.taper.clone();
        if let Some(s) = standard_row(ui, id, &tr!("hole-standard"), t.standard, t.standard_list())
        {
            self.set_taper_standard(s);
        }
        ui.label(tr!("hole-size"));
        if let Some(size) = text_combo(ui, ("hole-size", id), &t.size(), || t.size_list()) {
            self.set_taper_size(&size);
        }
        ui.end_row();
        // Je Größe eine Bezeichnung: nichts zu wählen.
        ui.label(tr!("hole-designation"));
        ui.label(&t.designation);
        ui.end_row();
    }

    /// Tiefe, Durchmesser (bei Gewinden das Kernmaß), Senkung und Spitze. Beim Durchgang sind
    /// Durchmesser und Senkung grau und zeigen die Normmaße; ohne Normmaß ist die Senkung frei.
    fn size_rows(&mut self, ui: &mut egui::Ui, scope: &ParamScope, rows: &mut Rows) {
        let v = &mut self.values;
        if v.extent == HoleExtentKind::Distance {
            rows.number(ui, &mut v.depth, scope);
        }
        let core = |ui: &mut egui::Ui, label: String, d: Option<f64>| {
            ui.label(label);
            ui.label(d.map_or_else(|| "–".to_string(), fmt_len));
            ui.end_row();
        };
        match v.tap {
            HoleTapKind::Simple => rows.number(ui, &mut v.diameter, scope),
            HoleTapKind::Clearance => fixed_row(ui, &mut v.clear_diameter, scope),
            HoleTapKind::Tapped => {
                let minor = v.thread.spec().ok().map(|t| t.dims.minor);
                core(ui, tr!("hole-minor-diameter"), minor);
            }
            HoleTapKind::Tapered => {
                core(ui, tr!("hole-taper-drill"), v.taper.drill());
            }
        }
        let fixed = v.is_fixed(FieldKey::SenkDurchmesser);
        let sink = match v.shape {
            HoleShapeKind::Simple => None,
            HoleShapeKind::Counterbore => Some([&mut v.bore_diameter, &mut v.bore_depth]),
            HoleShapeKind::Countersink => Some([&mut v.sink_diameter, &mut v.sink_angle]),
        };
        for n in sink.into_iter().flatten() {
            if fixed {
                fixed_row(ui, n, scope);
            } else {
                rows.number(ui, n, scope);
            }
        }
        if !v.flat && v.extent != HoleExtentKind::All {
            rows.number(ui, &mut v.tip, scope);
        }
    }
}

/// Zeile eines grauen Zahlenfelds; ein Fehler darin sperrt nichts.
fn fixed_row(ui: &mut egui::Ui, n: &mut Num, scope: &ParamScope) {
    let label = field_text(n.key);
    ui.label(&label);
    FormulaField::new(("extrude-field", n.key), &mut n.text, unit_of(n.key))
        .enabled(false)
        .error_below(false)
        .label(&label)
        .show(ui, scope);
    ui.end_row();
}

/// Was die Zahlenzeilen eines Bilds melden.
#[derive(Default)]
struct Rows {
    errors: Vec<String>,
    /// Ein Feld wurde mit Enter verlassen.
    enter: bool,
}

impl Rows {
    fn number(&mut self, ui: &mut egui::Ui, n: &mut Num, scope: &ParamScope) {
        number_row(ui, n, scope, &mut self.errors, &mut self.enter);
    }
}

fn point_text(state: &AppState, p: &HolePoint) -> String {
    let value = match p {
        HolePoint::Free(_) => return tr!("hole-point-free"),
        HolePoint::At(p) => SlotValue::Point(p.clone()),
        HolePoint::Center(c) => crate::point_dialog::center_slot(c),
        HolePoint::EdgeMid(e) => SlotValue::Edge(AxisEdgeRef::Body(e.clone())),
    };
    describe(state, &value)
}

/// Zeilen der Eigenschaften einer Bohrung: Art, Gewinde oder Schraube und ihre Maße.
pub(crate) fn property_rows(state: &AppState, h: &HoleFeature) -> Vec<(String, String)> {
    let mut rows = Vec::new();
    if let HolePlacement::FromSketch(points) = &h.placement {
        rows.push((tr!("hole-sketch-points"), points.len().to_string()));
    }
    let shape = match h.shape {
        HoleShape::Simple => tr!("hole-type-simple"),
        HoleShape::Counterbore { .. } => tr!("hole-type-counterbore"),
        HoleShape::Countersink { .. } => tr!("hole-type-countersink"),
    };
    rows.push((tr!("hole-type"), shape));
    match &h.tap {
        HoleTap::None => {}
        HoleTap::Clearance { size, .. } => rows.push((tr!("hole-tap-clearance"), size.clone())),
        HoleTap::Tapped {
            thread, modeled, ..
        } => {
            let text = format!("{} {}", thread.designation, thread.class);
            rows.push((tr!("hole-tap-tapped"), text.trim_end().to_string()));
            rows.push(crate::face_edit_info::modeled_line(*modeled));
            rows.push((tr!("hole-minor-diameter"), fmt_len(thread.dims.minor)));
        }
        HoleTap::Tapered {
            designation, dims, ..
        } => {
            rows.push((tr!("hole-tap-taper"), designation.clone()));
            rows.push((tr!("hole-taper-drill"), fmt_len(dims.drill)));
        }
    }
    match &h.extent {
        HoleExtent::Distance(_) => {}
        HoleExtent::To { target } => {
            let value = match target.clone() {
                HoleTarget::Base(b) => SlotValue::Base(b),
                HoleTarget::Point(p) => SlotValue::Point(p),
            };
            rows.push((tr!("revolve-target"), describe(state, &value)));
        }
        HoleExtent::All => rows.push((tr!("hole-extents"), tr!("extrude-extent-all"))),
    }
    let kind = FeatureKind::Hole(Box::new(h.clone()));
    for key in field_keys(&kind) {
        if let Some(v) = planora_feature::field_value(&kind, key) {
            let text = match unit_of(key) {
                planora_feature::ParamUnit::Angle => {
                    format!("{} °", crate::sketch_view::format_number(v, 2))
                }
                _ => fmt_len(v),
            };
            rows.push((field_text(key), text));
        }
    }
    rows
}
