//! Fenster „Parameter“ (Bearbeiten → Parameter …): die Parametertabelle des Dokuments mit Name,
//! Formel, Wert, Art und Kommentar je Zeile.
//!
//! - Name, Formel und Kommentar wirken bei Enter oder beim Verlassen des Feldes (Plan P9), die
//!   ganze Zeile als **ein** Schritt; eine abgelehnte Änderung lässt den Entwurf mit roter
//!   Meldung stehen, das Dokument bleibt unverändert. Die Art wirkt sofort.
//! - Löschen: ein unbenutzter Parameter wird gelöscht, ein benutzter fragt nach (Meldung mit den
//!   Benutzern, „Durch den Wert ersetzen“ oder „Abbrechen“).
//! - Das Fenster sperrt Rückgängig nicht (Plan P8): Nach Rückgängig, Wiederholen, Zurückladen
//!   oder einem anderen Stand des Dokuments lädt es seine Zeilen neu und verwirft die Entwürfe.
//!   Kennungen (`ParamId`) gelten nur für den Stand, aus dem sie gelesen wurden.
//! - Bei offener Skizze ist alles gesperrt ([`sketch_open_lock`]), in einer alten Version ebenso
//!   (Hinweis „In einer alten Version lässt sich nichts ändern“).

use crate::background::{self, Owner};
use crate::dialog::{Dialog, DialogSize};
use crate::formula_field::{
    FieldInput, FormulaField, classify, formula_text, leave_signal, stored_formula, unit_value,
};
use crate::icons::{self, Icon};
use crate::msg::Msg;
use crate::state::{AppState, sketch_open_lock};
use crate::theme::{self, SPACE_2};
use crate::workspace::DocTab;
use planora_feature::expr::{ParamDef, evaluate_table};
use planora_feature::{FeatureError, ParamEdit, ParamId, ParamScope, ParamUnit, Parameter};
use planora_i18n::{DisplayUnit, current_unit, tr};
use std::collections::VecDeque;

/// Titel des Fensters.
pub fn title() -> String {
    tr!("param-title")
}
/// Knopf unter der Tabelle.
pub fn add_row() -> String {
    tr!("param-add-row")
}
/// Hinweis am Löschsymbol einer Zeile.
pub fn delete_row() -> String {
    tr!("param-delete-row")
}
/// Knopf der Rückfrage bei einem benutzten Parameter.
pub fn replace() -> String {
    tr!("param-replace")
}
/// Zweiter Knopf der Rückfrage.
pub fn cancel() -> String {
    tr!("common-cancel")
}
/// Hinweis bei leerer Tabelle.
pub fn empty_table() -> String {
    tr!("param-empty-table")
}
/// Hinweis in der Statuszeile, wenn ein Bearbeiten-Fenster wegen einer Parameteränderung
/// schließt (seine Felder zeigten sonst alte Werte und Formeln).
pub fn dialog_closed() -> String {
    tr!("param-dialog-closed")
}
/// Spaltenköpfe in der Reihenfolge der Tabelle.
pub fn columns() -> [String; 5] {
    [
        tr!("param-col-name"),
        tr!("param-col-formula"),
        tr!("param-col-value"),
        tr!("param-col-kind"),
        tr!("param-col-comment"),
    ]
}

/// Breiten der Spalten in Punkten (Name, Formel samt „fx“ und Wertanzeige, Wert, Art,
/// Kommentar, Löschsymbol); zusammen mit den Abständen und dem Rollbalken passt die Tabelle in
/// die Innenbreite des breiten Fensters (720 px).
const NAME_W: f32 = 110.0;
const FORMULA_CELL_W: f32 = 230.0;
const VALUE_W: f32 = 80.0;
const UNIT_W: f32 = 84.0;
const COMMENT_W: f32 = 100.0;
const DELETE_W: f32 = 24.0;
const WIDTHS: [f32; 5] = [NAME_W, FORMULA_CELL_W, VALUE_W, UNIT_W, COMMENT_W];
/// Breite des Formeltexts im Formelfeld.
const FORMULA_W: f32 = 108.0;
/// Höchste Höhe des Rollbereichs der Tabelle; im niedrigen Fenster weniger.
const TABLE_MAX_H: f32 = 420.0;

/// Spalten mit Text, die eine Zeile übernimmt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Column {
    Name,
    Formula,
    Comment,
}

/// Entwurf einer Zeile mit dem Stand, aus dem er gelesen wurde.
#[derive(Clone, Debug)]
struct Row {
    id: ParamId,
    name: String,
    formula: String,
    comment: String,
    base: Parameter,
    /// Die Formel des Stands, wie das Feld sie zeigt (in der Anzeigeeinheit; in mm wie
    /// gespeichert). Steht sie unverändert im Feld, bleibt die gespeicherte Formel.
    shown: String,
}

impl Row {
    fn of(p: &Parameter, scope: &ParamScope) -> Row {
        let shown = formula_text(&p.formula, p.unit, scope);
        Row {
            id: p.id,
            name: p.name.clone(),
            formula: shown.clone(),
            comment: p.comment.clone(),
            base: p.clone(),
            shown,
        }
    }

