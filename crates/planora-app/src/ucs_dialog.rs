//! Fenster „Benutzerkoordinatensystem (BKS)“ (TP 7 E3, Spec 7): anlegen und bearbeiten. Felder wie
//! in Fusion: Fangpunkt ([`crate::snap_pick`]), Winkel X, Y, Z und Versatz X, Y, Z (Zahl oder
//! Formel, erst mit Fangpunkt bedienbar), Achsausrichtung mit Z- und X-Achse (beide freiwillig).
//!
//! Das aktive Feld bekommt die Klicks der 3D-Ansicht und des Browsers und bleibt aktiv, bis ein
//! anderes angeklickt wird: Die Achsfelder sind freiwillig, ein weiterer Klick soll nicht
//! unbemerkt eine Achse setzen. Ein unpassender Klick lässt das Feld, wie es ist.
//!
//! Die Vorschau sind die Griffe in der Ansicht ([`crate::ucs_grip`]), sie ziehen Winkel und
//! Versatz; nichts davon steht im Dokument; „OK“ ist genau ein
//! Rückgängig-Schritt. „Abbrechen“, ✕, Esc oder ein anderer Befehl hinterlassen nichts. Beim
//! Bearbeiten blendet die Ansicht das alte BKS aus ([`AppState::construct_editing`]), und nichts
//! ist wählbar, was nicht davor im Verlauf liegt.

use crate::browser::error_color;
use crate::dialog::{Dialog, DialogSize};
use crate::formula_field::{FormulaField, TextUnit, names_hint, stored_text, text_from_unit};
use crate::method_fields::number_value;
use crate::msg::Msg;
use crate::plane_dialog::{
    PlaneClick, PlanePick, SlotKind, SlotValue, convert_raw, describe, extra_choice, solids,
};
use crate::sketch_triad::TriadPart;
use crate::snap_pick::{SNAP_FILTER, SnapPick, builds_on_earlier, only_too_late, snap_candidates};
use crate::state::AppState;
use crate::ucs_grip::UcsGrip;
use planora_feature::planes::PointRef;
use planora_feature::{
    CurveAt, DirRef, FaceAt, FeatureId, FeatureKind, FieldKey, Formulas, ParamUnit, SnapRef,
    UcsFeature, ucs_stages,
};
use planora_i18n::tr;
use planora_math::Frame;

/// Die sechs Zahlenfelder in der Reihenfolge des Fensters.
const NUMBERS: [(FieldKey, ParamUnit); 6] = [
    (FieldKey::WinkelX, ParamUnit::Angle),
    (FieldKey::WinkelY, ParamUnit::Angle),
    (FieldKey::WinkelZ, ParamUnit::Angle),
    (FieldKey::VersatzX, ParamUnit::Length),
    (FieldKey::VersatzY, ParamUnit::Length),
    (FieldKey::VersatzZ, ParamUnit::Length),
];

/// Die Auswahlfelder des Fensters.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum UcsSlot {
    /// „Fangpunkt“.
    Snap,
    /// „Z-Achse“ der Achsausrichtung.
    ZAxis,
    /// „X-Achse“ der Achsausrichtung.
    XAxis,
}

/// Das bearbeitete BKS.
#[derive(Clone, Debug)]
struct Editing {
    id: FeatureId,
    name: String,
    /// Stand des Features beim Öffnen: Hat es sich inzwischen geändert, wird nicht übernommen.
    version: u64,
}

/// Ein Zahlenfeld: Text und der gespeicherte Wert samt Formel, aus denen er stammt.
#[derive(Clone, Debug)]
struct Number {
    text: String,
    value: f64,
    formula: Option<String>,
}

/// Offenes Fenster „Benutzerkoordinatensystem (BKS)“.
#[derive(Clone, Debug)]
pub struct UcsDialog {
    editing: Option<Editing>,
    snap: Option<SnapRef>,
    z_axis: Option<DirRef>,
    x_axis: Option<DirRef>,
    /// Wie [`NUMBERS`].
    numbers: [Number; 6],
    unit: TextUnit,
    /// Feld, das den nächsten Klick bekommt.
    active: UcsSlot,
    error: Option<Msg>,
    /// Das Feld, an dem gerade ein Griff zieht, wie es vor dem Zug war.
    before_drag: Option<(usize, Number)>,
    /// Ergebnis der letzten Vorschau ([`UcsDialog::sync`]); `None` vor dem ersten Bild.
    previewed: Option<Result<(), Msg>>,
}

