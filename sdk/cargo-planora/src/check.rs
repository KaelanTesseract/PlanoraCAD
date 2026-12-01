//! `cargo planora check`: prüft ein gebautes Plug-in wie PlanoraCAD beim Laden – Manifest,
//! Sprachdateien, Symbole, Paketgrenzen, Schnittstellenversion und die Komponente selbst gegen den
//! Vertrag (`planora_plugin::WIT`).

use crate::build::{Gebaut, build};
use crate::fehler::Fehler;
use planora_plugin_package::license_list::{LICENSES_NAME, LicenseList};
use planora_plugin_package::licenses::license_ok;
use planora_plugin_package::package::{MAX_ENTRIES, MAX_PACKAGE, MAX_WASM};
use planora_plugin_package::{Coded, Manifest, api_supported, wasi_import_ok};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use wit_parser::{
    Function, Handle, InterfaceId, Resolve, Type, TypeDefKind, WorldId, WorldItem, WorldKey,
};

/// Ein Befund der Prüfung: Kennung (zugleich Schlüssel der de/en-Tabelle) mit Werten.
/// `fehler = false` ist ein Hinweis: Er verhindert weder Packen noch Laden.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Befund {
    pub code: &'static str,
    pub args: Vec<(&'static str, String)>,
    pub fehler: bool,
}

impl Befund {
    /// Ein Fehler: Das Programm lädt das Plug-in so nicht, `pack` bricht ab.
    pub fn fehler(code: &'static str) -> Befund {
        Befund {
            code,
            args: Vec::new(),
            fehler: true,
        }
    }

    /// Ein Hinweis: Das Plug-in lädt, aber etwas ist ungewöhnlich.
    pub fn hinweis(code: &'static str) -> Befund {
        Befund {
            code,
            args: Vec::new(),
            fehler: false,
        }
    }

    /// Hängt einen Wert an.
    pub fn mit(mut self, name: &'static str, wert: impl ToString) -> Befund {
        self.args.push((name, wert.to_string()));
        self
    }

    /// Ein Fehler (etwa beim Lesen) als Befund.
    fn aus(e: Fehler) -> Befund {
        Befund {
            code: e.code,
            args: e.args,
            fehler: true,
        }
    }

    /// Ein Fehler der Paket-Crate (Manifest, Lizenzliste) mit Kennung und Werten.
    fn von(e: &dyn Coded) -> Befund {
        Befund {
            code: e.code(),
            args: e.args(),
            fehler: true,
        }
    }
}

/// Größte Kantenlänge eines Symbols in Pixeln (wie in der Doku).
pub const MAX_ICON_PX: u32 = 256;
/// Größte Datei eines Symbols.
pub const MAX_ICON_BYTES: u64 = 256 << 10;

/// Die Sprachen, die jedes Plug-in mitbringen muss.
const PFLICHTSPRACHEN: &[&str] = &["de", "en"];

/// Die Wasm-Erweiterungen, die der Host beim Übersetzen erlaubt; eine Quelle im Paket
/// `planora-plugin-package`, die das Programm gegen wasmtime prüft.
pub use planora_plugin_package::HOST_FEATURES;

/// Baut das Plug-in (Debug) und prüft den Entwicklerordner. Fehler beim Bauen selbst kommen als
/// `Err`; die Befunde der Prüfung als Liste (Rückgabewert des Befehls 1, wenn ein Fehler dabei ist).
pub fn check(manifest: Option<&Path>) -> Result<Vec<Befund>, Fehler> {
    check_gebaut(manifest).map(|(_, befunde)| befunde)
}

/// Wie [`check`], gibt aber auch das gebaute Plug-in (Kennung, Version, Ordner) zurück.
pub fn check_gebaut(manifest: Option<&Path>) -> Result<(Gebaut, Vec<Befund>), Fehler> {
    let g = build(manifest, false)?;
    let befunde = check_dir(&g.dir);
    Ok((g, befunde))
}

