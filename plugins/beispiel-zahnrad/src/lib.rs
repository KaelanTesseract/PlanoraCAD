//! Beispiel-Plug-in (Vertrag 0.6): Körper im 3D-Modell, wie ein Zahnrad-Add-in in Fusion.
//!
//! - „Zahnrad“ (Menü „Erstellen“): ein Dialog mit Zähnen, Modul, Dicke, Bohrung und einem
//!   optionalen Skizzenprofil. „OK“ setzt ein Stirnrad (Eingriffswinkel 20°) als Extrusion ins
//!   Modell, die Bohrung ist ein Loch der Kontur. Ein Befehl ist ein Rückgängig-Schritt
//!   („Zahnrad einfügen“); beim ersten Mal fragt das Plug-in nach dem Recht `model-write`.
//! - Doppelklick auf das Zahnrad (oder „Bearbeiten“): `on-edit-body` bekommt die gespeicherten
//!   Werte (`params`), der Dialog zeigt sie, „OK“ ersetzt den Körper in einem Schritt
//!   („Zahnrad bearbeiten“, den Namen setzt das Programm), „Abbrechen“ lässt alles, wie es war.
//! - Lage: ohne Profil die XY-Ebene, Mitte im Ursprung. Mit Profil die Ebene seiner Skizze, Mitte
//!   = Mitte der Hülle des Profils. Das Plug-in merkt sich das Profil über seine stabile Kennung
//!   (`key`) und findet es bei jedem Bearbeiten mit `model.profile` wieder; ist es weg, meldet die
//!   Statuszeile eine Warnung und das Zahnrad liegt auf der XY-Ebene.
//! - „Abstand prüfen“ (Menü „Prüfen“): zwei Körper wählen; die Statuszeile nennt Abstand und
//!   Überschneidung (`model.distance`, `model.interference`), beide Körper bleiben hervorgehoben,
//!   bis der Dialog schließt.
//!
//! Bezüge des Nutzers (eine Skizze auf dem Deckel, eine Bohrung in einer Wand) überleben das
//! Ersetzen nur, wenn die Kontur gleich aufgebaut ist (Festlegung 3): Darum beginnt die Kontur
//! immer am ersten Zahn (rechte Flanke, Fuß) und läuft mit fester Punktzahl je Zahn gegen den
//! Uhrzeigersinn. Dicke, Modul, Bohrung und Lage ändern die Rollen der Flächen nicht; nur eine
//! andere Zahl der Zähne ändert die Zahl der Wände (ob es den radialen Fußpunkt gibt, hängt nur
//! von der Zahl der Zähne ab, siehe [`FUSS_STUFE_MIN`]).

use planora_plugin::types::{
    BodyProps, BodyRecipe, CanvasEvent, ClipTarget, Command, CommandContext, Dialog, DialogEvent,
    DocumentEvent, Environment, ExtrudeDirection, ExtrudeRecipe, Field, FieldKind, FieldValue,
    HostInfo, JobId, JobOutcome, LengthUnit, Level, MenuItem, NumberField, PickKind, Picked,
    Placement, Profile, Registration, RequestResult, Right, Segment, Status, StatusLevel,
    TreeEvent, TreeNode, Unit,
};
use planora_plugin::{Plugin, bodies, document, i18n, model, rights, tr, ui};
use std::f64::consts::PI;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

/// Kennung des Zahnrad-Dialogs (Neu und Bearbeiten).
const DIALOG_ZAHNRAD: &str = "zahnrad";
/// Kennung des Dialogs „Abstand prüfen“.
const DIALOG_ABSTAND: &str = "abstand";

