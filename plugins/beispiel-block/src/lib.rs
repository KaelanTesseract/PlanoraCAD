//! Beispiel-Plug-in (Vertrag 1.1): „Block mit Tasche“, ein zusammengesetzter Körper.
//!
//! Zeigt die Verbund-Anleitung der Schnittstelle 1.1 ([`planora_plugin::Compound`]):
//!
//! - Der Befehl „Block mit Tasche“ (Menü „Erstellen“) öffnet einen Dialog mit Breite, Tiefe, Höhe,
//!   Taschentiefe, Lochzahl und Rundung der Ecken und setzt den Körper mit `bodies::insert_compound`
//!   in einem Schritt ins Modell.
//! - Die Anleitung hat vier Schritte: `block` (Quader), `tasche` (Ausschnitt von oben, 4 mm Wand),
//!   `loch` (ein Loch durch den Boden der Tasche, als Reihe mit der Lochzahl als Kopien) und
//!   `rund` (Verrunden der vier senkrechten Außenkanten). Ohne Löcher oder ohne Rundung entfällt
//!   der Schritt.
//! - Doppelklick auf den Körper ruft `on-edit-body`: Das Plug-in liest seine Werte aus `params`,
//!   öffnet den Dialog damit und ersetzt die Anleitung mit `bodies::replace_compound`. Weil die
//!   Schritte stabile Schlüssel tragen, behalten Bezüge des Nutzers auf Flächen und Kanten des
//!   Körpers ihren Halt, auch wenn Maße oder Lochzahl sich ändern.
//!
//! Das Plug-in braucht nur das Recht `model-write`. Die Werte stehen in `params` (siehe
//! [`Werte::kodieren`]); einen eigenen Abschnitt im Dokument gibt es nicht.

use planora_plugin::types::{
    BodyProps, Command, CommandContext, Copies, Dialog, DialogEvent, EdgePick, ExtrudeDirection,
    FaceKind, FacePick, Field, FieldKind, FieldValue, GridCopies, HostInfo, Level, NumberField,
    Placement, Profile, Registration, RequestResult, Right, Segment, Shape, StepOp, Unit,
};
use planora_plugin::{Compound, Plugin, bodies, document, rights, tr, ui};

/// Kennung des Dialogs (Neu und Bearbeiten).
const DIALOG: &str = "block";

/// Erste Fassung des Byteformats von `params` (siehe [`Werte::kodieren`]).
const FORMAT: u8 = 1;
/// Dicke der Taschenwand (mm).
const WAND: f64 = 4.0;
/// Durchmesser der Löcher im Taschenboden (mm).
const LOCH_DURCHMESSER: f64 = 3.0;
/// Kleinster Abstand zwischen zwei Löchern (mm, Rand zu Rand).
const LOCH_ABSTAND: f64 = 1.0;
/// Größte Lochzahl.
const LOECHER_MAX: u32 = 20;
/// Grenzen für Breite und Tiefe (mm): Die Tasche (Breite − 2 · Wand) muss noch ein Loch fassen.
const MASS_MIN: f64 = 12.0;
const MASS_MAX: f64 = 500.0;
/// Kleinste Höhe (mm) und kleinster Boden unter der Tasche (mm).
const HOEHE_MIN: f64 = 2.0;
const BODEN_MIN: f64 = 1.0;

/// Die Werte eines Blocks, wie sie im Dialog stehen und in `params` gespeichert werden.
#[derive(Clone, Debug, PartialEq)]
struct Werte {
    /// mm
    breite: f64,
    /// mm
    tiefe: f64,
    /// mm
    hoehe: f64,
    /// Tiefe der Tasche von oben (mm).
    tasche: f64,
    /// Zahl der Löcher im Boden der Tasche (eine Reihe in Richtung der Breite).
    loecher: u32,
    /// Radius der senkrechten Außenkanten (mm), 0 = scharfkantig.
    rundung: f64,
}

impl Default for Werte {
    fn default() -> Self {
        Werte {
            breite: 42.0,
            tiefe: 42.0,
            hoehe: 20.0,
            tasche: 15.0,
            loecher: 3,
            rundung: 2.0,
        }
    }
}