impl Default for UcsDialog {
    fn default() -> UcsDialog {
        UcsDialog::new()
    }
}

/// Bezeichnung des Zahlenfelds `key`.
fn number_label(key: FieldKey) -> String {
    match key {
        FieldKey::WinkelX => tr!("ucs-field-angle-x"),
        FieldKey::WinkelY => tr!("ucs-field-angle-y"),
        FieldKey::WinkelZ => tr!("ucs-field-angle-z"),
        FieldKey::VersatzX => tr!("ucs-field-offset-x"),
        FieldKey::VersatzY => tr!("ucs-field-offset-y"),
        _ => tr!("ucs-field-offset-z"),
    }
}

/// Eigenschaftszeilen eines BKS (Eigenschaftenfeld, Zeitachse): Fangpunkt, berechneter Ursprung
/// und Achsrichtungen (nur mit Ergebnis), Winkel und Versatz (mit Formel, wo das Feld eine hat)
/// und die gesetzte Achsausrichtung, in der Reihenfolge des Fensters. `feature` liefert Formeln
/// und Ergebnis; ohne es stehen nur die Werte da.
pub fn property_rows(
    state: &AppState,
    uf: &UcsFeature,
    feature: Option<&planora_feature::Feature>,
) -> Vec<(String, String)> {
    use crate::formula_field::{formula_text, unit_value, value_text};
    use planora_i18n::fmt_num;
    let mut rows = vec![(tr!("ucs-snap-point"), describe_snap(state, &uf.snap))];
    if let Some(frame) = feature.and_then(planora_feature::Feature::ucs_frame) {
        rows.push((
            tr!("props-ucs-origin"),
            crate::properties::triple(frame.origin),
        ));
        let dir = |v: planora_math::DVec3| {
            format!(
                "{} / {} / {}",
                fmt_num(v.x, 4),
                fmt_num(v.y, 4),
                fmt_num(v.z, 4)
            )
        };
        rows.push((tr!("props-ucs-dir-x"), dir(frame.x)));
        rows.push((tr!("props-ucs-dir-y"), dir(frame.y)));
        rows.push((tr!("props-ucs-dir-z"), dir(frame.z)));
    }
    let scope = state.document.param_scope();
    let values = uf.angles.iter().chain(&uf.offsets);
    for ((key, unit), value) in NUMBERS.into_iter().zip(values) {
        let text = match feature.and_then(|f| f.formulas().get(&key)) {
            Some(formula) => format!(
                "{} {}",
                formula_text(formula, unit, &scope),
                value_text(*value, unit)
            ),
            None => unit_value(*value, unit),
        };
        rows.push((number_label(key), text));
    }
    for (label, axis) in [
        (tr!("ucs-z-axis"), &uf.z_axis),
        (tr!("ucs-x-axis"), &uf.x_axis),
    ] {
        if let Some(axis) = axis {
            rows.push((label, describe_dir(state, axis)));
        }
    }
    rows
}

/// Text des gefüllten Felds „Fangpunkt“: die Geometrie und, wo sie mehrere bietet, die Stelle.
pub(crate) fn describe_snap(state: &AppState, snap: &SnapRef) -> String {
    let (what, spot) = match snap {
        SnapRef::Point(p) => return describe(state, &SlotValue::Point(p.clone())),
        SnapRef::Curve { curve, at } => (
            describe(state, &SlotValue::Edge(curve.clone())),
            match at {
                CurveAt::Start => tr!("ucs-spot-start"),
                CurveAt::Middle => tr!("ucs-spot-middle"),
                CurveAt::End => tr!("ucs-spot-end"),
                CurveAt::Center => tr!("ucs-spot-center"),
            },
        ),
        SnapRef::Face { face, at } => (
            describe(state, &SlotValue::Face(face.clone())),
            match at {
                FaceAt::Center => tr!("ucs-spot-middle"),
                FaceAt::AxisStart => tr!("ucs-spot-axis-start"),
                FaceAt::AxisMiddle => tr!("ucs-spot-axis-middle"),
                FaceAt::AxisEnd => tr!("ucs-spot-axis-end"),
                FaceAt::OnEdge { at, .. } => match at {
                    CurveAt::Start => tr!("ucs-spot-edge-start"),
                    CurveAt::Middle => tr!("ucs-spot-edge-middle"),
                    CurveAt::End => tr!("ucs-spot-edge-end"),
                    CurveAt::Center => tr!("ucs-spot-edge-center"),
                },
            },
        ),
        SnapRef::Profile { sketch, .. } => {
            let name = state.document.feature(*sketch).map(|f| f.name.as_str());
            (
                tr!("ucs-value-profile", name = name.unwrap_or_default()),
                tr!("ucs-spot-middle"),
            )
        }
    };
    tr!("ucs-value-spot", what = what, spot = spot)
}

