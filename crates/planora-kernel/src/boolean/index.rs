//! Hüllquader-Index: findet zu einem Anfragequader, Punkt oder Strahl schnell die Quader, die ihn
//! grob treffen, statt alle zu durchlaufen. Wird ab Kern-Tempo Task 3 benutzt.
//!
//! Vertrag: Die Kandidatenmenge enthält mindestens alle Quader, die die genauen Prüfungen
//! (`imprint::overlaps`, `classify::in_box`, `classify::ray_meets_box`) annehmen. Das Ergebnis ist
//! aufsteigend nach ursprünglichem Index sortiert und ohne Doppel; wer danach genau prüft, erhält
//! dieselben Treffer in derselben Reihenfolge wie bei einer Schleife über alle Quader.

use planora_math::DVec3;

use super::classify::ray_meets_box;
use super::imprint::overlaps;

pub(crate) type Aabb = (DVec3, DVec3);

/// Höchstzahl Quader in einem Blatt.
const LEAF: usize = 8;

enum Node {
    Leaf {
        bounds: Aabb,
        /// Bereich in `BoxIndex::order`.
        start: usize,
        end: usize,
    },
    Inner {
        bounds: Aabb,
        left: usize,
        right: usize,
    },
}

impl Node {
    fn bounds(&self) -> &Aabb {
        match self {
            Node::Leaf { bounds, .. } | Node::Inner { bounds, .. } => bounds,
        }
    }
}

/// Bündelhierarchie (Median-Teilung an der längsten Achse der Mittelpunkte).
pub(crate) struct BoxIndex {
    boxes: Vec<Aabb>,
    nodes: Vec<Node>,
    /// Indizes der endlichen Quader, nach Blättern geordnet.
    order: Vec<usize>,
    /// Nicht endliche Quader: immer Kandidat.
    always: Vec<usize>,
}

fn finite(b: &Aabb) -> bool {
    b.0.is_finite() && b.1.is_finite()
}

fn union(a: &Aabb, b: &Aabb) -> Aabb {
    (a.0.min(b.0), a.1.max(b.1))
}

impl BoxIndex {
    pub(crate) fn new(boxes: &[Aabb]) -> Self {
        let mut order: Vec<usize> = Vec::new();
        let mut always = Vec::new();
        for (i, b) in boxes.iter().enumerate() {
            if finite(b) {
                order.push(i);
            } else {
                always.push(i);
            }
        }
        let mut idx = BoxIndex {
            boxes: boxes.to_vec(),
            nodes: Vec::new(),
            order,
            always,
        };
        if !idx.order.is_empty() {
            let n = idx.order.len();
            idx.build(0, n);
        }
        idx
    }

    /// Baut den Teilbaum über `order[start..end]`; die Wurzel wird zuerst angelegt (Index 0).
    fn build(&mut self, start: usize, end: usize) -> usize {
        let mut bounds = self.boxes[self.order[start]];
        for &i in &self.order[start + 1..end] {
            bounds = union(&bounds, &self.boxes[i]);
        }
        let me = self.nodes.len();
        if end - start <= LEAF {
            self.nodes.push(Node::Leaf { bounds, start, end });
            return me;
        }
        // Längste Achse der Mittelpunkte.
        let (mut lo, mut hi) = (DVec3::splat(f64::INFINITY), DVec3::splat(f64::NEG_INFINITY));
        for &i in &self.order[start..end] {
            let c = (self.boxes[i].0 + self.boxes[i].1) * 0.5;
            lo = lo.min(c);
            hi = hi.max(c);
        }
        let ext = hi - lo;
        let axis = if ext.x >= ext.y && ext.x >= ext.z {
            0
        } else if ext.y >= ext.z {
            1
        } else {
            2
        };
        let boxes = &self.boxes;
        self.order[start..end].sort_by(|&a, &b| {
            let ca = boxes[a].0[axis] + boxes[a].1[axis];
            let cb = boxes[b].0[axis] + boxes[b].1[axis];
            ca.total_cmp(&cb).then(a.cmp(&b))
        });
        let mid = start + (end - start) / 2;
        self.nodes.push(Node::Leaf { bounds, start, end }); // Platzhalter
        let left = self.build(start, mid);
        let right = self.build(mid, end);
        self.nodes[me] = Node::Inner {
            bounds,
            left,
            right,
        };
        me
    }

