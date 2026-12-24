//! Halbschnitt der Bohrung: Punkte, Zonen, Volumen und Ablehnungen.

use planora_feature::FeatureError;
use planora_feature::hole_profile::{
    HoleProfile, HoleShape, HoleZone, ProfileInput, hole_profile, profile_volume,
};
use planora_feature::thread_library::TaperDims;
use planora_i18n::tr;

/// NPT 1/4 mit den Werten aus der Messung in Fusion (nicht aus der Bibliothek).
fn npt() -> TaperDims {
    TaperDims {
        drill: 10.7188,
        useful_length: 10.0203,
        pitch: 25.4 / 18.0,
        half_angle: 1.7899,
    }
}

fn input(shape: HoleShape, depth: f64) -> ProfileInput {
    ProfileInput {
        shape,
        diameter: 10.0,
        depth,
        tip_angle: Some(118.0),
        taper: None,
    }
}

const CBORE: HoleShape = HoleShape::Counterbore {
    diameter: 18.0,
    depth: 6.0,
};
const CSINK: HoleShape = HoleShape::Countersink {
    diameter: 20.0,
    angle: 90.0,
};

fn build(i: &ProfileInput) -> HoleProfile {
    let p = hole_profile(i).expect("Profil");
    assert_eq!(p.zones.len(), p.points.len() - 1);
    // Keine Strecke ohne Länge, Anfang und Ende auf der Achse.
    for w in p.points.windows(2) {
        assert!(w[0].distance(w[1]) > 1e-6, "{:?}", p.points);
        assert!(w[1].y >= w[0].y, "{:?}", p.points);
    }
    assert_eq!(p.points.first().map(|q| q.x), Some(0.0));
    assert_eq!(p.points.last().map(|q| q.x), Some(0.0));
    p
}

fn near(a: f64, b: f64, tol: f64) {
    assert!((a - b).abs() <= tol, "{a} statt {b}");
}

/// Anfang und Ende der Strecke einer Zone.
fn zone(p: &HoleProfile, z: HoleZone) -> Option<[(f64, f64); 2]> {
    let k = p.zones.iter().position(|&q| q == Some(z))?;
    Some([0, 1].map(|d| (p.points[k + d].x, p.points[k + d].y)))
}

fn bottom(p: &HoleProfile) -> f64 {
    p.points[p.points.len() - 1].y
}

#[test]
fn einfach() {
    let p = build(&input(HoleShape::Simple, 25.0));
    near(profile_volume(&p), 2042.148, 0.01);
    near(bottom(&p), 28.0043, 0.001);
    assert_eq!(p.wall_start, 0.0);
    assert_eq!(p.zones, [None, Some(HoleZone::Wall), Some(HoleZone::Tip)]);
}

#[test]
fn zylindrische_senkung() {
    let p = build(&input(CBORE, 25.0));
    near(profile_volume(&p), 3097.723, 0.01);
    assert_eq!(p.wall_start, 6.0);
    assert_eq!(
        p.zones,
        [
            None,
            Some(HoleZone::Counterbore),
            Some(HoleZone::CounterboreFloor),
            Some(HoleZone::Wall),
            Some(HoleZone::Tip)
        ]
    );
}

#[test]
fn konische_senkung() {
    let p = build(&input(CSINK, 25.0));
    near(profile_volume(&p), 2565.747, 0.01);
    near(p.wall_start, 5.0, 0.001);
    assert_eq!(
        p.zones,
        [
            None,
            Some(HoleZone::Countersink),
            Some(HoleZone::Wall),
            Some(HoleZone::Tip)
        ]
    );
}

#[test]
fn konische_senkung_tiefer_als_die_bohrung() {
    // Auch bei genau der Kegeltiefe entsteht keine Wand.
    for depth in [4.0, 5.0] {
        let p = build(&input(CSINK, depth));
        assert!(zone(&p, HoleZone::Wall).is_none());
        let [(r0, t0), (_, t1)] = zone(&p, HoleZone::Tip).expect("Spitze");
        near(r0, 5.0, 0.001);
        near(t0, 5.0, 0.001);
        near(t1, 8.0043, 0.001);
        near(p.wall_start, 5.0, 0.001);
    }
}

