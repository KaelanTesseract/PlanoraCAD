//! Sehr flache Bögen: ein Körper mit einer Bogenwand (Radius 1000 mm) minus denselben Körper mit
//! um `t` nach innen versetzten Wänden. Die beiden Bögen liegen dicht nebeneinander; die
//! Differenz muss trotzdem einen geschlossenen Körper mit dünner Wand liefern.

use planora_kernel::boolean::*;
use planora_kernel::*;
use planora_math::*;

/// Breite, Höhe der geraden Seitenwände und Körperhöhe.
const W: f64 = 100.0;
const H: f64 = 60.0;
const Z: f64 = 20.0;

/// Dicken von 0,2 bis 2 mm.
const WALLS: [f64; 8] = [0.2, 0.3, 0.5, 0.8, 1.0, 1.2, 1.5, 2.0];

fn k() -> AnalyticKernel {
    AnalyticKernel::default()
}

fn vol(s: &Solid) -> f64 {
    planora_measure::mass_properties(s, 1e-9, &|| false)
        .unwrap()
        .volume
}

/// Rechteck, dessen obere Seite ein Bogen ist: nach außen (`bulge`) oder nach innen gewölbt.
/// Alle Maße sind um `side` (Seiten und Boden) und `wall` (Bogen) nach innen versetzt. Dazu die
/// Fläche des Profils.
fn arched(radius: f64, bulge: bool, side: f64, wall: f64) -> (Profile, f64) {
    let half = 0.5 * W;
    let sagitta = (radius * radius - half * half).sqrt();
    let sign = if bulge { 1.0 } else { -1.0 };
    let (cy, r) = (H - sign * sagitta, radius - sign * wall);
    let x = half - side;
    let rise = (r * r - x * x).sqrt();
    let y = cy + sign * rise;
    let angle = (x / r).asin();
    let profile = Profile {
        outer: ProfileLoop {
            start: DVec2::new(half - x, side),
            segments: vec![
                Segment::Line {
                    to: DVec2::new(half + x, side),
                },
                Segment::Line {
                    to: DVec2::new(half + x, y),
                },
                Segment::Arc {
                    center: DVec2::new(half, cy),
                    sweep: sign * 2.0 * angle,
                },
                Segment::Line {
                    to: DVec2::new(half - x, side),
                },
            ],
        },
        holes: vec![],
    };
    // Rechteck bis zu den Bogenenden, dazu (oder davon ab) der Kreisabschnitt.
    let segment = r * r * angle - x * rise;
    (profile, 2.0 * x * (y - side) + sign * segment)
}

/// Außenkörper minus Innenkörper (`side` und `wall` wie bei [`arched`], Boden `floor` dick).
fn check(radius: f64, bulge: bool, side: f64, wall: f64, floor: f64) -> Result<(), String> {
    let (outer, outer_area) = arched(radius, bulge, 0.0, 0.0);
    let (inner, inner_area) = arched(radius, bulge, side, wall);
    let at = Frame {
        origin: DVec3::new(0.0, 0.0, floor),
        ..Frame::WORLD
    };
    let a = k().extrude(&outer, &Frame::WORLD, Z).unwrap();
    let b = k().extrude(&inner, &at, Z - floor).unwrap();
    let name = format!("R {radius} bulge {bulge} side {side} wall {wall} floor {floor}");
    let r = k()
        .boolean(&a, &b, BoolOp::Difference)
        .map_err(|e| format!("{name}: {e:?}"))?;
    validate(&r).map_err(|e| format!("{name}: {e:?}"))?;
    let (got, want) = (vol(&r), outer_area * Z - inner_area * (Z - floor));
    if r.shells.len() != 1 || (got - want).abs() > 1e-6 * want {
        return Err(format!(
            "{name}: {} Schalen, {got} statt {want}",
            r.shells.len()
        ));
    }
    Ok(())
}

