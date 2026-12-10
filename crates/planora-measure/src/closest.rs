//! Kürzester Abstand zweier Messelemente: Verzweigen und Abschneiden über die Grobstücke beider
//! Seiten (untere Schranke = Grobabstand minus Abweichung beider Stücke), dann genaues
//! wechselweises Lot auf der echten Geometrie für jedes Paar, das noch besser sein kann.

use crate::coarse::{
    Feature, NodeKind, Part, Piece, Side, Tree, box_distance, checked_hull, piece_bound,
    rough_hull, simplex_simplex, warm_faces,
};
use crate::exact::{point_to_curve, point_to_face_in};
use crate::{Cancel, Closest, Element, MeasureError};
use planora_kernel::{Curve, Face, Id, Solid};
use planora_math::{DVec3, Frame};
use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashMap};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering as AtomicOrdering};

/// Höchstzahl der Runden des wechselweisen Lots.
const MAX_ROUNDS: usize = 100;
/// Ende des wechselweisen Lots: Schritt beider Fußpunkte zusammen (relativ zur Lage).
const STEP: f64 = 1e-12;
/// Ein Paar wird nur noch untersucht, wenn seine Schranke um mehr als das unter dem Besten liegt.
const MARGIN: f64 = 1e-12;
/// Berührung: Ein bester genauer Abstand bis `TOUCH_REL · Lage` (größter Koordinatenbetrag beider
/// Hüllen, mindestens 1) ist Rundungsrest und wird genau 0, etwa bei streifender Berührung.
const TOUCH_REL: f64 = 1e-12;

/// Kürzester Abstand zwischen `a` und `b` mit den beiden Fußpunkten (`a` auf dem ersten Element).
/// `cancel` wird in beiden Stufen regelmäßig gefragt.
pub fn closest(a: &Element, b: &Element, cancel: Cancel) -> Result<Closest, MeasureError> {
    if cancel() {
        return Err(MeasureError::Cancelled);
    }
    // Nicht endliche Eingaben (Punkt im Unendlichen, NaN in Kurve, Fläche oder Ebene) haben
    // keinen Abstand (Z-10a-3).
    let (ha, hb) = (checked_hull(a)?, checked_hull(b)?);
    if let (Element::Plane { frame: fa }, Element::Plane { frame: fb }) = (a, b) {
        return Ok(plane_plane(fa, fb));
    }
    // Jede Seite vernetzt mit ihrer eigenen Sehne (wie beim Vorwärmen, gleicher Schlüssel im
    // Zwischenspeicher). Die Ebene hat keine Hülle und nimmt die der anderen Seite.
    let (ca, cb) = (ha.map(chord), hb.map(chord));
    let (ca, cb) = match (ca, cb) {
        (Some(x), Some(y)) => (x, y),
        (Some(x), None) => (x, x),
        (None, Some(y)) => (y, y),
        (None, None) => return Err(MeasureError::Unsupported),
    };
    // Die Ebene braucht die Hülle der anderen Seite, also diese zuerst.
    let (sa, sb) = if matches!(a, Element::Plane { .. }) {
        let sb = Side::build(b, cb, None, cancel)?;
        let sa = Side::build(a, ca, Some(sb.hull()), cancel)?;
        (sa, sb)
    } else {
        let sa = Side::build(a, ca, None, cancel)?;
        let sb = Side::build(b, cb, Some(sa.hull()), cancel)?;
        (sa, sb)
    };
    search(&sa, &sb, cancel)
}

/// Baut das Grobnetz eines Elements vorab (ohne zu messen) und legt es in den Zwischenspeicher, so
/// dass ein folgendes [`closest`] mit diesem Element die Vernetzung spart (etwa beim Klick auf die
/// erste Auswahl). Nur Flächen und Körper werden zwischengespeichert; alle anderen Elemente sind
/// billig und hier ohne Wirkung. Die Sehne ist [`element_chord`], dieselbe wie in [`closest`]
/// (unabhängig vom zweiten Element, also auch weit vom Ursprung und bei sehr kleinen Körpern).
pub fn warm(element: &Element, cancel: Cancel) -> Result<(), MeasureError> {
    let (solid, faces): (&Arc<Solid>, Vec<Id<Face>>) = match element {
        Element::Face { solid, face } => (solid, vec![*face]),
        Element::Body { solid } => (solid, solid.faces.iter().map(|(id, _)| id).collect()),
        _ => return Ok(()),
    };
    let sehne = element_chord(element).ok_or(MeasureError::Unsupported)?;
    warm_faces(solid, &faces, sehne, cancel)
}

