//! Kosmetische Gewinde (TP 11): keine Linie an einer Wand, deren Radius sich geändert hat. Der
//! Quader ist 60×60×40 mit einer Ecke im Ursprung, gebohrt wird mittig von oben.

use planora_feature::thread_library::{ThreadLibrary, ThreadStandard};
use planora_feature::*;
use planora_kernel::{BoolOp, Surface};
use planora_math::{DVec3, Frame, Tolerance};
use planora_sketch::model::Sketch;

#[track_caller]
fn assert_ok(d: &Document, id: FeatureId) {
    assert_eq!(d.feature(id).unwrap().status, FeatureStatus::Ok);
}

fn quader(d: &mut Document) -> BodyRef {
    let kind = FeatureKind::Box {
        size: DVec3::new(60.0, 60.0, 40.0),
        origin: DVec3::ZERO,
    };
    BodyRef {
        feature: d.add_feature("Quader", kind).unwrap(),
        index: 0,
    }
}

/// Bohrung mit Gewinde in der Mitte der Oberseite von `q`; liefert den gebohrten Körper.
fn drill(d: &mut Document, q: BodyRef, tap: HoleTap, extent: HoleExtent) -> BodyRef {
    let solid = d.body(q).unwrap();
    let (top, _) = solid
        .faces
        .iter()
        .find(|(id, _)| {
            planora_sketch::plane_of_face(solid, *id)
                .is_some_and(|p| p.z.dot(DVec3::Z) > 0.999 && (p.origin.z - 40.0).abs() < 1e-9)
        })
        .unwrap();
    let face = FaceRef::from_face(solid, top, &Tolerance::default()).unwrap();
    let mut frame = Frame::WORLD;
    frame.origin.z = 40.0;
    let mut sketch = Sketch::new(frame, "Skizze", Tolerance::default());
    let p = sketch.add_point(30.0, 30.0).unwrap();
    let kind = FeatureKind::Sketch(SketchFeature {
        sketch,
        plane: SketchPlane::OnFace(face),
        copies: vec![],
        formulas: Default::default(),
        text_formulas: Default::default(),
    });
    let s = d.add_feature("Skizze", kind).unwrap();
    assert_ok(d, s);
    let hole = HoleFeature {
        placement: HolePlacement::FromSketch(vec![(s, p)]),
        shape: HoleShape::Simple,
        tap,
        diameter: 10.0,
        tip_angle: None,
        extent,
        flip: false,
        participants: Participants::Auto,
        kept: Vec::new(),
    };
    let id = d
        .add_feature("Bohrung", FeatureKind::Hole(Box::new(hole)))
        .unwrap();
    assert_ok(d, id);
    BodyRef {
        feature: id,
        index: 0,
    }
}

fn m10() -> HoleTap {
    HoleTap::Tapped {
        thread: ThreadSpec::from_library(
            &ThreadLibrary::default(),
            ThreadStandard::IsoMetric,
            "M10x1.5",
            "6H",
            true,
            false,
        )
        .unwrap(),
        range: None,
        modeled: false,
    }
}

/// „Fläche versetzen“ an der ersten Wand (Zylinder oder Kegel) von `r`, die `pick` annimmt.
fn offset_wall(d: &mut Document, r: BodyRef, distance: f64, pick: impl Fn(f64) -> bool) -> BodyRef {
    let picks = wall(d, r, pick);
    let kind = FeatureKind::OffsetFaces(OffsetFacesSpec { picks, distance });
    let id = d.add_feature("Versetzen", kind).unwrap();
    assert_ok(d, id);
    BodyRef {
        feature: id,
        index: 0,
    }
}

/// Die erste Wand (Zylinder oder Kegel) von `r`, die `pick` annimmt.
fn wall(d: &Document, r: BodyRef, pick: impl Fn(f64) -> bool) -> Vec<FacePick> {
    let solid = d.body(r).unwrap();
    let (wall, _) = solid
        .faces
        .iter()
        .find(|(_, f)| {
            let round = matches!(f.surface, Surface::Cylinder { .. } | Surface::Cone { .. });
            let z = |he: &planora_kernel::HalfEdge| {
                let e = &solid.edges[he.edge];
                e.curve.point(e.t0).z
            };
            round && f.outer.half_edges.iter().any(|he| pick(z(he)))
        })
        .expect("keine Wand");
    let faces = vec![FaceRef::from_face(solid, wall, &Tolerance::default()).unwrap()];
    vec![FacePick { body: r, faces }]
}

/// Eine geneigte Gewindewand ist ein Kegel: Die Linie verschwindet mit der Verjüngung.
#[test]
fn a_leaned_tapped_wall_has_no_line() {
    let mut d = Document::new();
    let q = quader(&mut d);
    let h = drill(&mut d, q, m10(), HoleExtent::Distance(25.0));
    assert_eq!(cosmetic_threads(&d).len(), 1);
    let kind = FeatureKind::Taper(TaperSpec {
        picks: wall(&d, h, |_| true),
        tangent_chain: false,
        pull: planes::PlaneBase::Standard(StandardPlane::XY),
        flip: false,
        kind: TaperType::Plane {
            absolute: false,
            sides: TaperExtent::One,
        },
        angle: 2.0,
        angle2: 0.0,
    });
    let id = d.add_feature("Verjüngung", kind).unwrap();
    assert_ok(&d, id);
    assert!(cosmetic_threads(&d).is_empty());
}

