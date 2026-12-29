//! Bohrung „Bis“ an Torus, ovale Flächen und Freiform (T-B4, T-A22, T-C17). Sollwerte aus Fusion:
//! `docs/superpowers/specs/2026-12-28-restpunkte-messung.md`. Quader 60×60×30 mit einer Ecke im
//! Ursprung, Bohrung Ø 4 von oben bei (x | 30); das Ziel ist die Fläche eines zweiten Körpers darin.

use planora_feature::planes::{PlaneBase, PlaneDef, PlaneFeature, PointRef};
use planora_feature::*;
use planora_i18n::tr;
use planora_kernel::{Solid, Surface, validate::validate};
use planora_math::{DQuat, DVec2, DVec3, Tolerance};
use planora_sketch::Sketch;

const PI: f64 = std::f64::consts::PI;
const BLOCK: f64 = 108_000.0;

fn erster(feature: FeatureId) -> BodyRef {
    BodyRef { feature, index: 0 }
}

fn koerper(d: &Document, f: FeatureId) -> &Solid {
    d.body(erster(f)).expect("Körper fehlt")
}

#[track_caller]
fn neu(d: &mut Document, name: &str, kind: FeatureKind) -> FeatureId {
    let id = d.add_feature(name, kind).unwrap();
    assert_eq!(d.feature(id).unwrap().status, FeatureStatus::Ok, "{name}");
    id
}

fn quader() -> (Document, FeatureId) {
    let mut d = Document::new();
    let size = DVec3::new(60.0, 60.0, 30.0);
    let origin = DVec3::ZERO;
    let q = neu(&mut d, "Quader", FeatureKind::Box { size, origin });
    (d, q)
}

fn ebene(d: &mut Document, def: PlaneDef) -> PlaneBase {
    let kind = FeatureKind::Plane(PlaneFeature::new(def));
    PlaneBase::Plane(neu(d, "Ebene", kind))
}

fn waagerecht(d: &mut Document, distance: f64) -> PlaneBase {
    let base = PlaneBase::Standard(StandardPlane::XY);
    let to = None;
    ebene(d, PlaneDef::Offset { base, distance, to })
}

fn skizze(d: &mut Document, sketch: Sketch) -> FeatureId {
    let kind = FeatureKind::Sketch(SketchFeature {
        sketch,
        plane: SketchPlane::Standard(StandardPlane::XZ),
        copies: vec![],
        formulas: Default::default(),
        text_formulas: Default::default(),
    });
    neu(d, "Skizze", kind)
}

/// Kreis (x, z) vom Radius r in der Ebene y = 0.
fn kreis((x, z): (f64, f64), r: f64) -> Sketch {
    let f = StandardPlane::XZ.frame();
    let mut sketch = Sketch::new(f, "Skizze", Tolerance::default());
    let c = DVec3::new(x, 0.0, z) - f.origin;
    let center = sketch.add_point(c.dot(f.x), c.dot(f.y)).unwrap();
    sketch.add_circle(center, r).unwrap();
    sketch
}

/// Zylinder längs Y (y 0 bis 60).
fn walze(d: &mut Document, at: (f64, f64), r: f64) -> FeatureId {
    let sketch = skizze(d, kreis(at, r));
    let extrude = FeatureKind::Extrude {
        sketch,
        profiles: ProfileSel::Index(0),
        height: 60.0 * StandardPlane::XZ.frame().z.y.signum(),
        taper: 0.0,
        options: None,
    };
    neu(d, "Walze", extrude)
}

fn gestreckt(d: &mut Document, f: FeatureId, factors: DVec3) -> FeatureId {
    let kind = FeatureKind::ScaleBodies(BodyScale {
        bodies: vec![erster(f)],
        point: PointRef::Origin,
        factors: ScaleFactors::Axes(factors),
    });
    neu(d, "Maßstab", kind)
}

/// Ring R 15, r 5 um (30; 30; 10), Achse Z.
fn ring(d: &mut Document) -> FeatureId {
    let f = StandardPlane::XZ.frame();
    let mut sketch = kreis((45.0, 10.0), 5.0);
    let mut point = |z: f64| {
        let c = DVec3::new(30.0, 0.0, z) - f.origin;
        sketch.add_point(c.dot(f.x), c.dot(f.y)).unwrap()
    };
    let (a, b) = (point(0.0), point(20.0));
    let axis = sketch.add_line(a, b).unwrap();
    let sketch = skizze(d, sketch);
    let kind = FeatureKind::Revolve {
        sketch,
        profiles: ProfileSel::Index(0),
        axis,
        options: None,
    };
    let r = neu(d, "Ring", kind);
    bewegt(d, r, DQuat::IDENTITY, DVec3::Y * 30.0)
}

