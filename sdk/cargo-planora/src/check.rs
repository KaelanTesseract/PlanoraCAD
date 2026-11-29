//! `cargo planora check`: prüft ein gebautes Plug-in wie PlanoraCAD beim Laden – Manifest,
//! Sprachdateien, Symbole, Paketgrenzen, Schnittstellenversion und die Komponente selbst gegen den
//! Vertrag (`planora_plugin::WIT`).

use crate::build::build;
use crate::fehler::Fehler;
use planora_plugin_package::license_list::{LICENSES_NAME, LicenseList};
use planora_plugin_package::package::{MAX_ENTRIES, MAX_PACKAGE, MAX_WASM};
use planora_plugin_package::{Coded, Manifest, api_supported};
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

/// Die WASI-Pakete, die der Host anbietet (`wasmtime_wasi::p2`, Fassung 0.2.x).
const WASI_PAKETE: &[&str] = &["cli", "clocks", "filesystem", "io", "random", "sockets"];

/// Baut das Plug-in (Debug) und prüft den Entwicklerordner. Fehler beim Bauen selbst kommen als
/// `Err`; die Befunde der Prüfung als Liste (Rückgabewert des Befehls 1, wenn ein Fehler dabei ist).
pub fn check(manifest: Option<&Path>) -> Result<Vec<Befund>, Fehler> {
    let g = build(manifest, false)?;
    Ok(check_dir(&g.dir))
}

