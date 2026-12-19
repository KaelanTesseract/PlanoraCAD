//! TP 6 Etappe 1, Handtest-Befund 4a: Zylinder-Zylinder-Booleans auf dem Weg der App (Welle als
//! Zylinder-Feature, Bohrung als Skizzenkreis, extrudiert, danach Bearbeiten › Abziehen bzw.
//! Vereinigen). Der Kerneltest `boolean_cross_hole` baut das Werkzeug mit `make_cylinder` plus
//! Drehung; die Skizzenextrusion legt die Naht des Werkzeugs dagegen in die Richtung der x-Achse
//! der Skizze, auf der YZ-Ebene also nach +y: genau durch den Berührpunkt (0, 10, 0) der Acht.
//! Dort meldete das Abziehen „Das Ergebnis ist nicht geschlossen“ (behoben in
//! `boolean::roots::touch_centre`, zweite Sicherung `boolean::breaks::param_on_curve`).

use planora_feature::planes::{PlaneBase, PlaneDef, PlaneFeature};
use planora_feature::*;
use planora_kernel::{BoolOp, Edge, Face, Id, Solid, Vertex, validate};
use planora_math::{DVec2, DVec3, PI};
use planora_sketch::model::Sketch;
use std::collections::HashMap;

const SHAFT: f64 = PI * 100.0 * 40.0;

/// Welle Ø20, Achse z, z −20 … 20 (wie im Handtest).
fn shaft(d: &mut Document) -> FeatureId {
    d.add_feature(
        "Welle",
        FeatureKind::Cylinder {
            radius: 10.0,
            height: 40.0,
            origin: DVec3::new(0.0, 0.0, -20.0),
        },
    )
    .unwrap()
}

/// Skizze mit einem Kreis Radius `r` um `c` (Skizzenkoordinaten) auf `plane`, extrudiert mit
/// `height` und `direction` als neuer Körper.
fn bore(
    d: &mut Document,
    plane: SketchPlane,
    c: DVec2,
    r: f64,
    height: f64,
    direction: ExtrudeDirection2,
) -> FeatureId {
    let mut sk = Sketch::new(planora_math::Frame::WORLD, "Skizze", Default::default());
    let p = sk.add_point(c.x, c.y).unwrap();
    sk.add_circle(p, r).unwrap();
    let refs = sk.profiles().refs;
    let s = d
        .add_feature(
            "Skizze 1",
            FeatureKind::Sketch(SketchFeature {
                sketch: sk,
                plane,
                copies: vec![],
                formulas: Default::default(),
                text_formulas: Default::default(),
            }),
        )
        .unwrap();
    d.add_feature(
        "Extrusion 1",
        FeatureKind::Extrude {
            sketch: s,
            profiles: ProfileSel::Refs(refs),
            height,
            taper: 0.0,
            options: Some(Box::new(ExtrudeOptions {
                direction,
                ..Default::default()
            })),
        },
    )
    .unwrap()
}

/// Wie im Handtest: Kreis auf der YZ-Ebene um (y, 0), symmetrisch 30 je Seite (x −30 … 30).
fn bore_yz(d: &mut Document, y: f64, r: f64) -> FeatureId {
    bore(
        d,
        SketchPlane::Standard(StandardPlane::YZ),
        DVec2::new(y, 0.0),
        r,
        30.0,
        ExtrudeDirection2::Symmetric { full_length: false },
    )
}

fn combine(d: &mut Document, a: FeatureId, b: FeatureId, op: BoolOp) -> FeatureId {
    let body = |feature| BodyRef { feature, index: 0 };
    d.add_feature(
        "Kombinieren",
        FeatureKind::Boolean {
            target: body(a),
            tool: body(b),
            op,
        },
    )
    .unwrap()
}

