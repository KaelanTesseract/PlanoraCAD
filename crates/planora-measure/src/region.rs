//! Skizzenprofil als ebene Fläche (wie Fusion): Grobdreiecke des Gebiets (äußere Schleifen ohne
//! Löcher) und genaues Lot – Fußpunkt auf der Ebene, wenn er im Gebiet liegt, sonst der nächste
//! Punkt der Randkurven.

use crate::coarse::{own_polyline, segment_dev};
use crate::exact::point_to_curve;
use planora_kernel::Curve;
use planora_math::{DVec2, DVec3, Frame};

/// Höchste Teilungstiefe der genauen Innen-Prüfung an einem Bogen.
const MAX_DEPTH: u32 = 48;

/// Nahtschranke einer Profilschleife: Lücken bis hierhin zwischen aufeinanderfolgenden Stücken
/// (etwa nach einem weggefallenen Stück unter der Längentoleranz) gelten als geschlossen
/// (Kerntoleranz `Tolerance::default().linear`, P1-32; als Konstante, weil `Default` nicht `const`
/// ist – ein Test hält beide gleich).
pub(crate) const SEAM_TOL: f64 = 1e-6;

/// Ebene Koordinaten eines Punkts in `frame` (lokales x, y; der Abstand zur Ebene fällt weg).
pub(crate) fn to2(frame: &Frame, p: DVec3) -> DVec2 {
    let l = frame.to_local(p);
    DVec2::new(l.x, l.y)
}

/// Stücke einer Schleife in Laufrichtung: Jedes Stück beginnt an dem Ende, das dem Ende des
/// vorigen näher liegt. Das erste wird umgedreht, wenn sein Anfang näher am Anschluss des zweiten
/// (dessen nächstem Ende) liegt als sein Ende (P1-32).
pub(crate) fn chain(lp: &[(Curve, f64, f64)]) -> Vec<(&Curve, f64, f64)> {
    let mut out: Vec<(&Curve, f64, f64)> = Vec::with_capacity(lp.len());
    for (c, t0, t1) in lp {
        let (a, b) = (c.point(*t0), c.point(*t1));
        let flip = match out.last() {
            None => lp.get(1).is_some_and(|(n, s0, s1)| {
                let (p, q) = (n.point(*s0), n.point(*s1));
                let join = |x: DVec3| x.distance(p).min(x.distance(q));
                join(a) < join(b)
            }),
            Some((pc, _, pt1)) => {
                let last = pc.point(*pt1);
                b.distance(last) < a.distance(last)
            }
        };
        out.push(if flip { (c, *t1, *t0) } else { (c, *t0, *t1) });
    }
    out
}

/// Sehne einer Randkurve im Grobpolygon.
struct Chord<'a> {
    curve: &'a Curve,
    ta: f64,
    tb: f64,
    a: DVec3,
    b: DVec3,
    /// Endpunkte in der Ebene; aufeinanderfolgende Sehnen einer Schleife teilen sie bitgleich
    /// (auch über Kurvengrenzen und den Schleifenschluss), damit die Zählung der Kreuzungen an einer
    /// Naht weder doppelt noch gar nicht zählt.
    a2: DVec2,
    b2: DVec2,
    dev: f64,
}

pub(crate) struct Region<'a> {
    frame: Frame,
    chords: Vec<Chord<'a>>,
    curves: Vec<(&'a Curve, f64, f64)>,
}

fn area(ring: &[DVec2]) -> f64 {
    let n = ring.len();
    (0..n)
        .map(|i| ring[i].perp_dot(ring[(i + 1) % n]))
        .sum::<f64>()
        * 0.5
}

/// Gerade-ungerade-Regel: liegt `q` im Polygon?
fn in_ring(ring: &[DVec2], q: DVec2) -> bool {
    let n = ring.len();
    let mut inside = false;
    for i in 0..n {
        if crosses(ring[i], ring[(i + 1) % n], q) {
            inside = !inside;
        }
    }
    inside
}

/// Kreuzt die Strecke `a b` den Strahl von `q` in +x-Richtung (halboffene Regel)?
fn crosses(a: DVec2, b: DVec2, q: DVec2) -> bool {
    if (a.y > q.y) == (b.y > q.y) {
        return false;
    }
    let x = a.x + (q.y - a.y) / (b.y - a.y) * (b.x - a.x);
    x > q.x
}

