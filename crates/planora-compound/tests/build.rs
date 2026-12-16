//! Bau eines Verbund-Körpers: Volumen, Rollen, Kopien, Fehler und Abbruch.

use planora_compound::*;
use planora_kernel::{AnalyticKernel, Profile, ProfileLoop, Segment, Solid, validate};
use planora_math::{DVec2, DVec3, Frame, PI};
use std::collections::BTreeSet;
use std::sync::atomic::AtomicBool;

fn k() -> AnalyticKernel {
    AnalyticKernel::default()
}

fn vol(s: &Solid) -> f64 {
    planora_measure::mass_properties(s, 1e-9, &|| false)
        .unwrap()
        .volume
}

fn rel(a: f64, b: f64) -> f64 {
    (a - b).abs() / b.abs()
}

fn roles(s: &Solid) -> BTreeSet<String> {
    s.faces
        .iter()
        .filter_map(|(_, f)| f.tag.as_ref())
        .inspect(|t| assert_eq!(t.origin, 0, "Herkunft bleibt dem Aufrufer"))
        .map(|t| t.role.clone())
        .collect()
}

fn count_role(s: &Solid, role: &str) -> usize {
    s.faces
        .iter()
        .filter(|(_, f)| f.tag.as_ref().is_some_and(|t| t.role == role))
        .count()
}

fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Profile {
    Profile {
        outer: ProfileLoop::rectangle(DVec2::new(x0, y0), DVec2::new(x1, y1)),
        holes: vec![],
    }
}

fn circle(cx: f64, cy: f64, r: f64) -> Profile {
    Profile {
        outer: ProfileLoop::circle(DVec2::new(cx, cy), r),
        holes: vec![],
    }
}

fn at_z(z: f64) -> Frame {
    Frame {
        origin: DVec3::new(0.0, 0.0, z),
        ..Frame::WORLD
    }
}

fn extrude(key: &str, op: StepOp, frame: Frame, profile: Profile, depth: f64) -> ShapeStep {
    ShapeStep {
        key: key.into(),
        op,
        shape: Shape::Extrude {
            frame,
            profile,
            depth,
            direction: Direction::OneSide,
            taper_deg: 0.0,
        },
        copies: Copies::Once,
    }
}

fn reverse(mut s: ShapeStep) -> ShapeStep {
    if let Shape::Extrude { direction, .. } = &mut s.shape {
        *direction = Direction::Reverse;
    }
    s
}

fn copies(mut s: ShapeStep, c: Copies) -> ShapeStep {
    s.copies = c;
    s
}

fn recipe(steps: Vec<ShapeStep>) -> CompoundRecipe {
    CompoundRecipe {
        steps: steps.into_iter().map(Step::Shape).collect(),
    }
}

fn ok(steps: Vec<ShapeStep>) -> Solid {
    let s = build(&k(), &recipe(steps), None, None).unwrap();
    validate(&s).expect("gültig");
    assert_eq!(s.shell_count(), 1);
    s
}

fn block_mit_tasche_rezept() -> Vec<ShapeStep> {
    vec![
        extrude(
            "block",
            StepOp::New,
            Frame::WORLD,
            rect(0.0, 0.0, 40.0, 40.0),
            20.0,
        ),
        reverse(extrude(
            "tasche",
            StepOp::Cut,
            at_z(20.0),
            rect(5.0, 5.0, 35.0, 35.0),
            15.0,
        )),
    ]
}

#[test]
fn block_mit_tasche() {
    let s = ok(block_mit_tasche_rezept());
    assert!(rel(vol(&s), 32000.0 - 13500.0) < 1e-9, "{}", vol(&s));
    let r = roles(&s);
    for role in [
        "block/Deckel",
        "block/Wand 1",
        "tasche/Boden",
        "tasche/Wand 1",
    ] {
        assert!(r.contains(role), "{role} fehlt in {r:?}");
    }
    // Der Deckel des Ausschnitts liegt in der Oberseite und fällt weg.
    assert!(!r.contains("tasche/Deckel"), "{r:?}");
}

/// Grundplatte mit 4 × 4 Magnetlöchern von unten.
fn magnete(key: &str) -> ShapeStep {
    copies(
        extrude(
            key,
            StepOp::Cut,
            Frame::WORLD,
            circle(10.5, 10.5, 3.25),
            2.4,
        ),
        Copies::Grid {
            count1: 4,
            count2: 4,
            step1: 21.0,
            step2: 21.0,
        },
    )
}

