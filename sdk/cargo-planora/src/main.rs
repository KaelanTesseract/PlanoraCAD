//! `cargo-planora`: der Cargo-Befehl `cargo planora …` (Aufruf: `cargo planora new|build|pack|check`).

use cargo_planora::texte::fehler_text;
use cargo_planora::{
    Befehl, Fehler, SdkQuelle, Sprache, build, new_mit, pack, parse, sprache, text,
};
use std::path::Path;
use std::process::ExitCode;

fn main() -> ExitCode {
    let s = sprache();
    let args: Vec<String> = std::env::args().skip(1).collect();
    match lauf(s, &args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {}", fehler_text(s, &e));
            ExitCode::FAILURE
        }
    }
}

fn lauf(s: Sprache, args: &[String]) -> Result<(), Fehler> {
    match parse(args)? {
        Befehl::Help { befehl } => {
            let key = match befehl.as_deref() {
                Some("new") => "help-new",
                Some("build") => "help-build",
                Some("pack") => "help-pack",
                Some("check") => "help-check",
                _ => "help",
            };
            println!("{}", text(s, key, &[]));
        }
        Befehl::Version => println!("cargo-planora {}", env!("CARGO_PKG_VERSION")),
        Befehl::New {
            name,
            sdk_path,
            sdk_git,
            tag,
        } => {
            let quelle = match (sdk_path, sdk_git) {
                (Some(p), _) => SdkQuelle::Pfad(p),
                (None, Some(url)) => SdkQuelle::Git { url, tag },
                (None, None) => SdkQuelle::Version,
            };
            let dir = new_mit(&name, Path::new("."), &quelle)?;
            println!(
                "{}",
                text(
                    s,
                    "new-done",
                    &[
                        ("id", format!("local.{name}")),
                        ("path", dir.display().to_string()),
                        ("name", name),
                    ]
                )
            );
        }
        Befehl::Build { release, manifest } => {
            let g = build(manifest.as_deref(), release)?;
            println!(
                "{}",
                text(
                    s,
                    "build-done",
                    &[
                        ("id", g.id),
                        ("version", g.version),
                        ("path", g.dir.display().to_string()),
                        ("bytes", g.wasm_bytes.to_string()),
                    ]
                )
            );
        }
        Befehl::Pack { manifest, out } => {
            let datei = pack(manifest.as_deref(), out.as_deref())?;
            let bytes = std::fs::metadata(&datei).map(|m| m.len()).unwrap_or(0);
            println!(
                "{}",
                text(
                    s,
                    "pack-done",
                    &[
                        ("path", datei.display().to_string()),
                        ("bytes", bytes.to_string()),
                    ]
                )
            );
        }
        Befehl::Check { .. } => return Err(Fehler::neu("not-yet").mit("command", "check")),
    }
    Ok(())
}
