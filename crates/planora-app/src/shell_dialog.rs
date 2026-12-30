//! Fenster „Schale“ (TP 13 Etappe 1, Entwurf §6.1), wie in Fusion: Flächen oder Körper wählen,
//! Tangentenkette, Wandungstyp, Dicken, Richtung. Es legt an (als [`CreateDialog::Shell`]) und
//! bearbeitet (in [`FeatureDialog`]); Wahlmodus, Vorschau und Griffe teilt es sich mit
//! „Extrudieren“ ([`ExtrudeForm`]).
//!
//! [`CreateDialog::Shell`]: crate::create_dialog::CreateDialog::Shell
//! [`FeatureDialog`]: crate::feature_dialog::FeatureDialog
//!
//! Gespeichert werden die geklickten Flächen und der Schalter „Tangentenkette“, nicht die Kette;
//! hervorgehoben wird die ganze Kette.

use crate::background;
use crate::dialog::{Dialog, DialogSize};
use crate::extrude_dialog::{ExtrudeForm, FieldUnit, Num, named_number_row};
use crate::extrude_grip::{ExtrudeGripSpec, ExtrudeGrips, GripMove};
use crate::msg::Msg;
use crate::operation_ui;
use crate::plane_dialog::PlaneClick;
use crate::profile_pick_ui;
use crate::shell_info::{direction_label, kind_label};
use crate::shell_step::ShellStep;
use crate::state::{AppState, IncludePick, PickFilter, mesh_locked_hint};
use planora_feature::{
    BodyRef, FaceRef, FeatureId, FeatureKind, FieldKey, Formulas, ShellDirection, ShellKind,
    ShellSpec, ShellTarget, resolve_face,
};
use planora_i18n::tr;
use planora_kernel::blend::topo::outward_normal;
use planora_kernel::face_ops::tangent_faces;
use planora_kernel::{Face, Id};
use planora_math::DVec3;
use planora_render::Pick;

/// Ein gewähltes Element: eine Fläche (wird geöffnet) oder ein ganzer Körper (hohl ohne Öffnung).
#[derive(Clone, Debug, PartialEq)]
enum ShellPick {
    Face(BodyRef, FaceRef),
    Body(BodyRef),
}

