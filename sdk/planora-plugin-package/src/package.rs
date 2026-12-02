//! Ein Plug-in-Paket (ZIP): `plugin.toml`, `plugin.wasm`, `languages/<id>.ftl`,
//! `icons/<name>`, `signature`. Gelesen wird mit den Grenzen des ZIP-Lesers; unbekannte Einträge
//! werden übergangen.

use crate::code::Coded;
use crate::license_list::{LICENSES_NAME, Licenses, MAX_LICENSES};
use crate::licenses::{CODE_LICENSES_BAD, CODE_LICENSES_TOO_LARGE};
use crate::manifest::{Manifest, ManifestError};
use crate::zip::{ZipRead, ZipReadError, ZipReadLimits, write_zip};
use std::collections::BTreeMap;
use std::io;
use std::path::Path;

/// Größe eines Pakets (die ZIP-Datei selbst und alle Einträge zusammen entpackt).
pub const MAX_PACKAGE: u64 = 64 << 20;
/// Größe von `plugin.wasm` (und jedes anderen Eintrags) entpackt.
pub const MAX_WASM: u64 = 32 << 20;
/// Höchstzahl der Einträge einer Paketdatei.
pub const MAX_ENTRIES: usize = 1000;

const MANIFEST_NAME: &str = "plugin.toml";
const WASM_NAME: &str = "plugin.wasm";
const SIGNATURE_NAME: &str = "signature";
const LANGUAGES_DIR: &str = "languages/";
const ICONS_DIR: &str = "icons/";

/// Ob das Paket eine Signatur mitbringt (geprüft wird sie erst später).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Signature {
    None,
    Present,
}

/// Warum ein Paket nicht gelesen wurde. `Manifest` und `Zip` reichen Kennung und Werte des
/// inneren Fehlers durch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PackageError {
    TooLarge,
    Zip(ZipReadError),
    Missing(String),
    Manifest(ManifestError),
    NotUtf8(String),
    /// `licenses.toml` ist kein gültiges TOML (Wert: die Meldung). Blockiert nie das Laden:
    /// kommt nur in [`Licenses::Broken`] vor und aus `write_package`.
    LicensesBad(String),
    /// `licenses.toml` ist größer als [`MAX_LICENSES`].
    LicensesTooLarge,
    /// Ein bekannter Eintrag (`plugin.toml`, `plugin.wasm`, `signature`, `licenses.toml`, eine
    /// Sprachdatei oder ein Symbol) steht mehrmals im Paket. Welcher gälte, wäre Zufall des
    /// Packers, darum wird das Paket abgelehnt.
    Duplicate {
        name: String,
    },
}

impl From<ZipReadError> for PackageError {
    fn from(e: ZipReadError) -> Self {
        PackageError::Zip(e)
    }
}

impl From<ManifestError> for PackageError {
    fn from(e: ManifestError) -> Self {
        PackageError::Manifest(e)
    }
}

impl Coded for PackageError {
    fn code(&self) -> &'static str {
        match self {
            PackageError::TooLarge => "package-too-large",
            PackageError::Zip(e) => e.code(),
            PackageError::Missing(_) => "package-missing",
            PackageError::Manifest(e) => e.code(),
            PackageError::NotUtf8(_) => "package-not-utf8",
            PackageError::LicensesBad(_) => CODE_LICENSES_BAD,
            PackageError::LicensesTooLarge => CODE_LICENSES_TOO_LARGE,
            PackageError::Duplicate { .. } => "duplicate-entry",
        }
    }

    fn args(&self) -> Vec<(&'static str, String)> {
        match self {
            PackageError::TooLarge => vec![("max_mib", (MAX_PACKAGE >> 20).to_string())],
            PackageError::Zip(e) => e.args(),
            PackageError::Missing(file) | PackageError::NotUtf8(file) => {
                vec![("file", file.clone())]
            }
            PackageError::Manifest(e) => e.args(),
            PackageError::LicensesBad(error) => vec![("error", error.clone())],
            PackageError::LicensesTooLarge => vec![("max_mib", (MAX_LICENSES >> 20).to_string())],
            PackageError::Duplicate { name } => vec![("name", name.clone())],
        }
    }
}

