//! Schritt „Maßstab“ für Körper (TP 9 E3, Messung S1 bis S8), auch zusammen mit den anderen
//! Schritten: Vereinigen, Verschieben, Kopieren, Ausrichten, Entfernen, Rundung und Schale.

use std::sync::Arc;

use planora_exchange::{ExchangeMesh, MeshTransform};
use planora_feature::planes::{PlaneBase, PlaneDef, PlaneFeature, PointRef};
use planora_feature::*;
use planora_i18n::tr;
use planora_kernel::blend::topo::face_name;
use planora_kernel::boolean::BoolOp;
use planora_kernel::{Curve, KernelError, Solid, Surface, base_role, validate};
use planora_material::{builtin, builtin_appearance};
use planora_math::{DVec3, Frame, PI, Tolerance};
use planora_sketch::{PointId, Sketch};

const EPS: f64 = 1e-9;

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
}

#[track_caller]
fn error(d: &Document, id: FeatureId) -> String {
    match &d.feature(id).unwrap().status {
        FeatureStatus::Error(e) => e.clone(),
        s => panic!("Fehler erwartet, war {s:?}"),
    }
}

/// Meldung der Schale an einem ovalen Zylinder.
fn oval_refused() -> String {
    let surface = tr!("kernel-surface-elliptic-cylinder");
    let detail = tr!("kernel-elliptic-unsupported", surface = surface);
    tr!("feature-err-kernel", detail = detail)
}

/// Fügt den Schritt hinzu; er muss sich berechnen lassen.
#[track_caller]
fn add(d: &mut Document, name: &str, kind: FeatureKind) -> FeatureId {
    let id = d.add_feature(name, kind).unwrap();
    ok(d, id);
    id
}

fn add_box(d: &mut Document, name: &str, origin: DVec3, size: DVec3) -> BodyRef {
    body(add(d, name, FeatureKind::Box { size, origin }), 0)
}

/// „Platte“ 40×30×20 am Ursprung und „Klotz“, um 100 in X daneben.
fn two_boxes() -> (Document, BodyRef, BodyRef) {
    let mut d = Document::new();
    let size = v(40.0, 30.0, 20.0);
    let a = add_box(&mut d, "Platte", DVec3::ZERO, size);
    let b = add_box(&mut d, "Klotz", v(100.0, 0.0, 0.0), size);
    (d, a, b)
}

/// „Rolle“: Radius 5, Höhe 10, Achse Z durch den Ursprung.
fn roll(d: &mut Document) -> BodyRef {
    let kind = FeatureKind::Cylinder {
        radius: 5.0,
        height: 10.0,
        origin: DVec3::ZERO,
    };
    body(add(d, "Rolle", kind), 0)
}

fn scaled(bodies: &[BodyRef], point: PointRef, factors: ScaleFactors) -> FeatureKind {
    FeatureKind::ScaleBodies(BodyScale {
        bodies: bodies.to_vec(),
        point,
        factors,
    })
}

fn axes(x: f64, y: f64, z: f64) -> ScaleFactors {
    ScaleFactors::Axes(v(x, y, z))
}

/// Skaliert um den Ursprung, ohne das Ergebnis zu prüfen.
fn add_scale(d: &mut Document, bodies: &[BodyRef], factors: ScaleFactors) -> FeatureId {
    d.add_feature("Maßstab 1", scaled(bodies, PointRef::Origin, factors))
        .unwrap()
}

fn translate(bodies: &[BodyRef], delta: DVec3) -> FeatureKind {
    moved(
        bodies,
        Motion::Translate {
            space: Space::Component,
            delta,
        },
    )
}

fn moved(bodies: &[BodyRef], motion: Motion) -> FeatureKind {
    let bodies = bodies.to_vec();
    FeatureKind::MoveBodies(BodyMove { bodies, motion })
}

/// Ecke `p` des Körpers `r`.
fn corner(d: &Document, r: BodyRef, p: DVec3) -> PointRef {
    let s = d.body(r).unwrap();
    let hit = |v| s.vertices[v].point.distance(p) < EPS;
    let (id, e) = s
        .edges
        .iter()
        .find(|(_, e)| hit(e.start) || hit(e.end))
        .unwrap();
    PointRef::EdgeEnd {
        edge: EdgeRef::from_edge(s, id, &Tolerance::default()).unwrap(),
        end: hit(e.end),
    }
}

/// Fläche des Körpers `r`, deren Herkunft `role` heißt.
fn face(d: &Document, r: BodyRef, role: &str) -> FaceRef {
    let s = d.body(r).unwrap();
    let (id, _) = s
        .faces
        .iter()
        .find(|(id, _)| base_role(&face_name(s, *id)) == role)
        .expect(role);
    FaceRef::from_face(s, id, &Tolerance::default()).unwrap()
}

/// Die Fläche von `r`, auf die `is` zutrifft.
fn surface(d: &Document, r: BodyRef, is: impl Fn(&Surface) -> bool) -> FaceRef {
    let s = d.body(r).unwrap();
    let (id, _) = s.faces.iter().find(|(_, f)| is(&f.surface)).unwrap();
    FaceRef::from_face(s, id, &Tolerance::default()).unwrap()
}

