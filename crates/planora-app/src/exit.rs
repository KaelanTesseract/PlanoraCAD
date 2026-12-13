//! Programmende während des Kaltbaus der Analyse-Pipelines (TP 10 Rest, Task 2): Steckt der
//! Hintergrund-Faden beim Beenden noch im Bau, endet der Prozess sofort, statt bis zu einer
//! Minute auf den Treiber zu warten. Alles Gespeicherte ist zu diesem Zeitpunkt schon
//! geschrieben (`on_exit`), und `planora_render::prepare_exit` hält die Speichersperre des
//! Pipeline-Caches, damit keine Datei halb entsteht.

use planora_render::ExitMode;

/// Protokollzeile vor dem sofortigen Ende (englisch wie alle Zeilen).
pub const HARD_EXIT_LOG: &str = "exit during analysis build: hard exit";

/// Nach `prepare_exit`: bei [`ExitMode::Hard`] die Zeile ins Protokoll, die Datei schreiben und
/// `hard` mit Code 0 rufen (im Programm [`hard_exit`]); bei [`ExitMode::Normal`] nichts.
pub fn finish(mode: ExitMode, hard: impl FnOnce(i32)) {
    match mode {
        ExitMode::Hard => {
            crate::diag::info(HARD_EXIT_LOG);
            crate::diag::flush();
            hard(0);
        }
        ExitMode::Normal => {}
    }
}

/// Beendet den Prozess sofort mit `code`, ohne Destruktoren, `atexit`-Routinen oder das
/// Abwarten anderer Fäden. Nie in Tests rufen: es beendet auch den Testlauf.
#[cfg(windows)]
#[allow(unsafe_code)]
pub fn hard_exit(code: i32) -> ! {
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, TerminateProcess};
    // SAFETY: `GetCurrentProcess` liefert den Pseudo-Handle des eigenen Prozesses, der immer
    // gültig ist; `TerminateProcess` darauf kehrt bei Erfolg nicht zurück.
    unsafe {
        TerminateProcess(GetCurrentProcess(), code as u32);
    }
    // Nur falls Windows das Beenden ablehnt.
    std::process::exit(code)
}

/// Beendet den Prozess sofort mit `code`, ohne Destruktoren, `atexit`-Routinen oder das
/// Abwarten anderer Fäden. Nie in Tests rufen: es beendet auch den Testlauf.
#[cfg(unix)]
#[allow(unsafe_code)]
pub fn hard_exit(code: i32) -> ! {
    // SAFETY: `_exit` ist jederzeit erlaubt und kehrt nie zurück.
    unsafe { libc::_exit(code) }
}

/// Beendet den Prozess mit `code` (andere Systeme).
#[cfg(not(any(windows, unix)))]
pub fn hard_exit(code: i32) -> ! {
    std::process::exit(code)
}
