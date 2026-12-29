//! „Nach Begrenzung auswählen“ (TP 8 E3, Spec §7): Eine Form (Quader, Zylinder oder Kugel) steht
//! um einen gewählten Körper, dem Schwerpunkt; gewählt werden die Körper innerhalb oder außerhalb
//! der Form, mit „Geschnitten“ auch die, deren Dreiecke den Rand schneiden. Der Schwerpunktkörper
//! zählt immer mit. Jede Änderung (Schwerpunkt, Form, Auswahltyp, Haken, Maß, Griff) wählt sofort
//! neu; OK behält die Auswahl, Abbrechen stellt die alte her. Kein Rückgängig-Schritt.
//!
//! Lebenszyklus, Wiederherstellen und Kandidaten kommen aus [`crate::select_tools`]
//! ([`SelectWindow`], [`Saved`], [`pickable_bodies`]); die Klassifizierung aus
//! [`planora_mesh::classify`]. Die Ansicht zeigt die Form als Linien mit Tiefenprüfung
//! ([`strokes`]) und Pfeilgriffe für die Maße (Zugmathematik des Ebenen-Griffs,
//! [`crate::plane_grip`]); ein Klick auf einen Körper setzt den Schwerpunkt
//! ([`AppState::boundary_pick`]).
//!
//! Im Bau festgelegt (nicht gemessen, Prüfpunkt Handtest; Gründe in `offene-punkte.md`): Die Form
//! sitzt im Mittelpunkt des Hüllquaders des Schwerpunktkörpers, achsparallel zur Welt. Vorgaben
//! aus dem Hüllquader: Quader X/Y/Z = seine Kanten, Zylinder X-Achse = Länge in X und Radius = halbe
//! größere Kante in Y/Z, Kugel Radius = halbe größte Kante. Ein neuer Schwerpunkt setzt die Maße
//! wieder auf seine Vorgaben. Ein Körper, der die Form umschließt, ohne sie zu berühren, liegt
//! außen. Netzkörper zählen mit ihrem Anzeigenetz; Körper ohne Dreiecke zählen nie (außer als
//! Schwerpunkt).

use crate::center_of_mass::ComPick;
use crate::curvature_map_dialog::{format_limit, input_changed};
use crate::dialog::{Dialog, DialogSize};
use crate::extrude_grip::{LENGTH_STEP, Pointer, snap};
use crate::keymap::Action;
use crate::min_radius_dialog::{length_from_unit, length_in_unit};
use crate::plane_grip::{
    GripDrag, GripShape, Map, PlaneGrip, clean_length, dragged, grab, nearest, paint_one,
};
use crate::select_tools::{Saved, SelectWindow, begin, pickable_bodies};
use crate::selection::SelectMode;
use crate::state::AppState;
use crate::theme;
use crate::workspace::{DocTab, Workspace};
use egui::{Pos2, Rect};
use planora_i18n::{DisplayUnit, current_unit, parse_num, tr};
use planora_math::DVec3;
use planora_mesh::{BoundShape, Inside, classify};
use planora_render::{Pick, StrokeVertex, StrokeView};

/// Platz des Fensters ([`crate::detach::DIALOG_KEYS`]).
pub const DOCK_KEY: &str = "select_by_boundary";

/// Kleinstes Maß der Form (mm).
const MIN_SIZE: f64 = LENGTH_STEP;

/// Strichstärke der Form in der Ansicht (logische Punkte).
const SHAPE_WIDTH: f32 = 1.5;

/// Teilung der Kreise von Zylinder und Kugel.
const CIRCLE_SEGMENTS: usize = 64;

/// „Begrenzungsform“.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShapeKind {
    Box,
    Cylinder,
    Sphere,
}

/// „Auswahltyp“.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BoundaryMode {
    /// „Innere Begrenzung“: Körper in der Form.
    Inner,
    /// „Äußere Begrenzung“: Körper außerhalb der Form.
    Outer,
}

/// Was die Ansicht vom offenen Fenster zeichnet und woran sie zieht: Lage und Form, die
/// Pfeilgriffe (Werte sind halbe Maße bzw. Radien in mm) und ein Abbruch eines Zugs mit Esc.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BoundaryView {
    pub center: DVec3,
    pub shape: BoundShape,
    grips: [Option<PlaneGrip>; 3],
}

