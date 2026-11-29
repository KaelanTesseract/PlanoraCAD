//! Kleiner ZIP-Leser für Pakete und Downloads: liest das Inhaltsverzeichnis am Ende der Datei
//! und entpackt gewählte Einträge (gespeichert oder deflate, über `miniz_oxide`). Kein ZIP64,
//! keine Verschlüsselung.
//!
//! Schutz vor präparierten Dateien: höchstens [`ZipReadLimits::max_entries`] Einträge, jeder
//! Eintrag höchstens [`ZipReadLimits::max_entry`] Bytes, alle zusammen höchstens
//! [`ZipReadLimits::max_total`]; jeder Eintrag wird höchstens bis zu seiner angegebenen Größe
//! entpackt (eine Dekompressionsbombe, die mehr liefert, als sie angibt, bricht ab) und über
//! seine CRC32 geprüft. Namen mit `..`, absolute Pfade und Laufwerksbuchstaben werden abgelehnt.

use crate::code::Coded;
use std::fmt;

/// Grenzen beim Lesen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ZipReadLimits {
    /// Höchstzahl der Einträge.
    pub max_entries: usize,
    /// Größte einzelne Datei (entpackt).
    pub max_entry: u64,
    /// Höchstens so viele Bytes werden insgesamt entpackt.
    pub max_total: u64,
}

/// Warum eine ZIP-Datei nicht gelesen wurde (feste Kennung und Werte, siehe [`Coded`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ZipReadError {
    BadZip,
    Zip64,
    TooManyEntries { max: usize },
    TooLarge { max_mib: u64 },
    UnsafePath(String),
    Encrypted(String),
    Method { name: String, method: u16 },
}

impl Coded for ZipReadError {
    fn code(&self) -> &'static str {
        match self {
            ZipReadError::BadZip => "zip-read-bad",
            ZipReadError::Zip64 => "zip-read-zip64",
            ZipReadError::TooManyEntries { .. } => "zip-read-too-many",
            ZipReadError::TooLarge { .. } => "zip-read-too-large",
            ZipReadError::UnsafePath(_) => "zip-read-unsafe-path",
            ZipReadError::Encrypted(_) => "zip-read-encrypted",
            ZipReadError::Method { .. } => "zip-read-method",
        }
    }

    fn args(&self) -> Vec<(&'static str, String)> {
        match self {
            ZipReadError::BadZip | ZipReadError::Zip64 => Vec::new(),
            ZipReadError::TooManyEntries { max } => vec![("max", max.to_string())],
            ZipReadError::TooLarge { max_mib } => vec![("max_mib", max_mib.to_string())],
            ZipReadError::UnsafePath(name) | ZipReadError::Encrypted(name) => {
                vec![("name", name.clone())]
            }
            ZipReadError::Method { name, method } => {
                vec![("name", name.clone()), ("method", method.to_string())]
            }
        }
    }
}

/// Nur fürs Protokoll (Kennung und Werte); Nutzer sehen den übersetzten Text.
impl fmt::Display for ZipReadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        crate::code::log_form(self, f)
    }
}

impl std::error::Error for ZipReadError {}

const EOCD_SIG: u32 = 0x0605_4b50;
const CENTRAL_SIG: u32 = 0x0201_4b50;
const LOCAL_SIG: u32 = 0x0403_4b50;
const EOCD_LEN: usize = 22;
const CENTRAL_LEN: usize = 46;
const LOCAL_LEN: usize = 30;

/// Ein Eintrag des Inhaltsverzeichnisses.
#[derive(Clone, Debug)]
struct ZipEntry {
    /// Name mit `/` als Trenner.
    name: String,
    method: u16,
    flags: u16,
    crc: u32,
    packed: u64,
    size: u64,
    local: u64,
}

