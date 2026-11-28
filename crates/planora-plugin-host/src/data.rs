//! Eigener Datenordner je Plug-in (Vertrag 0.5, Schnittstelle `data`): ohne Recht und ohne
//! Nachfrage, unter `<plugin-data>/<id>/data` (bleibt) und `<plugin-data>/<id>/cache` (darf der
//! Nutzer leeren, auch während das Plug-in läuft). Beide Bereiche teilen sich die Grenze
//! `data-mb` des Manifests; offene Zwischendateien zählen mit.
//!
//! Pfade wie beim freigegebenen Ordner: [`check_rel_path`], dann wird der Bereich kanonisiert,
//! jeder Teil darunter ohne Folgen gelesen (kein Verweis, keine Junction) und das Ergebnis muss
//! unter dem Bereich liegen. Zwischendateien (`*.planora-part`) sind für das Plug-in unsichtbar.
//!
//! Alle Zugriffe laufen ohne Sperre des Hosts; die eigene Sperre schützt nur die offenen Anhänge.

use crate::runtime::Area;
use crate::services::{MAX_BYTES, check_rel_path, check_size};
use crate::stuecke::{self, Anhaenge, PART_SUFFIX};
use planora_i18n::tr;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

/// Feste Kennung: Schreiben über die Grenze `data-mb`.
pub const DATA_FULL: &str = "data-full";
/// Name des Bereichs für dauerhafte Daten.
const DATA_DIR: &str = "data";
/// Name des Bereichs für den Zwischenspeicher.
const CACHE_DIR: &str = "cache";

/// Zähler für die Namen der Zwischendateien von `write` (je Programmlauf).
static WRITE_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Der Datenordner eines Plug-ins. Eine Instanz (und später ihre Jobs) teilt sich einen über
/// `Arc`; je gestarteter Instanz ein neuer, damit Anhänge nie in eine neue Instanz übergehen.
pub struct Datenordner {
    /// `…/plugin-data/<id>`.
    wurzel: PathBuf,
    /// Grenze in Bytes (`data-mb` · 1 MiB).
    grenze: u64,
    anhaenge: Mutex<Anhaenge>,
}

/// Wofür ein Pfad aufgelöst wird.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Use {
    /// Ein vorhandener Ordner (leer: der Bereich selbst).
    List,
    /// Ein vorhandener Eintrag (Datei; für `remove` auch Ordner).
    Read,
    /// Eine Datei, die es noch nicht geben muss; fehlende Ordner davor werden angelegt.
    Write,
    /// Wie [`Use::Write`], legt aber nichts an (`finish`, `abort`).
    Target,
}

/// Fehler eines Dateizugriffs (ohne Pfad).
fn failed(e: &std::io::Error) -> String {
    tr!("plugin-file-failed", error = e.to_string())
}

/// Ist der Eintrag ein Verweis (symbolischer Link, Junction)? Ohne Folgen gelesen.
fn is_link(meta: &fs::Metadata) -> bool {
    meta.file_type().is_symlink()
}

/// Ist `name` eine Zwischendatei?
fn is_part(name: &str) -> bool {
    name.ends_with(PART_SUFFIX)
}

/// Der Ordner eines Plug-ins unter `root`.
fn plugin_dir(root: &Path, plugin: &str) -> PathBuf {
    root.join(plugin)
}

impl Datenordner {
    /// Der Datenordner von `plugin` unter [`crate::places::plugin_data_root`]; legt `data/` und
    /// `cache/` bei Bedarf an.
    pub fn new(plugin: &str, data_mb: u32) -> Self {
        Self::in_root(&crate::places::plugin_data_root(), plugin, data_mb)
    }

    /// Wie [`Self::new`] unter der Wurzel `root` (der Host nimmt [`crate::places::Places::data`]).
    pub fn in_root(root: &Path, plugin: &str, data_mb: u32) -> Self {
        let d = Datenordner {
            wurzel: plugin_dir(root, plugin),
            grenze: u64::from(data_mb) << 20,
            anhaenge: Mutex::new(Anhaenge::default()),
        };
        // Ein Fehler hier zeigt sich beim ersten Zugriff (der legt die Ordner erneut an).
        let _ = d.bereich(Area::Data);
        let _ = d.bereich(Area::Cache);
        d
    }

    /// Die Grenze in Bytes.
    pub fn grenze(&self) -> u64 {
        self.grenze
    }

