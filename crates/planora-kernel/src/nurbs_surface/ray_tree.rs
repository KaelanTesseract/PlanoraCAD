//! Merken der Flickenunterteilung für viele Strahlen gegen dieselben Flächen (Zeichnungsansicht):
//! Teilflicken, Hüllquader, Ebenheit und Normale der Flickenmitte hängen nur von der Fläche ab,
//! nicht vom Strahl. Ein [`RayTree`] behält sie, bis er voll ist; das Ergebnis eines Strahls ist
//! mit und ohne Speicher dasselbe.
//!
//! Der Speicher gehört dem Aufrufer ([`RayStore`]), nicht der Fläche: Er ist je Ansicht begrenzt
//! und mit ihr wieder frei. Boolesche Operationen benutzen ihn nicht; ihre Strahlen
//! ([`NurbsSurfaceData::ray_hits_checked`]) unterteilen wie bisher jedes Mal neu und zählen dabei
//! dieselbe Arbeit.

use super::NurbsSurfaceData;
use planora_math::DVec3;
use planora_math::nurbs::BezierPatch;
use std::cell::{Cell, OnceCell, RefCell};
use std::ops::Deref;
use std::rc::Rc;

/// Höchstzahl behaltener Teilflicken je Fläche; danach beginnt ihr Baum beim nächsten Strahl neu.
/// Gemessen an 20 modellierten Gängen (166 Flächen): 512 braucht 37 bis 53 MB je Ansicht, 2048 rund
/// 190 bis 233 MB und ist nur bis zu einem Sechstel schneller.
const MAX_KEPT_NODES: usize = 512;
/// Beginnt ein Baum nach weniger Strahlen neu, darf er danach doppelt so viel behalten, bis zum
/// [`MOST_GROWTH`]-Fachen: Strahlen, die weit an der Fläche entlang laufen, brauchen je bis zu tausend
/// Flicken und die nächsten fast dieselben (Gewindeflanken bei gekippter Achse: dreimal so schnell).
const FEW_RAYS: usize = 64;
const MOST_GROWTH: usize = 32;
/// Wölbt sich ein Flicken in einer Richtung so viel stärker als in der anderen, teilt
/// [`Roots::split_bent`] nur diese.
const BENT_RATIO: f64 = 2.0;
/// Zuschlag je Speicherblock für die Verwaltung des Speichers (Schätzung).
const BLOCK_OVERHEAD: usize = 16;

/// Flicken der Unterteilung mit den Werten, die jeder Strahl braucht.
pub struct RayNode {
    pub patch: BezierPatch,
    /// Hüllquader der Kontrollpunkte.
    pub lo: DVec3,
    pub hi: DVec3,
    flatness: OnceCell<f64>,
    normal: OnceCell<DVec3>,
    slab: OnceCell<(DVec3, f64, f64)>,
    children: OnceCell<Box<[RayNode; 4]>>,
    /// Hälften, wenn der Flicken nur in einer Richtung geteilt wird ([`Roots::split_bent`]).
    halves: OnceCell<Box<[RayNode; 2]>>,
}

impl RayNode {
    fn new(patch: BezierPatch) -> RayNode {
        let (lo, hi) = patch.bounds();
        RayNode {
            patch,
            lo,
            hi,
            flatness: OnceCell::new(),
            normal: OnceCell::new(),
            slab: OnceCell::new(),
            children: OnceCell::new(),
            halves: OnceCell::new(),
        }
    }

    /// Wölbt sich der Flicken quer zur Schicht über [`BENT_RATIO`]-mal so stark in `u`
    /// (`Some(true)`) oder in `v` (`Some(false)`) wie in der anderen Richtung? Maß ist der größte
    /// Abstand der Kontrollpunkte einer Reihe von der Verbindung ihrer Enden.
    fn bent_along(&self, s: &NurbsSurfaceData) -> Option<bool> {
        let n = self.slab(s).0;
        let (du, dv) = (self.patch.degree_u, self.patch.degree_v);
        let h = |i: usize, j: usize| n.dot(self.patch.control[i * (dv + 1) + j]);
        let (mut u, mut v) = (0.0_f64, 0.0_f64);
        for i in 0..=du {
            for j in 0..=dv {
                let (x, y) = (i as f64 / du as f64, j as f64 / dv as f64);
                u = u.max((h(i, j) - h(0, j) * (1.0 - x) - h(du, j) * x).abs());
                v = v.max((h(i, j) - h(i, 0) * (1.0 - y) - h(i, dv) * y).abs());
            }
        }
        if u > BENT_RATIO * v {
            Some(true)
        } else if v > BENT_RATIO * u {
            Some(false)
        } else {
            None
        }
    }

