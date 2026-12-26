//! Gewinde in eine Wand einsetzen (TP 11 Etappe 3): Enden, Nachbarn, Marken und spätere Schritte.
//! Volumen „Fusion“: gemessen in Fusion, Entwurf TP 11 §9.1.

mod face_common;
mod shell_common;

use face_common::{blend, circle_at, cylinder_r, faces_where};
use planora_kernel::face_ops::{Cutter, FaceCutter, split_faces};
use planora_kernel::thread_form::{ThreadCut, ThreadForm, ThreadFormError, insert_thread};
use planora_kernel::*;
use planora_math::nurbs::NurbsCurve;
use planora_math::{DMat4, DVec2, DVec3, Frame, PI, TAU, Tolerance};
use shell_common::{extrude_at, k, minus, rect, union, volume};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

const Z: DVec3 = DVec3::Z;
/// Größen: Spitze, Grund, Flanke, Steigung.
const M10: [f64; 4] = [4.925, 4.0705, 4.464, 1.5];
const M10_INNER: [f64; 4] = [4.263, 5.099, 4.558, 1.5];
const M20: [f64; 4] = [9.86, 8.344, 9.104, 2.5];

const CREST_WALL: &str = "wand";

fn form([crest, root, flank, pitch]: [f64; 4]) -> ThreadForm {
    ThreadForm {
        crest,
        root,
        flank,
        pitch,
        half_angle: 30f64.to_radians(),
        right_handed: true,
    }
}

/// Querschnitt des Gewindekörpers, innen des Kerns.
fn area(f: &ThreadForm) -> f64 {
    let (crest, root) = (f.half_width(f.crest), f.half_width(f.root));
    let flanks = (root - crest) * (f.crest.powi(2) + f.crest * f.root + f.root.powi(2)) / 3.0;
    f.crest.powi(2) * crest + f.root.powi(2) * (PI - root) + flanks
}

fn disc(r: f64) -> f64 {
    PI * r * r
}

/// Drehkörper um Z durch die Punkte (Radius, Höhe), die Wand trägt eine eigene Marke.
fn turned(points: &[(f64, f64)]) -> Solid {
    let p = |&(r, z): &(f64, f64)| DVec2::new(r, z);
    let chain = ProfileLoop {
        start: p(&points[0]),
        segments: points[1..]
            .iter()
            .map(|q| Segment::Line { to: p(q) })
            .collect(),
    };
    revolve(&chain, &Frame::WORLD, &Tolerance::default()).unwrap()
}

fn cylinder(r: f64, z: f64, h: f64) -> Solid {
    circle_at(0.0, 0.0, r, z, h)
}

/// Bolzen M10, Wand auf dem Maß der Spitze.
fn bolt(length: f64) -> Solid {
    cylinder(M10[0], 0.0, length)
}

/// Platte 20 × 20 × `h` mit Loch für M10.
fn plate(h: f64) -> Solid {
    let block = extrude_at(rect(-10.0, -10.0, 10.0, 10.0), 0.0, h);
    minus(&block, &cylinder(M10_INNER[0], -1.0, h + 2.0))
}

/// Die einzige Zylinderfläche mit dem Radius der Spitze.
fn wall(s: &Solid, f: &ThreadForm) -> Id<Face> {
    let walls = cylinder_r(s, f.crest);
    assert_eq!(walls.len(), 1, "Wände {walls:?}");
    walls[0]
}

fn insert(s: &Solid, f: ThreadForm, start: f64, end: f64) -> Result<Solid, ThreadFormError> {
    let cut = ThreadCut {
        form: f,
        start,
        end,
    };
    insert_thread(s, wall(s, &f), &cut, &Tolerance::default(), None)
}

/// Eingesetztes Gewinde; gültig und dicht.
fn threaded(s: &Solid, f: ThreadForm, start: f64, end: f64) -> Solid {
    let result = insert(s, f, start, end).unwrap_or_else(|e| panic!("{e} ({e:?})"));
    assert_sound(&result, "Gewinde");
    result
}

fn assert_sound(s: &Solid, what: &str) {
    validate(s).unwrap_or_else(|e| panic!("{what}: {e}"));
    let options = planora_mesh::TessellationOptions {
        chord_tolerance: 0.01,
    };
    let mesh = planora_mesh::tessellate(s, &options).unwrap_or_else(|e| panic!("{what}: {e}"));
    assert!(
        planora_mesh::is_watertight(&mesh, 1e-6),
        "{what}: nicht dicht"
    );
    let (exact, meshed) = (volume(s), mesh_volume(&mesh));
    assert!(
        (exact - meshed).abs() < 0.02 * exact,
        "{what}: Volumen {exact}, Netz {meshed}"
    );
}

fn mesh_volume(mesh: &planora_mesh::Mesh) -> f64 {
    let p = |i: u32| mesh.positions[i as usize];
    mesh.indices
        .as_chunks::<3>()
        .0
        .iter()
        .map(|t| p(t[0]).dot(p(t[1]).cross(p(t[2]))) / 6.0)
        .sum()
}

fn assert_volume(s: &Solid, want: f64, relative: f64) {
    let got = volume(s);
    assert!(
        (got - want).abs() <= relative * want,
        "Volumen {got}, erwartet {want}"
    );
}

fn assert_refused(s: &Solid, f: ThreadForm, start: f64, end: f64, want: ThreadFormError) {
    let got = insert(s, f, start, end).map(|s| s.faces.len());
    assert_eq!(got, Err(want), "{f:?} von {start} bis {end}");
}

