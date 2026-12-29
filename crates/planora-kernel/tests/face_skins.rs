//! Flächen ändern an Körpern mit Freiformrundungen (T-C15): rund um eine gekippte Bohrung und über
//! gekippte Eckrundungen hinweg. Fusion rechnet, als wären die Rundungen weg, und rundet die neue
//! Kante. Sollwerte: `docs/superpowers/specs/2026-12-28-restpunkte-messung.md`.

mod face_common;
mod shell_common;

use face_common::*;
use planora_kernel::face_ops::{
    FaceChange, FaceEdit, FaceOpError, ReplaceTarget, ShellWall, TaperKind, TaperMode,
    TaperRequest, TaperSides, edit_faces, replace_faces, taper_faces,
};
use planora_kernel::*;
use planora_math::{DMat4, DVec3, Frame, Tolerance};
use shell_common::*;
use std::collections::HashSet;

type Got = Result<Vec<Solid>, FaceOpError>;

/// Eine Änderung: Name, Ort der neuen Kante, Rechnung.
type Change<'a, P> = (&'a str, P, &'a dyn Fn(&Solid) -> Got);

/// Platte 60 × 60 × 20, Bohrung r 5 durch (0, 0, 10), um `alpha` Grad um y gekippt, Naht um
/// `seam` Grad gedreht.
fn tilted_hole(alpha: f64, seam: f64) -> Solid {
    let plate = k().make_box(v3(60.0, 60.0, 20.0)).unwrap();
    let plate = moved(&plate, &DMat4::from_translation(v3(-30.0, -30.0, 0.0)));
    let lie = DMat4::from_translation(DVec3::Z * 10.0)
        * DMat4::from_rotation_y(alpha.to_radians())
        * DMat4::from_rotation_z(seam.to_radians())
        * DMat4::from_translation(DVec3::Z * -50.0);
    minus(
        &plate,
        &moved(&k().make_cylinder(5.0, 100.0).unwrap(), &lie),
    )
}

fn single(what: &str, got: Got) -> Solid {
    let mut got = got.unwrap_or_else(|e| panic!("{what}: {e}"));
    assert_eq!(got.len(), 1, "{what}");
    let b = got.remove(0);
    validate(&b).unwrap();
    b
}

fn shift(s: &Solid, f: Id<Face>, d: f64) -> Got {
    offset(s, &[f], d)
}

/// Ebene mit 10° um die Linie x = 0, z = 20.
fn slope() -> Frame {
    let (sin, cos) = 10f64.to_radians().sin_cos();
    Frame::from_origin_normal(DVec3::Z * 20.0, v3(-sin, 0.0, cos))
}

fn bore(s: &Solid) -> Id<Face> {
    let mut found = s.faces.iter();
    let round = |f: &Face| matches!(f.surface, Surface::Cylinder { .. });
    found.find(|(_, f)| round(f)).unwrap().0
}

/// Der Rand der Bohrung in der Oberseite `lid` (Punkt und Normale).
fn rim(lid: Frame) -> impl Fn(DVec3) -> bool {
    move |p| (p - lid.origin).dot(lid.z).abs() < 1e-6 && p.x.abs().max(p.y.abs()) < 15.0
}

fn flat(z: f64) -> Frame {
    Frame::from_origin_normal(DVec3::Z * z, DVec3::Z)
}

fn roles(s: &Solid) -> Vec<String> {
    let mut all: Vec<String> = s
        .faces
        .iter()
        .map(|(_, f)| format!("{:?}", f.tag))
        .collect();
    all.sort();
    all
}

