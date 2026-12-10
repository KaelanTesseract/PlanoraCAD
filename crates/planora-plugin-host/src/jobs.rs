//! Hintergrund-Aufgaben (Vertrag 0.5, `job`): Jobs laufen als eigene Instanzen derselben
//! übersetzten Komponente, je Job in einem eigenen Faden (`plugin-job-<plugin>-<id>`).
//!
//! - **Start** nur in schreibenden Aufrufen ([`crate::PluginHost`] prüft über das Postfach): Ids je
//!   Plug-in fortlaufend ab 1, höchstens [`MAX_RUNNING`] laufen, bis zu [`MAX_QUEUED`] warten
//!   (sonst [`TOO_MANY_JOBS`]). Ein wartender Job startet, sobald einer endet.
//! - **Ausführen:** frische Instanz mit eigenem `Store`, Speicher auf dem gemeinsamen
//!   [`Speicherkonto`] des Plug-ins (reicht schon der Anfangsspeicher nicht: `crashed`), kein
//!   `init`, keine Frist. Der Job darf nur `log`, `i18n`, `job-ctx`, `files` lesend (über
//!   [`JobFiles`]), `data` (der [`Datenordner`] der Instanz) und die Uhr; alles andere ergibt
//!   [`NOT_IN_JOB`] bzw. wird ignoriert und protokolliert ([`JobHost`]).
//! - **Abbrechen:** [`JobSignal::cancel`]; ist der Job nach [`CANCEL_GRACE`] nicht zurück, endet er
//!   hart (über die Epochen-Frist seines `Store`s).
//! - **Ende:** Der Faden schickt das Ergebnis über einen Kanal; [`Jobs::poll`] holt es im
//!   Oberflächen-Thread ab. Ein Absturz des Jobs ist kein Ausfall des Plug-ins.
//! - **Ende des Plug-ins:** [`Jobs::kill_all`] beendet alle hart, leert die Schlange und verwirft
//!   jedes Ergebnis.
//!
//! Die Fäden der Jobs berühren nie Zustand des Oberflächen-Threads: Fortschritt und Ende gehen
//! über den Kanal, Protokollzeilen ins Postfach (kurz gesperrt).

use crate::canvas::CanvasCall;
use crate::data::Datenordner;
use crate::manifest::Manifest;
use crate::runtime::{
    self, Area, BodyInfo, BodyProps, BodyRecipe, Component, CompoundRecipe, Dialog, Engine,
    FileFilter, FileMode, HostCalls, JobId, JobSignal, Level, PluginError, Profile, Right, Section,
    SketchInfo, Speicherkonto, StatusText, Watch,
};
use crate::services::{DocState, MAX_BYTES, check_rel_path, check_size, unavailable};
use crate::{HostEvent, MAX_FOLDER_ENTRIES, Mailbox, check_file_path, clip, lock};
use planora_i18n::tr;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::mpsc::{Receiver, Sender};
use std::sync::{Arc, Mutex, Weak};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// Höchstens so viele Jobs eines Plug-ins laufen gleichzeitig.
pub const MAX_RUNNING: usize = 4;
/// Höchstens so viele Jobs eines Plug-ins warten auf einen Platz.
pub const MAX_QUEUED: usize = 16;
/// Höchstens so viele Jobs eines Plug-ins sind gestartet, aber noch nicht an `on-job` zugestellt
/// (laufend, wartend oder fertig mit wartendem Ergebnis, auch `cancelled`); darüber antwortet
/// `start` mit `too-many-jobs`. Ergebnisse warten, solange das Programm nicht zustellen darf (ein
/// langer Schritt ist offen, das Tab ist gesperrt): so füllt auch Starten und Abbrechen in einer
/// Schleife den Speicher nicht.
pub const MAX_UNDELIVERED: usize = 64;
/// Die Eingaben aller wartenden und laufenden Jobs eines Plug-ins zusammen höchstens so viele
/// Bytes (256 MiB); sie liegen im Speicher des Programms, außerhalb von `memory-mb`.
pub const MAX_JOB_INPUT: usize = 256 << 20;
/// So lange darf ein abgebrochener Job noch selbst enden, dann endet er hart.
pub const CANCEL_GRACE: Duration = Duration::from_secs(2);
// Die festen Kennungen stehen in `codes`; hier bleibt der alte Pfad.
pub use crate::codes::{NO_DOCUMENT, NOT_IN_JOB, TOO_MANY_JOBS};
/// So lange wartet das Ende des Plug-ins höchstens auf die Fäden seiner Jobs (sie enden nach dem
/// harten Abbruch binnen weniger Takte; wer in einem langen Programmdienst steckt, endet allein).
const KILL_WAIT: Duration = Duration::from_secs(1);

/// Lesender Zugriff eines Jobs auf die Dateigriffe seines Plug-ins (die App stellt ihn,
/// [`crate::PluginHost::set_job_files`]). Wird aus den Fäden der Jobs gerufen.
pub trait JobFiles: Send + Sync {
    fn size(&self, plugin: &str, h: u64) -> Result<u64, String>;
    fn read_at(&self, plugin: &str, h: u64, offset: u64, len: u32) -> Result<Vec<u8>, String>;
    fn read(&self, plugin: &str, h: u64) -> Result<Vec<u8>, String>;
}

