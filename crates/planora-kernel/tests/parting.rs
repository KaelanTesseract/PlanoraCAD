//! Silhouette geteilt (Teilprojekt 13, Etappe 3). Sollwerte aus Fusion: Entwurf §9, Fälle R und S.

mod shell_common;

use planora_kernel::face_ops::{FaceOpError, Parting, SilhouetteKind, parting, silhouette_split};
use planora_kernel::primitives::{make_sphere, make_torus};
use planora_kernel::*;
use planora_math::{DMat4, DVec2, DVec3, Frame, PI, Tolerance};
use shell_common::*;

fn slab(size: (f64, f64, f64), at: (f64, f64, f64)) -> Solid {
    extrude_at(rect(at.0, at.1, at.0 + size.0, at.1 + size.1), at.2, size.2)
}

fn ball(x: f64, y: f64, z: f64, r: f64) -> Solid {
    let s = make_sphere(r, &Tolerance::default()).unwrap();
    s.transformed(&DMat4::from_translation(v3(x, y, z)))
        .unwrap()
}

fn drum(r: f64, h: f64) -> Solid {
    extrude_at(ProfileLoop::circle(DVec2::ZERO, r), 0.0, h)
}

fn tilted(s: &Solid) -> Solid {
    s.transformed(&DMat4::from_axis_angle(DVec3::Y, PI / 6.0))
        .unwrap()
}

fn stump() -> Solid {
    let p = |x, y| Segment::Line {
        to: DVec2::new(x, y),
    };
    let chain = ProfileLoop {
        start: DVec2::ZERO,
        segments: vec![p(10.0, 0.0), p(5.0, 20.0), p(0.0, 20.0)],
    };
    revolve(&chain, &Frame::WORLD, &Tolerance::default()).unwrap()
}

fn lying() -> Solid {
    let along_x = Frame::from_origin_normal(DVec3::ZERO, DVec3::X);
    let outer = ProfileLoop::circle(DVec2::ZERO, 10.0);
    let round = Profile {
        outer,
        holes: vec![],
    };
    k().extrude(&round, &along_x, 30.0).unwrap()
}

fn l_step() -> Solid {
    minus(&quader(), &slab((20.0, 30.0, 12.0), (20.0, 0.0, 8.0)))
}

fn u_form() -> Solid {
    minus(&quader(), &slab((20.0, 30.0, 15.0), (10.0, 0.0, 5.0)))
}

fn cross_bore() -> Solid {
    let along_y = Frame::from_origin_normal(v3(20.0, -10.0, 10.0), DVec3::Y);
    let round = Profile {
        outer: ProfileLoop::circle(DVec2::ZERO, 4.0),
        holes: vec![],
    };
    minus(&quader(), &k().extrude(&round, &along_y, 50.0).unwrap())
}

fn two_heights() -> Solid {
    union(&quader(), &slab((20.0, 30.0, 20.0), (40.0, 0.0, 5.0)))
}

fn hollow() -> Solid {
    let wall = |d: f64| {
        let s = (40.0 - 2.0 * d, 30.0 - 2.0 * d, 20.0 - 2.0 * d);
        slab(s, (d, d, d))
    };
    minus(&quader(), &wall(2.0))
}

fn z_form() -> Solid {
    let low = union(
        &slab((20.0, 30.0, 8.0), (0.0, 0.0, 0.0)),
        &slab((10.0, 30.0, 25.0), (15.0, 0.0, 0.0)),
    );
    union(&low, &slab((20.0, 30.0, 15.0), (20.0, 0.0, 10.0)))
}

fn side_ball() -> Solid {
    union(&quader(), &ball(40.0, 15.0, 16.0, 8.0))
}

fn top_ball() -> Solid {
    union(&quader(), &ball(20.0, 15.0, 20.0, 8.0))
}

fn pegs() -> Solid {
    let one = union(
        &slab((40.0, 30.0, 10.0), (0.0, 0.0, 10.0)),
        &slab((10.0, 10.0, 12.0), (0.0, 0.0, 0.0)),
    );
    union(&one, &slab((10.0, 10.0, 14.0), (30.0, 20.0, -2.0)))
}

fn ring() -> Solid {
    make_torus(20.0, 5.0)
}

fn slanted() -> DVec3 {
    v3((PI / 6.0).sin(), 0.0, (PI / 6.0).cos())
}

fn plane_of(name: &str, s: &Solid, view: DVec3) -> Option<Frame> {
    match parting(s, view, &Tolerance::default()) {
        Ok(Parting::Plane(f)) => Some(f),
        Ok(Parting::NotPlanar) => None,
        Err(e) => panic!("{name}: {e:?}"),
    }
}

