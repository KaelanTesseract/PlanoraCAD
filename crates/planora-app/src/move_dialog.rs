//! Fenster „Verschieben/Kopieren“ (TP 9 E1, Messung O1 bis O13): Auswahl der Körper, Typ und die
//! Felder je Typ. Es öffnet mit der Taste M, aus den Menüs und nach Strg+V mit den Kopien.
//!
//! Das aktive Auswahlfeld bekommt die Klicks der 3D-Ansicht und des Browsers über denselben Weg wie
//! die Fenster der Konstruktionsgeometrie ([`AppState::plane_pick`], [`AppState::snap_pick`]).
//! Die Vorschau ist eine Matrix beim Zeichnen ([`AppState::move_preview`]); erst „OK“ ändert das
//! Dokument: Kopierschritt und Verschiebeschritt zusammen in einem Rückgängig-Schritt.
//! „Abbrechen“, ✕, Esc oder ein anderer Befehl hinterlassen nichts (nach Strg+V bleiben die Kopien,
//! sie sind ein eigener Schritt davor).

use std::collections::BTreeMap;

use planora_feature::{
    BodyMove, BodyRef, DirRef, FeatureId, FeatureKind, FieldKey, Formulas, LineRef, Motion,
    ParamUnit, SnapRef, Space, face_point_frame, snap_frame,
};
use planora_i18n::tr;
use planora_math::{DMat4, DVec3, Frame};
use planora_render::{FaceRef, MovedBodies, Pick};

use crate::browser::error_color;
use crate::dialog::{Dialog, DialogSize};
use crate::formula_field::{FormulaField, names_hint, stored_text};
use crate::icons::{self, HandIcon, Icon, IconSource};
use crate::keymap::Action;
use crate::method_fields::number_value;
use crate::move_triad::{MoveTriad, TriadGrip};
use crate::msg::Msg;
use crate::plane_dialog::{
    PlaneClick, PlanePick, SlotKind, SlotValue, convert_raw, extra_choice, is_later, solids,
};
use crate::sketch_triad::Triad;
use crate::snap_pick::{SNAP_FILTER, SnapPick, snap_candidates};
use crate::state::{AppState, PickFilter};
use crate::ucs_dialog::{describe_dir, describe_snap, direction};

/// Kleiner als das ist eine Bewegung keine (mm bzw. Anteil der Drehmatrix).
const NO_MOTION: f64 = 1e-9;

/// „Objekt verschieben“: Was das Fenster bewegt. Das Feld erscheint erst ab zwei Einträgen
/// („Flächen“ kommt mit TP 13).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MoveObject {
    Bodies,
}

impl MoveObject {
    pub const ALL: [MoveObject; 1] = [MoveObject::Bodies];

    fn label(self) -> String {
        match self {
            MoveObject::Bodies => tr!("move-object-bodies"),
        }
    }
}

/// „Typ verschieben“ in der Reihenfolge des Fensters.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MoveType {
    /// „Freie Verschiebung“.
    #[default]
    Free,
    /// „Maßlich“.
    Translate,
    Rotate,
    PointToPoint,
    PointToPosition,
}

impl MoveType {
    pub const ALL: [MoveType; 5] = [
        MoveType::Free,
        MoveType::Translate,
        MoveType::Rotate,
        MoveType::PointToPoint,
        MoveType::PointToPosition,
    ];

    pub fn label(self) -> String {
        match self {
            MoveType::Free => tr!("move-type-free"),
            MoveType::Translate => tr!("move-type-translate"),
            MoveType::Rotate => tr!("move-type-rotate"),
            MoveType::PointToPoint => tr!("move-type-point-to-point"),
            MoveType::PointToPosition => tr!("move-type-point-to-position"),
        }
    }

    fn icon(self) -> IconSource {
        match self {
            MoveType::Free => IconSource::Hand(HandIcon::MoveCopy),
            MoveType::Translate => IconSource::Font(Icon::Distance),
            MoveType::Rotate => IconSource::Font(Icon::Redo),
            MoveType::PointToPoint => IconSource::Font(Icon::ToolLine),
            MoveType::PointToPosition => IconSource::Font(Icon::Coincident),
        }
    }
}

/// „Richtung“ beim Typ „Maßlich“. Komponente und Konstruktion sind bis TP 17 gleich.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MoveDirection {
    #[default]
    Component,
    Design,
    /// „Richtung auswählen“: Kante oder Achse und ein Abstand.
    Pick,
}

impl MoveDirection {
    pub const ALL: [MoveDirection; 3] = [
        MoveDirection::Component,
        MoveDirection::Design,
        MoveDirection::Pick,
    ];

    fn label(self) -> String {
        match self {
            MoveDirection::Component => tr!("move-direction-component"),
            MoveDirection::Design => tr!("move-direction-design"),
            MoveDirection::Pick => tr!("move-direction-pick"),
        }
    }
}

/// Typ und Richtung des letzten Aufrufs (O4); nur in der laufenden Sitzung, je Dokument.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MoveMemory {
    kind: MoveType,
    direction: MoveDirection,
}

/// Die Auswahlfelder des Fensters.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MoveSlot {
    /// „Auswahl“: die Körper; ein Klick nimmt einen dazu oder heraus.
    Bodies,
    /// „Kante/Achse“ bei „Richtung auswählen“.
    Direction,
    /// „Achse“ beim Drehen.
    Axis,
    /// „Ursprungspunkt“.
    From,
    /// „Zielpunkt“.
    To,
    /// „Punkt“ bei Punkt zu Position.
    Point,
    /// „Drehpunkt festlegen“ der freien Verschiebung (O10).
    Pivot,
}

impl MoveSlot {
    fn label(self) -> String {
        match self {
            MoveSlot::Bodies => tr!("move-slot-bodies"),
            MoveSlot::Direction => tr!("move-slot-direction"),
            MoveSlot::Axis => tr!("move-slot-axis"),
            MoveSlot::From => tr!("move-slot-from"),
            MoveSlot::To => tr!("move-slot-to"),
            MoveSlot::Point => tr!("move-slot-point"),
            MoveSlot::Pivot => tr!("move-pivot"),
        }
    }

    /// Hinweis im leeren Feld.
    fn prompt(self) -> String {
        match self {
            MoveSlot::Bodies => tr!("move-pick-bodies"),
            MoveSlot::Direction => SlotKind::Direction.prompt(),
            MoveSlot::Axis => tr!("move-pick-axis"),
            MoveSlot::From | MoveSlot::To | MoveSlot::Point | MoveSlot::Pivot => {
                tr!("ucs-pick-snap")
            }
        }
    }

    fn snaps(self) -> bool {
        matches!(
            self,
            MoveSlot::From | MoveSlot::To | MoveSlot::Point | MoveSlot::Pivot
        )
    }

    fn filter(self) -> PickFilter {
        match self {
            MoveSlot::Bodies => PickFilter::FACES,
            MoveSlot::Direction => SlotKind::Direction.filter(),
            MoveSlot::Axis => PickFilter {
                faces: true,
                ..SlotKind::Line.filter()
            },
            MoveSlot::From | MoveSlot::To | MoveSlot::Point | MoveSlot::Pivot => SNAP_FILTER,
        }
    }
}

/// Eine Zeile des Fensters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MoveField {
    /// „Objekt verschieben“.
    Object,
    /// „Typ verschieben“.
    Type,
    /// „Richtung“.
    Direction,
    Slot(MoveSlot),
    /// „Drehpunkt“ mit dem Knopf „Drehpunkt festlegen“.
    Pivot,
    /// „Koordinatenraum“.
    Space,
    Number(FieldKey),
    /// „Position zurücksetzen“.
    ResetPosition,
    /// „Kopie erstellen“.
    Copy,
}

/// Ein Zahlenfeld: Text und der gespeicherte Wert samt Formel, aus denen er stammt.
#[derive(Clone, Debug)]
struct Number {
    text: String,
    value: f64,
    formula: Option<String>,
}

