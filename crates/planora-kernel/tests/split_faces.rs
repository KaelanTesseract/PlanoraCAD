//! Flächen teilen (Teilprojekt 13, Etappe 3). Sollwerte aus Fusion: Entwurf §9, Fälle Q.

mod shell_common;

use planora_kernel::boolean::{Seg, face_probe_point};
use planora_kernel::face_ops::{Cutter, FaceCutter, FaceOpError, FacesSplit, split_faces};
use planora_kernel::*;
use planora_math::{DVec2, DVec3, Frame, PI, TAU, Tolerance};
use shell_common::*;

fn surface(cutter: Cutter<'_>, extend: bool) -> FaceCutter<'_> {
    FaceCutter::Surface { cutter, extend }
}

fn split(s: &Solid, f: &[Id<Face>], c: &[FaceCutter<'_>]) -> Result<FacesSplit, FaceOpError> {
    split_faces(s, f, c, &Tolerance::default(), None)
}

fn area(s: &Solid) -> f64 {
    planora_measure::mass_properties(s, 1e-9, &|| false)
        .unwrap()
        .area
}

/// Volumen und Oberfläche bleiben, der Körper ist gültig, die Zahlen stimmen.
fn expect(
    name: &str,
    old: &Solid,
    got: Result<FacesSplit, FaceOpError>,
    faces: usize,
    edges: Option<usize>,
) -> Solid {
    let r = got.unwrap_or_else(|e| panic!("{name}: {e} ({e:?})"));
    let (f, e) = k().counts(&r.solid);
    assert_eq!(f, faces, "{name}: Flächen (Kanten {e})");
    if let Some(edges) = edges {
        assert_eq!(e, edges, "{name}: Kanten");
    }
    let near = |a: f64, b: f64| (a - b).abs() <= 1e-9 * b;
    assert!(near(volume(&r.solid), volume(old)), "{name}: Volumen");
    assert!(near(area(&r.solid), area(old)), "{name}: Oberfläche");
    k().validate(&r.solid)
        .unwrap_or_else(|e| panic!("{name}: ungültig, {e}"));
    r.solid
}

fn expect_err(name: &str, got: Result<FacesSplit, FaceOpError>, want: &FaceOpError) {
    match got {
        Err(e) if e == *want => {}
        Err(e) => panic!("{name}: {e:?}"),
        Ok(r) => panic!("{name}: Flächen {}", k().counts(&r.solid).0),
    }
}

fn faces_where(s: &Solid, test: impl Fn(DVec3) -> bool) -> Vec<Id<Face>> {
    s.faces
        .iter()
        .filter(|(id, _)| face_probe_point(s, *id, &Tolerance::default()).is_some_and(&test))
        .map(|(id, _)| id)
        .collect()
}

fn top(s: &Solid) -> Vec<Id<Face>> {
    faces_where(s, |p| (p.z - 20.0).abs() < 1e-6)
}

fn sides(s: &Solid) -> Vec<Id<Face>> {
    faces_where(s, |p| p.z > 1e-6 && p.z < 20.0 - 1e-6)
}

fn plane(o: DVec3, n: DVec3) -> Cutter<'static> {
    Cutter::Plane(Frame::from_origin_normal(o, n))
}

fn level(z: f64) -> FaceCutter<'static> {
    surface(plane(v3(1.0, 2.0, z), DVec3::Z), true)
}

fn at_x(x: f64) -> FaceCutter<'static> {
    surface(plane(v3(x, 0.0, 0.0), DVec3::X), true)
}

fn line(a: (f64, f64), b: (f64, f64)) -> Cutter<'static> {
    Cutter::Sweep {
        frame: Frame::WORLD,
        chain: ProfileLoop {
            start: DVec2::new(a.0, a.1),
            segments: vec![Segment::Line {
                to: DVec2::new(b.0, b.1),
            }],
        },
    }
}

fn circle(x: f64, y: f64, r: f64) -> Cutter<'static> {
    Cutter::Sweep {
        frame: Frame::WORLD,
        chain: ProfileLoop::circle(DVec2::new(x, y), r),
    }
}

fn drum() -> Solid {
    extrude_at(ProfileLoop::circle(DVec2::ZERO, 10.0), 0.0, 20.0)
}

#[test]
fn planes() {
    let q = quader();
    expect("Q1", &q, split(&q, &sides(&q), &[level(8.0)]), 10, Some(20));
    let two = faces_where(&q, |p| p.x > 40.0 - 1e-6 || p.y > 30.0 - 1e-6);
    expect("Q7", &q, split(&q, &two, &[at_x(20.0)]), 7, Some(15));
    let both = [level(8.0), level(15.0)];
    expect("Q13", &q, split(&q, &sides(&q), &both), 14, Some(28));
    let same = split(&q, &sides(&q), &[level(20.0)]).unwrap();
    assert_eq!((same.changed, k().counts(&same.solid)), (0, (6, 12)), "Q14");
    expect_err(
        "Q15",
        split(&q, &sides(&q), &[level(30.0)]),
        &FaceOpError::NoIntersection,
    );
    let d = drum();
    expect("Q10", &d, split(&d, &sides(&d), &[level(8.0)]), 4, Some(3));
    expect("Q10b", &d, split(&d, &sides(&d), &[at_x(0.0)]), 4, None);
}

