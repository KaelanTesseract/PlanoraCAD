//! Haltepunkte auf Schnittkurven: Treffer der Randkanten mit einer Trägerfläche, Zerlegen der
//! Kurve an diesen Punkten und Lage der Stücke zu einer Fläche. Gemeinsam genutzt vom Beschnitt
//! der Booleschen Operationen (`imprint.rs`) und vom Ebenenschnitt (`section.rs`).

use super::compare::shortcuts;
use super::roots::{CurveSurface, curve_surface_roots};
use super::seg::{SOUND_BOX_SLACK, Seg};
use super::split::pole_point;
use super::uv::{Containment, FaceAccel, FaceGeom, loop_points, point_in_face, point_in_face_with};
use crate::geometry::{Curve, Surface};
use crate::validate::edge_surface_tol;
use planora_math::{DVec3, Tolerance};

/// Zuschlag zum Hüllquader als Anteil seiner Diagonale (deckt die Sehnenabweichung der
/// 5°-Abtastung von Bögen ab: höchstens etwa 0,1 % des Radius).
const BBOX_MARGIN_FRACTION: f64 = 0.01;
/// Kleinster Parameterabstand zweier Haltepunkte, der noch ein eigenes Kurvenstück ergibt.
const MIN_PARAM_SPAN: f64 = 1e-9;

/// Anfang des Parameterbereichs einer geschlossenen Kurve (Kreis, Ellipse: 0).
fn period_start(c: &Curve) -> f64 {
    c.domain().map_or(0.0, |(a, _)| a)
}

/// Parameter von `p` auf der Kurve, falls `p` (innerhalb der Toleranz) auf ihr liegt.
/// Bei geschlossenen Kurven in `[Anfang, Anfang + Periode)` gefaltet.
///
/// Knickt eine geschlossene Kurve an ihrem Anfang (Äste aus `quadric_pair` beginnen und enden an
/// der Berührecke, Befund 4a) und liegt der Punkt innerhalb der Toleranz dort, gilt genau der
/// Anfang. Die Fußpunktsuche träfe sonst eine Stelle knapp hinter dem Anfang oder knapp vor dem
/// Ende; das Stück liefe dann über den Knick hinaus, und seine Endtangente käme von der anderen
/// Seite des Knicks. (Den Punkt selbst bestimmt `roots::touch_centre` genau; dies ist die zweite
/// Sicherung gegen die Rundung der Fußpunktsuche.) Glatte Kurven bleiben unberührt.
fn param_on_curve(c: &Curve, p: DVec3, tol: &Tolerance) -> Option<f64> {
    let t = c.project(p);
    let t = match c.period() {
        Some(period) => {
            let a = period_start(c);
            if c.point(a).distance(p) <= tol.linear && kinked_at_start(c, a, period, tol) {
                return Some(a);
            }
            a + (t - a).rem_euclid(period)
        }
        None => t,
    };
    (c.point(t).distance(p) <= tol.linear * 10.0).then_some(t)
}

/// Knickt die geschlossene Kurve an ihrem Anfang `a` (Tangenten am Anfang und am Ende um mehr als
/// die Winkeltoleranz verschieden)?
fn kinked_at_start(c: &Curve, a: f64, period: f64, tol: &Tolerance) -> bool {
    let end = c.domain().map_or(a + period, |(_, b)| b);
    let (t0, t1) = (c.tangent(a), c.tangent(end));
    match (t0.try_normalize(), t1.try_normalize()) {
        (Some(u), Some(v)) => u.angle_between(v) > tol.angular,
        _ => true,
    }
}

