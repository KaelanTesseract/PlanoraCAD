//! Das Dokument im Test-Host: der Abschnitt des Plug-ins, Schritte (`begin` … `commit`) mit
//! Rückgängig, wie im Programm.
//!
//! - Ein Schritt braucht einen schreibenden Aufruf und ein offenes Dokument; ein zweites `begin`
//!   scheitert mit `transaction-open`.
//! - Im offenen Schritt liest `document.get` schon den neuen Stand.
//! - `commit` ohne Änderung legt keinen Schritt an; ein kurzer Schritt ohne `commit` wird am Ende
//!   des Aufrufs verworfen, ein langer (`begin-long`) bleibt offen.
//! - Wurde das Dokument seit `begin` gewechselt oder geschlossen, ändert `commit` nichts.
//! - Der Schlüssel des Schritts hat höchstens 256 Bytes; Änderungen an Körpern (`bodies.*`)
//!   gehören zum Schritt und gelten mit `commit`.

use super::texte::t;
use super::{
    Dokument, Schritt, Transaktion, Zustand, grenze_usize, kennung, koerper, max_befehlstext,
};
use crate::Result;
use crate::types::{DocState, DocumentEvent, Section};

/// Sind zwei Abschnitte gleich?
fn gleich(a: Option<&Section>, b: Option<&Section>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(a), Some(b)) => a.schema == b.schema && a.bytes == b.bytes,
        _ => false,
    }
}

impl Zustand {
    /// `document.state`.
    pub(crate) fn zustand_dokument(&self) -> Option<DocState> {
        // Ohne Programmdienste (während `init`) wie im Programm: kein Dokument.
        if !self.dienste {
            return None;
        }
        self.dokument.as_ref().map(|d| DocState {
            doc: d.id,
            section: d.section_rev,
            model: d.model_rev,
        })
    }

    /// `document.get`: im offenen Schritt der neue Stand.
    pub(crate) fn abschnitt_lesen(&self) -> Option<Section> {
        if !self.dienste {
            return None;
        }
        let d = self.dokument.as_ref()?;
        if let Some(tr) = &self.transaktion
            && tr.dokument == d.id
            && let Some(aenderung) = &tr.aenderung
        {
            return aenderung.clone();
        }
        d.abschnitt.clone()
    }

    /// `document.begin`/`begin-long`.
    pub(crate) fn schritt_beginnen(
        &mut self,
        label_key: &str,
        args: &[(String, String)],
        lang: bool,
    ) -> Result<()> {
        self.schreibbar()?;
        if self.transaktion.is_some() {
            return Err(kennung("transaction-open").to_string());
        }
        if label_key.len() > max_befehlstext() {
            let max = max_befehlstext().to_string();
            return Err(t("befehlstext-lang", &[("max", &max)]));
        }
        self.dienste_noetig()?;
        let Some(d) = &self.dokument else {
            return Err(t("kein-dokument", &[]));
        };
        // Der Text des Schritts: übersetzt wie `i18n.text`, sonst der Schlüssel.
        let label = self
            .texte
            .lookup(&self.sprache, label_key, args)
            .unwrap_or_else(|| label_key.to_string());
        self.transaktion = Some(Transaktion {
            label,
            lang,
            dokument: d.id,
            aenderung: None,
            koerper: Vec::new(),
            koerper_bytes: 0,
        });
        Ok(())
    }

    /// `document.set` (`Some`) und `document.remove` (`None`).
    pub(crate) fn abschnitt_setzen(&mut self, s: Option<&Section>) -> Result<()> {
        self.schreibbar()?;
        let Some(tr) = self.transaktion.as_mut() else {
            return Err(t("kein-schritt", &[]));
        };
        if !self.dienste {
            return Err(super::texte::dienst_fehlt());
        }
        if let Some(s) = s {
            let max = grenze_usize("max-section-bytes").min(grenze_usize("max-bytes"));
            if s.bytes.len() > max {
                return Err(t("zu-gross", &[("max", &max.to_string())]));
            }
        }
        tr.aenderung = Some(s.cloned());
        Ok(())
    }

    /// `document.commit`: Der Schritt endet in jedem Fall.
    pub(crate) fn schritt_abschliessen(&mut self) -> Result<()> {
        self.schreibbar()?;
        let Some(tr) = self.transaktion.take() else {
            return Err(t("kein-schritt", &[]));
        };
        self.dienste_noetig()?;
        let Some(d) = self.dokument.as_mut().filter(|d| d.id == tr.dokument) else {
            return Err(t("dokument-gewechselt", &[]));
        };
        // Ein gleicher Abschnitt ist keine Änderung; ohne Änderung kein Schritt.
        let abschnitt = tr
            .aenderung
            .filter(|neu| !gleich(d.abschnitt.as_ref(), neu.as_ref()));
        if abschnitt.is_none() && tr.koerper.is_empty() {
            return Ok(());
        }
        let vorher = abschnitt.map(|neu| {
            d.section_rev += 1;
            std::mem::replace(&mut d.abschnitt, neu)
        });
        let koerper_vorher = (!tr.koerper.is_empty()).then(|| {
            let alt = d.modell.koerper.clone();
            koerper::anwenden(&mut d.modell.koerper, tr.koerper);
            alt
        });
        d.model_rev += 1;
        d.verlauf.push(Schritt {
            label: tr.label,
            vorher,
            koerper_vorher,
        });
        Ok(())
    }

    /// Rückgängig: der letzte Schritt fällt, der Abschnitt davor gilt wieder.
    pub(crate) fn rueckgaengig(&mut self) -> bool {
        let Some(d) = self.dokument.as_mut() else {
            return false;
        };
        let Some(s) = d.verlauf.pop() else {
            return false;
        };
        if let Some(vorher) = s.vorher {
            d.abschnitt = vorher;
            d.section_rev += 1;
        }
        if let Some(k) = s.koerper_vorher {
            d.modell.koerper = k;
        }
        d.model_rev += 1;
        true
    }

    /// Ein Ereignis des Dokuments; `true`, wenn dabei ein langer Schritt verworfen wurde.
    pub(crate) fn dokument_ereignis(&mut self, e: DocumentEvent) -> bool {
        let wechsel = match e {
            DocumentEvent::Opened | DocumentEvent::Switched => {
                let id = self.naechstes_dokument;
                self.naechstes_dokument += 1;
                self.dokument = Some(Dokument::neu(id));
                true
            }
            DocumentEvent::Closed => {
                self.dokument = None;
                true
            }
            DocumentEvent::ChangedByUndo
            | DocumentEvent::StepCancelled
            | DocumentEvent::Recovered => false,
        };
        wechsel && self.transaktion.take().is_some()
    }
}