fn bewegt(d: &mut Document, f: FeatureId, rotation: DQuat, translation: DVec3) -> FeatureId {
    let kind = FeatureKind::MoveBodies(BodyMove {
        bodies: vec![erster(f)],
        motion: Motion::Free {
            rotation,
            translation,
        },
    });
    neu(d, "Verschieben", kind)
}

/// Kugel r 10, gestreckt um (1,5; 1; 0,8), Mitte (30; 30; 10).
fn ei(d: &mut Document) -> FeatureId {
    let kind = FeatureKind::Sphere {
        radius: 10.0,
        origin: DVec3::new(20.0, 30.0, 12.5),
    };
    let s = neu(d, "Kugel", kind);
    gestreckt(d, s, DVec3::new(1.5, 1.0, 0.8))
}

/// Die runde Fläche von `f` als Ziel.
fn mantel(d: &Document, f: FeatureId) -> HoleTarget {
    let s = koerper(d, f);
    let (id, _) = s
        .faces
        .iter()
        .find(|(_, x)| !matches!(x.surface, Surface::Plane { .. }))
        .unwrap();
    let r = FaceRef::from_face(s, id, &Tolerance::default()).unwrap();
    HoleTarget::Base(PlaneBase::Face(r))
}

/// Bohrung in `q` von der Ebene `plane` am Weltpunkt `at`, 118°.
fn bohrung(
    d: &Document,
    q: FeatureId,
    plane: PlaneBase,
    at: DVec3,
    diameter: f64,
    target: HoleTarget,
) -> HoleFeature {
    let mut h = HoleFeature {
        placement: HolePlacement::AtPoint {
            plane: plane.clone(),
            point: HolePoint::Free(DVec2::ZERO),
            edges: vec![],
        },
        shape: HoleShape::Simple,
        tap: HoleTap::None,
        diameter,
        tip_angle: Some(118.0),
        extent: HoleExtent::Distance(1.0),
        flip: false,
        participants: Participants::Fixed(vec![erster(q)]),
        kept: Vec::new(),
    };
    // Lage des freien Punkts aus zwei Proben: Ursprung und Achsen der Ebene.
    let mut probe = |x: f64, y: f64| {
        let HolePlacement::AtPoint { point, .. } = &mut h.placement else {
            unreachable!()
        };
        *point = HolePoint::Free(DVec2::new(x, y));
        hole_axes(d, &h, &[erster(q)]).unwrap()[0].origin
    };
    let o = probe(0.0, 0.0);
    let (x, y) = (probe(1.0, 0.0) - o, probe(0.0, 1.0) - o);
    probe((at - o).dot(x), (at - o).dot(y));
    h.extent = HoleExtent::To { target };
    h
}

/// Bohrung von oben am Punkt (x, y).
fn oben(
    d: &mut Document,
    q: FeatureId,
    (x, y): (f64, f64),
    diameter: f64,
    target: HoleTarget,
) -> HoleFeature {
    let plane = waagerecht(d, 30.0);
    bohrung(d, q, plane, DVec3::new(x, y, 30.0), diameter, target)
}

fn bohre(d: &mut Document, h: HoleFeature) -> FeatureId {
    let id = d
        .add_feature("Bohrung", FeatureKind::Hole(Box::new(h)))
        .unwrap();
    assert_eq!(d.feature(id).unwrap().status, FeatureStatus::Ok);
    assert_eq!(d.feature(id).unwrap().warning(), None);
    validate(koerper(d, id)).unwrap();
    d.check_invariants().unwrap();
    id
}

fn fehler(d: &mut Document, h: HoleFeature) -> String {
    let id = d
        .add_feature("Bohrung", FeatureKind::Hole(Box::new(h)))
        .unwrap();
    let FeatureStatus::Error(e) = &d.feature(id).unwrap().status else {
        panic!("Fehler erwartet")
    };
    e.to_string()
}

