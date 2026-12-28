//! Absturzbericht: Panic-Hook, Berichtstext, Dateiname.
//!
//! Tests, die den globalen Hook setzen, laufen nacheinander (gemeinsame Sperre) und stellen
//! den vorherigen Hook wieder her.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use planora_app::crash::{self, ReportInput};
use planora_app::diag::{Diag, Level, Step};
use planora_app::feedback::{self, Personal};

/// Nur ein Test zur Zeit darf den globalen Hook tauschen.
static HOOK_LOCK: Mutex<()> = Mutex::new(());

fn time() -> jiff::civil::DateTime {
    jiff::civil::date(2026, 10, 26).at(14, 3, 22, 0)
}

fn input() -> ReportInput {
    ReportInput {
        version: "0.2.0-dev.1".into(),
        message: "Index außerhalb".into(),
        location: "crates/planora-app/src/app.rs:10:5".into(),
        thread: "main".into(),
        backtrace: "0: planora_app::app::run".into(),
        addresses: None,
        steps: vec![Step {
            time: "14:03:20".into(),
            label: "Skizze extrudieren".into(),
        }],
        log: vec!["2026-10-26T13:03:19Z INFO Start".into()],
        document: Some(PathBuf::from("Teil.pcad")),
        time: time(),
    }
}

fn temp_dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!(
        "planora-crash-{name}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    let _ = std::fs::remove_dir_all(&d);
    d
}

fn leaked_diag() -> &'static Mutex<Diag> {
    Box::leak(Box::new(Mutex::new(Diag::in_memory())))
}

fn reports(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir)
        .map(|it| it.filter_map(|e| e.ok().map(|e| e.path())).collect())
        .unwrap_or_default();
    v.sort();
    v
}

/// Setzt den Hook aus [`crash::hook_with`] mit einem Zähler als `previous`, führt `f` aus und
/// stellt den alten Hook wieder her.
fn with_hook(dir: &Path, diag: &'static Mutex<Diag>, f: impl FnOnce()) -> usize {
    let _g = HOOK_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let count = Arc::new(AtomicUsize::new(0));
    let c = count.clone();
    let old = std::panic::take_hook();
    let hook = crash::hook_with(
        dir.to_path_buf(),
        crash::UserMask::none(),
        diag,
        Box::new(move |_| {
            c.fetch_add(1, Ordering::SeqCst);
        }),
    );
    std::panic::set_hook(hook);
    f();
    std::panic::set_hook(old);
    count.load(Ordering::SeqCst)
}

fn panic_in_thread(name: &str, f: impl FnOnce() + Send + 'static) {
    let h = std::thread::Builder::new()
        .name(name.into())
        .spawn(f)
        .expect("Faden startet");
    assert!(h.join().is_err(), "der Faden muss paniken");
}

#[test]
fn report_text_has_all_sections() {
    let t = crash::report_text(&input());
    for s in [
        "Version",
        "Error",
        "Location",
        "Thread",
        "Last steps",
        "Log",
        "Backtrace",
        "Addresses (for Dennis):\nnot available",
    ] {
        assert!(t.contains(s), "Abschnitt {s} fehlt in:\n{t}");
    }
    assert!(t.contains("0.2.0-dev.1"));
    assert!(t.contains("Index außerhalb"));
    assert!(t.contains("app.rs:10:5"));
    assert!(t.contains("14:03:20 Skizze extrudieren"));
    assert!(t.contains("INFO Start"));
    assert!(t.contains("planora_app::app::run"));
    assert!(t.contains("Teil.pcad"));
}

#[test]
fn report_file_name_format() {
    assert_eq!(
        crash::report_file_name(time()),
        "absturz-2026-10-26_14-03-22.txt"
    );
    assert!(!crash::report_file_name(time()).contains(':'));
    assert_eq!(crash::CRASH_DIR, "abstuerze");
    assert_eq!(crash::LOG_LINES_IN_REPORT, 100);
}

