//! Passen Ecken, Kanten und Flächen nach dem Skalieren noch zusammen?
//!
//! Vergrößern vergrößert auch den Restfehler angenäherter Schnittkanten: 5e-6 mm neben der Fläche
//! werden beim Faktor 25,4 zu 1,3e-4 mm, über der Modelltoleranz. Solche Kanten werden auf den
//! skalierten Flächen neu angenähert, ihre Ecken auf alle anliegenden Flächen gerückt. Exakte
//! Kurven (Geraden, Kegelschnitte, genau liegende Freiformkurven) behalten ihre Form; nur ihr
//! Bereich folgt der Ecke.

use crate::boolean::NURBS_NODE_TOL;
use crate::error::KernelError;
use crate::geometry::{Curve, Surface, curve_is_freeform};
use crate::ids::Id;
use crate::scale::symmetric_axes;
use crate::topology::{Edge, Solid, Vertex, edge_uses};
use crate::validate::{edge_surface_tol, validate_with};
use planora_math::nurbs::{MAX_CONTROL_POINTS, NurbsCurve, NurbsError};
use planora_math::{DMat3, DVec3, Tolerance};
use std::cell::Cell;

/// Prüfstellen je Kante mindestens und je Knotenabschnitt: Der Fehler einer kubischen Annäherung
/// schwingt zwischen zwei Knoten höchstens wenige Male.
const MIN_SAMPLES: usize = 64;
const SAMPLES_PER_SPAN: usize = 4;
/// Dreht sich die Kurve zwischen zwei Prüfstellen um mehr (rad), kommen weitere dazwischen: In einer
/// engen Biegung (einseitig gestreckt) ist auch der Hochpunkt des Fehlers schmal.
const MAX_TURN: f64 = 0.1;
const TURN_DEPTH: usize = 8;
/// Hochpunkte der Prüfstellen ab diesem Anteil des größten werden genauer gesucht.
const PEAK_FROM: f64 = 0.1;
const PEAK_STEPS: usize = 10;
/// Ab diesem Anteil der Toleranz wird eine Kante neu angenähert; die Prüfstellen treffen den
/// Hochpunkt nicht genau.
const REFINE_FROM: f64 = 0.8;
/// Versuche, eine Kante neu anzunähern; jeder halbiert die Abschnitte, die noch nicht passen.
/// Höchstens so viele Abschnitte: Jeder bringt mindestens zwei Kontrollpunkte mit.
const REFIT_ROUNDS: usize = 14;
const MAX_REFIT_SPANS: usize = MAX_CONTROL_POINTS / 2 - 1;
/// Schritt für die Ableitung der Verschiebung als Anteil eines Abschnitts.
const SLOPE_STEP: f64 = 1e-3;
/// Unterschied der Ableitungen vor und hinter einem Knoten (Anteil), der noch als glatt gilt.
const SMOOTH: f64 = 1e-6;
/// Schritte beim Rücken eines Punkts auf seine Flächen; bei fast tangentialen Flächen konvergiert
/// es nur linear.
const SETTLE_STEPS: usize = 60;
/// Eigenwerte unter diesem Anteil des größten gelten als 0 (Normalen unter etwa 1e-3 rad): In
/// dieser Richtung bestimmen die Flächen keinen Ort, der Punkt bleibt dort stehen.
const FLAT_EIGEN: f64 = 1e-6;
/// Größter Weg eines Punkts in Vielfachen von [`NURBS_NODE_TOL`] und Vergrößerung.
const SETTLE_REACH: f64 = 50.0;

/// Prüft das Ergebnis `new` einer Skalierung von `old`; `growth` ist der größte Faktor. Passen
/// angenäherte Kanten nicht mehr, werden sie neu gerechnet; gelingt das nicht, gibt es keinen
/// Körper ([`KernelError::ScaleMisfit`]).
pub(crate) fn fitted(
    old: &Solid,
    new: Solid,
    growth: f64,
    tol: &Tolerance,
) -> Result<Solid, KernelError> {
    // Ohne Vergrößerung rückt kein Punkt von seiner Fläche weg.
    if growth <= 1.0 {
        validate_with(&new, tol).map_err(|e| misfit(&e))?;
        return Ok(new);
    }
    let mut refit = Refit::new(&new, growth, tol);
    let failure = match refit.run() {
        Ok(false) => None,
        Ok(true) => match check_fit(old, &refit.solid, tol) {
            Ok(()) => return Ok(refit.solid),
            Err(e) => Some(e),
        },
        Err(e) => Some(e),
    };
    // Nachbessern beginnt schon knapp unter der Toleranz: Vielleicht passt der Körper auch so.
    check_fit(old, &new, tol).map_err(|e| failure.unwrap_or(e))?;
    Ok(new)
}

