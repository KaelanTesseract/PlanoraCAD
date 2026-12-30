//! Welche Körper ein Werkzeug der Fenster „Extrudieren“ und „Drehen“ berührt, im Hintergrund
//! gerechnet: Das sind Boolesche Operationen, an einem modellierten Gewinde dauern sie viele
//! Sekunden. Kurze Rechnungen enden im selben Bild.

use crate::background::{self, Stop};
use crate::jobs::{Job, Poll};
use crate::state::AppState;
use planora_feature::{BodyRef, FeatureError, FeatureId, FeatureKind, extrude_touched_bodies};
use planora_i18n::tr;
use planora_kernel::boolean::with_cancel;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

/// So lange wartet das Bild, in dem sich die Eingaben ändern, auf das Ergebnis.
const PATIENCE: Duration = Duration::from_millis(50);

/// Werkzeug und Stand des Modells.
type Key = (FeatureKind, u64);

struct Run {
    key: Key,
    job: Job<Result<Vec<BodyRef>, FeatureError>>,
    _stop: Stop,
}

/// Die laufende Rechnung eines Fensters.
#[derive(Default)]
pub(crate) struct TouchProbe {
    run: Option<Run>,
    /// „OK“ kam, während sie lief: Das Fenster holt es nach.
    confirm: bool,
}

impl TouchProbe {
    /// Die berührten Körper zu `key`; `None`, solange sie gerechnet werden (jedes Bild fragen).
    /// Andere Eingaben brechen die laufende Rechnung ab. Ohne Rechnen im Hintergrund
    /// ([`AppState::background_on`]) steht das Ergebnis sofort fest.
    pub(crate) fn ask(
        &mut self,
        state: &AppState,
        key: &Key,
        editing: Option<FeatureId>,
    ) -> Option<Result<Vec<BodyRef>, FeatureError>> {
        if !state.background_on {
            return Some(extrude_touched_bodies(&state.document, &key.0, editing));
        }
        let mut wait = Duration::ZERO;
        if self.run.as_ref().is_none_or(|r| r.key != *key) {
            self.clear();
            let flag = Arc::new(AtomicBool::new(false));
            let stop = Stop(Arc::clone(&flag));
            let (doc, kind, held) = (state.document.clone(), key.0.clone(), background::held());
            let job = Job::spawn(move |_| {
                held(&flag);
                with_cancel(&flag, || extrude_touched_bodies(&doc, &kind, editing))
            });
            self.run = Some(Run {
                key: key.clone(),
                job,
                _stop: stop,
            });
            wait = PATIENCE;
        }
        let done = match self.run.as_ref()?.job.wait_for(wait) {
            Poll::Pending => return None,
            Poll::Ready(done) => done,
            Poll::Lost => Err(FeatureError::Cancelled),
        };
        self.run = None;
        Some(done)
    }

    /// Die Eingaben haben sich geändert oder brauchen keine Rechnung mehr.
    pub(crate) fn clear(&mut self) {
        *self = TouchProbe::default();
    }

    /// Die Körper stehen fest: Eine Rechnung zu inzwischen verworfenen Eingaben endet.
    pub(crate) fn settled(&mut self) {
        self.run = None;
    }

    pub(crate) fn pending(&self) -> bool {
        self.run.is_some()
    }

    /// Verschiebt „OK“, bis die Körper feststehen; `false`, wenn nichts mehr läuft.
    pub(crate) fn defer_confirm(&mut self) -> bool {
        self.confirm = self.pending();
        self.confirm
    }

    /// Ist ein verschobenes „OK“ jetzt dran?
    pub(crate) fn take_confirm(&mut self) -> bool {
        !self.pending() && std::mem::take(&mut self.confirm)
    }

    /// Wartet ein „OK“ auf die Körper, steht „Wird berechnet …“ mit „Abbrechen“ da wie bei einem
    /// laufenden Befehl; „Abbrechen“ und Esc nehmen nur das „OK“ zurück. Vor dem Fenster aufrufen,
    /// damit Esc es nicht schließt.
    pub(crate) fn show_waiting(&mut self, ctx: &egui::Context) {
        if !self.confirm || !self.pending() {
            return;
        }
        let esc =
            |i: &mut egui::InputState| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape);
        let mut stop = !crate::viewport::typing(ctx) && ctx.input_mut(esc);
        background::banner(ctx, &tr!("background-running"), || stop = true);
        self.confirm = !stop;
    }

    /// Verlangt das nächste Bild, solange gerechnet wird.
    pub(crate) fn request_frames(&self, ctx: &egui::Context) {
        if self.pending() {
            ctx.request_repaint_after(Duration::from_millis(50));
        }
    }
}

/// Eine Kopie des Fensters rechnet selbst.
impl Clone for TouchProbe {
    fn clone(&self) -> TouchProbe {
        TouchProbe::default()
    }
}

/// Die Rechnung gehört nicht zu den Eingaben des Fensters.
impl PartialEq for TouchProbe {
    fn eq(&self, _: &TouchProbe) -> bool {
        true
    }
}

impl std::fmt::Debug for TouchProbe {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TouchProbe")
            .field("pending", &self.pending())
            .field("confirm", &self.confirm)
            .finish()
    }
}
