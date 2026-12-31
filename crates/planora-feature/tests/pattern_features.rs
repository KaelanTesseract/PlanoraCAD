//! Arbeitsschritte anordnen und spiegeln (TP 12 E3). Zahlen aus der Nachmessung in Fusion:
//! Platte 100×40×10, Zapfen r=4 h=5 bei (20|20), Loch r=2, Rundung r=1.

use planora_feature::extrude_options::{
    BodyOp, ExtendMode, Extent, ExtentTarget, ExtrudeOptions, ExtrudeStart, Participants,
};
use planora_feature::pattern::features::{Compute, FeatureSet};
use planora_feature::pattern::layout::{Spread, Way};
use planora_feature::pattern::mirror::MirrorStep;
use planora_feature::pattern::step::*;
use planora_feature::planes::{AxisRef, PlaneBase, PlaneDef, PlaneFeature, StdAxis};
use planora_feature::*;
use planora_i18n::tr;
use planora_kernel::{Solid, validate};
use planora_math::{DVec3, Frame, Tolerance};
use planora_mesh::{TessellationOptions, mass_properties, tessellate};
use planora_sketch::model::Sketch;

const MODES: [Compute; 2] = [Compute::Identical, Compute::Adjusted];

pub(crate) fn plate(d: &mut Document) -> FeatureId {
    let size = DVec3::new(100.0, 40.0, 10.0);
    let origin = DVec3::ZERO;
    d.add_feature("Platte", FeatureKind::Box { size, origin })
        .unwrap()
}

/// Kreis als Extrusion von `z` über die Höhe `h`.
pub(crate) fn pin(
    d: &mut Document,
    at: (f64, f64),
    r: f64,
    z: f64,
    h: f64,
    op: BodyOp,
) -> FeatureId {
    let mut sk = Sketch::new(Frame::WORLD, "Skizze", Tolerance::default());
    let c = sk.add_point(at.0, at.1).unwrap();
    sk.add_circle(c, r).unwrap();
    let refs = sk.profiles().refs;
    let sketch = d
        .add_feature(
            "Skizze",
            FeatureKind::Sketch(SketchFeature {
                sketch: sk,
                plane: SketchPlane::Standard(StandardPlane::XY),
                copies: vec![],
                formulas: Default::default(),
                text_formulas: Default::default(),
            }),
        )
        .unwrap();
    let options = ExtrudeOptions {
        op,
        start: ExtrudeStart::Offset(z),
        merge_faces: true,
        merge_whole: false,
        participants: Participants::Auto,
        ..Default::default()
    };
    let kind = FeatureKind::Extrude {
        sketch,
        profiles: ProfileSel::Refs(refs),
        height: h,
        taper: 0.0,
        options: Some(Box::new(options)),
    };
    let id = d.add_feature("Kreis", kind).unwrap();
    ok(d, id);
    id
}

pub(crate) fn boss(d: &mut Document) -> FeatureId {
    pin(d, (20.0, 20.0), 4.0, 10.0, 5.0, BodyOp::Join)
}

pub(crate) fn hole(d: &mut Document, x: f64) -> FeatureId {
    pin(d, (x, 20.0), 2.0, 0.0, 15.0, BodyOp::Cut)
}

pub(crate) fn ok(d: &Document, id: FeatureId) {
    let f = d.feature(id).unwrap();
    assert_eq!(f.status, FeatureStatus::Ok, "{}", f.name);
}

pub(crate) fn set(steps: &[FeatureId], compute: Compute) -> PlacedObjects {
    PlacedObjects::Features(FeatureSet {
        steps: steps.to_vec(),
        compute,
    })
}

pub(crate) fn along_x(count: f64, value: f64) -> PatternLayout {
    let row = |axis, count, value| Row {
        axis,
        count,
        spread: Spread::Spacing,
        value,
        way: Way::One,
    };
    PatternLayout::Rect {
        first: row(Some(AxisRef::Standard(StdAxis::X)), count, value),
        second: row(None, 1.0, 0.0),
    }
}

pub(crate) fn pattern(
    steps: &[FeatureId],
    count: f64,
    value: f64,
    compute: Compute,
) -> FeatureKind {
    FeatureKind::Pattern(Box::new(PatternStep {
        objects: set(steps, compute),
        layout: along_x(count, value),
        suppressed: vec![],
        names: Default::default(),
    }))
}

pub(crate) fn add(d: &mut Document, kind: FeatureKind) -> FeatureId {
    d.add_feature("Anordnung", kind).unwrap()
}

pub(crate) fn exact(s: &Solid) -> f64 {
    let options = TessellationOptions {
        chord_tolerance: 1e-3,
    };
    mass_properties(&tessellate(s, &options).unwrap()).volume
}

/// Volumen und Flächenzahl aller Körper am Ende.
pub(crate) fn bodies(d: &Document) -> Vec<(f64, usize)> {
    let all = d.visible_bodies();
    for b in &all {
        validate(b.solid).unwrap();
    }
    all.iter()
        .map(|b| (exact(b.solid), b.solid.faces.len()))
        .collect()
}

#[track_caller]
pub(crate) fn expect(d: &Document, want: &[(f64, usize)]) {
    let got = bodies(d);
    let near = |(g, w): (&(f64, usize), &(f64, usize))| (g.0 - w.0).abs() < 1.0 && g.1 == w.1;
    assert!(
        got.len() == want.len() && got.iter().zip(want).all(near),
        "{got:?} statt {want:?}"
    );
}

#[track_caller]
pub(crate) fn error(d: &Document, id: FeatureId, key: &str) {
    let FeatureStatus::Error(e) = &d.feature(id).unwrap().status else {
        panic!("{:?}", d.feature(id).unwrap().status)
    };
    let want = planora_i18n::t(key);
    assert!(e.to_string().contains(&want), "{e} statt {want}");
}

#[track_caller]
fn says(d: &Document, id: FeatureId, want: &str) {
    let status = &d.feature(id).unwrap().status;
    let FeatureStatus::Error(e) = status else {
        panic!("{status:?}")
    };
    assert!(e.to_string().contains(want), "{e} statt {want}");
}

#[test]
fn holes_are_cut_where_they_hit_the_plate() {
    for mode in MODES {
        // x = 10, 40, 70 ganz; 100 halb (teilt die Seite); 130 daneben.
        let mut d = Document::new();
        plate(&mut d);
        let h = hole(&mut d, 10.0);
        let p = add(&mut d, pattern(&[h], 5.0, 30.0, mode));
        ok(&d, p);
        let one = 125.664;
        expect(&d, &[(40000.0 - 3.5 * one, 11)]);
    }
}

