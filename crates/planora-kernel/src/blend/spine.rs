//! Bahn über die Leitkurve (K6): Der Querschnitt folgt nicht der Kante, sondern der Kurve der
//! Kugelmitten, dem Schnitt der beiden um den Radius versetzten Nachbarflächen (bei Fasen dem
//! Schnitt der Flächen selbst). Sie ist auch dort glatt, wo die Kante einen Knick hat (Kegelspitze
//! auf einem Mantel), und läuft über das Kantenende hinaus; so entstehen schräge Enden.
//!
//! Nur für offene Züge mit festem Maß, und nur, wo die Bahn längs der Kante
//! ([`march_rail`](super::march::march_rail)) an einem Knick oder einem schrägen Ende scheitert.

use super::analytic::{EdgeGeom, SectionKind, VolumeModel};
use super::build::{Join, three_faces};
use super::chain::{Rail, leaving_direction};
use super::error::BlendError;
use super::march::{
    Adaptive, CONTACT_TOL, DERIV_STEP, EDGE_CURVATURE_LIMIT, SKIN_TOL, Station, arc_extent,
    check_budget, check_foot, check_section, finish, folded, march_adaptive, oblique_end,
    swept_volume, to_skin,
};
use super::section::{
    Beyond, FREEFORM_CURVATURE_MARGIN, Section, Side, chamfer_section, oval_curvature,
};
use super::topo::{EdgeSides, face_name};
use crate::geometry::Surface;
use crate::ids::Id;
use crate::topology::{Face, Solid, Vertex};
use planora_i18n::tr;
use planora_math::nurbs::{NurbsSurface, SkinSection, SkinTangent, skin_sided};
use planora_math::{DMat3, DVec3, Tolerance};

/// Stützpunkte der Leitkurve je Zug (Richtwert für die Schrittweite).
const PATH_STEPS: f64 = 256.0;
/// Höchstzahl Stützpunkte.
const MAX_PATH_POINTS: usize = 8192;
/// Schrittweite höchstens dieser Anteil des Maßes.
const PATH_STEP_SHARE: f64 = 0.25;
/// Newton-Schritte je Punkt.
const NEWTON_STEPS: usize = 24;
/// Kleinster Sinus zwischen den Flächennormalen; darunter ist die Leitkurve unbestimmt.
const MIN_CROSS: f64 = 1e-4;
/// Größte Richtungsänderung je Schritt (Sinus); darüber wird der Schritt halbiert.
const MAX_TURN: f64 = 0.2;
/// So weit läuft der Querschnitt über die Endfläche hinaus (Anteil des Maßes).
const OVERSHOOT: f64 = 0.05;
/// Suchweite um das Kantenende und längster Weg darüber hinaus, in Vielfachen der Reichweite.
const END_REACH: f64 = 8.0;
/// Prüfstellen je Stück längs und quer.
const CHECK_U: [f64; 5] = [1.0 / 6.0, 1.0 / 3.0, 0.5, 2.0 / 3.0, 5.0 / 6.0];
const CHECK_V: [f64; 9] = [0.0, 0.125, 0.25, 0.375, 0.5, 0.625, 0.75, 0.875, 1.0];
/// Stücke der Volumenschätzung.
const VOLUME_SPANS: usize = 64;

/// Leitkurve: Punkte mit Tangente, Parameter ist die aufsummierte Sehnenlänge.
struct Path {
    points: Vec<Node>,
}

/// Parameter, Punkt und Richtung.
type Node = (f64, DVec3, DVec3);

/// Die beiden Flächen und der Querschnitt.
struct Pair<'a> {
    a: Side<'a>,
    b: Side<'a>,
    names: [String; 2],
    kind: SectionKind,
    convex: bool,
    /// Sollabstand der Leitkurve von beiden Flächen (außen positiv).
    offset: f64,
    /// Maß, an dem sich Schrittweiten und Spielräume richten.
    size: f64,
}

