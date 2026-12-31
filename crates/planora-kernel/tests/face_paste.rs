//! Flächen kopieren und einsetzen (TP 12, Etappe 4). Sollwerte aus Fusion:
//! `2026-12-26-tp12-muster-messung.md`, „Nachmessung für Etappe 4“.

mod face_common;
mod shell_common;

use face_common::*;
use planora_kernel::face_ops::{FaceOpError, face_groups, paste_tool};
use planora_kernel::*;
use planora_math::{DMat4, DVec2, DVec3, Frame, Tolerance};
use shell_common::*;
use std::f64::consts::PI;

const TOL: Tolerance = Tolerance {
    linear: 1e-6,
    angular: 1e-9,
};

/// Zug in der xz-Ebene, 40 tief (y von 0 bis 40).
fn side(points: &[(f64, f64)]) -> Solid {
    let outer = ProfileLoop::polygon(
        &points
            .iter()
            .map(|p| DVec2::new(p.0, p.1))
            .collect::<Vec<_>>(),
    )
    .unwrap();
    let frame = Frame {
        origin: v3(0.0, 40.0, 0.0),
        x: DVec3::X,
        y: DVec3::Z,
        z: -DVec3::Y,
    };
    k().extrude(
        &Profile {
            outer,
            holes: vec![],
        },
        &frame,
        40.0,
    )
    .unwrap()
}

fn plate() -> Solid {
    side(&[(0.0, 0.0), (100.0, 0.0), (100.0, 10.0), (0.0, 10.0)])
}

/// Ab x = 50 so hoch wie `z`.
fn stepped(z: f64) -> Solid {
    side(&[
        (0.0, 0.0),
        (100.0, 0.0),
        (100.0, z),
        (50.0, z),
        (50.0, 10.0),
        (0.0, 10.0),
    ])
}

fn slope() -> Solid {
    side(&[(0.0, 0.0), (100.0, 0.0), (100.0, 30.0), (0.0, 10.0)])
}

/// Steg links, Schenkel z 0..10 und ab `z` bis 30.
fn channel(thick: f64) -> Solid {
    let mut points = vec![
        (0.0, 0.0),
        (100.0, 0.0),
        (100.0, 10.0),
        (10.0, 10.0),
        (10.0, 20.0),
        (60.0, 20.0),
        (60.0, thick),
        (100.0, thick),
        (100.0, 30.0),
        (0.0, 30.0),
    ];
    points.dedup();
    side(&points)
}

fn at(x: f64, r: f64, z: f64, h: f64) -> Solid {
    circle_at(x, 20.0, r, z, h)
}

/// Jede Fläche mit eigener Marke, damit die Kopien zuzuordnen sind.
fn named(mut s: Solid) -> Solid {
    let ids: Vec<_> = s.faces.iter().map(|(id, _)| id).collect();
    for (n, id) in ids.into_iter().enumerate() {
        s.faces[id].tag = Some(FaceTag {
            origin: 1,
            role: format!("f{n}"),
        });
    }
    s
}

/// Setzt die Flächen an jeder Lage ein. `Ok(None)`: Kein Exemplar traf.
fn paste_at(s: &Solid, faces: &[Id<Face>], places: &[DMat4]) -> Result<Option<Solid>, FaceOpError> {
    let mut body = s.clone();
    let mut hit = false;
    let groups = face_groups(s, faces);
    let tools: Vec<_> = groups
        .iter()
        .map(|g| paste_tool(s, g, places, &TOL))
        .collect::<Result<_, _>>()?;
    for (n, m) in places.iter().enumerate() {
        let mark = |t: &FaceTag| FaceTag {
            origin: 2,
            role: copy_role(&t.role, n + 1, t.origin),
        };
        for t in &tools {
            let Some(fit) = t.fit(&body, m, &mark, &TOL)? else {
                continue;
            };
            hit = true;
            let op = if fit.cut {
                BoolOp::Difference
            } else {
                BoolOp::Union
            };
            for tool in &fit.tools {
                body = boolean::boolean(&body, tool, op, &TOL).unwrap();
            }
            while let Some(m) = merge_same_faces(&body, &TOL) {
                body = m;
            }
            body = t.round(&body, m, &mark, &TOL)?;
        }
    }
    validate(&body).unwrap();
    Ok(hit.then_some(body))
}

