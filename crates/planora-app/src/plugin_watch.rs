//! Plug-ins Etappe 7, Task 13: die Dateiüberwachung der Entwicklungs-Plug-ins (wie „Skripts und
//! Add-Ins“ in Fusion). Statt Betriebssystem-Ereignissen (keine neue Abhängigkeit) wird höchstens
//! einmal je [`POLL`] der Stand (Größe und Änderungszeit) der `plugin.wasm` gelesen. Geladen wird
//! neu, wenn der Stand vom geladenen abweicht und danach [`SETTLE`] lang gleich bleibt (eine
//! `.wasm`, die `cargo build` noch schreibt, lädt so genau einmal). Eine fehlende Datei löst
//! nichts aus. Die Uhr und der Dateizugriff kommen von außen, damit es sich ohne Dateien prüfen
//! lässt.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Wie oft höchstens nach dem Stand der Dateien gefragt wird.
pub const POLL: Duration = Duration::from_secs(1);
/// So lange muss der Stand einer geänderten Datei gleich bleiben, bevor neu geladen wird.
pub const SETTLE: Duration = Duration::from_millis(500);

/// Der Stand einer Datei: Größe und Änderungszeit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stamp {
    pub len: u64,
    pub modified: std::time::SystemTime,
}

/// Der Stand von `path` auf der Platte; `None`, wenn es die Datei nicht gibt.
pub fn file_stamp(path: &Path) -> Option<Stamp> {
    let meta = std::fs::metadata(path).ok()?;
    Some(Stamp {
        len: meta.len(),
        modified: meta.modified().ok()?,
    })
}

struct Watched {
    wasm: PathBuf,
    /// Der Stand der `.wasm`, die geladen ist (oder als geladen gilt).
    loaded: Option<Stamp>,
    /// Ein abweichender Stand und seit wann er unverändert gesehen wird.
    pending: Option<(Stamp, Instant)>,
}

/// Überwacht die `plugin.wasm` der geladenen Entwicklungs-Plug-ins, je Kennung.
#[derive(Default)]
pub struct DevWatch {
    items: BTreeMap<String, Watched>,
    last_poll: Option<Instant>,
}

impl DevWatch {
    pub fn new() -> DevWatch {
        DevWatch::default()
    }

    /// Nimmt das Plug-in `id` auf (oder ersetzt es): `loaded` ist der Stand der `.wasm`, die
    /// gerade geladen wurde.
    pub fn track(&mut self, id: &str, wasm: PathBuf, loaded: Option<Stamp>) {
        self.items.insert(
            id.to_string(),
            Watched {
                wasm,
                loaded,
                pending: None,
            },
        );
    }

    /// Hört auf, `id` zu überwachen.
    pub fn untrack(&mut self, id: &str) {
        self.items.remove(id);
    }

    /// Wird nichts überwacht?
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Kennungen, die jetzt neu geladen werden sollen. Fragt höchstens einmal je [`POLL`] nach
    /// den Ständen. Mit der Rückgabe gilt der gesehene Stand als geladen, auch wenn das Laden
    /// scheitert: nur eine weitere Änderung lädt wieder.
    pub fn tick(&mut self, now: Instant, stamp: &dyn Fn(&Path) -> Option<Stamp>) -> Vec<String> {
        if self.items.is_empty() {
            return Vec::new();
        }
        if let Some(last) = self.last_poll
            && now.saturating_duration_since(last) < POLL
        {
            return Vec::new();
        }
        self.last_poll = Some(now);
        let mut due = Vec::new();
        for (id, w) in &mut self.items {
            let Some(cur) = stamp(&w.wasm) else {
                continue;
            };
            if Some(cur) == w.loaded {
                w.pending = None;
                continue;
            }
            match w.pending {
                Some((seen, since)) if seen == cur => {
                    if now.saturating_duration_since(since) >= SETTLE {
                        w.loaded = Some(cur);
                        w.pending = None;
                        due.push(id.clone());
                    }
                }
                _ => w.pending = Some((cur, now)),
            }
        }
        due
    }
}
