//! Gemeinsame Felder der Methoden im Fenster „Konstruktionsgeometrie“ (TP 7): Auswahlfelder
//! samt aktivem Feld, „Größe“ mit dem Objekt von „Auf Objekt“, Tangentenkette des Pfads und das
//! Zahlenfeld (Text, gespeicherter Wert und Formel). Ebene ([`crate::plane_dialog`]) und Punkt
//! ([`crate::point_dialog`]) halten je eine [`MethodFields`] und rufen hier dieselben Regeln auf,
//! damit „Entlang Pfad“ bei beiden gleich bleibt.
//!
//! Was je Typ verschieden ist (welche Felder und Größen eine Methode hat, welche Einheit ihr
//! Zahlenfeld zeigt), geben die Fenster als Argumente herein.

use crate::construct_dialog::{Carry, first_empty, keep_slots};
use crate::formula_field::{TextUnit, resolve_kept, stored_text, text_from_unit};
use crate::msg::{Msg, MsgArg};
use crate::plane_dialog::{ExtentChoice, SlotKind, SlotValue, build_path};
use crate::state::{AppState, MAX_COORD_MM};
use planora_feature::planes::{PathExtent, PathRef, PointRef};
use planora_feature::{FieldKey, ParamScope, ParamUnit};
use planora_i18n::DisplayUnit;

/// Auswahlfelder, Größe, Tangentenkette und Zahlenfeld einer Methode.
#[derive(Clone, Debug)]
pub(crate) struct MethodFields {
    /// Auswahlfelder der Methode, bei „Auf Objekt“ dahinter das Objekt.
    pub slots: Vec<Option<SlotValue>>,
    /// Feld, das den nächsten Klick bekommt.
    pub active: usize,
    /// „Größe“ (Fusion); `None` bei Methoden ohne Auswahl.
    pub extent: Option<ExtentChoice>,
    /// Häkchen „Tangentenkette“ (entlang Pfad).
    pub tangent_chain: bool,
    /// Text des Zahlenfelds (Zahl oder Formel, in der Anzeigeeinheit).
    pub text: String,
    /// Gespeicherter Wert und Formel, aus denen der Text vorbelegt wurde: Bleibt der Text
    /// unverändert, bleiben sie es auch.
    pub value: f64,
    pub formula: Option<String>,
    /// Einheit, in der `text` geschrieben ist: Wechselt die Einheit des Zahlenfelds (Methode
    /// oder Größe), beginnt es neu bei 0.
    pub text_unit: ParamUnit,
    /// Anzeigeeinheit, in der `text` steht.
    shown: TextUnit,
}

impl MethodFields {
    /// Leere Felder: `n` Auswahlfelder, die erste Größe aus `extents`, Zahl 0 in `unit`.
    pub fn new(n: usize, extents: &[ExtentChoice], unit: ParamUnit) -> MethodFields {
        MethodFields {
            slots: vec![None; n],
            active: 0,
            extent: extents.first().copied(),
            tangent_chain: true,
            text: stored_text(0.0, None, unit, &Default::default()),
            value: 0.0,
            formula: None,
            text_unit: unit,
            shown: TextUnit::now(),
        }
    }

    /// Das Feld „Auf Objekt“ hinter den `main` Feldern der Methode, falls es da ist.
    pub fn reference_slot(&self, main: usize) -> Option<SlotValue> {
        if self.extent == Some(ExtentChoice::ToObject) {
            self.slots.get(main).cloned().flatten()
        } else {
            None
        }
    }

    /// Die Arten der Auswahlfelder: `main` der Methode, bei „Auf Objekt“ dazu das Objekt.
    pub fn kinds(&self, main: &[SlotKind]) -> Vec<SlotKind> {
        let mut kinds = main.to_vec();
        if self.extent == Some(ExtentChoice::ToObject) {
            kinds.push(SlotKind::ReferencePoint);
        }
        kinds
    }

    /// Methodenwechsel von den Feldern `old` zu `new` mit den Größen `extents`: Felder gleicher
    /// Art am gleichen Platz bleiben, die Größe bleibt, wenn die neue Methode sie hat, samt
    /// Objekt; das erste leere Feld wird aktiv.
    pub fn switch(&mut self, old: &[SlotKind], new: &[SlotKind], extents: &[ExtentChoice]) {
        let reference = self.reference_slot(old.len());
        let mut slots = keep_slots(old, &self.slots, new);
        self.extent = match self.extent {
            Some(e) if extents.contains(&e) => Some(e),
            _ => extents.first().copied(),
        };
        if self.extent == Some(ExtentChoice::ToObject) {
            slots.push(reference);
        }
        self.active = first_empty(&slots);
        self.slots = slots;
    }

