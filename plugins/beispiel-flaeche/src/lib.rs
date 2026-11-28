//! Beispiel-Plug-in (Vertrag 0.4): zwei Arbeitsbereiche mit Zeichenfläche, „Fläche A“ und
//! „Fläche B“. Es zeigt die Bausteine der Zeichenfläche an kleinen Befehlen:
//!
//! - „Rechteck“ (Taste R) und „Linie“ (Taste L): Werkzeuge mit zwei Klicks; zwischen den Klicks
//!   folgt eine Vorschau dem Zeiger (Ebene `vorschau`), der zweite Klick übernimmt das Ergebnis in
//!   einer Transaktion (ein Rückgängig-Schritt). Wie in Fusion bleibt das Werkzeug danach aktiv
//!   (die Linie setzt am letzten Endpunkt fort), bis Esc, Rechtsklick oder ein anderer Befehl es
//!   beendet.
//! - Wählen und Verschieben macht das Programm (Klick, Rahmen, Ziehen mit Fang); nach dem Ziehen
//!   meldet es `drag-finished`, das Plug-in verschiebt die Elemente als einen Schritt.
//! - „Löschen“ (Knopf oder Taste Entf, nur in seinem Arbeitsbereich): die Auswahl als einen
//!   Schritt.
//! - „Rechteck bearbeiten“: ein Dialog mit Breite, Höhe und Vorschau.
//! - „2000 Elemente erzeugen“ (unter ▾): Last für Messung und Handtest.
//!
//! Neu mit 0.4: „Rechteck“ steht auch im Menü „Erstellen“; ein Rechtsklick auf ein Element öffnet
//! ein Kontextmenü („Löschen“, Untermenü „Ebene“); ein Tooltip nennt die Maße; die Einstellung
//! „Gitterweite“ setzt das Raster; nach „Löschen“ meldet die Statuszeile den Erfolg mit dem
//! Knopf „Rückgängig“; Kopieren schreibt die Auswahl als Text, Einfügen legt Elemente aus Text an;
//! bei einer neuen Umgebung (Einheit, Design, Sprache) holt das Plug-in seine Beschriftungen neu.
//!
//! Die Daten stehen im Abschnitt des Dokuments (Schema 2, eigene kleine Bytes); Ebenen, Auswahl
//! und Ansicht nicht. Nach `on-document` und `workspace-activated` zeichnet das Plug-in neu. Der
//! Baum eines Arbeitsbereichs zeigt die Ebenen „Rahmen“ und „Linien“ mit Auge und darunter je
//! Element einen Knoten.

// Der von wit-bindgen erzeugte Code für `ui.choose-file` hat mehr als sieben Parameter.
#![allow(clippy::too_many_arguments)]

wit_bindgen::generate!({
    path: "../../crates/planora-plugin-api/wit-0.4",
    world: "plugin",
    generate_all,
});

use planora::plugin::types::{
    ColorRole as Rolle, Command, Dialog, Field, FieldKind, FieldValue, LayerColor, LayerInfo,
    LengthUnit, Level, MenuKind, MouseButton, NumberField, Section, Status, StatusButton,
    StatusLevel, ToolbarGroup, Unit, Workspace,
};
use planora::plugin::{canvas, clipboard, document, i18n, log, settings, ui};
use planora_plugin_api::draw::{
    Color, ColorRole, Element, Geometry, Style, Units, Writer, write_ids, write_points,
};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

/// Schema der Daten im Dokument (steht auch als `document-schema` im Manifest). Schema 2 kennt im
/// Art-Byte die Ebene (Bit 1); Schema 1 hat dieselben Bytes ohne dieses Bit. Ein älteres Plug-in
/// (0.1.0, Schema 1) kann Schema 2 nicht lesen und lässt die Daten darum unberührt (nur lesbar).
const SCHEMA: u32 = 2;

/// Die Arbeitsbereiche; der Index ist die Nummer des Bereichs in den Daten.
const BEREICHE: [&str; 2] = ["flaeche-a", "flaeche-b"];
/// Das Kürzel der Befehle je Bereich (`rechteck-a`, `rechteck-b`, …).
const KUERZEL: [&str; 2] = ["a", "b"];

/// Die Befehle je Bereich und ihr vorgeschlagenes Tastenkürzel.
const BEFEHLE: [(&str, Option<&str>); 8] = [
    ("rechteck", Some("R")),
    ("linie", Some("L")),
    ("loeschen", Some("Entf")),
    ("bearbeiten", None),
    ("zweitausend", None),
    // Für das Kontextmenü und den Knopf der Statuszeile.
    ("rueckgaengig", None),
    ("ebene-rahmen", None),
    ("ebene-linien", None),
];

/// Die Befehle nur für Kontextmenü und Statusknopf: sie stehen an keinem Platz.
const HILFSBEFEHLE: [&str; 3] = ["rueckgaengig", "ebene-rahmen", "ebene-linien"];

/// Die Gitterweite in mm, wenn keine Einstellung gespeichert ist (der Wert der Fläche bisher).
const GITTER_VORGABE: f64 = 1.0;

/// Höchstens so viele Elementknoten je Ebene im Baum (der Baum hat höchstens 10 000 Knoten).
const MAX_KNOTEN: usize = 4000;

/// Die Ebenen mit Elementen (Kennungen); die Ebene einer Art ist die mit gleichem Index.
const EBENEN: [&str; 2] = ["rahmen", "linien"];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Art {
    Rechteck,
    Linie,
}

impl Art {
    /// Die Ebene, in der ein Element dieser Art von Haus aus liegt.
    fn ebene(self) -> usize {
        match self {
            Art::Rechteck => 0,
            Art::Linie => 1,
        }
    }
}

/// Ein Element der Daten. Beim Rechteck ist `a` die untere linke, `b` die obere rechte Ecke.
/// `ebene` ist der Index in [`EBENEN`]: von Haus aus die der Art, mit „Ebene“ im Kontextmenü eine
/// andere.
#[derive(Clone, Copy, Debug)]
struct Teil {
    id: u64,
    bereich: usize,
    art: Art,
    ebene: usize,
    a: [f64; 2],
    b: [f64; 2],
}

