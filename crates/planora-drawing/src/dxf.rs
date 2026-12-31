//! DXF-Schreiber für das Blattmodell (ASCII-DXF, Version AC1015 = AutoCAD 2000/R2000).
//!
//! Blattkoordinaten sind Millimeter, y nach oben, Ursprung unten links; das ist auch der
//! Modellraum einer DXF-Zeichnung, es gibt keine Umrechnung.
//!
//! # Aufbau (nach der offenen DXF-Referenz für R2000)
//!
//! * Zeilenende `\r\n`, jedes Paar aus Gruppencode (rechtsbündig in Breite 3) und Wert; die Datei
//!   enthält nur ASCII (Zeichen darüber hinaus stehen als `\U+XXXX`, siehe Namen).
//! * Abschnitte in der Reihenfolge `HEADER`, `CLASSES` (zwei Klassen der Plotstil-Kette), `TABLES`, `BLOCKS`, `ENTITIES`,
//!   `OBJECTS` (Wurzelverzeichnis mit `ACAD_GROUP` und `ACAD_PLOTSTYLENAME`), Ende `0 / EOF`.
//! * `HEADER`: `$ACADVER = AC1015`, `$DWGCODEPAGE`, `$HANDSEED` (größer als alle Handles),
//!   `$INSBASE`, `$EXTMIN`/`$EXTMAX` (Blatt), `$LIMMIN`/`$LIMMAX`, `$LTSCALE = 1`,
//!   `$MEASUREMENT = 1` (metrisch), `$INSUNITS = 4` (Millimeter).
//! * `TABLES` in der Reihenfolge `VPORT, LTYPE, LAYER, STYLE, VIEW, UCS, APPID, DIMSTYLE,
//!   BLOCK_RECORD`. Jede Tabelle trägt Handle (5), Besitzer `330 0`, `100 AcDbSymbolTable` und den
//!   Zähler (70); jeder Eintrag Handle (5, bei `DIMSTYLE` 105), Besitzer (330 = Tabelle),
//!   `100 AcDbSymbolTableRecord` und die Untertypmarke (`AcDbViewportTableRecord`,
//!   `AcDbLinetypeTableRecord`, `AcDbLayerTableRecord`, `AcDbTextStyleTableRecord`,
//!   `AcDbRegAppTableRecord`, `AcDbDimStyleTableRecord`, `AcDbBlockTableRecord`).
//!   - `VPORT`: `*ACTIVE` (Ansicht zeigt das ganze Blatt).
//!   - `LTYPE`: `ByBlock`, `ByLayer`, `CONTINUOUS`, `HIDDEN` (Strich 3 mm, Lücke 1 mm: 73 = 2,
//!     40 = 4, 49 = 3 / −1, 72 = 65).
//!   - `LAYER`: `0`, `SICHTBAR` (Farbe 7, `CONTINUOUS`, Linienstärke 50 = 0,5 mm), `VERDECKT`
//!     (Farbe 7, `HIDDEN`, Linienstärke 25 = 0,25 mm). Objekte tragen weder eigene Farbe noch
//!     eigene Linienart (von der Ebene bestimmt).
//!   - `STYLE`: `STANDARD`; `VIEW`, `UCS`: leer; `APPID`: `ACAD`; `DIMSTYLE`: `Standard`.
//!   - `BLOCK_RECORD`: `*Model_Space`, `*Paper_Space` und ein Eintrag je Ansicht.
//! * `BLOCKS`: zuerst die Pflichtblöcke `*Model_Space` und `*Paper_Space` (letzterer mit `67 1`),
//!   dann je Ansicht ein Block. `BLOCK` und `ENDBLK` tragen Handle, Besitzer (der Blockeintrag),
//!   `100 AcDbEntity`, Ebene `0`, `100 AcDbBlockBegin` bzw. `AcDbBlockEnd`.
//! * `ENTITIES`: der Blattrahmen (`SheetModel.frame`, falls vorhanden; siehe unten), danach je
//!   Ansicht ein `INSERT` bei (0, 0, 0) (Ebene `0`). Jedes Objekt: Handle (5), Besitzer (330 = Blockeintrag
//!   des Blocks, in dem es steht; im Modellraum `*Model_Space`), `100 AcDbEntity`, Ebene (8),
//!   Untertypmarke (`AcDbLine`, `AcDbCircle`, `AcDbCircle` + `AcDbArc`, `AcDbEllipse`,
//!   `AcDbSpline`, `AcDbPolyline`, `AcDbBlockReference`).
//!
//! # Objekte
//!
//! * `Line` → `LINE`. `Arc` → `ARC` (Mittelpunkt, Radius, Winkel in **Grad** gegen den
//!   Uhrzeigersinn, Anfang und Ende je in `[0, 360)`; läuft der Bogen über 0° hinweg, ist
//!   Anfang größer als Ende: so schreibt DXF den Umlauf) oder bei vollem Umlauf `CIRCLE`.
//!   Ein negativer Radius entspricht dem um 180° gedrehten Bogen mit dem Betrag.
//! * `Ellipse` → `ELLIPSE`: Mittelpunkt, Hauptachsenendpunkt relativ zur Mitte (11/21/31),
//!   Normale `0, 0, 1` (210/220/230), Verhältnis Nebenachse/Hauptachse (40, höchstens 1),
//!   Anfangs- und Endparameter (41/42) in Radiant, in voller `f64`-Genauigkeit (ein auf neun Stellen
//!   gerundetes 2π liegt knapp darunter, und Fusion 360 lässt eine so geschriebene volle Ellipse aus). Der Parameter der DXF-Ellipse ist wie der von
//!   `Out2d` derselbe Parameter `t` in `c + major·cos t + minor·sin t` (nicht der Polarwinkel),
//!   gegen den Uhrzeigersinn, `minor = ratio · (−major.y, major.x)`. Es ist also keine
//!   Umrechnung nötig, nur das Hereinholen nach `[0, 2π]` (voller Umlauf `0 … 2π`); ein Verhältnis
//!   über 1 oder unter 0 (von Hand gebaut) wird in die zulässige Form umgerechnet.
//! * `Spline` → `SPLINE`: Flags 8 (eben), +4 bei rational (70), Grad (71), Zahl der Knoten (72),
//!   der Kontrollpunkte (73), der Anpassungspunkte 0 (74), Toleranzen (42/43), Knoten (40),
//!   Gewichte (41, nur rational), Kontrollpunkte (10/20/30).
//!
//! # Zahlen und Namen
//!
//! Zahlen mit höchstens neun Nachkommastellen, ohne Exponent und ohne nachgestellte Nullen,
//! `-0` wird `0`; nicht endliche Zahlen sind ein Fehler (`NonFinite`, es wird nichts
//! geschrieben). Blocknamen: die Zeichen `< > / \ " : ; ? * | =`, der Gravis und das Komma sowie
//! Steuerzeichen werden zu `_`, Zeichen außerhalb der Grundebene des Unicodes ebenfalls; die
//! übrigen Zeichen außerhalb von ASCII stehen als `\U+XXXX` in der Datei; höchstens 255 Zeichen; doppelte Namen (ohne Rücksicht auf
//! Groß-/Kleinschreibung, wie in DXF) bekommen ` 2`, ` 3`, …; leere Namen heißen `Ansicht`.
//!
//! # Maße und Mittellinien
//!
//! Die Markierungen einer Ansicht (`SheetView.marks`) stehen hinter ihren Linien im Block der
//! Ansicht. Ebenen und Linienart kommen **nur** hinzu, wenn Markierungen dieser Art vorkommen;
//! ein Blatt ohne Markierungen ergibt Byte für Byte die Datei von vorher (gleiche Zähler,
//! gleiche Handles). Neue Einträge hängen hinten an ihre Tabelle an und bekommen Handles in
//! Schreibreihenfolge wie alle anderen.
//!
//! * Ebenen (je Farbe, Linienart, Linienstärke, Verweis 390 auf den Plotstil-Platzhalter wie
//!   die alten Ebenen): `MASSE` (Maße; 7, `CONTINUOUS`, 25), `MITTEL` (Mittellinien; 7,
//!   `CENTER`, 25), `MASSE_FEHLT` (Maße und Nummernkreise mit verlorenem Bezug; 1 = rot,
//!   `CONTINUOUS`, 25), `POSITIONEN` (Kreis und Zahl der Nummernkreise; 7, `CONTINUOUS`, auf A3
//!   35) und `POSITIONEN_LINIE` (Hinweislinie und Punkt; 7, `CONTINUOUS`, auf A3 25). Die
//!   Stärken der beiden Positionsebenen sind wie beim Blattrahmen die mit dem Faktor des Blatts
//!   skalierten (nie unter 0,18 mm), gerundet nach [`dxf_lineweight`] (A4: 25 und 18). Die
//!   Zahl eines Nummernkreises passt [`balloon_text_dxf`] mit dem Breitenzuschlag
//!   [`DXF_TEXT_WIDTH_FACTOR`](crate::sheet_marks::DXF_TEXT_WIDTH_FACTOR) in den Kreis ein.
//! * Schnittansichten: `SCHRAFFUR` (7, `CONTINUOUS`, 25), `SCHNITTLINIE` (Kette, Schäfte, Pfeile,
//!   Buchstaben, Titel; 7, `CENTER`, 25) und `SCHNITTLINIE_DICK` (Endstücke; 7, `CONTINUOUS`, 50),
//!   jede nur, wenn sie vorkommt. `CENTER` wird auch angelegt, wenn nur die Schnittlinie sie
//!   braucht (genau einmal). Das `SOLID` der Schnittpfeile hat die Größe aus `arrow_size`.
//! * Linienart `CENTER` (mit `MITTEL` oder `SCHNITTLINIE`): Strich 12, Lücke 3, Strich 2, Lücke 3 mm
//!   (`72 65`, `73 4`, `40 20`, je Element `49` Länge und `74 0`).
//! * `Mark::Line` → `LINE`. `Mark::Arc` → `ARC` wie die Bögen der Linien (Grad, normalisiert,
//!   voller Umlauf als `CIRCLE`; Radius ≤ 0 wird ausgelassen).
//! * `Mark::Arrow` → `SOLID` (`100 AcDbTrace`): DXF füllt die Ecken in der Reihenfolge 1, 2, 4,
//!   3; das Dreieck hat deshalb Ecke 1 = Spitze, Ecken 2 und 3 am Fuß, Ecke 4 = Ecke 3. Dicke
//!   `39 0`.
//! * `Mark::Text` → `TEXT`: `100 AcDbText`, Einfügepunkt 10/20/30, Höhe 40, Text 1, Drehung 50
//!   in Grad (`[0, 360)`), Stil `7 STANDARD`, waagerechte Ausrichtung 72 (0 Anfang, 1 Mitte,
//!   2 Ende) mit Ausrichtepunkt 11/21/31 = Einfügepunkt, dann `100 AcDbText` und `73 0`
//!   (Grundlinie). Zeichen: `Ø` → `%%c`, `°` → `%%d`, `±` → `%%p`, `−` (U+2212) → `-`, `^` →
//!   `^ ` (sonst ein Steuerzeichen-Kürzel), `%` → `%%%` und `\` → `\U+005C` (eigene Texte
//!   bilden so keine Kürzel wie `%%c` oder `\U+…`; `\U+0025` hilft bei `%` nicht, weil
//!   CAD-Programme `\U+…` beim Laden, `%%…` erst beim Anzeigen auflösen), Steuerzeichen →
//!   Leerzeichen, übrige Zeichen außerhalb
//!   von ASCII → `\U+XXXX`, außerhalb der Grundebene → `?`. Höchstens 255 Zeichen in der Datei;
//!   ein längerer Text ist der Fehler `Unsupported("Der Maßtext ist zu lang.")`, und es wird
//!   nichts geschrieben. Nicht endliche Zahlen sind wie überall `NonFinite`.
//!
//! # Blattrahmen
//!
//! Die Markierungen des Blattrahmens stehen direkt im Modellraum vor den `INSERT`s, mit den
//! Ebenen nach Strichstärke: `BLATTRAHMEN` (7, `CONTINUOUS`, auf A3 70: Rahmen und Außenlinie des
//! Schriftfelds), `BLATT_MITTE` (auf A3 50: Zentriermarken, Projektionssymbol) und `BLATT` (auf A3
//! 25: übrige Linien und alle Texte). Auf anderen Formaten ist es die mit `SheetFrame.scale`
//! skalierte Stärke (nie unter 0,18 mm), gerundet auf die nächste Stärke, die DXF kennt
//! ([`dxf_lineweight`]; A4: 50/35/18). Die Ebenen werden nur angelegt, wenn es einen Rahmen
//! gibt, und jede nur, wenn eine Markierung der Strichstärke vorkommt (ein ganzer Rahmen
//! nutzt alle drei, eine Stückliste allein nur `BLATT`); ohne Rahmen enthält die Datei weder diese
//! Ebenen noch eine `LWPOLYLINE`. Zu lange Texte
//! (mehr als 255 Zeichen in der Datei) werden wie Maßtexte abgelehnt, nie still gekürzt; vorher
//! prüft [`dxf_text_fits`]. Die Texte des Rahmens für DXF passt
//! [`sheet_frame_dxf`](crate::sheet_marks::sheet_frame_dxf) mit einem Breitenzuschlag ein.
//!
//! Handtest in Fusion 360 (nach jeder Änderung am Aufbau): Datei mit Maßen, verlorenem Maß und
//! Mittellinien öffnen; prüfen, dass die Datei ohne Meldung geladen wird, die Ebenen `MASSE`,
//! `MITTEL`, `MASSE_FEHLT` erscheinen, Texte (auch `%%c`, `%%d`, `%%p`) richtig und an der
//! richtigen Stelle stehen, Pfeile gefüllte Dreiecke sind und die Mittellinien strichpunktiert.

