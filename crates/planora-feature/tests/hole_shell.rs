//! Bohrung (TP 11) und Schale (TP 13) zusammen: Volumen in beiden Reihenfolgen, Umhängen beim
//! Bearbeiten und Namen der Wände. Der Quader ist 60×60×40 mit einer Ecke im Ursprung.

use planora_feature::*;
use planora_i18n::{english, german, with_lang};
use planora_kernel::{Surface, validate};
use planora_math::{DVec3, Frame, Tolerance};
use planora_sketch::model::{PointId, Sketch};

const PI: f64 = std::f64::consts::PI;
const FULL: f64 = 60.0 * 60.0 * 40.0;

fn body(feature: FeatureId, index: usize) -> BodyRef {
    BodyRef { feature, index }
}

#[track_caller]
fn assert_ok(d: &Document, id: FeatureId) {
    assert_eq!(d.feature(id).unwrap().status, FeatureStatus::Ok);
}

#[track_caller]
fn assert_volume(d: &Document, r: BodyRef, want: f64) {
    assert_ok(d, r.feature);
    let s = d.body(r).expect("Körper fehlt");
    validate(s).unwrap();
    let got = planora_measure::mass_properties(s, 1e-9, &|| false)
        .unwrap()
        .volume;
    assert!((got - want).abs() <= 1e-6 * want, "{got}, erwartet {want}");
}

fn quader(d: &mut Document, x: f64, z: f64) -> BodyRef {
    let kind = FeatureKind::Box {
        size: DVec3::new(60.0, 60.0, 40.0),
        origin: DVec3::new(x, 0.0, z),
    };
    body(d.add_feature("Quader", kind).unwrap(), 0)
}

/// Die waagerechte, nach oben gerichtete Fläche von `r` in der Höhe `z`.
fn up_face(d: &Document, r: BodyRef, z: f64) -> FaceRef {
    let solid = d.body(r).unwrap();
    let mut hits = solid.faces.iter().filter(|(id, _)| {
        planora_sketch::plane_of_face(solid, *id)
            .is_some_and(|p| p.z.dot(DVec3::Z) > 0.999 && (p.origin.z - z).abs() < 1e-9)
    });
    let (id, _) = hits.next().expect("keine Fläche");
    assert!(hits.next().is_none(), "nicht eindeutig");
    FaceRef::from_face(solid, id, &Tolerance::default()).unwrap()
}

/// Skizze auf dieser Fläche mit einem Punkt bei (`x`, 30), gemessen ab ihrer Ecke.
fn point(d: &mut Document, r: BodyRef, z: f64, x: f64) -> (FeatureId, PointId) {
    let plane = SketchPlane::OnFace(up_face(d, r, z));
    let mut frame = Frame::WORLD;
    frame.origin.z = z;
    let mut sketch = Sketch::new(frame, "Skizze", Tolerance::default());
    let p = sketch.add_point(x, 30.0).unwrap();
    let kind = FeatureKind::Sketch(SketchFeature {
        sketch,
        plane,
        copies: vec![],
        formulas: Default::default(),
        text_formulas: Default::default(),
    });
    let s = d.add_feature("Skizze", kind).unwrap();
    assert_ok(d, s);
    (s, p)
}

fn hole(at: (FeatureId, PointId), diameter: f64, extent: HoleExtent) -> HoleFeature {
    HoleFeature {
        placement: HolePlacement::FromSketch(vec![at]),
        shape: HoleShape::Simple,
        tap: HoleTap::None,
        diameter,
        tip_angle: Some(118.0),
        extent,
        flip: false,
        participants: Participants::Auto,
        kept: Vec::new(),
    }
}

fn drill(d: &mut Document, h: &HoleFeature) -> FeatureId {
    d.add_feature("Bohrung", FeatureKind::Hole(Box::new(h.clone())))
        .unwrap()
}