fn split(s: &Solid, view: DVec3, kind: SilhouetteKind) -> Result<Vec<Solid>, FaceOpError> {
    let r = silhouette_split(s, view, kind, &Tolerance::default(), None)?;
    Ok(r.outside.into_iter().chain(r.inside).collect())
}

#[test]
fn planes() {
    let level = |name: &str, s: &Solid, z: f64| {
        let f = plane_of(name, s, DVec3::Z).unwrap_or_else(|| panic!("{name}: nicht eben"));
        assert!(f.z.distance(DVec3::Z) < 1e-9, "{name}: {:?}", f.z);
        assert!((f.origin.z - z).abs() < 1e-7, "{name}: {}", f.origin.z);
    };
    level("S2", &drum(10.0, 20.0), 10.0);
    level("S3", &stump(), 0.0);
    level("S4", &l_step(), 4.0);
    level("S5", &u_form(), 2.5);
    level("S7", &cross_bore(), 10.0);
    level("S8", &two_heights(), 12.5);
    level("S13", &rounded(&quader(), 5.0, false), 7.5);
    level("S17", &top_ball(), 10.0);
    level("S18", &side_ball(), 16.0);
    level("S19", &pegs(), 15.0);
    level("rundum", &rounded(&quader(), 3.0, true), 10.0);
    let f = plane_of("S10", &quader(), slanted()).unwrap();
    for p in [v3(0.0, 7.0, 20.0), v3(40.0, 20.0, 0.0)] {
        assert!(f.to_local(p).z.abs() < 1e-7, "S10: {p}");
    }
    assert!(f.z.dot(slanted()) > 0.0);
    assert!(plane_of("S14", &z_form(), DVec3::Z).is_none(), "S14");
    let leaning = tilted(&drum(10.0, 30.0));
    assert!(plane_of("S15", &leaning, DVec3::Z).is_none(), "S15");
    assert!(
        plane_of("S16", &tilted(&stump()), DVec3::Z).is_none(),
        "S16"
    );
}

#[test]
fn solids() {
    let check = |name: &str, s: &Solid, view: DVec3, want: [f64; 2]| {
        let r =
            split(s, view, SilhouetteKind::Solid).unwrap_or_else(|e| panic!("{name}: {e} ({e:?})"));
        let got: Vec<f64> = r.iter().map(volume).collect();
        assert_eq!(got.len(), 2, "{name}: {got:?}");
        for (g, w) in got.iter().zip(want) {
            assert!((g - w).abs() < 1e-4, "{name}: {got:?}, erwartet {want:?}");
        }
        for p in &r {
            k().validate(p).unwrap_or_else(|e| panic!("{name}: {e}"));
        }
        let height = |s: &Solid| {
            let c = planora_measure::mass_properties(s, 1e-9, &|| false).unwrap();
            c.centroid.dot(view)
        };
        assert!(height(&r[0]) > height(&r[1]), "{name}: Reihenfolge");
    };
    let up = DVec3::Z;
    check("R3", &quader(), up, [12000.0; 2]);
    check("S1", &lying(), up, [4712.3890; 2]);
    check("S2", &drum(10.0, 20.0), up, [3141.5927; 2]);
    check("S4", &l_step(), up, [12000.0, 4800.0]);
    check("S5", &u_form(), up, [12000.0, 3000.0]);
    check("S6", &bored(20.0), up, [11497.3452; 2]);
    check("S7", &cross_bore(), up, [11246.0178; 2]);
    check("S8", &two_heights(), up, [16500.0, 19500.0]);
    check("S9", &ball(0.0, 0.0, 0.0, 10.0), slanted(), [2094.3951; 2]);
    check("S10", &quader(), slanted(), [12000.0; 2]);
    check("S11c", &hollow(), up, [4512.0; 2]);
    check("S12", &ring(), up, [4934.8022; 2]);
    let soft = rounded(&quader(), 5.0, false);
    check("S13", &soft, up, [14296.8287, 9000.0]);
    check("S17", &top_ball(), up, [13072.3303, 12000.0]);
    check("S18", &side_ball(), up, [5503.7168, 19736.1651]);
    check("S19", &pegs(), up, [6000.0, 8200.0]);
    check("von unten", &l_step(), -up, [4800.0, 12000.0]);
    let fails = |s: &Solid| split(s, up, SilhouetteKind::Solid).unwrap_err();
    assert_eq!(fails(&z_form()), FaceOpError::PartingNotPlanar);
    assert_eq!(fails(&stump()), FaceOpError::NoIntersection);
}