#[test]
fn magnete_als_raster() {
    let s = ok(vec![
        extrude(
            "block",
            StepOp::New,
            Frame::WORLD,
            rect(0.0, 0.0, 84.0, 84.0),
            7.0,
        ),
        magnete("magnete"),
    ]);
    // 84·84·7 − 16·π·3,25²·2,4 = 49392 − 405,6·π
    let expect = 84.0 * 84.0 * 7.0 - 16.0 * PI * 3.25 * 3.25 * 2.4;
    assert!(rel(vol(&s), expect) < 1e-6, "{} != {expect}", vol(&s));
    let r = roles(&s);
    for i in 1..=16 {
        for role in ["Wand 1", "Deckel"] {
            let full = format!("magnete#{i}/{role}");
            assert!(r.contains(&full), "{full} fehlt");
        }
    }
    assert!(!r.contains("magnete#17/Wand 1"));
    assert!(!r.iter().any(|x| x.starts_with("magnete/")), "{r:?}");
}

/// Mittelpunkt der Lochwand einer Kopie (Mittel der Ecken ihrer Kanten genügt nicht bei
/// Vollkreisen; hier der Mittelpunkt der Kreiskurve).
fn hole_center(s: &Solid, role: &str) -> DVec3 {
    let (_, f) = s
        .faces
        .iter()
        .find(|(_, f)| f.tag.as_ref().is_some_and(|t| t.role == role))
        .unwrap_or_else(|| panic!("{role} fehlt"));
    match &f.surface {
        planora_kernel::Surface::Cylinder { frame, .. } => frame.origin,
        other => panic!("{other:?}"),
    }
}

#[test]
fn raster_zaehlt_erst_richtung_1() {
    // Rahmen gedreht: x-Richtung = Welt-y, Richtung 2 = z × x = −Welt-x.
    let frame = Frame {
        origin: DVec3::ZERO,
        x: DVec3::Y,
        y: -DVec3::X,
        z: DVec3::Z,
    };
    let s = ok(vec![
        extrude(
            "block",
            StepOp::New,
            Frame::WORLD,
            rect(-30.0, -10.0, 10.0, 30.0),
            5.0,
        ),
        copies(
            extrude("loch", StepOp::Cut, frame, circle(0.0, 0.0, 1.0), 2.0),
            Copies::Grid {
                count1: 2,
                count2: 2,
                step1: 10.0,
                step2: 20.0,
            },
        ),
    ]);
    let c = |i: u32| {
        let p = hole_center(&s, &format!("loch#{i}/Wand 1"));
        DVec2::new(p.x, p.y)
    };
    let near = |a: DVec2, b: DVec2| a.distance(b) < 1e-9;
    assert!(near(c(1), DVec2::new(0.0, 0.0)), "{:?}", c(1));
    assert!(near(c(2), DVec2::new(0.0, 10.0)), "{:?}", c(2));
    assert!(near(c(3), DVec2::new(-20.0, 0.0)), "{:?}", c(3));
    assert!(near(c(4), DVec2::new(-20.0, 10.0)), "{:?}", c(4));
}

#[test]
fn kopien_ueberlappen() {
    // Zwei Löcher r = 2 im Abstand 2, 3 tief von unten: Vereinigung zweier Kreise.
    let s = ok(vec![
        extrude(
            "block",
            StepOp::New,
            Frame::WORLD,
            rect(0.0, 0.0, 20.0, 20.0),
            5.0,
        ),
        copies(
            extrude(
                "loch",
                StepOp::Cut,
                Frame::WORLD,
                circle(0.0, 0.0, 2.0),
                3.0,
            ),
            Copies::At(vec![
                DVec3::new(8.0, 10.0, 0.0),
                DVec3::new(10.0, 10.0, 0.0),
            ]),
        ),
    ]);
    let (r, d) = (2.0f64, 2.0f64);
    let lens = 2.0 * r * r * (d / (2.0 * r)).acos() - d / 2.0 * (4.0 * r * r - d * d).sqrt();
    let union = 2.0 * PI * r * r - lens;
    let expect = 2000.0 - 3.0 * union;
    assert!(rel(vol(&s), expect) < 1e-6, "{} != {expect}", vol(&s));
    let rs = roles(&s);
    assert!(rs.contains("loch#1/Wand 1") && rs.contains("loch#2/Wand 1"));
}