fn misfit(cause: &dyn std::fmt::Display) -> KernelError {
    KernelError::ScaleMisfit(cause.to_string())
}

/// Erlaubter Abstand der Kantenenden zu ihren Ecken.
fn end_tol(s: &Solid, tol: &Tolerance) -> f64 {
    let freeform = s.edges.iter().any(|(_, e)| curve_is_freeform(&e.curve))
        || s.faces
            .iter()
            .any(|(_, f)| matches!(f.surface, Surface::Nurbs(_)));
    if freeform {
        tol.linear.max(NURBS_NODE_TOL)
    } else {
        tol.linear
    }
}

/// Kantenenden an ihren Ecken, Kanten auf ihren Flächen, dann der Aufbau. Ein Fehler, der schon
/// vor dem Skalieren so groß war, zählt nicht.
fn check_fit(old: &Solid, new: &Solid, tol: &Tolerance) -> Result<(), KernelError> {
    let grew = |now: f64, limit: f64, before: &dyn Fn() -> f64| {
        // NaN gilt als zu groß.
        let fits = now <= limit;
        !(fits || now <= before() * (1.0 + 1e-9))
    };
    let at_ends = end_tol(new, tol);
    for ((_, a), (id, b)) in old.edges.iter().zip(new.edges.iter()) {
        let now = end_gap(new, b);
        if grew(now, at_ends, &|| end_gap(old, a)) {
            return Err(misfit(&format!("edge {} ends {now:e} mm off", id.index())));
        }
    }
    let uses = edge_uses(new);
    for ((id, b), faces) in new.edges.iter().zip(&uses) {
        // `new` ist `old` nach dem Strecken, gleich nummeriert.
        let a = &old.edges[old.edges.counterpart(id)];
        for f in faces.iter().map(|u| u.0) {
            let was = &old.faces[old.faces.counterpart(f)];
            let (sa, sb) = (&was.surface, &new.faces[f].surface);
            let now = surface_gap(b, sb);
            if grew(now, edge_surface_tol(&b.curve, sb, tol), &|| {
                surface_gap(a, sa)
            }) {
                return Err(misfit(&format!(
                    "edge {} lies {now:e} mm off face {}",
                    id.index(),
                    f.index()
                )));
            }
        }
    }
    validate_with(new, tol).map_err(|e| misfit(&e))?;
    Ok(())
}

fn end_gap(s: &Solid, e: &Edge) -> f64 {
    let gap = |t: f64, v: Id<Vertex>| e.curve.point(t).distance(s.vertices[v].point);
    larger(gap(e.t0, e.start), gap(e.t1, e.end))
}

/// Größter Abstand der Kante zur Fläche an den Stellen [`sample_params`]; NaN bleibt NaN.
fn surface_gap(e: &Edge, s: &Surface) -> f64 {
    let hint = Cell::new(None);
    let gap = |t: f64| s.implicit_hinted(e.curve.point(t), &hint).abs();
    let params = sample_params(e, SAMPLES_PER_SPAN);
    let gaps: Vec<f64> = params.iter().map(|&t| gap(t)).collect();
    let mut worst = gaps.iter().fold(0.0, |m, &d| larger(m, d));
    let last = params.len() - 1;
    let from = PEAK_FROM * worst;
    for i in 0..=last {
        let (a, b) = (i.saturating_sub(1), (i + 1).min(last));
        if gaps[i] < from || gaps[i] < gaps[a] || gaps[i] < gaps[b] {
            continue;
        }
        // Goldener Schnitt zwischen den Nachbarn.
        let (mut lo, mut hi) = (params[a], params[b]);
        let golden = 0.5 * (5.0_f64.sqrt() - 1.0);
        for _ in 0..PEAK_STEPS {
            let (c, d) = (hi - golden * (hi - lo), lo + golden * (hi - lo));
            let (gc, gd) = (gap(c), gap(d));
            worst = larger(larger(worst, gc), gd);
            if gc >= gd {
                hi = d;
            } else {
                lo = c;
            }
        }
    }
    worst
}

