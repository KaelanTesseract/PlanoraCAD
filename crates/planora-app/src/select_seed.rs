//! „Anfangsknoten und Umgrenzung“ (TP 8 E3, Spec §7): Von der Ausgangsfläche aus werden die
//! Flächen eines Körpers über gemeinsame Kanten gefüllt, bis die Umgrenzung erreicht ist: Eine
//! Umgrenzungskante wird nicht überschritten, eine Umgrenzungsfläche nicht betreten. Die
//! Ausgangsfläche ist immer dabei. „Aktualisieren“ zeigt das Ergebnis als Vorschau-Auswahl; OK
//! legt daraus einen Auswahlsatz an (ein Rückgängig-Schritt, über den Weg von „Auswahlsatz
//! erstellen“); Abbrechen hinterlässt nichts und stellt die alte Auswahl her.
//!
//! Lebenszyklus, Wiederherstellen und Sperren kommen aus [`crate::select_tools`]
//! ([`SelectWindow`], [`Saved`], [`begin`]); die Felder arbeiten wie die Wahlfelder der
//! Prüffenster (Überschrift wählt das aktive Feld, Klick in die Ansicht nimmt auf oder heraus,
//! [`AppState::seed_pick`]). „Umgrenzung“ ist ein Mehrfachfeld im Feld-System der Ansicht
//! ([`crate::window_target`], `FieldKind::FacesAndEdges`): Fenster, Freihand und Malen füllen es;
//! „Ausgangsfläche“ ist ein Einzelfeld (nur Klick). Bezüge sind Flächen- und Kantennummern; ändert
//! sich ein Körper bei offenem Fenster (anderer [`Body::stamp`] oder andere Quelle am Index),
//! fallen seine Bezüge weg ([`SeedDialog::drop_stale`]); Rückgängig schließt das Fenster ohnehin
//! (`DocTab::close_dialogs`). Die Nachbarschaft der Flächen kommt aus den Schleifen des exakten
//! Körpers ([`planora_kernel::Solid`]).
//!
//! Im Bau festgelegt (nicht gemessen, Prüfpunkt Handtest; Gründe in `offene-punkte.md`):
//! Vorgewählte Flächen und Kanten werden Umgrenzung, die Auswahl wird beim Öffnen frei; das Feld
//! „Umgrenzung“ ist zuerst aktiv; ein neuer Klick im Feld „Ausgangsfläche“ ersetzt die Fläche,
//! derselbe Klick leert es; eine Änderung eines Felds rechnet nicht neu, die Vorschau bleibt bis
//! „Aktualisieren“; OK rechnet selbst (auch ohne „Aktualisieren“). Umgrenzungen aus einem anderen
//! Körper als die Ausgangsfläche zählen nicht. Eine Kante mit mehr als zwei Flächen (nicht
//! mannigfaltig) verbindet alle ihre Flächen.

use crate::dialog::{Dialog, DialogSize};
use crate::keymap::Action;
use crate::select_tools::{Saved, SelectWindow, begin};
use crate::selection::SelectMode;
use crate::state::{AppState, Body, PickFilter};
use crate::theme;
use crate::workspace::{DocTab, Workspace};
use egui::{Rect, Shape, Stroke};
use planora_feature::BodyRef;
use planora_feature::SelectionSetId;
use planora_i18n::tr;
use planora_kernel::{Edge, Face, Id, Solid};
use planora_render::{EdgeRef, FaceRef, Pick};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// Platz des Fensters ([`crate::detach::DIALOG_KEYS`]).
pub const DOCK_KEY: &str = "select_seed_boundary";

// ---- Füllen -----------------------------------------------------------------------------------