/// Sehne des Grobnetzes eines Elements aus seiner eigenen Hülle (siehe [`chord`]); `None` für
/// die unbeschränkte Ebene. [`warm`] und [`closest`] nutzen beide diese Sehne, damit der
/// Zwischenspeicher (Schlüssel: Körper und Sehne) beim Messen trifft.
pub(crate) fn element_chord(el: &Element) -> Option<f64> {
    rough_hull(el).map(chord)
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

/// Was ein Eintrag der Warteschlange bezeichnet.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Level {
    /// Schon grob gemessenes Stückpaar der Gruppen `ga`, `gb`, mit dem nächsten Grobpunkt auf
    /// der ersten Seite (Startwert).
    Pair { ga: u32, gb: u32 },
    /// Knotenpaar in den Stückbäumen der Gruppen `ga`, `gb`.
    Pieces { ga: u32, gb: u32 },
    /// Inneres Knotenpaar in den Gruppenbäumen der Seiten.
    Groups,
    /// Gruppenpaar (Blätter der Gruppenbäume, `a`, `b` = Gruppen), noch nicht vernetzt.
    GroupPair,
}

/// Eintrag der Warteschlange.
struct Entry {
    bound: f64,
    /// Reihenfolge: Schrankenstufe (Schlüssel in Schritten von [`MARGIN`], abgerundet; Schlüssel
    /// = Schranke, bei schon vernetzten Stücken minus [`MARGIN`]), dann Art, dann Kosten (siehe
    /// [`Entry::cmp`]).
    step: f64,
    rank: u8,
    cost: u64,
    a: u32,
    b: u32,
    level: Level,
    /// Nächster Grobpunkt auf der ersten Seite (nur bei [`Level::Pair`]).
    ca: DVec3,
}

impl Entry {
    fn new(bound: f64, a: u32, b: u32, level: Level) -> Entry {
        let rank = match level {
            Level::Pair { .. } => 0,
            Level::Pieces { .. } => 1,
            Level::Groups => 2,
            Level::GroupPair => 3,
        };
        // Schon vernetzte Stücke um einen Spielraum vorgezogen: Ihre Schranke ist beim Aufteilen
        // oft um Rundung größer geworden als die des Gruppenpaars, sie gehören aber noch zur
        // selben Stufe.
        let key = if rank <= 1 { bound - MARGIN } else { bound };
        Entry {
            bound,
            step: (key / MARGIN).floor(),
            rank,
            cost: 0,
            a,
            b,
            level,
            ca: DVec3::ZERO,
        }
    }

    /// Untere Grenze der Schranken aller Einträge, die nach diesem kommen (jede Schranke ist
    /// mindestens ihr Schlüssel, und der ist mindestens die Stufe).
    fn floor(&self) -> f64 {
        self.step * MARGIN
    }
}

impl PartialEq for Entry {
    fn eq(&self, o: &Self) -> bool {
        self.cmp(o) == Ordering::Equal
    }
}
impl Eq for Entry {}
impl PartialOrd for Entry {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}
impl Ord for Entry {
    // Kleinste Schrankenstufe zuerst (BinaryHeap ist ein Max-Heap). Innerhalb einer Stufe (die
    // Schranken unterscheiden sich um weniger als `MARGIN`, etwa viele gleich weite Flächen):
    // erst schon vernetzte Stücke, dann die Gruppenbäume ganz aufteilen, dann die Gruppenpaare,
    // die billigsten zuerst (Ebenen vor gekrümmten Flächen, wenige Halbkanten vor vielen). Ein
    // gefundener Abstand schneidet dann den Rest der Stufe ab, ohne dass große Flächen nur
    // wegen der Reihenfolge vernetzt werden.
    fn cmp(&self, o: &Self) -> Ordering {
        o.step
            .total_cmp(&self.step)
            .then_with(|| o.rank.cmp(&self.rank))
            .then_with(|| o.cost.cmp(&self.cost))
            .then_with(|| o.bound.total_cmp(&self.bound))
    }
}

