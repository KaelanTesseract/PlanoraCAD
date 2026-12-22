//! Auswahlsätze in der Oberfläche (TP 8, Spec §4, §5.6): aus der aktuellen Auswahl erstellen,
//! aktualisieren, umbenennen, löschen (je ein Rückgängig-Schritt) und wieder auswählen (kein
//! Schritt). Die Elemente sind stabile Bezüge ([`SetItem`]); ausgewählt wird, was sich nach der
//! letzten Neuberechnung auflösen lässt. Was nicht auflösbar ist, bleibt im Satz gespeichert und
//! ist nur eine Warnung („n Elemente nicht gefunden“).

use crate::selection::SelectMode;
use crate::state::{AppState, BodyKind};
use planora_feature::{
    EdgeRef, FaceRef, FeatureError, FeatureKind, SelectionSetId, SetItem, VertexRef, resolve_edge,
    resolve_face,
};
use planora_i18n::tr;
use planora_kernel::Solid;
use planora_render::Pick;

/// Stand, an dem die gemerkten Fehlzahlen gelten: Körperstand (`bodies_revision`, Rechenstand)
/// und Zahl der Dokumentänderungen (auch Änderungen an Sätzen, Rückgängig und Zurückrollen).
type MissingKey = (u64, u64);

/// Zahl der nicht gefundenen Elemente je Auswahlsatz am Stand [`MissingKey`]: Die Warnung der
/// Satzzeilen im Browser löst sonst in jedem Bild alle Elemente neu auf (Abschlussprüfung TP 8).
#[derive(Default)]
pub struct MissingCache {
    inner: std::cell::RefCell<MissingInner>,
}

#[derive(Default)]
struct MissingInner {
    key: Option<MissingKey>,
    entries: std::collections::HashMap<SelectionSetId, usize>,
    /// Zahl der echten Auflösungen (für Tests).
    misses: usize,
}

/// Text eines Fehlers für die Statuszeile: bei ungültiger Eingabe nur der Grund.
fn plain(e: FeatureError) -> String {
    match e {
        FeatureError::InvalidInput(why) => why,
        e => e.to_string(),
    }
}

impl AppState {
    /// Die aktuelle Auswahl als Liste: die Elemente der Auswahl; ohne sie der im Browser gewählte
    /// Körper oder das gewählte Feature (Ebene, Achse, Leinwand).
    fn current_set_picks(&self) -> Vec<Pick> {
        if !self.selection.is_empty() {
            return self.selection.items().to_vec();
        }
        if let Some(b) = self.selected_body.filter(|&b| b < self.bodies.len()) {
            return vec![Pick::Body(b)];
        }
        let Some(id) = self.selected_feature else {
            return Vec::new();
        };
        match self.document.feature(id).map(|f| &f.kind) {
            Some(FeatureKind::Plane(_)) => vec![Pick::Plane(id)],
            Some(FeatureKind::Axis(_)) => vec![Pick::Axis(id)],
            Some(FeatureKind::Canvas(_)) => vec![Pick::Canvas(id)],
            _ => Vec::new(),
        }
    }

    /// Stabiler Bezug eines gewählten Elements; `None`, wenn keiner gebildet werden kann (etwa
    /// eine unmarkierte Fläche oder eine Fläche eines Netzkörpers).
    fn set_item_of(&self, pick: Pick) -> Option<SetItem> {
        let tol = &self.kernel.tolerance;
        let solid = |i: usize| self.bodies.get(i).map(|b| &*b.solid);
        match pick {
            Pick::Face(f) => FaceRef::from_face(solid(f.body)?, f.face, tol)
                .ok()
                .map(SetItem::Face),
            Pick::Edge(e) => EdgeRef::from_edge(solid(e.body)?, e.edge, tol)
                .ok()
                .map(SetItem::Edge),
            Pick::Vertex { body, edge, end } => EdgeRef::from_edge(solid(body)?, edge, tol)
                .ok()
                .map(|edge| SetItem::Vertex(VertexRef { edge, end })),
            Pick::Body(i) => {
                let b = self.bodies.get(i)?;
                let mesh = (b.kind == BodyKind::Mesh)
                    .then(|| self.document.feature(b.source.feature))
                    .flatten()
                    .and_then(|f| f.kind.mesh_ref());
                Some(match mesh {
                    Some(m) => SetItem::Mesh(m),
                    None => SetItem::Body(b.source),
                })
            }
            Pick::SketchCurve { sketch, curve } => Some(SetItem::SketchCurve { sketch, curve }),
            Pick::SketchPoint { sketch, point } => Some(SetItem::SketchPoint { sketch, point }),
            Pick::Plane(id) => Some(SetItem::Plane(id)),
            Pick::Axis(id) => Some(SetItem::Axis(id)),
            // Auswahlmengen kennen keine Konstruktionspunkte (das Dateiformat der Mengen bleibt
            // unverändert; offener Punkt): Sie zählen bei „Auswahlmenge anlegen“ als ausgelassen.
            Pick::Point(_) => None,
            // Ebenso Benutzerkoordinatensysteme und ihre Kinder (TP 7 E3).
            Pick::Ucs(_) | Pick::UcsPart(..) => None,
            Pick::OriginPlane(p) => Some(SetItem::OriginPlane(p)),
            Pick::Canvas(id) => Some(SetItem::Canvas(id)),
        }
    }