fn volumen(s: &Solid) -> f64 {
    planora_measure::mass_properties(s, 1e-9, &|| false)
        .unwrap()
        .volume
}

fn abtrag(d: &Document, f: FeatureId) -> f64 {
    BLOCK - volumen(koerper(d, f))
}

type Ziel = fn(&mut Document) -> FeatureId;

fn oval(d: &mut Document) -> FeatureId {
    let w = walze(d, (20.0, 10.0), 8.0);
    gestreckt(d, w, DVec3::new(1.5, 1.0, 1.0))
}

/// Name, Zielkörper, x der Bohrung, Abtrag durch Integration über den Querschnitt.
const ZIELE: [(&str, Ziel, f64, f64); 3] = [
    ("Torus", ring, 47.0, 195.633_075),
    ("Freiform", ei, 33.0, 153.582_400),
    ("Oval", oval, 33.0, 154.375_198),
];
/// Abtrag aus der Differenz zweier großer Volumen in Fusion. Schon der Zylinder (159,176 statt genau
/// 159,136) zeigt, dass diese Differenz nur auf etwa 0,2 mm³ stimmt.
const FUSION: [f64; 3] = [195.635, 153.595, 154.545];

/// Der Boden ist ein Abdruck der Zielfläche, ohne Bohrspitze.
#[test]
fn every_kind_of_face_is_a_target() {
    for ((name, ziel, x, want), fusion) in ZIELE.into_iter().zip(FUSION) {
        let (mut d, q) = quader();
        let z = ziel(&mut d);
        let target = mantel(&d, z);
        let h = oben(&mut d, q, (x, 30.0), 4.0, target);
        let h = bohre(&mut d, h);
        let got = abtrag(&d, h);
        assert!((got - want).abs() < 1e-3, "{name}: {got} statt {want}");
        assert!((got - fusion).abs() < 0.2, "{name}: {got}, Fusion {fusion}");
        // Quader, Wand und Boden, sonst nichts.
        let s = koerper(&d, h);
        assert_eq!(s.faces.iter().count(), 8, "{name}");
        let kind = |s: &Surface| std::mem::discriminant(s);
        let goal = koerper(&d, z).faces.iter().map(|(_, f)| f.surface.clone());
        let goal = goal
            .filter(|s| !matches!(s, Surface::Plane { .. }))
            .last()
            .unwrap();
        let floor: Vec<_> = s
            .faces
            .iter()
            .filter(|(_, f)| kind(&f.surface) == kind(&goal))
            .collect();
        assert_eq!(floor.len(), 1, "{name}");
        let role = &floor[0].1.tag.as_ref().unwrap().role;
        assert!(role.contains("Boden"), "{name}: {role}");
    }
}

#[test]
fn the_target_must_cover_the_whole_hole() {
    let cases: [(&str, Ziel, f64, String); 6] = [
        ("Torus", ring, 30.0, tr!("hole-error-target-miss")),
        ("Torus", ring, 49.0, tr!("hole-error-target-partial")),
        ("Torus", ring, 51.0, tr!("hole-error-target-miss")),
        ("Torus innen", ring, 41.0, tr!("hole-error-target-partial")),
        ("Oval", oval, 41.0, tr!("hole-error-target-partial")),
        ("Freiform", ei, 44.0, tr!("hole-error-target-partial")),
    ];
    for (name, ziel, x, want) in cases {
        let (mut d, q) = quader();
        let z = ziel(&mut d);
        let target = mantel(&d, z);
        let h = oben(&mut d, q, (x, 30.0), 4.0, target);
        let got = fehler(&mut d, h);
        assert!(got.contains(&want), "{name} x {x}: {got}");
    }
}

