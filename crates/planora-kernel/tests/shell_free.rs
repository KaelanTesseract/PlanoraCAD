//! Schale an ovalen und Freiformflächen (T-C1 bis T-C3). Sollwerte: unabhängig und genau gerechnet;
//! Fusion liegt bis 0,13 mm³ daneben. Gemessen in Fusion:
//! `docs/superpowers/specs/2026-12-28-restpunkte-messung.md`.

mod face_common;
mod shell_common;

use face_common::*;
use planora_kernel::face_ops::{FaceOpError, ShellWall};
use planora_kernel::*;
use planora_math::{DMat4, DVec3};
use shell_common::*;
use std::f64::consts::PI;

fn outside(removed: &[Id<Face>], t: f64) -> face_ops::ShellRequest {
    request(removed, ShellWall::Outside(t))
}

fn lid(s: &Solid) -> Vec<Id<Face>> {
    vec![plane_at(s, DVec3::Z, 30.0)]
}

#[test]
fn ovals_are_shelled() {
    let (s, c) = (oval_cylinder(), oval_cone());
    is(
        "offen, innen",
        shell(&s, &inside(&lid(&s), 1.0)),
        2811.95265,
        NEAR,
        5,
    );
    is(
        "offen, außen",
        shell(&s, &outside(&lid(&s), 1.0)),
        3165.99331,
        NEAR,
        5,
    );
    is(
        "zu, innen",
        shell(&s, &inside(&[], 1.0)),
        3234.97651,
        NEAR,
        6,
    );
    is(
        "Kegel offen, innen",
        shell(&c, &inside(&lid(&c), 1.0)),
        2216.07337,
        NEAR,
        5,
    );
    is(
        "Kegel offen, außen",
        shell(&c, &outside(&lid(&c), 1.0)),
        2599.59137,
        NEAR,
        5,
    );
    is(
        "Kegel zu, innen",
        shell(&c, &inside(&[], 1.0)),
        2306.31716,
        NEAR,
        6,
    );
    // Beidseitig (nicht in Fusion gemessen): die Summe aus innen und außen.
    let both = request(
        &lid(&s),
        ShellWall::Both {
            inside: 1.0,
            outside: 1.0,
        },
    );
    let got = is("beides", shell(&s, &both), 2811.95265 + 3165.99331, NEAR, 5);
    let named = |start: &str| {
        let role = |f: &Face| f.tag.as_ref().unwrap().role.starts_with(start);
        got.faces.iter().filter(|(_, f)| role(f)).count()
    };
    assert_eq!((named("innen/"), named("aussen/")), (2, 2));
}

#[test]
fn freeform_is_shelled() {
    let (s, whole) = (half_ellipsoid(), ellipsoid());
    let floor = [plane_at(&s, -DVec3::Z, 0.0)];
    is(
        "offen, innen 1",
        shell(&s, &inside(&floor, 1.0)),
        2847.15755,
        NEAR,
        3,
    );
    is(
        "offen, innen 3",
        shell(&s, &inside(&floor, 3.0)),
        7745.08919,
        NEAR,
        3,
    );
    is(
        "offen, außen 1",
        shell(&s, &outside(&floor, 1.0)),
        3129.37386,
        NEAR,
        3,
    );
    is(
        "zu, innen 1",
        shell(&s, &inside(&[], 1.0)),
        4574.00363,
        NEAR,
        4,
    );
    is(
        "ganz, innen 1",
        shell(&whole, &inside(&[], 1.0)),
        5694.31510,
        2.0 * NEAR,
        2,
    );
    is(
        "ganz, außen 1",
        shell(&whole, &outside(&[], 1.0)),
        6258.74772,
        2.0 * NEAR,
        2,
    );
}

/// Der Spline verläuft etwas anders als der von Fusion; eben gerechnet.
#[test]
fn a_spline_block_is_shelled() {
    let s = spline_block();
    let top = [face_of(&s, "Deckel")];
    is("offen", shell(&s, &inside(&top, 1.0)), 2724.25487, NEAR, 11);
    is("zu", shell(&s, &inside(&[], 1.0)), 3579.18756, NEAR, 12);
    is(
        "zu, außen",
        shell(&s, &outside(&[], 1.0)),
        4200.18655,
        NEAR,
        12,
    );
}

