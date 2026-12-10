//! Beweis vor dem Einfrieren (Plug-ins Etappe 7, Task 18): Jeder Import und jeder Export des
//! Vertrags ist in einem Test des Programms aufgerufen und geprüft.
//!
//! `tests/data/vertrag-belegt.toml` ordnet jeder WIT-Funktion mindestens einen Beleg zu
//! (`"<schnittstelle>.<funktion>"` für Importe, `"export.<name>"` für Exporte, Namen ohne `%`).
//! Die Funktionen liest `wit-parser` aus [`planora_plugin_api::WIT`]; so zählen Klammern in
//! Kommentaren oder `%`-Namen nicht falsch.
//!
//! Ein Beleg heißt `"<datei>::<test> @ <kennzeichen>"` und gilt nur, wenn alles davon stimmt:
//!
//! 1. Die Datei liegt unter `crates/planora-app/tests/` oder `crates/planora-plugin-host/tests/`
//!    (Tests des Test-Hosts in `sdk/` oder `plugins/*/tests` prüfen das Plug-in, nicht das
//!    Programm, und zählen nicht), und darin steht `#[test] fn <test>(`.
//! 2. Der Rumpf des Tests (von `fn <test>(` bis zum nächsten `#[test]` oder zum Ende der Datei)
//!    ruft einen Lade-Helfer aus [`LADE_HELFER`] oder einen Helfer derselben Datei, der (auch über
//!    weitere Helfer der Datei) einen davon ruft. Er lädt also ein Beispiel oder `test-faelle`
//!    ins echte Programm.
//! 3. Das Kennzeichen steht im Rumpf des Tests (ein Befehl, ein Fall oder ein Text der Meldung),
//!    und es steht im Quelltext eines Plug-ins (`plugins/*/src`) im selben Block wie der Aufruf
//!    der Funktion (`schnittstelle::funktion(` für Importe, `fn name(` für Exporte, `-` als
//!    `_`): Der kleinste Block nach der Einrückung, der beide Zeilen enthält, hat höchstens
//!    [`NAEHE`] Zeilen. Ein Arm eines `match` ist so ein Block, das ganze `match` über alle
//!    Fälle nicht. Die Fälle von `vertrag` heißen dafür im Plug-in und im Test gleich
//!    (`VERTRAG_*`). Bei einem Export genügt es, dass das Kennzeichen irgendwo in der Funktion
//!    des Plug-ins steht (`fn name(` bis zu ihrem Ende). Wenige Exporte stößt das Programm über
//!    einen eigenen Aufruf an, ohne Text des Plug-ins; dort heißt das Kennzeichen
//!    `programm:<aufruf>`, und der Test muss genau diesen Aufruf enthalten
//!    ([`PROGRAMM_AUFRUFE`]).
//!
//! So bindet jeder Beleg den Test an die Stelle im Plug-in, die die Funktion ruft. Ein Beleg,
//! der auf einen fremden Test zeigt, fällt durch: dort fehlt das Kennzeichen, oder sein Kennzeichen
//! steht im Plug-in nicht bei dieser Funktion. Die Regel prüft Text, nicht den Ablauf: Ob der Test
//! das Ergebnis der Funktion wirklich prüft, bleibt Sache des Lesers (siehe
//! `docs/superpowers/offene-punkte.md`, Etappe 7).

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// Ordner, deren Tests als Beweis zählen (relativ zur Wurzel des Arbeitsbereichs).
const BEWEIS_ORDNER: &[&str] = &[
    "crates/planora-app/tests/",
    "crates/planora-plugin-host/tests/",
];

/// Die erlaubten Lade-Helfer: Der Rumpf eines Belegs ruft einen davon (unmittelbar oder über
/// einen Helfer seiner Datei). Jeder installiert oder lädt ein Paket aus `tests/data` (ein
/// Beispiel oder `test-faelle`) in das echte Programm (`PluginHost`, `Instance` oder die App).
const LADE_HELFER: &[&str] = &[
    // planora-plugin-host/tests
    "laden(",
    "starten(",
    "gestartet(",
    "paket(",
    "faelle(",
    "faelle_von(",
    "faelle_gestartet(",
    "faelle_mit_diensten(",
    // planora-app/tests (je Datei eigene Helfer oder `common::plugin_rig`)
    "orte(",
    "arbeitsbereich(",
    "arbeitsbereich_mit(",
    "harness(",
    "rig(",
    "rig_with(",
    "rig_mit(",
    "rig_pakete(",
    "rig_modellrecht(",
    "rig_fenster(",
    "flaeche(",
    "zahnrad(",
];

