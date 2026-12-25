//! Ablage der Plug-in-Abschnitte nach Prüfsumme (Format 24, Plug-ins Etappe 2): Jeder Inhalt
//! liegt genau einmal als `plugin-daten/<sha256-hex>.bin` im Dokumentordner; Versionen und
//! Autosave verweisen nur darauf.
//!
//! [`crate::decode_version`] greift nie auf Dateien zu: Es liefert für jeden Abschnitt einen
//! `SectionData::Damaged`-Platzhalter mit dem Verweis aus der Datei. [`load_into`] ersetzt ihn
//! durch die geprüften Bytes, wenn die Datei da ist, höchstens 64 MiB groß ist und die
//! Prüfsumme stimmt. Sonst bleibt der Platzhalter stehen und wird beim Speichern unverändert
//! wieder verwiesen (nichts geht durch das Öffnen verloren).
//!
//! Ist `plugin-daten` kein echtes Verzeichnis (Verweis, Junction), wird dort weder gelesen noch
//! geschrieben noch aufgeräumt.

use crate::error::{ProjectError, Result};
use crate::fsutil::{atomic_copy, atomic_write, tmp_stem};
use planora_feature::{
    MAX_SECTION_BYTES, MAX_SECTIONS_TOTAL_BYTES, PluginSection, SectionData, Snapshot,
};
use planora_i18n::tr;
use std::collections::BTreeSet;
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Unterordner des Dokuments mit den Abschnittsdateien.
pub const BLOB_DIR: &str = "plugin-daten";
/// Endung der Abschnittsdateien.
const BLOB_EXT: &str = ".bin";

/// Prüfsumme als 64 kleine Hexzeichen.
pub fn hash_hex(hash: &[u8; 32]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut s = String::with_capacity(64);
    for b in hash {
        s.push(DIGITS[(b >> 4) as usize] as char);
        s.push(DIGITS[(b & 0xf) as usize] as char);
    }
    s
}

/// Dateiname zu einer Prüfsumme: `<sha256-hex>.bin`.
pub fn file_name(hash: &[u8; 32]) -> String {
    format!("{}{BLOB_EXT}", hash_hex(hash))
}

/// Ist `name` ein Dateiname, wie ihn [`file_name`] bildet (64 kleine Hexzeichen plus `.bin`)?
/// Nur solche Namen werden je geöffnet oder gelöscht: kein Weg aus dem Ordner heraus.
pub fn is_blob_name(name: &str) -> bool {
    name.strip_suffix(BLOB_EXT)
        .is_some_and(|h| h.len() == 64 && h.bytes().all(|c| matches!(c, b'0'..=b'9' | b'a'..=b'f')))
}

/// Zustand des Ordners `dir/plugin-daten`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BlobDir {
    /// Gibt es nicht.
    Missing,
    /// Ein echtes Verzeichnis.
    Real,
    /// Etwas anderes (Datei, Verweis, Junction) oder nicht prüfbar.
    Foreign,
}

fn blob_dir_state(dir: &Path) -> BlobDir {
    match fs::symlink_metadata(dir.join(BLOB_DIR)) {
        // `is_dir` ist für Verweise und Junctions falsch (`symlink_metadata` folgt ihnen nicht).
        Ok(m) if m.is_dir() => BlobDir::Real,
        Ok(_) => BlobDir::Foreign,
        Err(e) if e.kind() == io::ErrorKind::NotFound => BlobDir::Missing,
        Err(_) => BlobDir::Foreign,
    }
}

/// Ordner `dir/plugin-daten` zum Schreiben: legt ihn an; ist er kein echtes Verzeichnis, ein
/// Fehler.
fn writable_blob_dir(dir: &Path) -> Result<PathBuf> {
    let blobs = dir.join(BLOB_DIR);
    match blob_dir_state(dir) {
        BlobDir::Real => {}
        BlobDir::Missing => {
            fs::create_dir_all(&blobs).map_err(|e| ProjectError::io(&blobs, &e))?;
            if blob_dir_state(dir) != BlobDir::Real {
                return Err(not_a_dir(&blobs));
            }
        }
        BlobDir::Foreign => return Err(not_a_dir(&blobs)),
    }
    Ok(blobs)
}

