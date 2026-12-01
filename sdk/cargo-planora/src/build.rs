//! `cargo planora build`: baut das Plug-in für `wasm32-wasip2` und legt den Ordner an, den
//! PlanoraCAD („Aus Ordner laden…“) lädt: `<target>/planora/<id>/`.

use crate::fehler::Fehler;
use planora_plugin_package::Manifest;
use planora_plugin_package::license_list::LICENSES_NAME;
use serde_json::Value;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub(crate) const ZIEL: &str = "wasm32-wasip2";

/// Ist das Ziel `wasm32-wasip2` installiert?
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ZielStand {
    Da,
    Fehlt,
    /// Ohne `rustup` (anderer Weg, Rust zu installieren) lässt es sich nicht feststellen.
    Unbekannt,
}

/// Das Ergebnis eines Baus.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gebaut {
    pub id: String,
    pub version: String,
    /// Der geschriebene Ordner `<target>/planora/<id>/`.
    pub dir: PathBuf,
    pub wasm_bytes: u64,
}

pub(crate) fn cargo() -> Command {
    Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()))
}

/// Die Cargo.toml: die angegebene oder die erste beim Aufwärtssuchen vom aktuellen Ordner aus.
pub(crate) fn manifest_suchen(manifest: Option<&Path>) -> Result<PathBuf, Fehler> {
    if let Some(m) = manifest {
        return if m.is_file() {
            Ok(m.to_path_buf())
        } else {
            Err(Fehler::neu("no-manifest").mit("path", m.display()))
        };
    }
    let start = std::env::current_dir().map_err(|e| Fehler::io(Path::new("."), &e))?;
    let mut dir = Some(start.as_path());
    while let Some(d) = dir {
        let m = d.join("Cargo.toml");
        if m.is_file() {
            return Ok(m);
        }
        dir = d.parent();
    }
    Err(Fehler::neu("no-manifest").mit("path", start.join("Cargo.toml").display()))
}

/// Gleiche Datei trotz verschiedener Schreibweise (Windows: `\\?\`, Groß-/Kleinschreibung)?
pub(crate) fn gleich(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => a == b,
    }
}

/// Fragt `rustup` im Ordner der Crate (dort kann eine `rust-toolchain.toml` eine andere
/// Werkzeugkette wählen als im aktuellen Ordner), ob das Ziel `wasm32-wasip2` installiert ist.
pub fn ziel_pruefen(crate_dir: &Path) -> ZielStand {
    let Ok(out) = Command::new("rustup")
        .args(["target", "list", "--installed"])
        .current_dir(crate_dir)
        .stderr(Stdio::null())
        .output()
    else {
        return ZielStand::Unbekannt;
    };
    if !out.status.success() {
        return ZielStand::Unbekannt;
    }
    if String::from_utf8_lossy(&out.stdout)
        .lines()
        .any(|l| l.trim() == ZIEL)
    {
        ZielStand::Da
    } else {
        ZielStand::Fehlt
    }
}

/// Das Verzeichnis für Gebautes und den Pfad der Cargo.toml des Pakets aus `cargo metadata`.
fn metadata(manifest: &Path) -> Result<PathBuf, Fehler> {
    let out = cargo()
        .args([
            "metadata",
            "--format-version",
            "1",
            "--no-deps",
            "--manifest-path",
        ])
        .arg(manifest)
        .stderr(Stdio::piped())
        .output()
        .map_err(|e| Fehler::neu("cargo-failed").mit("error", e))?;
    if !out.status.success() {
        return Err(Fehler::neu("metadata-failed")
            .mit("error", String::from_utf8_lossy(&out.stderr).trim()));
    }
    let v: Value = serde_json::from_slice(&out.stdout)
        .map_err(|e| Fehler::neu("metadata-failed").mit("error", e))?;
    let ist_paket = v["packages"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|p| p["manifest_path"].as_str())
        .any(|p| gleich(Path::new(p), manifest));
    if !ist_paket {
        return Err(Fehler::neu("no-package").mit("path", manifest.display()));
    }
    v["target_directory"]
        .as_str()
        .map(PathBuf::from)
        .ok_or_else(|| Fehler::neu("metadata-failed").mit("error", "target_directory"))
}