#[test]
fn flacher_boden() {
    let mut i = input(HoleShape::Simple, 20.0);
    i.tip_angle = None;
    let p = build(&i);
    assert!(zone(&p, HoleZone::Tip).is_none());
    assert_eq!(p.zones, [None, Some(HoleZone::Wall), None]);
    near(profile_volume(&p), 1570.796, 0.01);
    near(bottom(&p), 20.0, 0.001);
}

#[test]
fn kegeliges_gewinde() {
    let mut i = input(HoleShape::Simple, 25.0);
    i.taper = Some(npt());
    // Der Durchmesser gilt beim kegeligen Gewinde nicht.
    i.diameter = f64::NAN;
    let p = build(&i);
    near(profile_volume(&p), 2408.97, 3.0);
    near(profile_volume(&p), 2406.63, 0.01);
    let [(r0, t0), (r1, t1)] = zone(&p, HoleZone::Taper).expect("Kegel");
    near(t0, 0.0, 1e-9);
    near(r0, 5.6725, 0.001);
    near(t1, 10.0203, 1e-9);
    near(r1, 5.3594, 1e-9);
    assert!(zone(&p, HoleZone::Wall).is_some());
    assert_eq!(p.wall_start, 0.0);
}

#[test]
fn kegeliges_gewinde_kuerzer_als_die_nutzbare_laenge() {
    for depth in [6.0, 10.0203] {
        let mut i = input(HoleShape::Simple, depth);
        i.taper = Some(npt());
        let p = build(&i);
        assert!(zone(&p, HoleZone::Wall).is_none());
        let want = 5.3594 + (10.0203 - depth) * 1.7899_f64.to_radians().tan();
        let [_, (r1, t1)] = zone(&p, HoleZone::Taper).expect("Kegel");
        near(t1, depth, 1e-9);
        near(r1, want, 1e-9);
        near(bottom(&p), depth + want / 59.0_f64.to_radians().tan(), 1e-9);
    }
}

#[test]
fn kegeliges_gewinde_mit_zylindrischer_senkung() {
    let mut i = input(CBORE, 25.0);
    i.taper = Some(npt());
    let p = build(&i);
    let [(r0, t0), (_, t1)] = zone(&p, HoleZone::Taper).expect("Kegel");
    near(t0, 6.0, 1e-9);
    near(r0, 5.6725, 0.001);
    near(t1, 16.0203, 1e-9);
    assert_eq!(p.wall_start, 6.0);
}

#[test]
fn kegeliges_gewinde_mit_konischer_senkung() {
    let mut i = input(CSINK, 25.0);
    i.taper = Some(npt());
    let p = build(&i);
    let [_, (r, t)] = zone(&p, HoleZone::Countersink).expect("Senkung");
    near(t, 4.460, 0.02);
    near(r, 10.0 - t, 1e-9);
    near(p.wall_start, t, 1e-9);
    // Der Gewindekegel behält seine Lage zur Ebene.
    let [(r0, t0), (_, t1)] = zone(&p, HoleZone::Taper).expect("Kegel");
    near(t0, t, 1e-9);
    near(r0, r, 1e-9);
    near(t1, 10.0203, 1e-9);

    // Bohrung kürzer als der Schnitt der Kegel: nur die Senkung, darunter die Spitze.
    i.depth = 3.0;
    let p = build(&i);
    assert!(zone(&p, HoleZone::Taper).is_none() && zone(&p, HoleZone::Wall).is_none());
    near(p.wall_start, t, 1e-9);

    // Senkung tiefer als die nutzbare Länge: der Kegel trifft den Zylinder.
    i.depth = 25.0;
    i.shape = HoleShape::Countersink {
        diameter: 40.0,
        angle: 90.0,
    };
    let p = build(&i);
    assert!(zone(&p, HoleZone::Taper).is_none());
    near(p.wall_start, 20.0 - 5.3594, 1e-9);
}