fn shift(x: f64, y: f64, z: f64) -> DMat4 {
    DMat4::from_translation(v3(x, y, z))
}

#[track_caller]
fn want(name: &str, got: Result<Option<Solid>, FaceOpError>, mm3: f64, faces: usize) {
    let s = got
        .unwrap_or_else(|e| panic!("{name}: {e}"))
        .unwrap_or_else(|| panic!("{name}: kein Exemplar"));
    let v = volume(&s);
    assert!((v - mm3).abs() < 0.01, "{name}: {v} statt {mm3}");
    assert_eq!(s.faces.len(), faces, "{name}: Flächen");
}

/// Alle Flächen, deren Punkte im Zylinder r um (20|20) über `z0` und unter `z1` liegen.
fn round_faces(s: &Solid, r: f64, z0: f64, z1: f64) -> Vec<Id<Face>> {
    let inside = |id: &Id<Face>| {
        s.faces[*id].outer.half_edges.iter().all(|h| {
            let e = &s.edges[h.edge];
            [0.0, 0.3, 0.7].iter().all(|f| {
                let p = e.curve.point(e.t0 + (e.t1 - e.t0) * f);
                (p.truncate() - DVec2::splat(20.0)).length() < r + 1e-3
                    && p.z > z0 - 1e-3
                    && p.z < z1 + 1e-3
            })
        })
    };
    s.faces.iter().map(|(id, _)| id).filter(inside).collect()
}

#[track_caller]
fn copy(name: &str, s: Solid, (r, z0, z1): (f64, f64, f64), by: DMat4, mm3: f64, faces: usize) {
    let s = named(s);
    let f = round_faces(&s, r, z0, z1);
    assert!(!f.is_empty(), "{name}: keine Fläche gewählt");
    want(name, paste_at(&s, &f, &[by]), mm3, faces);
}

#[track_caller]
fn misses(name: &str, s: Solid, (r, z0, z1): (f64, f64, f64), by: DMat4) {
    let s = named(s);
    let f = round_faces(&s, r, z0, z1);
    assert!(!f.is_empty(), "{name}: keine Fläche gewählt");
    let got = paste_at(&s, &f, &[by]);
    assert!(
        matches!(got, Ok(None)),
        "{name}: {:?}",
        got.map(|g| g.map(|g| volume(&g)))
    );
}

#[track_caller]
fn no_object(name: &str, s: Solid, pick: &[Id<Face>], by: DMat4) {
    let got = paste_at(&s, pick, &[by]);
    assert!(
        matches!(got, Err(FaceOpError::NotPatternable)),
        "{name}: {:?}",
        got.map(|g| g.map(|g| volume(&g)))
    );
}

fn far() -> DMat4 {
    shift(60.0, 0.0, 0.0)
}

#[test]
fn holes_follow_the_body() {
    let through = |s: Solid| minus(&s, &at(20.0, 4.0, -1.0, 12.0));
    let blind = |s: Solid| minus(&s, &at(20.0, 4.0, 4.0, 8.0));
    copy(
        "a1",
        through(stepped(18.0)),
        (4.0, 0.0, 10.0),
        far(),
        54592.566,
        10,
    );
    copy(
        "a2",
        through(stepped(6.0)),
        (4.0, 0.0, 10.0),
        far(),
        31195.752,
        10,
    );
    copy(
        "a3",
        blind(stepped(18.0)),
        (4.0, 4.0, 10.0),
        far(),
        54994.690,
        12,
    );
    copy(
        "a4",
        blind(stepped(6.0)),
        (4.0, 4.0, 10.0),
        far(),
        31597.876,
        12,
    );
    copy(
        "f1",
        through(plate()),
        (4.0, 0.0, 10.0),
        shift(60.0, 0.0, 5.0),
        38994.690,
        8,
    );
    copy(
        "f1b",
        through(plate()),
        (4.0, 0.0, 10.0),
        shift(60.0, 0.0, 15.0),
        38994.690,
        8,
    );
    copy(
        "f4",
        blind(plate()),
        (4.0, 4.0, 10.0),
        shift(60.0, 0.0, 3.0),
        39547.611,
        10,
    );
    copy(
        "f4c",
        blind(plate()),
        (4.0, 4.0, 10.0),
        shift(60.0, 0.0, -3.0),
        39246.018,
        10,
    );
    copy(
        "f4d",
        blind(plate()),
        (4.0, 4.0, 10.0),
        shift(60.0, 0.0, -6.0),
        39195.752,
        9,
    );
    misses(
        "f4b",
        blind(plate()),
        (4.0, 4.0, 10.0),
        shift(60.0, 0.0, 8.0),
    );
}

