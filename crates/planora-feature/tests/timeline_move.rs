//! Zeitleiste wie Fusion, Task 8: Umordnen im Modell (`check_move`, `move_steps`, Spec §4.4 und
//! §5.4). Abgelehnt wird nur ein Umordnen, das einen NEUEN Verstoß erzeugt (Eltern vor Kind,
//! Körperleser vor dem Verbraucher seines Körpers); beim Umordnen wird nicht umgehängt.

use planora_exchange::ExchangeMesh;
use planora_feature::plugin_bodies::{ExtrudeDirection, NewPluginBody, NewRecipe, PluginBodyOp};
use planora_feature::*;
use planora_kernel::{BoolOp, Face, Id, Profile, ProfileLoop, Solid};
use planora_math::{DQuat, DVec2, DVec3, Frame, Tolerance};
use planora_sketch::helpers::ProjectStyle;
use planora_sketch::model::{CurveKind, Sketch};
use std::collections::BTreeSet;
use std::sync::Arc;

const XY: SketchPlane = SketchPlane::Standard(StandardPlane::XY);
const AUSSEN: DropGroup = DropGroup::Outside;

fn tol() -> Tolerance {
    Tolerance::default()
}

fn first(feature: FeatureId) -> BodyRef {
    BodyRef { feature, index: 0 }
}

fn solid(d: &Document, feature: FeatureId) -> Solid {
    d.body(first(feature)).unwrap().clone()
}

fn boxed(d: &mut Document, name: &str, origin: DVec3) -> FeatureId {
    d.add_feature(
        name,
        FeatureKind::Box {
            size: DVec3::new(10.0, 20.0, 5.0),
            origin,
        },
    )
    .unwrap()
}

fn sketch_kind(sketch: Sketch, plane: SketchPlane, copies: Vec<EdgeCopy>) -> FeatureKind {
    FeatureKind::Sketch(SketchFeature {
        sketch,
        plane,
        copies,
        formulas: Default::default(),
        text_formulas: Default::default(),
    })
}

/// Skizze auf XY mit einem Rechteck (Profil 0).
fn rect_sketch(d: &mut Document, name: &str) -> FeatureId {
    let mut sk = Sketch::new(Frame::WORLD, name, tol());
    sk.add_rectangle(DVec2::new(0.0, 0.0), DVec2::new(5.0, 5.0))
        .unwrap();
    d.add_feature(name, sketch_kind(sk, XY, vec![])).unwrap()
}

fn extrude(d: &mut Document, name: &str, s: FeatureId) -> FeatureId {
    d.add_feature(
        name,
        FeatureKind::Extrude {
            sketch: s,
            profiles: ProfileSel::Index(0),
            height: 2.0,
            taper: 0.0,
            options: None,
        },
    )
    .unwrap()
}

/// Die Deckfläche (Normale +z, oben) des Körpers.
fn top_face(solid: &Solid) -> FaceRef {
    let hi = solid
        .vertices
        .iter()
        .map(|(_, v)| v.point.z)
        .fold(f64::MIN, f64::max);
    let id: Id<Face> = solid
        .faces
        .iter()
        .map(|(f, _)| f)
        .find(|&f| {
            planora_sketch::plane_of_face(solid, f)
                .is_some_and(|fr| fr.z.z > 0.5 && (fr.origin.z - hi).abs() < 1e-9)
        })
        .expect("Deckfläche");
    FaceRef::from_face(solid, id, &tol()).unwrap()
}

/// Skizze auf XY mit der verknüpft projizierten Kante der Länge 10 des Körpers `of`.
fn projecting_sketch(d: &mut Document, name: &str, of: FeatureId) -> FeatureId {
    let s = solid(d, of);
    let sk = Sketch::new(Frame::WORLD, name, tol());
    let linked = ProjectStyle {
        construction: false,
    };
    for (id, e) in s.edges.iter() {
        let Ok(r) = EdgeRef::from_edge(&s, id, &tol()) else {
            continue;
        };
        let mut trial = sk.clone();
        let Ok(c) = trial.add_projected_curve(&e.curve, e.t0, e.t1, linked) else {
            continue;
        };
        if matches!(trial.curve(c).unwrap().kind, CurveKind::Line { .. })
            && (trial.line_length(c).unwrap() - 10.0).abs() < 1e-9
        {
            let copy = EdgeCopy {
                target: CopyTarget::Curve(c),
                piece: 0,
                of: 1,
                source: CopySource::Edge(r),
            };
            return d
                .add_feature(name, sketch_kind(trial, XY, vec![copy]))
                .unwrap();
        }
    }
    panic!("keine Kante der Länge 10");
}

fn ids(d: &Document) -> Vec<FeatureId> {
    d.features().iter().map(|f| f.id).collect()
}

fn versions(d: &Document) -> Vec<(FeatureId, u64)> {
    d.features().iter().map(|f| (f.id, f.version())).collect()
}

/// Das Dokument mit den Features in der Reihenfolge `order` (wie eine alte Datei mit Verstoß).
fn reordered(d: &Document, order: &[FeatureId]) -> Document {
    let mut snap = d.snapshot();
    snap.features = order
        .iter()
        .map(|id| snap.features.iter().find(|f| f.id == *id).unwrap().clone())
        .collect();
    let mut out = d.clone();
    out.restore(snap).unwrap();
    out
}

