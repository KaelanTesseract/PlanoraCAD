//! Nähte an einem Kantenzug (Entwurf 2026-12-28, K2): Eine Naht der Nachbarfläche endet irgendwo
//! auf der Berührkurve, nicht am Endquerschnitt der Rundung. Ihr Schnitt mit der Berührkurve wird
//! gerechnet, die Berührkurve dort geteilt und die Naht bis dorthin gekürzt. Die Rundungsfläche
//! behält ihre eigene Naht, wo sie ist; auch dort wird die Berührkurve geteilt.
//!
//! Zwei Lagen kommen dazu: Eine Naht, die knapp neben der Kante vorbeiläuft, verliert das Stück im
//! abgetragenen Bereich ([`cut_passing_seams`]). Eine Naht, die von der Kante zu einem Pol im
//! abgetragenen Bereich läuft, entfällt ganz ([`drop_lost_spurs`]).

use super::analytic::EdgeGeom;
use super::build::{END_SEARCH_FACTOR, EndCut, param_near};
use super::error::BlendError;
use super::topo::role_label;
use crate::boolean::Seg;
use crate::geometry::{Curve, Surface};
use crate::ids::Id;
use crate::topology::Edge;
use planora_i18n::tr;
use planora_math::{DVec3, Tolerance};

/// Stützstellen auf der Berührkurve bei der Suche nach Schnitten mit einer Naht. Zwei Schnitte
/// zwischen benachbarten Stellen (Naht fast längs der Berührkurve) bleiben unentdeckt; dann passt
/// die Naht nicht und die Rundung wird abgelehnt.
const SEAM_PROBES: usize = 256;
/// Halbierungen zwischen zwei Stützstellen (weiter als die Auflösung von `f64`).
const SEAM_STEPS: usize = 60;
/// Schweißabstand von `sew` in Vielfachen der Längentoleranz: Näher liegende Punkte werden dort
/// eine Ecke.
pub(super) const SEW_WELD: f64 = 4.0;

/// Treffer einer Naht auf der Berührkurve.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct SeamHit {
    /// Parameter auf der Trägerkurve der Naht.
    pub seam_t: f64,
    /// Parameter auf der Berührkurve.
    pub contact_s: f64,
}