    /// Zeile aus dem neuen Stand `p`; Spalten, in denen `old` einen eigenen Entwurf hatte
    /// (anders als sein Stand), behalten ihn.
    fn refreshed(p: &Parameter, old: &Row, scope: &ParamScope) -> Row {
        let keep = |draft: &str, base: &str, now: &str| {
            if draft != base { draft } else { now }.to_string()
        };
        let shown = formula_text(&p.formula, p.unit, scope);
        Row {
            id: p.id,
            name: keep(&old.name, &old.base.name, &p.name),
            formula: keep(&old.formula, &old.shown, &shown),
            comment: keep(&old.comment, &old.base.comment, &p.comment),
            base: p.clone(),
            shown,
        }
    }

    /// Weicht ein Entwurf vom Stand ab?
    fn differs(&self) -> bool {
        self.name != self.base.name
            || self.formula != self.shown
            || self.comment != self.base.comment
    }

    /// Formeltext zum Übernehmen: unverändert die gespeicherte Formel (zeichengleich), sonst
    /// wie getippt ([`table_formula`]), in einer anderen Anzeigeeinheit als mm mit
    /// ausgeschriebenen Längenzeichen.
    fn stored_formula(&self, unit: ParamUnit, scope: &ParamScope) -> Result<String, String> {
        if current_unit() == DisplayUnit::Millimeter {
            return Ok(table_formula(&self.formula));
        }
        if self.formula.trim() == self.shown.trim() {
            return Ok(self.base.formula.clone());
        }
        stored_formula(&table_formula(&self.formula), unit, scope)
    }

    fn text_mut(&mut self, column: Column) -> &mut String {
        match column {
            Column::Name => &mut self.name,
            Column::Formula => &mut self.formula,
            Column::Comment => &mut self.comment,
        }
    }
}

/// Was in einem Bild angeklickt oder übernommen wurde (nach dem Zeichnen ausgeführt).
enum Action {
    Commit(ParamId),
    Unit(ParamId, ParamUnit),
    Delete(ParamId),
    Add,
    Replace,
    Cancel,
}

/// Fenster „Parameter“.
pub struct ParameterDialog {
    rows: Vec<Row>,
    error: Option<Msg>,
    /// Offene Rückfrage beim Löschen: Parameter und Meldung („Breite wird in Quader 1 benutzt.“).
    confirm: Option<(ParamId, Msg)>,
    /// Stand, aus dem die Zeilen gelesen wurden: Zustand (`AppState::instance`) und
    /// Änderungszähler des Dokuments. Weicht er ab, lädt das Fenster neu.
    seen: (u64, u64),
    /// Im vorigen Bild gesperrt (offene Skizze, alte Version). Setzt die Sperre ein, entfallen
    /// die Entwürfe: Danach zeigen die Zeilen wieder das Dokument.
    locked: bool,
    /// Zeile, deren Textfeld im letzten Bild die Tastatur hatte (Übernahme, wenn sie aus dem
    /// Bild rollt).
    editing: Option<ParamId>,
    /// Neue Zeile, die ins Bild rollt und deren Name die Tastatur bekommt.
    focus_new: Option<ParamId>,
    /// Rollstand im letzten Bild (Versatz, Höhe des Ausschnitts).
    scroll: (f32, f32),
    /// Höhe des Inhalts im letzten Bild: Grenze, an der egui 0.37 einen gesetzten Versatz als
    /// Überrollen zurückfedern lässt (C13).
    scroll_content: f32,
    /// Die neue Zeile wartete schon ein Bild, bis der Inhalt sie mitzählt.
    focus_waited: bool,
    /// Rechteck im letzten Bild (für Tests).
    pub last_rect: Option<egui::Rect>,
    /// Anzeigeeinheit der Zeilen; nach dem Umstellen lädt das Fenster neu.
    unit: DisplayUnit,
    /// Eine Übernahme, die im Hintergrund rechnet ([`crate::background`]).
    pending: Option<Pending>,
    /// Feld, das beim Sperren die Tastatur hatte.
    refocus: Option<egui::Id>,
    /// Aktionen, die auf das Ende einer Rechnung warten.
    queue: VecDeque<Action>,
    /// Geschlossen, während die letzte Übernahme noch rechnet: Sie wird zu Ende gebracht, das
    /// Fenster ist nicht mehr zu sehen.
    closing: bool,
}

/// Siehe [`ParameterDialog::pending`].
struct Pending {
    /// Zeile, deren Entwurf damit übernommen ist.
    done: Option<ParamId>,
}

impl ParameterDialog {
    pub fn new(state: &AppState) -> ParameterDialog {
        let mut d = ParameterDialog {
            rows: Vec::new(),
            error: None,
            confirm: None,
            seen: (0, 0),
            locked: false,
            editing: None,
            focus_new: None,
            scroll: (0.0, 0.0),
            scroll_content: 0.0,
            focus_waited: false,
            last_rect: None,
            unit: current_unit(),
            pending: None,
            refocus: None,
            queue: VecDeque::new(),
            closing: false,
        };
        d.reload(state);
        d
    }