/// Fünf Quader A–E.
fn five() -> (Document, [FeatureId; 5]) {
    let mut d = Document::new();
    let v = ["A", "B", "C", "D", "E"].map(|n| boxed(&mut d, n, DVec3::ZERO));
    (d, v)
}

#[test]
fn harte_eltern_blockieren() {
    let mut doc = Document::new();
    let sketch = rect_sketch(&mut doc, "Skizze 1");
    let extrude = extrude(&mut doc, "Extrusion 1", sketch);
    assert_eq!(
        doc.check_move(&[extrude], DropTarget::Before(sketch), AUSSEN),
        Err(MoveRefusal::ParentAfter {
            step: extrude,
            parent: sketch
        })
    );
    assert_eq!(
        doc.check_move(&[sketch], DropTarget::End, AUSSEN),
        Err(MoveRefusal::ChildBefore {
            step: sketch,
            child: extrude
        })
    );
    // Meldungen mit Namen.
    assert_eq!(
        MoveRefusal::ParentAfter {
            step: extrude,
            parent: sketch
        }
        .message(&doc),
        "„Extrusion 1“ braucht „Skizze 1“ davor."
    );
    assert_eq!(
        MoveRefusal::ChildBefore {
            step: sketch,
            child: extrude
        }
        .message(&doc),
        "„Extrusion 1“ braucht „Skizze 1“ davor."
    );
}

#[test]
fn schwache_intakte_eltern_blockieren_verlorene_nicht() {
    let mut doc = Document::new();
    let quelle = boxed(&mut doc, "Quader", DVec3::ZERO);
    let anderer = boxed(&mut doc, "Anderer", DVec3::new(50.0, 0.0, 0.0));
    let s = projecting_sketch(&mut doc, "Skizze", quelle);
    // Intakt: Die Projektion darf nicht vor ihre Quelle.
    assert_eq!(
        doc.check_move(&[s], DropTarget::Before(quelle), AUSSEN),
        Err(MoveRefusal::ParentAfter {
            step: s,
            parent: quelle
        })
    );
    assert_eq!(
        doc.check_move(&[quelle], DropTarget::End, AUSSEN),
        Err(MoveRefusal::ChildBefore {
            step: quelle,
            child: s
        })
    );
    // Vor den unbeteiligten Quader darf sie.
    assert_eq!(
        doc.check_move(&[s], DropTarget::Before(anderer), AUSSEN),
        Ok(())
    );
    // Quelle gelöscht: Der Bezug ist verloren, nichts hindert mehr.
    doc.delete(quelle).unwrap();
    assert_eq!(
        doc.check_move(&[s], DropTarget::Before(anderer), AUSSEN),
        Ok(())
    );
    // Quelle schon hinter der Skizze (verloren): hindert ebenfalls nicht.
    let mut doc = Document::new();
    let quelle = boxed(&mut doc, "Quader", DVec3::ZERO);
    let anderer = boxed(&mut doc, "Anderer", DVec3::new(50.0, 0.0, 0.0));
    let s = projecting_sketch(&mut doc, "Skizze", quelle);
    let doc = reordered(&doc, &[s, anderer, quelle]);
    assert_eq!(
        doc.check_move(&[quelle], DropTarget::Before(anderer), AUSSEN),
        Ok(())
    );
    assert_eq!(doc.check_move(&[s], DropTarget::End, AUSSEN), Ok(()));
}

/// Lose Herkunft (Kurve einer anderen Skizze, `CopySource::SketchCurve`) zählt als Elternteil,
/// solange die Quellskizze heute davor steht.
#[test]
fn lose_herkunft_ist_elternteil() {
    let mut doc = Document::new();
    let k1 = rect_sketch(&mut doc, "Skizze 1");
    let q = boxed(&mut doc, "Quader", DVec3::ZERO);
    let (curve, (c, t0, t1)) = {
        let sk = doc.sketch_of(k1).unwrap();
        let curve = sk.curves().next().unwrap().0;
        (curve, sk.curve_world(curve).unwrap())
    };
    let mut sk2 = Sketch::new(Frame::WORLD, "Skizze 2", tol());
    let projected = sk2
        .add_projected_curve(
            &c,
            t0,
            t1,
            ProjectStyle {
                construction: false,
            },
        )
        .unwrap();
    let copy = EdgeCopy::new(projected, CopySource::SketchCurve { sketch: k1, curve });
    let k2 = doc
        .add_feature("Skizze 2", sketch_kind(sk2, XY, vec![copy]))
        .unwrap();
    assert_eq!(
        doc.check_move(&[k2], DropTarget::Before(k1), AUSSEN),
        Err(MoveRefusal::ParentAfter {
            step: k2,
            parent: k1
        })
    );
    assert_eq!(doc.check_move(&[k2], DropTarget::Before(q), AUSSEN), Ok(()));
}

