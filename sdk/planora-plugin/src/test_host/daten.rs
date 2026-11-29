//! Daten im Test-Host: der eigene Datenordner (`data`, Grenze `data-mb`), der freigegebene Ordner
//! (`folder`, Recht `fs-folder`) und die Dateien aus dem Datei-Dialog (`files`).
//!
//! Beide Ordner liegen im Temp-Ordner des Test-Hosts. Offene Anhänge (`append` bis `finish`)
//! hält der Test-Host im Speicher; sie zählen beim Datenordner zur Belegung.

use super::texte::t;
use super::{Datei, Zustand, grenze, grenze_usize, kennung};
use crate::Result;
use crate::types::{Area, JobId, Right};
use std::fs;
use std::path::{Path, PathBuf};

/// Ein offener Anhang: wer ihn begann (`None` die Hauptinstanz, sonst der Job) und die Bytes.
/// Nur der Besitzer setzt ihn fort, schließt ihn ab oder verwirft ihn (wie im Programm).
pub(crate) struct Anhang {
    pub(crate) besitzer: Option<JobId>,
    pub(crate) bytes: Vec<u8>,
}

/// Windows-Gerätenamen, die als Dateiname auf ein Gerät zeigen (wie im Programm).
const GERAETE: [&str; 30] = [
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9", "CONIN$",
    "CONOUT$", "COM¹", "COM²", "COM³", "LPT¹", "LPT²", "LPT³",
];

/// Prüft einen Pfad wie das Programm: relativ, nur `/` als Trenner, keine Teile `..`, `.`, leer,
/// mit Punkt oder Leerzeichen am Ende oder Gerätenamen, höchstens `max-path` Bytes. Leer heißt
/// der Ordner selbst.
pub(crate) fn pfad_pruefen(rel: &str) -> Result<()> {
    let falsch = || Err(t("pfad", &[("path", rel)]));
    if rel.len() > grenze_usize("max-path") || rel.contains('\\') || rel.contains(':') {
        return falsch();
    }
    if rel.chars().any(char::is_control) {
        return falsch();
    }
    if rel.is_empty() {
        return Ok(());
    }
    let schlecht = |teil: &str| {
        let stamm = teil.split('.').next().unwrap_or(teil).trim_end();
        teil.is_empty()
            || teil == "."
            || teil == ".."
            || teil.ends_with('.')
            || teil.ends_with(' ')
            || GERAETE.iter().any(|g| g.eq_ignore_ascii_case(stamm))
    };
    if rel.split('/').any(schlecht) {
        return falsch();
    }
    Ok(())
}

/// Wie [`pfad_pruefen`], aber nicht leer (eine Datei).
fn datei_pfad(rel: &str) -> Result<()> {
    pfad_pruefen(rel)?;
    if rel.is_empty() {
        return Err(t("pfad", &[("path", rel)]));
    }
    Ok(())
}

/// Fehler, wenn mehr als `max-bytes` in einem Aufruf gehen sollen.
fn groesse_pruefen(len: usize) -> Result<()> {
    let max = grenze_usize("max-bytes");
    if len > max {
        return Err(t("zu-gross", &[("max", &max.to_string())]));
    }
    Ok(())
}

fn io(e: &std::io::Error) -> String {
    t("datei", &[("error", &e.to_string())])
}

/// Das Ziel eines Anhangs an eine Datei aus dem Datei-Dialog.
pub(crate) fn griff_ziel(h: u64) -> String {
    format!("files/{h}")
}

fn bereich_name(a: Area) -> &'static str {
    match a {
        Area::Data => "data",
        Area::Cache => "cache",
    }
}

/// Endung der Zwischendateien des Programms (unsichtbar für das Plug-in).
const ZWISCHENDATEI: &str = ".planora-part";

/// Ist `name` eine Zwischendatei des Programms (Endung ohne Groß- und Kleinschreibung)?
fn zwischendatei(name: &str) -> bool {
    let (n, s) = (name.as_bytes(), ZWISCHENDATEI.as_bytes());
    n.len() >= s.len() && n[n.len() - s.len()..].eq_ignore_ascii_case(s)
}

/// Fehler bei mehr als `max-folder-entries` Einträgen (wie im Programm).
fn eintraege_pruefen(namen: &[String]) -> Result<()> {
    if namen.len() > grenze_usize("max-folder-entries") {
        let max = grenze("max-folder-entries").to_string();
        return Err(t("zu-viele-eintraege", &[("max", &max)]));
    }
    Ok(())
}

/// Die Namen in einem Ordner: Unterordner mit `/` am Ende, sortiert.
fn liste(dir: &Path) -> Result<Vec<String>> {
    let mut namen = Vec::new();
    for e in fs::read_dir(dir).map_err(|e| io(&e))? {
        let e = e.map_err(|e| io(&e))?;
        let Ok(name) = e.file_name().into_string() else {
            continue;
        };
        let ordner = e.file_type().map_err(|e| io(&e))?.is_dir();
        namen.push(if ordner { format!("{name}/") } else { name });
    }
    namen.sort();
    Ok(namen)
}