#[test]
fn a_rounded_tilted_hole_follows_its_faces() {
    // Kippung, danach je Fall das Volumen ohne Rundung aus der Messung.
    let measured = [
        (5.0, [80986.684, 59859.723, 70410.851, 69729.413]),
        (15.0, [80929.861, 59817.723, 70333.470, 69658.260]),
    ];
    for (alpha, plain) in measured {
        for (seam, chamfer) in [(0.0, false), (0.0, true), (37.0, false), (37.0, true)] {
            if seam > 0.0 && alpha < 10.0 {
                continue;
            }
            let sharp = tilted_hole(alpha, seam);
            let s = blend(&sharp, 2.0, chamfer, rim(flat(20.0)));
            let free = |s: &Solid| {
                let nurbs = |f: &Face| matches!(f.surface, Surface::Nurbs(_));
                s.faces.iter().filter(|(_, f)| nurbs(f)).count()
            };
            assert_eq!((s.faces.len(), free(&s)), (8, 1));
            let changes: [Change<Frame>; 4] = [
                ("Oberseite +3", flat(23.0), &|s| shift(s, top(s), 3.0)),
                ("Oberseite −3", flat(17.0), &|s| shift(s, top(s), -3.0)),
                ("Schräge", slope(), &|s| {
                    let target = ReplaceTarget::Plane(slope());
                    replace_faces(s, &[top(s)], target, &Tolerance::default(), None)
                }),
                ("Bohrung", flat(20.0), &|s| shift(s, bore(s), -1.0)),
            ];
            for ((name, lid, change), plain) in changes.into_iter().zip(plain) {
                let what = format!("{alpha}°, Naht {seam}, Fase {chamfer}, {name}");
                let bare = single(&what, change(&sharp));
                assert!(
                    (volume(&bare) - plain).abs() < 2e-3,
                    "{what}: {}",
                    volume(&bare)
                );
                let want = blend(&bare, 2.0, chamfer, rim(lid));
                let got = single(&what, change(&s));
                let (v, w) = (volume(&got), volume(&want));
                println!("{what}: {v:.4} gerechnet {w:.4}");
                assert!((v - w).abs() < 1e-3, "{what}: {v} statt {w}");
                assert_eq!((got.faces.len(), free(&got)), (8, 1), "{what}");
                assert_eq!(roles(&got), roles(&s), "{what}");
            }
        }
    }
}

fn lean(s: &Solid, faces: Vec<Id<Face>>, h: f64, a: f64, b: f64) -> Got {
    let request = TaperRequest {
        faces,
        pull: DVec3::Z,
        kind: TaperKind::Plane {
            frame: flat(h),
            mode: TaperMode::Relative,
            sides: TaperSides::Two(a.to_radians(), b.to_radians()),
        },
    };
    taper_faces(s, &request, &Tolerance::default(), None)
}

/// Runde Ecken, geteilte Verjüngung, Rundung oder Fase um den Deckel, danach noch eine Änderung.
#[test]
fn a_rim_over_leaning_corners_follows_its_faces() {
    let on = |x: f64, y: f64| (x - y).abs() < 1e-6 || x.abs() < 1e-6;
    let s = blend(&quader(), 5.0, false, |p| on(p.x, 40.0) && on(p.y, 30.0));
    let walls =
        |s: &Solid| faces_where(s, |_, n| n.z.abs() < 0.2 && n.x.abs().max(n.y.abs()) > 0.98);
    let bare = single("Verjüngung", lean(&s, walls(&s), 8.0, 5.0, 3.0));
    let lid = |z: f64| move |p: DVec3| (p.z - z).abs() < 1e-6;
    let move_top = FaceChange::Move(DMat4::from_translation(DVec3::Z * 1.5));
    let changes: [Change<f64>; 4] = [
        ("Deckel +2", 22.0, &|s| shift(s, top(s), 2.0)),
        ("Boden +2", 20.0, &|s| shift(s, bottom(s), 2.0)),
        ("Deckel verschoben", 21.5, &|s| {
            let edit = FaceEdit {
                faces: vec![top(s)],
                change: move_top.clone(),
            };
            edit_faces(s, &edit, &Tolerance::default(), None)
        }),
        ("Deckel ersetzt", 19.0, &|s| {
            let target = ReplaceTarget::Plane(flat(19.0));
            replace_faces(s, &[top(s)], target, &Tolerance::default(), None)
        }),
    ];
    for (size, chamfer) in [(1.0, false), (1.0, true), (2.5, true)] {
        let s = blend(&bare, size, chamfer, lid(20.0));
        // Die Lagen unterscheiden sich nicht nach der Größe; eine genügt für die große Fase.
        let n = if size > 2.0 { 1 } else { changes.len() };
        for (name, z, change) in &changes[..n] {
            let what = format!("{name}, {size}, Fase {chamfer}");
            let want = blend(&single(&what, change(&bare)), size, chamfer, lid(*z));
            let got = single(&what, change(&s));
            let (v, w) = (volume(&got), volume(&want));
            println!("{what}: {v:.4} gerechnet {w:.4}");
            assert!((v - w).abs() < 1e-3, "{what}: {v} statt {w}");
            assert_eq!(got.faces.len(), want.faces.len(), "{what}");
            assert_eq!(roles(&got), roles(&s), "{what}");
        }
    }
}