/// Ein laufendes Werkzeug: Bereich, Art und der erste Punkt (nach dem ersten Klick).
struct Werkzeug {
    bereich: usize,
    art: Art,
    start: Option<[f64; 2]>,
}

/// Der offene Dialog „Rechteck bearbeiten“.
struct Bearbeiten {
    bereich: usize,
    id: u64,
    breite: f64,
    hoehe: f64,
}

static WERKZEUG: Mutex<Option<Werkzeug>> = Mutex::new(None);
/// Die Auswahl je Bereich, wie das Programm sie mit `selection-changed` meldet.
static AUSWAHL: Mutex<[Vec<u64>; 2]> = Mutex::new([Vec::new(), Vec::new()]);
/// Sichtbarkeit je Bereich und Ebene (Augen im Baum); gehört nicht ins Dokument.
static SICHTBAR: Mutex<[[bool; 2]; 2]> = Mutex::new([[true; 2]; 2]);
static DIALOG: Mutex<Option<Bearbeiten>> = Mutex::new(None);
/// Was „Löschen“ zuletzt entfernt hat, je Bereich (für „Rückgängig“ in der Statuszeile).
/// Dazu der Stand der Daten gleich nach dem Löschen: „Rückgängig“ gilt nur, solange das Dokument
/// noch so aussieht (kein anderer Schritt, kein Rückgängig, kein anderes Tab dazwischen).
type Geloescht = (Vec<u8>, Vec<Teil>);
static GELOESCHT: Mutex<[Geloescht; 2]> =
    Mutex::new([(Vec::new(), Vec::new()), (Vec::new(), Vec::new())]);
/// Das Dezimalzeichen des Programms (aus `host-info` und `on-environment`).
static DEZIMAL: Mutex<String> = Mutex::new(String::new());
/// Zeigt das Programm Längen in Zoll (aus `host-info` und `on-environment`)?
static ZOLL: AtomicBool = AtomicBool::new(false);

struct Flaeche;

/// Bereich zur Kennung eines Arbeitsbereichs.
fn bereich_von(ws: &str) -> Option<usize> {
    BEREICHE.iter().position(|b| *b == ws)
}

fn text(key: &str) -> String {
    i18n::text(key, &[])
}

// ---------------------------------------------------------------- Daten im Dokument

/// Bytes je Element: Kennung, Bereich, Art, zwei Punkte.
const TEIL_BYTES: usize = 8 + 1 + 1 + 4 * 8;

fn kodieren(teile: &[Teil]) -> Vec<u8> {
    let mut out = Vec::with_capacity(4 + teile.len() * TEIL_BYTES);
    out.extend((teile.len() as u32).to_le_bytes());
    for t in teile {
        out.extend(t.id.to_le_bytes());
        out.push(t.bereich as u8);
        // Bit 0: Art; Bit 1: die Ebene weicht von der der Art ab (alte Daten kennen nur 0 und 1).
        let art = match t.art {
            Art::Rechteck => 0u8,
            Art::Linie => 1,
        };
        out.push(art | (u8::from(t.ebene != usize::from(art)) << 1));
        for v in [t.a[0], t.a[1], t.b[0], t.b[1]] {
            out.extend(v.to_le_bytes());
        }
    }
    out
}

fn dekodieren(bytes: &[u8]) -> Option<Vec<Teil>> {
    let n = u32::from_le_bytes(bytes.get(..4)?.try_into().ok()?) as usize;
    if bytes.len() != 4 + n.checked_mul(TEIL_BYTES)? {
        return None;
    }
    bytes[4..]
        .as_chunks::<TEIL_BYTES>()
        .0
        .iter()
        .map(|c| {
            let bereich = c[8] as usize;
            let (art, ebene) = match c[9] {
                0 => (Art::Rechteck, 0),
                1 => (Art::Linie, 1),
                2 => (Art::Rechteck, 1),
                3 => (Art::Linie, 0),
                _ => return None,
            };
            let v: Vec<f64> = c[10..]
                .as_chunks::<8>()
                .0
                .iter()
                .map(|x| f64::from_le_bytes(*x))
                .collect();
            let ok = bereich < BEREICHE.len() && v.iter().all(|x| x.is_finite());
            ok.then(|| Teil {
                id: u64::from_le_bytes(c[..8].try_into().unwrap_or([0; 8])),
                bereich,
                art,
                ebene,
                a: [v[0], v[1]],
                b: [v[2], v[3]],
            })
        })
        .collect()
}

/// Die Elemente im Abschnitt des aktiven Dokuments (ohne Abschnitt oder mit fremdem Schema leer).
fn laden() -> Vec<Teil> {
    let Some(s) = document::get().filter(|s| s.schema == SCHEMA) else {
        return Vec::new();
    };
    dekodieren(&s.bytes).unwrap_or_else(|| {
        log::write(Level::Warning, &text("daten-kaputt"));
        Vec::new()
    })
}

/// Schreibt alle Elemente als einen Rückgängig-Schritt `schritt` (ohne Elemente: kein Abschnitt).
fn speichern(teile: &[Teil], schritt: &str) -> Result<(), String> {
    document::begin(schritt)?;
    let r = if teile.is_empty() {
        document::remove()
    } else {
        document::set(&Section {
            schema: SCHEMA,
            bytes: kodieren(teile),
        })
    };
    if let Err(e) = r {
        document::rollback();
        return Err(e);
    }
    document::commit()
}

fn naechste_id(teile: &[Teil]) -> u64 {
    teile.iter().map(|t| t.id).max().unwrap_or(0) + 1
}

// ---------------------------------------------------------------- Zeichnen

fn stil(dashed: bool) -> Style {
    Style {
        color: Color::Layer,
        width: 1.5,
        width_units: Units::Screen,
        dashed,
        fill: None,
    }
}

