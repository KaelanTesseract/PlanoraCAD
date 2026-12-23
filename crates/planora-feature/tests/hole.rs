//! Feature „Bohrung“ aus Skizzenpunkten (TP 11, Task 5): Restvolumen je Form, Grenze und
//! Gewindeart, mehrere Punkte, Richtung, Flächennamen, Fehler. Maße gegen Fusion gemessen
//! (Spec §3). Der Quader ist 60×60×40 mit einer Ecke im Ursprung.

use planora_feature::clearance::{ClearanceStandard, Fastener, Fit};
use planora_feature::planes::{PlaneBase, PlaneDef, PlaneFeature, PointRef};
use planora_feature::thread_library::ThreadStandard;
use planora_feature::*;
use planora_i18n::tr;
use planora_kernel::Solid;
use planora_math::{DVec3, Frame, Tolerance};
use planora_mesh::{TessellationOptions, mass_properties, tessellate};
use planora_sketch::model::{PointId, Sketch};

const TOL: f64 = 0.05;

fn volume(s: &Solid) -> f64 {
    let options = TessellationOptions {
        chord_tolerance: 1e-5,
    };
    mass_properties(&tessellate(s, &options).unwrap()).volume
}

fn assert_volume(d: &Document, r: BodyRef, expected: f64) {
    assert_volume_tol(d, r, expected, TOL);
}

fn assert_volume_tol(d: &Document, r: BodyRef, expected: f64, tol: f64) {
    let v = volume(d.body(r).expect("Körper fehlt"));
    assert!((v - expected).abs() <= tol, "Volumen {v} statt {expected}");
}

fn status(d: &Document, id: FeatureId) -> FeatureStatus {
    d.feature(id).unwrap().status.clone()
}

fn error_text(d: &Document, id: FeatureId) -> String {
    match status(d, id) {
        FeatureStatus::Error(e) => e.to_string(),
        other => panic!("Fehler erwartet, aber {other:?}"),
    }
}

/// Dokument mit dem Quader 60×60×40.
fn quader() -> (Document, FeatureId) {
    let mut d = Document::new();
    let q = d
        .add_feature(
            "Quader",
            FeatureKind::Box {
                size: DVec3::new(60.0, 60.0, 40.0),
                origin: DVec3::ZERO,
            },
        )
        .unwrap();
    (d, q)
}

/// Bezug auf die Oberseite des Körpers 0 von `q`.
fn oberseite(d: &Document, q: FeatureId) -> FaceRef {
    let solid = d
        .body(BodyRef {
            feature: q,
            index: 0,
        })
        .unwrap();
    let (top, _) = solid
        .faces
        .iter()
        .find(|(f, _)| {
            planora_sketch::plane_of_face(solid, *f).is_some_and(|fr| fr.z.dot(DVec3::Z) > 0.999)
        })
        .unwrap();
    FaceRef::from_face(solid, top, &Tolerance::default()).unwrap()
}

/// Skizze mit freien Punkten auf `plane`; der Rahmen liegt waagerecht in der Höhe `z`.
fn skizze(
    d: &mut Document,
    plane: SketchPlane,
    z: f64,
    points: &[(f64, f64)],
) -> (FeatureId, Vec<PointId>) {
    let mut frame = Frame::WORLD;
    frame.origin.z = z;
    let mut sk = Sketch::new(frame, "Skizze", Tolerance::default());
    let ids = points
        .iter()
        .map(|(x, y)| sk.add_point(*x, *y).unwrap())
        .collect();
    let s = d
        .add_feature(
            "Skizze 1",
            FeatureKind::Sketch(SketchFeature {
                sketch: sk,
                plane,
                copies: vec![],
                formulas: Default::default(),
                text_formulas: Default::default(),
            }),
        )
        .unwrap();
    assert_eq!(status(d, s), FeatureStatus::Ok);
    (s, ids)
}

/// Quader mit Skizze auf der Oberseite.
fn mit_punkten(points: &[(f64, f64)]) -> (Document, FeatureId, FeatureId, Vec<PointId>) {
    let (mut d, q) = quader();
    let face = oberseite(&d, q);
    let (s, ids) = skizze(&mut d, SketchPlane::OnFace(face), 40.0, points);
    (d, q, s, ids)
}

