//! Beispiel-Plug-in (Vertrag 1.0): Körper im 3D-Modell, wie ein Zahnrad-Add-in in Fusion.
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
//! - „Gegenrad einfügen“ (Rechtsklick auf ein Zahnrad im Browser, Platz `tree.body`): ein zweites
//!   Rad mit demselben Modul, der Zähnezahl aus der Einstellung und dem Achsabstand
//!   m·(z₁ + z₂)/2 in +x-Richtung der Ebene; die Zähne sind so gedreht, dass sie ineinander
//!   greifen. Nur für Zahnräder dieses Plug-ins, sonst eine Warnung in der Statuszeile.
//! - „Zahnradsatz aus Liste“ (Menü „Erstellen“): eine CSV-Datei (`modul;zaehne;dicke;x;y`) wählen;
//!   ein Hintergrund-Job liest sie in Stücken zu 64 KiB ([`satz`], [`csv`]), meldet den
//!   Fortschritt und lässt sich abbrechen; danach setzt `on-job` alle Räder in **einem** Schritt
//!   ein. Abgebrochen oder mit fehlerhafter Zeile bleibt das Modell unberührt.
//! - Einstellungsseite: `modul` (Vorgabe für neue Zahnräder) und `zaehne-gegenrad`.
//! - Eigener Baum: ein Knoten je Zahnrad, der Tooltip nennt Modul und Zähne.
//!
//! Was das Plug-in über seine Körper weiß (Zähne, Modul, Lage), steht im **Abschnitt des
//! Dokuments** ([`Tabelle`]): Der Vertrag liefert zu einem Körper nur Name und Hülle
//! (`bodies.own`), nicht die `params`. Der Abschnitt ändert sich im selben Schritt wie die
//! Körper, Rückgängig stellt beides zusammen wieder her.
//!
//! Bezüge des Nutzers (eine Skizze auf dem Deckel, eine Bohrung in einer Wand) überleben das
//! Ersetzen nur, wenn die Kontur gleich aufgebaut ist (Festlegung 3): Darum beginnt die Kontur
//! immer am ersten Zahn (rechte Flanke, Fuß) und läuft mit fester Punktzahl je Zahn gegen den
//! Uhrzeigersinn. Dicke, Modul, Bohrung und Lage ändern die Rollen der Flächen nicht; nur eine
//! andere Zahl der Zähne ändert die Zahl der Wände (ob es den radialen Fußpunkt gibt, hängt nur
//! von der Zahl der Zähne ab, siehe [`FUSS_STUFE_MIN`]).

pub mod csv;
pub mod satz;

use planora_plugin::types::{
    BodyInfo, BodyProps, BodyRecipe, Command, CommandContext, Dialog, DialogEvent, DocumentEvent,
    Environment, ExtrudeDirection, ExtrudeRecipe, Field, FieldKind, FieldValue, HostInfo, JobId,
    JobOutcome, LengthUnit, Level, NumberField, PickKind, Picked, Placement, Profile, Registration,
    RequestResult, Right, Section, Segment, Status, StatusLevel, TreeEvent, TreeNode, Unit,
};
use planora_plugin::{Plugin, bodies, document, model, rights, settings, tr, ui};
use std::f64::consts::PI;

/// Kennung des Zahnrad-Dialogs (Neu und Bearbeiten).
const DIALOG_ZAHNRAD: &str = "zahnrad";
/// Kennung des Dialogs „Abstand prüfen“.
const DIALOG_ABSTAND: &str = "abstand";