/// Die Zeichenform eines Elements (Rechteck als geschlossener Linienzug).
fn form(art: Art, a: [f64; 2], b: [f64; 2]) -> Geometry {
    match art {
        Art::Rechteck => Geometry::Polyline {
            points: vec![a, [b[0], a[1]], b, [a[0], b[1]]],
            closed: true,
        },
        Art::Linie => Geometry::Line { a, b },
    }
}

/// Die Fangpunkte eines Elements: Ecken bzw. Enden.
fn fangpunkte(t: &Teil) -> Vec<[f64; 2]> {
    match t.art {
        Art::Rechteck => vec![t.a, [t.b[0], t.a[1]], t.b, [t.a[0], t.b[1]]],
        Art::Linie => vec![t.a, t.b],
    }
}

/// Die Ebenen eines Bereichs. Die Linien haben eine feste RGBA-Farbe (Byte-Reihenfolge
/// [R, G, B, A], als `u32` little-endian), Rahmen und Vorschau Rollen aus dem Design.
fn ebenen(bereich: usize) -> Vec<LayerInfo> {
    let sichtbar = SICHTBAR.lock().map(|s| s[bereich]).unwrap_or([true; 2]);
    vec![
        LayerInfo {
            id: "rahmen".into(),
            label_key: "ebene-rahmen".into(),
            order: 0,
            visible: sichtbar[0],
            selectable: true,
            color: LayerColor::Role(Rolle::Foreground),
        },
        LayerInfo {
            id: "linien".into(),
            label_key: "ebene-linien".into(),
            order: 1,
            visible: sichtbar[1],
            selectable: true,
            color: LayerColor::Rgba(u32::from_le_bytes([0x3a, 0x8e, 0xe6, 0xff])),
        },
        LayerInfo {
            id: "vorschau".into(),
            label_key: "ebene-vorschau".into(),
            order: 10,
            visible: true,
            selectable: false,
            color: LayerColor::Role(Rolle::Highlight),
        },
    ]
}

/// Zeichnet die Elemente des Bereichs `bereich` neu: Ebenen, Elemente, Fangpunkte.
fn zeichnen(bereich: usize, teile: &[Teil]) -> Result<(), String> {
    let ws = BEREICHE[bereich];
    canvas::set_layers(ws, &ebenen(bereich))?;
    gitter_anwenden(bereich);
    // Erst alle Ebenen leeren: ein Element, das die Ebene gewechselt hat, gehört sonst bis dahin
    // noch der alten (Kennungen gibt es je Arbeitsbereich nur einmal).
    for ebene in EBENEN {
        canvas::clear_layer(ws, ebene)?;
    }
    for (i, ebene) in EBENEN.into_iter().enumerate() {
        let eigene: Vec<&Teil> = teile
            .iter()
            .filter(|t| t.bereich == bereich && t.ebene == i)
            .collect();
        if !eigene.is_empty() {
            let mut w = Writer::new();
            for t in &eigene {
                w.push(&Element {
                    id: t.id,
                    style: stil(false),
                    geometry: form(t.art, t.a, t.b),
                });
            }
            canvas::upsert(ws, ebene, &w.finish())?;
        }
        let punkte: Vec<[f64; 2]> = eigene.iter().flat_map(|t| fangpunkte(t)).collect();
        canvas::set_snap_points(ws, ebene, &write_points(&punkte))?;
    }
    // Das Leeren der Ebenen nimmt dem Programm die Auswahl; was es noch gibt, bleibt gewählt.
    let auswahl: Vec<u64> = match AUSWAHL.lock() {
        Ok(mut a) => {
            a[bereich].retain(|id| teile.iter().any(|t| t.bereich == bereich && t.id == *id));
            a[bereich].clone()
        }
        Err(_) => Vec::new(),
    };
    canvas::set_selection(ws, &write_ids(&auswahl))
}

/// Zeichnet beide Bereiche neu (nach Änderungen am Dokument von außen).
fn alles_zeichnen() {
    let teile = laden();
    for b in 0..BEREICHE.len() {
        if let Err(e) = zeichnen(b, &teile) {
            log::write(Level::Warning, &e);
        }
    }
}

// ---------------------------------------------------------------- Werkzeuge

fn werkzeug_beginnen(bereich: usize, art: Art) -> Result<(), String> {
    canvas::begin_tool(BEREICHE[bereich])?;
    if let Ok(mut w) = WERKZEUG.lock() {
        *w = Some(Werkzeug {
            bereich,
            art,
            start: None,
        });
    }
    canvas::set_cursor_hint("hinweis-erster-punkt");
    Ok(())
}

/// Ein Klick des Werkzeugs: der erste setzt den Anfang, der zweite übernimmt das Element als
/// einen Schritt. Das Werkzeug bleibt aktiv: das Rechteck wartet auf einen neuen ersten Punkt,
/// die Linie setzt am Endpunkt fort.
fn werkzeug_klick(bereich: usize, pos: [f64; 2]) -> Result<(), String> {
    let (art, start) = {
        let mut guard = WERKZEUG.lock().map_err(|e| e.to_string())?;
        let Some(w) = guard.as_mut().filter(|w| w.bereich == bereich) else {
            return Ok(());
        };
        match w.start {
            None => {
                w.start = Some(pos);
                canvas::set_cursor_hint("hinweis-zweiter-punkt");
                return Ok(());
            }
            Some(s) => (w.art, s),
        }
    };
    // Ein zweiter Klick auf denselben Punkt ergibt nichts; das Werkzeug wartet weiter.
    let leer = match art {
        Art::Rechteck => start[0] == pos[0] || start[1] == pos[1],
        Art::Linie => start == pos,
    };
    if leer {
        return Ok(());
    }
    let (a, b) = match art {
        Art::Rechteck => (
            [start[0].min(pos[0]), start[1].min(pos[1])],
            [start[0].max(pos[0]), start[1].max(pos[1])],
        ),
        Art::Linie => (start, pos),
    };
    let mut teile = laden();
    teile.push(Teil {
        id: naechste_id(&teile),
        bereich,
        art,
        ebene: art.ebene(),
        a,
        b,
    });
    let schritt = match art {
        Art::Rechteck => "schritt-rechteck",
        Art::Linie => "schritt-linie",
    };
    speichern(&teile, schritt)?;
    let (start, hinweis) = match art {
        Art::Rechteck => (None, "hinweis-erster-punkt"),
        Art::Linie => (Some(pos), "hinweis-zweiter-punkt"),
    };
    if let Ok(mut w) = WERKZEUG.lock()
        && let Some(w) = w.as_mut()
    {
        w.start = start;
    }
    canvas::set_cursor_hint(hinweis);
    canvas::clear_layer(BEREICHE[bereich], "vorschau")?;
    zeichnen(bereich, &teile)
}

