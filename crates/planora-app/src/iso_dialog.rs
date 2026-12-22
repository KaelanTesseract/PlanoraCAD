//! Befehl „Isokurvenanalyse“ (Prüfen, 10h, Task 8): das Befehlsfenster mit der Liste der
//! Körper und Flächen, Typ (U und V, U, V), Anzahl und Krümmungskämmen, seine Vorschau
//! ([`crate::shape_targets::IsoPreview`]) und die Wahl in Ansicht und Browser
//! ([`AppState::iso_pick`]): Ein Klick auf eine Fläche wählt die Fläche, ein Doppelklick auf eine
//! Fläche oder ein Klick auf einen Körper im Browser den ganzen Körper.
//!
//! Solange das Fenster offen ist, schreibt [`show_in_ws`] je Bild die Vorschau; Schließen (OK,
//! Abbrechen, Esc, ein anderes Fenster) nimmt sie weg. OK legt die Analyse an oder ändert sie in
//! einem Rückgängig-Schritt. Beim Öffnen schließt es die anderen Prüffenster, darunter die
//! Krümmungskammanalyse: beide Vorschauen teilen sich einen Platz im Zeichenspeicher.

use crate::dialog::{Dialog, DialogSize};
use crate::inspect_windows::{self, InspectWindow};
use crate::mass_cache::body_index;
use crate::measure_target::MeasureTarget;
use crate::selection::SelectMode;
use crate::shape_targets::{IsoPreview, merge_resolved};
use crate::state::{AppState, PickFilter};
use crate::theme;
use crate::view_panes::PaneView;
use crate::workspace::{DocTab, Workspace};
use egui::{Rect, Shape, Stroke};
use planora_drawing::BodyKey;
use planora_feature::{
    ANALYSIS_COMB_DEFAULT, ANALYSIS_COMB_SCALE_MIN, CombDef, FaceRef, ISO_COUNT_MAX, ISO_COUNT_MIN,
    IsoUv, IsocurveDef, MAX_ANALYSIS_FACES, SurfaceTarget, resolve_face,
};
use planora_i18n::tr;
use planora_kernel::{Face, Id, Solid};
use planora_render::Pick;
use planora_sketch::comb::{COMB_DENSITY, COMB_SCALE_MAX};
use std::cell::Cell;

thread_local! {
    /// Zahl der aufgelösten Flächenverweise dieses Fadens (für Tests: ein Klick löst nicht je
    /// Listenziel neu auf).
    static FACE_RESOLUTIONS: Cell<usize> = const { Cell::new(0) };
}

/// Wie oft dieser Faden einen Flächenverweis des Fensters aufgelöst hat (für Tests).
pub fn face_resolutions() -> usize {
    FACE_RESOLUTIONS.with(Cell::get)
}

/// Ein Klick des Benutzers auf ein Ziel, noch nicht vom Fenster abgeholt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IsoClick {
    /// Eine Fläche des Körpers `body` (Index in `bodies`).
    Face { body: usize, face: Id<Face> },
    /// Ein ganzer Körper (Index in `bodies`), aus dem Browser: schaltet ihn um.
    Body(usize),
    /// Doppelklick auf eine Fläche des Körpers (Index in `bodies`): nimmt den ganzen Körper auf,
    /// nimmt ihn aber nie heraus.
    BodyOfFace(usize),
}

/// Ein aufgelöstes Ziel: Körperindex und bei einer Fläche ihre Kennung; `None`, wenn sich das
/// Ziel nicht mehr auflösen lässt.
pub type Spot = Option<(usize, Option<Id<Face>>)>;

/// Wahlmodus des offenen Fensters: Klicks aus Ansicht und Browser und die aufgelösten Ziele für
/// Liste und Umrisse.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct IsoPick {
    /// Klicks, die das Fenster noch nicht abgeholt hat.
    pub clicked: Vec<IsoClick>,
    /// Ergebnis eines Fensters in der Ansicht (ganze Körper als [`IsoClick::Body`], Flächen) mit
    /// seinem Modus, noch nicht abgeholt ([`crate::window_target`]).
    pub window: Option<(Vec<IsoClick>, crate::selection::SelectMode)>,
    /// Die Ziele des Fensters, aufgelöst am Stand `memo` (das Fenster setzt sie je Bild).
    pub spots: Vec<Spot>,
    /// Stand der Körper und Ziele, für die `spots` gelten.
    memo: Option<(u64, Vec<SurfaceTarget>)>,
}

