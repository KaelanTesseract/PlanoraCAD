//! Verjüngen mit Rundungen (T-B29, T-D2): Fusion rechnet, als wären die Rundungen weg, neigt die
//! scharfen Ebenen und rundet die neuen Kanten mit dem alten Radius.
//! Sollwerte: `docs/superpowers/specs/2026-12-28-restpunkte-messung.md`.

mod face_common;
mod shell_common;

use face_common::*;
use planora_kernel::face_ops::{
    Cutter, FaceCutter, FaceOpError, MovingSide, TaperKind, TaperMode, TaperRequest, TaperSides,
    taper_faces,
};
use planora_kernel::*;
use planora_math::{DMat4, DVec3, Frame, Tolerance};
use shell_common::*;

type Got = Result<Vec<Solid>, FaceOpError>;

fn blend_solid(s: &Solid, request: &BlendRequest) -> Result<Blended, BlendError> {
    planora_kernel::blend::blend(s, request, &Tolerance::default())
}

/// Verjüngt um die Ebene `z = h`; `m`: Lage des Körpers im Raum.
fn lean(s: &Solid, faces: &[Id<Face>], h: f64, sides: TaperSides, m: &DMat4) -> Got {
    let pull = m.transform_vector3(DVec3::Z);
    let request = TaperRequest {
        faces: faces.to_vec(),
        pull,
        kind: TaperKind::Plane {
            frame: Frame::from_origin_normal(m.transform_point3(DVec3::Z * h), pull),
            mode: TaperMode::Relative,
            sides,
        },
    };
    let got = taper_faces(s, &request, &Tolerance::default(), None)?;
    for b in &got {
        validate(b).unwrap();
    }
    Ok(got)
}

fn one(a: f64) -> TaperSides {
    TaperSides::One(a.to_radians())
}

fn two(a: f64, b: f64) -> TaperSides {
    TaperSides::Two(a.to_radians(), b.to_radians())
}

fn right(s: &Solid) -> Vec<Id<Face>> {
    vec![plane_at(s, DVec3::X, 40.0)]
}

fn walls(s: &Solid) -> Vec<Id<Face>> {
    faces_where(s, |_, n| {
        n.z.abs() < 1e-6 && n.x.abs().max(n.y.abs()) > 0.999
    })
}

fn on(x: f64, y: f64) -> bool {
    x.abs().min((x - y).abs()) < 1e-6
}

/// Quader 40×30×20 mit gerundeten oder (`chamfer`) gefasten Kanten.
fn block(size: f64, chamfer: bool, pick: impl Fn(DVec3) -> bool) -> Solid {
    blend(&quader(), size, chamfer, pick)
}

fn lid(p: DVec3) -> bool {
    (p.z - 20.0).abs() < 1e-6
}

fn upright(p: DVec3) -> bool {
    on(p.x, 40.0) && on(p.y, 30.0)
}

struct Case {
    name: &'static str,
    body: Solid,
    all_walls: bool,
    height: f64,
    sides: TaperSides,
    volume: f64,
    faces: usize,
}

fn case(
    name: &'static str,
    body: Solid,
    all_walls: bool,
    height: f64,
    sides: TaperSides,
    volume: f64,
    faces: usize,
) -> Case {
    Case {
        name,
        body,
        all_walls,
        height,
        sides,
        volume,
        faces,
    }
}

fn check(cases: Vec<Case>) {
    let mut wrong = Vec::new();
    for c in cases {
        let faces = if c.all_walls {
            walls(&c.body)
        } else {
            right(&c.body)
        };
        let turned = DMat4::from_rotation_y(0.4)
            * DMat4::from_rotation_z(-1.1)
            * DMat4::from_translation(DVec3::new(7.0, -3.0, 11.0));
        for (place, m) in [("", DMat4::IDENTITY), (", gedreht", turned)] {
            let s = k().transform(&c.body, &m).unwrap();
            let line = match lean(&s, &same_faces(&s, &faces), c.height, c.sides, &m) {
                Ok(b) => {
                    let (v, f) = (b.iter().map(volume).sum::<f64>(), b[0].faces.len());
                    let good = b.len() == 1 && f == c.faces && (v - c.volume).abs() < 2e-3;
                    eprintln!("{}{place}: {v:.4} gerechnet, Fusion {}", c.name, c.volume);
                    (!good).then(|| format!("{v} mit {f} F statt {} mit {} F", c.volume, c.faces))
                }
                Err(e) => Some(e.to_string()),
            };
            wrong.extend(line.map(|l| format!("{}{place}: {l}", c.name)));
        }
    }
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}

