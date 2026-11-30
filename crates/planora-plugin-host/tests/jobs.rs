//! Hintergrund-Aufgaben im Host (Plug-ins Etappe 5, Task 9): Jobs als eigene Instanzen in eigenen
//! Fäden, Schlange, Abbruch, Speicherbudget, verbotene Aufrufe, Dateigriffe und das Ende des
//! Plug-ins. test-faelle startet Jobs mit dem Befehl `job`; das Ziel des Aufrufs wählt den Fall
//! (1 echo, 2 zaehlen 100, 3 endlos, 4 panik, 5 speicher 100, 6 ui-verboten, 7 datei, 8 echo mit
//! `watch section`, 9 riesig, 13 anhaengen und auf den Abbruch warten, 14 anhaengen und endlos,
//! 15 echo mit 64 MiB Eingabe, 16 koerper).

use planora_i18n::tr;
use planora_plugin_host::jobs::{CANCEL_GRACE, MAX_JOB_INPUT, MAX_QUEUED, MAX_RUNNING};
use planora_plugin_host::package::Package;
use planora_plugin_host::places::{self, Places};
use planora_plugin_host::runtime::{Area, CommandContext, Level, Watch};
use planora_plugin_host::{EntryState, FinishedJob, HostEvent, JobFiles, JobOutcome, PluginHost};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

const FAELLE: &str = "planora.test-faelle";
/// Fälle des Befehls `vertrag` von test-faelle (Ziel des Aufrufs; gleiche Namen im Plug-in).
const VERTRAG_JOB_ABBRUCH: u64 = 5;

/// Fälle des Befehls `job` (Ziel des Aufrufs).
const ECHO: u64 = 1;
const ZAEHLEN: u64 = 2;
const ENDLOS: u64 = 3;
const PANIK: u64 = 4;
const SPEICHER: u64 = 5;
const UI_VERBOTEN: u64 = 6;
const DATEI: u64 = 7;
const BEOBACHTET: u64 = 8;
const RIESIG: u64 = 9;
const ANHAENGEN: u64 = 13;
const ANHAENGEN_ENDLOS: u64 = 14;
const GROSSE_EINGABE: u64 = 15;
const KOERPER: u64 = 16;

