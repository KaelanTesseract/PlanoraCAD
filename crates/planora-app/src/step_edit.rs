//! Gemeinsames Bearbeiten der Schritte, die Körper bewegen oder strecken (TP 9): „Verschieben“
//! ([`crate::move_dialog`]), „Ausrichten“ ([`crate::align_dialog`]) und „Maßstab“
//! ([`crate::scale_dialog`]) ändern einen fertigen Schritt an seiner Stelle. Ihre Fenster zeigen
//! den Stand direkt vor dem Schritt.

use planora_feature::{BodyRef, BodyStep, Feature, FeatureId, Formulas};

use crate::msg::Msg;
use crate::plane_dialog::is_later;
use crate::state::AppState;

/// Der bearbeitete Schritt, wie er beim Öffnen war.
#[derive(Clone, Debug)]
pub(crate) struct StepEdit {
    pub(crate) id: FeatureId,
    pub(crate) name: String,
    /// Stand des Schritts: Hat er sich inzwischen geändert, wird nicht übernommen.
    version: u64,
    /// Ausdrücklich gewählte Körper; ihre gemerkte Kennung zählt nicht mehr.
    repicked: Vec<BodyRef>,
}

impl StepEdit {
    pub(crate) fn new(f: &Feature) -> StepEdit {
        StepEdit {
            id: f.id,
            name: f.name.clone(),
            version: f.version(),
            repicked: Vec::new(),
        }
    }

    /// `body` ist im Fenster ausdrücklich gewählt.
    pub(crate) fn repick(&mut self, body: BodyRef) {
        self.repicked.push(body);
    }

    /// Liegt an der Stelle von `body` ein anderer Körper als bei der letzten Berechnung des
    /// Schritts?
    fn replaced(&self, state: &AppState, body: BodyRef) -> bool {
        let doc = &state.document;
        let known = doc.remembered_body_key(self.id, body);
        known.is_some_and(|k| k != doc.body_key(body))
    }

    /// Ergäbe `new` mit `formulas` genau den Schritt, den es schon gibt?
    pub(crate) fn unchanged(
        &self,
        state: &AppState,
        new: impl Into<BodyStep>,
        formulas: &Formulas,
    ) -> bool {
        let (doc, new) = (&state.document, new.into());
        !new.bodies().iter().any(|b| self.replaced(state, *b))
            && doc.feature(self.id).is_some_and(|f| {
                formulas == f.formulas()
                    && doc
                        .edited_body_kind(self.id, new)
                        .is_ok_and(|kind| kind == f.kind)
            })
    }

    /// Hat sich der Schritt geändert, seit das Fenster offen ist?
    pub(crate) fn check_version(&self, state: &AppState) -> Result<(), Msg> {
        let current = state.document.feature(self.id).map(|f| f.version());
        if current == Some(self.version) {
            Ok(())
        } else {
            Err(crate::msg!("move-edit-stale"))
        }
    }

    /// Ändert den Schritt auf `new`. Lehnt das Dokument ab, bleibt es, wie es war, und das Fenster
    /// kann es noch einmal versuchen.
    pub(crate) fn apply(
        &mut self,
        state: &mut AppState,
        new: impl Into<BodyStep>,
        formulas: Formulas,
    ) -> Result<(), Msg> {
        let result = state.update_body_step(self.id, new.into(), formulas, &self.repicked);
        // Das Zurückholen gibt jedem Schritt einen neuen Stand; der Inhalt ist der alte.
        if result.is_err()
            && let Some(f) = state.document.feature(self.id)
        {
            self.version = f.version();
        }
        result.map_err(Msg::Raw)
    }

    /// „OK“ ist übernommen: Der Marker der Bearbeitung kehrt zurück. Liefert die `count` Körper des
    /// Schritts.
    pub(crate) fn finish(&self, state: &mut AppState, count: usize) -> Vec<BodyRef> {
        state.end_edit_of(self.id);
        let feature = self.id;
        (0..count).map(|index| BodyRef { feature, index }).collect()
    }
}

/// Meint der Bezug `body` keinen Körper mehr? Beim Bearbeiten (`edit`) auch dann, wenn an seinem
/// Platz inzwischen ein anderer liegt als bei der letzten Berechnung des Schritts.
pub(crate) fn body_lost(state: &AppState, edit: Option<&StepEdit>, body: BodyRef) -> bool {
    let other = |e: &StepEdit| !e.repicked.contains(&body) && e.replaced(state, body);
    state.body_index(body).is_none() || edit.is_some_and(other)
}

/// Beim Bearbeiten zählt nur, was im Verlauf vor dem Schritt steht: Liegt eins von `deps` danach?
pub(crate) fn any_later(state: &AppState, edit: Option<&StepEdit>, deps: &[FeatureId]) -> bool {
    let id = edit.map(|e| e.id);
    deps.iter().any(|dep| is_later(state, id, *dep))
}

/// Ein Fenster, dessen „OK“ im Hintergrund rechnet ([`crate::background`]): „Verschieben“,
/// „Ausrichten“ und „Maßstab“. „OK“ läuft an einer Kopie des Fensters; was davon am Fenster
/// bleibt, trägt [`StepWindow::settle`] nach.
pub(crate) trait StepWindow: Clone + Send + 'static {
    fn confirm(&mut self, state: &mut AppState) -> Result<Vec<BodyRef>, String>;
    fn error_slot(&mut self) -> &mut Option<Msg>;
    fn step_edit(&mut self) -> Option<&mut StepEdit>;

    /// „OK“; `true`: ausgeführt, das Fenster schließt.
    fn run(&mut self, state: &mut AppState) -> bool {
        let mut this = self.clone();
        self.settle(state, |state, error| {
            crate::background::in_window(state, error, move |state, error| {
                let done = this.confirm(state).is_ok();
                *error = this.error_slot().clone();
                done
            })
        })
    }

    /// Holt jedes Bild ein „OK“ ab, das noch rechnete; `true`: ausgeführt, das Fenster schließt.
    fn poll(&mut self, state: &mut AppState) -> bool {
        self.settle(state, crate::background::window_done)
    }

    fn settle(
        &mut self,
        state: &mut AppState,
        work: impl FnOnce(&mut AppState, &mut Option<Msg>) -> bool,
    ) -> bool {
        let fresh = self
            .step_edit()
            .is_some_and(|e| e.check_version(state).is_ok());
        let done = work(state, self.error_slot());
        // Eine abgelehnte Änderung gibt dem Schritt einen neuen Stand; der Inhalt ist der alte.
        if fresh
            && !done
            && let Some(e) = self.step_edit()
            && let Some(f) = state.document.feature(e.id)
        {
            e.version = f.version();
        }
        done
    }
}
