//! Bohrung „An Punkt“ und Grenze „Bis“ (TP 11, Task 6): Lage aus Bezügen und Bezugskanten,
//! Bohrachsen, Schulter am Ziel, Umkehr zum Ziel, Fehler. Der Quader ist 60×60×40 mit einer Ecke
//! im Ursprung.

use planora_feature::planes::{AxisRef, PlaneBase, PlaneDef, PlaneFeature, PointRef, StdAxis};
use planora_feature::points::{CenterRef, PointDef, PointFeature};
use planora_feature::*;
use planora_i18n::tr;
use planora_kernel::{BoolOp, Curve, Solid, Surface};
use planora_math::{DVec2, DVec3, Frame, Tolerance};
use planora_mesh::{TessellationOptions, mass_properties, tessellate};
use planora_sketch::Sketch;

const PI: f64 = std::f64::consts::PI;
/// Volumen der Spitze 118° bei Ø 10.
const SPITZE: f64 = 78.654;

fn erster(feature: FeatureId) -> BodyRef {
    BodyRef { feature, index: 0 }
}

fn koerper(d: &Document, f: FeatureId) -> &Solid {
    d.body(erster(f)).expect("Körper fehlt")
}

fn neu(d: &mut Document, name: &str, kind: FeatureKind) -> FeatureId {
    let id = d.add_feature(name, kind).unwrap();
    assert_eq!(d.feature(id).unwrap().status, FeatureStatus::Ok, "{name}");
    id
}

fn block(size: [f64; 3], origin: [f64; 3]) -> FeatureKind {
    FeatureKind::Box {
        size: DVec3::from_array(size),
        origin: DVec3::from_array(origin),
    }
}

fn quader() -> (Document, FeatureId) {
    let mut d = Document::new();
    let q = neu(&mut d, "Quader", block([60.0, 60.0, 40.0], [0.0; 3]));
    (d, q)
}

/// Ebene Fläche von `f` mit der Außennormalen `n`.
fn flaeche(d: &Document, f: FeatureId, n: DVec3) -> FaceRef {
    let s = koerper(d, f);
    let (id, _) = s
        .faces
        .iter()
        .find(|(id, _)| planora_sketch::plane_of_face(s, *id).is_some_and(|p| p.z.dot(n) > 0.999))
        .unwrap();
    FaceRef::from_face(s, id, &Tolerance::default()).unwrap()
}

/// Erste Fläche von `f`, deren Trägerfläche passt.
fn traeger(d: &Document, f: FeatureId, want: impl Fn(&Surface) -> bool) -> FaceRef {
    let s = koerper(d, f);
    let (id, _) = s.faces.iter().find(|(_, x)| want(&x.surface)).unwrap();
    FaceRef::from_face(s, id, &Tolerance::default()).unwrap()
}

/// Kante von `f` zwischen den Ecken `a` und `b`; `true`, wenn sie in `a` beginnt.
fn kante(d: &Document, f: FeatureId, a: [f64; 3], b: [f64; 3]) -> (EdgeRef, bool) {
    let s = koerper(d, f);
    let (a, b) = (DVec3::from_array(a), DVec3::from_array(b));
    for (id, e) in s.edges.iter() {
        let (p, q) = (s.vertices[e.start].point, s.vertices[e.end].point);
        let near = |x: DVec3, y: DVec3| x.distance(y) < 1e-6;
        if near(p, a) && near(q, b) || near(p, b) && near(q, a) {
            let r = EdgeRef::from_edge(s, id, &Tolerance::default()).unwrap();
            return (r, near(p, a));
        }
    }
    panic!("keine Kante {a} – {b}");
}

/// Ecke `a` von `f` als Punktbezug, über die Kante `a`–`b`.
fn ecke(d: &Document, f: FeatureId, a: [f64; 3], b: [f64; 3]) -> PointRef {
    let (edge, starts) = kante(d, f, a, b);
    PointRef::EdgeEnd { edge, end: !starts }
}

/// Kreiskante von `f` in der Höhe `z`.
fn kreiskante(d: &Document, f: FeatureId, z: f64) -> EdgeRef {
    let s = koerper(d, f);
    let (id, _) = s
        .edges
        .iter()
        .find(|(_, e)| {
            matches!(&e.curve, Curve::Circle { frame, .. } if (frame.origin.z - z).abs() < 1e-6)
        })
        .unwrap();
    EdgeRef::from_edge(s, id, &Tolerance::default()).unwrap()
}

/// Koordinaten von `p` in `f`.
fn in_ebene(f: &Frame, p: DVec3) -> DVec2 {
    DVec2::new((p - f.origin).dot(f.x), (p - f.origin).dot(f.y))
}

/// Freier Punkt der Oberseite von `f` an der Stelle (x, y) der Welt.
fn frei(d: &Document, f: FeatureId, x: f64, y: f64) -> HolePoint {
    let s = koerper(d, f);
    let frame = s
        .faces
        .iter()
        .find_map(|(id, _)| planora_sketch::plane_of_face(s, id).filter(|p| p.z.z > 0.999))
        .unwrap();
    HolePoint::Free(in_ebene(&frame, DVec3::new(x, y, 0.0)))
}