fn set_hole(d: &mut Document, id: FeatureId, h: &HoleFeature) {
    d.update(id, |k| *k = FeatureKind::Hole(Box::new(h.clone())))
        .unwrap();
}

/// Scharfkantige Schale, 2 mm dick, ohne Öffnung.
fn spec(bodies: &[BodyRef], direction: ShellDirection) -> ShellSpec {
    let target = |b: &BodyRef| ShellTarget {
        body: *b,
        faces: vec![],
    };
    ShellSpec {
        targets: bodies.iter().map(target).collect(),
        tangent_chain: true,
        kind: ShellKind::Sharp,
        direction,
        inside: 2.0,
        outside: 2.0,
    }
}

fn shell(d: &mut Document, s: &ShellSpec) -> FeatureId {
    d.add_feature("Schale", FeatureKind::Shell(s.clone()))
        .unwrap()
}

fn set_shell(d: &mut Document, id: FeatureId, s: &ShellSpec) {
    d.update(id, |k| *k = FeatureKind::Shell(s.clone()))
        .unwrap();
}

/// Hohlraum des Quaders bei der Wanddicke `t`.
fn cavity(t: f64) -> f64 {
    (60.0 - 2.0 * t).powi(2) * (40.0 - 2.0 * t)
}

#[test]
fn a_hole_in_a_shelled_body_cuts_its_walls() {
    let mut d = Document::new();
    let q = quader(&mut d, 0.0, 0.0);
    let mut s = spec(&[q], ShellDirection::Inside);
    let f = shell(&mut d, &s);
    let at = point(&mut d, body(f, 0), 40.0, 30.0);
    let mut h = hole(at, 10.0, HoleExtent::All);
    let id = drill(&mut d, &h);
    // „Alle“ durchbohrt Deckel und Boden, „Abstand“ nur den Deckel.
    assert_volume(&d, body(id, 0), FULL - cavity(2.0) - PI * 25.0 * 4.0);
    h.extent = HoleExtent::Distance(10.0);
    set_hole(&mut d, id, &h);
    assert_volume(&d, body(id, 0), FULL - cavity(2.0) - PI * 25.0 * 2.0);
    // Eine dickere Wand: Die Bohrung folgt.
    s.inside = 3.0;
    set_shell(&mut d, f, &s);
    assert_volume(&d, body(id, 0), FULL - cavity(3.0) - PI * 25.0 * 3.0);
}

#[test]
fn a_hole_from_the_inner_floor_of_an_open_shell() {
    let mut d = Document::new();
    let q = quader(&mut d, 0.0, 0.0);
    let mut s = spec(&[q], ShellDirection::Inside);
    s.targets[0].faces = vec![up_face(&d, q, 40.0)];
    let f = shell(&mut d, &s);
    let at = point(&mut d, body(f, 0), 2.0, 30.0);
    let id = drill(&mut d, &hole(at, 10.0, HoleExtent::All));
    let open = FULL - 56.0 * 56.0 * 38.0;
    assert_volume(&d, body(id, 0), open - PI * 25.0 * 2.0);
}

#[test]
fn shelling_after_a_through_hole_walls_the_hole() {
    let inside = |r: f64| {
        let hollow = cavity(2.0) - PI * (r + 2.0).powi(2) * 36.0;
        FULL - PI * r * r * 40.0 - hollow
    };
    let outside = |r: f64| {
        let outer = 64.0 * 64.0 * 44.0 - PI * (r - 2.0).powi(2) * 44.0;
        outer - (FULL - PI * r * r * 40.0)
    };
    let cases: [(ShellDirection, &dyn Fn(f64) -> f64); 2] = [
        (ShellDirection::Inside, &inside),
        (ShellDirection::Outside, &outside),
    ];
    for (direction, want) in cases {
        let mut d = Document::new();
        let q = quader(&mut d, 0.0, 0.0);
        let at = point(&mut d, q, 40.0, 30.0);
        let id = drill(&mut d, &hole(at, 10.0, HoleExtent::All));
        let f = shell(&mut d, &spec(&[body(id, 0)], direction));
        assert_volume(&d, body(f, 0), want(5.0));
        set_hole(&mut d, id, &hole(at, 12.0, HoleExtent::All));
        assert_volume(&d, body(f, 0), want(6.0));
    }
}