impl ShellPick {
    fn body(&self) -> BodyRef {
        match self {
            ShellPick::Face(b, _) | ShellPick::Body(b) => *b,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Editing {
    id: FeatureId,
    name: String,
    /// Stand des Schritts beim Öffnen ([`planora_feature::Feature::version`]).
    version: u64,
}

/// Was die Ansicht zur Wahl zeigt, und wofür es gerechnet ist (die Kette kostet Zeit).
#[derive(Clone, Debug, PartialEq)]
struct Shown {
    picks: Vec<ShellPick>,
    chain: bool,
    model: u64,
    bodies: Vec<BodyRef>,
    marks: Vec<IncludePick>,
    /// Punkt und Außennormale der ersten Wahl: Sitz der Griffe.
    anchor: Option<(DVec3, DVec3)>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ShellForm {
    picks: Vec<ShellPick>,
    pub tangent_chain: bool,
    pub kind: ShellKind,
    pub direction: ShellDirection,
    inside: Num,
    outside: Num,
    unit: FieldUnit,
    editing: Option<Editing>,
    seen_body: Option<usize>,
    error: Option<Msg>,
    /// Feld und Stand vor einem laufenden Zug am Griff.
    grip_backup: Option<(FieldKey, Num)>,
    shown: Option<Shown>,
}

impl ShellForm {
    fn blank(state: &AppState) -> ShellForm {
        let scope = state.document.param_scope();
        ShellForm {
            picks: Vec::new(),
            tangent_chain: true,
            kind: ShellKind::Sharp,
            direction: ShellDirection::Inside,
            inside: Num::new(FieldKey::InnereDicke, 0.0, None, &scope),
            outside: Num::new(FieldKey::AeussereDicke, 0.0, None, &scope),
            unit: FieldUnit::now(),
            editing: None,
            seen_body: None,
            error: None,
            grip_backup: None,
            shown: None,
        }
    }

    /// Neues Fenster; gewählte Flächen und Körper gehen als Vorauswahl hinein.
    pub fn new_create(state: &mut AppState) -> ShellForm {
        let mut f = ShellForm::blank(state);
        let mut bodies: Vec<usize> = state.selected_body.into_iter().collect();
        let mut with_face = Vec::new();
        for p in state.selection.items().to_vec() {
            match p {
                // Nur dazunehmen: Ein Klick nähme eine Wand derselben Kette wieder heraus.
                Pick::Face(at) => {
                    with_face.push(at.body);
                    if !f.covers(state, at) {
                        f.click_face(state, at);
                    }
                }
                Pick::Body(b) if !bodies.contains(&b) => bodies.push(b),
                _ => {}
            }
        }
        for b in bodies {
            // `selected_body` folgt auch einer gewählten Fläche: Die Fläche gilt dann.
            if !with_face.contains(&b) {
                f.click_body(state, b);
            }
        }
        // Eine Vorauswahl, die nicht passt (Netzkörper), ist kein Fehler des Fensters.
        f.error = None;
        // Ab jetzt zeigt das Fenster seine Wahl; sonst bliebe Herausgenommenes gefärbt.
        state.set_selection(None);
        state.selected_body = None;
        f
    }

    /// Fenster zum Bearbeiten der Schale `id`.
    pub fn edit(state: &AppState, id: FeatureId) -> Option<ShellForm> {
        let feature = state.document.feature(id)?;
        let FeatureKind::Shell(s) = &feature.kind else {
            return None;
        };
        let scope = state.document.param_scope();
        let formula = |k| feature.formulas().get(&k).cloned();
        let num = |k, v| Num::new(k, v, formula(k), &scope);
        let mut f = ShellForm::blank(state);
        for t in &s.targets {
            if t.faces.is_empty() {
                f.picks.push(ShellPick::Body(t.body));
            }
            let faces = t.faces.iter().cloned();
            f.picks.extend(faces.map(|r| ShellPick::Face(t.body, r)));
        }
        f.tangent_chain = s.tangent_chain;
        f.kind = s.kind;
        f.direction = s.direction;
        f.inside = num(FieldKey::InnereDicke, s.inside);
        f.outside = num(FieldKey::AeussereDicke, s.outside);
        f.seen_body = state.selected_body;
        f.editing = Some(Editing {
            id,
            name: feature.name.clone(),
            version: feature.version(),
        });
        Some(f)
    }

    pub fn editing(&self) -> Option<FeatureId> {
        self.editing.as_ref().map(|e| e.id)
    }

    pub fn error(&self) -> Option<String> {
        self.error.as_ref().map(Msg::text)
    }

    pub fn title(&self) -> String {
        match &self.editing {
            Some(e) => tr!("edit-title", name = &e.name),
            None => tr!("shell-title"),
        }
    }

    fn window_id(&self) -> egui::Id {
        egui::Id::unique("shell_dialog")
    }

    // ---- Wahl -------------------------------------------------------------------------------

    /// Anzahl der gewählten Elemente, ohne die mitgenommenen Flächen der Kette.
    pub fn pick_count(&self) -> usize {
        self.picks.len()
    }

    /// Die Ziele in der Reihenfolge der Wahl: je Körper seine geöffneten Flächen.
    pub fn targets(&self) -> Vec<ShellTarget> {
        let mut out: Vec<ShellTarget> = Vec::new();
        for p in &self.picks {
            let body = p.body();
            let at = out.iter().position(|t| t.body == body).unwrap_or_else(|| {
                let faces = Vec::new();
                out.push(ShellTarget { body, faces });
                out.len() - 1
            });
            if let ShellPick::Face(_, r) = p {
                out[at].faces.push(r.clone());
            }
        }
        out
    }

    /// Gehört die Fläche `at` schon zur Wahl (auch als Glied einer Kette)?
    fn covers(&self, state: &AppState, at: planora_render::FaceRef) -> bool {
        let source = state.bodies.get(at.body).map(|b| b.source);
        self.picks.iter().any(|p| {
            matches!(p, ShellPick::Face(b, _) if Some(*b) == source)
                && faces_of(state, p, self.tangent_chain).contains(&at.face)
        })
    }

    /// Klick auf die Fläche `at`: wählt sie, statt des ganzen Körpers; gehört sie schon zur Wahl
    /// (auch als Glied einer Kette), fällt das zugehörige Element heraus.
    pub fn click_face(&mut self, state: &AppState, at: planora_render::FaceRef) {
        self.error = None;
        if state.is_mesh(at.body) {
            self.error = Some(Msg::Raw(mesh_locked_hint()));
            return;
        }
        let Some(b) = state.bodies.get(at.body) else {
            return;
        };
        let source = b.source;
        let before = self.picks.len();
        let chain = self.tangent_chain;
        self.picks.retain(|p| match p {
            ShellPick::Face(b, _) if *b == source => !faces_of(state, p, chain).contains(&at.face),
            _ => true,
        });
        if self.picks.len() < before {
            return;
        }
        match FaceRef::from_face(&b.solid, at.face, &state.kernel.tolerance) {
            Ok(r) => {
                self.picks.retain(|p| *p != ShellPick::Body(source));
                self.picks.push(ShellPick::Face(source, r));
            }
            Err(e) => self.error = Some(Msg::Raw(e.to_string())),
        }
    }

    /// Wahl des ganzen Körpers `body`: statt seiner Flächen; nochmals gewählt fällt er heraus.
    pub fn click_body(&mut self, state: &AppState, body: usize) {
        self.error = None;
        if state.is_mesh(body) {
            self.error = Some(Msg::Raw(mesh_locked_hint()));
            return;
        }
        let Some(source) = state.bodies.get(body).map(|b| b.source) else {
            return;
        };
        let was = self.picks.contains(&ShellPick::Body(source));
        self.picks.retain(|p| p.body() != source);
        if !was {
            self.picks.push(ShellPick::Body(source));
        }
    }

    /// Holt Klicks der Ansicht und im Browser gewählte Körper ab.
    fn take_clicks(&mut self, state: &mut AppState) {
        if let Some(PlaneClick::View(p)) = profile_pick_ui::take_view_click(state)
            && let Pick::Face(at) = p
        {
            // Mit dem Auswahlfilter „nur Körper“ trifft der Klick den ganzen Körper.
            match state.tools.filter.resolve(p) {
                Some(Pick::Body(b)) => self.click_body(state, b),
                _ => self.click_face(state, at),
            }
        }
        if profile_pick_ui::take_missed_click(state) {
            self.error = None;
        }
        if state.selected_body != self.seen_body {
            if let Some(b) = state.selected_body {
                self.click_body(state, b);
                // Gleich wieder frei: Ein zweiter Klick auf denselben Körper zählt auch.
                state.set_selection(None);
                state.selected_body = None;
            }
            self.seen_body = state.selected_body;
        }
    }

    /// Rechnet Hervorhebung und Sitz der Griffe neu, wenn sich Wahl oder Modell geändert haben.
    fn refresh(&mut self, state: &AppState) {
        let bodies: Vec<BodyRef> = state.bodies.iter().map(|b| b.source).collect();
        let model = state.document.model_edit_count();
        if self.shown.as_ref().is_some_and(|s| {
            s.picks == self.picks
                && s.chain == self.tangent_chain
                && s.model == model
                && s.bodies == bodies
        }) {
            return;
        }
        let mut marks: Vec<IncludePick> = Vec::new();
        for p in &self.picks {
            let Some(body) = state.body_index(p.body()) else {
                continue;
            };
            for face in faces_of(state, p, self.tangent_chain) {
                let mark = IncludePick::Face(body, face);
                if !marks.contains(&mark) {
                    marks.push(mark);
                }
            }
        }
        self.shown = Some(Shown {
            anchor: self.picks.first().and_then(|p| anchor_of(state, p)),
            picks: self.picks.clone(),
            chain: self.tangent_chain,
            model,
            bodies,
            marks,
        });
    }

    /// Meldet Wahlmodus und Hervorhebung bei der Ansicht an.
    fn publish(&mut self, state: &mut AppState) {
        self.refresh(state);
        profile_pick_ui::publish_filter(state, PickFilter::FACES);
        let marks = self.shown.as_ref().map(|s| s.marks.clone());
        state.set_dialog_marks(marks.unwrap_or_default());
    }

    // ---- Zahlen -----------------------------------------------------------------------------

    fn num(&self, key: FieldKey) -> Option<&Num> {
        match key {
            FieldKey::InnereDicke => Some(&self.inside),
            FieldKey::AeussereDicke => Some(&self.outside),
            _ => None,
        }
    }

    fn num_mut(&mut self, key: FieldKey) -> Option<&mut Num> {
        match key {
            FieldKey::InnereDicke => Some(&mut self.inside),
            FieldKey::AeussereDicke => Some(&mut self.outside),
            _ => None,
        }
    }

    /// Setzt den Text eines Zahlenfelds (Zahl oder Formel).
    pub fn set_text(&mut self, key: FieldKey, text: &str) -> bool {
        let n = self.num_mut(key);
        n.map(|n| n.text = text.to_string()).is_some()
    }

    /// Der zuletzt gesetzte Wert eines Zahlenfelds (mm), ohne den Text auszuwerten.
    pub fn value(&self, key: FieldKey) -> f64 {
        self.num(key).map_or(0.0, |n| n.value)
    }

    /// Die geltenden Dicken in der Reihenfolge der Griffe.
    fn keys(&self) -> &'static [FieldKey] {
        match self.direction {
            ShellDirection::Inside => &[FieldKey::InnereDicke],
            ShellDirection::Outside => &[FieldKey::AeussereDicke],
            ShellDirection::Both => &[FieldKey::InnereDicke, FieldKey::AeussereDicke],
        }
    }

    /// Wie viele spätere Schritte das Übernehmen umhängt (nur beim Bearbeiten): die, die sich auf
    /// einen Körper beziehen, den die Schale mit dieser Wahl neu aufnimmt oder behält. Bleiben die
    /// Körper dieselben, ändert sich nichts.
    pub fn later_steps(&self, state: &AppState) -> usize {
        let Some(id) = self.editing() else {
            return 0;
        };
        let Some(FeatureKind::Shell(old)) = state.document.feature(id).map(|f| &f.kind) else {
            return 0;
        };
        let now: Vec<_> = self.targets().iter().map(|t| t.body).collect();
        let before: Vec<_> = old.targets.iter().map(|t| t.body).collect();
        if now.len() == before.len() && now.iter().all(|b| before.contains(b)) {
            return 0;
        }
        crate::state::later_steps_of(
            &state.document,
            id,
            planora_feature::BodyOp::Cut,
            &planora_feature::Participants::Fixed(now),
        )
    }

    /// Die Eingaben als Schritt; sonst, was noch fehlt oder nicht stimmt.
    pub fn spec(&self, state: &AppState) -> Result<ShellStep, Msg> {
        if self.picks.is_empty() {
            return Err(crate::msg!("shell-pick-first"));
        }
        let scope = state.document.param_scope();
        let mut formulas = Formulas::new();
        let hidden = |n: &Num| match n.read(&scope) {
            Ok((v, _)) if v >= 0.0 => v,
            _ => n.value,
        };
        let mut spec = ShellSpec {
            targets: self.targets(),
            tangent_chain: self.tangent_chain,
            kind: self.kind,
            direction: self.direction,
            // Die gerade nicht geltende Dicke bleibt gespeichert, wie getippt.
            inside: hidden(&self.inside),
            outside: hidden(&self.outside),
        };
        for &key in self.keys() {
            let n = self.num(key).expect("Dickenfeld");
            let (v, formula) = n.read(&scope)?;
            if v <= 0.0 {
                return Err(crate::msg!("feature-shell-thickness"));
            }
            if let Some(text) = formula {
                formulas.insert(key, text);
            }
            if key == FieldKey::InnereDicke {
                spec.inside = v;
            } else {
                spec.outside = v;
            }
        }
        Ok(ShellStep { spec, formulas })
    }

    // ---- Griffe und Vorschau ----------------------------------------------------------------

    /// Die Pfeile: die innere Dicke zeigt in den Körper, die äußere heraus.
    fn grip(&self, state: &AppState) -> Option<ExtrudeGripSpec> {
        let (origin, out) = self.shown.as_ref()?.anchor?;
        let scope = state.document.param_scope();
        let v = |key| -> Option<f64> { Some(self.num(key)?.read(&scope).ok()?.0.max(0.0)) };
        let (inside, outside) = (FieldKey::InnereDicke, FieldKey::AeussereDicke);
        let (dir, side1, side2) = match self.direction {
            ShellDirection::Inside => (-out, v(inside)?, None),
            ShellDirection::Outside => (out, v(outside)?, None),
            ShellDirection::Both => (-out, v(inside)?, Some(v(outside)?)),
        };
        Some(ExtrudeGripSpec {
            origin,
            dir,
            side1,
            side2,
            taper_handle: false,
            taper: 0.0,
            catch: true,
        })
    }

    pub fn publish_grip(&mut self, state: &mut AppState) {
        self.refresh(state);
        let spec = self.grip(state);
        state.extrude_grip = spec.map(|s| ExtrudeGrips::follow(state.extrude_grip, s));
    }

    /// Übernimmt einen Zug am Griff ins Feld (nie unter null, die Zahl ersetzt eine Formel); Esc
    /// stellt das Feld samt Formel zurück.
    pub fn take_grip(&mut self, state: &mut AppState) {
        let Some(g) = state.extrude_grip.as_mut() else {
            return;
        };
        let (cancelled, moved, dragging) = (g.take_cancel(), g.take_move(), g.dragging());
        if cancelled && let Some((key, old)) = self.grip_backup.take() {
            *self.num_mut(key).expect("Dickenfeld") = old;
        } else if let Some(m) = moved {
            let (i, v) = match m {
                GripMove::Side1(v) => (0, v),
                GripMove::Side2(v) => (1, v),
                GripMove::Taper(_) => return,
            };
            if let Some(&key) = self.keys().get(i) {
                let scope = state.document.param_scope();
                let n = self.num_mut(key).expect("Dickenfeld");
                let old = n.clone();
                n.set_value(v.max(0.0), &scope);
                self.grip_backup.get_or_insert((key, old));
                self.error = None;
            }
        }
        if !dragging {
            self.grip_backup = None;
        }
    }

    /// Hält die Vorschau zu den Eingaben (wie [`ExtrudeForm::sync_preview`]); ohne gültige
    /// Eingaben gibt es keine.
    pub fn sync_preview(&self, state: &mut AppState) {
        let mut pv = state.extrude_preview.take().unwrap_or_default();
        match self.spec(state) {
            Ok(step) => {
                pv.request(state, step, self.editing());
            }
            Err(_) => pv.clear(),
        }
        let dragging = state.extrude_grip.as_ref().is_some_and(|g| g.dragging());
        pv.tick(state, dragging);
        state.extrude_preview = Some(pv);
    }

    // ---- Übernehmen und Zeigen --------------------------------------------------------------

    /// Legt an bzw. übernimmt; `true` bei Erfolg, sonst steht der Grund im Fenster.
    pub fn run(&mut self, state: &mut AppState) -> bool {
        state.message = None;
        let step = match self.spec(state) {
            Ok(s) => s,
            Err(e) => {
                state.message = Some(e.text());
                self.error = Some(e);
                return false;
            }
        };
        let editing = self.editing.as_ref().map(|e| (e.id, e.version));
        profile_pick_ui::finish_run(
            state,
            step,
            &mut self.error,
            editing,
            Vec::new(),
            |st, step| st.add_shell(step).map(|_| ()),
            |st, step, id, _| st.apply_shell_edit(id, step).map(|_| ()),
        )
    }

    /// Zeigt das Fenster; `true`, solange es offen bleiben soll.
    pub fn show(&mut self, ctx: &egui::Context, state: &mut AppState) -> bool {
        if let Some(id) = self.editing()
            && state.document.feature(id).is_none()
        {
            ExtrudeForm::finish(state);
            return false;
        }
        if background::window_done(state, &mut self.error) {
            ExtrudeForm::finish(state);
            return false;
        }
        // Rechnet der Befehl noch, ist das Fenster gesperrt ([`background`]).
        let busy = background::running(state);
        // Hat Esc in diesem Bild nur einen Zug am Griff abgebrochen, bleibt das Fenster offen.
        let esc_taken = state.extrude_grip.as_ref().is_some_and(|g| g.esc_taken());
        let scope = state.document.param_scope();
        self.unit
            .sync([&mut self.inside, &mut self.outside], &scope);
        if !busy {
            self.take_clicks(state);
            self.take_grip(state);
        }
        let mut open = true;
        let (mut run, mut cancel, mut ready) = (false, false, false);
        let mut errors: Vec<String> = Vec::new();
        let mut field_enter = false;
        let st: &AppState = state;
        Dialog::new(self.title(), DialogSize::Normal)
            .dock_key("shell")
            .id(self.window_id())
            .open(&mut open)
            .show(ctx, |ui| {
                if busy {
                    ui.disable();
                }
                // Abgedockt läuft der Inhalt mehrmals je Bild: neu sammeln.
                errors.clear();
                field_enter = false;
                egui::Grid::new("shell-grid")
                    .num_columns(2)
                    .spacing([8.0, 6.0])
                    .show(ui, |ui| self.rows(ui, st, &mut errors, &mut field_enter));
                let width = ui.available_width();
                operation_ui::later_steps_note_text(ui, self.later_steps(st), |n| {
                    tr!("shell-later-steps-affected", n = n)
                });
                let check = self.spec(st);
                ready = operation_ui::notes(
                    ui,
                    width,
                    operation_ui::Notes {
                        field_errors: &errors,
                        inputs: check.as_ref().map(|_| ()),
                        problem: None,
                        own: self.error.as_ref(),
                        preview: st.extrude_preview.as_ref().and_then(|p| p.error()),
                    },
                );
                ui.add_space(6.0);
                crate::dialog::button_row(ui, |ui| {
                    let label = if self.editing.is_some() {
                        tr!("tree-apply")
                    } else {
                        tr!("create-create")
                    };
                    run |= ui.add_enabled(ready, egui::Button::new(label)).clicked();
                    cancel |= ui.button(tr!("common-cancel")).clicked();
                });
                let (enter, esc) = crate::surface_project_dialog::keys(ui, ready);
                run |= enter || (field_enter && ready);
                cancel |= esc && !esc_taken;
            });
        self.publish(state);
        self.publish_grip(state);
        let was_busy = crate::extrude_preview::busy(state);
        self.sync_preview(state);
        crate::extrude_preview::request_frames(ctx, state, was_busy);
        if busy && open {
            if cancel {
                background::cancel(state);
            }
            return true;
        }
        if run {
            let done = self.run(state);
            if done {
                ExtrudeForm::finish(state);
            }
            return !done;
        }
        let stays = open && !cancel;
        if !stays {
            ExtrudeForm::finish(state);
            // Abbrechen beim Bearbeiten: Der Marker kehrt zurück.
            if let Some(id) = self.editing() {
                state.end_edit_of(id);
            }
        }
        stays
    }

    fn rows(
        &mut self,
        ui: &mut egui::Ui,
        state: &AppState,
        errors: &mut Vec<String>,
        field_enter: &mut bool,
    ) {
        ui.label(tr!("shell-field-picks"))
            .on_hover_text(tr!("shell-tip-picks"));
        ui.horizontal(|ui| {
            ui.label(self.picks_text());
            let some = !self.picks.is_empty();
            if some && ui.small_button(tr!("analysis-remove")).clicked() {
                self.picks.clear();
                self.error = None;
            }
        });
        ui.end_row();

        ui.label(tr!("shell-field-chain"))
            .on_hover_text(tr!("shell-tip-chain"));
        ui.checkbox(&mut self.tangent_chain, "");
        ui.end_row();

        ui.label(tr!("shell-field-kind"))
            .on_hover_text(tr!("shell-tip-kind"));
        egui::ComboBox::from_id_salt("shell-kind")
            .selected_text(kind_label(self.kind))
            .show_ui(ui, |ui| {
                for k in [ShellKind::Sharp, ShellKind::Rounded] {
                    ui.selectable_value(&mut self.kind, k, kind_label(k));
                }
            });
        ui.end_row();

        let scope = state.document.param_scope();
        for &key in self.keys() {
            let tip = if key == FieldKey::InnereDicke {
                tr!("shell-tip-inside")
            } else {
                tr!("shell-tip-outside")
            };
            let n = self.num_mut(key).expect("Dickenfeld");
            named_number_row(ui, n, &scope, errors, field_enter).on_hover_text(tip);
        }

        ui.label(tr!("shell-field-direction"))
            .on_hover_text(tr!("shell-tip-direction"));
        egui::ComboBox::from_id_salt("shell-direction")
            .selected_text(direction_label(self.direction))
            .show_ui(ui, |ui| {
                for d in [
                    ShellDirection::Inside,
                    ShellDirection::Outside,
                    ShellDirection::Both,
                ] {
                    ui.selectable_value(&mut self.direction, d, direction_label(d));
                }
            });
        ui.end_row();
    }

    /// „2 Flächen, 1 Körper“ bzw. die Aufforderung bei leerer Wahl.
    fn picks_text(&self) -> String {
        let bodies = self.picks.iter();
        let bodies = bodies.filter(|p| matches!(p, ShellPick::Body(_))).count();
        let faces = self.picks.len() - bodies;
        let mut parts = Vec::new();
        if faces > 0 {
            parts.push(tr!("shell-picked-faces", n = faces));
        }
        if bodies > 0 {
            parts.push(tr!("shell-picked-bodies", n = bodies));
        }
        if parts.is_empty() {
            return tr!("extrude-slot-empty");
        }
        parts.join(", ")
    }
}

/// Die Flächen eines Elements am jetzigen Körper: beim Körper alle, bei einer Fläche sie selbst
/// und mit `chain` alle glatt anschließenden. Leer, wenn Körper oder Fläche fehlen.
fn faces_of(state: &AppState, pick: &ShellPick, chain: bool) -> Vec<Id<Face>> {
    let Some(b) = state
        .body_index(pick.body())
        .and_then(|i| state.bodies.get(i))
    else {
        return Vec::new();
    };
    let tol = &state.kernel.tolerance;
    match pick {
        ShellPick::Body(_) => b.solid.faces.iter().map(|(id, _)| id).collect(),
        ShellPick::Face(_, r) => match resolve_face(&[&b.solid], r, tol) {
            Ok(at) if chain => tangent_faces(&b.solid, at.face, tol),
            Ok(at) => vec![at.face],
            Err(_) => Vec::new(),
        },
    }
}

/// Punkt und Außennormale eines Elements (beim Körper seiner ersten Fläche mit Prüfpunkt).
fn anchor_of(state: &AppState, pick: &ShellPick) -> Option<(DVec3, DVec3)> {
    let b = state.bodies.get(state.body_index(pick.body())?)?;
    let tol = &state.kernel.tolerance;
    let at = |face: Id<Face>, p: DVec3| {
        let n = outward_normal(b.solid.faces.get(face)?, p);
        n.is_finite().then_some((p, n))
    };
    match pick {
        ShellPick::Face(_, r) => {
            let hit = resolve_face(&[&b.solid], r, tol).ok()?;
            at(hit.face, hit.hint)
        }
        ShellPick::Body(_) => b.solid.faces.iter().find_map(|(id, _)| {
            let r = FaceRef::from_face(&b.solid, id, tol).ok()?;
            at(id, r.hint)
        }),
    }
}
