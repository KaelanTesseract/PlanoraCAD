//! Körper des Plug-ins im Test-Host (`bodies.*`) in der Reihenfolge der Prüfungen des Programms.
//!
//! `insert` und `replace`:
//! 1. schreibender Aufruf, Recht `model-write`, ein offener Schritt (`no-transaction`), `params`
//!    höchstens `max-body-params` (`params-too-large`), Byte-Budget des Schritts
//!    (`step-too-large`);
//! 2. vor dem Kopieren: Texte der Eigenschaften (je Zeichen 4 Bytes), Profilpunkte
//!    (`max-recipe-points`), STEP- und Netzdaten (`max-bytes`), sonst `invalid-recipe: …`;
//! 3. höchstens `max-body-ops` Änderungen je Schritt (`too-many-bodies`); bei `replace` das
//!    Ziel (`unknown-body`, `not-owner`);
//! 4. die Bauanleitung ohne Kern: Name nicht leer, Längen in Zeichen, Ebene, Segmente und Lücken
//!    des Profils, starre Lage, Netz, Wertebereich (höchstens 2e9), Tiefe und Achse länger als
//!    die Toleranz (1e-6 mm), Winkel größer als 0 und höchstens 360 Grad, geschlossene Kontur,
//!    Netz im Bereich ±1e9; was das Programm noch nicht baut, ist `unsupported: …`.
//!
//! Die Änderungen gelten mit `commit` als ein Schritt (Rückgängig stellt die Körper wieder her).
//! Ein eingefügter Körper hat eine Nullhülle und kein Volumen, bis der Test sie setzt.
//!
//! `insert-compound` und `replace-compound` (Verbund-Anleitung) stehen in `verbund.rs`; mit dem
//! Merkmal `kern` baut der Test-Host den Körper und setzt Volumen und Hülle selbst.

use super::texte::t;
use super::{TestHost, Zustand, grenze_usize, kennung};
use crate::Result;
use crate::text::with_text;
use crate::types::{
    BodyInfo, BodyProps, BodyRecipe, CompoundRecipe, Placement, Pose, Profile, Right, Segment,
};

/// Bytes je Zeichen in den Texten der Eigenschaften (vor dem Kopieren gezählt).
const BYTES_JE_ZEICHEN: usize = 4;
/// Bytes je Punkt (drei `f32`) und je Index (`u32`) eines Netzes.
const NETZ_PUNKT: usize = 12;
const NETZ_INDEX: usize = 4;
/// Bytes je Profilpunkt im Budget des Schritts (zwei `f64`).
const PROFIL_PUNKT: usize = 16;
/// Toleranz der starren Lage und der senkrechten Ebene (wie im Programm).
const LAGE_EPS: f64 = 1e-6;
/// Bis hierhin unter 360 Grad gilt eine Drehung als voll.
const VOLLE_DREHUNG_EPS: f64 = 1e-9;
/// Die lineare Toleranz des Kerns im Programm (mm): Tiefe, Achsenlänge, geschlossene Kontur.
const TOLERANZ_MM: f64 = 1e-6;
/// Größte Lücke zwischen zwei Segmenten eines Profils (mm, wie im Programm).
const LUECKE_MM: f64 = 1e-6;
/// Größter Betrag einer Koordinate im Programm (`MAX_COORD`, mm); die Zahlen einer Bauanleitung
/// dürfen höchstens doppelt so groß sein.
const MAX_KOORDINATE: f64 = 1e9;

/// Ein Körper im Modell: vom Plug-in (Bauanleitung, Werte) oder vom Test (ohne Bauanleitung).
#[derive(Clone)]
pub(crate) struct Koerper {
    pub(crate) id: u64,
    pub(crate) owner: Option<String>,
    pub(crate) recipe: Option<BodyRecipe>,
    /// Die Verbund-Anleitung (statt `recipe`), wenn der Körper mit `insert-compound` kam.
    pub(crate) compound: Option<CompoundRecipe>,
    pub(crate) props: BodyProps,
    pub(crate) params: Vec<u8>,
    pub(crate) min: (f64, f64, f64),
    pub(crate) max: (f64, f64, f64),
    pub(crate) volume: Option<f64>,
}

