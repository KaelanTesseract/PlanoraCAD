//! Der Schritt „Schale“ am Dokument der App (TP 13 Etappe 1): anlegen, bearbeiten und für die
//! Vorschau auf einer Kopie rechnen. Das Fenster dazu ist [`crate::shell_dialog`].

use crate::state::{AppState, EditOutcome, status_message};
use planora_feature::{
    BodyRef, Document, FeatureError, FeatureId, FeatureKind, FeatureStatus, Formulas, ShellSpec,
};
use planora_i18n::tr;

/// Eingaben der Schale samt Formeln der geltenden Dicken.
#[derive(Clone, Debug, PartialEq)]
pub struct ShellStep {
    pub spec: ShellSpec,
    pub formulas: Formulas,
}

impl ShellStep {
    pub fn kind(&self) -> FeatureKind {
        FeatureKind::Shell(self.spec.clone())
    }
}

impl AppState {
    /// Warum „Schale“ gerade nicht geht (`None`: sie geht). Ein gewählter Netzkörper sperrt nicht,
    /// das Fenster nimmt andere Körper.
    pub fn shell_blocked(&self) -> Option<String> {
        (self.solid_body_count() == 0).then(|| tr!("state-need-one-body"))
    }

    /// Legt eine Schale an: ein Rückgängig-Schritt, die Körper behalten Platz und Namen. Lässt
    /// sie sich nicht rechnen, bleibt das Dokument unverändert, die Meldung steht in `message`.
    pub fn add_shell(&mut self, step: ShellStep) -> Result<FeatureId, String> {
        self.leave_edit()?;
        self.try_close_sketch()?;
        let kind = step.kind();
        let id = self.add_checked_with(&kind.label(), kind, step.formulas)?;
        self.set_hover(None);
        // Die Kamera bleibt nach dem Erzeugen, wie in Fusion.
        self.refresh_with(None, false);
        Ok(id)
    }

    /// Übernimmt die bearbeitete Schale `id` (ein Rückgängig-Schritt). Beim Bearbeiten steht der
    /// Marker vor dem Schritt; gerechnet und umgehängt wird mit dem Marker dahinter.
    pub fn apply_shell_edit(
        &mut self,
        id: FeatureId,
        step: ShellStep,
    ) -> Result<EditOutcome, String> {
        let shell = |f: &&planora_feature::Feature| matches!(f.kind, FeatureKind::Shell(_));
        if self.document.feature(id).filter(shell).is_none() {
            return self.fail(FeatureError::UnknownFeature.to_string());
        }
        // Erst prüfen, dann den Marker setzen: Ein Enter vor der fertigen Vorschau (zu dicke Wand)
        // lässt das Dokument unberührt und das Fenster offen. Ein Schritt, der schon mit einem
        // Fehler dasteht, darf bearbeitet werden.
        let broken = |f: &planora_feature::Feature| matches!(f.status, FeatureStatus::Error(_));
        if !self.document.feature(id).is_some_and(broken)
            && let Err(e) = check_edit(&self.document, id, &step.kind(), &step.formulas, &[])
        {
            return self.fail(e);
        }
        self.end_sketch_for(None)?;
        self.edit_marker_behind(id);
        self.apply_kind_edit(id, step.kind(), step.formulas, &[])
    }
}

/// Rechnet die Schale auf einer Kopie des Dokuments (neu oder als Bearbeitung von `editing`) wie
/// [`AppState::add_shell`] bzw. [`AppState::apply_shell_edit`]; dieselben Meldungen.
pub fn shell_on_copy(
    doc: &Document,
    step: &ShellStep,
    editing: Option<FeatureId>,
    cancelled: &dyn Fn() -> bool,
) -> Result<(Document, FeatureId), String> {
    kind_on_copy(doc, &step.kind(), &step.formulas, editing, &[], cancelled)
}

/// Geht die Bearbeitung `kind` des Schritts `id`? Rechnet sie auf einer Kopie, mit den ausdrücklich
/// neu gewählten Körpern `repicked`; sonst der Grund.
pub(crate) fn check_edit(
    doc: &Document,
    id: FeatureId,
    kind: &FeatureKind,
    formulas: &Formulas,
    repicked: &[BodyRef],
) -> Result<(), String> {
    let mut doc = doc.clone();
    edit_kind(&mut doc, id, kind.clone(), formulas.clone(), repicked)?;
    match doc.feature(id).map(|f| f.status.clone()) {
        Some(FeatureStatus::Ok) => Ok(()),
        status => Err(status_message(status)),
    }
}

/// Ändert den Schritt `id` und stellt den Marker direkt dahinter.
fn edit_kind(
    doc: &mut Document,
    id: FeatureId,
    kind: FeatureKind,
    formulas: Formulas,
    repicked: &[BodyRef],
) -> Result<(), String> {
    let gone = || FeatureError::UnknownFeature.to_string();
    let at = doc.index_of(id).ok_or_else(gone)?;
    doc.update_with_formulas_repicked(id, |k| *k = kind, formulas, repicked)
        .map_err(|e| tr!("edit-rejected", error = e.to_string()))?;
    doc.set_marker(at + 1).map_err(|e| e.to_string())?;
    Ok(())
}

/// Rechnet einen Schritt auf einer Kopie des Dokuments, neu oder als Bearbeitung von `editing`.
pub(crate) fn kind_on_copy(
    doc: &Document,
    kind: &FeatureKind,
    formulas: &Formulas,
    editing: Option<FeatureId>,
    repicked: &[BodyRef],
    cancelled: &dyn Fn() -> bool,
) -> Result<(Document, FeatureId), String> {
    if cancelled() {
        return Err(String::new());
    }
    let mut doc = doc.clone();
    let kind = kind.clone();
    let id = match editing {
        None => {
            let name = kind.label();
            doc.add_feature_with_formulas(name, kind, formulas.clone())
                .map_err(|e| e.to_string())?
        }
        Some(id) => {
            edit_kind(&mut doc, id, kind, formulas.clone(), repicked)?;
            id
        }
    };
    match doc.feature(id).map(|f| f.status.clone()) {
        Some(FeatureStatus::Ok) => Ok((doc, id)),
        status => Err(status_message(status)),
    }
}
