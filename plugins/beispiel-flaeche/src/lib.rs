//! Beispiel-Plug-in (Vertrag 0.3): zwei Arbeitsbereiche mit Zeichenfläche, „Fläche A“ und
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
//! Die Daten stehen im Abschnitt des Dokuments (Schema 1, eigene kleine Bytes); Ebenen, Auswahl
//! und Ansicht nicht. Nach `on-document` und `workspace-activated` zeichnet das Plug-in neu. Der
//! Baum eines Arbeitsbereichs zeigt die Ebenen „Rahmen“ und „Linien“ mit Auge und darunter je
//! Element einen Knoten.

// Der von wit-bindgen erzeugte Code für `ui.choose-file` hat mehr als sieben Parameter.
#![allow(clippy::too_many_arguments)]

wit_bindgen::generate!({
    path: "../../crates/planora-plugin-api/wit-0.3",
    world: "plugin",
    generate_all,
});

use planora::plugin::types::{
    ColorRole as Rolle, Command, Dialog, Field, FieldKind, FieldValue, LayerColor, LayerInfo,
    Level, MouseButton, NumberField, Section, ToolbarGroup, Unit, Workspace,
};
use planora::plugin::{canvas, document, i18n, log, ui};
use planora_plugin_api::draw::{
    Color, ColorRole, Element, Geometry, Style, Units, Writer, write_ids, write_points,
};
use std::sync::Mutex;

/// Schema der Daten im Dokument (steht auch als `document-schema` im Manifest).
const SCHEMA: u32 = 1;

/// Die Arbeitsbereiche; der Index ist die Nummer des Bereichs in den Daten.
const BEREICHE: [&str; 2] = ["flaeche-a", "flaeche-b"];
/// Das Kürzel der Befehle je Bereich (`rechteck-a`, `rechteck-b`, …).
const KUERZEL: [&str; 2] = ["a", "b"];

/// Die Befehle je Bereich und ihr vorgeschlagenes Tastenkürzel.
const BEFEHLE: [(&str, Option<&str>); 5] = [
    ("rechteck", Some("R")),
    ("linie", Some("L")),
    ("loeschen", Some("Entf")),
    ("bearbeiten", None),
    ("zweitausend", None),
];

/// Höchstens so viele Elementknoten je Ebene im Baum (der Baum hat höchstens 10 000 Knoten).
const MAX_KNOTEN: usize = 4000;

/// Die Ebenen mit Elementen: Kennung und ihre Art.
const EBENEN: [(&str, Art); 2] = [("rahmen", Art::Rechteck), ("linien", Art::Linie)];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Art {
    Rechteck,
    Linie,
}

/// Ein Element der Daten. Beim Rechteck ist `a` die untere linke, `b` die obere rechte Ecke.
#[derive(Clone, Copy, Debug)]
struct Teil {
    id: u64,
    bereich: usize,
    art: Art,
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
        out.push(match t.art {
            Art::Rechteck => 0,
            Art::Linie => 1,
        });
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
            let art = match c[9] {
                0 => Art::Rechteck,
                1 => Art::Linie,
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
    for (ebene, art) in EBENEN {
        let eigene: Vec<&Teil> = teile
            .iter()
            .filter(|t| t.bereich == bereich && t.art == art)
            .collect();
        canvas::clear_layer(ws, ebene)?;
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

/// Löscht die Auswahl des Bereichs als einen Schritt.
fn loeschen(bereich: usize) -> Result<(), String> {
    let ids = AUSWAHL
        .lock()
        .map(|a| a[bereich].clone())
        .unwrap_or_default();
    let mut teile = laden();
    let vorher = teile.len();
    teile.retain(|t| t.bereich != bereich || !ids.contains(&t.id));
    if teile.len() == vorher {
        return Ok(());
    }
    speichern(&teile, "schritt-loeschen")?;
    if let Ok(mut a) = AUSWAHL.lock() {
        a[bereich].clear();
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
    fn init(_info: HostInfo) -> Result<Registration, String> {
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
        })
    }

    fn run_command(id: String) -> Result<(), String> {
        let (name, k) = id.rsplit_once('-').ok_or("unbekannter Befehl")?;
        let bereich = KUERZEL
            .iter()
            .position(|x| *x == k)
            .ok_or("unbekannter Befehl")?;
        match name {
            "rechteck" => werkzeug_beginnen(bereich, Art::Rechteck),
            "linie" => werkzeug_beginnen(bereich, Art::Linie),
            "loeschen" => loeschen(bereich),
            "bearbeiten" => bearbeiten(bereich),
            "zweitausend" => zweitausend(bereich),
            _ => Err(format!("unbekannter Befehl: {id}")),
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
                alles_zeichnen();
            }
            DocumentEvent::Closed => {}
        }
    }

    fn section_upgrade(_old_schema: u32, bytes: Vec<u8>) -> Result<Vec<u8>, String> {
        // Es gibt nur Schema 1; ein älteres kann es nicht geben.
        Ok(bytes)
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
        for (i, (ebene, art)) in EBENEN.into_iter().enumerate() {
            knoten.push(TreeNode {
                id: ebene.into(),
                parent: None,
                label: text(&format!("ebene-{ebene}")),
                icon: None,
                visible: Some(sichtbar[i]),
                commands: Vec::new(),
            });
            let schluessel = match art {
                Art::Rechteck => "knoten-rechteck",
                Art::Linie => "knoten-linie",
            };
            let eigene = teile
                .iter()
                .filter(|t| t.bereich == bereich && t.art == art);
            for (n, t) in eigene.take(MAX_KNOTEN).enumerate() {
                knoten.push(TreeNode {
                    id: format!("e{}", t.id),
                    parent: Some(ebene.into()),
                    label: i18n::text(schluessel, &[("n".into(), (n + 1).to_string())]),
                    icon: None,
                    visible: None,
                    commands: Vec::new(),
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
            TreeEvent::SetVisible(an) => match EBENEN.iter().position(|(id, _)| *id == node) {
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
}

export!(Flaeche);