impl Koerper {
    pub(crate) fn info(&self) -> BodyInfo {
        BodyInfo {
            id: self.id,
            name: self.props.name.clone(),
            owner: self.owner.clone(),
            min: self.min,
            max: self.max,
            volume: self.volume,
        }
    }
}

/// Hülle und Volumen, die der Test-Host für einen gebauten Körper setzt (Merkmal `kern`).
#[derive(Clone, Copy)]
pub(crate) struct Huelle {
    pub(crate) min: (f64, f64, f64),
    pub(crate) max: (f64, f64, f64),
    pub(crate) volume: Option<f64>,
}

/// Eine Änderung an den Körpern im offenen Schritt.
pub(crate) enum Op {
    Einfuegen(Koerper),
    Ersetzen {
        id: u64,
        /// Genau eine der beiden Anleitungen ist gesetzt.
        recipe: Option<BodyRecipe>,
        compound: Option<CompoundRecipe>,
        /// Nur gesetzt, wenn der Test-Host den Körper gebaut hat; sonst bleibt die Hülle.
        huelle: Option<Huelle>,
        props: BodyProps,
        params: Vec<u8>,
    },
    Entfernen(u64),
}

/// Ein Körper für den Test ([`TestHost::bodies`]).
///
/// Ein Körper aus [`TestHost::add_body`] hat keine Bauanleitung; `recipe` ist dann ein leerer
/// STEP-Platzhalter (keine Bytes, Lage ohne Drehung).
#[derive(Clone, Debug)]
pub struct TestBody {
    pub id: u64,
    pub owner: Option<String>,
    pub recipe: BodyRecipe,
    /// Die Verbund-Anleitung, wenn der Körper mit `bodies::insert_compound` oder
    /// `bodies::replace_compound` kam (dann ist `recipe` der leere STEP-Platzhalter).
    pub compound: Option<CompoundRecipe>,
    pub props: BodyProps,
    pub params: Vec<u8>,
}

/// Die Lage ohne Drehung und Verschiebung.
fn keine_lage() -> Pose {
    Pose {
        r0: (1.0, 0.0, 0.0, 0.0),
        r1: (0.0, 1.0, 0.0, 0.0),
        r2: (0.0, 0.0, 1.0, 0.0),
    }
}

/// `invalid-recipe: <text>`.
pub(super) fn ungueltig(text: String) -> String {
    with_text(kennung("invalid-recipe"), &text)
}

/// `unsupported: <text>`.
pub(super) fn nicht_gebaut(text: String) -> String {
    with_text(kennung("unsupported"), &text)
}

/// Punkte eines Profils wie im Programm (Linie 2, Bogen 1, Polylinie je Punkt).
pub(super) fn profil_punkte(p: &Profile) -> usize {
    std::iter::once(&p.outer)
        .chain(&p.holes)
        .flatten()
        .map(|s| match s {
            Segment::Line(_) => 2,
            Segment::Arc(_) => 1,
            Segment::Polyline(pts) => pts.len(),
        })
        .fold(0usize, usize::saturating_add)
}

/// Bytes, die eine Körper-Änderung im Schritt hält (Budget `max-step-body-bytes`).
fn budget(recipe: &BodyRecipe, params: &[u8]) -> usize {
    let daten = match recipe {
        BodyRecipe::Extrude(e) => profil_punkte(&e.profile).saturating_mul(PROFIL_PUNKT),
        BodyRecipe::Revolve(d) => profil_punkte(&d.profile).saturating_mul(PROFIL_PUNKT),
        BodyRecipe::Step(s) => s.bytes.len(),
        BodyRecipe::Mesh(m) => netz_bytes(m.points.len(), m.indices.len()),
    };
    params.len().saturating_add(daten)
}

fn netz_bytes(punkte: usize, indizes: usize) -> usize {
    punkte
        .saturating_mul(NETZ_PUNKT)
        .saturating_add(indizes.saturating_mul(NETZ_INDEX))
}

fn zu_lang(was: &str, max: usize) -> String {
    ungueltig(t(
        "koerper-zu-lang",
        &[("what", &t(was, &[])), ("max", &max.to_string())],
    ))
}

/// Die Grenzen vor dem Kopieren (im Programm beim Heben der Werte).
fn heben_pruefen(recipe: &BodyRecipe, props: &BodyProps, params: &[u8]) -> Result<()> {
    eigenschaften_heben(props, params)?;
    heben_anleitung(recipe)
}