fn lo(d: &Document, r: BodyRef) -> DVec3 {
    let s = d.body(r).unwrap();
    s.vertices
        .iter()
        .fold(DVec3::INFINITY, |m, (_, p)| m.min(p.point))
}

fn hi(d: &Document, r: BodyRef) -> DVec3 {
    let s = d.body(r).unwrap();
    s.vertices
        .iter()
        .fold(DVec3::NEG_INFINITY, |m, (_, p)| m.max(p.point))
}

#[track_caller]
fn at(got: DVec3, want: DVec3) {
    assert!(got.distance(want) < EPS, "{got}, erwartet {want}");
}

fn volume(s: &Solid) -> f64 {
    validate(s).unwrap();
    planora_measure::mass_properties(s, 1e-9, &|| false)
        .unwrap()
        .volume
}

#[track_caller]
fn has_volume(d: &Document, r: BodyRef, want: f64) {
    let got = volume(d.body(r).unwrap());
    assert!((got - want).abs() < 1e-6 * want, "{got}, erwartet {want}");
}

fn visible(d: &Document) -> Vec<BodyRef> {
    d.visible_bodies().iter().map(|b| b.body).collect()
}

/// „Skizze 1“ auf `plane` mit einem Punkt bei (10, 0).
fn add_sketch(d: &mut Document, plane: SketchPlane) -> (FeatureId, PointId) {
    let mut sketch = Sketch::new(Frame::WORLD, "Skizze", Tolerance::default());
    let p = sketch.add_point(10.0, 0.0).unwrap();
    let kind = FeatureKind::Sketch(SketchFeature {
        sketch,
        plane,
        copies: vec![],
        formulas: Default::default(),
        text_formulas: Default::default(),
    });
    (add(d, "Skizze 1", kind), p)
}

/// Rundung 2 an der ersten geraden Kante von `r`.
fn fillet(d: &mut Document, r: BodyRef) -> FeatureId {
    let s = d.body(r).unwrap();
    let (id, _) = s
        .edges
        .iter()
        .find(|(_, e)| matches!(e.curve, Curve::Line { .. }))
        .unwrap();
    let edge = EdgeRef::from_edge(s, id, &Tolerance::default()).unwrap();
    let kind = FeatureKind::Verrunden {
        body: r,
        edges: vec![edge],
        art: BlendArt::Rundung { radius: 2.0 },
        tangentenkette: false,
    };
    add(d, "Rundung 1", kind)
}

/// Schale innen 2, geschlossen, ohne das Ergebnis zu prüfen.
fn shell(d: &mut Document, r: BodyRef) -> FeatureId {
    let spec = ShellSpec {
        targets: vec![ShellTarget {
            body: r,
            faces: vec![],
        }],
        tangent_chain: true,
        kind: ShellKind::Sharp,
        direction: ShellDirection::Inside,
        inside: 2.0,
        outside: 0.0,
    };
    d.add_feature("Schale 1", FeatureKind::Shell(spec)).unwrap()
}

#[test]
fn several_bodies_scale_about_one_point() {
    let (mut d, a, b) = two_boxes();
    let point = corner(&d, a, v(40.0, 30.0, 20.0));
    let factors = ScaleFactors::Uniform(2.0);
    let s = add(&mut d, "Maßstab 1", scaled(&[a, b], point, factors));
    assert_eq!(visible(&d), vec![body(s, 0), body(s, 1)]);
    // Die gewählte Ecke bleibt liegen, der zweite Körper rückt von ihr weg.
    at(lo(&d, body(s, 0)), v(-40.0, -30.0, -20.0));
    at(hi(&d, body(s, 0)), v(40.0, 30.0, 20.0));
    at(lo(&d, body(s, 1)), v(160.0, -30.0, -20.0));
    at(hi(&d, body(s, 1)), v(240.0, 30.0, 20.0));
    has_volume(&d, body(s, 1), 8.0 * 24000.0);
    assert_eq!(
        d.feature(s).unwrap().kind.label(),
        tr!("feature-label-scale")
    );
}

#[test]
fn each_axis_has_its_own_factor() {
    let (mut d, a, _) = two_boxes();
    let s = add_scale(&mut d, &[a], axes(2.0, 1.0, 0.5));
    ok(&d, s);
    at(hi(&d, body(s, 0)), v(80.0, 30.0, 10.0));
}

/// Ecken und Flächen (Marke und Form) des Körpers, Zahlen auf 9 Stellen; −0 zählt als 0.
fn shape(d: &Document, r: BodyRef) -> (Vec<DVec3>, Vec<String>) {
    let s = d.body(r).unwrap();
    let corners = s.vertices.iter().map(|(_, p)| p.point).collect();
    let faces = s.faces.iter().map(|(id, f)| {
        let rims = 1 + f.inner.len();
        let edges = f.outer.half_edges.len();
        let kind = std::mem::discriminant(&f.surface);
        format!("{} {kind:?} {rims} {edges}", face_name(s, id))
    });
    (corners, faces.collect())
}

