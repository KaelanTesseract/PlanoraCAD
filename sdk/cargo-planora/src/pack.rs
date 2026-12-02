//! `cargo planora pack`: baut im Release und packt `<id>-<version>.pcplugin`.

use crate::build::build;
use crate::check::{check_dir, dateien};
use crate::fehler::Fehler;
use planora_plugin_package::license_list::LICENSES_NAME;
use planora_plugin_package::{PluginFiles, write_package};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Baut das Plug-in mit `--release` und packt es nach `<out>/<id>-<version>.pcplugin` (ohne
/// `out`: `<target>/planora/`). Die Lizenzen aller Rust-Bibliotheken samt Texten kommen als
/// `licenses.toml` ins Paket. Bei einem Fehler wird keine Paketdatei geschrieben. Gibt den Pfad
/// der Datei zurück.
pub fn pack(manifest: Option<&Path>, out: Option<&Path>) -> Result<PathBuf, Fehler> {
    let g = build(manifest, true)?;
    // Erst die volle Prüfung wie `cargo planora check`: bei einem Fehler entsteht kein Paket.
    let befunde = check_dir(&g.dir);
    if let Some(b) = befunde.iter().find(|b| b.fehler) {
        return Err(Fehler {
            code: b.code,
            args: b.args.clone(),
        });
    }
    let manifest_text = lesen(&g.dir.join("plugin.toml"))?;
    let wasm_pfad = g.dir.join("plugin.wasm");
    let wasm = std::fs::read(&wasm_pfad).map_err(|e| Fehler::io(&wasm_pfad, &e))?;
    let mut languages = BTreeMap::new();
    for (name, bytes) in dateien(&g.dir.join("languages"), "ftl")? {
        let id = name.trim_end_matches(".ftl").to_string();
        let text = String::from_utf8(bytes).map_err(|_| {
            Fehler::neu("package-not-utf8").mit("file", format!("languages/{name}"))
        })?;
        languages.insert(id, text);
    }
    let icons = crate::check::symbol_dateien(&g.dir.join("icons"))?;
    let licenses = lesen(&g.dir.join(LICENSES_NAME))?;
    let bytes = write_package(&PluginFiles {
        manifest_text,
        wasm,
        languages,
        icons,
        licenses: Some(licenses),
    })
    .map_err(|e| Fehler::von(&e))?;

    let ordner = match out {
        Some(o) => o.to_path_buf(),
        None => g
            .dir
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from(".")),
    };
    std::fs::create_dir_all(&ordner).map_err(|e| Fehler::io(&ordner, &e))?;
    let ziel = ordner.join(format!("{}-{}.pcplugin", g.id, g.version));
    // Erst daneben schreiben, dann umbenennen: ein Abbruch lässt keine halbe Datei stehen.
    let halb = ordner.join(format!("{}-{}.pcplugin.tmp", g.id, g.version));
    if let Err(e) = std::fs::write(&halb, &bytes) {
        // Ein halb geschriebener Rest (Platte voll …) bleibt nicht liegen.
        let _ = std::fs::remove_file(&halb);
        return Err(Fehler::io(&halb, &e));
    }
    if let Err(e) = std::fs::rename(&halb, &ziel) {
        let _ = std::fs::remove_file(&halb);
        return Err(Fehler::io(&ziel, &e));
    }
    Ok(ziel)
}

fn lesen(p: &Path) -> Result<String, Fehler> {
    std::fs::read_to_string(p).map_err(|e| Fehler::io(p, &e))
}
