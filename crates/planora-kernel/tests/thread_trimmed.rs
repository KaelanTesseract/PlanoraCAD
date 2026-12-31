//! Gewinde an Wänden mit Querlöchern, Nuten und Abflachungen (TP 11 Etappe 3).
//! Volumen „Fusion“: gemessen in Fusion, Entwurf TP 11 §9.1. Die übrigen Sollwerte rechnet
//! [`removed`] ohne den Kernel aus.

mod face_common;
mod shell_common;
mod thread_common;

use face_common::{blend, circle_at, curved_slot, cylinder_r, faces_where};
use planora_i18n::tr;
use planora_kernel::boolean::{cancel_at_check_for_tests, checks_for_tests};
use planora_kernel::face_ops::{Cutter, FaceCutter, split_faces};
use planora_kernel::thread_form::{
    ThreadCut, ThreadForm, ThreadFormError, insert_thread, offset_walls,
};
use planora_kernel::*;
use planora_math::{DMat4, DVec2, DVec3, Frame, PI, TAU, Tolerance};
use shell_common::{extrude_at, k, minus, rect, union, volume};
use std::f64::consts::FRAC_PI_2;
use std::sync::atomic::AtomicBool;
use std::time::Instant;
use thread_common::*;

/// Aussparung: Werkzeug und dieselbe Form als Formel.
struct Cutout {
    tool: Solid,
    contains: Box<dyn Fn(DVec3) -> bool>,
}

/// Rundes Loch quer zur Achse: um `x` gekippt, um die Achse gedreht, `aside` neben der Achse.
fn cross_hole(r: f64, z: f64, turn: f64, tilt: f64, aside: f64) -> Cutout {
    let length = 80.0;
    let place = DMat4::from_rotation_z(turn)
        * DMat4::from_translation(DVec3::new(0.0, aside, z))
        * DMat4::from_rotation_y(FRAC_PI_2 + tilt)
        * DMat4::from_translation(DVec3::new(0.0, 0.0, -0.5 * length));
    let tool = k().make_cylinder(r, length).unwrap();
    let back = place.inverse();
    Cutout {
        tool: k().transform(&tool, &place).unwrap(),
        contains: Box::new(move |p| {
            let q = back.transform_point3(p);
            q.x.hypot(q.y) < r && q.z > 0.0 && q.z < length
        }),
    }
}

/// Quader von `lo` bis `hi`, um die Achse gedreht.
fn slot(lo: [f64; 3], hi: [f64; 3], turn: f64) -> Cutout {
    let block = extrude_at(rect(lo[0], lo[1], hi[0], hi[1]), lo[2], hi[2] - lo[2]);
    let place = DMat4::from_rotation_z(turn);
    let back = place.inverse();
    let (lo, hi) = (DVec3::from_array(lo), DVec3::from_array(hi));
    Cutout {
        tool: k().transform(&block, &place).unwrap(),
        contains: Box::new(move |p| {
            let q = back.transform_point3(p);
            q.cmpgt(lo).all() && q.cmplt(hi).all()
        }),
    }
}

/// Leerer Raum, den es im Körper schon gibt, gesehen von einer Wand um `center`.
fn void(center: DVec3, empty: impl Fn(DVec3) -> bool + 'static) -> Cutout {
    Cutout {
        tool: Solid::default(),
        contains: Box::new(move |p| empty(p + center)),
    }
}

fn with(s: &Solid, cutouts: &[Cutout]) -> Solid {
    cutouts.iter().fold(s.clone(), |s, c| minus(&s, &c.tool))
}

/// Inhalt der Nut von `start` bis `end`, der nicht schon in einer Aussparung liegt. Die Wand
/// beginnt in der Höhe `low`. Nur aus den Formeln des Gewindes, ohne den Kernel.
fn removed(f: &ThreadForm, low: f64, [start, end]: [f64; 2], cutouts: &[Cutout]) -> f64 {
    let (rings, around) = (24, 720);
    let layers = ((end - start) / f.pitch * 48.0).ceil() as u32;
    let dr = (f.root - f.crest).abs() / f64::from(rings);
    let dz = (end - start) / f64::from(layers);
    let hand = if f.right_handed { 1.0 } else { -1.0 };
    let mut sum = 0.0;
    for layer in 0..layers {
        let up = start + (f64::from(layer) + 0.5) * dz;
        // Die Mitte der Nut liegt unten auf −Y (Fusion, T-D5).
        let middle = -FRAC_PI_2 + hand * TAU * up / f.pitch;
        for ring in 0..rings {
            let r = f.crest.min(f.root) + (f64::from(ring) + 0.5) * dr;
            let half = PI - f.half_width(r);
            let step = 2.0 * half / f64::from(around);
            let free = (0..around)
                .map(|i| middle - half + (f64::from(i) + 0.5) * step)
                .map(|a| DVec3::new(r * a.cos(), r * a.sin(), low + up))
                .filter(|p| !cutouts.iter().any(|c| (c.contains)(*p)))
                .count();
            sum += free as f64 * r * step * dr * dz;
        }
    }
    sum
}

/// Stücke der Wand mit dem Radius der Spitze.
fn walls(s: &Solid, f: &ThreadForm) -> Vec<Id<Face>> {
    cylinder_r(s, f.crest)
}

fn insert_at(
    s: &Solid,
    wall: Id<Face>,
    f: ThreadForm,
    [start, end]: [f64; 2],
) -> Result<Solid, ThreadFormError> {
    let cut = ThreadCut {
        form: f,
        start,
        end,
    };
    insert_thread(s, wall, &cut, &Tolerance::default(), None)
}

fn threaded(s: &Solid, f: ThreadForm, span: [f64; 2]) -> Solid {
    let t = insert_at(s, walls(s, &f)[0], f, span).unwrap_or_else(|e| panic!("{e} ({e:?})"));
    assert_sound(&t, "Gewinde");
    t
}

/// Setzt das Gewinde in `s` mit den Aussparungen ein und vergleicht das Volumen mit der Rechnung.
fn check(s: &Solid, cutouts: &[Cutout], f: ThreadForm, low: f64, span: [f64; 2]) -> Solid {
    let s = with(s, cutouts);
    let t = threaded(&s, f, span);
    assert_volume(&t, volume(&s) - removed(&f, low, span, cutouts), 2e-5);
    t
}

fn left(f: ThreadForm) -> ThreadForm {
    ThreadForm {
        right_handed: false,
        ..f
    }
}

// --- Sollwerte aus Fusion ---

#[test]
fn cross_hole_through_the_bolt() {
    let cutouts = [cross_hole(1.5, 15.0, 0.0, 0.0, 0.0)];
    let t = check(&bolt(30.0), &cutouts, form(M10), 0.0, [0.0, 30.0]);
    assert_volume(&t, 1835.041, 5e-4);
    assert_ends(&t, &[]);
}

#[test]
fn groove_along_the_bolt() {
    let cutouts = [slot([3.5, -1.0, -1.0], [9.0, 1.0, 31.0], 0.0)];
    let t = check(&bolt(30.0), &cutouts, form(M10), 0.0, [0.0, 30.0]);
    assert_volume(&t, 1841.165, 5e-4);
    assert_ends(&t, &[]);
}

// --- Aussparungen ---

#[test]
fn cross_hole_through_a_tapped_hole() {
    let cutouts = [cross_hole(1.5, 6.0, 0.4, 0.0, 0.7)];
    check(&plate(12.0), &cutouts, form(M10_INNER), 0.0, [0.0, 12.0]);
    check(
        &plate(12.0),
        &cutouts,
        left(form(M10_INNER)),
        0.0,
        [0.0, 12.0],
    );
}

/// Gewindeloch, das in eine Bohrung quer dazu mündet (Madenschraube im Stellring): Die Wand endet dort auf
/// einer Sattellinie. Wie in Fusion gemessen (T-B9), hört die Nut in der Höhe ihrer tiefsten Stelle auf,
/// auch wenn die Bohrung weiter ist als der Grund des Gewindes.
#[test]
fn tapped_hole_into_a_bore() {
    let f = form(M10_INNER);
    let high = 14.0;
    for (r, aside) in [(5.0, 0.0), (6.5, 0.0), (6.5, 0.7), (9.0, 0.7)] {
        let block = extrude_at(rect(-12.0, -12.0, 12.0, 12.0), -12.0, 12.0 + high);
        let block = minus(&block, &cylinder(f.crest, 0.0, high + 1.0));
        let bore = [cross_hole(r, 0.0, 0.0, 0.0, aside)];
        let s = with(&block, &bore);
        let low = (r.powi(2) - (aside + f.crest).powi(2)).sqrt();
        let t = threaded(&s, f, [0.0, high - low]);
        let groove = removed(&f, low, [0.0, high - low], &bore);
        assert_volume(&t, volume(&s) - groove, 2e-5);
    }
}

/// Unter dem Gewinde liegt eine flache Senkung, dann hört die Platte auf: Die Nut endet an der Wand und läuft
/// nicht durch die Senkung ins Freie wie in eine Bohrung quer dazu.
#[test]
fn thread_above_a_countersink_ends_at_the_wall() {
    let f = form(M10_INNER);
    // Die Wand steht noch über Maß; so rückt der Schritt sie erst weg.
    let (r, high) = (f.crest - 0.04, 10.0);
    let hole = turned(&[
        (0.0, -1.0),
        (r + 0.5, -1.0),
        (r, 0.0),
        (r, high + 1.0),
        (0.0, high + 1.0),
    ]);
    let block = extrude_at(rect(-12.0, -12.0, 12.0, 12.0), -0.6, high + 0.6);
    let s = minus(&block, &hole);
    let cutouts = [cross_hole(1.2, 5.0, 0.4, 0.0, 0.5)];
    let s = with(&s, &cutouts);
    let t = insert_at(&s, cylinder_r(&s, r)[0], f, [0.0, high]).unwrap();
    assert_sound(&t, "Gewinde");
    // Mit der Wand auf Maß beginnt die Senkung 0,08 mm tiefer.
    assert_ends(&t, &[(-0.08, 1.0)]);
}

#[test]
fn groove_over_a_part_of_the_length() {
    let cutouts = [slot([3.5, -1.0, 4.0], [9.0, 1.0, 9.0], 1.1)];
    check(&bolt(12.0), &cutouts, left(form(M10)), 0.0, [0.0, 12.0]);
    // Der Nutgrund liegt im Raum des Gewindes.
    let shallow = [slot([4.5, -1.0, 4.0], [9.0, 1.0, 9.0], 1.1)];
    check(&bolt(12.0), &shallow, form(M10), 0.0, [0.0, 12.0]);
    let inner = [slot([0.0, -1.0, 4.0], [5.5, 1.0, 9.0], 1.1)];
    check(&plate(12.0), &inner, form(M10_INNER), 0.0, [0.0, 12.0]);
}

#[test]
fn two_cross_holes() {
    let cutouts = [
        cross_hole(1.2, 3.5, 0.3, 0.2, 0.5),
        cross_hole(0.8, 8.0, 1.9, -0.3, -1.0),
    ];
    check(&bolt(12.0), &cutouts, form(M10), 0.0, [0.0, 12.0]);
    check(&plate(12.0), &cutouts, form(M10_INNER), 0.0, [0.0, 12.0]);
}

#[test]
fn bolt_without_one_half() {
    let cutouts = [slot([0.2, -9.0, -1.0], [9.0, 9.0, 13.0], 0.6)];
    check(&bolt(12.0), &cutouts, form(M10), 0.0, [0.0, 12.0]);
}

/// Schräg abgeschnitten: Das obere Ende der Wand ist nur ein Punkt.
#[test]
fn slanted_end() {
    let f = form(M10);
    let block = extrude_at(rect(-50.0, -50.0, 50.0, 50.0), 0.0, 50.0);
    let place = DMat4::from_translation(DVec3::new(0.0, 0.0, 12.0)) * DMat4::from_rotation_x(0.3);
    let back = place.inverse();
    let cutouts = [Cutout {
        tool: k().transform(&block, &place).unwrap(),
        contains: Box::new(move |p| back.transform_point3(p).z > 0.0),
    }];
    check(&bolt(15.0), &cutouts, f, 0.0, [0.0, 11.5]);
}

// --- Enden ---

/// Kopf unten, Fase oben, Gewinde auf ganzer Länge und auf einem Teil.
#[test]
fn head_and_chamfer_stay_as_they_are() {
    let f = form(M10);
    let s = turned(&[
        (0.0, 0.0),
        (8.0, 0.0),
        (8.0, 5.0),
        (4.925, 5.0),
        (4.925, 15.0),
        (3.925, 16.0),
        (0.0, 16.0),
    ]);
    let cutouts = [cross_hole(1.2, 10.0, 0.3, 0.0, 0.0)];
    let t = check(&s, &cutouts, f, 5.0, [0.0, 10.0]);
    assert_ends(&t, &[(15.0, -1.0)]);
    // Wie ohne Querloch: Am Kopf setzt keine eigene Fläche an.
    assert_eq!(faces_where(&t, |p, _| (p.z - 5.0).abs() < 1e-9).len(), 1);
    let t = check(&s, &cutouts, f, 5.0, [2.0, 8.0]);
    assert_ends(&t, &[(7.0, 1.0), (13.0, -1.0)]);
}

/// Sackloch mit Bohrkegel und Senkung: Unter dem Gewinde bleibt ein glatter Rest.
#[test]
fn blind_hole_with_a_drill_point() {
    let f = form(M10_INNER);
    let hole = turned(&[
        (0.0, 4.5),
        (4.263, 7.0),
        (4.263, 19.0),
        (6.263, 21.0),
        (0.0, 21.0),
    ]);
    let s = minus(
        &extrude_at(rect(-10.0, -10.0, 10.0, 10.0), 0.0, 20.0),
        &hole,
    );
    let cutouts = [cross_hole(1.2, 14.0, 0.3, 0.0, 0.0)];
    let t = check(&s, &cutouts, f, 7.0, [2.5, 12.0]);
    assert_ends(&t, &[(9.5, 1.0), (19.0, -1.0)]);
}

