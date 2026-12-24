//! Bohrung „Bis“ an schräge und runde Flächen (TP 11, Angleich an Fusion): Das Bohrloch endet genau
//! an der Zielfläche, die Senkung bleibt ganz. Die Zahlen sind in Fusion gemessen. Der Quader ist
//! 60×60×60 mit einer Ecke im Ursprung, gebohrt wird von oben (z = 60), wenn nichts anderes steht.

use planora_feature::planes::{AxisRef, PlaneBase, PlaneDef, PlaneFeature, StdAxis};
use planora_feature::thread_library::ThreadStandard;
use planora_feature::*;
use planora_i18n::tr;
use planora_kernel::{BoolOp, Solid, Surface, validate::validate};
use planora_math::{DVec2, DVec3, Tolerance};
use planora_mesh::{TessellationOptions, mass_properties, tessellate};
use planora_sketch::Sketch;

const PI: f64 = std::f64::consts::PI;
const BLOCK: f64 = 216_000.0;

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
    let size = DVec3::splat(60.0);
    let origin = DVec3::ZERO;
    let q = neu(&mut d, "Quader", FeatureKind::Box { size, origin });
    (d, q)
}

fn ebene(d: &mut Document, def: PlaneDef) -> PlaneBase {
    let kind = FeatureKind::Plane(PlaneFeature::new(def));
    PlaneBase::Plane(neu(d, "Ebene", kind))
}

/// Ebene um `angle` Grad um die x-Achse der Welt gekippt und um `distance` entlang ihrer Normalen
/// verschoben.
fn gekippt(d: &mut Document, angle: f64, distance: f64) -> PlaneBase {
    let axis = AxisRef::Standard(StdAxis::X);
    let base = ebene(d, PlaneDef::Angle { axis, angle });
    let to = None;
    ebene(d, PlaneDef::Offset { base, distance, to })
}

/// Die Ebene z = 40 − y/2 aus der Messung.
fn schraege(d: &mut Document) -> HoleTarget {
    let a = (-0.5_f64).atan();
    HoleTarget::Base(gekippt(d, a.to_degrees(), 40.0 * a.cos()))
}

fn waagerecht(d: &mut Document, distance: f64) -> PlaneBase {
    let base = PlaneBase::Standard(StandardPlane::XY);
    let to = None;
    ebene(d, PlaneDef::Offset { base, distance, to })
}

/// Körper aus dem Kreis (x, z) mit dem Radius `r` entlang der y-Achse.
fn walze(d: &mut Document, (x, z): (f64, f64), r: f64) -> FeatureId {
    let plane = StandardPlane::XZ;
    let f = plane.frame();
    let c = DVec3::new(x, 0.0, z) - f.origin;
    let mut sketch = Sketch::new(f, "Skizze", Tolerance::default());
    let center = sketch.add_point(c.dot(f.x), c.dot(f.y));
    sketch.add_circle(center.unwrap(), r).unwrap();
    let s = neu(
        d,
        "Skizze",
        FeatureKind::Sketch(SketchFeature {
            sketch,
            plane: SketchPlane::Standard(plane),
            copies: vec![],
            formulas: Default::default(),
            text_formulas: Default::default(),
        }),
    );
    // In Richtung +y, gleich wohin die Ebene zeigt.
    let extrude = FeatureKind::Extrude {
        sketch: s,
        profiles: ProfileSel::Index(0),
        height: 60.0 * f.z.y.signum(),
        taper: 0.0,
        options: None,
    };
    neu(d, "Walze", extrude)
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
    let plane = waagerecht(d, 60.0);
    bohrung(d, q, plane, DVec3::new(x, y, 60.0), diameter, target)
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
    let options = TessellationOptions {
        chord_tolerance: 1e-4,
    };
    mass_properties(&tessellate(s, &options).unwrap()).volume
}

/// Abgetragenes Volumen auf 0,1 mm³.
#[track_caller]
fn assert_abtrag(d: &Document, f: FeatureId, expected: f64) {
    let v = BLOCK - volumen(koerper(d, f));
    assert!((v - expected).abs() < 0.1, "Abtrag {v} statt {expected}");
}

