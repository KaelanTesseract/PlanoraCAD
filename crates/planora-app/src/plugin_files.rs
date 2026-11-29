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
//! **In Stücken (Vertrag 0.5).** `size`/`read-at` lesen große Dateien in Ausschnitten;
//! `append` schreibt in `<Ziel>.planora-part` neben dem Ziel, `finish` ersetzt das Ziel atomar
//! ([`planora_plugin_host::stuecke`]). Die offenen Zwischendateien gehören der Instanz: endet sie,
//! löscht [`FilesShared::forget_instance`] sie, und das Ziel bleibt, wie es war.
//!
//! [`HostEvent::ChooseFile`]: planora_plugin_host::HostEvent::ChooseFile

use crate::file_chooser::{ChooserMode, FileChooser};
use planora_i18n::tr;
use planora_plugin_host::JobFiles;
use planora_plugin_host::runtime::{FileFilter, FileMode};
use planora_plugin_host::services::{MAX_BYTES, check_rel_path, check_size};
use planora_plugin_host::stuecke::{self, Anhaenge};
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
    /// Freigegebene Ordner je Zustandsschlüssel (`<id>` oder `dev/<id>`, Ruling 25): die
    /// Dev-Kopie hat eigene Rechte-Entscheidungen und erbt den Ordner des installierten nicht.
    folders: BTreeMap<String, FolderGrant>,
    /// Kennung → Zustandsschlüssel der laufenden Entwicklungs-Plug-ins (fehlt: `<id>` selbst).
    /// Die Dienste kennen nur die Kennung; hierüber finden sie den Ordner des richtigen Stands.
    dev_keys: BTreeMap<String, String>,
    /// Offene Zwischendateien aus `append` je Plug-in. Während eines Aufrufs ist der Eintrag
    /// herausgenommen (die Dateiarbeit läuft ohne Sperre, siehe [`FilesShared::anhaenge`]).
    anhaenge: BTreeMap<String, Anhaenge>,
    /// Die Generation der Instanz, der die offenen Anhänge gehören (aus `chunk_instance`).
    generationen: BTreeMap<String, u64>,
    /// Zählt je Plug-in, wie oft seine Anhänge verworfen wurden: ein während eines Aufrufs
    /// herausgenommener Eintrag kommt danach nur zurück, wenn sich der Zähler nicht geändert hat.
    epochen: BTreeMap<String, u64>,
}

impl State {
    /// Vergisst die Griffe und einen nur für diese Instanz gewählten Ordner.
    /// „Nur diesmal“ galt der Instanz der Kennung, ob installiert oder Dev: beide Schlüssel.
    fn forget_handles(&mut self, plugin: &str) {
        self.handles.remove(plugin);
        for key in [plugin.to_string(), format!("dev/{plugin}")] {
            if self.folders.get(&key).is_some_and(|f| !f.saved) {
                self.folders.remove(&key);
            }
        }
    }

    /// Der Zustandsschlüssel der laufenden Instanz von `plugin`.
    fn key(&self, plugin: &str) -> String {
        self.dev_keys
            .get(plugin)
            .cloned()
            .unwrap_or_else(|| plugin.to_string())
    }

    /// Nimmt die offenen Anhänge von `plugin` heraus (zum Verwerfen außerhalb der Sperre).
    fn take_anhaenge(&mut self, plugin: &str) -> Option<Anhaenge> {
        *self.epochen.entry(plugin.to_string()).or_default() += 1;
        self.generationen.remove(plugin);
        self.anhaenge.remove(plugin)
    }
}

/// Der gemeinsame Stand von Programm und Diensten (Griffe, Ordner).
#[derive(Clone, Default)]
pub struct FilesShared(Arc<Mutex<State>>);