/// Die Nut reicht über die Senkung hinaus. Ihre Kanten sind danach nicht zusätzlich geteilt.
#[test]
fn groove_through_a_counterbore() {
    let bore = turned(&[(0.0, 8.0), (6.0, 8.0), (6.0, 13.0), (0.0, 13.0)]);
    let s = minus(&plate(12.0), &bore);
    let cutouts = [slot([3.0, -4.0, -1.0], [8.0, 4.0, 13.0], 0.0)];
    let t = check(&s, &cutouts, form(M10_INNER), 0.0, [0.0, 8.0]);
    let corners = |s: &Solid| {
        let far = s.vertices.iter().filter(|(_, v)| v.point.x > 7.9);
        far.count()
    };
    assert_eq!(corners(&t), corners(&with(&s, &cutouts)));
}

/// Der Gang liegt an der ganzen Wand so wie ohne Aussparung.
#[test]
fn thread_keeps_its_place() {
    // Abweichung der Schraubenkanten vom Gewinde aus der Formel.
    let off = |t: &Solid, f: &ThreadForm, low: f64| -> (f64, usize) {
        let internal = f.crest < f.root;
        let hand = if f.right_handed { 1.0 } else { -1.0 };
        let mut worst = (0.0_f64, 0);
        for (_, e) in t.edges.iter() {
            if !matches!(e.curve, Curve::Nurbs(_)) {
                continue;
            }
            let at = |i: f64| e.curve.point(e.t0 + (e.t1 - e.t0) * i / 4.0);
            for r in [f.crest, f.root] {
                let on = |p: DVec3| (p.truncate().length() - r).abs() < 1e-5;
                // Nur Schraubenlinien, keine Schnitte mit dem Loch.
                if !(0..=4).all(|i| on(at(f64::from(i)))) || (at(0.0).z - at(4.0).z).abs() < 1e-3 {
                    continue;
                }
                let p = at(2.0);
                let half = if internal {
                    PI - f.half_width(r)
                } else {
                    f.half_width(r)
                };
                // Unten liegt außen die Spitze auf +Y, innen die Nut auf −Y.
                let base = if internal { -FRAC_PI_2 } else { FRAC_PI_2 };
                let turn = p.y.atan2(p.x) - base - hand * TAU * (p.z - low) / f.pitch;
                let turn = (turn + PI).rem_euclid(TAU) - PI;
                // Das Querloch geht ganz durch.
                let near_hole = p.distance(DVec3::new(0.0, r * p.y.signum(), low + 6.0)) < 0.5;
                if !near_hole {
                    worst = (worst.0.max((turn.abs() - half).abs() * r), worst.1 + 1);
                }
            }
        }
        worst
    };
    let head = union(&cylinder(8.0, 0.0, 5.0), &bolt(17.0));
    for (s, f, low) in [(head, form(M10), 5.0), (plate(12.0), form(M10_INNER), 0.0)] {
        let tiny = with(&s, &[cross_hole(0.1, low + 6.0, FRAC_PI_2, 0.0, 0.0)]);
        for f in [f, left(f)] {
            for span in [[0.0, 12.0], [2.2, 12.0], [0.0, 9.7]] {
                for body in [&s, &tiny] {
                    let t = insert_at(body, walls(body, &f)[0], f, span).unwrap();
                    let (distance, count) = off(&t, &f, low);
                    assert!(count > 40, "{count} Schraubenlinien");
                    assert!(distance < 2e-5, "{f:?} {span:?}: {distance}");
                }
            }
        }
    }
}

#[test]
fn moved_and_mirrored_bodies() {
    let f = form(M10);
    let cutouts = [cross_hole(1.5, 5.0, 0.3, 0.2, 0.0)];
    let s = with(&bolt(12.0), &cutouts);
    let span = [0.0, 8.0];
    let want = volume(&s) - removed(&f, 0.0, span, &cutouts);
    let place = DMat4::from_translation(DVec3::new(30.0, -7.0, 12.0))
        * DMat4::from_rotation_x(2.1)
        * DMat4::from_rotation_z(0.4);
    assert_volume(
        &threaded(&k().transform(&s, &place).unwrap(), f, span),
        want,
        2e-5,
    );
    let mirror = DMat4::from_scale(DVec3::new(1.0, -1.0, 1.0));
    threaded(&k().transform(&s, &mirror).unwrap(), f, span);
}

// --- Stücke der Wand ---

/// Zwei Nuten teilen die Wand in zwei Flächen; jede davon steht für die ganze.
#[test]
fn every_piece_of_the_wall_gets_the_thread() {
    let f = form(M10);
    let cutouts = [
        slot([3.5, -1.0, -1.0], [9.0, 1.0, 11.0], 0.2),
        slot([3.5, -1.0, -1.0], [9.0, 1.0, 11.0], 2.7),
    ];
    let s = with(&bolt(10.0), &cutouts);
    let pieces = walls(&s, &f);
    assert_eq!(pieces.len(), 2);
    let want = volume(&s) - removed(&f, 0.0, [0.0, 10.0], &cutouts);
    for piece in pieces {
        let t = insert_at(&s, piece, f, [0.0, 10.0]).unwrap();
        assert_sound(&t, "Stück der Wand");
        assert_volume(&t, want, 2e-5);
    }
}

/// Ein Freistich trennt zwei Wände; nur die gewählte bekommt das Gewinde.
#[test]
fn walls_above_each_other_are_separate() {
    let f = form(M10);
    let s = turned(&[
        (0.0, 0.0),
        (4.925, 0.0),
        (4.925, 9.0),
        (3.5, 9.0),
        (3.5, 12.0),
        (4.925, 12.0),
        (4.925, 21.0),
        (0.0, 21.0),
    ]);
    let cutouts = [cross_hole(1.2, 16.5, 0.3, 0.0, 0.0)];
    let s = with(&s, &cutouts);
    let upper = faces_where(&s, |p, _| {
        p.z > 12.0 && (p.truncate().length() - f.crest).abs() < 1e-6
    });
    assert_eq!(upper.len(), 1);
    let t = insert_at(&s, upper[0], f, [0.0, 9.0]).unwrap();
    assert_sound(&t, "obere Wand");
    let want = volume(&s) - removed(&f, 12.0, [0.0, 9.0], &cutouts);
    assert_volume(&t, want, 2e-5);
    // Die untere ist noch glatt.
    assert_eq!(faces_where(&t, |p, _| p.z > 0.1 && p.z < 8.9).len(), 1);
}

/// Neben einem fertigen Gewinde: Dessen Freiformflächen stören nicht.
#[test]
fn second_tapped_hole_in_a_plate() {
    let f = form(M10_INNER);
    let block = extrude_at(rect(-8.0, -8.0, 24.0, 8.0), 0.0, 10.0);
    let s = minus(&block, &cylinder(4.263, -1.0, 12.0));
    let s = minus(&s, &circle_at(16.0, 0.0, 4.263, -1.0, 12.0));
    let cutouts = [slot([0.0, -1.0, 4.0], [5.5, 1.0, 7.0], 2.0)];
    let s = with(&s, &cutouts);
    let at = |s: &Solid, x: f64| {
        faces_where(s, |p, _| {
            ((p - DVec3::X * x).truncate().length() - f.crest).abs() < 1e-6
        })[0]
    };
    let first = insert_at(&s, at(&s, 16.0), f, [0.0, 10.0]).unwrap();
    let both = insert_at(&first, at(&first, 0.0), f, [0.0, 10.0]).unwrap();
    assert_sound(&both, "zweites Gewinde");
    let span = [0.0, 10.0];
    let want = volume(&s) - removed(&f, 0.0, span, &[]) - removed(&f, 0.0, span, &cutouts);
    assert_volume(&both, want, 2e-5);
}

// --- Marken ---

#[test]
fn tags_are_kept() {
    let tag = |role: &str| {
        Some(FaceTag {
            origin: 7,
            role: role.to_owned(),
        })
    };
    let cutouts = || [cross_hole(1.2, 6.0, 0.3, 0.0, 0.0)];
    for (s, f) in [
        (with(&bolt(12.0), &cutouts()), form(M10)),
        (with(&plate(12.0), &cutouts()), form(M10_INNER)),
    ] {
        let mut s = s;
        let wall = walls(&s, &f)[0];
        let hole = cylinder_r(&s, 1.2);
        for id in s.faces.iter().map(|(id, _)| id).collect::<Vec<_>>() {
            let role = match id {
                id if id == wall => "wand",
                id if hole.contains(&id) => "loch",
                _ => "sonst",
            };
            s.faces[id].tag = tag(role);
        }
        let t = threaded(&s, f, [2.0, 12.0]);
        let count = |role: &str| faces_with_role(&t, role).len();
        assert_eq!(count("loch"), hole.len());
        assert_eq!(count("sonst"), s.faces.len() - hole.len() - 1);
        assert_eq!(count("gewinde:ende"), 1);
        for role in [
            "wand",
            "gewinde:grund",
            "gewinde:flanke-a",
            "gewinde:flanke-b",
        ] {
            assert!(count(role) >= 12, "{role}: {}", count(role));
        }
        for face in faces_with_role(&t, "wand") {
            assert_eq!(face.tag, tag("wand"));
            let on_wall = matches!(face.surface, Surface::Cylinder { radius, .. }
                if (radius - f.crest).abs() < 1e-9);
            assert!(on_wall, "{:?}", face.surface);
        }
        let named = ["wand", "loch", "sonst"].map(count).iter().sum::<usize>()
            + faces_with_role(&t, "gewinde:grund").len()
            + faces_with_role(&t, "gewinde:flanke-a").len()
            + faces_with_role(&t, "gewinde:flanke-b").len()
            + 1;
        assert_eq!(named, t.faces.len());
    }
}

// --- Material vor der Wand ---

fn block(lo: [f64; 3], hi: [f64; 3]) -> Solid {
    slot(lo, hi, 0.0).tool
}

/// Block 30 × 30 × 12 mit Loch für M10, dazu Material aus `extra`.
fn block_with(extra: &Solid) -> Solid {
    let hole = cylinder(M10_INNER[0], -1.0, 14.0);
    let s = minus(&block([-15.0, -15.0, 0.0], [15.0, 15.0, 12.0]), &hole);
    union(&s, extra)
}

/// Sackloch 12 tief mit einer Nut an der Wand.
fn grooved_blind_hole() -> (Solid, [Cutout; 1]) {
    let hole = cylinder(M10_INNER[0], 0.0, 13.0);
    let s = minus(&block([-15.0, -15.0, -5.0], [15.0, 15.0, 12.0]), &hole);
    (s, [slot([3.0, -0.5, 0.0], [6.0, 0.5, 13.0], 0.0)])
}

/// Unterschied der Volumen innerhalb von `tool`.
fn changed_near(a: &Solid, b: &Solid, tool: &Solid) -> f64 {
    let part = |s: &Solid| volume(&k().boolean(s, tool, BoolOp::Intersection).unwrap());
    (part(a) - part(b)).abs()
}

#[test]
fn pins_in_the_hole_stay() {
    let f = form(M10_INNER);
    let (s, cutouts) = grooved_blind_hole();
    let grooved = with(&s, &cutouts);
    let want = volume(&grooved) - removed(&f, 0.0, [0.0, 12.0], &cutouts);
    let pin = cylinder(1.5, 0.0, 12.0);
    let t = threaded(&union(&grooved, &pin), f, [0.0, 12.0]);
    assert_volume(&t, want + 12.0 * disc(1.5), 2e-5);
    assert_volume(&t, 14566.1741, 5e-4);
    // Ein loser Stift, auch wenn er aus dem Loch ragt oder dicht an der Wand steht.
    for (r, z, h) in [(1.5, 2.0, 6.0), (1.5, 3.0, 20.0), (4.0, 2.0, 6.0)] {
        // Der dicke Stift stieße in der Nut an nichts.
        let t = threaded(&union(&grooved, &cylinder(r, z, h)), f, [0.0, 12.0]);
        assert_volume(&t, want + h * disc(r), 2e-5);
        let pin = cylinder(r + 0.05, z - 0.5, h + 1.0);
        assert!(changed_near(&t, &union(&grooved, &cylinder(r, z, h)), &pin) < 1e-6);
    }
    // Ein Pilzkopf dicht über dem Loch.
    let head = turned(&[
        (0.0, 6.0),
        (1.5, 6.0),
        (1.5, 12.2),
        (4.5, 12.2),
        (4.5, 14.0),
        (0.0, 14.0),
    ]);
    let t = threaded(&union(&grooved, &head), f, [0.0, 12.0]);
    assert_volume(&t, want + volume(&head), 2e-5);
}

/// Körper mit Material, das von der Wand vorsteht.
fn protrusions() -> Vec<(&'static str, Solid, ThreadForm, f64)> {
    let inner = |lo: [f64; 3], hi| (block_with(&block(lo, hi)), form(M10_INNER), 12.0);
    let outer = |x: f64| {
        let nose = block([4.0, -0.5, 4.0], [x, 0.5, 7.0]);
        (union(&cylinder(5.0, 0.0, 10.0), &nose), form(M10), 10.0)
    };
    [
        ("D-Loch", inner([3.0, -4.0, 0.0], [6.0, 4.0, 12.0])),
        ("Feder", inner([3.0, -0.5, 0.0], [6.0, 0.5, 12.0])),
        ("Nase innen", inner([3.0, -0.5, 4.0], [6.0, 0.5, 7.0])),
        ("Nase außen", outer(6.0)),
        ("flache Nase außen", outer(5.1)),
        ("sehr flache Nase außen", outer(5.001)),
    ]
    .into_iter()
    .map(|(what, (s, f, length))| (what, s, f, length))
    .collect()
}

#[test]
fn a_thread_runs_on_below_protruding_material() {
    // Aus Fusion, vorher und nachher; die letzte Nase ist nicht gemessen.
    let volumes = [
        (10178.1707, 10061.385),
        (10129.9261, 10013.140),
        (10118.6473, 10001.861),
        (788.4232, 635.760),
        (785.7232, 633.060),
    ];
    for (i, (what, s, f, length)) in protrusions().into_iter().enumerate() {
        let wall = wall_nearest(&s, &f);
        let t = insert_at(&s, wall, f, [0.0, length]).unwrap_or_else(|e| panic!("{what}: {e:?}"));
        assert_sound(&t, what);
        let Some((before, after)) = volumes.get(i) else {
            continue;
        };
        assert_volume(&s, *before, 1e-5);
        let got = volume(&t);
        assert!((got - after).abs() < 0.03, "{what}: {got} statt {after}");
    }
}

