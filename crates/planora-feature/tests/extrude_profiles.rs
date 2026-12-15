//! Profile aus ebenen Körperflächen und dünne Extrusion (TP 5a, Task 5).

use planora_feature::*;
use planora_i18n::tr;
use planora_kernel::Solid;
use planora_math::{DVec2, DVec3, Frame, Tolerance};
use planora_mesh::{TessellationOptions, mass_properties, tessellate};
use planora_sketch::model::{CurveId, Sketch};

fn volume(s: &Solid) -> f64 {
    let options = TessellationOptions {
        chord_tolerance: 1e-3,
    };
    mass_properties(&tessellate(s, &options).unwrap()).volume
}

fn range(s: &Solid, axis: fn(DVec3) -> f64) -> (f64, f64) {
    let vs: Vec<f64> = s.vertices.iter().map(|(_, v)| axis(v.point)).collect();
    (
        vs.iter().cloned().fold(f64::MAX, f64::min),
        vs.iter().cloned().fold(f64::MIN, f64::max),
    )
}

fn close(a: f64, b: f64, rel: f64) -> bool {
    (a - b).abs() <= rel * b.abs().max(1.0)
}

fn assert_range(s: &Solid, axis: fn(DVec3) -> f64, lo: f64, hi: f64) {
    let (a, b) = range(s, axis);
    assert!(
        close(a, lo, 1e-6) && close(b, hi, 1e-6),
        "[{a}, {b}] statt [{lo}, {hi}]"
    );
}

fn assert_volume(s: &Solid, want: f64, rel: f64) {
    let got = volume(s);
    assert!(close(got, want, rel), "Volumen {got} statt {want}");
}

fn bodies_of(d: &Document, e: FeatureId) -> Vec<&Solid> {
    d.visible_bodies()
        .into_iter()
        .filter(|v| v.body.feature == e)
        .map(|v| v.solid)
        .collect()
}

fn body_of(d: &Document, e: FeatureId) -> &Solid {
    let b = bodies_of(d, e);
    assert_eq!(b.len(), 1, "{:?}", d.feature(e).unwrap().status);
    b[0]
}

fn assert_ok(d: &Document, e: FeatureId) {
    assert_eq!(d.feature(e).unwrap().status, FeatureStatus::Ok);
}

fn assert_error(d: &Document, e: FeatureId, key_text: &str) {
    match &d.feature(e).unwrap().status {
        FeatureStatus::Error(m) => assert!(m.contains(key_text), "{m}"),
        s => panic!("{s:?}"),
    }
}

// ---------------------------------------------------------------------------------------------
// Flächen als Profil
// ---------------------------------------------------------------------------------------------

/// Quader 10 × 20 × 30 im Ursprung.
fn with_box() -> (Document, FeatureId) {
    let mut d = Document::new();
    let cube = d
        .add_feature(
            "Quader 1",
            FeatureKind::Box {
                size: DVec3::new(10.0, 20.0, 30.0),
                origin: DVec3::ZERO,
            },
        )
        .unwrap();
    (d, cube)
}

fn top(cube: FeatureId) -> FaceRef {
    FaceRef {
        origin: cube.0,
        role: "Deckel".into(),
        hint: DVec3::new(5.0, 10.0, 30.0),
    }
}

fn extrude_faces(d: &mut Document, faces: Vec<FaceRef>, height: f64) -> FeatureId {
    let sketch = FeatureId(faces[0].origin);
    d.add_feature(
        "Extrusion 1",
        FeatureKind::Extrude {
            sketch,
            profiles: ProfileSel::Faces(faces),
            height,
            taper: 0.0,
            options: None,
        },
    )
    .unwrap()
}

#[test]
fn face_profile_extrudes_from_box_top() {
    let (mut d, cube) = with_box();
    let e = extrude_faces(&mut d, vec![top(cube)], 5.0);
    assert_ok(&d, e);
    let s = body_of(&d, e);
    assert_range(s, |p| p.z, 30.0, 35.0);
    assert_range(s, |p| p.x, 0.0, 10.0);
    assert_range(s, |p| p.y, 0.0, 20.0);
    assert_volume(s, 10.0 * 20.0 * 5.0, 1e-6);
}

