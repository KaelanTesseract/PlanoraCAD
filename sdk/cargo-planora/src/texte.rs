//! Texte von `cargo planora`: eine kleine Tabelle Deutsch/Englisch nach der Systemsprache
//! (`PLANORA_LANG`, sonst die Sprache des Systems, sonst Englisch). Platzhalter sind `{name}`.

use crate::fehler::Fehler;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sprache {
    De,
    En,
}

/// Die Sprache aus `PLANORA_LANG`, sonst aus dem System, sonst Englisch.
pub fn sprache() -> Sprache {
    let lang = std::env::var("PLANORA_LANG")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .or_else(sys_locale::get_locale)
        .unwrap_or_default();
    von_kennzeichen(&lang)
}

fn von_kennzeichen(lang: &str) -> Sprache {
    if lang.trim().to_ascii_lowercase().starts_with("de") {
        Sprache::De
    } else {
        Sprache::En
    }
}

/// Der Text zu einer Kennung mit eingesetzten Werten. Unbekannte Kennungen kommen unverändert zurück.
pub fn text(s: Sprache, code: &str, args: &[(&str, String)]) -> String {
    let Some((_, de, en)) = TABELLE.iter().find(|(k, _, _)| *k == code) else {
        return code.to_string();
    };
    let mut out = match s {
        Sprache::De => de,
        Sprache::En => en,
    }
    .to_string();
    for (name, wert) in args {
        out = out.replace(&format!("{{{name}}}"), wert);
    }
    out
}

/// Der Text eines Fehlers.
pub fn fehler_text(s: Sprache, e: &Fehler) -> String {
    text(s, e.code, &e.args)
}