fn check_all(cases: impl IntoIterator<Item = Result<(), String>>) {
    let bad: Vec<String> = cases.into_iter().filter_map(Result::err).collect();
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// Wanne: alle Wände und der Boden um `t` versetzt, oben offen.
#[test]
fn wanne_mit_flachem_bogen() {
    check_all(
        WALLS
            .iter()
            .flat_map(|&t| [true, false].map(|bulge| check(1000.0, bulge, t, t, t))),
    );
}

/// Rohr: oben und unten offen, alle Wände um `t` versetzt.
#[test]
fn rohr_mit_flachem_bogen() {
    check_all(
        WALLS
            .iter()
            .flat_map(|&t| [true, false].map(|bulge| check(1000.0, bulge, t, t, 0.0))),
    );
}

/// Nur die Bogenwand ist versetzt, alle anderen Flächen fallen zusammen: es bleibt die Wand.
#[test]
fn nur_die_bogenwand_bleibt() {
    check_all(
        WALLS
            .iter()
            .flat_map(|&t| [true, false].map(|bulge| check(1000.0, bulge, 0.0, t, 0.0))),
    );
}

/// Punkte zwischen Bogen und Sehne liegen auf der richtigen Seite des Bogens.
#[test]
fn punkt_dicht_am_flachen_bogen() {
    for bulge in [true, false] {
        let (profile, _) = arched(1000.0, bulge, 0.0, 0.0);
        let s = k().extrude(&profile, &Frame::WORLD, Z).unwrap();
        let sign = if bulge { 1.0 } else { -1.0 };
        let cy = H - sign * (1000.0_f64.powi(2) - 50.0_f64.powi(2)).sqrt();
        for f in solid_faces(&s)
            .iter()
            .filter(|f| matches!(f.surface, Surface::Plane { frame } if frame.z.z.abs() > 0.5))
        {
            let z = f.loops[0][0].start().z;
            for i in 1..40 {
                let x = 2.5 * i as f64;
                for d in [1e-4, 0.01, 0.1, 0.3, 0.6] {
                    for (d, want) in [(d, Containment::Outside), (-d, Containment::Inside)] {
                        let r = 1000.0 + sign * d;
                        let y = cy + sign * (r * r - (x - 50.0).powi(2)).sqrt();
                        let got = point_in_face(f, DVec3::new(x, y, z), &Tolerance::default());
                        assert_eq!(got, want, "bulge {bulge} x {x} d {d}");
                    }
                }
            }
        }
    }
}

/// Eine kleine Bohrung zwischen Bogen und Sehne gehört zur Deckfläche.
#[test]
fn bohrung_dicht_am_flachen_bogen() {
    let (profile, area) = arched(1000.0, true, 0.0, 0.0);
    let a = k().extrude(&profile, &Frame::WORLD, Z).unwrap();
    let r = 0.05;
    let cases = [20.0, 25.0, 30.0, 70.0, 75.0].map(|x: f64| {
        let y = H - (1e6 - 2500.0_f64).sqrt() + (999.9_f64.powi(2) - (x - 50.0).powi(2)).sqrt();
        let hole = Profile {
            outer: ProfileLoop::circle(DVec2::new(x, y), r),
            holes: vec![],
        };
        let b = k().extrude(&hole, &Frame::WORLD, Z).unwrap();
        let s = k()
            .boolean(&a, &b, BoolOp::Difference)
            .map_err(|e| format!("x {x}: {e:?}"))?;
        validate(&s).map_err(|e| format!("x {x}: {e:?}"))?;
        let want = (area - std::f64::consts::PI * r * r) * Z;
        if (vol(&s) - want).abs() > 1e-4 {
            return Err(format!("x {x}: {} statt {want}", vol(&s)));
        }
        Ok(())
    });
    check_all(cases);
}

/// Der abgezogene Körper reicht nur über einen Teil der Bogenwand und lässt dort einen dünnen
/// Streifen stehen: Sein Rand hat zwei verschieden lange, also verschieden abgetastete Bögen.
#[test]
fn tasche_hinter_einem_teil_des_bogens() {
    let (profile, area) = arched(1000.0, true, 0.0, 0.0);
    let a = k().extrude(&profile, &Frame::WORLD, Z).unwrap();
    let cy = H - (1e6 - 2500.0_f64).sqrt();
    let cases = WALLS.iter().flat_map(|&t| {
        let a = &a;
        [(0.0, 37.0), (13.0, 58.0), (31.0, 100.0)].map(move |(x0, x1)| {
            let r = 1000.0 - t;
            let (u0, u1) = (x0 - 50.0, x1 - 50.0);
            let y = |u: f64| cy + (r * r - u * u).sqrt();
            let pocket = Profile {
                outer: ProfileLoop {
                    start: DVec2::new(x0, 20.0),
                    segments: vec![
                        Segment::Line {
                            to: DVec2::new(x1, 20.0),
                        },
                        Segment::Line {
                            to: DVec2::new(x1, y(u1)),
                        },
                        Segment::Arc {
                            center: DVec2::new(50.0, cy),
                            sweep: (u1 / r).asin() - (u0 / r).asin(),
                        },
                        Segment::Line {
                            to: DVec2::new(x0, 20.0),
                        },
                    ],
                },
                holes: vec![],
            };
            let prim = |u: f64| 0.5 * (u * (r * r - u * u).sqrt() + r * r * (u / r).asin());
            let cut = (x1 - x0) * (cy - 20.0) + prim(u1) - prim(u0);
            let b = k().extrude(&pocket, &Frame::WORLD, Z).unwrap();
            let name = format!("t {t} x {x0}..{x1}");
            let s = k()
                .boolean(a, &b, BoolOp::Difference)
                .map_err(|e| format!("{name}: {e:?}"))?;
            validate(&s).map_err(|e| format!("{name}: {e:?}"))?;
            let want = (area - cut) * Z;
            if (vol(&s) - want).abs() > 1e-6 * want {
                return Err(format!("{name}: {} statt {want}", vol(&s)));
            }
            Ok(())
        })
    });
    check_all(cases);
}

/// Der innere Bogen besteht aus vier Stücken, ist also feiner abgetastet als der äußere: Das
/// Sehnenpolygon des Streifens dazwischen hat dann das falsche Vorzeichen.
#[test]
fn streifen_mit_geteiltem_innenbogen() {
    let (outer, outer_area) = arched(1000.0, true, 0.0, 0.0);
    let a = k().extrude(&outer, &Frame::WORLD, Z).unwrap();
    let cases = [0.02, 0.05, 0.1, 0.2, 0.5].map(|t| {
        let (mut inner, inner_area) = arched(1000.0, true, 0.0, t);
        let Segment::Arc { center, sweep } = inner.outer.segments[2] else {
            unreachable!()
        };
        let quarter = Segment::Arc {
            center,
            sweep: sweep / 4.0,
        };
        inner
            .outer
            .segments
            .splice(2..3, std::iter::repeat_n(quarter, 4));
        let b = k().extrude(&inner, &Frame::WORLD, Z).unwrap();
        let s = k()
            .boolean(&a, &b, BoolOp::Difference)
            .map_err(|e| format!("t {t}: {e:?}"))?;
        validate(&s).map_err(|e| format!("t {t}: {e:?}"))?;
        let want = (outer_area - inner_area) * Z;
        if (vol(&s) - want).abs() > 1e-6 * want {
            return Err(format!("t {t}: {} statt {want}", vol(&s)));
        }
        Ok(())
    });
    check_all(cases);
}