/// Die Vorschau zwischen erstem Punkt und Zeiger.
fn werkzeug_vorschau(bereich: usize, pos: [f64; 2]) -> Result<(), String> {
    let (art, start) = match WERKZEUG.lock().ok().as_deref() {
        Some(Some(w)) if w.bereich == bereich => match w.start {
            Some(s) => (w.art, s),
            None => return Ok(()),
        },
        _ => return Ok(()),
    };
    let ws = BEREICHE[bereich];
    canvas::clear_layer(ws, "vorschau")?;
    let e = Element {
        id: 0,
        style: stil(true),
        geometry: form(art, start, pos),
    };
    canvas::upsert(ws, "vorschau", &Writer::from(&[e]).finish())
}

/// Vergisst das Werkzeug, leert die Vorschau und nimmt den Hinweis am Zeiger weg.
fn werkzeug_aufraeumen(bereich: usize) -> Result<(), String> {
    if let Ok(mut w) = WERKZEUG.lock() {
        *w = None;
    }
    canvas::set_cursor_hint("");
    canvas::clear_layer(BEREICHE[bereich], "vorschau")
}

// ---------------------------------------------------------------- Ändern

/// `drag-finished`: verschiebt die gezogenen Elemente als einen Schritt.
fn verschieben(bereich: usize, ids: &[u64], dx: f64, dy: f64) -> Result<(), String> {
    let mut teile = laden();
    let mut bewegt = false;
    for t in teile
        .iter_mut()
        .filter(|t| t.bereich == bereich && ids.contains(&t.id))
    {
        t.a = [t.a[0] + dx, t.a[1] + dy];
        t.b = [t.b[0] + dx, t.b[1] + dy];
        bewegt = true;
    }
    if bewegt {
        speichern(&teile, "schritt-verschieben")?;
    }
    zeichnen(bereich, &teile)
}

/// Die Elemente, auf die ein Befehl wirkt: die Auswahl; zeigt `ziel` (Treffer des Rechtsklicks)
/// auf ein Element außerhalb der Auswahl, nur dieses (wie in Fusion).
fn ziele(bereich: usize, ziel: Option<u64>) -> Vec<u64> {
    let auswahl = AUSWAHL
        .lock()
        .map(|a| a[bereich].clone())
        .unwrap_or_default();
    match ziel {
        Some(t) if !auswahl.contains(&t) => vec![t],
        _ => auswahl,
    }
}

/// Wie die Elemente verschwinden: „Löschen“ oder „Ausschneiden“ (Namen des Schritts und Text der
/// Statuszeile).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Weg {
    Loeschen,
    Ausschneiden,
}

/// Entfernt die Elemente `ids` des Bereichs als einen Schritt, merkt sie für „Rückgängig“ und
/// meldet den Erfolg in der Statuszeile (mit dem Knopf „Rückgängig“).
fn entfernen(bereich: usize, ids: &[u64], weg_art: Weg) -> Result<(), String> {
    let (weg, bleibt): (Vec<Teil>, Vec<Teil>) = laden()
        .into_iter()
        .partition(|t| t.bereich == bereich && ids.contains(&t.id));
    if weg.is_empty() {
        return Ok(());
    }
    let (schritt, eins, viele) = match weg_art {
        Weg::Loeschen => (
            "schritt-loeschen",
            "status-geloescht-eins",
            "status-geloescht",
        ),
        Weg::Ausschneiden => (
            "schritt-ausschneiden",
            "status-ausgeschnitten-eins",
            "status-ausgeschnitten",
        ),
    };
    speichern(&bleibt, schritt)?;
    if let Ok(mut a) = AUSWAHL.lock() {
        a[bereich].retain(|id| !ids.contains(id));
    }
    let n = weg.len();
    if let Ok(mut g) = GELOESCHT.lock() {
        g[bereich] = (kodieren(&bleibt), weg);
    }
    ui::status(&Status {
        level: StatusLevel::Success,
        // Die Argumente sind Texte: die Mehrzahl wählt das Plug-in selbst.
        text_key: if n == 1 { eins } else { viele }.into(),
        args: vec![("n".into(), n.to_string())],
        expires: 5,
        button: Some(StatusButton {
            label_key: "status-rueckgaengig".into(),
            // Befehle müssen angemeldet sein; darum keine Nummer im Befehl, sondern der Stand der
            // Daten (siehe `Geloescht`).
            command: format!("rueckgaengig-{}", KUERZEL[bereich]),
        }),
    });
    zeichnen(bereich, &bleibt)
}

/// Löscht die Elemente `ids` (ein Schritt).
fn loeschen(bereich: usize, ids: &[u64]) -> Result<(), String> {
    entfernen(bereich, ids, Weg::Loeschen)
}