/// Punkte, an denen die Randkante `e` die Trägerfläche `other` trifft: Nullstellen, Kantenenden
/// innerhalb der Toleranz auf der Fläche und bei ganz aufliegenden (nicht geschlossenen) Kanten
/// ihre Enden.
///
/// Jeder Treffer liegt höchstens `edge_surface_tol` neben der Fläche. Kommt kein Flicken einer
/// Freiformfläche dem Quader der Kante so nahe, gibt es keinen, und die teure Suche entfällt.
pub(super) fn edge_hits(e: &Seg, other: &Surface, tol: &Tolerance) -> Vec<DVec3> {
    let mut out = Vec::new();
    if let Surface::Nurbs(d) = other
        && shortcuts()
        && !d.may_meet_box(
            e.sound_box(),
            edge_surface_tol(&e.curve, other, tol) + SOUND_BOX_SLACK,
        )
    {
        return out;
    }
    match curve_surface_roots(&e.curve, e.t0, e.t1, other, tol) {
        CurveSurface::Roots(rs) => {
            for r in rs {
                out.push(e.curve.point(r.t));
            }
            // Ein Kantenende knapp innerhalb der Toleranz kann der Nullstellensuche
            // entgehen, wenn die Kante gleich dahinter die Fläche verlässt.
            for p in [e.start(), e.end()] {
                if other.implicit(p).abs() <= edge_surface_tol(&e.curve, other, tol) {
                    out.push(p);
                }
            }
        }
        // Der Anfangspunkt einer geschlossenen Kante ist kein Teilungspunkt.
        CurveSurface::Lies if e.start().distance(e.end()) <= tol.linear => {}
        CurveSurface::Lies => {
            out.push(e.start());
            out.push(e.end());
        }
    }
    out
}

/// Haltepunkte der Schnittkurve `c`: die Kantentreffer `hits` (auch Nahtkanten: so wird die
/// Kurve an der Naht geteilt), dazu Pole und Kegelspitzen der Trägerflächen `surfaces`, durch die
/// die Kurve läuft. Punkte, die nicht auf der Kurve liegen, entfallen; nahe Punkte zählen einmal.
pub(super) fn breakpoints(
    c: &Curve,
    hits: &[DVec3],
    surfaces: &[&Surface],
    tol: &Tolerance,
) -> Vec<f64> {
    breakpoints_counted(c, hits, surfaces, tol).0
}

/// Wie [`breakpoints`]; dazu die Zahl der vorderen Einträge, die echte Haltepunkte sind
/// (Kantentreffer, Pole, Kegelspitzen). Dahinter stehen nur noch die Enden offener
/// Freiformkurven; die Endenprüfung nach dem Einprägen zählt sie nur als Haltepunkt, wenn sie auf
/// dem Rand einer der beiden Flächen liegen (`imprint::pair_sections`).
pub(super) fn breakpoints_counted(
    c: &Curve,
    hits: &[DVec3],
    surfaces: &[&Surface],
    tol: &Tolerance,
) -> (Vec<f64>, usize) {
    let mut ts: Vec<f64> = Vec::new();
    let mut pts: Vec<DVec3> = Vec::new();
    let mut add = |p: DVec3| {
        if let Some(t) = param_on_curve(c, p, tol) {
            let q = c.point(t);
            if !pts.iter().any(|x| x.distance(q) <= tol.linear) {
                pts.push(q);
                ts.push(t);
            }
        }
    };
    for p in hits {
        add(*p);
    }
    for s in surfaces {
        for pv in s.pole_vs() {
            add(pole_point(s, pv));
        }
    }
    let stops = ts.len();
    // Offene Freiformkurven (Äste des numerischen Schnittrechners) enden auf dem Rand einer
    // Fläche oder dort, wo der nächste Teil desselben Asts beginnt: Ihre Enden sind Haltepunkte,
    // sonst gingen die Stücke zwischen dem letzten Haltepunkt und dem Kurvenende verloren.
    if let (Curve::Nurbs(_), None, Some((a, b))) = (c, c.period(), c.domain()) {
        for t in [a, b] {
            let q = c.point(t);
            if !pts.iter().any(|x| x.distance(q) <= tol.linear) {
                pts.push(q);
                ts.push(t);
            }
        }
    }
    (ts, stops)
}

/// Zerlegt die Kurve an den Haltepunkten `ts` in Stücke (geschlossene Kurven ringsum, ohne
/// Haltepunkt als ganze Kurve; offene Kurven nur zwischen zwei Haltepunkten). Stücke kürzer als
/// die Toleranz entfallen.
pub(super) fn split_at(c: &Curve, mut ts: Vec<f64>, tol: &Tolerance) -> Vec<Seg> {
    ts.sort_by(|x, y| x.total_cmp(y));
    let mut intervals: Vec<(f64, f64)> = Vec::new();
    if let Some(period) = c.period() {
        if ts.is_empty() {
            let a = period_start(c);
            intervals.push((a, a + period));
        } else {
            for w in ts.windows(2) {
                intervals.push((w[0], w[1]));
            }
            intervals.push((ts[ts.len() - 1], ts[0] + period));
        }
    } else {
        for w in ts.windows(2) {
            intervals.push((w[0], w[1]));
        }
    }
    intervals
        .into_iter()
        .filter(|(a, b)| (b - a).abs() > MIN_PARAM_SPAN)
        .map(|(a, b)| Seg::new(c.clone(), a, b))
        .filter(|seg| seg.length() > tol.linear)
        .collect()
}