/// Flacher Boden dort, wo sonst die Spitze ansetzt: direkt unter der Kegelsenkung und noch im
/// Gewindekegel.
#[test]
fn flacher_boden_in_der_senkung_und_im_gewindekegel() {
    // Der Kegel 90° von Ø 20 trifft Ø 10 in der Tiefe 5; die Bohrtiefe 3 ist kürzer.
    let mut i = input(CSINK, 3.0);
    i.tip_angle = None;
    let p = build(&i);
    assert!(zone(&p, HoleZone::Tip).is_none() && zone(&p, HoleZone::Wall).is_none());
    near(bottom(&p), 5.0, 1e-9);
    near(
        profile_volume(&p),
        std::f64::consts::PI / 3.0 * 5.0 * (100.0 + 50.0 + 25.0),
        1e-6,
    );

    let mut i = input(HoleShape::Simple, 6.0);
    i.taper = Some(npt());
    i.tip_angle = None;
    let p = build(&i);
    assert!(zone(&p, HoleZone::Tip).is_none() && zone(&p, HoleZone::Wall).is_none());
    near(bottom(&p), 6.0, 1e-9);
    let slope = 1.7899_f64.to_radians().tan();
    let [(r0, _), (r1, t1)] = zone(&p, HoleZone::Taper).unwrap();
    near(r0, 5.3594 + 10.0203 * slope, 1e-9);
    near(r1, 5.3594 + 4.0203 * slope, 1e-9);
    near(t1, 6.0, 1e-9);
}

#[test]
fn ungueltige_eingaben() {
    fn rejects(i: ProfileInput, text: String) {
        match hole_profile(&i) {
            Err(FeatureError::InvalidInput(t)) => assert_eq!(t, text),
            other => panic!("{other:?}"),
        }
    }
    let size = || tr!("hole-error-size");
    let angle = || tr!("hole-error-angle");
    let cbore_depth = || tr!("hole-error-counterbore-depth");
    let sink = || tr!("hole-error-sink-diameter");
    let texts = [size(), angle(), cbore_depth(), sink()];
    for (k, t) in texts.iter().enumerate() {
        assert!(
            !t.starts_with("hole-error-") && !texts[..k].contains(t),
            "{t}"
        );
    }

    for depth in [5.0, 6.0] {
        rejects(input(CBORE, depth), cbore_depth());
    }
    for diameter in [10.0, 8.0] {
        rejects(
            input(
                HoleShape::Counterbore {
                    diameter,
                    depth: 6.0,
                },
                25.0,
            ),
            sink(),
        );
        rejects(
            input(
                HoleShape::Countersink {
                    diameter,
                    angle: 90.0,
                },
                25.0,
            ),
            sink(),
        );
    }
    // Größer als das Kernloch, aber nicht als der Einlauf des Kegels.
    let mut i = input(
        HoleShape::Counterbore {
            diameter: 11.0,
            depth: 6.0,
        },
        25.0,
    );
    i.taper = Some(npt());
    rejects(i, sink());
    // Ebenso die Kegelsenkung.
    i.shape = HoleShape::Countersink {
        diameter: 11.0,
        angle: 90.0,
    };
    rejects(i, sink());

    for bad in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        rejects(input(HoleShape::Simple, bad), size());
        let mut i = input(HoleShape::Simple, 25.0);
        i.diameter = bad;
        rejects(i, size());
        rejects(
            input(
                HoleShape::Counterbore {
                    diameter: bad,
                    depth: 6.0,
                },
                25.0,
            ),
            size(),
        );
        rejects(
            input(
                HoleShape::Counterbore {
                    diameter: 18.0,
                    depth: bad,
                },
                25.0,
            ),
            size(),
        );
        rejects(
            input(
                HoleShape::Countersink {
                    diameter: bad,
                    angle: 90.0,
                },
                25.0,
            ),
            size(),
        );
        for t in [
            TaperDims {
                drill: bad,
                ..npt()
            },
            TaperDims {
                useful_length: bad,
                ..npt()
            },
        ] {
            let mut i = input(HoleShape::Simple, 25.0);
            i.taper = Some(t);
            rejects(i, size());
        }
    }
    for bad in [0.0, -1.0, 180.0, 200.0, f64::NAN] {
        let mut i = input(HoleShape::Simple, 25.0);
        i.tip_angle = Some(bad);
        rejects(i, angle());
        rejects(
            input(
                HoleShape::Countersink {
                    diameter: 20.0,
                    angle: bad,
                },
                25.0,
            ),
            angle(),
        );
    }
    for half_angle in [0.0, 90.0, f64::NAN] {
        let mut i = input(HoleShape::Simple, 25.0);
        i.taper = Some(TaperDims {
            half_angle,
            ..npt()
        });
        rejects(i, angle());
    }
}
