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
    // Hinweise
    (
        "remap-skipped",
        "Pfade nicht umgeschrieben, weil `build.rustflags` in der Cargo-Konfiguration als Text steht (als Liste geschrieben geht es); das Paket kann lokale Pfade enthalten.",
        "Paths not rewritten because `build.rustflags` is a string in the Cargo configuration (write it as a list to fix this); the package may contain local paths.",
    ),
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
        "name-ends-with-dash",
        "„{name}“ endet auf „-“. Der Name darf nicht mit einem Bindestrich aufhören.",
        "“{name}” ends with “-”. The name must not end with a hyphen.",
    ),
    (
        "name-reserved",
        "„{name}“ ist als Name nicht möglich: Er ist unter Windows ein Gerätename (con, nul) oder gehört zu Rust selbst (core, std, test). Nimm einen anderen Namen.",
        "“{name}” cannot be used as a name: it is a device name on Windows (con, nul) or belongs to Rust itself (core, std, test). Pick another name.",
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
        "build-failed-no-rustup",
        "Der Bau ist fehlgeschlagen (Cargo meldete {status}). Die Meldungen stehen oben. `rustup` wurde nicht gefunden, darum ließ sich nicht prüfen, ob das Ziel wasm32-wasip2 installiert ist; fehlt es, installiere es mit deiner Rust-Verwaltung (mit rustup: rustup target add wasm32-wasip2).",
        "The build failed (cargo reported {status}). The messages are above. `rustup` was not found, so it could not be checked whether the target wasm32-wasip2 is installed; if it is missing, install it with your Rust toolchain manager (with rustup: rustup target add wasm32-wasip2).",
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
        "licenses-bad",
        "Die Lizenzliste (licenses.toml) ist nicht lesbar: {error}",
        "The license list (licenses.toml) cannot be read: {error}",
    ),
    (
        "licenses-too-large",
        "Die Lizenzliste (licenses.toml) ist größer als erlaubt ({max_mib} MiB).",
        "The license list (licenses.toml) is larger than allowed ({max_mib} MiB).",
    ),
    (
        "package-too-large",
        "Das Paket ist größer als erlaubt ({max_mib} MiB).",
        "The package is larger than allowed ({max_mib} MiB).",
    ),
    (
        "zip-read-too-large",
        "Eine Datei im Paket ist entpackt größer als erlaubt ({max_mib} MiB).",
        "A file in the package is larger than allowed when unpacked ({max_mib} MiB).",
    ),
    (
        "package-not-utf8",
        "Die Datei „{file}“ ist kein gültiger Text (UTF-8).",
        "The file “{file}” is not valid text (UTF-8).",
    ),
    (
        "duplicate-entry",
        "Das Paket enthält den Eintrag „{name}“ mehrmals.",
        "The package contains the entry “{name}” more than once.",
    ),
    // Befunde von `check`
    (
        "file-missing",
        "Im Entwicklerordner fehlt „{file}“.",
        "The developer folder has no “{file}”.",
    ),
    (
        "field-empty",
        "plugin.toml: das Feld „{field}“ ist leer.",
        "plugin.toml: the field “{field}” is empty.",
    ),
    (
        "api-wrong",
        "plugin.toml: api = „{have}“ lädt dieses Programm nicht; das SDK schreibt „{want}“.",
        "plugin.toml: api = “{have}” does not load in this program; the SDK writes “{want}”.",
    ),
    (
        "language-missing",
        "Die Sprachdatei languages/{lang}.ftl fehlt (de und en sind Pflicht).",
        "The language file languages/{lang}.ftl is missing (de and en are required).",
    ),
    (
        "language-syntax",
        "languages/{lang}.ftl ist kein gültiges Fluent: {error}",
        "languages/{lang}.ftl is not valid Fluent: {error}",
    ),
    (
        "language-keys-differ",
        "Nur in languages/{lang}.ftl stehen die Schlüssel: {keys}. Jeder Schlüssel gehört in de und en.",
        "Only languages/{lang}.ftl has the keys: {keys}. Every key belongs in both de and en.",
    ),
    (
        "icon-not-png",
        "Das Symbol „{file}“ ist kein lesbares PNG oder SVG.",
        "The icon “{file}” is not a readable PNG or SVG.",
    ),
    (
        "icon-too-large",
        "Das Symbol „{file}“ ist zu groß (höchstens 256 × 256 Pixel und 256 KiB; ein SVG höchstens 10 000 Knoten, 32 Ebenen tief, 200 zeichnende Elemente, 200 Malschichten (Füllung und Strich je eine), 16 KiB in d und points, 16 Verläufe mit je 8 stop und 32 zeichnende Elemente mit Verlauf, auch geerbt).",
        "The icon “{file}” is too large (at most 256 × 256 pixels and 256 KiB; an SVG at most 10,000 nodes, 32 levels deep, 200 drawing elements, 200 paint layers (fill and stroke one each), 16 KiB in d and points, 16 gradients with 8 stops each and 32 drawing elements painted with a gradient, inherited ones included).",
    ),
    (
        "icon-svg-unsafe",
        "Das SVG-Symbol „{file}“ enthält, was nicht auf der Liste steht: {what}. Erlaubt sind nur die Elemente svg, g, path, rect, circle, ellipse, line, polyline, polygon, defs, linearGradient, radialGradient, stop, title und desc und die Attribute fill, fill-opacity, fill-rule, stroke, stroke-width, stroke-opacity, stroke-linecap, stroke-linejoin, stroke-miterlimit, transform, d, x, y, width, height, rx, ry, cx, cy, r, x1, y1, x2, y2, points und id (kein opacity, kein Wert inherit), dazu viewBox, preserveAspectRatio und version an svg, gradientUnits, gradientTransform, spreadMethod, fx, fy, fr und href (auch xlink:href) an Verläufen sowie offset, stop-color und stop-opacity an stop. svg nur als Wurzel. url(#…) nur in fill und stroke auf einen Verlauf, href nur von Verlauf zu Verlauf, jede id einmal.",
        "The SVG icon “{file}” contains something not on the list: {what}. Only the elements svg, g, path, rect, circle, ellipse, line, polyline, polygon, defs, linearGradient, radialGradient, stop, title and desc and the attributes fill, fill-opacity, fill-rule, stroke, stroke-width, stroke-opacity, stroke-linecap, stroke-linejoin, stroke-miterlimit, transform, d, x, y, width, height, rx, ry, cx, cy, r, x1, y1, x2, y2, points and id are allowed (no opacity, no value inherit), plus viewBox, preserveAspectRatio and version on svg, gradientUnits, gradientTransform, spreadMethod, fx, fy, fr and href (also xlink:href) on gradients, and offset, stop-color and stop-opacity on stop. svg only as the root. url(#…) only in fill and stroke pointing to a gradient, href only from gradient to gradient, each id once.",
    ),
    (
        "wasm-too-large",
        "plugin.wasm ist größer als erlaubt ({max_mib} MiB).",
        "plugin.wasm is larger than allowed ({max_mib} MiB).",
    ),
    (
        "too-many-entries",
        "Das Paket hätte mehr als {max} Dateien.",
        "The package would hold more than {max} files.",
    ),
    (
        "license-not-gpl-compatible",
        "Die Lizenz „{license}“ ist nicht als GPL-3.0-verträglich bekannt. PlanoraCAD steht unter GPL-3.0; prüfe, ob du das Plug-in so weitergeben darfst.",
        "The license “{license}” is not known to be compatible with GPL-3.0. PlanoraCAD is GPL-3.0; check that you may distribute the plug-in this way.",
    ),
    (
        "not-a-component",
        "plugin.wasm ist keine WebAssembly-Komponente (Ziel wasm32-wasip2 nötig).",
        "plugin.wasm is not a WebAssembly component (target wasm32-wasip2 needed).",
    ),
    (
        "component-unreadable",
        "Die Komponente plugin.wasm lässt sich nicht lesen: {error}",
        "The component plugin.wasm cannot be read: {error}",
    ),
    (
        "component-invalid",
        "plugin.wasm ist ungültig, PlanoraCAD würde es nicht laden: {error}",
        "plugin.wasm is invalid; PlanoraCAD would not load it: {error}",
    ),
    (
        "contract-newer-than-api",
        "Die Komponente ist gegen planora:plugin@{contract} gebaut, plugin.toml nennt aber api = „{api}“. Setze api auf die Schnittstelle des SDK (cargo planora new schreibt sie) und baue neu.",
        "The component is built against planora:plugin@{contract}, but plugin.toml says api = “{api}”. Set api to the SDK's interface (cargo planora new writes it) and rebuild.",
    ),
    (
        "component-wrong-contract",
        "Die Komponente nutzt den Vertrag planora:plugin@{have}; dieses SDK hat einen anderen. Baue mit der passenden Version von planora-plugin neu.",
        "The component uses the contract planora:plugin@{have}; this SDK has a different one. Rebuild with the matching version of planora-plugin.",
    ),
    (
        "component-unknown-import",
        "Die Komponente importiert „{name}“; das bietet PlanoraCAD nicht an.",
        "The component imports “{name}”, which PlanoraCAD does not offer.",
    ),
    (
        "component-signature",
        "Die Funktion „{func}“ hat in der Komponente eine andere Signatur als im Vertrag.",
        "The function “{func}” has a different signature in the component than in the contract.",
    ),
    (
        "component-missing-export",
        "Die Komponente exportiert „{func}“ nicht; der Vertrag verlangt es.",
        "The component does not export “{func}”, which the contract requires.",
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
    ("check-error", "Fehler: {text}", "error: {text}"),
    ("check-hint", "Hinweis: {text}", "note: {text}"),
    (
        "check-done",
        "{id} {version} geprüft: {errors} Fehler, {hints} Hinweise.",
        "{id} {version} checked: {errors} errors, {hints} notes.",
    ),
    // Hilfe
    (
        "pack-done",
        "Paket geschrieben: {path} ({bytes} Bytes)",
        "Package written: {path} ({bytes} bytes)",
    ),
    (
        "help",
        "cargo planora – Plug-ins für PlanoraCAD anlegen und bauen\n\n\
Aufruf:\n  cargo planora <befehl> [optionen]\n\n\
Befehle:\n  new <name>   legt ein neues Plug-in an (Ordner <name>)\n  build        baut das Plug-in nach <target>/planora/<id>/\n  pack         baut im Release und packt <id>-<version>.pcplugin\n  check        prüft das Plug-in wie PlanoraCAD beim Laden\n\n\
`cargo planora <befehl> --help` erklärt einen Befehl. Die Sprache folgt dem System; `PLANORA_LANG=de` oder `en` überschreibt sie.",
        "cargo planora – create and build plug-ins for PlanoraCAD\n\n\
Usage:\n  cargo planora <command> [options]\n\n\
Commands:\n  new <name>   create a new plug-in (folder <name>)\n  build        build the plug-in into <target>/planora/<id>/\n  pack         build in release mode and pack <id>-<version>.pcplugin\n  check        check the plug-in the way PlanoraCAD does when loading it\n\n\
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
Baut das Plug-in für wasm32-wasip2 und legt plugin.toml, plugin.wasm, languages/*.ftl, icons/*.png, icons/*.svg und licenses.toml (Lizenzen und Texte aller Rust-Bibliotheken des Plug-ins) nach <target>/planora/<id>/. Der Ordner wird vorher geleert. In PlanoraCAD lädt „Aus Ordner laden…“ genau diesen Ordner.",
        "cargo planora build [--release] [--manifest-path <Cargo.toml>]\n\n\
Builds the plug-in for wasm32-wasip2 and writes plugin.toml, plugin.wasm, languages/*.ftl, icons/*.png, icons/*.svg and licenses.toml (licenses and texts of all Rust libraries of the plug-in) to <target>/planora/<id>/. The folder is emptied first. In PlanoraCAD, “Load from folder…” takes exactly this folder.",
    ),
    (
        "help-pack",
        "cargo planora pack [--manifest-path <Cargo.toml>] [--out <ordner>]\n\nBaut das Plug-in im Release und packt es zu <id>-<version>.pcplugin (Vorgabe: <target>/planora/, mit --out in den angegebenen Ordner). Ins Paket kommen plugin.toml, plugin.wasm, languages/*.ftl, icons/*.png, icons/*.svg und licenses.toml mit den Lizenzen und Texten aller Rust-Bibliotheken des Plug-ins. Vorher prüft es wie `cargo planora check`; bei einem Fehler wird keine Datei geschrieben.",
        "cargo planora pack [--manifest-path <Cargo.toml>] [--out <folder>]\n\nBuilds the plug-in in release mode and packs it as <id>-<version>.pcplugin (default: <target>/planora/, with --out into the given folder). The package holds plugin.toml, plugin.wasm, languages/*.ftl, icons/*.png, icons/*.svg and licenses.toml with the licenses and texts of all Rust libraries of the plug-in. It checks first like `cargo planora check`; on an error no file is written.",
    ),
    (
        "help-check",
        "cargo planora check [--manifest-path <Cargo.toml>]\n\nBaut das Plug-in (Debug) und prüft den Ordner <target>/planora/<id>/ wie PlanoraCAD beim Laden: plugin.toml und Pflichtfelder, api-Version, Sprachdateien (de und en mit denselben Schlüsseln), Symbole (PNG, höchstens 256 × 256 Pixel und 256 KiB), Paketgrenzen, die Lizenz (Hinweis, wenn sie nicht als GPL-verträglich bekannt ist) und die Komponente gegen den Vertrag (Version, Importe, Signaturen, Exporte). Rückgabewert 1, wenn ein Fehler dabei ist; Hinweise allein ergeben 0.",
        "cargo planora check [--manifest-path <Cargo.toml>]\n\nBuilds the plug-in (debug) and checks the folder <target>/planora/<id>/ the way PlanoraCAD does when loading it: plugin.toml and required fields, api version, language files (de and en with the same keys), icons (PNG, at most 256 × 256 pixels and 256 KiB), package limits, the license (a note if it is not known to be GPL-compatible) and the component against the contract (version, imports, signatures, exports). Exit code 1 if there is an error; notes alone give 0.",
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