/// Exporte, die das Programm über einen eigenen Aufruf anstößt, ohne dass das Plug-in dabei einen
/// Text liefert, den der Test nennen könnte: Kennzeichen `programm:<aufruf>` (der Test ruft
/// `<aufruf>(` des Programms).
const PROGRAMM_AUFRUFE: &[(&str, &str)] = &[
    ("export.workspace-tree", "workspace_tree"),
    ("export.on-workspace-tree", "workspace_tree_event"),
    ("export.section-upgrade", "upgrade_section"),
];

/// So viele Zeilen darf der kleinste Block höchstens haben, der im Plug-in Kennzeichen und
/// Aufruf enthält (ein Arm, eine Funktion; nicht das ganze `match` aller Fälle).
const NAEHE: usize = 60;

/// Die Wurzel des Arbeitsbereichs.
fn wurzel() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap()
}

/// Alle Funktionen des Vertrags: Importe als `schnittstelle.funktion`, Exporte als
/// `export.name`.
fn vertrag() -> BTreeSet<String> {
    let mut resolve = wit_parser::Resolve::default();
    let paket = resolve
        .push_str("plugin.wit", planora_plugin_api::WIT)
        .unwrap();
    let welt = resolve.select_world(&[paket], Some("plugin")).unwrap();
    let welt = &resolve.worlds[welt];
    let mut out = BTreeSet::new();
    for item in welt.imports.values() {
        if let wit_parser::WorldItem::Interface { id, .. } = item {
            let i = &resolve.interfaces[*id];
            let name = i.name.clone().unwrap();
            for f in i.functions.keys() {
                out.insert(format!("{name}.{f}"));
            }
        }
    }
    for item in welt.exports.values() {
        match item {
            wit_parser::WorldItem::Function(f) => {
                out.insert(format!("export.{}", f.name));
            }
            other => panic!("unerwarteter Export {other:?}"),
        }
    }
    out
}

/// Die Tabelle der Belege.
fn tabelle() -> BTreeMap<String, Vec<String>> {
    let pfad = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/vertrag-belegt.toml");
    toml::from_str(&std::fs::read_to_string(pfad).unwrap()).unwrap()
}

/// Alle Rust-Quellen der Plug-ins (`plugins/*/src`), je Datei die Zeilen.
fn plugin_quellen() -> Vec<(PathBuf, Vec<String>)> {
    fn sammeln(dir: &Path, out: &mut Vec<(PathBuf, Vec<String>)>) {
        for e in std::fs::read_dir(dir).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                sammeln(&p, out);
            } else if p.extension().is_some_and(|x| x == "rs") {
                let text = std::fs::read_to_string(&p).unwrap();
                out.push((p, text.lines().map(str::to_string).collect()));
            }
        }
    }
    let mut out = Vec::new();
    for e in std::fs::read_dir(wurzel().join("plugins")).unwrap() {
        let src = e.unwrap().path().join("src");
        if src.is_dir() {
            sammeln(&src, &mut out);
        }
    }
    assert!(out.len() >= 4, "Quellen der Plug-ins fehlen");
    out
}

/// Der Aufruf einer Funktion im Quelltext eines Plug-ins: `ui::close_dialog(` für den Import
/// `ui.close-dialog`, `fn on_result(` für den Export `export.on-result`.
fn anker(funktion: &str) -> String {
    let (s, f) = funktion.split_once('.').unwrap();
    let f = f.replace('-', "_");
    if s == "export" {
        format!("fn {f}(")
    } else {
        format!("{}::{f}(", s.replace('-', "_"))
    }
}

/// Steht `muster` in `text` als Anfang eines Aufrufs (kein Teil eines längeren Namens davor)?
fn ruft(text: &str, muster: &str) -> bool {
    text.match_indices(muster).any(|(i, _)| {
        text[..i]
            .chars()
            .next_back()
            .is_none_or(|c| !(c.is_alphanumeric() || c == '_'))
    })
}

