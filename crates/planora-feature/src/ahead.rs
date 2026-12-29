//! Vorausrechnen: Dieselbe Neuberechnung läuft zuerst auf einer Kopie in einem Arbeitsthread und
//! danach am richtigen Dokument, das die fertigen Ergebnisse nur noch übernimmt (Entwurf
//! `2026-12-29-rechnen-im-hintergrund-design.md`).
//!
//! Neuberechnen hängt nur vom Dokument ab. Ein Ergebnis gilt darum genau dann, wenn das Dokument
//! am Anfang der Rechnung dasselbe war: gleiches Modell und gleiche Versionen ([`Start`]).
//! Skizzen zählen dabei nach ihrem Inhalt: Ein Befehl, der seine Skizze selbst anlegt, gibt ihr in
//! jedem Lauf einen neuen Stand. Passt es nicht, rechnet das Dokument selbst; ein veraltetes Ergebnis kommt so nie hinein.
//!
//! Beides gilt je Thread und nur für die Dauer eines Aufrufs. So erreicht es auch Rechnungen tief
//! in einem Befehl (Rückgängig baut ein neues Dokument), ohne dass jede Stelle davon weiß.

use crate::error::FeatureError;
use crate::model::{Document, Feature, FeatureId};
use crate::recompute::RecomputeReport;
use crate::snapshot::Snapshot;
use planora_sketch::Sketch;
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// Der Stand eines Dokuments am Anfang einer Neuberechnung.
struct Start {
    model: Snapshot,
    next_version: u64,
    /// Version und Ergebnisstand je Schritt.
    versions: Vec<(u64, u64)>,
    rewire_after: Option<FeatureId>,
    chord_tolerance: f64,
}

impl Start {
    fn of(doc: &Document) -> Start {
        Start {
            model: doc.snapshot(),
            next_version: doc.next_version,
            versions: versions(doc).collect(),
            rewire_after: doc.rewire_after,
            chord_tolerance: doc.chord_tolerance,
        }
    }

    fn fits(&self, doc: &Document) -> bool {
        // Das Billige zuerst.
        self.next_version == doc.next_version
            && self.rewire_after == doc.rewire_after
            && self.chord_tolerance == doc.chord_tolerance
            && self.versions.iter().copied().eq(versions(doc))
            && self.model.same_model_rebuilt(&doc.snapshot())
    }
}

fn versions(doc: &Document) -> impl Iterator<Item = (u64, u64)> + '_ {
    let result = |f: &Feature| f.result.as_ref().map_or(0, |r| r.result_version);
    doc.features.iter().map(move |f| (f.version, result(f)))
}

/// Eine fertige Neuberechnung: was sie vorfand und was sie am Dokument geändert hat.
struct Run {
    start: Start,
    features: Vec<Feature>,
    next_version: u64,
    carried_sketches: HashMap<FeatureId, Sketch>,
    pending: Vec<FeatureId>,
    report: RecomputeReport,
}

/// Die Neuberechnungen eines vorausgerechneten Befehls.
#[derive(Default)]
pub struct Ahead {
    runs: Vec<Run>,
}

impl Ahead {
    /// Wie viele Neuberechnungen fertig vorliegen.
    pub fn len(&self) -> usize {
        self.runs.len()
    }

    pub fn is_empty(&self) -> bool {
        self.runs.is_empty()
    }
}

#[derive(Default)]
enum Mode {
    #[default]
    Off,
    Record(Ahead, Arc<AtomicBool>),
    /// Mit der Angabe, ob das Dokument eine Rechnung doch selbst machen musste.
    Replay(Ahead, bool),
}

thread_local! {
    static MODE: RefCell<Mode> = const { RefCell::new(Mode::Off) };
}

/// Setzt den Zustand zurück, auch wenn die Arbeit mit einer Panik endet.
struct Reset;

impl Drop for Reset {
    fn drop(&mut self) {
        MODE.with(|m| m.take());
    }
}

/// Führt `work` aus und hält jede Neuberechnung fest. Ist `cancel` gesetzt, endet die Rechnung
/// beim nächsten Schritt oder mitten in einer Booleschen Operation, und es gibt kein Ergebnis.
pub fn record<R>(cancel: &Arc<AtomicBool>, work: impl FnOnce() -> R) -> Option<(R, Ahead)> {
    MODE.with(|m| m.replace(Mode::Record(Ahead::default(), Arc::clone(cancel))));
    let reset = Reset;
    let out = planora_kernel::boolean::with_cancel(cancel, work);
    let mode = MODE.with(|m| m.take());
    drop(reset);
    match mode {
        Mode::Record(ahead, _) if !cancel.load(Ordering::Relaxed) => Some((out, ahead)),
        _ => None,
    }
}

/// Führt `work` aus; Neuberechnungen, die `ahead` schon kennt, übernehmen ihr Ergebnis.
pub fn replay<R>(ahead: Ahead, work: impl FnOnce() -> R) -> R {
    MODE.with(|m| m.replace(Mode::Replay(ahead, false)));
    let _reset = Reset;
    work()
}

/// Läuft [`replay`], und stammt bisher jedes Ergebnis aus dem Vorausrechnen? Dann gelten auch die
/// Ergebnisstände ([`Document::result_version`]) der Kopie für das Dokument.
pub fn all_taken_over() -> bool {
    MODE.with(|m| matches!(&*m.borrow(), Mode::Replay(_, false)))
}

/// Eine begonnene Aufzeichnung ([`begin`]).
pub(crate) struct Recording(Start);

/// Beginnt die Aufzeichnung einer Neuberechnung, wenn dieser Thread vorausrechnet.
pub(crate) fn begin(doc: &Document) -> Option<Recording> {
    let on = MODE.with(|m| matches!(&*m.borrow(), Mode::Record(..)));
    on.then(|| Recording(Start::of(doc)))
}

pub(crate) fn finish(recording: Option<Recording>, doc: &Document, report: &RecomputeReport) {
    let Some(Recording(start)) = recording else {
        return;
    };
    MODE.with(|m| {
        if let Mode::Record(ahead, _) = &mut *m.borrow_mut() {
            ahead.runs.push(Run {
                start,
                features: doc.features.clone(),
                next_version: doc.next_version,
                carried_sketches: doc.carried_sketches.clone(),
                pending: doc.compound_builds.pending.clone(),
                report: report.clone(),
            });
        }
    });
}

/// Hat der Nutzer das Vorausrechnen in diesem Thread abgebrochen?
pub(crate) fn cancelled() -> Result<(), FeatureError> {
    let stop = MODE.with(|m| match &*m.borrow() {
        Mode::Record(_, cancel) => cancel.load(Ordering::Relaxed),
        _ => false,
    });
    if stop {
        Err(FeatureError::Cancelled)
    } else {
        Ok(())
    }
}

/// Übernimmt die fertige Neuberechnung, die genau zum Stand von `doc` passt.
pub(crate) fn adopt(doc: &mut Document) -> Option<RecomputeReport> {
    let run = MODE.with(|m| match &mut *m.borrow_mut() {
        Mode::Replay(ahead, missed) => {
            let n = ahead.runs.iter().position(|r| r.start.fits(doc));
            *missed |= n.is_none();
            Some(ahead.runs.remove(n?))
        }
        _ => None,
    })?;
    doc.features = run.features;
    doc.next_version = run.next_version;
    doc.carried_sketches = run.carried_sketches;
    doc.compound_builds.pending = run.pending;
    if run.report.deferred.is_empty() {
        doc.compound_builds.prebuilt.clear();
        doc.compound_builds.cancelled.clear();
    }
    Some(run.report)
}
