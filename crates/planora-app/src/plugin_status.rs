//! Statuszeile der Plug-ins (Plug-ins Etappe 4, Lü20): Meldungen mit Ablaufzeit und Knopf, der
//! Verlauf der letzten [`HISTORY`] Meldungen aller Plug-ins und die Fortschrittsbalken.
//! Hintergrund-Aufgaben (Plug-ins Etappe 5, Lü01) zeigen ihren Balken auf demselben Weg (Schlüssel
//! `job:<id>`, mit „Abbrechen“); wartende Jobs zählen in „+n“ mit.
//!
//! `ui.message` läuft für die Anzeige weiter über `state.message` (crate::plugins::show) und kommt
//! hier nur in den Verlauf; [`StatusLog::current`] zeigt die Einträge aus `ui.status`. Bei beiden
//! gewinnt die jüngste Meldung: nach einer `ui.message` ist kein Statuseintrag mehr aktuell.

use crate::theme;
use crate::workspace::Workspace;
use planora_i18n::tr;
use planora_plugin_host::runtime::{Level, StatusLevel};
use std::collections::VecDeque;

/// So viele Meldungen behält der Verlauf (aller Plug-ins zusammen).
pub const HISTORY: usize = 50;

/// So viele Balken hat ein Plug-in höchstens; ein weiterer verdrängt seinen ältesten.
pub const MAX_BARS: usize = 16;

/// So lange (Sekunden) steht eine Meldung des Programms, wenn nichts anderes angegeben ist.
pub const SHOWN_S: f64 = 10.0;

/// So lange (Sekunden) bleibt eine Meldung nach dem Verlassen der Statuszeile mindestens stehen
/// ([`StatusLog::hover`]).
pub const HOLD_S: f64 = 1.0;

/// Eine Meldung im Verlauf (Text schon übersetzt und mit dem Namen des Plug-ins).
#[derive(Clone, Debug, PartialEq)]
pub struct StatusEntry {
    /// Kennung des Plug-ins.
    pub plugin: String,
    pub level: StatusLevel,
    pub text: String,
    /// Zeitpunkt der Meldung (Zeit der Oberfläche in Sekunden).
    pub at: f64,
    /// Ablaufzeit in Sekunden; 0: bis zur nächsten Meldung.
    pub expires_s: u32,
    /// Knopf: (Beschriftung, Befehls-Id).
    pub button: Option<(String, String)>,
}

/// Ein Fortschrittsbalken eines Plug-ins.
#[derive(Clone, Debug, PartialEq)]
pub struct ProgressBar {
    pub plugin: String,
    pub key: String,
    pub label: String,
    /// Anteil von 0 bis 1; `None`: unbestimmt.
    pub fraction: Option<f32>,
    /// Der Balken eines Jobs mit dieser Id: daneben steht „Abbrechen“.
    pub cancellable: Option<u64>,
    /// Der Job wartet noch auf einen Platz (zählt mit, wird aber nicht gezeigt, solange ein
    /// laufender Balken da ist).
    pub queued: bool,
    /// Der Job ist fertig, sein Ergebnis wartet noch auf die Zustellung
    /// ([`StatusLog::job_waits`]): der Balken bleibt voll stehen, ohne „Abbrechen“.
    pub waits: bool,
}

/// Ein Eintrag des Verlaufs mit seiner Herkunft.
#[derive(Clone, Debug)]
struct Eintrag {
    e: StatusEntry,
    /// Aus `ui.message` (nie in [`StatusLog::current`]).
    meldung: bool,
    /// Das Plug-in lief nicht mehr: der Knopf ist gesperrt.
    gesperrt: bool,
    /// Der Zeiger lag im letzten Bild auf der Statuszeile: die Meldung läuft nicht ab
    /// ([`StatusLog::hover`]).
    gehalten: bool,
    /// Bis dahin läuft die Meldung nicht ab, auch wenn ihre Zeit um ist (der Zeiger hat die
    /// Statuszeile eben verlassen).
    gehalten_bis: f64,
}

/// Verlauf und Balken aller Plug-ins.
#[derive(Default)]
pub struct StatusLog {
    /// Jüngste Meldung hinten.
    eintraege: VecDeque<Eintrag>,
    /// Balken in der Reihenfolge ihres Erscheinens (jüngster hinten).
    balken: Vec<ProgressBar>,
}

impl StatusLog {
    /// Eine Meldung aus `ui.status`; ältere als [`HISTORY`] fallen weg.
    pub fn push(&mut self, e: StatusEntry) {
        self.einreihen(e, false);
    }

