//! Plug-ins Etappe 7, Task 13: die Dateiüberwachung der Entwicklungs-Plug-ins. Falsche Uhr,
//! der Stand der `.wasm` kommt aus einer Tabelle (kein Dateizugriff).

use planora_app::plugin_watch::{DevWatch, POLL, Probe, SETTLE, Stamp, probe};
use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

fn stand(len: u64, sek: u64) -> Stamp {
    Stamp {
        len,
        modified: SystemTime::UNIX_EPOCH + Duration::from_secs(sek),
    }
}

fn pfad() -> PathBuf {
    PathBuf::from("plugin.wasm")
}

#[test]
fn unveraendert_kein_laden() {
    let t0 = Instant::now();
    let mut w = DevWatch::new();
    w.track("a", pfad(), Some(stand(5, 1)));
    for ms in (0..10_000).step_by(100) {
        let now = t0 + Duration::from_millis(ms);
        assert!(w.tick(now, &|_: &Path| Some(stand(5, 1))).is_empty());
    }
}

#[test]
fn halb_geschriebene_wasm_laedt_einmal() {
    let t0 = Instant::now();
    let mut w = DevWatch::new();
    w.track("a", pfad(), Some(stand(5, 1)));
    // Die Datei wächst ab 1,0 s in 300-ms-Schritten (10, 20, 30), danach ist sie still.
    let tabelle = |ms: u64| match ms {
        0..1000 => stand(5, 1),
        1000..1300 => stand(10, 2),
        1300..1600 => stand(20, 2),
        _ => stand(30, 3),
    };
    let mut geladen = Vec::new();
    for ms in (0..6000u64).step_by(100) {
        let now = t0 + Duration::from_millis(ms);
        for id in w.tick(now, &|_: &Path| Some(tabelle(ms))) {
            geladen.push((id, ms));
        }
    }
    assert_eq!(geladen.len(), 1, "genau einmal: {geladen:?}");
    assert_eq!(geladen[0].0, "a");
    assert!(
        geladen[0].1 >= 1600 + SETTLE.as_millis() as u64,
        "erst nach der Ruhezeit: {geladen:?}"
    );
}

#[test]
fn fehlende_datei_kein_laden() {
    let t0 = Instant::now();
    let mut w = DevWatch::new();
    w.track("a", pfad(), Some(stand(5, 1)));
    for ms in (0..5000).step_by(100) {
        let now = t0 + Duration::from_millis(ms);
        assert!(w.tick(now, &|_: &Path| None).is_empty());
    }
}

#[test]
fn hoechstens_einmal_je_sekunde_gefragt() {
    let t0 = Instant::now();
    let mut w = DevWatch::new();
    w.track("a", pfad(), Some(stand(5, 1)));
    let fragen = Cell::new(0u32);
    let frage = |_: &Path| {
        fragen.set(fragen.get() + 1);
        Some(stand(5, 1))
    };
    for ms in (0..=10_000u64).step_by(50) {
        w.tick(t0 + Duration::from_millis(ms), &frage);
    }
    // 10 Sekunden: höchstens 11 Abfragen (bei 0 s und dann je Sekunde), nie mehr.
    assert!(fragen.get() <= 11, "{} Abfragen", fragen.get());
    assert!(fragen.get() >= 10);
    assert_eq!(POLL, Duration::from_secs(1));
    assert_eq!(SETTLE, Duration::from_millis(500));
}