use crate::Visibility;
use crate::annotate::{CENTER_PATTERN, Mark, MarkKind, SectionPen, TextAnchor, arrow_size};
use crate::balloon::{PositionPen, balloon_text_dxf};
use crate::error::DrawError;
use crate::out2d::Out2d;
use crate::sheet::SheetModel;
use crate::sheet_frame::{SheetPen, sheet_scale};
use planora_i18n::{english, tr, with_lang};
use planora_math::{DVec2, PI, TAU};
use std::collections::BTreeSet;
use std::io::Write;

/// Ebenenname für die Datei: ohne Leerraum an den Enden, unzulässige Zeichen und Leerzeichen als
/// `_`, Zeichen außerhalb von ASCII wie bei den Blocknamen kodiert.
pub(crate) fn layer_name(text: &str) -> String {
    let clean: String = text
        .trim()
        .chars()
        .map(|c| if illegal(c) || c == ' ' { '_' } else { c })
        .collect();
    encode(&clean)
}

/// Namen der Ebenen in der aktuellen Sprache (Deutsch: SICHTBAR, VERDECKT, MASSE, …), einmal je
/// Datei bestimmt: unzulässige Zeichen und Leerzeichen werden `_`, Zeichen außerhalb von ASCII
/// stehen wie bei den Blocknamen als `\U+XXXX`.
struct Layers {
    visible: String,
    hidden: String,
    dim: String,
    center: String,
    lost: String,
    frame: String,
    centre: String,
    sheet: String,
    position: String,
    position_line: String,
    hatch: String,
    section: String,
    section_heavy: String,
    note: String,
}

impl Layers {
    fn new() -> Layers {
        Layers::from_texts(Layers::texts(), with_lang(&english(), Layers::texts))
    }

