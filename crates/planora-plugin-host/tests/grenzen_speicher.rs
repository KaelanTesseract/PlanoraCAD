//! Grenzen vor dem Kopieren (Plug-ins Etappe 3, Task 3): Riesenwerte aus dem Plug-in dürfen im
//! Programm höchstens die Grenze plus einen kleinen festen Rest an Speicher belegen, bevor sie
//! abgelehnt werden.
//!
//! Eigene Testdatei, weil der zählende Allokator hier für den ganzen Prozess gilt; die Tests laufen
//! hinter einem `Mutex` nacheinander. Der Speicher des Plug-ins selbst (lineare Speicher von
//! wasmtime) kommt nicht über den Allokator und zählt nicht mit.

use planora_plugin_host::package::Package;
use planora_plugin_host::runtime::{
    Dialog, Engine, HostCalls, HostInfo, Instance, Level, PluginError, Right,
};
use std::alloc::{GlobalAlloc, Layout, System};
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Zählt die belegten Bytes (jetzt und höchstens seit dem letzten [`Zaehler::reset_peak`]).
struct Zaehler;

static JETZT: AtomicUsize = AtomicUsize::new(0);
static SPITZE: AtomicUsize = AtomicUsize::new(0);

impl Zaehler {
    fn mehr(n: usize) {
        let jetzt = JETZT.fetch_add(n, Ordering::SeqCst) + n;
        SPITZE.fetch_max(jetzt, Ordering::SeqCst);
    }

    fn weniger(n: usize) {
        JETZT.fetch_sub(n, Ordering::SeqCst);
    }

    fn reset_peak(&self) {
        SPITZE.store(JETZT.load(Ordering::SeqCst), Ordering::SeqCst);
    }

    fn now(&self) -> usize {
        JETZT.load(Ordering::SeqCst)
    }

    fn peak(&self) -> usize {
        SPITZE.load(Ordering::SeqCst)
    }
}

// SAFETY: reicht alles an `System` weiter und zählt nur mit.
unsafe impl GlobalAlloc for Zaehler {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let p = unsafe { System.alloc(layout) };
        if !p.is_null() {
            Self::mehr(layout.size());
        }
        p
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        let p = unsafe { System.alloc_zeroed(layout) };
        if !p.is_null() {
            Self::mehr(layout.size());
        }
        p
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) };
        Self::weniger(layout.size());
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        let p = unsafe { System.realloc(ptr, layout, new_size) };
        if !p.is_null() {
            if new_size >= layout.size() {
                Self::mehr(new_size - layout.size());
            } else {
                Self::weniger(layout.size() - new_size);
            }
        }
        p
    }
}

#[global_allocator]
static ZAEHLER: Zaehler = Zaehler;

/// Die Tests messen den ganzen Prozess: einer nach dem anderen.
static NACHEINANDER: Mutex<()> = Mutex::new(());

/// Höchster zusätzlicher Speicher (Bytes) während `f`.
fn spitze(f: impl FnOnce()) -> usize {
    ZAEHLER.reset_peak();
    let a = ZAEHLER.now();
    f();
    ZAEHLER.peak().saturating_sub(a)
}

/// Der feste Rest über einer Grenze (1 MiB).
const REST: usize = 1 << 20;

/// So viel Speicher braucht der Stacktrace eines Absturzes auf der Laufzeit für Entwicklungs-Plug-ins
/// (`Engine::new_dev`, addr2line-Kontext aus den Debug-Angaben von `test-faelle`) höchstens:
/// gemessen 1,6 MiB (Release und Debug gleich), hier 2 MiB. Die normale Laufzeit (`Engine::new`)
/// symbolisiert nicht und braucht dafür rund 3 KiB.
const DEV_STACKTRACE: usize = 2 << 20;

/// Ein Host, der nur annimmt und nichts aufhebt (Dialoge, Meldungen und Texte verwirft er).
struct StillerHost;

impl HostCalls for StillerHost {
    fn log(&mut self, _level: Level, _text: &str) {}
    fn message(&mut self, _level: Level, _text: &str) {}
    fn open_dialog(&mut self, _d: Dialog) -> Result<(), String> {
        Ok(())
    }
    fn close_dialog(&mut self, _id: &str) {}
    fn request_right(&mut self, _r: Right) -> u64 {
        1
    }
    fn right_granted(&self, _r: Right) -> bool {
        false
    }
    fn net_get(&mut self, _url: &str) -> Result<u64, String> {
        Ok(1)
    }
}