/// Die Flächen von `solid`, die von `seed` über gemeinsame Kanten erreichbar sind, ohne eine
/// Kante aus `boundary_edges` zu überschreiten oder eine Fläche aus `boundary_faces` zu betreten;
/// aufsteigend. Die Ausgangsfläche ist immer dabei, auch wenn sie selbst Umgrenzung ist. Gibt es
/// sie im Körper nicht, ist das Ergebnis leer. Eine Kante mit mehr als zwei Flächen verbindet alle.
pub fn flood_faces(
    solid: &Solid,
    seed: Id<Face>,
    boundary_edges: &[Id<Edge>],
    boundary_faces: &[Id<Face>],
) -> Vec<Id<Face>> {
    // Je Kante die Flächen, die sie benutzen (eine Naht zählt ihre Fläche einmal).
    let mut faces_of: HashMap<Id<Edge>, Vec<Id<Face>>> = HashMap::new();
    let mut edges_of: HashMap<Id<Face>, Vec<Id<Edge>>> = HashMap::new();
    for (fid, f) in solid.faces.iter() {
        let edges = edges_of.entry(fid).or_default();
        for he in std::iter::once(&f.outer)
            .chain(f.inner.iter())
            .flat_map(|l| l.half_edges.iter())
        {
            edges.push(he.edge);
            let users = faces_of.entry(he.edge).or_default();
            if !users.contains(&fid) {
                users.push(fid);
            }
        }
    }
    if !edges_of.contains_key(&seed) {
        return Vec::new();
    }
    let stop_edges: HashSet<Id<Edge>> = boundary_edges.iter().copied().collect();
    let stop_faces: HashSet<Id<Face>> = boundary_faces.iter().copied().collect();
    let mut reached: HashSet<Id<Face>> = HashSet::from([seed]);
    let mut todo = vec![seed];
    while let Some(f) = todo.pop() {
        for e in edges_of.get(&f).into_iter().flatten() {
            if stop_edges.contains(e) {
                continue;
            }
            for &g in faces_of.get(e).into_iter().flatten() {
                if !stop_faces.contains(&g) && reached.insert(g) {
                    todo.push(g);
                }
            }
        }
    }
    let mut out: Vec<Id<Face>> = reached.into_iter().collect();
    out.sort();
    out
}

/// [`flood_faces`] mit den Bezügen der Auswahl: Umgrenzungsflächen und -kanten aus einem anderen
/// Körper als `seed` zählen nicht; das Ergebnis trägt den Körper der Ausgangsfläche.
pub fn flood(
    body: &Body,
    seed: FaceRef,
    boundary_edges: &[EdgeRef],
    boundary_faces: &[FaceRef],
) -> Vec<FaceRef> {
    let edges: Vec<Id<Edge>> = boundary_edges
        .iter()
        .filter(|e| e.body == seed.body)
        .map(|e| e.edge)
        .collect();
    let faces: Vec<Id<Face>> = boundary_faces
        .iter()
        .filter(|f| f.body == seed.body)
        .map(|f| f.face)
        .collect();
    flood_faces(&body.solid, seed.face, &edges, &faces)
        .into_iter()
        .map(|face| FaceRef {
            body: seed.body,
            face,
        })
        .collect()
}

// ---- Wahlmodus in der Ansicht -----------------------------------------------------------------

/// Feld des Fensters, das den nächsten Klick bekommt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SeedField {
    /// „Umgrenzung“: Flächen und Kanten, mehrere.
    Boundary,
    /// „Ausgangsfläche“: eine Fläche.
    Seed,
}

/// Zustand des offenen Fensters, den die Ansicht sieht: das aktive Feld, Klicks und das Ergebnis
/// eines Fensters der Ansicht (Fenster, Freihand, Malen; [`crate::window_target`]), die das
/// Fenster noch nicht abgeholt hat, und der Inhalt der Felder (das Fenster setzt ihn je Bild) für
/// die Umrisse.
#[derive(Clone, Debug, PartialEq)]
pub struct SeedPick {
    pub field: SeedField,
    pub clicked: Vec<Pick>,
    /// Treffer eines Fensters für „Umgrenzung“ mit seinem Modus.
    pub window: Option<(Vec<Pick>, SelectMode)>,
    pub boundary: Vec<Pick>,
    pub seed: Option<FaceRef>,
}

impl SeedPick {
    fn new(field: SeedField) -> SeedPick {
        SeedPick {
            field,
            clicked: Vec::new(),
            window: None,
            boundary: Vec::new(),
            seed: None,
        }
    }
}

/// Was ein Klick für das Feld `field` treffen kann: Umgrenzung Flächen und Kanten, die
/// Ausgangsfläche nur Flächen.
pub fn filter_for(field: SeedField) -> PickFilter {
    PickFilter {
        edges: field == SeedField::Boundary,
        ..PickFilter::GEOMETRY
    }
}

