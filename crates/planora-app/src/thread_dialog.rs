//! Fenster „Gewinde“ zum Anlegen und Bearbeiten (TP 11 Etappe 2, Entwurf §3 und §8): zylindrische
//! Flächen einer Seite, volle Länge oder Länge und Versatz ab einem Ende, dazu das Gewinde aus der
//! Bibliothek ([`crate::thread_choice`]). Ablauf und Vorschau wie „Fläche versetzen“
//! ([`crate::face_edit_step::show`]).
//!
//! Das Gewinde folgt dem Durchmesser der ersten Fläche, bis es gewählt, gemerkt („Größe speichern“)
//! oder gespeichert ist. Ein gespeichertes, das die Bibliothek nicht kennt, behält seine Maße.

use crate::extrude_dialog::{Num, labelled_number_row};
use crate::face_edit_step::{Editing, FaceStep, FaceWindow};
use crate::face_picks::FaceList;
use crate::hole_choice::{DEFAULT_DIAMETER, DEFAULT_THREAD_LENGTH, commit, untouched};
use crate::mesh_body::warning_color;
use crate::msg::Msg;
use crate::offset_face_dialog::faces_text;
use crate::plane_dialog::PlaneClick;
use crate::profile_pick_ui;
use crate::state::{AppState, IncludePick, PickFilter};
use crate::thread_choice::{
    KeptThread, ThreadChoice, ThreadFolder, choice_rows, modeled_row, size_of, standard_row,
};
use planora_feature::thread_library::ThreadStandard;
use planora_feature::{
    FacePick, FeatureId, FeatureKind, FieldKey, Formulas, MAX_COORD_MM, ThreadEnd, ThreadFeature,
    ThreadPart, ThreadSpec, ThreadWall, thread_end_near, thread_wall,
};
use planora_i18n::{DisplayUnit, current_unit, fmt_len, tr};
use planora_math::DVec3;
use planora_project::custom_threads::write_custom_template;
use planora_render::{FaceRef, Pick};

/// Höher wird die Liste der Meldungen zu threads.json nicht; sie rollt dann.
const PROBLEMS_HEIGHT: f32 = 110.0;

#[derive(Clone, Debug, PartialEq)]
pub struct ThreadForm {
    faces: FaceList,
    choice: ThreadChoice,
    /// Das Gewinde steht fest und folgt keiner Fläche mehr.
    chosen: bool,
    length: Num,
    offset: Num,
    /// Die selbst eingetragene Länge: Sie folgt der kürzesten Fläche, solange niemand sie anfasst.
    length_start: Option<f64>,
    /// Anzeigeeinheit, in der die Texte von Länge und Versatz stehen.
    unit: DisplayUnit,
    end: ThreadEnd,
    /// „Ende umkehren“: das andere Ende als [`Self::end`].
    flip: bool,
    remember: bool,
    /// Meldungen zu threads.json beim Öffnen.
    problems: Vec<String>,
    /// „Eigene Gewinde …“ wurde gedrückt.
    open_folder: bool,
    editing: Option<Editing>,
    error: Option<Msg>,
}

/// Seite und Maße der Fläche `at`; `None`, wenn sie kein Zylinder ist.
fn wall_of(state: &AppState, at: FaceRef) -> Option<ThreadWall> {
    let body = state.bodies.get(at.body)?;
    thread_wall(&body.solid, at.face, &state.kernel.tolerance)
}

fn length_label() -> String {
    tr!("thread-length")
}

fn offset_label() -> String {
    tr!("thread-offset")
}

impl ThreadForm {
    fn blank(state: &AppState, internal: bool) -> ThreadForm {
        let scope = state.document.param_scope();
        let num = |key, v| Num::new(key, v, None, &scope);
        ThreadForm {
            faces: FaceList::default(),
            choice: ThreadChoice::new(&state.thread_library, internal),
            chosen: false,
            length: num(FieldKey::GewindeLaenge, DEFAULT_THREAD_LENGTH),
            offset: num(FieldKey::GewindeVersatz, 0.0),
            length_start: Some(DEFAULT_THREAD_LENGTH),
            unit: current_unit(),
            end: ThreadEnd::Low,
            flip: false,
            remember: false,
            problems: state.thread_problems.clone(),
            open_folder: false,
            editing: None,
            error: None,
        }
    }

