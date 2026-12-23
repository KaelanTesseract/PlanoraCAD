//! Fenster „Bohrung“ zum Anlegen und Bearbeiten (TP 11, Spec §3 und §6), gebaut wie „Drehen“
//! ([`crate::revolve_dialog`]): Platzierung, Grenzen, Bohrungstyp, Gewindetyp und Bohrungspunkt mit
//! ihren Maßen, dazu die Körper zum Ausschneiden. Angelegt und übernommen wird über
//! [`AppState::create_hole`] und [`AppState::apply_hole_edit`], je ein Rückgängig-Schritt; Abbrechen
//! ändert nichts. Die Maße starten mit den zuletzt benutzten Werten der Sitzung
//! ([`AppState::hole_last`]).
//!
//! Gewinde und kegelige Gewinde aus einer Datei, die die Bibliothek nicht kennt, stehen mit ihrem
//! gespeicherten Text im Fenster und behalten ihre Maße, solange niemand sie ändert.

use crate::dialog::{Dialog, DialogSize};
use crate::extrude_dialog::{ExtrudeForm, Num, label_of, number_row, unit_of};
use crate::formula_field::{FormulaField, names_hint};
use crate::hole_state::{
    HoleSpec, affected_later_steps_hole, default_class, hole_on_copy, named_error, propose,
    propose_clearance, size_of, thread_classes, thread_designations, thread_sizes,
};
use crate::icons::{ExtrudeIcon, HoleIcon, IconSource};
use crate::msg::Msg;
use crate::operation_ui::{self, OpChoice, combo, icon_combo, icon_combo_blocked};
use crate::plane_dialog::{SlotValue, describe};
use crate::profile_pick_ui;
use crate::state::AppState;
use planora_feature::clearance::{ClearanceStandard, Fastener, Fit, clearance, clearance_sizes};
use planora_feature::planes::PlaneBase;
use planora_feature::thread_library::{TaperDims, ThreadStandard, standards};
use planora_feature::{
    AxisEdgeRef, BodyOp, BodyRef, FeatureId, FeatureKind, FieldKey, Formulas, HoleEdge, HoleExtent,
    HoleFeature, HolePlacement, HolePoint, HoleShape, HoleTap, HoleTarget, ParamScope,
    Participants, ThreadRange, ThreadSpec, field_keys,
};
use planora_i18n::{DisplayUnit, current_unit, fmt_len, tr};
use planora_sketch::model::PointId;

