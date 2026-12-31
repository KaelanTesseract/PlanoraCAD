//! Schritt „Gewinde“ (TP 11 Etappe 2) an Zylinderflächen. Sollwerte: Messung in Fusion vom
//! 25.12.2026 (Entwurf §3). Bolzen stehen auf z = 0, ihre Achse ist z.

use planora_feature::thread_library::{ThreadLibrary, ThreadStandard};
use planora_feature::*;
use planora_i18n::t;
use planora_kernel::{BoolOp, Curve, Face, HalfEdge, Id, Solid, Surface};
use planora_math::{DVec2, DVec3, Frame, Tolerance};
use planora_sketch::Sketch;
use std::f64::consts::PI;

fn volume(s: &Solid) -> f64 {
    planora_measure::mass_properties(s, 1e-9, &|| false)
        .unwrap()
        .volume
}

fn result(feature: FeatureId) -> BodyRef {
    BodyRef { feature, index: 0 }
}

/// Fügt den Schritt an; er und seine Körper müssen gültig sein.
#[track_caller]
fn add(d: &mut Document, name: &str, kind: FeatureKind) -> BodyRef {
    let id = d.add_feature(name, kind).unwrap();
    assert_valid(d, id);
    result(id)
}

#[track_caller]
fn assert_valid(d: &Document, id: FeatureId) {
    assert_eq!(d.feature(id).unwrap().status, FeatureStatus::Ok);
    for index in 0.. {
        let Some(s) = d.body(BodyRef { feature: id, index }) else {
            break;
        };
        let faults = planora_kernel::validate::validate(s);
        assert!(faults.is_ok(), "Körper {index}: {faults:?}");
    }
}

fn cylinder(d: &mut Document, diameter: f64, height: f64, origin: DVec3) -> BodyRef {
    let radius = diameter / 2.0;
    let kind = FeatureKind::Cylinder {
        radius,
        height,
        origin,
    };
    add(d, "Zylinder", kind)
}

fn bolt(d: &mut Document, diameter: f64) -> BodyRef {
    cylinder(d, diameter, 30.0, DVec3::ZERO)
}

fn combine(d: &mut Document, target: BodyRef, tool: BodyRef, op: BoolOp) -> BodyRef {
    add(d, "Kombinieren", FeatureKind::Boolean { target, tool, op })
}

fn block(d: &mut Document, size: DVec3, origin: DVec3) -> BodyRef {
    add(d, "Quader", FeatureKind::Box { size, origin })
}

/// Quader 60×60×40 mit Durchgangsloch Ø `diameter` um die Achse x = 30, y = `y`.
fn drilled(d: &mut Document, diameter: f64, y: f64) -> BodyRef {
    let q = block(d, DVec3::new(60.0, 60.0, 40.0), DVec3::ZERO);
    let tool = cylinder(d, diameter, 60.0, DVec3::new(30.0, y, -10.0));
    combine(d, q, tool, BoolOp::Difference)
}

/// Alle Flächen von `s`, die `wanted` annimmt.
fn faces(s: &Solid, wanted: impl Fn(&Face) -> bool) -> Vec<Id<Face>> {
    s.faces
        .iter()
        .filter(|(_, f)| wanted(f))
        .map(|(id, _)| id)
        .collect()
}

fn is_round(f: &Face) -> bool {
    matches!(f.surface, Surface::Cylinder { .. })
}

fn diameters(s: &Solid) -> Vec<f64> {
    s.faces
        .iter()
        .filter_map(|(_, f)| match f.surface {
            Surface::Cylinder { radius, .. } => Some(2.0 * radius),
            _ => None,
        })
        .collect()
}

#[track_caller]
fn assert_diameters(s: &Solid, want: &[f64], tol: f64) {
    let got = diameters(s);
    let fits = got.len() == want.len() && got.iter().zip(want).all(|(g, w)| (g - w).abs() <= tol);
    assert!(fits, "{got:?}, erwartet {want:?}");
}

/// Auswahl der Flächen von `body`, die `wanted` annimmt (mindestens eine).
fn pick(d: &Document, body: BodyRef, wanted: impl Fn(&Face) -> bool) -> FacePick {
    let s = d.body(body).unwrap();
    let faces: Vec<FaceRef> = faces(s, wanted)
        .into_iter()
        .map(|f| FaceRef::from_face(s, f, &Tolerance::default()).unwrap())
        .collect();
    assert!(!faces.is_empty(), "keine passende Fläche");
    FacePick { body, faces }
}

fn spec(designation: &str, class: &str, internal: bool) -> ThreadSpec {
    ThreadSpec::from_library(
        &ThreadLibrary::default(),
        ThreadStandard::IsoMetric,
        designation,
        class,
        internal,
        true,
    )
    .unwrap()
}

fn thread(
    picks: Vec<FacePick>,
    thread: ThreadSpec,
    internal: bool,
    part: Option<ThreadPart>,
) -> FeatureKind {
    FeatureKind::Thread(Box::new(ThreadFeature {
        picks,
        thread,
        internal,
        part,
        modeled: false,
    }))
}

/// Außengewinde M10x1,5 6g an allen Zylinderflächen von `body`.
fn outer(d: &Document, body: BodyRef, part: Option<ThreadPart>) -> FeatureKind {
    let picks = vec![pick(d, body, is_round)];
    thread(picks, spec("M10x1.5", "6g", false), false, part)
}

fn part(end: ThreadEnd, length: f64, offset: f64) -> Option<ThreadPart> {
    Some(ThreadPart {
        end,
        length,
        offset,
    })
}

/// Fügt den Schritt an und erwartet den Fehlertext `key`.
#[track_caller]
fn assert_refused(d: &mut Document, kind: FeatureKind, key: &str) {
    let got = match d.add_feature("Gewinde", kind) {
        Err(e) => e.to_string(),
        Ok(id) => failed(d, id),
    };
    assert!(got.contains(&t(key)), "{got}, erwartet {key}");
}

#[track_caller]
fn failed(d: &Document, id: FeatureId) -> String {
    match &d.feature(id).unwrap().status {
        FeatureStatus::Error(m) => m.clone(),
        s => panic!("kein Fehler: {s:?}"),
    }
}

#[track_caller]
fn assert_failed(d: &Document, id: FeatureId, key: &str) {
    let got = failed(d, id);
    assert!(got.contains(&t(key)), "{got}, erwartet {key}");
}