impl BoundaryView {
    /// Nimmt ein Griff den Zeiger?
    pub fn busy(&self) -> bool {
        self.grips.iter().flatten().any(PlaneGrip::busy)
    }

    /// Wird gerade ein Griff gezogen? Dann gehört Esc dem Griff (nimmt den Zug zurück), nicht
    /// dem Fenster.
    pub fn dragging(&self) -> bool {
        self.grips.iter().flatten().any(|g| g.drag.is_some())
    }

    /// Hat Esc in diesem Bild nur einen Zug abgebrochen (das Fenster bleibt offen)?
    pub fn esc_taken(&self) -> bool {
        self.grips.iter().flatten().any(|g| g.esc_taken)
    }
}

/// Richtungen der Griffe je Form: Quader X, Y, Z; Zylinder Länge (X) und Radius (Y); Kugel
/// Radius (X).
fn grip_dirs(shape: &BoundShape) -> [Option<DVec3>; 3] {
    match shape {
        BoundShape::Box { .. } => [Some(DVec3::X), Some(DVec3::Y), Some(DVec3::Z)],
        BoundShape::Cylinder { .. } => [Some(DVec3::X), Some(DVec3::Y), None],
        BoundShape::Sphere { .. } => [Some(DVec3::X), None, None],
    }
}

/// Wert des Griffs `i` (halbes Maß bzw. Radius).
fn grip_value(shape: &BoundShape, i: usize) -> f64 {
    match (*shape, i) {
        (BoundShape::Box { half }, i) => half[i.min(2)],
        (BoundShape::Cylinder { half_len, .. }, 0) => half_len,
        (BoundShape::Cylinder { radius, .. }, _) => radius,
        (BoundShape::Sphere { radius }, _) => radius,
    }
}

/// Befehlsfenster „Nach Begrenzung auswählen“.
#[derive(Clone, Debug, PartialEq)]
pub struct BoundaryDialog {
    /// „Schwerpunkt“: Index des Körpers in `bodies`.
    pub center: Option<usize>,
    /// „Begrenzungsform“.
    pub kind: ShapeKind,
    /// „Auswahltyp“.
    pub mode: BoundaryMode,
    /// „Geschnitten“: Körper, die den Rand schneiden, zählen mit.
    pub crossing: bool,
    /// Quader X, Y, Z (volle Kantenlängen, mm).
    pub box_size: DVec3,
    /// Zylinder „X-Achse“ (volle Länge entlang X, mm).
    pub cylinder_length: f64,
    /// Zylinder „Radius“ (mm).
    pub cylinder_radius: f64,
    /// Kugel „Radius“ (mm).
    pub sphere_radius: f64,
    hits: usize,
    saved: Saved,
    /// Schon als laufender Befehl gemeldet (ab dann beendet es ein anderer Befehl).
    registered: bool,
}

impl BoundaryDialog {
    /// Öffnet mit Quader, Innere Begrenzung, ohne „Geschnitten“. Ein vorgewählter, wählbarer
    /// Körper wird Schwerpunkt (mit seinen Maßen als Vorgabe); die Auswahl wird gemerkt und durch
    /// die Treffer ersetzt.
    pub fn open(state: &mut AppState) -> BoundaryDialog {
        let pre = state.selection.items().iter().find_map(|p| match *p {
            Pick::Body(j) if state.is_body_pickable(j) => Some(j),
            _ => None,
        });
        let mut d = BoundaryDialog {
            center: None,
            kind: ShapeKind::Box,
            mode: BoundaryMode::Inner,
            crossing: false,
            box_size: DVec3::ZERO,
            cylinder_length: 0.0,
            cylinder_radius: 0.0,
            sphere_radius: 0.0,
            hits: 0,
            saved: Saved::capture(state),
            registered: false,
        };
        state.boundary_pick = Some(ComPick::default());
        d.set_center(state, pre);
        d
    }