#[test]
fn a_pattern_that_hits_nothing_is_an_error() {
    for mode in MODES {
        let mut d = Document::new();
        plate(&mut d);
        let h = hole(&mut d, 10.0);
        let p = add(&mut d, pattern(&[h], 2.0, 200.0, mode));
        error(&d, p, "pattern-error-no-instance-hits");
    }
}

#[test]
fn bosses_join_or_become_their_own_body() {
    for mode in MODES {
        // 20 (Original), 100 halb überstehend, 180 frei.
        let mut d = Document::new();
        plate(&mut d);
        let b = boss(&mut d);
        let p = add(&mut d, pattern(&[b], 3.0, 80.0, mode));
        ok(&d, p);
        let got = bodies(&d);
        assert_eq!(got.len(), 2, "{got:?}");
        assert!((got[0].0 - 40502.65).abs() < 1.0, "{got:?}");
        assert!((got[1].0 - 251.33).abs() < 0.5 && got[1].1 == 3, "{got:?}");
    }
}

#[test]
fn overlapping_bosses_merge() {
    for mode in MODES {
        let mut d = Document::new();
        plate(&mut d);
        let b = boss(&mut d);
        add(&mut d, pattern(&[b], 3.0, 5.0, mode));
        expect(&d, &[(40623.49, 11)]);
    }
}

#[test]
fn a_body_the_original_does_not_touch_stays_whole() {
    for mode in MODES {
        let mut d = Document::new();
        plate(&mut d);
        let kind = FeatureKind::Box {
            size: DVec3::new(80.0, 40.0, 10.0),
            origin: DVec3::new(120.0, 0.0, 0.0),
        };
        d.add_feature("Nachbar", kind).unwrap();
        let b = boss(&mut d);
        add(&mut d, pattern(&[b], 2.0, 120.0, mode));
        let mut got = bodies(&d);
        got.sort_by(|a, b| b.0.total_cmp(&a.0));
        assert_eq!(got.len(), 3, "{got:?}");
        assert!(
            (got[1].0 - 32000.0).abs() < 1e-3 && got[1].1 == 6,
            "{got:?}"
        );
        assert!((got[2].0 - 251.33).abs() < 0.5, "{got:?}");
    }
}

/// Q1: erst alle Kopien des Zapfens, dann alle des Lochs, auch bei verkehrter Auswahl.
#[test]
fn steps_play_one_after_the_other_in_timeline_order() {
    for mode in MODES {
        for turned in [false, true] {
            let mut d = Document::new();
            plate(&mut d);
            let mut steps = [boss(&mut d), hole(&mut d, 20.0)];
            if turned {
                steps.reverse();
            }
            let p = add(&mut d, pattern(&steps, 3.0, 5.0, mode));
            ok(&d, p);
            let got = bodies(&d);
            assert_eq!(got.len(), 1);
            assert!((got[0].0 - 40068.46).abs() < 1.0, "{got:?}");
        }
    }
}

#[test]
fn a_new_body_is_copied_next_to_a_joined_boss() {
    for mode in MODES {
        let mut d = Document::new();
        plate(&mut d);
        let b = boss(&mut d);
        let n = pin(&mut d, (20.0, 20.0), 2.0, 20.0, 30.0, BodyOp::NewBody);
        let p = add(&mut d, pattern(&[b, n], 2.0, 20.0, mode));
        ok(&d, p);
        let mut got = bodies(&d);
        got.sort_by(|a, b| b.0.total_cmp(&a.0));
        assert_eq!(got.len(), 3, "{got:?}");
        assert!(
            (got[0].0 - 40502.65).abs() < 1.0 && got[0].1 == 10,
            "{got:?}"
        );
        assert!(
            got[1..]
                .iter()
                .all(|g| (g.0 - 376.99).abs() < 0.5 && g.1 == 3)
        );
    }
}

/// Q9: Das Loch schneidet auch die frei gebliebene Kopie des Zapfens.
#[test]
fn a_hole_goes_through_a_loose_copy_of_its_boss() {
    for mode in MODES {
        let mut d = Document::new();
        plate(&mut d);
        let steps = [boss(&mut d), hole(&mut d, 20.0)];
        add(&mut d, pattern(&steps, 2.0, 120.0, mode));
        expect(&d, &[(40062.83, 9), (188.50, 4)]);
    }
}

#[test]
fn mirroring_repeats_the_step_on_the_other_side() {
    for mode in MODES {
        let mut d = Document::new();
        plate(&mut d);
        let b = boss(&mut d);
        let mid = d
            .add_feature(
                "Mitte",
                FeatureKind::Plane(PlaneFeature {
                    def: PlaneDef::Offset {
                        base: PlaneBase::Standard(StandardPlane::YZ),
                        distance: 50.0,
                        to: None,
                    },
                    offset: 0.0,
                    size: Default::default(),
                }),
            )
            .unwrap();
        let kind = FeatureKind::Mirror(Box::new(MirrorStep {
            objects: set(&[b], mode),
            plane: PlaneBase::Plane(mid),
            join: false,
            names: Default::default(),
        }));
        let m = add(&mut d, kind);
        ok(&d, m);
        expect(&d, &[(40502.65, 10)]);
    }
}

#[test]
fn what_cannot_be_repeated_is_refused_with_a_reason() {
    let mut d = Document::new();
    let base = plate(&mut d);
    let b = boss(&mut d);
    let common = pin(&mut d, (20.0, 20.0), 9.0, 0.0, 15.0, BodyOp::Intersect);
    let step = |d: &mut Document, s: &[FeatureId]| add(d, pattern(s, 2.0, 5.0, Compute::Adjusted));
    let p = step(&mut d, &[]);
    error(&d, p, "pattern-error-no-steps");
    let p = step(&mut d, &[b, b]);
    error(&d, p, "pattern-error-double-step");
    let p = step(&mut d, &[common]);
    error(&d, p, "pattern-error-intersect");
    let gone = FeatureKind::RemoveBody {
        body: BodyRef {
            feature: base,
            index: 0,
        },
    };
    assert!(planora_feature::pattern::features::unsupported_reason(&gone).is_some());
}

