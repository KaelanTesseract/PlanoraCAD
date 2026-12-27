//! Eine glatte Zylinderwand auf Maß bringen, wenn der Körper schon Gewindegänge hat (TP 11
//! Etappe 3). Sollwert ist eine Formel oder derselbe Schritt am Körper ohne Gänge; die Gänge
//! kommen als Unterschied der beiden Ausgangskörper dazu.

mod face_common;
mod shell_common;
mod thread_common;

use face_common::{blend, circle_at, cylinder_r, faces_where, offset};
use planora_i18n::tr;
use planora_kernel::face_ops::{Cutter, FaceCutter, FaceOpError, split_faces};
use planora_kernel::thread_form::{
    ThreadCut, ThreadForm, ThreadFormError, insert_thread, offset_walls,
};
use planora_kernel::*;
use planora_math::{DMat4, DVec3, Frame, PI, Tolerance};
use shell_common::{extrude_at, k, minus, rect, union, volume};
use std::f64::consts::FRAC_PI_2;
use std::sync::atomic::AtomicBool;
use thread_common::*;

/// Jede Fläche bekommt ihre eigene Marke.
fn tagged(mut s: Solid) -> Solid {
    for (i, id) in s
        .faces
        .iter()
        .map(|(id, _)| id)
        .collect::<Vec<_>>()
        .into_iter()
        .enumerate()
    {
        s.faces[id].tag = Some(FaceTag {
            origin: 77,
            role: i.to_string(),
        });
    }
    s
}

fn threaded(s: &Solid, f: ThreadForm, wall: Id<Face>, [start, end]: [f64; 2]) -> Solid {
    let cut = ThreadCut {
        form: f,
        start,
        end,
    };
    let mut t = insert_thread(s, wall, &cut, &Tolerance::default(), None).unwrap();
    // Auch die Gänge unterscheidbar machen.
    for (i, id) in t
        .faces
        .iter()
        .map(|(id, _)| id)
        .collect::<Vec<_>>()
        .into_iter()
        .enumerate()
    {
        if t.faces[id].tag.as_ref().is_none_or(|t| t.origin != 77) {
            t.faces[id].tag = Some(FaceTag {
                origin: 78,
                role: i.to_string(),
            });
        }
    }
    t
}

fn resized(s: &Solid, walls: &[Id<Face>], d: f64) -> Result<Vec<Solid>, FaceOpError> {
    offset_walls(s, walls, d, &Tolerance::default(), None)
}

fn is_freeform(f: &Face) -> bool {
    matches!(f.surface, Surface::Nurbs(_))
}

/// Marke einer Fläche, Zahl ihrer Löcher und der Kanten je Rand.
type Shape = (String, usize, Vec<usize>);

fn shapes(s: &Solid, keep: impl Fn(&FaceTag) -> bool) -> Vec<Shape> {
    let mut out: Vec<_> = s
        .faces
        .iter()
        .filter_map(|(_, f)| Some((f.tag.as_ref()?, f)))
        .filter(|(t, _)| keep(t))
        .map(|(t, f)| {
            let edges = std::iter::once(&f.outer).chain(&f.inner);
            let count = edges.map(|lp| lp.half_edges.len()).collect::<Vec<_>>();
            (format!("{}:{}", t.origin, t.role), f.inner.len(), count)
        })
        .collect();
    out.sort();
    out
}

