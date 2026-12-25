//! Bohrung zusammen mit den Körperbefehlen: in bewegte, kopierte, ausgerichtete und skalierte Körper
//! bohren; gebohrte Körper bewegen, kopieren, ausrichten, skalieren und entfernen. Die kosmetischen
//! Gewinde gehen denselben Weg wie die Wand.

use std::f64::consts::PI;

use planora_feature::planes::{PlaneBase, PointRef};
use planora_feature::points::CenterRef;
use planora_feature::thread_library::ThreadStandard;
use planora_feature::*;
use planora_i18n::tr;
use planora_kernel::blend::topo::face_name;
use planora_kernel::{BoolOp, FaceTag, Solid, Surface, base_role, validate};
use planora_math::{DMat4, DVec2, DVec3, Frame, Tolerance};
use planora_sketch::model::Sketch;

fn v(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

fn body(feature: FeatureId, index: usize) -> BodyRef {
    BodyRef { feature, index }
}

#[track_caller]
fn ok(d: &Document, id: FeatureId) {
    let f = d.feature(id).unwrap();
    assert_eq!(f.status, FeatureStatus::Ok, "{}", f.name);
    assert_eq!(f.warning(), None, "{}", f.name);
}

#[track_caller]
fn add(d: &mut Document, name: &str, kind: FeatureKind) -> FeatureId {
    let id = d.add_feature(name, kind).unwrap();
    ok(d, id);
    id
}

/// Quader 60×60×40 mit der kleinsten Ecke in `at`.
fn block(d: &mut Document, at: DVec3) -> BodyRef {
    let kind = FeatureKind::Box {
        size: v(60.0, 60.0, 40.0),
        origin: at,
    };
    body(add(d, "Quader", kind), 0)
}

const BLOCK: f64 = 60.0 * 60.0 * 40.0;

fn volume(d: &Document, r: BodyRef) -> f64 {
    let s = d.body(r).expect("Körper fehlt");
    validate(s).unwrap();
    planora_measure::mass_properties(s, 1e-9, &|| false)
        .unwrap()
        .volume
}

#[track_caller]
fn has_volume(d: &Document, r: BodyRef, want: f64) {
    let got = volume(d, r);
    assert!((got - want).abs() < 1e-5 * want, "{got}, erwartet {want}");
}

/// Die Fläche mit der Herkunft `role`, auch an einer Kopie.
#[track_caller]
fn face(d: &Document, r: BodyRef, role: &str) -> FaceRef {
    let s = d.body(r).unwrap();
    let hit = |id| base_role(&face_name(s, id)) == role;
    let (id, _) = s.faces.iter().find(|(id, _)| hit(*id)).expect("Fläche");
    FaceRef::from_face(s, id, &Tolerance::default()).unwrap()
}

/// Die Kante zwischen der Oberseite und der Seite, deren Normale in Richtung `out` zeigt.
#[track_caller]
fn top_edge(d: &Document, r: BodyRef, out: DVec3) -> EdgeRef {
    let s = d.body(r).unwrap();
    let top = face(d, r, "Deckel");
    for (id, e) in s.edges.iter() {
        let Some(edge) = EdgeRef::from_edge(s, id, &Tolerance::default()).ok() else {
            continue;
        };
        let other = if edge.a.tag() == top.tag() {
            &edge.b
        } else if edge.b.tag() == top.tag() {
            &edge.a
        } else {
            continue;
        };
        let side = s.faces.iter().find(|(_, f)| f.tag == Some(other.tag()));
        let (_, side) = side.unwrap();
        let mid = e.curve.point((e.t0 + e.t1) / 2.0);
        let center = s.vertices.iter().fold(DVec3::ZERO, |m, (_, p)| m + p.point)
            / s.vertices.iter().count() as f64;
        if side.surface.frame().z.cross(out).length() < 1e-6 && (mid - center).dot(out) > 0.0 {
            return edge;
        }
    }
    panic!("keine Kante nach {out}");
}

fn m10() -> HoleTap {
    HoleTap::Tapped {
        thread: ThreadSpec::from_library(ThreadStandard::IsoMetric, "M10x1.5", "6H", false)
            .unwrap(),
        range: None,
    }
}

/// Durchmesser des Kernlochs von [`m10`].
fn drill() -> f64 {
    ThreadSpec::from_library(ThreadStandard::IsoMetric, "M10x1.5", "6H", false)
        .unwrap()
        .dims
        .minor
}

fn circle(diameter: f64) -> f64 {
    PI * diameter * diameter / 4.0
}

/// Flache Bohrung Ø 10 von der Oberseite von `r`.
fn spec(d: &Document, r: BodyRef, point: HolePoint, extent: HoleExtent) -> HoleFeature {
    HoleFeature {
        placement: HolePlacement::AtPoint {
            plane: PlaneBase::Face(face(d, r, "Deckel")),
            point,
            edges: vec![],
        },
        shape: HoleShape::Simple,
        tap: HoleTap::None,
        diameter: 10.0,
        tip_angle: None,
        extent,
        flip: false,
        participants: Participants::Auto,
    }
}

#[track_caller]
fn drill_in(d: &mut Document, h: HoleFeature) -> BodyRef {
    body(add(d, "Bohrung", FeatureKind::Hole(Box::new(h))), 0)
}

/// Bohrung von oben mit 20 und 15 mm Abstand zu den Kanten nach −X und −Y, `depth` tief.
#[track_caller]
fn at_edges(d: &mut Document, r: BodyRef, tap: HoleTap, depth: f64) -> BodyRef {
    let mut h = spec(
        d,
        r,
        HolePoint::Free(DVec2::ZERO),
        HoleExtent::Distance(depth),
    );
    let edges = [(-DVec3::X, 20.0), (-DVec3::Y, 15.0)].map(|(out, distance)| HoleEdge {
        edge: top_edge(d, r, out),
        distance,
        opposite: false,
    });
    let HolePlacement::AtPoint { edges: list, .. } = &mut h.placement else {
        unreachable!()
    };
    list.extend(edges);
    h.tap = tap;
    drill_in(d, h)
}

fn moved(d: &mut Document, r: BodyRef, motion: Motion) -> BodyRef {
    let bodies = vec![r];
    let kind = FeatureKind::MoveBodies(BodyMove { bodies, motion });
    body(add(d, "Verschieben", kind), 0)
}

fn by(delta: DVec3) -> Motion {
    let space = Space::Component;
    Motion::Translate { space, delta }
}

/// Um 90° um die Weltachse X gekippt und verschoben: (x, y, z) → (x + 100, −z, y).
fn tilt() -> Motion {
    Motion::Free {
        rotation: planora_math::DQuat::from_rotation_x(PI / 2.0),
        translation: v(100.0, 0.0, 0.0),
    }
}

fn scaled(d: &mut Document, r: BodyRef, factors: ScaleFactors) -> BodyRef {
    let kind = FeatureKind::ScaleBodies(BodyScale {
        bodies: vec![r],
        point: PointRef::Origin,
        factors,
    });
    body(add(d, "Maßstab", kind), 0)
}

fn copied(d: &mut Document, r: BodyRef) -> BodyRef {
    body(d.add_body_copy("Kopie", &[r]).unwrap(), 0)
}

/// Mitte der einzigen Bohrungswand in `r`.
#[track_caller]
fn wall_at(d: &Document, r: BodyRef) -> DVec3 {
    let s = d.body(r).unwrap();
    let wall =
        |f: &&planora_kernel::Face| base_role(&f.tag.as_ref().unwrap().role).ends_with("Wand");
    let mut walls = s.faces.iter().map(|(_, f)| f).filter(wall);
    walls.next().expect("Wand").surface.frame().origin
}

#[track_caller]
fn near(got: DVec3, want: DVec3) {
    assert!(got.distance(want) < 1e-9, "{got}, erwartet {want}");
}

// ---- Bohrung in einen Körper, den ein anderer Befehl geändert hat --------------------------------

#[test]
fn moved_copied_aligned_and_scaled_bodies_take_a_hole() {
    let hole = circle(10.0) * 12.0;
    // `before`: der gebohrte Körper vor der Bohrung.
    let axis = |d: &Document, r: BodyRef, before: BodyRef| {
        let FeatureKind::Hole(h) = &d.feature(r.feature).unwrap().kind else {
            unreachable!()
        };
        hole_axes(d, h, &[before]).unwrap()[0]
    };

    let mut d = Document::new();
    let a = block(&mut d, DVec3::ZERO);
    let m = moved(&mut d, a, by(v(100.0, 0.0, 5.0)));
    let h = at_edges(&mut d, m, HoleTap::None, 12.0);
    has_volume(&d, h, BLOCK - hole);
    near(axis(&d, h, m).origin, v(120.0, 15.0, 45.0));
    assert_eq!(d.body_key(h), d.body_key(a));

    let c = copied(&mut d, h);
    // Die Bohrung der Kopie steckt schon drin; die zweite sitzt an derselben Oberseite.
    let mut second = spec(
        &d,
        c,
        HolePoint::At(PointRef::EdgeEnd {
            edge: top_edge(&d, c, DVec3::X),
            end: false,
        }),
        HoleExtent::Distance(12.0),
    );
    second.participants = Participants::Fixed(vec![c]);
    let c2 = drill_in(&mut d, second);
    // An der Ecke bleibt ein Viertel der Bohrung.
    has_volume(&d, c2, BLOCK - 1.25 * hole);
    assert_ne!(d.body_key(c2), d.body_key(a));

    let mut d = Document::new();
    let a = block(&mut d, DVec3::ZERO);
    let align = Motion::Align {
        from: AlignRef::Face(face(&d, a, "Deckel")),
        to: AlignRef::Point(PointRef::Origin),
        flip: false,
        quarter_turns: 0,
    };
    let al = moved(&mut d, a, align);
    let h = at_edges(&mut d, al, HoleTap::None, 12.0);
    has_volume(&d, h, BLOCK - hole);
    assert!(axis(&d, h, al).origin.z.abs() < 1e-9);

    for (factors, want) in [
        (ScaleFactors::Uniform(2.0), v(20.0, 15.0, 80.0)),
        (ScaleFactors::Axes(v(1.0, 2.0, 0.5)), v(20.0, 15.0, 20.0)),
    ] {
        let mut d = Document::new();
        let a = block(&mut d, DVec3::ZERO);
        let s = scaled(&mut d, a, factors);
        let h = at_edges(&mut d, s, HoleTap::None, 12.0);
        let f = factors.per_axis();
        has_volume(&d, h, BLOCK * f.x * f.y * f.z - hole);
        near(axis(&d, h, s).origin, want);
        // Der Quader wächst: Fläche und Kanten folgen.
        d.update(a.feature, |k| match k {
            FeatureKind::Box { size, .. } => size.z = 60.0,
            _ => unreachable!(),
        })
        .unwrap();
        ok(&d, h.feature);
        near(axis(&d, h, s).origin, v(want.x, want.y, 60.0 * f.z));
    }
}

#[test]
fn sketch_points_and_a_target_work_on_changed_bodies() {
    let mut d = Document::new();
    let a = block(&mut d, DVec3::ZERO);
    let s = scaled(&mut d, a, ScaleFactors::Axes(v(1.0, 2.0, 0.5)));
    let top = face(&d, s, "Deckel");
    let mut frame = Frame::WORLD;
    frame.origin.z = 20.0;
    let mut sketch = Sketch::new(frame, "Skizze", Tolerance::default());
    let ids = [(15.0, 30.0), (45.0, 90.0)].map(|(x, y)| sketch.add_point(x, y).unwrap());
    let sketch = FeatureKind::Sketch(SketchFeature {
        sketch,
        plane: SketchPlane::OnFace(top),
        copies: vec![],
        formulas: Default::default(),
        text_formulas: Default::default(),
    });
    let sk = add(&mut d, "Skizze", sketch);
    let mut h = spec(&d, s, HolePoint::Free(DVec2::ZERO), HoleExtent::All);
    h.placement = HolePlacement::FromSketch(ids.map(|p| (sk, p)).to_vec());
    let through = drill_in(&mut d, h);
    has_volume(&d, through, BLOCK - 2.0 * circle(10.0) * 20.0);

    // „Bis“ zur Unterseite einer verschobenen Kopie, die 10 mm höher liegt.
    let mut d = Document::new();
    let a = block(&mut d, DVec3::ZERO);
    let c = copied(&mut d, a);
    let c = moved(&mut d, c, by(v(200.0, 0.0, 10.0)));
    let target = HoleTarget::Base(PlaneBase::Face(face(&d, c, "Boden")));
    let point = HolePoint::Free(DVec2::ZERO);
    let mut h = spec(&d, a, point, HoleExtent::To { target });
    let HolePlacement::AtPoint { edges, .. } = &mut h.placement else {
        unreachable!()
    };
    edges.push(HoleEdge {
        edge: top_edge(&d, a, -DVec3::X),
        distance: 20.0,
        opposite: false,
    });
    edges.push(HoleEdge {
        edge: top_edge(&d, a, -DVec3::Y),
        distance: 20.0,
        opposite: false,
    });
    h.participants = Participants::Fixed(vec![a]);
    let h = drill_in(&mut d, h);
    has_volume(&d, h, BLOCK - circle(10.0) * 30.0);
}

/// Ovaler Zylinder (Halbachsen 40 und 20, 40 hoch): Die ebene Oberseite nimmt eine Bohrung in ihrer
/// Mitte; bis zur ovalen Seite geht es nicht, und die Meldung nennt sie.
#[test]
fn oval_bodies_take_a_hole_but_are_no_target() {
    let mut d = Document::new();
    let kind = FeatureKind::Cylinder {
        radius: 20.0,
        height: 40.0,
        origin: DVec3::ZERO,
    };
    let a = body(add(&mut d, "Zylinder", kind), 0);
    let s = scaled(&mut d, a, ScaleFactors::Axes(v(2.0, 1.0, 1.0)));
    let solid = d.body(s).unwrap();
    let (side, _) = solid
        .faces
        .iter()
        .find(|(_, f)| matches!(f.surface, Surface::EllipticCylinder { .. }))
        .expect("ovale Seite");
    let side = FaceRef::from_face(solid, side, &Tolerance::default()).unwrap();
    let rim = solid
        .edges
        .iter()
        .find_map(|(id, e)| {
            let edge = EdgeRef::from_edge(solid, id, &Tolerance::default()).ok()?;
            let top = e.curve.point(e.t0).z > 39.0 && e.curve.point(e.t1).z > 39.0;
            top.then_some(edge)
        })
        .expect("Rand oben");
    let center = HolePoint::Center(CenterRef::Edge(rim));
    let full = PI * 40.0 * 20.0 * 40.0;
    let mut bare = d.clone();
    let through = spec(&d, s, center, HoleExtent::All);
    let h = drill_in(&mut d, through);
    has_volume(&d, h, full - circle(10.0) * 40.0);

    let mut other = d.clone();
    let b = block(&mut other, v(200.0, 0.0, 0.0));
    let target = HoleTarget::Base(PlaneBase::Face(side.clone()));
    let bad = spec(
        &other,
        b,
        HolePoint::Free(DVec2::ZERO),
        HoleExtent::To { target },
    );
    let id = other
        .add_feature("Bohrung", FeatureKind::Hole(Box::new(bad)))
        .unwrap();
    let FeatureStatus::Error(e) = &other.feature(id).unwrap().status else {
        panic!("Fehler erwartet");
    };
    let want = tr!("hole-error-target-elliptic", face = role_label(&side.role));
    assert!(e.contains(&want), "{e}");
    assert!(!role_label(&side.role).is_empty());

    // Von der Mitte durch die ovale Seite nach außen.
    let mut cross = spec(&d, s, HolePoint::Free(DVec2::ZERO), HoleExtent::All);
    cross.placement = HolePlacement::AtPoint {
        plane: PlaneBase::Standard(StandardPlane::YZ),
        point: HolePoint::Free(DVec2::new(0.0, 20.0)),
        edges: vec![],
    };
    let id = bare
        .add_feature("Bohrung", FeatureKind::Hole(Box::new(cross)))
        .unwrap();
    ok(&bare, id);
    let got = volume(&bare, body(id, 0));
    // Tiefe 40·√(1 − y²/20²) über dem Kreis, entwickelt bis y⁴.
    let depth = 40.0 * (1.0 - 25.0 / 4.0 / 800.0 - 625.0 / 8.0 / (8.0 * 160_000.0));
    let want = circle(10.0) * depth;
    assert!(
        (full - got - want).abs() < 0.01,
        "{}, erwartet {want}",
        full - got
    );
}

// ---- Gebohrter Körper danach geändert ----------------------------------------------------------

#[test]
fn a_drilled_body_takes_its_hole_along() {
    let mut d = Document::new();
    let a = block(&mut d, DVec3::ZERO);
    let h = at_edges(&mut d, a, HoleTap::None, 12.0);
    let hole = circle(10.0) * 12.0;
    let full = BLOCK - hole;

    let m = moved(&mut d, h, tilt());
    has_volume(&d, m, full);
    // (20, 15, z) → (120, −z, 15)
    let w = wall_at(&d, m);
    near(v(w.x, 0.0, w.z), v(120.0, 0.0, 15.0));
    let c = copied(&mut d, m);
    has_volume(&d, c, full);
    let align = Motion::Align {
        from: AlignRef::Face(face(&d, c, "Bohrung 0 Boden")),
        to: AlignRef::Point(PointRef::Origin),
        flip: false,
        quarter_turns: 0,
    };
    let al = moved(&mut d, c, align);
    has_volume(&d, al, full);
    let u = scaled(&mut d, al, ScaleFactors::Uniform(0.5));
    has_volume(&d, u, full / 8.0);
    let n = scaled(&mut d, m, ScaleFactors::Axes(v(2.0, 1.0, 3.0)));
    has_volume(&d, n, full * 6.0);

    // Die Bohrung wird tiefer: alle folgen, die Bezüge auf ihre Flächen halten.
    d.update(h.feature, |k| match k {
        FeatureKind::Hole(h) => h.extent = HoleExtent::Distance(20.0),
        _ => unreachable!(),
    })
    .unwrap();
    for r in [m, c, al, u, n] {
        ok(&d, r.feature);
    }
    let full = BLOCK - circle(10.0) * 20.0;
    has_volume(&d, u, full / 8.0);
    has_volume(&d, n, full * 6.0);

    let name = d.removal_name(n);
    add(&mut d, &name, FeatureKind::RemoveBody { body: n });
    let left: Vec<BodyRef> = d.visible_bodies().iter().map(|b| b.body).collect();
    assert_eq!(left, [u]);
}

/// Ende, Kette und Kennung gehen durch die Bohrung wie durch jeden anderen Schritt.
#[test]
fn end_chain_and_key_run_through_the_hole() {
    let mut d = Document::new();
    let a = block(&mut d, DVec3::ZERO);
    let b = block(&mut d, v(0.0, 0.0, -40.0));
    // Durch beide Körper: zwei Ergebnisse.
    let mut h = spec(&d, a, HolePoint::Free(DVec2::ZERO), HoleExtent::All);
    let HolePlacement::AtPoint { edges, .. } = &mut h.placement else {
        unreachable!()
    };
    for out in [-DVec3::X, -DVec3::Y] {
        edges.push(HoleEdge {
            edge: top_edge(&d, a, out),
            distance: 20.0,
            opposite: false,
        });
    }
    let first = drill_in(&mut d, h);
    let hole = first.feature;
    assert_eq!(d.visible_bodies().len(), 2);
    let of = |d: &Document, r: BodyRef| {
        let key = d.body_key(r);
        (0..2)
            .map(|i| body(hole, i))
            .find(|x| d.body_key(*x) == key)
            .unwrap()
    };
    let (ha, hb) = (of(&d, a), of(&d, b));
    let mb = moved(&mut d, hb, by(v(0.0, 0.0, -10.0)));
    let ends = d.body_ends();
    assert_eq!((ends.end(a), ends.end(b)), (ha, mb));
    let mut steps = d.ends_of_step(hole);
    steps.sort_by_key(|r| r.feature);
    assert_eq!(steps, [ha, mb]);
    assert_eq!(d.body_key(mb), d.body_key(b));
    assert!(d.body_chain(mb).contains(&hole));
    assert!(!d.body_chain(ha).contains(&mb.feature));
}

/// Der Name einer Bohrungsfläche ist an der Kopie derselbe.
#[test]
fn a_copied_face_keeps_the_name_of_the_hole() {
    let mut d = Document::new();
    let a = block(&mut d, DVec3::ZERO);
    let h = at_edges(&mut d, a, HoleTap::None, 12.0);
    let c = copied(&mut d, h);
    let c = copied(&mut d, c);
    let (own, copy) = (face(&d, h, "Bohrung 0 Wand"), face(&d, c, "Bohrung 0 Wand"));
    assert_ne!(own.role, copy.role);
    assert_eq!(role_label(&own.role), role_label(&copy.role));
}

/// Der Zielkörper wird nur gelesen. Ein Schritt, der ihn verbraucht, rückt deshalb nicht davor.
#[test]
fn the_target_body_is_read_by_the_hole() {
    let mut d = Document::new();
    let a = block(&mut d, DVec3::ZERO);
    let b = block(&mut d, v(200.0, 0.0, 10.0));
    let target = HoleTarget::Base(PlaneBase::Face(face(&d, b, "Boden")));
    let point = HolePoint::Free(DVec2::ZERO);
    let mut h = spec(&d, a, point, HoleExtent::To { target });
    h.participants = Participants::Fixed(vec![a]);
    let h = drill_in(&mut d, h).feature;
    let m = moved(&mut d, b, by(v(0.0, 0.0, 7.0))).feature;
    let got = d.check_move(&[m], DropTarget::Before(h), DropGroup::Outside);
    assert!(
        matches!(got, Err(MoveRefusal::BodyConsumed { reader, consumer }) if reader == h && consumer == m),
        "{got:?}"
    );
}

// ---- Kosmetische Gewinde -----------------------------------------------------------------------

/// Beginn und Ende der Achse eines Gewindes, wo der Körper jetzt steht.
fn line(t: &CosmeticThread) -> (DVec3, DVec3) {
    let at = |depth: f64| t.placed.transform_point3(t.origin + t.dir * depth);
    (at(t.start), at(t.end))
}

/// Liegt das Gewinde auf einer Bohrungswand seines Körpers?
#[track_caller]
fn on_wall(d: &Document, t: &CosmeticThread) {
    let s: &Solid = d.body(t.body).unwrap();
    let side = t.dir.any_orthonormal_vector();
    for (k, depth) in [t.start, t.end].into_iter().enumerate() {
        for i in 0..12 {
            let turn = planora_math::DQuat::from_axis_angle(t.dir, i as f64 * PI / 6.0);
            let p = t.origin + t.dir * depth + turn * side * t.radius;
            let p = t.placed.transform_point3(p);
            let hit = s.faces.iter().any(|(_, f)| {
                let wall = |x: &FaceTag| base_role(&x.role).ends_with("Wand");
                f.tag.as_ref().is_some_and(wall) && f.surface.implicit(p).abs() < 1e-6
            });
            assert!(hit, "Ende {k}, Punkt {i}: {p}");
        }
    }
}

#[test]
fn threads_follow_their_body_through_every_step() {
    let mut d = Document::new();
    let a = block(&mut d, DVec3::ZERO);
    let h = at_edges(&mut d, a, m10(), 12.0);
    let [t0] = cosmetic_threads(&d)[..] else {
        panic!("ein Gewinde")
    };
    assert_eq!(t0.placed, DMat4::IDENTITY);

    let m = moved(&mut d, h, tilt());
    let [t] = cosmetic_threads(&d)[..] else {
        panic!("ein Gewinde")
    };
    assert_eq!((t.feature, t.body), (h.feature, m));
    let (start, end) = line(&t);
    near(start, v(120.0, -40.0, 15.0));
    near(end, v(120.0, -28.0, 15.0));
    on_wall(&d, &t);
    // Die Angaben der Bohrung bleiben, wie sie sind.
    assert_eq!(
        (t.radius, t.pitch, t.start, t.end),
        (t0.radius, t0.pitch, t0.start, t0.end)
    );
    assert_eq!(t.radius, drill() / 2.0);

    // Ungleich gestreckt: Die Wand ist oval, die Linie auch.
    let n = scaled(&mut d, m, ScaleFactors::Axes(v(2.0, 1.0, 3.0)));
    let [t] = cosmetic_threads(&d)[..] else {
        panic!("ein Gewinde")
    };
    assert_eq!(t.body, n);
    let (start, end) = line(&t);
    near(start, v(240.0, -40.0, 45.0));
    near(end, v(240.0, -28.0, 45.0));
    on_wall(&d, &t);

    // Die Kopie hat ihr eigenes und nimmt es mit.
    let c = copied(&mut d, n);
    let c = moved(&mut d, c, by(v(0.0, 0.0, 500.0)));
    let all = cosmetic_threads(&d);
    let bodies: Vec<BodyRef> = all.iter().map(|t| t.body).collect();
    assert_eq!(bodies, [n, c]);
    for t in &all {
        on_wall(&d, t);
    }
    near(line(&all[1]).0, v(240.0, -40.0, 545.0));

    // Entfernt: kein Gewinde mehr. Die Kopie behält ihres.
    let name = d.removal_name(n);
    add(&mut d, &name, FeatureKind::RemoveBody { body: n });
    let bodies: Vec<BodyRef> = cosmetic_threads(&d).iter().map(|t| t.body).collect();
    assert_eq!(bodies, [c]);
}

/// Schräg zur Streckung: Kegeliges Gewinde in einem gedrehten, dann ungleich gestreckten Körper.
#[test]
fn a_tilted_thread_is_stretched_with_its_wall() {
    let mut d = Document::new();
    let a = block(&mut d, DVec3::ZERO);
    let h = at_edges(&mut d, a, m10(), 12.0);
    let turn = Motion::Free {
        rotation: planora_math::DQuat::from_rotation_y(0.5),
        translation: v(1.0, 2.0, 3.0),
    };
    let m = moved(&mut d, h, turn);
    let s = scaled(&mut d, m, ScaleFactors::Axes(v(1.0, 1.0, 2.0)));
    let [t] = cosmetic_threads(&d)[..] else {
        panic!("ein Gewinde")
    };
    assert_eq!(t.body, s);
    assert!(
        (t.start, t.end) == (0.0, 12.0) || (t.end - 12.0).abs() < 1e-6,
        "{t:?}"
    );
    on_wall(&d, &t);
}

fn union(d: &mut Document, target: BodyRef, tool: BodyRef) -> BodyRef {
    let kind = FeatureKind::Boolean {
        target,
        tool,
        op: BoolOp::Union,
    };
    body(add(d, "Vereinigen", kind), 0)
}

/// Mit der eigenen Kopie vereinigt: Der eine Körper hat beide Gewinde.
#[test]
fn a_body_joined_with_its_copy_has_both_threads() {
    let mut d = Document::new();
    let a = block(&mut d, DVec3::ZERO);
    let h = at_edges(&mut d, a, m10(), 12.0);
    let c = copied(&mut d, h);
    let c = moved(&mut d, c, by(v(60.0, 0.0, 0.0)));
    let u = union(&mut d, h, c);
    let all = cosmetic_threads(&d);
    let mut x: Vec<f64> = all.iter().map(|t| line(t).0.x.round()).collect();
    x.sort_by(f64::total_cmp);
    assert_eq!(x, [20.0, 80.0]);
    for t in &all {
        assert_eq!(t.body, u);
        on_wall(&d, t);
    }
}

/// Eine Bohrung durch zwei Körper; der untere rückt nach unten, dann verbindet sie ein dritter. Beide
/// Hälften der Wand liegen auf derselben Achse, jede hat ihr Gewinde an ihrem Platz.
#[test]
fn halves_of_one_wall_keep_their_own_way() {
    let mut d = Document::new();
    let a = block(&mut d, DVec3::ZERO);
    let b = block(&mut d, v(0.0, 0.0, -40.0));
    let mut h = spec(&d, a, HolePoint::Free(DVec2::ZERO), HoleExtent::All);
    h.tap = m10();
    let HolePlacement::AtPoint { edges, .. } = &mut h.placement else {
        unreachable!()
    };
    for out in [-DVec3::X, -DVec3::Y] {
        edges.push(HoleEdge {
            edge: top_edge(&d, a, out),
            distance: 20.0,
            opposite: false,
        });
    }
    let hole = drill_in(&mut d, h).feature;
    let of = |d: &Document, r: BodyRef| {
        let all = [body(hole, 0), body(hole, 1)];
        *all.iter()
            .find(|x| d.body_key(**x) == d.body_key(r))
            .unwrap()
    };
    let (ha, hb) = (of(&d, a), of(&d, b));
    let mb = moved(&mut d, hb, by(v(0.0, 0.0, -10.0)));
    let bridge = FeatureKind::Box {
        size: v(10.0, 60.0, 90.0),
        origin: v(60.0, 0.0, -50.0),
    };
    let bridge = body(add(&mut d, "Steg", bridge), 0);
    let u = union(&mut d, ha, bridge);
    let u = union(&mut d, u, mb);
    let all = cosmetic_threads(&d);
    let mut z: Vec<(f64, f64)> = all
        .iter()
        .map(|t| {
            let (start, end) = line(t);
            (start.z.round(), end.z.round())
        })
        .collect();
    z.sort_by(|a, b| b.0.total_cmp(&a.0));
    assert_eq!(z, [(40.0, 0.0), (-10.0, -50.0)]);
    assert!(all.iter().all(|t| t.body == u));
}
