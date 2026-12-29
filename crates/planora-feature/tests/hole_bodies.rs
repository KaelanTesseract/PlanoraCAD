//! Bohrung (TP 11, Task 7): Wahl der Körper, Warnung bei fehlenden Bohrungen, Gewindelänge und
//! kosmetische Gewinde. Der Quader ist 60×60×40 mit einer Ecke im Ursprung, gebohrt wird von oben.

use planora_feature::planes::{AxisRef, PlaneDef, PlaneFeature, StdAxis};
use planora_feature::thread_library::{ThreadLibrary, ThreadStandard};
use planora_feature::*;
use planora_i18n::tr;
use planora_kernel::{Curve, Solid};
use planora_math::{DVec3, Frame, Tolerance};
use planora_mesh::{TessellationOptions, mass_properties, tessellate};
use planora_sketch::model::{PointId, Sketch};

const PI: f64 = std::f64::consts::PI;

fn erster(feature: FeatureId) -> BodyRef {
    BodyRef { feature, index: 0 }
}

fn volumen(d: &Document, r: BodyRef) -> f64 {
    let options = TessellationOptions {
        chord_tolerance: 1e-4,
    };
    let s = d.body(r).expect("Körper fehlt");
    mass_properties(&tessellate(s, &options).unwrap()).volume
}

fn assert_volumen(d: &Document, r: BodyRef, expected: f64) {
    let v = volumen(d, r);
    assert!((v - expected).abs() <= 2.0, "Volumen {v} statt {expected}");
}

fn assert_ok(d: &Document, id: FeatureId) {
    assert_eq!(d.feature(id).unwrap().status, FeatureStatus::Ok);
}

fn fehler(d: &Document, id: FeatureId) -> String {
    match &d.feature(id).unwrap().status {
        FeatureStatus::Error(e) => e.clone(),
        other => panic!("Fehler erwartet, aber {other:?}"),
    }
}

fn warnung(d: &Document, id: FeatureId) -> Option<String> {
    d.feature(id).unwrap().warning().map(str::to_string)
}

fn fehlen(n: usize) -> Option<String> {
    Some(tr!("hole-warning-missing", n = n))
}

fn bleiben(n: usize) -> Option<String> {
    Some(tr!("hole-warning-kept", n = n))
}

fn quader(d: &mut Document, z: f64, height: f64) -> FeatureId {
    d.add_feature(
        "Quader",
        FeatureKind::Box {
            size: DVec3::new(60.0, 60.0, height),
            origin: DVec3::new(0.0, 0.0, z),
        },
    )
    .unwrap()
}

/// Skizze mit freien Punkten auf der Oberseite von `f` in der Höhe `z`.
fn skizze(
    d: &mut Document,
    f: FeatureId,
    z: f64,
    points: &[(f64, f64)],
) -> (FeatureId, Vec<PointId>) {
    let solid = d.body(erster(f)).unwrap();
    let (top, _) = solid
        .faces
        .iter()
        .find(|(id, _)| {
            planora_sketch::plane_of_face(solid, *id).is_some_and(|p| p.z.dot(DVec3::Z) > 0.999)
        })
        .unwrap();
    let face = FaceRef::from_face(solid, top, &Tolerance::default()).unwrap();
    let mut frame = Frame::WORLD;
    frame.origin.z = z;
    let mut sketch = Sketch::new(frame, "Skizze", Tolerance::default());
    let ids = points
        .iter()
        .map(|(x, y)| sketch.add_point(*x, *y).unwrap())
        .collect();
    let s = d
        .add_feature(
            "Skizze 1",
            FeatureKind::Sketch(SketchFeature {
                sketch,
                plane: SketchPlane::OnFace(face),
                copies: vec![],
                formulas: Default::default(),
                text_formulas: Default::default(),
            }),
        )
        .unwrap();
    assert_ok(d, s);
    (s, ids)
}

/// Bohrung Ø 10, Tiefe 25, flach.
fn bohrung(s: FeatureId, ids: &[PointId]) -> HoleFeature {
    HoleFeature {
        placement: HolePlacement::FromSketch(ids.iter().map(|p| (s, *p)).collect()),
        shape: HoleShape::Simple,
        tap: HoleTap::None,
        diameter: 10.0,
        tip_angle: None,
        extent: HoleExtent::Distance(25.0),
        flip: false,
        participants: Participants::Auto,
        kept: Vec::new(),
    }
}

fn bohre(d: &mut Document, h: HoleFeature) -> FeatureId {
    d.add_feature("Bohrung 1", FeatureKind::Hole(Box::new(h)))
        .unwrap()
}

fn loesche_punkt(d: &mut Document, s: FeatureId, p: PointId) {
    d.update(s, |k| {
        if let FeatureKind::Sketch(sf) = k {
            sf.sketch.remove_point(p).unwrap();
        }
    })
    .unwrap();
}

fn blende(d: &mut Document, r: BodyRef, hidden: bool) {
    let key = d.body_key(r);
    let mut v = d.visibility().clone();
    if hidden {
        v.bodies.insert(key);
    } else {
        v.bodies.remove(&key);
    }
    d.set_visibility(v);
}

// --- Körperwahl und Warnungen ---------------------------------------------------------------

/// Zylinder Ø 60, Höhe 40 um die Achse z, mit Skizze auf der Oberseite.
fn zylinder(points: &[(f64, f64)]) -> (Document, FeatureId, Vec<PointId>) {
    let mut d = Document::new();
    let z = d
        .add_feature(
            "Zylinder",
            FeatureKind::Cylinder {
                radius: 30.0,
                height: 40.0,
                origin: DVec3::ZERO,
            },
        )
        .unwrap();
    let (s, ids) = skizze(&mut d, z, 40.0, points);
    (d, s, ids)
}

/// Neun Punkte im Raster 12 mm um die Mitte.
fn raster() -> Vec<(f64, f64)> {
    let steps = [-12.0, 0.0, 12.0];
    steps
        .iter()
        .flat_map(|x| steps.iter().map(move |y| (*x, *y)))
        .collect()
}

