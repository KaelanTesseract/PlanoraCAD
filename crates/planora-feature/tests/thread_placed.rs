//! Schritt „Gewinde“ zusammen mit den Körperbefehlen aus TP 9: Die Linie geht mit Verschieben,
//! Ausrichten, Kopieren und Maßstab denselben Weg wie ihre Wand, und an bewegten, kopierten und
//! skalierten Körpern lässt sich ein Gewinde anlegen.

use std::f64::consts::PI;

use planora_feature::planes::{PlaneBase, PointRef};
use planora_feature::thread_library::{ThreadLibrary, ThreadStandard};
use planora_feature::*;
use planora_i18n::t;
use planora_kernel::{BoolOp, Face, Solid, Surface, validate};
use planora_math::{DQuat, DVec2, DVec3, Tolerance};

fn v(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

#[track_caller]
fn add(d: &mut Document, name: &str, kind: FeatureKind) -> BodyRef {
    let feature = d.add_feature(name, kind).unwrap();
    let f = d.feature(feature).unwrap();
    assert_eq!(f.status, FeatureStatus::Ok, "{name}");
    BodyRef { feature, index: 0 }
}

fn cylinder(d: &mut Document, diameter: f64, height: f64, origin: DVec3) -> BodyRef {
    let kind = FeatureKind::Cylinder {
        radius: diameter / 2.0,
        height,
        origin,
    };
    add(d, "Zylinder", kind)
}

/// Bolzen Ø 10, 30 mm lang, um die Achse (20, 0).
fn bolt(d: &mut Document) -> BodyRef {
    cylinder(d, 10.0, 30.0, v(20.0, 0.0, 0.0))
}

/// Quader 40×40×20 mit einem Loch Ø 9 um die Achse (20, 20).
fn plate(d: &mut Document) -> BodyRef {
    let kind = FeatureKind::Box {
        size: v(40.0, 40.0, 20.0),
        origin: DVec3::ZERO,
    };
    let target = add(d, "Quader", kind);
    let tool = cylinder(d, 9.0, 40.0, v(20.0, 20.0, -10.0));
    combine(d, target, tool, BoolOp::Difference)
}

fn combine(d: &mut Document, target: BodyRef, tool: BodyRef, op: BoolOp) -> BodyRef {
    add(d, "Kombinieren", FeatureKind::Boolean { target, tool, op })
}

fn m10(internal: bool) -> ThreadSpec {
    ThreadSpec::from_library(
        &ThreadLibrary::default(),
        ThreadStandard::IsoMetric,
        "M10x1.5",
        if internal { "6H" } else { "6g" },
        internal,
        true,
    )
    .unwrap()
}

/// Flächen von `r`, die `wanted` annimmt.
fn pick(d: &Document, r: BodyRef, wanted: impl Fn(&Face) -> bool) -> FacePick {
    let s = d.body(r).unwrap();
    let faces: Vec<FaceRef> = s
        .faces
        .iter()
        .filter(|(_, f)| wanted(f))
        .map(|(id, _)| FaceRef::from_face(s, id, &Tolerance::default()).unwrap())
        .collect();
    assert!(!faces.is_empty(), "keine passende Fläche");
    FacePick { body: r, faces }
}

fn is_round(f: &Face) -> bool {
    matches!(
        f.surface,
        Surface::Cylinder { .. } | Surface::EllipticCylinder { .. }
    )
}

fn is_cone(f: &Face) -> bool {
    matches!(
        f.surface,
        Surface::Cone { .. } | Surface::EllipticCone { .. }
    )
}

fn part(end: ThreadEnd, length: f64, offset: f64) -> Option<ThreadPart> {
    Some(ThreadPart {
        end,
        length,
        offset,
    })
}

fn thread(picks: Vec<FacePick>, internal: bool, part: Option<ThreadPart>) -> FeatureKind {
    FeatureKind::Thread(Box::new(ThreadFeature {
        picks,
        thread: m10(internal),
        internal,
        part,
        modeled: false,
    }))
}

/// Gewinde M10 außen an allen runden Flächen von `r`.
#[track_caller]
fn threaded(d: &mut Document, r: BodyRef, part: Option<ThreadPart>) -> BodyRef {
    let kind = thread(vec![pick(d, r, is_round)], false, part);
    add(d, "Gewinde", kind)
}

#[track_caller]
fn moved(d: &mut Document, r: BodyRef, motion: Motion) -> BodyRef {
    let bodies = vec![r];
    let kind = FeatureKind::MoveBodies(BodyMove { bodies, motion });
    add(d, "Verschieben", kind)
}

fn by(delta: DVec3) -> Motion {
    let space = Space::Component;
    Motion::Translate { space, delta }
}

/// Um 90° um die Weltachse X gekippt und verschoben: (x, y, z) → (x + 100, −z, y).
fn tilt() -> Motion {
    Motion::Free {
        rotation: DQuat::from_rotation_x(PI / 2.0),
        translation: v(100.0, 0.0, 0.0),
    }
}

fn scale_kind(r: BodyRef, factors: ScaleFactors) -> FeatureKind {
    FeatureKind::ScaleBodies(BodyScale {
        bodies: vec![r],
        point: PointRef::Origin,
        factors,
    })
}

#[track_caller]
fn scaled(d: &mut Document, r: BodyRef, factors: ScaleFactors) -> BodyRef {
    add(d, "Maßstab", scale_kind(r, factors))
}

fn xyz(x: f64, y: f64, z: f64) -> ScaleFactors {
    ScaleFactors::Axes(v(x, y, z))
}

fn copied(d: &mut Document, r: BodyRef) -> BodyRef {
    let feature = d.add_body_copy("Kopie", &[r]).unwrap();
    BodyRef { feature, index: 0 }
}

/// Beginn und Ende der Achse eines Gewindes, wo der Körper jetzt steht.
fn line(t: &CosmeticThread) -> [DVec3; 2] {
    [t.start, t.end].map(|x| t.placed.transform_point3(t.origin + t.dir * x))
}

/// Liegt das Gewinde rundum auf einer runden Wand seines Körpers?
#[track_caller]
fn on_wall(d: &Document, t: &CosmeticThread) {
    let s: &Solid = d.body(t.body).unwrap();
    validate(s).unwrap();
    let side = t.dir.any_orthonormal_vector();
    for depth in [t.start, t.end] {
        for i in 0..12 {
            let turn = DQuat::from_axis_angle(t.dir, i as f64 * PI / 6.0);
            let p = t.origin + t.dir * depth + turn * side * t.radius;
            let p = t.placed.transform_point3(p);
            let near = |f: &Face| is_round(f) && f.surface.implicit(p).abs() < 1e-6;
            assert!(s.faces.iter().any(|(_, f)| near(f)), "Punkt {i}: {p}");
        }
    }
}

/// Genau die Linien `want` (Körper, Beginn und Ende der Achse in beliebiger Richtung), jede auf
/// ihrer Wand.
#[track_caller]
fn assert_lines(d: &Document, want: &[(BodyRef, DVec3, DVec3)]) {
    let got = cosmetic_threads(d);
    let shown: Vec<_> = got.iter().map(|t| (t.body, line(t))).collect();
    assert_eq!(got.len(), want.len(), "{shown:?}");
    let near = |p: DVec3, q: DVec3| p.distance(q) < 1e-6;
    for (r, a, b) in want {
        let fits = |(body, [p, q]): &(BodyRef, [DVec3; 2])| {
            body == r && (near(*p, *a) && near(*q, *b) || near(*p, *b) && near(*q, *a))
        };
        assert!(shown.iter().any(fits), "{shown:?}, erwartet {a} bis {b}");
    }
    for t in &got {
        on_wall(d, t);
    }
}

#[test]
fn a_moved_turned_and_aligned_bolt_keeps_one_line() {
    let mut d = Document::new();
    let b = bolt(&mut d);
    let g = threaded(&mut d, b, part(ThreadEnd::High, 12.0, 3.0));
    let (lo, hi) = (v(20.0, 0.0, 15.0), v(20.0, 0.0, 27.0));
    assert_lines(&d, &[(g, lo, hi)]);
    let m = moved(&mut d, g, by(v(1.0, 2.0, 3.0)));
    let step = v(1.0, 2.0, 3.0);
    assert_lines(&d, &[(m, lo + step, hi + step)]);
    let m = moved(&mut d, m, tilt());
    let to = |p: DVec3| v(p.x + 100.0, -p.z, p.y);
    assert_lines(&d, &[(m, to(lo + step), to(hi + step))]);
    // Eine Stirnfläche auf den Ursprung ausrichten.
    let ends = pick(&d, m, |f| matches!(f.surface, Surface::Plane { .. }));
    let motion = Motion::Align {
        from: AlignRef::Face(ends.faces[0].clone()),
        to: AlignRef::Point(PointRef::Origin),
        flip: false,
        quarter_turns: 0,
    };
    let a = moved(&mut d, m, motion);
    let [t] = cosmetic_threads(&d)[..] else {
        panic!("eine Linie")
    };
    assert_eq!(t.body, a);
    on_wall(&d, &t);
    let [p, q] = line(&t);
    assert!((p.distance(q) - 12.0).abs() < 1e-9, "{p} bis {q}");
}

#[test]
fn an_inner_thread_moves_along() {
    let mut d = Document::new();
    let p = plate(&mut d);
    let kind = thread(vec![pick(&d, p, is_round)], true, None);
    let g = add(&mut d, "Gewinde", kind);
    let m = moved(&mut d, g, tilt());
    assert_lines(&d, &[(m, v(120.0, 0.0, 20.0), v(120.0, -20.0, 20.0))]);
    assert!(cosmetic_threads(&d)[0].internal);
}

#[test]
fn a_copy_has_its_own_line() {
    let mut d = Document::new();
    let b = bolt(&mut d);
    let g = threaded(&mut d, b, part(ThreadEnd::Low, 10.0, 0.0));
    let (lo, hi) = (v(20.0, 0.0, 0.0), v(20.0, 0.0, 10.0));
    let c = copied(&mut d, g);
    assert_lines(&d, &[(g, lo, hi), (c, lo, hi)]);
    let step = v(0.0, 50.0, 5.0);
    let c = moved(&mut d, c, by(step));
    assert_lines(&d, &[(g, lo, hi), (c, lo + step, hi + step)]);
    // Eine Kopie der Kopie.
    let k = copied(&mut d, c);
    let k = moved(&mut d, k, by(step));
    let far = step * 2.0;
    let own = (g, lo, hi);
    let last = (k, lo + far, hi + far);
    assert_lines(&d, &[own, (c, lo + step, hi + step), last]);
    // Vereinigt trägt der eine Körper beide.
    let block = FeatureKind::Box {
        size: v(4.0, 50.0, 4.0),
        origin: v(18.0, 0.0, 20.0),
    };
    let block = add(&mut d, "Steg", block);
    let u = combine(&mut d, g, block, BoolOp::Union);
    let u = combine(&mut d, u, c, BoolOp::Union);
    assert_lines(&d, &[(u, lo, hi), (u, lo + step, hi + step), last]);
}

#[test]
fn a_scaled_bolt_scales_its_line() {
    let mut d = Document::new();
    let b = bolt(&mut d);
    let g = threaded(&mut d, b, part(ThreadEnd::High, 12.0, 3.0));
    let (lo, hi) = (v(20.0, 0.0, 15.0), v(20.0, 0.0, 27.0));
    let s = scaled(&mut d, g, ScaleFactors::Uniform(2.0));
    assert_lines(&d, &[(s, lo * 2.0, hi * 2.0)]);
    // Oval: Die Linie wird mitgestreckt, ihre Maße bleiben die am Stand des Gewindes.
    let o = scaled(&mut d, s, xyz(3.0, 1.0, 0.5));
    let to = |p: DVec3| p * 2.0 * v(3.0, 1.0, 0.5);
    assert_lines(&d, &[(o, to(lo), to(hi))]);
    let oval = |f: &Face| matches!(f.surface, Surface::EllipticCylinder { .. });
    assert!(d.body(o).unwrap().faces.iter().any(|(_, f)| oval(f)));
    let t = cosmetic_threads(&d)[0];
    assert_eq!((t.radius, t.pitch), (m10(false).dims.major / 2.0, 1.5));
    // Weiter bewegt und wieder rund.
    let back = scaled(&mut d, o, xyz(1.0 / 6.0, 0.5, 1.0));
    let m = moved(&mut d, back, tilt());
    let to = |p: DVec3| v(p.x + 100.0, -p.z, p.y);
    assert_lines(&d, &[(m, to(lo), to(hi))]);
}

/// Schräg zur Streckung: Das gekippte Gewinde verzieht sich wie seine Wand.
#[test]
fn a_tilted_bolt_is_stretched_with_its_wall() {
    let mut d = Document::new();
    let b = bolt(&mut d);
    let g = threaded(&mut d, b, part(ThreadEnd::Low, 12.0, 6.0));
    let motion = Motion::Free {
        rotation: DQuat::from_rotation_y(0.5),
        translation: DVec3::ZERO,
    };
    let m = moved(&mut d, g, motion);
    let s = scaled(&mut d, m, xyz(1.0, 1.0, 2.0));
    let to = |z: f64| DQuat::from_rotation_y(0.5) * v(20.0, 0.0, z) * v(1.0, 1.0, 2.0);
    assert_lines(&d, &[(s, to(6.0), to(18.0))]);
}

#[test]
fn a_removed_body_has_no_line() {
    let mut d = Document::new();
    let b = bolt(&mut d);
    let g = threaded(&mut d, b, None);
    let c = copied(&mut d, g);
    d.add_feature("Entfernen", FeatureKind::RemoveBody { body: g })
        .unwrap();
    let line = (v(20.0, 0.0, 0.0), v(20.0, 0.0, 30.0));
    assert_lines(&d, &[(c, line.0, line.1)]);
    d.add_feature("Entfernen", FeatureKind::RemoveBody { body: c })
        .unwrap();
    assert_lines(&d, &[]);
}

/// „Gewinde“ am Ergebnis der Körperbefehle: Maß und Linie stimmen, und frühere Gewinde an anderen
/// Enden bleiben, wo sie sind.
#[test]
fn a_thread_on_a_changed_body_fits() {
    let mut d = Document::new();
    let b = bolt(&mut d);
    let first = threaded(&mut d, b, part(ThreadEnd::Low, 8.0, 0.0));
    let c = copied(&mut d, first);
    let c = moved(&mut d, c, tilt());
    let to = |z: f64| v(120.0, -z, 0.0);
    let own = (first, v(20.0, 0.0, 0.0), v(20.0, 0.0, 8.0));
    // Nur die Kopie bekommt das zweite.
    let g = threaded(&mut d, c, part(ThreadEnd::High, 10.0, 2.0));
    assert_lines(&d, &[own, (g, to(0.0), to(8.0)), (g, to(18.0), to(28.0))]);
    // Danach bekommt auch das Original eins; die Kopie bleibt unberührt.
    let o = threaded(&mut d, first, part(ThreadEnd::High, 5.0, 0.0));
    let own = |from: f64, to: f64| (o, v(20.0, 0.0, from), v(20.0, 0.0, to));
    let copy = [(g, to(0.0), to(8.0)), (g, to(18.0), to(28.0))];
    assert_lines(&d, &[own(0.0, 8.0), own(25.0, 30.0), copy[0], copy[1]]);
}

/// Nach dem Maßstab gilt das neue Maß: Ein Ø 5 wird auf Ø 10 gestreckt und bekommt dann M10.
#[test]
fn a_thread_on_a_scaled_body_fits() {
    let mut d = Document::new();
    let b = cylinder(&mut d, 5.0, 15.0, v(20.0, 0.0, 0.0));
    let s = scaled(&mut d, b, ScaleFactors::Uniform(2.0));
    let g = threaded(&mut d, s, part(ThreadEnd::High, 10.0, 0.0));
    assert_lines(&d, &[(g, v(40.0, 0.0, 20.0), v(40.0, 0.0, 30.0))]);
    let radius = |f: &Face| match f.surface {
        Surface::Cylinder { radius, .. } => (2.0 * radius - m10(false).dims.major).abs() < 1e-9,
        _ => false,
    };
    assert!(d.body(g).unwrap().faces.iter().any(|(_, f)| radius(f)));
    // Der Maßstab ändert sich: Der Schritt bringt die Fläche wieder auf sein Maß.
    let kind = scale_kind(b, ScaleFactors::Uniform(1.0));
    d.update(s.feature, |k| *k = kind).unwrap();
    assert_lines(&d, &[(g, v(20.0, 0.0, 5.0), v(20.0, 0.0, 15.0))]);
    assert!(d.body(g).unwrap().faces.iter().any(|(_, f)| radius(f)));
}

/// Ein skaliertes M10 bekommt ein neues M10: Die Fläche hat nicht mehr das alte Maß, nur die neue
/// Linie bleibt.
#[test]
fn a_new_thread_on_a_scaled_one_replaces_it() {
    let mut d = Document::new();
    let b = bolt(&mut d);
    let g = threaded(&mut d, b, None);
    let s = scaled(&mut d, g, ScaleFactors::Uniform(2.0));
    let g = threaded(&mut d, s, part(ThreadEnd::Low, 10.0, 0.0));
    assert_lines(&d, &[(g, v(40.0, 0.0, 0.0), v(40.0, 0.0, 10.0))]);
}

#[track_caller]
fn assert_refused(d: &mut Document, kind: FeatureKind, key: &str) {
    let got = match d.add_feature("Gewinde", kind) {
        Err(e) => e.to_string(),
        Ok(id) => match &d.feature(id).unwrap().status {
            FeatureStatus::Error(m) => m.clone(),
            s => panic!("kein Fehler: {s:?}"),
        },
    };
    assert!(got.contains(&t(key)), "{got}, erwartet {key}");
}

#[test]
fn oval_faces_are_refused() {
    let mut d = Document::new();
    let b = bolt(&mut d);
    let s = scaled(&mut d, b, xyz(2.0, 1.0, 1.0));
    let oval = pick(&d, s, is_round);
    assert_refused(
        &mut d,
        thread(vec![oval], false, None),
        "thread-error-not-cylinder",
    );
    let cone = FeatureKind::Cone {
        radius: 8.0,
        height: 20.0,
        origin: v(60.0, 0.0, 0.0),
    };
    let cone = add(&mut d, "Kegel", cone);
    let s = scaled(&mut d, cone, xyz(1.0, 2.0, 1.0));
    let oval = pick(&d, s, is_cone);
    assert_refused(
        &mut d,
        thread(vec![oval], false, None),
        "thread-error-not-cylinder",
    );
    let solid = d.body(s).unwrap();
    for (id, _) in solid.faces.iter() {
        assert_eq!(thread_wall(solid, id, &Tolerance::default()), None);
    }
}

/// Wird die Fläche erst später oval, trägt der Schritt einen Fehler und heilt wieder.
#[test]
fn a_face_that_becomes_oval_is_an_error_and_heals() {
    let mut d = Document::new();
    let b = bolt(&mut d);
    let s = scaled(&mut d, b, ScaleFactors::Uniform(1.0));
    let g = threaded(&mut d, s, None);
    let line = [(g, v(20.0, 0.0, 0.0), v(20.0, 0.0, 30.0))];
    assert_lines(&d, &line);
    d.update(s.feature, |k| *k = scale_kind(b, xyz(2.0, 1.0, 1.0)))
        .unwrap();
    match &d.feature(g.feature).unwrap().status {
        FeatureStatus::Error(m) => assert!(m.contains(&t("thread-error-not-cylinder")), "{m}"),
        s => panic!("kein Fehler: {s:?}"),
    }
    assert_lines(&d, &[]);
    d.update(s.feature, |k| {
        *k = scale_kind(b, ScaleFactors::Uniform(1.0))
    })
    .unwrap();
    assert_lines(&d, &line);
}

/// Nach dem Maßstab ändert ein Schritt die Gewindefläche selbst: keine Linie in der Luft.
#[test]
fn a_later_step_on_the_scaled_wall_takes_the_line() {
    let scaled_bolt = || {
        let mut d = Document::new();
        let b = bolt(&mut d);
        let g = threaded(&mut d, b, part(ThreadEnd::High, 12.0, 3.0));
        let s = scaled(&mut d, g, ScaleFactors::Uniform(2.0));
        (d, s)
    };
    let (mut d, s) = scaled_bolt();
    let kind = FeatureKind::OffsetFaces(OffsetFacesSpec {
        picks: vec![pick(&d, s, is_round)],
        distance: 0.5,
    });
    add(&mut d, "Fläche versetzen", kind);
    assert_lines(&d, &[]);

    // Eine Bohrung von oben, breiter als der Bolzen, nimmt die Wand von 40 bis 60 weg.
    let (mut d, s) = scaled_bolt();
    let is_top =
        |f: &Face| matches!(f.surface, Surface::Plane { .. }) && f.surface.frame().origin.z > 59.0;
    let top = pick(&d, s, is_top).faces.remove(0);
    let hole = |diameter: f64, depth: f64| {
        FeatureKind::Hole(Box::new(HoleFeature {
            placement: HolePlacement::AtPoint {
                plane: PlaneBase::Face(top.clone()),
                point: HolePoint::Free(DVec2::ZERO),
                edges: vec![],
            },
            shape: HoleShape::Simple,
            tap: HoleTap::None,
            diameter,
            tip_angle: None,
            extent: HoleExtent::Distance(depth),
            flip: false,
            participants: Participants::Auto,
            kept: Vec::new(),
        }))
    };
    let h = add(&mut d, "Bohrung", hole(8.0, 20.0));
    // Das Loch in der Mitte lässt die Außenwand stehen.
    assert_lines(&d, &[(h, v(40.0, 0.0, 30.0), v(40.0, 0.0, 54.0))]);
    d.update(h.feature, |k| *k = hole(30.0, 20.0)).unwrap();
    assert_eq!(d.feature(h.feature).unwrap().status, FeatureStatus::Ok);
    assert_lines(&d, &[(h, v(40.0, 0.0, 30.0), v(40.0, 0.0, 40.0))]);
}

/// Ein Schritt „Gewinde“ an zwei Körpern: Jeder behält Kennung, Ende und Kette, auch wenn der
/// Schritt danach unterdrückt ist.
#[test]
fn two_threaded_bodies_keep_their_own_way() {
    let mut d = Document::new();
    let a = bolt(&mut d);
    let b = cylinder(&mut d, 10.0, 20.0, v(60.0, 0.0, 0.0));
    let picks = vec![pick(&d, a, is_round), pick(&d, b, is_round)];
    let ga = add(&mut d, "Gewinde", thread(picks, false, None));
    let gb = BodyRef { index: 1, ..ga };
    let mb = moved(&mut d, gb, by(v(0.0, 0.0, 7.0)));
    assert_lines(
        &d,
        &[
            (ga, v(20.0, 0.0, 0.0), v(20.0, 0.0, 30.0)),
            (mb, v(60.0, 0.0, 7.0), v(60.0, 0.0, 27.0)),
        ],
    );
    let ends = d.body_ends();
    assert_eq!((ends.end(a), ends.end(b)), (ga, mb));
    assert_eq!(d.body_key(mb), d.body_key(b));
    let chain = d.body_chain(ga);
    assert!(chain.contains(&ga.feature) && chain.contains(&a.feature));
    assert!(!chain.contains(&b.feature), "{chain:?}");
    let chain = d.body_chain(mb);
    assert!(chain.contains(&ga.feature) && !chain.contains(&a.feature));
    // Ohne Ergebnis bleibt die Zuordnung.
    d.set_suppressed(ga.feature, true).unwrap();
    let ends = d.body_ends();
    assert_eq!((ends.end(a), ends.end(b)), (ga, mb));
}

/// Durchgehende Bohrung Ø 4 (oder mit `tap`) von oben an der Stelle (x, y) ab der Ecke der Oberseite von `r`.
fn through(d: &Document, r: BodyRef, x: f64, y: f64, tap: HoleTap) -> FeatureKind {
    let top = |f: &Face| f.tag.as_ref().is_some_and(|t| t.role == "Deckel");
    let top = pick(d, r, top).faces.remove(0);
    FeatureKind::Hole(Box::new(HoleFeature {
        placement: HolePlacement::AtPoint {
            plane: PlaneBase::Face(top),
            point: HolePoint::Free(DVec2::new(x, y)),
            edges: vec![],
        },
        shape: HoleShape::Simple,
        tap,
        diameter: 4.0,
        tip_angle: None,
        extent: HoleExtent::All,
        flip: false,
        participants: Participants::Auto,
        kept: Vec::new(),
    }))
}

fn tapped() -> HoleTap {
    HoleTap::Tapped {
        thread: m10(true),
        range: None,
        modeled: false,
    }
}

fn slab(d: &mut Document, z: f64) -> BodyRef {
    let kind = FeatureKind::Box {
        size: v(200.0, 200.0, 10.0),
        origin: v(-100.0, -100.0, z),
    };
    add(d, "Platte", kind)
}

/// Eine Gewindebohrung durch zwei Platten, danach viele gemeinsame Schritte: Die Suche besucht jeden
/// Körper des Verlaufs einmal, statt sich je Schritt zu verdoppeln.
#[test]
fn many_common_steps_are_walked_once() {
    let mut d = Document::new();
    let upper = slab(&mut d, 0.0);
    slab(&mut d, -10.0);
    let kind = through(&d, upper, 100.0, 100.0, tapped());
    let mut last = add(&mut d, "Bohrung", kind);
    for k in 0..=25_u32 {
        if k > 0 {
            let at = |n: u32| 15.0 * f64::from(n) + 20.0;
            let kind = through(&d, last, at(k % 5), at(k / 5), HoleTap::None);
            last = add(&mut d, "Loch", kind);
        }
        assert_eq!(d.visible_bodies().len(), 2);
        let before = wall_visits();
        let lines = cosmetic_threads(&d);
        let visits = wall_visits() - before;
        assert_eq!(visits, 2 * u64::from(k + 1), "{k} gemeinsame Schritte");
        assert_eq!(lines.len(), 2);
    }
    let mut z: Vec<(BodyRef, f64, f64)> = cosmetic_threads(&d)
        .iter()
        .map(|t| {
            let [a, b] = line(t).map(|p| p.z);
            (t.body, a.max(b), a.min(b))
        })
        .collect();
    z.sort_by(|a, b| b.1.total_cmp(&a.1));
    let near = |a: f64, b: f64| (a - b).abs() < 1e-9;
    assert!(near(z[0].1, 10.0) && near(z[0].2, 0.0), "{z:?}");
    assert!(near(z[1].1, 0.0) && near(z[1].2, -10.0), "{z:?}");
    let above = |r: BodyRef| {
        let points = &d.body(r).unwrap().vertices;
        points.iter().any(|(_, p)| p.point.z > 5.0)
    };
    assert!(above(z[0].0) && !above(z[1].0));
}

/// Steigung und z-Bereich aller Linien, aufsteigend nach dem Beginn.
fn pitches(d: &Document) -> Vec<(f64, f64, f64)> {
    let mut out: Vec<(f64, f64, f64)> = cosmetic_threads(d)
        .iter()
        .map(|t| {
            let [a, b] = line(t).map(|p| p.z);
            (t.pitch, a.min(b), a.max(b))
        })
        .collect();
    out.sort_by(|a, b| a.1.total_cmp(&b.1));
    out
}

#[track_caller]
fn assert_pitches(d: &Document, want: &[(f64, f64, f64)]) {
    let got = pitches(d);
    let near = |a: f64, b: f64| (a - b).abs() < 1e-6;
    let same = |(a, b): (&(f64, f64, f64), &(f64, f64, f64))| {
        near(a.0, b.0) && near(a.1, b.1) && near(a.2, b.2)
    };
    let fits = got.len() == want.len() && got.iter().zip(want).all(same);
    assert!(fits, "{got:?}, erwartet {want:?}");
}

/// Gewinde außen an `r` mit dem Durchmesser `major` und der Steigung `pitch`.
#[track_caller]
fn fine(d: &mut Document, r: BodyRef, major: f64, pitch: f64, part: Option<ThreadPart>) -> BodyRef {
    let mut kind = thread(vec![pick(d, r, is_round)], false, part);
    let FeatureKind::Thread(t) = &mut kind else {
        unreachable!()
    };
    (t.thread.dims.major, t.thread.dims.pitch) = (major, pitch);
    add(d, "Gewinde", kind)
}

/// Zwei Gewinde mit gleichem Durchmesser auf derselben Wand: Wo sie sich überdecken, gilt das im
/// Verlauf spätere; das ältere bleibt nur außerhalb davon.
#[test]
fn a_later_thread_replaces_the_line_where_they_overlap() {
    let low = |length| part(ThreadEnd::Low, length, 0.0);
    let high = |length| part(ThreadEnd::High, length, 0.0);
    type Case = (Option<ThreadPart>, Option<ThreadPart>, Vec<(f64, f64, f64)>);
    let cases: Vec<Case> = vec![
        (None, None, vec![(1.0, 0.0, 30.0)]),
        // Beide Enden: nichts überdeckt sich.
        (
            low(8.0),
            high(10.0),
            vec![(1.5, 0.0, 8.0), (1.0, 20.0, 30.0)],
        ),
        // Ein Teil über dem vollen, am Ende und in der Mitte.
        (None, low(10.0), vec![(1.0, 0.0, 10.0), (1.5, 10.0, 30.0)]),
        (
            None,
            part(ThreadEnd::Low, 10.0, 5.0),
            vec![(1.5, 0.0, 5.0), (1.0, 5.0, 15.0), (1.5, 15.0, 30.0)],
        ),
        // Das volle über einem Teil.
        (low(10.0), None, vec![(1.0, 0.0, 30.0)]),
        // Halb überdeckt.
        (
            low(18.0),
            high(20.0),
            vec![(1.5, 0.0, 10.0), (1.0, 10.0, 30.0)],
        ),
        // Nur berührt.
        (
            low(10.0),
            high(20.0),
            vec![(1.5, 0.0, 10.0), (1.0, 10.0, 30.0)],
        ),
        // Länge 0 trägt keine Linie und nimmt keine weg.
        (None, low(0.0), vec![(1.5, 0.0, 30.0)]),
    ];
    for (first, second, want) in cases {
        let mut d = Document::new();
        let b = bolt(&mut d);
        let major = m10(false).dims.major;
        let g = fine(&mut d, b, major, 1.5, first);
        let later = fine(&mut d, g, major, 1.0, second);
        assert_pitches(&d, &want);
        for t in cosmetic_threads(&d) {
            on_wall(&d, &t);
        }
        // Ohne das spätere ist die ältere Linie wieder ganz da.
        d.set_suppressed(later.feature, true).unwrap();
        let [t] = cosmetic_threads(&d)[..] else {
            panic!("eine Linie")
        };
        let end = first.map_or(30.0, |p| p.length);
        assert!(t.pitch == 1.5 && (t.end - t.start - end).abs() < 1e-9);
    }
}

/// Dasselbe Maß erst nach dem Maßstab: M10, auf das Doppelte gestreckt, dann ein großes Gewinde mit
/// genau diesem Durchmesser. Danach bewegt.
#[test]
fn a_later_thread_replaces_a_scaled_line() {
    let mut d = Document::new();
    let b = bolt(&mut d);
    let g = threaded(&mut d, b, None);
    let s = scaled(&mut d, g, ScaleFactors::Uniform(2.0));
    let major = 2.0 * m10(false).dims.major;
    let g = fine(&mut d, s, major, 2.5, part(ThreadEnd::High, 20.0, 0.0));
    // Die ältere Linie rechnet am Stand vor dem Maßstab.
    assert_pitches(&d, &[(1.5, 0.0, 40.0), (2.5, 40.0, 60.0)]);
    moved(&mut d, g, by(v(0.0, 0.0, 5.0)));
    assert_pitches(&d, &[(1.5, 5.0, 45.0), (2.5, 45.0, 65.0)]);
}

/// Eine Gewindebohrung M10 und danach „Gewinde“ M10 auf ihrer Wand.
#[test]
fn a_thread_on_a_tapped_hole_replaces_its_line() {
    let mut d = Document::new();
    let p = slab(&mut d, 0.0);
    let kind = through(&d, p, 100.0, 100.0, tapped());
    let h = add(&mut d, "Bohrung", kind);
    let kind = thread(vec![pick(&d, h, is_round)], true, None);
    let g = add(&mut d, "Gewinde", kind);
    let [t] = cosmetic_threads(&d)[..] else {
        panic!("eine Linie: {:?}", pitches(&d))
    };
    assert_eq!(t.feature, g.feature);
    let kind = thread(
        vec![pick(&d, h, is_round)],
        true,
        part(ThreadEnd::Low, 4.0, 0.0),
    );
    d.update(g.feature, |k| *k = kind).unwrap();
    let mut by_step: Vec<(FeatureId, f64)> = cosmetic_threads(&d)
        .iter()
        .map(|t| (t.feature, (t.end - t.start).round()))
        .collect();
    by_step.sort_by_key(|x| x.0);
    assert_eq!(by_step, [(h.feature, 6.0), (g.feature, 4.0)]);
}

/// Ein Gewinde nur auf der Kopie nimmt dem Original nichts.
#[test]
fn a_later_thread_on_the_copy_leaves_the_original_alone() {
    let mut d = Document::new();
    let b = bolt(&mut d);
    let g = threaded(&mut d, b, None);
    let c = copied(&mut d, g);
    let c = moved(&mut d, c, by(v(0.0, 0.0, 100.0)));
    fine(&mut d, c, m10(false).dims.major, 1.0, None);
    assert_pitches(&d, &[(1.5, 0.0, 30.0), (1.0, 100.0, 130.0)]);
}

/// „Später“ heißt weiter hinten im Verlauf, nicht später angelegt: Ein nachträglich davor
/// eingefügtes Gewinde bekommt nur, was das hintere frei lässt.
#[test]
fn the_timeline_decides_not_the_order_of_creation() {
    let mut d = Document::new();
    let b = bolt(&mut d);
    let major = m10(false).dims.major;
    let back = fine(&mut d, b, major, 1.0, part(ThreadEnd::Low, 10.0, 0.0));
    d.set_marker(1).unwrap();
    let front = fine(&mut d, b, major, 1.5, None);
    d.set_marker(3).unwrap();
    let order: Vec<FeatureId> = d.features().iter().map(|f| f.id).collect();
    assert_eq!(order, [b.feature, front.feature, back.feature]);
    assert!(front.feature > back.feature, "später angelegt");
    for f in d.features() {
        assert_eq!(f.status, FeatureStatus::Ok, "{}", f.name);
    }
    assert_pitches(&d, &[(1.0, 0.0, 10.0), (1.5, 10.0, 30.0)]);
}
