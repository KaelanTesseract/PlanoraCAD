//! Felder der Konstruktionspunkte (TP 7 E2) im gemeinsamen Fenster „Konstruktionsgeometrie“
//! ([`crate::construct_dialog`]), Typ „Punkt“: Punkt am Scheitelpunkt, durch zwei Kanten, durch
//! drei Ebenen, in der Mitte von Kreis/Kugel/Torus, an Kante und Ebene und entlang Pfad wie in
//! Autodesk Fusion.
//!
//! Aufbau wie bei Ebenen und Achsen ([`crate::plane_dialog`], [`crate::axis_dialog`]): Jede
//! Methode hat Auswahlfelder; das aktive Feld nimmt den nächsten Klick in der 3D-Ansicht
//! ([`AppState::plane_pick`] mit dem passenden [`crate::state::PickFilter`]) oder im Browser.
//! „Entlang Pfad“ hat dieselben Felder wie die Ebene entlang Pfad: Pfad mit Tangentenkette,
//! „Größe“ (Proportional, Absolut, Auf Objekt) und den Wert als Formelfeld (Anteil bzw. Länge;
//! bei „Auf Objekt“ das Objekt statt des Werts). Die Vorschau zeigt den Punkt in der
//! Hervorhebungsfarbe, berechnet mit [`compute_point`], ohne das Dokument zu ändern. „OK“ ist
//! genau ein Rückgängig-Schritt; „Abbrechen“, ✕ und Esc hinterlassen nichts. „Bearbeiten“ öffnet
//! dasselbe Fenster mit den Werten eines bestehenden Punkts.

use crate::browser::error_color;
use crate::construct_dialog::{BodyOut, Carry, first_empty, keep_slots};
use crate::formula_field::{FormulaField, names_hint, resolve_kept, stored_text};
use crate::msg::{Msg, MsgArg};
use crate::plane_dialog::{
    ExtentChoice, PlaneClick, PlanePick, SlotKind, SlotValue, build_path, convert_raw, describe,
    extra_choice, is_later, path_of_click, solids, uses_later_geometry,
};
use crate::point_info::PointCommand;
use crate::state::{AppState, MAX_COORD_MM};
use planora_feature::planes::{PathExtent, PathRef};
use planora_feature::points::{CenterRef, PointDef, PointFeature};
use planora_feature::{
    AxisEdgeRef, FeatureId, FeatureKind, FieldKey, Formulas, ParamUnit, compute_point,
};
use planora_i18n::tr;
use planora_math::DVec3;

/// Der bearbeitete Punkt.
#[derive(Clone, Debug)]
struct Editing {
    id: FeatureId,
    name: String,
    /// Stand des Features beim Öffnen ([`planora_feature::Feature::version`]).
    version: u64,
}

/// Offenes Fenster eines Konstruktionspunkts.
#[derive(Clone, Debug)]
pub struct PointDialog {
    command: PointCommand,
    editing: Option<Editing>,
    /// Auswahlfelder der Methode, bei „Auf Objekt“ dahinter das Objekt.
    slots: Vec<Option<SlotValue>>,
    /// Feld, das den nächsten Klick bekommt.
    active: usize,
    /// „Größe“ entlang Pfad; `None` bei den übrigen Methoden.
    extent: Option<ExtentChoice>,
    /// Text des Zahlenfelds (entlang Pfad; Zahl oder Formel, in der Anzeigeeinheit).
    text: String,
    /// Gespeicherter Wert und Formel, aus denen der Text vorbelegt wurde: Bleibt der Text
    /// unverändert, bleiben sie es auch.
    value: f64,
    formula: Option<String>,
    /// Einheit, in der `text` geschrieben ist: Wechselt die Einheit (Größe), beginnt es bei 0.
    text_unit: ParamUnit,
    /// Häkchen „Tangentenkette“ (entlang Pfad); bildet nur den Pfad, wird nicht gespeichert.
    tangent_chain: bool,
    error: Option<Msg>,
    /// Ergebnis der letzten Vorschau ([`PointDialog::sync`]); `None` vor dem ersten Bild.
    previewed: Option<Result<(), Msg>>,
}