#[test]
fn skizze_auf_flaeche_nicht_hinter_vereinigen() {
    let mut doc = Document::new();
    let a = boxed(&mut doc, "Quader A", DVec3::ZERO);
    let b = boxed(&mut doc, "Quader B", DVec3::new(5.0, 0.0, 0.0));
    let face = top_face(&solid(&doc, a));
    let skizze = doc
        .add_feature(
            "Skizze",
            sketch_kind(
                Sketch::new(Frame::WORLD, "Skizze", tol()),
                SketchPlane::OnFace(face),
                vec![],
            ),
        )
        .unwrap();
    let vereinigen = doc
        .add_feature(
            "Vereinigen",
            FeatureKind::Boolean {
                target: first(a),
                tool: first(b),
                op: BoolOp::Union,
            },
        )
        .unwrap();
    assert_eq!(
        doc.feature(skizze).unwrap().status,
        FeatureStatus::Ok,
        "Skizze auf der Fläche"
    );
    let refusal = MoveRefusal::BodyConsumed {
        reader: skizze,
        consumer: vereinigen,
    };
    assert_eq!(
        doc.check_move(&[skizze], DropTarget::End, AUSSEN),
        Err(refusal.clone())
    );
    // Auch der Verbraucher darf nicht vor den Leser.
    assert_eq!(
        doc.check_move(&[vereinigen], DropTarget::Before(skizze), AUSSEN),
        Err(refusal.clone())
    );
    assert_eq!(
        refusal.message(&doc),
        "„Skizze“ liest einen Körper, den „Vereinigen“ verbraucht."
    );
    // Den unbeteiligten Quader B davor zu schieben ist erlaubt.
    assert_eq!(doc.check_move(&[b], DropTarget::Before(a), AUSSEN), Ok(()));
}

#[test]
fn mehrfachauswahl_landet_zusammenhaengend_in_alter_reihenfolge() {
    let (mut doc, [a, b, c, d, e]) = five();
    // Auswahl in beliebiger Reihenfolge: landet in alter Reihenfolge (b vor d) vor a.
    doc.move_steps(&[d, b], DropTarget::Before(a), AUSSEN)
        .unwrap();
    assert_eq!(ids(&doc), vec![b, d, a, c, e]);
    doc.move_steps(&[a, d], DropTarget::End, AUSSEN).unwrap();
    assert_eq!(ids(&doc), vec![b, c, e, d, a]);
    doc.move_steps(&[e, b], DropTarget::Before(a), AUSSEN)
        .unwrap();
    assert_eq!(ids(&doc), vec![c, d, b, e, a]);
    assert_eq!(doc.marker(), 5, "Marker bleibt am Ende");
}

#[test]
fn ziel_in_auswahl_und_marker_nicht_am_ende() {
    let (mut doc, [a, b, c, _, _]) = five();
    assert_eq!(
        doc.check_move(&[a, b], DropTarget::Before(b), AUSSEN),
        Err(MoveRefusal::TargetInSelection)
    );
    doc.set_marker(3).unwrap();
    assert_eq!(
        doc.check_move(&[c], DropTarget::Before(a), AUSSEN),
        Err(MoveRefusal::MarkerNotAtEnd)
    );
    // Der Marker geht allen anderen Gründen vor.
    assert_eq!(
        doc.check_move(&[], DropTarget::Before(FeatureId(999)), AUSSEN),
        Err(MoveRefusal::MarkerNotAtEnd)
    );
    assert_eq!(
        doc.move_steps(&[c], DropTarget::Before(a), AUSSEN)
            .unwrap_err(),
        FeatureError::MoveRefused(MoveRefusal::MarkerNotAtEnd)
    );
    assert_eq!(
        MoveRefusal::MarkerNotAtEnd.message(&doc),
        "Zum Umordnen zuerst ans Ende der Zeitleiste springen."
    );
    assert_eq!(
        MoveRefusal::TargetInSelection.message(&doc),
        "Das Ziel liegt in der Auswahl."
    );
    assert_eq!(
        MoveRefusal::NestedGroup.message(&doc),
        "Gruppen lassen sich nicht verschachteln."
    );
}

#[test]
fn unsaubere_ids_werden_abgelehnt() {
    let (doc, [a, b, _, _, _]) = five();
    let unknown = Err(MoveRefusal::Unknown);
    assert_eq!(doc.check_move(&[], DropTarget::End, AUSSEN), unknown);
    assert_eq!(doc.check_move(&[a, a], DropTarget::End, AUSSEN), unknown);
    assert_eq!(
        doc.check_move(&[FeatureId(999)], DropTarget::End, AUSSEN),
        unknown
    );
    assert_eq!(
        doc.check_move(&[a], DropTarget::Before(FeatureId(999)), AUSSEN),
        unknown
    );
    // Ohne Gruppen im Dokument ist jede Gruppe unbekannt.
    assert_eq!(
        doc.check_move(
            &[a],
            DropTarget::Before(b),
            DropGroup::Into(TimelineGroupId(1))
        ),
        unknown
    );
    assert!(!MoveRefusal::Unknown.message(&doc).is_empty());
}

#[test]
fn ablehnung_aendert_nichts() {
    let mut doc = Document::new();
    let sketch = rect_sketch(&mut doc, "Skizze 1");
    let extrude = extrude(&mut doc, "Extrusion 1", sketch);
    let (e, m, v) = (doc.edit_count(), doc.model_edit_count(), versions(&doc));
    let runs = recompute_runs();
    assert_eq!(
        doc.move_steps(&[extrude], DropTarget::Before(sketch), AUSSEN)
            .unwrap_err(),
        FeatureError::MoveRefused(MoveRefusal::ParentAfter {
            step: extrude,
            parent: sketch
        })
    );
    assert_eq!(
        (doc.edit_count(), doc.model_edit_count(), versions(&doc)),
        (e, m, v)
    );
    assert_eq!(recompute_runs(), runs, "keine Neuberechnung");
}