/// `params` und die Texte der Eigenschaften vor dem Kopieren (gemeinsam für einfache und
/// Verbund-Körper).
pub(super) fn eigenschaften_heben(props: &BodyProps, params: &[u8]) -> Result<()> {
    if params.len() > grenze_usize("max-body-params") {
        return Err(kennung("params-too-large").to_string());
    }
    let texte = [
        (Some(&props.name), "koerper-name", "max-body-name-chars"),
        (
            props.folder.as_ref(),
            "koerper-ordner",
            "max-body-folder-chars",
        ),
        (
            props.note.as_ref(),
            "koerper-bemerkung",
            "max-body-note-chars",
        ),
    ];
    for (text, was, grenze) in texte {
        let max = grenze_usize(grenze);
        if text.is_some_and(|s| s.len() > max.saturating_mul(BYTES_JE_ZEICHEN)) {
            return Err(zu_lang(was, max));
        }
    }
    Ok(())
}

/// Die Daten der Anleitung vor dem Kopieren: Profilpunkte, STEP- und Netzdaten.
fn heben_anleitung(recipe: &BodyRecipe) -> Result<()> {
    let max_bytes = grenze_usize("max-bytes");
    let daten_gross = || {
        let mib = (max_bytes >> 20).to_string();
        ungueltig(t("daten-gross", &[("max", &mib)]))
    };
    match recipe {
        BodyRecipe::Extrude(e) => profil_grenze(&e.profile)?,
        BodyRecipe::Revolve(d) => profil_grenze(&d.profile)?,
        BodyRecipe::Step(s) if s.bytes.len() > max_bytes => return Err(daten_gross()),
        BodyRecipe::Mesh(m) if netz_bytes(m.points.len(), m.indices.len()) > max_bytes => {
            return Err(daten_gross());
        }
        _ => {}
    }
    Ok(())
}

fn profil_grenze(p: &Profile) -> Result<()> {
    let max = grenze_usize("max-recipe-points");
    if profil_punkte(p) > max {
        return Err(ungueltig(t("koerper-punkte", &[("max", &max.to_string())])));
    }
    Ok(())
}

/// Name, Ordner und Bemerkung in Zeichen (im Programm beim Anlegen).
pub(super) fn eigenschaften_pruefen(props: &BodyProps) -> Result<()> {
    if props.name.trim().is_empty() {
        return Err(ungueltig(t("koerper-name-leer", &[])));
    }
    let texte = [
        (Some(&props.name), "koerper-name", "max-body-name-chars"),
        (
            props.folder.as_ref(),
            "koerper-ordner",
            "max-body-folder-chars",
        ),
        (
            props.note.as_ref(),
            "koerper-bemerkung",
            "max-body-note-chars",
        ),
    ];
    for (text, was, grenze) in texte {
        let max = grenze_usize(grenze);
        if text.is_some_and(|s| s.chars().count() > max) {
            return Err(zu_lang(was, max));
        }
    }
    Ok(())
}

type V3 = (f64, f64, f64);

fn punkt(a: V3, b: V3) -> f64 {
    a.0 * b.0 + a.1 * b.1 + a.2 * b.2
}

fn kreuz(a: V3, b: V3) -> V3 {
    (
        a.1 * b.2 - a.2 * b.1,
        a.2 * b.0 - a.0 * b.2,
        a.0 * b.1 - a.1 * b.0,
    )
}

fn endlich(v: V3) -> bool {
    v.0.is_finite() && v.1.is_finite() && v.2.is_finite()
}

/// Die Ebene: endlich, x-Richtung und Normale nicht Länge 0 und senkrecht zueinander.
pub(super) fn ebene_pruefen(p: &Placement) -> Result<()> {
    let falsch = || ungueltig(t("koerper-ebene", &[]));
    if !(endlich(p.origin) && endlich(p.x_dir) && endlich(p.normal)) {
        return Err(falsch());
    }
    let (lx, lz) = (
        punkt(p.x_dir, p.x_dir).sqrt(),
        punkt(p.normal, p.normal).sqrt(),
    );
    if !(lx > 0.0 && lz > 0.0 && lx.is_finite() && lz.is_finite()) {
        return Err(falsch());
    }
    if (punkt(p.x_dir, p.normal) / (lx * lz)).abs() > LAGE_EPS {
        return Err(falsch());
    }
    Ok(())
}