/// Faktor 1 ist erlaubt (S3) und ändert nichts: Quader und das Ergebnis einer Bohrung.
#[test]
fn factor_one_keeps_every_corner_and_face() {
    let (mut d, a, _) = two_boxes();
    let kind = FeatureKind::Cylinder {
        radius: 4.0,
        height: 40.0,
        origin: v(12.3, 11.7, -5.0),
    };
    let tool = body(add(&mut d, "Bohrer", kind), 0);
    let op = BoolOp::Difference;
    let cut = FeatureKind::Boolean {
        target: a,
        tool,
        op,
    };
    let bored = body(add(&mut d, "Abziehen 1", cut), 0);
    for factors in [ScaleFactors::Uniform(1.0), axes(1.0, 1.0, 1.0)] {
        let before = shape(&d, bored);
        let size = volume(d.body(bored).unwrap());
        let s = add_scale(&mut d, &[bored], factors);
        ok(&d, s);
        let after = shape(&d, body(s, 0));
        assert_eq!(after.1, before.1);
        assert_eq!(after.0.len(), before.0.len());
        for (got, want) in after.0.iter().zip(&before.0) {
            at(*got, *want);
        }
        has_volume(&d, body(s, 0), size);
        d.delete(s).unwrap();
    }
}

/// Die Grenzen der Messung (S3): 0,0001 und 100000 werden angenommen.
#[test]
fn the_measured_limits_are_accepted() {
    let mut d = Document::new();
    let big = add_box(&mut d, "Halle", DVec3::ZERO, DVec3::splat(1000.0));
    let s = add_scale(&mut d, &[big], ScaleFactors::Uniform(0.0001));
    ok(&d, s);
    at(hi(&d, body(s, 0)), DVec3::splat(0.1));
    let small = add_box(&mut d, "Korn", DVec3::ZERO, DVec3::splat(0.5));
    let s = add_scale(&mut d, &[small], ScaleFactors::Uniform(100_000.0));
    ok(&d, s);
    at(hi(&d, body(s, 0)), DVec3::splat(50_000.0));
}

/// Passen Kanten und Flächen nach dem Strecken nicht mehr zusammen, nennt der Schritt den Körper
/// und den Grund; der Körper davor bleibt.
#[test]
fn a_misfit_names_the_body_and_the_reason() {
    let mut d = Document::new();
    let ball = FeatureKind::Sphere {
        radius: 9.7,
        origin: v(15.3456, -3.891, 8.3),
    };
    let target = body(add(&mut d, "Kugel", ball), 0);
    let pin = FeatureKind::Cylinder {
        radius: 5.3,
        height: 33.3,
        origin: v(12.3456, -7.891, 3.3),
    };
    let tool = body(add(&mut d, "Stift", pin), 0);
    let op = BoolOp::Union;
    let union = FeatureKind::Boolean { target, tool, op };
    let u = body(add(&mut d, "Vereinigen 1", union), 0);
    let point = {
        let s = d.body(u).unwrap();
        let tol = Tolerance::default();
        let mut refs = s
            .edges
            .iter()
            .map(|(id, _)| EdgeRef::from_edge(s, id, &tol));
        let edge = refs.find_map(Result::ok).unwrap();
        PointRef::EdgeEnd { edge, end: false }
    };
    let kind = scaled(&[u], point, axes(0.001, 1.0, 1000.0));
    let s = d.add_feature("Maßstab 1", kind).unwrap();
    let reason = KernelError::ScaleMisfit(String::new()).to_string();
    let name = d.body_display_name(u).unwrap();
    let want = tr!("scale-error-body", name = name, reason = reason);
    assert!(error(&d, s).contains(&want), "{}", error(&d, s));
    assert_eq!(visible(&d), vec![u]);
}

#[test]
fn the_point_follows_its_body() {
    let (mut d, a, b) = two_boxes();
    let point = corner(&d, b, v(100.0, 0.0, 0.0));
    let factors = ScaleFactors::Uniform(2.0);
    let s = add(&mut d, "Maßstab 1", scaled(&[a], point, factors));
    at(lo(&d, body(s, 0)), v(-100.0, 0.0, 0.0));
    d.update(b.feature, |k| {
        if let FeatureKind::Box { origin, .. } = k {
            *origin = v(200.0, 0.0, 0.0);
        }
    })
    .unwrap();
    at(lo(&d, body(s, 0)), v(-200.0, 0.0, 0.0));

    // Ein davor eingefügtes Verschieben nimmt Körper und Punkt mit.
    let at_scale = d.features().iter().position(|f| f.id == s).unwrap();
    d.set_marker(at_scale).unwrap();
    let m = add(
        &mut d,
        "Verschieben 1",
        translate(&[b, a], v(0.0, 7.0, 0.0)),
    );
    d.set_marker(d.features().len()).unwrap();
    ok(&d, s);
    at(lo(&d, body(s, 0)), v(-200.0, 7.0, 0.0));
    assert_eq!(visible(&d), vec![body(m, 0), body(s, 0)]);
}