impl Pair<'_> {
    /// Richtung der Leitkurve bei `p`, in Richtung `along`.
    fn tangent(&self, p: DVec3, along: DVec3) -> Option<DVec3> {
        let c = self.a.normal_at(p).cross(self.b.normal_at(p));
        // NaN gilt als unbestimmt.
        if c.is_nan() || c.length() <= MIN_CROSS {
            return None;
        }
        let t = c.normalize();
        Some(if t.dot(along) < 0.0 { -t } else { t })
    }

    /// Punkt mit den Abständen `offset` von beiden Flächen in der Ebene durch `p` quer zu `t`.
    fn settle(&self, p: DVec3, t: DVec3, offset: f64) -> Option<DVec3> {
        let eps = super::section::SECTION_RESIDUAL_REL * (1.0 + p.abs().max_element());
        let mut q = p;
        for _ in 0..NEWTON_STEPS {
            let f = DVec3::new(
                self.a.outside(q) - offset,
                self.b.outside(q) - offset,
                (q - p).dot(t),
            );
            if f.abs().max_element() <= eps {
                return Some(q);
            }
            let m = DMat3::from_cols(self.a.normal_at(q), self.b.normal_at(q), t).transpose();
            let step = m.inverse() * f;
            if !step.is_finite() {
                return None;
            }
            let limit = 0.5 * self.size;
            q -= step * (limit / step.length().max(limit));
        }
        None
    }

    fn station(&self, path: &Path, x: f64) -> Result<Station, BlendError> {
        check_budget()?;
        let lost = || BlendError::SpineLost;
        let (guess, along) = path.at(x);
        let p = self.settle(guess, along, self.offset).ok_or_else(lost)?;
        let t = self.tangent(p, along).ok_or_else(lost)?;
        let (na, nb) = (self.a.normal_at(p), self.b.normal_at(p));
        let (o, sec) = match self.kind {
            SectionKind::Fillet { radius } => {
                let sec = Section {
                    center: p,
                    pa: p - na * self.offset,
                    pb: p - nb * self.offset,
                };
                for (side, foot, name) in [
                    (self.a, sec.pa, &self.names[0]),
                    (self.b, sec.pb, &self.names[1]),
                ] {
                    check_foot(side, &p, foot, name)?;
                    let k = oval_curvature(side, foot, p - foot);
                    if k.is_nan() || radius * k >= 1.0 - FREEFORM_CURVATURE_MARGIN {
                        return Err(BlendError::CurvatureTooSmall { face: name.clone() });
                    }
                }
                let o = p - (na + nb) * (self.offset / (1.0 + na.dot(nb)));
                let o = o.is_finite().then(|| self.settle(o, t, 0.0)).flatten();
                (o.ok_or_else(lost)?, sec)
            }
            SectionKind::Chamfer(spec) => {
                // In die Flächen hinein: bei konvexen Kanten von der anderen Außennormale weg.
                let into = |own: DVec3, other: DVec3| {
                    let w = t.cross(own).normalize_or_zero();
                    if (w.dot(other) < 0.0) == self.convex {
                        w
                    } else {
                        -w
                    }
                };
                let (wa, wb) = (into(na, nb), into(nb, na));
                let sec = chamfer_section(self.a, self.b, p, t, self.convex, wa, wb, spec)?;
                (p, sec)
            }
        };
        Ok(Station {
            x,
            o,
            tangent: t,
            sec,
            kind: self.kind,
        })
    }
}

impl Path {
    /// Startwert und Richtung bei `x` (kubisch zwischen den Stützpunkten).
    fn at(&self, x: f64) -> (DVec3, DVec3) {
        let i = self
            .points
            .partition_point(|p| p.0 <= x)
            .clamp(1, self.points.len() - 1);
        let ((x0, p0, t0), (x1, p1, t1)) = (self.points[i - 1], self.points[i]);
        let h = x1 - x0;
        let f = (x - x0) / h;
        let (g, d) = (1.0 - f, (p1 - p0) / h);
        let p =
            p0 * (g * g * (1.0 + 2.0 * f)) + t0 * (h * f * g * g) + p1 * (f * f * (3.0 - 2.0 * f))
                - t1 * (h * f * f * g);
        let v = d * (6.0 * f * g) + t0 * (g * (1.0 - 3.0 * f)) + t1 * (f * (3.0 * f - 2.0));
        (p, v.normalize_or_zero())
    }
}

/// Endfläche eines Zugs: Fläche und Vorzeichen, mit dem ihr Abstand hinter dem Kantenende
/// positiv ist.
struct End<'a> {
    surface: &'a Surface,
    sign: f64,
    at: DVec3,
}