/// Der größere Wert; NaN gewinnt (anders als bei `f64::max`).
fn larger(a: f64, b: f64) -> f64 {
    if a.is_nan() || b <= a { a } else { b }
}

/// Parameter von `t0` bis `t1`: je Knotenabschnitt `per_span` Schritte, im Ganzen mindestens
/// [`MIN_SAMPLES`], dichter in engen Biegungen ([`MAX_TURN`]).
fn sample_params(e: &Edge, per_span: usize) -> Vec<f64> {
    let stops = span_ends(e);
    let steps = per_span.max(MIN_SAMPLES.div_ceil(stops.len() - 1));
    let rough = divided(&stops, steps);
    let mut out = vec![rough[0]];
    for w in rough.windows(2) {
        turn_steps(&e.curve, w[0], w[1], TURN_DEPTH, &mut out);
        out.push(w[1]);
    }
    if e.t1 < e.t0 {
        out.reverse();
    }
    out
}

/// Zwischenstellen von `a` bis `b` (beide ausgenommen), bis sich die Kurve je Schritt wenig dreht.
fn turn_steps(c: &Curve, a: f64, b: f64, depth: usize, out: &mut Vec<f64>) {
    let along = |t: f64| c.tangent(t).normalize_or_zero();
    if depth == 0 || along(a).cross(along(b)).length() <= MAX_TURN {
        return;
    }
    let mid = 0.5 * (a + b);
    turn_steps(c, a, mid, depth - 1, out);
    out.push(mid);
    turn_steps(c, mid, b, depth - 1, out);
}

/// Knoten der Kante mit beiden Enden, aufsteigend. Läuft sie über die Naht einer geschlossenen
/// Kurve, wiederholen sich die Knoten um den Umlauf versetzt.
fn span_ends(e: &Edge) -> Vec<f64> {
    let (lo, hi) = (e.t0.min(e.t1), e.t0.max(e.t1));
    let mut inside = Vec::new();
    if let Curve::Nurbs(c) = &e.curve {
        let (first, last) = c.domain();
        let turn = last - first;
        let gap = 1e-9 * (hi - lo);
        let turns = |t: f64| ((t - first) / turn).floor() as i64;
        for k in turns(lo)..=turns(hi) {
            let moved = c.knots().knots().iter().map(|t| t + k as f64 * turn);
            inside.extend(moved.filter(|t| *t > lo + gap && *t < hi - gap));
        }
        inside.sort_by(f64::total_cmp);
        inside.dedup_by(|b, a| *b <= *a + gap);
    }
    [vec![lo], inside, vec![hi]].concat()
}

/// Jeder Abschnitt in `steps` gleiche Teile zerlegt.
fn divided(stops: &[f64], steps: usize) -> Vec<f64> {
    let mut out: Vec<f64> = stops
        .windows(2)
        .flat_map(|w| (0..steps).map(|k| w[0] + (w[1] - w[0]) * k as f64 / steps as f64))
        .collect();
    out.extend(stops.last());
    out
}

/// Fläche mit Startwert für die nächste Fußpunktsuche.
struct Carrier<'a> {
    surface: &'a Surface,
    foot: Option<(f64, f64)>,
}

impl<'a> Carrier<'a> {
    fn new(surface: &'a Surface) -> Self {
        Carrier {
            surface,
            foot: None,
        }
    }

    /// Fußpunkt und Normale zu `p`; `None` ohne Normale (Spitze, Pol).
    fn plane(&mut self, p: DVec3) -> Option<(DVec3, DVec3)> {
        let (u, v) = match self.foot {
            Some(at) => self.surface.project_near(p, at),
            None => self.surface.project(p),
        };
        self.foot = Some((u, v));
        let (q, n) = (self.surface.point(u, v), self.surface.normal(u, v));
        (q.is_finite() && n.is_finite() && n != DVec3::ZERO).then_some((q, n))
    }
}