/// Zylinderfläche um die Achse, deren Radius der Spitze am nächsten liegt.
fn wall_nearest(s: &Solid, f: &ThreadForm) -> Id<Face> {
    let off = |face: &Face| match face.surface {
        Surface::Cylinder { radius, frame } if frame.z.z.abs() > 0.999 => (radius - f.crest).abs(),
        _ => f64::INFINITY,
    };
    s.faces
        .iter()
        .min_by(|a, b| off(a.1).total_cmp(&off(b.1)))
        .unwrap()
        .0
}

/// Dieselben Nasen neben dem Gewinde: Es gelingt, die Nase bleibt.
#[test]
fn material_beside_the_thread_stays() {
    for (what, s, f, _) in protrusions().into_iter().skip(2) {
        let inner = f.crest < f.root;
        let whole = if inner { 12.0 } else { 10.0 };
        for span in [[0.0, 3.5], [7.8, whole]] {
            let wall = wall_nearest(&s, &f);
            let t = insert_at(&s, wall, f, span).unwrap_or_else(|e| panic!("{what}: {e}"));
            assert_sound(&t, what);
            // Außen kommt der Schaft überall auf Maß, unter der Nase nicht.
            let shaft = if inner {
                0.0
            } else {
                let half =
                    |r: f64| 0.5_f64.mul_add((r * r - 0.25).sqrt(), r * r * (0.5 / r).asin());
                let under = half(5.0) - half(f.crest);
                whole * (disc(5.0) - disc(f.crest)) - 3.0 * under
            };
            let want = volume(&s) - shaft - removed(&f, 0.0, span, &[]);
            assert_volume(&t, want, 2e-5);
            let around = if inner {
                block([2.0, -0.6, 3.9], [4.26, 0.6, 7.1])
            } else {
                block([5.0, -0.6, 3.9], [7.0, 0.6, 7.1])
            };
            assert!(changed_near(&t, &s, &around) < 1e-3, "{what} {span:?}");
        }
    }
}

/// Dasselbe, wenn zugleich eine Aussparung durch Gewinde und glatten Rest läuft.
#[test]
fn material_beside_the_thread_stays_next_to_a_cutout() {
    let f = form(M10);
    let s = with(
        &cylinder(f.crest, 0.0, 12.0),
        &[slot([3.5, -20.0, -1.0], [20.0, 20.0, 13.0], 0.0)],
    );
    for (nose, span) in [([7.6, 10.0], [0.0, 7.5]), ([2.0, 4.4], [4.5, 12.0])] {
        let nose = block([-6.0, -0.5, nose[0]], [-4.0, 0.5, nose[1]]);
        let with_nose = union(&s, &nose);
        let wall = |s: &Solid| cylinder_r(s, f.crest)[0];
        let t = insert_at(&with_nose, wall(&with_nose), f, span).unwrap();
        assert_sound(&t, "Nase und Abflachung");
        let plain = insert_at(&s, wall(&s), f, span).unwrap();
        let want = volume(&plain) + volume(&with_nose) - volume(&s);
        assert_volume(&t, want, 1e-5);
    }
    // Schließt die Nase genau an, kommt ein verständlicher Grund.
    let s = union(&s, &block([-6.0, -0.5, 7.5], [-4.0, 0.5, 10.0]));
    let t = insert_at(&s, cylinder_r(&s, f.crest)[0], f, [0.0, 7.5]);
    assert_eq!(reason(t), tr!("kernel-thread-cutout-next"));
}

// --- Werte aus Fusion ---

/// Bolzen Ø 10, 10 lang, mit einer 2 breiten Nut; `edges` bearbeitet ihre Längskanten.
fn grooved_bolt(edges: impl Fn(Solid) -> Solid) -> Solid {
    edges(with(
        &cylinder(5.0, 0.0, 10.0),
        &[slot([3.0, -1.0, -1.0], [6.0, 1.0, 11.0], 0.0)],
    ))
}

#[test]
fn groove_with_sharp_rounded_or_chamfered_edges() {
    let f = form(M10);
    let long = |p: DVec3| (p.truncate().length() - 5.0).abs() < 1e-9 && p.z > 0.1 && p.z < 9.9;
    let thread = |s: &Solid, before: f64, after: f64| {
        assert_volume(s, before, 1e-5);
        let t = insert_at(s, cylinder_r(s, 5.0)[0], f, [0.0, 10.0]).unwrap();
        assert_sound(&t, "Nut");
        assert_volume(&t, after, 5e-4);
        assert!(cylinder_r(&t, 5.0).is_empty());
        volume(&t)
    };
    let sharp = thread(&grooved_bolt(|s| s), 746.0689, 604.0533);
    let round = |s: Solid| blend(&s, 0.3, false, long);
    let round = thread(&grooved_bolt(round), 745.3852, 603.8941);
    let chamfer = |s: Solid| blend(&s, 0.3, true, long);
    let chamfer = thread(&grooved_bolt(chamfer), 745.1839, 603.8426);
    // Der Schnitt kürzt die Kante um den Überstand (0,075). Fusion kommt auf 0,159 und 0,211, schiebt
    // sie also wohl mit der Wand mit. Die Sollwerte hier sind für den Schnitt von Hand gerechnet.
    assert!((sharp - round - 0.0643).abs() < 0.01, "{}", sharp - round);
    assert!(
        (sharp - chamfer - 0.0993).abs() < 0.01,
        "{}",
        sharp - chamfer
    );
}

/// Je größer das Gewinde, desto kleiner der Anteil des Überstands am Radius.
#[test]
fn rounded_groove_with_a_small_surplus() {
    for (what, r, crest, depth, pitch) in [
        ("M20x1", 10.0, 9.942, 0.57, 1.0),
        ("M30x3,5", 15.0, 14.867, 1.99, 3.5),
        ("M64x6", 32.0, 31.81, 3.41, 6.0),
    ] {
        let f = form([crest, crest - depth, crest - 0.5 * depth, pitch]);
        let h = 3.3 * pitch;
        let cut = [slot(
            [0.6 * r, -0.2 * r, -1.0],
            [1.2 * r, 0.2 * r, h + 1.0],
            0.0,
        )];
        let long =
            |p: DVec3| (p.truncate().length() - r).abs() < 1e-9 && p.z > 0.01 * h && p.z < 0.99 * h;
        let sharp = with(&cylinder(r, 0.0, h), &cut);
        let on_size = with(&cylinder(crest, 0.0, h), &cut);
        let want =
            volume(&insert_at(&on_size, cylinder_r(&on_size, crest)[0], f, [0.0, h]).unwrap());
        for chamfer in [false, true] {
            let s = blend(&sharp, 0.06 * r, chamfer, long);
            let t = insert_at(&s, cylinder_r(&s, r)[0], f, [0.0, h])
                .unwrap_or_else(|e| panic!("{what} Fase {chamfer}: {e:?}"));
            assert_sound(&t, what);
            assert!(cylinder_r(&t, r).is_empty());
            // Die Kante nimmt höchstens das weg, was sie am glatten Bolzen wegnimmt.
            let (edge, lost) = (volume(&sharp) - volume(&s), want - volume(&t));
            assert!(
                lost > 0.0 && lost < edge,
                "{what} Fase {chamfer}: {lost} von {edge}"
            );
        }
    }
}

/// Zwei Arme: Alle Stücke der Wand bekommen das Gewinde, wie in Fusion mit beiden gewählt.
#[test]
fn two_arms() {
    let f = form(M10);
    let plate = block([-15.0, -15.0, -5.0], [15.0, 15.0, 0.0]);
    let s = union(&plate, &cylinder(5.0, 0.0, 10.0));
    let s = minus(&s, &block([-1.0, -9.0, 0.0], [1.0, 9.0, 11.0]));
    assert_volume(&s, 5086.7396, 1e-6);
    let arms = cylinder_r(&s, 5.0);
    assert_eq!(arms.len(), 2);
    for arm in arms {
        let t = insert_at(&s, arm, f, [0.0, 10.0]).unwrap();
        assert_sound(&t, "zwei Arme");
        assert_volume(&t, 4954.9999, 5e-5);
    }
}

/// Die Stirn ist geteilt; beide Hälften bleiben.
#[test]
fn split_end_keeps_its_halves() {
    let f = form(M10);
    let through_axis = Frame {
        origin: DVec3::ZERO,
        x: DVec3::Z,
        y: DVec3::X,
        z: DVec3::Y,
    };
    let split = |s: &Solid, z: f64| {
        let cutter = FaceCutter::Surface {
            cutter: Cutter::Plane(through_axis),
            extend: false,
        };
        let top = faces_where(s, |p, n| n.z > 0.9 && (p.z - z).abs() < 1e-9);
        split_faces(s, &top, &[cutter], &Tolerance::default(), None)
            .unwrap()
            .solid
    };
    let halves = |t: &Solid, z: f64| faces_where(t, |p, n| n.z > 0.9 && (p.z - z).abs() < 1e-9);
    // Auf Maß und mit Überstand, wie in Fusion.
    for r in [5.0, f.crest] {
        let s = split(&cylinder(r, 0.0, 10.0), 10.0);
        let t = insert_at(&s, cylinder_r(&s, r)[0], f, [0.0, 10.0]).unwrap();
        assert_sound(&t, "geteilte Stirn");
        assert_volume(&t, 632.4155, 5e-4);
        assert_volume(&t, 10.0 * area(&f), 2e-5);
        assert_eq!(halves(&t, 10.0).len(), 2);
    }
    // Mit Nut geht es, solange die Wand über der Spitze steht.
    let s = split(&grooved_bolt(|s| s), 10.0);
    assert_eq!(halves(&s, 10.0).len(), 2);
    let t = insert_at(&s, cylinder_r(&s, 5.0)[0], f, [0.0, 10.0]).unwrap();
    assert_sound(&t, "geteilte Stirn mit Nut");
    assert_volume(&t, 604.0533, 5e-4);
    assert_eq!(halves(&t, 10.0).len(), 2);
    let inner = form(M10_INNER);
    let s = split(&plate(12.0), 12.0);
    let t = threaded(&s, inner, [0.0, 12.0]);
    assert_volume(
        &t,
        volume(&s) - removed(&inner, 0.0, [0.0, 12.0], &[]),
        2e-5,
    );
    assert_eq!(halves(&t, 12.0).len(), 2);
}

/// Eine glatte Wand mit Überstand kommt auf Maß, ihre Fase wandert mit.
#[test]
fn oversized_wall_is_cut_to_size() {
    let f = form(M10);
    let s = turned(&[(0.0, 0.0), (5.0, 0.0), (5.0, 9.0), (4.0, 10.0), (0.0, 10.0)]);
    let t = insert_at(&s, cylinder_r(&s, 5.0)[0], f, [0.0, 9.0]).unwrap();
    assert_sound(&t, "Überstand");
    assert!(cylinder_r(&t, 5.0).is_empty());
    // Auf Maß geht dieselbe Fase auch mit Nut.
    let sized = turned(&[
        (0.0, 0.0),
        (4.925, 0.0),
        (4.925, 9.0),
        (3.925, 10.0),
        (0.0, 10.0),
    ]);
    let cutouts = [slot([3.5, -1.0, -1.0], [9.0, 1.0, 11.0], 0.0)];
    check(&sized, &cutouts, f, 0.0, [0.0, 9.0]);
    // Mehr als die Gewindetiefe ist kein Überstand mehr.
    let thick = cylinder(6.0, 0.0, 10.0);
    let got = insert_at(&thick, cylinder_r(&thick, 6.0)[0], f, [0.0, 10.0]);
    assert_eq!(got.map(|t| volume(&t)), Err(ThreadFormError::Wall));
}

// --- Flächen bleiben ganz ---

/// Jede Fläche mit eigener Marke; das Ergebnis der Prüfung: Außer der Wand gibt es jede genau
/// einmal.
fn assert_faces_stay_whole(s: &Solid, f: ThreadForm, span: [f64; 2], what: &str) {
    let mut s = s.clone();
    for id in s.faces.iter().map(|(id, _)| id).collect::<Vec<_>>() {
        s.faces[id].tag = Some(FaceTag {
            origin: 7,
            role: format!("f{}", id.index()),
        });
    }
    let pieces = walls(&s, &f);
    let t = threaded(&s, f, span);
    for (id, _) in s.faces.iter() {
        let count = faces_with_role(&t, &format!("f{}", id.index())).len();
        if pieces.contains(&id) {
            assert!(count > 0, "{what}: Wandstück {id:?} hat keine Spitze");
        } else {
            assert_eq!(count, 1, "{what}: Fläche {id:?}");
        }
    }
}

/// Das Querloch läuft über das Ende der Wand hinaus. Es liegt neben der Nut, innen also um eine
/// halbe Drehung versetzt: Träfe es dort auf ihre Stirn, trennte sie wirklich einen Zwickel ab.
#[test]
fn cross_hole_over_the_end_of_the_wall_stays_whole() {
    let hole = |z: f64, tilt: f64, internal: bool| {
        let turn = if internal { 0.3 + PI } else { 0.3 };
        [cross_hole(1.2, z, turn, tilt, 0.2)]
    };
    let head = union(&cylinder(8.0, -5.0, 5.0), &bolt(12.0));
    let chamfer = turned(&[
        (0.0, 0.0),
        (4.925, 0.0),
        (4.925, 12.0),
        (3.5, 13.425),
        (0.0, 13.425),
    ]);
    let cone = turned(&[(0.0, 2.0), (4.263, 4.5), (4.263, 21.0), (0.0, 21.0)]);
    let blind = minus(
        &extrude_at(rect(-10.0, -10.0, 10.0, 10.0), 0.0, 16.5),
        &cone,
    );
    let sunk = turned(&[(0.0, 12.0), (4.263, 12.0), (7.263, 15.0), (0.0, 15.0)]);
    let sunk = minus(&plate(14.0), &sunk);
    let (outer, inner) = (form(M10), form(M10_INNER));
    for tilt in [0.0, 0.25] {
        for (what, s, f, z) in [
            ("Kopf", &head, outer, 0.3),
            ("Fase", &chamfer, outer, 11.7),
            ("Kegelgrund", &blind, inner, 4.6),
            ("Senkung", &sunk, inner, 11.8),
        ] {
            let what = format!("{what}, Neigung {tilt}");
            assert_faces_stay_whole(
                &with(s, &hole(z, tilt, f.crest < f.root)),
                f,
                [0.0, 12.0],
                &what,
            );
        }
    }
}