/// Alle Schnitte der Berührkurve mit der Trägerkurve der Naht `seam` auf der Fläche `surface`,
/// nach `contact_s` geordnet. Beide Kurven liegen nur bis auf die Toleranz auf der Fläche und
/// schneiden sich darum nicht genau; gesucht sind die Nullstellen des seitlichen Abstands zur Naht
/// (in der Fläche, quer zur Naht).
pub(super) fn seam_hits(
    contact: &Curve,
    range: (f64, f64),
    seam: &Seg,
    surface: &Surface,
    tol: &Tolerance,
) -> Vec<SeamHit> {
    let near = seam.param(0.5);
    let foot = |s: f64| {
        let p = contact.point(s);
        let t = param_near(&seam.curve, p, near);
        (p, t, seam.curve.point(t))
    };
    let side = |s: f64| {
        let (p, t, q) = foot(s);
        let (u, v) = surface.project(q);
        let across = seam.curve.tangent(t).cross(surface.normal(u, v));
        (p - q).dot(across.normalize_or_zero())
    };
    let at = |k: usize| range.0 + (range.1 - range.0) * k as f64 / SEAM_PROBES as f64;
    let mut out: Vec<SeamHit> = Vec::new();
    let (mut s0, mut g0) = (at(0), side(at(0)));
    for k in 1..=SEAM_PROBES {
        let (s1, g1) = (at(k), side(at(k)));
        if (g0 < 0.0) != (g1 < 0.0) {
            let (mut lo, mut hi) = (s0, s1);
            for _ in 0..SEAM_STEPS {
                let mid = 0.5 * (lo + hi);
                if (side(mid) < 0.0) == (g0 < 0.0) {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            let s = 0.5 * (lo + hi);
            let (p, t, q) = foot(s);
            // Auch wo der Fußpunkt springt (gegenüberliegende Seite), wechselt das Vorzeichen;
            // dort liegt die Naht aber weit weg.
            if p.distance(q) <= 2.0 * tol.linear {
                out.push(SeamHit {
                    seam_t: t,
                    contact_s: s,
                });
            }
        }
        (s0, g0) = (s1, g1);
    }
    out
}

/// Der Treffer, an dem die Naht `seam` an ihrem Ende (`at_end`) bzw. Anfang gekürzt wird: der
/// einzige auf der Naht selbst; reicht sie nicht bis zur Berührkurve, der einzige auf ihrer
/// Verlängerung bis `reach`. Keiner oder mehrere: `None`.
fn trimming_hit(hits: &[SeamHit], seam: &Seg, at_end: bool, reach: f64) -> Option<SeamHit> {
    let (far, near) = if at_end {
        (seam.t0, seam.t1)
    } else {
        (seam.t1, seam.t0)
    };
    // 0 am fernen, 1 am nahen Ende der Naht.
    let along = |h: &SeamHit| (h.seam_t - far) / (near - far);
    let only = |list: Vec<SeamHit>| (list.len() == 1).then(|| list[0]);
    let own: Vec<SeamHit> = hits
        .iter()
        .copied()
        .filter(|h| along(h) > 0.0 && along(h) <= 1.0)
        .collect();
    if !own.is_empty() {
        return only(own);
    }
    let end = seam.curve.point(near);
    only(
        hits.iter()
            .copied()
            .filter(|h| along(h) > 1.0 && seam.curve.point(h.seam_t).distance(end) <= reach)
            .collect(),
    )
}

/// Stück einer Schleife vor dem Umbau.
#[derive(Clone)]
pub(super) struct LoopSeg {
    pub seg: Seg,
    /// Teil eines Kantenzugs.
    pub part: Option<RailPart>,
    /// Naht der Fläche (sie benutzt die Kante zweimal).
    pub seam: Option<Id<Edge>>,
}

/// Lage eines Stücks in seinem Kantenzug.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct RailPart {
    /// Nummer der Rundung.
    pub geom: usize,
    /// Nummer des Stücks im Zug.
    pub part: usize,
    /// Auf Fläche A?
    pub on_a: bool,
    /// Läuft die Schleife hier in Richtung des Zugs?
    pub along: bool,
}

/// Herkunft eines Stücks einer umgebauten Schleife.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Source {
    /// Berührkurve dieser Rundung (auf Fläche A?).
    Contact(usize, bool),
    /// Stück einer Nachbarrundung auf dieser Fläche (Gehrung, K4); die Kante dahinter wird gekürzt.
    Miter,
    Seam(Id<Edge>),
    Other,
}

/// Umgebaute Schleife: ihre Stücke und je Stück seine Herkunft.
pub(super) struct NewLoop {
    pub segs: Vec<Seg>,
    pub sources: Vec<Source>,
}

impl NewLoop {
    /// Teilt eine Naht, in deren Innerem `p` liegt.
    pub fn split_other_use(&mut self, p: DVec3, weld: f64) {
        let inside = |s: &Seg| {
            let (f, d) = s.closest(p);
            (d <= weld && s.start().distance(p) > weld && s.end().distance(p) > weld).then_some(f)
        };
        for k in 0..self.segs.len() {
            if !matches!(self.sources[k], Source::Seam(_)) {
                continue;
            }
            let Some(f) = inside(&self.segs[k]) else {
                continue;
            };
            let s = self.segs[k].clone();
            let t = s.t0 + f * (s.t1 - s.t0);
            self.segs[k] = Seg::new(s.curve.clone(), s.t0, t);
            self.segs.insert(k + 1, Seg::new(s.curve, t, s.t1));
            self.sources.insert(k + 1, self.sources[k]);
            return;
        }
    }

    /// Je Stück: Ist es neu?
    pub fn replaced(&self) -> Vec<bool> {
        self.sources
            .iter()
            .map(|s| matches!(s, Source::Contact(..) | Source::Miter))
            .collect()
    }
}