/// Rückt `p` auf alle Flächen und Kurven und, mit `across`, in die Ebene durch einen Punkt mit
/// dieser Normale: Newton mit der kürzesten Ausgleichslösung. `None`, wenn das nicht konvergiert
/// oder weiter als `reach` weg führt.
fn settle(
    p: DVec3,
    carriers: &mut [Carrier],
    curves: &[&Curve],
    across: Option<(DVec3, DVec3)>,
    reach: f64,
) -> Option<DVec3> {
    let mut x = p;
    for _ in 0..SETTLE_STEPS {
        let mut planes: Vec<(DVec3, DVec3)> = across.into_iter().collect();
        planes.extend(carriers.iter_mut().filter_map(|c| c.plane(x)));
        for c in curves {
            let t = c.project(x);
            if let Some(d) = c.tangent(t).try_normalize() {
                let (e, f) = d.any_orthonormal_pair();
                planes.extend([(c.point(t), e), (c.point(t), f)]);
            }
        }
        let (mut m, mut r) = (DMat3::ZERO, DVec3::ZERO);
        for (q, n) in planes {
            m += DMat3::from_cols(n * n.x, n * n.y, n * n.z);
            r += n * n.dot(q - x);
        }
        let (values, axes) = symmetric_axes(m);
        let largest = values.iter().copied().fold(0.0, f64::max);
        let step: DVec3 = values
            .iter()
            .zip(axes)
            .filter(|(k, _)| **k > FLAT_EIGEN * largest)
            .map(|(k, a)| a * (a.dot(r) / k))
            .sum();
        x += step;
        // Auch NaN endet hier.
        let near = x.distance(p) <= reach;
        if !near {
            return None;
        }
        if step.length() <= 1e-10 + 1e-14 * x.length() {
            return Some(x);
        }
    }
    None
}

struct Refit<'a> {
    solid: Solid,
    /// Flächen je Kante, ohne Doppelte.
    faces: Vec<Vec<usize>>,
    /// Die Trägerflächen vor dem Nachbessern; sie ändern sich nicht.
    source: &'a Solid,
    end_limit: f64,
    reach: f64,
    tol: &'a Tolerance,
}

impl<'a> Refit<'a> {
    fn new(s: &'a Solid, growth: f64, tol: &'a Tolerance) -> Self {
        let faces = edge_uses(s)
            .into_iter()
            .map(|uses| {
                let mut fs: Vec<usize> = uses.into_iter().map(|u| u.0.index()).collect();
                fs.sort_unstable();
                fs.dedup();
                fs
            })
            .collect();
        Refit {
            solid: s.clone(),
            faces,
            source: s,
            end_limit: REFINE_FROM * end_tol(s, tol),
            reach: SETTLE_REACH * NURBS_NODE_TOL * growth,
            tol,
        }
    }