    /// Schicht quer zu `NurbsSurface::normal` in der Flickenmitte, in der alle Kontrollpunkte
    /// liegen: `(Normale, kleinster, größter Wert)`; die Normale ist null an Polen.
    pub fn slab(&self, s: &NurbsSurfaceData) -> (DVec3, f64, f64) {
        *self.slab.get_or_init(|| {
            let (u, v) = self.center();
            let n = s.surface().normal(u, v);
            let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
            for c in &self.patch.control {
                let x = n.dot(*c);
                lo = lo.min(x);
                hi = hi.max(x);
            }
            (n, lo, hi)
        })
    }

    /// Parameter der Flickenmitte.
    pub fn center(&self) -> (f64, f64) {
        let q = &self.patch;
        (0.5 * (q.u.0 + q.u.1), 0.5 * (q.v.0 + q.v.1))
    }

    /// [`BezierPatch::flatness`].
    pub fn flatness(&self) -> f64 {
        *self.flatness.get_or_init(|| self.patch.flatness())
    }

    /// [`NurbsSurfaceData::normal`] in der Flickenmitte.
    pub fn normal(&self, s: &NurbsSurfaceData) -> DVec3 {
        let (u, v) = self.center();
        *self.normal.get_or_init(|| s.normal(u, v))
    }

    /// Speicher der Kontrollpunkte und Gewichte (Bytes).
    fn heap_bytes(&self) -> usize {
        self.patch.control.capacity() * size_of::<DVec3>()
            + self.patch.weights.capacity() * size_of::<f64>()
            + 2 * BLOCK_OVERHEAD
    }
}

/// Behaltener oder nur für einen Strahl berechneter Flicken.
pub enum Held<'a> {
    Kept(&'a RayNode),
    Own(Box<RayNode>),
}

impl Held<'_> {
    /// Flicken für nur einen Strahl.
    pub(super) fn own(patch: BezierPatch) -> Self {
        Held::Own(Box::new(RayNode::new(patch)))
    }
}

impl Deref for Held<'_> {
    type Target = RayNode;
    fn deref(&self) -> &RayNode {
        match self {
            Held::Kept(n) => n,
            Held::Own(n) => n,
        }
    }
}

/// Ein Stand des Baums; ein Strahl hält ihn fest, solange er rechnet.
pub struct Roots {
    nodes: Vec<RayNode>,
    /// Behaltene Teilflicken dieses Stands und ihr Speicher.
    kept: Cell<usize>,
    bytes: Cell<usize>,
    total: Rc<Total>,
}

impl Roots {
    fn new(patches: Vec<BezierPatch>, total: Rc<Total>) -> Roots {
        Roots {
            nodes: patches.into_iter().map(RayNode::new).collect(),
            kept: Cell::new(0),
            bytes: Cell::new(0),
            total,
        }
    }

    /// Derselbe Baum ohne Teilflicken.
    fn fresh(&self) -> Roots {
        let patches = self.nodes.iter().map(|n| n.patch.clone()).collect();
        Roots::new(patches, self.total.clone())
    }

    /// Die Bézier-Flicken der Fläche.
    pub fn nodes(&self) -> &[RayNode] {
        &self.nodes
    }