#[test]
fn face_profile_works_with_options() {
    // Mit Optionen (Symmetrisch, gesamte Länge) geht die Fläche denselben Weg.
    let (mut d, cube) = with_box();
    let e = d
        .add_feature(
            "Extrusion 1",
            FeatureKind::Extrude {
                sketch: cube,
                profiles: ProfileSel::Faces(vec![top(cube)]),
                height: 10.0,
                taper: 0.0,
                options: Some(Box::new(ExtrudeOptions {
                    direction: ExtrudeDirection2::Symmetric { full_length: true },
                    ..Default::default()
                })),
            },
        )
        .unwrap();
    assert_ok(&d, e);
    assert_range(body_of(&d, e), |p| p.z, 25.0, 35.0);
}

#[test]
fn lost_face_profile_is_error_not_warning() {
    // Ein Stab, der durch den Quader geht, wird von ihm abgezogen: Der Stab ist verbraucht,
    // sein Deckel (über dem Quader) gibt es nicht mehr. Die Fläche ist verloren, das ist ein
    // Fehler am Feature, keine Warnung.
    let (mut d, cube) = with_box();
    let rod = d
        .add_feature(
            "Quader 2",
            FeatureKind::Box {
                size: DVec3::new(4.0, 4.0, 40.0),
                origin: DVec3::new(3.0, 3.0, -5.0),
            },
        )
        .unwrap();
    let rod_top = FaceRef {
        origin: rod.0,
        role: "Deckel".into(),
        hint: DVec3::new(5.0, 5.0, 35.0),
    };
    // Vorher (Stab noch da) geht es.
    let mut ok = d.clone();
    let e = extrude_faces(&mut ok, vec![rod_top.clone()], 5.0);
    assert_ok(&ok, e);
    d.add_feature(
        "Kombinieren 1",
        FeatureKind::Boolean {
            target: BodyRef {
                feature: cube,
                index: 0,
            },
            tool: BodyRef {
                feature: rod,
                index: 0,
            },
            op: planora_kernel::BoolOp::Difference,
        },
    )
    .unwrap();
    let e = extrude_faces(&mut d, vec![rod_top], 5.0);
    match &d.feature(e).unwrap().status {
        FeatureStatus::Error(m) => assert!(m.contains("Deckel"), "{m}"),
        s => panic!("{s:?}"),
    }
    assert!(bodies_of(&d, e).is_empty());
}

#[test]
fn non_coplanar_faces_rejected() {
    let (mut d, cube) = with_box();
    let side = FaceRef {
        origin: cube.0,
        role: "Wand 1".into(),
        hint: DVec3::new(5.0, 0.0, 15.0),
    };
    let e = extrude_faces(&mut d, vec![top(cube), side], 5.0);
    assert_error(&d, e, &tr!("extrude-profiles-not-coplanar"));
}

#[test]
fn coplanar_faces_of_two_boxes_extrude_together() {
    // Zwei Deckel in derselben Ebene: je Fläche ein Körper (getrennte Profile).
    let (mut d, cube) = with_box();
    let cube2 = d
        .add_feature(
            "Quader 2",
            FeatureKind::Box {
                size: DVec3::new(5.0, 5.0, 30.0),
                origin: DVec3::new(50.0, 0.0, 0.0),
            },
        )
        .unwrap();
    let top2 = FaceRef {
        origin: cube2.0,
        role: "Deckel".into(),
        hint: DVec3::new(52.5, 2.5, 30.0),
    };
    let e = extrude_faces(&mut d, vec![top(cube), top2], 5.0);
    assert_ok(&d, e);
    let b = bodies_of(&d, e);
    assert_eq!(b.len(), 2);
    let total: f64 = b.iter().map(|s| volume(s)).sum();
    assert!(close(total, 10.0 * 20.0 * 5.0 + 5.0 * 5.0 * 5.0, 1e-6));
}

