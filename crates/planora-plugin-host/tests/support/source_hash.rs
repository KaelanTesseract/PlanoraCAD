//! Der Quell-Hash eines Beispiel-Plug-ins: SHA-256 über die sortierten Pfade und Inhalte aller
//! Dateien im Ordner des Plug-ins ohne `target/`, dazu die SDK-Quellen und die Arbeitsbereiche
//! ([`SDK_QUELLEN`]). Wird vom Werkzeug `examples/source_hash.rs` und vom Test
//! `sources_match_packages` gemeinsam benutzt, damit beide gleich rechnen.
//!
//! Zeilenenden (`\r`) werden nicht mitgezählt, damit Windows und Linux denselben Hash ergeben.

use sha2::{Digest, Sha256};
use std::io;
use std::path::Path;

fn collect(
    dir: &Path,
    prefix: &str,
    out: &mut Vec<(String, std::path::PathBuf)>,
) -> io::Result<()> {
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if prefix.is_empty() && name == "target" {
            continue;
        }
        let rel = if prefix.is_empty() {
            name
        } else {
            format!("{prefix}/{name}")
        };
        if entry.file_type()?.is_dir() {
            collect(&entry.path(), &rel, out)?;
        } else {
            out.push((rel, entry.path()));
        }
    }
    Ok(())
}

/// Die SDK-Quellen und Arbeitsbereiche, die zum Hash zählen (Pfade relativ zum Repo): eine
/// Änderung am SDK, an den Abhängigkeiten oder am Bauprofil verlangt ein neues Packen.
const SDK_QUELLEN: [&str; 9] = [
    "plugins/Cargo.lock",
    "plugins/Cargo.toml",
    "sdk/Cargo.lock",
    "sdk/Cargo.toml",
    "sdk/planora-plugin/Cargo.toml",
    "sdk/planora-plugin/src",
    "sdk/planora-plugin/wit",
    "sdk/planora-plugin-draw/Cargo.toml",
    "sdk/planora-plugin-draw/src",
];

/// Der Hash des Plug-ins im Ordner `plugin` (Repo `repo`) als kleingeschriebene Hexzeichen.
pub fn source_hash(repo: &Path, plugin: &Path) -> io::Result<String> {
    let mut files = Vec::new();
    collect(plugin, "", &mut files)?;
    for rel in SDK_QUELLEN {
        let pfad = repo.join(rel);
        if pfad.is_dir() {
            collect(&pfad, rel, &mut files)?;
        } else {
            files.push(((*rel).to_string(), pfad));
        }
    }
    files.sort();
    let mut h = Sha256::new();
    for (rel, path) in files {
        let bytes: Vec<u8> = std::fs::read(path)?
            .into_iter()
            .filter(|b| *b != b'\r')
            .collect();
        h.update(rel.as_bytes());
        h.update([0]);
        h.update((bytes.len() as u64).to_le_bytes());
        h.update(&bytes);
    }
    Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}
