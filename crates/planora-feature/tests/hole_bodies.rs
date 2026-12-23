//! Bohrung (TP 11, Task 7): Wahl der Körper, Warnung bei fehlenden Bohrungen, Gewindelänge und
//! kosmetische Gewinde. Der Quader ist 60×60×40 mit einer Ecke im Ursprung, gebohrt wird von oben.

use planora_feature::thread_library::{ThreadStandard, sizes};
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
fn one_tangential_point_of_ten_is_counted_in_the_warning() {
    // Von innen genau an der runden Wand; je nach Lage zur Naht lehnt der Kernel anders ab.
    for p in [(25.0, 0.0), (-25.0, 0.0), (0.0, 25.0), (15.0, 20.0)] {
        let mut points = raster();
        points.insert(4, p);
        let (mut d, s, ids) = zylinder(&points);
        let id = bohre(&mut d, bohrung(s, &ids));
        assert_ok(&d, id);
        assert_eq!(warnung(&d, id), fehlen(1), "{p:?}");
        assert!(warnung(&d, id).unwrap().contains('1'));
        assert_volumen(&d, erster(id), PI * 900.0 * 40.0 - 9.0 * PI * 25.0 * 25.0);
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

#[test]
fn only_tangential_points_are_an_error() {
    let (mut d, s, ids) = zylinder(&[(25.0, 0.0), (-25.0, 0.0)]);
    let id = bohre(&mut d, bohrung(s, &ids));
    let e = fehler(&d, id);
    assert!(e.contains(&tr!("extrude-no-target")), "{e}");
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
    // Der Quader wird gebohrt, der Zylinder darunter hat seine Wand genau an der Bohrung.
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
    let id = bohre(&mut d, h);
    assert_ok(&d, id);
    assert_eq!(d.consumed_by(id), vec![erster(q)]);
    assert_eq!(warnung(&d, id), fehlen(1));
    assert_volumen(&d, erster(z), PI * 625.0 * 40.0);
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
fn a_deleted_point_drops_only_its_hole() {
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
    assert_eq!(warnung(&d, id), fehlen(1));
    assert_volumen(&d, erster(id), 144_000.0 - 2.0 * PI * 25.0 * 25.0);
    assert_ok(&d, fillet);
    assert_volumen(&d, erster(fillet), before + PI * 25.0 * 25.0);

    loesche_punkt(&mut d, s, ids[1]);
    assert_eq!(warnung(&d, id), fehlen(2));
    loesche_punkt(&mut d, s, ids[2]);
    assert!(fehler(&d, id).contains(&tr!("feature-plane-point-missing")));
}

#[test]
fn deleted_and_tangential_points_are_summed() {
    let (mut d, s, ids) = zylinder(&[(0.0, 0.0), (12.0, 0.0), (0.0, 25.0)]);
    let id = bohre(&mut d, bohrung(s, &ids));
    loesche_punkt(&mut d, s, ids[1]);
    assert_ok(&d, id);
    assert_eq!(warnung(&d, id), fehlen(2));
}

// --- Gewindelänge ---------------------------------------------------------------------------

fn m10(range: Option<(f64, f64)>) -> HoleTap {
    HoleTap::Tapped {
        thread: ThreadSpec::from_library(ThreadStandard::IsoMetric, "M10x1.5", "6H", false)
            .unwrap(),
        range: range.map(|(length, offset)| ThreadRange { length, offset }),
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
    // Bis zur XY-Ebene (Boden) mit Versatz −10: Tiefe 30.
    let bis = || HoleExtent::To {
        target: HoleTarget::Base(planes::PlaneBase::Standard(StandardPlane::XY)),
        offset: -10.0,
    };
    assert!(zu_lang(bis(), 31.0).contains(&expected));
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
fn a_cosmetic_thread_carries_the_library_dimensions() {
    let (d, id) = mitte(|h| h.tap = m10(Some((15.0, 5.0))));
    let [t] = cosmetic_threads(&d)[..] else {
        panic!("ein Gewinde erwartet");
    };
    let dims = ThreadSpec::from_library(ThreadStandard::IsoMetric, "M10x1.5", "6H", false)
        .unwrap()
        .dims;
    assert_eq!((t.feature, t.body), (id, erster(id)));
    assert!(t.origin.distance(DVec3::new(30.0, 30.0, 40.0)) < 1e-9);
    assert!(t.dir.distance(-DVec3::Z) < 1e-9);
    assert_eq!((t.radius, t.pitch), (dims.major / 2.0, 1.5));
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
    // An der Lehrebene hat das Gewinde den Nenndurchmesser.
    let nominal = sizes(ThreadStandard::RcTaper)
        .iter()
        .find(|s| s.label == "1/4")
        .unwrap()
        .nominal;
    assert!((t.radius - nominal / 2.0).abs() < 2e-3, "{}", t.radius);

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
    assert!(t.origin.distance(DVec3::new(130.0, 30.0, 47.0)) < 1e-9);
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