/// Jedes Stück der Wand behält seine eigene Marke.
#[test]
fn each_piece_of_the_wall_keeps_its_tag() {
    let cutouts = [
        slot([3.5, -1.0, -1.0], [9.0, 1.0, 11.0], 0.2),
        slot([3.5, -1.0, -1.0], [9.0, 1.0, 11.0], 2.7),
    ];
    let s = with(&bolt(10.0), &cutouts);
    for span in [[0.0, 10.0], [0.0, 6.0]] {
        assert_faces_stay_whole(&s, form(M10), span, "zwei Stücke");
    }
}

// --- Fehler ---

#[test]
fn no_room_next_to_the_cutout() {
    let f = form(M10_INNER);
    let cutouts = [cross_hole(1.0, 5.0, 0.3, 0.0, 0.0)];
    // Dünne Hülse: Die Nut käme außen heraus.
    let tube = |r: f64| {
        with(
            &minus(&cylinder(r, 0.0, 10.0), &cylinder(4.263, -1.0, 12.0)),
            &cutouts,
        )
    };
    let thin = tube(4.8);
    let got = insert_at(&thin, walls(&thin, &f)[0], f, [0.0, 10.0]);
    assert_eq!(got.map(|_| ()), Err(ThreadFormError::Neighbour));
    threaded(&tube(5.3), f, [0.0, 10.0]);
    // Freistich, flacher als das Gewinde tief.
    let f = form(M10);
    let undercut = |r: f64| {
        let s = turned(&[
            (0.0, 0.0),
            (8.0, 0.0),
            (8.0, 5.0),
            (r, 5.0),
            (r, 7.0),
            (4.925, 7.0),
            (4.925, 17.0),
            (0.0, 17.0),
        ]);
        with(&s, &[cross_hole(1.0, 12.0, 0.3, 0.0, 0.0)])
    };
    let shallow = undercut(4.5);
    let got = insert_at(&shallow, walls(&shallow, &f)[0], f, [0.0, 10.0]);
    assert_eq!(got.map(|_| ()), Err(ThreadFormError::Neighbour));
    threaded(&undercut(3.5), f, [0.0, 10.0]);
}

/// Ohne Überstand wanderte eine Rundung zwischen Nut und Wand mit.
#[test]
fn unsolvable_cutout_names_the_reason() {
    let f = form(M10);
    let s = with(
        &bolt(12.0),
        &[slot([3.5, -1.0, -1.0], [9.0, 1.0, 13.0], 0.0)],
    );
    let s = blend(&s, 0.2, false, |p| {
        (p.truncate().length() - 4.925).abs() < 1e-9 && p.z > 0.1 && p.z < 11.9
    });
    let before = format!("{s:?}");
    match insert_at(&s, walls(&s, &f)[0], f, [0.0, 12.0]) {
        Err(ThreadFormError::Trim(reason)) => assert!(!reason.trim().is_empty()),
        other => panic!("{:?}", other.map(|s| s.faces.len())),
    }
    assert_eq!(format!("{s:?}"), before);
}

/// Geteilte ebene Flächen: Weit weg bleiben sie geteilt, an der Wand ist es ein Fehler.
#[test]
fn split_faces_are_not_merged() {
    let f = form(M10_INNER);
    let cutouts = [cross_hole(1.0, 5.0, 0.0, 0.0, 0.0)];
    let halves = |s: &Solid, normal: DVec3| {
        let face = faces_where(s, |_, n| n.dot(normal) > 0.9);
        let plane = Frame {
            origin: DVec3::ZERO,
            x: DVec3::Z,
            y: DVec3::X,
            z: DVec3::Y,
        };
        let cutter = FaceCutter::Surface {
            cutter: Cutter::Plane(if normal.y == 0.0 {
                plane
            } else {
                Frame {
                    y: -DVec3::Y,
                    z: DVec3::X,
                    ..plane
                }
            }),
            extend: false,
        };
        split_faces(s, &face, &[cutter], &Tolerance::default(), None)
            .unwrap()
            .solid
    };
    let s = with(&plate(10.0), &cutouts);
    let side = halves(&s, DVec3::Y);
    assert_eq!(side.faces.len(), s.faces.len() + 1);
    let t = threaded(&side, f, [0.0, 10.0]);
    assert_eq!(faces_where(&t, |_, n| n.y > 0.999).len(), 2);
    let top = halves(&s, DVec3::Z);
    let got = insert_at(&top, walls(&top, &f)[0], f, [0.0, 10.0]);
    assert!(matches!(got, Err(ThreadFormError::Trim(reason)) if !reason.is_empty()));
}

fn reason(got: Result<Solid, ThreadFormError>) -> String {
    match got {
        Err(ThreadFormError::Trim(reason)) => reason,
        Err(e) => panic!("anderer Fehler: {e:?}"),
        Ok(t) => panic!("gelungen, Volumen {}", volume(&t)),
    }
}

/// Der Grund nennt, was wirklich stört.
#[test]
fn reasons_are_told_apart() {
    let f = form(M10_INNER);
    let insert = |s: &Solid| insert_at(s, walls(s, &f)[0], f, [0.0, 10.0]);
    // Zwei Hälften einer Stirn, dazu ein Querloch: geteilt, nicht abgerundet.
    let s = with(&plate(10.0), &[cross_hole(1.0, 5.0, 0.3, 0.0, 0.0)]);
    let cutter = FaceCutter::Surface {
        cutter: Cutter::Plane(Frame {
            origin: DVec3::ZERO,
            x: DVec3::Z,
            y: DVec3::X,
            z: DVec3::Y,
        }),
        extend: false,
    };
    let top = faces_where(&s, |_, n| n.z > 0.9);
    let split = split_faces(&s, &top, &[cutter], &Tolerance::default(), None)
        .unwrap()
        .solid;
    assert_eq!(reason(insert(&split)), tr!("kernel-thread-cutout-split"));
    // Ein Querloch, das am Ende nur 0,005 mm stehen lässt.
    let s = with(&plate(10.0), &[cross_hole(1.0, 8.995, 0.3, 0.0, 0.0)]);
    assert_eq!(reason(insert(&s)), tr!("kernel-thread-cutout-thin"));
    // Mit etwas mehr Abstand geht es.
    let s = with(&plate(10.0), &[cross_hole(1.0, 8.95, 0.3, 0.0, 0.0)]);
    assert_sound(&insert(&s).unwrap(), "dünner Steg");
    // Ein Stift dicht an der Wand.
    let pin = circle_at(3.2, 0.0, 1.05, 2.0, 4.0);
    let s = union(
        &with(&plate(10.0), &[cross_hole(1.0, 5.0, 1.5, 0.0, 0.0)]),
        &pin,
    );
    assert_eq!(reason(insert(&s)), tr!("kernel-thread-cutout-close"));
}

#[test]
fn unsuitable_lengths_and_sizes_are_refused() {
    let f = form(M10);
    let s = with(&bolt(12.0), &[cross_hole(1.5, 6.0, 0.0, 0.0, 0.0)]);
    let wall = walls(&s, &f)[0];
    let refused = |f: ThreadForm, span| insert_at(&s, wall, f, span).map(|_| ()).unwrap_err();
    assert_eq!(refused(f, [0.0, 12.001]), ThreadFormError::Wall);
    assert_eq!(refused(f, [0.0, f64::NAN]), ThreadFormError::Wall);
    assert_eq!(refused(f, [5.0, 5.0]), ThreadFormError::TooShort);
    assert_eq!(refused(form(M20), [0.0, 5.0]), ThreadFormError::Wall);
    let inverted = form([4.925, 5.76, 5.22, 1.5]);
    assert_eq!(refused(inverted, [0.0, 5.0]), ThreadFormError::Wall);
}

/// Der Abbruch bleibt auf jeder Stufe ein Abbruch.
#[test]
fn cancelling_stops_at_every_stage() {
    let f = form(M10_INNER);
    let hole = turned(&[(0.0, 2.0), (4.263, 3.5), (4.263, 11.0), (0.0, 11.0)]);
    let s = minus(&extrude_at(rect(-8.0, -8.0, 8.0, 8.0), 0.0, 10.0), &hole);
    let s = with(&s, &[cross_hole(1.0, 6.5, 0.3, 0.0, 0.0)]);
    let cut = ThreadCut {
        form: f,
        start: 0.0,
        end: 6.5,
    };
    let flag = AtomicBool::new(false);
    let run = || {
        flag.store(false, std::sync::atomic::Ordering::Relaxed);
        insert_thread(
            &s,
            walls(&s, &f)[0],
            &cut,
            &Tolerance::default(),
            Some(&flag),
        )
        .map(|_| ())
    };
    let first = checks_for_tests();
    assert_eq!(run(), Ok(()));
    let count = checks_for_tests() - first;
    assert!(count > 20, "{count} Prüfstellen");
    const STAGES: u64 = 9;
    for i in 0..STAGES {
        let at = checks_for_tests() + 1 + count * i / STAGES;
        let _guard = cancel_at_check_for_tests(at);
        assert_eq!(
            run(),
            Err(ThreadFormError::Cancelled),
            "Stelle {i} von {STAGES}"
        );
    }
}

// --- Dauer ---

/// 20 Gänge M10x1,5 mit Querloch und Nut.
#[test]
#[ignore = "Messtest, nur mit --release --ignored"]
fn twenty_turns_with_cutouts_are_fast() {
    let cutouts = |inner: bool| {
        let groove = if inner {
            slot([0.0, -1.0, -1.0], [6.0, 1.0, 31.0], 1.2)
        } else {
            slot([3.5, -1.0, -1.0], [9.0, 1.0, 31.0], 1.2)
        };
        [cross_hole(1.5, 15.0, 0.0, 0.0, 0.0), groove]
    };
    for (what, s, f, cutouts) in [
        ("außen", bolt(30.0), form(M10), cutouts(false)),
        ("innen", plate(30.0), form(M10_INNER), cutouts(true)),
    ] {
        for (which, cutouts) in [
            ("Querloch", &cutouts[..1]),
            ("Nut", &cutouts[1..]),
            ("beides", &cutouts[..]),
        ] {
            let s = with(&s, cutouts);
            let start = Instant::now();
            let t = insert_at(&s, walls(&s, &f)[0], f, [0.0, 30.0]).unwrap();
            let took = start.elapsed().as_secs_f64();
            println!("{what} {which}: {took:.2} s");
            let want = volume(&s) - removed(&f, 0.0, [0.0, 30.0], cutouts);
            assert_volume(&t, want, 2e-5);
            assert!(took < 10.0, "{what} {which}: {took} s");
        }
    }
}

// --- Überstand an Enden, die mit der Wand wandern ---

/// Inhalt der Punkte zwischen zwei Radien und Höhen, für die `keep` stimmt. Ohne den Kernel.
fn ring(radii: [f64; 2], heights: [f64; 2], keep: impl Fn(DVec3) -> bool) -> f64 {
    let (rings, around) = (20, 1440);
    let layers = ((heights[1] - heights[0]) * 30.0).ceil().max(4.0) as u32;
    let dr = (radii[1] - radii[0]) / f64::from(rings);
    let dz = (heights[1] - heights[0]) / f64::from(layers);
    let da = TAU / f64::from(around);
    let mut sum = 0.0;
    for i in 0..rings {
        let r = radii[0] + (f64::from(i) + 0.5) * dr;
        for j in 0..layers {
            let z = heights[0] + (f64::from(j) + 0.5) * dz;
            let hit = |a: &i32| {
                let a = (f64::from(*a) + 0.5) * da;
                keep(DVec3::new(r * a.cos(), r * a.sin(), z))
            };
            sum += (0..around).filter(hit).count() as f64 * r * da * dr * dz;
        }
    }
    sum
}

/// Höhen der ebenen Gewindeenden, jede einmal.
fn end_heights(s: &Solid) -> Vec<f64> {
    let mut z: Vec<f64> = flat_ends(s).into_iter().map(|e| e.0).collect();
    z.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
    z
}

fn assert_heights(s: &Solid, want: &[f64], what: &str) {
    let got = end_heights(s);
    let same = got.len() == want.len() && got.iter().zip(want).all(|(g, w)| (g - w).abs() < 1e-6);
    assert!(same, "{what}: Enden {got:?}, erwartet {want:?}");
}

/// Sackloch r 4,2 von z 4 bis 20 mit Grund 118°, die Spitze liegt bei 4,263.
fn oversized_hole((sink, high): (f64, f64), cross: bool) {
    let f = form(M10_INNER);
    let slope = 59f64.to_radians().tan();
    let (r, low) = (4.2, 4.0);
    let new_low = low + (f.crest - r) / slope;
    // Die Senkung wandert mit der Wand, ihr Ende bleibt deshalb auf seiner Höhe.
    let mut points = vec![(0.0, low - r / slope), (r, low), (r, high)];
    if sink > 0.0 {
        points.push((r + sink + 1.0, high + sink + 1.0));
        points.push((0.0, high + sink + 1.0));
    } else {
        points.extend([(r, 21.0), (0.0, 21.0)]);
    }
    points.dedup();
    let block = block([-15.0, -15.0, 0.0], [15.0, 15.0, 20.0]);
    let plain = minus(&block, &turned(&points));
    let hole = || cross_hole(1.2, 12.0, 0.4, 0.0, 0.0);
    let cutouts: Vec<Cutout> = cross.then(hole).into_iter().collect();
    let what = format!("Senkung {sink}, {} Querlöcher", cutouts.len());
    let s = with(&plain, &cutouts);
    let free = |p: DVec3| !cutouts.iter().any(|c| (c.contains)(p));
    // Was beim Aufbohren wegfällt; Grund und Senkung reichen schon in diesen Bereich.
    let mut shaved = ring([r, f.crest], [low - 0.1, high], |p| {
        let rho = p.truncate().length();
        p.z > low + (rho - r) / slope && free(p)
    });
    if sink > 0.0 {
        // Die mitgewanderte Senkung nimmt über ihre ganze Höhe einen Streifen weg.
        shaved += (0..1000)
            .map(|i| (f64::from(i) + 0.5) * 1e-3)
            .map(|up| (disc(f.crest + up) - disc(r + up)) * 1e-3)
            .sum::<f64>();
    }
    let length = high - low;
    // Verlangt, und wo es danach liegt; ein Ende an der Oberseite hat keine eigene Fläche.
    let top: Vec<f64> = if sink > 0.0 { vec![high] } else { vec![] };
    for (span, at, ends) in [
        (
            [0.0, length],
            [new_low, high],
            [vec![new_low], top.clone()].concat(),
        ),
        ([0.0, 9.0], [new_low, low + 9.0], vec![new_low, low + 9.0]),
        (
            [length - 10.0, length],
            [high - 10.0, high],
            [vec![high - 10.0], top.clone()].concat(),
        ),
        (
            [3.0, 11.0],
            [low + 3.0, low + 11.0],
            vec![low + 3.0, low + 11.0],
        ),
    ] {
        let what = format!("{what}, {span:?}");
        let t = insert_at(&s, cylinder_r(&s, r)[0], f, span)
            .unwrap_or_else(|e| panic!("{what}: {e:?}"));
        assert_sound(&t, &what);
        assert_heights(&t, &ends, &what);
        let groove = removed(&f, new_low, at.map(|z| z - new_low), &cutouts);
        assert_volume(&t, volume(&s) - shaved - groove, 2e-5);
    }
}