/// Befehlsfenster „Isokurvenanalyse“: die Eingaben und die bearbeitete Analyse (`None`: neu).
/// `comb_form` hält Dichte und Maßstab, solange „Krümmungskämme“ aus ist; `def.comb` ist genau
/// dann `Some(comb_form)`, wenn der Schalter an ist.
#[derive(Clone, Debug, PartialEq)]
pub struct IsoDialog {
    pub def: IsocurveDef,
    pub comb_form: CombDef,
    pub editing: Option<u32>,
    /// Hinweiszeile, nachdem die bearbeitete Analyse verschwunden ist
    /// ([`crate::inspect_windows::track_edited`]).
    pub gone_message: Option<String>,
    /// Kennung der verschwundenen bearbeiteten Analyse (zum Wiederverbinden nach Wiederholen).
    pub gone_id: Option<u32>,
}

// ---- Ziele ------------------------------------------------------------------------------------

/// Körperindex und Fläche, auf die `r` verweist.
fn face_spot(state: &AppState, r: &FaceRef) -> Option<(usize, Id<Face>)> {
    let solids: Vec<&Solid> = state.bodies.iter().map(|b| &*b.solid).collect();
    face_spot_in(state, &solids, r)
}

/// Wie [`face_spot`] mit schon gesammelten Körpern (ein Durchgang über viele Ziele sammelt sie
/// nur einmal).
fn face_spot_in(state: &AppState, solids: &[&Solid], r: &FaceRef) -> Option<(usize, Id<Face>)> {
    FACE_RESOLUTIONS.with(|n| n.set(n.get() + 1));
    resolve_face(solids, r, &state.kernel.tolerance)
        .ok()
        .map(|f| (f.body, f.face))
}

/// Die aufgelösten Ziele des Fensters für genau diese `targets` am aktuellen Stand der Körper,
/// wenn das Fenster sie schon aufgelöst hat ([`refresh_spots`]).
fn known_spots<'a>(state: &'a AppState, targets: &[SurfaceTarget]) -> Option<&'a [Spot]> {
    let pick = state.iso_pick.as_ref()?;
    let (rev, known) = pick.memo.as_ref()?;
    (*rev == state.bodies_revision && known == targets && pick.spots.len() == targets.len())
        .then_some(pick.spots.as_slice())
}

/// Körperindex und Fläche je Flächenziel von `targets` (Körperziele und nicht auflösbare
/// Flächen: `None`). Aus den gemerkten Zielen des Fensters, nur sonst frisch aufgelöst.
fn face_spots(state: &AppState, targets: &[SurfaceTarget]) -> Vec<Option<(usize, Id<Face>)>> {
    if let Some(known) = known_spots(state, targets) {
        return known
            .iter()
            .map(|s| match s {
                Some((b, Some(f))) => Some((*b, *f)),
                _ => None,
            })
            .collect();
    }
    let solids: Vec<&Solid> = state.bodies.iter().map(|b| &*b.solid).collect();
    targets
        .iter()
        .map(|t| match t {
            SurfaceTarget::Face(r) => face_spot_in(state, &solids, r),
            SurfaceTarget::Body(_) => None,
        })
        .collect()
}

