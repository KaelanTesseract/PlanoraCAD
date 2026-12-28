//! Suchbäume für die Auswahl: [`PickBvh`] über die Dreiecke eines Netzes (für den Mausstrahl) und
//! [`EdgeBoxes`], eine Hüllbox je Kantenlinie (grober Vorfilter für Kanten und Ecken).
//!
//! Beide ändern nie das Ergebnis der Auswahl ohne Baum: Die Boxen sind großzügig aufgepolstert und
//! der Strahl rechnet an jedem Dreieck mit derselben Formel wie [`crate::pick_face`].

use crate::pick::{ray_triangle, to_vec3};
use glam::{Mat4, Vec2, Vec3};
use planora_mesh::Mesh;

/// Höchstzahl Dreiecke in einem Blatt.
const LEAF: usize = 8;

#[derive(Clone, Copy, Debug)]
struct Tri {
    a: Vec3,
    b: Vec3,
    c: Vec3,
    /// Reihenfolge in `pick_face` (Flächenbereich für Flächenbereich, Dreieck für Dreieck): Bei
    /// gleichem Abstand gewinnt die kleinere Nummer.
    seq: u32,
    /// Index in `Mesh::face_ranges`.
    range: u32,
}

#[derive(Clone, Copy, Debug)]
struct Node {
    lo: Vec3,
    hi: Vec3,
    /// Innerer Knoten (`count == 0`): linkes Kind (das rechte folgt dem Teilbaum des linken, als
    /// `right`). Blatt: erstes Dreieck in `PickBvh::tris`.
    first: u32,
    right: u32,
    count: u32,
}

/// Hüllbox-Baum über alle Dreiecke eines Netzes, in `f32` wie [`crate::pick_face`].
#[derive(Clone, Debug, Default)]
pub struct PickBvh {
    nodes: Vec<Node>,
    /// Dreiecke, nach Blättern geordnet.
    tris: Vec<Tri>,
    /// Dreiecke mit nicht endlichen Ecken: Sie stecken in keiner Box und werden immer geprüft.
    loose: Vec<Tri>,
}

/// Polster der Boxen: relativ zur Größe und zur Lage (Rundung der Ecken und des Strahls in `f32`) und
/// ein kleiner fester Anteil.
fn pad(lo: Vec3, hi: Vec3) -> Vec3 {
    let size = (hi - lo).max_element();
    let mag = lo.abs().max(hi.abs()).max_element();
    Vec3::splat(1e-4 * size + 1e-5 * mag + 1e-5)
}

/// Eintritt des Strahls `o + s·d` (`s >= 0`) in die Box; `None`, wenn er sie verfehlt.
fn ray_box(o: Vec3, d: Vec3, lo: Vec3, hi: Vec3) -> Option<f32> {
    let mut near = 0.0f32;
    let mut far = f32::INFINITY;
    for axis in 0..3 {
        let (oa, da, la, ha) = (o[axis], d[axis], lo[axis], hi[axis]);
        if da == 0.0 {
            if oa < la || oa > ha {
                return None;
            }
            continue;
        }
        let inv = 1.0 / da;
        let (mut t0, mut t1) = ((la - oa) * inv, (ha - oa) * inv);
        if t0 > t1 {
            std::mem::swap(&mut t0, &mut t1);
        }
        near = near.max(t0);
        far = far.min(t1);
        if near > far {
            return None;
        }
    }
    Some(near)
}