/// T-B29: Deckel, senkrechte Ecken und alle Kanten gerundet.
#[test]
fn rounded_blocks_lean_like_fusion() {
    let top = || block(3.0, false, lid);
    let posts = || block(5.0, false, upright);
    let all = || block(3.0, false, |_| true);
    let (five, both) = (one(5.0), two(5.0, 5.0));
    check(vec![
        case("Deckel, rechts", top(), false, 0.0, five, 23231.623, 10),
        case("Deckel, ringsum", top(), true, 0.0, five, 21440.960, 10),
        case(
            "Ecken, rechts, z 8",
            posts(),
            false,
            8.0,
            both,
            23297.012,
            13,
        ),
        case("Ecken, rechts", posts(), false, 0.0, five, 23045.045, 10),
        case(
            "Ecken, 5°/3°",
            posts(),
            true,
            8.0,
            two(5.0, 3.0),
            22476.851,
            18,
        ),
        case("alle, rechts, z 8", all(), false, 8.0, both, 23094.113, 29),
        case("alle, ringsum, z 8", all(), true, 8.0, both, 22207.087, 34),
        case("alle, ringsum", all(), true, 0.0, five, 20987.732, 26),
    ]);
}

/// T-D2: einzelne Kanten, Eckrundung mit Kette und eine Fase.
#[test]
fn single_blends_lean_like_fusion() {
    let five = one(5.0);
    let over = |p: DVec3| lid(p) && (p.x - 40.0).abs() < 1e-6;
    let under = |p: DVec3| p.z.abs() < 1e-6 && (p.x - 40.0).abs() < 1e-6;
    check(vec![
        case(
            "oben",
            block(3.0, false, over),
            false,
            0.0,
            five,
            23427.935,
            7,
        ),
        case(
            "unten",
            block(3.0, false, under),
            false,
            0.0,
            five,
            23404.253,
            7,
        ),
        case(
            "Fase",
            block(3.0, true, over),
            false,
            0.0,
            five,
            23340.582,
            7,
        ),
    ]);
    // Die Kette nimmt die zweite Nachbarseite der runden Ecke mit.
    let s = block(5.0, false, |p| {
        upright(p) && (p.x - 40.0).abs() < 1e-6 && (p.y - 30.0).abs() < 1e-6
    });
    let faces = [plane_at(&s, DVec3::X, 40.0), plane_at(&s, DVec3::Y, 30.0)];
    let b = lean(&s, &faces, 0.0, five, &DMat4::IDENTITY).unwrap();
    let v = volume(&b[0]);
    assert!((v - 22689.350).abs() < 2e-3, "{v}");
}

/// Eckrundungen an der Trennfuge: gekippte Zylinder mit dem alten Radius, die sich bei
/// ungleichen Winkeln knapp über der Fuge treffen (Fusion: bis z 8,036).
#[test]
fn corner_rounds_stay_cylinders_at_the_parting() {
    let s = block(5.0, false, upright);
    let b = lean(&s, &walls(&s), 8.0, two(5.0, 3.0), &DMat4::IDENTITY).unwrap();
    let round = cylinder_r(&b[0], 5.0);
    assert_eq!(round.len(), 8);
    let tilts: Vec<f64> = round
        .iter()
        .map(|f| b[0].faces[*f].surface.frame().z.z.abs())
        .collect();
    let near = |z: f64| tilts.iter().filter(|t| (*t - z).abs() < 5e-4).count();
    // Achse der Ecke zweier geneigter Seiten, z. B. (−0,087; −0,087; 0,992).
    let axis = |a: f64| 1.0 / (1.0 + 2.0 * a.to_radians().tan().powi(2)).sqrt();
    assert_eq!((near(axis(5.0)), near(axis(3.0))), (4, 4), "{tilts:?}");
    let top = b[0]
        .edges
        .iter()
        .map(|(_, e)| (0..=20).map(|k| e.curve.point(e.t0 + (e.t1 - e.t0) * k as f64 / 20.0).z))
        .filter(|z| z.clone().all(|z| (7.0..9.0).contains(&z)))
        .flatten()
        .fold(0.0, f64::max);
    assert!((top - 8.036).abs() < 2e-3, "{top}");
}