/// Versetzt die Wände `r` (positiv: aus dem Körper heraus) am Körper mit und ohne Gänge.
fn check(what: &str, smooth: &Solid, with: &Solid, r: f64, d: f64) -> Solid {
    let walls = |s: &Solid| cylinder_r(s, r);
    let plain = offset(smooth, &walls(smooth), d).unwrap_or_else(|e| panic!("{what}: {e}"));
    let got = resized(with, &walls(with), d).unwrap_or_else(|e| panic!("{what}: {e} ({e:?})"));
    assert_eq!((plain.len(), got.len()), (1, 1), "{what}");
    let (plain, got) = (&plain[0], got.into_iter().next().unwrap());
    assert_sound(&got, what);
    let want = volume(plain) + volume(with) - volume(smooth);
    let v = volume(&got);
    assert!(
        (v - want).abs() < 1e-6 * want,
        "{what}: Volumen {v}, erwartet {want}"
    );
    // Dieselben Flächen wie ohne Gänge, dazu die unveränderten Gänge.
    let added = with.faces.len() - smooth.faces.len();
    assert_eq!(got.faces.len(), plain.faces.len() + added, "{what}");
    let tags = |s: &Solid| {
        shapes(s, |_| true)
            .into_iter()
            .map(|t| t.0)
            .collect::<Vec<_>>()
    };
    // Was `edit_faces` zusammenführt, verliert auch dort eine Marke.
    let (old, new) = (tags(smooth), tags(plain));
    let mut kept = tags(with);
    kept.retain(|t| !old.contains(t) || new.contains(t));
    assert_eq!(tags(&got), kept, "{what}: Marken");
    let turns = |s: &Solid| {
        let mut out: Vec<String> = s
            .faces
            .iter()
            .filter(|(_, f)| is_freeform(f))
            .map(|(_, f)| format!("{:?} {:?}", f.tag, f.surface))
            .collect();
        out.sort();
        out
    };
    assert!(turns(&got) == turns(with), "{what}: Gänge verändert");
    // Träger und Ränder jeder glatten Fläche wie am Körper ohne Gänge.
    // Wo die Gänge enden, hat schon der Ausgangskörper einen anderen Rand.
    let (before, turned) = (shapes(smooth, |_| true), shapes(with, |_| true));
    let away = |t: &FaceTag| {
        let name = format!("{}:{}", t.origin, t.role);
        let own = |all: &[Shape]| {
            all.iter()
                .filter(|s| s.0 == name)
                .cloned()
                .collect::<Vec<_>>()
        };
        own(&before) == own(&turned)
    };
    assert_eq!(shapes(&got, away), shapes(plain, away), "{what}: Ränder");
    for (_, f) in plain.faces.iter() {
        let Some((_, g)) = got.faces.iter().find(|(_, g)| g.tag == f.tag) else {
            continue;
        };
        if !is_freeform(g) {
            for he in std::iter::once(&f.outer)
                .chain(&f.inner)
                .flat_map(|lp| &lp.half_edges)
            {
                let e = &plain.edges[he.edge];
                let p = e.curve.point(0.7 * e.t0 + 0.3 * e.t1);
                assert!(
                    g.surface.implicit(p).abs() < 1e-6,
                    "{what}: {:?} gewandert",
                    f.tag
                );
            }
        }
    }
    got
}

// --- Bolzen: Kopf Ø 16 über einem Schaft mit Gängen M10 ---

/// Kopf von −10 bis 0, Schaft bis 20.
fn screw() -> Solid {
    union(&cylinder(8.0, -10.0, 10.0), &cylinder(M10[0], -5.0, 25.0))
}

fn cross_hole(z: f64) -> Solid {
    let drill = k().make_cylinder(1.5, 60.0).unwrap();
    let place =
        DMat4::from_translation(DVec3::new(-30.0, 0.0, z)) * DMat4::from_rotation_y(FRAC_PI_2);
    k().transform(&drill, &place).unwrap()
}

fn both_ways(what: &str, s: Solid, span: [f64; 2]) {
    let s = tagged(s);
    let f = form(M10);
    let with = threaded(&s, f, wall(&s, &f), span);
    for d in [-0.019, 0.1] {
        check(&format!("{what}, {d}"), &s, &with, 8.0, d);
    }
}

