//! Fenster „Anordnung“ (TP 12): rechteckig, rund oder auf Pfad, in einem Fenster umschaltbar wie
//! in Fusion.
//! Felder und Reihenfolge nach dem Entwurf §3. Die Vorschau rechnet den Schritt wie beim
//! Übernehmen ([`FaceWindow`]); Griffe und Kästchen zeichnet [`crate::pattern_grip`].

pub(crate) mod axes;
pub(crate) mod objects;
pub(crate) mod path;

use crate::extrude_dialog::{FieldUnit, Num, labelled_number_row};
use crate::extrude_grip::LENGTH_STEP;
use crate::face_edit_step::{Editing, FaceStep, FaceWindow};
use crate::formula_field::value_field_text;
use crate::msg::Msg;
use crate::operation_ui::combo;
use crate::pattern_grip::{
    CountGrip, InstanceBox, PatternGripMove, PatternGripSpec, PatternGrips, ValueGrip,
};
use crate::plane_dialog::{PlaneClick, SlotKind, SlotValue, extra_choice, solids};
use crate::plane_grip::GripShape;
use crate::profile_pick_ui;
use crate::state::AppState;
pub use objects::ObjectType;
use objects::{ObjectPicks, RowClick};
use path::PathPicks;
use planora_feature::pattern::construct::ConstructionRef;
use planora_feature::pattern::layout::{Spread, Way};
use planora_feature::pattern::step::{
    CircleSpread, CopyNames, PathRow, PatternLayout, PatternStep, Row, instance_count,
    rect_directions,
};
use planora_feature::planes::AxisRef;
use planora_feature::{
    AxisEdgeRef, BodyRef, FeatureId, FeatureKind, FieldKey, Formulas, LineRef, ParamScope,
    ParamUnit,
};
use planora_i18n::tr;
use planora_sketch::path::{PathRun, path_steps};
use std::mem::Discriminant;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PatternType {
    Rect,
    Circle,
    Path,
}

/// Das Auswahlfeld, das Klicks der Ansicht bekommt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PatternSlot {
    Objects,
    Axes,
}

/// Vorgaben eines neuen Fensters.
const COUNT: f64 = 3.0;
const DISTANCE: f64 = 20.0;
const FULL_TURN: f64 = 360.0;

/// Zahlen des Fensters, für den Zug an einem Griff gemerkt.
#[derive(Clone, Debug, PartialEq)]
struct Numbers {
    counts: [Num; 2],
    values: [Num; 2],
    count: Num,
    angle: Num,
    path_count: Num,
    distance: Num,
    start: Num,
}

