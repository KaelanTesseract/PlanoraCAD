//! Schritt „Verjüngung“ (TP 13 Etappe 4). Sollwerte: Messung in Fusion vom 2026-12-26.

use planora_feature::planes::PlaneBase;
use planora_feature::*;
use planora_kernel::Solid;
use planora_kernel::face_ops::MovingSide;
use planora_math::{DVec3, Frame, Tolerance};
use planora_sketch::{CurveId, Sketch};

fn v(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

fn volume(s: &Solid) -> f64 {
    planora_measure::mass_properties(s, 1e-9, &|| false)
        .unwrap()
        .volume
}

fn block(d: &mut Document, name: &str, size: DVec3, x: f64) -> BodyRef {
    let origin = v(x, 0.0, 0.0);
    let kind = FeatureKind::Box { size, origin };
    let feature = d.add_feature(name, kind).unwrap();
    BodyRef { feature, index: 0 }
}

fn quader(d: &mut Document) -> BodyRef {
    block(d, "Quader 1", v(40.0, 30.0, 20.0), 0.0)
}

/// Die ebene Fläche mit dieser Außennormale (±10°).
fn face(d: &Document, body: BodyRef, side: &str) -> FaceRef {
    let n = match side {
        "Rechts" => DVec3::X,
        "Links" => -DVec3::X,
        "Hinten" => DVec3::Y,
        "Vorne" => -DVec3::Y,
        "Deckel" => DVec3::Z,
        _ => -DVec3::Z,
    };
    let s = d.body(body).unwrap();
    let out =
        |f: &planora_kernel::Face| f.surface.frame().z * if f.same_sense { 1.0 } else { -1.0 };
    let (id, _) = s.faces.iter().find(|(_, f)| out(f).dot(n) > 0.98).unwrap();
    FaceRef::from_face(s, id, &Tolerance::default()).unwrap()
}

fn pick(d: &Document, body: BodyRef, role: &str) -> FacePick {
    FacePick {
        body,
        faces: vec![face(d, body, role)],
    }
}

/// Die Kante des Körpers, auf der beide Punkte liegen.
fn edge(d: &Document, body: BodyRef, p: DVec3, q: DVec3) -> EdgeRef {
    let s = d.body(body).unwrap();
    let ends = |e: &planora_kernel::Edge| (s.vertices[e.start].point, s.vertices[e.end].point);
    let hit = |(a, b): (DVec3, DVec3)| {
        a.distance(p) + b.distance(q) < 1e-6 || a.distance(q) + b.distance(p) < 1e-6
    };
    let (id, _) = s.edges.iter().find(|(_, e)| hit(ends(e))).unwrap();
    EdgeRef::from_edge(s, id, &Tolerance::default()).unwrap()
}

fn volumes(d: &Document, id: FeatureId) -> Vec<f64> {
    let status = &d.feature(id).unwrap().status;
    assert_eq!(*status, FeatureStatus::Ok);
    (0..)
        .map_while(|index| d.body(BodyRef { feature: id, index }))
        .map(volume)
        .collect()
}

fn assert_close(got: &[f64], want: &[f64]) {
    assert_eq!(got.len(), want.len(), "{got:?}, erwartet {want:?}");
    for (g, w) in got.iter().zip(want) {
        assert!((g - w).abs() <= 1e-6 * w, "{got:?}, erwartet {want:?}");
    }
}

fn visible(d: &Document) -> Vec<BodyRef> {
    d.visible_bodies().iter().map(|b| b.body).collect()
}

fn failed(d: &Document, id: FeatureId) -> String {
    match &d.feature(id).unwrap().status {
        FeatureStatus::Error(m) => m.clone(),
        s => panic!("kein Fehler: {s:?}"),
    }
}

const XY: PlaneBase = PlaneBase::Standard(StandardPlane::XY);

fn spec(picks: Vec<FacePick>, angle: f64) -> TaperSpec {
    TaperSpec {
        picks,
        tangent_chain: false,
        pull: XY,
        flip: false,
        kind: TaperType::Plane {
            absolute: false,
            sides: TaperExtent::One,
        },
        angle,
        angle2: 0.0,
    }
}

fn add(d: &mut Document, s: TaperSpec) -> FeatureId {
    d.add_feature("Verjüngung 1", FeatureKind::Taper(s))
        .unwrap()
}

fn of(feature: FeatureId) -> BodyRef {
    BodyRef { feature, index: 0 }
}

/// Linie in XZ quer durch den Quader in Höhe `z`; sie schneidet senkrecht zur Skizze (F1).
fn line(d: &mut Document, z: f64) -> (FeatureId, CurveId) {
    let frame: Frame = StandardPlane::XZ.frame();
    let mut sketch = Sketch::new(frame, "Skizze", Tolerance::default());
    let mut at = |x: f64| {
        let p = frame.to_local(v(x, 0.0, z));
        sketch.add_point(p.x, p.y).unwrap()
    };
    let (a, b) = (at(0.0), at(40.0));
    let c = sketch.add_line(a, b).unwrap();
    let kind = FeatureKind::Sketch(SketchFeature {
        sketch,
        plane: SketchPlane::Standard(StandardPlane::XZ),
        copies: vec![],
        formulas: Default::default(),
        text_formulas: Default::default(),
    });
    (d.add_feature("Skizze 1", kind).unwrap(), c)
}

fn curve((sketch, curve): (FeatureId, CurveId)) -> PartingTool {
    PartingTool::Tool(SplitTool::Curve {
        sketch,
        curve,
        chain: false,
    })
}

#[test]
fn all_types_give_the_measured_bodies() {
    let mut d = Document::new();
    let b = quader(&mut d);
    let right = vec![pick(&d, b, "Rechts")];
    let l = line(&mut d, 8.0);
    let low = edge(&d, b, v(40.0, 0.0, 0.0), v(40.0, 30.0, 0.0));
    let fixed = |sides| TaperType::Fixed {
        tools: vec![curve(l)],
        sides,
    };
    let moving = |side, fixed| TaperType::Moving {
        tools: vec![curve(l)],
        side,
        fixed,
    };
    use TaperExtent::{One, Symmetric, Two};
    let plane = |absolute, sides| TaperType::Plane { absolute, sides };
    let cases = [
        ("A1", plane(false, One), false, 23475.0680),
        ("A2", plane(false, One), true, 24524.9320),
        ("absolut", plane(true, One), false, 23475.0680),
        ("B1", fixed(One), false, 23811.0245),
        ("B2", fixed(Symmetric), false, 23727.0354),
        ("B3", fixed(Two), false, 23760.7130),
        ("B5", fixed(Two), true, 24239.2870),
        ("E1", moving(MovingSide::Above, vec![]), false, 24314.9592),
        ("E3", moving(MovingSide::Both, vec![]), false, 24356.9537),
        ("E4", moving(MovingSide::Above, vec![]), true, 23685.0408),
        ("E7", moving(MovingSide::Both, vec![low]), false, 24314.9592),
    ];
    for (name, kind, flip, want) in cases {
        let mut d = d.clone();
        let mut s = spec(right.clone(), 5.0);
        (s.kind, s.flip, s.angle2) = (kind, flip, 3.0);
        let f = add(&mut d, s);
        let got = volumes(&d, f);
        assert!(
            got.len() == 1 && (got[0] - want).abs() < 1e-6 * want,
            "{name}: {got:?}, erwartet {want}"
        );
    }
    // Die Bodenfläche als Zugrichtung zeigt nach unten (A4).
    let mut s = spec(right, 5.0);
    s.pull = PlaneBase::Face(face(&d, b, "Boden"));
    let f = add(&mut d, s);
    assert_close(&volumes(&d, f), &[24524.9320]);
    assert_eq!(d.feature(f).unwrap().kind.label(), "Verjüngung");
}

#[test]
fn leaning_two_bodies_in_one_step() {
    let mut d = Document::new();
    let a = quader(&mut d);
    let b = block(&mut d, "Quader 2", v(40.0, 30.0, 20.0), 100.0);
    let picks = vec![pick(&d, a, "Rechts"), pick(&d, b, "Rechts")];
    let f = add(&mut d, spec(picks, 5.0));
    assert_close(&volumes(&d, f), &[23475.0680, 23475.0680]);
}

#[test]
fn one_impossible_face_fails_the_step() {
    let mut d = Document::new();
    let b = quader(&mut d);
    let mut p = pick(&d, b, "Rechts");
    p.faces.push(face(&d, b, "Deckel"));
    let f = add(&mut d, spec(vec![p], 5.0));
    assert!(failed(&d, f).contains("quer zur Zugrichtung"));
}

/// Ein Werkzeug, das keine Fläche trifft, ist ein Fehler, auch neben einem, das trifft.
#[test]
fn every_tool_must_meet_a_face() {
    let mut d = Document::new();
    let b = quader(&mut d);
    let (hit, off) = (line(&mut d, 8.0), line(&mut d, 50.0));
    let mut s = spec(vec![pick(&d, b, "Rechts")], 5.0);
    s.kind = TaperType::Fixed {
        tools: vec![curve(hit), curve(off)],
        sides: TaperExtent::One,
    };
    let f = add(&mut d, s);
    failed(&d, f);
}

#[test]
fn later_steps_and_earlier_changes_follow() {
    let mut d = Document::new();
    let b = quader(&mut d);
    let picks = vec![pick(&d, b, "Rechts")];
    let f = add(&mut d, spec(picks, 5.0));
    let body = of(f);
    let x = 40.0 - 20.0 * 5f64.to_radians().tan();
    let rim = edge(&d, body, v(x, 0.0, 20.0), v(x, 30.0, 20.0));
    let kind = FeatureKind::Verrunden {
        body,
        edges: vec![rim],
        art: BlendArt::Rundung { radius: 2.0 },
        tangentenkette: true,
    };
    let r = d.add_feature("Rundung 1", kind).unwrap();
    let first = volumes(&d, r)[0];
    assert!(first < 23475.0 && first > 23400.0);
    d.update(f, |k| {
        let FeatureKind::Taper(s) = k else {
            unreachable!()
        };
        s.angle = 10.0;
    })
    .unwrap();
    let second = volumes(&d, r)[0];
    assert!(second < 22942.1 && second > 22860.0, "{second}");
    // Höhe des Quaders ändern: Der Schritt rechnet mit.
    d.update(b.feature, |k| {
        let FeatureKind::Box { size, .. } = k else {
            unreachable!()
        };
        size.z = 10.0;
    })
    .unwrap();
    let want = 12000.0 - 30.0 * 50.0 * 10f64.to_radians().tan();
    assert_close(&volumes(&d, f), &[want]);
}

#[test]
fn body_keeps_its_place() {
    let mut d = Document::new();
    let b = quader(&mut d);
    let (name, key) = (d.body_display_name(b), d.body_key(b));
    let picks = vec![pick(&d, b, "Rechts")];
    let f = add(&mut d, spec(picks, 5.0));
    assert_eq!((name, key), (d.body_display_name(of(f)), d.body_key(of(f))));
    assert_eq!(visible(&d), [of(f)]);
}

#[test]
fn pull_plane_and_tools_are_parents_and_a_lost_one_is_reported() {
    let mut d = Document::new();
    let b = quader(&mut d);
    let other = block(&mut d, "Quader 2", v(10.0, 10.0, 8.0), 100.0);
    let l = line(&mut d, 8.0);
    let mut s = spec(vec![pick(&d, b, "Rechts")], 5.0);
    s.pull = PlaneBase::Face(face(&d, other, "Deckel"));
    s.kind = TaperType::Fixed {
        tools: vec![curve(l)],
        sides: TaperExtent::One,
    };
    let f = add(&mut d, s);
    assert_close(&volumes(&d, f), &[23811.0245]);
    let parents = d.feature(f).unwrap().kind.dependencies();
    for p in [b.feature, other.feature, l.0] {
        assert!(parents.contains(&p));
    }
    // Der Deckel des zweiten Quaders verschwindet unter einer Verjüngung zur Spitze.
    let mut s = spec(vec![pick(&d, b, "Rechts")], 5.0);
    let mut d = d;
    let mut sides = pick(&d, other, "Rechts");
    for role in ["Links", "Vorne", "Hinten"] {
        sides.faces.push(face(&d, other, role));
    }
    let tip = add(&mut d, spec(vec![sides], 5.0));
    s.pull = PlaneBase::Face(face(&d, of(tip), "Deckel"));
    s.picks = vec![pick(&d, of(f), "Links")];
    let g = add(&mut d, s);
    volumes(&d, g);
    d.update(tip, |k| {
        let FeatureKind::Taper(s) = k else {
            unreachable!()
        };
        s.angle = 60.0;
    })
    .unwrap();
    failed(&d, g);
}

#[test]
fn formulas_drive_both_angles() {
    use FieldKey::{Winkel, Winkel2};
    let mut d = Document::new();
    d.add_parameter("w", "5", ParamUnit::Angle, "").unwrap();
    let b = quader(&mut d);
    let mut s = spec(vec![pick(&d, b, "Rechts")], 1.0);
    assert_eq!(field_keys(&FeatureKind::Taper(s.clone())), [Winkel]);
    let l = line(&mut d, 8.0);
    s.kind = TaperType::Fixed {
        tools: vec![curve(l)],
        sides: TaperExtent::Two,
    };
    let kind = FeatureKind::Taper(s);
    assert_eq!(field_keys(&kind), [Winkel, Winkel2]);
    let formulas = [(Winkel, "w".to_string()), (Winkel2, "w - 2".to_string())].into();
    let f = d.add_feature_with_formulas("V", kind, formulas).unwrap();
    assert_close(&volumes(&d, f), &[23760.7130]);
}

#[test]
fn angles_outside_89_are_refused() {
    let mut d = Document::new();
    let b = quader(&mut d);
    let picks = vec![pick(&d, b, "Rechts")];
    for angle in [89.5, -90.0, f64::NAN] {
        let mut d = d.clone();
        let f = add(&mut d, spec(picks.clone(), angle));
        assert!(failed(&d, f).contains("89"), "{angle}");
    }
    let f = add(&mut d, spec(picks, 89.0));
    assert_close(&volumes(&d, f), &[418.9216]);
}

/// Der Deckel hinter runden Deckelkanten hängt glatt an der Wand, kommt aber nicht mit.
#[test]
fn chain_leaves_out_the_lid() {
    let mut d = Document::new();
    let b = quader(&mut d);
    let rim = edge(&d, b, v(40.0, 0.0, 20.0), v(40.0, 30.0, 20.0));
    let kind = FeatureKind::Verrunden {
        body: b,
        edges: vec![rim],
        art: BlendArt::Rundung { radius: 2.0 },
        tangentenkette: true,
    };
    let round = of(d.add_feature("Rundung 1", kind).unwrap());
    let mut got = Vec::new();
    for chain in [false, true] {
        let mut d = d.clone();
        let mut s = spec(vec![pick(&d, round, "Rechts")], 5.0);
        s.tangent_chain = chain;
        let f = add(&mut d, s);
        got.push(volumes(&d, f)[0]);
    }
    assert!(
        (got[0] - got[1]).abs() < 1e-6 && got[0] < 23475.0,
        "{got:?}"
    );
}

/// Quader mit vier runden Ecken (Radius 5), geteilt verjüngt um XY in Höhe 8.
fn parted_rounds(d: &mut Document, angle: f64, angle2: f64) -> FeatureId {
    let kind = FeatureKind::Box {
        size: v(40.0, 30.0, 20.0),
        origin: v(0.0, 0.0, -8.0),
    };
    let body = of(d.add_feature("Quader 1", kind).unwrap());
    let posts = [(0.0, 0.0), (40.0, 0.0), (40.0, 30.0), (0.0, 30.0)];
    let edges = posts.map(|(x, y)| edge(d, body, v(x, y, -8.0), v(x, y, 12.0)));
    let kind = FeatureKind::Verrunden {
        body,
        edges: edges.to_vec(),
        art: BlendArt::Rundung { radius: 5.0 },
        tangentenkette: true,
    };
    let round = of(d.add_feature("Rundung 1", kind).unwrap());
    let mut s = spec(vec![pick(d, round, "Rechts")], angle);
    s.tangent_chain = true;
    s.angle2 = angle2;
    s.kind = TaperType::Plane {
        absolute: false,
        sides: TaperExtent::Two,
    };
    add(d, s)
}

fn set_angles(d: &mut Document, f: FeatureId, angle: f64, angle2: f64) {
    d.update(f, |k| {
        let FeatureKind::Taper(s) = k else {
            unreachable!()
        };
        (s.angle, s.angle2) = (angle, angle2);
    })
    .unwrap();
}

/// Bis zum 28.12.2026 wurden Eckrundungen an der Trennfuge zu Kegeln, jetzt sind es gekippte
/// Zylinder. Mit winzigen ungleichen Winkeln entstehen sie noch so wie früher: Bezüge von dort
/// finden am neuen Körper dieselben Flächen und Kanten.
#[test]
fn references_survive_the_change_from_cones_to_cylinders() {
    let tol = Tolerance::default();
    let mut d = Document::new();
    let f = parted_rounds(&mut d, 0.3, 0.2);
    let old = d.body(of(f)).unwrap().clone();
    let cones = |s: &Solid| {
        let cone =
            |f: &planora_kernel::Face| matches!(f.surface, planora_kernel::Surface::Cone { .. });
        s.faces.iter().filter(|(_, f)| cone(f)).count()
    };
    assert_eq!(cones(&old), 8);
    let faces: Vec<_> = old
        .faces
        .iter()
        .map(|(id, _)| (id, FaceRef::from_face(&old, id, &tol).unwrap()))
        .collect();
    let edges: Vec<_> = old
        .edges
        .iter()
        .map(|(id, _)| (id, EdgeRef::from_edge(&old, id, &tol).unwrap()))
        .collect();
    set_angles(&mut d, f, 5.0, 3.0);
    assert!((volumes(&d, f)[0] - 22476.851).abs() < 2e-3);
    let new = d.body(of(f)).unwrap();
    assert_eq!((cones(new), new.faces.len()), (0, old.faces.len()));
    let inside = |s: &Solid, f| planora_kernel::boolean::face_probe_point(s, f, &tol).unwrap();
    for (id, r) in &faces {
        let hit = resolve_face(&[new], r, &tol).unwrap().face;
        let (p, q) = (inside(&old, *id), inside(new, hit));
        assert_eq!(old.faces[*id].tag, new.faces[hit].tag);
        // Dieselbe Ecke und dieselbe Seite der Fuge.
        assert!(
            p.distance(q) < 8.0 && p.z.signum() == q.z.signum(),
            "{p} {q}"
        );
    }
    for (id, r) in &edges {
        let e = &old.edges[*id];
        let p = e.curve.point(0.5 * (e.t0 + e.t1));
        let hit = resolve_edge(&[new], r, &tol).unwrap_or_else(|e| panic!("{p}: {e}"));
        let g = &new.edges[hit.edge];
        let q = g.curve.point(0.5 * (g.t0 + g.t1));
        assert!(p.distance(q) < 1.5, "{p} {q}");
    }
}

/// Vorderes oder (`back`) hinteres Ende der oberen Kante auf der rechten Seite.
fn top_corner(d: &Document, f: FeatureId, back: bool) -> DVec3 {
    let s = d.body(of(f)).unwrap();
    let top = s
        .vertices
        .iter()
        .map(|(_, v)| v.point)
        .filter(|p| (p.z - 12.0).abs() < 1e-6);
    let side = top.filter(|p| (p.y > 15.0) == back);
    side.max_by(|p, q| p.x.total_cmp(&q.x)).unwrap()
}

/// Spätere Schritte an einem Körper mit gekippten Eckrundungen: Deckel versetzen, obere Kante der
/// geneigten Seite fasen. Und wer erst verjüngt und danach rundet, bekommt denselben Körper.
#[test]
fn later_steps_work_on_leaning_corner_rounds() {
    let mut d = Document::new();
    let f = parted_rounds(&mut d, 5.0, 3.0);
    let lid = OffsetFacesSpec {
        picks: vec![pick(&d, of(f), "Deckel")],
        distance: 2.0,
    };
    let up = d
        .add_feature("Versetzen 1", FeatureKind::OffsetFaces(lid))
        .unwrap();
    let before = volumes(&d, up)[0];
    assert!(
        before > 22476.851 + 1900.0 && before < 22476.851 + 2400.0,
        "{before}"
    );
    set_angles(&mut d, f, 2.0, 4.0);
    let after = volumes(&d, up)[0];
    assert!(after > before, "{after}");

    // Rundung rund um den Deckel, die es mit den Kegeln von früher schon gab.
    let mut d = Document::new();
    let f = parted_rounds(&mut d, 0.3, 0.2);
    let rim = edge(&d, of(f), top_corner(&d, f, false), top_corner(&d, f, true));
    let kind = FeatureKind::Verrunden {
        body: of(f),
        edges: vec![rim],
        art: BlendArt::Rundung { radius: 1.0 },
        tangentenkette: true,
    };
    let r = d.add_feature("Rundung 2", kind).unwrap();
    let faces = |d: &Document| d.body(of(r)).unwrap().faces.len();
    assert!(volumes(&d, r)[0] > 23000.0);
    assert_eq!(faces(&d), 26);
    set_angles(&mut d, f, 5.0, 3.0);
    let got = volumes(&d, r)[0];
    assert!((got - 22455.848).abs() < 0.01, "{got}");
    assert_eq!(faces(&d), 26);

    let mut d = Document::new();
    let kind = FeatureKind::Box {
        size: v(40.0, 30.0, 20.0),
        origin: v(0.0, 0.0, -8.0),
    };
    let b = of(d.add_feature("Quader 1", kind).unwrap());
    let faces = ["Rechts", "Links", "Vorne", "Hinten"].map(|n| face(&d, b, n));
    let picks = vec![FacePick {
        body: b,
        faces: faces.to_vec(),
    }];
    let mut s = spec(picks, 5.0);
    s.angle2 = 3.0;
    s.kind = TaperType::Plane {
        absolute: false,
        sides: TaperExtent::Two,
    };
    let body = of(add(&mut d, s));
    let solid = d.body(body).unwrap();
    let steep = |e: &planora_kernel::Edge| {
        let (p, q) = (solid.vertices[e.start].point, solid.vertices[e.end].point);
        (p.z - q.z).abs() > 1.0
    };
    let edges: Vec<EdgeRef> = solid
        .edges
        .iter()
        .filter(|(_, e)| steep(e))
        .map(|(id, _)| EdgeRef::from_edge(solid, id, &Tolerance::default()).unwrap())
        .collect();
    assert_eq!(edges.len(), 8);
    let kind = FeatureKind::Verrunden {
        body,
        edges,
        art: BlendArt::Rundung { radius: 5.0 },
        tangentenkette: true,
    };
    let r = d.add_feature("Rundung 1", kind).unwrap();
    assert!((volumes(&d, r)[0] - 22476.851).abs() < 2e-3);
}