/// Nur fürs Protokoll (Kennung und Werte); Nutzer sehen den übersetzten Text.
impl std::fmt::Display for PackageError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        crate::code::log_form(self, f)
    }
}

impl std::error::Error for PackageError {}

/// Der Inhalt eines gelesenen Pakets.
#[derive(Clone, Debug)]
pub struct Package {
    pub manifest: Manifest,
    pub wasm: Vec<u8>,
    /// Sprach-Id → Text der Fluent-Datei.
    pub languages: BTreeMap<String, String>,
    /// Dateiname → Inhalt.
    pub icons: BTreeMap<String, Vec<u8>>,
    pub signature: Signature,
    /// Die Lizenzliste (`licenses.toml`); ein Fehler darin lässt das Paket trotzdem lesen.
    pub licenses: Licenses,
    /// Urtext von `plugin.toml` und Inhalt von `signature` fürs Auspacken.
    manifest_text: String,
    signature_bytes: Vec<u8>,
    /// Text von `licenses.toml`, nur wenn die Liste gelesen werden konnte.
    licenses_text: Option<String>,
}

/// Die Dateien eines Plug-ins, aus denen `write_package` ein Paket macht.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PluginFiles {
    /// Text von `plugin.toml`.
    pub manifest_text: String,
    pub wasm: Vec<u8>,
    /// Sprach-Id → Text der Fluent-Datei.
    pub languages: BTreeMap<String, String>,
    /// Dateiname → Inhalt.
    pub icons: BTreeMap<String, Vec<u8>>,
    /// Text von `licenses.toml`.
    pub licenses: Option<String>,
}

/// Packt die Dateien eines Plug-ins zu einem Paket (ZIP): `plugin.toml`, `plugin.wasm`,
/// `languages/*`, `icons/*`, `licenses.toml` in dieser Reihenfolge. Gleiche Eingabe gibt gleiche
/// Bytes. Geprüft wird wie beim Lesen: das Manifest muss stimmen, `plugin.wasm` und das Paket
/// dürfen die Grenzen nicht überschreiten, und die Lizenzliste muss lesbar sein.
pub fn write_package(files: &PluginFiles) -> Result<Vec<u8>, PackageError> {
    Manifest::parse(&files.manifest_text)?;
    if files.wasm.len() as u64 > MAX_WASM {
        return Err(ZipReadError::TooLarge {
            max_mib: MAX_WASM >> 20,
        }
        .into());
    }
    if let Some(text) = &files.licenses {
        crate::license_list::LicenseList::parse(text)?;
    }
    let languages: Vec<(String, &[u8])> = files
        .languages
        .iter()
        .map(|(id, text)| (format!("{LANGUAGES_DIR}{id}.ftl"), text.as_bytes()))
        .collect();
    let icons: Vec<(String, &[u8])> = files
        .icons
        .iter()
        .map(|(name, bytes)| (format!("{ICONS_DIR}{name}"), bytes.as_slice()))
        .collect();
    let mut entries: Vec<(&str, &[u8])> = vec![
        (MANIFEST_NAME, files.manifest_text.as_bytes()),
        (WASM_NAME, &files.wasm),
    ];
    entries.extend(languages.iter().map(|(n, d)| (n.as_str(), *d)));
    entries.extend(icons.iter().map(|(n, d)| (n.as_str(), *d)));
    if let Some(text) = &files.licenses {
        entries.push((LICENSES_NAME, text.as_bytes()));
    }
    let total: u64 = entries.iter().map(|(_, d)| d.len() as u64).sum();
    if total > MAX_PACKAGE || entries.len() > MAX_ENTRIES {
        return Err(PackageError::TooLarge);
    }
    let zip = write_zip(&entries);
    if zip.len() as u64 > MAX_PACKAGE {
        return Err(PackageError::TooLarge);
    }
    Ok(zip)
}