/// Holt die zuletzt gelöschten Elemente zurück (ein Schritt), aber nur, wenn die Daten noch so
/// sind wie nach dem Löschen; sonst tut es nichts (ein alter Knopf, Tabwechsel, Rückgängig).
/// Eine Kennung, die inzwischen vergeben ist, bekommt eine neue.
fn rueckgaengig(bereich: usize) -> Result<(), String> {
    let mut teile = laden();
    let zurueck = GELOESCHT
        .lock()
        .map(|mut g| {
            if g[bereich].0 == kodieren(&teile) {
                std::mem::take(&mut g[bereich].1)
            } else {
                Vec::new()
            }
        })
        .unwrap_or_default();
    if zurueck.is_empty() {
        // Sichtbar machen, dass der Knopf nichts tut (alter Knopf, Strg+Z, Tabwechsel).
        ui::status(&Status {
            level: StatusLevel::Info,
            text_key: "status-nichts-zurueck".into(),
            args: Vec::new(),
            expires: 5,
            button: None,
        });
        return Ok(());
    }
    let mut id = naechste_id(&teile);
    let mut ids = Vec::new();
    for mut t in zurueck {
        if teile.iter().any(|x| x.id == t.id) {
            t.id = id;
            id += 1;
        }
        ids.push(t.id);
        teile.push(t);
    }
    speichern(&teile, "schritt-rueckgaengig")?;
    if let Ok(mut a) = AUSWAHL.lock() {
        a[bereich] = ids;
    }
    zeichnen(bereich, &teile)
}

/// Legt die Elemente `ids` in die Ebene `ebene` (ein Schritt).
fn ebene_setzen(bereich: usize, ids: &[u64], ebene: usize) -> Result<(), String> {
    let mut teile = laden();
    let mut geaendert = false;
    for t in teile
        .iter_mut()
        .filter(|t| t.bereich == bereich && ids.contains(&t.id) && t.ebene != ebene)
    {
        t.ebene = ebene;
        geaendert = true;
    }
    if geaendert {
        speichern(&teile, "schritt-ebene")?;
    }
    zeichnen(bereich, &teile)
}

/// 1000 Rechtecke und 1000 Linien in einem Raster, als ein Schritt.
fn zweitausend(bereich: usize) -> Result<(), String> {
    let mut teile = laden();
    let mut id = naechste_id(&teile);
    for i in 0..1000u32 {
        let x = f64::from(i % 40) * 6.0;
        let y = f64::from(i / 40) * 6.0;
        for (art, a, b) in [
            (Art::Rechteck, [x, y], [x + 4.0, y + 3.0]),
            (Art::Linie, [x, y + 4.0], [x + 4.0, y + 5.0]),
        ] {
            teile.push(Teil {
                id,
                bereich,
                art,
                ebene: art.ebene(),
                a,
                b,
            });
            id += 1;
        }
    }
    speichern(&teile, "schritt-zweitausend")?;
    zeichnen(bereich, &teile)?;
    canvas::fit_view(BEREICHE[bereich]);
    Ok(())
}

// ---------------------------------------------------------------- Einstellungen, Tooltip

/// Die Gitterweite aus der Einstellung (mm); ohne gültigen Wert die Vorgabe.
fn gitter() -> f64 {
    settings::get("gitter")
        .and_then(|t| t.trim().parse::<f64>().ok())
        .filter(|x| x.is_finite() && *x > 0.0)
        .unwrap_or(GITTER_VORGABE)
}

/// Setzt das Raster des Bereichs auf die Gitterweite.
fn gitter_anwenden(bereich: usize) {
    if let Err(e) = canvas::set_grid(BEREICHE[bereich], gitter()) {
        log::write(Level::Warning, &e);
    }
}

/// Der Einstellungsdialog: nur die Gitterweite (Länge in mm, Vorgabe wie bisher).
fn einstellungen() -> Dialog {
    Dialog {
        id: "einstellungen".into(),
        title_key: "einstellungen-titel".into(),
        fields: vec![Field {
            id: "gitter".into(),
            label_key: "einstellung-gitter".into(),
            kind: FieldKind::Number(NumberField {
                value: GITTER_VORGABE,
                unit: Unit::Length,
                formula: String::new(),
            }),
        }],
    }
}

/// Merkt das Dezimalzeichen des Programms.
fn dezimal_merken(zeichen: &str) {
    if let Ok(mut d) = DEZIMAL.lock() {
        *d = zeichen.to_string();
    }
}

/// Eine Länge für den Tooltip: in der Einheit des Programms, auf zwei Stellen gerundet.
fn laengentext(mm: f64) -> String {
    let v = if ZOLL.load(Ordering::Relaxed) {
        mm / 25.4
    } else {
        mm
    };
    let text = format!("{}", (v * 100.0).round() / 100.0);
    match DEZIMAL.lock() {
        Ok(d) if !d.is_empty() => text.replace('.', &d),
        _ => text,
    }
}

/// Der Tooltip eines Elements: Breite × Höhe beim Rechteck, die Länge bei der Linie.
fn tooltip_text(t: &Teil) -> String {
    let einheit = if ZOLL.load(Ordering::Relaxed) {
        "in"
    } else {
        "mm"
    };
    let (dx, dy) = ((t.b[0] - t.a[0]).abs(), (t.b[1] - t.a[1]).abs());
    match t.art {
        Art::Rechteck => i18n::text(
            "tooltip-rechteck",
            &[
                ("b".into(), laengentext(dx)),
                ("h".into(), laengentext(dy)),
                ("einheit".into(), einheit.into()),
            ],
        ),
        Art::Linie => i18n::text(
            "tooltip-linie",
            &[
                ("l".into(), laengentext(dx.hypot(dy))),
                ("einheit".into(), einheit.into()),
            ],
        ),
    }
}

// ---------------------------------------------------------------- Zwischenablage

/// Die Elemente `ids` als Text: je Zeile `rechteck|linie x1 y1 x2 y2` (mm).
fn als_text(bereich: usize, ids: &[u64]) -> String {
    let mut out = String::new();
    for t in laden()
        .iter()
        .filter(|t| t.bereich == bereich && ids.contains(&t.id))
    {
        let art = match t.art {
            Art::Rechteck => "rechteck",
            Art::Linie => "linie",
        };
        out.push_str(&format!(
            "{art} {} {} {} {}\n",
            t.a[0], t.a[1], t.b[0], t.b[1]
        ));
    }
    out
}