/// Text eines gefüllten Achsfelds.
pub(crate) fn describe_dir(state: &AppState, dir: &DirRef) -> String {
    let value = match dir {
        DirRef::Axis(a) => SlotValue::Axis(a.clone()),
        DirRef::Plane(b) => SlotValue::Base(b.clone()),
        DirRef::Revolved(f) => SlotValue::Face(f.clone()),
    };
    describe(state, &value)
}

/// Richtung aus dem Inhalt eines Auswahlfelds ([`SlotKind::Direction`]).
pub(crate) fn direction(value: SlotValue) -> Option<DirRef> {
    match value {
        SlotValue::Axis(a) => Some(DirRef::Axis(a)),
        SlotValue::Base(b) => Some(DirRef::Plane(b)),
        SlotValue::Face(f) => Some(DirRef::Revolved(f)),
        _ => None,
    }
}

impl UcsDialog {
    /// Neues, leeres Fenster; „Fangpunkt“ ist aktiv, alle Zahlen stehen auf 0.
    pub fn new() -> UcsDialog {
        UcsDialog {
            editing: None,
            snap: None,
            z_axis: None,
            x_axis: None,
            numbers: NUMBERS.map(|(_, unit)| Number {
                text: stored_text(0.0, None, unit, &planora_feature::ParamScope::default()),
                value: 0.0,
                formula: None,
            }),
            unit: TextUnit::now(),
            active: UcsSlot::Snap,
            error: None,
            before_drag: None,
            previewed: None,
        }
    }

    /// Fenster „Bearbeiten“ für das BKS `id`, gefüllt mit seinen Werten samt Formeln; `None` für
    /// andere Features.
    pub fn edit(state: &AppState, id: FeatureId) -> Option<UcsDialog> {
        let f = state.document.feature(id)?;
        let FeatureKind::Ucs(u) = &f.kind else {
            return None;
        };
        let scope = state.document.param_scope();
        let mut d = UcsDialog::new();
        d.editing = Some(Editing {
            id,
            name: f.name.clone(),
            version: f.version(),
        });
        d.snap = Some(u.snap.clone());
        d.z_axis.clone_from(&u.z_axis);
        d.x_axis.clone_from(&u.x_axis);
        let values = u.angles.iter().chain(&u.offsets);
        for ((n, (key, unit)), value) in d.numbers.iter_mut().zip(NUMBERS).zip(values) {
            n.value = *value;
            n.formula = f.formulas().get(&key).cloned();
            n.text = stored_text(*value, n.formula.as_deref(), unit, &scope);
        }
        Some(d)
    }

    /// Das bearbeitete BKS (`None` beim Anlegen).
    pub fn editing(&self) -> Option<FeatureId> {
        self.editing.as_ref().map(|e| e.id)
    }

    /// Titel des Fensters.
    pub fn title(&self) -> String {
        match &self.editing {
            Some(e) => tr!("edit-title", name = e.name.as_str()),
            None => tr!("ucs-title"),
        }
    }

    /// Das aktive Auswahlfeld.
    pub fn active(&self) -> UcsSlot {
        self.active
    }

    /// Macht das Feld `slot` aktiv (Klick auf das Feld).
    pub fn set_active(&mut self, slot: UcsSlot) {
        self.active = slot;
    }

    /// Der gewählte Fangpunkt.
    pub fn snap(&self) -> Option<&SnapRef> {
        self.snap.as_ref()
    }