#[test]
fn schnittmenge() {
    let s = ok(vec![
        extrude(
            "wuerfel",
            StepOp::New,
            Frame::WORLD,
            rect(0.0, 0.0, 10.0, 10.0),
            10.0,
        ),
        extrude(
            "zylinder",
            StepOp::Intersect,
            at_z(-5.0),
            circle(5.0, 5.0, 3.0),
            20.0,
        ),
    ]);
    assert!(rel(vol(&s), 90.0 * PI) < 1e-6, "{}", vol(&s));
    let r = roles(&s);
    assert!(
        r.contains("zylinder/Wand 1") && r.contains("wuerfel/Deckel"),
        "{r:?}"
    );
}

/// Behälter-artig: Korpus n × m Raster, Magnete von unten, Innenraum von oben.
fn behaelter(n: u32, m: u32, hoehe: f64, mit_magneten: bool) -> Vec<ShapeStep> {
    let (w, l) = (42.0 * f64::from(n), 42.0 * f64::from(m));
    let mut steps = vec![extrude(
        "korpus",
        StepOp::New,
        Frame::WORLD,
        rect(0.0, 0.0, w, l),
        hoehe,
    )];
    if mit_magneten {
        steps.push(copies(
            extrude(
                "magnete",
                StepOp::Cut,
                Frame::WORLD,
                circle(8.0, 8.0, 3.25),
                2.4,
            ),
            Copies::Grid {
                count1: n,
                count2: m,
                step1: 42.0,
                step2: 42.0,
            },
        ));
    }
    steps.push(reverse(extrude(
        "innen",
        StepOp::Cut,
        at_z(hoehe),
        rect(2.0, 2.0, w - 2.0, l - 2.0),
        hoehe - 5.0,
    )));
    steps
}

fn with_prefix(r: &BTreeSet<String>, prefix: &str) -> BTreeSet<String> {
    r.iter()
        .filter(|x| x.starts_with(prefix))
        .cloned()
        .collect()
}

#[test]
fn rollen_unabhaengig_vom_wegfall() {
    let mit = roles(&ok(behaelter(2, 2, 20.0, true)));
    let ohne = roles(&ok(behaelter(2, 2, 20.0, false)));
    assert!(mit.iter().any(|x| x.starts_with("magnete#4/")));
    for p in ["korpus/", "innen/"] {
        assert!(!with_prefix(&mit, p).is_empty());
        assert_eq!(with_prefix(&mit, p), with_prefix(&ohne, p), "{p}");
    }
}

#[test]
fn rollen_bleiben_bei_masswechsel() {
    let a = roles(&ok(behaelter(3, 3, 20.0, true)));
    let b = roles(&ok(behaelter(2, 2, 27.0, true)));
    let ka = with_prefix(&a, "korpus/");
    assert!(
        ka.contains("korpus/Deckel") && ka.contains("korpus/Wand 4"),
        "{ka:?}"
    );
    assert_eq!(ka, with_prefix(&b, "korpus/"));
    assert_eq!(with_prefix(&a, "innen/"), with_prefix(&b, "innen/"));
}

#[test]
fn zerfaellt() {
    let e = build(
        &k(),
        &recipe(vec![
            extrude(
                "block",
                StepOp::New,
                Frame::WORLD,
                rect(0.0, 0.0, 30.0, 10.0),
                5.0,
            ),
            extrude(
                "schlitz",
                StepOp::Cut,
                at_z(-1.0),
                rect(14.0, -1.0, 16.0, 11.0),
                7.0,
            ),
        ]),
        None,
        None,
    )
    .unwrap_err();
    assert_eq!(
        (e.step, e.key.as_str(), &e.kind),
        (2, "schlitz", &ErrorKind::Splits)
    );
    assert!(!e.unsupported);
}

#[test]
fn getrennte_kopien_als_erster_schritt_zerfallen() {
    let e = build(
        &k(),
        &recipe(vec![copies(
            extrude(
                "bloecke",
                StepOp::New,
                Frame::WORLD,
                rect(0.0, 0.0, 1.0, 1.0),
                1.0,
            ),
            Copies::Grid {
                count1: 2,
                count2: 1,
                step1: 3.0,
                step2: 1.0,
            },
        )]),
        None,
        None,
    )
    .unwrap_err();
    assert_eq!((e.step, e.kind), (1, ErrorKind::Splits));
}