/// Die Dateien für Jobs, geteilt zwischen Host und allen Instanzen (auch nachträglich gesetzt).
pub(crate) type SharedJobFiles = Arc<Mutex<Option<Arc<dyn JobFiles>>>>;

/// Was zu einem Start gehört.
pub struct JobStart {
    pub kind: String,
    pub input: Vec<u8>,
    /// Der Text der Statuszeile, schon übersetzt.
    pub label: String,
    pub watch: Watch,
    /// Kennung und Stand des aktiven Dokuments beim Start (ohne Dokument `None`).
    pub started: Option<DocState>,
}

/// Wie ein Job ausging (für `on-job`).
#[derive(Clone, Debug, PartialEq)]
pub enum JobOutcome {
    Done(Vec<u8>),
    Failed(String),
    Cancelled,
    Crashed(String),
    Stale,
}

impl JobOutcome {
    /// Die Fassung des Vertrags.
    pub(crate) fn to_wit(&self) -> runtime::JobOutcome {
        match self {
            JobOutcome::Done(b) => runtime::JobOutcome::Done(b.clone()),
            JobOutcome::Failed(e) => runtime::JobOutcome::Failed(e.clone()),
            JobOutcome::Cancelled => runtime::JobOutcome::Cancelled,
            JobOutcome::Crashed(e) => runtime::JobOutcome::Crashed(e.clone()),
            JobOutcome::Stale => runtime::JobOutcome::Stale,
        }
    }
}

/// Ein fertiger Job, der auf die Zustellung wartet.
#[derive(Clone, Debug, PartialEq)]
pub struct FinishedJob {
    pub plugin: String,
    /// Die Instanz (Generation), die den Job gestartet hat; nur sie bekommt `on-job`.
    pub generation: u64,
    pub id: u64,
    pub watch: Watch,
    pub started: Option<DocState>,
    pub outcome: JobOutcome,
}

/// Was ein Job-Faden braucht (je Instanz einmal, beim Start des Plug-ins angelegt).
pub(crate) struct Basis {
    pub engine: Arc<Engine>,
    pub component: Component,
    pub manifest: Manifest,
    /// Die Generation der Instanz (für [`FinishedJob::generation`]).
    pub generation: u64,
    pub languages: BTreeMap<String, String>,
    pub konto: Arc<Speicherkonto>,
    pub data: Option<Arc<Datenordner>>,
    pub files: SharedJobFiles,
    /// Für Protokoll und Griffe; schwach, damit Postfach und Jobs sich nicht gegenseitig halten.
    pub mailbox: Weak<Mutex<Mailbox>>,
}

/// Nachricht eines Job-Fadens.
enum Nachricht {
    Fortschritt { id: u64, fraction: Option<f32> },
    Ende { id: u64, outcome: JobOutcome },
}

/// Was [`Jobs::poll`] meldet.
pub(crate) enum Meldung {
    /// Balken zeigen oder erneuern.
    Fortschritt {
        id: u64,
        label: String,
        fraction: Option<f32>,
        queued: bool,
    },
    /// Der Job ist zu Ende.
    Ende(FinishedJob),
}

/// Angaben eines Jobs, die bis zum Ende bleiben.
struct Meta {
    label: String,
    watch: Watch,
    started: Option<DocState>,
}

struct Laufend {
    id: u64,
    /// Bytes der Eingabe (zählen bis zum Abholen des Endes zu [`MAX_JOB_INPUT`]).
    eingabe: usize,
    signal: Arc<JobSignal>,
    faden: Option<JoinHandle<()>>,
    meta: Meta,
}

struct Wartend {
    id: u64,
    kind: String,
    input: Vec<u8>,
    language: String,
    meta: Meta,
}

#[derive(Default)]
struct Inner {
    /// Die letzte vergebene Id (die erste ist 1).
    last_id: u64,
    laufend: Vec<Laufend>,
    wartend: VecDeque<Wartend>,
    /// Ohne Faden beendet (abgebrochen, bevor sie liefen; Faden nicht startbar).
    fertig: Vec<FinishedJob>,
    /// Die Ids der Jobs, deren Ende schon gemeldet, deren Ergebnis aber noch nicht an `on-job`
    /// zugestellt ist ([`Jobs::delivered`]); sie zählen bei [`MAX_UNDELIVERED`] mit.
    zuzustellen: BTreeSet<u64>,
    /// Das Plug-in ist zu Ende: nichts startet mehr, nichts wird mehr gemeldet.
    ende: bool,
}

/// Die Jobs einer Instanz (im Postfach; endet die Instanz, endet alles hier).
pub(crate) struct Jobs {
    basis: Arc<Basis>,
    inner: Mutex<Inner>,
    tx: Sender<Nachricht>,
    rx: Mutex<Receiver<Nachricht>>,
}

impl Jobs {
    pub fn new(basis: Basis) -> Jobs {
        let (tx, rx) = std::sync::mpsc::channel();
        Jobs {
            basis: Arc::new(basis),
            inner: Mutex::new(Inner::default()),
            tx,
            rx: Mutex::new(rx),
        }
    }

    fn plugin(&self) -> &str {
        &self.basis.manifest.id
    }

