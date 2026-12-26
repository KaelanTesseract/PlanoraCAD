//! Verjüngung (Teilprojekt 13, Etappe 4). Sollwerte aus Fusion:
//! `docs/superpowers/specs/2026-12-26-tp13-verjuengung-messung.md` und Entwurf §9 (Fälle D).

mod face_common;
mod shell_common;

use face_common::*;
use planora_kernel::face_ops::{
    Cutter, FaceCutter, FaceOpError, MovingSide, TaperKind, TaperMode, TaperRequest, TaperSides,
    split_faces, taper_faces,
};
use planora_kernel::*;
use planora_math::{DMat4, DVec2, DVec3, Frame, Tolerance};
use shell_common::*;

const X: DVec3 = DVec3::X;
const Y: DVec3 = DVec3::Y;
const Z: DVec3 = DVec3::Z;

type Got = Result<Vec<Solid>, FaceOpError>;

fn run(s: &Solid, faces: &[Id<Face>], kind: TaperKind<'_>, pull: DVec3) -> Got {
    let req = TaperRequest {
        faces: faces.to_vec(),
        pull,
        kind,
    };
    taper_faces(s, &req, &Tolerance::default(), None)
}

/// Eine Seite an der Ebene durch `p` mit Normale `d`, Winkel in Grad.
fn one(s: &Solid, faces: &[Id<Face>], p: DVec3, d: DVec3, degrees: f64, mode: TaperMode) -> Got {
    let kind = TaperKind::Plane {
        frame: Frame::from_origin_normal(p, d),
        mode,
        sides: TaperSides::One(degrees.to_radians()),
    };
    run(s, faces, kind, d)
}

fn relative(s: &Solid, faces: &[Id<Face>], p: DVec3, d: DVec3, degrees: f64) -> Got {
    one(s, faces, p, d, degrees, TaperMode::Relative)
}

fn right(s: &Solid) -> Id<Face> {
    plane_at(s, X, 40.0)
}

fn sides(s: &Solid) -> Vec<Id<Face>> {
    faces_where(s, |_, n| n.z.abs() < 0.9)
}

/// Quader mit Bohrung r5 in der Mitte.
fn bore() -> Solid {
    minus(&quader(), &circle_at(20.0, 15.0, 5.0, -5.0, 30.0))
}

fn top_x(s: &Solid) -> f64 {
    s.vertices
        .iter()
        .filter(|(_, v)| v.point.z > 19.9)
        .map(|(_, v)| v.point.x)
        .fold(f64::MIN, f64::max)
}

#[test]
fn one_side_leans_the_whole_face() {
    let s = quader();
    let r = [right(&s)];
    let o = DVec3::ZERO;
    let b = expect("A1", relative(&s, &r, o, Z, 5.0), 23475.0680, 6);
    assert!((top_x(&b) - 38.2502).abs() < 1e-4);
    let b = expect("A3", relative(&s, &r, o, Z, -5.0), 24524.9320, 6);
    assert!((top_x(&b) - 41.7498).abs() < 1e-4);
    expect("A4", relative(&s, &r, o, -Z, 5.0), 24524.9320, 6);
    let lid = v3(0.0, 0.0, 20.0);
    let b = expect("A5", relative(&s, &r, lid, Z, 5.0), 24524.9320, 6);
    assert!((top_x(&b) - 40.0).abs() < 1e-9);
    let deckel = [top(&s)];
    // XZ hat in Fusion die Normale −Y oder Y; gemessen ist die Neigung nach innen.
    expect("A6", relative(&s, &deckel, o, Y, 5.0), 22425.2041, 6);
    expect("A9", relative(&s, &r, o, Z, 89.0), 418.9216, 5);
    let all = sides(&s);
    expect("D1", relative(&s, &all, o, Z, 5.0), 21631.9629, 6);
    expect("D1 um", relative(&s, &all, o, Z, -5.0), 26531.3281, 6);
    let z8 = v3(0.0, 0.0, 8.0);
    expect("D3b", relative(&s, &all, z8, Z, 5.0), 23532.9242, 6);
    let b = expect("D8", relative(&s, &all, o, Z, 60.0), 3897.1143, 5);
    let high = b.vertices.iter().map(|(_, v)| v.point.z);
    assert!((high.fold(0.0, f64::max) - 15.0 / 60f64.to_radians().tan()).abs() < 1e-9);
}

