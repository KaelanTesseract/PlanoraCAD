//! Befehl „Krümmungskammanalyse“ (Prüfen, 10h, Task 9): das Befehlsfenster mit den gewählten
//! Körperkanten, Dichte und Maßstab, seine Vorschau ([`crate::shape_targets::CombPreview`]) und
//! die Wahl in der Ansicht ([`AppState::comb_pick`]): Ein Klick auf eine Kante nimmt sie auf oder
//! wieder heraus.
//!
//! Solange das Fenster offen ist, schreibt [`show_in_ws`] je Bild die Vorschau; Schließen (OK,
//! Abbrechen, Esc, ein anderes Fenster) nimmt sie weg. OK legt die Analyse an oder ändert sie in
//! einem Rückgängig-Schritt. Beim Öffnen schließt es die anderen Prüffenster, darunter die
//! Isokurvenanalyse: beide Vorschauen teilen sich einen Platz im Zeichenspeicher.

use crate::dialog::{Dialog, DialogSize};
use crate::inspect_windows::{self, InspectWindow};
use crate::measure_target::MeasureTarget;
use crate::selection::SelectMode;
use crate::shape_targets::{CombPreview, merge_resolved};
use crate::state::{AppState, PickFilter};
use crate::theme;
use crate::view_panes::PaneView;
use crate::workspace::{DocTab, Workspace};
use egui::{Rect, Shape, Stroke};
use planora_feature::{
    ANALYSIS_COMB_SCALE_MIN, CombAnalysisDef, EdgeRef, MAX_ANALYSIS_EDGES, resolve_edge,
};
use planora_i18n::tr;
use planora_kernel::{Edge, Id, Solid};
use planora_render::Pick;
use planora_sketch::comb::{COMB_DENSITY, COMB_SCALE_MAX};
use std::cell::Cell;

thread_local! {
    /// Zahl der aufgelösten Kantenverweise dieses Fadens (für Tests: ein Klick löst nicht je
    /// Listenkante neu auf).
    static EDGE_RESOLUTIONS: Cell<usize> = const { Cell::new(0) };
}

/// Wie oft dieser Faden einen Kantenverweis des Fensters aufgelöst hat (für Tests).
pub fn edge_resolutions() -> usize {
    EDGE_RESOLUTIONS.with(Cell::get)
}

/// Eine aufgelöste Kante: Körperindex und Kante; `None`, wenn sich der Verweis nicht mehr
/// auflösen lässt.
pub type EdgeSpot = Option<(usize, Id<Edge>)>;

/// Ergebnis eines Fensters der Ansicht für das Feld „Kanten“: (Körperindex, Kante) und Modus.
pub type CombWindow = (Vec<(usize, Id<Edge>)>, SelectMode);

/// Wahlmodus des offenen Fensters: Klicks aus der Ansicht und die aufgelösten Kanten für die
/// Umrisse.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CombPick {
    /// Geklickte Kanten (Körperindex, Kante), die das Fenster noch nicht abgeholt hat.
    pub clicked: Vec<(usize, Id<Edge>)>,
    /// Ergebnis eines Fensters in der Ansicht (Körperindex, Kante) mit seinem Modus, noch nicht
    /// abgeholt ([`crate::window_target`]).
    pub window: Option<CombWindow>,
    /// Die Kanten des Fensters, aufgelöst am Stand `memo` (das Fenster setzt sie je Bild).
    pub spots: Vec<EdgeSpot>,
    /// Stand der Körper und Kanten, für die `spots` gelten.
    memo: Option<(u64, Vec<EdgeRef>)>,
}

/// Befehlsfenster „Krümmungskammanalyse“: die Eingaben und die bearbeitete Analyse (`None`:
/// neu).
#[derive(Clone, Debug, PartialEq)]
pub struct CombDialog {
    pub def: CombAnalysisDef,
    pub editing: Option<u32>,
    /// Hinweiszeile, nachdem die bearbeitete Analyse verschwunden ist
    /// ([`crate::inspect_windows::track_edited`]).
    pub gone_message: Option<String>,
    /// Kennung der verschwundenen bearbeiteten Analyse (zum Wiederverbinden nach Wiederholen).
    pub gone_id: Option<u32>,
}

/// Körperindex und Kante, auf die `r` verweist.
/// Die Körper werden vom Aufrufer einmal gesammelt (ein Durchgang über viele Kanten braucht sie
/// nur einmal).
fn edge_spot_in(state: &AppState, solids: &[&Solid], r: &EdgeRef) -> EdgeSpot {
    EDGE_RESOLUTIONS.with(|n| n.set(n.get() + 1));
    resolve_edge(solids, r, &state.kernel.tolerance)
        .ok()
        .map(|e| (e.body, e.edge))
}