#[test]
fn sketch_and_construction_points_hold_the_centre() {
    let mut d = Document::new();
    let xy = SketchPlane::Standard(StandardPlane::XY);
    let (sk, p) = add_sketch(&mut d, xy);
    let a = add_box(&mut d, "Platte", DVec3::ZERO, v(40.0, 30.0, 20.0));
    let point = PointRef::SketchPoint {
        sketch: sk,
        point: p,
    };
    let factors = ScaleFactors::Uniform(2.0);
    let s = add(&mut d, "Maßstab 1", scaled(&[a], point, factors));
    at(lo(&d, body(s, 0)), v(-10.0, 0.0, 0.0));
    assert_eq!(
        d.feature(s).unwrap().kind.dependencies(),
        vec![sk, a.feature]
    );
    // Fehlt der Punkt, nennt der Fehler die Skizze.
    d.update(sk, |k| {
        if let FeatureKind::Sketch(s) = k {
            s.sketch.remove_point(p).unwrap();
        }
    })
    .unwrap();
    let want = tr!("move-error-point-missing", name = "Skizze 1");
    assert_eq!(error(&d, s), FeatureError::InvalidInput(want).to_string());
}

#[test]
fn formulas_drive_the_factors() {
    use FieldKey::{Massstab, MassstabX, MassstabY, MassstabZ};
    let (mut d, a, b) = two_boxes();
    d.add_parameter("f", "2", ParamUnit::Number, "").unwrap();
    let texts = |list: &[(FieldKey, &str)]| -> Formulas {
        list.iter().map(|(k, t)| (*k, t.to_string())).collect()
    };
    let kind = scaled(&[a], PointRef::Origin, ScaleFactors::Uniform(1.0));
    assert_eq!(field_keys(&kind), [Massstab]);
    assert_eq!(field_label(&kind, Massstab), "Skalierungsfaktor");
    assert_eq!(field_unit(&kind, Massstab), ParamUnit::Number);
    let one = d
        .add_feature_with_formulas("Maßstab 1", kind, texts(&[(Massstab, "f + 1")]))
        .unwrap();
    ok(&d, one);
    at(hi(&d, body(one, 0)), v(120.0, 90.0, 60.0));

    let kind = scaled(&[b], PointRef::Origin, axes(1.0, 1.0, 1.0));
    let keys = [MassstabX, MassstabY, MassstabZ];
    assert_eq!(field_keys(&kind), keys);
    let labels = keys.map(|k| field_label(&kind, k));
    assert_eq!(labels, ["X-Maßstab", "Y-Maßstab", "Z-Maßstab"]);
    assert_eq!(keys.map(|k| field_unit(&kind, k)), [ParamUnit::Number; 3]);
    let three = texts(&[(MassstabX, "f"), (MassstabY, "f/4"), (MassstabZ, "3*f")]);
    let two = d
        .add_feature_with_formulas("Maßstab 2", kind, three)
        .unwrap();
    ok(&d, two);
    at(lo(&d, body(two, 0)), v(200.0, 0.0, 0.0));
    at(hi(&d, body(two, 0)), v(280.0, 15.0, 120.0));

    // Eine Null aus einer Formel ist ein Wertfehler, der das Feld nennt.
    let f = d.parameters()[0].id;
    let zero = ParamEdit {
        name: "f".into(),
        formula: "0".into(),
        unit: ParamUnit::Number,
        comment: String::new(),
    };
    d.set_parameter(f, zero).unwrap();
    ok(&d, one);
    at(hi(&d, body(one, 0)), v(40.0, 30.0, 20.0));
    let want = tr!(
        "feature-value-scale-positive",
        field = "X-Maßstab",
        value = "0"
    );
    assert!(error(&d, two).contains(&want), "{}", error(&d, two));
}

#[test]
fn zero_and_negative_factors_are_errors() {
    let (mut d, a, _) = two_boxes();
    let want = FeatureError::InvalidInput(KernelError::InvalidScale.to_string()).to_string();
    for factors in [
        ScaleFactors::Uniform(0.0),
        ScaleFactors::Uniform(-1.0),
        ScaleFactors::Uniform(f64::NAN),
        ScaleFactors::Uniform(f64::INFINITY),
        axes(1.0, 0.0, 1.0),
        axes(1.0, 1.0, -2.0),
    ] {
        let s = add_scale(&mut d, &[a], factors);
        assert_eq!(error(&d, s), want, "{factors:?}");
        d.delete(s).unwrap();
    }
    // Der Körper davor bleibt sichtbar wie nach jedem fehlerhaften Schritt.
    assert!(visible(&d).contains(&a));
}