fn node_bound(ta: &Tree, i: u32, tb: &Tree, j: u32) -> f64 {
    let (na, nb) = (&ta.nodes[i as usize], &tb.nodes[j as usize]);
    box_distance(na.lo, na.hi, nb.lo, nb.hi) - na.dev - nb.dev
}

/// Eintrag für das Knotenpaar `i`, `j` der Gruppenbäume: inneres Paar oder Gruppenpaar mit
/// Kosten (siehe [`Side::group_cost`]).
fn group_entry(sa: &Side, i: u32, sb: &Side, j: u32) -> Entry {
    let bound = node_bound(&sa.tree, i, &sb.tree, j);
    let (na, nb) = (&sa.tree.nodes[i as usize], &sb.tree.nodes[j as usize]);
    let (NodeKind::Leaf(pi), NodeKind::Leaf(pj)) = (na.kind, nb.kind) else {
        return Entry::new(bound, i, j, Level::Groups);
    };
    let (ga, gb) = (
        sa.tree.pieces[pi as usize].feature,
        sb.tree.pieces[pj as usize].feature,
    );
    let mut e = Entry::new(bound, ga, gb, Level::GroupPair);
    let ((ka, ca), (kb, cb)) = (sa.group_cost(ga), sb.group_cost(gb));
    e.cost = (u64::from(ka) + u64::from(kb)) << 32 | (u64::from(ca) + u64::from(cb));
    e
}

/// Verzweigen und Abschneiden in zwei Stufen: erst über die Gruppen (Flächen mit ihrem sicheren
/// Quader), dann über die Grobstücke der Gruppenpaare. Eine Fläche wird erst vernetzt, wenn ein
/// Gruppenpaar mit ihr eine Schranke unter dem besten bisherigen Abstand (minus [`MARGIN`]) hat.
fn search(sa: &Side, sb: &Side, cancel: Cancel) -> Result<Closest, MeasureError> {
    let (ha, hb) = (sa.hull(), sb.hull());
    // Größenmaß aus den endlichen Hüllkoordinaten (eine unbeschränkte Hülle, etwa eine Fläche
    // ohne Rand, darf die Berührungsgrenze nicht unendlich machen).
    let scale = [ha.0, ha.1, hb.0, hb.1]
        .iter()
        .flat_map(|p| p.to_array())
        .filter(|c| c.is_finite())
        .map(f64::abs)
        .fold(1.0, f64::max);
    let touch = TOUCH_REL * scale;

    let mut best = Closest {
        distance: f64::INFINITY,
        a: DVec3::ZERO,
        b: DVec3::ZERO,
    };
    let mut heap = BinaryHeap::new();
    heap.push(group_entry(sa, 0, sb, 0));
    while let Some(e) = heap.pop() {
        // Alle folgenden Einträge haben eine Schranke ab `e.floor()`.
        if e.floor() >= best.distance - MARGIN {
            break;
        }
        if e.bound >= best.distance - MARGIN {
            continue;
        }
        if cancel() {
            return Err(MeasureError::Cancelled);
        }
        let mut push = |e: Entry| {
            if e.bound < best.distance - MARGIN {
                heap.push(e);
            }
        };
        let (ta, tb, ga, gb) = match e.level {
            Level::Pair { ga, gb } => {
                let (fa, fb) = (sa.part(ga), sb.part(gb));
                let (pa, pb) = (
                    &fa.tree().pieces[e.a as usize],
                    &fb.tree().pieces[e.b as usize],
                );
                let r = refine(fa, pa, fb, pb, e.ca);
                if r.distance < best.distance {
                    best = r;
                }
                // Rundungsrest einer Berührung: nichts kann mehr näher kommen.
                if best.distance <= touch {
                    break;
                }
                continue;
            }
            Level::GroupPair => {
                // Gruppenpaar: erst jetzt die Grobstücke beider Gruppen (Vernetzen bei Bedarf).
                let (fa, fb) = (sa.part(e.a).tree(), sb.part(e.b).tree());
                let pieces = Level::Pieces { ga: e.a, gb: e.b };
                push(Entry::new(node_bound(fa, 0, fb, 0), 0, 0, pieces));
                continue;
            }
            Level::Pieces { ga, gb } => (sa.part(ga).tree(), sb.part(gb).tree(), ga, gb),
            Level::Groups => (&sa.tree, &sb.tree, 0, 0),
        };
        let (na, nb) = (&ta.nodes[e.a as usize], &tb.nodes[e.b as usize]);
        match (na.kind, nb.kind) {
            (NodeKind::Leaf(i), NodeKind::Leaf(j)) => {
                // Nur Stückbäume: Blattpaare der Gruppenbäume sind schon Gruppenpaare.
                let (pa, pb) = (&ta.pieces[i as usize], &tb.pieces[j as usize]);
                let (bound, ca) = piece_bound(pa, pb);
                let mut pair = Entry::new(bound, i, j, Level::Pair { ga, gb });
                pair.ca = ca;
                push(pair);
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
                    push(match e.level {
                        Level::Groups => group_entry(sa, i, sb, j),
                        level => Entry::new(node_bound(ta, i, tb, j), i, j, level),
                    });
                }
            }
        }
    }
    if best.distance <= touch {
        best.distance = 0.0;
    }
    if best.distance.is_finite() {
        Ok(best)
    } else {
        Err(MeasureError::Unsupported)
    }
}

