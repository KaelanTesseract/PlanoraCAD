//! Grobstufe des kürzesten Abstands: eigenes Grobnetz beider Elemente, jedes Stück mit einer
//! Abweichung, um die die echte Geometrie höchstens vom Stück abweicht (daraus die untere
//! Schranke), und Hüllboxen-Bäume für Verzweigen und Abschneiden: je Seite einer über die
//! Gruppen (Flächen mit ihrem sicheren Quader) und je Gruppe einer über ihre Stücke. Das Grobnetz
//! entsteht je Fläche ([`tessellate_face`]) und erst, wenn die Suche die Fläche braucht.

use crate::exact::{FaceCtx, point_to_triangle, surface_foot};
use crate::face_bounds::face_box;
use crate::region::Region;
use crate::{Cancel, Element, MeasureError};
use planora_kernel::{Curve, Edge, Face, Id, NurbsSurfaceData, Solid, Surface};
use planora_math::{DVec3, Frame};
use planora_mesh::{Discretizer, Mesh, tessellate_face};
use rayon::prelude::*;
use std::cell::OnceCell;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicUsize, Ordering as AtomicOrdering};
use std::sync::{Arc, Mutex, PoisonError, Weak};

/// Ein Stück echter Geometrie, auf das die genaue Stufe ihre Lote fällt.
pub(crate) enum Feature<'a> {
    Point(DVec3),
    Curve {
        curve: &'a Curve,
        t0: f64,
        t1: f64,
    },
    Face {
        solid: &'a Solid,
        data: Arc<FacePieces>,
    },
    Plane(Frame),
    /// Skizzenprofil als ebene Fläche.
    Region(Box<Region<'a>>),
    /// Dreieck eines Netz-Körpers; seine Ecken stehen im Grobstück selbst (genau, keine Abweichung).
    Triangle,
}

/// Form eines Grobstücks.
#[derive(Clone, Copy)]
pub(crate) enum Shape {
    /// Punkt, Strecke oder Dreieck (`n` = 1, 2 oder 3 Ecken).
    Simplex { pts: [DVec3; 3], n: u8 },
    /// Nur die Hüllbox ist bekannt (Fläche, deren Netz die Sehne nicht garantiert).
    Hull,
}

#[derive(Clone, Copy)]
pub(crate) struct Piece {
    pub(crate) shape: Shape,
    pub(crate) feature: u32,
    /// Die echte Geometrie des Stücks liegt in `Hülle(Ecke ± dn · Normale) ⊕ Kugel(dev)`:
    /// `dn` = Abweichung entlang der Flächennormalen an den Ecken (`normals`, Wölbung gekrümmter
    /// Flächen), `dev` = Abweichung in alle Richtungen (etwa ein herauswölbender Randbogen).
    pub(crate) dev: f64,
    pub(crate) dn: f64,
    normals: [DVec3; 3],
    /// Hüllbox der Stückhülle mit `dn` (ohne `dev`).
    pub(crate) lo: DVec3,
    pub(crate) hi: DVec3,
}

impl Piece {
    fn simplex(pts: &[DVec3], feature: u32, dev: f64) -> Piece {
        let mut a = [pts[0]; 3];
        a[..pts.len()].copy_from_slice(pts);
        let (lo, hi) = bounds(pts.iter().copied());
        Piece {
            shape: Shape::Simplex {
                pts: a,
                n: pts.len() as u8,
            },
            feature,
            dev,
            dn: 0.0,
            normals: [DVec3::ZERO; 3],
            lo,
            hi,
        }
    }

    /// Dreieck einer gekrümmten Fläche mit Abweichung `dn` entlang der Eckennormalen.
    fn curved(tri: [DVec3; 3], feature: u32, dn: f64, normals: [DVec3; 3], dev: f64) -> Piece {
        let mut p = Piece::simplex(&tri, feature, dev);
        p.dn = dn;
        p.normals = normals;
        let (lo, hi) = bounds(tri.iter().flat_map(|v| {
            normals
                .iter()
                .flat_map(move |m| [*v + *m * dn, *v - *m * dn])
        }));
        p.lo = lo;
        p.hi = hi;
        p
    }

    /// Größter und kleinster Wert von `u · x` über die Stückhülle (ohne `dev`).
    fn support(&self, u: DVec3) -> Option<(f64, f64)> {
        let pts = self.points()?;
        let (lo, hi) = pts
            .iter()
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), v| {
                (l.min(u.dot(*v)), h.max(u.dot(*v)))
            });
        let spread = self.dn
            * self
                .normals
                .iter()
                .map(|m| u.dot(*m).abs())
                .fold(0.0, f64::max);
        Some((lo - spread, hi + spread))
    }

    pub(crate) fn points(&self) -> Option<&[DVec3]> {
        match &self.shape {
            Shape::Simplex { pts, n } => Some(&pts[..*n as usize]),
            Shape::Hull => None,
        }
    }
}

pub(crate) struct Node {
    pub(crate) lo: DVec3,
    pub(crate) hi: DVec3,
    /// Größte Abweichung der Stücke darunter.
    pub(crate) dev: f64,
    pub(crate) kind: NodeKind,
}

#[derive(Clone, Copy)]
pub(crate) enum NodeKind {
    Leaf(u32),
    Inner(u32, u32),
}

/// Grobstücke mit ihrem Hüllboxen-Baum (Wurzel = Knoten 0).
pub(crate) struct Tree {
    pub(crate) pieces: Vec<Piece>,
    pub(crate) nodes: Vec<Node>,
}

/// Teil einer Seite: echte Geometrie (`features`, Index = `Piece::feature`) und Grobstücke.
pub(crate) struct Part<'a> {
    pub(crate) features: Vec<Feature<'a>>,
    tree: PartTree,
}

enum PartTree {
    Own(Tree),
    /// Grobstücke einer Fläche aus dem Zwischenspeicher (Merkmal 0).
    Face(Arc<FacePieces>),
}

impl Part<'_> {
    pub(crate) fn tree(&self) -> &Tree {
        match &self.tree {
            PartTree::Own(t) => t,
            PartTree::Face(fp) => &fp.tree,
        }
    }
}

/// Gruppe einer Seite: fertiger Teil oder Fläche, deren Grobstücke erst bei Bedarf entstehen
/// (Grobnetz je Fläche, über den Zwischenspeicher).
enum Group<'a> {
    Ready(Part<'a>),
    Face {
        solid: &'a Arc<Solid>,
        face: Id<Face>,
        sehne: f64,
        part: OnceCell<Part<'a>>,
    },
}

/// Eine Seite der Messung: Gruppen (Flächen oder ein fertiger Teil) und ein Hüllboxen-Baum über
/// die Gruppen (Blatt = Gruppenindex; Hülle einer Fläche ist ihr sicherer Quader [`face_box`]).
pub(crate) struct Side<'a> {
    groups: Vec<Group<'a>>,
    pub(crate) tree: Tree,
}

/// Wie oft Grobstücke einer Fläche gebaut wurden (nur für Tests, siehe [`built_faces`]).
static BUILT_FACES: AtomicUsize = AtomicUsize::new(0);

/// Zahl der bisher gebauten Flächen-Grobstücke ([`FacePieces::new`]), über alle Threads.
pub(crate) fn built_faces() -> usize {
    BUILT_FACES.load(AtomicOrdering::Relaxed)
}

/// Wie oft eine Fläche einzeln vernetzt wurde (nur für Tests, siehe [`meshed_faces`]).
static MESHED_FACES: AtomicUsize = AtomicUsize::new(0);

/// Zahl der bisherigen Aufrufe von [`tessellate_face`] für das Grobnetz, über alle Threads.
pub(crate) fn meshed_faces() -> usize {
    MESHED_FACES.load(AtomicOrdering::Relaxed)
}