fn not_a_dir(blobs: &Path) -> ProjectError {
    ProjectError::Invalid(tr!(
        "proj-plugin-dir-not-real",
        path = blobs.display().to_string()
    ))
}

/// Ersetzt die Platzhalter in `s` durch die geprüften Bytes aus `dir/plugin-daten`. Liefert je
/// Abschnitt, der beschädigt bleibt, einen Hinweis (Text für die Anzeige).
pub fn load_into(dir: &Path, s: &mut Snapshot) -> Vec<String> {
    let mut hints = Vec::new();
    let real = blob_dir_state(dir) == BlobDir::Real;
    // Was schon geladen ist, zählt zur Gesamtgrenze.
    let mut total: u64 = s
        .plugin_sections
        .values()
        .filter_map(|x| match &x.data {
            SectionData::Loaded { bytes, .. } => Some(bytes.len() as u64),
            SectionData::Damaged { .. } => None,
        })
        .sum();
    for (id, sec) in s.plugin_sections.iter_mut() {
        let SectionData::Damaged {
            file,
            size,
            hash_hex: want,
        } = &sec.data
        else {
            continue;
        };
        let read = if real {
            read_blob(dir, file, *size, want, total)
        } else {
            Err(tr!("proj-plugin-blob-missing"))
        };
        match read {
            Ok(bytes) => {
                total = total.saturating_add(bytes.len() as u64);
                let hash = PluginSection::hash_of(&bytes);
                *sec = Arc::new(PluginSection {
                    schema: sec.schema,
                    data: SectionData::Loaded {
                        bytes: Arc::from(bytes),
                        hash,
                    },
                    read_only: false,
                });
            }
            Err(why) => hints.push(tr!(
                "proj-plugin-blob-damaged",
                id = id.as_str(),
                file = file.as_str(),
                msg = why
            )),
        }
    }
    hints
}

/// Liest eine Abschnittsdatei und prüft sie; der Fehler ist der Grund für den Hinweis.
fn read_blob(
    dir: &Path,
    file: &str,
    size: u64,
    want: &str,
    loaded: u64,
) -> std::result::Result<Vec<u8>, String> {
    if !is_blob_name(file) || file.strip_suffix(BLOB_EXT) != Some(want) {
        return Err(tr!("proj-plugin-blob-bad-name"));
    }
    if size > MAX_SECTION_BYTES {
        return Err(tr!("proj-plugin-blob-too-big"));
    }
    if loaded.saturating_add(size) > MAX_SECTIONS_TOTAL_BYTES {
        return Err(tr!("proj-plugin-blob-total"));
    }
    let path = dir.join(BLOB_DIR).join(file);
    // Länge zuerst über die Metadaten: eine zu große Datei wird gar nicht gelesen.
    let meta = match fs::symlink_metadata(&path) {
        Ok(m) => m,
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            return Err(tr!("proj-plugin-blob-missing"));
        }
        Err(e) => return Err(e.to_string()),
    };
    if meta.is_dir() {
        return Err(tr!("proj-plugin-blob-is-folder"));
    }
    if !meta.is_file() {
        return Err(tr!("proj-plugin-blob-missing"));
    }
    if meta.len() > MAX_SECTION_BYTES {
        return Err(tr!("proj-plugin-blob-too-big"));
    }
    if meta.len() != size {
        return Err(tr!("proj-plugin-blob-wrong-hash"));
    }
    let bytes = read_capped(&path, size).map_err(|e| e.to_string())?;
    if bytes.len() as u64 != size || hash_hex(&PluginSection::hash_of(&bytes)) != want {
        return Err(tr!("proj-plugin-blob-wrong-hash"));
    }
    Ok(bytes)
}

/// Liest höchstens `size + 1` Bytes (falls die Datei inzwischen wuchs).
fn read_capped(path: &Path, size: u64) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::with_capacity(size as usize);
    fs::File::open(path)?
        .take(size + 1)
        .read_to_end(&mut bytes)?;
    Ok(bytes)
}

