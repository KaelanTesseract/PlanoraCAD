//! Schnittkonturen: aus den Stücken des Kernel-Ebenenschnitts geschlossene Kanten und Regionen
//! (äußere Schleife mit Löchern), unabhängig vom Umlaufsinn der Stücke.

use crate::coarse::own_polyline;
use planora_kernel::boolean::{SectionError, section_by_plane};
use planora_kernel::{Curve, Face, Id, Solid, Surface};
use planora_math::{DVec2, DVec3, Frame, Tolerance};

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

/// Ketten die Stücke über ihre Endpunkte (`tol.linear`) zu geschlossenen Schleifen. Passt an
/// einer Stelle mehr als eine Fortsetzung (auch der Rückweg zum Anfang zählt), etwa bei zwei
/// Schleifen, die sich in einer Ecke berühren, wird nicht geraten: [`ContourError::NotClosed`].
fn chain(mut pieces: Vec<Seg>, tol: &Tolerance) -> Result<Vec<Vec<Seg>>, ContourError> {
    let near = |a: DVec3, b: DVec3| a.distance(b) <= tol.linear;
    let mut loops = Vec::new();
    while let Some(first) = pieces.pop() {
        let origin = start(&first);
        let mut tail = end(&first);
        let mut lp = vec![first];
        loop {
            let mut fits = pieces
                .iter()
                .enumerate()
                .filter(|(_, p)| near(start(p), tail) || near(end(p), tail))
                .map(|(i, _)| i);
            let next = fits.next();
            let closes = near(tail, origin);
            if usize::from(closes) + usize::from(next.is_some()) + fits.count() > 1 {
                return Err(ContourError::NotClosed);
            }
            if closes {
                break;
            }
            let (curve, t0, t1) = pieces.remove(next.ok_or(ContourError::NotClosed)?);
            let seg = if near(curve.point(t0), tail) {
                (curve, t0, t1)
            } else {
                (curve, t1, t0)
            };
            tail = end(&seg);
            lp.push(seg);
        }
        loops.push(lp);
    }
    Ok(loops)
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
    let (mut lo, mut hi) = (DVec3::splat(f64::MAX), DVec3::splat(f64::MIN));
    for (curve, t0, t1) in loops.iter().copied().flatten() {
        for k in 0..=8 {
            let p = curve.point(t0 + (t1 - t0) * f64::from(k) / 8.0);
            lo = lo.min(p);
            hi = hi.max(p);
        }
    }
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
pub fn section_contour(
    solid: &Solid,
    plane: &Frame,
    tol: &Tolerance,
) -> Result<SectionContour, ContourError> {
    let faces: Vec<Id<Face>> = solid
        .faces
        .iter()
        .map(|(id, _)| id)
        .filter(|&id| !face_in_plane(solid, id, plane, tol))
        .collect();
    let pieces =
        section_by_plane(solid, plane, Some(&faces), tol).map_err(ContourError::Section)?;
    contour_from_pieces(
        pieces.into_iter().map(|p| (p.curve, p.t0, p.t1)).collect(),
        plane,
        tol,
    )
}

/// Kanten und Regionen aus den Stücken eines Ebenenschnitts (in der Ebene `plane`, Umlaufsinn
/// beliebig). Stücke, die sich nicht eindeutig zu geschlossenen Schleifen ketten lassen, geben
/// [`ContourError::NotClosed`].
pub fn contour_from_pieces(
    pieces: Vec<Seg>,
    plane: &Frame,
    tol: &Tolerance,
) -> Result<SectionContour, ContourError> {
    let loops = chain(pieces, tol)?;
    let mut contour = SectionContour {
        frame: *plane,
        edges: loops.iter().flatten().cloned().collect(),
        regions: Vec::new(),
    };
    if loops.is_empty() {
        return Ok(contour);
    }

    // Enthaltensein: Elternring = kleinster Ring, der einen Punkt der Schleife enthält; gerade
    // Tiefe = Außenschleife, ihre direkten Kinder sind die Löcher.
    let sehne = chord(&loops.iter().map(Vec::as_slice).collect::<Vec<_>>(), tol);
    let rings: Vec<Vec<DVec2>> = loops.iter().map(|l| ring(l, plane, sehne)).collect();
    let areas: Vec<f64> = rings.iter().map(|r| area(r)).collect();
    // Ein Ring ohne Fläche (leer, ein Punkt, Hin und zurück) ist keine geschlossene Kontur.
    if rings
        .iter()
        .zip(&areas)
        .any(|(r, &a)| r.len() < 3 || a <= tol.linear * tol.linear)
    {
        return Err(ContourError::NotClosed);
    }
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
    /// Liegt `p` (senkrecht auf die Ebene `frame` projiziert) in der Region? Gerade-ungerade über
    /// alle Schleifen, also nicht in den Löchern. Punkte genau auf dem Rand sind nicht festgelegt.
    pub fn contains(&self, frame: &Frame, p: DVec3, tol: &Tolerance) -> bool {
        let sehne = chord(
            &self.loops.iter().map(Vec::as_slice).collect::<Vec<_>>(),
            tol,
        );
        let d = p - frame.origin;
        let q = DVec2::new(d.dot(frame.x), d.dot(frame.y));
        self.loops
            .iter()
            .filter(|lp| in_ring(&ring(lp, frame, sehne), q))
            .count()
            % 2
            == 1
    }
}