    /// Setzt den Schwerpunkt (oder leert ihn), mit den Maßen seines Hüllquaders als Vorgabe, und
    /// wählt neu.
    pub fn set_center(&mut self, state: &mut AppState, center: Option<usize>) {
        self.center = center.filter(|j| *j < state.bodies.len());
        if let Some(e) = self.center.and_then(|j| state.body_extent(j)) {
            let size = (e.max - e.min).max(DVec3::splat(MIN_SIZE));
            self.box_size = size;
            self.cylinder_length = size.x;
            self.cylinder_radius = size.y.max(size.z) / 2.0;
            self.sphere_radius = size.max_element() / 2.0;
        }
        self.select(state);
    }

    /// Ändert Felder (Form, Auswahltyp, Haken, Maße) und wählt sofort neu. Maße unter dem
    /// kleinsten Wert werden angehoben.
    pub fn edit(&mut self, state: &mut AppState, f: impl FnOnce(&mut BoundaryDialog)) {
        f(self);
        let fix = |v: f64| {
            if v.is_finite() {
                v.max(MIN_SIZE)
            } else {
                MIN_SIZE
            }
        };
        self.box_size = DVec3::new(
            fix(self.box_size.x),
            fix(self.box_size.y),
            fix(self.box_size.z),
        );
        self.cylinder_length = fix(self.cylinder_length);
        self.cylinder_radius = fix(self.cylinder_radius);
        self.sphere_radius = fix(self.sphere_radius);
        self.select(state);
    }

    /// Mittelpunkt der Form: Mitte des Hüllquaders des Schwerpunktkörpers.
    pub fn center_point(&self, state: &AppState) -> Option<DVec3> {
        let e = state.body_extent(self.center?)?;
        Some((e.min + e.max) / 2.0)
    }

    /// Die Form mit den Maßen der Felder.
    pub fn shape(&self) -> BoundShape {
        match self.kind {
            ShapeKind::Box => BoundShape::Box {
                half: self.box_size / 2.0,
            },
            ShapeKind::Cylinder => BoundShape::Cylinder {
                radius: self.cylinder_radius,
                half_len: self.cylinder_length / 2.0,
            },
            ShapeKind::Sphere => BoundShape::Sphere {
                radius: self.sphere_radius,
            },
        }
    }

    /// Die Treffer, aufsteigend: wählbare Körper nach Auswahltyp und „Geschnitten“, dazu immer
    /// der Schwerpunktkörper. Ohne Schwerpunkt keine.
    pub fn hits(&self, state: &AppState) -> Vec<Pick> {
        let (Some(center), Some(at)) = (self.center, self.center_point(state)) else {
            return Vec::new();
        };
        let shape = self.shape();
        let wanted = |inside: Inside| match (self.mode, inside) {
            (_, Inside::Partly) => self.crossing,
            (BoundaryMode::Inner, Inside::Fully) | (BoundaryMode::Outer, Inside::Outside) => true,
            _ => false,
        };
        let mut out: Vec<Pick> = pickable_bodies(state)
            .filter(|&j| {
                j == center || {
                    let mesh = &state.bodies[j].mesh;
                    // Ein Körper ohne Dreiecke hat keine Lage: Er zählt weder innen noch außen.
                    !mesh.indices.is_empty() && wanted(classify(mesh, at, &shape))
                }
            })
            .map(Pick::Body)
            .collect();
        if !out.contains(&Pick::Body(center)) {
            out.push(Pick::Body(center));
            out.sort_by_key(|p| match p {
                Pick::Body(j) => *j,
                _ => usize::MAX,
            });
        }
        out
    }

    /// Zahl der Treffer beim letzten Wählen.
    pub fn hit_count(&self) -> usize {
        self.hits
    }

    /// Geht OK? Nur mit Schwerpunkt (dann gibt es mindestens einen Treffer).
    pub fn can_apply(&self) -> bool {
        self.center.is_some() && self.hits > 0
    }

    /// Wählt die Treffer (ersetzt die Auswahl, kein Schritt) und zeigt die Form neu.
    fn select(&mut self, state: &mut AppState) {
        let picks = self.hits(state);
        self.hits = picks.len();
        state.apply_selection(&picks, SelectMode::Replace);
        self.publish(state);
    }

