//! Befehl „Schwerpunkt“ (Prüfen → Schwerpunkt …, Material 10b, Task 6, Spec §9): eine Analyse
//! legt für einen oder mehrere Körper das Schwerpunktsymbol an (Kreis mit vier abwechselnd
//! gefüllten Vierteln, feste Größe 16 px, Theme-Farben, immer vorn). Die Analysen stehen im
//! Dokument ([`planora_feature::Analysis`]) und im Ordner „Analyse“ des Browsers.
//!
//! Der Ort rechnet [`update`] je Bild aus den Ergebnissen des [`MassCache`] (Dichte 1) und dem
//! Material der Körper: Ändert sich ein Körper, rechnet der Hintergrund neu; ein Materialwechsel
//! verschiebt das Symbol sofort (assoziativ). Fällt ein Körper weg, zählt nur der Rest; fallen
//! alle weg, bleibt der Eintrag mit Warnsymbol („Keine Körper mehr vorhanden“).
//!
//! Ohne Material (Erscheinungsbild, Spec §6): Haben alle Körper keines, steht das Symbol im
//! geometrischen Mittelpunkt (gleiche Dichte), ohne Masse; gemischt gibt es kein Symbol, der
//! Eintrag zeigt das Warnsymbol mit „Material fehlt bei: <Namen>“.
//!
//! Das Befehlsfenster hat ein Feld „Körper“: Solange es offen ist, nehmen Klicks auf Körper in
//! Ansicht und Browser den Körper in das Feld auf oder heraus ([`ComPick`]), statt zu wählen. Die
//! Vorauswahl kommt aus der Körperauswahl.

use crate::dialog::{Dialog, DialogSize};
use crate::mass_cache::{MassCache, MassFailure, MassState, body_index};
use crate::state::AppState;
use crate::theme;
use crate::view_panes::PaneView;
use crate::workspace::{DocTab, Workspace};
use egui::{Pos2, Rect, Shape, Stroke};
use planora_drawing::BodyKey;
use planora_i18n::tr;
use planora_math::DVec3;
use planora_measure::BodyMass;

/// Radius des Symbols in Punkten (Durchmesser 16 px, unabhängig vom Zoom).
pub const GLYPH_RADIUS: f32 = 8.0;
/// Trefferradius für Klick und Tooltip (etwas größer als das Symbol).
const HIT_RADIUS: f32 = GLYPH_RADIUS + 3.0;

/// Stand der Rechnung einer Analyse.
#[derive(Clone, Debug, PartialEq)]
pub enum ComStatus {
    /// Ort und Masse stehen fest.
    Ready,
    /// Eine Rechnung läuft; `point` zeigt bis dahin den letzten Ort (falls es einen gab).
    Pending,
    /// Kein Körper der Analyse existiert mehr (Warnsymbol, kein Symbol im Modell).
    NoBodies,
    /// Kein Wert („–“): Ein Körper hat keine Masseneigenschaften (Grund als Schlüssel).
    Unavailable(MassFailure),
    /// Kein Wert („–“): Ein Netz-Körper ist nicht geschlossen.
    MeshOpen,
    /// Kein Wert („–“): Nur ein Teil der Körper hat ein Material; die Namen der übrigen.
    MaterialMissing(Vec<String>),
}

impl ComStatus {
    /// Grund ohne Wert in der aktuellen Sprache (erst beim Zeichnen übersetzt, damit ein
    /// Sprachwechsel sofort wirkt); `None` bei einem Wert, beim Rechnen und ohne Körper.
    pub fn reason(&self) -> Option<String> {
        match self {
            ComStatus::Unavailable(f) => Some(f.text()),
            ComStatus::MeshOpen => Some(tr!("properties-mesh-open")),
            ComStatus::MaterialMissing(names) => {
                Some(tr!("properties-material-missing", names = names.join(", ")))
            }
            ComStatus::Ready | ComStatus::Pending | ComStatus::NoBodies => None,
        }
    }

    /// Kein Wert mit Grund ([`ComStatus::reason`])?
    pub fn is_unavailable(&self) -> bool {
        matches!(
            self,
            ComStatus::Unavailable(_) | ComStatus::MeshOpen | ComStatus::MaterialMissing(_)
        )
    }
}

