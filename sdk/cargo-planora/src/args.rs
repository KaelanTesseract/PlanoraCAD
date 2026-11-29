//! Der Aufruf: ein kleiner eigener Leser, keine Argument-Bibliothek.

use crate::fehler::Fehler;
use std::path::PathBuf;

/// Was der Nutzer verlangt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Befehl {
    /// `new <name> [--sdk-path <pfad> | --sdk-git <url> [--tag <tag>]]`
    New {
        name: String,
        sdk_path: Option<PathBuf>,
        sdk_git: Option<String>,
        tag: Option<String>,
    },
    /// `build [--release] [--manifest-path <Cargo.toml>]`
    Build {
        release: bool,
        manifest: Option<PathBuf>,
    },
    /// `pack [--manifest-path <Cargo.toml>] [--out <ordner>]` (kommt mit Task 8)
    Pack {
        manifest: Option<PathBuf>,
        out: Option<PathBuf>,
    },
    /// `check [--manifest-path <Cargo.toml>]` (kommt mit Task 9)
    Check { manifest: Option<PathBuf> },
    /// `--help`, `help`, kein Befehl; mit Befehlsname die Hilfe dazu.
    Help { befehl: Option<String> },
    /// `--version`
    Version,
}

/// Liest die Argumente ohne Programmnamen. Ruft Cargo `cargo planora …` auf, ist das erste Wort
/// „planora“ und wird übersprungen.
pub fn parse(args: &[String]) -> Result<Befehl, Fehler> {
    let args = match args.first().map(String::as_str) {
        Some("planora") => &args[1..],
        _ => args,
    };
    let Some(erst) = args.first() else {
        return Ok(Befehl::Help { befehl: None });
    };
    let rest = &args[1..];
    match erst.as_str() {
        "-h" | "--help" => Ok(Befehl::Help { befehl: None }),
        "help" => Ok(Befehl::Help {
            befehl: rest.first().cloned(),
        }),
        "-V" | "--version" => Ok(Befehl::Version),
        "new" => new(rest),
        "build" => build(rest),
        "pack" => pack(rest),
        "check" => check(rest),
        andere => Err(Fehler::neu("unknown-command").mit("command", andere)),
    }
}

/// Die Teile eines Befehls: Optionen mit Wert, Schalter und Wörter ohne Strich.
struct Leser<'a> {
    rest: &'a [String],
    i: usize,
}

/// Ein Wort der Eingabe.
enum Wort {
    /// `--name` (mit Wert, falls als `--name=wert` geschrieben)
    Option(String, Option<String>),
    Wert(String),
}