    /// Startet einen Job oder reiht ihn ein: (Id, wartet er?).
    pub fn start(&self, js: JobStart, language: &str) -> Result<(u64, bool), String> {
        let mut inner = lock(&self.inner);
        if inner.ende {
            return Err(unavailable());
        }
        if inner.laufend.len() + inner.wartend.len() >= MAX_RUNNING + MAX_QUEUED {
            return Err(TOO_MANY_JOBS.to_string());
        }
        // Gegendruck: zu viele Ergebnisse warten noch auf die Zustellung.
        let offen = inner.laufend.len()
            + inner.wartend.len()
            + inner.fertig.len()
            + inner.zuzustellen.len();
        if offen >= MAX_UNDELIVERED {
            return Err(TOO_MANY_JOBS.to_string());
        }
        // Die Eingaben liegen im Programm (nicht auf `memory-mb`): zusammen gedeckelt.
        let belegt: usize = inner.laufend.iter().map(|l| l.eingabe).sum::<usize>()
            + inner.wartend.iter().map(|w| w.input.len()).sum::<usize>();
        if belegt.saturating_add(js.input.len()) > MAX_JOB_INPUT {
            return Err(TOO_MANY_JOBS.to_string());
        }
        inner.last_id += 1;
        let w = Wartend {
            id: inner.last_id,
            kind: js.kind,
            input: js.input,
            language: language.to_string(),
            meta: Meta {
                label: js.label,
                watch: js.watch,
                started: js.started,
            },
        };
        let id = w.id;
        if inner.laufend.len() < MAX_RUNNING {
            self.spawn(&mut inner, w);
            Ok((id, false))
        } else {
            inner.wartend.push_back(w);
            Ok((id, true))
        }
    }

    /// Startet den Faden für `w`; scheitert das, endet der Job mit `crashed`.
    fn spawn(&self, inner: &mut Inner, w: Wartend) {
        let signal = JobSignal::new();
        let basis = Arc::clone(&self.basis);
        let tx = self.tx.clone();
        let sig = Arc::clone(&signal);
        let (id, kind, input, language) = (w.id, w.kind, w.input, w.language);
        let eingabe = input.len();
        let spawned = std::thread::Builder::new()
            .name(format!("plugin-job-{}-{id}", self.plugin()))
            .spawn(move || ausfuehren(&basis, id, &kind, input, &language, &sig, &tx));
        match spawned {
            Ok(faden) => inner.laufend.push(Laufend {
                id,
                eingabe,
                signal,
                faden: Some(faden),
                meta: w.meta,
            }),
            Err(e) => inner.fertig.push(FinishedJob {
                plugin: self.plugin().to_string(),
                generation: self.basis.generation,
                id,
                watch: w.meta.watch,
                started: w.meta.started,
                outcome: JobOutcome::Crashed(tr!(
                    "plugin-job-thread-failed",
                    error = e.to_string()
                )),
            }),
        }
    }

    /// Das Ergebnis des Jobs `id` ist an `on-job` zugestellt: es zählt nicht mehr bei
    /// [`MAX_UNDELIVERED`].
    pub fn delivered(&self, id: u64) {
        lock(&self.inner).zuzustellen.remove(&id);
    }

    /// Bricht den Job `id` ab: ein laufender bekommt das Merkmal (hart nach [`CANCEL_GRACE`]),
    /// ein wartender endet sofort mit `cancelled`. Unbekannte Ids: nichts.
    pub fn cancel(&self, id: u64) {
        let mut inner = lock(&self.inner);
        if let Some(l) = inner.laufend.iter().find(|l| l.id == id) {
            l.signal.cancel();
            return;
        }
        if let Some(pos) = inner.wartend.iter().position(|w| w.id == id) {
            let w = inner
                .wartend
                .remove(pos)
                .expect("Position aus der Schlange");
            let plugin = self.plugin().to_string();
            inner.fertig.push(FinishedJob {
                plugin,
                generation: self.basis.generation,
                id,
                watch: w.meta.watch,
                started: w.meta.started,
                outcome: JobOutcome::Cancelled,
            });
        }
    }