/// Lässt Nähte weg, die von einem Kantenzug zu einem Pol und zurück laufen, ohne die Berührkurve
/// zu treffen: Am Kantenzug beginnen sie im abgetragenen Bereich, verlassen ihn also nie; der Pol
/// gehört nicht mehr zur Fläche.
fn drop_lost_spurs(
    old: &[LoopSeg],
    surface: &Surface,
    geoms: &[EdgeGeom],
    tol: &Tolerance,
) -> Vec<LoopSeg> {
    let mut out = old.to_vec();
    let mut k = 0;
    while out.len() > 2 && k < out.len() {
        let n = out.len();
        let (i, j) = (k, (k + 1) % n);
        let (before, after) = (out[(k + n - 1) % n].part, out[(k + 2) % n].part);
        let spur = out[i].seam.is_some() && out[i].seam == out[j].seam;
        if let (true, Some(p), Some(q)) = (spur, before, after)
            && (p.geom, p.on_a) == (q.geom, q.on_a)
        {
            let g = &geoms[p.geom];
            let contact = if p.on_a { &g.contact_a } else { &g.contact_b };
            let seam = &out[i].seg;
            let met = seam_hits(contact, g.range, seam, surface, tol)
                .iter()
                .any(|h| (h.seam_t - seam.t0) * (seam.t1 - h.seam_t) >= 0.0)
                // Beginnt die Berührkurve genau auf der Naht (symmetrische Lage), wechselt ihr
                // seitlicher Abstand dort das Vorzeichen nicht: Die Naht trifft sie trotzdem.
                || [g.range.0, g.range.1]
                    .iter()
                    .any(|&t| seam.closest(contact.point(t)).1 <= SEW_WELD * tol.linear);
            if !met {
                out.remove(i.max(j));
                out.remove(i.min(j));
                k = 0;
                continue;
            }
        }
        k += 1;
    }
    out
}

/// Ende eines Laufs auf dem Zug.
#[derive(Clone, Copy)]
struct Bound {
    /// Anteil des Zugs an der alten Ecke (0 bis 1).
    joint: f64,
    /// Parameter der Berührkurve.
    s: f64,
}