/// Prüft einen gebauten Ordner `<target>/planora/<id>/` (`plugin.toml`, `plugin.wasm`,
/// `languages/*.ftl`, `icons/*.png` und `icons/*.svg`, `licenses.toml`).
pub fn check_dir(dir: &Path) -> Vec<Befund> {
    let mut out = Vec::new();
    let mut eintraege = 0usize;
    let mut bytes = 0u64;
    let mut api: Option<String> = None;

    if let Some(inhalt) = lesen(dir, "plugin.toml", &mut out) {
        eintraege += 1;
        bytes += inhalt.len() as u64;
        match String::from_utf8(inhalt) {
            Ok(text) => {
                api = Manifest::parse(&text).ok().map(|m| m.api);
                manifest_pruefen(&text, &mut out)
            }
            Err(_) => out.push(Befund::fehler("package-not-utf8").mit("file", "plugin.toml")),
        }
    }

    if let Some(wasm) = lesen(dir, "plugin.wasm", &mut out) {
        eintraege += 1;
        bytes += wasm.len() as u64;
        if wasm.len() as u64 > MAX_WASM {
            out.push(Befund::fehler("wasm-too-large").mit("max_mib", MAX_WASM >> 20));
        }
        out.extend(check_component_api(&wasm, api.as_deref()));
    }

    let sprachen = dateien(&dir.join("languages"), "ftl").unwrap_or_else(|e| {
        out.push(Befund::aus(e));
        BTreeMap::new()
    });
    eintraege += sprachen.len();
    bytes += sprachen.values().map(|b| b.len() as u64).sum::<u64>();
    out.extend(sprachen_pruefen(&sprachen));

    let symbole = symbol_dateien(&dir.join("icons")).unwrap_or_else(|e| {
        out.push(Befund::aus(e));
        BTreeMap::new()
    });
    eintraege += symbole.len();
    bytes += symbole.values().map(|b| b.len() as u64).sum::<u64>();
    for (name, inhalt) in &symbole {
        if let Some(b) = symbol_pruefen(name, inhalt) {
            out.push(b);
        }
    }

    let lizenzen = dir.join(LICENSES_NAME);
    if lizenzen.is_file() {
        match std::fs::read(&lizenzen) {
            Ok(inhalt) => {
                eintraege += 1;
                bytes += inhalt.len() as u64;
                match String::from_utf8(inhalt) {
                    Ok(text) => {
                        if let Err(e) = LicenseList::parse(&text) {
                            out.push(Befund::von(&e));
                        }
                    }
                    Err(_) => {
                        out.push(Befund::fehler("package-not-utf8").mit("file", LICENSES_NAME))
                    }
                }
            }
            Err(e) => out.push(
                Befund::fehler("io")
                    .mit("path", lizenzen.display())
                    .mit("error", e),
            ),
        }
    }

    if eintraege > MAX_ENTRIES {
        out.push(Befund::fehler("too-many-entries").mit("max", MAX_ENTRIES));
    }
    if bytes > MAX_PACKAGE {
        out.push(Befund::fehler("package-too-large").mit("max_mib", MAX_PACKAGE >> 20));
    }
    out
}

/// Liest `dir/name`; fehlt die Datei, steht `file-missing` in `out`.
fn lesen(dir: &Path, name: &str, out: &mut Vec<Befund>) -> Option<Vec<u8>> {
    let p = dir.join(name);
    match std::fs::read(&p) {
        Ok(b) => Some(b),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            out.push(Befund::fehler("file-missing").mit("file", name));
            None
        }
        Err(e) => {
            out.push(
                Befund::fehler("io")
                    .mit("path", p.display())
                    .mit("error", e),
            );
            None
        }
    }
}

/// Die Dateien eines Ordners mit der Endung `endung` (flach): Dateiname → Inhalt. Ohne Ordner leer;
/// jeder andere Lesefehler ist ein Fehler `io` (so melden `check` und `pack` dasselbe).
pub(crate) fn dateien(dir: &Path, endung: &str) -> Result<BTreeMap<String, Vec<u8>>, Fehler> {
    let mut out = BTreeMap::new();
    let eintraege = match std::fs::read_dir(dir) {
        Ok(e) => e,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(out),
        Err(e) => return Err(Fehler::io(dir, &e)),
    };
    for e in eintraege {
        let p = e.map_err(|e| Fehler::io(dir, &e))?.path();
        let Some(name) = p.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if p.is_file() && p.extension().is_some_and(|x| x == endung) {
            let inhalt = std::fs::read(&p).map_err(|e| Fehler::io(&p, &e))?;
            out.insert(name.to_string(), inhalt);
        }
    }
    Ok(out)
}