/// z-Bereiche aller Linien, aufsteigend.
fn lines(d: &Document) -> Vec<(f64, f64)> {
    let mut out: Vec<(f64, f64)> = cosmetic_threads(d)
        .iter()
        .map(|t| {
            let z = [t.start, t.end].map(|x| t.placed.transform_point3(t.origin + t.dir * x).z);
            (z[0].min(z[1]), z[0].max(z[1]))
        })
        .collect();
    out.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
    out
}

#[track_caller]
fn assert_lines(d: &Document, want: &[(f64, f64)]) {
    let got = lines(d);
    let near = |a: f64, b: f64| (a - b).abs() <= 1e-6;
    let fits = got.len() == want.len()
        && got
            .iter()
            .zip(want)
            .all(|(g, w)| near(g.0, w.0) && near(g.1, w.1));
    assert!(fits, "{got:?}, erwartet {want:?}");
}

#[track_caller]
fn assert_volume(d: &Document, body: BodyRef, want: f64, tol: f64) {
    let got = volume(d.body(body).unwrap());
    assert!((got - want).abs() <= tol, "{got}, erwartet {want}");
}

fn round_volume(diameter: f64, height: f64) -> f64 {
    PI * diameter * diameter / 4.0 * height
}

fn major(designation: &str) -> f64 {
    spec(designation, "6g", false).dims.major
}

/// Verrundung oder Fase an der oberen Kreiskante des Bolzens `body`.
fn blend_top(d: &mut Document, body: BodyRef, art: BlendArt) -> BodyRef {
    let s = d.body(body).unwrap();
    let (edge, _) = s
        .edges
        .iter()
        .find(|(_, e)| {
            matches!(e.curve, Curve::Circle { .. }) && (e.curve.point(e.t0).z - 30.0).abs() < 1e-9
        })
        .unwrap();
    let edges = vec![EdgeRef::from_edge(s, edge, &Tolerance::default()).unwrap()];
    let kind = FeatureKind::Verrunden {
        body,
        edges,
        art,
        tangentenkette: true,
    };
    add(d, "Kante", kind)
}

#[test]
fn outer_thread_sets_the_major_diameter() {
    let mut d = Document::new();
    let b = bolt(&mut d, 10.0);
    let kind = outer(&d, b, None);
    let g = add(&mut d, "Gewinde", kind);
    assert!((major("M10x1.5") - 9.850).abs() <= 1e-3);
    assert_diameters(d.body(g).unwrap(), &[major("M10x1.5")], 1e-9);
    let v = round_volume(major("M10x1.5"), 30.0);
    assert_volume(&d, g, v, 1e-6 * v);
    assert_lines(&d, &[(0.0, 30.0)]);
    let [line] = cosmetic_threads(&d)[..] else {
        panic!("eine Linie erwartet");
    };
    assert!(!line.internal && line.right_handed && line.pitch == 1.5);
    assert_eq!(d.visible_bodies().len(), 1);
}

#[test]
fn inner_thread_sets_the_minor_diameter() {
    let mut d = Document::new();
    let q = drilled(&mut d, 9.0, 30.0);
    let kind = thread(
        vec![pick(&d, q, is_round)],
        spec("M10x1.5", "6H", true),
        true,
        None,
    );
    let g = add(&mut d, "Gewinde", kind);
    let s = d.body(g).unwrap();
    assert_diameters(s, &[8.526], 1e-3);
    let v = 60.0 * 60.0 * 40.0 - round_volume(diameters(s)[0], 40.0);
    assert_volume(&d, g, v, 1e-6 * v);
    for i in 0..8 {
        let bit = |b: usize, size: f64| if i & b == 0 { 0.0 } else { size };
        let corner = DVec3::new(bit(1, 60.0), bit(2, 60.0), bit(4, 40.0));
        let there = s
            .vertices
            .iter()
            .any(|(_, v)| v.point.distance(corner) <= 1e-9);
        assert!(there, "Ecke {corner} fehlt");
    }
    assert_lines(&d, &[(0.0, 40.0)]);
    assert!(cosmetic_threads(&d)[0].internal);
}

#[test]
fn a_far_diameter_is_forced() {
    let mut d = Document::new();
    let b = bolt(&mut d, 12.0);
    let kind = outer(&d, b, None);
    let g = add(&mut d, "Gewinde", kind);
    assert_diameters(d.body(g).unwrap(), &[9.850], 1e-3);
}

#[test]
fn a_matching_cylinder_is_left_alone() {
    let mut d = Document::new();
    let b = bolt(&mut d, major("M10x1.5"));
    let before = volume(d.body(b).unwrap());
    let kind = outer(&d, b, None);
    let g = add(&mut d, "Gewinde", kind);
    assert_eq!(volume(d.body(g).unwrap()), before);
    assert_lines(&d, &[(0.0, 30.0)]);
}

#[test]
fn partial_length_still_resizes_the_whole_face() {
    let mut d = Document::new();
    let b = bolt(&mut d, 10.0);
    let kind = outer(&d, b, part(ThreadEnd::Low, 10.0, 5.0));
    let g = add(&mut d, "Gewinde", kind);
    let v = round_volume(major("M10x1.5"), 30.0);
    assert_volume(&d, g, v, 1e-6 * v);
    assert_lines(&d, &[(5.0, 15.0)]);
    let line = cosmetic_threads(&d)[0];
    assert!(
        (line.start - 5.0).abs() < 1e-9 && (line.end - 15.0).abs() < 1e-9,
        "{line:?}"
    );
}

#[test]
fn the_high_end_counts_from_the_other_side() {
    let mut d = Document::new();
    let b = bolt(&mut d, 10.0);
    let kind = outer(&d, b, part(ThreadEnd::High, 10.0, 5.0));
    add(&mut d, "Gewinde", kind);
    assert_lines(&d, &[(15.0, 25.0)]);
}

#[test]
fn too_long_is_an_error_and_heals() {
    let mut d = Document::new();
    let b = bolt(&mut d, 10.0);
    let kind = outer(&d, b, part(ThreadEnd::Low, 28.0, 5.0));
    let g = d.add_feature("Gewinde", kind).unwrap();
    assert_failed(&d, g, "thread-error-length");
    assert!(cosmetic_threads(&d).is_empty());
    assert_diameters(d.body(b).unwrap(), &[10.0], 0.0);
    let height = |d: &mut Document, h: f64| {
        d.update(b.feature, |k| {
            if let FeatureKind::Cylinder { height, .. } = k {
                *height = h;
            }
        })
        .unwrap();
    };
    // Genau gleich lang geht.
    height(&mut d, 33.0);
    assert_valid(&d, g);
    assert_lines(&d, &[(5.0, 33.0)]);
    height(&mut d, 32.9);
    assert_failed(&d, g, "thread-error-length");
    height(&mut d, 40.0);
    assert_valid(&d, g);
    assert_diameters(d.body(result(g)).unwrap(), &[9.850], 1e-3);
    assert_lines(&d, &[(5.0, 33.0)]);
}