    /// Baut die Ebenen aus den Namen der Sprache; ein leerer Name, „0“ oder ein doppelter Name
    /// (Groß-/Kleinschreibung egal) wäre in der Datei ungültig: dann gilt der englische Name
    /// dieser Ebene.
    fn from_texts(own: [String; 14], english: [String; 14]) -> Layers {
        let mut used: BTreeSet<String> = BTreeSet::from(["0".to_string()]);
        let mut out: Vec<String> = Vec::with_capacity(14);
        for (own, en) in own.into_iter().zip(english) {
            let own = layer_name(&own);
            let pick = if own.is_empty() || used.contains(&own.to_uppercase()) {
                layer_name(&en)
            } else {
                own
            };
            used.insert(pick.to_uppercase());
            out.push(pick);
        }
        let [
            visible,
            hidden,
            dim,
            center,
            lost,
            frame,
            centre,
            sheet,
            position,
            position_line,
            hatch,
            section,
            section_heavy,
            note,
        ]: [String; 14] = out.try_into().expect("14 Ebenen");
        Layers {
            visible,
            hidden,
            dim,
            center,
            lost,
            frame,
            centre,
            sheet,
            position,
            position_line,
            hatch,
            section,
            section_heavy,
            note,
        }
    }

    /// Die Namen in der aktuellen Sprache, Reihenfolge wie die Felder.
    fn texts() -> [String; 14] {
        [
            tr!("drawing-layer-visible"),
            tr!("drawing-layer-hidden"),
            tr!("drawing-layer-dims"),
            tr!("drawing-layer-center"),
            tr!("drawing-layer-lost"),
            tr!("drawing-layer-frame"),
            tr!("drawing-layer-sheet-centre"),
            tr!("drawing-layer-sheet"),
            tr!("drawing-layer-positions"),
            tr!("drawing-layer-position-line"),
            tr!("drawing-layer-hatch"),
            tr!("drawing-layer-section"),
            tr!("drawing-layer-section-heavy"),
            tr!("drawing-layer-texts"),
        ]
    }

    /// Ebene einer Markierungsart.
    fn of(&self, kind: MarkKind) -> &str {
        match kind {
            MarkKind::Dimension => &self.dim,
            MarkKind::Hatch => &self.hatch,
            MarkKind::Note => &self.note,
            MarkKind::SectionLine(SectionPen::Chain) => &self.section,
            MarkKind::SectionLine(SectionPen::End) => &self.section_heavy,
            MarkKind::CenterLine => &self.center,
            MarkKind::Lost => &self.lost,
            MarkKind::Sheet(SheetPen::Heavy) => &self.frame,
            MarkKind::Sheet(SheetPen::Medium) => &self.centre,
            MarkKind::Sheet(SheetPen::Thin) => &self.sheet,
            MarkKind::Position(PositionPen::Circle) => &self.position,
            MarkKind::Position(PositionPen::Leader) => &self.position_line,
        }
    }
}
/// Höchstlänge eines Maßtexts in der Datei (Zeichen, nach der Verschlüsselung).
const MAX_TEXT_LEN: usize = 255;
/// Nachkommastellen aller Zahlen der Datei.
const DECIMALS: usize = 9;
/// Höchstlänge eines Namens in der Datei (Zeichen, nach der Verschlüsselung).
const MAX_NAME_LEN: usize = 255;
/// Kleinstes Verhältnis einer Ellipse (DXF-Referenz: 0,000001).
const MIN_RATIO: f64 = 1e-6;

/// Schreibt das Blattmodell als DXF. Bei einem Fehler wird nichts geschrieben.
pub fn write_dxf(model: &SheetModel, out: &mut dyn Write) -> Result<(), DrawError> {
    let text = dxf_string(model)?;
    out.write_all(text.as_bytes())?;
    Ok(())
}

/// Das Blattmodell als DXF-Text.
pub fn dxf_string(model: &SheetModel) -> Result<String, DrawError> {
    let (w, h) = model.sheet.size_mm();
    if !(w.is_finite() && h.is_finite()) {
        return Err(DrawError::NonFinite);
    }
    // Blocknamen, eindeutig (ohne Rücksicht auf Groß-/Kleinschreibung).
    let mut used: BTreeSet<String> = ["*MODEL_SPACE".to_string(), "*PAPER_SPACE".to_string()]
        .into_iter()
        .collect();
    let names: Vec<String> = model
        .views
        .iter()
        .map(|v| unique_name(&mut used, &v.name))
        .collect();

    // Handles der Tabellen und Blockeinträge im Voraus; alles Weitere beim Schreiben.
    let mut hs = Handles(0);
    let Ids {
        t,
        br_model,
        br_paper,
        br_views,
        dict,
    } = Ids::alloc(&mut hs, names.len());

    let used = UsedKinds::of(model);
    let layers = Layers::new();
    let mut tables = Out::new();
    write_tables(
        &mut tables,
        &mut hs,
        &t,
        View {
            center: DVec2::new(0.5 * w, 0.5 * h),
            w,
            h,
        },
        &names,
        [br_model, br_paper],
        &br_views,
        &sheet_layer_specs(used, &layers),
        used.center || used.section,
    )?;

    let mut blocks = Out::new();
    write_blocks(
        &mut blocks,
        &mut hs,
        model,
        &names,
        [br_model, br_paper],
        &br_views,
        &layers,
    )?;

    let mut entities = Out::new();
    if let Some(frame) = &model.frame {
        for m in &frame.marks {
            write_mark(&mut entities, &mut hs, br_model, m, 1.0, &layers)?;
        }
    }
    for name in &names {
        entities.entity_head("INSERT", hs.next(), br_model, "0");
        entities.text(100, "AcDbBlockReference");
        entities.text(2, &encode(name));
        entities.point(10, DVec2::ZERO)?;
    }
    for m in &model.texts {
        write_mark(&mut entities, &mut hs, br_model, m, 1.0, &layers)?;
    }

    let head = header(4, true, DVec2::ZERO, DVec2::new(w, h), hs.0 + 1)?;
    Ok(assemble(&head, &tables, &blocks, &entities, &dict))
}

/// Handles der Wörterbücher der Objektliste.
pub(crate) struct Dicts {
    root: u64,
    group: u64,
    plot: u64,
    placeholder: u64,
}

/// Alle im Voraus vergebenen Handles einer Datei (Tabellen, Blockeinträge, Wörterbücher).
pub(crate) struct Ids {
    pub(crate) t: TableHandles,
    pub(crate) br_model: u64,
    pub(crate) br_paper: u64,
    pub(crate) br_views: Vec<u64>,
    pub(crate) dict: Dicts,
}

impl Ids {
    /// Vergibt in fester Reihenfolge; `views` Blockeinträge je Ansicht (ebenes Modell: keine).
    pub(crate) fn alloc(hs: &mut Handles, views: usize) -> Ids {
        let mut t = TableHandles {
            vport: hs.next(),
            ltype: hs.next(),
            layer: hs.next(),
            style: hs.next(),
            view: hs.next(),
            ucs: hs.next(),
            appid: hs.next(),
            dimstyle: hs.next(),
            block_record: hs.next(),
            plot_placeholder: 0,
        };
        let br_model = hs.next();
        let br_paper = hs.next();
        let br_views: Vec<u64> = (0..views).map(|_| hs.next()).collect();
        let (root, group) = (hs.next(), hs.next());
        let (plot, placeholder) = (hs.next(), hs.next());
        t.plot_placeholder = placeholder;
        Ids {
            t,
            br_model,
            br_paper,
            br_views,
            dict: Dicts {
                root,
                group,
                plot,
                placeholder,
            },
        }
    }
}