    /// Liest die Zeilen neu aus dem Dokument; Entwürfe, Meldung und Rückfrage entfallen (nach
    /// Rückgängig, Wiederholen, Zurückladen, anderem Dokument).
    pub fn reload(&mut self, state: &AppState) {
        let scope = state.document.param_scope();
        self.rows = state
            .document
            .parameters()
            .iter()
            .map(|p| Row::of(p, &scope))
            .collect();
        self.unit = current_unit();
        self.error = None;
        self.confirm = None;
        self.seen = stand(state);
    }

    /// Nach einer gewöhnlichen Änderung am selben Dokument: Zeilen aus dem neuen Stand, eigene
    /// Entwürfe noch bestehender Zeilen bleiben (außer bei `done`, deren Entwurf gerade
    /// übernommen wurde). Eine Rückfrage zu einem gelöschten Parameter entfällt.
    fn refresh(&mut self, state: &AppState, done: Option<ParamId>) {
        let old = std::mem::take(&mut self.rows);
        let scope = state.document.param_scope();
        self.rows = state
            .document
            .parameters()
            .iter()
            .map(|p| match old.iter().find(|r| r.id == p.id) {
                Some(r) if Some(p.id) != done => Row::refreshed(p, r, &scope),
                _ => Row::of(p, &scope),
            })
            .collect();
        if self
            .confirm
            .as_ref()
            .is_some_and(|(id, _)| state.document.parameter(*id).is_none())
        {
            self.confirm = None;
        }
        self.seen = stand(state);
    }

    /// Kennungen der Zeilen in Tabellenreihenfolge.
    pub fn row_ids(&self) -> Vec<ParamId> {
        self.rows.iter().map(|r| r.id).collect()
    }

    /// Entwurf einer Spalte (wie im Feld).
    pub fn text(&self, id: ParamId, column: Column) -> Option<&str> {
        let r = self.rows.iter().find(|r| r.id == id)?;
        Some(match column {
            Column::Name => &r.name,
            Column::Formula => &r.formula,
            Column::Comment => &r.comment,
        })
    }

    /// Setzt den Entwurf einer Spalte (wie Tippen; wirkt erst mit [`ParameterDialog::commit`]).
    pub fn set_text(&mut self, id: ParamId, column: Column, text: &str) {
        if let Some(r) = self.rows.iter_mut().find(|r| r.id == id) {
            *r.text_mut(column) = text.to_string();
        }
    }

    /// Übernimmt die ganze Zeile (Name, Formel, Kommentar) mit **einer** Änderung. Abgelehnt:
    /// Meldung im Fenster, Entwurf bleibt, Dokument unverändert.
    pub fn commit(&mut self, id: ParamId, state: &mut AppState) -> Result<(), String> {
        let Some(row) = self.rows.iter().find(|r| r.id == id) else {
            return Err(self.gone(state));
        };
        let Some(unit) = state.document.parameter(id).map(|p| p.unit) else {
            return Err(self.gone(state));
        };
        let formula = match row.stored_formula(unit, &state.document.param_scope()) {
            Ok(f) => f,
            Err(e) => return self.finish(state, Err(e), None),
        };
        let edit = ParamEdit {
            name: row.name.trim().to_string(),
            formula,
            unit,
            comment: row.comment.clone(),
        };
        self.change(state, Some(id), move |s| s.edit_parameter(id, edit))
    }

    /// Ändert die Art einer Zeile sofort (Name, Formel und Kommentar wie im Dokument).
    pub fn set_unit(
        &mut self,
        id: ParamId,
        unit: ParamUnit,
        state: &mut AppState,
    ) -> Result<(), String> {
        let Some(p) = state.document.parameter(id).cloned() else {
            return Err(self.gone(state));
        };
        let edit = ParamEdit {
            name: p.name,
            formula: p.formula,
            unit,
            comment: p.comment,
        };
        self.change(state, None, move |s| s.edit_parameter(id, edit))
    }

    /// „Zeile hinzufügen“: neue Zeile mit Vorgaben (Plan P13).
    pub fn add_row(&mut self, state: &mut AppState) -> Result<ParamId, String> {
        let result = state.add_parameter();
        let id = result.as_ref().ok().copied();
        self.finish(state, result.map(|_| ()), None)?;
        self.focus_new = id;
        Ok(id.expect("gelungen"))
    }

    /// Löschsymbol einer Zeile: Nennt weder eine Formel noch ein Skizzentext (`{Name}`) den
    /// Parameter, wird er gelöscht; sonst öffnet die Rückfrage
    /// ([`ParameterDialog::confirm_text`]). Bei offener Skizze gesperrt.
    pub fn request_delete(&mut self, id: ParamId, state: &mut AppState) -> Result<(), String> {
        let Some(p) = state.document.parameter(id) else {
            return Err(self.gone(state));
        };
        let users = state.document.parameter_users(id);
        if state.sketch_session.is_none() && !users.is_empty() {
            let text = FeatureError::ParameterInUse {
                name: p.name.clone(),
                users,
            }
            .to_string();
            self.error = None;
            self.confirm = Some((id, Msg::Raw(text)));
            return Ok(());
        }
        self.change(state, None, move |s| s.delete_parameter(id))
    }