/// Eine starre Lage: endlich, ohne Maßstab, Scherung und Spiegelung.
fn lage_pruefen(p: &Pose) -> Result<()> {
    let zeilen = [p.r0, p.r1, p.r2];
    if !zeilen
        .iter()
        .all(|r| r.0.is_finite() && r.1.is_finite() && r.2.is_finite() && r.3.is_finite())
    {
        return Err(ungueltig(t("lage-nan", &[])));
    }
    let x = (p.r0.0, p.r1.0, p.r2.0);
    let y = (p.r0.1, p.r1.1, p.r2.1);
    let z = (p.r0.2, p.r1.2, p.r2.2);
    let einheit = |v: V3| (punkt(v, v).sqrt() - 1.0).abs() <= LAGE_EPS;
    if !(einheit(x) && einheit(y) && einheit(z)) {
        return Err(ungueltig(t("lage-skala", &[])));
    }
    if punkt(x, y).abs() > LAGE_EPS || punkt(x, z).abs() > LAGE_EPS || punkt(y, z).abs() > LAGE_EPS
    {
        return Err(ungueltig(t("lage-scherung", &[])));
    }
    if punkt(kreuz(x, y), z) < 0.0 {
        return Err(ungueltig(t("lage-spiegel", &[])));
    }
    Ok(())
}

/// Anfang und Ende (eines Segments oder einer Schleife).
pub(super) type Enden = ((f64, f64), (f64, f64));

/// Anfang und Ende eines Segments; ungültig (Radius, zu wenige oder nicht endliche Punkte) ist
/// `invalid-recipe` wie im Programm (`plugin_bodies::ends`).
fn enden(s: &Segment) -> Result<Enden> {
    let falsch = || ungueltig(t("koerper-segment", &[]));
    let (a, b) = match s {
        Segment::Line((x1, y1, x2, y2)) => ((*x1, *y1), (*x2, *y2)),
        Segment::Arc((cx, cy, r, a0, a1, _)) => {
            if !(r.is_finite() && *r > 0.0) {
                return Err(falsch());
            }
            let bei = |grad: f64| {
                let w = grad.to_radians();
                (cx + r * w.cos(), cy + r * w.sin())
            };
            (bei(*a0), bei(*a1))
        }
        Segment::Polyline(p) => match (p.first(), p.last()) {
            (Some(a), Some(b)) if p.len() >= 2 => (*a, *b),
            _ => return Err(falsch()),
        },
    };
    let endlich2 = |p: (f64, f64)| p.0.is_finite() && p.1.is_finite();
    if endlich2(a) && endlich2(b) {
        Ok((a, b))
    } else {
        Err(falsch())
    }
}

pub(super) fn abstand2(a: (f64, f64), b: (f64, f64)) -> f64 {
    ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt()
}

/// Eine Schleife wie `loop_from_wit`: nicht leer, Segmente gültig, Lücken höchstens
/// [`LUECKE_MM`]. Gibt Anfang und Ende der Schleife zurück.
fn schleife_pruefen(segmente: &[Segment]) -> Result<Enden> {
    let Some(erstes) = segmente.first() else {
        return Err(ungueltig(t("koerper-segment", &[])));
    };
    let start = enden(erstes)?.0;
    let mut bei = start;
    for s in segmente {
        let (a, b) = enden(s)?;
        if abstand2(a, bei) > LUECKE_MM {
            return Err(ungueltig(t("koerper-luecke", &[])));
        }
        bei = b;
    }
    Ok((start, bei))
}

/// Alle Schleifen eines Profils; das Ergebnis sind Anfang und Ende je Schleife.
pub(super) fn profil_pruefen(p: &Profile) -> Result<Vec<Enden>> {
    std::iter::once(&p.outer)
        .chain(&p.holes)
        .map(|l| schleife_pruefen(l))
        .collect()
}

/// Liegt `x` im Wertebereich der Bauanleitung (`check_recipe_range`: höchstens `2 · MAX_COORD`)?
pub(super) fn im_bereich(x: f64) -> bool {
    x.abs() <= 2.0 * MAX_KOORDINATE
}

