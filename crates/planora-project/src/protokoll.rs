//! Hinweise für das Programmprotokoll. Dieses Crate kennt das Protokoll des Programms nicht
//! (`planora-app::diag`); das Programm meldet beim Start mit [`set_sink`] eine Funktion an, die
//! die Hinweise dort einträgt. Ohne Anmeldung (Werkzeuge, Tests) gehen sie verloren – nie nach
//! stderr.
//!
//! Hinweise enthalten keine Pfade und keine rohen Texte des Betriebssystems. Der Text entsteht
//! erst in der Senke (als Funktion übergeben), damit das Programm ihn in der Sprache des
//! Protokolls (englisch) bilden kann.

use std::sync::OnceLock;

/// Nimmt einen Hinweis entgegen; der Text entsteht beim Aufruf der übergebenen Funktion.
pub type Sink = fn(&dyn Fn() -> String);

static SINK: OnceLock<Sink> = OnceLock::new();

/// Meldet die Senke an (einmal je Programmlauf; ein zweiter Aufruf ändert nichts).
pub fn set_sink(sink: Sink) {
    let _ = SINK.set(sink);
}

/// Ein Hinweis (Warnung) ins Programmprotokoll.
pub(crate) fn warn(text: impl Fn() -> String) {
    if let Some(sink) = SINK.get() {
        sink(&text);
    }
}