/// Bohrung Ø 10, Tiefe 25, Spitze 118° an `point` auf `plane`.
fn an_punkt(plane: PlaneBase, point: HolePoint, edges: Vec<HoleEdge>) -> HoleFeature {
    HoleFeature {
        placement: HolePlacement::AtPoint {
            plane,
            point,
            edges,
        },
        shape: HoleShape::Simple,
        tap: HoleTap::None,
        diameter: 10.0,
        tip_angle: Some(118.0),
        extent: HoleExtent::Distance(25.0),
        flip: false,
        participants: Participants::Auto,
    }
}

/// Bezugskante mit Abstand zur Innenseite.
fn innen(edge: EdgeRef, distance: f64) -> HoleEdge {
    HoleEdge {
        edge,
        distance,
        opposite: false,
    }
}

/// Setzt die Bezugskanten von `h`.
fn mit_kanten(mut h: HoleFeature, list: Vec<HoleEdge>) -> HoleFeature {
    let HolePlacement::AtPoint { edges, .. } = &mut h.placement else {
        unreachable!()
    };
    *edges = list;
    h
}

/// Die Bezugskante, wie das Fenster sie zum Punkt von `h` vorschlägt.
fn vorschlag(d: &Document, h: &HoleFeature, edge: EdgeRef) -> HoleEdge {
    let HolePlacement::AtPoint { plane, point, .. } = &h.placement else {
        unreachable!()
    };
    let visible: Vec<BodyRef> = d.visible_bodies().into_iter().map(|v| v.body).collect();
    hole_edge_at(d, plane, point, edge, &visible).unwrap()
}

#[track_caller]
fn assert_seite(e: &HoleEdge, distance: f64, opposite: bool) {
    assert!((e.distance - distance).abs() < 1e-9, "{}", e.distance);
    assert!(e.distance >= 0.0);
    assert_eq!(e.opposite, opposite);
}

/// Bohrung auf der Oberseite des Quaders `q` am Punkt (x, y).
fn oben(d: &Document, q: FeatureId, x: f64, y: f64) -> HoleFeature {
    let plane = PlaneBase::Face(flaeche(d, q, DVec3::Z));
    an_punkt(plane, frei(d, q, x, y), vec![])
}

fn bis(mut h: HoleFeature, target: HoleTarget, offset: f64) -> HoleFeature {
    h.extent = HoleExtent::To { target, offset };
    h
}

/// Die einzige Bohrachse von `h` vor dem Anlegen.
fn achse(d: &Document, h: &HoleFeature) -> Result<HoleAxis, FeatureError> {
    let visible: Vec<BodyRef> = d.visible_bodies().into_iter().map(|v| v.body).collect();
    let mut all = hole_axes(d, h, &visible)?;
    assert_eq!(all.len(), 1);
    assert_eq!(all[0].key, HoleKey::Single);
    Ok(all.remove(0))
}

#[track_caller]
fn assert_achse(d: &Document, h: &HoleFeature, origin: [f64; 3], dir: DVec3) {
    let a = achse(d, h).unwrap();
    let o = DVec3::from_array(origin);
    assert!(a.origin.distance(o) < 1e-9, "{} statt {o}", a.origin);
    assert!(a.dir.distance(dir) < 1e-9, "{} statt {dir}", a.dir);
}

fn fehler(d: &Document, h: &HoleFeature) -> String {
    achse(d, h).unwrap_err().to_string()
}

fn bohre(d: &mut Document, h: HoleFeature) -> FeatureId {
    neu(d, "Bohrung 1", FeatureKind::Hole(Box::new(h)))
}

#[track_caller]
fn assert_volumen(d: &Document, f: FeatureId, expected: f64) {
    let options = TessellationOptions {
        chord_tolerance: 1e-5,
    };
    let v = mass_properties(&tessellate(koerper(d, f), &options).unwrap()).volume;
    assert!((v - expected).abs() <= 0.05, "Volumen {v} statt {expected}");
}

/// Kleinste Höhe einer Ecke auf der Wand der senkrechten Bohrung Ø 10 um (x, y): die Schulter.
fn schulter(d: &Document, f: FeatureId, x: f64, y: f64) -> f64 {
    koerper(d, f)
        .vertices
        .iter()
        .map(|(_, v)| v.point)
        .filter(|p| (DVec2::new(p.x - x, p.y - y).length() - 5.0).abs() < 1e-6)
        .map(|p| p.z)
        .fold(f64::INFINITY, f64::min)
}

/// Bohrt bei (30, 30) von oben bis `target` und prüft Schulter und Restvolumen.
#[track_caller]
fn pruefe_bis(d: &mut Document, q: FeatureId, target: HoleTarget, offset: f64, z: f64) {
    let mut h = bis(oben(d, q, 30.0, 30.0), target, offset);
    h.participants = Participants::Fixed(vec![erster(q)]);
    let id = bohre(d, h);
    let s = schulter(d, id, 30.0, 30.0);
    assert!((s - z).abs() < 1e-6, "Schulter {s} statt {z}");
    assert_volumen(d, id, 144_000.0 - PI * 25.0 * (40.0 - z) - SPITZE);
    d.check_invariants().unwrap();
}

fn versatzebene(d: &mut Document, z: f64) -> FeatureId {
    let def = PlaneDef::Offset {
        base: PlaneBase::Standard(StandardPlane::XY),
        distance: z,
        to: None,
    };
    neu(d, "Ebene", FeatureKind::Plane(PlaneFeature::new(def)))
}

// --- An Punkt ------------------------------------------------------------------------------

