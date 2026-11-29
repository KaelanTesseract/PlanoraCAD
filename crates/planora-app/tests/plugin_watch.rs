//! Plug-ins Etappe 7, Task 13: die Dateiüberwachung der Entwicklungs-Plug-ins. Falsche Uhr,
//! der Stand der `.wasm` kommt aus einer Tabelle (kein Dateizugriff).

use planora_app::plugin_watch::{DevWatch, POLL, SETTLE, Stamp};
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