/// Quader mit scharfen Ecken, oben 5° und unten 3° um z = 8 geneigt.
fn leaning_block() -> Solid {
    let s = quader();
    let walls = faces_where(&s, |_, n| n.z.abs() < 0.2);
    single("Quader", lean(&s, walls, 8.0, 5.0, 3.0))
}

/// Rundet die vier aufrechten Ecken.
fn round_corners(s: &Solid, r: f64) -> Solid {
    let end = |x: f64, size: f64| x < 4.0 || x > size - 4.0;
    blend(s, r, false, |p| end(p.x, 40.0) && end(p.y, 30.0))
}

/// Die Schale versetzt auch gekippte Eckrundungen mit einem Knick an der Fuge. Gegenprobe: Der
/// Hohlraum ist der scharfe Körper, allseits versetzt und mit r − t gerundet.
#[test]
fn a_shell_follows_leaning_corner_rounds() {
    let sharp = leaning_block();
    let bare = round_corners(&sharp, 5.0);
    let lid = |z: f64| move |p: DVec3| (p.z - z).abs() < 1e-6;
    let rimmed = blend(&bare, 1.0, false, lid(20.0));
    let all: Vec<Id<Face>> = sharp.faces.iter().map(|(id, _)| id).collect();
    for t in [0.5, 1.5] {
        let hollow = round_corners(&single("Hohlraum", offset(&sharp, &all, -t)), 5.0 - t);
        // Die Deckelrundung r 1 bleibt innen nur bei dünner Wand.
        let hollow_rimmed = match t < 1.0 {
            true => blend(&hollow, 1.0 - t, false, lid(20.0 - t)),
            false => hollow.clone(),
        };
        for (what, s, hollow) in [
            ("ohne", &bare, &hollow),
            ("Deckel r 1", &rimmed, &hollow_rimmed),
        ] {
            let what = format!("{what}, {t}");
            let got = single(&what, shell(s, &inside(&[], t)));
            let (v, w) = (volume(&got), volume(s) - volume(hollow));
            println!("{what}: {v:.4} gerechnet {w:.4}");
            assert!((v - w).abs() < 2e-3, "{what}: {v} statt {w}");
            let open = single(&what, shell(s, &inside(&[bottom(s)], t)));
            assert!(volume(&open) < v, "{what}");
            // Der Hohlraum trägt die Namen seiner Quellen.
            let named = |f: &Face| f.tag.as_ref().unwrap().role.starts_with("innen/");
            let inner = got.faces.iter().filter(|(_, f)| named(f)).count();
            assert_eq!(inner, hollow.faces.len(), "{what}");
        }
    }
}

/// Fase am stehenden Deckel: Innen hat sie an den Ecken ungleiche Schenkel. Das Volumen der Wand
/// ist ein Polynom dritten Grades in der Dicke (nicht in Fusion gemessen).
#[test]
fn a_shell_follows_a_chamfer_over_leaning_corners() {
    let bare = round_corners(&leaning_block(), 5.0);
    let cut = blend(&bare, 1.0, true, |p| (p.z - 20.0).abs() < 1e-6);
    let part = |t: f64| {
        let got = single("Fase", shell(&cut, &inside(&[], t)));
        assert_eq!(got.faces.len(), 2 * cut.faces.len());
        volume(&got) / t
    };
    let [a, b, c, d] = [0.6, 0.9, 1.2, 1.5].map(part);
    assert!((d - 3.0 * c + 3.0 * b - a).abs() < 2e-3, "{a} {b} {c} {d}");
}