    /// Schreibt Form und Griffe in die Ansicht und den Schwerpunkt in den Wahlmodus.
    fn publish(&self, state: &mut AppState) {
        let pick = state.boundary_pick.get_or_insert_with(ComPick::default);
        pick.chosen = self.center.into_iter().collect();
        let Some(center) = self.center_point(state) else {
            state.boundary_view = None;
            return;
        };
        let shape = self.shape();
        let old = state.boundary_view.map(|v| v.grips);
        let dirs = grip_dirs(&shape);
        let grips = std::array::from_fn(|i| {
            dirs[i].map(|dir| {
                let value = grip_value(&shape, i);
                let g = GripShape::Distance {
                    at: center + dir * value,
                    dir,
                    value,
                };
                // Ein Griff der anderen Form beginnt neu.
                let same = state.boundary_view.is_some_and(|v| {
                    std::mem::discriminant(&v.shape) == std::mem::discriminant(&shape)
                });
                PlaneGrip::follow(old.and_then(|o| o[i]).filter(|_| same), g)
            })
        });
        state.boundary_view = Some(BoundaryView {
            center,
            shape,
            grips,
        });
    }

    /// Holt Klicks auf Körper (neuer Schwerpunkt) und gezogene Griffwerte aus der Ansicht ab und
    /// wählt dann neu. In jedem Bild des Fensters gerufen.
    pub fn sync(&mut self, state: &mut AppState) {
        let clicked = state
            .boundary_pick
            .as_mut()
            .and_then(|p| std::mem::take(&mut p.clicked).pop());
        if let Some(j) = clicked {
            // Einzelfeld: ein anderer Körper ersetzt den Schwerpunkt, derselbe leert ihn.
            let next = (self.center != Some(j)).then_some(j);
            self.set_center(state, next);
        }
        let mut moved = [None; 3];
        if let Some(v) = state.boundary_view.as_mut() {
            for (i, g) in v.grips.iter_mut().enumerate() {
                if let Some(g) = g {
                    moved[i] = g.moved.take();
                }
            }
        }
        if moved.iter().any(Option::is_some) {
            let kind = self.kind;
            // Griffwerte sind halbe Maße bzw. Radien; die Felder halten volle Maße und Radien,
            // schon beim Ziehen gerastet ([`grip_input`]).
            let full = |v: f64| clean_length(2.0 * v);
            let radius = clean_length;
            self.edit(state, |d| match kind {
                ShapeKind::Box => {
                    for (i, m) in moved.iter().enumerate() {
                        if let Some(v) = m {
                            d.box_size[i] = full(*v);
                        }
                    }
                }
                ShapeKind::Cylinder => {
                    if let Some(v) = moved[0] {
                        d.cylinder_length = full(v);
                    }
                    if let Some(v) = moved[1] {
                        d.cylinder_radius = radius(v);
                    }
                }
                ShapeKind::Sphere => {
                    if let Some(v) = moved[0] {
                        d.sphere_radius = radius(v);
                    }
                }
            });
        } else if self
            .center
            .is_some_and(|j| j >= state.bodies.len() || !state.is_body_pickable(j))
        {
            // Der Körper ist weg (Neuberechnung) oder nicht mehr wählbar (Auge, Sperre,
            // Isolierung, während das Fenster offen ist): Feld leeren.
            self.set_center(state, None);
        } else {
            self.publish(state);
        }
    }

    /// Abbrechen: die alte Auswahl zurück, Form und Wahlmodus aus der Ansicht.
    pub fn cancel(self, state: &mut AppState) {
        clear_view(state);
        self.saved.restore(state);
    }