#[test]
fn two_reference_edges_place_the_hole() {
    let (mut d, q) = quader();
    let (vorn, _) = kante(&d, q, [0.0, 0.0, 40.0], [60.0, 0.0, 40.0]);
    let (links, _) = kante(&d, q, [0.0, 0.0, 40.0], [0.0, 60.0, 40.0]);
    let h = mit_kanten(
        oben(&d, q, 30.0, 30.0),
        vec![innen(vorn, 12.0), innen(links, 17.0)],
    );
    assert_achse(&d, &h, [17.0, 12.0, 40.0], -DVec3::Z);
    assert_eq!(h.dependencies(), vec![q]);
    let id = bohre(&mut d, h);
    assert_volumen(&d, id, 144_000.0 - PI * 25.0 * 25.0 - SPITZE);
    assert!((schulter(&d, id, 17.0, 12.0) - 15.0).abs() < 1e-6);
}

#[test]
fn one_reference_edge_moves_the_point_across_the_edge_only() {
    let (d, q) = quader();
    let (vorn, _) = kante(&d, q, [0.0, 0.0, 40.0], [60.0, 0.0, 40.0]);
    let (hinten, _) = kante(&d, q, [0.0, 60.0, 40.0], [60.0, 60.0, 40.0]);
    let h = oben(&d, q, 10.0, 10.0);
    let vor = mit_kanten(h.clone(), vec![innen(vorn, 12.0)]);
    assert_achse(&d, &vor, [10.0, 12.0, 40.0], -DVec3::Z);
    // Von der hinteren Kante aus geht es ebenfalls nach innen.
    let zurueck = mit_kanten(h, vec![innen(hinten, 12.0)]);
    assert_achse(&d, &zurueck, [10.0, 48.0, 40.0], -DVec3::Z);
}

#[test]
fn the_side_of_a_reference_edge_survives_a_smaller_body() {
    // Punkt bei x = 55, 5 vor der rechten Kante; bei Breite 50 liegt er jenseits von ihr.
    let (mut d, q) = quader();
    let (rechts, _) = kante(&d, q, [60.0, 0.0, 40.0], [60.0, 60.0, 40.0]);
    let h = oben(&d, q, 55.0, 30.0);
    let e = vorschlag(&d, &h, rechts);
    assert_seite(&e, 5.0, false);
    let h = mit_kanten(h, vec![e]);
    assert_achse(&d, &h, [55.0, 30.0, 40.0], -DVec3::Z);
    let id = bohre(&mut d, h);
    d.update(q, |k| *k = block([50.0, 60.0, 40.0], [0.0; 3]))
        .unwrap();
    assert_eq!(d.feature(id).unwrap().status, FeatureStatus::Ok);
    assert!((schulter(&d, id, 45.0, 30.0) - 15.0).abs() < 1e-6);
}

#[test]
fn two_reference_edges_keep_their_quadrant() {
    let (mut d, q) = quader();
    let (vorn, _) = kante(&d, q, [0.0, 0.0, 40.0], [60.0, 0.0, 40.0]);
    let (links, _) = kante(&d, q, [0.0, 0.0, 40.0], [0.0, 60.0, 40.0]);
    let h = mit_kanten(
        oben(&d, q, 30.0, 30.0),
        vec![innen(vorn, 12.0), innen(links, 17.0)],
    );
    let id = bohre(&mut d, h);
    for (size, origin) in [
        ([90.0, 80.0, 40.0], [0.0; 3]),
        ([90.0, 80.0, 40.0], [100.0, 70.0, 0.0]),
        ([90.0, 80.0, 40.0], [-200.0, -150.0, 0.0]),
    ] {
        d.update(q, |k| *k = block(size, origin)).unwrap();
        assert_eq!(d.feature(id).unwrap().status, FeatureStatus::Ok);
        let (x, y) = (origin[0] + 17.0, origin[1] + 12.0);
        assert!((schulter(&d, id, x, y) - 15.0).abs() < 1e-6, "{origin:?}");
    }
}

#[test]
fn a_negative_distance_takes_the_other_side() {
    let (d, q) = quader();
    let (hinten, _) = kante(&d, q, [0.0, 60.0, 40.0], [60.0, 60.0, 40.0]);
    let bei = |distance, opposite| {
        let e = HoleEdge {
            edge: hinten.clone(),
            distance,
            opposite,
        };
        let h = mit_kanten(oben(&d, q, 10.0, 10.0), vec![e]);
        achse(&d, &h).unwrap().origin.y
    };
    for (distance, opposite, y) in [
        (12.0, false, 48.0),
        (-12.0, false, 72.0),
        (12.0, true, 72.0),
        (-12.0, true, 48.0),
        (0.0, false, 60.0),
    ] {
        assert!((bei(distance, opposite) - y).abs() < 1e-9);
    }
}

#[test]
fn a_point_on_the_reference_edge_takes_the_inside() {
    let (d, q) = quader();
    let (vorn, _) = kante(&d, q, [0.0, 0.0, 40.0], [60.0, 0.0, 40.0]);
    let plane = PlaneBase::Face(flaeche(&d, q, DVec3::Z));
    let h = an_punkt(plane, HolePoint::EdgeMid(vorn.clone()), vec![]);
    let mut e = vorschlag(&d, &h, vorn);
    assert_seite(&e, 0.0, false);
    e.distance = 12.0;
    let h = mit_kanten(h, vec![e]);
    assert_achse(&d, &h, [30.0, 12.0, 40.0], -DVec3::Z);
}