/// Einfache Bohrung Ø 10, Tiefe 25, Spitze 118°.
fn einfach(s: FeatureId, ids: &[PointId]) -> HoleFeature {
    HoleFeature {
        placement: HolePlacement::FromSketch(ids.iter().map(|p| (s, *p)).collect()),
        shape: HoleShape::Simple,
        tap: HoleTap::None,
        diameter: 10.0,
        tip_angle: Some(118.0),
        extent: HoleExtent::Distance(25.0),
        flip: false,
        participants: Participants::Auto,
    }
}

fn bohre(d: &mut Document, h: HoleFeature) -> (FeatureId, BodyRef) {
    let id = d
        .add_feature("Bohrung 1", FeatureKind::Hole(Box::new(h)))
        .unwrap();
    (
        id,
        BodyRef {
            feature: id,
            index: 0,
        },
    )
}

/// Bohrt am Punkt (30, 30) mit den Änderungen aus `edit` und prüft das Restvolumen.
fn pruefe(edit: impl FnOnce(&mut HoleFeature), expected: f64) {
    let (mut d, _, s, ids) = mit_punkten(&[(30.0, 30.0)]);
    let mut h = einfach(s, &ids);
    edit(&mut h);
    let (id, r) = bohre(&mut d, h);
    assert_eq!(status(&d, id), FeatureStatus::Ok);
    assert_eq!(d.feature(id).unwrap().warning(), None);
    assert_volume(&d, r, expected);
    let visible: Vec<BodyRef> = d.visible_bodies().into_iter().map(|v| v.body).collect();
    assert_eq!(visible, vec![r], "die Bohrung ersetzt den Quader");
    d.check_invariants().unwrap();
}

fn m10() -> ThreadSpec {
    ThreadSpec::from_library(ThreadStandard::IsoMetric, "M10x1.5", "6H", true).unwrap()
}

fn mit_gewinde(diameter: f64, thread: ThreadSpec) -> impl FnOnce(&mut HoleFeature) {
    move |h| {
        h.diameter = diameter;
        h.tap = HoleTap::Tapped {
            thread,
            range: None,
        };
    }
}

#[test]
fn a_simple_hole_with_a_tip() {
    pruefe(|_| {}, 141_957.852);
}

#[test]
fn a_counterbore() {
    pruefe(
        |h| {
            h.shape = HoleShape::Counterbore {
                diameter: 18.0,
                depth: 6.0,
            }
        },
        140_902.277,
    );
}

#[test]
fn a_countersink() {
    pruefe(
        |h| {
            h.shape = HoleShape::Countersink {
                diameter: 20.0,
                angle: 90.0,
            }
        },
        141_434.253,
    );
}

#[test]
fn all_goes_through_without_a_tip() {
    pruefe(|h| h.extent = HoleExtent::All, 140_858.407);
}

#[test]
fn a_tapped_hole_takes_its_size_from_the_thread() {
    // Der Messwert gilt für Fusions auf 0,001 mm gerundetes Kernmaß 8,526. Die Bibliothek rechnet
    // ungerundet 8,52619; das sind über die Tiefe 0,067 mm³ weniger Rest.
    let library = m10();
    assert!((library.dims.minor - 8.526).abs() < 5e-4);
    let mut measured = library.clone();
    measured.dims.minor = 8.526;
    let r = library.dims.minor / 2.0;
    let pi = std::f64::consts::PI;
    let hole = pi * r * r * 25.0 + pi / 3.0 * r.powi(3) / 59.0_f64.to_radians().tan();
    for diameter in [10.0, 7.0] {
        pruefe(mit_gewinde(diameter, measured.clone()), 142_523.936);
        pruefe(mit_gewinde(diameter, library.clone()), 144_000.0 - hole);
    }
}

