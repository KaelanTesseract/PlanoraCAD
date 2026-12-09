//! Verbund-Körper im Test-Host (`bodies.insert-compound` und `bodies.replace-compound`) in der
//! Reihenfolge der Prüfungen des Programms.
//!
//! 1. schreibender Aufruf, Recht `model-write`, ein offener Schritt, `params`, Byte-Budget des
//!    Schritts (wie `bodies.insert`; das Budget zählt `params`, Profilpunkte und Lagen der Kopien);
//! 2. vor dem Kopieren (im Programm das Heben): Texte der Eigenschaften, Zahl der Schritte, dann
//!    je Schritt in der Reihenfolge der Anleitung: Schlüssel, Profilpunkte über alle Schritte
//!    (`max-recipe-points`), Lagen der Kopien, bei Verrunden und Fase die Zahl der Kantenwahlen
//!    und die Schlüssel der Flächen;
//! 3. höchstens `max-body-ops` Änderungen je Schritt; bei `replace-compound` das Ziel;
//! 4. Name nicht leer, Längen in Zeichen;
//! 5. die Anleitung (im Programm `compound_from_wit`, `check_compound_recipe`): **zuerst** Ebene
//!    und Profil jedes Formteils in der Reihenfolge der Schritte, danach der Zahlenbereich, der
//!    Aufbau (Reihenfolge, Schlüssel, Operationen, Tiefe, Verjüngung, Kopien), die Punkte über alle
//!    Schritte und die geschlossenen Konturen. Jeder Fehler eines Schritts heißt
//!    `invalid-recipe: Schritt n (schlüssel): …` (n ab 1);
//! 6. nur mit dem Merkmal `kern`: der Körper wird mit `planora_compound::build` gebaut (wie die
//!    Probe des Programms). Fehler des Kerns und der Booleschen Verknüpfung, fehlende Kanten,
//!    zerfallende Körper und was der Kern noch nicht kann (`unsupported`) erscheinen dann wie im
//!    Programm; `body-info.volume` und die Hülle stammen aus dem gebauten Körper. Ohne das Merkmal
//!    gibt es diese Fehler nicht, der Körper hat eine Nullhülle und kein Volumen (wie ein
//!    einfacher Körper, bis der Test sie setzt).
//!
//! Der Aufbau (5.) steht hier einmal als eigene Fassung der Regeln von `planora_compound::
//! check_structure`: das SDK darf ohne das Merkmal `kern` keine GPL-Crate einbinden. Ein Test mit
//! dem Merkmal vergleicht beide Fassungen Fall für Fall.

use super::koerper::{
    Enden, Huelle, Koerper, Op, ebene_pruefen, eigenschaften_heben, eigenschaften_pruefen,
    endlich_im_bereich, geschlossen_pruefen, im_bereich, profil_im_bereich, profil_pruefen,
    ungueltig,
};
use super::texte::t;
use super::{Zustand, grenze_usize, kennung, kuerzen};
use crate::Result;
use crate::types::{
    BlendStep, BodyProps, CompoundRecipe, CompoundStep, Copies, Profile, Segment, Shape, ShapeStep,
    StepOp,
};

/// Bytes je Koordinate eines Profilpunkts im Budget des Schritts.
const KOORDINATE_BYTES: usize = 8;
/// Bytes je Lage einer Kopie (`at`, drei `f64`) im Budget des Schritts.
const LAGE_BYTES: usize = 24;
/// Bytes je Zeichen eines Schlüssels vor dem Kopieren.
const BYTES_JE_ZEICHEN: usize = 4;
/// Kleinste Größe (Tiefe, Radius, Abstand) eines Schritts in mm.
const MIN_GROESSE: f64 = 1e-6;

/// Warum eine Verbund-Anleitung abgelehnt wird (die Gründe von `planora_compound::ErrorKind`).
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Grund {
    ErstNichtNeu,
    SpaeterNeu,
    ErstVerrunden,
    Schluessel,
    Doppelt,
    ZuVieleSchritte,
    ZuVieleKopien,
    ZuVieleKanten,
    Verjuengung(f64),
    Groesse(f64),
    Dicke(f64),
    Kopien,
    Leer,
    #[cfg(feature = "kern")]
    Achse,
    #[cfg(feature = "kern")]
    KeineKante,
    #[cfg(feature = "kern")]
    Zerfaellt,
    #[cfg(feature = "kern")]
    Verschwindet,
    #[cfg(feature = "kern")]
    Kern(String),
    #[cfg(feature = "kern")]
    Boolesch(String),
    #[cfg(feature = "kern")]
    Rundung(String),
    #[cfg(feature = "kern")]
    VerjuengungGross,
    #[cfg(feature = "kern")]
    Abgebrochen,
}