/// Liegt unter `path` schon eine reguläre Datei (kein Verweis) mit genau `bytes`? Liest nur,
/// wenn die Länge stimmt.
fn holds(path: &Path, bytes: &[u8], hash: &[u8; 32]) -> bool {
    let Ok(m) = fs::symlink_metadata(path) else {
        return false;
    };
    if !m.is_file() || m.len() != bytes.len() as u64 {
        return false;
    }
    read_capped(path, m.len())
        .is_ok_and(|b| b.len() == bytes.len() && PluginSection::hash_of(&b) == *hash)
}

/// Wie [`write_for_checked`] ohne gemerkte Namen (jede vorhandene Datei wird geprüft).
pub fn write_for(dir: &Path, s: &Snapshot) -> Result<()> {
    write_for_checked(dir, s, &mut BTreeSet::new())
}

/// Schreibt für jeden geladenen Abschnitt von `s` die fehlende oder falsche Datei atomar nach
/// `dir/plugin-daten`. Eine vorhandene Datei wird gelesen und ihre Prüfsumme verglichen; nur bei
/// Abweichung (oder wenn dort ein Verweis steht) wird neu geschrieben. `checked` sind Namen, die
/// in dieser Sitzung schon geprüft oder geschrieben wurden: Für sie genügt, dass eine reguläre
/// Datei der richtigen Länge da ist (das Autosave bleibt billig). Beschädigte Abschnitte
/// schreiben nichts.
pub fn write_for_checked(dir: &Path, s: &Snapshot, checked: &mut BTreeSet<String>) -> Result<()> {
    let mut blobs: Option<PathBuf> = None;
    for sec in s.plugin_sections.values() {
        let SectionData::Loaded { bytes, hash } = &sec.data else {
            continue;
        };
        let blobs = match &blobs {
            Some(b) => b.clone(),
            None => blobs.insert(writable_blob_dir(dir)?).clone(),
        };
        let name = file_name(hash);
        let path = blobs.join(&name);
        let fine = if checked.contains(&name) {
            fs::symlink_metadata(&path).is_ok_and(|m| m.is_file() && m.len() == bytes.len() as u64)
        } else {
            holds(&path, bytes, hash)
        };
        if !fine {
            if let Ok(m) = fs::symlink_metadata(&path)
                && !m.is_file()
            {
                // Ein Verweis an dieser Stelle wird ersetzt, nicht durch ihn hindurch geschrieben;
                // ein leerer Ordner ebenso. Ein Ordner mit Inhalt bleibt: eigener Fehler (E2-017).
                if let Err(e) = fs::remove_file(&path).or_else(|_| fs::remove_dir(&path)) {
                    return Err(if m.is_dir() {
                        ProjectError::Invalid(tr!("proj-plugin-blob-folder-in-way", file = name))
                    } else {
                        ProjectError::io(&path, &e)
                    });
                }
            }
            atomic_write(&path, bytes)?;
        }
        checked.insert(name);
    }
    Ok(())
}

/// Kopiert für jeden beschädigten Abschnitt von `s` die Datei aus `source/plugin-daten` byte-
/// genau und ungeprüft nach `dir/plugin-daten` („Speichern unter“: nichts geht verloren). Fehlt
/// die Quelle, bleibt nur der Verweis. Kopiert werden nur Prüfsummennamen aus echten
/// Verzeichnissen und nur Dateien bis [`MAX_SECTION_BYTES`] (dieselbe Grenze wie beim Lesen):
/// eine größere bleibt zurück, mit einem Hinweis im Programmprotokoll (E2-016).
pub fn copy_damaged(source: &Path, dir: &Path, s: &Snapshot) -> Result<()> {
    if blob_dir_state(source) != BlobDir::Real {
        return Ok(());
    }
    let mut target: Option<PathBuf> = None;
    for sec in s.plugin_sections.values() {
        let SectionData::Damaged { file, .. } = &sec.data else {
            continue;
        };
        if !is_blob_name(file) {
            continue;
        }
        let from = source.join(BLOB_DIR).join(file);
        let Ok(meta) = fs::symlink_metadata(&from) else {
            continue;
        };
        if !meta.is_file() {
            continue;
        }
        if meta.len() > MAX_SECTION_BYTES {
            crate::protokoll::warn(|| tr!("proj-plugin-copy-too-big"));
            continue;
        }
        let target = match &target {
            Some(t) => t.clone(),
            None => target.insert(writable_blob_dir(dir)?).clone(),
        };
        let to = target.join(file);
        if fs::symlink_metadata(&to).is_ok() {
            continue;
        }
        atomic_copy(&from, &to)?;
    }
    Ok(())
}

