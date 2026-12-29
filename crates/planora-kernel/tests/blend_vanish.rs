//! Eine Fläche ist genau so hoch wie die Rundung oder Fase (Restpunkte vor dev.10, Aufgabe 4.3,
//! Ursache U5): Sie entfällt, und die Fläche dahinter grenzt direkt an die neue. Fusion macht es
//! ebenso (M-F2, Fall k2 der Messung zu TP 12; der ganze Fall steht in `pattern_faces` in
//! planora-feature). Die Sollwerte hier sind exakt gerechnet.

use planora_kernel::blend::{BlendEdge, BlendError, BlendKind, BlendRequest, Blended};
use planora_kernel::*;
use planora_math::{DMat4, DVec2, DVec3, Frame};
use std::f64::consts::PI;

fn k() -> AnalyticKernel {
    AnalyticKernel::default()
}

fn at(x: f64, y: f64, z: f64) -> DMat4 {
    DMat4::from_translation(DVec3::new(x, y, z))
}

fn put(s: &Solid, m: DMat4) -> Solid {
    k().transform(s, &m).unwrap()
}

/// Zylinder auf der z-Achse ab `z`, Naht um `seam` Grad gedreht.
fn bar(r: f64, z: f64, h: f64, seam: f64) -> Solid {
    let c = k().make_cylinder(r, h).unwrap();
    put(
        &c,
        at(0.0, 0.0, z) * DMat4::from_rotation_z(seam.to_radians()),
    )
}

/// Platte 40 × 40 × 10 um die z-Achse, Oberseite bei z 0.
fn plate() -> Solid {
    let b = k().make_box(DVec3::new(40.0, 40.0, 10.0)).unwrap();
    put(&b, at(-20.0, -20.0, -10.0))
}

fn join(a: &Solid, b: &Solid) -> Solid {
    k().boolean(a, b, BoolOp::Union).unwrap()
}

fn volume(s: &Solid) -> f64 {
    planora_measure::mass_properties(s, 1e-9, &|| false)
        .unwrap()
        .volume
}

/// Kanten, deren Punkte (Anfang, Mitte, Ende) alle `on` erfüllen.
fn edges(s: &Solid, on: impl Fn(DVec3) -> bool) -> Vec<Id<Edge>> {
    let hit = |e: &Edge| {
        [0.0, 0.3, 0.5, 1.0]
            .iter()
            .all(|f| on(e.curve.point(e.t0 + f * (e.t1 - e.t0))))
    };
    s.edges
        .iter()
        .filter(|(_, e)| hit(e))
        .map(|(id, _)| id)
        .collect()
}

/// Kreis um die z-Achse.
fn ring(s: &Solid, r: f64, z: f64) -> Vec<Id<Edge>> {
    edges(s, |p| {
        (p.x.hypot(p.y) - r).abs() < 1e-9 && (p.z - z).abs() < 1e-9
    })
}

fn blend(s: &Solid, e: &[Id<Edge>], kind: BlendKind) -> Result<Blended, BlendError> {
    assert!(!e.is_empty(), "keine Kante gefunden");
    let edges = e
        .iter()
        .map(|&edge| BlendEdge {
            edge,
            first_face: None,
        })
        .collect();
    k().blend(
        s,
        &BlendRequest {
            edges,
            kind,
            tangent_chain: false,
        },
    )
}

fn round(radius: f64) -> BlendKind {
    BlendKind::Fillet { radius }
}

fn bevel(distance: f64) -> BlendKind {
    BlendKind::ChamferEqual { distance }
}

/// Zwickel zwischen Wand und Boden, um eine Achse im Abstand `r0` gedreht.
fn foot(r0: f64, r: f64) -> f64 {
    let a = (1.0 - PI / 4.0) * r * r;
    2.0 * PI * (r0 + r * (10.0 - 3.0 * PI) / (3.0 * (4.0 - PI))) * a
}