    /// Neues Fenster mit frisch gelesenen eigenen Gewinden. Gewählte Zylinderflächen gehen als
    /// Vorauswahl hinein; die erste bestimmt die Seite, was nicht passt, bleibt weg.
    pub fn new_create(state: &mut AppState) -> ThreadForm {
        state.reload_threads();
        let mut f = ThreadForm::blank(state, false);
        f.choice.propose(DEFAULT_DIAMETER);
        f.choice.modeled = state.thread_memory.modeled();
        if let Some(kept) = state.thread_memory.size() {
            f.remember = true;
            if size_of(&state.thread_library, kept.standard, &kept.designation).is_some() {
                f.choice.standard = kept.standard;
                f.choice.designation = kept.designation;
                f.choice.class = kept.class;
                f.chosen = true;
            }
        }
        for p in state.selection.items().to_vec() {
            if let Pick::Face(at) = p {
                let _ = f.click(state, at, state.clicked_on(at));
            }
        }
        state.set_selection(None);
        state.selected_body = None;
        f
    }

    /// Fenster zum Bearbeiten des Schritts `id`; `None`, wenn es kein Gewinde ist. Die eigenen
    /// Gewinde liest vorher der Tab ([`crate::workspace::DocTab::open_edit`]).
    pub fn edit(state: &AppState, id: FeatureId) -> Option<ThreadForm> {
        let feature = state.document.feature(id)?;
        let FeatureKind::Thread(t) = &feature.kind else {
            return None;
        };
        let mut f = ThreadForm::blank(state, t.internal);
        f.faces = FaceList::of(&t.picks);
        f.faces.refresh(state, false);
        f.chosen = true;
        let c = &mut f.choice;
        c.standard = t.thread.standard;
        c.designation = t.thread.designation.clone();
        c.class = t.thread.class.clone();
        c.right_handed = t.thread.right_handed;
        c.full = t.part.is_none();
        c.modeled = t.modeled;
        c.stored = Some(t.thread.clone());
        if let Some(p) = &t.part {
            let scope = state.document.param_scope();
            let num =
                |key: FieldKey, v| Num::new(key, v, feature.formulas().get(&key).cloned(), &scope);
            f.length = num(FieldKey::GewindeLaenge, p.length);
            f.offset = num(FieldKey::GewindeVersatz, p.offset);
            f.length_start = None;
            f.end = p.end;
        }
        f.editing = Editing::of(state, id);
        Some(f)
    }

    /// Klick auf die Fläche `at` an der Stelle `hit`: wählt sie oder nimmt sie wieder heraus. Eine
    /// Fläche, die kein Zylinder ist oder auf der anderen Seite liegt, ändert nichts.
    pub fn click(&mut self, state: &AppState, at: FaceRef, hit: Option<DVec3>) -> Result<(), Msg> {
        if state.is_mesh(at.body) {
            return self.faces.click(state, at, false);
        }
        let wall = wall_of(state, at).ok_or_else(|| crate::msg!("thread-error-not-cylinder"))?;
        let first = self.faces.is_empty();
        if !first && wall.internal != self.choice.internal {
            return Err(crate::msg!("thread-error-mixed"));
        }
        self.faces.click(state, at, false)?;
        if first {
            let choice = &mut self.choice;
            self.chosen = choice.set_side(wall.internal, wall.diameter, self.chosen);
            let near = |p| thread_end_near(&state.bodies[at.body].solid, at.face, p);
            self.end = hit.and_then(near).unwrap_or(ThreadEnd::Low);
            self.flip = false;
        }
        self.faces.refresh(state, false);
        self.sync_length(state);
        Ok(())
    }

    /// Maße der gewählten Flächen, wie sie zuletzt gefunden wurden ([`FaceList::refresh`]).
    fn walls(&self, state: &AppState) -> Vec<ThreadWall> {
        let marks = self.faces.marks().into_iter();
        marks
            .filter_map(|m| match m {
                IncludePick::Face(body, face) => wall_of(state, FaceRef { body, face }),
                _ => None,
            })
            .collect()
    }

