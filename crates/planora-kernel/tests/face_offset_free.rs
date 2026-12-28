//! „Fläche versetzen“ an ovalen und Freiformflächen (T-C1, T-C2). Sollwerte:
//! `docs/superpowers/specs/2026-12-28-restpunkte-messung.md`; wo es geht, zählt der exakte Wert.

mod face_common;
mod shell_common;

use face_common::*;
use planora_kernel::face_ops::{FaceChange, FaceEdit, FaceOpError, edit_faces};
use planora_kernel::*;
use planora_math::nurbs::NurbsCurve;
use planora_math::{DMat4, DVec2, DVec3, Tolerance};
use shell_common::*;
use std::f64::consts::PI;

/// Spielraum für die Annäherung (mm³): Die Fläche liegt höchstens 7,5e-6 mm neben der genauen.
const NEAR: f64 = 5e-3;

fn stretched(s: &Solid) -> Solid {
    s.scaled(DVec3::ZERO, v3(1.6, 1.0, 1.0)).unwrap()
}

fn oval_cylinder() -> Solid {
    stretched(&k().make_cylinder(10.0, 30.0).unwrap())
}

/// Kegelstumpf r 10 → 5, h 30, gestreckt.
fn oval_cone() -> Solid {
    let cap = k().make_box(v3(100.0, 100.0, 100.0)).unwrap();
    let cap = moved(&cap, &DMat4::from_translation(v3(-50.0, -50.0, 30.0)));
    stretched(&minus(&k().make_cone(10.0, 60.0).unwrap(), &cap))
}

fn ellipsoid() -> Solid {
    let ball = k().make_sphere(20.0).unwrap();
    ball.scaled(DVec3::ZERO, v3(1.5, 1.0, 0.8)).unwrap()
}

fn half_ellipsoid() -> Solid {
    let cut = k().make_box(v3(100.0, 100.0, 100.0)).unwrap();
    let cut = moved(&cut, &DMat4::from_translation(v3(-50.0, -50.0, -100.0)));
    minus(&ellipsoid(), &cut)
}

fn curved(s: &Solid) -> Vec<Id<Face>> {
    let bent = |f: &Face| !matches!(f.surface, Surface::Plane { .. });
    s.faces
        .iter()
        .filter(|(_, f)| bent(f))
        .map(|(id, _)| id)
        .collect()
}

#[track_caller]
fn is(
    what: &str,
    got: Result<Vec<Solid>, FaceOpError>,
    want: f64,
    gap: f64,
    faces: usize,
) -> Solid {
    let mut got = got.unwrap_or_else(|e| panic!("{what}: {e} {e:?}"));
    assert_eq!(got.len(), 1, "{what}");
    let b = got.remove(0);
    validate(&b).unwrap();
    assert!((volume(&b) - want).abs() < gap, "{what}: {}", volume(&b));
    assert_eq!(b.faces.len(), faces, "{what}");
    b
}

#[test]
fn an_oval_wall_offsets() {
    let s = oval_cylinder();
    let wall = curved(&s);
    // Umfang der Ellipse 16/10.
    let (area, round) = (160.0 * PI, 82.772_550);
    for (d, fusion) in [(2.0, 20422.989), (-2.0, 10490.283)] {
        let want = 30.0 * (area + round * d + PI * d * d);
        assert!((want - fusion).abs() < 2e-3);
        is("Mantel", offset(&s, &wall, d), want, NEAR, 3);
    }
}

#[test]
fn an_oval_cone_offsets() {
    let s = oval_cone();
    let wall = curved(&s);
    // Schnitte in jeder Höhe genau gerechnet. Fusion zeigt 12994,395 und 5389,684, liegt also selbst
    // 0,13 daneben.
    for (d, want, fusion) in [(2.0, 12994.2676, 12994.395), (-2.0, 5389.7450, 5389.684)] {
        assert!(f64::abs(want - fusion) < 0.13);
        is("Kegelmantel", offset(&s, &wall, d), want, NEAR, 3);
    }
}

