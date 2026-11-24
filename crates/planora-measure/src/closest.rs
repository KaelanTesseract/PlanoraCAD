//! Kürzester Abstand zweier Messelemente: Verzweigen und Abschneiden über die Grobstücke beider
//! Seiten (untere Schranke = Grobabstand minus Abweichung beider Stücke), dann genaues
//! wechselweises Lot auf der echten Geometrie für jedes Paar, das noch besser sein kann.

use crate::coarse::{
    Feature, NodeKind, Piece, Side, box_distance, piece_bound, rough_hull, simplex_simplex,
    warm_faces,
};
use crate::exact::{point_to_curve, point_to_face_in};
use crate::{Cancel, Closest, Element, MeasureError};
use planora_kernel::{Curve, Face, Id, Solid};
use planora_math::{DVec3, Frame};
use std::cmp::Ordering;
use std::collections::BinaryHeap;
use std::sync::Arc;

/// Höchstzahl der Runden des wechselweisen Lots.
const MAX_ROUNDS: usize = 100;
/// Ende des wechselweisen Lots: Schritt beider Fußpunkte zusammen (relativ zur Lage).
const STEP: f64 = 1e-12;
/// Ein Paar wird nur noch untersucht, wenn seine Schranke um mehr als das unter dem Besten liegt.
const MARGIN: f64 = 1e-12;
/// Berührung: Grobabstand 0 und genaues Ergebnis darunter → Abstand 0.
const TOUCH: f64 = 1e-9;

/// Kürzester Abstand zwischen `a` und `b` mit den beiden Fußpunkten (`a` auf dem ersten Element).
/// `cancel` wird in beiden Stufen regelmäßig gefragt.
pub fn closest(a: &Element, b: &Element, cancel: Cancel) -> Result<Closest, MeasureError> {
    if cancel() {
        return Err(MeasureError::Cancelled);
    }
    if let (Element::Plane { frame: fa }, Element::Plane { frame: fb }) = (a, b) {
        return Ok(plane_plane(fa, fb));
    }
    let hull = [rough_hull(a), rough_hull(b)]
        .into_iter()
        .flatten()
        .reduce(|(l1, h1), (l2, h2)| (l1.min(l2), h1.max(h2)))
        .ok_or(MeasureError::Unsupported)?;
    let sehne = chord(hull);
    // Die Ebene braucht die Hülle der anderen Seite, also diese zuerst.
    let (sa, sb) = if matches!(a, Element::Plane { .. }) {
        let sb = Side::build(b, sehne, None, cancel)?;
        let sa = Side::build(a, sehne, Some(sb.hull()), cancel)?;
        (sa, sb)
    } else {
        let sa = Side::build(a, sehne, None, cancel)?;
        let sb = Side::build(b, sehne, Some(sa.hull()), cancel)?;
        (sa, sb)
    };
    search(&sa, &sb, cancel)
}

/// Baut das Grobnetz eines Elements vorab (ohne zu messen) und legt es in den Zwischenspeicher, so
/// dass ein folgendes [`closest`] mit diesem Element die Vernetzung spart (etwa beim Klick auf die
/// erste Auswahl). Nur Flächen und Körper werden zwischengespeichert; alle anderen Elemente sind
/// billig und hier ohne Wirkung. Die Sehne wird aus der Hülle dieses Elements allein bestimmt;
/// sie stimmt mit der des Paars überein, sobald die Hüllendiagonale des Elements mindestens 1 mm
/// ist (dann ist die Sehne in beiden Fällen 0,01 mm), sonst bleibt nur der Vorteil des Netzes aus.
pub fn warm(element: &Element, cancel: Cancel) -> Result<(), MeasureError> {
    let (solid, faces): (&Arc<Solid>, Vec<Id<Face>>) = match element {
        Element::Face { solid, face } => (solid, vec![*face]),
        Element::Body { solid } => (solid, solid.faces.iter().map(|(id, _)| id).collect()),
        _ => return Ok(()),
    };
    let (lo, hi) = rough_hull(element).ok_or(MeasureError::Unsupported)?;
    let sehne = chord((lo, hi));
    warm_faces(solid, &faces, sehne, cancel)
}

/// Sehne des Grobnetzes: `min(0,01 · Hüllendiagonale, 0,01)`, nach unten begrenzt auf
/// `1e-6 · max(1, größter Koordinatenbetrag)` (Längentoleranz des Kerns) (eine entartete Hülle, etwa eine Fläche ohne
/// Randpunkte gegen einen Punkt, gäbe sonst 0 an das Vernetzen weiter).
fn chord((lo, hi): (DVec3, DVec3)) -> f64 {
    let scale = lo.abs().max(hi.abs()).max_element().max(1.0);
    (0.01 * (hi - lo).length()).min(0.01).max(1e-6 * scale)
}

