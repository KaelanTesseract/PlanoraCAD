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

/// Zusätzlicher Spielraum für einen Ausfall mit Stacktrace (`test-faelle` hat Debug-Angaben).
const STACKTRACE_REST: usize = 2 << 20;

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
    // Die Ablehnung ist ein Ausfall: der Stacktrace mit Namen und Zeilen (Etappe 7 Task 15) liest
    // die Debug-Angaben von `test-faelle` und braucht dafür kurz bis zu etwa 1 MiB mehr. Gemeint
    // ist der Abstand zu 2 GB.
    assert!(s < REST + STACKTRACE_REST, "{s}");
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