fn tapered(
    key: &str,
    profile: Profile,
    depth: f64,
    direction: Direction,
    taper_deg: f64,
) -> ShapeStep {
    ShapeStep {
        key: key.into(),
        op: StepOp::New,
        shape: Shape::Extrude {
            frame: Frame::WORLD,
            profile,
            depth,
            direction,
            taper_deg,
        },
        copies: Copies::Once,
    }
}

/// Pyramidenstumpf mit Quadraten der Seiten `a` und `b` und Höhe `h`.
fn frustum(a: f64, b: f64, h: f64) -> f64 {
    h / 3.0 * (a * a + b * b + a * b)
}

fn z_range(s: &Solid) -> (f64, f64) {
    s.vertices
        .iter()
        .fold((f64::MAX, f64::MIN), |(lo, hi), (_, v)| {
            (lo.min(v.point.z), hi.max(v.point.z))
        })
}

/// Größtes x der Ecken in der Höhe `z`.
fn max_x_at(s: &Solid, z: f64) -> f64 {
    s.vertices
        .iter()
        .filter(|(_, v)| (v.point.z - z).abs() < 1e-9)
        .map(|(_, v)| v.point.x)
        .fold(f64::MIN, f64::max)
}

#[test]
fn symmetrisch_verjuengt() {
    for deg in [5.0f64, -5.0] {
        let s = ok(vec![tapered(
            "fuss",
            rect(0.0, 0.0, 10.0, 10.0),
            10.0,
            Direction::Symmetric,
            deg,
        )]);
        let d = 5.0 * deg.to_radians().tan();
        let far = 10.0 + 2.0 * d;
        let expect = 2.0 * frustum(10.0, far, 5.0);
        assert!(
            rel(vol(&s), expect) < 1e-6,
            "{deg}: {} != {expect}",
            vol(&s)
        );
        assert_eq!(z_range(&s), (-5.0, 5.0));
        // Beide Enden wachsen bzw. schrumpfen gleich, die Skizzenebene bleibt das Profil.
        assert!((max_x_at(&s, 5.0) - (10.0 + d)).abs() < 1e-9);
        assert!((max_x_at(&s, -5.0) - (10.0 + d)).abs() < 1e-9);
        assert!((max_x_at(&s, 0.0) - 10.0).abs() < 1e-9);
        let r = roles(&s);
        for n in 1..=4 {
            let (oben, unten) = (format!("fuss/Wand {n}"), format!("fuss/Wand {n}, unten"));
            assert!(r.contains(&oben) && r.contains(&unten), "{r:?}");
            // Die untere Wand n stößt an die obere Wand n (gleiches Segment).
            let e = s.edges_between(|t| t.role == oben, |t| t.role == unten);
            assert_eq!(e.len(), 1, "Wand {n}");
        }
        assert_eq!(count_role(&s, "fuss/Deckel"), 1);
        assert_eq!(count_role(&s, "fuss/Boden"), 1);
        assert_eq!(r.len(), 10, "{r:?}");
    }
}

#[test]
fn symmetrisch_verjuengt_mit_loch() {
    let p = Profile {
        outer: ProfileLoop::rectangle(DVec2::ZERO, DVec2::new(20.0, 20.0)),
        holes: vec![ProfileLoop::rectangle(
            DVec2::new(5.0, 5.0),
            DVec2::new(15.0, 15.0),
        )],
    };
    let s = ok(vec![tapered("rahmen", p, 4.0, Direction::Symmetric, 10.0)]);
    let d = 2.0 * 10f64.to_radians().tan();
    // Außen wächst, das Loch schrumpft: je Hälfte Stumpf außen minus Stumpf innen.
    let half = frustum(20.0, 20.0 + 2.0 * d, 2.0) - frustum(10.0, 10.0 - 2.0 * d, 2.0);
    assert!(
        rel(vol(&s), 2.0 * half) < 1e-6,
        "{} != {}",
        vol(&s),
        2.0 * half
    );
    let r = roles(&s);
    for n in 1..=4 {
        let (oben, unten) = (
            format!("rahmen/Loch 1, Wand {n}"),
            format!("rahmen/Loch 1, Wand {n}, unten"),
        );
        assert!(r.contains(&oben) && r.contains(&unten), "{r:?}");
        assert_eq!(
            s.edges_between(|t| t.role == oben, |t| t.role == unten)
                .len(),
            1
        );
    }
}