fn faces_with_role<'a>(s: &'a Solid, role: &str) -> Vec<&'a Face> {
    s.faces
        .iter()
        .map(|(_, f)| f)
        .filter(|f| f.tag.as_ref().is_some_and(|t| t.role == role))
        .collect()
}

/// Höhe und Richtung (Z der Außennormale) der Flächen `gewinde:ende`, von unten nach oben.
fn flat_ends(s: &Solid) -> Vec<(f64, f64)> {
    let mut ends: Vec<_> = faces_with_role(s, "gewinde:ende")
        .into_iter()
        .map(|f| {
            let Surface::Plane { frame } = &f.surface else {
                panic!("Ende nicht eben: {:?}", f.surface);
            };
            let sense = if f.same_sense { 1.0 } else { -1.0 };
            (frame.origin.z, frame.z.z * sense)
        })
        .collect();
    ends.sort_by(|a, b| a.0.total_cmp(&b.0));
    ends
}

fn assert_ends(s: &Solid, want: &[(f64, f64)]) {
    let got = flat_ends(s);
    let same = got.len() == want.len()
        && got
            .iter()
            .zip(want)
            .all(|(g, w)| (g.0 - w.0).abs() < 1e-9 && (g.1 - w.1).abs() < 1e-9);
    assert!(same, "Enden {got:?}, erwartet {want:?}");
}

fn tilted() -> DMat4 {
    DMat4::from_translation(DVec3::new(30.0, -7.0, 12.0))
        * DMat4::from_rotation_x(2.1)
        * DMat4::from_rotation_z(0.4)
}

fn above(s: &Solid, z: f64) -> Solid {
    minus(
        s,
        &extrude_at(rect(-99.0, -99.0, 99.0, 99.0), z - 200.0, 200.0),
    )
}

fn below(s: &Solid, z: f64) -> Solid {
    minus(s, &extrude_at(rect(-99.0, -99.0, 99.0, 99.0), z, 200.0))
}

/// Mitte des Bogens mit Radius `r` in der Höhe `z`, der kürzer oder länger als ein halber Kreis ist.
fn arc_middle(s: &Solid, r: f64, z: f64) -> DVec3 {
    let found: Vec<DVec3> = s
        .edges
        .iter()
        .filter_map(|(_, e)| match &e.curve {
            Curve::Circle { frame, radius } => ((radius - r).abs() < 1e-9
                && (frame.origin.z - z).abs() < 1e-9)
                .then(|| e.curve.point(0.5 * (e.t0 + e.t1))),
            _ => None,
        })
        .collect();
    assert_eq!(found.len(), 1, "Bögen mit r {r} bei z {z}");
    found[0]
}

// --- Sollwerte aus Fusion ---

#[test]
fn bolt_with_chamfer() {
    let s = turned(&[
        (0.0, 0.0),
        (4.925, 0.0),
        (4.925, 29.0),
        (3.925, 30.0),
        (0.0, 30.0),
    ]);
    let t = threaded(&s, form(M10), 0.0, 29.0);
    assert_volume(&t, 1895.960, 2e-4);
    assert_ends(&t, &[(29.0, -1.0)]);
}

#[test]
fn part_length_from_the_lower_end() {
    let t = threaded(&bolt(30.0), form(M10), 0.0, 10.0);
    assert_volume(&t, 2156.495, 2e-4);
    assert_ends(&t, &[(10.0, -1.0)]);
}

#[test]
fn part_length_from_the_upper_end() {
    let t = threaded(&bolt(30.0), form(M10), 20.0, 30.0);
    assert_volume(&t, 2156.495, 2e-4);
    assert_ends(&t, &[(20.0, 1.0)]);
}

#[test]
fn bolt_on_head() {
    let s = union(&cylinder(8.0, 0.0, 5.0), &cylinder(4.925, 5.0, 20.0));
    let t = threaded(&s, form(M10), 0.0, 20.0);
    assert_volume(&t, 2270.230, 2e-4);
    assert_ends(&t, &[]);
}

#[test]
fn through_hole() {
    let t = threaded(&plate(20.0), form(M10_INNER), 0.0, 20.0);
    assert_volume(&t, 6663.563, 2e-4);
    assert_ends(&t, &[]);
}

// --- Enden, Lage und Marken ---

#[test]
fn offset_part_has_two_flat_ends() {
    let f = form(M10);
    let t = threaded(&bolt(30.0), f, 5.0, 15.0);
    assert_volume(&t, 10.0 * area(&f) + 20.0 * disc(f.crest), 1e-6);
    assert_ends(&t, &[(5.0, 1.0), (15.0, -1.0)]);
}

#[test]
fn offset_part_in_a_hole() {
    let f = form(M10_INNER);
    let t = threaded(&plate(20.0), f, 5.0, 15.0);
    let want = 8000.0 - 10.0 * area(&f) - 10.0 * disc(f.crest);
    assert_volume(&t, want, 1e-6);
    assert_ends(&t, &[(5.0, 1.0), (15.0, -1.0)]);
}

