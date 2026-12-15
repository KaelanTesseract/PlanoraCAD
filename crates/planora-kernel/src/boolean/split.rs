//! Auftrennen einer Fläche entlang von Schnittsegmenten.
//!
//! Algorithmus: ebener Graph aus Randstücken (nur in Flächenrichtung) und Schnittstücken (beide
//! Richtungen). Umläufe entstehen über das Drehsystem an jedem Knoten: Die nächste Halbkante ist
//! die im Uhrzeigersinn erste nach der Gegenkante, gemessen in der Tangentialebene um die
//! Außennormale (an Kugelpolen, der Kegelspitze und dem Spitzen-Pol des Horntorus um
//! `±frame.z`). Positive Umläufe (orientierte Fläche im Parameterraum) sind Außenkonturen,
//! negative Löcher; ein Loch gehört zum kleinsten positiven Umlauf, der es umschließt.
//!
//! Naht periodischer Flächen: Sie ist eine gewöhnliche, doppelt durchlaufene Kante der
//! Randschleife. Schnitte werden dort, wo sie die Naht kreuzen, geteilt. Trennt die Naht danach
//! zwei Umläufe, die in Wahrheit dasselbe Flächenstück sind, werden diese über die Naht
//! zusammengeführt (die Naht liegt dann im Inneren des Stücks); durchläuft ein Umlauf beide
//! Seiten eines Nahtstücks, bleibt die Naht als Kante erhalten.

use super::compare::shortcuts;
use super::error::BooleanError;
use super::index::{Aabb, BoxIndex};
use super::roots::seg_intersections;
use super::seg::{SOUND_BOX_SLACK, Seg, curve_sample_count};
use super::uv::{
    FaceGeom, check_segs_on_surface, loop_points, oriented_area, points_to_uv, winding,
};
use super::{face_is_freeform, pipeline_tol, seg_is_freeform};
use crate::geometry::{Curve, Surface};
use planora_i18n::tr;
use planora_math::{DVec2, DVec3, PI, TAU, Tolerance};

/// Ein zusammenhängendes Flächenstück: eine äußere Schleife und beliebig viele Löcher.
#[derive(Clone, Debug)]
pub struct Region {
    pub outer: Vec<Seg>,
    pub holes: Vec<Vec<Seg>>,
}

/// Gerichtete Halbkante des Graphen.
struct He {
    seg: Seg,
    from: usize,
    to: usize,
    /// Gegenläufige Halbkante desselben Schnittstücks (Randstücke haben keine).
    twin: Option<usize>,
}

/// `x` auf eine Periode um 0 gefaltet (bei `TAU`: Winkel auf (−π, π]).
fn wrap_period(x: f64, period: f64) -> f64 {
    x - period * (x / period).round()
}

/// Punkt eines Pols `v = pv`: analytische Flächen bei `u = 0`, Freiformflächen am Anfang ihres
/// u-Bereichs (die u-Linie ist dort ein Punkt, jeder u-Wert liefert ihn).
pub(super) fn pole_point(s: &Surface, pv: f64) -> DVec3 {
    match s {
        Surface::Nurbs(d) => d.point(d.surface().domain().0.0, pv),
        _ => s.point(0.0, pv),
    }
}

/// Teilt Segmente an fremden Knotenpunkten, die in ihrem Inneren liegen.
///
/// Mit `idx` (Punktquader `(p, p)` über `pts`) werden nur die Punkte nahe am [`Seg::sound_box`]
/// des Stücks geprüft, aufsteigend wie in der Schleife über alle: Ein Punkt mit gefundenem
/// Abstand ≤ `tol.linear` liegt so nahe am Quader, der das Stück enthält; das Ergebnis ist bitgleich.
fn split_at_points(
    segs: &[Seg],
    pts: &[DVec3],
    idx: Option<&BoxIndex>,
    tol: &Tolerance,
) -> Vec<Seg> {
    let mut out = Vec::new();
    let mut near = Vec::new();
    for s in segs {
        let (a, b) = (s.start(), s.end());
        let mut fs: Vec<f64> = Vec::new();
        let mut take = |p: &DVec3| {
            // nur Punkte im Inneren des Stücks (nicht an seinen Enden)
            if p.distance(a) <= tol.linear || p.distance(b) <= tol.linear {
                return;
            }
            if s.surely_farther(*p, tol.linear) {
                return;
            }
            let (f, d) = s.closest(*p);
            if d <= tol.linear
                && f > 1e-9
                && f < 1.0 - 1e-9
                && !fs.iter().any(|x| (x - f).abs() < 1e-7)
            {
                fs.push(f);
            }
        };
        match idx {
            Some(ix) => {
                ix.near_box(&s.sound_box(), tol.linear + SOUND_BOX_SLACK, &mut near);
                near.iter().for_each(|&i| take(&pts[i]));
            }
            None => pts.iter().for_each(&mut take),
        }
        fs.sort_by(|x, y| x.total_cmp(y));
        let mut prev = 0.0;
        for f in fs.into_iter().chain(std::iter::once(1.0)) {
            out.push(s.sub(prev, f));
            prev = f;
        }
    }
    out
}

/// Nahtstücke einer periodischen Fläche: Randstücke, die die Schleife auch gegenläufig enthält.
pub(super) fn seam_segments(face: &FaceGeom, boundary: &[Seg], tol: &Tolerance) -> Vec<Seg> {
    if !face.surface.is_periodic() {
        return Vec::new();
    }
    let mut out = Vec::new();
    for (i, s) in boundary.iter().enumerate() {
        let paired = boundary.iter().enumerate().any(|(j, o)| {
            j != i
                && o.start().distance(s.end()) <= tol.linear * 4.0
                && o.end().distance(s.start()) <= tol.linear * 4.0
                && o.at(0.5).distance(s.at(0.5)) <= tol.linear * 4.0
        });
        if paired
            && !out
                .iter()
                .any(|o: &Seg| o.at(0.5).distance(s.at(0.5)) <= tol.linear * 4.0)
        {
            out.push(s.clone());
        }
    }
    out
}