#[test]
fn one_tangential_point_of_ten_is_cut_like_the_others() {
    // Von innen genau an der runden Wand, in verschiedener Lage zur Naht.
    for p in [(25.0, 0.0), (-25.0, 0.0), (0.0, 25.0), (24.0, 7.0)] {
        let mut points = raster();
        points.insert(4, p);
        let (mut d, s, ids) = zylinder(&points);
        let id = bohre(&mut d, bohrung(s, &ids));
        assert_ok(&d, id);
        assert_eq!(warnung(&d, id), None, "{p:?}");
        assert_volumen(&d, erster(id), PI * 900.0 * 40.0 - 10.0 * PI * 25.0 * 25.0);
    }
}

#[test]
fn a_point_outside_that_only_grazes_the_wall_lies_beside_the_body() {
    let mut points = raster();
    points.push((35.0, 0.0));
    let (mut d, s, ids) = zylinder(&points);
    let id = bohre(&mut d, bohrung(s, &ids));
    assert_ok(&d, id);
    assert_eq!(warnung(&d, id), None);
    assert_volumen(&d, erster(id), PI * 900.0 * 40.0 - 9.0 * PI * 25.0 * 25.0);
}

/// Zylinder unter dem Quader, den die Bohrung Ø 10 bei (50, 30) fast ganz ausfüllt und dabei von innen
/// berührt: Es bliebe eine Sichel, höchstens 0,02 mm dick. Die schneidet der Kernel nicht.
fn sichel(d: &mut Document) -> FeatureId {
    let kind = FeatureKind::Cylinder {
        radius: 5.01,
        height: 40.0,
        origin: DVec3::new(49.99, 30.0, -40.0),
    };
    d.add_feature("Zylinder", kind).unwrap()
}

fn sichel_unter_quader() -> (Document, HoleFeature, FeatureId) {
    let mut d = Document::new();
    let q = quader(&mut d, 0.0, 40.0);
    let z = sichel(&mut d);
    let (s, ids) = skizze(&mut d, q, 40.0, &[(50.0, 30.0)]);
    let mut h = bohrung(s, &ids);
    h.extent = HoleExtent::All;
    (d, h, z)
}

#[test]
fn only_tangential_points_are_an_error() {
    let (mut d, h, z) = sichel_unter_quader();
    let mut only = h;
    only.participants = Participants::Fixed(vec![erster(z)]);
    let id = bohre(&mut d, only);
    let e = fehler(&d, id);
    let reason = tr!("hole-error-not-cut", cause = "");
    assert!(e.contains(reason.trim()), "{e}");
    assert!(!e.contains(&tr!("extrude-no-target")), "{e}");
}

#[test]
fn a_hole_that_cuts_one_body_and_touches_another_is_not_missing() {
    let mut d = Document::new();
    let q = quader(&mut d, 0.0, 40.0);
    // Zylinder neben dem Quader; die Bohrung am Rand berührt ihn von außen.
    d.add_feature(
        "Zylinder",
        FeatureKind::Cylinder {
            radius: 5.0,
            height: 40.0,
            origin: DVec3::new(66.0, 30.0, 0.0),
        },
    )
    .unwrap();
    let (s, ids) = skizze(&mut d, q, 40.0, &[(56.0, 30.0)]);
    let id = bohre(&mut d, bohrung(s, &ids));
    assert_ok(&d, id);
    assert_eq!(warnung(&d, id), None);
}

#[test]
fn a_body_the_kernel_cannot_cut_is_never_skipped_silently() {
    let (mut d, h, z) = sichel_unter_quader();
    let q = d.features()[0].id;
    let id = bohre(&mut d, h);
    assert_ok(&d, id);
    assert_eq!(d.consumed_by(id), vec![erster(q)]);
    // Sie fehlt nur dort, nicht ganz.
    assert_eq!(warnung(&d, id), Some(tr!("hole-warning-partial", n = 1)));
    assert_volumen(&d, erster(z), PI * 5.01 * 5.01 * 40.0);

    // Als fester Beteiligter gilt er nicht zusätzlich als „nicht berührt“.
    d.update(id, |k| {
        if let FeatureKind::Hole(h) = k {
            h.participants = Participants::Fixed(vec![erster(q), erster(z)]);
        }
    })
    .unwrap();
    assert_ok(&d, id);
    assert_eq!(warnung(&d, id), Some(tr!("hole-warning-partial", n = 1)));
}

#[test]
fn a_hidden_body_that_cannot_be_cut_is_left_out_of_auto() {
    let mut d = Document::new();
    let q = quader(&mut d, 0.0, 40.0);
    let z = d
        .add_feature(
            "Zylinder",
            FeatureKind::Cylinder {
                radius: 25.0,
                height: 40.0,
                origin: DVec3::new(30.0, 30.0, -40.0),
            },
        )
        .unwrap();
    let (s, ids) = skizze(&mut d, q, 40.0, &[(50.0, 30.0)]);
    let mut h = bohrung(s, &ids);
    h.extent = HoleExtent::All;
    assert_eq!(default_participants(&d, &h, None), Participants::Auto);
    blende(&mut d, erster(z), true);
    h.participants = default_participants(&d, &h, None);
    assert_eq!(h.participants, Participants::Fixed(vec![erster(q)]));
    let id = bohre(&mut d, h);
    assert_eq!(warnung(&d, id), None);
}