/// Die Symbole im Ordner `dir`: `*.png` und `*.svg` (Restpunkte Task 13).
pub(crate) fn symbol_dateien(dir: &Path) -> Result<BTreeMap<String, Vec<u8>>, Fehler> {
    let mut out = dateien(dir, "png")?;
    out.extend(dateien(dir, "svg")?);
    Ok(out)
}

/// Manifest, Pflichtfelder, Schnittstellenversion und Lizenz.
pub fn manifest_pruefen(text: &str, out: &mut Vec<Befund>) {
    let m = match Manifest::parse(text) {
        Ok(m) => m,
        Err(e) => {
            out.push(Befund::von(&e));
            return;
        }
    };
    for (feld, wert, fehler) in [
        ("name", &m.name, true),
        ("license", &m.license, true),
        ("author", &m.author, false),
        ("description", &m.description, false),
    ] {
        if wert.trim().is_empty() {
            let b = if fehler {
                Befund::fehler("field-empty")
            } else {
                Befund::hinweis("field-empty")
            };
            out.push(b.mit("field", feld));
        }
    }
    if !api_supported(&m.api) {
        out.push(
            Befund::fehler("api-wrong")
                .mit("have", &m.api)
                .mit("want", planora_plugin::API_VERSION),
        );
    }
    if !m.license.trim().is_empty() && !license_ok(&m.license) {
        out.push(Befund::hinweis("license-not-gpl-compatible").mit("license", &m.license));
    }
}

/// Sprachdateien (Dateiname → Inhalt): `de` und `en` müssen da sein, jede Datei muss sich lesen
/// lassen, und `de` und `en` haben dieselben Schlüssel (Nachrichten und `-`Begriffe).
pub fn sprachen_pruefen(sprachen: &BTreeMap<String, Vec<u8>>) -> Vec<Befund> {
    let mut out = Vec::new();
    let mut schluessel: BTreeMap<&str, BTreeSet<String>> = BTreeMap::new();
    for (name, inhalt) in sprachen {
        let lang = name.trim_end_matches(".ftl");
        let Ok(text) = std::str::from_utf8(inhalt) else {
            out.push(Befund::fehler("package-not-utf8").mit("file", format!("languages/{name}")));
            continue;
        };
        let res = match fluent_syntax::parser::parse(text) {
            Ok(res) => res,
            Err((res, fehler)) => {
                if let Some(f) = fehler.first() {
                    let zeile = text[..f.pos.start.min(text.len())].matches('\n').count() + 1;
                    out.push(
                        Befund::fehler("language-syntax")
                            .mit("lang", lang)
                            .mit("error", format!("{} ({zeile})", f.kind)),
                    );
                }
                res
            }
        };
        let keys = res
            .body
            .iter()
            .filter_map(|e| match e {
                fluent_syntax::ast::Entry::Message(m) => Some(m.id.name.to_string()),
                fluent_syntax::ast::Entry::Term(t) => Some(format!("-{}", t.id.name)),
                _ => None,
            })
            .collect();
        schluessel.insert(lang, keys);
    }
    for lang in PFLICHTSPRACHEN {
        if !schluessel.contains_key(lang) {
            out.push(Befund::fehler("language-missing").mit("lang", lang));
        }
    }
    if let (Some(de), Some(en)) = (schluessel.get("de"), schluessel.get("en")) {
        for (lang, a, b) in [("de", de, en), ("en", en, de)] {
            let nur: Vec<&str> = a.difference(b).map(String::as_str).collect();
            if !nur.is_empty() {
                out.push(
                    Befund::fehler("language-keys-differ")
                        .mit("lang", lang)
                        .mit("keys", nur.join(", ")),
                );
            }
        }
    }
    out
}