/// Der Gang hängt am unteren Ende der Wand, nicht am Anfang des Gewindes.
#[test]
fn thread_is_anchored_at_the_lower_end_of_the_wall() {
    let f = form(M10);
    for (start, angle) in [(0.0, 90.0), (3.5, 210.0)] {
        let t = threaded(&bolt(30.0), f, start, 17.0);
        // Mitte der Nut gegenüber der Mitte der Spitze.
        let groove = arc_middle(&t, f.root, start);
        let angle = f64::to_radians(angle);
        let want = DVec3::new(-f.root * angle.cos(), -f.root * angle.sin(), start);
        assert!(groove.distance(want) < 1e-9, "{groove} statt {want}");
    }
}

/// „Unten“ gilt im Rahmen der Wand; ein gedrehter Körper trägt sein Gewinde mit.
#[test]
fn thread_follows_a_moved_body() {
    let f = form(M10);
    let place = tilted();
    let moved = |s: &Solid| k().transform(s, &place).unwrap();
    let (a, b) = (
        threaded(&moved(&bolt(20.0)), f, 2.0, 9.0),
        moved(&threaded(&bolt(20.0), f, 2.0, 9.0)),
    );
    assert_volume(&a, volume(&b), 1e-9);
    let far = a.vertices.iter().find(|(_, v)| {
        b.vertices
            .iter()
            .all(|(_, w)| v.point.distance(w.point) > 1e-9)
    });
    assert!(far.is_none(), "Ecke {far:?} fehlt im bewegten Körper");
}

#[test]
fn thread_in_a_mirrored_body() {
    let f = form(M10_INNER);
    let mirror = DMat4::from_scale(DVec3::new(-1.0, 1.0, 1.0));
    let s = k().transform(&plate(20.0), &mirror).unwrap();
    for (start, end) in [(0.0, 20.0), (4.0, 20.0)] {
        let t = threaded(&s, f, start, end);
        let want = 8000.0 - (end - start) * area(&f) - (20.0 - end + start) * disc(f.crest);
        assert_volume(&t, want, 1e-6);
    }
}

#[test]
fn left_handed_thread() {
    let f = ThreadForm {
        right_handed: false,
        ..form(M10_INNER)
    };
    let t = threaded(&plate(20.0), f, 0.0, 12.0);
    let want = 8000.0 - 12.0 * area(&f) - 8.0 * disc(f.crest);
    assert_volume(&t, want, 1e-6);
}

/// Bohrgrund mit Kegel: ebenes Ende. Ebener Bohrgrund: Er bekommt den Umriss.
#[test]
fn thread_down_to_the_bottom_of_a_hole() {
    let f = form(M10_INNER);
    let block = cylinder(12.0, 0.0, 20.0);
    let cone = turned(&[(0.0, 5.0), (4.263, 8.0), (4.263, 21.0), (0.0, 21.0)]);
    for (tool, ends) in [
        (cone, vec![(8.0, 1.0)]),
        (cylinder(4.263, 8.0, 13.0), vec![]),
    ] {
        let s = minus(&block, &tool);
        let t = threaded(&s, f, 0.0, 12.0);
        assert_volume(&t, volume(&s) - 12.0 * (area(&f) - disc(f.crest)), 1e-6);
        assert_ends(&t, &ends);
    }
}

#[test]
fn thread_next_to_a_fillet() {
    let f = form(M10);
    let s = union(&cylinder(8.0, 0.0, 5.0), &cylinder(4.925, 5.0, 20.0));
    // Kehle am Kopf (konkav) und Rundung am freien Ende.
    let rim = |z: f64| {
        move |p: DVec3| (p.z - z).abs() < 1e-9 && (p.truncate().length() - 4.925).abs() < 1e-9
    };
    let s = blend(&s, 0.8, false, rim(5.0));
    let s = blend(&s, 0.6, false, rim(25.0));
    let t = threaded(&s, f, 0.0, 18.6);
    assert_volume(&t, volume(&s) - 18.6 * (disc(f.crest) - area(&f)), 1e-6);
    assert_ends(&t, &[(5.8, 1.0), (24.4, -1.0)]);
    let tori = |s: &Solid| -> Vec<(String, Option<FaceTag>)> {
        s.faces
            .iter()
            .filter(|(_, f)| matches!(f.surface, Surface::Torus { .. }))
            .map(|(_, f)| (format!("{:?} {:?}", f.surface, f.patch), f.tag.clone()))
            .collect()
    };
    assert_eq!(tori(&s).len(), 2);
    assert_eq!(tori(&s), tori(&t));
}

#[test]
fn crest_and_shaft_keep_the_wall_tag() {
    let tag = |role: &str| {
        Some(FaceTag {
            origin: 7,
            role: role.to_owned(),
        })
    };
    for (mut s, f) in [(bolt(30.0), form(M10)), (plate(30.0), form(M10_INNER))] {
        let w = wall(&s, &f);
        let ids: Vec<Id<Face>> = s.faces.iter().map(|(id, _)| id).collect();
        for id in ids {
            s.faces[id].tag = tag(if id == w { CREST_WALL } else { "sonst" });
        }
        let t = threaded(&s, f, 5.0, 15.0);
        // Zwei glatte Reste und die Spitze je Abschnitt.
        let crest = faces_with_role(&t, CREST_WALL);
        let sections = faces_with_role(&t, "gewinde:grund").len();
        assert_eq!(crest.len(), sections + 2);
        for face in crest {
            assert_eq!(face.tag, tag(CREST_WALL));
            let on_wall = matches!(face.surface, Surface::Cylinder { radius, .. }
                if (radius - f.crest).abs() < 1e-9);
            assert!(on_wall, "{:?}", face.surface);
        }
        for role in ["gewinde:flanke-a", "gewinde:flanke-b"] {
            assert_eq!(faces_with_role(&t, role).len(), sections, "{role}");
        }
        assert_eq!(faces_with_role(&t, "gewinde:ende").len(), 2);
        assert_eq!(faces_with_role(&t, "sonst").len(), s.faces.len() - 1);
        assert_eq!(t.faces.len(), 4 * sections + 4 + s.faces.len() - 1);
    }
}

