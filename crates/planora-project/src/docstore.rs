//! Versionsspeicher eines Dokuments: `dokument.json` (Versionsbaum) und `versionen/NNNN.json`.

use crate::convert::{CONTAINER_FORMAT, decode_version, encode_version};
use crate::error::{ProjectError, Result};
use crate::fsutil::{DocLock, atomic_write, new_id, now_iso};
use crate::library::DOCUMENT_FILE;
use crate::plugin_blobs::{self, BLOB_DIR};
use crate::protokoll;
use planora_feature::Snapshot;
use planora_i18n::tr;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

pub const MAIN_BRANCH: &str = "Haupt";
pub const VERSIONS_DIR: &str = "versionen";
pub const AUTOSAVE_FILE: &str = ".autosave.json";
pub const MAX_BRANCH_CHARS: usize = 60;
pub const MAX_COMMENT_CHARS: usize = 500;
/// Mehr Versionen in einer `dokument.json` gelten als beschädigt.
const MAX_VERSIONS: usize = 100_000;
/// Größte `dokument.json`, die gelesen wird; [`MAX_VERSIONS`] Einträge mit langen Kommentaren haben
/// darin Platz.
const MAX_INDEX_BYTES: u64 = 256 << 20;
/// Größte Versionsdatei oder Autosicherung, die gelesen wird: mehr als alle erlaubten Netze, Bilder
/// und STEP-Texte eines Dokuments zusammen (als Text je ein Drittel länger).
const MAX_VERSION_BYTES: u64 = 4 << 30;
const PROGRAM: &str = env!("CARGO_PKG_VERSION");

#[derive(Clone, Debug, PartialEq)]
pub struct VersionInfo {
    pub number: u32,
    pub parent: Option<u32>,
    pub branch: String,
    pub time: String,
    pub comment: String,
    pub program: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DocumentInfo {
    pub id: String,
    pub versions: Vec<VersionInfo>,
    pub branches: BTreeMap<String, u32>,
    pub active_branch: String,
    /// Höchste Versionsnummer, die je vergeben wurde (auch für inzwischen gelöschte Versionen),
    /// damit Nummern nie wiederverwendet werden.
    pub max_number: u32,
}

impl DocumentInfo {
    /// Sucht eine Version. `versions` ist (nach `check`) aufsteigend nach Nummer sortiert.
    pub fn version(&self, n: u32) -> Option<&VersionInfo> {
        self.versions
            .binary_search_by_key(&n, |v| v.number)
            .ok()
            .map(|i| &self.versions[i])
    }

    pub fn tip(&self, branch: &str) -> Option<u32> {
        self.branches.get(branch).copied()
    }

    pub fn children(&self, n: u32) -> Vec<u32> {
        self.versions
            .iter()
            .filter(|v| v.parent == Some(n))
            .map(|v| v.number)
            .collect()
    }

    /// Zeitpunkt der jüngsten Version (ISO-Texte sind als Text vergleichbar).
    pub fn latest_time(&self) -> &str {
        self.versions
            .iter()
            .map(|v| v.time.as_str())
            .max()
            .unwrap_or("")
    }