/// Ein Symbol: PNG mit höchstens 256 × 256 Pixeln und 256 KiB, oder (`.svg`, Restpunkte
/// Task 13) ein SVG nach der Prüfung des Programms ([`planora_plugin_package::check_svg_icon`]:
/// höchstens 256 KiB, Positivliste einfacher Formen und Verläufe, nichts von außen, Tiefe
/// höchstens 32). Das Programm rastert SVG auf höchstens 256 × 256 Pixel.
pub fn symbol_pruefen(name: &str, inhalt: &[u8]) -> Option<Befund> {
    use planora_plugin_package::SvgIconError;
    const PNG: &[u8] = b"\x89PNG\r\n\x1a\n";
    let file = format!("icons/{name}");
    if name.to_ascii_lowercase().ends_with(".svg") {
        return match planora_plugin_package::check_svg_icon(inhalt) {
            Ok(()) => None,
            Err(SvgIconError::TooLarge | SvgIconError::TooComplex) => {
                Some(Befund::fehler("icon-too-large").mit("file", file))
            }
            Err(SvgIconError::NotSvg) => Some(Befund::fehler("icon-not-png").mit("file", file)),
            Err(SvgIconError::Unsafe(what)) => Some(
                Befund::fehler("icon-svg-unsafe")
                    .mit("file", file)
                    .mit("what", what),
            ),
        };
    }
    // Kopf: Signatur, Länge, „IHDR“, Breite, Höhe.
    if inhalt.len() < 24 || !inhalt.starts_with(PNG) || &inhalt[12..16] != b"IHDR" {
        return Some(Befund::fehler("icon-not-png").mit("file", file));
    }
    let zahl = |at: usize| {
        u32::from_be_bytes([inhalt[at], inhalt[at + 1], inhalt[at + 2], inhalt[at + 3]])
    };
    let (breite, hoehe) = (zahl(16), zahl(20));
    if breite > MAX_ICON_PX || hoehe > MAX_ICON_PX || inhalt.len() as u64 > MAX_ICON_BYTES {
        return Some(Befund::fehler("icon-too-large").mit("file", file));
    }
    None
}

/// Der Vertrag des SDK als `Resolve` mit Welt `plugin`.
fn vertrag() -> (Resolve, WorldId) {
    let mut r = Resolve::default();
    let pkg = r
        .push_str("plugin.wit", planora_plugin::WIT)
        .expect("die WIT des SDK ist gültig");
    let welt = r
        .select_world(&[pkg], Some("plugin"))
        .expect("die WIT des SDK hat die Welt plugin");
    (r, welt)
}

/// Prüft eine Komponente gegen den Vertrag `planora_plugin::WIT`: Komponente statt Kern-Modul,
/// gültiger Kerncode, Vertragsversion, nur Importe aus `planora:plugin` und dem WASI des Hosts
/// ([`planora_plugin_package::WASI_INTERFACES`]), gleiche Signaturen
/// und alle Exporte des Vertrags.
pub fn check_component(wasm: &[u8]) -> Vec<Befund> {
    check_component_api(wasm, None)
}