/// Wie [`StillerHost`], hebt aber die Meldungen und das Protokoll auf.
#[derive(Clone, Default)]
struct SammelHost(std::sync::Arc<Mutex<(Vec<String>, Vec<String>)>>);

impl HostCalls for SammelHost {
    fn log(&mut self, _level: Level, text: &str) {
        self.0.lock().unwrap().1.push(text.to_string());
    }
    fn message(&mut self, _level: Level, text: &str) {
        self.0.lock().unwrap().0.push(text.to_string());
    }
    fn open_dialog(&mut self, _d: Dialog) -> Result<(), String> {
        Ok(())
    }
    fn close_dialog(&mut self, _id: &str) {}
    fn request_right(&mut self, _r: Right) -> u64 {
        1
    }
    fn right_granted(&self, _r: Right) -> bool {
        false
    }
    fn net_get(&mut self, _url: &str) -> Result<u64, String> {
        Ok(1)
    }
}

fn info(sprache: &str) -> HostInfo {
    HostInfo {
        api_version: "1.0".into(),
        program_version: "0.0.0".into(),
        language: sprache.into(),
        theme: planora_plugin_host::runtime::Theme::Light,
        unit: planora_plugin_host::runtime::LengthUnit::Mm,
        decimal: ".".into(),
        settings: vec![],
    }
}

/// Eine Instanz von `test-faelle`, noch ohne `init`.
fn faelle() -> Instance {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/data/test-faelle.pcplugin");
    let bytes = std::fs::read(path).expect("Paket fehlt");
    let p = Package::read(&bytes).expect("Paket nicht lesbar");
    let engine = Engine::new().expect("Engine");
    // Die Übersetzungen werden beim ersten Text einmal geladen (einige MiB); das soll nicht in
    // die Messung fallen.
    let _ = planora_i18n::tr!("plugin-bad-data");
    engine
        .instantiate(&p.manifest, &p.wasm, &p.languages, Box::new(StillerHost))
        .expect("instantiate")
}

/// Eine gestartete Instanz von `test-faelle` (Instanz und `init` vor dem Messen).
fn faelle_gestartet() -> (Instance, ()) {
    let mut inst = faelle();
    inst.init(info("de")).expect("init");
    (inst, ())
}

#[test]
fn peak_stays_below_limit() {
    let _g = NACHEINANDER.lock().unwrap_or_else(|e| e.into_inner());
    let (mut inst, _host) = faelle_gestartet();
    for (befehl, grenze) in [
        ("riesenliste", 16 << 20),
        ("riesentext", 4 << 10),
        ("riesenbaum", 10_000 * 512),
        ("riesen-bytes", 64 << 20),
        ("riesenfilter", 16 * 1024),
    ] {
        let mut r = Ok(());
        let s = spitze(|| {
            r = inst.run_command(befehl);
            if befehl == "riesenbaum" {
                // Der Baum mit 10 001 Knoten (einer über der Grenze) wird gehoben und abgelehnt.
                let _ = inst.tree();
            }
        });
        assert!(s < grenze + REST, "{befehl}: {s} Bytes");
        // Eine Ablehnung ist ein Fehler für das Plug-in, kein Ausfall.
        assert!(
            !matches!(r, Err(PluginError::Trap(_) | PluginError::OutOfMemory)),
            "{befehl}: {r:?}"
        );
    }
}

#[test]
fn two_gb_text_is_refused() {
    let _g = NACHEINANDER.lock().unwrap_or_else(|e| e.into_inner());
    let (mut inst, _) = faelle_gestartet();
    let s = spitze(|| assert!(inst.run_command("zwei-gb-text").is_err()));
    // Die Ablehnung ist ein Ausfall; die normale Laufzeit baut dafür keinen Stacktrace mit Namen
    // und Zeilen (E7-019), der Abstand zu 2 GB ist also der feste Rest.
    assert!(s < REST, "{s}");
}

