//! Bohrung „Bis“ an schräge und runde Flächen (TP 11, Angleich an Fusion): Das Bohrloch endet genau
//! an der Zielfläche, die Senkung bleibt ganz. Die Zahlen sind in Fusion gemessen. Der Quader ist
//! 60×60×60 mit einer Ecke im Ursprung, gebohrt wird von oben (z = 60), wenn nichts anderes steht.

use planora_feature::planes::{AxisRef, PlaneBase, PlaneDef, PlaneFeature, StdAxis};
use planora_feature::thread_library::{ThreadLibrary, ThreadStandard};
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

/// Körper aus dem Kreis (x, z) mit dem Radius `r` entlang der y-Achse, y 0 bis 60.
fn walze(d: &mut Document, (x, z): (f64, f64), r: f64) -> FeatureId {
    walze_lang(d, (x, z), r, 60.0, None)
}

/// Wie [`walze`], von y = 0 bis `length` (auch negativ). Mit `halves` besteht der Mantel aus zwei
/// Halbschalen; die Nähte liegen unter diesem Winkel (Grad gegen x) und gegenüber.
fn walze_lang(
    d: &mut Document,
    (x, z): (f64, f64),
    r: f64,
    length: f64,
    halves: Option<f64>,
) -> FeatureId {
    let plane = StandardPlane::XZ;
    let f = plane.frame();
    let mut sketch = Sketch::new(f, "Skizze", Tolerance::default());
    let point = |sketch: &mut Sketch, x: f64, z: f64| {
        let c = DVec3::new(x, 0.0, z) - f.origin;
        sketch.add_point(c.dot(f.x), c.dot(f.y)).unwrap()
    };
    let center = point(&mut sketch, x, z);
    if let Some(a) = halves {
        let (s, c) = a.to_radians().sin_cos();
        let p = point(&mut sketch, x + r * c, z + r * s);
        let q = point(&mut sketch, x - r * c, z - r * s);
        sketch.add_arc(center, p, q).unwrap();
        sketch.add_arc(center, q, p).unwrap();
    } else {
        sketch.add_circle(center, r).unwrap();
    }
    walze_aus(
        d,
        sketch,
        SketchPlane::Standard(plane),
        length * f.z.y.signum(),
    )
}

