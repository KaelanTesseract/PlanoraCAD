//! Auswahlwerkzeuge (TP 8 E3, Spec §7): „Auswahl invertieren“ (ohne Fenster) sowie „Nach Name
//! wählen“, „Nach Begrenzung auswählen“ ([`crate::select_boundary`]) und „Auswahl nach Größe“
//! (Befehlsfenster). Alle ergeben eine normale Auswahl ohne
//! Rückgängig-Schritt. Kandidaten sind sichtbare und auswählbare Objekte: ausgeblendete,
//! wegisolierte und gesperrte („Nicht auswählbar“, Spec §8) zählen nicht
//! ([`AppState::is_body_pickable`], [`AppState::is_feature_locked`]).
//!
//! Das Untermenü „Auswahlwerkzeuge“ im Menü „Auswählen“ zeigt [`MENU`], zuletzt „Anfangsknoten
//! und Umgrenzung“ ([`crate::select_seed`], legt mit OK einen Auswahlsatz an). Die
//! Fenster teilen den Lebenszyklus ([`SelectWindow`]): Anmelden als laufender Befehl, Abbrechen
//! stellt die alte Auswahl wieder her ([`Saved`]), OK übernimmt sie.

use crate::dialog::{Dialog, DialogSize};
use crate::keymap::Action;
use crate::min_radius_dialog::{length_from_unit, length_in_unit};
use crate::running_command::RunningKind;
use crate::selection::{SelectMode, Selection};
use crate::state::{AppState, BodyKind};
use crate::theme;
use crate::workspace::{DocTab, Workspace};
use planora_feature::{FeatureId, FeatureKind, UcsPart};
use planora_i18n::{DisplayUnit, current_unit, parse_num, tr};
use planora_kernel::{Edge, Id};
use planora_mesh::Mesh;
use planora_render::{EdgeRef, FaceRef, Pick};
use std::collections::HashSet;

/// Platz des Fensters „Auswahl nach Größe“ ([`crate::detach::DIALOG_KEYS`]).
pub const DOCK_KEY: &str = "select_by_size";

/// Platz des Fensters „Nach Name wählen“ ([`crate::detach::DIALOG_KEYS`]).
pub const NAME_DOCK_KEY: &str = "select_by_name";

/// Einträge des Untermenüs „Auswahlwerkzeuge“ in der Reihenfolge der Spec (§7).
pub const MENU: &[Action] = &[
    Action::SelectByName,
    Action::SelectByBoundary,
    Action::SelectBySize,
    Action::SelectInvert,
    Action::SelectSeedBoundary,
];

/// Warum die Auswahlwerkzeuge gerade nicht gehen (`None`: sie gehen). Nicht in der Zeichnung und
/// nicht bei offener Skizze (dort gilt die Auswahl der Skizze); in alten Versionen schon, denn
/// sie ändern das Dokument nicht.
pub fn block(state: &AppState, in_drawing: bool) -> Option<String> {
    if in_drawing {
        Some(tr!("catalog-not-in-drawing"))
    } else if state.sketch_session.is_some() {
        Some(crate::state::sketch_open_lock())
    } else {
        None
    }
}

// ---- Auswahl invertieren ----------------------------------------------------------------------

/// Art eines gewählten Elements für das Invertieren.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Body,
    Face,
    Edge,
    Vertex,
    SketchCurve,
    SketchPoint,
    /// Konstruktionsebenen, -achsen, -punkte, Benutzerkoordinatensysteme mit ihren Kindern und
    /// Grundebenen (ein Filter „Konstruktionsgeometrie“).
    Construction,
    Canvas,
}

fn kind_of(p: &Pick) -> Kind {
    match p {
        Pick::Body(_) => Kind::Body,
        Pick::Face(_) => Kind::Face,
        Pick::Edge(_) => Kind::Edge,
        Pick::Vertex { .. } => Kind::Vertex,
        Pick::SketchCurve { .. } => Kind::SketchCurve,
        Pick::SketchPoint { .. } => Kind::SketchPoint,
        Pick::Plane(_)
        | Pick::Axis(_)
        | Pick::Point(_)
        | Pick::Ucs(_)
        | Pick::UcsPart(..)
        | Pick::OriginPlane(_) => Kind::Construction,
        Pick::Canvas(_) => Kind::Canvas,
    }
}

/// Die wählbaren Körper (eingeblendet, nicht wegisoliert, nicht gesperrt), aufsteigend.
pub(crate) fn pickable_bodies(state: &AppState) -> impl Iterator<Item = usize> + '_ {
    (0..state.bodies.len()).filter(|j| state.is_body_pickable(*j))
}

/// Flächen des B-Rep-Körpers `j` (Netzkörper wählt man nur ganz).
fn body_faces(state: &AppState, j: usize) -> Vec<Pick> {
    let b = &state.bodies[j];
    if b.kind == BodyKind::Mesh {
        return Vec::new();
    }
    let mut faces: Vec<_> = b.mesh.face_ranges.iter().map(|r| r.face).collect();
    faces.sort();
    faces.dedup();
    faces
        .into_iter()
        .map(|face| Pick::Face(FaceRef { body: j, face }))
        .collect()
}