/// Steht das Kennzeichen in dieser Zeile eines Plug-ins? Ein Name (`VERTRAG_*` oder ein Name
/// in CamelCase wie `PointerDown`) als eigenes Wort; ein Text in Anführungszeichen genau so;
/// jeder andere Text als Anfang eines Textes im Quelltext (`"gespeichert {h}: ok"` für
/// `gespeichert`), nicht als Wort irgendwo in Kommentaren oder Namen.
fn im_plugin(zeile: &str, kennzeichen: &str) -> bool {
    let name = kennzeichen.starts_with("VERTRAG_")
        || (kennzeichen.starts_with(|c: char| c.is_ascii_uppercase())
            && kennzeichen.chars().all(|c| c.is_ascii_alphanumeric())
            && kennzeichen.chars().any(|c| c.is_ascii_lowercase()));
    if name {
        als_wort(zeile, kennzeichen)
    } else if kennzeichen.starts_with('"') {
        zeile.contains(kennzeichen)
    } else {
        zeile.contains(&format!("\"{kennzeichen}"))
    }
}

/// Steht `wort` in `text` als eigenes Wort: davor und danach kein Buchstabe, keine Ziffer, kein
/// `_` und kein `-` (`fehler` zählt nicht in `fl-fehler-an`)?
fn als_wort(text: &str, wort: &str) -> bool {
    let teil = |c: char| c.is_alphanumeric() || c == '_' || c == '-';
    text.match_indices(wort).any(|(i, _)| {
        let davor = text[..i].chars().next_back();
        let danach = text[i + wort.len()..].chars().next();
        // Ein Kennzeichen, das selbst mit einem Trenner beginnt oder endet, grenzt dort ab.
        (wort.starts_with(|c: char| !teil(c)) || davor.is_none_or(|c| !teil(c)))
            && (wort.ends_with(|c: char| !teil(c)) || danach.is_none_or(|c| !teil(c)))
    })
}

/// Die Rümpfe der freien Funktionen einer Datei (`fn name(` am Zeilenanfang bis zur nächsten
/// freien Funktion oder dem nächsten Attribut).
fn helfer(text: &str) -> Vec<(String, String)> {
    let zeilen: Vec<&str> = text.lines().collect();
    let mut out = Vec::new();
    for (i, z) in zeilen.iter().enumerate() {
        let Some(rest) = z.strip_prefix("fn ").or_else(|| z.strip_prefix("pub fn ")) else {
            continue;
        };
        let name: String = rest
            .chars()
            .take_while(|c| c.is_alphanumeric() || *c == '_')
            .collect();
        let ende = zeilen[i + 1..]
            .iter()
            .position(|z| z.starts_with("fn ") || z.starts_with("pub fn ") || z.starts_with("#["))
            .map_or(zeilen.len(), |n| i + 1 + n);
        out.push((name, zeilen[i..ende].join("\n")));
    }
    out
}

/// Die Aufrufe, die in dieser Datei ein Plug-in laden: die Lade-Helfer und jeder Helfer der
/// Datei, der (auch mittelbar) einen davon ruft.
fn lader(text: &str) -> Vec<String> {
    let mut lader: Vec<String> = LADE_HELFER.iter().map(|s| s.to_string()).collect();
    let helfer = helfer(text);
    loop {
        let neu: Vec<String> = helfer
            .iter()
            .filter(|(n, rumpf)| {
                let n = format!("{n}(");
                !lader.contains(&n) && lader.iter().any(|l| ruft(rumpf, l))
            })
            .map(|(n, _)| format!("{n}("))
            .collect();
        if neu.is_empty() {
            return lader;
        }
        lader.extend(neu);
    }
}

/// Der Rumpf des Tests `test`: von `fn <test>(` (mit `#[test]` davor) bis zum nächsten
/// `#[test]` oder zum Ende der Datei.
fn rumpf<'a>(text: &'a str, test: &str) -> Option<&'a str> {
    let kopf = format!("fn {test}(");
    let mut anfang = 0;
    let zeilen: Vec<&str> = text.split_inclusive('\n').collect();
    for (i, z) in zeilen.iter().enumerate() {
        let start = anfang;
        anfang += z.len();
        if !z.trim_start().starts_with(&kopf) {
            continue;
        }
        let ist_test = zeilen[..i]
            .iter()
            .rev()
            .take_while(|z| z.trim_start().starts_with("#[") || z.trim_start().starts_with("//"))
            .any(|z| z.trim_start().starts_with("#[test]"));
        if !ist_test {
            continue;
        }
        let ende = text[start..]
            .find("#[test]")
            .map_or(text.len(), |n| start + n);
        return Some(&text[start..ende]);
    }
    None
}