/// Inhalt des Mittelpunkt-Felds zu einer Quelle.
fn center_slot(c: &CenterRef) -> SlotValue {
    match c {
        CenterRef::Edge(e) => SlotValue::Edge(AxisEdgeRef::Body(e.clone())),
        CenterRef::SketchCurve { sketch, curve } => SlotValue::Edge(AxisEdgeRef::Sketch {
            sketch: *sketch,
            curve: *curve,
        }),
        CenterRef::Face(f) => SlotValue::Face(f.clone()),
    }
}

/// Felder einer Definition: Auswahlfelder (bei „Auf Objekt“ mit dem Objekt am Ende), Größe und
/// Wert.
fn fields_of(def: &PointDef) -> (Vec<SlotValue>, Option<ExtentChoice>, f64) {
    match def {
        PointDef::AtPoint(p) => (vec![SlotValue::Point(p.clone())], None, 0.0),
        PointDef::TwoEdges(a, b) => (
            vec![SlotValue::Axis(a.clone()), SlotValue::Axis(b.clone())],
            None,
            0.0,
        ),
        PointDef::ThreePlanes(planes) => (
            planes.iter().cloned().map(SlotValue::Base).collect(),
            None,
            0.0,
        ),
        PointDef::Center(c) => (vec![center_slot(c)], None, 0.0),
        PointDef::EdgePlane(a, p) => (
            vec![SlotValue::Axis(a.clone()), SlotValue::Base(p.clone())],
            None,
            0.0,
        ),
        PointDef::AlongPath { path, mode, value } => {
            let mut slots = vec![SlotValue::Path(path.clone())];
            let extent = match mode {
                PathExtent::Proportional => ExtentChoice::Proportional,
                PathExtent::Absolute => ExtentChoice::Absolute,
                PathExtent::ToObject(p) => {
                    slots.push(SlotValue::Point(p.clone()));
                    ExtentChoice::ToObject
                }
            };
            (slots, Some(extent), *value)
        }
    }
}

impl PointDialog {
    /// Neues, leeres Fenster für `command`; der Wert entlang Pfad beginnt bei 0 (wie Fusion).
    pub fn new(command: PointCommand) -> PointDialog {
        let mut d = PointDialog {
            command,
            editing: None,
            slots: vec![None; command.slots().len()],
            active: 0,
            extent: command.extents().first().copied(),
            text: String::new(),
            value: 0.0,
            formula: None,
            text_unit: ParamUnit::Length,
            tangent_chain: true,
            error: None,
            previewed: None,
        };
        d.text_unit = d.unit();
        d.text = stored_text(0.0, None, d.text_unit, &Default::default());
        d
    }

    /// Fenster „Bearbeiten“ für den Konstruktionspunkt `id`, gefüllt mit seinen Werten samt
    /// Formel; `None` für andere Features.
    pub fn edit(state: &AppState, id: FeatureId) -> Option<PointDialog> {
        let f = state.document.feature(id)?;
        let FeatureKind::Point(pf) = &f.kind else {
            return None;
        };
        let command = PointCommand::of(&pf.def);
        let (slots, extent, value) = fields_of(&pf.def);
        let mut d = PointDialog::new(command);
        d.editing = Some(Editing {
            id,
            name: f.name.clone(),
            version: f.version(),
        });
        d.slots = slots.into_iter().map(Some).collect();
        d.extent = extent;
        d.text_unit = d.unit();
        d.value = value;
        d.formula = d
            .number_field()
            .and_then(|(key, _)| key)
            .and_then(|key| f.formulas().get(&key).cloned());
        let shown = if d.number_field().is_some() {
            value
        } else {
            0.0
        };
        d.text = stored_text(
            shown,
            d.formula.as_deref(),
            d.text_unit,
            &state.document.param_scope(),
        );
        // Die Tangentenkette wird nicht gespeichert: Sie stand, wenn der Pfad aus mehr als einer
        // Kante besteht oder die Kette ab seiner Kante nicht weiter reicht.
        if let PointDef::AlongPath {
            path: PathRef::Edges(edges),
            ..
        } = &pf.def
            && let [one] = edges.as_slice()
        {
            d.tangent_chain = build_path(state, one.clone(), true)
                .is_ok_and(|v| v == SlotValue::Path(PathRef::Edges(edges.clone())));
        }
        Some(d)
    }