#[test]
fn bosses_grow_down_to_the_body() {
    let boss = |s: Solid, h: f64| union(&s, &at(20.0, 4.0, 10.0, h));
    copy(
        "a5",
        boss(stepped(18.0), 12.0),
        (4.0, 10.0, 22.0),
        far(),
        56804.248,
        12,
    );
    copy(
        "a6",
        boss(stepped(6.0), 12.0),
        (4.0, 10.0, 22.0),
        far(),
        33407.434,
        12,
    );
    let top = (4.0, 10.0, 15.0);
    copy(
        "f2",
        boss(plate(), 5.0),
        top,
        shift(60.0, 0.0, 3.0),
        40653.451,
        10,
    );
    copy(
        "f2b",
        boss(plate(), 5.0),
        top,
        shift(60.0, 0.0, 20.0),
        41507.964,
        10,
    );
    copy(
        "f3",
        boss(plate(), 5.0),
        top,
        shift(60.0, 0.0, -3.0),
        40351.858,
        10,
    );
    misses("f3b", boss(plate(), 5.0), top, shift(60.0, 0.0, -8.0));
    misses(
        "halb über der Kante",
        boss(plate(), 5.0),
        top,
        shift(80.0, 0.0, 0.0),
    );
}

#[test]
fn slopes() {
    let hole = minus(&slope(), &at(20.0, 4.0, -1.0, 40.0));
    let s = named(hole);
    let f = cylinder_r(&s, 4.0);
    want("b1", paste_at(&s, &f, &[far()]), 77989.381, 8);
    let up = |x: f64, z: f64| {
        let post = circle_at(x, 20.0, 4.0, 5.0, z - 5.0);
        named(union(&slope(), &post))
    };
    let pick = |s: &Solid, z: f64| {
        let mut f = cylinder_r(s, 4.0);
        f.push(plane_at(s, DVec3::Z, z));
        f
    };
    let s = up(20.0, 30.0);
    want("b3", paste_at(&s, &pick(&s, 30.0), &[far()]), 81005.310, 10);
    let s = up(80.0, 35.0);
    let back = shift(-60.0, 0.0, 0.0);
    want("b4", paste_at(&s, &pick(&s, 35.0), &[back]), 81507.964, 10);
}

#[test]
fn neighbours_close_the_tool() {
    let blind = minus(&plate(), &at(20.0, 4.0, 4.0, 8.0));
    let boss = union(&plate(), &at(20.0, 4.0, 10.0, 5.0));
    let s = named(blind);
    let wall = cylinder_r(&s, 4.0);
    want("c1", paste_at(&s, &wall, &[far()]), 39396.814, 10);
    let floor = [plane_at(&s, DVec3::Z, 4.0)];
    assert!(paste_at(&s, &floor, &[far()]).is_err(), "c2");
    let s = named(boss);
    let wall = cylinder_r(&s, 4.0);
    want("c3", paste_at(&s, &wall, &[far()]), 40502.655, 10);
}

#[test]
fn pockets_at_the_rim() {
    let cut = extrude_at(rect(10.0, -1.0, 20.0, 12.0), 4.0, 8.0);
    let s = named(minus(&plate(), &cut));
    let f = faces_where(&s, |p, _| {
        p.x > 9.9 && p.x < 20.1 && p.y < 12.1 && p.y > 0.01 && p.z > 3.9 && p.z < 9.99
    });
    assert_eq!(f.len(), 4);
    want("d1", paste_at(&s, &f, &[far()]), 38560.0, 14);
    want(
        "d2",
        paste_at(&s, &f, &[shift(0.0, 20.0, 0.0)]),
        38080.0,
        10,
    );
    let got = paste_at(&s, &f, &[shift(0.0, -5.0, 0.0)]);
    assert!(matches!(got, Ok(None)), "d3");
    let cut = extrude_at(rect(10.0, -1.0, 20.0, 41.0), 4.0, 8.0);
    let s = named(minus(&plate(), &cut));
    let f = faces_where(&s, |p, _| {
        p.x > 9.9 && p.x < 20.1 && p.z > 3.9 && p.z < 9.99 && p.y > 0.01 && p.y < 39.99
    });
    assert_eq!(f.len(), 3);
    let two = [shift(30.0, 0.0, 0.0), shift(60.0, 0.0, 0.0)];
    want("d4", paste_at(&s, &f, &two), 32800.0, 18);
    let got = paste_at(&s, &f, &[shift(0.0, 10.0, 0.0)]);
    assert!(matches!(got, Ok(None)), "d5");
}