impl Werte {
    /// Das Byteformat von `params`: `FORMAT` (1 Byte), Breite, Tiefe, Höhe, Taschentiefe, Rundung
    /// (je f64, little endian), Lochzahl (u32, little endian). Es gehört dem Plug-in; das Programm
    /// gibt die Bytes nur zurück.
    fn kodieren(&self) -> Vec<u8> {
        let mut b = vec![FORMAT];
        for x in [
            self.breite,
            self.tiefe,
            self.hoehe,
            self.tasche,
            self.rundung,
        ] {
            b.extend_from_slice(&x.to_le_bytes());
        }
        b.extend_from_slice(&self.loecher.to_le_bytes());
        b
    }

    /// Liest `params`; `None` bei fremden oder zu kurzen Bytes.
    fn lesen(bytes: &[u8]) -> Option<Werte> {
        let (&f, rest) = bytes.split_first()?;
        if f != FORMAT || rest.len() != 5 * 8 + 4 {
            return None;
        }
        let zahl = |i: usize| f64::from_le_bytes(rest[i * 8..i * 8 + 8].try_into().unwrap());
        Some(Werte {
            breite: zahl(0),
            tiefe: zahl(1),
            hoehe: zahl(2),
            tasche: zahl(3),
            rundung: zahl(4),
            loecher: u32::from_le_bytes(rest[40..44].try_into().unwrap()),
        })
    }

    /// Abstand der Löcher in der Reihe (mm, Mitte zu Mitte).
    fn lochabstand(&self) -> f64 {
        (self.breite - 2.0 * WAND) / f64::from(self.loecher + 1)
    }

    /// Der Text des ersten Fehlers oder `None`. NaN fällt überall durch (jeder Vergleich mit NaN
    /// ist falsch).
    fn pruefen(&self) -> Option<String> {
        let mass = |x: f64| (MASS_MIN..=MASS_MAX).contains(&x);
        if !(mass(self.breite) && mass(self.tiefe) && self.hoehe >= HOEHE_MIN) {
            return Some(tr!("fehler-masse", min = MASS_MIN, max = MASS_MAX));
        }
        if !(self.tasche > 0.0 && self.tasche <= self.hoehe - BODEN_MIN) {
            return Some(tr!("fehler-tasche"));
        }
        let abstand = LOCH_DURCHMESSER + LOCH_ABSTAND;
        if self.loecher > LOECHER_MAX || (self.loecher > 0 && self.lochabstand() < abstand) {
            return Some(tr!(
                "fehler-loecher",
                max = LOECHER_MAX,
                abstand = LOCH_ABSTAND
            ));
        }
        if !(0.0..=WAND).contains(&self.rundung) {
            return Some(tr!("fehler-rundung", max = WAND, wand = WAND));
        }
        None
    }
}

/// Die Ebene `z = hoehe` mit der Normalen nach oben.
fn ebene(z: f64) -> Placement {
    Placement {
        origin: (0.0, 0.0, z),
        x_dir: (1.0, 0.0, 0.0),
        normal: (0.0, 0.0, 1.0),
    }
}

/// Rechteck (x0, y0)–(x1, y1) als geschlossene Außenkontur.
fn rechteck(x0: f64, y0: f64, x1: f64, y1: f64) -> Profile {
    Profile {
        outer: vec![
            Segment::Line((x0, y0, x1, y0)),
            Segment::Line((x1, y0, x1, y1)),
            Segment::Line((x1, y1, x0, y1)),
            Segment::Line((x0, y1, x0, y0)),
        ],
        holes: Vec::new(),
        key: String::new(),
    }
}

/// Voller Kreis um (x, y) als Außenkontur.
fn kreis(x: f64, y: f64, radius: f64) -> Profile {
    Profile {
        outer: vec![Segment::Arc((x, y, radius, 0.0, 360.0, true))],
        holes: Vec::new(),
        key: String::new(),
    }
}

/// Die Seitenfläche `n` (ab 1) des Schritts `block`.
fn wand(n: u32) -> FacePick {
    FacePick {
        key: "block".into(),
        instance: None,
        face: FaceKind::Side(n),
    }
}

