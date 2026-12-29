//! Schritte „Körper teilen“, „Fläche teilen“, „Silhouette geteilt“ (TP 13 Etappe 3).
//! Sollwerte aus Fusion: Entwurf §9, Fälle P, Q und S.

use planora_feature::planes::{AxisRef, PlaneBase, PlaneDef, PlaneFeature, StdAxis};
use planora_feature::*;
use planora_i18n::tr;
use planora_kernel::face_ops::SilhouetteKind;
use planora_kernel::{BoolOp, Face, Id, Kernel, Solid};
use planora_math::{DVec3, Frame, Tolerance};
use planora_sketch::Sketch;
use planora_sketch::model::CurveId;

type Triple = (f64, f64, f64);

fn volume(s: &Solid) -> f64 {
    planora_measure::mass_properties(s, 1e-9, &|| false)
        .unwrap()
        .volume
}

fn at(feature: FeatureId, index: usize) -> BodyRef {
    BodyRef { feature, index }
}

fn cuboid(size: Triple, origin: Triple) -> FeatureKind {
    FeatureKind::Box {
        size: DVec3::from(size),
        origin: DVec3::from(origin),
    }
}

fn block(d: &mut Document, name: &str, size: Triple, origin: Triple) -> BodyRef {
    at(d.add_feature(name, cuboid(size, origin)).unwrap(), 0)
}

fn quader(d: &mut Document) -> BodyRef {
    block(d, "Quader", (40.0, 30.0, 20.0), (0.0, 0.0, 0.0))
}

fn offset_plane(base: StandardPlane, distance: f64) -> FeatureKind {
    FeatureKind::Plane(PlaneFeature::new(PlaneDef::Offset {
        base: PlaneBase::Standard(base),
        distance,
        to: None,
    }))
}

fn level(d: &mut Document, z: f64) -> FeatureId {
    d.add_feature("Ebene", offset_plane(StandardPlane::XY, z))
        .unwrap()
}

/// Ebene, deren Normale um 30° aus z gekippt ist.
fn tilted(d: &mut Document) -> FeatureId {
    let def = PlaneDef::Angle {
        axis: AxisRef::Standard(StdAxis::Y),
        angle: 30.0,
    };
    let id = d
        .add_feature("Schräge", FeatureKind::Plane(PlaneFeature::new(def)))
        .unwrap();
    assert_eq!(d.feature(id).unwrap().status, FeatureStatus::Ok);
    id
}

fn tool(plane: FeatureId) -> SplitTool {
    SplitTool::Plane(PlaneBase::Plane(plane))
}

fn sketch_at(
    d: &mut Document,
    frame: Frame,
    plane: SketchPlane,
    draw: impl FnOnce(&mut Sketch) -> CurveId,
) -> (FeatureId, CurveId) {
    let mut sketch = Sketch::new(frame, "Skizze", Tolerance::default());
    let curve = draw(&mut sketch);
    let kind = FeatureKind::Sketch(SketchFeature {
        sketch,
        plane,
        copies: vec![],
        formulas: Default::default(),
        text_formulas: Default::default(),
    });
    (d.add_feature("Skizze", kind).unwrap(), curve)
}

fn sketch(d: &mut Document, draw: impl FnOnce(&mut Sketch) -> CurveId) -> (FeatureId, CurveId) {
    let plane = StandardPlane::XY;
    sketch_at(d, plane.frame(), SketchPlane::Standard(plane), draw)
}

/// Offener Linienzug; zurück kommt die erste Linie.
fn polyline(points: &[(f64, f64)]) -> impl FnOnce(&mut Sketch) -> CurveId {
    move |s| {
        let ids: Vec<_> = points
            .iter()
            .map(|p| s.add_point(p.0, p.1).unwrap())
            .collect();
        let lines: Vec<_> = ids
            .windows(2)
            .map(|w| s.add_line(w[0], w[1]).unwrap())
            .collect();
        lines[0]
    }
}

fn circle(x: f64, y: f64, r: f64) -> impl FnOnce(&mut Sketch) -> CurveId {
    move |s| {
        let c = s.add_point(x, y).unwrap();
        s.add_circle(c, r).unwrap()
    }
}

fn curve((sketch, curve): (FeatureId, CurveId), chain: bool) -> SplitTool {
    SplitTool::Curve {
        sketch,
        curve,
        chain,
    }
}

fn split(bodies: &[BodyRef], tools: Vec<SplitTool>, extend: bool) -> FeatureKind {
    FeatureKind::SplitBody(SplitBodySpec {
        bodies: bodies.to_vec(),
        tools,
        extend,
    })
}

fn add(d: &mut Document, kind: FeatureKind) -> FeatureId {
    d.add_feature("Schritt", kind).unwrap()
}