/// Prüft den Beleg `beleg` für die Funktion `funktion` (siehe Moduldoku); sonst der Grund.
fn beleg_pruefen(
    funktion: &str,
    beleg: &str,
    quellen: &[(PathBuf, Vec<String>)],
) -> Result<(), String> {
    let (ort, kennzeichen) = beleg
        .split_once(" @ ")
        .ok_or_else(|| format!("{funktion}: {beleg}: Form „datei::test @ kennzeichen“ fehlt"))?;
    let (datei, test) = ort
        .split_once("::")
        .ok_or_else(|| format!("{funktion}: {beleg}: Form „datei::test“ fehlt"))?;
    if !BEWEIS_ORDNER.iter().any(|o| datei.starts_with(o)) || datei.contains("..") {
        return Err(format!(
            "{funktion}: {beleg}: zählt nicht als Beweis (nur Tests in {BEWEIS_ORDNER:?})"
        ));
    }
    let text = std::fs::read_to_string(wurzel().join(datei))
        .map_err(|e| format!("{funktion}: {beleg}: Datei nicht lesbar ({e})"))?;
    let rumpf = rumpf(&text, test)
        .ok_or_else(|| format!("{funktion}: {beleg}: kein #[test] fn {test}( in {datei}"))?;
    if !lader(&text).iter().any(|l| ruft(rumpf, l)) {
        return Err(format!(
            "{funktion}: {beleg}: der Test lädt kein Plug-in (kein Lade-Helfer {LADE_HELFER:?} \
             und kein Helfer der Datei, der einen ruft)"
        ));
    }
    // Ein Export, den das Programm über einen eigenen Aufruf anstößt (`programm:<aufruf>`): Der
    // Test ruft genau diesen Weg (siehe [`PROGRAMM_AUFRUFE`]).
    if let Some(aufruf) = kennzeichen.strip_prefix("programm:") {
        let erlaubt = PROGRAMM_AUFRUFE
            .iter()
            .any(|(f, a)| *f == funktion && *a == aufruf);
        if !erlaubt || !ruft(rumpf, &format!("{aufruf}(")) {
            return Err(format!(
                "{funktion}: {beleg}: der Test ruft `{aufruf}(` nicht, oder der Aufruf gehört \
                 nicht zu dieser Funktion ({PROGRAMM_AUFRUFE:?})"
            ));
        }
        return Ok(());
    }
    if kennzeichen.trim().len() < 3 || !als_wort(rumpf, kennzeichen) {
        return Err(format!(
            "{funktion}: {beleg}: Kennzeichen „{kennzeichen}“ fehlt im Test"
        ));
    }
    let anker = anker(funktion);
    let export = funktion.starts_with("export.");
    let nahe = quellen.iter().any(|(_, zeilen)| {
        let aufrufe: Vec<usize> = (0..zeilen.len())
            .filter(|&i| ruft(&zeilen[i], &anker))
            .collect();
        (0..zeilen.len()).any(|i| {
            im_plugin(&zeilen[i], kennzeichen)
                && aufrufe.iter().any(|&a| {
                    if export {
                        // Bei einem Export: irgendwo in der Funktion des Plug-ins.
                        i >= a && i <= block_ende(zeilen, a)
                    } else {
                        gemeinsamer_block(zeilen, a, i) <= NAEHE
                    }
                })
        })
    });
    if !nahe {
        return Err(format!(
            "{funktion}: {beleg}: „{kennzeichen}“ steht in keinem Plug-in im selben Block wie \
             `{anker}` (Block höchstens {NAEHE} Zeilen)"
        ));
    }
    Ok(())
}

/// Die letzte Zeile des Blocks, der mit Zeile `o` beginnt: die nächste, die nicht tiefer
/// eingerückt ist (etwa die schließende Klammer).
fn block_ende(zeilen: &[String], o: usize) -> usize {
    let e = einzug(&zeilen[o]).unwrap_or(0);
    (o + 1..zeilen.len())
        .find(|&j| einzug(&zeilen[j]).is_some_and(|x| x <= e))
        .unwrap_or(zeilen.len() - 1)
}

/// Einrückung einer Zeile (`None` für Leerzeilen).
fn einzug(z: &str) -> Option<usize> {
    (!z.trim().is_empty()).then(|| z.len() - z.trim_start().len())
}