/// Die Anleitung des Blocks (siehe Modulbeschreibung). Die Schlüssel bleiben bei jedem Wert
/// gleich: So behalten Bezüge auf `block/Wand 1` und Ähnliches beim Ersetzen ihren Halt.
fn anleitung(w: &Werte) -> planora_plugin::types::CompoundRecipe {
    let mut c = Compound::new();
    c.shape(
        "block",
        StepOp::New,
        Shape::extrude(ebene(0.0), rechteck(0.0, 0.0, w.breite, w.tiefe), w.hoehe),
    )
    .shape(
        "tasche",
        StepOp::Cut,
        // Von der Oberseite nach unten: Richtung `Reverse` (gegen die Normale).
        Shape::extrude(
            ebene(w.hoehe),
            rechteck(WAND, WAND, w.breite - WAND, w.tiefe - WAND),
            w.tasche,
        )
        .direction(ExtrudeDirection::Reverse),
    );
    if w.loecher > 0 {
        // Das erste Loch; die Kopien folgen in Richtung der x-Achse der Ebene.
        let abstand = w.lochabstand();
        c.shape(
            "loch",
            StepOp::Cut,
            Shape::extrude(
                ebene(w.hoehe - w.tasche),
                kreis(WAND + abstand, w.tiefe / 2.0, LOCH_DURCHMESSER / 2.0),
                w.hoehe - w.tasche,
            )
            .direction(ExtrudeDirection::Reverse),
        )
        .copies(Copies::Grid(GridCopies {
            count_1: w.loecher,
            count_2: 1,
            step_1: abstand,
            step_2: 1.0,
        }));
    }
    if w.rundung > 0.0 {
        // Die vier senkrechten Außenkanten: je zwei benachbarte Wände des Blocks.
        let kanten: Vec<EdgePick> = (1..=4)
            .map(|n| EdgePick {
                a: wand(n),
                b: wand(n % 4 + 1),
            })
            .collect();
        c.fillet("rund", &kanten, w.rundung);
    }
    c.build()
}

fn eigenschaften(w: &Werte) -> BodyProps {
    BodyProps {
        name: tr!("block-name"),
        color: None,
        folder: None,
        note: Some(tr!(
            "block-bemerkung",
            b = w.breite,
            t = w.tiefe,
            h = w.hoehe,
            tasche = w.tasche
        )),
    }
}

fn zahl_feld(id: &str, label_key: &str, value: f64, unit: Unit) -> Field {
    Field {
        id: id.into(),
        label_key: label_key.into(),
        kind: FieldKind::Number(NumberField {
            value,
            unit,
            formula: String::new(),
        }),
    }
}

/// Der Dialog mit den Werten `w`; `bearbeiten`: Titel „… bearbeiten“.
fn dialog_oeffnen(w: &Werte, bearbeiten: bool) -> Result<(), String> {
    ui::open_dialog(&Dialog {
        id: DIALOG.into(),
        title_key: if bearbeiten {
            "block-bearbeiten-titel"
        } else {
            "block-titel"
        }
        .into(),
        fields: vec![
            zahl_feld("breite", "feld-breite", w.breite, Unit::Length),
            zahl_feld("tiefe", "feld-tiefe", w.tiefe, Unit::Length),
            zahl_feld("hoehe", "feld-hoehe", w.hoehe, Unit::Length),
            zahl_feld("tasche", "feld-tasche", w.tasche, Unit::Length),
            zahl_feld("loecher", "feld-loecher", f64::from(w.loecher), Unit::None),
            zahl_feld("rundung", "feld-rundung", w.rundung, Unit::Length),
        ],
    })
}

/// Die Werte aus „OK“ des Dialogs; was fehlt oder keine Zahl ist, bleibt wie in `alt`.
fn werte_aus(values: Vec<(String, FieldValue)>, alt: &Werte) -> Werte {
    let mut w = alt.clone();
    for (feld, wert) in values {
        let FieldValue::Number((x, _)) = wert else {
            continue;
        };
        match feld.as_str() {
            "breite" => w.breite = x,
            "tiefe" => w.tiefe = x,
            "hoehe" => w.hoehe = x,
            "tasche" => w.tasche = x,
            "rundung" => w.rundung = x,
            // Nur ganze Zahlen im Bereich; alles andere fällt in `pruefen` durch.
            "loecher" => {
                w.loecher = if x.fract() == 0.0 && (0.0..=f64::from(u32::MAX)).contains(&x) {
                    x as u32
                } else {
                    u32::MAX
                };
            }
            _ => {}
        }
    }
    w
}