/// Grobstücke einer Fläche (Merkmal 0) mit Hüllboxen-Baum und den Angaben für die genaue Stufe;
/// je Körper, Fläche und Sehne zwischengespeichert.
pub(crate) struct FacePieces {
    pub(crate) ctx: Arc<FaceCtx>,
    tree: Tree,
}

impl FacePieces {
    /// Dreiecke der Fläche aus ihrem Netz, je Dreieck mit Abweichung. Fläche ohne garantierte
    /// Sehne (oder ohne Netz): ein Stück mit ihrem sicheren Quader [`face_box`].
    #[cfg(test)]
    fn new(solid: &Solid, face: Id<Face>, mesh: Option<&Mesh>, sehne: f64) -> FacePieces {
        Self::with_ctx(
            Arc::new(FaceCtx::new(solid, face)),
            solid,
            face,
            mesh,
            sehne,
        )
    }

    /// Wie `new`, mit den schon vorbereiteten Angaben der Fläche für die genaue Stufe.
    fn with_ctx(
        ctx: Arc<FaceCtx>,
        solid: &Solid,
        face: Id<Face>,
        mesh: Option<&Mesh>,
        sehne: f64,
    ) -> FacePieces {
        BUILT_FACES.fetch_add(1, AtomicOrdering::Relaxed);
        let range = mesh.and_then(|m| {
            (!m.inexact_faces.contains(&face))
                .then(|| m.face_ranges.iter().find(|r| r.face == face))
                .flatten()
                .map(|r| (m, r.first_index as usize, r.index_count as usize))
        });
        let Some((mesh, first, count)) = range.filter(|r| r.2 > 0) else {
            // Ohne garantiertes Netz: der sichere Quader der Fläche.
            let (lo, hi) = face_box(solid, face);
            let piece = Piece {
                shape: Shape::Hull,
                feature: 0,
                dev: 0.0,
                dn: 0.0,
                normals: [DVec3::ZERO; 3],
                lo,
                hi,
            };
            return FacePieces {
                ctx,
                tree: Tree::new(vec![piece]),
            };
        };
        let (rim_n, rim_lat) = boundary_dev(solid, face, mesh);
        let rim = rim_n.max(rim_lat);
        let tris: Vec<[DVec3; 3]> = mesh.indices[first..first + count]
            .as_chunks::<3>()
            .0
            .iter()
            .map(|t| [0, 1, 2].map(|i| mesh.positions[t[i] as usize]))
            .collect();
        let pieces = match ctx.surface() {
            Surface::Plane { .. } => tris
                .iter()
                .map(|tri| Piece::simplex(tri, 0, rim_lat))
                .collect(),
            // Freiform: Wölbung je Dreieck gleich beim Aufbau gemessen (Knoten und Blätter
            // nutzen dieselbe Abweichung), in alle Richtungen.
            Surface::Nurbs(d) => nurbs_bulges(d, &tris, sehne)
                .into_iter()
                .zip(&tris)
                .map(|(b, tri)| Piece::simplex(tri, 0, rim + 2.0 * b))
                .collect(),
            s => tris
                .iter()
                .map(|&tri| {
                    let dn = 2.0 * bulge(s, tri) + rim_n;
                    // Gerichtet nur Zylinder, Kegel, Kugel (Begründung bei [`piece_bound`]);
                    // beim Ring treffen die Normalenlinien das Dreieck nicht nachweislich,
                    // daher wie Pol und Kegelspitze in alle Richtungen.
                    let directed = matches!(
                        s,
                        Surface::Cylinder { .. } | Surface::Cone { .. } | Surface::Sphere { .. }
                    );
                    // Unendliche Wölbung (Lotsuche gescheitert): in alle Richtungen, damit die
                    // Hüllbox endlich bleibt und das Stück immer genau geprüft wird.
                    match vertex_normals(s, tri).filter(|_| directed && dn.is_finite()) {
                        Some(m) => Piece::curved(tri, 0, dn, m, rim_lat),
                        None => Piece::simplex(&tri, 0, dn + rim_lat),
                    }
                })
                .collect(),
        };
        FacePieces {
            ctx,
            tree: Tree::new(pieces),
        }
    }
}

/// Zwischenspeicher je Körper (über `Weak` erkannt: solange der Eintrag lebt, kann die Adresse
/// nicht an einen anderen Körper gehen; ein freigegebener Körper fällt beim nächsten Zugriff raus).
struct SolidEntry {
    solid: Weak<Solid>,
    sehne: u64,
    /// Teilung des Grobnetzes (einmal je Körper und Sehne).
    disc: Option<Discretizer>,
    faces: HashMap<Id<Face>, Arc<FacePieces>>,
    /// Angaben der Flächen für die genaue Stufe (auch ohne Grobstücke, siehe [`face_ctx`]).
    ctxs: HashMap<Id<Face>, Arc<FaceCtx>>,
}

static CACHE: Mutex<Vec<SolidEntry>> = Mutex::new(Vec::new());
/// Höchstzahl zwischengespeicherter Körper (der am längsten nicht benutzte fällt raus).
const CACHE_SOLIDS: usize = 8;

/// Gibt alle zwischengespeicherten Grobstücke frei (beim Schließen von Messen); spätere
/// Messungen bauen sie bei Bedarf neu.
pub(crate) fn release() {
    CACHE.lock().unwrap_or_else(PoisonError::into_inner).clear();
}

fn with_entry<R>(solid: &Arc<Solid>, sehne: f64, f: impl FnOnce(&mut SolidEntry) -> R) -> R {
    let mut c = CACHE.lock().unwrap_or_else(PoisonError::into_inner);
    c.retain(|e| e.solid.strong_count() > 0);
    let key = sehne.to_bits();
    let entry = match c
        .iter()
        .position(|e| std::ptr::eq(e.solid.as_ptr(), Arc::as_ptr(solid)) && e.sehne == key)
    {
        Some(i) => c.remove(i),
        None => SolidEntry {
            solid: Arc::downgrade(solid),
            sehne: key,
            disc: None,
            faces: HashMap::new(),
            ctxs: HashMap::new(),
        },
    };
    if c.len() >= CACHE_SOLIDS {
        c.remove(0);
    }
    c.push(entry);
    let last = c.len() - 1;
    f(&mut c[last])
}

/// Grobstücke der Flächen eines Körpers vorab in den Zwischenspeicher legen (ohne zu messen),
/// parallel in Bündeln; zwischen den Bündeln wird der Abbruch gefragt.
pub(crate) fn warm_faces(
    solid: &Arc<Solid>,
    faces: &[Id<Face>],
    sehne: f64,
    cancel: Cancel,
) -> Result<(), MeasureError> {
    let batch = 2 * rayon::current_num_threads().max(1);
    for chunk in faces.chunks(batch) {
        if cancel() {
            return Err(MeasureError::Cancelled);
        }
        chunk.par_iter().for_each(|&f| {
            face_pieces(solid, f, sehne);
        });
    }
    Ok(())
}

/// Stellt die Grobstücke zweier Gruppen bereit (beim ersten Gruppenpaar mit ihnen); sind beide
/// noch nicht vernetzte Flächen, werden sie parallel vernetzt.
pub(crate) fn load_pair(sa: &Side, ga: u32, sb: &Side, gb: u32) {
    if let (Some(x), Some(y)) = (sa.pending(ga), sb.pending(gb)) {
        let (da, db) = rayon::join(|| face_pieces(x.0, x.1, x.2), || face_pieces(y.0, y.1, y.2));
        sa.fill(ga, Some(da));
        sb.fill(gb, Some(db));
    }
}