#[test]
fn head_of_a_threaded_bolt() {
    let (s, f) = (tagged(screw()), form(M10));
    for span in [[0.0, 20.0], [8.0, 20.0]] {
        let with = threaded(&s, f, wall(&s, &f), span);
        for d in [-0.019, 0.1] {
            let got = check(&format!("{span:?}, {d}"), &s, &with, 8.0, d);
            // Formel ohne den Kernel.
            let want = PI * 10.0 * (8.0 + d).powi(2)
                + area(&f) * (span[1] - span[0])
                + disc(f.crest) * span[0];
            assert_volume(&got, want, 1e-6);
        }
    }
}

#[test]
fn head_with_chamfers() {
    let at = |z: f64| move |p: DVec3| (p.z - z).abs() < 1e-9 && p.truncate().length() > 7.0;
    both_ways(
        "Fase unten",
        blend(&screw(), 1.0, true, at(-10.0)),
        [0.0, 20.0],
    );
    both_ways(
        "Fase am Schaft",
        blend(&screw(), 1.0, true, at(0.0)),
        [0.0, 20.0],
    );
}

#[test]
fn head_with_a_collar() {
    let below = union(&screw(), &cylinder(11.0, -13.0, 3.0));
    both_ways("Bund unten", below, [0.0, 20.0]);
    let above = union(&screw(), &cylinder(11.0, 0.0, 3.0));
    both_ways("Bund am Schaft", above, [2.0, 17.0]);
}

#[test]
fn head_with_a_cross_hole() {
    both_ways("Querloch", minus(&screw(), &cross_hole(-5.0)), [0.0, 20.0]);
    let slot = extrude_at(rect(5.0, -1.0, 12.0, 1.0), -11.0, 12.0);
    both_ways("Nut", minus(&screw(), &slot), [0.0, 20.0]);
}

#[test]
fn head_with_a_tapped_hole_inside() {
    let f = form(M10_INNER);
    let s = tagged(minus(
        &cylinder(8.0, 0.0, 15.0),
        &cylinder(f.crest, -1.0, 17.0),
    ));
    let with = threaded(&s, f, wall(&s, &f), [0.0, 15.0]);
    for d in [-0.019, 0.1] {
        check("Mutter", &s, &with, 8.0, d);
    }
}

// --- Platte mit Gewindeloch und zweitem Loch Ø 8,5 ---

const HOLE: f64 = 4.25;

fn drilled(second: &Solid) -> Solid {
    let block = extrude_at(rect(-10.0, -10.0, 30.0, 10.0), 0.0, 20.0);
    let one = minus(&block, &cylinder(M10_INNER[0], -1.0, 22.0));
    minus(&one, second)
}

fn hole_both_ways(what: &str, second: &Solid) {
    let (s, f) = (tagged(drilled(second)), form(M10_INNER));
    let with = threaded(&s, f, wall(&s, &f), [0.0, 20.0]);
    for d in [0.062, -0.1] {
        check(&format!("{what}, {d}"), &s, &with, HOLE, d);
    }
}

fn moved_to(s: &Solid, x: f64) -> Solid {
    k().transform(s, &DMat4::from_translation(DVec3::X * x))
        .unwrap()
}

#[test]
fn plain_hole_beside_a_tapped_hole() {
    let (s, f) = (
        tagged(drilled(&circle_at(18.0, 0.0, HOLE, -1.0, 22.0))),
        form(M10_INNER),
    );
    let with = threaded(&s, f, wall(&s, &f), [0.0, 20.0]);
    for r in [4.188, 4.35] {
        let got = check(&format!("Ø {}", 2.0 * r), &s, &with, HOLE, HOLE - r);
        assert_volume(&got, 20.0 * (800.0 - area(&f) - disc(r)), 1e-6);
    }
}