/// Der Absturz auf der normalen Laufzeit symbolisiert nicht (kein addr2line-Kontext), auf der
/// Laufzeit für Entwicklungs-Plug-ins schon, und das kostet bis zu [`DEV_STACKTRACE`] (E7-019).
#[test]
fn trap_memory_depends_on_the_engine() {
    let _g = NACHEINANDER.lock().unwrap_or_else(|e| e.into_inner());
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/data/test-faelle.pcplugin");
    let p = Package::read(&std::fs::read(path).expect("Paket fehlt")).expect("Paket nicht lesbar");
    let _ = planora_i18n::tr!("plugin-bad-data");
    let peak = |dev: bool| {
        let engine = if dev {
            Engine::new_dev()
        } else {
            Engine::new()
        }
        .expect("Engine");
        let mut inst = engine
            .instantiate(&p.manifest, &p.wasm, &p.languages, Box::new(StillerHost))
            .expect("instantiate");
        inst.init(info("de")).expect("init");
        inst.set_trace(true);
        let s = spitze(|| assert!(inst.run_command("absturz-trap").is_err()));
        assert!(!inst.last_trace().is_empty());
        s
    };
    let normal = peak(false);
    let dev = peak(true);
    assert!(normal < 256 << 10, "normale Laufzeit: {normal} Bytes");
    assert!(normal < dev, "{normal} gegen {dev} Bytes");
    assert!(dev < DEV_STACKTRACE, "Entwicklungs-Laufzeit: {dev} Bytes");
}

/// Ein `output-stream.write` von 16 MiB (nicht in Stücken wie `print!`) kopiert der Host nur bis
/// 64 KiB (E2-002): der Aufruf wird angenommen, kein Fehler vom Brennstoff der Aufrufe (128 MiB),
/// und der Host hebt dabei keine 16 MiB in den Speicher. Der Rest ist gekürzt.
#[test]
fn wasi_write_is_capped() {
    let _g = NACHEINANDER.lock().unwrap_or_else(|e| e.into_inner());
    let host = SammelHost::default();
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/data/test-faelle.pcplugin");
    let p = Package::read(&std::fs::read(path).expect("Paket fehlt")).expect("Paket nicht lesbar");
    let _ = planora_i18n::tr!("plugin-bad-data");
    let engine = Engine::new().expect("Engine");
    let mut inst = engine
        .instantiate(&p.manifest, &p.wasm, &p.languages, Box::new(host.clone()))
        .expect("instantiate");
    inst.init(info("de")).expect("init");
    let ctx = planora_plugin_host::runtime::CommandContext {
        workspace: None,
        target: Some(25), // `VERTRAG_STDOUT_GROSS`
    };
    let mut r = Ok(());
    let s = spitze(|| r = inst.run_command_in("vertrag", &ctx));
    assert_eq!(r, Ok(()));
    let (meldungen, protokoll) = host.0.lock().unwrap().clone();
    assert_eq!(
        meldungen.last().map(String::as_str),
        Some("stdout-gross ok")
    );
    // Gekürzt: genau 64 KiB von den 16 MiB kamen im Protokoll an.
    let gesamt: usize = protokoll.iter().map(String::len).sum();
    assert_eq!(gesamt, 64 << 10, "{} Zeilen", protokoll.len());
    // Der Host kopiert höchstens 64 KiB (plus Kleinkram), nicht 16 MiB.
    assert!(s < 1 << 20, "{s} Bytes");
}

/// `blocking-write-and-flush`: 100 Bytes kommen an, 8192 (über 4096) sind ein Fehler des Hosts
/// (Trap), ohne dass der Host sie ganz kopiert (E2-002).
#[test]
fn wasi_blocking_write_is_capped() {
    let _g = NACHEINANDER.lock().unwrap_or_else(|e| e.into_inner());
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/data/test-faelle.pcplugin");
    let p = Package::read(&std::fs::read(path).expect("Paket fehlt")).expect("Paket nicht lesbar");
    let _ = planora_i18n::tr!("plugin-bad-data");
    let engine = Engine::new().expect("Engine");
    let starten = |fall: u64| {
        let host = SammelHost::default();
        let mut inst = engine
            .instantiate(&p.manifest, &p.wasm, &p.languages, Box::new(host.clone()))
            .expect("instantiate");
        inst.init(info("de")).expect("init");
        let ctx = planora_plugin_host::runtime::CommandContext {
            workspace: None,
            target: Some(fall),
        };
        let r = inst.run_command_in("vertrag", &ctx);
        (r, host)
    };
    let (r, host) = starten(26);
    assert_eq!(r, Ok(()));
    let (meldungen, protokoll) = host.0.lock().unwrap().clone();
    assert_eq!(meldungen.last().map(String::as_str), Some("blocking ok"));
    assert_eq!(protokoll.iter().map(String::len).sum::<usize>(), 100);
    let (r, _) = starten(27);
    assert!(matches!(r, Err(PluginError::Trap(_))), "{r:?}");
}