/// Ersetzt in einer Schleife von `surface` jeden Lauf aufeinanderfolgender Stücke desselben
/// Kantenzugs durch die Berührkurve. An den Enden des Zugs reicht sie bis zum Abschluss; endet
/// der Lauf dagegen an einer Naht der Fläche, bis zu deren Schnitt mit der Berührkurve. Über die
/// Naht der Rundungsfläche hinweg wird sie geteilt. Die neuen Teilungspunkte kommen nach `cuts`
/// (Nummer der Rundung, Fläche A, Parameter).
#[allow(clippy::too_many_arguments)]
pub(super) fn replace_rails(
    old: &[LoopSeg],
    surface: &Surface,
    geoms: &[EdgeGeom],
    ends: (&[EndCut], &[EndCut]),
    cuts: &mut Vec<(usize, bool, f64)>,
    face: &str,
    tol: &Tolerance,
) -> Result<NewLoop, BlendError> {
    let kept = drop_lost_spurs(old, surface, geoms, tol);
    let old = kept.as_slice();
    let n = old.len();
    let mut out = NewLoop {
        segs: Vec::with_capacity(n),
        sources: Vec::with_capacity(n),
    };
    // Setzt Stück `k` den Lauf von `k − 1` fort?
    let continues = |k: usize| {
        let (Some(p), Some(q)) = (old[(k + n - 1) % n].part, old[k].part) else {
            return false;
        };
        let g = &geoms[q.geom];
        let parts = g.rail.parts.len();
        let (from, to) = if q.along {
            (p.part, q.part)
        } else {
            (q.part, p.part)
        };
        let next = from + 1 == to || (g.rail.closed && from + 1 == parts && to == 0);
        n > 1 && parts > 1 && next && (p.geom, p.on_a, p.along) == (q.geom, q.on_a, q.along)
    };
    // Mit einem Laufanfang beginnen; eine Schleife ohne Anfang ist ganz ein geschlossener Zug.
    let whole = (0..n).all(continues);
    let first = if whole {
        // Am Anfang des Zugs beginnen, dort liegt die Naht der Rundungsfläche.
        (0..n)
            .find(|&k| {
                old[k].part.is_some_and(|p| {
                    let last = geoms[p.geom].rail.parts.len() - 1;
                    p.part == if p.along { 0 } else { last }
                })
            })
            .unwrap_or(0)
    } else {
        (0..n).find(|&k| !continues(k)).unwrap_or(0)
    };
    let mut i = 0;
    while i < n {
        let k = (first + i) % n;
        let Some(a) = old[k].part else {
            out.segs.push(old[k].seg.clone());
            out.sources
                .push(old[k].seam.map_or(Source::Other, Source::Seam));
            i += 1;
            continue;
        };
        let mut len = 1;
        while i + len < n && continues((k + len) % n) {
            len += 1;
        }
        let b = old[(k + len - 1) % n].part.unwrap_or(a);
        let run = Run {
            g: &geoms[a.geom],
            on_a: a.on_a,
            starts: &ends.0[a.geom],
            ends: &ends.1[a.geom],
        };
        let before = (n > 1 && !whole).then(|| &old[(k + n - 1) % n]);
        let after = (n > 1 && !whole).then(|| &old[(k + len) % n]);
        let fail =
            || BlendError::Unsupported(tr!("kernel-blend-edge-mismatch", face = role_label(face)));
        // Grenzen in Richtung des Zugs.
        let (lo_part, hi_part, lo_seam, hi_seam) = if a.along {
            (a.part, b.part, (before, true), (after, false))
        } else {
            (b.part, a.part, (after, false), (before, true))
        };
        let lo = run
            .bound(lo_part, false, lo_seam, surface, cuts, a.geom, tol)
            .ok_or_else(fail)?;
        let hi = run
            .bound(hi_part + 1, true, hi_seam, surface, cuts, a.geom, tol)
            .ok_or_else(fail)?;
        let mut pieces = run
            .pieces(lo, hi, tol)
            .ok_or_else(|| BlendError::TooLarge {
                face: face.to_string(),
            })?;
        let mut sources = vec![Source::Contact(a.geom, a.on_a); pieces.len()];
        // Neue Kanten zwischen der alten Ecke und dem Ende der Berührkurve (K3).
        if !run.g.closed {
            let source = |cut: &EndCut| match cut.a_incoming {
                Some(_) => Source::Other,
                None => Source::Miter,
            };
            if let Some(l) = run.starts.side_link(a.on_a).filter(|_| lo_part == 0) {
                pieces.insert(0, l.clone());
                sources.insert(0, source(run.starts));
            }
            let ends_here = hi_part + 1 == run.g.rail.parts.len();
            if let Some(l) = run.ends.side_link(a.on_a).filter(|_| ends_here) {
                pieces.push(l.reversed());
                sources.push(source(run.ends));
            }
        }
        if !a.along {
            pieces = pieces.iter().rev().map(Seg::reversed).collect();
            sources.reverse();
        }
        out.sources.extend(sources);
        out.segs.extend(pieces);
        i += len;
    }
    // Drehung der Schleife wie vorher (das erste alte Stück zuerst), wo sich nichts teilt.
    if out.segs.len() == n && first > 0 {
        out.segs.rotate_right(first);
        out.sources.rotate_right(first);
    }
    Ok(out)
}

/// Lauf auf einer Berührkurve.
struct Run<'a> {
    g: &'a EdgeGeom,
    on_a: bool,
    starts: &'a EndCut,
    ends: &'a EndCut,
}