/// Neue Körper heißen nach dem Körper, von dem sie stammen.
#[test]
fn new_bodies_take_the_name_of_their_source() {
    let mut d = Document::new();
    plate(&mut d);
    let b = boss(&mut d);
    let n = pin(&mut d, (20.0, 20.0), 2.0, 20.0, 30.0, BodyOp::NewBody);
    let p = add(&mut d, pattern(&[b, n], 3.0, 60.0, Compute::Adjusted));
    let name = |feature, index| d.body_display_name(BodyRef { feature, index }).unwrap();
    assert_eq!(name(p, 0), name(b, 0));
    assert_eq!(name(p, 1), format!("{} (1)", name(b, 0)));
    assert_eq!(name(p, 2), format!("{} (1)", name(n, 0)));
    assert_eq!(name(p, 3), format!("{} (2)", name(n, 0)));
}

/// Der angeordnete Schritt darf nicht hinter die Anordnung, ein fremder schon.
#[test]
fn the_timeline_keeps_sources_before_the_pattern() {
    let mut d = Document::new();
    plate(&mut d);
    let h = hole(&mut d, 10.0);
    let p = add(&mut d, pattern(&[h], 3.0, 30.0, Compute::Adjusted));
    let other = pin(&mut d, (50.0, 200.0), 2.0, 0.0, 5.0, BodyOp::NewBody);
    let out = DropGroup::Outside;
    assert!(d.move_steps(&[h], DropTarget::End, out).is_err());
    let sketch = d.features()[d.index_of(other).unwrap() - 1].id;
    d.move_steps(&[sketch, other], DropTarget::Before(p), out)
        .unwrap();
    ok(&d, p);
}

/// Der Schritt ruht mit seiner Quelle; danach steht alles wieder da.
#[test]
fn a_suppressed_source_rests_the_pattern() {
    let mut d = Document::new();
    plate(&mut d);
    let h = hole(&mut d, 10.0);
    let p = add(&mut d, pattern(&[h], 3.0, 30.0, Compute::Adjusted));
    let before = bodies(&d);
    d.set_suppressed(h, true).unwrap();
    assert!(matches!(
        d.feature(p).unwrap().status,
        FeatureStatus::Skipped(_)
    ));
    expect(&d, &[(40000.0, 6)]);
    d.set_suppressed(h, false).unwrap();
    assert_eq!(bodies(&d), before);
}

// --- Runden, Fasen, Schale ---

/// Kante zwischen dem Deckel des Kreises `step` und seiner Wand, `z` ist ihre Höhe.
pub(crate) fn rim(d: &Document, step: FeatureId, z: f64) -> (BodyRef, EdgeRef) {
    let tol = Tolerance::default();
    let all = d.visible_bodies();
    for b in &all {
        for (e, _) in b.solid.edges.iter() {
            let Ok(r) = EdgeRef::from_edge(b.solid, e, &tol) else {
                continue;
            };
            let own = r.a.origin == step.0 || r.b.origin == step.0;
            if own && (r.hint.z - z).abs() < 1e-6 {
                return (b.body, r);
            }
        }
    }
    panic!("keine Kante auf z = {z}")
}

pub(crate) fn blend(d: &mut Document, step: FeatureId, z: f64, art: BlendArt) -> FeatureId {
    let (body, edge) = rim(d, step, z);
    let kind = FeatureKind::Verrunden {
        body,
        edges: vec![edge],
        art,
        tangentenkette: true,
    };
    let id = d.add_feature("Rundung", kind).unwrap();
    ok(d, id);
    id
}

pub(crate) fn round(radius: f64) -> BlendArt {
    BlendArt::Rundung { radius }
}

/// Q2a und Q2: Rundung oben am Zapfen und unten an der Platte, beide Kopien treffen.
#[test]
fn fillets_follow_their_boss() {
    for mode in MODES {
        // Der zweite Zapfen steht ganz auf der Platte oder halb über ihrer Kante (Q4b). Die
        // Fußrundung halb über der Kante (Q2) kann der Kern auch an einem einzelnen Zapfen nicht.
        for (z, step, volume, faces) in [
            (15.0, 60.0, 40492.47, 12),
            (10.0, 60.0, 40514.04, 12),
            (15.0, 80.0, 40492.47, 13),
        ] {
            let mut d = Document::new();
            plate(&mut d);
            let b = boss(&mut d);
            let f = blend(&mut d, b, z, round(1.0));
            let p = add(&mut d, pattern(&[f, b], 2.0, step, mode));
            ok(&d, p);
            expect(&d, &[(volume, faces)]);
        }
    }
}

/// Die Rundung erfasst neben der eigenen eine fremde Kante: Kopien runden nur die eigene.
#[test]
fn foreign_edges_of_a_fillet_are_left_out() {
    for mode in MODES {
        let build = |both: bool| {
            let mut d = Document::new();
            plate(&mut d);
            let far = pin(&mut d, (90.0, 35.0), 3.0, 10.0, 5.0, BodyOp::Join);
            let b = boss(&mut d);
            let (body, own) = rim(&d, b, 15.0);
            let mut edges = vec![own];
            if both {
                edges.push(rim(&d, far, 15.0).1);
            }
            let kind = FeatureKind::Verrunden {
                body,
                edges,
                art: round(1.0),
                tangentenkette: false,
            };
            let f = d.add_feature("Rundung", kind).unwrap();
            ok(&d, f);
            let before = bodies(&d)[0];
            let p = add(&mut d, pattern(&[b, f], 2.0, 40.0, mode));
            ok(&d, p);
            let after = bodies(&d);
            assert_eq!(after.len(), 1);
            (after[0].0 - before.0, after[0].1 - before.1)
        };
        let (alone, both) = (build(false), build(true));
        assert!((alone.0 - both.0).abs() < 1e-6 && alone.1 == both.1);
    }
}

/// Q3 und Q4: An der freien Kopie rundet nur „Angepasst“, auch wo die Platte fehlt.
#[test]
fn a_loose_copy_is_rounded_only_when_adjusted() {
    for z in [15.0, 10.0] {
        let build = |mode| {
            let mut d = Document::new();
            plate(&mut d);
            let b = boss(&mut d);
            let f = blend(&mut d, b, z, round(1.0));
            let p = add(&mut d, pattern(&[b, f], 2.0, 120.0, mode));
            (d, p)
        };
        let (d, p) = build(Compute::Identical);
        let FeatureStatus::Error(e) = &d.feature(p).unwrap().status else {
            panic!("{z}: {:?}", d.feature(p).unwrap().status)
        };
        assert!(e.to_string().contains("Rundung"), "{e}");
        let (d, p) = build(Compute::Adjusted);
        ok(&d, p);
        let got = bodies(&d);
        assert_eq!(got.len(), 2, "{got:?}");
        assert!(
            (got[0].0 - 246.24).abs() < 0.5 || (got[1].0 - 246.24).abs() < 0.5,
            "{z}: {got:?}"
        );
    }
}