/// Ein Fehler der Anleitung; `schritt` zählt ab 1, 0 steht für die ganze Anleitung.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Fehler {
    pub(crate) schritt: usize,
    pub(crate) key: String,
    pub(crate) grund: Grund,
}

impl Fehler {
    fn neu(schritt: usize, key: &str, grund: Grund) -> Self {
        Fehler {
            schritt,
            key: key.to_string(),
            grund,
        }
    }

    /// `invalid-recipe: Schritt n (key): Grund` (ohne Schritt nur der Grund).
    fn text(&self) -> String {
        schritt_text(self.schritt, &self.key, grund_text(&self.grund))
    }
}

/// Der Grund in der Sprache des Test-Hosts.
fn grund_text(g: &Grund) -> String {
    let max = |name: &str| grenze_usize(name).to_string();
    match g {
        Grund::ErstNichtNeu => t("verbund-erst-nicht-neu", &[]),
        Grund::SpaeterNeu => t("verbund-spaeter-neu", &[]),
        Grund::ErstVerrunden => t("verbund-erst-verrunden", &[]),
        Grund::Schluessel => t("verbund-schluessel", &[("max", &max("compound-key-chars"))]),
        Grund::Doppelt => t("verbund-doppelt", &[]),
        Grund::ZuVieleSchritte => t(
            "verbund-zu-viele-schritte",
            &[("max", &max("compound-steps"))],
        ),
        Grund::ZuVieleKopien => t(
            "verbund-zu-viele-kopien",
            &[("max", &max("compound-copies"))],
        ),
        Grund::ZuVieleKanten => t(
            "verbund-zu-viele-kanten",
            &[("max", &max("compound-edge-picks"))],
        ),
        Grund::Verjuengung(a) => t(
            "verbund-verjuengung",
            &[("angle", &a.to_string()), ("max", &max("taper-deg"))],
        ),
        Grund::Groesse(v) => t("verbund-groesse", &[("size", &v.to_string())]),
        Grund::Dicke(v) => t("verbund-dicke", &[("depth", &v.to_string())]),
        Grund::Kopien => t("verbund-kopien", &[]),
        Grund::Leer => t("verbund-leer", &[]),
        #[cfg(feature = "kern")]
        Grund::Achse => t("verbund-achse", &[]),
        #[cfg(feature = "kern")]
        Grund::KeineKante => t("verbund-keine-kante", &[]),
        #[cfg(feature = "kern")]
        Grund::Zerfaellt => t("verbund-zerfaellt", &[]),
        #[cfg(feature = "kern")]
        Grund::Verschwindet => t("verbund-verschwindet", &[]),
        #[cfg(feature = "kern")]
        Grund::Kern(m) | Grund::Rundung(m) => m.clone(),
        #[cfg(feature = "kern")]
        Grund::Boolesch(m) => t("verbund-boolesch", &[("reason", m)]),
        #[cfg(feature = "kern")]
        Grund::VerjuengungGross => t("verbund-verjuengung-gross", &[]),
        #[cfg(feature = "kern")]
        Grund::Abgebrochen => t("verbund-abgebrochen", &[]),
    }
}

/// „Schritt n (key): Grund“; `n == 0` steht für die ganze Anleitung und bleibt ohne Vorsatz.
fn schritt_text(schritt: usize, key: &str, grund: String) -> String {
    if schritt == 0 {
        grund
    } else {
        t(
            "verbund-schritt",
            &[
                ("step", &schritt.to_string()),
                ("key", key),
                ("reason", &grund),
            ],
        )
    }
}

/// Ein Fehler aus Ebene oder Profil (`invalid-recipe: Text`) im Schritt `n`.
fn im_schritt(n: usize, key: &str, fehler: String) -> String {
    let vorsatz = format!("{}: ", kennung("invalid-recipe"));
    match fehler.strip_prefix(&vorsatz) {
        Some(grund) => ungueltig(schritt_text(n, key, grund.to_string())),
        None => fehler,
    }
}

