//! Vorbau von Verbund-Körpern im Hintergrund (Plug-in-Schnittstelle 1.1, Task 13, Vorschlag A).
//!
//! Die Dokumente der Oberfläche stellen den Bau von Verbund-Körpern zurück
//! ([`planora_feature::Document::set_defer_compound_builds`]): Ein Neuberechnen, das einen
//! Verbund bauen müsste (Öffnen, Rückgängig/Wiederholen, ein Befehl), endet davor. Jedes Bild
//! startet hier für solche Bauten einen Auftrag mit Fortschritt; das Fenster „Verbund-Körper
//! werden berechnet“ sperrt die Bedienung und bietet „Abbrechen“ (und Esc). Fertige Körper gehen
//! als Vorbau ins Dokument, das danach schnell neu rechnet.
//!
//! Abbruch: Hat ein Befehl den Bau ausgelöst (seine Änderung ist noch kein Schritt), wird er
//! zurückgenommen: kein Schritt, das Dokument wie vorher. Sonst (Öffnen, Rückgängig,
//! Wiederholen) bleibt das Dokument gültig, und die Verbund-Features zeigen „Berechnung
//! abgebrochen“.

use crate::jobs::{Job, Poll};
use crate::workspace::DocTab;
use planora_exchange::Progress;
use planora_feature::{CompoundBuild, PrebuiltBodies, Snapshot, prebuild_compounds};
use planora_i18n::tr;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// Ein laufender Vorbau eines Tabs.
pub struct Run {
    job: Job<PrebuiltBodies>,
    cancel: Arc<AtomicBool>,
    builds: Vec<CompoundBuild>,
    /// Der Stand vor dem Befehl, der den Bau ausgelöst hat (`None`: kein Befehl).
    rollback: Option<Snapshot>,
}

impl Run {
    /// Startet den Bau von `builds`; `repaint` läuft nach jedem fertigen Schritt und am Ende.
    pub fn start(
        builds: Vec<CompoundBuild>,
        rollback: Option<Snapshot>,
        repaint: impl Fn() + Send + Sync + 'static,
    ) -> Run {
        let cancel = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&cancel);
        let total: usize = builds.iter().map(|b| b.recipe.steps.len()).sum();
        let work = builds.clone();
        let repaint = Arc::new(repaint);
        let step_repaint = Arc::clone(&repaint);
        // Nur für Prüfungen: ein künstlich langer Bau gilt auch im Hintergrund.
        let delay = planora_compound::step_delay_for_tests();
        let job = Job::spawn_notify(
            Arc::new(Progress::new()),
            move || repaint(),
            move |progress| {
                let _delay = delay.map(planora_compound::delay_steps_for_tests);
                progress.set_total(total.max(1) as u64);
                prebuild_compounds(work, &flag, &mut || {
                    progress.advance(1);
                    step_repaint();
                })
            },
        );
        Run {
            job,
            cancel,
            builds,
            rollback,
        }
    }

    /// Anteil der fertigen Schritte (0 bis 1).
    pub fn fraction(&self) -> f32 {
        self.job.fraction()
    }

    /// Wie viele Verbund-Körper gebaut werden.
    pub fn count(&self) -> usize {
        self.builds.len()
    }

    /// Bricht den Bau ab (mitten in einem Booleschen Schritt oder zwischen den Schritten).
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
        self.job.cancel();
    }

    /// Hat ein Befehl den Bau ausgelöst?
    pub fn from_command(&self) -> bool {
        self.rollback.is_some()
    }
}

impl Drop for Run {
    /// Ein verworfener Auftrag (Tab geschlossen) endet im Hintergrund beim nächsten Prüfen.
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

/// Startet und erledigt die Vorbauten eines Tabs (einmal je Bild, vor den Schritten für
/// Rückgängig). `true`, wenn sich das Dokument geändert hat.
pub fn serve(tab: &mut DocTab, repaint: impl Fn() + Send + Sync + 'static) -> bool {
    let Some(run) = &tab.compound_build else {
        let builds = tab.state.document.pending_compound_builds();
        if !builds.is_empty() {
            // Ist die Änderung noch kein Schritt, hat ein Befehl den Bau ausgelöst.
            let rollback = tab
                .command_pending()
                .then(|| tab.history().current().clone());
            tab.compound_build = Some(Run::start(builds, rollback, repaint));
        }
        return false;
    };
    let result = match run.job.poll() {
        Poll::Pending => return false,
        // Abbrechen gilt, auch wenn der Bau inzwischen fertig wurde.
        Poll::Ready(_) if run.cancel.load(Ordering::Relaxed) => {
            PrebuiltBodies::cancelled(&run.builds)
        }
        Poll::Ready(p) => p,
        // Der Bau endete ohne Ergebnis (Panik): wie abgebrochen.
        Poll::Lost => PrebuiltBodies::cancelled(&run.builds),
    };
    let Some(run) = tab.compound_build.take() else {
        return false;
    };
    finish(tab, run, result);
    true
}

/// Übernimmt das Ergebnis eines Vorbaus (siehe Moduldoku für den Abbruch).
fn finish(tab: &mut DocTab, mut run: Run, result: PrebuiltBodies) {
    let cancelled = !result.cancelled_ids().is_empty();
    if cancelled && let Some(before) = run.rollback.take() {
        // Ein Befehl = ein Schritt; ein abgebrochener hinterlässt nichts.
        tab.rollback_command(before);
        tab.state.info = Some(tr!("compound-build-command-cancelled"));
        return;
    }
    tab.state.document.finish_compound_builds(result);
    tab.state.refresh_after_build();
}

/// Das Fenster eines laufenden Vorbaus: Fortschritt, „Abbrechen“ und Esc. Sperrt die übrige
/// Bedienung wie die Sperre vor dem Neustart des Programms.
pub fn show(ctx: &egui::Context, run: &Run) {
    let mut stop = false;
    egui::Modal::new(egui::Id::unique("planora_compound_build")).show(ctx, |ui| {
        ui.set_min_width(320.0);
        ui.label(tr!("compound-build-running", n = run.count()));
        ui.add(egui::ProgressBar::new(run.fraction()).show_percentage());
        ui.add_space(4.0);
        ui.weak(if run.from_command() {
            tr!("compound-build-hint-command")
        } else {
            tr!("compound-build-hint")
        });
        ui.add_space(4.0);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.button(tr!("common-cancel")).clicked() {
                stop = true;
            }
        });
        if crate::dialog::escape_pressed(ui, true) {
            stop = true;
        }
    });
    if stop {
        run.cancel();
    }
    // Der Fortschritt kommt aus dem Hintergrund: regelmäßig neu zeichnen.
    ctx.request_repaint_after(std::time::Duration::from_millis(100));
}