/// Zu klein und zu groß: Der Fehler nennt den Körper und den Grund.
#[test]
fn a_body_out_of_bounds_is_named() {
    let (mut d, a, b) = two_boxes();
    let tiny = add_box(&mut d, "Krümel", v(0.0, 50.0, 0.0), DVec3::splat(0.001));
    let s = add_scale(&mut d, &[a, tiny], ScaleFactors::Uniform(1e-4));
    let text = error(&d, s);
    assert!(
        text.contains("Krümel") && !text.contains("Platte"),
        "{text}"
    );
    d.delete(s).unwrap();

    let far = MAX_COORD_MM / 40.0;
    let s = add_scale(&mut d, &[a, b], ScaleFactors::Uniform(far));
    let text = error(&d, s);
    let reason = FeatureError::OutOfRange(tr!("feature-what-body")).to_string();
    assert!(text.contains("Klotz") && text.contains(&reason), "{text}");
    // Spätere Schritte warten wie nach jedem Fehler und rechnen wieder, sobald er behoben ist.
    let m = d
        .add_feature("Verschieben 1", translate(&[body(s, 1)], DVec3::X))
        .unwrap();
    let status = &d.feature(m).unwrap().status;
    assert!(matches!(status, FeatureStatus::Skipped(_)), "{status:?}");
    d.update(s, |k| {
        if let FeatureKind::ScaleBodies(scale) = k {
            scale.factors = ScaleFactors::Uniform(2.0);
        }
    })
    .unwrap();
    ok(&d, m);
    at(lo(&d, body(m, 0)), v(201.0, 0.0, 0.0));
}

#[test]
fn a_wrong_selection_is_an_error() {
    let (mut d, a, b) = two_boxes();
    let two = ScaleFactors::Uniform(2.0);
    let invalid = |text| FeatureError::InvalidInput(text).to_string();
    let none = add_scale(&mut d, &[], two);
    assert_eq!(error(&d, none), invalid(tr!("move-error-no-body")));
    let twice = add_scale(&mut d, &[a, a], two);
    let want = tr!("move-error-body-twice", name = "Platte");
    assert_eq!(error(&d, twice), invalid(want));
    let name = d.removal_name(b);
    add(&mut d, &name, FeatureKind::RemoveBody { body: b });
    let gone = add_scale(&mut d, &[b], two);
    let want = tr!(
        "move-error-body-removed",
        name = "Klotz",
        step = name.as_str()
    );
    assert_eq!(error(&d, gone), invalid(want));
    let used = add_scale(&mut d, &[a], two);
    ok(&d, used);
    let missing = add_scale(&mut d, &[a], two);
    let want = tr!("move-error-body-missing", name = "Platte");
    assert_eq!(error(&d, missing), invalid(want));
}

#[test]
fn a_mesh_body_is_rejected_with_a_reason() {
    let (mut d, a, _) = two_boxes();
    let mesh = Arc::new(ExchangeMesh {
        positions: vec![
            [0.0, 0.0, 0.0],
            [10.0, 0.0, 0.0],
            [0.0, 10.0, 0.0],
            [0.0, 0.0, 10.0],
        ],
        indices: vec![0, 2, 1, 0, 1, 3, 0, 3, 2, 1, 2, 3],
    });
    let n = d
        .add_mesh_body("Netz", mesh, MeshTransform::default())
        .unwrap();
    let s = add_scale(&mut d, &[a, body(n, 0)], ScaleFactors::Uniform(2.0));
    assert_eq!(error(&d, s), FeatureError::MeshBodyLocked.to_string());
}

#[test]
fn names_and_keys_stay() {
    let (mut d, a, b) = two_boxes();
    let keys = [d.body_key(a), d.body_key(b)];
    let steel = builtin("steel").unwrap().clone();
    let red = builtin_appearance("paint-red").unwrap().clone();
    let blue = builtin_appearance("paint-blue").unwrap().clone();
    let lid = face(&d, b, "Deckel");
    d.assign_material(&[keys[1]], &steel);
    d.assign_appearance(&[keys[1]], &red);
    d.assign_face_appearance(&[(keys[1], lid)], &blue);
    let mut hidden = d.visibility().clone();
    hidden.locked.bodies.insert(keys[0]);
    d.set_visibility(hidden.clone());
    let tags = |d: &Document, r| -> Vec<_> {
        let s = d.body(r).unwrap();
        s.faces.iter().map(|(_, f)| f.tag.clone()).collect()
    };
    let before = tags(&d, b);

    // Reihenfolge der Auswahl, nicht der Zeitleiste.
    let s = add_scale(&mut d, &[b, a], axes(2.0, 1.0, 1.0));
    ok(&d, s);
    let (nb, na) = (body(s, 0), body(s, 1));
    assert_eq!(d.body_display_name(na).as_deref(), Some("Platte"));
    assert_eq!(d.body_display_name(nb).as_deref(), Some("Klotz"));
    assert_eq!([d.body_key(na), d.body_key(nb)], keys);
    assert_eq!((d.naming_origin(na), d.naming_origin(nb)), (a, b));
    assert_eq!(d.body_creator(nb), b.feature);
    assert_eq!(tags(&d, nb), before);
    let kind = &d.feature(s).unwrap().kind;
    assert_eq!(
        [0, 1, 2].map(|i| kind.carried_body(i)),
        [Some(b), Some(a), None]
    );
    assert_eq!(kind.consumed_bodies(), [b, a]);
    // Zusatzdaten hängen an der Kennung und bleiben.
    let key = d.body_key(nb);
    assert_eq!(d.body_material(key).unwrap().id, steel.id);
    assert_eq!(d.body_appearance(key).unwrap().id, red.id);
    let looks = d.body_face_appearances(key, d.body(nb).unwrap());
    assert_eq!(looks.len(), 1);
    assert_eq!(looks[0].1.id, blue.id);
    assert_eq!(*d.visibility(), hidden);
}