#[test]
fn faces() {
    let check = |name: &str, s: &Solid, view: DVec3, want: usize| {
        let r =
            split(s, view, SilhouetteKind::Faces).unwrap_or_else(|e| panic!("{name}: {e} ({e:?})"));
        assert_eq!(r.len(), 1, "{name}");
        let (f, e) = k().counts(&r[0]);
        assert_eq!(f, want, "{name}: Flächen (Kanten {e})");
        assert!((volume(&r[0]) - volume(s)).abs() < 1e-6, "{name}: Volumen");
        k().validate(&r[0])
            .unwrap_or_else(|e| panic!("{name}: {e}"));
        // Noch einmal: Alles ist schon geteilt.
        let again = split(&r[0], view, SilhouetteKind::Faces)
            .unwrap_or_else(|e| panic!("{name} zweimal: {e:?}"));
        assert_eq!(k().counts(&again[0]).0, want, "{name} zweimal");
    };
    let up = DVec3::Z;
    check("R2", &quader(), up, 10);
    check("S1", &lying(), up, 6);
    check("S2", &drum(10.0, 20.0), up, 4);
    check("S3", &stump(), up, 3);
    check("S4", &l_step(), up, 12);
    check("S5", &u_form(), up, 14);
    check("S6", &bored(20.0), up, 12);
    check("S7", &cross_bore(), up, 12);
    check("S8", &two_heights(), up, 14);
    check("S10", &quader(), slanted(), 8);
    check("S12", &ring(), up, 2);
    check("S13", &rounded(&quader(), 5.0, false), up, 14);
    check("S14", &z_form(), up, k().counts(&z_form()).0);
    check("S15", &tilted(&drum(10.0, 30.0)), up, 4);
    check("S16", &tilted(&stump()), up, 4);
    check("S17", &top_ball(), up, 11);
    check("S18", &side_ball(), up, 13);
    check("S19", &pegs(), up, 16);
}

#[test]
fn shells() {
    let shell = |s: &Solid| split(s, DVec3::Z, SilhouetteKind::Shell);
    assert_eq!(shell(&quader()).unwrap_err(), FaceOpError::NoShell);
    let block = quader();
    let top = face_at(&block, v3(20.0, 15.0, 20.0), DVec3::Z);
    let open = shell_common::shell(&block, &inside(&[top], 2.0)).unwrap();
    assert_eq!(shell(&open[0]).unwrap_err(), FaceOpError::NoShell);
    let halves = shell(&hollow()).unwrap();
    let got: Vec<f64> = halves.iter().map(volume).collect();
    assert!(got.iter().all(|v| (v - 4512.0).abs() < 1e-6), "{got:?}");
    assert_eq!(got.len(), 2);
}

/// Die Kugelfläche steht am Rand der Halbkugel längs der Ansicht; ihre Seite folgt aus der Stelle
/// daneben. Ein Teil der Randkanten läuft rückwärts (`t1 < t0`). Sollwert aus der Form: Der Umriss
/// ist der Grundkreis bei z = 0, und durch ihn lässt sich der Körper nicht teilen.
#[test]
fn half_balls_part_at_their_rim() {
    let b = ball(0.0, 0.0, 0.0, 10.0);
    let below = slab((60.0, 60.0, 30.0), (-30.0, -30.0, -30.0));
    let above = slab((60.0, 60.0, 30.0), (-30.0, -30.0, 0.0));
    let over = DMat4::from_axis_angle(DVec3::X, PI);
    let mut backward = 0;
    for (name, half) in [("oben", minus(&b, &below)), ("unten", minus(&b, &above))] {
        for (place, s) in [
            ("", half.clone()),
            (" gewendet", half.transformed(&over).unwrap()),
        ] {
            backward += s.edges.iter().filter(|(_, e)| e.t1 < e.t0).count();
            for view in [DVec3::Z, -DVec3::Z] {
                let what = format!("{name}{place}, Ansicht {view}");
                let f = plane_of(&what, &s, view).unwrap_or_else(|| panic!("{what}: nicht eben"));
                assert!(f.origin.z.abs() < 1e-7, "{what}: {}", f.origin.z);
                assert_eq!(
                    split(&s, view, SilhouetteKind::Solid).unwrap_err(),
                    FaceOpError::NoIntersection,
                    "{what}"
                );
            }
        }
    }
    assert!(
        backward > 0,
        "keine Kante läuft rückwärts, der Test prüft nichts"
    );
}