/// Grobstücke einer Fläche: aus dem Zwischenspeicher oder aus dem Netz nur dieser Fläche
/// ([`tessellate_face`], gleiche Teilung wie das Netz des ganzen Körpers).
fn face_pieces(solid: &Arc<Solid>, face: Id<Face>, sehne: f64) -> Arc<FacePieces> {
    let (hit, disc) = with_entry(solid, sehne, |e| {
        let disc = *e.disc.get_or_insert_with(|| Discretizer::new(solid, sehne));
        (e.faces.get(&face).cloned(), disc)
    });
    if let Some(fp) = hit {
        return fp;
    }
    MESHED_FACES.fetch_add(1, AtomicOrdering::Relaxed);
    let mesh = tessellate_face(solid, face, &disc).ok();
    let ctx = face_ctx(solid, face, sehne);
    let fp = Arc::new(FacePieces::with_ctx(ctx, solid, face, mesh.as_ref(), sehne));
    with_entry(solid, sehne, |e| e.faces.entry(face).or_insert(fp).clone())
}

/// Angaben einer Fläche für die genaue Stufe (Lote), zwischengespeichert wie die Grobstücke, aber
/// ohne zu vernetzen.
pub(crate) fn face_ctx(solid: &Arc<Solid>, face: Id<Face>, sehne: f64) -> Arc<FaceCtx> {
    if let Some(c) = with_entry(solid, sehne, |e| e.ctxs.get(&face).cloned()) {
        return c;
    }
    let c = Arc::new(FaceCtx::new(solid, face));
    with_entry(solid, sehne, |e| e.ctxs.entry(face).or_insert(c).clone())
}

pub(crate) fn bounds(points: impl Iterator<Item = DVec3>) -> (DVec3, DVec3) {
    points.fold(
        (DVec3::splat(f64::INFINITY), DVec3::splat(f64::NEG_INFINITY)),
        |(lo, hi), p| (lo.min(p), hi.max(p)),
    )
}

/// Abstand zweier Hüllboxen (0, wenn sie sich überlappen).
pub(crate) fn box_distance(alo: DVec3, ahi: DVec3, blo: DVec3, bhi: DVec3) -> f64 {
    let gap = (blo - ahi).max(alo - bhi).max(DVec3::ZERO);
    gap.length()
}

/// Abtastpunkte einer Kurve auf `[t0, t1]` (Endpunkte eingeschlossen).
fn curve_samples(curve: &Curve, t0: f64, t1: f64) -> impl Iterator<Item = DVec3> + '_ {
    (0..=16).map(move |k| curve.point(t0 + (t1 - t0) * k as f64 / 16.0))
}

/// Grobe Hülle einer Fläche aus Randkanten und einem Raster über dem Parameterbereich; nur für
/// die Sehne, keine Garantie.
fn face_rough_points(solid: &Solid, face: Id<Face>) -> Vec<DVec3> {
    let f = &solid.faces[face];
    let mut pts = Vec::new();
    // Nahtkanten kommen in der Fläche zweimal vor (je Richtung einmal): nur einmal abtasten.
    let mut seen: HashSet<Id<Edge>> = HashSet::new();
    for l in std::iter::once(&f.outer).chain(f.inner.iter()) {
        for he in &l.half_edges {
            if !seen.insert(he.edge) {
                continue;
            }
            let e = &solid.edges[he.edge];
            pts.extend(curve_samples(&e.curve, e.t0, e.t1));
        }
    }
    let rect = match (&f.surface, f.patch) {
        (_, Some(r)) => Some((r.u0, r.u1, r.v0, r.v1)),
        (Surface::Nurbs(d), None) => {
            let ((u0, u1), (v0, v1)) = d.surface().domain();
            Some((u0, u1, v0, v1))
        }
        _ => None,
    };
    if let Some((u0, u1, v0, v1)) = rect {
        for i in 0..=4 {
            for j in 0..=4 {
                let u = u0 + (u1 - u0) * i as f64 / 4.0;
                let v = v0 + (v1 - v0) * j as f64 / 4.0;
                pts.push(f.surface.point(u, v));
            }
        }
    }
    pts
}

/// Grobe Hülle eines Elements (für die Sehne); `None` für die unbeschränkte Ebene und für
/// Elemente ohne Abtastpunkte oder mit nicht endlichen.
pub(crate) fn rough_hull(el: &Element) -> Option<(DVec3, DVec3)> {
    checked_hull(el).ok().flatten()
}

/// Wie [`rough_hull`], aber nicht endliche Abtastpunkte (Punkt im Unendlichen, NaN in Kurve oder
/// Fläche) geben `Err` statt still `None` (Z-10a-3).
pub(crate) fn checked_hull(el: &Element) -> Result<Option<(DVec3, DVec3)>, MeasureError> {
    let pts: Vec<DVec3> = match el {
        Element::Point(p) => vec![*p],
        Element::Edge { solid, edge } => {
            let e = &solid.edges[*edge];
            curve_samples(&e.curve, e.t0, e.t1).collect()
        }
        Element::Face { solid, face } => face_rough_points(solid, *face),
        Element::Body { solid } => solid
            .faces
            .iter()
            .flat_map(|(id, _)| face_rough_points(solid, id))
            .collect(),
        Element::MeshBody { mesh } => mesh.positions.clone(),
        Element::Plane { frame } => {
            let ok = frame.origin.is_finite() && frame.z.is_finite() && frame.z.length() > 0.0;
            return if ok {
                Ok(None)
            } else {
                Err(MeasureError::Unsupported)
            };
        }
        Element::Curve { curve, t0, t1 } => curve_samples(curve, *t0, *t1).collect(),
        Element::Profile { loops, .. } => loops
            .iter()
            .flatten()
            .flat_map(|(c, t0, t1)| curve_samples(c, *t0, *t1))
            .collect(),
    };
    if pts.iter().any(|p| !p.is_finite()) {
        return Err(MeasureError::Unsupported);
    }
    let (lo, hi) = bounds(pts.into_iter());
    Ok((lo.is_finite() && hi.is_finite()).then_some((lo, hi)))
}

/// Abstand des Punkts `p` von der Strecke `a b`.
fn point_segment(p: DVec3, a: DVec3, b: DVec3) -> f64 {
    let d = b - a;
    let l = d.length_squared();
    let s = if l > 0.0 {
        ((p - a).dot(d) / l).clamp(0.0, 1.0)
    } else {
        0.0
    };
    p.distance(a + d * s)
}

/// Abweichung der Kurve auf `[ta, tb]` von der Sehne `a b`. Kreis: genaue Pfeilhöhe; Ellipse und
/// Freiform: abgetastet, mit Aufschlag 1,5 für die Stellen zwischen den Abtastpunkten. Dazu die
/// Abweichung der Sehnenenden von der Kurve (an Eckpunkte gesetzte Enden).
pub(crate) fn segment_dev(curve: &Curve, ta: f64, tb: f64, a: DVec3, b: DVec3) -> f64 {
    let ends = a.distance(curve.point(ta)).max(b.distance(curve.point(tb)));
    let body = match curve {
        Curve::Line { .. } => 0.0,
        Curve::Circle { radius, .. } => radius * (1.0 - (0.5 * (tb - ta).abs()).cos()),
        _ => {
            let m = [0.25, 0.5, 0.75]
                .iter()
                .map(|s| point_segment(curve.point(ta + (tb - ta) * s), a, b))
                .fold(0.0, f64::max);
            1.5 * m
        }
    };
    body + ends
}