/// Wie [`check_component`]; mit `api` (aus `plugin.toml`) zusätzlich: Die Komponente darf nicht
/// gegen einen neueren Minor des Vertrags gebaut sein, als `api` nennt (`contract-newer-than-api`).
pub fn check_component_api(wasm: &[u8], api: Option<&str>) -> Vec<Befund> {
    let mut out = Vec::new();
    if !wasmparser::Parser::is_component(wasm) {
        out.push(Befund::fehler("not-a-component"));
        return out;
    }
    // Die ganze Komponente samt Kernmodulen, wie `Component::new` im Host.
    if let Err(e) = planora_plugin_package::features::validate(wasm, HOST_FEATURES) {
        out.push(Befund::fehler("component-invalid").mit("error", e));
        return out;
    }
    let (r, welt) = match wit_component::decode(wasm) {
        Ok(wit_component::DecodedWasm::Component(r, w)) => (r, w),
        Ok(wit_component::DecodedWasm::WitPackage(..)) => {
            out.push(Befund::fehler("not-a-component"));
            return out;
        }
        Err(e) => {
            out.push(Befund::fehler("component-unreadable").mit("error", format!("{e:#}")));
            return out;
        }
    };
    let (soll, soll_welt) = vertrag();
    let soll_w = &soll.worlds[soll_welt];
    let mut falsche_vertraege = BTreeSet::new();
    let mut newer = BTreeSet::new();

    for (key, item) in &r.worlds[welt].imports {
        let id = match (key, item) {
            // Typen der Welt (`use types.{…}`): Ihre Gestalt prüfen die Funktionen, die sie nutzen.
            (_, WorldItem::Type { .. }) => continue,
            (WorldKey::Interface(id), _) | (WorldKey::Name(_), WorldItem::Interface { id, .. }) => {
                *id
            }
            (WorldKey::Name(n), _) => {
                out.push(Befund::fehler("component-unknown-import").mit("name", n));
                continue;
            }
        };
        let name = r.id_of(id).unwrap_or_else(|| r.name_world_key(key));
        let iface = &r.interfaces[id];
        let Some(paket) = iface.package.map(|p| &r.packages[p].name) else {
            out.push(Befund::fehler("component-unknown-import").mit("name", name));
            continue;
        };
        match (paket.namespace.as_str(), paket.name.as_str()) {
            ("planora", "plugin") => {
                let have = paket
                    .version
                    .as_ref()
                    .map(ToString::to_string)
                    .unwrap_or_default();
                if let Some(api) = api
                    && vertrag_minor(&have) > api.split('.').nth(1).and_then(|m| m.parse().ok())
                    && newer.insert(have.clone())
                {
                    out.push(
                        Befund::fehler("contract-newer-than-api")
                            .mit("contract", have.clone())
                            .mit("api", api),
                    );
                }
                if !vertrag_ok(&have) {
                    if falsche_vertraege.insert(have.clone()) {
                        out.push(Befund::fehler("component-wrong-contract").mit("have", have));
                    }
                    continue;
                }
                let Some(soll_id) = soll_interface(&soll, soll_w, iface.name.as_deref()) else {
                    out.push(Befund::fehler("component-unknown-import").mit("name", name));
                    continue;
                };
                let iname = iface.name.clone().unwrap_or_default();
                for (fname, f) in &iface.functions {
                    let func = format!("{iname}.{fname}");
                    match soll.interfaces[soll_id].functions.get(fname) {
                        None => {
                            out.push(Befund::fehler("component-unknown-import").mit("name", func))
                        }
                        Some(sf) if !funktion_gleich(&r, f, &soll, sf) => {
                            out.push(Befund::fehler("component-signature").mit("func", func))
                        }
                        Some(_) => {}
                    }
                }
            }
            ("wasi", _) if wasi_import_ok(&name) => {}
            _ => out.push(Befund::fehler("component-unknown-import").mit("name", name)),
        }
    }

    for (key, item) in &soll_w.exports {
        let (WorldKey::Name(fname), WorldItem::Function(sf)) = (key, item) else {
            continue;
        };
        let hat = r.worlds[welt]
            .exports
            .iter()
            .find_map(|(k, i)| match (k, i) {
                (WorldKey::Name(n), WorldItem::Function(f)) if n == fname => Some(f),
                _ => None,
            });
        match hat {
            None => out.push(Befund::fehler("component-missing-export").mit("func", fname)),
            Some(f) if !funktion_gleich(&r, f, &soll, sf) => {
                out.push(Befund::fehler("component-signature").mit("func", fname))
            }
            Some(_) => {}
        }
    }
    out
}

/// Die Nebenversion aus `<major>.<minor>.<patch>` (`None`, wenn sie keine Zahl ist).
fn vertrag_minor(have: &str) -> Option<u32> {
    have.split('.').nth(1).and_then(|m| m.parse().ok())
}

/// Passt die Vertragsversion der Komponente (`planora:plugin@<major>.<minor>.<patch>`) zur
/// Schnittstelle? Dieselbe Regel wie für `api` im Manifest ([`api_supported`]): gleicher Major,
/// Minor höchstens der des SDK. Der wasmtime-Linker des Programms bindet `@1.0.0` auch gegen eine
/// Schnittstelle `@1.1.0`.
fn vertrag_ok(have: &str) -> bool {
    let mut teile = have.splitn(3, '.');
    match (teile.next(), teile.next(), teile.next()) {
        (Some(major), Some(minor), Some(patch))
            if !patch.is_empty() && patch.bytes().all(|b| b.is_ascii_digit()) =>
        {
            api_supported(&format!("{major}.{minor}"))
        }
        _ => false,
    }
}

fn soll_interface(
    soll: &Resolve,
    welt: &wit_parser::World,
    name: Option<&str>,
) -> Option<InterfaceId> {
    welt.imports.values().find_map(|i| match i {
        WorldItem::Interface { id, .. } if soll.interfaces[*id].name.as_deref() == name => {
            Some(*id)
        }
        _ => None,
    })
}