/// Ergebnis einer Analyse für die Anzeige.
#[derive(Clone, Debug, PartialEq)]
pub struct ComView {
    pub status: ComStatus,
    /// Gemeinsamer Schwerpunkt in Weltkoordinaten (mm); bei `Pending` der letzte bekannte.
    pub point: Option<DVec3>,
    /// Gesamtmasse in kg; `None` ohne Material (geometrischer Mittelpunkt).
    pub mass_kg: Option<f64>,
    /// Mindestens ein Körper kam aus dem Netz („≈“).
    pub approx: bool,
}

/// Klicks auf Körper für das Feld „Körper“ des offenen Befehlsfensters.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ComPick {
    /// Angeklickte Körper (Indizes in `bodies`), noch nicht vom Fenster abgeholt.
    pub clicked: Vec<usize>,
    /// Körper unter dem Zeiger (Hervorhebung).
    pub hover: Option<usize>,
    /// Die Körper im Feld (das Fenster setzt sie je Bild): Umrisse in der Ansicht.
    pub chosen: Vec<usize>,
    /// Ergebnis eines Fensters in der Ansicht (Körperindizes) mit seinem Modus, noch nicht vom
    /// Fenster des Dialogs abgeholt ([`crate::window_target`]).
    pub window: Option<(Vec<usize>, crate::selection::SelectMode)>,
}

/// Befehlsfenster „Schwerpunkt“ eines Tabs.
#[derive(Debug, Clone, PartialEq)]
pub struct CenterOfMassDialog {
    /// Die gewählten Körper (Feld „Körper“).
    pub bodies: Vec<BodyKey>,
    /// Die bearbeitete Analyse; `None`: eine neue entsteht.
    pub editing: Option<u32>,
}

// ---- Rechnung ---------------------------------------------------------------------------------

/// Rechnet das Ergebnis für die Körper `bodies` (Material je Körper aus dem Dokument).
fn evaluate(
    state: &AppState,
    cache: &mut MassCache,
    bodies: &[BodyKey],
    old: Option<&ComView>,
) -> ComView {
    let acc = cache.accuracy;
    let present: Vec<BodyKey> = bodies
        .iter()
        .copied()
        .filter(|&k| body_index(state, k).is_some())
        .collect();
    let last = old.and_then(|o| o.point);
    if present.is_empty() {
        return ComView {
            status: ComStatus::NoBodies,
            point: None,
            mass_kg: None,
            approx: false,
        };
    }
    let states: Vec<MassState> = present.iter().map(|&k| cache.get(state, k, acc)).collect();
    if states.iter().any(MassState::is_pending) {
        return ComView {
            status: ComStatus::Pending,
            point: last,
            mass_kg: old.and_then(|o| o.mass_kg),
            approx: old.is_some_and(|o| o.approx),
        };
    }
    let unavailable = |status: ComStatus| ComView {
        status,
        point: None,
        mass_kg: None,
        approx: false,
    };
    let mut parts: Vec<(BodyMass, f64)> = Vec::new();
    let mut approx = false;
    // Körper ohne Material (Namen für die Warnung); sie zählen mit Dichte 1.
    let mut missing: Vec<String> = Vec::new();
    for (s, &k) in states.iter().zip(&present) {
        let density = match state.document.body_material(k) {
            Some(m) => m.density,
            None => {
                if let Some(i) = body_index(state, k) {
                    missing.push(state.bodies[i].name.clone());
                }
                1.0
            }
        };
        match s {
            MassState::Exact(b) => parts.push((*b, density)),
            MassState::Approx(b) => {
                approx = true;
                parts.push((*b, density));
            }
            MassState::Open { .. } => return unavailable(ComStatus::MeshOpen),
            MassState::Failed(why) => return unavailable(ComStatus::Unavailable(*why)),
            MassState::Pending => {}
        }
    }
    // Gemischt: kein Symbol, Warnung mit den Körpern ohne Material.
    let none = missing.len() == present.len();
    if !missing.is_empty() && !none {
        return unavailable(ComStatus::MaterialMissing(missing));
    }
    // Dichte kg/m³, Volumen mm³: die Gesamtmasse `raw` ist kg · 10⁹.
    let (mass, raw) = BodyMass::combine(&parts);
    if !mass.centroid.is_finite() {
        return unavailable(ComStatus::Unavailable(MassFailure::NotMeasurable));
    }
    ComView {
        status: ComStatus::Ready,
        point: Some(mass.centroid),
        // Ohne Material gleiche Dichte: geometrischer Mittelpunkt, keine Masse.
        mass_kg: (!none).then_some(raw * 1e-9),
        approx,
    }
}

