//! Eigener Datenordner je Plug-in (Vertrag 0.5, Schnittstelle `data`): ohne Recht und ohne
//! Nachfrage, unter `<plugin-data>/<id>/data` (bleibt) und `<plugin-data>/<id>/cache` (darf der
//! Nutzer leeren, auch während das Plug-in läuft). Beide Bereiche teilen sich die Grenze
//! `data-mb` des Manifests; offene Zwischendateien zählen mit.
//!
//! Pfade wie beim freigegebenen Ordner: [`check_rel_path`], dann wird der Bereich kanonisiert,
//! jeder Teil darunter ohne Folgen gelesen (kein Verweis, keine Junction) und das Ergebnis muss
//! unter dem Bereich liegen. Zwischendateien (`*.planora-part`) sind für das Plug-in unsichtbar.
//!
//! Grenze dieser Prüfung (TOCTOU): Zwischen Prüfen und Öffnen liegt eine kurze Lücke. Ersetzt in
//! genau diesem Augenblick ein anderes Programm einen geprüften Ordner durch einen Verweis, folgt
//! das Öffnen ihm. Das Plug-in selbst kann keinen Verweis anlegen (die Schnittstelle kennt keinen);
//! das kann nur ein Programm des Nutzers mit dessen Rechten, und das käme ohnehin überall hin.
//! Ein Öffnen relativ zu einem offenen Ordner (`openat` ohne Folgen) schlösse die Lücke, gibt es
//! in `std` aber nicht für alle Systeme; darum bleibt sie bewusst offen.
//!
//! Alle Zugriffe laufen ohne Sperre des Hosts; eigene Sperren schützen die offenen Anhänge und den
//! Zähler der Belegung. Der Zähler wird beim Anlegen einmal von der Platte gezählt und danach bei
//! jedem Schreiben fortgeschrieben (Schreiben bleibt billig). Wer schreibt, reserviert die Bytes
//! vorher unter der Sperre (auch mehrere Jobs gleichzeitig kommen so nie gemeinsam über die
//! Grenze) und rechnet danach ab. Im Zweifel zählt der Zähler zu viel (etwa wenn der Nutzer von
//! außen löscht); bevor er `data-full` meldet, zählt er die Platte neu.

use crate::runtime::Area;
use crate::services::{MAX_BYTES, check_rel_path, check_size};
use crate::stuecke::{self, Anhaenge, Besitzer, PART_SUFFIX};
use planora_i18n::tr;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

// Die feste Kennung steht in `codes`; hier bleibt der alte Pfad.
pub use crate::codes::DATA_FULL;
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
    /// Belegung und laufende Reservierungen.
    stand: Mutex<Stand>,
    /// Test-Haken ([`Self::set_write_hook`]): läuft in `write`, nachdem die Bytes reserviert sind.
    schreib_haken: Mutex<Option<WriteHook>>,
}

/// Ein Test-Haken in `write` (siehe [`Datenordner::set_write_hook`]).
#[doc(hidden)]
pub type WriteHook = std::sync::Arc<dyn Fn() + Send + Sync>;