/// Setzt die Abschnitte zur Datei zusammen; CLASSES und OBJECTS sind für Blatt und ebenes Modell
/// gleich.
pub(crate) fn assemble(
    head: &str,
    tables: &Out,
    blocks: &Out,
    entities: &Out,
    dict: &Dicts,
) -> String {
    let Dicts {
        root: dict_root,
        group: dict_group,
        plot: dict_plot,
        placeholder,
    } = *dict;
    let mut s = String::new();
    s.push_str(head);
    s.push_str("  0\r\nSECTION\r\n  2\r\nCLASSES\r\n");
    for (name, cpp) in [
        ("ACDBDICTIONARYWDFLT", "AcDbDictionaryWithDefault"),
        ("ACDBPLACEHOLDER", "AcDbPlaceHolder"),
    ] {
        let mut o = Out::new();
        o.text(0, "CLASS");
        o.text(1, name);
        o.text(2, cpp);
        o.text(3, "ObjectDBX Classes");
        o.int(90, 0);
        o.int(280, 0);
        o.int(281, 0);
        s.push_str(&o.s);
    }
    s.push_str("  0\r\nENDSEC\r\n");
    s.push_str("  0\r\nSECTION\r\n  2\r\nTABLES\r\n");
    s.push_str(&tables.s);
    s.push_str("  0\r\nENDSEC\r\n");
    s.push_str("  0\r\nSECTION\r\n  2\r\nBLOCKS\r\n");
    s.push_str(&blocks.s);
    s.push_str("  0\r\nENDSEC\r\n");
    s.push_str("  0\r\nSECTION\r\n  2\r\nENTITIES\r\n");
    s.push_str(&entities.s);
    s.push_str("  0\r\nENDSEC\r\n");
    // OBJECTS: Wurzelverzeichnis mit dem Eintrag ACAD_GROUP (ohne Layouts).
    let mut objects = Out::new();
    objects.text(0, "DICTIONARY");
    objects.text(5, &hex(dict_root));
    objects.text(330, "0");
    objects.text(100, "AcDbDictionary");
    objects.int(281, 1);
    objects.text(3, "ACAD_GROUP");
    objects.text(350, &hex(dict_group));
    objects.text(3, "ACAD_PLOTSTYLENAME");
    objects.text(350, &hex(dict_plot));
    objects.text(0, "DICTIONARY");
    objects.text(5, &hex(dict_group));
    objects.text(330, &hex(dict_root));
    objects.text(100, "AcDbDictionary");
    objects.int(281, 1);
    // Plotstil-Kette: Verzeichnis mit Vorgabe „Normal“ -> Platzhalter; jede Ebene verweist mit 390.
    objects.text(0, "ACDBDICTIONARYWDFLT");
    objects.text(5, &hex(dict_plot));
    objects.text(330, &hex(dict_root));
    objects.text(100, "AcDbDictionary");
    objects.int(281, 1);
    objects.text(3, "Normal");
    objects.text(350, &hex(placeholder));
    objects.text(100, "AcDbDictionaryWithDefault");
    objects.text(340, &hex(placeholder));
    objects.text(0, "ACDBPLACEHOLDER");
    objects.text(5, &hex(placeholder));
    objects.text(330, &hex(dict_plot));
    s.push_str("  0\r\nSECTION\r\n  2\r\nOBJECTS\r\n");
    s.push_str(&objects.s);
    s.push_str("  0\r\nENDSEC\r\n");
    s.push_str("  0\r\nEOF\r\n");
    s
}

// ---------------------------------------------------------------------------------------------
// Ausgabe von Gruppen, Zahlen, Namen
// ---------------------------------------------------------------------------------------------

/// Fortlaufende Handles ab 1.
pub(crate) struct Handles(u64);

impl Handles {
    pub(crate) fn new() -> Handles {
        Handles(0)
    }

    /// Wert für `$HANDSEED`: größer als jedes vergebene Handle.
    pub(crate) fn seed(&self) -> u64 {
        self.0 + 1
    }

    pub(crate) fn next(&mut self) -> u64 {
        self.0 += 1;
        self.0
    }
}

pub(crate) fn hex(h: u64) -> String {
    format!("{h:X}")
}

/// Zahl mit höchstens neun Nachkommastellen, ohne Exponent und ohne nachgestellte Nullen;
/// `-0` wird `0`. Nicht endliche Zahlen sind ein Fehler.
fn num(x: f64) -> Result<String, DrawError> {
    if !x.is_finite() {
        return Err(DrawError::NonFinite);
    }
    let t = format!("{x:.prec$}", prec = DECIMALS);
    let t = t.trim_end_matches('0').trim_end_matches('.');
    Ok(if t == "-0" || t.is_empty() {
        "0".to_string()
    } else {
        t.to_string()
    })
}

/// Winkel in `[0, 2π)`.
fn wrap(a: f64) -> f64 {
    let r = a.rem_euclid(TAU);
    if r >= TAU { 0.0 } else { r }
}

/// Winkel in Grad aus einem Winkel im Bogenmaß; nach dem Runden nie 360.
fn degrees(rad: f64) -> Result<String, DrawError> {
    let t = num(wrap(rad).to_degrees())?;
    Ok(if t.parse::<f64>().is_ok_and(|v| v >= 360.0) {
        "0".to_string()
    } else {
        t
    })
}

/// Zahl in kürzester Schreibweise, die denselben `f64` ergibt (volle Genauigkeit, nie mit
/// Exponent); `-0` wird `0`. Für die Parameter der Ellipse: ein auf neun Stellen gerundetes 2π
/// liegt knapp unter 2π, und Fusion 360 zeichnet eine so geschriebene volle Ellipse nicht.
fn exact(x: f64) -> Result<String, DrawError> {
    if !x.is_finite() {
        return Err(DrawError::NonFinite);
    }
    let t = format!("{x}");
    Ok(if t == "-0" { "0".to_string() } else { t })
}

/// Öffnung (Radiant), ab der ein Bogen als voller Kreis gilt: nicht weniger als ein Milliardstel
/// Grad unter einem Umlauf (feiner löst die Datei mit neun Nachkommastellen in Grad nicht auf).
const FULL_ARC_SPAN: f64 = TAU - 1e-9 * (PI / 180.0);
/// Öffnung (Radiant), ab der eine Ellipse als voll gilt (Fehler höchstens 1e-9 · Halbachse).
const FULL_ELLIPSE_SPAN: f64 = TAU - 1e-9;

/// Ein Zeichen, das in einem Blocknamen nicht vorkommen darf.
fn illegal(c: char) -> bool {
    matches!(
        c,
        '<' | '>' | '/' | '\\' | '"' | ':' | ';' | '?' | '*' | '|' | '=' | '`' | ','
    ) || c.is_control()
        || (c as u32) > 0xFFFF
        || c == '\u{FFFE}'
        || c == '\u{FFFF}'
}

/// Länge eines Namens in der Datei (ASCII: 1, sonst `\U+XXXX` = 7).
fn encoded_len(c: char) -> usize {
    if c.is_ascii() { 1 } else { 7 }
}

/// Namen in der Schreibweise der Datei: ASCII, alles andere als `\U+XXXX`.
pub(crate) fn encode(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        if c.is_ascii() {
            o.push(c);
        } else {
            o.push_str(&format!("\\U+{:04X}", c as u32));
        }
    }
    o
}

/// `base` so gekürzt, dass `base + suffix` in der Datei höchstens `MAX_NAME_LEN` lang ist.
fn fit_name(base: &str, suffix: &str) -> String {
    let room = MAX_NAME_LEN.saturating_sub(suffix.len());
    let mut o = String::new();
    let mut len = 0;
    for c in base.chars() {
        let l = encoded_len(c);
        if len + l > room {
            break;
        }
        o.push(c);
        len += l;
    }
    o.push_str(suffix);
    o
}

/// Eindeutiger, zulässiger Blockname: Zeichen ersetzen, kürzen, bei Wiederholung ` 2`, ` 3`, …
/// anhängen; leer wird zu „Ansicht“. Der Vergleich ignoriert Groß-/Kleinschreibung.
pub(crate) fn unique_name(used: &mut BTreeSet<String>, raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .map(|c| if illegal(c) { '_' } else { c })
        .collect();
    let cleaned = cleaned.trim();
    let fallback;
    let base = if cleaned.is_empty() {
        fallback = tr!("drawing-view-header");
        fallback.as_str()
    } else {
        cleaned
    };
    let mut n = 1;
    loop {
        let suffix = if n == 1 {
            String::new()
        } else {
            format!(" {n}")
        };
        let name = fit_name(base, &suffix);
        if used.insert(name.to_uppercase()) {
            return name;
        }
        n += 1;
    }
}