#[test]
fn write_report_adds_suffix_on_collision() {
    let dir = temp_dir("kollision");
    let a = crash::write_report(&dir, &input(), &crash::UserMask::none()).expect("erster Bericht");
    let b = crash::write_report(&dir, &input(), &crash::UserMask::none()).expect("zweiter Bericht");
    assert_eq!(
        a.file_name().and_then(|n| n.to_str()),
        Some("absturz-2026-10-26_14-03-22.txt")
    );
    assert_eq!(
        b.file_name().and_then(|n| n.to_str()),
        Some("absturz-2026-10-26_14-03-22_2.txt")
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn panicking_thread_writes_a_report_and_calls_previous_hook() {
    let dir = temp_dir("einfach");
    let calls = with_hook(&dir, leaked_diag(), || {
        panic_in_thread("absturz-faden", || panic!("Testpanik"));
    });
    assert_eq!(calls, 1);
    let files = reports(&dir);
    assert_eq!(files.len(), 1, "genau ein Bericht: {files:?}");
    let text = std::fs::read_to_string(&files[0]).expect("lesbar");
    assert!(text.contains("Testpanik"), "{text}");
    assert!(text.contains("crash.rs"), "{text}");
    assert!(text.contains("absturz-faden"), "{text}");
    // Rücksprungadressen: unter Windows mit Bau-Kennung und Rahmen in der eigenen exe, sonst
    // „nicht verfügbar“.
    let section = text
        .split_once("Addresses (for Dennis):\n")
        .map(|(_, s)| s)
        .expect("Abschnitt Adressen fehlt");
    if cfg!(windows) {
        assert!(section.contains("PDB-GUID: "), "{section}");
        assert!(section.contains(".exe+0x"), "{section}");
    } else {
        assert!(section.starts_with("not available"), "{section}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn hook_does_not_block_when_diag_is_locked() {
    let dir = temp_dir("gesperrt");
    let diag = leaked_diag();
    let start = Instant::now();
    let calls = with_hook(&dir, diag, || {
        let _held = diag.lock().expect("Sperre");
        panic_in_thread("gesperrt", || panic!("Panik bei Sperre"));
    });
    assert!(start.elapsed() < Duration::from_secs(5));
    assert_eq!(calls, 1);
    let files = reports(&dir);
    assert_eq!(files.len(), 1);
    let text = std::fs::read_to_string(&files[0]).expect("lesbar");
    assert!(text.contains("not available"), "{text}");
    assert!(text.contains("Panik bei Sperre"), "{text}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn panic_inside_the_hook_is_swallowed() {
    // Der Berichtsordner ist eine Datei: Schreiben scheitert, der Hook bleibt ruhig.
    let base = temp_dir("datei");
    std::fs::create_dir_all(&base).expect("Ordner");
    let dir = base.join("abstuerze");
    std::fs::write(&dir, "keine Mappe").expect("Datei");
    let calls = with_hook(&dir, leaked_diag(), || {
        panic_in_thread("datei", || panic!("Panik ohne Ordner"));
    });
    assert_eq!(calls, 1, "der vorherige Hook wird trotzdem gerufen");
    assert!(dir.is_file());
    assert_eq!(reports(&base).len(), 1, "nur die Datei selbst");
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn two_panics_write_two_reports() {
    let dir = temp_dir("zwei");
    let calls = with_hook(&dir, leaked_diag(), || {
        panic_in_thread("eins", || panic!("erste Panik"));
        panic_in_thread("zwei", || panic!("zweite Panik"));
    });
    assert_eq!(calls, 2);
    assert_eq!(reports(&dir).len(), 2);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn non_string_payload_is_unknown() {
    let dir = temp_dir("zahl");
    let calls = with_hook(&dir, leaked_diag(), || {
        panic_in_thread("zahl", || std::panic::panic_any(42_i32));
    });
    assert_eq!(calls, 1);
    let files = reports(&dir);
    assert_eq!(files.len(), 1);
    let text = std::fs::read_to_string(&files[0]).expect("lesbar");
    assert!(text.contains("unknown"), "{text}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn report_keeps_steps_and_100_log_lines() {
    let dir = temp_dir("zeilen");
    let diag = leaked_diag();
    {
        let mut d = diag.lock().expect("Sperre");
        d.step("Skizze anlegen");
        d.step("Extrudieren");
        for i in 0..150 {
            d.log(Level::Info, &format!("Zeile {i:03}"));
        }
    }
    with_hook(&dir, diag, || {
        panic_in_thread("zeilen", || panic!("Panik mit Protokoll"));
    });
    let files = reports(&dir);
    assert_eq!(files.len(), 1);
    let text = std::fs::read_to_string(&files[0]).expect("lesbar");
    assert!(text.contains("Skizze anlegen"));
    assert!(text.contains("Extrudieren"));
    assert!(!text.contains("Zeile 049"), "nur die letzten 100 Zeilen");
    assert!(text.contains("Zeile 050"));
    assert!(text.contains("Zeile 149"));
    let n = text.lines().filter(|l| l.contains("INFO Zeile")).count();
    assert_eq!(n, crash::LOG_LINES_IN_REPORT);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn shown_report_is_sanitized() {
    let mut i = input();
    i.backtrace = "0: planora_app::app::run\n  at C:\\Users\\Mustermann\\src\\app.rs:10".into();
    i.document = Some(PathBuf::from(r"C:\Users\Mustermann\Kunde\Teil.pcad"));
    let raw = crash::report_text(&i);
    assert!(raw.contains("Mustermann"), "unbereinigt gespeichert");
    let who = Personal {
        user_names: vec!["Mustermann".into()],
        home_dirs: vec![r"C:\Users\Mustermann".into()],
        project_paths: vec![],
    };
    let shown = feedback::sanitize(&raw, &who);
    assert!(!shown.contains("Mustermann"), "{shown}");
    assert!(!shown.contains("Kunde"), "{shown}");
    assert!(shown.contains("Teil.pcad"), "{shown}");
}

#[test]
fn diag_keeps_current_document() {
    let mut d = Diag::in_memory();
    assert_eq!(d.current_document(), None);
    d.set_document(Some(PathBuf::from("Teil.pcad")));
    assert_eq!(d.current_document(), Some(PathBuf::from("Teil.pcad")));
    d.set_document(None);
    assert_eq!(d.current_document(), None);
}

/// Eine Panik, die der Code selbst abfängt (etwa beim Erstellen einer Vorschau), ist kein
/// Absturz: kein Bericht, nur eine Protokollzeile; der vorherige Hook läuft trotzdem. Danach
/// (auch nach der Panik) gilt wieder alles wie sonst.
#[test]
fn expected_panic_writes_no_report() {
    let dir = temp_dir("erwartet");
    let diag = leaked_diag();
    let calls = with_hook(&dir, diag, || {
        panic_in_thread("erwartet", || {
            let caught = std::panic::catch_unwind(|| {
                crash::expected_panics(|| -> () { panic!("abgefangene Testpanik") })
            });
            assert!(caught.is_err());
            assert_eq!(crash::expected_panics(|| 7), 7);
            // Der Merker ist wieder aus: diese Panik ist ein Absturz.
            panic!("echte Testpanik");
        });
    });
    assert_eq!(calls, 2, "der vorherige Hook läuft bei beiden");
    let files = reports(&dir);
    assert_eq!(files.len(), 1, "nur die echte Panik: {files:?}");
    let text = std::fs::read_to_string(&files[0]).expect("lesbar");
    assert!(text.contains("echte Testpanik"), "{text}");
    let lines = diag.lock().unwrap().recent_lines(50).join("\n");
    assert!(lines.contains(crash::CAUGHT_LINE), "{lines}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Schlussreview r2: Eine Panik im abgefangenen Bau der Analyse-Pipeline (planora-render) ist
/// kein Absturz: kein Bericht, nur [`crash::CAUGHT_LINE`]; danach gilt wieder alles wie sonst.
#[test]
fn caught_analysis_build_panic_writes_no_report() {
    let dir = temp_dir("analyse-bau");
    let diag = leaked_diag();
    let calls = with_hook(&dir, diag, || {
        panic_in_thread("analyse-bau", || {
            let caught = planora_render::gpu::catch_analysis_panic(|| -> () {
                panic!("abgefangene Panik im Analyse-Bau")
            });
            assert!(caught.is_err());
            assert!(!planora_render::gpu::analysis_panic_caught());
            panic!("echte Testpanik");
        });
    });
    assert_eq!(calls, 2, "der vorherige Hook läuft bei beiden");
    let files = reports(&dir);
    assert_eq!(files.len(), 1, "nur die echte Panik: {files:?}");
    let text = std::fs::read_to_string(&files[0]).expect("lesbar");
    assert!(text.contains("echte Testpanik"), "{text}");
    let lines = diag.lock().unwrap().recent_lines(50).join("\n");
    assert!(lines.contains(crash::CAUGHT_LINE), "{lines}");
    let _ = std::fs::remove_dir_all(&dir);
}

// ---- Nacharbeit E3: ohne Benutzernamen, Begleitdatei, gekürzter Ablauf ------------------------

fn mask() -> crash::UserMask {
    crash::UserMask::from_values(Some("Mustermann"), None, Some(r"C:\Users\Mustermann"))
}

#[test]
fn report_names_only_the_document_file() {
    let mut i = input();
    i.document = Some(PathBuf::from(r"C:\Users\Mustermann\Kunde\Unbenannt 1.pcad"));
    let t = crash::report_text(&i);
    assert!(t.contains("Document: Unbenannt 1.pcad\n"), "{t}");
    assert!(!t.contains("Kunde"), "{t}");
    assert!(!t.contains("Mustermann"), "{t}");
}

#[test]
fn user_mask_replaces_profile_in_all_forms() {
    let m = mask();
    let ph = crash::USER_PLACEHOLDER;
    assert_eq!(ph, "<user>");
    assert_eq!(
        m.apply(r"Ort: C:\Users\Mustermann\src\a.rs:1:2"),
        format!(r"Ort: {ph}\src\a.rs:1:2")
    );
    assert_eq!(
        m.apply(r"lade \\?\C:\Users\Mustermann\AppData\x"),
        format!(r"lade {ph}\AppData\x")
    );
    assert_eq!(
        m.apply(r"at c:\users\MUSTERMANN\.cargo\registry"),
        format!(r"at {ph}\.cargo\registry"),
        "Groß/klein egal"
    );
    assert_eq!(
        m.apply("at /home/Mustermann/.cargo/x.rs"),
        format!("at {ph}/.cargo/x.rs")
    );
    assert_eq!(
        m.apply(r"D:\Users\Mustermann\x"),
        format!(r"{ph}\x"),
        "anderes Laufwerk über den Namen"
    );
    assert_eq!(
        m.apply("C:/Users/Mustermann/x"),
        format!("{ph}/x"),
        "Schrägstriche"
    );
    // Ein längerer Name, der nur so anfängt, bleibt ganz (kein halber Name im Bericht).
    assert_eq!(
        m.apply(r"C:\Users\Mustermanns\x"),
        r"C:\Users\Mustermanns\x"
    );
    assert_eq!(m.apply("ohne Pfad"), "ohne Pfad");
    assert_eq!(
        crash::UserMask::none().apply(r"C:\Users\A\x"),
        r"C:\Users\A\x"
    );
    // Umlaute im Namen.
    let u = crash::UserMask::from_values(Some("Max Müller"), None, None);
    assert_eq!(u.apply(r"C:\Users\Max Müller\a"), format!(r"{ph}\a"));
}

#[test]
fn written_report_has_no_user_name_and_keeps_the_path_aside() {
    let dir = temp_dir("benutzer");
    let mut i = input();
    let doc = PathBuf::from(r"C:\Users\Mustermann\Kunde\Unbenannt 1.pcad");
    i.document = Some(doc.clone());
    i.location = r"C:\Users\Mustermann\.cargo\registry\egui\src\lib.rs:3:4".into();
    i.log = vec![r"2026-10-26T13:03:19Z INFO lade \\?\C:\Users\Mustermann\AppData\x".into()];
    i.backtrace =
        "   0: planora_app::app::run\n             at /home/mustermann/src/app.rs:10:5\n".into();
    let path = crash::write_report(&dir, &i, &mask()).expect("Bericht");
    let text = std::fs::read_to_string(&path).expect("lesbar");
    assert!(
        !text.to_lowercase().contains("mustermann"),
        "kein Benutzername: {text}"
    );
    assert!(text.contains(r"Location: <user>\.cargo"), "{text}");
    assert!(text.contains("Document: Unbenannt 1.pcad"), "{text}");
    // Der volle Pfad liegt in der Begleitdatei (wird nie angehängt).
    let side = crash::companion_path(&path);
    assert_eq!(
        side.file_name().and_then(|n| n.to_str()),
        Some("absturz-2026-10-26_14-03-22.dokument")
    );
    assert_eq!(crash::report_project(&path), Some(doc));
    // Ohne Dokument keine Begleitdatei.
    let mut j = input();
    j.document = None;
    let p2 = crash::write_report(&dir, &j, &mask()).expect("Bericht");
    assert!(!crash::companion_path(&p2).exists());
    assert_eq!(crash::report_project(&p2), None);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn old_reports_with_a_full_path_still_name_the_project() {
    let dir = temp_dir("alt");
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join("absturz-2026-10-01_10-00-00.txt");
    // Ein voller Pfad des jeweiligen Systems.
    let full = if cfg!(windows) {
        r"D:\Projekte\Halter.pcad"
    } else {
        "/projekte/Halter.pcad"
    };
    std::fs::write(&p, format!("Version: 1\nDokument: {full}\n")).unwrap();
    assert_eq!(crash::report_project(&p), Some(PathBuf::from(full)));
    std::fs::write(&p, "Dokument: Halter.pcad\n").unwrap();
    assert_eq!(
        crash::report_project(&p),
        None,
        "nur ein Name: nicht auffindbar"
    );
    // Neuere, englische Berichte.
    std::fs::write(&p, format!("Version: 1\nDocument: {full}\n")).unwrap();
    assert_eq!(crash::report_project(&p), Some(PathBuf::from(full)));
    std::fs::write(&p, "Document: none\n").unwrap();
    assert_eq!(crash::report_project(&p), None);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Ein Ablauf wie von `Backtrace::force_capture` im Hook: erst Hook und Rust-Innereien.
fn long_backtrace() -> String {
    let mut b = String::new();
    let mut n = 0;
    let mut frame = |b: &mut String, f: &str| {
        b.push_str(&format!(
            "  {n:>2}: {f}\n             at /rustc/abc/src/x.rs:1:1\n"
        ));
        n += 1;
    };
    frame(&mut b, "std::backtrace::Backtrace::force_capture");
    frame(&mut b, "planora_app::crash::collect");
    frame(&mut b, "planora_app::crash::hook_with::{{closure}}");
    frame(&mut b, "std::panicking::rust_panic_with_hook");
    frame(&mut b, "core::panicking::panic_fmt");
    frame(&mut b, "planora_app::app::PlanoraApp::logic");
    for i in 0..60 {
        frame(&mut b, &format!("egui::context::run_{i}"));
    }
    b
}

#[test]
fn backtrace_starts_at_own_frames_and_is_cut_to_40_lines() {
    assert_eq!(crash::BACKTRACE_LINES, 40);
    let t = crash::trim_backtrace(&long_backtrace());
    let lines: Vec<&str> = t.lines().collect();
    assert!(
        lines[0].contains("planora_app::app::PlanoraApp::logic"),
        "{t}"
    );
    assert_eq!(lines.len(), 41, "40 Zeilen und „…“: {t}");
    assert_eq!(lines[40], "…");
    assert!(!t.contains("crash::collect") && !t.contains("rust_panic_with_hook"));
    // Kurz: bleibt ganz, ohne „…“.
    let short = "   0: planora_app::app::run\n             at src/app.rs:1:1\n";
    assert_eq!(crash::trim_backtrace(short), short.trim_end());
    // Nur unbekannte Rahmen: vom Anfang an gekürzt.
    let unknown: String = (0..50).map(|i| format!("  {i}: <unknown>\n")).collect();
    let t = crash::trim_backtrace(&unknown);
    assert_eq!(t.lines().count(), 41);
    // Der Bericht nimmt den gekürzten Ablauf.
    let mut i = input();
    i.backtrace = long_backtrace();
    let r = crash::report_text(&i);
    assert!(!r.contains("egui::context::run_59"), "{r}");
    assert!(r.contains("planora_app::app::PlanoraApp::logic"));
}

// ---- Skizzen 9: Panik in einem fremden Leser ----------------------------------------------

/// Leser, der wie eine kaputte Bibliothek in Panik gerät.
fn panicking_reader(_: &[u8], _: &dyn Fn() -> bool) -> Result<u8, planora_exchange::ExchangeError> {
    panic!("Leserpanik im Test")
}

/// Gerät ein DXF-, SVG- oder Bildleser in Panik, meldet das Fenster „Datei kaputt“, und es
/// entsteht kein Absturzbericht (sonst fragte der nächste Start nach einem Absturz).
#[test]
fn a_panicking_reader_gives_an_error_and_no_report() {
    use planora_app::insert::{BackgroundRead, ReadSpec, guarded};
    use planora_exchange::ExchangeError;
    let dir = temp_dir("leserpanik");
    // Die Datei liegt außerhalb des Berichtsordners, der leer bleiben muss.
    let src = temp_dir("leserpanik-datei");
    std::fs::create_dir_all(&src).expect("Ordner");
    let file = src.join("kaputt.dxf");
    std::fs::write(&file, b"0\nEOF\n").expect("schreibbar");
    let diag = leaked_diag();
    let mut result = None;
    let mut decoded = None;
    with_hook(&dir, diag, || {
        let mut r = BackgroundRead::start(
            file.clone(),
            ReadSpec {
                max_bytes: 1024,
                too_large: ExchangeError::DxfTooLarge,
                read: panicking_reader,
                broken: ExchangeError::DxfBroken,
            },
        );
        result = r.wait();
        // Derselbe Schutz für das Entschlüsseln der Leinwandbilder.
        decoded = Some(
            std::thread::spawn(|| {
                guarded::<u8>(ExchangeError::ImageBroken, || panic!("Bildpanik im Test"))
            })
            .join()
            .expect("kein Fadenende durch die Panik"),
        );
    });
    assert_eq!(
        result,
        Some(Err(ExchangeError::DxfBroken("internal error".into())))
    );
    assert_eq!(
        decoded,
        Some(Err(ExchangeError::ImageBroken("internal error".into())))
    );
    assert!(
        reports(&dir).is_empty(),
        "kein Bericht: {:?}",
        reports(&dir)
    );
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&src);
}

/// Rechnet eine Vorschau auf mehreren Fäden und einer davon panikt, fängt der Arbeiter das ab: kein
/// Absturzbericht, auch wenn die Panik nicht in seinem eigenen Faden entsteht.
#[test]
fn a_panic_in_a_thread_of_a_preview_writes_no_report() {
    use planora_app::thumbnail_cache::{Thumb, ThumbKey};
    use planora_app::thumbnail_worker::{ThumbRequest, ThumbWorker};
    let dir = temp_dir("vorschau-faden");
    let diag = leaked_diag();
    let mut done = Vec::new();
    let calls = with_hook(&dir, diag, || {
        let worker = ThumbWorker::start_with(|_| {
            rayon::broadcast(|c| {
                assert!(c.num_threads() > 1, "mehrere Fäden");
                assert!(c.index() + 1 < c.num_threads(), "Testpanik im Rechenfaden");
            });
            unreachable!()
        });
        let request = |n: u32| ThumbRequest {
            dir: format!("Dokument {n}").into(),
            key: ThumbKey::new("a", n, "Haupt", true),
        };
        worker.set_queue(vec![request(1), request(2)], vec![]);
        assert!(worker.wait_idle(Duration::from_secs(30)));
        done = worker.poll();
    });
    assert_eq!(calls, 2, "der vorherige Hook läuft bei beiden");
    let failed =
        |d: &&planora_app::thumbnail_worker::ThumbDone| matches!(d.outcome.thumb, Thumb::Failed(_));
    assert_eq!(done.iter().filter(failed).count(), 2);
    let files = reports(&dir);
    assert!(files.is_empty(), "{files:?}");
    let _ = std::fs::remove_dir_all(&dir);
}