/// Der Zähler der Belegung eines Datenordners.
#[derive(Default)]
struct Stand {
    /// Belegte Bytes: Dateien in beiden Bereichen (ohne Zwischendateien) plus offene Anhänge.
    belegt: u64,
    /// Für laufende `write`/`append` reservierte Bytes.
    reserviert: u64,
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

/// Ist `name` eine Zwischendatei? Ohne Rücksicht auf Groß- und Kleinschreibung (Windows und macOS
/// unterscheiden sie in Namen nicht).
fn is_part(name: &str) -> bool {
    let (n, s) = (name.as_bytes(), PART_SUFFIX.as_bytes());
    n.len() >= s.len() && n[n.len() - s.len()..].eq_ignore_ascii_case(s)
}

/// Der Ordner eines Plug-ins unter `root`.
fn plugin_dir(root: &Path, plugin: &str) -> PathBuf {
    root.join(plugin)
}

impl Datenordner {
    /// Der Ordner dieses Plug-ins: `…/plugin-data/<schlüssel>` (bei einem Entwicklungs-Plug-in
    /// `…/plugin-data/dev/<id>`). Die Verwaltung leitet daraus den Schlüssel für Belegung,
    /// Löschen und Zwischenspeicher ab.
    pub fn root(&self) -> &Path {
        &self.wurzel
    }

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
            stand: Mutex::new(Stand::default()),
            schreib_haken: Mutex::new(None),
        };
        // Ein Fehler hier zeigt sich beim ersten Zugriff (der legt die Ordner erneut an).
        let _ = d.bereich(Area::Data);
        let _ = d.bereich(Area::Cache);
        d.neu_zaehlen();
        d
    }

    /// Nur für Tests: `hook` läuft in jedem `write` nach dem Reservieren und vor dem Schreiben der
    /// Zwischendatei (hält so eine Reservierung offen).
    #[doc(hidden)]
    pub fn set_write_hook(&self, hook: WriteHook) {
        *self.schreib_haken.lock().unwrap_or_else(|e| e.into_inner()) = Some(hook);
    }

    fn stand(&self) -> std::sync::MutexGuard<'_, Stand> {
        self.stand.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Die Belegung von der Platte gezählt: Dateien ohne Zwischendateien plus offene Anhänge.
    /// Sperrt kurz die Anhänge (Reihenfolge immer Stand vor Anhängen).
    fn zaehlen(&self) -> u64 {
        let dateien = groesse_ohne_teile(&self.wurzel.join(DATA_DIR))
            .saturating_add(groesse_ohne_teile(&self.wurzel.join(CACHE_DIR)));
        dateien.saturating_add(self.anhaenge().bytes_pending())
    }

    /// Setzt den Zähler auf die gezählte Belegung (nach Löschen und Leeren).
    fn neu_zaehlen(&self) {
        let mut st = self.stand();
        st.belegt = self.zaehlen();
    }

    /// Reserviert `neu` Bytes (abzüglich `frei`, etwa der ersetzten Datei) oder meldet
    /// [`DATA_FULL`]; vorher wird einmal neu gezählt, falls der Zähler zu viel hat.
    fn reservieren(&self, neu: u64, frei: u64) -> Result<(), String> {
        let grenze = self.grenze;
        let passt = |st: &Stand| {
            st.belegt
                .saturating_sub(frei)
                .saturating_add(st.reserviert)
                .saturating_add(neu)
                <= grenze
        };
        let mut st = self.stand();
        if !passt(&st) {
            st.belegt = self.zaehlen();
            if !passt(&st) {
                return Err(DATA_FULL.to_string());
            }
        }
        st.reserviert = st.reserviert.saturating_add(neu);
        Ok(())
    }

    /// Arbeitet an den offenen Anhängen und rechnet unter derselben Sperre ab: die Änderung der
    /// offenen Bytes geht in die Belegung, die Reservierung `reserviert` wird frei. Ein Neuzählen
    /// fällt so nie zwischen Anhängen und Abrechnen (es sperrt den Stand zuerst). `f` gibt dazu
    /// eine Korrektur in Bytes zurück (nach `finish`: die Zwischendatei bleibt als Ziel gezählt,
    /// das alte Ziel ist fort).
    fn mit_anhaengen<T>(&self, reserviert: u64, f: impl FnOnce(&mut Anhaenge) -> (T, i64)) -> T {
        let mut st = self.stand();
        let mut an = self.anhaenge();
        let vor = an.bytes_pending();
        let (r, korrektur) = f(&mut an);
        let nach = an.bytes_pending();
        st.reserviert = st.reserviert.saturating_sub(reserviert);
        st.belegt = st
            .belegt
            .saturating_add(nach.saturating_sub(vor))
            .saturating_sub(vor.saturating_sub(nach))
            .saturating_add_signed(korrektur);
        r
    }

    /// Gibt die Reservierung `reserviert` frei und schreibt die Belegung um `plus` und `minus`
    /// fort.
    fn abrechnen(&self, reserviert: u64, plus: u64, minus: u64) {
        let mut st = self.stand();
        st.reserviert = st.reserviert.saturating_sub(reserviert);
        st.belegt = st.belegt.saturating_add(plus).saturating_sub(minus);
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
        self.ziel_neu(a, rel, usage, &mut Vec::new())
    }

    /// Wie [`Self::ziel`]; die Ordner, die es dabei neu anlegt ([`Use::Write`]), kommen der Reihe
    /// nach in `angelegt` (für [`wegraeumen`], wenn das Schreiben danach scheitert).
    fn ziel_neu(
        &self,
        a: Area,
        rel: &str,
        usage: Use,
        angelegt: &mut Vec<PathBuf>,
    ) -> Result<PathBuf, String> {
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
                            Ok(()) => angelegt.push(cur.clone()),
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

    /// Schreibt die Datei `rel` atomar (Zwischendatei neben dem Ziel, dann umbenennen); fehlende
    /// Unterordner werden angelegt. Die Bytes sind vorher reserviert (`data-mb`). Scheitert es,
    /// sind die dafür neu angelegten Ordner wieder fort.
    pub fn write(&self, a: Area, rel: &str, bytes: &[u8]) -> Result<(), String> {
        check_size(bytes.len())?;
        let mut angelegt = Vec::new();
        let r = self.write_in(a, rel, bytes, &mut angelegt);
        if r.is_err() {
            wegraeumen(&angelegt);
        }
        r
    }

    fn write_in(
        &self,
        a: Area,
        rel: &str,
        bytes: &[u8],
        angelegt: &mut Vec<PathBuf>,
    ) -> Result<(), String> {
        let p = self.ziel_neu(a, rel, Use::Write, angelegt)?;
        let alt = fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
        let neu = bytes.len() as u64;
        self.reservieren(neu, alt)?;
        let haken = self
            .schreib_haken
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        if let Some(h) = haken {
            h();
        }
        // Die Zwischendatei zählt nicht (die Reservierung steht für sie); Umbenennen und Abrechnen
        // geschehen zusammen unter der Sperre, damit ein Neuzählen nie dazwischen fällt.
        // Die Reservierung wird auf jedem Weg genau einmal frei.
        let tmp = match zwischendatei(&p, bytes) {
            Ok(tmp) => tmp,
            Err(e) => {
                self.abrechnen(neu, 0, 0);
                return Err(e);
            }
        };
        let mut st = self.stand();
        let alt = fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
        let r = umbenennen(&tmp, &p);
        if r.is_ok() {
            st.belegt = st.belegt.saturating_add(neu).saturating_sub(alt);
        }
        st.reserviert = st.reserviert.saturating_sub(neu);
        r
    }
}