    /// Die gewählte Achsrichtung des Felds `slot` („Fangpunkt“ hat keine).
    pub fn axis(&self, slot: UcsSlot) -> Option<&DirRef> {
        match slot {
            UcsSlot::Snap => None,
            UcsSlot::ZAxis => self.z_axis.as_ref(),
            UcsSlot::XAxis => self.x_axis.as_ref(),
        }
    }

    /// Leert das Achsfeld `slot`.
    pub fn clear_axis(&mut self, slot: UcsSlot) {
        match slot {
            UcsSlot::Snap => return,
            UcsSlot::ZAxis => self.z_axis = None,
            UcsSlot::XAxis => self.x_axis = None,
        }
        self.error = None;
    }

    fn number(&self, key: FieldKey) -> Option<usize> {
        NUMBERS.iter().position(|(k, _)| *k == key)
    }

    /// Text des Zahlenfelds `key` (leer für Schlüssel, die das Fenster nicht hat).
    pub fn text(&self, key: FieldKey) -> &str {
        self.number(key).map_or("", |i| &self.numbers[i].text)
    }

    /// Setzt den Text des Zahlenfelds `key` (Zahl oder Formel).
    pub fn set_text(&mut self, key: FieldKey, text: &str) {
        if let Some(i) = self.number(key) {
            self.numbers[i].text = text.to_string();
        }
    }

    /// Aktuelle Meldung des Fensters in der aktuellen Sprache.
    pub fn error(&self) -> Option<String> {
        self.error.as_ref().map(Msg::text)
    }

    /// Übernimmt den Fangpunkt `snap`, gleich welches Feld aktiv ist; beim Bearbeiten nur
    /// Geometrie, die davor im Verlauf liegt. Sonst bleibt das Feld, und die Meldung sagt warum.
    pub fn take_snap(&mut self, state: &AppState, snap: SnapRef) -> bool {
        let uf = UcsFeature::new(snap);
        if !builds_on_earlier(state, self.editing(), &uf) {
            self.error = Some(crate::msg!("ucs-later-geometry"));
            return false;
        }
        self.snap = Some(uf.snap);
        self.error = None;
        true
    }

    /// Nimmt einen Klick für das aktive Feld (Achsfelder; beim Fangpunkt Geometrie mit genau
    /// einem Fangpunkt, etwa ein Konstruktionspunkt des Baums). Ein unpassender Klick lässt das
    /// Feld, wie es ist, und hinterlässt eine Meldung. `true`, wenn das Feld gefüllt wurde.
    pub fn take_click(&mut self, state: &AppState, click: PlaneClick) -> bool {
        if self.active == UcsSlot::Snap {
            let hits = match click {
                PlaneClick::View(pick) => snap_candidates(state, &pick),
                PlaneClick::Standard(_) => Vec::new(),
            };
            if let PlaneClick::View(pick) = click
                && only_too_late(state, self.editing(), &pick)
            {
                self.error = Some(crate::msg!("ucs-later-geometry"));
                return false;
            }
            let Ok([hit]) = <[_; 1]>::try_from(hits) else {
                self.error = Some(crate::msg!("plane-wrong-pick", what = tr!("ucs-pick-snap")));
                return false;
            };
            return self.take_snap(state, hit.snap);
        }
        match convert_raw(state, SlotKind::Direction, click, &|_| Ok(())) {
            Ok(value) => self.take_direction(state, value),
            Err(e) => {
                self.error = Some(e);
                false
            }
        }
    }

    /// Füllt das aktive Achsfeld mit der Richtung aus `value`.
    fn take_direction(&mut self, state: &AppState, value: SlotValue) -> bool {
        let Some(dir) = direction(value) else {
            return false;
        };
        let uf = UcsFeature {
            z_axis: Some(dir),
            ..UcsFeature::new(SnapRef::Point(PointRef::Origin))
        };
        if !builds_on_earlier(state, self.editing(), &uf) {
            self.error = Some(crate::msg!("ucs-later-geometry"));
            return false;
        }
        match self.active {
            UcsSlot::Snap => return false,
            UcsSlot::ZAxis => self.z_axis = uf.z_axis,
            UcsSlot::XAxis => self.x_axis = uf.z_axis,
        }
        self.error = None;
        true
    }