/// Hintergrund-Aufgaben (Vertrag 0.5) lesen die Griffe ihres Plug-ins aus ihren eigenen Fäden:
/// dieselben Prüfungen wie `files.read`/`size`/`read-at`, nur lesend. Der Stand ist kurz gesperrt,
/// gelesen wird ohne Sperre.
impl JobFiles for FilesShared {
    fn size(&self, plugin: &str, h: u64) -> Result<u64, String> {
        FilesShared::size(self, plugin, h)
    }

    fn read_at(&self, plugin: &str, h: u64, offset: u64, len: u32) -> Result<Vec<u8>, String> {
        FilesShared::read_at(self, plugin, h, offset, len)
    }

    fn read(&self, plugin: &str, h: u64) -> Result<Vec<u8>, String> {
        FilesShared::read(self, plugin, h)
    }
}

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

    /// Vergisst die Griffe und einen nur für diese Instanz gewählten Ordner und löscht ihre offenen
    /// Zwischendateien aus `append` (die Instanz ist fort; die Ziele bleiben unverändert).
    pub fn forget_instance(&self, plugin: &str) {
        let verworfen = {
            let mut s = self.lock();
            s.forget_handles(plugin);
            s.take_anhaenge(plugin)
        };
        // Löschen außerhalb der Sperre.
        if let Some(mut a) = verworfen {
            a.abort_all();
        }
    }

    /// Wie [`Self::forget_instance`], wenn das erste Ereignis der Instanz `generation` ankommt
    /// (es kann später kommen als ihre ersten Aufrufe): Anhänge verwirft es nur, wenn sie einer
    /// älteren Generation gehören – die der laufenden Instanz bleiben.
    pub fn forget_older(&self, plugin: &str, generation: u64) {
        let verworfen = {
            let mut s = self.lock();
            s.forget_handles(plugin);
            let alt = s.generationen.get(plugin).is_some_and(|g| *g < generation);
            if alt { s.take_anhaenge(plugin) } else { None }
        };
        if let Some(mut a) = verworfen {
            a.abort_all();
        }
    }

    /// Vor jedem `append`/`finish`/`abort`: die rufende Instanz hat die Generation `generation`.
    /// Gehören die offenen Anhänge einer älteren, werden sie verworfen.
    pub fn chunk_instance(&self, plugin: &str, generation: u64) {
        let verworfen = {
            let mut s = self.lock();
            match s.generationen.get(plugin).copied() {
                Some(g) if g >= generation => None,
                Some(_) => {
                    let a = s.take_anhaenge(plugin);
                    s.generationen.insert(plugin.to_string(), generation);
                    a
                }
                None => {
                    s.generationen.insert(plugin.to_string(), generation);
                    None
                }
            }
        };
        if let Some(mut a) = verworfen {
            a.abort_all();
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

    /// Der freigegebene Ordner zum Zustandsschlüssel `key` (`<id>` oder `dev/<id>`).
    pub fn folder(&self, key: &str) -> Option<FolderGrant> {
        self.lock().folders.get(key).cloned()
    }

    /// Setzt den Ordner zum Zustandsschlüssel `key`.
    pub fn set_folder(&self, key: &str, grant: FolderGrant) {
        self.lock().folders.insert(key.to_string(), grant);
    }

    /// Entfernt den Ordner zum Zustandsschlüssel `key` (Zurücknehmen, Ablehnen, Entfernen); der
    /// des anderen Stands derselben Kennung bleibt.
    pub fn clear_folder(&self, key: &str) {
        self.lock().folders.remove(key);
    }

    /// Setzt die Zustandsschlüssel der laufenden Entwicklungs-Plug-ins (Kennung → `dev/<id>`);
    /// die Programmseite ruft das nach jedem Neusuchen.
    pub fn set_dev_keys(&self, keys: BTreeMap<String, String>) {
        self.lock().dev_keys = keys;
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

    /// `files.size`.
    pub fn size(&self, plugin: &str, handle: u64) -> Result<u64, String> {
        stuecke::size(&self.chosen(plugin, handle)?.path)
    }

    /// `files.read-at`: ein Ausschnitt (am Ende kürzer, dahinter leer).
    pub fn read_at(
        &self,
        plugin: &str,
        handle: u64,
        offset: u64,
        len: u32,
    ) -> Result<Vec<u8>, String> {
        stuecke::read_at(&self.chosen(plugin, handle)?.path, offset, len)
    }

    /// Der Pfad hinter einem Griff aus „Speichern“ (sonst ein Fehler).
    fn save_path(&self, plugin: &str, handle: u64) -> Result<PathBuf, String> {
        let c = self.chosen(plugin, handle)?;
        if c.mode != FileMode::Save {
            return Err(tr!("plugin-file-read-only"));
        }
        Ok(c.path)
    }

    /// Ein Aufruf auf die offenen Anhänge von `plugin`. Die Dateiarbeit (bis 64 MiB schreiben,
    /// `sync_all`, umbenennen) läuft ohne die Sperre: der Eintrag wird herausgenommen und danach
    /// zurückgelegt – außer er wurde inzwischen verworfen (dann wird auch er verworfen).
    fn anhaenge<T>(&self, plugin: &str, f: impl FnOnce(&mut Anhaenge) -> T) -> T {
        let (mut a, epoche) = {
            let mut s = self.lock();
            let a = s.anhaenge.remove(plugin).unwrap_or_default();
            (a, s.epochen.get(plugin).copied().unwrap_or(0))
        };
        let r = f(&mut a);
        let uebrig = {
            let mut s = self.lock();
            if s.epochen.get(plugin).copied().unwrap_or(0) == epoche
                && !s.anhaenge.contains_key(plugin)
            {
                s.anhaenge.insert(plugin.to_string(), a);
                None
            } else {
                Some(a)
            }
        };
        // Verworfen während des Aufrufs: `Drop` löscht die Zwischendateien (außerhalb der Sperre).
        drop(uebrig);
        r
    }

    /// `files.append`: an die Zwischendatei neben der gewählten Datei (nur „Speichern“).
    pub fn append(&self, plugin: &str, handle: u64, bytes: &[u8]) -> Result<(), String> {
        let ziel = self.save_path(plugin, handle)?;
        self.anhaenge(plugin, |a| a.append(&ziel, bytes))
    }

    /// `files.finish`: ersetzt die gewählte Datei atomar.
    pub fn finish(&self, plugin: &str, handle: u64) -> Result<(), String> {
        let ziel = self.save_path(plugin, handle)?;
        self.anhaenge(plugin, |a| a.finish(&ziel))
    }

    /// `files.abort`: verwirft die Zwischendatei.
    pub fn abort(&self, plugin: &str, handle: u64) {
        if let Ok(c) = self.chosen(plugin, handle) {
            self.anhaenge(plugin, |a| a.abort(&c.path));
        }
    }

    /// Der Ordner der laufenden Instanz von `plugin` (über ihren Zustandsschlüssel).
    fn grant(&self, plugin: &str) -> Result<FolderGrant, String> {
        let s = self.lock();
        s.folders
            .get(&s.key(plugin))
            .cloned()
            .ok_or_else(|| tr!("plugin-folder-none"))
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

    /// `folder.size`: die Größe einer Datei im Ordner.
    pub fn folder_size(&self, plugin: &str, rel: &str) -> Result<u64, String> {
        let g = self.grant(plugin)?;
        stuecke::size(&folder_target(&g.root, rel, Use::Read)?)
    }

    /// `folder.read-at`: ein Ausschnitt einer Datei im Ordner.
    pub fn folder_read_at(
        &self,
        plugin: &str,
        rel: &str,
        offset: u64,
        len: u32,
    ) -> Result<Vec<u8>, String> {
        let g = self.grant(plugin)?;
        stuecke::read_at(&folder_target(&g.root, rel, Use::Read)?, offset, len)
    }

    /// Das Ziel einer Schreibaktion im Ordner (nur mit „auch schreiben“).
    fn folder_write_target(&self, plugin: &str, rel: &str) -> Result<PathBuf, String> {
        let g = self.grant(plugin)?;
        if !g.write {
            return Err(tr!("plugin-folder-read-only"));
        }
        folder_target(&g.root, rel, Use::Write)
    }

    /// `folder.append`: an die Zwischendatei neben `rel` (nur mit „auch schreiben“).
    pub fn folder_append(&self, plugin: &str, rel: &str, bytes: &[u8]) -> Result<(), String> {
        let ziel = self.folder_write_target(plugin, rel)?;
        self.anhaenge(plugin, |a| a.append(&ziel, bytes))
    }

    /// `folder.finish`: ersetzt `rel` atomar.
    pub fn folder_finish(&self, plugin: &str, rel: &str) -> Result<(), String> {
        let ziel = self.folder_write_target(plugin, rel)?;
        self.anhaenge(plugin, |a| a.finish(&ziel))
    }

    /// `folder.abort`: verwirft die Zwischendatei von `rel`.
    pub fn folder_abort(&self, plugin: &str, rel: &str) {
        let Ok(g) = self.grant(plugin) else {
            return;
        };
        if let Ok(ziel) = folder_target(&g.root, rel, Use::Write) {
            self.anhaenge(plugin, |a| a.abort(&ziel));
        }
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

/// Zähler für die Namen der Zwischendateien (je Programmlauf).
static TMP_COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Schreibt atomar: neue Zwischendatei `<Name>.<Prozess>-<Zähler>.tmp` neben dem Ziel (mit
/// `create_new`, ein vorhandener Eintrag dieses Namens wird nie benutzt), `sync_all`, dann
/// umbenennen (kurz mehrfach versucht). Fehler ohne Pfad (nur der Text zum `io::Error`): das
/// Plug-in erfährt den echten Pfad nicht.
fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    use std::io::Write;
    let n = TMP_COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(format!(".{}-{n}.tmp", std::process::id()));
    let tmp = PathBuf::from(tmp);
    let written = (|| -> std::io::Result<()> {
        let mut f = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()
    })();
    if let Err(e) = written {
        // Einen fremden Eintrag gleichen Namens nicht löschen.
        if e.kind() != std::io::ErrorKind::AlreadyExists {
            let _ = fs::remove_file(&tmp);
        }
        return Err(failed(&e));
    }
    let mut last = None;
    for _ in 0..5 {
        match fs::rename(&tmp, path) {
            Ok(()) => return Ok(()),
            Err(e) => last = Some(e),
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let _ = fs::remove_file(&tmp);
    Err(last.map_or_else(|| tr!("plugin-folder-missing"), |e| failed(&e)))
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

/// Ist der Eintrag ein Verweis? `meta` ist ohne Folgen gelesen (`symlink_metadata`). Unter
/// Windows meldet `is_symlink` die Analysepunkte mit Namensersatz (symbolische Links, Junctions,
/// LX-Links), aber nicht Platzhalter von OneDrive oder der Deduplizierung; die gelten als
/// gewöhnliche Einträge. Die Gegenprobe mit `canonicalize` und `starts_with` gilt immer.
fn is_link(meta: &fs::Metadata) -> bool {
    meta.file_type().is_symlink()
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

/// Die Endungen aus den Filtern eines Plug-ins: klein, ohne führenden Punkt, doppelte nur
/// einmal; eine Endung mit anderen Zeichen als `a-z`, `0-9`, `_` und `-` (etwa `*`) fällt weg;
/// leer heißt alle Dateien.
pub fn extensions(filters: &[FileFilter]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for f in filters {
        for e in &f.extensions {
            let e = e.trim().trim_start_matches("*.").trim_start_matches('.');
            let e = e.to_lowercase();
            let plain = e
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-');
            if e.is_empty() || !plain || out.contains(&e) {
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