#[test]
fn countersunk_hole_beside_a_tapped_hole() {
    // Kegel 90° bis Ø 12.
    let sink = turned(&[
        (0.0, -1.0),
        (HOLE, -1.0),
        (HOLE, 18.25),
        (7.0, 21.0),
        (0.0, 21.0),
    ]);
    hole_both_ways("Senkung", &moved_to(&sink, 18.0));
    let bore = union(&cylinder(HOLE, -1.0, 22.0), &cylinder(7.0, 15.0, 6.0));
    hole_both_ways("Zylindersenkung", &moved_to(&bore, 18.0));
}

#[test]
fn blind_hole_beside_a_tapped_hole() {
    let tip = 8.0 - HOLE / 59f64.to_radians().tan();
    let drill = turned(&[(0.0, tip), (HOLE, 8.0), (HOLE, 21.0), (0.0, 21.0)]);
    hole_both_ways("Bohrgrund", &moved_to(&drill, 18.0));
}

#[test]
fn hole_with_a_cross_hole_beside_a_tapped_hole() {
    let cross = union(
        &moved_to(&cylinder(HOLE, -1.0, 22.0), 18.0),
        &circle_at(18.0, 0.0, 1.0, 5.0, 2.0),
    );
    let side = k().make_cylinder(1.5, 20.0).unwrap();
    let place =
        DMat4::from_translation(DVec3::new(18.0, 0.0, 10.0)) * DMat4::from_rotation_x(FRAC_PI_2);
    let cross = union(&cross, &k().transform(&side, &place).unwrap());
    hole_both_ways("Querloch", &cross);
}

// --- Mehrere Wände, Grenzen und Fehler ---

/// Beide Köpfe eines Schritts, die Gänge dazwischen.
#[test]
fn walls_on_both_sides_of_the_thread() {
    let s = union(&screw(), &cylinder(8.0, 20.0, 6.0));
    both_ways("zwei Köpfe", s, [0.0, 20.0]);
}

/// Wird die Wand gleich dick wie ihr Nachbar, verschmelzen beide wie ohne Gänge.
#[test]
fn wall_meets_its_neighbour() {
    let s = tagged(union(&screw(), &cylinder(8.1, -14.0, 4.0)));
    let f = form(M10);
    let with = threaded(&s, f, wall(&s, &f), [0.0, 20.0]);
    let plain = offset(&s, &cylinder_r(&s, 8.0), 0.1).unwrap();
    let got = resized(&with, &cylinder_r(&with, 8.0), 0.1).unwrap();
    assert_eq!((plain.len(), got.len()), (1, 1));
    assert_sound(&got[0], "gleich dick");
    assert_eq!(cylinder_r(&got[0], 8.1).len(), 1);
    let added = with.faces.len() - s.faces.len();
    assert_eq!(got[0].faces.len(), plain[0].faces.len() + added);
    assert_volume(
        &got[0],
        volume(&plain[0]) + volume(&with) - volume(&s),
        1e-6,
    );
}

/// Ohne Freiformflächen ist es derselbe Weg wie `edit_faces`.
#[test]
fn without_turns_nothing_changes() {
    let s = tagged(blend(&screw(), 1.0, true, |p| (p.z + 10.0).abs() < 1e-9));
    let walls = cylinder_r(&s, 8.0);
    let (a, b) = (
        offset(&s, &walls, 0.1).unwrap(),
        resized(&s, &walls, 0.1).unwrap(),
    );
    assert_eq!(format!("{a:?}"), format!("{b:?}"));
}

/// Der glatte Rest neben den Gängen gehört zu ihrer Wand.
#[test]
fn wall_next_to_the_turns_is_refused() {
    let (s, f) = (tagged(screw()), form(M10));
    let with = threaded(&s, f, wall(&s, &f), [8.0, 20.0]);
    let rest: Vec<_> = cylinder_r(&with, f.crest);
    let e = resized(&with, &rest, 0.1).unwrap_err();
    assert_eq!(
        e,
        FaceOpError::Unsupported(tr!("kernel-face-op-beside-freeform"))
    );
}