fn volumes(d: &Document, id: FeatureId) -> Vec<f64> {
    assert_eq!(d.feature(id).unwrap().status, FeatureStatus::Ok);
    (0..)
        .map_while(|index| d.body(at(id, index)))
        .map(volume)
        .collect()
}

fn assert_close(name: &str, got: &[f64], want: &[f64]) {
    let near = |(g, w): (&f64, &f64)| (g - w).abs() <= 1e-6 * w;
    let same = got.len() == want.len() && got.iter().zip(want).all(near);
    assert!(same, "{name}: {got:?}, erwartet {want:?}");
}

fn error(d: &Document, id: FeatureId) -> String {
    match &d.feature(id).unwrap().status {
        FeatureStatus::Error(e) => e.to_string(),
        s => panic!("kein Fehler: {s:?}"),
    }
}

/// Bezüge auf die Flächen von `body`, deren Mitte `keep` erfüllt.
fn pick(d: &Document, body: BodyRef, keep: impl Fn(&Solid, Id<Face>) -> bool) -> FacePick {
    let s = d.body(body).unwrap();
    let faces = s
        .faces
        .iter()
        .filter(|(f, _)| keep(s, *f))
        .map(|(f, _)| FaceRef::from_face(s, f, &Tolerance::default()).unwrap())
        .collect();
    FacePick { body, faces }
}

fn named(name: &'static str) -> impl Fn(&Solid, Id<Face>) -> bool {
    move |s, f| planora_kernel::blend::topo::face_name(s, f).starts_with(name)
}

fn split_faces(faces: FacePick, tools: Vec<SplitTool>, kind: FaceSplitKind) -> FeatureKind {
    FeatureKind::SplitFace(SplitFaceSpec {
        faces: vec![faces],
        tools,
        kind,
    })
}

const SURFACE: FaceSplitKind = FaceSplitKind::Surface { extend: true };

fn face_count(d: &Document, r: BodyRef) -> usize {
    d.kernel().counts(d.body(r).unwrap()).0
}

#[test]
fn bodies_like_fusion() {
    let mut d = Document::new();
    let q = quader(&mut d);
    let e = level(&mut d, 8.0);
    let id = add(&mut d, split(&[q], vec![tool(e)], true));
    assert_close("P1", &volumes(&d, id), &[9600.0, 14400.0]);

    let mut d = Document::new();
    let q = quader(&mut d);
    let r = block(&mut d, "Zweiter", (10.0, 10.0, 20.0), (60.0, 0.0, 0.0));
    let e = level(&mut d, 8.0);
    let id = add(&mut d, split(&[q, r], vec![tool(e)], true));
    assert_close("P6", &volumes(&d, id), &[9600.0, 800.0, 14400.0, 1200.0]);

    let mut d = Document::new();
    let q = quader(&mut d);
    let r = block(&mut d, "Zweiter", (10.0, 10.0, 20.0), (60.0, 0.0, 0.0));
    let e = add(&mut d, offset_plane(StandardPlane::YZ, 20.0));
    let id = add(&mut d, split(&[q, r], vec![tool(e)], true));
    assert_close("P7", &volumes(&d, id), &[12000.0, 2000.0, 12000.0]);

    let mut d = Document::new();
    let q = quader(&mut d);
    let post = block(&mut d, "Pfosten", (10.0, 10.0, 30.0), (-5.0, -5.0, -5.0));
    let id = add(&mut d, split(&[q], vec![SplitTool::Body(post)], true));
    assert_close("P11", &volumes(&d, id), &[500.0, 23500.0]);
    assert!(d.visible_bodies().iter().any(|b| b.body == post));

    let mut d = Document::new();
    let q = quader(&mut d);
    let l = sketch(&mut d, polyline(&[(10.0, 5.0), (10.0, 15.0), (30.0, 15.0)]));
    let id = add(&mut d, split(&[q], vec![curve(l, false)], true));
    assert_close("P27", &volumes(&d, id), &[9000.0, 15000.0]);
}

/// Mehrere Werkzeuge nacheinander: zwei parallele Ebenen geben drei Körper.
#[test]
fn several_tools() {
    let mut d = Document::new();
    let q = quader(&mut d);
    let (a, b) = (level(&mut d, 8.0), level(&mut d, 15.0));
    let id = add(&mut d, split(&[q], vec![tool(a), tool(b)], true));
    assert_close("zwei Ebenen", &volumes(&d, id), &[9600.0, 8400.0, 6000.0]);
    // Trifft eines der Werkzeuge nichts, ist das ein Fehler.
    d.update(b, |k| *k = offset_plane(StandardPlane::XY, 50.0))
        .unwrap();
    error(&d, id);
}