impl Run<'_> {
    fn contact(&self) -> &Curve {
        if self.on_a {
            &self.g.contact_a
        } else {
            &self.g.contact_b
        }
    }

    /// Parameter der Berührkurve am Anfang bzw. Ende des Zugs.
    fn tip(&self, at_end: bool) -> f64 {
        let cut = if at_end { self.ends } else { self.starts };
        if self.on_a { cut.sa } else { cut.sb }
    }

    /// Grenze des Laufs an der Ecke `joint` des Zugs (vor Stück `joint`; `upper`: Ende des Laufs
    /// in Richtung des Zugs). `neighbour` ist das Nachbarstück der Schleife und ob es dort endet.
    #[allow(clippy::too_many_arguments)]
    fn bound(
        &self,
        joint: usize,
        upper: bool,
        (neighbour, at_end): (Option<&LoopSeg>, bool),
        surface: &Surface,
        cuts: &mut Vec<(usize, bool, f64)>,
        geom: usize,
        tol: &Tolerance,
    ) -> Option<Bound> {
        let parts = self.g.rail.parts.len();
        let tip = joint == 0 || joint == parts;
        let here = Bound {
            joint: self.g.rail.joints[joint],
            s: self.tip(upper),
        };
        let seam = match neighbour.filter(|l| l.seam.is_some()) {
            // Offenes Ende: der Abschluss. Ohne Naht (Zug füllt die Schleife, Nachbar ist selbst
            // eine Rundung): die Naht der Rundungsfläche.
            None => return tip.then_some(here),
            Some(_) if tip && !self.g.closed => return Some(here),
            Some(l) => &l.seg,
        };
        // Symmetrische Lage: Die Naht endet genau am Endquerschnitt, nichts zu teilen.
        if tip {
            let p = self.contact().point(here.s);
            let t = param_near(&seam.curve, p, if at_end { seam.t1 } else { seam.t0 });
            if seam.curve.point(t).distance(p) <= SEW_WELD * tol.linear {
                return Some(here);
            }
        }
        let hits = seam_hits(self.contact(), self.g.range, seam, surface, tol);
        let reach = END_SEARCH_FACTOR * (self.g.reach + tol.linear);
        let hit = trimming_hit(&hits, seam, at_end, reach)?;
        cuts.push((geom, self.on_a, hit.contact_s));
        Some(Bound {
            joint: here.joint,
            s: hit.contact_s,
        })
    }

    /// Berührkurve von `lo` bis `hi` in Richtung des Zugs, bei geschlossenen Zügen an der Naht der
    /// Rundungsfläche geteilt. `None`, wenn nichts übrig bleibt.
    fn pieces(&self, lo: Bound, hi: Bound, tol: &Tolerance) -> Option<Vec<Seg>> {
        let contact = self.contact();
        let (s0, s1) = self.g.range;
        let seg = |a: f64, b: f64| Seg::new(contact.clone(), a, b);
        if !self.g.closed {
            return Some(vec![seg(lo.s, hi.s)]);
        }
        let full = s1 - s0;
        let share = |s: f64| (s - s0) / full;
        let (from, mut to) = (share(lo.s), share(hi.s));
        // Umläufe so zählen, dass die Länge zu der des alten Laufs passt.
        let mut want = hi.joint - lo.joint;
        if want <= 0.0 {
            want += 1.0;
        }
        to += (want - (to - from)).round();
        if to <= from {
            return None;
        }
        let mut out = Vec::new();
        let mut at = from;
        while at < to {
            let turn = at.floor();
            let stop = to.min(turn + 1.0);
            // Genau am Ende der Kurve ihren letzten Parameter nehmen, nicht den gerundeten.
            let param = |f: f64, end: bool| match f - turn {
                0.0 => s0,
                1.0 => s1,
                _ if end && f == to => hi.s,
                _ if !end && f == from => lo.s,
                x => s0 + full * x,
            };
            out.push(seg(param(at, false), param(stop, true)));
            at = stop;
        }
        // Reste unter dem Schweißabstand fielen in `sew` zu einem Punkt zusammen.
        out.iter()
            .all(|s| s.length() > SEW_WELD * tol.linear)
            .then_some(out)
    }
}

/// Teilt die Berührkurve von `s0` nach `s1` an den Stellen `cuts` (in Laufrichtung geordnet).
pub(super) fn split_contact(contact: &Curve, s0: f64, s1: f64, cuts: &[f64]) -> Vec<Seg> {
    let mut inner: Vec<f64> = cuts
        .iter()
        .copied()
        .filter(|s| (s - s0) * (s1 - s) > 0.0)
        .collect();
    inner.sort_by(|a, b| ((a - s0).abs()).total_cmp(&(b - s0).abs()));
    inner.dedup();
    let mut at = s0;
    let mut out = Vec::with_capacity(inner.len() + 1);
    for s in inner.into_iter().chain([s1]) {
        out.push(Seg::new(contact.clone(), at, s));
        at = s;
    }
    out
}

