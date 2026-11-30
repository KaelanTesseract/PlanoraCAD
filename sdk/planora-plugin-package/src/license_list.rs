//! Die Lizenzliste eines Plug-ins: `licenses.toml` mit den Lizenzen und Texten aller Rust-
//! Bibliotheken, die im Plug-in stecken. `cargo planora pack` schreibt sie ins Paket; PlanoraCAD
//! zeigt sie in der Verwaltung. Eine kaputte, zu große oder fehlende Liste verhindert nie das
//! Installieren oder Laden: sie liest sich als [`Licenses::Broken`] oder [`Licenses::Missing`].

use crate::package::PackageError;
use serde::{Deserialize, Serialize};
use std::io::Read;
use std::path::Path;

/// Name der Datei im Paket und im Plug-in-Ordner.
pub const LICENSES_NAME: &str = "licenses.toml";
/// Größte erlaubte Datei (4 MiB).
pub const MAX_LICENSES: u64 = 4 << 20;

/// Eine Bibliothek mit Lizenz und Lizenztext.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Library {
    pub name: String,
    pub version: String,
    /// SPDX-Ausdruck aus der `Cargo.toml` der Bibliothek, leer wenn sie keinen angibt.
    #[serde(default)]
    pub license: String,
    /// Lizenztext, leer wenn keiner gefunden wurde.
    #[serde(default)]
    pub text: String,
}

/// Die Bibliotheken eines Plug-ins (`[[library]]` in `licenses.toml`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LicenseList {
    #[serde(default, rename = "library")]
    pub libraries: Vec<Library>,
}

/// Was ein Paket oder Ordner an Lizenzangaben mitbringt.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Licenses {
    /// Keine `licenses.toml`.
    Missing,
    /// Die Datei ließ sich nicht lesen (kein TOML, zu groß, kein UTF-8 …).
    Broken(PackageError),
    List(LicenseList),
}

impl LicenseList {
    /// Liest den Text einer `licenses.toml`.
    pub fn parse(text: &str) -> Result<LicenseList, PackageError> {
        if text.len() as u64 > MAX_LICENSES {
            return Err(PackageError::LicensesTooLarge);
        }
        toml::from_str(text).map_err(|e| PackageError::LicensesBad(e.to_string()))
    }

    /// Der Text für `licenses.toml`; `parse` gibt dieselbe Liste zurück.
    pub fn to_toml(&self) -> String {
        // Struktur aus Zeichenketten: Serialisieren scheitert nicht.
        toml::to_string(self).expect("Lizenzliste ist serialisierbar")
    }
}

impl Licenses {
    /// Aus den Bytes einer `licenses.toml`; jeder Fehler wird zu [`Licenses::Broken`].
    pub fn from_bytes(bytes: &[u8]) -> Licenses {
        if bytes.len() as u64 > MAX_LICENSES {
            return Licenses::Broken(PackageError::LicensesTooLarge);
        }
        match std::str::from_utf8(bytes) {
            Ok(text) => match LicenseList::parse(text) {
                Ok(list) => Licenses::List(list),
                Err(e) => Licenses::Broken(e),
            },
            // Die Lizenzliste meldet jeden Lesefehler als `licenses-bad` (nicht `package-not-utf8`).
            Err(e) => Licenses::Broken(PackageError::LicensesBad(format!("{LICENSES_NAME}: {e}"))),
        }
    }
}

/// Liest `licenses.toml` aus einem Plug-in-Ordner. Es wird höchstens eine Datei bis zur Grenze
/// gelesen; fehlt die Datei, gibt es [`Licenses::Missing`], jedes andere Problem [`Licenses::Broken`].
pub fn read_licenses(dir: &Path) -> Licenses {
    let path = dir.join(LICENSES_NAME);
    let file = match std::fs::File::open(&path) {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Licenses::Missing,
        Err(e) => return Licenses::Broken(PackageError::LicensesBad(e.to_string())),
    };
    let mut bytes = Vec::new();
    // Ein Byte mehr als erlaubt lesen: so zeigt sich „zu groß“, ohne eine riesige Datei zu laden.
    if let Err(e) = file.take(MAX_LICENSES + 1).read_to_end(&mut bytes) {
        return Licenses::Broken(PackageError::LicensesBad(e.to_string()));
    }
    Licenses::from_bytes(&bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leere_datei_ist_leere_liste() {
        assert_eq!(
            Licenses::from_bytes(b""),
            Licenses::List(LicenseList::default())
        );
    }

    #[test]
    fn felder_ohne_lizenz_und_text_sind_leer() {
        let list = LicenseList::parse("[[library]]\nname = \"a\"\nversion = \"1.0.0\"\n").unwrap();
        assert_eq!(list.libraries[0].license, "");
        assert_eq!(list.libraries[0].text, "");
    }
}