/// Kanten des B-Rep-Körpers `j`.
fn body_edges(state: &AppState, j: usize) -> Vec<Pick> {
    let b = &state.bodies[j];
    if b.kind == BodyKind::Mesh {
        return Vec::new();
    }
    let mut edges: Vec<_> = b.mesh.edge_lines.iter().map(|l| l.edge).collect();
    edges.sort();
    edges.dedup();
    edges
        .into_iter()
        .map(|edge| Pick::Edge(EdgeRef { body: j, edge }))
        .collect()
}

/// Lage einer Ecke auf 1e-6 mm gerundet: dieselbe Lage heißt dieselbe Ecke (wie im Fenster,
/// `window_select`).
fn corner_key(p: planora_math::DVec3) -> [i64; 3] {
    [p.x, p.y, p.z].map(|v| (v * 1.0e6).round() as i64)
}

/// Ecken eines Netzes, je Lage einmal: das Kantenende mit der kleinsten Kante vertritt sie.
fn corners(mesh: &Mesh) -> Vec<(Id<Edge>, bool, [i64; 3])> {
    let mut ends: Vec<(Id<Edge>, bool, [i64; 3])> = Vec::new();
    for line in &mesh.edge_lines {
        if let (Some(first), Some(last)) = (line.points.first(), line.points.last()) {
            ends.push((line.edge, false, corner_key(*first)));
            ends.push((line.edge, true, corner_key(*last)));
        }
    }
    ends.sort_by_key(|e| (e.0, e.1));
    let mut seen = HashSet::new();
    ends.retain(|e| seen.insert(e.2));
    ends
}

/// Lage der Ecke `end` der Kante `edge` im Körper `body`.
fn vertex_key(state: &AppState, body: usize, edge: Id<Edge>, end: bool) -> Option<[i64; 3]> {
    let line = state
        .bodies
        .get(body)?
        .mesh
        .edge_lines
        .iter()
        .find(|l| l.edge == edge)?;
    let p = if end {
        line.points.last()
    } else {
        line.points.first()
    }?;
    Some(corner_key(*p))
}

/// Ecken des B-Rep-Körpers `j`.
fn body_vertices(state: &AppState, j: usize) -> Vec<Pick> {
    let b = &state.bodies[j];
    if b.kind == BodyKind::Mesh {
        return Vec::new();
    }
    corners(&b.mesh)
        .into_iter()
        .map(|(edge, end, _)| Pick::Vertex { body: j, edge, end })
        .collect()
}

/// Die fertigen, sichtbaren und nicht gesperrten Skizzen.
fn sketches(state: &AppState) -> Vec<(FeatureId, &planora_sketch::Sketch)> {
    crate::sketch_view::finished_sketches(state)
        .into_iter()
        .filter(|(id, _)| !state.is_feature_hidden(*id) && !state.is_feature_locked(*id))
        .collect()
}

/// Gezeichnete Kurven der Skizze `id` (wie die Fensterauswahl sie findet).
fn curves_of(state: &AppState, id: FeatureId, sk: &planora_sketch::Sketch) -> Vec<Pick> {
    let cached = crate::sketch_view::finished_data(state, id, sk);
    cached
        .curves
        .iter()
        .filter(|(_, world)| world.len() >= 2)
        .map(|(curve, _)| Pick::SketchCurve {
            sketch: id,
            curve: *curve,
        })
        .collect()
}

/// Gezeichnete Punkte der Skizze `id` (ohne verborgene, Griffe und Textzeichen).
fn points_of(state: &AppState, id: FeatureId, sk: &planora_sketch::Sketch) -> Vec<Pick> {
    let cached = crate::sketch_view::finished_data(state, id, sk);
    sk.points()
        .map(|(pt, _)| pt)
        .filter(|pt| {
            !(cached.hidden.points.contains(pt)
                || cached.handles.points.contains(pt)
                || cached.glyphs.contains(pt)
                || sk.point_xyz(*pt).is_err())
        })
        .map(|point| Pick::SketchPoint { sketch: id, point })
        .collect()
}

/// Gezeichnete Kurven aller sichtbaren Skizzen.
fn sketch_curves(state: &AppState) -> Vec<Pick> {
    sketches(state)
        .into_iter()
        .flat_map(|(id, sk)| curves_of(state, id, sk))
        .collect()
}

/// Gezeichnete Punkte aller sichtbaren Skizzen.
fn sketch_points(state: &AppState) -> Vec<Pick> {
    sketches(state)
        .into_iter()
        .flat_map(|(id, sk)| points_of(state, id, sk))
        .collect()
}