/// Exakter Schnitt mit einem Spline (P17), nicht über einen Linienzug.
#[test]
fn spline_is_exact() {
    let mut d = Document::new();
    let q = quader(&mut d);
    let c = sketch(&mut d, |s| {
        let p: Vec<_> = [(10.0, -5.0), (15.0, 15.0), (30.0, 35.0)]
            .iter()
            .map(|p| s.add_point(p.0, p.1).unwrap())
            .collect();
        s.add_spline(&p).unwrap()
    });
    let id = add(&mut d, split(&[q], vec![curve(c, true)], true));
    let v = volumes(&d, id);
    assert_eq!(v.len(), 2);
    assert!((v[0] + v[1] - 24000.0).abs() < 1e-3, "{v:?}");
    let s = d.body(at(id, 0)).unwrap();
    assert_eq!(d.kernel().counts(s).0, 6, "eine einzige Schnittfläche");
}

#[test]
fn faces_like_fusion() {
    let mut d = Document::new();
    let q = quader(&mut d);
    let e = level(&mut d, 8.0);
    let sides = pick(&d, q, |s, f| {
        let name = planora_kernel::blend::topo::face_name(s, f);
        name != "Deckel" && name != "Boden"
    });
    assert_eq!(sides.faces.len(), 4);
    let id = add(&mut d, split_faces(sides, vec![tool(e)], SURFACE));
    assert_close("Q1", &volumes(&d, id), &[24000.0]);
    assert_eq!(face_count(&d, at(id, 0)), 10, "Q1");

    // Q19: Kreis 30 mm über dem Boden, schräg auf den Deckel.
    let mut d = Document::new();
    let q = quader(&mut d);
    let high = level(&mut d, 30.0);
    let slope = tilted(&mut d);
    let frame = Frame {
        origin: DVec3::new(0.0, 0.0, 30.0),
        ..Frame::WORLD
    };
    let c = sketch_at(
        &mut d,
        frame,
        SketchPlane::OnPlane(high),
        circle(10.0, 15.0, 5.0),
    );
    let view = DirectionRef::Plane(PlaneBase::Plane(slope));
    let dir = d.plane_frame(slope).unwrap().z;
    assert!(
        (dir.z.abs() - 30f64.to_radians().cos()).abs() < 1e-9,
        "{dir}"
    );
    let top = pick(&d, q, named("Deckel"));
    let kind = split_faces(top, vec![curve(c, true)], FaceSplitKind::Vector(view));
    let id = add(&mut d, kind);
    assert_close("Q19", &volumes(&d, id), &[24000.0]);
    assert_eq!(face_count(&d, at(id, 0)), 7, "Q19");
    // Zur anderen Seite gekippt läuft das Bild des Kreises über die Kante hinaus.
    d.update(slope, |k| {
        if let FeatureKind::Plane(p) = k
            && let PlaneDef::Angle { angle, .. } = &mut p.def
        {
            *angle = -*angle;
        }
    })
    .unwrap();
    assert_close("Q19 am Rand", &volumes(&d, id), &[24000.0]);
    assert_eq!(face_count(&d, at(id, 0)), 7, "Q19 am Rand");

    // Q17 und Q11: Kreis vor dem Mantel.
    let mut d = Document::new();
    let drum = FeatureKind::Cylinder {
        radius: 10.0,
        height: 20.0,
        origin: DVec3::ZERO,
    };
    let drum = at(add(&mut d, drum), 0);
    let front = StandardPlane::XZ.frame();
    let away = add(&mut d, offset_plane(StandardPlane::XZ, 40.0));
    let frame = Frame {
        origin: front.origin + front.z * 40.0,
        ..front
    };
    let mid = frame.to_local(DVec3::new(0.0, 0.0, 10.0));
    let c = sketch_at(
        &mut d,
        frame,
        SketchPlane::OnPlane(away),
        circle(mid.x, mid.y, 4.0),
    );
    let wall = |d: &Document| {
        pick(d, drum, |s, f| {
            matches!(s.faces[f].surface, planora_kernel::Surface::Cylinder { .. })
        })
    };
    let kind = split_faces(wall(&d), vec![curve(c, true)], FaceSplitKind::Closest);
    let near = add(&mut d, kind.clone());
    assert_eq!(face_count(&d, at(near, 0)), 4, "Q17");
    d.update(near, |k| {
        if let FeatureKind::SplitFace(s) = k {
            s.kind = SURFACE;
        }
    })
    .unwrap();
    assert_eq!(face_count(&d, at(near, 0)), 5, "Q11");
}