/// Gleiche Parameter- und Ergebnistypen (strukturell; Parameternamen zählen nicht, wie beim
/// Binden im Host).
fn funktion_gleich(ra: &Resolve, a: &Function, rb: &Resolve, b: &Function) -> bool {
    a.params.len() == b.params.len()
        && a.params
            .iter()
            .zip(&b.params)
            .all(|(x, y)| typ_gleich(ra, &x.ty, rb, &y.ty))
        && match (&a.result, &b.result) {
            (None, None) => true,
            (Some(x), Some(y)) => typ_gleich(ra, x, rb, y),
            _ => false,
        }
}

/// Folgt Typ-Aliasen (`use types.{…}`, `type a = b`) bis zum eigentlichen Typ.
fn aufloesen(r: &Resolve, mut t: Type) -> Type {
    while let Type::Id(id) = t
        && let TypeDefKind::Type(inner) = r.types[id].kind
    {
        t = inner;
    }
    t
}

fn opt_gleich(ra: &Resolve, a: &Option<Type>, rb: &Resolve, b: &Option<Type>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(x), Some(y)) => typ_gleich(ra, x, rb, y),
        _ => false,
    }
}

/// Strukturgleichheit zweier Typen aus verschiedenen `Resolve`s: Namen von Feldern, Fällen und
/// Flaggen zählen, die Namen der Typen selbst nicht (außer bei Ressourcen).
fn typ_gleich(ra: &Resolve, a: &Type, rb: &Resolve, b: &Type) -> bool {
    let (a, b) = (aufloesen(ra, *a), aufloesen(rb, *b));
    let (Type::Id(ia), Type::Id(ib)) = (a, b) else {
        return a == b;
    };
    let (ta, tb) = (&ra.types[ia], &rb.types[ib]);
    let gleich = |x: &Type, y: &Type| typ_gleich(ra, x, rb, y);
    match (&ta.kind, &tb.kind) {
        (TypeDefKind::Record(x), TypeDefKind::Record(y)) => {
            x.fields.len() == y.fields.len()
                && x.fields
                    .iter()
                    .zip(&y.fields)
                    .all(|(f, g)| f.name == g.name && gleich(&f.ty, &g.ty))
        }
        (TypeDefKind::Resource, TypeDefKind::Resource) => ta.name == tb.name,
        (TypeDefKind::Handle(x), TypeDefKind::Handle(y)) => match (x, y) {
            (Handle::Own(p), Handle::Own(q)) | (Handle::Borrow(p), Handle::Borrow(q)) => {
                gleich(&Type::Id(*p), &Type::Id(*q))
            }
            _ => false,
        },
        (TypeDefKind::Flags(x), TypeDefKind::Flags(y)) => {
            x.flags.len() == y.flags.len()
                && x.flags.iter().zip(&y.flags).all(|(f, g)| f.name == g.name)
        }
        (TypeDefKind::Tuple(x), TypeDefKind::Tuple(y)) => {
            x.types.len() == y.types.len()
                && x.types.iter().zip(&y.types).all(|(p, q)| gleich(p, q))
        }
        (TypeDefKind::Variant(x), TypeDefKind::Variant(y)) => {
            x.cases.len() == y.cases.len()
                && x.cases
                    .iter()
                    .zip(&y.cases)
                    .all(|(c, d)| c.name == d.name && opt_gleich(ra, &c.ty, rb, &d.ty))
        }
        (TypeDefKind::Enum(x), TypeDefKind::Enum(y)) => {
            x.cases.len() == y.cases.len()
                && x.cases.iter().zip(&y.cases).all(|(c, d)| c.name == d.name)
        }
        (TypeDefKind::Option(x), TypeDefKind::Option(y))
        | (TypeDefKind::List(x), TypeDefKind::List(y)) => gleich(x, y),
        (TypeDefKind::Result(x), TypeDefKind::Result(y)) => {
            opt_gleich(ra, &x.ok, rb, &y.ok) && opt_gleich(ra, &x.err, rb, &y.err)
        }
        (TypeDefKind::Map(k, v), TypeDefKind::Map(l, w)) => gleich(k, l) && gleich(v, w),
        (TypeDefKind::FixedLengthList(x, n), TypeDefKind::FixedLengthList(y, m)) => {
            n == m && gleich(x, y)
        }
        (TypeDefKind::Future(x), TypeDefKind::Future(y))
        | (TypeDefKind::Stream(x), TypeDefKind::Stream(y)) => opt_gleich(ra, x, rb, y),
        _ => false,
    }
}