pub(crate) struct Out {
    pub(crate) s: String,
}

impl Out {
    pub(crate) fn new() -> Out {
        Out { s: String::new() }
    }

    pub(crate) fn text(&mut self, code: i32, v: &str) {
        self.s.push_str(&format!("{code:>3}\r\n{v}\r\n"));
    }

    pub(crate) fn int(&mut self, code: i32, v: i64) {
        self.text(code, &v.to_string());
    }

    pub(crate) fn num(&mut self, code: i32, v: f64) -> Result<(), DrawError> {
        let t = num(v)?;
        self.text(code, &t);
        Ok(())
    }

    /// Punkt in der Ebene als Gruppen `base`, `base + 10`, `base + 20` (z = 0).
    pub(crate) fn point(&mut self, base: i32, p: DVec2) -> Result<(), DrawError> {
        self.num(base, p.x)?;
        self.num(base + 10, p.y)?;
        self.num(base + 20, 0.0)
    }

    /// Normale `0, 0, 1`.
    pub(crate) fn normal(&mut self) {
        self.text(210, "0");
        self.text(220, "0");
        self.text(230, "1");
    }

    /// Anfang eines Objekts: Art, Handle, Besitzer, `AcDbEntity`, Ebene.
    pub(crate) fn entity_head(&mut self, kind: &str, handle: u64, owner: u64, layer: &str) {
        self.text(0, kind);
        self.text(5, &hex(handle));
        self.text(330, &hex(owner));
        self.text(100, "AcDbEntity");
        self.text(8, layer);
    }

    /// Anfang einer Tabelle.
    pub(crate) fn table_head(&mut self, name: &str, handle: u64, count: usize) {
        self.text(0, "TABLE");
        self.text(2, name);
        self.text(5, &hex(handle));
        self.text(330, "0");
        self.text(100, "AcDbSymbolTable");
        self.int(70, count as i64);
        if name == "DIMSTYLE" {
            self.text(100, "AcDbDimStyleTable");
            self.int(71, count as i64);
        }
    }

    /// Anfang eines Tabelleneintrags.
    pub(crate) fn record_head(&mut self, kind: &str, handle: u64, table: u64, marker: &str) {
        self.text(0, kind);
        self.text(if kind == "DIMSTYLE" { 105 } else { 5 }, &hex(handle));
        self.text(330, &hex(table));
        self.text(100, "AcDbSymbolTableRecord");
        self.text(100, marker);
    }

    pub(crate) fn end_table(&mut self) {
        self.text(0, "ENDTAB");
    }
}

// ---------------------------------------------------------------------------------------------
// Kopf und Tabellen
// ---------------------------------------------------------------------------------------------

/// Kopf: Einheit (`$INSUNITS`, `$MEASUREMENT`) und Ausdehnung (`$EXTMIN`/`$EXTMAX`, zugleich die
/// Zeichengrenzen `$LIMMIN`/`$LIMMAX`).
pub(crate) fn header(
    insunits: i64,
    metric: bool,
    min: DVec2,
    max: DVec2,
    handseed: u64,
) -> Result<String, DrawError> {
    let mut o = Out::new();
    o.text(0, "SECTION");
    o.text(2, "HEADER");
    o.text(9, "$ACADVER");
    o.text(1, "AC1015");
    o.text(9, "$DWGCODEPAGE");
    o.text(3, "ANSI_1252");
    o.text(9, "$HANDSEED");
    o.text(5, &hex(handseed));
    o.text(9, "$INSBASE");
    o.point(10, DVec2::ZERO)?;
    o.text(9, "$EXTMIN");
    o.point(10, min)?;
    o.text(9, "$EXTMAX");
    o.point(10, max)?;
    o.text(9, "$LIMMIN");
    o.num(10, min.x)?;
    o.num(20, min.y)?;
    o.text(9, "$LIMMAX");
    o.num(10, max.x)?;
    o.num(20, max.y)?;
    o.text(9, "$LTSCALE");
    o.num(40, 1.0)?;
    o.text(9, "$MEASUREMENT");
    o.int(70, i64::from(metric));
    o.text(9, "$INSUNITS");
    o.int(70, insunits);
    o.text(0, "ENDSEC");
    Ok(o.s)
}

/// Welche Arten von Markierungen auf dem Blatt vorkommen (bestimmt Ebenen und Linienart).
#[derive(Clone, Copy, Debug, Default)]
struct UsedKinds {
    dim: bool,
    center: bool,
    lost: bool,
    /// Blattzubehör je Linienart (Ebenen `BLATTRAHMEN`, `BLATT_MITTE`, `BLATT`); ein ganzer
    /// Blattrahmen nutzt alle drei, eine Stückliste allein nur `BLATT`.
    sheet_heavy: bool,
    sheet_medium: bool,
    sheet_thin: bool,
    /// Faktor des Blattzubehörs (bestimmt die Linienstärken der drei Blattebenen).
    sheet_scale: f64,
    /// Nummernkreise: Kreis und Zahl (`POSITIONEN`), Hinweislinie und Punkt
    /// (`POSITIONEN_LINIE`).
    position: bool,
    position_line: bool,
    /// Schraffur, Strichpunkt-Schnittlinie (mit Pfeilen, Buchstaben, Titel), dicke Endstücke.
    hatch: bool,
    section: bool,
    section_heavy: bool,
    /// Freie Texte (Ebene `TEXTE`).
    note: bool,
    /// Faktor des Blatts (bestimmt die Linienstärken der Ebenen der Nummernkreise).
    paper_scale: f64,
}

impl UsedKinds {
    /// Merkt die Blattebene einer Markierung der Art `kind` (andere Arten: nichts).
    fn use_sheet_pen(&mut self, kind: MarkKind) {
        match kind {
            MarkKind::Sheet(SheetPen::Heavy) => self.sheet_heavy = true,
            MarkKind::Sheet(SheetPen::Medium) => self.sheet_medium = true,
            MarkKind::Sheet(SheetPen::Thin) => self.sheet_thin = true,
            _ => {}
        }
    }

    fn of(model: &SheetModel) -> UsedKinds {
        let mut u = UsedKinds {
            sheet_scale: model.frame.as_ref().map_or(1.0, |f| f.scale),
            paper_scale: sheet_scale(model.sheet),
            note: !model.texts.is_empty(),
            ..UsedKinds::default()
        };
        for m in model.frame.iter().flat_map(|f| &f.marks) {
            u.use_sheet_pen(mark_kind(m));
        }
        for m in model.views.iter().flat_map(|v| &v.marks) {
            match mark_kind(m) {
                MarkKind::Dimension => u.dim = true,
                MarkKind::Hatch => u.hatch = true,
                MarkKind::Note => u.note = true,
                MarkKind::SectionLine(SectionPen::Chain) => u.section = true,
                MarkKind::SectionLine(SectionPen::End) => u.section_heavy = true,
                MarkKind::CenterLine => u.center = true,
                MarkKind::Lost => u.lost = true,
                k @ MarkKind::Sheet(_) => u.use_sheet_pen(k),
                MarkKind::Position(PositionPen::Circle) => u.position = true,
                MarkKind::Position(PositionPen::Leader) => u.position_line = true,
            }
        }
        u
    }
}

/// Die Linienstärken, die DXF kennt (Gruppe 370, Hundertstel Millimeter).
const DXF_LINEWEIGHTS: [i64; 24] = [
    0, 5, 9, 13, 15, 18, 20, 25, 30, 35, 40, 50, 53, 60, 70, 80, 90, 100, 106, 120, 140, 158, 200,
    211,
];

/// Nächste DXF-Linienstärke zu `mm` (bei Gleichstand die dünnere).
pub fn dxf_lineweight(mm: f64) -> i64 {
    let want = mm * 100.0;
    DXF_LINEWEIGHTS
        .iter()
        .copied()
        .min_by(|a, b| {
            ((*a as f64) - want)
                .abs()
                .total_cmp(&((*b as f64) - want).abs())
        })
        .unwrap_or(25)
}

