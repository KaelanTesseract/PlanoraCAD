//! Schnittkonturen: aus den Stücken des Kernel-Ebenenschnitts geschlossene Kanten und Regionen
//! (äußere Schleife mit Löchern), unabhängig vom Umlaufsinn der Stücke.

use crate::coarse::{bounds, own_polyline};
use planora_kernel::boolean::{SectionError, section_by_plane_partial};
use planora_kernel::{Curve, Face, Id, NURBS_NODE_TOL, Solid, Surface};
use planora_math::{DVec2, DVec3, Frame, Tolerance};
use std::cell::Cell;
use std::sync::atomic::AtomicBool;

thread_local! {
    /// Aufrufe von `edge_paths` und `rings` in diesem Thread (nur für Tests).
    static POLYLINE_CALLS: Cell<usize> = const { Cell::new(0) };
}

/// Nur für Tests: Zahl der Aufrufe von `edge_paths` und `rings` im laufenden Thread.
#[doc(hidden)]
pub fn section_polylines_for_tests() -> usize {
    POLYLINE_CALLS.with(Cell::get)
}

fn count_polyline_call() {
    POLYLINE_CALLS.with(|c| c.set(c.get() + 1));
}

/// Kurvenstück wie in `Element::Curve`: Kurve und Parameterbereich (auch absteigend).
pub type Seg = (Curve, f64, f64);

/// Eine Fläche des Querschnitts: zuerst die Außenschleife, dann die Löcher (wie `Element::Profile`).
#[derive(Clone, Debug)]
pub struct SectionRegion {
    pub loops: Vec<Vec<Seg>>,
}