/// Die atomare Schreibfunktion des Hosts: [`zwischendatei`], dann [`umbenennen`] (mit
/// Festschreiben des Ordners unter Unix). Genutzt für den Datenordner (dort in zwei Schritten,
/// wegen der Abrechnung dazwischen) und den Zwischenspeicher der übersetzten Plug-ins.
///
/// Bewusst eine eigene Kopie von `planora_project::fsutil::atomic_write_unique` (gleiche Regeln:
/// eigener Name je Aufruf, `create_new`, bei belegtem Namen der nächste, Datei- und
/// Ordner-sync): Der Host hängt nicht von `planora-project` ab (Crate-Grenze, Restpunkte Task 5),
/// und seine Fehler enthalten nie einen Pfad.
pub(crate) fn write_atomic(p: &Path, bytes: &[u8]) -> Result<(), String> {
    let tmp = zwischendatei(p, bytes)?;
    umbenennen(&tmp, p)
}

/// So viele Namen versucht [`zwischendatei`], bevor es aufgibt.
const TMP_TRIES: u32 = 16;

/// Schreibt `bytes` in eine neue Zwischendatei `<p>.<Prozess>-<Zähler>.planora-part` neben `p`
/// (`create_new`: folgt nie einem Verweis). Ist der Name belegt (ein fremder Eintrag, ein Rest,
/// ein Verweis), bleibt der Eintrag unberührt und der nächste Name wird versucht (E2-033).
fn zwischendatei(p: &Path, bytes: &[u8]) -> Result<PathBuf, String> {
    zwischendatei_mit(bytes, &mut || {
        let n = WRITE_COUNTER.fetch_add(1, Ordering::Relaxed);
        let mut tmp = p.as_os_str().to_owned();
        tmp.push(format!(".{}-{n}{PART_SUFFIX}", std::process::id()));
        PathBuf::from(tmp)
    })
}