/// Nach dem Maßstab versetzt: Auch dann hängt keine Linie in der Luft, und ohne den Versatz ist sie
/// da.
#[test]
fn a_wall_resized_after_scaling_has_no_line() {
    let mut d = Document::new();
    let q = quader(&mut d);
    let h = drill(&mut d, q, m10(), HoleExtent::Distance(25.0));
    let kind = FeatureKind::ScaleBodies(BodyScale {
        bodies: vec![h],
        point: planes::PointRef::Origin,
        factors: ScaleFactors::Uniform(2.0),
    });
    let feature = d.add_feature("Maßstab", kind).unwrap();
    assert_ok(&d, feature);
    let scaled = BodyRef { feature, index: 0 };
    let moved = offset_wall(&mut d, scaled, 1.0, |_| true);
    assert!(cosmetic_threads(&d).is_empty());
    d.set_suppressed(moved.feature, true).unwrap();
    let [t] = cosmetic_threads(&d)[..] else {
        panic!("ein Gewinde")
    };
    assert_eq!(t.body, scaled);
}

#[test]
fn a_resized_tapped_wall_has_no_line() {
    for distance in [-1.0, 1.0] {
        let mut d = Document::new();
        let q = quader(&mut d);
        let h = drill(&mut d, q, m10(), HoleExtent::Distance(25.0));
        let moved = offset_wall(&mut d, h, distance, |_| true);
        assert!(cosmetic_threads(&d).is_empty(), "Versatz {distance}");
        d.set_suppressed(moved.feature, true).unwrap();
        let [t] = cosmetic_threads(&d)[..] else {
            panic!("ein Gewinde erwartet");
        };
        assert!(t.internal);
    }
}

#[test]
fn a_resized_tapered_wall_has_no_line() {
    for distance in [-1.0, 1.0] {
        let mut d = Document::new();
        let q = quader(&mut d);
        let tap = HoleTap::tapered(ThreadStandard::RcTaper, "Rc 1/4").unwrap();
        let h = drill(&mut d, q, tap, HoleExtent::Distance(25.0));
        assert_eq!(cosmetic_threads(&d).len(), 1);
        offset_wall(&mut d, h, distance, |_| true);
        assert!(cosmetic_threads(&d).is_empty(), "Versatz {distance}");
    }
}

/// Höhlt den Körper `q` 5 mm dick aus.
fn hollow(d: &mut Document, q: BodyRef) -> BodyRef {
    let shell = ShellSpec {
        targets: vec![ShellTarget {
            body: q,
            faces: vec![],
        }],
        tangent_chain: true,
        kind: ShellKind::Sharp,
        direction: ShellDirection::Inside,
        inside: 5.0,
        outside: 5.0,
    };
    let feature = d.add_feature("Schale", FeatureKind::Shell(shell)).unwrap();
    assert_ok(d, feature);
    BodyRef { feature, index: 0 }
}

#[track_caller]
fn assert_ranges(d: &Document, want: &[(f64, f64)]) {
    let got: Vec<(f64, f64)> = cosmetic_threads(d)
        .iter()
        .map(|t| (t.start, t.end))
        .collect();
    let near = |a: f64, b: f64| (a - b).abs() < 1e-6;
    let fits = got.len() == want.len()
        && got
            .iter()
            .zip(want)
            .all(|(g, w)| near(g.0, w.0) && near(g.1, w.1));
    assert!(fits, "Bereiche {got:?}, erwartet {want:?}");
}

/// In der Schale zerfällt die Wand in zwei Stücke mit je einer Linie. Nur das unveränderte behält
/// seine.
#[test]
fn only_the_unchanged_piece_of_a_split_wall_keeps_the_line() {
    let mut d = Document::new();
    let q = quader(&mut d);
    let q = hollow(&mut d, q);
    let h = drill(&mut d, q, m10(), HoleExtent::All);
    assert_ranges(&d, &[(0.0, 5.0), (35.0, 40.0)]);
    offset_wall(&mut d, h, -1.0, |z| z > 30.0);
    assert_ranges(&d, &[(35.0, 40.0)]);
}

/// Zwei Schalen übereinander: Das mittlere Wandstück ändert sich, die Linien darüber und darunter
/// laufen nicht darüber hinweg.
#[test]
fn a_changed_piece_between_two_others_interrupts_the_line() {
    let mut d = Document::new();
    let top = quader(&mut d);
    let top = hollow(&mut d, top);
    let kind = FeatureKind::Box {
        size: DVec3::new(60.0, 60.0, 40.0),
        origin: DVec3::new(0.0, 0.0, -40.0),
    };
    let bottom = BodyRef {
        feature: d.add_feature("Quader", kind).unwrap(),
        index: 0,
    };
    let bottom = hollow(&mut d, bottom);
    let kind = FeatureKind::Boolean {
        target: top,
        tool: bottom,
        op: BoolOp::Union,
    };
    let feature = d.add_feature("Verbinden", kind).unwrap();
    assert_ok(&d, feature);
    let h = drill(
        &mut d,
        BodyRef { feature, index: 0 },
        m10(),
        HoleExtent::All,
    );
    assert_ranges(&d, &[(0.0, 5.0), (35.0, 45.0), (75.0, 80.0)]);
    offset_wall(&mut d, h, -1.0, |z| z.abs() < 6.0);
    assert_ranges(&d, &[(0.0, 5.0), (75.0, 80.0)]);
}