    /// Meldung der offenen Rückfrage.
    pub fn confirm_text(&self) -> Option<String> {
        self.confirm.as_ref().map(|(_, t)| t.text())
    }

    /// „Durch den Wert ersetzen“ in der Rückfrage (ein Schritt; abgelehnt etwa, solange ein
    /// Benutzer einen Fehler hat: Meldung im Fenster).
    pub fn replace_confirmed(&mut self, state: &mut AppState) -> Result<(), String> {
        let Some((id, _)) = self.confirm.take() else {
            return Ok(());
        };
        self.change(state, None, move |s| s.replace_parameter(id))
    }

    /// „Abbrechen“ in der Rückfrage: nichts ändert sich.
    pub fn cancel_delete(&mut self) {
        self.confirm = None;
    }

    /// Meldung unter der Tabelle (zuletzt abgelehnte Änderung).
    pub fn error(&self) -> Option<String> {
        self.error.as_ref().map(Msg::text)
    }

    /// Führt eine Änderung aus, die neu rechnet, im Programm im Hintergrund. Rechnet sie noch,
    /// ist das Ergebnis `Ok`, und [`ParameterDialog::poll`] bringt sie zu Ende.
    fn change(
        &mut self,
        state: &mut AppState,
        done: Option<ParamId>,
        act: impl FnOnce(&mut AppState) -> Result<(), String> + Clone + Send + 'static,
    ) -> Result<(), String> {
        let mut error = None;
        let finished =
            background::in_window_as(Owner::Parameters, state, &mut error, move |s, error| {
                *error = act(s).err().map(Msg::Raw);
                error.is_none()
            });
        self.pending = Some(Pending { done });
        self.settle(state, finished, error)
    }

    /// Holt eine Übernahme ab, die noch rechnete.
    fn poll(&mut self, state: &mut AppState) {
        if self.pending.is_some() {
            let mut error = None;
            let finished = background::window_done_as(Owner::Parameters, state, &mut error);
            let _ = self.settle(state, finished, error);
        }
    }

    fn settle(
        &mut self,
        state: &AppState,
        finished: bool,
        error: Option<Msg>,
    ) -> Result<(), String> {
        if !finished && error.is_none() && background::running(state) {
            return Ok(());
        }
        let done = self.pending.take().and_then(|p| p.done);
        match error {
            Some(e) => self.finish(state, Err(e.text()), None),
            None if finished => self.finish(state, Ok(()), done),
            // Abgebrochen: nichts geändert, die Entwürfe bleiben, Wartendes entfällt.
            None => {
                self.queue.clear();
                Ok(())
            }
        }
    }

    /// Ist nach diesem Bild noch etwas zu tun?
    fn busy(&self) -> bool {
        self.pending.is_some() || !self.queue.is_empty()
    }

    /// Nach einer Aktion: gelungen → Zeilen aus dem neuen Stand (Umbenennen schreibt auch andere
    /// Formeln um; der Entwurf von `done` ist übernommen), Meldung weg; abgelehnt → Meldung,
    /// Entwürfe bleiben.
    fn finish(
        &mut self,
        state: &AppState,
        result: Result<(), String>,
        done: Option<ParamId>,
    ) -> Result<(), String> {
        match result {
            Ok(()) => {
                self.refresh(state, done);
                self.error = None;
                Ok(())
            }
            Err(e) => {
                self.error = Some(Msg::Raw(e.clone()));
                Err(e)
            }
        }
    }

    /// Die Zeile gibt es im Dokument nicht mehr: neu laden.
    fn gone(&mut self, state: &AppState) -> String {
        self.reload(state);
        let e = crate::msg!("param-gone");
        let text = e.text();
        self.error = Some(e);
        text
    }

    /// Zeigt das Fenster und führt aus, was darin angeklickt oder übernommen wurde; `true`,
    /// solange es offen bleiben soll. `read_only`: alte Version.
    pub fn show(&mut self, ctx: &egui::Context, state: &mut AppState, read_only: bool) -> bool {
        let (open, actions) = self.draw(ctx, state, read_only);
        self.apply(actions, state);
        open
    }

    /// Zeile, deren Textfeld im letzten Bild die Tastatur hatte.
    pub fn focused_row(&self) -> Option<ParamId> {
        self.editing
    }

    /// Meldungen der Formelentwürfe aller Zeilen (auch nicht gezeichneter) in
    /// Tabellenreihenfolge.
    fn draft_errors(&self, state: &AppState) -> Vec<String> {
        let params = state.document.parameters();
        let scope = state.document.param_scope();
        self.rows
            .iter()
            .filter(|r| r.formula != r.shown)
            .filter_map(|r| {
                let i = params.iter().position(|p| p.id == r.id)?;
                match classify(&r.formula) {
                    Some(FieldInput::Formula(f)) => {
                        trial_shown(params, i, &f, r.base.unit, &scope).err()
                    }
                    _ => None,
                }
            })
            .collect()
    }