/// Sichtbare, nicht gesperrte Konstruktionsgeometrie und die eingeblendeten Grundebenen.
fn construction(state: &AppState) -> Vec<Pick> {
    let free = |id: &FeatureId| !state.is_feature_locked(*id);
    let mut out: Vec<Pick> = Vec::new();
    out.extend(
        state
            .plane_rects()
            .into_iter()
            .map(|(id, _)| id)
            .filter(free)
            .map(Pick::Plane),
    );
    out.extend(
        state
            .axis_segments()
            .into_iter()
            .map(|(id, ..)| id)
            .filter(free)
            .map(Pick::Axis),
    );
    out.extend(
        state
            .point_markers()
            .into_iter()
            .map(|(id, ..)| id)
            .filter(free)
            .map(Pick::Point),
    );
    // Benutzerkoordinatensysteme (Dreibein) und ihre eingeblendeten Kinder; gesperrt mit
    // ihrem BKS.
    let ucs = state
        .ucs_markers()
        .into_iter()
        .map(|(id, ..)| Pick::Ucs(id));
    let origins = state.ucs_origins().into_iter();
    let origins = origins.map(|(id, ..)| Pick::UcsPart(id, UcsPart::Origin));
    let axes = state.ucs_axis_segments().into_iter();
    let axes = axes.map(|(id, a, ..)| Pick::UcsPart(id, UcsPart::Axis(a)));
    let planes = state.ucs_plane_rects().into_iter();
    let planes = planes.map(|(id, p, _)| Pick::UcsPart(id, UcsPart::Plane(p)));
    out.extend(
        ucs.chain(origins)
            .chain(axes)
            .chain(planes)
            .filter(|p| !state.is_pick_locked(p)),
    );
    out.extend(
        state
            .origin_plane_rects()
            .into_iter()
            .map(|(p, _)| Pick::OriginPlane(p)),
    );
    out
}

/// Alle Kandidaten der Art `kind` über alle sichtbaren Körper und Skizzen: sichtbar, wählbar und
/// im Filter (die Priorität stellt den Filter,
/// [`crate::select_filter::SelectionTools::set_priority`]). Ist die Art im Filter aus, gibt es
/// keinen. Beides (alle Körper, Filter aus → leer) ist nicht gegen Fusion gemessen.
fn candidates(state: &AppState, kind: Kind) -> Vec<Pick> {
    let f = &state.tools.filter;
    let per_body = |on: bool, each: fn(&AppState, usize) -> Vec<Pick>| -> Vec<Pick> {
        if !on {
            return Vec::new();
        }
        pickable_bodies(state)
            .flat_map(|j| each(state, j))
            .collect()
    };
    match kind {
        Kind::Body => pickable_bodies(state)
            .filter(|j| {
                if state.bodies[*j].kind == BodyKind::Mesh {
                    f.mesh_bodies
                } else {
                    f.bodies
                }
            })
            .map(Pick::Body)
            .collect(),
        Kind::Face => per_body(f.body_faces, body_faces),
        Kind::Edge => per_body(f.body_edges, body_edges),
        Kind::Vertex => per_body(f.body_vertices, body_vertices),
        Kind::SketchCurve if f.sketch_curves => sketch_curves(state),
        Kind::SketchPoint if f.sketch_points => sketch_points(state),
        Kind::Construction if f.construction => construction(state),
        Kind::Canvas if f.canvas => state
            .selectable_canvas_quads()
            .into_iter()
            .map(|(id, _)| Pick::Canvas(id))
            .collect(),
        Kind::SketchCurve | Kind::SketchPoint | Kind::Construction | Kind::Canvas => Vec::new(),
    }
}

/// „Alles Sichtbare“ bei leerer Auswahl. Die Menge ist gemessen (Fusion-Messung 2026-12-21,
/// Vault-Notiz „TP8 Etappe 3 Fusion-Messung“): Körper und Skizzen mit Inhalt;
/// Konstruktionsgeometrie und Leinwände gehören nicht dazu. Unter dem Filter (nicht gemessen,
/// Prüfpunkt im Handtest): je Körper der ganze Körper, ist „Körper“ aus, seine Flächen, sonst
/// seine Kanten. Je Skizze ihre gezeichneten Kurven (samt Textumrissen); hat sie keine oder sind
/// Kurven im Filter aus, ihre Punkte. Eine leere Skizze trägt nichts bei.
fn all_visible(state: &AppState) -> Vec<Pick> {
    let f = &state.tools.filter;
    let mut out = Vec::new();
    for j in pickable_bodies(state) {
        if state.bodies[j].kind == BodyKind::Mesh {
            if f.mesh_bodies {
                out.push(Pick::Body(j));
            }
        } else if f.bodies {
            out.push(Pick::Body(j));
        } else if f.body_faces {
            out.extend(body_faces(state, j));
        } else if f.body_edges {
            out.extend(body_edges(state, j));
        }
    }
    for (id, sk) in sketches(state) {
        let curves = if f.sketch_curves {
            curves_of(state, id, sk)
        } else {
            Vec::new()
        };
        if !curves.is_empty() {
            out.extend(curves);
        } else if f.sketch_points {
            out.extend(points_of(state, id, sk));
        }
    }
    out
}