/// Skizze auf der Deckfläche des Körpers `of` (liest ihn).
fn face_sketch(d: &mut Document, name: &str, of: FeatureId) -> FeatureId {
    let face = top_face(&solid(d, of));
    d.add_feature(
        name,
        sketch_kind(
            Sketch::new(Frame::WORLD, name, tol()),
            SketchPlane::OnFace(face),
            vec![],
        ),
    )
    .unwrap()
}

fn union(d: &mut Document, name: &str, target: FeatureId, tool: FeatureId) -> FeatureId {
    d.add_feature(
        name,
        FeatureKind::Boolean {
            target: first(target),
            tool: first(tool),
            op: BoolOp::Union,
        },
    )
    .unwrap()
}

/// Ein bestehender Verstoß wie in einem Fehlerzustand: Quader A und B, Vereinigen (unterdrückt,
/// verbraucht A trotzdem), dahinter eine Skizze auf A, zuletzt ein Quader C.
fn broken() -> (Document, [FeatureId; 5]) {
    let mut d = Document::new();
    let a = boxed(&mut d, "Quader A", DVec3::ZERO);
    let b = boxed(&mut d, "Quader B", DVec3::new(5.0, 0.0, 0.0));
    let u = union(&mut d, "Vereinigen", a, b);
    d.set_suppressed(u, true).unwrap();
    let s = face_sketch(&mut d, "Skizze", a);
    assert_eq!(d.feature(s).unwrap().status, FeatureStatus::Ok);
    let c = boxed(&mut d, "Quader C", DVec3::new(50.0, 0.0, 0.0));
    (d, [a, b, u, s, c])
}

#[test]
fn bestehender_verstoss_blockiert_unbeteiligtes_verschieben_nicht() {
    let (mut doc, [a, b, u, s, c]) = broken();
    assert_eq!(
        doc.order_violations(&ids(&doc)),
        BTreeSet::from([Violation::Body {
            reader: s,
            consumer: u
        }])
    );
    assert_eq!(doc.check_move(&[c], DropTarget::Before(a), AUSSEN), Ok(()));
    doc.move_steps(&[c], DropTarget::Before(a), AUSSEN).unwrap();
    assert_eq!(ids(&doc), vec![c, a, b, u, s]);
}

#[test]
fn verschieben_das_einen_verstoss_behebt_ist_erlaubt() {
    let (mut doc, [a, b, u, s, c]) = broken();
    assert_eq!(doc.order_violations(&ids(&doc)).len(), 1);
    assert_eq!(doc.check_move(&[u], DropTarget::End, AUSSEN), Ok(()));
    doc.move_steps(&[u], DropTarget::End, AUSSEN).unwrap();
    assert_eq!(ids(&doc), vec![a, b, s, c, u]);
    assert!(doc.order_violations(&ids(&doc)).is_empty());
}

#[test]
fn verringern_und_neu_erzeugen_wird_abgelehnt_meldung_nennt_den_neuen() {
    let mut doc = Document::new();
    let k = rect_sketch(&mut doc, "Skizze K");
    let a = boxed(&mut doc, "Quader A", DVec3::ZERO);
    let b = boxed(&mut doc, "Quader B", DVec3::new(5.0, 0.0, 0.0));
    let u = union(&mut doc, "Vereinigen", a, b);
    doc.set_suppressed(u, true).unwrap();
    let s1 = face_sketch(&mut doc, "Skizze 1", a);
    let s2 = face_sketch(&mut doc, "Skizze 2", a);
    let e = extrude(&mut doc, "Extrusion", k);
    // Zwei bestehende Verstöße: beide Skizzen lesen A, das Vereinigen davor verbraucht.
    assert_eq!(doc.order_violations(&ids(&doc)).len(), 2);
    // [k, u] ans Ende: behebt beide, erzeugt aber „Extrusion vor Skizze K“.
    let nachher = [a, b, s1, s2, e, k, u];
    assert_eq!(
        doc.order_violations(&nachher),
        BTreeSet::from([Violation::Parent { step: e, parent: k }])
    );
    let refusal = doc
        .check_move(&[u, k], DropTarget::End, AUSSEN)
        .unwrap_err();
    assert_eq!(refusal, MoveRefusal::ChildBefore { step: k, child: e });
    assert_eq!(
        refusal.message(&doc),
        "„Extrusion“ braucht „Skizze K“ davor."
    );
}

#[test]
fn move_steps_zaehlt_einmal_und_verwendet_unbeteiligte_wieder() {
    let (mut doc, [a, b, c, _, _]) = five();
    let (m, e, v) = (doc.model_edit_count(), doc.edit_count(), versions(&doc));
    let runs = recompute_runs();
    let r = doc.move_steps(&[c], DropTarget::Before(b), AUSSEN).unwrap();
    assert!(r.reused.contains(&a), "{r:?}");
    assert!(r.computed.is_empty(), "nichts neu zu rechnen: {r:?}");
    assert_eq!(doc.model_edit_count(), m + 1);
    assert_eq!(doc.edit_count(), e + 1);
    assert_eq!(recompute_runs(), runs + 1, "rechnet einmal");
    // Versionen der Schritte bleiben (nur die Reihenfolge ist neu).
    let mut vor = v.clone();
    let mut nach = versions(&doc);
    vor.sort();
    nach.sort();
    assert_eq!(vor, nach);
}