/// Rechnet alle Analysen des Dokuments neu (je Bild; ohne Analysen nichts). Liefert `true`,
/// solange eine Rechnung läuft (die Oberfläche zeichnet dann bald neu).
pub fn update(state: &mut AppState) -> bool {
    let list: Vec<(u32, Vec<BodyKey>)> = state
        .document
        .materials()
        .analyses
        .iter()
        // Nur Schwerpunkte haben einen Ort (Querschnitt und Zebra ausdrücklich nicht).
        .filter(|a| a.is_center_of_mass())
        .map(|a| (a.id, a.bodies().to_vec()))
        .collect();
    // Eine Wahl, deren Analyse es nicht mehr gibt (Rückgängig, Löschen), entfällt, damit eine
    // neue Analyse mit derselben Kennung nicht sofort gewählt ist.
    state.forget_gone_analysis_selection();
    if list.is_empty() {
        if !state.com_view.is_empty() {
            state.com_view.clear();
            state.com_version += 1;
        }
        return false;
    }
    let mut cache = std::mem::take(&mut state.mass_cache);
    let mut changed = false;
    let mut busy = false;
    let mut next = std::collections::BTreeMap::new();
    for (id, bodies) in &list {
        let new = evaluate(state, &mut cache, bodies, state.com_view.get(id));
        busy |= new.status == ComStatus::Pending;
        if state.com_view.get(id) != Some(&new) {
            changed = true;
        }
        next.insert(*id, new);
    }
    state.mass_cache = cache;
    if state.com_view.len() != next.len() {
        changed = true;
    }
    if changed {
        state.com_view = next;
        state.com_version += 1;
    }
    busy
}

/// Ort des Schwerpunkts der Analyse `id` (mm), wenn es ihn gibt (auch während einer neuen
/// Rechnung: der letzte Ort).
pub fn point_of(state: &AppState, id: u32) -> Option<DVec3> {
    state
        .com_view
        .get(&id)
        .filter(|v| matches!(v.status, ComStatus::Ready | ComStatus::Pending))
        .and_then(|v| v.point)
}

/// Symbol des Befehls „Prüfen → Schwerpunkt“ (P1-14): eigene Zeichnung, nicht das Messen-Symbol.
pub fn menu_icon() -> crate::icons::IconSource {
    crate::icons::IconSource::Hand(crate::icons::HandIcon::CenterOfMass)
}

/// Sichtbare Symbole: Kennung und Ort.
fn visible_glyphs(state: &AppState) -> Vec<(u32, DVec3)> {
    state
        .document
        .materials()
        .analyses
        .iter()
        .filter(|a| a.visible)
        .filter_map(|a| point_of(state, a.id).map(|p| (a.id, p)))
        .collect()
}

// ---- Texte ------------------------------------------------------------------------------------

/// „x / y / z“ in der Längeneinheit der Anzeige.
pub fn coords_text(p: DVec3) -> String {
    format!(
        "{} / {} / {} {}",
        planora_i18n::fmt_len_num(p.x),
        planora_i18n::fmt_len_num(p.y),
        planora_i18n::fmt_len_num(p.z),
        planora_i18n::current_unit().symbol()
    )
}

/// Gesamtmasse mit Einheit („≈ “ bei Netzkörpern); „–“ ohne Material.
pub fn mass_text(v: &ComView) -> String {
    use crate::properties_dialog::{current_mass_units, dash, fmt3};
    let Some(kg) = v.mass_kg else {
        return dash();
    };
    let u = current_mass_units();
    let approx = if v.approx { "\u{2248} " } else { "" };
    format!("{approx}{} {}", fmt3(kg / u.mass_kg), u.mass)
}