/// Eigener Linienzug einer Kurve mit Parametern: Gerade 1 Abschnitt, Kreis nach Winkelschritt der
/// Sehne, sonst verdoppeln, bis die Abweichung in der Mitte jedes Abschnitts höchstens die Sehne ist.
pub(crate) fn own_polyline(curve: &Curve, t0: f64, t1: f64, sehne: f64) -> Vec<(f64, DVec3)> {
    let at = |n: usize| -> Vec<(f64, DVec3)> {
        (0..=n)
            .map(|k| {
                let t = t0 + (t1 - t0) * k as f64 / n as f64;
                (t, curve.point(t))
            })
            .collect()
    };
    let n = match curve {
        Curve::Line { .. } => 1,
        Curve::Circle { radius, .. } => {
            let c = (1.0 - sehne / radius.max(sehne)).clamp(-1.0, 1.0);
            let step = (2.0 * c.acos()).max(1e-6);
            ((t1 - t0).abs() / step).ceil().clamp(1.0, 100_000.0) as usize
        }
        _ => {
            let mut n = 64;
            loop {
                let pts = at(n);
                let worst = pts
                    .windows(2)
                    .map(|w| point_segment(curve.point(0.5 * (w[0].0 + w[1].0)), w[0].1, w[1].1))
                    .fold(0.0, f64::max);
                if worst <= sehne || n >= 8192 {
                    break n;
                }
                n *= 2;
            }
        }
    };
    at(n)
}

/// Abstand der Abbruchfragen beim Aufbau großer Seiten (Stücke bzw. Größe eines Baumknotens).
const CANCEL_EVERY: usize = 1024;

impl<'a> Side<'a> {
    /// Grobstücke eines Elements. `other` = Hülle der anderen Seite (nur für die Ebene nötig).
    pub(crate) fn build(
        el: &'a Element,
        sehne: f64,
        other: Option<(DVec3, DVec3)>,
        cancel: Cancel,
    ) -> Result<Side<'a>, MeasureError> {
        let face_group = |solid, face| Group::Face {
            solid,
            face,
            sehne,
            part: OnceCell::new(),
        };
        let mut groups = Vec::new();
        let mut side = Part {
            features: Vec::new(),
            tree: PartTree::Own(Tree {
                pieces: Vec::new(),
                nodes: Vec::new(),
            }),
        };
        match el {
            Element::Point(p) => {
                side.features.push(Feature::Point(*p));
                side.own().pieces.push(Piece::simplex(&[*p], 0, 0.0));
            }
            Element::Edge { solid, edge } => {
                let e = &solid.edges[*edge];
                let poly = Discretizer::new(solid, sehne).edge_polyline(solid, *edge);
                side.add_curve(&e.curve, e.t0, e.t1, Some(poly), sehne);
            }
            Element::Curve { curve, t0, t1 } => side.add_curve(curve, *t0, *t1, None, sehne),
            Element::Profile { loops, frame } => {
                let (region, tris, dev) = Region::new(loops, frame, sehne);
                let fid = side.push_feature(Feature::Region(Box::new(region)));
                for t in tris {
                    side.own().pieces.push(Piece::simplex(&t, fid, dev));
                }
            }
            Element::Face { solid, face } => groups.push(face_group(solid, *face)),
            Element::Body { solid } => {
                groups.extend(solid.faces.iter().map(|(id, _)| face_group(solid, id)));
            }
            Element::MeshBody { mesh } => {
                side.features.push(Feature::Triangle);
                for (i, t) in mesh.indices.as_chunks::<3>().0.iter().enumerate() {
                    // Netz-Körper können Millionen Dreiecke haben: regelmäßig fragen.
                    if i % CANCEL_EVERY == 0 && cancel() {
                        return Err(MeasureError::Cancelled);
                    }
                    let tri = [0, 1, 2].map(|k| mesh.positions[t[k] as usize]);
                    side.own().pieces.push(Piece::simplex(&tri, 0, 0.0));
                }
            }
            Element::Plane { frame } => {
                let (lo, hi) = other.ok_or(MeasureError::Unsupported)?;
                side.add_plane(frame, lo, hi);
            }
        }
        if groups.is_empty() {
            if side.own().pieces.is_empty() {
                return Err(MeasureError::Unsupported);
            }
            if cancel() {
                return Err(MeasureError::Cancelled);
            }
            side.own().build_tree(cancel)?;
            groups.push(Group::Ready(side));
        }
        if cancel() {
            return Err(MeasureError::Cancelled);
        }
        // Baum über die Gruppen: Flächen mit ihrem sicheren Quader, fertige Teile mit der Hülle
        // ihrer Stücke und deren größter Abweichung.
        let boxes = groups
            .iter()
            .enumerate()
            .map(|(g, group)| {
                let (lo, hi, dev) = match group {
                    Group::Ready(p) => {
                        let n = &p.tree().nodes[0];
                        (n.lo, n.hi, n.dev)
                    }
                    Group::Face { solid, face, .. } => {
                        let (lo, hi) = face_box(solid, *face);
                        (lo, hi, 0.0)
                    }
                };
                Piece {
                    shape: Shape::Hull,
                    feature: g as u32,
                    dev,
                    dn: 0.0,
                    normals: [DVec3::ZERO; 3],
                    lo,
                    hi,
                }
            })
            .collect();
        let mut tree = Tree {
            pieces: boxes,
            nodes: Vec::new(),
        };
        tree.build_tree(cancel)?;
        Ok(Side { groups, tree })
    }

    /// Kosten der Gruppe `g` für die Reihenfolge gleich weiter Gruppenpaare: `(Art, Aufwand)`.
    /// Art: Ebene 0 (genaue Stücke, enge Schranken), analytisch gekrümmt 1, Freiform 2
    /// (Abweichung in alle Richtungen). Gekrümmte Flächen zuletzt, weil ihre Stücke oft viele
    /// genaue Lote brauchen (Freiform-Wand gegen Ebene, zwei lange gekreuzte Rundungen, deren
    /// schmale Streifendreiecke sich alle überlappen). Aufwand: 0, wenn die Stücke schon da sind,
    /// sonst die Zahl der Halbkanten der Fläche (Maß für das Vernetzen).
    pub(crate) fn group_cost(&self, g: u32) -> (u32, u32) {
        let Group::Face {
            solid, face, part, ..
        } = &self.groups[g as usize]
        else {
            return (0, 0);
        };
        let f = &solid.faces[*face];
        let kind = match f.surface {
            Surface::Plane { .. } => 0,
            Surface::Nurbs(_) => 2,
            _ => 1,
        };
        if part.get().is_some() {
            return (kind, 0);
        }
        let n: usize = std::iter::once(&f.outer)
            .chain(f.inner.iter())
            .map(|l| l.half_edges.len())
            .sum();
        (kind, u32::try_from(n).unwrap_or(u32::MAX))
    }

    /// Teil der Gruppe `g`; eine Fläche wird dabei beim ersten Zugriff vernetzt (bzw. aus dem
    /// Zwischenspeicher geholt).
    pub(crate) fn part(&self, g: u32) -> &Part<'a> {
        self.fill(g, None)
    }

    /// Wie [`Self::part`]; `data` sind schon gebaute Grobstücke der Fläche (sonst bauen).
    fn fill(&self, g: u32, data: Option<Arc<FacePieces>>) -> &Part<'a> {
        match &self.groups[g as usize] {
            Group::Ready(p) => p,
            Group::Face {
                solid,
                face,
                sehne,
                part,
            } => part.get_or_init(|| {
                let data = data.unwrap_or_else(|| face_pieces(solid, *face, *sehne));
                Part {
                    features: vec![Feature::Face {
                        solid,
                        data: data.clone(),
                    }],
                    tree: PartTree::Face(data),
                }
            }),
        }
    }

    /// Körper, Fläche und Sehne einer Flächengruppe.
    pub(crate) fn face_of(&self, g: u32) -> Option<(&'a Arc<Solid>, Id<Face>, f64)> {
        match &self.groups[g as usize] {
            Group::Face {
                solid, face, sehne, ..
            } => Some((*solid, *face, *sehne)),
            Group::Ready(_) => None,
        }
    }

    /// Körper, Fläche und Sehne einer noch nicht bereitgestellten Flächengruppe.
    fn pending(&self, g: u32) -> Option<(&'a Arc<Solid>, Id<Face>, f64)> {
        match &self.groups[g as usize] {
            Group::Face {
                solid,
                face,
                sehne,
                part,
            } if part.get().is_none() => Some((*solid, *face, *sehne)),
            _ => None,
        }
    }

    /// Hülle aller Stücke, um ihre Abweichung erweitert (enthält die echte Geometrie).
    ///
    /// Ist die Abweichung unendlich (eine Lotsuche ist gescheitert), bleibt es bei der Hülle der
    /// Stücke selbst: Die Hülle dient nur als Rahmen für die Ebene und als Größenmaß, und das Stück
    /// mit der unendlichen Abweichung wird in der Suche ohnehin immer genau geprüft.
    pub(crate) fn hull(&self) -> (DVec3, DVec3) {
        let n = &self.tree.nodes[0];
        let dev = if n.dev.is_finite() { n.dev } else { 0.0 };
        (n.lo - DVec3::splat(dev), n.hi + DVec3::splat(dev))
    }
}