/// Eingabe der Ansicht, solange das Fenster offen ist: Fläche bzw. Kante unter dem Zeiger wird
/// Hover, ein Klick geht an das aktive Feld (statt zu wählen).
pub fn pick_input(response: &egui::Response, rect: Rect, state: &mut AppState) {
    let Some(field) = state.seed_pick.as_ref().map(|p| p.field) else {
        return;
    };
    let mut hover = None;
    if let Some(p) = response.hover_pos() {
        let cursor = glam::Vec2::new(p.x - rect.left(), p.y - rect.top());
        let viewport = glam::Vec2::new(rect.width(), rect.height());
        hover = state
            .pick_with(cursor, viewport, filter_for(field))
            .filter(|h| matches!(h, Pick::Face(_) | Pick::Edge(_)));
    }
    state.set_hover(hover);
    if response.clicked()
        && let (Some(h), Some(p)) = (hover, state.seed_pick.as_mut())
    {
        p.clicked.push(h);
    }
}

/// Umrisse der Felder: Umgrenzung in der Akzentfarbe, Ausgangsfläche in der Farbe der
/// Messlinien.
pub fn pick_outlines(state: &AppState, pv: &crate::view_panes::PaneView) -> Vec<Shape> {
    let Some(pick) = state.seed_pick.as_ref() else {
        return Vec::new();
    };
    let shown = |b: usize| b < state.bodies.len() && !state.is_body_hidden(b);
    let target = |p: &Pick| match *p {
        Pick::Face(f) if shown(f.body) => Some(crate::measure_target::MeasureTarget::Face(f)),
        Pick::Edge(e) if shown(e.body) => Some(crate::measure_target::MeasureTarget::Edge(e)),
        _ => None,
    };
    let boundary = Stroke::new(2.0, theme::accent(state.dark));
    let seed = Stroke::new(2.5, theme::measure_line(state.dark));
    let mut out = Vec::new();
    for t in pick.boundary.iter().filter_map(target) {
        out.extend(crate::material_dialog::target_outline(
            state, pv, &t, boundary,
        ));
    }
    if let Some(t) = pick.seed.map(Pick::Face).as_ref().and_then(target) {
        out.extend(crate::material_dialog::target_outline(state, pv, &t, seed));
    }
    out
}

/// Nimmt den Wahlmodus aus der Ansicht (Fenster zu).
pub fn clear_view(state: &mut AppState) {
    if state.seed_pick.take().is_some() {
        state.set_hover(None);
    }
}

// ---- Fenster ----------------------------------------------------------------------------------

/// Ein Körper, wie ihn die Bezüge der Felder meinen.
#[derive(Clone, Debug)]
struct Known {
    index: usize,
    source: BodyRef,
    stamp: u64,
    solid: Arc<Solid>,
}

impl PartialEq for Known {
    fn eq(&self, other: &Self) -> bool {
        (self.index, self.source, self.stamp) == (other.index, other.source, other.stamp)
            && self.solid.same_ids(&other.solid)
    }
}

/// Der jetzige Stand des Körpers `j`, wenn es ihn gibt.
fn known(state: &AppState, j: usize) -> Option<Known> {
    state.bodies.get(j).map(|b| Known {
        index: j,
        source: b.source,
        stamp: b.stamp,
        solid: Arc::clone(&b.solid),
    })
}

/// Befehlsfenster „Anfangsknoten und Umgrenzung“.
#[derive(Clone, Debug, PartialEq)]
pub struct SeedDialog {
    /// „Umgrenzung“: Flächen und Kanten in der Reihenfolge der Klicks.
    pub boundary: Vec<Pick>,
    /// „Ausgangsfläche“.
    pub seed: Option<FaceRef>,
    /// Das aktive Feld.
    pub field: SeedField,
    /// Stand der Körper, an dem die Bezüge der Felder gelten: Index, Quelle und
    /// [`Body::stamp`] und Kennungen.
    known: Vec<Known>,
    saved: Saved,
    /// Schon als laufender Befehl gemeldet (ab dann beendet es ein anderer Befehl).
    registered: bool,
}

/// Körper eines Feldeintrags.
fn body_of(p: &Pick) -> Option<usize> {
    match p {
        Pick::Face(f) => Some(f.body),
        Pick::Edge(e) => Some(e.body),
        _ => None,
    }
}