/// „Nächstgelegener Punkt“, wenn die Kurve über den Rand der Fläche hinausläuft.
#[test]
fn closest_point_across_the_edge() {
    let mut d = Document::new();
    let q = quader(&mut d);
    let high = level(&mut d, 30.0);
    let frame = Frame {
        origin: DVec3::new(0.0, 0.0, 30.0),
        ..Frame::WORLD
    };
    let line = |s: &mut Sketch| polyline(&[(20.0, -5.0), (20.0, 35.0)])(s);
    for (name, c) in [
        (
            "Linie",
            sketch_at(&mut d, frame, SketchPlane::OnPlane(high), line),
        ),
        (
            "Kreis",
            sketch_at(
                &mut d,
                frame,
                SketchPlane::OnPlane(high),
                circle(3.0, 15.0, 5.0),
            ),
        ),
    ] {
        let top = pick(&d, q, named("Deckel"));
        let id = add(
            &mut d,
            split_faces(top, vec![curve(c, true)], FaceSplitKind::Closest),
        );
        assert_close(name, &volumes(&d, id), &[24000.0]);
        assert_eq!(face_count(&d, at(id, 0)), 7, "{name}");
        d.delete(id).unwrap();
    }
}

#[test]
fn split_type_needs_curves() {
    let mut d = Document::new();
    let q = quader(&mut d);
    let e = level(&mut d, 8.0);
    let top = pick(&d, q, named("Deckel"));
    let kind = split_faces(top, vec![tool(e)], FaceSplitKind::Closest);
    let bad = match d.add_feature("Teilen", kind) {
        Err(_) => true,
        Ok(id) => matches!(d.feature(id).unwrap().status, FeatureStatus::Error(_)),
    };
    assert!(bad);
}

#[test]
fn silhouette_like_fusion() {
    let mut d = Document::new();
    let q = quader(&mut d);
    let slope = tilted(&mut d);
    let spec = |kind| {
        FeatureKind::SilhouetteSplit(SilhouetteSpec {
            body: q,
            view: DirectionRef::Plane(PlaneBase::Plane(slope)),
            kind,
        })
    };
    let id = add(&mut d, spec(SilhouetteKind::Solid));
    assert_close("S10", &volumes(&d, id), &[12000.0, 12000.0]);
    assert_eq!(face_count(&d, at(id, 0)), 5);
    d.update(id, |k| *k = spec(SilhouetteKind::Faces)).unwrap();
    assert_close("S10 Flächen", &volumes(&d, id), &[24000.0]);
    assert_eq!(face_count(&d, at(id, 0)), 8);
    d.update(id, |k| *k = spec(SilhouetteKind::Shell)).unwrap();
    error(&d, id);
}

/// Der untere Teil heißt weiter wie der alte Körper und behält seine Kennung.
#[test]
fn kept_place() {
    let mut d = Document::new();
    let q = quader(&mut d);
    let e = level(&mut d, 8.0);
    let id = add(&mut d, split(&[q], vec![tool(e)], true));
    assert_eq!(d.body_key(at(id, 0)), d.body_key(q));
    assert_ne!(d.body_key(at(id, 1)), d.body_key(q));
    assert_eq!(d.body_display_name(at(id, 0)), d.body_display_name(q));
    assert_ne!(d.body_display_name(at(id, 1)), d.body_display_name(q));
}

/// T-A21 (bewusst so, siehe offene-punkte.md): Die Kennung der abgetrennten Stücke folgt der
/// Größenfolge, nicht der Lage. Tauschen zwei Stücke ihre Größen, tauschen sie auch die Kennung, und
/// nach dem Laden ist es genauso wie in der laufenden Sitzung.
#[test]
fn keys_follow_the_size_order_also_after_loading() {
    let mut d = Document::new();
    let q = quader(&mut d);
    let slot = |x: f64| cuboid((20.0, 50.0, 30.0), (x, -10.0, 5.0));
    let tool_body = add(&mut d, slot(12.0));
    let u = add(
        &mut d,
        FeatureKind::Combine(CombineSpec {
            target: q,
            tools: vec![at(tool_body, 0)],
            op: BoolOp::Difference,
            keep_tools: false,
        }),
    );
    let e = level(&mut d, 10.0);
    let id = add(&mut d, split(&[at(u, 0)], vec![tool(e)], true));
    // Je Platz Volumen, Kennung und ob das Stück links liegt.
    let state = |d: &Document| {
        let keys: Vec<_> = (0..3).map(|i| d.body_key(at(id, i))).collect();
        let left: Vec<bool> = (1..3)
            .map(|i| {
                let bounds = extent_of(d.body(at(id, i)), &[]).unwrap();
                bounds.max.x < 20.0
            })
            .collect();
        (volumes(d, id), keys, left)
    };
    let (v, keys, left) = state(&d);
    assert_close("links größer", &v, &[9000.0, 3600.0, 2400.0]);
    assert_eq!(left, [true, false]);
    d.update(tool_body, |k| *k = slot(8.0)).unwrap();
    let now = state(&d);
    assert_close("rechts größer", &now.0, &[9000.0, 3600.0, 2400.0]);
    assert_eq!(now.1, keys, "die Kennung gehört zum Platz");
    assert_eq!(now.2, [false, true], "die Stücke haben getauscht");
    let mut loaded = Document::from_snapshot(d.snapshot(), 0.05).unwrap();
    assert_eq!(state(&loaded), now);
    loaded.update(tool_body, |k| *k = slot(12.0)).unwrap();
    assert_eq!(state(&loaded).1, keys);
    assert_eq!(state(&loaded).2, [true, false]);
}