#[test]
fn cylinders_become_cones() {
    let c = circle_at(0.0, 0.0, 10.0, 0.0, 20.0);
    let o = DVec3::ZERO;
    expect(
        "D4",
        relative(&c, &cylinder_r(&c, 10.0), o, Z, 5.0),
        5247.8946,
        3,
    );
    let s = bore();
    let wall = cylinder_r(&s, 5.0);
    expect("G1", relative(&s, &wall, o, Z, 5.0), 21815.3720, 7);
    let both = [wall[0], right(&s)];
    expect("G3", relative(&s, &both, o, Z, 5.0), 21290.4400, 7);
    expect("G4", relative(&s, &wall, o, Z, -30.0), 23773.2751, 7);
}

#[test]
fn corner_rounds_keep_their_radius() {
    let s = quader_r(5.0, false);
    let all = sides(&s);
    let b = expect(
        "D5",
        relative(&s, &all, DVec3::ZERO, Z, 5.0),
        21207.0828,
        10,
    );
    assert_eq!(cylinder_r(&b, 5.0).len(), 4);
    // Nur die Ebenen gewählt: dasselbe, die Rundungen folgen.
    let flat = faces_where(&s, |_, n| n.x.abs().max(n.y.abs()) > 0.999);
    expect(
        "D5 Ebenen",
        relative(&s, &flat, DVec3::ZERO, Z, 5.0),
        21207.0828,
        10,
    );
}

/// Rauminhalt des Quaders 40×30×20 mit Eckrundungen `r`, alle Wände um `degrees` geneigt: Schnitt
/// je Höhe ist ein Rechteck, dessen Ecken Ellipsen sind.
fn leaned_rounded(r: f64, degrees: f64) -> f64 {
    let t = degrees.to_radians().tan();
    let area = |z: f64| (40.0 - 2.0 * z * t) * (30.0 - 2.0 * z * t);
    // Die Ecke fehlt so wie in Richtung ihrer schrägen Achse gesehen: gleich hoch, überall gleich.
    let n = [
        DVec3::new(1.0, 0.0, t).normalize(),
        DVec3::new(0.0, 1.0, t).normalize(),
    ];
    let half = 0.5 * n[0].dot(n[1]).acos();
    let missing = r * r * (half.tan() - half);
    let axis = n[0].cross(n[1]).normalize().z.abs();
    let full = 20.0 * (area(0.0) + 4.0 * area(10.0) + area(20.0)) / 6.0;
    full - 4.0 * missing / axis * 20.0
}