    /// Prüft den Versionsbaum: Nummern aufsteigend und eindeutig, genau eine Wurzel, Eltern
    /// früher und vorhanden, jeder Zweig nicht leer mit seiner jüngsten Version als Spitze,
    /// aktiver Zweig vorhanden.
    pub fn check(&self) -> std::result::Result<(), String> {
        if self.versions.is_empty() {
            return Err(tr!("proj-tree-no-version"));
        }
        let mut seen = BTreeSet::new();
        let mut last = 0;
        // jüngste Version je Zweig, in einem Durchgang
        let mut newest: BTreeMap<&str, u32> = BTreeMap::new();
        for (i, v) in self.versions.iter().enumerate() {
            if v.number == 0 || v.number <= last {
                return Err(tr!("proj-tree-number-order", n = v.number.to_string()));
            }
            last = v.number;
            match v.parent {
                None if i != 0 => {
                    return Err(tr!("proj-tree-no-parent", n = v.number.to_string()));
                }
                Some(p) if p >= v.number || !seen.contains(&p) => {
                    return Err(tr!(
                        "proj-tree-bad-parent",
                        n = v.number.to_string(),
                        parent = p.to_string()
                    ));
                }
                _ => {}
            }
            seen.insert(v.number);
            if !branch_name_ok(&v.branch) {
                return Err(tr!("proj-tree-bad-branch-name", n = v.number.to_string()));
            }
            if !time_ok(&v.time) {
                return Err(tr!("proj-tree-bad-time", n = v.number.to_string()));
            }
            if v.comment.chars().count() > MAX_COMMENT_CHARS
                || v.comment.chars().any(|c| c.is_control() && c != '\n')
            {
                return Err(tr!("proj-tree-bad-comment", n = v.number.to_string()));
            }
            newest.insert(&v.branch, v.number);
        }
        if self.max_number < last {
            return Err(tr!("proj-tree-max-number"));
        }
        if newest.len() != self.branches.len() {
            return Err(tr!("proj-tree-branch-mismatch"));
        }
        for (name, tip) in &self.branches {
            if newest.get(name.as_str()) != Some(tip) {
                return Err(tr!("proj-tree-bad-tip", name = name.as_str()));
            }
        }
        if !self.branches.contains_key(&self.active_branch) {
            return Err(tr!("proj-tree-no-active"));
        }
        Ok(())
    }
}

/// Zweigname: getrimmt nicht leer, höchstens 60 Zeichen, keine Steuerzeichen.
/// Der Name des Zweigs `name` für die Oberfläche: Der Hauptzweig ([`MAIN_BRANCH`], in der Datei
/// immer „Haupt“) heißt in der Sprache der Oberfläche („Main“ auf Englisch, wie in Fusion), alle
/// anderen Zweige wie gespeichert.
pub fn branch_label(name: &str) -> String {
    if name == MAIN_BRANCH {
        tr!("branch-main")
    } else {
        name.to_string()
    }
}

/// Sähe ein neuer Zweig `name` aus wie der Hauptzweig (die Kennung oder ihr angezeigter Name,
/// ohne Rücksicht auf Groß- und Kleinschreibung)?
fn looks_like_main(name: &str) -> bool {
    let n = name.trim().to_lowercase();
    n == MAIN_BRANCH.to_lowercase() || n == branch_label(MAIN_BRANCH).to_lowercase()
}

pub fn branch_name_ok(n: &str) -> bool {
    !n.trim().is_empty()
        && n == n.trim()
        && n.chars().count() <= MAX_BRANCH_CHARS
        && !n.chars().any(char::is_control)
}

/// Zeitangabe in der festen Form „JJJJ-MM-TTThh:mm:ssZ“ (nur Ziffern und Trennzeichen), damit
/// Textvergleiche stimmen.
fn time_ok(t: &str) -> bool {
    let b = t.as_bytes();
    b.len() == 20
        && b.iter().enumerate().all(|(i, c)| match i {
            4 | 7 => *c == b'-',
            10 => *c == b'T',
            13 | 16 => *c == b':',
            19 => *c == b'Z',
            _ => c.is_ascii_digit(),
        })
}

/// Liest zuerst nur das Format, damit eine neuere Datei auch bei geänderter Struktur die
/// richtige Meldung (zu neu) bekommt.
///
/// Ein vorangestelltes UTF-8-Byte-Order-Mark wird übergangen; der Rückgabewert ist der Text
/// ohne dieses Zeichen.
fn check_head<'a>(text: &'a str, origin: &str) -> Result<&'a str> {
    #[derive(Deserialize)]
    struct Head {
        format: u32,
    }
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let head: Head =
        serde_json::from_str(text).map_err(|e| ProjectError::corrupt(origin, e.to_string()))?;
    if crate::convert::is_too_new(head.format) {
        return Err(ProjectError::TooNew {
            path: origin.into(),
            found: head.format,
        });
    }
    if head.format == 0 {
        return Err(ProjectError::corrupt(origin, tr!("proj-format-zero-info")));
    }
    Ok(text)
}

fn clean_comment(t: &str) -> Result<String> {
    let t: String = t
        .trim()
        .chars()
        .filter(|c| !c.is_control() || *c == '\n')
        .collect();
    if t.chars().count() > MAX_COMMENT_CHARS {
        return Err(ProjectError::Invalid(tr!(
            "proj-comment-too-long-sentence",
            max = MAX_COMMENT_CHARS.to_string()
        )));
    }
    Ok(t)
}

// ---- dokument.json ----------------------------------------------------------------------

#[derive(Serialize, Deserialize)]
struct DocFile {
    format: u32,
    programm: String,
    id: String,
    versionen: Vec<VersionDto>,
    zweige: BTreeMap<String, u32>,
    aktiver_zweig: String,
    /// Höchste je vergebene Versionsnummer (fehlt in älteren Dateien).
    #[serde(default)]
    hoechste_nummer: u32,
}

#[derive(Serialize, Deserialize)]
struct VersionDto {
    nummer: u32,
    eltern: Option<u32>,
    zweig: String,
    zeit: String,
    kommentar: String,
    programm: String,
}

fn to_file(i: &DocumentInfo) -> DocFile {
    DocFile {
        format: CONTAINER_FORMAT,
        programm: PROGRAM.into(),
        id: i.id.clone(),
        versionen: i
            .versions
            .iter()
            .map(|v| VersionDto {
                nummer: v.number,
                eltern: v.parent,
                zweig: v.branch.clone(),
                zeit: v.time.clone(),
                kommentar: v.comment.clone(),
                programm: v.program.clone(),
            })
            .collect(),
        zweige: i.branches.clone(),
        aktiver_zweig: i.active_branch.clone(),
        hoechste_nummer: i.max_number,
    }
}

