//! Die Zeichenfläche eines Arbeitsbereichs (Vertrag 0.3) im Host: die Aufrufe des Plug-ins als
//! [`CanvasCall`] an die Dienste des Programms, der Modus der Ereignisse ans Plug-in
//! ([`CanvasMode`]) und die Messung, ob ein Plug-in die Bedienung ruckeln lässt ([`CanvasStats`]).
//!
//! Die Elemente, Kennungen und Fangpunkte kommen als Bytes (Format in
//! [`planora_plugin_api::draw`]); die Laufzeit prüft ihre Länge vor dem Kopieren und liest sie mit
//! den Grenzen [`draw::MAX_CALL_BYTES`] und [`draw::MAX_WORKSPACE_ELEMENTS`]. Der Host prüft danach
//! den Arbeitsbereich gegen die Anmeldung des Plug-ins. Canvas-Aufrufe sind auch in Lese-Aufrufen
//! erlaubt: sie füllen nur den Zwischenspeicher der Fläche, nicht das Dokument.

use crate::runtime::LayerInfo;
use planora_plugin_api::draw;
use std::collections::VecDeque;
use std::time::Duration;

/// Höchstzahl der Ebenen in `set-layers`.
pub const MAX_LAYERS: usize = 64;
/// Über so viele Millisekunden im Mittel gilt ein Plug-in bei Ereignissen der Fläche als langsam.
pub const SLOW_LIMIT_MS: u64 = 8;
/// So viele der letzten `on-canvas`-Dauern gehen ins Mittel ein.
pub const STATS_RING: usize = 64;

/// Ein Aufruf des Plug-ins an die Zeichenfläche, geprüft und gelesen.
#[derive(Clone, Debug)]
pub enum CanvasCall {
    /// Elemente einfügen oder (gleiche Kennung) ersetzen.
    Upsert {
        workspace: String,
        layer: String,
        elements: Vec<draw::Element>,
    },
    /// Elemente einer Ebene entfernen.
    Remove {
        workspace: String,
        layer: String,
        ids: Vec<u64>,
    },
    /// Eine Ebene leeren.
    ClearLayer { workspace: String, layer: String },
    /// Die Ebenen festlegen (Name, Reihenfolge, sichtbar, wählbar, Farbe).
    SetLayers {
        workspace: String,
        layers: Vec<LayerInfo>,
    },
    /// Die Fangpunkte einer Ebene.
    SetSnapPoints {
        workspace: String,
        layer: String,
        points: Vec<[f64; 2]>,
    },
    /// Die Elemente, die der Nutzer ziehen darf.
    SetDragLayer { workspace: String, ids: Vec<u64> },
    /// Die Auswahl.
    SetSelection { workspace: String, ids: Vec<u64> },
    /// Der Hinweis am Zeiger, schon übersetzt (`None`: kein Hinweis).
    SetCursorHint { text: Option<String> },
    /// Alles einpassen.
    FitView { workspace: String },
    /// Rasterweite in mm (endlich und größer als 0).
    SetGrid { workspace: String, spacing: f64 },
    /// Zeigerbewegungen auch ohne Werkzeug melden.
    WantHover { workspace: String, on: bool },
    /// Ein Werkzeug beginnt: Zeiger und Tasten gehen ans Plug-in.
    BeginTool { workspace: String },
    /// Das Werkzeug endet.
    EndTool { workspace: String },
}

impl CanvasCall {
    /// Der Arbeitsbereich des Aufrufs (`None` für `set-cursor-hint`).
    pub fn workspace(&self) -> Option<&str> {
        match self {
            CanvasCall::Upsert { workspace, .. }
            | CanvasCall::Remove { workspace, .. }
            | CanvasCall::ClearLayer { workspace, .. }
            | CanvasCall::SetLayers { workspace, .. }
            | CanvasCall::SetSnapPoints { workspace, .. }
            | CanvasCall::SetDragLayer { workspace, .. }
            | CanvasCall::SetSelection { workspace, .. }
            | CanvasCall::FitView { workspace }
            | CanvasCall::SetGrid { workspace, .. }
            | CanvasCall::WantHover { workspace, .. }
            | CanvasCall::BeginTool { workspace }
            | CanvasCall::EndTool { workspace } => Some(workspace),
            CanvasCall::SetCursorHint { .. } => None,
        }
    }
}

/// Darf ein Ereignis der Fläche das Dokument ändern?
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CanvasMode {
    /// Gewöhnliche Ereignisse (Zeiger, Tasten, Ziehen, …).
    Write,
    /// Nur lesen: `tool-ended(cancelled)` (Rückgängig, Tab-Wechsel, Fehler) hinterlässt nichts.
    ReadOnly,
}

/// Die letzten [`STATS_RING`] Dauern von `on-canvas` einer Instanz (ohne Zeit in Diensten).
#[derive(Default)]
pub(crate) struct CanvasStats {
    ring: VecDeque<Duration>,
    /// Der Hinweis „langsames Plug-in“ steht schon im Protokoll (einmal je Instanz).
    noted: bool,
}

impl CanvasStats {
    /// Nimmt eine Dauer auf. Ist der Ring voll und liegt das Mittel über [`SLOW_LIMIT_MS`], kommt
    /// einmal je Instanz das Mittel in Millisekunden zurück (für den Hinweis im Protokoll).
    pub(crate) fn record(&mut self, d: Duration) -> Option<u64> {
        if self.ring.len() == STATS_RING {
            self.ring.pop_front();
        }
        self.ring.push_back(d);
        if self.noted || self.ring.len() < STATS_RING {
            return None;
        }
        let mean = self.ring.iter().sum::<Duration>() / STATS_RING as u32;
        if mean <= Duration::from_millis(SLOW_LIMIT_MS) {
            return None;
        }
        self.noted = true;
        // Aufgerundet: der Hinweis nennt nie ein Mittel, das nicht über der Schwelle liegt.
        Some(u64::try_from(mean.as_micros().div_ceil(1000)).unwrap_or(u64::MAX))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slow_noted_once_after_full_ring() {
        let mut s = CanvasStats::default();
        for _ in 0..STATS_RING - 1 {
            assert_eq!(s.record(Duration::from_millis(20)), None);
        }
        assert_eq!(s.record(Duration::from_millis(20)), Some(20));
        for _ in 0..200 {
            assert_eq!(s.record(Duration::from_millis(20)), None);
        }
    }

    #[test]
    fn fast_never_noted() {
        let mut s = CanvasStats::default();
        for _ in 0..500 {
            assert_eq!(s.record(Duration::from_millis(8)), None);
        }
    }

    #[test]
    fn mean_counts_only_recent() {
        let mut s = CanvasStats::default();
        for _ in 0..STATS_RING {
            assert_eq!(s.record(Duration::from_millis(1)), None);
        }
        let mut noted = None;
        for _ in 0..STATS_RING {
            noted = noted.or(s.record(Duration::from_millis(30)));
        }
        assert!(noted.is_some_and(|ms| ms > SLOW_LIMIT_MS));
    }
}