/// U-Form (Quader mit Nut von oben): Die Zahl der Stücke folgt der Ebene.
#[test]
fn count_changes() {
    let mut d = Document::new();
    let q = quader(&mut d);
    let slot = block(&mut d, "Nut", (20.0, 50.0, 30.0), (10.0, -10.0, 5.0));
    let u = add(
        &mut d,
        FeatureKind::Combine(CombineSpec {
            target: q,
            tools: vec![slot],
            op: BoolOp::Difference,
            keep_tools: false,
        }),
    );
    assert_close("U", &volumes(&d, u), &[15000.0]);
    let e = level(&mut d, 10.0);
    let id = add(&mut d, split(&[at(u, 0)], vec![tool(e)], true));
    let three = [9000.0, 3000.0, 3000.0];
    assert_close("z = 10", &volumes(&d, id), &three);
    let set = |d: &mut Document, z| {
        d.update(e, |k| *k = offset_plane(StandardPlane::XY, z))
            .unwrap();
    };
    set(&mut d, 3.0);
    assert_close("z = 3", &volumes(&d, id), &[3600.0, 11400.0]);
    set(&mut d, 25.0);
    error(&d, id);
    set(&mut d, 10.0);
    assert_close("wieder z = 10", &volumes(&d, id), &three);
}

#[test]
fn lost_sketch() {
    let mut d = Document::new();
    let q = quader(&mut d);
    let l = sketch(&mut d, polyline(&[(20.0, -5.0), (20.0, 35.0)]));
    let id = add(&mut d, split(&[q], vec![curve(l, true)], true));
    assert_eq!(volumes(&d, id).len(), 2);
    d.update(l.0, |k| {
        if let FeatureKind::Sketch(s) = k {
            s.sketch.remove_curve(l.1).unwrap();
        }
    })
    .unwrap();
    error(&d, id);
}

/// Eine geteilte Fläche bleibt beim Verbinden geteilt.
#[test]
fn split_face_then_join() {
    let mut d = Document::new();
    let q = quader(&mut d);
    let e = add(&mut d, offset_plane(StandardPlane::YZ, 20.0));
    let top = pick(&d, q, named("Deckel"));
    let cut = add(&mut d, split_faces(top, vec![tool(e)], SURFACE));
    assert_eq!(face_count(&d, at(cut, 0)), 7);
    let knob = block(&mut d, "Knauf", (5.0, 5.0, 5.0), (40.0, 10.0, 5.0));
    let id = add(
        &mut d,
        FeatureKind::Combine(CombineSpec {
            target: at(cut, 0),
            tools: vec![knob],
            op: BoolOp::Union,
            keep_tools: false,
        }),
    );
    assert_close("verbunden", &volumes(&d, id), &[24125.0]);
    assert_eq!(face_count(&d, at(id, 0)), 12);
}

/// Eine Änderung an einem Stück lässt das andere in Ruhe.
#[test]
fn offset_after_split() {
    let mut d = Document::new();
    let q = quader(&mut d);
    let e = level(&mut d, 8.0);
    let id = add(&mut d, split(&[q], vec![tool(e)], true));
    let upper = pick(&d, at(id, 1), named("Deckel"));
    let kind = FeatureKind::OffsetFaces(OffsetFacesSpec {
        picks: vec![upper],
        distance: 5.0,
    });
    let up = add(&mut d, kind);
    assert_close("oben", &volumes(&d, up), &[1200.0 * 17.0]);
    let all: Vec<f64> = d.visible_bodies().iter().map(|b| volume(b.solid)).collect();
    assert_eq!(all.len(), 2);
    assert!((all.iter().sum::<f64>() - 1200.0 * 25.0).abs() < 1e-3);
    // Wandert die Ebene, findet der spätere Schritt sein Stück wieder.
    d.update(e, |k| *k = offset_plane(StandardPlane::XY, 6.0))
        .unwrap();
    assert_close("nachgeführt", &volumes(&d, up), &[1200.0 * 19.0]);
}

/// Ohne „erweitern“ muss jedes Werkzeug durch den ganzen Körper gehen, gleich in welcher
/// Reihenfolge.
#[test]
fn order_of_tools_does_not_matter() {
    let mut d = Document::new();
    let q = quader(&mut d);
    let a = sketch(&mut d, polyline(&[(20.0, -5.0), (20.0, 35.0)]));
    let b = sketch(&mut d, polyline(&[(-5.0, 15.0), (30.0, 15.0)]));
    let (a, b) = (curve(a, true), curve(b, true));
    for tools in [vec![a.clone(), b.clone()], vec![b, a]] {
        let mut d = d.clone();
        let id = add(&mut d, split(&[q], tools.clone(), true));
        assert_eq!(volumes(&d, id).len(), 4);
        d.update(id, |k| *k = split(&[q], tools, false)).unwrap();
        error(&d, id);
    }
}