#[test]
fn a_fillet_alone_is_refused() {
    for mode in MODES {
        let mut d = Document::new();
        plate(&mut d);
        let b = boss(&mut d);
        let f = blend(&mut d, b, 15.0, round(1.0));
        let p = add(&mut d, pattern(&[f], 2.0, 60.0, mode));
        let FeatureStatus::Error(e) = &d.feature(p).unwrap().status else {
            panic!("ohne Zapfen darf es keine Rundung geben")
        };
        assert!(e.to_string().contains("nur zusammen"), "{e}");
    }
}

#[test]
fn chamfers_and_mirrors_work_like_fillets() {
    for mode in MODES {
        let mut d = Document::new();
        plate(&mut d);
        let b = boss(&mut d);
        let f = blend(&mut d, b, 15.0, BlendArt::FaseGleich { abstand: 1.0 });
        let one = bodies(&d)[0];
        let kind = FeatureKind::Mirror(Box::new(MirrorStep {
            objects: set(&[b, f], mode),
            plane: PlaneBase::Standard(StandardPlane::XZ),
            join: false,
            names: Default::default(),
        }));
        // Gespiegelt an y = 0 liegt der zweite Zapfen neben der Platte.
        let m = add(&mut d, kind);
        if mode == Compute::Adjusted {
            ok(&d, m);
            let got = bodies(&d);
            assert_eq!(got.len(), 2, "{got:?}");
            let sum: f64 = got.iter().map(|g| g.0).sum();
            assert!(
                (sum - 40000.0 - 2.0 * (one.0 - 40000.0)).abs() < 1.0,
                "{got:?}"
            );
        } else {
            assert!(matches!(
                d.feature(m).unwrap().status,
                FeatureStatus::Error(_)
            ));
        }
    }
}

/// Eine Rundung über mehrere Schritte, dann die Anordnung einer Anordnung.
#[test]
fn a_pattern_of_a_pattern_repeats_everything() {
    for mode in MODES {
        let mut d = Document::new();
        plate(&mut d);
        let h = hole(&mut d, 10.0);
        let first = add(&mut d, pattern(&[h], 2.0, 10.0, mode));
        ok(&d, first);
        let second = add(&mut d, pattern(&[h, first], 2.0, 50.0, mode));
        ok(&d, second);
        expect(&d, &[(40000.0 - 4.0 * 125.664, 10)]);
    }
}

pub(crate) fn block(d: &mut Document, x: f64, size: DVec3) -> FeatureId {
    let origin = DVec3::new(x, 0.0, 0.0);
    d.add_feature("Block", FeatureKind::Box { size, origin })
        .unwrap()
}

/// Ein Steg nimmt beim Verbinden zwei Körper auf; seine Kopie muss beide Kopien verbinden.
#[test]
fn a_bridge_joins_the_copies_of_both_bodies() {
    for mode in MODES {
        let mut d = Document::new();
        let cube = DVec3::splat(10.0);
        let (a, b) = (block(&mut d, 0.0, cube), block(&mut d, 20.0, cube));
        let bridge = pin(&mut d, (15.0, 5.0), 6.0, 0.0, 5.0, BodyOp::Join);
        let one = bodies(&d);
        assert_eq!(one.len(), 1);
        let p = add(&mut d, pattern(&[a, b, bridge], 2.0, 50.0, mode));
        ok(&d, p);
        // Am Original bleiben am Boden zwei Nähte, die Kopie hat keine.
        expect(&d, &[one[0], (one[0].0, one[0].1 - 2)]);
    }
}

/// Neue Schritte lassen auch am Original keine Naht; gespeicherte behalten ihre Flächen (M-E4).
#[test]
fn a_new_bridge_between_two_bodies_has_no_seams() {
    let build = |whole: bool| {
        let mut d = Document::new();
        let cube = DVec3::splat(10.0);
        block(&mut d, 0.0, cube);
        block(&mut d, 20.0, cube);
        let bridge = pin(&mut d, (15.0, 5.0), 6.0, 0.0, 5.0, BodyOp::Join);
        d.update(bridge, |k| {
            if let FeatureKind::Extrude { options, .. } = k {
                options.as_mut().unwrap().merge_whole = whole;
            }
        })
        .unwrap();
        ok(&d, bridge);
        bodies(&d)
    };
    let (old, new) = (build(false), build(true));
    assert_eq!((old.len(), new.len()), (1, 1));
    assert_eq!(new[0].1, old[0].1 - 2);
    assert!((new[0].0 - old[0].0).abs() < 1e-6);
}

/// Der gebohrte Körper geht danach in einem anderen auf und trägt dessen Kennung.
#[test]
fn a_hole_follows_its_body_into_a_union() {
    for mode in MODES {
        let mut d = Document::new();
        block(&mut d, 0.0, DVec3::new(40.0, 40.0, 10.0));
        block(&mut d, 60.0, DVec3::new(100.0, 40.0, 10.0));
        let h = hole(&mut d, 80.0);
        pin(&mut d, (50.0, 20.0), 15.0, 0.0, 10.0, BodyOp::Join);
        let before = bodies(&d);
        assert_eq!(before.len(), 1);
        let p = add(&mut d, pattern(&[h], 2.0, 20.0, mode));
        ok(&d, p);
        expect(&d, &[(before[0].0 - 125.66, before[0].1 + 1)]);
    }
}

/// Ein Schnitt teilt die Platte; die Kopie trifft nur das kleinere Stück.
#[test]
fn copies_reach_pieces_cut_off_by_the_source_or_later() {
    for mode in MODES {
        let mut d = Document::new();
        plate(&mut d);
        let h = hole(&mut d, 10.0);
        let slit = pin(&mut d, (60.0, 20.0), 21.0, 0.0, 15.0, BodyOp::Cut);
        let before = bodies(&d);
        assert_eq!(before.len(), 2);
        let p = add(&mut d, pattern(&[h], 2.0, 80.0, mode));
        ok(&d, p);
        let (big, small) = (before[0], before[1]);
        expect(&d, &[big, (small.0 - 125.66, small.1 + 1)]);
        d.delete(p).unwrap();
        let p = add(&mut d, pattern(&[slit], 2.0, 35.0, mode));
        ok(&d, p);
        let after = bodies(&d);
        assert_eq!((after.len(), after[0]), (3, big), "{after:?}");
        assert!(after[1].0 + after[2].0 < small.0 / 2.0, "{after:?}");
    }
}