    /// Holt Fortschritt und Enden ab (Oberflächen-Thread) und startet wartende Jobs auf frei
    /// gewordenen Plätzen. Je Job höchstens ein Fortschritt (der jüngste).
    pub fn poll(&self) -> Vec<Meldung> {
        let nachrichten: Vec<Nachricht> = lock(&self.rx).try_iter().collect();
        let mut inner = lock(&self.inner);
        if inner.ende {
            return Vec::new();
        }
        let mut out = Vec::new();
        let mut fortschritt: Vec<(u64, Option<f32>)> = Vec::new();
        for n in nachrichten {
            match n {
                Nachricht::Fortschritt { id, fraction } => {
                    match fortschritt.iter_mut().find(|(i, _)| *i == id) {
                        Some(f) => f.1 = fraction,
                        None => fortschritt.push((id, fraction)),
                    }
                }
                Nachricht::Ende { id, outcome } => {
                    let Some(pos) = inner.laufend.iter().position(|l| l.id == id) else {
                        continue;
                    };
                    let mut l = inner.laufend.remove(pos);
                    // Der Faden hat sein Ergebnis eben geschickt und endet gleich.
                    if let Some(f) = l.faden.take() {
                        let _ = f.join();
                    }
                    fortschritt.retain(|(i, _)| *i != id);
                    // „Abbrechen“ kam nach dem Ende des Fadens, aber vor diesem Abholen: es gilt
                    // der Abbruch (wie in [`ausgang`]), das Ergebnis verfällt.
                    let outcome = if l.signal.cancelled() {
                        JobOutcome::Cancelled
                    } else {
                        outcome
                    };
                    inner.zuzustellen.insert(id);
                    out.push(Meldung::Ende(FinishedJob {
                        plugin: self.plugin().to_string(),
                        generation: self.basis.generation,
                        id,
                        watch: l.meta.watch,
                        started: l.meta.started,
                        outcome,
                    }));
                }
            }
        }
        for (id, fraction) in fortschritt {
            if let Some(l) = inner.laufend.iter().find(|l| l.id == id) {
                out.push(Meldung::Fortschritt {
                    id,
                    label: l.meta.label.clone(),
                    fraction,
                    queued: false,
                });
            }
        }
        let fertig = std::mem::take(&mut inner.fertig);
        inner.zuzustellen.extend(fertig.iter().map(|f| f.id));
        out.extend(fertig.into_iter().map(Meldung::Ende));
        while inner.laufend.len() < MAX_RUNNING {
            let Some(w) = inner.wartend.pop_front() else {
                break;
            };
            let (id, label) = (w.id, w.meta.label.clone());
            self.spawn(&mut inner, w);
            if inner.laufend.iter().any(|l| l.id == id) {
                out.push(Meldung::Fortschritt {
                    id,
                    label,
                    fraction: None,
                    queued: false,
                });
            }
        }
        let fertig = std::mem::take(&mut inner.fertig);
        inner.zuzustellen.extend(fertig.iter().map(|f| f.id));
        out.extend(fertig.into_iter().map(Meldung::Ende));
        out
    }

    /// Gibt es laufende, wartende oder ohne Faden beendete Jobs, oder liegt eine Nachricht
    /// eines Fadens bereit? Dann muss das Programm weiter `poll` rufen.
    pub fn busy(&self) -> bool {
        let inner = lock(&self.inner);
        !inner.ende
            && (!inner.laufend.is_empty() || !inner.wartend.is_empty() || !inner.fertig.is_empty())
    }

    /// Das Plug-in endet: alle Jobs hart beenden, die Schlange leeren, Ergebnisse verwerfen.
    /// Wartet höchstens [`KILL_WAIT`] auf die Fäden. Gibt die Ids aller beendeten Jobs zurück
    /// (für die Statuszeile) und ob alle Fäden in der Zeit endeten (sonst laufen sie allein zu
    /// Ende; ihr Ergebnis verfällt).
    pub fn kill_all(&self) -> (Vec<u64>, bool) {
        let (ids, faeden) = {
            let mut inner = lock(&self.inner);
            inner.ende = true;
            let mut ids: Vec<u64> = inner.laufend.iter().map(|l| l.id).collect();
            ids.extend(inner.wartend.iter().map(|w| w.id));
            ids.extend(inner.fertig.iter().map(|f| f.id));
            inner.wartend.clear();
            inner.fertig.clear();
            for l in &inner.laufend {
                l.signal.kill();
            }
            let faeden: Vec<JoinHandle<()>> = inner
                .laufend
                .drain(..)
                .filter_map(|mut l| l.faden.take())
                .collect();
            (ids, faeden)
        };
        let bis = Instant::now() + KILL_WAIT;
        let mut alle = true;
        for f in faeden {
            while !f.is_finished() && Instant::now() < bis {
                std::thread::sleep(Duration::from_millis(2));
            }
            if f.is_finished() {
                let _ = f.join();
            } else {
                alle = false;
            }
        }
        // Was die Fäden noch geschickt haben, verfällt.
        let _ = lock(&self.rx).try_iter().count();
        (ids, alle)
    }
}

impl Drop for Jobs {
    /// Ohne `kill_all` (etwa ein verworfener Start): die Fäden enden trotzdem hart.
    fn drop(&mut self) {
        let inner = lock(&self.inner);
        for l in &inner.laufend {
            l.signal.kill();
        }
    }
}

/// Im Job-Faden: Instanz anlegen, `run-job`, Instanz fallen lassen (Speicher zurück aufs
/// Konto), dann das Ergebnis schicken.
fn ausfuehren(
    basis: &Arc<Basis>,
    id: u64,
    kind: &str,
    input: Vec<u8>,
    language: &str,
    signal: &Arc<JobSignal>,
    tx: &Sender<Nachricht>,
) {
    // Endet der Faden mit einer Panik (ein Fehler im Programm), meldet der Wächter das Ende
    // trotzdem: sonst bliebe der Platz belegt und der Balken stehen.
    let mut waechter = Waechter {
        tx: tx.clone(),
        data: basis.data.clone(),
        signal: Arc::clone(signal),
        id,
        gemeldet: false,
    };
    let host = JobHost {
        basis: Arc::clone(basis),
        signal: Arc::clone(signal),
        tx: tx.clone(),
        id,
    };
    let r = basis
        .engine
        .instantiate_job(
            &basis.manifest,
            &basis.component,
            &basis.languages,
            language,
            Arc::clone(&basis.konto),
            Box::new(host),
            Arc::clone(signal),
        )
        .and_then(|mut inst| {
            let input = input;
            inst.run_job(kind, &input)
        });
    let outcome = ausgang(r, signal);
    // Die Job-Instanz ist fort: was sie angehängt und nicht abgeschlossen hat, verfällt (vor der
    // Meldung, damit ein danach gestarteter Schreiber nie an die halbe Datei anhängt).
    waechter.anhaenge_verwerfen();
    waechter.gemeldet = true;
    let _ = tx.send(Nachricht::Ende { id, outcome });
}