/// Erste Fassung des eigenen Byteformats von `params` (siehe [`Werte::kodieren`]).
const FORMAT: u8 = 1;
/// Grenzen der Dialogwerte.
const ZAEHNE_MIN: u32 = 6;
const ZAEHNE_MAX: u32 = 200;
/// Eingriffswinkel des Bezugsprofils (Grad).
const EINGRIFF_GRAD: f64 = 20.0;
/// Punkte je Flanke der Evolvente (fest, damit die Kontur immer gleich aufgebaut ist).
const FLANKE_PUNKTE: usize = 6;
/// Kleinste radiale Stufe vom Fußkreis zum Grundkreis (in Modul), für die es einen eigenen
/// Fußpunkt gibt. Die Stufe ist m·(1,25 − z/2·(1 − cos 20°)), ihr Verhältnis zum Modul hängt nur
/// von der Zahl der Zähne ab: Mit dieser Grenze bekommen Räder bis 38 Zähne den Fußpunkt, ab 39
/// nicht mehr. So entsteht nie ein winziges Segment (bei 41 Zähnen wäre die Stufe 0,014 m), und
/// Modul, Dicke oder Bohrung ändern die Punktzahl nie.
const FUSS_STUFE_MIN: f64 = 0.1;

/// Die Werte eines Zahnrads, wie sie im Dialog stehen und in `params` gespeichert werden.
#[derive(Clone, Debug, PartialEq)]
struct Werte {
    zaehne: u32,
    /// mm
    modul: f64,
    /// mm
    dicke: f64,
    /// Durchmesser in mm, 0 = keine Bohrung.
    bohrung: f64,
    /// Gemerktes Skizzenprofil: Skizze und stabile Kennung (`key`).
    profil: Option<(u64, String)>,
}

impl Default for Werte {
    fn default() -> Self {
        Werte {
            zaehne: 20,
            modul: 2.0,
            dicke: 10.0,
            bohrung: 8.0,
            profil: None,
        }
    }
}

impl Werte {
    /// Byteformat (Little Endian): Fassung (1 Byte, [`FORMAT`]), Zähne (u32), Modul, Dicke,
    /// Bohrung (je f64), dann 0 ohne Profil oder 1, Skizze (u64), Länge der Kennung (u32) und die
    /// Kennung (UTF-8).
    fn kodieren(&self) -> Vec<u8> {
        let mut b = vec![FORMAT];
        b.extend(self.zaehne.to_le_bytes());
        for x in [self.modul, self.dicke, self.bohrung] {
            b.extend(x.to_le_bytes());
        }
        match &self.profil {
            None => b.push(0),
            Some((skizze, key)) => {
                b.push(1);
                b.extend(skizze.to_le_bytes());
                b.extend((key.len() as u32).to_le_bytes());
                b.extend(key.as_bytes());
            }
        }
        b
    }

    /// Umkehrung von [`Werte::kodieren`]; `None` bei fremder Fassung oder kaputten Bytes.
    fn lesen(b: &[u8]) -> Option<Werte> {
        let mut r = Leser(b);
        if r.bytes(1)?[0] != FORMAT {
            return None;
        }
        let zaehne = u32::from_le_bytes(r.bytes(4)?.try_into().ok()?);
        let mut zahl = || Some(f64::from_le_bytes(r.bytes(8)?.try_into().ok()?));
        let (modul, dicke, bohrung) = (zahl()?, zahl()?, zahl()?);
        let profil = match r.bytes(1)?[0] {
            0 => None,
            1 => {
                let skizze = u64::from_le_bytes(r.bytes(8)?.try_into().ok()?);
                let n = u32::from_le_bytes(r.bytes(4)?.try_into().ok()?) as usize;
                let key = String::from_utf8(r.bytes(n)?.to_vec()).ok()?;
                Some((skizze, key))
            }
            _ => return None,
        };
        if !r.0.is_empty() {
            return None;
        }
        Some(Werte {
            zaehne,
            modul,
            dicke,
            bohrung,
            profil,
        })
    }

    /// Prüft die Werte; der Fehler ist der Schlüssel der Meldung.
    fn pruefen(&self) -> Result<(), &'static str> {
        if !(ZAEHNE_MIN..=ZAEHNE_MAX).contains(&self.zaehne) {
            return Err("fehler-zaehne");
        }
        if !(self.modul.is_finite() && self.modul > 0.0) {
            return Err("fehler-modul");
        }
        if !(self.dicke.is_finite() && self.dicke > 0.0) {
            return Err("fehler-dicke");
        }
        let fuss = Masse::von(self).fuss;
        if !(self.bohrung.is_finite() && self.bohrung >= 0.0)
            || self.bohrung / 2.0 > fuss - self.modul
        {
            return Err("fehler-bohrung");
        }
        Ok(())
    }
}