#[test]
fn symmetrisch_ohne_verjuengung_wie_programm() {
    let s = ok(vec![tapered(
        "block",
        rect(0.0, 0.0, 10.0, 10.0),
        10.0,
        Direction::Symmetric,
        0.0,
    )]);
    assert_eq!(z_range(&s), (-5.0, 5.0));
    let r = roles(&s);
    assert!(r.contains("block/Boden") && r.contains("block/Wand 1"));
    assert!(!r.iter().any(|x| x.ends_with(", unten")));
}

#[test]
fn rueckwaerts_verjuengt() {
    // Rückwärts mit positivem Winkel: wächst nach unten, Deckel in der Skizzenebene.
    let s = ok(vec![tapered(
        "fuss",
        rect(0.0, 0.0, 10.0, 10.0),
        5.0,
        Direction::Reverse,
        5.0,
    )]);
    let d = 5.0 * 5f64.to_radians().tan();
    assert_eq!(z_range(&s), (-5.0, 0.0));
    assert!((max_x_at(&s, 0.0) - 10.0).abs() < 1e-9);
    assert!((max_x_at(&s, -5.0) - (10.0 + d)).abs() < 1e-9);
    assert!(rel(vol(&s), frustum(10.0, 10.0 + 2.0 * d, 5.0)) < 1e-6);
    let deckel = s
        .faces
        .iter()
        .find(|(_, f)| f.tag.as_ref().is_some_and(|t| t.role == "fuss/Deckel"))
        .map(|(_, f)| f.surface.point(0.0, 0.0).z);
    assert_eq!(deckel, Some(0.0));
}

#[test]
fn verjuengung_zu_gross() {
    let e = build(
        &k(),
        &recipe(vec![tapered(
            "fuss",
            rect(0.0, 0.0, 2.0, 2.0),
            10.0,
            Direction::OneSide,
            -30.0,
        )]),
        None,
        None,
    )
    .unwrap_err();
    assert_eq!(
        (e.step, e.kind, e.unsupported),
        (1, ErrorKind::TaperTooLarge, false)
    );
}

#[test]
fn verjuengung_an_bogenecke_ist_grenze() {
    // Halbkreis mit gerader Kante: zwei Ecken ohne tangentialen Übergang.
    let p = Profile {
        outer: ProfileLoop {
            start: DVec2::new(-5.0, 0.0),
            segments: vec![
                Segment::Line {
                    to: DVec2::new(5.0, 0.0),
                },
                Segment::Arc {
                    center: DVec2::ZERO,
                    sweep: PI,
                },
            ],
        },
        holes: vec![],
    };
    let e = build(
        &k(),
        &recipe(vec![tapered("d", p, 2.0, Direction::OneSide, 3.0)]),
        None,
        None,
    )
    .unwrap_err();
    assert!(matches!(e.kind, ErrorKind::Kernel(_)), "{e:?}");
    assert!(e.unsupported);
}

#[test]
fn drehung() {
    // Rechteck 2 × 5 an der y-Achse, um sie gedreht: Zylinder r = 2, h = 5.
    let s = ok(vec![ShapeStep {
        key: "welle".into(),
        op: StepOp::New,
        shape: Shape::Revolve {
            frame: Frame::WORLD,
            profile: rect(0.0, 0.0, 2.0, 5.0),
            axis: (DVec2::ZERO, DVec2::new(0.0, 1.0)),
            angle_deg: 360.0,
        },
        copies: Copies::Once,
    }]);
    assert!(rel(vol(&s), 20.0 * PI) < 1e-6, "{}", vol(&s));
    assert!(
        roles(&s).iter().all(|r| r.starts_with("welle/Fläche ")),
        "{:?}",
        roles(&s)
    );
}

/// Drehschritt um die y-Achse der Ebene (Profil: x = Radius, y = Höhe).
fn revolve_step(profile: Profile, angle_deg: f64) -> ShapeStep {
    ShapeStep {
        key: "welle".into(),
        op: StepOp::New,
        shape: Shape::Revolve {
            frame: Frame::WORLD,
            profile,
            axis: (DVec2::ZERO, DVec2::new(0.0, 1.0)),
            angle_deg,
        },
        copies: Copies::Once,
    }
}