#[test]
fn nach_laden_neuer_stand_gilt() {
    let t0 = Instant::now();
    let mut w = DevWatch::new();
    w.track("a", pfad(), Some(stand(5, 1)));
    let mut anzahl = 0;
    for ms in (0..8000u64).step_by(100) {
        let s = if ms >= 500 { stand(9, 2) } else { stand(5, 1) };
        anzahl += w
            .tick(t0 + Duration::from_millis(ms), &|_: &Path| Some(s))
            .len();
    }
    assert_eq!(anzahl, 1, "ohne weitere Änderung kein zweites Mal");
    // Eine weitere Änderung lädt wieder, ein Entfernen beendet die Überwachung.
    let mut mehr = 0;
    for ms in (8000..12_000u64).step_by(100) {
        mehr += w
            .tick(t0 + Duration::from_millis(ms), &|_: &Path| {
                Some(stand(11, 3))
            })
            .len();
    }
    assert_eq!(mehr, 1);
    w.untrack("a");
    assert!(w.is_empty());
    assert!(
        w.tick(t0 + Duration::from_secs(20), &|_: &Path| Some(stand(1, 9)))
            .is_empty()
    );
}

#[test]
fn kaputte_wasm_wird_nicht_jede_sekunde_neu_versucht() {
    // Nach der Rückgabe gilt der Stand als gesehen, egal ob das Laden gelang.
    let t0 = Instant::now();
    let mut w = DevWatch::new();
    w.track("a", pfad(), Some(stand(5, 1)));
    let mut anzahl = 0;
    for ms in (0..6000u64).step_by(100) {
        anzahl += w
            .tick(t0 + Duration::from_millis(ms), &|_: &Path| {
                Some(stand(0, 2))
            })
            .len();
    }
    assert_eq!(anzahl, 1);
}

#[test]
fn write_during_load_triggers_reload() {
    // L-E7-010: Der Stand wird vor dem Laden genommen (5/1). Während des Ladens schreibt jemand
    // noch einmal (7/2): das weicht ab und lädt genau noch einmal, nach der Ruhezeit.
    let t0 = Instant::now();
    let mut w = DevWatch::new();
    w.track("a", pfad(), Some(stand(5, 1)));
    let mut geladen = Vec::new();
    for ms in (0..6000u64).step_by(100) {
        let now = t0 + Duration::from_millis(ms);
        for id in w.tick(now, &|_: &Path| Some(stand(7, 2))) {
            geladen.push((id, ms));
        }
    }
    assert_eq!(geladen.len(), 1, "{geladen:?}");
    // Mit dem Stand nach dem Laden aufgenommen (der alte Fehler) ginge das Schreiben verloren.
    let mut w = DevWatch::new();
    w.track("a", pfad(), Some(stand(7, 2)));
    for ms in (0..6000u64).step_by(100) {
        let now = t0 + Duration::from_millis(ms);
        assert!(w.tick(now, &|_: &Path| Some(stand(7, 2))).is_empty());
    }
}

