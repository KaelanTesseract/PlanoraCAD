//! Genaue Abstände eines Punkts zu Dreieck, Kurve und (beschnittener) Fläche.

use crate::Closest;
use crate::coarse::bounds;
use planora_kernel::boolean::{Containment, FaceGeom, face_geom, face_polys, point_in_face_at};
use planora_kernel::{Curve, Edge, Face, Id, Solid, Surface};
use planora_math::{DVec2, DVec3, PI, Tolerance};

/// Abtastung je Kurvenstück für die Suche nach örtlichen Minima (Ellipse, Freiform): nach Größe,
/// siehe [`curve_samples`]; mindestens so viele Abschnitte …
const CURVE_SAMPLES_MIN: usize = 64;
/// … und höchstens so viele.
const CURVE_SAMPLES_MAX: usize = 4096;
/// Feinster Bogenabstand zweier Abtastpunkte in mm (wie die gröbste Sehne des Grobnetzes).
const CURVE_SAMPLE_CHORD: f64 = 0.01;

fn closest_to(p: DVec3, q: DVec3) -> Closest {
    Closest {
        distance: p.distance(q),
        a: p,
        b: q,
    }
}

/// Nächster Punkt des Dreiecks (Ericson, Real-Time Collision Detection, 5.1.5).
pub(crate) fn point_to_triangle(p: DVec3, tri: [DVec3; 3]) -> Closest {
    let [a, b, c] = tri;
    let ab = b - a;
    let ac = c - a;
    let ap = p - a;
    let d1 = ab.dot(ap);
    let d2 = ac.dot(ap);
    if d1 <= 0.0 && d2 <= 0.0 {
        return closest_to(p, a);
    }
    let bp = p - b;
    let d3 = ab.dot(bp);
    let d4 = ac.dot(bp);
    if d3 >= 0.0 && d4 <= d3 {
        return closest_to(p, b);
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        return closest_to(p, a + ab * (d1 / (d1 - d3)));
    }
    let cp = p - c;
    let d5 = ab.dot(cp);
    let d6 = ac.dot(cp);
    if d6 >= 0.0 && d5 <= d6 {
        return closest_to(p, c);
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        return closest_to(p, a + ac * (d2 / (d2 - d6)));
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        let w = (d4 - d3) / ((d4 - d3) + (d5 - d6));
        return closest_to(p, b + (c - b) * w);
    }
    let denom = 1.0 / (va + vb + vc);
    closest_to(p, a + ab * (vb * denom) + ac * (vc * denom))
}

/// Nächster Punkt der Kurve auf `[t0, t1]` (Endpunkte immer mitgeprüft).
pub(crate) fn point_to_curve(curve: &Curve, t0: f64, t1: f64, p: DVec3) -> Closest {
    let (t0, t1) = if t0 <= t1 { (t0, t1) } else { (t1, t0) };
    let mut best = closest_to(p, curve.point(t0));
    let mut take = |t: f64| {
        let c = closest_to(p, curve.point(t));
        if c.distance < best.distance {
            best = c;
        }
    };
    take(t1);
    match curve {
        Curve::Line { .. } => take(curve.project(p).clamp(t0, t1)),
        Curve::Circle { .. } => {
            // Lotparameter in (-pi, pi]; auf das Stück [t0, t0 + 2 pi) verschieben (Naht beachten).
            let t = t0 + (curve.project(p) - t0).rem_euclid(std::f64::consts::TAU);
            if t <= t1 {
                take(t);
            }
        }
        Curve::Ellipse { .. } | Curve::Nurbs(_) => {
            for t in local_minima(curve, t0, t1, p) {
                take(t);
            }
            // Das Lot von `Curve::project` zusätzlich, falls es im Stück liegt.
            let t = curve.project(p);
            if t >= t0 && t <= t1 {
                take(t);
            }
        }
    }
    best
}

