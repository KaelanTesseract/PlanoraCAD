//! Manifest, Paketformat, ZIP-Leser und Lizenzliste der PlanoraCAD-Plug-ins.
//!
//! Das Programm und `cargo-planora` lesen und prüfen Pakete mit demselben Code. Fehler sind feste
//! Kennungen mit Werten ([`Coded`]); übersetzt wird außerhalb dieser Crate.

pub mod code;
pub mod features;
pub mod license_list;
pub mod licenses;
pub mod manifest;
pub mod package;
pub mod wasi;
pub mod zip;

pub use code::Coded;
pub use features::HOST_FEATURES;
pub use license_list::{Library, LicenseList, Licenses, read_licenses};
pub use manifest::{Manifest, ManifestError, Right};
pub use package::{Package, PackageError, PluginFiles, Signature, write_package};
pub use wasi::{WASI_INTERFACES, WASI_VERSION, wasi_import_ok};
pub use zip::{ZipRead, ZipReadError, ZipReadLimits, write_zip};

/// Die Schnittstellenversionen, die der Host heute lädt (Schnittstelle 0.6).
const SUPPORTED_APIS: &[&str] = &["0.6"];

/// Lädt ein Programm mit der heutigen Schnittstelle ein Plug-in mit diesem `api` aus dem Manifest?
/// Heute genau die Version 0.6. Ab 1.0 gilt die Regel „x ≤ y“: Programm 1.y lädt jedes Plug-in mit
/// `api = "1.x"`, x ≤ y; 0.x-Plug-ins laden dann nicht mehr.
pub fn api_supported(api: &str) -> bool {
    SUPPORTED_APIS.contains(&api)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn heute_nur_null_komma_sechs() {
        assert!(api_supported("0.6"));
        for api in ["0.5", "0.7", "1.0", "", "0.6.0"] {
            assert!(!api_supported(api), "{api}");
        }
    }
}