/// Punkte, an denen das Schnittstück `s` die Naht `seam` kreuzt.
///
/// Analytische Flächen: die Naht ist eine Linie `u = const` (Winkelgrenze), wie bisher. Bei
/// Freiformflächen ist sie eine Parameterlinie `u = u0` (in u geschlossen) oder `v = v0` (in v
/// geschlossen); welche, zeigt die Lage ihrer beiden Enden im Parameterraum. Gefaltet wird mit der
/// Periode der Fläche; die Abtastung folgt bei Freiformkurven deren Gestalt.
fn seam_crossings(surface: &Surface, s: &Seg, seam: &Seg, tol: &Tolerance) -> Vec<DVec3> {
    // (Koordinate 0 = u, 1 = v; Periode)
    let (coord, period) = match surface {
        Surface::Nurbs(_) => {
            let (a, b) = (surface.project(seam.start()), surface.project(seam.end()));
            let along_v = (a.0 - b.0).abs() <= (a.1 - b.1).abs();
            match (along_v, surface.u_period(), surface.v_period()) {
                (true, Some(p), _) => (0, p),
                (false, _, Some(p)) => (1, p),
                (_, Some(p), _) => (0, p),
                (_, _, Some(p)) => (1, p),
                _ => return Vec::new(),
            }
        }
        _ => (0, TAU),
    };
    let pick = |uv: (f64, f64)| if coord == 0 { uv.0 } else { uv.1 };
    let c_seam = pick(surface.project(seam.at(0.5)));
    let g = |f: f64| wrap_period(pick(surface.project(s.at(f))) - c_seam, period);
    let n = curve_sample_count(&s.curve, s.t0, s.t1, 720, 64);
    let mut out = Vec::new();
    let seam_boxes = seam.piece_boxes();
    let near = |p: DVec3, d: f64| seam.within_boxes(seam_boxes.as_deref(), p, d);
    let mut push = |p: DVec3| {
        if near(p, tol.linear) {
            out.push(p);
        }
    };
    let fs: Vec<f64> = (0..=n).map(|i| i as f64 / n as f64).collect();
    let gs: Vec<f64> = fs.iter().map(|f| g(*f)).collect();
    // Stützstellen, die (räumlich) auf der Naht liegen: Abschnitte, in denen der Schnitt längs der
    // Naht verläuft, sind keine Kreuzungen (ihre Enden sind Kurvenenden oder Pole und damit
    // bereits Knoten).
    let on: Vec<bool> = fs
        .iter()
        .map(|f| near(s.at(*f), tol.linear * 4.0))
        .collect();
    for i in 0..=n {
        let along = (i > 0 && on[i - 1]) || (i < n && on[i + 1]);
        if gs[i].abs() < 1e-12 && !along {
            push(s.at(fs[i]));
        }
    }
    for i in 0..n {
        let (g0, g1) = (gs[i], gs[i + 1]);
        // echter Vorzeichenwechsel, nicht der Sprung bei ±π und nicht Rauschen längs der Naht
        if g0 * g1 < 0.0 && (g0 - g1).abs() < 0.5 * period && !(on[i] && on[i + 1]) {
            let (mut lo, mut hi) = (fs[i], fs[i + 1]);
            let mut glo = g0;
            for _ in 0..80 {
                let mid = 0.5 * (lo + hi);
                let gm = g(mid);
                if (gm < 0.0) == (glo < 0.0) {
                    lo = mid;
                    glo = gm;
                } else {
                    hi = mid;
                }
            }
            push(s.at(0.5 * (lo + hi)));
        }
    }
    out
}

/// Liegt das Stück ganz auf einer Naht?
fn on_seam(seams: &[Seg], s: &Seg, tol: &Tolerance) -> bool {
    seams.iter().any(|m| {
        [s.start(), s.at(0.5), s.end()]
            .iter()
            .all(|p| m.within(*p, tol.linear * 4.0))
    })
}

/// Knoten innerhalb `NODE_MERGE_FACTOR · tol.linear` fallen zusammen (`node_of`); derselbe
/// Abstand trennt mit Freiformbeteiligung gemeinsame Enden von Kreuzungen im Inneren.
const NODE_MERGE_FACTOR: f64 = 4.0;

fn node_of(nodes: &mut Vec<DVec3>, p: DVec3, tol: &Tolerance) -> usize {
    if let Some(i) = nodes
        .iter()
        .position(|q| q.distance(p) <= tol.linear * NODE_MERGE_FACTOR)
    {
        return i;
    }
    nodes.push(p);
    nodes.len() - 1
}

/// Pol `v` (= π), wenn `p` der Spitzen-Pol eines Horntorus ist (`minor == major` nach
/// [`Surface::pole_vs`]). Dort berührt das Rohr die Achse: Alle abgehenden Kurven haben die
/// Achse als Tangente, und `normal(u, π)` steht quer zur Achse (ihr Anteil längs der Achse ist
/// nur `sin π`, also Rundung).
pub(crate) fn cusp_pole(face: &FaceGeom, p: DVec3, tol: &Tolerance) -> Option<f64> {
    if !matches!(face.surface, Surface::Torus { .. }) {
        return None;
    }
    // Spindeltorus: zwei Pole ≠ π; Horntorus: genau `[π]`.
    match face.surface.pole_vs()[..] {
        [pv] if pv == PI
            && pole_point(&face.surface, pv).distance(p) <= tol.linear * NODE_MERGE_FACTOR =>
        {
            Some(pv)
        }
        _ => None,
    }
}

/// Seite der Ersatznormale am Spitzen-Pol `pv`: `+1`, wenn die Fläche auf der Schale `v < π`
/// liegt (Abgänge längs `+frame.z`), `−1` auf der Schale `v > π` (längs `−frame.z`, etwa nach
/// Spiegeln: `transform` behält den Rahmen und spiegelt `v`). Aus dem Parameterbereich der
/// Fläche; ohne Bereich (oder mittig auf dem Pol) `+1`.
fn cusp_side(face: &FaceGeom, pv: f64) -> f64 {
    match face.domain {
        Some(r) if wrap_period(0.5 * (r.v0 + r.v1) - pv, TAU) > 0.0 => -1.0,
        _ => 1.0,
    }
}

/// Bogenlänge des Probepunkts hinter dem Abgang am Spitzen-Pol, in `tol.linear`.
const CUSP_PROBE_FACTOR: f64 = 10.0;