/// Zahl der Abschnitte für [`local_minima`]: `ceil(Bogenlänge / (0,01 · Abstand Punkt–Kurve +
/// Sehne))`, begrenzt auf `[CURVE_SAMPLES_MIN, CURVE_SAMPLES_MAX]`. Nahe an der Kurve wird
/// fein abgetastet (dort liegen eng benachbarte Minima), weit weg grob. Der Abstand kommt aus den
/// Vorabpunkten (kleinster Abstand minus längster Abschnitt, also eher zu klein), nicht aus ihrer
/// Hülle: Ein Punkt in einem Loch liegt in der Hülle des Lochrands, aber nicht nah an ihm.
fn curve_samples(curve: &Curve, t0: f64, t1: f64, p: DVec3) -> usize {
    const N: usize = 64;
    let pts: Vec<DVec3> = (0..=N)
        .map(|k| curve.point(t0 + (t1 - t0) * k as f64 / N as f64))
        .collect();
    let chords = pts.windows(2).map(|w| w[0].distance(w[1]));
    let length: f64 = chords.clone().sum();
    let longest = chords.fold(0.0, f64::max);
    let nearest = pts
        .iter()
        .map(|q| q.distance(p))
        .fold(f64::INFINITY, f64::min);
    let away = (nearest - longest).max(0.0);
    let n = (length / (0.01 * away + CURVE_SAMPLE_CHORD)).ceil();
    if n.is_finite() {
        (n as usize).clamp(CURVE_SAMPLES_MIN, CURVE_SAMPLES_MAX)
    } else {
        CURVE_SAMPLES_MAX
    }
}