#[test]
fn a_clearance_hole_takes_the_diameter_field() {
    pruefe(
        |h| {
            h.tap = HoleTap::Clearance {
                standard: ClearanceStandard::Iso,
                fastener: Fastener::SocketHead,
                size: "M8".into(),
                fit: Fit::Normal,
            }
        },
        141_957.852,
    );
}

#[test]
fn a_tapered_hole_uses_the_library_drill_and_cone() {
    let tap = HoleTap::tapered(ThreadStandard::RcTaper, "Rc 1/4").unwrap();
    let HoleTap::Tapered { dims, .. } = tap.clone() else {
        panic!("kegelig erwartet");
    };
    let expected = profile_volume(
        &hole_profile(&ProfileInput {
            shape: HoleShape::Simple,
            diameter: 1.0,
            depth: 25.0,
            tip_angle: Some(118.0),
            taper: Some(dims),
        })
        .unwrap(),
    );
    let (_, _, s, ids) = mit_punkten(&[(30.0, 30.0)]);
    let mut h = einfach(s, &ids);
    h.tap = tap.clone();
    assert_eq!(h.drill_diameter(), dims.drill);
    pruefe(|h| h.tap = tap, 144_000.0 - expected);
}

#[test]
fn an_unknown_designation_or_class_is_an_error() {
    let text = |e: FeatureError| e.to_string();
    let e = ThreadSpec::from_library(ThreadStandard::IsoMetric, "M10x9", "6H", true).unwrap_err();
    assert!(text(e).contains("M10x9"));
    let e = ThreadSpec::from_library(ThreadStandard::IsoMetric, "M10x1.5", "9Z", true).unwrap_err();
    assert!(text(e).contains("9Z"));
    let e = HoleTap::tapered(ThreadStandard::Npt, "NPT 99").unwrap_err();
    assert!(text(e).contains("NPT 99"));
}

#[test]
fn a_tip_below_the_bottom_opens_it() {
    // Zylinder bis 38, dann der Kegelstumpf bis zum Boden bei 40.
    let slope = 59.0_f64.to_radians().tan();
    let r = 5.0 - 2.0 * slope;
    let pi = std::f64::consts::PI;
    let hole = pi * 25.0 * 38.0 + pi / 3.0 * 2.0 * (25.0 + 5.0 * r + r * r);
    pruefe(|h| h.extent = HoleExtent::Distance(38.0), 144_000.0 - hole);
}

#[test]
fn flipped_away_from_the_body_hits_nothing() {
    for extent in [HoleExtent::Distance(25.0), HoleExtent::All] {
        let (mut d, _, s, ids) = mit_punkten(&[(30.0, 30.0)]);
        let mut h = einfach(s, &ids);
        h.flip = true;
        h.extent = extent;
        let (id, _) = bohre(&mut d, h);
        assert!(error_text(&d, id).contains(&tr!("extrude-no-target")));
    }
}

#[test]
fn points_beside_the_body_do_not_matter_while_one_hits() {
    let (mut d, _, s, ids) = mit_punkten(&[(15.0, 30.0), (45.0, 30.0), (100.0, 30.0)]);
    let (id, r) = bohre(&mut d, einfach(s, &ids));
    assert_eq!(status(&d, id), FeatureStatus::Ok);
    assert_eq!(d.feature(id).unwrap().warning(), None);
    // Das Netz nähert jede Bohrung von innen; die Abweichung zählt je Bohrung.
    assert_volume_tol(
        &d,
        r,
        144_000.0 - 2.0 * (144_000.0 - 141_957.852),
        2.0 * TOL,
    );
}

#[test]
fn only_a_point_beside_the_body_is_an_error() {
    let (mut d, _, s, ids) = mit_punkten(&[(100.0, 30.0)]);
    let (id, _) = bohre(&mut d, einfach(s, &ids));
    assert!(error_text(&d, id).contains(&tr!("extrude-no-target")));
}