/// Nimmt das Ziel `t` in `def` auf (ohne Doppelte):
/// - Ein Netzkörper hat keine Flächen: Fehlertext `iso-mesh-only`.
/// - Ein ganzer Körper ersetzt die Einzelflächen, die zu ihm gehören.
/// - Eine Fläche eines Körpers, der schon ganz gewählt ist, kommt nicht dazu.
/// - Mehr als [`MAX_ANALYSIS_FACES`] Flächen: Fehlertext `iso-too-many-faces`.
pub fn add_target(state: &AppState, def: &mut IsocurveDef, t: SurfaceTarget) -> Result<(), String> {
    match t {
        SurfaceTarget::Body(key) => {
            let index = body_index(state, key);
            if index.is_some_and(|i| state.is_mesh(i)) {
                return Err(tr!("iso-mesh-only"));
            }
            if def.targets.contains(&t) {
                return Ok(());
            }
            if let Some(i) = index {
                let spots = face_spots(state, &def.targets);
                let mut at = 0;
                def.targets.retain(|x| {
                    at += 1;
                    match x {
                        SurfaceTarget::Face(_) => spots[at - 1].is_none_or(|(b, _)| b != i),
                        SurfaceTarget::Body(_) => true,
                    }
                });
            }
            def.targets.push(t);
        }
        SurfaceTarget::Face(ref r) => {
            let spot = face_spot(state, r);
            if spot.is_some_and(|(b, _)| state.is_mesh(b)) {
                return Err(tr!("iso-mesh-only"));
            }
            if let Some((b, face)) = spot {
                let whole = def.targets.iter().any(|x| match x {
                    SurfaceTarget::Body(k) => body_index(state, *k) == Some(b),
                    SurfaceTarget::Face(_) => false,
                });
                let twice = face_spots(state, &def.targets).contains(&Some((b, face)));
                if whole || twice {
                    return Ok(());
                }
            } else if def.targets.contains(&t) {
                return Ok(());
            }
            let faces = def
                .targets
                .iter()
                .filter(|x| matches!(x, SurfaceTarget::Face(_)))
                .count();
            if faces >= MAX_ANALYSIS_FACES {
                return Err(tr!("iso-too-many-faces"));
            }
            def.targets.push(t);
        }
    }
    Ok(())
}

// ---- Eingaben ---------------------------------------------------------------------------------

impl IsoDialog {
    /// Neues Fenster mit der Vorauswahl `targets` und den Vorgaben (beide Richtungen, 5 Linien,
    /// ohne Kämme).
    pub fn new(targets: Vec<SurfaceTarget>) -> IsoDialog {
        IsoDialog {
            def: IsocurveDef::new(targets),
            comb_form: ANALYSIS_COMB_DEFAULT,
            editing: None,
            gone_message: None,
            gone_id: None,
        }
    }

    /// Fenster zum Bearbeiten der Analyse `id` mit ihren gespeicherten Eingaben.
    pub fn edit(id: u32, def: IsocurveDef) -> IsoDialog {
        IsoDialog {
            // Geladene Werte bleiben; ohne Kamm stehen die Vorgaben für das Einschalten bereit.
            comb_form: def.comb.unwrap_or(ANALYSIS_COMB_DEFAULT),
            def,
            editing: Some(id),
            gone_message: None,
            gone_id: None,
        }
    }

    /// Gibt es etwas zu bestätigen? Ohne Ziel ist OK gesperrt.
    pub fn can_apply(&self) -> bool {
        !self.def.targets.is_empty()
    }

    /// Nimmt das Ziel `index` aus der Liste.
    pub fn remove(&mut self, index: usize) {
        if index < self.def.targets.len() {
            self.def.targets.remove(index);
        }
    }

    /// Typ der Linien.
    pub fn set_uv(&mut self, uv: IsoUv) {
        self.def.uv = uv;
    }

    /// Anzahl der Linien je Richtung, geklemmt auf 1 bis 20.
    pub fn set_count(&mut self, count: i64) {
        let n = count.clamp(i64::from(ISO_COUNT_MIN), i64::from(ISO_COUNT_MAX));
        self.def.count = u8::try_from(n).unwrap_or(ISO_COUNT_MIN);
    }

    /// Sind die Krümmungskämme an?
    pub fn comb_on(&self) -> bool {
        self.def.comb.is_some()
    }

    /// Schalter „Krümmungskämme“; Dichte und Maßstab bleiben beim Ausschalten erhalten.
    pub fn set_comb_on(&mut self, on: bool) {
        self.def.comb = on.then_some(self.comb_form);
    }

    /// Dichte des Kamms, geklemmt auf 2 bis 100.
    pub fn set_density(&mut self, density: i64) {
        let n = density.clamp(
            i64::from(*COMB_DENSITY.start()),
            i64::from(*COMB_DENSITY.end()),
        );
        self.comb_form.density = u32::try_from(n).unwrap_or(*COMB_DENSITY.start());
        self.sync_comb();
    }

    /// Maßstab des Kamms, geklemmt auf 0 bis 100; keine Zahl lässt den Wert.
    pub fn set_scale(&mut self, scale: f64) {
        if scale.is_finite() {
            self.comb_form.scale = scale.clamp(ANALYSIS_COMB_SCALE_MIN, COMB_SCALE_MAX);
            self.sync_comb();
        }
    }