/// Prüft einen gebauten Ordner `<target>/planora/<id>/` (`plugin.toml`, `plugin.wasm`,
/// `languages/*.ftl`, `icons/*.png`, `licenses.toml`).
pub fn check_dir(dir: &Path) -> Vec<Befund> {
    let mut out = Vec::new();
    let mut eintraege = 0usize;
    let mut bytes = 0u64;

    if let Some(inhalt) = lesen(dir, "plugin.toml", &mut out) {
        eintraege += 1;
        bytes += inhalt.len() as u64;
        match String::from_utf8(inhalt) {
            Ok(text) => manifest_pruefen(&text, &mut out),
            Err(_) => out.push(Befund::fehler("package-not-utf8").mit("file", "plugin.toml")),
        }
    }

    if let Some(wasm) = lesen(dir, "plugin.wasm", &mut out) {
        eintraege += 1;
        bytes += wasm.len() as u64;
        if wasm.len() as u64 > MAX_WASM {
            out.push(Befund::fehler("wasm-too-large").mit("max_mib", MAX_WASM >> 20));
        }
        out.extend(check_component(&wasm));
    }

    let sprachen = dateien(&dir.join("languages"), "ftl");
    eintraege += sprachen.len();
    bytes += sprachen.values().map(|b| b.len() as u64).sum::<u64>();
    out.extend(sprachen_pruefen(&sprachen));

    let symbole = dateien(&dir.join("icons"), "png");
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

/// Die Dateien eines Ordners mit der Endung `endung` (flach): Dateiname → Inhalt. Ohne Ordner leer.
fn dateien(dir: &Path, endung: &str) -> BTreeMap<String, Vec<u8>> {
    let mut out = BTreeMap::new();
    let Ok(eintraege) = std::fs::read_dir(dir) else {
        return out;
    };
    for e in eintraege.filter_map(Result::ok) {
        let p = e.path();
        let Some(name) = p.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if p.is_file()
            && p.extension().is_some_and(|x| x == endung)
            && let Ok(inhalt) = std::fs::read(&p)
        {
            out.insert(name.to_string(), inhalt);
        }
    }
    out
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
    if !m.license.trim().is_empty() && !gpl_vertraeglich(&m.license) {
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

/// Ein Symbol: PNG, höchstens 256 × 256 Pixel und 256 KiB.
pub fn symbol_pruefen(name: &str, inhalt: &[u8]) -> Option<Befund> {
    const PNG: &[u8] = b"\x89PNG\r\n\x1a\n";
    let file = format!("icons/{name}");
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

/// Verträgt sich der SPDX-Ausdruck mit der GPL-3.0 des Programms? `OR`: eine Möglichkeit genügt,
/// `AND`: alle; eine Ausnahme (`WITH`) erweitert nur Rechte. Unbekanntes gilt als nicht verträglich
/// (nur ein Hinweis).
pub fn gpl_vertraeglich(ausdruck: &str) -> bool {
    let getrennt = ausdruck.replace('(', " ( ").replace(')', " ) ");
    let teile: Vec<&str> = getrennt.split_whitespace().collect();
    let mut pos = 0;
    let ok = spdx_oder(&teile, &mut pos);
    ok == Some(true) && pos == teile.len()
}

/// Lizenzen, die sich mit GPL-3.0 verbinden lassen (Liste der FSF, SPDX-Kennungen).
const GPL_VERTRAEGLICH: &[&str] = &[
    "0BSD",
    "AGPL-3.0",
    "AGPL-3.0-ONLY",
    "AGPL-3.0-OR-LATER",
    "APACHE-2.0",
    "BSD-2-CLAUSE",
    "BSD-3-CLAUSE",
    "BSL-1.0",
    "CC0-1.0",
    "GPL-2.0+",
    "GPL-2.0-OR-LATER",
    "GPL-3.0",
    "GPL-3.0+",
    "GPL-3.0-ONLY",
    "GPL-3.0-OR-LATER",
    "ISC",
    "LGPL-2.1",
    "LGPL-2.1+",
    "LGPL-2.1-ONLY",
    "LGPL-2.1-OR-LATER",
    "LGPL-3.0",
    "LGPL-3.0+",
    "LGPL-3.0-ONLY",
    "LGPL-3.0-OR-LATER",
    "MIT",
    "MIT-0",
    "MPL-2.0",
    "UNICODE-3.0",
    "UNICODE-DFS-2016",
    "UNLICENSE",
    "WTFPL",
    "ZLIB",
];

fn spdx_oder(t: &[&str], pos: &mut usize) -> Option<bool> {
    let mut ok = spdx_und(t, pos)?;
    while t.get(*pos).is_some_and(|w| w.eq_ignore_ascii_case("OR")) {
        *pos += 1;
        ok |= spdx_und(t, pos)?;
    }
    Some(ok)
}

fn spdx_und(t: &[&str], pos: &mut usize) -> Option<bool> {
    let mut ok = spdx_einzeln(t, pos)?;
    while t.get(*pos).is_some_and(|w| w.eq_ignore_ascii_case("AND")) {
        *pos += 1;
        ok &= spdx_einzeln(t, pos)?;
    }
    Some(ok)
}

fn spdx_einzeln(t: &[&str], pos: &mut usize) -> Option<bool> {
    let w = *t.get(*pos)?;
    *pos += 1;
    if w == "(" {
        let ok = spdx_oder(t, pos)?;
        if t.get(*pos) != Some(&")") {
            return None;
        }
        *pos += 1;
        return Some(ok);
    }
    if w == ")"
        || ["AND", "OR", "WITH"]
            .iter()
            .any(|k| w.eq_ignore_ascii_case(k))
    {
        return None;
    }
    if t.get(*pos).is_some_and(|w| w.eq_ignore_ascii_case("WITH")) {
        // Die Ausnahme selbst (z. B. LLVM-exception) erweitert nur Rechte.
        t.get(*pos + 1)?;
        *pos += 2;
    }
    Some(GPL_VERTRAEGLICH.contains(&w.to_ascii_uppercase().as_str()))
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
/// Vertragsversion, nur Importe aus `planora:plugin` und dem WASI des Hosts, gleiche Signaturen
/// und alle Exporte des Vertrags.
pub fn check_component(wasm: &[u8]) -> Vec<Befund> {
    let mut out = Vec::new();
    if !wasmparser::Parser::is_component(wasm) {
        out.push(Befund::fehler("not-a-component"));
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
                if have != planora_plugin::CONTRACT_VERSION {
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
            ("wasi", p)
                if WASI_PAKETE.contains(&p)
                    && paket
                        .version
                        .as_ref()
                        .is_none_or(|v| v.major == 0 && v.minor == 2) => {}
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

/// Die importierte Schnittstelle `name` der Vertragswelt.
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
