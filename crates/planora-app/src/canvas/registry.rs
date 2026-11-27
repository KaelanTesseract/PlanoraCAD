//! Die Tabelle der Arbeitsbereiche der Sitzung: (Plug-in, Arbeitsbereich) ↔ [`WsRef`]. Die
//! Tabelle wächst nur (ein Eintrag ist ein paar Bytes), darum bleibt eine `WsRef` für die ganze
//! Sitzung gültig und taugt als billiger Schlüssel in Tabellen und Zwischenspeichern.

use std::sync::{Mutex, MutexGuard, OnceLock};

/// Kurzer Griff auf einen Arbeitsbereich eines Plug-ins.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub struct WsRef(pub u16);

fn table() -> &'static Mutex<Vec<(String, String)>> {
    static T: OnceLock<Mutex<Vec<(String, String)>>> = OnceLock::new();
    T.get_or_init(|| Mutex::new(Vec::new()))
}

fn lock() -> MutexGuard<'static, Vec<(String, String)>> {
    // Die Tabelle wird nur angehängt; ein Abbruch mitten drin lässt sie gültig.
    table().lock().unwrap_or_else(|e| e.into_inner())
}

/// Der Griff zu (`plugin`, `workspace`); legt ihn beim ersten Mal an.
///
/// # Panics
/// Bei mehr als 65 535 verschiedenen Arbeitsbereichen in einer Sitzung (nicht zu erwarten: die
/// Anmeldung der Plug-ins ist begrenzt).
pub fn intern(plugin: &str, workspace: &str) -> WsRef {
    let mut t = lock();
    if let Some(i) = t.iter().position(|(p, w)| p == plugin && w == workspace) {
        return WsRef(i as u16);
    }
    let i = u16::try_from(t.len()).expect("zu viele Arbeitsbereiche in einer Sitzung");
    t.push((plugin.to_string(), workspace.to_string()));
    WsRef(i)
}

/// Die Griffe aller Arbeitsbereiche von `plugin`.
pub fn refs_of(plugin: &str) -> Vec<WsRef> {
    lock()
        .iter()
        .enumerate()
        .filter(|(_, (p, _))| p == plugin)
        .map(|(i, _)| WsRef(i as u16))
        .collect()
}

/// (Plug-in, Arbeitsbereich) zum Griff.
pub fn name(r: WsRef) -> Option<(String, String)> {
    lock().get(r.0 as usize).cloned()
}

/// Der Schlüssel `"canvas:<plugin>/<workspace>"` (für Ansichten, Fenster, Einstellungen).
pub fn key(r: WsRef) -> Option<String> {
    name(r).map(|(p, w)| format!("canvas:{p}/{w}"))
}
