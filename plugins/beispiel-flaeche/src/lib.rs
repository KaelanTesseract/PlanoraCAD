//! Beispiel-Plug-in (SDK `planora-plugin`): zwei Arbeitsbereiche mit Zeichenfläche, „Fläche A“ und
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
//! Neu mit 0.5:
//!
//! - „Raster füllen“ (Menü „Erstellen“) rechnet 20 × 20 Rechtecke in einem Hintergrund-Job
//!   (`job.start`, `run-job`): langsam mit Absicht, mit Fortschritt und „Abbrechen“ in der
//!   Statuszeile. Das Ergebnis kommt in `on-job` als ein Schritt „Raster füllen: N Rechtecke“.
//!   Der Job achtet auf den Abschnitt (`watch = section`): hat sich das Dokument inzwischen
//!   geändert, kommt `stale`, und das Plug-in startet höchstens dreimal neu, danach meldet die
//!   Statuszeile „Ergebnis veraltet“.
//! - „Rechtecke verschieben“ ist ein langer Schritt wie „Verschieben“ in Fusion (`begin-long`, je
//!   Ziehen ein Zwischenstand mit `set`, Eingabe bzw. „Verschieben beenden“ `commit`, Esc bzw.
//!   „Verschieben abbrechen“ `rollback`), siehe [`verschieben_beginnen`]; freies Ziehen bleibt ein
//!   einzelner Schritt.
//! - „Rechtecke importieren“ liest eine Textdatei (Zeilen wie beim Kopieren) in Stücken zu 1 MiB
//!   (`files.size`, `files.read-at`); „Rechtecke exportieren“ schreibt stückweise (`files.append`,
//!   `files.finish`) mit der Kopfzeile `# PlanoraCAD beispiel-flaeche <UTC-Zeit ISO 8601>`.
//! - Der eigene Datenordner: die zuletzt benutzte Gitterweite in `data/einstellungen.txt`, die
//!   berechneten Raster als Vorschau im Zwischenspeicher (`cache/raster-<schlüssel>.bin`; ein
//!   zweites „Raster füllen“ mit derselben Eingabe ist darum sofort fertig).
//! - Nach `recovered` (Neustart nach einem Ausfall), `opened` und `switched` baut das Plug-in
//!   Fläche und Auswahl aus dem Abschnitt neu auf (die Auswahl ist danach leer).
//!
//! Die Daten stehen im Abschnitt des Dokuments (Schema 2, eigene kleine Bytes); Ebenen, Auswahl
//! und Ansicht nicht. Nach `on-document` und `workspace-activated` zeichnet das Plug-in neu. Der
//! Baum eines Arbeitsbereichs zeigt die Ebenen „Rahmen“ und „Linien“ mit Auge und darunter je
//! Element einen Knoten.

use planora_plugin::draw::{
    Color, ColorRole, Element, Geometry, Style, Units, Writer, write_ids, write_points,
};
use planora_plugin::types::{
    Area, CanvasEvent, ClipTarget, ColorRole as Rolle, Command, CommandContext, Dialog,
    DialogEvent, DocumentEvent, Environment, Field, FieldKind, FieldValue, FileFilter, FileMode,
    HostInfo, JobId, JobOutcome, LayerColor, LayerInfo, LengthUnit, Level, MenuItem, MenuKind,
    MouseButton, NumberField, Registration, RequestResult, Section, Status, StatusButton,
    StatusLevel, ToolbarGroup, TreeEvent, TreeNode, Unit, Watch, Workspace,
};
use planora_plugin::{
    Plugin, canvas, clipboard, data, document, files, i18n, job, job_ctx, log, settings, tr, ui,
};

/// Schema der Daten im Dokument (steht auch als `document-schema` im Manifest). Schema 2 kennt im
/// Art-Byte die Ebene (Bit 1); Schema 1 hat dieselben Bytes ohne dieses Bit. Ein älteres Plug-in
/// (0.1.0, Schema 1) kann Schema 2 nicht lesen und lässt die Daten darum unberührt (nur lesbar).
const SCHEMA: u32 = 2;

/// Die Arbeitsbereiche; der Index ist die Nummer des Bereichs in den Daten.
const BEREICHE: [&str; 2] = ["flaeche-a", "flaeche-b"];
/// Das Kürzel der Befehle je Bereich (`rechteck-a`, `rechteck-b`, …).
const KUERZEL: [&str; 2] = ["a", "b"];