#[test]
fn teildrehung_90_grad_gelingt() {
    // Rechteck r 0..20 × z 0..50, Viertel: π·20²·50/4 = 5000π.
    let s = ok(vec![revolve_step(rect(0.0, 0.0, 20.0, 50.0), 90.0)]);
    assert!(rel(vol(&s), 5000.0 * PI) < 1e-3, "{}", vol(&s));
}

#[test]
fn profil_mit_loch_dreht_jetzt() {
    // r 10..30, z 0..20 mit Loch r 15..25, z 5..15, voll: 12000π. Der Hohlraum ist eine innere
    // Schale desselben Körpers, kein getrenntes Teil.
    let mut p = rect(10.0, 0.0, 30.0, 20.0);
    p.holes = vec![ProfileLoop::rectangle(
        DVec2::new(15.0, 5.0),
        DVec2::new(25.0, 15.0),
    )];
    let s = build(&k(), &recipe(vec![revolve_step(p, 360.0)]), None, None).unwrap();
    assert_eq!(s.shell_count(), 2);
    assert!(rel(vol(&s), 12000.0 * PI) < 1e-3, "{}", vol(&s));
}

#[test]
fn zwei_getrennte_teile_bleiben_splits() {
    // Zwei Ringe, die sich nicht berühren (r 0..2 und r 5..7, je z 0..5), in einem Schritt.
    let e = build(
        &k(),
        &recipe(vec![
            revolve_step(rect(0.0, 0.0, 2.0, 5.0), 360.0),
            ShapeStep {
                key: "zweite".into(),
                op: StepOp::Join,
                shape: Shape::Revolve {
                    frame: Frame::WORLD,
                    profile: rect(5.0, 0.0, 7.0, 5.0),
                    axis: (DVec2::ZERO, DVec2::new(0.0, 1.0)),
                    angle_deg: 360.0,
                },
                copies: Copies::Once,
            },
        ]),
        None,
        None,
    )
    .unwrap_err();
    assert_eq!(e.kind, ErrorKind::Splits, "{e:?}");
}

#[test]
fn hohlraum_koerper_plus_getrenntes_teil_bleibt_splits() {
    // Körper mit Hohlraum (drei Schalen mit dem zweiten Teil): zwei getrennte Teile.
    let mut p = rect(10.0, 0.0, 30.0, 20.0);
    p.holes = vec![ProfileLoop::rectangle(
        DVec2::new(15.0, 5.0),
        DVec2::new(25.0, 15.0),
    )];
    let mut zweite = revolve_step(rect(40.0, 0.0, 50.0, 10.0), 360.0);
    zweite.key = "zweite".into();
    zweite.op = StepOp::Join;
    let e = build(
        &k(),
        &recipe(vec![revolve_step(p, 360.0), zweite]),
        None,
        None,
    )
    .unwrap_err();
    assert_eq!(e.kind, ErrorKind::Splits, "{e:?}");
}

#[test]
fn ring_ohne_achskante_dreht_jetzt() {
    // r 10..20, z 0..10, voll: 3000π, vier Flächen.
    let s = ok(vec![revolve_step(rect(10.0, 0.0, 20.0, 10.0), 360.0)]);
    assert!(rel(vol(&s), 3000.0 * PI) < 1e-3, "{}", vol(&s));
    assert_eq!(s.faces.iter().count(), 4);
}

#[test]
fn winkel_null_ueber_360_und_nan_bleiben_ungueltig() {
    for a in [0.0, 360.1, f64::NAN] {
        let e = build(
            &k(),
            &recipe(vec![revolve_step(rect(0.0, 0.0, 2.0, 5.0), a)]),
            None,
            None,
        )
        .unwrap_err();
        assert!(
            matches!(e.kind, ErrorKind::Kernel(_)) && !e.unsupported,
            "{a}: {e:?}"
        );
    }
}

