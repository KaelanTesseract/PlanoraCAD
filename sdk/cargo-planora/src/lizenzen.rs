//! Die Lizenzliste eines Plug-ins aus `cargo metadata`: Name, Version, SPDX-Ausdruck und Lizenztext
//! jeder Rust-Bibliothek, die ins Plug-in gelangt. Sie geht in `licenses.toml` (Paket und
//! Entwicklerordner).

use crate::build::{ZIEL, gleich};
use crate::fehler::Fehler;
use cargo_metadata::{DependencyKind, Metadata, MetadataCommand, Package, PackageId};
use planora_plugin_package::{Library, LicenseList};
use std::collections::{BTreeSet, HashMap};
use std::io::Read;
use std::path::{Path, PathBuf};

/// Höchstgröße einer einzelnen Lizenzdatei; mehr wird nicht gelesen (die Liste hat insgesamt
/// nur 4 MiB).
const MAX_DATEI: u64 = 512 << 10;

/// Anfänge der Dateinamen, die als Lizenztext gelten (ohne Rücksicht auf Groß- und Kleinschreibung).
const TEXTDATEIEN: &[&str] = &["LICENSE", "LICENCE", "COPYING", "NOTICE"];

/// `cargo metadata` für `wasm32-wasip2` samt aller Abhängigkeiten.
pub fn metadata(manifest: &Path) -> Result<Metadata, Fehler> {
    let mut cmd = MetadataCommand::new();
    cmd.cargo_path(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()))
        .manifest_path(manifest)
        .other_options(vec!["--filter-platform".to_string(), ZIEL.to_string()]);
    cmd.exec()
        .map_err(|e| Fehler::neu("metadata-failed").mit("error", e))
}

/// Die Lizenzliste des Plug-ins, dessen `Cargo.toml` `manifest` ist.
pub fn lizenzliste(manifest: &Path) -> Result<LicenseList, Fehler> {
    let meta = metadata(manifest)?;
    let plugin = meta
        .packages
        .iter()
        .find(|p| gleich(p.manifest_path.as_std_path(), manifest))
        .ok_or_else(|| Fehler::neu("no-package").mit("path", manifest.display()))?;
    Ok(collect(&meta, &plugin.id))
}

/// Die Bibliotheken, die das Plug-in `plugin` über normale Abhängigkeiten braucht (ohne Dev- und
/// Build-Abhängigkeiten, ohne das Plug-in selbst), sortiert nach Name und Version. Den Text nennt
/// die `license-file` der Bibliothek, sonst sind es alle Dateien `LICENSE*`, `LICENCE*`,
/// `COPYING*` und `NOTICE*` in ihrem Ordner, sortiert und durch eine Leerzeile getrennt. Ohne
/// Datei ist der Text leer.
pub fn collect(meta: &Metadata, plugin: &PackageId) -> LicenseList {
    let pakete: HashMap<&PackageId, &Package> = meta.packages.iter().map(|p| (&p.id, p)).collect();
    let knoten: HashMap<&PackageId, &cargo_metadata::Node> = meta
        .resolve
        .iter()
        .flat_map(|r| r.nodes.iter())
        .map(|n| (&n.id, n))
        .collect();
    let mut gesehen: BTreeSet<&PackageId> = BTreeSet::new();
    let mut offen = vec![plugin];
    while let Some(id) = offen.pop() {
        let Some(knoten) = knoten.get(id) else {
            continue;
        };
        for dep in &knoten.deps {
            let normal = dep
                .dep_kinds
                .iter()
                .any(|k| k.kind == DependencyKind::Normal);
            if normal && dep.pkg != *plugin && gesehen.insert(&dep.pkg) {
                offen.push(&dep.pkg);
            }
        }
    }
    let mut libraries: Vec<Library> = gesehen
        .into_iter()
        .filter_map(|id| pakete.get(id))
        .map(|p| Library {
            name: p.name.to_string(),
            version: p.version.to_string(),
            license: p.license.clone().unwrap_or_default(),
            text: lizenztext(p),
        })
        .collect();
    libraries.sort_by(|a, b| (&a.name, &a.version).cmp(&(&b.name, &b.version)));
    LicenseList { libraries }
}

/// Die Textdateien einer Bibliothek, gelesen und verbunden.
fn lizenztext(p: &Package) -> String {
    let Some(ordner) = p.manifest_path.parent() else {
        return String::new();
    };
    let ordner = ordner.as_std_path();
    let dateien: Vec<PathBuf> = match &p.license_file {
        Some(f) => vec![ordner.join(f.as_std_path())],
        None => {
            let mut d: Vec<PathBuf> = std::fs::read_dir(ordner)
                .into_iter()
                .flatten()
                .filter_map(Result::ok)
                .filter(|e| {
                    let name = e.file_name().to_string_lossy().to_ascii_uppercase();
                    TEXTDATEIEN.iter().any(|a| name.starts_with(a))
                })
                .map(|e| e.path())
                .filter(|f| f.is_file())
                .collect();
            d.sort();
            d
        }
    };
    let texte: Vec<String> = dateien
        .iter()
        .filter_map(|f| datei_lesen(f))
        .map(|t| t.trim_end().to_string())
        .filter(|t| !t.is_empty())
        .collect();
    if texte.is_empty() {
        String::new()
    } else {
        texte.join("\n\n") + "\n"
    }
}

/// Der Text einer Datei (höchstens [`MAX_DATEI`] Bytes, ungültige Zeichen ersetzt); `None` wenn
/// sie sich nicht lesen lässt.
fn datei_lesen(f: &Path) -> Option<String> {
    let mut bytes = Vec::new();
    std::fs::File::open(f)
        .ok()?
        .take(MAX_DATEI)
        .read_to_end(&mut bytes)
        .ok()?;
    Some(String::from_utf8_lossy(&bytes).replace("\r\n", "\n"))
}