/// Von unten aus dem Inneren des Zielkörpers heraus: Der Boden ist die Innenseite. Die Bohrung
/// beginnt in der Mitte des Körpers, das Volumen steht unter der Fläche.
#[test]
fn from_inside_the_face_is_the_floor_too() {
    // Höhe der Fläche über z = 10 an der Stelle (x, y), gemessen von der Mitte des Zielkörpers.
    let torus = |x: f64, y: f64| (25.0 - (x.hypot(y) - 15.0).powi(2)).sqrt();
    let egg = |x: f64, y: f64| 8.0 * (1.0 - (x / 15.0).powi(2) - (y / 10.0).powi(2)).sqrt();
    let flat = |x: f64, _: f64| 8.0 * (1.0 - (x / 12.0).powi(2)).sqrt();
    let hights: [&dyn Fn(f64, f64) -> f64; 3] = [&torus, &egg, &flat];
    for ((name, ziel, x, _), hight) in ZIELE.into_iter().zip(hights) {
        let (mut d, q) = quader();
        let z = ziel(&mut d);
        let target = mantel(&d, z);
        let plane = waagerecht(&mut d, 10.0);
        let mut h = bohrung(&d, q, plane, DVec3::new(x, 30.0, 10.0), 4.0, target);
        h.flip = true;
        let id = bohre(&mut d, h);
        let (n, m) = (400, 400);
        let mut want = 0.0;
        for i in 0..n {
            let r = 2.0 * (i as f64 + 0.5) / n as f64;
            for j in 0..m {
                let (s, c) = (2.0 * PI * j as f64 / m as f64).sin_cos();
                want += hight(x - 30.0 + r * c, r * s) * r;
            }
        }
        want *= 2.0 / n as f64 * 2.0 * PI / m as f64;
        let got = abtrag(&d, id);
        println!("{name} von innen: {got:.4} gerechnet {want:.4}");
        assert!((got - want).abs() < 2e-3, "{name}: {got} statt {want}");
    }
}

/// Senkung über dem Ziel, gekippter Zielkörper, Gewindebohrung: Der Rest des Wegs bleibt gleich.
#[test]
fn sinks_and_tilted_targets_work() {
    for (name, ziel, x, _) in ZIELE {
        let (mut d, q) = quader();
        let z = ziel(&mut d);
        // Um die Mitte des Zielkörpers gekippt.
        let turn = DQuat::from_rotation_y(0.2) * DQuat::from_rotation_x(0.15);
        let c = DVec3::new(30.0, 30.0, 10.0);
        let z = bewegt(&mut d, z, turn, c - turn * c);
        let target = mantel(&d, z);
        let plain = oben(&mut d, q, (x, 30.0), 4.0, target);
        let mut sunk = plain.clone();
        sunk.shape = HoleShape::Counterbore {
            diameter: 8.0,
            depth: 3.0,
        };
        let mut other = d.clone();
        let a = bohre(&mut d, plain);
        let b = bohre(&mut other, sunk);
        let more = abtrag(&other, b) - abtrag(&d, a);
        let want = PI * (16.0 - 4.0) * 3.0;
        assert!((more - want).abs() < 2e-3, "{name}: {more} statt {want}");
    }
}

/// Das Ziel gehört zum gebohrten Körper: Das Loch öffnet sich in ihn.
#[test]
fn a_target_face_of_the_same_body_opens_the_hole() {
    for (name, ziel, x, want) in ZIELE {
        let (mut d, q) = quader();
        let z = ziel(&mut d);
        let kind = FeatureKind::Boolean {
            target: erster(q),
            tool: erster(z),
            op: planora_kernel::BoolOp::Difference,
        };
        let c = neu(&mut d, "Abziehen", kind);
        let before = volumen(koerper(&d, c));
        let s = koerper(&d, c);
        let goal = s
            .faces
            .iter()
            .filter(|(_, f)| !matches!(f.surface, Surface::Plane { .. }))
            .map(|(id, _)| FaceRef::from_face(s, id, &Tolerance::default()).unwrap())
            .next()
            .unwrap();
        let target = HoleTarget::Base(PlaneBase::Face(goal));
        let h = oben(&mut d, c, (x, 30.0), 4.0, target);
        let h = bohre(&mut d, h);
        let got = before - volumen(koerper(&d, h));
        println!("{name} offen: {got:.4} erwartet {want}");
        assert!((got - want).abs() < 2e-3, "{name}: {got} statt {want}");
    }
}

/// Abtrag über dem Kreis r 2 um (x | 30), Höhe `f` an der Stelle (x, y), gemessen von (30 | 30).
fn ueber_kreis(x: f64, f: impl Fn(f64, f64) -> f64) -> f64 {
    let (n, m) = (2000, 800);
    let mut sum = 0.0;
    for i in 0..n {
        let r = 2.0 * (i as f64 + 0.5) / n as f64;
        for j in 0..m {
            let (s, c) = (2.0 * PI * (j as f64 + 0.5) / m as f64).sin_cos();
            sum += f(x - 30.0 + r * c, r * s) * r;
        }
    }
    sum * 2.0 / n as f64 * 2.0 * PI / m as f64
}