/// Ruft `cargo build` und gibt die gebaute `.wasm` des Pakets zurück (aus der Meldung
/// `compiler-artifact`, nicht aus einem geratenen Pfad).
fn cargo_build(manifest: &Path, release: bool, ziel: ZielStand) -> Result<PathBuf, Fehler> {
    let mut cmd = cargo();
    cmd.args([
        "build",
        "--target",
        ZIEL,
        "--message-format=json-render-diagnostics",
    ]);
    if release {
        cmd.arg("--release");
    }
    let mut kind = cmd
        .arg("--manifest-path")
        .arg(manifest)
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .map_err(|e| Fehler::neu("cargo-failed").mit("error", e))?;
    let mut wasm = None;
    let stdout = kind.stdout.take().expect("stdout ist umgeleitet");
    for zeile in BufReader::new(stdout).lines() {
        let Ok(zeile) = zeile else { break };
        let Ok(v) = serde_json::from_str::<Value>(&zeile) else {
            continue;
        };
        if v["reason"] != "compiler-artifact" {
            continue;
        }
        let Some(m) = v["manifest_path"].as_str() else {
            continue;
        };
        if !gleich(Path::new(m), manifest) {
            continue;
        }
        let dateien = v["filenames"].as_array().into_iter().flatten();
        if let Some(f) = dateien
            .filter_map(Value::as_str)
            .find(|f| f.ends_with(".wasm"))
        {
            wasm = Some(PathBuf::from(f));
        }
    }
    let status = kind
        .wait()
        .map_err(|e| Fehler::neu("cargo-failed").mit("error", e))?;
    if !status.success() {
        // Ohne rustup ist das fehlende Ziel eine mögliche Ursache: dann steht der Hinweis dabei.
        let code = if ziel == ZielStand::Unbekannt {
            "build-failed-no-rustup"
        } else {
            "cargo-build-failed"
        };
        return Err(Fehler::neu(code).mit("status", status));
    }
    wasm.ok_or_else(|| Fehler::neu("no-wasm"))
}

/// Kopiert alle Dateien mit Endung `endung` aus `von` nach `nach` (flach). Fehlt `von`, passiert nichts.
fn kopieren(von: &Path, nach: &Path, endung: &str) -> Result<(), Fehler> {
    let Ok(eintraege) = std::fs::read_dir(von) else {
        return Ok(());
    };
    let mut dateien: Vec<PathBuf> = eintraege
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.is_file() && p.extension().is_some_and(|e| e == endung))
        .collect();
    dateien.sort();
    if dateien.is_empty() {
        return Ok(());
    }
    std::fs::create_dir_all(nach).map_err(|e| Fehler::io(nach, &e))?;
    for d in dateien {
        let ziel = nach.join(d.file_name().expect("Datei hat einen Namen"));
        std::fs::copy(&d, &ziel).map_err(|e| Fehler::io(&d, &e))?;
    }
    Ok(())
}

/// Baut das Plug-in und schreibt `<target>/planora/<id>/` mit `plugin.toml`, `plugin.wasm`,
/// `languages/*.ftl`, `icons/*.png` und `*.svg` und `licenses.toml` (die Lizenzen aller Bibliotheken des
/// Plug-ins). Der Ordner wird vorher geleert.
pub fn build(manifest: Option<&Path>, release: bool) -> Result<Gebaut, Fehler> {
    build_mit(manifest, release, &ziel_pruefen)
}

/// Wie [`build`], mit austauschbarer Prüfung des Ziels (für Tests ohne `rustup`).
pub fn build_mit(
    manifest: Option<&Path>,
    release: bool,
    ziel: &dyn Fn(&Path) -> ZielStand,
) -> Result<Gebaut, Fehler> {
    let manifest = manifest_suchen(manifest)?;
    let crate_dir = manifest
        .parent()
        .map(Path::to_path_buf)
        .filter(|d| !d.as_os_str().is_empty())
        .unwrap_or_else(|| PathBuf::from("."));
    let target = metadata(&manifest)?;
    let toml_pfad = crate_dir.join("plugin.toml");
    let toml_text = std::fs::read_to_string(&toml_pfad).map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            Fehler::neu("no-plugin-toml").mit("path", toml_pfad.display())
        } else {
            Fehler::io(&toml_pfad, &e)
        }
    })?;
    let m = Manifest::parse(&toml_text).map_err(|e| Fehler::von(&e))?;
    let ziel = ziel(&crate_dir);
    if ziel == ZielStand::Fehlt {
        return Err(Fehler::neu("target-missing"));
    }
    let wasm = cargo_build(&manifest, release, ziel)?;
    // Die Lizenzliste vor dem Leeren: scheitert `cargo metadata`, bleibt der alte Ordner ganz.
    let liste = crate::lizenzen::lizenzliste(&manifest)?;

    let dir = target.join("planora").join(&m.id);
    if dir.exists() {
        std::fs::remove_dir_all(&dir).map_err(|e| Fehler::io(&dir, &e))?;
    }
    std::fs::create_dir_all(&dir).map_err(|e| Fehler::io(&dir, &e))?;
    std::fs::write(dir.join("plugin.toml"), &toml_text)
        .map_err(|e| Fehler::io(&dir.join("plugin.toml"), &e))?;
    let ziel_wasm = dir.join("plugin.wasm");
    let wasm_bytes = std::fs::copy(&wasm, &ziel_wasm).map_err(|e| Fehler::io(&wasm, &e))?;
    kopieren(&crate_dir.join("languages"), &dir.join("languages"), "ftl")?;
    kopieren(&crate_dir.join("icons"), &dir.join("icons"), "png")?;
    kopieren(&crate_dir.join("icons"), &dir.join("icons"), "svg")?;
    let lizenzen = dir.join(LICENSES_NAME);
    std::fs::write(&lizenzen, liste.to_toml()).map_err(|e| Fehler::io(&lizenzen, &e))?;
    Ok(Gebaut {
        id: m.id,
        version: m.version.to_string(),
        dir,
        wasm_bytes,
    })
}