/// Der bearbeitete Schritt, wie er beim Öffnen war.
#[derive(Clone, Debug)]
struct Editing {
    id: FeatureId,
    name: String,
    /// Stand des Schritts: Hat er sich inzwischen geändert, wird nicht übernommen.
    version: u64,
    /// Gespeicherte freie Bewegung und ihre Matrix. Kommt nichts dazu, gilt wieder genau sie.
    free: Option<(Motion, DMat4)>,
    /// Ausdrücklich gewählte Körper; ihre gemerkte Kennung zählt nicht mehr.
    repicked: Vec<BodyRef>,
}

/// Wer den Drehpunkt der freien Verschiebung gesetzt hat.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PivotOrigin {
    /// Noch niemand: Es ist kein Körper gewählt.
    Unset,
    /// Kleinste Ecke dieses Körpers (O5).
    Corner(BodyRef),
    /// Klick auf den ersten Körper oder „Drehpunkt festlegen“: bleibt.
    Chosen,
}

/// Stand beim Greifen eines Griffs: Ein abgebrochener Zug stellt ihn wieder her.
#[derive(Clone, Debug)]
struct BeforeDrag {
    triad: MoveTriad,
    numbers: BTreeMap<FieldKey, Number>,
    error: Option<Msg>,
}

/// Körper, die die Ansicht gerade nur mit einer Matrix an anderer Stelle zeichnet.
#[derive(Clone, Debug, PartialEq)]
pub struct MovePreview {
    /// Die Körper bleiben zusätzlich an ihrer Stelle stehen („Kopie erstellen“).
    pub keep_original: bool,
    pub bodies: Vec<BodyRef>,
    pub matrix: DMat4,
}

/// Offenes Fenster „Verschieben/Kopieren“.
#[derive(Clone, Debug)]
pub struct MoveDialog {
    /// `None` beim Anlegen.
    editing: Option<Editing>,
    object: MoveObject,
    bodies: Vec<BodyRef>,
    kind: MoveType,
    direction: MoveDirection,
    space: Space,
    dir: Option<DirRef>,
    axis: Option<LineRef>,
    from: Option<SnapRef>,
    to: Option<SnapRef>,
    point: Option<SnapRef>,
    numbers: BTreeMap<FieldKey, Number>,
    /// Drehpunkt, Achsen und bisherige Bewegung der freien Verschiebung.
    triad: MoveTriad,
    pivot_from: PivotOrigin,
    /// Zustand der Griffe in der Ansicht.
    pub(crate) grip: TriadGrip,
    before_drag: Option<BeforeDrag>,
    copy: bool,
    /// Nach Strg+V: „OK“ geht auch ohne Bewegung (O13).
    pasted: bool,
    /// Feld, das den nächsten Klick bekommt.
    active: MoveSlot,
    error: Option<Msg>,
    /// Ergebnis der letzten Vorschau ([`MoveDialog::sync`]); `None` vor dem ersten Bild.
    previewed: Option<Result<DMat4, Msg>>,
}

/// Einheit des Zahlenfelds `key`.
fn unit_of(key: FieldKey) -> ParamUnit {
    match key {
        FieldKey::Winkel | FieldKey::WinkelX | FieldKey::WinkelY | FieldKey::WinkelZ => {
            ParamUnit::Angle
        }
        _ => ParamUnit::Length,
    }
}

/// Ist `matrix` eine Bewegung und nicht nur die Ruhelage?
fn moves(matrix: &DMat4) -> bool {
    !matrix.abs_diff_eq(DMat4::IDENTITY, NO_MOTION)
}

/// Text des gefüllten Felds „Achse“.
fn describe_line(state: &AppState, line: &LineRef) -> String {
    let dir = match line {
        LineRef::Axis(a) => DirRef::Axis(a.clone()),
        LineRef::Revolved(f) => DirRef::Revolved(f.clone()),
    };
    describe_dir(state, &dir)
}

/// Gerade aus dem Inhalt eines Auswahlfelds.
fn line(value: SlotValue) -> Option<LineRef> {
    match value {
        SlotValue::Axis(a) => Some(LineRef::Axis(a)),
        SlotValue::Face(f) => Some(LineRef::Revolved(f)),
        _ => None,
    }
}

impl MoveDialog {
    /// Neues Fenster mit den gewählten Körpern (ohne Netz-Körper); Typ und Richtung wie beim
    /// letzten Aufruf, „Kopie erstellen“ aus.
    pub fn new(state: &AppState) -> MoveDialog {
        MoveDialog::with(state, state.selected_body_refs(), false)
    }

    /// Fenster nach Strg+V mit den eben eingefügten Körpern `bodies`.
    pub fn after_paste(state: &AppState, bodies: Vec<BodyRef>) -> MoveDialog {
        MoveDialog::with(state, bodies, true)
    }

    fn with(state: &AppState, bodies: Vec<BodyRef>, pasted: bool) -> MoveDialog {
        let mut d = MoveDialog::empty(state.move_memory);
        d.bodies = bodies;
        d.pasted = pasted;
        d.place_pivot(state);
        d.advance();
        d
    }

    /// Fenster ohne Körper und Bewegung mit Typ und Richtung aus `memory`.
    fn empty(memory: MoveMemory) -> MoveDialog {
        MoveDialog {
            editing: None,
            object: MoveObject::Bodies,
            bodies: Vec::new(),
            kind: memory.kind,
            direction: memory.direction,
            space: Space::Design,
            dir: None,
            axis: None,
            from: None,
            to: None,
            point: None,
            numbers: BTreeMap::new(),
            triad: MoveTriad::default(),
            pivot_from: PivotOrigin::Unset,
            grip: TriadGrip::default(),
            before_drag: None,
            copy: false,
            pasted: false,
            active: MoveSlot::Bodies,
            error: None,
            previewed: None,
        }
    }

    /// Fenster „Bearbeiten“ für den Schritt „Verschieben“ `id` (alt oder neu); `None` für andere
    /// Schritte. Die Ansicht muss den Stand direkt vor dem Schritt zeigen
    /// ([`AppState::begin_edit_marker`]). Bei der freien Verschiebung stehen die Felder auf 0,
    /// Neues kommt zur gespeicherten Lage dazu (O11).
    pub fn edit(state: &AppState, id: FeatureId) -> Option<MoveDialog> {
        let f = state.document.feature(id)?;
        let (bodies, motion) = match &f.kind {
            FeatureKind::MoveBodies(m) => (m.bodies.clone(), m.motion.clone()),
            FeatureKind::Move { body, delta } => {
                let motion = Motion::Translate {
                    space: Space::Component,
                    delta: *delta,
                };
                (vec![*body], motion)
            }
            _ => return None,
        };
        let mut d = MoveDialog::empty(MoveMemory::default());
        d.bodies = bodies;
        d.editing = Some(Editing {
            id,
            name: f.name.clone(),
            version: f.version(),
            free: None,
            repicked: Vec::new(),
        });
        d.load_motion(state, motion, f.formulas());
        d.triad = d.fresh_triad();
        d.place_pivot(state);
        d.advance();
        if let Some(slot) = d.lost_slot(state).map(|(slot, _)| slot) {
            d.active = slot;
        }
        Some(d)
    }

    /// Füllt Typ, Bezüge und Zahlen aus der gespeicherten Bewegung.
    fn load_motion(&mut self, state: &AppState, motion: Motion, formulas: &Formulas) {
        use FieldKey::{Abstand, Winkel, X, Y, Z};
        let xyz = |p: DVec3| vec![(X, p.x), (Y, p.y), (Z, p.z)];
        let mut numbers = Vec::new();
        self.kind = match motion {
            Motion::Free {
                rotation,
                translation,
            } => {
                let matrix = Motion::Free {
                    rotation,
                    translation,
                }
                .matrix(&state.document, &[], &state.kernel.tolerance)
                .unwrap_or(DMat4::IDENTITY);
                if let Some(e) = &mut self.editing {
                    e.free = Some((motion, matrix));
                }
                MoveType::Free
            }
            Motion::Translate { space, delta } => {
                self.direction = match space {
                    Space::Component => MoveDirection::Component,
                    Space::Design => MoveDirection::Design,
                };
                numbers = xyz(delta);
                MoveType::Translate
            }
            Motion::Along { dir, distance } => {
                self.direction = MoveDirection::Pick;
                self.dir = Some(dir);
                numbers = vec![(Abstand, distance)];
                MoveType::Translate
            }
            Motion::Rotate { axis, angle_deg } => {
                self.axis = Some(axis);
                numbers = vec![(Winkel, angle_deg)];
                MoveType::Rotate
            }
            Motion::PointToPoint { from, to } => {
                self.from = Some(from);
                self.to = Some(to);
                MoveType::PointToPoint
            }
            Motion::PointToPosition {
                point,
                space,
                position,
            } => {
                self.point = Some(point);
                self.space = space;
                numbers = xyz(position);
                MoveType::PointToPosition
            }
        };
        let scope = state.document.param_scope();
        for (key, value) in numbers {
            let formula = formulas.get(&key).cloned();
            let text = stored_text(value, formula.as_deref(), unit_of(key), &scope);
            let number = Number {
                text,
                value,
                formula,
            };
            self.numbers.insert(key, number);
        }
    }