/// Linienstärke einer Blattebene beim Faktor des Blattrahmens.
fn sheet_weight(pen: SheetPen, used: UsedKinds) -> i64 {
    dxf_lineweight(pen.width_at(used.sheet_scale))
}

fn mark_kind(m: &Mark) -> MarkKind {
    match m {
        Mark::Line { kind, .. }
        | Mark::Arrow { kind, .. }
        | Mark::Arc { kind, .. }
        | Mark::Text { kind, .. } => *kind,
    }
}

pub(crate) struct TableHandles {
    vport: u64,
    ltype: u64,
    layer: u64,
    style: u64,
    view: u64,
    ucs: u64,
    appid: u64,
    dimstyle: u64,
    block_record: u64,
    /// Platzhalter des Plotstils `Normal`, auf den jede Ebene mit 390 verweist.
    plot_placeholder: u64,
}

/// Ausschnitt der Zeichnung für die aktive Ansicht (`VPORT`): Mitte und Größe.
pub(crate) struct View {
    pub(crate) center: DVec2,
    pub(crate) w: f64,
    pub(crate) h: f64,
}

/// Eine Ebene der Tabelle `LAYER`.
pub(crate) struct LayerSpec {
    pub(crate) name: String,
    pub(crate) ltype: &'static str,
    pub(crate) color: i64,
    /// Linienstärke (Gruppe 370, Hundertstel Millimeter; -3 = Vorgabe).
    pub(crate) weight: i64,
}

