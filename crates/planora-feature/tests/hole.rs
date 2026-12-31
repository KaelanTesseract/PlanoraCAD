//! Feature „Bohrung“ aus Skizzenpunkten (TP 11, Task 5): Restvolumen je Form, Grenze und
//! Gewindeart, mehrere Punkte, Richtung, Flächennamen, Fehler. Maße gegen Fusion gemessen
//! (Spec §3). Der Quader ist 60×60×40 mit einer Ecke im Ursprung.

use planora_feature::clearance::{ClearanceStandard, Fastener, Fit};
use planora_feature::planes::{PlaneBase, PlaneDef, PlaneFeature};
use planora_feature::thread_library::{ThreadLibrary, ThreadStandard};
use planora_feature::*;
use planora_i18n::{english, german, tr, with_lang};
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
        kept: Vec::new(),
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
    ThreadSpec::from_library(
        &ThreadLibrary::default(),
        ThreadStandard::IsoMetric,
        "M10x1.5",
        "6H",
        true,
        true,
    )
    .unwrap()
}

fn mit_gewinde(diameter: f64, thread: ThreadSpec) -> impl FnOnce(&mut HoleFeature) {
    move |h| {
        h.diameter = diameter;
        h.tap = HoleTap::Tapped {
            thread,
            range: None,
            modeled: false,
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
    for diameter in [10.0, 7.0] {
        pruefe(mit_gewinde(diameter, m10()), 142_523.936);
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
    let e = ThreadSpec::from_library(
        &ThreadLibrary::default(),
        ThreadStandard::IsoMetric,
        "M10x9",
        "6H",
        true,
        true,
    )
    .unwrap_err();
    assert!(text(e).contains("M10x9"));
    let e = ThreadSpec::from_library(
        &ThreadLibrary::default(),
        ThreadStandard::IsoMetric,
        "M10x1.5",
        "9Z",
        true,
        true,
    )
    .unwrap_err();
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
            .map(|z| format!("Bohrung {}.{} {z}", s.0, p.index()))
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

/// Bezug auf die Fläche mit der Rolle `role`; sie muss genau einmal vorkommen.
fn bezug(d: &Document, id: FeatureId, r: BodyRef, role: &str) -> FaceRef {
    let solid = d.body(r).unwrap();
    let hits: Vec<_> = solid
        .faces
        .iter()
        .filter(|(_, f)| {
            f.tag
                .as_ref()
                .is_some_and(|t| t.origin == id.0 && t.role == role)
        })
        .map(|(f, _)| f)
        .collect();
    assert_eq!(hits.len(), 1, "{role}");
    FaceRef::from_face(solid, hits[0], &Tolerance::default()).unwrap()
}

#[test]
fn points_of_two_sketches_with_the_same_id_stay_apart() {
    let (mut d, q, a, pa) = mit_punkten(&[(15.0, 30.0)]);
    let face = oberseite(&d, q);
    let (b, pb) = skizze(&mut d, SketchPlane::OnFace(face), 40.0, &[(45.0, 30.0)]);
    assert_eq!(
        pa[0], pb[0],
        "beide Skizzen beginnen mit derselben Punkt-Id"
    );
    let mut h = einfach(a, &pa);
    h.placement = HolePlacement::FromSketch(vec![(a, pa[0]), (b, pb[0])]);
    let (id, r) = bohre(&mut d, h.clone());
    assert_eq!(status(&d, id), FeatureStatus::Ok);
    let wall = |sketch, point| format!("Bohrung {} Wand", HoleKey::Sketch { sketch, point });
    let ref_a = bezug(&d, id, r, &wall(a, pa[0]));
    let ref_b = bezug(&d, id, r, &wall(b, pb[0]));

    // Ohne den Punkt aus A: B bleibt, A geht verloren und springt nicht auf das Loch aus B.
    h.placement = HolePlacement::FromSketch(vec![(b, pb[0])]);
    d.update(id, |k| *k = FeatureKind::Hole(Box::new(h)))
        .unwrap();
    assert_eq!(status(&d, id), FeatureStatus::Ok);
    let solids = [d.body(r).unwrap()];
    let tol = Tolerance::default();
    let found = resolve_face(&solids, &ref_b, &tol).unwrap();
    assert!((found.hint.x - 45.0).abs() < 5.1, "{:?}", found.hint);
    assert!(matches!(
        resolve_face(&solids, &ref_a, &tol),
        Err(FeatureError::FaceNotFound { .. })
    ));
}

#[test]
fn hole_keys_read_as_sketch_and_point() {
    let key = HoleKey::Sketch {
        sketch: FeatureId(3),
        point: PointId::from_index(7),
    };
    assert_eq!(key.to_string(), "3.7");
    assert_eq!(HoleKey::Single.to_string(), "0");
}

#[test]
fn face_names_of_the_hole_follow_the_language() {
    let cases = [
        ("Bohrung 3.7 Wand", "Hole 3.7 Wall"),
        ("Bohrung 0 Senkung", "Hole 0 Recess"),
        ("Bohrung 3.7 Senkboden", "Hole 3.7 Recess Floor"),
        ("Bohrung 3.7 Verjüngung", "Hole 3.7 Taper"),
        ("Bohrung 3.7 Spitze", "Hole 3.7 Tip"),
        ("Bohrung 3.7 Boden", "Hole 3.7 Bottom"),
        ("Bohrung 3.7 Deckel", "Hole 3.7 Top"),
        // Alles andere macht der Kernel; Unbekanntes bleibt.
        ("Wand 3", "Wall 3"),
        ("Loch 2, Wand 1", "Hole 2, Wall 1"),
        ("Bohrung 3.7 Unbekannt", "Bohrung 3.7 Unbekannt"),
    ];
    with_lang(&german(), || {
        for (role, _) in cases {
            assert_eq!(role_label(role), role);
        }
        assert_eq!(
            role_label("korpus/Bohrung 3.7 Wand"),
            "korpus: Bohrung 3.7 Wand"
        );
    });
    with_lang(&english(), || {
        for (role, label) in cases {
            assert_eq!(role_label(role), label);
        }
        assert_eq!(
            role_label("korpus/Bohrung 3.7 Wand"),
            "korpus: Hole 3.7 Wall"
        );
        assert_eq!(
            role_label("magnet#3/Bohrung 0 Spitze"),
            "magnet 3: Hole 0 Tip"
        );
        assert_eq!(role_label("korpus/Deckel"), "korpus: Top");
    });
}

#[test]
fn all_through_a_plate_thinner_than_the_counterbore() {
    let (mut d, q) = quader();
    d.update(q, |k| {
        *k = FeatureKind::Box {
            size: DVec3::new(60.0, 60.0, 5.0),
            origin: DVec3::ZERO,
        }
    })
    .unwrap();
    let face = oberseite(&d, q);
    let (s, ids) = skizze(&mut d, SketchPlane::OnFace(face), 5.0, &[(30.0, 30.0)]);
    let mut h = einfach(s, &ids);
    h.diameter = 6.0;
    h.shape = HoleShape::Counterbore {
        diameter: 11.0,
        depth: 8.0,
    };
    h.extent = HoleExtent::All;
    let (id, r) = bohre(&mut d, h);
    assert_eq!(status(&d, id), FeatureStatus::Ok);
    assert_volume(&d, r, 18_000.0 - std::f64::consts::PI * 5.5 * 5.5 * 5.0);
}

#[test]
fn the_unused_diameter_field_does_not_block_a_tapped_hole() {
    let r = m10().dims.minor / 2.0;
    let pi = std::f64::consts::PI;
    let hole = pi * r * r * 25.0 + pi / 3.0 * r.powi(3) / 59.0_f64.to_radians().tan();
    for unused in [0.0, 1e12, f64::NAN] {
        pruefe(mit_gewinde(unused, m10()), 144_000.0 - hole);
    }
    let tap = HoleTap::tapered(ThreadStandard::RcTaper, "Rc 1/4").unwrap();
    let (mut d, _, s, ids) = mit_punkten(&[(30.0, 30.0)]);
    let mut h = einfach(s, &ids);
    h.tap = tap;
    h.diameter = 1e12;
    let (id, _) = bohre(&mut d, h);
    assert_eq!(status(&d, id), FeatureStatus::Ok);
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
    // Fehlt nur einer von mehreren Punkten, ist das eine Warnung (`hole_bodies.rs`).
    check(
        &|h| {
            if let HolePlacement::FromSketch(list) = &mut h.placement {
                list[0].1 = PointId::from_index(999);
            }
        },
        tr!("feature-plane-point-missing"),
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

/// Stange 60×10×10 mit einer Bohrung Ø 20 quer durch: zwei Stücke.
#[test]
fn a_hole_can_split_a_body() {
    let (mut d, q) = quader();
    let stange = |length: f64| FeatureKind::Box {
        size: DVec3::new(length, 10.0, 10.0),
        origin: DVec3::ZERO,
    };
    d.update(q, |k| *k = stange(60.0)).unwrap();
    let (s, ids) = skizze(
        &mut d,
        SketchPlane::Standard(StandardPlane::XY),
        0.0,
        &[(30.0, 5.0)],
    );
    let mut h = einfach(s, &ids);
    h.diameter = 20.0;
    h.extent = HoleExtent::All;
    h.flip = true;
    let (id, first) = bohre(&mut d, h);
    assert_eq!(status(&d, id), FeatureStatus::Ok);
    let pieces: Vec<BodyRef> = d.visible_bodies().iter().map(|v| v.body).collect();
    assert_eq!(pieces.len(), 2);
    // Fläche des Streifens der Breite 10 im Kreis r = 10.
    let strip = 10.0 * 75.0_f64.sqrt() + 200.0 * 0.5_f64.asin();
    let total: f64 = pieces.iter().map(|r| volume(d.body(*r).unwrap())).sum();
    assert!((total - 10.0 * (600.0 - strip)).abs() < TOL, "{total}");
    // Ein Stück bleibt der alte Körper, das andere ist ein eigener mit eigener Kennung.
    let keys: Vec<_> = pieces.iter().map(|r| d.body_key(*r)).collect();
    assert_ne!(keys[0], keys[1]);
    let old = planora_drawing::BodyKey {
        feature: q.0,
        index: 0,
    };
    assert_eq!(d.body_key(first), old);
    let creators: Vec<_> = pieces.iter().map(|r| d.body_creator(*r)).collect();
    assert!(
        creators.contains(&q) && creators.contains(&id),
        "{creators:?}"
    );
    // Wird die Stange länger, behalten beide Stücke ihre Kennung.
    d.update(q, |k| *k = stange(70.0)).unwrap();
    assert_eq!(
        pieces.iter().map(|r| d.body_key(*r)).collect::<Vec<_>>(),
        keys
    );
}

/// Eine Bohrung, die nachträglich vor einem Verbraucher des Körpers steht: Der spätere Bezug
/// folgt dem gebohrten Körper.
#[test]
fn a_hole_inserted_before_a_later_feature_is_carried_along() {
    let (mut d, q, s, ids) = mit_punkten(&[(30.0, 30.0)]);
    let first = BodyRef {
        feature: q,
        index: 0,
    };
    let mv = d
        .add_feature(
            "Verschieben 1",
            FeatureKind::Move {
                body: first,
                delta: DVec3::new(100.0, 0.0, 0.0),
            },
        )
        .unwrap();
    d.set_marker(2).unwrap();
    let mut h = einfach(s, &ids);
    h.extent = HoleExtent::All;
    let id = d
        .add_feature("Bohrung 1", FeatureKind::Hole(Box::new(h)))
        .unwrap();
    d.set_marker(d.features().len()).unwrap();
    assert_eq!(d.index_of(id), Some(2));
    for f in [id, mv] {
        assert_eq!(status(&d, f), FeatureStatus::Ok);
    }
    let bodies: Vec<BodyRef> = d.visible_bodies().iter().map(|v| v.body).collect();
    assert_eq!(bodies.len(), 1);
    assert_eq!(bodies[0].feature, mv);
    assert_volume(
        &d,
        bodies[0],
        144_000.0 - std::f64::consts::PI * 25.0 * 40.0,
    );
    assert_eq!(d.body_creator(bodies[0]), q);
}

/// Kegelige Gewinde (NPT, Rc) sind im Körper glatte Kegel. Fase und Rundung gehen an ihrer Mündung
/// wie an jeder Kegelbohrung; ein Maß, das nicht passt, bekommt eine Meldung.
#[test]
fn the_mouth_of_a_tapered_hole_takes_chamfers_and_fillets() {
    use planora_kernel::{AnalyticKernel, BlendEdge, BlendKind, BlendRequest, Kernel};
    let names = [
        (ThreadStandard::RcTaper, "Rc 1/4"),
        (ThreadStandard::Npt, "1/4 - 18 NPT"),
    ];
    for (standard, name) in names {
        let (mut d, _, s, ids) = mit_punkten(&[(30.0, 30.0)]);
        let mut h = einfach(s, &ids);
        h.tap = HoleTap::tapered(standard, name).unwrap();
        let (_, r) = bohre(&mut d, h);
        let body = d.body(r).unwrap();
        let mouth = body.edges.iter().find(|(_, e)| {
            matches!(&e.curve, planora_kernel::Curve::Circle { frame, .. }
                if (frame.origin.z - 40.0).abs() < 1e-9)
        });
        let edge = mouth.expect("Rand der Mündung").0;
        let blend = |kind: BlendKind| {
            AnalyticKernel::default().blend(
                body,
                &BlendRequest {
                    edges: vec![BlendEdge {
                        edge,
                        first_face: None,
                    }],
                    kind,
                    tangent_chain: true,
                },
            )
        };
        for kind in [
            BlendKind::ChamferEqual { distance: 0.5 },
            BlendKind::Fillet { radius: 0.5 },
        ] {
            let done = blend(kind.clone()).unwrap_or_else(|e| panic!("{name} {kind:?}: {e}"));
            planora_kernel::validate(&done.solid).unwrap();
            let less = volume(body) - volume(&done.solid);
            assert!(less > 0.5 && less < 10.0, "{name} {kind:?}: {less}");
        }
        let error = blend(BlendKind::ChamferEqual { distance: 60.0 }).unwrap_err();
        assert!(!error.to_string().is_empty());
    }
}