#[test]
fn mixed_sides_are_refused() {
    let mut d = Document::new();
    let b = bolt(&mut d, 20.0);
    let tool = cylinder(&mut d, 9.0, 40.0, DVec3::new(0.0, 0.0, -5.0));
    let tube = combine(&mut d, b, tool, BoolOp::Difference);
    for (class, internal) in [("6g", false), ("6H", true)] {
        let picks = vec![pick(&d, tube, is_round)];
        assert_eq!(picks[0].faces.len(), 2);
        let kind = thread(picks, spec("M10x1.5", class, internal), internal, None);
        assert_refused(&mut d, kind, "thread-error-mixed");
    }
    // Lochwand mit Außengewinde ebenso.
    let q = drilled(&mut d, 9.0, 30.0);
    let kind = outer(&d, q, None);
    assert_refused(&mut d, kind, "thread-error-mixed");
}

#[test]
fn a_plane_or_cone_is_refused() {
    let mut d = Document::new();
    let b = bolt(&mut d, 10.0);
    let cone = add(
        &mut d,
        "Kegel",
        FeatureKind::Cone {
            radius: 5.0,
            height: 10.0,
            origin: DVec3::new(50.0, 0.0, 0.0),
        },
    );
    let plane = pick(&d, b, |f| matches!(f.surface, Surface::Plane { .. }));
    let cone = pick(&d, cone, |f| matches!(f.surface, Surface::Cone { .. }));
    for p in [plane, cone] {
        let kind = thread(vec![p], spec("M10x1.5", "6g", false), false, None);
        assert_refused(&mut d, kind, "thread-error-not-cylinder");
    }
}

#[test]
fn two_cylinders_share_one_thread() {
    let mut d = Document::new();
    let a = bolt(&mut d, 10.0);
    let b = cylinder(&mut d, 12.0, 20.0, DVec3::new(50.0, 0.0, 0.0));
    let picks = vec![pick(&d, a, is_round), pick(&d, b, is_round)];
    let kind = thread(picks, spec("M10x1.5", "6g", false), false, None);
    let g = add(&mut d, "Gewinde", kind).feature;
    for (index, h) in [(0, 30.0), (1, 20.0)] {
        let r = BodyRef { feature: g, index };
        assert_diameters(d.body(r).unwrap(), &[9.850], 1e-3);
        let v = round_volume(major("M10x1.5"), h);
        assert_volume(&d, r, v, 1e-6 * v);
    }
    assert_lines(&d, &[(0.0, 20.0), (0.0, 30.0)]);
}

/// Verschiedene Versätze an einem Körper: zwei Zapfen Ø 10 und Ø 12 auf einer Platte.
#[test]
fn one_body_can_need_different_offsets() {
    let mut d = Document::new();
    let plate = block(
        &mut d,
        DVec3::new(60.0, 30.0, 10.0),
        DVec3::new(-15.0, -15.0, -10.0),
    );
    let a = bolt(&mut d, 10.0);
    let b = cylinder(&mut d, 12.0, 20.0, DVec3::new(30.0, 0.0, 0.0));
    let one = combine(&mut d, plate, a, BoolOp::Union);
    let both = combine(&mut d, one, b, BoolOp::Union);
    let kind = outer(&d, both, None);
    let g = add(&mut d, "Gewinde", kind);
    assert_diameters(d.body(g).unwrap(), &[9.850, 9.850], 1e-3);
    let m = major("M10x1.5");
    let v = 60.0 * 30.0 * 10.0 + round_volume(m, 30.0) + round_volume(m, 20.0);
    assert_volume(&d, g, v, 1e-6 * v);
    assert_lines(&d, &[(0.0, 20.0), (0.0, 30.0)]);
}

/// Gestufter Bolzen Ø 10 und Ø 12: Beide Stufen bekommen dasselbe Maß.
#[test]
fn a_stepped_bolt_becomes_even() {
    let mut d = Document::new();
    let a = bolt(&mut d, 10.0);
    let b = cylinder(&mut d, 12.0, 20.0, DVec3::new(0.0, 0.0, -20.0));
    let both = combine(&mut d, a, b, BoolOp::Union);
    let kind = outer(&d, both, None);
    let g = add(&mut d, "Gewinde", kind);
    for m in diameters(d.body(g).unwrap()) {
        assert!((m - 9.850).abs() <= 1e-3, "{m}");
    }
    let v = round_volume(major("M10x1.5"), 50.0);
    assert_volume(&d, g, v, 1e-6 * v);
    // Beide Stufen sind jetzt eine Fläche.
    assert_lines(&d, &[(-20.0, 30.0)]);
}

#[test]
fn chamfer_and_fillet_travel() {
    let chamfer = |abstand| BlendArt::FaseGleich { abstand };
    let cases = [
        (10.0, chamfer(1.0), 2271.614),
        (12.0, chamfer(1.0), 2271.614),
        (12.0, chamfer(3.0), 2175.062),
        (10.0, BlendArt::Rundung { radius: 1.0 }, 2279.699),
        (12.0, BlendArt::Rundung { radius: 1.0 }, 2279.699),
    ];
    for (diameter, art, want) in cases {
        let mut d = Document::new();
        let b = bolt(&mut d, diameter);
        let b = blend_top(&mut d, b, art.clone());
        let kind = outer(&d, b, None);
        let g = add(&mut d, "Gewinde", kind);
        let got = volume(d.body(g).unwrap());
        assert!(
            (got - want).abs() <= 0.01,
            "Ø {diameter}, {art:?}: {got}, erwartet {want}"
        );
        let end = match art {
            BlendArt::FaseGleich { abstand } => 30.0 - abstand,
            _ => 29.0,
        };
        assert_lines(&d, &[(0.0, end)]);
    }
}