fn result(d: &Document, f: FeatureId) -> Result<Solid, String> {
    match &d.feature(f).unwrap().status {
        FeatureStatus::Ok => Ok(d
            .body(BodyRef {
                feature: f,
                index: 0,
            })
            .expect("Körper")
            .clone()),
        FeatureStatus::Error(m) => Err(m.clone()),
        other => Err(format!("{other:?}")),
    }
}

fn volume(s: &Solid) -> f64 {
    planora_measure::mass_properties(s, 1e-9, &|| false)
        .unwrap()
        .volume
}

/// Gemeinsames Volumen der Welle (r = 10, Achse z) mit einem quer liegenden Zylinder (Radius
/// `r`, Achse entlang x bei y = `o`, ganz durch die Welle), wie im Kerneltest.
fn overlap(r: f64, o: f64) -> f64 {
    const N: usize = 400_000;
    let h = PI / N as f64;
    (0..N)
        .map(|i| {
            let phi = -PI / 2.0 + (i as f64 + 0.5) * h;
            let y = o + r * phi.sin();
            let c = r * phi.cos();
            4.0 * c * c * (100.0 - y * y).max(0.0).sqrt() * h
        })
        .sum()
}

fn assert_volume(what: &str, s: &Solid, exact: f64) {
    let v = volume(s);
    assert!(
        (v - exact).abs() <= 1e-6 * exact,
        "{what}: Volumen {v} statt {exact}"
    );
}

/// Nahtkante: beide Seiten gehören derselben Fläche.
fn is_seam(s: &Solid, id: Id<Edge>) -> bool {
    let mut faces = Vec::new();
    for (fid, f) in s.faces.iter() {
        for lp in std::iter::once(&f.outer).chain(f.inner.iter()) {
            for he in &lp.half_edges {
                if he.edge == id {
                    faces.push(fid);
                }
            }
        }
    }
    faces.len() == 2 && faces[0] == faces[1]
}

/// Die Acht wie Fusion: 4 Flächen, gültig, genaues Volumen, eine Ecke im Berührpunkt mit vier
/// Enden von Schnittkanten (beide Schleifen der Acht).
fn assert_figure_eight(what: &str, s: &Solid) {
    validate(s).unwrap_or_else(|e| panic!("{what}: ungültig: {e:?}"));
    assert_eq!(s.faces.len(), 4, "{what}: Flächen");
    assert_volume(what, s, SHAFT - overlap(4.0, 6.0));
    let touch = DVec3::new(0.0, 10.0, 0.0);
    let at: Vec<Id<Vertex>> = s
        .vertices
        .iter()
        .filter(|(_, v)| v.point.distance(touch) <= 1e-6)
        .map(|(id, _)| id)
        .collect();
    assert_eq!(at.len(), 1, "{what}: eine Ecke im Berührpunkt");
    let ends: usize = s
        .edges
        .iter()
        .filter(|(id, _)| !is_seam(s, *id))
        .map(|(_, e)| usize::from(e.start == at[0]) + usize::from(e.end == at[0]))
        .sum();
    assert_eq!(ends, 4, "{what}: Enden der Schnittkanten im Berührpunkt");
    assert_eq!(fusion_counts(s), (4, 4, 3), "{what}: Zählung wie Fusion");
}