#[test]
fn a_hidden_body_stays_whole_even_after_showing_it() {
    let mut d = Document::new();
    let under = quader(&mut d, -10.0, 10.0);
    let q = quader(&mut d, 0.0, 40.0);
    let (s, ids) = skizze(&mut d, q, 40.0, &[(30.0, 30.0)]);
    let mut h = bohrung(s, &ids);
    h.extent = HoleExtent::All;
    assert_eq!(default_participants(&d, &h, None), Participants::Auto);

    blende(&mut d, erster(under), true);
    h.participants = default_participants(&d, &h, None);
    assert_eq!(h.participants, Participants::Fixed(vec![erster(q)]));
    let id = bohre(&mut d, h.clone());
    assert_ok(&d, id);
    assert_volumen(&d, erster(under), 36_000.0);

    blende(&mut d, erster(under), false);
    d.recompute();
    assert_ok(&d, id);
    assert_eq!(d.consumed_by(id), vec![erster(q)]);
    assert_volumen(&d, erster(under), 36_000.0);
    // Beim Bearbeiten zählt der Stand vor der Bohrung, nicht ihre bisherige Liste.
    assert_eq!(default_participants(&d, &h, Some(id)), Participants::Auto);
}

#[test]
fn an_untouched_hidden_body_keeps_auto_and_isolation_counts_as_hidden() {
    let mut d = Document::new();
    let under = quader(&mut d, -10.0, 10.0);
    let q = quader(&mut d, 0.0, 40.0);
    let (s, ids) = skizze(&mut d, q, 40.0, &[(30.0, 30.0)]);
    let mut h = bohrung(s, &ids);
    blende(&mut d, erster(under), true);
    // Tiefe 25 erreicht den ausgeblendeten Körper nicht.
    assert_eq!(default_participants(&d, &h, None), Participants::Auto);

    blende(&mut d, erster(under), false);
    h.extent = HoleExtent::All;
    let mut v = d.visibility().clone();
    v.isolation = Some(Isolation {
        isolated: [d.body_key(erster(q))].into(),
        hidden_bodies: [d.body_key(erster(under))].into(),
        ..Isolation::default()
    });
    d.set_visibility(v);
    assert_eq!(
        default_participants(&d, &h, None),
        Participants::Fixed(vec![erster(q)])
    );
}

#[test]
fn two_overlapping_visible_bodies_are_both_cut() {
    let mut d = Document::new();
    let a = quader(&mut d, 0.0, 40.0);
    let b = quader(&mut d, 20.0, 20.0);
    let (s, ids) = skizze(&mut d, a, 40.0, &[(30.0, 30.0)]);
    let h = bohrung(s, &ids);
    assert_eq!(default_participants(&d, &h, None), Participants::Auto);
    let id = bohre(&mut d, h);
    assert_ok(&d, id);
    assert_eq!(d.consumed_by(id), vec![erster(a), erster(b)]);
    assert_volumen(&d, erster(id), 144_000.0 - PI * 25.0 * 25.0);
    let second = BodyRef {
        feature: id,
        index: 1,
    };
    assert_volumen(&d, second, 72_000.0 - PI * 25.0 * 20.0);
}

#[test]
fn a_deleted_point_keeps_its_hole() {
    let mut d = Document::new();
    let q = quader(&mut d, 0.0, 40.0);
    let (s, ids) = skizze(&mut d, q, 40.0, &[(15.0, 15.0), (45.0, 15.0), (30.0, 45.0)]);
    let id = bohre(&mut d, bohrung(s, &ids));
    let body = d.body(erster(id)).unwrap();
    // Oberer Rand der dritten Bohrung.
    let (rim, _) = body
        .edges
        .iter()
        .find(|(_, e)| {
            matches!(&e.curve, Curve::Circle { frame, .. }
                if frame.origin.distance(DVec3::new(30.0, 45.0, 40.0)) < 1e-6)
        })
        .unwrap();
    let rim = EdgeRef::from_edge(body, rim, &Tolerance::default()).unwrap();
    let fillet = d
        .add_feature(
            "Rundung 1",
            FeatureKind::Verrunden {
                body: erster(id),
                edges: vec![rim],
                art: BlendArt::Rundung { radius: 1.0 },
                tangentenkette: true,
            },
        )
        .unwrap();
    assert_ok(&d, fillet);
    let before = volumen(&d, erster(fillet));

    loesche_punkt(&mut d, s, ids[0]);
    assert_ok(&d, id);
    assert_eq!(warnung(&d, id), bleiben(1));
    assert_volumen(&d, erster(id), 144_000.0 - 3.0 * PI * 25.0 * 25.0);
    assert_ok(&d, fillet);
    assert_volumen(&d, erster(fillet), before);

    // Sie bleibt auch, wenn die Skizze sich danach weiter ändert, und wenn kein Punkt übrig ist.
    loesche_punkt(&mut d, s, ids[1]);
    assert_eq!(warnung(&d, id), bleiben(2));
    loesche_punkt(&mut d, s, ids[2]);
    assert_eq!(warnung(&d, id), bleiben(3));
    assert_volumen(&d, erster(fillet), before);
    d.check_invariants().unwrap();
}

/// Ohne gemerkte Lage (Dateien von früher) fehlt die Bohrung wie bisher.
#[test]
fn a_deleted_point_without_a_kept_place_drops_only_its_hole() {
    let mut d = Document::new();
    let q = quader(&mut d, 0.0, 40.0);
    let (s, ids) = skizze(&mut d, q, 40.0, &[(15.0, 15.0), (45.0, 15.0)]);
    let id = bohre(&mut d, bohrung(s, &ids));
    let vergiss = |d: &mut Document| {
        d.update(id, |k| {
            if let FeatureKind::Hole(h) = k {
                h.kept.clear();
            }
        })
        .unwrap();
    };
    loesche_punkt(&mut d, s, ids[0]);
    vergiss(&mut d);
    assert_eq!(warnung(&d, id), fehlen(1));
    assert_volumen(&d, erster(id), 144_000.0 - PI * 25.0 * 25.0);
    loesche_punkt(&mut d, s, ids[1]);
    vergiss(&mut d);
    assert!(fehler(&d, id).contains(&tr!("feature-plane-point-missing")));
}