/// Jeder Körper des Schritts hat sein eigenes Ende und seine eigene Kette (Suchen, Baum).
#[test]
fn each_scaled_body_has_its_own_end_and_chain() {
    let (mut d, a, b) = two_boxes();
    let s = add_scale(&mut d, &[a, b], ScaleFactors::Uniform(2.0));
    let f = fillet(&mut d, body(s, 1));
    assert_eq!(d.ends_of_step(a.feature), [body(s, 0)]);
    assert_eq!(d.ends_of_step(b.feature), [body(f, 0)]);
    assert_eq!(d.ends_of_step(s), [body(s, 0), body(f, 0)]);
    assert_eq!(d.body_chain(body(s, 0)), [a.feature, s]);
    assert_eq!(d.body_chain(body(f, 0)), [b.feature, s, f]);
    assert_ne!(d.chain_key(body(s, 0)), d.chain_key(body(s, 1)));
}

/// Der Punkt liegt an einem fremden Körper: Dessen Verbraucher darf nicht vor den Schritt.
#[test]
fn a_body_with_the_point_blocks_reordering() {
    let (mut d, a, b) = two_boxes();
    let point = corner(&d, b, v(100.0, 0.0, 0.0));
    let factors = ScaleFactors::Uniform(2.0);
    let s = add(&mut d, "Maßstab 1", scaled(&[a], point, factors));
    add(&mut d, "Entfernen", FeatureKind::RemoveBody { body: b });
    let check = d.move_check();
    let end = check.check(&d, &[s], DropTarget::End, DropGroup::Outside);
    assert!(end.is_err());
    assert!(d.body_chain(body(s, 0)).contains(&b.feature));
}

/// Vor eine Rundung, eine Schale und eine Skizze auf der Deckfläche eingefügt.
#[test]
fn later_steps_follow_the_scaled_body() {
    let (mut d, a, b) = two_boxes();
    let lid = face(&d, a, "Deckel");
    let f = fillet(&mut d, b);
    let h = shell(&mut d, a);
    ok(&d, h);
    let (sk, _) = add_sketch(&mut d, SketchPlane::OnFace(lid));
    d.set_marker(2).unwrap();
    let s = add_scale(&mut d, &[a, b], axes(2.0, 1.0, 1.5));
    ok(&d, s);
    d.set_marker(d.features().len()).unwrap();
    for id in [f, h, sk] {
        ok(&d, id);
    }
    assert_eq!(visible(&d), vec![body(h, 0), body(f, 0)]);
    has_volume(&d, body(h, 0), 72000.0 - 76.0 * 26.0 * 26.0);
    at(hi(&d, body(f, 0)), v(280.0, 30.0, 30.0));
    let plane = d.sketch_of(sk).unwrap().frame().origin;
    assert!((plane.z - 30.0).abs() < EPS, "{plane}");
}

/// Wird ein Zylinder oval und eine Kugel zur Freiform, bleibt der Bezug, soweit die Form ihn
/// noch hergibt; sonst steht ein benannter Fehler.
#[test]
fn references_to_round_faces_survive_or_name_the_reason() {
    let turn = |d: &mut Document, r: BodyRef, f: FaceRef| {
        let motion = Motion::Rotate {
            axis: LineRef::Revolved(f),
            angle_deg: 90.0,
        };
        add(d, "Verschieben 1", moved(&[r], motion))
    };
    let mut d = Document::new();
    let r = roll(&mut d);
    let mantle = surface(&d, r, |s| matches!(s, Surface::Cylinder { .. }));
    let m = turn(&mut d, r, mantle);
    d.set_marker(1).unwrap();
    let s = add_scale(&mut d, &[r], axes(2.0, 1.0, 1.0));
    d.set_marker(3).unwrap();
    ok(&d, s);
    ok(&d, m);
    // Oval und um 90° gedreht: die lange Halbachse 10 zeigt nach Y.
    let turned = d.body(body(m, 0)).unwrap();
    let oval = turned
        .faces
        .iter()
        .find_map(|(_, f)| match &f.surface {
            Surface::EllipticCylinder { frame, major, .. } => Some((frame.x, *major)),
            _ => None,
        })
        .expect("ovaler Mantel");
    assert!(oval.0.y.abs() > 1.0 - EPS && (oval.1 - 10.0).abs() < EPS);

    // Die Kugel ist danach eine Freiform; die Tangentialebene braucht eine Kugel.
    let mut d = Document::new();
    let kind = FeatureKind::Sphere {
        radius: 5.0,
        origin: DVec3::ZERO,
    };
    let ball = body(add(&mut d, "Kugel", kind), 0);
    let def = PlaneDef::Tangent {
        face: surface(&d, ball, |s| matches!(s, Surface::Sphere { .. })),
        base: PlaneBase::Standard(StandardPlane::XZ),
        angle: 0.0,
    };
    let plane = add(
        &mut d,
        "Ebene 1",
        FeatureKind::Plane(PlaneFeature::new(def)),
    );
    d.set_marker(1).unwrap();
    let s = add_scale(&mut d, &[ball], ScaleFactors::Uniform(2.0));
    d.set_marker(3).unwrap();
    ok(&d, plane);
    d.update(s, |k| {
        if let FeatureKind::ScaleBodies(scale) = k {
            scale.factors = axes(2.0, 1.0, 1.0);
        }
    })
    .unwrap();
    has_volume(&d, body(s, 0), 2.0 * 4.0 / 3.0 * PI * 125.0);
    let text = error(&d, plane);
    assert!(text.contains(&tr!("feature-plane-tangent-kind")), "{text}");
}