    /// Sammelt alle Blattquader, deren Knoten `visit` annimmt; Ergebnis sortiert, ohne Doppel.
    fn collect(&self, out: &mut Vec<usize>, visit: impl Fn(&Aabb) -> bool) {
        out.clear();
        out.extend_from_slice(&self.always);
        if !self.nodes.is_empty() {
            let mut stack = vec![0usize];
            while let Some(n) = stack.pop() {
                if !visit(self.nodes[n].bounds()) {
                    continue;
                }
                match &self.nodes[n] {
                    Node::Leaf { start, end, .. } => {
                        for &i in &self.order[*start..*end] {
                            if visit(&self.boxes[i]) {
                                out.push(i);
                            }
                        }
                    }
                    Node::Inner { left, right, .. } => {
                        stack.push(*left);
                        stack.push(*right);
                    }
                }
            }
        }
        out.sort_unstable();
        out.dedup();
    }

    /// Kandidaten, die `b` (um `slack` auf jeder Seite vergrößert) treffen; `out` wird ersetzt.
    pub(crate) fn near_box(&self, b: &Aabb, slack: f64, out: &mut Vec<usize>) {
        let grown = (b.0 - DVec3::splat(slack), b.1 + DVec3::splat(slack));
        if !finite(&grown) {
            // Nicht endliche Anfrage: vorsichtshalber alle.
            out.clear();
            out.extend(0..self.boxes.len());
            return;
        }
        self.collect(out, |n| overlaps(n, &grown));
    }

    /// Kandidaten, deren Quader `p` (mit `slack` Spielraum) enthält; `out` wird ersetzt.
    pub(crate) fn near_point(&self, p: DVec3, slack: f64, out: &mut Vec<usize>) {
        self.near_box(&(p, p), slack, out);
    }

    /// Kandidaten, die der Strahl `p + t · dir`, `t ∈ [0, reach]`, trifft; `out` wird ersetzt.
    pub(crate) fn along_ray(&self, p: DVec3, dir: DVec3, reach: f64, out: &mut Vec<usize>) {
        if !(p.is_finite() && dir.is_finite() && reach.is_finite()) {
            out.clear();
            out.extend(0..self.boxes.len());
            return;
        }
        self.collect(out, |n| ray_meets_box(n, p, dir, reach));
    }

    /// Die Quader, aus denen der Index gebaut wurde (gleiche Reihenfolge).
    pub(crate) fn boxes(&self) -> &[Aabb] {
        &self.boxes
    }

    #[allow(dead_code)] // bisher nur in Tests benutzt
    pub(crate) fn len(&self) -> usize {
        self.boxes.len()
    }
}

#[cfg(test)]
mod tests {
    use super::super::classify::in_box;
    use super::*;

    /// Kleiner Linearkongruenzgenerator mit festem Seed (keine zusätzliche Abhängigkeit).
    struct Lcg(u64);
    impl Lcg {
        fn next(&mut self) -> f64 {
            self.0 = self
                .0
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            ((self.0 >> 11) as f64) / ((1u64 << 53) as f64)
        }
        fn range(&mut self, lo: f64, hi: f64) -> f64 {
            lo + (hi - lo) * self.next()
        }
        fn vec(&mut self, lo: f64, hi: f64) -> DVec3 {
            DVec3::new(self.range(lo, hi), self.range(lo, hi), self.range(lo, hi))
        }
    }

    fn random_boxes(rng: &mut Lcg, n: usize) -> Vec<Aabb> {
        (0..n)
            .map(|_| {
                let c = rng.vec(-50.0, 50.0);
                let h = DVec3::new(
                    rng.range(0.0, 4.0),
                    rng.range(0.0, 4.0),
                    rng.range(0.0, 4.0),
                );
                (c - h, c + h)
            })
            .collect()
    }

    fn filtered(cands: &[usize], keep: impl Fn(usize) -> bool) -> Vec<usize> {
        cands.iter().copied().filter(|&i| keep(i)).collect()
    }

    fn assert_sorted_unique(v: &[usize]) {
        assert!(
            v.windows(2).all(|w| w[0] < w[1]),
            "nicht aufsteigend/doppelt"
        );
    }

    #[test]
    fn gleich_wie_schleife_quader() {
        let mut rng = Lcg(1);
        let boxes = random_boxes(&mut rng, 2000);
        let idx = BoxIndex::new(&boxes);
        let mut out = Vec::new();
        for _ in 0..500 {
            let c = rng.vec(-55.0, 55.0);
            let h = DVec3::new(
                rng.range(0.0, 8.0),
                rng.range(0.0, 8.0),
                rng.range(0.0, 8.0),
            );
            let q = (c - h, c + h);
            idx.near_box(&q, 0.0, &mut out);
            assert_sorted_unique(&out);
            let got = filtered(&out, |i| overlaps(&boxes[i], &q));
            let want: Vec<usize> = (0..boxes.len())
                .filter(|&i| overlaps(&boxes[i], &q))
                .collect();
            assert_eq!(got, want);
            // Mit Zuschlag: Obermenge von allem, was der vergrößerte Quader trifft.
            let s = 1.5;
            idx.near_box(&q, s, &mut out);
            assert_sorted_unique(&out);
            let g = (q.0 - DVec3::splat(s), q.1 + DVec3::splat(s));
            for i in (0..boxes.len()).filter(|&i| overlaps(&boxes[i], &g)) {
                assert!(out.contains(&i));
            }
        }
    }