/// Startwert der Freiform-Lotsuche (Parameter des letzten Fußpunkts).
type Hint = Option<(f64, f64)>;

/// Gerechnete und wiederverwendete Lote (nur für Tests, siehe [`foot_stats`]).
static FEET_COMPUTED: AtomicU64 = AtomicU64::new(0);
static FEET_REUSED: AtomicU64 = AtomicU64::new(0);

/// `(gerechnete, wiederverwendete)` Lote der genauen Stufe, über alle Threads.
pub(crate) fn foot_stats() -> (u64, u64) {
    (
        FEET_COMPUTED.load(AtomicOrdering::Relaxed),
        FEET_REUSED.load(AtomicOrdering::Relaxed),
    )
}

/// Lote eines [`refine`]-Aufrufs je `(Seite, Punktbits)`: Ein schon gefälltes Lot (etwa beim
/// eingeschwungenen wechselweisen Lot oder in der Liniensuche) wird nicht neu gerechnet, samt
/// Startwert danach.
#[derive(Default)]
struct Feet {
    known: HashMap<(bool, [u64; 3]), (DVec3, Hint)>,
}

impl Feet {
    /// Lot auf die Seite `b` (`false` = erste Seite).
    fn foot(&mut self, b: bool, part: &Part, piece: &Piece, x: DVec3, hint: &mut Hint) -> DVec3 {
        let key = (b, x.to_array().map(f64::to_bits));
        if let Some(&(f, h)) = self.known.get(&key) {
            FEET_REUSED.fetch_add(1, AtomicOrdering::Relaxed);
            *hint = h;
            return f;
        }
        FEET_COMPUTED.fetch_add(1, AtomicOrdering::Relaxed);
        let f = foot(part, piece, x, hint);
        self.known.insert(key, (f, *hint));
        f
    }
}