/// test-faelle in eigenen Temp-Fundorten; `manifest` ersetzt eine Zeile im installierten
/// `plugin.toml` (etwa für `memory-mb`).
fn orte(name: &str, manifest: Option<(&str, &str)>) -> Places {
    let root = std::env::temp_dir().join(format!("planora-jobs-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let p = Places {
        bundled: vec![root.join("mitgeliefert")],
        user: root.join("benutzer"),
        cache: root.join("cache"),
    };
    let file = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/data/test-faelle.pcplugin");
    let pkg = Package::read(&std::fs::read(file).unwrap()).unwrap();
    places::install(&p, &pkg, None).unwrap();
    if let Some((from, to)) = manifest {
        let toml = p.user.join(FAELLE).join("plugin.toml");
        let text = std::fs::read_to_string(&toml).unwrap();
        assert!(text.contains(from), "{text}");
        std::fs::write(&toml, text.replace(from, to)).unwrap();
    }
    p
}

fn aufraeumen(p: &Places) {
    let _ = std::fs::remove_dir_all(p.user.parent().unwrap());
}

fn state(h: &PluginHost) -> EntryState {
    h.entries()
        .iter()
        .find(|e| e.id == FAELLE)
        .unwrap()
        .state
        .clone()
}

fn failures(h: &PluginHost) -> u8 {
    h.entries()
        .iter()
        .find(|e| e.id == FAELLE)
        .unwrap()
        .failures
}

fn starten(p: &Places, files: Option<Arc<dyn JobFiles>>) -> PluginHost {
    let mut h = PluginHost::new(p.clone());
    if let Some(f) = files {
        h.set_job_files(f);
    }
    h.start_all(&BTreeMap::new());
    let start = Instant::now();
    while state(&h) == EntryState::Loading {
        h.poll();
        assert!(start.elapsed() < Duration::from_secs(60), "lädt zu lange");
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(state(&h), EntryState::Running);
    h.poll();
    h
}

fn gestartet(name: &str) -> (PluginHost, Places) {
    let p = orte(name, None);
    (starten(&p, None), p)
}

/// Startet den Job-Fall `fall` (Befehl `job`).
fn job(h: &mut PluginHost, fall: u64) {
    h.run_command_in(
        FAELLE,
        "job",
        CommandContext {
            workspace: None,
            target: Some(fall),
        },
    );
}

/// Die Meldungen von test-faelle.
fn meldungen(events: &[HostEvent]) -> Vec<(Level, String)> {
    events
        .iter()
        .filter_map(|e| match e {
            HostEvent::Message {
                plugin,
                level,
                text,
            } if plugin == FAELLE => Some((*level, text.clone())),
            _ => None,
        })
        .collect()
}

/// Ruft `poll`, bis `n` Jobs fertig sind (höchstens `max`); gibt Ereignisse und Jobs zurück.
fn fertig(h: &mut PluginHost, n: usize, max: Duration) -> (Vec<HostEvent>, Vec<FinishedJob>) {
    let start = Instant::now();
    let mut events = Vec::new();
    let mut jobs = Vec::new();
    while jobs.len() < n {
        events.extend(h.poll());
        jobs.extend(h.take_finished_jobs());
        assert!(
            start.elapsed() < max,
            "nur {} von {n} Jobs fertig nach {max:?}: {jobs:?}",
            jobs.len()
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    (events, jobs)
}

/// Startet einen Job und gibt die Ereignisse des Starts zurück.
fn gestartet_job(h: &mut PluginHost, fall: u64) -> Vec<HostEvent> {
    job(h, fall);
    h.poll()
}

fn job_balken(events: &[HostEvent]) -> Vec<(u64, bool)> {
    events
        .iter()
        .filter_map(|e| match e {
            HostEvent::JobProgress {
                plugin, id, queued, ..
            } if plugin == FAELLE => Some((*id, *queued)),
            _ => None,
        })
        .collect()
}

fn job_enden(events: &[HostEvent]) -> Vec<u64> {
    events
        .iter()
        .filter_map(|e| match e {
            HostEvent::JobEnded { plugin, id } if plugin == FAELLE => Some(*id),
            _ => None,
        })
        .collect()
}

#[test]
fn job_result_arrives() {
    let (mut h, p) = gestartet("ergebnis");
    let events = gestartet_job(&mut h, ECHO);
    assert_eq!(
        meldungen(&events),
        [(Level::Info, "job-gestartet 1".to_string())]
    );
    assert_eq!(job_balken(&events), [(1, false)]);
    let label = events.iter().find_map(|e| match e {
        HostEvent::JobProgress { label, .. } => Some(label.clone()),
        _ => None,
    });
    assert_eq!(label.as_deref(), Some("Computing echo"));
    let (events, jobs) = fertig(&mut h, 1, Duration::from_secs(30));
    assert_eq!(job_enden(&events), [1]);
    assert_eq!(
        jobs,
        [FinishedJob {
            plugin: FAELLE.into(),
            generation: h.generation(FAELLE).unwrap(),
            id: 1,
            watch: Watch::None,
            started: None,
            outcome: JobOutcome::Done(b"abc".to_vec()),
        }]
    );
    // Zustellen: `on-job` meldet das Ergebnis; das Programm entscheidet den Ausgang.
    let job = jobs.into_iter().next().unwrap();
    h.deliver_job(job.clone(), job.outcome.clone());
    assert_eq!(
        meldungen(&h.poll()),
        [(Level::Info, "job 1 done abc".to_string())]
    );
    h.deliver_job(job, JobOutcome::Stale);
    assert_eq!(
        meldungen(&h.poll()),
        [(Level::Info, "job 1 stale".to_string())]
    );
    // Die Ids zählen je Plug-in weiter; `zaehlen` meldet Fortschritt.
    let events = gestartet_job(&mut h, ZAEHLEN);
    assert_eq!(job_balken(&events), [(2, false)]);
    let (events, jobs) = fertig(&mut h, 1, Duration::from_secs(30));
    assert_eq!(jobs[0].outcome, JobOutcome::Done(b"gezaehlt 100".to_vec()));
    let anteile: Vec<f32> = events
        .iter()
        .filter_map(|e| match e {
            HostEvent::JobProgress {
                id: 2, fraction, ..
            } => *fraction,
            _ => None,
        })
        .collect();
    assert!(!anteile.is_empty(), "{events:?}");
    assert!(anteile.windows(2).all(|w| w[0] <= w[1]), "{anteile:?}");
    // Mit `watch` ohne Dokument: `no-document`, kein Job.
    let events = gestartet_job(&mut h, BEOBACHTET);
    assert_eq!(
        meldungen(&events),
        [(Level::Error, "no-document".to_string())]
    );
    assert!(job_balken(&events).is_empty());
    aufraeumen(&p);
}

#[test]
fn ui_calls_stay_fast_while_jobs_run() {
    let (mut h, p) = gestartet("fluessig");
    // Aufwärmen (die erste Job-Instanz und der erste Tooltip).
    assert!(h.tooltip(FAELLE, "pruef", 1).is_some());
    for _ in 0..MAX_RUNNING {
        job(&mut h, ENDLOS);
    }
    let events = h.poll();
    assert_eq!(
        job_balken(&events),
        [(1, false), (2, false), (3, false), (4, false)]
    );
    std::thread::sleep(Duration::from_millis(300));
    let mut laengste = Duration::ZERO;
    for _ in 0..50 {
        let t = Instant::now();
        assert_eq!(h.tooltip(FAELLE, "pruef", 1).as_deref(), Some("Maß 10 × 5"));
        laengste = laengste.max(t.elapsed());
        h.poll();
    }
    assert!(
        laengste < Duration::from_millis(200),
        "längster Oberflächenaufruf {laengste:?}"
    );
    assert!(
        h.take_finished_jobs().is_empty(),
        "endlos endet nicht allein"
    );
    let t = Instant::now();
    for id in 1..=4 {
        h.cancel_job(FAELLE, id);
    }
    let (_, jobs) = fertig(&mut h, 4, Duration::from_secs(10));
    assert!(t.elapsed() < Duration::from_secs(3), "{:?}", t.elapsed());
    assert!(
        jobs.iter().all(|j| j.outcome == JobOutcome::Cancelled),
        "{jobs:?}"
    );
    assert_eq!((state(&h), failures(&h)), (EntryState::Running, 0));
    aufraeumen(&p);
}

#[test]
fn fifth_job_waits_and_twenty_first_is_refused() {
    let (mut h, p) = gestartet("schlange");
    let mut events = Vec::new();
    for _ in 0..MAX_RUNNING + MAX_QUEUED {
        job(&mut h, ENDLOS);
        events.extend(h.poll());
    }
    let balken = job_balken(&events);
    assert_eq!(balken.len(), 20, "{events:?}");
    for (n, (id, queued)) in balken.iter().enumerate() {
        assert_eq!(*id, n as u64 + 1);
        assert_eq!(*queued, n >= MAX_RUNNING, "Job {id}");
    }
    job(&mut h, ENDLOS);
    let m = meldungen(&h.poll());
    assert_eq!(m, [(Level::Error, "too-many-jobs".to_string())]);
    // Ein wartender Job abgebrochen: sofort `cancelled`, ohne zu laufen.
    h.cancel_job(FAELLE, 20);
    let (_, jobs) = fertig(&mut h, 1, Duration::from_secs(5));
    assert_eq!((jobs[0].id, &jobs[0].outcome), (20, &JobOutcome::Cancelled));
    // Ein laufender endet: der erste wartende (5) beginnt zu laufen.
    h.cancel_job(FAELLE, 1);
    let (events, jobs) = fertig(&mut h, 1, Duration::from_secs(10));
    assert_eq!((jobs[0].id, &jobs[0].outcome), (1, &JobOutcome::Cancelled));
    let mut events = events;
    events.extend(h.poll());
    assert!(job_balken(&events).contains(&(5, false)), "{events:?}");
    // Jetzt ist wieder Platz für einen.
    job(&mut h, ECHO);
    let events = h.poll();
    assert_eq!(job_balken(&events), [(21, true)]);
    h.set_enabled(FAELLE, false);
    let events = h.poll();
    assert_eq!(job_enden(&events).len(), 19, "{events:?}");
    assert!(h.take_finished_jobs().is_empty());
    aufraeumen(&p);
}

#[test]
fn job_crash_is_not_a_failure() {
    let (mut h, p) = gestartet("absturz");
    job(&mut h, PANIK);
    let (events, jobs) = fertig(&mut h, 1, Duration::from_secs(30));
    assert!(
        matches!(&jobs[0].outcome, JobOutcome::Crashed(g) if !g.is_empty()),
        "{jobs:?}"
    );
    assert!(
        !events.iter().any(|e| matches!(e, HostEvent::Failed { .. })),
        "{events:?}"
    );
    assert_eq!((state(&h), failures(&h)), (EntryState::Running, 0));
    // Ein Ergebnis über 64 MiB ist ebenfalls nur ein Absturz des Jobs.
    job(&mut h, RIESIG);
    let (_, jobs) = fertig(&mut h, 1, Duration::from_secs(60));
    assert!(
        matches!(&jobs[0].outcome, JobOutcome::Crashed(g) if g.contains("64")),
        "{jobs:?}"
    );
    // Befehle gehen weiter, auch neue Jobs.
    h.run_command(FAELLE, "fehler");
    assert_eq!(meldungen(&h.poll()).len(), 1);
    job(&mut h, ECHO);
    let (_, jobs) = fertig(&mut h, 1, Duration::from_secs(30));
    assert_eq!(jobs[0].outcome, JobOutcome::Done(b"abc".to_vec()));
    assert_eq!((state(&h), failures(&h)), (EntryState::Running, 0));
    aufraeumen(&p);
}

#[test]
fn job_memory_comes_from_plugin_budget() {
    let p = orte(
        "budget",
        Some(("rights = [\"net\"]", "rights = [\"net\"]\nmemory-mb = 64")),
    );
    let mut h = starten(&p, None);
    job(&mut h, SPEICHER);
    let (_, jobs) = fertig(&mut h, 1, Duration::from_secs(60));
    assert!(
        matches!(&jobs[0].outcome, JobOutcome::Crashed(g) if g.contains("Speicher")),
        "{jobs:?}"
    );
    // Die Hauptinstanz läuft, ihr Speicher ist unberührt; ein kleiner Job geht.
    assert_eq!((state(&h), failures(&h)), (EntryState::Running, 0));
    assert_eq!(h.tooltip(FAELLE, "pruef", 1).as_deref(), Some("Maß 10 × 5"));
    job(&mut h, ECHO);
    let (_, jobs) = fertig(&mut h, 1, Duration::from_secs(30));
    assert_eq!(jobs[0].outcome, JobOutcome::Done(b"abc".to_vec()));
    // Mit dem Standardbudget (512 MiB) passen 100 MiB.
    drop(h);
    aufraeumen(&p);
    let (mut h, p) = gestartet("budget-gross");
    job(&mut h, SPEICHER);
    let (_, jobs) = fertig(&mut h, 1, Duration::from_secs(60));
    assert_eq!(
        jobs[0].outcome,
        JobOutcome::Done(b"speicher-ok 100".to_vec())
    );
    aufraeumen(&p);
}

#[test]
fn endless_job_is_killed_after_grace() {
    let (mut h, p) = gestartet("gnadenfrist");
    job(&mut h, ENDLOS);
    h.poll();
    std::thread::sleep(Duration::from_millis(300));
    let t = Instant::now();
    h.cancel_job(FAELLE, 1);
    let (_, jobs) = fertig(&mut h, 1, Duration::from_secs(10));
    let dauer = t.elapsed();
    assert_eq!(jobs[0].outcome, JobOutcome::Cancelled);
    assert!(
        dauer >= CANCEL_GRACE - Duration::from_millis(50) && dauer < Duration::from_secs(3),
        "{dauer:?}"
    );
    assert_eq!((state(&h), failures(&h)), (EntryState::Running, 0));
    // Ein Job, der `cancelled` abfragt, endet viel früher.
    job(&mut h, ZAEHLEN);
    h.poll();
    std::thread::sleep(Duration::from_millis(100));
    let t = Instant::now();
    h.cancel_job(FAELLE, 2);
    let (_, jobs) = fertig(&mut h, 1, Duration::from_secs(10));
    assert_eq!(jobs[0].outcome, JobOutcome::Cancelled);
    assert!(t.elapsed() < CANCEL_GRACE, "{:?}", t.elapsed());
    aufraeumen(&p);
}

#[test]
fn job_cannot_touch_ui_or_document() {
    let (mut h, p) = gestartet("verboten");
    job(&mut h, UI_VERBOTEN);
    let (events, jobs) = fertig(&mut h, 1, Duration::from_secs(30));
    let JobOutcome::Done(text) = &jobs[0].outcome else {
        panic!("{jobs:?}");
    };
    assert_eq!(
        String::from_utf8_lossy(text),
        "get false | begin not-in-job | start not-in-job | ordner not-in-job | modell not-in-job"
    );
    // `ui.message` aus dem Job erscheint nicht in der App, nur im Protokoll.
    assert_eq!(
        meldungen(&events),
        [(Level::Info, "job-gestartet 1".to_string())]
    );
    let protokoll: Vec<&str> = events
        .iter()
        .filter_map(|e| match e {
            HostEvent::Log { text, .. } => Some(text.as_str()),
            _ => None,
        })
        .collect();
    assert!(
        protokoll
            .iter()
            .any(|t| t.contains("ui.message") && t.contains("not-in-job")),
        "{protokoll:?}"
    );
    aufraeumen(&p);
}

/// Körper schreiben (Vertrag 0.6) geht im Job nicht: `bodies.*` ist `not-in-job`, auch ohne
/// Recht und ohne Schritt.
#[test]
fn koerper_im_job_verboten() {
    let (mut h, p) = gestartet("koerper");
    job(&mut h, KOERPER);
    let (_, jobs) = fertig(&mut h, 1, Duration::from_secs(30));
    let JobOutcome::Done(text) = &jobs[0].outcome else {
        panic!("{jobs:?}");
    };
    assert_eq!(
        String::from_utf8_lossy(text),
        "insert not-in-job | own not-in-job"
    );
    aufraeumen(&p);
}

/// Dateien für Jobs: Griff 42 hat „abcdef“.
struct Dateien;

impl JobFiles for Dateien {
    fn size(&self, plugin: &str, h: u64) -> Result<u64, String> {
        assert_eq!(plugin, FAELLE);
        (h == 42).then_some(6).ok_or_else(|| "fremd".to_string())
    }
    fn read_at(&self, plugin: &str, h: u64, offset: u64, len: u32) -> Result<Vec<u8>, String> {
        assert_eq!((plugin, h), (FAELLE, 42));
        let b = b"abcdef";
        let von = (offset as usize).min(b.len());
        let bis = (von + len as usize).min(b.len());
        Ok(b[von..bis].to_vec())
    }
    fn read(&self, plugin: &str, h: u64) -> Result<Vec<u8>, String> {
        assert_eq!((plugin, h), (FAELLE, 42));
        Ok(b"abcdef".to_vec())
    }
}

#[test]
fn job_reads_plugin_file_handle() {
    let p = orte("griff", None);
    let mut h = starten(&p, Some(Arc::new(Dateien)));
    // Ohne gewählte Datei (Griff 0) gehört der Griff dem Plug-in nicht.
    job(&mut h, DATEI);
    let (_, jobs) = fertig(&mut h, 1, Duration::from_secs(30));
    assert!(
        matches!(&jobs[0].outcome, JobOutcome::Failed(_)),
        "{jobs:?}"
    );
    // Datei-Dialog: Griff 42 gehört jetzt dem Plug-in, auch im Job (nur lesen).
    h.run_command(FAELLE, "datei");
    let (generation, request) = h
        .poll()
        .iter()
        .find_map(|e| match e {
            HostEvent::ChooseFile {
                generation,
                request,
                ..
            } => Some((*generation, *request)),
            _ => None,
        })
        .unwrap();
    h.file_chosen(FAELLE, generation, request, Some(42));
    h.poll();
    job(&mut h, DATEI);
    let (_, jobs) = fertig(&mut h, 1, Duration::from_secs(30));
    assert_eq!(
        jobs[0].outcome,
        JobOutcome::Done(b"size 6 teil bc alles abcdef | schreiben not-in-job".to_vec())
    );
    aufraeumen(&p);
}

#[test]
fn plugin_end_kills_jobs_without_result() {
    let (mut h, p) = gestartet("ende");
    job(&mut h, ENDLOS);
    job(&mut h, ECHO);
    h.poll();
    // Das Echo ist fertig, aber noch nicht abgeholt: auch das verfällt mit dem Ende.
    std::thread::sleep(Duration::from_millis(500));
    let t = Instant::now();
    h.set_enabled(FAELLE, false);
    let dauer = t.elapsed();
    assert!(dauer < Duration::from_secs(2), "{dauer:?}");
    let events = h.poll();
    let mut enden = job_enden(&events);
    enden.sort_unstable();
    assert_eq!(enden, [1, 2], "{events:?}");
    assert!(
        !events.iter().any(|e| matches!(
            e,
            HostEvent::Log { text, .. } if text.contains("did not end in time")
        )),
        "{events:?}"
    );
    assert!(h.take_finished_jobs().is_empty());
    // Danach kommt nichts mehr.
    std::thread::sleep(Duration::from_millis(200));
    assert!(job_enden(&h.poll()).is_empty());
    assert!(h.take_finished_jobs().is_empty());
    // Auch Ausfall und Neustart beenden die Jobs.
    h.set_enabled(FAELLE, true);
    let start = Instant::now();
    while state(&h) != EntryState::Running {
        h.poll();
        assert!(start.elapsed() < Duration::from_secs(60));
        std::thread::sleep(Duration::from_millis(10));
    }
    h.poll();
    job(&mut h, ENDLOS);
    h.poll();
    h.run_command(FAELLE, "panik");
    let events = h.poll();
    assert_eq!(job_enden(&events), [1], "{events:?}");
    assert!(h.take_finished_jobs().is_empty());
    // Ein Host, der mit laufendem Job fallen gelassen wird, hängt nicht.
    h.restart(FAELLE);
    let start = Instant::now();
    while state(&h) != EntryState::Running {
        h.poll();
        assert!(start.elapsed() < Duration::from_secs(60));
        std::thread::sleep(Duration::from_millis(10));
    }
    job(&mut h, ENDLOS);
    h.poll();
    let t = Instant::now();
    drop(h);
    assert!(t.elapsed() < Duration::from_secs(2), "{:?}", t.elapsed());
    aufraeumen(&p);
}

/// Ein zurückgehaltenes Ergebnis geht nie an eine neue Instanz (sie kennt die Id nicht und
/// vergibt dieselben Ids von vorn).
#[test]
fn held_result_never_reaches_new_instance() {
    let (mut h, p) = gestartet("neue-generation");
    job(&mut h, ECHO);
    let (_, jobs) = fertig(&mut h, 1, Duration::from_secs(30));
    let alt = jobs.into_iter().next().unwrap();
    assert_eq!(Some(alt.generation), h.generation(FAELLE));
    h.restart(FAELLE);
    let start = Instant::now();
    while state(&h) != EntryState::Running {
        h.poll();
        assert!(start.elapsed() < Duration::from_secs(60));
        std::thread::sleep(Duration::from_millis(10));
    }
    h.poll();
    assert_ne!(Some(alt.generation), h.generation(FAELLE));
    h.deliver_job(alt.clone(), alt.outcome.clone());
    assert!(
        meldungen(&h.poll()).is_empty(),
        "on-job an der neuen Instanz"
    );
    // Die neue Instanz bekommt ihre eigenen Ergebnisse (Id wieder 1).
    job(&mut h, ECHO);
    let (_, jobs) = fertig(&mut h, 1, Duration::from_secs(30));
    assert_eq!(jobs[0].id, 1);
    h.deliver_job(jobs[0].clone(), jobs[0].outcome.clone());
    assert_eq!(
        meldungen(&h.poll()),
        [(Level::Info, "job 1 done abc".to_string())]
    );
    aufraeumen(&p);
}

/// `job.start` nur in schreibenden Aufrufen: der Tooltip (ein lesender) wird abgewiesen.
#[test]
fn job_start_refused_in_read_only_call() {
    let (mut h, p) = gestartet("nur-lesen");
    let text = h.tooltip(FAELLE, "pruef", 4).unwrap();
    assert!(text.starts_with("job ") && text != "job ok", "{text}");
    assert!(job_balken(&h.poll()).is_empty());
    assert!(h.take_finished_jobs().is_empty());
    aufraeumen(&p);
}

/// Final-Review M2: Reihenfolge der Prüfungen von `job.start` im Programm. Die rohe Bindung prüft
/// Art, Eingabe und Text vor dem Kopieren, erst danach kommt „darf nur lesen“: ein lesender
/// Aufruf mit zu langer Art, zu großer Eingabe oder zu langem Text bekommt diese Fehler. Der
/// Test-Host prüft gleich (`sdk/planora-plugin/tests/test_host_jobs.rs`,
/// `job_start_pruefreihenfolge_wie_programm`).
#[test]
fn job_start_check_order() {
    let (mut h, p) = gestartet("reihenfolge");
    let text = h.tooltip(FAELLE, "pruef", 5).unwrap();
    let teile: Vec<&str> = text.split(" | ").collect();
    let lang = tr!("plugin-command-string-too-long", max = "256");
    let gross = tr!("plugin-data-too-large", max = "64");
    assert_eq!(
        teile,
        [lang.as_str(), gross.as_str(), lang.as_str()],
        "{text}"
    );
    assert!(job_balken(&h.poll()).is_empty());
    assert!(h.take_finished_jobs().is_empty());
    aufraeumen(&p);
}

/// Solange Jobs laufen, hat der Host Arbeit (die App zeichnet weiter und ruft `poll`).
#[test]
fn running_jobs_keep_host_pending() {
    let (mut h, p) = gestartet("arbeit");
    h.poll();
    assert!(!h.has_pending());
    job(&mut h, ZAEHLEN);
    h.poll();
    assert!(h.has_pending());
    let (_, jobs) = fertig(&mut h, 1, Duration::from_secs(30));
    assert_eq!(jobs[0].outcome, JobOutcome::Done(b"gezaehlt 100".to_vec()));
    h.poll();
    assert!(!h.has_pending());
    aufraeumen(&p);
}

/// Endet ein Job mitten in `data.append` (abgebrochen oder hart beendet), verfällt seine
/// Zwischendatei: das nächste `append` auf dasselbe Ziel beginnt neu, die Belegung zählt die
/// halben Bytes nicht mehr.
#[test]
fn ended_job_drops_its_open_append() {
    for (fall, name) in [
        (ANHAENGEN, "anhang-abbruch"),
        (ANHAENGEN_ENDLOS, "anhang-hart"),
    ] {
        let (mut h, p) = gestartet(name);
        let d = h.data_folder(FAELLE).unwrap();
        let part = p.data().join(FAELLE).join("cache/job.bin.planora-part");
        job(&mut h, fall);
        h.poll();
        let start = Instant::now();
        while d.bytes_pending() == 0 {
            assert!(start.elapsed() < Duration::from_secs(30), "kein append");
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(part.exists());
        let belegt = d.usage();
        h.cancel_job(FAELLE, 1);
        let (_, jobs) = fertig(&mut h, 1, Duration::from_secs(10));
        assert_eq!(jobs[0].outcome, JobOutcome::Cancelled, "{name}");
        assert!(!part.exists(), "{name}: Zwischendatei liegt noch");
        assert_eq!(d.bytes_pending(), 0, "{name}");
        assert_eq!(d.usage(), belegt - 4, "{name}");
        // Die Hauptinstanz schreibt dasselbe Ziel neu: ohne die halben Bytes des Jobs.
        d.append(Area::Cache, "job.bin", b"neu").unwrap();
        d.finish(Area::Cache, "job.bin").unwrap();
        assert_eq!(d.read(Area::Cache, "job.bin").unwrap(), b"neu", "{name}");
        assert_eq!(d.usage(), belegt - 4 + 3, "{name}");
        drop(d);
        aufraeumen(&p);
    }
}

/// „Abbrechen“ nach dem Ende des Fadens, aber bevor `poll` sein Ergebnis abgeholt hat: es gilt
/// der Abbruch, das Ergebnis verfällt.
#[test]
fn cancel_wins_over_result_not_yet_polled() {
    let (mut h, p) = gestartet("abbruch-rennen");
    job(&mut h, ECHO);
    // Kein `poll`: der Faden schickt sein `done` und endet, das Ergebnis liegt bereit.
    std::thread::sleep(Duration::from_secs(1));
    h.cancel_job(FAELLE, 1);
    let (_, jobs) = fertig(&mut h, 1, Duration::from_secs(10));
    assert_eq!(jobs[0].outcome, JobOutcome::Cancelled);
    aufraeumen(&p);
}

/// Die Eingaben aller wartenden und laufenden Jobs eines Plug-ins zusammen höchstens
/// [`MAX_JOB_INPUT`] (256 MiB): darüber gibt `job.start` `too-many-jobs`.
#[test]
fn job_inputs_together_are_capped() {
    assert_eq!(MAX_JOB_INPUT, 256 << 20);
    let (mut h, p) = gestartet("eingaben");
    // Vier laufende Jobs ohne Eingabe belegen die Plätze, die großen warten.
    for _ in 0..MAX_RUNNING {
        job(&mut h, ENDLOS);
    }
    let mut events = Vec::new();
    for _ in 0..4 {
        job(&mut h, GROSSE_EINGABE);
        events.extend(h.poll());
    }
    assert_eq!(job_balken(&events).len(), 8, "{events:?}");
    assert!(
        meldungen(&events).iter().all(|(l, _)| *l != Level::Error),
        "{events:?}"
    );
    // 4 × 64 MiB sind voll: der fünfte große wird abgewiesen.
    job(&mut h, GROSSE_EINGABE);
    assert_eq!(
        meldungen(&h.poll()),
        [(Level::Error, "too-many-jobs".to_string())]
    );
    // Ein wartender großer abgebrochen: seine Eingabe ist frei, der nächste große passt.
    h.cancel_job(FAELLE, 8);
    let (_, jobs) = fertig(&mut h, 1, Duration::from_secs(5));
    assert_eq!((jobs[0].id, &jobs[0].outcome), (8, &JobOutcome::Cancelled));
    job(&mut h, GROSSE_EINGABE);
    assert_eq!(job_balken(&h.poll()), [(9, true)]);
    h.set_enabled(FAELLE, false);
    h.poll();
    aufraeumen(&p);
}

/// Beweis vor dem Einfrieren (Task 18): Das Plug-in bricht seinen eigenen Job mit `job.cancel`
/// ab (`vertrag` Fall 5); der Job sieht `job-ctx.cancelled() == true`, hält das in
/// `cache/vertrag/abgebrochen.txt` fest und endet sofort; `on-job` bekommt `cancelled`. Gäbe
/// `cancelled` nie `true`, wartete der Job bis zur Gnadenfrist, und die Datei fehlte.
#[test]
fn plugin_cancels_own_job() {
    let (mut h, p) = gestartet("selbst-abbrechen");
    let gesehen = p.data().join(FAELLE).join("cache/vertrag/abgebrochen.txt");
    let t = Instant::now();
    h.run_command_in(
        FAELLE,
        "vertrag",
        CommandContext {
            workspace: None,
            target: Some(VERTRAG_JOB_ABBRUCH),
        },
    );
    let events = h.poll();
    assert_eq!(
        meldungen(&events),
        [(Level::Info, "vertrag-abbruch 1".to_string())]
    );
    let (_, jobs) = fertig(&mut h, 1, Duration::from_secs(10));
    assert_eq!(jobs[0].outcome, JobOutcome::Cancelled);
    assert_eq!(
        std::fs::read(&gesehen).unwrap(),
        b"cancelled() = true",
        "der Job sah den Abbruch"
    );
    assert!(t.elapsed() < CANCEL_GRACE, "{:?}", t.elapsed());
    let job = jobs.into_iter().next().unwrap();
    h.deliver_job(job.clone(), job.outcome.clone());
    assert_eq!(
        meldungen(&h.poll()),
        [(Level::Info, "job 1 cancelled".to_string())]
    );
    aufraeumen(&p);
}

/// E5-035, Review-Fund 2 (Etappe 5 T9, Runde 1): Die Reservierung einer Job-Instanz auf dem
/// Speicherkonto des Plug-ins wird je Job genau einmal frei, auf jedem Weg des Endes (fertig,
/// Panik, abgebrochen, hart beendet). Gäbe ein Ende nichts oder doppelt zurück, wäre das kleine
/// Budget nach wenigen Jobs leer (Absturz „Speicher“) oder das Konto fiele unter null.
#[test]
fn review_find_2_reservation_released_exactly_once() {
    let p = orte(
        "fund-2",
        Some(("rights = [\"net\"]", "rights = [\"net\"]\nmemory-mb = 64")),
    );
    let mut h = starten(&p, None);
    let mut id = 0u64;
    for runde in 0..6 {
        // Fertig, Panik, abgebrochen (kooperativ) und hart beendet: jeder Weg gibt zurück.
        job(&mut h, ECHO);
        job(&mut h, PANIK);
        job(&mut h, ZAEHLEN);
        job(&mut h, ENDLOS);
        h.poll();
        std::thread::sleep(Duration::from_millis(100));
        h.cancel_job(FAELLE, id + 3);
        h.cancel_job(FAELLE, id + 4);
        let (_, jobs) = fertig(&mut h, 4, Duration::from_secs(20));
        let ergebnis = |n: u64| {
            jobs.iter()
                .find(|j| j.id == id + n)
                .map(|j| j.outcome.clone())
        };
        assert_eq!(
            ergebnis(1),
            Some(JobOutcome::Done(b"abc".to_vec())),
            "Runde {runde}"
        );
        assert!(
            matches!(ergebnis(2), Some(JobOutcome::Crashed(g)) if !g.contains("Speicher")),
            "Runde {runde}: {jobs:?}"
        );
        assert_eq!(ergebnis(3), Some(JobOutcome::Cancelled), "Runde {runde}");
        assert_eq!(ergebnis(4), Some(JobOutcome::Cancelled), "Runde {runde}");
        id += 4;
    }
    // Nach 24 Jobs hat das Konto seine Größe wie am Anfang: ein großer Job passt noch hinein,
    // und die Hauptinstanz läuft ohne Ausfall.
    assert_eq!((state(&h), failures(&h)), (EntryState::Running, 0));
    job(&mut h, ECHO);
    let (_, jobs) = fertig(&mut h, 1, Duration::from_secs(20));
    assert_eq!(jobs[0].outcome, JobOutcome::Done(b"abc".to_vec()));
    drop(h);
    aufraeumen(&p);
}

/// E5-035, Review-Fund 5 (Etappe 5 T9, Runde 1): Ein hart beendeter Job macht keine Daten- und
/// Dateiarbeit mehr. Sein offener Anhang samt Zwischendatei und Belegung verfällt, im
/// Datenordner bleibt nichts von ihm, und die Hauptinstanz kann dasselbe Ziel gleich danach
/// schreiben.
#[test]
fn review_find_5_hard_killed_job_leaves_no_data_work() {
    let (mut h, p) = gestartet("fund-5");
    let d = h.data_folder(FAELLE).unwrap();
    let vorher = (d.usage(), d.list(Area::Cache, "").unwrap());
    let part = p.data().join(FAELLE).join("cache/job.bin.planora-part");
    job(&mut h, ANHAENGEN_ENDLOS);
    h.poll();
    let start = Instant::now();
    while d.bytes_pending() == 0 {
        assert!(start.elapsed() < Duration::from_secs(30), "kein append");
        std::thread::sleep(Duration::from_millis(5));
    }
    // Der Job fragt `cancelled` nie ab: nur die Gnadenfrist beendet ihn hart.
    h.cancel_job(FAELLE, 1);
    let (_, jobs) = fertig(&mut h, 1, Duration::from_secs(10));
    assert_eq!(jobs[0].outcome, JobOutcome::Cancelled);
    // Danach rührt nichts mehr den Ordner an: kein Anhang, keine Zwischendatei, gleiche Belegung.
    std::thread::sleep(Duration::from_millis(300));
    assert!(!part.exists());
    assert_eq!(d.bytes_pending(), 0);
    assert_eq!((d.usage(), d.list(Area::Cache, "").unwrap()), vorher);
    d.append(Area::Cache, "job.bin", b"neu").unwrap();
    d.finish(Area::Cache, "job.bin").unwrap();
    assert_eq!(d.read(Area::Cache, "job.bin").unwrap(), b"neu");
    drop(d);
    aufraeumen(&p);
}