    /// Zeichnet das Fenster; liefert, ob es offen bleibt, und die Aktionen dieses Bildes (bei
    /// Sperre keine).
    fn draw(
        &mut self,
        ctx: &egui::Context,
        state: &AppState,
        read_only: bool,
    ) -> (bool, Vec<Action>) {
        // Anderer Zustand (Datei neu geladen, anderes Dokument): Kennungen gelten nicht mehr.
        // Gewöhnliche Änderung am selben Dokument: Entwürfe bleiben.
        let now = stand(state);
        if self.seen.0 != now.0 || self.unit != current_unit() {
            self.reload(state);
        } else if self.seen.1 != now.1 {
            self.refresh(state, None);
        }
        let lock = if read_only {
            Some(tr!("shell-old-version-readonly"))
        } else if state.sketch_session.is_some() {
            Some(sketch_open_lock())
        } else {
            None
        };
        if lock.is_some() && !self.locked {
            self.reload(state);
        }
        self.locked = lock.is_some();
        // Solange etwas rechnet, ist das Fenster gesperrt. Das Feld mit der Tastatur bekommt sie
        // danach zurück.
        let running = background::running(state);
        if let Some(id) = self.refocus.take_if(|_| !running) {
            ctx.memory_mut(|m| m.request_focus(id));
        }
        let free = lock.is_none() && !running;
        let mut open = true;
        let mut actions = Vec::new();
        let mut footer_actions = Vec::new();
        let confirm = self.confirm_text();
        let error = self.error();
        let live = live_message(&self.draft_errors(state));
        let table_h = (ctx.content_rect().height() - 260.0).clamp(120.0, TABLE_MAX_H);
        let shown = Dialog::new(title(), DialogSize::Wide)
            .dock_key("parameters")
            .id(egui::Id::unique("parameter_dialog"))
            .open(&mut open)
            .show_with_footer(
                ctx,
                |ui| {
                    if let Some(hint) = &lock {
                        ui.label(
                            egui::RichText::new(hint)
                                .color(theme::palette(ui.visuals().dark_mode).warning),
                        );
                        ui.add_space(SPACE_2);
                    }
                    ui.add_enabled_ui(free, |ui| {
                        self.table(ui, state, table_h, &mut actions);
                    });
                },
                |ui| {
                    footer(
                        ui,
                        free,
                        confirm.as_deref(),
                        live.as_deref(),
                        error.as_deref(),
                        &mut footer_actions,
                    )
                },
            );
        self.last_rect = shown.map(|r| r.response.rect);
        actions.append(&mut footer_actions);
        if lock.is_some() {
            actions.clear();
        }
        (open, actions)
    }

    /// Führt die Aktionen eines Bildes aus; Meldungen stehen danach im Fenster (`error`).
    fn apply(&mut self, actions: Vec<Action>, state: &mut AppState) {
        self.queue.extend(actions);
        while !background::running(state)
            && let Some(a) = self.queue.pop_front()
        {
            let _ = match a {
                Action::Commit(id) => self.commit(id, state),
                Action::Unit(id, unit) => self.set_unit(id, unit, state),
                Action::Delete(id) => self.request_delete(id, state),
                Action::Add => self.add_row(state).map(|_| ()),
                Action::Replace => self.replace_confirmed(state),
                Action::Cancel => {
                    self.cancel_delete();
                    Ok(())
                }
            };
        }
    }