#[test]
fn only_the_nearest_wall_is_cut() {
    let by = shift(40.0, 0.0, 0.0);
    let hole = |s: Solid| minus(&s, &at(30.0, 4.0, 15.0, 20.0));
    let s = named(hole(channel(20.0)));
    let f = cylinder_r(&s, 4.0);
    want("e1", paste_at(&s, &f, &[by]), 82994.690, 12);
    let s = named(hole(channel(15.0)));
    let f = cylinder_r(&s, 4.0);
    want("e2", paste_at(&s, &f, &[by]), 90743.363, 14);
}

#[test]
fn over_a_step() {
    let by = shift(30.0, 0.0, 0.0);
    let boss = union(&stepped(18.0), &at(20.0, 4.0, 10.0, 12.0));
    copy("e4", boss, (4.0, 10.0, 22.0), by, 57005.310, 13);
    let blind = minus(&stepped(18.0), &at(20.0, 4.0, 4.0, 8.0));
    copy("e4b", blind, (4.0, 4.0, 10.0), by, 55195.752, 13);
}

#[test]
fn bosses_need_ground_everywhere() {
    let boss = |s: Solid| union(&s, &at(20.0, 4.0, 10.0, 5.0));
    let top = (4.0, 10.0, 15.0);
    let bowl = minus(&plate(), &at(80.0, 8.0, 4.0, 8.0));
    copy("e5", boss(bowl), top, far(), 39597.876, 12);
    let wide = minus(&plate(), &at(80.0, 8.0, -1.0, 12.0));
    misses("e5b", boss(wide), top, far());
    let small = minus(&plate(), &at(80.0, 2.0, -1.0, 12.0));
    misses("e5c", boss(small), top, far());
    let rim = minus(&plate(), &at(84.0, 2.0, -1.0, 12.0));
    misses("e5d", boss(rim), top, far());
}

#[test]
fn groups_stand_alone() {
    let hole = minus(&plate(), &at(20.0, 2.0, -1.0, 12.0));
    let s = named(union(&hole, &circle_at(35.0, 20.0, 4.0, 10.0, 5.0)));
    let mut f = cylinder_r(&s, 4.0);
    f.push(plane_at(&s, DVec3::Z, 15.0));
    f.extend(cylinder_r(&s, 2.0));
    assert_eq!(face_groups(&s, &f).len(), 2);
    let base = volume(&s);
    let post = 80.0 * std::f64::consts::PI;
    let bore = 40.0 * std::f64::consts::PI;
    want(
        "e9",
        paste_at(&s, &f, &[shift(50.0, 0.0, 0.0)]),
        base + post - bore,
        12,
    );
    want(
        "e9b",
        paste_at(&s, &f, &[shift(63.0, 0.0, 0.0)]),
        base - bore,
        10,
    );
}

#[test]
fn single_walls_are_no_object() {
    let cut = extrude_at(rect(10.0, 10.0, 20.0, 22.0), 4.0, 8.0);
    let s = named(minus(&plate(), &cut));
    let walls = faces_where(&s, |p, n| {
        n.z.abs() < 0.5 && p.x > 9.9 && p.x < 20.1 && p.y > 9.9 && p.y < 22.1
    });
    assert_eq!(walls.len(), 4);
    want(
        "e15c",
        paste_at(&s, &walls, &[shift(50.0, 0.0, 0.0)]),
        38560.0,
        16,
    );
    no_object("e15", s.clone(), &walls[..1], far());
    let bore = minus(&plate(), &at(20.0, 2.0, -1.0, 12.0));
    let s = named(minus(&bore, &at(20.0, 4.0, 6.0, 8.0)));
    no_object("f5", s.clone(), &cylinder_r(&s, 4.0), far());
    let lower = cylinder_r(&s, 2.0);
    want("f5b", paste_at(&s, &lower, &[far()]), 39597.876, 10);
}