fn schluessel_schlecht(key: &str) -> bool {
    let n = key.chars().count();
    !((1..=grenze_usize("compound-key-chars")).contains(&n)
        && key
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_'))
}

// ---------------------------------------------------------------------------------------------
// Aufbau: die Regeln von `planora_compound::check_structure` ohne Geometrie.

/// Was die Aufbauprüfung von den Kopien eines Formteils wissen muss.
enum KopienFakt {
    Einmal,
    Gitter {
        anzahl1: u32,
        anzahl2: u32,
        abstand1: f64,
        abstand2: f64,
    },
    Lagen {
        anzahl: usize,
        endlich: bool,
    },
}

/// Was die Aufbauprüfung von einem Schritt wissen muss.
enum Fakt<'a> {
    Formteil {
        key: &'a str,
        op: StepOp,
        /// Tiefe und Verjüngung (Grad) einer Extrusion; die Drehung hat hier nichts zu prüfen.
        extrusion: Option<(f64, f64)>,
        kopien: KopienFakt,
    },
    Verrunden {
        key: &'a str,
        kanten: usize,
        groesse: f64,
    },
}

fn fakten(r: &CompoundRecipe) -> Vec<Fakt<'_>> {
    r.steps
        .iter()
        .map(|s| match s {
            CompoundStep::Shape(s) => Fakt::Formteil {
                key: &s.key,
                op: s.op,
                extrusion: match &s.shape {
                    Shape::Extrude(e) => Some((e.base.depth, e.taper)),
                    Shape::Revolve(_) => None,
                },
                kopien: match &s.copies {
                    Copies::Once => KopienFakt::Einmal,
                    Copies::Grid(g) => KopienFakt::Gitter {
                        anzahl1: g.count_1,
                        anzahl2: g.count_2,
                        abstand1: g.step_1,
                        abstand2: g.step_2,
                    },
                    Copies::At(l) => KopienFakt::Lagen {
                        anzahl: l.len(),
                        endlich: l
                            .iter()
                            .all(|p| p.0.is_finite() && p.1.is_finite() && p.2.is_finite()),
                    },
                },
            },
            CompoundStep::Fillet(b) | CompoundStep::Chamfer(b) => Fakt::Verrunden {
                key: &b.key,
                kanten: b.edges.len(),
                groesse: b.size,
            },
        })
        .collect()
}