    /// Rechnet den Text um, wenn die Anzeigeeinheit umgestellt wurde, und liefert dann die alte
    /// (für weitere Felder des Fensters).
    pub fn follow_unit(&mut self, scope: &ParamScope) -> Option<DisplayUnit> {
        let from = self.shown.changed()?;
        let kept = Some((self.value, self.formula.as_deref()));
        self.text = text_from_unit(&self.text, self.text_unit, scope, from, kept);
        Some(from)
    }

    /// Zeigt das Zahlenfeld jetzt `unit` (`None`: keines) und sein Text eine andere Einheit,
    /// beginnt es neu bei 0.
    pub fn restart_number(&mut self, unit: Option<ParamUnit>) {
        if let Some(unit) = unit
            && unit != self.text_unit
        {
            self.text = stored_text(0.0, None, unit, &Default::default());
            self.text_unit = unit;
            self.value = 0.0;
            self.formula = None;
        }
    }

    /// Der Wert des Zahlenfelds, wenn die Größe von „Proportional“ zu „Absolut“ (Anteil mal
    /// Pfadlänge, in mm) oder zurück (Länge geteilt durch Pfadlänge) wechselt, statt bei 0 zu
    /// beginnen. `None`: kein solcher Wechsel, eine Formel im Feld, kein Pfad aus Kanten (eine
    /// Achse hat keine Länge) oder keine gültige Zahl. Vor [`Self::set_extent`] aufrufen.
    /// (Wie Fusion hier rechnet, ist nicht gemessen; das Umrechnen ist die naheliegende Lesart.)
    pub fn converted_for(
        &self,
        state: &AppState,
        e: ExtentChoice,
        unit_of: impl Fn(Option<ExtentChoice>) -> Option<ParamUnit>,
    ) -> Option<f64> {
        use ExtentChoice::{Absolute, Proportional};
        let from = self.extent?;
        if !matches!(
            (from, e),
            (Proportional, Absolute) | (Absolute, Proportional)
        ) {
            return None;
        }
        let Some(SlotValue::Path(path @ PathRef::Edges(_))) = self.slots.first()?.as_ref() else {
            return None;
        };
        let solids = crate::plane_dialog::solids(state);
        let len = planora_feature::planes::path_length(
            &state.document,
            path,
            &solids,
            &state.kernel.tolerance,
        )
        .ok()??;
        if len <= 0.0 {
            return None;
        }
        let (v, formula) = number_value(
            state,
            &self.text,
            (self.value, self.formula.as_deref()),
            unit_of(Some(from))?,
            "",
        )
        .ok()?;
        if formula.is_some() {
            return None;
        }
        let out = if from == Proportional {
            v * len
        } else {
            v / len
        };
        out.is_finite().then_some(out)
    }

    /// Setzt das Zahlenfeld auf den Wert `v` ohne Formel, in der Einheit `unit`.
    pub fn set_number(&mut self, v: f64, unit: ParamUnit, scope: &ParamScope) {
        self.text = stored_text(v, None, unit, scope);
        self.text_unit = unit;
        self.value = v;
        self.formula = None;
    }

    /// Wählt die Größe `e` (nur Einträge aus `extents`; `main` Felder der Methode). „Auf Objekt“
    /// bringt ein Feld für das Objekt, das aktiv wird; die anderen nehmen es wieder weg. `true`,
    /// wenn sich die Größe geändert hat (dann muss das Fenster das Zahlenfeld neu prüfen).
    pub fn set_extent(&mut self, e: ExtentChoice, extents: &[ExtentChoice], main: usize) -> bool {
        if self.extent == Some(e) || !extents.contains(&e) {
            return false;
        }
        self.extent = Some(e);
        let n = main + usize::from(e == ExtentChoice::ToObject);
        self.slots.resize(n, None);
        self.active = if e == ExtentChoice::ToObject {
            n - 1
        } else {
            first_empty(&self.slots)
        };
        true
    }