/// Quader minus Block; das Ergebnis ist ein neuer Körper.
fn minus(
    d: &mut Document,
    q: FeatureId,
    size: [f64; 3],
    origin: [f64; 3],
) -> (FeatureId, FeatureId) {
    let b = neu(d, "Block", block(size, origin));
    let kind = FeatureKind::Boolean {
        target: erster(q),
        tool: erster(b),
        op: BoolOp::Difference,
    };
    (neu(d, "Schnitt", kind), b)
}

#[test]
fn beyond_the_line_of_an_inner_corner_the_other_side_is_kept() {
    // L-Form: Der Schenkel x < 20 reicht über die Linie der Kante y = 20 hinaus.
    let (mut d, q) = quader();
    let (l, b) = minus(&mut d, q, [50.0, 50.0, 60.0], [20.0, 20.0, -10.0]);
    let (knick, _) = kante(&d, l, [20.0, 20.0, 40.0], [60.0, 20.0, 40.0]);
    let h = oben(&d, l, 10.0, 45.0);
    let e = vorschlag(&d, &h, knick.clone());
    assert_seite(&e, 25.0, true);
    assert_seite(&vorschlag(&d, &oben(&d, l, 40.0, 8.0), knick), 12.0, false);
    let h = mit_kanten(h, vec![e]);
    assert_achse(&d, &h, [10.0, 45.0, 40.0], -DVec3::Z);
    let id = bohre(&mut d, h);
    d.update(b, |k| *k = block([50.0, 50.0, 60.0], [20.0, 25.0, -10.0]))
        .unwrap();
    assert_eq!(d.feature(id).unwrap().status, FeatureStatus::Ok);
    assert!((schulter(&d, id, 10.0, 50.0) - 15.0).abs() < 1e-6);
}

#[test]
fn at_the_rim_of_an_opening_the_inside_is_where_the_face_lies() {
    let (mut d, q) = quader();
    let (r, _) = minus(&mut d, q, [20.0, 20.0, 60.0], [20.0, 20.0, -10.0]);
    let (rand, _) = kante(&d, r, [20.0, 20.0, 40.0], [40.0, 20.0, 40.0]);
    let h = mit_kanten(oben(&d, r, 30.0, 50.0), vec![innen(rand.clone(), 8.0)]);
    assert_achse(&d, &h, [30.0, 12.0, 40.0], -DVec3::Z);
    // Ein Punkt über der Öffnung liegt auf der anderen Seite.
    assert_seite(&vorschlag(&d, &oben(&d, r, 30.0, 25.0), rand), 5.0, true);
}

#[test]
fn an_edge_off_the_placement_face_has_a_steady_inside_too() {
    let (mut d, q) = quader();
    let e = versatzebene(&mut d, 50.0);
    let ebene = PlaneBase::Plane(e);
    let auf = |edge, plane: &PlaneBase| {
        let point = HolePoint::Free(DVec2::new(30.0, 30.0));
        an_punkt(plane.clone(), point, vec![innen(edge, 12.0)])
    };
    // Ebene über dem Quader: Es zählt die Fläche, die flacher zur Ebene liegt, hier die Oberseite.
    let (hinten, _) = kante(&d, q, [0.0, 60.0, 40.0], [60.0, 60.0, 40.0]);
    assert_achse(
        &d,
        &auf(hinten.clone(), &ebene),
        [30.0, 48.0, 50.0],
        -DVec3::Z,
    );
    // Die Reihenfolge der beiden Flächen im Bezug ändert nichts.
    let gedreht = EdgeRef {
        a: hinten.b.clone(),
        b: hinten.a.clone(),
        hint: hinten.hint,
    };
    assert_achse(&d, &auf(gedreht, &ebene), [30.0, 48.0, 50.0], -DVec3::Z);
    // Kante der Unterseite, Platzierung auf der Oberseite.
    let (unten, _) = kante(&d, q, [0.0, 60.0, 0.0], [60.0, 60.0, 0.0]);
    let h = mit_kanten(oben(&d, q, 30.0, 30.0), vec![innen(unten, 12.0)]);
    assert_achse(&d, &h, [30.0, 48.0, 40.0], -DVec3::Z);
    // Wand geht glatt in eine Rundung über: Beide Flächen stehen dort senkrecht, innen ist im
    // Material.
    let r = neu(
        &mut d,
        "Rundung",
        FeatureKind::Verrunden {
            body: erster(q),
            edges: vec![hinten],
            art: BlendArt::Rundung { radius: 5.0 },
            tangentenkette: true,
        },
    );
    let (glatt, _) = kante(&d, r, [0.0, 60.0, 35.0], [60.0, 60.0, 35.0]);
    assert_achse(&d, &auf(glatt, &ebene), [30.0, 48.0, 50.0], -DVec3::Z);
}

#[test]
fn the_middle_of_a_straight_edge_follows_the_edge() {
    let (mut d, q) = quader();
    let (vorn, _) = kante(&d, q, [0.0, 0.0, 40.0], [60.0, 0.0, 40.0]);
    let plane = PlaneBase::Face(flaeche(&d, q, DVec3::Z));
    let h = an_punkt(plane, HolePoint::EdgeMid(vorn), vec![]);
    assert_achse(&d, &h, [30.0, 0.0, 40.0], -DVec3::Z);
    let id = bohre(&mut d, h.clone());
    d.update(q, |k| *k = block([80.0, 60.0, 40.0], [0.0; 3]))
        .unwrap();
    assert_eq!(d.feature(id).unwrap().status, FeatureStatus::Ok);
    assert!((schulter(&d, id, 40.0, 0.0) - 15.0).abs() < 1e-6);
}