/// Die aufgelösten Kanten des Fensters für genau diese `edges` am aktuellen Stand der Körper,
/// wenn das Fenster sie schon aufgelöst hat ([`refresh_spots`]).
fn known_spots<'a>(state: &'a AppState, edges: &[EdgeRef]) -> Option<&'a [EdgeSpot]> {
    let pick = state.comb_pick.as_ref()?;
    let (rev, known) = pick.memo.as_ref()?;
    (*rev == state.bodies_revision && known == edges && pick.spots.len() == edges.len())
        .then_some(pick.spots.as_slice())
}

// ---- Eingaben ---------------------------------------------------------------------------------

impl CombDialog {
    /// Neues Fenster mit der Vorauswahl `edges` und den Vorgaben (Dichte 50, Maßstab 1).
    pub fn new(edges: Vec<EdgeRef>) -> CombDialog {
        CombDialog {
            def: CombAnalysisDef::new(edges),
            editing: None,
            gone_message: None,
            gone_id: None,
        }
    }

    /// Fenster zum Bearbeiten der Analyse `id` mit ihren gespeicherten Eingaben.
    pub fn edit(id: u32, def: CombAnalysisDef) -> CombDialog {
        CombDialog {
            def,
            editing: Some(id),
            gone_message: None,
            gone_id: None,
        }
    }

    /// Gibt es etwas zu bestätigen? Ohne Kante ist OK gesperrt.
    pub fn can_apply(&self) -> bool {
        !self.def.edges.is_empty()
    }

    /// Dichte des Kamms, geklemmt auf 2 bis 100.
    pub fn set_density(&mut self, density: i64) {
        let n = density.clamp(
            i64::from(*COMB_DENSITY.start()),
            i64::from(*COMB_DENSITY.end()),
        );
        self.def.comb.density = u32::try_from(n).unwrap_or(*COMB_DENSITY.start());
    }

    /// Maßstab des Kamms, geklemmt auf 0 bis 100; keine Zahl lässt den Wert.
    pub fn set_scale(&mut self, scale: f64) {
        if scale.is_finite() {
            self.def.comb.scale = scale.clamp(ANALYSIS_COMB_SCALE_MIN, COMB_SCALE_MAX);
        }
    }

    /// Setzt einen Klick auf die Kante `edge` des Körpers `body` um: Eine Kante, die schon in
    /// der Liste steht (auch über einen anderen Verweis auf dieselbe Kante), geht wieder heraus,
    /// sonst kommt sie hinein. Netzkörper haben keine Kanten (`iso-mesh-only`), mehr als
    /// [`MAX_ANALYSIS_EDGES`] Kanten gibt `comb-too-many-edges`. Fehler als Text für die
    /// Statuszeile.
    pub fn click(&mut self, state: &AppState, body: usize, edge: Id<Edge>) -> Result<(), String> {
        let Some(b) = state.bodies.get(body) else {
            return Ok(());
        };
        if state.is_mesh(body) {
            return Err(tr!("iso-mesh-only"));
        }
        // Eine Kante ohne markierte Nachbarflächen lässt sich nicht verweisen: kein Ziel.
        let Ok(r) = EdgeRef::from_edge(&b.solid, edge, &state.kernel.tolerance) else {
            return Ok(());
        };
        // Die Kanten der Liste sind schon aufgelöst (sonst frisch, einmal je Kante).
        let at = match known_spots(state, &self.def.edges) {
            Some(known) => self
                .def
                .edges
                .iter()
                .zip(known)
                .position(|(x, k)| *x == r || *k == Some((body, edge))),
            None => {
                let solids: Vec<&Solid> = state.bodies.iter().map(|b| &*b.solid).collect();
                self.def
                    .edges
                    .iter()
                    .position(|x| *x == r || edge_spot_in(state, &solids, x) == Some((body, edge)))
            }
        };
        if let Some(at) = at {
            self.def.edges.remove(at);
            return Ok(());
        }
        if self.def.edges.len() >= MAX_ANALYSIS_EDGES {
            return Err(tr!("comb-too-many-edges"));
        }
        self.def.edges.push(r);
        Ok(())
    }