#[test]
fn curved_face_is_named_error() {
    let mut d = Document::new();
    let cyl = d
        .add_feature(
            "Zylinder 1",
            FeatureKind::Cylinder {
                radius: 5.0,
                height: 10.0,
                origin: DVec3::ZERO,
            },
        )
        .unwrap();
    let wall = FaceRef {
        origin: cyl.0,
        role: "Wand 1".into(),
        hint: DVec3::new(5.0, 0.0, 5.0),
    };
    let e = extrude_faces(&mut d, vec![wall], 5.0);
    assert_error(&d, e, &tr!("extrude-face-not-planar"));
}

// ---------------------------------------------------------------------------------------------
// Dünn
// ---------------------------------------------------------------------------------------------

fn add_sketch(d: &mut Document, sk: Sketch) -> FeatureId {
    d.add_feature(
        "Skizze 1",
        FeatureKind::Sketch(SketchFeature {
            sketch: sk,
            plane: SketchPlane::Standard(StandardPlane::XY),
            copies: vec![],
            formulas: Default::default(),
            text_formulas: Default::default(),
        }),
    )
    .unwrap()
}

fn line(sk: &mut Sketch, a: DVec2, b: DVec2) -> CurveId {
    let pa = sk.add_point(a.x, a.y).unwrap();
    let pb = sk.add_point(b.x, b.y).unwrap();
    sk.add_line(pa, pb).unwrap()
}

fn thin(thickness: f64, location: WallLocation, tangent_chain: bool) -> ExtrudeOptions {
    ExtrudeOptions {
        thin: Some(Thin {
            thickness,
            location,
            tangent_chain,
        }),
        ..Default::default()
    }
}

fn extrude_curves(
    d: &mut Document,
    s: FeatureId,
    curves: Vec<CurveId>,
    height: f64,
    taper: f64,
    options: ExtrudeOptions,
) -> FeatureId {
    d.add_feature(
        "Extrusion 1",
        FeatureKind::Extrude {
            sketch: s,
            profiles: ProfileSel::Curves(curves),
            height,
            taper,
            options: Some(Box::new(options)),
        },
    )
    .unwrap()
}

/// Linie 50 mm entlang x, dünn mit Wand 2 und Abstand 10.
fn open_line(location: WallLocation) -> (Document, FeatureId) {
    let mut sk = Sketch::new(Frame::WORLD, "Skizze", Tolerance::default());
    let l = line(&mut sk, DVec2::ZERO, DVec2::new(50.0, 0.0));
    let mut d = Document::new();
    let s = add_sketch(&mut d, sk);
    let e = extrude_curves(&mut d, s, vec![l], 10.0, 0.0, thin(2.0, location, false));
    (d, e)
}

#[test]
fn thin_open_line_side1() {
    let (d, e) = open_line(WallLocation::Side1);
    assert_ok(&d, e);
    let s = body_of(&d, e);
    assert_volume(s, 1000.0, 1e-6);
    // Seite 1: links der Linie (Linie läuft in +x, links ist +y).
    assert_range(s, |p| p.y, 0.0, 2.0);
    assert_range(s, |p| p.z, 0.0, 10.0);
}

#[test]
fn thin_open_line_side2() {
    let (d, e) = open_line(WallLocation::Side2);
    assert_ok(&d, e);
    let s = body_of(&d, e);
    assert_volume(s, 1000.0, 1e-6);
    assert_range(s, |p| p.y, -2.0, 0.0);
}

#[test]
fn thin_open_line_center() {
    let (d, e) = open_line(WallLocation::Center);
    assert_ok(&d, e);
    let s = body_of(&d, e);
    assert_volume(s, 1000.0, 1e-6);
    assert_range(s, |p| p.y, -1.0, 1.0);
    assert_range(s, |p| p.x, 0.0, 50.0);
}

fn rectangle(thickness: f64, location: WallLocation) -> (Document, FeatureId) {
    let mut sk = Sketch::new(Frame::WORLD, "Skizze", Tolerance::default());
    let r = sk
        .add_rectangle(DVec2::ZERO, DVec2::new(20.0, 20.0))
        .unwrap();
    let mut d = Document::new();
    let s = add_sketch(&mut d, sk);
    let e = extrude_curves(
        &mut d,
        s,
        r.lines.to_vec(),
        10.0,
        0.0,
        thin(thickness, location, false),
    );
    (d, e)
}