impl<'a> Region<'a> {
    /// Gebiet der Schleifen (`loops`, Kurven je Schleife der Reihe nach) in der Ebene `frame`;
    /// dazu die Grobdreiecke und ihre Abweichung (größte Pfeilhöhe des Rands, quer in der Ebene,
    /// plus Abstand der Randpunkte von der Ebene).
    pub(crate) fn new(
        loops: &'a [Vec<(Curve, f64, f64)>],
        frame: &Frame,
        sehne: f64,
    ) -> (Region<'a>, Vec<[DVec3; 3]>, f64) {
        let mut chords: Vec<Chord> = Vec::new();
        let mut curves = Vec::new();
        let mut rings: Vec<Vec<DVec2>> = Vec::new();
        let mut dev: f64 = 0.0;
        for lp in loops {
            let mut ring: Vec<DVec2> = Vec::new();
            let first_chord = chords.len();
            // Kurven der Schleife aneinanderreihen (auch die erste darf rückwärts stehen).
            for (c, t0, t1) in chain(lp) {
                curves.push((c, t0, t1));
                let pts = own_polyline(c, t0, t1, sehne);
                for w in pts.windows(2) {
                    let (ta, a, tb, b) = (w[0].0, w[0].1, w[1].0, w[1].1);
                    let d = segment_dev(c, ta, tb, a, b);
                    dev = dev.max(d).max(frame.to_local(a).z.abs());
                    // Anfang immer an das Ende der vorigen Sehne der Schleife binden: Die Stücke
                    // folgen aufeinander, auch wenn ein winziges Stück dazwischen weggefallen ist
                    // (unter der Längentoleranz); die Innen-Prüfung braucht einen geschlossenen
                    // Rand ohne Lücke.
                    let a2 = match chords[first_chord..].last() {
                        Some(prev) => prev.b2,
                        None => to2(frame, a),
                    };
                    chords.push(Chord {
                        curve: c,
                        ta,
                        tb,
                        a,
                        b,
                        a2,
                        b2: to2(frame, b),
                        dev: d,
                    });
                }
                for (k, (_, p)) in pts.iter().enumerate() {
                    let q = to2(frame, *p);
                    // gemeinsamer Punkt zweier Kurven nur einmal
                    if k == 0 && ring.last().is_some_and(|l| l.distance(q) <= 1e-12) {
                        continue;
                    }
                    ring.push(q);
                }
            }
            // Schleifenschluss: Ende der letzten Sehne = Anfang der ersten (ohne Schranke, aus
            // demselben Grund).
            if chords.len() > first_chord + 1 {
                let start = chords[first_chord].a2;
                let last = chords.len() - 1;
                chords[last].b2 = start;
            }
            if ring.len() > 1 && ring[0].distance(ring[ring.len() - 1]) <= 1e-12 {
                ring.pop();
            }
            if ring.len() >= 3 {
                rings.push(ring);
            }
        }
        let tris = triangulate(&rings)
            .into_iter()
            .map(|t| t.map(|q| frame.origin + frame.x * q.x + frame.y * q.y))
            .collect();
        let region = Region {
            frame: *frame,
            chords,
            curves,
        };
        (region, tris, dev)
    }

    /// Nächster Punkt des Gebiets zu `x`.
    pub(crate) fn foot(&self, x: DVec3) -> DVec3 {
        let f = &self.frame;
        let q = x - f.z * (x - f.origin).dot(f.z);
        if self.inside(q) {
            return q;
        }
        self.curves
            .iter()
            .map(|(c, t0, t1)| point_to_curve(c, *t0, *t1, x).b)
            .min_by(|a, b| a.distance_squared(x).total_cmp(&b.distance_squared(x)))
            .unwrap_or(q)
    }

    /// Genaue Innen-Prüfung (gerade-ungerade über alle Schleifen) für einen Punkt der Ebene: Sehnen,
    /// deren Pfeil `q` erreichen kann, werden fortlaufend halbiert, bis `q` sicher außerhalb ihres
    /// Bogenbereichs liegt; die Antwort gilt dann für die echten Kurven.
    fn inside(&self, q: DVec3) -> bool {
        let q2 = to2(&self.frame, q);
        let mut inside = false;
        for c in &self.chords {
            if self.chord_parity(c.curve, (c.ta, c.a, c.a2), (c.tb, c.b, c.b2), c.dev, q2, 0) {
                inside = !inside;
            }
        }
        inside
    }

