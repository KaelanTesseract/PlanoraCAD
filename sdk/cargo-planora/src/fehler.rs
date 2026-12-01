//! Fehler als feste Kennung mit Werten; der Text kommt aus `texte`.

use planora_plugin_package::Coded;
use std::path::Path;

/// Ein Fehler: Kennung (zugleich Schlüssel in der de/en-Tabelle) und benannte Werte.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fehler {
    pub code: &'static str,
    pub args: Vec<(&'static str, String)>,
}

impl Fehler {
    pub fn neu(code: &'static str) -> Fehler {
        Fehler {
            code,
            args: Vec::new(),
        }
    }

    /// Hängt einen Wert an.
    pub fn mit(mut self, name: &'static str, wert: impl ToString) -> Fehler {
        self.args.push((name, wert.to_string()));
        self
    }

    /// Übernimmt einen Fehler der Paket-Crate mit Kennung und Werten.
    pub fn von(e: &dyn Coded) -> Fehler {
        Fehler {
            code: e.code(),
            args: e.args(),
        }
    }

    /// Ein Fehler beim Lesen oder Schreiben.
    pub fn io(pfad: &Path, e: &std::io::Error) -> Fehler {
        Fehler::neu("io")
            .mit("path", pfad.display())
            .mit("error", e)
    }
}

impl std::fmt::Display for Fehler {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.code)?;
        for (i, (name, wert)) in self.args.iter().enumerate() {
            f.write_str(if i == 0 { " (" } else { ", " })?;
            write!(f, "{name}={wert}")?;
        }
        if !self.args.is_empty() {
            f.write_str(")")?;
        }
        Ok(())
    }
}

impl std::error::Error for Fehler {}

/// Alle Kennungen, die `cargo planora` melden kann (eigene, die Befunde von `check` und die des
/// Manifests). Jede hat in
/// der Tabelle einen deutschen und einen englischen Text.
pub const KENNUNGEN: &[&str] = &[
    "unknown-command",
    "unknown-option",
    "missing-value",
    "missing-name",
    "unexpected-argument",
    "option-conflict",
    "tag-without-git",
    "bad-name",
    "name-ends-with-dash",
    "name-reserved",
    "dir-exists",
    "io",
    "no-manifest",
    "no-package",
    "no-plugin-toml",
    "no-wasm",
    "target-missing",
    "build-failed-no-rustup",
    "licenses-bad",
    "package-not-utf8",
    // Kennung des Paketlesers (`planora-plugin-package`), steht mit Text hier, damit Werkzeug und
    // Programm dieselben Paketfehler kennen.
    "duplicate-entry",
    "licenses-too-large",
    "package-too-large",
    "zip-read-too-large",
    "cargo-failed",
    "cargo-build-failed",
    "metadata-failed",
    // Befunde von `check`
    "file-missing",
    "field-empty",
    "api-wrong",
    "language-missing",
    "language-syntax",
    "language-keys-differ",
    "icon-not-png",
    "icon-too-large",
    "icon-svg-unsafe",
    "wasm-too-large",
    "too-many-entries",
    "license-not-gpl-compatible",
    "not-a-component",
    "component-unreadable",
    "component-invalid",
    "component-wrong-contract",
    "contract-newer-than-api",
    "component-unknown-import",
    "component-signature",
    "component-missing-export",
    "manifest-toml",
    "manifest-bad-id",
    "manifest-bad-version",
    "manifest-unknown-right",
    "manifest-net-without-hosts",
    "manifest-hosts-without-net",
    "manifest-bad-host",
    "manifest-bad-memory",
    "manifest-bad-data",
    "manifest-empty",
];