#[test]
fn rueckgaengig_ist_voller_weg() {
    let (mut doc, [a, b, c, d, e]) = five();
    let before = doc.snapshot();
    doc.move_steps(&[a], DropTarget::End, AUSSEN).unwrap();
    assert_eq!(ids(&doc), vec![b, c, d, e, a]);
    assert_eq!(doc.restore(before).unwrap(), RestoreKind::Full);
    assert_eq!(ids(&doc), vec![a, b, c, d, e]);
}

#[test]
fn koerpernamen_und_stuecklistenschluessel_bleiben() {
    let mut doc = Document::new();
    let a = boxed(&mut doc, "Quader A", DVec3::ZERO);
    let b = boxed(&mut doc, "Quader B", DVec3::new(50.0, 0.0, 0.0));
    let m = doc
        .add_feature(
            "Verschieben",
            FeatureKind::Move {
                body: first(b),
                delta: DVec3::Z,
            },
        )
        .unwrap();
    let names = |d: &Document| -> BTreeSet<(FeatureId, String)> {
        d.visible_bodies()
            .iter()
            .map(|v| (v.body.feature, d.body_display_name(v.body).unwrap()))
            .collect()
    };
    let keys = |d: &Document| -> BTreeSet<(String, Vec<planora_drawing::BodyKey>)> {
        d.parts_rows()
            .into_iter()
            .map(|r| (r.name, r.keys))
            .collect()
    };
    let (n, k) = (names(&doc), keys(&doc));
    assert_eq!(doc.parts_rows()[0].name, "Quader A");
    doc.move_steps(&[a], DropTarget::End, AUSSEN).unwrap();
    assert_eq!(ids(&doc), vec![b, m, a]);
    assert_eq!(names(&doc), n);
    assert_eq!(keys(&doc), k);
    // Die Reihenfolge der Zeilen folgt der Zeitleiste.
    assert_eq!(doc.parts_rows()[0].name, "Quader B");
}

#[test]
fn no_change_ist_ok_ohne_zaehler() {
    let (mut doc, [a, b, c, _, e]) = five();
    assert_eq!(
        doc.check_move(&[b], DropTarget::Before(c), AUSSEN),
        Err(MoveRefusal::NoChange)
    );
    assert_eq!(
        doc.check_move(&[e], DropTarget::End, AUSSEN),
        Err(MoveRefusal::NoChange)
    );
    assert_eq!(
        doc.check_move(&[a, b], DropTarget::Before(c), AUSSEN),
        Err(MoveRefusal::NoChange)
    );
    let (ec, m) = (doc.edit_count(), doc.model_edit_count());
    let runs = recompute_runs();
    let r = doc.move_steps(&[b], DropTarget::Before(c), AUSSEN).unwrap();
    assert!(r.computed.is_empty() && r.reused.is_empty());
    assert_eq!((doc.edit_count(), doc.model_edit_count()), (ec, m));
    assert_eq!(recompute_runs(), runs);
}

// --- Plug-in-Körper: keine Abhängigkeiten, als Körper aber wie jeder andere -------------------

fn plugin_body(recipe: NewRecipe) -> NewPluginBody {
    NewPluginBody {
        recipe,
        color: None,
        folder: None,
        note: None,
        params: Arc::from(&b"{}"[..]),
        probe: None,
    }
}

fn plugin_insert(d: &mut Document, name: &str, body: NewPluginBody) -> FeatureId {
    let id = FeatureId(d.next_id());
    d.apply_plugin_bodies(
        "a",
        "Alpha",
        vec![PluginBodyOp::Insert {
            id,
            name: name.into(),
            body,
        }],
    )
    .unwrap();
    id
}