/// Die Zahlen eines Profils, wie das Programm sie nach dem Heben hält (Anfang, Linienenden,
/// Bogenmitten, Polylinienpunkte nach dem ersten).
pub(super) fn profil_im_bereich(p: &Profile) -> bool {
    let v2 = |a: f64, b: f64| im_bereich(a) && im_bereich(b);
    std::iter::once(&p.outer).chain(&p.holes).all(|l| {
        let start_ok = l
            .first()
            .and_then(|s| enden(s).ok())
            .is_none_or(|(a, _)| v2(a.0, a.1));
        start_ok
            && l.iter().all(|s| match s {
                Segment::Line((_, _, x2, y2)) => v2(*x2, *y2),
                Segment::Arc((cx, cy, ..)) => v2(*cx, *cy),
                Segment::Polyline(pts) => pts.iter().skip(1).all(|q| v2(q.0, q.1)),
            })
    })
}

/// Der Wertebereich (`feature-plugin-body-range`).
fn bereich_pruefen(ok: bool) -> Result<()> {
    if ok {
        Ok(())
    } else {
        Err(ungueltig(t("koerper-bereich", &[])))
    }
}

/// Die Kontur jeder Schleife ist geschlossen (Ende am Anfang, Toleranz [`TOLERANZ_MM`]).
pub(super) fn geschlossen_pruefen(schleifen: &[Enden]) -> Result<()> {
    if schleifen
        .iter()
        .all(|(start, ende)| abstand2(*start, *ende) <= TOLERANZ_MM)
    {
        Ok(())
    } else {
        Err(ungueltig(t("koerper-offen", &[])))
    }
}

/// Das Netz wie `ExchangeMesh::validate`: Dreiecke vorhanden, Punktnummern ein Vielfaches von
/// drei und vorhanden, Punkte endlich. (Die Grenzen der Dreiecke und Punkte liegen hinter
/// `max-bytes` und sind darum nie erreichbar.)
fn netz_pruefen(m: &crate::types::MeshRecipe) -> Result<()> {
    if m.indices.is_empty() {
        return Err(ungueltig(t("netz-leer", &[])));
    }
    if !m.indices.len().is_multiple_of(3) {
        return Err(ungueltig(t("netz-drei", &[])));
    }
    if m.indices.iter().any(|&i| i as usize >= m.points.len()) {
        return Err(ungueltig(t("netz-punkt-fehlt", &[])));
    }
    if !m
        .points
        .iter()
        .all(|p| p.0.is_finite() && p.1.is_finite() && p.2.is_finite())
    {
        return Err(ungueltig(t("netz-nicht-endlich", &[])));
    }
    Ok(())
}

/// Alle Punkte des Netzes liegen nach der Lage im Bereich ±`MAX_COORD` (`check_mesh_extent`).
fn netz_ausdehnung(m: &crate::types::MeshRecipe) -> Result<()> {
    let zeile = |r: (f64, f64, f64, f64), p: (f32, f32, f32)| {
        r.0 * f64::from(p.0) + r.1 * f64::from(p.1) + r.2 * f64::from(p.2) + r.3
    };
    let drin = |v: f64| v.is_finite() && v.abs() <= MAX_KOORDINATE;
    let ok = m.points.iter().all(|p| {
        drin(zeile(m.pose.r0, *p)) && drin(zeile(m.pose.r1, *p)) && drin(zeile(m.pose.r2, *p))
    });
    if ok {
        Ok(())
    } else {
        Err(ungueltig(t("netz-ausserhalb", &[])))
    }
}