#[test]
fn deleted_and_tangential_points_are_summed() {
    // Die eine lässt sich nicht schneiden, der anderen fehlt der Punkt: Sie bleibt stehen.
    let mut d = Document::new();
    let q = quader(&mut d, 0.0, 40.0);
    let kind = FeatureKind::Cylinder {
        radius: 20.0,
        height: 10.0,
        origin: DVec3::new(22.0, 30.0, -10.0),
    };
    let under = d.add_feature("Zylinder", kind).unwrap();
    let z = sichel(&mut d);
    let (s, ids) = skizze(&mut d, q, 40.0, &[(15.0, 30.0), (30.0, 30.0), (50.0, 30.0)]);
    let mut h = bohrung(s, &ids);
    h.extent = HoleExtent::All;
    h.participants = Participants::Fixed(vec![erster(under), erster(z)]);
    let id = bohre(&mut d, h);
    loesche_punkt(&mut d, s, ids[1]);
    assert_ok(&d, id);
    assert_eq!(
        warnung(&d, id),
        Some([fehlen(1), bleiben(1)].map(Option::unwrap).join("; "))
    );
}

// --- Gewindelänge ---------------------------------------------------------------------------

fn m10(range: Option<(f64, f64)>) -> HoleTap {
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
        range: range.map(|(length, offset)| ThreadRange { length, offset }),
        modeled: false,
    }
}

const SENKUNG: HoleShape = HoleShape::Counterbore {
    diameter: 18.0,
    depth: 6.0,
};

/// Quader 60×60×40, eine Bohrung in der Mitte mit den Änderungen aus `edit`.
fn mitte(edit: impl FnOnce(&mut HoleFeature)) -> (Document, FeatureId) {
    let mut d = Document::new();
    let q = quader(&mut d, 0.0, 40.0);
    let (s, ids) = skizze(&mut d, q, 40.0, &[(30.0, 30.0)]);
    let mut h = bohrung(s, &ids);
    edit(&mut h);
    let id = bohre(&mut d, h);
    (d, id)
}

fn bereich(shape: HoleShape, extent: HoleExtent, range: Option<(f64, f64)>) -> (f64, f64) {
    let (d, id) = mitte(|h| {
        h.shape = shape;
        h.extent = extent;
        h.tap = m10(range);
    });
    assert_ok(&d, id);
    let all = cosmetic_threads(&d);
    assert_eq!(all.len(), 1);
    (all[0].start, all[0].end)
}

fn assert_bereich(got: (f64, f64), expected: (f64, f64)) {
    assert!(
        (got.0 - expected.0).abs() < 1e-6 && (got.1 - expected.1).abs() < 1e-6,
        "{got:?} statt {expected:?}"
    );
}

#[test]
fn length_counts_from_the_plane_and_offset_from_the_sink_floor() {
    let d25 = || HoleExtent::Distance(25.0);
    let r = Some((15.0, 5.0));
    assert_bereich(bereich(HoleShape::Simple, d25(), r), (5.0, 15.0));
    assert_bereich(bereich(SENKUNG, d25(), r), (11.0, 15.0));
}

#[test]
fn full_length_runs_from_the_sink_floor_to_the_shoulder() {
    let d25 = || HoleExtent::Distance(25.0);
    assert_bereich(bereich(HoleShape::Simple, d25(), None), (0.0, 25.0));
    assert_bereich(bereich(SENKUNG, d25(), None), (6.0, 25.0));
    assert_bereich(bereich(SENKUNG, HoleExtent::All, None), (6.0, 40.0));
}

#[test]
fn a_thread_longer_than_the_hole_is_an_error() {
    let zu_lang = |extent: HoleExtent, length: f64| {
        let (d, id) = mitte(|h| {
            h.extent = extent;
            h.tap = m10(Some((length, 0.0)));
        });
        assert!(cosmetic_threads(&d).is_empty());
        fehler(&d, id)
    };
    let expected = tr!("hole-error-thread-length");
    assert!(zu_lang(HoleExtent::Distance(25.0), 40.0).contains(&expected));
    assert!(zu_lang(HoleExtent::All, 41.0).contains(&expected));
    assert_bereich(
        bereich(HoleShape::Simple, HoleExtent::All, Some((40.0, 0.0))),
        (0.0, 40.0),
    );
    // Bis zur XY-Ebene (Boden): Tiefe 40.
    let bis = || HoleExtent::To {
        target: HoleTarget::Base(planes::PlaneBase::Standard(StandardPlane::XY)),
    };
    assert!(zu_lang(bis(), 41.0).contains(&expected));
    assert_bereich(
        bereich(HoleShape::Simple, bis(), Some((30.0, 0.0))),
        (0.0, 30.0),
    );
}

#[test]
fn only_bodies_the_hole_cuts_count_for_all() {
    // Ein Körper weit unten neben der Bohrung verlängert das Gewinde nicht.
    let mut d = Document::new();
    let q = quader(&mut d, 0.0, 40.0);
    d.add_feature(
        "Abseits",
        FeatureKind::Box {
            size: DVec3::new(10.0, 10.0, 10.0),
            origin: DVec3::new(200.0, 0.0, -100.0),
        },
    )
    .unwrap();
    let (s, ids) = skizze(&mut d, q, 40.0, &[(30.0, 30.0)]);
    let mut h = bohrung(s, &ids);
    h.extent = HoleExtent::All;
    h.tap = m10(None);
    let id = bohre(&mut d, h);
    assert_ok(&d, id);
    let all = cosmetic_threads(&d);
    assert_eq!(all.len(), 1);
    assert_bereich((all[0].start, all[0].end), (0.0, 40.0));
}

/// Bohrt M10 „Alle“ am ersten Punkt von `s`; ohne `range` volle Länge.
fn alle_mit_gewinde(
    d: &mut Document,
    s: FeatureId,
    ids: &[PointId],
    range: Option<(f64, f64)>,
) -> FeatureId {
    let mut h = bohrung(s, ids);
    h.extent = HoleExtent::All;
    h.tap = m10(range);
    bohre(d, h)
}