    /// Die Bezüge der aktuellen Auswahl und die Zahl der ausgelassenen Elemente. Leere Auswahl:
    /// Fehlertext.
    fn current_set_items(&self) -> Result<(Vec<SetItem>, usize), String> {
        let picks = self.current_set_picks();
        if picks.is_empty() {
            return Err(tr!("selection-set-nothing-selected"));
        }
        let mut items: Vec<SetItem> = Vec::with_capacity(picks.len());
        let mut skipped = 0;
        for p in picks {
            match self.set_item_of(p) {
                Some(item) if !items.contains(&item) => items.push(item),
                Some(_) => {}
                None => skipped += 1,
            }
        }
        if items.is_empty() {
            return Err(tr!("selection-set-skipped", n = skipped));
        }
        Ok((items, skipped))
    }

    /// Meldet ausgelassene Elemente in der Statuszeile (Hinweis, kein Fehler); der Hinweis
    /// überlebt den Verlaufsschritt, den der Befehl gerade erzeugt.
    fn note_skipped(&mut self, skipped: usize) {
        if skipped > 0 {
            self.info = Some(tr!("selection-set-skipped", n = skipped));
            self.info_outlives_step = true;
        }
    }

    /// „Auswahlsatz erstellen“: ein Satz aus der aktuellen Auswahl mit dem Vorgabenamen
    /// („Auswahlsatz1“ …), danach direkt in der Browserzeile umbenennbar. Elemente ohne stabilen
    /// Bezug werden ausgelassen und im Hinweis gemeldet; leere Auswahl → Fehler, kein Satz. Ein
    /// Rückgängig-Schritt.
    pub fn create_selection_set(&mut self) -> Result<SelectionSetId, String> {
        self.message = None;
        if let Some(why) = self.edit_lock() {
            return self.fail(why);
        }
        let (items, skipped) = match self.current_set_items() {
            Ok(x) => x,
            Err(e) => return self.fail(e),
        };
        let name = self
            .document
            .selection_sets()
            .next_default_name(&tr!("selection-set-name-stem"));
        match self.document.create_selection_set(&name, items) {
            Ok(id) => {
                self.note_skipped(skipped);
                self.tree_folders
                    .set_open(crate::browser::Folder::SelectionSets, true);
                self.selection_set_rename = Some((id, name));
                Ok(id)
            }
            Err(e) => self.fail(plain(e)),
        }
    }

    /// „Aktualisieren“: ersetzt den Inhalt des Satzes durch die aktuelle Auswahl (wie Fusion).
    /// Ein Rückgängig-Schritt.
    pub fn update_selection_set(&mut self, id: SelectionSetId) -> Result<(), String> {
        self.message = None;
        if let Some(why) = self.edit_lock() {
            return self.fail(why);
        }
        let (items, skipped) = match self.current_set_items() {
            Ok(x) => x,
            Err(e) => return self.fail(e),
        };
        if !self.document.update_selection_set(id, items) {
            return self.fail(tr!("selection-set-unknown"));
        }
        self.note_skipped(skipped);
        Ok(())
    }

    /// Benennt den Satz um (ein Rückgängig-Schritt, wenn sich der Name ändert). Leer oder zu
    /// lang: Der alte Name bleibt, der Grund steht in der Statuszeile.
    pub fn rename_selection_set(&mut self, id: SelectionSetId, name: &str) -> Result<(), String> {
        self.message = None;
        if let Some(why) = self.edit_lock() {
            return self.fail(why);
        }
        match self.document.rename_selection_set(id, name) {
            Ok(_) => Ok(()),
            Err(e) => self.fail(plain(e)),
        }
    }