/// Vorgaben beim ersten Öffnen der Sitzung (Spec §6): Maße in mm, Winkel in Grad.
pub const DEFAULT_DIAMETER: f64 = 10.0;
pub const DEFAULT_DEPTH: f64 = 20.0;
pub const DEFAULT_TIP_ANGLE: f64 = 118.0;
pub const DEFAULT_THREAD_LENGTH: f64 = 10.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HolePlacementKind {
    AtPoint,
    FromSketch,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HoleExtentKind {
    Distance,
    To,
    All,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HoleShapeKind {
    Simple,
    Counterbore,
    Countersink,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HoleTapKind {
    Simple,
    Clearance,
    Tapped,
    Tapered,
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

#[derive(Clone, Debug, PartialEq)]
struct ClearanceChoice {
    standard: ClearanceStandard,
    fastener: Fastener,
    size: String,
    fit: Fit,
}

#[derive(Clone, Debug, PartialEq)]
struct ThreadChoice {
    standard: ThreadStandard,
    designation: String,
    class: String,
    right_handed: bool,
    /// Volle Länge statt Länge und Versatz.
    full: bool,
    /// Das gespeicherte Gewinde: Seine Maße gelten, solange die Wahl dieselbe ist.
    stored: Option<ThreadSpec>,
}

#[derive(Clone, Debug, PartialEq)]
struct TaperChoice {
    standard: ThreadStandard,
    designation: String,
    /// Wie [`ThreadChoice::stored`].
    stored: Option<(ThreadStandard, String, TaperDims)>,
}

/// Größe zur Bezeichnung; eine unbekannte Bezeichnung steht selbst da.
fn size_text(s: ThreadStandard, designation: &str) -> String {
    size_of(s, designation).map_or_else(|| designation.to_string(), |z| z.label.to_string())
}

impl ThreadChoice {
    /// Die Größe, deren Nennmaß `diameter` am nächsten liegt; ohne Vorschlag bleibt die Wahl.
    fn propose(&mut self, diameter: f64) {
        if let Some((_, d)) = propose(self.standard, diameter) {
            self.set_designation(d);
        }
    }

    /// Wählt die Bezeichnung; die Klasse bleibt, wenn es sie dort gibt, sonst gilt die übliche.
    fn set_designation(&mut self, d: String) {
        if !thread_classes(self.standard, &d).contains(&self.class.as_str())
            && let Some(c) = default_class(self.standard, &d)
        {
            self.class = c;
        }
        self.designation = d;
    }

    /// Nenndurchmesser der Wahl.
    fn nominal(&self) -> f64 {
        match (size_of(self.standard, &self.designation), &self.stored) {
            (Some(z), _) => z.nominal,
            (None, Some(t)) => t.dims.major,
            (None, None) => DEFAULT_DIAMETER,
        }
    }

    fn spec(&self) -> Result<ThreadSpec, Msg> {
        if let Some(t) = &self.stored
            && (t.standard, &t.designation, &t.class)
                == (self.standard, &self.designation, &self.class)
        {
            return Ok(ThreadSpec {
                right_handed: self.right_handed,
                ..t.clone()
            });
        }
        ThreadSpec::from_library(
            self.standard,
            &self.designation,
            &self.class,
            self.right_handed,
        )
        .map_err(|e| Msg::Raw(e.to_string()))
    }
}

impl TaperChoice {
    fn propose(&mut self, diameter: f64) {
        if let Some((_, d)) = propose(self.standard, diameter) {
            self.designation = d;
        }
    }

    fn nominal(&self) -> f64 {
        match (size_of(self.standard, &self.designation), &self.stored) {
            (Some(z), _) => z.nominal,
            (None, Some((_, _, dims))) => dims.drill,
            (None, None) => DEFAULT_DIAMETER,
        }
    }

    fn tap(&self) -> Result<HoleTap, Msg> {
        if let Some((standard, designation, dims)) = &self.stored
            && (standard, designation) == (&self.standard, &self.designation)
        {
            return Ok(HoleTap::Tapered {
                standard: *standard,
                designation: designation.clone(),
                dims: *dims,
            });
        }
        HoleTap::tapered(self.standard, &self.designation).map_err(|e| Msg::Raw(e.to_string()))
    }
}

/// Die Eingaben ohne die Lage. Was das Fenster zuletzt anlegte, bleibt für das nächste Öffnen in
/// [`AppState::hole_last`].
#[derive(Clone, Debug, PartialEq)]
pub struct HoleValues {
    shape: HoleShapeKind,
    tap: HoleTapKind,
    extent: HoleExtentKind,
    diameter: Num,
    depth: Num,
    /// Versatz am Ziel von „Bis“.
    target_offset: Num,
    /// Zylindrische Senkung.
    bore_diameter: Num,
    bore_depth: Num,
    /// Konische Senkung.
    sink_diameter: Num,
    sink_angle: Num,
    flat: bool,
    tip: Num,
    thread_length: Num,
    thread_offset: Num,
    clearance: ClearanceChoice,
    thread: ThreadChoice,
    taper: TaperChoice,
}

impl HoleValues {
    fn new(scope: &ParamScope) -> HoleValues {
        let num = |key, v| Num::new(key, v, None, scope);
        let sinks = |f| clearance(ClearanceStandard::Iso, f, "M10", Fit::Normal);
        // Senkmaße einer M10-Schraube, passend zu Ø 10; Fusions Vorgabe ist nicht gemessen.
        let bore = sinks(Fastener::SocketHead).and_then(|c| c.counterbore);
        let sink = sinks(Fastener::Countersunk).and_then(|c| c.countersink);
        let (bore_d, bore_t) = bore.unwrap_or((2.0 * DEFAULT_DIAMETER, 0.5 * DEFAULT_DEPTH));
        let (sink_d, sink_a) = sink.unwrap_or((2.0 * DEFAULT_DIAMETER, 90.0));
        let mut thread = ThreadChoice {
            standard: ThreadStandard::IsoMetric,
            designation: String::new(),
            class: String::new(),
            right_handed: true,
            full: false,
            stored: None,
        };
        thread.propose(DEFAULT_DIAMETER);
        let mut taper = TaperChoice {
            standard: ThreadStandard::Npt,
            designation: String::new(),
            stored: None,
        };
        taper.propose(DEFAULT_DIAMETER);
        HoleValues {
            shape: HoleShapeKind::Simple,
            tap: HoleTapKind::Simple,
            extent: HoleExtentKind::Distance,
            diameter: num(FieldKey::Durchmesser, DEFAULT_DIAMETER),
            depth: num(FieldKey::Tiefe, DEFAULT_DEPTH),
            target_offset: num(FieldKey::ZielVersatz, 0.0),
            bore_diameter: num(FieldKey::SenkDurchmesser, bore_d),
            bore_depth: num(FieldKey::SenkTiefe, bore_t),
            sink_diameter: num(FieldKey::SenkDurchmesser, sink_d),
            sink_angle: num(FieldKey::SenkWinkel, sink_a),
            flat: false,
            tip: num(FieldKey::SpitzenWinkel, DEFAULT_TIP_ANGLE),
            thread_length: num(FieldKey::GewindeLaenge, DEFAULT_THREAD_LENGTH),
            thread_offset: num(FieldKey::GewindeVersatz, 0.0),
            clearance: ClearanceChoice {
                standard: ClearanceStandard::Iso,
                fastener: Fastener::SocketHead,
                size: "M10".into(),
                fit: Fit::Normal,
            },
            thread,
            taper,
        }
    }

    fn numbers_mut(&mut self) -> [&mut Num; 10] {
        [
            &mut self.diameter,
            &mut self.depth,
            &mut self.target_offset,
            &mut self.bore_diameter,
            &mut self.bore_depth,
            &mut self.sink_diameter,
            &mut self.sink_angle,
            &mut self.tip,
            &mut self.thread_length,
            &mut self.thread_offset,
        ]
    }

    /// Dieselben Werte für ein neues Fenster: Zahlen statt Formeln, kein Ziel.
    fn reused(mut self, scope: &ParamScope) -> HoleValues {
        for n in self.numbers_mut() {
            n.set_value(n.value, scope);
        }
        self.target_offset.set_value(0.0, scope);
        if self.extent == HoleExtentKind::To {
            self.extent = HoleExtentKind::Distance;
        }
        self
    }

    fn number(&self, key: FieldKey) -> Option<&Num> {
        Some(match key {
            FieldKey::Durchmesser => &self.diameter,
            FieldKey::Tiefe => &self.depth,
            FieldKey::ZielVersatz => &self.target_offset,
            FieldKey::SenkDurchmesser if self.shape == HoleShapeKind::Countersink => {
                &self.sink_diameter
            }
            FieldKey::SenkDurchmesser => &self.bore_diameter,
            FieldKey::SenkTiefe => &self.bore_depth,
            FieldKey::SenkWinkel => &self.sink_angle,
            FieldKey::SpitzenWinkel => &self.tip,
            FieldKey::GewindeLaenge => &self.thread_length,
            FieldKey::GewindeVersatz => &self.thread_offset,
            _ => return None,
        })
    }

    fn number_mut(&mut self, key: FieldKey) -> Option<&mut Num> {
        // Dieselbe Zuordnung wie `number`: das Feld an seiner Adresse wiederfinden.
        let at: *const Num = self.number(key)?;
        self.numbers_mut()
            .into_iter()
            .find(|n| std::ptr::eq::<Num>(&**n, at))
    }
}

/// Wert und Formel eines Felds, das gerade nicht zählt: ein unlesbarer Text sperrt nichts, der
/// letzte gültige Stand bleibt.
fn quiet(n: &Num, scope: &ParamScope) -> (f64, Option<String>) {
    n.read(scope).unwrap_or((n.value, n.formula.clone()))
}

/// Wie [`quiet`] für den Winkel der Spitze bei „Alle“: auch ein Wert außerhalb des Bereichs.
fn quiet_tip(n: &Num, scope: &ParamScope) -> (f64, Option<String>) {
    match n.read(scope) {
        Ok(read) if tip_valid(read.0) => read,
        _ => (n.value, n.formula.clone()),
    }
}

fn tip_valid(v: f64) -> bool {
    v > 0.0 && v < 180.0
}

/// Merkt den gültig gelesenen Stand des Felds. Der Text bleibt; er ergibt danach dasselbe.
fn commit(n: &mut Num, scope: &ParamScope) {
    if let Ok((v, f)) = n.read(scope)
        && (n.key != FieldKey::SpitzenWinkel || tip_valid(v))
    {
        n.value = v;
        n.formula = f;
    }
}

/// Bezeichnung eines Zahlenfelds; die Abstände zählen nach der Stelle der Bezugskante.
fn field_text(key: FieldKey) -> String {
    match key {
        FieldKey::Abstand1 => tr!("blend-field-distance-1"),
        FieldKey::Abstand2 => tr!("blend-field-distance-2"),
        _ => label_of(key),
    }
}

/// Eine Bezugskante mit ihrem Abstandsfeld.
#[derive(Clone, Debug, PartialEq)]
struct EdgeForm {
    edge: planora_feature::EdgeRef,
    distance: Num,
    opposite: bool,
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

/// Berechnete Meldung zu den Eingaben und der Stand, zu dem sie gehört.
#[derive(Clone, Debug, PartialEq)]
struct Checked {
    key: (FeatureKind, Formulas, Vec<BodyRef>, u64),
    error: Option<String>,
}

/// Das Fenster „Bohrung“.
#[derive(Clone, Debug, PartialEq)]
pub struct HoleForm {
    editing: Option<Editing>,
    placement: HolePlacementKind,
    /// Platzierung „An Punkt“.
    plane: Option<PlaneBase>,
    point: Option<HolePoint>,
    edges: Vec<EdgeForm>,
    /// Platzierung „Aus Skizze“.
    points: Vec<(FeatureId, PointId)>,
    target: Option<HoleTarget>,
    flip: bool,
    values: HoleValues,
    /// Beteiligte Körper; die Operation ist immer Ausschneiden.
    choice: OpChoice,
    active: HoleField,
    /// Getroffene Körper und der Stand (Bohrung, Modell), zu dem sie gehören.
    touched: Vec<BodyRef>,
    touch: Option<((FeatureKind, u64), Option<String>)>,
    checked: Option<Checked>,
    /// Die Meldung des letzten Anlegens bzw. Übernehmens; sie gilt für `inputs`.
    error: Option<Msg>,
    inputs: Option<HoleSpec>,
    /// Anzeigeeinheit der Texte.
    unit: DisplayUnit,
}

impl HoleForm {
    fn blank(state: &AppState) -> HoleForm {
        let scope = state.document.param_scope();
        HoleForm {
            editing: None,
            placement: HolePlacementKind::AtPoint,
            plane: None,
            point: None,
            edges: Vec::new(),
            points: Vec::new(),
            target: None,
            flip: false,
            values: HoleValues::new(&scope),
            choice: OpChoice::stored(BodyOp::Cut, false),
            active: HoleField::Points,
            touched: Vec::new(),
            touch: None,
            checked: None,
            error: None,
            inputs: None,
            unit: current_unit(),
        }
    }

    /// Fenster zum Anlegen mit den zuletzt benutzten Werten; die Lage ist noch leer.
    pub fn new_create(state: &AppState) -> HoleForm {
        let mut f = HoleForm::blank(state);
        if let Some(last) = &state.hole_last {
            f.values = last.clone().reused(&state.document.param_scope());
        }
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
        let v = &mut f.values;
        v.diameter = num(FieldKey::Durchmesser, h.diameter);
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
            HoleExtent::To { target, offset } => {
                v.extent = HoleExtentKind::To;
                v.target_offset = num(FieldKey::ZielVersatz, *offset);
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
                v.clearance = ClearanceChoice {
                    standard: *standard,
                    fastener: *fastener,
                    size: size.clone(),
                    fit: *fit,
                };
            }
            HoleTap::Tapped { thread, range } => {
                v.tap = HoleTapKind::Tapped;
                v.thread = ThreadChoice {
                    standard: thread.standard,
                    designation: thread.designation.clone(),
                    class: thread.class.clone(),
                    right_handed: thread.right_handed,
                    full: range.is_none(),
                    stored: Some(thread.clone()),
                };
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
                v.taper = TaperChoice {
                    standard: *standard,
                    designation: designation.clone(),
                    stored: Some((*standard, designation.clone(), *dims)),
                };
            }
        }
        f.flip = h.flip;
        let stored = match &h.participants {
            Participants::Auto => None,
            Participants::Fixed(v) => Some(v.clone()),
        };
        f.choice = OpChoice::stored(BodyOp::Cut, stored.is_none());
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
        self.active = HoleField::Points;
    }

    /// Setzt die ganze Lage; Abstände der Bezugskanten ohne Formel.
    pub fn set_placement(&mut self, p: HolePlacement) {
        let scope = ParamScope::default();
        self.set_placement_with(p, &|key, v| Num::new(key, v, None, &scope));
    }

    fn set_placement_with(&mut self, p: HolePlacement, num: &dyn Fn(FieldKey, f64) -> Num) {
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

    /// Wählt die Grenze; „Bis“ ohne Ziel wartet auf dessen Klick.
    pub fn set_extent(&mut self, e: HoleExtentKind) {
        self.values.extent = e;
        self.active = if e == HoleExtentKind::To && self.target.is_none() {
            HoleField::Target
        } else {
            HoleField::Points
        };
    }

    pub fn shape(&self) -> HoleShapeKind {
        self.values.shape
    }

    /// Wählt den Bohrungstyp; eine zylindrische Senkung gibt es nicht zum kegeligen Gewinde (wie
    /// Fusion). Eine Senkung, die nicht größer als die Bohrung ist, beginnt doppelt so groß.
    pub fn set_shape(&mut self, state: &AppState, s: HoleShapeKind) {
        let taper = self.values.tap == HoleTapKind::Tapered;
        if s == self.values.shape || taper && s == HoleShapeKind::Counterbore {
            return;
        }
        self.values.shape = s;
        let scope = state.document.param_scope();
        let bore = self.drill_diameter(&scope);
        if s != HoleShapeKind::Simple
            && let Some(n) = self.values.number_mut(FieldKey::SenkDurchmesser)
            && quiet(n, &scope).0 <= bore
        {
            n.set_value(2.0 * bore, &scope);
        }
    }

    pub fn tap(&self) -> HoleTapKind {
        self.values.tap
    }

    /// Wählt den Gewindetyp und schlägt die Größe vor, deren Nenndurchmesser dem jetzigen am
    /// nächsten liegt (wie Fusion). Das kegelige Gewinde gibt es nicht zur zylindrischen Senkung.
    pub fn set_tap(&mut self, state: &AppState, t: HoleTapKind) {
        let v = &mut self.values;
        let bore = v.shape == HoleShapeKind::Counterbore;
        if t == v.tap || bore && t == HoleTapKind::Tapered {
            return;
        }
        let nominal = match v.tap {
            HoleTapKind::Simple | HoleTapKind::Clearance => {
                quiet(&v.diameter, &state.document.param_scope()).0
            }
            HoleTapKind::Tapped => v.thread.nominal(),
            HoleTapKind::Tapered => v.taper.nominal(),
        };
        v.tap = t;
        match t {
            HoleTapKind::Simple => {}
            HoleTapKind::Tapped => v.thread.propose(nominal),
            HoleTapKind::Tapered => v.taper.propose(nominal),
            HoleTapKind::Clearance => {
                let c = v.clearance.clone();
                let size = propose_clearance(c.standard, c.fastener, nominal);
                let size = size.map_or(c.size, str::to_string);
                self.set_clearance(state, c.standard, c.fastener, &size, c.fit);
            }
        }
    }

    /// Durchmesser, den die Eingaben bohren.
    fn drill_diameter(&self, scope: &ParamScope) -> f64 {
        let v = &self.values;
        let threaded = match v.tap {
            HoleTapKind::Simple | HoleTapKind::Clearance => None,
            HoleTapKind::Tapped => v.thread.spec().ok().map(|t| t.dims.minor),
            HoleTapKind::Tapered => match v.taper.tap() {
                Ok(HoleTap::Tapered { dims, .. }) => Some(dims.drill),
                _ => None,
            },
        };
        threaded.unwrap_or_else(|| quiet(&v.diameter, scope).0)
    }

    /// Wählt die Schraube des Durchgangslochs und füllt Durchmesser und, soweit belegt, die Maße
    /// der Senkung vor; ohne belegtes Maß bleibt die Senkung. Den Bohrungstyp ändert sie nicht.
    pub fn set_clearance(
        &mut self,
        state: &AppState,
        standard: ClearanceStandard,
        fastener: Fastener,
        size: &str,
        fit: Fit,
    ) {
        let scope = state.document.param_scope();
        let v = &mut self.values;
        v.clearance = ClearanceChoice {
            standard,
            fastener,
            size: size.to_string(),
            fit,
        };
        let Some(dims) = clearance(standard, fastener, size, fit) else {
            return;
        };
        v.diameter.set_value(dims.diameter, &scope);
        if let Some((diameter, depth)) = dims.counterbore {
            v.bore_diameter.set_value(diameter, &scope);
            v.bore_depth.set_value(depth, &scope);
        }
        if let Some((diameter, angle)) = dims.countersink {
            v.sink_diameter.set_value(diameter, &scope);
            v.sink_angle.set_value(angle, &scope);
        }
    }

    /// Wechselt die Gewindenorm und schlägt darin die nächste Größe vor.
    pub fn set_thread_standard(&mut self, s: ThreadStandard) {
        let t = &mut self.values.thread;
        if t.standard != s {
            let nominal = t.nominal();
            t.standard = s;
            t.propose(nominal);
        }
    }

    /// Wählt die Größe mit ihrem Regelgewinde.
    pub fn set_thread_size(&mut self, size: &str) {
        let t = &mut self.values.thread;
        if let Some(d) = thread_designations(t.standard, size).into_iter().next() {
            t.set_designation(d);
        }
    }

    pub fn set_thread_designation(&mut self, d: &str) {
        self.values.thread.set_designation(d.to_string());
    }

    pub fn set_thread_class(&mut self, c: &str) {
        self.values.thread.class = c.to_string();
    }

    pub fn set_right_handed(&mut self, right: bool) {
        self.values.thread.right_handed = right;
    }

    /// Gewinde über die ganze Tiefe statt mit Länge und Versatz.
    pub fn set_full_length(&mut self, full: bool) {
        self.values.thread.full = full;
    }

    /// Wechselt die Norm des kegeligen Gewindes und schlägt darin die nächste Größe vor.
    pub fn set_taper_standard(&mut self, s: ThreadStandard) {
        let t = &mut self.values.taper;
        if t.standard != s {
            let nominal = t.nominal();
            t.standard = s;
            t.propose(nominal);
        }
    }

    pub fn set_taper_size(&mut self, size: &str) {
        let t = &mut self.values.taper;
        if let Some(d) = thread_designations(t.standard, size).into_iter().next() {
            t.designation = d;
        }
    }

    pub fn is_flat(&self) -> bool {
        self.values.flat
    }

    pub fn set_flat(&mut self, flat: bool) {
        self.values.flat = flat;
    }

    /// Setzt den Text eines Zahlenfelds wie getippt; `false`, wenn das Fenster das Feld nicht hat.
    pub fn set_text(&mut self, key: FieldKey, text: &str) -> bool {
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

    fn number_mut(&mut self, key: FieldKey) -> Option<&mut Num> {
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
        let stored = self.editing.as_ref().and_then(|e| e.stored.as_deref());
        self.choice.list(state, stored, &self.touched)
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
        let mut value = |n: &Num| -> Result<f64, Msg> { Ok(keep(n.key, read(n)?)) };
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
                    offset: value(&v.target_offset)?,
                }
            }
            HoleExtentKind::All => HoleExtent::All,
        };
        // Bei Gewinden zählt der Durchmesser nicht; er bleibt für später gemerkt.
        let diameter = match v.tap {
            HoleTapKind::Simple | HoleTapKind::Clearance => value(&v.diameter)?,
            HoleTapKind::Tapped | HoleTapKind::Tapered => quiet(&v.diameter, &scope).0,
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
            },
            HoleTapKind::Tapered => v.taper.tap()?,
        };
        let tip_angle = if v.flat {
            None
        } else if v.extent == HoleExtentKind::All {
            // Das Feld ist grau: Sein Text sperrt nichts.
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
            },
            formulas,
        };
        // Nur Formeln der Felder, die die Bohrung hat (ein verborgenes Feld entfällt).
        let keys = field_keys(&spec.kind());
        spec.formulas.retain(|k, _| keys.contains(k));
        Ok(spec)
    }

    /// Die vollständigen Eingaben für [`AppState::create_hole`] bzw. [`AppState::apply_hole_edit`];
    /// sonst der Grund, warum es noch nicht geht.
    pub fn spec(&self, state: &AppState) -> Result<HoleSpec, Msg> {
        let mut spec = self.base_spec(state)?;
        spec.feature.participants = self.participants(state);
        Ok(spec)
    }

    /// Angehakte Körper. Stehen beim Anlegen alle Haken wie vorgegeben, gilt die Regel von
    /// [`planora_feature::default_participants`]: automatisch, solange kein ausgeblendeter Körper
    /// getroffen wird.
    fn participants(&self, state: &AppState) -> Participants {
        let list = self.body_list(state);
        let editing = self.editing.is_some();
        let preset = !editing && list.iter().all(|(r, on)| *on && state.body_ref_shown(*r));
        if preset {
            Participants::Auto
        } else {
            self.choice.participants(BodyOp::Cut, editing, list)
        }
    }

    /// Meldung zum Stand des Fensters: der Fehler des letzten Anlegens bzw. Übernehmens, sonst der
    /// Grund, aus dem sich die Bohrung nicht rechnen lässt (mit dem Namen des Felds).
    pub fn error(&self, _state: &AppState) -> Option<String> {
        let own = self.error.as_ref().map(Msg::text);
        own.or_else(|| self.problem())
    }

    fn problem(&self) -> Option<String> {
        self.checked.as_ref().and_then(|c| c.error.clone())
    }

    /// Wie viele spätere Schritte das Übernehmen umhängt (nur beim Bearbeiten).
    pub fn later_steps(&self, state: &AppState) -> usize {
        match (&self.editing, self.spec(state)) {
            (Some(e), Ok(spec)) => affected_later_steps_hole(state, e.id, &spec.feature),
            _ => 0,
        }
    }

    /// Zieht nach, was von den Eingaben abhängt: gemerkte Werte, getroffene Körper und die
    /// Meldung der Berechnung (gerechnet nur nach einer Änderung der Eingaben oder des Modells).
    fn refresh(&mut self, state: &AppState) {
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
        let model = state.document.model_edit_count();
        if let Ok(base) = self.base_spec(state) {
            let key = (base.kind(), model);
            if self.touch.as_ref().is_none_or(|(k, _)| *k != key) {
                let found = planora_feature::extrude_touched_bodies(
                    &state.document,
                    &key.0,
                    self.editing(),
                );
                // Lässt sich nichts bohren, bleibt die Liste vom letzten Stand.
                let error = match found {
                    Ok(list) => {
                        self.touched = list;
                        None
                    }
                    Err(e) => Some(e.to_string()),
                };
                self.touch = Some((key, error));
            }
        }
        let spec = self.spec(state).ok();
        if self.inputs != spec {
            self.error = None;
            self.inputs = spec.clone();
        }
        let Some(spec) = spec else {
            self.checked = None;
            return;
        };
        let repicked = self.choice.repicked();
        let key = (spec.kind(), spec.formulas.clone(), repicked, model);
        if self.checked.as_ref().is_none_or(|c| c.key != key) {
            let failed = self.touch.as_ref().and_then(|(_, e)| e.clone());
            let error = failed.or_else(|| {
                hole_on_copy(&state.document, &spec, self.editing(), &key.2, &|| false).err()
            });
            self.checked = Some(Checked {
                key,
                error: error.map(|e| named_error(&spec.feature, &e)),
            });
        }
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
        let spec = match self.spec(state) {
            Ok(s) => s,
            Err(e) => {
                state.message = Some(e.text());
                self.error = Some(e);
                return false;
            }
        };
        if let Some(e) = self.problem() {
            state.message = Some(e);
            return false;
        }
        let editing = self.editing.as_ref().map(|e| (e.id, e.version));
        let repicked = self.choice.repicked();
        let done = profile_pick_ui::finish_run(
            state,
            spec,
            &mut self.error,
            editing,
            repicked,
            |st, spec| st.create_hole(spec).map(|_| ()),
            |st, spec, id, picked| st.apply_hole_edit(id, spec, picked).map(|_| ()),
        );
        if done && editing.is_none() {
            state.hole_last = Some(self.values.clone());
        }
        done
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
                // Abgedockt läuft der Inhalt mehrmals je Bild: neu sammeln.
                rows = Rows::default();
                let editing = self.editing();
                let grid = egui::Grid::new(("hole-grid", editing))
                    .num_columns(2)
                    .spacing([8.0, 6.0])
                    .show(ui, |ui| {
                        self.placement_rows(ui, st, &scope, &mut rows);
                        self.extent_rows(ui, st, &scope, &mut rows);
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
                        problem: self.problem(),
                        own: self.error.as_ref(),
                        preview: None,
                    },
                );
                ui.add_space(6.0);
                ui.horizontal(|ui| {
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
                });
                // Wie in Fusion: Eingabe übernimmt (wenn bereit), Esc bricht ab, solange kein
                // Feld tippt.
                let (enter, esc) = crate::surface_project_dialog::keys(ui, ready);
                run |= enter || (rows.enter && ready);
                cancel |= esc;
            });
        if used > 0.0 {
            let want = DialogSize::fit(used, ctx.global_style().visuals.dark_mode);
            if want != size {
                ctx.data_mut(|d| d.insert_temp(fit_id, want));
                ctx.request_discard("Bohrung: Breite nach Inhalt");
            }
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
        ui.label(label);
        let text = text.unwrap_or_else(|| tr!("extrude-slot-empty"));
        let slot = ui.selectable_label(self.active == f, text);
        if slot.on_hover_text(tr!("extrude-slot-hint")).clicked() {
            self.active = f;
        }
        ui.end_row();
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
            let text = (n > 0).then(|| tr!("hole-points-picked", n = n));
            self.slot_row(ui, tr!("hole-sketch-points"), text, HoleField::Points);
            return;
        }
        let plane = self.plane.clone().map(SlotValue::Base);
        let text = plane.map(|p| describe(state, &p));
        self.slot_row(ui, tr!("hole-face"), text, HoleField::Points);
        let text = self.point.as_ref().map(|p| point_text(state, p));
        self.slot_row(ui, tr!("hole-point"), text, HoleField::Points);
        let text = (!self.edges.is_empty()).then(|| tr!("hole-edges-picked", n = self.edges.len()));
        self.slot_row(ui, tr!("hole-edges"), text, HoleField::Edges);
        let mut removed = None;
        for (i, e) in self.edges.iter_mut().enumerate() {
            let key = e.distance.key;
            let label = field_text(key);
            ui.label(&label);
            ui.horizontal(|ui| {
                let out =
                    FormulaField::new(("hole-field", key), &mut e.distance.text, unit_of(key))
                        .error_below(false)
                        .label(&label)
                        .show(ui, scope);
                rows.enter |= crate::dialog::left_with_enter(ui, &out.response);
                if let Some(error) = out.error {
                    rows.errors
                        .push(tr!("field-error", label = &label, error = error));
                }
                let edge = SlotValue::Edge(AxisEdgeRef::Body(e.edge.clone()));
                let remove = ui.button(tr!("hole-edge-remove"));
                if remove.on_hover_text(describe(state, &edge)).clicked() {
                    removed = Some(i);
                }
            });
            ui.end_row();
        }
        if let Some(i) = removed {
            self.remove_edge(i);
        }
    }

    fn extent_rows(
        &mut self,
        ui: &mut egui::Ui,
        state: &AppState,
        scope: &ParamScope,
        rows: &mut Rows,
    ) {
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
            rows.number(ui, &mut self.values.target_offset, scope);
        }
        ui.label("");
        ui.checkbox(&mut self.flip, tr!("hole-flip"));
        ui.end_row();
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
        ui.label(tr!("hole-drill-point"));
        // Bei „Alle“ tritt die Spitze hinten aus: Sie ändert nichts.
        let through = self.values.extent == HoleExtentKind::All;
        let row = ui.add_enabled_ui(!through, |ui| {
            icon_combo(
                ui,
                ("hole-drill-point", self.editing()),
                &mut self.values.flat,
                &[
                    (true, hole(HoleIcon::TipFlat), tr!("hole-point-flat")),
                    (false, hole(HoleIcon::TipAngle), tr!("hole-point-angle")),
                ],
            );
        });
        if through {
            row.response.on_hover_text(tr!("hole-tip-no-effect"));
        }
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
            // Dieselbe Schraube gibt es dort nicht: die nächste Größe.
            let v = &self.values;
            let nominal = quiet(&v.diameter, &state.document.param_scope()).0;
            if let Some(size) = propose_clearance(c.standard, c.fastener, nominal) {
                c.size = size.to_string();
            }
        }
        ui.end_row();
        ui.label(tr!("hole-fastener"));
        let iso = c.standard == ClearanceStandard::Iso;
        let fasteners = [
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
        combo(ui, ("hole-fastener", id), &mut c.fastener, &fasteners);
        ui.end_row();
        ui.label(tr!("hole-size"));
        let sizes = || strings(clearance_sizes(c.standard, c.fastener));
        if let Some(size) = text_combo(ui, ("hole-size", id), &c.size, sizes) {
            c.size = size;
        }
        ui.end_row();
        ui.label(tr!("hole-fit"));
        let fits = [
            (Fit::Close, tr!("hole-fit-close")),
            (Fit::Normal, tr!("hole-fit-normal")),
            (Fit::Loose, tr!("hole-fit-loose")),
        ];
        combo(ui, ("hole-fit", id), &mut c.fit, &fits);
        ui.end_row();
        if c != self.values.clearance {
            self.set_clearance(state, c.standard, c.fastener, &c.size, c.fit);
        }
    }

    fn thread_rows(&mut self, ui: &mut egui::Ui, scope: &ParamScope, rows: &mut Rows) {
        let id = self.editing();
        let t = self.values.thread.clone();
        let s = t.standard;
        // Eine Norm aus der Datei, die nicht zum Gewindetyp passt, hat hier keine Listen.
        let known = standards(false).contains(&s);
        if let Some(s) = standard_row(ui, id, s, false) {
            self.set_thread_standard(s);
        }
        let size = size_text(s, &t.designation);
        let sizes = || strings(if known { thread_sizes(s) } else { Vec::new() });
        ui.label(tr!("hole-size"));
        if let Some(size) = text_combo(ui, ("hole-size", id), &size, sizes) {
            self.set_thread_size(&size);
        }
        ui.end_row();
        ui.label(tr!("hole-designation"));
        let list = || {
            if known {
                thread_designations(s, &size)
            } else {
                Vec::new()
            }
        };
        if let Some(d) = text_combo(ui, ("hole-designation", id), &t.designation, list) {
            self.set_thread_designation(&d);
        }
        ui.end_row();
        // G hat innen nur eine Klasse ohne Namen: kein Feld.
        let classes = thread_classes(s, &t.designation);
        if !t.class.is_empty() || classes.iter().any(|c| !c.is_empty()) {
            ui.label(tr!("hole-class"));
            if let Some(c) = text_combo(ui, ("hole-class", id), &t.class, || strings(classes)) {
                self.set_thread_class(&c);
            }
            ui.end_row();
        }
        ui.label(tr!("extrude-direction"));
        combo(
            ui,
            ("hole-hand", id),
            &mut self.values.thread.right_handed,
            &[
                (true, tr!("hole-hand-right")),
                (false, tr!("hole-hand-left")),
            ],
        );
        ui.end_row();
        ui.label("");
        ui.checkbox(&mut self.values.thread.full, tr!("hole-full-length"));
        ui.end_row();
        if !self.values.thread.full {
            rows.number(ui, &mut self.values.thread_length, scope);
            rows.number(ui, &mut self.values.thread_offset, scope);
        }
        ui.label("");
        ui.add_enabled(false, egui::Checkbox::new(&mut false, tr!("hole-modeled")))
            .on_disabled_hover_text(tr!("hole-modeled-later"));
        ui.end_row();
    }

    fn taper_rows(&mut self, ui: &mut egui::Ui) {
        let id = self.editing();
        let t = self.values.taper.clone();
        let s = t.standard;
        let known = standards(true).contains(&s);
        if let Some(s) = standard_row(ui, id, s, true) {
            self.set_taper_standard(s);
        }
        ui.label(tr!("hole-size"));
        let sizes = || strings(if known { thread_sizes(s) } else { Vec::new() });
        let size = size_text(s, &t.designation);
        if let Some(size) = text_combo(ui, ("hole-size", id), &size, sizes) {
            self.set_taper_size(&size);
        }
        ui.end_row();
        // Je Größe eine Bezeichnung: nichts zu wählen.
        ui.label(tr!("hole-designation"));
        ui.label(&t.designation);
        ui.end_row();
    }

    /// Tiefe, Durchmesser (bei Gewinden das Kernmaß), Senkung und Spitze.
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
            HoleTapKind::Simple | HoleTapKind::Clearance => {
                rows.number(ui, &mut v.diameter, scope);
            }
            HoleTapKind::Tapped => {
                let minor = v.thread.spec().ok().map(|t| t.dims.minor);
                core(ui, tr!("hole-minor-diameter"), minor);
            }
            HoleTapKind::Tapered => {
                let drill = match v.taper.tap() {
                    Ok(HoleTap::Tapered { dims, .. }) => Some(dims.drill),
                    _ => None,
                };
                core(ui, tr!("hole-taper-drill"), drill);
            }
        }
        match v.shape {
            HoleShapeKind::Simple => {}
            HoleShapeKind::Counterbore => {
                rows.number(ui, &mut v.bore_diameter, scope);
                rows.number(ui, &mut v.bore_depth, scope);
            }
            HoleShapeKind::Countersink => {
                rows.number(ui, &mut v.sink_diameter, scope);
                rows.number(ui, &mut v.sink_angle, scope);
            }
        }
        if v.flat {
            return;
        }
        if v.extent != HoleExtentKind::All {
            rows.number(ui, &mut v.tip, scope);
            return;
        }
        let label = field_text(v.tip.key);
        let reason = tr!("hole-tip-no-effect");
        ui.label(&label).on_hover_text(&reason);
        FormulaField::new(
            ("extrude-field", v.tip.key),
            &mut v.tip.text,
            unit_of(v.tip.key),
        )
        .enabled(false)
        .error_below(false)
        .label(&label)
        .show(ui, scope)
        .response
        .on_disabled_hover_text(reason);
        ui.end_row();
    }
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