    /// Setzt das Häkchen „Tangentenkette“; bei `path` (die Methode hat einen Pfad im ersten Feld)
    /// wird ein schon gewählter Pfad aus Kanten ab seiner ersten (angeklickten) Kante neu gebildet.
    pub fn set_tangent_chain(&mut self, state: &AppState, on: bool, path: bool) {
        self.tangent_chain = on;
        if !path {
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

    /// Setzt die Inhalte der Auswahlfelder (Typwechsel); das erste leere wird aktiv.
    pub fn put_slots(&mut self, slots: Vec<Option<SlotValue>>) {
        self.active = first_empty(&slots);
        self.slots = slots;
    }

    /// Füllt das aktive Feld mit `v` und macht das nächste leere Feld aktiv.
    pub fn fill(&mut self, v: SlotValue) {
        self.slots[self.active] = Some(v);
        let n = self.slots.len();
        if let Some(next) = (1..n)
            .map(|k| (self.active + k) % n)
            .find(|k| self.slots[*k].is_none())
        {
            self.active = next;
        }
    }

    /// Was beim Typwechsel mitgeht; `number` ist die Einheit des sichtbaren Zahlenfelds, `main`
    /// die Zahl der Felder der Methode.
    pub fn carry(&self, number: Option<ParamUnit>, main: usize) -> Carry {
        Carry {
            extent: self.extent,
            number: number.map(|u| (self.text.clone(), u)),
            reference: self.reference_slot(main),
            tangent_chain: self.tangent_chain,
        }
    }

    /// Übernimmt `c` nach [`MethodFields::carry`]: die Größe samt Objekt, wenn sie in `extents`
    /// steht, und die Zahl bei gleicher Einheit. `unit_for` gibt die Einheit des Zahlenfelds zur
    /// Größe (`None`: keines).
    pub fn take_carry(
        &mut self,
        c: Carry,
        extents: &[ExtentChoice],
        main: usize,
        unit_for: impl Fn(Option<ExtentChoice>) -> Option<ParamUnit>,
    ) {
        self.tangent_chain = c.tangent_chain;
        if let Some(e) = c.extent
            && self.set_extent(e, extents, main)
        {
            self.restart_number(unit_for(self.extent));
        }
        if c.extent == Some(ExtentChoice::ToObject) && self.extent == Some(ExtentChoice::ToObject) {
            if let Some(slot) = self.slots.get_mut(main) {
                *slot = c.reference;
            }
            self.active = first_empty(&self.slots);
        }
        if let (Some((text, unit)), Some(own)) = (c.number, unit_for(self.extent))
            && unit == own
        {
            self.text = text;
            self.text_unit = unit;
        }
    }

    /// Wert des Zahlenfelds in `unit` (Bezeichnung `label` für Meldungen) samt Formel unter
    /// `key`; zu große Werte ergeben eine Meldung (Winkel in Grad, sonst Längen).
    pub fn number(
        &self,
        state: &AppState,
        key: Option<FieldKey>,
        unit: ParamUnit,
        label: &str,
    ) -> Result<(f64, Option<(FieldKey, String)>), Msg> {
        let stored = (self.value, self.formula.as_deref());
        let (v, formula) = number_value(state, &self.text, stored, unit, label)?;
        Ok((v, key.zip(formula)))
    }

    /// Lage entlang Pfad nach der Größe: Absolut, Auf Objekt (braucht das Objekt `reference`),
    /// sonst Proportional; `None`, solange bei „Auf Objekt“ das Objekt fehlt.
    pub fn path_extent(&self, reference: Option<PointRef>) -> Option<PathExtent> {
        match (self.extent, reference) {
            (Some(ExtentChoice::Absolute), _) => Some(PathExtent::Absolute),
            (Some(ExtentChoice::ToObject), Some(p)) => Some(PathExtent::ToObject(p)),
            (Some(ExtentChoice::ToObject), None) => None,
            _ => Some(PathExtent::Proportional),
        }
    }
}

/// Wert und Formel eines Zahlenfelds mit dem Text `text` in `unit` (Bezeichnung `label` für
/// Meldungen); steht noch der gespeicherte Text aus `stored` (Wert, Formel) da, gelten Wert und
/// Formel unverändert. Zu große Werte ergeben eine Meldung (Winkel in Grad, sonst Längen).
pub(crate) fn number_value(
    state: &AppState,
    text: &str,
    stored: (f64, Option<&str>),
    unit: ParamUnit,
    label: &str,
) -> Result<(f64, Option<String>), Msg> {
    let scope = state.document.param_scope();
    let (v, formula) = resolve_kept(text, unit, &scope, stored.0, stored.1)
        .map_err(|e| crate::msg!("field-error", label = label, error = e))?;
    if v.abs() > MAX_COORD_MM {
        return Err(if unit == ParamUnit::Angle {
            crate::msg!(
                "edit-too-big-angle",
                label = label,
                max = MsgArg::Plain(MAX_COORD_MM)
            )
        } else {
            crate::msg!(
                "edit-too-big",
                label = label,
                max = MsgArg::LenAs(MAX_COORD_MM, format!("{MAX_COORD_MM:e}")),
                unit = MsgArg::Unit
            )
        });
    }
    Ok((v, formula))
}