    /// Der bearbeitete Schritt (`None` beim Anlegen).
    pub fn editing(&self) -> Option<FeatureId> {
        self.editing.as_ref().map(|e| e.id)
    }

    /// Titel des Fensters.
    pub fn title(&self) -> String {
        match &self.editing {
            Some(e) => tr!("edit-title", name = e.name.as_str()),
            None => Action::MoveCopy.label(),
        }
    }

    /// Steht „Objekt verschieben“ fest? Beim Bearbeiten (O11).
    pub fn object_locked(&self) -> bool {
        self.editing.is_some()
    }

    /// Die gewählten Körper in der Reihenfolge der Auswahl.
    pub fn bodies(&self) -> &[BodyRef] {
        &self.bodies
    }

    pub fn move_type(&self) -> MoveType {
        self.kind
    }

    pub fn direction(&self) -> MoveDirection {
        self.direction
    }

    pub fn active(&self) -> MoveSlot {
        self.active
    }

    /// Macht das Feld `slot` aktiv (Klick auf das Feld).
    pub fn set_active(&mut self, slot: MoveSlot) {
        self.active = slot;
    }

    /// Wechselt den Typ. Die Bewegung beginnt neu: Zahlen und Bezüge des alten Typs entfallen.
    /// Beim Bearbeiten einer freien Verschiebung bringt dieser Typ ihre Lage zurück (O11).
    pub fn set_type(&mut self, state: &AppState, kind: MoveType) {
        if self.kind == kind {
            return;
        }
        self.kind = kind;
        self.dir = None;
        self.axis = None;
        self.from = None;
        self.to = None;
        self.point = None;
        self.numbers.clear();
        self.error = None;
        self.triad = self.fresh_triad();
        self.pivot_from = PivotOrigin::Unset;
        self.before_drag = None;
        self.place_pivot(state);
        self.active = MoveSlot::Bodies;
        self.advance();
    }

    /// Wechselt die Richtung des Typs „Maßlich“.
    pub fn set_direction(&mut self, direction: MoveDirection) {
        if self.direction == direction {
            return;
        }
        self.direction = direction;
        self.error = None;
        self.active = MoveSlot::Bodies;
        self.advance();
    }

    /// Ist „Kopie erstellen“ an?
    pub fn copy(&self) -> bool {
        self.copy
    }

    /// Ist „Kopie erstellen“ gesperrt? In der freien Verschiebung, sobald bewegt wurde (O9).
    pub fn copy_locked(&self) -> bool {
        self.kind == MoveType::Free && moves(&self.triad.total())
    }

    /// Schaltet „Kopie erstellen“; gesperrt ohne Wirkung.
    pub fn set_copy(&mut self, copy: bool) {
        if self.editing.is_none() && !self.copy_locked() {
            self.copy = copy;
        }
    }

    /// Aktuelle Meldung des Fensters in der aktuellen Sprache.
    pub fn error(&self) -> Option<String> {
        self.error.as_ref().map(Msg::text)
    }

    /// Die Zeilen des Fensters von oben nach unten. Was zum Typ gehört, steht erst nach der
    /// Auswahl eines Körpers da, und was einen Bezug braucht, erst mit ihm (O1 bis O3).
    pub fn fields(&self) -> Vec<MoveField> {
        use FieldKey::{Abstand, Winkel, WinkelX, WinkelY, WinkelZ, X, Y, Z};
        let mut out = Vec::new();
        if MoveObject::ALL.len() > 1 {
            out.push(MoveField::Object);
        }
        out.extend([MoveField::Slot(MoveSlot::Bodies), MoveField::Type]);
        if self.bodies.is_empty() {
            return out;
        }
        let xyz = [X, Y, Z].map(MoveField::Number);
        match self.kind {
            MoveType::Free => {
                out.push(MoveField::Pivot);
                out.extend(xyz);
                out.extend([WinkelX, WinkelY, WinkelZ].map(MoveField::Number));
            }
            MoveType::Translate => {
                out.push(MoveField::Direction);
                if self.direction == MoveDirection::Pick {
                    out.push(MoveField::Slot(MoveSlot::Direction));
                    out.push(MoveField::Number(Abstand));
                } else {
                    out.extend(xyz);
                }
            }
            MoveType::Rotate => {
                out.push(MoveField::Slot(MoveSlot::Axis));
                if self.axis.is_some() {
                    out.push(MoveField::Number(Winkel));
                }
            }
            MoveType::PointToPoint => {
                out.extend([MoveSlot::From, MoveSlot::To].map(MoveField::Slot));
            }
            MoveType::PointToPosition => {
                out.push(MoveField::Slot(MoveSlot::Point));
                if self.point.is_some() {
                    out.push(MoveField::Space);
                    out.extend(xyz);
                    out.push(MoveField::ResetPosition);
                }
            }
        }
        if self.editing.is_none() {
            out.push(MoveField::Copy);
        }
        out
    }

    /// Bezeichnung des Zahlenfelds `key` beim gewählten Typ.
    fn number_label(&self, key: FieldKey) -> String {
        let position = self.kind == MoveType::PointToPosition;
        match key {
            FieldKey::X if position => tr!("move-field-position-x"),
            FieldKey::Y if position => tr!("move-field-position-y"),
            FieldKey::Z if position => tr!("move-field-position-z"),
            FieldKey::X => tr!("move-field-distance-x"),
            FieldKey::Y => tr!("move-field-distance-y"),
            FieldKey::Z => tr!("move-field-distance-z"),
            FieldKey::WinkelX => tr!("ucs-field-angle-x"),
            FieldKey::WinkelY => tr!("ucs-field-angle-y"),
            FieldKey::WinkelZ => tr!("ucs-field-angle-z"),
            FieldKey::Winkel => tr!("feature-unit-angle"),
            _ => tr!("blend-field-distance"),
        }
    }

    fn set_number(&mut self, state: &AppState, key: FieldKey, value: f64) {
        let text = stored_text(value, None, unit_of(key), &state.document.param_scope());
        let number = Number {
            text,
            value,
            formula: None,
        };
        self.numbers.insert(key, number);
    }

    /// Das Zahlenfeld `key`; noch unberührt steht es auf 0. Zu einem gewählten Punkt gehört immer
    /// eine Lage: Fehlt sie, ist das Feld leer und sperrt OK, statt den Körper zum Ursprung zu
    /// schieben.
    fn number(&self, state: &AppState, key: FieldKey) -> Number {
        if self.kind == MoveType::PointToPosition
            && self.point.is_some()
            && !self.numbers.contains_key(&key)
        {
            return Number {
                text: String::new(),
                value: 0.0,
                formula: None,
            };
        }
        self.numbers.get(&key).cloned().unwrap_or_else(|| Number {
            text: stored_text(0.0, None, unit_of(key), &state.document.param_scope()),
            value: 0.0,
            formula: None,
        })
    }

    /// Text des Zahlenfelds `key`.
    pub fn text(&self, state: &AppState, key: FieldKey) -> String {
        self.number(state, key).text
    }

    /// Setzt den Text des Zahlenfelds `key` (Zahl oder Formel).
    pub fn set_text(&mut self, state: &AppState, key: FieldKey, text: &str) {
        let mut number = self.number(state, key);
        number.text = text.to_string();
        self.numbers.insert(key, number);
        self.error = None;
        self.follow_fields(state);
    }