/// Ein Kreis wird zur Ellipse: Sein Mittelpunkt bleibt als Fangpunkt nutzbar, seine Rundung
/// läuft um das Oval.
#[test]
fn a_circle_reference_follows_onto_the_ellipse() {
    let mut d = Document::new();
    let r = roll(&mut d);
    let rim = {
        let s = d.body(r).unwrap();
        let top = |e: &Curve| matches!(e, Curve::Circle { frame, .. } if frame.origin.z > 5.0);
        let (id, _) = s.edges.iter().find(|(_, e)| top(&e.curve)).unwrap();
        EdgeRef::from_edge(s, id, &Tolerance::default()).unwrap()
    };
    let b = add_box(&mut d, "Klotz", DVec3::ZERO, DVec3::ONE);
    let motion = Motion::PointToPoint {
        from: SnapRef::Point(PointRef::Origin),
        to: SnapRef::Curve {
            curve: axes::AxisEdgeRef::Body(rim.clone()),
            at: ucs::CurveAt::Center,
        },
    };
    let m = add(&mut d, "Verschieben 1", moved(&[b], motion));
    let round = FeatureKind::Verrunden {
        body: r,
        edges: vec![rim],
        art: BlendArt::Rundung { radius: 1.0 },
        tangentenkette: false,
    };
    let f = add(&mut d, "Rundung 1", round);
    d.set_marker(2).unwrap();
    let s = add_scale(&mut d, &[r], axes(2.0, 1.0, 3.0));
    ok(&d, s);
    d.set_marker(5).unwrap();
    ok(&d, m);
    at(lo(&d, body(m, 0)), v(0.0, 0.0, 30.0));
    // Oval 20 × 10, 30 hoch: Die Rundung läuft als Freiform um die Kante (Restpunkte vor dev.10,
    // Aufgabe 5.1; bis dahin abgelehnt).
    ok(&d, f);
    let n = 720;
    let around: f64 = (0..n)
        .map(|i| {
            let (s, c) = (2.0 * PI * i as f64 / n as f64).sin_cos();
            (10.0 * s).hypot(5.0 * c) * 2.0 * PI / n as f64
        })
        .sum();
    let centroid = (10.0 - 3.0 * PI) / (3.0 * (4.0 - PI));
    let cut = (1.0 - PI / 4.0) * (around - 2.0 * PI * centroid);
    has_volume(&d, body(f, 0), PI * 10.0 * 5.0 * 30.0 - cut);
}

/// Oval, dann Vereinigen, Abziehen, Verschieben, Kopieren, Ausrichten und Entfernen.
#[test]
fn an_oval_body_goes_through_the_other_steps() {
    let mut d = Document::new();
    let r = roll(&mut d);
    let s = add_scale(&mut d, &[r], axes(2.0, 1.0, 1.0));
    ok(&d, s);
    let oval = PI * 10.0 * 5.0 * 10.0;
    has_volume(&d, body(s, 0), oval);

    let pin = add_box(&mut d, "Stift", v(-2.0, -2.0, 5.0), v(4.0, 4.0, 15.0));
    let union = FeatureKind::Boolean {
        target: body(s, 0),
        tool: pin,
        op: BoolOp::Union,
    };
    let u = body(add(&mut d, "Vereinigen 1", union), 0);
    has_volume(&d, u, oval + 160.0);
    let slot = add_box(&mut d, "Nut", v(4.0, -1.0, -1.0), v(2.0, 2.0, 20.0));
    let cut = FeatureKind::Boolean {
        target: u,
        tool: slot,
        op: BoolOp::Difference,
    };
    let c = body(add(&mut d, "Abziehen 1", cut), 0);
    let left = oval + 160.0 - 40.0;
    has_volume(&d, c, left);

    let m = add(&mut d, "Verschieben 1", translate(&[c], v(50.0, 0.0, 0.0)));
    let copy = d.add_body_copy("Kopie", &[body(m, 0)]).unwrap();
    ok(&d, copy);
    let motion = Motion::Align {
        from: AlignRef::Face(surface(&d, body(copy, 0), |s| {
            matches!(s, Surface::EllipticCylinder { .. })
        })),
        to: AlignRef::Point(PointRef::Origin),
        flip: false,
        quarter_turns: 0,
    };
    let al = add(&mut d, "Ausrichten 1", moved(&[body(copy, 0)], motion));
    has_volume(&d, body(al, 0), left);
    let name = d.removal_name(body(m, 0));
    add(&mut d, &name, FeatureKind::RemoveBody { body: body(m, 0) });
    assert_eq!(visible(&d), vec![body(al, 0)]);
}