/// Die Ebenen des Blatts: 0, SICHTBAR, VERDECKT und dahinter die der Markierungen, die vorkommen.
fn sheet_layer_specs(used: UsedKinds, l: &Layers) -> Vec<LayerSpec> {
    let mut layers = vec![
        ("0", "CONTINUOUS", 7, -3),
        (l.visible.as_str(), "CONTINUOUS", 7, 50),
        (l.hidden.as_str(), "HIDDEN", 7, 25),
    ];
    for (on, layer) in [
        (used.dim, (l.dim.as_str(), "CONTINUOUS", 7, 25)),
        (used.center, (l.center.as_str(), "CENTER", 7, 25)),
        (used.lost, (l.lost.as_str(), "CONTINUOUS", 1, 25)),
        (
            used.sheet_heavy,
            (
                l.frame.as_str(),
                "CONTINUOUS",
                7,
                sheet_weight(SheetPen::Heavy, used),
            ),
        ),
        (
            used.sheet_medium,
            (
                l.centre.as_str(),
                "CONTINUOUS",
                7,
                sheet_weight(SheetPen::Medium, used),
            ),
        ),
        (
            used.sheet_thin,
            (
                l.sheet.as_str(),
                "CONTINUOUS",
                7,
                sheet_weight(SheetPen::Thin, used),
            ),
        ),
        (
            used.position,
            (
                l.position.as_str(),
                "CONTINUOUS",
                7,
                dxf_lineweight(PositionPen::Circle.width_at(used.paper_scale)),
            ),
        ),
        (
            used.position_line,
            (
                l.position_line.as_str(),
                "CONTINUOUS",
                7,
                dxf_lineweight(PositionPen::Leader.width_at(used.paper_scale)),
            ),
        ),
        (used.hatch, (l.hatch.as_str(), "CONTINUOUS", 7, 25)),
        (used.section, (l.section.as_str(), "CENTER", 7, 25)),
        (
            used.section_heavy,
            (l.section_heavy.as_str(), "CONTINUOUS", 7, 50),
        ),
        (used.note, (l.note.as_str(), "CONTINUOUS", 7, 25)),
    ] {
        if on {
            layers.push(layer);
        }
    }
    layers
        .into_iter()
        .map(|(name, ltype, color, weight)| LayerSpec {
            name: name.to_string(),
            ltype,
            color,
            weight,
        })
        .collect()
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn write_tables(
    o: &mut Out,
    hs: &mut Handles,
    t: &TableHandles,
    view: View,
    names: &[String],
    [br_model, br_paper]: [u64; 2],
    br_views: &[u64],
    layers: &[LayerSpec],
    center_ltype: bool,
) -> Result<(), DrawError> {
    let (w, h) = (view.w, view.h);
    // VPORT: eine aktive Ansicht, die das ganze Blatt zeigt.
    o.table_head("VPORT", t.vport, 1);
    o.record_head("VPORT", hs.next(), t.vport, "AcDbViewportTableRecord");
    o.text(2, "*ACTIVE");
    o.int(70, 0);
    o.num(10, 0.0)?;
    o.num(20, 0.0)?;
    o.num(11, 1.0)?;
    o.num(21, 1.0)?;
    o.num(12, view.center.x)?;
    o.num(22, view.center.y)?;
    o.num(13, 0.0)?;
    o.num(23, 0.0)?;
    o.num(14, 1.0)?;
    o.num(24, 1.0)?;
    o.num(15, 1.0)?;
    o.num(25, 1.0)?;
    o.num(16, 0.0)?;
    o.num(26, 0.0)?;
    o.num(36, 1.0)?;
    o.num(17, 0.0)?;
    o.num(27, 0.0)?;
    o.num(37, 0.0)?;
    o.num(40, 1.1 * h)?;
    o.num(41, w / h)?;
    o.num(42, 50.0)?;
    o.num(43, 0.0)?;
    o.num(44, 0.0)?;
    o.num(50, 0.0)?;
    o.num(51, 0.0)?;
    for (code, v) in [
        (71, 0),
        (72, 100),
        (73, 1),
        (74, 3),
        (75, 0),
        (76, 0),
        (77, 0),
        (78, 0),
    ] {
        o.int(code, v);
    }
    o.end_table();

    // LTYPE: ByBlock, ByLayer, CONTINUOUS, HIDDEN (Strich 3 mm, Lücke 1 mm), CENTER nur mit
    // Mittellinien.
    o.table_head("LTYPE", t.ltype, 4 + usize::from(center_ltype));
    for (name, desc) in [
        ("ByBlock", ""),
        ("ByLayer", ""),
        ("CONTINUOUS", "Solid line"),
    ] {
        o.record_head("LTYPE", hs.next(), t.ltype, "AcDbLinetypeTableRecord");
        o.text(2, name);
        o.int(70, 0);
        o.text(3, desc);
        o.int(72, 65);
        o.int(73, 0);
        o.num(40, 0.0)?;
    }
    o.record_head("LTYPE", hs.next(), t.ltype, "AcDbLinetypeTableRecord");
    o.text(2, "HIDDEN");
    o.int(70, 0);
    o.text(3, "Hidden __ __ __ __ __ __ __ __");
    o.int(72, 65);
    o.int(73, 2);
    o.num(40, 4.0)?;
    o.num(49, 3.0)?;
    o.int(74, 0);
    o.num(49, -1.0)?;
    o.int(74, 0);
    if center_ltype {
        // Strichpunkt: Strich, Lücke, kurzer Strich, Lücke (Lücken negativ).
        o.record_head("LTYPE", hs.next(), t.ltype, "AcDbLinetypeTableRecord");
        o.text(2, "CENTER");
        o.int(70, 0);
        o.text(3, "Center ____ _ ____ _ ____ _ ____");
        o.int(72, 65);
        o.int(73, CENTER_PATTERN.len() as i64);
        o.num(40, CENTER_PATTERN.iter().sum())?;
        for (i, len) in CENTER_PATTERN.iter().enumerate() {
            o.num(49, if i % 2 == 0 { *len } else { -*len })?;
            o.int(74, 0);
        }
    }
    o.end_table();

    o.table_head("LAYER", t.layer, layers.len());
    for s in layers {
        o.record_head("LAYER", hs.next(), t.layer, "AcDbLayerTableRecord");
        o.text(2, &s.name);
        o.int(70, 0);
        o.int(62, s.color);
        o.text(6, s.ltype);
        o.int(370, s.weight);
        o.text(390, &hex(t.plot_placeholder));
    }
    o.end_table();

    // STYLE: STANDARD.
    o.table_head("STYLE", t.style, 1);
    let style_handle = hs.next();
    o.record_head("STYLE", style_handle, t.style, "AcDbTextStyleTableRecord");
    o.text(2, "STANDARD");
    o.int(70, 0);
    o.num(40, 0.0)?;
    o.num(41, 1.0)?;
    o.num(50, 0.0)?;
    o.int(71, 0);
    o.num(42, 2.5)?;
    o.text(3, "txt");
    o.text(4, "");
    o.end_table();

    // VIEW, UCS: leer.
    o.table_head("VIEW", t.view, 0);
    o.end_table();
    o.table_head("UCS", t.ucs, 0);
    o.end_table();

    // APPID: ACAD.
    o.table_head("APPID", t.appid, 1);
    o.record_head("APPID", hs.next(), t.appid, "AcDbRegAppTableRecord");
    o.text(2, "ACAD");
    o.int(70, 0);
    o.end_table();

    // DIMSTYLE: Standard (Handle in Gruppe 105).
    o.table_head("DIMSTYLE", t.dimstyle, 1);
    o.record_head("DIMSTYLE", hs.next(), t.dimstyle, "AcDbDimStyleTableRecord");
    o.text(2, "Standard");
    o.int(70, 0);
    for (code, v) in [
        (40, 1.0),
        (41, 2.5),
        (42, 0.625),
        (43, 3.75),
        (44, 1.25),
        (140, 2.5),
        (141, 2.5),
        (147, 0.625),
    ] {
        o.num(code, v)?;
    }
    o.text(340, &hex(style_handle));
    o.end_table();

    // BLOCK_RECORD: die zwei Räume und ein Eintrag je Ansicht.
    o.table_head("BLOCK_RECORD", t.block_record, 2 + names.len());
    let all = [("*Model_Space", br_model), ("*Paper_Space", br_paper)]
        .into_iter()
        .map(|(n, h)| (n.to_string(), h))
        .chain(
            names
                .iter()
                .map(|n| encode(n))
                .zip(br_views.iter().copied()),
        );
    for (name, handle) in all {
        o.record_head(
            "BLOCK_RECORD",
            handle,
            t.block_record,
            "AcDbBlockTableRecord",
        );
        o.text(2, &name);
        o.int(70, 0);
        o.int(280, 1);
        o.int(281, 0);
    }
    o.end_table();
    Ok(())
}

// ---------------------------------------------------------------------------------------------
// Blöcke und Objekte
// ---------------------------------------------------------------------------------------------

/// Die leeren Blöcke der zwei Räume (Modell- und Papierraum).
pub(crate) fn write_space_blocks(
    o: &mut Out,
    hs: &mut Handles,
    [br_model, br_paper]: [u64; 2],
) -> Result<(), DrawError> {
    block_begin(o, hs.next(), br_model, "*Model_Space", false)?;
    block_end(o, hs.next(), br_model, false);
    block_begin(o, hs.next(), br_paper, "*Paper_Space", true)?;
    block_end(o, hs.next(), br_paper, true);
    Ok(())
}

fn write_blocks(
    o: &mut Out,
    hs: &mut Handles,
    model: &SheetModel,
    names: &[String],
    [br_model, br_paper]: [u64; 2],
    br_views: &[u64],
    l: &Layers,
) -> Result<(), DrawError> {
    write_space_blocks(o, hs, [br_model, br_paper])?;
    for ((view, name), &br) in model.views.iter().zip(names).zip(br_views) {
        block_begin(o, hs.next(), br, &encode(name), false)?;
        for line in &view.lines {
            let layer = match line.vis {
                Visibility::Visible => l.visible.as_str(),
                Visibility::Hidden => l.hidden.as_str(),
            };
            write_curve(o, hs, br, layer, &line.curve)?;
        }
        let paper = sheet_scale(model.sheet);
        for m in &view.marks {
            write_mark(o, hs, br, &balloon_text_dxf(m, paper), paper, l)?;
        }
        block_end(o, hs.next(), br, false);
    }
    Ok(())
}

fn block_begin(
    o: &mut Out,
    handle: u64,
    record: u64,
    name: &str,
    paper: bool,
) -> Result<(), DrawError> {
    o.text(0, "BLOCK");
    o.text(5, &hex(handle));
    o.text(330, &hex(record));
    o.text(100, "AcDbEntity");
    if paper {
        o.int(67, 1);
    }
    o.text(8, "0");
    o.text(100, "AcDbBlockBegin");
    o.text(2, name);
    o.int(70, 0);
    o.point(10, DVec2::ZERO)?;
    o.text(3, name);
    o.text(1, "");
    Ok(())
}

fn block_end(o: &mut Out, handle: u64, record: u64, paper: bool) {
    o.text(0, "ENDBLK");
    o.text(5, &hex(handle));
    o.text(330, &hex(record));
    o.text(100, "AcDbEntity");
    if paper {
        o.int(67, 1);
    }
    o.text(8, "0");
    o.text(100, "AcDbBlockEnd");
}

pub(crate) fn write_curve(
    o: &mut Out,
    hs: &mut Handles,
    owner: u64,
    layer: &str,
    curve: &Out2d,
) -> Result<(), DrawError> {
    if !curve.is_finite() {
        return Err(DrawError::NonFinite);
    }
    match curve {
        Out2d::Line { a, b } => {
            o.entity_head("LINE", hs.next(), owner, layer);
            o.text(100, "AcDbLine");
            o.point(10, *a)?;
            o.point(11, *b)
        }
        Out2d::Arc { c, r, .. } => {
            let Some((s0, span)) = curve.normalized_range() else {
                return Err(DrawError::NonFinite);
            };
            if span <= 0.0 || *r == 0.0 {
                return Ok(());
            }
            // Ein negativer Radius liegt auf der Gegenseite des Mittelpunkts.
            let (radius, shift) = if *r < 0.0 { (-*r, PI) } else { (*r, 0.0) };
            let a0 = wrap(s0 + shift);
            let (start, end) = (degrees(a0)?, degrees(a0 + span)?);
            // Fast voller Bogen, dessen Winkel nach dem Runden zusammenfallen: voller Kreis.
            if span >= FULL_ARC_SPAN || (start == end && span > PI) {
                o.entity_head("CIRCLE", hs.next(), owner, layer);
                o.text(100, "AcDbCircle");
                o.point(10, *c)?;
                return o.num(40, radius);
            }
            if start == end {
                // Öffnung unter der Auflösung der Datei: nichts zu zeichnen.
                return Ok(());
            }
            o.entity_head("ARC", hs.next(), owner, layer);
            o.text(100, "AcDbCircle");
            o.point(10, *c)?;
            o.num(40, radius)?;
            o.text(100, "AcDbArc");
            o.text(50, &start);
            o.text(51, &end);
            Ok(())
        }
        Out2d::Ellipse {
            c,
            major,
            ratio,
            start,
            end,
        } => {
            let (mut major, mut ratio, mut start, mut end) = (*major, *ratio, *start, *end);
            // Negatives Verhältnis kehrt die Umlaufrichtung um: P(s) mit −ratio = P(−s) mit ratio.
            if ratio < 0.0 {
                ratio = -ratio;
                (start, end) = (-end, -start);
            }
            // Verhältnis über 1: Achsen vertauschen (neue Hauptachse = alte Nebenachse,
            // Parameter um π/2 versetzt).
            if ratio > 1.0 {
                major = DVec2::new(-major.y, major.x) * ratio;
                ratio = 1.0 / ratio;
                start -= 0.5 * PI;
                end -= 0.5 * PI;
            }
            if !(major.is_finite() && ratio.is_finite() && start.is_finite() && end.is_finite()) {
                return Err(DrawError::NonFinite);
            }
            if major.length() == 0.0 {
                return Ok(());
            }
            let ratio = ratio.max(MIN_RATIO);
            let tmp = Out2d::Ellipse {
                c: *c,
                major,
                ratio,
                start,
                end,
            };
            let Some((s0, span)) = tmp.normalized_range() else {
                return Err(DrawError::NonFinite);
            };
            if span <= 0.0 {
                return Ok(());
            }
            // Parameter in voller Genauigkeit; das Ende liegt in (0, 2π] (ein Ende bei 2π bleibt
            // 2π, nicht 0); eine volle Ellipse läuft von 0 bis genau 2π.
            let mut e = s0 + span;
            if e > TAU {
                e -= TAU;
            }
            let (p0, p1) = if span >= FULL_ELLIPSE_SPAN {
                ("0".to_string(), exact(TAU)?)
            } else {
                (exact(s0)?, exact(e)?)
            };
            if p0 == p1 && span <= PI {
                // Öffnung null (kleiner als die Genauigkeit von f64).
                return Ok(());
            }
            o.entity_head("ELLIPSE", hs.next(), owner, layer);
            o.text(100, "AcDbEllipse");
            o.point(10, *c)?;
            o.point(11, major)?;
            o.normal();
            o.num(40, ratio)?;
            o.text(41, &p0);
            o.text(42, &p1);
            Ok(())
        }
        Out2d::Spline {
            degree,
            knots,
            ctrl,
            weights,
        } => {
            let rational = weights.iter().any(|&w| w != 1.0);
            o.entity_head("SPLINE", hs.next(), owner, layer);
            o.text(100, "AcDbSpline");
            o.normal();
            o.int(70, if rational { 12 } else { 8 });
            o.int(71, *degree as i64);
            o.int(72, knots.len() as i64);
            o.int(73, ctrl.len() as i64);
            o.int(74, 0);
            o.num(42, 1e-7)?;
            o.num(43, 1e-7)?;
            for &k in knots {
                o.num(40, k)?;
            }
            if rational {
                for &w in weights {
                    o.num(41, w)?;
                }
            }
            for &p in ctrl {
                o.point(10, p)?;
            }
            Ok(())
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Markierungen (Maße, Mittellinien)
// ---------------------------------------------------------------------------------------------

/// Eine Markierung als Objekt im Block `owner` (siehe Modulkommentar).
fn write_mark(
    o: &mut Out,
    hs: &mut Handles,
    owner: u64,
    m: &Mark,
    paper: f64,
    layers: &Layers,
) -> Result<(), DrawError> {
    let layer = layers.of(mark_kind(m));
    match m {
        Mark::Line { a, b, .. } => write_curve(o, hs, owner, layer, &Out2d::Line { a: *a, b: *b }),
        Mark::Arc {
            center,
            r,
            start,
            end,
            ..
        } => {
            let arc = Out2d::Arc {
                c: *center,
                r: *r,
                start: *start,
                end: *end,
            };
            if !arc.is_finite() {
                return Err(DrawError::NonFinite);
            }
            if *r <= 0.0 {
                return Ok(());
            }
            write_curve(o, hs, owner, layer, &arc)
        }
        Mark::Arrow { tip, dir, kind } => {
            if !(tip.is_finite() && dir.is_finite()) {
                return Err(DrawError::NonFinite);
            }
            let (len, half) = arrow_size(*kind, paper);
            let base = *tip + *dir * len;
            let perp = DVec2::new(-dir.y, dir.x) * half;
            let (p, q) = (base + perp, base - perp);
            // DXF füllt 1, 2, 4, 3: Dreieck mit gleicher dritter und vierter Ecke.
            o.entity_head("SOLID", hs.next(), owner, layer);
            o.text(100, "AcDbTrace");
            o.point(10, *tip)?;
            o.point(11, p)?;
            o.point(12, q)?;
            o.point(13, q)?;
            o.num(39, 0.0)
        }
        Mark::Text {
            pos,
            height,
            angle,
            anchor,
            text,
            ..
        } => {
            if !(pos.is_finite() && height.is_finite() && angle.is_finite()) {
                return Err(DrawError::NonFinite);
            }
            let encoded = encode_text(text);
            if encoded.len() > MAX_TEXT_LEN {
                return Err(DrawError::Unsupported(tr!("drawing-err-dim-text-long")));
            }
            let align = match anchor {
                TextAnchor::Start => 0,
                TextAnchor::Middle => 1,
                TextAnchor::End => 2,
            };
            o.entity_head("TEXT", hs.next(), owner, layer);
            o.text(100, "AcDbText");
            o.point(10, *pos)?;
            o.num(40, *height)?;
            o.text(1, &encoded);
            o.text(50, &degrees(*angle)?);
            o.text(7, "STANDARD");
            o.int(72, align);
            o.point(11, *pos)?;
            o.text(100, "AcDbText");
            o.int(73, 0);
            Ok(())
        }
    }
}

/// Passt der Text eines Maßes in ein `TEXT` der Datei (höchstens 255 Zeichen in der
/// Schreibweise der Datei)? Sonst scheitert das Schreiben mit
/// `Unsupported("Der Maßtext ist zu lang.")`; so lässt es sich vorher prüfen.
pub fn dxf_text_fits(text: &str) -> bool {
    encode_text(text).len() <= MAX_TEXT_LEN
}

/// Inhalt eines `TEXT` in der Schreibweise der Datei (nur ASCII, siehe Modulkommentar).
fn encode_text(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\u{d8}' => o.push_str("%%c"),
            '\u{b0}' => o.push_str("%%d"),
            '\u{b1}' => o.push_str("%%p"),
            '\u{2212}' => o.push('-'),
            '^' => o.push_str("^ "),
            // Eigene Texte dürfen keine Kürzel bilden. `%` steht als `%%%` (das Kürzel für ein
            // einzelnes Prozentzeichen): CAD-Programme lösen `\U+…` schon beim Laden auf, `%%…`
            // erst beim Anzeigen; ein `\U+0025` würde also vor einem `%%c` wieder zu `%` und mit
            // ihm ein Kürzel bilden. `\` steht als `\U+005C` (sonst wie in `\U+…`).
            '%' => o.push_str("%%%"),
            '\\' => o.push_str("\\U+005C"),
            c if c.is_control() => o.push(' '),
            c if c.is_ascii() => o.push(c),
            c if (c as u32) <= 0xFFFF => o.push_str(&format!("\\U+{:04X}", c as u32)),
            _ => o.push('?'),
        }
    }
    o
}

/// Kann das Zeichen in einem Text der DXF-Datei stehen: in der Grundebene des Unicodes und kein
/// Steuerzeichen? (Andere Zeichen werden in der Datei durch `?` bzw. ein Leerzeichen ersetzt.)
pub fn dxf_char_ok(c: char) -> bool {
    (c as u32) <= 0xFFFF && !c.is_control()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(list: [&str; 14]) -> [String; 14] {
        list.map(String::from)
    }

    const EN: [&str; 14] = [
        "VISIBLE",
        "HIDDEN",
        "DIMENSIONS",
        "CENTERLINES",
        "DIMENSIONS_LOST",
        "SHEET_FRAME",
        "SHEET_CENTER",
        "SHEET",
        "BALLOONS",
        "BALLOON_LINES",
        "HATCHING",
        "SECTION_LINE",
        "SECTION_LINE_HEAVY",
        "TEXTS",
    ];

    #[test]
    fn unusable_layer_names_fall_back_to_english() {
        let mut own = names(EN).map(|n| format!("x {n}"));
        own[0] = "  ".into();
        own[1] = "0".into();
        own[3] = own[2].to_lowercase();
        own[4] = "a:b".into();
        let l = Layers::from_texts(own, names(EN));
        assert_eq!(l.visible, "VISIBLE");
        assert_eq!(l.hidden, "HIDDEN");
        assert_eq!(l.dim, "x_DIMENSIONS");
        assert_eq!(l.center, "CENTERLINES");
        assert_eq!(l.lost, "a_b");
        assert_eq!(l.frame, "x_SHEET_FRAME");
    }
}