fn lesen(p: &Path) -> Result<Vec<u8>> {
    let bytes = fs::read(p).map_err(|e| io(&e))?;
    groesse_pruefen(bytes.len())?;
    Ok(bytes)
}

fn lesen_ab(p: &Path, offset: u64, len: u32) -> Result<Vec<u8>> {
    groesse_pruefen(len as usize)?;
    let bytes = fs::read(p).map_err(|e| io(&e))?;
    Ok(ausschnitt(&bytes, offset, len))
}

/// Bis zu `len` Bytes ab `offset` (weniger am Ende der Datei, leer dahinter).
fn ausschnitt(bytes: &[u8], offset: u64, len: u32) -> Vec<u8> {
    let start = usize::try_from(offset)
        .unwrap_or(usize::MAX)
        .min(bytes.len());
    let ende = start.saturating_add(len as usize).min(bytes.len());
    bytes[start..ende].to_vec()
}

fn schreiben(p: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(eltern) = p.parent() {
        fs::create_dir_all(eltern).map_err(|e| io(&e))?;
    }
    fs::write(p, bytes).map_err(|e| io(&e))
}

fn groesse(p: &Path) -> Result<u64> {
    let m = fs::metadata(p).map_err(|e| io(&e))?;
    if !m.is_file() {
        return Err(t("pfad", &[("path", &p.display().to_string())]));
    }
    Ok(m.len())
}

/// Bytes aller Dateien unter `dir`.
fn belegung(dir: &Path) -> u64 {
    let Ok(eintraege) = fs::read_dir(dir) else {
        return 0;
    };
    eintraege
        .flatten()
        .map(|e| match e.file_type() {
            Ok(t) if t.is_dir() => belegung(&e.path()),
            Ok(_) => e.metadata().map_or(0, |m| m.len()),
            Err(_) => 0,
        })
        .sum()
}

impl Zustand {
    /// Der Ordner eines Bereichs des eigenen Datenordners.
    pub(crate) fn bereich(&self, a: Area) -> &Path {
        match a {
            Area::Data => &self.data,
            Area::Cache => &self.cache,
        }
    }

    /// Der freigegebene Ordner.
    pub(crate) fn ordner(&self) -> &Path {
        &self.folder
    }

    fn daten_pfad(&self, a: Area, rel: &str) -> PathBuf {
        self.bereich(a).join(rel)
    }

    /// Wer gerade schreibt: der laufende Job oder die Hauptinstanz (`None`).
    fn besitzer(&self) -> Option<JobId> {
        self.job_lauf.as_ref().map(|l| l.id)
    }

    /// Fehler, wenn an `ziel` ein Anhang eines anderen Besitzers offen ist (wie im Programm:
    /// sonst schrieben zwei unbemerkt ineinander).
    fn anhang_eigen(&self, ziel: &str) -> Result<()> {
        match self.anhaenge.get(ziel) {
            Some(a) if a.besitzer != self.besitzer() => Err(t("anhang-belegt", &[])),
            _ => Ok(()),
        }
    }

    /// `abort`: verwirft den eigenen Anhang an `ziel`; einen fremden lässt es stehen.
    pub(crate) fn anhang_verwerfen(&mut self, ziel: &str) {
        if self.anhang_eigen(ziel).is_ok() {
            self.anhaenge.remove(ziel);
        }
    }

    fn daten_ziel(a: Area, rel: &str) -> String {
        format!("{}/{rel}", bereich_name(a))
    }

    /// Belegte Bytes des Datenordners samt offener Anhänge.
    pub(crate) fn belegt(&self) -> u64 {
        let offen: u64 = self
            .anhaenge
            .iter()
            .filter(|(k, _)| k.starts_with("data/") || k.starts_with("cache/"))
            .map(|(_, a)| a.bytes.len() as u64)
            .sum();
        belegung(&self.data) + belegung(&self.cache) + offen
    }

    /// Reserviert `neu` Bytes, wobei `frei` Bytes frei werden; sonst `data-full`.
    fn platz(&self, neu: u64, frei: u64) -> Result<()> {
        if self.belegt().saturating_sub(frei).saturating_add(neu) > self.data_grenze {
            return Err(kennung("data-full").to_string());
        }
        Ok(())
    }