/// Die Bauanleitung in der Reihenfolge des Programms, soweit sie ohne Kern prüfbar ist: erst
/// beim Heben (Ebene, Profil, Lage, Netz), dann beim Bauen (Wertebereich, Tiefe, Winkel, Achse,
/// geschlossene Kontur, was der Kern noch nicht kann).
fn anleitung_pruefen(recipe: &BodyRecipe) -> Result<()> {
    match recipe {
        BodyRecipe::Extrude(e) => {
            ebene_pruefen(&e.plane)?;
            let schleifen = profil_pruefen(&e.profile)?;
            bereich_pruefen(
                endlich_im_bereich(e.plane.origin)
                    && profil_im_bereich(&e.profile)
                    && im_bereich(e.depth),
            )?;
            if !(e.depth.is_finite() && e.depth > TOLERANZ_MM) {
                return Err(ungueltig(t(
                    "koerper-tiefe",
                    &[("depth", &e.depth.to_string())],
                )));
            }
            geschlossen_pruefen(&schleifen)?;
            extrusion_ausdehnung(e)?;
        }
        BodyRecipe::Revolve(d) => {
            ebene_pruefen(&d.plane)?;
            let schleifen = profil_pruefen(&d.profile)?;
            let (x1, y1, x2, y2) = d.axis;
            bereich_pruefen(
                endlich_im_bereich(d.plane.origin)
                    && profil_im_bereich(&d.profile)
                    && [x1, y1, x2, y2].iter().all(|v| im_bereich(*v))
                    && im_bereich(d.angle),
            )?;
            let w = d.angle;
            if !(w.is_finite() && w > 0.0 && w <= 360.0) {
                return Err(ungueltig(t("koerper-winkel", &[("angle", &w.to_string())])));
            }
            let achse_ok = [x1, y1, x2, y2].iter().all(|v| v.is_finite())
                && abstand2((x1, y1), (x2, y2)) > TOLERANZ_MM;
            if !achse_ok {
                return Err(ungueltig(t("koerper-achse", &[])));
            }
            geschlossen_pruefen(&schleifen)?;
            // Was der Kern des Programms noch nicht kann.
            if !d.profile.holes.is_empty() {
                return Err(nicht_gebaut(t("koerper-loch", &[])));
            }
            if 360.0 - w > VOLLE_DREHUNG_EPS {
                return Err(nicht_gebaut(t("koerper-teilweise", &[])));
            }
        }
        BodyRecipe::Step(s) => {
            lage_pruefen(&s.pose)?;
            bereich_pruefen(verschiebung_im_bereich(&s.pose))?;
        }
        BodyRecipe::Mesh(m) => {
            lage_pruefen(&m.pose)?;
            netz_pruefen(m)?;
            bereich_pruefen(verschiebung_im_bereich(&m.pose))?;
            netz_ausdehnung(m)?;
        }
    }
    Ok(())
}

/// Die Ecken des extrudierten Körpers (Enden der Segmente auf beiden Deckeln) liegen im
/// Bereich ±`MAX_COORD` (`check_extent`; ein Bogen hat nur an seinen Enden Ecken).
fn extrusion_ausdehnung(e: &crate::types::ExtrudeRecipe) -> Result<()> {
    use crate::types::ExtrudeDirection;
    let norm = |v: V3| {
        let l = punkt(v, v).sqrt();
        (v.0 / l, v.1 / l, v.2 / l)
    };
    let (x, z) = (norm(e.plane.x_dir), norm(e.plane.normal));
    let y = kreuz(z, x);
    let (von, bis) = match e.direction {
        ExtrudeDirection::OneSide => (0.0, e.depth),
        ExtrudeDirection::Symmetric => (-e.depth / 2.0, e.depth / 2.0),
        ExtrudeDirection::Reverse => (-e.depth, 0.0),
    };
    let o = e.plane.origin;
    let welt = |p: (f64, f64), h: f64| {
        (
            o.0 + x.0 * p.0 + y.0 * p.1 + z.0 * h,
            o.1 + x.1 * p.0 + y.1 * p.1 + z.1 * h,
            o.2 + x.2 * p.0 + y.2 * p.1 + z.2 * h,
        )
    };
    let drin = |v: V3| {
        [v.0, v.1, v.2]
            .iter()
            .all(|c| c.is_finite() && c.abs() <= MAX_KOORDINATE)
    };
    let ok = std::iter::once(&e.profile.outer)
        .chain(&e.profile.holes)
        .flatten()
        .filter_map(|s| enden(s).ok())
        .all(|(a, b)| {
            [a, b]
                .iter()
                .all(|p| drin(welt(*p, von)) && drin(welt(*p, bis)))
        });
    if ok {
        Ok(())
    } else {
        Err(ungueltig(t("koerper-ausserhalb", &[])))
    }
}

pub(super) fn endlich_im_bereich(v: V3) -> bool {
    im_bereich(v.0) && im_bereich(v.1) && im_bereich(v.2)
}

fn verschiebung_im_bereich(p: &Pose) -> bool {
    endlich_im_bereich((p.r0.3, p.r1.3, p.r2.3))
}