/// Ohne Marke an der Wand haben auch Spitze und Rest keine.
#[test]
fn untagged_wall_stays_untagged() {
    let f = form(M10);
    let mut s = bolt(10.0);
    let w = wall(&s, &f);
    s.faces[w].tag = None;
    let t = threaded(&s, f, 0.0, 5.0);
    assert!(
        cylinder_r(&t, f.crest)
            .iter()
            .all(|id| t.faces[*id].tag.is_none())
    );
}

#[test]
fn both_walls_of_a_tube() {
    let (outer, inner) = (form(M20), form(M10_INNER));
    let s = minus(&cylinder(9.86, 0.0, 12.0), &cylinder(4.263, -1.0, 14.0));
    let want = 12.0 * (area(&outer) - area(&inner));
    for [first, second] in [[outer, inner], [inner, outer]] {
        let t = threaded(&threaded(&s, first, 0.0, 12.0), second, 0.0, 12.0);
        assert_volume(&t, want, 1e-6);
    }
}

/// Zweites Gewinde im glatten Rest: Dessen Rand besteht schon aus zwei Bögen.
#[test]
fn second_thread_on_the_smooth_rest() {
    let f = form(M10);
    let s = threaded(&bolt(30.0), f, 0.0, 8.0);
    let rest = faces_where(&s, |p, _| {
        p.z > 8.5 && (p.truncate().length() - f.crest).abs() < 1e-6
    });
    assert_eq!(rest.len(), 1);
    let insert = |start: f64| {
        let cut = ThreadCut {
            form: f,
            start,
            end: 22.0,
        };
        insert_thread(&s, rest[0], &cut, &Tolerance::default(), None)
    };
    let t = insert(4.0).unwrap();
    assert_sound(&t, "zweites Gewinde");
    assert_volume(&t, 26.0 * area(&f) + 4.0 * disc(f.crest), 1e-6);
    // Ohne Abstand liefen die Nuten ineinander.
    assert_eq!(insert(0.0).map(|_| ()), Err(ThreadFormError::Neighbour));
}

/// Eine Ecke des Spitzenbogens fällt genau oder fast auf die Naht der Wand (Winkel 0).
#[test]
fn corner_of_the_thread_on_the_seam() {
    let f = form(M10);
    for side in [-1.0, 1.0] {
        let turns = 0.75 + side * f.half_width(f.crest) / TAU;
        for shift in [0.0, 4e-8, 1e-5] {
            let z = (1.0 + turns) * f.pitch + shift;
            // Mit Fase ab der Höhe `z`, dann mit glattem Rest.
            let chamfered = turned(&[
                (0.0, 0.0),
                (4.925, 0.0),
                (4.925, z),
                (3.925, z + 1.0),
                (0.0, z + 1.0),
            ]);
            for s in [chamfered, bolt(z + 2.0)] {
                let t = threaded(&s, f, 0.0, z);
                assert_volume(&t, volume(&s) - z * (disc(f.crest) - area(&f)), 1e-6);
                assert_ends(&t, &[(z, -1.0)]);
            }
        }
    }
}

/// Geteilte Ebenen am Ende: Der Kreis der Wand besteht aus Bögen verschiedener Flächen.
#[test]
fn split_plane_at_the_end_of_the_wall() {
    let f = form(M10);
    let halves = |s: &Solid, z: f64| {
        let planes = faces_where(s, |p, n| (p.z - z).abs() < 1e-9 && n.z.abs() > 0.9);
        assert_eq!(planes.len(), 1);
        let through_axis = Frame {
            origin: DVec3::ZERO,
            x: Z,
            y: DVec3::X,
            z: DVec3::Y,
        };
        let cutter = FaceCutter::Surface {
            cutter: Cutter::Plane(through_axis),
            extend: false,
        };
        split_faces(s, &planes, &[cutter], &Tolerance::default(), None)
            .unwrap()
            .solid
    };
    let s = union(&cylinder(8.0, 0.0, 5.0), &cylinder(4.925, 5.0, 7.0));
    // Unter dem Kopf gibt es keine Teilungslinie im Gewinde, das Ende ist eine eigene Fläche.
    let t = threaded(&halves(&s, 5.0), f, 0.0, 7.0);
    assert_volume(&t, 7.0 * area(&f) + 5.0 * disc(8.0), 1e-6);
    assert_ends(&t, &[(5.0, 1.0)]);
    // An der freien Stirn liefe sie durch die Nut.
    let split = halves(&s, 12.0);
    assert_refused(&split, f, 0.0, 7.0, ThreadFormError::Neighbour);
}

// --- Kein Platz ---

#[test]
fn counterbore_smaller_than_the_root_is_refused() {
    let f = form(M10_INNER);
    let sunk = |r: f64| minus(&plate(20.0), &cylinder(r, 15.0, 9.0));
    for r in [4.4, 4.8, 5.099] {
        assert_refused(&sunk(r), f, 0.0, 15.0, ThreadFormError::Neighbour);
        // Mit Abstand zur Senkung bleibt der Körper heil.
        threaded(&sunk(r), f, 0.0, 14.0);
    }
    threaded(&sunk(5.2), f, 0.0, 15.0);
}

