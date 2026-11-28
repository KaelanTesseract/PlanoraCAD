//! Dateien in Stücken (Vertrag 0.5): `read-at` liest einen Ausschnitt, `append` schreibt in eine
//! Zwischendatei `<ziel>.planora-part` neben dem Ziel, `finish` ersetzt das Ziel atomar
//! (umbenennen), `abort` und das Ende der Instanz löschen die Zwischendatei. Bis `finish` bleibt
//! das Ziel unverändert. Genutzt von `files`, `folder` und dem eigenen Datenordner.

use crate::services::check_size;
use std::collections::HashMap;
use std::fs::File;
use std::path::{Path, PathBuf};

/// Größte Datei aus `append` (16 GiB).
pub const MAX_APPEND_FILE: u64 = 16 << 30;
/// Endung der Zwischendatei neben dem Ziel.
pub const PART_SUFFIX: &str = ".planora-part";

/// Feste Kennung: `finish` ohne vorheriges `append`.
const NOT_APPENDING: &str = "not-appending";

/// Eine offene Zwischendatei.
struct Anhang {
    /// `None`, nachdem ein Schreiben misslang: weitere `append`/`finish` scheitern bis `abort`.
    file: Option<File>,
    /// Bisher geschriebene Bytes.
    len: u64,
}

/// Offene Zwischendateien einer Instanz, Schlüssel = endgültiges Ziel.
#[derive(Default)]
pub struct Anhaenge {
    offen: HashMap<PathBuf, Anhang>,
}

/// Der Pfad der Zwischendatei zu `ziel`.
pub fn part_path(ziel: &Path) -> PathBuf {
    let mut p = ziel.as_os_str().to_owned();
    p.push(PART_SUFFIX);
    PathBuf::from(p)
}

/// Fehler eines Dateizugriffs (ohne Pfad: das Plug-in erfährt den echten Pfad nicht).
fn failed(e: &std::io::Error) -> String {
    planora_i18n::tr!("plugin-file-failed", error = e.to_string())
}

impl Anhaenge {
    /// Hängt `bytes` an die Zwischendatei von `ziel` an; beim ersten Mal wird sie neu angelegt
    /// (ein Rest gleichen Namens, etwa nach einem Absturz, wird vorher entfernt – auch ein
    /// Verweis, ohne ihm zu folgen). Höchstens [`MAX_APPEND_FILE`] insgesamt.
    pub fn append(&mut self, ziel: &Path, bytes: &[u8]) -> Result<(), String> {
        self.append_bis(ziel, bytes, MAX_APPEND_FILE)
    }

    fn append_bis(&mut self, ziel: &Path, bytes: &[u8], max: u64) -> Result<(), String> {
        use std::io::Write;
        check_size(bytes.len())?;
        if !self.offen.contains_key(ziel) {
            let part = part_path(ziel);
            match std::fs::remove_file(&part) {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => return Err(failed(&e)),
            }
            let file = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&part)
                .map_err(|e| failed(&e))?;
            self.offen.insert(
                ziel.to_path_buf(),
                Anhang {
                    file: Some(file),
                    len: 0,
                },
            );
        }
        let a = self.offen.get_mut(ziel).expect("eben angelegt");
        let Some(file) = a.file.as_mut() else {
            return Err(planora_i18n::tr!(
                "plugin-file-failed",
                error = NOT_APPENDING
            ));
        };
        let neu = a.len.saturating_add(bytes.len() as u64);
        if neu > max {
            return Err(planora_i18n::tr!(
                "plugin-file-append-too-large",
                max = (max >> 30).to_string()
            ));
        }
        match file.write_all(bytes) {
            Ok(()) => {
                a.len = neu;
                Ok(())
            }
            Err(e) => {
                // Die Zwischendatei ist jetzt unvollständig: nie zum Ziel machen.
                a.file = None;
                let _ = std::fs::remove_file(part_path(ziel));
                Err(failed(&e))
            }
        }
    }

    /// Schreibt die Zwischendatei fest (`sync_all`) und ersetzt damit `ziel` atomar. Ohne
    /// vorheriges `append` der Fehler `not-appending`. Danach ist der Anhang in jedem Fall
    /// beendet (nach einem Fehler ist die Zwischendatei gelöscht, das Ziel unverändert).
    pub fn finish(&mut self, ziel: &Path) -> Result<(), String> {
        let a = self
            .offen
            .remove(ziel)
            .ok_or_else(|| NOT_APPENDING.to_string())?;
        let part = part_path(ziel);
        let Some(file) = a.file else {
            let _ = std::fs::remove_file(&part);
            return Err(planora_i18n::tr!(
                "plugin-file-failed",
                error = NOT_APPENDING
            ));
        };
        if let Err(e) = file.sync_all() {
            drop(file);
            let _ = std::fs::remove_file(&part);
            return Err(failed(&e));
        }
        // Unter Windows lässt sich eine offene Datei nicht umbenennen.
        drop(file);
        let mut last = None;
        for _ in 0..5 {
            match std::fs::rename(&part, ziel) {
                Ok(()) => return Ok(()),
                Err(e) => last = Some(e),
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        let _ = std::fs::remove_file(&part);
        Err(last.map_or_else(|| NOT_APPENDING.to_string(), |e| failed(&e)))
    }

    /// Verwirft den Anhang an `ziel` und löscht seine Zwischendatei (ohne Anhang: nichts).
    pub fn abort(&mut self, ziel: &Path) {
        if let Some(a) = self.offen.remove(ziel) {
            drop(a.file);
            let _ = std::fs::remove_file(part_path(ziel));
        }
    }

    /// Verwirft alle Anhänge (die Instanz endet).
    pub fn abort_all(&mut self) {
        let ziele: Vec<PathBuf> = self.offen.keys().cloned().collect();
        for z in ziele {
            self.abort(&z);
        }
    }

    /// Verwirft alle Anhänge, deren Ziel `dir` ist oder darunter liegt (Löschen eines Ordners,
    /// Leeren des Zwischenspeichers).
    pub fn abort_under(&mut self, dir: &Path) {
        let ziele: Vec<PathBuf> = self
            .offen
            .keys()
            .filter(|z| z.starts_with(dir))
            .cloned()
            .collect();
        for z in ziele {
            self.abort(&z);
        }
    }

    /// Bytes in allen offenen Zwischendateien.
    pub fn bytes_pending(&self) -> u64 {
        self.offen.values().map(|a| a.len).sum()
    }

    /// Ist ein Anhang an `ziel` offen?
    pub fn is_open(&self, ziel: &Path) -> bool {
        self.offen.contains_key(ziel)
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
        a.append_bis(&ziel, &[1; 6], 8).unwrap();
        assert!(a.append_bis(&ziel, &[2; 3], 8).is_err());
        // Der abgelehnte Teil ist nicht geschrieben; der Anhang bleibt gültig.
        a.append_bis(&ziel, &[3; 2], 8).unwrap();
        a.finish(&ziel).unwrap();
        assert_eq!(std::fs::read(&ziel).unwrap(), [1, 1, 1, 1, 1, 1, 3, 3]);
        assert_eq!(MAX_APPEND_FILE, 16 << 30);
        assert!(a.append(&ziel, &vec![0; MAX_BYTES + 1]).is_err());
        assert!(!part_path(&ziel).exists());
    }
}