/// Liest der Reihe nach aus einem Byte-Stück.
struct Leser<'a>(&'a [u8]);

impl<'a> Leser<'a> {
    fn bytes(&mut self, n: usize) -> Option<&'a [u8]> {
        if self.0.len() < n {
            return None;
        }
        let (a, b) = self.0.split_at(n);
        self.0 = b;
        Some(a)
    }
}

/// Die Kreise des Stirnrads (mm).
struct Masse {
    /// Grundkreis der Evolvente
    grund: f64,
    /// Kopfkreis
    kopf: f64,
    /// Fußkreis
    fuss: f64,
}

impl Masse {
    fn von(w: &Werte) -> Masse {
        let teil = w.modul * f64::from(w.zaehne) / 2.0;
        Masse {
            grund: teil * EINGRIFF_GRAD.to_radians().cos(),
            kopf: teil + w.modul,
            fuss: teil - 1.25 * w.modul,
        }
    }
}

/// Evolventenfunktion inv(α) = tan α − α.
fn inv(a: f64) -> f64 {
    a.tan() - a
}

fn polar(r: f64, winkel: f64) -> (f64, f64) {
    (r * winkel.cos(), r * winkel.sin())
}

/// Die Außenkontur als geschlossene Polylinie um den Ursprung, gegen den Uhrzeigersinn.
///
/// Je Zahn `k` (Mitte bei 2πk/z): Fußpunkt der rechten Flanke (nur wenn der Fußkreis deutlich
/// innerhalb des Grundkreises liegt, [`FUSS_STUFE_MIN`]; radial darunter), die rechte Flanke nach außen, die linke nach innen,
/// ihr Fußpunkt und die Mitte der Lücke auf dem Fußkreis. Der erste Punkt gehört immer zum
/// ersten Zahn, die Punktzahl je Zahn ist fest (Festlegung 3).
fn kontur(w: &Werte) -> Vec<(f64, f64)> {
    let m = Masse::von(w);
    let z = f64::from(w.zaehne);
    let alpha = EINGRIFF_GRAD.to_radians();
    // Halber Zahnwinkel am Grundkreis: halbe Zahndicke am Teilkreis plus inv(α).
    let beta = PI / (2.0 * z) + inv(alpha);
    let unter_grund = (m.grund - m.fuss) / w.modul > FUSS_STUFE_MIN;
    let start = m.grund.max(m.fuss);
    // Halber Zahnwinkel auf dem Radius r (r ≥ Grundkreis).
    let psi = |r: f64| beta - inv((m.grund / r).clamp(-1.0, 1.0).acos());
    let radien: Vec<f64> = (0..FLANKE_PUNKTE)
        .map(|i| start + (m.kopf - start) * i as f64 / (FLANKE_PUNKTE - 1) as f64)
        .collect();
    let mut punkte = Vec::new();
    for k in 0..w.zaehne {
        let mitte = 2.0 * PI * f64::from(k) / z;
        if unter_grund {
            punkte.push(polar(m.fuss, mitte - beta));
        }
        for &r in &radien {
            punkte.push(polar(r, mitte - psi(r)));
        }
        for &r in radien.iter().rev() {
            punkte.push(polar(r, mitte + psi(r)));
        }
        if unter_grund {
            punkte.push(polar(m.fuss, mitte + beta));
        }
        punkte.push(polar(m.fuss, mitte + PI / z));
    }
    punkte.push(punkte[0]);
    punkte
}

/// Die xy-Ebene im Ursprung.
fn xy_ebene() -> Placement {
    Placement {
        origin: (0.0, 0.0, 0.0),
        x_dir: (1.0, 0.0, 0.0),
        normal: (0.0, 0.0, 1.0),
    }
}