#[test]
fn head_smaller_than_the_root_is_refused() {
    // Hülse mit Innengewinde: ihre Stirn ist schmaler als die Nut tief.
    let f = form(M10_INNER);
    let sleeve = |r: f64| {
        let outer = turned(&[(0.0, 0.0), (8.0, 0.0), (8.0, 10.0), (r, 12.0), (0.0, 12.0)]);
        minus(&outer, &cylinder(4.263, -1.0, 14.0))
    };
    assert_refused(&sleeve(5.0), f, 0.0, 12.0, ThreadFormError::Neighbour);
    threaded(&sleeve(5.2), f, 0.0, 12.0);
}

#[test]
fn undercut_shallower_than_the_thread_is_refused() {
    let f = form(M10);
    let undercut = |r: f64| {
        turned(&[
            (0.0, 0.0),
            (8.0, 0.0),
            (8.0, 5.0),
            (r, 5.0),
            (r, 7.0),
            (4.925, 7.0),
            (4.925, 20.0),
            (0.0, 20.0),
        ])
    };
    assert_refused(&undercut(4.5), f, 0.0, 13.0, ThreadFormError::Neighbour);
    threaded(&undercut(3.5), f, 0.0, 13.0);
}

#[test]
fn bore_behind_the_wall_is_refused() {
    let f = form(M10);
    // Durchgehend, von oben, und eine Senkung, die den Rand der Wand trifft.
    for r in [4.07, 4.5, 4.9] {
        let tube = minus(&bolt(20.0), &cylinder(r, -1.0, 22.0));
        assert_refused(&tube, f, 0.0, 20.0, ThreadFormError::Neighbour);
        let blind = minus(&bolt(20.0), &cylinder(r, 12.0, 22.0));
        assert_refused(&blind, f, 0.0, 20.0, ThreadFormError::Neighbour);
        threaded(&blind, f, 0.0, 11.0);
    }
    threaded(
        &minus(&bolt(20.0), &cylinder(3.9, -1.0, 22.0)),
        f,
        0.0,
        20.0,
    );
    let dimple = turned(&[(0.0, 0.0), (4.925, 0.0), (4.925, 20.0), (0.0, 16.0)]);
    assert_refused(&dimple, f, 0.0, 20.0, ThreadFormError::Neighbour);
    threaded(&dimple, f, 0.0, 15.0);
}

#[test]
fn thin_tube_is_refused() {
    let f = form(M10_INNER);
    let tube = |r: f64| minus(&cylinder(r, 0.0, 10.0), &cylinder(4.263, -1.0, 12.0));
    for r in [4.27, 4.6, 5.0, 5.099] {
        assert_refused(&tube(r), f, 0.0, 10.0, ThreadFormError::Neighbour);
    }
    threaded(&tube(5.15), f, 0.0, 10.0);
}

/// Außermittige Außenwand und Seitenflächen einer schmalen Platte.
#[test]
fn outer_wall_off_centre_is_refused() {
    let f = form(M10_INNER);
    let ring = |r: f64| {
        minus(
            &circle_at(0.5, 0.0, r, 0.0, 10.0),
            &cylinder(4.263, -1.0, 12.0),
        )
    };
    assert_refused(&ring(5.4), f, 0.0, 10.0, ThreadFormError::Neighbour);
    threaded(&ring(5.8), f, 0.0, 10.0);
    let bar = |w: f64| {
        let block = extrude_at(rect(-12.0, -w, 12.0, w), 0.0, 10.0);
        minus(&block, &cylinder(4.263, -1.0, 12.0))
    };
    assert_refused(&bar(4.8), f, 0.0, 10.0, ThreadFormError::Neighbour);
    threaded(&bar(5.3), f, 0.0, 10.0);
}

#[test]
fn bore_next_to_the_thread_is_refused() {
    let f = form(M10_INNER);
    let beside = |x: f64| minus(&plate(20.0), &circle_at(x, 0.0, 1.5, -1.0, 22.0));
    assert_refused(&beside(6.2), f, 0.0, 20.0, ThreadFormError::Neighbour);
    threaded(&beside(6.8), f, 0.0, 20.0);
    // Sackloch von der Seite: Alle seine Kanten liegen weit weg, nur der Boden kommt nahe.
    let from_the_side = |x: f64| {
        let along_x = Frame {
            origin: DVec3::new(x, 0.0, 9.3),
            x: DVec3::Y,
            y: Z,
            z: DVec3::X,
        };
        let profile = Profile {
            outer: ProfileLoop::circle(DVec2::ZERO, 2.5),
            holes: vec![],
        };
        minus(
            &plate(20.0),
            &k().extrude(&profile, &along_x, 20.0).unwrap(),
        )
    };
    assert_refused(
        &from_the_side(4.6),
        f,
        0.0,
        20.0,
        ThreadFormError::Neighbour,
    );
    // Das Gewinde endet unter dem Loch.
    threaded(&from_the_side(4.6), f, 0.0, 6.0);
    threaded(&from_the_side(5.4), f, 0.0, 20.0);
}