#[test]
fn the_middle_of_a_round_edge_follows_the_cylinder() {
    let zylinder = |x: f64| FeatureKind::Cylinder {
        radius: 20.0,
        height: 40.0,
        origin: DVec3::new(x, 5.0, 0.0),
    };
    let mut d = Document::new();
    let z = neu(&mut d, "Zylinder", zylinder(0.0));
    let rand = kreiskante(&d, z, 40.0);
    let plane = PlaneBase::Face(flaeche(&d, z, DVec3::Z));
    for point in [
        HolePoint::Center(CenterRef::Edge(rand.clone())),
        HolePoint::EdgeMid(rand),
    ] {
        let h = an_punkt(plane.clone(), point, vec![]);
        assert_achse(&d, &h, [0.0, 5.0, 40.0], -DVec3::Z);
        let id = bohre(&mut d, h);
        d.update(z, |k| *k = zylinder(30.0)).unwrap();
        assert_eq!(d.feature(id).unwrap().status, FeatureStatus::Ok);
        assert!((schulter(&d, id, 30.0, 5.0) - 15.0).abs() < 1e-6);
        d.update(z, |k| *k = zylinder(0.0)).unwrap();
        d.delete(id).unwrap();
    }
}

#[test]
fn a_free_point_keeps_its_plane_coordinates() {
    let (mut d, q) = quader();
    let h = oben(&d, q, 10.0, 15.0);
    let id = bohre(&mut d, h);
    d.update(q, |k| *k = block([80.0, 60.0, 50.0], [0.0; 3]))
        .unwrap();
    assert_eq!(d.feature(id).unwrap().status, FeatureStatus::Ok);
    assert!((schulter(&d, id, 10.0, 15.0) - 25.0).abs() < 1e-6);
}

#[test]
fn a_point_off_the_plane_is_projected_and_flip_turns_the_axis() {
    let (d, q) = quader();
    let unten = ecke(&d, q, [60.0, 60.0, 0.0], [60.0, 0.0, 0.0]);
    let plane = PlaneBase::Face(flaeche(&d, q, DVec3::Z));
    let mut h = an_punkt(plane, HolePoint::At(unten), vec![]);
    assert_achse(&d, &h, [60.0, 60.0, 40.0], -DVec3::Z);
    h.flip = true;
    assert_achse(&d, &h, [60.0, 60.0, 40.0], DVec3::Z);
    // XZ hat in Fusion die Normale +Y, der Rahmen der App zeigt nach −Y.
    let xz = PlaneBase::Standard(StandardPlane::XZ);
    let h = an_punkt(xz, HolePoint::At(PointRef::Origin), vec![]);
    assert_achse(&d, &h, [0.0; 3], -DVec3::Y);
}

#[test]
fn bad_reference_edges_are_errors_with_a_reason() {
    let (mut d, q) = quader();
    let (vorn, _) = kante(&d, q, [0.0, 0.0, 40.0], [60.0, 0.0, 40.0]);
    let (hinten, _) = kante(&d, q, [0.0, 60.0, 40.0], [60.0, 60.0, 40.0]);
    let (links, _) = kante(&d, q, [0.0, 0.0, 40.0], [0.0, 60.0, 40.0]);
    let (hoch, _) = kante(&d, q, [0.0; 3], [0.0, 0.0, 40.0]);
    let plane = PlaneBase::Face(flaeche(&d, q, DVec3::Z));
    let point = frei(&d, q, 30.0, 30.0);
    let mit = |edges| an_punkt(plane.clone(), point.clone(), edges);
    let text = fehler(
        &d,
        &mit(vec![innen(vorn.clone(), 12.0), innen(hinten.clone(), 5.0)]),
    );
    assert!(text.contains(&tr!("hole-error-edges-parallel")), "{text}");
    let text = fehler(&d, &mit(vec![innen(hoch, 12.0)]));
    assert!(text.contains(&tr!("hole-error-edge-tilted")), "{text}");
    let drei = vec![
        innen(vorn.clone(), 1.0),
        innen(hinten, 1.0),
        innen(links, 1.0),
    ];
    let text = fehler(&d, &mit(drei));
    assert!(text.contains(&tr!("hole-error-edges-count")), "{text}");
    // Runde Kante als Bezugskante.
    let z = neu(
        &mut d,
        "Zylinder",
        FeatureKind::Cylinder {
            radius: 5.0,
            height: 40.0,
            origin: DVec3::new(100.0, 0.0, 0.0),
        },
    );
    let rund = kreiskante(&d, z, 40.0);
    let text = fehler(
        &d,
        &an_punkt(plane.clone(), point.clone(), vec![innen(rund, 1.0)]),
    );
    assert!(text.contains(&tr!("point-error-not-line")), "{text}");
    // Verlorene Kante: Der Fehler nennt ihre Flächen.
    let mut weg = vorn;
    weg.a.role = "Fläche 99".into();
    let h = an_punkt(plane, HolePoint::EdgeMid(weg), vec![]);
    assert!(matches!(
        achse(&d, &h),
        Err(FeatureError::EdgeNotFound { .. })
    ));
}