#[test]
fn plugin_koerper_mit_und_ohne_netz() {
    let mut doc = Document::new();
    let q = boxed(&mut doc, "Quader", DVec3::ZERO);
    let square = ProfileLoop::polygon(&[
        DVec2::new(0.0, 0.0),
        DVec2::new(4.0, 0.0),
        DVec2::new(4.0, 4.0),
        DVec2::new(0.0, 4.0),
    ])
    .unwrap();
    let p = plugin_insert(
        &mut doc,
        "Platte",
        plugin_body(NewRecipe::Extrude {
            frame: Frame::WORLD,
            profile: Profile {
                outer: square,
                holes: vec![],
            },
            depth: 3.0,
            direction: ExtrudeDirection::OneSide,
        }),
    );
    let netz = plugin_insert(
        &mut doc,
        "Netz",
        plugin_body(NewRecipe::Mesh {
            mesh: Arc::new(ExchangeMesh {
                positions: vec![
                    [0.0, 0.0, 0.0],
                    [10.0, 0.0, 0.0],
                    [0.0, 10.0, 0.0],
                    [0.0, 0.0, 10.0],
                ],
                indices: vec![0, 2, 1, 0, 1, 3, 0, 3, 2, 1, 2, 3],
            }),
            rotation: DQuat::IDENTITY,
            offset: DVec3::ZERO,
        }),
    );
    let u = doc
        .add_feature(
            "Vereinigen",
            FeatureKind::Boolean {
                target: first(q),
                tool: first(p),
                op: BoolOp::Union,
            },
        )
        .unwrap();
    assert_eq!(doc.feature(u).unwrap().status, FeatureStatus::Ok);
    // Ohne eigene Eltern: Plug-in-Körper und Netz dürfen ganz nach vorn.
    assert_eq!(doc.check_move(&[p], DropTarget::Before(q), AUSSEN), Ok(()));
    assert_eq!(
        doc.check_move(&[netz], DropTarget::Before(q), AUSSEN),
        Ok(())
    );
    // Ein Netz liefert keinen Kernel-Körper und verbraucht keinen: darf auch ans Ende.
    assert_eq!(doc.check_move(&[netz], DropTarget::End, AUSSEN), Ok(()));
    doc.move_steps(&[netz], DropTarget::Before(q), AUSSEN)
        .unwrap();
    assert_eq!(doc.check_move(&[netz], DropTarget::End, AUSSEN), Ok(()));
    // Als Eltern zählen sie wie jeder Körper: Vereinigen nicht vor den Plug-in-Körper.
    assert_eq!(
        doc.check_move(&[u], DropTarget::Before(p), AUSSEN),
        Err(MoveRefusal::ParentAfter { step: u, parent: p })
    );
    assert_eq!(
        doc.check_move(&[p], DropTarget::End, AUSSEN),
        Err(MoveRefusal::ChildBefore { step: p, child: u })
    );
    doc.move_steps(&[p], DropTarget::Before(q), AUSSEN).unwrap();
    assert_eq!(ids(&doc), vec![netz, p, q, u]);
    assert_eq!(doc.feature(u).unwrap().status, FeatureStatus::Ok);
}

// --- Fix-Runde 1: Regel 3 folgt nur der Körperlinie (consumed_bodies) -------------------------

/// Skizze auf der Deckfläche von `of` mit einem Rechteck (Profil 0).
fn face_rect_sketch(d: &mut Document, name: &str, of: FeatureId) -> FeatureId {
    let face = top_face(&solid(d, of));
    let mut sk = Sketch::new(Frame::WORLD, name, tol());
    sk.add_rectangle(DVec2::new(1.0, 1.0), DVec2::new(4.0, 4.0))
        .unwrap();
    d.add_feature(name, sketch_kind(sk, SketchPlane::OnFace(face), vec![]))
        .unwrap()
}

/// Verrunden (Radius 0,5) an der ersten Kante von `of`, die sich runden lässt.
fn fillet_any(d: &mut Document, name: &str, of: FeatureId) -> FeatureId {
    let s = solid(d, of);
    for (id, _) in s.edges.iter() {
        let Ok(edge) = EdgeRef::from_edge(&s, id, &tol()) else {
            continue;
        };
        let v = d
            .add_feature(
                name,
                FeatureKind::Verrunden {
                    body: first(of),
                    edges: vec![edge],
                    art: BlendArt::Rundung { radius: 0.5 },
                    tangentenkette: false,
                },
            )
            .unwrap();
        if d.feature(v).unwrap().status == FeatureStatus::Ok {
            return v;
        }
        d.delete(v).unwrap();
    }
    panic!("keine rundbare Kante");
}

/// Quader Q, S1 auf Q, E2 aus S1 (neuer Körper), S2 auf Q, Verrunden V an E2: S2 liest nur Q,
/// nicht E2 (E2 hängt über die Skizze S1 an Q, ist aber ein eigener Körper).
#[test]
fn flaechenleser_liest_nur_die_eigene_koerperlinie() {
    let mut doc = Document::new();
    let q = boxed(&mut doc, "Quader", DVec3::ZERO);
    let s1 = face_rect_sketch(&mut doc, "Skizze 1", q);
    let e2 = extrude(&mut doc, "Extrusion 2", s1);
    assert_eq!(doc.feature(e2).unwrap().status, FeatureStatus::Ok);
    let s2 = face_sketch(&mut doc, "Skizze 2", q);
    let v = fillet_any(&mut doc, "Verrunden", e2);
    assert_eq!(doc.check_move(&[v], DropTarget::Before(s2), AUSSEN), Ok(()));
    assert_eq!(doc.check_move(&[s2], DropTarget::End, AUSSEN), Ok(()));
}

/// Gegentest: S2 liegt wirklich auf E2; dann darf weder V vor S2 noch S2 ans Ende.
#[test]
fn flaechenleser_auf_dem_verrundeten_koerper_wird_abgelehnt() {
    let mut doc = Document::new();
    let q = boxed(&mut doc, "Quader", DVec3::ZERO);
    let s1 = face_rect_sketch(&mut doc, "Skizze 1", q);
    let e2 = extrude(&mut doc, "Extrusion 2", s1);
    let s2 = face_sketch(&mut doc, "Skizze 2", e2);
    assert_eq!(doc.feature(s2).unwrap().status, FeatureStatus::Ok);
    let v = fillet_any(&mut doc, "Verrunden", e2);
    let refusal = Err(MoveRefusal::BodyConsumed {
        reader: s2,
        consumer: v,
    });
    assert_eq!(
        doc.check_move(&[v], DropTarget::Before(s2), AUSSEN),
        refusal
    );
    assert_eq!(doc.check_move(&[s2], DropTarget::End, AUSSEN), refusal);
}