/// Außen abgerundet: Über den gekippten Ecken sind die Kanten Ellipsen (nicht in Fusion gemessen).
#[test]
fn a_round_shell_follows_leaning_corners() {
    let bare = round_corners(&leaning_block(), 5.0);
    let closed = steiner(&bare);
    // Die Wände neigen sich zu beiden Öffnungen hin: Dort endet die Wand eben.
    for (lid, z) in [(top(&bare), 20.0), (bottom(&bare), -50.0)] {
        let block = k().make_box(v3(100.0, 100.0, 50.0)).unwrap();
        let block = moved(&block, &DMat4::from_translation(v3(-30.0, -30.0, z)));
        let want = volume(&minus(&closed, &block));
        let open = round(request(&[lid], ShellWall::Outside(1.0)));
        let got = volume(&single("offen", shell(&bare, &open)));
        assert!((got - want).abs() < 2e-3, "{got} {want}");
    }
}

/// Nur eine Wand noch einmal neigen: Die Knicke der übrigen Eckrundungen stören dabei nicht.
#[test]
fn a_second_taper_follows_leaning_corner_rounds() {
    let right = |s: &Solid| faces_where(s, |_, n| n.x > 0.98);
    let sharp = leaning_block();
    let twice = single("scharf", lean(&sharp, right(&sharp), 8.0, 2.0, 2.0));
    let want = volume(&round_corners(&twice, 5.0));
    let bare = round_corners(&sharp, 5.0);
    let got = single("rund", lean(&bare, right(&bare), 8.0, 2.0, 2.0));
    println!("zweimal: {} gerechnet {want}", volume(&got));
    assert!((volume(&got) - want).abs() < 1e-3);
    assert_eq!(got.faces.len(), 18);
}

/// Ohne Flächenmarke (STEP) ist nicht sicher, dass die Fläche eine Rundung ist, und eine
/// veränderliche Rundung hat kein einzelnes Maß: Meldung statt eines falschen Körpers.
#[test]
fn an_unknown_freeform_face_is_refused() {
    let mut s = blend(&tilted_hole(15.0, 0.0), 2.0, false, rim(flat(20.0)));
    let ids: Vec<Id<Face>> = s.faces.iter().map(|(id, _)| id).collect();
    for id in ids {
        s.faces[id].tag = None;
    }
    let got = shift(&s, top(&s), 3.0);
    assert!(matches!(got, Err(FaceOpError::Unsupported(_))), "{got:?}");
}

/// Eine Wand versetzen nach ungleich geteilter Verjüngung: An den Ecken liegen die Fugen danach
/// 0,0175 mm je mm auseinander, zu kurz für die Eckrundung r 5. Jede Kante nimmt dann für sich weg, was
/// außerhalb ihrer Rundung liegt. Volumen unabhängig in Scheiben längs z gerechnet, nicht in Fusion gemessen.
#[test]
fn one_wall_moves_over_a_split_taper() {
    let bare = round_corners(&leaning_block(), 5.0);
    let wall = faces_where(&bare, |_, n| n.x > 0.98);
    assert_eq!(wall.len(), 2);
    let close = |s: &Solid, want: f64, what: &str| {
        let v = volume(s);
        assert!((v - want).abs() < 2e-3, "{what}: {v} statt {want}");
    };
    close(&bare, 22476.8510, "vorher");
    for (d, want) in [(1.0, 23062.4880), (0.5, 22769.6413), (-1.0, 21891.0906)] {
        let what = format!("Versatz {d}");
        let got = single(&what, offset(&bare, &wall, d));
        close(&got, want, &what);
        // Zwei Ecken bekommen je ein kleines Stück zwischen den beiden Rundungen dazu, mit der Marke
        // einer davon.
        assert_eq!(got.faces.len(), bare.faces.len() + 2, "{what}");
        let names = |s: &Solid| roles(s).into_iter().collect::<HashSet<_>>();
        assert_eq!(names(&got), names(&bare), "{what}");
        let back = offset(&got, &faces_where(&got, |_, n| n.x > 0.98), -d);
        close(&single(&what, back), 22476.8510, "zurück");
    }
}