#[test]
fn thin_closed_rectangle_gives_tube() {
    // Seite 1: nach innen.
    let (d, e) = rectangle(2.0, WallLocation::Side1);
    assert_ok(&d, e);
    let s = body_of(&d, e);
    assert_volume(s, (20.0 * 20.0 - 16.0 * 16.0) * 10.0, 1e-6);
    assert_range(s, |p| p.x, 0.0, 20.0);
    // Seite 2: nach außen (Ecken scharf wie der Versatz der Skizze).
    let (d, e) = rectangle(2.0, WallLocation::Side2);
    assert_ok(&d, e);
    let s = body_of(&d, e);
    assert_range(s, |p| p.x, -2.0, 22.0);
    assert_range(s, |p| p.y, -2.0, 22.0);
    assert_volume(s, (24.0 * 24.0 - 20.0 * 20.0) * 10.0, 1e-6);
    // Mittelpunkt: ±1 um das Rechteck.
    let (d, e) = rectangle(2.0, WallLocation::Center);
    assert_ok(&d, e);
    let s = body_of(&d, e);
    assert_range(s, |p| p.x, -1.0, 21.0);
    assert_volume(s, (22.0 * 22.0 - 18.0 * 18.0) * 10.0, 1e-6);
}

/// Linie (0,0)–(20,0), tangentialer Viertelbogen um (20,10) bis (30,10), daran eine nicht
/// tangentiale Linie bis (40,10).
fn tangent_doc(tangent_chain: bool) -> (Document, FeatureId) {
    let mut sk = Sketch::new(Frame::WORLD, "Skizze", Tolerance::default());
    let p0 = sk.add_point(0.0, 0.0).unwrap();
    let p1 = sk.add_point(20.0, 0.0).unwrap();
    let c = sk.add_point(20.0, 10.0).unwrap();
    let p2 = sk.add_point(30.0, 10.0).unwrap();
    let p3 = sk.add_point(40.0, 10.0).unwrap();
    let l = sk.add_line(p0, p1).unwrap();
    sk.add_arc(c, p1, p2).unwrap();
    sk.add_line(p2, p3).unwrap();
    let mut d = Document::new();
    let s = add_sketch(&mut d, sk);
    let e = extrude_curves(
        &mut d,
        s,
        vec![l],
        10.0,
        0.0,
        thin(2.0, WallLocation::Side1, tangent_chain),
    );
    (d, e)
}

#[test]
fn thin_tangent_chain_takes_connected_arc() {
    let (d, e) = tangent_doc(true);
    assert_ok(&d, e);
    let s = body_of(&d, e);
    // Linie 20 × 2 und Viertelring mit Radien 8 und 10 (Seite 1 = links = zur Bogenmitte); die
    // nicht tangentiale Linie gehört nicht dazu.
    let want = (20.0 * 2.0 + std::f64::consts::PI * (100.0 - 64.0) / 4.0) * 10.0;
    assert_volume(s, want, 1e-3);
    assert_range(s, |p| p.x, 0.0, 30.0);
    // Ohne Häkchen nur die Linie.
    let (d, e) = tangent_doc(false);
    assert_ok(&d, e);
    assert_volume(body_of(&d, e), 400.0, 1e-6);
}

#[test]
fn thin_wall_too_thick_is_named_error() {
    let (d, e) = rectangle(12.0, WallLocation::Side1);
    assert_error(&d, e, &tr!("extrude-thin-failed"));
}

#[test]
fn thin_with_taper_builds_a_tapered_tube() {
    // Konus wirkt auf beide Wandlinien (gleicher Weg wie ein Profil mit Loch).
    let mut sk = Sketch::new(Frame::WORLD, "Skizze", Tolerance::default());
    let r = sk
        .add_rectangle(DVec2::ZERO, DVec2::new(20.0, 20.0))
        .unwrap();
    let mut d = Document::new();
    let s = add_sketch(&mut d, sk);
    let e = extrude_curves(
        &mut d,
        s,
        r.lines.to_vec(),
        10.0,
        5.0,
        thin(2.0, WallLocation::Side1, false),
    );
    assert_ok(&d, e);
    let s = body_of(&d, e);
    let (lo, hi) = range(s, |p| p.x);
    assert!(lo < -0.1 && hi > 20.1, "[{lo}, {hi}]");
}