    /// Definition und Formeln aus den Feldern; ohne Fangpunkt oder mit einer ungültigen Zahl
    /// eine Meldung.
    pub fn definition(&self, state: &AppState) -> Result<(UcsFeature, Formulas), Msg> {
        let snap = self
            .snap
            .clone()
            .ok_or_else(|| crate::msg!("ucs-snap-empty"))?;
        let mut uf = UcsFeature {
            z_axis: self.z_axis.clone(),
            x_axis: self.x_axis.clone(),
            ..UcsFeature::new(snap)
        };
        let mut formulas = Formulas::new();
        let values = uf.angles.iter_mut().chain(&mut uf.offsets);
        for ((n, (key, unit)), value) in self.numbers.iter().zip(NUMBERS).zip(values) {
            let stored = (n.value, n.formula.as_deref());
            let (v, formula) = number_value(state, &n.text, stored, unit, &number_label(key))?;
            *value = v;
            if let Some(f) = formula {
                formulas.insert(key, f);
            }
        }
        Ok((uf, formulas))
    }

    /// Lage des BKS aus den Feldern, rein berechnet (das Dokument bleibt unverändert).
    pub fn preview(&self, state: &AppState) -> Result<Frame, Msg> {
        self.stages(state).map(|(_, [.., frame])| frame)
    }

    /// Definition aus den Feldern und die Stufen ihrer Lage (für die Griffe).
    fn stages(&self, state: &AppState) -> Result<(UcsFeature, [Frame; 4]), Msg> {
        let (uf, _) = self.definition(state)?;
        let stages = ucs_stages(
            &state.document,
            &uf,
            &solids(state),
            &state.kernel.tolerance,
        )
        .map_err(|e| Msg::Raw(e.to_string()))?;
        Ok((uf, stages))
    }

    /// Holt den gezogenen Wert vom Griff in der Ansicht ab: als Zahl ins Feld, eine Formel weicht
    /// ihm; nach einem Abbruch steht das Feld wieder wie vor dem Zug.
    fn take_drag(&mut self, state: &mut AppState) {
        let Some(grip) = state.ucs_grip.as_mut() else {
            self.before_drag = None;
            return;
        };
        let (moved, cancelled) = (grip.moved.take(), std::mem::take(&mut grip.cancelled));
        let dragging = grip.drag.is_some();
        if cancelled && let Some((i, number)) = self.before_drag.take() {
            self.numbers[i] = number;
            self.error = None;
        }
        if let Some((part, v)) = moved {
            let i = match part {
                TriadPart::Handle(a) => a.index(),
                TriadPart::Axis(a) => 3 + a.index(),
                TriadPart::Plane(_) => return,
            };
            let unit = NUMBERS[i].1;
            // Wie bei den Ebenen: Längen auf dem Schritt des Zooms, Winkel auf 0,1°.
            // `+ 0.0` macht aus −0 eine 0.
            let value = if unit == ParamUnit::Angle {
                (v * 10.0).round() / 10.0 + 0.0
            } else {
                crate::plane_grip::clean_length(v)
            };
            let number = Number {
                text: stored_text(value, None, unit, &state.document.param_scope()),
                value,
                formula: None,
            };
            let old = std::mem::replace(&mut self.numbers[i], number);
            self.before_drag.get_or_insert((i, old));
            self.error = None;
        }
        if !dragging {
            self.before_drag = None;
        }
    }

