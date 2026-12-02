//! Dateien in Stücken (Vertrag 0.5): `read-at` liest einen Ausschnitt, `append` schreibt in eine
//! Zwischendatei `<ziel>.planora-part` neben dem Ziel (mit Kennung des Plug-ins
//! `<ziel>.<id>.planora-part`, siehe [`Anhaenge::mit_kennung`]), `finish` ersetzt das Ziel atomar
//! (umbenennen), `abort` und das Ende der Instanz löschen die Zwischendatei. Bis `finish` bleibt
//! das Ziel unverändert. Genutzt von `files`, `folder` und dem eigenen Datenordner.

use crate::codes::NOT_APPENDING;
use crate::services::check_size;
use std::collections::HashMap;
use std::fs::File;
use std::path::{Path, PathBuf};

/// Größte Datei aus `append` (16 GiB).
pub const MAX_APPEND_FILE: u64 = 16 << 30;
/// Endung der Zwischendatei neben dem Ziel.
pub const PART_SUFFIX: &str = ".planora-part";

/// Wer einen Anhang begonnen hat: `None` die Hauptinstanz, `Some(id)` der Job `id` derselben
/// Instanz. Endet ein Job, verfallen seine offenen Anhänge ([`Anhaenge::abort_owned`]).
pub type Besitzer = Option<u64>;

/// Eine offene Zwischendatei.
struct Anhang {
    /// `None`, nachdem ein Schreiben misslang: weitere `append`/`finish` scheitern bis `abort`
    /// (außer [`Self::fest`]).
    file: Option<File>,
    /// Die Zwischendatei ist vollständig, fest geschrieben und geschlossen, nur das Umbenennen
    /// in `finish` misslang (etwa weil das Ziel unter Windows in einem anderen Programm offen
    /// ist): ein weiteres `finish` versucht es erneut, ein `append` öffnet sie wieder.
    fest: bool,
    /// Bisher geschriebene Bytes.
    len: u64,
    /// Wer den Anhang begonnen hat; nur er setzt ihn fort, schließt ihn ab oder verwirft ihn.
    besitzer: Besitzer,
    /// Das Ziel in der Schreibweise des ersten `append`; daneben liegt die Zwischendatei.
    ziel: PathBuf,
    /// Die Zwischendatei (aus `ziel` und der Kennung der [`Anhaenge`]).
    part: PathBuf,
}

/// Offene Zwischendateien einer Instanz (und ihrer Jobs), Schlüssel = endgültiges Ziel in der
/// Form von [`schluessel`].
#[derive(Default)]
pub struct Anhaenge {
    offen: HashMap<PathBuf, Anhang>,
    /// Kennung des Plug-ins im Namen der Zwischendatei (`None`: ohne, im eigenen Datenordner).
    kennung: Option<String>,
}

/// Der Pfad der Zwischendatei zu `ziel` (ohne Kennung).
pub fn part_path(ziel: &Path) -> PathBuf {
    part_path_of(ziel, None)
}

/// Der Pfad der Zwischendatei zu `ziel`: `<ziel>.<kennung>.planora-part`, ohne Kennung
/// `<ziel>.planora-part`.
pub fn part_path_of(ziel: &Path, kennung: Option<&str>) -> PathBuf {
    let mut p = ziel.as_os_str().to_owned();
    if let Some(k) = kennung {
        p.push(".");
        p.push(k);
    }
    p.push(PART_SUFFIX);
    PathBuf::from(p)
}

/// Der Schlüssel eines Ziels unter den offenen Anhängen: unter Windows und macOS klein
/// geschrieben (dort sind `A.txt` und `a.txt` dieselbe Datei und damit derselbe Anhang), unter
/// Linux unverändert. Ein Pfad, der kein gültiges Unicode ist, bleibt unverändert.
///
/// Grenze: `to_lowercase` ist nicht genau der Vergleich von NTFS oder APFS (einzelne Zeichen
/// außerhalb von ASCII falten dort anders). Zwei solche Namen ergeben dann zwei Anhänge auf
/// derselben Datei; der zweite scheitert beim Anlegen seiner Zwischendatei oder überschreibt
/// sie, das Ziel bleibt aber bis `finish` unverändert.
fn schluessel(ziel: &Path) -> PathBuf {
    if cfg!(any(windows, target_os = "macos"))
        && let Some(s) = ziel.to_str()
    {
        return PathBuf::from(s.to_lowercase());
    }
    ziel.to_path_buf()
}