/// Hülle (min, max) der Außenkontur eines Profils in Skizzenkoordinaten.
fn huelle(p: &Profile) -> Option<((f64, f64), (f64, f64))> {
    let mut pts = Vec::new();
    for s in &p.outer {
        match s {
            Segment::Line((x1, y1, x2, y2)) => pts.extend([(*x1, *y1), (*x2, *y2)]),
            Segment::Arc((cx, cy, r, a0, a1, ccw)) => {
                // Bogen abtasten: genau genug für die Mitte einer Hülle.
                let mut sweep = if *ccw { a1 - a0 } else { a0 - a1 }.rem_euclid(360.0);
                if sweep < 1e-9 {
                    sweep = 360.0;
                }
                let dir = if *ccw { 1.0 } else { -1.0 };
                for i in 0..=64 {
                    let a = (a0 + dir * sweep * f64::from(i) / 64.0).to_radians();
                    pts.push((cx + r * a.cos(), cy + r * a.sin()));
                }
            }
            Segment::Polyline(v) => pts.extend(v.iter().copied()),
        }
    }
    let first = *pts.first()?;
    Some(
        pts.iter()
            .fold((first, first), |((x0, y0), (x1, y1)), &(x, y)| {
                ((x0.min(x), y0.min(y)), (x1.max(x), y1.max(y)))
            }),
    )
}

fn kreuz(a: (f64, f64, f64), b: (f64, f64, f64)) -> (f64, f64, f64) {
    (
        a.1 * b.2 - a.2 * b.1,
        a.2 * b.0 - a.0 * b.2,
        a.0 * b.1 - a.1 * b.0,
    )
}

/// Die Lage des Zahnrads: Ebene der Skizze des gemerkten Profils, Ursprung in der Mitte seiner
/// Hülle. Ohne Profil die XY-Ebene; ist das Profil weg (oder die Skizze), eine Warnung in der
/// Statuszeile und ebenfalls die XY-Ebene.
fn lage(w: &Werte) -> Placement {
    let Some((skizze, key)) = &w.profil else {
        return xy_ebene();
    };
    let gefunden = model::profile(*skizze, key).ok().flatten().and_then(|p| {
        let ebene = model::sketches()
            .ok()?
            .into_iter()
            .find(|s| s.id == *skizze)?
            .plane;
        let ((x0, y0), (x1, y1)) = huelle(&p)?;
        Some((ebene, (x0 + x1) / 2.0, (y0 + y1) / 2.0))
    });
    let Some((e, cx, cy)) = gefunden else {
        status(StatusLevel::Warning, "status-profil-weg", Vec::new());
        return xy_ebene();
    };
    let y = kreuz(e.normal, e.x_dir);
    let o = e.origin;
    Placement {
        origin: (
            o.0 + cx * e.x_dir.0 + cy * y.0,
            o.1 + cx * e.x_dir.1 + cy * y.1,
            o.2 + cx * e.x_dir.2 + cy * y.2,
        ),
        x_dir: e.x_dir,
        normal: e.normal,
    }
}

/// Die Bauanleitung: Außenkontur als Evolventen-Polylinie, die Bohrung als Loch (voller Kreis).
fn rezept(w: &Werte) -> BodyRecipe {
    let holes = if w.bohrung > 0.0 {
        vec![vec![Segment::Arc((
            0.0,
            0.0,
            w.bohrung / 2.0,
            0.0,
            360.0,
            true,
        ))]]
    } else {
        Vec::new()
    };
    BodyRecipe::Extrude(ExtrudeRecipe {
        plane: lage(w),
        profile: Profile {
            outer: vec![Segment::Polyline(kontur(w))],
            holes,
            key: String::new(),
        },
        depth: w.dicke,
        direction: ExtrudeDirection::OneSide,
    })
}

fn eigenschaften(w: &Werte) -> BodyProps {
    BodyProps {
        name: tr!("zahnrad-name"),
        color: None,
        folder: Some(tr!("zahnrad-ordner")),
        note: Some(i18n::text(
            "zahnrad-bemerkung",
            &[
                ("z".to_string(), w.zaehne.to_string()),
                ("m".to_string(), zahl_text(w.modul)),
            ],
        )),
    }
}

// ---------------------------------------------------------------- Zustand