/// Hohlraum im Bolzen, dessen Rand das Gewinde nirgends mit einer Kante erreicht.
#[test]
fn cavity_behind_the_wall_is_refused() {
    let f = form(M10);
    let with_ball = |x: f64| {
        let ball = k().make_sphere(1.0).unwrap();
        let place = DMat4::from_translation(DVec3::new(x, 0.0, 10.0));
        minus(&bolt(20.0), &k().transform(&ball, &place).unwrap())
    };
    assert_refused(&with_ball(3.4), f, 0.0, 20.0, ThreadFormError::Neighbour);
    threaded(&with_ball(2.8), f, 0.0, 20.0);
}

/// Gerade Wand als Freiformfläche neben dem Loch.
#[test]
fn freeform_face_next_to_the_thread() {
    let f = form(M10_INNER);
    let block = |y: f64| {
        let p = |x: f64, y: f64| DVec3::new(x, y, 0.0);
        let control = vec![p(12.0, y), p(4.0, y - 0.9), p(-4.0, y + 0.9), p(-12.0, y)];
        let knots = vec![0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0];
        let curve = NurbsCurve::new(3, knots, control, vec![1.0; 4]).unwrap();
        let outer = ProfileLoop {
            start: DVec2::new(-12.0, -8.0),
            segments: vec![
                Segment::Line {
                    to: DVec2::new(12.0, -8.0),
                },
                Segment::Line {
                    to: DVec2::new(12.0, y),
                },
                Segment::Nurbs {
                    curve: Arc::new(curve),
                },
                Segment::Line {
                    to: DVec2::new(-12.0, -8.0),
                },
            ],
        };
        minus(&extrude_at(outer, 0.0, 10.0), &cylinder(4.263, -1.0, 12.0))
    };
    assert_refused(&block(4.9), f, 0.0, 10.0, ThreadFormError::Neighbour);
    // Auch zwischen den Stirnen, wo keine Kante in der Nähe ist.
    assert_refused(&block(4.9), f, 3.0, 7.0, ThreadFormError::Neighbour);
    threaded(&block(5.6), f, 0.0, 10.0);
}

/// Das zweite Gewinde im Rohr träfe den Grund des ersten.
#[test]
fn roots_that_meet_in_a_tube_are_refused() {
    let inner = form(M10_INNER);
    let outer = form([5.9, 5.04, 5.45, 1.5]);
    let s = minus(&cylinder(5.9, 0.0, 9.0), &cylinder(4.263, -1.0, 11.0));
    for [first, second] in [[outer, inner], [inner, outer]] {
        let t = threaded(&s, first, 0.0, 9.0);
        assert_refused(&t, second, 0.0, 9.0, ThreadFormError::Neighbour);
    }
}

// --- Falsche Wand und falsche Länge ---

#[test]
fn unsuitable_walls_are_refused() {
    let tol = Tolerance::default();
    let try_on = |s: &Solid, face: Id<Face>, f: ThreadForm| {
        let cut = ThreadCut {
            form: f,
            start: 0.0,
            end: 5.0,
        };
        insert_thread(s, face, &cut, &tol, None).map(|_| ())
    };
    let refused = Err(ThreadFormError::Wall);
    let s = bolt(20.0);
    let w = wall(&s, &form(M10));
    let plane = s.faces.iter().map(|(id, _)| id).find(|id| *id != w);
    assert_eq!(try_on(&s, plane.unwrap(), form(M10)), refused, "Ebene");
    assert_eq!(try_on(&s, w, form(M20)), refused, "anderer Radius");
    let inverted = form([4.925, 5.76, 5.22, 1.5]);
    assert_eq!(try_on(&s, w, inverted), refused, "Innengewinde außen");

    let along_x = Frame {
        origin: DVec3::new(-20.0, 0.0, 10.0),
        x: DVec3::Y,
        y: Z,
        z: DVec3::X,
    };
    let profile = Profile {
        outer: ProfileLoop::circle(DVec2::ZERO, 1.5),
        holes: vec![],
    };
    let cross_hole = minus(&s, &k().extrude(&profile, &along_x, 40.0).unwrap());
    let half = minus(&s, &extrude_at(rect(-9.0, 0.5, 9.0, 9.0), -1.0, 30.0));
    let slanted = {
        let block = extrude_at(rect(-50.0, -50.0, 50.0, 50.0), 0.0, 50.0);
        let place =
            DMat4::from_translation(DVec3::new(0.0, 0.0, 15.0)) * DMat4::from_rotation_x(0.3);
        minus(&s, &k().transform(&block, &place).unwrap())
    };
    for (what, s) in [
        ("Querloch", cross_hole),
        ("halb", half),
        ("schräg", slanted),
    ] {
        for w in cylinder_r(&s, 4.925) {
            assert_eq!(try_on(&s, w, form(M10)), refused, "{what}");
        }
    }
}

#[test]
fn unsuitable_lengths_are_refused() {
    let (s, f) = (bolt(20.0), form(M10));
    for (start, end) in [(0.0, 20.001), (-0.001, 10.0), (0.0, f64::NAN)] {
        assert_refused(&s, f, start, end, ThreadFormError::Wall);
    }
    assert_refused(&s, f, 5.0, 5.0, ThreadFormError::TooShort);
    assert_refused(&s, f, 9.0, 5.0, ThreadFormError::TooShort);
    let long = cylinder(4.925, 0.0, 310.0);
    assert_refused(&long, f, 0.0, 310.0, ThreadFormError::TooManyTurns);
    // Rundungsreste an den Enden der Wand zählen als ganze Länge.
    let t = threaded(&s, f, -1e-7, 20.0 + 1e-7);
    assert_ends(&t, &[]);
}