    /// Länge der kürzesten gewählten Fläche: Länge und Versatz müssen auf jede passen.
    fn shortest(&self, state: &AppState) -> Option<f64> {
        let lengths = self.walls(state).into_iter().map(|w| w.length);
        lengths.reduce(f64::min)
    }

    /// Merkt den gültigen Stand von Länge und Versatz. Nach dem Umstellen der Einheit stehen die
    /// Texte noch in der alten: Dann werden sie aus dem gemerkten Wert neu geschrieben.
    fn sync_unit(&mut self, state: &AppState) {
        let scope = state.document.param_scope();
        for n in [&mut self.length, &mut self.offset] {
            if self.unit == current_unit() {
                commit(n, &scope);
            } else {
                *n = Num::new(n.key, n.value, n.formula.take(), &scope);
            }
        }
        self.unit = current_unit();
    }

    fn sync_length(&mut self, state: &AppState) {
        let Some(start) = self.length_start else {
            return;
        };
        if !untouched(&self.length, start) {
            self.length_start = None;
        } else if let Some(v) = self.shortest(state).filter(|v| *v != start) {
            self.length.set_value(v, &state.document.param_scope());
            self.length_start = Some(v);
        }
    }

    /// Das gewählte Ende samt „Ende umkehren“.
    pub fn end(&self) -> ThreadEnd {
        match (self.end, self.flip) {
            (ThreadEnd::Low, false) | (ThreadEnd::High, true) => ThreadEnd::Low,
            _ => ThreadEnd::High,
        }
    }

    /// Teillänge mit ihren Formeln (`None`: volle Länge); sonst der Fehler am Feld.
    fn part(&self, state: &AppState) -> Result<(Option<ThreadPart>, Formulas), Msg> {
        if self.choice.full {
            return Ok((None, Formulas::default()));
        }
        let scope = state.document.param_scope();
        let fault = |label: String, error: String| {
            Msg::Raw(tr!("field-error", label = label, error = error))
        };
        let (length, length_formula) = self.length.read_as(&length_label(), &scope)?;
        let (offset, offset_formula) = self.offset.read_as(&offset_label(), &scope)?;
        let range = 0.0..=MAX_COORD_MM;
        if !range.contains(&length) {
            return Err(fault(length_label(), tr!("thread-error-length-value")));
        }
        if !range.contains(&offset) {
            return Err(fault(offset_label(), tr!("thread-error-offset-value")));
        }
        let tol = state.kernel.tolerance.linear;
        if self
            .shortest(state)
            .is_some_and(|l| offset + length > l + tol)
        {
            return Err(fault(length_label(), tr!("thread-error-length")));
        }
        let formulas = [
            (FieldKey::GewindeLaenge, length_formula),
            (FieldKey::GewindeVersatz, offset_formula),
        ];
        let part = ThreadPart {
            end: self.end(),
            length,
            offset,
        };
        let formulas = formulas.into_iter().filter_map(|(k, f)| Some((k, f?)));
        Ok((Some(part), formulas.collect()))
    }

    /// Warnung, wenn eine Fläche weit vom Gewinde entfernt ist: außen vom Nenndurchmesser, innen
    /// vom Kerndurchmesser, sonst warnte jedes gewöhnliche Kernloch.
    pub fn diameter_warning(&self, state: &AppState) -> Option<String> {
        let t = self.choice.spec().ok()?;
        let wanted = if self.choice.internal {
            t.dims.minor
        } else {
            self.choice.nominal()
        };
        let far = |w: &ThreadWall| (w.diameter - wanted).abs() > t.dims.pitch + 1e-9;
        let w = self.walls(state).into_iter().find(far)?;
        Some(tr!(
            "thread-warning-diameter",
            diameter = fmt_len(w.diameter),
            thread = t.designation,
            wanted = fmt_len(wanted)
        ))
    }

    pub fn error(&self) -> Option<String> {
        self.error.as_ref().map(Msg::text)
    }

    pub fn pick_count(&self) -> usize {
        self.faces.len()
    }