#[test]
fn the_shaft_may_outgrow_its_head() {
    let mut d = Document::new();
    let shaft = bolt(&mut d, 10.0);
    let head = cylinder(&mut d, 20.0, 10.0, DVec3::new(0.0, 0.0, -10.0));
    let b = combine(&mut d, shaft, head, BoolOp::Union);
    let small = |f: &Face| matches!(f.surface, Surface::Cylinder { radius, .. } if radius < 6.0);
    let picks = vec![pick(&d, b, small)];
    let kind = thread(picks, spec("M24x3", "6g", false), false, None);
    let g = add(&mut d, "Gewinde", kind);
    assert_volume(&d, g, 16448.235, 0.05);
    let mut got = diameters(d.body(g).unwrap());
    got.sort_by(f64::total_cmp);
    assert!(
        got.len() == 2 && (got[0] - 20.0).abs() <= 1e-9 && (got[1] - 23.7645).abs() <= 1e-3,
        "{got:?}"
    );
    assert_lines(&d, &[(0.0, 30.0)]);
}

#[test]
fn half_a_cylinder_works() {
    let mut d = Document::new();
    let q = drilled(&mut d, 9.0, 0.0);
    let kind = thread(
        vec![pick(&d, q, is_round)],
        spec("M10x1.5", "6H", true),
        true,
        None,
    );
    let g = add(&mut d, "Gewinde", kind);
    let s = d.body(g).unwrap();
    for m in diameters(s) {
        assert!((m - 8.526).abs() <= 1e-3, "{m}");
    }
    let v = 60.0 * 60.0 * 40.0 - round_volume(diameters(s)[0], 40.0) / 2.0;
    assert_volume(&d, g, v, 1e-6 * v);
    assert_lines(&d, &[(0.0, 40.0)]);
}

#[test]
fn zero_length_resizes_without_a_line() {
    let mut d = Document::new();
    let b = bolt(&mut d, 10.0);
    let kind = outer(&d, b, part(ThreadEnd::Low, 0.0, 0.0));
    let g = add(&mut d, "Gewinde", kind);
    assert_diameters(d.body(g).unwrap(), &[9.850], 1e-3);
    assert!(cosmetic_threads(&d).is_empty());
    for (length, offset, key) in [
        (-1.0, 0.0, "thread-error-length-value"),
        (f64::NAN, 0.0, "thread-error-length-value"),
        (1.0, -1.0, "thread-error-offset-value"),
    ] {
        let kind = outer(&d, g, part(ThreadEnd::High, length, offset));
        assert_refused(&mut d, kind, key);
    }
}

#[test]
fn broken_dimensions_are_refused() {
    let mut d = Document::new();
    let b = bolt(&mut d, 10.0);
    for bad in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        for which in 0..4 {
            let mut t = spec("M10x1.5", "6g", false);
            let dims = &mut t.dims;
            let all = [
                &mut dims.major,
                &mut dims.pitch_diameter,
                &mut dims.minor,
                &mut dims.pitch,
            ];
            *all[which] = bad;
            let kind = thread(vec![pick(&d, b, is_round)], t, false, None);
            assert_refused(&mut d, kind, "thread-error-dims");
        }
    }
}

/// Säule der Höhe `h` über einem Langloch-Umriss: gesamte Länge `length`, Breite `width`, Mitte
/// `center`, Länge entlang x.
fn stadium(d: &mut Document, length: f64, width: f64, h: f64, center: DVec2) -> BodyRef {
    let mut sketch = Sketch::new(Frame::WORLD, "Skizze", Tolerance::default());
    let (half, r) = ((length - width) / 2.0, width / 2.0);
    let mut point = |x: f64, y: f64| sketch.add_point(center.x + x, center.y + y).unwrap();
    let (left, right) = (point(-half, 0.0), point(half, 0.0));
    let (a, b) = (point(-half, -r), point(half, -r));
    let (c, e) = (point(half, r), point(-half, r));
    sketch.add_line(a, b).unwrap();
    sketch.add_arc(right, b, c).unwrap();
    sketch.add_line(c, e).unwrap();
    sketch.add_arc(left, e, a).unwrap();
    let kind = FeatureKind::Sketch(SketchFeature {
        sketch,
        plane: SketchPlane::Standard(StandardPlane::XY),
        copies: vec![],
        formulas: Default::default(),
        text_formulas: Default::default(),
    });
    let sketch = d.add_feature("Skizze", kind).unwrap();
    let kind = FeatureKind::Extrude {
        sketch,
        profiles: ProfileSel::Index(0),
        height: h,
        taper: 0.0,
        options: None,
    };
    add(d, "Extrusion", kind)
}

/// Rundungen an den senkrechten Kanten eines Quaders 20×20×30 bei `corners` (Radius je Ecke).
fn rounded(d: &mut Document, corners: &[(DVec2, f64)]) -> BodyRef {
    let mut body = block(d, DVec3::new(20.0, 20.0, 30.0), DVec3::ZERO);
    for (corner, radius) in corners {
        let s = d.body(body).unwrap();
        let near = |p: DVec3| p.truncate().distance(*corner) < 1e-9;
        let (edge, _) = s
            .edges
            .iter()
            .find(|(_, e)| near(e.curve.point(e.t0)) && near(e.curve.point(e.t1)))
            .unwrap();
        let edges = vec![EdgeRef::from_edge(s, edge, &Tolerance::default()).unwrap()];
        let kind = FeatureKind::Verrunden {
            body,
            edges,
            art: BlendArt::Rundung { radius: *radius },
            tangentenkette: true,
        };
        body = add(d, "Rundung", kind);
    }
    body
}

#[test]
fn a_tangent_fillet_is_threaded() {
    let mut d = Document::new();
    let q = rounded(&mut d, &[(DVec2::ZERO, 5.0)]);
    let kind = outer(&d, q, None);
    let g = add(&mut d, "Gewinde", kind);
    assert_diameters(d.body(g).unwrap(), &[9.850], 1e-3);
    assert_volume(&d, g, 11754.010, 0.01);
    assert_lines(&d, &[(0.0, 30.0)]);
}

/// Zwei Rundungen teilen sich eine Seite; jede bekommt genau das Maß, auch bei verschiedenen Radien.
#[test]
fn two_fillets_on_one_side_both_fit() {
    for second in [5.0, 6.0] {
        let mut d = Document::new();
        let q = rounded(
            &mut d,
            &[(DVec2::ZERO, 5.0), (DVec2::new(20.0, 0.0), second)],
        );
        let kind = outer(&d, q, None);
        let g = add(&mut d, "Gewinde", kind);
        assert_diameters(d.body(g).unwrap(), &[9.850, 9.850], 1e-3);
        assert_eq!(lines(&d).len(), 2, "R {second}");
    }
}