    /// Kopfzeile und Zeilen in einem Rollbereich. Bis [`ALL_ROWS_UP_TO`] Zeilen werden alle
    /// gezeichnet; darüber nur die sichtbaren und je eine Zeile davor und dahinter (schnell bei
    /// 500 Zeilen). Die Nachbarzeilen halten Tab und Umschalt+Tab am Rand in Gang: Ihr Feld
    /// bekommt die Tastatur, der Rollbereich folgt ihm (`scroll_to_me`), und im nächsten Bild
    /// liegt wieder eine Zeile dahinter bereit.
    fn table(&mut self, ui: &mut egui::Ui, state: &AppState, max_h: f32, out: &mut Vec<Action>) {
        if self.rows.is_empty() {
            ui.weak(empty_table());
            return;
        }
        let dark = ui.visuals().dark_mode;
        let params = state.document.parameters();
        let n = self.rows.len();
        let focus_new = self.focus_new.take();
        let mut drawn = Vec::new();
        let mut focused = None;
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(SPACE_2, SPACE_2);
            ui.horizontal(|ui| {
                for (head, w) in columns().iter().zip(WIDTHS) {
                    cell(ui, w, center(), |ui| {
                        ui.label(
                            egui::RichText::new(head)
                                .font(theme::label_font())
                                .color(theme::palette(dark).text_tertiary),
                        );
                    });
                }
            });
            let mut area = egui::ScrollArea::vertical()
                .id_salt("parameter_tabelle")
                .max_height(max_h)
                .auto_shrink([false, true]);
            // Neue Zeile: hinrollen, damit sie gezeichnet wird und die Tastatur bekommt.
            let target = focus_new.and_then(|t| self.rows.iter().position(|r| r.id == t));
            if let Some(i) = target
                && let Some(offset) = offset_showing(i, self.scroll)
            {
                // egui 0.37 misst den Versatz an den Grenzen des letzten Bilds; liegt er darüber
                // (die neue Zeile zählte noch nicht mit), federt der Bereich zurück. Dann ein Bild
                // warten, bis der Inhalt die Zeile enthält (höchstens einmal).
                let max = (self.scroll_content - self.scroll.1).max(0.0);
                if offset > max + 0.5 && !self.focus_waited {
                    self.focus_new = focus_new;
                    self.focus_waited = true;
                } else {
                    area = area.vertical_scroll_offset(offset);
                    self.focus_waited = false;
                }
            }
            let rows = &mut self.rows;
            let output = theme::scroll_area_viewport(ui, area, |ui, viewport| {
                ui.spacing_mut().item_spacing = egui::vec2(SPACE_2, SPACE_2);
                ui.set_min_height(n as f32 * ROW_STRIDE - SPACE_2);
                let range = if n > ALL_ROWS_UP_TO {
                    visible_rows(viewport.min.y, viewport.max.y, n)
                } else {
                    0..n
                };
                ui.add_space(range.start as f32 * ROW_STRIDE);
                // Kennungen ohne eigenen Namen (Löschsymbol, „fx“) bleiben gleich, egal ab welcher
                // Zeile gezeichnet wird (wie `show_rows`): je Zeile eine Kennung überspringen.
                ui.skip_ahead_auto_ids(range.start);
                for i in range {
                    let row = &mut rows[i];
                    let Some(p) = params.get(i).filter(|p| p.id == row.id) else {
                        continue;
                    };
                    let focus_name = focus_new == Some(row.id);
                    let has_focus = ui
                        .push_id(("parameter_zeile", row.id.0), |ui| {
                            ui.horizontal(|ui| {
                                ui.set_height(theme::FIELD_H);
                                row_ui(ui, row, p, i, state, focus_name, out)
                            })
                            .inner
                        })
                        .inner;
                    drawn.push(row.id);
                    if has_focus {
                        focused = Some(row.id);
                    }
                }
            });
            self.scroll = (output.state.clamped_offset().y, output.inner_rect.height());
            self.scroll_content = output.content_size.y;
        });
        // Ein Feld mit Entwurf, das aus dem Bild gerollt ist, verliert die Tastatur ohne
        // „verlassen“: Sein Entwurf wird übernommen wie beim Verlassen.
        if let Some(prev) = self.editing
            && focused != Some(prev)
            && !drawn.contains(&prev)
            && self.rows.iter().any(|r| r.id == prev && r.differs())
        {
            out.push(Action::Commit(prev));
        }
        self.editing = focused;
    }
}

/// Bis zu so vielen Zeilen zeichnet das Fenster alle (Tab und Bildschirmleser erreichen jede
/// Zeile direkt); darüber nur die sichtbaren.
pub const ALL_ROWS_UP_TO: usize = 60;

/// Abstand zweier Zeilen: Feldhöhe und Zeilenabstand.
const ROW_STRIDE: f32 = theme::FIELD_H + SPACE_2;

/// Zeilen, die im Ausschnitt `top..bottom` (Punkte ab Tabellenanfang) liegen, dazu je eine
/// davor und dahinter (für Tab am Rand).
#[doc(hidden)]
pub fn visible_rows(top: f32, bottom: f32, n: usize) -> std::ops::Range<usize> {
    let first = ((top / ROW_STRIDE).floor().max(0.0) as usize).saturating_sub(1);
    let last = ((bottom / ROW_STRIDE).ceil().max(0.0) as usize + 1).min(n);
    first.min(last)..last
}

/// Versatz, bei dem Zeile `i` ganz im Ausschnitt liegt (`scroll`: Versatz und Höhe), oder
/// `None`, wenn sie schon ganz zu sehen ist.
fn offset_showing(i: usize, scroll: (f32, f32)) -> Option<f32> {
    let (offset, height) = scroll;
    let top = i as f32 * ROW_STRIDE;
    let bottom = top + theme::FIELD_H;
    if top < offset {
        Some(top)
    } else if height > 0.0 && bottom > offset + height {
        Some((bottom - height).max(0.0))
    } else if height <= 0.0 {
        Some(top)
    } else {
        None
    }
}

/// Meldung der ersten ungültigen Entwurfszeile, bei weiteren mit ihrer Zahl.
fn live_message(errors: &[String]) -> Option<String> {
    let first = errors.first()?;
    Some(match errors.len() - 1 {
        0 => first.clone(),
        k => tr!("param-live-more", first = first, n = k),
    })
}

/// Zellen mittig in der Höhe.
fn center() -> egui::Layout {
    egui::Layout::left_to_right(egui::Align::Center)
}

/// Eine Zelle fester Breite `w` und Feldhöhe, damit die Spalten untereinander stehen; was
/// breiter wäre, wird abgeschnitten.
fn cell<R>(
    ui: &mut egui::Ui,
    w: f32,
    layout: egui::Layout,
    add: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    let size = egui::vec2(w, theme::FIELD_H);
    let (_, rect) = ui.allocate_space(size);
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(layout));
    child.set_clip_rect(rect.intersect(ui.clip_rect()));
    add(&mut child)
}