/// Eine geöffnete ZIP-Datei (ganz im Speicher; die Dateigröße ist vorher begrenzt).
pub struct ZipRead<'a> {
    data: &'a [u8],
    entries: Vec<ZipEntry>,
    /// Bisher entpackte Bytes (für die Gesamtgrenze).
    unpacked: u64,
    /// Grenzen (Einzel- und Gesamtgröße).
    max_entry: u64,
    max_total: u64,
    /// Der Eintrag, den `open_except` von den Grenzen ausnimmt; nur ihn liest
    /// `read_outside_budget`.
    except: Option<String>,
}

fn u16_at(d: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(d.get(at..at + 2)?.try_into().ok()?))
}

fn u32_at(d: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(d.get(at..at + 4)?.try_into().ok()?))
}

/// Ist der Name ein sicherer, relativer Pfad (kein `..`, nicht absolut, kein Laufwerk)?
fn safe_name(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('/')
        && !name.contains(':')
        && !name.contains('\0')
        && name.split('/').all(|part| part != "..")
}

impl<'a> ZipRead<'a> {
    /// Liest das Inhaltsverzeichnis und prüft Zahl, Namen und angegebene Größen.
    pub fn open(data: &'a [u8], limits: &ZipReadLimits) -> Result<ZipRead<'a>, ZipReadError> {
        Self::open_except(data, limits, None)
    }

    /// Wie [`ZipRead::open`], aber der Eintrag namens `except` zählt nicht zur Einzel- und
    /// Gesamtgrenze der angegebenen Größen. Er wird dadurch nicht entpackt: `read` lehnt ihn ab,
    /// wenn er über die Grenzen geht; wer ihn lesen will, prüft vorher `size`. Alle anderen
    /// Einträge behalten die Grenzen unverändert.
    pub fn open_except(
        data: &'a [u8],
        limits: &ZipReadLimits,
        except: Option<&str>,
    ) -> Result<ZipRead<'a>, ZipReadError> {
        let bad = || ZipReadError::BadZip;
        if data.len() < EOCD_LEN {
            return Err(bad());
        }
        // Ende des Inhaltsverzeichnisses: höchstens 64 KiB Kommentar dahinter.
        let lowest = data.len().saturating_sub(EOCD_LEN + u16::MAX as usize);
        let eocd = (lowest..=data.len() - EOCD_LEN)
            .rev()
            .find(|&i| u32_at(data, i) == Some(EOCD_SIG))
            .ok_or_else(bad)?;
        let count = u16_at(data, eocd + 10).ok_or_else(bad)? as usize;
        let dir_len = u32_at(data, eocd + 12).ok_or_else(bad)? as usize;
        let dir_at = u32_at(data, eocd + 16).ok_or_else(bad)? as usize;
        if count == u16::MAX as usize || dir_at == u32::MAX as usize {
            // ZIP64: für Bauteil-Downloads nie nötig.
            return Err(ZipReadError::Zip64);
        }
        if count > limits.max_entries {
            return Err(ZipReadError::TooManyEntries {
                max: limits.max_entries,
            });
        }
        let dir = data
            .get(dir_at..dir_at.checked_add(dir_len).ok_or_else(bad)?)
            .ok_or_else(bad)?;
        let mut entries = Vec::with_capacity(count);
        let mut pos = 0usize;
        let mut declared = 0u64;
        for _ in 0..count {
            if u32_at(dir, pos) != Some(CENTRAL_SIG) {
                return Err(bad());
            }
            let field16 = |off: usize| u16_at(dir, pos + off).ok_or_else(bad);
            let field32 = |off: usize| u32_at(dir, pos + off).ok_or_else(bad);
            let flags = field16(8)?;
            let method = field16(10)?;
            let crc = field32(16)?;
            let packed = field32(20)? as u64;
            let size = field32(24)? as u64;
            let name_len = field16(28)? as usize;
            let extra_len = field16(30)? as usize;
            let comment_len = field16(32)? as usize;
            let local = field32(42)? as u64;
            let start = pos + CENTRAL_LEN;
            let raw = dir.get(start..start + name_len).ok_or_else(bad)?;
            let name = String::from_utf8_lossy(raw).replace('\\', "/");
            if !safe_name(&name) {
                return Err(ZipReadError::UnsafePath(name));
            }
            if packed == u32::MAX as u64 || size == u32::MAX as u64 || local == u32::MAX as u64 {
                return Err(ZipReadError::Zip64);
            }
            if except == Some(name.as_str()) {
                entries.push(ZipEntry {
                    name,
                    method,
                    flags,
                    crc,
                    packed,
                    size,
                    local,
                });
                pos = start + name_len + extra_len + comment_len;
                continue;
            }
            declared = declared.saturating_add(size);
            if size > limits.max_entry {
                return Err(ZipReadError::TooLarge {
                    max_mib: limits.max_entry >> 20,
                });
            }
            if declared > limits.max_total {
                return Err(ZipReadError::TooLarge {
                    max_mib: limits.max_total >> 20,
                });
            }
            entries.push(ZipEntry {
                name,
                method,
                flags,
                crc,
                packed,
                size,
                local,
            });
            pos = start + name_len + extra_len + comment_len;
        }
        Ok(ZipRead {
            data,
            entries,
            unpacked: 0,
            max_entry: limits.max_entry,
            max_total: limits.max_total,
            except: except.map(str::to_string),
        })
    }