    fn filled(&self, slot: MoveSlot) -> bool {
        match slot {
            MoveSlot::Bodies => !self.bodies.is_empty(),
            MoveSlot::Direction => self.dir.is_some(),
            MoveSlot::Axis => self.axis.is_some(),
            MoveSlot::From => self.from.is_some(),
            MoveSlot::To => self.to.is_some(),
            MoveSlot::Point => self.point.is_some(),
            // Der Drehpunkt steht immer.
            MoveSlot::Pivot => true,
        }
    }

    /// Macht das erste leere Auswahlfeld aktiv; ist keines leer, bleibt das aktive.
    fn advance(&mut self) {
        let empty = self.fields().into_iter().find_map(|f| match f {
            MoveField::Slot(s) if !self.filled(s) => Some(s),
            _ => None,
        });
        if let Some(slot) = empty {
            self.active = slot;
        }
    }

    /// Drehpunkt, Achsen und Bewegung der freien Verschiebung.
    pub fn triad(&self) -> &MoveTriad {
        &self.triad
    }

    /// Lage, zu der die Felder der freien Verschiebung dazukommen: beim Bearbeiten die gespeicherte
    /// (O11), sonst Ruhe.
    fn base(&self) -> DMat4 {
        let free = self.editing.as_ref().and_then(|e| e.free.as_ref());
        match free {
            Some((_, matrix)) if self.kind == MoveType::Free => *matrix,
            _ => DMat4::IDENTITY,
        }
    }

    /// Triade, bevor in diesem Fenster etwas bewegt oder gewählt ist.
    fn fresh_triad(&self) -> MoveTriad {
        MoveTriad {
            done: self.base(),
            ..MoveTriad::default()
        }
    }

    /// Kam in diesem Fenster noch keine freie Bewegung dazu?
    fn untouched(&self) -> bool {
        self.triad.total().abs_diff_eq(self.base(), NO_MOTION)
    }

    /// Setzt den Drehpunkt der freien Verschiebung auf die kleinste Ecke des ersten Körpers, den es
    /// gibt (O5), beim Bearbeiten dorthin, wo sie nach der gespeicherten Bewegung liegt. Nach einer
    /// Bewegung oder einer eigenen Wahl bleibt er, wo er ist.
    fn place_pivot(&mut self, state: &AppState) {
        if self.bodies.is_empty() {
            self.forget_pivot();
            return;
        }
        let present = |b: &&BodyRef| state.body_index(**b).is_some();
        let Some(first) = self.bodies.iter().find(present).copied() else {
            return;
        };
        if self.pivot_from == PivotOrigin::Chosen
            || self.pivot_from == PivotOrigin::Corner(first)
            || !self.untouched()
        {
            return;
        }
        let extent = state.body_index(first).and_then(|j| state.body_extent(j));
        if let Some(e) = extent {
            self.triad.triad = Triad {
                origin: self.base().transform_point3(e.min),
                ..Triad::default()
            };
            self.pivot_from = PivotOrigin::Corner(first);
        }
    }

    /// Es ist kein Körper mehr gewählt: Ohne Bewegung beginnt der nächste mit eigenem Drehpunkt.
    fn forget_pivot(&mut self) {
        if self.untouched() {
            self.triad = self.fresh_triad();
            self.pivot_from = PivotOrigin::Unset;
        }
    }

    /// Stellt die Triade auf `frame`: Die Körper bleiben stehen, die Felder beginnen bei 0 (O10).
    /// Ist ein Feld gerade ungültig, zählt noch keines; dann bleiben alle stehen und gelten ab
    /// der neuen Stelle.
    fn set_pivot(&mut self, state: &AppState, frame: &Frame) {
        self.follow_fields(state);
        self.triad.place(frame);
        if self.free_motion(state).is_ok() {
            self.numbers.clear();
        }
        self.pivot_from = PivotOrigin::Chosen;
    }

    /// Wert und Formel des Zahlenfelds `key`.
    fn value(&self, state: &AppState, key: FieldKey) -> Result<(f64, Option<String>), Msg> {
        let n = self.number(state, key);
        let label = self.number_label(key);
        let stored = (n.value, n.formula.as_deref());
        number_value(state, &n.text, stored, unit_of(key), &label)
    }

    /// Bewegung aus den Feldern der freien Verschiebung, entlang der Triade (O6).
    fn free_motion(&self, state: &AppState) -> Result<DMat4, Msg> {
        use FieldKey::{WinkelX, WinkelY, WinkelZ, X, Y, Z};
        let value = |key| self.value(state, key).map(|(v, _)| v);
        let distance = DVec3::new(value(X)?, value(Y)?, value(Z)?);
        let angles = [value(WinkelX)?, value(WinkelY)?, value(WinkelZ)?];
        Ok(self.triad.motion(distance, angles))
    }

    /// Führt die Triade den Feldern nach; ist eines ungültig, zählen die Felder nicht.
    fn follow_fields(&mut self, state: &AppState) {
        if self.kind == MoveType::Free {
            self.triad.live = self.free_motion(state).unwrap_or(DMat4::IDENTITY);
        }
    }