    /// Hält `def.comb` bei eingeschaltetem Kamm auf dem Stand von `comb_form`.
    fn sync_comb(&mut self) {
        if self.comb_on() {
            self.def.comb = Some(self.comb_form);
        }
    }

    /// Setzt einen Klick um: Ein Ziel, das schon in der Liste steht, geht wieder heraus, sonst
    /// kommt es hinein ([`add_target`]). Eine Fläche eines ganz gewählten Körpers bleibt ohne
    /// Wirkung, ebenso der Doppelklick auf eine Fläche eines ganz gewählten Körpers
    /// ([`IsoClick::BodyOfFace`] nimmt nur auf). Fehler als Text für die Statuszeile.
    pub fn click(&mut self, state: &AppState, click: IsoClick) -> Result<(), String> {
        let target = match click {
            IsoClick::Body(i) | IsoClick::BodyOfFace(i) => {
                let Some(b) = state.bodies.get(i) else {
                    return Ok(());
                };
                SurfaceTarget::Body(state.document.body_key(b.source))
            }
            IsoClick::Face { body, face } => {
                let Some(b) = state.bodies.get(body) else {
                    return Ok(());
                };
                if state.is_mesh(body) {
                    return Err(tr!("iso-mesh-only"));
                }
                // Eine Fläche ohne Marke lässt sich nicht verweisen: kein Ziel.
                match FaceRef::from_face(&b.solid, face, &state.kernel.tolerance) {
                    Ok(r) => SurfaceTarget::Face(r),
                    Err(_) => return Ok(()),
                }
            }
        };
        let toggles = !matches!(click, IsoClick::BodyOfFace(_));
        if let Some(at) = self.position_of(state, &target).filter(|_| toggles) {
            self.def.targets.remove(at);
            return Ok(());
        }
        add_target(state, &mut self.def, target)
    }

    /// Stelle von `t` in der Liste (eine Fläche auch über ihre aufgelöste Fläche).
    fn position_of(&self, state: &AppState, t: &SurfaceTarget) -> Option<usize> {
        match t {
            SurfaceTarget::Body(_) => self.def.targets.iter().position(|x| x == t),
            SurfaceTarget::Face(r) => {
                let spot = face_spot(state, r);
                let known = face_spots(state, &self.def.targets);
                self.def
                    .targets
                    .iter()
                    .zip(known)
                    .position(|(x, k)| match (x, spot) {
                        (SurfaceTarget::Face(_), Some(s)) => k == Some(s),
                        (SurfaceTarget::Face(o), None) => o == r,
                        _ => false,
                    })
            }
        }
    }

    /// Übernimmt die Eingaben ins Dokument: legt die Analyse an oder ändert sie. Liefert die
    /// Kennung (0, wenn nichts angelegt wurde).
    pub fn apply(&self, state: &mut AppState) -> u32 {
        match self.editing {
            Some(id) => {
                state.document.edit_isocurve(id, self.def.clone());
                id
            }
            None => state.document.add_isocurve(self.def.clone()),
        }
    }

    /// Ist `p` schon die Vorschau dieser Eingaben (ohne sie zu kopieren)?
    fn is_preview(&self, p: &IsoPreview) -> bool {
        p.editing == self.editing && p.def == self.def
    }

    /// Die Vorschau dieser Eingaben.
    fn preview(&self) -> IsoPreview {
        IsoPreview {
            editing: self.editing,
            def: self.def.clone(),
        }
    }