/// Loch in der Kopie einer Anordnung: Beide zusammen noch einmal anordnen.
#[test]
fn a_hole_in_a_copy_is_repeated_with_the_pattern_of_its_body() {
    for mode in MODES {
        let mut d = Document::new();
        let q = block(&mut d, 0.0, DVec3::splat(10.0));
        let first = add(&mut d, pattern(&[q], 2.0, 20.0, mode));
        let h = pin(&mut d, (25.0, 5.0), 2.0, 0.0, 15.0, BodyOp::Cut);
        let p = add(&mut d, pattern(&[first, h], 2.0, 50.0, mode));
        ok(&d, p);
        let mut got = bodies(&d);
        got.sort_by(|a, b| b.0.total_cmp(&a.0));
        let near = |g: (f64, usize), v: f64, n| (g.0 - v).abs() < 1.0 && g.1 == n;
        assert_eq!(got.len(), 3, "{got:?}");
        assert!(near(got[0], 1000.0, 6), "{got:?}");
        assert!(
            near(got[1], 874.34, 7) && near(got[2], 874.34, 7),
            "{got:?}"
        );
    }
}

/// Die Fläche von `body`, deren Prüfpunkt passt.
pub(crate) fn face_at(d: &Document, body: BodyRef, fits: impl Fn(DVec3) -> bool) -> FaceRef {
    let s = d.body(body).unwrap();
    let tol = Tolerance::default();
    s.faces
        .iter()
        .map(|(f, _)| FaceRef::from_face(s, f, &tol).unwrap())
        .find(|r| fits(r.hint))
        .unwrap()
}

/// Schale mit offener Oberseite an `body`.
fn open_shell(d: &mut Document, body: BodyRef) -> FeatureId {
    let top = face_at(d, body, |hint| hint.z > 9.99);
    let spec = ShellSpec {
        targets: vec![ShellTarget {
            body,
            faces: vec![top],
        }],
        tangent_chain: false,
        kind: ShellKind::Sharp,
        direction: ShellDirection::Inside,
        inside: 1.0,
        outside: 1.0,
    };
    let s = d.add_feature("Schale", FeatureKind::Shell(spec)).unwrap();
    ok(d, s);
    s
}

#[test]
fn a_shell_on_a_copy_is_repeated_with_the_pattern_of_its_body() {
    for mode in MODES {
        let mut d = Document::new();
        let q = block(&mut d, 0.0, DVec3::splat(10.0));
        let first = add(&mut d, pattern(&[q], 2.0, 20.0, mode));
        let body = BodyRef {
            feature: first,
            index: 0,
        };
        let s = open_shell(&mut d, body);
        let p = add(&mut d, pattern(&[first, s], 2.0, 50.0, mode));
        ok(&d, p);
        let volumes: Vec<f64> = bodies(&d).iter().map(|b| b.0.round()).collect();
        let hollow = 1000.0 - 8.0 * 8.0 * 9.0;
        assert_eq!(volumes, [1000.0, hollow, hollow]);
    }
}

#[test]
fn a_shell_needs_the_step_that_makes_its_body() {
    for mode in MODES {
        let mut d = Document::new();
        let kind = FeatureKind::Box {
            size: DVec3::new(20.0, 20.0, 10.0),
            origin: DVec3::ZERO,
        };
        let b = d.add_feature("Kasten", kind).unwrap();
        let body = BodyRef {
            feature: b,
            index: 0,
        };
        let s = open_shell(&mut d, body);
        let one = bodies(&d)[0];
        let p = add(&mut d, pattern(&[s], 2.0, 50.0, mode));
        let FeatureStatus::Error(e) = &d.feature(p).unwrap().status else {
            panic!("ohne Kasten darf es keine Schale geben")
        };
        assert!(e.to_string().contains("nur zusammen"), "{e}");
        d.delete(p).unwrap();
        let p = add(&mut d, pattern(&[b, s], 2.0, 50.0, mode));
        ok(&d, p);
        expect(&d, &[one, one]);
    }
}

// --- Grenzen „Auf Objekt“ und „Alle“ ---

/// Konstruktionsebene, die von z = 20 bei x = 0 auf 70 bei x = 100 steigt.
fn slope(d: &mut Document) -> FeatureId {
    let normal = DVec3::new(-0.5, 0.0, 1.0).normalize();
    let angle = 0.5_f64.atan().to_degrees();
    for angle in [angle, -angle, 90.0 - angle, angle - 90.0] {
        let kind = |offset| {
            FeatureKind::Plane(PlaneFeature {
                def: PlaneDef::Angle {
                    axis: AxisRef::Standard(StdAxis::Y),
                    angle,
                },
                offset,
                size: Default::default(),
            })
        };
        let id = d.add_feature("Schräge", kind(0.0)).unwrap();
        let across = d.plane_frame(id).unwrap().z.dot(normal);
        if across.abs() > 0.999 {
            let up = 20.0 * normal.z * across.signum();
            d.update(id, |k| *k = kind(up)).unwrap();
            return id;
        }
        d.delete(id).unwrap();
    }
    panic!("keine Schräge")
}

/// Zapfen r = 2 bei (10|20) von z = 10 bis zur Grenze.
fn limited_pin(d: &mut Document, extent: Extent, op: BodyOp) -> FeatureId {
    let id = pin(d, (10.0, 20.0), 2.0, 10.0, 5.0, op);
    let mut kind = d.feature(id).unwrap().kind.clone();
    let FeatureKind::Extrude {
        options: Some(o), ..
    } = &mut kind
    else {
        unreachable!()
    };
    o.extent = extent;
    d.update(id, |k| *k = kind).unwrap();
    ok(d, id);
    id
}

fn to_plane(plane: FeatureId) -> Extent {
    Extent::ToObject {
        target: ExtentTarget::Base(PlaneBase::Plane(plane)),
        extend: ExtendMode::default(),
        offset: 0.0,
    }
}

const CIRCLE: f64 = std::f64::consts::PI * 4.0;