#[test]
fn half_an_ellipsoid_offsets() {
    let s = half_ellipsoid();
    let bottom = [plane_at(&s, -DVec3::Z, 0.0)];
    for (d, want) in [(2.0, 23856.353), (-2.0, 16355.890)] {
        is("Boden", offset(&s, &bottom, d), want, 0.2, 2);
    }
    let dome = curved(&s);
    // Fusion zeigt 26659,710 und 14681,519.
    for (d, want) in [(2.0, 26659.7234), (-2.0, 14681.5278)] {
        is("Freiform", offset(&s, &dome, d), want, NEAR, 2);
    }
}

/// Splinequader der Messung: oben Spline durch fünf Punkte, h 15.
fn spline_block() -> Solid {
    let points = [
        (0.0, 0.0),
        (10.0, 6.0),
        (20.0, 2.0),
        (30.0, 8.0),
        (40.0, 0.0),
    ];
    let points: Vec<DVec3> = points.iter().map(|(x, y)| v3(*x, *y, 0.0)).collect();
    let mut at = vec![0.0];
    for w in points.windows(2) {
        at.push(at[at.len() - 1] + w[0].distance(w[1]));
    }
    let spline = NurbsCurve::natural_cubic(&points, &at).unwrap();
    let line = |x, y| Segment::Line {
        to: DVec2::new(x, y),
    };
    let outer = ProfileLoop {
        start: DVec2::new(40.0, 0.0),
        segments: vec![
            Segment::Nurbs {
                curve: std::sync::Arc::new(spline.reversed().unwrap()),
            },
            line(0.0, -20.0),
            line(40.0, -20.0),
            line(40.0, 0.0),
        ],
    };
    let profile = Profile {
        outer,
        holes: vec![],
    };
    k().extrude(&profile, &planora_math::Frame::WORLD, 15.0)
        .unwrap()
}

fn face_of(s: &Solid, role: &str) -> Id<Face> {
    let named = |f: &Face| f.tag.as_ref().is_some_and(|t| t.role == role);
    s.faces.iter().find(|(_, f)| named(f)).unwrap().0
}

/// Sollwerte nicht in Fusion gemessen (dessen Spline verläuft etwas anders): eben gerechnet, die
/// Spline-Wand setzt sich mit ihrem letzten Stück fort.
#[test]
fn a_spline_block_offsets() {
    let s = spline_block();
    let base = 14693.31244;
    assert!((volume(&s) - base).abs() < 1e-3);
    for (role, d, want) in [
        ("Wand 1", 1.0, 15411.96340),
        ("Wand 1", -1.0, 13965.21925),
        ("Wand 1", 2.0, 16121.32691),
        ("Wand 1", -2.0, 13227.83860),
        ("Wand 1", 3.0, 16821.84935),
        ("Wand 3", 2.0, base + 1200.0),
        ("Wand 3", -2.0, base - 1200.0),
        ("Deckel", 2.0, base * 17.0 / 15.0),
        ("Boden", -2.0, base * 13.0 / 15.0),
    ] {
        let b = is(role, offset(&s, &[face_of(&s, role)], d), want, NEAR, 6);
        // Die Marken bleiben.
        face_of(&b, role);
    }
    let all: Vec<Id<Face>> = s.faces.iter().map(|(id, _)| id).collect();
    is("alle", offset(&s, &all, 1.0), 18893.49900, NEAR, 6);
}

#[test]
fn whole_ellipsoids_offset() {
    let s = ellipsoid();
    // Halb gerechnet: 23235,56684 und 17259,03544.
    for (d, want) in [(1.0, 46471.13368), (-1.0, 34518.07087)] {
        is("Ellipsoid", offset(&s, &curved(&s), d), want, 2.0 * NEAR, 1);
    }
}