impl<'a> End<'a> {
    /// `cut`: die Fläche, an der die Rundung endet; sonst die dritte Fläche der Ecke.
    fn new(
        solid: &'a Solid,
        rail: &Rail,
        sides: &EdgeSides,
        at_end: bool,
        cut: Option<&'a Surface>,
    ) -> Option<End<'a>> {
        let v = rail.tip_vertex(solid, at_end)?;
        if let Some(surface) = cut {
            return End::at(solid, rail, at_end, v, surface);
        }
        let faces = three_faces(solid, v).ok()?;
        let rest: Vec<Id<Face>> = faces
            .into_iter()
            .filter(|f| *f != sides.a.face && *f != sides.b.face)
            .collect();
        let &[c] = rest.as_slice() else {
            return None;
        };
        End::at(solid, rail, at_end, v, &solid.faces[c].surface)
    }

    fn at(
        solid: &Solid,
        rail: &Rail,
        at_end: bool,
        v: Id<Vertex>,
        surface: &'a Surface,
    ) -> Option<End<'a>> {
        let at = solid.vertices[v].point;
        let (u, w) = surface.project(at);
        let slope = -surface
            .normal(u, w)
            .dot(leaving_direction(solid, rail.tip_edge(at_end), v));
        (slope.abs() > MIN_CROSS).then(|| End {
            surface,
            sign: slope.signum(),
            at,
        })
    }

    fn beyond(&self, p: DVec3) -> f64 {
        self.sign * self.surface.implicit(p)
    }
}

/// Eine Richtung der Leitkurve ab `start`, bis der ganze Querschnitt hinter der Endfläche liegt,
/// und zwei Schritte weiter (für die Ableitungen).
fn walk(
    pair: &Pair,
    (start, along): (DVec3, DVec3),
    h: f64,
    end: &End,
    longest: f64,
) -> Result<(Vec<Node>, f64), BlendError> {
    let oblique = || BlendError::Unsupported(oblique_end());
    let mut out = vec![(0.0, start, along)];
    let mut found = None;
    let mut extra = 0;
    while found.is_none() || extra < 2 {
        let &(x, p, t) = out.last().ok_or(BlendError::SpineLost)?;
        if out.len() >= MAX_PATH_POINTS || x > longest {
            return Err(oblique());
        }
        let mut step = h;
        let (q, tq) = loop {
            let next = pair
                .settle(p + t * step, t, pair.offset)
                .and_then(|q| Some((q, pair.tangent(q, t)?)))
                .filter(|(_, tq)| tq.cross(t).length() <= MAX_TURN);
            match next {
                Some(n) => break n,
                None if step > h / 64.0 => step *= 0.5,
                None => return Err(BlendError::SpineLost),
            }
        };
        let x = x + p.distance(q);
        out.push((x, q, tq));
        if found.is_some() {
            extra += 1;
            continue;
        }
        // Erst nahe am Kantenende gegen die Endfläche prüfen: Weiter weg kann ihre Fortsetzung
        // den Zug noch einmal schneiden.
        let local = Path {
            points: vec![(0.0, p, t), (p.distance(q), q, tq)],
        };
        let near = q.distance(end.at) <= END_REACH * pair.size * 4.0;
        if near {
            let st = pair.station(&local, p.distance(q))?;
            let reach = st.sec.pa.distance(st.o).max(st.sec.pb.distance(st.o));
            let past = [st.o, st.sec.pa, st.sec.pb, st.sec.center]
                .iter()
                .all(|p| end.beyond(*p) > OVERSHOOT * pair.size);
            if past && st.o.distance(end.at) <= END_REACH * reach.max(pair.size) {
                found = Some(x);
            }
        }
    }
    Ok((out, found.ok_or_else(oblique)?))
}