    /// Übernimmt den in der Zeile getippten Namen (Enter). Das Umbenennen endet in jedem Fall;
    /// ein ungültiger Name lässt den alten stehen und meldet den Grund.
    pub fn commit_selection_set_rename(&mut self) -> Result<(), String> {
        match self.selection_set_rename.take() {
            Some((id, name)) => self.rename_selection_set(id, &name),
            None => Ok(()),
        }
    }

    /// „Löschen“: entfernt nur den Satz, nie seine Elemente. Ein Rückgängig-Schritt.
    pub fn delete_selection_set(&mut self, id: SelectionSetId) -> Result<(), String> {
        self.message = None;
        if let Some(why) = self.edit_lock() {
            return self.fail(why);
        }
        if !self.document.remove_selection_set(id) {
            return self.fail(tr!("selection-set-unknown"));
        }
        if self
            .selection_set_rename
            .as_ref()
            .is_some_and(|r| r.0 == id)
        {
            self.selection_set_rename = None;
        }
        Ok(())
    }

    /// Zahl der Elemente des Satzes `id`, die sich am aktuellen Stand nicht auflösen lassen (wie
    /// [`Self::resolve_set`]); je Körper- und Dokumentstand nur einmal gerechnet.
    pub fn set_missing(&self, id: SelectionSetId) -> usize {
        let key = (self.bodies_revision, self.document.edit_count());
        let mut c = self.set_missing_cache.inner.borrow_mut();
        if c.key != Some(key) {
            c.key = Some(key);
            c.entries.clear();
        }
        if let Some(&n) = c.entries.get(&id) {
            return n;
        }
        let (_, missing) = self.resolve_set(id);
        c.misses += 1;
        c.entries.insert(id, missing);
        missing
    }

    /// Zahl der echten Auflösungen von [`Self::set_missing`] (für Tests).
    pub fn set_missing_misses(&self) -> usize {
        self.set_missing_cache.inner.borrow().misses
    }

    /// Löst die Elemente des Satzes nach dem aktuellen Rechenstand auf: die wählbaren Elemente
    /// (ohne Doppel, in Satzreihenfolge) und die Zahl der nicht gefundenen. Ursprungsachsen sind
    /// in der Ansicht nicht wählbar; sie zählen weder als gewählt noch als verloren.
    pub fn resolve_set(&self, id: SelectionSetId) -> (Vec<Pick>, usize) {
        let Some(set) = self.document.selection_sets().get(id) else {
            return (Vec::new(), 0);
        };
        let solids: Vec<&Solid> = self.bodies.iter().map(|b| &*b.solid).collect();
        let mut picks: Vec<Pick> = Vec::new();
        let mut missing = 0;
        for item in &set.items {
            if matches!(item, SetItem::OriginAxis(_)) {
                continue;
            }
            match self.resolve_set_item(item, &solids) {
                Some(p) if !picks.contains(&p) => picks.push(p),
                Some(_) => {}
                None => missing += 1,
            }
        }
        (picks, missing)
    }

    fn resolve_set_item(&self, item: &SetItem, solids: &[&Solid]) -> Option<Pick> {
        let tol = &self.kernel.tolerance;
        let doc = &self.document;
        let kind = |id| doc.feature(id).map(|f| &f.kind);
        match item {
            SetItem::Body(r) => self
                .bodies
                .iter()
                .position(|b| b.source == *r)
                .map(Pick::Body),
            SetItem::Mesh(m) => self
                .bodies
                .iter()
                .position(|b| {
                    b.kind == BodyKind::Mesh
                        && kind(b.source.feature).and_then(|k| k.mesh_ref()) == Some(*m)
                })
                .map(Pick::Body),
            SetItem::Face(r) => resolve_face(solids, r, tol).ok().map(|f| {
                Pick::Face(planora_render::FaceRef {
                    body: f.body,
                    face: f.face,
                })
            }),
            SetItem::Edge(r) => resolve_edge(solids, r, tol).ok().map(|e| {
                Pick::Edge(planora_render::EdgeRef {
                    body: e.body,
                    edge: e.edge,
                })
            }),
            SetItem::Vertex(v) => resolve_edge(solids, &v.edge, tol)
                .ok()
                .map(|e| Pick::Vertex {
                    body: e.body,
                    edge: e.edge,
                    end: v.end,
                }),
            SetItem::SketchCurve { sketch, curve } => doc
                .sketch_of(*sketch)
                .and_then(|s| s.curve(*curve))
                .map(|_| Pick::SketchCurve {
                    sketch: *sketch,
                    curve: *curve,
                }),
            SetItem::SketchPoint { sketch, point } => doc
                .sketch_of(*sketch)
                .and_then(|s| s.point_xy(*point).ok())
                .map(|_| Pick::SketchPoint {
                    sketch: *sketch,
                    point: *point,
                }),
            SetItem::Plane(id) => {
                matches!(kind(*id), Some(FeatureKind::Plane(_))).then_some(Pick::Plane(*id))
            }
            SetItem::Axis(id) => {
                matches!(kind(*id), Some(FeatureKind::Axis(_))).then_some(Pick::Axis(*id))
            }
            SetItem::Canvas(id) => {
                matches!(kind(*id), Some(FeatureKind::Canvas(_))).then_some(Pick::Canvas(*id))
            }
            SetItem::OriginPlane(p) => Some(Pick::OriginPlane(*p)),
            SetItem::OriginAxis(_) => None,
        }
    }