impl<'a> Part<'a> {
    /// Eigene Stücke (nur beim Aufbau eines fertigen Teils).
    fn own(&mut self) -> &mut Tree {
        match &mut self.tree {
            PartTree::Own(t) => t,
            PartTree::Face(_) => unreachable!("face parts are never extended"),
        }
    }

    fn push_feature(&mut self, f: Feature<'a>) -> u32 {
        self.features.push(f);
        (self.features.len() - 1) as u32
    }

    /// Kurvenstück: vorgegebener Linienzug (Kante, gleichmäßig im Parameter) oder eigener.
    fn add_curve(
        &mut self,
        curve: &'a Curve,
        t0: f64,
        t1: f64,
        poly: Option<Vec<DVec3>>,
        sehne: f64,
    ) {
        let fid = self.push_feature(Feature::Curve { curve, t0, t1 });
        let pts: Vec<(f64, DVec3)> = match poly {
            Some(p) => {
                let n = (p.len() - 1).max(1) as f64;
                p.into_iter()
                    .enumerate()
                    .map(|(k, q)| (t0 + (t1 - t0) * k as f64 / n, q))
                    .collect()
            }
            None => own_polyline(curve, t0, t1, sehne),
        };
        if pts.len() == 1 {
            self.own()
                .pieces
                .push(Piece::simplex(&[pts[0].1], fid, 0.0));
        }
        for w in pts.windows(2) {
            let dev = segment_dev(curve, w[0].0, w[1].0, w[0].1, w[1].1);
            self.own()
                .pieces
                .push(Piece::simplex(&[w[0].1, w[1].1], fid, dev));
        }
    }

    /// Unbeschränkte Ebene: ein Rechteck auf ihr, das die Projektion der Hülle der anderen Seite
    /// enthält (der nächste Ebenenpunkt jedes Punkts dort ist dessen Projektion, liegt also darin).
    fn add_plane(&mut self, frame: &Frame, lo: DVec3, hi: DVec3) {
        let fid = self.push_feature(Feature::Plane(*frame));
        let (mut x0, mut x1, mut y0, mut y1) = (
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
        );
        for k in 0..8 {
            let c = DVec3::new(
                if k & 1 == 0 { lo.x } else { hi.x },
                if k & 2 == 0 { lo.y } else { hi.y },
                if k & 4 == 0 { lo.z } else { hi.z },
            );
            let l = frame.to_local(c);
            x0 = x0.min(l.x);
            x1 = x1.max(l.x);
            y0 = y0.min(l.y);
            y1 = y1.max(l.y);
        }
        let m = 1.0 + 0.1 * (x1 - x0).max(y1 - y0);
        let (x0, x1, y0, y1) = (x0 - m, x1 + m, y0 - m, y1 + m);
        let p = |x: f64, y: f64| frame.origin + frame.x * x + frame.y * y;
        let (a, b, c, d) = (p(x0, y0), p(x1, y0), p(x1, y1), p(x0, y1));
        let own = self.own();
        own.pieces.push(Piece::simplex(&[a, b, c], fid, 0.0));
        own.pieces.push(Piece::simplex(&[a, c, d], fid, 0.0));
    }
}

impl Tree {
    /// Baum über die Stücke, ohne Abbruch (Flächen: mäßig viele Stücke).
    fn new(pieces: Vec<Piece>) -> Tree {
        let mut t = Tree {
            pieces,
            nodes: Vec::new(),
        };
        // Ohne Abbruchfrage kann der Aufbau nicht scheitern.
        let _ = t.build_tree(&|| false);
        t
    }

    fn build_tree(&mut self, cancel: Cancel) -> Result<(), MeasureError> {
        let mut idx: Vec<u32> = (0..self.pieces.len() as u32).collect();
        self.nodes.clear();
        self.nodes.push(Node {
            lo: DVec3::ZERO,
            hi: DVec3::ZERO,
            dev: 0.0,
            kind: NodeKind::Leaf(0),
        });
        self.fill_node(0, &mut idx, cancel)
    }

    fn fill_node(
        &mut self,
        node: usize,
        idx: &mut [u32],
        cancel: Cancel,
    ) -> Result<(), MeasureError> {
        // Große Knoten (Netz-Körper) fragen den Abbruch; kleine sind billig.
        if idx.len() >= CANCEL_EVERY && cancel() {
            return Err(MeasureError::Cancelled);
        }
        let (lo, hi) = bounds(
            idx.iter()
                .flat_map(|&i| [self.pieces[i as usize].lo, self.pieces[i as usize].hi]),
        );
        let dev = idx
            .iter()
            .map(|&i| self.pieces[i as usize].dev)
            .fold(0.0, f64::max);
        let kind = if idx.len() == 1 {
            NodeKind::Leaf(idx[0])
        } else {
            let ext = hi - lo;
            let axis = if ext.x >= ext.y && ext.x >= ext.z {
                0
            } else if ext.y >= ext.z {
                1
            } else {
                2
            };
            let key = |i: &u32| {
                let p = &self.pieces[*i as usize];
                (p.lo[axis] + p.hi[axis]) * 0.5
            };
            let mid = idx.len() / 2;
            idx.select_nth_unstable_by(mid, |a, b| key(a).total_cmp(&key(b)));
            let l = self.nodes.len();
            for _ in 0..2 {
                self.nodes.push(Node {
                    lo: DVec3::ZERO,
                    hi: DVec3::ZERO,
                    dev: 0.0,
                    kind: NodeKind::Leaf(0),
                });
            }
            let (left, right) = idx.split_at_mut(mid);
            self.fill_node(l, left, cancel)?;
            self.fill_node(l + 1, right, cancel)?;
            NodeKind::Inner(l as u32, l as u32 + 1)
        };
        self.nodes[node] = Node { lo, hi, dev, kind };
        Ok(())
    }
}