impl Numbers {
    fn new(scope: &ParamScope) -> Numbers {
        let num = |key, value| Num::new(key, value, None, scope);
        Numbers {
            counts: [num(FieldKey::Anzahl1, COUNT), num(FieldKey::Anzahl2, 1.0)],
            values: [
                num(FieldKey::Abstand1, DISTANCE),
                num(FieldKey::Abstand2, DISTANCE),
            ],
            count: num(FieldKey::Anzahl1, COUNT),
            angle: num(FieldKey::Winkel, FULL_TURN),
            path_count: num(FieldKey::Anzahl1, COUNT),
            distance: num(FieldKey::Abstand1, DISTANCE),
            start: num(FieldKey::Anteil, 0.0),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct PatternForm {
    kind: PatternType,
    objects: ObjectPicks,
    /// Achsen der rechteckigen Anordnung, höchstens zwei.
    axes: Vec<AxisRef>,
    /// Achse der runden Anordnung.
    axis: Option<LineRef>,
    path: PathPicks,
    /// Verteilung und Richtung auf dem Pfad.
    pub path_spread: Spread,
    pub path_way: Way,
    /// „Pfadrichtung“ statt „Identisch“.
    pub along: bool,
    pub spread: Spread,
    pub ways: [Way; 2],
    pub circle: CircleSpread,
    numbers: Numbers,
    /// „Unterdrückung“: Kästchen zeigen und die abgewählten Exemplare weglassen.
    pub suppress: bool,
    suppressed: Vec<[i32; 2]>,
    names: CopyNames,
    /// Art des Vorbilds, zu dem `names` gehören.
    named: Option<Discriminant<ConstructionRef>>,
    active: PatternSlot,
    editing: Option<Editing>,
    error: Option<Msg>,
    /// Die Zahlen vor dem laufenden Zug.
    grip_backup: Option<Numbers>,
    unit: FieldUnit,
}

impl PatternForm {
    fn blank(state: &AppState, kind: PatternType, objects: ObjectPicks) -> PatternForm {
        PatternForm {
            kind,
            objects,
            axes: Vec::new(),
            axis: None,
            path: PathPicks::default(),
            path_spread: Spread::default(),
            path_way: Way::default(),
            along: true,
            spread: Spread::default(),
            ways: [Way::default(); 2],
            circle: CircleSpread::default(),
            numbers: Numbers::new(&state.document.param_scope()),
            suppress: true,
            suppressed: Vec::new(),
            names: CopyNames::new(),
            named: None,
            active: PatternSlot::Objects,
            editing: None,
            error: None,
            grip_backup: None,
            unit: FieldUnit::now(),
        }
    }

    /// Neues Fenster; gewählte Körper werden übernommen, dann wartet das Feld der Achsen.
    pub fn new_create(state: &mut AppState, kind: PatternType) -> PatternForm {
        let objects = ObjectPicks::from_selection(state);
        let mut f = PatternForm::blank(state, kind, objects);
        if !f.objects.is_empty() {
            f.active = PatternSlot::Axes;
        }
        f
    }

    /// Fenster zum Bearbeiten des Schritts `id`.
    pub fn edit(state: &AppState, id: FeatureId) -> Option<PatternForm> {
        let feature = state.document.feature(id)?;
        let FeatureKind::Pattern(p) = &feature.kind else {
            return None;
        };
        let scope = state.document.param_scope();
        let num = |key: FieldKey, value: f64| {
            Num::new(key, value, feature.formulas().get(&key).cloned(), &scope)
        };
        let kind = match p.layout {
            PatternLayout::Rect { .. } => PatternType::Rect,
            PatternLayout::Circle { .. } => PatternType::Circle,
            PatternLayout::Path(_) => PatternType::Path,
        };
        let mut f = PatternForm::blank(state, kind, ObjectPicks::of(&p.objects));
        match &p.layout {
            PatternLayout::Rect { first, second } => {
                f.axes = first.axis.iter().chain(&second.axis).cloned().collect();
                f.spread = first.spread;
                f.ways = [first.way, second.way];
                f.numbers.counts = [
                    num(FieldKey::Anzahl1, first.count),
                    num(FieldKey::Anzahl2, second.count),
                ];
                f.numbers.values = [
                    num(FieldKey::Abstand1, first.value),
                    num(FieldKey::Abstand2, second.value),
                ];
            }
            PatternLayout::Circle {
                axis,
                count,
                angle,
                spread,
            } => {
                f.axis = Some(axis.clone());
                f.circle = *spread;
                f.numbers.count = num(FieldKey::Anzahl1, *count);
                f.numbers.angle = num(FieldKey::Winkel, *angle);
            }
            PatternLayout::Path(p) => {
                f.path = PathPicks::of(p);
                (f.path_spread, f.path_way, f.along) = (p.spread, p.way, p.along);
                f.numbers.path_count = num(FieldKey::Anzahl1, p.count);
                f.numbers.distance = num(FieldKey::Abstand1, p.value);
                f.numbers.start = num(FieldKey::Anteil, p.start);
            }
        }
        f.suppressed.clone_from(&p.suppressed);
        f.names.clone_from(&p.names);
        f.named = f.objects.sort();
        f.editing = Editing::of(state, id);
        Some(f)
    }

    pub fn error(&self) -> Option<String> {
        self.error.as_ref().map(Msg::text)
    }

    pub fn kind(&self) -> PatternType {
        self.kind
    }

    /// Wechselt den Typ. Objekte und die Eingaben beider Typen bleiben; die Nummern der
    /// abgewählten Exemplare meinen danach andere und fallen weg.
    pub fn set_kind(&mut self, kind: PatternType) {
        if self.kind == kind {
            return;
        }
        self.kind = kind;
        self.suppressed.clear();
        self.error = None;
        if !self.objects.is_empty() {
            self.active = PatternSlot::Axes;
        }
    }

    pub fn objects(&self) -> &[BodyRef] {
        self.objects.list()
    }

    pub fn construction(&self) -> Option<&ConstructionRef> {
        self.objects.construction()
    }

    pub fn object_type(&self) -> ObjectType {
        self.objects.kind()
    }

    pub fn set_object_type(&mut self, kind: ObjectType) {
        self.objects.set_kind(kind);
        self.active = PatternSlot::Objects;
        self.error = None;
    }

    /// Der gewählte Pfad und ob er andersherum läuft.
    pub fn path(&self) -> (&[AxisEdgeRef], bool) {
        (self.path.edges(), self.path.flip)
    }

    pub fn reverse_path(&mut self) {
        self.path.reverse();
    }

    /// Die Achsen des gewählten Typs.
    pub fn axes(&self) -> Vec<LineRef> {
        match self.kind {
            PatternType::Rect => self.axes.iter().cloned().map(LineRef::Axis).collect(),
            PatternType::Circle => self.axis.iter().cloned().collect(),
            PatternType::Path => Vec::new(),
        }
    }

    pub fn suppressed(&self) -> &[[i32; 2]] {
        &self.suppressed
    }

    pub fn active(&self) -> PatternSlot {
        self.active
    }

    pub fn activate(&mut self, slot: PatternSlot) {
        self.active = slot;
    }

    /// Setzt den Text eines Felds des gewählten Typs (Zahl oder Formel).
    pub fn set_text(&mut self, key: FieldKey, text: &str) -> bool {
        let n = &mut self.numbers;
        let field = match (self.kind, key) {
            (PatternType::Rect, FieldKey::Anzahl1) => &mut n.counts[0],
            (PatternType::Rect, FieldKey::Anzahl2) => &mut n.counts[1],
            (PatternType::Rect, FieldKey::Abstand1) => &mut n.values[0],
            (PatternType::Rect, FieldKey::Abstand2) => &mut n.values[1],
            (PatternType::Circle, FieldKey::Anzahl1) => &mut n.count,
            (PatternType::Circle, FieldKey::Winkel) => &mut n.angle,
            (PatternType::Path, FieldKey::Anzahl1) => &mut n.path_count,
            (PatternType::Path, FieldKey::Abstand1) => &mut n.distance,
            (PatternType::Path, FieldKey::Anteil) => &mut n.start,
            _ => return false,
        };
        field.text = text.to_string();
        true
    }

    /// Wählt ein Exemplar ab oder wieder an; das Original bleibt immer.
    pub fn toggle_instance(&mut self, id: [i32; 2]) {
        if id == [0, 0] {
            return;
        }
        let before = self.suppressed.len();
        self.suppressed.retain(|s| *s != id);
        if self.suppressed.len() == before {
            self.suppressed.push(id);
        }
    }

    /// Nimmt eine Achse; dieselbe noch einmal nimmt sie heraus. Bei zwei gewählten ersetzt eine
    /// weitere die zweite.
    fn take_axis(&mut self, line: LineRef) {
        match (self.kind, line) {
            (PatternType::Circle, line) => {
                self.axis = (self.axis.as_ref() != Some(&line)).then_some(line);
            }
            (PatternType::Rect, LineRef::Axis(a)) => {
                if let Some(at) = self.axes.iter().position(|b| *b == a) {
                    self.axes.remove(at);
                    if at == 0 && !self.axes.is_empty() {
                        self.swap_rows();
                    }
                } else {
                    self.axes.truncate(1);
                    self.axes.push(a);
                }
            }
            (PatternType::Rect, LineRef::Revolved(_)) | (PatternType::Path, _) => {}
        }
        self.error = None;
    }

    /// Vertauscht die Werte der beiden Richtungen; so behält eine Achse ihre Werte, wenn sie an
    /// die andere Stelle rückt.
    fn swap_rows(&mut self) {
        let n = &mut self.numbers;
        for pair in [&mut n.counts, &mut n.values] {
            let keys = [pair[0].key, pair[1].key];
            pair.swap(0, 1);
            (pair[0].key, pair[1].key) = (keys[0], keys[1]);
        }
        self.ways.swap(0, 1);
        self.suppressed.iter_mut().for_each(|id| id.swap(0, 1));
    }

    fn click(&mut self, state: &AppState, click: PlaneClick) {
        let round = self.kind == PatternType::Circle;
        let done = match self.active {
            // Eine Ebene, Achse oder ein Punkt füllt das Feld; die nächsten Klicks gelten der Lage.
            PatternSlot::Objects => self.objects.click(state, click).map(|()| {
                if self.objects.construction().is_some() {
                    self.active = PatternSlot::Axes;
                }
            }),
            PatternSlot::Axes if self.kind == PatternType::Path => self.path.click(state, click),
            PatternSlot::Axes => {
                axes::line_of_click(state, click, round).map(|line| self.take_axis(line))
            }
        };
        self.error = done.err();
    }

    /// Ein neuer Pfad beginnt am Ende neben den Objekten.
    fn aim_path(&mut self, state: &AppState) {
        if let Some(near) = self.objects.middle(state) {
            self.path.aim(state, near);
        }
    }

    /// Lage der Exemplare nach den Eingaben, dazu die Formeln der Felder.
    fn layout(&self, state: &AppState) -> Result<(PatternLayout, Formulas), Msg> {
        let scope = state.document.param_scope();
        let mut formulas = Formulas::new();
        let mut read = |n: &Num, label: String| -> Result<f64, Msg> {
            let (value, formula) = n.read_as(&label, &scope)?;
            formulas.extend(formula.map(|f| (n.key, f)));
            Ok(value)
        };
        let n = &self.numbers;
        let layout = match self.kind {
            PatternType::Rect => {
                let mut row = |i: usize| -> Result<Row, Msg> {
                    Ok(Row {
                        axis: self.axes.get(i).cloned(),
                        count: read(&n.counts[i], count_label(Some(i)))?,
                        spread: self.spread,
                        value: read(&n.values[i], distance_label(i))?,
                        way: self.ways[i],
                    })
                };
                PatternLayout::Rect {
                    first: row(0)?,
                    second: row(1)?,
                }
            }
            PatternType::Circle => PatternLayout::Circle {
                axis: self
                    .axis
                    .clone()
                    .ok_or_else(|| crate::msg!("pattern-error-no-axis"))?,
                count: read(&n.count, count_label(None))?,
                // „Voll“ zeigt kein Feld; der Winkel bleibt für später gemerkt.
                angle: match self.circle {
                    CircleSpread::Full => n.angle.value,
                    _ => read(&n.angle, tr!("pattern-field-angle"))?,
                },
                spread: self.circle,
            },
            PatternType::Path => PatternLayout::Path(PathRow {
                edges: self.path.edges().to_vec(),
                flip: self.path.flip,
                count: read(&n.path_count, count_label(None))?,
                spread: self.path_spread,
                value: read(&n.distance, tr!("pattern-field-distance"))?,
                start: read(&n.start, tr!("pattern-field-start"))?,
                way: self.path_way,
                along: self.along,
            }),
        };
        Ok((layout, formulas))
    }

    /// Pfeile, Schilder und Kästchen zu den Eingaben; ohne gültige Lage keine.
    fn grips(&self, state: &AppState) -> Option<PatternGripSpec> {
        let (layout, _) = self.layout(state).ok()?;
        let (base, size) = self.objects.anchor(state)?;
        let near = self.objects.middle(state)?;
        let (solids, tol) = (solids(state), &state.kernel.tolerance);
        let motions = layout
            .motions(&state.document, &solids, tol, || near)
            .ok()?;
        let place = |id: [i32; 2]| {
            let found = motions.iter().find(|(at, _)| *at == id);
            found.map(|(_, m)| m.transform_point3(base))
        };
        // Das Exemplar mit der höchsten Nummer der Richtung.
        let last = |row: usize| {
            let on_row = motions
                .iter()
                .map(|(id, _)| *id)
                .filter(|id| id[1 - row] == 0);
            on_row.max_by_key(|id| id[row]).and_then(place)
        };
        let mut spec = PatternGripSpec::default();
        match &layout {
            PatternLayout::Rect { first, second } => {
                let dirs = rect_directions(first, second, &state.document, &solids, tol).ok()?;
                for (i, row) in [first, second].into_iter().enumerate() {
                    let (dir, count) = (dirs[i], instance_count(row.count));
                    let sign = if row.value < 0.0 { -1.0 } else { 1.0 };
                    spec.values[i] = (count > 1).then(|| ValueGrip {
                        shape: GripShape::Distance {
                            at: base + dir * row.value,
                            dir: dir * sign,
                            value: row.value * sign,
                        },
                        dir,
                    });
                    spec.counts[i] = Some(CountGrip {
                        at: last(i)?,
                        dir: dir * sign,
                        count,
                    });
                }
            }
            PatternLayout::Circle {
                axis,
                count,
                angle,
                spread,
            } => {
                let (point, dir) = axis.resolve(&state.document, &solids, tol).ok()?;
                let center = point + dir * (base - point).dot(dir);
                let arm = base - center;
                // Liegt der Körper auf der Achse, zeigt der Arm irgendwohin quer dazu.
                let arm = if arm.length() < 1e-6 {
                    dir.any_orthonormal_vector() * size.max(1.0)
                } else {
                    arm
                };
                let turned = |deg: f64| glam::DQuat::from_axis_angle(dir, deg.to_radians()) * arm;
                spec.values[0] = (*spread != CircleSpread::Full).then(|| ValueGrip {
                    shape: GripShape::Angle {
                        center,
                        axis: dir,
                        handle: center + turned(*angle),
                        value: *angle,
                    },
                    dir,
                });
                let at = last(0)?;
                let out = at - center;
                spec.counts[0] = Some(CountGrip {
                    at,
                    dir: if out.length() < 1e-6 { arm } else { out }.normalize(),
                    count: instance_count(*count),
                });
            }
            PatternLayout::Path(p) => {
                let path = p.resolve(&state.document, &solids, tol).ok()?;
                let start = p.start * path.length();
                let run = PathRun {
                    start: p.start,
                    along: p.along,
                    near,
                };
                let count = instance_count(p.count);
                spec.values[0] = (count > 1).then(|| {
                    let dir = path.at(start + p.value).1;
                    let at = run.motion(&path, p.value).transform_point3(base);
                    let value = p.value;
                    ValueGrip {
                        shape: GripShape::Distance { at, dir, value },
                        dir,
                    }
                });
                // Startpunkt: Pfeil auf dem Pfad selbst, in mm ab seinem Anfang.
                let (at, dir) = path.at(start);
                spec.values[1] = Some(ValueGrip {
                    shape: GripShape::Distance {
                        at,
                        dir,
                        value: start,
                    },
                    dir,
                });
                let steps = path_steps(
                    count,
                    p.value,
                    p.spread == Spread::Extent,
                    p.way == Way::Symmetric,
                );
                let far = steps.iter().map(|(_, s)| *s).fold(0.0, f64::max);
                spec.counts[0] = Some(CountGrip {
                    at: last(0)?,
                    dir: path.at(start + far).1,
                    count,
                });
            }
        }
        if self.suppress {
            let boxes = motions.iter().filter(|(id, _)| *id != [0, 0]);
            spec.boxes = boxes
                .map(|(id, m)| InstanceBox {
                    id: *id,
                    at: m.transform_point3(base),
                    on: !self.suppressed.contains(id),
                })
                .collect();
        }
        Some(spec)
    }

    fn take_grip(&mut self, state: &mut AppState) {
        let Some(g) = state.pattern_grip.as_mut() else {
            return;
        };
        let (cancelled, moved, dragging) = (g.take_cancel(), g.take_move(), g.dragging());
        if cancelled {
            if let Some(old) = self.grip_backup.take() {
                self.numbers = old;
            }
        } else if let Some(m) = moved {
            let old = self.numbers.clone();
            let scope = state.document.param_scope();
            let length = self.path.resolve(state).map(|p| p.length());
            let n = &mut self.numbers;
            let round = self.kind == PatternType::Circle;
            let on_path = self.kind == PatternType::Path;
            match m {
                // Ein Pfad läuft nie rückwärts.
                PatternGripMove::Value(0, v) if on_path => {
                    n.distance.set_value(v.max(LENGTH_STEP), &scope);
                }
                PatternGripMove::Value(_, v) if on_path => {
                    if let Some(length) = length {
                        n.start.set_value((v / length).clamp(0.0, 1.0), &scope);
                    }
                }
                PatternGripMove::Count(_, c) if on_path => {
                    n.path_count.set_value(c.into(), &scope);
                }
                PatternGripMove::Value(_, v) if round => n.angle.set_value(v, &scope),
                PatternGripMove::Value(i, v) => n.values[i].set_value(v, &scope),
                PatternGripMove::Count(_, c) if round => n.count.set_value(c.into(), &scope),
                PatternGripMove::Count(i, c) => n.counts[i].set_value(c.into(), &scope),
                PatternGripMove::Toggle(id) => self.toggle_instance(id),
            }
            if !matches!(m, PatternGripMove::Toggle(_)) {
                self.grip_backup.get_or_insert(old);
            }
            self.error = None;
        }
        if !dragging {
            self.grip_backup = None;
        }
    }

    /// Zeile „Pfad“ mit „Entfernen“ und „Umkehren“.
    fn path_row(&mut self, ui: &mut egui::Ui, state: &AppState) {
        ui.label(tr!("pattern-field-path"))
            .on_hover_text(tr!("pattern-tip-path"));
        let filled = !self.path.edges().is_empty();
        ui.horizontal(|ui| {
            let on = self.active == PatternSlot::Axes;
            if ui.selectable_label(on, self.path.text(state)).clicked() {
                self.active = PatternSlot::Axes;
            }
            if filled && ui.small_button(tr!("analysis-remove")).clicked() {
                self.active = PatternSlot::Axes;
                self.error = None;
                self.path.clear();
            }
            let reverse = tr!("pattern-path-reverse");
            if filled
                && ui
                    .small_button(reverse)
                    .on_hover_text(tr!("pattern-tip-path-reverse"))
                    .clicked()
            {
                self.path.reverse();
            }
        });
        ui.end_row();
    }

    /// Zeile „Achsen“: das Feld, „Entfernen“ und das Menü der Ursprungsachsen.
    fn axes_row(&mut self, ui: &mut egui::Ui, state: &AppState) {
        if self.kind == PatternType::Path {
            return self.path_row(ui, state);
        }
        let round = self.kind == PatternType::Circle;
        let (label, tip) = if round {
            (tr!("pattern-field-axis"), tr!("pattern-tip-axis"))
        } else {
            (tr!("pattern-field-axes"), tr!("pattern-tip-axes"))
        };
        ui.label(label).on_hover_text(tip);
        let chosen = self.axes();
        let text = match chosen.as_slice() {
            [] => tr!("extrude-slot-empty"),
            [one] => axes::text(state, one),
            more => tr!("pattern-picked-axes", n = more.len()),
        };
        ui.horizontal(|ui| {
            let active = self.active == PatternSlot::Axes;
            if ui.selectable_label(active, text).clicked() {
                self.active = PatternSlot::Axes;
            }
            if !chosen.is_empty() && ui.small_button(tr!("analysis-remove")).clicked() {
                self.active = PatternSlot::Axes;
                self.error = None;
                if round {
                    self.axis = None;
                } else {
                    self.axes.clear();
                }
            }
            if let Some(SlotValue::Axis(a)) = extra_choice(ui, SlotKind::Line) {
                self.active = PatternSlot::Axes;
                self.take_axis(LineRef::Axis(a));
            }
        });
        ui.end_row();
    }
}

fn count_label(row: Option<usize>) -> String {
    match row {
        None => tr!("pattern-field-count"),
        Some(0) => tr!("pattern-field-count-1"),
        Some(_) => tr!("pattern-field-count-2"),
    }
}

fn distance_label(row: usize) -> String {
    if row == 0 {
        tr!("pattern-field-distance-1")
    } else {
        tr!("pattern-field-distance-2")
    }
}

/// Bezeichnung der Verteilung einer rechteckigen Anordnung.
pub fn spread_name(s: Spread) -> String {
    match s {
        Spread::Spacing => tr!("pattern-spread-spacing"),
        Spread::Extent => tr!("pattern-spread-extent"),
    }
}

pub fn circle_spread_name(s: CircleSpread) -> String {
    match s {
        CircleSpread::Full => tr!("pattern-spread-full"),
        CircleSpread::Angle => tr!("pattern-field-angle"),
        CircleSpread::Symmetric => tr!("extrude-direction-symmetric"),
    }
}

fn way_name(w: Way) -> String {
    match w {
        Way::One => tr!("pattern-way-one"),
        Way::Symmetric => tr!("extrude-direction-symmetric"),
    }
}

fn along_name(along: bool) -> String {
    if along {
        tr!("pattern-orientation-path")
    } else {
        tr!("pattern-orientation-identical")
    }
}

impl FaceWindow for PatternForm {
    const KEY: &'static str = "pattern";

    fn editing(&self) -> Option<&Editing> {
        self.editing.as_ref()
    }

    fn own_title(&self) -> String {
        tr!("pattern-title")
    }

    fn error_slot(&mut self) -> &mut Option<Msg> {
        &mut self.error
    }

    fn repicked(&self) -> Vec<BodyRef> {
        self.objects.repicked.clone()
    }

    fn step(&self, state: &AppState) -> Result<FaceStep, Msg> {
        let objects = self.objects.placed()?;
        if self.kind == PatternType::Path {
            if self.path.edges().is_empty() {
                return Err(crate::msg!("pattern-error-no-path"));
            }
        } else if self.axes().is_empty() {
            return Err(crate::msg!("pattern-error-no-axis"));
        }
        let (layout, formulas) = self.layout(state)?;
        // Abgewählte Exemplare außerhalb der jetzigen Anzahl sind mit dem Übernehmen vergessen.
        let mut suppressed = self.suppressed.clone();
        if !self.suppress {
            suppressed.clear();
        } else if let Ok(numbers) = layout.numbers() {
            suppressed.retain(|id| numbers.contains(id));
        }
        Ok(FaceStep {
            kind: FeatureKind::Pattern(Box::new(PatternStep {
                objects,
                layout,
                suppressed,
                names: if self.objects.sort() == self.named {
                    self.names.clone()
                } else {
                    CopyNames::new()
                },
            })),
            formulas,
            existing: None,
        })
    }

    fn take_input(&mut self, state: &mut AppState) {
        if let Some(click) = profile_pick_ui::take_view_click(state) {
            self.click(state, click);
        }
        if profile_pick_ui::take_missed_click(state) {
            self.error = None;
        }
        if let Some(done) = self.objects.take_browser_click(state) {
            self.error = done.err();
        }
        self.aim_path(state);
        self.take_grip(state);
        let scope = state.document.param_scope();
        let n = &mut self.numbers;
        let ([c1, c2], [v1, v2]) = (&mut n.counts, &mut n.values);
        let (round, angle) = (&mut n.count, &mut n.angle);
        let (path, way, start) = (&mut n.path_count, &mut n.distance, &mut n.start);
        let all = [c1, c2, v1, v2, round, angle, path, way, start];
        self.unit.sync(all, &scope);
    }

    fn publish(&mut self, state: &mut AppState) {
        let filter = match self.active {
            PatternSlot::Objects => self.objects.filter(),
            PatternSlot::Axes if self.kind == PatternType::Path => path::FILTER,
            PatternSlot::Axes => axes::filter(self.kind == PatternType::Circle),
        };
        profile_pick_ui::publish_filter(state, filter);
        let mut marks = self.objects.marks(state);
        if self.kind == PatternType::Path {
            marks.extend(self.path.marks(state));
        }
        marks.extend(self.axes().iter().filter_map(|a| axes::mark(state, a)));
        state.set_dialog_marks(marks);
        state.extrude_grip = None;
        let spec = self.grips(state);
        let old = state.pattern_grip.take();
        state.pattern_grip = spec.map(|s| PatternGrips::follow(old, s));
    }

    fn rows(
        &mut self,
        ui: &mut egui::Ui,
        state: &AppState,
        errors: &mut Vec<String>,
        field_enter: &mut bool,
    ) {
        ui.label(tr!("pattern-field-type"));
        let mut kind = self.kind;
        let kinds = [
            (PatternType::Rect, tr!("feature-label-pattern")),
            (PatternType::Circle, tr!("feature-label-pattern-circle")),
            (PatternType::Path, tr!("feature-label-pattern-path")),
        ];
        if combo(ui, "pattern-type", &mut kind, &kinds) {
            self.set_kind(kind);
        }
        ui.end_row();

        let on = self.active == PatternSlot::Objects;
        if let Some(click) = self.objects.rows(ui, state, on) {
            self.active = match click {
                RowClick::Field => PatternSlot::Objects,
                RowClick::Picked => PatternSlot::Axes,
            };
            self.error = None;
        }
        self.axes_row(ui, state);

        ui.label(tr!("pattern-field-spread"))
            .on_hover_text(tr!("pattern-tip-spread"));
        let scope = state.document.param_scope();
        let n = &mut self.numbers;
        match self.kind {
            PatternType::Rect => {
                let spreads = [Spread::Spacing, Spread::Extent].map(|s| (s, spread_name(s)));
                combo(ui, "pattern-spread", &mut self.spread, &spreads);
                ui.end_row();
                for i in 0..2 {
                    let (count, value) = (count_label(Some(i)), distance_label(i));
                    labelled_number_row(ui, &count, &mut n.counts[i], &scope, errors, field_enter)
                        .on_hover_text(tr!("pattern-tip-count"));
                    labelled_number_row(ui, &value, &mut n.values[i], &scope, errors, field_enter);
                    ui.label(if i == 0 {
                        tr!("pattern-field-way-1")
                    } else {
                        tr!("pattern-field-way-2")
                    });
                    let ways = [Way::One, Way::Symmetric].map(|w| (w, way_name(w)));
                    combo(ui, ("pattern-way", i), &mut self.ways[i], &ways);
                    ui.end_row();
                }
            }
            PatternType::Circle => {
                let spreads = [
                    CircleSpread::Full,
                    CircleSpread::Angle,
                    CircleSpread::Symmetric,
                ];
                let spreads = spreads.map(|s| (s, circle_spread_name(s)));
                combo(ui, "pattern-circle-spread", &mut self.circle, &spreads);
                ui.end_row();
                if self.circle != CircleSpread::Full {
                    let label = tr!("pattern-field-angle");
                    labelled_number_row(ui, &label, &mut n.angle, &scope, errors, field_enter);
                }
                let label = count_label(None);
                labelled_number_row(ui, &label, &mut n.count, &scope, errors, field_enter)
                    .on_hover_text(tr!("pattern-tip-count"));
            }
            PatternType::Path => {
                let spreads = [Spread::Spacing, Spread::Extent].map(|s| (s, spread_name(s)));
                combo(ui, "pattern-path-spread", &mut self.path_spread, &spreads);
                ui.end_row();
                let label = count_label(None);
                labelled_number_row(ui, &label, &mut n.path_count, &scope, errors, field_enter)
                    .on_hover_text(tr!("pattern-tip-count"));
                let label = tr!("pattern-field-distance");
                labelled_number_row(ui, &label, &mut n.distance, &scope, errors, field_enter);
                let label = tr!("pattern-field-start");
                labelled_number_row(ui, &label, &mut n.start, &scope, errors, field_enter)
                    .on_hover_text(tr!("pattern-tip-start"));
                ui.label(tr!("pattern-field-way"));
                let ways = [Way::One, Way::Symmetric].map(|w| (w, way_name(w)));
                combo(ui, "pattern-path-way", &mut self.path_way, &ways);
                ui.end_row();
                ui.label(tr!("pattern-field-orientation"))
                    .on_hover_text(tr!("pattern-tip-orientation"));
                let turns = [true, false].map(|a| (a, along_name(a)));
                combo(ui, "pattern-orientation", &mut self.along, &turns);
                ui.end_row();
            }
        }

        ui.label(tr!("pattern-field-suppress"))
            .on_hover_text(tr!("pattern-tip-suppress"));
        ui.checkbox(&mut self.suppress, "");
        ui.end_row();
    }
}

/// Zeilen im Eigenschaftenfeld.
pub fn property_rows(state: &AppState, p: &PatternStep) -> Vec<(String, String)> {
    let objects = objects::placed_text(state, &p.objects);
    let mut rows = vec![(tr!("pattern-field-objects"), objects)];
    let mut axis = |label: String, line: LineRef| rows.push((label, axes::text(state, &line)));
    match &p.layout {
        PatternLayout::Rect { first, second } => {
            for a in [first, second].into_iter().filter_map(|r| r.axis.clone()) {
                axis(tr!("pattern-field-axis"), LineRef::Axis(a));
            }
            rows.push((tr!("pattern-field-spread"), spread_name(first.spread)));
            for (i, row) in [first, second].into_iter().enumerate() {
                let count = instance_count(row.count).to_string();
                rows.push((count_label(Some(i)), count));
                let value = planora_i18n::fmt_len(row.value);
                rows.push((distance_label(i), value));
            }
        }
        PatternLayout::Circle {
            axis: line,
            count,
            angle,
            spread,
        } => {
            axis(tr!("pattern-field-axis"), line.clone());
            rows.push((tr!("pattern-field-spread"), circle_spread_name(*spread)));
            if *spread != CircleSpread::Full {
                let text = value_field_text(*angle, ParamUnit::Angle);
                rows.push((tr!("pattern-field-angle"), format!("{text}°")));
            }
            let count = instance_count(*count).to_string();
            rows.push((count_label(None), count));
        }
        PatternLayout::Path(p) => {
            rows.push((tr!("pattern-field-path"), path::text(state, &p.edges)));
            rows.push((tr!("pattern-field-spread"), spread_name(p.spread)));
            let count = instance_count(p.count).to_string();
            rows.push((count_label(None), count));
            let value = planora_i18n::fmt_len(p.value);
            rows.push((tr!("pattern-field-distance"), value));
            let start = value_field_text(p.start, ParamUnit::Number);
            rows.push((tr!("pattern-field-start"), start));
            rows.push((tr!("pattern-field-way"), way_name(p.way)));
            rows.push((tr!("pattern-field-orientation"), along_name(p.along)));
        }
    }
    if !p.suppressed.is_empty() {
        let n = p.suppressed.len().to_string();
        rows.push((tr!("pattern-props-suppressed"), n));
    }
    rows
}