/// Dasselbe für die Fase.
fn foot_bevel(r0: f64, d: f64) -> f64 {
    2.0 * PI * (r0 + d / 3.0) * d * d / 2.0
}

/// Volumen, Gültigkeit, Anwendungsprobe und Flächenzahl gegen den Körper vorher.
fn check(what: &str, s: &Solid, e: &[Id<Edge>], kind: BlendKind, add: f64, faces: isize) {
    let b = blend(s, e, kind).unwrap_or_else(|e| panic!("{what}: {e}"));
    validate(&b.solid).unwrap();
    let got = volume(&b.solid) - volume(s);
    assert!((got - add).abs() < 1e-6, "{what}: {got} statt {add}");
    let more = b.solid.faces.len() as isize - s.faces.len() as isize;
    assert_eq!(more, faces, "{what}");
    assert!(
        planora_mesh::blend_volume_probe(s, &b, 0.01).unwrap(),
        "{what}"
    );
}

/// k2 im Kleinen: Zapfen r 6, 2 hoch, mit und ohne Durchgangsloch r 2,5.
#[test]
fn a_boss_as_high_as_its_foot() {
    for seam in [0.0, 37.0, 180.0] {
        let full = join(&plate(), &bar(6.0, 0.0, 2.0, seam));
        let holed = k()
            .boolean(&full, &bar(2.5, -20.0, 40.0, 0.0), BoolOp::Difference)
            .unwrap();
        for s in [full, holed] {
            let e = ring(&s, 6.0, 0.0);
            check(
                &format!("Rundung, Naht {seam}"),
                &s,
                &e,
                round(2.0),
                foot(6.0, 2.0),
                0,
            );
            check(
                &format!("Fase, Naht {seam}"),
                &s,
                &e,
                bevel(2.0),
                foot_bevel(6.0, 2.0),
                0,
            );
        }
    }
}

/// Hinter der wegfallenden Wand liegt ein Kegel mit eigener, gedrehter Naht.
#[test]
fn a_cone_behind_the_wall_keeps_its_seam() {
    for seam in [0.0, 37.0, 90.0] {
        let line = |x: f64, y: f64| Segment::Line {
            to: DVec2::new(x, y),
        };
        let chain = ProfileLoop {
            start: DVec2::new(0.0, 0.0),
            segments: vec![line(6.0, 0.0), line(4.0, 5.0), line(0.0, 5.0)],
        };
        let cone = cone_of(&chain, seam);
        let s = join(
            &join(&plate(), &bar(6.0, 0.0, 2.0, 0.0)),
            &put(&cone, at(0.0, 0.0, 2.0)),
        );
        let e = ring(&s, 6.0, 0.0);
        check(
            &format!("Kegel, Naht {seam}"),
            &s,
            &e,
            round(2.0),
            foot(6.0, 2.0),
            0,
        );
    }
}

/// Drehkörper eines Profils in (Radius, Höhe) um die z-Achse.
fn cone_of(chain: &ProfileLoop, seam: f64) -> Solid {
    let s = k().revolve(chain, &Frame::WORLD).unwrap();
    put(&s, DMat4::from_rotation_z(seam.to_radians()))
}

/// Prisma über einem Profil in der xy-Ebene.
fn prism(outer: ProfileLoop, z: f64, h: f64) -> Solid {
    let p = Profile {
        outer,
        holes: Vec::new(),
    };
    put(&k().extrude(&p, &Frame::WORLD, h).unwrap(), at(0.0, 0.0, z))
}

/// Gerade Stufe über die ganze Breite: Die Wand entfällt, ihre Seitenkanten auch.
#[test]
fn a_straight_step_as_high_as_the_radius() {
    let line = |x: f64, y: f64| Segment::Line {
        to: DVec2::new(x, y),
    };
    let steps = ProfileLoop {
        start: DVec2::new(0.0, 0.0),
        segments: vec![
            line(40.0, 0.0),
            line(40.0, 10.0),
            line(15.0, 10.0),
            line(15.0, 12.0),
            line(0.0, 12.0),
            line(0.0, 0.0),
        ],
    };
    let s = prism(steps, 0.0, 40.0);
    let e = edges(&s, |p| {
        (p.x - 15.0).abs() < 1e-9 && (p.y - 10.0).abs() < 1e-9
    });
    check("Stufe rund", &s, &e, round(2.0), (4.0 - PI) * 40.0, 0);
    check("Stufe schräg", &s, &e, bevel(2.0), 2.0 * 40.0, 0);
}