    pub fn picks(&self) -> Vec<FacePick> {
        self.faces.picks()
    }

    pub fn internal(&self) -> bool {
        self.choice.internal
    }

    pub fn problems(&self) -> &[String] {
        &self.problems
    }

    /// Das gewählte Gewinde; `None`, wenn es die Wahl nicht gibt.
    pub fn thread(&self) -> Option<ThreadSpec> {
        self.choice.spec().ok()
    }

    pub fn size(&self) -> String {
        self.choice.size()
    }

    /// Wechselt die Norm; die Größe bestimmt weiter die Fläche, solange niemand eine wählt.
    pub fn set_standard(&mut self, s: ThreadStandard) {
        self.choice.set_standard(s);
    }

    pub fn set_size(&mut self, size: &str) {
        self.choice.set_size(size);
        self.chosen = true;
    }

    pub fn set_full(&mut self, full: bool) {
        self.choice.full = full;
    }

    pub fn set_flip(&mut self, flip: bool) {
        self.flip = flip;
    }

    pub fn set_remember(&mut self, on: bool) {
        self.remember = on;
    }

    pub fn remember(&self) -> bool {
        self.remember
    }

    /// Setzt den Text eines Zahlenfelds (Zahl oder Formel).
    pub fn set_text(&mut self, key: FieldKey, text: &str) -> bool {
        let n = match key {
            FieldKey::GewindeLaenge => &mut self.length,
            FieldKey::GewindeVersatz => &mut self.offset,
            _ => return false,
        };
        n.text = text.to_string();
        true
    }

    pub fn text(&self, key: FieldKey) -> Option<&str> {
        match key {
            FieldKey::GewindeLaenge => Some(&self.length.text),
            FieldKey::GewindeVersatz => Some(&self.offset.text),
            _ => None,
        }
    }

    /// Legt die Vorlage an, falls sie fehlt, und lässt die App den Ordner öffnen.
    fn show_custom_file(&mut self, state: &mut AppState) {
        let Some(path) = state.thread_memory.file() else {
            return;
        };
        match (write_custom_template(&path), path.parent()) {
            (Err(e), _) => self.error = Some(Msg::Raw(e.to_string())),
            (Ok(()), Some(dir)) => {
                self.error = None;
                state.thread_folder = Some(ThreadFolder::Open(dir.to_path_buf()));
            }
            (Ok(()), None) => {}
        }
    }
}

impl FaceWindow for ThreadForm {
    const KEY: &'static str = "thread";

    fn editing(&self) -> Option<&Editing> {
        self.editing.as_ref()
    }

    fn own_title(&self) -> String {
        tr!("feature-label-thread")
    }

    fn error_slot(&mut self) -> &mut Option<Msg> {
        &mut self.error
    }

    fn step(&self, state: &AppState) -> Result<FaceStep, Msg> {
        if self.faces.is_empty() {
            return Err(crate::msg!("thread-pick-first"));
        }
        let (part, formulas) = self.part(state)?;
        let kind = FeatureKind::Thread(Box::new(ThreadFeature {
            picks: self.faces.picks(),
            thread: self.choice.spec()?,
            internal: self.choice.internal,
            part,
            modeled: self.choice.modeled,
        }));
        Ok(FaceStep {
            repicked: Vec::new(),
            kind,
            formulas,
            existing: None,
        })
    }

    fn take_input(&mut self, state: &mut AppState) {
        self.sync_unit(state);
        self.faces.refresh(state, false);
        if state.thread_folder == Some(ThreadFolder::Failed) {
            state.thread_folder = None;
            self.error = Some(crate::msg!("thread-folder-failed"));
        }
        let hit = state.plane_pick.as_ref().and_then(|p| p.hit);
        if let Some(PlaneClick::View(Pick::Face(at))) = profile_pick_ui::take_view_click(state) {
            self.error = self.click(state, at, hit).err();
        }
        if profile_pick_ui::take_missed_click(state) {
            self.error = None;
        }
        self.sync_length(state);
    }