#[test]
fn oversized_hole_with_a_drill_point() {
    oversized_hole((0.0, 20.0), false);
}

#[test]
fn oversized_hole_with_a_drill_point_and_a_cross_hole() {
    oversized_hole((0.0, 20.0), true);
}

#[test]
fn oversized_hole_with_a_countersink() {
    oversized_hole((1.0, 19.0), false);
}

#[test]
fn oversized_hole_with_a_countersink_and_a_cross_hole() {
    oversized_hole((1.0, 19.0), true);
}

/// Bolzen Ø 10 mit schräger Stirn: Das obere Ende der Wand wandert nach unten.
#[test]
fn oversized_bolt_with_a_slanted_end() {
    let f = form(M10);
    let tilt = 0.3_f64;
    let tool = extrude_at(rect(-50.0, -50.0, 50.0, 50.0), 0.0, 50.0);
    let place = DMat4::from_translation(DVec3::new(0.0, 0.0, 12.0)) * DMat4::from_rotation_x(tilt);
    let back = place.inverse();
    let cutouts = [Cutout {
        tool: k().transform(&tool, &place).unwrap(),
        contains: Box::new(move |p| back.transform_point3(p).z > 0.0),
    }];
    let s = with(&cylinder(5.0, 0.0, 15.0), &cutouts);
    let free = |p: DVec3| !(cutouts[0].contains)(p);
    let shaved = ring([f.crest, 5.0], [0.0, 14.0], free);
    let high = 12.0 + 5.0 * tilt.tan();
    let new_high = 12.0 + f.crest * tilt.tan();
    for (span, at, ends) in [
        ([0.0, high], [0.0, new_high], vec![]),
        ([2.0, 8.0], [2.0, 8.0], vec![2.0, 8.0]),
        ([3.0, high], [3.0, new_high], vec![3.0]),
    ] {
        let what = format!("schräg {span:?}");
        let t = insert_at(&s, cylinder_r(&s, 5.0)[0], f, span)
            .unwrap_or_else(|e| panic!("{what}: {e:?}"));
        assert_sound(&t, &what);
        assert_heights(&t, &ends, &what);
        assert_volume(
            &t,
            volume(&s) - shaved - removed(&f, 0.0, at, &cutouts),
            5e-5,
        );
    }
}

/// Stutzen auf einem Rohr: Das untere Ende der Wand ist eine Sattellinie.
#[test]
fn oversized_stub_on_a_pipe() {
    let f = form(M10);
    let along =
        DMat4::from_translation(DVec3::new(-15.0, 0.0, 0.0)) * DMat4::from_rotation_y(FRAC_PI_2);
    let pipe = k().make_cylinder(8.0, 30.0).unwrap();
    let pipe = k().transform(&pipe, &along).unwrap();
    let s = union(&pipe, &cylinder(5.0, 0.0, 20.0));
    let above = |p: DVec3| p.y.hypot(p.z) > 8.0;
    let shaved = ring([f.crest, 5.0], [6.0, 20.0], above);
    let low = |r: f64| (64.0 - r * r).sqrt();
    let t = insert_at(&s, cylinder_r(&s, 5.0)[0], f, [3.0, 20.0 - low(5.0)]).unwrap();
    assert_sound(&t, "Stutzen");
    assert_heights(&t, &[low(5.0) + 3.0], "Stutzen");
    let at = [low(5.0) + 3.0 - low(f.crest), 20.0 - low(f.crest)];
    let groove = removed(&f, low(f.crest), at, &[]);
    assert_volume(&t, volume(&s) - shaved - groove, 2e-5);
}

/// Was Rundung oder Fase `size` an den beiden Kanten der Nut `y` = ±`half` am Bolzen `r` wegnimmt.
fn off_the_groove_edges(r: f64, half: f64, size: f64, chamfer: bool) -> impl Fn(DVec3) -> bool {
    let corner = DVec3::new((r * r - half * half).sqrt(), half, 0.0);
    let turn = 2.0 * (0.5 * size / r).asin() + (half / r).asin();
    let on_wall = DVec3::new(r * turn.cos(), r * turn.sin(), 0.0);
    let on_side = corner - DVec3::X * size;
    let across = on_wall - on_side;
    let y = half + size;
    let center = DVec3::new(((r - size).powi(2) - y * y).sqrt(), y, 0.0);
    move |p| {
        let p = DVec3::new(p.x, p.y.abs(), 0.0);
        if p.x < 0.0 || p.y < half {
            false
        } else if chamfer {
            across.cross(p - on_side).z < 0.0
        } else {
            // Zwischen den Berührpunkten, außerhalb des Kreises.
            let q = p - center;
            p.x > center.x && center.cross(p).z < 0.0 && q.length() > size
        }
    }
}

/// Bolzen Ø 10 mit Fase 1 × 45° und einer Nut mit gerundeten oder gefasten Kanten.
#[test]
fn chamfered_bolt_with_a_rounded_groove() {
    groove_on_a_chamfered_bolt(false);
}

#[test]
fn chamfered_bolt_with_a_chamfered_groove() {
    groove_on_a_chamfered_bolt(true);
}

fn groove_on_a_chamfered_bolt(chamfer: bool) {
    let f = form(M10);
    let bolt = turned(&[
        (0.0, 0.0),
        (5.0, 0.0),
        (5.0, 11.0),
        (4.0, 12.0),
        (0.0, 12.0),
    ]);
    let groove = || slot([3.0, -1.0, -1.0], [6.0, 1.0, 13.0], 0.0);
    let sharp = with(&bolt, &[groove()]);
    let long = |p: DVec3| (p.truncate().length() - 5.0).abs() < 1e-9 && p.z > 0.1 && p.z < 11.9;
    let in_groove = groove().contains;
    // Erst die Nut mit ihren Kanten, dann die Fase am Ende.
    let s = with(&cylinder(5.0, 0.0, 12.0), &[groove()]);
    let around_end = minus(&cylinder(7.0, 11.0, 2.0), &bolt);
    let s = minus(&blend(&s, 0.3, chamfer, long), &around_end);
    let gone = off_the_groove_edges(5.0, 1.0, 0.3, chamfer);
    // Abstand unter der Fase am Ende.
    let under = |p: DVec3| 5.0 - (p.z - 11.0).max(0.0) - p.truncate().length();
    // Die Formel stimmt schon am Körper vor dem Gewinde.
    let edges = ring([4.5, 5.0], [0.0, 12.0], |p| gone(p) && under(p) > 0.0);
    let cut = volume(&sharp) - volume(&s);
    assert!((cut - edges).abs() < 0.03 * cut, "{cut} statt {edges}");
    // Wand auf Maß; die Fase wandert mit wie in Fusion.
    let free = |p: DVec3| !in_groove(p) && !gone(p);
    let step = 0.05;
    let end = (0..20).map(|i| (f64::from(i) + 0.5) * step).map(|up| {
        let z = [11.0 + up - 0.5 * step, 11.0 + up + 0.5 * step];
        ring([f.crest - up, 5.0 - up], z, free)
    });
    let shaved = ring([f.crest, 5.0], [0.0, 11.0], free) + end.sum::<f64>();
    for (span, ends) in [
        ([0.0, 11.0], vec![11.0]),
        ([0.0, 8.0], vec![8.0]),
        ([3.0, 11.0], vec![3.0, 11.0]),
    ] {
        let what = format!("Fase an der Nut {chamfer}, {span:?}");
        let t = insert_at(&s, cylinder_r(&s, 5.0)[0], f, span)
            .unwrap_or_else(|e| panic!("{what}: {e:?}"));
        assert_sound(&t, &what);
        assert_heights(&t, &ends, &what);
        let edge = Cutout {
            tool: groove().tool,
            contains: Box::new(off_the_groove_edges(5.0, 1.0, 0.3, chamfer)),
        };
        let want = volume(&s) - shaved - removed(&f, 0.0, span, &[groove(), edge]);
        println!("{what}: {} gerechnet {want}", volume(&t));
        assert_volume(&t, want, 5e-5);
    }
}

/// Bolzen Ø 10 × 12 mit Nuten, deren Längskanten auf Wunsch gerundet sind, und einer Fase 1 × 45°, die
/// sie teilen.
fn grooved_and_chamfered(grooves: &[Cutout], rounded: bool) -> Solid {
    let mut s = with(&cylinder(5.0, 0.0, 12.0), grooves);
    if rounded {
        s = blend(&s, 0.3, false, |p| {
            (p.truncate().length() - 5.0).abs() < 1e-9 && p.z > 0.1 && p.z < 11.9
        });
    }
    let tip = turned(&[
        (0.0, 0.0),
        (5.0, 0.0),
        (5.0, 11.0),
        (4.0, 12.0),
        (0.0, 12.0),
    ]);
    minus(&s, &minus(&cylinder(7.0, 11.0, 2.0), &tip))
}

/// Drei gleichmäßig verteilte Nuten der halben Breite `half`, die erste um `turn` gedreht.
fn three_grooves(turn: f64, half: f64) -> [Cutout; 3] {
    [0, 1, 2].map(|i| {
        let turn = turn + f64::from(i) * TAU / 3.0;
        slot([3.5, -half, -1.0], [6.5, half, 13.0], turn)
    })
}

/// Der Rand der Fase an der Stirn liegt je nach Drehung um einen Rundungsfehler höher als die Stirn und
/// zählt nicht als Nase.
#[test]
fn chamfer_pieces_are_no_noses() {
    for (turn, half) in [(0.61, 1.0), (1.12, 0.6)] {
        let s = grooved_and_chamfered(&three_grooves(turn, half), false);
        let t = insert_at(&s, cylinder_r(&s, 5.0)[0], form(M10), [0.0, 8.0]).unwrap();
        assert_sound(&t, "drei scharfe Nuten");
    }
}

/// Jedes Stück der Fase behält seine eigene Marke, auch wenn sie mit der Wand wandert.
#[test]
fn each_piece_of_the_chamfer_keeps_its_tag() {
    let grooves = [0.3, 2.3, 4.4].map(|turn| slot([3.5, -0.8, -1.0], [6.0, 0.8, 13.0], turn));
    let mut s = grooved_and_chamfered(&grooves, true);
    for id in s.faces.iter().map(|(id, _)| id).collect::<Vec<_>>() {
        s.faces[id].tag = Some(FaceTag {
            origin: 7,
            role: format!("f{}", id.index()),
        });
    }
    // Marke und Richtung (Mitte der Randpunkte) der Stücke einer Fase.
    let pieces = |s: &Solid| -> Vec<(FaceTag, DVec3)> {
        let of_cone = |f: &&Face| matches!(f.surface, Surface::Cone { .. });
        let faces = s.faces.iter().map(|(_, f)| f).filter(of_cone);
        faces
            .map(|f| {
                let edges = f.outer.half_edges.iter().map(|h| &s.edges[h.edge]);
                let mid = edges.map(|e| e.curve.point(0.5 * (e.t0 + e.t1)));
                let sum: DVec3 = mid.sum();
                let out = DVec3::new(sum.x, sum.y, 0.0).normalize();
                (f.tag.clone().unwrap(), out)
            })
            .collect()
    };
    let before = pieces(&s);
    assert_eq!(before.len(), 3);
    let t = insert_at(&s, cylinder_r(&s, 5.0)[0], form(M10), [0.0, 8.0]).unwrap();
    assert_sound(&t, "drei Nuten");
    let after = pieces(&t);
    assert_eq!(after.len(), 3);
    for (tag, out) in &after {
        let (was, _) = before
            .iter()
            .max_by(|a, b| a.1.dot(*out).total_cmp(&b.1.dot(*out)))
            .unwrap();
        assert_eq!(tag, was);
    }
}

/// Material neben der Fase, das sie nicht berührt, stört nicht: ein Pfosten neben dem Bolzen.
#[test]
fn a_post_beside_the_chamfer_stays() {
    let bolt = grooved_and_chamfered(&[slot([3.0, -1.0, -1.0], [6.0, 1.0, 13.0], 0.0)], true);
    let foot = union(
        &block([-12.0, -6.0, -3.0], [6.0, 6.0, 0.0]),
        &block([-12.0, -6.0, -3.0], [-7.0, 6.0, 15.0]),
    );
    let s = union(&bolt, &foot);
    let t = insert_at(&s, cylinder_r(&s, 5.0)[0], form(M10), [2.0, 8.0]).unwrap();
    assert_sound(&t, "Pfosten");
    let alone = insert_at(&bolt, cylinder_r(&bolt, 5.0)[0], form(M10), [2.0, 8.0]).unwrap();
    assert_volume(&t, volume(&alone) + volume(&foot), 1e-9);
}

