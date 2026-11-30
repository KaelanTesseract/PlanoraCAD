//! Oberfläche im Test-Host: Dialoge, Datei-Dialog, Rechte, Netz und Zwischenablage.

use super::texte::t;
use super::{Datei, OffenerDialog, Wartend, Zustand, grenze, grenze_usize};
use crate::Result;
use crate::types::{
    Dialog, FieldKind, FieldValue, FileFilter, FileMode, Picked, RequestId, RequestResult, Right,
};
use std::collections::BTreeMap;

/// Der Anfangswert eines Felds wie im Programm (`None`: Feld ohne Wert).
fn anfangswert(kind: &FieldKind) -> Option<FieldValue> {
    match kind {
        FieldKind::Label | FieldKind::Group(_) | FieldKind::Separator | FieldKind::Preview(_) => {
            None
        }
        FieldKind::Text(s) => Some(FieldValue::Text(s.clone())),
        FieldKind::Number(n) => Some(FieldValue::Number((n.value, n.formula.clone()))),
        FieldKind::Toggle(b) => Some(FieldValue::Toggle(*b)),
        FieldKind::Choice((_, gewaehlt)) | FieldKind::Buttons((_, gewaehlt)) => {
            Some(FieldValue::Choice(gewaehlt.clone()))
        }
        FieldKind::Table((_, _, gewaehlt)) => Some(FieldValue::Table(gewaehlt.clone())),
        FieldKind::Pick(_) => Some(FieldValue::Picked(Picked::None)),
    }
}

/// Ungefähre Größe eines Dialogs in Bytes: alle Texte, Zellen und Vorschaubytes.
fn dialog_bytes(d: &Dialog) -> u64 {
    let mut n = d.id.len() + d.title_key.len();
    for f in &d.fields {
        n += f.id.len() + f.label_key.len();
        n += match &f.kind {
            FieldKind::Label | FieldKind::Separator | FieldKind::Pick(_) => 0,
            FieldKind::Text(s) => s.len(),
            FieldKind::Number(z) => 8 + z.formula.len(),
            FieldKind::Toggle(_) => 1,
            FieldKind::Choice((o, s)) | FieldKind::Buttons((o, s)) => {
                s.len()
                    + o.iter()
                        .map(|o| o.id.len() + o.label_key.len())
                        .sum::<usize>()
            }
            FieldKind::Table((spalten, zeilen, s)) => {
                s.as_ref().map_or(0, String::len)
                    + spalten
                        .iter()
                        .map(|c| c.id.len() + c.label_key.len())
                        .sum::<usize>()
                    + zeilen
                        .iter()
                        .map(|r| r.id.len() + r.cells.iter().map(String::len).sum::<usize>())
                        .sum::<usize>()
            }
            FieldKind::Group((titel, _, felder)) => {
                titel.len() + felder.iter().map(String::len).sum::<usize>()
            }
            FieldKind::Preview((_, bytes)) => bytes.len(),
        };
    }
    n as u64
}

impl Zustand {
    /// `ui.open-dialog`: neu oder, bei gleicher Kennung, mit neuen Feldern (Werte gleicher
    /// Feldkennung und Art bleiben).
    pub(crate) fn dialog_oeffnen(&mut self, d: &Dialog) -> Result<()> {
        let max = grenze("max-dialog-bytes");
        if dialog_bytes(d) > max {
            return Err(t("dialog-gross", &[("max", &max.to_string())]));
        }
        super::pruefen::dialog(d)?;
        let i = self.dialoge.iter().position(|o| o.id == d.id);
        let mut alt = i.map(|i| std::mem::take(&mut self.dialog_werte[i].werte));
        let mut werte = BTreeMap::new();
        for f in &d.fields {
            let Some(neu) = anfangswert(&f.kind) else {
                continue;
            };
            let wert = match alt.as_mut().and_then(|a| a.remove(&f.id)) {
                Some(w) if std::mem::discriminant(&w) == std::mem::discriminant(&neu) => w,
                _ => neu,
            };
            werte.insert(f.id.clone(), wert);
        }
        match i {
            Some(i) => {
                self.dialoge[i] = d.clone();
                self.dialog_werte[i] = OffenerDialog { werte };
            }
            None => {
                self.dialoge.push(d.clone());
                self.dialog_werte.push(OffenerDialog { werte });
            }
        }
        Ok(())
    }

    /// `ui.close-dialog`: ohne Ereignis an das Plug-in.
    pub(crate) fn dialog_schliessen(&mut self, id: &str) {
        if let Some(i) = self.dialoge.iter().position(|d| d.id == id) {
            self.dialoge.remove(i);
            self.dialog_werte.remove(i);
        }
    }