/// Höhe über der Platte an der Stelle x: 20 + x/2 − 10.
#[test]
fn adjusted_copies_reach_the_slope_again() {
    for (mode, heights) in [
        (Compute::Identical, [15.0, 15.0, 15.0]),
        (Compute::Adjusted, [15.0, 25.0, 35.0]),
    ] {
        let mut d = Document::new();
        plate(&mut d);
        let s = slope(&mut d);
        let b = limited_pin(&mut d, to_plane(s), BodyOp::Join);
        let p = add(&mut d, pattern(&[b], 3.0, 20.0, mode));
        ok(&d, p);
        let want = 40000.0 + CIRCLE * heights.iter().sum::<f64>();
        expect(&d, &[(want, 12)]);
    }
}

#[test]
fn adjusted_new_bodies_and_mirrors_reach_the_slope_too() {
    let mut d = Document::new();
    let s = slope(&mut d);
    let b = limited_pin(&mut d, to_plane(s), BodyOp::NewBody);
    let kind = FeatureKind::Mirror(Box::new(MirrorStep {
        objects: set(&[b], Compute::Adjusted),
        plane: PlaneBase::Standard(StandardPlane::YZ),
        join: false,
        names: Default::default(),
    }));
    let m = add(&mut d, kind);
    ok(&d, m);
    // Gespiegelt bei x = −10: bis z = 15, also 5 hoch.
    expect(&d, &[(CIRCLE * 15.0, 3), (CIRCLE * 5.0, 3)]);
}

/// Start „Objekt“: Angepasste Kopien beginnen auf der Schräge an ihrem Ort.
#[test]
fn adjusted_copies_start_at_the_object_again() {
    for (mode, tops) in [
        (Compute::Identical, [31.0, 31.0, 31.0]),
        (Compute::Adjusted, [31.0, 41.0, 51.0]),
    ] {
        let mut d = Document::new();
        let s = slope(&mut d);
        let b = pin(&mut d, (10.0, 20.0), 2.0, 0.0, 5.0, BodyOp::NewBody);
        let mut kind = d.feature(b).unwrap().kind.clone();
        let FeatureKind::Extrude {
            options: Some(o), ..
        } = &mut kind
        else {
            unreachable!()
        };
        o.start = ExtrudeStart::Object(PlaneBase::Plane(s));
        d.update(b, |k| *k = kind).unwrap();
        ok(&d, b);
        let p = add(&mut d, pattern(&[b], 3.0, 20.0, mode));
        ok(&d, p);
        let got = ends(&d, DVec3::Z);
        // Höchster Punkt: 20 + (x + 2) / 2 + 5.
        for (g, w) in got.iter().zip(tops) {
            assert!((g - w).abs() < 0.05, "{mode:?}: {got:?}");
        }
        expect(&d, &[(CIRCLE * 5.0, 3); 3]);
    }
}

/// Wie weit jeder Körper in Richtung `way` reicht, aufsteigend.
fn ends(d: &Document, way: DVec3) -> Vec<f64> {
    let far = |s: &Solid| {
        let options = TessellationOptions {
            chord_tolerance: 1e-3,
        };
        let mesh = tessellate(s, &options).unwrap();
        let at = mesh.positions.iter().map(|p| p.dot(way));
        at.fold(f64::NEG_INFINITY, f64::max)
    };
    let mut out: Vec<f64> = d.visible_bodies().iter().map(|b| far(b.solid)).collect();
    out.sort_by(f64::total_cmp);
    out
}

/// Ein Steg reicht bis an einen Pfosten, beide werden angeordnet: Das Ziel wandert mit.
#[test]
fn a_target_that_is_repeated_too_moves_along() {
    for mode in MODES {
        for start in [false, true] {
            let mut d = Document::new();
            let post = block(&mut d, 40.0, DVec3::new(10.0, 40.0, 30.0));
            let body = BodyRef {
                feature: post,
                index: 0,
            };
            let near = face_at(&d, body, |hint| (hint.x - 40.0).abs() < 1e-6);
            let bar = side_pin(&mut d, |o| {
                let base = PlaneBase::Face(near.clone());
                if start {
                    o.start = ExtrudeStart::Object(base);
                } else {
                    o.extent = Extent::ToObject {
                        target: ExtentTarget::Base(base),
                        extend: ExtendMode::default(),
                        offset: 0.0,
                    };
                }
            });
            let long = if start { 5.0 } else { 40.0 };
            for (objects, step) in [([post, bar], 60.0), ([bar, post], 200.0)] {
                let p = add(&mut d, pattern(&objects, 2.0, step, mode));
                ok(&d, p);
                let mut got = bodies(&d);
                got.sort_by_key(|b| b.1);
                assert!((got[0].0 + got[1].0 - 2.0 * CIRCLE * long).abs() < 1.0);
                assert!(got.len() == 4 && got[2].1 == 6, "{got:?}");
                let end = if start { 45.0 } else { 40.0 };
                let want = [end, 50.0, end + step, 50.0 + step];
                let got = ends(&d, DVec3::X);
                let near = got.iter().zip(want).all(|(g, w)| (g - w).abs() < 1e-6);
                assert!(near, "{mode:?}: {got:?} statt {want:?}");
                d.delete(p).unwrap();
            }
        }
    }
}

/// „Alle“ durch einen Körper, der mit angeordnet wird: Der Schnitt geht auch durch die Kopie.
#[test]
fn a_cut_through_all_goes_through_a_repeated_body() {
    for mode in MODES {
        let mut d = Document::new();
        let post = block(&mut d, 40.0, DVec3::new(10.0, 40.0, 30.0));
        let cut = side_pin(&mut d, |o| {
            o.op = BodyOp::Cut;
            o.extent = Extent::All { flip: false };
        });
        let p = add(&mut d, pattern(&[post, cut], 2.0, 60.0, mode));
        ok(&d, p);
        let want = (12000.0 - CIRCLE * 10.0, 7);
        expect(&d, &[want, want]);
    }
}