/// Reihenfolge wie `planora_compound::check_structure`: leer, Zahl der Schritte, je Schritt
/// Schlüssel, Doppelte, Verknüpfung und Zahlen, zuletzt die Kopien insgesamt.
fn aufbau_pruefen(fakten: &[Fakt<'_>]) -> std::result::Result<(), Fehler> {
    if fakten.is_empty() {
        return Err(Fehler::neu(0, "", Grund::Leer));
    }
    if fakten.len() > grenze_usize("compound-steps") {
        return Err(Fehler::neu(0, "", Grund::ZuVieleSchritte));
    }
    let max_taper = grenze("taper-deg");
    let mut gesehen = std::collections::HashSet::new();
    let mut kopien = 0usize;
    for (i, fakt) in fakten.iter().enumerate() {
        let n = i + 1;
        let key = match fakt {
            Fakt::Formteil { key, .. } | Fakt::Verrunden { key, .. } => *key,
        };
        let fehler = |grund| Err(Fehler::neu(n, key, grund));
        if schluessel_schlecht(key) {
            return fehler(Grund::Schluessel);
        }
        if !gesehen.insert(key) {
            return fehler(Grund::Doppelt);
        }
        match fakt {
            Fakt::Formteil {
                op,
                extrusion,
                kopien: k,
                ..
            } => {
                match (i, op) {
                    (0, StepOp::New) => {}
                    (0, _) => return fehler(Grund::ErstNichtNeu),
                    (_, StepOp::New) => return fehler(Grund::SpaeterNeu),
                    _ => {}
                }
                if let Some((tiefe, taper)) = extrusion {
                    if !(tiefe.is_finite() && *tiefe > MIN_GROESSE) {
                        return fehler(Grund::Dicke(*tiefe));
                    }
                    if !(taper.is_finite() && taper.abs() < max_taper) {
                        return fehler(Grund::Verjuengung(*taper));
                    }
                }
                match k {
                    KopienFakt::Einmal => kopien = kopien.saturating_add(1),
                    KopienFakt::Gitter {
                        anzahl1,
                        anzahl2,
                        abstand1,
                        abstand2,
                    } => {
                        let gut = *anzahl1 >= 1
                            && *anzahl2 >= 1
                            && abstand1.is_finite()
                            && abstand2.is_finite()
                            && *abstand1 > MIN_GROESSE
                            && *abstand2 > MIN_GROESSE;
                        if !gut {
                            return fehler(Grund::Kopien);
                        }
                        let gesamt = (*anzahl1 as usize).saturating_mul(*anzahl2 as usize);
                        kopien = kopien.saturating_add(gesamt);
                    }
                    KopienFakt::Lagen { anzahl, endlich } => {
                        if *anzahl == 0 || !endlich {
                            return fehler(Grund::Kopien);
                        }
                        kopien = kopien.saturating_add(*anzahl);
                    }
                }
            }
            Fakt::Verrunden {
                kanten, groesse, ..
            } => {
                if i == 0 {
                    return fehler(Grund::ErstVerrunden);
                }
                if *kanten > grenze_usize("compound-edge-picks") {
                    return fehler(Grund::ZuVieleKanten);
                }
                if !(groesse.is_finite() && *groesse > MIN_GROESSE) {
                    return fehler(Grund::Groesse(*groesse));
                }
            }
        }
    }
    if kopien > grenze_usize("compound-copies") {
        return Err(Fehler::neu(0, "", Grund::ZuVieleKopien));
    }
    Ok(())
}

fn grenze(name: &str) -> f64 {
    super::grenze(name) as f64
}

// ---------------------------------------------------------------------------------------------
// Heben: die Grenzen vor dem Kopieren.

/// Profilpunkte so, wie das Programm sie beim Heben zählt (Linie 2, Bogen 1, Polylinie je Punkt).
fn heben_punkte(p: &Profile) -> usize {
    super::koerper::profil_punkte(p)
}

fn profil_von(s: &ShapeStep) -> &Profile {
    match &s.shape {
        Shape::Extrude(e) => &e.base.profile,
        Shape::Revolve(d) => &d.profile,
    }
}

/// Bytes, die ein Verbund im offenen Schritt hält: `params`, Profilpunkte (zwei Koordinaten zu
/// je 8 Bytes) und Lagen der Kopien. Wie im Programm nur so weit gezählt, wie das Heben annimmt.
fn budget(r: &CompoundRecipe, params: &[u8]) -> usize {
    let max_punkte = grenze_usize("max-recipe-points");
    let max_kopien = grenze_usize("compound-copies");
    let mut punkte = 0usize;
    let mut lagen = 0usize;
    for s in r.steps.iter().take(grenze_usize("compound-steps")) {
        if punkte > max_punkte {
            break;
        }
        let CompoundStep::Shape(s) = s else { continue };
        punkte = punkte.saturating_add(heben_punkte(profil_von(s)));
        if let Copies::At(l) = &s.copies {
            lagen = lagen.saturating_add(l.len().min(max_kopien));
        }
    }
    params
        .len()
        .saturating_add(punkte.saturating_mul(2 * KOORDINATE_BYTES))
        .saturating_add(lagen.saturating_mul(LAGE_BYTES))
}

/// Ein Schlüssel vor dem Kopieren: höchstens `compound-key-chars` × 4 Bytes.
fn schluessel_heben(n: usize, key: &str) -> Result<()> {
    let max = grenze_usize("compound-key-chars") * BYTES_JE_ZEICHEN;
    if key.len() > max {
        let gekuerzt = kuerzen(key, max);
        return Err(ungueltig(schritt_text(
            n,
            &gekuerzt,
            grund_text(&Grund::Schluessel),
        )));
    }
    Ok(())
}

fn blend_heben(n: usize, b: &BlendStep) -> Result<()> {
    schluessel_heben(n, &b.key)?;
    if b.edges.len() > grenze_usize("compound-edge-picks") {
        return Err(ungueltig(schritt_text(
            n,
            &b.key,
            grund_text(&Grund::ZuVieleKanten),
        )));
    }
    for e in &b.edges {
        schluessel_heben(n, &e.a.key)?;
        schluessel_heben(n, &e.b.key)?;
    }
    Ok(())
}

/// Die Grenzen vor dem Kopieren, in der Reihenfolge der Schritte.
fn heben_pruefen(r: &CompoundRecipe, props: &BodyProps, params: &[u8]) -> Result<()> {
    eigenschaften_heben(props, params)?;
    if r.steps.len() > grenze_usize("compound-steps") {
        return Err(ungueltig(grund_text(&Grund::ZuVieleSchritte)));
    }
    let max_punkte = grenze_usize("max-recipe-points");
    let max_kopien = grenze_usize("compound-copies");
    let mut punkte = 0usize;
    let mut lagen = 0usize;
    for (i, step) in r.steps.iter().enumerate() {
        let n = i + 1;
        match step {
            CompoundStep::Shape(s) => {
                schluessel_heben(n, &s.key)?;
                punkte = punkte.saturating_add(heben_punkte(profil_von(s)));
                if punkte > max_punkte {
                    return Err(ungueltig(t(
                        "koerper-punkte",
                        &[("max", &max_punkte.to_string())],
                    )));
                }
                if let Copies::At(l) = &s.copies {
                    lagen = lagen.saturating_add(l.len());
                    if lagen > max_kopien {
                        return Err(ungueltig(grund_text(&Grund::ZuVieleKopien)));
                    }
                }
            }
            CompoundStep::Fillet(b) | CompoundStep::Chamfer(b) => blend_heben(n, b)?,
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------------------------
// Bauen: die Prüfungen des Programms nach dem Heben.

/// Punkte der Profile aller Schritte, wie der Kern sie zählt (Linie 2, Bogen 1, Polylinie je
/// Linie zwei: `n − 1` Linien).
fn bau_punkte(r: &CompoundRecipe) -> usize {
    let schleife = |l: &[Segment]| {
        l.iter().fold(0usize, |n, s| {
            n.saturating_add(match s {
                Segment::Line(_) => 2,
                Segment::Arc(_) => 1,
                Segment::Polyline(p) => p.len().saturating_sub(1).saturating_mul(2),
            })
        })
    };
    r.steps.iter().fold(0usize, |n, s| match s {
        CompoundStep::Shape(s) => {
            let p = profil_von(s);
            p.holes
                .iter()
                .fold(n.saturating_add(schleife(&p.outer)), |n, h| {
                    n.saturating_add(schleife(h))
                })
        }
        _ => n,
    })
}

fn kopien_im_bereich(c: &Copies) -> bool {
    match c {
        Copies::Once => true,
        Copies::Grid(g) => im_bereich(g.step_1) && im_bereich(g.step_2),
        Copies::At(l) => l.iter().all(|p| endlich_im_bereich(*p)),
    }
}

/// Liegen alle Zahlen des Schritts im Bereich (`step_in_range` des Programms)?
fn schritt_im_bereich(step: &CompoundStep) -> bool {
    match step {
        CompoundStep::Shape(s) => {
            let form = match &s.shape {
                Shape::Extrude(e) => {
                    endlich_im_bereich(e.base.plane.origin)
                        && profil_im_bereich(&e.base.profile)
                        && im_bereich(e.base.depth)
                        && im_bereich(e.taper)
                }
                Shape::Revolve(d) => {
                    let (x1, y1, x2, y2) = d.axis;
                    endlich_im_bereich(d.plane.origin)
                        && profil_im_bereich(&d.profile)
                        && [x1, y1, x2, y2].iter().all(|v| im_bereich(*v))
                        && im_bereich(d.angle)
                }
            };
            form && kopien_im_bereich(&s.copies)
        }
        CompoundStep::Fillet(b) | CompoundStep::Chamfer(b) => im_bereich(b.size),
    }
}

fn step_key(step: &CompoundStep) -> &str {
    match step {
        CompoundStep::Shape(s) => &s.key,
        CompoundStep::Fillet(b) | CompoundStep::Chamfer(b) => &b.key,
    }
}

/// Alles nach dem Heben bis zum Bau: Ebene und Profil, Zahlenbereich, Aufbau, Punkte, Konturen.
fn anleitung_pruefen(r: &CompoundRecipe) -> Result<()> {
    // Ebene und Profil jedes Formteils zuerst (`compound_from_wit`), noch vor jedem Aufbaufehler.
    let mut schleifen: Vec<Vec<Enden>> = Vec::new();
    for (i, step) in r.steps.iter().enumerate() {
        let CompoundStep::Shape(s) = step else {
            continue;
        };
        let n = i + 1;
        let plane = match &s.shape {
            Shape::Extrude(e) => &e.base.plane,
            Shape::Revolve(d) => &d.plane,
        };
        ebene_pruefen(plane).map_err(|e| im_schritt(n, &s.key, e))?;
        schleifen.push(profil_pruefen(profil_von(s)).map_err(|e| im_schritt(n, &s.key, e))?);
    }
    // Zahlenbereich: der erste Schritt außerhalb.
    if let Some(i) = r.steps.iter().position(|s| !schritt_im_bereich(s)) {
        return Err(ungueltig(schritt_text(
            i + 1,
            step_key(&r.steps[i]),
            t("koerper-bereich", &[]),
        )));
    }
    aufbau_pruefen(&fakten(r)).map_err(|f| ungueltig(f.text()))?;
    let max_punkte = grenze_usize("max-recipe-points");
    if bau_punkte(r) > max_punkte {
        return Err(ungueltig(t(
            "koerper-punkte",
            &[("max", &max_punkte.to_string())],
        )));
    }
    let mut schleifen = schleifen.iter();
    for (i, step) in r.steps.iter().enumerate() {
        let CompoundStep::Shape(s) = step else {
            continue;
        };
        let Some(sch) = schleifen.next() else { break };
        geschlossen_pruefen(sch).map_err(|e| im_schritt(i + 1, &s.key, e))?;
    }
    Ok(())
}

// ---------------------------------------------------------------------------------------------
// Einfügen und Ersetzen.

impl Zustand {
    /// Alle Prüfungen eines Verbund-Körpers bis zum Bau; liefert Hülle und Volumen, wenn der
    /// Test-Host gebaut hat (Merkmal `kern`).
    fn verbund_pruefen(&self, r: &CompoundRecipe, props: &BodyProps) -> Result<Option<Huelle>> {
        eigenschaften_pruefen(props)?;
        anleitung_pruefen(r)?;
        bauen(r)
    }

    pub(crate) fn verbund_einfuegen(
        &mut self,
        recipe: &CompoundRecipe,
        props: &BodyProps,
        params: &[u8],
    ) -> Result<u64> {
        let bytes = budget(recipe, params);
        self.koerper_vorab(params.len(), bytes)?;
        heben_pruefen(recipe, props, params)?;
        self.koerper_platz()?;
        let huelle = self.verbund_pruefen(recipe, props)?;
        let Some(d) = self.dokument.as_mut() else {
            return Err(t("kein-dokument", &[]));
        };
        let id = d.modell.neue_id();
        let h = huelle.unwrap_or(Huelle {
            min: (0.0, 0.0, 0.0),
            max: (0.0, 0.0, 0.0),
            volume: None,
        });
        let k = Koerper {
            id,
            owner: Some(self.plugin_id.clone()),
            recipe: None,
            compound: Some(recipe.clone()),
            props: props.clone(),
            params: params.to_vec(),
            min: h.min,
            max: h.max,
            volume: h.volume,
        };
        self.koerper_merken(Op::Einfuegen(k), bytes);
        Ok(id)
    }

    pub(crate) fn verbund_ersetzen(
        &mut self,
        body: u64,
        recipe: &CompoundRecipe,
        props: &BodyProps,
        params: &[u8],
    ) -> Result<()> {
        let bytes = budget(recipe, params);
        self.koerper_vorab(params.len(), bytes)?;
        heben_pruefen(recipe, props, params)?;
        self.koerper_platz()?;
        self.koerper_ziel(body)?;
        let huelle = self.verbund_pruefen(recipe, props)?;
        let op = Op::Ersetzen {
            id: body,
            recipe: None,
            compound: Some(recipe.clone()),
            huelle,
            props: props.clone(),
            params: params.to_vec(),
        };
        self.koerper_merken(op, bytes);
        Ok(())
    }
}

/// Ohne das Merkmal `kern` wird nicht gebaut.
#[cfg(not(feature = "kern"))]
fn bauen(_r: &CompoundRecipe) -> Result<Option<Huelle>> {
    Ok(None)
}

#[cfg(feature = "kern")]
fn bauen(r: &CompoundRecipe) -> Result<Option<Huelle>> {
    kern::bauen(r)
}

#[cfg(feature = "kern")]
mod kern;
