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

/// Das Verzeichnis für Gebautes und die Wurzel des Arbeitsbereichs aus `cargo metadata`; das
/// Paket muss dazugehören.
fn metadata(manifest: &Path) -> Result<(PathBuf, PathBuf), Fehler> {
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
    let pfad = |feld: &str| {
        v[feld]
            .as_str()
            .map(PathBuf::from)
            .ok_or_else(|| Fehler::neu("metadata-failed").mit("error", feld))
    };
    Ok((pfad("target_directory")?, pfad("workspace_root")?))
}

/// CARGO_HOME (dort liegen die Quellen der Bibliotheken aus der Registry): die Umgebung, sonst
/// `.cargo` im Benutzerordner, wie Cargo selbst sucht.
fn cargo_home() -> Option<PathBuf> {
    std::env::var_os("CARGO_HOME")
        .filter(|h| !h.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::home_dir().map(|h| h.join(".cargo")))
}

/// Die Flags `--remap-path-prefix` für den Bau. Ohne sie stehen in `plugin.wasm` (Panik-Texte,
/// mit `debug` auch DWARF) die Pfade des Arbeitsbereichs und von CARGO_HOME: Dieselben Quellen
/// ergäben an anderer Stelle andere Bytes, und das Paket verriete lokale Pfade (etwa den
/// Benutzernamen). Feste Platzhalter: `/cargo` und `/plugin`.
pub fn remap_flags(arbeitsbereich: &Path, cargo_home: Option<&Path>) -> Vec<String> {
    let mut flags = Vec::new();
    if let Some(h) = cargo_home {
        flags.push(format!("--remap-path-prefix={}=/cargo", h.display()));
    }
    flags.push(format!(
        "--remap-path-prefix={}=/plugin",
        arbeitsbereich.display()
    ));
    flags
}

/// Wie die Flags zu `cargo build` kommen.
#[derive(Debug, PartialEq, Eq)]
pub enum Flags {
    /// Als `CARGO_ENCODED_RUSTFLAGS` (Trenner 0x1f): Standen schon Flags in der Umgebung, gelten
    /// bei Cargo nur diese, die neuen kommen dahinter.
    Umgebung(String),
    /// Als `--config build.rustflags=[…]`: Cargo fügt sie zu den Flags aus seinen
    /// Konfigurationsdateien (siehe [`config_pruefen`]).
    Config(String),
    /// Ohne Umschreiben der Pfade (die Konfiguration des Nutzers lässt kein `--config` zu).
    Keine,
}

/// Fügt `neu` zu den Flags der Umgebung (`CARGO_ENCODED_RUSTFLAGS` vor `RUSTFLAGS`, wie bei
/// Cargo); ohne solche über `--config`. Spätere Flags `--remap-path-prefix` gehen bei rustc vor.
pub fn flags_fuer(neu: &[String], encoded: Option<String>, rustflags: Option<String>) -> Flags {
    let vorhanden: Option<Vec<String>> = match (encoded, rustflags) {
        (Some(e), _) => Some(
            e.split('\u{1f}')
                .filter(|f| !f.is_empty())
                .map(String::from)
                .collect(),
        ),
        (None, Some(r)) => Some(r.split_whitespace().map(String::from).collect()),
        (None, None) => None,
    };
    match vorhanden {
        Some(mut v) => {
            v.extend(neu.iter().cloned());
            Flags::Umgebung(v.join("\u{1f}"))
        }
        // Eine JSON-Liste von Texten ist auch gültiges TOML.
        None => Flags::Config(format!(
            "build.rustflags={}",
            serde_json::to_string(neu).unwrap_or_else(|_| "[]".into())
        )),
    }
}

/// Lässt Cargo die Flags aus `--config` mit der Konfiguration des Nutzers zusammenführen? Steht
/// dort `build.rustflags` als Text statt als Liste (erlaubt), lehnt Cargo das ab („failed to merge
/// … expected string, but found array“) und jeder Bau scheitert. Das prüft ein `cargo metadata`
/// mit demselben `--config` im selben Ordner `ordner` (Cargo sucht seine Konfiguration vom
/// aktuellen Ordner aus, nicht vom Manifest; lädt sie wie der Bau, baut aber nichts).
/// `Err` mit der Ausgabe von Cargo, wenn genau dieser Fehler kommt; andere Fehler meldet der Bau.
pub fn config_pruefen(manifest: &Path, config: &str, ordner: &Path) -> Result<(), String> {
    let out = cargo()
        .current_dir(ordner)
        .args(["metadata", "--format-version", "1", "--no-deps", "--config"])
        .arg(config)
        .arg("--manifest-path")
        .arg(manifest)
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .output();
    match out {
        Ok(o) if !o.status.success() => {
            let fehler = String::from_utf8_lossy(&o.stderr).into_owned();
            if ist_merge_fehler(&fehler) {
                Err(fehler)
            } else {
                Ok(())
            }
        }
        _ => Ok(()),
    }
}

/// Ist die Ausgabe von Cargo der Fehler beim Zusammenführen der Konfiguration?
pub fn ist_merge_fehler(stderr: &str) -> bool {
    stderr.contains("failed to merge")
}

/// Ruft `cargo build` und gibt die gebaute `.wasm` des Pakets zurück (aus der Meldung
/// `compiler-artifact`, nicht aus einem geratenen Pfad).
fn cargo_build(
    manifest: &Path,
    release: bool,
    ziel: ZielStand,
    flags: Flags,
) -> Result<PathBuf, Fehler> {
    let mut cmd = cargo();
    cmd.args([
        "build",
        "--target",
        ZIEL,
        "--message-format=json-render-diagnostics",
    ]);
    match flags {
        Flags::Umgebung(f) => {
            cmd.env("CARGO_ENCODED_RUSTFLAGS", f)
                .env_remove("RUSTFLAGS");
        }
        Flags::Config(c) => {
            cmd.arg("--config").arg(c);
        }
        Flags::Keine => {}
    }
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
    let (target, arbeitsbereich) = metadata(&manifest)?;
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
    let flags = flags_fuer(
        &remap_flags(&arbeitsbereich, cargo_home().as_deref()),
        std::env::var("CARGO_ENCODED_RUSTFLAGS").ok(),
        std::env::var("RUSTFLAGS").ok(),
    );
    // Das Umschreiben der Pfade darf einen Bau nie verhindern.
    let flags = match flags {
        Flags::Config(c)
            if std::env::current_dir()
                .is_ok_and(|ordner| config_pruefen(&manifest, &c, &ordner).is_err()) =>
        {
            let s = crate::texte::sprache();
            eprintln!("warning: {}", crate::texte::text(s, "remap-skipped", &[]));
            Flags::Keine
        }
        f => f,
    };
    let wasm = cargo_build(&manifest, release, ziel, flags)?;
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