/// Wie weit wölbt sich die Fläche über dem Dreieck? Lot von den Seitenmitten und dem Schwerpunkt,
/// mal 2 als Aufschlag für die Stellen dazwischen (für eine quadratische Wölbung, die in den Ecken
/// verschwindet, ist das Maximum höchstens 4/3 des größten Werts an den Seitenmitten).
///
/// Bei elliptischen Flächen gilt die Wölbung der runden Fläche, aus der sie durch Stauchen
/// entstehen: Stauchen verlängert keinen Abstand. Das Lot selbst wäre an den schmalen Enden einer
/// flachen Ellipse zu kurz (es trifft die nahe Längsseite statt des Endes).
fn bulge(surface: &Surface, [a, b, c]: [DVec3; 3]) -> f64 {
    if let (Some(round), Some(m)) = (surface.round_counterpart(), surface.round_map()) {
        return bulge(&round, [a, b, c].map(|p| m.transform_point3(p)));
    }
    worst(
        [
            (a + b) * 0.5,
            (b + c) * 0.5,
            (c + a) * 0.5,
            (a + b + c) / 3.0,
        ]
        .iter()
        .map(|&m| surface_foot(surface, m).distance(m)),
    )
}

/// Wölbung einer Freiformfläche über jedem Dreieck wie [`bulge`]. Je Abtastpunkt ein paar
/// Gauß-Newton-Schritte vom Fußpunkt des vorigen Dreiecks aus (das Netz ist zusammenhängend
/// geordnet); das Ergebnis ist immer ein echter Flächenpunkt, sein Abstand also nie kleiner als
/// das wahre Lot – die Wölbung eher zu groß, nie zu klein. Liegt er auffällig weit weg (mehr als
/// vier Sehnen), globale Suche.
fn nurbs_bulges(d: &NurbsSurfaceData, tris: &[[DVec3; 3]], sehne: f64) -> Vec<f64> {
    let s = d.surface();
    let ((u0, u1), (v0, v1)) = s.domain();
    let mut hint: Option<(f64, f64)> = None;
    let foot = |m: DVec3, hint: &mut Option<(f64, f64)>| -> f64 {
        let mut best = f64::INFINITY;
        if let Some((mut u, mut v)) = *hint {
            for _ in 0..4 {
                let dv = s.derivs(u, v, 1);
                let (r, su, sv) = (dv[0][0] - m, dv[1][0], dv[0][1]);
                let (a, b, c) = (su.dot(su), su.dot(sv), sv.dot(sv));
                let det = a * c - b * b;
                if !det.is_finite() || det <= 0.0 {
                    break;
                }
                let (g0, g1) = (r.dot(su), r.dot(sv));
                u = (u - (c * g0 - b * g1) / det).clamp(u0, u1);
                v = (v - (a * g1 - b * g0) / det).clamp(v0, v1);
            }
            best = s.point(u, v).distance(m);
            *hint = Some((u, v));
        }
        if (best.is_nan() || best > 4.0 * sehne)
            && let Some((u, v, dist)) = d.closest(m, None)
        {
            best = best.min(dist.max(s.point(u, v).distance(m)));
            *hint = Some((u, v));
        }
        best
    };
    tris.iter()
        .map(|&[a, b, c]| {
            let samples: [f64; 4] = [
                (a + b + c) / 3.0,
                (a + b) * 0.5,
                (b + c) * 0.5,
                (c + a) * 0.5,
            ]
            .map(|m| foot(m, &mut hint));
            worst(samples)
        })
        .collect()
}

/// Nur wenn die drei Normalen paarweise höchstens 40° auseinanderliegen (Kosinus ≥ 0,766), sonst
/// `None` (dann gilt die Abweichung in alle Richtungen); begründet bei [`piece_bound`].
fn vertex_normals(surface: &Surface, tri: [DVec3; 3]) -> Option<[DVec3; 3]> {
    let mut out = [DVec3::ZERO; 3];
    for (o, v) in out.iter_mut().zip(tri) {
        let (u, w) = surface.project(v);
        *o = surface.normal(u, w).try_normalize()?;
    }
    let close = |i: usize, j: usize| out[i].dot(out[j]) >= MAX_NORMAL_SPREAD_COS;
    (close(0, 1) && close(1, 2) && close(0, 2)).then_some(out)
}

/// Kosinus des größten Winkels zwischen zwei Eckennormalen eines gerichtet behandelten Dreiecks.
const MAX_NORMAL_SPREAD_COS: f64 = 0.766;

/// Abweichung des Flächenrands von den Sehnen seiner Linienzüge als `(entlang der Flächennormalen,
/// quer dazu)`. Ebene Fläche: alles quer, und nur Bögen, die aus der Fläche herauswölben (dort
/// liegt echte Fläche außerhalb des Netzes); wölbt der Bogen in die Fläche hinein (etwa eine
/// Bohrung), deckt das Netz die echte Fläche schon ab. Gekrümmte Fläche: der Pfeil jedes Bogens
/// zerlegt nach der Flächennormalen in seiner Mitte (Randkreis eines Zylinders: ganz entlang).
fn boundary_dev(solid: &Solid, face: Id<Face>, mesh: &Mesh) -> (f64, f64) {
    let f = &solid.faces[face];
    let normal = match &f.surface {
        Surface::Plane { frame } => Some(if f.same_sense { frame.z } else { -frame.z }),
        _ => None,
    };
    // Umlaufsinn der äußeren Schleife um die Außennormale: Fläche links (+1) oder rechts (-1).
    let side = normal.map(|n| {
        let pts: Vec<DVec3> = loop_segments(solid, &f.outer, mesh, &mut HashSet::new())
            .into_iter()
            .map(|s| s.a)
            .collect();
        let area: f64 = (0..pts.len())
            .map(|i| pts[i].cross(pts[(i + 1) % pts.len()]).dot(n))
            .sum();
        (n, if area >= 0.0 { 1.0 } else { -1.0 })
    });
    let (mut along, mut across): (f64, f64) = (0.0, 0.0);
    let mut seen = HashSet::new();
    for l in std::iter::once(&f.outer).chain(f.inner.iter()) {
        for s in loop_segments(solid, l, mesh, &mut seen) {
            if matches!(s.curve, Curve::Line { .. }) {
                across = across.max(s.dev);
                continue;
            }
            let w = s.mid - (s.a + s.b) * 0.5;
            match side {
                Some((n, sign)) => {
                    let left = n.cross(s.b - s.a) * sign;
                    if w.dot(left) <= 0.0 {
                        across = across.max(s.dev);
                    }
                }
                None => {
                    let (u, v) = f.surface.project(s.mid);
                    let lat = match f.surface.normal(u, v).try_normalize() {
                        Some(m) if w.length() > 0.0 => (w - m * w.dot(m)).length() / w.length(),
                        Some(_) => 0.0,
                        None => 1.0,
                    };
                    along = along.max(s.dev);
                    across = across.max(s.dev * lat);
                }
            }
        }
    }
    (along, across)
}

struct LoopSegment<'a> {
    curve: &'a Curve,
    a: DVec3,
    b: DVec3,
    /// Kurvenpunkt in der Mitte des Abschnitts.
    mid: DVec3,
    dev: f64,
}

