//! Modellierte Gewinde (TP 11 Etappe 3) in den Schritten „Gewinde“ und „Bohrung“. Sollwerte in mm³:
//! Messungen in Fusion (Entwurf §9.1). Bolzen stehen auf z = 0, ihre Achse ist z.

use planora_feature::pattern::layout::{Spread, Way};
use planora_feature::pattern::mirror::MirrorStep;
use planora_feature::pattern::step::*;
use planora_feature::planes::{AxisRef, PlaneBase, PlaneDef, PlaneFeature, StdAxis};
use planora_feature::thread_library::{ThreadLibrary, ThreadStandard};
use planora_feature::*;
use planora_i18n::{t as text_of, tr};
use planora_kernel::profile::Profile;
use planora_kernel::{BoolOp, Curve, Face, Id, Solid, Surface};
use planora_math::{DQuat, DVec2, DVec3, Frame, Tolerance};
use planora_sketch::model::{PointId, Sketch};
use std::f64::consts::PI;
use std::time::Instant;

fn v(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

fn first(feature: FeatureId) -> BodyRef {
    BodyRef { feature, index: 0 }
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

/// Fügt den Schritt an; er und seine Körper müssen gültig sein.
#[track_caller]
fn add(d: &mut Document, name: &str, kind: FeatureKind) -> BodyRef {
    let id = d.add_feature(name, kind).unwrap();
    assert_valid(d, id);
    first(id)
}

/// Fügt den Schritt an und liefert seinen Fehlertext.
#[track_caller]
fn refused(d: &mut Document, kind: FeatureKind) -> String {
    let id = d.add_feature("Gewinde", kind).unwrap();
    match &d.feature(id).unwrap().status {
        FeatureStatus::Error(m) => m.clone(),
        s => panic!("kein Fehler: {s:?}"),
    }
}

fn volume(d: &Document, r: BodyRef) -> f64 {
    planora_measure::mass_properties(d.body(r).unwrap(), 1e-9, &|| false)
        .unwrap()
        .volume
}

/// Vergleich mit Fusion auf 0,005 %. Die Maße dort sind auf µm gerundet, die der Bibliothek nicht.
#[track_caller]
fn assert_volume(d: &Document, r: BodyRef, want: f64) {
    assert_near(volume(d, r), want, 5e-5 * want);
}

#[track_caller]
fn assert_near(got: f64, want: f64, tol: f64) {
    assert!((got - want).abs() <= tol, "{got}, erwartet {want}");
}

fn cylinder_at(d: &mut Document, diameter: f64, height: f64, origin: DVec3) -> BodyRef {
    let kind = FeatureKind::Cylinder {
        radius: diameter / 2.0,
        height,
        origin,
    };
    add(d, "Zylinder", kind)
}

fn bolt(d: &mut Document, diameter: f64, height: f64) -> BodyRef {
    cylinder_at(d, diameter, height, DVec3::ZERO)
}

fn block(d: &mut Document, origin: DVec3, size: DVec3) -> BodyRef {
    add(d, "Quader", FeatureKind::Box { size, origin })
}

fn combine(d: &mut Document, target: BodyRef, tool: BodyRef, op: BoolOp) -> BodyRef {
    add(d, "Kombinieren", FeatureKind::Boolean { target, tool, op })
}

fn is_round(f: &Face) -> bool {
    matches!(f.surface, Surface::Cylinder { .. })
}

fn is_radius(f: &Face, r: f64) -> bool {
    matches!(f.surface, Surface::Cylinder { radius, .. } if (radius - r).abs() < 1e-9)
}

fn faces(s: &Solid, wanted: impl Fn(&Face) -> bool) -> Vec<Id<Face>> {
    let all = s.faces.iter().filter(|(_, f)| wanted(f));
    all.map(|(id, _)| id).collect()
}

fn pick(d: &Document, body: BodyRef, wanted: impl Fn(&Face) -> bool) -> FacePick {
    let s = d.body(body).unwrap();
    let faces: Vec<FaceRef> = faces(s, wanted)
        .into_iter()
        .map(|f| FaceRef::from_face(s, f, &Tolerance::default()).unwrap())
        .collect();
    assert!(!faces.is_empty(), "keine passende Fläche");
    FacePick { body, faces }
}

fn library(standard: ThreadStandard, designation: &str, internal: bool) -> ThreadSpec {
    let library = ThreadLibrary::default();
    let (e, i) = match standard {
        ThreadStandard::PipeParallel => ("A", ""),
        _ => ("6g", "6H"),
    };
    let class = if internal { i } else { e };
    ThreadSpec::from_library(&library, standard, designation, class, internal, true).unwrap()
}

fn m10(internal: bool) -> ThreadSpec {
    library(ThreadStandard::IsoMetric, "M10x1.5", internal)
}

fn step(picks: Vec<FacePick>, thread: ThreadSpec, internal: bool) -> ThreadFeature {
    ThreadFeature {
        picks,
        thread,
        internal,
        part: None,
        modeled: true,
    }
}

fn kind(t: ThreadFeature) -> FeatureKind {
    FeatureKind::Thread(Box::new(t))
}

/// Modelliertes M10x1,5 an allen Zylinderflächen von `body`.
fn m10_on(d: &Document, body: BodyRef, internal: bool) -> ThreadFeature {
    step(vec![pick(d, body, is_round)], m10(internal), internal)
}

fn part(end: ThreadEnd, length: f64, offset: f64) -> Option<ThreadPart> {
    Some(ThreadPart {
        end,
        length,
        offset,
    })
}

/// Rundung oder Fase an der Kreiskante mit `radius` in der Höhe `z`.
fn blend(d: &mut Document, body: BodyRef, radius: f64, z: f64, art: BlendArt) -> BodyRef {
    let s = d.body(body).unwrap();
    let (edge, _) = s
        .edges
        .iter()
        .find(|(_, e)| {
            matches!(e.curve, Curve::Circle { radius: r, .. } if (r - radius).abs() < 1e-9)
                && (e.curve.point(e.t0).z - z).abs() < 1e-9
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

fn sketch(d: &mut Document, sketch: Sketch, plane: SketchPlane) -> FeatureId {
    let kind = FeatureKind::Sketch(SketchFeature {
        sketch,
        plane,
        copies: vec![],
        formulas: Default::default(),
        text_formulas: Default::default(),
    });
    let id = d.add_feature("Skizze", kind).unwrap();
    assert_eq!(d.feature(id).unwrap().status, FeatureStatus::Ok);
    id
}

/// Bohrt `body` entlang x durch, Mitte bei (`y`, `z`).
fn cross_hole(d: &mut Document, body: BodyRef, diameter: f64, y: f64, z: f64) -> BodyRef {
    let mut sk = Sketch::new(Frame::WORLD, "Kreis", Tolerance::default());
    let p = sk.add_point(y, z).unwrap();
    sk.add_circle(p, diameter / 2.0).unwrap();
    let profiles = ProfileSel::Refs(sk.profiles().refs);
    let sketch = sketch(d, sk, SketchPlane::Standard(StandardPlane::YZ));
    let options = ExtrudeOptions {
        direction: ExtrudeDirection2::Symmetric { full_length: false },
        ..Default::default()
    };
    let kind = FeatureKind::Extrude {
        sketch,
        profiles,
        height: 50.0,
        taper: 0.0,
        options: Some(Box::new(options)),
    };
    let tool = add(d, "Extrusion", kind);
    combine(d, body, tool, BoolOp::Difference)
}

/// Bolzen Ø 10 × 30 mit Längsnut, 2 breit, ab 3,5 mm von der Achse.
fn grooved(d: &mut Document) -> BodyRef {
    let b = bolt(d, 10.0, 30.0);
    let tool = block(d, v(3.5, -1.0, -1.0), v(5.0, 2.0, 32.0));
    combine(d, b, tool, BoolOp::Difference)
}

/// Rundet die beiden Längskanten der Nut an der Wand mit 0,3 mm.
fn round_groove(d: &mut Document, b: BodyRef) -> BodyRef {
    let s = d.body(b).unwrap();
    let edges: Vec<EdgeRef> = s
        .edges
        .iter()
        .filter(|(_, e)| {
            let [a, b] = [e.t0, e.t1].map(|t| e.curve.point(t));
            (a.z - b.z).abs() > 9.0 && (a.y.abs() - 1.0).abs() < 1e-9 && a.x > 4.0
        })
        .map(|(id, _)| EdgeRef::from_edge(s, id, &Tolerance::default()).unwrap())
        .collect();
    assert_eq!(edges.len(), 2);
    let rounded = FeatureKind::Verrunden {
        body: b,
        edges,
        art: BlendArt::Rundung { radius: 0.3 },
        tangentenkette: true,
    };
    add(d, "Rundung", rounded)
}

/// Platte mit einem Bolzen Ø `diameter` × 10, den ein Schlitz in zwei Arme teilt.
fn two_arms(d: &mut Document, diameter: f64) -> BodyRef {
    let plate = block(d, v(-15.0, -15.0, -5.0), v(30.0, 30.0, 5.0));
    let b = bolt(d, diameter, 10.0);
    let s = combine(d, plate, b, BoolOp::Union);
    let slot = block(d, v(-1.0, -9.0, 0.0), v(2.0, 18.0, 11.0));
    combine(d, s, slot, BoolOp::Difference)
}

// --- Schritt „Gewinde“ ---

#[test]
fn thread_step_cuts_real_turns() {
    for diameter in [10.0, 12.0] {
        for right_handed in [true, false] {
            let mut d = Document::new();
            let b = bolt(&mut d, diameter, 30.0);
            let mut t = m10_on(&d, b, false);
            t.thread.right_handed = right_handed;
            let g = add(&mut d, "Gewinde", kind(t));
            assert_volume(&d, g, 1897.398);
            assert_eq!(d.visible_bodies().len(), 1);
        }
    }
}

/// Alle Kanten der Stirn von `body` in der Höhe `z`.
fn end_edges(d: &Document, body: BodyRef, z: f64) -> Vec<EdgeRef> {
    let s = d.body(body).unwrap();
    let on_end = |t: f64, e: &planora_kernel::Edge| (e.curve.point(t).z - z).abs() < 1e-9;
    s.edges
        .iter()
        .filter(|(_, e)| on_end(e.t0, e) && on_end(0.5 * (e.t0 + e.t1), e) && on_end(e.t1, e))
        .map(|(id, _)| EdgeRef::from_edge(s, id, &Tolerance::default()).unwrap())
        .collect()
}

fn at_end(d: &Document, body: BodyRef, z: f64, art: BlendArt) -> FeatureKind {
    FeatureKind::Verrunden {
        body,
        edges: end_edges(d, body, z),
        art,
        tangentenkette: true,
    }
}

/// T-C5: Fase und Rundung an der Stirn des fertigen Gewindes wie in Fusion, dazu spätere
/// Schritte und eine Änderung davor.
#[test]
fn chamfer_and_fillet_after_the_thread() {
    let mut d = Document::new();
    let b = bolt(&mut d, 10.0, 20.0);
    let t = kind(m10_on(&d, b, false));
    let g = add(&mut d, "Gewinde", t);
    let before = volume(&d, g);
    let chamfer = at_end(&d, g, 20.0, BlendArt::FaseGleich { abstand: 0.5 });
    let f = add(&mut d, "Fase", chamfer);
    assert_near(volume(&d, f), 1262.647, 0.035);
    // Neue Flächen gehören zur Fase, die übrigen behalten ihre Herkunft.
    let s = d.body(f).unwrap();
    let mine = |face: &Face| face.tag.as_ref().is_some_and(|t| t.origin == f.feature.0);
    assert_eq!(faces(s, mine).len(), 4);
    let fillet = at_end(&d, f, 0.0, BlendArt::Rundung { radius: 0.5 });
    let r = add(&mut d, "Rundung", fillet);
    assert_near(
        volume(&d, r),
        before - (1264.965 - 1262.669) - (1264.965 - 1259.282),
        0.01,
    );
    let h = cross_hole(&mut d, r, 3.0, 0.0, 10.0);
    assert!(volume(&d, h) < volume(&d, r) - 40.0);
    assert_valid(&d, h.feature);
}

/// Eine einzelne Kante der Stirn geht nicht; die Meldung nennt den Weg.
#[test]
fn a_chamfer_at_the_turns_names_the_way_out() {
    let mut d = Document::new();
    let b = bolt(&mut d, 10.0, 6.0);
    let t = kind(m10_on(&d, b, false));
    let g = add(&mut d, "Gewinde", t);
    let s = d.body(g).unwrap();
    let on_end = |p: DVec3| p.z.abs() < 1e-9;
    let (edge, _) = s
        .edges
        .iter()
        .find(|(_, e)| {
            matches!(e.curve, Curve::Nurbs(_))
                && [e.t0, 0.5 * (e.t0 + e.t1), e.t1]
                    .map(|t| e.curve.point(t))
                    .into_iter()
                    .all(on_end)
        })
        .unwrap();
    let edges = vec![EdgeRef::from_edge(s, edge, &Tolerance::default()).unwrap()];
    let chamfer = FeatureKind::Verrunden {
        body: g,
        edges,
        art: BlendArt::FaseGleich { abstand: 1.0 },
        tangentenkette: true,
    };
    let text = tr!("kernel-blend-thread-all-edges");
    let got = refused(&mut d, chamfer);
    assert!(got.ends_with(&text), "{got}");
}

#[test]
fn chamfer_head_and_part_length_match_fusion() {
    let mut d = Document::new();
    let b = bolt(&mut d, 10.0, 30.0);
    let b = blend(&mut d, b, 5.0, 30.0, BlendArt::FaseGleich { abstand: 1.0 });
    let t = kind(m10_on(&d, b, false));
    let g = add(&mut d, "Gewinde", t);
    assert_volume(&d, g, 1895.960);

    let mut d = Document::new();
    let head = cylinder_at(&mut d, 16.0, 5.0, v(0.0, 0.0, -5.0));
    let b = bolt(&mut d, 10.0, 20.0);
    let b = combine(&mut d, head, b, BoolOp::Union);
    let shaft = pick(&d, b, |f| is_radius(f, 5.0));
    let g = add(
        &mut d,
        "Gewinde",
        kind(step(vec![shaft], m10(false), false)),
    );
    assert_volume(&d, g, 2270.230);

    for (end, offset) in [(ThreadEnd::High, 0.0), (ThreadEnd::Low, 7.3)] {
        let mut d = Document::new();
        let b = bolt(&mut d, 10.0, 30.0);
        let mut t = m10_on(&d, b, false);
        t.part = part(end, 10.0, offset);
        let g = add(&mut d, "Gewinde", kind(t));
        assert_volume(&d, g, 2156.495);
    }
}

/// Das Gewinde liegt dort, wo die Linie des kosmetischen läge.
#[test]
fn a_part_lies_at_the_chosen_end() {
    for (end, want) in [
        (ThreadEnd::Low, (2.0, 8.0)),
        (ThreadEnd::High, (22.0, 28.0)),
    ] {
        for diameter in [10.0, 12.0] {
            let mut d = Document::new();
            let b = bolt(&mut d, diameter, 30.0);
            let mut t = m10_on(&d, b, false);
            t.part = part(end, 6.0, 2.0);
            let g = add(&mut d, "Gewinde", kind(t));
            let s = d.body(g).unwrap();
            // Nur der Gang hat Ecken innerhalb der alten Wand.
            let inside = s.vertices.iter().map(|(_, v)| v.point);
            let inside: Vec<f64> = inside
                .filter(|p| p.truncate().length() < 4.8)
                .map(|p| p.z)
                .collect();
            let lo = inside.iter().copied().fold(f64::INFINITY, f64::min);
            let hi = inside.iter().copied().fold(f64::NEG_INFINITY, f64::max);
            assert!((lo - want.0).abs() < 1e-6, "{end:?}: {lo}");
            assert!((hi - want.1).abs() < 1e-6, "{end:?}: {hi}");
        }
    }
}

#[test]
fn cross_hole_and_groove_match_fusion() {
    let mut d = Document::new();
    let b = bolt(&mut d, 10.0, 30.0);
    let b = cross_hole(&mut d, b, 3.0, 0.0, 15.0);
    let t = step(vec![pick(&d, b, |f| is_radius(f, 5.0))], m10(false), false);
    let g = add(&mut d, "Gewinde", kind(t));
    assert_volume(&d, g, 1835.041);

    let mut d = Document::new();
    let b = grooved(&mut d);
    let t = kind(m10_on(&d, b, false));
    let g = add(&mut d, "Gewinde", t);
    assert_volume(&d, g, 1841.165);
}

#[test]
fn thread_in_a_plain_hole_matches_fusion() {
    let mut d = Document::new();
    let q = block(&mut d, v(-10.0, -10.0, 0.0), v(20.0, 20.0, 20.0));
    let tool = cylinder_at(&mut d, 8.4, 30.0, v(0.0, 0.0, -5.0));
    let q = combine(&mut d, q, tool, BoolOp::Difference);
    let t = kind(m10_on(&d, q, true));
    let g = add(&mut d, "Gewinde", t);
    assert_volume(&d, g, 6663.563);
}

/// Eine zur Wand hin gerundete Nutkante geht nur, wenn die Wand beim Einsetzen noch übersteht.
#[test]
fn rounded_groove_edges_work_on_an_oversized_wall() {
    let mut d = Document::new();
    let b = bolt(&mut d, 10.0, 10.0);
    let tool = block(&mut d, v(3.0, -1.0, -1.0), v(5.0, 2.0, 12.0));
    let b = combine(&mut d, b, tool, BoolOp::Difference);
    let b = round_groove(&mut d, b);
    let t = step(vec![pick(&d, b, |f| is_radius(f, 5.0))], m10(false), false);
    let g = add(&mut d, "Gewinde", kind(t));
    let got = volume(&d, g);
    // Fusion schiebt die Rundung mit der Wand (603,894), der Kernel kürzt sie (Entwurf §9.1).
    assert_near(got, 603.993, 0.03);
}

#[test]
fn two_picks_on_one_wall_cut_once() {
    let arms = |d: &Document, b| pick(d, b, |f| is_radius(f, 5.0));
    for chosen in [&[0, 1][..], &[0], &[1]] {
        let mut d = Document::new();
        let b = two_arms(&mut d, 10.0);
        assert!((volume(&d, b) - 5086.7396).abs() < 1e-3);
        let all = arms(&d, b);
        assert_eq!(all.faces.len(), 2);
        let faces = chosen.iter().map(|i| all.faces[*i].clone()).collect();
        let picks = vec![FacePick { body: b, faces }];
        let g = add(&mut d, "Gewinde", kind(step(picks, m10(false), false)));
        assert_volume(&d, g, 4954.9999);
    }
}

/// Beide Arme sind zu dick: Auch der nicht gewählte kommt auf Maß.
#[test]
fn an_arm_that_was_not_picked_gets_the_size_too() {
    let mut volumes = Vec::new();
    for chosen in [&[0, 1][..], &[0]] {
        let mut d = Document::new();
        let plate = block(&mut d, v(-15.0, -15.0, -5.0), v(30.0, 30.0, 5.0));
        let b = bolt(&mut d, 12.0, 10.0);
        let s = combine(&mut d, plate, b, BoolOp::Union);
        let slot = block(&mut d, v(-1.0, -9.0, 0.0), v(2.0, 18.0, 11.0));
        let s = combine(&mut d, s, slot, BoolOp::Difference);
        let all = pick(&d, s, |f| is_radius(f, 6.0));
        let faces = chosen.iter().map(|i| all.faces[*i].clone()).collect();
        let picks = vec![FacePick { body: s, faces }];
        let g = add(&mut d, "Gewinde", kind(step(picks, m10(false), false)));
        volumes.push(volume(&d, g));
    }
    assert_near(volumes[0], 4954.9999, 0.1);
    assert!((volumes[1] - volumes[0]).abs() < 1e-3, "{volumes:?}");
}

/// Aneinanderstoßende gewählte Stufen tragen ein gemeinsames Gewinde, wie beim kosmetischen.
#[test]
fn picked_steps_become_one_thread() {
    let mut d = Document::new();
    let a = bolt(&mut d, 10.0, 18.0);
    let b = cylinder_at(&mut d, 12.0, 12.0, v(0.0, 0.0, 18.0));
    let b = combine(&mut d, a, b, BoolOp::Union);
    let t = kind(m10_on(&d, b, false));
    let g = add(&mut d, "Gewinde", t);
    assert_volume(&d, g, 1897.398);
}

/// Bolzen Ø `diameter` × 30, die Wand bei z = 13 quer geteilt.
fn split_bolt(d: &mut Document, diameter: f64) -> BodyRef {
    split_bolt_at(d, diameter, 30.0, 13.0)
}

fn split_bolt_at(d: &mut Document, diameter: f64, height: f64, at: f64) -> BodyRef {
    let b = bolt(d, diameter, height);
    split_wall(d, b, at)
}

/// Teilt die runde Wand von `b` in der Höhe `at`.
fn split_wall(d: &mut Document, b: BodyRef, at: f64) -> BodyRef {
    let plane = FeatureKind::Plane(PlaneFeature::new(PlaneDef::Offset {
        base: PlaneBase::Standard(StandardPlane::XY),
        distance: at,
        to: None,
    }));
    let plane = d.add_feature("Ebene", plane).unwrap();
    let faces = FeatureKind::SplitFace(SplitFaceSpec {
        faces: vec![pick(d, b, is_wall)],
        tools: vec![SplitTool::Plane(PlaneBase::Plane(plane))],
        kind: FaceSplitKind::Surface { extend: true },
    });
    let count = pick(d, b, is_wall).faces.len();
    let s = add(d, "Fläche teilen", faces);
    assert_eq!(pick(d, s, is_wall).faces.len(), count + 1);
    s
}

/// Die runde Wand, aber kein Querloch.
fn is_wall(f: &Face) -> bool {
    matches!(f.surface, Surface::Cylinder { radius, .. } if radius > 2.0)
}

/// Die Wand ist quer geteilt. Beide Hälften gewählt: ein Gewinde; auf Maß lassen sie sich nicht
/// verschmelzen, zwei Gewinde Stirn an Stirn gäben einen Spalt ohne Dicke.
#[test]
fn a_wall_split_across_is_one_thread_or_refused() {
    for diameter in [10.0, 12.0] {
        let mut d = Document::new();
        let s = split_bolt(&mut d, diameter);
        let t = kind(m10_on(&d, s, false));
        let g = add(&mut d, "Gewinde", t);
        assert_volume(&d, g, 1897.398);
    }
    let mut d = Document::new();
    let s = split_bolt(&mut d, m10(false).dims.major);
    let t = kind(m10_on(&d, s, false));
    let text = refused(&mut d, t);
    assert!(text.contains(&text_of("kernel-thread-neighbour")), "{text}");
}

/// Zwei Stufen, je 10 hoch: unten Ø `low`, oben Ø `high`.
fn stepped(d: &mut Document, low: f64, high: f64) -> BodyRef {
    let a = bolt(d, low, 10.0);
    let b = cylinder_at(d, high, 10.0, v(0.0, 0.0, 10.0));
    combine(d, a, b, BoolOp::Union)
}

/// Auf Maß wird die gewählte Stufe so dick wie ihr Nachbar. Der Gang bleibt auf ihr, gleich ob ihre
/// Wand vorher ein wenig (Ø 10) oder weit (Ø 12) übersteht.
#[test]
fn a_neighbour_on_size_stays_smooth() {
    let major = m10(false).dims.major;
    let ring = PI / 4.0 * major * major * 10.0;
    for diameter in [10.0, 12.0] {
        for picked_above in [false, true] {
            let mut d = Document::new();
            let s = if picked_above {
                stepped(&mut d, major, diameter)
            } else {
                stepped(&mut d, diameter, major)
            };
            let wall = pick(&d, s, |f| is_radius(f, diameter / 2.0));
            let g = add(&mut d, "Gewinde", kind(step(vec![wall], m10(false), false)));
            assert_volume(&d, g, ring + 1897.398 / 3.0);
            assert_turns(
                &d,
                g,
                if picked_above {
                    (10.0, 20.0)
                } else {
                    (0.0, 10.0)
                },
            );
        }
    }
}

/// z-Bereich der Ecken innerhalb der glatten Wand: So weit reicht der Gang.
#[track_caller]
fn assert_turns(d: &Document, r: BodyRef, want: (f64, f64)) {
    let s = d.body(r).unwrap();
    let inside = s.vertices.iter().map(|(_, v)| v.point);
    let (lo, hi) = inside
        .filter(|p| p.truncate().length() < 4.8)
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), p| {
            (a.min(p.z), b.max(p.z))
        });
    assert_near(lo, want.0, 1e-6);
    assert_near(hi, want.1, 1e-6);
}

#[test]
fn a_modeled_thread_above_a_cosmetic_one() {
    let major = m10(false).dims.major;
    for diameter in [10.0, 12.0] {
        let mut d = Document::new();
        let s = stepped(&mut d, 14.0, diameter);
        let mut plain = step(vec![pick(&d, s, |f| is_radius(f, 7.0))], m10(false), false);
        plain.modeled = false;
        let g = add(&mut d, "Gewinde", kind(plain));
        let above = pick(&d, g, |f| is_radius(f, diameter / 2.0));
        let g = add(
            &mut d,
            "Gewinde",
            kind(step(vec![above], m10(false), false)),
        );
        assert_volume(&d, g, PI / 4.0 * major * major * 10.0 + 1897.398 / 3.0);
        assert_turns(&d, g, (10.0, 20.0));
        let [line] = cosmetic_threads(&d)[..] else {
            panic!("eine Linie erwartet");
        };
        assert_near(line.start, 0.0, 1e-6);
        assert_near(line.end, 10.0, 1e-6);
    }
}

/// Die runde Wand von `s` zwischen den Höhen `lo` und `hi`.
fn half(d: &Document, s: BodyRef, lo: f64, hi: f64) -> Vec<FacePick> {
    let solid = d.body(s).unwrap();
    let wall = faces(solid, is_wall).into_iter().find(|f| {
        let edges = solid.faces[*f].outer.half_edges.iter();
        let z = edges.map(|h| solid.vertices[solid.edges[h.edge].start].point.z);
        let none = (f64::INFINITY, f64::NEG_INFINITY);
        let (a, b) = z.fold(none, |(a, b), z| (a.min(z), b.max(z)));
        (a - lo).abs() < 1e-9 && (b - hi).abs() < 1e-9
    });
    let wall = FaceRef::from_face(solid, wall.unwrap(), &Tolerance::default()).unwrap();
    vec![FacePick {
        body: s,
        faces: vec![wall],
    }]
}

/// T-D5, in Fusion gemessen: Von einer quer geteilten Wand kommt nur die gewählte Hälfte auf Maß,
/// modelliert (1448,481) wie kosmetisch (1552,088). Die andere bleibt r 5.
#[test]
fn only_the_chosen_half_of_a_split_wall_is_worked() {
    for (modeled, want) in [(true, 1448.481), (false, 1552.088)] {
        let mut d = Document::new();
        let s = split_bolt_at(&mut d, 10.0, 20.0, 8.0);
        let mut t = step(half(&d, s, 0.0, 8.0), m10(false), false);
        t.modeled = modeled;
        let g = add(&mut d, "Gewinde", kind(t));
        assert_near(volume(&d, g), want, 0.05);
        let solid = d.body(g).unwrap();
        let old = faces(solid, |f| is_radius(f, 5.0));
        assert_eq!(old.len(), 1, "die obere Hälfte");
        assert!(
            solid.vertices.iter().any(|(_, v)| v.point.z == 8.0),
            "die Stufe liegt an der Teilung"
        );
        assert_eq!(cosmetic_threads(&d).len(), usize::from(!modeled));
        // Ein weiterer Schritt findet beide Hälften wieder.
        assert!(FaceRef::from_face(solid, old[0], &Tolerance::default()).is_ok());
    }
}

/// Dasselbe im Loch einer Platte und mit einer Fase am fernen Ende der stehenden Hälfte.
#[test]
fn the_other_half_keeps_its_chamfer_and_its_hole() {
    // Loch: Ø 8,5 durch 20, geteilt bei 8.
    let mut d = Document::new();
    let b = block(&mut d, v(-10.0, -10.0, 0.0), v(20.0, 20.0, 20.0));
    let pin = cylinder_at(&mut d, 8.5, 20.0, DVec3::ZERO);
    let b = combine(&mut d, b, pin, BoolOp::Difference);
    let s = split_wall(&mut d, b, 8.0);
    let mut t = step(half(&d, s, 0.0, 8.0), m10(true), true);
    t.modeled = false;
    let minor = t.thread.dims.minor;
    let g = add(&mut d, "Gewinde", kind(t));
    let hole = PI / 4.0 * (minor * minor * 8.0 + 8.5 * 8.5 * 12.0);
    assert_volume(&d, g, 8000.0 - hole);
    assert_eq!(d.body(g).unwrap().faces.len(), 6 + 2 + 1);

    // Bolzen mit Fase 1 oben: Die Fase bleibt am Ø 10.
    let mut d = Document::new();
    let b = bolt(&mut d, 10.0, 20.0);
    let b = blend(&mut d, b, 5.0, 20.0, BlendArt::FaseGleich { abstand: 1.0 });
    let whole = volume(&d, b);
    let s = split_wall(&mut d, b, 8.0);
    let mut t = step(half(&d, s, 0.0, 8.0), m10(false), false);
    t.modeled = false;
    let major = t.thread.dims.major;
    let g = add(&mut d, "Gewinde", kind(t));
    assert_volume(&d, g, whole - PI / 4.0 * (100.0 - major * major) * 8.0);
}

/// Zweimal geteilte Wand: nur die Mitte oder nur die beiden Enden gewählt. Ein Querloch in einem
/// stehenden Stück bleibt, wie es ist.
#[test]
fn pieces_between_and_around_the_thread_stay() {
    let major = m10(false).dims.major;
    for drilled in [false, true] {
        for (middle, modeled) in [(true, false), (false, false), (true, true)] {
            let mut d = Document::new();
            let mut b = bolt(&mut d, 10.0, 24.0);
            if drilled {
                b = cross_hole(&mut d, b, 3.0, 0.0, if middle { 4.0 } else { 11.0 });
            }
            let whole = volume(&d, b);
            let s = split_wall(&mut d, b, 8.0);
            let s = split_wall(&mut d, s, 14.0);
            let picks = if middle {
                half(&d, s, 8.0, 14.0)
            } else {
                let mut ends = half(&d, s, 0.0, 8.0);
                ends[0]
                    .faces
                    .extend(half(&d, s, 14.0, 24.0).remove(0).faces);
                ends
            };
            let mut t = step(picks, m10(false), false);
            t.modeled = modeled;
            let g = add(&mut d, "Gewinde", kind(t));
            let length = if middle { 6.0 } else { 18.0 };
            let ring = PI / 4.0 * (100.0 - major * major) * length;
            let want = if modeled {
                whole - PI * 25.0 * length + 1897.398 * length / 30.0
            } else {
                whole - ring
            };
            let got = volume(&d, g);
            let what = format!("Loch {drilled}, Mitte {middle}, modelliert {modeled}");
            assert!((got - want).abs() < 0.05, "{what}: {got}, erwartet {want}");
        }
    }
}

/// Richtung der Nutmitte am unteren Ende der runden Wand, die bei `end` beginnt: Dort ist der
/// kürzere Bogen auf dem Grundkreis die Nut.
fn groove_at(s: &Solid, axis: &Frame, root: f64) -> DVec3 {
    let mut found = Vec::new();
    for (_, e) in s.edges.iter() {
        let mid = e.curve.point(0.5 * (e.t0 + e.t1));
        let local = axis.to_local(mid);
        let at_end = [e.t0, e.t1]
            .iter()
            .all(|t| axis.to_local(e.curve.point(*t)).z.abs() < 1e-6);
        if at_end && local.z.abs() < 1e-6 && (local.truncate().length() - root).abs() < 1e-6 {
            found.push((mid - axis.origin).normalize());
        }
    }
    let [dir] = found[..] else {
        panic!("{} Bögen am Grund", found.len());
    };
    dir
}

/// T-D5, in Fusion gemessen: Die Nutmitte liegt am Anfang der Wand bei Bezugsrichtung × Achse, die
/// Bezugsrichtung ist die X-Richtung der Skizze.
#[test]
fn the_groove_starts_beside_the_sketch_direction() {
    for internal in [false, true] {
        for plane in [StandardPlane::XY, StandardPlane::XZ, StandardPlane::YZ] {
            let frame = plane.frame();
            let mut d = Document::new();
            let spec = m10(internal);
            let (r, root) = if internal {
                (4.25, spec.dims.major / 2.0)
            } else {
                (5.0, spec.dims.minor / 2.0)
            };
            let mut sk = Sketch::new(frame, "Skizze", Tolerance::default());
            let c = sk.add_point(0.0, 0.0).unwrap();
            sk.add_circle(c, r).unwrap();
            if internal {
                sk.add_circle(c, 12.0).unwrap();
            }
            let found = sk.profiles();
            // Beim Loch der Ring zwischen beiden Kreisen.
            let ring = |p: &Profile| p.holes.len() == usize::from(internal);
            let ring = found.profiles.iter().position(ring).unwrap();
            let profiles = ProfileSel::Refs(vec![found.refs[ring].clone()]);
            let sketch = sketch(&mut d, sk, SketchPlane::Standard(plane));
            let solid = FeatureKind::Extrude {
                sketch,
                profiles,
                height: 20.0,
                taper: 0.0,
                options: None,
            };
            let b = add(&mut d, "Extrusion", solid);
            let picks = vec![pick(&d, b, |f| is_radius(f, r))];
            let g = add(&mut d, "Gewinde", kind(step(picks, spec, internal)));
            let got = groove_at(d.body(g).unwrap(), &frame, root);
            let want = frame.x.cross(frame.z);
            assert!(
                got.distance(want) < 1e-6,
                "{plane:?} innen {internal}: {got}"
            );
        }
    }
}

/// Der Winkel hängt an der Wand, nicht am Gewinde und nicht am Körper: am Drehkörper, nach einer
/// Drehung um 37° und bei „12 lang ab oben“ (T-D5).
#[test]
fn the_groove_follows_the_wall() {
    let root = m10(false).dims.minor / 2.0;
    let mut d = Document::new();
    let mut sk = Sketch::new(StandardPlane::XZ.frame(), "Skizze", Tolerance::default());
    let p = [(0.0, 0.0), (5.0, 0.0), (5.0, 20.0), (0.0, 20.0)];
    let p = p.map(|(x, y)| sk.add_point(x, y).unwrap());
    let lines = [0, 1, 2, 3].map(|i| sk.add_line(p[i], p[(i + 1) % 4]).unwrap());
    let profiles = ProfileSel::Refs(sk.profiles().refs);
    let sketch = sketch(&mut d, sk, SketchPlane::Standard(StandardPlane::XZ));
    let turned = FeatureKind::Revolve {
        sketch,
        profiles,
        axis: lines[3],
        options: None,
    };
    let b = add(&mut d, "Drehung", turned);
    let axis = |d: &Document, r: BodyRef| {
        let solid = d.body(r).unwrap();
        let wall = faces(solid, |f| is_radius(f, 5.0))[0];
        let Surface::Cylinder { frame, .. } = solid.faces[wall].surface else {
            unreachable!()
        };
        frame
    };
    let up = Frame::WORLD;
    let of_wall = axis(&d, b);
    let t = kind(m10_on(&d, b, false));
    let g = add(&mut d, "Gewinde", t);
    let got = groove_at(d.body(g).unwrap(), &of_wall, root);
    let want = of_wall.x.cross(of_wall.z);
    assert!(got.distance(want) < 1e-6, "Drehkörper: {got}");
    assert!(
        (want.y.abs() - 1.0).abs() < 1e-9,
        "Bezug ist X: {of_wall:?}"
    );

    let mut d = Document::new();
    let b = bolt(&mut d, 10.0, 20.0);
    let turn = FeatureKind::MoveBodies(BodyMove {
        bodies: vec![b],
        motion: Motion::Free {
            rotation: DQuat::from_rotation_z(37f64.to_radians()),
            translation: DVec3::ZERO,
        },
    });
    let b = add(&mut d, "Verschieben", turn);
    let t = kind(m10_on(&d, b, false));
    let g = add(&mut d, "Gewinde", t);
    let got = groove_at(d.body(g).unwrap(), &up, root);
    assert!(got.distance(v(0.602, -0.799, 0.0)) < 1e-3, "gedreht: {got}");

    let mut d = Document::new();
    let b = bolt(&mut d, 10.0, 20.0);
    let mut t = m10_on(&d, b, false);
    t.part = part(ThreadEnd::High, 12.0, 0.0);
    let g = add(&mut d, "Gewinde", kind(t));
    let top = Frame {
        origin: DVec3::Z * 20.0,
        ..up
    };
    let got = groove_at(d.body(g).unwrap(), &top, root);
    let angle = got.y.atan2(got.x).to_degrees();
    assert_near(angle, 30.0, 1e-3);
}

/// T-D5: Zwei Körper übereinander bekommen je ihren eigenen Anfang; eine Fase nach dem kosmetischen
/// Gewinde geht.
#[test]
fn stacked_bodies_and_a_later_chamfer_match_fusion() {
    let mut d = Document::new();
    let low = cylinder_at(&mut d, 10.0, 8.0, DVec3::ZERO);
    let high = cylinder_at(&mut d, 10.0, 12.0, DVec3::Z * 8.0);
    let picks = [low, high].map(|b| pick(&d, b, is_round)).to_vec();
    let g = add(&mut d, "Gewinde", kind(step(picks, m10(false), false)));
    assert_volume(&d, g, 505.972);
    assert_volume(&d, BodyRef { index: 1, ..g }, 758.958);

    let mut d = Document::new();
    let b = bolt(&mut d, 10.0, 20.0);
    let mut t = m10_on(&d, b, false);
    t.modeled = false;
    let g = add(&mut d, "Gewinde", kind(t));
    let radius = m10(false).dims.major / 2.0;
    let c = blend(
        &mut d,
        g,
        radius,
        20.0,
        BlendArt::FaseGleich { abstand: 1.0 },
    );
    assert_volume(&d, c, 1509.601);
}

/// Gänge bekommt die gewählte Hälfte bis genau an die Teilung; die andere bleibt, wie sie war.
#[test]
fn one_half_of_a_wall_split_across() {
    for diameter in [10.0, 12.0] {
        for (half, turns) in [((0.0, 13.0), 13.0), ((13.0, 30.0), 17.0)] {
            let mut d = Document::new();
            let s = split_bolt(&mut d, diameter);
            let solid = d.body(s).unwrap();
            let wall = faces(solid, is_round).into_iter().find(|f| {
                let edges = solid.faces[*f].outer.half_edges.iter();
                let z = |z: f64| (z - half.0).abs() < 1e-9 || (z - half.1).abs() < 1e-9;
                edges
                    .map(|h| solid.vertices[solid.edges[h.edge].start].point.z)
                    .all(z)
            });
            let wall = FaceRef::from_face(solid, wall.unwrap(), &Tolerance::default()).unwrap();
            let picks = vec![FacePick {
                body: s,
                faces: vec![wall],
            }];
            let g = add(&mut d, "Gewinde", kind(step(picks, m10(false), false)));
            // Die andere Hälfte bleibt, wie sie war (Fusion, T-D5).
            let smooth = PI / 4.0 * diameter * diameter * (30.0 - turns);
            assert_volume(&d, g, smooth + 1897.398 * turns / 30.0);
            assert_turns(&d, g, half);
        }
    }
}

/// Ein Arm ist nur 7 hoch. Die Gänge liegen wie an zwei gleich hohen Armen, von denen einer erst nach
/// dem Gewinde gekürzt wird.
#[test]
fn arms_of_different_height_share_the_thread() {
    let shorten = |d: &mut Document, s: BodyRef| {
        let tool = block(d, v(1.0, -9.0, 7.0), v(8.0, 18.0, 4.0));
        combine(d, s, tool, BoolOp::Difference)
    };
    let mut d = Document::new();
    let s = two_arms(&mut d, 10.0);
    let picks = vec![pick(&d, s, |f| is_radius(f, 5.0))];
    let g = add(&mut d, "Gewinde", kind(step(picks, m10(false), false)));
    let s = shorten(&mut d, g);
    let want = volume(&d, s);
    for diameter in [10.0, 12.0] {
        for order in [[0, 1], [1, 0]] {
            let mut d = Document::new();
            let s = two_arms(&mut d, diameter);
            let s = shorten(&mut d, s);
            let all = pick(&d, s, |f| is_radius(f, diameter / 2.0));
            let faces = order.map(|i: usize| all.faces[i].clone()).to_vec();
            let picks = vec![FacePick { body: s, faces }];
            let g = add(&mut d, "Gewinde", kind(step(picks, m10(false), false)));
            assert_near(volume(&d, g), want, 1e-3);
        }
    }
}

#[test]
fn modeled_step_of_two_walls() {
    let two = |nose: bool, groove: bool| {
        let mut d = Document::new();
        let a = bolt(&mut d, 10.0, 10.0);
        let mut b = cylinder_at(&mut d, 10.0, 10.0, v(30.0, 0.0, 0.0));
        if nose {
            let lug = block(&mut d, v(34.0, -0.5, 4.0), v(2.0, 1.0, 3.0));
            b = combine(&mut d, b, lug, BoolOp::Union);
        }
        if groove {
            let slit = block(&mut d, v(24.0, -0.5, -1.0), v(3.0, 1.0, 12.0));
            b = combine(&mut d, b, slit, BoolOp::Difference);
        }
        let picks = vec![pick(&d, a, is_round), pick(&d, b, is_round)];
        (d, kind(step(picks, m10(false), false)))
    };
    let (mut d, k) = two(false, false);
    let g = add(&mut d, "Gewinde", k);
    for index in 0..2 {
        let r = BodyRef { index, ..g };
        assert_volume(&d, r, 1897.398 / 3.0);
    }
    // Unter der Nase laufen die Gänge wie in Fusion durch.
    let (mut d, k) = two(true, false);
    let g = add(&mut d, "Gewinde", k);
    assert_volume(&d, BodyRef { index: 1, ..g }, 635.760);
    // Mit einer Nut in derselben Wand geht das nicht.
    let (mut d, k) = two(true, true);
    let text = refused(&mut d, k);
    assert!(
        text.contains(&text_of("kernel-thread-protrusion")),
        "{text}"
    );
    // Kein Körper ist halb geändert.
    assert_eq!(cosmetic_threads(&d), []);
    let id = d.features().last().unwrap().id;
    assert!(d.body(first(id)).is_none());
}

#[test]
fn two_walls_of_one_body_get_their_own_thread() {
    let mut d = Document::new();
    let plate = block(&mut d, v(-10.0, -10.0, -5.0), v(50.0, 20.0, 5.0));
    let a = bolt(&mut d, 10.0, 10.0);
    let b = cylinder_at(&mut d, 12.0, 10.0, v(30.0, 0.0, 0.0));
    let s = combine(&mut d, plate, a, BoolOp::Union);
    let s = combine(&mut d, s, b, BoolOp::Union);
    let t = kind(m10_on(&d, s, false));
    let g = add(&mut d, "Gewinde", t);
    assert_volume(&d, g, 5000.0 + 2.0 * 1897.398 / 3.0);
}

#[test]
fn modeled_thread_has_no_line() {
    let mut d = Document::new();
    let b = bolt(&mut d, 10.0, 30.0);
    let mut plain = m10_on(&d, b, false);
    plain.modeled = false;
    let g = add(&mut d, "Gewinde", kind(plain));
    assert_eq!(cosmetic_threads(&d).len(), 1);
    // Ein modelliertes Gewinde auf derselben Wand nimmt auch dem früheren die Linie.
    let again = kind(m10_on(&d, g, false));
    let g = add(&mut d, "Gewinde", again);
    assert_volume(&d, g, 1897.398);
    assert_eq!(cosmetic_threads(&d), []);

    let mut d = Document::new();
    drill(
        &mut d,
        20.0,
        30.0,
        &[(0.0, 0.0)],
        tapped(false, None),
        |_| {},
    );
    assert_eq!(cosmetic_threads(&d).len(), 1);
    let mut d = Document::new();
    drill(
        &mut d,
        20.0,
        30.0,
        &[(0.0, 0.0)],
        tapped(true, None),
        |_| {},
    );
    assert_eq!(cosmetic_threads(&d), []);
}

/// Neben dem modellierten Teil bleibt die Linie eines früheren kosmetischen Gewindes stehen.
#[test]
fn an_earlier_line_stays_beside_the_modeled_part() {
    let mut d = Document::new();
    let b = bolt(&mut d, 10.0, 30.0);
    let mut plain = m10_on(&d, b, false);
    plain.modeled = false;
    let g = add(&mut d, "Gewinde", kind(plain));
    let mut t = m10_on(&d, g, false);
    t.part = part(ThreadEnd::High, 10.0, 0.0);
    let g = add(&mut d, "Gewinde", kind(t));
    assert_volume(&d, g, 1897.398 / 3.0 + PI * 4.925 * 4.925 * 20.0);
    let [line] = cosmetic_threads(&d)[..] else {
        panic!("eine Linie erwartet");
    };
    assert!(line.start.abs() < 1e-6 && (line.end - 20.0).abs() < 1e-6);
}

/// Skizze auf der Stirn, Fase am Kopf und ein kosmetisches Gewinde überleben Aus und Ein.
#[test]
fn switching_keeps_references() {
    let mut d = Document::new();
    let m16 = library(ThreadStandard::IsoMetric, "M16x2", false);
    let head = cylinder_at(&mut d, 16.0, 5.0, v(0.0, 0.0, -5.0));
    let b = bolt(&mut d, 10.0, 20.0);
    let b = combine(&mut d, head, b, BoolOp::Union);
    let shaft = pick(&d, b, |f| is_radius(f, 5.0));
    let g = add(
        &mut d,
        "Gewinde",
        kind(step(vec![shaft], m10(false), false)),
    );
    let s = d.body(g).unwrap();
    let up = |f: &Face| matches!(f.surface, Surface::Plane { frame } if (frame.origin.z - 20.0).abs() < 1e-9);
    let end = FaceRef::from_face(s, faces(s, up)[0], &Tolerance::default()).unwrap();
    let mut sk = Sketch::new(Frame::WORLD, "Skizze", Tolerance::default());
    sk.add_point(1.0, 1.0).unwrap();
    let sketch = sketch(&mut d, sk, SketchPlane::OnFace(end));
    let chamfer = blend(&mut d, g, 8.0, -5.0, BlendArt::FaseGleich { abstand: 0.5 });
    let mut plain = step(
        vec![pick(&d, chamfer, |f| is_radius(f, 8.0))],
        m16.clone(),
        false,
    );
    plain.modeled = false;
    let last = add(&mut d, "Gewinde", kind(plain));
    let with = volume(&d, last);
    let mut smooth = 0.0;
    for modeled in [false, true] {
        d.update(g.feature, |k| {
            let FeatureKind::Thread(t) = k else {
                panic!("kein Gewinde")
            };
            t.modeled = modeled;
        })
        .unwrap();
        for id in [g.feature, chamfer.feature, last.feature] {
            assert_valid(&d, id);
        }
        let f = d.feature(sketch).unwrap();
        assert_eq!((&f.status, f.warning()), (&FeatureStatus::Ok, None));
        let lines = cosmetic_threads(&d);
        assert_eq!(lines.len(), if modeled { 1 } else { 2 });
        assert!(lines.iter().any(|l| l.feature == last.feature));
        if !modeled {
            smooth = volume(&d, last);
        }
    }
    assert_volume(&d, last, with);
    assert!(smooth > with + 200.0, "{smooth} {with}");
}

/// Zwei Schritte nacheinander am selben Körper: Der zweite findet neben sich schon Gänge.
#[test]
fn a_second_step_threads_another_wall() {
    let mut d = Document::new();
    let plate = block(&mut d, v(-10.0, -10.0, -5.0), v(50.0, 20.0, 5.0));
    let a = bolt(&mut d, 10.0, 10.0);
    let b = cylinder_at(&mut d, 10.0, 10.0, v(30.0, 0.0, 0.0));
    let s = combine(&mut d, plate, a, BoolOp::Union);
    let mut s = combine(&mut d, s, b, BoolOp::Union);
    for _ in 0..2 {
        let walls = pick(&d, s, |f| is_radius(f, 5.0));
        let picks = vec![FacePick {
            body: s,
            faces: walls.faces[..1].to_vec(),
        }];
        s = add(&mut d, "Gewinde", kind(step(picks, m10(false), false)));
    }
    assert_volume(&d, s, 5000.0 + 2.0 * 1897.398 / 3.0);
}

/// Ein kosmetisches Gewinde bringt den Kopf auf sein Maß, obwohl der Schaft schon Gänge hat.
#[test]
fn a_cosmetic_thread_resizes_beside_modeled_turns() {
    let mut d = Document::new();
    let m16 = library(ThreadStandard::IsoMetric, "M16x2", false);
    let head = cylinder_at(&mut d, 16.0, 5.0, v(0.0, 0.0, -5.0));
    let shaft = bolt(&mut d, 10.0, 20.0);
    let b = combine(&mut d, head, shaft, BoolOp::Union);
    let shaft = pick(&d, b, |f| is_radius(f, 5.0));
    let turned = add(
        &mut d,
        "Gewinde",
        kind(step(vec![shaft], m10(false), false)),
    );
    let before = volume(&d, turned);
    let r = m16.dims.major / 2.0;
    let mut plain = step(vec![pick(&d, turned, |f| is_radius(f, 8.0))], m16, false);
    plain.modeled = false;
    let last = add(&mut d, "Gewinde", kind(plain));
    let want = before - PI * 5.0 * (64.0 - r * r);
    assert_near(volume(&d, last), want, 1e-6 * want);
    let lines = cosmetic_threads(&d);
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0].feature, last.feature);
}

/// Die zweite Wand ist zu dünn und wächst neben den Gängen der ersten auf ihr Maß.
#[test]
fn a_second_modeled_thread_on_a_thin_wall() {
    let mut d = Document::new();
    let plate = block(&mut d, v(-10.0, -10.0, -5.0), v(50.0, 20.0, 5.0));
    let a = bolt(&mut d, 10.0, 10.0);
    let b = cylinder_at(&mut d, 9.6, 10.0, v(30.0, 0.0, 0.0));
    let s = combine(&mut d, plate, a, BoolOp::Union);
    let mut s = combine(&mut d, s, b, BoolOp::Union);
    for r in [5.0, 4.8] {
        let wall = pick(&d, s, |f| is_radius(f, r));
        s = add(&mut d, "Gewinde", kind(step(vec![wall], m10(false), false)));
    }
    assert_volume(&d, s, 5000.0 + 2.0 * 1897.398 / 3.0);
}

#[test]
fn too_many_turns_is_an_error() {
    let mut d = Document::new();
    let b = bolt(&mut d, 10.0, 301.5);
    let t = kind(m10_on(&d, b, false));
    let text = refused(&mut d, t);
    let want = tr!("kernel-thread-too-many-turns", max = 200);
    assert!(text.contains(&want), "{text}");

    let mut d = Document::new();
    let id = drill_raw(
        &mut d,
        20.0,
        310.0,
        &[(0.0, 0.0)],
        tapped(true, None),
        |h| {
            h.extent = HoleExtent::Distance(305.0);
        },
    );
    let text = error(&d, id);
    assert!(text.contains(&want), "{text}");
}

/// Der Kernel nennt Grund und Abhilfe; von einer Nut ist nur die Rede, wo eine ist.
#[test]
fn a_trim_reason_brings_its_own_remedy() {
    let mut d = Document::new();
    let b = bolt(&mut d, m10(false).dims.major, 10.0);
    let tool = block(&mut d, v(3.0, -1.0, -1.0), v(5.0, 2.0, 12.0));
    let b = combine(&mut d, b, tool, BoolOp::Difference);
    let b = round_groove(&mut d, b);
    let wall = pick(&d, b, |f| is_radius(f, m10(false).dims.major / 2.0));
    let text = refused(&mut d, kind(step(vec![wall], m10(false), false)));
    assert!(
        text.ends_with(&text_of("kernel-thread-cutout-rounded")),
        "{text}"
    );
}

#[test]
fn a_thread_without_length_is_an_error() {
    let mut d = Document::new();
    let b = bolt(&mut d, 10.0, 30.0);
    let mut t = m10_on(&d, b, false);
    t.part = part(ThreadEnd::Low, 0.0, 0.0);
    let text = refused(&mut d, kind(t));
    assert!(text.contains(&text_of("kernel-thread-too-short")), "{text}");
}

#[test]
fn a_length_beyond_the_wall_is_refused_before_cutting() {
    for (length, offset) in [(30.1, 0.0), (20.0, 10.1)] {
        let mut d = Document::new();
        let b = bolt(&mut d, 10.0, 30.0);
        let mut t = m10_on(&d, b, false);
        t.part = part(ThreadEnd::High, length, offset);
        let text = refused(&mut d, kind(t));
        assert!(text.contains(&text_of("thread-error-length")), "{text}");
    }
    // Die Bohrung ist 25 tief, die Platte nur 20 dick: Die Linie dürfte länger sein, der Gang nicht.
    for (length, offset, want) in [
        (22.0, 0.0, "thread-error-modeled-hole-length"),
        (23.0, 21.0, "thread-error-modeled-hole-length"),
        (26.0, 0.0, "hole-error-thread-length"),
    ] {
        let mut d = Document::new();
        let tap = tapped(true, Some((length, offset)));
        let id = drill_raw(&mut d, 20.0, 20.0, &[(0.0, 0.0)], tap, |h| {
            h.extent = HoleExtent::Distance(25.0);
        });
        let text = error(&d, id);
        assert!(text.contains(&text_of(want)), "{text}");
    }
}

/// Querschnitt zwischen Kern und Grund mal Länge: So viel nimmt das Innengewinde weg.
fn removed(spec: &ThreadSpec, flank_angle: f64, length: f64) -> f64 {
    let dims = &spec.dims;
    let (a, b, f) = (
        dims.minor / 2.0,
        dims.major / 2.0,
        dims.pitch_diameter / 2.0,
    );
    let tan = (flank_angle / 2.0).to_radians().tan();
    // Halber Winkel der Nut im Abstand r von der Achse.
    let groove = |r: f64| PI / dims.pitch * (dims.pitch / 2.0 - 2.0 * tan * (r - f));
    let slope = (groove(b) - groove(a)) / (b - a);
    let at = |r: f64| r * r * groove(a) + slope * (2.0 / 3.0 * r.powi(3) - a * r * r);
    (at(b) - at(a)) * length
}

#[test]
fn pipe_thread_uses_55_degrees() {
    let mut d = Document::new();
    let b = bolt(&mut d, 14.0, 10.0);
    let g = library(ThreadStandard::PipeParallel, "G 1/4", false);
    let picks = vec![pick(&d, b, is_round)];
    let t = add(&mut d, "Gewinde", kind(step(picks, g.clone(), false)));
    // Außen wie innen gerechnet: Der Gang ist der Rest des Rings.
    let dims = &g.dims;
    let (a, b, f) = (
        dims.minor / 2.0,
        dims.major / 2.0,
        dims.pitch_diameter / 2.0,
    );
    let ridge = |angle: f64| {
        let tan = (angle / 2.0_f64).to_radians().tan();
        let n = 20_000;
        let h = (b - a) / f64::from(n);
        (0..n)
            .map(|i| a + (f64::from(i) + 0.5) * h)
            .map(|r| 2.0 * r * h * PI / dims.pitch * (dims.pitch / 2.0 - 2.0 * tan * (r - f)))
            .sum::<f64>()
    };
    let want = |angle: f64| (PI * a * a + ridge(angle)) * 10.0;
    assert_volume(&d, t, want(55.0));
    assert!((want(55.0) - want(60.0)).abs() > 0.1);
}

// --- Bohrung ---

fn tapped(modeled: bool, range: Option<(f64, f64)>) -> HoleTap {
    HoleTap::Tapped {
        thread: m10(true),
        range: range.map(|(length, offset)| ThreadRange { length, offset }),
        modeled,
    }
}

fn error(d: &Document, id: FeatureId) -> String {
    match &d.feature(id).unwrap().status {
        FeatureStatus::Error(m) => m.clone(),
        s => panic!("kein Fehler: {s:?}"),
    }
}

/// Punkte auf der Oberseite von `body` in der Höhe `z`.
fn points_on(
    d: &mut Document,
    body: BodyRef,
    z: f64,
    points: &[(f64, f64)],
) -> Vec<(FeatureId, PointId)> {
    let s = d.body(body).unwrap();
    let top = |id| planora_sketch::plane_of_face(s, id).is_some_and(|p| p.z.z > 0.999);
    let (top, _) = s.faces.iter().find(|(id, _)| top(*id)).unwrap();
    let face = FaceRef::from_face(s, top, &Tolerance::default()).unwrap();
    // Die Skizze zählt ab dem Ursprung der Fläche, hier einer Ecke.
    let plane = planora_sketch::plane_of_face(s, top).unwrap();
    let mut sk = Sketch::new(plane, "Punkte", Tolerance::default());
    let ids: Vec<PointId> = points
        .iter()
        .map(|(x, y)| {
            let p = plane.to_local(v(*x, *y, z));
            sk.add_point(p.x, p.y).unwrap()
        })
        .collect();
    let id = sketch(d, sk, SketchPlane::OnFace(face));
    ids.into_iter().map(|p| (id, p)).collect()
}

/// Bohrung 12 tief mit Spitze 118° von oben an `points`, geändert durch `edit`.
fn hole(
    d: &mut Document,
    body: BodyRef,
    z: f64,
    points: &[(f64, f64)],
    tap: HoleTap,
    edit: impl FnOnce(&mut HoleFeature),
) -> FeatureId {
    let mut h = HoleFeature {
        placement: HolePlacement::FromSketch(points_on(d, body, z, points)),
        shape: HoleShape::Simple,
        tap,
        diameter: 8.0,
        tip_angle: Some(118.0),
        extent: HoleExtent::Distance(12.0),
        flip: false,
        participants: Participants::Auto,
        kept: Vec::new(),
    };
    edit(&mut h);
    d.add_feature("Bohrung", FeatureKind::Hole(Box::new(h)))
        .unwrap()
}

/// Platte `width` × `width` × `height` um die z-Achse mit der Bohrung [`hole`].
fn drill_raw(
    d: &mut Document,
    width: f64,
    height: f64,
    points: &[(f64, f64)],
    tap: HoleTap,
    edit: impl FnOnce(&mut HoleFeature),
) -> FeatureId {
    let corner = v(-width / 2.0, -width / 2.0, 0.0);
    let q = block(d, corner, v(width, width, height));
    hole(d, q, height, points, tap, edit)
}

#[track_caller]
fn drill(
    d: &mut Document,
    width: f64,
    height: f64,
    points: &[(f64, f64)],
    tap: HoleTap,
    edit: impl FnOnce(&mut HoleFeature),
) -> FeatureId {
    let id = drill_raw(d, width, height, points, tap, edit);
    assert_valid(d, id);
    assert_eq!(d.feature(id).unwrap().warning(), None);
    id
}

#[test]
fn tapped_hole_matches_fusion() {
    let mut d = Document::new();
    let tap = tapped(true, Some((10.0, 0.0)));
    let id = drill(&mut d, 20.0, 20.0, &[(0.0, 0.0)], tap, |_| {});
    assert_volume(&d, first(id), 7168.983);
}

/// Höhen der ebenen Endflächen des Gangs.
fn groove_ends(d: &Document, body: BodyRef) -> Vec<f64> {
    let faces = d.body(body).unwrap().faces.iter();
    faces
        .filter(|(_, f)| {
            f.tag
                .as_ref()
                .is_some_and(|t| t.role.contains("gewinde:ende"))
        })
        .filter_map(|(_, f)| match &f.surface {
            Surface::Plane { frame } => Some(frame.origin.z),
            _ => None,
        })
        .collect()
}

/// Stellring mit Madenschraube: Die Gewindebohrung mündet quer in eine fertige Längsbohrung. Mit „Bohrung“ und mit
/// „Gewinde“ am fertigen Querloch endet der Gang auf derselben Höhe; weil die Achse der Bohrung nach unten
/// zeigt und die des Zylinders nach oben, liegt die Nut anders (T-D5). Der andere Weg, erst das Gewinde, dann die
/// Längsbohrung, nimmt fast gleich viel weg: Nur der Anfang des Gangs liegt anders.
#[test]
fn a_set_screw_hole_opens_into_the_bore() {
    let corner = v(-15.0, -15.0, -15.0);
    let size = v(30.0, 30.0, 30.0);
    let down = |h: &mut HoleFeature| {
        h.extent = HoleExtent::Distance(15.0);
        h.tip_angle = None;
    };
    let mut d = Document::new();
    let first_thread = {
        let q = block(&mut d, corner, size);
        let id = hole(&mut d, q, 15.0, &[(0.0, 0.0)], tapped(true, None), down);
        assert_valid(&d, id);
        cross_hole(&mut d, first(id), 16.0, 0.0, 0.0)
    };
    let want = volume(&d, first_thread);
    let bored = |d: &mut Document| {
        let q = block(d, corner, size);
        cross_hole(d, q, 16.0, 0.0, 0.0)
    };

    let mut d = Document::new();
    let q = bored(&mut d);
    let id = hole(&mut d, q, 15.0, &[(0.0, 0.0)], tapped(true, None), down);
    assert_valid(&d, id);
    assert_eq!(d.feature(id).unwrap().warning(), None);
    let by_hole = volume(&d, first(id));
    let ends = groove_ends(&d, first(id));
    assert!(!ends.is_empty());

    let mut d = Document::new();
    let q = bored(&mut d);
    let drill = cylinder_at(&mut d, 8.4, 20.0, v(0.0, 0.0, 0.0));
    let q = combine(&mut d, q, drill, BoolOp::Difference);
    let wall = pick(&d, q, |f| is_radius(f, 4.2));
    let g = add(&mut d, "Gewinde", kind(step(vec![wall], m10(true), true)));
    let by_step = volume(&d, g);
    let same = |z: &f64| (z - ends[0]).abs() < 1e-9;
    assert!(ends.iter().all(same) && groove_ends(&d, g).iter().all(same));
    assert!((by_hole - by_step).abs() < 0.03, "{by_hole} {by_step}");
    assert!((by_hole - want).abs() < 0.5, "{by_hole} statt {want}");
}

/// Sackloch 118°, volle Länge und Teillänge, ohne und mit Senkung: Das Gewinde nimmt genau seine Nut
/// weg, und zwar auf der Länge der kosmetischen Linie.
#[test]
fn blind_holes_with_and_without_a_sink() {
    let shapes = [
        HoleShape::Simple,
        HoleShape::Counterbore {
            diameter: 16.0,
            depth: 4.0,
        },
        HoleShape::Countersink {
            diameter: 14.0,
            angle: 90.0,
        },
    ];
    for shape in shapes {
        for range in [None, Some((11.0, 1.3))] {
            let build = |modeled| {
                let mut d = Document::new();
                let id = drill(
                    &mut d,
                    30.0,
                    25.0,
                    &[(2.0, -1.0)],
                    tapped(modeled, range),
                    |h| {
                        h.shape = shape;
                        h.extent = HoleExtent::Distance(16.0);
                    },
                );
                let v = volume(&d, first(id));
                (d, v)
            };
            let (plain, smooth) = build(false);
            let (_, cut) = build(true);
            let [line] = cosmetic_threads(&plain)[..] else {
                panic!("eine Linie erwartet");
            };
            let want = removed(&m10(true), 60.0, line.end - line.start);
            let got = smooth - cut;
            assert!(
                (got - want).abs() < 1e-3,
                "{shape:?} {range:?}: {got}, {want}"
            );
        }
    }
}

#[test]
fn hole_through_two_bodies_threads_both() {
    let build = |modeled| {
        let mut d = Document::new();
        block(&mut d, v(-10.0, -10.0, 0.0), v(20.0, 20.0, 10.0));
        let id = {
            let q = block(&mut d, v(-10.0, -10.0, 10.0), v(20.0, 20.0, 10.0));
            hole(&mut d, q, 20.0, &[(0.0, 0.0)], tapped(modeled, None), |h| {
                h.extent = HoleExtent::All;
            })
        };
        assert_valid(&d, id);
        [0, 1].map(|index| volume(&d, BodyRef { feature: id, index }))
    };
    let (smooth, cut) = (build(false), build(true));
    let want = removed(&m10(true), 60.0, 10.0);
    for (a, b) in smooth.iter().zip(cut) {
        assert!((a - b - want).abs() < 1e-3, "{a} {b} {want}");
    }
}

const FOUR: [(f64, f64); 4] = [(-15.0, -15.0), (15.0, -15.0), (15.0, 15.0), (-15.0, 15.0)];

#[test]
fn hole_pattern_of_modeled_threads() {
    // Ein Querloch durch eine der vier Bohrungen.
    let build = |modeled, points: &[(f64, f64)]| {
        let mut d = Document::new();
        let q = block(&mut d, v(-30.0, -30.0, 0.0), v(60.0, 60.0, 20.0));
        let mut sk = Sketch::new(Frame::WORLD, "Kreis", Tolerance::default());
        let p = sk.add_point(-15.0, 13.0).unwrap();
        sk.add_circle(p, 1.5).unwrap();
        let profiles = ProfileSel::Refs(sk.profiles().refs);
        let sketch = sketch(&mut d, sk, SketchPlane::Standard(StandardPlane::YZ));
        let tool = FeatureKind::Extrude {
            sketch,
            profiles,
            height: 40.0,
            taper: 0.0,
            options: None,
        };
        let tool = add(&mut d, "Extrusion", tool);
        let q = combine(&mut d, q, tool, BoolOp::Difference);
        let id = hole(&mut d, q, 20.0, points, tapped(modeled, None), |_| {});
        assert_valid(&d, id);
        assert_eq!(d.feature(id).unwrap().warning(), None);
        volume(&d, first(id))
    };
    let threads = |points: &[(f64, f64)]| build(false, points) - build(true, points);
    let whole = removed(&m10(true), 60.0, 12.0);
    // Das Querloch nimmt der zweiten Bohrung etwas von ihrer Nut.
    let crossed = threads(&FOUR[1..2]);
    assert!(crossed < whole - 1.0, "{crossed} {whole}");
    assert_near(threads(&FOUR), 3.0 * whole + crossed, 1e-3);
}

/// Neben einer der Bohrungen liegt ein Loch so nah, dass für ihre Nut kein Platz ist.
#[test]
fn one_failed_thread_of_four_is_a_warning() {
    let build = |modeled, points: &[(f64, f64)]| {
        let mut d = Document::new();
        let q = block(&mut d, v(-30.0, -30.0, 0.0), v(60.0, 60.0, 20.0));
        let tool = cylinder_at(&mut d, 6.0, 30.0, v(-15.0, 15.0 + 4.263 + 3.0 + 0.4, -5.0));
        let q = combine(&mut d, q, tool, BoolOp::Difference);
        let id = hole(&mut d, q, 20.0, points, tapped(modeled, None), |_| {});
        (d, id)
    };
    let (plain, id) = build(false, &FOUR);
    let smooth = volume(&plain, first(id));
    let (d, id) = build(true, &FOUR);
    assert_valid(&d, id);
    let warning = d.feature(id).unwrap().warning().unwrap().to_string();
    let cause = text_of("kernel-thread-neighbour");
    assert!(warning.contains(&cause), "{warning}");
    let start = tr!("hole-warning-modeled", n = 1, cause = "");
    assert!(warning.starts_with(start.trim()), "{warning}");
    let got = smooth - volume(&d, first(id));
    let want = 3.0 * removed(&m10(true), 60.0, 12.0);
    assert!((got - want).abs() < 1e-3, "{got} {want}");
    assert_eq!(cosmetic_threads(&d), []);
    // Scheitert jede, ist es ein Fehler.
    let (d, id) = build(true, &FOUR[3..]);
    let text = error(&d, id);
    assert!(text.contains(&cause), "{text}");
}

/// Die Bohrung geht durch zwei Körper, am unteren ist für die Nut kein Platz.
#[test]
fn a_thread_that_fails_in_one_body_is_incomplete() {
    let build = |modeled| {
        let mut d = Document::new();
        let q = block(&mut d, v(-10.0, -10.0, 0.0), v(20.0, 20.0, 10.0));
        let tool = cylinder_at(&mut d, 4.0, 30.0, v(0.0, 4.263 + 2.0 + 0.4, -5.0));
        combine(&mut d, q, tool, BoolOp::Difference);
        let q = block(&mut d, v(-10.0, -10.0, 10.0), v(20.0, 20.0, 10.0));
        let tap = tapped(modeled, None);
        let id = hole(&mut d, q, 20.0, &[(0.0, 0.0)], tap, |h| {
            h.extent = HoleExtent::All;
        });
        assert_valid(&d, id);
        let mut all = [0, 1].map(|index| volume(&d, BodyRef { feature: id, index }));
        all.sort_by(f64::total_cmp);
        (all, d.feature(id).unwrap().warning().map(str::to_string))
    };
    let ((smooth, none), (cut, warning)) = (build(false), build(true));
    assert_eq!(none, None);
    assert_near(smooth[0], cut[0], 1e-9);
    assert_near(smooth[1] - cut[1], removed(&m10(true), 60.0, 10.0), 1e-3);
    let warning = warning.unwrap();
    let start = tr!("hole-warning-modeled-partial", n = 1, cause = "");
    assert!(warning.starts_with(start.trim()), "{warning}");
    assert!(
        warning.contains(&text_of("kernel-thread-neighbour")),
        "{warning}"
    );
}

// --- Spätere Schritte ---

/// Steigt eine Schraubenlinie um die Achse durch (`x`, 0) mit dem Drehsinn?
fn right_handed_turns(s: &Solid, x: f64) -> bool {
    let turn = s.edges.iter().find_map(|(_, e)| {
        let at = |i: f64| e.curve.point(e.t0 + (e.t1 - e.t0) * i) - DVec3::X * x;
        let (a, b, end) = (at(0.0), at(0.1), at(1.0));
        let from_axis = |p: DVec3| p.truncate().length();
        let spin = a.truncate().perp_dot(b.truncate());
        let helix = (from_axis(a) - from_axis(end)).abs() < 1e-6
            && (a.z - end.z).abs() > 0.1
            && spin.abs() > 1e-3;
        helix.then_some(spin * (b.z - a.z) > 0.0)
    });
    turn.expect("keine Schraubenlinie")
}

#[test]
fn a_threaded_body_can_be_arranged_and_mirrored() {
    let mut d = Document::new();
    let b = cylinder_at(&mut d, 10.0, 12.0, v(20.0, 0.0, 0.0));
    let t = kind(m10_on(&d, b, false));
    let g = add(&mut d, "Gewinde", t);
    let one = volume(&d, g);
    assert_near(one, 0.4 * 1897.398, 0.04);
    assert!(right_handed_turns(d.body(g).unwrap(), 20.0));
    let row = |axis, count, value| Row {
        axis,
        count,
        spread: Spread::Spacing,
        value,
        way: Way::One,
    };
    let pattern = FeatureKind::Pattern(Box::new(PatternStep {
        objects: vec![g].into(),
        layout: PatternLayout::Rect {
            first: row(Some(AxisRef::Standard(StdAxis::X)), 3.0, 20.0),
            second: row(None, 1.0, 0.0),
        },
        suppressed: vec![],
        names: Default::default(),
    }));
    let p = add(&mut d, "Anordnung", pattern);
    for index in 0..2 {
        assert_volume(&d, BodyRef { index, ..p }, one);
    }
    let mirror = FeatureKind::Mirror(Box::new(MirrorStep {
        objects: vec![g].into(),
        plane: PlaneBase::Standard(StandardPlane::YZ),
        join: false,
        names: Default::default(),
    }));
    let m = add(&mut d, "Spiegeln", mirror);
    assert_volume(&d, m, one);
    assert!(!right_handed_turns(d.body(m).unwrap(), -20.0));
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

/// Was die Nut von M10x1,5 auf 30 mm wegnimmt: Bolzen auf Maß minus der Messung aus Fusion.
fn m10_groove() -> f64 {
    30.0 * PI * 4.925 * 4.925 - 1897.398
}

/// Die Ebenen neben der gewählten Wand wandern mit. Am Langloch liegt die Nut seitlich im Freien; sie
/// nimmt auf 30 mm (20 volle Gänge) je Ende 177,988 mm³ weg (nachgerechnet: Nut am Halbkreis und die
/// beiden Zwickel hinter den Ebenen). Nichts davon darf vom Ausgangsmaß abhängen; früher blieben die
/// Ebenen bei manchen Breiten still stehen.
#[test]
fn walls_with_smooth_neighbours_move_along() {
    let check =
        |what: &str, build: &dyn Fn(&mut Document) -> BodyRef, internal: bool, want: f64| {
            for both in [false, true] {
                let mut d = Document::new();
                let b = build(&mut d);
                let chosen = |f: &Face| is_round(f) && (both || f.surface.frame().origin.x > 20.0);
                let modeled = step(vec![pick(&d, b, chosen)], m10(internal), internal);
                assert!(modeled.modeled);
                let cosmetic = ThreadFeature {
                    modeled: false,
                    ..modeled.clone()
                };
                if internal || !both || what == "Langbolzen 10" {
                    let g = add(&mut d, "Gewinde", kind(modeled));
                    let grooves = if both { 2.0 } else { 1.0 };
                    let groove = if internal { 177.988 } else { m10_groove() };
                    assert_volume(&d, g, want - grooves * groove);
                }
                let mut d = Document::new();
                build(&mut d);
                let c = add(&mut d, "Gewinde", kind(cosmetic));
                assert_volume(&d, c, want);
            }
        };
    for width in [8.526, 8.4, 7.0, 6.0] {
        let slotted = |d: &mut Document| {
            let q = block(d, DVec3::ZERO, v(40.0, 30.0, 30.0));
            let tool = stadium(d, 16.0 + width, width, 30.0, DVec2::new(20.0, 15.0));
            combine(d, q, tool, BoolOp::Difference)
        };
        check(&format!("Langloch {width}"), &slotted, true, 30194.739);
    }
    for width in [9.85, 10.0, 11.0, 12.0] {
        let bolt = |d: &mut Document| stadium(d, 16.0 + width, width, 30.0, DVec2::new(20.0, 0.0));
        check(&format!("Langbolzen {width}"), &bolt, false, 7014.039);
    }
}

/// Dasselbe an einer gerundeten Kante eines Quaders: Beide Seiten rücken mit auf das Maß.
#[test]
fn a_rounded_edge_moves_its_sides_along() {
    for radius in [4.925, 5.0, 5.5, 6.0] {
        let mut d = Document::new();
        let q = block(&mut d, DVec3::ZERO, v(20.0, 20.0, 30.0));
        let s = d.body(q).unwrap();
        let near = |p: DVec3| p.truncate().length() < 1e-9;
        let (edge, _) = s
            .edges
            .iter()
            .find(|(_, e)| near(e.curve.point(e.t0)) && near(e.curve.point(e.t1)))
            .unwrap();
        let edges = vec![EdgeRef::from_edge(s, edge, &Tolerance::default()).unwrap()];
        let round = FeatureKind::Verrunden {
            body: q,
            edges,
            art: BlendArt::Rundung { radius },
            tangentenkette: true,
        };
        let q = add(&mut d, "Rundung", round);
        let modeled = kind(m10_on(&d, q, false));
        let g = add(&mut d, "Gewinde", modeled);
        let side = 20.0 - (radius - 4.925);
        let sized = 30.0 * (side * side - (1.0 - PI / 4.0) * 4.925 * 4.925);
        assert_volume(&d, g, sized - m10_groove());
    }
}

/// Ovalbolzen aus vier Bögen: Alle wandern bei jedem Maß mit, und modelliert läuft die Nut an den kleinen
/// Bögen ins Freie. Was sie auf 20 mm wegnimmt, ist nachgerechnet (nicht in Fusion gemessen).
#[test]
fn an_oval_bolt_gets_its_thread_at_every_size() {
    for (small, groove, r) in [(0.3_f64, 101.293), (1.0, 99.988), (2.0, 91.553)]
        .into_iter()
        .flat_map(|(s, g)| [4.925, 5.0, 5.4].map(|r| (s, g, r)))
    {
        let x: f64 = 2.0;
        let y = ((4.925 - small).powi(2) - x * x).sqrt();
        let (c, s) = (x / (4.925 - small), y / (4.925 - small));
        let mut sk = Sketch::new(Frame::WORLD, "Oval", Tolerance::default());
        let mut p = |x: f64, y: f64| sk.add_point(x, y).unwrap();
        let mids = [p(0.0, 0.0), p(x, y), p(2.0 * x, 0.0), p(x, -y)];
        let ends = [
            p(r * c, -r * s),
            p(r * c, r * s),
            p(2.0 * x - r * c, r * s),
            p(2.0 * x - r * c, -r * s),
        ];
        for i in 0..4 {
            sk.add_arc(mids[i], ends[i], ends[(i + 1) % 4]).unwrap();
        }
        let mut d = Document::new();
        let sketch = sketch(&mut d, sk, SketchPlane::Standard(StandardPlane::XY));
        let bolt = FeatureKind::Extrude {
            sketch,
            profiles: ProfileSel::Index(0),
            height: 20.0,
            taper: 0.0,
            options: None,
        };
        let b = add(&mut d, "Oval", bolt);
        let wall = |f: &Face| is_radius(f, r) && f.surface.frame().origin.x.abs() < 1e-6;
        let t = step(vec![pick(&d, b, wall)], m10(false), false);
        let cosmetic = ThreadFeature {
            modeled: false,
            ..t.clone()
        };
        let mut plain = d.clone();
        let sized = add(&mut plain, "Gewinde", kind(cosmetic));
        let g = add(&mut d, "Gewinde", kind(t));
        assert_near(volume(&d, g), volume(&plain, sized) - groove, 0.02);
    }
}

/// Gerundete Nut: auf Nennmaß wie bisher, an einem zu dicken Bolzen ein Fehler mit Rat.
#[test]
fn rounded_groove_edges_need_the_nominal_size() {
    let mut d = Document::new();
    let b = bolt(&mut d, 10.8, 10.0);
    let tool = block(&mut d, v(3.0, -1.0, -1.0), v(5.0, 2.0, 12.0));
    let b = combine(&mut d, b, tool, BoolOp::Difference);
    let b = round_groove(&mut d, b);
    let t = step(vec![pick(&d, b, |f| is_radius(f, 5.4))], m10(false), false);
    let got = refused(&mut d, kind(t));
    let reason = tr!("kernel-thread-edge-too-far");
    assert!(got.ends_with(reason.as_str()), "{got}");
}

/// Auf Nennmaß soll eine gerundete Kante gehen: Der Überstand bleibt unter 0,105 Steigungen.
#[test]
fn nominal_walls_of_the_library_are_near_the_size() {
    let library = ThreadLibrary::default();
    let mut far = Vec::new();
    let mut count = 0;
    for standard in library.standards(false) {
        for (size, nominal) in library.sizes(standard) {
            for designation in library.designations(standard, &size) {
                for internal in [false, true] {
                    for class in library.classes_of(standard, &designation, internal) {
                        let Ok(spec) = ThreadSpec::from_library(
                            &library,
                            standard,
                            &designation,
                            &class,
                            internal,
                            true,
                        ) else {
                            continue;
                        };
                        count += 1;
                        // Tiefe des Kerns unter dem Nenndurchmesser, in Steigungen.
                        let depth = match standard {
                            ThreadStandard::PipeParallel => 1.280_654,
                            _ => 1.082_532,
                        };
                        let d = &spec.dims;
                        let surplus = if internal {
                            d.minor - (nominal - depth * d.pitch)
                        } else {
                            nominal - d.major
                        };
                        if surplus / 2.0 > 0.105 * d.pitch {
                            far.push(format!("{designation} {class}"));
                        }
                    }
                }
            }
        }
    }
    assert!(count > 800);
    assert!(far.is_empty(), "{far:#?}");
}

// --- Messtests ---

/// Netz aller sichtbaren Körper mit der Sehne der Ansicht.
fn mesh_all(d: &Document) {
    let options = planora_mesh::TessellationOptions {
        chord_tolerance: 0.05,
    };
    for b in d.visible_bodies() {
        let mesh = planora_mesh::tessellate(b.solid, &options).unwrap();
        assert!(planora_mesh::is_watertight(&mesh, 1e-6));
    }
}

/// Rechnet dreimal, druckt Schritt und Netz und liefert die längste Dauer beider zusammen, in Sekunden.
fn slowest(
    what: &str,
    run: impl Fn(&mut Document) -> FeatureId,
    build: impl Fn() -> Document,
) -> f64 {
    let mut worst = 0.0_f64;
    for _ in 0..3 {
        let mut d = build();
        let start = Instant::now();
        let id = run(&mut d);
        let step = start.elapsed().as_secs_f64();
        mesh_all(&d);
        let took = start.elapsed().as_secs_f64();
        println!("{what}: Schritt {step:.3} s, samt Netz {took:.3} s");
        assert_valid(&d, id);
        assert_eq!(d.feature(id).unwrap().warning(), None);
        worst = worst.max(took);
    }
    worst
}

/// „Gewinde“ M10x1,5 mit 20 Gängen samt Netz.
#[test]
#[ignore = "Messtest, nur im Release sinnvoll"]
fn twenty_modeled_turns_with_mesh_are_fast() {
    let bolted = || {
        let mut d = Document::new();
        bolt(&mut d, 10.0, 30.0);
        d
    };
    let run = |d: &mut Document| {
        let body = d.visible_bodies()[0].body;
        let t = kind(m10_on(d, body, false));
        d.add_feature("Gewinde", t).unwrap()
    };
    let worst = slowest("Gewinde mit 20 Gängen", run, bolted);
    assert!(worst < 3.0, "{worst:.3} s, erlaubt 3 s");
}

/// Grenze für 16 Bohrungen: das Doppelte der ersten Messung (27.12.2026, Release, Windows, ohne
/// andere Läufe: 14,1 bis 14,9 s).
const SIXTEEN_HOLES_SECONDS: f64 = 30.0;

/// Platte mit 16 modellierten Gewindebohrungen M6, 10 tief, samt Netz.
#[test]
#[ignore = "Messtest, nur im Release sinnvoll"]
fn sixteen_modeled_holes_are_fast() {
    let plate = || {
        let mut d = Document::new();
        block(&mut d, v(-40.0, -40.0, 0.0), v(80.0, 80.0, 15.0));
        d
    };
    let run = |d: &mut Document| {
        let body = d.visible_bodies()[0].body;
        let at = |i: u32| -30.0 + 20.0 * f64::from(i);
        let points: Vec<(f64, f64)> = (0..16).map(|i| (at(i % 4), at(i / 4))).collect();
        let tap = HoleTap::Tapped {
            thread: library(ThreadStandard::IsoMetric, "M6x1", true),
            range: Some(ThreadRange {
                length: 10.0,
                offset: 0.0,
            }),
            modeled: true,
        };
        hole(d, body, 15.0, &points, tap, |_| {})
    };
    let worst = slowest("16 Gewindebohrungen M6", run, plate);
    assert!(
        worst < SIXTEEN_HOLES_SECONDS,
        "{worst:.3} s, erlaubt {SIXTEEN_HOLES_SECONDS} s"
    );
}

/// T-C6, in Fusion gemessen: Am zu dicken Bolzen behält die Fase ihre Größe, auch ohne Gänge.
#[test]
fn a_small_chamfer_moves_along_without_turns() {
    for (size, want) in [(0.3, 2284.675), (0.6, 2280.695)] {
        let mut d = Document::new();
        let b = bolt(&mut d, 10.8, 30.0);
        let b = blend(&mut d, b, 5.4, 30.0, BlendArt::FaseGleich { abstand: size });
        let mut t = m10_on(&d, b, false);
        t.modeled = false;
        let g = add(&mut d, "Gewinde", kind(t));
        assert_near(volume(&d, g), want, 0.02);
    }
}

/// T-C5: Ein feineres Gewinde auf dem glatten Rest macht ihn neben den Gängen etwas dicker, von r 4,925
/// auf 4,942. Der erste Teil bleibt ganz, wie er ist. In Fusion gehört seine Spitze zur selben Fläche wie
/// der Rest und wächst mit: 0,527 mm³ je mm auf 14,5 % von 8 mm, das sind die 0,61 mm³ bis zu den dort
/// gemessenen 1356,191. Soll: 1426,722 mit dem Rest auf Maß, weniger 71,165 für acht Gänge M10x1.
#[test]
fn a_finer_thread_on_the_smooth_rest() {
    let mut d = Document::new();
    let b = bolt(&mut d, 10.0, 20.0);
    let mut t = m10_on(&d, b, false);
    t.part = part(ThreadEnd::Low, 8.0, 0.0);
    let g = add(&mut d, "Gewinde", kind(t));
    assert_near(volume(&d, g), 1420.398, 0.02);
    let rest = |f: &Face| {
        let low = |s: &Solid, f: &Face| {
            let edges = f
                .outer
                .half_edges
                .iter()
                .chain(f.inner.iter().flat_map(|l| &l.half_edges));
            edges
                .map(|h| s.edges[h.edge].curve.point(s.edges[h.edge].t0).z)
                .fold(f64::MAX, f64::min)
        };
        is_radius(f, 4.925) && low(d.body(g).unwrap(), f) > 7.9
    };
    let picks = vec![pick(&d, g, rest)];
    let fine = library(ThreadStandard::IsoMetric, "M10x1", false);
    let mut t = step(picks, fine, false);
    t.part = part(ThreadEnd::High, 8.0, 0.0);
    let g = add(&mut d, "Gewinde fein", kind(t));
    assert_near(volume(&d, g), 1355.557, 0.02);
    let radii = |r: f64| {
        d.body(g)
            .unwrap()
            .faces
            .iter()
            .filter(|(_, f)| is_radius(f, r))
            .count()
    };
    assert!(radii(4.942) > 0 && radii(4.925) > 0);
}