/// Das Ergebnis von „Auswahl invertieren“ (ohne es anzuwenden): alle Kandidaten der Art des
/// zuletzt gewählten Elements, die nicht gewählt sind; Elemente anderer Art fallen heraus. Leere
/// Auswahl: alles Sichtbare.
pub fn inverted(state: &AppState) -> Vec<Pick> {
    let Some(last) = state.selection.primary() else {
        return all_visible(state);
    };
    let kind = kind_of(&last);
    // Ecken: dieselbe Lage zählt als gewählt, gleich über welches Kantenende.
    let chosen_corners: HashSet<(usize, [i64; 3])> = state
        .selection
        .items()
        .iter()
        .filter_map(|p| match *p {
            Pick::Vertex { body, edge, end } => Some((body, vertex_key(state, body, edge, end)?)),
            _ => None,
        })
        .collect();
    candidates(state, kind)
        .into_iter()
        .filter(|p| match *p {
            Pick::Vertex { body, edge, end } => vertex_key(state, body, edge, end)
                .is_none_or(|k| !chosen_corners.contains(&(body, k))),
            _ => !state.selection.contains(p),
        })
        .collect()
}

/// Befehl „Auswahl invertieren“ (Spec §7): ersetzt die Auswahl durch [`inverted`]; kein
/// Rückgängig-Schritt.
pub fn invert(state: &mut AppState) {
    let picks = inverted(state);
    state.apply_selection(&picks, SelectMode::Replace);
}

/// „Auswahl invertieren“ aus Menü, Taste, Liste oder Box; gesperrt nur ein Hinweis.
pub fn run_invert(ws: &mut Workspace) {
    match crate::command_catalog::availability(ws, Action::SelectInvert) {
        Ok(()) => invert(&mut ws.active_tab_mut().state),
        Err(why) => hint(&mut ws.active_tab_mut().state, why),
    }
}

pub(crate) fn hint(state: &mut AppState, why: String) {
    state.message = None;
    state.info = Some(why);
}

// ---- Auswahl nach Größe -----------------------------------------------------------------------

/// Größe des Körpers `j` (Index in `bodies`): die Diagonale seines achsparallelen Hüllquaders in
/// Weltkoordinaten (mm), aus [`AppState::body_extent`] (B-Rep genau, Netzkörper ihr Netz). 0 bei
/// unbekanntem Körper oder leerer Hülle.
pub fn body_size(state: &AppState, j: usize) -> f64 {
    state
        .body_extent(j)
        .map(|b| (b.max - b.min).length())
        .filter(|d| d.is_finite())
        .unwrap_or(0.0)
}

/// Die Auswahl vor dem Befehl, zum Wiederherstellen beim Abbrechen.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Saved {
    selection: Selection,
    feature: Option<FeatureId>,
}

impl Saved {
    /// Merkt die jetzige Auswahl.
    pub(crate) fn capture(state: &AppState) -> Saved {
        Saved {
            selection: state.selection.clone(),
            feature: state.selected_feature,
        }
    }

    /// Stellt die Auswahl wieder her, soweit es ihre Elemente noch gibt.
    pub(crate) fn restore(self, state: &mut AppState) {
        let keep: Vec<Pick> = self
            .selection
            .items()
            .iter()
            .copied()
            .filter(|p| pick_exists(state, p))
            .collect();
        state.apply_selection(&keep, SelectMode::Replace);
        // Mit Elementen folgen gewählter Körper und Feature dem Hauptelement (wie beim Klick);
        // ohne kehrt das im Browser gewählte Feature (etwa eine Skizze) zurück.
        if keep.is_empty() {
            state.selected_feature = self
                .feature
                .filter(|id| state.document.feature(*id).is_some());
        }
    }
}

/// Befehlsfenster „Auswahl nach Größe“: Grenzen in mm (inklusive). Jede Änderung der Grenzen
/// wählt die Treffer sofort; OK behält sie, Abbrechen stellt die alte Auswahl her.
#[derive(Clone, Debug, PartialEq)]
pub struct SizeDialog {
    pub min: f64,
    pub max: f64,
    /// Größter wählbarer Körper beim Öffnen (Ende der Schieber).
    largest: f64,
    hits: usize,
    saved: Saved,
    /// Das Fenster stand schon als laufender Befehl im Protokoll: Ab dann beendet es ein anderer
    /// Befehl (Werkzeugwechsel).
    registered: bool,
}

impl SizeDialog {
    /// Öffnet mit den Vorgaben (0 bis zur Hälfte des größten Körpers), merkt die Auswahl und
    /// wählt die Treffer.
    pub fn open(state: &mut AppState) -> SizeDialog {
        let largest = pickable_bodies(state)
            .map(|j| body_size(state, j))
            .fold(0.0, f64::max);
        let mut d = SizeDialog {
            min: 0.0,
            max: largest / 2.0,
            largest,
            hits: 0,
            saved: Saved::capture(state),
            registered: false,
        };
        d.select(state);
        d
    }

    /// Größter Körper beim Öffnen (mm).
    pub fn largest(&self) -> f64 {
        self.largest
    }