/// Der Körper, dessen Dialog gerade offen ist (`on-edit-body`), mit seinen gespeicherten Werten;
/// `None` beim Dialog für ein neues Zahnrad.
static BEARBEITEN: Mutex<Option<(u64, Werte)>> = Mutex::new(None);
/// Werte, die auf die Antwort zum Recht `model-write` warten (mit dem Körper beim Bearbeiten),
/// und die Kennung dieser Anfrage.
static WARTET_SCHREIBEN: Mutex<Option<(u64, Option<u64>, Werte)>> = Mutex::new(None);
/// Offene Rechte-Anfrage `model-read`: Kennung und der Dialog, der danach aufgeht.
static WARTET_LESEN: Mutex<Option<(u64, &'static str)>> = Mutex::new(None);
/// Die beiden gewählten Körper im Dialog „Abstand prüfen“.
static AUSWAHL: Mutex<(Option<u64>, Option<u64>)> = Mutex::new((None, None));
/// Einheit und Dezimalzeichen des Programms.
static ZOLL: AtomicBool = AtomicBool::new(false);
static DEZIMAL: Mutex<String> = Mutex::new(String::new());

fn sperre<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Eine Zahl auf zwei Stellen gerundet, mit dem Dezimalzeichen des Programms.
fn zahl_text(x: f64) -> String {
    let mut v = (x * 100.0).round() / 100.0;
    if v == 0.0 {
        v = 0.0; // keine „-0“
    }
    let t = format!("{v}");
    match sperre(&DEZIMAL).as_str() {
        "" => t,
        d => t.replace('.', d),
    }
}

// ---------------------------------------------------------------- Zahnrad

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

/// Der Zahnrad-Dialog mit den Werten `w`; `bearbeiten`: Titel „Zahnrad bearbeiten“ und, bei
/// gemerktem Profil, ein Hinweis darauf.
fn zahnrad_dialog(w: &Werte, bearbeiten: bool) -> Result<(), String> {
    let mut fields = vec![
        zahl_feld("zaehne", "feld-zaehne", f64::from(w.zaehne), Unit::None),
        zahl_feld("modul", "feld-modul", w.modul, Unit::Length),
        zahl_feld("dicke", "feld-dicke", w.dicke, Unit::Length),
        zahl_feld("bohrung", "feld-bohrung", w.bohrung, Unit::Length),
        Field {
            id: "profil".into(),
            label_key: "feld-profil".into(),
            kind: FieldKind::Pick(PickKind::Profile),
        },
    ];
    if bearbeiten && w.profil.is_some() {
        fields.push(Field {
            id: "profil-hinweis".into(),
            label_key: "hinweis-profil-gemerkt".into(),
            kind: FieldKind::Label,
        });
    }
    ui::open_dialog(&Dialog {
        id: DIALOG_ZAHNRAD.into(),
        title_key: if bearbeiten {
            "zahnrad-bearbeiten-titel"
        } else {
            "zahnrad-titel"
        }
        .into(),
        fields,
    })
}

/// Die Werte aus „OK“ des Zahnrad-Dialogs. Ein neu gewähltes Profil ersetzt `alt.profil`, ohne
/// Wahl bleibt es (der Dialog kann ein gemerktes Profil nicht vorbelegen).
fn werte_aus(values: Vec<(String, FieldValue)>, alt: &Werte) -> Werte {
    let mut w = alt.clone();
    for (feld, wert) in values {
        match (feld.as_str(), wert) {
            ("zaehne", FieldValue::Number((x, _))) => {
                // Nur ganze Zahlen im Bereich; alles andere fällt in `pruefen` durch.
                w.zaehne = if x.fract() == 0.0 && x >= 0.0 && x <= f64::from(u32::MAX) {
                    x as u32
                } else {
                    0
                };
            }
            ("modul", FieldValue::Number((x, _))) => w.modul = x,
            ("dicke", FieldValue::Number((x, _))) => w.dicke = x,
            ("bohrung", FieldValue::Number((x, _))) => w.bohrung = x,
            ("profil", FieldValue::Picked(Picked::Profile((skizze, _index, key)))) => {
                // Gemerkt wird die stabile Kennung, nicht der Index: Der Index ändert sich, wenn
                // die Skizze neue Profile bekommt.
                w.profil = Some((skizze, key));
            }
            _ => {}
        }
    }
    w
}

/// Fügt ein Zahnrad ein (`ziel = None`) oder ersetzt den Körper `ziel`: ein Schritt.
fn ausfuehren(ziel: Option<u64>, w: &Werte) -> Result<(), String> {
    if !rights::granted(Right::ModelWrite) {
        let r = rights::request(Right::ModelWrite);
        *sperre(&WARTET_SCHREIBEN) = Some((r, ziel, w.clone()));
        return Ok(());
    }
    let ergebnis = match ziel {
        None => document::begin("zahnrad-einfuegen", &[]).and_then(|()| {
            bodies::insert(&rezept(w), &eigenschaften(w), &w.kodieren()).map(|_| ())
        }),
        // Leerer Text: Das Programm nennt den Schritt „<Name> bearbeiten“.
        Some(id) => document::begin("", &[])
            .and_then(|()| bodies::replace(id, &rezept(w), &eigenschaften(w), &w.kodieren())),
    };
    match ergebnis.and_then(|()| document::commit()) {
        Ok(()) => Ok(()),
        Err(e) => {
            document::rollback();
            Err(e)
        }
    }
}

/// „OK“ im Zahnrad-Dialog: Werte prüfen (bei Fehlern Meldung und Dialog wieder auf), dann
/// einfügen bzw. ersetzen.
fn zahnrad_ok(values: Vec<(String, FieldValue)>) -> Result<(), String> {
    let offen = sperre(&BEARBEITEN).take();
    let alt = offen.as_ref().map(|(_, w)| w.clone()).unwrap_or_default();
    let w = werte_aus(values, &alt);
    if let Err(key) = w.pruefen() {
        ui::message(Level::Warning, &tr!(key));
        let bearbeiten = offen.is_some();
        *sperre(&BEARBEITEN) = offen.map(|(id, _)| (id, w.clone()));
        return zahnrad_dialog(&w, bearbeiten);
    }
    ausfuehren(offen.map(|(id, _)| id), &w)
}

// ---------------------------------------------------------------- Abstand prüfen

/// Der Dialog „Abstand prüfen“: zwei Wahlfelder und ein Hinweis; das Ergebnis steht in der
/// Statuszeile ([`abstand_messen`]).
fn abstand_dialog() -> Result<(), String> {
    ui::open_dialog(&Dialog {
        id: DIALOG_ABSTAND.into(),
        title_key: "abstand-titel".into(),
        fields: vec![
            Field {
                id: "a".into(),
                label_key: "feld-koerper-a".into(),
                kind: FieldKind::Pick(PickKind::Body),
            },
            Field {
                id: "b".into(),
                label_key: "feld-koerper-b".into(),
                kind: FieldKind::Pick(PickKind::Body),
            },
            Field {
                id: "hinweis".into(),
                label_key: "abstand-waehlen".into(),
                kind: FieldKind::Label,
            },
        ],
    })
}

/// Eine Meldung in der Statuszeile (Schlüssel und Argumente), bis zur nächsten.
fn status(level: StatusLevel, text_key: &str, args: Vec<(String, String)>) {
    ui::status(&Status {
        level,
        text_key: text_key.into(),
        args,
        expires: 0,
        button: None,
    });
}

/// Hebt die gewählten Körper hervor; sind beide gewählt, nennt die Statuszeile Abstand und
/// Überschneidung (oder warum sie sich nicht messen lassen).
fn abstand_messen() {
    let (a, b) = *sperre(&AUSWAHL);
    model::highlight(&[a, b].into_iter().flatten().collect::<Vec<_>>());
    let (Some(a), Some(b)) = (a, b) else {
        return;
    };
    match (model::distance(a, b), model::interference(a, b)) {
        (Ok(d), Ok(v)) => {
            let (laenge, raum, f) = if ZOLL.load(Ordering::Relaxed) {
                ("in", "in³", 25.4)
            } else {
                ("mm", "mm³", 1.0)
            };
            status(
                StatusLevel::Info,
                "abstand-ergebnis",
                vec![
                    ("abstand".to_string(), zahl_text(d / f)),
                    ("laenge".to_string(), laenge.to_string()),
                    ("volumen".to_string(), zahl_text(v / (f * f * f))),
                    ("raum".to_string(), raum.to_string()),
                ],
            );
        }
        (Err(e), _) | (_, Err(e)) => status(
            StatusLevel::Warning,
            "abstand-fehler",
            vec![("fehler".to_string(), e)],
        ),
    }
}

/// Öffnet `dialog`; ohne Recht `model-read` fragt das Plug-in zuerst (die Wahlfelder brauchen
/// es) und öffnet den Dialog nach der Antwort.
fn mit_lesen(dialog: &'static str) -> Result<(), String> {
    if rights::granted(Right::ModelRead) {
        oeffnen(dialog)
    } else {
        let r = rights::request(Right::ModelRead);
        *sperre(&WARTET_LESEN) = Some((r, dialog));
        Ok(())
    }
}

fn oeffnen(dialog: &str) -> Result<(), String> {
    if dialog == DIALOG_ABSTAND {
        *sperre(&AUSWAHL) = (None, None);
        abstand_dialog()
    } else {
        *sperre(&BEARBEITEN) = None;
        zahnrad_dialog(&Werte::default(), false)
    }
}

// ---------------------------------------------------------------- Vertrag

#[derive(Default)]
/// Das Plug-in (öffentlich, damit Tests es mit dem Test-Host starten können).
pub struct Zahnrad;

impl Plugin for Zahnrad {
    fn init(&mut self, info: HostInfo) -> Result<Registration, String> {
        ZOLL.store(info.unit == LengthUnit::Inch, Ordering::Relaxed);
        *sperre(&DEZIMAL) = info.decimal;
        let befehl = |id: &str, label_key: &str, icon: Option<&str>, platz: &str| Command {
            id: id.into(),
            label_key: label_key.into(),
            icon: icon.map(Into::into),
            shortcut: None,
            workspace: None,
            places: vec![platz.into()],
        };
        Ok(Registration {
            commands: vec![
                befehl("zahnrad", "zahnrad-befehl", Some("zahnrad"), "menu.create"),
                befehl("abstand", "abstand-befehl", None, "menu.inspect"),
            ],
            workspaces: Vec::new(),
            settings: None,
        })
    }

    fn run_command_in(&mut self, id: String, _ctx: CommandContext) -> Result<(), String> {
        match id.as_str() {
            "zahnrad" => mit_lesen(DIALOG_ZAHNRAD),
            "abstand" => mit_lesen(DIALOG_ABSTAND),
            _ => Err(format!("unbekannter Befehl: {id}")),
        }
    }

    fn handle_dialog(&mut self, id: String, event: DialogEvent) -> Result<(), String> {
        match (id.as_str(), event) {
            (DIALOG_ZAHNRAD, DialogEvent::Ok(values)) => zahnrad_ok(values),
            (DIALOG_ZAHNRAD, DialogEvent::Cancel) => {
                // Abbrechen: nichts geändert.
                *sperre(&BEARBEITEN) = None;
                Ok(())
            }
            (DIALOG_ABSTAND, DialogEvent::Changed((feld, FieldValue::Picked(p)))) => {
                let koerper = match p {
                    Picked::Body(k) => Some(k),
                    _ => None,
                };
                {
                    let mut auswahl = sperre(&AUSWAHL);
                    match feld.as_str() {
                        "a" => auswahl.0 = koerper,
                        "b" => auswahl.1 = koerper,
                        _ => return Ok(()),
                    }
                }
                abstand_messen();
                Ok(())
            }
            (DIALOG_ABSTAND, DialogEvent::Ok(_) | DialogEvent::Cancel) => {
                // Der Dialog schließt: Hervorhebung aus.
                *sperre(&AUSWAHL) = (None, None);
                model::highlight(&[]);
                Ok(())
            }
            _ => Ok(()),
        }
    }

    fn on_result(&mut self, id: u64, result: RequestResult) {
        let lesen = sperre(&WARTET_LESEN).take_if(|(r, _)| *r == id);
        if let Some((_, dialog)) = lesen {
            if !matches!(result, RequestResult::Granted) {
                // Ohne Recht geht der Dialog trotzdem auf; die Wahlfelder sind dann gesperrt.
                ui::message(Level::Warning, &tr!("recht-lesen"));
            }
            if let Err(e) = oeffnen(dialog) {
                ui::message(Level::Error, &e);
            }
            return;
        }
        let schreiben = sperre(&WARTET_SCHREIBEN).take_if(|(r, _, _)| *r == id);
        if let Some((_, ziel, w)) = schreiben {
            let ergebnis = if matches!(result, RequestResult::Granted) {
                ausfuehren(ziel, &w)
            } else {
                Err(tr!("recht-schreiben"))
            };
            if let Err(e) = ergebnis {
                ui::message(Level::Error, &e);
            }
        }
    }

    fn on_edit_body(&mut self, body: u64, params: Vec<u8>) -> Result<(), String> {
        let Some(w) = Werte::lesen(&params) else {
            return Err(tr!("fehler-parameter"));
        };
        *sperre(&BEARBEITEN) = Some((body, w.clone()));
        zahnrad_dialog(&w, true)
    }

    fn on_environment(&mut self, e: Environment) {
        ZOLL.store(e.unit == LengthUnit::Inch, Ordering::Relaxed);
        *sperre(&DEZIMAL) = e.decimal;
    }

    fn shutdown(&mut self) {}

    // Ein anderes Dokument: Die Wahl in „Abstand prüfen“ gilt nicht mehr (ein offener
    // Bearbeiten-Dialog bleibt; sein `replace` meldet dann `unknown-body`).
    fn on_document(&mut self, e: DocumentEvent) {
        if matches!(
            e,
            DocumentEvent::Opened | DocumentEvent::Switched | DocumentEvent::Closed
        ) {
            *sperre(&AUSWAHL) = (None, None);
        }
    }

    // Das Plug-in hat keinen eigenen Abschnitt im Dokument.
    fn section_upgrade(&mut self, old_schema: u32, _bytes: Vec<u8>) -> Result<Vec<u8>, String> {
        Err(format!("unbekanntes Schema {old_schema}"))
    }

    fn tree(&mut self) -> Vec<TreeNode> {
        Vec::new()
    }

    fn on_tree(&mut self, _node: String, _e: TreeEvent) {}

    fn on_model(&mut self, _changed: Vec<u64>) {}

    // Was das Beispiel nicht nutzt: keine Zeichenfläche, keine Arbeitsbereiche, keine
    // Einstellungen, keine Zwischenablage und keine Hintergrund-Aufgaben.
    fn on_canvas(&mut self, _workspace: String, _e: CanvasEvent) -> Result<(), String> {
        Ok(())
    }

    fn workspace_tree(&mut self, _workspace: String) -> Vec<TreeNode> {
        Vec::new()
    }

    fn on_workspace_tree(&mut self, _workspace: String, _node: String, _e: TreeEvent) {}

    fn context_menu(
        &mut self,
        _workspace: String,
        _at: (f64, f64),
        _ids: Vec<u64>,
    ) -> Vec<MenuItem> {
        Vec::new()
    }

    fn tooltip(&mut self, _workspace: String, _id: u64) -> Option<String> {
        None
    }

    fn on_settings(&mut self, _changed: Vec<String>) {}

    fn on_paste(&mut self, _target: ClipTarget, _text: String) -> Result<(), String> {
        Ok(())
    }

    fn on_copy(&mut self, _target: ClipTarget) -> Result<(), String> {
        Ok(())
    }

    fn on_cut(&mut self, _target: ClipTarget) -> Result<(), String> {
        Ok(())
    }

    fn run_job(&mut self, _kind: String, _input: Vec<u8>) -> Result<Vec<u8>, String> {
        Err("unbekannt".into())
    }

    fn on_job(&mut self, _id: JobId, _outcome: JobOutcome) {}
}

planora_plugin::export!(Zahnrad);
