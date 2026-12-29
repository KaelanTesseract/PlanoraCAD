//! Freiformkurven und -flächen durch Punkte einer glatten Funktion.

use crate::geometry::Curve;
use crate::topology::Edge;
use planora_math::nurbs::{KnotVector, NurbsCurve, NurbsError, NurbsSurface, solve_dense};
use planora_math::{DVec2, DVec3, Frame, PI};

const DEGREE: usize = 5;
/// Erlaubter Abstand einer Fläche zur Funktion in mm: weit unter der Kantentoleranz und unter der
/// Abweichung, die schon die Flanken des Gewindes haben.
const FIT: f64 = 2e-6;
/// Dasselbe für Kurven.
const CURVE_FIT: f64 = 3e-7;
/// Mehr Abschnitte helfen nicht mehr.
const MAX_SPANS: usize = 96;

/// Stützstellen einer Richtung mit der Matrix der Basisfunktionen.
struct Axis {
    knots: KnotVector,
    at: Vec<f64>,
    matrix: Vec<f64>,
}

impl Axis {
    /// Achse mit den Knoten `breaks` (Enden eingeschlossen).
    fn new(degree: usize, breaks: &[f64]) -> Result<Axis, NurbsError> {
        let (from, to) = (breaks[0], breaks[breaks.len() - 1]);
        let mut all = vec![from; degree];
        all.extend(breaks);
        all.extend(vec![to; degree]);
        let knots = KnotVector::new(degree, all)?;
        let n = knots.basis_count();
        let at: Vec<f64> = (0..n)
            .map(|i| {
                let sum: f64 = knots.knots()[i + 1..=i + degree].iter().sum();
                (sum / degree as f64).clamp(from, to)
            })
            .collect();
        let mut matrix = vec![0.0; n * n];
        for (x, row) in at.iter().zip(matrix.chunks_exact_mut(n)) {
            let span = knots.find_span(*x);
            row[span - degree..=span].copy_from_slice(&knots.basis(span, *x));
        }
        Ok(Axis { knots, at, matrix })
    }

    fn solve(&self, values: &[DVec3]) -> Result<Vec<DVec3>, NurbsError> {
        let part = |get: fn(&DVec3) -> f64| {
            let mut b: Vec<f64> = values.iter().map(get).collect();
            solve_dense(&mut self.matrix.clone(), &mut b, values.len()).map(|()| b)
        };
        let (x, y, z) = (part(|p| p.x)?, part(|p| p.y)?, part(|p| p.z)?);
        Ok((0..values.len())
            .map(|i| DVec3::new(x[i], y[i], z[i]))
            .collect())
    }

    /// Prüfstellen zwischen den Stützstellen.
    fn between(&self) -> Vec<f64> {
        self.at.windows(2).map(|w| 0.5 * (w[0] + w[1])).collect()
    }
}

fn even([from, to]: [f64; 2], spans: usize) -> Vec<f64> {
    (0..=spans)
        .map(|i| from + (to - from) * i as f64 / spans as f64)
        .collect()
}

/// Halbiert die Abschnitte, in denen die Abweichung an einer der Stellen `at` zu groß ist.
/// Sagt, ob sich etwas geändert hat.
fn refine(breaks: &mut Vec<f64>, at: &[f64], off: &[f64], fit: f64) -> bool {
    let halves: Vec<f64> = breaks
        .windows(2)
        .filter(|w| {
            let mut own = at
                .iter()
                .zip(off)
                .filter(|(x, _)| **x >= w[0] && **x <= w[1]);
            own.any(|(_, e)| *e > fit)
        })
        .map(|w| 0.5 * (w[0] + w[1]))
        .collect();
    let more = !halves.is_empty();
    breaks.extend(halves);
    breaks.sort_by(f64::total_cmp);
    more
}

/// Kurve über `[0, 1]`, die an den Enden genau durch `ends` läuft.
pub(super) fn curve(
    f: impl Fn(f64) -> Option<DVec3>,
    ends: [DVec3; 2],
) -> Result<Option<NurbsCurve>, NurbsError> {
    let (Some(from), Some(to)) = (f(0.0), f(1.0)) else {
        return Ok(None);
    };
    let fit = CURVE_FIT + from.distance(ends[0]).max(to.distance(ends[1]));
    let mut breaks = even([0.0, 1.0], 2);
    while breaks.len() <= MAX_SPANS {
        let axis = Axis::new(DEGREE, &breaks)?;
        let Some(values) = axis.at.iter().map(|x| f(*x)).collect::<Option<Vec<_>>>() else {
            return Ok(None);
        };
        let mut control = axis.solve(&values)?;
        let last = control.len() - 1;
        control[0] = ends[0];
        control[last] = ends[1];
        let weights = vec![1.0; control.len()];
        let made = NurbsCurve::new(DEGREE, axis.knots.knots().to_vec(), control, weights)?;
        let at = axis.between();
        let off: Vec<f64> = at
            .iter()
            .map(|x| f(*x).map_or(f64::INFINITY, |p| p.distance(made.point(*x))))
            .collect();
        if !refine(&mut breaks, &at, &off, fit) {
            return Ok(Some(made));
        }
    }
    Ok(None)
}