#[test]
fn too_thick_is_refused() {
    let s = half_ellipsoid();
    let floor = [plane_at(&s, -DVec3::Z, 0.0)];
    for t in [10.0, 17.0] {
        let got = shell(&s, &inside(&floor, t));
        assert!(
            matches!(
                got,
                Err(FaceOpError::Topology | FaceOpError::Unsupported(_))
            ),
            "{t}"
        );
    }
    let s = oval_cylinder();
    for t in [7.0, 12.0] {
        let got = shell(&s, &inside(&lid(&s), t));
        assert!(
            matches!(
                got,
                Err(FaceOpError::Topology | FaceOpError::Unsupported(_))
            ),
            "{t}"
        );
    }
}

/// Der ovale Zylinder ohne `t` an Mantel und den übrigen Flächen außer `still`.
fn cavity(still: &dyn Fn(&Solid) -> Vec<Id<Face>>, t: f64) -> Solid {
    let s = oval_cylinder();
    let still = still(&s);
    let all = s.faces.iter().map(|(id, _)| id);
    let moving: Vec<Id<Face>> = all.filter(|f| !still.contains(f)).collect();
    offset(&s, &moving, -t).unwrap().remove(0)
}

/// T-C3. Genau gerechnet nach Steiner: V + S·t + M·t² + 4π/3·t³. Fusion teilt beim Halbellipsoid
/// eine Fläche (6 statt 5).
#[test]
fn rounded_walls_follow_every_edge() {
    let (s, c, half) = (oval_cylinder(), oval_cone(), half_ellipsoid());
    for (what, body, removed, want, faces) in [
        ("oval, offen", &s, lid(&s), 3147.18297, 6),
        ("oval, zu", &s, vec![], 3716.94160, 8),
        ("Kegel, zu", &c, vec![], 2729.97854, 8),
        ("Halbellipsoid, zu", &half, vec![], 5141.03072, 5),
    ] {
        let got = shell(body, &round(outside(&removed, 1.0)));
        is(what, got, want, NEAR, faces);
    }
    // Nach innen rundet nichts.
    let inner = shell(&s, &round(inside(&lid(&s), 1.0)));
    is("innen wie scharf", inner, 2811.95265, NEAR, 5);
}

/// Wie in Fusion 32 Flächen; der Spline verläuft etwas anders, das Volumen ist genau gerechnet.
#[test]
fn a_spline_block_is_shelled_round() {
    let s = spline_block();
    let got = is(
        "zu",
        shell(&s, &round(outside(&[], 1.0))),
        4135.20814,
        NEAR,
        32,
    );
    let count = |start: &str, kind: SurfaceKind| {
        let own = |f: &Face| f.tag.as_ref().unwrap().role.starts_with(start);
        let all = got.faces.iter();
        all.filter(|(_, f)| own(f) && f.surface.kind() == kind)
            .count()
    };
    assert_eq!(count("ecke/", SurfaceKind::Sphere), 8);
    assert_eq!(count("kante/", SurfaceKind::Cylinder), 10);
    assert_eq!(count("kante/", SurfaceKind::Nurbs), 2);
    // Oben offen: der geschlossene ohne alles über z = 15 (nicht in Fusion gemessen).
    let slab = moved(
        &k().make_box(v3(100.0, 100.0, 50.0)).unwrap(),
        &DMat4::from_translation(v3(-20.0, -60.0, 15.0)),
    );
    let want = volume(&minus(&got, &slab));
    let open = shell(&s, &round(outside(&[face_of(&s, "Deckel")], 1.0)));
    is("oben offen", open, want, NEAR, 23);
}