    /// Nimmt den Körper `body` in die Auswahl oder, wenn er schon darin ist, heraus.
    /// Beim Bearbeiten macht der Klick auf einen verlorenen Körper ihn zur ausdrücklichen Wahl,
    /// und verschwundene fallen weg.
    fn toggle_body(&mut self, state: &AppState, body: BodyRef) {
        let lost = self.body_lost(state, body);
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
            e.repicked.push(body);
        }
        self.place_pivot(state);
        self.error = None;
    }

    /// Leert die Auswahl der Körper.
    pub fn clear_bodies(&mut self) {
        self.bodies.clear();
        self.forget_pivot();
        self.active = MoveSlot::Bodies;
        self.error = None;
    }

    /// Nimmt einen Klick für das aktive Feld. Ein unpassender Klick lässt es, wie es ist, und
    /// hinterlässt eine Meldung. `true`, wenn sich das Feld geändert hat.
    pub fn take_click(&mut self, state: &AppState, click: PlaneClick) -> bool {
        match self.click(state, click) {
            Ok(()) => true,
            Err(e) => {
                self.error = Some(e);
                false
            }
        }
    }

    /// Wie [`MoveDialog::take_click`]; `at` ist die getroffene Stelle einer Fläche. Der Klick auf
    /// den ersten Körper setzt die Triade dorthin, Z ist die Flächennormale (O5). Die anderen Typen
    /// haben keine Triade: Dort bleiben die Zahlen stehen.
    fn take_click_at(&mut self, state: &AppState, click: PlaneClick, at: Option<DVec3>) {
        let first = self.kind == MoveType::Free
            && self.active == MoveSlot::Bodies
            && self.bodies.is_empty();
        if self.take_click(state, click)
            && first
            && !moves(&self.triad.total())
            && let PlaneClick::View(Pick::Face(FaceRef { body, face })) = click
            && let Some(at) = at
            && let Some(b) = state.bodies.get(body)
        {
            let frame = face_point_frame(&b.solid, face, at, &state.kernel.tolerance);
            self.set_pivot(state, &frame);
        }
    }

    fn click(&mut self, state: &AppState, click: PlaneClick) -> Result<(), Msg> {
        let wrong = |slot: MoveSlot| crate::msg!("plane-wrong-pick", what = slot.prompt());
        match self.active {
            MoveSlot::Bodies => {
                // Fläche in der Ansicht oder Körperzeile im Browser.
                let j = match click {
                    PlaneClick::View(Pick::Face(f)) => f.body,
                    PlaneClick::View(Pick::Body(j)) => j,
                    _ => return Err(wrong(self.active)),
                };
                if state.is_mesh(j) {
                    return Err(crate::msg!("state-mesh-locked"));
                }
                let body = state.bodies.get(j);
                let body = body.ok_or_else(|| wrong(self.active))?.source;
                self.toggle_body(state, body);
                Ok(())
            }
            MoveSlot::Direction => {
                let value = convert_raw(state, SlotKind::Direction, click, &|_| Ok(()))?;
                if let Some(dir) = direction(value.clone()) {
                    self.check_earlier(state, Motion::Along { dir, distance: 0.0 })?;
                }
                self.take_value(value);
                Ok(())
            }
            MoveSlot::Axis => {
                let kind = match click {
                    PlaneClick::View(Pick::Face(_)) => SlotKind::Revolved,
                    _ => SlotKind::Line,
                };
                let value = convert_raw(state, kind, click, &|_| Ok(()))?;
                // Ein Torus hat im Modell keine Achse ([`LineRef::resolve`]).
                let axis = line(value).ok_or_else(|| wrong(self.active))?;
                let turn = Motion::Rotate {
                    axis: axis.clone(),
                    angle_deg: 0.0,
                };
                self.check_earlier(state, turn)?;
                axis.resolve(&state.document, &solids(state), &state.kernel.tolerance)
                    .map_err(|e| Msg::Raw(e.to_string()))?;
                self.take_axis(axis);
                Ok(())
            }
            MoveSlot::From | MoveSlot::To | MoveSlot::Point | MoveSlot::Pivot => {
                let hits = match click {
                    PlaneClick::View(pick) => snap_candidates(state, &pick),
                    PlaneClick::Standard(_) => Vec::new(),
                };
                let Ok([hit]) = <[_; 1]>::try_from(hits) else {
                    return Err(wrong(self.active));
                };
                self.snap(state, hit.snap, hit.moved)
            }
        }
    }

    /// Beim Bearbeiten zählt nur, was im Verlauf vor dem Schritt steht.
    fn check_earlier(&self, state: &AppState, motion: Motion) -> Result<(), Msg> {
        let deps = motion.dependencies();
        if deps.iter().any(|id| is_later(state, self.editing(), *id)) {
            return Err(crate::msg!("move-later-geometry"));
        }
        Ok(())
    }

    fn take_axis(&mut self, axis: LineRef) {
        self.axis = Some(axis);
        self.error = None;
        self.advance();
    }

    /// Füllt „Kante/Achse“ bzw. „Achse“ aus einem Eintrag des Menüs oder einem Klick.
    fn take_value(&mut self, value: SlotValue) {
        if self.active == MoveSlot::Axis {
            if let Some(axis) = line(value) {
                self.take_axis(axis);
            }
        } else if let Some(dir) = direction(value) {
            self.dir = Some(dir);
            self.error = None;
            self.advance();
        }
    }

    /// Übernimmt den Fangpunkt `snap` in das aktive Punktfeld; sonst sagt die Meldung, warum
    /// nicht.
    pub fn take_snap(&mut self, state: &AppState, snap: SnapRef) -> bool {
        let result = self.snap(state, snap, None);
        self.error = result.as_ref().err().cloned();
        result.is_ok()
    }

    /// `moved`: Der Fangpunkt ist in der Vorschau getroffen, um diese Bewegung versetzt.
    fn snap(&mut self, state: &AppState, snap: SnapRef, moved: Option<DMat4>) -> Result<(), Msg> {
        match self.active {
            MoveSlot::From => self.from = Some(snap),
            MoveSlot::To => self.to = Some(snap),
            MoveSlot::Point => {
                let at = position_of(state, &snap)?;
                self.point = Some(snap);
                self.set_position(state, at);
            }
            MoveSlot::Pivot => {
                let frame = frame_at(state, &snap)?;
                self.set_pivot(state, &moved.map_or(frame, |m| frame.transformed(&m)));
            }
            _ => return Err(crate::msg!("plane-wrong-pick", what = self.active.prompt())),
        }
        self.error = None;
        self.advance();
        Ok(())
    }

    fn set_position(&mut self, state: &AppState, at: DVec3) {
        for (key, value) in [FieldKey::X, FieldKey::Y, FieldKey::Z]
            .into_iter()
            .zip(at.to_array())
        {
            self.set_number(state, key, value);
        }
    }

    /// „Position zurücksetzen“: Die Felder zeigen wieder die jetzige Lage des Punkts.
    pub fn reset_position(&mut self, state: &AppState) {
        let Some(point) = &self.point else {
            return;
        };
        match position_of(state, point) {
            Ok(at) => {
                self.set_position(state, at);
                self.error = None;
            }
            Err(e) => self.error = Some(e),
        }
    }

    /// Die Bewegung aus den Feldern mit ihren Formeln; fehlt ein Bezug oder ist eine Zahl
    /// ungültig, eine Meldung.
    pub fn motion(&self, state: &AppState) -> Result<(Motion, Formulas), Msg> {
        use FieldKey::{Abstand, Winkel, X, Y, Z};
        let mut formulas = Formulas::new();
        let mut value = |key: FieldKey| -> Result<f64, Msg> {
            let (v, formula) = self.value(state, key)?;
            if let Some(f) = formula {
                formulas.insert(key, f);
            }
            Ok(v)
        };
        let missing = |slot: MoveSlot| crate::msg!("move-slot-empty", what = slot.label());
        let motion = match self.kind {
            MoveType::Free => {
                // Der Schritt speichert eine Matrix, keine Formeln (V6).
                let total = self.free_motion(state)? * self.triad.done;
                if let Some((stored, matrix)) = self.editing.as_ref().and_then(|e| e.free.as_ref())
                    && total.abs_diff_eq(*matrix, NO_MOTION)
                {
                    return Ok((stored.clone(), formulas));
                }
                let (_, rotation, translation) = total.to_scale_rotation_translation();
                Motion::Free {
                    rotation: rotation.normalize(),
                    translation,
                }
            }
            MoveType::Translate if self.direction == MoveDirection::Pick => Motion::Along {
                dir: self
                    .dir
                    .clone()
                    .ok_or_else(|| missing(MoveSlot::Direction))?,
                distance: value(Abstand)?,
            },
            MoveType::Translate => Motion::Translate {
                space: if self.direction == MoveDirection::Component {
                    Space::Component
                } else {
                    Space::Design
                },
                delta: DVec3::new(value(X)?, value(Y)?, value(Z)?),
            },
            MoveType::Rotate => Motion::Rotate {
                axis: self.axis.clone().ok_or_else(|| missing(MoveSlot::Axis))?,
                angle_deg: value(Winkel)?,
            },
            MoveType::PointToPoint => Motion::PointToPoint {
                from: self.from.clone().ok_or_else(|| missing(MoveSlot::From))?,
                to: self.to.clone().ok_or_else(|| missing(MoveSlot::To))?,
            },
            MoveType::PointToPosition => Motion::PointToPosition {
                point: self.point.clone().ok_or_else(|| missing(MoveSlot::Point))?,
                space: self.space,
                position: DVec3::new(value(X)?, value(Y)?, value(Z)?),
            },
        };
        Ok((motion, formulas))
    }

    /// Die Bewegung der Körper als Matrix, rein berechnet (das Dokument bleibt unverändert).
    pub fn preview(&self, state: &AppState) -> Result<DMat4, Msg> {
        if let Some(b) = self.bodies.iter().find(|b| self.body_lost(state, **b)) {
            return Err(crate::msg!(
                "move-error-body-missing",
                name = state.body_ref_name(*b)
            ));
        }
        let (motion, _) = self.motion(state)?;
        motion
            .matrix(&state.document, &solids(state), &state.kernel.tolerance)
            .map_err(|e| match self.lost_slot(state) {
                Some((slot, error)) => crate::msg!(
                    "move-reference-lost",
                    what = slot.label(),
                    error = error.text()
                ),
                None => Msg::Raw(e.to_string()),
            })
    }

    /// Meint der Bezug `body` keinen Körper mehr? Beim Bearbeiten auch dann, wenn an seinem Platz
    /// inzwischen ein anderer liegt als bei der letzten Berechnung des Schritts.
    fn body_lost(&self, state: &AppState, body: BodyRef) -> bool {
        let other = |e: &Editing| {
            let doc = &state.document;
            let known = doc.remembered_body_key(e.id, body);
            !e.repicked.contains(&body) && known.is_some_and(|k| k != doc.body_key(body))
        };
        state.body_index(body).is_none() || self.editing.as_ref().is_some_and(other)
    }

    /// Das erste gefüllte Bezugsfeld des Typs, dessen Bezug sich nicht (mehr) bestimmen lässt, und
    /// der Grund.
    fn lost_slot(&self, state: &AppState) -> Option<(MoveSlot, Msg)> {
        let tol = &state.kernel.tolerance;
        self.fields().into_iter().find_map(|f| {
            let MoveField::Slot(slot) = f else {
                return None;
            };
            let motion = match slot {
                MoveSlot::Direction => Motion::Along {
                    dir: self.dir.clone()?,
                    distance: 0.0,
                },
                MoveSlot::Axis => Motion::Rotate {
                    axis: self.axis.clone()?,
                    angle_deg: 0.0,
                },
                MoveSlot::From | MoveSlot::To | MoveSlot::Point => {
                    let snap = match slot {
                        MoveSlot::From => &self.from,
                        MoveSlot::To => &self.to,
                        _ => &self.point,
                    };
                    let error = frame_at(state, snap.as_ref()?).err()?;
                    return Some((slot, error));
                }
                MoveSlot::Bodies | MoveSlot::Pivot => return None,
            };
            let error = motion.matrix(&state.document, &solids(state), tol).err()?;
            Some((slot, Msg::Raw(error.to_string())))
        })
    }

    /// Geht „OK“ mit der Bewegung `matrix`? Ohne Bewegung nur mit „Kopie erstellen“ oder nach
    /// Strg+V.
    fn accepts(&self, matrix: &DMat4) -> bool {
        !self.bodies.is_empty() && (self.copy || self.pasted || moves(matrix))
    }

    /// Geht „OK“? Beim Bearbeiten auch, wenn alles bleibt, wie es war.
    pub fn ready(&self, state: &AppState) -> bool {
        self.preview(state)
            .is_ok_and(|m| self.accepts(&m) || self.unchanged(state))
    }

    /// Ergäbe „OK“ beim Bearbeiten genau den Schritt, den es schon gibt?
    fn unchanged(&self, state: &AppState) -> bool {
        let Some(e) = &self.editing else {
            return false;
        };
        let doc = &state.document;
        let renewed = |b: &BodyRef| {
            let known = doc.remembered_body_key(e.id, *b);
            known.is_some_and(|k| k != doc.body_key(*b))
        };
        let (Some(f), Ok((motion, formulas))) = (doc.feature(e.id), self.motion(state)) else {
            return false;
        };
        let bodies = self.bodies.clone();
        !self.bodies.iter().any(renewed)
            && formulas == *f.formulas()
            && doc
                .edited_move_kind(e.id, BodyMove { bodies, motion })
                .is_ok_and(|kind| kind == f.kind)
    }

    /// „OK“: Kopierschritt (mit „Kopie erstellen“) und Verschiebeschritt (nur bei einer
    /// Bewegung), zusammen ein Rückgängig-Schritt. Geht etwas schief, bleibt das Dokument
    /// unverändert und die Meldung steht im Fenster. Liefert die Körper danach. Beim Bearbeiten
    /// ändert es den Schritt an seiner Stelle, ebenfalls als ein Rückgängig-Schritt.
    pub fn ok(&mut self, state: &mut AppState) -> Result<Vec<BodyRef>, String> {
        self.remember(state);
        let result = match self.editing.clone() {
            Some(e) => self.ok_edit(state, &e),
            None => self.ok_msg(state),
        };
        if let Err(e) = &result {
            state.message = Some(e.text());
            self.error = Some(e.clone());
        }
        result.map_err(|m| m.text())
    }

    fn ok_msg(&self, state: &mut AppState) -> Result<Vec<BodyRef>, Msg> {
        if self.bodies.is_empty() {
            return Err(crate::msg!("move-error-no-body"));
        }
        let (motion, formulas) = self.motion(state)?;
        let matrix = self.preview(state)?;
        if !self.accepts(&matrix) {
            return Err(crate::msg!("move-no-motion"));
        }
        let motion = moves(&matrix).then_some((motion, formulas));
        if !self.copy && motion.is_none() {
            return Ok(self.bodies.clone());
        }
        state
            .copy_and_move(&self.bodies, self.copy, motion)
            .map_err(Msg::Raw)
    }

    fn ok_edit(&mut self, state: &mut AppState, editing: &Editing) -> Result<Vec<BodyRef>, Msg> {
        let id = editing.id;
        let current = state.document.feature(id).map(|f| f.version());
        if current != Some(editing.version) {
            return Err(crate::msg!("move-edit-stale"));
        }
        if self.bodies.is_empty() {
            return Err(crate::msg!("move-error-no-body"));
        }
        let matrix = self.preview(state)?;
        if !self.unchanged(state) {
            if !moves(&matrix) {
                return Err(crate::msg!("move-no-motion"));
            }
            let (motion, formulas) = self.motion(state)?;
            let bodies = self.bodies.clone();
            let new = BodyMove { bodies, motion };
            if let Err(e) = state.update_move(id, new, formulas, &editing.repicked) {
                // Das Zurückholen gibt jedem Schritt einen neuen Stand; der Inhalt ist der alte.
                if let (Some(own), Some(f)) = (&mut self.editing, state.document.feature(id)) {
                    own.version = f.version();
                }
                return Err(Msg::Raw(e));
            }
        }
        // Übernommen: Der Marker der Bearbeitung kehrt zurück.
        state.end_edit_of(id);
        let result = |index| BodyRef { feature: id, index };
        Ok((0..self.bodies.len()).map(result).collect())
    }

    /// Merkt Typ und Richtung für den nächsten Aufruf; ein bearbeiteter Schritt ändert sie nicht.
    fn remember(&self, state: &mut AppState) {
        if self.editing.is_none() {
            state.move_memory = MoveMemory {
                kind: self.kind,
                direction: self.direction,
            };
        }
    }

    /// Holt einen Klick ab, gibt Filter und Vorschau an Ansicht und Browser und liefert die
    /// Bewegung (oder warum es keine gibt).
    pub fn sync(&mut self, state: &mut AppState) -> Result<DMat4, Msg> {
        self.remember(state);
        state.construct_editing = self.editing();
        // Ein Körper, den es nicht mehr gibt, fällt aus der Auswahl. Beim Bearbeiten bleibt er
        // stehen und sperrt „OK“: Der Schritt soll ihn nicht still verlieren.
        if self.editing.is_none() {
            self.bodies.retain(|b| state.body_index(*b).is_some());
        }
        self.place_pivot(state);
        let mut pick = state.snap_pick.take().unwrap_or_default();
        if let Some(hit) = pick.clicked.take()
            && self.active.snaps()
        {
            let result = self.snap(state, hit.snap, hit.moved);
            self.error = result.err();
        }
        let clicked = state.plane_pick.as_mut();
        if let Some((click, at)) = clicked.and_then(|p| Some((p.clicked.take()?, p.hit.take()))) {
            self.take_click_at(state, click, at);
        }
        if self.bodies.is_empty() && self.active == MoveSlot::Pivot {
            self.active = MoveSlot::Bodies;
        }
        // Wechselt das Feld von einem Punkt weg, gelten Fangpunkte und gehaltene Fläche nicht mehr.
        if !self.active.snaps() {
            pick = SnapPick::default();
        }
        pick.active = self.active.snaps();
        state.snap_pick = Some(pick);
        state.plane_pick = Some(PlanePick {
            filter: self.active.filter(),
            clicked: None,
            hit: None,
            missed: false,
            preview: None,
            axis_preview: None,
            grip: None,
            second: None,
            point_preview: None,
        });
        state.show_chosen_bodies(&self.bodies);
        self.follow_fields(state);
        let result = self.preview(state);
        self.show_preview(state, &result);
        self.previewed = Some(result.clone());
        result
    }

    /// Gibt die Bewegung an die Ansicht. Ist in der freien Verschiebung ein Feld gerade ungültig,
    /// stehen die Körper wie die Triade dort, wo die früheren Griffe sie hingestellt haben.
    fn show_preview(&self, state: &mut AppState, result: &Result<DMat4, Msg>) {
        let matrix = match result {
            Ok(m) => Some(*m),
            Err(_) if self.kind == MoveType::Free => Some(self.triad.total()),
            Err(_) => None,
        };
        state.move_preview = matrix
            .filter(|m| moves(m) && !self.bodies.is_empty())
            .map(|matrix| MovePreview {
                keep_original: self.copy,
                bodies: self.bodies.clone(),
                matrix,
            });
    }

    /// Zeigt die Ansicht die Triade? Nur in der freien Verschiebung mit gewähltem Körper.
    pub(crate) fn triad_shown(&self) -> bool {
        self.kind == MoveType::Free && !self.bodies.is_empty()
    }

    /// Ein Griff ist gefasst: merkt den Stand für den Abbruch.
    pub(crate) fn begin_drag(&mut self) {
        self.before_drag = Some(BeforeDrag {
            triad: self.triad,
            numbers: self.numbers.clone(),
            error: self.error.clone(),
        });
    }

    /// Der Zug steht bei `values`: Die Bewegung davor ist übernommen, die übrigen Felder stehen
    /// auf 0 (O8).
    pub(crate) fn set_drag(&mut self, state: &mut AppState, values: &[(FieldKey, f64)]) {
        let Some(before) = &self.before_drag else {
            return;
        };
        self.triad = before.triad;
        self.triad.commit_handle();
        self.numbers.clear();
        self.error = None;
        for (key, value) in values {
            self.set_number(state, *key, *value);
        }
        self.follow_fields(state);
        self.show_preview(state, &self.preview(state));
    }

    /// Der Griff ist losgelassen: Der Stand gilt.
    pub(crate) fn end_drag(&mut self) {
        self.before_drag = None;
    }

    /// Der Zug ist abgebrochen: Felder und Körper stehen wieder wie vor dem Greifen.
    pub(crate) fn restore_drag(&mut self, state: &mut AppState) {
        if let Some(before) = self.before_drag.take() {
            self.triad = before.triad;
            self.numbers = before.numbers;
            self.error = before.error;
            self.show_preview(state, &self.preview(state));
        }
    }

    /// Beendet Auswahl und Vorschau (Fenster geschlossen).
    pub fn finish(state: &mut AppState) {
        crate::construct_dialog::ConstructDialog::finish(state);
        state.snap_pick = None;
        state.move_preview = None;
    }

    /// Zeigt das Fenster; `true`, solange es offen bleiben soll.
    pub fn show(&mut self, ctx: &egui::Context, state: &mut AppState) -> bool {
        let _ = self.sync(state);
        let mut open = true;
        let (mut ok, mut cancel, mut escape) = (false, false, false);
        Dialog::new(self.title(), DialogSize::Normal)
            .dock_key("move_bodies")
            // Eine Kennung für Anlegen und Bearbeiten: Das Fenster öffnet dort, wo es zuletzt stand.
            .id(egui::Id::unique("move_dialog"))
            .open(&mut open)
            .show(ctx, |ui| {
                // Abgedockt kann die Closure mehrmals je Bild laufen: Ergebnisse neu sammeln.
                ok = false;
                cancel = false;
                let (ready, field_enter) = self.rows(ui, state);
                ui.add_space(6.0);
                ui.horizontal(|ui| {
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
        let keep = if ok {
            self.ok(state).is_err()
        } else {
            let editing = self.editing();
            open && !cancel && editing.is_none_or(|id| state.document.feature(id).is_some())
        };
        if !keep {
            MoveDialog::finish(state);
        }
        keep
    }

    /// Die Zeilen und Meldungen: ob „OK“ geht und ob ein Zahlenfeld gerade mit Enter verlassen
    /// wurde.
    fn rows(&mut self, ui: &mut egui::Ui, state: &AppState) -> (bool, bool) {
        let mut field_error = None;
        let mut enter = false;
        let fields = self.fields();
        egui::Grid::new("move_fields")
            .num_columns(2)
            .show(ui, |ui| {
                for field in &fields {
                    match *field {
                        MoveField::Object => self.object_row(ui),
                        MoveField::Type => self.type_row(ui, state),
                        MoveField::Direction => self.direction_row(ui),
                        MoveField::Slot(slot) => self.slot_row(ui, state, slot),
                        MoveField::Space => self.space_row(ui),
                        MoveField::Number(key) => {
                            let error = self.number_row(ui, state, key, &mut enter);
                            field_error = field_error.take().or(error);
                        }
                        MoveField::ResetPosition => {
                            ui.label("");
                            if ui.button(tr!("move-reset-position")).clicked() {
                                self.reset_position(state);
                            }
                        }
                        MoveField::Copy => self.copy_row(ui),
                        MoveField::Pivot => self.pivot_row(ui, state),
                    }
                    ui.end_row();
                }
            });
        let numbers = |f: &MoveField| matches!(f, MoveField::Number(_));
        if fields.iter().any(numbers)
            && let Some(hint) = names_hint(&state.document.param_scope())
        {
            ui.weak(hint);
        }
        // Ein leeres Auswahlfeld sagt selbst, was fehlt; andere Gründe stehen darunter.
        let complete = fields.iter().all(|f| match f {
            MoveField::Slot(s) => self.filled(*s),
            _ => true,
        });
        let reason = match &self.previewed {
            Some(Err(e)) if complete && field_error.is_none() => Some(e.text()),
            _ => None,
        };
        let dark = ui.visuals().dark_mode;
        for e in field_error.iter().chain(&self.error()).chain(&reason) {
            ui.add_space(4.0);
            ui.colored_label(error_color(dark), e);
        }
        (field_error.is_none() && self.ready(state), enter)
    }

    fn object_row(&mut self, ui: &mut egui::Ui) {
        ui.label(tr!("move-object"));
        if self.object_locked() {
            ui.label(self.object.label());
            return;
        }
        egui::ComboBox::from_id_salt("move-object")
            .selected_text(self.object.label())
            .show_ui(ui, |ui| {
                for o in MoveObject::ALL {
                    ui.selectable_value(&mut self.object, o, o.label());
                }
            });
    }

    fn type_row(&mut self, ui: &mut egui::Ui, state: &AppState) {
        ui.label(tr!("move-type"));
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            for kind in MoveType::ALL {
                let label = kind.label();
                let chosen = self.kind == kind;
                if icons::source_toggle(ui, kind.icon(), &label, state.dark, chosen)
                    .on_hover_text(label.as_str())
                    .clicked()
                {
                    self.set_type(state, kind);
                }
            }
        });
    }

    fn direction_row(&mut self, ui: &mut egui::Ui) {
        ui.label(tr!("move-direction"));
        let mut chosen = self.direction;
        egui::ComboBox::from_id_salt("move-direction")
            .selected_text(chosen.label())
            .show_ui(ui, |ui| {
                for d in MoveDirection::ALL {
                    ui.selectable_value(&mut chosen, d, d.label());
                }
            });
        self.set_direction(chosen);
    }

    fn space_row(&mut self, ui: &mut egui::Ui) {
        let label = |space: Space| match space {
            Space::Component => tr!("move-space-component"),
            Space::Design => tr!("move-space-design"),
        };
        ui.label(tr!("move-space"));
        egui::ComboBox::from_id_salt("move-space")
            .selected_text(label(self.space))
            .show_ui(ui, |ui| {
                for s in [Space::Component, Space::Design] {
                    ui.selectable_value(&mut self.space, s, label(s));
                }
            });
    }

    fn slot_row(&mut self, ui: &mut egui::Ui, state: &AppState, slot: MoveSlot) {
        ui.label(slot.label());
        ui.push_id(slot, |ui| {
            ui.horizontal(|ui| {
                let point = |s: &SnapRef| describe_snap(state, s);
                let filled = match slot {
                    MoveSlot::Bodies => match self.bodies.len() {
                        0 => None,
                        n => Some(tr!("move-bodies-chosen", n = n)),
                    },
                    MoveSlot::Direction => self.dir.as_ref().map(|d| describe_dir(state, d)),
                    MoveSlot::Axis => self.axis.as_ref().map(|a| describe_line(state, a)),
                    MoveSlot::Pivot => None,
                    MoveSlot::From => self.from.as_ref().map(point),
                    MoveSlot::To => self.to.as_ref().map(point),
                    MoveSlot::Point => self.point.as_ref().map(point),
                };
                let text = filled.unwrap_or_else(|| slot.prompt());
                if ui.selectable_label(self.active == slot, text).clicked() {
                    self.active = slot;
                }
                let kind = match slot {
                    MoveSlot::Bodies => {
                        if !self.bodies.is_empty()
                            && ui.small_button(tr!("analysis-remove")).clicked()
                        {
                            self.clear_bodies();
                        }
                        return;
                    }
                    MoveSlot::Direction => SlotKind::Direction,
                    MoveSlot::Axis => SlotKind::Axis,
                    MoveSlot::From | MoveSlot::To | MoveSlot::Point | MoveSlot::Pivot => {
                        SlotKind::Point
                    }
                };
                // Ursprung, Grundachsen und Grundebenen ohne Klick.
                if let Some(value) = extra_choice(ui, kind) {
                    self.active = slot;
                    match value {
                        SlotValue::Point(p) => {
                            self.take_snap(state, SnapRef::Point(p));
                        }
                        value => self.take_value(value),
                    }
                }
            });
        });
    }

    /// „Drehpunkt“: Der Knopf schaltet auf die Punktwahl um und wird dabei zum Haken (O10).
    fn pivot_row(&mut self, ui: &mut egui::Ui, state: &AppState) {
        ui.label(tr!("move-pivot"));
        let picking = self.active == MoveSlot::Pivot;
        let (icon, label) = if picking {
            (Icon::EndSketch, tr!("move-pivot-done"))
        } else {
            (Icon::Coincident, tr!("move-pivot-set"))
        };
        let icon = IconSource::Font(icon);
        if icons::source_toggle(ui, icon, &label, state.dark, picking)
            .on_hover_text(label.as_str())
            .clicked()
        {
            self.active = if picking {
                MoveSlot::Bodies
            } else {
                MoveSlot::Pivot
            };
        }
    }

    /// Zeile eines Zahlenfelds; liefert dessen Fehler.
    fn number_row(
        &mut self,
        ui: &mut egui::Ui,
        state: &AppState,
        key: FieldKey,
        enter: &mut bool,
    ) -> Option<String> {
        let label = self.number_label(key);
        ui.label(label.as_str());
        let mut text = self.text(state, key);
        let before = text.clone();
        let id = ("move-field", key.file_key());
        let out = FormulaField::new(id, &mut text, unit_of(key))
            .error_below(false)
            .label(label.as_str())
            .show(ui, &state.document.param_scope());
        *enter |= crate::dialog::left_with_enter(ui, &out.response);
        if text != before {
            self.set_text(state, key, &text);
        }
        out.error
            .map(|e| tr!("field-error", label = label.as_str(), error = e))
    }

    fn copy_row(&mut self, ui: &mut egui::Ui) {
        let label = tr!("sketch-move-copy");
        ui.label("");
        let mut copy = self.copy;
        let free = !self.copy_locked();
        if ui
            .add_enabled(free, egui::Checkbox::new(&mut copy, label))
            .on_disabled_hover_text(tr!("move-copy-locked"))
            .changed()
        {
            self.set_copy(copy);
        }
    }
}

/// Jetzige Lage des Fangpunkts `snap`.
fn position_of(state: &AppState, snap: &SnapRef) -> Result<DVec3, Msg> {
    frame_at(state, snap).map(|f| f.origin)
}

/// Lage und Achsen am Fangpunkt `snap`.
fn frame_at(state: &AppState, snap: &SnapRef) -> Result<Frame, Msg> {
    let tol = &state.kernel.tolerance;
    snap_frame(&state.document, snap, &solids(state), tol).map_err(|e| Msg::Raw(e.to_string()))
}

impl AppState {
    /// Grund, warum „Verschieben/Kopieren“ gerade nicht geht: nur Netz-Körper gewählt oder kein
    /// Körper da, der sich verschieben lässt; sonst `None`.
    pub fn move_bodies_blocked(&self) -> Option<String> {
        let movable = (0..self.bodies.len()).any(|j| !self.is_mesh(j));
        let only_meshes_chosen =
            self.selected_body_refs().is_empty() && !self.body_selection().is_empty();
        if only_meshes_chosen || (!movable && !self.bodies.is_empty()) {
            Some(crate::state::mesh_locked_hint())
        } else if !movable {
            Some(tr!("move-no-body"))
        } else {
            None
        }
    }

    /// Die Vorschau für die Ansicht: Plätze der bewegten Körper in `bodies` und ihre Matrix.
    pub fn moved_bodies(&self) -> Option<MovedBodies> {
        let p = self.move_preview.as_ref()?;
        let bodies: Vec<usize> = p
            .bodies
            .iter()
            .filter_map(|r| self.body_index(*r))
            .collect();
        (!bodies.is_empty()).then(|| MovedBodies {
            bodies,
            matrix: p.matrix.as_mat4(),
            keep_original: p.keep_original,
        })
    }

    /// Wartet im offenen Fenster das Feld „Auswahl“ auf Körper?
    pub(crate) fn picking_move_bodies(&self) -> bool {
        let dialog = self.move_dialog.as_ref();
        dialog.is_some_and(|d| d.active == MoveSlot::Bodies)
    }

    /// Reicht den Klick auf die Browserzeile des Körpers `body` an das offene Fenster weiter.
    pub(crate) fn pick_move_body(&mut self, body: usize) {
        if let Some(mut dialog) = self.move_dialog.take() {
            dialog.take_click(self, PlaneClick::View(Pick::Body(body)));
            self.move_dialog = Some(dialog);
        }
    }

    /// Hebt genau die Körper `bodies` als gewählt hervor.
    fn show_chosen_bodies(&mut self, bodies: &[BodyRef]) {
        let picks = bodies.iter().filter_map(|r| self.body_index(*r));
        let picks: Vec<Pick> = picks.map(Pick::Body).collect();
        if self.selection.items() != picks.as_slice() {
            self.choose_bodies(bodies);
        }
    }

    /// Kopiert (`copy`) die Körper `bodies` und bewegt danach sie bzw. ihre Kopien: höchstens zwei
    /// Schritte, zusammen ein Rückgängig-Schritt; wählt das Ergebnis und liefert es. Bei einem
    /// Fehler bleibt das Dokument unverändert.
    fn copy_and_move(
        &mut self,
        bodies: &[BodyRef],
        copy: bool,
        motion: Option<(Motion, Formulas)>,
    ) -> Result<Vec<BodyRef>, String> {
        self.try_close_sketch()?;
        let before = self.document.snapshot();
        let moved = motion.is_some();
        match self.add_copy_and_move(bodies, copy, motion) {
            Ok(done) => {
                if copy {
                    self.count_name(&tr!("feature-label-copy-bodies"));
                }
                if moved {
                    self.count_name(&tr!("feature-label-move"));
                }
                self.refresh();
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

    fn add_copy_and_move(
        &mut self,
        bodies: &[BodyRef],
        copy: bool,
        motion: Option<(Motion, Formulas)>,
    ) -> Result<Vec<BodyRef>, String> {
        let mut bodies = bodies.to_vec();
        if copy {
            bodies = self.add_copy_step(&bodies)?;
        }
        if let Some((motion, formulas)) = motion {
            let name = self.next_name(&tr!("feature-label-move"));
            let count = bodies.len();
            let kind = FeatureKind::MoveBodies(BodyMove { bodies, motion });
            let feature = self.add_checked_named(name, kind, formulas)?;
            bodies = (0..count).map(|index| BodyRef { feature, index }).collect();
        }
        Ok(bodies)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Fehlt zu einem gewählten Punkt eine Koordinate, ist sie leer und nicht 0.
    #[test]
    fn a_missing_coordinate_is_no_zero() {
        let mut s = AppState::new();
        s.create_box(DVec3::splat(20.0)).unwrap();
        let mut d = MoveDialog::with(&s, vec![s.bodies[0].source], false);
        d.set_type(&s, MoveType::PointToPosition);
        d.point = Some(SnapRef::Point(planora_feature::planes::PointRef::Origin));
        d.set_position(&s, DVec3::new(5.0, 0.0, 0.0));
        assert!(d.ready(&s));
        d.numbers.remove(&FieldKey::Y);
        assert_eq!(d.text(&s, FieldKey::Y), "");
        assert!(d.preview(&s).is_err() && !d.ready(&s));
    }
}