fn from_file(f: DocFile, origin: &str) -> Result<DocumentInfo> {
    if f.versionen.len() > MAX_VERSIONS {
        return Err(ProjectError::corrupt(origin, tr!("proj-too-many-versions")));
    }
    let tree_max = f.versionen.iter().map(|v| v.nummer).max().unwrap_or(0);
    let info = DocumentInfo {
        id: f.id,
        versions: f
            .versionen
            .into_iter()
            .map(|v| VersionInfo {
                number: v.nummer,
                parent: v.eltern,
                branch: v.zweig,
                time: v.zeit,
                comment: v.kommentar,
                program: v.programm,
            })
            .collect(),
        branches: f.zweige,
        active_branch: f.aktiver_zweig,
        max_number: f.hoechste_nummer.max(tree_max),
    };
    info.check().map_err(|m| ProjectError::corrupt(origin, m))?;
    Ok(info)
}

fn version_file(n: u32) -> String {
    format!("{n:04}.json")
}

/// Wie die Sperre beim Öffnen behandelt wird.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LockMode {
    Acquire,
    TakeOver,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct OpenReport {
    /// Dateien in `versionen/`, die `dokument.json` nicht kennt (Reste eines abgebrochenen Speicherns).
    pub orphans: Vec<String>,
    /// Versionen, die `dokument.json` nennt, deren Datei aber fehlt.
    pub missing: Vec<u32>,
}

#[derive(Clone, Debug)]
pub struct Autosave {
    pub based_on: Option<u32>,
    pub time: String,
    pub snapshot: Snapshot,
    /// Hinweise zu beschädigten Plug-in-Abschnitten der Sicherung (leer, wenn alles da ist).
    pub plugin_notes: Vec<String>,
}

#[derive(Serialize, Deserialize)]
struct AutosaveFile {
    format: u32,
    basiert_auf: Option<u32>,
    zeit: String,
    /// Versionsdatei als Text (derselbe Inhalt wie `versionen/NNNN.json`).
    inhalt: String,
}

/// Liest eine Textdatei bis `max` Bytes; eine größere gar nicht erst.
fn read_text(path: &Path, max: u64) -> std::io::Result<String> {
    use std::io::{Error, ErrorKind, Read};
    let too_large = || {
        let text = tr!("proj-file-too-large", max = max >> 20);
        Error::new(ErrorKind::FileTooLarge, text)
    };
    let file = fs::File::open(path)?;
    let len = file.metadata()?.len();
    if len > max {
        return Err(too_large());
    }
    let mut text = String::with_capacity(usize::try_from(len).unwrap_or(0));
    // Die Datei kann beim Lesen noch wachsen.
    file.take(max + 1).read_to_string(&mut text)?;
    if text.len() as u64 > max {
        return Err(too_large());
    }
    Ok(text)
}

/// Liest Versionsbaum und Befund, ohne Sperre und ohne etwas zu ändern (für schreibgeschützte
/// Ansichten und Listen).
pub fn peek(dir: &Path) -> Result<(DocumentInfo, OpenReport)> {
    let doc = dir.join(DOCUMENT_FILE);
    let origin = doc.display().to_string();
    let text = read_text(&doc, MAX_INDEX_BYTES).map_err(|e| ProjectError::io(&doc, &e))?;
    let text = check_head(&text, &origin)?;
    let file: DocFile = serde_json::from_str(text)
        .map_err(|e| ProjectError::corrupt(origin.clone(), e.to_string()))?;
    let info = from_file(file, &origin)?;
    let mut report = OpenReport::default();
    let mut present = BTreeSet::new();
    if let Ok(rd) = fs::read_dir(dir.join(VERSIONS_DIR)) {
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if name.ends_with(".tmp") {
                continue;
            }
            match name
                .strip_suffix(".json")
                .and_then(|n| n.parse::<u32>().ok())
            {
                Some(n) if info.version(n).is_some() => {
                    present.insert(n);
                }
                _ => report.orphans.push(name),
            }
        }
    }
    report.orphans.sort();
    report.missing = info
        .versions
        .iter()
        .map(|v| v.number)
        .filter(|n| !present.contains(n))
        .collect();
    Ok((info, report))
}

/// Liest eine Version, ohne Sperre (ohne die Hinweise zu Plug-in-Daten, siehe
/// [`read_version_noted`]).
pub fn read_version(dir: &Path, n: u32) -> Result<Snapshot> {
    read_version_noted(dir, n).map(|(s, _)| s)
}

/// Wie [`read_version`]; dazu die Hinweise für den Nutzer: je beschädigtem Plug-in-Abschnitt
/// einer und einer für unbekannte Teile.
pub fn read_version_noted(dir: &Path, n: u32) -> Result<(Snapshot, Vec<String>)> {
    let (info, _) = peek(dir)?;
    if info.version(n).is_none() {
        return Err(ProjectError::NotFound(tr!(
            "proj-version-label",
            n = n.to_string()
        )));
    }
    let path = dir.join(VERSIONS_DIR).join(version_file(n));
    let text = read_text(&path, MAX_VERSION_BYTES).map_err(|e| ProjectError::io(&path, &e))?;
    decode_with_blobs(dir, &text, &path.display().to_string())
}