    /// Zeigt das Fenster; `Some(true)` bei OK, `Some(false)` bei Abbrechen, sonst `None`.
    fn show(&mut self, ctx: &egui::Context, state: &mut AppState) -> Option<bool> {
        // Vor dem Abholen lesen: Das Neuzeichnen der Griffe setzt die Marke zurück. Während eines
        // Zugs bleibt Esc für den Griff liegen (er nimmt den Zug zurück, `grip_input`).
        let esc_taken = state
            .boundary_view
            .is_some_and(|v| v.esc_taken() || v.dragging());
        self.sync(state);
        let unit = current_unit();
        let center_text = match self.center {
            Some(j) => state.bodies[j].name.clone(),
            None => tr!("select-boundary-pick"),
        };
        let mut kind = self.kind;
        let mut mode = self.mode;
        let mut crossing = self.crossing;
        // Maße in der Dokumenteinheit; übernommen wird nur, was die Eingabe wirklich ändert.
        let shown: Vec<f64> = self
            .lengths()
            .iter()
            .map(|v| length_in_unit(*v, unit))
            .collect();
        let mut values = shown.clone();
        let labels = self.length_labels();
        let (mut ok, mut cancel, mut esc, mut clear) = (false, false, false, false);
        let mut open = true;
        let popup_open = egui::Popup::is_any_open(ctx);
        let can_apply = self.can_apply();
        let hits = self.hits;
        let has_center = self.center.is_some();
        Dialog::new(tr!("action-select-by-boundary"), DialogSize::Normal)
            .dock_key(DOCK_KEY)
            .id(egui::Id::unique("planora_select_by_boundary_dialog"))
            .open(&mut open)
            .show_with_footer(
                ctx,
                |ui| {
                    egui::Grid::new("select_boundary_fields")
                        .num_columns(2)
                        .show(ui, |ui| {
                            ui.label(tr!("select-boundary-center"));
                            ui.horizontal(|ui| {
                                ui.label(theme::value(center_text.clone()));
                                if has_center
                                    && ui.small_button(tr!("select-boundary-clear")).clicked()
                                {
                                    clear = true;
                                }
                            });
                            ui.end_row();
                            ui.label(tr!("select-boundary-shape"));
                            egui::ComboBox::from_id_salt("select_boundary_shape")
                                .selected_text(kind_name(kind))
                                .show_ui(ui, |ui| {
                                    for k in
                                        [ShapeKind::Box, ShapeKind::Cylinder, ShapeKind::Sphere]
                                    {
                                        ui.selectable_value(&mut kind, k, kind_name(k));
                                    }
                                });
                            ui.end_row();
                            ui.label(tr!("select-boundary-type"));
                            egui::ComboBox::from_id_salt("select_boundary_type")
                                .selected_text(mode_name(mode))
                                .show_ui(ui, |ui| {
                                    for m in [BoundaryMode::Inner, BoundaryMode::Outer] {
                                        ui.selectable_value(&mut mode, m, mode_name(m));
                                    }
                                });
                            ui.end_row();
                            ui.label("");
                            ui.checkbox(&mut crossing, tr!("select-boundary-crossing"));
                            ui.end_row();
                            for (label, value) in labels.iter().zip(values.iter_mut()) {
                                ui.label(label);
                                let r = length_field(ui, value, unit);
                                // Esc im Feld (das dabei die Tastatur abgibt) bricht ab, wie
                                // im übrigen Programm.
                                if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Escape))
                                {
                                    esc = true;
                                }
                                ui.end_row();
                            }
                        });
                    ui.add_space(theme::SPACE_1);
                    ui.horizontal(|ui| {
                        ui.label(tr!("select-size-count"));
                        ui.label(theme::value(hits.to_string()));
                    });
                    if !popup_open && !esc_taken && crate::dialog::escape_pressed(ui, true) {
                        esc = true;
                    }
                },
                |ui| {
                    ui.horizontal(|ui| {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if crate::dialog::ok_pressed(ui, can_apply)
                                | ui.add_enabled(can_apply, egui::Button::new(tr!("common-ok")))
                                    .clicked()
                            {
                                ok = true;
                            }
                            if ui.button(tr!("common-cancel")).clicked() {
                                cancel = true;
                            }
                        });
                    });
                },
            );
        if clear {
            self.set_center(state, None);
        }
        let changed_lengths: Vec<Option<f64>> = values
            .iter()
            .zip(&shown)
            .map(|(v, s)| input_changed(*v, *s).then(|| length_from_unit(*v, unit)))
            .collect();
        if kind != self.kind
            || mode != self.mode
            || crossing != self.crossing
            || changed_lengths.iter().any(Option::is_some)
        {
            self.edit(state, |d| {
                d.set_lengths(&changed_lengths);
                d.kind = kind;
                d.mode = mode;
                d.crossing = crossing;
            });
        }
        if ok && self.can_apply() {
            Some(true)
        } else if cancel || esc || !open {
            Some(false)
        } else {
            None
        }
    }

    /// Die Maße der gewählten Form in der Reihenfolge der Felder (mm).
    fn lengths(&self) -> Vec<f64> {
        match self.kind {
            ShapeKind::Box => self.box_size.to_array().to_vec(),
            ShapeKind::Cylinder => vec![self.cylinder_length, self.cylinder_radius],
            ShapeKind::Sphere => vec![self.sphere_radius],
        }
    }

    /// Setzt die geänderten Maße der gewählten Form (Reihenfolge wie [`Self::lengths`]).
    fn set_lengths(&mut self, v: &[Option<f64>]) {
        let get = |i: usize| v.get(i).copied().flatten();
        match self.kind {
            ShapeKind::Box => {
                for i in 0..3 {
                    if let Some(x) = get(i) {
                        self.box_size[i] = x;
                    }
                }
            }
            ShapeKind::Cylinder => {
                if let Some(x) = get(0) {
                    self.cylinder_length = x;
                }
                if let Some(x) = get(1) {
                    self.cylinder_radius = x;
                }
            }
            ShapeKind::Sphere => {
                if let Some(x) = get(0) {
                    self.sphere_radius = x;
                }
            }
        }
    }

    fn length_labels(&self) -> Vec<String> {
        match self.kind {
            ShapeKind::Box => vec![
                tr!("select-boundary-x"),
                tr!("select-boundary-y"),
                tr!("select-boundary-z"),
            ],
            ShapeKind::Cylinder => {
                vec![tr!("select-boundary-x-axis"), tr!("select-boundary-radius")]
            }
            ShapeKind::Sphere => vec![tr!("select-boundary-radius")],
        }
    }
}

