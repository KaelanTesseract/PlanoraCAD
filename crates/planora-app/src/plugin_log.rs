//! Plug-ins Etappe 7, Task 14: das Protokoll je Plug-in (wie die Ausgabe von „Skripts und
//! Add-Ins“ in Fusion). Je Zustandsschlüssel (`dev/<id>` getrennt von `<id>`, Ruling 9) ein Ring
//! mit höchstens [`MAX_LOG_ENTRIES`] Einträgen; die ältesten fallen weg. Nur im Speicher: beim
//! Programmende ist das Protokoll weg. Gezeigt wird es in [`crate::plugin_log_window`].

use planora_i18n::tr;
use planora_plugin_host::runtime::Level;
use std::collections::{BTreeMap, VecDeque};

/// Größte Zahl der Einträge je Plug-in; ein neuer Eintrag darüber wirft den ältesten hinaus.
pub const MAX_LOG_ENTRIES: usize = 2000;

/// Woher ein Eintrag kommt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LogKind {
    /// `log.write` des Plug-ins (und Hinweise des Hosts zum Plug-in, `HostEvent::Log`).
    Plugin,
    /// Eine Fehlermeldung des Plug-ins (`ui.message` mit `Level::Error`) oder ein sonstiger
    /// Ausfall.
    Error,
    /// Eine Rechte-Entscheidung (Antwort auf eine Nachfrage, „Zurücknehmen“).
    Right,
    /// Zeitüberschreitung: das Plug-in wurde angehalten.
    Timeout,
    /// Absturz (Trap, Speicher).
    Crash,
    /// Aufrufstapel zu einem Absturz (ab Task 15).
    Trace,
}

impl LogKind {
    /// Gehört der Eintrag auch in die Protokolldatei (`diag`)? Wie bisher die Einträge des
    /// Plug-ins, dazu Abstürze und ihre Aufrufstapel.
    pub fn to_diag(self) -> bool {
        matches!(self, LogKind::Plugin | LogKind::Crash | LogKind::Trace)
    }
}

/// Ein Eintrag im Protokoll.
#[derive(Clone, Debug, PartialEq)]
pub struct LogEntry {
    pub time: jiff::Timestamp,
    pub level: Level,
    pub kind: LogKind,
    pub text: String,
    /// `text` in Kleinschreibung, einmal beim Anfügen gebildet (die Suche vergleicht damit und
    /// bildet nicht in jedem Bild für jeden Eintrag neu klein).
    lower: String,
}

thread_local! {
    /// Wie oft in diesem Thread ein Text für die Suche kleingeschrieben wurde (nur zum Prüfen:
    /// die Suche darf es nicht je Bild tun).
    static LOWERCASINGS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Zahl der bisherigen Kleinschreibungen von Protokolltexten in diesem Thread (Tests).
#[doc(hidden)]
pub fn lowercasings() -> usize {
    LOWERCASINGS.with(std::cell::Cell::get)
}

fn lowered(text: &str) -> String {
    LOWERCASINGS.with(|c| c.set(c.get() + 1));
    text.to_lowercase()
}

/// Rang einer Stufe für „Mindeststufe“: Info < Warnung < Fehler.
pub fn level_rank(level: Level) -> u8 {
    match level {
        Level::Info => 0,
        Level::Warning => 1,
        Level::Error => 2,
    }
}

/// Alle Stufen in aufsteigender Reihenfolge (Auswahl „Mindeststufe“).
pub const LEVELS: [Level; 3] = [Level::Info, Level::Warning, Level::Error];

/// Kurzname der Stufe in einer Zeile („INFO“, „WARNUNG“, „FEHLER“).
pub fn level_text(level: Level) -> String {
    match level {
        Level::Info => tr!("plugin-log-level-info"),
        Level::Warning => tr!("plugin-log-level-warning"),
        Level::Error => tr!("plugin-log-level-error"),
    }
}

/// Uhrzeit „HH:MM:SS“ in Ortszeit (ohne bekannte Zeitzone: UTC).
pub fn clock_text(time: jiff::Timestamp) -> String {
    let secs = time.as_second();
    let offset = crate::local_time::local_offset_at(secs).unwrap_or(0);
    let day = (secs + i64::from(offset)).rem_euclid(86_400);
    format!("{:02}:{:02}:{:02}", day / 3600, day % 3600 / 60, day % 60)
}

/// Eine Zeile „HH:MM:SS  STUFE  Text“ (wie gezeigt und kopiert).
pub fn line(e: &LogEntry) -> String {
    format!(
        "{}  {}  {}",
        clock_text(e.time),
        level_text(e.level),
        e.text
    )
}

/// Das Protokoll aller Plug-ins, je Zustandsschlüssel.
#[derive(Default)]
pub struct PluginLog {
    entries: BTreeMap<String, VecDeque<LogEntry>>,
}

impl PluginLog {
    /// Hängt einen Eintrag mit der Zeit jetzt an.
    pub fn push(&mut self, plugin: &str, level: Level, kind: LogKind, text: String) {
        self.push_at(plugin, jiff::Timestamp::now(), level, kind, text);
    }

    /// Wie [`PluginLog::push`], mit fester Zeit (Tests).
    pub fn push_at(
        &mut self,
        plugin: &str,
        time: jiff::Timestamp,
        level: Level,
        kind: LogKind,
        text: String,
    ) {
        let ring = self.entries.entry(plugin.to_string()).or_default();
        if ring.len() >= MAX_LOG_ENTRIES {
            ring.pop_front();
        }
        ring.push_back(LogEntry {
            time,
            level,
            kind,
            lower: lowered(&text),
            text,
        });
    }

    /// Alle Einträge von `plugin`, der älteste zuerst.
    pub fn entries(&self, plugin: &str) -> impl Iterator<Item = &LogEntry> {
        self.entries.get(plugin).into_iter().flatten()
    }

    /// Die Einträge ab Stufe `min`, deren Text `search` enthält (ohne Groß/klein; leer: alle).
    pub fn filtered(&self, plugin: &str, min: Level, search: &str) -> Vec<&LogEntry> {
        let search = search.trim().to_lowercase();
        let min = level_rank(min);
        self.entries(plugin)
            .filter(|e| level_rank(e.level) >= min)
            .filter(|e| search.is_empty() || e.lower.contains(&search))
            .collect()
    }

    /// „Leeren“: alle Einträge von `plugin` weg.
    pub fn clear(&mut self, plugin: &str) {
        self.entries.remove(plugin);
    }

    /// „Kopieren“: die gefilterten Einträge als Zeilen „HH:MM:SS  STUFE  Text“ (Ortszeit), je
    /// Zeile ein Eintrag.
    pub fn copy_text(&self, plugin: &str, min: Level, search: &str) -> String {
        self.filtered(plugin, min, search)
            .into_iter()
            .map(line)
            .collect::<Vec<_>>()
            .join("\n")
    }
}
