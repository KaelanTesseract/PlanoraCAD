//! Dateien und Ordner für Plug-ins (Plug-ins Etappe 2, Task 8).
//!
//! **Datei-Dialog.** `ui.choose-file` kommt als [`HostEvent::ChooseFile`] an; das Programm zeigt
//! seine eigene Dateiauswahl ([`crate::file_chooser`]) zum Öffnen oder Speichern, mit den Endungen
//! aus den Filtern und dem vorgeschlagenen Namen. Die gewählte Datei bekommt einen Griff (eine Zahl,
//! im ganzen Programmlauf nur einmal vergeben), den das Plug-in mit `files.read`/`files.write`
//! benutzt. Griffe gehören einer Instanz: Der Host prüft das, und das Programm vergisst sie, wenn
//! die Instanz endet (Neustart, Aus, Ausfall). Geschrieben wird nur in die gewählte Datei, atomar
//! (Zwischendatei, dann umbenennen); vor dem Ersetzen einer vorhandenen Datei fragt die Auswahl nach.
//!
//! **Ordner-Recht.** Die Nachfrage zu `fs-folder` enthält die Wahl des Ordners und den Haken „auch
//! schreiben“ ([`crate::plugin_prompts::show_ask_folder`]). „Erlauben“ speichert Ordner und Haken in
//! `config.plugins[id]`, „Nur diesmal“ hält sie nur für diese Instanz. Jeder Aufruf von `folder.*`
//! prüft neu ([`folder_target`]): Der Ordner wird einmal kanonisiert, der Pfad darunter Teil für
//! Teil ohne Folgen von Verweisen geprüft (ein symbolischer Link oder eine Junction unterhalb des
//! Ordners wird abgelehnt, auch wenn er innerhalb bliebe) und das Ziel danach noch einmal
//! kanonisiert und gegen den Ordner geprüft.
//!
//! [`HostEvent::ChooseFile`]: planora_plugin_host::HostEvent::ChooseFile

use crate::file_chooser::{ChooserMode, FileChooser};
use planora_i18n::tr;
use planora_plugin_host::runtime::{FileFilter, FileMode};
use planora_plugin_host::services::{MAX_BYTES, check_rel_path, check_size};
use std::collections::{BTreeMap, VecDeque};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

/// Höchstzahl der Griffe je Plug-in (wie im Host; die ältesten fallen zuerst).
pub const MAX_HANDLES: usize = 1024;
/// Mehr Einträge liest [`folder_list`] nicht (der Host lehnt schon 10 001 ab).
const MAX_LIST: usize = 10_001;

/// Eine Datei aus dem Datei-Dialog.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Chosen {
    handle: u64,
    path: PathBuf,
    mode: FileMode,
}

/// Der freigegebene Ordner eines Plug-ins.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FolderGrant {
    /// Der Ordner, wie ihn der Nutzer gewählt hat (absolut).
    pub root: PathBuf,
    /// Haken „auch schreiben“.
    pub write: bool,
    /// Mit „Erlauben“ gewählt (gehört in die Konfiguration); `false` bei „Nur diesmal“.
    pub saved: bool,
}

#[derive(Default)]
struct State {
    /// Letzter vergebener Griff (der erste ist 1).
    last: u64,
    /// Griffe je Plug-in in der Reihenfolge der Vergabe.
    handles: BTreeMap<String, VecDeque<Chosen>>,
    folders: BTreeMap<String, FolderGrant>,
}

/// Der gemeinsame Stand von Programm und Diensten (Griffe, Ordner).
#[derive(Clone, Default)]
pub struct FilesShared(Arc<Mutex<State>>);

impl FilesShared {
    fn lock(&self) -> MutexGuard<'_, State> {
        // Nur Listen und Pfade: nach einer Panik bleibt der Stand gültig.
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Vergibt einen neuen Griff für `path` (gewählt im Modus `mode`).
    pub fn register(&self, plugin: &str, path: PathBuf, mode: FileMode) -> u64 {
        let mut s = self.lock();
        s.last += 1;
        let handle = s.last;
        let list = s.handles.entry(plugin.to_string()).or_default();
        while list.len() >= MAX_HANDLES {
            list.pop_front();
        }
        list.push_back(Chosen { handle, path, mode });
        handle
    }

    /// Vergisst die Griffe und einen nur für diese Instanz gewählten Ordner (die Instanz ist
    /// fort).
    pub fn forget_instance(&self, plugin: &str) {
        let mut s = self.lock();
        s.handles.remove(plugin);
        if s.folders.get(plugin).is_some_and(|f| !f.saved) {
            s.folders.remove(plugin);
        }
    }

    fn chosen(&self, plugin: &str, handle: u64) -> Result<Chosen, String> {
        self.lock()
            .handles
            .get(plugin)
            .and_then(|l| l.iter().find(|c| c.handle == handle))
            .cloned()
            .ok_or_else(|| tr!("plugin-file-bad-handle"))
    }