/// Task 9: `move_check` baut die Fakten einmal je Zug; `MoveCheck::check` liefert dasselbe wie
/// `check_move`, für erlaubte, verbotene und unveränderte Ziele.
#[test]
fn move_check_stimmt_mit_check_move_ueberein() {
    let mut doc = Document::new();
    let sketch = rect_sketch(&mut doc, "Skizze 1");
    let extrude = extrude(&mut doc, "Extrusion 1", sketch);
    let box1 = boxed(&mut doc, "Quader 1", DVec3::ZERO);
    let check = doc.move_check();
    let fall = [
        (vec![extrude], DropTarget::Before(sketch)),
        (vec![sketch], DropTarget::End),
        (vec![box1], DropTarget::Before(sketch)),
        (vec![box1], DropTarget::End),
        (vec![sketch, extrude], DropTarget::End),
        (vec![box1], DropTarget::Before(box1)),
    ];
    for (ids, to) in fall {
        assert_eq!(
            check.check(&doc, &ids, to, AUSSEN),
            doc.check_move(&ids, to, AUSSEN),
            "{ids:?} -> {to:?}"
        );
    }
}

/// 250 Quader, je gefolgt von einem Verschieben seines Körpers: 500 Schritte, dazwischen Eltern
/// (Task 14).
fn zeitleiste_mit_500_schritten() -> (Document, Vec<FeatureId>, Vec<FeatureId>) {
    let mut doc = Document::new();
    let (mut boxen, mut moves) = (vec![], vec![]);
    for i in 0..250 {
        let b = boxed(
            &mut doc,
            &format!("Quader {i}"),
            DVec3::new(i as f64 * 20.0, 0.0, 0.0),
        );
        let m = doc
            .add_feature(
                format!("Verschieben {i}"),
                FeatureKind::Move {
                    body: first(b),
                    delta: DVec3::Z,
                },
            )
            .unwrap();
        boxen.push(b);
        moves.push(m);
    }
    assert_eq!(doc.features().len(), 500);
    (doc, boxen, moves)
}

/// Task 14, Messung: `check_move` bei 500 Features < 10 ms (Median aus 21 Läufen, Release),
/// erlaubt wie abgelehnt, und `move_check` baut die Fakten einmal (Ziehen: je Lücke nur noch
/// `MoveCheck::check`).
#[test]
#[ignore = "Messung, im Release-Build mit --ignored --nocapture"]
fn check_move_bei_500_features() {
    fn median_ms(mut f: impl FnMut()) -> f64 {
        let mut v: Vec<f64> = (0..21)
            .map(|_| {
                let t = std::time::Instant::now();
                f();
                t.elapsed().as_secs_f64() * 1000.0
            })
            .collect();
        v.sort_by(|a, b| a.partial_cmp(b).unwrap());
        v[v.len() / 2]
    }
    let (doc, boxen, moves) = zeitleiste_mit_500_schritten();
    // Erlaubt: ein Verschieben weiter nach hinten (sein Quader bleibt davor).
    let (erlaubt_ids, erlaubt_ziel) = (vec![moves[100]], DropTarget::Before(moves[200]));
    assert_eq!(doc.check_move(&erlaubt_ids, erlaubt_ziel, AUSSEN), Ok(()));
    // Abgelehnt: der Quader hinter sein Verschieben (Eltern vor Kind).
    let (abgelehnt_ids, abgelehnt_ziel) = (vec![boxen[100]], DropTarget::Before(moves[200]));
    assert!(
        doc.check_move(&abgelehnt_ids, abgelehnt_ziel, AUSSEN)
            .is_err()
    );
    let erlaubt = median_ms(|| {
        let _ = doc.check_move(&erlaubt_ids, erlaubt_ziel, AUSSEN);
    });
    let abgelehnt = median_ms(|| {
        let _ = doc.check_move(&abgelehnt_ids, abgelehnt_ziel, AUSSEN);
    });
    let fakten = median_ms(|| {
        let _ = doc.move_check();
    });
    let check = doc.move_check();
    let je_luecke = median_ms(|| {
        let _ = check.check(&doc, &erlaubt_ids, erlaubt_ziel, AUSSEN);
    });
    println!(
        "check_move (500 Features): erlaubt {erlaubt:.3} ms, abgelehnt {abgelehnt:.3} ms; \
         move_check {fakten:.3} ms, je Lücke {je_luecke:.3} ms; Grenze < 10 ms"
    );
    assert!(erlaubt < 10.0, "erlaubt: {erlaubt} ms");
    assert!(abgelehnt < 10.0, "abgelehnt: {abgelehnt} ms");
    assert!(fakten < 10.0, "move_check: {fakten} ms");
    assert!(je_luecke < 10.0, "je Lücke: {je_luecke} ms");
}

// --- Gesamtprüfung I2: erlaubtes Umordnen eines gemischten Dokuments, dann Neuberechnung ------

/// Schritte mit Fehler oder übersprungen (rot in der Leiste).
fn red(d: &Document) -> BTreeSet<FeatureId> {
    d.features()
        .iter()
        .filter(|f| {
            matches!(
                f.status,
                FeatureStatus::Error(_) | FeatureStatus::Skipped(_)
            )
        })
        .map(|f| f.id)
        .collect()
}

/// Schritte mit Warnung (etwa ein verlorener Flächen- oder Kantenbezug: ein Leser hinter dem
/// Verbraucher seines Körpers, Regel 3).
fn warned(d: &Document) -> BTreeSet<FeatureId> {
    d.features()
        .iter()
        .filter(|f| f.warning().is_some())
        .map(|f| f.id)
        .collect()
}

