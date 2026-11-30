//! Entwicklermodus: den Ordner finden, aus dem ein Entwicklungs-Plug-in läuft.
//!
//! Der Nutzer wählt einen Ordner; gemeint ist meist das Ergebnis von `cargo planora build`
//! (`<target>/planora/<id>/` mit `plugin.toml`, `plugin.wasm`, Sprachen und Symbolen).

use crate::manifest::Manifest;
use planora_i18n::tr;
use std::path::{Path, PathBuf};

const MANIFEST_FILE: &str = "plugin.toml";
const WASM_FILE: &str = "plugin.wasm";

fn is_built(dir: &Path) -> bool {
    dir.join(MANIFEST_FILE).is_file() && dir.join(WASM_FILE).is_file()
}

/// Der Ordner, aus dem ein Entwicklungs-Plug-in läuft, zum gewählten Ordner `chosen`. Reihenfolge:
///
/// 1. `chosen` hat `plugin.toml` und `plugin.wasm`: dieser Ordner.
/// 2. `chosen` hat `plugin.toml` und `Cargo.toml` (der Ordner der Kiste): die Kennung aus
///    `plugin.toml`, dann das erste `target/planora/<id>/` in `chosen` oder einem Ordner darüber
///    bis höchstens zur Wurzel ihres Arbeitsbereichs ([`workspace_root`]; die Kiste liegt oft in
///    einem Arbeitsbereich, dessen `target` weiter oben steht). Weiter oben wird nie gesucht:
///    ein fremdes `target/planora/<id>` (etwa `C:\target\planora\<id>`) darf nicht geladen werden.
/// 3. Sonst das neueste `target/planora/*/` in `chosen` (nach der Änderungszeit von `plugin.wasm`).
/// 4. Sonst ein Fehler; der Text nennt den Grund (übersetzt).
pub fn resolve_dev_dir(chosen: &Path) -> Result<PathBuf, String> {
    if is_built(chosen) {
        return Ok(chosen.to_path_buf());
    }
    if chosen.join(MANIFEST_FILE).is_file() && chosen.join("Cargo.toml").is_file() {
        let text = std::fs::read_to_string(chosen.join(MANIFEST_FILE)).map_err(|e| {
            tr!(
                "plugin-dir-unreadable",
                file = MANIFEST_FILE,
                error = e.to_string()
            )
        })?;
        let id = Manifest::parse(&text)
            .map_err(|e| crate::texts::coded(&e))?
            .id;
        let root = workspace_root(chosen);
        let found = search_up(chosen, &root).find_map(|up| {
            let built = up.join("target").join("planora").join(&id);
            is_built(&built).then_some(built)
        });
        return found.ok_or_else(|| {
            tr!(
                "plugin-dev-not-built",
                id = id,
                dir = chosen.display().to_string()
            )
        });
    }
    newest_build(&chosen.join("target").join("planora")).ok_or_else(|| {
        tr!(
            "plugin-dev-nothing-found",
            dir = chosen.display().to_string()
        )
    })
}

/// Die Wurzel des Cargo-Arbeitsbereichs der Kiste in `krate`: der erste Ordner von `krate`
/// aufwärts mit einem `Cargo.lock` oder einer `Cargo.toml` mit `[workspace]`. Ohne einen
/// solchen Ordner `krate` selbst (es wird dann nur dort gesucht).
pub fn workspace_root(krate: &Path) -> PathBuf {
    krate
        .ancestors()
        .find(|up| up.join("Cargo.lock").is_file() || declares_workspace(&up.join("Cargo.toml")))
        .unwrap_or(krate)
        .to_path_buf()
}

/// Steht in der `Cargo.toml` unter `path` ein Abschnitt `[workspace]`? Eine unlesbare oder
/// kaputte Datei zählt nicht.
fn declares_workspace(path: &Path) -> bool {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|text| text.parse::<toml::Table>().ok())
        .is_some_and(|t| t.contains_key("workspace"))
}

/// `from` und die Ordner darüber bis einschließlich `root` (liegt `root` nicht darüber, nur
/// `from`).
fn search_up<'a>(from: &'a Path, root: &'a Path) -> impl Iterator<Item = &'a Path> {
    let last = from.ancestors().position(|up| up == root).unwrap_or(0);
    from.ancestors().take(last + 1)
}

/// Der Unterordner von `root` mit dem neuesten `plugin.wasm` (nur gebaute zählen).
fn newest_build(root: &Path) -> Option<PathBuf> {
    std::fs::read_dir(root)
        .ok()?
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|d| is_built(d))
        .filter_map(|d| {
            let time = std::fs::metadata(d.join(WASM_FILE))
                .and_then(|m| m.modified())
                .ok()?;
            Some((time, d))
        })
        .max_by(|a, b| a.0.cmp(&b.0).then_with(|| b.1.cmp(&a.1)))
        .map(|(_, d)| d)
}