/// Parameter der örtlichen Minima des Abstands zu `p` auf `[t0, t1]`: Abtastung, dann Halbieren
/// auf der Nullstelle von `(C(t) - p) . C'(t)` in jeder Klammer um ein Abtastminimum. Ein
/// Abtastminimum an einem Ende des Stücks klammert nur nach innen (das Minimum kann zwischen dem
/// Endpunkt und dem ersten Abtastpunkt liegen, etwa an der Naht einer vollen Ellipse).
fn local_minima(curve: &Curve, t0: f64, t1: f64, p: DVec3) -> Vec<f64> {
    if t1 - t0 <= 0.0 {
        return Vec::new();
    }
    let n = curve_samples(curve, t0, t1, p);
    let ts: Vec<f64> = (0..=n)
        .map(|i| t0 + (t1 - t0) * i as f64 / n as f64)
        .collect();
    let d: Vec<f64> = ts
        .iter()
        .map(|&t| curve.point(t).distance_squared(p))
        .collect();
    let slope = |t: f64| (curve.point(t) - p).dot(curve.tangent(t));
    let mut out = Vec::new();
    for i in 0..=n {
        if (i > 0 && d[i] > d[i - 1]) || (i < n && d[i] > d[i + 1]) {
            continue;
        }
        let (mut lo, mut hi) = (ts[i.saturating_sub(1)], ts[(i + 1).min(n)]);
        if slope(lo) > 0.0 || slope(hi) < 0.0 {
            out.push(ts[i]);
            continue;
        }
        for _ in 0..100 {
            let mid = 0.5 * (lo + hi);
            if slope(mid) < 0.0 {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        out.push(0.5 * (lo + hi));
    }
    out
}

/// Fußpunkt des Lots von `p` auf die unbeschnittene Fläche.
pub(crate) fn surface_foot(surface: &Surface, p: DVec3) -> DVec3 {
    surface_foot_near(surface, p, None).0
}

/// Wie [`surface_foot`]; bei Freiformflächen vom Startwert `hint` aus (örtlicher Fußpunkt, für
/// fortlaufende Lote), dazu die Parameter des Fußpunkts als nächster Startwert.
pub(crate) fn surface_foot_near(
    surface: &Surface,
    p: DVec3,
    hint: Option<(f64, f64)>,
) -> (DVec3, Option<(f64, f64)>) {
    match surface {
        Surface::Cone { .. } => {
            // Doppelkegel: nächster der stationären Punkte (beide Mantellinien und die Spitze).
            let q = stationary_points(surface, p)
                .into_iter()
                .map(|(u, v)| surface.point(u, v))
                .min_by(|a, b| a.distance_squared(p).total_cmp(&b.distance_squared(p)));
            (q.unwrap_or_else(|| surface.point(0.0, 0.0)), None)
        }
        Surface::Nurbs(d) => match d.closest(p, hint) {
            Some((u, v, _)) => (surface.point(u, v), Some((u, v))),
            None => {
                let (u, v) = surface.project(p);
                (surface.point(u, v), None)
            }
        },
        _ => {
            let (u, v) = surface.project(p);
            (surface.point(u, v), None)
        }
    }
}

/// `u` in (−π, π] (wie [`Surface::project`]).
fn wrap_angle(u: f64) -> f64 {
    u.sin().atan2(u.cos())
}

/// Parameter aller stationären Punkte des Abstands zu `p` auf der unbeschnittenen analytischen
/// Fläche (ohne Ebene und Kugel, deren einziges örtliches Minimum der Fußpunkt ist; ohne
/// Freiform). Im Achsschnitt durch `p` (Halbebene `u_p`, Gegenseite `u_p + π`):
/// - Zylinder: nahe und ferne Mantellinie (2);
/// - Kegel: Lot auf beide Mantellinien (jede über die Spitze hinaus, also beide Kegelhälften)
///   und die Spitze selbst (3);
/// - Torus: nächster und fernster Punkt beider Schlauchkreise (Mitte bei `±R`, bis zu 4); beim
///   Spindeltorus ist der zweite Kreis die über die Achse reichende Innenseite;
/// - elliptischer Zylinder und Kegel: [`Surface::elliptic_stationary_points`].
///
/// Auf der Achse (`p` ohne Abstand zu ihr) bilden die Minima einen ganzen Kreis; dann gilt der
/// Vertreter bei `u = 0`, und der Rand der beschnittenen Fläche fängt den Rest.
fn stationary_points(surface: &Surface, p: DVec3) -> Vec<(f64, f64)> {
    let l = surface.frame().to_local(p);
    let up = l.y.atan2(l.x);
    let back = wrap_angle(up + PI);
    let s = l.x.hypot(l.y);
    match surface {
        Surface::Cylinder { .. } => vec![(up, l.z), (back, l.z)],
        Surface::Cone { radius, slope, .. } => {
            let k = 1.0 + slope * slope;
            // Mantellinie in `u_p`: (r0 + m v, v); in `u_p + π` gespiegelt: (−r0 − m v, v).
            let mut out = vec![
                (up, ((s - radius) * slope + l.z) / k),
                (back, (l.z - (s + radius) * slope) / k),
            ];
            if *slope != 0.0 {
                out.push((up, -radius / slope));
            }
            out
        }
        Surface::Torus { major, minor, .. } => {
            let mut out = Vec::with_capacity(4);
            for c in [*major, -major] {
                let w = DVec2::new(s - c, l.z);
                if w.length() == 0.0 {
                    continue;
                }
                let w = w / w.length();
                // Schlauchkreis um (c, 0): bei c = R in `u_p` (rho = s), bei c = −R in
                // `u_p + π` (rho = −s); `v` aus rho − R und z.
                let (u, sign) = if c == *major { (up, 1.0) } else { (back, -1.0) };
                for t in [1.0, -1.0] {
                    let rho = sign * (c + minor * t * w.x);
                    let z = minor * t * w.y;
                    out.push((u, z.atan2(rho - major)));
                }
            }
            out
        }
        Surface::EllipticCylinder { .. } | Surface::EllipticCone { .. } => {
            surface.elliptic_stationary_points(p)
        }
        Surface::Plane { .. } | Surface::Sphere { .. } | Surface::Nurbs(_) => Vec::new(),
    }
}

/// Einmal je Fläche vorbereitete Angaben für [`point_to_face_in`] (bei vielen Lotrechnungen auf
/// dieselbe Fläche): Geometrie, Randpolygone im Parameterraum, Randkanten (Nahtkanten einmal)
/// mit sicheren Hüllboxen.
pub(crate) struct FaceCtx {
    geom: FaceGeom,
    /// Dieselbe Geometrie ohne Randschleifen: `point_in_face_at` prüft damit nur noch den
    /// Umlauf um die Randpolygone (die Randnähe ist dann schon über die Hüllboxen ausgeschlossen).
    bare: FaceGeom,
    polys: Vec<Vec<DVec2>>,
    /// Hüllrechteck jedes Randpolygons im Parameterraum; `None` bei geschlossener Richtung
    /// (dann zählt der Umlauf auch verschobene Polygone, alle bleiben im Spiel).
    poly_boxes: Option<Vec<(DVec2, DVec2)>>,
    edges: Vec<Id<Edge>>,
    boxes: Vec<(DVec3, DVec3)>,
    /// Sichere Hüllbox je Randschleife (Reihenfolge wie `geom.loops`).
    loop_boxes: Vec<(DVec3, DVec3)>,
}

/// Sichere Hüllbox eines Kurvenstücks (Abtastung plus Pfeilhöhe der Abschnitte).
fn sampled_curve_box(curve: &Curve, t0: f64, t1: f64) -> (DVec3, DVec3) {
    const N: usize = 64;
    let samples = (0..=N).map(|k| curve.point(t0 + (t1 - t0) * k as f64 / N as f64));
    // Bei NURBS enthält das Kontrollpolygon die Kurve.
    let hull: &[DVec3] = match curve {
        Curve::Nurbs(c) => c.control_points(),
        _ => &[],
    };
    let (lo, hi) = bounds(samples.chain(hull.iter().copied()));
    let half = 0.5 * (t1 - t0).abs() / N as f64;
    let pad = match curve {
        Curve::Line { .. } | Curve::Nurbs(_) => 0.0,
        Curve::Circle { radius, .. } => radius * (1.0 - half.min(PI).cos()),
        Curve::Ellipse { major, minor, .. } => 2.0 * major.max(*minor) * (1.0 - half.min(PI).cos()),
    };
    (lo - DVec3::splat(pad), hi + DVec3::splat(pad))
}

impl FaceCtx {
    pub(crate) fn new(solid: &Solid, face: Id<Face>) -> Self {
        let geom = face_geom(solid, face);
        let polys = face_polys(&geom);
        let open = geom.surface.u_period().is_none() && geom.surface.v_period().is_none();
        let poly_boxes = open.then(|| {
            polys
                .iter()
                .map(|p| {
                    p.iter().fold(
                        (DVec2::splat(f64::INFINITY), DVec2::splat(f64::NEG_INFINITY)),
                        |(lo, hi), q| (lo.min(*q), hi.max(*q)),
                    )
                })
                .collect()
        });
        let mut bare = geom.clone();
        bare.loops.clear();
        let f = &solid.faces[face];
        let mut edges: Vec<Id<Edge>> = Vec::new();
        for l in std::iter::once(&f.outer).chain(f.inner.iter()) {
            for he in &l.half_edges {
                if !edges.contains(&he.edge) {
                    edges.push(he.edge);
                }
            }
        }
        let boxes: Vec<(DVec3, DVec3)> = edges
            .iter()
            .map(|&id| {
                let e = &solid.edges[id];
                sampled_curve_box(&e.curve, e.t0, e.t1)
            })
            .collect();
        // Wie `geom.loops` ohne Eckenschleifen (gleiche Reihenfolge).
        let loop_boxes = std::iter::once(&f.outer)
            .chain(f.inner.iter().filter(|l| !solid.is_vertex_loop(l)))
            .map(|l| {
                bounds(l.half_edges.iter().flat_map(|he| {
                    let i = edges.iter().position(|&e| e == he.edge).unwrap_or(0);
                    [boxes[i].0, boxes[i].1]
                }))
            })
            .collect();
        Self {
            geom,
            bare,
            polys,
            poly_boxes,
            edges,
            boxes,
            loop_boxes,
        }
    }

    pub(crate) fn surface(&self) -> &Surface {
        &self.geom.surface
    }

    /// Randschleifen, denen `p` höchstens `d` nahe kommen kann (nach ihrer sicheren Hüllbox).
    fn near_loops(&self, p: DVec3, d: f64) -> Vec<usize> {
        (0..self.loop_boxes.len())
            .filter(|&i| {
                let (lo, hi) = self.loop_boxes[i];
                (lo - p).max(p - hi).max_element() <= d
            })
            .collect()
    }

    /// Liegt der Flächenpunkt `q` (Parameter `uv`) in der beschnittenen Fläche (Rand zählt mit)?
    fn contains(&self, q: DVec3, uv: (f64, f64)) -> bool {
        let tol = Tolerance::default();
        // Weit weg von allen Randkanten entscheidet allein der Umlauf (spart die teure Randsuche);
        // sonst prüft die Randsuche nur die Schleifen, deren Hüllbox nah genug ist (bei vielen
        // Bohrungen eine statt aller).
        let near = self.near_loops(q, tol.linear);
        let near_geom: FaceGeom;
        let geom = if near.is_empty() {
            &self.bare
        } else if near.len() == self.geom.loops.len() {
            &self.geom
        } else {
            let mut g = self.bare.clone();
            g.loops = near.iter().map(|&i| self.geom.loops[i].clone()).collect();
            near_geom = g;
            &near_geom
        };
        // Ein geschlossenes Polygon, dessen Hüllrechteck den Punkt nicht enthält, trägt zum Umlauf
        // nichts bei: nur die übrigen mitgeben (bei vielen Bohrungen meist Außenrand plus eine).
        let x = DVec2::new(uv.0, uv.1);
        let subset: Vec<Vec<DVec2>>;
        let polys = match &self.poly_boxes {
            Some(boxes) => {
                subset = self
                    .polys
                    .iter()
                    .zip(boxes)
                    .filter(|(_, (lo, hi))| x.cmpge(*lo).all() && x.cmple(*hi).all())
                    .map(|(p, _)| p.clone())
                    .collect();
                &subset[..]
            }
            None => &self.polys[..],
        };
        match point_in_face_at(geom, polys, q, uv, &tol) {
            Containment::Inside => true,
            Containment::Outside => false,
            // Innerhalb der Kerntoleranz am Rand: die Seite entscheidet der Umlauf allein, damit
            // ein Fuß knapp außerhalb (etwa bei 1e-7 mm Spalt) nicht als Treffer gilt; dann misst
            // der Rand genau.
            Containment::Boundary => {
                point_in_face_at(&self.bare, polys, q, uv, &tol) != Containment::Outside
            }
        }
    }
}

/// Nächster Punkt der beschnittenen Fläche: das Lot, wenn sein Fußpunkt auf der Fläche liegt,
/// sonst das Minimum über alle Randkanten und alle übrigen stationären Punkte im Beschnitt.
pub(crate) fn point_to_face(solid: &Solid, face: Id<Face>, p: DVec3) -> Closest {
    point_to_face_in(solid, &FaceCtx::new(solid, face), p, None).0
}

/// Wie [`point_to_face`], mit vorbereiteten Angaben der Fläche und Startwert für Freiformflächen
/// (siehe [`surface_foot_near`]); liefert den nächsten Startwert mit.
///
/// Das Minimum über die beschnittene Fläche liegt am Rand oder in einem örtlichen Minimum der
/// ganzen Fläche. Der globale Fußpunkt entscheidet allein, wenn er im Beschnitt liegt; sonst
/// zählen der Rand und jeder weitere stationäre Punkt im Beschnitt (siehe [`stationary_points`]).
pub(crate) fn point_to_face_in(
    solid: &Solid,
    ctx: &FaceCtx,
    p: DVec3,
    hint: Option<(f64, f64)>,
) -> (Closest, Option<(f64, f64)>) {
    let (foot, next) = surface_foot_near(&ctx.geom.surface, p, hint);
    let uv = next.unwrap_or_else(|| ctx.geom.surface.project(foot));
    if ctx.contains(foot, uv) {
        return (closest_to(p, foot), next);
    }
    // Randkanten nach dem Abstand ihrer sicheren Hüllbox: Eine Kante, deren Box nicht näher ist
    // als der beste Randpunkt, kann nichts beitragen (bei vielen Bohrungen fast alle).
    let mut order: Vec<(f64, usize)> = ctx
        .boxes
        .iter()
        .enumerate()
        .map(|(i, (lo, hi))| ((*lo - p).max(p - *hi).max(DVec3::ZERO).length(), i))
        .collect();
    order.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut best: Option<Closest> = None;
    for (d, i) in order {
        if best.is_some_and(|b| d >= b.distance) {
            break;
        }
        let e = &solid.edges[ctx.edges[i]];
        let c = point_to_curve(&e.curve, e.t0, e.t1, p);
        if best.is_none_or(|b| c.distance < b.distance) {
            best = Some(c);
        }
    }
    let mut best = best.unwrap_or_else(|| closest_to(p, foot));
    let surface = &ctx.geom.surface;
    let mut inner: Vec<(DVec3, (f64, f64))> = stationary_points(surface, p)
        .into_iter()
        .map(|(u, v)| (surface.point(u, v), (wrap_angle(u), v)))
        .collect();
    inner.sort_by(|a, b| a.0.distance_squared(p).total_cmp(&b.0.distance_squared(p)));
    for (q, quv) in inner {
        if p.distance(q) >= best.distance {
            break;
        }
        if ctx.contains(q, quv) {
            best = closest_to(p, q);
            break;
        }
    }
    (best, next)
}