/// Zwei unbeschränkte Ebenen: parallel → Abstand der Ebenen, sonst schneiden sie sich.
fn plane_plane(fa: &Frame, fb: &Frame) -> Closest {
    let n = fa.z.cross(fb.z);
    if n.length() <= 1e-12 {
        let a = fa.origin;
        let b = a - fb.z * (a - fb.origin).dot(fb.z);
        return Closest {
            distance: a.distance(b),
            a,
            b,
        };
    }
    // Punkt der Schnittgeraden: Ursprung von `a` in seiner Ebene auf die andere geschoben.
    let dir = fa.z.cross(n).normalize();
    let a = fa.origin + dir * ((fb.origin - fa.origin).dot(fb.z) / dir.dot(fb.z));
    Closest {
        distance: 0.0,
        a,
        b: a,
    }
}

/// Eintrag der Warteschlange: Knotenpaar oder schon grob gemessenes Stückpaar.
struct Entry {
    bound: f64,
    a: u32,
    b: u32,
    /// `Some` = Stückpaar mit dem nächsten Grobpunkt auf der ersten Seite (Startwert).
    pair: Option<DVec3>,
}

impl PartialEq for Entry {
    fn eq(&self, o: &Self) -> bool {
        self.bound.total_cmp(&o.bound) == Ordering::Equal
    }
}
impl Eq for Entry {}
impl PartialOrd for Entry {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}
impl Ord for Entry {
    // Kleinste Schranke zuerst (BinaryHeap ist ein Max-Heap).
    fn cmp(&self, o: &Self) -> Ordering {
        o.bound.total_cmp(&self.bound)
    }
}

fn search(sa: &Side, sb: &Side, cancel: Cancel) -> Result<Closest, MeasureError> {
    let node_bound = |i: u32, j: u32| {
        let (na, nb) = (&sa.nodes[i as usize], &sb.nodes[j as usize]);
        box_distance(na.lo, na.hi, nb.lo, nb.hi) - na.dev - nb.dev
    };
    let (ha, hb) = (sa.hull(), sb.hull());
    let scale = [ha.0, ha.1, hb.0, hb.1]
        .iter()
        .map(|p| p.abs().max_element())
        .fold(1.0, f64::max);
    let touch_coarse = 1e-12 * scale;

    let mut best = Closest {
        distance: f64::INFINITY,
        a: DVec3::ZERO,
        b: DVec3::ZERO,
    };
    let mut touching = false;
    let mut heap = BinaryHeap::new();
    heap.push(Entry {
        bound: node_bound(0, 0),
        a: 0,
        b: 0,
        pair: None,
    });
    while let Some(e) = heap.pop() {
        if e.bound >= best.distance - MARGIN {
            break;
        }
        if cancel() {
            return Err(MeasureError::Cancelled);
        }
        if let Some(ca) = e.pair {
            let (pa, pb) = (&sa.pieces[e.a as usize], &sb.pieces[e.b as usize]);
            let r = refine(sa, pa, sb, pb, ca);
            if r.distance < best.distance {
                best = r;
            }
            if touching && best.distance < TOUCH {
                best.distance = 0.0;
                break;
            }
            continue;
        }
        let (na, nb) = (&sa.nodes[e.a as usize], &sb.nodes[e.b as usize]);
        match (na.kind, nb.kind) {
            (NodeKind::Leaf(i), NodeKind::Leaf(j)) => {
                let (pa, pb) = (&sa.pieces[i as usize], &sb.pieces[j as usize]);
                let (bound, d, ca) = piece_bound(pa, pb);
                if d <= touch_coarse {
                    touching = true;
                }
                if bound < best.distance - MARGIN {
                    heap.push(Entry {
                        bound,
                        a: i,
                        b: j,
                        pair: Some(ca),
                    });
                }
            }
            (ka, kb) => {
                // Den größeren Knoten teilen (Blätter nie).
                let split_a = match (ka, kb) {
                    (NodeKind::Inner(..), NodeKind::Leaf(_)) => true,
                    (NodeKind::Leaf(_), _) => false,
                    _ => (na.hi - na.lo).length_squared() >= (nb.hi - nb.lo).length_squared(),
                };
                let children: [(u32, u32); 2] = match (split_a, ka, kb) {
                    (true, NodeKind::Inner(l, r), _) => [(l, e.b), (r, e.b)],
                    (false, _, NodeKind::Inner(l, r)) => [(e.a, l), (e.a, r)],
                    _ => unreachable!("nur innere Knoten werden geteilt"),
                };
                for (i, j) in children {
                    let bound = node_bound(i, j);
                    if bound < best.distance - MARGIN {
                        heap.push(Entry {
                            bound,
                            a: i,
                            b: j,
                            pair: None,
                        });
                    }
                }
            }
        }
    }
    if best.distance.is_finite() {
        Ok(best)
    } else {
        Err(MeasureError::Unsupported)
    }
}

/// Startwert der Freiform-Lotsuche (Parameter des letzten Fußpunkts).
type Hint = Option<(f64, f64)>;

/// Fußpunkt des Lots von `x` auf die echte Geometrie des Stücks.
fn foot(side: &Side, piece: &Piece, x: DVec3, hint: &mut Hint) -> DVec3 {
    match &side.features[piece.feature as usize] {
        Feature::Point(p) => *p,
        Feature::Curve { curve, t0, t1 } => point_to_curve(curve, *t0, *t1, x).b,
        Feature::Face { solid, data } => {
            let (c, next) = point_to_face_in(solid, &data.ctx, x, *hint);
            *hint = next;
            c.b
        }
        Feature::Plane(f) => x - f.z * (x - f.origin).dot(f.z),
        Feature::Region(r) => r.foot(x),
        Feature::Triangle => crate::coarse::point_simplex(x, piece.points().unwrap_or(&[x])),
    }
}