/// T-A19: Das Werkzeug geht durch den ersten Körper ganz, durch den zweiten nur halb. Ohne
/// „erweitern“ bleibt der zweite ganz (Fusion leert ihn dort, ein Fehler), der Schritt sagt es aber.
#[test]
fn a_tool_too_short_for_one_body_is_named() {
    for (extend, reach, want, warned) in [
        (false, 40.0, &[4000.0, 4000.0, 8000.0][..], true),
        (true, 40.0, &[4000.0; 4][..], false),
        (false, 55.0, &[4000.0; 4][..], false),
        // Es kommt gar nicht bis zum zweiten; auch dort hilft „erweitern“.
        (false, 25.0, &[4000.0, 4000.0, 8000.0][..], true),
    ] {
        let mut d = Document::new();
        let a = block(&mut d, "A", (20.0, 20.0, 20.0), (0.0, 0.0, 0.0));
        let b = block(&mut d, "B", (20.0, 20.0, 20.0), (30.0, 0.0, 0.0));
        let line = sketch(&mut d, polyline(&[(-5.0, 10.0), (reach, 10.0)]));
        let id = add(&mut d, split(&[a, b], vec![curve(line, false)], extend));
        let mut got = volumes(&d, id);
        got.sort_by(f64::total_cmp);
        assert_close("Würfel", &got, want);
        let warning = d.feature(id).unwrap().warning().map(String::from);
        let hint = warned.then(|| tr!("feature-split-body-whole", n = 1));
        assert_eq!(warning, hint, "erweitern {extend}, bis {reach}");
    }
}

/// Ein rundes Werkzeug schneidet den ersten Körper und berührt den zweiten nur.
#[test]
fn a_tool_that_only_grazes_the_second_body() {
    let mut d = Document::new();
    let q = quader(&mut d);
    let next = block(&mut d, "Nachbar", (10.0, 30.0, 20.0), (45.0, 0.0, 0.0));
    let c = sketch(&mut d, circle(40.0, 15.0, 5.0));
    let id = add(&mut d, split(&[q, next], vec![curve(c, true)], true));
    let half = 12.5 * std::f64::consts::PI * 20.0;
    let mut got = volumes(&d, id);
    got.sort_by(f64::total_cmp);
    assert_close("Streifen", &got, &[half, 6000.0, 24000.0 - half]);
}

/// Zerfällt die Blickseite, behält ihr größtes Stück den Platz.
#[test]
fn silhouette_keeps_the_largest_piece_of_the_view_side() {
    // Rohr und Zapfen: einmal ist das Rohr größer, einmal der Zapfen.
    for (inner, outer) in [(8.0, 14.0), (17.0, 18.0)] {
        silhouette_with_groove(inner, outer);
    }
}

fn silhouette_with_groove(inner: f64, outer: f64) {
    let mut d = Document::new();
    let round = |d: &mut Document, name: &str, radius, z| {
        let kind = FeatureKind::Cylinder {
            radius,
            height: 30.0,
            origin: DVec3::new(0.0, 0.0, z),
        };
        at(d.add_feature(name, kind).unwrap(), 0)
    };
    let (body, wide, core) = (
        round(&mut d, "Trommel", 20.0, 0.0),
        round(&mut d, "Ring", outer, 5.0),
        round(&mut d, "Kern", inner, 5.0),
    );
    let cut = |target, tool| {
        FeatureKind::Combine(CombineSpec {
            target,
            tools: vec![tool],
            op: BoolOp::Difference,
            keep_tools: false,
        })
    };
    let ring = add(&mut d, cut(wide, core));
    let body = add(&mut d, cut(body, at(ring, 0)));
    let kind = FeatureKind::SilhouetteSplit(SilhouetteSpec {
        body: at(body, 0),
        view: DirectionRef::Plane(PlaneBase::Standard(StandardPlane::XY)),
        kind: SilhouetteKind::Solid,
    });
    let id = add(&mut d, kind);
    let v = volumes(&d, id);
    assert_eq!(v.len(), 3, "{v:?}");
    assert_eq!(d.body_key(at(id, 0)), d.body_key(at(body, 0)));
    let largest = (400.0 - outer * outer).max(inner * inner);
    let want = std::f64::consts::PI * largest * 15.0;
    assert_close("größtes Stück der Blickseite", &v[..1], &[want]);
}