    /// Wechselt die Methode (Fenster „Konstruktionsgeometrie“): Auswahlfelder gleicher Art am
    /// gleichen Platz bleiben, die übrigen werden geleert; der bearbeitete Punkt bleibt.
    pub fn set_command(&mut self, command: PointCommand) {
        if command == self.command {
            return;
        }
        let reference = self.reference_slot();
        let mut slots = keep_slots(self.command.slots(), &self.slots, command.slots());
        self.command = command;
        self.extent = match self.extent {
            Some(e) if command.extents().contains(&e) => Some(e),
            _ => command.extents().first().copied(),
        };
        if self.extent == Some(ExtentChoice::ToObject) {
            slots.push(reference);
        }
        self.active = first_empty(&slots);
        self.slots = slots;
        self.restart_number();
        self.error = None;
        self.previewed = None;
    }

    /// Was beim Wechsel zu einem anderen Typ mitgeht (Größe, Zahl, Objekt, Tangentenkette).
    pub(crate) fn carry(&self) -> Carry {
        Carry {
            extent: self.extent,
            number: self.number_field().map(|(_, u)| (self.text.clone(), u)),
            reference: self.reference_slot(),
            tangent_chain: self.tangent_chain,
        }
    }

    /// Übernimmt, was von einem anderen Typ mitkommt, soweit die Methode es hat: die Größe samt
    /// Objekt und die Zahl bei gleicher Einheit.
    pub(crate) fn take_carry(&mut self, c: Carry) {
        self.tangent_chain = c.tangent_chain;
        if let Some(e) = c.extent
            && self.command.extents().contains(&e)
        {
            self.set_extent(e);
            if e == ExtentChoice::ToObject {
                let n = self.command.slots().len();
                self.slots[n] = c.reference;
                self.active = first_empty(&self.slots);
            }
        }
        if let (Some((text, unit)), Some((_, own))) = (c.number, self.number_field())
            && unit == own
        {
            self.text = text;
            self.text_unit = unit;
        }
    }

    /// Das Feld „Auf Objekt“, falls es da ist (sonst leer).
    fn reference_slot(&self) -> Option<SlotValue> {
        if self.extent == Some(ExtentChoice::ToObject) {
            self.slots
                .get(self.command.slots().len())
                .cloned()
                .flatten()
        } else {
            None
        }
    }

    /// Zeigt das Zahlenfeld jetzt eine andere Einheit als sein Text, beginnt es neu bei 0.
    fn restart_number(&mut self) {
        if let Some((_, unit)) = self.number_field()
            && unit != self.text_unit
        {
            self.text = stored_text(0.0, None, unit, &Default::default());
            self.text_unit = unit;
            self.value = 0.0;
            self.formula = None;
        }
    }

    /// Die Arten der Auswahlfelder: die der Methode, bei „Auf Objekt“ dazu das Objekt.
    pub fn kinds(&self) -> Vec<SlotKind> {
        let mut kinds = self.command.slots().to_vec();
        if self.extent == Some(ExtentChoice::ToObject) {
            kinds.push(SlotKind::ReferencePoint);
        }
        kinds
    }

    /// Einheit des Zahlenfelds (Länge, wenn es keines gibt).
    fn unit(&self) -> ParamUnit {
        self.number_field().map_or(ParamUnit::Length, |(_, u)| u)
    }

    /// Das sichtbare Zahlenfeld (nur entlang Pfad): Schlüssel der Formel und Einheit, wie bei
    /// der Ebene entlang Pfad (Proportional als Anteil ohne Einheit, Absolut als Abstand);
    /// `None` ohne Zahlenfeld, auch bei „Auf Objekt“.
    pub(crate) fn number_field(&self) -> Option<(Option<FieldKey>, ParamUnit)> {
        match (self.command, self.extent) {
            (PointCommand::AlongPath, Some(ExtentChoice::Proportional)) => {
                Some((Some(FieldKey::Anteil), ParamUnit::Number))
            }
            (PointCommand::AlongPath, Some(ExtentChoice::Absolute)) => {
                Some((Some(FieldKey::Abstand), ParamUnit::Length))
            }
            _ => None,
        }
    }