/// Rückfrage, „Zeile hinzufügen“ und die Meldungen (ungültige Formel einer Zeile, abgelehnte
/// Änderung); bleibt unter dem rollenden Inhalt stehen.
fn footer(
    ui: &mut egui::Ui,
    enabled: bool,
    confirm: Option<&str>,
    live: Option<&str>,
    error: Option<&str>,
    out: &mut Vec<Action>,
) {
    let dark = ui.visuals().dark_mode;
    ui.add_space(SPACE_2);
    if let Some(text) = confirm {
        ui.label(text);
        ui.horizontal(|ui| {
            if ui
                .add_enabled(enabled, egui::Button::new(replace()))
                .clicked()
            {
                out.push(Action::Replace);
            }
            if ui
                .add_enabled(enabled, egui::Button::new(cancel()))
                .clicked()
            {
                out.push(Action::Cancel);
            }
        });
        ui.add_space(SPACE_2);
    }
    if ui
        .add_enabled(enabled, icons::button(Icon::NewTab, add_row()))
        .clicked()
    {
        out.push(Action::Add);
    }
    for e in [live, error].into_iter().flatten() {
        ui.add_space(SPACE_2);
        ui.colored_label(theme::palette(dark).error, e);
    }
}

/// Zeigt das Fenster „Parameter“ des Tabs (falls offen). Eine Parameteränderung ist ein eigener
/// Schritt: Eine noch offene Änderung (etwa ein Ziehen, während das Feld die Tastatur hielt)
/// wird vorher ein Schritt, danach folgt [`DocTab::after_parameter_change`].
pub fn show_in_tab(ctx: &egui::Context, tab: &mut DocTab) {
    let Some(mut dialog) = tab.parameter_dialog.take() else {
        return;
    };
    let (mut open, actions) = if dialog.closing {
        (false, Vec::new())
    } else {
        dialog.draw(ctx, &tab.state, tab.read_only)
    };
    if !actions.is_empty() || dialog.busy() {
        tab.observe_history(false);
        let before = tab.state.document.edit_count();
        dialog.poll(&mut tab.state);
        dialog.apply(actions, &mut tab.state);
        if dialog.pending.is_some() && dialog.refocus.is_none() {
            dialog.refocus = ctx.memory(|m| m.focused());
        }
        if tab.state.document.edit_count() != before {
            tab.after_parameter_change();
        }
    }
    dialog.closing = !open;
    open |= dialog.busy();
    if open {
        tab.parameter_dialog = Some(dialog);
    }
}

/// Bearbeiten → Parameter …: öffnet das Fenster (ein offenes bleibt, wie es ist, samt
/// Entwürfen).
pub fn open(tab: &mut DocTab) {
    match &mut tab.parameter_dialog {
        Some(d) => d.closing = false,
        None => tab.parameter_dialog = Some(ParameterDialog::new(&tab.state)),
    }
}

/// Formeltext einer Zeile zum Übernehmen: wie getippt (ohne Leerraum am Rand). Eine reine Zahl,
/// die der Formelbaustein nicht liest („1e3“, „+5“, „5.“, „5,“), wird als Zahl geschrieben
/// („1000“, „5“): Die Zeile zeigt sie wie jedes Zahlenfeld als gültig an (zuerst die
/// Zahlenregel), also muss die Übernahme sie auch annehmen.
fn table_formula(text: &str) -> String {
    let t = text.trim();
    if planora_feature::expr::parse(t).is_err()
        && let Some(FieldInput::Number(v)) = classify(t)
        && let Ok(n) = planora_feature::expr::value_text(v)
    {
        return n;
    }
    t.to_string()
}

/// Stand des Dokuments, aus dem die Zeilen stammen.
fn stand(state: &AppState) -> (u64, u64) {
    (state.instance, state.document.edit_count())
}

/// Name einer Zeile für Bildschirmleser und Meldungen.
fn field_label(column: &str, name: &str) -> String {
    tr!("param-field-label", column = column, name = name)
}

/// Bekommt ein Bedienelement die Tastatur (Tab), rollt der Bereich zu ihm.
fn follow_focus(response: &egui::Response) {
    if response.gained_focus() {
        response.scroll_to_me(None);
    }
}