/// Fläche über `u × v`. `straight`: In `v` sind die Schnitte Geraden.
pub(super) fn surface(
    f: impl Fn(f64, f64) -> Option<DVec3>,
    u: [f64; 2],
    v: [f64; 2],
    straight: bool,
) -> Result<Option<NurbsSurface>, NurbsError> {
    let (mut long, mut wide) = (even(u, 4), even(v, 1));
    while long.len().max(wide.len()) <= MAX_SPANS {
        let along = Axis::new(DEGREE, &long)?;
        let across = Axis::new(if straight { 1 } else { DEGREE }, &wide)?;
        let mut rows = Vec::with_capacity(along.at.len());
        for x in &along.at {
            let row: Option<Vec<DVec3>> = across.at.iter().map(|y| f(*x, *y)).collect();
            let Some(row) = row else { return Ok(None) };
            rows.push(across.solve(&row)?);
        }
        let (nu, nv) = (rows.len(), across.at.len());
        let mut control = vec![DVec3::ZERO; nu * nv];
        for j in 0..nv {
            let column: Vec<DVec3> = rows.iter().map(|r| r[j]).collect();
            for (i, p) in along.solve(&column)?.into_iter().enumerate() {
                control[i * nv + j] = p;
            }
        }
        let weights = vec![1.0; control.len()];
        let made = NurbsSurface::new(
            DEGREE,
            across.knots.degree(),
            along.knots.knots().to_vec(),
            across.knots.knots().to_vec(),
            nu,
            nv,
            control,
            weights,
        )?;
        let off = |x: f64, y: f64| f(x, y).map_or(f64::INFINITY, |p| p.distance(made.point(x, y)));
        let worst = |errors: &mut dyn Iterator<Item = f64>| errors.fold(0.0, f64::max);
        let (us, vs) = (along.between(), across.between());
        let along_off: Vec<f64> = us
            .iter()
            .map(|x| worst(&mut across.at.iter().map(|y| off(*x, *y))))
            .collect();
        let across_off: Vec<f64> = vs
            .iter()
            .map(|y| worst(&mut along.at.iter().map(|x| off(*x, *y))))
            .collect();
        let more = [
            refine(&mut long, &us, &along_off, FIT),
            refine(&mut wide, &vs, &across_off, FIT),
        ];
        if more == [false; 2] {
            return Ok(Some(made));
        }
    }
    Ok(None)
}

/// Ist das eine Kurve, wie sie beim Anlegen eines Gewindes als Umriss einer Flanke entsteht?
/// Schnittkurven haben einen anderen Grad.
pub(super) fn is_outline(e: &Edge) -> bool {
    let whole = (e.t0.min(e.t1), e.t0.max(e.t1)) == (0.0, 1.0);
    matches!(&e.curve, Curve::Nurbs(c) if whole
        && c.degree() == DEGREE
        && c.domain() == (0.0, 1.0)
        && c.weights().iter().all(|w| *w == 1.0))
}

/// Umriss einer Flanke (siehe [`is_outline`]), am Grund um `past` (Anteil ihrer Breite) verlängert. Das vorhandene Stück
/// bleibt genau, dahinter folgt die Kurve `place` (0 Spitze, 1 Grund). Der Parameter zählt den
/// Anteil weiter, bei `!from_crest` rückwärts unter 0.
pub(super) fn profile(
    curve: &NurbsCurve,
    from_crest: bool,
    past: f64,
    place: impl Fn(f64) -> DVec3,
) -> Result<Option<NurbsCurve>, NurbsError> {
    if past <= 0.0 {
        return Ok(Some(curve.clone()));
    }
    let foot = curve.point(if from_crest { 1.0 } else { 0.0 });
    let Some(more) = self::curve(|x| Some(place(1.0 + past * x)), [foot, place(1.0 + past)])?
    else {
        return Ok(None);
    };
    let mut knots = curve.knots().knots().to_vec();
    let mut control = curve.control_points().to_vec();
    let mut weights = curve.weights().to_vec();
    if from_crest {
        knots.pop();
        knots.extend(
            more.knots().knots()[DEGREE + 1..]
                .iter()
                .map(|k| 1.0 + past * k),
        );
        control.extend(&more.control_points()[1..]);
    } else {
        let mut front: Vec<f64> = more.knots().knots()[DEGREE + 1..]
            .iter()
            .rev()
            .map(|k| -past * k)
            .collect();
        front.extend(&knots[1..]);
        knots = front;
        let mut points: Vec<DVec3> = more.control_points()[1..].iter().rev().copied().collect();
        points.append(&mut control);
        control = points;
    }
    weights.resize(control.len(), 1.0);
    NurbsCurve::new(DEGREE, knots, control, weights).map(Some)
}

/// Schraubt `curve` um die Achse: `way(v)` ist Drehung und Hub zum Parameter `v`.
pub(super) fn screw(
    curve: &NurbsCurve,
    v: [f64; 2],
    axis: &Frame,
    way: impl Fn(f64) -> (f64, f64),
) -> Result<NurbsSurface, NurbsError> {
    let turn = (way(v[1]).0 - way(v[0]).0).abs();
    let spans = (turn / (PI / 20.0)).ceil().clamp(1.0, MAX_SPANS as f64) as usize;
    let along = Axis::new(DEGREE, &even(v, spans))?;
    let steps: Vec<DVec3> = along
        .at
        .iter()
        .map(|v| {
            let (turn, up) = way(*v);
            DVec2::from_angle(turn).extend(up)
        })
        .collect();
    let steps = along.solve(&steps)?;
    let mut control = Vec::with_capacity(curve.control_points().len() * steps.len());
    for p in curve.control_points() {
        let q = axis.to_local(*p);
        for s in &steps {
            let r = s.truncate().rotate(q.truncate());
            control.push(axis.point(r.x, r.y, q.z + s.z));
        }
    }
    let weights = vec![1.0; control.len()];
    NurbsSurface::new(
        curve.degree(),
        DEGREE,
        curve.knots().knots().to_vec(),
        along.knots.knots().to_vec(),
        curve.control_points().len(),
        steps.len(),
        control,
        weights,
    )
}