    /// Kreuzt der Bogen `(t, Punkt, Punkt in der Ebene)` von `a` nach `b` den Strahl von `q`
    /// (ungerade = ja)? Die Endpunkte in der Ebene werden unverändert weitergegeben, neue Teilpunkte
    /// teilen beide Hälften bitgleich: die Kette bleibt geschlossen.
    fn chord_parity(
        &self,
        curve: &Curve,
        (ta, a, a2): (f64, DVec3, DVec2),
        (tb, b, b2): (f64, DVec3, DVec2),
        dev: f64,
        q: DVec2,
        depth: u32,
    ) -> bool {
        let lo = a2.min(b2) - DVec2::splat(dev);
        let hi = a2.max(b2) + DVec2::splat(dev);
        let near = q.cmpge(lo).all() && q.cmple(hi).all();
        if !near || dev <= 0.0 || depth >= MAX_DEPTH {
            return crosses(a2, b2, q);
        }
        let tm = 0.5 * (ta + tb);
        let m = curve.point(tm);
        let m2 = to2(&self.frame, m);
        let d1 = segment_dev(curve, ta, tm, a, m);
        let d2 = segment_dev(curve, tm, tb, m, b);
        self.chord_parity(curve, (ta, a, a2), (tm, m, m2), d1, q, depth + 1)
            ^ self.chord_parity(curve, (tm, m, m2), (tb, b, b2), d2, q, depth + 1)
    }
}

/// Dreiecke des Gebiets (gerade-ungerade verschachtelte Ringe): jeder Ring gerader Tiefe ist ein
/// Außenrand, seine direkt enthaltenen Ringe sind Löcher (`earcutr`, wie die ebenen Flächen im
/// Netz). Weicht die Dreiecksfläche von der Ringfläche ab, ersatzweise das Hüllrechteck des Rings
/// (enthält das Gebiet, die untere Schranke bleibt gültig, nur weniger scharf).
pub(crate) fn triangulate(rings: &[Vec<DVec2>]) -> Vec<[DVec2; 3]> {
    triangulate_with(rings, false).unwrap_or_default()
}

/// Wie [`triangulate`]; mit `strict` meldet ein Fehlschlag `None`, statt das Hüllrechteck zu
/// liefern (für Rechnungen, die den Flächeninhalt brauchen und keine Schranke).
pub(crate) fn triangulate_with(rings: &[Vec<DVec2>], strict: bool) -> Option<Vec<[DVec2; 3]>> {
    let n = rings.len();
    let areas: Vec<f64> = rings.iter().map(|r| area(r).abs()).collect();
    // Eltern = kleinster Ring, der den ersten Punkt enthält
    let parent: Vec<Option<usize>> = (0..n)
        .map(|i| {
            (0..n)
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
    let mut out = Vec::new();
    for o in (0..n).filter(|&i| depth(i) % 2 == 0) {
        let holes: Vec<usize> = (0..n).filter(|&i| parent[i] == Some(o)).collect();
        let mut flat = Vec::new();
        let mut starts = Vec::new();
        for (k, &i) in std::iter::once(&o).chain(holes.iter()).enumerate() {
            if k > 0 {
                starts.push(flat.len() / 2);
            }
            for p in &rings[i] {
                flat.push(p.x);
                flat.push(p.y);
            }
        }
        let pt = |i: usize| DVec2::new(flat[2 * i], flat[2 * i + 1]);
        let tris: Vec<[DVec2; 3]> = earcutr::earcut(&flat, &starts, 2)
            .unwrap_or_default()
            .as_chunks::<3>()
            .0
            .iter()
            .map(|t| [pt(t[0]), pt(t[1]), pt(t[2])])
            .collect();
        let want = areas[o] - holes.iter().map(|&h| areas[h]).sum::<f64>();
        let got: f64 = tris
            .iter()
            .map(|t| ((t[1] - t[0]).perp_dot(t[2] - t[0]) * 0.5).abs())
            .sum();
        if (got - want).abs() <= 1e-9 * areas[o].max(1e-300) && !tris.is_empty() {
            out.extend(tris);
        } else if strict {
            return None;
        } else {
            let (lo, hi) = rings[o].iter().fold(
                (DVec2::splat(f64::INFINITY), DVec2::splat(f64::NEG_INFINITY)),
                |(l, h), p| (l.min(*p), h.max(*p)),
            );
            let (a, b, c, d) = (lo, DVec2::new(hi.x, lo.y), hi, DVec2::new(lo.x, hi.y));
            out.push([a, b, c]);
            out.push([a, c, d]);
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::SEAM_TOL;
    use planora_math::Tolerance;

    #[test]
    fn seam_tol_is_the_kernel_tolerance() {
        assert_eq!(SEAM_TOL, Tolerance::default().linear);
    }
}