/// Öffentlicher Name der Gewindenorm.
fn standard_text(s: ThreadStandard) -> String {
    match s {
        ThreadStandard::IsoMetric => tr!("hole-thread-iso"),
        ThreadStandard::Unified => tr!("hole-thread-unified"),
        ThreadStandard::PipeParallel => tr!("hole-thread-g"),
        ThreadStandard::Npt => tr!("hole-thread-npt"),
        ThreadStandard::RcTaper => tr!("hole-thread-rc"),
    }
}

/// Zeile „Norm“ der Gewinde; liefert die neu gewählte. Eine gespeicherte Norm der anderen Art steht
/// mit in der Liste.
fn standard_row(
    ui: &mut egui::Ui,
    id: Option<FeatureId>,
    mut s: ThreadStandard,
    tapered: bool,
) -> Option<ThreadStandard> {
    ui.label(tr!("hole-standard"));
    let mut list = standards(tapered).to_vec();
    if !list.contains(&s) {
        list.push(s);
    }
    let entries: Vec<_> = list.into_iter().map(|s| (s, standard_text(s))).collect();
    let changed = combo(ui, ("hole-standard", id), &mut s, &entries);
    ui.end_row();
    changed.then_some(s)
}

fn strings(list: Vec<&'static str>) -> Vec<String> {
    list.into_iter().map(str::to_string).collect()
}

/// Auswahlliste aus Texten; `list` läuft nur, solange sie aufgeklappt ist. Der jetzige Text steht
/// auch dann da, wenn er in der Liste fehlt. Liefert den neu gewählten.
fn text_combo(
    ui: &mut egui::Ui,
    salt: impl std::hash::Hash + std::fmt::Debug,
    current: &str,
    list: impl FnOnce() -> Vec<String>,
) -> Option<String> {
    let mut picked = None;
    egui::ComboBox::from_id_salt(salt)
        .selected_text(current)
        .show_ui(ui, |ui| {
            for text in list() {
                if ui.selectable_label(text == current, &text).clicked() && text != current {
                    picked = Some(text);
                }
            }
        });
    picked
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
        HoleTap::Tapped { thread, .. } => {
            let text = format!("{} {}", thread.designation, thread.class);
            rows.push((tr!("hole-tap-tapped"), text.trim_end().to_string()));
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
        HoleExtent::To { target, .. } => {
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