/// Ein Befehl, ein Schritt: `begin`, die Änderung in `f`, `commit`. Bei einem Fehler `rollback`:
/// Es bleibt nichts zurück.
fn schritt(label_key: &str, f: impl FnOnce() -> Result<(), String>) -> Result<(), String> {
    let ergebnis = document::begin(label_key, &[])
        .and_then(|()| f())
        .and_then(|()| document::commit());
    if ergebnis.is_err() {
        document::rollback();
    }
    ergebnis
}

#[derive(Default)]
pub struct Block {
    /// Der Körper, dessen Bearbeiten-Dialog offen ist (`None` beim Einfügen).
    bearbeiten: Option<u64>,
    /// Die Anfrage nach `model-write` und die Werte, die danach ausgeführt werden.
    wartet: Option<(u64, Option<u64>, Werte)>,
}

impl Block {
    /// Fügt einen Block ein (`ziel = None`) oder ersetzt den Körper `ziel`: ein Schritt.
    fn ausfuehren(&mut self, ziel: Option<u64>, w: &Werte) -> Result<(), String> {
        if !rights::granted(Right::ModelWrite) {
            // Erst fragen; `on_result` führt nach der Antwort aus.
            let id = rights::request(Right::ModelWrite);
            self.wartet = Some((id, ziel, w.clone()));
            return Ok(());
        }
        match ziel {
            None => schritt("block-einfuegen", || {
                bodies::insert_compound(&anleitung(w), &eigenschaften(w), &w.kodieren()).map(|_| ())
            }),
            // Leerer Text: Das Programm nennt den Schritt „<Name> bearbeiten“.
            Some(id) => schritt("", || {
                bodies::replace_compound(id, &anleitung(w), &eigenschaften(w), &w.kodieren())
            }),
        }
    }

    /// „OK“ im Dialog: prüfen, dann ausführen. Bei ungültigen Werten geht der Dialog mit den
    /// Eingaben wieder auf und die Meldung nennt den Grund.
    fn ok(&mut self, values: Vec<(String, FieldValue)>) -> Result<(), String> {
        let alt = Werte::default();
        let w = werte_aus(values, &alt);
        if let Some(fehler) = w.pruefen() {
            ui::message(Level::Error, &fehler);
            return dialog_oeffnen(&w, self.bearbeiten.is_some());
        }
        let ziel = self.bearbeiten.take();
        self.ausfuehren(ziel, &w)
    }
}

impl Plugin for Block {
    fn init(&mut self, _info: HostInfo) -> Result<Registration, String> {
        Ok(Registration {
            commands: vec![Command {
                id: "block".into(),
                label_key: "block-befehl".into(),
                icon: None,
                shortcut: None,
                workspace: None,
                places: vec!["menu.create".into()],
            }],
            workspaces: Vec::new(),
            settings: None,
        })
    }

    fn run_command_in(&mut self, id: String, _ctx: CommandContext) -> Result<(), String> {
        match id.as_str() {
            "block" => {
                self.bearbeiten = None;
                dialog_oeffnen(&Werte::default(), false)
            }
            _ => Err(format!("unbekannter Befehl: {id}")),
        }
    }

    fn handle_dialog(&mut self, id: String, event: DialogEvent) -> Result<(), String> {
        match (id.as_str(), event) {
            (DIALOG, DialogEvent::Ok(values)) => self.ok(values),
            (DIALOG, DialogEvent::Cancel) => {
                // Abbrechen: nichts geändert.
                self.bearbeiten = None;
                Ok(())
            }
            _ => Ok(()),
        }
    }

    fn on_result(&mut self, id: u64, result: RequestResult) {
        let Some((_, ziel, w)) = self.wartet.take_if(|(r, _, _)| *r == id) else {
            return;
        };
        let ergebnis = if matches!(result, RequestResult::Granted) {
            self.ausfuehren(ziel, &w)
        } else {
            Err(tr!("recht-schreiben"))
        };
        if let Err(e) = ergebnis {
            ui::message(Level::Error, &e);
        }
    }

    fn on_edit_body(&mut self, body: u64, params: Vec<u8>) -> Result<(), String> {
        let Some(w) = Werte::lesen(&params) else {
            return Err(tr!("fehler-parameter"));
        };
        self.bearbeiten = Some(body);
        dialog_oeffnen(&w, true)
    }
}

planora_plugin::export!(Block);