    fn surface(&self, f: usize) -> &'a Surface {
        &self.source.faces[self.source.faces.nth(f)].surface
    }

    /// Liegt die Kante nicht mehr sicher auf ihren Flächen?
    fn is_off(&self, e: &Edge, faces: &[usize]) -> bool {
        faces.iter().any(|&f| {
            let s = self.surface(f);
            let fits = surface_gap(e, s) <= REFINE_FROM * edge_surface_tol(&e.curve, s, self.tol);
            !fits
        })
    }

    /// Bessert nach; `false`, wenn nichts zu tun war.
    fn run(&mut self) -> Result<bool, KernelError> {
        let ids: Vec<Id<Edge>> = self.solid.edges.iter().map(|(id, _)| id).collect();
        let mut again: Vec<bool> = ids
            .iter()
            .map(|&id| {
                let e = &self.solid.edges[id];
                curve_is_freeform(&e.curve) && self.is_off(e, &self.faces[id.index()])
            })
            .collect();
        let mut settled = vec![false; self.solid.vertices.len()];
        // Eine gerückte Ecke kann weitere Kanten verdrängen, deren andere Ecke dann auch folgt.
        loop {
            let mut open: Vec<Id<Vertex>> = Vec::new();
            for (k, &id) in ids.iter().enumerate() {
                let e = &self.solid.edges[id];
                if again[k] {
                    open.extend([e.start, e.end]);
                    continue;
                }
                let fits = end_gap(&self.solid, e) <= self.end_limit;
                if !fits {
                    // Beide Ecken stehen schon richtig: Dann passt die Kurve selbst nicht mehr.
                    again[k] = curve_is_freeform(&e.curve)
                        && settled[e.start.index()]
                        && settled[e.end.index()];
                    open.extend([e.start, e.end]);
                }
            }
            open.retain(|v| !settled[v.index()]);
            open.sort_unstable_by_key(|v| v.index());
            open.dedup();
            if open.is_empty() {
                break;
            }
            for v in open {
                self.settle_vertex(v, &ids, &again)?;
                settled[v.index()] = true;
            }
        }
        for (k, &id) in ids.iter().enumerate() {
            if again[k] {
                self.refit_edge(id)?;
            }
        }
        Ok(settled.contains(&true))
    }

    /// Rückt die Ecke auf ihre Flächen und exakten Kanten; deren Bereiche folgen.
    fn settle_vertex(
        &mut self,
        v: Id<Vertex>,
        ids: &[Id<Edge>],
        again: &[bool],
    ) -> Result<(), KernelError> {
        let here: Vec<Id<Edge>> = ids
            .iter()
            .copied()
            .filter(|&id| {
                let e = &self.solid.edges[id];
                e.start == v || e.end == v
            })
            .collect();
        let mut faces: Vec<usize> = here
            .iter()
            .flat_map(|id| self.faces[id.index()].iter().copied())
            .collect();
        faces.sort_unstable();
        faces.dedup();
        let mut carriers: Vec<Carrier> = faces
            .iter()
            .map(|&f| Carrier::new(self.surface(f)))
            .collect();
        let curves: Vec<&Curve> = here
            .iter()
            .map(|&id| &self.source.edges[id].curve)
            .filter(|c| !curve_is_freeform(c))
            .collect();
        let p = self.solid.vertices[v].point;
        let Some(q) = settle(p, &mut carriers, &curves, None, self.reach) else {
            return Err(misfit(&format!("vertex {} finds no place", v.index())));
        };
        self.solid.vertices[v].point = q;
        for id in here.into_iter().filter(|id| !again[id.index()]) {
            let e = &mut self.solid.edges[id];
            if e.start == v {
                e.t0 = follow(&e.curve, e.t0, q);
            }
            if e.end == v {
                e.t1 = follow(&e.curve, e.t1, q);
            }
        }
        Ok(())
    }

    /// Nähert die Kante auf ihren Flächen neu an, von Ecke zu Ecke: stetig differenzierbare Kubik
    /// durch die auf die Flächen gerückten Kurvenpunkte, über den Knoten und Parametern der alten
    /// Kurve. Diese ist damit schon genau dargestellt, nur die kleine Verschiebung wird angenähert.
    /// (Ein Ausgleich nach Sehnenlängen schwingt aus, wo einseitiges Strecken die Kurve eng biegt.)
    fn refit_edge(&mut self, id: Id<Edge>) -> Result<(), KernelError> {
        let old = self.source.edges[id].clone();
        let faces = &self.faces[id.index()];
        let corner = |v: Id<Vertex>| self.solid.vertices[v].point;
        let (first, last) = if old.t0 <= old.t1 {
            (corner(old.start), corner(old.end))
        } else {
            (corner(old.end), corner(old.start))
        };
        let mut nodes = span_ends(&old);
        for _ in 0..REFIT_ROUNDS {
            let mut carriers: Vec<Carrier> = faces
                .iter()
                .map(|&f| Carrier::new(self.surface(f)))
                .collect();
            let Some(c) = moved_curve(&old.curve, &nodes, (first, last), |p, along| {
                let across = Some((p, along));
                settle(p, &mut carriers, &[], across, self.reach).or_else(|| {
                    // Der Startwert vom Nachbarpunkt kann auf einen falschen Fußpunkt führen.
                    carriers.iter_mut().for_each(|c| c.foot = None);
                    settle(p, &mut carriers, &[], across, self.reach)
                })
            }) else {
                return Err(misfit(&format!("edge {} leaves its faces", id.index())));
            };
            let e = Edge {
                curve: Curve::nurbs(c.map_err(|e| misfit(&e))?),
                ..old.clone()
            };
            if !self.is_off(&e, faces) {
                self.solid.edges[id] = e;
                return Ok(());
            }
            nodes = self.halved(&e, faces, &nodes);
            if nodes.len() - 1 > MAX_REFIT_SPANS {
                break;
            }
        }
        Err(misfit(&format!(
            "edge {} does not come close enough",
            id.index()
        )))
    }

    /// Halbiert die Abschnitte, in denen die Kante noch nicht dicht genug an ihren Flächen liegt;
    /// alle, wenn die Stichprobe keinen findet.
    fn halved(&self, e: &Edge, faces: &[usize], nodes: &[f64]) -> Vec<f64> {
        let hints: Vec<_> = faces.iter().map(|_| Cell::new(None)).collect();
        let fits = |t: f64| {
            let p = e.curve.point(t);
            faces.iter().zip(&hints).all(|(&f, hint)| {
                let s = self.surface(f);
                let limit = 0.5 * REFINE_FROM * edge_surface_tol(&e.curve, s, self.tol);
                s.implicit_hinted(p, hint).abs() <= limit
            })
        };
        let mut out = vec![nodes[0]];
        for w in nodes.windows(2) {
            let at = |k: usize| w[0] + (w[1] - w[0]) * k as f64 / SAMPLES_PER_SPAN as f64;
            if !(1..SAMPLES_PER_SPAN).all(|k| fits(at(k))) {
                out.push(0.5 * (w[0] + w[1]));
            }
            out.push(w[1]);
        }
        if out.len() == nodes.len() {
            return divided(nodes, 2);
        }
        out
    }
}