#[test]
fn depth_and_counterbore_count_from_a_plane_above_the_body() {
    let (mut d, _) = quader();
    let p = d
        .add_feature(
            "Ebene 1",
            FeatureKind::Plane(PlaneFeature::new(PlaneDef::Offset {
                base: PlaneBase::Standard(StandardPlane::XY),
                distance: 60.0,
                to: None,
            })),
        )
        .unwrap();
    let (s, ids) = skizze(&mut d, SketchPlane::OnPlane(p), 60.0, &[(30.0, 30.0)]);
    let mut h = einfach(s, &ids);
    h.extent = HoleExtent::Distance(30.0);
    h.shape = HoleShape::Counterbore {
        diameter: 18.0,
        depth: 6.0,
    };
    let (id, r) = bohre(&mut d, h);
    assert_eq!(status(&d, id), FeatureStatus::Ok);
    // Schulter 10 unter der Oberseite, Spitze darunter; die Senkung liegt ganz über dem Körper.
    let pi = std::f64::consts::PI;
    let tip = pi / 3.0 * 25.0 * 5.0 / 59.0_f64.to_radians().tan();
    assert_volume(&d, r, 144_000.0 - pi * 25.0 * 10.0 - tip);
    let shoulder = d.body(r).unwrap().vertices.iter().any(|(_, v)| {
        (v.point.z - 30.0).abs() < 1e-6 && v.point.distance(DVec3::new(30.0, 30.0, 30.0)) < 5.1
    });
    assert!(shoulder, "Schulter bei z = 30");
}

#[test]
fn deleting_the_sketch_deletes_the_hole() {
    let (mut d, q, s, ids) = mit_punkten(&[(30.0, 30.0)]);
    let (id, _) = bohre(&mut d, einfach(s, &ids));
    assert_eq!(d.feature(id).unwrap().kind.dependencies(), vec![s]);
    let gone = d.delete_with_dependents(s).unwrap();
    assert!(gone.contains(&s) && gone.contains(&id));
    assert!(d.feature(id).is_none());
    assert_volume(
        &d,
        BodyRef {
            feature: q,
            index: 0,
        },
        144_000.0,
    );
}

/// Rollen der Flächen, die die Bohrung `id` erzeugt hat, sortiert.
fn rollen(d: &Document, id: FeatureId, r: BodyRef) -> Vec<String> {
    let mut out: Vec<String> = d
        .body(r)
        .unwrap()
        .faces
        .iter()
        .filter_map(|(_, f)| f.tag.as_ref())
        .filter(|t| t.origin == id.0)
        .map(|t| t.role.clone())
        .collect();
    out.sort();
    out.dedup();
    out
}

#[test]
fn faces_are_named_after_the_sketch_point() {
    let (mut d, _, s, ids) = mit_punkten(&[(15.0, 30.0), (45.0, 30.0)]);
    let mut h = einfach(s, &ids);
    h.shape = HoleShape::Counterbore {
        diameter: 18.0,
        depth: 6.0,
    };
    let (id, r) = bohre(&mut d, h.clone());
    let of = |p: PointId, zones: &[&str]| -> Vec<String> {
        zones
            .iter()
            .map(|z| format!("Bohrung {} {z}", p.index()))
            .collect()
    };
    let zones = ["Senkboden", "Senkung", "Spitze", "Wand"];
    let mut both = of(ids[0], &zones);
    both.extend(of(ids[1], &zones));
    both.sort();
    assert_eq!(rollen(&d, id, r), both);

    // Ohne den ersten Punkt behalten die Flächen des zweiten ihre Namen; flach gibt es einen Boden.
    h.placement = HolePlacement::FromSketch(vec![(s, ids[1])]);
    h.tip_angle = None;
    d.update(id, |k| *k = FeatureKind::Hole(Box::new(h)))
        .unwrap();
    assert_eq!(
        rollen(&d, id, r),
        of(ids[1], &["Boden", "Senkboden", "Senkung", "Wand"])
    );
}

#[test]
fn the_hole_follows_a_changed_body() {
    let (mut d, q, s, ids) = mit_punkten(&[(30.0, 30.0)]);
    let mut h = einfach(s, &ids);
    h.extent = HoleExtent::All;
    let (id, r) = bohre(&mut d, h);
    d.update(q, |k| {
        *k = FeatureKind::Box {
            size: DVec3::new(80.0, 60.0, 40.0),
            origin: DVec3::ZERO,
        }
    })
    .unwrap();
    assert_eq!(status(&d, id), FeatureStatus::Ok);
    assert_volume(&d, r, 192_000.0 - std::f64::consts::PI * 25.0 * 40.0);
}

