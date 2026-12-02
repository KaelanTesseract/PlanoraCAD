//! Manifest, Paketformat, ZIP-Leser und Lizenzliste der PlanoraCAD-Plug-ins.
//!
//! PlanoraCAD und `cargo-planora` lesen und prüfen Plug-in-Pakete (`.pcplugin`) mit demselben
//! Code, damit `cargo planora check` genau das annimmt, was PlanoraCAD lädt. Die Crate enthält
//! das Manifest (`plugin.toml`), das Paketformat samt ZIP-Leser, die Lizenzprüfung und die
//! Lizenzliste (`licenses.toml`). Sie steht unter `GPL-3.0-only`; ein Plug-in, das nur das SDK
//! `planora-plugin` einbindet, bleibt davon unberührt. Fehler sind feste Kennungen
//! mit Werten ([`Coded`]); übersetzt wird außerhalb dieser Crate.

pub mod code;
pub mod features;
pub mod license_list;
pub mod licenses;
pub mod manifest;
pub mod package;
pub mod svg_icon;
pub mod wasi;
pub mod zip;

pub use code::Coded;
pub use features::HOST_FEATURES;
pub use license_list::{Library, LicenseList, Licenses, read_licenses};
pub use manifest::{Manifest, ManifestError, Right};
pub use package::{
    DEVICE_NAMES, Package, PackageError, PluginFiles, Signature, is_device_name, write_package,
};
pub use svg_icon::{SvgIconError, check_svg_icon};
pub use wasi::{WASI_INTERFACES, WASI_VERSION, wasi_import_ok};
pub use zip::{ZipRead, ZipReadError, ZipReadLimits, write_zip};

/// Der Major der Schnittstelle (1.0): ein Plug-in lädt nur mit gleichem Major. PlanoraCAD und das
/// SDK `planora-plugin` (`API_VERSION`) führen dieselben Zahlen; Tests im PlanoraCAD-Repo halten
/// sie gleich.
pub const API_MAJOR: u32 = 1;

/// Der Minor der Schnittstelle: ein Plug-in mit `api = "<Major>.<x>"` lädt, wenn x ≤ [`API_MINOR`].
pub const API_MINOR: u32 = 0;

/// Lädt ein Programm mit der heutigen Schnittstelle ein Plug-in mit diesem `api` aus dem Manifest?
/// Die einzige Stelle für diese Regel (Programm und `cargo planora check`): `api` ist genau
/// „<Major>.<Minor>“ aus Ziffern, der Major gleich [`API_MAJOR`], der Minor höchstens
/// [`API_MINOR`]. Programm 1.y lädt also jedes Plug-in mit `api = "1.x"`, x ≤ y; 0.x-Plug-ins
/// laden nicht mehr, ein Bruch gibt es nur mit 2.0.
// Solange der Minor 0 ist, ist `minor <= API_MINOR` eine Gleichheit; die Regel bleibt für 1.1 und später.
// Dieses `allow` entfällt, sobald `API_MINOR` größer als 0 ist.
#[allow(clippy::absurd_extreme_comparisons)]
pub fn api_supported(api: &str) -> bool {
    let Some((major, minor)) = api.split_once('.') else {
        return false;
    };
    // Nur Ziffern, ohne führende Null ("01.0" und "1.00" gelten nicht).
    let ziffern = |t: &str| {
        !t.is_empty()
            && t.bytes().all(|b| b.is_ascii_digit())
            && (t.len() == 1 || !t.starts_with('0'))
    };
    if !ziffern(major) || !ziffern(minor) {
        return false;
    }
    match (major.parse::<u32>(), minor.parse::<u32>()) {
        (Ok(major), Ok(minor)) => major == API_MAJOR && minor <= API_MINOR,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versionsregel() {
        assert!(api_supported("1.0"));
        assert!(api_supported(&format!("{API_MAJOR}.{API_MINOR}")));
        for nein in [
            "0.6",
            "1.1",
            "2.0",
            "1",
            "1.0.0",
            " 1.0",
            "1.x",
            "",
            "1.",
            ".0",
            "1.-0",
            "+1.0",
            "1.0 ",
            "99999999999.0",
            "01.0",
            "1.00",
            "00.0",
        ] {
            assert!(!api_supported(nein), "{nein}");
        }
    }
}