/// Zapfen 12 × 12 mit runden Ecken r 3: Vier ebene und vier runde Wände entfallen in einem Zug.
#[test]
fn a_rounded_square_loses_all_walls() {
    let line = |x: f64, y: f64| Segment::Line {
        to: DVec2::new(x, y),
    };
    let arc = |cx: f64, cy: f64| Segment::Arc {
        center: DVec2::new(cx, cy),
        sweep: PI / 2.0,
    };
    let outline = ProfileLoop {
        start: DVec2::new(-3.0, -6.0),
        segments: vec![
            line(3.0, -6.0),
            arc(3.0, -3.0),
            line(6.0, 3.0),
            arc(3.0, 3.0),
            line(-3.0, 6.0),
            arc(-3.0, 3.0),
            line(-6.0, -3.0),
            arc(-3.0, -3.0),
        ],
    };
    let s = join(&plate(), &prism(outline, 0.0, 2.0));
    let e = edges(&s, |p| {
        p.z.abs() < 1e-9 && p.x.abs() < 6.0 + 1e-9 && p.y.abs() < 6.0 + 1e-9
    });
    assert_eq!(e.len(), 8);
    let a = (1.0 - PI / 4.0) * 4.0;
    check(
        "Quader rund",
        &s,
        &e,
        round(2.0),
        24.0 * a + foot(3.0, 2.0),
        0,
    );
    let add = 24.0 * 2.0 + foot_bevel(3.0, 2.0);
    check("Quader schräg", &s, &e, bevel(2.0), add, 0);
}

/// Runde Tasche so tief wie die Rundung am Boden, und Scheibe so dick wie die an ihrer Oberkante.
#[test]
fn a_pocket_and_a_disc_of_the_same_height() {
    let (a, c) = (
        (1.0 - PI / 4.0) * 4.0,
        (10.0 - 3.0 * PI) / (3.0 * (4.0 - PI)),
    );
    let inner = 2.0 * PI * (6.0 - 2.0 * c) * a;
    let inner_bevel = 2.0 * PI * (6.0 - 2.0 / 3.0) * 2.0;
    for seam in [0.0, 37.0] {
        let drill = bar(6.0, -2.0, 5.0, seam);
        let pocket = k().boolean(&plate(), &drill, BoolOp::Difference).unwrap();
        let e = ring(&pocket, 6.0, -2.0);
        check("Tasche rund", &pocket, &e, round(2.0), inner, 0);
        check("Tasche schräg", &pocket, &e, bevel(2.0), inner_bevel, 0);
        let disc = bar(6.0, 0.0, 2.0, seam);
        let e = ring(&disc, 6.0, 2.0);
        check("Scheibe rund", &disc, &e, round(2.0), -inner, 0);
        check("Scheibe schräg", &disc, &e, bevel(2.0), -inner_bevel, 0);
    }
}

/// Nur bei genau passender Höhe: darunter bleibt ein Rest der Wand, darüber ist das Maß zu groß.
#[test]
fn a_little_more_or_less_is_not_the_same() {
    let s = join(&plate(), &bar(6.0, 0.0, 2.0, 0.0));
    let e = ring(&s, 6.0, 0.0);
    check("knapp darunter", &s, &e, round(1.999), foot(6.0, 1.999), 1);
    for r in [2.001, 2.5] {
        let got = blend(&s, &e, round(r));
        assert!(
            matches!(got, Err(BlendError::TooLarge { .. })),
            "{:?}",
            got.map(|_| ())
        );
    }
}
