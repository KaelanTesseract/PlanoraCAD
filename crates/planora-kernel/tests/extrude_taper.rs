//! Verjüngte Extrusion: Volumen gegen geschlossene Formeln, Rollen, Fehlerfälle.

use planora_kernel::*;
use planora_math::*;
use std::f64::consts::PI;

fn k() -> AnalyticKernel {
    AnalyticKernel::default()
}

fn vol(s: &Solid) -> f64 {
    planora_measure::mass_properties(s, 1e-9, &|| false)
        .unwrap()
        .volume
}

fn roles(s: &Solid) -> Vec<String> {
    let mut r: Vec<String> = s
        .faces
        .iter()
        .map(|(_, f)| f.tag.as_ref().map(|t| t.role.clone()).unwrap_or_default())
        .collect();
    r.sort();
    r
}

fn square(side: f64) -> Profile {
    Profile {
        outer: ProfileLoop::rectangle(DVec2::ZERO, DVec2::new(side, side)),
        holes: vec![],
    }
}

fn rel(a: f64, b: f64) -> f64 {
    (a - b).abs() / b.abs()
}

/// Vom Prismatoid: Simpson ist für in z quadratische Querschnittsflächen exakt.
fn simpson(h: f64, a0: f64, am: f64, a1: f64) -> f64 {
    h / 6.0 * (a0 + 4.0 * am + a1)
}

fn shoelace(p: &[(f64, f64)]) -> f64 {
    let n = p.len();
    (0..n)
        .map(|i| {
            let (x0, y0) = p[i];
            let (x1, y1) = p[(i + 1) % n];
            x0 * y1 - x1 * y0
        })
        .sum::<f64>()
        / 2.0
}

#[test]
fn taper_null_ist_extrude() {
    let p = square(10.0);
    let a = k().extrude(&p, &Frame::WORLD, 5.0).unwrap();
    let b = k().extrude_tapered(&p, &Frame::WORLD, 5.0, 0.0).unwrap();
    assert_eq!(roles(&a), roles(&b));
    assert_eq!(format!("{a:?}"), format!("{b:?}"));
    assert!(rel(vol(&b), 500.0) < 1e-9);
}

fn box_taper(deg: f64) {
    let h = 10.0;
    let s = k()
        .extrude_tapered(&square(10.0), &Frame::WORLD, h, deg)
        .unwrap();
    validate(&s).expect("gültig");
    let top = 10.0 + 2.0 * h * deg.to_radians().tan();
    let expect = h / 3.0 * (100.0 + top * top + (100.0 * top * top).sqrt());
    assert!(rel(vol(&s), expect) < 1e-6, "{} != {expect}", vol(&s));
    // Ausdehnung in x: am Deckel gegenüber dem Boden
    let (mut bot, mut up) = (0.0f64, 0.0f64);
    for (_, v) in s.vertices.iter() {
        if v.point.z < 1e-9 {
            bot = bot.max(v.point.x);
        } else {
            up = up.max(v.point.x);
        }
    }
    assert!((bot - 10.0).abs() < 1e-9);
    assert!((up - (10.0 + h * deg.to_radians().tan())).abs() < 1e-9);
    assert_eq!(up > bot, deg > 0.0);
    assert_eq!(
        roles(&s),
        vec!["Boden", "Deckel", "Wand 1", "Wand 2", "Wand 3", "Wand 4"]
    );
}

#[test]
fn quader_positiv_wird_breiter() {
    box_taper(10.0);
}

#[test]
fn quader_negativ_wird_schmaler() {
    box_taper(-10.0);
}

#[test]
fn kreis_wird_kegelstumpf() {
    let (r, h) = (5.0, 4.0);
    let p = Profile {
        outer: ProfileLoop::circle(DVec2::ZERO, r),
        holes: vec![],
    };
    let s = k().extrude_tapered(&p, &Frame::WORLD, h, -30.0).unwrap();
    validate(&s).expect("gültig");
    let r2 = r - h * 30f64.to_radians().tan();
    let expect = PI * h / 3.0 * (r * r + r * r2 + r2 * r2);
    assert!(rel(vol(&s), expect) < 1e-6, "{} != {expect}", vol(&s));
    let walls: Vec<_> = s
        .faces
        .iter()
        .filter(|(_, f)| f.tag.as_ref().is_some_and(|t| t.role.starts_with("Wand")))
        .collect();
    assert_eq!(walls.len(), 1);
    assert!(matches!(walls[0].1.surface, Surface::Cone { .. }));
    assert_eq!(k().face_kind(&s, walls[0].0), Some(SurfaceKind::Cone));
}

/// Quadrat mit Viertelkreisen an den Ecken (gegen den Uhrzeigersinn, Start unten links).
fn rounded_square(a: f64, r: f64) -> ProfileLoop {
    let q = PI / 2.0;
    let l = |x: f64, y: f64| Segment::Line {
        to: DVec2::new(x, y),
    };
    let arc = |cx: f64, cy: f64| Segment::Arc {
        center: DVec2::new(cx, cy),
        sweep: q,
    };
    ProfileLoop {
        start: DVec2::new(r, 0.0),
        segments: vec![
            l(a - r, 0.0),
            arc(a - r, r),
            l(a, a - r),
            arc(a - r, a - r),
            l(r, a),
            arc(r, a - r),
            l(0.0, r),
            arc(r, r),
        ],
    }
}