    /// Eine Meldung aus `ui.message`: nur für den Verlauf (angezeigt über `state.message`).
    pub fn push_message(&mut self, e: StatusEntry) {
        self.einreihen(e, true);
    }

    fn einreihen(&mut self, e: StatusEntry, meldung: bool) {
        self.eintraege.push_back(Eintrag {
            e,
            meldung,
            gesperrt: false,
            gehalten: false,
            gehalten_bis: f64::NEG_INFINITY,
        });
        while self.eintraege.len() > HISTORY {
            self.eintraege.pop_front();
        }
    }

    /// Die Meldung für die Statuszeile zur Zeit `now`: die jüngste, solange nicht abgelaufen
    /// (`expires_s == 0`: bis zur nächsten) oder gehalten ([`StatusLog::hover`]).
    pub fn current(&self, now: f64) -> Option<&StatusEntry> {
        let last = self.eintraege.back()?;
        let laeuft = last.e.expires_s == 0 || last.gehalten || now < Self::ende(last);
        (!last.meldung && laeuft).then_some(&last.e)
    }

    /// Ablauf eines Eintrags mit Ablaufzeit: seine Zeit oder das Halten, was später kommt.
    fn ende(x: &Eintrag) -> f64 {
        (x.e.at + f64::from(x.e.expires_s)).max(x.gehalten_bis)
    }

    /// Wann die aktuelle Meldung abläuft (`None`: nie, gehalten oder keine).
    pub fn expires_at(&self, now: f64) -> Option<f64> {
        self.current(now)?;
        self.eintraege
            .back()
            .filter(|x| x.e.expires_s > 0 && !x.gehalten)
            .map(Self::ende)
    }

    /// Liegt der Zeiger zur Zeit `now` auf der Statuszeile (`on`)? Solange er dort liegt, läuft
    /// die aktuelle Meldung nicht ab (auch ohne neues Bild, bis zum nächsten), danach frühestens
    /// nach [`HOLD_S`]. Sonst verschwände ihr Knopf unter dem ruhenden Zeiger, und ein Klick ginge
    /// ins Leere (Handtest F3).
    pub fn hover(&mut self, now: f64, on: bool) {
        let alive = self.current(now).is_some();
        let Some(last) = self.eintraege.back_mut() else {
            return;
        };
        if on && alive {
            last.gehalten = true;
        } else if last.gehalten {
            last.gehalten = false;
            last.gehalten_bis = now + HOLD_S;
        }
    }

    /// Der Verlauf, jüngste zuerst.
    pub fn history(&self) -> impl Iterator<Item = &StatusEntry> {
        self.eintraege.iter().rev().map(|x| &x.e)
    }

    /// Der Verlauf mit dem Stand der Knöpfe (`true`: bedienbar), jüngste zuerst.
    pub fn history_with_buttons(&self) -> impl Iterator<Item = (&StatusEntry, bool)> {
        self.eintraege
            .iter()
            .rev()
            .map(|x| (&x.e, x.e.button.is_some() && !x.gesperrt))
    }

    /// Ist der Knopf der aktuellen Meldung bedienbar?
    pub fn current_button_enabled(&self, now: f64) -> bool {
        self.current(now).is_some()
            && self
                .eintraege
                .back()
                .is_some_and(|x| x.e.button.is_some() && !x.gesperrt)
    }

    /// Zeigt oder erneuert den Balken `key` des Plug-ins (ein neuer ist der jüngste; mehr als
    /// [`MAX_BARS`] je Plug-in: der älteste fällt weg).
    pub fn progress(&mut self, plugin: &str, key: &str, label: String, fraction: Option<f32>) {
        // Nur die eigenen Balken des Plug-ins (ein Schlüssel `job:1` aus `ui.progress` trifft
        // keinen Job-Balken).
        if let Some(b) = self
            .balken
            .iter_mut()
            .find(|b| b.plugin == plugin && b.key == key && b.cancellable.is_none())
        {
            b.label = label;
            b.fraction = fraction;
            return;
        }
        // Job-Balken zählen nicht mit: deren Zahl begrenzt schon der Host (laufend und wartend).
        let eigene = |b: &ProgressBar| b.plugin == plugin && b.cancellable.is_none();
        if self.balken.iter().filter(|b| eigene(b)).count() >= MAX_BARS
            && let Some(i) = self.balken.iter().position(eigene)
        {
            self.balken.remove(i);
        }
        self.balken.push(ProgressBar {
            plugin: plugin.to_string(),
            key: key.to_string(),
            label,
            fraction,
            cancellable: None,
            queued: false,
            waits: false,
        });
    }