/// Tooltip des Symbols: die Koordinaten.
pub fn tooltip_text(state: &AppState, id: u32) -> String {
    let name = analysis_name(state, id);
    match point_of(state, id) {
        Some(p) => format!("{name}: {}", coords_text(p)),
        None => name,
    }
}

/// Name der Analyse `id` (leer, wenn es sie nicht gibt).
pub fn analysis_name(state: &AppState, id: u32) -> String {
    state
        .document
        .materials()
        .analyses
        .iter()
        .find(|a| a.id == id)
        .map(|a| a.name.clone())
        .unwrap_or_default()
}

/// Hinweis zur Zeile im Browser: Warnung bei leerer Körperliste, sonst die Koordinaten.
pub fn row_hint(state: &AppState, id: u32) -> String {
    match state.com_view.get(&id) {
        Some(ComView {
            status: ComStatus::NoBodies,
            ..
        }) => tr!("analysis-no-bodies"),
        Some(ComView { status, .. }) if status.is_unavailable() => {
            status.reason().unwrap_or_default()
        }
        Some(ComView {
            status: ComStatus::Pending,
            ..
        }) => crate::properties_dialog::computing(),
        Some(v) => v
            .point
            .map(coords_text)
            .unwrap_or_else(crate::properties_dialog::dash),
        None => crate::properties_dialog::computing(),
    }
}

/// Hat die Analyse eine Warnung (keine Körper mehr oder kein Wert)?
pub fn has_warning(state: &AppState, id: u32) -> bool {
    matches!(
        state.com_view.get(&id).map(|v| &v.status),
        Some(s) if *s == ComStatus::NoBodies || s.is_unavailable()
    )
}

// ---- Symbol in der Ansicht --------------------------------------------------------------------

fn to_screen(pv: &PaneView, p: DVec3) -> Option<Pos2> {
    let rect = pv.rect;
    let vp = glam::Vec2::new(rect.width(), rect.height());
    let s = pv.camera.project(p.as_vec3(), vp)?;
    s.is_finite()
        .then(|| Pos2::new(rect.left() + s.x, rect.top() + s.y))
}