/// Gemischtes Dokument: Skizze, Extrusion, Quader, Ebene an der Quaderfläche, Leinwand auf der
/// Extrusion, Projektion einer Quaderkante, Skizze auf dem Quader, Vereinigen, Verrunden.
fn gemischt() -> Document {
    let mut d = Document::new();
    let s1 = rect_sketch(&mut d, "Skizze 1");
    let e1 = extrude(&mut d, "Extrusion 1", s1);
    let q = boxed(&mut d, "Quader", DVec3::new(3.0, 0.0, 0.0));
    let top_q = top_face(&solid(&d, q));
    d.add_feature(
        "Ebene 1",
        FeatureKind::Plane(planes::PlaneFeature {
            def: planes::PlaneDef::Offset {
                base: planes::PlaneBase::Face(top_q),
                distance: 3.0,
            },
        }),
    )
    .unwrap();
    let img = d.add_image(CanvasImage {
        bytes: Arc::from(&b"bild"[..]),
        format: planora_exchange::ImageFormat::Png,
        width: 20,
        height: 10,
        hash: 1,
    });
    let top_e = top_face(&solid(&d, e1));
    d.add_feature(
        "Leinwand 1",
        FeatureKind::Canvas(CanvasFeature::new(img, CanvasBase::Face(top_e))),
    )
    .unwrap();
    projecting_sketch(&mut d, "Projektion", q);
    face_rect_sketch(&mut d, "Skizze 2", q);
    let u = union(&mut d, "Vereinigen", e1, q);
    fillet_any(&mut d, "Verrunden", u);
    d
}

/// Jedes von `check_move` erlaubte Umordnen eines gemischten Dokuments rechnet ohne neuen
/// Fehler und ohne neue Warnung (verlorener Bezug), hält die Invarianten und Regel 3 (keine Verstöße in der neuen Reihenfolge), auch nach
/// einer vollen Neuberechnung aus dem Bild; Rückgängig (Bild von vorher) stellt alles her.
#[test]
fn erlaubtes_umordnen_rechnet_ohne_neuen_fehler() {
    let doc = gemischt();
    doc.check_invariants().unwrap();
    assert!(red(&doc).is_empty(), "{:?}", doc.features());
    assert!(warned(&doc).is_empty(), "{:?}", doc.features());
    assert!(doc.order_violations(&ids(&doc)).is_empty());
    let all = ids(&doc);
    // Regel 3 unabhängig von `order_violations` nachgerechnet: Die Leser von Extrusion und Quader
    // (Leinwand, Ebene, Projektion, Skizze 2) stehen vor dem Vereinigen, das beide verbraucht.
    let named = |n: &str| doc.features().iter().find(|f| f.name == n).unwrap().id;
    let vereinigen = named("Vereinigen");
    let leser = ["Ebene 1", "Leinwand 1", "Projektion", "Skizze 2"].map(named);
    let regel_3 = |order: &[FeatureId]| {
        let at = |id: FeatureId| order.iter().position(|&x| x == id).unwrap();
        leser.iter().all(|&r| at(r) < at(vereinigen))
    };
    assert!(regel_3(&all));
    let mut targets: Vec<DropTarget> = all.iter().map(|&x| DropTarget::Before(x)).collect();
    targets.push(DropTarget::End);
    let (mut allowed, mut refused) = (0, 0);
    for &step in &all {
        for &to in &targets {
            if doc.check_move(&[step], to, AUSSEN).is_err() {
                refused += 1;
                continue;
            }
            let mut moved = doc.clone();
            moved.move_steps(&[step], to, AUSSEN).unwrap();
            let order = ids(&moved);
            if order == all {
                continue;
            }
            allowed += 1;
            let what = format!("{step:?} nach {to:?}: {order:?}");
            moved
                .check_invariants()
                .unwrap_or_else(|e| panic!("{what}: {e}"));
            assert!(red(&moved).is_empty(), "{what}: {:?}", moved.features());
            assert!(warned(&moved).is_empty(), "{what}: {:?}", warned(&moved));
            assert!(moved.order_violations(&order).is_empty(), "{what}");
            assert!(regel_3(&order), "{what}: Leser hinter dem Vereinigen");
            // Volle Neuberechnung aus dem Bild (ohne wiederverwendete Ergebnisse).
            let full = Document::from_snapshot(moved.snapshot(), 0.05).unwrap();
            full.check_invariants().unwrap();
            assert!(
                red(&full).is_empty(),
                "{what} (voll): {:?}",
                full.features()
            );
            assert!(
                warned(&full).is_empty(),
                "{what} (voll): {:?}",
                warned(&full)
            );
            assert!(full.order_violations(&order).is_empty(), "{what} (voll)");
            // Rückgängig: das Bild von vorher.
            moved.restore(doc.snapshot()).unwrap();
            assert_eq!(ids(&moved), all, "{what}");
            assert!(red(&moved).is_empty(), "{what} (zurück)");
        }
    }
    // Der Test prüft wirklich etwas: Es gibt erlaubte und verbotene Ziele.
    assert!(allowed >= 10, "erlaubt: {allowed}");
    assert!(refused >= 10, "verboten: {refused}");
}