    /// Nimmt den Balken `key` des Plug-ins weg.
    pub fn progress_done(&mut self, plugin: &str, key: &str) {
        self.balken
            .retain(|b| !(b.plugin == plugin && b.key == key && b.cancellable.is_none()));
    }

    /// Zeigt oder erneuert den Balken des Jobs `id` (Schlüssel `job:<id>`, mit „Abbrechen“);
    /// `queued`: er wartet noch. Ein neuer ist der jüngste, Erneuern ändert die Reihenfolge nicht.
    pub fn job_progress(
        &mut self,
        plugin: &str,
        id: u64,
        label: String,
        fraction: Option<f32>,
        queued: bool,
    ) {
        if let Some(b) = self
            .balken
            .iter_mut()
            .find(|b| b.plugin == plugin && b.cancellable == Some(id))
        {
            b.label = label;
            b.fraction = fraction;
            b.queued = queued;
            return;
        }
        self.balken.push(ProgressBar {
            plugin: plugin.to_string(),
            key: format!("job:{id}"),
            label,
            fraction,
            cancellable: Some(id),
            queued,
            waits: false,
        });
    }

    /// Der Job `id` ist fertig, sein Ergebnis wartet aber noch auf die Zustellung (etwa während
    /// eines offenen langen Schritts): sein Balken bleibt voll stehen, bis
    /// [`job_ended`](Self::job_ended) ihn nimmt; abzubrechen gibt es nichts mehr.
    pub fn job_waits(&mut self, plugin: &str, id: u64) {
        if let Some(b) = self
            .balken
            .iter_mut()
            .find(|b| b.plugin == plugin && b.cancellable == Some(id))
        {
            b.fraction = Some(1.0);
            b.queued = false;
            b.waits = true;
        }
    }

    /// Der Job `id` ist zu Ende: sein Balken verschwindet.
    pub fn job_ended(&mut self, plugin: &str, id: u64) {
        self.balken
            .retain(|b| !(b.plugin == plugin && b.cancellable == Some(id)));
    }

    /// Der gezeigte Balken und die Zahl aller Balken (wartende Jobs zählen mit). Gezeigt wird
    /// der jüngste, der nicht wartet; warten alle, der jüngste.
    pub fn shown_progress(&self) -> Option<(&ProgressBar, usize)> {
        let shown = self
            .balken
            .iter()
            .rev()
            .find(|b| !b.queued)
            .or_else(|| self.balken.last())?;
        Some((shown, self.balken.len()))
    }

    /// Ein Plug-in läuft nicht mehr: Balken weg, Knöpfe im Verlauf gesperrt.
    pub fn plugin_stopped(&mut self, plugin: &str) {
        self.balken.retain(|b| b.plugin != plugin);
        for x in self.eintraege.iter_mut().filter(|x| x.e.plugin == plugin) {
            x.gesperrt = true;
        }
    }

    /// Die Kennungen der Plug-ins mit Einträgen oder Balken (für das Aufräumen).
    pub fn plugins(&self) -> Vec<String> {
        let mut ids: Vec<String> = self
            .eintraege
            .iter()
            .filter(|x| !x.gesperrt)
            .map(|x| x.e.plugin.clone())
            .chain(self.balken.iter().map(|b| b.plugin.clone()))
            .collect();
        ids.sort();
        ids.dedup();
        ids
    }
}

/// Farbe einer Stufe aus dem Thema: Info wie die Hinweise, Warnung, Fehler, Erfolg.
pub fn level_color(level: StatusLevel, p: &theme::Palette) -> egui::Color32 {
    match level {
        StatusLevel::Info => p.text_secondary,
        StatusLevel::Warning => p.warning,
        StatusLevel::Error => p.error,
        StatusLevel::Success => p.ok,
    }
}

/// Stufe einer Meldung aus `ui.message`.
pub fn level_of(level: Level) -> StatusLevel {
    match level {
        Level::Info => StatusLevel::Info,
        Level::Warning => StatusLevel::Warning,
        Level::Error => StatusLevel::Error,
    }
}

/// Größte Höhe der Liste im Verlauf (danach rollt sie).
const HISTORY_H: f32 = 320.0;