/// Taugt `p` für das Feld „Umgrenzung“ (Fläche oder Kante eines wählbaren Körpers)?
fn boundary_item(state: &AppState, p: &Pick) -> bool {
    match p {
        Pick::Face(f) => state.is_body_pickable(f.body),
        Pick::Edge(e) => state.is_body_pickable(e.body),
        _ => false,
    }
}

impl SeedDialog {
    /// Öffnet mit leerer Ausgangsfläche und aktivem Feld „Umgrenzung“. Vorgewählte Flächen und
    /// Kanten werden Umgrenzung; die Auswahl wird gemerkt und geleert (Platz für die Vorschau).
    pub fn open(state: &mut AppState) -> SeedDialog {
        let boundary: Vec<Pick> = state
            .selection
            .items()
            .iter()
            .copied()
            .filter(|p| boundary_item(state, p))
            .collect();
        let mut d = SeedDialog {
            boundary: Vec::new(),
            seed: None,
            field: SeedField::Boundary,
            known: Vec::new(),
            saved: Saved::capture(state),
            registered: false,
        };
        for p in &boundary {
            d.note_body(state, p);
        }
        d.boundary = boundary;
        state.apply_selection(&[], SelectMode::Replace);
        state.seed_pick = Some(SeedPick::new(d.field));
        d.publish(state);
        d
    }

    /// Gilt der Stand des Körpers `j`, an dem die Bezüge auf ihn genommen wurden, noch?
    fn is_current(&self, state: &AppState, j: usize) -> bool {
        known(state, j).is_some_and(|now| self.known.contains(&now))
    }

    /// Merkt den Stand des Körpers eines neuen Eintrags (nach [`SeedDialog::drop_stale`]).
    fn note_body(&mut self, state: &AppState, p: &Pick) {
        let Some(j) = body_of(p) else {
            return;
        };
        if !self.known.iter().any(|k| k.index == j) {
            self.known.extend(known(state, j));
        }
    }

    /// Verwirft Bezüge auf Körper, die sich seit dem Wählen geändert haben (Neuberechnung mit
    /// anderer Nummerierung, gelöscht, verschoben in `bodies`): Ihre Flächen- und Kantennummern
    /// zeigten sonst auf andere Elemente. `true`, wenn etwas wegfiel.
    pub fn drop_stale(&mut self, state: &mut AppState) -> bool {
        let before = (self.boundary.len(), self.seed);
        let stale: Vec<usize> = self
            .known
            .iter()
            .map(|k| k.index)
            .filter(|j| !self.is_current(state, *j))
            .collect();
        if stale.is_empty() {
            return false;
        }
        self.known.retain(|k| !stale.contains(&k.index));
        self.boundary
            .retain(|p| body_of(p).is_some_and(|j| !stale.contains(&j)));
        if self.seed.is_some_and(|f| stale.contains(&f.body)) {
            self.seed = None;
        }
        self.publish(state);
        before != (self.boundary.len(), self.seed)
    }

    /// Macht `field` zum aktiven Feld.
    pub fn set_field(&mut self, state: &mut AppState, field: SeedField) {
        self.field = field;
        self.publish(state);
    }

    /// Ein Klick (Ansicht) für das aktive Feld: „Umgrenzung“ nimmt eine Fläche oder Kante auf
    /// oder heraus, „Ausgangsfläche“ setzt eine Fläche (dieselbe noch einmal leert das Feld).
    /// Anderes zählt nicht. Rechnet nicht neu.
    pub fn click(&mut self, state: &mut AppState, pick: Pick) {
        self.drop_stale(state);
        self.note_body(state, &pick);
        match self.field {
            SeedField::Boundary => {
                if !boundary_item(state, &pick) {
                    return;
                }
                match self.boundary.iter().position(|p| *p == pick) {
                    Some(i) => {
                        self.boundary.remove(i);
                    }
                    None => self.boundary.push(pick),
                }
            }
            SeedField::Seed => {
                let Pick::Face(f) = pick else {
                    return;
                };
                if !state.is_body_pickable(f.body) {
                    return;
                }
                self.seed = if self.seed == Some(f) { None } else { Some(f) };
            }
        }
        self.publish(state);
    }