/// Meldet das Ende eines Jobs, dessen Faden ohne Ergebnis abbricht (Panik), und verwirft dabei
/// seine offenen Anhänge.
struct Waechter {
    tx: Sender<Nachricht>,
    data: Option<Arc<Datenordner>>,
    /// Ist abgebrochen worden, meldet auch eine spätere Panik `cancelled` (wie [`ausgang`]).
    signal: Arc<JobSignal>,
    id: u64,
    gemeldet: bool,
}

impl Waechter {
    /// Verwirft die offenen Anhänge dieses Jobs im Datenordner (gleich wie er endete).
    fn anhaenge_verwerfen(&self) {
        if let Some(d) = &self.data {
            d.abort_owned(self.id);
        }
    }
}

impl Drop for Waechter {
    fn drop(&mut self) {
        if !self.gemeldet {
            self.anhaenge_verwerfen();
            let outcome = if self.signal.cancelled() {
                JobOutcome::Cancelled
            } else {
                JobOutcome::Crashed(tr!("plugin-job-panicked"))
            };
            let _ = self.tx.send(Nachricht::Ende {
                id: self.id,
                outcome,
            });
        }
    }
}

/// Ordnet den Ausgang eines Jobs ein. Abgebrochen ist abgebrochen, gleich wie er endete.
fn ausgang(r: Result<Result<Vec<u8>, String>, PluginError>, signal: &JobSignal) -> JobOutcome {
    if signal.cancelled() {
        return JobOutcome::Cancelled;
    }
    match r {
        Ok(Ok(bytes)) if bytes.len() > MAX_BYTES => JobOutcome::Crashed(tr!(
            "plugin-result-too-large",
            max = (MAX_BYTES >> 20).to_string()
        )),
        Ok(Ok(bytes)) => JobOutcome::Done(bytes),
        Ok(Err(e)) => JobOutcome::Failed(clip(&e)),
        Err(PluginError::OutOfMemory) => JobOutcome::Crashed(tr!("plugin-job-out-of-memory")),
        Err(e) => JobOutcome::Crashed(clip(&e.to_string())),
    }
}

/// Die Host-Aufrufe einer Job-Instanz: was erlaubt ist, geht an Protokoll, Dateien und
/// Datenordner; alles andere ist [`NOT_IN_JOB`] oder wird ignoriert und protokolliert.
struct JobHost {
    basis: Arc<Basis>,
    signal: Arc<JobSignal>,
    tx: Sender<Nachricht>,
    id: u64,
}

impl JobHost {
    /// Eine Protokollzeile ins Postfach der Instanz (gibt es sie nicht mehr, verfällt sie).
    fn protokoll(&self, level: Level, text: &str) {
        if let Some(mb) = self.basis.mailbox.upgrade() {
            let mut mb = lock(&mb);
            let plugin = mb.plugin.clone();
            mb.event(HostEvent::Log {
                plugin,
                level,
                text: clip(text),
            });
        }
    }

    /// Ein Aufruf ohne Ergebnis, der im Job nichts tut: nur eine Protokollzeile.
    fn ignoriert(&self, call: &str) {
        self.protokoll(
            Level::Warning,
            &tr!(
                "plugin-job-call-ignored",
                call = call,
                job = self.id.to_string(),
                code = NOT_IN_JOB
            ),
        );
    }

    /// Ein Aufruf mit Ergebnis, der im Job nicht erlaubt ist.
    fn verboten<T>(&self) -> Result<T, String> {
        Err(NOT_IN_JOB.to_string())
    }

    /// Fehler, wenn der Job hart beendet ist (dann keine Platten- und Dateiarbeit mehr).
    fn lebt(&self) -> Result<(), String> {
        if self.signal.killed() {
            return Err(unavailable());
        }
        Ok(())
    }

    /// Die Dateien für Jobs, wenn der Griff dem Plug-in gehört.
    fn griff(&self, h: u64) -> Result<Arc<dyn JobFiles>, String> {
        self.lebt()?;
        let eigen = self
            .basis
            .mailbox
            .upgrade()
            .is_some_and(|mb| lock(&mb).handles.contains(&h));
        if !eigen {
            return Err(tr!("plugin-file-bad-handle"));
        }
        lock(&self.basis.files).clone().ok_or_else(unavailable)
    }

    fn data(&self) -> Result<&Datenordner, String> {
        self.lebt()?;
        self.basis.data.as_deref().ok_or_else(unavailable)
    }

    fn plugin(&self) -> &str {
        &self.basis.manifest.id
    }
}

impl HostCalls for JobHost {
    fn log(&mut self, level: Level, text: &str) {
        self.protokoll(level, text);
    }

    fn message(&mut self, _level: Level, _text: &str) {
        self.ignoriert("ui.message");
    }

    fn status(&mut self, _s: StatusText) {
        self.ignoriert("ui.status");
    }