#[test]
fn voll_mit_achskante_bleibt_bitgleich_alter_weg() {
    let profile = rect(0.0, 0.0, 2.0, 5.0);
    let s = ok(vec![revolve_step(profile.clone(), 360.0)]);
    let (chain, frame) = planora_kernel::revolve_chain(
        &profile,
        DVec2::ZERO,
        DVec2::new(0.0, 1.0),
        &Frame::WORLD,
        k().tolerance.linear,
    )
    .unwrap();
    let old = planora_kernel::Kernel::revolve(&k(), &chain, &frame).unwrap();
    let want: BTreeSet<String> = old
        .faces
        .iter()
        .filter_map(|(_, f)| f.tag.as_ref())
        .map(|t| format!("welle/{}", t.role))
        .collect();
    assert_eq!(roles(&s), want);
    assert_eq!(vol(&s), vol(&old));
}

#[test]
fn abbruch() {
    let cancel = AtomicBool::new(true);
    let e = build(
        &k(),
        &recipe(block_mit_tasche_rezept()),
        Some(&cancel),
        None,
    )
    .unwrap_err();
    assert_eq!((e.step, e.kind), (1, ErrorKind::Cancelled));
    // Ohne gesetztes Flag baut derselbe Weg (abbrechbare Boolesche Operation) normal.
    let go = AtomicBool::new(false);
    let s = build(&k(), &recipe(block_mit_tasche_rezept()), Some(&go), None).unwrap();
    assert!(rel(vol(&s), 18500.0) < 1e-9);
}

#[test]
fn aufbau_wird_zuerst_geprueft() {
    let e = build(&k(), &CompoundRecipe { steps: vec![] }, None, None).unwrap_err();
    assert_eq!(e.kind, ErrorKind::Empty);
}

/// Höhe der ebenen Fläche mit der Rolle `role` (genau eine).
fn plane_z(s: &Solid, role: &str) -> f64 {
    let faces: Vec<f64> = s
        .faces
        .iter()
        .filter(|(_, f)| f.tag.as_ref().is_some_and(|t| t.role == role))
        .map(|(_, f)| match &f.surface {
            planora_kernel::Surface::Plane { frame } => frame.origin.z,
            other => panic!("{role}: {other:?}"),
        })
        .collect();
    assert_eq!(faces.len(), 1, "{role}");
    faces[0]
}

#[test]
fn deckel_und_boden_liegen_mit_und_ohne_verjuengung_gleich() {
    for (direction, deckel, boden) in [
        (Direction::Reverse, 0.0, -6.0),
        (Direction::Symmetric, 3.0, -3.0),
    ] {
        for deg in [0.0, 4.0, -4.0] {
            let s = ok(vec![tapered(
                "f",
                rect(0.0, 0.0, 10.0, 10.0),
                6.0,
                direction,
                deg,
            )]);
            let at = (plane_z(&s, "f/Deckel"), plane_z(&s, "f/Boden"));
            assert!(
                (at.0 - deckel).abs() < 1e-12 && (at.1 - boden).abs() < 1e-12,
                "{direction:?} {deg}°: {at:?}"
            );
        }
    }
}

#[test]
fn ungueltige_drehachse() {
    for axis in [
        (DVec2::ZERO, DVec2::ZERO),
        (DVec2::ZERO, DVec2::new(f64::NAN, 1.0)),
    ] {
        let e = build(
            &k(),
            &recipe(vec![ShapeStep {
                key: "welle".into(),
                op: StepOp::New,
                shape: Shape::Revolve {
                    frame: Frame::WORLD,
                    profile: rect(0.0, 0.0, 2.0, 5.0),
                    axis,
                    angle_deg: 360.0,
                },
                copies: Copies::Once,
            }]),
            None,
            None,
        )
        .unwrap_err();
        assert_eq!(
            (e.step, e.kind, e.unsupported),
            (1, ErrorKind::BadAxis, false)
        );
    }
}

#[test]
fn schritt_entfernt_alles() {
    let block = || {
        extrude(
            "block",
            StepOp::New,
            Frame::WORLD,
            rect(0.0, 0.0, 10.0, 10.0),
            5.0,
        )
    };
    for weg in [
        extrude(
            "weg",
            StepOp::Cut,
            at_z(-1.0),
            rect(-1.0, -1.0, 11.0, 11.0),
            7.0,
        ),
        extrude(
            "weg",
            StepOp::Intersect,
            at_z(0.0),
            rect(20.0, 0.0, 30.0, 10.0),
            5.0,
        ),
    ] {
        let e = build(&k(), &recipe(vec![block(), weg]), None, None).unwrap_err();
        assert_eq!(
            (e.step, e.key.as_str(), &e.kind),
            (2, "weg", &ErrorKind::Vanished)
        );
        assert!(!e.unsupported);
    }
}

