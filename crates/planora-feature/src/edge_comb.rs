//! Kammstellen für die Analysen „Isokurven“ und „Krümmungskamm“ (10h): `density` Stellen
//! gleichmäßig über die Bogenlänge eines Stücks, die Krümmung aus den exakten Ableitungen der
//! Kurve (Regel F2: numerische zweite Ableitungen rauschen auf geraden Linien und würden dort
//! volle Zähne zeichnen).

use crate::isoparametric::FULL_TURN;
use planora_kernel::topology::Edge;
use planora_kernel::{Curve, Id, Solid};
use planora_math::DVec3;
use planora_math::quadrature::gauss_legendre;
use planora_sketch::comb::{CombPiece, sample_of};

/// Gleichmäßige Parameterschritte der Bogenlängentabelle einer Kante.
const EDGE_TABLE_STEPS: usize = 1024;
/// Krümmungen unter `FLAT_KAPPA_REL / L` (`L` = Länge des Stücks) zählen als null: Eine gerade
/// NURBS-Kante mit Rundungsrauschen in den Steuerpunkten trägt so keine Zähne.
const FLAT_KAPPA_REL: f64 = 1e-6;

/// Ort, erste und zweite Ableitung einer Kurve nach ihrem Parameter.
pub(crate) type Jet = (DVec3, DVec3, DVec3);

/// Kammstellen eines Stücks aus seiner Bogenlängentabelle `(Parameter, Bogenlänge ab Anfang)`
/// (Bogenlänge nicht fallend, der Parameter läuft in beliebiger Richtung). `density` Stellen:
/// offen `s_i = L·i/(n−1)`, geschlossen `s_i = L·i/n`. Stellen mit `|C'| ≤ 1e-6·L/|t1 − t0|`
/// (Pol, Spitze) entfallen; Krümmungen unter [`FLAT_KAPPA_REL`]` / L` zählen als null. `None`
/// für ein entartetes Stück (Länge oder Bereich null).
pub(crate) fn comb_piece(
    table: &[(f64, f64)],
    closed: bool,
    density: u32,
    jet: impl Fn(f64) -> Jet,
) -> Option<CombPiece> {
    let (&(t0, _), &(t1, length)) = (table.first()?, table.last()?);
    let span = (t1 - t0).abs();
    if !(length.is_finite() && length > 0.0 && span.is_finite() && span > 0.0) {
        return None;
    }
    let n = density.max(2) as usize;
    let slots = if closed { n } else { n - 1 };
    let min_speed = 1e-6 * length / span;
    let flat_kappa = FLAT_KAPPA_REL / length;
    let samples = (0..n)
        .filter_map(|i| {
            let j = jet(param_at(table, length * i as f64 / slots as f64));
            let speed = j.1.length();
            if !speed.is_finite() || speed <= min_speed {
                return None;
            }
            sample_of(j, None).map(|mut s| {
                if s.kappa < flat_kappa {
                    s.kappa = 0.0;
                }
                s
            })
        })
        .collect();
    Some(CombPiece {
        samples,
        length,
        closed,
    })
}

/// Parameter an der Bogenlänge `s`, linear zwischen den Tabellenzeilen.
fn param_at(table: &[(f64, f64)], s: f64) -> f64 {
    let k = table.partition_point(|e| e.1 < s);
    if k == 0 {
        return table[0].0;
    }
    let Some(&(tb, sb)) = table.get(k) else {
        return table[table.len() - 1].0;
    };
    let (ta, sa) = table[k - 1];
    if sb > sa {
        ta + (tb - ta) * (s - sa) / (sb - sa)
    } else {
        ta
    }
}

/// Kamm der Kurve `curve` über `[t0, t1]` (beide Reihenfolgen). Die Bogenlängentabelle hat
/// [`EDGE_TABLE_STEPS`] gleiche Parameterschritte, jeder mit Gauß-Legendre über `|C'|`
/// integriert (beim Kreis exakt). Geschlossen, wenn die Kurve eine Periode `T` hat und
/// `|t1 − t0| ≥ T·(1 − 1e-6)`. `None` für eine entartete Kurve.
pub fn curve_comb_piece(curve: &Curve, t0: f64, t1: f64, density: u32) -> Option<CombPiece> {
    if !(t0.is_finite() && t1.is_finite()) {
        return None;
    }
    let at = |k: usize| t0 + (t1 - t0) * k as f64 / EDGE_TABLE_STEPS as f64;
    let mut table = Vec::with_capacity(EDGE_TABLE_STEPS + 1);
    table.push((t0, 0.0));
    let mut s = 0.0;
    let rule = gauss_legendre(5).ok()?;
    for k in 0..EDGE_TABLE_STEPS {
        let (a, b) = (at(k), at(k + 1));
        s += rule.integrate(a, b, |t| curve.tangent(t).length()).abs();
        table.push((b, s));
    }
    let closed = curve
        .period()
        .is_some_and(|t| (t1 - t0).abs() >= t * FULL_TURN);
    comb_piece(&table, closed, density, |t| {
        (curve.point(t), curve.tangent(t), curve.second_derivative(t))
    })
}

/// Kamm der Kante `edge` von `solid` über ihren Bereich; `None`, wenn es die Kante nicht gibt
/// oder sie entartet ist.
pub fn edge_comb_piece(solid: &Solid, edge: Id<Edge>, density: u32) -> Option<CombPiece> {
    let e = solid.edges.get(edge)?;
    curve_comb_piece(&e.curve, e.t0, e.t1, density)
}