impl PickBvh {
    /// Baut den Baum über die Dreiecke von `mesh`. Übersprungen wird genau, was `pick_face`
    /// überspringt (Bereich außerhalb der Indizes, fehlende Ecke).
    pub fn build(mesh: &Mesh) -> Self {
        let mut all = Vec::new();
        let mut seq = 0u32;
        for (ri, range) in mesh.face_ranges.iter().enumerate() {
            let start = range.first_index as usize;
            let end = start + range.index_count as usize;
            let Some(indices) = mesh.indices.get(start..end) else {
                continue;
            };
            for tri in indices.as_chunks::<3>().0 {
                let (Some(a), Some(b), Some(c)) = (
                    mesh.positions.get(tri[0] as usize),
                    mesh.positions.get(tri[1] as usize),
                    mesh.positions.get(tri[2] as usize),
                ) else {
                    continue;
                };
                all.push(Tri {
                    a: to_vec3(*a),
                    b: to_vec3(*b),
                    c: to_vec3(*c),
                    seq,
                    range: ri as u32,
                });
                seq = seq.saturating_add(1);
            }
        }
        let (mut tris, loose): (Vec<Tri>, Vec<Tri>) = all
            .into_iter()
            .partition(|t| t.a.is_finite() && t.b.is_finite() && t.c.is_finite());
        let mut bvh = PickBvh {
            nodes: Vec::new(),
            tris: Vec::new(),
            loose,
        };
        if !tris.is_empty() {
            let n = tris.len();
            bvh.nodes.reserve(2 * n / LEAF + 2);
            bvh.build_node(&mut tris, 0, n);
        }
        bvh.tris = tris;
        bvh
    }

    pub fn is_empty(&self) -> bool {
        self.tris.is_empty() && self.loose.is_empty()
    }

    fn build_node(&mut self, tris: &mut [Tri], start: usize, end: usize) -> u32 {
        let (mut lo, mut hi) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
        let (mut clo, mut chi) = (lo, hi);
        for t in &tris[start..end] {
            let (tlo, thi) = (t.a.min(t.b).min(t.c), t.a.max(t.b).max(t.c));
            lo = lo.min(tlo);
            hi = hi.max(thi);
            let c = 0.5 * (tlo + thi);
            clo = clo.min(c);
            chi = chi.max(c);
        }
        let p = pad(lo, hi);
        let k = self.nodes.len();
        self.nodes.push(Node {
            lo: lo - p,
            hi: hi + p,
            first: start as u32,
            right: 0,
            count: (end - start) as u32,
        });
        if end - start <= LEAF {
            return k as u32;
        }
        let ext = chi - clo;
        let axis = if ext.x >= ext.y && ext.x >= ext.z {
            0
        } else if ext.y >= ext.z {
            1
        } else {
            2
        };
        let mid = start + (end - start) / 2;
        let key = |t: &Tri| {
            t.a[axis].min(t.b[axis]).min(t.c[axis]) + t.a[axis].max(t.b[axis]).max(t.c[axis])
        };
        tris[start..end].select_nth_unstable_by(mid - start, |a, b| key(a).total_cmp(&key(b)));
        let left = self.build_node(tris, start, mid);
        let right = self.build_node(tris, mid, end);
        let n = &mut self.nodes[k];
        n.first = left;
        n.right = right;
        n.count = 0;
        k as u32
    }