#[test]
fn hollow_boss() {
    let boss = union(&plate(), &at(20.0, 4.0, 10.0, 5.0));
    let s = named(minus(&boss, &at(20.0, 2.0, -1.0, 20.0)));
    let mut f = cylinder_r(&s, 4.0);
    no_object("g1c", s.clone(), &f, far());
    f.push(plane_at(&s, DVec3::Z, 15.0));
    want("g1", paste_at(&s, &f, &[far()]), 40251.327, 13);
    f.extend(cylinder_r(&s, 2.0));
    no_object("g2", s.clone(), &f, far());
}

fn at_height(z: f64) -> impl Fn(DVec3) -> bool {
    move |p| (p.z - z).abs() < 1e-3 && (p.truncate() - DVec2::splat(20.0)).length() < 6.0
}

#[test]
fn rounds_and_chamfers_at_the_foot() {
    let boss = |s: Solid| union(&s, &at(20.0, 4.0, 10.0, 5.0));
    let foot = |s: Solid, c: bool| blend(&boss(s), 1.0, c, at_height(10.0));
    let all = (5.0, 10.0, 15.0);
    copy(
        "g4a",
        foot(plate(), false),
        all,
        shift(30.0, 0.0, 0.0),
        40514.044,
        12,
    );
    copy("g4d", foot(stepped(6.0), false), all, far(), 32715.106, 14);
    copy("g4g", foot(stepped(6.0), true), all, far(), 33162.389, 14);
    misses("g4b", foot(plate(), false), all, shift(80.0, 0.0, 0.0));
    let head = blend(&boss(plate()), 1.0, true, at_height(15.0));
    copy("g4h", head, (4.0, 10.0, 15.0), far(), 40479.616, 12);
}

#[test]
fn holes_with_a_round_rim() {
    let hole = |s: Solid| {
        let h = minus(&s, &at(20.0, 4.0, -1.0, 12.0));
        blend(&h, 1.0, false, at_height(10.0))
    };
    let all = (5.0, 0.0, 10.0);
    copy("g5", hole(plate()), all, far(), 38983.301, 10);
    // Halb über der Kante rundet Fusion auch die senkrechten Kanten. Gerechnet sind es
    // 39234,5422 (Integral wie in `blend_miter`); Fusion zeigt 39234,525.
    let by = shift(80.0, 0.0, 0.0);
    copy("g5b", hole(plate()), all, by, 39234.5422, 13);
    copy("g5c", hole(stepped(6.0)), all, far(), 31184.363, 12);
}

#[test]
fn mirrored_and_turned() {
    let blind = named(minus(&plate(), &at(20.0, 4.0, 4.0, 8.0)));
    let f = round_faces(&blind, 4.0, 4.0, 10.0);
    let mirror = shift(100.0, 0.0, 0.0) * DMat4::from_scale(v3(-1.0, 1.0, 1.0));
    want("Spiegel", paste_at(&blind, &f, &[mirror]), 39396.814, 10);
    // Eine Bohrung quer in eine Welle, ein Viertel weiter.
    let shaft = extrude_at(ProfileLoop::circle(DVec2::ZERO, 20.0), 0.0, 60.0);
    let frame = Frame {
        origin: v3(0.0, 0.0, 30.0),
        x: DVec3::Y,
        y: DVec3::Z,
        z: DVec3::X,
    };
    let bore = k()
        .extrude(
            &Profile {
                outer: ProfileLoop::circle(DVec2::ZERO, 4.0),
                holes: vec![],
            },
            &frame,
            30.0,
        )
        .unwrap();
    let bore = minus(
        &bore,
        &extrude_at(rect(-30.0, -30.0, 10.0, 30.0), 0.0, 60.0),
    );
    let s = named(minus(&shaft, &bore));
    let one = volume(&shaft) - volume(&s);
    let f = faces_where(&s, |p, n| {
        p.x > 9.9 && n.z.abs() < 0.999 && p.truncate().length() < 19.9
    });
    let turn = DMat4::from_rotation_z(std::f64::consts::FRAC_PI_2);
    want(
        "Welle",
        paste_at(&s, &f, &[turn]),
        volume(&shaft) - 2.0 * one,
        7,
    );
}