/// Erste Fassung des eigenen Byteformats von `params` (siehe [`Werte::kodieren`]).
const FORMAT: u8 = 1;
/// Zweite Fassung: dazu Verschiebung und Drehung in der Ebene. Sie wird nur geschrieben, wenn es
/// beides gibt; ein Zahnrad ohne Verschiebung hat dieselben Bytes wie in Fassung 1.
const FORMAT_LAGE: u8 = 2;
/// Schema des Abschnitts im Dokument (`document-schema` im Manifest), siehe [`Tabelle`].
const SCHEMA: u32 = 1;
/// Vorgabe der Einstellung `modul` (mm).
const MODUL_VORGABE: f64 = 2.0;
/// Vorgabe der Einstellung `zaehne-gegenrad`.
const ZAEHNE_GEGENRAD_VORGABE: u32 = 24;
/// Grenzen der Dialogwerte.
const ZAEHNE_MIN: u32 = 6;
const ZAEHNE_MAX: u32 = 200;
/// Größter Achsabstand zum Gegenrad (mm): So bleiben die Maße der Räder im Bereich, in dem der
/// Kern sicher rechnet.
const MAX_ACHSABSTAND: f64 = 10_000.0;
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
    /// Verschiebung der Mitte in der Ebene (mm, in Richtung der x- und y-Achse der Ebene).
    x: f64,
    y: f64,
    /// Drehung des Rads um seine Achse (Bogenmaß), damit ein Gegenrad eingreift.
    winkel: f64,
}

impl Default for Werte {
    fn default() -> Self {
        Werte {
            zaehne: 20,
            modul: MODUL_VORGABE,
            dicke: 10.0,
            bohrung: 8.0,
            profil: None,
            x: 0.0,
            y: 0.0,
            winkel: 0.0,
        }
    }
}

impl Werte {
    /// Die Vorgabe für ein neues Zahnrad: wie [`Werte::default`], nur das Modul aus der
    /// Einstellung.
    fn vorgabe() -> Werte {
        Werte {
            modul: modul_vorgabe(),
            ..Werte::default()
        }
    }

    /// Hat das Rad eine Verschiebung oder Drehung (dann schreibt [`Werte::kodieren`] Fassung 2)?
    fn verschoben(&self) -> bool {
        self.x != 0.0 || self.y != 0.0 || self.winkel != 0.0
    }