#[test]
fn cancelling_is_told_apart() {
    let (s, f) = (tagged(screw()), form(M10));
    let with = threaded(&s, f, wall(&s, &f), [0.0, 20.0]);
    let stop = AtomicBool::new(true);
    let walls = cylinder_r(&with, 8.0);
    let e = offset_walls(&with, &walls, 0.1, &Tolerance::default(), Some(&stop)).unwrap_err();
    assert_eq!(e, FaceOpError::Cancelled);
}

/// Ein zweites Gewinde an einer Wand mit Überstand: Auch dort geht der Kernel über die Wand.
#[test]
fn second_thread_on_an_oversized_wall() {
    let f = form(M10);
    let s = union(&cylinder(4.928, -20.0, 15.0), &screw());
    let first = insert_thread(
        &s,
        wall(&s, &f),
        &ThreadCut {
            form: f,
            start: 0.0,
            end: 20.0,
        },
        &Tolerance::default(),
        None,
    )
    .unwrap();
    let cut = ThreadCut {
        form: f,
        start: 0.0,
        end: 10.0,
    };
    let both = insert_thread(
        &first,
        cylinder_r(&first, 4.928)[0],
        &cut,
        &Tolerance::default(),
        None,
    );
    let both = both.unwrap_or_else(|e: ThreadFormError| panic!("{e}"));
    assert_sound(&both, "zweites Gewinde");
    assert_volume(&both, area(&f) * 30.0 + disc(8.0) * 10.0, 1e-6);
}

/// Eine geteilte Ebene am Kopf führt `edit_faces` zusammen; mit Gängen ist es nicht anders.
#[test]
fn split_faces_end_up_as_without_turns() {
    let s = screw();
    let under = faces_where(&s, |p, n| n.z < -0.9 && (p.z + 10.0).abs() < 1e-9);
    let plane = Frame::from_origin_normal(DVec3::ZERO, DVec3::X);
    let cutter = FaceCutter::Surface {
        cutter: Cutter::Plane(plane),
        extend: false,
    };
    let halves = split_faces(&s, &under, &[cutter], &Tolerance::default(), None);
    let s = tagged(halves.unwrap().solid);
    let f = form(M10);
    let with = threaded(&s, f, wall(&s, &f), [0.0, 20.0]);
    check("geteilt", &s, &with, 8.0, 0.1);
}

/// Das Rohr um das Loch schneidet durch Kugeln, neben ihrem Pol und um ihn herum.
fn beside_spheres(balls: &[(&str, f64, f64)], op: BoolOp) {
    let hole = circle_at(17.0, 0.0, HOLE, -1.0, 22.0);
    for (what, r, x) in balls {
        let ball = k().make_sphere(*r).unwrap();
        let place = DMat4::from_translation(DVec3::new(*x, 0.0, 20.0));
        let ball = k().transform(&ball, &place).unwrap();
        // Das Loch zuletzt: Es schneidet auch eine überstehende Kuppe an.
        let block = extrude_at(rect(-10.0, -10.0, 30.0, 10.0), 0.0, 20.0);
        let s = k().boolean(&block, &ball, op).unwrap();
        let s = minus(&minus(&s, &cylinder(M10_INNER[0], -1.0, 22.0)), &hole);
        let (s, f) = (tagged(s), form(M10_INNER));
        let with = threaded(&s, f, wall(&s, &f), [0.0, 20.0]);
        for d in [0.062, -0.1] {
            check(&format!("{what}, {d}"), &s, &with, HOLE, d);
        }
    }
}

#[test]
fn domes_beside_the_hole_stay_whole() {
    let balls = [("Kuppe", 4.0, 26.0), ("Kuppe, Pol am Rohr", 5.0, 23.0)];
    beside_spheres(&balls, BoolOp::Union);
}