/// Ein Name direkt unter `dir` (ohne weitere Ordner, nicht leer).
fn direct_child<'a>(name: &'a str, dir: &str) -> Option<&'a str> {
    let rest = name.strip_prefix(dir)?;
    (!rest.is_empty() && !rest.contains('/')).then_some(rest)
}

/// Windows-Gerätenamen, die als Dateiname (auch mit Endung) auf das Gerät statt auf eine Datei
/// zeigen; dazu die Konsole (`CONIN$`, `CONOUT$`) und die Schnittstellen mit hochgestellter
/// Ziffer (`COM¹` … `LPT³`), die Windows ebenso behandelt. Die einzige Liste dafür: Der Host
/// prüft damit auch die Pfade im freigegebenen Ordner.
pub const DEVICE_NAMES: [&str; 30] = [
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9", "CONIN$",
    "CONOUT$", "COM¹", "COM²", "COM³", "LPT¹", "LPT²", "LPT³",
];

/// Ist `part` ein Windows-Gerätename (ohne Groß/Klein, auch mit Endung wie `nul.txt`)?
pub fn is_device_name(part: &str) -> bool {
    let stem = part.split('.').next().unwrap_or(part).trim_end();
    DEVICE_NAMES.iter().any(|d| d.eq_ignore_ascii_case(stem))
}

/// Ein sicherer Datei- oder Sprachname: nur ASCII-Buchstaben, Ziffern, `-`, `_`, `.` und `@` (für
/// die `@2x`-Symbole), nicht leer, nicht mit Punkt am Anfang oder Ende und kein Windows-Gerätename
/// (`COM1`, `nul.png`). Alles andere wird wie ein unbekannter Eintrag übergangen, damit beim
/// Auspacken nie ein ungewöhnlicher Dateiname entsteht.
fn safe_component(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('.')
        && !name.ends_with('.')
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '@'))
        && !is_device_name(name)
}

/// Ein Eintrag ist schon gelesen: Welcher gälte, wäre Zufall, darum wird das Paket abgelehnt.
fn not_yet(seen: bool, name: &str) -> Result<(), PackageError> {
    if seen {
        return Err(PackageError::Duplicate {
            name: name.to_string(),
        });
    }
    Ok(())
}