/// Quader mit Sackbohrung Ø 8, 20 tief, Spitze 118°, dann innen 2 mm ausgehöhlt.
fn blind(kind: ShellKind) -> (Document, FeatureId) {
    let mut d = Document::new();
    let q = quader(&mut d, 0.0, 0.0);
    let at = point(&mut d, q, 40.0, 30.0);
    let id = drill(&mut d, &hole(at, 8.0, HoleExtent::Distance(20.0)));
    let mut s = spec(&[body(id, 0)], ShellDirection::Inside);
    s.kind = kind;
    let f = shell(&mut d, &s);
    (d, f)
}

/// Halber Winkel der Spitze.
fn half() -> f64 {
    59.0_f64.to_radians()
}

/// Volumen des Quaders mit der Sackbohrung.
fn drilled() -> f64 {
    FULL - PI * 16.0 * 20.0 - PI * 16.0 * (4.0 / half().tan()) / 3.0
}

#[test]
fn rounded_shell_around_a_blind_hole_with_a_tip() {
    let (d, f) = blind(ShellKind::Rounded);
    // Die Wand um das Loch bis z = 38, von unten: Kugelkappe an der Spitze, Kegel, Ringstück an
    // der Schulter, Zylinder. Radius je Höhe, Volumen durch Aufsummieren.
    let (sin, cos) = half().sin_cos();
    let tip = 20.0 - 4.0 / half().tan();
    let radius = |z: f64| {
        if z < tip - 2.0 * sin {
            (4.0 - (z - tip).powi(2)).max(0.0).sqrt()
        } else if z < 20.0 - 2.0 * sin {
            2.0 * cos + (z - tip + 2.0 * sin) * half().tan()
        } else if z < 20.0 {
            4.0 + (4.0 - (z - 20.0).powi(2)).sqrt()
        } else {
            6.0
        }
    };
    let low = tip - 2.0;
    let n = 200_000;
    let step = (38.0 - low) / n as f64;
    let wall: f64 = (0..n)
        .map(|i| PI * radius(low + (i as f64 + 0.5) * step).powi(2) * step)
        .sum();
    assert_volume(&d, body(f, 0), drilled() - (cavity(2.0) - wall));
}

/// Scharfkantig nach innen: Die Wand um das Loch ist der versetzte Zylinder mit versetztem Kegel.
#[test]
fn sharp_shell_around_a_blind_hole_with_a_tip() {
    let (d, f) = blind(ShellKind::Sharp);
    assert_ok(&d, f);
    let apex = 20.0 - 4.0 / half().tan() - 2.0 / half().sin();
    let cone = 6.0 / half().tan();
    let wall = PI * 36.0 * (38.0 - apex - cone) + PI * 36.0 * cone / 3.0;
    assert_volume(&d, body(f, 0), drilled() - (cavity(2.0) - wall));
}

/// Flacher Boden, Loch ganz durch und Wand nach außen.
#[test]
fn sharp_shells_around_other_holes() {
    let run = |tip: Option<f64>, extent: HoleExtent, direction| {
        let mut d = Document::new();
        let q = quader(&mut d, 0.0, 0.0);
        let at = point(&mut d, q, 40.0, 30.0);
        let mut h = hole(at, 8.0, extent);
        h.tip_angle = tip;
        let id = drill(&mut d, &h);
        let f = shell(&mut d, &spec(&[body(id, 0)], direction));
        assert_ok(&d, f);
        validate(d.body(body(f, 0)).unwrap()).unwrap();
    };
    run(None, HoleExtent::Distance(20.0), ShellDirection::Inside);
    run(Some(118.0), HoleExtent::All, ShellDirection::Inside);
    run(
        Some(118.0),
        HoleExtent::Distance(20.0),
        ShellDirection::Outside,
    );
}

