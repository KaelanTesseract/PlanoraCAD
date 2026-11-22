//! Ablage der Plug-in-Abschnitte nach Prüfsumme (Format 24, Plug-ins Etappe 2): Jeder Inhalt
//! liegt genau einmal als `plugin-daten/<sha256-hex>.bin` im Dokumentordner; Versionen und
//! Autosave verweisen nur darauf.
//!
//! [`crate::decode_version`] greift nie auf Dateien zu: Es liefert für jeden Abschnitt einen
//! `SectionData::Damaged`-Platzhalter mit dem Verweis aus der Datei. [`load_into`] ersetzt ihn
//! durch die geprüften Bytes, wenn die Datei da ist, höchstens 64 MiB groß ist und die
//! Prüfsumme stimmt. Sonst bleibt der Platzhalter stehen und wird beim Speichern unverändert
//! wieder verwiesen (nichts geht durch das Öffnen verloren).

use crate::error::Result;
use crate::fsutil::atomic_write;
use planora_feature::{
    MAX_SECTION_BYTES, MAX_SECTIONS_TOTAL_BYTES, PluginSection, SectionData, Snapshot,
};
use planora_i18n::tr;
use std::collections::BTreeSet;
use std::fs;
use std::io::{self, Read};
use std::path::Path;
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

/// Ersetzt die Platzhalter in `s` durch die geprüften Bytes aus `dir/plugin-daten`. Liefert je
/// Abschnitt, der beschädigt bleibt, einen Hinweis (Text für die Anzeige).
pub fn load_into(dir: &Path, s: &mut Snapshot) -> Vec<String> {
    let mut hints = Vec::new();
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
        match read_blob(dir, file, *size, want, total) {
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
    if !meta.is_file() {
        return Err(tr!("proj-plugin-blob-missing"));
    }
    if meta.len() > MAX_SECTION_BYTES {
        return Err(tr!("proj-plugin-blob-too-big"));
    }
    if meta.len() != size {
        return Err(tr!("proj-plugin-blob-wrong-hash"));
    }
    let mut bytes = Vec::with_capacity(size as usize);
    // Höchstens die erwartete Länge plus ein Byte lesen, falls die Datei inzwischen wuchs.
    fs::File::open(&path)
        .and_then(|f| f.take(size + 1).read_to_end(&mut bytes))
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 != size || hash_hex(&PluginSection::hash_of(&bytes)) != want {
        return Err(tr!("proj-plugin-blob-wrong-hash"));
    }
    Ok(bytes)
}

/// Schreibt für jeden geladenen Abschnitt von `s` die fehlende Datei atomar nach
/// `dir/plugin-daten`. Eine vorhandene Datei mit der richtigen Länge wird nicht neu geschrieben
/// (ihr Name ist die Prüfsumme). Beschädigte Abschnitte schreiben nichts.
pub fn write_for(dir: &Path, s: &Snapshot) -> Result<()> {
    let blobs = dir.join(BLOB_DIR);
    let mut made = false;
    for sec in s.plugin_sections.values() {
        let SectionData::Loaded { bytes, hash } = &sec.data else {
            continue;
        };
        let path = blobs.join(file_name(hash));
        if fs::metadata(&path).is_ok_and(|m| m.is_file() && m.len() == bytes.len() as u64) {
            continue;
        }
        if !made {
            fs::create_dir_all(&blobs).map_err(|e| crate::ProjectError::io(&blobs, &e))?;
            made = true;
        }
        atomic_write(&path, bytes)?;
    }
    Ok(())
}

/// Liegt in `dir/plugin-daten` mindestens eine Abschnittsdatei oder Zwischendatei? Im Zweifel
/// (Ordner nicht lesbar) ja.
pub fn has_blobs(dir: &Path) -> bool {
    match fs::read_dir(dir.join(BLOB_DIR)) {
        Ok(rd) => rd.flatten().any(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            is_blob_name(name.strip_suffix(".tmp").unwrap_or(&name))
        }),
        Err(e) => e.kind() != io::ErrorKind::NotFound,
    }
}

/// Löscht in `dir/plugin-daten` jede Abschnittsdatei, deren Name nicht in `keep` steht, und
/// übrig gebliebene Zwischendateien. Andere Dateien bleiben unberührt. Liefert die Zahl der
/// gelöschten Abschnittsdateien.
pub fn collect_garbage(dir: &Path, keep: &BTreeSet<String>) -> io::Result<usize> {
    let rd = match fs::read_dir(dir.join(BLOB_DIR)) {
        Ok(rd) => rd,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(0),
        Err(e) => return Err(e),
    };
    let mut removed = 0;
    for e in rd {
        let e = e?;
        let name = e.file_name().to_string_lossy().into_owned();
        if is_blob_name(&name) && !keep.contains(&name) {
            fs::remove_file(e.path())?;
            removed += 1;
        } else if name
            .strip_suffix(".tmp")
            .is_some_and(|n| is_blob_name(n) && !keep.contains(n))
        {
            let _ = fs::remove_file(e.path());
        }
    }
    Ok(removed)
}

/// Die Dateinamen, auf die der JSON-Text einer Versionsdatei verweist; liest nur die Verweise,
/// nicht die ganze Version. `None`, wenn der Text sich nicht so lesen lässt (oder neuer ist,
/// als dieses Programm versteht).
pub fn references(text: &str) -> Option<BTreeSet<String>> {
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
    if r.format > crate::FORMAT_VERSION {
        return None;
    }
    Some(r.plugin_abschnitte.into_values().map(|x| x.datei).collect())
}