    /// Leert das Feld `field`.
    pub fn clear(&mut self, state: &mut AppState, field: SeedField) {
        match field {
            SeedField::Boundary => self.boundary.clear(),
            SeedField::Seed => self.seed = None,
        }
        self.publish(state);
    }

    /// Geht OK? Nur mit Ausgangsfläche.
    pub fn can_apply(&self) -> bool {
        self.seed.is_some()
    }

    /// Das Ergebnis der Felder jetzt: die gefüllten Flächen; ohne Ausgangsfläche (oder wenn es
    /// ihren Körper nicht mehr gibt) nichts.
    pub fn result(&self, state: &AppState) -> Vec<Pick> {
        let Some(seed) = self.seed.filter(|f| self.is_current(state, f.body)) else {
            return Vec::new();
        };
        let Some(body) = state.bodies.get(seed.body) else {
            return Vec::new();
        };
        let edges: Vec<EdgeRef> = self
            .boundary
            .iter()
            .filter_map(|p| match p {
                Pick::Edge(e) => Some(*e),
                _ => None,
            })
            .collect();
        let faces: Vec<FaceRef> = self
            .boundary
            .iter()
            .filter_map(|p| match p {
                Pick::Face(f) => Some(*f),
                _ => None,
            })
            .collect();
        flood(body, seed, &edges, &faces)
            .into_iter()
            .map(Pick::Face)
            .collect()
    }

    /// „Aktualisieren“: rechnet das Ergebnis und zeigt es als Vorschau-Auswahl (kein Schritt).
    pub fn update(&mut self, state: &mut AppState) {
        self.drop_stale(state);
        let picks = self.result(state);
        state.apply_selection(&picks, SelectMode::Replace);
    }

    /// OK: rechnet das Ergebnis, wählt es und legt daraus einen Auswahlsatz an (Name und Weg wie
    /// „Auswahlsatz erstellen“, ein Rückgängig-Schritt). Ohne Ausgangsfläche nichts; Bezüge auf
    /// geänderte Körper fallen vorher weg ([`SeedDialog::drop_stale`]).
    pub fn apply(&mut self, state: &mut AppState) -> Result<SelectionSetId, String> {
        self.drop_stale(state);
        if !self.can_apply() {
            return Err(String::new());
        }
        let picks = self.result(state);
        state.create_selection_set_of(&picks)
    }

    /// Abbrechen: Wahlmodus weg, alte Auswahl zurück; kein Satz, kein Schritt.
    pub fn cancel(self, state: &mut AppState) {
        clear_view(state);
        self.saved.restore(state);
    }

    /// Überträgt Feld und Inhalt in den Wahlmodus der Ansicht.
    fn publish(&self, state: &mut AppState) {
        if let Some(p) = state.seed_pick.as_mut() {
            p.field = self.field;
            p.boundary.clone_from(&self.boundary);
            p.seed = self.seed;
        }
    }

    /// Holt Klicks und Fenster der Ansicht ab. Ein Fenster gilt nur für „Umgrenzung“
    /// ([`crate::window_target`]): Ersetzen leert das Feld vorher, Umschalt nimmt dazu, Strg
    /// schaltet um ([`crate::window_target::apply_mode`]).
    fn take_clicks(&mut self, state: &mut AppState) {
        let (clicks, window) = state
            .seed_pick
            .as_mut()
            .map(|p| (std::mem::take(&mut p.clicked), p.window.take()))
            .unwrap_or_default();
        for c in clicks {
            self.click(state, c);
        }
        if let Some((found, mode)) = window
            && self.field == SeedField::Boundary
        {
            self.drop_stale(state);
            let found: Vec<Pick> = found
                .into_iter()
                .filter(|p| boundary_item(state, p))
                .collect();
            for p in &found {
                self.note_body(state, p);
            }
            crate::window_target::apply_mode(&mut self.boundary, &found, mode);
            self.publish(state);
        }
    }