/// Bohrung vor einer Schale: Reicht sie nach dem Bearbeiten in deren Körper, meint die Schale den
/// gebohrten Körper; der Rückweg stellt den alten Stand her.
#[test]
fn a_hole_takes_in_the_body_of_a_later_shell() {
    for fixed in [false, true] {
        let mut d = Document::new();
        let a = quader(&mut d, 0.0, 0.0);
        let b = quader(&mut d, 0.0, -50.0);
        let at = point(&mut d, a, 40.0, 30.0);
        let mut short = hole(at, 10.0, HoleExtent::Distance(20.0));
        let mut long = hole(at, 10.0, HoleExtent::All);
        if fixed {
            short.participants = Participants::Fixed(vec![a]);
            long.participants = Participants::Fixed(vec![a, b]);
        }
        let id = drill(&mut d, &short);
        let f = shell(&mut d, &spec(&[b], ShellDirection::Inside));
        assert_volume(&d, body(f, 0), FULL - cavity(2.0));
        let start = d.snapshot();

        set_hole(&mut d, id, &long);
        assert_ok(&d, id);
        let hollow = cavity(2.0) - PI * 49.0 * 36.0;
        assert_volume(&d, body(f, 0), FULL - PI * 25.0 * 40.0 - hollow);
        assert_eq!(d.body_refs_of(f), vec![body(id, 1)]);
        d.check_invariants().unwrap();

        set_hole(&mut d, id, &short);
        assert_volume(&d, body(f, 0), FULL - cavity(2.0));
        assert!(d.snapshot().same_content(&start), "wie vor dem Bearbeiten");
    }
}

/// Umgekehrt: Eine Schale nimmt den Körper einer späteren Bohrung auf.
#[test]
fn a_shell_takes_in_the_body_of_a_later_hole() {
    let mut d = Document::new();
    let a = quader(&mut d, 0.0, 0.0);
    let b = quader(&mut d, 100.0, 0.0);
    let f = shell(&mut d, &spec(&[a], ShellDirection::Inside));
    let at = point(&mut d, b, 40.0, 30.0);
    let mut h = hole(at, 10.0, HoleExtent::All);
    h.participants = Participants::Fixed(vec![b]);
    let id = drill(&mut d, &h);
    assert_volume(&d, body(id, 0), FULL - PI * 25.0 * 40.0);
    let start = d.snapshot();

    set_shell(&mut d, f, &spec(&[a, b], ShellDirection::Inside));
    assert_volume(&d, body(id, 0), FULL - cavity(2.0) - PI * 25.0 * 4.0);
    d.check_invariants().unwrap();

    set_shell(&mut d, f, &spec(&[a], ShellDirection::Inside));
    assert_volume(&d, body(id, 0), FULL - PI * 25.0 * 40.0);
    assert!(d.snapshot().same_content(&start), "wie vor dem Aufnehmen");
}