/// Liest eine Versionsdatei und lädt ihre Plug-in-Abschnitte aus `dir/plugin-daten`. Ein
/// fehlender oder falscher Abschnitt bleibt als beschädigt mit seinem Verweis stehen (das
/// Dokument öffnet trotzdem); dafür kommt je Abschnitt ein Hinweis zurück, ebenso einer für
/// Teile, die dieser Programmstand nicht kennt ([`crate::unknown_parts`]).
fn decode_with_blobs(dir: &Path, text: &str, origin: &str) -> Result<(Snapshot, Vec<String>)> {
    let mut s = decode_version(text, origin)?;
    let mut notes = plugin_blobs::load_into(dir, &mut s);
    let unknown = crate::unknown_parts::unknown_parts(text);
    if !unknown.is_empty() {
        notes.insert(0, tr!("proj-unknown-parts", list = unknown.join(", ")));
    }
    Ok((s, notes))
}

/// Muss nach dem Ersetzen der Autosicherung (Verweise `old` → `new`, je Abschnitt) aufgeräumt
/// werden? Nur wenn die neue eine Datei der alten nicht mehr braucht und sich dabei die Liste der
/// Abschnitte geändert hat (einer fiel weg oder kam hinzu), oder wenn die alten Verweise unbekannt
/// sind. Ändern sich nur die Bytes eines Abschnitts (neue Prüfsumme), bleibt seine alte Datei bis
/// zum nächsten Aufräumen liegen (Speichern einer Version verwirft die Autosicherung und räumt
/// auf; ebenso Löschen von Versionen und Zweigen): Das Aufräumen liest alle Versionsdateien und
/// wäre nach jeder Autosicherung zu teuer (E2-015).
fn autosave_needs_cleanup(
    old: Option<&BTreeMap<String, String>>,
    new: &BTreeMap<String, String>,
) -> bool {
    let Some(old) = old else {
        return true;
    };
    let kept: BTreeSet<&String> = new.values().collect();
    let dropped = old.values().any(|f| !kept.contains(f));
    dropped && !old.keys().eq(new.keys())
}

pub struct DocStore {
    dir: PathBuf,
    info: DocumentInfo,
    lock: DocLock,
    /// Namen der Abschnittsdateien, die diese Sitzung schon geprüft oder geschrieben hat.
    checked_blobs: Mutex<BTreeSet<String>>,
    /// Verweise der Autosicherung, die dieser Speicher zuletzt geschrieben hat, je Abschnitt
    /// (Kennung → Dateiname; `None`: noch nicht bekannt).
    autosave_refs: Mutex<Option<BTreeMap<String, String>>>,
}