#[test]
fn all_ends_at_the_last_exit_of_the_hole_not_at_the_far_end_of_the_body() {
    // Winkel: Flansch 10 dick, Schenkel 60 hoch neben der Bohrung.
    let winkel = |range| {
        let mut d = Document::new();
        let flansch = quader(&mut d, 30.0, 10.0);
        let schenkel = d
            .add_feature(
                "Schenkel",
                FeatureKind::Box {
                    size: DVec3::new(10.0, 60.0, 60.0),
                    origin: DVec3::new(0.0, 0.0, -20.0),
                },
            )
            .unwrap();
        let w = d
            .add_feature(
                "Winkel",
                FeatureKind::Boolean {
                    target: erster(flansch),
                    tool: erster(schenkel),
                    op: planora_kernel::BoolOp::Union,
                },
            )
            .unwrap();
        let (s, ids) = skizze(&mut d, w, 40.0, &[(40.0, 30.0)]);
        let id = alle_mit_gewinde(&mut d, s, &ids, range);
        (d, id)
    };
    let (d, id) = winkel(None);
    assert_ok(&d, id);
    let all = cosmetic_threads(&d);
    assert_eq!(all.len(), 1);
    assert_bereich((all[0].start, all[0].end), (0.0, 10.0));
    let (d, id) = winkel(Some((10.0, 0.0)));
    assert_ok(&d, id);
    let (d, id) = winkel(Some((11.0, 0.0)));
    assert!(fehler(&d, id).contains(&tr!("hole-error-thread-length")));
}

#[test]
fn all_from_a_tilted_plane_ends_at_the_lowest_point_of_the_exit() {
    let schraeg = |range| {
        let mut d = Document::new();
        quader(&mut d, 0.0, 40.0);
        let p = d
            .add_feature(
                "Ebene 1",
                FeatureKind::Plane(PlaneFeature::new(PlaneDef::Angle {
                    axis: AxisRef::Standard(StdAxis::X),
                    angle: 30.0,
                })),
            )
            .unwrap();
        let mut sketch = Sketch::new(Frame::WORLD, "Skizze", Tolerance::default());
        let at = sketch.add_point(30.0, 30.0).unwrap();
        let s = d
            .add_feature(
                "Skizze 1",
                FeatureKind::Sketch(SketchFeature {
                    sketch,
                    plane: SketchPlane::OnPlane(p),
                    copies: vec![],
                    formulas: Default::default(),
                    text_formulas: Default::default(),
                }),
            )
            .unwrap();
        assert_ok(&d, s);
        let id = alle_mit_gewinde(&mut d, s, &[at], range);
        (d, id)
    };
    let (d, id) = schraeg(None);
    assert_ok(&d, id);
    let [t] = cosmetic_threads(&d)[..] else {
        panic!("ein Gewinde erwartet");
    };
    // Der Austritt liegt im Boden z = 0; die Wand reicht um r·tan über die Achse hinaus.
    assert!(t.dir.z < 0.0 && t.origin.z > 0.0, "{t:?}");
    let HoleTap::Tapped { thread, .. } = m10(None) else {
        unreachable!()
    };
    let tan = (1.0 - t.dir.z * t.dir.z).sqrt() / -t.dir.z;
    let exit = t.origin.z / -t.dir.z + thread.dims.minor / 2.0 * tan;
    assert_bereich((t.start, t.end), (0.0, exit));
    let (d, id) = schraeg(Some((exit - 0.01, 0.0)));
    assert_ok(&d, id);
    let (d, id) = schraeg(Some((exit + 0.01, 0.0)));
    assert!(fehler(&d, id).contains(&tr!("hole-error-thread-length")));
}

#[test]
fn stacked_bodies_share_the_thread_at_their_border() {
    let stapel = |tap: HoleTap| {
        let mut d = Document::new();
        quader(&mut d, -10.0, 10.0);
        let q = quader(&mut d, 0.0, 40.0);
        let (s, ids) = skizze(&mut d, q, 40.0, &[(30.0, 30.0)]);
        let mut h = bohrung(s, &ids);
        h.extent = HoleExtent::All;
        h.tap = tap;
        let id = bohre(&mut d, h);
        assert_ok(&d, id);
        let mut all = cosmetic_threads(&d);
        all.sort_by(|a, b| a.start.total_cmp(&b.start));
        all
    };
    let bereiche = |range| -> Vec<(f64, f64)> {
        stapel(m10(range))
            .iter()
            .map(|t| (t.start, t.end))
            .collect()
    };
    let full = bereiche(None);
    assert_eq!(full.len(), 2);
    assert_bereich(full[0], (0.0, 40.0));
    assert_bereich(full[1], (40.0, 50.0));
    let part = bereiche(Some((45.0, 5.0)));
    assert_eq!(part.len(), 2);
    assert_bereich(part[0], (5.0, 40.0));
    assert_bereich(part[1], (40.0, 45.0));
    let upper = bereiche(Some((30.0, 0.0)));
    assert_eq!(upper.len(), 1);
    assert_bereich(upper[0], (0.0, 30.0));
}

#[test]
fn a_tapered_thread_keeps_its_cone_across_a_border() {
    // Oben 5 mm, darunter 40 mm: Der Kegel läuft über die Grenze.
    let mut d = Document::new();
    quader(&mut d, 0.0, 40.0);
    let q = quader(&mut d, 40.0, 5.0);
    let (s, ids) = skizze(&mut d, q, 45.0, &[(30.0, 30.0)]);
    let mut h = bohrung(s, &ids);
    h.tap = HoleTap::tapered(ThreadStandard::RcTaper, "Rc 1/4").unwrap();
    let id = bohre(&mut d, h);
    assert_ok(&d, id);
    let mut all = cosmetic_threads(&d);
    all.sort_by(|a, b| a.start.total_cmp(&b.start));
    let [a, b] = all[..] else {
        panic!("zwei Gewinde erwartet");
    };
    assert_bereich((a.start, a.end), (0.0, 5.0));
    assert!((b.start - 5.0).abs() < 1e-6 && b.end > 5.0);
    // Kegel 1:16 auf den Durchmesser.
    assert!((a.radius - b.radius - 5.0 / 32.0).abs() < 1e-9);
}