/// Fußpunkt des Lots von `x` auf die echte Geometrie des Stücks.
fn foot(side: &Part, piece: &Piece, x: DVec3, hint: &mut Hint) -> DVec3 {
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
fn as_simplex(side: &Part, piece: &Piece) -> Option<Vec<DVec3>> {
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

/// Höchstzahl der Verdopplungen bzw. Teilungen in [`stretch`].
const STRETCH_STEPS: usize = 60;
/// Ende des Goldenen Schnitts in [`stretch`]: Intervall relativ zum Faktor.
const STRETCH_REL: f64 = 1e-12;

/// Linienweise Suche für das wechselweise Lot, wenn es fast nicht mehr schneller wird (streifende
/// Berührung: die Schritte schrumpfen nur mit der dritten Potenz). Ab `p` in Richtung `d` den
/// Faktor `λ` verdoppeln, solange das Paar `(Fuß_a(p + λ d), Fuß_b(…))` näher rückt, dann im
/// letzten Intervall per Goldenem Schnitt eingrenzen. Liefert das beste Paar mit seinen
/// Startwerten, `None` wenn schon der erste Schritt nicht näher bringt.
#[allow(clippy::too_many_arguments)]
fn stretch(
    feet: &mut Feet,
    sa: &Part,
    pa: &Piece,
    sb: &Part,
    pb: &Piece,
    p: DVec3,
    d: DVec3,
    hints: (Hint, Hint),
) -> Option<(DVec3, DVec3, (Hint, Hint))> {
    let mut eval = |lambda: f64| {
        let (mut ta, mut tb) = hints;
        let x = feet.foot(false, sa, pa, p + d * lambda, &mut ta);
        let y = feet.foot(true, sb, pb, x, &mut tb);
        (x.distance(y), x, y, (ta, tb))
    };
    let mut best = eval(1.0);
    let start = eval(0.0).0;
    if best.0 >= start {
        return None;
    }
    // Klammer um das Minimum: verdoppeln, bis es wieder weiter wird; das Minimum liegt dann
    // zwischen dem vorletzten und dem letzten Faktor (beim ersten Mal zwischen 0 und 2).
    let mut cur = 1.0;
    for _ in 0..STRETCH_STEPS {
        let r = eval(2.0 * cur);
        if r.0 >= best.0 {
            break;
        }
        best = r;
        cur *= 2.0;
    }
    let (mut a, mut b) = (if cur == 1.0 { 0.0 } else { 0.5 * cur }, 2.0 * cur);
    // Goldener Schnitt.
    const G: f64 = 0.618_033_988_749_894_9;
    let mut x1 = b - G * (b - a);
    let mut x2 = a + G * (b - a);
    let (mut f1, mut f2) = (eval(x1), eval(x2));
    for _ in 0..STRETCH_STEPS {
        if f1.0 < f2.0 {
            b = x2;
            (x2, f2) = (x1, f1);
            x1 = b - G * (b - a);
            f1 = eval(x1);
        } else {
            a = x1;
            (x1, f1) = (x2, f2);
            x2 = a + G * (b - a);
            f2 = eval(x2);
        }
        if b - a <= STRETCH_REL * b {
            break;
        }
    }
    for r in [f1, f2] {
        if r.0 < best.0 {
            best = r;
        }
    }
    Some((best.1, best.2, best.3))
}

/// Genaue Stufe für ein Stückpaar, Start beim nächsten Grobpunkt `ca` der ersten Seite.
fn refine(sa: &Part, pa: &Piece, sb: &Part, pb: &Piece, ca: DVec3) -> Closest {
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
    let mut feet = Feet::default();
    let mut p = feet.foot(false, sa, pa, ca, &mut ha);
    let mut q = feet.foot(true, sb, pb, p, &mut hb);
    let mut best = make(p, q);
    let mut last_step = DVec3::ZERO;
    for round in 0..MAX_ROUNDS {
        let mut p2 = feet.foot(false, sa, pa, q, &mut ha);
        let mut q2 = feet.foot(true, sb, pb, p2, &mut hb);
        // Das wechselweise Lot nähert sich zwischen fast parallelen Flächen nur linear: aus zwei
        // gleichgerichteten Schritten den Grenzwert schätzen (Aitken), darauf loten und nur
        // übernehmen, wenn das Paar dadurch näher rückt.
        let d2 = p2 - p;
        let rho = d2.length() / last_step.length();
        if round % 3 == 2 && rho > 0.0 && d2.dot(last_step) > 0.0 {
            if rho < 0.95 {
                let (mut ta, mut tb) = (ha, hb);
                let p3 = feet.foot(false, sa, pa, p2 + d2 * (rho / (1.0 - rho)), &mut ta);
                let q3 = feet.foot(true, sb, pb, p3, &mut tb);
                if p3.distance(q3) < p2.distance(q2) {
                    (p2, q2, ha, hb) = (p3, q3, ta, tb);
                }
            } else if let Some(r) = stretch(&mut feet, sa, pa, sb, pb, p2, d2, (ha, hb)) {
                // Kaum noch schneller als der vorige Schritt (streifende Berührung, etwa Zylinder
                // auf Ebene): in Schrittrichtung weiter suchen.
                if r.0.distance(r.1) < p2.distance(q2) {
                    (p2, q2, (ha, hb)) = r;
                }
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