/// Neuer Körper r = 2 längs x, ab x = 0 bei (y 20 | z 10), 5 lang; `change` ändert die Optionen.
fn side_pin(d: &mut Document, change: impl FnOnce(&mut ExtrudeOptions)) -> FeatureId {
    let mut sk = Sketch::new(StandardPlane::YZ.frame(), "Skizze", Tolerance::default());
    let c = sk.add_point(20.0, 10.0).unwrap();
    sk.add_circle(c, 2.0).unwrap();
    let refs = sk.profiles().refs;
    let kind = FeatureKind::Sketch(SketchFeature {
        plane: SketchPlane::Standard(StandardPlane::YZ),
        sketch: sk,
        copies: vec![],
        formulas: Default::default(),
        text_formulas: Default::default(),
    });
    let sketch = d.add_feature("Skizze", kind).unwrap();
    let mut options = ExtrudeOptions {
        op: BodyOp::NewBody,
        participants: Participants::Auto,
        ..Default::default()
    };
    change(&mut options);
    let kind = FeatureKind::Extrude {
        sketch,
        profiles: ProfileSel::Refs(refs),
        height: 5.0,
        taper: 0.0,
        options: Some(Box::new(options)),
    };
    let id = d.add_feature("Steg", kind).unwrap();
    ok(d, id);
    id
}

/// „Alle“ reicht gedreht bis ans Ende der Körper in der neuen Richtung.
#[test]
fn adjusted_cuts_go_through_everything_in_their_own_direction() {
    let mut d = Document::new();
    let size = DVec3::new(100.0, 40.0, 10.0);
    let origin = DVec3::new(-50.0, -20.0, 0.0);
    d.add_feature("Platte", FeatureKind::Box { size, origin })
        .unwrap();
    // Bohrung längs x ab x = 0: halbe Platte. Eine Kopie um 180° gedreht: die andere Hälfte.
    let mut sk = Sketch::new(StandardPlane::YZ.frame(), "Skizze", Tolerance::default());
    let c = sk.add_point(0.0, 5.0).unwrap();
    sk.add_circle(c, 2.0).unwrap();
    let refs = sk.profiles().refs;
    let kind = FeatureKind::Sketch(SketchFeature {
        plane: SketchPlane::Standard(StandardPlane::YZ),
        sketch: sk,
        copies: vec![],
        formulas: Default::default(),
        text_formulas: Default::default(),
    });
    let sketch = d.add_feature("Skizze", kind).unwrap();
    let options = ExtrudeOptions {
        op: BodyOp::Cut,
        extent: Extent::All { flip: false },
        merge_faces: true,
        merge_whole: false,
        participants: Participants::Auto,
        ..Default::default()
    };
    let kind = FeatureKind::Extrude {
        sketch,
        profiles: ProfileSel::Refs(refs),
        height: 5.0,
        taper: 0.0,
        options: Some(Box::new(options)),
    };
    let cut = d.add_feature("Alle", kind).unwrap();
    ok(&d, cut);
    let layout = PatternLayout::Circle {
        axis: LineRef::Axis(AxisRef::Standard(StdAxis::Z)),
        count: 4.0,
        angle: 360.0,
        spread: CircleSpread::Full,
    };
    let kind = FeatureKind::Pattern(Box::new(PatternStep {
        objects: set(&[cut], Compute::Adjusted),
        layout,
        suppressed: vec![],
        names: Default::default(),
    }));
    let p = add(&mut d, kind);
    ok(&d, p);
    // Zwei gekreuzte Rohre r = 2, 100 und 40 lang; Schnitt zweier Zylinder: 16/3·r³.
    let want = 40000.0 - CIRCLE * 140.0 + 16.0 / 3.0 * 8.0;
    let got = bodies(&d);
    assert!((got[0].0 - want).abs() < 2.0, "{got:?} statt {want}");
}

// --- M-E3: Jede Kopie verbindet ihr eigenes Paar ---

/// Steg x 10…16, y 5…25, z 2…6, der zwei Blöcke verbindet; alle Körper nehmen teil.
fn bar(d: &mut Document) -> FeatureId {
    let all = d.visible_bodies().iter().map(|b| b.body).collect();
    let mut sk = Sketch::new(Frame::WORLD, "Steg", Tolerance::default());
    let p = [(10.0, 5.0), (16.0, 5.0), (16.0, 25.0), (10.0, 25.0)]
        .map(|(x, y)| sk.add_point(x, y).unwrap());
    for i in 0..4 {
        sk.add_line(p[i], p[(i + 1) % 4]).unwrap();
    }
    let sketch = FeatureKind::Sketch(SketchFeature {
        sketch: sk,
        plane: SketchPlane::Standard(StandardPlane::XY),
        copies: vec![],
        formulas: Default::default(),
        text_formulas: Default::default(),
    });
    let sketch = d.add_feature("Steg", sketch).unwrap();
    let options = ExtrudeOptions {
        op: BodyOp::Join,
        start: ExtrudeStart::Offset(2.0),
        merge_faces: true,
        merge_whole: false,
        participants: Participants::Fixed(all),
        ..Default::default()
    };
    let kind = FeatureKind::Extrude {
        sketch,
        profiles: ProfileSel::Index(0),
        height: 4.0,
        taper: 0.0,
        options: Some(Box::new(options)),
    };
    let id = d.add_feature("Steg", kind).unwrap();
    ok(d, id);
    id
}

/// In Fusion gemessen („Angepasst“): drei Körper, je 4240 mm³ und 16 Flächen, jeder behält den Namen
/// des zuerst angelegten Blocks. Was auf den aufgegangenen Block zeigt, folgt seinem Paar und nicht
/// dem zuletzt verbundenen.
#[test]
fn every_copy_of_a_bar_joins_its_own_pair() {
    let mut d = Document::new();
    let size = DVec3::new(20.0, 10.0, 10.0);
    let mut row = |name: &str, y: f64| {
        [0.0, 40.0, 80.0].map(|x| {
            let origin = DVec3::new(x, y, 0.0);
            let kind = FeatureKind::Box { size, origin };
            let feature = d.add_feature(name, kind).unwrap();
            BodyRef { feature, index: 0 }
        })
    };
    let (b, a) = (row("B", 20.0), row("A", 0.0));
    let steg = bar(&mut d);
    // Ein Loch im zweiten Block A, bevor er in B aufgeht.
    let drill = pin(&mut d, (43.0, 3.0), 1.0, 0.0, 10.0, BodyOp::Cut);
    let p = add(&mut d, pattern(&[steg], 3.0, 40.0, Compute::Adjusted));
    ok(&d, p);
    let hole = std::f64::consts::PI * 10.0;
    expect(&d, &[(4240.0, 16), (4240.0 - hole, 17), (4240.0, 16)]);
    let ends = d.body_ends();
    for (a, b) in a.into_iter().zip(b) {
        assert_eq!(ends.end(a), ends.end(b), "A folgt seinem B");
    }
    assert_ne!(ends.end(b[1]), ends.end(b[2]));
    // Das Loch angeordnet: Die Kopie bei x = 55 liegt im selben Körper.
    let more = add(&mut d, pattern(&[drill], 2.0, 12.0, Compute::Adjusted));
    ok(&d, more);
    expect(&d, &[(4240.0, 16), (4240.0 - 2.0 * hole, 18), (4240.0, 16)]);
}