#[test]
fn an_offset_that_leaves_no_thread_is_an_error() {
    let text = |shape: HoleShape, range: (f64, f64)| {
        let (d, id) = mitte(|h| {
            h.shape = shape;
            h.tap = m10(Some(range));
        });
        fehler(&d, id)
    };
    let expected = tr!("hole-error-thread-offset");
    for (shape, range) in [
        (HoleShape::Simple, (15.0, 15.0)),
        (HoleShape::Simple, (15.0, 20.0)),
        (HoleShape::Simple, (15.0, -1.0)),
        (HoleShape::Simple, (0.0, 0.0)),
        // Beginn 6 + 5 = 11 unter der Ebene.
        (SENKUNG, (10.0, 5.0)),
    ] {
        assert!(
            text(shape, range).contains(&expected),
            "{shape:?} {range:?}"
        );
    }
}

// --- Kosmetische Gewinde --------------------------------------------------------------------

#[test]
fn a_cosmetic_thread_lies_on_the_wall_of_the_hole() {
    let (d, id) = mitte(|h| h.tap = m10(Some((15.0, 5.0))));
    let [t] = cosmetic_threads(&d)[..] else {
        panic!("ein Gewinde erwartet");
    };
    let dims = ThreadSpec::from_library(
        &ThreadLibrary::default(),
        ThreadStandard::IsoMetric,
        "M10x1.5",
        "6H",
        true,
        false,
    )
    .unwrap()
    .dims;
    assert_eq!((t.feature, t.body), (id, erster(id)));
    assert!(t.origin.distance(DVec3::new(30.0, 30.0, 40.0)) < 1e-9);
    assert!(t.dir.distance(-DVec3::Z) < 1e-9);
    assert_eq!((t.radius, t.pitch), (dims.minor / 2.0, 1.5));
    assert_eq!((t.half_angle, t.right_handed), (0.0, false));
}

#[test]
fn a_tapered_thread_runs_over_its_useful_length_at_most_to_the_shoulder() {
    let tap = HoleTap::tapered(ThreadStandard::RcTaper, "Rc 1/4").unwrap();
    let HoleTap::Tapered { dims, .. } = tap.clone() else {
        panic!("kegelig erwartet");
    };
    let gewinde = |shape: HoleShape, depth: f64| {
        let (d, id) = mitte(|h| {
            h.tap = tap.clone();
            h.shape = shape;
            h.extent = HoleExtent::Distance(depth);
        });
        assert_ok(&d, id);
        let [t] = cosmetic_threads(&d)[..] else {
            panic!("ein Gewinde erwartet");
        };
        t
    };
    let t = gewinde(HoleShape::Simple, 25.0);
    assert_bereich((t.start, t.end), (0.0, dims.useful_length));
    assert_eq!((t.half_angle, t.pitch), (dims.half_angle, dims.pitch));
    assert!(t.right_handed);
    // Radius der Wand am Beginn: Kernloch am Ende der nutzbaren Länge, Kegel 1:16.
    let wall = dims.drill / 2.0 + dims.useful_length / 32.0;
    assert!((t.radius - wall).abs() < 1e-9, "{}", t.radius);

    let sunk = gewinde(
        HoleShape::Counterbore {
            diameter: 20.0,
            depth: 6.0,
        },
        25.0,
    );
    assert_bereich((sunk.start, sunk.end), (6.0, 6.0 + dims.useful_length));
    assert!((sunk.radius - t.radius).abs() < 1e-9);
    let short = gewinde(HoleShape::Simple, 8.0);
    assert_bereich((short.start, short.end), (0.0, 8.0));
    assert!((short.radius - t.radius).abs() < 1e-9);
}

#[test]
fn one_thread_per_hole_and_body() {
    let mut d = Document::new();
    let a = quader(&mut d, 0.0, 40.0);
    quader(&mut d, 20.0, 20.0);
    let (s, ids) = skizze(
        &mut d,
        a,
        40.0,
        &[(15.0, 30.0), (45.0, 30.0), (100.0, 30.0)],
    );
    let mut h = bohrung(s, &ids);
    h.tap = m10(None);
    let id = bohre(&mut d, h);
    assert_ok(&d, id);
    let got: Vec<(f64, usize)> = cosmetic_threads(&d)
        .iter()
        .map(|t| (t.origin.x.round(), t.body.index))
        .collect();
    assert_eq!(got, vec![(15.0, 0), (15.0, 1), (45.0, 0), (45.0, 1)]);
}

#[test]
fn a_suppressed_or_plain_hole_has_no_thread() {
    let (mut d, id) = mitte(|h| h.tap = m10(None));
    assert_eq!(cosmetic_threads(&d).len(), 1);
    d.set_suppressed(id, true).unwrap();
    assert!(cosmetic_threads(&d).is_empty());
    let (d, _) = mitte(|_| {});
    assert!(cosmetic_threads(&d).is_empty());
}

#[test]
fn the_thread_follows_its_wall_into_later_bodies() {
    let (mut d, id) = mitte(|h| h.tap = m10(None));
    let moved = d
        .add_feature(
            "Verschieben",
            FeatureKind::Move {
                body: erster(id),
                delta: DVec3::new(100.0, 0.0, 7.0),
            },
        )
        .unwrap();
    assert_ok(&d, moved);
    let [t] = cosmetic_threads(&d)[..] else {
        panic!("ein Gewinde erwartet");
    };
    assert_eq!((t.feature, t.body), (id, erster(moved)));
    let origin = t.placed.transform_point3(t.origin);
    assert!(origin.distance(DVec3::new(130.0, 30.0, 47.0)) < 1e-9);
    assert_bereich((t.start, t.end), (0.0, 25.0));
}

/// Die Wand in der Mitte des Quaders `s`: gibt es dort einen Kreis?
fn hat_kreis(s: &Solid) -> bool {
    s.edges
        .iter()
        .any(|(_, e)| matches!(&e.curve, Curve::Circle { .. }))
}