#[test]
fn cancelling_stops_the_insertion() {
    let s = bolt(20.0);
    let f = form(M10);
    let cut = ThreadCut {
        form: f,
        start: 0.0,
        end: 20.0,
    };
    let stop = AtomicBool::new(true);
    let got = insert_thread(&s, wall(&s, &f), &cut, &Tolerance::default(), Some(&stop));
    assert_eq!(got.map(|_| ()), Err(ThreadFormError::Cancelled));
}

// --- Spätere Schritte ---

#[test]
fn cut_at_the_underside_of_the_head() {
    let f = form(M10);
    let s = union(&cylinder(8.0, 0.0, 5.0), &cylinder(4.925, 5.0, 9.0));
    let t = threaded(&s, f, 0.0, 9.0);
    for (part, want) in [
        (below(&t, 5.0), 5.0 * disc(8.0)),
        (above(&t, 5.0), 9.0 * area(&f)),
    ] {
        assert_sound(&part, "Schnitt am Kopf");
        assert_volume(&part, want, 1e-5);
    }
}

/// Schnitt genau am Ende eines Teilgewindes, von oben und von unten, auch schräg im Raum.
fn check_cut_at_the_end(length: f64, place: DMat4) {
    let f = form(M10);
    let placed = |s: &Solid| k().transform(s, &place).unwrap();
    let above = |z: f64| placed(&extrude_at(rect(-99.0, -99.0, 99.0, 99.0), z, 200.0));
    let low = placed(&threaded(&bolt(12.0), f, 0.0, length));
    let high = placed(&threaded(&bolt(12.0), f, 12.0 - length, 12.0));
    let rest = (12.0 - length) * disc(f.crest);
    for (s, z, op, want) in [
        (&low, length, BoolOp::Difference, length * area(&f)),
        (&low, length, BoolOp::Intersection, rest),
        (
            &high,
            12.0 - length,
            BoolOp::Intersection,
            length * area(&f),
        ),
        (&high, 12.0 - length, BoolOp::Difference, rest),
    ] {
        let part = k().boolean(s, &above(z), op).unwrap();
        assert_sound(&part, "Schnitt am Gewindeende");
        assert_volume(&part, want, 1e-5);
    }
}

macro_rules! cuts_at_the_end_of_the_thread {
    ($($name:ident: $length:expr, $place:expr;)*) => {$(
        #[test]
        fn $name() {
            check_cut_at_the_end($length, $place);
        }
    )*};
}

// Bei diesen Längen scheiterte der Schnitt, solange die Flankenfläche genau am Ende aufhörte.
cuts_at_the_end_of_the_thread! {
    cut_at_the_end_after_two_turns: 3.0, DMat4::IDENTITY;
    cut_at_the_end_after_six_turns: 9.0, DMat4::IDENTITY;
    cut_at_the_end_between_turns: 6.3, DMat4::IDENTITY;
    cut_at_the_end_tilted: 5.0, tilted();
    cut_at_the_end_tilted_between_turns: 6.5, tilted();
}

/// Schnitt 0,025 Steigungen hinter dem Gewindeende. Dort hörte die Flankenfläche einmal auf, und
/// der Schnitt scheiterte. `size`: Radius der Spitze und Steigung, `head`: Kopf statt glattem Rest.
fn check_cut_just_behind_the_end(size: [f64; 2], turns: f64, right_handed: bool, head: bool) {
    let [crest, pitch] = size;
    let f = ThreadForm {
        right_handed,
        ..form([crest, crest - 0.57 * pitch, crest - 0.3 * pitch, pitch])
    };
    let length = turns * pitch;
    let radius = if head { 2.0 * crest } else { crest };
    let behind = 0.025 * pitch;
    // Oben und unten: Das Gewinde endet oder beginnt dort.
    let [top, bottom] = [[0.0, length], [-pitch, 0.0]].map(|[from, to]| {
        if head {
            let shaft = cylinder(crest, 0.0, length);
            union(
                &shaft,
                &cylinder(radius, if from < 0.0 { from } else { to }, pitch),
            )
        } else {
            cylinder(crest, from, length + pitch)
        }
    });
    let want = length * area(&f) + behind * disc(radius);
    let start = if head { 0.0 } else { pitch };
    let part = below(&threaded(&top, f, 0.0, length), length + behind);
    assert_sound(&part, "Schnitt über dem Ende");
    assert_volume(&part, want, 1e-5);
    let part = above(&threaded(&bottom, f, start, start + length), -behind);
    assert_sound(&part, "Schnitt unter dem Anfang");
    assert_volume(&part, want, 1e-5);
}

macro_rules! cuts_just_behind_the_end {
    ($($name:ident: $size:expr, $turns:expr, $right:expr, $head:expr;)*) => {$(
        #[test]
        fn $name() {
            check_cut_just_behind_the_end($size, $turns, $right, $head);
        }
    )*};
}

cuts_just_behind_the_end! {
    cut_just_behind_the_end_in_the_shaft: [4.97, 1.5], 3.0, true, false;
    cut_just_behind_the_end_in_the_shaft_between_turns: [7.97, 2.0], 3.4, true, false;
    cut_just_behind_the_end_in_the_shaft_left: [4.97, 1.5], 3.0, false, false;
    cut_just_behind_the_end_in_the_head: [4.97, 1.5], 3.0, true, true;
    cut_just_behind_the_end_in_the_head_between_turns: [17.97, 4.0], 3.4, true, true;
    cut_just_behind_the_end_in_the_head_left: [17.97, 4.0], 3.4, false, true;
}