/// Flächen, Kanten, Ecken gezählt wie Fusion (wie im Kerneltest `boolean_cross_hole`): ohne
/// Nahtkanten; Kanten, die an einer Ecke glatt ineinander übergehen, zählen als eine; eine
/// geschlossene Kante ohne echte Ecke zählt als eine Ecke.
fn fusion_counts(s: &Solid) -> (usize, usize, usize) {
    let mut users: HashMap<Id<Edge>, Vec<Id<Face>>> = HashMap::new();
    for (fid, f) in s.faces.iter() {
        for lp in std::iter::once(&f.outer).chain(f.inner.iter()) {
            for he in &lp.half_edges {
                users.entry(he.edge).or_default().push(fid);
            }
        }
    }
    let real: Vec<Id<Edge>> = s
        .edges
        .iter()
        .map(|(id, _)| id)
        .filter(|id| users.get(id).is_some_and(|u| u.len() == 2 && u[0] != u[1]))
        .collect();
    let mut ends: HashMap<Id<Vertex>, Vec<(usize, DVec3)>> = HashMap::new();
    for (n, &id) in real.iter().enumerate() {
        let e = &s.edges[id];
        let d = (e.t1 - e.t0).signum();
        ends.entry(e.start)
            .or_default()
            .push((n, e.curve.tangent(e.t0).normalize() * d));
        ends.entry(e.end)
            .or_default()
            .push((n, -e.curve.tangent(e.t1).normalize() * d));
    }
    fn root(p: &mut [usize], mut i: usize) -> usize {
        while p[i] != i {
            p[i] = p[p[i]];
            i = p[i];
        }
        i
    }
    let mut parent: Vec<usize> = (0..real.len()).collect();
    let mut kept = 0;
    let mut has_corner = vec![false; real.len()];
    for list in ends.values() {
        if list.len() == 2 && list[0].1.dot(list[1].1) < -(1.0 - 1e-9) {
            let (a, b) = (root(&mut parent, list[0].0), root(&mut parent, list[1].0));
            parent[a] = b;
        } else {
            kept += 1;
            for &(n, _) in list {
                has_corner[n] = true;
            }
        }
    }
    let mut chains: HashMap<usize, bool> = HashMap::new();
    for (n, corner) in has_corner.iter().enumerate() {
        let r = root(&mut parent, n);
        *chains.entry(r).or_default() |= corner;
    }
    let closed = chains.values().filter(|c| !**c).count();
    (s.faces.len(), chains.len(), kept + closed)
}

/// Befund 4a: Kreis Ø8 auf der YZ-Ebene um (6, 0), symmetrisch 30, Abziehen.
#[test]
fn figure_eight_from_a_sketch_on_yz() {
    let mut d = Document::new();
    let w = shaft(&mut d);
    let b = bore_yz(&mut d, 6.0, 4.0);
    let r = combine(&mut d, w, b, BoolOp::Difference);
    let s = result(&d, r).unwrap();
    assert_figure_eight("YZ symmetrisch", &s);
    d.check_invariants().unwrap();
}

/// Die andere Bauweise in der App: Skizze auf einer zur YZ-Ebene parallelen Ebene bei x = −30
/// bzw. x = 30, einseitig 60 bis zur anderen Seite (die Naht liegt jeweils wieder bei +y).
#[test]
fn figure_eight_from_an_offset_plane() {
    for (x, height) in [(-30.0, 60.0), (30.0, -60.0)] {
        let mut d = Document::new();
        let w = shaft(&mut d);
        let p = d
            .add_feature(
                "Ebene 1",
                FeatureKind::Plane(PlaneFeature {
                    def: PlaneDef::Offset {
                        base: PlaneBase::Standard(StandardPlane::YZ),
                        distance: x,
                    },
                }),
            )
            .unwrap();
        let b = bore(
            &mut d,
            SketchPlane::OnPlane(p),
            DVec2::new(6.0, 0.0),
            4.0,
            height,
            ExtrudeDirection2::default(),
        );
        let r = combine(&mut d, w, b, BoolOp::Difference);
        let s = result(&d, r).unwrap_or_else(|e| panic!("Ebene x = {x}: {e}"));
        assert_figure_eight(&format!("Ebene x = {x}"), &s);
    }
}