    fn progress(&mut self, _key: &str, _label: &str, _fraction: Option<f32>) {
        self.ignoriert("ui.progress");
    }

    fn progress_done(&mut self, _key: &str) {
        self.ignoriert("ui.progress-done");
    }

    fn clipboard_write(&mut self, _text: &str) -> Result<(), String> {
        self.verboten()
    }

    fn settings_get(&self, _key: &str) -> Option<String> {
        self.ignoriert("settings.get");
        None
    }

    fn open_dialog(&mut self, _d: Dialog) -> Result<(), String> {
        self.verboten()
    }

    fn close_dialog(&mut self, _id: &str) {
        self.ignoriert("ui.close-dialog");
    }

    fn request_right(&mut self, _r: Right) -> u64 {
        self.ignoriert("rights.request");
        0
    }

    fn right_granted(&self, _r: Right) -> bool {
        self.ignoriert("rights.granted");
        false
    }

    fn net_get(&mut self, _url: &str) -> Result<u64, String> {
        self.verboten()
    }

    fn choose_file(&mut self, _mode: FileMode, _filters: Vec<FileFilter>, _suggested: &str) -> u64 {
        self.ignoriert("ui.choose-file");
        0
    }

    fn choose_file_refused(&mut self, _reason: String) -> u64 {
        self.ignoriert("ui.choose-file");
        0
    }

    fn document_get(&mut self) -> Option<Section> {
        self.ignoriert("document.get");
        None
    }

    fn document_state(&mut self) -> Option<runtime::DocState> {
        self.ignoriert("document.state");
        None
    }

    fn document_begin(
        &mut self,
        _label_key: &str,
        _text: Option<String>,
        _long: bool,
    ) -> Result<(), String> {
        self.verboten()
    }

    fn document_set(&mut self, _s: Section) -> Result<(), String> {
        self.verboten()
    }

    fn document_remove(&mut self) -> Result<(), String> {
        self.verboten()
    }

    fn document_commit(&mut self) -> Result<(), String> {
        self.verboten()
    }

    fn document_rollback(&mut self) {
        self.ignoriert("document.rollback");
    }

    // Dateigriffe: nur lesen.

    fn files_read(&mut self, handle: u64) -> Result<Vec<u8>, String> {
        let bytes = self.griff(handle)?.read(self.plugin(), handle)?;
        check_size(bytes.len())?;
        Ok(bytes)
    }

    fn files_write(&mut self, _handle: u64, _bytes: &[u8]) -> Result<(), String> {
        self.verboten()
    }

    fn files_size(&mut self, handle: u64) -> Result<u64, String> {
        self.griff(handle)?.size(self.plugin(), handle)
    }

    fn files_read_at(&mut self, handle: u64, offset: u64, len: u32) -> Result<Vec<u8>, String> {
        check_size(len as usize)?;
        let bytes = self
            .griff(handle)?
            .read_at(self.plugin(), handle, offset, len)?;
        check_size(bytes.len())?;
        Ok(bytes)
    }

    fn files_append(&mut self, _handle: u64, _bytes: &[u8]) -> Result<(), String> {
        self.verboten()
    }

    fn files_finish(&mut self, _handle: u64) -> Result<(), String> {
        self.verboten()
    }

    fn files_abort(&mut self, _handle: u64) {
        self.ignoriert("files.abort");
    }

    // Freigegebener Ordner: nicht im Job.

    fn folder_size(&mut self, _rel: &str) -> Result<u64, String> {
        self.verboten()
    }

    fn folder_read_at(&mut self, _rel: &str, _offset: u64, _len: u32) -> Result<Vec<u8>, String> {
        self.verboten()
    }

    fn folder_append(&mut self, _rel: &str, _bytes: &[u8]) -> Result<(), String> {
        self.verboten()
    }

    fn folder_finish(&mut self, _rel: &str) -> Result<(), String> {
        self.verboten()
    }

    fn folder_abort(&mut self, _rel: &str) {
        self.ignoriert("folder.abort");
    }

    fn folder_list(&mut self, _rel: &str) -> Result<Vec<String>, String> {
        self.verboten()
    }

    fn folder_read(&mut self, _rel: &str) -> Result<Vec<u8>, String> {
        self.verboten()
    }

    fn folder_write(&mut self, _rel: &str, _bytes: &[u8]) -> Result<(), String> {
        self.verboten()
    }

    // Eigener Datenordner: lesen und schreiben (wie in einem schreibenden Aufruf).

    fn data_list(&mut self, a: Area, rel: &str) -> Result<Vec<String>, String> {
        check_rel_path(rel)?;
        let names = self.data()?.list(a, rel)?;
        if names.len() > MAX_FOLDER_ENTRIES {
            return Err(tr!(
                "plugin-folder-too-many-entries",
                max = MAX_FOLDER_ENTRIES.to_string()
            ));
        }
        Ok(names)
    }

    fn data_size(&mut self, a: Area, rel: &str) -> Result<u64, String> {
        check_file_path(rel)?;
        self.data()?.size(a, rel)
    }

    fn data_read(&mut self, a: Area, rel: &str) -> Result<Vec<u8>, String> {
        check_file_path(rel)?;
        let bytes = self.data()?.read(a, rel)?;
        check_size(bytes.len())?;
        Ok(bytes)
    }