/// Mit einer durchgehenden Leiste statt der Blöcke A wird daraus wie gemessen ein Körper.
#[test]
fn bars_on_one_rail_join_everything() {
    let mut d = Document::new();
    let size = DVec3::new(20.0, 10.0, 10.0);
    for x in [0.0, 40.0, 75.0] {
        let origin = DVec3::new(x, 20.0, 0.0);
        d.add_feature("B", FeatureKind::Box { size, origin })
            .unwrap();
    }
    block(&mut d, 0.0, DVec3::new(100.0, 10.0, 10.0));
    let steg = bar(&mut d);
    let p = add(&mut d, pattern(&[steg], 3.0, 35.0, Compute::Adjusted));
    ok(&d, p);
    expect(&d, &[(16720.0, 36)]);
}

// --- M-C3: Grenze der Exemplare ---

/// `x` mal `y` Exemplare.
fn grid(objects: PlacedObjects, (x, y): (f64, f64), step: f64) -> PatternStep {
    let row = |axis, count| Row {
        axis: Some(AxisRef::Standard(axis)),
        count,
        spread: Spread::Spacing,
        value: step,
        way: Way::One,
    };
    PatternStep {
        objects,
        layout: PatternLayout::Rect {
            first: row(StdAxis::X, x),
            second: row(StdAxis::Y, y),
        },
        suppressed: vec![],
        names: Default::default(),
    }
}

fn cubes(d: &mut Document, count: usize) -> PlacedObjects {
    let one = |i| {
        let feature = block(d, -2.0 * i as f64, DVec3::splat(1.0));
        BodyRef { feature, index: 0 }
    };
    PlacedObjects::Bodies((0..count).map(one).collect())
}

/// In Fusion gemessen: 31 × 31 und 40 × 40 Körper gehen ohne Fehler.
#[test]
fn more_than_900_bodies_are_fine() {
    for n in [31, 40] {
        let mut d = Document::new();
        let cube = cubes(&mut d, 1);
        let step = grid(cube, (f64::from(n), f64::from(n)), 2.0);
        let p = add(&mut d, FeatureKind::Pattern(Box::new(step)));
        ok(&d, p);
        assert_eq!(d.visible_bodies().len(), (n * n) as usize);
    }
}

/// 32 × 32 = 1024 Löcher gehen in Fusion. Hier zählen nur vier davon wirklich, die übrigen sind
/// abgewählt: Alle zu rechnen dauert Minuten.
#[test]
fn a_step_may_be_repeated_1024_times() {
    for mode in MODES {
        let mut d = Document::new();
        block(&mut d, 0.0, DVec3::new(128.0, 128.0, 5.0));
        let h = pin(&mut d, (2.0, 2.0), 1.0, 0.0, 5.0, BodyOp::Cut);
        let mut step = grid(set(&[h], mode), (32.0, 32.0), 4.0);
        let used = |at: &[i32; 2]| at.iter().all(|n| [0, 31].contains(n));
        step.suppressed = step.places().into_iter().filter(|at| !used(at)).collect();
        let p = add(&mut d, FeatureKind::Pattern(Box::new(step)));
        ok(&d, p);
        let holes = 4.0 * std::f64::consts::PI * 5.0;
        expect(&d, &[(128.0 * 128.0 * 5.0 - holes, 10)]);
        let more = grid(set(&[h], mode), (33.0, 32.0), 4.0);
        let p = add(&mut d, FeatureKind::Pattern(Box::new(more)));
        says(&d, p, &tr!("pattern-error-too-many", max = "1024"));
    }
}

/// Viele Körper zugleich und Anordnungen in Anordnungen haben eine Gesamtgrenze.
#[test]
fn all_copies_together_have_a_limit() {
    let mut d = Document::new();
    let ten = cubes(&mut d, 10);
    let p = add(
        &mut d,
        FeatureKind::Pattern(Box::new(grid(ten, (100.0, 30.0), 2.0))),
    );
    says(&d, p, &tr!("pattern-error-too-big", count = "29990"));

    let mut d = Document::new();
    let one = pin(&mut d, (0.0, 0.0), 1.0, 0.0, 5.0, BodyOp::NewBody);
    let row = add(&mut d, pattern(&[one], 101.0, 3.0, Compute::Identical));
    ok(&d, row);
    let step = grid(set(&[one, row], Compute::Identical), (1.0, 101.0), 3.0);
    let p = add(&mut d, FeatureKind::Pattern(Box::new(step)));
    says(&d, p, &tr!("pattern-error-too-many", max = "10000"));
}

// ---- Verbundener Zapfen mit geändertem Abstand (T-D4) ------------------------------------------

/// Quader 40 × 30 × 20, darauf ein verbundener Zapfen r 4; in Fusion gemessen (T-D4): Wird sein
/// Abstand negativ, verschwindet er ohne Tasche und ohne Teilflächen, ragt er unten heraus, bleibt
/// oben die ganze Fläche. Das gilt auch für gespeicherte Schritte ohne den Merker aus M-E4.
#[test]
fn a_joined_pin_with_a_negative_distance_leaves_no_partial_faces() {
    for whole in [false, true] {
        let mut d = Document::new();
        block(&mut d, 0.0, DVec3::new(40.0, 30.0, 20.0));
        let pin = pin(&mut d, (20.0, 15.0), 4.0, 20.0, 5.0, BodyOp::Join);
        let set = |d: &mut Document, h: f64| {
            d.update(pin, |k| {
                if let FeatureKind::Extrude {
                    height, options, ..
                } = k
                {
                    *height = h;
                    options.as_mut().unwrap().merge_whole = whole;
                }
            })
            .unwrap();
            ok(d, pin);
        };
        expect(&d, &[(24251.327, 8)]);
        for (h, volume, faces) in [
            (-3.0, 24000.0, 6),
            (-20.0, 24000.0, 6),
            (-25.0, 24251.327, 8),
            (5.0, 24251.327, 8),
        ] {
            set(&mut d, h);
            assert_eq!(bodies(&d)[0].1, faces, "{h}, {whole}");
            expect(&d, &[(volume, faces)]);
        }
    }
}