/// Eine Zeile: Name, Formel (Formelfeld), Wert, Art, Kommentar, Löschsymbol. `focus_name`:
/// Das Namensfeld bekommt die Tastatur (neue Zeile). Liefert, ob ein Textfeld der Zeile die
/// Tastatur hat.
fn row_ui(
    ui: &mut egui::Ui,
    row: &mut Row,
    p: &Parameter,
    index: usize,
    state: &AppState,
    focus_name: bool,
    out: &mut Vec<Action>,
) -> bool {
    let id = row.id;
    let enabled = ui.is_enabled();
    let name = cell(ui, NAME_W, center(), |ui| {
        theme::text_field(
            ui,
            egui::TextEdit::singleline(&mut row.name)
                .id_salt(("parameter_name", id.0))
                .desired_width(NAME_W),
        )
    });
    labelled(
        &name,
        egui::Role::TextInput,
        enabled,
        &field_label(&tr!("param-col-name"), &p.name),
    );
    if focus_name {
        name.request_focus();
        name.scroll_to_me(None);
    }
    follow_focus(&name);
    if leave_signal(ui, &name, row.name != row.base.name) {
        out.push(Action::Commit(id));
    }
    // Die Formel der Zeile rechnet mit einer Probetabelle: die übrigen Zeilen wie im Dokument,
    // diese mit dem Entwurf (sonst nähme sie ihren alten Wert, und ein Selbstbezug sähe gültig
    // aus). Unverändert: der Wert aus dem Dokument.
    let committed = state.document.parameter_value(id);
    let shown = row.shown.clone();
    let scope = state.document.param_scope();
    let eval = |text: &str| -> Result<f64, String> {
        if text == shown
            && let Some(v) = committed
        {
            return Ok(v);
        }
        trial_shown(state.document.parameters(), index, text, p.unit, &scope)
    };
    let field = cell(ui, FORMULA_CELL_W, center(), |ui| {
        FormulaField::new(("parameter_formel", id.0), &mut row.formula, p.unit)
            .width(FORMULA_W)
            .enabled(enabled)
            .error_below(false)
            .label(field_label(&tr!("param-col-formula"), &p.name))
            .saved(&shown)
            .show_with(ui, &eval)
    });
    follow_focus(&field.response);
    if field.committed || field.fx_clicked {
        out.push(Action::Commit(id));
    }
    cell(ui, VALUE_W, center(), |ui| {
        if let Some(v) = committed {
            // Gekürzt zeigt egui den ganzen Wert als Hinweis.
            ui.add(egui::Label::new(theme::value(unit_value(v, p.unit))).truncate());
        }
    });
    let mut unit = p.unit;
    let art = cell(ui, UNIT_W, center(), |ui| {
        egui::ComboBox::from_id_salt(("parameter_art", id.0))
            .selected_text(unit.label())
            .width(UNIT_W - SPACE_2)
            .show_ui(ui, |ui| {
                for u in ParamUnit::ALL {
                    ui.selectable_value(&mut unit, u, u.label());
                }
            })
            .response
    });
    labelled(
        &art,
        egui::Role::ComboBox,
        enabled,
        &field_label(&tr!("param-col-kind"), &p.name),
    );
    follow_focus(&art);
    if unit != p.unit {
        out.push(Action::Unit(id, unit));
    }
    let comment = cell(ui, COMMENT_W, center(), |ui| {
        theme::text_field(
            ui,
            egui::TextEdit::singleline(&mut row.comment)
                .id_salt(("parameter_kommentar", id.0))
                .desired_width(COMMENT_W),
        )
    });
    labelled(
        &comment,
        egui::Role::TextInput,
        enabled,
        &field_label(&tr!("param-col-comment"), &p.name),
    );
    follow_focus(&comment);
    if leave_signal(ui, &comment, row.comment != row.base.comment) {
        out.push(Action::Commit(id));
    }
    let delete = cell(ui, DELETE_W, center(), |ui| {
        ui.add(
            egui::Button::new(icons::text(
                Icon::Delete,
                icons::LABEL_ICON_SIZE,
                egui::Color32::PLACEHOLDER,
            ))
            .frame(false),
        )
    })
    .on_hover_text(delete_row());
    // Das Symbol ist ein Zeichen der Symbolschrift; Bildschirmleser hören „Zeile löschen“.
    labelled(&delete, egui::Role::Button, enabled, &delete_row());
    follow_focus(&delete);
    theme::focus_ring(ui, &delete);
    if delete.clicked() {
        out.push(Action::Delete(id));
    }
    name.has_focus() || field.response.has_focus() || comment.has_focus()
}

/// Gibt einem Bedienelement einen Namen für Bildschirmleser.
fn labelled(response: &egui::Response, kind: egui::Role, enabled: bool, label: &str) {
    response.widget_info(|| egui::WidgetInfo::labeled(kind, enabled, label));
}

/// Wie [`trial_value`] für einen getippten Entwurf in der Anzeigeeinheit (reine Längenzahlen
/// zählen in ihr; in mm wie [`trial_value`]).
fn trial_shown(
    params: &[Parameter],
    index: usize,
    text: &str,
    unit: ParamUnit,
    scope: &ParamScope,
) -> Result<f64, String> {
    let stored = stored_formula(text, unit, scope)?;
    trial_value(params, index, &stored)
}

/// Wert der Zeile `index` mit dem Formelentwurf `text` (übrige Zeilen wie im Dokument). Fehler
/// einer anderen Zeile nennen deren Namen.
fn trial_value(params: &[Parameter], index: usize, text: &str) -> Result<f64, String> {
    let defs: Vec<ParamDef<'_>> = params
        .iter()
        .enumerate()
        .map(|(i, p)| ParamDef {
            name: &p.name,
            formula: if i == index { text } else { &p.formula },
            unit: p.unit,
        })
        .collect();
    match evaluate_table(&defs) {
        Ok(values) => Ok(values[index]),
        Err(e) if e.index == index => Err(e.message),
        Err(e) => match params.get(e.index) {
            Some(other) if !e.stands_alone() => Err(tr!(
                "param-other-row",
                name = &other.name,
                message = &e.message
            )),
            _ => Err(e.message),
        },
    }
}