/// Kegelige Werkzeuge laufen mit ihrer Neigung weiter.
#[test]
fn cones_keep_their_slope() {
    let frame = |z: f64| Frame {
        origin: v3(20.0, 20.0, z),
        ..Frame::WORLD
    };
    let disc = |r: f64| Profile {
        outer: ProfileLoop::circle(DVec2::ZERO, r),
        holes: vec![],
    };
    let tan = 20f64.to_radians().tan();
    // Volumen eines Kegelstumpfs mit unterem Radius r.
    let stump = |r: f64, h: f64| {
        let top = r + h * tan;
        std::f64::consts::PI * h / 3.0 * (r * r + r * top + top * top)
    };
    let bit = k()
        .extrude_tapered(&disc(4.0), &frame(4.0), 6.0, 20.0)
        .unwrap();
    let s = named(minus(&stepped(18.0), &bit));
    let f = faces_where(&s, |p, n| {
        p.z > 3.9 && p.z < 9.99 && p.x < 40.0 && p.x > 0.1 && p.y > 0.1 && p.y < 39.9 && n.z > -0.9
    });
    let want_mm3 = 56000.0 - stump(4.0, 6.0) - stump(4.0, 14.0);
    want("e6", paste_at(&s, &f, &[far()]), want_mm3, 12);
    let up = k()
        .extrude_tapered(&disc(8.0), &frame(10.0), 8.0, -20.0)
        .unwrap();
    let s = named(union(&stepped(6.0), &up));
    let f = faces_where(&s, |p, _| p.z > 10.01);
    let r = 8.0 - 8.0 * tan;
    let want_mm3 = 32000.0 + stump(r, 8.0) + stump(r, 12.0);
    want("e6b", paste_at(&s, &f, &[far()]), want_mm3, 12);
}

/// Kegeliges Durchgangsloch, r 4 bei z 0 und r 1 bei z 10, Spitze gedacht bei z 13,333. In Fusion
/// gemessen (M-F3): Liegt die Spitze der Kopie im Material, läuft das Loch in ihr aus.
#[test]
fn a_cone_hole_ends_in_its_tip() {
    let frame = Frame {
        origin: v3(20.0, 20.0, 0.0),
        ..Frame::WORLD
    };
    let disc = Profile {
        outer: ProfileLoop::circle(DVec2::ZERO, 4.0),
        holes: vec![],
    };
    let bit = k()
        .extrude_tapered(&disc, &frame, 10.0, -0.3f64.atan().to_degrees())
        .unwrap();
    for (top, volume, faces) in [
        (12.0, 43556.910, 10),
        (15.0, 49556.686, 10),
        (30.0, 79556.686, 10),
        // Niedriger (nicht in Fusion gemessen): bis zur neuen Oberseite, r 1,9 bei z 7.
        (
            7.0,
            34000.0 - 219.911 - 7.0 * PI / 3.0 * (16.0 + 7.6 + 3.61),
            10,
        ),
    ] {
        let s = named(minus(&stepped(top), &bit));
        let f = faces_where(&s, |p, n| {
            (p.x - 20.0).hypot(p.y - 20.0) < 4.1 && n.z.abs() < 0.9
        });
        assert_eq!(f.len(), 1);
        want(
            &format!("bis {top}"),
            paste_at(&s, &f, &[far()]),
            volume,
            faces,
        );
        // Dasselbe überkopf.
        let turn = DMat4::from_axis_angle(DVec3::X, PI);
        let (s, by) = (moved(&s, &turn), turn * far() * turn.inverse());
        want(
            &format!("überkopf {top}"),
            paste_at(&s, &same_faces(&s, &f), &[by]),
            volume,
            faces,
        );
    }
}