/// Abschnitte einer Schleife in Laufrichtung, aus den Kantenzügen des Netzes. Kanten in `seen`
/// (je Fläche ein Satz) werden übersprungen und neue eingetragen: Eine Nahtkante, die in der
/// Fläche zweimal vorkommt, zählt nur einmal.
fn loop_segments<'a>(
    solid: &'a Solid,
    l: &planora_kernel::Loop,
    mesh: &Mesh,
    seen: &mut HashSet<Id<Edge>>,
) -> Vec<LoopSegment<'a>> {
    let mut out = Vec::new();
    for he in &l.half_edges {
        if !seen.insert(he.edge) {
            continue;
        }
        let e = &solid.edges[he.edge];
        // Kantenzug über `EdgeLine::edge` (das Netz einer einzelnen Fläche hat nur ihre
        // Kanten); im Netz des ganzen Körpers steht er meist am Kantenindex.
        let Some(line) = mesh
            .edge_lines
            .get(he.edge.index())
            .filter(|x| x.edge == he.edge)
            .or_else(|| mesh.edge_lines.iter().find(|x| x.edge == he.edge))
        else {
            continue;
        };
        let p = &line.points;
        let n = (p.len().max(2) - 1) as f64;
        let mut segs: Vec<LoopSegment> = p
            .windows(2)
            .enumerate()
            .map(|(k, w)| {
                let ta = e.t0 + (e.t1 - e.t0) * k as f64 / n;
                let tb = e.t0 + (e.t1 - e.t0) * (k + 1) as f64 / n;
                LoopSegment {
                    curve: &e.curve,
                    a: w[0],
                    b: w[1],
                    mid: e.curve.point(0.5 * (ta + tb)),
                    dev: segment_dev(&e.curve, ta, tb, w[0], w[1]),
                }
            })
            .collect();
        if !he.forward {
            segs.reverse();
            for s in &mut segs {
                std::mem::swap(&mut s.a, &mut s.b);
            }
        }
        out.extend(segs);
    }
    out
}

// ---------------------------------------------------------------------------------------------
// Abstände zwischen Grobstücken (Punkt, Strecke, Dreieck)
// ---------------------------------------------------------------------------------------------

