//! Der Quell-Hash eines Beispiel-Plug-ins: SHA-256 über die sortierten Pfade und Inhalte aller
//! Dateien im Ordner des Plug-ins ohne `target/`, dazu die SDK-Quellen, die Arbeitsbereiche und
//! die Bauskripte ([`ZUSATZ_QUELLEN`]). Wird vom Werkzeug `examples/source_hash.rs` und vom Test
//! `sources_match_packages` gemeinsam benutzt, damit beide gleich rechnen. Symbolische
//! Verknüpfungen (auch Windows-Junctions) sind ein Fehler: Sie könnten auf Dateien außerhalb
//! zeigen und machen den Hash vom Rechner abhängig.
//!
//! Zeilenenden (`\r`) werden nicht mitgezählt, damit Windows und Linux denselben Hash ergeben.
//! Dazu schreibt das Werkzeug den Hash der Paketbytes (`<name>.paket-sha256`, [`bytes_hash`]).

use sha2::{Digest, Sha256};
use std::io;
use std::path::Path;

fn link_error(rel: &str) -> io::Error {
    io::Error::other(format!("Verknüpfung in den Quellen: {rel}"))
}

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
        let art = entry.file_type()?;
        if art.is_symlink() {
            return Err(link_error(&rel));
        }
        if art.is_dir() {
            collect(&entry.path(), &rel, out)?;
        } else {
            out.push((rel, entry.path()));
        }
    }
    Ok(())
}

/// Die Quellen außerhalb des Plug-in-Ordners, die zum Hash zählen (Pfade relativ zum Repo): die
/// SDK-Kisten `planora-plugin` und `planora-plugin-draw` (nicht `planora-plugin-package`: Sie
/// steckt nicht in den Plug-ins, sondern im Werkzeug, das sie packt), die Arbeitsbereiche und ihre
/// Sperrdateien und die Bauskripte. Eine Änderung hier, an den Abhängigkeiten, am Bauprofil oder
/// an den Skripten verlangt ein neues Packen.
#[allow(dead_code)]
pub const ZUSATZ_QUELLEN: [&str; 11] = [
    "plugins/Cargo.lock",
    "plugins/Cargo.toml",
    "sdk/Cargo.lock",
    "sdk/Cargo.toml",
    "sdk/planora-plugin/Cargo.toml",
    "sdk/planora-plugin/src",
    "sdk/planora-plugin/wit",
    "sdk/planora-plugin-draw/Cargo.toml",
    "sdk/planora-plugin-draw/src",
    "tools/build-plugins.ps1",
    "tools/build-plugins.sh",
];

/// Der Hash des Plug-ins im Ordner `plugin` (Repo `repo`) als kleingeschriebene Hexzeichen.
pub fn source_hash(repo: &Path, plugin: &Path) -> io::Result<String> {
    let mut files = Vec::new();
    collect(plugin, "", &mut files)?;
    for rel in ZUSATZ_QUELLEN {
        let pfad = repo.join(rel);
        if std::fs::symlink_metadata(&pfad)?.file_type().is_symlink() {
            return Err(link_error(rel));
        }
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
    Ok(hex(&h.finalize()))
}

/// SHA-256 der Bytes eines Pakets als kleingeschriebene Hexzeichen (`<name>.paket-sha256`).
pub fn bytes_hash(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}