#[test]
fn sketch_points_give_their_axes_with_their_keys() {
    let (mut d, q) = quader();
    let mut frame = Frame::WORLD;
    frame.origin.z = 40.0;
    let mut sk = Sketch::new(frame, "Skizze", Tolerance::default());
    let a = sk.add_point(10.0, 20.0).unwrap();
    let b = sk.add_point(40.0, 50.0).unwrap();
    let face = flaeche(&d, q, DVec3::Z);
    let s = neu(
        &mut d,
        "Skizze 1",
        FeatureKind::Sketch(SketchFeature {
            sketch: sk,
            plane: SketchPlane::OnFace(face),
            copies: vec![],
            formulas: Default::default(),
            text_formulas: Default::default(),
        }),
    );
    let mut h = oben(&d, q, 0.0, 0.0);
    h.placement = HolePlacement::FromSketch(vec![(s, a), (s, b)]);
    let axes = hole_axes(&d, &h, &[erster(q)]).unwrap();
    let key = |point| HoleKey::Sketch { sketch: s, point };
    assert_eq!((axes[0].key, axes[1].key), (key(a), key(b)));
    assert!(axes[0].origin.distance(DVec3::new(10.0, 20.0, 40.0)) < 1e-9);
    assert!(axes[1].origin.distance(DVec3::new(40.0, 50.0, 40.0)) < 1e-9);
    assert!(axes.iter().all(|x| x.dir.distance(-DVec3::Z) < 1e-9));
}

// --- Bis -----------------------------------------------------------------------------------

#[test]
fn to_a_plane_the_shoulder_lies_on_it_and_the_tip_goes_beyond() {
    let (mut d, q) = quader();
    let e = versatzebene(&mut d, 10.0);
    let target = HoleTarget::Base(PlaneBase::Plane(e));
    pruefe_bis(&mut d, q, target, 0.0, 10.0);
    // Die Spitze endet bei z = 10 − 5/tan 59° = 6,9957.
    let hole = d.features().last().unwrap().id;
    let tip = koerper(&d, hole)
        .vertices
        .iter()
        .map(|(_, v)| v.point)
        .find(|p| DVec2::new(p.x - 30.0, p.y - 30.0).length() < 1e-6)
        .expect("Spitze fehlt");
    assert!((tip.z - 6.9957).abs() < 1e-4, "{}", tip.z);
    // Wandert die Ebene, wandert die Schulter mit.
    d.update(e, |k| {
        if let FeatureKind::Plane(PlaneFeature {
            def: PlaneDef::Offset { distance, .. },
            ..
        }) = k
        {
            *distance = 20.0;
        }
    })
    .unwrap();
    assert!((schulter(&d, hole, 30.0, 30.0) - 20.0).abs() < 1e-6);
}

#[test]
fn a_positive_offset_makes_the_hole_deeper() {
    let (mut d, q) = quader();
    let e = versatzebene(&mut d, 10.0);
    let target = HoleTarget::Base(PlaneBase::Plane(e));
    pruefe_bis(&mut d, q, target.clone(), 3.0, 7.0);
    let (mut d, q) = quader();
    versatzebene(&mut d, 10.0);
    pruefe_bis(&mut d, q, target, -3.0, 13.0);
}

#[test]
fn to_the_bottom_face_the_hole_is_open() {
    let (mut d, q) = quader();
    let boden = HoleTarget::Base(PlaneBase::Face(flaeche(&d, q, -DVec3::Z)));
    let h = bis(oben(&d, q, 30.0, 30.0), boden, 0.0);
    let id = bohre(&mut d, h);
    assert_volumen(&d, id, 144_000.0 - PI * 25.0 * 40.0);
}

#[test]
fn to_a_sloping_plane_the_axis_decides() {
    let (mut d, q) = quader();
    let def = PlaneDef::Angle {
        axis: AxisRef::Standard(StdAxis::X),
        angle: 30.0,
    };
    let e = neu(
        &mut d,
        "Schräge",
        FeatureKind::Plane(PlaneFeature::new(def)),
    );
    let z = 30.0 * 30.0_f64.to_radians().tan();
    pruefe_bis(&mut d, q, HoleTarget::Base(PlaneBase::Plane(e)), 0.0, z);
}

/// Quader und stehender Zylinder Ø 20 um (30, 30); Bohrung von der Seite y = 0 bei (x, 20).
fn seitlich(x: f64) -> (Document, FeatureId, HoleFeature) {
    let (mut d, q) = quader();
    let z = neu(
        &mut d,
        "Zylinder",
        FeatureKind::Cylinder {
            radius: 10.0,
            height: 40.0,
            origin: DVec3::new(30.0, 30.0, 0.0),
        },
    );
    let seite = flaeche(&d, q, -DVec3::Y);
    let s = koerper(&d, q);
    let frame = s
        .faces
        .iter()
        .find_map(|(id, _)| planora_sketch::plane_of_face(s, id).filter(|p| p.z.y < -0.999))
        .unwrap();
    let point = HolePoint::Free(in_ebene(&frame, DVec3::new(x, 0.0, 20.0)));
    let mantel = traeger(&d, z, |s| matches!(s, Surface::Cylinder { .. }));
    let mut h = bis(
        an_punkt(PlaneBase::Face(seite), point, vec![]),
        HoleTarget::Base(PlaneBase::Face(mantel)),
        0.0,
    );
    h.participants = Participants::Fixed(vec![erster(q)]);
    (d, q, h)
}