/// Nächste Punkte zweier Strecken (Ericson, Real-Time Collision Detection, 5.1.9).
pub(crate) fn segment_segment(p1: DVec3, q1: DVec3, p2: DVec3, q2: DVec3) -> (DVec3, DVec3) {
    let d1 = q1 - p1;
    let d2 = q2 - p2;
    let r = p1 - p2;
    let a = d1.length_squared();
    let e = d2.length_squared();
    let f = d2.dot(r);
    if a <= 0.0 && e <= 0.0 {
        return (p1, p2);
    }
    let (s, t);
    if a <= 0.0 {
        s = 0.0;
        t = (f / e).clamp(0.0, 1.0);
    } else {
        let c = d1.dot(r);
        if e <= 0.0 {
            t = 0.0;
            s = (-c / a).clamp(0.0, 1.0);
        } else {
            let b = d1.dot(d2);
            let denom = a * e - b * b;
            let s0 = if denom > 0.0 {
                ((b * f - c * e) / denom).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let t0 = (b * s0 + f) / e;
            if t0 < 0.0 {
                t = 0.0;
                s = (-c / a).clamp(0.0, 1.0);
            } else if t0 > 1.0 {
                t = 1.0;
                s = ((b - c) / a).clamp(0.0, 1.0);
            } else {
                t = t0;
                s = s0;
            }
        }
    }
    (p1 + d1 * s, p2 + d2 * t)
}

/// Nächster Punkt eines Dreiecks, auch für entartete (flachgedrückte) Dreiecke.
pub(crate) fn point_triangle(p: DVec3, tri: [DVec3; 3]) -> DVec3 {
    let [a, b, c] = tri;
    let n = (b - a).cross(c - a).length_squared();
    let l = (b - a)
        .length_squared()
        .max((c - a).length_squared())
        .max((c - b).length_squared());
    if n > 1e-24 * l * l {
        return point_to_triangle(p, tri).b;
    }
    [(a, b), (b, c), (c, a)]
        .iter()
        .map(|&(x, y)| segment_segment(p, p, x, y).1)
        .min_by(|x, y| x.distance_squared(p).total_cmp(&y.distance_squared(p)))
        .unwrap_or(a)
}

/// Schnittpunkt der Strecke `p q` mit dem Dreieck (Möller-Trumbore), falls vorhanden.
fn segment_triangle_hit(p: DVec3, q: DVec3, [a, b, c]: [DVec3; 3]) -> Option<DVec3> {
    let d = q - p;
    let e1 = b - a;
    let e2 = c - a;
    let h = d.cross(e2);
    let det = e1.dot(h);
    if det == 0.0 || !det.is_finite() {
        return None;
    }
    let inv = 1.0 / det;
    let s = p - a;
    let u = s.dot(h) * inv;
    if !(0.0..=1.0).contains(&u) {
        return None;
    }
    let qv = s.cross(e1);
    let v = d.dot(qv) * inv;
    if v < 0.0 || u + v > 1.0 {
        return None;
    }
    let t = e2.dot(qv) * inv;
    (0.0..=1.0).contains(&t).then(|| p + d * t)
}

/// Nächster Punkt eines Simplex (Punkt, Strecke, Dreieck) zu `p`.
pub(crate) fn point_simplex(p: DVec3, s: &[DVec3]) -> DVec3 {
    match s.len() {
        1 => s[0],
        2 => segment_segment(p, p, s[0], s[1]).1,
        _ => point_triangle(p, [s[0], s[1], s[2]]),
    }
}

fn edges(s: &[DVec3]) -> Vec<(DVec3, DVec3)> {
    match s.len() {
        2 => vec![(s[0], s[1])],
        3 => vec![(s[0], s[1]), (s[1], s[2]), (s[2], s[0])],
        _ => Vec::new(),
    }
}

/// Genauer Abstand zweier Simplexe mit den nächsten Punkten: Ecke gegen Simplex, Kante gegen
/// Kante und Durchstoßpunkte (dann 0).
pub(crate) fn simplex_simplex(a: &[DVec3], b: &[DVec3]) -> (f64, DVec3, DVec3) {
    let mut best = (f64::INFINITY, a[0], b[0]);
    let mut take = |pa: DVec3, pb: DVec3| {
        let d = pa.distance(pb);
        if d < best.0 {
            best = (d, pa, pb);
        }
    };
    for &v in a {
        take(v, point_simplex(v, b));
    }
    for &v in b {
        take(point_simplex(v, a), v);
    }
    let (ea, eb) = (edges(a), edges(b));
    for &(p, q) in &ea {
        for &(r, s) in &eb {
            let (x, y) = segment_segment(p, q, r, s);
            take(x, y);
        }
    }
    if b.len() == 3 {
        for &(p, q) in &ea {
            if let Some(x) = segment_triangle_hit(p, q, [b[0], b[1], b[2]]) {
                take(x, x);
            }
        }
    }
    if a.len() == 3 {
        for &(p, q) in &eb {
            if let Some(x) = segment_triangle_hit(p, q, [a[0], a[1], a[2]]) {
                take(x, x);
            }
        }
    }
    best
}

/// Untere Schranke für den Abstand der echten Geometrie zweier Stücke, dazu der nächste
/// Grobpunkt auf `a`: Grobabstand minus aller Abweichungen, oder schärfer die Trennung
/// der beiden Stückhüllen entlang der Verbindung der nächsten Punkte (ein gewölbtes Dreieck, das
/// sich nur seitlich wölbt, kommt der anderen Seite dadurch nicht näher), jeweils minus `dev`.
///
/// Warum das eine garantierte Schranke ist: Zu jedem Stück gehört die Menge
/// `X ⊂ H ⊕ Kugel(dev)` mit `H = Hülle{v_i ± dn · m_k}` (Ecken `v_i`, Eckennormalen `m_k`).
/// - Ebene Stücke und Kurvenabschnitte: `dn = 0`, `H` = Dreieck bzw. Sehne, `dev` = größte
///   Pfeilhöhe des Rands (bei ebenen Flächen nur herauswölbende Bögen, die anderen liegen schon im
///   Netz) – jeder echte Punkt liegt höchstens `dev` neben `H`.
/// - Zylinder, Kegel, Kugel: jeder Flächenpunkt `x` über dem Dreieck ist `y + s · r` mit `y` im
///   Dreieck, der Flächennormale `r` im Kegel der Eckennormalen und `|s|` höchstens der Wölbung
///   `w`. Die gemessene Wölbung `b` (größtes Lot an Seitenmitten und Schwerpunkt) unterschätzt eine
///   quadratische Wölbung höchstens um 4/3; liegen die Eckennormalen paarweise in 40° (siehe
///   [`vertex_normals`]), ist `r = Σ μ_k m_k` mit `Σ μ_k ≤ 1 / 0,875`. Also
///   `s · r ∈ Hülle{± dn · m_k}` für `dn = 2 · b ≥ 4/3 · b / 0,875`. Der Randpfeil zählt entlang
///   der Normalen zu `dn`, quer dazu zu `dev`. Ring und alle anderen Fälle (Normalen zu
///   verschieden, Pol, Kegelspitze): alles in `dev`.
/// - Freiform: alles in `dev` (2 · gemessene Wölbung, beim Aufbau gemessen; Knoten und Blätter
///   nutzen dieselbe Abweichung).
///
/// Für zwei konvexe Mengen gilt `abstand(H_a, H_b) ≥ abstand(Dreieck_a, Dreieck_b) − dn_a − dn_b`
/// (`H ⊂ Dreieck ⊕ Kugel(dn)`) und für jede Einheitsrichtung `u`
/// `abstand(H_a, H_b) ≥ min_{H_b} u·x − max_{H_a} u·x` (Stützfunktionen, genau über die Ecken
/// von `H`). Der Abstand der echten Mengen ist höchstens `dev_a + dev_b` kleiner. Die Knoten des
/// Baums nutzen die Hüllbox von `H` (enthält sie) minus größtes `dev` darunter.
pub(crate) fn piece_bound(a: &Piece, b: &Piece) -> (f64, DVec3) {
    let (d, ca, cb) = piece_distance(a, b);
    let mut bound = d - a.dn - b.dn;
    if (a.dn > 0.0 || b.dn > 0.0) && d > 0.0 {
        let u = (cb - ca) / d;
        if let (Some((_, top_a)), Some((low_b, _))) = (a.support(u), b.support(u)) {
            bound = bound.max(low_b - top_a);
        }
    }
    (bound - a.dev - b.dev, ca)
}

/// Grobabstand zweier Stücke mit nächsten Punkten; bei einer Hüllbox der Boxabstand (untere
/// Schranke) und Punkte als Startwerte für die genaue Stufe.
pub(crate) fn piece_distance(a: &Piece, b: &Piece) -> (f64, DVec3, DVec3) {
    match (a.points(), b.points()) {
        (Some(pa), Some(pb)) => simplex_simplex(pa, pb),
        _ => {
            let d = box_distance(a.lo, a.hi, b.lo, b.hi);
            let ca = ((b.lo + b.hi) * 0.5).clamp(a.lo, a.hi);
            let cb = match b.points() {
                Some(pb) => point_simplex(ca, pb),
                None => ((a.lo + a.hi) * 0.5).clamp(b.lo, b.hi),
            };
            let ca = match a.points() {
                Some(pa) => point_simplex(cb, pa),
                None => ca,
            };
            (d, ca, cb)
        }
    }
}

/// Größte Wölbung aus mehreren Abtastwerten. Ein nicht endlicher Wert (Lotsuche gescheitert)
/// macht die Schranke unendlich: Lieber das Stück immer genau prüfen, als das wahre Minimum
/// wegzuschneiden.
fn worst(values: impl IntoIterator<Item = f64>) -> f64 {
    values.into_iter().fold(0.0, |m, v| {
        if v.is_finite() {
            m.max(v)
        } else {
            f64::INFINITY
        }
    })
}

#[cfg(test)]
mod tests {
    use super::{HashSet, curve_samples, face_rough_points, loop_segments, worst};
    use planora_kernel::Surface;
    use planora_kernel::primitives::make_cylinder;
    use planora_math::Tolerance;
    use planora_mesh::{TessellationOptions, tessellate};

    /// Zylindermantel mit Naht: Die Nahtkante steht in der äußeren Schleife zweimal, in
    /// `face_rough_points` und `loop_segments` aber nur einmal.
    #[test]
    fn seam_edge_is_used_once_per_face() {
        let s = make_cylinder(5.0, 10.0, &Tolerance::default()).unwrap();
        let (id, f) = s
            .faces
            .iter()
            .find(|(_, f)| matches!(f.surface, Surface::Cylinder { .. }))
            .unwrap();
        let uses: Vec<_> = f.outer.half_edges.iter().map(|he| he.edge).collect();
        let unique: HashSet<_> = uses.iter().copied().collect();
        assert!(unique.len() < uses.len(), "keine Naht: {uses:?}");
        let first = &s.edges[uses[0]];
        let samples = curve_samples(&first.curve, first.t0, first.t1).count();
        let grid = if f.patch.is_some() { 25 } else { 0 };
        assert_eq!(
            face_rough_points(&s, id).len(),
            unique.len() * samples + grid
        );

        let mesh = tessellate(&s, &TessellationOptions::default()).unwrap();
        let mut seen = HashSet::new();
        let segs = loop_segments(&s, &f.outer, &mesh, &mut seen);
        assert_eq!(seen, unique);
        for e in &unique {
            let curve = &s.edges[*e].curve;
            let n = segs.iter().filter(|x| std::ptr::eq(x.curve, curve)).count();
            let line = mesh
                .edge_lines
                .iter()
                .find(|l| l.edge == *e)
                .expect("Kantenzug");
            assert_eq!(n, line.points.len() - 1, "Kante {e:?}");
        }
        // Ein zweiter Durchlauf mit demselben Satz trägt nichts mehr bei.
        assert!(loop_segments(&s, &f.outer, &mesh, &mut seen).is_empty());
    }

    /// P1-28: Eine Fläche ohne garantiertes Netz (in `Mesh::inexact_faces` oder ohne Netz)
    /// bekommt als Hülle ihren sicheren Quader, keine Schätzung aus Abtastpunkten.
    #[test]
    fn inexact_face_hull_is_the_face_box() {
        use super::{FacePieces, Shape, face_box};
        use planora_mesh::{Discretizer, tessellate_face};
        let s = make_cylinder(5.0, 10.0, &Tolerance::default()).unwrap();
        let disc = Discretizer::new(&s, 0.01);
        for (id, _) in s.faces.iter() {
            let mut mesh = tessellate_face(&s, id, &disc).unwrap();
            mesh.inexact_faces.push(id);
            for m in [Some(&mesh), None] {
                let fp = FacePieces::new(&s, id, m, 0.01);
                assert_eq!(fp.tree.pieces.len(), 1);
                let p = &fp.tree.pieces[0];
                assert!(matches!(p.shape, Shape::Hull));
                assert_eq!((p.lo, p.hi), face_box(&s, id));
                assert_eq!(p.dev, 0.0);
            }
            // Mit genauem Netz: Dreiecke, keine Hülle.
            mesh.inexact_faces.clear();
            let fp = FacePieces::new(&s, id, Some(&mesh), 0.01);
            assert!(fp.tree.pieces.len() > 1);
        }
    }

    #[test]
    fn worst_bulge_is_infinite_when_a_sample_failed() {
        assert_eq!(worst([0.5, 2.0, 1.0]), 2.0);
        assert_eq!(worst([0.5, f64::NAN, 1.0]), f64::INFINITY);
        assert_eq!(worst([f64::NAN]), f64::INFINITY);
        assert_eq!(worst([1.0, f64::INFINITY]), f64::INFINITY);
        assert_eq!(worst([]), 0.0);
    }
}