    /// Die vier Teilflicken von `node` ([`BezierPatch::subdivide`]): behalten, solange Platz ist,
    /// sonst nur für diesen Strahl.
    pub fn split<'a>(&'a self, node: &Held<'a>) -> [Held<'a>; 4] {
        if let Held::Kept(n) = node {
            let n: &'a RayNode = n;
            if n.children.get().is_some() || self.total.has_room() {
                let c = n.children.get_or_init(|| self.keep(n.patch.subdivide()));
                return c.each_ref().map(Held::Kept);
            }
        }
        node.patch.subdivide().map(Held::own)
    }

    /// Wie [`Self::split`], wölbt sich der Flicken aber vor allem in einer Richtung, wird nur sie
    /// halbiert. Läuft ein Strahl weit an der Fläche entlang, etwa längs der Geraden einer
    /// Gewindeflanke, trifft er so wenige lange statt vieler kleiner Flicken.
    pub fn split_bent<'a>(&'a self, s: &NurbsSurfaceData, node: &Held<'a>) -> Vec<Held<'a>> {
        let Some(along_u) = node.bent_along(s) else {
            return self.split(node).into();
        };
        if let Held::Kept(n) = node {
            let n: &'a RayNode = n;
            if n.halves.get().is_some() || self.total.has_room() {
                let c = n.halves.get_or_init(|| self.keep(n.patch.halve(along_u)));
                return c.iter().map(Held::Kept).collect();
            }
        }
        node.patch.halve(along_u).map(Held::own).into()
    }

    /// Behält Teilflicken und zählt ihren Speicher.
    fn keep<const N: usize>(&self, parts: [BezierPatch; N]) -> Box<[RayNode; N]> {
        let c = Box::new(parts.map(RayNode::new));
        let bytes = size_of::<[RayNode; N]>()
            + BLOCK_OVERHEAD
            + c.iter().map(RayNode::heap_bytes).sum::<usize>();
        self.kept.set(self.kept.get() + N);
        self.bytes.set(self.bytes.get() + bytes);
        self.total.add(bytes);
        c
    }
}

impl Drop for Roots {
    fn drop(&mut self) {
        self.total.remove(self.bytes.get());
    }
}

/// Speicher aller Bäume eines [`RayStore`].
struct Total {
    used: Cell<usize>,
    peak: Cell<usize>,
    limit: usize,
}

thread_local! {
    /// Speicher aller [`RayStore`]s dieses Threads: jetzt und Höchststand.
    static LIVE: Cell<(usize, usize)> = const { Cell::new((0, 0)) };
}

/// Speicher aller behaltenen Teilflicken dieses Threads in Bytes: `(jetzt, Höchststand)`. Nur zum
/// Prüfen, dass eine Ansicht die Grenze hält und danach nichts übrig lässt.
#[doc(hidden)]
pub fn live_bytes() -> (usize, usize) {
    LIVE.get()
}

impl Total {
    fn has_room(&self) -> bool {
        self.used.get() < self.limit
    }

    fn add(&self, bytes: usize) {
        self.used.set(self.used.get() + bytes);
        self.peak.set(self.peak.get().max(self.used.get()));
        let (now, peak) = LIVE.get();
        LIVE.set((now + bytes, peak.max(now + bytes)));
    }

    fn remove(&self, bytes: usize) {
        self.used.set(self.used.get() - bytes);
        let (now, peak) = LIVE.get();
        LIVE.set((now - bytes, peak));
    }
}

/// Ein Baum, wie ihn [`RayStore`] und [`RayTree`] gemeinsam halten.
type Current = Rc<RefCell<Rc<Roots>>>;

/// Gemeinsamer Speicher der Bäume einer Ansicht mit einer Grenze für alle Flächen zusammen. Ist er
/// voll, beginnen alle Bäume neu: Aufeinanderfolgende Strahlen laufen meist durch dieselben
/// Flicken, die alten braucht kaum noch einer. Frei wird er mit dem letzten Besitzer
/// (`RayStore` und seine [`RayTree`]s).
///
/// Nicht mitgezählt sind die Bézier-Flicken, mit denen jeder Baum beginnt: Ihre Menge ist je Fläche
/// fest und klein, und ein Neubeginn gäbe sie nicht frei.
pub struct RayStore {
    total: Rc<Total>,
    trees: Rc<RefCell<Vec<Current>>>,
    max_nodes: usize,
}

impl RayStore {
    /// Speicher für höchstens etwa `limit` Bytes (genau: höchstens eine Teilung darüber).
    pub fn new(limit: usize) -> RayStore {
        RayStore::with_node_limit(limit, MAX_KEPT_NODES)
    }

    fn with_node_limit(limit: usize, max_nodes: usize) -> RayStore {
        RayStore {
            total: Rc::new(Total {
                used: Cell::new(0),
                peak: Cell::new(0),
                limit,
            }),
            trees: Rc::default(),
            max_nodes,
        }
    }