/// Die Befehle je Bereich und ihr vorgeschlagenes Tastenkürzel.
const BEFEHLE: [(&str, Option<&str>); 14] = [
    ("rechteck", Some("R")),
    ("linie", Some("L")),
    ("loeschen", Some("Entf")),
    ("bearbeiten", None),
    ("zweitausend", None),
    // Für das Kontextmenü und den Knopf der Statuszeile.
    ("rueckgaengig", None),
    ("ebene-rahmen", None),
    ("ebene-linien", None),
    // Vertrag 0.5: Hintergrund-Job und Dateien in Stücken.
    ("raster", None),
    ("importieren", None),
    ("exportieren", None),
    // „Rechtecke verschieben“ als langer Schritt (wie „Verschieben“ in Fusion).
    ("verschieben", None),
    ("verschieben-fertig", None),
    ("verschieben-abbrechen", None),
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

/// Was „Löschen“ in einem Bereich entfernt hat, für „Rückgängig“ in der Statuszeile: ein Stapel
/// (je „Löschen“ ein Eintrag, „Rückgängig“ nimmt den obersten) und der Stand der Daten nach dem
/// letzten Löschen bzw. Zurückholen. Der Stapel gilt nur, solange das Dokument noch so aussieht
/// (kein anderer Schritt, kein Rückgängig des Programms, kein anderes Tab dazwischen); ein
/// „Löschen“ nach einem anderen Schritt beginnt ihn neu, auch nach einem Schritt im anderen
/// Bereich (der Stand ist das ganze Dokument). Mit dem Rückgängig-Verlauf des Programms ist er
/// nicht verbunden: Den kann ein Plug-in in 1.0 nicht auslösen. Der Stapel hat keine Obergrenze
/// (je Eintrag die gelöschten Elemente); für ein Beispiel genügt das.
#[derive(Default)]
struct Geloescht {
    stand: Vec<u8>,
    stapel: Vec<Vec<Teil>>,
}

/// Das Plug-in (öffentlich, damit Tests es mit dem Test-Host starten können). Sein Zustand steht
/// in der Struktur, nicht in `static`: Jede Instanz (auch die eines Jobs oder eines Tests) hat
/// ihren eigenen.
pub struct Flaeche {
    werkzeug: Option<Werkzeug>,
    /// Die Auswahl je Bereich, wie das Programm sie mit `selection-changed` meldet.
    auswahl: [Vec<u64>; 2],
    /// Sichtbarkeit je Bereich und Ebene (Augen im Baum); gehört nicht ins Dokument.
    sichtbar: [[bool; 2]; 2],
    dialog: Option<Bearbeiten>,
    /// Je Bereich: was „Löschen“ entfernt hat.
    geloescht: [Geloescht; 2],
    /// Das Dezimalzeichen des Programms (aus `host-info` und `on-environment`).
    dezimal: String,
    /// Zeigt das Programm Längen in Zoll (aus `host-info` und `on-environment`)?
    zoll: bool,
    /// Der Bereich, in dem „Rechtecke verschieben“ gerade offen ist.
    verschieben: Option<usize>,
    /// Die laufenden Jobs „Raster füllen“ (nur die Hauptinstanz hat welche).
    auftraege: Vec<Auftrag>,
    /// Die offenen Datei-Dialoge (Kennung aus `ui.choose-file`).
    anfragen: Vec<(u64, Anfrage)>,
}

impl Default for Flaeche {
    fn default() -> Flaeche {
        Flaeche {
            werkzeug: None,
            auswahl: Default::default(),
            sichtbar: [[true; 2]; 2],
            dialog: None,
            geloescht: Default::default(),
            dezimal: String::new(),
            zoll: false,
            verschieben: None,
            auftraege: Vec::new(),
            anfragen: Vec::new(),
        }
    }
}

/// Bereich zur Kennung eines Arbeitsbereichs.
fn bereich_von(ws: &str) -> Option<usize> {
    BEREICHE.iter().position(|b| *b == ws)
}

fn text(key: &str) -> String {
    tr!(key)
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
    speichern_mit(teile, schritt, &[])
}

/// Wie [`speichern`], mit Argumenten für den Text des Schritts (Vertrag 0.5).
fn speichern_mit(teile: &[Teil], schritt: &str, args: &[(String, String)]) -> Result<(), String> {
    document::begin(schritt, args)?;
    if let Err(e) = schreiben(teile) {
        document::rollback();
        return Err(e);
    }
    document::commit()
}

/// Setzt den Abschnitt in einem offenen Schritt (ohne Elemente: kein Abschnitt).
fn schreiben(teile: &[Teil]) -> Result<(), String> {
    if teile.is_empty() {
        document::remove()
    } else {
        document::set(&Section {
            schema: SCHEMA,
            bytes: kodieren(teile),
        })
    }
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

/// Wie die Elemente verschwinden: „Löschen“ oder „Ausschneiden“ (Namen des Schritts und Text der
/// Statuszeile).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Weg {
    Loeschen,
    Ausschneiden,
}

impl Flaeche {
    /// Die Ebenen eines Bereichs. Die Linien haben eine feste RGBA-Farbe (Byte-Reihenfolge
    /// [R, G, B, A], als `u32` little-endian), Rahmen und Vorschau Rollen aus dem Design.
    fn ebenen(&self, bereich: usize) -> Vec<LayerInfo> {
        let sichtbar = self.sichtbar[bereich];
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
    fn zeichnen(&mut self, bereich: usize, teile: &[Teil]) -> Result<(), String> {
        let ws = BEREICHE[bereich];
        canvas::set_layers(ws, &self.ebenen(bereich))?;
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
        self.auswahl[bereich]
            .retain(|id| teile.iter().any(|t| t.bereich == bereich && t.id == *id));
        canvas::set_selection(ws, &write_ids(&self.auswahl[bereich]))
    }

    /// Zeichnet beide Bereiche neu (nach Änderungen am Dokument von außen).
    fn alles_zeichnen(&mut self) {
        let teile = laden();
        for b in 0..BEREICHE.len() {
            if let Err(e) = self.zeichnen(b, &teile) {
                log::write(Level::Warning, &e);
            }
        }
    }

    // ---------------------------------------------------------------- Werkzeuge

    fn werkzeug_beginnen(&mut self, bereich: usize, art: Art) -> Result<(), String> {
        canvas::begin_tool(BEREICHE[bereich])?;
        self.werkzeug = Some(Werkzeug {
            bereich,
            art,
            start: None,
        });
        canvas::set_cursor_hint("hinweis-erster-punkt");
        Ok(())
    }

    /// Ein Klick des Werkzeugs: der erste setzt den Anfang, der zweite übernimmt das Element als
    /// einen Schritt. Das Werkzeug bleibt aktiv: das Rechteck wartet auf einen neuen ersten Punkt,
    /// die Linie setzt am Endpunkt fort.
    fn werkzeug_klick(&mut self, bereich: usize, pos: [f64; 2]) -> Result<(), String> {
        let (art, start) = {
            let Some(w) = self.werkzeug.as_mut().filter(|w| w.bereich == bereich) else {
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
        if let Some(w) = self.werkzeug.as_mut() {
            w.start = start;
        }
        canvas::set_cursor_hint(hinweis);
        canvas::clear_layer(BEREICHE[bereich], "vorschau")?;
        self.zeichnen(bereich, &teile)
    }

    /// Die Vorschau zwischen erstem Punkt und Zeiger.
    fn werkzeug_vorschau(&self, bereich: usize, pos: [f64; 2]) -> Result<(), String> {
        let (art, start) = match &self.werkzeug {
            Some(w) if w.bereich == bereich => match w.start {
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
    fn werkzeug_aufraeumen(&mut self, bereich: usize) -> Result<(), String> {
        self.werkzeug = None;
        canvas::set_cursor_hint("");
        canvas::clear_layer(BEREICHE[bereich], "vorschau")
    }

    // ---------------------------------------------------------------- Ändern

    /// `drag-finished`: verschiebt die gezogenen Elemente. Ohne den Befehl „Rechtecke verschieben“
    /// ist das ein eigener Schritt (`begin`/`commit`); mit offenem Befehl ein Zwischenstand im
    /// langen Schritt (nur `set`, siehe [`verschieben_beginnen`]).
    fn verschieben(&mut self, bereich: usize, ids: &[u64], dx: f64, dy: f64) -> Result<(), String> {
        // Im offenen langen Schritt liefert `document.get` schon den Stand mit den Zwischenständen.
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
            if self.verschieben == Some(bereich) {
                schreiben(&teile)?;
            } else {
                speichern(&teile, "schritt-verschieben")?;
            }
        }
        self.zeichnen(bereich, &teile)
    }

    /// „Rechtecke verschieben“ (wie der Befehl „Verschieben“ in Fusion): öffnet einen langen Schritt
    /// (`begin-long`). Jedes Ziehen der Auswahl ist danach ein Zwischenstand (`set`), den die Fläche
    /// sofort zeigt; Eingabe oder „Verschieben beenden“ übernimmt alles als **einen**
    /// Rückgängig-Schritt (`commit`), Esc oder „Verschieben abbrechen“ verwirft es (`rollback`).
    /// Strg+Z, ein anderes Tab oder eine Skizze brechen ab (`step-cancelled`).
    fn verschieben_beginnen(&mut self, bereich: usize) -> Result<(), String> {
        if self.verschieben.is_some() {
            return Ok(());
        }
        document::begin_long("schritt-rechtecke-verschieben", &[])?;
        self.verschieben = Some(bereich);
        canvas::set_cursor_hint("hinweis-verschieben");
        Ok(())
    }

    /// Beendet „Rechtecke verschieben“: `true` übernimmt (`commit`), `false` verwirft (`rollback`).
    fn verschieben_beenden(&mut self, bereich: usize, uebernehmen: bool) -> Result<(), String> {
        if self.verschieben != Some(bereich) {
            return Ok(());
        }
        self.verschieben = None;
        canvas::set_cursor_hint("");
        let r = if uebernehmen {
            document::commit()
        } else {
            document::rollback();
            Ok(())
        };
        // Nach `rollback` gilt wieder der Stand vor dem Befehl.
        self.zeichnen(bereich, &laden())?;
        r
    }

    /// Die Elemente, auf die ein Befehl wirkt: die Auswahl; zeigt `ziel` (Treffer des Rechtsklicks)
    /// auf ein Element außerhalb der Auswahl, nur dieses (wie in Fusion).
    fn ziele(&self, bereich: usize, ziel: Option<u64>) -> Vec<u64> {
        let auswahl = self.auswahl[bereich].clone();
        match ziel {
            Some(t) if !auswahl.contains(&t) => vec![t],
            _ => auswahl,
        }
    }

    /// Entfernt die Elemente `ids` des Bereichs als einen Schritt, merkt sie für „Rückgängig“ und
    /// meldet den Erfolg in der Statuszeile (mit dem Knopf „Rückgängig“).
    fn entfernen(&mut self, bereich: usize, ids: &[u64], weg_art: Weg) -> Result<(), String> {
        let vorher = laden();
        let stand_vorher = kodieren(&vorher);
        let (weg, bleibt): (Vec<Teil>, Vec<Teil>) = vorher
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
        self.auswahl[bereich].retain(|id| !ids.contains(id));
        let n = weg.len();
        let g = &mut self.geloescht[bereich];
        // Ein anderer Schritt seit dem letzten Löschen (oder Zurückholen): Die älteren Einträge
        // passen nicht mehr zum Dokument.
        if g.stand != stand_vorher {
            g.stapel.clear();
        }
        g.stapel.push(weg);
        g.stand = kodieren(&bleibt);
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
        self.zeichnen(bereich, &bleibt)
    }

    /// Löscht die Elemente `ids` (ein Schritt).
    fn loeschen(&mut self, bereich: usize, ids: &[u64]) -> Result<(), String> {
        self.entfernen(bereich, ids, Weg::Loeschen)
    }

    /// Holt die zuletzt gelöschten Elemente zurück (ein Schritt), aber nur, wenn die Daten noch so
    /// sind wie nach dem letzten Löschen bzw. Zurückholen; sonst tut es nichts (ein alter Knopf,
    /// Tabwechsel, Rückgängig). Wiederholt holt es nacheinander frühere „Löschen“ zurück (siehe
    /// [`Geloescht`]). Eine Kennung, die inzwischen vergeben ist, bekommt eine neue.
    fn rueckgaengig(&mut self, bereich: usize) -> Result<(), String> {
        let mut teile = laden();
        let g = &self.geloescht[bereich];
        let zurueck = if g.stand == kodieren(&teile) {
            g.stapel.last().cloned().unwrap_or_default()
        } else {
            Vec::new()
        };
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
        // Erst nach dem Schritt vom Stapel: Scheitert er, bleibt der Eintrag.
        let g = &mut self.geloescht[bereich];
        g.stapel.pop();
        g.stand = kodieren(&teile);
        self.auswahl[bereich] = ids;
        self.zeichnen(bereich, &teile)
    }

    /// Legt die Elemente `ids` in die Ebene `ebene` (ein Schritt).
    fn ebene_setzen(&mut self, bereich: usize, ids: &[u64], ebene: usize) -> Result<(), String> {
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
        self.zeichnen(bereich, &teile)
    }

    /// 1000 Rechtecke und 1000 Linien in einem Raster, als ein Schritt.
    fn zweitausend(&mut self, bereich: usize) -> Result<(), String> {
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
        self.zeichnen(bereich, &teile)?;
        canvas::fit_view(BEREICHE[bereich]);
        Ok(())
    }
}

// ---------------------------------------------------------------- Einstellungen, Tooltip

/// Die Gitterweite aus der Einstellung (mm); ohne gültigen Wert die zuletzt benutzte aus dem
/// Datenordner, sonst die Vorgabe.
fn gitter() -> f64 {
    let gueltig = |x: &f64| x.is_finite() && *x > 0.0;
    settings::get("gitter")
        .and_then(|t| t.trim().parse::<f64>().ok())
        .filter(gueltig)
        .or_else(|| gitter_gemerkt().filter(gueltig))
        .unwrap_or(GITTER_VORGABE)
}

/// Die Datei im eigenen Datenordner (Bereich `data`) mit der zuletzt benutzten Gitterweite.
const EINSTELLUNGEN: &str = "einstellungen.txt";

/// Die zuletzt benutzte Gitterweite aus `data/einstellungen.txt` (Zeile `gitter=<mm>`).
fn gitter_gemerkt() -> Option<f64> {
    let bytes = data::read(Area::Data, EINSTELLUNGEN).ok()?;
    String::from_utf8_lossy(&bytes)
        .lines()
        .find_map(|z| z.strip_prefix("gitter="))
        .and_then(|w| w.trim().parse().ok())
}

/// Merkt die Gitterweite `w` im Datenordner (bleibt über Updates des Plug-ins hinweg).
fn gitter_merken(w: f64) {
    if let Err(e) = data::write(
        Area::Data,
        EINSTELLUNGEN,
        format!("gitter={w}\n").as_bytes(),
    ) {
        log::write(Level::Warning, &e);
    }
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

impl Flaeche {
    /// Merkt das Dezimalzeichen des Programms.
    fn dezimal_merken(&mut self, zeichen: &str) {
        self.dezimal = zeichen.to_string();
    }

    /// Eine Länge für den Tooltip: in der Einheit des Programms, auf zwei Stellen gerundet.
    fn laengentext(&self, mm: f64) -> String {
        let v = if self.zoll { mm / 25.4 } else { mm };
        let text = format!("{}", (v * 100.0).round() / 100.0);
        if self.dezimal.is_empty() {
            text
        } else {
            text.replace('.', &self.dezimal)
        }
    }

    /// Der Tooltip eines Elements: Breite × Höhe beim Rechteck, die Länge bei der Linie.
    fn tooltip_text(&self, t: &Teil) -> String {
        let einheit = if self.zoll { "in" } else { "mm" };
        let (dx, dy) = ((t.b[0] - t.a[0]).abs(), (t.b[1] - t.a[1]).abs());
        match t.art {
            Art::Rechteck => i18n::text(
                "tooltip-rechteck",
                &[
                    ("b".into(), self.laengentext(dx)),
                    ("h".into(), self.laengentext(dy)),
                    ("einheit".into(), einheit.into()),
                ],
            ),
            Art::Linie => i18n::text(
                "tooltip-linie",
                &[
                    ("l".into(), self.laengentext(dx.hypot(dy))),
                    ("einheit".into(), einheit.into()),
                ],
            ),
        }
    }
}

// ---------------------------------------------------------------- Zwischenablage

/// Ein Element als Textzeile `rechteck|linie x1 y1 x2 y2` (mm, mit Zeilenende).
fn zeile(t: &Teil) -> String {
    let art = match t.art {
        Art::Rechteck => "rechteck",
        Art::Linie => "linie",
    };
    format!("{art} {} {} {} {}\n", t.a[0], t.a[1], t.b[0], t.b[1])
}

/// Die Elemente `ids` als Text: je Zeile eine [`zeile`].
fn als_text(bereich: usize, ids: &[u64]) -> String {
    laden()
        .iter()
        .filter(|t| t.bereich == bereich && ids.contains(&t.id))
        .map(zeile)
        .collect()
}

/// So viele Zeilen liest „Einfügen“ höchstens (und so viele Elemente „Importieren“).
const MAX_ZEILEN: usize = 10_000;

/// Ein Element aus einer Zeile wie in [`zeile`]: Art und die zwei Punkte (sonst `None`).
fn zeile_lesen(zeile: &str) -> Option<(Art, [f64; 2], [f64; 2])> {
    let mut w = zeile.split_whitespace();
    let art = match w.next() {
        Some("rechteck") => Art::Rechteck,
        Some("linie") => Art::Linie,
        _ => return None,
    };
    let v: Vec<f64> = w.filter_map(|x| x.parse().ok()).collect();
    if v.len() != 4 || !v.iter().all(|x| x.is_finite()) {
        return None;
    }
    // Ein Rechteck hat `a` unten links und `b` oben rechts, egal in welcher Reihenfolge der Text
    // die Ecken nennt.
    Some(match art {
        Art::Rechteck => (
            art,
            [v[0].min(v[2]), v[1].min(v[3])],
            [v[0].max(v[2]), v[1].max(v[3])],
        ),
        Art::Linie => (art, [v[0], v[1]], [v[2], v[3]]),
    })
}

impl Flaeche {
    /// Legt die Elemente aus `text` an (Zeilen wie in [`zeile`], andere werden übersprungen) und
    /// wählt sie; ein Schritt.
    fn einfuegen(&mut self, bereich: usize, text: &str) -> Result<(), String> {
        let neu: Vec<_> = text
            .lines()
            .take(MAX_ZEILEN)
            .filter_map(zeile_lesen)
            .collect();
        self.anlegen(bereich, &neu, "schritt-einfuegen", &[])
    }

    /// Legt die Elemente `neu` im Bereich an und wählt sie; ein Schritt `schritt` (ohne Elemente
    /// keiner).
    fn anlegen(
        &mut self,
        bereich: usize,
        neu: &[(Art, [f64; 2], [f64; 2])],
        schritt: &str,
        args: &[(String, String)],
    ) -> Result<(), String> {
        let mut teile = laden();
        let mut ids = Vec::new();
        for (id, &(art, a, b)) in (naechste_id(&teile)..).zip(neu) {
            ids.push(id);
            teile.push(Teil {
                id,
                bereich,
                art,
                ebene: art.ebene(),
                a,
                b,
            });
        }
        if ids.is_empty() {
            return Ok(());
        }
        speichern_mit(&teile, schritt, args)?;
        self.auswahl[bereich] = ids;
        self.zeichnen(bereich, &teile)
    }
}

/// Der Bereich einer Fläche als Ziel von Kopieren und Einfügen (Dialoge gehören dem Plug-in nicht).
fn ziel_bereich(target: &ClipTarget) -> Option<usize> {
    match target {
        ClipTarget::Canvas(ws) => bereich_von(ws),
        ClipTarget::Dialog(_) => None,
    }
}

// ---------------------------------------------------------------- Raster füllen (Job, 0.5)

/// So viele Zellen hat das Raster je Richtung (20 × 20 = 400 Rechtecke).
const RASTER_ZELLEN: u32 = 20;
/// Eine Zelle ist so viele Gitterweiten groß.
const RASTER_GITTER: f64 = 5.0;
/// So oft startet „Raster füllen“ nach einem veralteten Ergebnis (`stale`) höchstens neu.
const MAX_NEUSTARTS: u32 = 3;
/// Höchstens so viele Rechtecke rechnet ein Job (Schutz vor unsinniger Eingabe).
const MAX_RASTER: usize = 10_000;

/// Ein laufender Job „Raster füllen“: sein Bereich und wie oft er schon neu gestartet wurde.
struct Auftrag {
    id: JobId,
    bereich: usize,
    neustarts: u32,
}

/// Die Eingabe des Jobs: Grenzen `x0 y0 x1 y1` und Zellweite (mm), je als f64 (LE).
fn raster_eingabe() -> Vec<u8> {
    let zelle = RASTER_GITTER * gitter();
    let ende = zelle * f64::from(RASTER_ZELLEN);
    [0.0, 0.0, ende, ende, zelle]
        .iter()
        .flat_map(|v| v.to_le_bytes())
        .collect()
}

/// Bytes als f64 (LE); ein Rest unter 8 Bytes fällt weg.
fn zahlen(bytes: &[u8]) -> Vec<f64> {
    bytes
        .as_chunks::<8>()
        .0
        .iter()
        .map(|c| f64::from_le_bytes(*c))
        .collect()
}

/// FNV-1a mit 64 Bit: der Schlüssel der Vorschau im Zwischenspeicher.
fn fnv(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, b| {
        (h ^ u64::from(*b)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

impl Flaeche {
    /// „Raster füllen“: merkt die Gitterweite und startet den Job.
    fn raster_starten(&mut self, bereich: usize) -> Result<(), String> {
        gitter_merken(gitter());
        self.raster_job(bereich, 0)
    }

    /// Startet den Job `raster` für den Bereich; `watch = section`: ändert sich der Abschnitt (oder
    /// das aktive Dokument), bevor das Ergebnis zugestellt wird, kommt `stale` statt `done`.
    fn raster_job(&mut self, bereich: usize, neustarts: u32) -> Result<(), String> {
        let id = job::start(
            "raster",
            &raster_eingabe(),
            "raster-job",
            &[],
            Watch::Section,
        )?;
        self.auftraege.push(Auftrag {
            id,
            bereich,
            neustarts,
        });
        Ok(())
    }
}

/// `run-job("raster")` in der Job-Instanz: rechnet die Rechtecke (je vier f64: unten links, oben
/// rechts) Zeile für Zeile, langsam mit Absicht, meldet den Fortschritt und fragt den Abbruch ab.
/// Das Ergebnis liegt danach als Vorschau im Zwischenspeicher; dieselbe Eingabe kommt beim
/// nächsten Mal von dort.
fn raster_rechnen(eingabe: &[u8]) -> Result<Vec<u8>, String> {
    let [x0, y0, x1, y1, zelle] = zahlen(eingabe)[..] else {
        return Err("Eingabe: fünf Zahlen erwartet".into());
    };
    if !(zelle.is_finite() && zelle > 0.0) {
        return Err("Eingabe: Zellweite".into());
    }
    let nx = ((x1 - x0) / zelle).floor();
    let ny = ((y1 - y0) / zelle).floor();
    if !(nx >= 0.0 && ny >= 0.0 && nx * ny <= MAX_RASTER as f64) {
        return Err("Eingabe: zu viele Zellen".into());
    }
    let (nx, ny) = (nx as u32, ny as u32);
    let vorschau = format!("raster-{:016x}.bin", fnv(eingabe));
    if let Ok(b) = data::read(Area::Cache, &vorschau)
        && b.len() == (nx * ny) as usize * 32
    {
        job_ctx::progress(Some(1.0));
        return Ok(b);
    }
    let rand = zelle * 0.1;
    let mut out = Vec::with_capacity((nx * ny) as usize * 32);
    for j in 0..ny {
        if job_ctx::cancelled() {
            return Err("abgebrochen".into());
        }
        job_ctx::progress(Some(j as f32 / ny as f32));
        // Langsam mit Absicht: das Beispiel zeigt Fortschritt und „Abbrechen“.
        std::thread::sleep(std::time::Duration::from_millis(40));
        let y = y0 + f64::from(j) * zelle;
        for i in 0..nx {
            let x = x0 + f64::from(i) * zelle;
            for v in [x + rand, y + rand, x + zelle - rand, y + zelle - rand] {
                out.extend(v.to_le_bytes());
            }
        }
    }
    // Der Zwischenspeicher darf fehlen (voll, geleert): dann rechnet der nächste Job neu.
    if let Err(e) = data::write(Area::Cache, &vorschau, &out) {
        log::write(Level::Warning, &e);
    }
    job_ctx::progress(Some(1.0));
    Ok(out)
}

impl Flaeche {
    /// `on-job` in der Hauptinstanz: `done` wird ein Schritt „Raster füllen: N Rechtecke“; `stale`
    /// startet höchstens [`MAX_NEUSTARTS`]-mal neu (mit der Eingabe von jetzt), danach meldet die
    /// Statuszeile „Ergebnis veraltet“; ein abgebrochener Job hinterlässt nichts.
    fn raster_fertig(&mut self, id: JobId, outcome: JobOutcome) {
        let Some(i) = self.auftraege.iter().position(|x| x.id == id) else {
            return;
        };
        let a = self.auftraege.remove(i);
        let r = match outcome {
            JobOutcome::Done(bytes) => {
                let neu: Vec<_> = zahlen(&bytes)
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .map(|r| (Art::Rechteck, [r[0], r[1]], [r[2], r[3]]))
                    .collect();
                let n = neu.len().to_string();
                self.anlegen(a.bereich, &neu, "raster-fertig", &[("n".into(), n)])
            }
            JobOutcome::Stale if a.neustarts < MAX_NEUSTARTS => {
                self.raster_job(a.bereich, a.neustarts + 1)
            }
            JobOutcome::Stale => {
                melden(StatusLevel::Warning, "raster-veraltet", Vec::new());
                Ok(())
            }
            JobOutcome::Cancelled => Ok(()),
            JobOutcome::Failed(e) | JobOutcome::Crashed(e) => Err(e),
        };
        if let Err(e) = r {
            melden(
                StatusLevel::Error,
                "raster-fehler",
                vec![("fehler".into(), e)],
            );
        }
    }
}

/// Eine Meldung in der Statuszeile (ohne Knopf, 8 s).
fn melden(level: StatusLevel, key: &str, args: Vec<(String, String)>) {
    ui::status(&Status {
        level,
        text_key: key.into(),
        args,
        expires: 8,
        button: None,
    });
}

// ---------------------------------------------------------------- Importieren, Exportieren (0.5)

/// Stückgröße beim Lesen und Schreiben der Dateien.
const STUECK: u32 = 1 << 20;
/// Länger darf eine Zeile beim Importieren nicht werden.
const MAX_ZEILE: usize = 16 << 20;

/// Wofür ein Datei-Dialog offen ist.
#[derive(Clone, Copy)]
enum Anfrage {
    Importieren(usize),
    Exportieren(usize),
}

impl Flaeche {
    /// Öffnet den Datei-Dialog (Textdateien); die Wahl kommt über `on-result`.
    fn datei_waehlen(&mut self, anfrage: Anfrage) -> Result<(), String> {
        let filter = [FileFilter {
            label_key: "filter-text".into(),
            extensions: vec!["txt".into()],
        }];
        let id = match anfrage {
            Anfrage::Importieren(_) => ui::choose_file(FileMode::Open, &filter, ""),
            Anfrage::Exportieren(_) => ui::choose_file(FileMode::Save, &filter, "rechtecke.txt"),
        };
        self.anfragen.push((id, anfrage));
        Ok(())
    }

    /// Liest die Datei `h` in Stücken zu 1 MiB (`files.read-at`) und legt ihre Elemente als einen
    /// Schritt „Importieren“ an. Eine Zeile kann über einer Stückgrenze liegen: ausgewertet werden
    /// nur ganze Zeilen, der Rest wartet auf das nächste Stück.
    fn importieren(&mut self, bereich: usize, h: u64) -> Result<(), String> {
        let groesse = files::size(h)?;
        let mut neu = Vec::new();
        let mut rest: Vec<u8> = Vec::new();
        let mut pos = 0u64;
        while pos < groesse && neu.len() < MAX_ZEILEN {
            let stueck = files::read_at(h, pos, STUECK)?;
            if stueck.is_empty() {
                break;
            }
            pos += stueck.len() as u64;
            rest.extend_from_slice(&stueck);
            if let Some(ende) = rest.iter().rposition(|b| *b == b'\n') {
                zeilen_lesen(&rest[..=ende], &mut neu);
                rest.drain(..=ende);
            } else if rest.len() > MAX_ZEILE {
                return Err(text("import-zeile-zu-lang"));
            }
        }
        zeilen_lesen(&rest, &mut neu);
        neu.truncate(MAX_ZEILEN);
        self.anlegen(bereich, &neu, "schritt-importieren", &[])
    }
}

/// Die Elemente aus ganzen Zeilen (Kommentare `#` und Unbekanntes werden übersprungen).
fn zeilen_lesen(bytes: &[u8], neu: &mut Vec<(Art, [f64; 2], [f64; 2])>) {
    neu.extend(
        String::from_utf8_lossy(bytes)
            .lines()
            .filter_map(zeile_lesen),
    );
}

/// Schreibt die Elemente des Bereichs in die Datei `h`: Kopfzeile mit der Zeit (UTC), dann je
/// Element eine Zeile; in Stücken (`files.append`) in eine Zwischendatei neben dem Ziel, die
/// `files.finish` an seine Stelle setzt. Bei einem Fehler bleibt das Ziel, wie es war
/// (`files.abort`). Kein Schritt: das Dokument ändert sich nicht.
fn exportieren(bereich: usize, h: u64) -> Result<(), String> {
    let teile = laden();
    let eigene: Vec<&Teil> = teile.iter().filter(|t| t.bereich == bereich).collect();
    let schreiben = || -> Result<(), String> {
        let mut puffer = format!("# PlanoraCAD beispiel-flaeche {}\n", utc_jetzt()).into_bytes();
        for t in &eigene {
            puffer.extend_from_slice(zeile(t).as_bytes());
            if puffer.len() >= STUECK as usize {
                files::append(h, &puffer)?;
                puffer.clear();
            }
        }
        files::append(h, &puffer)?;
        files::finish(h)
    };
    if let Err(e) = schreiben() {
        files::abort(h);
        return Err(e);
    }
    melden(
        StatusLevel::Success,
        "status-exportiert",
        vec![("n".into(), eigene.len().to_string())],
    );
    Ok(())
}

/// Die Zeit jetzt als `JJJJ-MM-TTThh:mm:ssZ` (UTC; die Wanduhr des Programms hat ganze Sekunden).
fn utc_jetzt() -> String {
    let s = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let (j, m, t) = datum((s / 86_400) as i64);
    let rest = s % 86_400;
    format!(
        "{j:04}-{m:02}-{t:02}T{:02}:{:02}:{:02}Z",
        rest / 3600,
        rest / 60 % 60,
        rest % 60
    )
}

/// Das Datum (Jahr, Monat, Tag) zu Tagen seit 1970-01-01 im gregorianischen Kalender (Verfahren
/// „civil from days“ von H. Hinnant; ohne Bibliothek für Datum und Zeit).
fn datum(tage: i64) -> (i64, i64, i64) {
    let z = tage + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let t = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m, t)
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

impl Flaeche {
    /// Öffnet „Rechteck bearbeiten“ für das erste gewählte Rechteck des Bereichs.
    fn bearbeiten(&mut self, bereich: usize) -> Result<(), String> {
        let ids = &self.auswahl[bereich];
        let teile = laden();
        let Some(t) = teile
            .iter()
            .find(|t| t.bereich == bereich && t.art == Art::Rechteck && ids.contains(&t.id))
        else {
            ui::message(Level::Info, &text("kein-rechteck"));
            return Ok(());
        };
        let (breite, hoehe) = (t.b[0] - t.a[0], t.b[1] - t.a[1]);
        self.dialog = Some(Bearbeiten {
            bereich,
            id: t.id,
            breite,
            hoehe,
        });
        ui::open_dialog(&dialog(breite, hoehe))
    }
}

/// Eine Länge aus einem Feldwert (endlich und größer als 0).
fn laenge(v: &FieldValue) -> Option<f64> {
    match v {
        FieldValue::Number((x, _)) if x.is_finite() && *x > 0.0 => Some(*x),
        _ => None,
    }
}

impl Flaeche {
    /// Übernimmt Breite und Höhe ins Rechteck (die linke untere Ecke bleibt) als einen Schritt.
    fn bearbeiten_ok(&mut self, b: &Bearbeiten) -> Result<(), String> {
        let mut teile = laden();
        let Some(t) = teile
            .iter_mut()
            .find(|t| t.bereich == b.bereich && t.id == b.id)
        else {
            return Ok(());
        };
        t.b = [t.a[0] + b.breite, t.a[1] + b.hoehe];
        speichern(&teile, "schritt-bearbeiten")?;
        self.zeichnen(b.bereich, &teile)
    }
}

// ---------------------------------------------------------------- Vertrag

impl Plugin for Flaeche {
    fn init(&mut self, info: HostInfo) -> Result<Registration, String> {
        self.zoll = info.unit == LengthUnit::Inch;
        self.dezimal_merken(&info.decimal);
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
                    places: if name == "rechteck" || name == "raster" {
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
                        more: vec![id("zweitausend"), id("raster")],
                    },
                    ToolbarGroup {
                        id: "aendern".into(),
                        label_key: "gruppe-aendern".into(),
                        buttons: vec![id("loeschen"), id("bearbeiten"), id("verschieben")],
                        more: vec![
                            id("verschieben-fertig"),
                            id("verschieben-abbrechen"),
                            id("importieren"),
                            id("exportieren"),
                        ],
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

    fn run_command_in(&mut self, id: String, ctx: CommandContext) -> Result<(), String> {
        let (name, k) = id.rsplit_once('-').ok_or("unbekannter Befehl")?;
        // Der Arbeitsbereich der Anmeldung (das Programm wechselt ihn nicht); sonst nach dem Kürzel.
        let bereich = ctx
            .workspace
            .as_deref()
            .and_then(bereich_von)
            .or_else(|| KUERZEL.iter().position(|x| *x == k))
            .ok_or("unbekannter Befehl")?;
        match name {
            "rechteck" => self.werkzeug_beginnen(bereich, Art::Rechteck),
            "linie" => self.werkzeug_beginnen(bereich, Art::Linie),
            "loeschen" => self.loeschen(bereich, &self.ziele(bereich, ctx.target)),
            "bearbeiten" => self.bearbeiten(bereich),
            "zweitausend" => self.zweitausend(bereich),
            "rueckgaengig" => self.rueckgaengig(bereich),
            "raster" => self.raster_starten(bereich),
            "verschieben" => self.verschieben_beginnen(bereich),
            "verschieben-fertig" => self.verschieben_beenden(bereich, true),
            "verschieben-abbrechen" => self.verschieben_beenden(bereich, false),
            "importieren" => self.datei_waehlen(Anfrage::Importieren(bereich)),
            "exportieren" => self.datei_waehlen(Anfrage::Exportieren(bereich)),
            _ => match name
                .strip_prefix("ebene-")
                .and_then(|e| EBENEN.iter().position(|x| *x == e))
            {
                Some(ebene) => self.ebene_setzen(bereich, &self.ziele(bereich, ctx.target), ebene),
                None => Err(format!("unbekannter Befehl: {id}")),
            },
        }
    }

    fn handle_dialog(&mut self, id: String, event: DialogEvent) -> Result<(), String> {
        if id != "rechteck" {
            return Ok(());
        }
        let Some(d) = self.dialog.as_mut() else {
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
                let b = self.dialog.take();
                b.map_or(Ok(()), |b| self.bearbeiten_ok(&b))
            }
            DialogEvent::Cancel => {
                self.dialog = None;
                Ok(())
            }
        }
    }

    fn on_result(&mut self, id: u64, result: RequestResult) {
        let anfrage = self
            .anfragen
            .iter()
            .position(|(x, _)| *x == id)
            .map(|i| self.anfragen.remove(i).1);
        // Abgebrochen (oder fremd): nichts zu tun.
        let (Some(anfrage), RequestResult::File(h)) = (anfrage, result) else {
            return;
        };
        let r = match anfrage {
            Anfrage::Importieren(b) => self.importieren(b, h),
            Anfrage::Exportieren(b) => exportieren(b, h),
        };
        if let Err(e) = r {
            melden(
                StatusLevel::Error,
                "datei-fehler",
                vec![("fehler".into(), e)],
            );
        }
    }

    fn on_shutdown(&mut self) {}

    fn on_document(&mut self, e: DocumentEvent) {
        match e {
            DocumentEvent::Opened
            | DocumentEvent::Switched
            | DocumentEvent::ChangedByUndo
            | DocumentEvent::StepCancelled
            | DocumentEvent::Recovered => {
                // Fläche und Auswahl neu aus dem Abschnitt: nach `recovered` (neue Instanz nach
                // einem Ausfall) kennt das Plug-in nur das Dokument; `zeichnen` gibt dem Programm
                // auch die (leere) Auswahl zurück.
                // Ein offenes „Rechtecke verschieben“ hat das Programm verworfen (`step-cancelled`)
                // oder es gehört zu einem anderen Stand: der Befehl endet ohne Spur.
                if self.verschieben.take().is_some() {
                    canvas::set_cursor_hint("");
                }
                // Die Auswahl gehört zum Tab (oder nennt nach Rückgängig Verschwundenes).
                self.auswahl = Default::default();
                // Was gelöscht wurde, gehört zum Tab und zum Stand vor dem Rückgängig.
                self.geloescht = Default::default();
                self.alles_zeichnen();
            }
            DocumentEvent::Closed => {}
        }
    }

    fn section_upgrade(&mut self, old_schema: u32, bytes: Vec<u8>) -> Result<Vec<u8>, String> {
        // Schema 1 hat dieselben Bytes (nur ohne das Ebenen-Bit, das als „von Haus aus“ gilt).
        match old_schema {
            1 => Ok(bytes),
            n => Err(format!("unbekanntes Schema {n}")),
        }
    }

    fn tree(&mut self) -> Vec<TreeNode> {
        Vec::new()
    }

    fn on_tree(&mut self, _node: String, _e: TreeEvent) {}

    fn on_model(&mut self, _changed: Vec<u64>) {}

    fn on_canvas(&mut self, workspace: String, e: CanvasEvent) -> Result<(), String> {
        let Some(bereich) = bereich_von(&workspace) else {
            return Ok(());
        };
        let werkzeug = self.werkzeug.as_ref().is_some_and(|w| w.bereich == bereich);
        match e {
            CanvasEvent::PointerDown(p) if werkzeug && p.button == MouseButton::Left => {
                self.werkzeug_klick(bereich, [p.pos.0, p.pos.1])
            }
            CanvasEvent::PointerMove(p) if werkzeug => {
                self.werkzeug_vorschau(bereich, [p.pos.0, p.pos.1])
            }
            CanvasEvent::ToolEnded(_) => self.werkzeug_aufraeumen(bereich),
            CanvasEvent::SelectionChanged(ids) => {
                self.auswahl[bereich] = ids;
                Ok(())
            }
            CanvasEvent::DragFinished((ids, dx, dy)) => self.verschieben(bereich, &ids, dx, dy),
            // Im offenen „Rechtecke verschieben“: Eingabe übernimmt, Esc verwirft (Esc mitten im
            // Ziehen bricht nur das Ziehen ab und kommt nicht hier an).
            CanvasEvent::Key(k) if k.key == "Enter" && self.verschieben == Some(bereich) => {
                self.verschieben_beenden(bereich, true)
            }
            CanvasEvent::Escape if self.verschieben == Some(bereich) => {
                self.verschieben_beenden(bereich, false)
            }
            CanvasEvent::WorkspaceActivated => self.zeichnen(bereich, &laden()),
            _ => Ok(()),
        }
    }

    fn workspace_tree(&mut self, workspace: String) -> Vec<TreeNode> {
        let Some(bereich) = bereich_von(&workspace) else {
            return Vec::new();
        };
        let teile = laden();
        let sichtbar = self.sichtbar[bereich];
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
                    tooltip: Some(self.tooltip_text(t)),
                });
            }
        }
        knoten
    }

    fn on_workspace_tree(&mut self, workspace: String, node: String, e: TreeEvent) {
        let Some(bereich) = bereich_von(&workspace) else {
            return;
        };
        let r = match e {
            TreeEvent::SetVisible(an) => match EBENEN.iter().position(|id| *id == node) {
                Some(i) => {
                    self.sichtbar[bereich][i] = an;
                    canvas::set_layers(BEREICHE[bereich], &self.ebenen(bereich))
                }
                None => Ok(()),
            },
            TreeEvent::Select => match node.strip_prefix('e').and_then(|n| n.parse().ok()) {
                Some(id) => {
                    self.auswahl[bereich] = vec![id];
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
    fn context_menu(&mut self, workspace: String, _at: (f64, f64), ids: Vec<u64>) -> Vec<MenuItem> {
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

    fn tooltip(&mut self, workspace: String, id: u64) -> Option<String> {
        let bereich = bereich_von(&workspace)?;
        laden()
            .iter()
            .find(|t| t.bereich == bereich && t.id == id)
            .map(|t| self.tooltip_text(t))
    }

    fn on_settings(&mut self, changed: Vec<String>) {
        if changed.iter().any(|k| k == "gitter") {
            gitter_merken(gitter());
            for b in 0..BEREICHE.len() {
                gitter_anwenden(b);
            }
        }
    }

    fn on_environment(&mut self, e: Environment) {
        // Einheit und Sprache haben sich geändert: Beschriftungen (Ebenen) neu holen.
        self.zoll = e.unit == LengthUnit::Inch;
        self.dezimal_merken(&e.decimal);
        self.alles_zeichnen();
    }

    fn on_paste(&mut self, target: ClipTarget, text: String) -> Result<(), String> {
        match ziel_bereich(&target) {
            Some(bereich) => self.einfuegen(bereich, &text),
            None => Ok(()),
        }
    }

    fn on_copy(&mut self, target: ClipTarget) -> Result<(), String> {
        let Some(bereich) = ziel_bereich(&target) else {
            return Ok(());
        };
        let ids = self.ziele(bereich, None);
        if ids.is_empty() {
            return Ok(());
        }
        clipboard::write_text(&als_text(bereich, &ids))
    }

    fn on_cut(&mut self, target: ClipTarget) -> Result<(), String> {
        let Some(bereich) = ziel_bereich(&target) else {
            return Ok(());
        };
        let ids = self.ziele(bereich, None);
        if ids.is_empty() {
            return Ok(());
        }
        clipboard::write_text(&als_text(bereich, &ids))?;
        self.entfernen(bereich, &ids, Weg::Ausschneiden)
    }

    // Hintergrund-Aufgaben (0.5): `run-job` läuft in einer eigenen Instanz ohne `init` und ohne
    // Oberfläche; das Ergebnis kommt über `on-job` in die Hauptinstanz.
    fn run_job(&mut self, kind: String, input: Vec<u8>) -> Result<Vec<u8>, String> {
        match kind.as_str() {
            "raster" => raster_rechnen(&input),
            _ => Err(format!("unbekannter Job: {kind}")),
        }
    }

    fn on_job(&mut self, id: JobId, outcome: JobOutcome) {
        self.raster_fertig(id, outcome);
    }

    // Körper (seit 0.6): dieses Plug-in legt keine an.
    fn on_edit_body(&mut self, _body: u64, _params: Vec<u8>) -> Result<(), String> {
        Ok(())
    }
}

planora_plugin::export!(Flaeche);