    /// Anhängen an ein Ziel mit Prüfung der größten Datei aus `append`.
    fn anhang(&mut self, ziel: String, bytes: &[u8]) -> Result<()> {
        self.anhang_eigen(&ziel)?;
        let max = grenze("max-append-file");
        let bisher = self.anhaenge.get(&ziel).map_or(0, |a| a.bytes.len() as u64);
        if bisher + bytes.len() as u64 > max {
            return Err(t("zu-gross", &[("max", &max.to_string())]));
        }
        let besitzer = self.besitzer();
        self.anhaenge
            .entry(ziel)
            .or_insert_with(|| Anhang {
                besitzer,
                bytes: Vec::new(),
            })
            .bytes
            .extend_from_slice(bytes);
        Ok(())
    }

    /// Der fertige eigene Anhang eines Ziels; ein fremder ist belegt, keiner `not-appending`.
    fn anhang_nehmen(&mut self, ziel: &str) -> Result<Vec<u8>> {
        self.anhang_eigen(ziel)?;
        self.anhaenge
            .remove(ziel)
            .map(|a| a.bytes)
            .ok_or_else(|| kennung("not-appending").to_string())
    }

    // data

    /// `data.list`: wie im Programm ohne Zwischendateien (`*.planora-part`) und höchstens
    /// `max-folder-entries` Einträge.
    pub(crate) fn daten_liste(&self, a: Area, rel: &str) -> Result<Vec<String>> {
        pfad_pruefen(rel)?;
        let mut namen = liste(&self.daten_pfad(a, rel))?;
        namen.retain(|n| n.ends_with('/') || !zwischendatei(n));
        eintraege_pruefen(&namen)?;
        Ok(namen)
    }

    pub(crate) fn daten_groesse(&self, a: Area, rel: &str) -> Result<u64> {
        datei_pfad(rel)?;
        groesse(&self.daten_pfad(a, rel))
    }

    pub(crate) fn daten_lesen(&self, a: Area, rel: &str) -> Result<Vec<u8>> {
        datei_pfad(rel)?;
        lesen(&self.daten_pfad(a, rel))
    }

    pub(crate) fn daten_lesen_ab(
        &self,
        a: Area,
        rel: &str,
        offset: u64,
        len: u32,
    ) -> Result<Vec<u8>> {
        datei_pfad(rel)?;
        lesen_ab(&self.daten_pfad(a, rel), offset, len)
    }

    pub(crate) fn daten_schreiben(&mut self, a: Area, rel: &str, bytes: &[u8]) -> Result<()> {
        self.schreibbar()?;
        datei_pfad(rel)?;
        groesse_pruefen(bytes.len())?;
        let p = self.daten_pfad(a, rel);
        let alt = fs::metadata(&p).map_or(0, |m| if m.is_file() { m.len() } else { 0 });
        self.platz(bytes.len() as u64, alt)?;
        schreiben(&p, bytes)
    }

    pub(crate) fn daten_anhaengen(&mut self, a: Area, rel: &str, bytes: &[u8]) -> Result<()> {
        self.schreibbar()?;
        datei_pfad(rel)?;
        groesse_pruefen(bytes.len())?;
        self.platz(bytes.len() as u64, 0)?;
        self.anhang(Self::daten_ziel(a, rel), bytes)
    }

    pub(crate) fn daten_abschliessen(&mut self, a: Area, rel: &str) -> Result<()> {
        self.schreibbar()?;
        datei_pfad(rel)?;
        let bytes = self.anhang_nehmen(&Self::daten_ziel(a, rel))?;
        schreiben(&self.daten_pfad(a, rel), &bytes)
    }

    pub(crate) fn daten_verwerfen(&mut self, a: Area, rel: &str) {
        if datei_pfad(rel).is_ok() {
            self.anhang_verwerfen(&Self::daten_ziel(a, rel));
        }
    }

    pub(crate) fn daten_entfernen(&mut self, a: Area, rel: &str) -> Result<()> {
        self.schreibbar()?;
        datei_pfad(rel)?;
        let p = self.daten_pfad(a, rel);
        let m = fs::metadata(&p).map_err(|e| io(&e))?;
        if m.is_dir() {
            fs::remove_dir_all(&p).map_err(|e| io(&e))
        } else {
            fs::remove_file(&p).map_err(|e| io(&e))
        }
    }

    // folder

    fn ordner_pfad(&self, rel: &str) -> PathBuf {
        self.folder.join(rel)
    }

    pub(crate) fn ordner_liste(&self, rel: &str) -> Result<Vec<String>> {
        pfad_pruefen(rel)?;
        self.recht_noetig(Right::FsFolder)?;
        self.dienste_noetig()?;
        let namen = liste(&self.ordner_pfad(rel))?;
        eintraege_pruefen(&namen)?;
        Ok(namen)
    }

    pub(crate) fn ordner_lesen(&self, rel: &str) -> Result<Vec<u8>> {
        pfad_pruefen(rel)?;
        self.recht_noetig(Right::FsFolder)?;
        self.dienste_noetig()?;
        lesen(&self.ordner_pfad(rel))
    }