/// Stelle, an der eine Berührkurve eine Naht mitten auf ihrem Lauf kreuzt.
#[derive(Clone, Copy)]
struct Crossing {
    hit: SeamHit,
    contact: (usize, bool),
}

/// Stücke aller Schleifen einer Fläche mit ihrem Nachfolger.
struct Linked {
    segs: Vec<Seg>,
    sources: Vec<Source>,
    next: Vec<usize>,
}

impl Linked {
    /// Teilt Stück `k` am Parameter `t`; liefert das neue zweite Stück.
    fn split(&mut self, k: usize, t: f64) -> usize {
        let new = self.segs.len();
        let s = &self.segs[k];
        self.segs.push(Seg::new(s.curve.clone(), t, s.t1));
        self.sources.push(self.sources[k]);
        self.next.push(self.next[k]);
        self.segs[k].t1 = t;
        self.next[k] = new;
        new
    }

    /// Teilt die Berührkurve `contact` bei `s`: das dort endende und das dort beginnende Stück.
    /// Liegt schon eine Ecke im Schweißabstand, gilt sie.
    fn split_contact(
        &mut self,
        contact: (usize, bool),
        s: f64,
        weld: f64,
    ) -> Option<(usize, usize)> {
        let own: Vec<usize> = (0..self.segs.len())
            .filter(|&k| self.sources[k] == Source::Contact(contact.0, contact.1))
            .collect();
        let p = self.segs[*own.first()?].curve.point(s);
        if let Some(&k) = own
            .iter()
            .find(|&&k| self.segs[k].end().distance(p) <= weld)
        {
            return Some((k, self.next[k]));
        }
        let k = own.into_iter().find(|&k| {
            let c = &self.segs[k];
            (s - c.t0) * (c.t1 - s) > 0.0
        })?;
        Some((k, self.split(k, s)))
    }
}