    /// Baum der Fläche `s`; `None`, wenn ihre Zerlegung in Bézier-Flicken zu groß wäre.
    pub fn tree(&self, s: &NurbsSurfaceData) -> Option<RayTree> {
        let patches = s.surface().bezier_patches().ok()?;
        let roots = Rc::new(Roots::new(patches, self.total.clone()));
        let current = Rc::new(RefCell::new(roots));
        self.trees.borrow_mut().push(current.clone());
        Some(RayTree {
            current,
            total: self.total.clone(),
            trees: self.trees.clone(),
            max_nodes: Cell::new(self.max_nodes),
            most_nodes: self.max_nodes.saturating_mul(MOST_GROWTH),
            rays: Cell::new(0),
            bounds: s.control_bounds(),
        })
    }

    /// Behaltener Speicher in Bytes: `(jetzt, Höchststand)`.
    pub fn bytes(&self) -> (usize, usize) {
        (self.total.used.get(), self.total.peak.get())
    }
}

/// Unterteilungsbaum einer Fläche in einem [`RayStore`].
pub struct RayTree {
    current: Current,
    total: Rc<Total>,
    trees: Rc<RefCell<Vec<Current>>>,
    /// Ab so vielen behaltenen Teilflicken beginnt der Baum neu; der Wert wächst bis `most_nodes`.
    max_nodes: Cell<usize>,
    most_nodes: usize,
    /// Strahlen seit dem letzten Neubeginn.
    rays: Cell<usize>,
    /// Hüllquader der Kontrollpunkte der Fläche (Kennzeichen für [`RayTree::belongs_to`]).
    bounds: (DVec3, DVec3),
}

impl RayTree {
    /// Gehört der Baum zur Fläche `s`? Nur ein Merkmal (Hüllquader und Eckpunkte), gegen Verwechslung
    /// in Debug-Bauten.
    pub(super) fn belongs_to(&self, s: &NurbsSurfaceData) -> bool {
        let ((u0, u1), (v0, v1)) = s.surface().domain();
        let current = self.current.borrow();
        let (Some(a), Some(b)) = (current.nodes.first(), current.nodes.last()) else {
            return false;
        };
        self.bounds == s.control_bounds()
            && (a.patch.u.0, a.patch.v.0) == (u0, v0)
            && (b.patch.u.1, b.patch.v.1) == (u1, v1)
    }

    /// Der Stand für einen Strahl. Ist der Speicher aller Flächen voll, beginnen alle Bäume neu;
    /// ist nur dieser voll, nur er.
    pub fn roots(&self) -> Rc<Roots> {
        self.rays.set(self.rays.get() + 1);
        if !self.total.has_room() {
            for t in self.trees.borrow().iter() {
                restart(t);
            }
        } else if self.current.borrow().kept.get() >= self.max_nodes.get() {
            restart(&self.current);
            if self.rays.replace(0) < FEW_RAYS {
                let more = self.max_nodes.get().saturating_mul(2);
                self.max_nodes.set(more.min(self.most_nodes));
            }
        }
        self.current.borrow().clone()
    }
}