#[test]
fn dents_beside_the_hole_stay_whole() {
    // In der zweiten läuft die Naht vom Pol im Rohr bis zum Rand außerhalb.
    let balls = [("Mulde", 3.5, 25.5), ("Mulde, Pol im Rohr", 1.7, 22.3)];
    beside_spheres(&balls, BoolOp::Difference);
}

/// Loch Ø 2`r` quer zum Loch bei x = 18, seine Achse `aside` daneben.
fn across(r: f64, aside: f64) -> Solid {
    let drill = k().make_cylinder(r, 30.0).unwrap();
    let place = DMat4::from_translation(DVec3::new(18.0 + aside, 15.0, 10.0))
        * DMat4::from_rotation_x(FRAC_PI_2);
    k().transform(&drill, &place).unwrap()
}

/// Zwei gewählte Löcher, die sich kreuzen, wandern zusammen.
fn crossing(aside: f64, distances: &[f64]) {
    let both = union(&circle_at(18.0, 0.0, 4.0, -1.0, 22.0), &across(4.0, aside));
    let (s, f) = (tagged(drilled(&both)), form(M10_INNER));
    let with = threaded(&s, f, wall(&s, &f), [0.0, 20.0]);
    for d in distances {
        check(&format!("Versatz {aside}, {d}"), &s, &with, 4.0, *d);
    }
}

#[test]
fn crossing_holes_move_together() {
    crossing(0.0, &[-0.1, 0.062]);
}

#[test]
fn holes_that_cross_off_centre_move_together() {
    crossing(0.3, &[-0.1, -0.4]);
}

/// Zwei Löcher, die sich erst beim Aufweiten treffen.
#[test]
fn holes_that_meet_while_growing() {
    let hole = circle_at(18.0, 0.0, 4.0, -1.0, 22.0);
    let near = union(&hole, &across(4.0, 8.05));
    let block = extrude_at(rect(-10.0, -10.0, 34.0, 10.0), 0.0, 20.0);
    let s = minus(&block, &cylinder(M10_INNER[0], -1.0, 22.0));
    let (s, f) = (tagged(minus(&s, &near)), form(M10_INNER));
    let with = threaded(&s, f, wall(&s, &f), [0.0, 20.0]);
    for d in [-0.02, -0.4] {
        check(&format!("{d}"), &s, &with, 4.0, d);
    }
}

/// Das große Loch verschluckt beim Aufweiten die Mitte des kleinen. Nacheinander versetzt, zerfiele
/// dessen Wand in zwei Stücke, bevor sie an der Reihe ist; beide müssen mitwandern.
#[test]
fn a_growing_hole_swallows_the_middle_of_another() {
    let block = extrude_at(rect(-10.0, -10.0, 34.0, 10.0), 0.0, 20.0);
    let s = minus(&block, &cylinder(M10_INNER[0], -1.0, 22.0));
    let s = minus(&s, &circle_at(18.0, 0.0, 5.0, -1.0, 22.0));
    let (s, f) = (tagged(minus(&s, &across(0.5, 5.6))), form(M10_INNER));
    let with = threaded(&s, f, wall(&s, &f), [0.0, 20.0]);
    let both = |s: &Solid| [cylinder_r(s, 5.0), cylinder_r(s, 0.5)].concat();
    let got = resized(&with, &both(&with), -1.5).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(got.len(), 1);
    assert_sound(&got[0], "verschluckt");
    // Sollwert: derselbe Körper, gleich mit den Zielmaßen gebaut.
    let want = minus(&block, &cylinder(M10_INNER[0], -1.0, 22.0));
    let want = minus(&want, &circle_at(18.0, 0.0, 6.5, -1.0, 22.0));
    let want = minus(&want, &across(2.0, 5.6));
    let want = volume(&want) + volume(&with) - volume(&s);
    let v = volume(&got[0]);
    assert!((v - want).abs() < 1e-6 * want, "{v} statt {want}");
    assert!(cylinder_r(&got[0], 0.5).is_empty());
}