/// Auch neben mehreren gerundeten Nuten mit einer Fase am Ende läuft das Gewinde aus wie gerechnet.
#[test]
fn three_rounded_grooves_and_a_chamfer() {
    let f = form(M10);
    let (turn, half) = (0.1, 0.6);
    let s = grooved_and_chamfered(&three_grooves(turn, half), true);
    let edges = three_grooves(turn, half)
        .into_iter()
        .enumerate()
        .map(|(i, groove)| {
            let back = DMat4::from_rotation_z(-turn - i as f64 * TAU / 3.0);
            let rounded = off_the_groove_edges(5.0, half, 0.3, false);
            Cutout {
                tool: groove.tool,
                contains: Box::new(move |p| rounded(back.transform_point3(p))),
            }
        });
    let mut cutouts: Vec<Cutout> = edges.collect();
    cutouts.extend(three_grooves(turn, half));
    let free = |p: DVec3| !cutouts.iter().any(|c| (c.contains)(p));
    let step = 0.05;
    let end = (0..20).map(|i| (f64::from(i) + 0.5) * step).map(|up| {
        let z = [11.0 + up - 0.5 * step, 11.0 + up + 0.5 * step];
        ring([f.crest - up, 5.0 - up], z, free)
    });
    let shaved = ring([f.crest, 5.0], [0.0, 11.0], free) + end.sum::<f64>();
    let t = insert_at(&s, cylinder_r(&s, 5.0)[0], f, [0.0, 8.0]).unwrap();
    assert_sound(&t, "drei gerundete Nuten");
    let want = volume(&s) - shaved - removed(&f, 0.0, [0.0, 8.0], &cutouts);
    assert_volume(&t, want, 5e-5);
}

/// Scheitern beide Wege, nennt der Fehler, woran der Schnitt selbst scheitert, nicht das Versetzen der
/// Wand davor, das mit gerundeten Kanten nie geht. Hier bliebe über einer Tasche ein Steg von 0,005 mm.
#[test]
fn the_reason_comes_from_the_cut_itself() {
    let f = form(M10);
    let groove = slot([3.5, -0.6, -1.0], [6.5, 0.6, 13.0], 0.1);
    let s = grooved_and_chamfered(&[groove], true);
    let insert = |s: &Solid| insert_at(s, cylinder_r(s, 5.0)[0], f, [0.0, 8.0]);
    insert(&s).unwrap_or_else(|e| panic!("ohne Tasche: {e:?}"));
    let s = minus(&s, &slot([4.0, -0.8, 0.005], [6.5, 0.8, 5.0], 3.0).tool);
    assert_eq!(reason(insert(&s)), tr!("kernel-thread-cutout-thin"));
}

/// Vier gerundete Nuten mit Fase: früher über der Arbeitsgrenze.
#[test]
fn four_rounded_grooves_and_a_chamfer() {
    let four = [0, 1, 2, 3].map(|i| {
        let turn = 0.1 + f64::from(i) * FRAC_PI_2;
        slot([3.5, -0.6, -1.0], [6.5, 0.6, 13.0], turn)
    });
    let s = grooved_and_chamfered(&four, true);
    let t = insert_at(&s, cylinder_r(&s, 5.0)[0], form(M10), [0.0, 8.0]);
    let t = t.unwrap_or_else(|e| panic!("{e:?}"));
    assert_sound(&t, "vier Nuten");
}

/// Eine Nase auf der Fase, die über die Spitze des Gewindes ragt, aber nicht über den Schaft, wird nicht
/// still angeschnitten, ebenso eine auf der Stirn, wo die Fase mit der Wand wandert. Reicht sie nicht bis
/// zur Spitze, bleibt sie ganz.
#[test]
fn a_nose_on_the_chamfer_is_whole_or_refused() {
    let plain = grooved_and_chamfered(&[slot([3.0, -1.0, -1.0], [6.0, 1.0, 13.0], 0.0)], true);
    for (what, x, z, whole) in [
        ("keine Nase", 3.5, [11.4, 11.8], true),
        ("bis 4,8", 4.8, [11.4, 11.8], true),
        ("bis 4,95", 4.95, [11.4, 11.8], false),
        ("über die Stirn", 4.95, [11.4, 12.5], false),
        ("auf der Stirn", 4.95, [12.0, 12.5], false),
    ] {
        let nose = block([-x, -0.5, z[0]], [-3.0, 0.5, z[1]]);
        let s = union(&plain, &nose);
        let got = insert_at(&s, cylinder_r(&s, 5.0)[0], form(M10), [0.0, 8.0]);
        let kept = got.map(|t| {
            assert_sound(&t, what);
            let kept = k().boolean(&t, &nose, BoolOp::Intersection).unwrap();
            (volume(&kept) - volume(&nose)).abs() < 1e-9
        });
        let want = if whole {
            Ok(true)
        } else {
            Err(ThreadFormError::Protrusion)
        };
        assert_eq!(kept, want, "{what}");
    }
}