/// Der Verlauf als Liste (jüngste oben), je Zeile Text in der Farbe der Stufe und der Knopf;
/// Knöpfe gestoppter Plug-ins und bei gesperrtem Dokument (`lock`, wie Menüs und Leiste) sind
/// gedämpft. Liefert den angeklickten Knopf: (Plug-in, Befehl).
pub fn history_ui(
    ui: &mut egui::Ui,
    log: &StatusLog,
    dark: bool,
    lock: Option<&str>,
) -> Option<(String, String)> {
    let p = theme::palette(dark);
    ui.label(egui::RichText::new(tr!("status-history-title")).font(theme::heading_font()));
    if log.history().next().is_none() {
        ui.label(egui::RichText::new(tr!("status-history-empty")).color(p.text_secondary));
        return None;
    }
    let mut chosen = None;
    let area = egui::ScrollArea::vertical()
        .max_height(HISTORY_H)
        .auto_shrink([false, true]);
    theme::scroll_area(ui, area, |ui| {
        for (i, (e, an)) in log.history_with_buttons().enumerate() {
            ui.push_id(i, |ui| {
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new(&e.text).color(level_color(e.level, p)));
                    let Some((label, command)) = &e.button else {
                        return;
                    };
                    let r = theme::entry(ui, an && lock.is_none(), egui::Button::new(label));
                    let r = match (an, lock) {
                        (false, _) => r.on_disabled_hover_text(tr!("status-button-stopped")),
                        (true, Some(why)) => r.on_disabled_hover_text(why),
                        (true, None) => r,
                    };
                    if r.clicked() {
                        chosen = Some((e.plugin.clone(), command.clone()));
                    }
                });
            });
        }
    });
    chosen
}