#[test]
fn a_wall_cut_away_later_takes_its_thread_along() {
    let (mut d, id) = mitte(|h| h.tap = m10(None));
    let tool = d
        .add_feature(
            "Fräser",
            FeatureKind::Box {
                size: DVec3::new(20.0, 20.0, 40.0),
                origin: DVec3::new(20.0, 20.0, 10.0),
            },
        )
        .unwrap();
    let cut = d
        .add_feature(
            "Ausschneiden",
            FeatureKind::Boolean {
                target: erster(id),
                tool: erster(tool),
                op: planora_kernel::BoolOp::Difference,
            },
        )
        .unwrap();
    assert_ok(&d, cut);
    assert!(!hat_kreis(d.body(erster(cut)).unwrap()));
    assert!(cosmetic_threads(&d).is_empty());
}

// --- Überschneidungen (Spec §11) --------------------------------------------------------------

type Aenderung = Box<dyn Fn(&mut HoleFeature)>;

/// Die Formen, mit denen sich Bohrungen überdecken können, mit ihrem Namen für die Meldung.
fn formen() -> Vec<(&'static str, Aenderung)> {
    vec![
        ("flach", Box::new(|_| {})),
        ("Spitze", Box::new(|h| h.tip_angle = Some(118.0))),
        ("Alle", Box::new(|h| h.extent = HoleExtent::All)),
        (
            "zylindrische Senkung",
            Box::new(|h| {
                h.shape = SENKUNG;
                h.tip_angle = Some(118.0);
            }),
        ),
        (
            "konische Senkung",
            Box::new(|h| {
                h.shape = HoleShape::Countersink {
                    diameter: 18.0,
                    angle: 90.0,
                };
                h.tip_angle = Some(118.0);
            }),
        ),
        ("Gewinde", Box::new(|h| h.tap = m10(None))),
    ]
}

/// Quader 60×60×40 mit einer Bohrung je Punkt aus `points`, dazu die Änderungen aus `edit`.
fn platte(points: &[(f64, f64)], edit: &dyn Fn(&mut HoleFeature)) -> (Document, FeatureId) {
    let mut d = Document::new();
    let q = quader(&mut d, 0.0, 40.0);
    let (s, ids) = skizze(&mut d, q, 40.0, points);
    assert_eq!(ids.len(), points.len());
    let mut h = bohrung(s, &ids);
    edit(&mut h);
    let id = bohre(&mut d, h);
    (d, id)
}

/// Zwei Skizzenpunkte an derselben Stelle bohren ein Loch, ohne Fehler und ohne Warnung.
#[test]
fn coincident_points_drill_one_hole() {
    for (name, edit) in formen() {
        let (one, a) = platte(&[(30.0, 30.0)], &*edit);
        let (two, b) = platte(&[(30.0, 30.0), (30.0, 30.0)], &*edit);
        assert_eq!(two.feature(b).unwrap().status, FeatureStatus::Ok, "{name}");
        assert_eq!(warnung(&two, b), None, "{name}");
        assert_volumen(&two, erster(b), volumen(&one, erster(a)));
        // Auch neben einem weiteren Punkt.
        let (three, c) = platte(&[(30.0, 30.0), (12.0, 12.0), (30.0, 30.0)], &*edit);
        assert_eq!(
            three.feature(c).unwrap().status,
            FeatureStatus::Ok,
            "{name}"
        );
        assert_eq!(warnung(&three, c), None, "{name}");
        let removed = 60.0 * 60.0 * 40.0 - volumen(&one, erster(a));
        assert_volumen(&three, erster(c), 60.0 * 60.0 * 40.0 - 2.0 * removed);
    }
}

/// Zwei Bohrungen, die sich überschneiden: nacheinander abgezogen.
#[test]
fn overlapping_holes_are_cut_one_after_the_other() {
    for (name, edit) in formen() {
        let (d, id) = platte(&[(27.0, 30.0), (33.0, 30.0)], &*edit);
        assert_eq!(d.feature(id).unwrap().status, FeatureStatus::Ok, "{name}");
        assert_eq!(warnung(&d, id), None, "{name}");
    }
    let (d, id) = platte(&[(27.0, 30.0), (33.0, 30.0)], &|_| {});
    // Zwei Kreise mit r = 5 im Abstand 6 ohne ihre Linse.
    let lens = 50.0 * (0.6_f64).acos() - 3.0 * (100.0_f64 - 36.0).sqrt();
    let area = 2.0 * PI * 25.0 - lens;
    assert_volumen(&d, erster(id), 144_000.0 - area * 25.0);
}

/// Zwei Bohrungen auf derselben Achse aus zwei Features: enger und tiefer, weiter und flacher,
/// gleich weit und tiefer.
#[test]
fn coaxial_holes_of_two_features_work() {
    for (diameter, depth, extra) in [
        (6.0, 35.0, PI * 9.0 * 10.0),
        (16.0, 12.0, PI * (64.0 - 25.0) * 12.0),
        (10.0, 35.0, PI * 25.0 * 10.0),
    ] {
        let mut d = Document::new();
        let q = quader(&mut d, 0.0, 40.0);
        let (s, ids) = skizze(&mut d, q, 40.0, &[(30.0, 30.0)]);
        let first = bohre(&mut d, bohrung(s, &ids));
        assert_ok(&d, first);
        let mut h = bohrung(s, &ids);
        h.diameter = diameter;
        h.extent = HoleExtent::Distance(depth);
        let second = bohre(&mut d, h);
        assert_ok(&d, second);
        assert_eq!(warnung(&d, second), None, "Ø {diameter}");
        let left = 144_000.0 - PI * 25.0 * 25.0 - extra;
        assert_volumen(&d, erster(second), left);
    }
}