/// Wie [`zwischendatei`] mit den Namen aus `next_tmp` (für Tests einspeisbar).
fn zwischendatei_mit(
    bytes: &[u8],
    next_tmp: &mut dyn FnMut() -> PathBuf,
) -> Result<PathBuf, String> {
    use std::io::Write;
    let mut last = None;
    for _ in 0..TMP_TRIES {
        let tmp = next_tmp();
        let mut f = match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp)
        {
            Ok(f) => f,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                last = Some(e);
                continue;
            }
            Err(e) => return Err(failed(&e)),
        };
        let written = f.write_all(bytes).and_then(|()| f.sync_all());
        drop(f);
        if let Err(e) = written {
            let _ = fs::remove_file(&tmp);
            return Err(failed(&e));
        }
        return Ok(tmp);
    }
    let e = last.unwrap_or_else(|| std::io::Error::from(std::io::ErrorKind::AlreadyExists));
    Err(failed(&e))
}

/// Entfernt die Ordner aus `angelegt` wieder (der tiefste zuerst), solange sie leer sind. Nur
/// Ordner, die dieser Aufruf selbst angelegt hat: ein vorhandener leerer Ordner bleibt. Legt ein
/// zweiter Schreiber (ein Job) gleichzeitig eine Datei darin an, ist der Ordner nicht leer und
/// bleibt; fällt sein Anlegen genau zwischen unser Anlegen und Entfernen, scheitert sein Schreiben
/// mit einem Dateifehler (selten, ohne Schaden; ein neuer Versuch legt den Ordner wieder an).
fn wegraeumen(angelegt: &[PathBuf]) {
    for dir in angelegt.iter().rev() {
        let _ = fs::remove_dir(dir);
    }
}