    /// Übernimmt die Eingaben ins Dokument: legt die Analyse an oder ändert sie. Liefert die
    /// Kennung (0, wenn nichts angelegt wurde).
    pub fn apply(&self, state: &mut AppState) -> u32 {
        match self.editing {
            Some(id) => {
                state.document.edit_curvature_comb(id, self.def.clone());
                id
            }
            None => state.document.add_curvature_comb(self.def.clone()),
        }
    }

    /// Ist `p` schon die Vorschau dieser Eingaben (ohne sie zu kopieren)?
    fn is_preview(&self, p: &CombPreview) -> bool {
        p.editing == self.editing && p.def == self.def
    }

    /// Die Vorschau dieser Eingaben.
    fn preview(&self) -> CombPreview {
        CombPreview {
            editing: self.editing,
            def: self.def.clone(),
        }
    }

    /// Zeigt das Fenster; liefert `Some(true)` bei OK, `Some(false)` bei Abbrechen und `None`,
    /// solange es offen bleibt.
    fn show(&mut self, ctx: &egui::Context) -> Option<bool> {
        let gone_message = self.gone_message.clone();
        let (mut ok, mut cancel, mut esc) = (false, false, false);
        let mut open = true;
        let popup_open = egui::Popup::is_any_open(ctx);
        let can_apply = self.can_apply();
        let count = self.def.edges.len();
        let (mut density, mut scale) = (self.def.comb.density, self.def.comb.scale);
        Dialog::new(tr!("comb-title"), DialogSize::Normal)
            .dock_key("curvature_comb")
            .id(egui::Id::unique("planora_comb_dialog"))
            .open(&mut open)
            .show_with_footer(
                ctx,
                |ui| {
                    ui.label(egui::RichText::new(tr!("comb-edges")).strong());
                    let text = if count == 0 {
                        egui::RichText::new(tr!("comb-pick-edges")).weak()
                    } else {
                        egui::RichText::new(tr!("comb-edges-count", count = count))
                    };
                    ui.add(egui::Label::new(text).wrap());
                    ui.add_space(theme::SPACE_1);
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
        self.set_density(i64::from(density));
        self.set_scale(scale);
        if ok {
            Some(true)
        } else if cancel || esc || !open {
            Some(false)
        } else {
            None
        }
    }
}

// ---- Symbol -----------------------------------------------------------------------------------

/// Zeilensymbol im Browser: ein Kantenbogen mit Kammzähnen und Hülle in der Farbe des
/// Skizzenkamms, wie in der Ansicht.
pub fn paint_row_glyph(p: &egui::Painter, rect: Rect, dark: bool) {
    let size = rect.width().min(rect.height()) * 0.84;
    let (ink, _) = theme::center_of_mass_colors(dark);
    let comb = theme::sketch_colors(dark).comb;
    let c = rect.center();
    // Bogen unten im Symbol; Zähne zeigen nach oben, am Scheitel am längsten.
    let n = 7;
    let at = |s: f32| {
        let x = (s - 0.5) * size * 0.9;
        let y = size * 0.32 - (s * std::f32::consts::PI).sin() * size * 0.22;
        c + egui::vec2(x, y)
    };
    let tip = |s: f32| {
        let base = at(s);
        // Normale des Bogens nach außen (oben), Länge wie die Krümmung zur Mitte hin größer.
        let ds = 0.01;
        let d = at(s + ds) - at(s - ds);
        let normal = egui::vec2(d.y, -d.x).normalized();
        let length = size * (0.12 + 0.3 * (s * std::f32::consts::PI).sin());
        base + normal * length
    };
    let samples: Vec<f32> = (0..n).map(|i| i as f32 / (n - 1) as f32).collect();
    let tooth = Stroke::new(1.0, comb);
    for &s in &samples {
        p.add(Shape::line_segment([at(s), tip(s)], tooth));
    }
    p.add(Shape::line(
        samples.iter().map(|&s| tip(s)).collect(),
        Stroke::new(1.2, comb),
    ));
    let curve: Vec<egui::Pos2> = (0..=16).map(|i| at(i as f32 / 16.0)).collect();
    p.add(Shape::line(curve, Stroke::new(1.6, ink)));
}

/// Symbol des Menüeintrags in „Prüfen“: dieselbe Zeichnung wie die Zeile im Ordner „Analyse“.
pub fn menu_icon() -> crate::icons::IconSource {
    crate::icons::IconSource::Hand(crate::icons::HandIcon::CurvatureComb)
}

// ---- Auswahl im Befehlsfenster ----------------------------------------------------------------

/// Nur Kanten zählen als Ziel.
const EDGES_ONLY: PickFilter = PickFilter {
    planes: false,
    vertices: false,
    edges: true,
    faces: false,
    sketch_points: false,
    sketch_curves: false,
    axes: false,
    points: false,
    ucs: false,
    ucs_axes: false,
};

/// Eingabe der Ansicht, solange das Befehlsfenster offen ist: Die Kante unter dem Zeiger wird
/// Hover, ein Klick darauf nimmt sie auf oder heraus.
pub fn pick_input(response: &egui::Response, rect: Rect, state: &mut AppState) {
    let mut hover = None;
    let mut click = None;
    if let Some(p) = response.hover_pos() {
        let cursor = glam::Vec2::new(p.x - rect.left(), p.y - rect.top());
        let viewport = glam::Vec2::new(rect.width(), rect.height());
        if let Some(Pick::Edge(e)) = state.pick_with(cursor, viewport, EDGES_ONLY) {
            hover = Some(Pick::Edge(e));
            if response.clicked() {
                click = Some((e.body, e.edge));
            }
        }
    }
    state.set_hover(hover);
    if let (Some(c), Some(p)) = (click, state.comb_pick.as_mut()) {
        p.clicked.push(c);
    }
}

/// Umrisse der gewählten Kanten des Fensters.
pub fn pick_outlines(state: &AppState, pv: &PaneView) -> Vec<Shape> {
    let Some(pick) = state.comb_pick.as_ref() else {
        return Vec::new();
    };
    let stroke = Stroke::new(2.0, theme::accent(state.dark));
    pick.spots
        .iter()
        .flatten()
        .filter(|(b, _)| *b < state.bodies.len() && !state.is_body_hidden(*b))
        .flat_map(|&(body, edge)| {
            let target = MeasureTarget::Edge(planora_render::EdgeRef { body, edge });
            crate::material_dialog::target_outline(state, pv, &target, stroke)
        })
        .collect()
}

/// Holt ein Fenster der Ansicht ab ([`crate::window_target`]) und wendet seinen Modus auf das
/// Feld „Kanten“ an: Ersetzen leert es vorher, Umschalt nimmt nur Fehlende dazu, Strg schaltet
/// jede gefundene Kante um. Jede Kante geht über [`CombDialog::click`] (Meldungen wie beim Klick).
fn take_window(state: &mut AppState, dialog: &mut CombDialog) {
    let Some((found, mode)) = state.comb_pick.as_mut().and_then(|p| p.window.take()) else {
        return;
    };
    if mode == SelectMode::Replace {
        dialog.def.edges.clear();
    }
    for (body, edge) in found {
        refresh_spots(state, &dialog.def);
        let present = state
            .comb_pick
            .as_ref()
            .is_some_and(|p| p.spots.contains(&Some((body, edge))));
        if present && mode != SelectMode::Toggle {
            continue;
        }
        if let Err(text) = dialog.click(state, body, edge) {
            state.message = Some(text);
        }
    }
}

/// Löst die Kanten von `def` auf, wenn sich Körper oder Kanten seit dem letzten Mal geändert
/// haben (die Liste kann 1000 Kanten haben).
pub fn refresh_spots(state: &mut AppState, def: &CombAnalysisDef) {
    let Some(pick) = state.comb_pick.as_ref() else {
        return;
    };
    let current = pick
        .memo
        .as_ref()
        .is_some_and(|(rev, edges)| *rev == state.bodies_revision && *edges == def.edges);
    if current {
        return;
    }
    // Kanten, die schon am selben Stand aufgelöst sind, bleiben; aufgelöst wird nur Neues.
    let old = pick
        .memo
        .as_ref()
        .filter(|(rev, _)| *rev == state.bodies_revision)
        .filter(|(_, edges)| edges.len() == pick.spots.len())
        .map(|(_, edges)| (edges.as_slice(), pick.spots.as_slice()));
    let solids: Vec<&Solid> = state.bodies.iter().map(|b| &*b.solid).collect();
    let spots: Vec<EdgeSpot> =
        merge_resolved(old, &def.edges, |_, r| edge_spot_in(state, &solids, r));
    let memo = Some((state.bodies_revision, def.edges.clone()));
    if let Some(pick) = state.comb_pick.as_mut() {
        pick.spots = spots;
        pick.memo = memo;
    }
}

// ---- Arbeitsbereich ---------------------------------------------------------------------------

/// Öffnet das Fenster `dialog`. Andere Fenster und Wahlmodi schließen (nur eines wählt in der
/// Ansicht; die Isokurvenanalyse geht mit, ihre Vorschau teilt sich den Platz mit dieser); in
/// alten Versionen und in der Zeichnung ohne Wirkung.
fn open_with(ws: &mut Workspace, dialog: impl FnOnce(&DocTab) -> Option<CombDialog>) {
    let tab = ws.active_tab_mut();
    if inspect_windows::open_blocked(tab) {
        return;
    }
    let Some(d) = dialog(tab) else {
        return;
    };
    inspect_windows::close_others(tab, InspectWindow::CurvatureComb);
    // Vorschau und Wahlmodus gleich beim Öffnen, nicht erst im nächsten Bild.
    tab.state.comb_pick = Some(CombPick::default());
    tab.state.comb_preview = Some(d.preview());
    tab.comb_dialog = Some(d);
}

/// Befehl „Krümmungskammanalyse“ (Menü Prüfen): das Fenster, mit den gewählten Kanten vorbelegt;
/// ein schon offenes Fenster bleibt, wie es ist.
pub fn open(ws: &mut Workspace) {
    if ws.active_tab().comb_dialog.is_some() {
        return;
    }
    open_with(ws, |tab| {
        let s = &tab.state;
        let mut edges = Vec::new();
        for p in s.selection.items() {
            if let Pick::Edge(e) = *p
                && !s.is_mesh(e.body)
                && let Some(b) = s.bodies.get(e.body)
                && let Ok(r) = EdgeRef::from_edge(&b.solid, e.edge, &s.kernel.tolerance)
                && !edges.contains(&r)
                && edges.len() < MAX_ANALYSIS_EDGES
            {
                edges.push(r);
            }
        }
        Some(CombDialog::new(edges))
    });
}

/// Bearbeiten der Krümmungskammanalyse `id`: das Fenster mit ihren gespeicherten Eingaben. Eine
/// unbekannte Kennung oder eine andere Art öffnet nichts.
pub fn open_edit(ws: &mut Workspace, id: u32) {
    open_with(ws, |tab| {
        let def = tab.state.document.analysis(id)?.curvature_comb()?.clone();
        Some(CombDialog::edit(id, def))
    });
}

/// Schließt das Fenster des Tabs (ohne Wirkung auf das Dokument); Wahlmodus und Vorschau gehen
/// mit.
pub fn close(tab: &mut DocTab) {
    tab.comb_dialog = None;
    tab.state.comb_preview = None;
    if tab.state.comb_pick.take().is_some() {
        // Die Hervorhebung unter dem Zeiger war die des Wahlmodus.
        tab.state.set_hover(None);
    }
}

/// Zeigt das Fenster des aktiven Tabs, setzt Wünsche aus dem Browser um und schreibt die
/// Vorschau des Bilds.
pub fn show_in_ws(ctx: &egui::Context, ws: &mut Workspace) {
    if let Some(id) = ws.active_tab_mut().state.comb_edit_request.take() {
        open_edit(ws, id);
    }
    let tab = ws.active_tab_mut();
    let Some(mut dialog) = tab.comb_dialog.take() else {
        close(tab);
        return;
    };
    // Ein anderes Fenster oder ein anderer Wahlmodus beendet den Befehl (wie Zebra).
    if inspect_windows::interrupted(tab, InspectWindow::CurvatureComb) {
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
                .and_then(|a| a.curvature_comb())
                .is_some()
        },
    );
    // Klicks aus der Ansicht.
    let clicks = tab
        .state
        .comb_pick
        .as_mut()
        .map(|p| std::mem::take(&mut p.clicked))
        .unwrap_or_default();
    for (body, edge) in clicks {
        // Die Kanten der Liste sind schon aufgelöst; ein Klick löst nur Neues auf.
        refresh_spots(&mut tab.state, &dialog.def);
        if let Err(text) = dialog.click(&tab.state, body, edge) {
            tab.state.message = Some(text);
        }
    }
    take_window(&mut tab.state, &mut dialog);
    tab.state.comb_pick.get_or_insert_with(CombPick::default);
    refresh_spots(&mut tab.state, &dialog.def);
    match dialog.show(ctx) {
        None => {
            // Kopiert wird nur, was sich geändert hat (das Fenster läuft je Bild).
            if !tab
                .state
                .comb_preview
                .as_ref()
                .is_some_and(|p| dialog.is_preview(p))
            {
                tab.state.comb_preview = Some(dialog.preview());
            }
            tab.comb_dialog = Some(dialog);
        }
        Some(ok) => {
            close(tab);
            if ok && dialog.can_apply() {
                dialog.apply(&mut tab.state);
            }
        }
    }
}