/// Kennung, Deutsch, Englisch.
pub const TABELLE: &[(&str, &str, &str)] = &[
    // Fehler
    (
        "unknown-command",
        "Unbekannter Befehl „{command}“. `cargo planora --help` zeigt die Befehle.",
        "Unknown command “{command}”. `cargo planora --help` lists the commands.",
    ),
    (
        "unknown-option",
        "Unbekannte Option „{option}“. `cargo planora --help` zeigt die Optionen.",
        "Unknown option “{option}”. `cargo planora --help` lists the options.",
    ),
    (
        "missing-value",
        "Die Option „{option}“ braucht einen Wert.",
        "The option “{option}” needs a value.",
    ),
    (
        "missing-name",
        "Es fehlt der Name des Plug-ins: `cargo planora new <name>`.",
        "The plug-in name is missing: `cargo planora new <name>`.",
    ),
    (
        "unexpected-argument",
        "Unerwartetes Argument „{argument}“.",
        "Unexpected argument “{argument}”.",
    ),
    (
        "option-conflict",
        "Die Optionen „{first}“ und „{second}“ passen nicht zusammen.",
        "The options “{first}” and “{second}” cannot be used together.",
    ),
    (
        "tag-without-git",
        "„--tag“ gibt es nur zusammen mit „--sdk-git“.",
        "“--tag” only works together with “--sdk-git”.",
    ),
    (
        "bad-name",
        "„{name}“ ist kein gültiger Name: erlaubt sind Kleinbuchstaben, Ziffern und „-“, am Anfang ein Buchstabe, höchstens 57 Zeichen.",
        "“{name}” is not a valid name: use lowercase letters, digits and “-”, starting with a letter, at most 57 characters.",
    ),
    (
        "dir-exists",
        "Der Ordner „{path}“ gibt es schon. `cargo planora new` legt nur neue Ordner an.",
        "The folder “{path}” already exists. `cargo planora new` only creates new folders.",
    ),
    (
        "io",
        "Fehler bei „{path}“: {error}",
        "Error at “{path}”: {error}",
    ),
    (
        "no-manifest",
        "Keine Cargo.toml gefunden (gesucht: {path}). Rufe den Befehl im Ordner des Plug-ins auf oder gib `--manifest-path` an.",
        "No Cargo.toml found (looked for: {path}). Run the command in the plug-in folder or pass `--manifest-path`.",
    ),
    (
        "no-package",
        "„{path}“ gehört zu keiner Crate (nur ein Arbeitsbereich?). Gib mit `--manifest-path` die Cargo.toml des Plug-ins an.",
        "“{path}” is not a crate (only a workspace?). Pass the Cargo.toml of the plug-in with `--manifest-path`.",
    ),
    (
        "no-plugin-toml",
        "Neben der Cargo.toml fehlt die plugin.toml („{path}“).",
        "There is no plugin.toml next to Cargo.toml (“{path}”).",
    ),
    (
        "no-wasm",
        "Cargo hat keine .wasm-Datei gebaut. Prüfe, ob in der Cargo.toml `crate-type = [\"cdylib\", \"rlib\"]` steht.",
        "Cargo did not build a .wasm file. Check that Cargo.toml has `crate-type = [\"cdylib\", \"rlib\"]`.",
    ),
    (
        "target-missing",
        "Das Ziel wasm32-wasip2 fehlt. Installiere es mit: rustup target add wasm32-wasip2",
        "The target wasm32-wasip2 is missing. Install it with: rustup target add wasm32-wasip2",
    ),
    (
        "cargo-failed",
        "Cargo ließ sich nicht starten: {error}",
        "Cargo could not be started: {error}",
    ),
    (
        "cargo-build-failed",
        "Der Bau ist fehlgeschlagen (Cargo meldete {status}). Die Meldungen stehen oben.",
        "The build failed (cargo reported {status}). The messages are above.",
    ),
    (
        "metadata-failed",
        "`cargo metadata` ist fehlgeschlagen: {error}",
        "`cargo metadata` failed: {error}",
    ),
    (
        "not-yet",
        "Der Befehl „{command}“ gibt es in dieser Fassung noch nicht.",
        "The command “{command}” is not available in this version yet.",
    ),
    // Fehler des Manifests (plugin.toml)
    (
        "manifest-toml",
        "plugin.toml ist kein gültiges TOML: {error}",
        "plugin.toml is not valid TOML: {error}",
    ),
    (
        "manifest-bad-id",
        "plugin.toml: „{id}“ ist keine gültige Kennung (Muster: org.name, Kleinbuchstaben, Ziffern, Punkte, „-“, höchstens 64 Zeichen).",
        "plugin.toml: “{id}” is not a valid id (pattern: org.name, lowercase letters, digits, dots, “-”, at most 64 characters).",
    ),
    (
        "manifest-bad-version",
        "plugin.toml: „{version}“ ist keine gültige Version (z. B. 1.2.3).",
        "plugin.toml: “{version}” is not a valid version (for example 1.2.3).",
    ),
    (
        "manifest-unknown-right",
        "plugin.toml: unbekanntes Recht „{right}“.",
        "plugin.toml: unknown right “{right}”.",
    ),
    (
        "manifest-net-without-hosts",
        "plugin.toml: das Recht „net“ braucht eine Liste `net-hosts`.",
        "plugin.toml: the right “net” needs a `net-hosts` list.",
    ),
    (
        "manifest-hosts-without-net",
        "plugin.toml: `net-hosts` gibt es nur mit dem Recht „net“.",
        "plugin.toml: `net-hosts` only works with the right “net”.",
    ),
    (
        "manifest-bad-host",
        "plugin.toml: „{host}“ ist kein gültiger Rechnername.",
        "plugin.toml: “{host}” is not a valid host name.",
    ),
    (
        "manifest-bad-memory",
        "plugin.toml: `memory-mb` = {value} liegt nicht zwischen 1 und 4096.",
        "plugin.toml: `memory-mb` = {value} is not between 1 and 4096.",
    ),
    (
        "manifest-bad-data",
        "plugin.toml: `data-mb` = {value} liegt nicht zwischen 1 und 16384.",
        "plugin.toml: `data-mb` = {value} is not between 1 and 16384.",
    ),
    (
        "manifest-empty",
        "plugin.toml: das Feld „{field}“ darf nicht leer sein.",
        "plugin.toml: the field “{field}” must not be empty.",
    ),
    // Meldungen
    (
        "new-done",
        "Plug-in „{id}“ angelegt in {path}.\nNächste Schritte:\n  cd {name}\n  cargo test\n  cargo planora build",
        "Plug-in “{id}” created in {path}.\nNext steps:\n  cd {name}\n  cargo test\n  cargo planora build",
    ),
    (
        "build-done",
        "{id} {version} gebaut: {path} (plugin.wasm: {bytes} Bytes)",
        "{id} {version} built: {path} (plugin.wasm: {bytes} bytes)",
    ),
    // Hilfe
    (
        "help",
        "cargo planora – Plug-ins für PlanoraCAD anlegen und bauen\n\n\
Aufruf:\n  cargo planora <befehl> [optionen]\n\n\
Befehle:\n  new <name>   legt ein neues Plug-in an (Ordner <name>)\n  build        baut das Plug-in nach <target>/planora/<id>/\n  pack         packt das Plug-in in eine .planora-Datei (in Arbeit)\n  check        prüft das Plug-in (in Arbeit)\n\n\
`cargo planora <befehl> --help` erklärt einen Befehl. Die Sprache folgt dem System; `PLANORA_LANG=de` oder `en` überschreibt sie.",
        "cargo planora – create and build plug-ins for PlanoraCAD\n\n\
Usage:\n  cargo planora <command> [options]\n\n\
Commands:\n  new <name>   create a new plug-in (folder <name>)\n  build        build the plug-in into <target>/planora/<id>/\n  pack         pack the plug-in into a .planora file (in progress)\n  check        check the plug-in (in progress)\n\n\
`cargo planora <command> --help` explains one command. The language follows the system; `PLANORA_LANG=de` or `en` overrides it.",
    ),
    (
        "help-new",
        "cargo planora new <name> [--sdk-path <pfad>] [--sdk-git <url> [--tag <tag>]]\n\n\
Legt den Ordner <name> mit einem lauffähigen Plug-in an (Kennung local.<name>). Der Name besteht aus Kleinbuchstaben, Ziffern und „-“ und beginnt mit einem Buchstaben.\n\n\
  --sdk-path <pfad>   nimmt das SDK (planora-plugin) aus diesem Ordner\n  --sdk-git <url>     nimmt das SDK aus diesem Git-Archiv (mit --tag <tag> eine feste Fassung)\n\n\
Ohne Angabe steht die Version von planora-plugin von crates.io in der Cargo.toml; die gibt es erst nach dem Release, bis dahin ist --sdk-git nötig.",
        "cargo planora new <name> [--sdk-path <path>] [--sdk-git <url> [--tag <tag>]]\n\n\
Creates the folder <name> with a working plug-in (id local.<name>). The name uses lowercase letters, digits and “-” and starts with a letter.\n\n\
  --sdk-path <path>   take the SDK (planora-plugin) from this folder\n  --sdk-git <url>     take the SDK from this Git repository (with --tag <tag> a fixed version)\n\n\
Without either, Cargo.toml names the crates.io version of planora-plugin; it exists only after the release, until then --sdk-git is needed.",
    ),
    (
        "help-build",
        "cargo planora build [--release] [--manifest-path <Cargo.toml>]\n\n\
Baut das Plug-in für wasm32-wasip2 und legt plugin.toml, plugin.wasm, languages/*.ftl und icons/*.png nach <target>/planora/<id>/. Der Ordner wird vorher geleert. In PlanoraCAD lädt „Aus Ordner laden…“ genau diesen Ordner.",
        "cargo planora build [--release] [--manifest-path <Cargo.toml>]\n\n\
Builds the plug-in for wasm32-wasip2 and writes plugin.toml, plugin.wasm, languages/*.ftl and icons/*.png to <target>/planora/<id>/. The folder is emptied first. In PlanoraCAD, “Load from folder…” takes exactly this folder.",
    ),
    (
        "help-pack",
        "cargo planora pack [--manifest-path <Cargo.toml>] [--out <ordner>]\n\nPackt das gebaute Plug-in in eine .planora-Datei (kommt mit der nächsten Fassung).",
        "cargo planora pack [--manifest-path <Cargo.toml>] [--out <folder>]\n\nPacks the built plug-in into a .planora file (comes with the next version).",
    ),
    (
        "help-check",
        "cargo planora check [--manifest-path <Cargo.toml>]\n\nPrüft das Plug-in wie PlanoraCAD beim Laden (kommt mit der nächsten Fassung).",
        "cargo planora check [--manifest-path <Cargo.toml>]\n\nChecks the plug-in the way PlanoraCAD does when loading it (comes with the next version).",
    ),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kennzeichen() {
        assert_eq!(von_kennzeichen("de-DE"), Sprache::De);
        assert_eq!(von_kennzeichen("DE"), Sprache::De);
        assert_eq!(von_kennzeichen("en-US"), Sprache::En);
        assert_eq!(von_kennzeichen(""), Sprache::En);
    }

    #[test]
    fn werte_werden_eingesetzt() {
        let t = text(Sprache::En, "unknown-option", &[("option", "--x".into())]);
        assert!(t.contains("--x") && !t.contains('{'));
    }
}