/// Richtung eines am Spitzen-Pol abgehenden Stücks für [`angle`]: von der Achse (`origin`,
/// `axis`) zum Kurvenpunkt in Bogenlänge `CUSP_PROBE_FACTOR · tol.linear` hinter dem Abgang,
/// senkrecht zur Achse projiziert. Die Tangente liegt dort längs der Achse und ordnet nichts; der
/// Probepunkt liegt beim Winkel `u` seines Abgangs um die Achse. Von der Achse statt vom Knoten
/// gemessen, weil der Knoten bis `NODE_MERGE_FACTOR · tol.linear` neben dem Pol liegen darf, der
/// Probepunkt aber nur ~`ε² / 2r` neben der Achse.
fn cusp_dir(s: &Seg, (origin, axis): (DVec3, DVec3), tol: &Tolerance) -> DVec3 {
    // Bahngeschwindigkeit nach dem Bruchteil f am Abgang
    let speed = s.tangent_at(0.0).length() * (s.t1 - s.t0).abs();
    let f = if speed > 0.0 && speed.is_finite() {
        (CUSP_PROBE_FACTOR * tol.linear / speed).min(0.5)
    } else {
        0.5
    };
    let q = s.at(f) - origin;
    q - axis * q.dot(axis)
}

/// Richtung von `s` am Knoten für [`angle`], die einzige Stelle dafür (Drehsystem von
/// [`split_face`] und [`order_at_node_for_tests`]). `twin`: `s` endet am Knoten, gemeint ist die
/// Gegenrichtung (rückwärts über `s` vom Knoten weg); sonst beginnt `s` dort. Ohne Spitzen-Pol
/// die Tangente, für `twin` als `-s.tangent_at(1.0)` (bitgleich wie bisher; `s.reversed()
/// .tangent_at(0.0)` wiche ab: `t0 + (t1 − t0)` ist nicht immer `t1`); am Spitzen-Pol
/// [`cusp_dir`] des vom Knoten abgehenden Stücks.
fn out_dir(s: &Seg, twin: bool, cusp: Option<(DVec3, DVec3)>, tol: &Tolerance) -> DVec3 {
    match (cusp, twin) {
        (Some(axis), true) => cusp_dir(&s.reversed(), axis, tol),
        (Some(axis), false) => cusp_dir(s, axis, tol),
        (None, true) => -s.tangent_at(1.0),
        (None, false) => s.tangent_at(0.0),
    }
}

/// Achse (`origin`, `z`) des Horntorus, wenn `p` sein Spitzen-Pol ist (siehe [`cusp_dir`]).
fn cusp_axis(face: &FaceGeom, p: DVec3, tol: &Tolerance) -> Option<(DVec3, DVec3)> {
    cusp_pole(face, p, tol).map(|_| {
        let fr = face.surface.frame();
        (fr.origin, fr.z)
    })
}

/// Außennormale der Fläche am Knoten und eine Bezugsrichtung `e1` in der Tangentialebene.
/// An Polen (Kugelpole, Kegelspitze, Spitzen-Pol des Horntorus) ist die Normale `±frame.z`:
/// Dort ordnen sich die abgehenden Kurven nach ihrem Winkel um die Achse (am Spitzen-Pol nach
/// dem Probepunkt von [`cusp_dir`]).
fn node_frame(face: &FaceGeom, p: DVec3, tol: &Tolerance) -> (DVec3, DVec3) {
    let sgn = if face.same_sense { 1.0 } else { -1.0 };
    // Spitzen-Pol: Die Seite folgt aus `same_sense` und der Schale der Fläche, nicht aus
    // `normal(0, π) · z = sin π` (Rundung, Vorzeichen zufällig).
    if let Some(pv) = cusp_pole(face, p, tol) {
        let n = face.surface.frame().z * (cusp_side(face, pv) * sgn);
        return (n, n.any_orthonormal_vector());
    }
    let pole = face
        .surface
        .pole_vs()
        .into_iter()
        .find(|pv| pole_point(&face.surface, *pv).distance(p) <= tol.linear * 4.0);
    let n = match pole {
        // Freiformfläche: die Normale am Pol (dort aus einem leicht versetzten Punkt, siehe
        // `NurbsSurfaceData::normal`); der Rahmen der Freiformfläche hat keine Achse.
        Some(pv) if matches!(face.surface, Surface::Nurbs(_)) => {
            let (u, _) = face.surface.project(p);
            face.surface.normal(u, pv) * sgn
        }
        Some(pv) => {
            let z = face.surface.frame().z;
            let side = if face.surface.normal(0.0, pv).dot(z) >= 0.0 {
                1.0
            } else {
                -1.0
            };
            z * (side * sgn)
        }
        None => {
            let (u, v) = face.surface.project(p);
            face.surface.normal(u, v) * sgn
        }
    };
    (n, n.any_orthonormal_vector())
}

/// Nur für Tests (`tests/spindle_torus.rs`): der Rahmen `(n, e1)` von [`node_frame`].
#[doc(hidden)]
pub fn node_frame_for_tests(face: &FaceGeom, p: DVec3, tol: &Tolerance) -> (DVec3, DVec3) {
    node_frame(face, p, tol)
}

/// Nur für Tests (`tests/spindle_torus.rs`): Reihenfolge der abgehenden Stücke `outgoing` am
/// Knoten `p` nach steigendem Winkel um `n` (wie im Drehsystem von [`split_face`]), beginnend
/// mit `outgoing[0]`.
#[doc(hidden)]
pub fn order_at_node_for_tests(
    face: &FaceGeom,
    p: DVec3,
    outgoing: &[Seg],
    tol: &Tolerance,
) -> Vec<usize> {
    let (n, e1) = node_frame(face, p, tol);
    let cusp = cusp_axis(face, p, tol);
    let a: Vec<f64> = outgoing
        .iter()
        .map(|s| angle(n, e1, out_dir(s, false, cusp, tol)))
        .collect();
    let mut order: Vec<usize> = (0..outgoing.len()).collect();
    order.sort_by(|&i, &j| {
        (a[i] - a[0])
            .rem_euclid(TAU)
            .total_cmp(&(a[j] - a[0]).rem_euclid(TAU))
    });
    order
}

fn angle(n: DVec3, e1: DVec3, t: DVec3) -> f64 {
    let e2 = n.cross(e1);
    t.dot(e2).atan2(t.dot(e1))
}