/// Lage eines Stücks zur Fläche `geom` mit den Nahtstücken `seams`. Liegt die Mitte zufällig auf
/// dem Rand (etwa auf der Naht), werden weitere Punkte des Stücks befragt. Liegt das ganze Stück
/// auf einer Naht (und nicht zugleich auf einem echten Randstück), gilt es als innen: die Naht ist
/// Inneres der Fläche. Mit `accel` (Hilfen derselben Fläche) wird [`point_in_face_with`]
/// benutzt, mit demselben Ergebnis.
pub(super) fn classify_seg(
    geom: &FaceGeom,
    seams: &[Seg],
    accel: Option<&FaceAccel>,
    seg: &Seg,
    tol: &Tolerance,
) -> Containment {
    for f in [0.5, 0.381_966, 0.618_034, 0.25, 0.75] {
        let p = seg.at(f);
        let c = match accel {
            Some(a) => point_in_face_with(geom, a, p, tol),
            None => point_in_face(geom, p, tol),
        };
        if c != Containment::Boundary {
            return c;
        }
    }
    let mid = seg.at(0.5);
    // Nahterkennung mit 4·tol wie in `split_face` (Nahtstücke werden dort so gepaart); der Test
    // gegen echte Randstücke nutzt tol wie `point_in_face`, damit beide Urteile zusammenpassen.
    let is_seam = |s: &Seg| {
        seams
            .iter()
            .any(|m| m.closest(s.at(0.5)).1 <= tol.linear * 4.0)
    };
    let on_seam = seams.iter().any(|m| m.closest(mid).1 <= tol.linear * 4.0);
    let on_real_edge = geom
        .loops
        .iter()
        .flatten()
        .filter(|s| !is_seam(s))
        .any(|s| s.closest(mid).1 <= tol.linear);
    if on_seam && !on_real_edge {
        Containment::Inside
    } else {
        Containment::Boundary
    }
}

/// Hüllquader einer Fläche. Kugel- und Torusflächen werden von ihren Randkurven nicht umschlossen
/// (ihr Rand kann allein aus Nähten bestehen): dort gilt der Hüllquader der ganzen Trägerfläche.
/// Die Randpunkte sind Abtastpunkte; der Zuschlag deckt die Sehnenabweichung der Bögen ab (alle 5°,
/// höchstens 0,55 % der Diagonale). Freiformkurven mit geballten Knoten können zwischen zwei
/// Abtastpunkten weiter ausholen; dort kommen feinere Punkte dazu ([`spikes`]).
pub(crate) fn bbox(g: &FaceGeom, tol: &Tolerance) -> (DVec3, DVec3) {
    let mut pts: Vec<DVec3> = g.loops.iter().flat_map(|l| loop_points(l)).collect();
    match &g.surface {
        Surface::Sphere { frame, radius } => {
            pts.push(frame.origin - DVec3::splat(*radius));
            pts.push(frame.origin + DVec3::splat(*radius));
        }
        Surface::Torus {
            frame,
            major,
            minor,
        } => {
            let r = major + minor;
            pts.push(frame.origin - DVec3::splat(r));
            pts.push(frame.origin + DVec3::splat(r));
        }
        // Hüllquader der Kontrollpunkte (enthält die ganze Fläche).
        Surface::Nurbs(d) => {
            let (lo, hi) = d.control_bounds();
            pts.push(lo);
            pts.push(hi);
        }
        _ => {}
    }
    let (lo, hi) = pts.iter().fold(
        (DVec3::splat(f64::MAX), DVec3::splat(f64::MIN)),
        |(lo, hi), p| (lo.min(*p), hi.max(*p)),
    );
    let margin = (hi - lo).length() * BBOX_MARGIN_FRACTION + tol.linear * 10.0;
    let found = (lo - DVec3::splat(margin), hi + DVec3::splat(margin));
    if matches!(g.surface, Surface::Nurbs(_)) {
        return found;
    }
    g.loops
        .iter()
        .flatten()
        .filter_map(|s| spikes(s, found))
        .fold(found, |(lo, hi), (a, b)| {
            (lo.min(a - margin), hi.max(b + margin))
        })
}