    fn anhaenge(&self) -> std::sync::MutexGuard<'_, Anhaenge> {
        // Nur offene Dateien: nach einer Panik bleibt der Stand gültig.
        self.anhaenge.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Der kanonische Pfad des Bereichs `a` (bei Bedarf angelegt). Weder der Ordner des Plug-ins
    /// noch der Bereich dürfen ein Verweis sein.
    fn bereich(&self, a: Area) -> Result<PathBuf, String> {
        let name = match a {
            Area::Data => DATA_DIR,
            Area::Cache => CACHE_DIR,
        };
        let dir = self.wurzel.join(name);
        fs::create_dir_all(&dir).map_err(|e| tr!("plugin-data-missing", error = e.to_string()))?;
        for p in [&self.wurzel, &dir] {
            let m = fs::symlink_metadata(p).map_err(|e| failed(&e))?;
            if is_link(&m) || !m.is_dir() {
                return Err(tr!("plugin-folder-link"));
            }
        }
        fs::canonicalize(&dir).map_err(|e| failed(&e))
    }

    /// Der echte Pfad zu `rel` im Bereich `a`, oder ein Fehler (siehe Modulbeschreibung).
    fn ziel(&self, a: Area, rel: &str, usage: Use) -> Result<PathBuf, String> {
        check_rel_path(rel)?;
        if usage != Use::List && rel.is_empty() {
            return Err(tr!("plugin-folder-bad-path", path = rel));
        }
        // Zwischendateien gehören dem Programm.
        if rel.rsplit('/').next().is_some_and(is_part) {
            return Err(tr!("plugin-folder-bad-path", path = rel));
        }
        let root = self.bereich(a)?;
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
                    let schreiben = matches!(usage, Use::Write | Use::Target);
                    if last && schreiben {
                        exists = false;
                    } else if usage != Use::Write {
                        return Err(tr!("plugin-folder-not-found", path = rel));
                    } else {
                        // Unterordner beim Schreiben anlegen (einzeln: nie durch einen Verweis).
                        match fs::create_dir(&cur) {
                            Ok(()) => {}
                            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                            Err(e) => return Err(failed(&e)),
                        }
                        let m = fs::symlink_metadata(&cur).map_err(|e| failed(&e))?;
                        if is_link(&m) || !m.is_dir() {
                            return Err(tr!("plugin-folder-link"));
                        }
                    }
                }
                Err(e) => return Err(failed(&e)),
            }
        }
        // Gegenprobe nach dem Auflösen: das Ziel liegt unter dem Bereich.
        let real = if exists {
            fs::canonicalize(&cur).map_err(|e| failed(&e))?
        } else {
            let parent = cur.parent().unwrap_or(&root);
            let name = cur.file_name().unwrap_or_default();
            fs::canonicalize(parent).map_err(|e| failed(&e))?.join(name)
        };
        if !real.starts_with(&root) {
            return Err(tr!("plugin-data-outside"));
        }
        match usage {
            Use::List if !real.is_dir() => Err(tr!("plugin-folder-not-dir", path = rel)),
            Use::Write | Use::Target if exists && !real.is_file() => {
                Err(tr!("plugin-folder-not-file", path = rel))
            }
            _ => Ok(real),
        }
    }

    /// Die Namen im Ordner `rel` (leer: der Bereich): sortiert, Ordner mit `/` am Ende; Verweise,
    /// Zwischendateien und Namen, die kein gültiges Unicode sind, fehlen.
    pub fn list(&self, a: Area, rel: &str) -> Result<Vec<String>, String> {
        let dir = self.ziel(a, rel, Use::List)?;
        let mut names = Vec::new();
        for entry in fs::read_dir(&dir).map_err(|e| failed(&e))? {
            let entry = entry.map_err(|e| failed(&e))?;
            let Ok(name) = entry.file_name().into_string() else {
                continue;
            };
            let Ok(meta) = fs::symlink_metadata(entry.path()) else {
                continue;
            };
            if is_link(&meta) || (meta.is_file() && is_part(&name)) {
                continue;
            }
            names.push(if meta.is_dir() {
                format!("{name}/")
            } else {
                name
            });
            // Eins über der Grenze des Hosts genügt, damit er „zu viele“ meldet.
            if names.len() > crate::MAX_FOLDER_ENTRIES {
                break;
            }
        }
        names.sort();
        Ok(names)
    }

    /// Die Größe der Datei `rel`.
    pub fn size(&self, a: Area, rel: &str) -> Result<u64, String> {
        let p = self.datei(a, rel)?;
        stuecke::size(&p)
    }

    /// Eine vorhandene Datei (kein Ordner).
    fn datei(&self, a: Area, rel: &str) -> Result<PathBuf, String> {
        let p = self.ziel(a, rel, Use::Read)?;
        if !p.is_file() {
            return Err(tr!("plugin-folder-not-file", path = rel));
        }
        Ok(p)
    }

    /// Liest die Datei `rel` (höchstens [`MAX_BYTES`]; eine größere wird abgelehnt, bevor sie
    /// geladen wird).
    pub fn read(&self, a: Area, rel: &str) -> Result<Vec<u8>, String> {
        let p = self.datei(a, rel)?;
        let file = fs::File::open(&p).map_err(|e| failed(&e))?;
        let len = file.metadata().map_err(|e| failed(&e))?.len();
        check_size(usize::try_from(len).unwrap_or(usize::MAX))?;
        let mut bytes = Vec::with_capacity(len as usize);
        file.take(MAX_BYTES as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(|e| failed(&e))?;
        check_size(bytes.len())?;
        Ok(bytes)
    }

    /// Liest höchstens `len` Bytes ab `off` (am Ende kürzer, dahinter leer).
    pub fn read_at(&self, a: Area, rel: &str, off: u64, len: u32) -> Result<Vec<u8>, String> {
        let p = self.datei(a, rel)?;
        stuecke::read_at(&p, off, len)
    }

    /// Fehler [`DATA_FULL`], wenn `neu` Bytes mehr (abzüglich `frei`, etwa der ersetzten Datei)
    /// die Grenze überschreiten. Gezählt wird bei jedem Aufruf neu, samt Zwischendateien.
    fn platz(&self, neu: u64, frei: u64) -> Result<(), String> {
        let belegt = self.usage().saturating_sub(frei);
        if belegt.saturating_add(neu) > self.grenze {
            return Err(DATA_FULL.to_string());
        }
        Ok(())
    }

    /// Schreibt die Datei `rel` atomar (Zwischendatei neben dem Ziel, dann umbenennen); fehlende
    /// Unterordner werden angelegt.
    pub fn write(&self, a: Area, rel: &str, bytes: &[u8]) -> Result<(), String> {
        use std::io::Write;
        check_size(bytes.len())?;
        let p = self.ziel(a, rel, Use::Write)?;
        let alt = fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
        self.platz(bytes.len() as u64, alt)?;
        let n = WRITE_COUNTER.fetch_add(1, Ordering::Relaxed);
        let mut tmp = p.as_os_str().to_owned();
        tmp.push(format!(".{}-{n}{PART_SUFFIX}", std::process::id()));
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
            if e.kind() != std::io::ErrorKind::AlreadyExists {
                let _ = fs::remove_file(&tmp);
            }
            return Err(failed(&e));
        }
        let mut last = None;
        for _ in 0..5 {
            match fs::rename(&tmp, &p) {
                Ok(()) => return Ok(()),
                Err(e) => last = Some(e),
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        let _ = fs::remove_file(&tmp);
        Err(last.map_or_else(|| tr!("plugin-data-missing", error = ""), |e| failed(&e)))
    }

    /// Hängt `bytes` an die Zwischendatei von `rel` an (siehe [`Anhaenge::append`]).
    pub fn append(&self, a: Area, rel: &str, bytes: &[u8]) -> Result<(), String> {
        check_size(bytes.len())?;
        let p = self.ziel(a, rel, Use::Write)?;
        self.platz(bytes.len() as u64, 0)?;
        self.anhaenge().append(&p, bytes)
    }

    /// Ersetzt das Ziel `rel` atomar durch seine Zwischendatei.
    pub fn finish(&self, a: Area, rel: &str) -> Result<(), String> {
        let p = self.ziel(a, rel, Use::Target)?;
        self.anhaenge().finish(&p)
    }

    /// Verwirft den Anhang an `rel` (ohne Anhang oder bei ungültigem Pfad: nichts).
    pub fn abort(&self, a: Area, rel: &str) {
        if let Ok(p) = self.ziel(a, rel, Use::Target) {
            self.anhaenge().abort(&p);
        }
    }

    /// Löscht die Datei oder den Ordner `rel` (samt Inhalt; Verweise darin werden nur entfernt,
    /// nie verfolgt). Offene Anhänge darunter werden verworfen.
    pub fn remove(&self, a: Area, rel: &str) -> Result<(), String> {
        let p = self.ziel(a, rel, Use::Read)?;
        self.anhaenge().abort_under(&p);
        let r = if p.is_dir() {
            fs::remove_dir_all(&p)
        } else {
            fs::remove_file(&p)
        };
        r.map_err(|e| failed(&e))
    }

    /// Belegter Platz in Bytes: Daten, Zwischenspeicher und offene Zwischendateien.
    pub fn usage(&self) -> u64 {
        groesse(&self.wurzel.join(DATA_DIR)) + groesse(&self.wurzel.join(CACHE_DIR))
    }

    /// Leert den Zwischenspeicher (offene Anhänge darin werden verworfen); die Daten bleiben.
    pub fn clear_cache(&self) -> Result<(), String> {
        let dir = self.bereich(Area::Cache)?;
        self.anhaenge().abort_under(&dir);
        leeren(&dir)
    }

    /// Löscht übrig gebliebene Zwischendateien (`*.planora-part`) in beiden Bereichen; beim Start
    /// des Plug-ins, bevor es Aufrufe gibt.
    pub fn sweep_parts(&self) {
        for a in [Area::Data, Area::Cache] {
            if let Ok(dir) = self.bereich(a) {
                fegen(&dir);
            }
        }
    }

    /// Verwirft alle offenen Anhänge (die Instanz endet).
    pub fn abort_all(&self) {
        self.anhaenge().abort_all();
    }

    /// Bytes in offenen Zwischendateien dieser Instanz.
    pub fn bytes_pending(&self) -> u64 {
        self.anhaenge().bytes_pending()
    }
}

/// Summe der Dateigrößen unter `dir` (ohne Verweisen zu folgen; fehlend: 0).
fn groesse(dir: &Path) -> u64 {
    let Ok(entries) = fs::read_dir(dir) else {
        return 0;
    };
    let mut sum = 0u64;
    for entry in entries.flatten() {
        let Ok(m) = fs::symlink_metadata(entry.path()) else {
            continue;
        };
        if is_link(&m) {
            continue;
        }
        sum = sum.saturating_add(if m.is_dir() {
            groesse(&entry.path())
        } else {
            m.len()
        });
    }
    sum
}

/// Löscht alles in `dir`, aber nicht `dir` selbst; Verweise werden nur entfernt.
fn leeren(dir: &Path) -> Result<(), String> {
    let mut fehler = None;
    for entry in fs::read_dir(dir).map_err(|e| failed(&e))?.flatten() {
        let p = entry.path();
        let Ok(m) = fs::symlink_metadata(&p) else {
            continue;
        };
        let r = if m.is_dir() && !is_link(&m) {
            fs::remove_dir_all(&p)
        } else {
            // Ein Verweis auf einen Ordner (Junction) wird unter Windows wie ein Ordner entfernt.
            fs::remove_file(&p).or_else(|_| fs::remove_dir(&p))
        };
        if let Err(e) = r {
            fehler.get_or_insert(e);
        }
    }
    fehler.map_or(Ok(()), |e| Err(failed(&e)))
}

/// Löscht Zwischendateien unter `dir` (ohne Verweisen zu folgen).
fn fegen(dir: &Path) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        let Ok(m) = fs::symlink_metadata(&p) else {
            continue;
        };
        if is_link(&m) {
            continue;
        }
        if m.is_dir() {
            fegen(&p);
        } else if entry.file_name().to_str().is_some_and(is_part) {
            let _ = fs::remove_file(&p);
        }
    }
}