/// Drei Exemplare, die einander und das Original überlappen, in jeder Reihenfolge dasselbe.
#[test]
fn overlapping_copies() {
    let s = named(union(&plate(), &at(20.0, 4.0, 10.0, 5.0)));
    let f = round_faces(&s, 4.0, 10.0, 15.0);
    let by = [6.0, 12.0].map(|x| shift(x, 0.0, 0.0));
    let one = paste_at(&s, &f, &by).unwrap().unwrap();
    let other = paste_at(&s, &f, &[by[1], by[0]]).unwrap().unwrap();
    assert!((volume(&one) - volume(&other)).abs() < 1e-6);
    let lens = 2.0 * 16.0 * 0.75f64.acos() - 3.0 * (64.0f64 - 36.0).sqrt();
    let area = 3.0 * 16.0 * std::f64::consts::PI - 2.0 * lens;
    assert!((volume(&one) - 40000.0 - 5.0 * area).abs() < 1e-3);
}

#[test]
fn a_whole_body_is_a_copy() {
    let s = named(plate());
    let all: Vec<_> = s.faces.iter().map(|(id, _)| id).collect();
    let groups = face_groups(&s, &all);
    assert_eq!(groups.len(), 1);
    let tool = paste_tool(&s, &groups[0], &[far()], &TOL).unwrap();
    assert!((volume(tool.whole().unwrap()) - 40000.0).abs() < 1e-6);
}

/// Quadrat 20×20 um (20|20) mit vier Eckrundungen r = 3.
fn soft_square(z: f64, h: f64) -> Solid {
    let s = extrude_at(rect(10.0, 10.0, 30.0, 30.0), z, h);
    blend(&s, 3.0, false, |p| {
        (p.x - 20.0).abs() > 9.9 && (p.y - 20.0).abs() > 9.9 && p.z > z + 0.1 && p.z < z + h - 0.1
    })
}

/// Grundfläche von [`soft_square`].
const SOFT: f64 = 400.0 - (4.0 - std::f64::consts::PI) * 9.0;

fn inside_square(s: &Solid, half: f64, z0: f64, z1: f64) -> Vec<Id<Face>> {
    faces_where(s, |p, n| {
        let near = (p.x - 20.0).abs() < half && (p.y - 20.0).abs() < half;
        near && p.z >= z0 - 1e-6
            && p.z <= z1 + 1e-6
            && !(n.z.abs() > 0.999 && ((p.z - 10.0).abs() < 1e-6 || p.z.abs() < 1e-6))
    })
}

/// Gerundete senkrechte Ecken stehen quer zum Rand und verlängern sich mit.
#[test]
fn soft_corners_grow_and_shrink() {
    let mirror = shift(100.0, 0.0, 0.0) * DMat4::from_scale(v3(-1.0, 1.0, 1.0));
    for by in [far(), mirror] {
        let s = named(union(&stepped(8.0), &soft_square(10.0, 5.0)));
        let f = inside_square(&s, 10.1, 10.0, 15.0);
        assert_eq!(f.len(), 9);
        want(
            "Zapfen",
            paste_at(&s, &f, &[by]),
            36000.0 + SOFT * 12.0,
            8 + 18,
        );
        let s = named(minus(&stepped(14.0), &soft_square(6.0, 5.0)));
        let f = inside_square(&s, 10.1, 6.0, 10.0);
        assert_eq!(f.len(), 9);
        want(
            "Tasche",
            paste_at(&s, &f, &[by]),
            48000.0 - SOFT * 12.0,
            8 + 18,
        );
        let s = named(minus(&stepped(14.0), &soft_square(-1.0, 12.0)));
        let f = inside_square(&s, 10.1, 0.0, 10.0);
        assert_eq!(f.len(), 8);
        want(
            "Durchbruch",
            paste_at(&s, &f, &[by]),
            48000.0 - SOFT * 24.0,
            8 + 16,
        );
    }
}

/// Der umlaufende Rand wird in einem Zug gerundet, eben wie auf der Stufe.
#[test]
fn soft_corners_with_a_round_rim() {
    for (z, n) in [(10.0, 6), (8.0, 8)] {
        let base = if z == 10.0 { plate() } else { stepped(z) };
        let s = union(&base, &soft_square(10.0, 5.0));
        let s = named(blend(&s, 1.0, false, |p| {
            (p.z - 10.0).abs() < 1e-6 && (p.x - 20.0).abs() < 10.1 && (p.y - 20.0).abs() < 10.1
        }));
        let f = inside_square(&s, 11.1, 10.0, 15.0);
        assert_eq!(f.len(), 17, "{z}");
        let one = volume(&s) - volume(&base);
        let mm3 = volume(&base) + 2.0 * one + SOFT * (10.0 - z);
        want("Fuß", paste_at(&s, &f, &[far()]), mm3, n + 34);
    }
}