    /// Der freigegebene Ordner von `plugin`.
    pub fn folder(&self, plugin: &str) -> Option<FolderGrant> {
        self.lock().folders.get(plugin).cloned()
    }

    /// Setzt den Ordner von `plugin`.
    pub fn set_folder(&self, plugin: &str, grant: FolderGrant) {
        self.lock().folders.insert(plugin.to_string(), grant);
    }

    /// Entfernt den Ordner von `plugin` (Zurücknehmen, Ablehnen, Entfernen).
    pub fn clear_folder(&self, plugin: &str) {
        self.lock().folders.remove(plugin);
    }

    /// Liest die Datei hinter einem Griff (über [`MAX_BYTES`]: Fehler, bevor sie geladen wird).
    pub fn read(&self, plugin: &str, handle: u64) -> Result<Vec<u8>, String> {
        let c = self.chosen(plugin, handle)?;
        read_capped(&c.path)
    }

    /// Schreibt die Datei hinter einem Griff atomar; nur für Griffe aus „Speichern“.
    pub fn write(&self, plugin: &str, handle: u64, bytes: &[u8]) -> Result<(), String> {
        let c = self.chosen(plugin, handle)?;
        if c.mode != FileMode::Save {
            return Err(tr!("plugin-file-read-only"));
        }
        check_size(bytes.len())?;
        write_atomic(&c.path, bytes)
    }

    fn grant(&self, plugin: &str) -> Result<FolderGrant, String> {
        self.folder(plugin).ok_or_else(|| tr!("plugin-folder-none"))
    }

    /// `folder.list`: Namen im Unterordner `rel`, sortiert; Ordner enden mit `/`, Verweise fehlen.
    pub fn folder_list(&self, plugin: &str, rel: &str) -> Result<Vec<String>, String> {
        let g = self.grant(plugin)?;
        folder_list(&folder_target(&g.root, rel, Use::List)?)
    }

    /// `folder.read`: eine Datei im Ordner.
    pub fn folder_read(&self, plugin: &str, rel: &str) -> Result<Vec<u8>, String> {
        let g = self.grant(plugin)?;
        read_capped(&folder_target(&g.root, rel, Use::Read)?)
    }

    /// `folder.write`: eine Datei im Ordner (nur mit „auch schreiben“), atomar.
    pub fn folder_write(&self, plugin: &str, rel: &str, bytes: &[u8]) -> Result<(), String> {
        let g = self.grant(plugin)?;
        if !g.write {
            return Err(tr!("plugin-folder-read-only"));
        }
        check_size(bytes.len())?;
        write_atomic(&folder_target(&g.root, rel, Use::Write)?, bytes)
    }
}

/// Fehler eines Dateizugriffs (ohne Pfad, der Text des Betriebssystems steht dahinter).
fn failed(e: &std::io::Error) -> String {
    tr!("plugin-file-failed", error = e.to_string())
}

/// Liest höchstens [`MAX_BYTES`]: eine größere Datei wird abgelehnt, bevor sie geladen wird (und
/// wächst sie währenddessen, nach dem Lesen von einem Byte zu viel).
pub fn read_capped(path: &Path) -> Result<Vec<u8>, String> {
    let file = fs::File::open(path).map_err(|e| failed(&e))?;
    let len = file.metadata().map_err(|e| failed(&e))?.len();
    check_size(usize::try_from(len).unwrap_or(usize::MAX))?;
    let mut bytes = Vec::with_capacity(len as usize);
    file.take(MAX_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| failed(&e))?;
    check_size(bytes.len())?;
    Ok(bytes)
}

/// Schreibt atomar (Zwischendatei neben dem Ziel, dann umbenennen).
fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    planora_project::fsutil::atomic_write_unique(path, bytes)
        .map_err(|e| tr!("plugin-file-failed", error = e.to_string()))
}

/// Wofür ein Pfad im Ordner geprüft wird.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Use {
    /// Ein vorhandener Ordner.
    List,
    /// Eine vorhandene Datei.
    Read,
    /// Eine Datei, die es noch nicht geben muss (ihr Ordner muss es geben).
    Write,
}

/// Ist der Eintrag ein Verweis (symbolischer Link; unter Windows jeder Analysepunkt, also auch
/// Junctions)? `meta` ist ohne Folgen gelesen (`symlink_metadata`).
fn is_link(meta: &fs::Metadata) -> bool {
    if meta.file_type().is_symlink() {
        return true;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
        if meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return true;
        }
    }
    false
}