/// Ersetzt `p` durch die Zwischendatei `tmp` (unter Windows mit kurzen Wiederholungen, falls ein
/// Leser das Ziel gerade offen hat); scheitert es, ist die Zwischendatei fort.
fn umbenennen(tmp: &Path, p: &Path) -> Result<(), String> {
    let mut last = None;
    for _ in 0..5 {
        match fs::rename(tmp, p) {
            Ok(()) => {
                stuecke::ordner_festschreiben(p);
                return Ok(());
            }
            Err(e) => last = Some(e),
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let _ = fs::remove_file(tmp);
    Err(last.map_or_else(|| tr!("plugin-data-missing", error = ""), |e| failed(&e)))
}

impl Datenordner {
    /// Hängt `bytes` an die Zwischendatei von `rel` an (siehe [`Anhaenge::append`]).
    pub fn append(&self, a: Area, rel: &str, bytes: &[u8]) -> Result<(), String> {
        self.append_als(a, rel, bytes, None)
    }

    /// Wie [`Self::append`] für `besitzer` (die Hauptinstanz oder einen ihrer Jobs, siehe
    /// [`Anhaenge::append_als`]).
    pub fn append_als(
        &self,
        a: Area,
        rel: &str,
        bytes: &[u8],
        besitzer: Besitzer,
    ) -> Result<(), String> {
        check_size(bytes.len())?;
        let mut angelegt = Vec::new();
        let r = self
            .ziel_neu(a, rel, Use::Write, &mut angelegt)
            .and_then(|p| {
                let neu = bytes.len() as u64;
                self.reservieren(neu, 0)?;
                self.mit_anhaengen(neu, |an| (an.append_als(&p, bytes, besitzer), 0))
            });
        // Abgelehnt (etwa `data-full`): keine leeren Ordner zurücklassen. Ein gescheitertes
        // `append` lässt keine Zwischendatei darin (siehe `Anhaenge::append`).
        if r.is_err() {
            wegraeumen(&angelegt);
        }
        r
    }

    /// Ersetzt das Ziel `rel` atomar durch seine Zwischendatei.
    pub fn finish(&self, a: Area, rel: &str) -> Result<(), String> {
        self.finish_als(a, rel, None)
    }

    /// Wie [`Self::finish`] für `besitzer`.
    pub fn finish_als(&self, a: Area, rel: &str, besitzer: Besitzer) -> Result<(), String> {
        let p = self.ziel(a, rel, Use::Target)?;
        // Geglückt: Die Zwischendatei (schon gezählt) ist jetzt das Ziel, das alte Ziel ist fort.
        // Gescheitert: Der Anhang ist verworfen oder bleibt für einen neuen Versuch stehen (das
        // rechnet `mit_anhaengen` über die offenen Bytes ab).
        self.mit_anhaengen(0, |an| {
            let alt = fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
            let vor = an.bytes_pending();
            let r = an.finish_als(&p, besitzer);
            let fertig = vor.saturating_sub(an.bytes_pending());
            let korrektur = if r.is_ok() {
                i64::try_from(fertig).unwrap_or(i64::MAX) - i64::try_from(alt).unwrap_or(i64::MAX)
            } else {
                0
            };
            (r, korrektur)
        })
    }

    /// Verwirft den Anhang an `rel` (ohne Anhang oder bei ungültigem Pfad: nichts).
    pub fn abort(&self, a: Area, rel: &str) {
        self.abort_als(a, rel, None);
    }

    /// Wie [`Self::abort`] für `besitzer` (einen fremden Anhang lässt es stehen).
    pub fn abort_als(&self, a: Area, rel: &str, besitzer: Besitzer) {
        if let Ok(p) = self.ziel(a, rel, Use::Target) {
            self.mit_anhaengen(0, |an| (an.abort_als(&p, besitzer), 0));
        }
    }

    /// Der Job `job` ist zu Ende: seine offenen Anhänge verfallen samt Zwischendatei, ihre
    /// Bytes zählen nicht mehr zur Belegung.
    pub fn abort_owned(&self, job: u64) {
        self.mit_anhaengen(0, |an| (an.abort_owned(job), 0));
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
        self.neu_zaehlen();
        r.map_err(|e| failed(&e))
    }

    /// Belegter Platz in Bytes: Daten, Zwischenspeicher und offene Zwischendateien (der Zähler,
    /// ohne die Platte zu lesen).
    pub fn usage(&self) -> u64 {
        self.stand().belegt
    }

    /// Leert den Zwischenspeicher (offene Anhänge darin werden verworfen); die Daten bleiben.
    pub fn clear_cache(&self) -> Result<(), String> {
        let dir = self.bereich(Area::Cache)?;
        self.anhaenge().abort_under(&dir);
        let r = leeren(&dir);
        self.neu_zaehlen();
        r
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
        self.mit_anhaengen(0, |an| (an.abort_all(), 0));
    }

    /// Bytes in offenen Zwischendateien dieser Instanz.
    pub fn bytes_pending(&self) -> u64 {
        self.anhaenge().bytes_pending()
    }
}

/// Summe der Dateigrößen unter `dir` (ohne Verweisen zu folgen; fehlend: 0).
fn groesse(dir: &Path) -> u64 {
    groesse_mit(dir, true)
}

/// Wie [`groesse`], ohne Zwischendateien (die offenen zählt der Zähler über die Anhänge, die von
/// laufenden `write` über ihre Reservierung).
fn groesse_ohne_teile(dir: &Path) -> u64 {
    groesse_mit(dir, false)
}

fn groesse_mit(dir: &Path, teile: bool) -> u64 {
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
        let teil = !teile && entry.file_name().to_str().is_some_and(is_part);
        sum = sum.saturating_add(if m.is_dir() {
            groesse_mit(&entry.path(), teile)
        } else if teil {
            0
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

#[cfg(test)]
mod tests {
    use super::*;

    /// E2-033 (Host): Ist der Name der Zwischendatei belegt, bleibt der fremde Eintrag
    /// unberührt, und der nächste Name wird versucht.
    #[test]
    fn host_write_retries_on_existing_temp() {
        let d = std::env::temp_dir().join(format!(
            "planora-host-tmp-{}-{}",
            std::process::id(),
            WRITE_COUNTER.load(Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        let belegt = d.join("z.bin.1.planora-part");
        fs::write(&belegt, b"fremd").unwrap();
        let frei = d.join("z.bin.2.planora-part");
        let mut namen = [belegt.clone(), frei.clone()].into_iter();
        let tmp = zwischendatei_mit(b"neu", &mut || namen.next().unwrap()).unwrap();
        assert_eq!(tmp, frei);
        assert_eq!(
            fs::read(&belegt).unwrap(),
            b"fremd",
            "fremder Eintrag unberührt"
        );
        umbenennen(&tmp, &d.join("z.bin")).unwrap();
        assert_eq!(fs::read(d.join("z.bin")).unwrap(), b"neu");
        // Über die eine Schreibfunktion des Hosts.
        write_atomic(&d.join("z.bin"), b"zwei").unwrap();
        assert_eq!(fs::read(d.join("z.bin")).unwrap(), b"zwei");
        let _ = fs::remove_dir_all(&d);
    }
}