/// Der Knopf einer Meldung: führt den Befehl des Plug-ins aus, wie die Menüs mit dem bei der
/// Anmeldung genannten Arbeitsbereich des Befehls und ohne Ziel (ein Befehl, ein Schritt). Ist
/// das Dokument gesperrt, geschieht nichts (der Knopf ist dann gedämpft).
pub fn run_button(ws: &mut Workspace, plugin: &str, command: &str) {
    if crate::plugin_places::lock(ws).is_some() {
        return;
    }
    crate::plugin_places::run(ws, plugin, command);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(text: &str, at: f64, expires_s: u32) -> StatusEntry {
        StatusEntry {
            plugin: "p".into(),
            level: StatusLevel::Info,
            text: text.into(),
            at,
            expires_s,
            button: Some(("Knopf".into(), "befehl".into())),
        }
    }

    #[test]
    fn status_expires_and_stays_in_history() {
        let mut l = StatusLog::default();
        l.push(entry("a", 0.0, 2));
        assert_eq!(l.current(1.0).unwrap().text, "a");
        assert!(l.current(2.5).is_none());
        assert_eq!(l.history().count(), 1);
        l.push(entry("b", 3.0, 0));
        assert_eq!(l.current(1e6).unwrap().text, "b");
    }

    #[test]
    fn hover_keeps_status_while_pointer_is_on_it() {
        let mut l = StatusLog::default();
        l.push(entry("a", 1.0, 5));
        // Der Zeiger liegt ab 5,5 s auf der Zeile: die Meldung bleibt, auch lange ohne Bild.
        l.hover(5.5, true);
        assert!(l.current(60.0).is_some());
        assert_eq!(l.expires_at(60.0), None);
        // Er geht bei 61 s: noch HOLD_S stehen, dann weg.
        l.hover(61.0, false);
        assert_eq!(l.expires_at(61.0), Some(61.0 + HOLD_S));
        assert!(l.current(61.0 + HOLD_S).is_none());
        // Abgelaufenes kommt durch den Zeiger nicht wieder.
        l.hover(70.0, true);
        assert!(l.current(70.0).is_none());
        // Eine neue Meldung ist nicht gehalten.
        l.hover(71.0, true);
        l.push(entry("b", 72.0, 5));
        assert!(l.current(78.0).is_none());
    }

    #[test]
    fn message_ends_status_but_counts_in_history() {
        let mut l = StatusLog::default();
        l.push(entry("a", 0.0, 0));
        l.push_message(entry("m", 1.0, 0));
        assert!(l.current(2.0).is_none(), "die jüngere Meldung gewinnt");
        let texte: Vec<&str> = l.history().map(|e| e.text.as_str()).collect();
        assert_eq!(texte, ["m", "a"]);
    }

    #[test]
    fn history_keeps_fifty() {
        let mut l = StatusLog::default();
        for i in 0..60 {
            l.push(entry(&i.to_string(), f64::from(i), 0));
        }
        assert_eq!(l.history().count(), HISTORY);
        assert_eq!(l.history().next().unwrap().text, "59");
        assert_eq!(l.history().last().unwrap().text, "10");
    }

    #[test]
    fn newest_progress_shown_with_count() {
        let mut l = StatusLog::default();
        l.progress("p", "a", "A".into(), Some(0.5));
        l.progress("p", "b", "B".into(), None);
        let (b, n) = l.shown_progress().unwrap();
        assert_eq!((b.key.as_str(), n), ("b", 2));
        // Erneuern ändert die Reihenfolge nicht.
        l.progress("p", "a", "A2".into(), Some(0.75));
        assert_eq!(l.shown_progress().unwrap().0.key, "b");
        l.progress_done("p", "b");
        let (a, n) = l.shown_progress().unwrap();
        assert_eq!((a.key.as_str(), a.label.as_str(), n), ("a", "A2", 1));
        l.progress_done("p", "a");
        assert!(l.shown_progress().is_none());
    }

    #[test]
    fn at_most_sixteen_bars_per_plugin() {
        let mut l = StatusLog::default();
        l.progress("q", "fremd", "Q".into(), None);
        for i in 0..=MAX_BARS {
            l.progress("p", &i.to_string(), String::new(), None);
        }
        assert_eq!(l.shown_progress().unwrap().1, MAX_BARS + 1);
        assert!(
            l.balken.iter().all(|b| b.key != "0"),
            "der älteste fällt weg"
        );
        assert!(l.balken.iter().any(|b| b.plugin == "q"));
    }

    #[test]
    fn stopped_plugin_locks_buttons_and_drops_bars() {
        let mut l = StatusLog::default();
        l.push(entry("a", 0.0, 0));
        l.progress("p", "a", "A".into(), None);
        assert!(l.current_button_enabled(1.0));
        l.plugin_stopped("p");
        assert!(l.shown_progress().is_none());
        assert!(!l.current_button_enabled(1.0));
        assert!(l.history_with_buttons().all(|(_, an)| !an));
        assert!(l.plugins().is_empty());
    }

    #[test]
    fn job_bar_with_cancel_and_queued_counted() {
        let mut l = StatusLog::default();
        l.progress("p", "job:1", "Eigener".into(), Some(0.25));
        l.job_progress("p", 1, "Job 1".into(), None, false);
        l.job_progress("p", 2, "Job 2".into(), None, true);
        // Der wartende zählt mit, gezeigt wird der jüngste laufende.
        let (b, n) = l.shown_progress().unwrap();
        assert_eq!((b.key.as_str(), b.cancellable, n), ("job:1", Some(1), 3));
        assert_eq!(b.label, "Job 1");
        // Er beginnt zu laufen: jetzt ist er der gezeigte.
        l.job_progress("p", 2, "Job 2".into(), Some(0.5), false);
        let (b, n) = l.shown_progress().unwrap();
        assert_eq!((b.cancellable, b.fraction, n), (Some(2), Some(0.5), 3));
        // Das Ende nimmt nur den Job-Balken weg, nicht den gleichnamigen aus `ui.progress`.
        l.job_ended("p", 2);
        l.job_ended("p", 1);
        let (b, n) = l.shown_progress().unwrap();
        assert_eq!((b.label.as_str(), b.cancellable, n), ("Eigener", None, 1));
        // `progress_done` mit dem Schlüssel eines Jobs trifft keinen Job-Balken.
        l.job_progress("p", 3, "Job 3".into(), None, false);
        l.progress_done("p", "job:1");
        let (b, n) = l.shown_progress().unwrap();
        assert_eq!((b.cancellable, n), (Some(3), 1));
    }

    #[test]
    fn only_queued_jobs_show_newest() {
        let mut l = StatusLog::default();
        l.job_progress("p", 5, "A".into(), None, true);
        l.job_progress("p", 6, "B".into(), None, true);
        let (b, n) = l.shown_progress().unwrap();
        assert_eq!((b.cancellable, n), (Some(6), 2));
    }

    #[test]
    fn job_bars_do_not_push_out_progress_bars() {
        let mut l = StatusLog::default();
        l.progress("p", "eigen", "E".into(), None);
        for id in 0..20 {
            l.job_progress("p", id, String::new(), None, id >= 4);
        }
        for i in 0..MAX_BARS - 1 {
            l.progress("p", &i.to_string(), String::new(), None);
        }
        assert!(l.balken.iter().any(|b| b.key == "eigen"));
        assert_eq!(
            l.balken.iter().filter(|b| b.cancellable.is_some()).count(),
            20
        );
        l.plugin_stopped("p");
        assert!(l.shown_progress().is_none());
    }
}