fn kind_name(k: ShapeKind) -> String {
    match k {
        ShapeKind::Box => tr!("select-boundary-box"),
        ShapeKind::Cylinder => tr!("select-boundary-cylinder"),
        ShapeKind::Sphere => tr!("select-boundary-sphere"),
    }
}

fn mode_name(m: BoundaryMode) -> String {
    match m {
        BoundaryMode::Inner => tr!("select-boundary-inner"),
        BoundaryMode::Outer => tr!("select-boundary-outer"),
    }
}

/// Längenfeld in der Dokumenteinheit (wie im Fenster „Auswahl nach Größe“), mit der Antwort für
/// Esc im Feld.
fn length_field(ui: &mut egui::Ui, value: &mut f64, unit: DisplayUnit) -> egui::Response {
    let speed = (value.abs() * 0.01).max(1e-3);
    theme::field(
        ui,
        egui::DragValue::new(value)
            .speed(speed)
            .range(0.0..=f64::MAX)
            .suffix(format!(" {}", unit.symbol()))
            .custom_formatter(|v, _| format_limit(v))
            .custom_parser(parse_num),
    )
}

/// Nimmt Form, Griffe und Wahlmodus aus der Ansicht (Fenster zu).
pub fn clear_view(state: &mut AppState) {
    state.boundary_view = None;
    state.boundary_pick = None;
}

impl SelectWindow for BoundaryDialog {
    const KEY: &'static str = DOCK_KEY;
    fn slot(tab: &mut DocTab) -> &mut Option<Self> {
        &mut tab.select_boundary
    }
    fn registered(&mut self) -> &mut bool {
        &mut self.registered
    }
    fn run(&mut self, ctx: &egui::Context, state: &mut AppState) -> Option<bool> {
        self.show(ctx, state)
    }
    fn abort(self, state: &mut AppState) {
        self.cancel(state);
    }
}

/// Befehl „Nach Begrenzung auswählen“: öffnet das Fenster (ein vorgewählter Körper wird
/// Schwerpunkt) und wählt die Treffer.
pub fn open(ws: &mut Workspace) {
    if let Some(tab) = begin::<BoundaryDialog>(ws, Action::SelectByBoundary) {
        let d = BoundaryDialog::open(&mut tab.state);
        tab.select_boundary = Some(d);
    }
}