/// Zonen der Bohrung mit Flächenart und Bereich entlang `dir`, nach Namen sortiert.
fn zonen(d: &Document, f: FeatureId, dir: DVec3) -> Vec<(String, &'static str, f64, f64)> {
    let s = koerper(d, f);
    let mut out: Vec<_> = s
        .faces
        .iter()
        .filter_map(|(_, x)| {
            let t = x.tag.as_ref().filter(|t| t.origin == f.0)?;
            let zone = t.role.strip_prefix("Bohrung 0 ").expect("fremde Rolle");
            let kind = match x.surface {
                Surface::Plane { .. } => "eben",
                Surface::Cylinder { .. } => "Zylinder",
                Surface::Cone { .. } => "Kegel",
                Surface::Sphere { .. } => "Kugel",
                _ => "andere",
            };
            let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
            for h in std::iter::once(&x.outer)
                .chain(&x.inner)
                .flat_map(|l| &l.half_edges)
            {
                let e = &s.edges[h.edge];
                for i in 0..=400 {
                    let p = e.curve.point(e.t0 + (e.t1 - e.t0) * i as f64 / 400.0);
                    (lo, hi) = (lo.min(p.dot(dir)), hi.max(p.dot(dir)));
                }
            }
            Some((zone.to_string(), kind, lo, hi))
        })
        .collect();
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

#[track_caller]
fn assert_zonen(d: &Document, f: FeatureId, expected: &[(&str, &str, f64, f64)]) {
    let got = zonen(d, f, DVec3::Z);
    let same = got.len() == expected.len()
        && got.iter().zip(expected).all(|(g, e)| {
            g.0 == e.0 && g.1 == e.1 && (g.2 - e.2).abs() < 0.01 && (g.3 - e.3).abs() < 0.01
        });
    assert!(same, "{got:?}\nstatt\n{expected:?}");
}

/// Mittelwert von `g` über den Kreis mit dem Radius `r`, mal seine Fläche.
fn ueber_kreis(r: f64, g: impl Fn(f64, f64) -> f64) -> f64 {
    let (n, m) = (400, 720);
    let mut sum = 0.0;
    for i in 0..n {
        let rho = r * (i as f64 + 0.5) / n as f64;
        for j in 0..m {
            let a = 2.0 * PI * j as f64 / m as f64;
            sum += rho * g(rho * a.cos(), rho * a.sin());
        }
    }
    sum * (r / n as f64) * (2.0 * PI / m as f64)
}

const ZYL_12_30: HoleShape = HoleShape::Counterbore {
    diameter: 12.0,
    depth: 30.0,
};

// --- Messwerte aus Fusion ------------------------------------------------------------------

#[test]
fn a_parallel_plane_keeps_shoulder_and_tip() {
    let (mut d, q) = quader();
    let target = HoleTarget::Base(waagerecht(&mut d, 20.0));
    let h = oben(&mut d, q, (30.0, 30.0), 8.0, target);
    let id = bohre(&mut d, h);
    assert_zonen(
        &d,
        id,
        &[
            ("Spitze", "Kegel", 17.597, 20.0),
            ("Wand", "Zylinder", 20.0, 60.0),
        ],
    );
    assert_abtrag(&d, id, PI * 16.0 * (40.0 + 2.4034 / 3.0));
}

#[test]
fn a_sloping_plane_is_the_floor_with_and_without_a_tip_angle() {
    for tip in [Some(118.0), None] {
        let (mut d, q) = quader();
        let target = schraege(&mut d);
        let mut h = oben(&mut d, q, (30.0, 30.0), 8.0, target);
        h.tip_angle = tip;
        let id = bohre(&mut d, h);
        assert_zonen(
            &d,
            id,
            &[
                ("Boden", "eben", 23.0, 27.0),
                ("Wand", "Zylinder", 23.0, 60.0),
            ],
        );
        assert_abtrag(&d, id, PI * 16.0 * 35.0);
    }
}

#[test]
fn the_counterbore_stays_whole_above_a_sloping_plane() {
    let (mut d, q) = quader();
    let target = schraege(&mut d);
    let mut h = oben(&mut d, q, (30.0, 30.0), 6.0, target);
    h.shape = ZYL_12_30;
    let id = bohre(&mut d, h);
    assert_zonen(
        &d,
        id,
        &[
            ("Boden", "eben", 23.5, 26.5),
            ("Senkboden", "eben", 30.0, 30.0),
            ("Senkung", "Zylinder", 30.0, 60.0),
            ("Wand", "Zylinder", 23.5, 30.0),
        ],
    );
    assert_abtrag(&d, id, PI * (36.0 * 30.0 + 9.0 * 5.0));
}

#[test]
fn a_plane_above_the_counterbore_floor_leaves_only_the_sink() {
    let (mut d, q) = quader();
    let target = schraege(&mut d);
    let mut h = oben(&mut d, q, (30.0, 12.0), 6.0, target);
    h.shape = ZYL_12_30;
    let id = bohre(&mut d, h);
    assert_zonen(
        &d,
        id,
        &[
            ("Senkboden", "eben", 30.0, 30.0),
            ("Senkung", "Zylinder", 30.0, 60.0),
        ],
    );
    assert_abtrag(&d, id, PI * 36.0 * 30.0);
}

#[test]
fn the_countersink_stays_whole_above_a_sloping_plane() {
    let (mut d, q) = quader();
    let target = schraege(&mut d);
    let mut h = oben(&mut d, q, (30.0, 30.0), 6.0, target);
    h.shape = HoleShape::Countersink {
        diameter: 12.0,
        angle: 90.0,
    };
    let id = bohre(&mut d, h);
    assert_zonen(
        &d,
        id,
        &[
            ("Boden", "eben", 23.5, 26.5),
            ("Senkung", "Kegel", 57.0, 60.0),
            ("Wand", "Zylinder", 23.5, 57.0),
        ],
    );
    assert_abtrag(&d, id, PI * (63.0 + 9.0 * 32.0));
}

#[test]
fn from_outside_the_cylinder_is_the_floor() {
    for (x, lo, hi) in [(30.0, 9.596, 10.0), (40.0, 4.283, 9.079)] {
        let (mut d, q) = quader();
        let w = walze(&mut d, (30.0, -10.0), 20.0);
        let target = mantel(&d, w);
        let h = oben(&mut d, q, (x, 30.0), 8.0, target);
        let id = bohre(&mut d, h);
        assert_zonen(
            &d,
            id,
            &[
                ("Boden", "Zylinder", lo, hi),
                ("Wand", "Zylinder", lo, 60.0),
            ],
        );
        let depth = |u: f64, _| 70.0 - (400.0 - (x - 30.0 + u).powi(2)).sqrt();
        assert_abtrag(&d, id, ueber_kreis(4.0, depth));
    }
}

#[test]
fn from_inside_the_cylinder_is_the_floor() {
    let (mut d, q) = quader();
    let w = walze(&mut d, (30.0, 80.0), 55.0);
    let target = mantel(&d, w);
    let h = oben(&mut d, q, (30.0, 30.0), 8.0, target);
    let id = bohre(&mut d, h);
    assert_zonen(
        &d,
        id,
        &[
            ("Boden", "Zylinder", 25.0, 25.146),
            ("Wand", "Zylinder", 25.0, 60.0),
        ],
    );
    let depth = |u: f64, _| (55.0_f64.powi(2) - u * u).sqrt() - 20.0;
    assert_abtrag(&d, id, ueber_kreis(4.0, depth));
}

#[test]
fn a_hole_partly_beside_the_cylinder_is_an_error_with_a_reason() {
    // Die Achse trifft den Zylinder (bis x = 50), der Rand der Bohrung geht vorbei.
    for x in [48.0, 46.001, 49.9999] {
        let (mut d, q) = quader();
        let w = walze(&mut d, (30.0, -10.0), 20.0);
        let target = mantel(&d, w);
        let h = oben(&mut d, q, (x, 30.0), 8.0, target);
        let e = fehler(&mut d, h);
        assert!(e.contains(&tr!("hole-error-target-partial")), "{x}: {e}");
    }
}

// --- Darüber hinaus -----------------------------------------------------------------------

/// Schräg angesetzt: gemessen wird entlang der Bohrachse. Die Bohrung beginnt im Quader.
#[test]
fn a_tilted_axis_ends_at_the_target_too() {
    // Ziel eben: z = 10.
    let (mut d, q) = quader();
    let target = HoleTarget::Base(waagerecht(&mut d, 10.0));
    let start = gekippt(&mut d, 20.0, 30.0);
    let (s, c) = 20.0_f64.to_radians().sin_cos();
    let n = DVec3::new(0.0, -s, c);
    let at = DVec3::new(30.0, 0.0, 0.0) + n * 30.0 + DVec3::new(0.0, c, s) * 30.0;
    let h = bohrung(&d, q, start, at, 8.0, target);
    let axis = hole_axes(&d, &h, &[erster(q)]).unwrap()[0];
    assert!(axis.dir.distance(-n) < 1e-9, "{}", axis.dir);
    assert!(axis.origin.distance(at) < 1e-9);
    let id = bohre(&mut d, h);
    let on_axis = (at.z - 10.0) / c;
    let slope = 4.0 * s / c;
    let got = zonen(&d, id, -n);
    let t0 = at.dot(-n);
    assert_eq!(got.len(), 3, "{got:?}");
    assert_eq!((got[0].0.as_str(), got[0].1), ("Boden", "eben"));
    assert!((got[0].2 - t0 - on_axis + slope).abs() < 0.01, "{got:?}");
    assert!((got[0].3 - t0 - on_axis - slope).abs() < 0.01, "{got:?}");
    assert_abtrag(&d, id, PI * 16.0 * on_axis);

    // Ziel Zylinder r 20 um y, Achse im Schnitt x = 33.
    let (mut d, q) = quader();
    let w = walze(&mut d, (30.0, -10.0), 20.0);
    let target = mantel(&d, w);
    let start = gekippt(&mut d, 20.0, 30.0);
    let at = at + DVec3::X * 3.0;
    let mut h = bohrung(&d, q, start, at, 6.0, target);
    h.shape = HoleShape::Counterbore {
        diameter: 10.0,
        depth: 5.0,
    };
    let id = bohre(&mut d, h);
    let v = DVec3::new(0.0, c, s);
    let depth = |a: f64, b: f64| {
        let p = at + DVec3::X * a + v * b;
        (p.z + 10.0 - (400.0 - (p.x - 30.0).powi(2)).sqrt()) / c
    };
    let hole = ueber_kreis(3.0, depth) + PI * (25.0 - 9.0) * 5.0;
    assert_abtrag(&d, id, hole);
    let names: Vec<_> = zonen(&d, id, -n).into_iter().map(|z| (z.0, z.1)).collect();
    assert!(names.contains(&("Boden".into(), "Zylinder")), "{names:?}");
}

/// Kugel und Kegel, versetzt und mit dem Scheitel im Loch.
#[test]
fn a_sphere_and_a_cone_are_the_floor() {
    let origin = DVec3::new(30.0, 30.0, 10.0);
    let kugel = FeatureKind::Sphere {
        radius: 20.0,
        origin,
    };
    let kegel = FeatureKind::Cone {
        radius: 20.0,
        height: 20.0,
        origin,
    };
    for x in [31.5, 38.0] {
        for (kind, art) in [(&kugel, "Kugel"), (&kegel, "Kegel")] {
            let (mut d, q) = quader();
            let t = neu(&mut d, "Ziel", kind.clone());
            let target = mantel(&d, t);
            let h = oben(&mut d, q, (x, 30.0), 8.0, target);
            let id = bohre(&mut d, h);
            let depth = |a: f64, b: f64| {
                let r = (x - 30.0 + a).hypot(b);
                50.0 - if art == "Kugel" {
                    (400.0 - r * r).sqrt()
                } else {
                    20.0 - r
                }
            };
            let names: Vec<_> = zonen(&d, id, DVec3::Z)
                .into_iter()
                .map(|z| (z.0, z.1))
                .collect();
            assert_eq!(
                names,
                [("Boden".into(), art), ("Wand".into(), "Zylinder")],
                "{x}"
            );
            assert_abtrag(&d, id, ueber_kreis(4.0, depth));
        }
    }
}

/// Schneidet das Ziel den Senkboden, bleibt vom Loch nur, was darunter liegt.
#[test]
fn a_plane_through_the_counterbore_floor_leaves_part_of_the_hole() {
    let (mut d, q) = quader();
    let target = schraege(&mut d);
    // Auf der Achse z = 29,5; im Loch 28 bis 31, der Senkboden bei 30.
    let mut h = oben(&mut d, q, (30.0, 21.0), 6.0, target);
    h.shape = ZYL_12_30;
    let id = bohre(&mut d, h);
    let below = ueber_kreis(3.0, |_, b| (0.5 + b / 2.0).max(0.0));
    assert_abtrag(&d, id, PI * 36.0 * 30.0 + below);
    let names: Vec<_> = zonen(&d, id, DVec3::Z).into_iter().map(|z| z.0).collect();
    assert_eq!(names, ["Boden", "Senkboden", "Senkung", "Wand"]);
}

/// Das Ziel ist eine Fläche des gebohrten Körpers: Das Loch ist dort offen.
#[test]
fn to_a_face_of_the_same_body_the_hole_is_open() {
    let (mut d, q) = quader();
    let w = walze(&mut d, (30.0, 20.0), 10.0);
    let cut = FeatureKind::Boolean {
        target: erster(q),
        tool: erster(w),
        op: BoolOp::Difference,
    };
    let quer = neu(&mut d, "Querloch", cut);
    let target = mantel(&d, quer);
    let before = volumen(koerper(&d, quer));
    for x in [30.0, 33.0] {
        let mut d = d.clone();
        let mut h = oben(&mut d, quer, (x, 30.0), 8.0, target.clone());
        h.participants = Participants::Auto;
        let id = bohre(&mut d, h);
        let names: Vec<_> = zonen(&d, id, DVec3::Z).into_iter().map(|z| z.0).collect();
        assert_eq!(names, ["Wand"], "{x}");
        let depth = |a: f64, _| 40.0 - (100.0 - (x - 30.0 + a).powi(2)).sqrt();
        let gone = before - volumen(koerper(&d, id));
        let expected = ueber_kreis(4.0, depth);
        assert!((gone - expected).abs() < 0.1, "{gone} statt {expected}");
    }
}

/// „Richtung umkehren“ wirkt bei „Bis“ nicht, auch wenn die Achse das Ziel beidseits trifft.
#[test]
fn flip_does_nothing_at_to() {
    let (mut d, q) = quader();
    let w = walze(&mut d, (30.0, 30.0), 25.0);
    let target = mantel(&d, w);
    let start = waagerecht(&mut d, 35.0);
    let at = DVec3::new(30.0, 30.0, 35.0);
    let mut h = bohrung(&d, q, start, at, 8.0, target);
    let axis = |h: &HoleFeature| hole_axes(&d, h, &[erster(q), erster(w)]).unwrap()[0].dir;
    let plain = axis(&h);
    h.flip = true;
    assert_eq!(axis(&h), plain);
}

/// Die Namen der Flächen hängen nicht an der Lage und überstehen das Neurechnen.
#[test]
fn the_floor_keeps_its_name_when_the_target_moves() {
    let (mut d, q) = quader();
    let w = walze(&mut d, (30.0, -10.0), 20.0);
    let target = mantel(&d, w);
    let h = oben(&mut d, q, (30.0, 30.0), 8.0, target);
    let id = bohre(&mut d, h);
    let s = koerper(&d, id);
    let (face, _) = s
        .faces
        .iter()
        .find(|(_, f)| f.tag.as_ref().is_some_and(|t| t.role == "Bohrung 0 Boden"))
        .expect("Boden fehlt");
    let r = FaceRef::from_face(s, face, &Tolerance::default()).unwrap();
    // Eine zweite Bohrung von unten bis zum Boden der ersten bezieht sich auf ihn.
    let unten = PlaneBase::Standard(StandardPlane::XY);
    let floor = HoleTarget::Base(PlaneBase::Face(r));
    let at = DVec3::new(30.0, 30.0, 0.0);
    let mut second = bohrung(&d, id, unten, at, 4.0, floor);
    second.participants = Participants::Auto;
    let second = bohre(&mut d, second);
    d.update(id, |k| {
        let FeatureKind::Hole(h) = k else {
            unreachable!()
        };
        h.diameter = 9.0;
    })
    .unwrap();
    assert_eq!(d.feature(second).unwrap().status, FeatureStatus::Ok);
}

/// Das Gewinde reicht bis zur flachsten Stelle des Bodens; das Loch hat den Kerndurchmesser.
#[test]
fn a_thread_ends_at_the_shallowest_point_of_the_floor() {
    let (mut d, q) = quader();
    let target = schraege(&mut d);
    let mut h = oben(&mut d, q, (30.0, 30.0), 8.0, target);
    let thread =
        ThreadSpec::from_library(ThreadStandard::IsoMetric, "M10x1.5", "6H", true).unwrap();
    let depth = 35.0 - thread.dims.minor / 4.0;
    let tapped = |range| HoleTap::Tapped {
        thread: thread.clone(),
        range,
    };
    h.tap = tapped(None);
    let mut e = d.clone();
    bohre(&mut e, h.clone());
    let threads = cosmetic_threads(&e);
    assert_eq!(threads.len(), 1);
    assert!(threads[0].start.abs() < 1e-6);
    assert!((threads[0].end - depth).abs() < 1e-6, "{}", threads[0].end);
    h.tap = tapped(Some(ThreadRange {
        length: depth + 0.01,
        offset: 0.0,
    }));
    let text = fehler(&mut d, h);
    assert!(text.contains(&tr!("hole-error-thread-length")), "{text}");
}

/// Kegeliges Gewinde: Der Gewindekegel wird mit abgeschnitten.
#[test]
fn a_taper_thread_ends_at_a_sloping_plane() {
    let (mut d, q) = quader();
    let target = schraege(&mut d);
    let mut h = oben(&mut d, q, (30.0, 30.0), 8.0, target);
    h.tap = HoleTap::tapered(ThreadStandard::RcTaper, "Rc 1/4").unwrap();
    let id = bohre(&mut d, h);
    let names: Vec<_> = zonen(&d, id, DVec3::Z)
        .into_iter()
        .map(|z| (z.0, z.1))
        .collect();
    assert_eq!(
        names,
        [
            ("Boden".into(), "eben"),
            ("Verjüngung".into(), "Kegel"),
            ("Wand".into(), "Zylinder")
        ]
    );
}

/// Beginnt ein Teil des Lochs noch vor dem Zylinder, aus dem es austritt, fehlt dort nichts.
#[test]
fn a_hole_starting_partly_outside_the_cylinder_is_cut_from_its_start() {
    let (mut d, q) = quader();
    // Kreis um (30, 40) mit r = 22: Bei z = 60 liegt er zwischen x = 20,83 und 39,17.
    let w = walze(&mut d, (30.0, 40.0), 22.0);
    let target = mantel(&d, w);
    let h = oben(&mut d, q, (37.0, 30.0), 8.0, target);
    let id = bohre(&mut d, h);
    let depth = |a: f64, _| 20.0 + (484.0 - (7.0 + a).powi(2)).sqrt();
    assert_abtrag(&d, id, ueber_kreis(4.0, depth));
}