/// Alle Zonen einer Bohrung in allen Marken der Schale, in der Form anderer Flächen („Wand 1,
/// innen“).
#[test]
fn shell_marks_of_every_hole_zone_are_readable() {
    let zones = [
        ("Wand", "Wall"),
        ("Senkung", "Recess"),
        ("Senkboden", "Recess Floor"),
        ("Verjüngung", "Taper"),
        ("Spitze", "Tip"),
        ("Boden", "Bottom"),
        ("Deckel", "Top"),
    ];
    for (de, en) in zones {
        let mark = format!("Bohrung 2.0 {de}");
        let name = format!("Hole 2.0 {en}");
        let cases = [
            (
                format!("innen/3/{mark}"),
                format!("{mark}, innen"),
                format!("{name}, inside"),
            ),
            (
                format!("aussen/3/{mark}"),
                format!("{mark}, außen"),
                format!("{name}, outside"),
            ),
            (
                format!("rand/3/{mark}"),
                format!("{mark}, Rand"),
                format!("{name}, rim"),
            ),
            (
                format!("kante/0/Deckel|3/{mark}"),
                format!("Kante Deckel / {mark}"),
                format!("Edge Top / {name}"),
            ),
            (
                format!("ecke/3/{mark}|0/Wand 4|0/Boden"),
                format!("Ecke {mark} / Wand 4 / Boden"),
                format!("Corner {name} / Wall 4 / Bottom"),
            ),
            // Schale einer Schale und Körper eines Verbunds.
            (
                format!("innen/5/aussen/3/{mark}"),
                format!("{mark}, außen, innen"),
                format!("{name}, outside, inside"),
            ),
            (
                format!("innen/5/korpus/{mark}"),
                format!("korpus: {mark}, innen"),
                format!("korpus: {name}, inside"),
            ),
        ];
        for (role, german_name, english_name) in cases {
            with_lang(&german(), || assert_eq!(role_label(&role), german_name));
            with_lang(&english(), || assert_eq!(role_label(&role), english_name));
        }
    }
}

/// Die echten Marken: Innen- und Außenwände einer Bohrung nach der Schale.
#[test]
fn walls_of_a_shelled_hole_have_readable_names() {
    for (direction, word) in [
        (ShellDirection::Inside, "innen"),
        (ShellDirection::Outside, "außen"),
    ] {
        let mut d = Document::new();
        let q = quader(&mut d, 0.0, 0.0);
        let at = point(&mut d, q, 40.0, 30.0);
        let id = drill(&mut d, &hole(at, 10.0, HoleExtent::All));
        let f = shell(&mut d, &spec(&[body(id, 0)], direction));
        let solid = d.body(body(f, 0)).unwrap();
        let names: Vec<String> = solid
            .faces
            .iter()
            .filter_map(|(_, face)| face.tag.as_ref())
            .map(|t| with_lang(&german(), || role_label(&t.role)))
            .collect();
        let hit = |n: &String| n.starts_with("Bohrung ") && n.ends_with(&format!(" Wand, {word}"));
        assert!(names.iter().any(hit), "{names:?}");
        assert!(names.iter().all(|n| !n.contains('/')), "{names:?}");
    }
}

/// „Fläche versetzen“ (TP 13) an der Wand einer Sackbohrung mit Spitze: Das Loch wird weiter oder
/// enger, der Kegel des Bodens wächst mit oder wird kürzer.
#[test]
fn offsetting_the_wall_of_a_blind_hole_changes_its_radius() {
    for distance in [-1.0, 1.0] {
        let mut d = Document::new();
        let q = quader(&mut d, 0.0, 0.0);
        let at = point(&mut d, q, 40.0, 30.0);
        let id = drill(&mut d, &hole(at, 8.0, HoleExtent::Distance(20.0)));
        let solid = d.body(body(id, 0)).unwrap();
        let is_wall = |f: &planora_kernel::Face| matches!(f.surface, Surface::Cylinder { .. });
        let (wall, _) = solid.faces.iter().find(|(_, f)| is_wall(f)).unwrap();
        let faces = vec![FaceRef::from_face(solid, wall, &Tolerance::default()).unwrap()];
        let body_ref = body(id, 0);
        let picks = vec![FacePick {
            body: body_ref,
            faces,
        }];
        let kind = FeatureKind::OffsetFaces(OffsetFacesSpec { picks, distance });
        let f = d.add_feature("Versetzen", kind).unwrap();
        // Die Kegelspitze bleibt, wo sie war; der Zylinder endet am Kegel.
        let r = 4.0 - distance;
        let cone = r / half().tan();
        let cylinder = 20.0 + 4.0 / half().tan() - cone;
        let gone = PI * r * r * (cylinder + cone / 3.0);
        assert_volume(&d, body(f, 0), FULL - gone);
    }
}