impl Zustand {
    /// Die Prüfung vor dem Heben: Aufruf, Recht, Schritt, `params` und Budget des Schritts.
    pub(super) fn koerper_vorab(&self, params: usize, bytes: usize) -> Result<()> {
        self.schreibbar()?;
        self.recht_noetig(Right::ModelWrite)?;
        let Some(tr) = &self.transaktion else {
            return Err(kennung("no-transaction").to_string());
        };
        if params > grenze_usize("max-body-params") {
            return Err(kennung("params-too-large").to_string());
        }
        if tr.koerper_bytes.saturating_add(bytes) > grenze_usize("max-step-body-bytes") {
            return Err(kennung("step-too-large").to_string());
        }
        Ok(())
    }

    /// Platz für eine weitere Änderung im Schritt (`too-many-bodies`).
    pub(super) fn koerper_platz(&self) -> Result<()> {
        self.dienste_noetig()?;
        let Some(tr) = &self.transaktion else {
            return Err(kennung("no-transaction").to_string());
        };
        if tr.koerper.len() >= grenze_usize("max-body-ops") {
            return Err(kennung("too-many-bodies").to_string());
        }
        Ok(())
    }

    /// Darf das Plug-in `body` ersetzen oder entfernen? Ein Körper aus demselben Schritt ja;
    /// sonst muss er ein Plug-in-Körper des Dokuments sein und diesem Plug-in gehören.
    pub(super) fn koerper_ziel(&self, body: u64) -> Result<()> {
        let ops = self
            .transaktion
            .as_ref()
            .map_or(&[][..], |t| &t.koerper[..]);
        let mut eingefuegt = false;
        for op in ops {
            match op {
                Op::Entfernen(id) if *id == body => {
                    return Err(kennung("unknown-body").to_string());
                }
                Op::Einfuegen(k) if k.id == body => eingefuegt = true,
                _ => {}
            }
        }
        if eingefuegt {
            return Ok(());
        }
        let k = self
            .dokument
            .as_ref()
            .and_then(|d| d.modell.koerper(body))
            .filter(|k| k.owner.is_some())
            .ok_or_else(|| kennung("unknown-body").to_string())?;
        if k.owner.as_deref() != Some(self.plugin_id.as_str()) {
            return Err(kennung("not-owner").to_string());
        }
        Ok(())
    }

    /// Hängt eine Änderung an den Schritt (die Prüfungen sind durch).
    pub(super) fn koerper_merken(&mut self, op: Op, bytes: usize) {
        if let Some(tr) = self.transaktion.as_mut() {
            tr.koerper.push(op);
            tr.koerper_bytes = tr.koerper_bytes.saturating_add(bytes);
        }
    }

    pub(crate) fn koerper_einfuegen(
        &mut self,
        recipe: &BodyRecipe,
        props: &BodyProps,
        params: &[u8],
    ) -> Result<u64> {
        let bytes = budget(recipe, params);
        self.koerper_vorab(params.len(), bytes)?;
        heben_pruefen(recipe, props, params)?;
        self.koerper_platz()?;
        eigenschaften_pruefen(props)?;
        anleitung_pruefen(recipe)?;
        let Some(d) = self.dokument.as_mut() else {
            return Err(t("kein-dokument", &[]));
        };
        let id = d.modell.neue_id();
        let k = Koerper {
            id,
            owner: Some(self.plugin_id.clone()),
            recipe: Some(recipe.clone()),
            compound: None,
            props: props.clone(),
            params: params.to_vec(),
            min: (0.0, 0.0, 0.0),
            max: (0.0, 0.0, 0.0),
            volume: None,
        };
        self.koerper_merken(Op::Einfuegen(k), bytes);
        Ok(id)
    }

    pub(crate) fn koerper_ersetzen(
        &mut self,
        body: u64,
        recipe: &BodyRecipe,
        props: &BodyProps,
        params: &[u8],
    ) -> Result<()> {
        let bytes = budget(recipe, params);
        self.koerper_vorab(params.len(), bytes)?;
        heben_pruefen(recipe, props, params)?;
        self.koerper_platz()?;
        self.koerper_ziel(body)?;
        eigenschaften_pruefen(props)?;
        anleitung_pruefen(recipe)?;
        let op = Op::Ersetzen {
            id: body,
            recipe: Some(recipe.clone()),
            compound: None,
            huelle: None,
            props: props.clone(),
            params: params.to_vec(),
        };
        self.koerper_merken(op, bytes);
        Ok(())
    }