    /// Das nächste getroffene Dreieck als `(Index in face_ranges, Abstand)`: kleinster Abstand,
    /// bei Gleichstand das Dreieck, das in `pick_face` zuerst käme.
    pub(crate) fn nearest(&self, o: Vec3, d: Vec3) -> Option<(u32, f32)> {
        let mut best: Option<(f32, u32, u32)> = None; // (t, seq, range)
        let consider = |tri: &Tri, best: &mut Option<(f32, u32, u32)>| {
            if let Some(t) = ray_triangle(o, d, tri.a, tri.b, tri.c)
                && best.is_none_or(|(bt, bs, _)| t < bt || (t == bt && tri.seq < bs))
            {
                *best = Some((t, tri.seq, tri.range));
            }
        };
        for tri in &self.loose {
            consider(tri, &mut best);
        }
        if !self.tris.is_empty() {
            if o.is_finite() && d.is_finite() {
                let mut stack: Vec<u32> = Vec::with_capacity(64);
                stack.push(0);
                while let Some(k) = stack.pop() {
                    let n = &self.nodes[k as usize];
                    let Some(enter) = ray_box(o, d, n.lo, n.hi) else {
                        continue;
                    };
                    // Nur weglassen, was sicher weiter weg liegt (Gleichstand zählt noch).
                    if best.is_some_and(|(bt, ..)| enter > bt * (1.0 + 1e-4) + 1e-4) {
                        continue;
                    }
                    if n.count > 0 {
                        let first = n.first as usize;
                        for tri in &self.tris[first..first + n.count as usize] {
                            consider(tri, &mut best);
                        }
                    } else {
                        // Das nähere Kind zuletzt auf den Stapel: Es kommt zuerst dran.
                        let (l, r) = (n.first, n.right);
                        let el =
                            ray_box(o, d, self.nodes[l as usize].lo, self.nodes[l as usize].hi);
                        let er =
                            ray_box(o, d, self.nodes[r as usize].lo, self.nodes[r as usize].hi);
                        if el.unwrap_or(f32::INFINITY) <= er.unwrap_or(f32::INFINITY) {
                            stack.push(r);
                            stack.push(l);
                        } else {
                            stack.push(l);
                            stack.push(r);
                        }
                    }
                }
            } else {
                // Nicht endlicher Strahl: wie `pick_face` jedes Dreieck prüfen.
                for tri in &self.tris {
                    consider(tri, &mut best);
                }
            }
        }
        best.map(|(t, _, range)| (range, t))
    }
}

/// Eine Hüllbox je Eintrag von `Mesh::edge_lines` (gleiche Reihenfolge): grober Vorfilter für
/// Kanten- und Eckenauswahl. Eine Linie mit nicht endlichen Punkten hat keine Box und wird nie
/// aussortiert.
#[derive(Clone, Debug, Default)]
pub struct EdgeBoxes {
    boxes: Vec<Option<(Vec3, Vec3)>>,
}

impl EdgeBoxes {
    pub fn build(mesh: &Mesh) -> Self {
        let boxes = mesh
            .edge_lines
            .iter()
            .map(|line| {
                let first = line.points.first()?;
                let (mut lo, mut hi) = (to_vec3(*first), to_vec3(*first));
                for p in &line.points {
                    let q = to_vec3(*p);
                    if !q.is_finite() {
                        return None;
                    }
                    lo = lo.min(q);
                    hi = hi.max(q);
                }
                lo.is_finite().then_some((lo, hi))
            })
            .collect();
        EdgeBoxes { boxes }
    }

    /// Kann ausgeschlossen werden, dass ein Punkt der Linie `line` höchstens `reach_px` vom
    /// Zeiger entfernt abgebildet wird? Nur wenn alle Ecken der Box vor der Kamera liegen (dann
    /// liegt die Box ganz im Bild-Hüllrechteck ihrer Ecken); sonst `false` (nicht aussortieren).
    pub(crate) fn rejects(
        &self,
        line: usize,
        view_proj: &Mat4,
        viewport: Vec2,
        cursor: Vec2,
        reach_px: f32,
    ) -> bool {
        let Some(Some((lo, hi))) = self.boxes.get(line) else {
            return false;
        };
        let (mut smin, mut smax) = (Vec2::splat(f32::INFINITY), Vec2::splat(f32::NEG_INFINITY));
        for i in 0..8 {
            let corner = Vec3::new(
                if i & 1 == 0 { lo.x } else { hi.x },
                if i & 2 == 0 { lo.y } else { hi.y },
                if i & 4 == 0 { lo.z } else { hi.z },
            );
            let Some(s) = crate::camera::OrbitCamera::project_with(view_proj, corner, viewport)
            else {
                return false;
            };
            if !s.is_finite() {
                return false;
            }
            smin = smin.min(s);
            smax = smax.max(s);
        }
        let m = reach_px + 2.0;
        cursor.x < smin.x - m
            || cursor.x > smax.x + m
            || cursor.y < smin.y - m
            || cursor.y > smax.y + m
    }
}