fn walze_aus(d: &mut Document, sketch: Sketch, plane: SketchPlane, height: f64) -> FeatureId {
    let s = neu(
        d,
        "Skizze",
        FeatureKind::Sketch(SketchFeature {
            sketch,
            plane,
            copies: vec![],
            formulas: Default::default(),
            text_formulas: Default::default(),
        }),
    );
    let extrude = FeatureKind::Extrude {
        sketch: s,
        profiles: ProfileSel::Index(0),
        height,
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

/// Abgetragenes Volumen auf 0,2 mm³ (so genau ist das Netz).
#[track_caller]
fn assert_abtrag(d: &Document, f: FeatureId, expected: f64) {
    let v = BLOCK - volumen(koerper(d, f));
    assert!((v - expected).abs() < 0.2, "Abtrag {v} statt {expected}");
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

/// Wandert das Ziel, wandert der Boden mit und behält seinen Namen: Eine zweite Bohrung von unten,
/// die bis zu ihm geht, findet ihn wieder.
#[test]
fn the_floor_keeps_its_name_when_the_target_moves() {
    let kugel = |z: f64| FeatureKind::Sphere {
        radius: 20.0,
        origin: DVec3::new(30.0, 30.0, z),
    };
    let (mut d, q) = quader();
    let t = neu(&mut d, "Ziel", kugel(10.0));
    let target = mantel(&d, t);
    let h = oben(&mut d, q, (33.0, 30.0), 8.0, target);
    let id = bohre(&mut d, h);
    let s = koerper(&d, id);
    let (face, _) = s
        .faces
        .iter()
        .find(|(_, f)| f.tag.as_ref().is_some_and(|t| t.role == "Bohrung 0 Boden"))
        .expect("Boden fehlt");
    let r = FaceRef::from_face(s, face, &Tolerance::default()).unwrap();
    let unten = PlaneBase::Standard(StandardPlane::XY);
    let floor = HoleTarget::Base(PlaneBase::Face(r));
    let at = DVec3::new(33.0, 30.0, 0.0);
    let mut second = bohrung(&d, id, unten, at, 4.0, floor);
    second.participants = Participants::Auto;
    let second = bohre(&mut d, second);
    for z in [10.0, 3.0] {
        d.update(t, |k| *k = kugel(z)).unwrap();
        for f in [id, second] {
            assert_eq!(d.feature(f).unwrap().status, FeatureStatus::Ok);
            assert_eq!(d.feature(f).unwrap().warning(), None);
        }
        // Kugelfläche über dem Kreis; darüber liegt das erste, darunter das zweite Loch.
        let top = |a: f64, b: f64| z + (400.0 - (3.0 + a).powi(2) - b * b).sqrt();
        let first = ueber_kreis(4.0, |a, b| 60.0 - top(a, b));
        assert_abtrag(&d, id, first);
        assert_abtrag(&d, second, first + ueber_kreis(2.0, top));
        let boden = zonen(&d, id, DVec3::Z).remove(0);
        assert_eq!((boden.0.as_str(), boden.1), ("Boden", "Kugel"));
    }
}

/// Das Gewinde reicht bis zur flachsten Stelle des Bodens; das Loch hat den Kerndurchmesser.
#[test]
fn a_thread_ends_at_the_shallowest_point_of_the_floor() {
    let (mut d, q) = quader();
    let target = schraege(&mut d);
    let mut h = oben(&mut d, q, (30.0, 30.0), 8.0, target);
    let thread = ThreadSpec::from_library(
        &ThreadLibrary::default(),
        ThreadStandard::IsoMetric,
        "M10x1.5",
        "6H",
        true,
        true,
    )
    .unwrap();
    let depth = 35.0 - thread.dims.minor / 4.0;
    let tapped = |range| HoleTap::Tapped {
        thread: thread.clone(),
        range,
        modeled: false,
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

// --- Nur so weit, wie es die runde Fläche gibt ----------------------------------------------

/// Fläche von `f` mit der Trägerfläche `kind`, die `p` enthält (auf ihrem Rand reicht).
fn flaeche_bei(d: &Document, f: FeatureId, p: DVec3) -> HoleTarget {
    use planora_kernel::boolean::{Containment, face_geom, point_in_face};
    let s = koerper(d, f);
    let tol = Tolerance::default();
    let (id, _) = s
        .faces
        .iter()
        .find(|(id, x)| {
            let (u, v) = x.surface.project(p);
            !matches!(x.surface, Surface::Plane { .. })
                && x.surface.point(u, v).distance(p) < 1e-6
                && point_in_face(&face_geom(s, *id), p, &tol) != Containment::Outside
        })
        .expect("keine runde Fläche an der Stelle");
    HoleTarget::Base(PlaneBase::Face(FaceRef::from_face(s, id, &tol).unwrap()))
}

/// Quader z 30 bis 60 vereinigt mit einer Walze r 30: Es gibt nur ihre untere Hälfte. Die obere
/// Hälfte des Zylinders, die die Achse zuerst träfe, zählt nicht.
#[test]
fn only_the_existing_part_of_the_cylinder_counts() {
    let mut d = Document::new();
    let size = DVec3::new(60.0, 60.0, 30.0);
    let origin = DVec3::new(0.0, 0.0, 30.0);
    let q = neu(&mut d, "Quader", FeatureKind::Box { size, origin });
    let w = walze(&mut d, (30.0, 30.0), 30.0);
    let both = FeatureKind::Boolean {
        target: erster(q),
        tool: erster(w),
        op: BoolOp::Union,
    };
    let q = neu(&mut d, "Beide", both);
    let target = flaeche_bei(&d, q, DVec3::new(30.0, 30.0, 0.0));
    let before = volumen(koerper(&d, q));
    for x in [30.0, 40.0, 50.0] {
        let mut d = d.clone();
        let h = oben(&mut d, q, (x, 30.0), 8.0, target.clone());
        let id = bohre(&mut d, h);
        let depth = |a: f64, _| 30.0 + (900.0 - (x - 30.0 + a).powi(2)).sqrt();
        let gone = before - volumen(koerper(&d, id));
        let expected = ueber_kreis(4.0, depth);
        assert!(
            (gone - expected).abs() < 0.2,
            "{x}: {gone} statt {expected}"
        );
        assert_eq!(zonen(&d, id, DVec3::Z).len(), 1);
    }
}

/// Von Kugel und Kegel schaut unter dem Quader (z 30 bis 60) nur ein Teil heraus; nur er zählt.
#[test]
fn only_the_existing_part_of_a_sphere_or_cone_counts() {
    let kugel = FeatureKind::Sphere {
        radius: 20.0,
        origin: DVec3::splat(30.0),
    };
    // Spitze bei z = 40 im Quader; heraus schaut der Stumpf mit Radius 10 bis 20.
    let kegel = FeatureKind::Cone {
        radius: 20.0,
        height: 20.0,
        origin: DVec3::new(30.0, 30.0, 20.0),
    };
    let bohren = |kind: &FeatureKind, on: DVec3, x: f64| {
        let mut d = Document::new();
        let size = DVec3::new(60.0, 60.0, 30.0);
        let origin = DVec3::new(0.0, 0.0, 30.0);
        let q = neu(&mut d, "Quader", FeatureKind::Box { size, origin });
        let t = neu(&mut d, "Rund", kind.clone());
        let both = FeatureKind::Boolean {
            target: erster(q),
            tool: erster(t),
            op: BoolOp::Union,
        };
        let q = neu(&mut d, "Beide", both);
        let target = flaeche_bei(&d, q, on);
        let before = volumen(koerper(&d, q));
        let h = oben(&mut d, q, (x, 30.0), 8.0, target);
        (d, h, before)
    };
    let below = DVec3::new(30.0, 30.0, 10.0);
    let (mut d, h, before) = bohren(&kugel, below, 36.0);
    let id = bohre(&mut d, h);
    let gone = before - volumen(koerper(&d, id));
    let expected = ueber_kreis(4.0, |a, b| {
        30.0 + (400.0 - (6.0 + a).powi(2) - b * b).sqrt()
    });
    assert!((gone - expected).abs() < 0.2, "{gone} statt {expected}");

    // Der Mantel des Stumpfs liegt unter der Unterseite des Quaders: Dazwischen ist Luft.
    let wall = DVec3::new(45.0, 30.0, 25.0);
    let (mut d, h, before) = bohren(&kegel, wall, 45.0);
    let id = bohre(&mut d, h);
    let gone = before - volumen(koerper(&d, id));
    assert!((gone - PI * 16.0 * 30.0).abs() < 0.2, "{gone}");
    for (x, expected) in [
        (35.0, tr!("hole-error-target-miss")),
        (42.0, tr!("hole-error-target-partial")),
    ] {
        let (mut d, h, _) = bohren(&kegel, wall, x);
        let e = fehler(&mut d, h);
        assert!(e.contains(&expected), "{x}: {e}");
    }
}

/// Neben dem Ende der Walze gibt es kein Ziel (in Fusion gemessen: „Kein Zielkörper“), über dem
/// Ende trifft nur ein Teil des Lochs.
#[test]
fn beside_the_end_of_the_cylinder_there_is_no_target() {
    for (length, y, expected) in [
        (-60.0, 30.0, tr!("hole-error-target-miss")),
        (60.0, 58.0, tr!("hole-error-target-partial")),
        (30.0, 32.0, tr!("hole-error-target-miss")),
    ] {
        let (mut d, q) = quader();
        let w = walze_lang(&mut d, (30.0, 10.0), 20.0, length, None);
        let target = mantel(&d, w);
        let h = oben(&mut d, q, (30.0, y), 8.0, target);
        let e = fehler(&mut d, h);
        assert!(e.contains(&expected), "{length} {y}: {e}");
    }
    // Berührt der Rand des Lochs das Ende nur, ist es noch ganz darüber.
    let (mut d, q) = quader();
    let w = walze_lang(&mut d, (30.0, 10.0), 20.0, 34.0, None);
    let target = mantel(&d, w);
    let h = oben(&mut d, q, (30.0, 30.0), 8.0, target);
    bohre(&mut d, h);
}

/// Verrundung r 20 an der Kante x = 60, z = 60: Von unten endet das Loch an ihr, nicht am gedachten
/// Zylinder darunter. Reicht das Loch über ihren Rand auf die Oberseite, ist das ein Fehler.
#[test]
fn a_rounded_edge_is_a_target() {
    let (mut d, q) = quader();
    let s = koerper(&d, q);
    let (edge, _) = s
        .edges
        .iter()
        .find(|(_, e)| {
            [e.start, e.end].iter().all(|v| {
                let p = s.vertices[*v].point;
                (p.x - 60.0).abs() < 1e-6 && (p.z - 60.0).abs() < 1e-6
            })
        })
        .unwrap();
    let edge = EdgeRef::from_edge(s, edge, &Tolerance::default()).unwrap();
    let round = FeatureKind::Verrunden {
        body: erster(q),
        edges: vec![edge],
        art: BlendArt::Rundung { radius: 20.0 },
        tangentenkette: true,
    };
    let r = neu(&mut d, "Rundung", round);
    let target = mantel(&d, r);
    let unten = PlaneBase::Standard(StandardPlane::XY);
    let before = volumen(koerper(&d, r));
    for x in [44.0, 50.0] {
        let mut d = d.clone();
        let at = DVec3::new(x, 30.0, 0.0);
        let mut h = bohrung(&d, r, unten.clone(), at, 8.0, target.clone());
        h.participants = Participants::Auto;
        let id = bohre(&mut d, h);
        let depth = |a: f64, _| 40.0 + (400.0 - (x - 40.0 + a).powi(2)).max(0.0).sqrt();
        let gone = before - volumen(koerper(&d, id));
        let expected = ueber_kreis(4.0, depth);
        assert!(
            (gone - expected).abs() < 0.2,
            "{x}: {gone} statt {expected}"
        );
    }
    let at = DVec3::new(42.0, 30.0, 0.0);
    let h = bohrung(&d, r, unten, at, 8.0, target);
    let e = fehler(&mut d, h);
    assert!(e.contains(&tr!("hole-error-target-partial")), "{e}");
}

/// Ein Mantel aus zwei Halbschalen: Eine Naht im Loch stört nicht, und gewählt ist die Seite, die
/// angeklickt wurde.
#[test]
fn a_cylinder_of_two_halves_is_a_target() {
    let r2 = 20.0_f64.powi(2);
    // Nähte oben und unten, auf der Achse oder daneben im Loch.
    for (x, side) in [
        (30.0, 1.0),
        (30.0, -1.0),
        (31.0, 1.0),
        (31.0, -1.0),
        (38.0, 1.0),
    ] {
        let (mut d, q) = quader();
        let w = walze_lang(&mut d, (30.0, 10.0), 20.0, 60.0, Some(90.0));
        assert_eq!(koerper(&d, w).faces.len(), 4, "keine Halbschalen");
        let target = flaeche_bei(&d, w, DVec3::new(30.0 + side * 20.0, 30.0, 10.0));
        let h = oben(&mut d, q, (x, 30.0), 8.0, target);
        let id = bohre(&mut d, h);
        let depth = |a: f64, _| 50.0 - (r2 - (x - 30.0 + a).powi(2)).sqrt();
        assert_abtrag(&d, id, ueber_kreis(4.0, depth));
        assert_eq!(zonen(&d, id, DVec3::Z).len(), 2);
    }
    // Nähte links und rechts: Die untere Schale liegt hinter der oberen.
    for (side, sign) in [(1.0, -1.0), (-1.0, 1.0)] {
        let (mut d, q) = quader();
        let w = walze_lang(&mut d, (30.0, 30.0), 20.0, 60.0, Some(0.0));
        let target = flaeche_bei(&d, w, DVec3::new(30.0, 30.0, 30.0 + side * 20.0));
        let h = oben(&mut d, q, (33.0, 30.0), 8.0, target);
        let id = bohre(&mut d, h);
        let depth = |a: f64, _| 30.0 + sign * (r2 - (3.0 + a).powi(2)).sqrt();
        assert_abtrag(&d, id, ueber_kreis(4.0, depth));
    }
}

// --- Dieselben Messwerte mit gekippter Bohrachse --------------------------------------------

/// Ziel einer Tabellenzeile im gekippten System (x, y', z').
#[derive(Clone, Copy)]
enum Ziel {
    Parallel(f64),
    /// z' = 40 − y'/2.
    Schraege,
    /// Mitte (x, z') und Radius, Achse y'.
    Walze((f64, f64), f64),
}

/// Die ganze Anordnung der Tabelle, um die x-Achse der Welt gekippt; der Quader ist größer, damit
/// jede Bohrung in ihm liegt. Bohrung Ø `diameter` bei (x, y') von z' = 60 nach unten.
fn zeile(
    angle: f64,
    ziel: Ziel,
    (x, y): (f64, f64),
    diameter: f64,
    shape: HoleShape,
) -> (Document, HoleFeature) {
    let mut d = Document::new();
    let size = DVec3::splat(140.0);
    let origin = DVec3::new(-40.0, -60.0, -40.0);
    let q = neu(&mut d, "Quader", FeatureKind::Box { size, origin });
    let target = match ziel {
        Ziel::Parallel(z) => HoleTarget::Base(gekippt(&mut d, angle, z)),
        Ziel::Schraege => {
            let a = (-0.5_f64).atan();
            HoleTarget::Base(gekippt(&mut d, angle + a.to_degrees(), 40.0 * a.cos()))
        }
        Ziel::Walze(c, r) => {
            // Ebene mit der Normalen y' durch den Ursprung.
            let PlaneBase::Plane(e) = gekippt(&mut d, angle - 90.0, 0.0) else {
                unreachable!()
            };
            let f = d.plane_frame(e).unwrap();
            let (s, k) = angle.to_radians().sin_cos();
            let p = DVec3::new(c.0, -s * c.1, k * c.1) - f.origin;
            let mut sketch = Sketch::new(f, "Skizze", Tolerance::default());
            let center = sketch.add_point(p.dot(f.x), p.dot(f.y)).unwrap();
            sketch.add_circle(center, r).unwrap();
            let up = f.z.dot(DVec3::new(0.0, k, s)).signum();
            let w = walze_aus(&mut d, sketch, SketchPlane::OnPlane(e), 60.0 * up);
            mantel(&d, w)
        }
    };
    let start = gekippt(&mut d, angle, 60.0);
    let (s, k) = angle.to_radians().sin_cos();
    let at = DVec3::new(x, k * y - s * 60.0, s * y + k * 60.0);
    let mut h = bohrung(&d, q, start, at, diameter, target);
    h.shape = shape;
    (d, h)
}

#[test]
fn every_measured_row_holds_for_a_tilted_axis() {
    let kegel = HoleShape::Countersink {
        diameter: 12.0,
        angle: 90.0,
    };
    let simple = HoleShape::Simple;
    type Zone = (&'static str, &'static str, f64, f64);
    type Zeile = (Ziel, (f64, f64), f64, HoleShape, f64, Vec<Zone>);
    let walze = |z: f64, r: f64, x: f64| {
        let far = if z > 60.0 { -1.0 } else { 1.0 };
        ueber_kreis(4.0, |a, _| {
            60.0 - z - far * (r * r - (x - 30.0 + a).powi(2)).sqrt()
        })
    };
    let wand = |lo: f64, hi: f64| ("Wand", "Zylinder", lo, hi);
    let rows: Vec<Zeile> = vec![
        (
            Ziel::Parallel(20.0),
            (30.0, 30.0),
            8.0,
            simple,
            PI * 16.0 * (40.0 + 2.4034 / 3.0),
            vec![("Spitze", "Kegel", 17.597, 20.0), wand(20.0, 60.0)],
        ),
        (
            Ziel::Schraege,
            (30.0, 30.0),
            8.0,
            simple,
            PI * 16.0 * 35.0,
            vec![("Boden", "eben", 23.0, 27.0), wand(23.0, 60.0)],
        ),
        (
            Ziel::Schraege,
            (30.0, 30.0),
            6.0,
            ZYL_12_30,
            PI * (36.0 * 30.0 + 9.0 * 5.0),
            vec![
                ("Boden", "eben", 23.5, 26.5),
                ("Senkboden", "eben", 30.0, 30.0),
                ("Senkung", "Zylinder", 30.0, 60.0),
                wand(23.5, 30.0),
            ],
        ),
        (
            Ziel::Schraege,
            (30.0, 12.0),
            6.0,
            ZYL_12_30,
            PI * 36.0 * 30.0,
            vec![
                ("Senkboden", "eben", 30.0, 30.0),
                ("Senkung", "Zylinder", 30.0, 60.0),
            ],
        ),
        (
            Ziel::Schraege,
            (30.0, 30.0),
            6.0,
            kegel,
            PI * (63.0 + 9.0 * 32.0),
            vec![
                ("Boden", "eben", 23.5, 26.5),
                ("Senkung", "Kegel", 57.0, 60.0),
                wand(23.5, 57.0),
            ],
        ),
        (
            Ziel::Walze((30.0, -10.0), 20.0),
            (30.0, 30.0),
            8.0,
            simple,
            walze(-10.0, 20.0, 30.0),
            vec![("Boden", "Zylinder", 9.596, 10.0), wand(9.596, 60.0)],
        ),
        (
            Ziel::Walze((30.0, -10.0), 20.0),
            (40.0, 30.0),
            8.0,
            simple,
            walze(-10.0, 20.0, 40.0),
            vec![("Boden", "Zylinder", 4.283, 9.079), wand(4.283, 60.0)],
        ),
        (
            Ziel::Walze((30.0, 80.0), 55.0),
            (30.0, 30.0),
            8.0,
            simple,
            walze(80.0, 55.0, 30.0),
            vec![("Boden", "Zylinder", 25.0, 25.146), wand(25.0, 60.0)],
        ),
    ];
    for angle in [20.0_f64, -33.0] {
        let (s, k) = angle.to_radians().sin_cos();
        let up = DVec3::new(0.0, -s, k);
        for (i, (ziel, at, diameter, shape, abtrag, zones)) in rows.iter().enumerate() {
            // Zeile „schräge Ebene“ auch mit flachem Boden (180°).
            for tip in [Some(118.0), None] {
                if tip.is_none() && i != 1 {
                    continue;
                }
                let (mut d, mut h) = zeile(angle, *ziel, *at, *diameter, *shape);
                h.tip_angle = tip;
                let id = bohre(&mut d, h);
                let got: Vec<_> = zonen(&d, id, up)
                    .into_iter()
                    .filter(|z| z.0 != "Deckel")
                    .collect();
                let same = got.len() == zones.len()
                    && got.iter().zip(zones).all(|(g, e)| {
                        (g.0.as_str(), g.1) == (e.0, e.1)
                            && (g.2 - e.2).abs() < 0.01
                            && (g.3 - e.3).abs() < 0.01
                    });
                assert!(same, "{angle}° Zeile {i}: {got:?}\nstatt\n{zones:?}");
                let gone = 140.0_f64.powi(3) - volumen(koerper(&d, id));
                assert!(
                    (gone - abtrag).abs() < 0.2,
                    "{angle}° {i}: {gone} statt {abtrag}"
                );
            }
        }
        // Nur teilweise über dem Zylinder.
        let walze = Ziel::Walze((30.0, -10.0), 20.0);
        let (mut d, h) = zeile(angle, walze, (48.0, 30.0), 8.0, simple);
        let e = fehler(&mut d, h);
        assert!(
            e.contains(&tr!("hole-error-target-partial")),
            "{angle}°: {e}"
        );
    }
}

// --- Namen, Grenzfälle, mehrere Punkte -------------------------------------------------------

/// Schneidet das Ziel das Ende der konischen Senkung, bleiben zwei Böden mit verschiedenen Namen.
#[test]
fn the_floor_of_the_sink_and_of_the_hole_have_different_names() {
    let (mut d, q) = quader();
    // Auf der Achse z = 57, das Ende des Senkkegels; im Loch 55,5 bis 58,5.
    let a = (-0.5_f64).atan();
    let target = HoleTarget::Base(gekippt(&mut d, a.to_degrees(), 72.0 * a.cos()));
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
            ("Boden", "eben", 55.5, 57.0),
            ("Senkboden", "eben", 57.0, 57.0),
            ("Senkung", "Kegel", 57.0, 60.0),
            ("Wand", "Zylinder", 55.5, 57.0),
        ],
    );
}

/// Ragt das Ziel nur einen Hauch unter das Ende der Senkung, bleibt die Senkung allein.
#[test]
fn a_hair_below_the_sink_leaves_only_the_sink() {
    for below in [1e-6, 1e-5, 5e-5, 1e-4, 5e-4, 2e-3, 1e-2] {
        for (shape, bottom) in [
            (ZYL_12_30, 30.0),
            (
                HoleShape::Countersink {
                    diameter: 12.0,
                    angle: 90.0,
                },
                57.0,
            ),
        ] {
            let (mut d, q) = quader();
            let target = schraege(&mut d);
            // Tiefste Stelle im Loch: 40 − y/2 − 1,5.
            let a = (-0.5_f64).atan();
            let target = if bottom > 50.0 {
                HoleTarget::Base(gekippt(&mut d, a.to_degrees(), 70.0 * a.cos()))
            } else {
                target
            };
            let height = if bottom > 50.0 { 70.0 } else { 40.0 };
            let y = 2.0 * (height - 1.5 - bottom + below);
            let mut h = oben(&mut d, q, (30.0, y), 6.0, target);
            h.shape = shape;
            let id = bohre(&mut d, h);
            let sink = if bottom > 50.0 { 63.0 } else { 1080.0 };
            assert_abtrag(&d, id, PI * sink);
        }
    }
}

/// Fast parallel zur Bohrachse gibt es kein brauchbares Ende; bis 1° geht es.
#[test]
fn a_plane_almost_along_the_axis_is_an_error_with_a_reason() {
    for (angle, ok) in [
        (85.0, true),
        (89.0, true),
        (89.5, false),
        (89.9, false),
        (89.9999, false),
    ] {
        for diameter in [1.0, 8.0, 20.0] {
            let (mut d, q) = quader();
            // Die Ebene trifft die Achse (y = 30) bei z = 30.
            let (s, c) = f64::to_radians(angle).sin_cos();
            let target = HoleTarget::Base(gekippt(&mut d, angle, 30.0 * (c - s)));
            let h = oben(&mut d, q, (30.0, 30.0), diameter, target);
            if ok {
                bohre(&mut d, h);
                continue;
            }
            let e = fehler(&mut d, h);
            let text = tr!("hole-error-target-parallel");
            assert!(e.contains(&text), "{angle} Ø {diameter}: {e}");
        }
    }
}

/// Mehrere Skizzenpunkte an der Schräge: Jede Bohrung hat ihre eigene Tiefe und ihren Boden.
#[test]
fn every_sketch_point_gets_its_own_depth() {
    let (mut d, q) = quader();
    let target = schraege(&mut d);
    let plane = waagerecht(&mut d, 60.0);
    let PlaneBase::Plane(e) = plane else {
        unreachable!()
    };
    let f = d.plane_frame(e).unwrap();
    let mut sketch = Sketch::new(f, "Skizze", Tolerance::default());
    let at = [(10.0, 10.0), (30.0, 25.0), (45.0, 48.0)];
    let ids = at.map(|(x, y)| {
        let p = DVec3::new(x, y, 60.0) - f.origin;
        sketch.add_point(p.dot(f.x), p.dot(f.y)).unwrap()
    });
    let s = neu(
        &mut d,
        "Skizze",
        FeatureKind::Sketch(SketchFeature {
            sketch,
            plane: SketchPlane::OnPlane(e),
            copies: vec![],
            formulas: Default::default(),
            text_formulas: Default::default(),
        }),
    );
    let mut h = oben(&mut d, q, (30.0, 30.0), 8.0, target);
    h.placement = HolePlacement::FromSketch(ids.iter().map(|p| (s, *p)).collect());
    let id = bohre(&mut d, h);
    let mut sum = 0.0;
    for ((_, y), p) in at.iter().zip(ids) {
        let on_axis = 40.0 - y / 2.0;
        sum += PI * 16.0 * (60.0 - on_axis);
        let body = koerper(&d, id);
        let role = format!("Bohrung {}.{} Boden", s.0, p.index());
        let floors: Vec<_> = body
            .faces
            .iter()
            .filter(|(_, f)| f.tag.as_ref().is_some_and(|t| t.role == role))
            .collect();
        assert_eq!(floors.len(), 1, "{role}");
        for h in &floors[0].1.outer.half_edges {
            let z = body.vertices[body.edges[h.edge].start].point.z;
            assert!((z - on_axis).abs() <= 2.0 + 1e-6, "{role}: {z}");
        }
    }
    assert_abtrag(&d, id, sum);
}

/// Der Scheitel einer Walze liegt genau auf der Höhe des Senkbodens, neben der Achse des Lochs:
/// Die Zielfläche berührt den Senkboden nur in einer Linie.
#[test]
fn a_round_target_may_touch_the_floor_of_the_sink() {
    for (diameter, sink, depth) in [(6.0, 12.0, 10.0), (8.0, 8.8, 1.0)] {
        for r in [10.0, 20.0, 50.0] {
            for off in [0.0, 1.0, -1.0, 2.5] {
                let (mut d, q) = quader();
                let w = walze(&mut d, (30.0 - off, 60.0 - depth - r), r);
                let target = mantel(&d, w);
                let mut h = oben(&mut d, q, (30.0, 30.0), diameter, target);
                h.shape = HoleShape::Counterbore {
                    diameter: sink,
                    depth,
                };
                let id = bohre(&mut d, h);
                let below = ueber_kreis(diameter / 2.0, |a, _| {
                    r - (r * r - (off + a).powi(2)).sqrt()
                });
                assert_abtrag(&d, id, PI * sink * sink / 4.0 * depth + below);
                let mut names: Vec<_> = zonen(&d, id, DVec3::Z).into_iter().map(|z| z.0).collect();
                names.dedup();
                assert_eq!(
                    names,
                    ["Boden", "Senkboden", "Senkung", "Wand"],
                    "{r} {off}"
                );
            }
        }
    }
}

/// Dasselbe an der konischen Senkung; hier hängt es auch an der Lage der Nähte.
#[test]
fn a_round_target_may_touch_the_end_of_a_conical_sink() {
    let r = 10.0_f64;
    for off in [0.0, 0.2, 1.4] {
        let (mut d, q) = quader();
        let w = walze(&mut d, (30.0 - off, 60.0 - 4.5 - r), r);
        let target = mantel(&d, w);
        let mut h = oben(&mut d, q, (30.0, 30.0), 11.0, target);
        h.shape = HoleShape::Countersink {
            diameter: 20.0,
            angle: 90.0,
        };
        let id = bohre(&mut d, h);
        let below = ueber_kreis(5.5, |a, _| r - (r * r - (off + a).powi(2)).sqrt());
        let sink = PI * 4.5 / 3.0 * (100.0 + 55.0 + 5.5 * 5.5);
        assert_abtrag(&d, id, sink + below);
        let mut names: Vec<_> = zonen(&d, id, DVec3::Z).into_iter().map(|z| z.0).collect();
        names.dedup();
        assert_eq!(names, ["Boden", "Senkung", "Wand"], "{off}");
    }
}