/// Rundung bzw. Fase längs des offenen Zugs `rail` auf der Bahn der Kugelmitte; sie reicht über
/// beide Kantenenden hinaus (`free_ends`). `joins`: an jedem Ende der glatte Übergang in eine
/// andere Rundung; ohne ihn endet sie an der dritten Fläche der Ecke.
pub(super) fn spine_geom(
    solid: &Solid,
    rail: Rail,
    sides: &EdgeSides,
    convex: bool,
    kind: SectionKind,
    joins: [Option<&Join>; 2],
    tol: &Tolerance,
) -> Result<EdgeGeom, BlendError> {
    let oblique = || BlendError::Unsupported(oblique_end());
    let side = |f: Id<Face>| {
        solid
            .faces
            .get(f)
            .map(|f| Side::new(&f.surface, f.same_sense))
            .ok_or(BlendError::EdgeNotFound)
    };
    let (offset, size) = match kind {
        SectionKind::Fillet { radius } => (if convex { -radius } else { radius }, radius),
        SectionKind::Chamfer(spec) => (0.0, spec.size()),
    };
    let (mut a, mut b) = (side(sides.a.face)?, side(sides.b.face)?);
    if matches!(kind, SectionKind::Chamfer(_)) {
        for (k, join) in joins.iter().enumerate() {
            let Some(j) = join else { continue };
            let own = if j.on_a { &mut a } else { &mut b };
            own.beyond[k] = Some(Beyond {
                at: j.at,
                toward: j.toward,
                ..Beyond::of(&solid.faces[j.next])
            });
        }
    }
    let pair = Pair {
        a,
        b,
        names: [
            face_name(solid, sides.a.face),
            face_name(solid, sides.b.face),
        ],
        kind,
        convex,
        offset,
        size,
    };
    let ends = [
        End::new(solid, &rail, sides, false, joins[0].map(|j| &j.plane)).ok_or_else(oblique)?,
        End::new(solid, &rail, sides, true, joins[1].map(|j| &j.plane)).ok_or_else(oblique)?,
    ];
    let lengths: Vec<f64> = rail
        .parts
        .iter()
        .map(|&(e, _)| super::march::arc_length(&solid.edges[e]))
        .collect();
    let total: f64 = lengths.iter().sum();
    // Start in der Mitte der längsten Kante.
    let k = (0..lengths.len())
        .max_by(|&x, &y| lengths[x].total_cmp(&lengths[y]))
        .ok_or(BlendError::EdgeNotFound)?;
    let (e, forward) = (&solid.edges[rail.parts[k].0], rail.parts[k].1);
    let t = 0.5 * (e.t0 + e.t1);
    let o = e.curve.point(t);
    let along = e.curve.tangent(t).normalize_or_zero()
        * (e.t1 - e.t0).signum()
        * if forward { 1.0 } else { -1.0 };
    let (na, nb) = (pair.a.normal_at(o), pair.b.normal_at(o));
    let guess = o + (na + nb) * (offset / (1.0 + na.dot(nb)));
    let start = guess
        .is_finite()
        .then(|| pair.settle(guess, along, offset))
        .flatten()
        .ok_or(BlendError::SpineLost)?;
    let ts = pair.tangent(start, along).ok_or(BlendError::SpineLost)?;
    let h = (total / PATH_STEPS)
        .min(PATH_STEP_SHARE * size)
        .max(4.0 * total / MAX_PATH_POINTS as f64);
    let longest = 2.0 * total + 4.0 * END_REACH * size;
    let (back, x0) = walk(&pair, (start, -ts), h, &ends[0], longest)?;
    let (ahead, x1) = walk(&pair, (start, ts), h, &ends[1], longest)?;
    let path = Path {
        points: back[1..]
            .iter()
            .rev()
            .map(|&(x, p, t)| (x0 - x, p, -t))
            .chain(ahead.iter().map(|&(x, p, t)| (x0 + x, p, t)))
            .collect(),
    };
    let length = x0 + x1;
    let section_at = |x: f64, _: Option<&Station>| -> Result<Station, BlendError> {
        let st = pair.station(&path, x)?;
        check_section(&st, tol)?;
        // Benachbarte Querschnittsebenen dürfen sich im Bereich des Querschnitts nicht kreuzen.
        let d = 0.25 * h;
        let (l, r) = (path.at(x - d), path.at(x + d));
        let curvature = (r.1 - l.1) / l.0.distance(r.0);
        let reach = match kind {
            SectionKind::Fillet { radius } => radius * arc_extent(&st.sec, curvature),
            SectionKind::Chamfer(_) => (st.sec.pa - st.o)
                .dot(curvature)
                .max((st.sec.pb - st.o).dot(curvature)),
        };
        if reach.is_nan() || reach >= EDGE_CURVATURE_LIMIT {
            return Err(BlendError::Unsupported(tr!(
                "kernel-blend-too-big-for-curvature"
            )));
        }
        Ok(st)
    };
    let derive = |stations: &[Station],
                  _: &[SkinSection],
                  i: usize,
                  left: f64,
                  right: f64,
                  _: f64,
                  _: bool|
     -> Result<(SkinTangent, SkinTangent), BlendError> {
        let x = stations[i].x;
        // Die Bahn reicht über beide Enden hinaus: überall zentral.
        let d = left.min(right).min(h);
        let (l, r) = (
            to_skin(&section_at(x - d, None)?)?,
            to_skin(&section_at(x + d, None)?)?,
        );
        let slow = [0.0, 0.5, 1.0]
            .iter()
            .any(|&v| l.point(v).distance(r.point(v)) < 2.0 * d * DERIV_STEP);
        if slow {
            return Err(BlendError::Unsupported(folded()));
        }
        let t = SkinTangent::between(&l, &r, 2.0 * d);
        Ok((t, t))
    };
    let check_span = |surface: &NurbsSurface,
                      w: &[Station],
                      _: &Station|
     -> Result<Option<Station>, BlendError> {
        let mut mid = None;
        for f in CHECK_U {
            let x = w[0].x + (w[1].x - w[0].x) * f;
            let exact = section_at(x, None)?;
            let want = to_skin(&exact)?;
            let near = CHECK_V
                .iter()
                .all(|&v| surface.point(x, v).distance(want.point(v)) <= SKIN_TOL)
                && pair.a.outside(surface.point(x, 0.0)).abs() <= CONTACT_TOL
                && pair.b.outside(surface.point(x, 1.0)).abs() <= CONTACT_TOL;
            if !near {
                return Ok(None);
            }
            if f == 0.5 {
                mid = Some(exact);
            }
        }
        Ok(mid)
    };
    let skin_of =
        |sk: &[SkinSection], lefts: &[SkinTangent], rights: &[SkinTangent], xs: &[f64]| {
            skin_sided(sk, lefts, rights, xs).map_err(|err| {
                BlendError::Unsupported(tr!(
                    "kernel-blend-surface-cannot-form",
                    err = err.to_string()
                ))
            })
        };
    let (surface, stations, mids) = march_adaptive(Adaptive {
        length,
        closed: false,
        breaks: &[],
        knots: Vec::new(),
        section_at: &section_at,
        derive: &derive,
        check_span: &check_span,
        skin_of: &skin_of,
    })?;
    // Das Volumen zählt nur bis zu den Endflächen: im Mittel über Ecke und Berührpunkte.
    let stop = |end: &End, from: f64, to: f64| -> Result<f64, BlendError> {
        let pick: [fn(&Station) -> DVec3; 3] = [|s| s.o, |s| s.sec.pa, |s| s.sec.pb];
        let mut sum = 0.0;
        for p in pick {
            let (mut lo, mut hi) = (from, to);
            for _ in 0..40 {
                let m = 0.5 * (lo + hi);
                if end.beyond(p(&section_at(m, None)?)) > 0.0 {
                    hi = m;
                } else {
                    lo = m;
                }
            }
            sum += 0.5 * (lo + hi);
        }
        Ok(sum / 3.0)
    };
    let (lo, hi) = (stop(&ends[0], x0, 0.0)?, stop(&ends[1], x0, length)?);
    let at = |i: usize| lo + (hi - lo) * i as f64 / (2 * VOLUME_SPANS) as f64;
    let all = (0..=2 * VOLUME_SPANS)
        .map(|i| section_at(at(i), None))
        .collect::<Result<Vec<_>, _>>()?;
    let (even, odd): (Vec<Station>, Vec<Station>) = (
        all.iter().step_by(2).copied().collect(),
        all.iter().skip(1).step_by(2).copied().collect(),
    );
    let mut g = finish(rail, sides, convex, length, surface, &stations, &mids)?;
    g.volume = VolumeModel::Total {
        volume: swept_volume(&even, &odd),
    };
    g.free_ends = true;
    Ok(g)
}