/// Krümmung eines Stücks an einem Knoten für das Drehsystem.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Turn {
    /// Krümmung um `n` gemessen: > 0 heißt, das Stück dreht links herum (zu größeren Winkeln
    /// von [`angle`]). Auf gekrümmten Flächen ist das die geodätische Krümmung (der Anteil
    /// längs `n` fällt im Spatprodukt weg).
    k: f64,
    /// Betrag der ganzen Raumkrümmung (0 nur bei Geraden). Maßstab für die Unsicherheit von
    /// `k`: `k` ist die Projektion des Krümmungsvektors auf die Querrichtung in der Fläche;
    /// ist diese Richtung (Flächennormale am Knoten, Tangente) nur auf einen Winkel `δ` genau,
    /// ist `k` nur auf `δ · full` genau – auch dann, wenn `k` selbst fast 0 ist (Meridian einer
    /// Kugel: geodätisch 0, berechnet ~1e-16, Raumkrümmung 1/r).
    full: f64,
}

/// Krümmung des Stücks `s` am Bruchteil `f` in Laufrichtung, um `n` gemessen (siehe [`Turn`]).
/// Zwei Kurven mit gleicher Richtung an einem Knoten liegen kurz dahinter bei
/// `Winkel + Krümmung · s / 2`; die Krümmung ordnet sie also, wo der Winkel allein gleich ist
/// (tangentiale Berührung).
fn turn(n: DVec3, s: &Seg, f: f64) -> Turn {
    let t = s.tangent_at(f);
    let l = t.length();
    if l <= 0.0 || !l.is_finite() {
        return Turn { k: 0.0, full: 0.0 };
    }
    let c = t.cross(s.curve.second_derivative(s.param(f)));
    let l3 = l * l * l;
    Turn {
        k: c.dot(n) / l3,
        full: c.length() / l3,
    }
}

/// Rundungsschranke für Winkel am Knoten (wie bisher für Geraden).
const DIR_EPS: f64 = 1e-9;

/// Winkelschranke, unter der eine Richtung mit Kurvenbeteiligung nur ungenau feststeht. Bei
/// tangentialer Berührung (Kreis berührt eine Kante, Kugel berührt eine Ebene) ist der Knoten
/// eine doppelte Nullstelle: Ein Fehler `ε` (relativ zur Größe) im Funktionswert verschiebt
/// den Knoten um `√(2ε) · r`, die Tangente dreht dabei um `√(2ε)` – unabhängig vom Maßstab.
/// Mit `ε` ≈ Maschinengenauigkeit sind das ~2e-8 (beobachtet: 1,46e-8). `1e-6` lässt einen
/// Faktor ~50 Reserve und liegt weit unter jedem konstruktiv gemeinten Winkel.
const TANGENT_DIR_SLACK: f64 = 1e-6;

/// Gleiche Krümmung innerhalb der Unsicherheit: Die Querrichtung, auf die [`turn`] projiziert,
/// steht nur so genau fest wie die Richtungen am Knoten ([`TANGENT_DIR_SLACK`]); der Fehler
/// skaliert mit der ganzen Raumkrümmung, nicht mit `k`. Ein Maßstab relativ zu `k` allein hielte
/// zwei geodätische Krümmungen aus Rundungsrauschen (beide ~1e-16 statt 0, etwa die zwei Seiten
/// einer Kugelnaht) für verschieden. Geraden (`full` = 0) sind nur bei gleichem Wert gleich.
fn same_turn(a: Turn, b: Turn) -> bool {
    (a.k - b.k).abs() <= TANGENT_DIR_SLACK * a.full.max(b.full)
}

/// Kommt das Stück mit Winkelabstand `d` und Krümmung `k` im Drehsystem vor dem mit `bd`, `bk`?
/// `None` bei Gleichstand. Die Krümmung entscheidet nur, wenn die Richtungen innerhalb der
/// Unsicherheit gleich sind und eine Kurve beteiligt ist (zwei Geraden: reine Rundungsschranke);
/// bei gleicher Krümmung entscheidet dort weiter der Winkel, solange er über der Rundung liegt.
/// Widersprechen sich Winkel und Krümmung, kreuzen sich die Kurven nach `2·Δd/Δk`; innerhalb
/// der Schranke liegt das im Knoten selbst, dort gilt die Krümmung.
fn comes_before(d: f64, k: Turn, bd: f64, bk: Turn) -> Option<bool> {
    let dd = d - bd;
    let slack = if k.full == 0.0 && bk.full == 0.0 {
        DIR_EPS
    } else {
        TANGENT_DIR_SLACK
    };
    if dd.abs() >= slack {
        Some(dd < 0.0)
    } else if !same_turn(k, bk) {
        Some(k.k > bk.k)
    } else if dd.abs() > DIR_EPS {
        Some(dd < 0.0)
    } else {
        None
    }
}

/// Sind `a` und `b` dasselbe Stück (gleiche Enden, Mitte innerhalb `4 · tol.linear`)?
///
/// Mit Freiformbeteiligung (`freeform`, `tol` ist dann die Knotentoleranz) strenger: Mitte und
/// Viertelpunkte von `b` liegen höchstens `tol.linear` neben `a` (Abstand zur Kurve). Die
/// Mittenprobe mit `4 · tol.linear` (8e-5) legte sonst einen flachen Bogen mit seiner Sehne
/// zusammen (Übergabe Task 9: Quader `[3 − d, 13] × [−5, 5]²` gegen einen Freiformzylinder r = 3,
/// d bis 5e-5): Der Bogen fehlte in der einen Fläche, während die Nachbarfläche ihn behielt.
/// Darunter (Pfeilhöhe bis zur Knotentoleranz) gilt ein Stück als Randstück; dass das Ergebnis
/// dann zusammenpasst, prüft `check_freeform_result` nach dem Vernähen.
fn same_piece(a: &Seg, b: &Seg, tol: &Tolerance, freeform: bool) -> bool {
    let ends = (a.start().distance(b.start()) <= tol.linear
        && a.end().distance(b.end()) <= tol.linear)
        || (a.start().distance(b.end()) <= tol.linear && a.end().distance(b.start()) <= tol.linear);
    if !freeform {
        return ends && a.at(0.5).distance(b.at(0.5)) <= tol.linear * 4.0;
    }
    ends && [0.25, 0.5, 0.75]
        .iter()
        .all(|f| a.within(b.at(*f), tol.linear))
}