// ---- Ansicht ----------------------------------------------------------------------------------

/// Eingabe der Ansicht für den Schwerpunkt: Der Körper unter dem Zeiger wird Hover, ein Klick
/// setzt ihn (wie die Felder „Körper“ der Prüffenster).
pub fn pick_input(response: &egui::Response, rect: Rect, state: &mut AppState) {
    crate::inspect_windows::pick_input(response, rect, state, pick_mode);
}

/// Der Wahlmodus dieses Fensters.
fn pick_mode(state: &mut AppState) -> &mut Option<ComPick> {
    &mut state.boundary_pick
}

/// Umriss von Schwerpunkt und Körper unter dem Zeiger.
pub fn pick_outlines(state: &AppState, pv: &crate::view_panes::PaneView) -> Vec<egui::Shape> {
    crate::inspect_windows::pick_outlines(state, pv, state.boundary_pick.as_ref())
}

/// Ein Bild der Griffe: Zeiger und Tasten rein; `true`, solange ein Griff den Zeiger nimmt. Zieht
/// einer, gilt nur er (wie beim Ebenen-Griff); Esc oder Rechtsklick nimmt den Zug zurück. Der
/// neue Wert steht in [`PlaneGrip::moved`], bis das Fenster ihn abholt ([`BoundaryDialog::sync`]).
pub fn grip_input(state: &mut AppState, rect: Rect, hover: Option<Pos2>, p: Pointer) -> bool {
    let Some(mut view) = state.boundary_view else {
        return false;
    };
    let map = Map {
        state: &*state,
        rect,
    };
    let grips = &mut view.grips;
    for g in grips.iter_mut().flatten() {
        g.esc_taken = false;
    }
    let dragging = grips
        .iter()
        .position(|g| g.is_some_and(|g| g.drag.is_some()));
    if let Some(i) = dragging {
        if let Some(g) = grips[i].as_mut()
            && let Some(d) = g.drag
        {
            if p.secondary || p.esc {
                g.moved = Some(d.start_value);
                g.drag = None;
                g.esc_taken = p.esc;
            } else if p.down {
                if let Some(v) = p.pos.and_then(|q| dragged(&map, d, q))
                    && v.is_finite()
                    // Ein bloßer Klick ändert nichts: erst eine Bewegung setzt den Wert.
                    && (v - d.start_value).abs() > 1e-9
                {
                    // Gerastet wird das Maß im Feld: ganze Kante und Länge, sonst der Radius.
                    let per = match (&view.shape, i) {
                        (BoundShape::Box { .. }, _) | (BoundShape::Cylinder { .. }, 0) => 2.0,
                        _ => 1.0,
                    };
                    let step = map.step_of(d.shape, per);
                    g.moved = Some(snap(v * per, step).max(step) / per);
                }
            } else {
                g.drag = None;
            }
        }
        for (j, g) in grips.iter_mut().enumerate() {
            if let Some(g) = g
                && j != i
            {
                g.hot = false;
            }
        }
    } else {
        let near = hover.and_then(|q| nearest(&map, grips, q));
        for (j, g) in grips.iter_mut().enumerate() {
            if let Some(g) = g {
                g.hot = near == Some(j);
            }
        }
        if p.pressed
            && let Some(j) = near
            && let Some(q) = hover
            && let Some(g) = grips[j].as_mut()
            && let Some(start) = grab(&map, g.shape, q)
        {
            g.drag = Some(GripDrag {
                start_value: g.shape.value(),
                start,
                shape: g.shape,
            });
        }
    }
    let busy = view.busy();
    state.boundary_view = Some(view);
    busy
}

/// Zeiger und Tasten der Griffe aus egui (nach `hover` wie [`crate::plane_grip::input`]).
pub fn input(ui: &egui::Ui, rect: Rect, state: &mut AppState, hover: Option<Pos2>) -> bool {
    if state.boundary_view.is_none() {
        return false;
    }
    grip_input(state, rect, hover, Pointer::read(ui))
}

/// Zeichnet die Griffe (über der Szene).
pub fn paint(painter: &egui::Painter, rect: Rect, state: &AppState) {
    if let Some(v) = state.boundary_view {
        for g in v.grips.into_iter().flatten() {
            paint_one(painter, rect, state, g);
        }
    }
}