/// Die Länge (in Zeilen) des kleinsten Blocks, der die Zeilen `a` und `b` enthält. Ein Block
/// beginnt mit einer Zeile und reicht bis zur nächsten, die nicht tiefer eingerückt ist
/// (einschließlich, etwa die schließende Klammer). Zwei Arme desselben `match` liegen so nur
/// im Block des ganzen `match` zusammen, ein Aufruf und sein Arm im Block des Arms.
fn gemeinsamer_block(zeilen: &[String], a: usize, b: usize) -> usize {
    let (lo, hi) = (a.min(b), a.max(b));
    let ende = |o: usize| block_ende(zeilen, o);
    // Die Zeile `lo` selbst, dann jede weniger eingerückte Zeile davor (ihre Blöcke umfassen sie).
    let mut o = lo;
    let mut tiefe = einzug(&zeilen[lo]).unwrap_or(0);
    loop {
        if hi == o || ende(o) >= hi {
            return ende(o).max(hi) - o;
        }
        match (0..o)
            .rev()
            .find(|&j| einzug(&zeilen[j]).is_some_and(|x| x < tiefe))
        {
            Some(j) => {
                o = j;
                tiefe = einzug(&zeilen[j]).unwrap_or(0);
            }
            None => return usize::MAX,
        }
    }
}

#[test]
fn jeder_aufruf_ist_belegt() {
    let vertrag = vertrag();
    // 77 Importe (75 aus 1.0, dazu `bodies.insert-compound`/`replace-compound` aus 1.1) und
    // 23 Exporte; ein Parser, der weniger findet, beweist nichts.
    assert_eq!(vertrag.len(), 100, "{vertrag:?}");
    assert!(vertrag.contains("folder.list") && vertrag.contains("bodies.own"));
    assert!(vertrag.contains("export.on-result") && vertrag.contains("ui.progress"));
    let tabelle = tabelle();
    let luecken: Vec<&String> = vertrag
        .iter()
        .filter(|f| tabelle.get(*f).is_none_or(|t| t.is_empty()))
        .collect();
    let fremd: Vec<&String> = tabelle.keys().filter(|k| !vertrag.contains(*k)).collect();
    assert!(
        luecken.is_empty() && fremd.is_empty(),
        "{} Lücken ohne Beleg:\n  {}\nEinträge ohne Funktion im Vertrag: {fremd:?}",
        luecken.len(),
        luecken
            .iter()
            .map(|s| s.as_str())
            .collect::<Vec<_>>()
            .join("\n  ")
    );
}

#[test]
fn belegte_tests_gibt_es() {
    let quellen = plugin_quellen();
    let fehler: Vec<String> = tabelle()
        .iter()
        .flat_map(|(f, belege)| belege.iter().map(move |b| (f, b)))
        .filter_map(|(f, b)| beleg_pruefen(f, b, &quellen).err())
        .collect();
    assert!(fehler.is_empty(), "{}", fehler.join("\n"));
}

/// Gegenprobe der Prüfung selbst: Ein Test des Test-Hosts, ein fehlender Test, ein Test ohne
/// geladenes Plug-in, ein fremder Test und ein Kennzeichen an der falschen Stelle zählen nicht.
#[test]
fn beleg_pruefung_lehnt_ab() {
    let q = plugin_quellen();
    let host = "crates/planora-plugin-host/tests/";
    let gut = format!("{host}data.rs::shutdown_is_called_on_stop @ vertrag/beendet.txt");
    assert_eq!(beleg_pruefen("export.on-shutdown", &gut, &q), Ok(()));
    for (funktion, beleg) in [
        (
            "ui.message",
            "sdk/planora-plugin/tests/test_host_ui.rs::irgendwas @ hallo".to_string(),
        ),
        (
            "ui.message",
            "plugins/test-faelle/tests/test_host.rs::irgendwas @ hallo".to_string(),
        ),
        (
            "ui.message",
            format!("{host}host.rs::gibt_es_nicht @ hallo"),
        ),
        // `package.rs` liest Pakete, startet aber keines.
        (
            "ui.message",
            format!("{host}package.rs::manifest_ok @ plugin"),
        ),
        // Ein fremder Test derselben Datei: Er lädt test-faelle, das Kennzeichen fehlt ihm.
        (
            "export.on-shutdown",
            format!("{host}data.rs::data_survives_restart @ vertrag/beendet.txt"),
        ),
        // Das Kennzeichen steht im Test, aber im Plug-in nicht bei `canvas::want_hover(`.
        (
            "canvas.want-hover",
            format!("{host}data.rs::data_survives_restart @ daten-lesen"),
        ),
        // Ohne Kennzeichen.
        (
            "export.on-shutdown",
            format!("{host}data.rs::shutdown_is_called_on_stop"),
        ),
    ] {
        assert!(beleg_pruefen(funktion, &beleg, &q).is_err(), "{beleg}");
    }
}