/// Eine Tasche wird um genau den Stöpsel kleiner oder größer, der sie füllt.
#[test]
fn pockets_lean_like_their_plugs() {
    let shift = DMat4::from_translation(DVec3::new(-20.0, -20.0, 0.0));
    let outer = extrude_at(rect(0.0, 0.0, 80.0, 70.0), 0.0, 20.0);
    let outer = k().transform(&outer, &shift).unwrap();
    for r in [2.0, 5.0] {
        let plug = block(r, false, upright);
        let body = minus(&outer, &plug);
        for sides in [
            two(5.0, 5.0),
            two(5.0, 3.0),
            two(-2.0, 4.0),
            two(1.5, 1.0),
            two(0.1, 0.1),
        ] {
            let TaperSides::Two(a, b) = sides else {
                unreachable!()
            };
            let inner = |s: &Solid| {
                faces_where(s, |p, n| {
                    n.z.abs() < 1e-6
                        && n.x.abs().max(n.y.abs()) > 0.999
                        && p.x > -1.0
                        && p.x < 41.0
                        && p.y > -1.0
                        && p.y < 31.0
                })
            };
            let faces = inner(&body);
            assert_eq!(faces.len(), 4);
            let at = DMat4::IDENTITY;
            let hole = lean(&body, &faces, 8.0, sides, &at).unwrap();
            let fill = lean(&plug, &walls(&plug), 8.0, TaperSides::Two(-a, -b), &at).unwrap();
            assert_eq!(cylinder_r(&hole[0], r).len(), 8, "{sides:?}");
            assert_eq!(cylinder_r(&fill[0], r).len(), 8, "{sides:?}");
            let sum = volume(&hole[0]) + volume(&fill[0]);
            assert!((sum - volume(&outer)).abs() < 1e-3, "{r}, {sides:?}: {sum}");
        }
    }
}

/// Verschiedene Radien und eine Fase an einem Körper; die Marken der alten Flächen bleiben, auch
/// an beiden Hälften einer geteilten Rundung.
#[test]
fn mixed_blends_keep_their_tags() {
    let posts = |x: f64| move |p: DVec3| upright(p) && (p.x - x).abs() < 1e-6;
    let s = blend(&quader(), 5.0, false, posts(40.0));
    let mut s = blend(&s, 3.0, false, posts(0.0));
    let ids: Vec<Id<Face>> = s.faces.iter().map(|(id, _)| id).collect();
    for (i, id) in ids.iter().enumerate() {
        s.faces[*id].tag = Some(FaceTag {
            origin: 7,
            role: format!("Fläche {i}"),
        });
    }
    let role = |s: &Solid, f: Id<Face>| s.faces[f].tag.clone().unwrap().role;
    let b = lean(&s, &walls(&s), 8.0, two(5.0, 3.0), &DMat4::IDENTITY).unwrap();
    assert_eq!(b[0].faces.len(), 18);
    for r in [3.0, 5.0] {
        let mut old: Vec<String> = cylinder_r(&s, r).iter().map(|f| role(&s, *f)).collect();
        old.extend(old.clone());
        old.sort();
        let mut new: Vec<String> = cylinder_r(&b[0], r)
            .iter()
            .map(|f| role(&b[0], *f))
            .collect();
        new.sort();
        assert_eq!(new, old, "Radius {r}");
    }
    let mut all: Vec<String> = b[0].faces.iter().map(|(id, _)| role(&b[0], id)).collect();
    all.sort();
    all.dedup();
    assert_eq!(all.len(), s.faces.len());
}

/// Fasen an allen senkrechten Ecken und rund um den Deckel werden neu gesetzt: So weit weg von der
/// neuen Kante wie vorher, genau wie an einem Körper, der erst danach gefast wird.
#[test]
fn chamfers_are_cut_again() {
    let at = DMat4::IDENTITY;
    let sharp = quader();
    let bare = lean(&sharp, &walls(&sharp), 0.0, one(5.0), &at).unwrap();
    for pick in [upright as fn(DVec3) -> bool, lid] {
        let s = block(2.0, true, pick);
        let got = lean(&s, &walls(&s), 0.0, one(5.0), &at).unwrap();
        // Die geneigten Kanten: senkrecht heißt hier nicht waagrecht.
        let edge = |p: DVec3| {
            if pick(DVec3::new(0.0, 0.0, 5.0)) {
                (p.z - 10.0).abs() < 1e-6
            } else {
                lid(p)
            }
        };
        let want = blend(&bare[0], 2.0, true, edge);
        let (v, w) = (volume(&got[0]), volume(&want));
        assert!((v - w).abs() < 1e-6, "{v} statt {w}");
        assert_eq!(got[0].faces.len(), want.faces.len());
    }
}