#[test]
fn curves_without_thin_are_named() {
    let mut sk = Sketch::new(Frame::WORLD, "Skizze", Tolerance::default());
    let r = sk
        .add_rectangle(DVec2::ZERO, DVec2::new(20.0, 20.0))
        .unwrap();
    let mut d = Document::new();
    let s = add_sketch(&mut d, sk);
    let e = extrude_curves(
        &mut d,
        s,
        r.lines.to_vec(),
        10.0,
        0.0,
        ExtrudeOptions::default(),
    );
    assert_error(&d, e, &tr!("extrude-curves-need-thin"));
}

// ---------------------------------------------------------------------------------------------
// Dünn mit Skizzenprofil und Fläche (Fix-Runde 1)
// ---------------------------------------------------------------------------------------------

fn extrude_refs(
    d: &mut Document,
    s: FeatureId,
    refs: Vec<planora_sketch::ProfileRef>,
    options: ExtrudeOptions,
) -> FeatureId {
    d.add_feature(
        "Extrusion 1",
        FeatureKind::Extrude {
            sketch: s,
            profiles: ProfileSel::Refs(refs),
            height: 10.0,
            taper: 0.0,
            options: Some(Box::new(options)),
        },
    )
    .unwrap()
}

fn rect_profile(location: WallLocation) -> (Document, FeatureId) {
    let mut sk = Sketch::new(Frame::WORLD, "Skizze", Tolerance::default());
    sk.add_rectangle(DVec2::ZERO, DVec2::new(20.0, 20.0))
        .unwrap();
    let refs = sk.profiles().refs;
    let mut d = Document::new();
    let s = add_sketch(&mut d, sk);
    let e = extrude_refs(&mut d, s, refs, thin(2.0, location, false));
    (d, e)
}

#[test]
fn thin_sketch_profile_like_curve_rectangle() {
    let (d, e) = rect_profile(WallLocation::Side1);
    assert_ok(&d, e);
    let s = body_of(&d, e);
    assert_volume(s, (20.0 * 20.0 - 16.0 * 16.0) * 10.0, 1e-6);
    assert_range(s, |p| p.x, 0.0, 20.0);
    let (d, e) = rect_profile(WallLocation::Side2);
    assert_ok(&d, e);
    let s = body_of(&d, e);
    assert_volume(s, (24.0 * 24.0 - 20.0 * 20.0) * 10.0, 1e-6);
    assert_range(s, |p| p.x, -2.0, 22.0);
}

#[test]
fn thin_face_profile_gives_tube() {
    // Deckel des Quaders 10 × 20, Wand 2 nach innen, Abstand 5.
    let (mut d, cube) = with_box();
    let e = d
        .add_feature(
            "Extrusion 1",
            FeatureKind::Extrude {
                sketch: cube,
                profiles: ProfileSel::Faces(vec![top(cube)]),
                height: 5.0,
                taper: 0.0,
                options: Some(Box::new(thin(2.0, WallLocation::Side1, false))),
            },
        )
        .unwrap();
    assert_ok(&d, e);
    let s = body_of(&d, e);
    assert_volume(s, (10.0 * 20.0 - 6.0 * 16.0) * 5.0, 1e-6);
    assert_range(s, |p| p.z, 30.0, 35.0);
    assert_range(s, |p| p.x, 0.0, 10.0);
}