/// Ein Rest unter 0,01 mm wäre für jeden späteren Schnitt zu schmal: Das Gewinde rastet ein.
fn check_tiny_rest(s: &Solid, f: ThreadForm) {
    let whole = volume(&threaded(s, f, 0.0, 6.0));
    for gap in [2e-6, 1e-5, 1e-3] {
        for (start, end) in [(0.0, 6.0 - gap), (gap, 6.0), (gap, 6.0 - gap)] {
            let t = threaded(s, f, start, end);
            assert_ends(&t, &[]);
            assert_volume(&t, whole, 1e-9);
            assert_volume(&below(&t, 2.5), whole * 2.5 / 6.0, 1e-5);
        }
    }
}

#[test]
fn tiny_rest_joins_the_thread_on_a_bolt() {
    check_tiny_rest(&bolt(6.0), form(M10));
}

#[test]
fn tiny_rest_joins_the_thread_in_a_hole() {
    check_tiny_rest(&plate(6.0), form(M10_INNER));
}

/// Ein breiterer Rest bleibt stehen und lässt sich schneiden.
#[test]
fn narrow_rest_can_still_be_cut() {
    let f = form(M10);
    let t = threaded(&bolt(9.0), f, 0.02, 8.98);
    assert_ends(&t, &[(0.02, 1.0), (8.98, -1.0)]);
    let part = below(&t, 4.0);
    assert_sound(&part, "Schnitt");
    assert_volume(&part, 3.98 * area(&f) + 0.02 * disc(f.crest), 1e-5);
}

/// Auch zwischen zwei Gewinden bleibt kein haarfeiner Rest: Ihre Nuten liefen ineinander.
#[test]
fn tiny_rest_between_two_threads_is_refused() {
    let f = form(M10);
    let s = threaded(&bolt(14.0), f, 5.0, 9.0);
    let rests = |upper: bool| {
        let found = faces_where(&s, |p, _| {
            let on_wall = (p.truncate().length() - f.crest).abs() < 1e-6;
            on_wall && if upper { p.z > 9.5 } else { p.z < 4.5 }
        });
        assert_eq!(found.len(), 1);
        found[0]
    };
    let insert = |upper: bool, start: f64, end: f64| {
        let cut = ThreadCut {
            form: f,
            start,
            end,
        };
        insert_thread(&s, rests(upper), &cut, &Tolerance::default(), None)
    };
    for gap in [2e-6, 1e-5, 1e-3] {
        for got in [insert(true, gap, 4.0), insert(false, 1.0, 5.0 - gap)] {
            assert_eq!(got.map(|_| ()), Err(ThreadFormError::Neighbour), "{gap}");
        }
        // Am freien Ende des Rests rastet auch das zweite Gewinde ein.
        let t = insert(true, 1.0, 5.0 - gap).unwrap();
        assert_ends(&t, &[(5.0, 1.0), (9.0, -1.0), (10.0, 1.0)]);
        let part = below(&t, 12.0);
        assert_sound(&part, "Schnitt durch das zweite Gewinde");
        assert_volume(&part, 6.0 * area(&f) + 6.0 * disc(f.crest), 1e-5);
    }
}

#[test]
fn head_and_its_chamfer_after_the_thread() {
    let f = form(M10);
    let t = union(&threaded(&bolt(9.0), f, 0.0, 9.0), &cylinder(8.0, 9.0, 5.0));
    let rim = |p: DVec3| (p.z - 14.0).abs() < 1e-9 && (p.truncate().length() - 8.0).abs() < 1e-9;
    let t = blend(&t, 1.0, true, rim);
    assert_sound(&t, "Kopf mit Fase");
    let cone = PI * (64.0 + 56.0 + 49.0) / 3.0;
    assert_volume(&t, 9.0 * area(&f) + 4.0 * disc(8.0) + cone, 1e-5);
}

#[test]
fn head_after_the_thread() {
    let f = form(M10);
    let t = union(&threaded(&bolt(9.0), f, 0.0, 9.0), &cylinder(8.0, 9.0, 5.0));
    assert_sound(&t, "Kopf");
    assert_volume(&t, 9.0 * area(&f) + 5.0 * disc(8.0), 1e-5);
}

#[test]
fn chamfer_move_and_mirror_after_the_thread() {
    let f = form(M10);
    let s = union(&cylinder(8.0, 0.0, 5.0), &cylinder(4.925, 5.0, 9.0));
    let t = threaded(&s, f, 0.0, 9.0);
    let rim = |p: DVec3| p.z.abs() < 1e-9 && (p.truncate().length() - 8.0).abs() < 1e-9;
    let chamfered = blend(&t, 1.0, true, rim);
    assert_sound(&chamfered, "Fase");
    let cone = PI * (64.0 + 56.0 + 49.0) / 3.0;
    let want = 9.0 * area(&f) + 4.0 * disc(8.0) + cone;
    assert_volume(&chamfered, want, 1e-6);
    for m in [
        DMat4::from_translation(DVec3::new(11.0, -3.0, 8.0)) * DMat4::from_rotation_y(0.7),
        DMat4::from_scale(DVec3::new(1.0, 1.0, -1.0)),
    ] {
        let moved = k().transform(&chamfered, &m).unwrap();
        assert_sound(&moved, "bewegt");
        assert_volume(&moved, want, 1e-6);
    }
}
