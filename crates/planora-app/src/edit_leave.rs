//! Ein neuer Schritt landet nie am vorübergehenden Marker einer Bearbeitung (TP 9). Jeder Befehl,
//! der einen Schritt einfügt, geht durch [`AppState::leave_edit`]: Es beendet die Bearbeitung ohne
//! Übernehmen, setzt den Marker zurück und führt die gewählten Körper auf ihren Stand am Ende des
//! Verlaufs nach. Den Marker, den der Nutzer selbst gesetzt hat, rührt es nicht an.

use planora_feature::BodyRef;
use planora_i18n::tr;
use planora_render::Pick;

use crate::construct_dialog::ConstructDialog;
use crate::insert::canvas_dialog::CanvasDialog;
use crate::move_dialog::MoveDialog;
use crate::state::AppState;
use crate::ucs_dialog::UcsDialog;
use crate::workspace::DocTab;

impl AppState {
    /// Warum gerade kein Befehl einen Schritt einfügen darf: Ein Plug-in bearbeitet einen Körper.
    /// Seine Bearbeitung gehört dem Plug-in, die App beendet sie nicht von sich aus.
    pub(crate) fn insert_lock(&self) -> Option<String> {
        let e = self.edit_marker?;
        self.document
            .plugin_body(e.step)
            .map(|_| tr!("plugin-doc-editing"))
    }

    /// Beendet eine laufende Bearbeitung, bevor ein neuer Schritt entsteht. Eine bearbeitete Skizze
    /// wird fertig gestellt, Fenster schließen wie „Abbrechen“. `Err` (Grund in `message`), wenn
    /// das nicht geht; dann bleibt alles, wie es ist.
    pub(crate) fn leave_edit(&mut self) -> Result<(), String> {
        self.leave_edit_with(&[]).map(|_| ())
    }

    /// Wie [`AppState::leave_edit`]; liefert die Körper `bodies` in ihrem Stand am Ende des
    /// Verlaufs. Gibt es einen von ihnen oder einen gewählten dort nicht mehr, entfällt er, und der
    /// Hinweis in `info` nennt ihn.
    pub(crate) fn leave_edit_with(&mut self, bodies: &[BodyRef]) -> Result<Vec<BodyRef>, String> {
        if self.edit_marker.is_none() {
            return Ok(bodies.to_vec());
        }
        if let Some(why) = self.insert_lock() {
            return self.fail(why);
        }
        // Zuerst die offene Skizze: Lässt sie sich nicht beenden, läuft die Bearbeitung weiter.
        self.try_close_sketch()?;
        let chosen: Vec<BodyRef> = self
            .body_selection()
            .into_iter()
            .filter_map(|j| self.bodies.get(j))
            .map(|b| b.source)
            .collect();
        // Flächen, Kanten und Ecken führt der Markersprung selbst nach.
        let parts = self
            .selection
            .items()
            .iter()
            .any(|p| !matches!(p, Pick::Body(_)));
        let mut names: Vec<(BodyRef, String)> = Vec::new();
        for r in bodies.iter().chain(&chosen) {
            if !names.iter().any(|(b, _)| b == r) {
                names.push((*r, self.body_ref_name(*r)));
            }
        }

        if self.editing_body_step().is_some() {
            self.move_dialog = None;
            self.align_dialog = None;
            self.scale_dialog = None;
            MoveDialog::finish(self);
        }
        self.edit_request = None;
        self.end_edit_marker();
        // Die übrigen Fenster gehören dem Tab ([`DocTab::close_left_edit`]).
        self.edit_left = true;

        let follow = |s: &Self, list: &[BodyRef]| {
            let mut out: Vec<BodyRef> = Vec::new();
            for r in list.iter().filter_map(|r| s.body_now(*r)) {
                if !out.contains(&r) {
                    out.push(r);
                }
            }
            out
        };
        if !chosen.is_empty() && (!parts || self.selection.is_empty()) {
            let now = follow(self, &chosen);
            self.choose_bodies(&now);
        }
        let gone: Vec<String> = names
            .into_iter()
            .filter(|(r, _)| self.body_now(*r).is_none())
            .map(|(_, name)| name)
            .collect();
        if !gone.is_empty() {
            self.info = Some(tr!("edit-left-bodies-gone", names = gone.join(", ")));
            self.info_outlives_step = true;
        }
        Ok(follow(self, bodies))
    }

    /// Der Körper `r` in seinem Stand am Marker: `r` selbst, solange ihn dort kein Schritt
    /// verbraucht hat, sonst der Körper mit derselben Kennung ([`Document::body_key`]). Das Ziel
    /// einer Booleschen Operation lebt also in ihrem Ergebnis weiter, ihr Werkzeug nicht. Es
    /// zählt nur, was wirkt: kein unterdrückter Schritt und keiner hinter dem Marker.
    fn body_now(&self, r: BodyRef) -> Option<BodyRef> {
        if self.body_index(r).is_some() {
            return Some(r);
        }
        let key = self.document.body_key(r);
        let mut shown = self.bodies.iter().map(|b| b.source);
        shown.find(|b| self.document.body_key(*b) == key)
    }
}

impl DocTab {
    /// Anfang jedes Befehls, der einen Schritt einfügt: [`AppState::leave_edit`] samt den Fenstern
    /// des Tabs. `false`: Der Befehl beginnt nicht, der Grund steht in `message`.
    pub fn start_insert(&mut self) -> bool {
        let left = self.state.leave_edit().is_ok();
        self.close_left_edit();
        left
    }

    /// Schließt die Fenster der Bearbeitung, die [`AppState::leave_edit`] beendet hat (der Baum
    /// kennt nur den Zustand, nicht die Fenster des Tabs).
    pub(crate) fn close_left_edit(&mut self) {
        if !std::mem::take(&mut self.state.edit_left) {
            return;
        }
        if let Some(d) = self.feature_dialog.take() {
            d.close_from_outside(&mut self.state);
        }
        let constructing = self.construct_dialog.as_ref();
        if constructing.is_some_and(|d| d.editing().is_some()) {
            self.construct_dialog = None;
            ConstructDialog::finish(&mut self.state);
        }
        let ucs = self.ucs_dialog.as_ref();
        if ucs.is_some_and(|d| d.editing().is_some()) {
            self.ucs_dialog = None;
            UcsDialog::finish(&mut self.state);
        }
        if let Some(mut d) = self.canvas_dialog.take_if(|d| d.edit.is_some()) {
            d.cancel();
            CanvasDialog::finish(&mut self.state);
        }
    }

    /// Schließt die Fenster, die einen neuen Schritt anlegen: Beginnt eine Bearbeitung, zeigten sie
    /// Körper aus dem Stand am Ende des Verlaufs.
    pub(crate) fn close_create_windows(&mut self) {
        if self.dialog.take().is_some() {
            crate::extrude_dialog::ExtrudeForm::finish(&mut self.state);
        }
        self.boolean_dialog = None;
        self.close_blend_dialog();
        self.import_dialog = None;
        self.step_import_dialog = None;
        if self.dxf_dialog.take().is_some() {
            crate::insert::dxf_dialog::DxfDialog::finish(&mut self.state);
        }
        if self.svg_dialog.take().is_some() {
            crate::insert::svg_dialog::SvgDialog::finish(&mut self.state);
        }
    }
}