/// So viele Zeilen liest „Einfügen“ höchstens.
const MAX_ZEILEN: usize = 10_000;

/// Legt die Elemente aus `text` an (Zeilen wie in [`als_text`], andere werden übersprungen) und
/// wählt sie; ein Schritt.
fn einfuegen(bereich: usize, text: &str) -> Result<(), String> {
    let mut teile = laden();
    let mut id = naechste_id(&teile);
    let mut ids = Vec::new();
    for zeile in text.lines().take(MAX_ZEILEN) {
        let mut w = zeile.split_whitespace();
        let art = match w.next() {
            Some("rechteck") => Art::Rechteck,
            Some("linie") => Art::Linie,
            _ => continue,
        };
        let v: Vec<f64> = w.filter_map(|x| x.parse().ok()).collect();
        if v.len() != 4 || !v.iter().all(|x| x.is_finite()) {
            continue;
        }
        // Ein Rechteck hat `a` unten links und `b` oben rechts, egal in welcher Reihenfolge der Text
        // die Ecken nennt.
        let (a, b) = match art {
            Art::Rechteck => (
                [v[0].min(v[2]), v[1].min(v[3])],
                [v[0].max(v[2]), v[1].max(v[3])],
            ),
            Art::Linie => ([v[0], v[1]], [v[2], v[3]]),
        };
        ids.push(id);
        teile.push(Teil {
            id,
            bereich,
            art,
            ebene: art.ebene(),
            a,
            b,
        });
        id += 1;
    }
    if ids.is_empty() {
        return Ok(());
    }
    speichern(&teile, "schritt-einfuegen")?;
    if let Ok(mut a) = AUSWAHL.lock() {
        a[bereich] = ids;
    }
    zeichnen(bereich, &teile)
}

/// Der Bereich einer Fläche als Ziel von Kopieren und Einfügen (Dialoge gehören dem Plug-in nicht).
fn ziel_bereich(target: &ClipTarget) -> Option<usize> {
    match target {
        ClipTarget::Canvas(ws) => bereich_von(ws),
        ClipTarget::Dialog(_) => None,
    }
}

// ---------------------------------------------------------------- Dialog

/// Die Vorschau im Dialog: das Rechteck mit der neuen Größe.
fn dialog_vorschau(breite: f64, hoehe: f64) -> Vec<u8> {
    let e = Element {
        id: 0,
        style: Style {
            color: Color::Role(ColorRole::Foreground),
            ..stil(false)
        },
        geometry: form(Art::Rechteck, [0.0, 0.0], [breite, hoehe]),
    };
    Writer::from(&[e]).finish()
}

fn dialog(breite: f64, hoehe: f64) -> Dialog {
    let zahl = |value| {
        FieldKind::Number(NumberField {
            value,
            unit: Unit::Length,
            formula: String::new(),
        })
    };
    let feld = |id: &str, kind| Field {
        id: id.into(),
        label_key: format!("feld-{id}"),
        kind,
    };
    Dialog {
        id: "rechteck".into(),
        title_key: "dialog-titel".into(),
        fields: vec![
            feld("breite", zahl(breite)),
            feld("hoehe", zahl(hoehe)),
            feld(
                "vorschau",
                FieldKind::Preview((160, dialog_vorschau(breite, hoehe))),
            ),
        ],
    }
}

/// Öffnet „Rechteck bearbeiten“ für das erste gewählte Rechteck des Bereichs.
fn bearbeiten(bereich: usize) -> Result<(), String> {
    let ids = AUSWAHL
        .lock()
        .map(|a| a[bereich].clone())
        .unwrap_or_default();
    let teile = laden();
    let Some(t) = teile
        .iter()
        .find(|t| t.bereich == bereich && t.art == Art::Rechteck && ids.contains(&t.id))
    else {
        ui::message(Level::Info, &text("kein-rechteck"));
        return Ok(());
    };
    let (breite, hoehe) = (t.b[0] - t.a[0], t.b[1] - t.a[1]);
    if let Ok(mut d) = DIALOG.lock() {
        *d = Some(Bearbeiten {
            bereich,
            id: t.id,
            breite,
            hoehe,
        });
    }
    ui::open_dialog(&dialog(breite, hoehe))
}

/// Eine Länge aus einem Feldwert (endlich und größer als 0).
fn laenge(v: &FieldValue) -> Option<f64> {
    match v {
        FieldValue::Number((x, _)) if x.is_finite() && *x > 0.0 => Some(*x),
        _ => None,
    }
}

/// Übernimmt Breite und Höhe ins Rechteck (die linke untere Ecke bleibt) als einen Schritt.
fn bearbeiten_ok(b: &Bearbeiten) -> Result<(), String> {
    let mut teile = laden();
    let Some(t) = teile
        .iter_mut()
        .find(|t| t.bereich == b.bereich && t.id == b.id)
    else {
        return Ok(());
    };
    t.b = [t.a[0] + b.breite, t.a[1] + b.hoehe];
    speichern(&teile, "schritt-bearbeiten")?;
    zeichnen(b.bereich, &teile)
}

// ---------------------------------------------------------------- Vertrag