/// Schreibt nach dem Umbenennen nach `ziel` dessen Ordner fest (unter Unix gehört der neue Name
/// sonst nach einem Stromausfall nicht sicher dazu). Unter Windows nichts zu tun: NTFS führt die
/// Namensänderung im Journal, und ein Ordner lässt sich dort nicht so öffnen. Ein Fehler hier
/// wird nicht gemeldet: Das Ziel ist schon ersetzt, ein Fehler würde das Gegenteil behaupten.
pub(crate) fn ordner_festschreiben(ziel: &Path) {
    #[cfg(unix)]
    {
        let ordner = match ziel.parent() {
            Some(p) if !p.as_os_str().is_empty() => p,
            _ => Path::new("."),
        };
        if let Ok(dir) = File::open(ordner) {
            let _ = dir.sync_all();
        }
        ORDNER_SYNCS.with(|n| n.set(n.get() + 1));
    }
    #[cfg(not(unix))]
    let _ = ziel;
}

std::thread_local! {
    /// Zähler-Haken für Tests: Wie oft dieser Faden einen Ordner nach dem Umbenennen fest
    /// geschrieben hat ([`dir_syncs`]). Je Faden, damit gleichzeitige Tests sich nicht stören.
    static ORDNER_SYNCS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// Nur für Tests: wie oft der aufrufende Faden nach einem Umbenennen den Ordner des Ziels fest
/// geschrieben hat (unter Unix; sonst bleibt der Zähler stehen).
#[doc(hidden)]
pub fn dir_syncs() -> u64 {
    ORDNER_SYNCS.with(std::cell::Cell::get)
}

/// Fehler eines Dateizugriffs (ohne Pfad: das Plug-in erfährt den echten Pfad nicht).
fn failed(e: &std::io::Error) -> String {
    planora_i18n::tr!("plugin-file-failed", error = e.to_string())
}

impl Anhaenge {
    /// Anhänge eines Plug-ins an Dateien, die auch andere Plug-ins wählen können (Datei-Dialog,
    /// freigegebener Ordner): Die Zwischendatei heißt `<ziel>.<kennung>.planora-part`, so teilen
    /// zwei Plug-ins auf demselben Ziel nie eine Zwischendatei (E5-018). Die Kennung eines
    /// Plug-ins besteht nur aus `a-z`, `0-9`, `.` und `-`.
    pub fn mit_kennung(kennung: &str) -> Anhaenge {
        Anhaenge {
            offen: HashMap::new(),
            kennung: Some(kennung.to_string()),
        }
    }

    /// Die Zwischendatei zu `ziel` für diese Anhänge.
    pub fn part_for(&self, ziel: &Path) -> PathBuf {
        part_path_of(ziel, self.kennung.as_deref())
    }

    /// Hängt `bytes` an die Zwischendatei von `ziel` an; beim ersten Mal wird sie neu angelegt
    /// (ein Rest gleichen Namens, etwa nach einem Absturz, wird vorher entfernt). Liegt dort ein
    /// Verweis (symbolischer Link, Junction), lehnt es ab, ohne ihm zu folgen oder ihn zu
    /// entfernen: Das Programm legt nie einen an, er gehört jemand anderem. Höchstens
    /// [`MAX_APPEND_FILE`] insgesamt; ein abgelehntes erstes `append` legt nichts an.
    pub fn append(&mut self, ziel: &Path, bytes: &[u8]) -> Result<(), String> {
        self.append_als(ziel, bytes, None)
    }

    /// Wie [`Self::append`], begonnen oder fortgesetzt von `besitzer`. Einen Anhang eines
    /// anderen Besitzers setzt es nicht fort (Fehler „belegt“): sonst würden zwei Schreiber
    /// unbemerkt ineinander schreiben.
    pub fn append_als(
        &mut self,
        ziel: &Path,
        bytes: &[u8],
        besitzer: Besitzer,
    ) -> Result<(), String> {
        self.append_bis(ziel, bytes, MAX_APPEND_FILE, besitzer)
    }

    fn append_bis(
        &mut self,
        ziel: &Path,
        bytes: &[u8],
        max: u64,
        besitzer: Besitzer,
    ) -> Result<(), String> {
        use std::io::Write;
        check_size(bytes.len())?;
        self.eigen(ziel, besitzer)?;
        let key = schluessel(ziel);
        // Die Grenze vor dem Anlegen prüfen: ein abgelehntes erstes `append` hinterlässt so
        // weder Zwischendatei noch Anhang.
        let bisher = self.offen.get(&key).map_or(0, |a| a.len);
        let neu = bisher.saturating_add(bytes.len() as u64);
        if neu > max {
            return Err(planora_i18n::tr!(
                "plugin-file-append-too-large",
                max = (max >> 30).to_string()
            ));
        }
        if !self.offen.contains_key(&key) {
            let part = self.part_for(ziel);
            match std::fs::symlink_metadata(&part) {
                Ok(m) if m.file_type().is_symlink() => {
                    return Err(planora_i18n::tr!("plugin-folder-link"));
                }
                Ok(_) => std::fs::remove_file(&part).map_err(|e| failed(&e))?,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => return Err(failed(&e)),
            }
            let file = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&part)
                .map_err(|e| failed(&e))?;
            self.offen.insert(
                key.clone(),
                Anhang {
                    file: Some(file),
                    len: 0,
                    fest: false,
                    besitzer,
                    ziel: ziel.to_path_buf(),
                    part,
                },
            );
        }
        let a = self.offen.get_mut(&key).expect("eben angelegt");
        if a.file.is_none() && a.fest {
            // Nach gescheitertem Umbenennen: an die heile Zwischendatei weiter anhängen.
            let file = std::fs::OpenOptions::new()
                .append(true)
                .open(&a.part)
                .map_err(|e| failed(&e))?;
            a.file = Some(file);
            a.fest = false;
        }
        let Some(file) = a.file.as_mut() else {
            return Err(planora_i18n::tr!(
                "plugin-file-failed",
                error = NOT_APPENDING
            ));
        };
        match file.write_all(bytes) {
            Ok(()) => {
                a.len = neu;
                Ok(())
            }
            Err(e) => {
                // Die Zwischendatei ist jetzt unvollständig: nie zum Ziel machen.
                a.file = None;
                let _ = std::fs::remove_file(&a.part);
                Err(failed(&e))
            }
        }
    }

    /// Schreibt die Zwischendatei fest (`sync_all`) und ersetzt damit `ziel` atomar; unter Unix
    /// wird danach auch der Ordner fest geschrieben. Ohne vorheriges `append` der Fehler
    /// `not-appending`. Misslingt nur das Umbenennen (das Ziel ist etwa in einem anderen Programm
    /// offen), bleiben Zwischendatei und Anhang stehen: ein späteres `finish` versucht es erneut,
    /// `abort` oder das Ende der Instanz verwirft sie. Nach jedem anderen Fehler ist der Anhang
    /// beendet und die Zwischendatei gelöscht. Das Ziel bleibt bei jedem Fehler unverändert.
    pub fn finish(&mut self, ziel: &Path) -> Result<(), String> {
        self.finish_als(ziel, None)
    }

    /// Wie [`Self::finish`] für den Anhang von `besitzer` (ein fremder: Fehler „belegt“).
    pub fn finish_als(&mut self, ziel: &Path, besitzer: Besitzer) -> Result<(), String> {
        self.eigen(ziel, besitzer)?;
        let key = schluessel(ziel);
        let a = self
            .offen
            .remove(&key)
            .ok_or_else(|| NOT_APPENDING.to_string())?;
        let Anhang {
            file,
            len,
            fest,
            besitzer,
            ziel,
            part,
        } = a;
        match file {
            Some(file) => {
                if let Err(e) = file.sync_all() {
                    drop(file);
                    let _ = std::fs::remove_file(&part);
                    return Err(failed(&e));
                }
                // Unter Windows lässt sich eine offene Datei nicht umbenennen.
                drop(file);
            }
            None if fest => {}
            None => {
                let _ = std::fs::remove_file(&part);
                return Err(planora_i18n::tr!(
                    "plugin-file-failed",
                    error = NOT_APPENDING
                ));
            }
        }
        let mut last = None;
        for _ in 0..5 {
            match std::fs::rename(&part, &ziel) {
                Ok(()) => {
                    ordner_festschreiben(&ziel);
                    return Ok(());
                }
                Err(e) => last = Some(e),
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        // Die Zwischendatei ist heil: stehen lassen für einen neuen Versuch.
        self.offen.insert(
            key,
            Anhang {
                file: None,
                len,
                fest: true,
                besitzer,
                ziel,
                part,
            },
        );
        Err(last.map_or_else(|| NOT_APPENDING.to_string(), |e| failed(&e)))
    }

    /// Verwirft den Anhang an `ziel` und löscht seine Zwischendatei (ohne Anhang: nichts).
    pub fn abort(&mut self, ziel: &Path) {
        self.abort_key(&schluessel(ziel));
    }

    /// Wie [`Self::abort`] über den Schlüssel aus [`schluessel`].
    fn abort_key(&mut self, key: &Path) {
        if let Some(a) = self.offen.remove(key) {
            drop(a.file);
            let _ = std::fs::remove_file(&a.part);
        }
    }

    /// Wie [`Self::abort`] für den Anhang von `besitzer`; einen fremden lässt es stehen.
    pub fn abort_als(&mut self, ziel: &Path, besitzer: Besitzer) {
        if self.eigen(ziel, besitzer).is_ok() {
            self.abort(ziel);
        }
    }

    /// Verwirft alle offenen Anhänge des Jobs `job` (er ist zu Ende, gleich wie: fertig,
    /// abgebrochen, abgestürzt oder hart beendet).
    pub fn abort_owned(&mut self, job: u64) {
        let keys: Vec<PathBuf> = self
            .offen
            .iter()
            .filter(|(_, a)| a.besitzer == Some(job))
            .map(|(k, _)| k.clone())
            .collect();
        for k in keys {
            self.abort_key(&k);
        }
    }

    /// Fehler, wenn an `ziel` ein Anhang eines anderen Besitzers offen ist.
    fn eigen(&self, ziel: &Path, besitzer: Besitzer) -> Result<(), String> {
        match self.offen.get(&schluessel(ziel)) {
            Some(a) if a.besitzer != besitzer => Err(planora_i18n::tr!("plugin-file-append-busy")),
            _ => Ok(()),
        }
    }

    /// Verwirft alle Anhänge (die Instanz endet).
    pub fn abort_all(&mut self) {
        let keys: Vec<PathBuf> = self.offen.keys().cloned().collect();
        for k in keys {
            self.abort_key(&k);
        }
    }

    /// Verwirft alle Anhänge, deren Ziel `dir` ist oder darunter liegt (Löschen eines Ordners,
    /// Leeren des Zwischenspeichers).
    pub fn abort_under(&mut self, dir: &Path) {
        let dir = schluessel(dir);
        let keys: Vec<PathBuf> = self
            .offen
            .keys()
            .filter(|k| k.starts_with(&dir))
            .cloned()
            .collect();
        for k in keys {
            self.abort_key(&k);
        }
    }

    /// Bytes in allen offenen Zwischendateien.
    pub fn bytes_pending(&self) -> u64 {
        self.offen.values().map(|a| a.len).sum()
    }

    /// Ist ein Anhang an `ziel` offen?
    pub fn is_open(&self, ziel: &Path) -> bool {
        self.offen.contains_key(&schluessel(ziel))
    }
}

impl Drop for Anhaenge {
    fn drop(&mut self) {
        // Auch ohne geordnetes Ende bleibt keine Zwischendatei dieses Laufs liegen.
        self.abort_all();
    }
}

/// Die Größe der Datei `pfad` in Bytes.
pub fn size(pfad: &Path) -> Result<u64, String> {
    let m = std::fs::metadata(pfad).map_err(|e| failed(&e))?;
    Ok(m.len())
}

/// Liest höchstens `len` Bytes ab `offset` (`len` ≤ [`MAX_BYTES`](crate::services::MAX_BYTES)):
/// am Ende der Datei kürzer, dahinter leer.
pub fn read_at(pfad: &Path, offset: u64, len: u32) -> Result<Vec<u8>, String> {
    use std::io::{Read, Seek, SeekFrom};
    check_size(len as usize)?;
    let mut file = File::open(pfad).map_err(|e| failed(&e))?;
    let ende = file.metadata().map_err(|e| failed(&e))?.len();
    if offset >= ende {
        return Ok(Vec::new());
    }
    let n = (ende - offset).min(u64::from(len));
    file.seek(SeekFrom::Start(offset)).map_err(|e| failed(&e))?;
    let mut bytes = Vec::with_capacity(n as usize);
    file.take(n)
        .read_to_end(&mut bytes)
        .map_err(|e| failed(&e))?;
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::MAX_BYTES;

    fn ordner(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("planora-stuecke-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn namen(d: &Path) -> Vec<String> {
        let mut n: Vec<String> = std::fs::read_dir(d)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        n.sort();
        n
    }

    #[test]
    fn read_at_past_end_is_short_then_empty() {
        let d = ordner("lesen");
        let f = d.join("a.bin");
        std::fs::write(&f, b"0123456789").unwrap();
        assert_eq!(read_at(&f, 0, 4).unwrap(), b"0123");
        assert_eq!(read_at(&f, 8, 5).unwrap(), b"89");
        assert!(read_at(&f, 10, 5).unwrap().is_empty());
        assert!(read_at(&f, u64::MAX, 5).unwrap().is_empty());
        assert_eq!(size(&f).unwrap(), 10);
        assert!(read_at(&f, 0, MAX_BYTES as u32 + 1).is_err());
        assert!(read_at(&d.join("fehlt"), 0, 1).is_err());
    }

    #[test]
    fn append_then_finish_replaces_target_atomically() {
        let d = ordner("fertig");
        let ziel = d.join("z.txt");
        std::fs::write(&ziel, "alt").unwrap();
        let mut a = Anhaenge::default();
        a.append(&ziel, b"neu ").unwrap();
        a.append(&ziel, b"und mehr").unwrap();
        assert_eq!(a.bytes_pending(), 12);
        assert_eq!(std::fs::read(&ziel).unwrap(), b"alt");
        assert_eq!(namen(&d), ["z.txt", "z.txt.planora-part"]);
        a.finish(&ziel).unwrap();
        assert_eq!(std::fs::read(&ziel).unwrap(), b"neu und mehr");
        assert_eq!(namen(&d), ["z.txt"]);
        assert_eq!(a.bytes_pending(), 0);
        // Ein zweites `finish` hat nichts mehr offen.
        assert_eq!(a.finish(&ziel), Err("not-appending".to_string()));
    }

    #[test]
    fn finish_without_append_fails() {
        let d = ordner("ohne");
        let mut a = Anhaenge::default();
        assert_eq!(a.finish(&d.join("x")), Err("not-appending".to_string()));
        a.abort(&d.join("x"));
        assert!(namen(&d).is_empty());
    }

    #[test]
    fn abort_and_drop_remove_part() {
        let d = ordner("abbruch");
        let ziel = d.join("z.txt");
        let zwei = d.join("y.txt");
        std::fs::write(&ziel, "alt").unwrap();
        // Ein Rest aus einem früheren Lauf wird überschrieben.
        std::fs::write(part_path(&ziel), "rest aus dem absturz").unwrap();
        let mut a = Anhaenge::default();
        a.append(&ziel, b"x").unwrap();
        assert_eq!(std::fs::read(part_path(&ziel)).unwrap(), b"x");
        a.abort(&ziel);
        assert_eq!(namen(&d), ["z.txt"]);
        a.append(&ziel, b"a").unwrap();
        a.append(&zwei, b"b").unwrap();
        a.abort_all();
        assert_eq!(namen(&d), ["z.txt"]);
        a.append(&ziel, b"c").unwrap();
        drop(a);
        assert_eq!(namen(&d), ["z.txt"]);
        assert_eq!(std::fs::read(&ziel).unwrap(), b"alt");
    }

    #[test]
    fn append_is_capped() {
        let d = ordner("grenze");
        let ziel = d.join("z.bin");
        let mut a = Anhaenge::default();
        a.append_bis(&ziel, &[1; 6], 8, None).unwrap();
        assert!(a.append_bis(&ziel, &[2; 3], 8, None).is_err());
        // Der abgelehnte Teil ist nicht geschrieben; der Anhang bleibt gültig.
        a.append_bis(&ziel, &[3; 2], 8, None).unwrap();
        a.finish(&ziel).unwrap();
        assert_eq!(std::fs::read(&ziel).unwrap(), [1, 1, 1, 1, 1, 1, 3, 3]);
        assert_eq!(MAX_APPEND_FILE, 16 << 30);
        assert!(a.append(&ziel, &vec![0; MAX_BYTES + 1]).is_err());
        assert!(!part_path(&ziel).exists());
    }

    /// E5-015: Ein abgelehntes erstes `append` legt keine Zwischendatei an und lässt keinen
    /// Anhang offen (ein `finish` danach machte sonst eine leere Datei zum Ziel).
    #[test]
    fn rejected_first_append_leaves_no_part() {
        let d = ordner("abgelehnt");
        let ziel = d.join("z.bin");
        std::fs::write(&ziel, "alt").unwrap();
        let mut a = Anhaenge::default();
        assert!(a.append_bis(&ziel, &[1; 9], 8, None).is_err());
        assert!(!a.is_open(&ziel));
        assert_eq!(namen(&d), ["z.bin"]);
        assert_eq!(a.finish(&ziel), Err("not-appending".to_string()));
        assert_eq!(std::fs::read(&ziel).unwrap(), b"alt");
    }

    #[test]
    fn owner_end_drops_only_its_own_appends() {
        let d = ordner("besitzer");
        let job = d.join("job.bin");
        let haupt = d.join("haupt.bin");
        let mut a = Anhaenge::default();
        a.append_als(&job, b"halb", Some(7)).unwrap();
        a.append_als(&haupt, b"ganz", None).unwrap();
        // Ein anderer Besitzer setzt einen fremden Anhang weder fort noch schließt er ihn ab.
        assert!(a.append_als(&job, b"x", None).is_err());
        assert!(a.append_als(&job, b"x", Some(8)).is_err());
        assert!(a.finish_als(&job, None).is_err());
        a.abort_als(&job, Some(8));
        assert!(a.is_open(&job));
        // Endet der Job 7, verfällt nur sein Anhang.
        a.abort_owned(7);
        assert!(!a.is_open(&job));
        assert!(!part_path(&job).exists());
        assert!(a.is_open(&haupt));
        assert_eq!(a.bytes_pending(), 4);
        // Das nächste `append` beginnt neu und setzt die halbe Datei nicht fort.
        a.append_als(&job, b"neu", None).unwrap();
        a.finish(&job).unwrap();
        assert_eq!(std::fs::read(&job).unwrap(), b"neu");
        a.finish(&haupt).unwrap();
        assert_eq!(std::fs::read(&haupt).unwrap(), b"ganz");
    }

    #[test]
    fn failed_rename_keeps_part_for_retry() {
        let d = ordner("umbenennen");
        let ziel = d.join("z.bin");
        let mut a = Anhaenge::default();
        a.append(&ziel, b"teil eins ").unwrap();
        // Ein Ordner (nicht leer) am Ziel: das Umbenennen scheitert auf jedem System.
        std::fs::create_dir_all(ziel.join("drin")).unwrap();
        assert!(a.finish(&ziel).is_err());
        assert!(a.is_open(&ziel));
        assert!(part_path(&ziel).exists());
        assert_eq!(a.bytes_pending(), 10);
        // Weiter anhängen geht, ein späteres `finish` gelingt.
        a.append(&ziel, b"teil zwei").unwrap();
        std::fs::remove_dir_all(&ziel).unwrap();
        a.finish(&ziel).unwrap();
        assert_eq!(std::fs::read(&ziel).unwrap(), b"teil eins teil zwei");
        assert!(!part_path(&ziel).exists());
        assert_eq!(a.bytes_pending(), 0);
    }
}