    fn publish(&mut self, state: &mut AppState) {
        if std::mem::take(&mut self.open_folder) {
            self.show_custom_file(state);
        }
        self.faces.refresh(state, false);
        profile_pick_ui::publish_filter(state, PickFilter::FACES);
        state.set_dialog_marks(self.faces.marks_beside_preview(state));
        state.extrude_grip = None;
    }

    fn rows(
        &mut self,
        ui: &mut egui::Ui,
        state: &AppState,
        errors: &mut Vec<String>,
        field_enter: &mut bool,
    ) {
        let id = (Self::KEY, self.editing.as_ref().map(|e| e.id));
        ui.label(tr!("props-faces"))
            .on_hover_text(tr!("thread-tip-picks"));
        ui.horizontal(|ui| {
            ui.label(faces_text(self.faces.len()));
            if !self.faces.is_empty() && ui.small_button(tr!("analysis-remove")).clicked() {
                self.faces.clear();
                self.error = None;
            }
        });
        ui.end_row();
        if modeled_row(ui, &mut self.choice.modeled) {
            // Ein Fehler vom letzten OK gilt für die neue Wahl nicht mehr.
            self.error = None;
        }
        ui.label("");
        ui.checkbox(&mut self.choice.full, tr!("hole-full-length"));
        ui.end_row();
        if !self.choice.full {
            let scope = state.document.param_scope();
            let before = errors.len();
            for (label, n) in [
                (length_label(), &mut self.length),
                (offset_label(), &mut self.offset),
            ] {
                labelled_number_row(ui, &label, n, &scope, errors, field_enter);
            }
            // Was die Felder selbst melden, steht schon da.
            if errors.len() == before
                && let Err(e) = self.part(state)
            {
                errors.push(e.text());
            }
            ui.label("");
            ui.checkbox(&mut self.flip, tr!("thread-flip-end"));
            ui.end_row();
        }
        let list = self.choice.standard_list();
        let label = tr!("thread-type");
        if let Some(s) = standard_row(ui, id, &label, self.choice.standard, list) {
            self.set_standard(s);
        }
        ui.label("");
        let custom = egui::Button::new(tr!("thread-custom"));
        self.open_folder |= ui
            .add_enabled(state.thread_memory.file().is_some(), custom)
            .on_hover_text(tr!("thread-custom-tip"))
            .clicked();
        ui.end_row();
        let before = (self.choice.designation.clone(), self.choice.class.clone());
        choice_rows(ui, id, &mut self.choice);
        self.chosen |= before != (self.choice.designation.clone(), self.choice.class.clone());
        ui.label("");
        ui.checkbox(&mut self.remember, tr!("thread-remember-size"))
            .on_hover_text(tr!("thread-remember-size-tip"));
        ui.end_row();
    }

    fn below(&self, ui: &mut egui::Ui, state: &AppState, width: f32) {
        let color = warning_color(ui.visuals().dark_mode);
        let line = |ui: &mut egui::Ui, text: &str| {
            ui.add(egui::Label::new(egui::RichText::new(text).color(color)).wrap());
        };
        ui.scope(|ui| {
            ui.set_max_width(width);
            if let Some(w) = self.diameter_warning(state) {
                line(ui, &w);
            }
            if self.problems.is_empty() {
                return;
            }
            egui::CollapsingHeader::new(tr!("thread-file-problems"))
                .id_salt("thread-file-problems")
                .default_open(true)
                .show(ui, |ui| {
                    egui::ScrollArea::vertical()
                        .id_salt("thread-file-problems-list")
                        .max_height(PROBLEMS_HEIGHT)
                        .show(ui, |ui| self.problems.iter().for_each(|p| line(ui, p)));
                });
        });
    }

    fn done(&self, state: &AppState) {
        if self.editing.is_none() {
            state.thread_memory.set_modeled(self.choice.modeled);
        }
        // Beim Bearbeiten bleibt eine gemerkte Größe, wenn der Haken nicht gesetzt ist.
        if self.editing.is_none() || self.remember {
            let kept = || KeptThread {
                standard: self.choice.standard,
                designation: self.choice.designation.clone(),
                class: self.choice.class.clone(),
            };
            state.thread_memory.set_size(self.remember.then(kept));
        }
    }
}