    /// Zeigt das Fenster; `Some(true)` bei OK (Satz angelegt), `Some(false)` bei Abbrechen,
    /// sonst `None`.
    fn show(&mut self, ctx: &egui::Context, state: &mut AppState) -> Option<bool> {
        if state.seed_pick.is_none() {
            // Etwa nach dem Ablösen eines anderen Wahlmodus: wieder anmelden.
            state.seed_pick = Some(SeedPick::new(self.field));
        }
        // Hat sich ein Körper bei offenem Fenster geändert, fallen seine Bezüge weg.
        self.drop_stale(state);
        self.take_clicks(state);
        self.publish(state);
        let mut field = self.field;
        let (mut ok, mut cancel, mut esc, mut update) = (false, false, false, false);
        let mut clear = None;
        let mut open = true;
        let popup_open = egui::Popup::is_any_open(ctx);
        let can_apply = self.can_apply();
        let boundary_count = self.boundary.len();
        let has_seed = self.seed.is_some();
        Dialog::new(tr!("action-select-seed-boundary"), DialogSize::Normal)
            .dock_key(DOCK_KEY)
            .id(egui::Id::unique("planora_select_seed_boundary_dialog"))
            .open(&mut open)
            .show_with_footer(
                ctx,
                |ui| {
                    // 1. Umgrenzung (Feld wählen: Klick auf die Überschrift).
                    field_heading(
                        ui,
                        &mut field,
                        SeedField::Boundary,
                        tr!("select-seed-boundary"),
                    );
                    field_row(
                        ui,
                        (boundary_count > 0).then(|| tr!("select-seed-count", n = boundary_count)),
                        tr!("select-seed-pick-boundary"),
                        || clear = Some(SeedField::Boundary),
                    );
                    // 2. Ausgangsfläche.
                    ui.add_space(theme::SPACE_1);
                    field_heading(ui, &mut field, SeedField::Seed, tr!("select-seed-seed"));
                    field_row(
                        ui,
                        has_seed.then(|| tr!("select-seed-count", n = 1)),
                        tr!("select-seed-pick-seed"),
                        || clear = Some(SeedField::Seed),
                    );
                    // 3. Aktualisieren.
                    ui.add_space(theme::SPACE_1);
                    if ui
                        .add_enabled(can_apply, egui::Button::new(tr!("select-seed-update")))
                        .clicked()
                    {
                        update = true;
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
        if field != self.field {
            self.set_field(state, field);
        }
        if let Some(f) = clear {
            self.clear(state, f);
        }
        if update {
            self.update(state);
        }
        if ok && self.can_apply() {
            // Scheitert das Anlegen (Meldung in der Statuszeile), bleibt das Fenster offen.
            return self.apply(state).is_ok().then_some(true);
        }
        if cancel || esc || !open {
            Some(false)
        } else {
            None
        }
    }
}

/// Überschrift eines Wahlfelds: ein Klick darauf macht `this` zum aktiven Feld (wie die Felder
/// der Prüffenster, [`crate::pull_dialog`]).
fn field_heading(ui: &mut egui::Ui, field: &mut SeedField, this: SeedField, title: String) {
    let head = egui::RichText::new(title).strong();
    if ui.selectable_label(*field == this, head).clicked() {
        *field = this;
    }
}

/// Inhalt eines Wahlfelds: leer der Hinweis `hint`, sonst die Anzahl mit „Leeren“.
fn field_row(ui: &mut egui::Ui, count: Option<String>, hint: String, on_clear: impl FnOnce()) {
    match count {
        None => {
            ui.weak(hint);
        }
        Some(text) => {
            ui.horizontal(|ui| {
                ui.label(theme::value(text));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.small_button(tr!("select-boundary-clear")).clicked() {
                        on_clear();
                    }
                });
            });
        }
    }
}

impl SelectWindow for SeedDialog {
    const KEY: &'static str = DOCK_KEY;
    fn slot(tab: &mut DocTab) -> &mut Option<Self> {
        &mut tab.select_seed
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

/// Befehl „Anfangsknoten und Umgrenzung“: öffnet das Fenster (vorgewählte Flächen und Kanten
/// werden Umgrenzung). In alten Versionen gesperrt wie „Auswahlsatz erstellen“
/// ([`crate::command_catalog::availability`]).
pub fn open(ws: &mut Workspace) {
    if let Some(tab) = begin::<SeedDialog>(ws, Action::SelectSeedBoundary) {
        let d = SeedDialog::open(&mut tab.state);
        tab.select_seed = Some(d);
    }
}