/// Aus drei Stücken werden zwei, keins und wieder drei: Ein späterer Schritt findet sein Stück
/// wieder und ändert nie ein anderes.
#[test]
fn a_later_step_survives_changing_counts() {
    let mut d = Document::new();
    let q = quader(&mut d);
    let slot = block(&mut d, "Nut", (20.0, 50.0, 30.0), (10.0, -10.0, 5.0));
    let u = add(
        &mut d,
        FeatureKind::Combine(CombineSpec {
            target: q,
            tools: vec![slot],
            op: BoolOp::Difference,
            keep_tools: false,
        }),
    );
    let e = level(&mut d, 10.0);
    let id = add(&mut d, split(&[at(u, 0)], vec![tool(e)], true));
    let top = pick(&d, at(id, 1), |s, f| {
        planora_kernel::face_probe_point(s, f, &Tolerance::default())
            .is_some_and(|p| (p.z - 20.0).abs() < 1e-6)
    });
    let kind = FeatureKind::OffsetFaces(OffsetFacesSpec {
        picks: vec![top],
        distance: 5.0,
    });
    let up = add(&mut d, kind);
    let all = |d: &Document| {
        let mut v: Vec<f64> = d.visible_bodies().iter().map(|b| volume(b.solid)).collect();
        v.sort_by(f64::total_cmp);
        v
    };
    let three = [3000.0, 4500.0, 9000.0];
    assert_close("z = 10", &all(&d), &three);
    let set = |d: &mut Document, z| {
        d.update(e, |k| *k = offset_plane(StandardPlane::XY, z))
            .unwrap();
    };
    set(&mut d, 3.0);
    let two = all(&d);
    assert!(two.iter().any(|v| (v - 3600.0).abs() < 1e-3), "{two:?}");
    set(&mut d, 25.0);
    error(&d, id);
    set(&mut d, 10.0);
    assert_close("wieder z = 10", &all(&d), &three);
    assert_eq!(d.feature(up).unwrap().status, FeatureStatus::Ok);
}

/// Die Skizze des Werkzeugs unterdrückt oder gelöscht: kein geteilter Körper aus alten Werten.
#[test]
fn suppressed_or_deleted_sketch() {
    let mut d = Document::new();
    let q = quader(&mut d);
    let l = sketch(&mut d, polyline(&[(20.0, -5.0), (20.0, 35.0)]));
    let id = add(&mut d, split(&[q], vec![curve(l, true)], true));
    let whole = |d: &Document| {
        let v: Vec<f64> = d.visible_bodies().iter().map(|b| volume(b.solid)).collect();
        v.len() == 1 && (v[0] - 24000.0).abs() < 1e-3
    };
    d.set_suppressed(l.0, true).unwrap();
    assert!(whole(&d));
    d.set_suppressed(l.0, false).unwrap();
    assert_close("wieder an", &volumes(&d, id), &[12000.0, 12000.0]);
    // Löschen geht nur zusammen mit dem Schritt, der die Skizze braucht.
    assert!(d.delete(l.0).is_err());
    assert_close("unverändert", &volumes(&d, id), &[12000.0, 12000.0]);
    d.delete(id).unwrap();
    d.delete(l.0).unwrap();
    assert!(whole(&d));
}

/// Verrunden daneben und eine verbindende Extrusion lassen die geteilte Fläche geteilt.
#[test]
fn split_face_then_fillet_and_extrude() {
    let (round, join) = fillet_and_extrude(false);
    assert_eq!(fillet_and_extrude(true), (round + 1, join + 1));
}

/// Zahl der Flächen nach dem Verrunden und nach der Extrusion, mit oder ohne geteilten Deckel.
fn fillet_and_extrude(divided: bool) -> (usize, usize) {
    let mut d = Document::new();
    let q = quader(&mut d);
    let mut body = q;
    if divided {
        let e = add(&mut d, offset_plane(StandardPlane::YZ, 20.0));
        let top = pick(&d, q, named("Deckel"));
        body = at(add(&mut d, split_faces(top, vec![tool(e)], SURFACE)), 0);
        assert_eq!(face_count(&d, body), 7);
    }
    let edge = {
        let s = d.body(body).unwrap();
        let corner = |p: DVec3| p.x.abs() < 1e-9 && p.y.abs() < 1e-9;
        let (id, _) = s
            .edges
            .iter()
            .find(|(_, e)| corner(s.vertices[e.start].point) && corner(s.vertices[e.end].point))
            .unwrap();
        EdgeRef::from_edge(s, id, &Tolerance::default()).unwrap()
    };
    let round = add(
        &mut d,
        FeatureKind::Verrunden {
            body,
            edges: vec![edge],
            art: BlendArt::Rundung { radius: 2.0 },
            tangentenkette: true,
        },
    );
    let (sk, _) = sketch(
        &mut d,
        polyline(&[
            (35.0, 10.0),
            (45.0, 10.0),
            (45.0, 20.0),
            (35.0, 20.0),
            (35.0, 10.0),
        ]),
    );
    let join = add(
        &mut d,
        FeatureKind::Extrude {
            sketch: sk,
            profiles: ProfileSel::Index(0),
            height: 5.0,
            taper: 0.0,
            options: Some(Box::new(ExtrudeOptions {
                op: BodyOp::Join,
                participants: Participants::Fixed(vec![at(round, 0)]),
                merge_faces: true,
                ..ExtrudeOptions::default()
            })),
        },
    );
    (face_count(&d, at(round, 0)), face_count(&d, at(join, 0)))
}