    /// Zeigt das Fenster; liefert `Some(true)` bei OK, `Some(false)` bei Abbrechen und `None`,
    /// solange es offen bleibt. `spots`: die aufgelösten Ziele (für die Namen der Liste).
    fn show(&mut self, ctx: &egui::Context, state: &AppState, spots: &[Spot]) -> Option<bool> {
        let gone_message = self.gone_message.clone();
        let rows: Vec<String> = self
            .def
            .targets
            .iter()
            .enumerate()
            .map(|(n, t)| target_name(state, t, spots.get(n).copied().flatten()))
            .collect();
        let mut remove = None;
        let (mut ok, mut cancel, mut esc) = (false, false, false);
        let mut open = true;
        let popup_open = egui::Popup::is_any_open(ctx);
        let can_apply = self.can_apply();
        let mut uv = self.def.uv;
        let mut count = i64::from(self.def.count);
        let mut comb_on = self.comb_on();
        let (mut density, mut scale) = (self.comb_form.density, self.comb_form.scale);
        Dialog::new(tr!("iso-title"), DialogSize::Normal)
            .dock_key("isocurves")
            .id(egui::Id::unique("planora_iso_dialog"))
            .open(&mut open)
            .show_with_footer(
                ctx,
                |ui| {
                    ui.label(egui::RichText::new(tr!("iso-targets")).strong());
                    if rows.is_empty() {
                        ui.add(
                            egui::Label::new(egui::RichText::new(tr!("iso-pick-targets")).weak())
                                .wrap(),
                        );
                    }
                    for (n, name) in rows.iter().enumerate() {
                        ui.horizontal(|ui| {
                            ui.label(name);
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui.small_button(tr!("analysis-remove")).clicked() {
                                        remove = Some(n);
                                    }
                                },
                            );
                        });
                    }
                    ui.add_space(theme::SPACE_1);
                    ui.label(tr!("iso-type"));
                    ui.horizontal(|ui| {
                        ui.selectable_value(&mut uv, IsoUv::Both, tr!("iso-uv"));
                        ui.selectable_value(&mut uv, IsoUv::U, tr!("iso-u"));
                        ui.selectable_value(&mut uv, IsoUv::V, tr!("iso-v"));
                    });
                    ui.add_space(theme::SPACE_1);
                    ui.label(tr!("iso-curves"));
                    theme::field(
                        ui,
                        egui::DragValue::new(&mut count)
                            .range(i64::from(ISO_COUNT_MIN)..=i64::from(ISO_COUNT_MAX))
                            .clamp_existing_to_range(false),
                    );
                    ui.add_space(theme::SPACE_1);
                    ui.checkbox(&mut comb_on, tr!("iso-combs"));
                    if comb_on {
                        ui.horizontal(|ui| {
                            ui.label(tr!("sketch-comb-density"));
                            theme::field(
                                ui,
                                egui::DragValue::new(&mut density)
                                    .range(COMB_DENSITY)
                                    .clamp_existing_to_range(false),
                            );
                            ui.label(tr!("sketch-comb-scale"));
                            theme::field(
                                ui,
                                egui::DragValue::new(&mut scale)
                                    .range(ANALYSIS_COMB_SCALE_MIN..=COMB_SCALE_MAX)
                                    .clamp_existing_to_range(false)
                                    .speed(0.01)
                                    .max_decimals(2),
                            );
                        });
                    }
                    crate::inspect_windows::show_gone_hint(ui, gone_message.as_deref());
                    if !popup_open && crate::dialog::escape_pressed(ui, true) {
                        esc = true;
                    }
                },
                |ui| {
                    // Eigene Zeile wie beim Minimalradius: sonst belegt die Rechts-nach-links-
                    // Anordnung die ganze freie Höhe.
                    ui.horizontal(|ui| {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if crate::dialog::ok_pressed(ui, can_apply)
                                | ui.add_enabled(can_apply, egui::Button::new(tr!("analysis-ok")))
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
        if let Some(n) = remove {
            self.remove(n);
        }
        self.set_uv(uv);
        self.set_count(count);
        // Dichte und Maßstab zuerst in den Merker, dann der Schalter: so gilt beim Einschalten
        // der Merker.
        self.set_density(i64::from(density));
        self.set_scale(scale);
        self.set_comb_on(comb_on);
        if ok {
            Some(true)
        } else if cancel || esc || !open {
            Some(false)
        } else {
            None
        }
    }
}

/// Der Name eines Ziels in der Liste: „Kegel 1“ oder „Fläche von Kegel 1“.
fn target_name(state: &AppState, t: &SurfaceTarget, spot: Spot) -> String {
    let body_name = |i: usize| state.bodies[i].name.clone();
    match t {
        SurfaceTarget::Body(key) => body_index(state, *key)
            .map(body_name)
            .unwrap_or_else(|| tr!("analysis-body-gone")),
        SurfaceTarget::Face(_) => match spot {
            Some((i, _)) if i < state.bodies.len() => {
                tr!("iso-face-of", body = body_name(i).as_str())
            }
            _ => tr!("analysis-target-missing"),
        },
    }
}

// ---- Symbol -----------------------------------------------------------------------------------

/// Zeilensymbol im Browser: ein gewölbtes Flächenstück mit Linien konstanten u (grün) und
/// konstanten v (orange), wie die Linien in der Ansicht.
pub fn paint_row_glyph(p: &egui::Painter, rect: Rect, dark: bool) {
    let size = rect.width().min(rect.height()) * 0.84;
    let (ink, _) = theme::center_of_mass_colors(dark);
    let c = rect.center();
    // Punkt des Flächenstücks bei (s, t) in 0 bis 1: ein Parallelogramm, dessen s-Seiten sich
    // nach oben wölben.
    let at = |s: f32, t: f32| {
        let x = (s - 0.5) * size * 0.9 + (t - 0.5) * size * 0.3;
        let y = (t - 0.5) * size * 0.8 - (s * std::f32::consts::PI).sin() * size * 0.18;
        c + egui::vec2(x, y + size * 0.08)
    };
    let line = |from: (f32, f32), to: (f32, f32)| -> Vec<egui::Pos2> {
        (0..=10)
            .map(|i| {
                let f = i as f32 / 10.0;
                at(from.0 + (to.0 - from.0) * f, from.1 + (to.1 - from.1) * f)
            })
            .collect()
    };
    let width = 1.4;
    for k in [0.25_f32, 0.5, 0.75] {
        p.add(Shape::line(
            line((k, 0.0), (k, 1.0)),
            Stroke::new(width, theme::ISOCURVE_U),
        ));
        p.add(Shape::line(
            line((0.0, k), (1.0, k)),
            Stroke::new(width, theme::ISOCURVE_V),
        ));
    }
    let edge = Stroke::new(1.2, ink);
    for (from, to) in [
        ((0.0, 0.0), (1.0, 0.0)),
        ((1.0, 0.0), (1.0, 1.0)),
        ((1.0, 1.0), (0.0, 1.0)),
        ((0.0, 1.0), (0.0, 0.0)),
    ] {
        p.add(Shape::line(line(from, to), edge));
    }
}

/// Symbol des Menüeintrags in „Prüfen“: dieselbe Zeichnung wie die Zeile im Ordner „Analyse“.
pub fn menu_icon() -> crate::icons::IconSource {
    crate::icons::IconSource::Hand(crate::icons::HandIcon::Isocurves)
}

// ---- Auswahl im Befehlsfenster ----------------------------------------------------------------

/// Nur Flächen zählen als Ziel.
const FACES_ONLY: PickFilter = PickFilter {
    planes: false,
    vertices: false,
    edges: false,
    faces: true,
    sketch_points: false,
    sketch_curves: false,
    axes: false,
    points: false,
    ucs: false,
    ucs_axes: false,
};

/// Eingabe der Ansicht, solange das Befehlsfenster offen ist: Die Fläche unter dem Zeiger wird
/// Hover, ein Klick darauf wählt sie, ein Doppelklick ihren ganzen Körper.
pub fn pick_input(response: &egui::Response, rect: Rect, state: &mut AppState) {
    let mut hover = None;
    let mut click = None;
    if let Some(p) = response.hover_pos() {
        let cursor = glam::Vec2::new(p.x - rect.left(), p.y - rect.top());
        let viewport = glam::Vec2::new(rect.width(), rect.height());
        if let Some(Pick::Face(f)) = state.pick_with(cursor, viewport, FACES_ONLY) {
            hover = Some(Pick::Face(f));
            // Beim Doppelklick gilt nur der zweite Klick, als Körper, der dabei nur dazukommt.
            if response.double_clicked() {
                click = Some(IsoClick::BodyOfFace(f.body));
            } else if response.clicked() {
                click = Some(IsoClick::Face {
                    body: f.body,
                    face: f.face,
                });
            }
        }
    }
    state.set_hover(hover);
    if let (Some(c), Some(p)) = (click, state.iso_pick.as_mut()) {
        p.clicked.push(c);
    }
}

/// Umrisse der gewählten Körper und Flächen des Fensters.
pub fn pick_outlines(state: &AppState, pv: &PaneView) -> Vec<Shape> {
    let Some(pick) = state.iso_pick.as_ref() else {
        return Vec::new();
    };
    let stroke = Stroke::new(2.0, theme::accent(state.dark));
    pick.spots
        .iter()
        .flatten()
        .filter(|(b, _)| *b < state.bodies.len() && !state.is_body_hidden(*b))
        .flat_map(|&(body, face)| {
            let target = match face {
                Some(face) => MeasureTarget::Face(planora_render::FaceRef { body, face }),
                None => MeasureTarget::Body(body),
            };
            crate::material_dialog::target_outline(state, pv, &target, stroke)
        })
        .collect()
}

/// Holt ein Fenster der Ansicht ab ([`crate::window_target`]) und wendet seinen Modus auf das
/// Feld an: Ersetzen leert es vorher, Umschalt nimmt nur dazu (ein Körper wie beim Doppelklick,
/// eine schon enthaltene Fläche bleibt), Strg schaltet jedes Ziel um wie ein Klick.
fn take_window(state: &mut AppState, dialog: &mut IsoDialog) {
    let Some((found, mode)) = state.iso_pick.as_mut().and_then(|p| p.window.take()) else {
        return;
    };
    if mode == SelectMode::Replace {
        dialog.def.targets.clear();
    }
    for c in found {
        refresh_spots(state, &dialog.def);
        let click = match (mode, c) {
            (SelectMode::Toggle, c) => c,
            (_, IsoClick::Body(i)) => IsoClick::BodyOfFace(i),
            (_, IsoClick::Face { body, face }) => {
                let spots = state.iso_pick.as_ref().map(|p| p.spots.as_slice());
                let present = spots.is_some_and(|s| {
                    s.contains(&Some((body, Some(face)))) || s.contains(&Some((body, None)))
                });
                if present {
                    continue;
                }
                c
            }
            (_, c) => c,
        };
        if let Err(text) = dialog.click(state, click) {
            state.message = Some(text);
        }
    }
}

/// Löst die Ziele von `def` auf, wenn sich Körper oder Ziele seit dem letzten Mal geändert
/// haben (ein Auflösen je Ziel ist nicht billig, die Liste kann 1000 Flächen haben).
pub fn refresh_spots(state: &mut AppState, def: &IsocurveDef) {
    let Some(pick) = state.iso_pick.as_ref() else {
        return;
    };
    let current = pick
        .memo
        .as_ref()
        .is_some_and(|(rev, targets)| *rev == state.bodies_revision && *targets == def.targets);
    if current {
        return;
    }
    // Ziele, die schon am selben Stand aufgelöst sind, bleiben; aufgelöst wird nur Neues.
    let old = pick
        .memo
        .as_ref()
        .filter(|(rev, _)| *rev == state.bodies_revision)
        .filter(|(_, targets)| targets.len() == pick.spots.len())
        .map(|(_, targets)| (targets.as_slice(), pick.spots.as_slice()));
    let solids: Vec<&Solid> = state.bodies.iter().map(|b| &*b.solid).collect();
    let spots: Vec<Spot> = merge_resolved(old, &def.targets, |_, t| match t {
        SurfaceTarget::Body(key) => body_index(state, *key).map(|i| (i, None)),
        SurfaceTarget::Face(r) => face_spot_in(state, &solids, r).map(|(b, f)| (b, Some(f))),
    });
    let memo = Some((state.bodies_revision, def.targets.clone()));
    if let Some(pick) = state.iso_pick.as_mut() {
        pick.spots = spots;
        pick.memo = memo;
    }
}

// ---- Arbeitsbereich ---------------------------------------------------------------------------

/// Öffnet das Fenster `dialog`. Andere Fenster und Wahlmodi schließen (nur eines wählt in der
/// Ansicht; die Krümmungskammanalyse geht mit, ihre Vorschau teilt sich den Platz mit dieser); in
/// alten Versionen und in der Zeichnung ohne Wirkung.
fn open_with(ws: &mut Workspace, dialog: impl FnOnce(&DocTab) -> Option<IsoDialog>) {
    let tab = ws.active_tab_mut();
    if inspect_windows::open_blocked(tab) {
        return;
    }
    let Some(d) = dialog(tab) else {
        return;
    };
    inspect_windows::close_others(tab, InspectWindow::Isocurve);
    // Vorschau und Wahlmodus gleich beim Öffnen, nicht erst im nächsten Bild.
    tab.state.iso_pick = Some(IsoPick::default());
    tab.state.iso_preview = Some(d.preview());
    tab.iso_dialog = Some(d);
}

/// Befehl „Isokurvenanalyse“ (Menü Prüfen): das Fenster mit den gewählten Körpern vorbelegt
/// (ohne Netzkörper); ein schon offenes Fenster bleibt, wie es ist.
pub fn open(ws: &mut Workspace) {
    if ws.active_tab().iso_dialog.is_some() {
        return;
    }
    open_with(ws, |tab| {
        let keys: Vec<BodyKey> = inspect_windows::selection_keys(tab);
        let targets = keys
            .into_iter()
            .filter(|&k| body_index(&tab.state, k).is_some_and(|i| !tab.state.is_mesh(i)))
            .map(SurfaceTarget::Body)
            .collect();
        Some(IsoDialog::new(targets))
    });
}

/// Bearbeiten der Isokurvenanalyse `id`: das Fenster mit ihren gespeicherten Eingaben. Eine
/// unbekannte Kennung oder eine andere Art öffnet nichts.
pub fn open_edit(ws: &mut Workspace, id: u32) {
    open_with(ws, |tab| {
        let def = tab.state.document.analysis(id)?.isocurve()?.clone();
        Some(IsoDialog::edit(id, def))
    });
}

/// Schließt das Fenster des Tabs (ohne Wirkung auf das Dokument); Wahlmodus und Vorschau gehen
/// mit.
pub fn close(tab: &mut DocTab) {
    tab.iso_dialog = None;
    tab.state.iso_preview = None;
    if tab.state.iso_pick.take().is_some() {
        // Die Hervorhebung unter dem Zeiger war die des Wahlmodus.
        tab.state.set_hover(None);
    }
}

/// Zeigt das Fenster des aktiven Tabs, setzt Wünsche aus dem Browser um und schreibt die
/// Vorschau des Bilds.
pub fn show_in_ws(ctx: &egui::Context, ws: &mut Workspace) {
    if let Some(id) = ws.active_tab_mut().state.iso_edit_request.take() {
        open_edit(ws, id);
    }
    let tab = ws.active_tab_mut();
    let Some(mut dialog) = tab.iso_dialog.take() else {
        close(tab);
        return;
    };
    // Ein anderes Fenster oder ein anderer Wahlmodus beendet den Befehl (wie Zebra).
    if inspect_windows::interrupted(tab, InspectWindow::Isocurve) {
        close(tab);
        return;
    }
    // Die bearbeitete Analyse gibt es nicht mehr (Rückgängig, gelöscht): Das Fenster bleibt mit
    // seinen Eingaben offen und legt bei OK neu an; die Vorschau folgt dem neuen Stand.
    crate::inspect_windows::track_edited(
        &mut dialog.editing,
        &mut dialog.gone_id,
        &mut dialog.gone_message,
        |id| {
            tab.state
                .document
                .analysis(id)
                .and_then(|a| a.isocurve())
                .is_some()
        },
    );
    // Klicks aus Ansicht und Browser.
    let clicks = tab
        .state
        .iso_pick
        .as_mut()
        .map(|p| std::mem::take(&mut p.clicked))
        .unwrap_or_default();
    for c in clicks {
        // Die Ziele der Liste sind schon aufgelöst; ein Klick löst nur Neues auf.
        refresh_spots(&mut tab.state, &dialog.def);
        if let Err(text) = dialog.click(&tab.state, c) {
            tab.state.message = Some(text);
        }
    }
    take_window(&mut tab.state, &mut dialog);
    tab.state.iso_pick.get_or_insert_with(IsoPick::default);
    refresh_spots(&mut tab.state, &dialog.def);
    let spots = tab
        .state
        .iso_pick
        .as_ref()
        .map(|p| p.spots.clone())
        .unwrap_or_default();
    match dialog.show(ctx, &tab.state, &spots) {
        None => {
            // Kopiert wird nur, was sich geändert hat (das Fenster läuft je Bild).
            if !tab
                .state
                .iso_preview
                .as_ref()
                .is_some_and(|p| dialog.is_preview(p))
            {
                tab.state.iso_preview = Some(dialog.preview());
            }
            tab.iso_dialog = Some(dialog);
        }
        Some(ok) => {
            close(tab);
            if ok && dialog.can_apply() {
                dialog.apply(&mut tab.state);
            }
        }
    }
}