/// Eine Kugel hat über der Fase keine Kante außer ihrer Naht. Auch sie bleibt ganz oder ist ein Fehler,
/// gleich, wie sie gedreht ist, am Bolzen wie in der Senkung einer Mutter.
#[test]
fn a_ball_on_the_chamfer_is_whole_or_refused() {
    let bolt = grooved_and_chamfered(&[slot([3.0, -1.0, -1.0], [6.0, 1.0, 13.0], 0.0)], true);
    let nut = grooved_hole(false);
    let poles = [
        ("längs Z", DMat4::IDENTITY),
        ("längs Y", DMat4::from_rotation_x(FRAC_PI_2)),
        ("längs -Y", DMat4::from_rotation_x(-FRAC_PI_2)),
        ("längs X", DMat4::from_rotation_y(FRAC_PI_2)),
        (
            "schräg",
            DMat4::from_rotation_y(0.7) * DMat4::from_rotation_x(0.4),
        ),
    ];
    // Mitte, Radius und ob die Kugel sicher in den Schnitt ragt.
    let noses = [
        ("Bolzen", &bolt, 5.0, form(M10), [0.0, 8.0], (-4.5, 11.4)),
        (
            "Mutter",
            &nut,
            4.2,
            form(M10_INNER),
            [0.0, 15.0],
            (-4.6, 19.4),
        ),
    ];
    let mut wrong = Vec::new();
    for (body, plain, wall, form, span, (x, z)) in noses {
        insert_at(plain, cylinder_r(plain, wall)[0], form, span).unwrap();
        for (radius, cut) in [(0.5, true), (0.4, body == "Mutter"), (0.3, false)] {
            for (pole, turn) in &poles {
                let ball = k().make_sphere(radius).unwrap();
                let place = DMat4::from_translation(DVec3::new(x, 0.0, z)) * *turn;
                let ball = ball.transformed(&place).unwrap();
                let s = union(plain, &ball);
                let ok = match insert_at(&s, cylinder_r(&s, wall)[0], form, span) {
                    Err(e) => e == ThreadFormError::Protrusion,
                    Ok(t) => {
                        let kept = k().boolean(&t, &ball, BoolOp::Intersection).unwrap();
                        !cut && (volume(&kept) - volume(&ball)).abs() < 1e-7
                    }
                };
                println!(
                    "{body} r {radius} {pole}: {}",
                    if ok { "gut" } else { "falsch" }
                );
                if !ok {
                    wrong.push(format!("{body} r {radius} {pole}"));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "still angeschnitten: {wrong:?}");
}

/// Sackloch mit Senkung und einer Nut mit gerundeten Kanten.
#[test]
fn drilled_hole_with_a_rounded_groove() {
    rounded_groove_in_a_hole(false);
}

#[test]
fn drilled_hole_with_a_rounded_groove_through_both_ends() {
    rounded_groove_in_a_hole(true);
}

/// Durchgangslöcher mit Senkung und einer Nut mit gefasten Kanten, bei denen die Suche nach Nasen mit dem
/// ersten Abstand zum Körper scheitert. Sie haben keine Nase und werden nicht abgelehnt.
#[test]
fn countersunk_holes_with_a_chamfered_groove_have_no_nose() {
    // Radius, Höhe der Wand, Höhe oben, Steigung oben, Senkung unten 45°.
    let m30 = [
        13.269771912418799,
        21.664606179504315,
        25.200078180119295,
        1.0,
        0.0,
    ];
    let m8 = [
        3.4020452689972758,
        7.90135671027236,
        8.807605318280842,
        0.5501825797822435,
        0.8838780439702019,
    ];
    let grooves = [
        [
            23.769771912418797,
            3.630692320968226,
            1.2344682763944355,
            2.1720224297771824,
        ],
        [
            6.202045268997276,
            0.5555820343026995,
            0.14735615871224,
            4.733615887010624,
        ],
    ];
    let forms = [
        [13.36321198684824, 15.3, 14.0906733260268, 3.5],
        [3.4154328524458, 4.08, 3.675240473581, 1.25],
    ];
    for (i, [r, wall, top, slope, below]) in [m30, m8].into_iter().enumerate() {
        let [deep, half, size, turn] = grooves[i];
        let hole = minus(
            &block([-4.0 * r, -4.0 * r, -below], [4.0 * r, 4.0 * r, top]),
            &cylinder(r, -below - 1.0, top + below + 2.0),
        );
        let groove = slot([0.0, -half, -below - 2.0], [deep, half, top + 2.0], turn);
        let s = blend(&with(&hole, &[groove]), size, true, |p| {
            let along = p.truncate().dot(DVec2::from_angle(turn));
            along > 0.0 && (p.truncate().length() - r).abs() < 1e-7 && p.z > 0.1 && p.z < wall
        });
        let up = top - wall + 1.0;
        let s = minus(
            &s,
            &turned(&[
                (0.0, wall),
                (r, wall),
                (r + slope * up, wall + up),
                (0.0, wall + up),
            ]),
        );
        let s = if below > 0.0 {
            let down = below + 1.0;
            let cone = [(0.0, -down), (r + down, -down), (r, 0.0), (0.0, 0.0)];
            minus(&s, &turned(&cone))
        } else {
            s
        };
        let form = form(forms[i]);
        let t = insert_at(&s, cylinder_r(&s, r)[0], form, [1.0, 0.9 * wall])
            .unwrap_or_else(|e| panic!("Körper {i}: {e:?}"));
        assert_sound(&t, "Senkung und gefaste Nut");
    }
}

/// Sackloch r 4,2 von 4 bis 19 mit Senkung 1 × 45°, dazu eine Nut mit gerundeten Kanten: kurz zwischen
/// den Enden oder durch Grund und Senkung.
fn grooved_hole(through: bool) -> Solid {
    let slope = 59f64.to_radians().tan();
    let (r, low) = (4.2, 4.0);
    let hole = turned(&[
        (0.0, low - r / slope),
        (r, low),
        (r, 19.0),
        (r + 2.0, 21.0),
        (0.0, 21.0),
    ]);
    let plain = minus(&block([-15.0, -15.0, 0.0], [15.0, 15.0, 20.0]), &hole);
    let long = |p: DVec3| {
        (p.truncate().length() - r).abs() < 1e-9 && p.y.abs() < 1.01 && (p.z - 11.0).abs() < 1.5
    };
    // Kurze Nut zwischen den Enden, dann eine durch Grund und Senkung.
    let straight = minus(
        &block([-15.0, -15.0, 0.0], [15.0, 15.0, 20.0]),
        &cylinder(r, -1.0, 22.0),
    );
    let floor = minus(&cylinder(9.0, 0.0, 6.0), &hole);
    if through {
        let nut = slot([0.0, -1.0, -1.0], [6.0, 1.0, 21.0], 0.0);
        // Der Grund kommt als Stopfen wieder hinein, die Nut läuft daran vorbei.
        let s = blend(&with(&straight, &[nut]), 0.2, false, long);
        let plug = minus(
            &floor,
            &minus(&cylinder(10.0, -1.0, 8.0), &cylinder(r, -2.0, 10.0)),
        );
        minus(&union(&s, &plug), &hole)
    } else {
        let nut = slot([0.0, -1.0, 7.0], [6.0, 1.0, 15.0], 0.0);
        blend(&with(&plain, &[nut]), 0.2, false, long)
    }
}

fn rounded_groove_in_a_hole(through: bool) {
    let f = form(M10_INNER);
    let slope = 59f64.to_radians().tan();
    let (r, low) = (4.2, 4.0);
    let new_low = low + (f.crest - r) / slope;
    // Was die Rundung 0,2 an den Kanten wegnimmt.
    let center = DVec3::new((4.4_f64.powi(2) - 1.44).sqrt(), 1.2, 0.0);
    let rounded = move |p: DVec3| {
        let p = DVec3::new(p.x, p.y.abs(), 0.0);
        let near = p.y > 1.0 && p.x < center.x && center.cross(p).z < 0.0;
        near && p.distance(center) > 0.2
    };
    let s = grooved_hole(through);
    for (span, ends) in [
        ([0.0, 15.0], vec![new_low, 19.0]),
        ([0.0, 9.0], vec![new_low, low + 9.0]),
        ([5.0, 15.0], vec![low + 5.0, 19.0]),
    ] {
        let what = format!("Nut durch {through}, {span:?}");
        let t = insert_at(&s, cylinder_r(&s, r)[0], f, span)
            .unwrap_or_else(|e| panic!("{what}: {e:?}"));
        assert_sound(&t, &what);
        assert_heights(&t, &ends, &what);
        let at = [
            if span[0] == 0.0 {
                0.0
            } else {
                low + span[0] - new_low
            },
            low + span[1] - new_low,
        ];
        let cutouts = || {
            let from = if through { -1.0 } else { 7.0 };
            let to = if through { 21.0 } else { 15.0 };
            let edge = Cutout {
                tool: Solid::default(),
                contains: Box::new(move |p| p.z > from && p.z < to && rounded(p)),
            };
            [slot([0.0, -1.0, from], [6.0, 1.0, to], 0.0), edge]
        };
        let open = cutouts();
        let free = |p: DVec3| !open.iter().any(|c| (c.contains)(p));
        let step = 0.05;
        let sink = (0..20).map(|i| (f64::from(i) + 0.5) * step).map(|up| {
            let z = [19.0 + up - 0.5 * step, 19.0 + up + 0.5 * step];
            ring([r + up, f.crest + up], z, free)
        });
        let shaved = ring([r, f.crest], [low, new_low], |p| {
            p.z > low + (p.truncate().length() - r) / slope && free(p)
        }) + ring([r, f.crest], [new_low, 19.0], free)
            + sink.sum::<f64>();
        let want = volume(&s) - shaved - removed(&f, new_low, at, &open);
        println!("{what}: {} gerechnet {want}", volume(&t));
        assert_volume(&t, want, 2e-5);
    }
}

/// Fase zwischen Schaft und Kopf: Die Wand wird dort beim Aufmaß nicht länger, der Kopf bleibt.
#[test]
fn chamfer_towards_the_head_with_a_rounded_groove() {
    let f = form(M10);
    let bolt = turned(&[
        (0.0, -5.0),
        (8.0, -5.0),
        (8.0, 0.0),
        (6.0, 0.0),
        (5.0, 1.0),
        (5.0, 12.0),
        (0.0, 12.0),
    ]);
    let groove = [slot([3.0, -1.0, 4.0], [6.0, 1.0, 13.0], 0.0)];
    let long = |p: DVec3| (p.truncate().length() - 5.0).abs() < 1e-9 && p.z > 4.1 && p.z < 11.9;
    let s = blend(&with(&bolt, &groove), 0.3, false, long);
    let sharp = with(&bolt, &groove);
    // Die Kanten machen keinen Unterschied für die Enden: wie an der scharfen Nut.
    for (span, ends) in [([0.0, 11.0], vec![1.0]), ([4.0, 11.0], vec![5.0])] {
        let on = |s: &Solid| insert_at(s, cylinder_r(s, 5.0)[0], f, span);
        let (t, plain) = (on(&s).unwrap(), on(&sharp).unwrap());
        assert_sound(&t, "Fase am Kopf");
        assert_heights(&t, &ends, "Fase am Kopf");
        assert_heights(&plain, &ends, "Fase am Kopf, scharfe Nut");
        let (cut, all) = (volume(&plain) - volume(&t), volume(&sharp) - volume(&s));
        assert!(cut > 0.0 && cut < 0.3 * all, "{cut} von {all}");
    }
}

// --- Glatt anschließende Nachbarn ---

/// Stab mit zwei halbrunden Enden, eines davon um die Z-Achse, das andere bei x = `gap`.
fn stadium(r: f64, gap: f64, z: f64, h: f64) -> Solid {
    let arc = |x: f64| Segment::Arc {
        center: DVec2::new(x, 0.0),
        sweep: PI,
    };
    let line = |x: f64, y: f64| Segment::Line {
        to: DVec2::new(x, y),
    };
    let chain = ProfileLoop {
        start: DVec2::new(0.0, -r),
        segments: vec![line(gap, -r), arc(gap), line(0.0, r), arc(0.0)],
    };
    extrude_at(chain, z, h)
}

/// Langbolzen und gerundete Quaderkante: Die Ebenen neben der Wand wandern mit, das Ergebnis hängt nicht
/// vom Ausgangsmaß ab (nachgerechnet: Körper auf Maß minus Nut am runden Bolzen). Am Langloch liegt die
/// Nut seitlich im Freien; dort zählt nur, was von ihr im Vollen liegt.
#[test]
fn smooth_neighbours_move_along() {
    let (inner, outer) = (form(M10_INNER), form(M10));
    let slotted = |r: f64| {
        let block = extrude_at(rect(-12.0, -15.0, 28.0, 15.0), 0.0, 30.0);
        minus(&block, &stadium(r, 16.0, -1.0, 32.0))
    };
    let edge = |r: f64| {
        let block = extrude_at(rect(-r, -r, 20.0, 20.0), 0.0, 30.0);
        let near = |p: DVec3| (p.x + r).abs() < 1e-9 && (p.y + r).abs() < 1e-9;
        blend(&block, r, false, near)
    };
    let long = |r: f64| stadium(r, 16.0, 0.0, 30.0);
    let mut cases = Vec::new();
    for r in [4.263, 4.255, 4.2, 4.0, 3.5] {
        cases.push((format!("Langloch {r}"), slotted(r), inner, r));
    }
    for r in [4.925, 4.93, 5.0, 5.5] {
        for (what, body) in [
            ("Langbolzen", &long as &dyn Fn(f64) -> Solid),
            ("Kante", &edge),
        ] {
            let s = body(r);
            for wall in cylinder_r(&s, r)
                .into_iter()
                .take(if r == 5.0 { 2 } else { 1 })
            {
                for span in [[0.0, 30.0], [5.0, 20.0]] {
                    if span[0] == 0.0 && r != 5.0 {
                        continue;
                    }
                    let what = format!("{what} {r} {span:?}");
                    let t = insert_at(&s, wall, outer, span);
                    let t = t.unwrap_or_else(|e| panic!("{what}: {e:?}"));
                    assert_sound(&t, &what);
                    let groove = (span[1] - span[0]) * (disc(outer.crest) - area(&outer));
                    assert_volume(&t, volume(&body(outer.crest)) - groove, 1e-6);
                }
            }
        }
    }
    for (what, s, f, r) in cases {
        for wall in cylinder_r(&s, r) {
            for span in [[0.0, 30.0], [5.0, 20.0]] {
                // Vor der Wand und zwischen den beiden Enden ist das Langloch schon leer.
                let c = f.crest;
                let empty = move |p: DVec3| p.x > 0.0 && p.x < 16.0 && p.y.abs() < c;
                let center = s.faces[wall].surface.frame().origin.with_z(0.0);
                let want = volume(&slotted(c)) - removed(&f, 0.0, span, &[void(center, empty)]);
                let what = format!("{what} {span:?}");
                let t = insert_at(&s, wall, f, span).unwrap_or_else(|e| panic!("{what}: {e:?}"));
                assert_sound(&t, &what);
                assert_volume(&t, want, 2e-5);
            }
        }
    }
}

/// Gebogenes Langloch: Neben dem runden Ende liegen Bögen statt Ebenen, der innere kleiner als die Wand.
/// Auch sie wandern auf das Maß der Spitze mit (nachgerechnet, nicht in Fusion gemessen).
#[test]
fn curved_slot_gets_its_thread_at_every_size() {
    let f = form(M10_INNER);
    let middle = 6.0;
    let center = DVec2::new(middle, 0.0);
    let slotted = |r: f64, inner: f64| {
        let block = extrude_at(rect(-15.0, -15.0, 25.0, 25.0), 0.0, 30.0);
        minus(&block, &extrude_at(curved_slot(r, inner).0, -1.0, 32.0))
    };
    // Leer ist das Viertel eines Rings mit den beiden runden Enden.
    for r in [4.263, 4.2, 3.5] {
        let inner = middle - r;
        let c = curved_slot(f.crest, inner).1;
        let empty = move |p: DVec3| {
            let q = p.truncate();
            let round = [DVec2::ZERO, DVec2::splat(middle)];
            let ring = q.distance(center) < middle + f.crest && q.distance(c) > inner;
            // Zwischen den Strahlen von der Mitte des inneren Bogens zu den beiden Enden.
            let between = c.perp_dot(q - c) > 0.0 && (round[1] - c).perp_dot(q - c) > 0.0;
            round.iter().any(|c| q.distance(*c) < f.crest) || ring && between
        };
        let s = slotted(r, inner);
        let walls = cylinder_r(&s, r);
        assert_eq!(walls.len(), 2);
        for wall in walls {
            let center = s.faces[wall].surface.frame().origin.with_z(0.0);
            let groove = removed(&f, 0.0, [0.0, 30.0], &[void(center, empty)]);
            let what = format!("{r} um {center}");
            let t = insert_at(&s, wall, f, [0.0, 30.0]);
            let t = t.unwrap_or_else(|e| panic!("{what}: {e:?}"));
            assert_sound(&t, &what);
            assert_volume(&t, volume(&slotted(f.crest, inner)) - groove, 2e-5);
        }
    }
}

fn arc(x: f64, y: f64, sweep: f64) -> Segment {
    Segment::Arc {
        center: DVec2::new(x, y),
        sweep,
    }
}

/// Oval aus vier Bögen: die Wand `r` um die Z-Achse, ihr gegenüber eine gleiche, dazwischen zwei
/// kleine Bögen. Auf dem Maß `crest` haben diese den Radius `small`; alle Mitten sind fest.
fn oval(r: f64, crest: f64, small: f64) -> ProfileLoop {
    let x: f64 = 2.0;
    let y = ((crest - small).powi(2) - x * x).sqrt();
    let a = y.atan2(x);
    ProfileLoop {
        start: DVec2::new(a.cos(), -a.sin()) * r,
        segments: vec![
            arc(0.0, 0.0, 2.0 * a),
            arc(x, y, PI - 2.0 * a),
            arc(2.0 * x, 0.0, 2.0 * a),
            arc(x, -y, PI - 2.0 * a),
        ],
    }
}

/// Liegt `p` neben dem Oval [`oval`] mit den Radien `crest` und `small`?
fn beside_oval(p: DVec2, crest: f64, small: f64) -> bool {
    let x: f64 = 2.0;
    let y = ((crest - small).powi(2) - x * x).sqrt();
    let a = y.atan2(x);
    let mirrored = DVec2::new(2.0 * x - p.x, p.y);
    let big: Vec<DVec2> = [p, mirrored]
        .into_iter()
        .filter(|q| q.y.atan2(q.x).abs() <= a)
        .collect();
    if big.is_empty() {
        p.distance(DVec2::new(x, y.copysign(p.y))) > small
    } else {
        big.iter().any(|q| q.length() > crest)
    }
}

/// Kosmetisch wachsen alle vier Bögen mit. Früher blieben die kleinen still stehen.
#[test]
fn ovals_inside_and_outside() {
    let mut wrong = Vec::new();
    // Im Loch steckt die Nut überall im Vollen und nimmt so viel weg wie am runden Loch. Außen liegt sie
    // an den kleinen Bögen im Freien (nachgerechnet, nicht in Fusion gemessen).
    let plate = |hole: ProfileLoop| {
        let plate = Profile {
            outer: rect(-12.0, -12.0, 16.0, 12.0),
            holes: vec![hole],
        };
        k().extrude(&plate, &Frame::WORLD, 20.0).unwrap()
    };
    let round = plate(ProfileLoop::circle(DVec2::ZERO, 4.263));
    let wall = cylinder_r(&round, 4.263)[0];
    let threaded = insert_at(&round, wall, form(M10_INNER), [4.0, 14.0]).unwrap();
    let groove = volume(&round) - volume(&threaded);
    for small in [0.3, 1.0, 2.0, 2.4, 2.8] {
        let bolts =
            [4.925, 5.0, 5.4].map(|r| (extrude_at(oval(r, 4.925, small), 0.0, 20.0), form(M10), r));
        let holes = [4.263, 4.2, 4.0].map(|r| {
            let hole = |r| plate(oval(r, 4.263, (0.8 * small).max(0.3)));
            (hole(r), form(M10_INNER), r)
        });
        for (s, f, r) in bolts.into_iter().chain(holes) {
            let walls = cylinder_r(&s, r);
            let near = |w: &Id<Face>| s.faces[*w].surface.frame().origin.x.abs() < 1e-9;
            let wall = walls.into_iter().find(near).unwrap();
            let got = insert_at(&s, wall, f, [4.0, 14.0]);
            let right = if f == form(M10_INNER) {
                let sized = plate(oval(4.263, 4.263, (0.8 * small).max(0.3)));
                let want = volume(&sized) - groove;
                got.as_ref().is_ok_and(|t| {
                    assert_sound(t, "Oval");
                    (volume(t) - want).abs() < 1e-3
                })
            } else {
                let sized = extrude_at(oval(4.925, 4.925, small), 0.0, 20.0);
                let empty = move |p: DVec3| beside_oval(p.truncate(), 4.925, small);
                let free = [void(DVec3::ZERO, empty)];
                let want = volume(&sized) - removed(&f, 0.0, [4.0, 14.0], &free);
                got.as_ref().is_ok_and(|t| {
                    assert_sound(t, "Oval");
                    // Mit den 24 Ringen von `removed` ist der Sollwert bis 0,027 mm³ zu klein (mit 2000
                    // Ringen nachgerechnet).
                    (volume(t) - want).abs() < 0.03
                })
            };
            if !right {
                let got = got.map(|t| volume(&t));
                wrong.push(format!("{small}, Wand {r}: {got:?}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// Bolzen mit Abflachung bei x = 3,8, 20 hoch, ihre Kanten mit `size` gerundet.
fn flattened(r: f64, size: f64) -> Solid {
    let s = minus(
        &cylinder(r, 0.0, 20.0),
        &extrude_at(rect(3.8, -9.0, 9.0, 9.0), -1.0, 22.0),
    );
    let edge = |p: DVec3| (p.x - 3.8).abs() < 1e-9 && p.y.abs() > 1.0 && p.z > 0.1 && p.z < 19.9;
    blend(&s, size, false, edge)
}

fn too_far() -> Result<f64, ThreadFormError> {
    let reason = tr!("kernel-thread-edge-too-far");
    Err(ThreadFormError::Trim(reason.to_string()))
}

/// Gerundete Kanten bleiben beim Schnitt stehen. Auf Nennmaß macht das fast nichts aus, weiter weg ist es
/// ein Fehler. Auf den Radius der Rundung kommt es nicht an.
#[test]
fn rounded_edges_need_a_wall_near_the_size() {
    let f = form(M10);
    // Mit Rundung 2,4 bis 3,0 am Bolzen Ø 10 vor der Änderung gemessen.
    for (size, want) in [(2.4, 1319.706), (2.6, 1318.762), (3.0, 1315.928)] {
        let thread = |r: f64| {
            let s = flattened(r, size);
            insert_at(&s, cylinder_r(&s, r)[0], f, [4.0, 14.0])
        };
        let t = thread(5.0).unwrap_or_else(|e| panic!("{size}: {e:?}"));
        assert_sound(&t, "Abflachung");
        assert_volume(&t, want, 1e-5);
        // Die Grenze liegt bei 0,105 Steigungen.
        let near = thread(f.crest + 0.157).unwrap_or_else(|e| panic!("{size}: {e:?}"));
        assert_sound(&near, "Grenze");
        for r in [f.crest + 0.158, 5.4] {
            assert_eq!(thread(r).map(|t| volume(&t)), too_far(), "{size}, {r}");
        }
    }
}

/// Bolzen oder Loch `r`, 20 hoch, mit einer Nut `y` = ±1.
fn grooved(inner: bool, r: f64) -> Solid {
    let groove = |x: [f64; 2]| slot([x[0], -1.0, -1.0], [x[1], 1.0, 21.0], 0.0);
    if inner {
        let block = extrude_at(rect(-12.0, -12.0, 12.0, 12.0), 0.0, 20.0);
        let hole = minus(&block, &cylinder(r, -1.0, 22.0));
        with(&hole, &[groove([2.0, 7.0])])
    } else {
        with(&cylinder(r, 0.0, 20.0), &[groove([3.0, 7.0])])
    }
}

/// Rundet oder fast die Kanten zwischen Nut und Wand `r`.
fn dress_groove(s: &Solid, r: f64, chamfer: bool) -> Solid {
    let edge =
        |p: DVec3| (p.truncate().length() - r).abs() < 1e-9 && p.x > 0.0 && p.z > 0.1 && p.z < 19.9;
    blend(s, 0.3, chamfer, edge)
}

/// Der Rat der Meldung hilft: erst die Wand auf das Nennmaß versetzen, dann runden, dann das Gewinde.
#[test]
fn a_far_wall_works_when_it_is_sized_before_rounding() {
    let tol = Tolerance::default();
    for (inner, f, r, to, want) in [
        (false, M10, 5.4, 5.0, 1327.527),
        (true, M10_INNER, 3.9, 4.188, 10176.590),
    ] {
        let s = grooved(inner, r);
        let by = -f64::abs(to - r);
        let sized = offset_walls(&s, &cylinder_r(&s, r), by, &tol, None).unwrap();
        let s = dress_groove(&sized[0], to, false);
        let t = insert_at(&s, cylinder_r(&s, to)[0], form(f), [4.0, 14.0]).unwrap();
        assert_sound(&t, "erst auf Maß");
        assert_volume(&t, want, 1e-6);
    }
}

/// Genau auf dem Maß der Spitze und an einer schrägen Stirn geht eine gerundete Nut nicht. Die Meldung nennt
/// beide Bedingungen; dass es geht, wenn sie erfüllt sind, prüft `grooves_with_rounded_edges_need_a_wall_near_the_size`.
#[test]
fn a_rounded_groove_names_what_it_needs() {
    let want = tr!("kernel-thread-cutout-rounded").to_string();
    for (inner, f, r) in [(false, M10, 4.925), (true, M10_INNER, 4.263)] {
        let s = dress_groove(&grooved(inner, r), r, false);
        let got = insert_at(&s, cylinder_r(&s, r)[0], form(f), [4.0, 14.0]);
        assert_eq!(reason(got), want, "innen {inner}");
    }
    let above = turned(&[(0.0, 0.0), (20.0, 0.0), (20.0, 9.0), (0.0, 9.0)]);
    let tilt = DMat4::from_translation(DVec3::Z * 18.0) * DMat4::from_rotation_y(0.2);
    let above = k().transform(&above, &tilt).unwrap();
    let s = dress_groove(&minus(&grooved(false, 5.0), &above), 5.0, false);
    let got = insert_at(&s, cylinder_r(&s, 5.0)[0], form(M10), [4.0, 14.0]);
    // Dort scheitert schon der Schnitt, mit eigenem Grund.
    assert!(!reason(got).is_empty());
}

/// Dasselbe an einer Nut in Bolzen und Loch. Scharfe Kanten gehen bei jedem Maß, die hier
/// geprüfte Fase 0,3 auch (sie fällt beim Aufmaß weg). Fase 0,6 an R 5,4 endet dagegen mit einem Fehler.
#[test]
fn grooves_with_rounded_edges_need_a_wall_near_the_size() {
    let mut wrong = Vec::new();
    for (inner, sizes) in [(false, [5.0, 5.4]), (true, [4.188, 3.9])] {
        let f = form(if inner { M10_INNER } else { M10 });
        for (r, far) in sizes.into_iter().zip([false, true]) {
            let s = grooved(inner, r);
            for (what, s, rounded) in [
                ("scharf", s.clone(), false),
                ("rund", dress_groove(&s, r, false), true),
                ("Fase", dress_groove(&s, r, true), false),
            ] {
                let got = insert_at(&s, cylinder_r(&s, r)[0], f, [4.0, 14.0]).map(|t| volume(&t));
                let as_wanted = if far && rounded {
                    got == too_far()
                } else {
                    got.is_ok()
                };
                if !as_wanted {
                    wrong.push(format!("innen {inner}, {what}, Wand {r}: {got:?}"));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// Eine Rundung aus zwei glatten Bögen erkennt der Kernel nicht als gerundete Kante. Sie wandert mit der
/// Wand auf Maß wie jeder glatte Nachbar (nachgerechnet, nicht in Fusion gemessen).
#[test]
fn an_edge_rounded_by_two_arcs_moves_along() {
    let f = form(M10);
    let bolt = |r: f64| {
        let extra = r - f.crest;
        let (a, b, s1, s2) = (0.8_f64, 0.4_f64, 1.0 + extra, 0.3 + extra);
        let c1 = DVec2::from_angle(a) * (r - s1);
        let c2 = c1 + DVec2::from_angle(b) * (s1 - s2);
        let line = Segment::Line {
            to: DVec2::new(c2.x + s2, c2.y),
        };
        let chain = ProfileLoop {
            start: DVec2::new(c2.x + s2, -c2.y),
            segments: vec![
                line,
                arc(c2.x, c2.y, b),
                arc(c1.x, c1.y, a - b),
                arc(0.0, 0.0, TAU - 2.0 * a),
                arc(c1.x, -c1.y, a - b),
                arc(c2.x, -c2.y, b),
            ],
        };
        extrude_at(chain, 0.0, 20.0)
    };
    // Rand des Umrisses, von der Achse aus gesehen: Winkel und Abstand.
    let sized = bolt(f.crest);
    let low = |e: &&Edge| {
        [e.t0, e.t1]
            .iter()
            .all(|t| e.curve.point(*t).z.abs() < 1e-9)
    };
    let mut rim: Vec<(f64, f64)> = sized
        .edges
        .iter()
        .map(|(_, e)| e)
        .filter(low)
        .flat_map(|e| {
            (0..4000).map(|i| e.curve.point(e.t0 + (e.t1 - e.t0) * f64::from(i) / 4000.0))
        })
        .map(|p| (p.y.atan2(p.x), p.truncate().length()))
        .collect();
    rim.sort_by(|a, b| a.0.total_cmp(&b.0));
    let outside = move |p: DVec3| {
        let angle = p.y.atan2(p.x);
        let i = rim.partition_point(|(a, _)| *a < angle).min(rim.len() - 1);
        p.truncate().length() > rim[i].1
    };
    let free = [void(DVec3::ZERO, outside)];
    let want = volume(&sized) - removed(&f, 0.0, [4.0, 14.0], &free);
    for r in [4.925, 5.0, 5.4] {
        let s = bolt(r);
        let t = insert_at(&s, cylinder_r(&s, r)[0], f, [4.0, 14.0]);
        let t = t.unwrap_or_else(|e| panic!("{r}: {e:?}"));
        assert_sound(&t, "zwei Bögen");
        assert_volume(&t, want, 5e-5);
    }
}

/// Unten ein runder Schaft, darüber ein Langbolzen mit demselben runden Ende: Nur dort schließen Ebenen
/// glatt an. Neben dem Gewinde stören sie nicht. Mit Überstand müssten sie mitwandern, das kann
/// `edit_faces` hier nicht; still stehen bleiben sie nie.
#[test]
fn smooth_neighbours_beside_the_thread() {
    let f = form(M10);
    let threaded = |r: f64| {
        let s = union(&cylinder(r, 0.0, 20.0), &stadium(r, 16.0, 20.0, 10.0));
        let near = |face: &Face| face.surface.frame().origin.x.abs() < 1e-9;
        let wall = cylinder_r(&s, r).into_iter().find(|w| near(&s.faces[*w]));
        (volume(&s), insert_at(&s, wall.unwrap(), f, [0.0, 12.0]))
    };
    let (before, t) = threaded(f.crest);
    let t = t.unwrap_or_else(|e| panic!("{e} ({e:?})"));
    assert_sound(&t, "Schaft");
    assert_volume(&t, before - removed(&f, 0.0, [0.0, 12.0], &[]), 2e-5);
    for r in [5.0, 5.4] {
        let got = threaded(r).1.map(|t| volume(&t));
        assert!(matches!(got, Err(ThreadFormError::Trim(_))), "{r}: {got:?}");
    }
}

/// Setzt das Gewinde an `body` (Wand mit dem Radius der Spitze und mit Überstand) ein, ohne Aussparung,
/// mit Nut und mit Querloch: Bei jedem Maß entsteht derselbe Körper. Nur mit `groove_fails` darf eine
/// Nut bei Überstand ein Fehler sein.
fn same_at_every_size(
    what: &str,
    body: impl Fn(f64) -> Solid,
    f: ThreadForm,
    oversized: &[f64],
    groove_fails: bool,
) {
    let span = [4.0, 18.0];
    let groove = slot([4.0, -1.0, -5.0], [9.0, 1.0, 40.0], 0.4);
    let hole = cross_hole(1.5, 11.0, 0.3, 0.0, 0.0);
    let cases = [
        ("glatt", vec![]),
        ("Nut", vec![groove]),
        ("quer", vec![hole]),
    ];
    for (cut, cutouts) in cases {
        let want = volume(&with(&body(f.crest), &cutouts)) - removed(&f, 0.0, span, &cutouts);
        for r in std::iter::once(f.crest).chain(oversized.iter().copied()) {
            let what = format!("{what}, {cut}, {r}");
            let s = with(&body(r), &cutouts);
            match insert_at(&s, cylinder_r(&s, r)[0], f, span) {
                Err(ThreadFormError::Trim(_)) if groove_fails && cut == "Nut" && r != f.crest => {}
                got => {
                    let t = got.unwrap_or_else(|e| panic!("{what}: {e:?}"));
                    assert_sound(&t, &what);
                    assert_volume(&t, want, 2e-5);
                }
            }
        }
    }
}

/// Rundung am Ende der Wand: Sie wandert mit, an einer Nut geht das nicht.
#[test]
fn rounded_end_of_a_bolt_moves_along() {
    let body = |r: f64| blend(&cylinder(r, 0.0, 24.0), 1.0, false, |p| p.z > 23.9);
    same_at_every_size("Rundung", body, form(M10), &[5.0, 5.4], true);
}

#[test]
fn rounded_end_of_a_hole_moves_along() {
    let body = |r: f64| {
        let block = extrude_at(rect(-12.0, -12.0, 12.0, 12.0), 0.0, 24.0);
        let s = minus(&block, &cylinder(r, -1.0, 30.0));
        let rim = |p: DVec3| p.z > 23.9 && p.truncate().length() < 6.0;
        blend(&s, 1.0, false, rim)
    };
    same_at_every_size("Rundung", body, form(M10_INNER), &[4.2, 3.8], true);
}

#[test]
fn round_bottom_of_a_hole_moves_along() {
    let body = |r: f64| {
        let block = extrude_at(rect(-12.0, -12.0, 12.0, 12.0), -12.0, 36.0);
        let ball = k().make_sphere(r).unwrap();
        minus(&block, &union(&ball, &cylinder(r, 0.0, 30.0)))
    };
    same_at_every_size("Kugel", body, form(M10_INNER), &[3.8], false);
}

/// Endet das Gewinde knapp unter der höchsten Stelle einer schrägen Stirn und läuft die Nut darunter
/// durch, hängt der Rest der Wand an nichts mehr: Er ist wirklich ein eigenes Stück, kein Rechenfehler.
/// Sein Volumen kommt aus der Formel für den Zylinderabschnitt.
#[test]
fn a_sliver_above_the_last_turn_is_real() {
    let f = form(M10);
    let (tilt, below) = (0.3_f64, 0.033);
    let r = f.crest;
    // Der Abschnitt beginnt im Abstand `y` von der Achse. Er ist schmaler als die Nut tief.
    let y = r - below / tilt.tan();
    assert!(y > f.root);
    let chord = (r * r - y * y).sqrt();
    let segment = r * r * (y / r).acos() - y * chord;
    let sliver = tilt.tan() * (2.0 / 3.0 * chord.powi(3) - y * segment);
    let tool = extrude_at(rect(-50.0, -50.0, 50.0, 50.0), 0.0, 50.0);
    let end = 12.0 + r * tilt.tan() - below;
    // Nach diesen Drehungen liegt einmal der stehende Gang, sonst die Nut unter der Stelle.
    for (turn, loose) in [(0.0, false), (90.0_f64, true), (180.0, true)] {
        let place = DMat4::from_rotation_z(turn.to_radians())
            * DMat4::from_translation(DVec3::new(0.0, 0.0, 12.0))
            * DMat4::from_rotation_x(tilt);
        let s = minus(&bolt(15.0), &k().transform(&tool, &place).unwrap());
        let t = threaded(&s, f, [0.0, end]);
        let lumps = split_lumps(&t, &Tolerance::default());
        assert_eq!(lumps.len(), if loose { 2 } else { 1 }, "{turn}°");
        if loose {
            let small = lumps.iter().map(volume).fold(f64::INFINITY, f64::min);
            assert!(
                (small - sliver).abs() < 1e-6 * sliver,
                "{small} statt {sliver}"
            );
        }
    }
}

/// T-B8: Ein Gewindeloch M6 quer durch ein modelliertes Gewinde M10 geht nicht. Das steht schon an
/// den Gängen fest, an die seine Wand stößt, ohne einen einzigen Schnitt (vorher bis über 60 s).
#[test]
fn a_hole_across_modeled_turns_is_refused_at_once() {
    let bolt = threaded(&bolt(20.0), form(M10), [0.0, 20.0]);
    let small = form([2.459, 3.05, 2.675, 1.0]);
    let places = [
        (10.0, 0.0, 0.0),
        (10.4, 0.0, 0.0),
        (10.75, 0.5, 0.0),
        (9.0, 1.7, 0.3),
        (10.0, 3.0, 1.0),
        (18.0, 0.0, 0.0),
    ];
    for (z, turn, aside) in places {
        let s = with(&bolt, &[cross_hole(small.crest, z, turn, 0.0, aside)]);
        let wall = cylinder_r(&s, small.crest)[0];
        let before = checks_for_tests();
        let got = insert_at(&s, wall, small, [0.0, 7.0]).map(|t| volume(&t));
        assert_eq!(
            got,
            Err(ThreadFormError::Trim(tr!("kernel-thread-into-bore")))
        );
        assert_eq!(checks_for_tests(), before, "{z} {turn} {aside}");
    }
}