impl Guest for Flaeche {
    fn init(info: HostInfo) -> Result<Registration, String> {
        ZOLL.store(info.unit == LengthUnit::Inch, Ordering::Relaxed);
        dezimal_merken(&info.decimal);
        let mut commands = Vec::new();
        let mut workspaces = Vec::new();
        for (ws, k) in BEREICHE.iter().zip(KUERZEL) {
            let id = |name: &str| format!("{name}-{k}");
            for (name, taste) in BEFEHLE {
                commands.push(Command {
                    id: id(name),
                    label_key: format!("{name}-befehl"),
                    icon: None,
                    shortcut: taste.map(Into::into),
                    workspace: Some((*ws).into()),
                    // „Rechteck“ steht zusätzlich im Menü „Erstellen“ (und bleibt in der Leiste des
                    // Arbeitsbereichs); die Hilfsbefehle für Kontextmenü und Statusknopf sind
                    // nirgends sichtbar (`hidden`); die anderen wie bisher unter „Zusatzmodule“.
                    places: if name == "rechteck" {
                        vec!["menu.create".into()]
                    } else if HILFSBEFEHLE.contains(&name) {
                        vec!["hidden".into()]
                    } else {
                        Vec::new()
                    },
                });
            }
            workspaces.push(Workspace {
                id: (*ws).into(),
                label_key: (*ws).into(),
                icon: Some("flaeche".into()),
                toolbar: vec![
                    ToolbarGroup {
                        id: "zeichnen".into(),
                        label_key: "gruppe-zeichnen".into(),
                        buttons: vec![id("rechteck"), id("linie")],
                        more: vec![id("zweitausend")],
                    },
                    ToolbarGroup {
                        id: "aendern".into(),
                        label_key: "gruppe-aendern".into(),
                        buttons: vec![id("loeschen"), id("bearbeiten")],
                        more: Vec::new(),
                    },
                ],
            });
        }
        Ok(Registration {
            commands,
            workspaces,
            settings: Some(einstellungen()),
        })
    }

    fn run_command(id: String) -> Result<(), String> {
        // Bei 0.4 ruft das Programm nur `run-command-in`; der Vollständigkeit halber ohne Kontext.
        Flaeche::run_command_in(
            id,
            CommandContext {
                workspace: None,
                target: None,
            },
        )
    }

    fn run_command_in(id: String, ctx: CommandContext) -> Result<(), String> {
        let (name, k) = id.rsplit_once('-').ok_or("unbekannter Befehl")?;
        // Der Arbeitsbereich der Anmeldung (das Programm wechselt ihn nicht); sonst nach dem Kürzel.
        let bereich = ctx
            .workspace
            .as_deref()
            .and_then(bereich_von)
            .or_else(|| KUERZEL.iter().position(|x| *x == k))
            .ok_or("unbekannter Befehl")?;
        match name {
            "rechteck" => werkzeug_beginnen(bereich, Art::Rechteck),
            "linie" => werkzeug_beginnen(bereich, Art::Linie),
            "loeschen" => loeschen(bereich, &ziele(bereich, ctx.target)),
            "bearbeiten" => bearbeiten(bereich),
            "zweitausend" => zweitausend(bereich),
            "rueckgaengig" => rueckgaengig(bereich),
            _ => match name
                .strip_prefix("ebene-")
                .and_then(|e| EBENEN.iter().position(|x| *x == e))
            {
                Some(ebene) => ebene_setzen(bereich, &ziele(bereich, ctx.target), ebene),
                None => Err(format!("unbekannter Befehl: {id}")),
            },
        }
    }

    fn handle_dialog(id: String, event: DialogEvent) -> Result<(), String> {
        if id != "rechteck" {
            return Ok(());
        }
        let mut guard = DIALOG.lock().map_err(|e| e.to_string())?;
        let Some(d) = guard.as_mut() else {
            return Ok(());
        };
        match event {
            DialogEvent::Changed((feld, wert)) => {
                if let Some(x) = laenge(&wert) {
                    match feld.as_str() {
                        "breite" => d.breite = x,
                        "hoehe" => d.hoehe = x,
                        _ => return Ok(()),
                    }
                    // Derselbe Dialog mit neuer Vorschau ersetzt den offenen.
                    ui::open_dialog(&dialog(d.breite, d.hoehe))?;
                }
                Ok(())
            }
            DialogEvent::Ok(werte) => {
                for (feld, wert) in &werte {
                    match (feld.as_str(), laenge(wert)) {
                        ("breite", Some(x)) => d.breite = x,
                        ("hoehe", Some(x)) => d.hoehe = x,
                        _ => {}
                    }
                }
                let b = guard.take();
                drop(guard);
                b.map_or(Ok(()), |b| bearbeiten_ok(&b))
            }
            DialogEvent::Cancel => {
                *guard = None;
                Ok(())
            }
        }
    }

    fn on_result(_id: u64, _result: RequestResult) {}

    fn shutdown() {}

    fn on_document(e: DocumentEvent) {
        match e {
            DocumentEvent::Opened | DocumentEvent::Switched | DocumentEvent::ChangedByUndo => {
                // Die Auswahl gehört zum Tab (oder nennt nach Rückgängig Verschwundenes).
                if let Ok(mut a) = AUSWAHL.lock() {
                    *a = [Vec::new(), Vec::new()];
                }
                // Was gelöscht wurde, gehört zum Tab und zum Stand vor dem Rückgängig.
                if let Ok(mut g) = GELOESCHT.lock() {
                    *g = [(Vec::new(), Vec::new()), (Vec::new(), Vec::new())];
                }
                alles_zeichnen();
            }
            DocumentEvent::Closed => {}
        }
    }

    fn section_upgrade(old_schema: u32, bytes: Vec<u8>) -> Result<Vec<u8>, String> {
        // Schema 1 hat dieselben Bytes (nur ohne das Ebenen-Bit, das als „von Haus aus“ gilt).
        match old_schema {
            1 => Ok(bytes),
            n => Err(format!("unbekanntes Schema {n}")),
        }
    }

    fn tree() -> Vec<TreeNode> {
        Vec::new()
    }

    fn on_tree(_node: String, _e: TreeEvent) {}

    fn on_model(_changed: Vec<u64>) {}