/// Die beiden Enden einer Bohrung dürfen verschieden gerundet sein.
#[test]
fn both_ends_keep_their_own_radius() {
    let h = minus(&plate(), &at(20.0, 4.0, -1.0, 12.0));
    let h = blend(&h, 1.0, false, at_height(10.0));
    let s = named(blend(&h, 2.0, false, at_height(0.0)));
    let one = 40000.0 - volume(&s);
    let f = round_faces(&s, 6.0, 0.0, 10.0);
    assert_eq!(f.len(), 3);
    let got = paste_at(&s, &f, &[far()]).unwrap().unwrap();
    want("Enden", Ok(Some(got.clone())), 40000.0 - 2.0 * one, 12);
    let mut roles: Vec<_> = got
        .faces
        .iter()
        .map(|(_, f)| f.tag.clone().unwrap())
        .collect();
    roles.sort_by_key(|t| (t.origin, t.role.clone()));
    roles.dedup();
    assert_eq!(roles.len(), 12, "jede Fläche hat ihre eigene Marke");
}

/// Ein geschlossener Hohlraum gehört zum ganzen Körper.
#[test]
fn a_hollow_body_is_a_copy() {
    let s = named(minus(
        &extrude_at(rect(0.0, 0.0, 10.0, 10.0), 0.0, 10.0),
        &extrude_at(rect(2.0, 2.0, 8.0, 8.0), 2.0, 6.0),
    ));
    let all: Vec<_> = s.faces.iter().map(|(f, _)| f).collect();
    let groups = face_groups(&s, &all);
    assert_eq!(groups.len(), 1);
    let tool = paste_tool(&s, &groups[0], &[far()], &TOL).unwrap();
    assert!(tool.whole().is_some());
}

/// Eine gespiegelte Kopie verschmilzt mit bündigen Flächen wie eine verschobene.
#[test]
fn a_mirrored_copy_merges_flush_faces() {
    let peg = extrude_at(rect(10.0, 10.0, 20.0, 30.0), 10.0, 5.0);
    let s = named(union(&plate(), &peg));
    let f = faces_where(&s, |p, _| p.z > 10.001);
    assert_eq!(f.len(), 5);
    let mirror = shift(110.0, 0.0, 0.0) * DMat4::from_scale(v3(-1.0, 1.0, 1.0));
    for by in [shift(80.0, 0.0, 0.0), mirror] {
        want("bündig", paste_at(&s, &f, &[by]), 42000.0, 15);
    }
}

/// h9: Ein späteres Querloch durch den Zapfen kommt mit. Volumen aus der Formel (Fusion nähert die
/// Durchdringung und zeigt 42093,10).
#[test]
fn a_cross_bore_comes_along() {
    let post = shifted(k().make_cylinder(6.0, 10.0).unwrap(), v3(20.0, 20.0, 10.0));
    let s = k().boolean(&plate(), &post, BoolOp::Union).unwrap();
    let turn = DMat4::from_rotation_x(std::f64::consts::FRAC_PI_2);
    let bar = k().make_cylinder(1.5, 30.0).unwrap();
    let bar = k().transform(&bar, &turn).unwrap();
    let s = named(minus(&s, &shifted(bar, v3(20.0, 35.0, 15.0))));
    let own = |f: &Face| match &f.surface {
        Surface::Cylinder { radius, .. } => (*radius - 6.0).abs() < 1e-9,
        Surface::Plane { frame } => frame.z.z.abs() > 0.5 && (frame.origin.z - 20.0).abs() < 1e-9,
        _ => false,
    };
    let f: Vec<_> = (s.faces.iter().filter(|(_, f)| own(f)))
        .map(|(id, _)| id)
        .collect();
    want("h9", paste_at(&s, &f, &[far()]), 42093.63, 12);
}

fn shifted(s: Solid, by: DVec3) -> Solid {
    k().transform(&s, &DMat4::from_translation(by)).unwrap()
}