/// Das sichtbare Symbol unter dem Zeiger bei `cursor` (Ursprung oben links im Viewport).
pub fn glyph_at(state: &AppState, cursor: glam::Vec2, viewport: glam::Vec2) -> Option<u32> {
    visible_glyphs(state)
        .into_iter()
        .filter_map(|(id, p)| {
            let s = state.camera().project(p.as_vec3(), viewport)?;
            let d = s.distance(cursor);
            (s.is_finite() && d <= HIT_RADIUS).then_some((id, d))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(id, _)| id)
}

/// Wie [`glyph_at`] für eine Zeigerposition im Bildschirm.
pub fn glyph_under(state: &AppState, rect: Rect, p: Pos2) -> Option<u32> {
    glyph_at(
        state,
        glam::Vec2::new(p.x - rect.left(), p.y - rect.top()),
        glam::Vec2::new(rect.width(), rect.height()),
    )
}

/// Ein Viertel (`k` = 0 … 3) als Kreisausschnitt um `c`.
fn quarter(c: Pos2, r: f32, k: usize) -> Vec<Pos2> {
    const STEPS: usize = 12;
    let start = k as f32 * std::f32::consts::FRAC_PI_2;
    let mut pts = vec![c];
    for i in 0..=STEPS {
        let a = start + std::f32::consts::FRAC_PI_2 * i as f32 / STEPS as f32;
        pts.push(c + egui::vec2(a.cos(), a.sin()) * r);
    }
    pts
}

/// Das Symbol an `c`: Scheibe, zwei gegenüberliegende Viertel gefüllt, Rand.
fn glyph_at_point(c: Pos2, dark: bool, selected: bool) -> Vec<Shape> {
    let (ink, light) = theme::center_of_mass_colors(dark);
    let mut out = Vec::new();
    if selected {
        out.push(Shape::circle_stroke(
            c,
            GLYPH_RADIUS + 3.0,
            Stroke::new(2.0, theme::accent(dark)),
        ));
    }
    out.push(Shape::circle_filled(c, GLYPH_RADIUS, light));
    for k in [0, 2] {
        out.push(Shape::convex_polygon(
            quarter(c, GLYPH_RADIUS, k),
            ink,
            Stroke::NONE,
        ));
    }
    out.push(Shape::circle_stroke(c, GLYPH_RADIUS, Stroke::new(1.5, ink)));
    out
}

/// Alle sichtbaren Symbole im Bildrechteck `rect` (obenauf, ohne Tiefenprüfung).
pub fn glyph_shapes(state: &AppState, pv: &PaneView) -> Vec<Shape> {
    let rect = pv.rect;
    if rect.width() < 2.0 || rect.height() < 2.0 {
        return Vec::new();
    }
    let sel = state.selected_analysis_id();
    visible_glyphs(state)
        .into_iter()
        .filter_map(|(id, p)| {
            let c = to_screen(pv, p)?;
            Some(glyph_at_point(c, state.dark, sel == Some(id)))
        })
        .flatten()
        .collect()
}

/// Das Symbol als Zeilensymbol im Browser (gleiche Form, Größe der Zeile).
pub fn paint_row_glyph(p: &egui::Painter, rect: Rect, dark: bool) {
    let r = rect.width().min(rect.height()) * 0.42;
    let (ink, light) = theme::center_of_mass_colors(dark);
    let c = rect.center();
    p.circle_filled(c, r, light);
    for k in [0, 2] {
        p.add(Shape::convex_polygon(quarter(c, r, k), ink, Stroke::NONE));
    }
    p.circle_stroke(c, r, Stroke::new(1.2, ink));
}

// ---- Auswahl im Befehlsfenster ----------------------------------------------------------------

/// Eingabe der Ansicht, solange das Befehlsfenster offen ist: Der Körper unter dem Zeiger wird
/// Hover, ein Klick darauf nimmt ihn in das Feld auf oder heraus.
pub fn pick_input(response: &egui::Response, rect: Rect, state: &mut AppState) {
    let mut hover = None;
    let mut clicked = None;
    if let Some(p) = response.hover_pos() {
        let cursor = glam::Vec2::new(p.x - rect.left(), p.y - rect.top());
        let viewport = glam::Vec2::new(rect.width(), rect.height());
        hover = state
            .pick_with(cursor, viewport, crate::state::PickFilter::GEOMETRY)
            .and_then(crate::state::pick_body_of);
        if response.clicked() {
            clicked = hover;
        }
    }
    if let Some(pick) = state.com_pick.as_mut() {
        pick.hover = hover;
        if let Some(b) = clicked {
            pick.clicked.push(b);
        }
    }
}

/// Umrisse der Körper im Feld des Befehlsfensters.
pub fn pick_outlines(state: &AppState, pv: &PaneView) -> Vec<Shape> {
    let Some(pick) = &state.com_pick else {
        return Vec::new();
    };
    let stroke = Stroke::new(2.0, theme::accent(state.dark));
    pick.chosen
        .iter()
        .copied()
        .chain(pick.hover)
        .filter(|&b| b < state.bodies.len() && !state.is_body_hidden(b))
        .flat_map(|b| crate::material_dialog::body_outline(state, pv, b, stroke))
        .collect()
}

// ---- Fenster ----------------------------------------------------------------------------------

impl CenterOfMassDialog {
    /// Neues Fenster mit der Vorauswahl `bodies`.
    pub fn new(bodies: Vec<BodyKey>) -> CenterOfMassDialog {
        CenterOfMassDialog {
            bodies,
            editing: None,
        }
    }

    /// Fenster zum Bearbeiten der Analyse `id` mit ihrer gespeicherten Auswahl.
    pub fn edit(id: u32, bodies: Vec<BodyKey>) -> CenterOfMassDialog {
        CenterOfMassDialog {
            bodies,
            editing: Some(id),
        }
    }

    /// Nimmt den Körper `key` in die Auswahl auf oder heraus.
    pub fn toggle(&mut self, key: BodyKey) {
        match self.bodies.iter().position(|&b| b == key) {
            Some(i) => {
                self.bodies.remove(i);
            }
            None => self.bodies.push(key),
        }
    }

    /// Gibt es etwas zu bestätigen? Ohne Körper im Feld ist OK gesperrt.
    pub fn can_apply(&self) -> bool {
        !self.bodies.is_empty()
    }

    /// Übernimmt die Auswahl ins Dokument: legt die Analyse an oder ändert sie. Liefert die
    /// Kennung; `0`, wenn keine neue Analyse angelegt wurde (an der Grenze der Analysen mit
    /// Meldung).
    pub fn apply(&self, state: &mut AppState) -> u32 {
        match self.editing {
            Some(id) => {
                state.document.edit_center_of_mass(id, self.bodies.clone());
                id
            }
            None => {
                // Nur die Grenze der Analysen bekommt diesen Text; andere Gründe für 0 (zu viele
                // Körper, Zähler voll) bleiben ohne Meldung.
                let full =
                    state.document.materials().analyses.len() >= planora_feature::MAX_ANALYSES;
                let id = state.document.add_center_of_mass(self.bodies.clone());
                if id == 0 && full {
                    state.message = Some(tr!(
                        "analysis-limit-reached",
                        max = planora_feature::MAX_ANALYSES.to_string()
                    ));
                }
                id
            }
        }
    }

    /// Zeigt das Fenster; liefert `Some(true)` bei OK, `Some(false)` bei Abbrechen und `None`,
    /// solange es offen bleibt.
    fn show(&mut self, ctx: &egui::Context, state: &mut AppState) -> Option<bool> {
        let names: Vec<(BodyKey, String)> = self
            .bodies
            .iter()
            .map(|&k| {
                let name = body_index(state, k)
                    .map(|i| state.bodies[i].name.clone())
                    .unwrap_or_else(|| tr!("analysis-body-gone"));
                (k, name)
            })
            .collect();
        let mut remove = None;
        let (mut ok, mut cancel, mut esc) = (false, false, false);
        let mut open = true;
        let popup_open = egui::Popup::is_any_open(ctx);
        let can_apply = self.can_apply();
        let title = tr!("analysis-title");
        Dialog::new(title, DialogSize::Normal)
            .dock_key("center_of_mass")
            .id(egui::Id::unique("planora_center_of_mass_dialog"))
            .open(&mut open)
            .show_with_footer(
                ctx,
                |ui| {
                    ui.label(egui::RichText::new(tr!("analysis-bodies")).strong());
                    if names.is_empty() {
                        ui.weak(tr!("analysis-pick-bodies"));
                    }
                    for (k, name) in &names {
                        ui.horizontal(|ui| {
                            ui.label(name);
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui.small_button(tr!("analysis-remove")).clicked() {
                                        remove = Some(*k);
                                    }
                                },
                            );
                        });
                    }
                    if !popup_open && crate::dialog::escape_pressed(ui, true) {
                        esc = true;
                    }
                },
                |ui| {
                    // Eigene Zeile: sonst belegt die Rechts-nach-links-Anordnung die ganze freie Höhe,
                    // der Dialog stünde riesig da und der Inhalt darüber rollte in einem schmalen Streifen.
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
        if let Some(k) = remove {
            self.toggle(k);
        }
        if ok {
            Some(true)
        } else if cancel || esc || !open {
            Some(false)
        } else {
            None
        }
    }
}

// ---- Arbeitsbereich ---------------------------------------------------------------------------

/// Körper der Auswahl als Schlüssel.
fn selection_keys(tab: &DocTab) -> Vec<BodyKey> {
    tab.state
        .body_selection()
        .into_iter()
        .filter_map(|i| tab.state.bodies.get(i))
        .map(|b| tab.state.document.body_key(b.source))
        .collect()
}

/// Öffnet das Fenster mit der Körperauswahl als Vorauswahl. Andere Fenster und Wahlmodi
/// schließen (nur eines wählt in der Ansicht); in der Zeichnung ohne Wirkung.
fn open_with(ws: &mut Workspace, dialog: impl FnOnce(&DocTab) -> CenterOfMassDialog) {
    let tab = ws.active_tab_mut();
    // Alte Versionen ändern nichts; in der Zeichnung gibt es kein Modell.
    if tab.read_only
        || matches!(
            tab.state.drawing_ui.area,
            crate::drawing_state::WorkArea::Drawing(_)
        )
    {
        return;
    }
    crate::inspect_windows::close_others(tab, crate::inspect_windows::InspectWindow::CenterOfMass);
    let d = dialog(tab);
    tab.state.com_pick = Some(ComPick::default());
    tab.com_dialog = Some(d);
}

/// Befehl „Schwerpunkt“ (Menü Prüfen): das Fenster mit der gewählten Körpern vorbelegt; ein
/// schon offenes Fenster bleibt, wie es ist.
pub fn open(ws: &mut Workspace) {
    if ws.active_tab().com_dialog.is_some() {
        return;
    }
    open_with(ws, |tab| CenterOfMassDialog::new(selection_keys(tab)));
}

/// Bearbeiten der Analyse `id`: das Fenster mit ihrer gespeicherten Auswahl.
pub fn open_edit(ws: &mut Workspace, id: u32) {
    open_with(ws, |tab| {
        let bodies = tab
            .state
            .document
            .materials()
            .analyses
            .iter()
            .find(|a| a.id == id)
            .map(|a| a.bodies().to_vec())
            .unwrap_or_default();
        CenterOfMassDialog::edit(id, bodies)
    });
    if ws
        .active_tab()
        .state
        .document
        .materials()
        .analyses
        .iter()
        .all(|a| a.id != id)
    {
        ws.active_tab_mut().com_dialog = None;
        ws.active_tab_mut().state.com_pick = None;
    }
}

/// Schließt das Fenster des Tabs (ohne Wirkung auf das Dokument).
pub fn close(tab: &mut DocTab) {
    tab.com_dialog = None;
    tab.state.com_pick = None;
}

/// Zeigt das Fenster des aktiven Tabs und setzt Wünsche aus dem Browser um.
pub fn show_in_ws(ctx: &egui::Context, ws: &mut Workspace) {
    if let Some(id) = ws.active_tab_mut().state.com_edit_request.take() {
        open_edit(ws, id);
    }
    let tab = ws.active_tab_mut();
    let Some(mut dialog) = tab.com_dialog.take() else {
        tab.state.com_pick = None;
        return;
    };
    // Ein anderes Fenster oder ein anderer Wahlmodus beendet den Befehl (wie Messen).
    let s = &tab.state;
    let other = tab.dialog_open()
        || s.pending_pick.is_some()
        || s.profile_pick.is_some()
        || s.calibrate.is_some()
        || s.plane_pick.is_some()
        || s.edge_picking
        || s.measure_pick.is_some();
    if other {
        tab.state.com_pick = None;
        return;
    }
    // Klicks auf Körper aus Ansicht und Browser.
    let clicked = tab
        .state
        .com_pick
        .as_mut()
        .map(|p| std::mem::take(&mut p.clicked))
        .unwrap_or_default();
    for i in clicked {
        if let Some(b) = tab.state.bodies.get(i) {
            dialog.toggle(tab.state.document.body_key(b.source));
        }
    }
    // Ein Fenster in der Ansicht füllt das Feld (Ersetzen, Umschalt, Strg).
    let window = tab.state.com_pick.as_mut().and_then(|p| p.window.take());
    crate::window_target::take_body_window(&tab.state, window, &mut dialog.bodies);
    let chosen: Vec<usize> = dialog
        .bodies
        .iter()
        .filter_map(|&k| body_index(&tab.state, k))
        .collect();
    match tab.state.com_pick.as_mut() {
        Some(p) => p.chosen = chosen,
        None => {
            tab.state.com_pick = Some(ComPick {
                chosen,
                ..ComPick::default()
            })
        }
    }
    match dialog.show(ctx, &mut tab.state) {
        None => tab.com_dialog = Some(dialog),
        Some(ok) => {
            tab.state.com_pick = None;
            if ok && dialog.can_apply() {
                dialog.apply(&mut tab.state);
            }
        }
    }
}