    /// Zahl der Einträge.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Ob das Inhaltsverzeichnis leer ist.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Name des Eintrags `i` (mit `/` als Trenner); Verzeichnisse enden auf `/`.
    ///
    /// # Panics
    /// Wenn `i >= len()`.
    pub fn name(&self, i: usize) -> &str {
        &self.entries[i].name
    }

    /// Entpackte Größe des Eintrags `i` laut Inhaltsverzeichnis.
    ///
    /// # Panics
    /// Wenn `i >= len()`.
    pub fn size(&self, i: usize) -> u64 {
        self.entries[i].size
    }

    /// Bisher entpackte Bytes.
    pub fn unpacked(&self) -> u64 {
        self.unpacked
    }

    /// Entpackt den Eintrag `i`: höchstens bis zur angegebenen Größe und innerhalb der
    /// Gesamtgrenze; Größe und CRC32 müssen stimmen.
    pub fn read(&mut self, i: usize) -> Result<Vec<u8>, ZipReadError> {
        self.read_inner(i, None)
    }

    /// Entpackt den Eintrag `i` bis höchstens `max` Bytes, ohne ihn auf die Gesamtgrenze zu
    /// buchen und ohne die Einzelgrenze der anderen Einträge: Das Budget der übrigen Einträge
    /// bleibt unberührt, ganz gleich in welcher Reihenfolge gelesen wird. Größe und CRC32 müssen
    /// stimmen; ein größerer oder gelogener Eintrag bricht mit `TooLarge` ab. Nur der Eintrag, den
    /// [`ZipRead::open_except`] ausgenommen hat, lässt sich so lesen; jeder andere gibt `BadZip`.
    pub(crate) fn read_outside_budget(
        &mut self,
        i: usize,
        max: u64,
    ) -> Result<Vec<u8>, ZipReadError> {
        let ausgenommen = self
            .entries
            .get(i)
            .is_some_and(|e| self.except.as_deref() == Some(e.name.as_str()));
        if !ausgenommen {
            return Err(ZipReadError::BadZip);
        }
        self.read_inner(i, Some(max))
    }