    pub(crate) fn ordner_schreiben(&mut self, rel: &str, bytes: &[u8]) -> Result<()> {
        self.schreibbar()?;
        datei_pfad(rel)?;
        self.recht_noetig(Right::FsFolder)?;
        groesse_pruefen(bytes.len())?;
        self.dienste_noetig()?;
        schreiben(&self.ordner_pfad(rel), bytes)
    }

    pub(crate) fn ordner_groesse(&self, rel: &str) -> Result<u64> {
        pfad_pruefen(rel)?;
        self.recht_noetig(Right::FsFolder)?;
        self.dienste_noetig()?;
        groesse(&self.ordner_pfad(rel))
    }

    pub(crate) fn ordner_lesen_ab(&self, rel: &str, offset: u64, len: u32) -> Result<Vec<u8>> {
        pfad_pruefen(rel)?;
        self.recht_noetig(Right::FsFolder)?;
        groesse_pruefen(len as usize)?;
        self.dienste_noetig()?;
        lesen_ab(&self.ordner_pfad(rel), offset, len)
    }

    pub(crate) fn ordner_anhaengen(&mut self, rel: &str, bytes: &[u8]) -> Result<()> {
        self.schreibbar()?;
        datei_pfad(rel)?;
        self.recht_noetig(Right::FsFolder)?;
        groesse_pruefen(bytes.len())?;
        self.dienste_noetig()?;
        self.anhang(format!("folder/{rel}"), bytes)
    }

    pub(crate) fn ordner_abschliessen(&mut self, rel: &str) -> Result<()> {
        self.schreibbar()?;
        datei_pfad(rel)?;
        self.recht_noetig(Right::FsFolder)?;
        self.dienste_noetig()?;
        let bytes = self.anhang_nehmen(&format!("folder/{rel}"))?;
        schreiben(&self.ordner_pfad(rel), &bytes)
    }

    pub(crate) fn ordner_verwerfen(&mut self, rel: &str) {
        if datei_pfad(rel).is_ok() && self.recht_noetig(Right::FsFolder).is_ok() {
            self.anhang_verwerfen(&format!("folder/{rel}"));
        }
    }

    // files

    /// Die Datei zum Griff `h`, sonst ein Fehler.
    pub(crate) fn datei(&self, h: u64) -> Result<&Datei> {
        self.dateien.get(&h).ok_or_else(|| t("griff", &[]))
    }

    pub(crate) fn datei_lesen(&self, h: u64) -> Result<Vec<u8>> {
        let d = self.datei(h)?;
        self.dienste_noetig()?;
        groesse_pruefen(d.bytes.len())?;
        Ok(d.bytes.clone())
    }

    pub(crate) fn datei_lesen_ab(&self, h: u64, offset: u64, len: u32) -> Result<Vec<u8>> {
        let d = self.datei(h)?;
        groesse_pruefen(len as usize)?;
        self.dienste_noetig()?;
        Ok(ausschnitt(&d.bytes, offset, len))
    }

    pub(crate) fn datei_schreiben(&mut self, h: u64, bytes: &[u8]) -> Result<()> {
        self.schreibbar()?;
        self.datei(h)?;
        groesse_pruefen(bytes.len())?;
        self.dienste_noetig()?;
        if let Some(d) = self.dateien.get_mut(&h) {
            d.bytes = bytes.to_vec();
        }
        Ok(())
    }

    pub(crate) fn datei_anhaengen(&mut self, h: u64, bytes: &[u8]) -> Result<()> {
        self.schreibbar()?;
        self.datei(h)?;
        groesse_pruefen(bytes.len())?;
        self.dienste_noetig()?;
        self.anhang(griff_ziel(h), bytes)
    }

    pub(crate) fn datei_abschliessen(&mut self, h: u64) -> Result<()> {
        self.schreibbar()?;
        self.datei(h)?;
        self.dienste_noetig()?;
        let bytes = self.anhang_nehmen(&griff_ziel(h))?;
        if let Some(d) = self.dateien.get_mut(&h) {
            d.bytes = bytes;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pfade_wie_im_programm() {
        for gut in ["", "a", "a/b.txt", "ordner/x y.bin"] {
            assert!(pfad_pruefen(gut).is_ok(), "{gut}");
        }
        for schlecht in [
            "/a", "a//b", "..", "a/../b", "a\\b", "c:x", "nul.txt", "a.", "a ",
        ] {
            assert!(pfad_pruefen(schlecht).is_err(), "{schlecht}");
        }
    }

    #[test]
    fn ausschnitt_am_ende() {
        assert_eq!(ausschnitt(&[1, 2, 3], 1, 5), vec![2, 3]);
        assert!(ausschnitt(&[1, 2, 3], 9, 5).is_empty());
    }
}