    /// „OK“: legt das BKS an bzw. ändert es (ein Schritt). Lässt es sich nicht berechnen, bleibt
    /// das Dokument unverändert und die Meldung steht im Fenster.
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
        let (uf, formulas) = self.definition(state)?;
        self.preview(state)?;
        match &self.editing {
            None => state.add_ucs(uf, formulas).map_err(Msg::Raw),
            Some(e) => {
                let current = state.document.feature(e.id).map(|f| f.version());
                if current != Some(e.version) {
                    return Err(crate::feature_dialog::stale_message());
                }
                state
                    .update_ucs(e.id, uf, formulas)
                    .map(|()| e.id)
                    .map_err(Msg::Raw)
            }
        }
    }

    /// Holt einen Klick ab und gibt Filter und Vorschau an Ansicht und Browser; liefert die
    /// Vorschau (oder warum es keine gibt).
    pub fn sync(&mut self, state: &mut AppState) -> Result<Frame, Msg> {
        if let Some(from) = self.unit.changed() {
            let scope = state.document.param_scope();
            for (n, (_, unit)) in self.numbers.iter_mut().zip(NUMBERS) {
                let kept = Some((n.value, n.formula.as_deref()));
                n.text = text_from_unit(&n.text, unit, &scope, from, kept);
            }
        }
        state.construct_editing = self.editing();
        let mut pick = state.snap_pick.take().unwrap_or_default();
        if let Some(hit) = pick.clicked.take()
            && self.active == UcsSlot::Snap
        {
            self.take_snap(state, hit.snap);
        }
        if let Some(click) = state.plane_pick.as_mut().and_then(|p| p.clicked.take()) {
            self.take_click(state, click);
        }
        self.take_drag(state);
        let result = self.stages(state);
        let snapping = self.active == UcsSlot::Snap;
        // Ein Achsfeld ist aktiv: Fangpunkte und gehaltene Fläche gelten nicht mehr.
        if !snapping {
            pick = SnapPick::default();
        }
        pick.active = snapping;
        state.snap_pick = Some(pick);
        let old = state.ucs_grip;
        // Wie bei der Konstruktionsgeometrie bleibt das gefüllte Feld aktiv, wartet aber nicht mehr.
        let waiting = !snapping && self.axis(self.active).is_none();
        state.ucs_grip = result
            .as_ref()
            .ok()
            .map(|(uf, stages)| UcsGrip::follow(old, *stages, uf.angles, uf.offsets, waiting));
        state.plane_pick = Some(PlanePick {
            filter: if snapping {
                SNAP_FILTER
            } else {
                SlotKind::Direction.filter()
            },
            clicked: None,
            hit: None,
            missed: false,
            preview: None,
            axis_preview: None,
            grip: None,
            second: None,
            point_preview: None,
        });
        self.previewed = Some(result.as_ref().map(|_| ()).map_err(Clone::clone));
        result.map(|(_, [.., frame])| frame)
    }

    /// Beendet die Auswahl (Fenster geschlossen): Ansicht und Browser wählen wieder normal.
    pub fn finish(state: &mut AppState) {
        crate::construct_dialog::ConstructDialog::finish(state);
        state.snap_pick = None;
        state.ucs_grip = None;
    }

    /// Zeigt das Fenster; `true`, solange es offen bleiben soll.
    pub fn show(&mut self, ctx: &egui::Context, state: &mut AppState) -> bool {
        // Hat Esc in diesem Bild nur einen Zug am Griff abgebrochen, bleibt das Fenster offen.
        let esc_taken = state.ucs_grip.is_some_and(|g| g.esc_taken);
        let _ = self.sync(state);
        let mut open = true;
        let (mut ok, mut cancel) = (false, false);
        let editing = self.editing();
        Dialog::new(self.title(), DialogSize::Normal)
            .dock_key("ucs")
            // Eine Kennung für Anlegen und Bearbeiten: Das Fenster öffnet dort, wo es zuletzt stand.
            .id(egui::Id::unique("ucs_dialog"))
            .open(&mut open)
            .show(ctx, |ui| {
                // Abgedockt kann die Closure mehrmals je Bild laufen: Ergebnisse neu sammeln.
                ok = false;
                cancel = false;
                let (ready, field_enter) = self.fields(ui, state);
                ui.add_space(6.0);
                crate::dialog::button_row(ui, |ui| {
                    if ui
                        .add_enabled(ready, egui::Button::new(tr!("common-ok")))
                        .clicked()
                    {
                        ok = true;
                    }
                    if ui.button(tr!("common-cancel")).clicked() {
                        cancel = true;
                    }
                });
                // Esc bricht ab, Enter übernimmt (wie Fusion, auch direkt im Feld).
                let (enter, esc) = crate::surface_project_dialog::keys(ui, ready);
                ok |= enter || (field_enter && ready);
                cancel |= esc && !esc_taken;
            });
        let keep = if ok {
            self.ok(state).is_err()
        } else {
            open && !cancel && editing.is_none_or(|id| state.document.feature(id).is_some())
        };
        if !keep {
            UcsDialog::finish(state);
        }
        keep
    }

    /// Die Felder und Meldungen: ob „OK“ geht und ob ein Zahlenfeld gerade mit Enter verlassen
    /// wurde.
    fn fields(&mut self, ui: &mut egui::Ui, state: &AppState) -> (bool, bool) {
        let scope = state.document.param_scope();
        let editing = self.editing();
        let mut field_error = None;
        let mut enter = false;
        egui::Grid::new(("ucs_fields", editing))
            .num_columns(2)
            .show(ui, |ui| {
                self.snap_row(ui, state);
                // Winkel und Versatz drehen und schieben das System des Fangpunkts: vorher
                // gesperrt (gedämpft, ohne Wirkung).
                let usable = self.snap.is_some();
                for (n, (key, unit)) in self.numbers.iter_mut().zip(NUMBERS) {
                    let label = number_label(key);
                    ui.add_enabled(usable, egui::Label::new(label.as_str()));
                    ui.add_enabled_ui(usable, |ui| {
                        let id = ("ucs-field", editing, key.file_key());
                        let out = FormulaField::new(id, &mut n.text, unit)
                            .error_below(false)
                            .label(label.as_str())
                            .show(ui, &scope);
                        enter |= crate::dialog::left_with_enter(ui, &out.response);
                        if let Some(e) = out.error
                            && field_error.is_none()
                        {
                            field_error =
                                Some(tr!("field-error", label = label.as_str(), error = e));
                        }
                    });
                    ui.end_row();
                }
                ui.strong(tr!("ucs-axis-alignment"));
                ui.end_row();
                self.axis_row(ui, state, UcsSlot::ZAxis, tr!("ucs-z-axis"));
                self.axis_row(ui, state, UcsSlot::XAxis, tr!("ucs-x-axis"));
            });
        if let Some(hint) = names_hint(&scope) {
            ui.weak(hint);
        }
        // Warum die Vorschau fehlt (nur wenn der Fangpunkt gewählt ist; ein Fehler eines
        // Zahlenfelds steht schon da).
        let reason = match &self.previewed {
            Some(Err(e)) if self.snap.is_some() && field_error.is_none() => Some(e.text()),
            _ => None,
        };
        let dark = ui.visuals().dark_mode;
        for e in field_error.iter().chain(&self.error()).chain(&reason) {
            ui.add_space(4.0);
            ui.colored_label(error_color(dark), e);
        }
        let ready = matches!(self.previewed, Some(Ok(()))) && field_error.is_none();
        (ready, enter)
    }

    /// Zeile „Fangpunkt“ (der Weltursprung ohne Klick).
    fn snap_row(&mut self, ui: &mut egui::Ui, state: &AppState) {
        ui.label(tr!("ucs-snap-point"));
        ui.horizontal(|ui| {
            let text = self
                .snap
                .as_ref()
                .map_or_else(|| tr!("ucs-pick-snap"), |s| describe_snap(state, s));
            if ui
                .selectable_label(self.active == UcsSlot::Snap, text)
                .clicked()
            {
                self.active = UcsSlot::Snap;
            }
            if let Some(SlotValue::Point(p)) = extra_choice(ui, SlotKind::Point) {
                self.active = UcsSlot::Snap;
                self.take_snap(state, SnapRef::Point(p));
            }
        });
        ui.end_row();
    }

    /// Zeile eines Achsfelds (Ursprungsachsen und Grundebenen ohne Klick, „Entfernen“ leert).
    fn axis_row(&mut self, ui: &mut egui::Ui, state: &AppState, slot: UcsSlot, label: String) {
        ui.label(label);
        ui.push_id(slot, |ui| {
            ui.horizontal(|ui| {
                let filled = self.axis(slot).map(|d| describe_dir(state, d));
                let set = filled.is_some();
                let text = filled.unwrap_or_else(|| SlotKind::Direction.prompt());
                if ui.selectable_label(self.active == slot, text).clicked() {
                    self.active = slot;
                }
                if let Some(v) = extra_choice(ui, SlotKind::Direction) {
                    self.active = slot;
                    self.take_direction(state, v);
                }
                if set && ui.small_button(tr!("analysis-remove")).clicked() {
                    self.clear_axis(slot);
                }
            });
        });
        ui.end_row();
    }
}