/// Zwei geteilte Körper gehen danach getrennte Wege (TP 9): Jeder behält sein Ende und seine Kette,
/// zu der auch das Werkzeug gehört, nicht aber der andere Körper.
#[test]
fn each_split_body_has_its_own_end_and_chain() {
    let two = |d: &mut Document| {
        let q = quader(d);
        (q, block(d, "Zweiter", (10.0, 10.0, 20.0), (60.0, 0.0, 0.0)))
    };
    let upright = |s: &Solid, f| s.faces.get(f).unwrap().surface.frame().z.z.abs() < 0.5;
    let chain = |d: &Document, r| {
        let mut c = d.body_chain(r);
        c.sort();
        c
    };

    let mut d = Document::new();
    let (q, r) = two(&mut d);
    let e = level(&mut d, 8.0);
    let id = add(&mut d, split(&[q, r], vec![tool(e)], true));
    let motion = Motion::Translate {
        space: Space::Component,
        delta: DVec3::new(0.0, 50.0, 0.0),
    };
    let bodies = vec![at(id, 1)];
    let m = add(&mut d, FeatureKind::MoveBodies(BodyMove { bodies, motion }));
    assert_close("bewegt", &volumes(&d, m), &[800.0]);
    let ends = d.body_ends();
    assert_eq!((ends.end(q), ends.end(r)), (at(id, 0), at(m, 0)));
    assert_eq!(chain(&d, at(id, 0)), [q.feature, e, id]);
    assert_eq!(chain(&d, at(m, 0)), [r.feature, e, id, m]);

    let mut d = Document::new();
    let (q, r) = two(&mut d);
    let e = level(&mut d, 8.0);
    let mut spec = split_faces(pick(&d, q, upright), vec![tool(e)], SURFACE);
    if let FeatureKind::SplitFace(s) = &mut spec {
        s.faces.push(pick(&d, r, upright));
    }
    let id = add(&mut d, spec);
    assert_eq!(volumes(&d, id).len(), 2);
    let ends = d.body_ends();
    assert_eq!((ends.end(q), ends.end(r)), (at(id, 0), at(id, 1)));
    assert_eq!(chain(&d, at(id, 1)), [r.feature, e, id]);
}

/// Von einem Verschieben mit zwei Körpern zählt nur der, der als Werkzeug dient.
#[test]
fn chain_takes_only_the_tool_body() {
    let mut d = Document::new();
    let q = quader(&mut d);
    let post = block(&mut d, "Pfosten", (10.0, 10.0, 30.0), (-5.0, -5.0, -25.0));
    let other = block(&mut d, "Anderer", (10.0, 10.0, 10.0), (90.0, 0.0, 0.0));
    let motion = Motion::Translate {
        space: Space::Component,
        delta: DVec3::new(0.0, 0.0, 20.0),
    };
    let bodies = vec![other, post];
    let m = add(&mut d, FeatureKind::MoveBodies(BodyMove { bodies, motion }));
    let id = add(&mut d, split(&[q], vec![SplitTool::Body(at(m, 1))], true));
    assert_close("P11", &volumes(&d, id), &[500.0, 23500.0]);
    let mut c = d.body_chain(at(id, 0));
    c.sort();
    assert_eq!(c, [q.feature, post.feature, m, id]);
}

/// Liegt das Werkzeug an einem anderen Körper, wird er nur gelesen: Ein Schritt, der ihn
/// verbraucht, rückt nicht vor die Teilung.
#[test]
fn the_body_of_a_tool_face_is_read() {
    let mut d = Document::new();
    let q = quader(&mut d);
    let r = block(&mut d, "Zweiter", (10.0, 10.0, 8.0), (60.0, 0.0, 0.0));
    let face = pick(&d, r, named("Deckel")).faces.remove(0);
    let id = add(&mut d, split(&[q], vec![SplitTool::Face(face)], true));
    assert_close("Deckel", &volumes(&d, id), &[9600.0, 14400.0]);
    let motion = Motion::Translate {
        space: Space::Component,
        delta: DVec3::new(0.0, 0.0, 7.0),
    };
    let bodies = vec![r];
    let m = add(&mut d, FeatureKind::MoveBodies(BodyMove { bodies, motion }));
    let got = d.check_move(&[m], DropTarget::Before(id), DropGroup::Outside);
    let Err(MoveRefusal::BodyConsumed { reader, consumer }) = got else {
        panic!("{got:?}")
    };
    assert_eq!((reader, consumer), (id, m));
}