    #[test]
    fn gleich_wie_schleife_punkt() {
        let mut rng = Lcg(2);
        let boxes = random_boxes(&mut rng, 2000);
        let idx = BoxIndex::new(&boxes);
        let mut out = Vec::new();
        for _ in 0..500 {
            let p = rng.vec(-55.0, 55.0);
            idx.near_point(p, 0.0, &mut out);
            assert_sorted_unique(&out);
            let got = filtered(&out, |i| in_box(&boxes[i], p));
            let want: Vec<usize> = (0..boxes.len()).filter(|&i| in_box(&boxes[i], p)).collect();
            assert_eq!(got, want);
            idx.near_point(p, 0.7, &mut out);
            for i in (0..boxes.len()).filter(|&i| overlaps(&boxes[i], &(p - 0.7, p + 0.7))) {
                assert!(out.contains(&i));
            }
        }
    }

    #[test]
    fn gleich_wie_schleife_strahl() {
        let mut rng = Lcg(3);
        let boxes = random_boxes(&mut rng, 2000);
        let idx = BoxIndex::new(&boxes);
        let mut out = Vec::new();
        for k in 0..500 {
            let p = rng.vec(-55.0, 55.0);
            let mut dir = rng.vec(-1.0, 1.0);
            // Achsparallele Strahlen (Nullkomponenten) gehören dazu.
            if k % 3 == 0 {
                dir.y = 0.0;
            }
            if k % 7 == 0 {
                dir.x = 0.0;
                dir.z = 0.0;
            }
            let reach = rng.range(0.0, 120.0);
            idx.along_ray(p, dir, reach, &mut out);
            assert_sorted_unique(&out);
            let got = filtered(&out, |i| ray_meets_box(&boxes[i], p, dir, reach));
            let want: Vec<usize> = (0..boxes.len())
                .filter(|&i| ray_meets_box(&boxes[i], p, dir, reach))
                .collect();
            assert_eq!(got, want);
        }
    }

    #[test]
    fn leer_und_einzeln() {
        let idx = BoxIndex::new(&[]);
        let mut out = vec![9];
        assert_eq!(idx.len(), 0);
        idx.near_box(&(DVec3::ZERO, DVec3::ONE), 1.0, &mut out);
        assert!(out.is_empty());
        idx.near_point(DVec3::ZERO, 1.0, &mut out);
        assert!(out.is_empty());
        idx.along_ray(DVec3::ZERO, DVec3::X, 5.0, &mut out);
        assert!(out.is_empty());

        let one = BoxIndex::new(&[(DVec3::ZERO, DVec3::ONE)]);
        assert_eq!(one.len(), 1);
        one.near_point(DVec3::splat(0.5), 0.0, &mut out);
        assert_eq!(out, vec![0]);
        one.near_point(DVec3::splat(5.0), 0.0, &mut out);
        assert!(out.is_empty());
        one.along_ray(DVec3::new(-1.0, 0.5, 0.5), DVec3::X, 3.0, &mut out);
        assert_eq!(out, vec![0]);
    }

    #[test]
    fn nicht_endlich_immer_kandidat() {
        let boxes = vec![
            (DVec3::ZERO, DVec3::ONE),
            (DVec3::splat(f64::NEG_INFINITY), DVec3::splat(f64::INFINITY)),
            (DVec3::new(f64::NAN, 0.0, 0.0), DVec3::ONE),
            (DVec3::splat(100.0), DVec3::splat(101.0)),
        ];
        let idx = BoxIndex::new(&boxes);
        let mut out = Vec::new();
        let far = DVec3::splat(-1000.0);
        idx.near_point(far, 0.0, &mut out);
        assert_eq!(out, vec![1, 2]);
        idx.near_box(&(far, far + 1.0), 0.0, &mut out);
        assert_eq!(out, vec![1, 2]);
        idx.along_ray(far, DVec3::NEG_X, 1.0, &mut out);
        assert_eq!(out, vec![1, 2]);
        idx.near_point(DVec3::splat(0.5), 0.0, &mut out);
        assert_eq!(out, vec![0, 1, 2]);
    }
}