impl Package {
    /// Liest ein Paket aus den Bytes der ZIP-Datei.
    pub fn read(data: &[u8]) -> Result<Package, PackageError> {
        if data.len() as u64 > MAX_PACKAGE {
            return Err(PackageError::TooLarge);
        }
        let limits = ZipReadLimits {
            max_entries: MAX_ENTRIES,
            max_entry: MAX_WASM,
            max_total: MAX_PACKAGE,
        };
        // `licenses.toml` zählt nicht zu den Größengrenzen: sie wird nie entpackt, wenn sie zu groß ist,
        // und blockiert dann nicht das Paket.
        let mut zip = ZipRead::open_except(data, &limits, Some(LICENSES_NAME))?;
        let mut manifest_text = None;
        let mut wasm = None;
        let mut signature_bytes = None;
        let mut languages = BTreeMap::new();
        let mut icons = BTreeMap::new();
        let mut licenses = Licenses::Missing;
        let mut licenses_text = None;
        let mut licenses_seen = false;
        for i in 0..zip.len() {
            let name = zip.name(i).to_string();
            if name == MANIFEST_NAME {
                not_yet(manifest_text.is_some(), &name)?;
                let text = String::from_utf8(zip.read(i)?)
                    .map_err(|_| PackageError::NotUtf8(name.clone()))?;
                manifest_text = Some(text);
            } else if name == WASM_NAME {
                not_yet(wasm.is_some(), &name)?;
                wasm = Some(zip.read(i)?);
            } else if name == SIGNATURE_NAME {
                not_yet(signature_bytes.is_some(), &name)?;
                signature_bytes = Some(zip.read(i)?);
            } else if name == LICENSES_NAME {
                not_yet(licenses_seen, &name)?;
                licenses_seen = true;
                // Fehler hier (zu groß, beschädigt, kein TOML) kosten nur die Liste.
                licenses = if zip.size(i) > MAX_LICENSES {
                    Licenses::Broken(PackageError::LicensesTooLarge)
                } else {
                    match zip.read_outside_budget(i, MAX_LICENSES) {
                        Ok(bytes) => {
                            let l = Licenses::from_bytes(&bytes);
                            if matches!(l, Licenses::List(_)) {
                                licenses_text = String::from_utf8(bytes).ok();
                            }
                            l
                        }
                        Err(e) => Licenses::Broken(PackageError::Zip(e)),
                    }
                };
            } else if let Some(id) =
                direct_child(&name, LANGUAGES_DIR).and_then(|f| f.strip_suffix(".ftl"))
                && safe_component(id)
            {
                // Windows unterscheidet die Schreibung nicht: `DE.ftl` und `de.ftl` wären eine Datei.
                not_yet(
                    languages
                        .keys()
                        .any(|k: &String| k.eq_ignore_ascii_case(id)),
                    &name,
                )?;
                let text = String::from_utf8(zip.read(i)?)
                    .map_err(|_| PackageError::NotUtf8(name.clone()))?;
                languages.insert(id.to_string(), text);
            } else if let Some(file) = direct_child(&name, ICONS_DIR).filter(|f| safe_component(f))
            {
                not_yet(
                    icons.keys().any(|k: &String| k.eq_ignore_ascii_case(file)),
                    &name,
                )?;
                icons.insert(file.to_string(), zip.read(i)?);
            }
        }
        let manifest_text =
            manifest_text.ok_or_else(|| PackageError::Missing(MANIFEST_NAME.to_string()))?;
        let wasm = wasm.ok_or_else(|| PackageError::Missing(WASM_NAME.to_string()))?;
        let manifest = Manifest::parse(&manifest_text)?;
        Ok(Package {
            manifest,
            wasm,
            languages,
            icons,
            signature: if signature_bytes.is_some() {
                Signature::Present
            } else {
                Signature::None
            },
            manifest_text,
            signature_bytes: signature_bytes.unwrap_or_default(),
            licenses,
            licenses_text,
        })
    }

    /// Schreibt genau die bekannten Dateien (`plugin.toml`, `plugin.wasm`, `languages/*`,
    /// `icons/*`, `signature`, `licenses.toml`) in den Ordner `dir`; unbekannte Einträge wurden schon beim Lesen
    /// übergangen.
    pub fn unpack_to(&self, dir: &Path) -> io::Result<()> {
        std::fs::create_dir_all(dir)?;
        std::fs::write(dir.join(MANIFEST_NAME), &self.manifest_text)?;
        std::fs::write(dir.join(WASM_NAME), &self.wasm)?;
        if self.signature == Signature::Present {
            std::fs::write(dir.join(SIGNATURE_NAME), &self.signature_bytes)?;
        }
        // Eine nicht lesbare Liste wird nicht mitgeschrieben: dann fehlt die Datei.
        if let Some(text) = &self.licenses_text {
            std::fs::write(dir.join(LICENSES_NAME), text)?;
        }
        if !self.languages.is_empty() {
            let langs = dir.join("languages");
            std::fs::create_dir_all(&langs)?;
            for (id, text) in &self.languages {
                std::fs::write(langs.join(format!("{id}.ftl")), text)?;
            }
        }
        if !self.icons.is_empty() {
            let icons = dir.join("icons");
            std::fs::create_dir_all(&icons)?;
            for (name, bytes) in &self.icons {
                std::fs::write(icons.join(name), bytes)?;
            }
        }
        Ok(())
    }
}