#[test]
fn huge_tree_is_refused_before_copy() {
    let _g = NACHEINANDER.lock().unwrap_or_else(|e| e.into_inner());
    let (mut inst, _) = faelle_gestartet();
    inst.run_command("riesenbaum-an").unwrap(); // tree() liefert danach 200 000 Knoten
    let mut r = Ok(vec![]);
    let s = spitze(|| r = inst.tree());
    assert!(r.is_err() && s < REST, "{s}");
    // Ein Ausfall, dessen Grund die Grenze nennt (16 MiB, Teil des Vertrags).
    let erwartet = planora_i18n::tr!("plugin-tree-too-large-bytes", max = "16");
    assert!(
        matches!(&r, Err(PluginError::Trap(t)) if *t == erwartet),
        "{r:?}"
    );
    assert!(erwartet.contains("16 MiB"), "{erwartet}");
}

#[test]
fn huge_error_text_is_refused_before_copy() {
    let _g = NACHEINANDER.lock().unwrap_or_else(|e| e.into_inner());
    let (mut inst, _) = faelle_gestartet();
    // Ein Fehlertext von 100 MiB.
    let mut r = Ok(());
    let s = spitze(|| r = inst.run_command("riesenfehler"));
    assert!(r.is_err() && s < REST, "{s}");
    // Ein Ausfall, dessen Grund die Grenze nennt (1 MiB, Teil des Vertrags).
    let erwartet = planora_i18n::tr!("plugin-error-text-too-large", max = "1");
    assert!(
        matches!(&r, Err(PluginError::Trap(t)) if *t == erwartet),
        "{r:?}"
    );
    assert!(erwartet.contains("1 MiB"), "{erwartet}");
}

/// wasmtime 50 hat für den erschöpften Brennstoff keinen öffentlichen Typ: der Host erkennt ihn am
/// Text. Hier kommt der Fehler wirklich von wasmtime (ein Ergebnis über der Grenze von `Begrenzt`)
/// und muss als Grund mit der Grenze ankommen, nicht als roher Text von wasmtime.
#[test]
fn fuel_exhaustion_is_detected() {
    let _g = NACHEINANDER.lock().unwrap_or_else(|e| e.into_inner());
    let (mut inst, _) = faelle_gestartet();
    for (befehl, max) in [("riesenfehler", "1"), ("riesenbaum-an", "16")] {
        let r = if befehl == "riesenbaum-an" {
            inst.run_command(befehl).unwrap();
            inst.tree().map(|_| ())
        } else {
            inst.run_command(befehl)
        };
        let Err(PluginError::Trap(grund)) = r else {
            panic!("{befehl}: Ausfall erwartet, bekam {r:?}");
        };
        assert!(!grund.contains("too much data"), "{befehl}: {grund}");
        assert!(!grund.contains("hostcall"), "{befehl}: {grund}");
        assert!(grund.contains(&format!("{max} MiB")), "{befehl}: {grund}");
        // Die Instanz ist nach dem Ausfall tot; die nächste Runde braucht eine neue.
        (inst, _) = faelle_gestartet();
    }
}

#[test]
fn huge_registration_is_refused_before_copy() {
    let _g = NACHEINANDER.lock().unwrap_or_else(|e| e.into_inner());
    let mut inst = faelle();
    // 200 000 Befehle mit je 2 KiB Beschriftung.
    let mut r = Ok(None);
    let s = spitze(|| {
        r = inst
            .init(info("x-riesen"))
            .map(|reg| Some(reg.commands.len()))
    });
    assert!(r.is_err() && s < REST, "{s}");
}

#[test]
fn canvas_header_count_checked_before_alloc() {
    let _g = NACHEINANDER.lock().unwrap_or_else(|e| e.into_inner());
    let (mut inst, _) = faelle_gestartet();
    // Kopf mit 10 Mio. Elementen, 16 MiB Bytes: abgelehnt, bevor Platz für die Elemente entsteht.
    let mut r = Ok(());
    let s = spitze(|| r = inst.run_command("fl-zehn-mio"));
    assert!(s < (16 << 20) + REST, "{s}");
    // Ein Fehler für das Plug-in (die Anzahl passt nicht), kein Ausfall.
    assert!(
        matches!(&r, Err(PluginError::Plugin(t)) if t.contains("Zeichenbefehle")),
        "{r:?}"
    );
}