/// Ergebnis des Aufräumens.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GcCount {
    /// Gelöschte Abschnittsdateien.
    pub removed: usize,
    /// Dateien, deren Löschen fehlschlug (das Aufräumen lief weiter).
    pub failed: usize,
}

/// Löscht in `dir/plugin-daten` jede Abschnittsdatei, deren Name nicht in `keep` steht, und
/// übrig gebliebene Zwischendateien. Andere Dateien bleiben unberührt; ein fehlgeschlagenes
/// Löschen wird gezählt, das Aufräumen läuft weiter. Ist `plugin-daten` kein echtes
/// Verzeichnis, wird nichts gelöscht (Fehler).
pub fn collect_garbage(dir: &Path, keep: &BTreeSet<String>) -> io::Result<GcCount> {
    match blob_dir_state(dir) {
        BlobDir::Missing => return Ok(GcCount::default()),
        BlobDir::Foreign => {
            return Err(io::Error::other(tr!(
                "proj-plugin-dir-not-real",
                path = dir.join(BLOB_DIR).display().to_string()
            )));
        }
        BlobDir::Real => {}
    }
    let mut count = GcCount::default();
    for e in fs::read_dir(dir.join(BLOB_DIR))? {
        let Ok(e) = e else {
            count.failed += 1;
            continue;
        };
        let name = e.file_name().to_string_lossy().into_owned();
        if is_blob_name(&name) && !keep.contains(&name) {
            match fs::remove_file(e.path()) {
                Ok(()) => count.removed += 1,
                Err(_) => count.failed += 1,
            }
        } else if tmp_stem(&name).is_some_and(|n| is_blob_name(n) && !keep.contains(n)) {
            let _ = fs::remove_file(e.path());
        }
    }
    Ok(count)
}

/// Liegt in `dir/plugin-daten` mindestens eine Abschnittsdatei oder Zwischendatei? Im Zweifel
/// (Ordner nicht lesbar) ja.
pub fn has_blobs(dir: &Path) -> bool {
    match fs::read_dir(dir.join(BLOB_DIR)) {
        Ok(rd) => rd.flatten().any(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            is_blob_name(tmp_stem(&name).unwrap_or(&name))
        }),
        Err(e) => e.kind() != io::ErrorKind::NotFound,
    }
}

/// Die Dateinamen, auf die der JSON-Text einer Versionsdatei verweist; liest nur die Verweise,
/// nicht die ganze Version. `None`, wenn der Text sich nicht so lesen lässt (oder neuer ist,
/// als dieses Programm versteht).
pub fn references(text: &str) -> Option<BTreeSet<String>> {
    Some(references_by_section(text)?.into_values().collect())
}

/// Wie [`references`], je Abschnitt: Kennung des Abschnitts → Dateiname.
pub fn references_by_section(text: &str) -> Option<std::collections::BTreeMap<String, String>> {
    #[derive(serde::Deserialize)]
    struct Ref {
        datei: String,
    }
    #[derive(serde::Deserialize)]
    struct Refs {
        format: u32,
        #[serde(default)]
        plugin_abschnitte: std::collections::BTreeMap<String, Ref>,
    }
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let r: Refs = serde_json::from_str(text).ok()?;
    if crate::convert::is_too_new(r.format) {
        return None;
    }
    Some(
        r.plugin_abschnitte
            .into_iter()
            .map(|(id, x)| (id, x.datei))
            .collect(),
    )
}