    pub(crate) fn koerper_entfernen(&mut self, body: u64) -> Result<()> {
        self.koerper_vorab(0, 0)?;
        self.koerper_platz()?;
        self.koerper_ziel(body)?;
        self.koerper_merken(Op::Entfernen(body), 0);
        Ok(())
    }

    pub(crate) fn koerper_eigene(&self) -> Result<Vec<BodyInfo>> {
        // `own` schreibt nichts: auch in Lese-Aufrufen, nur mit dem Recht `model-write`.
        self.recht_noetig(Right::ModelWrite)?;
        self.dienste_noetig()?;
        let Some(d) = &self.dokument else {
            return Err(t("kein-dokument", &[]));
        };
        Ok(d.modell
            .koerper
            .iter()
            .filter(|k| k.owner.as_deref() == Some(self.plugin_id.as_str()))
            .map(Koerper::info)
            .collect())
    }
}

/// Wendet die Änderungen eines Schritts auf die Körper an.
pub(crate) fn anwenden(koerper: &mut Vec<Koerper>, ops: Vec<Op>) {
    for op in ops {
        match op {
            Op::Einfuegen(k) => koerper.push(k),
            Op::Ersetzen {
                id,
                recipe,
                compound,
                huelle,
                props,
                params,
            } => {
                if let Some(k) = koerper.iter_mut().find(|k| k.id == id) {
                    k.recipe = recipe;
                    k.compound = compound;
                    if let Some(h) = huelle {
                        (k.min, k.max, k.volume) = (h.min, h.max, h.volume);
                    }
                    k.props = props;
                    k.params = params;
                }
            }
            Op::Entfernen(id) => koerper.retain(|k| k.id != id),
        }
    }
}

impl TestHost {
    /// Legt im offenen Dokument einen Körper an, der nicht von diesem Plug-in stammt: `None`
    /// gehört dem Nutzer, `Some(id)` dem Plug-in `id` (mit der Kennung aus
    /// [`TestHost::with_plugin_id`] ist es ein eigener Körper). Hülle 0, ohne Volumen.
    pub fn add_body(&mut self, owner: Option<&str>, name: &str) -> u64 {
        let m = self.z_mut().test_modell();
        let id = m.neue_id();
        m.koerper.push(Koerper {
            id,
            owner: owner.map(str::to_string),
            recipe: None,
            compound: None,
            props: BodyProps {
                name: name.to_string(),
                color: None,
                folder: None,
                note: None,
            },
            params: Vec::new(),
            min: (0.0, 0.0, 0.0),
            max: (0.0, 0.0, 0.0),
            volume: None,
        });
        id
    }

    /// Die Körper des offenen Dokuments (ohne offenen Schritt).
    pub fn bodies(&self) -> Vec<TestBody> {
        let Some(d) = &self.z().dokument else {
            return Vec::new();
        };
        d.modell
            .koerper
            .iter()
            .map(|k| TestBody {
                id: k.id,
                owner: k.owner.clone(),
                recipe: k.recipe.clone().unwrap_or_else(|| {
                    BodyRecipe::Step(crate::types::StepRecipe {
                        bytes: Vec::new(),
                        pose: keine_lage(),
                    })
                }),
                compound: k.compound.clone(),
                props: k.props.clone(),
                params: k.params.clone(),
            })
            .collect()
    }

    /// Der Nutzer will den Körper `body` bearbeiten (Doppelklick): `on-edit-body` mit den
    /// gespeicherten Werten (`params`), ein schreibender Aufruf des Nutzers. Der Körper muss
    /// diesem Plug-in gehören.
    pub fn edit_body(&mut self, body: u64) -> Result<()> {
        self.gestartet_pruefen();
        let params = {
            let z = self.z();
            let Some(k) = z.dokument.as_ref().and_then(|d| d.modell.koerper(body)) else {
                return Err(t("koerper-fehlt", &[("id", &body.to_string())]));
            };
            if k.owner.as_deref() != Some(z.plugin_id.as_str()) {
                return Err(t("koerper-fremd", &[("id", &body.to_string())]));
            }
            k.params.clone()
        };
        let r = self.aufruf(super::NUTZER, |p| p.on_edit_body(body, params));
        self.zustellen();
        r
    }
}