/// Ovales Loch und ovaler Zapfen: Das Loch wird beim Versetzen in den Körper hinein weiter.
#[test]
fn oval_holes_and_bosses_offset() {
    let (area, round) = (160.0 * PI, 82.772_550);
    let at = |d: f64| area + round * d + PI * d * d;
    let plate = k().make_box(v3(60.0, 60.0, 10.0)).unwrap();
    let plate = moved(&plate, &DMat4::from_translation(v3(-30.0, -30.0, 0.0)));
    let down = moved(&oval_cylinder(), &DMat4::from_translation(DVec3::Z * -5.0));
    let holed = minus(&plate, &down);
    let turn = DMat4::from_translation(v3(7.0, -3.0, 11.0))
        * DMat4::from_axis_angle(v3(1.0, 2.0, -0.5).normalize(), 0.8);
    for s in [holed.clone(), moved(&holed, &turn)] {
        for d in [2.0, -2.0] {
            let want = 36000.0 - 10.0 * at(-d);
            is("Loch", offset(&s, &curved(&s), d), want, NEAR, 7);
        }
    }
    let boss = union(&plate, &down);
    for d in [2.0, -2.0] {
        let want = 36000.0 + 15.0 * at(d);
        // Unten ragt der Zapfen 5 mm heraus, oben 15 mm.
        let faces = curved(&boss);
        assert_eq!(faces.len(), 2);
        is(
            "Zapfen",
            offset(&boss, &faces, d),
            want + 5.0 * at(d),
            NEAR,
            10,
        );
    }
}