#[test]
fn a_scaled_box_can_be_shelled_an_oval_roll_not() {
    let (mut d, a, _) = two_boxes();
    let s = add_scale(&mut d, &[a], axes(2.0, 1.0, 1.0));
    let h = shell(&mut d, body(s, 0));
    ok(&d, h);
    has_volume(&d, body(h, 0), 48000.0 - 76.0 * 26.0 * 16.0);
    // Eine ausgehöhlte Platte lässt sich auch skalieren.
    let again = add_scale(&mut d, &[body(h, 0)], axes(1.0, 1.0, 2.0));
    ok(&d, again);
    has_volume(&d, body(again, 0), 2.0 * (48000.0 - 76.0 * 26.0 * 16.0));

    let mut d = Document::new();
    let r = roll(&mut d);
    let s = add_scale(&mut d, &[r], axes(2.0, 1.0, 1.0));
    let h = shell(&mut d, body(s, 0));
    assert_eq!(error(&d, h), oval_refused());
    assert_eq!(visible(&d), vec![body(s, 0)]);
}

#[test]
fn a_snapshot_brings_the_step_back() {
    let (mut d, a, b) = two_boxes();
    let before = d.snapshot();
    let edits = d.edit_count();
    let s = add_scale(&mut d, &[a, b], ScaleFactors::Uniform(2.0));
    assert_eq!(d.edit_count(), edits + 1, "ein Rückgängig-Schritt");
    let after = d.snapshot();
    d.restore(before).unwrap();
    assert_eq!(visible(&d), vec![a, b]);
    d.restore(after).unwrap();
    ok(&d, s);
    assert_eq!(visible(&d), vec![body(s, 0), body(s, 1)]);
    at(hi(&d, body(s, 1)), v(280.0, 60.0, 40.0));
}

// ---- Ändern (O22) -----------------------------------------------------------------------------

fn edit(d: &mut Document, id: FeatureId, bodies: &[BodyRef], factors: ScaleFactors) {
    let new = BodyScale {
        bodies: bodies.to_vec(),
        point: PointRef::Origin,
        factors,
    };
    d.edit_body_step(id, new.into(), Formulas::new(), &[])
        .unwrap();
}

/// Spätere Schritte bleiben beim Ändern an ihrem Körper: Einer geht, einer kommt dazu, die
/// Reihenfolge wechselt.
#[test]
fn later_steps_stay_with_their_body_when_the_list_changes() {
    let (mut d, a, b) = two_boxes();
    let c = add_box(&mut d, "Dritter", v(200.0, 0.0, 0.0), v(40.0, 30.0, 20.0));
    let s = add_scale(&mut d, &[a, b], ScaleFactors::Uniform(2.0));
    let input = |d: &Document, id| d.feature(id).unwrap().kind.consumed_bodies()[0];
    let on = [body(s, 0), body(s, 1), c].map(|r| fillet(&mut d, r));
    let names = on.map(|id| d.body_display_name(body(id, 0)).unwrap());
    let (name, place) = (d.feature(s).unwrap().name.clone(), d.index_of(s));

    edit(&mut d, s, &[c, b], axes(1.0, 1.0, 3.0));
    assert_eq!(on.map(|id| input(&d, id)), [a, body(s, 1), body(s, 0)]);
    assert_eq!(
        (d.feature(s).unwrap().name.clone(), d.index_of(s)),
        (name, place)
    );
    for id in on {
        ok(&d, id);
    }
    assert_eq!(
        on.map(|id| d.body_display_name(body(id, 0)).unwrap()),
        names
    );
    at(hi(&d, body(on[0], 0)), v(40.0, 30.0, 20.0));
    at(hi(&d, body(on[2], 0)), v(240.0, 30.0, 60.0));

    edit(&mut d, s, &[a, b], ScaleFactors::Uniform(2.0));
    assert_eq!(on.map(|id| input(&d, id)), [body(s, 0), body(s, 1), c]);
}

/// Ein Schritt behält seine Art, und eine abgelehnte Änderung lässt das Dokument, wie es war.
#[test]
fn a_rejected_edit_changes_nothing() {
    let (mut d, a, b) = two_boxes();
    let s = add_scale(&mut d, &[a], ScaleFactors::Uniform(2.0));
    let on_a = fillet(&mut d, body(s, 0));
    let before = d.snapshot();
    let motion = Motion::Translate {
        space: Space::Component,
        delta: DVec3::X,
    };
    let bodies = vec![b];
    let moved = BodyMove { bodies, motion };
    let result = d.edit_body_step(s, moved.into(), Formulas::new(), &[]);
    assert!(result.is_err());
    let own = BodyScale {
        bodies: vec![body(on_a, 0)],
        point: PointRef::Origin,
        factors: ScaleFactors::Uniform(2.0),
    };
    let result = d.edit_body_step(s, own.into(), Formulas::new(), &[]);
    assert!(result.is_err(), "der Körper entsteht erst danach");
    assert!(d.snapshot().same_content(&before));
}