/// Ersetzt den Stand durch einen ohne Teilflicken (nichts zu tun, wenn er keine hat).
fn restart(t: &Current) {
    if t.borrow().kept.get() > 0 {
        let fresh = Rc::new(t.borrow().fresh());
        t.replace(fresh);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use planora_math::nurbs::NurbsSurface;

    /// Gewölbte bikubische Fläche `[0, 3]²` (ein Bézier-Flicken).
    fn hump(lift: f64) -> NurbsSurfaceData {
        let knots = vec![0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0];
        let control = (0..16)
            .map(|k| {
                let (i, j) = (k / 4, k % 4);
                let inner = (1..3).contains(&i) && (1..3).contains(&j);
                DVec3::new(i as f64, j as f64, if inner { lift } else { 0.0 })
            })
            .collect();
        let s = NurbsSurface::new(3, 3, knots.clone(), knots, 4, 4, control, vec![1.0; 16]);
        NurbsSurfaceData::new(s.unwrap(), false, false).unwrap()
    }

    /// Feste Strahlen von oben und flach durch die Wölbung.
    fn rays() -> Vec<(DVec3, DVec3)> {
        (0..300)
            .map(|k| {
                let f = |m: usize| ((k * m) % 307) as f64 / 307.0;
                let (z, dz) = [(3.0, -1.0), (f(5), f(7) * 0.1 - 0.05)][k % 2];
                let o = DVec3::new(f(17) * 3.0, f(29) * 3.0, z);
                (o, DVec3::new(f(41) - 0.5, f(53) - 0.5, dz).normalize())
            })
            .collect()
    }

    type Hits = Vec<Option<Vec<(f64, f64, f64)>>>;

    fn cast(s: &NurbsSurfaceData, tree: &RayTree) -> Hits {
        rays()
            .iter()
            .map(|(o, d)| s.ray_hits_in(tree, *o, *d, 20.0))
            .collect()
    }

    #[test]
    fn a_full_tree_gives_the_same_hits_as_an_empty_one() {
        let s = hump(2.0);
        let store = RayStore::new(usize::MAX);
        let tree = store.tree(&s).unwrap();
        let first = cast(&s, &tree);
        assert!(first.iter().flatten().any(|h| h.len() >= 2));
        assert_eq!(first, cast(&s, &tree), "gefüllt");
        // Neu je Strahl.
        for (k, (o, d)) in rays().iter().enumerate() {
            let own = RayStore::new(usize::MAX);
            assert_eq!(
                first[k],
                s.ray_hits_in(&own.tree(&s).unwrap(), *o, *d, 20.0)
            );
        }
        // Ohne Platz (nichts wird behalten) und mit ständigem Neubeginn.
        let none = RayStore::new(0);
        assert_eq!(first, cast(&s, &none.tree(&s).unwrap()));
        assert_eq!(none.bytes(), (0, 0));
        for (limit, nodes) in [(usize::MAX, 8), (20_000, usize::MAX)] {
            let small = RayStore::with_node_limit(limit, nodes);
            assert_eq!(first, cast(&s, &small.tree(&s).unwrap()));
        }
    }

    #[test]
    fn a_tree_knows_its_surface() {
        let (s, other) = (hump(2.0), hump(2.5));
        let tree = RayStore::new(usize::MAX).tree(&s).unwrap();
        assert!(tree.belongs_to(&s));
        assert!(!tree.belongs_to(&other));
    }

    #[test]
    fn pruned_rays_find_the_checked_hits() {
        let s = hump(2.0);
        let store = RayStore::new(usize::MAX);
        let tree = store.tree(&s).unwrap();
        let (mut some, mut more) = (0, 0);
        for ((o, d), hits) in rays().iter().zip(cast(&s, &tree)) {
            match s.ray_hits_checked(*o, *d, 20.0) {
                // Wo der alte Weg entscheidet, entscheidet auch der neue, mit denselben Zahlen.
                Some(h) => {
                    assert_eq!(hits, Some(h));
                    some += 1;
                }
                None => more += usize::from(hits.is_some()),
            }
        }
        assert!(some > 200, "{some}");
        println!("{more} Absagen entfallen");
    }

    #[test]
    fn the_store_keeps_one_limit_for_all_faces_and_frees_everything() {
        let before = live_bytes().0;
        let faces: Vec<_> = (0..12).map(|k| hump(1.0 + 0.1 * k as f64)).collect();
        let limit = 200_000;
        let store = RayStore::new(limit);
        let trees: Vec<_> = faces.iter().map(|s| store.tree(s).unwrap()).collect();
        for (s, t) in faces.iter().zip(&trees) {
            cast(s, t);
        }
        let (now, peak) = store.bytes();
        // Eine Teilung darf über die Grenze reichen.
        let split = 4 * (size_of::<RayNode>() + 16 * 32 + 64);
        assert!(peak > limit / 2 && peak <= limit + split, "{peak}");
        assert_eq!(live_bytes().0, before + now);
        drop(store);
        drop(trees);
        assert_eq!(live_bytes().0, before);
    }

    #[test]
    fn a_running_ray_keeps_its_state_through_a_restart() {
        let s = hump(2.0);
        let store = RayStore::with_node_limit(usize::MAX, 4);
        let tree = store.tree(&s).unwrap();
        let old = tree.roots();
        let parts = old.split(&Held::Kept(&old.nodes()[0]));
        let used = store.bytes().0;
        assert!(used > 0);
        let new = tree.roots();
        assert!(!Rc::ptr_eq(&old, &new));
        assert_eq!(store.bytes().0, used, "der alte Stand lebt noch");
        assert_eq!(parts[3].patch.u.1, 1.0);
        drop(parts);
        drop(old);
        assert_eq!(store.bytes().0, 0);
    }
}