#[test]
fn abbruch_nach_dem_ersten_schritt() {
    // Die Marke fällt, sobald Schritt 1 fertig ist: Schritt 2 baut nicht mehr.
    let cancel = AtomicBool::new(false);
    let _hook = cancel_after_steps_for_tests(1);
    let e = build(
        &k(),
        &recipe(block_mit_tasche_rezept()),
        Some(&cancel),
        None,
    )
    .unwrap_err();
    assert_eq!((e.step, e.key.as_str()), (2, "tasche"));
    assert_eq!(e.kind, ErrorKind::Cancelled);
    assert!(!e.unsupported);
}

/// Platte mit vielen getrennten Löchern: die Kopien werden nur zusammengelegt, das Ausschneiden
/// ist eine einzige, lange Boolesche Operation.
fn lochplatte(n: u32) -> CompoundRecipe {
    let size = 20.0 * f64::from(n);
    recipe(vec![
        extrude(
            "platte",
            StepOp::New,
            Frame::WORLD,
            rect(0.0, 0.0, size, size),
            10.0,
        ),
        copies(
            reverse(extrude(
                "loch",
                StepOp::Cut,
                at_z(10.0),
                circle(10.0, 10.0, 3.0),
                5.0,
            )),
            Copies::Grid {
                count1: n,
                count2: n,
                step1: 20.0,
                step2: 20.0,
            },
        ),
    ])
}

/// Nur die Löcher (erster Schritt, keine Boolesche Operation): die Zeit vor dem Ausschneiden.
fn nur_loecher(n: u32) -> CompoundRecipe {
    let mut r = lochplatte(n);
    r.steps.remove(0);
    if let Step::Shape(s) = &mut r.steps[0] {
        s.op = StepOp::New;
    }
    r
}

#[test]
fn abbruch_greift_mitten_im_booleschen_schritt() {
    use planora_kernel::boolean::{cancel_at_check_for_tests, checks_for_tests};
    let n = 12;
    // Gezählt werden die Prüfstellen des Kerns, nicht die Zeit: vor dem Ausschneiden (Formteile
    // bauen, zusammenlegen) und gesamt, je ohne Abbruch.
    let c0 = checks_for_tests();
    let _ = build(&k(), &nur_loecher(n), None, None);
    let c1 = checks_for_tests();
    build(&k(), &lochplatte(n), None, None).unwrap();
    let c2 = checks_for_tests();
    let vorher = c1 - c0;
    let boolesch = (c2 - c1) - vorher;
    assert!(
        boolesch >= 8,
        "das Ausschneiden hat Prüfstellen: {boolesch}"
    );
    // Die Marke fällt, wenn das Ausschneiden ein Viertel seiner Prüfstellen hinter sich hat.
    let cancel = AtomicBool::new(false);
    let start = checks_for_tests();
    let ziel = vorher + boolesch / 4;
    let _marke = cancel_at_check_for_tests(start + ziel);
    let e = build(&k(), &lochplatte(n), Some(&cancel), None).unwrap_err();
    assert_eq!((e.step, e.kind), (2, ErrorKind::Cancelled));
    // Der Schritt endet an genau dieser Prüfstelle, nicht erst nach dem Ausschneiden.
    assert_eq!(checks_for_tests() - start, ziel);
}

/// Gesamtreview I2: Zwei Kopien, die sich genau berühren (Schrittweite = Breite), liegen innerhalb
/// des Zuschlags `BOX_MARGIN_REL` der Hüllquader. Sie gehen darum über den Baum der Vereinigungen
/// und verschmelzen zu einem Körper; zusammengelegt ergäben sie zwei Schalen (`Splits`).
#[test]
fn beruehrende_kopien_verschmelzen() {
    for (n, m) in [(2, 1), (2, 2)] {
        let s = ok(vec![copies(
            extrude(
                "fuss",
                StepOp::New,
                Frame::WORLD,
                rect(0.0, 0.0, 10.0, 10.0),
                5.0,
            ),
            Copies::Grid {
                count1: n,
                count2: m,
                step1: 10.0,
                step2: 10.0,
            },
        )]);
        let soll = 500.0 * f64::from(n * m);
        assert!((vol(&s) - soll).abs() < 1e-6, "{n}×{m}: {}", vol(&s));
    }
}
