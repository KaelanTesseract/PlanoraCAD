//! Bohrungen anordnen und spiegeln (TP 12 E5). Zahlen aus der Nachmessung in Fusion, a1 bis a9:
//! Platte 100×40×10, Bohrung d = 6 von oben bei (20|20).

use crate::pattern_features::*;
use planora_feature::extrude_options::{BodyOp, ExtrudeOptions, Participants};
use planora_feature::hole::{HoleExtent, HoleFeature, HolePlacement, HoleTap, HoleTarget};
use planora_feature::hole_profile::HoleShape;
use planora_feature::pattern::features::Compute;
use planora_feature::planes::{AxisRef, PlaneBase, PlaneDef, PlaneFeature, StdAxis};
use planora_feature::*;
use planora_math::{DVec3, Tolerance};
use planora_sketch::model::{PointId, Sketch};

pub(crate) const ALL: [Compute; 3] = [Compute::Optimized, Compute::Identical, Compute::Adjusted];

fn add_sketch(d: &mut Document, sketch: Sketch, plane: SketchPlane) -> FeatureId {
    let kind = FeatureKind::Sketch(SketchFeature {
        sketch,
        plane,
        copies: vec![],
        formulas: Default::default(),
        text_formulas: Default::default(),
    });
    d.add_feature("Skizze", kind).unwrap()
}

/// Umriss in xz, über y = 0 bis 40 gezogen.
pub(crate) fn block(d: &mut Document, outline: &[(f64, f64)]) -> FeatureId {
    let frame = StandardPlane::XZ.frame();
    let mut sk = Sketch::new(frame, "Umriss", Tolerance::default());
    let put = |(x, z): &(f64, f64)| sk.add_point(*x, *z).unwrap();
    let ids: Vec<PointId> = outline.iter().map(put).collect();
    for (i, p) in ids.iter().enumerate() {
        sk.add_line(*p, ids[(i + 1) % ids.len()]).unwrap();
    }
    let refs = sk.profiles().refs;
    let sketch = add_sketch(d, sk, SketchPlane::Standard(StandardPlane::XZ));
    let options = ExtrudeOptions {
        op: BodyOp::NewBody,
        ..Default::default()
    };
    let kind = FeatureKind::Extrude {
        sketch,
        profiles: ProfileSel::Refs(refs),
        height: -40.0,
        taper: 0.0,
        options: Some(Box::new(options)),
    };
    let id = add(d, kind);
    ok(d, id);
    id
}

/// Links 10 hoch, rechts nach unten doppelt so dick.
pub(crate) const THICK: [(f64, f64); 6] = [
    (0.0, 0.0),
    (50.0, 0.0),
    (50.0, -10.0),
    (100.0, -10.0),
    (100.0, 10.0),
    (0.0, 10.0),
];

pub(crate) fn plane(d: &mut Document, def: PlaneDef) -> FeatureId {
    add(d, FeatureKind::Plane(PlaneFeature::new(def)))
}

/// Bohrung an den Punkten `at` einer Ebene in der Höhe `z`, nach unten.
pub(crate) fn drill(
    d: &mut Document,
    at: &[(f64, f64)],
    z: f64,
    change: impl FnOnce(&mut HoleFeature),
) -> FeatureId {
    let def = PlaneDef::Offset {
        base: PlaneBase::Standard(StandardPlane::XY),
        distance: z,
        to: None,
    };
    let on = plane(d, def);
    let mut frame = StandardPlane::XY.frame();
    frame.origin.z = z;
    let mut sk = Sketch::new(frame, "Punkte", Tolerance::default());
    let put = |(x, y): &(f64, f64)| sk.add_point(*x, *y).unwrap();
    let points: Vec<PointId> = at.iter().map(put).collect();
    let s = add_sketch(d, sk, SketchPlane::OnPlane(on));
    let mut h = HoleFeature {
        placement: HolePlacement::FromSketch(points.into_iter().map(|p| (s, p)).collect()),
        shape: HoleShape::Simple,
        tap: HoleTap::None,
        diameter: 6.0,
        tip_angle: Some(118.0),
        extent: HoleExtent::All,
        flip: false,
        participants: Participants::Auto,
        kept: Vec::new(),
    };
    change(&mut h);
    let id = add(d, FeatureKind::Hole(Box::new(h)));
    ok(d, id);
    id
}

const HERE: [(f64, f64); 1] = [(20.0, 20.0)];

fn deep(depth: f64) -> impl FnOnce(&mut HoleFeature) {
    move |h| h.extent = HoleExtent::Distance(depth)
}

/// Rechnet `build` in jeder Berechnungsart und vergleicht mit `want`.
#[track_caller]
fn in_all(
    build: impl Fn(&mut Document) -> FeatureId,
    count: f64,
    step: f64,
    want: [&[(f64, usize)]; 3],
) {
    for (mode, want) in ALL.into_iter().zip(want) {
        let mut d = Document::new();
        let h = build(&mut d);
        let p = add(&mut d, pattern(&[h], count, step, mode));
        ok(&d, p);
        expect(&d, want);
    }
}