#[test]
fn to_a_cylinder_the_first_hit_of_the_axis_counts() {
    // Mittig bei y = 20, um 6 versetzt bei y = 30 − √(100 − 36) = 22.
    for (x, depth) in [(30.0, 20.0), (36.0, 22.0)] {
        let (mut d, _, h) = seitlich(x);
        assert_achse(&d, &h, [x, 0.0, 20.0], DVec3::Y);
        let id = bohre(&mut d, h);
        assert_volumen(&d, id, 144_000.0 - PI * 25.0 * depth - SPITZE);
    }
}

#[test]
fn to_a_vertex_or_construction_point_its_height_counts() {
    let (mut d, q) = quader();
    let stufe = neu(
        &mut d,
        "Stufe",
        block([10.0, 10.0, 10.0], [-30.0, 0.0, 0.0]),
    );
    let p = ecke(&d, stufe, [-30.0, 0.0, 10.0], [-20.0, 0.0, 10.0]);
    pruefe_bis(&mut d, q, HoleTarget::Point(p), 0.0, 10.0);
    let hole = d.features().last().unwrap().id;
    d.update(stufe, |k| *k = block([10.0, 10.0, 15.0], [-30.0, 0.0, 0.0]))
        .unwrap();
    assert!((schulter(&d, hole, 30.0, 30.0) - 15.0).abs() < 1e-6);

    let (mut d, q) = quader();
    let e = versatzebene(&mut d, 12.0);
    let def = PointDef::EdgePlane(AxisRef::Standard(StdAxis::Z), PlaneBase::Plane(e));
    let p = neu(&mut d, "Punkt", FeatureKind::Point(PointFeature { def }));
    let target = HoleTarget::Point(PointRef::Construction(p));
    pruefe_bis(&mut d, q, target, 0.0, 12.0);
}

#[test]
fn a_target_above_the_plane_turns_the_hole() {
    let (mut d, _) = quader();
    let e = versatzebene(&mut d, 10.0);
    let xy = PlaneBase::Standard(StandardPlane::XY);
    let point = HolePoint::Free(DVec2::new(30.0, 30.0));
    let mut h = bis(
        an_punkt(xy, point, vec![]),
        HoleTarget::Base(PlaneBase::Plane(e)),
        0.0,
    );
    assert_achse(&d, &h, [30.0, 30.0, 0.0], DVec3::Z);
    // Das Ziel bestimmt die Richtung, „Richtung umkehren“ ändert daran nichts.
    h.flip = true;
    assert_achse(&d, &h, [30.0, 30.0, 0.0], DVec3::Z);
    h.flip = false;
    let id = bohre(&mut d, h);
    assert_volumen(&d, id, 144_000.0 - PI * 25.0 * 10.0 - SPITZE);
}

#[test]
fn to_a_target_above_the_counterbore_floor_is_the_sink_error() {
    let (mut d, q) = quader();
    let e = versatzebene(&mut d, 35.0);
    let target = HoleTarget::Base(PlaneBase::Plane(e));
    let mut h = bis(oben(&d, q, 30.0, 30.0), target, 0.0);
    h.shape = HoleShape::Counterbore {
        diameter: 16.0,
        depth: 5.0,
    };
    let id = d
        .add_feature("Bohrung 1", FeatureKind::Hole(Box::new(h)))
        .unwrap();
    let FeatureStatus::Error(e) = &d.feature(id).unwrap().status else {
        panic!("Fehler erwartet")
    };
    assert!(e.to_string().contains(&tr!("hole-error-counterbore-depth")));
}

#[test]
fn an_unreachable_target_is_an_error_with_a_reason() {
    // Die Achse geht am Zylinder vorbei.
    let (d, q, h) = seitlich(50.0);
    let text = fehler(&d, &h);
    assert!(text.contains(&tr!("hole-error-target-miss")), "{text}");
    // Parallel zur Zielebene.
    let yz = HoleTarget::Base(PlaneBase::Standard(StandardPlane::YZ));
    let text = fehler(&d, &bis(oben(&d, q, 30.0, 30.0), yz, 0.0));
    assert!(text.contains(&tr!("hole-error-target-miss")), "{text}");
    // Das Ziel ist die Platzierungsebene selbst.
    let top = HoleTarget::Base(PlaneBase::Face(flaeche(&d, q, DVec3::Z)));
    let text = fehler(&d, &bis(oben(&d, q, 30.0, 30.0), top, 0.0));
    assert!(text.contains(&tr!("hole-error-target-at-start")), "{text}");
    // Verlorene Zielfläche.
    let mut weg = flaeche(&d, q, -DVec3::Z);
    weg.role = "Fläche 99".into();
    let h = bis(
        oben(&d, q, 30.0, 30.0),
        HoleTarget::Base(PlaneBase::Face(weg)),
        0.0,
    );
    assert!(matches!(
        achse(&d, &h),
        Err(FeatureError::FaceNotFound { .. })
    ));
}

#[test]
fn a_torus_is_no_target() {
    let mut d = Document::new();
    let z = neu(
        &mut d,
        "Zylinder",
        FeatureKind::Cylinder {
            radius: 20.0,
            height: 40.0,
            origin: DVec3::ZERO,
        },
    );
    let rand = kreiskante(&d, z, 40.0);
    let r = neu(
        &mut d,
        "Rundung",
        FeatureKind::Verrunden {
            body: erster(z),
            edges: vec![rand],
            art: BlendArt::Rundung { radius: 2.0 },
            tangentenkette: true,
        },
    );
    let torus = traeger(&d, r, |s| matches!(s, Surface::Torus { .. }));
    let h = bis(
        oben(&d, r, 0.0, 0.0),
        HoleTarget::Base(PlaneBase::Face(torus)),
        0.0,
    );
    let text = fehler(&d, &h);
    assert!(text.contains(&tr!("hole-error-target-surface")), "{text}");
}