#[test]
fn curves() {
    let q = quader();
    let t = top(&q);
    let on_top = |c: Cutter<'static>, extend| split(&q, &t, &[surface(c, extend)]);
    let short = || line((10.0, 10.0), (20.0, 10.0));
    expect("Q5", &q, on_top(short(), true), 7, Some(15));
    expect_err("Q5b", on_top(short(), false), &FaceOpError::ToolTooShort);
    expect("Q8", &q, on_top(circle(20.0, 15.0, 5.0), true), 7, Some(13));
    expect("Q9", &q, on_top(circle(40.0, 15.0, 5.0), true), 7, Some(15));
    let arc = Cutter::Sweep {
        frame: Frame::WORLD,
        chain: ProfileLoop {
            start: DVec2::new(30.0, 2.0),
            segments: vec![Segment::Arc {
                center: DVec2::new(20.0, 0.0),
                sweep: PI / 3.0,
            }],
        },
    };
    expect("Q18", &q, on_top(arc, true), 7, Some(17));
    let all: Vec<_> = q.faces.iter().map(|(id, _)| id).collect();
    let long = surface(line((10.0, -5.0), (10.0, 35.0)), true);
    expect("Q6", &q, split(&q, &all, &[long]), 10, Some(20));
    let ends = faces_where(&q, |p| p.z < 1e-6 || p.z > 20.0 - 1e-6);
    let c = surface(circle(20.0, 15.0, 5.0), true);
    expect("Q8b", &q, split(&q, &ends, &[c]), 8, Some(14));
}

#[test]
fn round_faces() {
    let d = drum();
    let across = Cutter::Sweep {
        frame: Frame::from_origin_normal(v3(0.0, 40.0, 10.0), DVec3::Y),
        chain: ProfileLoop::circle(DVec2::ZERO, 4.0),
    };
    expect(
        "Q11",
        &d,
        split(&d, &sides(&d), &[surface(across, true)]),
        5,
        None,
    );
    let q = quader();
    let rod = extrude_at(ProfileLoop::circle(DVec2::new(20.0, 15.0), 5.0), -5.0, 30.0);
    let face = rod
        .faces
        .iter()
        .find(|(_, f)| matches!(f.surface, Surface::Cylinder { .. }))
        .unwrap()
        .0;
    let c = surface(Cutter::Face { solid: &rod, face }, true);
    expect("Q12", &q, split(&q, &top(&q), &[c]), 7, Some(13));
    let post = extrude_at(rect(-5.0, -5.0, 5.0, 5.0), -5.0, 30.0);
    let c = surface(Cutter::Body(&post), true);
    expect("Q16", &q, split(&q, &top(&q), &[c]), 7, Some(16));
}

#[test]
fn given_curves() {
    let q = quader();
    let frame = Frame {
        origin: v3(20.0, 15.0, 20.0),
        ..Frame::WORLD
    };
    let c = Seg::new(Curve::Circle { frame, radius: 5.0 }, 0.0, TAU);
    let got = split(&q, &top(&q), &[FaceCutter::Curves(vec![c])]);
    expect("Kreis", &q, got, 7, Some(13));
    // Zwei fertige Linien, die sich kreuzen: vier Stücke.
    let l = |a: DVec3, b: DVec3| {
        let dir = (b - a).normalize();
        Seg::new(Curve::Line { origin: a, dir }, 0.0, a.distance(b))
    };
    let cross = vec![
        l(v3(10.0, 0.0, 20.0), v3(10.0, 30.0, 20.0)),
        l(v3(0.0, 12.0, 20.0), v3(40.0, 12.0, 20.0)),
    ];
    let got = split(&q, &top(&q), &[FaceCutter::Curves(cross)]);
    expect("Kreuz", &q, got, 9, Some(20));
}

#[test]
fn twice() {
    let q = quader();
    let once = expect("Q1", &q, split(&q, &sides(&q), &[level(8.0)]), 10, None);
    let long = faces_where(&once, |p| p.y < 1e-6 || p.y > 30.0 - 1e-6);
    assert_eq!(long.len(), 4);
    expect("zweimal", &q, split(&once, &long, &[at_x(20.0)]), 14, None);
}

/// Eine geteilte Fläche bleibt geteilt, wenn der Körper danach verrechnet wird.
#[test]
fn survives() {
    let q = quader();
    let once = expect("Q1", &q, split(&q, &sides(&q), &[level(8.0)]), 10, None);
    let bored = minus(
        &once,
        &extrude_at(ProfileLoop::circle(DVec2::new(20.0, 15.0), 5.0), 10.0, 20.0),
    );
    assert_eq!(k().counts(&bored).0, 12);
    // Wie in der App: Verschmolzen wird nur an der Berührung mit dem Werkzeug.
    let mut post = extrude_at(rect(10.0, 10.0, 20.0, 20.0), 15.0, 10.0);
    let ids: Vec<_> = post.faces.iter().map(|(id, _)| id).collect();
    for id in ids {
        post.faces[id].tag.as_mut().unwrap().origin = 77;
    }
    let boss = k().boolean(&once, &post, BoolOp::Union).unwrap();
    let boss = merge_same_faces_at(&boss, &Tolerance::default(), Some(77)).unwrap_or(boss);
    assert_eq!(k().counts(&boss).0, 15);
}