/// Die Form als Linien mit Tiefenprüfung (Körper verdecken sie): Quader mit seinen zwölf
/// Kanten, Zylinder mit beiden Stirnkreisen und vier Mantellinien, Kugel mit drei Großkreisen.
pub fn strokes(state: &AppState, view: &StrokeView, out: &mut Vec<StrokeVertex>) {
    let Some(v) = state.boundary_view else {
        return;
    };
    if !crate::sketch_view::view_usable(view) {
        return;
    }
    let color = crate::sketch_view::stroke_rgba(theme::sketch_colors(state.dark).selected);
    let width = SHAPE_WIDTH * view.pixels_per_point;
    for path in shape_paths(v.center, &v.shape) {
        planora_render::push_stroke(out, view, &path, width, color, None);
    }
}

/// Linienzüge der Form in Weltkoordinaten.
pub fn shape_paths(c: DVec3, shape: &BoundShape) -> Vec<Vec<DVec3>> {
    let circle = |center: DVec3, u: DVec3, w: DVec3, r: f64| -> Vec<DVec3> {
        (0..=CIRCLE_SEGMENTS)
            .map(|k| {
                let a = std::f64::consts::TAU * k as f64 / CIRCLE_SEGMENTS as f64;
                center + (u * a.cos() + w * a.sin()) * r
            })
            .collect()
    };
    match *shape {
        BoundShape::Box { half } => {
            let corner = |k: usize| {
                c + DVec3::new(
                    if k & 1 == 0 { -half.x } else { half.x },
                    if k & 2 == 0 { -half.y } else { half.y },
                    if k & 4 == 0 { -half.z } else { half.z },
                )
            };
            // Zwei Ringe (unten, oben) und vier senkrechte Kanten.
            let ring = |z: usize| {
                vec![
                    corner(z),
                    corner(z | 1),
                    corner(z | 3),
                    corner(z | 2),
                    corner(z),
                ]
            };
            let mut paths = vec![ring(0), ring(4)];
            paths.extend((0..4).map(|k| vec![corner(k), corner(k | 4)]));
            paths
        }
        BoundShape::Cylinder { radius, half_len } => {
            let mut paths = vec![
                circle(c - DVec3::X * half_len, DVec3::Y, DVec3::Z, radius),
                circle(c + DVec3::X * half_len, DVec3::Y, DVec3::Z, radius),
            ];
            for side in [DVec3::Y, -DVec3::Y, DVec3::Z, -DVec3::Z] {
                let s = c + side * radius;
                paths.push(vec![s - DVec3::X * half_len, s + DVec3::X * half_len]);
            }
            paths
        }
        BoundShape::Sphere { radius } => vec![
            circle(c, DVec3::X, DVec3::Y, radius),
            circle(c, DVec3::Y, DVec3::Z, radius),
            circle(c, DVec3::Z, DVec3::X, radius),
        ],
    }
}

/// Hilfe für Tests: Bildschirmlage des Griffs `i` (60 % auf dem Pfeil).
#[doc(hidden)]
pub fn grip_point(state: &AppState, rect: Rect, i: usize) -> Option<Pos2> {
    let g = state.boundary_view?.grips[i]?;
    let GripShape::Distance { at, dir, .. } = g.shape else {
        return None;
    };
    let (a, b) = crate::plane_grip::arrow(&Map { state, rect }, at, dir)?;
    Some(a + (b - a) * 0.6)
}

/// Hilfe für Tests: Bildschirmpunkt für den Griffwert `v` (halbes Maß bzw. Radius), wenn der Zug
/// am Bildschirmpunkt `from` begann.
#[doc(hidden)]
pub fn world_for(state: &AppState, rect: Rect, i: usize, from: Pos2, v: f64) -> Option<Pos2> {
    let g = state.boundary_view?.grips[i]?;
    let map = Map { state, rect };
    let start = grab(&map, g.shape, from)?;
    let GripShape::Distance { dir, value, .. } = g.shape else {
        return None;
    };
    map.to_screen(start + dir * (v - value))
}
