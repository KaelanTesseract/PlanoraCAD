//! „Zahnradsatz aus Liste“: ein Hintergrund-Job liest eine CSV-Datei, `on-job` setzt alle Räder
//! in einem Schritt ein.
//!
//! Der Ablauf, so wie ihn jedes Plug-in mit langen Aufgaben hat:
//!
//! 1. Der Befehl öffnet den Datei-Dialog (`ui.choose-file`, nur CSV). Die Antwort kommt als
//!    `on-result` mit einem Dateigriff.
//! 2. [`Zahnrad::satz_starten`] startet den Job `satz` mit dem Griff als Eingabe (`job.start`).
//!    `watch = document`: Ändert sich das Dokument, bevor das Ergebnis da ist, kommt `stale` statt
//!    `done` und es wird nichts eingesetzt. Das Programm zeigt den Job mit „Abbrechen“ in der
//!    Statuszeile.
//! 3. [`rechnen`] läuft in einer frischen Instanz (ohne `init`, ohne Zugriff auf Modell und
//!    Dokument): liest die Datei in Stücken zu [`STUECK`] Bytes (`files.read-at`), meldet nach
//!    jedem Stück den Fortschritt (`job-ctx.progress`) und fragt davor, ob abgebrochen wurde
//!    (`job-ctx.cancelled`).
//! 4. [`Zahnrad::satz_fertig`] (`on-job`, wieder in der Hauptinstanz) setzt bei `done` alle Räder
//!    in **einem** Schritt ein. Abgebrochen, veraltet oder mit einem Fehler (der die Zeilennummer
//!    nennt) bleibt das Modell, wie es war.

use crate::csv::{self, Leser, Rad};
use crate::{Tabelle, Werte, Zahnrad, einfuegen, schritt, status};
use planora_plugin::types::{FileFilter, FileMode, JobId, JobOutcome, StatusLevel, Watch};
use planora_plugin::{files, job, job_ctx, tr, ui};

/// So viel liest der Job auf einmal aus der Datei (64 KiB).
pub const STUECK: u32 = 64 * 1024;

impl Werte {
    /// Das Zahnrad einer Zeile der Liste: auf der XY-Ebene, ohne Profil, mit einer Bohrung, die zu
    /// den Zähnen passt.
    pub(crate) fn von(rad: &Rad) -> Werte {
        let mut w = Werte {
            zaehne: rad.zaehne,
            modul: rad.modul,
            dicke: rad.dicke,
            x: rad.x,
            y: rad.y,
            ..Werte::default()
        };
        // `bohrung_max` rechnet mit Zähnen und Modul: bei ungültigen Werten kommt `pruefen`
        // später zu Wort, hier genügt irgendeine endliche Zahl.
        let wunsch = Werte::default().bohrung;
        if w.zaehne > 0 && w.modul.is_finite() {
            w.bohrung_passend(wunsch);
        }
        w
    }
}

impl Zahnrad {
    /// Läuft schon ein Satz? Dann meldet die Statuszeile es, und der zweite wird nicht gestartet (es
    /// gibt nur einen Job `satz`).
    fn satz_laeuft(&self) -> bool {
        let ja = self.satz_job.is_some();
        if ja {
            status(StatusLevel::Warning, "satz-laeuft", Vec::new());
        }
        ja
    }

    /// Öffnet den Datei-Dialog (CSV); die Wahl kommt über `on-result`.
    pub(crate) fn satz_waehlen(&mut self) -> Result<(), String> {
        if self.satz_laeuft() {
            return Ok(());
        }
        let filter = [FileFilter {
            label_key: "filter-csv".into(),
            extensions: vec!["csv".into(), "txt".into()],
        }];
        let id = ui::choose_file(FileMode::Open, &filter, "");
        self.wartet_datei = Some(id);
        Ok(())
    }

    /// Startet den Job `satz` für die Datei `griff`.
    pub(crate) fn satz_starten(&mut self, griff: u64) -> Result<(), String> {
        if self.satz_laeuft() {
            return Ok(());
        }
        let id = job::start(
            "satz",
            &griff.to_le_bytes(),
            "satz-job",
            &[],
            Watch::Document,
        )?;
        self.satz_job = Some(id);
        Ok(())
    }

    /// `on-job`: das Ergebnis des Jobs `satz`; andere Jobs gibt es nicht.
    pub(crate) fn satz_fertig(&mut self, id: JobId, ausgang: JobOutcome) {
        if self.satz_job.take_if(|j| *j == id).is_none() {
            return;
        }
        match ausgang {
            JobOutcome::Done(bytes) => {
                if let Err(e) = einsetzen(&csv::dekodieren(&bytes), &self.dezimal) {
                    melden("satz-fehler", e);
                }
            }
            JobOutcome::Cancelled => status(StatusLevel::Info, "satz-abgebrochen", Vec::new()),
            JobOutcome::Stale => status(StatusLevel::Warning, "satz-veraltet", Vec::new()),
            JobOutcome::Failed(e) | JobOutcome::Crashed(e) => melden("satz-fehler", e),
        }
    }
}

/// `run-job("satz")`: die Datei lesen, in Stücken; das Ergebnis sind die Zahnräder
/// ([`csv::kodieren`]). Ein Fehler in der Liste ist ein Fehler des Jobs mit der Meldung samt
/// Zeilennummer.
pub fn rechnen(eingabe: &[u8]) -> Result<Vec<u8>, String> {
    let griff = eingabe
        .get(..8)
        .and_then(|b| b.try_into().ok())
        .map(u64::from_le_bytes)
        .ok_or_else(|| tr!("satz-fehler-eingabe"))?;
    let groesse = files::size(griff)?;
    let mut leser = Leser::new();
    let mut pos = 0u64;
    while pos < groesse {
        // Vor jedem Stück fragen: Beim Abbruch endet der Job, ohne dass etwas übrig bleibt.
        if job_ctx::cancelled() {
            return Err(tr!("satz-abgebrochen"));
        }
        let stueck = files::read_at(griff, pos, STUECK)?;
        if stueck.is_empty() {
            break;
        }
        pos += stueck.len() as u64;
        leser.stueck(&stueck).map_err(|e| e.text())?;
        job_ctx::progress(Some((pos as f64 / groesse as f64) as f32));
    }
    let raeder = leser.ende().map_err(|e| e.text())?;
    job_ctx::progress(Some(1.0));
    Ok(csv::kodieren(&raeder))
}

/// Setzt alle Räder in einem Schritt ein und meldet, wie viele es waren.
fn einsetzen(raeder: &[Rad], dezimal: &str) -> Result<(), String> {
    if raeder.is_empty() {
        status(StatusLevel::Warning, "satz-leer", Vec::new());
        return Ok(());
    }
    schritt("satz-einfuegen", |t: &mut Tabelle| {
        for rad in raeder {
            einfuegen(t, &Werte::von(rad), dezimal)?;
        }
        Ok(())
    })?;
    status(
        StatusLevel::Success,
        "satz-fertig",
        vec![("n".to_string(), raeder.len().to_string())],
    );
    Ok(())
}

/// Eine Fehlermeldung in der Statuszeile.
fn melden(key: &str, fehler: String) {
    status(
        StatusLevel::Error,
        key,
        vec![("fehler".to_string(), fehler)],
    );
}