#[test]
fn a_blind_hole_is_repeated() {
    let build = |d: &mut Document| {
        plate(d);
        drill(d, &HERE, 10.0, deep(5.0))
    };
    in_all(build, 3.0, 30.0, [&[(39524.92, 12)]; 3]);
    // Halb über der Kante.
    in_all(build, 2.0, 80.0, [&[(39762.46, 10)]; 3]);
}

#[test]
fn a_hole_beside_the_plate_is_an_error() {
    for mode in ALL {
        let mut d = Document::new();
        plate(&mut d);
        let h = drill(&mut d, &HERE, 10.0, deep(5.0));
        let p = add(&mut d, pattern(&[h], 2.0, 120.0, mode));
        if mode == Compute::Optimized {
            assert!(matches!(
                d.feature(p).unwrap().status,
                FeatureStatus::Error(_)
            ));
        } else {
            error(&d, p, "pattern-error-no-instance-hits");
        }
        expect(&d, &[(39841.64, 8)]);
    }
}

/// a2: Die Kopie beginnt im höheren Teil; gebohrt wird erst ab der Ebene.
#[test]
fn through_all_starts_at_the_plane() {
    let high = [
        (0.0, 0.0),
        (100.0, 0.0),
        (100.0, 20.0),
        (50.0, 20.0),
        (50.0, 10.0),
        (0.0, 10.0),
    ];
    for mode in [Compute::Identical, Compute::Adjusted] {
        let mut d = Document::new();
        block(&mut d, &high);
        let h = drill(&mut d, &HERE, 10.0, |_| {});
        let p = add(&mut d, pattern(&[h], 2.0, 60.0, mode));
        ok(&d, p);
        expect(&d, &[(59434.51, 11)]);
    }
}

/// a3: „Angepasst“ geht auch durch den dickeren Teil.
#[test]
fn through_all_is_measured_again_when_adjusted() {
    in_all(
        |d| {
            block(d, &THICK);
            drill(d, &HERE, 10.0, |_| {})
        },
        2.0,
        60.0,
        [&[(59151.77, 10)], &[(59434.51, 11)], &[(59151.77, 10)]],
    );
}

/// a6: Tiefe bis zu einer um 5° geneigten Ebene.
#[test]
fn a_target_plane_gives_each_copy_its_own_depth() {
    for (mode, want) in [
        (Compute::Identical, 98770.08),
        (Compute::Adjusted, 98695.87),
    ] {
        let mut d = Document::new();
        let outline = [(0.0, 0.0), (100.0, -10.0), (100.0, 20.0), (0.0, 20.0)];
        block(&mut d, &outline);
        let target = plane(
            &mut d,
            PlaneDef::Angle {
                axis: AxisRef::Standard(StdAxis::Y),
                angle: 5.0,
            },
        );
        let h = drill(&mut d, &HERE, 20.0, |h| {
            h.extent = HoleExtent::To {
                target: HoleTarget::Base(PlaneBase::Plane(target)),
            }
        });
        let p = add(&mut d, pattern(&[h], 2.0, 30.0, mode));
        ok(&d, p);
        expect(&d, &[(want, 10)]);
    }
}

/// a7: Die Kopie schneidet nur Körper, die auch das Original schneidet.
#[test]
fn a_body_the_original_misses_stays_whole() {
    for mode in ALL {
        let mut d = Document::new();
        plate(&mut d);
        let size = DVec3::new(60.0, 40.0, 10.0);
        let origin = DVec3::new(40.0, 0.0, 10.0);
        add(&mut d, FeatureKind::Box { size, origin });
        let h = drill(&mut d, &HERE, 10.0, deep(5.0));
        let p = add(&mut d, pattern(&[h], 2.0, 40.0, mode));
        ok(&d, p);
        let mut got = bodies(&d);
        got.sort_by(|a, b| b.0.total_cmp(&a.0));
        assert!((got[0].0 - 39683.28).abs() < 1.0, "{got:?}");
        assert!((got[1].0 - 24000.0).abs() < 0.1, "{got:?}");
    }
}

#[test]
fn a_counterbore_and_two_points_are_repeated() {
    let bore = |d: &mut Document| {
        let size = DVec3::new(100.0, 40.0, 20.0);
        let origin = DVec3::ZERO;
        add(d, FeatureKind::Box { size, origin });
        drill(d, &HERE, 20.0, |h| {
            h.extent = HoleExtent::Distance(12.0);
            h.shape = HoleShape::Counterbore {
                diameter: 11.0,
                depth: 6.0,
            };
        })
    };
    in_all(bore, 2.0, 40.0, [&[(78486.33, 14)]; 3]);
    let two = |d: &mut Document| {
        plate(d);
        drill(d, &[(10.0, 10.0), (10.0, 30.0)], 10.0, deep(5.0))
    };
    in_all(two, 3.0, 20.0, [&[(39049.84, 18)]; 3]);
}