    /// Wählt den Inhalt des Satzes (Klick auf die Zeile, „Auswählen“): ersetzt die Auswahl, mit
    /// Umschalt fügt er hinzu, mit Strg schaltet er um (§5.2). Kein Rückgängig-Schritt, keine
    /// Änderung des Dokuments; nicht Gefundenes wird übergangen.
    pub fn select_set(&mut self, id: SelectionSetId, mode: SelectMode) {
        let (picks, _) = self.resolve_set(id);
        self.drawing_ui.selected_drawing = None;
        self.apply_selection(&picks, mode);
        if mode == SelectMode::Replace && picks.is_empty() {
            // Nichts gefunden: Auch eine Wahl aus dem Browser (Körper, Feature) gilt nicht weiter.
            self.selected_feature = None;
            self.selected_body = None;
        }
    }
}

impl AppState {
    /// Gibt es eine Auswahl, aus der „Auswahlsatz erstellen“ einen Satz machen kann?
    pub fn has_set_selection(&self) -> bool {
        !self.current_set_picks().is_empty()
    }

    /// Wählt `pick` allein (Rechtsklick oder Browserzeile außerhalb der Auswahl): Grundebene und
    /// Leinwand über ihre eigenen Wege, alles andere über die Auswahlliste.
    pub fn select_set_target(&mut self, pick: Pick) {
        match pick {
            Pick::OriginPlane(p) => self.select_origin_plane_with(p, SelectMode::Replace),
            Pick::Canvas(id) => self.select_canvas_with(id, SelectMode::Replace),
            p => {
                self.drawing_ui.selected_drawing = None;
                self.set_selection(Some(p));
            }
        }
    }

    /// Rechtsklick in der Ansicht auf eine Ebene, Achse, Grundebene oder Leinwand (TP 8): Gehört
    /// der Treffer zur Auswahl, bleibt sie (wie bei Körpern), sonst wird er allein gewählt; dann
    /// öffnet das Menü an `at`.
    pub fn open_set_pick_menu(&mut self, pick: Pick, at: (f32, f32)) {
        self.sketch_pick_menu = None;
        self.body_pick_menu = None;
        if !self.selection.contains(&pick) {
            self.select_set_target(pick);
        }
        self.set_pick_menu = Some(at);
    }
}

/// Rechtsklickmenü der Ansicht auf Ebenen, Achsen, Grundebenen und Leinwände (TP 8): „Auswahlsatz
/// erstellen“ (auf einer alten Version gesperrt). Klick daneben oder Esc schließt es.
pub fn show_set_pick_menu(ui: &egui::Ui, state: &mut AppState) {
    let Some(at) = state.set_pick_menu else {
        return;
    };
    let read_only = state.read_only_view;
    let mut create = false;
    let response = crate::theme::field_area(
        egui::Id::unique("planora-set-pick-menu"),
        egui::pos2(at.0, at.1),
    )
    .order(egui::Order::Foreground)
    .constrain(true)
    .show(ui.ctx(), |ui| {
        egui::Frame::popup(ui.style()).show(ui, |ui| {
            crate::theme::menu_style(ui.style_mut());
            create = crate::browser::selection_set_create_entry(ui, !read_only);
        });
    });
    let outside = ui.input(|i| i.pointer.primary_pressed())
        && ui
            .input(|i| i.pointer.interact_pos())
            .is_some_and(|p| !response.response.rect.contains(p));
    let escape = ui.input(|i| i.key_pressed(egui::Key::Escape));
    if create {
        state.set_pick_menu = None;
        let _ = state.create_selection_set();
    } else if outside || escape {
        state.set_pick_menu = None;
    }
}