    /// `ui.choose-file`: Antwort aus [`super::TestHost::answer_file`] nach dem Aufruf; ohne
    /// Antwort wartet die Anfrage. Zu viele oder zu lange Filter und ein zweiter Datei-Dialog,
    /// solange einer offen ist, scheitern (wie im Programm über `on-result`).
    pub(crate) fn datei_waehlen(
        &mut self,
        _mode: FileMode,
        filters: &[FileFilter],
        suggested: &str,
    ) -> RequestId {
        let id = self.anfrage();
        if let Err(text) = super::pruefen::datei_dialog(filters, suggested) {
            self.zustellungen
                .push_back((id, RequestResult::Failed(text)));
            return id;
        }
        if self.datei_offen.is_some() {
            let e = RequestResult::Failed(t("datei-dialog-offen", &[]));
            self.zustellungen.push_back((id, e));
            return id;
        }
        match self.datei_antwort.take() {
            Some(antwort) => self.datei_zustellen(id, antwort),
            None => self.datei_offen = Some(id),
        }
        id
    }

    /// Stellt die Antwort des Datei-Dialogs zu: eine Datei mit Griff oder `cancelled`.
    pub(crate) fn datei_zustellen(&mut self, id: RequestId, antwort: Option<Vec<u8>>) {
        let e = match antwort {
            Some(bytes) => {
                self.naechster_griff += 1;
                let h = self.naechster_griff;
                // Wie im Programm: über `max-file-handles` fällt der älteste Griff.
                while self.dateien.len() >= grenze_usize("max-file-handles") {
                    self.dateien.pop_first();
                }
                self.dateien.insert(h, Datei { bytes });
                RequestResult::File(h)
            }
            None => RequestResult::Cancelled,
        };
        self.zustellungen.push_back((id, e));
    }

    /// `rights.request`: entschieden ⇒ Antwort nach dem Aufruf, sonst wartet die Nachfrage auf
    /// [`super::TestHost::grant`] oder [`super::TestHost::deny`].
    pub(crate) fn recht_anfragen(&mut self, r: Right) -> RequestId {
        let id = self.anfrage();
        match self.recht(r) {
            Some(true) => self.zustellungen.push_back((id, RequestResult::Granted)),
            Some(false) => self.zustellungen.push_back((id, RequestResult::Denied)),
            None => self.wartend.push(Wartend::Recht(id, r)),
        }
        id
    }

    /// `net.get`: Adresse prüfen, dann je nach Recht `denied`, Nachfrage oder Antwort aus
    /// [`super::TestHost::answer_net`] (ohne Antwort wartet die Anfrage).
    pub(crate) fn netz_abrufen(&mut self, url: &str) -> Result<RequestId> {
        let max = grenze("max-url-len");
        if url.len() as u64 > max {
            return Err(t("url-lang", &[("max", &max.to_string())]));
        }
        let https = url
            .split_once("://")
            .is_some_and(|(s, _)| s.eq_ignore_ascii_case("https"));
        if !https {
            return Err(t("url-https", &[]));
        }
        let id = self.anfrage();
        match self.recht(Right::Net) {
            Some(true) => self.netz_senden(id, url.to_string()),
            Some(false) => self.zustellungen.push_back((id, RequestResult::Denied)),
            None => self.wartend.push(Wartend::Netz(id, url.to_string())),
        }
        Ok(id)
    }

    /// Eine erlaubte Anfrage geht ab: wie im Programm höchstens `max-net` gleichzeitig (eine
    /// weitere endet mit `failed`). Beantwortet wird sie erst nach dem Ende des Aufrufs
    /// ([`Self::netz_beantworten`]), wie im Programm, das erst nach dem Aufruf sendet.
    pub(crate) fn netz_senden(&mut self, id: RequestId, url: String) {
        let max = grenze_usize("max-net");
        if self.netz_offen.len() >= max {
            let text = t("netz-viele", &[("max", &max.to_string())]);
            self.zustellungen
                .push_back((id, RequestResult::Failed(text)));
            return;
        }
        self.netz_offen.push((id, url));
    }

    /// Beantwortet die erlaubten Netzanfragen, für die der Test eine Antwort gesetzt hat.
    pub(crate) fn netz_beantworten(&mut self) {
        let offen = std::mem::take(&mut self.netz_offen);
        for (id, url) in offen {
            match self.netz_antworten.get(&url) {
                Some(Ok(r)) => {
                    let e = RequestResult::Http(r.clone());
                    self.zustellungen.push_back((id, e));
                }
                Some(Err(text)) => {
                    let e = RequestResult::Failed(text.clone());
                    self.zustellungen.push_back((id, e));
                }
                None => self.netz_offen.push((id, url)),
            }
        }
    }

    /// `clipboard.write-text`: nur in Aufrufen des Nutzers und höchstens `max-clipboard` Bytes.
    pub(crate) fn zwischenablage_schreiben(&mut self, text: &str) -> Result<()> {
        // Die Länge prüft das Programm vor dem Kopieren, also vor dem Aufruf des Nutzers.
        if text.len() > grenze_usize("max-clipboard") {
            return Err(t("zwischenablage-gross", &[]));
        }
        if !self.aufruf.is_some_and(|a| a.nutzer) {
            return Err(t("zwischenablage-nein", &[]));
        }
        self.zwischenablage = Some(text.to_string());
        Ok(())
    }
}