/// Aus dem Inneren heraus, aber die Platzierungsebene liegt so hoch, dass ein Teil des Lochs schon
/// neben dem Zielkörper beginnt: Dort fehlt nichts, wie am runden Zylinder.
#[test]
fn a_hole_starting_partly_outside_is_cut_from_its_start() {
    let torus = |x: f64, y: f64| (25.0 - (x.hypot(y) - 15.0).powi(2)).sqrt();
    let egg = |x: f64, y: f64| 8.0 * (1.0 - (x / 15.0).powi(2) - (y / 10.0).powi(2)).sqrt();
    let flat = |x: f64, _: f64| 8.0 * (1.0 - (x / 12.0).powi(2)).sqrt();
    let hights: [&dyn Fn(f64, f64) -> f64; 3] = [&torus, &egg, &flat];
    for (((name, ziel, x, _), hight), up) in ZIELE.into_iter().zip(hights).zip([4.3, 7.75, 7.6]) {
        let (mut d, q) = quader();
        let z = ziel(&mut d);
        let target = mantel(&d, z);
        let plane = waagerecht(&mut d, 10.0 + up);
        let at = DVec3::new(x, 30.0, 10.0 + up);
        let h = bohrung(&d, q, plane, at, 4.0, target);
        let id = bohre(&mut d, h);
        let want = ueber_kreis(x, |x, y| up + hight(x, y));
        let got = abtrag(&d, id);
        println!("{name} halb außen: {got:.4} gerechnet {want:.4}");
        assert!((got - want).abs() < 2e-3, "{name}: {got} statt {want}");
    }
}

/// Ovaler Kegel, gerade und mit der Spitze im Loch.
#[test]
fn an_oval_cone_is_a_target() {
    for x in [33.0, 30.5] {
        let (mut d, q) = quader();
        let kind = FeatureKind::Cone {
            radius: 10.0,
            height: 20.0,
            origin: DVec3::new(20.0, 30.0, 0.0),
        };
        let k = neu(&mut d, "Kegel", kind);
        let k = gestreckt(&mut d, k, DVec3::new(1.5, 1.0, 1.0));
        let target = mantel(&d, k);
        let h = oben(&mut d, q, (x, 30.0), 4.0, target);
        let h = bohre(&mut d, h);
        // Höhe des Kegels 20 − 2 · √((x/1,5)² + y²).
        let want = ueber_kreis(x, |x, y| 10.0 + 2.0 * (x / 1.5).hypot(y));
        let got = abtrag(&d, h);
        println!("Kegel x {x}: {got:.4} gerechnet {want:.4}");
        assert!((got - want).abs() < 2e-3, "{got} statt {want}");
    }
}

/// Fehlt der Freiformfläche im Loch ein Stück, deckt sie es nicht: am Rand oder als kleines Loch
/// mitten darin.
#[test]
fn gaps_in_the_face_are_an_error() {
    for (what, lo, hi) in [
        ("Rand", (34.2, 0.0), (60.0, 60.0)),
        ("Loch", (33.6, 30.3), (33.9, 30.6)),
    ] {
        let (mut d, q) = quader();
        let e = ei(&mut d);
        let kind = FeatureKind::Box {
            size: DVec3::new(hi.0 - lo.0, hi.1 - lo.1, 30.0),
            origin: DVec3::new(lo.0, lo.1, -5.0),
        };
        let b = neu(&mut d, "Messer", kind);
        let kind = FeatureKind::Boolean {
            target: erster(e),
            tool: erster(b),
            op: planora_kernel::BoolOp::Difference,
        };
        let c = neu(&mut d, "Abziehen", kind);
        let s = koerper(&d, c);
        let free = |f: &planora_kernel::Face| matches!(f.surface, Surface::Nurbs(_));
        let (id, _) = s.faces.iter().find(|(_, f)| free(f)).unwrap();
        let goal = FaceRef::from_face(s, id, &Tolerance::default()).unwrap();
        let target = HoleTarget::Base(PlaneBase::Face(goal));
        let h = oben(&mut d, q, (33.0, 30.0), 4.0, target);
        let got = fehler(&mut d, h);
        assert!(
            got.contains(&tr!("hole-error-target-partial")),
            "{what}: {got}"
        );
    }
}