/// Nähte, die an keinem Kantenzug enden, deren Lauf aber durch den abgetragenen Bereich führt
/// (knapp neben der Kante vorbei): Das Stück darin entfällt. Die Schleife der Berührkurve und die
/// mit der Naht werden dort zu einer verbunden, so wie es wäre, wenn die Naht die Kante kreuzte.
/// Geht das nicht auf (ungerade Zahl von Kreuzungen, zwei Rundungen ineinander, die Fläche
/// zerfiele), bleiben die Schleifen unverändert, und die Prüfung der Kreuzungen lehnt ab.
pub(super) fn cut_passing_seams(
    loops: Vec<NewLoop>,
    surface: &Surface,
    geoms: &[EdgeGeom],
    cuts: &mut Vec<(usize, bool, f64)>,
    tol: &Tolerance,
) -> Vec<Vec<Seg>> {
    let plain = |loops: Vec<NewLoop>| loops.into_iter().map(|l| l.segs).collect();
    let mut contacts: Vec<(usize, bool)> = Vec::new();
    let mut seams: Vec<Id<Edge>> = Vec::new();
    for s in loops.iter().flat_map(|l| &l.sources) {
        match *s {
            Source::Contact(g, a) if !contacts.contains(&(g, a)) => contacts.push((g, a)),
            Source::Seam(e) if !seams.contains(&e) => seams.push(e),
            _ => {}
        }
    }
    if contacts.is_empty() || seams.is_empty() {
        return plain(loops);
    }
    let weld = SEW_WELD * tol.linear;
    // Alle Schleifen als verkettete Stücke; `heads` merkt sich ihren Anfang.
    let mut all = Linked {
        segs: Vec::new(),
        sources: Vec::new(),
        next: Vec::new(),
    };
    for l in &loops {
        let base = all.segs.len();
        let n = l.segs.len();
        all.segs.extend(l.segs.iter().cloned());
        all.sources.extend(&l.sources);
        all.next.extend((0..n).map(|k| base + (k + 1) % n));
    }
    let old = all.segs.len();
    let mut dropped: Vec<usize> = Vec::new();
    let mut new_cuts: Vec<(usize, bool, f64)> = Vec::new();
    let mut pairs = 0;
    for &e in &seams {
        let uses: Vec<usize> = (0..old)
            .filter(|&k| all.sources[k] == Source::Seam(e))
            .collect();
        let &[there, back] = uses.as_slice() else {
            return plain(loops);
        };
        let seam = all.segs[there].clone();
        let (a, b) = (seam.start(), seam.end());
        let mut found: Vec<Crossing> = Vec::new();
        for &c in &contacts {
            let g = &geoms[c.0];
            let curve = if c.1 { &g.contact_a } else { &g.contact_b };
            found.extend(
                seam_hits(curve, g.range, &seam, surface, tol)
                    .into_iter()
                    .filter(|h| (h.seam_t - seam.t0) * (seam.t1 - h.seam_t) > 0.0)
                    // Enden der Naht, die schon bis zur Berührkurve gekürzt sind.
                    .filter(|h| {
                        let p = seam.curve.point(h.seam_t);
                        p.distance(a) > weld && p.distance(b) > weld
                    })
                    .map(|hit| Crossing { hit, contact: c }),
            );
        }
        if found.is_empty() {
            continue;
        }
        let dir = (seam.t1 - seam.t0).signum();
        found.sort_by(|x, y| (x.hit.seam_t * dir).total_cmp(&(y.hit.seam_t * dir)));
        let paired = found.len().is_multiple_of(2)
            && found
                .chunks(2)
                .all(|c| c.len() == 2 && c[0].contact == c[1].contact);
        if !paired {
            return plain(loops);
        }
        // Hinweg von vorn, Rückweg von hinten: `f` und `r` sind die noch ungeteilten Stücke.
        let (mut f, r) = (there, back);
        for c in found.chunks(2) {
            let (x, y) = (c[0].hit, c[1].hit);
            let contact = c[0].contact;
            // Naht hin: f bis x, Mitte, Rest ab y. Zurück: r bis y, Mitte, Rest ab x.
            let mid_f = all.split(f, x.seam_t);
            let rest_f = all.split(mid_f, y.seam_t);
            let mid_r = all.split(r, y.seam_t);
            let rest_r = all.split(mid_r, x.seam_t);
            dropped.extend([mid_f, mid_r]);
            let Some((in_x, out_x)) = all.split_contact(contact, x.contact_s, weld) else {
                return plain(loops);
            };
            let Some((in_y, out_y)) = all.split_contact(contact, y.contact_s, weld) else {
                return plain(loops);
            };
            // Wurde das Stück ab x bei y noch einmal geteilt, bleibt `out_x` sein Anfang; das
            // Stück bis x kann dagegen jetzt erst bei y beginnen.
            let in_x = if in_x == in_y { out_y } else { in_x };
            all.next[f] = out_x;
            all.next[in_x] = rest_r;
            all.next[in_y] = rest_f;
            all.next[r] = out_y;
            new_cuts.push((contact.0, contact.1, x.contact_s));
            new_cuts.push((contact.0, contact.1, y.contact_s));
            pairs += 1;
            // Der Rückweg wird beim nächsten Paar vor diesem geteilt: weiter mit `r`.
            f = rest_f;
        }
    }
    if pairs == 0 {
        return plain(loops);
    }
    let mut seen = vec![false; all.segs.len()];
    for d in dropped {
        seen[d] = true;
    }
    let mut out: Vec<Vec<Seg>> = Vec::new();
    for k in 0..all.segs.len() {
        if seen[k] {
            continue;
        }
        let mut lp = Vec::new();
        let mut at = k;
        while !seen[at] {
            seen[at] = true;
            lp.push(all.segs[at].clone());
            at = all.next[at];
        }
        if at != k {
            return plain(loops);
        }
        out.push(lp);
    }
    if out.len() + pairs != loops.len() {
        return plain(loops);
    }
    cuts.extend(new_cuts);
    out
}