    fn on_canvas(workspace: String, e: CanvasEvent) -> Result<(), String> {
        let Some(bereich) = bereich_von(&workspace) else {
            return Ok(());
        };
        let werkzeug = WERKZEUG
            .lock()
            .map(|w| w.as_ref().is_some_and(|w| w.bereich == bereich))
            .unwrap_or(false);
        match e {
            CanvasEvent::PointerDown(p) if werkzeug && p.button == MouseButton::Left => {
                werkzeug_klick(bereich, [p.pos.0, p.pos.1])
            }
            CanvasEvent::PointerMove(p) if werkzeug => {
                werkzeug_vorschau(bereich, [p.pos.0, p.pos.1])
            }
            CanvasEvent::ToolEnded(_) => werkzeug_aufraeumen(bereich),
            CanvasEvent::SelectionChanged(ids) => {
                if let Ok(mut a) = AUSWAHL.lock() {
                    a[bereich] = ids;
                }
                Ok(())
            }
            CanvasEvent::DragFinished((ids, dx, dy)) => verschieben(bereich, &ids, dx, dy),
            CanvasEvent::WorkspaceActivated => zeichnen(bereich, &laden()),
            _ => Ok(()),
        }
    }

    fn workspace_tree(workspace: String) -> Vec<TreeNode> {
        let Some(bereich) = bereich_von(&workspace) else {
            return Vec::new();
        };
        let teile = laden();
        let sichtbar = SICHTBAR.lock().map(|s| s[bereich]).unwrap_or([true; 2]);
        let mut knoten = Vec::new();
        for (i, ebene) in EBENEN.into_iter().enumerate() {
            knoten.push(TreeNode {
                id: ebene.into(),
                parent: None,
                label: text(&format!("ebene-{ebene}")),
                icon: None,
                visible: Some(sichtbar[i]),
                commands: Vec::new(),
                tooltip: None,
            });
            let eigene = teile
                .iter()
                .filter(|t| t.bereich == bereich && t.ebene == i);
            for (n, t) in eigene.take(MAX_KNOTEN).enumerate() {
                let schluessel = match t.art {
                    Art::Rechteck => "knoten-rechteck",
                    Art::Linie => "knoten-linie",
                };
                knoten.push(TreeNode {
                    id: format!("e{}", t.id),
                    parent: Some(ebene.into()),
                    label: i18n::text(schluessel, &[("n".into(), (n + 1).to_string())]),
                    icon: None,
                    visible: None,
                    commands: Vec::new(),
                    tooltip: Some(tooltip_text(t)),
                });
            }
        }
        knoten
    }

    fn on_workspace_tree(workspace: String, node: String, e: TreeEvent) {
        let Some(bereich) = bereich_von(&workspace) else {
            return;
        };
        let r = match e {
            TreeEvent::SetVisible(an) => match EBENEN.iter().position(|id| *id == node) {
                Some(i) => {
                    if let Ok(mut s) = SICHTBAR.lock() {
                        s[bereich][i] = an;
                    }
                    canvas::set_layers(BEREICHE[bereich], &ebenen(bereich))
                }
                None => Ok(()),
            },
            TreeEvent::Select => match node.strip_prefix('e').and_then(|n| n.parse().ok()) {
                Some(id) => {
                    if let Ok(mut a) = AUSWAHL.lock() {
                        a[bereich] = vec![id];
                    }
                    canvas::set_selection(BEREICHE[bereich], &write_ids(&[id]))
                }
                None => Ok(()),
            },
            TreeEvent::Command(_) => Ok(()),
        };
        if let Err(e) = r {
            log::write(Level::Warning, &e);
        }
    }

    // Vertrag 0.4.

    /// Kontextmenü auf einem Element: „Löschen“ und das Untermenü „Ebene“ mit der anderen Ebene.
    fn context_menu(workspace: String, _at: (f64, f64), ids: Vec<u64>) -> Vec<MenuItem> {
        let (Some(bereich), Some(&treffer)) = (bereich_von(&workspace), ids.first()) else {
            return Vec::new();
        };
        let Some(t) = laden()
            .into_iter()
            .find(|t| t.bereich == bereich && t.id == treffer)
        else {
            return Vec::new();
        };
        let k = KUERZEL[bereich];
        let andere = EBENEN[1 - t.ebene];
        let item = |level: u8, kind: MenuKind| MenuItem { level, kind };
        vec![
            item(0, MenuKind::Command(format!("loeschen-{k}"))),
            item(0, MenuKind::Submenu("menue-ebene".into())),
            item(1, MenuKind::Command(format!("ebene-{andere}-{k}"))),
        ]
    }

    fn tooltip(workspace: String, id: u64) -> Option<String> {
        let bereich = bereich_von(&workspace)?;
        laden()
            .iter()
            .find(|t| t.bereich == bereich && t.id == id)
            .map(tooltip_text)
    }

    fn on_settings(changed: Vec<String>) {
        if changed.iter().any(|k| k == "gitter") {
            for b in 0..BEREICHE.len() {
                gitter_anwenden(b);
            }
        }
    }

    fn on_environment(e: Environment) {
        // Einheit und Sprache haben sich geändert: Beschriftungen (Ebenen) neu holen.
        ZOLL.store(e.unit == LengthUnit::Inch, Ordering::Relaxed);
        dezimal_merken(&e.decimal);
        alles_zeichnen();
    }

    fn on_paste(target: ClipTarget, text: String) -> Result<(), String> {
        match ziel_bereich(&target) {
            Some(bereich) => einfuegen(bereich, &text),
            None => Ok(()),
        }
    }

    fn on_copy(target: ClipTarget) -> Result<(), String> {
        let Some(bereich) = ziel_bereich(&target) else {
            return Ok(());
        };
        let ids = ziele(bereich, None);
        if ids.is_empty() {
            return Ok(());
        }
        clipboard::write_text(&als_text(bereich, &ids))
    }

    fn on_cut(target: ClipTarget) -> Result<(), String> {
        let Some(bereich) = ziel_bereich(&target) else {
            return Ok(());
        };
        let ids = ziele(bereich, None);
        if ids.is_empty() {
            return Ok(());
        }
        clipboard::write_text(&als_text(bereich, &ids))?;
        entfernen(bereich, &ids, Weg::Ausschneiden)
    }
}

export!(Flaeche);
