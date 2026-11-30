//! Plug-ins Etappe 7, Task 13: die Dateiüberwachung der Entwicklungs-Plug-ins (wie „Skripts und
//! Add-Ins“ in Fusion). Statt Betriebssystem-Ereignissen (keine neue Abhängigkeit) wird höchstens
//! einmal je [`POLL`] der Stand (Größe und Änderungszeit) der `plugin.wasm` gelesen. Geladen wird
//! neu, wenn der Stand vom geladenen abweicht und danach [`SETTLE`] lang gleich bleibt (eine
//! `.wasm`, die `cargo build` noch schreibt, lädt so genau einmal). Eine fehlende Datei löst
//! nichts aus; eine Datei, deren Änderungszeit sich nicht lesen lässt, gilt als unverändert (ein
//! einmaliger Hinweis, [`DevWatch::take_notices`]), nur „nicht gefunden“ als fehlend. Der Stand,
//! mit dem ein Plug-in aufgenommen wird, ist der vor dem Laden: schreibt jemand während des Ladens
//! noch einmal, weicht der Stand ab, und es wird noch einmal geladen. Die Uhr und der
//! Dateizugriff kommen von außen, damit es sich ohne Dateien prüfen lässt.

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

/// Was die Abfrage einer Datei ergeben hat.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Probe {
    /// Es gibt die Datei nicht (`NotFound`).
    Missing,
    /// Die Datei oder ihre Änderungszeit ließ sich nicht lesen (etwa wegen Rechten).
    Unreadable,
    /// Der Stand der Datei.
    Stamp(Stamp),
}

impl From<Option<Stamp>> for Probe {
    fn from(s: Option<Stamp>) -> Probe {
        s.map_or(Probe::Missing, Probe::Stamp)
    }
}

/// Fragt den Stand von `path` auf der Platte ab: nur `NotFound` heißt fehlend.
pub fn probe(path: &Path) -> Probe {
    match std::fs::metadata(path) {
        Ok(meta) => match meta.modified() {
            Ok(modified) => Probe::Stamp(Stamp {
                len: meta.len(),
                modified,
            }),
            Err(_) => Probe::Unreadable,
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Probe::Missing,
        Err(_) => Probe::Unreadable,
    }
}

/// Der Stand von `path` auf der Platte; `None`, wenn er nicht zu lesen ist (fehlend oder
/// unlesbar).
pub fn file_stamp(path: &Path) -> Option<Stamp> {
    match probe(path) {
        Probe::Stamp(s) => Some(s),
        _ => None,
    }
}

struct Watched {
    wasm: PathBuf,
    /// Der Stand der `.wasm`, die geladen ist (oder als geladen gilt).
    loaded: Option<Stamp>,
    /// Ein abweichender Stand und seit wann er unverändert gesehen wird.
    pending: Option<(Stamp, Instant)>,
    /// Der Hinweis „Änderungszeit unlesbar“ ist schon gemeldet (bis sie wieder lesbar ist).
    noted: bool,
}

/// Überwacht die `plugin.wasm` der geladenen Entwicklungs-Plug-ins, je Kennung.
#[derive(Default)]
pub struct DevWatch {
    items: BTreeMap<String, Watched>,
    last_poll: Option<Instant>,
    /// Kennungen mit einem neuen Hinweis „Änderungszeit unlesbar“ ([`Self::take_notices`]).
    notices: Vec<String>,
}

impl DevWatch {
    pub fn new() -> DevWatch {
        DevWatch::default()
    }

    /// Nimmt das Plug-in `id` auf (oder ersetzt es): `loaded` ist der Stand der `.wasm`, die
    /// geladen wird. Er ist vor dem Laden zu nehmen: was danach geschrieben wird, weicht ab und
    /// lädt noch einmal.
    pub fn track(&mut self, id: &str, wasm: PathBuf, loaded: Option<Stamp>) {
        self.items.insert(
            id.to_string(),
            Watched {
                wasm,
                loaded,
                pending: None,
                noted: false,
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

    /// Die Kennungen, zu denen seit dem letzten Aufruf die Änderungszeit der `.wasm` zum ersten
    /// Mal unlesbar war (der Aufrufer schreibt einen Hinweis ins Protokoll).
    pub fn take_notices(&mut self) -> Vec<String> {
        std::mem::take(&mut self.notices)
    }

    /// Muss das Programm von sich aus nach der Zeit wieder zeichnen, um Änderungen zu sehen?
    /// Nur für überwachte Plug-ins, für die `alive` gilt: eins, dessen Laden gescheitert ist,
    /// bleibt überwacht (ein neuer Bau lädt, sobald das Programm ohnehin zeichnet), hält aber
    /// kein Neuzeichnen je Sekunde in Gang.
    pub fn wants_repaint(&self, alive: &dyn Fn(&str) -> bool) -> bool {
        self.items.keys().any(|id| alive(id))
    }

    /// Kennungen, die jetzt neu geladen werden sollen. Fragt höchstens einmal je [`POLL`] nach
    /// den Ständen. Mit der Rückgabe gilt der gesehene Stand als geladen, auch wenn das Laden
    /// scheitert: nur eine weitere Änderung lädt wieder.
    pub fn tick<P: Into<Probe>>(
        &mut self,
        now: Instant,
        stamp: &dyn Fn(&Path) -> P,
    ) -> Vec<String> {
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
            let cur = match stamp(&w.wasm).into() {
                Probe::Stamp(cur) => {
                    w.noted = false;
                    cur
                }
                Probe::Missing => {
                    w.noted = false;
                    continue;
                }
                // Unlesbar: als unverändert behandeln, einmal Bescheid sagen.
                Probe::Unreadable => {
                    w.pending = None;
                    if !std::mem::replace(&mut w.noted, true) {
                        self.notices.push(id.clone());
                    }
                    continue;
                }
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