/// Eine Querbohrung in der ovalen Wand und Rundungen an ihrem Rand wandern mit.
#[test]
fn holes_and_rounds_in_the_wall_follow() {
    let drill = k().make_cylinder(3.0, 100.0).unwrap();
    let across =
        DMat4::from_translation(v3(2.0, 50.0, 14.0)) * DMat4::from_axis_angle(DVec3::X, PI / 2.0);
    let drill = moved(&drill, &across);
    let s = minus(&oval_cylinder(), &drill);
    let walls: Vec<Id<Face>> = s
        .faces
        .iter()
        .filter(|(_, f)| f.surface.is_elliptic())
        .map(|(id, _)| id)
        .collect();
    for d in [2.0, -2.0] {
        let whole = offset(&oval_cylinder(), &curved(&oval_cylinder()), d)
            .unwrap()
            .remove(0);
        is(
            "Querbohrung",
            offset(&s, &walls, d),
            volume(&minus(&whole, &drill)),
            NEAR,
            4,
        );
    }
    // Rundung am Deckel: wie erst versetzt und dann gerundet.
    let round = |s: &Solid, r: f64| {
        let top = s
            .vertices
            .iter()
            .map(|(_, v)| v.point.z)
            .fold(0.0, f64::max);
        blend(s, r, false, |p| (p.z - top).abs() < 1e-6)
    };
    let sharp = oval_cylinder();
    let s = round(&sharp, 1.0);
    let ovals = |s: &Solid| -> Vec<Id<Face>> {
        let found = s.faces.iter().filter(|(_, f)| f.surface.is_elliptic());
        found.map(|(id, _)| id).collect()
    };
    let all = |s: &Solid| -> Vec<Id<Face>> { s.faces.iter().map(|(id, _)| id).collect() };
    let lid = |s: &Solid| vec![plane_at(s, DVec3::Z, 30.0)];
    type Pick<'p> = &'p dyn Fn(&Solid) -> Vec<Id<Face>>;
    let cases: [(Pick<'_>, f64, f64); 3] = [(&ovals, 2.0, 1.0), (&lid, 2.0, 1.0), (&all, 0.5, 1.5)];
    for (pick, d, r) in cases {
        let want = round(&offset(&sharp, &pick(&sharp), d).unwrap()[0], r);
        is(
            "gerundet",
            offset(&s, &pick(&s), d),
            volume(&want),
            2.0 * NEAR,
            4,
        );
    }
}

/// Zu weit: verständliche Meldung, nie ein falscher Körper.
#[test]
fn too_much_is_refused() {
    let refused = |what: &str, got: Result<Vec<Solid>, FaceOpError>| match got {
        Err(FaceOpError::Topology | FaceOpError::Unsupported(_)) => {}
        other => panic!("{what}: {:?}", other.map(|b| volume(&b[0]))),
    };
    let dome = half_ellipsoid();
    refused("Kuppel", offset(&dome, &curved(&dome), -10.0));
    let s = oval_cylinder();
    refused("Mantel", offset(&s, &curved(&s), -6.5));
    // Loch läuft in die Seitenwand.
    let plate = k().make_box(v3(40.0, 40.0, 10.0)).unwrap();
    let plate = moved(&plate, &DMat4::from_translation(v3(-20.0, -20.0, 0.0)));
    let down = moved(&oval_cylinder(), &DMat4::from_translation(DVec3::Z * -5.0));
    let holed = minus(&plate, &down);
    is(
        "noch",
        offset(&holed, &curved(&holed), -3.5),
        10.0 * (1600.0 - 160.0 * PI - 82.772_550 * 3.5 - PI * 3.5 * 3.5),
        NEAR,
        7,
    );
    refused("Loch", offset(&holed, &curved(&holed), -4.5));
    // Die Spline-Wand reicht nur ein Stück weit über ihr Ende.
    let block = spline_block();
    refused("Seite", offset(&block, &[face_of(&block, "Wand 4")], 30.0));
    refused(
        "Deckel weg",
        offset(&block, &[face_of(&block, "Deckel")], -15.0),
    );
}

/// Der Abbruch wirkt mitten in der Rechnung.
#[test]
fn cancelling_stops_the_offset() {
    use std::sync::atomic::{AtomicBool, Ordering};
    let s = ellipsoid();
    let stop = AtomicBool::new(false);
    std::thread::scope(|scope| {
        scope.spawn(|| {
            std::thread::sleep(std::time::Duration::from_millis(30));
            stop.store(true, Ordering::Relaxed);
        });
        let edit = FaceEdit {
            faces: curved(&s),
            change: FaceChange::Offset(2.0),
        };
        let t = std::time::Instant::now();
        let got = edit_faces(&s, &edit, &Tolerance::default(), Some(&stop));
        assert!(matches!(got, Err(FaceOpError::Cancelled)));
        assert!(t.elapsed().as_secs() < 1);
    });
}

/// Weitere Schritte an den feinen Versatzflächen (bis 128 × 64 Stücke) gelingen und stimmen.
#[test]
fn later_steps_take_the_new_face() {
    let drill = k().make_cylinder(3.0, 100.0).unwrap();
    let up = DMat4::from_translation(v3(5.0, -2.0, -50.0));
    let across =
        DMat4::from_translation(v3(3.0, 50.0, 6.0)) * DMat4::from_axis_angle(DVec3::X, PI / 2.0);
    let grown = |s: &Solid, d: f64| offset(s, &curved(s), d).unwrap().remove(0);
    for (name, b) in [
        ("halb", grown(&half_ellipsoid(), 2.0)),
        ("oval", grown(&oval_cylinder(), 2.0)),
        ("spline", grown(&spline_block(), 1.0)),
    ] {
        for m in [&up, &across] {
            let tool = moved(&drill, m);
            let less = k().boolean(&b, &tool, BoolOp::Difference).unwrap();
            let both = k().boolean(&b, &tool, BoolOp::Intersection).unwrap();
            let sum = volume(&less) + volume(&both);
            assert!(
                (sum - volume(&b)).abs() < 2e-3,
                "{name}: {sum} {}",
                volume(&b)
            );
        }
    }
}