#[test]
fn unreadable_mtime_is_not_missing() {
    // L-E7-012: Eine unlesbare Änderungszeit ist „unverändert“ (kein Laden, auch nicht beim
    // Wechsel dorthin und zurück), mit genau einem Hinweis; nur `Missing` ist fehlend.
    let t0 = Instant::now();
    let mut w = DevWatch::new();
    w.track("a", pfad(), Some(stand(5, 1)));
    for ms in (0..5000).step_by(100) {
        let now = t0 + Duration::from_millis(ms);
        assert!(w.tick(now, &|_: &Path| Probe::Unreadable).is_empty());
    }
    assert_eq!(w.take_notices(), ["a"], "ein Hinweis, nicht je Abfrage");
    assert!(w.take_notices().is_empty());
    // Wieder lesbar und unverändert: kein Laden; ein neuer Ausfall meldet wieder.
    for ms in (5000..7000).step_by(100) {
        let now = t0 + Duration::from_millis(ms);
        assert!(
            w.tick(now, &|_: &Path| Probe::Stamp(stand(5, 1)))
                .is_empty()
        );
    }
    for ms in (7000..9000).step_by(100) {
        let now = t0 + Duration::from_millis(ms);
        assert!(w.tick(now, &|_: &Path| Probe::Unreadable).is_empty());
    }
    assert_eq!(w.take_notices(), ["a"]);
    // Fehlend ist etwas anderes: kein Hinweis.
    for ms in (9000..11_000).step_by(100) {
        let now = t0 + Duration::from_millis(ms);
        assert!(w.tick(now, &|_: &Path| Probe::Missing).is_empty());
    }
    assert!(w.take_notices().is_empty());
    // Die echte Abfrage: eine fehlende Datei ist `Missing`, eine vorhandene hat einen Stand.
    let dir = std::env::temp_dir().join(format!("planora-watch-probe-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    assert_eq!(probe(&dir.join("gibt-es-nicht.wasm")), Probe::Missing);
    std::fs::write(dir.join("da.wasm"), b"x").unwrap();
    assert!(matches!(probe(&dir.join("da.wasm")), Probe::Stamp(s) if s.len == 1));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn repaint_only_for_living_plugins() {
    // L-E7-011: Auch ein gescheitertes bleibt überwacht (es lädt bei einem neuen Bau), hält aber
    // kein Neuzeichnen in Gang.
    let t0 = Instant::now();
    let mut w = DevWatch::new();
    w.track("gut", pfad(), Some(stand(5, 1)));
    w.track("kaputt", pfad(), Some(stand(5, 1)));
    assert!(w.wants_repaint(&|id| id == "gut"));
    assert!(!w.wants_repaint(&|_| false));
    // Nur gescheiterte (hier: „kaputt“) halten es nicht in Gang.
    assert!(!w.wants_repaint(&|id| id != "kaputt" && id != "gut"));
    let due = w.tick(t0, &|_: &Path| Some(stand(9, 2)));
    assert!(due.is_empty());
    let due = w.tick(t0 + Duration::from_secs(2), &|_: &Path| Some(stand(9, 2)));
    assert_eq!(due, ["gut", "kaputt"], "auch das gescheiterte lädt");
}

#[test]
fn failed_poller_wakes_only_on_change() {
    // L-E7-011: Für ein gescheitertes Plug-in läuft ein Faden, der die Oberfläche nur weckt, wenn
    // die Datei vom geladenen Stand abweicht.
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    let dir = std::env::temp_dir().join(format!("planora-watch-poller-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let wasm = dir.join("plugin.wasm");
    std::fs::write(&wasm, b"alt").unwrap();
    let alt = planora_app::plugin_watch::file_stamp(&wasm);
    let mut w = DevWatch::new();
    w.track("a", wasm.clone(), alt);
    let geweckt = Arc::new(AtomicUsize::new(0));
    let z = Arc::clone(&geweckt);
    let wecken: Arc<dyn Fn() + Send + Sync> = Arc::new(move || {
        z.fetch_add(1, Ordering::SeqCst);
    });
    // Gesund: kein Faden, kein Wecken.
    w.watch_failed(&|_| false, Arc::clone(&wecken));
    std::thread::sleep(POLL * 2);
    assert_eq!(geweckt.load(Ordering::SeqCst), 0);
    // Gescheitert und unverändert: wacht, weckt aber nicht.
    w.watch_failed(&|_| true, Arc::clone(&wecken));
    std::thread::sleep(POLL * 2 + Duration::from_millis(300));
    assert_eq!(
        geweckt.load(Ordering::SeqCst),
        0,
        "ohne Änderung kein Wecken"
    );
    // Änderung: es weckt.
    std::fs::write(&wasm, b"neu und laenger").unwrap();
    let start = Instant::now();
    while geweckt.load(Ordering::SeqCst) == 0 {
        assert!(start.elapsed() < Duration::from_secs(10), "nie geweckt");
        std::thread::sleep(Duration::from_millis(50));
    }
    // Wieder gesund: der Faden endet, es kommt nichts mehr.
    w.watch_failed(&|_| false, wecken);
    std::thread::sleep(POLL / 2);
    let n = geweckt.load(Ordering::SeqCst);
    std::thread::sleep(POLL * 2);
    assert_eq!(geweckt.load(Ordering::SeqCst), n);
    let _ = std::fs::remove_dir_all(&dir);
}