    /// Die Körper mit `min <= Größe <= max`, aufsteigend. Nur Körper, ohne Auswahlfilter: Fusion
    /// hat im Fenster eine eigene Art (Körper/Komponente; Fusion-Messung 2026-12-21, Vault-Notiz
    /// „TP8 Etappe 3 Fusion-Messung“); Komponenten gibt es hier noch nicht. Dass der Auswahlfilter
    /// dabei nicht gilt, ist nicht gegen Fusion gemessen (Prüfpunkt im Handtest).
    pub fn hits(&self, state: &AppState) -> Vec<Pick> {
        pickable_bodies(state)
            .filter(|j| {
                let d = body_size(state, *j);
                self.min <= d && d <= self.max
            })
            .map(Pick::Body)
            .collect()
    }

    /// Zahl der Treffer beim letzten Wählen.
    pub fn hit_count(&self) -> usize {
        self.hits
    }

    /// Ist der Bereich gültig (Min nicht über Max)?
    pub fn range_ok(&self) -> bool {
        self.min <= self.max
    }

    /// Geht OK? Nur mit gültigem Bereich und mindestens einem Treffer (Spec §10).
    pub fn can_apply(&self) -> bool {
        self.range_ok() && self.hits > 0
    }

    /// Setzt beide Grenzen (mm, nicht unter 0) und wählt die Treffer neu.
    pub fn set_bounds(&mut self, state: &mut AppState, min: f64, max: f64) {
        if min.is_finite() {
            self.min = min.max(0.0);
        }
        if max.is_finite() {
            self.max = max.max(0.0);
        }
        self.select(state);
    }

    /// Wählt die Treffer (ersetzt die Auswahl, kein Schritt).
    fn select(&mut self, state: &mut AppState) {
        let picks = self.hits(state);
        self.hits = picks.len();
        state.apply_selection(&picks, SelectMode::Replace);
    }

    /// Abbrechen: die alte Auswahl zurück, soweit es ihre Elemente noch gibt.
    pub fn cancel(self, state: &mut AppState) {
        self.saved.restore(state);
    }