fn find(parent: &mut [usize], mut x: usize) -> usize {
    while parent[x] != x {
        parent[x] = parent[parent[x]];
        x = parent[x];
    }
    x
}

/// Reichweite für [`ray_hit`] von `p` aus: sicher über alle Stücke `segs` hinaus.
fn reach_beyond<'s>(p: DVec3, segs: impl IntoIterator<Item = &'s Seg>) -> f64 {
    let far = segs
        .into_iter()
        .map(|s| {
            let (lo, hi) = s.sound_box();
            p.distance(lo).max(p.distance(hi)) + lo.distance(hi)
        })
        .fold(0.0, f64::max);
    2.0 * far + 1.0
}

/// Erster Treffer des Strahls von `p` in Richtung `dir` (Einheitsvektor) mit einem der Stücke
/// `segs`, weiter als `4 · tol.linear` von `p` entfernt und höchstens `reach` weit: Abstand längs
/// des Strahls.
fn ray_hit(p: DVec3, dir: DVec3, reach: f64, segs: &[&Seg], tol: &Tolerance) -> Option<f64> {
    let ray = Seg::new(Curve::Line { origin: p, dir }, 0.0, reach);
    segs.iter()
        .flat_map(|s| seg_intersections(&ray, s, tol))
        .map(|(f, _)| f * reach)
        .filter(|&t| t > tol.linear * 4.0)
        .min_by(f64::total_cmp)
}

/// Verlängerungen freier Enden gerader Schnitte auf einer Ebene bis zum nächsten Rand- oder
/// Schnittstück. Ein freies Ende entsteht, wenn eine gerade Kante des anderen Körpers im Inneren
/// der Fläche endet (Berührung ohne Überlappung, TP 5a): Verlängert teilt die Kante die Fläche,
/// und im Ergebnis benutzen beide Teile die Kante (vier Benutzungen mit den Flächen des anderen
/// Körpers). Gekrümmte Flächen und Schnitte bleiben, wie sie sind (dort meldet das Teilen
/// weiterhin `AmbiguousContact`).
fn extend_free_ends(
    face: &FaceGeom,
    boundary: &[Seg],
    sections: &[Seg],
    tol: &Tolerance,
) -> Vec<Seg> {
    if !matches!(face.surface, Surface::Plane { .. }) {
        return Vec::new();
    }
    // Alle Stücke (Rand, dann Schnitte) mit Index über ihre Quader: Die meisten Enden treffen ein
    // Nachbarstück, und nur freie Enden brauchen den Strahl.
    let all: Vec<&Seg> = boundary.iter().chain(sections).collect();
    let boxes: Vec<Aabb> = all.iter().map(|s| s.sound_box()).collect();
    let idx = BoxIndex::new(&boxes);
    let mut near = Vec::new();
    let mut out = Vec::new();
    for (i, s) in sections.iter().enumerate() {
        if !matches!(s.curve, Curve::Line { .. }) {
            continue;
        }
        let me = boundary.len() + i;
        // Doppel desselben Schnitts (von beiden Flächen an der Kante) zählen nicht als Nachbarn.
        let other =
            |j: usize| j != me && (j < boundary.len() || !same_piece(all[j], s, tol, false));
        for (p, dir) in [
            (s.start(), -s.tangent_at(0.0)),
            (s.end(), s.tangent_at(1.0)),
        ] {
            let dir = dir.normalize_or_zero();
            if dir == DVec3::ZERO {
                continue;
            }
            // Frei nur, was weiter als der Knotenabstand von jedem Nachbarstück endet (wie
            // `node_of`); so überspringt der Strahl nie einen nahen Rand.
            let gap = tol.linear * NODE_MERGE_FACTOR;
            idx.near_box(&(p, p), gap + SOUND_BOX_SLACK, &mut near);
            if near.iter().any(|&j| other(j) && all[j].closest(p).1 <= gap) {
                continue;
            }
            let others: Vec<&Seg> = (0..all.len())
                .filter(|&j| other(j))
                .map(|j| all[j])
                .collect();
            let reach = reach_beyond(p, boundary);
            if let Some(t) = ray_hit(p, dir, reach, &others, tol) {
                out.push(Seg::new(Curve::Line { origin: p, dir }, 0.0, t));
            }
        }
    }
    out
}