    /// Byteformat (Little Endian): Fassung (1 Byte, [`FORMAT`] oder [`FORMAT_LAGE`]), Zähne
    /// (u32), Modul, Dicke, Bohrung (je f64), in Fassung 2 dazu x, y und Drehung (je f64), dann 0
    /// ohne Profil oder 1, Skizze (u64), Länge der Kennung (u32) und die Kennung (UTF-8).
    fn kodieren(&self) -> Vec<u8> {
        let lage = self.verschoben();
        let mut b = vec![if lage { FORMAT_LAGE } else { FORMAT }];
        b.extend(self.zaehne.to_le_bytes());
        for x in [self.modul, self.dicke, self.bohrung] {
            b.extend(x.to_le_bytes());
        }
        if lage {
            for x in [self.x, self.y, self.winkel] {
                b.extend(x.to_le_bytes());
            }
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
        let fassung = r.bytes(1)?[0];
        if fassung != FORMAT && fassung != FORMAT_LAGE {
            return None;
        }
        let zaehne = u32::from_le_bytes(r.bytes(4)?.try_into().ok()?);
        let mut zahl = || Some(f64::from_le_bytes(r.bytes(8)?.try_into().ok()?));
        let (modul, dicke, bohrung) = (zahl()?, zahl()?, zahl()?);
        let (x, y, winkel) = if fassung == FORMAT_LAGE {
            (zahl()?, zahl()?, zahl()?)
        } else {
            (0.0, 0.0, 0.0)
        };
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
            x,
            y,
            winkel,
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
        if !(self.bohrung.is_finite() && self.bohrung >= 0.0) || self.bohrung > self.bohrung_max() {
            return Err("fehler-bohrung");
        }
        if !(self.x.is_finite() && self.y.is_finite() && self.winkel.is_finite()) {
            return Err("fehler-lage");
        }
        Ok(())
    }

    /// Die größte Bohrung (Durchmesser), die [`Werte::pruefen`] zulässt: Der Rand bleibt ein
    /// Modul unter dem Fußkreis.
    fn bohrung_max(&self) -> f64 {
        2.0 * (Masse::von(self).fuss - self.modul)
    }

    /// Eine Bohrung, die zu den Zähnen und zum Modul passt: höchstens `wunsch`, höchstens die
    /// Hälfte des Erlaubten (so bleibt auch bei wenigen Zähnen ein Rand).
    fn bohrung_passend(&mut self, wunsch: f64) {
        self.bohrung = wunsch.min(self.bohrung_max() / 2.0).max(0.0);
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

/// Die Lage des Zahnrads: die Grundlage ([`grundlage`]), um `x` und `y` in der Ebene verschoben
/// und um die Achse gedreht (die x-Richtung der Ebene dreht mit; die Verschiebung gilt noch in
/// den Richtungen vor der Drehung).
fn lage(w: &Werte) -> Placement {
    let g = grundlage(w);
    let y = kreuz(g.normal, g.x_dir);
    let o = g.origin;
    let (s, c) = w.winkel.sin_cos();
    let n = g.normal;
    // Die Richtung um die Achse drehen (x_dir steht senkrecht auf der Achse).
    let k = kreuz(n, g.x_dir);
    Placement {
        origin: (
            o.0 + w.x * g.x_dir.0 + w.y * y.0,
            o.1 + w.x * g.x_dir.1 + w.y * y.1,
            o.2 + w.x * g.x_dir.2 + w.y * y.2,
        ),
        x_dir: (
            g.x_dir.0 * c + k.0 * s,
            g.x_dir.1 * c + k.1 * s,
            g.x_dir.2 * c + k.2 * s,
        ),
        normal: n,
    }
}

/// Die Ebene des Zahnrads ohne Verschiebung: Ebene der Skizze des gemerkten Profils, Ursprung in
/// der Mitte seiner Hülle. Ohne Profil die XY-Ebene; ist das Profil weg (oder die Skizze), eine
/// Warnung in der Statuszeile und ebenfalls die XY-Ebene.
fn grundlage(w: &Werte) -> Placement {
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

fn eigenschaften(w: &Werte, dezimal: &str) -> BodyProps {
    BodyProps {
        name: tr!("zahnrad-name"),
        color: None,
        folder: Some(tr!("zahnrad-ordner")),
        note: Some(tr!(
            "zahnrad-bemerkung",
            z = w.zaehne,
            m = zahl_text(w.modul, dezimal)
        )),
    }
}

// ---------------------------------------------------------------- Zustand

/// Das Plug-in (öffentlich, damit Tests es mit dem Test-Host starten können). Was zwischen zwei
/// Aufrufen des Programms übrig bleibt, hält es in diesen Feldern (kein `static`): Das Programm
/// legt den Typ einmal an, und ein Test mit dem Test-Host bekommt je `TestHost` ein eigenes
/// Zahnrad, die Tests laufen darum auch parallel.
#[derive(Default)]
pub struct Zahnrad {
    /// Der Körper, dessen Dialog gerade offen ist (`on-edit-body`), mit seinen gespeicherten Werten;
    /// `None` beim Dialog für ein neues Zahnrad.
    bearbeiten: Option<(u64, Werte)>,
    /// Was auf die Antwort zum Recht `model-write` wartet, und die Kennung dieser Anfrage.
    wartet_schreiben: Option<(u64, Auftrag)>,
    /// Die Anfrage des Datei-Dialogs für „Zahnradsatz aus Liste“.
    wartet_datei: Option<u64>,
    /// Der laufende Job `satz` (höchstens einer).
    satz_job: Option<JobId>,
    /// Offene Rechte-Anfrage `model-read`: Kennung und der Dialog, der danach aufgeht.
    wartet_lesen: Option<(u64, &'static str)>,
    /// Die beiden gewählten Körper im Dialog „Abstand prüfen“.
    auswahl: (Option<u64>, Option<u64>),
    /// Einheit des Programms: Zoll statt Millimeter.
    zoll: bool,
    /// Dezimalzeichen des Programms (leer: Punkt).
    dezimal: String,
}

/// Was erst nach dem Recht `model-write` geschehen darf.
#[derive(Clone, Debug)]
enum Auftrag {
    /// Ein Zahnrad einfügen (`None`) oder den Körper ersetzen.
    Zahnrad(Option<u64>, Werte),
    /// Ein Gegenrad zum Körper einfügen.
    Gegenrad(u64),
    /// Den Datei-Dialog für den Zahnradsatz öffnen.
    Satz,
}

/// Eine Einstellung als Zahl (Punkt oder Komma als Dezimalzeichen); `None` ohne gültigen Wert.
fn einstellung_zahl(key: &str) -> Option<f64> {
    settings::get(key)
        .and_then(|t| t.trim().replace(',', ".").parse::<f64>().ok())
        .filter(|x| x.is_finite())
}

/// Das Modul der Einstellung (mm) für neue Zahnräder.
fn modul_vorgabe() -> f64 {
    einstellung_zahl("modul")
        .filter(|m| *m > 0.0)
        .unwrap_or(MODUL_VORGABE)
}

/// Die Zähne des Gegenrads aus der Einstellung.
fn zaehne_gegenrad() -> u32 {
    einstellung_zahl("zaehne-gegenrad")
        .filter(|z| z.fract() == 0.0 && (f64::from(ZAEHNE_MIN)..=f64::from(ZAEHNE_MAX)).contains(z))
        .map_or(ZAEHNE_GEGENRAD_VORGABE, |z| z as u32)
}

/// Die Einstellungsseite des Plug-ins (`registration.settings`): Modul für neue Zahnräder und
/// Zähne des Gegenrads. Das Programm speichert die Werte als Text (`settings.get`).
fn einstellungen() -> Dialog {
    Dialog {
        id: "einstellungen".into(),
        title_key: "einstellungen-titel".into(),
        fields: vec![
            zahl_feld("modul", "einstellung-modul", MODUL_VORGABE, Unit::Length),
            zahl_feld(
                "zaehne-gegenrad",
                "einstellung-zaehne-gegenrad",
                f64::from(ZAEHNE_GEGENRAD_VORGABE),
                Unit::None,
            ),
        ],
    }
}

/// Eine Zahl auf zwei Stellen gerundet, mit dem Dezimalzeichen des Programms.
fn zahl_text(x: f64, dezimal: &str) -> String {
    let mut v = (x * 100.0).round() / 100.0;
    if v == 0.0 {
        v = 0.0; // keine „-0“
    }
    let t = format!("{v}");
    match dezimal {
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

/// Setzt das Zahnrad `w` ins Modell und merkt seine Werte in der Tabelle.
fn einfuegen(t: &mut Tabelle, w: &Werte, dezimal: &str) -> Result<(), String> {
    let id = bodies::insert(&rezept(w), &eigenschaften(w, dezimal), &w.kodieren())?;
    t.setzen(id, w.clone());
    Ok(())
}

impl Zahnrad {
    /// Fügt ein Zahnrad ein (`ziel = None`) oder ersetzt den Körper `ziel`: ein Schritt.
    fn ausfuehren(&mut self, ziel: Option<u64>, w: &Werte) -> Result<(), String> {
        if !self.schreibrecht(&Auftrag::Zahnrad(ziel, w.clone())) {
            return Ok(());
        }
        let dezimal = self.dezimal.as_str();
        match ziel {
            None => schritt("zahnrad-einfuegen", |t| einfuegen(t, w, dezimal)),
            // Leerer Text: Das Programm nennt den Schritt „<Name> bearbeiten“.
            Some(id) => schritt("", |t| {
                bodies::replace(id, &rezept(w), &eigenschaften(w, dezimal), &w.kodieren())?;
                t.setzen(id, w.clone());
                Ok(())
            }),
        }
    }

    /// Hat das Plug-in das Recht `model-write`? Wenn nicht, fragt es danach und merkt sich den
    /// `auftrag`, den [`Zahnrad::fortsetzen`] nach der Antwort ausführt.
    fn schreibrecht(&mut self, auftrag: &Auftrag) -> bool {
        if rights::granted(Right::ModelWrite) {
            return true;
        }
        let r = rights::request(Right::ModelWrite);
        self.wartet_schreiben = Some((r, auftrag.clone()));
        false
    }

    /// Führt einen Auftrag aus, der auf das Recht `model-write` gewartet hat.
    fn fortsetzen(&mut self, auftrag: Auftrag) -> Result<(), String> {
        match auftrag {
            Auftrag::Zahnrad(ziel, w) => self.ausfuehren(ziel, &w),
            Auftrag::Gegenrad(id) => self.gegenrad(Some(id)),
            Auftrag::Satz => self.satz_waehlen(),
        }
    }
}

/// Ein Befehl, ein Schritt: `begin`, die Änderungen in `f`, die Tabelle in den Abschnitt, `commit`.
/// Bei einem Fehler `rollback`: Es bleibt nichts zurück.
fn schritt(
    label_key: &str,
    f: impl FnOnce(&mut Tabelle) -> Result<(), String>,
) -> Result<(), String> {
    let mut tabelle = Tabelle::lesen()?;
    let ergebnis = document::begin(label_key, &[])
        .and_then(|()| f(&mut tabelle))
        .and_then(|()| tabelle.schreiben())
        .and_then(|()| document::commit());
    if ergebnis.is_err() {
        document::rollback();
    }
    ergebnis
}

// ---------------------------------------------------------------- Abschnitt im Dokument

/// Die Zahnräder dieses Plug-ins mit ihren Werten. Der Vertrag gibt zu einem Körper nur Name und
/// Hülle zurück (`bodies.own`); darum liegen die Werte zusätzlich im Abschnitt des Dokuments
/// (Schema [`SCHEMA`]: Anzahl als u32, dann je Zahnrad Körper (u64), Länge (u32) und `params`).
/// Körper, die es nicht mehr gibt (der Nutzer hat sie gelöscht), fallen beim Lesen weg.
#[derive(Default)]
struct Tabelle(Vec<(u64, Werte)>);

impl Tabelle {
    /// Der Abschnitt, gefiltert auf die Körper, die dem Plug-in jetzt gehören.
    fn lesen() -> Result<Tabelle, String> {
        let eigene = bodies::own()?;
        let mut t = Tabelle::aus_abschnitt();
        t.0.retain(|(id, _)| eigene.iter().any(|b| b.id == *id));
        Ok(t)
    }

    /// Die Einträge des Abschnitts; ein unlesbarer Abschnitt zählt als leer.
    fn aus_abschnitt() -> Tabelle {
        let Some(s) = document::get().filter(|s| s.schema == SCHEMA) else {
            return Tabelle::default();
        };
        let mut r = Leser(&s.bytes);
        let mut eintraege = Vec::new();
        let mut lesen = || -> Option<()> {
            let n = u32::from_le_bytes(r.bytes(4)?.try_into().ok()?);
            for _ in 0..n {
                let id = u64::from_le_bytes(r.bytes(8)?.try_into().ok()?);
                let laenge = u32::from_le_bytes(r.bytes(4)?.try_into().ok()?) as usize;
                eintraege.push((id, Werte::lesen(r.bytes(laenge)?)?));
            }
            Some(())
        };
        if lesen().is_none() {
            return Tabelle::default();
        }
        Tabelle(eintraege)
    }

    fn werte(&self, id: u64) -> Option<&Werte> {
        self.0.iter().find(|(k, _)| *k == id).map(|(_, w)| w)
    }

    /// Merkt die Werte von `id` (neu oder ersetzt).
    fn setzen(&mut self, id: u64, w: Werte) {
        match self.0.iter_mut().find(|(k, _)| *k == id) {
            Some(e) => e.1 = w,
            None => self.0.push((id, w)),
        }
    }

    /// Schreibt die Tabelle in den Abschnitt (im offenen Schritt).
    fn schreiben(&self) -> Result<(), String> {
        let mut bytes = (self.0.len() as u32).to_le_bytes().to_vec();
        for (id, w) in &self.0 {
            let params = w.kodieren();
            bytes.extend(id.to_le_bytes());
            bytes.extend((params.len() as u32).to_le_bytes());
            bytes.extend(params);
        }
        document::set(&Section {
            schema: SCHEMA,
            bytes,
        })
    }
}

/// Die Zahnräder dieses Plug-ins, zu denen die Tabelle die Werte kennt, in der Reihenfolge des
/// Dokuments.
fn zahnraeder() -> Result<Vec<(BodyInfo, Werte)>, String> {
    let tabelle = Tabelle::lesen()?;
    Ok(bodies::own()?
        .into_iter()
        .filter_map(|b| {
            let w = tabelle.werte(b.id)?.clone();
            Some((b, w))
        })
        .collect())
}

// ---------------------------------------------------------------- Gegenrad

/// Die Drehung des Gegenrads (Bogenmaß), damit seine Zähne in die Lücken von `w1` greifen: Auf
/// der Mittellinie (bei `w1` Richtung 0, beim Gegenrad Richtung π) steht dem Zahn des einen eine
/// Lücke des anderen gegenüber. Das Ergebnis liegt in einer Teilung des Gegenrads.
fn winkel_gegenrad(w1: &Werte, zaehne2: u32) -> f64 {
    let teilung1 = 2.0 * PI / f64::from(w1.zaehne);
    let teilung2 = 2.0 * PI / f64::from(zaehne2);
    // Wo auf der Teilung von `w1` liegt die Mittellinie (0 = Zahnmitte, 0,5 = Lückenmitte)?
    let phase1 = (-w1.winkel / teilung1).rem_euclid(1.0);
    (PI - (0.5 - phase1) * teilung2).rem_euclid(teilung2)
}

/// „Gegenrad einfügen“ zum Körper `ziel`: gleiches Modul, die Zähne der Einstellung, Abstand der
/// Achsen m·(z₁ + z₂)/2 in +x-Richtung, höchstens [`MAX_ACHSABSTAND`]. Nur für Zahnräder dieses
/// Plug-ins: Bei einem fremden Körper (oder ohne Ziel) eine Warnung in der Statuszeile, und nichts
/// ändert sich.
impl Zahnrad {
    fn gegenrad(&mut self, ziel: Option<u64>) -> Result<(), String> {
        let Some(id) = ziel else {
            return gegenrad_fremd();
        };
        // Erst das Eigentum, dann das Recht: Für einen fremden Körper fragt das Plug-in nicht nach
        // `model-write`. Der Abschnitt (ohne Recht lesbar) kennt die Zahnräder des Plug-ins; ob
        // der Körper ihm noch gehört, prüft danach `Tabelle::lesen` (`bodies.own` braucht das
        // Recht).
        if Tabelle::aus_abschnitt().werte(id).is_none() {
            return gegenrad_fremd();
        }
        if !self.schreibrecht(&Auftrag::Gegenrad(id)) {
            return Ok(());
        }
        let tabelle = Tabelle::lesen()?;
        let Some(w1) = tabelle.werte(id) else {
            return gegenrad_fremd();
        };
        let mut w2 = w1.clone();
        w2.zaehne = zaehne_gegenrad();
        w2.bohrung_passend(w1.bohrung);
        let achsabstand = w1.modul * f64::from(w1.zaehne + w2.zaehne) / 2.0;
        if achsabstand > MAX_ACHSABSTAND {
            let max = zahl_text(MAX_ACHSABSTAND, &self.dezimal);
            ui::message(Level::Warning, &tr!("fehler-achsabstand", max = max));
            return Ok(());
        }
        w2.x = w1.x + achsabstand;
        w2.winkel = winkel_gegenrad(w1, w2.zaehne);
        if let Err(key) = w2.pruefen() {
            ui::message(Level::Warning, &tr!(key));
            return Ok(());
        }
        let dezimal = self.dezimal.as_str();
        schritt("gegenrad-einfuegen", |t| einfuegen(t, &w2, dezimal))
    }
}

fn gegenrad_fremd() -> Result<(), String> {
    status(StatusLevel::Warning, "gegenrad-fremd", Vec::new());
    Ok(())
}

/// „OK“ im Zahnrad-Dialog: Werte prüfen (bei Fehlern Meldung und Dialog wieder auf), dann
/// einfügen bzw. ersetzen.
impl Zahnrad {
    fn zahnrad_ok(&mut self, values: Vec<(String, FieldValue)>) -> Result<(), String> {
        let offen = self.bearbeiten.take();
        let alt = offen
            .as_ref()
            .map(|(_, w)| w.clone())
            .unwrap_or_else(Werte::vorgabe);
        let w = werte_aus(values, &alt);
        if let Err(key) = w.pruefen() {
            ui::message(Level::Warning, &tr!(key));
            let bearbeiten = offen.is_some();
            self.bearbeiten = offen.map(|(id, _)| (id, w.clone()));
            return zahnrad_dialog(&w, bearbeiten);
        }
        self.ausfuehren(offen.map(|(id, _)| id), &w)
    }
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

impl Zahnrad {
    /// Hebt die gewählten Körper hervor; sind beide gewählt, nennt die Statuszeile Abstand und
    /// Überschneidung (oder warum sie sich nicht messen lassen).
    fn abstand_messen(&self) {
        let (a, b) = self.auswahl;
        model::highlight(&[a, b].into_iter().flatten().collect::<Vec<_>>());
        let (Some(a), Some(b)) = (a, b) else {
            return;
        };
        match (model::distance(a, b), model::interference(a, b)) {
            (Ok(d), Ok(v)) => {
                let (laenge, raum, f) = if self.zoll {
                    ("in", "in³", 25.4)
                } else {
                    ("mm", "mm³", 1.0)
                };
                status(
                    StatusLevel::Info,
                    "abstand-ergebnis",
                    vec![
                        ("abstand".to_string(), zahl_text(d / f, &self.dezimal)),
                        ("laenge".to_string(), laenge.to_string()),
                        (
                            "volumen".to_string(),
                            zahl_text(v / (f * f * f), &self.dezimal),
                        ),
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
    fn mit_lesen(&mut self, dialog: &'static str) -> Result<(), String> {
        if rights::granted(Right::ModelRead) {
            self.oeffnen(dialog)
        } else {
            let r = rights::request(Right::ModelRead);
            self.wartet_lesen = Some((r, dialog));
            Ok(())
        }
    }

    fn oeffnen(&mut self, dialog: &str) -> Result<(), String> {
        if dialog == DIALOG_ABSTAND {
            self.auswahl = (None, None);
            abstand_dialog()
        } else {
            self.bearbeiten = None;
            zahnrad_dialog(&Werte::vorgabe(), false)
        }
    }
}

// ---------------------------------------------------------------- Vertrag

impl Plugin for Zahnrad {
    fn init(&mut self, info: HostInfo) -> Result<Registration, String> {
        self.zoll = info.unit == LengthUnit::Inch;
        self.dezimal = info.decimal;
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
                befehl("satz", "satz-befehl", None, "menu.create"),
                // Im Kontextmenü eines Körpers im Browser; `ctx.target` ist dann der Körper.
                befehl("gegenrad", "gegenrad-befehl", None, "tree.body"),
                befehl("abstand", "abstand-befehl", None, "menu.inspect"),
            ],
            workspaces: Vec::new(),
            settings: Some(einstellungen()),
        })
    }

    fn run_command_in(&mut self, id: String, ctx: CommandContext) -> Result<(), String> {
        match id.as_str() {
            "zahnrad" => self.mit_lesen(DIALOG_ZAHNRAD),
            "satz" => {
                if self.schreibrecht(&Auftrag::Satz) {
                    self.satz_waehlen()
                } else {
                    Ok(())
                }
            }
            "gegenrad" => self.gegenrad(ctx.target),
            "abstand" => self.mit_lesen(DIALOG_ABSTAND),
            _ => Err(format!("unbekannter Befehl: {id}")),
        }
    }

    fn handle_dialog(&mut self, id: String, event: DialogEvent) -> Result<(), String> {
        match (id.as_str(), event) {
            (DIALOG_ZAHNRAD, DialogEvent::Ok(values)) => self.zahnrad_ok(values),
            (DIALOG_ZAHNRAD, DialogEvent::Cancel) => {
                // Abbrechen: nichts geändert.
                self.bearbeiten = None;
                Ok(())
            }
            (DIALOG_ABSTAND, DialogEvent::Changed((feld, FieldValue::Picked(p)))) => {
                let koerper = match p {
                    Picked::Body(k) => Some(k),
                    _ => None,
                };
                match feld.as_str() {
                    "a" => self.auswahl.0 = koerper,
                    "b" => self.auswahl.1 = koerper,
                    _ => return Ok(()),
                }
                self.abstand_messen();
                Ok(())
            }
            (DIALOG_ABSTAND, DialogEvent::Ok(_) | DialogEvent::Cancel) => {
                // Der Dialog schließt: Hervorhebung aus.
                self.auswahl = (None, None);
                model::highlight(&[]);
                Ok(())
            }
            _ => Ok(()),
        }
    }

    fn on_result(&mut self, id: u64, result: RequestResult) {
        let lesen = self.wartet_lesen.take_if(|(r, _)| *r == id);
        if let Some((_, dialog)) = lesen {
            if !matches!(result, RequestResult::Granted) {
                // Ohne Recht geht der Dialog trotzdem auf; die Wahlfelder sind dann gesperrt.
                ui::message(Level::Warning, &tr!("recht-lesen"));
            }
            if let Err(e) = self.oeffnen(dialog) {
                ui::message(Level::Error, &e);
            }
            return;
        }
        let schreiben = self.wartet_schreiben.take_if(|(r, _)| *r == id);
        if let Some((_, auftrag)) = schreiben {
            let ergebnis = if matches!(result, RequestResult::Granted) {
                self.fortsetzen(auftrag)
            } else {
                Err(tr!("recht-schreiben"))
            };
            if let Err(e) = ergebnis {
                ui::message(Level::Error, &e);
            }
            return;
        }
        // Die Antwort des Datei-Dialogs („Zahnradsatz aus Liste“): bei „Abbrechen“ geschieht nichts.
        if self.wartet_datei.take_if(|r| *r == id).is_some() {
            let fehler = match result {
                RequestResult::File(griff) => self.satz_starten(griff).err(),
                RequestResult::Failed(e) => Some(e),
                _ => None,
            };
            if let Some(e) = fehler {
                ui::message(Level::Error, &e);
            }
        }
    }

    fn on_edit_body(&mut self, body: u64, params: Vec<u8>) -> Result<(), String> {
        let Some(w) = Werte::lesen(&params) else {
            return Err(tr!("fehler-parameter"));
        };
        self.bearbeiten = Some((body, w.clone()));
        zahnrad_dialog(&w, true)
    }

    fn on_environment(&mut self, e: Environment) {
        self.zoll = e.unit == LengthUnit::Inch;
        self.dezimal = e.decimal;
    }

    // Ein anderes Dokument: Die Wahl in „Abstand prüfen“ gilt nicht mehr (ein offener
    // Bearbeiten-Dialog bleibt; sein `replace` meldet dann `unknown-body`).
    fn on_document(&mut self, e: DocumentEvent) {
        if matches!(
            e,
            DocumentEvent::Opened | DocumentEvent::Switched | DocumentEvent::Closed
        ) {
            self.auswahl = (None, None);
        }
    }

    // Der Abschnitt (die Tabelle der Zahnräder) hat bisher nur das Schema 1.
    fn section_upgrade(&mut self, old_schema: u32, bytes: Vec<u8>) -> Result<Vec<u8>, String> {
        match old_schema {
            SCHEMA => Ok(bytes),
            n => Err(format!("unbekanntes Schema {n}")),
        }
    }

    // Ein Knoten je Zahnrad; der Tooltip nennt Modul und Zähne. Ohne das Recht `model-write`
    // (`bodies.own`) bleibt der Baum leer.
    fn tree(&mut self) -> Vec<TreeNode> {
        let dezimal = self.dezimal.as_str();
        zahnraeder()
            .unwrap_or_default()
            .into_iter()
            .map(|(b, w)| TreeNode {
                id: b.id.to_string(),
                parent: None,
                label: b.name,
                icon: None,
                visible: None,
                commands: vec!["gegenrad".into()],
                tooltip: Some(tr!(
                    "zahnrad-tooltip",
                    m = zahl_text(w.modul, dezimal),
                    z = w.zaehne
                )),
            })
            .collect()
    }

    fn on_tree(&mut self, node: String, e: TreeEvent) {
        if let TreeEvent::Command(c) = e
            && c == "gegenrad"
            && let Err(e) = self.gegenrad(node.parse().ok())
        {
            ui::message(Level::Error, &e);
        }
    }

    // Der Job `satz` läuft in einer frischen Instanz ohne `init` (siehe [`satz::rechnen`]).
    fn run_job(&mut self, kind: String, input: Vec<u8>) -> Result<Vec<u8>, String> {
        match kind.as_str() {
            "satz" => satz::rechnen(&input),
            _ => Err(format!("unbekannter Job: {kind}")),
        }
    }

    fn on_job(&mut self, id: JobId, outcome: JobOutcome) {
        self.satz_fertig(id, outcome);
    }
}

planora_plugin::export!(Zahnrad);