    fn read_inner(&mut self, i: usize, outside: Option<u64>) -> Result<Vec<u8>, ZipReadError> {
        let bad = || ZipReadError::BadZip;
        let e = self.entries.get(i).ok_or_else(bad)?.clone();
        if e.flags & 1 != 0 {
            return Err(ZipReadError::Encrypted(e.name));
        }
        let at = usize::try_from(e.local).map_err(|_| bad())?;
        if u32_at(self.data, at) != Some(LOCAL_SIG) {
            return Err(bad());
        }
        let name_len = u16_at(self.data, at + 26).ok_or_else(bad)? as usize;
        let extra_len = u16_at(self.data, at + 28).ok_or_else(bad)? as usize;
        let start = at + LOCAL_LEN + name_len + extra_len;
        let end = start
            .checked_add(usize::try_from(e.packed).map_err(|_| bad())?)
            .ok_or_else(bad)?;
        let packed = self.data.get(start..end).ok_or_else(bad)?;
        let budget = self.max_total.saturating_sub(self.unpacked);
        let max_mib = match outside {
            Some(max) => max >> 20,
            None => self.max_total >> 20,
        };
        let too_large = || ZipReadError::TooLarge { max_mib };
        let over = match outside {
            Some(max) => e.size > max,
            None => e.size > self.max_entry || e.size > budget,
        };
        if over {
            return Err(too_large());
        }
        let out = match e.method {
            0 => packed.to_vec(),
            8 => {
                // Ein Byte mehr als angegeben erlaubt: kommt es, lügt die Angabe (Bombe).
                let limit = usize::try_from(e.size)
                    .map_err(|_| bad())?
                    .saturating_add(1);
                miniz_oxide::inflate::decompress_to_vec_with_limit(packed, limit).map_err(
                    |err| match err.status {
                        miniz_oxide::inflate::TINFLStatus::HasMoreOutput => too_large(),
                        _ => bad(),
                    },
                )?
            }
            m => {
                return Err(ZipReadError::Method {
                    name: e.name,
                    method: m,
                });
            }
        };
        if out.len() as u64 != e.size {
            return Err(if out.len() as u64 > e.size {
                too_large()
            } else {
                bad()
            });
        }
        if crc32(&out) != e.crc {
            return Err(bad());
        }
        if outside.is_none() {
            self.unpacked += out.len() as u64;
        }
        Ok(out)
    }
}

/// Erzeugerpolynom der CRC-32 nach IEEE 802.3 (wie ZIP), bitweise gespiegelt.
const CRC_POLY: u32 = 0xEDB8_8320;
const CRC_TABLE: [u32; 256] = crc_table();

const fn crc_table() -> [u32; 256] {
    let mut table = [0u32; 256];
    let mut i = 0;
    while i < 256 {
        let mut c = i as u32;
        let mut k = 0;
        while k < 8 {
            c = if c & 1 != 0 {
                CRC_POLY ^ (c >> 1)
            } else {
                c >> 1
            };
            k += 1;
        }
        table[i] = c;
        i += 1;
    }
    table
}

/// CRC-32 eines Bytefelds (wie in ZIP).
pub fn crc32(bytes: &[u8]) -> u32 {
    let mut c = u32::MAX;
    for &b in bytes {
        c = CRC_TABLE[((c ^ u32::from(b)) & 0xFF) as usize] ^ (c >> 8);
    }
    !c
}

/// 1.1.1980 im DOS-Format (Jahr 0 ab 1980, Monat 1, Tag 1).
const DOS_DATE: u16 = (1 << 5) | 1;