/// Teilt eine Fläche entlang von Schnittsegmenten. Algorithmus: ebener Graph aus Randstücken
/// (nur in Flächenrichtung) und Schnittstücken (beide Richtungen); Umläufe werden über das
/// Drehsystem an jedem Knoten gebildet (nächste Halbkante = im Uhrzeigersinn erste nach der
/// Gegenkante). Positive Umläufe sind Außenkonturen, negative Löcher.
///
/// Freiformbeteiligung (Fläche, Randkante oder Schnitt): Rand und Schnitte müssen auf der Fläche
/// liegen (sonst [`BooleanError::Unsupported`]); Knoten und Teilungen nutzen die Toleranz
/// [`pipeline_tol`](super::pipeline_tol).
pub fn split_face(
    face: &FaceGeom,
    sections: &[Seg],
    tol: &Tolerance,
) -> Result<Vec<Region>, BooleanError> {
    check_segs_on_surface(
        &face.surface,
        face.loops.iter().flatten().chain(sections),
        tol,
    )?;
    let freeform = face_is_freeform(face) || sections.iter().any(seg_is_freeform);
    let ptol = pipeline_tol(tol, freeform);
    let tol = &ptol;
    let finite = |s: &Seg| {
        s.t0.is_finite()
            && s.t1.is_finite()
            && [s.start(), s.at(0.5), s.end()]
                .iter()
                .all(|p| p.is_finite())
    };
    if !sections.iter().all(finite) {
        return Err(BooleanError::InvalidInput(tr!(
            "kernel-boolean-curve-invalid"
        )));
    }

    let boundary: Vec<Seg> = face.loops.iter().flatten().cloned().collect();
    let extended: Vec<Seg>;
    let sections = if freeform {
        sections
    } else {
        extended = sections
            .iter()
            .cloned()
            .chain(extend_free_ends(face, &boundary, sections, tol))
            .collect();
        &extended[..]
    };
    let mut all_pts: Vec<DVec3> = boundary
        .iter()
        .chain(sections.iter())
        .flat_map(|s| [s.start(), s.end()])
        .collect();
    // Schnitte, die die Naht kreuzen, bekommen dort einen Knoten (Naht und Schnitt werden geteilt).
    let seams = seam_segments(face, &boundary, tol);
    for seam in &seams {
        for s in sections {
            all_pts.extend(seam_crossings(&face.surface, s, seam, tol));
        }
    }
    super::budget::check()?;
    let degenerate = |s: &Seg| {
        s.start().distance(s.end()) <= tol.linear * 4.0
            && s.at(0.5).distance(s.start()) <= tol.linear * 4.0
    };
    // Index über alle Knotenpunkte für `split_at_points` (einmal je Fläche).
    let idx = shortcuts().then(|| {
        let boxes: Vec<Aabb> = all_pts.iter().map(|&p| (p, p)).collect();
        BoxIndex::new(&boxes)
    });
    let boundary: Vec<Seg> = split_at_points(&boundary, &all_pts, idx.as_ref(), tol)
        .into_iter()
        .filter(|s| !degenerate(s))
        .collect();
    let secs: Vec<Seg> = split_at_points(sections, &all_pts, idx.as_ref(), tol)
        .into_iter()
        .filter(|s| !degenerate(s))
        .collect();

    // Doppelte Schnittsegmente und solche, die mit einem Randstück zusammenfallen, entfallen.
    // Fällt ein Schnitt mit einem Nahtstück zusammen, ist die Naht dort ein echter Schnitt: Das
    // Nahtstück wird markiert und später nicht über die Naht hinweg zusammengeführt.
    let mut unique: Vec<Seg> = Vec::new();
    let mut cut_seam: Vec<bool> = vec![false; boundary.len()];
    for s in secs {
        let mut on_boundary = false;
        for (bi, b) in boundary.iter().enumerate() {
            if same_piece(b, &s, tol, freeform) {
                on_boundary = true;
                cut_seam[bi] = true;
            }
        }
        if !on_boundary && !unique.iter().any(|u| same_piece(u, &s, tol, freeform)) {
            unique.push(s);
        }
    }
    // Zusammenführbar sind nur Nahtstücke ohne Schnitt (gewöhnliche Randstücke nie).
    let mergeable: Vec<bool> = boundary
        .iter()
        .zip(&cut_seam)
        .map(|(b, &cut)| !cut && on_seam(&seams, b, tol))
        .collect();

    // Schnitte, die sich im Inneren kreuzen, hätte der Aufrufer teilen müssen. Mit
    // Freiformbeteiligung fallen gemeinsame Enden zweier Stücke nur bis auf die Knotentoleranz
    // zusammen; ein Treffer dort ist das gemeinsame Ende, keine Kreuzung im Inneren: Zählt nur,
    // wer weiter als der Knotenabstand von den Enden beider Stücke liegt. Analytisch unverändert.
    let node_gap = tol.linear * NODE_MERGE_FACTOR;
    for (i, a) in unique.iter().enumerate() {
        for b in &unique[i + 1..] {
            let inner = |f: f64| f > 1e-6 && f < 1.0 - 1e-6;
            let inner_at = |s: &Seg, f: f64| {
                inner(f)
                    && (!freeform || {
                        let p = s.at(f);
                        p.distance(s.start()) > node_gap && p.distance(s.end()) > node_gap
                    })
            };
            if seg_intersections(a, b, tol)
                .iter()
                .any(|&(fa, fb)| inner_at(a, fa) && inner_at(b, fb))
            {
                return Err(BooleanError::AmbiguousContact);
            }
        }
    }

    let mut nodes: Vec<DVec3> = Vec::new();
    let mut hes: Vec<He> = Vec::new();
    for s in &boundary {
        let (from, to) = (
            node_of(&mut nodes, s.start(), tol),
            node_of(&mut nodes, s.end(), tol),
        );
        hes.push(He {
            seg: s.clone(),
            from,
            to,
            twin: None,
        });
    }
    for s in &unique {
        let (from, to) = (
            node_of(&mut nodes, s.start(), tol),
            node_of(&mut nodes, s.end(), tol),
        );
        let i = hes.len();
        hes.push(He {
            seg: s.clone(),
            from,
            to,
            twin: Some(i + 1),
        });
        hes.push(He {
            seg: s.reversed(),
            from: to,
            to: from,
            twin: Some(i),
        });
    }
    let mut out_of: Vec<Vec<usize>> = vec![Vec::new(); nodes.len()];
    for (i, h) in hes.iter().enumerate() {
        out_of[h.from].push(i);
    }
    let frames: Vec<(DVec3, DVec3)> = nodes.iter().map(|p| node_frame(face, *p, tol)).collect();
    // Spitzen-Pole: Dort ersetzt der Probepunkt die Tangente (siehe `cusp_dir`).
    let cusps: Vec<Option<(DVec3, DVec3)>> =
        nodes.iter().map(|p| cusp_axis(face, *p, tol)).collect();

    // Nachfolger jeder Halbkante über das Drehsystem
    let mut next = vec![usize::MAX; hes.len()];
    for (h, he) in hes.iter().enumerate() {
        let (n, e1) = frames[he.to];
        let cusp = cusps[he.to];
        let ang_twin = angle(n, e1, out_dir(&he.seg, true, cusp, tol));
        // Krümmung der Gegenrichtung (rückwärts über `he` vom Knoten weg)
        let k_twin = turn(n, &he.seg.reversed(), 0.0);
        // Bestes Stück: kleinster Winkelabstand `d`; bei gleichem Winkel (tangential
        // abgehende Kurven) das mit der größeren Linkskrümmung, denn es liegt kurz hinter
        // dem Knoten bei einem größeren Winkel und damit näher an der Gegenrichtung.
        let mut best: Option<(usize, f64, Turn)> = None;
        let mut tie = false;
        for &o in &out_of[he.to] {
            let ang_o = angle(n, e1, out_dir(&hes[o].seg, false, cusp, tol));
            let k_o = turn(n, &hes[o].seg, 0.0);
            let mut d = (ang_twin - ang_o).rem_euclid(TAU);
            // Richtung der Gegenkante: Die Gegenkante selbst kommt erst nach einer vollen
            // Drehung. Ein anderes Stück in (innerhalb der Unsicherheit) gleicher Richtung
            // ordnet sich wie ein Stück gegen die Gegenkante (Abstand 0 gegen voll): schwächer
            // links gekrümmt liegt es ganz vorn, stärker gekrümmt erst kurz vor der
            // Gegenkante; ohne Krümmungsunterschied wie bisher nach voller Drehung.
            if he.twin == Some(o) {
                d = TAU;
            } else {
                let to_twin = d.min(TAU - d);
                if comes_before(to_twin, k_o, 0.0, k_twin).is_none() {
                    d = TAU;
                } else if to_twin < TANGENT_DIR_SLACK && !same_turn(k_o, k_twin) {
                    d = if k_o.k < k_twin.k { 0.0 } else { TAU };
                }
            }
            match best {
                None => best = Some((o, d, k_o)),
                Some((_, bd, bk)) => match comes_before(d, k_o, bd, bk) {
                    None => tie = true,
                    Some(true) => {
                        best = Some((o, d, k_o));
                        tie = false;
                    }
                    Some(false) => {}
                },
            }
        }
        match best {
            // Rückkehr über das eigene Schnittstück: freies Ende im Inneren der Fläche
            Some((o, _, _)) if !tie && he.twin != Some(o) => next[h] = o,
            _ => return Err(BooleanError::AmbiguousContact),
        }
    }
    let mut prev = vec![usize::MAX; hes.len()];
    for (h, &nx) in next.iter().enumerate() {
        if prev[nx] != usize::MAX {
            return Err(BooleanError::AmbiguousContact);
        }
        prev[nx] = h;
    }

    // Umläufe kennzeichnen
    let mut cycle = vec![usize::MAX; hes.len()];
    let mut n_cycles = 0;
    for start in 0..hes.len() {
        if cycle[start] != usize::MAX {
            continue;
        }
        let mut h = start;
        loop {
            cycle[h] = n_cycles;
            h = next[h];
            if h == start {
                break;
            }
            if cycle[h] != usize::MAX {
                return Err(BooleanError::AmbiguousContact);
            }
        }
        n_cycles += 1;
    }

    // Nahtstücke, deren Seiten in verschiedenen Umläufen liegen, trennen nichts: Kante entfernen
    // und die beiden Umläufe zusammenführen.
    let mut removed = vec![false; hes.len()];
    let mut parent: Vec<usize> = (0..n_cycles).collect();
    let nb = boundary.len();
    for i in 0..nb {
        for j in (i + 1)..nb {
            if removed[i] || removed[j] || !mergeable[i] || !mergeable[j] {
                continue;
            }
            let (a, b) = (&hes[i], &hes[j]);
            if a.from != b.to
                || a.to != b.from
                || a.seg.at(0.5).distance(b.seg.at(0.5)) > tol.linear * 4.0
            {
                continue;
            }
            let (ci, cj) = (find(&mut parent, cycle[i]), find(&mut parent, cycle[j]));
            if ci == cj {
                continue;
            }
            let (pi, pj) = (prev[i], prev[j]);
            let (ni, nj) = (next[i], next[j]);
            next[pi] = nj;
            prev[nj] = pi;
            next[pj] = ni;
            prev[ni] = pj;
            removed[i] = true;
            removed[j] = true;
            parent[ci] = cj;
        }
    }

    // Freie Enden, die erst durch das Entfernen der Naht entstehen (Schnitt endet auf der Naht)
    let mut degree = vec![0usize; nodes.len()];
    for (h, he) in hes.iter().enumerate() {
        if removed[h] || he.twin.is_some_and(|t| t < h) {
            continue;
        }
        degree[he.from] += 1;
        degree[he.to] += 1;
    }
    if degree.contains(&1) {
        return Err(BooleanError::AmbiguousContact);
    }

    // Umläufe
    let mut visited = removed.clone();
    let mut walks: Vec<Vec<Seg>> = Vec::new();
    for start in 0..hes.len() {
        if visited[start] {
            continue;
        }
        let mut walk = Vec::new();
        let mut h = start;
        loop {
            visited[h] = true;
            walk.push(hes[h].seg.clone());
            h = next[h];
            if h == start {
                break;
            }
            if visited[h] || walk.len() > hes.len() {
                return Err(BooleanError::AmbiguousContact);
            }
        }
        walks.push(walk);
    }

    super::budget::check()?;
    // Umläufe klassifizieren: positive = Außenkontur, negative = Loch
    let (u_period, v_period) = (face.surface.u_period(), face.surface.v_period());
    let polys: Vec<Vec<DVec2>> = walks
        .iter()
        .map(|w| points_to_uv(&face.surface, face.same_sense, &loop_points(w)))
        .collect();
    for p in &polys {
        // Ein Umlauf, der die Fläche ohne Nahtkante umrundet, wäre im Parameterraum nicht
        // geschlossen (Sprung um 2π zwischen letztem und erstem Punkt).
        let (Some(first), Some(last)) = (p.first(), p.last()) else {
            return Err(BooleanError::AmbiguousContact);
        };
        if p.len() < 2
            || u_period.is_some_and(|t| (last.x - first.x).abs() > 0.5 * t)
            || v_period.is_some_and(|t| (last.y - first.y).abs() > 0.5 * t)
        {
            return Err(BooleanError::AmbiguousContact);
        }
    }
    let areas: Vec<f64> = polys
        .iter()
        .map(|p| oriented_area(p, face.same_sense))
        .collect();
    let positive: Vec<usize> = (0..walks.len()).filter(|&i| areas[i] > 0.0).collect();
    if positive.is_empty() {
        return Err(BooleanError::AmbiguousContact);
    }
    let mut regions: Vec<Region> = positive
        .iter()
        .map(|&i| Region {
            outer: walks[i].clone(),
            holes: Vec::new(),
        })
        .collect();

    let shifts = |period: Option<f64>| match period {
        Some(t) => vec![-t, 0.0, t],
        None => vec![0.0],
    };
    let (u_shifts, v_shifts) = (shifts(u_period), shifts(v_period));
    let sgn = if face.same_sense { 1 } else { -1 };
    // Hüllen der Bézier-Stücke jeder Außenkontur, einmal je Fläche (für die Lochzuordnung).
    let walk_boxes: Vec<Vec<_>> = walks
        .iter()
        .map(|w| w.iter().map(Seg::piece_boxes).collect())
        .collect();
    for i in (0..walks.len()).filter(|&i| areas[i] <= 0.0) {
        let candidates: Vec<DVec3> = loop_points(&walks[i])
            .into_iter()
            .chain(walks[i].iter().map(|s| s.at(0.5)))
            .collect();
        let mut owner: Option<(usize, f64)> = None;
        for (ri, &pi) in positive.iter().enumerate() {
            // Bezugspunkt des Lochs, der nicht auf dem Rand des Kandidaten liegt; fällt das Loch
            // ganz mit dem Kandidaten zusammen (dessen Gegenumlauf), scheidet er aus.
            let Some(q) = candidates.iter().find(|q| {
                walks[pi]
                    .iter()
                    .zip(&walk_boxes[pi])
                    .all(|(s, bx)| !s.within_boxes(bx.as_deref(), **q, tol.linear * 10.0))
            }) else {
                continue;
            };
            let (u, v) = face.surface.project(*q);
            let poly = &polys[pi];
            let w: i32 = u_shifts
                .iter()
                .flat_map(|du| {
                    v_shifts
                        .iter()
                        .map(move |dv| winding(poly, DVec2::new(u + du, v + dv)))
                })
                .sum();
            if w * sgn >= 1 && owner.is_none_or(|(_, a)| areas[pi] < a) {
                owner = Some((ri, areas[pi]));
            }
        }
        match owner {
            Some((ri, _)) => regions[ri].holes.push(walks[i].clone()),
            None => return Err(BooleanError::AmbiguousContact),
        }
    }
    Ok(regions)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Krümmung einer Kurve in einer Ebene: geodätisch gleich räumlich.
    fn plane(k: f64) -> Turn {
        Turn { k, full: k.abs() }
    }

    #[test]
    fn near_but_not_tangent_directions_keep_angle_order() {
        // 1e-5 rad Unterschied, kleiner Radius (k = 10), ohne Tangentialität: Der Winkel
        // entscheidet, gleich ob die Krümmung gleich ist oder entgegen der Winkelreihenfolge.
        assert_eq!(
            comes_before(1.0, plane(10.0), 1.0 + 1e-5, plane(10.0)),
            Some(true)
        );
        assert_eq!(
            comes_before(1.0 + 1e-5, plane(10.0), 1.0, plane(10.0)),
            Some(false)
        );
        assert_eq!(
            comes_before(1.0, plane(-10.0), 1.0 + 1e-5, plane(10.0)),
            Some(true)
        );
        assert_eq!(
            comes_before(1.0 + 1e-5, plane(10.0), 1.0, plane(-10.0)),
            Some(false)
        );
    }

    #[test]
    fn tangent_directions_are_ordered_by_curvature() {
        // Richtungsfehler einer doppelten Nullstelle (~1,5e-8): die Krümmung entscheidet.
        let noise = 1.46e-8;
        assert_eq!(
            comes_before(1.0 + noise, plane(0.05), 1.0, plane(0.0)),
            Some(true)
        );
        assert_eq!(
            comes_before(1.0, plane(-0.05), 1.0 + noise, plane(0.0)),
            Some(false)
        );
        assert_eq!(comes_before(1.0, plane(0.0), 1.0, plane(0.05)), Some(false));
    }

    #[test]
    fn equal_curvature_within_slack_uses_angle_then_ties() {
        assert_eq!(
            comes_before(1.0, plane(0.05), 1.0 + 5e-7, plane(0.05)),
            Some(true)
        );
        assert_eq!(
            comes_before(1.0, plane(0.05), 1.0 + 1e-10, plane(0.05)),
            None
        );
        // zwei Geraden: reine Rundungsschranke
        assert_eq!(
            comes_before(1.0, plane(0.0), 1.0 + 1e-8, plane(0.0)),
            Some(true)
        );
        assert_eq!(comes_before(1.0, plane(0.0), 1.0 + 1e-10, plane(0.0)), None);
    }

    #[test]
    fn geodesic_rounding_noise_is_equal_curvature() {
        // Zwei Seiten der Naht einer Kugel r = 3 am selben Knoten (Gegenrichtung): Meridiane
        // sind Geodäten, berechnet ~1e-16 mit verschiedenen Rundungsfehlern. Das ist gleiche
        // Krümmung, kein Linksdrehen; früher griff hier der Krümmungsentscheid (Faltung
        // zurück über die Naht, AmbiguousContact).
        let a = Turn {
            k: 1.4443179162947625e-16,
            full: 1.0 / 3.0,
        };
        let b = Turn {
            k: 1.4404629752370369e-16,
            full: 1.0 / 3.0,
        };
        assert!(same_turn(a, b));
        assert_eq!(comes_before(0.0, b, 0.0, a), None);
        // echter Unterschied: Kreis r = 3 gegen Gerade an einer Kante
        assert!(!same_turn(plane(1.0 / 3.0), plane(0.0)));
    }

    /// Zufallsstücke gegen 2000 Punkte (ein Teil auf den Stücken): Mit Index entstehen
    /// bitgleich dieselben Stücke wie mit der Schleife über alle Punkte.
    #[test]
    fn split_at_points_gleich() {
        use super::super::index::BoxIndex;
        use super::super::seg::testgen::{Lcg, random_points, random_segs, same_segs};
        let base = Tolerance::default();
        for (seed, tol) in [(0x61, base), (0x62, pipeline_tol(&base, true))] {
            let mut rng = Lcg(seed);
            let segs = random_segs(&mut rng, 60);
            let pts = random_points(&mut rng, &segs, 2000, &tol);
            let boxes: Vec<_> = pts.iter().map(|&p| (p, p)).collect();
            let idx = BoxIndex::new(&boxes);
            let alt = split_at_points(&segs, &pts, None, &tol);
            let neu = split_at_points(&segs, &pts, Some(&idx), &tol);
            assert!(
                alt.len() > segs.len() + 200,
                "zu wenig Schnitte: {}",
                alt.len()
            );
            assert!(same_segs(&alt, &neu));
        }
    }
}