#[test]
fn slots_take_their_flats_along() {
    for both in [false, true] {
        let chosen = |f: &Face| is_round(f) && (both || f.surface.frame().origin.x > 20.0);
        let mut d = Document::new();
        let q = block(&mut d, DVec3::new(40.0, 30.0, 30.0), DVec3::ZERO);
        let tool = stadium(&mut d, 25.0, 9.0, 30.0, DVec2::new(20.0, 15.0));
        let q = combine(&mut d, q, tool, BoolOp::Difference);
        let picks = vec![pick(&d, q, chosen)];
        assert_eq!(picks[0].faces.len(), if both { 2 } else { 1 });
        let kind = thread(picks, spec("M10x1.5", "6H", true), true, None);
        let g = add(&mut d, "Gewinde", kind);
        assert_diameters(d.body(g).unwrap(), &[8.526, 8.526], 1e-3);
        assert_volume(&d, g, 30194.739, 0.01);
        // Nur die gewählten Enden tragen eine Linie.
        assert_eq!(lines(&d).len(), if both { 2 } else { 1 });

        let mut d = Document::new();
        let b = stadium(&mut d, 26.0, 10.0, 30.0, DVec2::new(20.0, 0.0));
        let picks = vec![pick(&d, b, chosen)];
        let kind = thread(picks, spec("M10x1.5", "6g", false), false, None);
        let g = add(&mut d, "Gewinde", kind);
        assert_diameters(d.body(g).unwrap(), &[9.850, 9.850], 1e-3);
        assert_volume(&d, g, 7014.039, 0.01);
        assert_eq!(lines(&d).len(), if both { 2 } else { 1 });
    }
}

/// Bolzen aus zwei Stufen: unten Ø `low` von `z` bis `z + h`, darüber Ø `high`, `rest` lang.
fn stepped(d: &mut Document, z: f64, (low, h): (f64, f64), (high, rest): (f64, f64)) -> BodyRef {
    let a = cylinder(d, low, h, DVec3::new(0.0, 0.0, z));
    let b = cylinder(d, high, rest, DVec3::new(0.0, 0.0, z + h));
    combine(d, a, b, BoolOp::Union)
}

#[test]
fn the_length_must_fit_every_picked_face() {
    let mut d = Document::new();
    let b = stepped(&mut d, 0.0, (12.0, 10.0), (10.0, 20.0));
    let kind = outer(&d, b, part(ThreadEnd::Low, 15.0, 0.0));
    assert_refused(&mut d, kind, "thread-error-length");
    for (end, want) in [
        (ThreadEnd::Low, (0.0, 5.0)),
        (ThreadEnd::High, (25.0, 30.0)),
    ] {
        let mut d = Document::new();
        let b = stepped(&mut d, 0.0, (12.0, 10.0), (10.0, 20.0));
        let kind = outer(&d, b, part(end, 5.0, 0.0));
        let g = add(&mut d, "Gewinde", kind);
        assert_diameters(d.body(g).unwrap(), &[9.850], 1e-3);
        assert_lines(&d, &[want]);
    }
}

/// Verschmilzt die gewählte Stufe mit einer ungewählten, die schon passt, bleibt die Linie auf der
/// gewählten.
#[test]
fn a_step_that_merges_keeps_its_own_range() {
    let m = major("M10x1.5");
    // Die gewählte Stufe liegt unten oder oben; z-Bereich der gewählten: unten −20..0, oben 0..20.
    for below in [true, false] {
        let part_of = |end, length| part(end, length, 0.0);
        let z = if below { -20.0 } else { 0.0 };
        for (range, want) in [
            (None, Ok((z, z + 20.0))),
            (part_of(ThreadEnd::High, 5.0), Ok((z + 15.0, z + 20.0))),
            (part_of(ThreadEnd::Low, 5.0), Ok((z, z + 5.0))),
            (part_of(ThreadEnd::Low, 20.0), Ok((z, z + 20.0))),
            (part_of(ThreadEnd::Low, 30.0), Err("thread-error-length")),
        ] {
            let mut d = Document::new();
            let b = if below {
                stepped(&mut d, -20.0, (12.0, 20.0), (m, 30.0))
            } else {
                stepped(&mut d, -30.0, (m, 30.0), (12.0, 20.0))
            };
            let thick =
                |f: &Face| matches!(f.surface, Surface::Cylinder { radius, .. } if radius > 5.5);
            let picks = vec![pick(&d, b, thick)];
            let kind = thread(picks, spec("M10x1.5", "6g", false), false, range);
            match want {
                Err(key) => assert_refused(&mut d, kind, key),
                Ok(want) => {
                    add(&mut d, "Gewinde", kind);
                    assert_lines(&d, &[want]);
                }
            }
        }
    }
}

/// T-B2: Erst der zweite Schritt bringt die Nachbarstufe auf dasselbe Maß und verschmilzt beide.
/// Jede behält ihre Linie, egal welche zuerst an der Reihe war und ob der Körper danach wandert.
#[test]
fn steps_merged_by_a_later_step_keep_both_lines() {
    for first in [0.0, 20.0] {
        let mut d = Document::new();
        let b = stepped(&mut d, 0.0, (12.0, 20.0), (14.0, 15.0));
        let mut r = b;
        for from in [first, 20.0 - first] {
            let s = d.body(r).unwrap();
            let own = faces(s, is_round).into_iter().find(|f| {
                let edges = s.faces[*f].outer.half_edges.iter();
                let z = |h: &HalfEdge| s.vertices[s.edges[h.edge].start].point.z;
                let edges = edges.map(z).fold(f64::INFINITY, f64::min);
                (edges - from).abs() < 1e-9
            });
            let face = FaceRef::from_face(s, own.unwrap(), &Tolerance::default()).unwrap();
            let picks = vec![FacePick {
                body: r,
                faces: vec![face],
            }];
            let kind = thread(picks, spec("M10x1.5", "6g", false), false, None);
            r = add(&mut d, "Gewinde", kind);
        }
        assert_eq!(faces(d.body(r).unwrap(), is_round).len(), 1);
        assert_lines(&d, &[(0.0, 20.0), (20.0, 35.0)]);
        let features: Vec<_> = cosmetic_threads(&d).iter().map(|t| t.feature).collect();
        assert_ne!(features[0], features[1]);
        let away = FeatureKind::Move {
            body: r,
            delta: DVec3::new(3.0, 4.0, 5.0),
        };
        add(&mut d, "Verschieben", away);
        assert_eq!(cosmetic_threads(&d).len(), 2);
    }
}