/// Geometrie, die selbst ein Simplex ist (Netzdreieck, gerade Kante): genau ohne Iteration.
fn as_simplex(side: &Side, piece: &Piece) -> Option<Vec<DVec3>> {
    match &side.features[piece.feature as usize] {
        Feature::Triangle => piece.points().map(<[DVec3]>::to_vec),
        Feature::Curve {
            curve: c @ Curve::Line { .. },
            t0,
            t1,
        } => Some(vec![c.point(*t0), c.point(*t1)]),
        _ => None,
    }
}

/// Ebene gegen Simplex: kleinster Eckenabstand, 0 bei Seitenwechsel.
fn plane_simplex(f: &Frame, s: &[DVec3]) -> (DVec3, DVec3) {
    let h: Vec<f64> = s.iter().map(|p| (*p - f.origin).dot(f.z)).collect();
    for i in 0..s.len() {
        let j = (i + 1) % s.len();
        if h[i] == 0.0 {
            return (s[i], s[i]);
        }
        if (h[i] < 0.0) != (h[j] < 0.0) && h[j] != 0.0 {
            let x = s[i] + (s[j] - s[i]) * (h[i] / (h[i] - h[j]));
            let x = x - f.z * (x - f.origin).dot(f.z);
            return (x, x);
        }
    }
    let k = (0..s.len())
        .min_by(|&i, &j| h[i].abs().total_cmp(&h[j].abs()))
        .unwrap_or(0);
    (s[k] - f.z * h[k], s[k])
}

fn make(a: DVec3, b: DVec3) -> Closest {
    Closest {
        distance: a.distance(b),
        a,
        b,
    }
}

/// Genaue Stufe für ein Stückpaar, Start beim nächsten Grobpunkt `ca` der ersten Seite.
fn refine(sa: &Side, pa: &Piece, sb: &Side, pb: &Piece, ca: DVec3) -> Closest {
    let (fa, fb) = (
        &sa.features[pa.feature as usize],
        &sb.features[pb.feature as usize],
    );
    // Punkt: das Lot auf die andere Seite ist schon das Ergebnis.
    let (mut ha, mut hb): (Hint, Hint) = (None, None);
    if let Feature::Point(p) = fa {
        return make(*p, foot(sb, pb, *p, &mut hb));
    }
    if let Feature::Point(q) = fb {
        return make(foot(sa, pa, *q, &mut ha), *q);
    }
    let (xa, xb) = (as_simplex(sa, pa), as_simplex(sb, pb));
    if let (Some(a), Some(b)) = (&xa, &xb) {
        let (_, p, q) = simplex_simplex(a, b);
        return make(p, q);
    }
    if let (Feature::Plane(f), Some(b)) = (fa, &xb) {
        let (p, q) = plane_simplex(f, b);
        return make(p, q);
    }
    if let (Some(a), Feature::Plane(f)) = (&xa, fb) {
        let (q, p) = plane_simplex(f, a);
        return make(p, q);
    }
    // Wechselweises Lot. Fällt ein Fuß aus der beschnittenen Fläche, liefert `point_to_face`
    // den nächsten Randpunkt: das Paar läuft dann gegen die Randkanten weiter.
    let mut p = foot(sa, pa, ca, &mut ha);
    let mut q = foot(sb, pb, p, &mut hb);
    let mut best = make(p, q);
    let mut last_step = DVec3::ZERO;
    for round in 0..MAX_ROUNDS {
        let mut p2 = foot(sa, pa, q, &mut ha);
        let mut q2 = foot(sb, pb, p2, &mut hb);
        // Das wechselweise Lot nähert sich zwischen fast parallelen Flächen nur linear: aus zwei
        // gleichgerichteten Schritten den Grenzwert schätzen (Aitken), darauf loten und nur
        // übernehmen, wenn das Paar dadurch näher rückt.
        let d2 = p2 - p;
        let rho = d2.length() / last_step.length();
        if round % 3 == 2 && rho > 0.0 && rho < 0.95 && d2.dot(last_step) > 0.0 {
            let (mut ta, mut tb) = (ha, hb);
            let p3 = foot(sa, pa, p2 + d2 * (rho / (1.0 - rho)), &mut ta);
            let q3 = foot(sb, pb, p3, &mut tb);
            if p3.distance(q3) < p2.distance(q2) {
                (p2, q2, ha, hb) = (p3, q3, ta, tb);
            }
        }
        last_step = d2;
        let c = make(p2, q2);
        if c.distance < best.distance {
            best = c;
        }
        let step = p2.distance(p) + q2.distance(q);
        let scale = p2.abs().max_element().max(q2.abs().max_element()).max(1.0);
        p = p2;
        q = q2;
        if step < STEP * scale {
            break;
        }
    }
    best
}