    /// Bezeichnung des Zahlenfelds: wie bei der Ebene entlang Pfad „Abstand“, auch als Anteil.
    pub fn number_label(&self) -> Option<String> {
        self.number_field()
            .map(|_| tr!("construct-extent-distance"))
    }

    /// Die Einträge der Auswahlliste „Größe“ (leer: keine Liste).
    pub fn extents(&self) -> &'static [ExtentChoice] {
        self.command.extents()
    }

    /// Gewählte Größe (`None` außer entlang Pfad).
    pub fn extent(&self) -> Option<ExtentChoice> {
        self.extent
    }

    /// Wählt die Größe `e` (nur Einträge der Methode). „Auf Objekt“ bringt ein Feld für das
    /// Objekt, das aktiv wird; die anderen nehmen es wieder weg.
    pub fn set_extent(&mut self, e: ExtentChoice) {
        if self.extent == Some(e) || !self.command.extents().contains(&e) {
            return;
        }
        self.extent = Some(e);
        let n = self.kinds().len();
        self.slots.resize(n, None);
        self.active = if e == ExtentChoice::ToObject {
            n - 1
        } else {
            first_empty(&self.slots)
        };
        self.restart_number();
        self.error = None;
        self.previewed = None;
    }

    /// Häkchen „Tangentenkette“ (entlang Pfad).
    pub fn tangent_chain(&self) -> bool {
        self.tangent_chain
    }

    /// Setzt das Häkchen „Tangentenkette“; ein schon gewählter Pfad aus Kanten wird ab seiner
    /// ersten (angeklickten) Kante neu gebildet.
    pub fn set_tangent_chain(&mut self, state: &AppState, on: bool) {
        self.tangent_chain = on;
        if self.command != PointCommand::AlongPath {
            return;
        }
        let first = match self.slots.first() {
            Some(Some(SlotValue::Path(PathRef::Edges(edges)))) => edges.first().cloned(),
            _ => None,
        };
        if let Some(first) = first
            && let Ok(v) = build_path(state, first, on)
        {
            self.slots[0] = Some(v);
        }
    }

    /// Inhalte aller Auswahlfelder (leer: `None`).
    pub fn slot_values(&self) -> &[Option<SlotValue>] {
        &self.slots
    }

    /// Setzt die Inhalte der Auswahlfelder der Methode (Typwechsel); das erste leere wird aktiv.
    pub(crate) fn put_slots(&mut self, slots: Vec<Option<SlotValue>>) {
        debug_assert_eq!(slots.len(), self.command.slots().len());
        self.active = first_empty(&slots);
        self.slots = slots;
    }

    /// Der Befehl des Fensters.
    pub fn command(&self) -> PointCommand {
        self.command
    }

    /// Der bearbeitete Punkt (`None` beim Anlegen).
    pub fn editing(&self) -> Option<FeatureId> {
        self.editing.as_ref().map(|e| e.id)
    }

    /// Titel des Fensters.
    pub fn title(&self) -> String {
        match &self.editing {
            Some(e) => tr!("edit-title", name = e.name.as_str()),
            None => self.command.label(),
        }
    }

    /// Das aktive Auswahlfeld.
    pub fn active_slot(&self) -> usize {
        self.active
    }

    /// Macht das Feld `i` aktiv (Klick auf das Feld).
    pub fn set_active(&mut self, i: usize) {
        if i < self.slots.len() {
            self.active = i;
        }
    }

    /// Inhalt des Felds `i`.
    pub fn slot(&self, i: usize) -> Option<&SlotValue> {
        self.slots.get(i)?.as_ref()
    }

    /// Füllt das aktive Feld mit `v` und macht das nächste leere Feld aktiv.
    pub fn fill(&mut self, v: SlotValue) {
        self.slots[self.active] = Some(v);
        self.error = None;
        let n = self.slots.len();
        if let Some(next) = (1..n)
            .map(|k| (self.active + k) % n)
            .find(|k| self.slots[*k].is_none())
        {
            self.active = next;
        }
    }

    /// Text des Zahlenfelds.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// Setzt den Text des Zahlenfelds (Zahl oder Formel).
    pub fn set_text(&mut self, text: &str) {
        self.text = text.to_string();
    }

    /// Aktuelle Meldung des Fensters in der aktuellen Sprache.
    pub fn error(&self) -> Option<String> {
        self.error.as_ref().map(Msg::text)
    }

    /// Nimmt einen Klick für das aktive Feld; ein unpassender Klick lässt das Feld, wie es ist,
    /// und hinterlässt eine Meldung. `true`, wenn das Feld gefüllt wurde.
    pub fn take_click(&mut self, state: &AppState, click: PlaneClick) -> bool {
        match self.convert(state, click) {
            Ok(v) => {
                self.fill(v);
                true
            }
            Err(e) => {
                self.error = Some(e);
                false
            }
        }
    }

    /// Wandelt einen Klick in den Inhalt des aktiven Felds. Beim Bearbeiten gibt es Geometrie
    /// späterer Features (auch spätere Punkte und den Punkt selbst) an seiner Stelle im Verlauf
    /// noch nicht.
    fn convert(&self, state: &AppState, click: PlaneClick) -> Result<SlotValue, Msg> {
        let kind = self.kinds()[self.active];
        let editing = self.editing();
        let value = if kind == SlotKind::Path {
            path_of_click(state, click, self.tangent_chain)?
        } else {
            convert_raw(state, kind, click, &|id| {
                if is_later(state, editing, id) {
                    Err(crate::msg!("point-later-plane"))
                } else {
                    Ok(())
                }
            })?
        };
        if uses_later_geometry(state, editing, &value) {
            return Err(crate::msg!("point-later-geometry"));
        }
        Ok(value)
    }

    /// Definition und Formel aus den Feldern; ein leeres Feld oder eine ungültige Zahl ergibt
    /// eine Meldung.
    pub fn definition(&self, state: &AppState) -> Result<(PointDef, Formulas), Msg> {
        let mut formulas = Formulas::new();
        // Ohne Zahlenfeld („Auf Objekt“, andere Methoden) ist der Wert 0: Die Lage gibt das
        // Objekt bzw. die Methode.
        let number = match self.number_field() {
            Some((key, unit)) => {
                let label = self.number_label().unwrap_or_default();
                let (v, formula) = resolve_kept(
                    &self.text,
                    unit,
                    &state.document.param_scope(),
                    self.value,
                    self.formula.as_deref(),
                )
                .map_err(|e| crate::msg!("field-error", label = label.as_str(), error = e))?;
                if v.abs() > MAX_COORD_MM {
                    return Err(crate::msg!(
                        "edit-too-big",
                        label = label.as_str(),
                        max = MsgArg::LenAs(MAX_COORD_MM, format!("{MAX_COORD_MM:e}")),
                        unit = MsgArg::Unit
                    ));
                }
                if let (Some(key), Some(f)) = (key, formula) {
                    formulas.insert(key, f);
                }
                v
            }
            None => 0.0,
        };
        if let Some(i) = self.slots.iter().position(Option::is_none) {
            return Err(crate::msg!(
                "plane-slot-empty",
                slot = self.command.slot_label(i)
            ));
        }
        let s: Vec<&SlotValue> = self.slots.iter().flatten().collect();
        let base = |v: &SlotValue| match v {
            SlotValue::Base(b) => Some(b.clone()),
            _ => None,
        };
        let point = |v: &SlotValue| match v {
            SlotValue::Point(p) => Some(p.clone()),
            _ => None,
        };
        let n = self.command.slots().len().min(s.len());
        let reference = s.get(n).and_then(|v| point(v));
        let def = match (self.command, &s[..n]) {
            (PointCommand::AtPoint, [p]) => point(p).map(PointDef::AtPoint),
            (PointCommand::TwoEdges, [SlotValue::Axis(a), SlotValue::Axis(b)]) => {
                Some(PointDef::TwoEdges(a.clone(), b.clone()))
            }
            (PointCommand::ThreePlanes, [a, b, c]) => match (base(a), base(b), base(c)) {
                (Some(a), Some(b), Some(c)) => Some(PointDef::ThreePlanes([a, b, c])),
                _ => None,
            },
            (PointCommand::Center, [v]) => match v {
                SlotValue::Edge(AxisEdgeRef::Body(e)) => Some(CenterRef::Edge(e.clone())),
                SlotValue::Edge(AxisEdgeRef::Sketch { sketch, curve }) => {
                    Some(CenterRef::SketchCurve {
                        sketch: *sketch,
                        curve: *curve,
                    })
                }
                SlotValue::Face(f) => Some(CenterRef::Face(f.clone())),
                _ => None,
            }
            .map(PointDef::Center),
            (PointCommand::EdgePlane, [SlotValue::Axis(a), b]) => {
                base(b).map(|b| PointDef::EdgePlane(a.clone(), b))
            }
            (PointCommand::AlongPath, [SlotValue::Path(path)]) => {
                let mode = match (self.extent, reference) {
                    (Some(ExtentChoice::Absolute), _) => Some(PathExtent::Absolute),
                    (Some(ExtentChoice::ToObject), Some(p)) => Some(PathExtent::ToObject(p)),
                    (Some(ExtentChoice::ToObject), None) => None,
                    _ => Some(PathExtent::Proportional),
                };
                mode.map(|mode| PointDef::AlongPath {
                    path: path.clone(),
                    mode,
                    value: number,
                })
            }
            _ => None,
        };
        def.map(|d| (d, formulas))
            .ok_or_else(|| crate::msg!("plane-slot-empty", slot = self.command.slot_label(0)))
    }

    /// Lage des Punkts aus den Feldern, rein berechnet (das Dokument bleibt unverändert).
    pub fn preview(&self, state: &AppState) -> Result<DVec3, Msg> {
        let (def, _) = self.definition(state)?;
        compute_point(
            &state.document,
            &PointFeature { def },
            &solids(state),
            &state.kernel.tolerance,
        )
        .map_err(|e| Msg::Raw(e.to_string()))
    }

    /// „OK“: legt den Punkt an bzw. ändert ihn (ein Schritt). Lässt er sich nicht berechnen,
    /// bleibt das Dokument unverändert und die Meldung steht im Fenster.
    pub fn ok(&mut self, state: &mut AppState) -> Result<FeatureId, String> {
        let result = self.ok_msg(state);
        match &result {
            Err(e) => {
                state.message = Some(e.text());
                self.error = Some(e.clone());
            }
            // Übernommen: Der Marker der Bearbeitung kehrt zurück (Spec §4.10).
            Ok(id) => state.end_edit_of(*id),
        }
        result.map_err(|m| m.text())
    }

    fn ok_msg(&self, state: &mut AppState) -> Result<FeatureId, Msg> {
        let (def, formulas) = self.definition(state)?;
        self.preview(state)?;
        match &self.editing {
            None => state.add_point(def, formulas).map_err(Msg::Raw),
            Some(e) => {
                let current = state.document.feature(e.id).map(|f| f.version());
                if current != Some(e.version) {
                    return Err(crate::feature_dialog::stale_message());
                }
                state
                    .update_point(e.id, def, formulas)
                    .map(|()| e.id)
                    .map_err(Msg::Raw)
            }
        }
    }

    /// Holt einen Klick ab und gibt Filter und Vorschau an Ansicht und Browser; liefert die
    /// Vorschau (oder warum es keine gibt).
    pub fn sync(&mut self, state: &mut AppState) -> Result<DVec3, Msg> {
        if let Some(click) = state.plane_pick.as_mut().and_then(|p| p.clicked.take()) {
            self.take_click(state, click);
        }
        let result = self.preview(state);
        state.plane_pick = Some(PlanePick {
            filter: self.kinds()[self.active].filter(),
            clicked: None,
            hit: None,
            missed: false,
            preview: None,
            axis_preview: None,
            grip: None,
            second: None,
            point_preview: result.as_ref().ok().copied(),
        });
        self.previewed = Some(result.as_ref().map(|_| ()).map_err(Clone::clone));
        result
    }

    /// Felder der Methode im Fenster „Konstruktionsgeometrie“: Auswahlfelder, entlang Pfad
    /// Tangentenkette, Größe samt Objekt und Wert (wie die Ebene entlang Pfad), darunter die
    /// Meldungen. Rahmen, OK und Abbrechen zeichnet
    /// [`crate::construct_dialog::ConstructDialog::show`]; die Vorschau kommt aus dem letzten
    /// [`PointDialog::sync`].
    pub fn body_ui(&mut self, ui: &mut egui::Ui, state: &AppState) -> BodyOut {
        let scope = state.document.param_scope();
        let mut field_error = None;
        let mut field_enter = false;
        let editing = self.editing();
        egui::Grid::new(("point_slots", editing))
            .num_columns(2)
            .show(ui, |ui| {
                let main = self.command.slots().len();
                for (i, kind) in self.kinds().iter().enumerate().take(main) {
                    self.slot_row(ui, state, i, *kind);
                }
                if self.command == PointCommand::AlongPath {
                    ui.label("");
                    let mut on = self.tangent_chain;
                    if ui
                        .checkbox(&mut on, tr!("construct-tangent-chain"))
                        .changed()
                    {
                        self.set_tangent_chain(state, on);
                    }
                    ui.end_row();
                }
                if let Some(current) = self.extent {
                    ui.label(tr!("construct-extent"));
                    let mut e = current;
                    egui::ComboBox::from_id_salt(("point-extent", editing))
                        .selected_text(e.label())
                        .show_ui(ui, |ui| {
                            for o in self.command.extents() {
                                ui.selectable_value(&mut e, *o, o.label());
                            }
                        });
                    self.set_extent(e);
                    ui.end_row();
                }
                // Objekt von „Auf Objekt“ (die Liste darüber kann es eben erst ein- oder
                // ausgeblendet haben).
                if let Some(kind) = self.kinds().get(main).copied() {
                    self.slot_row(ui, state, main, kind);
                }
                if let (Some(label), Some((_, unit))) = (self.number_label(), self.number_field()) {
                    ui.label(label.as_str());
                    let out = FormulaField::new(("point-field", editing), &mut self.text, unit)
                        .error_below(false)
                        .label(label.as_str())
                        .show(ui, &scope);
                    field_enter |= crate::dialog::left_with_enter(ui, &out.response);
                    if let Some(e) = out.error {
                        field_error = Some(tr!("field-error", label = label.as_str(), error = e));
                    }
                    ui.end_row();
                }
            });
        if self.number_field().is_some()
            && let Some(hint) = names_hint(&scope)
        {
            ui.weak(hint);
        }
        let dark = ui.visuals().dark_mode;
        // Warum die Vorschau fehlt (nur wenn alle Felder gefüllt sind).
        let reason = match (&self.previewed, self.slots.iter().all(Option::is_some)) {
            (Some(Err(e)), true) => Some(e.text()),
            _ => None,
        };
        for e in field_error.iter().chain(&self.error()).chain(&reason) {
            ui.add_space(4.0);
            ui.colored_label(error_color(dark), e);
        }
        let ready = matches!(self.previewed, Some(Ok(()))) && field_error.is_none();
        BodyOut {
            ready,
            enter: field_enter && ready,
        }
    }

    /// Eine Zeile mit dem Auswahlfeld `i` der Art `kind` (Bezeichnung, Inhalt, Wahl ohne Klick:
    /// Grundebenen, Ursprungsachsen, Ursprung).
    fn slot_row(&mut self, ui: &mut egui::Ui, state: &AppState, i: usize, kind: SlotKind) {
        ui.label(self.command.slot_label(i));
        ui.horizontal(|ui| {
            let text = self.slots[i]
                .as_ref()
                .map_or_else(|| kind.prompt(), |v| describe(state, v));
            if ui.selectable_label(self.active == i, text).clicked() {
                self.active = i;
            }
            if let Some(v) = extra_choice(ui, kind) {
                self.active = i;
                self.fill(v);
            }
        });
        ui.end_row();
    }
}