/// Zwei gewählte Stufen mit einer ungewählten dazwischen: Jede behält ihre eigene Linie.
#[test]
fn an_unpicked_step_between_stays_bare() {
    let mut d = Document::new();
    let m = major("M10x1.5");
    let b = stepped(&mut d, 0.0, (12.0, 10.0), (m, 10.0));
    let top = cylinder(&mut d, 12.0, 10.0, DVec3::new(0.0, 0.0, 20.0));
    let b = combine(&mut d, b, top, BoolOp::Union);
    let thick = |f: &Face| matches!(f.surface, Surface::Cylinder { radius, .. } if radius > 5.5);
    let picks = vec![pick(&d, b, thick)];
    let kind = thread(picks, spec("M10x1.5", "6g", false), false, None);
    add(&mut d, "Gewinde", kind);
    assert_lines(&d, &[(0.0, 10.0), (20.0, 30.0)]);
}

/// Zwei Gewindestücke werden später wieder ein Körper, auch wenn eins davon verschoben ist.
#[test]
fn rejoined_pieces_keep_both_lines() {
    for shift in [DVec3::ZERO, DVec3::Z * 7.0, DVec3::X * 40.0] {
        let mut d = Document::new();
        let b = bolt(&mut d, 10.0);
        let size = DVec3::new(40.0, 40.0, 5.0);
        let tool = block(&mut d, size, DVec3::new(-20.0, -20.0, 10.0));
        let cut = combine(&mut d, b, tool, BoolOp::Difference);
        let kind = outer(&d, cut, None);
        let g = add(&mut d, "Gewinde", kind).feature;
        // Das längere obere Stück steht vorn.
        let [mut top, bottom] = [0, 1].map(|index| BodyRef { feature: g, index });
        assert_lines(&d, &[(0.0, 10.0), (15.0, 30.0)]);
        if shift != DVec3::ZERO {
            let kind = FeatureKind::Move {
                body: top,
                delta: shift,
            };
            top = add(&mut d, "Verschieben", kind);
        }
        let core = if shift.x == 0.0 {
            cylinder(&mut d, 6.0, 5.0 + shift.z, DVec3::Z * 10.0)
        } else {
            let size = DVec3::new(shift.x, 4.0, 5.0);
            block(&mut d, size, DVec3::new(0.0, -2.0, 10.0))
        };
        let one = combine(&mut d, bottom, core, BoolOp::Union);
        let want = [(0.0, 10.0), (15.0 + shift.z, 30.0 + shift.z)];
        assert_lines(&d, &want);
        combine(&mut d, one, top, BoolOp::Union);
        assert_eq!(d.visible_bodies().len(), 1);
        assert_lines(&d, &want);
        let mut x: Vec<f64> = cosmetic_threads(&d)
            .iter()
            .map(|t| t.placed.transform_point3(t.origin).x)
            .collect();
        x.sort_by(f64::total_cmp);
        assert!(
            (x[0] - 0.0).abs() < 1e-9 && (x[1] - shift.x).abs() < 1e-9,
            "{x:?}"
        );
    }
}

/// Eine Rundung an einer Längsnut des Bolzens (eckig oder rund) wandert mit dem Bolzen und behält
/// ihren Radius. Trägt sie selbst das Gewinde, wandern Bolzen und Nut mit ihr.
#[test]
fn a_rounded_groove_edge_goes_both_ways() {
    for square in [true, false] {
        let mut d = Document::new();
        let b = bolt(&mut d, 20.0);
        let tool = if square {
            let size = DVec3::new(6.0, 10.0, 40.0);
            block(&mut d, size, DVec3::new(-3.0, 6.0, -5.0))
        } else {
            cylinder(&mut d, 6.0, 40.0, DVec3::new(0.0, 10.0, -5.0))
        };
        let b = combine(&mut d, b, tool, BoolOp::Difference);
        let s = d.body(b).unwrap();
        let (edge, _) = s
            .edges
            .iter()
            .find(|(_, e)| {
                let p = e.curve.point((e.t0 + e.t1) / 2.0);
                matches!(e.curve, Curve::Line { .. })
                    && p.x > 1.0
                    && p.y > 7.0
                    && (p.z - 15.0).abs() < 1e-9
            })
            .unwrap();
        let edges = vec![EdgeRef::from_edge(s, edge, &Tolerance::default()).unwrap()];
        let kind = FeatureKind::Verrunden {
            body: b,
            edges,
            art: BlendArt::Rundung { radius: 1.0 },
            tangentenkette: true,
        };
        let r = add(&mut d, "Rundung", kind);
        let sized = |d: f64| move |f: &Face| matches!(f.surface, Surface::Cylinder { radius, .. } if (2.0 * radius - d).abs() < 1e-9);
        let m20 = spec("M20x2.5", "6g", false);
        let on = |p: FacePick, t: &ThreadSpec| thread(vec![p], t.clone(), false, None);
        let m2 = spec("M2x0.4", "6g", false);
        let kind = on(pick(&d, r, sized(2.0)), &m2);
        let small = add(&mut d, "Gewinde", kind);
        let s = d.body(small).unwrap();
        for want in [m2.dims.major, 18.0 + m2.dims.major] {
            let n = faces(s, sized(want)).len();
            assert_eq!(n, 1, "Ø {want}: {:?}", diameters(s));
        }
        assert_lines(&d, &[(0.0, 30.0)]);
        d.set_suppressed(small.feature, true).unwrap();
        let kind = on(pick(&d, r, sized(20.0)), &m20);
        let g = add(&mut d, "Gewinde", kind);
        let s = d.body(g).unwrap();
        for want in [2.0, m20.dims.major] {
            assert_eq!(
                faces(s, sized(want)).len(),
                1,
                "Ø {want}: {:?}",
                diameters(s)
            );
        }
        assert_lines(&d, &[(0.0, 30.0)]);
    }
}