#[test]
fn thin_ring_profile_gives_two_tubes() {
    // Kreisring 5..10: Seite 1 geht in das Material, außen nach innen (8..10), am Loch nach
    // außen (5..7).
    let mut sk = Sketch::new(Frame::WORLD, "Skizze", Tolerance::default());
    let c = sk.add_point(0.0, 0.0).unwrap();
    sk.add_circle(c, 10.0).unwrap();
    sk.add_circle(c, 5.0).unwrap();
    let ex = sk.profiles();
    let ring = ex
        .profiles
        .iter()
        .position(|p| !p.holes.is_empty())
        .expect("Ring");
    let refs = vec![ex.refs[ring].clone()];
    let mut d = Document::new();
    let s = add_sketch(&mut d, sk);
    let e = extrude_refs(&mut d, s, refs, thin(2.0, WallLocation::Side1, false));
    assert_ok(&d, e);
    let b = bodies_of(&d, e);
    assert_eq!(b.len(), 2);
    let total: f64 = b.iter().map(|s| volume(s)).sum();
    let pi = std::f64::consts::PI;
    let want = (pi * (100.0 - 64.0) + pi * (49.0 - 25.0)) * 10.0;
    assert!(close(total, want, 1e-3), "{total} statt {want}");
}

// ---------------------------------------------------------------------------------------------
// Dünn an Kreis, Ellipse und Spline (Näherungsstücke)
// ---------------------------------------------------------------------------------------------

fn single_curve(
    add: impl FnOnce(&mut Sketch) -> CurveId,
    location: WallLocation,
) -> (Document, FeatureId, Sketch) {
    let mut sk = Sketch::new(Frame::WORLD, "Skizze", Tolerance::default());
    let c = add(&mut sk);
    let copy = sk.clone();
    let mut d = Document::new();
    let s = add_sketch(&mut d, sk);
    let e = extrude_curves(&mut d, s, vec![c], 10.0, 0.0, thin(2.0, location, false));
    (d, e, copy)
}

fn circle(sk: &mut Sketch) -> CurveId {
    let c = sk.add_point(0.0, 0.0).unwrap();
    sk.add_circle(c, 10.0).unwrap()
}

fn ellipse(sk: &mut Sketch) -> CurveId {
    let c = sk.add_point(0.0, 0.0).unwrap();
    sk.add_ellipse(c, DVec2::new(10.0, 0.0), 5.0).unwrap()
}

fn spline(sk: &mut Sketch) -> CurveId {
    let pts: Vec<_> = [(0.0, 0.0), (10.0, 5.0), (20.0, 0.0), (30.0, 5.0)]
        .iter()
        .map(|&(x, y)| sk.add_point(x, y).unwrap())
        .collect();
    sk.add_spline(&pts).unwrap()
}

#[test]
fn thin_circle_chain() {
    let pi = std::f64::consts::PI;
    let (d, e, _) = single_curve(circle, WallLocation::Side1);
    assert_ok(&d, e);
    assert_volume(body_of(&d, e), pi * (100.0 - 64.0) * 10.0, 1e-3);
    let (d, e, _) = single_curve(circle, WallLocation::Side2);
    assert_ok(&d, e);
    assert_volume(body_of(&d, e), pi * (144.0 - 100.0) * 10.0, 1e-3);
}

#[test]
fn thin_ellipse_chain() {
    // Parallelkurve einer konvexen Kurve: Fläche A ∓ P·t + π·t² (t = 2 < kleinster
    // Krümmungsradius b²/a = 2,5). Umfang nach Ramanujan.
    let pi = std::f64::consts::PI;
    let (a, b, t) = (10.0_f64, 5.0_f64, 2.0_f64);
    let p = pi * (3.0 * (a + b) - ((3.0 * a + b) * (a + 3.0 * b)).sqrt());
    let (d, e, _) = single_curve(ellipse, WallLocation::Side1);
    assert_ok(&d, e);
    assert_volume(body_of(&d, e), (p * t - pi * t * t) * 10.0, 1e-2);
    let (d, e, _) = single_curve(ellipse, WallLocation::Side2);
    assert_ok(&d, e);
    assert_volume(body_of(&d, e), (p * t + pi * t * t) * 10.0, 1e-2);
}

#[test]
fn thin_spline_chain() {
    // Mittige Wand um eine offene Kurve: Fläche = Länge · t (Enden senkrecht).
    for location in [
        WallLocation::Center,
        WallLocation::Side1,
        WallLocation::Side2,
    ] {
        let (d, e, sk) = single_curve(spline, location);
        assert_ok(&d, e);
        let c = sk.curves().next().unwrap().0;
        let (lo, hi) = sk.curve_domain(c).unwrap();
        let n = 4000;
        let len: f64 = (0..n)
            .map(|i| {
                let p = |k: usize| {
                    sk.curve_eval(c, lo + (hi - lo) * k as f64 / n as f64)
                        .unwrap()
                };
                p(i).distance(p(i + 1))
            })
            .sum();
        assert_volume(body_of(&d, e), len * 2.0 * 10.0, 2e-2);
    }
}