    fn data_read_at(
        &mut self,
        a: Area,
        rel: &str,
        offset: u64,
        len: u32,
    ) -> Result<Vec<u8>, String> {
        check_file_path(rel)?;
        check_size(len as usize)?;
        let bytes = self.data()?.read_at(a, rel, offset, len)?;
        check_size(bytes.len())?;
        Ok(bytes)
    }

    fn data_write(&mut self, a: Area, rel: &str, bytes: &[u8]) -> Result<(), String> {
        check_file_path(rel)?;
        check_size(bytes.len())?;
        self.data()?.write(a, rel, bytes)
    }

    fn data_append(&mut self, a: Area, rel: &str, bytes: &[u8]) -> Result<(), String> {
        check_file_path(rel)?;
        check_size(bytes.len())?;
        self.data()?.append_als(a, rel, bytes, Some(self.id))
    }

    fn data_finish(&mut self, a: Area, rel: &str) -> Result<(), String> {
        check_file_path(rel)?;
        self.data()?.finish_als(a, rel, Some(self.id))
    }

    fn data_abort(&mut self, a: Area, rel: &str) {
        if check_file_path(rel).is_ok()
            && let Ok(d) = self.data()
        {
            d.abort_als(a, rel, Some(self.id));
        }
    }

    fn data_remove(&mut self, a: Area, rel: &str) -> Result<(), String> {
        check_file_path(rel)?;
        self.data()?.remove(a, rel)
    }

    fn data_usage(&mut self) -> u64 {
        self.data().map_or(0, |d| d.usage())
    }

    fn model_sketches(&mut self) -> Result<Vec<SketchInfo>, String> {
        self.verboten()
    }

    fn model_profiles(&mut self, _sketch: u64) -> Result<Vec<Profile>, String> {
        self.verboten()
    }

    // Körper (Vertrag 0.6): im Job nicht erlaubt.

    fn model_bodies(&mut self) -> Result<Vec<BodyInfo>, String> {
        self.verboten()
    }

    fn model_distance(&mut self, _a: u64, _b: u64, _until: Instant) -> Result<f64, String> {
        self.verboten()
    }

    fn model_interference(&mut self, _a: u64, _b: u64, _until: Instant) -> Result<f64, String> {
        self.verboten()
    }

    fn model_highlight(&mut self, _bodies: &[u64]) {
        self.ignoriert("model.highlight");
    }

    fn model_profile(&mut self, _sketch: u64, _key: &str) -> Result<Option<Profile>, String> {
        self.verboten()
    }

    fn bodies_insert(
        &mut self,
        _recipe: BodyRecipe,
        _props: BodyProps,
        _params: Vec<u8>,
    ) -> Result<u64, String> {
        self.verboten()
    }

    fn bodies_replace(
        &mut self,
        _body: u64,
        _recipe: BodyRecipe,
        _props: BodyProps,
        _params: Vec<u8>,
    ) -> Result<(), String> {
        self.verboten()
    }

    fn bodies_insert_compound(
        &mut self,
        _recipe: CompoundRecipe,
        _props: BodyProps,
        _params: Vec<u8>,
    ) -> Result<u64, String> {
        self.verboten()
    }

    fn bodies_replace_compound(
        &mut self,
        _body: u64,
        _recipe: CompoundRecipe,
        _props: BodyProps,
        _params: Vec<u8>,
    ) -> Result<(), String> {
        self.verboten()
    }

    fn bodies_check(&mut self, _params: usize, _bytes: usize) -> Result<(), String> {
        self.verboten()
    }

    fn bodies_remove(&mut self, _body: u64) -> Result<(), String> {
        self.verboten()
    }

    fn bodies_own(&mut self) -> Result<Vec<BodyInfo>, String> {
        self.verboten()
    }

    fn canvas(&mut self, _call: CanvasCall) -> Result<(), String> {
        self.verboten()
    }

    // Jobs: kein Start aus einem Job; der eigene Fortschritt und das Abbruch-Merkmal.

    fn job_start(
        &mut self,
        _kind: String,
        _input: Vec<u8>,
        _label: String,
        _watch: Watch,
        _language: &str,
    ) -> Result<JobId, String> {
        self.verboten()
    }

    fn job_cancel(&mut self, _id: JobId) {
        self.ignoriert("job.cancel");
    }

    fn job_progress(&mut self, fraction: Option<f32>) {
        let _ = self.tx.send(Nachricht::Fortschritt {
            id: self.id,
            fraction,
        });
    }