#[test]
fn a_later_thread_wins() {
    let mut d = Document::new();
    let b = bolt(&mut d, 10.0);
    let kind = outer(&d, b, None);
    let first = add(&mut d, "Gewinde", kind);
    let picks = vec![pick(&d, first, is_round)];
    let kind = thread(picks, spec("M8x1.25", "6g", false), false, None);
    let g = add(&mut d, "Gewinde", kind);
    assert_diameters(d.body(g).unwrap(), &[7.866], 1e-3);
    assert_lines(&d, &[(0.0, 30.0)]);
    assert_eq!(cosmetic_threads(&d)[0].feature, g.feature);
}

#[test]
fn both_ends_can_carry_a_thread() {
    let mut d = Document::new();
    let b = bolt(&mut d, 10.0);
    let kind = outer(&d, b, part(ThreadEnd::Low, 10.0, 0.0));
    let low = add(&mut d, "Gewinde", kind);
    let kind = outer(&d, low, part(ThreadEnd::High, 10.0, 0.0));
    add(&mut d, "Gewinde", kind);
    assert_lines(&d, &[(0.0, 10.0), (20.0, 30.0)]);
}

#[test]
fn the_line_ends_at_a_later_cut() {
    for (length, end) in [(None, 20.0), (part(ThreadEnd::High, 15.0, 0.0), 20.0)] {
        let mut d = Document::new();
        let b = bolt(&mut d, 10.0);
        let kind = outer(&d, b, length);
        let g = add(&mut d, "Gewinde", kind);
        let tool = block(&mut d, DVec3::splat(40.0), DVec3::new(-20.0, -20.0, 20.0));
        combine(&mut d, g, tool, BoolOp::Difference);
        // Die Lage zählt weiter ab dem alten Ende: 15 lang ab z = 30.
        let start = if length.is_some() { 15.0 } else { 0.0 };
        assert_lines(&d, &[(start, end)]);
    }
}

#[test]
fn a_later_groove_and_move_carry_the_line() {
    let mut d = Document::new();
    let b = bolt(&mut d, 10.0);
    let kind = outer(&d, b, part(ThreadEnd::Low, 25.0, 0.0));
    let g = add(&mut d, "Gewinde", kind);
    let ring = cylinder(&mut d, 20.0, 5.0, DVec3::new(0.0, 0.0, 10.0));
    let core = cylinder(&mut d, 6.0, 5.0, DVec3::new(0.0, 0.0, 10.0));
    let ring = combine(&mut d, ring, core, BoolOp::Difference);
    let body = combine(&mut d, g, ring, BoolOp::Difference);
    assert_lines(&d, &[(0.0, 10.0), (15.0, 25.0)]);
    let delta = DVec3::new(3.0, 4.0, 100.0);
    add(&mut d, "Verschieben", FeatureKind::Move { body, delta });
    assert_lines(&d, &[(100.0, 110.0), (115.0, 125.0)]);
    for line in cosmetic_threads(&d) {
        let o = line.placed.transform_point3(line.origin);
        assert!((o.x - 3.0).abs() < 1e-9 && (o.y - 4.0).abs() < 1e-9, "{o}");
    }
}

/// Zwei Stücke eines Zylinders tragen dieselbe Marke; jedes hat seinen eigenen Bereich.
#[test]
fn pieces_of_one_wall_keep_their_own_range() {
    let mut d = Document::new();
    let b = bolt(&mut d, 10.0);
    let tool = block(
        &mut d,
        DVec3::new(40.0, 40.0, 5.0),
        DVec3::new(-20.0, -20.0, 10.0),
    );
    let cut = combine(&mut d, b, tool, BoolOp::Difference);
    // Beide Stücke im selben Körper (`Kombinieren` trennt nicht) oder in zweien.
    let picks: Vec<FacePick> = (0..)
        .map(|index| BodyRef {
            feature: cut.feature,
            index,
        })
        .take_while(|r| d.body(*r).is_some())
        .map(|r| pick(&d, r, is_round))
        .collect();
    assert_eq!(picks.iter().map(|p| p.faces.len()).sum::<usize>(), 2);
    let m10 = spec("M10x1.5", "6g", false);
    let both = thread(
        picks.clone(),
        m10.clone(),
        false,
        part(ThreadEnd::High, 4.0, 0.0),
    );
    let g = add(&mut d, "Gewinde", both);
    assert_lines(&d, &[(6.0, 10.0), (26.0, 30.0)]);
    d.set_suppressed(g.feature, true).unwrap();
    // Nur das obere Stück.
    let mut one = picks;
    for p in &mut one {
        p.faces.retain(|f| f.hint.z > 12.0);
    }
    one.retain(|p| !p.faces.is_empty());
    let g = add(&mut d, "Gewinde", thread(one, m10, false, None));
    assert_lines(&d, &[(15.0, 30.0)]);
    let mut got: Vec<f64> = (0..)
        .map_while(|index| {
            d.body(BodyRef {
                feature: g.feature,
                index,
            })
        })
        .flat_map(diameters)
        .collect();
    got.sort_by(f64::total_cmp);
    assert!((got[0] - 9.850).abs() <= 1e-3, "{got:?}");
}

#[test]
fn formulas_drive_length_and_offset() {
    let mut d = Document::new();
    let b = bolt(&mut d, 10.0);
    let full = outer(&d, b, None);
    assert!(field_keys(&full).is_empty());
    let kind = outer(&d, b, part(ThreadEnd::Low, 1.0, 1.0));
    let keys = [FieldKey::GewindeLaenge, FieldKey::GewindeVersatz];
    assert_eq!(field_keys(&kind), keys);
    let formulas = |length: &str, offset: &str| -> Formulas {
        [(keys[0], length.to_string()), (keys[1], offset.to_string())].into()
    };
    let g = d
        .add_feature_with_formulas("Gewinde", kind, formulas("4 mm * 2", "1 mm + 2 mm"))
        .unwrap();
    assert_valid(&d, g);
    assert_lines(&d, &[(3.0, 11.0)]);
    d.update_with_formulas(g, |_| {}, formulas("0 mm", "0 mm"))
        .unwrap();
    assert_valid(&d, g);
    assert!(cosmetic_threads(&d).is_empty());
    d.update_with_formulas(g, |_| {}, formulas("2 mm", "-1 mm"))
        .unwrap();
    assert_failed(&d, g, "thread-error-offset-value");
}