#[test]
fn abgerundetes_quadrat_45_grad() {
    let (a, r, h) = (41.5, 4.0, 2.15);
    let p = Profile {
        outer: rounded_square(a, r),
        holes: vec![],
    };
    let s = k().extrude_tapered(&p, &Frame::WORLD, h, -45.0).unwrap();
    validate(&s).expect("gültig");
    let area = |d: f64| (a + 2.0 * d).powi(2) - (4.0 - PI) * (r + d).powi(2);
    let expect = simpson(h, area(0.0), area(-h / 2.0), area(-h));
    assert!(rel(vol(&s), expect) < 1e-6, "{} != {expect}", vol(&s));
    let cones = s
        .faces
        .iter()
        .filter(|(_, f)| matches!(f.surface, Surface::Cone { .. }))
        .count();
    assert_eq!(cones, 4);
}

#[test]
fn loch_wird_bei_positiv_kleiner() {
    let (ro, ri, h) = (5.0, 2.0, 5.0);
    let p = Profile {
        outer: ProfileLoop::circle(DVec2::ZERO, ro),
        holes: vec![ProfileLoop::circle(DVec2::ZERO, ri)],
    };
    let s = k().extrude_tapered(&p, &Frame::WORLD, h, 20.0).unwrap();
    validate(&s).expect("gültig");
    let d = h * 20f64.to_radians().tan();
    let frustum = |r1: f64, r2: f64| PI * h / 3.0 * (r1 * r1 + r1 * r2 + r2 * r2);
    let expect = frustum(ro, ro + d) - frustum(ri, ri - d);
    assert!(rel(vol(&s), expect) < 1e-6, "{} != {expect}", vol(&s));
    assert!(roles(&s).contains(&"Loch 1, Wand 1".to_string()));
}

#[test]
fn l_profil_konkav() {
    // Schenkelbreite 8, Höhe 5: bei −30° wandern die Wände je 2,9 nach innen, die Schenkel
    // bleiben also offen.
    let h = 5.0;
    let pts = [
        DVec2::new(0.0, 0.0),
        DVec2::new(20.0, 0.0),
        DVec2::new(20.0, 8.0),
        DVec2::new(8.0, 8.0),
        DVec2::new(8.0, 20.0),
        DVec2::new(0.0, 20.0),
    ];
    let p = Profile {
        outer: ProfileLoop::polygon(&pts).unwrap(),
        holes: vec![],
    };
    for deg in [30.0f64, -30.0] {
        let s = k().extrude_tapered(&p, &Frame::WORLD, h, deg).unwrap();
        validate(&s).expect("gültig");
        let area = |d: f64| {
            shoelace(&[
                (-d, -d),
                (20.0 + d, -d),
                (20.0 + d, 8.0 + d),
                (8.0 + d, 8.0 + d),
                (8.0 + d, 20.0 + d),
                (-d, 20.0 + d),
            ])
        };
        let d1 = h * deg.to_radians().tan();
        let expect = simpson(h, area(0.0), area(d1 / 2.0), area(d1));
        assert!(
            rel(vol(&s), expect) < 1e-6,
            "{deg}: {} != {expect}",
            vol(&s)
        );
    }
}

#[test]
fn zu_grosse_verjuengung() {
    let e = k().extrude_tapered(&square(10.0), &Frame::WORLD, 10.0, -45.0);
    assert!(matches!(e, Err(KernelError::TaperTooLarge)), "{e:?}");
    // Ein Kreisloch, das zuwächst und die Außenkante erreicht.
    let p = Profile {
        outer: ProfileLoop::rectangle(DVec2::ZERO, DVec2::new(100.0, 100.0)),
        holes: vec![ProfileLoop::circle(DVec2::new(15.0, 50.0), 5.0)],
    };
    let e = k().extrude_tapered(&p, &Frame::WORLD, 10.0, -30.0);
    assert!(matches!(e, Err(KernelError::TaperTooLarge)), "{e:?}");
    // Dasselbe Profil mit kleinem Winkel geht.
    assert!(k().extrude_tapered(&p, &Frame::WORLD, 10.0, -5.0).is_ok());
}

#[test]
fn nicht_tangentiale_bogenecke_wird_abgelehnt() {
    // Halbkreis: Bogen und Sehne treffen sich im rechten Winkel zur Tangente.
    let half = ProfileLoop {
        start: DVec2::new(5.0, 0.0),
        segments: vec![
            Segment::Arc {
                center: DVec2::ZERO,
                sweep: PI,
            },
            Segment::Line {
                to: DVec2::new(5.0, 0.0),
            },
        ],
    };
    let p = Profile {
        outer: half,
        holes: vec![],
    };
    let e = k().extrude_tapered(&p, &Frame::WORLD, 3.0, 10.0);
    assert!(
        matches!(e, Err(KernelError::TaperCornerUnsupported)),
        "{e:?}"
    );
    assert!(k().extrude_tapered(&p, &Frame::WORLD, 3.0, 0.0).is_ok());
}

#[test]
fn winkel_grenzen() {
    for deg in [89.0, -89.0, 90.0, f64::NAN, f64::INFINITY] {
        let e = k().extrude_tapered(&square(10.0), &Frame::WORLD, 5.0, deg);
        assert!(
            matches!(e, Err(KernelError::InvalidDimension(_))),
            "{deg}: {e:?}"
        );
    }
}
