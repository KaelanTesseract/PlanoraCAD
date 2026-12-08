//! Drehen eines Profils um eine Achse der Ebene: dieselbe Umrechnung wie
//! `planora_sketch::revolve_chain` (Programm, 1.0-Anleitung), hier nachgebaut, weil die Crate
//! nur vom Kern und der Mathematik abhängt.

use planora_i18n::tr;
use planora_kernel::{Profile, ProfileLoop, Segment, segment_end};
use planora_math::{DVec2, DVec3, Frame};

/// Abtastung je Vollkreis für die Seitenprüfung der Bögen (wie `revolve_chain`).
const SIDE_CHECK_STEPS_PER_TURN: usize = 64;

/// Fehler der Umrechnung: Text und ob es eine Grenze des Programms ist (`unsupported`).
pub(crate) struct ChainError {
    pub text: String,
    pub unsupported: bool,
}

fn limit(text: String) -> ChainError {
    ChainError {
        text,
        unsupported: true,
    }
}

/// Kette in der (r, z)-Halbebene und Achssystem für das Drehen von `profile` um die Strecke
/// `pa`–`pb` der Ebene `frame`. Regeln wie im Programm: keine Löcher, Achse länger als `tol`,
/// genau ein Linienstück auf der Achse, Profil ganz auf einer Seite. Wie dort gelten diese
/// Fälle als Grenze (`unsupported`), nur eine nicht umrechenbare Freiformkurve als ungültig.
pub(crate) fn revolve_chain(
    profile: &Profile,
    pa: DVec2,
    pb: DVec2,
    frame: &Frame,
    tol: f64,
) -> Result<(ProfileLoop, Frame), ChainError> {
    if !profile.holes.is_empty() {
        return Err(limit(tr!("sketch-err-hole")));
    }
    if !(pa.is_finite() && pb.is_finite()) || pa.distance(pb) <= tol {
        return Err(limit(tr!("sketch-err-axis-zero")));
    }
    let d = (pb - pa).normalize();
    let perp_of = |p: DVec2| d.x * (p - pa).y - d.y * (p - pa).x;
    let along_of = |p: DVec2| (p - pa).dot(d);

    // Punkte der Schleife und das Stück auf der Achse suchen
    let lp = &profile.outer;
    let pts = lp.chain_points();
    let m = lp.segments.len();
    let on_axis = |i: usize| {
        matches!(lp.segments[i], Segment::Line { .. })
            && perp_of(pts[i]).abs() <= tol
            && perp_of(pts[i + 1]).abs() <= tol
    };
    let Some(axis_seg) = (0..m).find(|&i| on_axis(i)) else {
        return Err(limit(tr!("sketch-err-profile-no-axis-edge")));
    };
    let side: Vec<f64> = lp
        .sample(SIDE_CHECK_STEPS_PER_TURN)
        .iter()
        .map(|&p| perp_of(p))
        .collect();
    let any_left = side.iter().any(|&v| v > tol);
    let any_right = side.iter().any(|&v| v < -tol);
    if any_left && any_right {
        return Err(limit(tr!("sketch-err-profile-both-sides")));
    }
    let s = if any_right { -1.0 } else { 1.0 };
    let to_rz = |p: DVec2| DVec2::new(s * perp_of(p), along_of(p));

    // Kette: Segmente nach dem Achsstück, einmal herum bis vor das Achsstück.
    let start_point = pts[axis_seg + 1];
    let mut segments = Vec::with_capacity(m.saturating_sub(1));
    let mut at = start_point;
    for k in 1..m {
        let seg = &lp.segments[(axis_seg + k) % m];
        let end = segment_end(at, seg);
        segments.push(match seg {
            Segment::Line { .. } => Segment::Line { to: to_rz(end) },
            // Die Abbildung (Ebene → (r, z)) kehrt für s = +1 den Drehsinn um.
            &Segment::Arc { center, sweep } => Segment::Arc {
                center: to_rz(center),
                sweep: -s * sweep,
            },
            // Freiformkurven mit derselben affinen Abbildung; die Durchlaufrichtung bleibt.
            Segment::Nurbs { curve } => Segment::Nurbs {
                curve: std::sync::Arc::new(
                    curve
                        .transformed(|p| {
                            let q = to_rz(DVec2::new(p.x, p.y));
                            DVec3::new(q.x, q.y, 0.0)
                        })
                        .map_err(|e| ChainError {
                            text: e.to_string(),
                            unsupported: false,
                        })?,
                ),
            },
        });
        at = end;
    }
    let chain = ProfileLoop {
        start: to_rz(start_point),
        segments,
    };

    let z3 = frame.x * d.x + frame.y * d.y;
    let x3 = (frame.x * (-d.y) + frame.y * d.x) * s;
    let y3 = z3.cross(x3);
    Ok((
        chain,
        Frame {
            origin: frame.point_2d(pa),
            x: x3,
            y: y3,
            z: z3,
        },
    ))
}