/// Löscht den ganzen Datenordner von `plugin` (beim Entfernen des Plug-ins).
pub fn delete_all(plugin: &str) -> Result<(), String> {
    delete_all_in(&crate::places::plugin_data_root(), plugin)
}

/// Wie [`delete_all`] unter der Wurzel `root`. Fehlt der Ordner, ist nichts zu tun.
pub fn delete_all_in(root: &Path, plugin: &str) -> Result<(), String> {
    let dir = plugin_dir(root, plugin);
    match fs::symlink_metadata(&dir) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(failed(&e)),
        // Ein Verweis an Stelle des Ordners wird nur entfernt, nie verfolgt.
        Ok(m) if is_link(&m) => fs::remove_file(&dir)
            .or_else(|_| fs::remove_dir(&dir))
            .map_err(|e| failed(&e)),
        Ok(_) => fs::remove_dir_all(&dir).map_err(|e| failed(&e)),
    }
}

/// Belegung (Daten, Zwischenspeicher) von `plugin` in Bytes, für die Verwaltung.
pub fn usage_of(plugin: &str) -> (u64, u64) {
    usage_in(&crate::places::plugin_data_root(), plugin)
}

/// Wie [`usage_of`] unter der Wurzel `root` (zählt die Platte; im Hintergrund aufrufen).
pub fn usage_in(root: &Path, plugin: &str) -> (u64, u64) {
    let dir = plugin_dir(root, plugin);
    (groesse(&dir.join(DATA_DIR)), groesse(&dir.join(CACHE_DIR)))
}

/// Leert den Zwischenspeicher von `plugin` unter `root`, ohne laufende Instanz (Verwaltung).
pub fn clear_cache_in(root: &Path, plugin: &str) -> Result<(), String> {
    let dir = plugin_dir(root, plugin).join(CACHE_DIR);
    match fs::symlink_metadata(&dir) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(failed(&e)),
        Ok(m) if is_link(&m) => Err(tr!("plugin-folder-link")),
        Ok(_) => leeren(&dir),
    }
}