impl<'a> Leser<'a> {
    fn neu(rest: &'a [String]) -> Leser<'a> {
        Leser { rest, i: 0 }
    }

    fn weiter(&mut self) -> Option<Wort> {
        let w = self.rest.get(self.i)?;
        self.i += 1;
        if let Some(o) = w.strip_prefix("--").filter(|o| !o.is_empty()) {
            return Some(match o.split_once('=') {
                Some((n, v)) => Wort::Option(format!("--{n}"), Some(v.to_string())),
                None => Wort::Option(w.clone(), None),
            });
        }
        if w.starts_with('-') && w.len() > 1 {
            return Some(Wort::Option(w.clone(), None));
        }
        Some(Wort::Wert(w.clone()))
    }

    /// Der Wert einer Option: hinter `=` oder das nächste Wort.
    fn wert(&mut self, name: &str, inline: Option<String>) -> Result<String, Fehler> {
        if let Some(v) = inline {
            return Ok(v);
        }
        match self.rest.get(self.i) {
            Some(v) if !v.starts_with('-') || v == "-" => {
                self.i += 1;
                Ok(v.clone())
            }
            _ => Err(Fehler::neu("missing-value").mit("option", name)),
        }
    }
}

fn unbekannt(name: &str) -> Fehler {
    Fehler::neu("unknown-option").mit("option", name)
}

/// Schalter, die keinen Wert nehmen, dürfen nicht mit `=` kommen.
fn ohne_wert(name: &str, inline: &Option<String>) -> Result<(), Fehler> {
    match inline {
        None => Ok(()),
        Some(_) => Err(unbekannt(name)),
    }
}

fn hilfe(name: &str) -> Befehl {
    Befehl::Help {
        befehl: Some(name.to_string()),
    }
}

fn new(rest: &[String]) -> Result<Befehl, Fehler> {
    let mut l = Leser::neu(rest);
    let (mut name, mut sdk_path, mut sdk_git, mut tag) = (None, None, None, None);
    while let Some(w) = l.weiter() {
        match w {
            Wort::Option(o, inline) => match o.as_str() {
                "-h" | "--help" => return Ok(hilfe("new")),
                "--sdk-path" => sdk_path = Some(PathBuf::from(l.wert(&o, inline)?)),
                "--sdk-git" => sdk_git = Some(l.wert(&o, inline)?),
                "--tag" => tag = Some(l.wert(&o, inline)?),
                _ => return Err(unbekannt(&o)),
            },
            Wort::Wert(v) => {
                if name.replace(v.clone()).is_some() {
                    return Err(Fehler::neu("unexpected-argument").mit("argument", v));
                }
            }
        }
    }
    let name = name.ok_or_else(|| Fehler::neu("missing-name"))?;
    if sdk_path.is_some() && sdk_git.is_some() {
        return Err(Fehler::neu("option-conflict")
            .mit("first", "--sdk-path")
            .mit("second", "--sdk-git"));
    }
    if tag.is_some() && sdk_git.is_none() {
        return Err(Fehler::neu("tag-without-git"));
    }
    Ok(Befehl::New {
        name,
        sdk_path,
        sdk_git,
        tag,
    })
}

/// Die gemeinsame Schleife von `build`, `pack` und `check`: `--manifest-path` (und was der Befehl
/// sonst kennt, über `sonst`).
fn mit_manifest(
    name: &str,
    rest: &[String],
    mut sonst: impl FnMut(&mut Leser, &str, Option<String>) -> Result<bool, Fehler>,
) -> Result<Result<Option<PathBuf>, Befehl>, Fehler> {
    let mut l = Leser::neu(rest);
    let mut manifest = None;
    while let Some(w) = l.weiter() {
        match w {
            Wort::Option(o, inline) => match o.as_str() {
                "-h" | "--help" => return Ok(Err(hilfe(name))),
                "--manifest-path" => manifest = Some(PathBuf::from(l.wert(&o, inline)?)),
                _ => {
                    if !sonst(&mut l, &o, inline)? {
                        return Err(unbekannt(&o));
                    }
                }
            },
            Wort::Wert(v) => return Err(Fehler::neu("unexpected-argument").mit("argument", v)),
        }
    }
    Ok(Ok(manifest))
}

fn build(rest: &[String]) -> Result<Befehl, Fehler> {
    let mut release = false;
    let r = mit_manifest("build", rest, |_, o, inline| {
        if o == "--release" {
            ohne_wert(o, &inline)?;
            release = true;
            return Ok(true);
        }
        Ok(false)
    })?;
    match r {
        Ok(manifest) => Ok(Befehl::Build { release, manifest }),
        Err(hilfe) => Ok(hilfe),
    }
}

fn pack(rest: &[String]) -> Result<Befehl, Fehler> {
    let mut out = None;
    let r = mit_manifest("pack", rest, |l, o, inline| {
        if o == "--out" {
            out = Some(PathBuf::from(l.wert(o, inline)?));
            return Ok(true);
        }
        Ok(false)
    })?;
    match r {
        Ok(manifest) => Ok(Befehl::Pack { manifest, out }),
        Err(hilfe) => Ok(hilfe),
    }
}

fn check(rest: &[String]) -> Result<Befehl, Fehler> {
    match mit_manifest("check", rest, |_, _, _| Ok(false))? {
        Ok(manifest) => Ok(Befehl::Check { manifest }),
        Err(hilfe) => Ok(hilfe),
    }
}