/// Gegenprobe: knapp neben der Berührung (y = 6 ± 1e-7, ± 1e-4) entsteht immer ein gültiger
/// Körper mit 4 Flächen und dem Volumen der Lage (keine Meldung, auch kein „nicht geschlossen“).
#[test]
fn near_the_touch_gives_a_valid_body() {
    for dy in [-1e-4, -1e-7, 1e-7, 1e-4] {
        let y = 6.0 + dy;
        let mut d = Document::new();
        let w = shaft(&mut d);
        let b = bore_yz(&mut d, y, 4.0);
        let r = combine(&mut d, w, b, BoolOp::Difference);
        let s = result(&d, r).unwrap_or_else(|m| panic!("y = {y}: {m}"));
        validate(&s).unwrap_or_else(|e| panic!("y = {y}: ungültig: {e:?}"));
        assert_eq!(s.faces.len(), 4, "y = {y}: Flächen");
        assert_volume(&format!("y = {y}"), &s, SHAFT - overlap(4.0, y));
    }
}

/// Die übrigen Fälle des Handtests über die Skizzenextrusion (Naht des Werkzeugs bei +y): Bei
/// gleichen Radien läuft sie durch die Ecken der Ellipsenbögen bei (0, ±10, 0).
#[test]
fn other_cases_from_a_sketch() {
    // Querbohrung Ø8 durch die Mitte.
    let mut d = Document::new();
    let w = shaft(&mut d);
    let b = bore_yz(&mut d, 0.0, 4.0);
    let r = combine(&mut d, w, b, BoolOp::Difference);
    let s = result(&d, r).unwrap();
    validate(&s).unwrap();
    assert_eq!(s.faces.len(), 4, "Querbohrung");
    assert_volume("Querbohrung", &s, SHAFT - overlap(4.0, 0.0));

    // T-Stück: Rohr Ø20 von der YZ-Ebene 30 nach +x, Vereinigen.
    let mut d = Document::new();
    let w = shaft(&mut d);
    let b = bore(
        &mut d,
        SketchPlane::Standard(StandardPlane::YZ),
        DVec2::ZERO,
        10.0,
        30.0,
        ExtrudeDirection2::default(),
    );
    let r = combine(&mut d, w, b, BoolOp::Union);
    let s = result(&d, r).unwrap();
    validate(&s).unwrap();
    assert_eq!(s.faces.len(), 5, "T-Stück");
    assert_volume(
        "T-Stück",
        &s,
        SHAFT + PI * 100.0 * 30.0 - 8.0 / 3.0 * 1000.0,
    );

    // Kreuz: Rohr Ø20 symmetrisch 30 je Seite, Vereinigen.
    let mut d = Document::new();
    let w = shaft(&mut d);
    let b = bore_yz(&mut d, 0.0, 10.0);
    let r = combine(&mut d, w, b, BoolOp::Union);
    let s = result(&d, r).unwrap();
    validate(&s).unwrap();
    assert_eq!(s.faces.len(), 8, "Kreuz");
    assert_volume("Kreuz", &s, SHAFT + PI * 100.0 * 60.0 - 16.0 / 3.0 * 1000.0);
}

/// Netz der Acht wie in der App (Nachtest 4a, 2026-12-19): Die App meldete „Das Netz dieses
/// Körpers ist an einzelnen Stellen ungenau“, weil Welle und Bohrung in der Spitze an der
/// Berührecke dasselbe Dreieck aus drei Randpunkten ablegten (doppeltes Dreieck, nie dicht).
#[test]
fn figure_eight_mesh_is_watertight() {
    let mut d = Document::new();
    let w = shaft(&mut d);
    let b = bore_yz(&mut d, 6.0, 4.0);
    let r = combine(&mut d, w, b, BoolOp::Difference);
    let s = result(&d, r).unwrap();
    for tol in [0.01, 0.05, 0.1] {
        let m = planora_mesh::tessellate(
            &s,
            &planora_mesh::TessellationOptions {
                chord_tolerance: tol,
            },
        )
        .unwrap();
        assert!(m.inexact_faces.is_empty(), "Sehnentoleranz {tol}: ungenau");
        assert!(
            planora_mesh::is_watertight(&m, 1e-6),
            "Sehnentoleranz {tol}: Netz nicht dicht"
        );
    }
}