/// Hülle feinerer Punkte einer Freiformkante, wenn sie über `known` hinausragt. Nur wo es die
/// Kontrollpunkte überhaupt zulassen, wird gesucht; alle anderen Hüllquader bleiben, wie sie sind.
fn spikes(s: &Seg, known: (DVec3, DVec3)) -> Option<(DVec3, DVec3)> {
    const PER_PIECE: usize = 32;
    let Curve::Nurbs(c) = &s.curve else {
        return None;
    };
    let outside = |lo: DVec3, hi: DVec3| lo.cmplt(known.0).any() || hi.cmpgt(known.1).any();
    if !s.piece_boxes()?.iter().any(|(lo, hi)| outside(*lo, *hi)) {
        return None;
    }
    // Je Knotenabschnitt gleich viele Punkte, auch wo die Knoten geballt liegen.
    let (from, to) = (s.t0.min(s.t1), s.t0.max(s.t1));
    let mut knots = vec![from];
    knots.extend(c.knots().knots().iter().filter(|k| **k > from && **k < to));
    knots.push(to);
    let points = knots.windows(2).flat_map(|w| {
        (0..=PER_PIECE).map(move |i| w[0] + (w[1] - w[0]) * i as f64 / PER_PIECE as f64)
    });
    let (lo, hi) = points
        .map(|t| s.curve.point(t))
        .fold((DVec3::INFINITY, DVec3::NEG_INFINITY), |(lo, hi), p| {
            (lo.min(p), hi.max(p))
        });
    outside(lo, hi).then_some((lo, hi))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::boolean::seg::Seg;
    use planora_math::Frame;
    use planora_math::nurbs::NurbsCurve;

    /// T-B14: Eine Freiformkante holt zwischen zwei geballten Knoten 5 mm aus. Die Abtastpunkte
    /// liegen gleichmäßig im Parameter und treffen die Spitze nicht.
    #[test]
    fn a_spike_between_crowded_knots_is_inside_the_box() {
        let (a, w) = (0.4371, 1e-4);
        let knots = vec![
            0.0,
            0.0,
            0.0,
            0.0,
            a,
            a + w,
            a + 2.0 * w,
            a + 3.0 * w,
            a + 4.0 * w,
            1.0,
            1.0,
            1.0,
            1.0,
        ];
        let spike = |i: usize| if i == 4 { -5.0 } else { 0.0 };
        let control: Vec<DVec3> = (0..9)
            .map(|i| DVec3::new(1.25 * i as f64, spike(i), 0.0))
            .collect();
        let curve = NurbsCurve::new(3, knots, control, vec![1.0; 9]).unwrap();
        let tip = curve.point(a + 2.0 * w);
        assert!(tip.y < -2.0, "Spitze bei {tip}");
        let line = |p: DVec3, q: DVec3| {
            let dir = (q - p).normalize();
            Seg::new(Curve::Line { origin: p, dir }, 0.0, (q - p).length())
        };
        let (right, top) = (DVec3::new(10.0, 0.0, 0.0), DVec3::new(10.0, 3.0, 0.0));
        let left = DVec3::new(0.0, 3.0, 0.0);
        let g = FaceGeom {
            surface: Surface::Plane {
                frame: Frame::WORLD,
            },
            same_sense: true,
            domain: None,
            loops: vec![vec![
                Seg::new(Curve::Nurbs(curve.into()), 0.0, 1.0),
                line(right, top),
                line(top, left),
                line(left, DVec3::ZERO),
            ]],
            tag: None,
        };
        let sampled = loop_points(&g.loops[0]);
        assert!(sampled.iter().all(|p| p.y > -0.5), "abgetastet {sampled:?}");
        let (lo, hi) = bbox(&g, &Tolerance::default());
        assert!(lo.y < tip.y && lo.cmple(tip).all() && hi.cmpge(tip).all());
        assert!(lo.y > -5.5, "nicht über die Kontrollpunkte hinaus: {lo}");
    }
}