/// Sperrt einen Mutex auch nach einem Panic in einem anderen Faden (die Daten sind nur ein
/// Zwischenspeicher).
fn locked<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl DocStore {
    /// Legt ein neues Dokument an. `dir` darf noch nicht existieren (Ordnername endet auf `.pcad`).
    /// Schlägt das Schreiben fehl, wird der angelegte Ordner wieder entfernt.
    pub fn create(dir: &Path, snapshot: &Snapshot, comment: &str) -> Result<DocStore> {
        Self::create_with(dir, snapshot, comment, None, |_| {})
    }

    /// Wie `create` („Speichern unter“): `source` ist der bisherige Dokumentordner. Die Dateien
    /// beschädigter Plug-in-Abschnitte, die dort liegen, werden byte-genau mitkopiert, damit
    /// nichts verloren geht.
    pub fn create_from(
        dir: &Path,
        snapshot: &Snapshot,
        comment: &str,
        source: Option<&Path>,
    ) -> Result<DocStore> {
        Self::create_with(dir, snapshot, comment, source, |_| {})
    }

    /// Wie `create`; `after_mkdir` läuft direkt nach dem Anlegen der Ordner (Prüfhaken für Tests).
    fn create_with(
        dir: &Path,
        snapshot: &Snapshot,
        comment: &str,
        source: Option<&Path>,
        after_mkdir: impl FnOnce(&Path),
    ) -> Result<DocStore> {
        if dir.exists() {
            return Err(ProjectError::Exists(dir.display().to_string()));
        }
        let comment = clean_comment(comment)?;
        let text = encode_version(snapshot)?;
        if let Some(parent) = dir.parent().filter(|p| !p.as_os_str().is_empty()) {
            fs::create_dir_all(parent).map_err(|e| ProjectError::io(parent, &e))?;
        }
        // create_dir (nicht create_dir_all): ein gleichzeitig angelegter Ordner ist ein Fehler
        fs::create_dir(dir).map_err(|e| {
            if e.kind() == std::io::ErrorKind::AlreadyExists {
                ProjectError::Exists(dir.display().to_string())
            } else {
                ProjectError::io(dir, &e)
            }
        })?;
        // ab hier gehört der Ordner uns: bei einem Fehler wieder entfernen
        let built = (|| {
            fs::create_dir(dir.join(VERSIONS_DIR))
                .map_err(|e| ProjectError::io(&dir.join(VERSIONS_DIR), &e))?;
            after_mkdir(dir);
            let lock = DocLock::acquire(dir)?;
            // die Plug-in-Daten vor der Versionsdatei, die auf sie verweist
            let mut checked = BTreeSet::new();
            plugin_blobs::write_for_checked(dir, snapshot, &mut checked)?;
            if let Some(source) = source {
                plugin_blobs::copy_damaged(source, dir, snapshot)?;
            }
            let info = DocumentInfo {
                id: new_id(),
                versions: vec![VersionInfo {
                    number: 1,
                    parent: None,
                    branch: MAIN_BRANCH.into(),
                    time: now_iso(),
                    comment,
                    program: PROGRAM.into(),
                }],
                branches: BTreeMap::from([(MAIN_BRANCH.to_string(), 1)]),
                active_branch: MAIN_BRANCH.into(),
                max_number: 1,
            };
            atomic_write(
                &dir.join(VERSIONS_DIR).join(version_file(1)),
                text.as_bytes(),
            )?;
            let store = DocStore {
                dir: dir.to_path_buf(),
                info,
                lock,
                checked_blobs: Mutex::new(checked),
                autosave_refs: Mutex::new(None),
            };
            store.persist(&store.info)?;
            Ok(store)
        })();
        if built.is_err() {
            // die Sperre ist hier schon freigegeben (Store und Sperre wurden verworfen)
            let _ = fs::remove_dir_all(dir);
        }
        built
    }

    pub fn open(dir: &Path, mode: LockMode) -> Result<(DocStore, OpenReport)> {
        let lock = match mode {
            LockMode::Acquire => DocLock::acquire(dir)?,
            LockMode::TakeOver => DocLock::take_over(dir)?,
        };
        let (info, report) = peek(dir)?;
        // Reste abgebrochener Schreibvorgänge entfernen (nur mit Sperre)
        for name in [DOCUMENT_FILE, AUTOSAVE_FILE] {
            let _ = fs::remove_file(dir.join(format!("{name}.tmp")));
        }
        for sub in [VERSIONS_DIR, BLOB_DIR] {
            if let Ok(rd) = fs::read_dir(dir.join(sub)) {
                for e in rd.flatten() {
                    if e.file_name().to_string_lossy().ends_with(".tmp") {
                        let _ = fs::remove_file(e.path());
                    }
                }
            }
        }
        Ok((
            DocStore {
                dir: dir.to_path_buf(),
                info,
                lock,
                checked_blobs: Mutex::new(BTreeSet::new()),
                autosave_refs: Mutex::new(None),
            },
            report,
        ))
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// Vor jedem Schreiben: Hat ein anderes Programm die Sperre übernommen, wird nichts
    /// geschrieben (sonst überschriebe dieser Speicher dessen Stand).
    fn ensure_lock(&self) -> Result<()> {
        if self.lock.still_held() {
            Ok(())
        } else {
            Err(ProjectError::LockLost)
        }
    }

    pub fn info(&self) -> &DocumentInfo {
        &self.info
    }

    fn persist(&self, info: &DocumentInfo) -> Result<()> {
        let text = serde_json::to_string_pretty(&to_file(info))
            .map_err(|e| ProjectError::Invalid(e.to_string()))?;
        atomic_write(&self.dir.join(DOCUMENT_FILE), text.as_bytes())
    }

    /// Liest eine Version (ohne die Hinweise zu Plug-in-Daten, siehe [`Self::load_version_noted`]).
    pub fn load_version(&self, n: u32) -> Result<Snapshot> {
        self.load_version_noted(n).map(|(s, _)| s)
    }

    /// Wie [`Self::load_version`]; dazu je beschädigtem Plug-in-Abschnitt ein Hinweis.
    pub fn load_version_noted(&self, n: u32) -> Result<(Snapshot, Vec<String>)> {
        if self.info.version(n).is_none() {
            return Err(ProjectError::NotFound(tr!(
                "proj-version-label",
                n = n.to_string()
            )));
        }
        let path = self.dir.join(VERSIONS_DIR).join(version_file(n));
        let text = read_text(&path, MAX_VERSION_BYTES).map_err(|e| ProjectError::io(&path, &e))?;
        decode_with_blobs(&self.dir, &text, &path.display().to_string())
    }

    /// Alle Abschnittsdateien, auf die eine Version des Baums oder die Autosicherung verweist.
    /// Eine fehlende Datei verweist auf nichts; `None`, wenn sich eine vorhandene nicht lesen
    /// lässt (dann lässt sich nichts als unbenutzt beweisen).
    fn blob_references(&self) -> Option<BTreeSet<String>> {
        let mut keep = BTreeSet::new();
        for v in &self.info.versions {
            let path = self.dir.join(VERSIONS_DIR).join(version_file(v.number));
            match read_text(&path, MAX_VERSION_BYTES) {
                Ok(text) => keep.extend(plugin_blobs::references(&text)?),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(_) => return None,
            }
        }
        keep.extend(self.autosave_file_refs()?.into_values());
        Some(keep)
    }

    /// Verweise der Autosicherung auf der Platte je Abschnitt (leer ohne Datei); `None`, wenn
    /// sie sich nicht lesen lässt.
    fn autosave_file_refs(&self) -> Option<BTreeMap<String, String>> {
        match read_text(&self.dir.join(AUTOSAVE_FILE), MAX_VERSION_BYTES) {
            Ok(text) => {
                let text = check_head(&text, "").ok()?;
                let f: AutosaveFile = serde_json::from_str(text).ok()?;
                plugin_blobs::references_by_section(&f.inhalt)
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Some(BTreeMap::new()),
            Err(_) => None,
        }
    }

    /// Räumt Abschnittsdateien weg, auf die nichts mehr verweist (nach dem Löschen einer
    /// Version, eines Zweigs oder der Autosicherung). Lässt sich ein Verweis nicht lesen, wird
    /// nichts gelöscht; ein Fehler beim Aufräumen lässt das Löschen selbst gelten.
    fn collect_blob_garbage(&self) {
        // Ohne Abschnittsdateien gibt es nichts zu tun: dann auch keine Versionen lesen.
        if !plugin_blobs::has_blobs(&self.dir) {
            return;
        }
        // Hinweise gehen ins Programmprotokoll (ohne Pfad und ohne rohen Fehlertext).
        let Some(keep) = self.blob_references() else {
            protokoll::warn(|| tr!("proj-plugin-gc-skipped"));
            return;
        };
        match plugin_blobs::collect_garbage(&self.dir, &keep) {
            Ok(c) if c.failed > 0 => {
                protokoll::warn(|| tr!("proj-plugin-gc-some-failed", n = c.failed.to_string()));
            }
            Ok(_) => {}
            Err(e) => {
                let kind = format!("{:?}", e.kind());
                protokoll::warn(|| tr!("proj-plugin-gc-failed", kind = kind.as_str()));
            }
        }
    }

    /// Spitze des Zweigs oder, wenn deren Datei fehlt, die nächste Vorfahrenversion mit Datei.
    /// Prüft nur, dass die Datei existiert, nicht, dass sie sich lesen lässt.
    pub fn latest_readable(&self, branch: &str) -> Option<u32> {
        let mut cur = self.info.tip(branch);
        while let Some(n) = cur {
            if self.dir.join(VERSIONS_DIR).join(version_file(n)).is_file() {
                return Some(n);
            }
            cur = self.info.version(n).and_then(|v| v.parent);
        }
        None
    }

    fn next_number(&self) -> Result<u32> {
        let mut max = self.info.max_number.max(
            self.info
                .versions
                .iter()
                .map(|v| v.number)
                .max()
                .unwrap_or(0),
        );
        if let Ok(rd) = fs::read_dir(self.dir.join(VERSIONS_DIR)) {
            for e in rd.flatten() {
                if let Some(n) = e
                    .file_name()
                    .to_string_lossy()
                    .strip_suffix(".json")
                    .and_then(|n| n.parse::<u32>().ok())
                {
                    max = max.max(n);
                }
            }
        }
        max.checked_add(1)
            .ok_or_else(|| ProjectError::Invalid(tr!("proj-version-numbers-exhausted")))
    }

    pub fn save(
        &mut self,
        based_on: Option<u32>,
        snapshot: &Snapshot,
        comment: &str,
        new_branch: Option<&str>,
    ) -> Result<u32> {
        self.ensure_lock()?;
        let comment = clean_comment(comment)?;
        let (parent, branch) = match based_on {
            None => {
                let b = self.info.active_branch.clone();
                let tip = self.info.tip(&b);
                match new_branch {
                    // Mit Zweigname und ohne Ausgangsversion: neuer Zweig ab der Spitze des
                    // aktiven Zweigs (der Name wird nie stillschweigend ignoriert).
                    Some(name) => {
                        if !branch_name_ok(name)
                            || self.info.branches.contains_key(name)
                            || looks_like_main(name)
                        {
                            return Err(ProjectError::InvalidName(tr!("proj-branch-name-invalid")));
                        }
                        (tip, name.to_string())
                    }
                    None => (tip, b),
                }
            }
            Some(n) => {
                let v = self.info.version(n).ok_or_else(|| {
                    ProjectError::NotFound(tr!("proj-version-label", n = n.to_string()))
                })?;
                match new_branch {
                    Some(name) => {
                        if !branch_name_ok(name)
                            || self.info.branches.contains_key(name)
                            || looks_like_main(name)
                        {
                            return Err(ProjectError::InvalidName(tr!("proj-branch-name-invalid")));
                        }
                        (Some(n), name.to_string())
                    }
                    None if self.info.tip(&v.branch) == Some(n) => (Some(n), v.branch.clone()),
                    None => return Err(ProjectError::NeedsBranch),
                }
            }
        };
        self.append(parent, branch, snapshot, comment)
    }

    pub fn restore(&mut self, version: u32, onto_branch: &str) -> Result<u32> {
        self.ensure_lock()?;
        let tip = self.info.tip(onto_branch).ok_or_else(|| {
            ProjectError::NotFound(tr!("proj-branch-label", name = branch_label(onto_branch)))
        })?;
        let snapshot = self.load_version(version)?;
        self.append(
            Some(tip),
            onto_branch.to_string(),
            &snapshot,
            tr!("proj-restored-from", n = version.to_string()),
        )
    }

    fn append(
        &mut self,
        parent: Option<u32>,
        branch: String,
        snapshot: &Snapshot,
        comment: String,
    ) -> Result<u32> {
        let text = encode_version(snapshot)?;
        let number = self.next_number()?;
        let mut info = self.info.clone();
        info.versions.push(VersionInfo {
            number,
            parent,
            branch: branch.clone(),
            time: now_iso(),
            comment,
            program: PROGRAM.into(),
        });
        info.branches.insert(branch.clone(), number);
        info.active_branch = branch;
        info.max_number = info.max_number.max(number);
        info.check().map_err(ProjectError::Invalid)?;
        // erst die Plug-in-Daten, dann die Versionsdatei, dann der Versionsbaum: bricht es
        // dazwischen ab, bleibt der alte Stand gültig; verwaiste Dateien räumt das nächste
        // Löschen weg
        plugin_blobs::write_for_checked(&self.dir, snapshot, &mut locked(&self.checked_blobs))?;
        atomic_write(
            &self.dir.join(VERSIONS_DIR).join(version_file(number)),
            text.as_bytes(),
        )?;
        self.persist(&info)?;
        self.info = info;
        Ok(number)
    }

    pub fn set_comment(&mut self, n: u32, text: &str) -> Result<()> {
        self.ensure_lock()?;
        let text = clean_comment(text)?;
        let mut info = self.info.clone();
        let v = info
            .versions
            .iter_mut()
            .find(|v| v.number == n)
            .ok_or_else(|| ProjectError::NotFound(tr!("proj-version-label", n = n.to_string())))?;
        v.comment = text;
        self.persist(&info)?;
        self.info = info;
        Ok(())
    }

    pub fn set_active_branch(&mut self, name: &str) -> Result<()> {
        self.ensure_lock()?;
        if !self.info.branches.contains_key(name) {
            return Err(ProjectError::NotFound(tr!(
                "proj-branch-label",
                name = branch_label(name)
            )));
        }
        let mut info = self.info.clone();
        info.active_branch = name.to_string();
        self.persist(&info)?;
        self.info = info;
        Ok(())
    }

    pub fn delete_version(&mut self, n: u32) -> Result<()> {
        self.ensure_lock()?;
        let v = self
            .info
            .version(n)
            .ok_or_else(|| ProjectError::NotFound(tr!("proj-version-label", n = n.to_string())))?
            .clone();
        if self.info.versions.len() == 1 {
            return Err(ProjectError::Invalid(tr!("proj-delete-only-version")));
        }
        if !self.info.children(n).is_empty() {
            return Err(ProjectError::Invalid(tr!("proj-delete-has-children")));
        }
        if self.info.tip(&v.branch) != Some(n) {
            return Err(ProjectError::Invalid(tr!("proj-delete-not-newest")));
        }
        let mut info = self.info.clone();
        info.versions.retain(|x| x.number != n);
        match info
            .versions
            .iter()
            .filter(|x| x.branch == v.branch)
            .map(|x| x.number)
            .max()
        {
            Some(tip) => {
                info.branches.insert(v.branch.clone(), tip);
            }
            None => {
                info.branches.remove(&v.branch);
                if info.active_branch == v.branch {
                    let parent_branch = v
                        .parent
                        .and_then(|p| info.version(p))
                        .map(|p| p.branch.clone());
                    info.active_branch = parent_branch.unwrap_or_else(|| {
                        info.branches.keys().next().cloned().unwrap_or_default()
                    });
                }
            }
        }
        info.check().map_err(ProjectError::Invalid)?;
        self.persist(&info)?;
        self.info = info;
        let _ = fs::remove_file(self.dir.join(VERSIONS_DIR).join(version_file(n)));
        self.collect_blob_garbage();
        Ok(())
    }

    pub fn delete_branch(&mut self, name: &str) -> Result<()> {
        self.ensure_lock()?;
        if !self.info.branches.contains_key(name) {
            return Err(ProjectError::NotFound(tr!(
                "proj-branch-label",
                name = branch_label(name)
            )));
        }
        if self.info.active_branch == name {
            return Err(ProjectError::Invalid(tr!("proj-delete-active-branch")));
        }
        let own: BTreeSet<u32> = self
            .info
            .versions
            .iter()
            .filter(|v| v.branch == name)
            .map(|v| v.number)
            .collect();
        if own
            .iter()
            .any(|n| self.info.children(*n).iter().any(|c| !own.contains(c)))
        {
            return Err(ProjectError::Invalid(tr!(
                "proj-delete-branch-has-children"
            )));
        }
        let mut info = self.info.clone();
        info.versions.retain(|v| !own.contains(&v.number));
        info.branches.remove(name);
        info.check().map_err(ProjectError::Invalid)?;
        self.persist(&info)?;
        self.info = info;
        for n in own {
            let _ = fs::remove_file(self.dir.join(VERSIONS_DIR).join(version_file(n)));
        }
        self.collect_blob_garbage();
        Ok(())
    }

    pub fn write_autosave(&self, based_on: Option<u32>, snapshot: &Snapshot) -> Result<()> {
        self.ensure_lock()?;
        let file = AutosaveFile {
            format: CONTAINER_FORMAT,
            basiert_auf: based_on,
            zeit: now_iso(),
            inhalt: encode_version(snapshot)?,
        };
        plugin_blobs::write_for_checked(&self.dir, snapshot, &mut locked(&self.checked_blobs))?;
        let text =
            serde_json::to_string(&file).map_err(|e| ProjectError::Invalid(e.to_string()))?;
        // Verweise der ersetzten Autosicherung (einmal von der Platte, danach gemerkt)
        let old = locked(&self.autosave_refs)
            .clone()
            .or_else(|| self.autosave_file_refs());
        atomic_write(&self.dir.join(AUTOSAVE_FILE), text.as_bytes())?;
        let new = plugin_blobs::references_by_section(&file.inhalt).unwrap_or_default();
        let stale = autosave_needs_cleanup(old.as_ref(), &new);
        *locked(&self.autosave_refs) = Some(new);
        if stale {
            self.collect_blob_garbage();
        }
        Ok(())
    }

    pub fn read_autosave(&self) -> Result<Option<Autosave>> {
        let path = self.dir.join(AUTOSAVE_FILE);
        if !path.is_file() {
            return Ok(None);
        }
        let origin = path.display().to_string();
        let text = read_text(&path, MAX_VERSION_BYTES).map_err(|e| ProjectError::io(&path, &e))?;
        let text = check_head(&text, &origin)?;
        let f: AutosaveFile = serde_json::from_str(text)
            .map_err(|e| ProjectError::corrupt(origin.clone(), e.to_string()))?;
        if let Some(n) = f.basiert_auf
            && self.info.version(n).is_none()
        {
            return Err(ProjectError::corrupt(
                origin,
                tr!("proj-autosave-unknown-version", n = n.to_string()),
            ));
        }
        let (snapshot, plugin_notes) = decode_with_blobs(&self.dir, &f.inhalt, &origin)?;
        Ok(Some(Autosave {
            based_on: f.basiert_auf,
            time: f.zeit,
            snapshot,
            plugin_notes,
        }))
    }

    /// Löscht die Autosicherung; ohne Sperre nichts (sie gehört dann dem anderen Programm).
    pub fn discard_autosave(&self) {
        if self.ensure_lock().is_err() {
            return;
        }
        let _ = fs::remove_file(self.dir.join(AUTOSAVE_FILE));
        *locked(&self.autosave_refs) = Some(BTreeMap::new());
        self.collect_blob_garbage();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Eine unsinnig große Datei wird nicht erst in den Speicher gelesen; die Meldung sagt, woran
    /// es liegt.
    #[test]
    fn an_oversized_document_file_is_refused_before_reading() {
        let dir = std::env::temp_dir().join(format!("planora-big-{}.pcad", new_id()));
        fs::create_dir_all(&dir).unwrap();
        let file = fs::File::create(dir.join(DOCUMENT_FILE)).unwrap();
        file.set_len(300 * 1024 * 1024).unwrap();
        drop(file);
        let e = peek(&dir).unwrap_err();
        fs::remove_dir_all(&dir).unwrap();
        assert!(matches!(e, ProjectError::Io { .. }), "{e:?}");
        let e = e.to_string();
        assert!(e.contains(&tr!("proj-file-too-large", max = 256)), "{e}");
    }

    #[test]
    fn failed_create_removes_the_folder_it_made() {
        let dir = std::env::temp_dir().join(format!("planora-create-{}.pcad", new_id()));
        let snap = planora_feature::Document::new().snapshot();
        let r = DocStore::create_with(&dir, &snap, "", None, |d| {
            // Die Versionsdatei lässt sich nicht schreiben, wenn dort ein Ordner steht.
            fs::create_dir_all(d.join(VERSIONS_DIR).join(version_file(1))).unwrap();
        });
        assert!(r.is_err());
        assert!(!dir.exists(), "der halb gebaute Ordner wurde entfernt");
    }
}