#[test]
fn a_wall_knows_its_measures() {
    let mut d = Document::new();
    let tol = Tolerance::default();
    let b = bolt(&mut d, 10.0);
    let q = drilled(&mut d, 9.0, 30.0);
    for (body, internal, diameter, length) in [(b, false, 10.0, 30.0), (q, true, 9.0, 40.0)] {
        let s = d.body(body).unwrap();
        let [face] = faces(s, is_round)[..] else {
            panic!("eine Zylinderfläche erwartet");
        };
        let w = thread_wall(s, face, &tol).unwrap();
        assert_eq!(w.internal, internal);
        assert!(
            (w.diameter - diameter).abs() < 1e-9 && (w.length - length).abs() < 1e-9,
            "{w:?}"
        );
        let plane = faces(s, |f| !is_round(f))[0];
        assert_eq!(thread_wall(s, plane, &tol), None);
    }
}

#[test]
fn the_nearer_end_of_a_face() {
    let mut d = Document::new();
    let b = cylinder(&mut d, 10.0, 30.0, DVec3::new(0.0, 0.0, 5.0));
    let s = d.body(b).unwrap();
    let round = faces(s, is_round)[0];
    let near = |face, z| thread_end_near(s, face, DVec3::new(5.0, 0.0, z));
    for (z, end) in [
        (6.0, ThreadEnd::Low),
        (20.0, ThreadEnd::Low),
        (21.0, ThreadEnd::High),
    ] {
        assert_eq!(near(round, z), Some(end), "z = {z}");
    }
    assert_eq!(near(faces(s, |f| !is_round(f))[0], 6.0), None);
}

/// Ein Bolzen längs geteilt (zwei Stücke mit derselben Fläche), das eine Stück oben gekürzt, das
/// Gewinde „oben, 10 mm“ auf beiden Stücken in einem Schritt, dann das kürzere Stück mit einem
/// Quader vereinigt. Die Marke des kürzeren Stücks (10 bis 20) gehört dem vereinigten Körper; auf
/// dem längeren Stück entsteht keine zweite Linie, auch wenn vorher noch ein gemeinsamer Schritt
/// beide Stücke geändert hat.
#[test]
fn a_mark_of_a_body_merged_elsewhere_stays_off_the_other_piece() {
    for common in [false, true] {
        merged_elsewhere(common);
    }
}

#[track_caller]
fn merged_elsewhere(common: bool) {
    let mut d = Document::new();
    let bolt = bolt(&mut d, 10.0);
    let mut sketch = Sketch::new(Frame::WORLD, "Skizze", Tolerance::default());
    let p = [(-20.0, -0.2), (20.0, -0.2), (20.0, 0.2), (-20.0, 0.2)]
        .map(|(x, y)| sketch.add_point(x, y).unwrap());
    for i in 0..4 {
        sketch.add_line(p[i], p[(i + 1) % 4]).unwrap();
    }
    let kind = FeatureKind::Sketch(SketchFeature {
        sketch,
        plane: SketchPlane::Standard(StandardPlane::XY),
        copies: vec![],
        formulas: Default::default(),
        text_formulas: Default::default(),
    });
    let sketch = d.add_feature("Skizze", kind).unwrap();
    let options = ExtrudeOptions {
        op: BodyOp::Cut,
        participants: Participants::Fixed(vec![bolt]),
        ..Default::default()
    };
    let kind = FeatureKind::Extrude {
        sketch,
        profiles: ProfileSel::Index(0),
        height: 40.0,
        taper: 0.0,
        options: Some(Box::new(options)),
    };
    let halves = add(&mut d, "Schnitt", kind);
    let top = block(
        &mut d,
        DVec3::new(40.0, 40.0, 20.0),
        DVec3::new(-20.0, -20.0, 20.0),
    );
    let second = BodyRef {
        feature: halves.feature,
        index: 1,
    };
    combine(&mut d, second, top, BoolOp::Difference);
    let picks: Vec<FacePick> = d
        .visible_bodies()
        .iter()
        .map(|v| v.body)
        .filter(|r| d.body(*r).is_some_and(|s| !faces(s, is_round).is_empty()))
        .map(|r| pick(&d, r, is_round))
        .collect();
    assert_eq!(picks.len(), 2);
    let kind = thread(
        picks,
        spec("M10x1.5", "6g", false),
        false,
        part(ThreadEnd::High, 10.0, 0.0),
    );
    add(&mut d, "Gewinde", kind);
    assert_lines(&d, &[(10.0, 20.0), (20.0, 30.0)]);
    if common {
        let bottom = |f: &Face| {
            matches!(f.surface, Surface::Plane { frame } if frame.origin.z.abs() < 1e-9
                && frame.z.z.abs() > 0.5)
        };
        let bodies: Vec<BodyRef> = d.visible_bodies().iter().map(|v| v.body).collect();
        let picks = bodies.into_iter().map(|r| pick(&d, r, bottom)).collect();
        let distance = -1.0;
        let kind = FeatureKind::OffsetFaces(OffsetFacesSpec { picks, distance });
        add(&mut d, "Versetzen", kind);
        assert_lines(&d, &[(10.0, 20.0), (20.0, 30.0)]);
    }
    let short = *d
        .visible_bodies()
        .iter()
        .map(|v| v.body)
        .collect::<Vec<_>>()
        .iter()
        .find(|r| d.body(**r).is_some_and(|s| volume(s) < 1000.0))
        .unwrap();
    let other = block(
        &mut d,
        DVec3::new(10.0, 10.0, 10.0),
        DVec3::new(-5.0, -15.2, 0.0),
    );
    combine(&mut d, other, short, BoolOp::Union);
    assert_lines(&d, &[(10.0, 20.0), (20.0, 30.0)]);
}

/// Die Rundung an der Ecke (0, 0) hat ihre z-Achse nach unten: „Unten“ der Fläche ist dann oben am
/// Körper, und Länge und Versatz zählen von dort. Die Linie liegt am richtigen Ende.
#[test]
fn a_face_with_a_downward_axis_counts_from_its_own_low_end() {
    for (end, want) in [
        (ThreadEnd::Low, (15.0, 25.0)),
        (ThreadEnd::High, (5.0, 15.0)),
    ] {
        let mut d = Document::new();
        let q = rounded(&mut d, &[(DVec2::ZERO, 5.0)]);
        let wall = d.body(q).unwrap();
        let round = faces(wall, is_round);
        assert_eq!(round.len(), 1);
        assert!(wall.faces[round[0]].surface.frame().z.z < -0.5);
        let kind = outer(&d, q, part(end, 10.0, 5.0));
        add(&mut d, "Gewinde", kind);
        assert_lines(&d, &[want]);
    }
}