/// Bohrung mit runder Mündung in der geneigten Seite: Die Mündung wird schräg und neu gerundet.
#[test]
fn a_rounded_hole_in_the_leaning_side() {
    let turn = DMat4::from_translation(DVec3::new(-1.0, 15.0, 10.0))
        * DMat4::from_rotation_y(90f64.to_radians());
    let hole = k()
        .transform(&k().make_cylinder(4.0, 50.0).unwrap(), &turn)
        .unwrap();
    let drilled = minus(&quader(), &hole);
    let rim = |x: f64| {
        move |p: DVec3| {
            (p.x - x).abs() < 1e-6 && p.y.hypot(1.0) > 0.0 && {
                let r = (p.y - 15.0).hypot(p.z - 10.0);
                (r - 4.0).abs() < 1e-6
            }
        }
    };
    let s = blend(&drilled, 1.0, false, rim(40.0));
    let got = lean(&s, &right(&s), 0.0, one(5.0), &DMat4::IDENTITY).unwrap();
    let bare = lean(&drilled, &right(&drilled), 0.0, one(5.0), &DMat4::IDENTITY).unwrap();
    let oblique = |p: DVec3| ((p.y - 15.0).hypot(p.z - 10.0) - 4.0).abs() < 1e-4 && p.x > 30.0;
    let want = blend(&bare[0], 1.0, false, oblique);
    let (v, w) = (volume(&got[0]), volume(&want));
    assert!((v - w).abs() < 1e-6, "{v} statt {w}");
    assert_eq!(got[0].faces.len(), 8);
}

/// Ganz kleine, ungleiche Winkel: Die Rundungen verfehlen sich an der Fuge um weniger, als sich
/// noch als Kante bauen lässt. Dann passen Kegel die Hälften aneinander, wie bisher.
#[test]
fn tiny_unequal_angles_fall_back_to_cones() {
    let s = block(5.0, false, upright);
    let b = lean(&s, &walls(&s), 8.0, two(0.3, 0.2), &DMat4::IDENTITY).unwrap();
    assert_eq!((b[0].faces.len(), cylinder_r(&b[0], 5.0).len()), (18, 0));
}
/// Kante rund um Deckel oder Boden über gekippten Eckrundungen: Die Rundungen von Seite und Ecke
/// gehen neben der Ecke ineinander über, weil die Grenze zwischen beiden schräg steht.
#[test]
fn a_rim_over_leaning_corner_rounds() {
    let s = block(5.0, false, upright);
    for sides in [one(5.0), two(5.0, 5.0), two(5.0, 3.0), two(-4.0, -12.0)] {
        let t = lean(&s, &walls(&s), 8.0, sides, &DMat4::IDENTITY).unwrap();
        for (r, h) in [(1.0, 20.0), (3.0, 20.0), (1.0, 0.0), (3.0, 0.0)] {
            let at = |e: &Edge, f: f64| e.curve.point(e.t0 + f * (e.t1 - e.t0)).z;
            let rim = |e: &Edge| [0.0, 0.5, 1.0].iter().all(|f| (at(e, *f) - h).abs() < 1e-6);
            let edges: Vec<BlendEdge> = t[0]
                .edges
                .iter()
                .filter(|(_, e)| rim(e))
                .map(|(edge, _)| BlendEdge {
                    edge,
                    first_face: None,
                })
                .collect();
            assert_eq!(edges.len(), 8);
            let request = BlendRequest {
                edges,
                kind: BlendKind::Fillet { radius: r },
                tangent_chain: false,
            };
            let what = format!("{sides:?}, Radius {r}, Höhe {h}");
            let b = blend_solid(&t[0], &request).unwrap_or_else(|e| panic!("{what}: {e}"));
            validate(&b.solid).unwrap();
            assert_eq!(b.solid.faces.len(), t[0].faces.len() + 8, "{what}");
            assert!(
                planora_mesh::blend_volume_probe(&t[0], &b, 0.01).unwrap(),
                "{what}"
            );
        }
    }
}

/// Eine Trennfuge in derselben Ebene ergibt dasselbe wie die feste Ebene.
#[test]
fn a_parting_line_gives_the_same_body() {
    let s = block(5.0, false, upright);
    let frame = Frame::from_origin_normal(DVec3::Z * 8.0, DVec3::Z);
    let request = |kind| TaperRequest {
        faces: walls(&s),
        pull: DVec3::Z,
        kind,
    };
    let cutters = vec![FaceCutter::Surface {
        cutter: Cutter::Plane(frame),
        extend: false,
    }];
    let run = |kind| taper_faces(&s, &request(kind), &Tolerance::default(), None);
    let fixed = TaperKind::Fixed {
        cutters: cutters.clone(),
        edges: vec![],
        sides: two(5.0, 3.0),
    };
    let b = expect("fest", run(fixed), 22476.851, 18);
    assert_eq!(cylinder_r(&b, 5.0).len(), 8);
    let moving = TaperKind::Moving {
        cutters,
        edges: vec![],
        angle: 5f64.to_radians(),
        side: MovingSide::Both,
        fixed: vec![],
    };
    let b = run(moving).unwrap().remove(0);
    validate(&b).unwrap();
    assert_eq!((b.faces.len(), cylinder_r(&b, 5.0).len()), (18, 8));
}