#[test]
fn a_hole_from_the_xz_plane_goes_against_fusions_normal() {
    // Fusions Normale der XZ-Ebene ist +Y, unser Rahmen zeigt nach −Y: gebohrt wird nach −Y.
    let mut d = Document::new();
    d.add_feature(
        "Quader",
        FeatureKind::Box {
            size: DVec3::new(60.0, 40.0, 60.0),
            origin: DVec3::new(0.0, -40.0, 0.0),
        },
    )
    .unwrap();
    let mut sk = Sketch::new(StandardPlane::XZ.frame(), "Skizze", Tolerance::default());
    let p = sk.add_point(30.0, 30.0).unwrap();
    let s = d
        .add_feature(
            "Skizze 1",
            FeatureKind::Sketch(SketchFeature {
                sketch: sk,
                plane: SketchPlane::Standard(StandardPlane::XZ),
                copies: vec![],
                formulas: Default::default(),
                text_formulas: Default::default(),
            }),
        )
        .unwrap();
    let (id, r) = bohre(&mut d, einfach(s, &[p]));
    assert_eq!(status(&d, id), FeatureStatus::Ok);
    assert_volume(&d, r, 141_957.852);
}

#[test]
fn bad_input_is_an_error_with_a_reason() {
    let check = |edit: &dyn Fn(&mut HoleFeature), expected: String| {
        let (mut d, _, s, ids) = mit_punkten(&[(30.0, 30.0)]);
        let mut h = einfach(s, &ids);
        edit(&mut h);
        let (id, _) = bohre(&mut d, h);
        let text = error_text(&d, id);
        assert!(text.contains(&expected), "{text} statt {expected}");
    };
    check(&|h| h.diameter = 0.0, tr!("hole-error-size"));
    check(&|h| h.diameter = f64::NAN, tr!("feature-what-hole"));
    check(
        &|h| h.extent = HoleExtent::Distance(1e12),
        tr!("feature-what-hole"),
    );
    check(
        &|h| h.placement = HolePlacement::FromSketch(vec![]),
        tr!("hole-error-no-point"),
    );
    check(
        &|h| {
            if let HolePlacement::FromSketch(list) = &mut h.placement {
                list.push((list[0].0, PointId::from_index(999)));
            }
        },
        tr!("feature-plane-point-missing"),
    );
    check(
        &|h| {
            h.placement = HolePlacement::AtPoint {
                plane: PlaneBase::Standard(StandardPlane::XY),
                point: HolePoint::At(PointRef::Origin),
                edges: vec![],
            }
        },
        tr!("hole-error-not-yet"),
    );
    check(
        &|h| {
            h.extent = HoleExtent::To {
                target: HoleTarget::Point(PointRef::Origin),
                offset: 0.0,
            }
        },
        tr!("hole-error-not-yet"),
    );
}

#[test]
fn a_fixed_participant_is_the_only_body_cut() {
    let (mut d, q, s, ids) = mit_punkten(&[(30.0, 30.0)]);
    let under = d
        .add_feature(
            "Unterlage",
            FeatureKind::Box {
                size: DVec3::new(60.0, 60.0, 10.0),
                origin: DVec3::new(0.0, 0.0, -10.0),
            },
        )
        .unwrap();
    let first = BodyRef {
        feature: q,
        index: 0,
    };
    let mut h = einfach(s, &ids);
    h.extent = HoleExtent::All;
    h.participants = Participants::Fixed(vec![first]);
    let (id, r) = bohre(&mut d, h);
    assert_eq!(status(&d, id), FeatureStatus::Ok);
    assert_eq!(d.consumed_by(id), vec![first]);
    assert_volume(&d, r, 140_858.407);
    assert_volume(
        &d,
        BodyRef {
            feature: under,
            index: 0,
        },
        36_000.0,
    );
}