// ---------------------------------------------------------------------------------------------
// Abschluss-Fixwelle C1: Extrusionen, die Körper lesen, rechnen nach deren Änderung neu
// ---------------------------------------------------------------------------------------------

/// Quader 10 × 20 × 10, verschoben um z + 20, Extrusion 5 mm aus der Deckfläche (Neuer Körper);
/// danach das Verschieben auf z + 100 geändert: Die Extrusion folgt der Fläche.
#[test]
fn face_profile_follows_later_changed_body() {
    let mut d = Document::new();
    let cube = d
        .add_feature(
            "Quader 1",
            FeatureKind::Box {
                size: DVec3::new(10.0, 20.0, 10.0),
                origin: DVec3::ZERO,
            },
        )
        .unwrap();
    let m = d
        .add_feature(
            "Verschieben 1",
            FeatureKind::Move {
                body: BodyRef {
                    feature: cube,
                    index: 0,
                },
                delta: DVec3::new(0.0, 0.0, 20.0),
            },
        )
        .unwrap();
    let face = FaceRef {
        origin: cube.0,
        role: "Deckel".into(),
        hint: DVec3::new(5.0, 10.0, 30.0),
    };
    let e = extrude_faces(&mut d, vec![face], 5.0);
    assert_range(body_of(&d, e), |p| p.z, 30.0, 35.0);
    d.update(m, |k| {
        if let FeatureKind::Move { delta, .. } = k {
            *delta = DVec3::new(0.0, 0.0, 100.0);
        }
    })
    .unwrap();
    assert_ok(&d, e);
    assert_range(body_of(&d, e), |p| p.z, 110.0, 115.0);
}

/// „Alle“ (Neuer Körper) durch einen Quader bis z = 30; wird der Quader danach bis z = 80
/// vergrößert, reicht die Extrusion bis knapp darüber.
#[test]
fn extent_all_follows_grown_body() {
    let mut d = Document::new();
    let cube = d
        .add_feature(
            "Quader 1",
            FeatureKind::Box {
                size: DVec3::new(40.0, 40.0, 25.0),
                origin: DVec3::new(-15.0, -15.0, 5.0),
            },
        )
        .unwrap();
    let mut sk = Sketch::new(Frame::WORLD, "Skizze", Tolerance::default());
    sk.add_rectangle(DVec2::new(0.0, 0.0), DVec2::new(10.0, 20.0))
        .unwrap();
    let refs = sk.profiles().refs;
    let s = d
        .add_feature(
            "Skizze 1",
            FeatureKind::Sketch(SketchFeature {
                sketch: sk,
                plane: SketchPlane::Standard(StandardPlane::XY),
                copies: vec![],
                formulas: Default::default(),
                text_formulas: Default::default(),
            }),
        )
        .unwrap();
    let e = d
        .add_feature(
            "Extrusion 1",
            FeatureKind::Extrude {
                sketch: s,
                profiles: ProfileSel::Refs(refs),
                height: 10.0,
                taper: 0.0,
                options: Some(Box::new(ExtrudeOptions {
                    extent: Extent::All { flip: false },
                    ..Default::default()
                })),
            },
        )
        .unwrap();
    let (_, hi) = range(body_of(&d, e), |p| p.z);
    assert!(hi > 30.0 && hi <= 31.0 + 1e-9, "{hi}");
    d.update(cube, |k| {
        if let FeatureKind::Box { size, .. } = k {
            size.z = 75.0;
        }
    })
    .unwrap();
    assert_ok(&d, e);
    let (lo, hi) = range(body_of(&d, e), |p| p.z);
    assert!(close(lo, 0.0, 1e-6), "{lo}");
    assert!(hi > 80.0 && hi <= 81.0 + 1e-9, "{hi}");
}