/// Alle Kanten und Regionen des Schnitts eines Körpers mit der Ebene `frame`.
#[derive(Clone, Debug)]
pub struct SectionContour {
    pub frame: Frame,
    pub edges: Vec<Seg>,
    pub regions: Vec<SectionRegion>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ContourError {
    /// Der Kernel kann die Ebene mit einer Fläche des Körpers nicht schneiden.
    Section(SectionError),
    /// Die Stücke ergeben keine geschlossenen Schleifen (Berührung, Rechenlücke).
    NotClosed,
    /// Die Rechnung wurde über das Abbruchflag beendet.
    Cancelled,
}

/// Kontur trotz fehlender Flächen: geschlossene Schleifen werden Regionen, offene Ketten nur
/// Kanten (`contour.edges` enthält beide). `missing` = Fehler der Flächen ohne Beitrag.
#[derive(Clone, Debug)]
pub struct PartialContour {
    pub contour: SectionContour,
    pub missing: Vec<SectionError>,
}

fn start(s: &Seg) -> DVec3 {
    s.0.point(s.1)
}

fn end(s: &Seg) -> DVec3 {
    s.0.point(s.2)
}

/// Liegt die Fläche ganz in der Ebene `plane`?
fn face_in_plane(solid: &Solid, face: Id<Face>, plane: &Frame, tol: &Tolerance) -> bool {
    match &solid.faces[face].surface {
        Surface::Plane { frame } => {
            frame.z.cross(plane.z).length() <= 1e-9
                && frame.z.dot(plane.origin - frame.origin).abs() <= tol.linear
        }
        _ => false,
    }
}

/// Schleifen und offene Ketten eines Schnitts: `(geschlossen, offen)`.
type Chains = (Vec<Vec<Seg>>, Vec<Vec<Seg>>);

/// Wie weit das Ende eines Stücks neben dem Anschluss liegen darf: `tol.linear`, bei NURBS-Stücken
/// die Knotentoleranz des Kernels für Freiform ([`NURBS_NODE_TOL`]). Der numerische
/// Schnittrechner (etwa am Torus in allgemeiner Lage) trifft die exakten Nachbarkanten nur so
/// genau. Zwei analytische Stücke behalten `tol.linear`: Ihre Enden teilt der Kernel exakt, auch
/// wenn er sie mit der weiteren Toleranz an einer Freiformkante sucht (gemessen um 1e-7).
fn gap(s: &Seg, tol: &Tolerance) -> f64 {
    match s.0 {
        Curve::Nurbs(_) => tol.linear.max(NURBS_NODE_TOL),
        _ => tol.linear,
    }
}

/// Ketten die Stücke über ihre Endpunkte (je Paar die größere [`gap`]) zu Schleifen und gibt
/// `(geschlossen, offen)` zurück. Streng (`lenient == false`): Passt an einer Stelle mehr als eine Fortsetzung
/// (auch der Rückweg zum Anfang zählt), etwa bei zwei Schleifen, die sich in einer Ecke berühren,
/// wird nicht geraten, und eine offene Kette ist [`ContourError::NotClosed`]. Nachsichtig: Was
/// sich nicht eindeutig schließt, bleibt als offene Kette (Stücke ohne Region) übrig.
fn chain(mut pieces: Vec<Seg>, tol: &Tolerance, lenient: bool) -> Result<Chains, ContourError> {
    let near = |a: DVec3, b: DVec3, g: f64| a.distance(b) <= g;
    let mut loops = Vec::new();
    let mut open = Vec::new();
    while let Some(first) = pieces.pop() {
        let origin = start(&first);
        let origin_gap = gap(&first, tol);
        let mut tail = end(&first);
        let mut tail_gap = origin_gap;
        let mut lp = vec![first];
        loop {
            let mut fits = pieces
                .iter()
                .enumerate()
                .filter(|(_, p)| {
                    let g = tail_gap.max(gap(p, tol));
                    near(start(p), tail, g) || near(end(p), tail, g)
                })
                .map(|(i, _)| i);
            let next = fits.next();
            let closes = near(tail, origin, tail_gap.max(origin_gap));
            let ambiguous = usize::from(closes) + usize::from(next.is_some()) + fits.count() > 1;
            if lenient {
                if ambiguous || (!closes && next.is_none()) {
                    open.push(lp);
                    break;
                }
            } else if ambiguous {
                return Err(ContourError::NotClosed);
            }
            if closes {
                loops.push(lp);
                break;
            }
            let (curve, t0, t1) = pieces.remove(next.ok_or(ContourError::NotClosed)?);
            // Die nähere Seite schließt an (bei weiter Toleranz könnten beide nahe sein).
            let seg = if curve.point(t0).distance(tail) <= curve.point(t1).distance(tail) {
                (curve, t0, t1)
            } else {
                (curve, t1, t0)
            };
            tail_gap = gap(&seg, tol);
            tail = end(&seg);
            lp.push(seg);
        }
    }
    Ok((loops, open))
}

/// Linienzug einer Schleife in Ebenenkoordinaten.
fn ring(lp: &[Seg], frame: &Frame, sehne: f64) -> Vec<DVec2> {
    let flat = |p: DVec3| {
        let d = p - frame.origin;
        DVec2::new(d.dot(frame.x), d.dot(frame.y))
    };
    let mut pts: Vec<DVec2> = Vec::new();
    for (curve, t0, t1) in lp {
        let poly = own_polyline(curve, *t0, *t1, sehne);
        pts.extend(
            poly.iter()
                .skip(usize::from(!pts.is_empty()))
                .map(|(_, p)| flat(*p)),
        );
    }
    pts
}

/// Sehnentoleranz der Linienzüge: klein gegen die Ausdehnung der Schleifen.
fn chord(loops: &[&[Seg]], tol: &Tolerance) -> f64 {
    let (lo, hi) = bounds(loops.iter().copied().flatten().flat_map(|(curve, t0, t1)| {
        (0..=8).map(move |k| curve.point(t0 + (t1 - t0) * f64::from(k) / 8.0))
    }));
    let extent = if hi.x >= lo.x {
        (hi - lo).length()
    } else {
        0.0
    };
    (extent * 1e-6).max(tol.linear)
}

/// Gerade-ungerade-Regel: liegt `q` im Inneren des Rings?
fn in_ring(ring: &[DVec2], q: DVec2) -> bool {
    let mut inside = false;
    for (i, a) in ring.iter().enumerate() {
        let b = ring[(i + 1) % ring.len()];
        if (a.y > q.y) != (b.y > q.y) && q.x < a.x + (q.y - a.y) / (b.y - a.y) * (b.x - a.x) {
            inside = !inside;
        }
    }
    inside
}

fn area(ring: &[DVec2]) -> f64 {
    let s: f64 = ring
        .iter()
        .enumerate()
        .map(|(i, a)| {
            let b = ring[(i + 1) % ring.len()];
            a.x * b.y - b.x * a.y
        })
        .sum();
    0.5 * s.abs()
}

/// Schnitt eines Körpers mit der Ebene `plane` (Flächen, die ganz in der Ebene liegen, werden
/// ausgelassen). Eine Ebene, die den Körper nicht trifft oder nur berührt, gibt leere Listen.
/// Kann der Kern eine Fläche nicht schneiden, ist das ein Fehler ([`section_contour_partial`]
/// liefert stattdessen, was sich rechnen lässt).
pub fn section_contour(
    solid: &Solid,
    plane: &Frame,
    tol: &Tolerance,
) -> Result<SectionContour, ContourError> {
    let partial = section_contour_partial(solid, plane, tol, None)?;
    match partial.missing.into_iter().next() {
        Some(err) => Err(ContourError::Section(err)),
        None => Ok(partial.contour),
    }
}

/// Wie [`section_contour`], aber Flächen, die der Kern nicht schneiden kann, brechen nicht ab:
/// sie stehen in `missing`. Geschlossene Schleifen werden Regionen, was sich nicht eindeutig
/// schließt, bleibt als Kante ohne Region. Ohne fehlende Flächen so streng wie `section_contour`.
/// `cancel` wird zwischen den Flächen gelesen ([`ContourError::Cancelled`]).
pub fn section_contour_partial(
    solid: &Solid,
    plane: &Frame,
    tol: &Tolerance,
    cancel: Option<&AtomicBool>,
) -> Result<PartialContour, ContourError> {
    let faces: Vec<Id<Face>> = solid
        .faces
        .iter()
        .map(|(id, _)| id)
        .filter(|&id| !face_in_plane(solid, id, plane, tol))
        .collect();
    let partial = section_by_plane_partial(solid, plane, Some(&faces), tol, cancel)
        .ok_or(ContourError::Cancelled)?;
    let lenient = !partial.failed.is_empty();
    let contour = build_contour(
        partial
            .pieces
            .into_iter()
            .map(|p| (p.curve, p.t0, p.t1))
            .collect(),
        plane,
        tol,
        lenient,
    )?;
    Ok(PartialContour {
        contour,
        missing: partial.failed,
    })
}

/// Kanten und Regionen aus den Stücken eines Ebenenschnitts (in der Ebene `plane`, Umlaufsinn
/// beliebig). Stücke, die sich nicht eindeutig zu geschlossenen Schleifen ketten lassen, geben
/// [`ContourError::NotClosed`].
pub fn contour_from_pieces(
    pieces: Vec<Seg>,
    plane: &Frame,
    tol: &Tolerance,
) -> Result<SectionContour, ContourError> {
    build_contour(pieces, plane, tol, false)
}

fn build_contour(
    pieces: Vec<Seg>,
    plane: &Frame,
    tol: &Tolerance,
    lenient: bool,
) -> Result<SectionContour, ContourError> {
    let (all_loops, mut open) = chain(pieces, tol, lenient)?;
    let mut contour = SectionContour {
        frame: *plane,
        edges: Vec::new(),
        regions: Vec::new(),
    };
    let sehne = chord(
        &all_loops.iter().map(Vec::as_slice).collect::<Vec<_>>(),
        tol,
    );
    // Ein Ring ohne Fläche (leer, ein Punkt, Hin und zurück) ist keine geschlossene Kontur; mit
    // fehlenden Flächen bleibt so eine Schleife eine Kante ohne Region.
    let mut loops = Vec::new();
    let mut rings: Vec<Vec<DVec2>> = Vec::new();
    let mut areas: Vec<f64> = Vec::new();
    for lp in all_loops {
        let r = ring(&lp, plane, sehne);
        let a = area(&r);
        if r.len() < 3 || a <= tol.linear * tol.linear {
            if !lenient {
                return Err(ContourError::NotClosed);
            }
            open.push(lp);
        } else {
            loops.push(lp);
            rings.push(r);
            areas.push(a);
        }
    }
    contour.edges = loops.iter().chain(&open).flatten().cloned().collect();
    if loops.is_empty() {
        return Ok(contour);
    }
    // Enthaltensein: Elternring = kleinster Ring, der einen Punkt der Schleife enthält; gerade
    // Tiefe = Außenschleife, ihre direkten Kinder sind die Löcher.
    let parent: Vec<Option<usize>> = (0..rings.len())
        .map(|i| {
            (0..rings.len())
                .filter(|&j| j != i && areas[j] > areas[i] && in_ring(&rings[j], rings[i][0]))
                .min_by(|&a, &b| areas[a].total_cmp(&areas[b]))
        })
        .collect();
    let depth = |mut i: usize| {
        let mut d = 0;
        while let Some(p) = parent[i] {
            d += 1;
            i = p;
        }
        d
    };
    for (i, lp) in loops.iter().enumerate() {
        if depth(i) % 2 == 0 {
            let mut region = vec![lp.clone()];
            region.extend(
                (0..loops.len())
                    .filter(|&j| parent[j] == Some(i))
                    .map(|j| loops[j].clone()),
            );
            contour.regions.push(SectionRegion { loops: region });
        }
    }
    Ok(contour)
}

impl SectionContour {
    /// Linienzüge aller Kanten (Sehnenabstand höchstens `sehne`), etwa zum Zeichnen.
    pub fn edge_paths(&self, sehne: f64) -> Vec<Vec<DVec3>> {
        count_polyline_call();
        self.edges
            .iter()
            .map(|(curve, t0, t1)| {
                own_polyline(curve, *t0, *t1, sehne)
                    .into_iter()
                    .map(|(_, p)| p)
                    .collect()
            })
            .collect()
    }
}

impl SectionRegion {
    /// Linienzüge aller Schleifen in Ebenenkoordinaten (dieselbe Sehne wie `contains`).
    pub fn rings(&self, frame: &Frame, tol: &Tolerance) -> Vec<Vec<DVec2>> {
        count_polyline_call();
        let sehne = chord(
            &self.loops.iter().map(Vec::as_slice).collect::<Vec<_>>(),
            tol,
        );
        self.loops.iter().map(|lp| ring(lp, frame, sehne)).collect()
    }

    /// Liegt `p` (senkrecht auf die Ebene `frame` projiziert) in der Region? Gerade-ungerade über
    /// alle Schleifen, also nicht in den Löchern. Punkte genau auf dem Rand sind nicht festgelegt.
    pub fn contains(&self, frame: &Frame, p: DVec3, tol: &Tolerance) -> bool {
        rings_contain(&self.rings(frame, tol), frame, p)
    }
}

/// Gerade-ungerade über vorab gerechnete Ringe (wie [`SectionRegion::contains`]).
pub fn rings_contain(rings: &[Vec<DVec2>], frame: &Frame, p: DVec3) -> bool {
    let d = p - frame.origin;
    let q = DVec2::new(d.dot(frame.x), d.dot(frame.y));
    rings.iter().filter(|r| in_ring(r, q)).count() % 2 == 1
}