/// Kubik mit doppelten (an Knicken dreifachen) Knoten an den `nodes`, deren Punkte `settle` (Punkt,
/// Richtung) verschiebt; `ends` sind ihr Anfang und Ende. `None`, wenn ein Punkt keinen Platz
/// findet oder die alte Kurve an einer Stelle steht.
fn moved_curve(
    old: &Curve,
    nodes: &[f64],
    ends: (DVec3, DVec3),
    mut settle: impl FnMut(DVec3, DVec3) -> Option<DVec3>,
) -> Option<Result<NurbsCurve, NurbsError>> {
    let mut shift = |t: f64| {
        let p = old.point(t);
        Some(settle(p, old.tangent(t).try_normalize()?)? - p)
    };
    // Ableitung bei `t` in den Abschnitt der Länge und Richtung `h` hinein.
    let mut slope = |t: f64, h: f64| {
        let step = SLOPE_STEP * h;
        let (d0, d1, d2) = (shift(t)?, shift(t + step)?, shift(t + 2.0 * step)?);
        let moved = (d1 * 4.0 - d0 * 3.0 - d2) / (2.0 * step);
        Some((old.point(t) + d0, old.tangent(t + 1e-9 * h) + moved))
    };
    let n = nodes.len();
    let mut knots = vec![nodes[0]; 4];
    let mut control = Vec::with_capacity(2 * n);
    for i in 0..n {
        let t = nodes[i];
        let before = (i > 0).then(|| t - nodes[i - 1]);
        let after = (i + 1 < n).then(|| nodes[i + 1] - t);
        let left = match before {
            Some(h) => Some(slope(t, -h)?),
            None => None,
        };
        let right = match after {
            Some(h) => Some(slope(t, h)?),
            None => None,
        };
        let mut p = left.or(right)?.0;
        if i == 0 {
            p = ends.0;
        } else if i + 1 == n {
            p = ends.1;
        }
        let (mut back, mut ahead) = (left.map(|l| l.1), right.map(|r| r.1));
        let mut smooth = false;
        if let (Some(a), Some(b)) = (back, ahead) {
            smooth = a.distance(b) <= SMOOTH * a.length().max(b.length());
            if smooth {
                let mean = (a + b) * 0.5;
                (back, ahead) = (Some(mean), Some(mean));
            }
            // Wechselt die alte Kurve an ihrem Knoten Tempo oder Richtung, bleibt das so.
            knots.extend(vec![t; if smooth { 2 } else { 3 }]);
        }
        control.extend(before.zip(back).map(|(h, d)| p - d * (h / 3.0)));
        if !smooth {
            control.push(p);
        }
        control.extend(after.zip(ahead).map(|(h, d)| p + d * (h / 3.0)));
    }
    knots.extend([nodes[n - 1]; 4]);
    let weights = vec![1.0; control.len()];
    Some(NurbsCurve::new(3, knots, control, weights))
}

/// Parameter des Kurvenpunkts an der gerückten Ecke `p`, nahe `t`; `t` selbst, wenn das nicht
/// näher führt.
fn follow(c: &Curve, t: f64, p: DVec3) -> f64 {
    let found = c.project(p);
    let near = match c.period() {
        Some(period) => found + period * ((t - found) / period).round(),
        None => found,
    };
    if c.point(near).distance(p) < c.point(t).distance(p) {
        near
    } else {
        t
    }
}