/// Prisma der Höhe `height` über der geschlossenen Kurve, die `draw` auf `plane` zeichnet.
fn prisma(
    d: &mut Document,
    plane: StandardPlane,
    height: f64,
    draw: impl FnOnce(&mut Sketch),
) -> FeatureId {
    let mut sk = Sketch::new(plane.frame(), "Skizze", Tolerance::default());
    draw(&mut sk);
    let s = neu(
        d,
        "Skizze 1",
        FeatureKind::Sketch(SketchFeature {
            sketch: sk,
            plane: SketchPlane::Standard(plane),
            copies: vec![],
            formulas: Default::default(),
            text_formulas: Default::default(),
        }),
    );
    let extrude = FeatureKind::Extrude {
        sketch: s,
        profiles: ProfileSel::Index(0),
        height,
        taper: 0.0,
        options: None,
    };
    neu(d, "Extrusion 1", extrude)
}

/// Erste Kante von `f`, deren Kurve passt.
fn kurvenkante(d: &Document, f: FeatureId, want: impl Fn(&Curve) -> bool) -> EdgeRef {
    let s = koerper(d, f);
    let (id, _) = s.edges.iter().find(|(_, e)| want(&e.curve)).unwrap();
    EdgeRef::from_edge(s, id, &Tolerance::default()).unwrap()
}

#[test]
fn the_middle_of_an_ellipse_is_its_centre() {
    // Zylinder um (0, −50), schräg geschnitten entlang z = 20 + x.
    let mut d = Document::new();
    let z = neu(
        &mut d,
        "Zylinder",
        FeatureKind::Cylinder {
            radius: 10.0,
            height: 40.0,
            origin: DVec3::new(0.0, -50.0, 0.0),
        },
    );
    let keil = prisma(&mut d, StandardPlane::XZ, 100.0, |sk| {
        let p =
            [(-30.0, -10.0), (30.0, 50.0), (-30.0, 50.0)].map(|(x, y)| sk.add_point(x, y).unwrap());
        for (a, b) in [(0, 1), (1, 2), (2, 0)] {
            sk.add_line(p[a], p[b]).unwrap();
        }
    });
    let schnitt = neu(
        &mut d,
        "Differenz",
        FeatureKind::Boolean {
            target: erster(z),
            tool: erster(keil),
            op: BoolOp::Difference,
        },
    );
    let rand = kurvenkante(&d, schnitt, |c| matches!(c, Curve::Ellipse { .. }));
    let normal = DVec3::new(-1.0, 0.0, 1.0).normalize();
    let plane = PlaneBase::Face(flaeche(&d, schnitt, normal));
    let h = an_punkt(plane, HolePoint::EdgeMid(rand), vec![]);
    assert_achse(&d, &h, [0.0, -50.0, 20.0], -normal);
}

#[test]
fn a_freeform_edge_has_no_middle() {
    let mut d = Document::new();
    let e = prisma(&mut d, StandardPlane::XY, 20.0, |sk| {
        let p = [(0.0, 0.0), (15.0, 12.0), (30.0, 0.0)].map(|(x, y)| sk.add_point(x, y).unwrap());
        sk.add_spline(&p).unwrap();
        sk.add_line(p[2], p[0]).unwrap();
    });
    let rand = kurvenkante(&d, e, |c| matches!(c, Curve::Nurbs(_)));
    let plane = PlaneBase::Face(flaeche(&d, e, DVec3::Z));
    let text = fehler(&d, &an_punkt(plane, HolePoint::EdgeMid(rand), vec![]));
    assert!(text.contains(&tr!("hole-error-edge-mid")), "{text}");
}

/// Kugel und Kegel im Dokument als Ziel, senkrecht unter der Bohrung.
#[test]
fn to_a_cone_or_a_sphere_the_axis_decides() {
    for (kind, z) in [
        // Kugel r = 10 um (30, 30, 10), Achse um 6 versetzt: z = 10 + 8.
        (
            FeatureKind::Sphere {
                radius: 10.0,
                origin: DVec3::new(30.0, 30.0, 10.0),
            },
            18.0,
        ),
        // Kegel r = 10, Höhe 20: im Abstand 6 von der Achse z = 20 · (1 − 0,6).
        (
            FeatureKind::Cone {
                radius: 10.0,
                height: 20.0,
                origin: DVec3::new(30.0, 30.0, 0.0),
            },
            8.0,
        ),
    ] {
        let (mut d, q) = quader();
        let t = neu(&mut d, "Ziel", kind);
        let mantel = traeger(&d, t, |s| {
            matches!(s, Surface::Sphere { .. } | Surface::Cone { .. })
        });
        let mut h = bis(
            oben(&d, q, 36.0, 30.0),
            HoleTarget::Base(PlaneBase::Face(mantel)),
            0.0,
        );
        h.participants = Participants::Fixed(vec![erster(q)]);
        let id = bohre(&mut d, h);
        let got = schulter(&d, id, 36.0, 30.0);
        assert!((got - z).abs() < 1e-6, "{got} statt {z}");
    }
}