/// Der Weg der Ecke am Deckel darf ein Vielfaches des Radius sein.
#[test]
fn small_corner_rounds_follow_large_angles() {
    let mut bad = Vec::new();
    for r in [1.0, 2.0, 5.0] {
        let s = quader_r(r, false);
        for degrees in [5.0, 8.0, 15.0, 25.0, 30.0, -5.0, -15.0, -30.0] {
            let want = leaned_rounded(r, degrees);
            // Der Deckel ist dort nur noch 6,9 mm breit: kein Platz für zwei Rundungen.
            let no_room = r == 5.0 && degrees == 30.0;
            match relative(&s, &sides(&s), DVec3::ZERO, Z, degrees) {
                Err(FaceOpError::RoundTooBig) if no_room => {}
                Ok(b) if !no_room && (volume(&b[0]) - want).abs() < 1e-5 * want => {}
                Ok(b) => bad.push(format!("r {r}, {degrees}°: {} statt {want}", volume(&b[0]))),
                Err(e) => bad.push(format!("r {r}, {degrees}°: {e}")),
            }
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

/// Annahme: Eine Rundung am Deckel behält ihren Radius.
#[test]
fn a_round_on_the_lid_follows() {
    let s = blend(&quader(), 2.0, false, |m| {
        (m.x - 40.0).abs() < 1e-9 && (m.z - 20.0).abs() < 1e-9
    });
    let b = relative(&s, &[right(&s)], DVec3::ZERO, Z, 5.0).unwrap();
    assert_eq!(cylinder_r(&b[0], 2.0).len(), 1);
    assert!(volume(&b[0]) < 23475.0 && volume(&b[0]) > 23420.0);
}

#[test]
fn relative_adds_and_absolute_replaces() {
    let s = quader();
    let o = DVec3::ZERO;
    let b = relative(&s, &sides(&s), o, Z, 5.0).unwrap().remove(0);
    expect("D7", relative(&b, &sides(&b), o, Z, 3.0), 20275.5417, 6);
    let absolute = |s: &Solid, a| one(s, &sides(s), o, Z, a, TaperMode::Absolute);
    expect("D7b", absolute(&b, 3.0), 22561.8790, 6);
    expect("absolut 0", absolute(&b, 0.0), 24000.0, 6);
    let c = bore();
    let c5 = relative(&c, &cylinder_r(&c, 5.0), o, Z, 5.0)
        .unwrap()
        .remove(0);
    let wall = faces_where(&c5, |p, _| {
        v3(p.x - 20.0, p.y - 15.0, 0.0).length() < 9.0 && p.z > 0.1 && p.z < 19.9
    });
    let back = one(&c5, &wall, o, Z, 0.0, TaperMode::Absolute);
    let back = expect("Bohrung absolut 0", back, volume(&c), 7);
    assert_eq!(cylinder_r(&back, 5.0).len(), 1);
}

#[test]
fn zero_angle_changes_nothing() {
    let s = quader();
    expect(
        "A8",
        relative(&s, &[right(&s)], DVec3::ZERO, Z, 0.0),
        24000.0,
        6,
    );
}

#[test]
fn a_face_across_the_pull_is_refused() {
    let s = quader();
    for faces in [vec![top(&s)], vec![right(&s), top(&s)]] {
        let got = relative(&s, &faces, DVec3::ZERO, Z, 5.0);
        assert_eq!(got.unwrap_err(), FaceOpError::AcrossPull);
    }
}

#[test]
fn spheres_and_side_cylinders_are_refused() {
    let ball = k().make_sphere(10.0).unwrap();
    let f = ball.faces.iter().next().unwrap().0;
    let got = relative(&ball, &[f], DVec3::ZERO, Z, 5.0);
    assert_eq!(got.unwrap_err(), FaceOpError::TaperSurface);
    let c = circle_at(0.0, 0.0, 10.0, 0.0, 20.0);
    let got = relative(&c, &cylinder_r(&c, 10.0), DVec3::ZERO, X, 5.0);
    assert_eq!(got.unwrap_err(), FaceOpError::TaperSurface);
}

#[test]
fn turned_and_shifted_bodies_give_the_same_volume() {
    let m = DMat4::from_translation(v3(13.0, -7.0, 31.0))
        * DMat4::from_rotation_y(0.7)
        * DMat4::from_rotation_x(-0.4);
    let (o, d) = (m.transform_point3(DVec3::ZERO), m.transform_vector3(Z));
    let turned = |s: &Solid| moved(s, &m);
    let s = quader();
    let r = [right(&s)];
    expect("A1", relative(&turned(&s), &r, o, d, 5.0), 23475.0680, 6);
    let s = quader_r(5.0, false);
    let all = sides(&s);
    expect("D5", relative(&turned(&s), &all, o, d, 5.0), 21207.0828, 10);
    let s = bore();
    let wall = cylinder_r(&s, 5.0);
    expect("G1", relative(&turned(&s), &wall, o, d, 5.0), 21815.3720, 7);
}

/// Langloch: glatte Kette aus Ebenen und halben Zylindern, die zu Kegeln werden.
#[test]
fn a_slot_leans_as_a_whole() {
    let line = |x, y| Segment::Line {
        to: DVec2::new(x, y),
    };
    let arc = |x| Segment::Arc {
        center: DVec2::new(x, 15.0),
        sweep: planora_math::PI,
    };
    let slot = ProfileLoop {
        start: DVec2::new(15.0, 11.0),
        segments: vec![line(25.0, 11.0), arc(25.0), line(15.0, 19.0), arc(15.0)],
    };
    let s = minus(&quader(), &extrude_at(slot, -5.0, 30.0));
    let wall = faces_where(&s, |p, n| {
        n.z.abs() < 0.9 && p.x > 1.0 && p.x < 39.0 && p.y > 1.0 && p.y < 29.0
    });
    assert_eq!(wall.len(), 4);
    // Querschnitt bei z: 10·2r + π r² mit r = 4 + z·tan 5°.
    let t = 5f64.to_radians().tan();
    let (h, r) = (20.0, 4.0 + 20.0 * t);
    let hole =
        20.0 * (4.0 * h + t * h * h / 2.0) + planora_math::PI * h * (16.0 + 4.0 * r + r * r) / 3.0;
    let b = expect(
        "Langloch",
        relative(&s, &wall[..1], DVec3::ZERO, Z, 5.0),
        24000.0 - hole,
        10,
    );
    assert_eq!(
        b.faces
            .iter()
            .filter(|(_, f)| matches!(f.surface, Surface::Cone { .. }))
            .count(),
        2
    );
}

fn two(s: &Solid, faces: &[Id<Face>], h: f64, a: f64, b: f64) -> Got {
    let kind = TaperKind::Plane {
        frame: Frame::from_origin_normal(v3(0.0, 0.0, h), Z),
        mode: TaperMode::Relative,
        sides: TaperSides::Two(a.to_radians(), b.to_radians()),
    };
    run(s, faces, kind, Z)
}

#[test]
fn two_sides_split_at_the_plane() {
    let s = quader();
    let r = [right(&s)];
    expect("B6", two(&s, &r, 8.0, 5.0, 3.0), 23760.7130, 7);
    expect("B7", two(&s, &r, 8.0, -5.0, -3.0), 24239.2870, 7);
    expect("B8", two(&s, &r, 8.0, -5.0, -5.0), 24272.9646, 7);
    let all = sides(&s);
    expect("D2", two(&s, &all, 8.0, 5.0, 3.0), 22902.8378, 10);
    expect("D3", two(&s, &all, 8.0, 5.0, 5.0), 22749.0258, 10);
    let c = bore();
    expect(
        "G2",
        two(&c, &cylinder_r(&c, 5.0), 8.0, 5.0, 5.0),
        22125.4010,
        8,
    );
    let b = relative(&s, &r, DVec3::ZERO, Z, 10.0).unwrap().remove(0);
    let lean = faces_where(&b, |_, n| n.x > 0.9);
    let b = expect("J4", two(&b, &lean, 8.0, 3.0, 3.0), 22772.8284, 7);
    assert!((top_x(&b) - 35.819).abs() < 1e-3);
}

#[test]
fn a_plane_beside_the_face_splits_nothing() {
    let s = quader();
    let b = two(&s, &[right(&s)], -5.0, 5.0, 3.0).unwrap();
    assert_eq!((b.len(), b[0].faces.len()), (1, 6));
    assert!((top_x(&b[0]) - (40.0 - 25.0 * 5f64.to_radians().tan())).abs() < 1e-9);
}

/// Annahme: Eckrundungen werden an einer Fuge zu Kegeln, damit beide Seiten genau zusammenpassen.
#[test]
fn corner_rounds_meet_at_the_parting() {
    let s = quader_r(5.0, false);
    let t = |a: f64| a.to_radians().tan();
    // Querschnitt, dessen Seiten um d nach innen gerückt sind: Ecken mit Radius 5 − d.
    let cut = |d: f64| {
        let r = 5.0 - d;
        (40.0 - 2.0 * d) * (30.0 - 2.0 * d) - (4.0 - planora_math::PI) * r * r
    };
    let part = |h: f64, a: f64| h / 6.0 * (cut(0.0) + 4.0 * cut(h * t(a) / 2.0) + cut(h * t(a)));
    let want = part(12.0, 5.0) + part(8.0, 3.0);
    expect("ganz", two(&s, &sides(&s), 8.0, 5.0, 3.0), want, 18);
}

/// Gerade Linie in der yz-Ebene bei x = 40 oder (`flat`) Zug mit mehreren Punkten.
fn line(points: &[(f64, f64)]) -> FaceCutter<'static> {
    let frame = Frame::from_origin_normal(v3(40.0, 0.0, 0.0), X);
    let to = |p: &(f64, f64)| {
        let q = frame.to_local(v3(40.0, p.0, p.1));
        DVec2::new(q.x, q.y)
    };
    FaceCutter::Surface {
        cutter: Cutter::Sweep {
            frame,
            chain: ProfileLoop {
                start: to(&points[0]),
                segments: points[1..]
                    .iter()
                    .map(|p| Segment::Line { to: to(p) })
                    .collect(),
            },
        },
        extend: false,
    }
}

fn fixed(s: &Solid, points: &[(f64, f64)], sides: TaperSides) -> Got {
    let kind = TaperKind::Fixed {
        cutters: vec![line(points)],
        edges: vec![],
        sides,
    };
    run(s, &[right(s)], kind, Z)
}

const LEVEL: [(f64, f64); 2] = [(0.0, 8.0), (30.0, 8.0)];
const SLANTED: [(f64, f64); 2] = [(0.0, 6.0), (30.0, 12.0)];

#[test]
fn fixed_line_leans_one_or_both_sides() {
    let s = quader();
    let a = |d: f64| d.to_radians();
    let only = |d| TaperSides::One(a(d));
    let both = |d, e| TaperSides::Two(a(d), a(e));
    expect("B1", fixed(&s, &LEVEL, only(5.0)), 23811.0245, 7);
    expect("B4", fixed(&s, &LEVEL, only(-5.0)), 24188.9755, 7);
    expect("B2", fixed(&s, &LEVEL, both(5.0, 5.0)), 23727.0354, 7);
    expect("B3", fixed(&s, &LEVEL, both(5.0, 3.0)), 23760.7130, 7);
    expect("C1", fixed(&s, &SLANTED, only(5.0)), 23837.2711, 7);
    expect("C2", fixed(&s, &SLANTED, both(5.0, 5.0)), 23727.0354, 7);
    let long = [(-10.0, 8.0), (45.0, 8.0)];
    expect("C6", fixed(&s, &long, both(5.0, 5.0)), 23727.0354, 7);
}

fn edge_at(s: &Solid, p: DVec3) -> Id<Edge> {
    let hit = |e: &Edge| e.curve.point(0.5 * (e.t0 + e.t1)).distance(p) < 1e-6;
    s.edges.iter().find(|(_, e)| hit(e)).unwrap().0
}

fn moving(s: &Solid, points: &[(f64, f64)], d: f64, side: MovingSide, fixed: &[Id<Edge>]) -> Got {
    let kind = TaperKind::Moving {
        cutters: vec![line(points)],
        edges: vec![],
        angle: d.to_radians(),
        side,
        fixed: fixed.to_vec(),
    };
    run(s, &[right(s)], kind, Z)
}

#[test]
fn moving_line_keeps_the_outer_edge() {
    use MovingSide::{Above, Below, Both};
    let s = quader();
    let go = |d, side| moving(&s, &LEVEL, d, side, &[]);
    let b = expect("E1", go(5.0, Above), 24314.9592, 7);
    assert!((top_x(&b) - 40.0).abs() < 1e-9);
    expect("E2", go(5.0, Below), 24209.9728, 7);
    expect("E3", go(5.0, Both), 24356.9537, 7);
    expect("E4", go(-5.0, Above), 23685.0408, 7);
    expect("E5", go(-5.0, Below), 23790.0272, 7);
}

#[test]
fn fixed_edges_only_follow() {
    use MovingSide::{Above, Both};
    let s = quader();
    let (low, high) = (
        edge_at(&s, v3(40.0, 15.0, 0.0)),
        edge_at(&s, v3(40.0, 15.0, 20.0)),
    );
    expect("E7", moving(&s, &LEVEL, 5.0, Both, &[low]), 24314.9592, 7);
    expect("E8", moving(&s, &LEVEL, 5.0, Above, &[low]), 24314.9592, 7);
    expect(
        "oben fest",
        moving(&s, &LEVEL, 5.0, Both, &[high]),
        24209.9728,
        7,
    );
    let got = moving(&s, &LEVEL, 5.0, Both, &[low, high]);
    assert!(matches!(got, Err(FaceOpError::Unsupported(_))), "{got:?}");
}

/// Ein Zylinder mit wandernder Fuge: außen wird er in der Mitte dicker.
#[test]
fn a_cylinder_bulges_at_a_moving_parting() {
    let c = circle_at(0.0, 0.0, 10.0, 0.0, 20.0);
    let kind = TaperKind::Moving {
        cutters: vec![FaceCutter::Surface {
            cutter: Cutter::Plane(Frame::from_origin_normal(v3(0.0, 0.0, 8.0), Z)),
            extend: true,
        }],
        edges: vec![],
        angle: 5f64.to_radians(),
        side: MovingSide::Above,
        fixed: vec![],
    };
    let r = 10.0 + 12.0 * 5f64.to_radians().tan();
    let want = planora_math::PI / 3.0 * 20.0 * (100.0 + 10.0 * r + r * r);
    expect("Bauch", run(&c, &cylinder_r(&c, 10.0), kind, Z), want, 4);
}

#[test]
fn a_short_line_is_refused() {
    let s = quader();
    let got = fixed(&s, &[(5.0, 8.0), (20.0, 8.0)], TaperSides::One(0.1));
    assert_eq!(got.unwrap_err(), FaceOpError::ToolTooShort);
}

#[test]
fn bent_and_curved_lines_are_refused() {
    let s = quader();
    let one = TaperSides::One(0.1);
    let bend = fixed(&s, &[(0.0, 8.0), (15.0, 8.0), (30.0, 12.0)], one);
    assert_eq!(bend.unwrap_err(), FaceOpError::TaperCut);
    let step = [(0.0, 8.0), (15.0, 8.0), (15.0, 12.0), (30.0, 12.0)];
    assert_eq!(fixed(&s, &step, one).unwrap_err(), FaceOpError::TaperCut);
    let upright = [(15.0, 0.0), (15.0, 20.0)];
    assert_eq!(fixed(&s, &upright, one).unwrap_err(), FaceOpError::TaperCut);
    let round = circle_at(20.0, 15.0, 21.0, -5.0, 30.0);
    let wall = cylinder_r(&round, 21.0)[0];
    let kind = TaperKind::Fixed {
        cutters: vec![FaceCutter::Surface {
            cutter: Cutter::Face {
                solid: &round,
                face: wall,
            },
            extend: true,
        }],
        edges: vec![],
        sides: one,
    };
    let lid = [plane_at(&s, Y, 30.0)];
    // Der Zylinder schneidet die Rückseite nicht; eine Fläche ohne Fuge ist auch keine.
    assert!(run(&s, &lid, kind, Z).is_err());
}

#[test]
fn a_slanted_line_cannot_move() {
    let s = quader();
    let got = moving(&s, &SLANTED, 5.0, MovingSide::Above, &[]);
    assert_eq!(got.unwrap_err(), FaceOpError::TaperNotParallel);
}

#[test]
fn an_edge_works_as_parting_line() {
    let s = quader();
    let cut = split_faces(
        &s,
        &[right(&s)],
        &[line(&LEVEL)],
        &Tolerance::default(),
        None,
    );
    let s = cut.unwrap().solid;
    let parts = faces_where(&s, |p, n| n.x > 0.9 && p.x > 39.0);
    assert_eq!(parts.len(), 2);
    let upper = faces_where(&s, |p, n| n.x > 0.9 && p.z > 8.0);
    let go = |faces: &[Id<Face>], sides| {
        let kind = TaperKind::Fixed {
            cutters: vec![],
            edges: vec![edge_at(&s, v3(40.0, 15.0, 8.0))],
            sides,
        };
        run(&s, faces, kind, Z)
    };
    let a = 5f64.to_radians();
    expect("oben", go(&upper, TaperSides::One(a)), 23811.0245, 7);
    expect(
        "beide Stücke",
        go(&parts, TaperSides::One(a)),
        23811.0245,
        7,
    );
    expect(
        "symmetrisch",
        go(&parts, TaperSides::Two(a, a)),
        23727.0354,
        7,
    );
    let far = go(&[plane_at(&s, Y, 30.0)], TaperSides::One(a));
    assert_eq!(far.unwrap_err(), FaceOpError::TaperCut);
}

/// Rundungen rund um den Deckel (und an allen Kanten) folgen den geneigten Seiten.
#[test]
fn rounds_around_the_lid_follow() {
    let flat = |s: &Solid| {
        faces_where(s, |_, n| {
            n.z.abs() < 1e-6 && n.x.abs().max(n.y.abs()) > 0.999
        })
    };
    let lid = rounded(&quader(), 2.0, false);
    let b = relative(&lid, &flat(&lid), DVec3::ZERO, Z, 5.0).unwrap();
    assert_eq!((b.len(), b[0].faces.len()), (1, 10));
    assert_eq!(cylinder_r(&b[0], 2.0).len(), 4);
    // Oben fehlt je Kante etwas mehr als eine Viertelrundung (Winkel über 90°).
    let gone = 21631.9629 - volume(&b[0]);
    assert!(gone > 70.0 && gone < 115.0, "{gone}");
    let two = two(&lid, &flat(&lid), 8.0, 5.0, 3.0).unwrap();
    assert_eq!((two.len(), two[0].faces.len()), (1, 14));
    let ball = rounded(&quader(), 2.0, true);
    let b = relative(&ball, &flat(&ball), DVec3::ZERO, Z, 5.0).unwrap();
    assert_eq!((b.len(), b[0].faces.len()), (1, 26));
    let b = relative(&ball, &flat(&ball)[..1], DVec3::ZERO, Z, 5.0).unwrap();
    assert_eq!((b.len(), b[0].faces.len()), (1, 26));
}

/// Steile Wände einer Tasche treffen sich vor deren Boden.
#[test]
fn a_pocket_ends_in_a_tip() {
    let p = pocket();
    let wall = faces_where(&p, |q, n| {
        n.z.abs() < 0.1 && (q - v3(20.0, 15.0, 17.5)).abs().max_element() < 6.0
    });
    assert_eq!(wall.len(), 4);
    let deep = 5.0 / 60f64.to_radians().tan();
    let got = relative(&p, &wall, v3(0.0, 0.0, 20.0), Z, 60.0);
    expect("Spitze", got, 24000.0 - 100.0 * deep / 3.0, 10);
}