/// Der echte Pfad zu `rel` (relativ, `/` getrennt, leer = der Ordner selbst) unter `root`, oder ein
/// Fehler: Der Ordner wird einmal kanonisiert (er selbst darf ein Verweis sein, der Nutzer hat ihn
/// gewählt); jeder Teil darunter wird ohne Folgen gelesen und darf kein Verweis sein; danach wird
/// das Ziel (beim Schreiben einer neuen Datei ihr Ordner) kanonisiert und muss unter dem Ordner
/// liegen.
pub fn folder_target(root: &Path, rel: &str, usage: Use) -> Result<PathBuf, String> {
    // Der Host hat den Pfad schon geprüft; doppelt hält besser.
    check_rel_path(rel)?;
    if usage == Use::Write && rel.is_empty() {
        return Err(tr!("plugin-folder-bad-path", path = rel));
    }
    let root = fs::canonicalize(root).map_err(|_| tr!("plugin-folder-missing"))?;
    if !root.is_dir() {
        return Err(tr!("plugin-folder-missing"));
    }
    let parts: Vec<&str> = if rel.is_empty() {
        Vec::new()
    } else {
        rel.split('/').collect()
    };
    let mut cur = root.clone();
    let mut exists = true;
    for (i, part) in parts.iter().enumerate() {
        cur.push(part);
        let last = i + 1 == parts.len();
        match fs::symlink_metadata(&cur) {
            Ok(m) if is_link(&m) => return Err(tr!("plugin-folder-link")),
            Ok(m) if !last && !m.is_dir() => {
                return Err(tr!("plugin-folder-not-dir", path = rel));
            }
            Ok(_) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                if last && usage == Use::Write {
                    exists = false;
                } else {
                    return Err(tr!("plugin-folder-not-found", path = rel));
                }
            }
            Err(e) => return Err(failed(&e)),
        }
    }
    // Gegenprobe nach dem Auflösen: das Ziel liegt unter dem Ordner.
    let real = if exists {
        fs::canonicalize(&cur).map_err(|e| failed(&e))?
    } else {
        let parent = cur.parent().unwrap_or(&root);
        let name = cur.file_name().unwrap_or_default();
        fs::canonicalize(parent).map_err(|e| failed(&e))?.join(name)
    };
    if !real.starts_with(&root) {
        return Err(tr!("plugin-folder-outside"));
    }
    match usage {
        Use::List if !real.is_dir() => Err(tr!("plugin-folder-not-dir", path = rel)),
        Use::Read if !real.is_file() => Err(tr!("plugin-folder-not-file", path = rel)),
        Use::Write if exists && !real.is_file() => Err(tr!("plugin-folder-not-file", path = rel)),
        _ => Ok(real),
    }
}

/// Die Namen im Ordner `dir`: sortiert, Ordner mit `/` am Ende; Verweise und Namen, die kein
/// gültiges Unicode sind, fehlen.
fn folder_list(dir: &Path) -> Result<Vec<String>, String> {
    let mut names = Vec::new();
    for entry in fs::read_dir(dir).map_err(|e| failed(&e))? {
        let entry = entry.map_err(|e| failed(&e))?;
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        let Ok(meta) = fs::symlink_metadata(entry.path()) else {
            continue;
        };
        if is_link(&meta) {
            continue;
        }
        names.push(if meta.is_dir() {
            format!("{name}/")
        } else {
            name
        });
        if names.len() >= MAX_LIST {
            break;
        }
    }
    names.sort();
    Ok(names)
}

/// Eine offene Dateiauswahl für ein Plug-in.
pub struct FileRequest {
    pub plugin: String,
    pub generation: u64,
    pub request: u64,
    pub mode: FileMode,
    pub chooser: FileChooser,
}

/// Die Endungen aus den Filtern eines Plug-ins: klein, ohne führenden Punkt und ohne `*`,
/// doppelte nur einmal; leer heißt alle Dateien.
pub fn extensions(filters: &[FileFilter]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for f in filters {
        for e in &f.extensions {
            let e = e.trim().trim_start_matches("*.").trim_start_matches('.');
            let e = e.to_lowercase();
            if e.is_empty() || e == "*" || e.contains(['/', '\\']) || out.contains(&e) {
                continue;
            }
            out.push(e);
        }
    }
    out
}

impl FileRequest {
    /// Die Auswahl zu einem `choose-file` (Startordner `dir`).
    pub fn new(
        plugin: String,
        generation: u64,
        request: u64,
        mode: FileMode,
        filters: &[FileFilter],
        suggested: &str,
        dir: PathBuf,
    ) -> FileRequest {
        let chooser_mode = match mode {
            FileMode::Open => ChooserMode::Open,
            FileMode::Save => ChooserMode::Save,
        };
        // Nur ein einfacher Name wird vorgeschlagen (kein Ordnerteil aus dem Plug-in).
        let suggested = Path::new(suggested)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("");
        FileRequest {
            plugin,
            generation,
            request,
            mode,
            chooser: FileChooser::for_plugin(chooser_mode, dir, extensions(filters), suggested),
        }
    }

    /// Titel des Fensters.
    pub fn title(&self, plugin_name: &str) -> String {
        match self.mode {
            FileMode::Open => tr!("plugin-file-open-title", plugin = plugin_name),
            FileMode::Save => tr!("plugin-file-save-title", plugin = plugin_name),
        }
    }
}