    fn job_cancelled(&mut self) -> bool {
        self.signal.cancelled()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cancelled_wins_over_any_result() {
        let s = JobSignal::new();
        assert_eq!(
            ausgang(Ok(Ok(b"x".to_vec())), &s),
            JobOutcome::Done(b"x".to_vec())
        );
        assert_eq!(
            ausgang(Ok(Err("nein".into())), &s),
            JobOutcome::Failed("nein".into())
        );
        assert!(matches!(
            ausgang(Err(PluginError::OutOfMemory), &s),
            JobOutcome::Crashed(t) if t.contains("Speicher")
        ));
        s.cancel();
        assert!(s.cancelled() && !s.should_stop());
        assert_eq!(ausgang(Ok(Ok(b"x".to_vec())), &s), JobOutcome::Cancelled);
        assert_eq!(
            ausgang(Err(PluginError::Timeout), &s),
            JobOutcome::Cancelled
        );
        s.kill();
        assert!(s.should_stop());
    }

    #[test]
    fn panicking_thread_still_reports_its_end() {
        let (tx, rx) = std::sync::mpsc::channel();
        let faden = std::thread::spawn(move || {
            let _w = Waechter {
                tx,
                data: None,
                signal: JobSignal::new(),
                id: 7,
                gemeldet: false,
            };
            panic!("Fehler im Programm");
        });
        assert!(faden.join().is_err());
        match rx.try_recv() {
            Ok(Nachricht::Ende {
                id: 7,
                outcome: JobOutcome::Crashed(_),
            }) => {}
            _ => panic!("kein Ende gemeldet"),
        }
    }

    #[test]
    fn too_large_result_is_a_crash() {
        let s = JobSignal::new();
        assert!(matches!(
            ausgang(Ok(Ok(vec![0u8; MAX_BYTES + 1])), &s),
            JobOutcome::Crashed(_)
        ));
    }

    /// E5-034: Ist der Abbruch gesetzt, meldet eine spätere Panik `cancelled`, nicht `crashed`.
    #[test]
    fn panic_after_cancel_reports_cancelled() {
        let (tx, rx) = std::sync::mpsc::channel();
        let signal = JobSignal::new();
        let sig = Arc::clone(&signal);
        let faden = std::thread::spawn(move || {
            let _w = Waechter {
                tx,
                data: None,
                signal: Arc::clone(&sig),
                id: 9,
                gemeldet: false,
            };
            sig.cancel();
            panic!("Fehler nach dem Abbruch");
        });
        assert!(faden.join().is_err());
        match rx.try_recv() {
            Ok(Nachricht::Ende {
                id: 9,
                outcome: JobOutcome::Cancelled,
            }) => {}
            _ => panic!("kein cancelled gemeldet"),
        }
    }

    /// E5-035, Review-Fund 5 (Etappe 5 T9, Runde 1): Ein hart beendeter Job (`killed`) macht keine
    /// Daten- und Dateiarbeit mehr; `lebt()` weist ihn ab, bevor etwas auf die Platte geht.
    #[test]
    fn review_find_5_killed_job_does_no_data_or_file_work() {
        struct Dateien;
        impl JobFiles for Dateien {
            fn size(&self, _: &str, _: u64) -> Result<u64, String> {
                Ok(1)
            }
            fn read_at(&self, _: &str, _: u64, _: u64, _: u32) -> Result<Vec<u8>, String> {
                Ok(vec![1])
            }
            fn read(&self, _: &str, _: u64) -> Result<Vec<u8>, String> {
                Ok(vec![1])
            }
        }
        let root = std::env::temp_dir().join(format!("planora-jobs-unit-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let paket = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/data/test-faelle.pcplugin");
        let paket = crate::package::Package::read(&std::fs::read(paket).unwrap()).unwrap();
        paket.unpack_to(&root.join("plugin")).unwrap();
        let toml = std::fs::read_to_string(root.join("plugin/plugin.toml")).unwrap();
        let manifest = Manifest::parse(&toml).unwrap();
        let (wasm, languages) = crate::places::read_files(&root.join("plugin")).unwrap();
        let engine = Arc::new(Engine::new().unwrap());
        let component = crate::places::load_component_in(&engine, None, &wasm).unwrap();
        let data = Arc::new(Datenordner::in_root(&root.join("daten"), "a.b", 1));
        let mailbox = Arc::new(Mutex::new(Mailbox::new(
            manifest.id.clone(),
            1,
            manifest.clone(),
            crate::rights::Rights::default(),
        )));
        lock(&mailbox).handles.push_back(5);
        let basis = Arc::new(Basis {
            engine,
            component,
            konto: Speicherkonto::new(manifest.memory_mb),
            manifest,
            generation: 1,
            languages,
            data: Some(Arc::clone(&data)),
            files: Arc::new(Mutex::new(Some(Arc::new(Dateien) as Arc<dyn JobFiles>))),
            mailbox: Arc::downgrade(&mailbox),
        });
        let signal = JobSignal::new();
        let (tx, _rx) = std::sync::mpsc::channel();
        let mut host = JobHost {
            basis,
            signal: Arc::clone(&signal),
            tx,
            id: 1,
        };
        // Lebend geht beides.
        assert_eq!(host.files_size(5), Ok(1));
        host.data_write(Area::Data, "a.bin", b"x").unwrap();
        assert!(root.join("daten/a.b/data/a.bin").is_file());
        // Hart beendet: nichts mehr, es entsteht keine Datei.
        signal.kill();
        assert_eq!(host.files_size(5), Err(unavailable()));
        assert_eq!(host.files_read(5), Err(unavailable()));
        assert_eq!(
            host.data_write(Area::Data, "b.bin", b"x"),
            Err(unavailable())
        );
        assert_eq!(
            host.data_append(Area::Cache, "c.bin", b"x"),
            Err(unavailable())
        );
        assert_eq!(host.data_list(Area::Data, ""), Err(unavailable()));
        assert!(!root.join("daten/a.b/data/b.bin").exists());
        assert!(!root.join("daten/a.b/cache/c.bin.planora-part").exists());
        drop(host);
        let _ = std::fs::remove_dir_all(&root);
    }
}