/// Die Kante an einem schrägen Schnitt ist eine Ellipse (nicht in Fusion gemessen).
#[test]
fn an_elliptic_edge_is_rounded() {
    let tilt = DMat4::from_axis_angle(DVec3::Y, 0.3);
    let half = k().make_box(v3(80.0, 80.0, 40.0)).unwrap();
    let place = DMat4::from_translation(v3(-40.0, -40.0, 24.0)) * tilt;
    let s = minus(
        &k().make_cylinder(10.0, 30.0).unwrap(),
        &moved(&half, &place),
    );
    assert_eq!(steiner(&s).faces.len(), 8);
    let floor = [plane_at(&s, -DVec3::Z, 0.0)];
    let open = shell(&s, &round(outside(&floor, 1.0)));
    // Senkrechte Wand: Unter dem Boden fehlen die Scheibe und das Viertelrohr um ihren Rand.
    let closed = volume(&shell(&s, &round(outside(&[], 1.0))).unwrap()[0]);
    let below = 100.0 * PI + PI / 4.0 * 20.0 * PI + 2.0 * PI / 3.0;
    is("offen", open, closed - below, NEAR, 6);
}

/// Nicht in Fusion gemessen: gegen den einzeln gebauten Hohlraum gerechnet.
#[test]
fn more_shapes_are_shelled() {
    let turn = DMat4::from_translation(v3(7.0, -3.0, 11.0))
        * DMat4::from_axis_angle(v3(1.0, 2.0, -0.5).normalize(), 0.8);
    let s = oval_cylinder();
    let floor = |s: &Solid| vec![plane_at(s, -DVec3::Z, 0.0)];
    let there = moved(&s, &turn);
    let tilted = shell(&there, &inside(&same_faces(&there, &lid(&s)), 1.0));
    is("gedreht", tilted, 2811.95265, NEAR, 5);
    // Mantel offen: Boden und Deckel bleiben als zwei Scheiben.
    let discs = shell(&s, &inside(&curved(&s), 1.0)).unwrap();
    assert_eq!(discs.len(), 2);
    for d in &discs {
        assert!((volume(d) - 160.0 * PI).abs() < 1e-3);
    }
    // Rundung r 2 am Deckel: innen r 1, bei dicker Wand scharf.
    let round = |s: &Solid, z: f64, r: f64| blend(s, r, false, |p| (p.z - z).abs() < 1e-6);
    let rounded = round(&s, 30.0, 2.0);
    for (t, faces) in [(1.0, 7), (3.0, 6)] {
        let mut hollow = cavity(&floor, t);
        if t < 2.0 {
            hollow = round(&hollow, 30.0 - t, 2.0 - t);
        }
        let want = volume(&rounded) - volume(&hollow);
        let got = shell(&rounded, &inside(&floor(&rounded), t));
        is("Rundung", got, want, 2.0 * NEAR, faces);
    }
    // Querloch r 3: innen steht seine Wand als Rohr r 4.
    let across =
        DMat4::from_translation(v3(2.0, 50.0, 14.0)) * DMat4::from_axis_angle(DVec3::X, PI / 2.0);
    let drill = |r: f64| moved(&k().make_cylinder(r, 100.0).unwrap(), &across);
    let holed = minus(&s, &drill(3.0));
    let hollow = minus(&cavity(&lid, 1.0), &drill(4.0));
    let want = volume(&holed) - volume(&hollow);
    is(
        "Querloch",
        shell(&holed, &inside(&lid(&holed), 1.0)),
        want,
        NEAR,
        7,
    );
}

/// Kegelstumpf, oben offen, Wand außen: Sie neigt sich zur Öffnung und endet dort eben, wie beim
/// ovalen Kegel in Fusion gemessen. Vorher kam eine Meldung.
#[test]
fn a_leaning_wall_ends_at_the_opening() {
    let s = frustum();
    let top = [plane_at(&s, DVec3::Z, 10.0)];
    let radius = |z: f64| 10.0 - 0.5 * z + 1.25_f64.sqrt();
    let (a, b) = (radius(-1.0), radius(10.0));
    let want = PI * 11.0 / 3.0 * (a * a + a * b + b * b) - volume(&s);
    is("Kegelstumpf", shell(&s, &outside(&top, 1.0)), want, 1e-3, 5);
}