    /// Zeigt das Fenster; `Some(true)` bei OK, `Some(false)` bei Abbrechen, sonst `None`.
    fn show(&mut self, ctx: &egui::Context, state: &mut AppState) -> Option<bool> {
        let unit = current_unit();
        let top = length_in_unit(self.largest, unit);
        let min_shown = length_in_unit(self.min, unit);
        let max_shown = length_in_unit(self.max, unit);
        let (mut min, mut max) = (min_shown, max_shown);
        let (mut ok, mut cancel, mut esc) = (false, false, false);
        let mut open = true;
        let popup_open = egui::Popup::is_any_open(ctx);
        let can_apply = self.can_apply();
        let range_ok = self.range_ok();
        let hits = self.hits;
        Dialog::new(tr!("action-select-by-size"), DialogSize::Normal)
            .dock_key(DOCK_KEY)
            .id(egui::Id::unique("planora_select_by_size_dialog"))
            .open(&mut open)
            .show_with_footer(
                ctx,
                |ui| {
                    for (label, value) in [
                        (tr!("select-size-min"), &mut min),
                        (tr!("select-size-max"), &mut max),
                    ] {
                        ui.label(label);
                        ui.horizontal(|ui| {
                            length_field(ui, value, unit);
                            ui.add(
                                egui::Slider::new(value, 0.0..=top.max(f64::MIN_POSITIVE))
                                    .show_value(false),
                            );
                        });
                    }
                    ui.add_space(theme::SPACE_1);
                    ui.horizontal(|ui| {
                        ui.label(tr!("select-size-count"));
                        ui.label(theme::value(hits.to_string()));
                    });
                    if !range_ok {
                        ui.add_space(theme::SPACE_1);
                        ui.colored_label(ui.visuals().warn_fg_color, tr!("select-size-bad-range"));
                    }
                    if !popup_open && crate::dialog::escape_pressed(ui, true) {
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
        // Nur übernehmen, was die Eingabe wirklich geändert hat (kein Runden über die Anzeige).
        let new_min = size_changed(min, min_shown, unit).then(|| length_from_unit(min, unit));
        let new_max = size_changed(max, max_shown, unit).then(|| length_from_unit(max, unit));
        if new_min.is_some() || new_max.is_some() {
            self.set_bounds(
                state,
                new_min.unwrap_or(self.min),
                new_max.unwrap_or(self.max),
            );
        }
        if ok && self.can_apply() {
            Some(true)
        } else if cancel || esc || !open {
            Some(false)
        } else {
            None
        }
    }
}

/// Text einer Grenze (`v` schon in `unit`) wie die übrigen Längen der App
/// ([`planora_i18n::fmt_len_num`]: Nachkommastellen der Einheit, in mm zwei).
pub fn format_size(v: f64, unit: DisplayUnit) -> String {
    planora_i18n::fmt_num(v, unit.decimals())
}

/// Hat die Eingabe `new` die angezeigte Grenze `shown` geändert? Bestätigen ohne Änderung liefert
/// den gerundeten Text der Anzeige zurück; das gilt nicht als Änderung, damit die Grenze genau
/// bleibt (etwa die halbe Diagonale nicht auf zwei Stellen gerundet wird).
fn size_changed(new: f64, shown: f64, unit: DisplayUnit) -> bool {
    new != shown && parse_num(&format_size(shown, unit)) != Some(new)
}

/// Längenfeld in der Dokumenteinheit, mit den Nachkommastellen der Einheit ([`format_size`]).
fn length_field(ui: &mut egui::Ui, value: &mut f64, unit: DisplayUnit) {
    let speed = (value.abs() * 0.01).max(1e-3);
    theme::field(
        ui,
        egui::DragValue::new(value)
            .speed(speed)
            .range(0.0..=f64::MAX)
            .suffix(format!(" {}", unit.symbol()))
            .custom_formatter(move |v, _| format_size(v, unit))
            .custom_parser(parse_num),
    );
}

/// Gibt es das Element der Auswahl noch (nach Rückgängig oder Neuberechnung)?
fn pick_exists(state: &AppState, p: &Pick) -> bool {
    let body_ok = |j: usize| j < state.bodies.len();
    match *p {
        Pick::Body(j) => body_ok(j),
        Pick::Face(f) => {
            body_ok(f.body)
                && state.bodies[f.body]
                    .mesh
                    .face_ranges
                    .iter()
                    .any(|r| r.face == f.face)
        }
        Pick::Edge(e) => {
            body_ok(e.body)
                && state.bodies[e.body]
                    .mesh
                    .edge_lines
                    .iter()
                    .any(|l| l.edge == e.edge)
        }
        Pick::Vertex { body, edge, end } => vertex_key(state, body, edge, end).is_some(),
        Pick::SketchCurve { sketch, .. } | Pick::SketchPoint { sketch, .. } => {
            state.document.sketch_of(sketch).is_some()
        }
        Pick::Plane(id) | Pick::Axis(id) | Pick::Point(id) | Pick::Canvas(id) => {
            state.document.feature(id).is_some() || state.is_construction_copy(id)
        }
        Pick::Ucs(id) | Pick::UcsPart(id, _) => state
            .document
            .feature(id)
            .is_some_and(|f| matches!(f.kind, FeatureKind::Ucs(_))),
        Pick::OriginPlane(_) => true,
    }
}

// ---- Nach Name wählen -------------------------------------------------------------------------

/// Die Körper, deren Name `text` als Teilwort enthält, ohne Unterschied von Groß- und
/// Kleinschreibung, aufsteigend (Spec §7). Nur sichtbare und nicht gesperrte Körper
/// ([`pickable_bodies`]); der Auswahlfilter gilt nicht. Leerer Text (auch nur Leerzeichen) findet
/// nichts. Skizzen, Konstruktionsgeometrie und Komponenten durchsucht der Befehl nicht: Komponenten
/// gibt es hier noch nicht, der Rest ist nicht gegen Fusion gemessen (Prüfpunkt im Handtest).
pub fn by_name(state: &AppState, text: &str) -> Vec<Pick> {
    let needle = text.trim().to_lowercase();
    if needle.is_empty() {
        return Vec::new();
    }
    pickable_bodies(state)
        .filter(|j| state.bodies[*j].name.to_lowercase().contains(&needle))
        .map(Pick::Body)
        .collect()
}

/// Befehlsfenster „Nach Name wählen“: Feld „Name“, Haken „Körper“, Knopf „Suchen“ (erst mit
/// Text). Gewählt wird erst mit „Suchen“ oder Enter, nicht beim Tippen; Enter sucht und
/// bestätigt. OK geht mit mindestens einem Treffer; Abbrechen stellt die alte Auswahl her.
#[derive(Clone, Debug, PartialEq)]
pub struct NameDialog {
    /// Der gesuchte Name (Teilwort).
    pub text: String,
    /// Haken „Körper“. In Fusion ist er anfangs aus und „Komponenten“ an; Komponenten gibt es
    /// hier noch nicht, darum ist er von Anfang an gesetzt (Abweichung, `offene-punkte.md`).
    pub bodies: bool,
    /// Treffer der letzten Suche.
    hits: usize,
    saved: Saved,
    /// Siehe [`SizeDialog`]: schon als laufender Befehl gemeldet.
    registered: bool,
}

impl NameDialog {
    /// Öffnet leer und ändert die Auswahl nicht: Gewählt wird erst nach „Suchen“.
    pub fn open(state: &AppState) -> NameDialog {
        NameDialog {
            text: String::new(),
            bodies: true,
            hits: 0,
            saved: Saved::capture(state),
            registered: false,
        }
    }

    /// Zahl der Treffer der letzten Suche.
    pub fn hit_count(&self) -> usize {
        self.hits
    }

    /// Geht „Suchen“? Erst mit Text (Spec §7) und mit gesetztem Haken.
    pub fn can_search(&self) -> bool {
        self.bodies && !self.text.trim().is_empty()
    }

    /// Geht OK? Nur mit mindestens einem Treffer (Spec §10).
    pub fn can_apply(&self) -> bool {
        self.hits > 0
    }

    /// Die Treffer für den jetzigen Text ([`by_name`]); ohne Haken „Körper“ gibt es nichts zu
    /// finden.
    pub fn found(&self, state: &AppState) -> Vec<Pick> {
        if self.bodies {
            by_name(state, &self.text)
        } else {
            Vec::new()
        }
    }

    /// „Suchen“: wählt die Treffer (ersetzt die Auswahl, kein Schritt) und klappt den Browser zu
    /// ihnen auf. Ohne Text wirkt es nicht.
    pub fn search(&mut self, state: &mut AppState) {
        if !self.can_search() {
            return;
        }
        let picks = self.found(state);
        self.hits = picks.len();
        state.apply_selection(&picks, SelectMode::Replace);
        let ends = state.document.body_ends();
        let rows: Vec<FeatureId> = picks
            .iter()
            .filter_map(|p| match p {
                Pick::Body(j) => Some(ends.end(state.bodies[*j].source).feature),
                _ => None,
            })
            .collect();
        crate::history_bar::reveal_rows(state, &rows);
    }

    /// Enter: sucht und bestätigt, wenn es Treffer gibt. `true`: übernehmen.
    pub fn search_and_confirm(&mut self, state: &mut AppState) -> bool {
        self.search(state);
        self.can_apply()
    }

    /// Abbrechen: die alte Auswahl zurück, soweit es ihre Elemente noch gibt.
    pub fn cancel(self, state: &mut AppState) {
        self.saved.restore(state);
    }

    fn field_id() -> egui::Id {
        egui::Id::unique("planora_select_by_name_field")
    }

    /// Zeigt das Fenster; `Some(true)` bei OK, `Some(false)` bei Abbrechen, sonst `None`.
    fn show(&mut self, ctx: &egui::Context, state: &mut AppState) -> Option<bool> {
        let (mut ok, mut cancel, mut esc, mut enter, mut search) =
            (false, false, false, false, false);
        let mut open = true;
        let popup_open = egui::Popup::is_any_open(ctx);
        let can_search = self.can_search();
        let can_apply = self.can_apply();
        let hits = self.hits;
        let (text, bodies) = (&mut self.text, &mut self.bodies);
        Dialog::new(tr!("action-select-by-name"), DialogSize::Normal)
            .dock_key(NAME_DOCK_KEY)
            .id(egui::Id::unique("planora_select_by_name_dialog"))
            .open(&mut open)
            .show_with_footer(
                ctx,
                |ui| {
                    ui.label(tr!("select-name-label"));
                    // Enter im Feld sucht und bestätigt (wie Fusion), auch bevor „Suchen“ gedrückt
                    // wurde; ohne Text tut es nichts.
                    let field = crate::dialog::name_field_response(ui, Self::field_id(), text);
                    let in_field = crate::dialog::left_with_enter(ui, &field);
                    // Esc im Namensfeld (das dabei die Tastatur abgibt) bricht ab und wird
                    // verbraucht: Die Ansicht leert sonst im selben Bild die eben
                    // wiederhergestellte Auswahl. Esc in einem anderen Feld zählt nicht.
                    if field.lost_focus()
                        && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
                    {
                        esc = true;
                    }
                    // Auch Enter, solange kein Feld tippt (das Feld hat die Tastatur abgegeben).
                    let loose = !crate::viewport::typing(ui.ctx())
                        && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    if (in_field || loose) && can_search {
                        enter = true;
                    }
                    ui.checkbox(bodies, tr!("select-name-bodies"));
                    ui.horizontal(|ui| {
                        if ui
                            .add_enabled(can_search, egui::Button::new(tr!("select-name-search")))
                            .clicked()
                        {
                            search = true;
                        }
                    });
                    ui.add_space(theme::SPACE_1);
                    ui.horizontal(|ui| {
                        ui.label(tr!("select-name-count"));
                        ui.label(theme::value(hits.to_string()));
                    });
                    if !popup_open && !esc && crate::dialog::escape_pressed(ui, true) {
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
        if search {
            self.search(state);
        }
        if enter && self.search_and_confirm(state) {
            ok = true;
        }
        if ok && self.can_apply() {
            Some(true)
        } else if cancel || esc || !open {
            Some(false)
        } else {
            None
        }
    }
}

// ---- Arbeitsbereich ---------------------------------------------------------------------------

/// Was die Befehlsfenster der Auswahlwerkzeuge gemeinsam haben: Platz im Tab, Schlüssel für den
/// laufenden Befehl, Anzeigen und Abbrechen.
pub(crate) trait SelectWindow: Sized {
    /// Platz in [`crate::dialog`]-Schlüsseln ([`crate::detach::DIALOG_KEYS`]).
    const KEY: &'static str;
    /// Der Platz des Fensters im Tab.
    fn slot(tab: &mut DocTab) -> &mut Option<Self>;
    /// Schon als laufender Befehl gemeldet?
    fn registered(&mut self) -> &mut bool;
    /// Zeigt das Fenster: `Some(true)` OK, `Some(false)` Abbrechen, sonst `None`.
    fn run(&mut self, ctx: &egui::Context, state: &mut AppState) -> Option<bool>;
    /// Bricht ab: alte Auswahl zurück.
    fn abort(self, state: &mut AppState);
    /// Wird in jedem Bild gerufen, in dem das Fenster nicht offen ist.
    fn idle(_ctx: &egui::Context) {}
}

impl SelectWindow for SizeDialog {
    const KEY: &'static str = DOCK_KEY;
    fn slot(tab: &mut DocTab) -> &mut Option<Self> {
        &mut tab.select_size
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

impl SelectWindow for NameDialog {
    const KEY: &'static str = NAME_DOCK_KEY;
    fn slot(tab: &mut DocTab) -> &mut Option<Self> {
        &mut tab.select_name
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
    fn idle(ctx: &egui::Context) {
        // Das Namensfeld beim nächsten Öffnen wieder markieren und fokussieren.
        crate::dialog::forget_name_field(ctx, Self::field_id());
    }
}

/// Öffnet ein Befehlsfenster der Auswahlwerkzeuge: prüft den Katalog (gesperrt nur ein Hinweis),
/// lässt ein schon offenes Fenster, wie es ist, schließt sonst andere Befehlsfenster und Wahlmodi
/// (ein Befehl zur Zeit) und liefert den Tab zum Anlegen des Fensters.
pub(crate) fn begin<W: SelectWindow>(ws: &mut Workspace, action: Action) -> Option<&mut DocTab> {
    if let Err(why) = crate::command_catalog::availability(ws, action) {
        hint(&mut ws.active_tab_mut().state, why);
        return None;
    }
    let tab = ws.active_tab_mut();
    if W::slot(tab).is_some() {
        return None;
    }
    // Andere Befehlsfenster und Wahlmodi schließen (wie die Prüffenster; der Schwerpunkt wird
    // danach eigens geschlossen, weil `close_others` ein Fenster offen lässt). Das schließt auch
    // das andere Auswahlfenster mit Abbrechen.
    crate::inspect_windows::close_others(tab, crate::inspect_windows::InspectWindow::CenterOfMass);
    crate::center_of_mass::close(tab);
    Some(tab)
}

/// Befehl „Nach Name wählen“: öffnet das Fenster, ohne die Auswahl zu ändern.
pub fn open_name(ws: &mut Workspace) {
    if let Some(tab) = begin::<NameDialog>(ws, Action::SelectByName) {
        tab.select_name = Some(NameDialog::open(&tab.state));
    }
}

/// Befehl „Auswahl nach Größe“: öffnet das Fenster und wählt die Treffer der Vorgabe.
pub fn open(ws: &mut Workspace) {
    if let Some(tab) = begin::<SizeDialog>(ws, Action::SelectBySize) {
        let d = SizeDialog::open(&mut tab.state);
        tab.select_size = Some(d);
    }
}

/// Bricht die Fenster des Tabs ab (alte Auswahl zurück); ohne Fenster nichts.
pub fn cancel(tab: &mut DocTab) {
    if let Some(d) = tab.select_size.take() {
        d.cancel(&mut tab.state);
    }
    if let Some(d) = tab.select_name.take() {
        d.cancel(&mut tab.state);
    }
    if let Some(d) = tab.select_boundary.take() {
        d.cancel(&mut tab.state);
    }
    if let Some(d) = tab.select_seed.take() {
        d.cancel(&mut tab.state);
    }
    crate::select_boundary::clear_view(&mut tab.state);
    crate::select_seed::clear_view(&mut tab.state);
}

/// Zeigt die Fenster des aktiven Tabs. Ein anderer Befehl (Fenster, Wahlmodus, Werkzeug der
/// Skizze, offene Skizze) bricht sie ab; Navigationswerkzeuge nicht.
pub fn show_in_ws(ctx: &egui::Context, ws: &mut Workspace) {
    let tab = ws.active_tab_mut();
    show_window::<SizeDialog>(ctx, tab);
    show_window::<NameDialog>(ctx, tab);
    show_window::<crate::select_boundary::BoundaryDialog>(ctx, tab);
    show_window::<crate::select_seed::SeedDialog>(ctx, tab);
    // Ohne Fenster keine Form, keine Griffe und kein Wahlmodus in der Ansicht.
    if tab.select_boundary.is_none() {
        crate::select_boundary::clear_view(&mut tab.state);
    }
    if tab.select_seed.is_none() {
        crate::select_seed::clear_view(&mut tab.state);
    }
}

fn show_window<W: SelectWindow>(ctx: &egui::Context, tab: &mut DocTab) {
    let Some(mut dialog) = W::slot(tab).take() else {
        W::idle(ctx);
        return;
    };
    let state = &tab.state;
    let mine = state.running_window_key() == Some(W::KEY);
    let superseded = *dialog.registered()
        && match state.running_command().map(|r| r.kind) {
            Some(RunningKind::Window(_)) => !mine,
            Some(RunningKind::NavTool) | None => false,
            Some(RunningKind::PickMode | RunningKind::SketchTool) => true,
        };
    *dialog.registered() |= mine;
    if superseded || state.sketch_session.is_some() {
        dialog.abort(&mut tab.state);
        return;
    }
    match dialog.run(ctx, &mut tab.state) {
        None => *W::slot(tab) = Some(dialog),
        Some(true) => {}
        Some(false) => dialog.abort(&mut tab.state),
    }
}
