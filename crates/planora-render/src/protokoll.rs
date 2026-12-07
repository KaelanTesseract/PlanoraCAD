//! Hinweise für das Programmprotokoll (wie `planora_project::protokoll`). Dieses Crate kennt das
//! Protokoll des Programms nicht (`planora-app::diag`); das Programm meldet beim Start mit
//! [`set_sink`] eine Funktion an, die die Hinweise dort einträgt. Ohne Anmeldung (Werkzeuge,
//! Tests) gehen sie verloren. Die Texte sind englisch wie alle Zeilen des Protokolls.

use std::sync::OnceLock;

/// Nimmt einen Hinweis (Warnung, englisch) entgegen.
pub type Sink = fn(&str);

static SINK: OnceLock<Sink> = OnceLock::new();

/// Meldet die Senke an (einmal je Programmlauf; ein zweiter Aufruf ändert nichts).
pub fn set_sink(sink: Sink) {
    let _ = SINK.set(sink);
}

/// Ein Hinweis (Warnung) ins Programmprotokoll.
pub(crate) fn warn(text: &str) {
    if let Some(sink) = SINK.get() {
        sink(text);
    }
}