/// Packt Einträge zu einer ZIP-Datei: deflate über `miniz_oxide`, feste Zeit 1.1.1980 00:00, die
/// Einträge in der übergebenen Reihenfolge, ohne ZIP64. Gleiche Eingabe gibt gleiche Bytes. Das
/// ist der Schreiber für `cargo planora pack` und für Tests.
///
/// # Panics
/// Bei mehr als 65535 Einträgen, Namen über 65535 Bytes oder Paketen über 4 GiB (das ZIP-Format
/// ohne ZIP64 kann sie nicht fassen).
//
// Warum ein eigener Schreiber und nicht `planora_exchange::ZipWriter`: `planora-exchange` steht
// unter der GPL und hängt an `planora-i18n`; diese Crate soll ohne Programm-Quellcode bauen und
// nur freizügige Abhängigkeiten haben.
pub fn write_zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
    assert!(entries.len() <= usize::from(u16::MAX), "zu viele Einträge");
    let mut out = Vec::new();
    let mut central = Vec::new();
    for (name, data) in entries {
        let name_len = u16::try_from(name.len()).expect("Name zu lang");
        let packed = miniz_oxide::deflate::compress_to_vec(data, 6);
        let crc = crc32(data);
        let offset = u32::try_from(out.len()).expect("Paket zu groß");
        let size = u32::try_from(data.len()).expect("Eintrag zu groß");
        let packed_len = u32::try_from(packed.len()).expect("Eintrag zu groß");
        let head = |signature: u32, is_central: bool| {
            let mut h = Vec::new();
            h.extend_from_slice(&signature.to_le_bytes());
            if is_central {
                h.extend_from_slice(&20u16.to_le_bytes()); // erzeugt mit Version
            }
            h.extend_from_slice(&20u16.to_le_bytes()); // nötige Version
            h.extend_from_slice(&0u16.to_le_bytes()); // Flags
            h.extend_from_slice(&8u16.to_le_bytes()); // Methode deflate
            h.extend_from_slice(&0u16.to_le_bytes()); // Zeit 00:00
            h.extend_from_slice(&DOS_DATE.to_le_bytes());
            h.extend_from_slice(&crc.to_le_bytes());
            h.extend_from_slice(&packed_len.to_le_bytes());
            h.extend_from_slice(&size.to_le_bytes());
            h.extend_from_slice(&name_len.to_le_bytes());
            h.extend_from_slice(&0u16.to_le_bytes()); // Zusatzfeld
            if is_central {
                h.extend_from_slice(&[0u8; 6]); // Kommentar, Datei-Nr., innere Attribute
                h.extend_from_slice(&0u32.to_le_bytes()); // äußere Attribute
                h.extend_from_slice(&offset.to_le_bytes());
            }
            h.extend_from_slice(name.as_bytes());
            h
        };
        out.extend(head(LOCAL_SIG, false));
        out.extend(&packed);
        central.extend(head(CENTRAL_SIG, true));
    }
    let dir_at = u32::try_from(out.len()).expect("Paket zu groß");
    let count = entries.len() as u16;
    out.extend(&central);
    out.extend_from_slice(&EOCD_SIG.to_le_bytes());
    out.extend_from_slice(&[0u8; 4]); // Datenträgernummern
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(
        &u32::try_from(central.len())
            .expect("Paket zu groß")
            .to_le_bytes(),
    );
    out.extend_from_slice(&dir_at.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes()); // Kommentar
    out
}

#[cfg(test)]
mod tests {
    use super::{ZipRead, ZipReadError, ZipReadLimits, safe_name, write_zip};

    #[test]
    fn ausserhalb_des_budgets_nur_der_ausgenommene_eintrag() {
        let zip = write_zip(&[("a.txt", b"aaa".as_slice()), ("b.txt", b"bb".as_slice())]);
        let limits = ZipReadLimits {
            max_entries: 10,
            max_entry: 100,
            max_total: 100,
        };
        let mut r = ZipRead::open_except(&zip, &limits, Some("b.txt")).unwrap();
        assert_eq!(r.read_outside_budget(0, 100), Err(ZipReadError::BadZip));
        assert_eq!(r.read_outside_budget(1, 100).unwrap(), b"bb");
        let mut ohne = ZipRead::open(&zip, &limits).unwrap();
        assert_eq!(ohne.read_outside_budget(1, 100), Err(ZipReadError::BadZip));
        assert_eq!(ohne.read(1).unwrap(), b"bb");
    }

    #[test]
    fn unsafe_names_are_rejected() {
        assert!(safe_name("languages/de.ftl"));
        assert!(safe_name("a..b/c.svg"));
        assert!(!safe_name("../evil"));
        assert!(!safe_name("a/../../evil"));
        assert!(!safe_name("/etc/passwd"));
        assert!(!safe_name("C:/Windows/x"));
        assert!(!safe_name(""));
    }
}
