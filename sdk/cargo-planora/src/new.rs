//! `cargo planora new`: legt ein Plug-in aus der Vorlage an.

use crate::fehler::Fehler;
use planora_plugin_package::Manifest;
use std::path::{Path, PathBuf};

const CARGO_TOML: &str = include_str!("../vorlage/Cargo.toml.in");
const PLUGIN_TOML: &str = include_str!("../vorlage/plugin.toml.in");
const LIB_RS: &str = include_str!("../vorlage/lib.rs.in");
const TEST_RS: &str = include_str!("../vorlage/test.rs.in");
const DE_FTL: &str = include_str!("../vorlage/de.ftl");
const EN_FTL: &str = include_str!("../vorlage/en.ftl");
const PLUGIN_PNG: &[u8] = include_bytes!("../vorlage/plugin.png");

/// Höchstlänge des Namens: die Kennung `local.<name>` hat höchstens 64 Zeichen.
const MAX_NAME: usize = 57;

/// Woher die Cargo.toml des neuen Plug-ins das SDK nimmt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SdkQuelle {
    /// Die Version von crates.io (die Fassung dieses Werkzeugs; gibt es erst nach dem Release).
    Version,
    /// Ein Ordner mit `planora-plugin`.
    Pfad(PathBuf),
    /// Ein Git-Archiv, mit festem Tag oder ohne.
    Git { url: String, tag: Option<String> },
}

/// Namen, die als Ordner oder Crate Ärger machen: Windows-Gerätenamen, und Crates, die Rust
/// selbst mitbringt (die Crate hieße so wie `core`, `std` oder `test`).
const NAMEN_GESPERRT: &[&str] = &["con", "nul", "core", "std", "test"];

/// `^[a-z][a-z0-9-]*$`, höchstens [`MAX_NAME`] Zeichen.
fn name_gueltig(name: &str) -> bool {
    let mut z = name.chars();
    z.next().is_some_and(|c| c.is_ascii_lowercase())
        && name.len() <= MAX_NAME
        && z.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

/// Ein TOML-Text in einfachen Anführungszeichen (ohne Maskierung); Pfade mit `\` bleiben so heil.
fn toml_wort(s: &str) -> String {
    if s.contains(['\'', '\n', '\r']) {
        // Ausnahmefall: doppelte Anführungszeichen mit Maskierung.
        let mut o = String::from("\"");
        for c in s.chars() {
            match c {
                '\\' => o.push_str("\\\\"),
                '"' => o.push_str("\\\""),
                '\n' => o.push_str("\\n"),
                '\r' => o.push_str("\\r"),
                c => o.push(c),
            }
        }
        o.push('"');
        o
    } else {
        format!("'{s}'")
    }
}

impl SdkQuelle {
    /// Die Angabe hinter `planora-plugin = ` in der Cargo.toml.
    fn abhaengigkeit(&self, test_host: bool) -> Result<String, Fehler> {
        let features = if test_host {
            ", features = [\"test-host\"]"
        } else {
            ""
        };
        Ok(match self {
            SdkQuelle::Version => {
                let v = toml_wort(env!("CARGO_PKG_VERSION"));
                if test_host {
                    format!("{{ version = {v}{features} }}")
                } else {
                    v
                }
            }
            SdkQuelle::Pfad(p) => {
                let abs = std::path::absolute(p).map_err(|e| Fehler::io(p, &e))?;
                format!(
                    "{{ path = {}{features} }}",
                    toml_wort(&abs.to_string_lossy())
                )
            }
            SdkQuelle::Git { url, tag } => {
                let tag = tag
                    .as_ref()
                    .map(|t| format!(", tag = {}", toml_wort(t)))
                    .unwrap_or_default();
                format!("{{ git = {}{tag}{features} }}", toml_wort(url))
            }
        })
    }
}

/// Legt `<in_dir>/<name>/` an (Vorgabe der Schnittstelle: SDK aus `sdk_path` oder von crates.io).
pub fn new(name: &str, in_dir: &Path, sdk_path: Option<&Path>) -> Result<PathBuf, Fehler> {
    let quelle = match sdk_path {
        Some(p) => SdkQuelle::Pfad(p.to_path_buf()),
        None => SdkQuelle::Version,
    };
    new_mit(name, in_dir, &quelle)
}

/// Wie [`new`], mit freier Wahl der SDK-Quelle. Gibt den neuen Ordner zurück.
pub fn new_mit(name: &str, in_dir: &Path, sdk: &SdkQuelle) -> Result<PathBuf, Fehler> {
    if !name_gueltig(name) {
        return Err(Fehler::neu("bad-name").mit("name", name));
    }
    if name.ends_with('-') {
        return Err(Fehler::neu("name-ends-with-dash").mit("name", name));
    }
    if NAMEN_GESPERRT.contains(&name) {
        return Err(Fehler::neu("name-reserved").mit("name", name));
    }
    let dir = in_dir.join(name);
    if dir.exists() {
        return Err(Fehler::neu("dir-exists").mit("path", dir.display()));
    }
    let id = format!("local.{name}");
    let ersetze = |t: &str| -> Result<String, Fehler> {
        Ok(t.replace("@DEVDEP@", &sdk.abhaengigkeit(true)?)
            .replace("@DEP@", &sdk.abhaengigkeit(false)?)
            .replace("@CRATE@", &name.replace('-', "_"))
            .replace("@NAME@", name)
            .replace("@ID@", &id)
            .replace("@API@", planora_plugin::API_VERSION))
    };
    let plugin_toml = ersetze(PLUGIN_TOML)?;
    // Was wir schreiben, muss das Programm später lesen können.
    Manifest::parse(&plugin_toml).map_err(|e| Fehler::von(&e))?;
    let dateien: Vec<(&str, Vec<u8>)> = vec![
        ("Cargo.toml", ersetze(CARGO_TOML)?.into_bytes()),
        ("plugin.toml", plugin_toml.into_bytes()),
        (".gitignore", b"/target\n".to_vec()),
        ("src/lib.rs", ersetze(LIB_RS)?.into_bytes()),
        ("tests/befehl.rs", ersetze(TEST_RS)?.into_bytes()),
        ("languages/de.ftl", DE_FTL.as_bytes().to_vec()),
        ("languages/en.ftl", EN_FTL.as_bytes().to_vec()),
        ("icons/plugin.png", PLUGIN_PNG.to_vec()),
    ];
    let schreiben = || -> Result<(), Fehler> {
        for (rel, inhalt) in &dateien {
            let ziel = dir.join(rel);
            if let Some(eltern) = ziel.parent() {
                std::fs::create_dir_all(eltern).map_err(|e| Fehler::io(eltern, &e))?;
            }
            std::fs::write(&ziel, inhalt).map_err(|e| Fehler::io(&ziel, &e))?;
        }
        Ok(())
    };
    if let Err(e) = schreiben() {
        // Ein halber Ordner hilft niemandem.
        let _ = std::fs::remove_dir_all(&dir);
        return Err(e);
    }
    Ok(dir)
}