/// Reicht eine Bohrung nach dem Bearbeiten in einen weiteren Körper, folgt ein späterer Schritt
/// dessen Platz, auch wenn der Körper dabei zerfällt; kürzer gestellt hängt er wieder am Körper
/// selbst. Je ein Rückgängig-Schritt (`Document::recompute_and_rewire`, gemeinsam mit Extrusion,
/// Drehung und Schale).
#[test]
fn a_body_reached_by_editing_the_hole_keeps_its_later_move() {
    // Getroffene Fläche der Leiste: Kreis Ø 10 im Streifen |y| ≤ 4.
    let cut = 2.0 * (4.0 * 3.0 + 25.0 * 0.8_f64.asin());
    let half = (60.0 * 8.0 - cut) * 10.0 / 2.0;
    for fixed in [false, true] {
        let mut d = Document::new();
        let a = quader(&mut d, 0.0, 40.0);
        // Leiste unter dem Quader, schmaler als das Loch: Es teilt sie in zwei Stücke.
        let b = d
            .add_feature(
                "Leiste",
                FeatureKind::Box {
                    size: DVec3::new(60.0, 8.0, 10.0),
                    origin: DVec3::new(0.0, 26.0, -20.0),
                },
            )
            .unwrap();
        let (s, ids) = skizze(&mut d, a, 40.0, &[(30.0, 30.0)]);
        let mut h = bohrung(s, &ids);
        if fixed {
            h.participants = Participants::Fixed(vec![erster(a)]);
        }
        let id = bohre(&mut d, h.clone());
        let delta = DVec3::new(0.0, 0.0, -100.0);
        let body = erster(b);
        let m = d
            .add_feature("Verschieben 1", FeatureKind::Move { body, delta })
            .unwrap();
        let moved = |d: &Document| match d.feature(m).unwrap().kind {
            FeatureKind::Move { body, .. } => body,
            _ => unreachable!(),
        };
        assert_ok(&d, m);
        let start = d.snapshot();
        let edits = d.model_edit_count();

        let mut long = h.clone();
        long.extent = HoleExtent::All;
        if fixed {
            long.participants = Participants::Fixed(vec![erster(a), erster(b)]);
        }
        d.update(id, |k| *k = FeatureKind::Hole(Box::new(long)))
            .unwrap();
        assert_eq!(d.model_edit_count(), edits + 1, "ein Rückgängig-Schritt");
        assert_ok(&d, id);
        assert_ok(&d, m);
        assert_eq!(
            moved(&d),
            BodyRef {
                feature: id,
                index: 1
            }
        );
        // Ein Stück ist verschoben, das andere bleibt als eigener Körper liegen.
        assert_volumen(&d, erster(m), half);
        assert_eq!(d.visible_bodies().len(), 3);
        d.check_invariants().unwrap();

        let taken = d.snapshot();
        d.restore(start.clone()).unwrap();
        assert_eq!(moved(&d), body);
        d.restore(taken).unwrap();
        assert_ok(&d, m);
        d.update(id, |k| *k = FeatureKind::Hole(Box::new(h.clone())))
            .unwrap();
        assert_ok(&d, m);
        assert_eq!(moved(&d), body);
        assert!(d.snapshot().same_content(&start), "wie vor dem Bearbeiten");
    }
}

/// Übermäßig viele Punkte (etwa aus einer präparierten Datei) meldet der Schritt, statt zu rechnen.
#[test]
fn far_too_many_points_are_refused() {
    let (mut d, s, ids) = zylinder(&raster());
    let id = bohre(&mut d, bohrung(s, &ids));
    assert_ok(&d, id);
    let limit = planora_feature::hole::MAX_HOLE_POINTS;
    for (n, fine) in [(limit, true), (limit + 1, false)] {
        d.update(id, |k| {
            if let FeatureKind::Hole(h) = k {
                h.placement = HolePlacement::FromSketch(vec![(s, ids[0]); n]);
            }
        })
        .unwrap();
        match &d.feature(id).unwrap().status {
            FeatureStatus::Ok => assert!(fine, "{n}"),
            FeatureStatus::Error(e) => {
                assert!(!fine, "{e}");
                assert!(
                    e.contains(&n.to_string()) && e.contains(&limit.to_string()),
                    "{e}"
                );
            }
            other => panic!("{other:?}"),
        }
    }
}

/// T-C11, in Fusion gemessen: Ein Loch, das eine ebene Wand oder ein anderes Loch von innen genau
/// berührt, ist erlaubt; das Volumen ist das der einfachen Rechnung, ohne Meldung.
#[test]
fn a_hole_touching_a_flat_wall_or_another_hole_is_cut() {
    for points in [
        &[(5.0, 20.0)][..],
        &[(20.0, 5.0)],
        &[(55.0, 30.0)],
        &[(4.999, 20.0)],
        &[(20.0, 30.0), (30.0, 30.0)],
    ] {
        let mut d = Document::new();
        let q = quader(&mut d, 0.0, 10.0);
        let (s, ids) = skizze(&mut d, q, 10.0, points);
        let id = bohre(&mut d, bohrung(s, &ids));
        assert_ok(&d, id);
        assert_eq!(warnung(&d, id), None, "{points:?}");
        let count = points.len() as f64;
        assert_volumen(&d, erster(id), 36_000.0 - count * PI * 250.0);
    }
}

/// T-C11: Ebenso an einer runden Außenwand, gleich wo ihre Naht liegt (Fusion: Zylinder r 10, Loch
/// r 5 → 2356,194).
#[test]
fn a_hole_touching_a_round_wall_is_cut() {
    let mut bad = Vec::new();
    for p in [
        (25.0, 0.0),
        (-25.0, 0.0),
        (0.0, 25.0),
        (15.0, 20.0),
        (17.5, 17.853571071357127),
    ] {
        let (mut d, s, ids) = zylinder(&[p]);
        let id = bohre(&mut d, bohrung(s, &ids));
        let want = PI * 900.0 * 40.0 - PI * 25.0 * 25.0;
        let status = d.feature(id).unwrap().status.clone();
        let volume = d.body(erster(id)).map(|_| volumen(&d, erster(id)));
        if status != FeatureStatus::Ok
            || warnung(&d, id).is_some()
            || volume.is_none_or(|v| (v - want).abs() > 2.0)
        {
            bad.push(format!(
                "{p:?}: {status:?} {:?} {volume:?}",
                warnung(&d, id)
            ));
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}
