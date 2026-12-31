//! Operation und beteiligte Körper des Drehens (TP 5b, Task 6, Spec §6 und §6.1): Verbinden,
//! Ausschneiden, Schnittmenge, Neuer Körper, feste und automatische Beteiligte, Kennung der
//! Ergebnisse, Zeitleiste und spätere Bezüge. Die Regeln sind dieselben wie bei der Extrusion.
//!
//! Stab = Quader x 0..100, y −10..10, z −10..10; Scheibe = Drehung des Rechtecks x 40..50,
//! y 0..20 (Skizze auf XY) um die x-Achse = Zylinder r 20, x 40..50.

use planora_feature::*;
use planora_i18n::tr;
use planora_kernel::blend::topo::{edge_uses, face_name};
use planora_kernel::{BoolOp, Edge, Id, Solid};
use planora_math::{DVec2, DVec3, Tolerance};
use planora_mesh::{TessellationOptions, mass_properties, tessellate};
use planora_sketch::CurveId;
use planora_sketch::model::Sketch;

const PI: f64 = std::f64::consts::PI;

fn volume(s: &Solid) -> f64 {
    let options = TessellationOptions {
        chord_tolerance: 1e-3,
    };
    mass_properties(&tessellate(s, &options).unwrap()).volume
}

fn assert_volume(s: &Solid, expected: f64) {
    let v = volume(s);
    assert!(
        (v - expected).abs() <= 1e-3 * expected.max(1.0),
        "Volumen {v} statt {expected}"
    );
}

fn body(feature: FeatureId, index: usize) -> BodyRef {
    BodyRef { feature, index }
}

fn status(d: &Document, id: FeatureId) -> FeatureStatus {
    d.feature(id).unwrap().status.clone()
}

fn visible(d: &Document) -> Vec<BodyRef> {
    d.visible_bodies().into_iter().map(|v| v.body).collect()
}

fn quader(d: &mut Document, name: &str, size: DVec3, origin: DVec3) -> FeatureId {
    d.add_feature(name, FeatureKind::Box { size, origin })
        .unwrap()
}

/// Der Stab x 0..100, y −10..10, z −10..10.
fn stab(d: &mut Document) -> FeatureId {
    quader(
        d,
        "Stab",
        DVec3::new(100.0, 20.0, 20.0),
        DVec3::new(0.0, -10.0, -10.0),
    )
}

/// Skizze auf `plane` mit der Achse (0,0)–(`axis_to`) als Konstruktionslinie und einem Rechteck
/// `(u0, v0)–(u1, v1)`; liefert Skizzen-Feature, Profil und Achse.
fn skizze(
    d: &mut Document,
    plane: StandardPlane,
    axis_to: (f64, f64),
    rect: (f64, f64, f64, f64),
) -> (FeatureId, Vec<planora_sketch::ProfileRef>, CurveId) {
    let mut sk = Sketch::new(plane.frame(), "Skizze", Tolerance::default());
    let (p, q) = (
        sk.add_point(0.0, 0.0).unwrap(),
        sk.add_point(axis_to.0, axis_to.1).unwrap(),
    );
    let axis = sk.add_line(p, q).unwrap();
    sk.set_construction(axis, true).unwrap();
    sk.add_rectangle(DVec2::new(rect.0, rect.1), DVec2::new(rect.2, rect.3))
        .unwrap();
    let refs = sk.profiles().refs;
    let s = d
        .add_feature(
            "Skizze 1",
            FeatureKind::Sketch(SketchFeature {
                sketch: sk,
                plane: SketchPlane::Standard(plane),
                copies: vec![],
                formulas: Default::default(),
                text_formulas: Default::default(),
            }),
        )
        .unwrap();
    (s, refs, axis)
}

/// Die Scheibe: Rechteck x `x0`..`x1`, y 0..20 um die x-Achse.
fn scheibe_skizze(
    d: &mut Document,
    x0: f64,
    x1: f64,
) -> (FeatureId, Vec<planora_sketch::ProfileRef>, CurveId) {
    skizze(d, StandardPlane::XY, (300.0, 0.0), (x0, 0.0, x1, 20.0))
}

fn revolve_kind(
    s: FeatureId,
    refs: Vec<planora_sketch::ProfileRef>,
    axis: CurveId,
    op: BodyOp,
    participants: Participants,
) -> FeatureKind {
    FeatureKind::Revolve {
        sketch: s,
        profiles: ProfileSel::Refs(refs),
        axis,
        options: Some(Box::new(RevolveOptions {
            op,
            participants,
            ..Default::default()
        })),
    }
}

fn drehung(
    d: &mut Document,
    s: FeatureId,
    refs: Vec<planora_sketch::ProfileRef>,
    axis: CurveId,
    op: BodyOp,
    participants: Participants,
) -> FeatureId {
    d.add_feature("Drehen 1", revolve_kind(s, refs, axis, op, participants))
        .unwrap()
}

fn assert_error_contains(d: &Document, id: FeatureId, text: &str) {
    match status(d, id) {
        FeatureStatus::Error(m) => assert!(m.contains(text), "{m}"),
        s => panic!("{s:?}"),
    }
}

#[test]
fn join_disc_with_bar_gives_one_body_keeping_the_first_key() {
    let mut d = Document::new();
    let bar = stab(&mut d);
    let (s, refs, axis) = scheibe_skizze(&mut d, 40.0, 50.0);
    let e = drehung(
        &mut d,
        s,
        refs,
        axis,
        BodyOp::Join,
        Participants::Fixed(vec![body(bar, 0)]),
    );
    assert_eq!(status(&d, e), FeatureStatus::Ok);
    assert_eq!(visible(&d), vec![body(e, 0)]);
    // Stab + Scheibe − Überlappung (Stabquerschnitt 20 × 20 über 10 Länge).
    assert_volume(d.body(body(e, 0)).unwrap(), 40000.0 + 4000.0 * PI - 4000.0);
    assert_eq!(d.body_key(body(e, 0)), d.body_key(body(bar, 0)));
    assert_eq!(d.body_display_name(body(e, 0)).unwrap(), "Stab");
    assert_eq!(d.consumed_by(e), vec![body(bar, 0)]);
    d.check_invariants().unwrap();
}

#[test]
fn cut_groove_keeps_name_and_key_of_the_target() {
    let mut d = Document::new();
    let zyl = d
        .add_feature(
            "Zylinder 1",
            FeatureKind::Cylinder {
                radius: 15.0,
                height: 100.0,
                origin: DVec3::ZERO,
            },
        )
        .unwrap();
    // Skizze auf XZ (u = x, v = z): Ring r 12..20, z 40..50 um die z-Achse.
    let (s, refs, axis) = skizze(
        &mut d,
        StandardPlane::XZ,
        (0.0, 100.0),
        (12.0, 40.0, 20.0, 50.0),
    );
    let e = drehung(
        &mut d,
        s,
        refs,
        axis,
        BodyOp::Cut,
        Participants::Fixed(vec![body(zyl, 0)]),
    );
    assert_eq!(status(&d, e), FeatureStatus::Ok);
    assert_eq!(visible(&d), vec![body(e, 0)]);
    assert_volume(d.body(body(e, 0)).unwrap(), 22500.0 * PI - 810.0 * PI);
    assert_eq!(d.body_key(body(e, 0)), d.body_key(body(zyl, 0)));
    assert_eq!(d.naming_origin(body(e, 0)), body(zyl, 0));
    assert_eq!(d.body_display_name(body(e, 0)).unwrap(), "Zylinder 1");
    assert!(d.feature(e).unwrap().warning().is_none());
    d.check_invariants().unwrap();
}

/// Ausschneiden mit der Scheibe trennt den Stab; das größte Stück behält Platz und Kennung.
fn cut_bar() -> (Document, FeatureId, FeatureId) {
    let mut d = Document::new();
    let bar = stab(&mut d);
    let (s, refs, axis) = scheibe_skizze(&mut d, 40.0, 50.0);
    let e = drehung(
        &mut d,
        s,
        refs,
        axis,
        BodyOp::Cut,
        Participants::Fixed(vec![body(bar, 0)]),
    );
    (d, bar, e)
}

#[test]
fn cut_through_a_bar_gives_two_bodies_largest_keeps_key() {
    let (d, bar, e) = cut_bar();
    assert_eq!(status(&d, e), FeatureStatus::Ok);
    assert_eq!(visible(&d), vec![body(e, 0), body(e, 1)]);
    assert_volume(d.body(body(e, 0)).unwrap(), 20000.0);
    assert_volume(d.body(body(e, 1)).unwrap(), 16000.0);
    assert_eq!(d.body_key(body(e, 0)), d.body_key(body(bar, 0)));
    let k1 = d.body_key(body(e, 1));
    assert_eq!(k1.feature, e.0);
    assert_ne!(k1, d.body_key(body(bar, 0)));
    for i in 0..2 {
        assert_eq!(d.body(body(e, i)).unwrap().shells.len(), 1);
    }
    d.check_invariants().unwrap();
}

#[test]
fn intersect_keeps_the_common_part() {
    let mut d = Document::new();
    let bar = stab(&mut d);
    let (s, refs, axis) = scheibe_skizze(&mut d, 40.0, 50.0);
    let e = drehung(
        &mut d,
        s,
        refs,
        axis,
        BodyOp::Intersect,
        Participants::Fixed(vec![body(bar, 0)]),
    );
    assert_eq!(status(&d, e), FeatureStatus::Ok);
    assert_eq!(visible(&d), vec![body(e, 0)]);
    assert_volume(d.body(body(e, 0)).unwrap(), 4000.0);
    assert_eq!(d.body_key(body(e, 0)), d.body_key(body(bar, 0)));
}

#[test]
fn new_body_leaves_existing_bodies_alone() {
    let mut d = Document::new();
    let bar = stab(&mut d);
    let (s, refs, axis) = scheibe_skizze(&mut d, 40.0, 50.0);
    let e = drehung(
        &mut d,
        s,
        refs,
        axis,
        BodyOp::NewBody,
        Participants::Fixed(vec![body(bar, 0)]),
    );
    assert_eq!(status(&d, e), FeatureStatus::Ok);
    assert!(
        d.consumed_by(e).is_empty(),
        "Neuer Körper verbraucht nichts"
    );
    assert_eq!(visible(&d), vec![body(bar, 0), body(e, 0)]);
    assert_volume(d.body(body(bar, 0)).unwrap(), 40000.0);
    assert_volume(d.body(body(e, 0)).unwrap(), 4000.0 * PI);
}

#[test]
fn fixed_untouched_body_passes_with_warning() {
    let mut d = Document::new();
    let bar = stab(&mut d);
    let far = quader(
        &mut d,
        "Quader 2",
        DVec3::splat(10.0),
        DVec3::new(200.0, 0.0, 0.0),
    );
    let (s, refs, axis) = scheibe_skizze(&mut d, 40.0, 50.0);
    let e = drehung(
        &mut d,
        s,
        refs,
        axis,
        BodyOp::Join,
        Participants::Fixed(vec![body(bar, 0), body(far, 0)]),
    );
    assert_eq!(status(&d, e), FeatureStatus::Ok);
    let warning = d.feature(e).unwrap().warning().unwrap().to_string();
    assert_eq!(warning, tr!("extrude-body-untouched", name = "Quader 2"));
    assert_eq!(visible(&d), vec![body(e, 0), body(e, 1)]);
    assert_volume(d.body(body(e, 0)).unwrap(), 40000.0 + 4000.0 * PI - 4000.0);
    assert_volume(d.body(body(e, 1)).unwrap(), 1000.0);
    assert_eq!(d.body_key(body(e, 1)), d.body_key(body(far, 0)));
    assert_eq!(d.body_display_name(body(e, 1)).unwrap(), "Quader 2");
}

#[test]
fn fixed_consumed_body_is_error() {
    let mut d = Document::new();
    let bar = stab(&mut d);
    let other = quader(
        &mut d,
        "Quader 2",
        DVec3::splat(10.0),
        DVec3::new(95.0, 0.0, 0.0),
    );
    let u = d
        .add_feature(
            "Kombinieren 1",
            FeatureKind::Boolean {
                target: body(bar, 0),
                tool: body(other, 0),
                op: BoolOp::Union,
            },
        )
        .unwrap();
    assert_eq!(status(&d, u), FeatureStatus::Ok);
    let (s, refs, axis) = scheibe_skizze(&mut d, 40.0, 50.0);
    let e = drehung(
        &mut d,
        s,
        refs,
        axis,
        BodyOp::Cut,
        Participants::Fixed(vec![body(bar, 0)]),
    );
    let expected = FeatureError::BodyNotFound {
        feature: bar.0,
        index: 0,
    }
    .to_string();
    assert_error_contains(&d, e, &expected);
    assert_eq!(visible(&d), vec![body(u, 0)]);
}

#[test]
fn cut_without_any_contact_is_error() {
    for (op, auto) in [
        (BodyOp::Cut, false),
        (BodyOp::Intersect, false),
        (BodyOp::Cut, true),
        (BodyOp::Intersect, true),
    ] {
        let mut d = Document::new();
        let bar = stab(&mut d);
        let (s, refs, axis) = scheibe_skizze(&mut d, 200.0, 210.0);
        let participants = if auto {
            Participants::Auto
        } else {
            Participants::Fixed(vec![body(bar, 0)])
        };
        let e = drehung(&mut d, s, refs, axis, op, participants);
        assert_error_contains(&d, e, &tr!("extrude-no-target"));
        assert_eq!(visible(&d), vec![body(bar, 0)], "{op:?} auto={auto}");
    }
}

#[test]
fn auto_picks_touching_bodies_only() {
    let mut d = Document::new();
    let bar = stab(&mut d);
    let far = quader(
        &mut d,
        "Quader 2",
        DVec3::splat(10.0),
        DVec3::new(200.0, 0.0, 0.0),
    );
    let (s, refs, axis) = scheibe_skizze(&mut d, 40.0, 50.0);
    let e = drehung(&mut d, s, refs, axis, BodyOp::Cut, Participants::Auto);
    assert_eq!(status(&d, e), FeatureStatus::Ok);
    assert!(
        d.feature(e).unwrap().warning().is_none(),
        "Auto warnt nicht"
    );
    assert_eq!(d.consumed_by(e), vec![body(bar, 0)]);
    assert_eq!(visible(&d), vec![body(e, 0), body(e, 1), body(far, 0)]);
}

#[test]
fn consumed_bodies_disappear_from_the_visible_list() {
    let (d, bar, e) = cut_bar();
    assert_eq!(d.consumed_by(e), vec![body(bar, 0)]);
    let v = visible(&d);
    assert!(!v.contains(&body(bar, 0)));
    assert_eq!(v, vec![body(e, 0), body(e, 1)]);
    assert!(d.visible_bodies().iter().all(|b| b.body != body(bar, 0)));
}

/// Rückrollstellen der Verlaufsleiste: Die Körperspitze des Stabs läuft über den Drehschritt.
#[test]
fn timeline_body_markers_follow_a_revolve_cut() {
    for fixed in [false, true] {
        let mut d = Document::new();
        let bar = stab(&mut d);
        let (s, refs, axis) = scheibe_skizze(&mut d, 40.0, 50.0);
        let participants = if fixed {
            Participants::Fixed(vec![body(bar, 0)])
        } else {
            Participants::Auto
        };
        let e = drehung(&mut d, s, refs, axis, BodyOp::Cut, participants);
        assert_eq!(status(&d, e), FeatureStatus::Ok);
        assert_eq!(d.body_tips(), vec![e]);
        assert_eq!(d.chain(e), vec![bar, s, e]);
        d.set_marker(2).unwrap();
        assert_eq!(d.body_tips(), vec![e]);
        assert_eq!(visible(&d), vec![body(bar, 0)]);
        d.set_marker(3).unwrap();
        assert_eq!(visible(&d), vec![body(e, 0), body(e, 1)]);
        assert!(!d.order_violations(&[s, e, bar]).is_empty());
    }
}

fn edge_between(s: &Solid, a: &str, b: &str) -> Id<Edge> {
    s.edges
        .iter()
        .map(|(id, _)| id)
        .find(|&id| {
            let n: Vec<String> = edge_uses(s, id)
                .iter()
                .map(|u| face_name(s, u.face))
                .collect();
            n.len() == 2 && ((n[0] == a && n[1] == b) || (n[0] == b && n[1] == a))
        })
        .unwrap_or_else(|| panic!("keine Kante zwischen {a} und {b}"))
}

/// Kantenbezüge auf den Stab überstehen das Ausschneiden: Die Verrundung der Stabkante
/// y = −10, z = −10 rechnet im Stück x 50..100 weiter.
#[test]
fn face_refs_on_the_target_survive_a_revolve_cut() {
    let mut d = Document::new();
    let bar = stab(&mut d);
    let bar_solid = d.body(body(bar, 0)).unwrap();
    let edge = EdgeRef::from_edge(
        bar_solid,
        edge_between(bar_solid, EDGE_FACES.0, EDGE_FACES.1),
        &Tolerance::default(),
    )
    .unwrap();
    let (s, refs, axis) = scheibe_skizze(&mut d, 40.0, 50.0);
    let e = drehung(
        &mut d,
        s,
        refs,
        axis,
        BodyOp::Cut,
        Participants::Fixed(vec![body(bar, 0)]),
    );
    assert_eq!(status(&d, e), FeatureStatus::Ok);
    let fillet = d
        .add_feature(
            "Rundung 1",
            FeatureKind::Verrunden {
                body: body(e, 0),
                edges: vec![edge],
                art: BlendArt::Rundung { radius: 1.0 },
                tangentenkette: true,
            },
        )
        .unwrap();
    assert_eq!(status(&d, fillet), FeatureStatus::Ok);
    assert_eq!(d.body_key(body(fillet, 0)), d.body_key(body(bar, 0)));
    assert_volume(
        d.body(body(fillet, 0)).unwrap(),
        20000.0 - (1.0 - PI / 4.0) * 50.0,
    );
}

/// Flächennamen der Stabkante y = −10, z = −10.
const EDGE_FACES: (&str, &str) = ("Boden", "Wand 1");

#[test]
fn touched_bodies_and_tool_bounds_work_for_revolve() {
    let mut d = Document::new();
    let bar = stab(&mut d);
    quader(
        &mut d,
        "Quader 2",
        DVec3::splat(10.0),
        DVec3::new(200.0, 0.0, 0.0),
    );
    let (s, refs, axis) = scheibe_skizze(&mut d, 40.0, 50.0);
    let kind = revolve_kind(s, refs, axis, BodyOp::Join, Participants::Auto);
    let (lo, hi) = extrude_tool_bounds(&d, &kind, None).unwrap();
    assert!(
        (lo - DVec3::new(40.0, -20.0, -20.0)).length() < 1e-6,
        "{lo:?}"
    );
    assert!(
        (hi - DVec3::new(50.0, 20.0, 20.0)).length() < 1e-6,
        "{hi:?}"
    );
    assert_eq!(
        extrude_touched_bodies(&d, &kind, None).unwrap(),
        vec![body(bar, 0)]
    );
    // Vor dem Stab gibt es keinen Körper.
    assert!(
        extrude_touched_bodies(&d, &kind, Some(bar))
            .unwrap()
            .is_empty()
    );
}

/// Ring 270° als neuer Körper, dann −90° mit Verbinden (füllt die Lücke): Profil x 10..20,
/// y 0..10 auf XY um die y-Achse. `merge`: Merker „gleiche Flächen zusammenführen“ des
/// Verbindens (neue Features ja, alte Dateien nein).
fn ring_and_gap(d: &mut Document, merge: bool) -> (FeatureId, FeatureId) {
    let (s, refs, axis) = skizze(d, StandardPlane::XY, (0.0, 10.0), (10.0, 0.0, 20.0, 10.0));
    let with = |op: BodyOp, angle: f64| FeatureKind::Revolve {
        sketch: s,
        profiles: ProfileSel::Refs(refs.clone()),
        axis,
        options: Some(Box::new(RevolveOptions {
            op,
            extent: RevolveExtent::Angle,
            angle,
            participants: Participants::Auto,
            merge_faces: merge && op == BodyOp::Join,
            ..Default::default()
        })),
    };
    let ring = d
        .add_feature("Drehen 1", with(BodyOp::NewBody, 270.0))
        .unwrap();
    assert_eq!(status(d, ring), FeatureStatus::Ok);
    let gap = d
        .add_feature("Drehen 2", with(BodyOp::Join, -90.0))
        .unwrap();
    assert_eq!(status(d, gap), FeatureStatus::Ok);
    (ring, gap)
}

#[test]
fn join_filling_the_gap_of_a_ring_merges_the_same_faces_like_fusion() {
    // In Fusion gemessen (Handtest Befund 5): 9,4248 cm³, 4 Flächen, 4 Kanten – die gleichen
    // Flächen beider Stücke (Zylinder, Ebenen) werden eins, keine Naht.
    let mut d = Document::new();
    let (ring, gap) = ring_and_gap(&mut d, true);
    let v = visible(&d);
    assert_eq!(v.len(), 1, "{v:?}");
    let s = d.body(v[0]).unwrap();
    assert_volume(s, 3000.0 * PI);
    // Die zusammengeführten Flächen tragen die Marken des Rings (Bezüge auf ihn bleiben); vom
    // Werkzeug bleibt keine Fläche übrig.
    let from = |f: FeatureId| {
        s.faces
            .iter()
            .filter(|(_, x)| x.tag.as_ref().is_some_and(|t| t.origin == f.0))
            .count()
    };
    assert_eq!((from(ring), from(gap)), (4, 0));
    // Wie die volle Drehung: 4 Flächen, 4 Kreise und je Zylinder eine Naht, die wie in Fusion
    // nicht als Kante zählt.
    assert_eq!((s.faces.len(), s.edges.len()), (4, 6));
    assert_eq!(
        planora_kernel::Kernel::counts(&planora_kernel::AnalyticKernel::default(), s),
        (4, 4)
    );
    assert!(planora_kernel::validate::validate(s).is_ok());
}

#[test]
fn join_without_the_merge_marker_computes_like_before() {
    // Fix-Runde 1 (I1): Ein gespeichertes Verbinden ohne Merker (Dateien vor dem Zusammenführen)
    // rechnet wie bisher – die Stücke bleiben getrennte Flächen.
    let mut d = Document::new();
    ring_and_gap(&mut d, false);
    let v = visible(&d);
    assert_eq!(v.len(), 1, "{v:?}");
    let s = d.body(v[0]).unwrap();
    assert_volume(s, 3000.0 * PI);
    assert_eq!((s.faces.len(), s.edges.len()), (8, 16));
    assert!(planora_kernel::validate::validate(s).is_ok());
}

/// Skizze 5 aus Handtest 2: Rechteck x 10..40, y 0..10 mit Loch x 20..30, y 2..8 auf XY;
/// liefert Skizze, das Profil mit Loch und die untere Rechteckkante (Linie 1, 30 mm).
fn loch_skizze(d: &mut Document) -> (FeatureId, planora_sketch::ProfileRef, CurveId) {
    let mut sk = Sketch::new(StandardPlane::XY.frame(), "Skizze", Tolerance::default());
    let r = sk
        .add_rectangle(DVec2::new(10.0, 0.0), DVec2::new(40.0, 10.0))
        .unwrap();
    sk.add_rectangle(DVec2::new(20.0, 2.0), DVec2::new(30.0, 8.0))
        .unwrap();
    let ex = sk.profiles();
    let i = ex
        .profiles
        .iter()
        .position(|p| !p.holes.is_empty())
        .unwrap();
    let ring = ex.refs[i].clone();
    let s = d
        .add_feature(
            "Skizze 5",
            FeatureKind::Sketch(SketchFeature {
                sketch: sk,
                plane: SketchPlane::Standard(StandardPlane::XY),
                copies: vec![],
                formulas: Default::default(),
                text_formulas: Default::default(),
            }),
        )
        .unwrap();
    (s, ring, r.lines[0])
}

#[test]
fn join_touching_the_cavity_wall_only_along_a_line_reports_plainly() {
    // Handtest 2, Befund 2: Ein Viertelring (Rechteck x 10..20, y 0..10 um die y-Achse, 90°)
    // berührt mit seiner Kante x = 20 die Wand x = 20 des Hohlraums der vollen Drehung nur
    // entlang einer Linie. Die Boolesche Vereinigung (geschützter Kernel-Teil) lässt dort einen
    // Schlitz in der Wand stehen und meldet „Kante N wird 2-mal verwendet (erwartet: gerade
    // Zahl, mindestens 2)“ – mit und ohne Zusammenführen gleicher Flächen. Bis der Kernel das
    // kann (offene-punkte.md), kommt eine verständliche Meldung ohne Kantennummer.
    for merge in [false, true] {
        let mut d = Document::new();
        let (s, refs, axis) = skizze(
            &mut d,
            StandardPlane::XY,
            (0.0, 10.0),
            (10.0, 0.0, 20.0, 10.0),
        );
        let quarter = d
            .add_feature(
                "Drehen 1",
                FeatureKind::Revolve {
                    sketch: s,
                    profiles: ProfileSel::Refs(refs),
                    axis,
                    options: Some(Box::new(RevolveOptions {
                        extent: RevolveExtent::Angle,
                        angle: 90.0,
                        ..Default::default()
                    })),
                },
            )
            .unwrap();
        assert_eq!(status(&d, quarter), FeatureStatus::Ok);
        let (s5, ring, line1) = loch_skizze(&mut d);
        let join = d
            .add_feature(
                "Drehen 2",
                FeatureKind::Revolve {
                    sketch: s5,
                    profiles: ProfileSel::Refs(vec![ring]),
                    axis: line1,
                    options: Some(Box::new(RevolveOptions {
                        op: BodyOp::Join,
                        extent: RevolveExtent::Full,
                        participants: Participants::Auto,
                        merge_faces: merge,
                        ..Default::default()
                    })),
                },
            )
            .unwrap();
        let FeatureStatus::Error(m) = status(&d, join) else {
            panic!("bekannte Kernel-Grenze: {:?}", status(&d, join));
        };
        assert!(m.contains(&tr!("feature-boolean-result-invalid")), "{m}");
        assert!(!m.contains("Kante"), "keine Kernel-Fachbegriffe: {m}");
    }
}

// --- M-A3: Umordnen beim Drehen ohne gemerkte Kennung ---------------------------------------

/// Ausschneiden durch Drehen mit fester Liste `[A, B]`, danach Verschieben M auf B (Platz 1). Im Bild
/// fehlt M die gemerkte Kennung (ältere Datei). Liefert das aus dem Bild neu gebaute Dokument.
fn unpinned_consumer_of_a_revolve() -> (Document, [FeatureId; 4]) {
    let mut d = Document::new();
    let size = DVec3::new(55.0, 5.0, 4.0);
    let a = quader(&mut d, "Quader 1", size, DVec3::new(45.0, 5.0, -2.0));
    let b = quader(&mut d, "Quader 2", size, DVec3::new(45.0, -10.0, -2.0));
    let (s, refs, axis) = scheibe_skizze(&mut d, 40.0, 50.0);
    let list = Participants::Fixed(vec![body(a, 0), body(b, 0)]);
    let e = drehung(&mut d, s, refs, axis, BodyOp::Cut, list);
    let delta = DVec3::new(0.0, 0.0, 100.0);
    let of = body(e, 1);
    let m = d
        .add_feature("Verschieben 1", FeatureKind::Move { body: of, delta })
        .unwrap();
    assert_eq!(status(&d, m), FeatureStatus::Ok);
    d.set_suppressed(m, true).unwrap();
    let mut snap = d.snapshot();
    let step = snap.features.iter_mut().find(|f| f.id == m).unwrap();
    step.body_keys.clear();
    (Document::from_snapshot(snap, 0.05).unwrap(), [a, b, e, m])
}

fn set_revolve_op(d: &mut Document, e: FeatureId, op: BodyOp, participants: Participants) {
    d.update(e, |k| {
        if let FeatureKind::Revolve {
            options: Some(o), ..
        } = k
        {
            o.op = op;
            o.participants = participants;
        }
    })
    .unwrap();
}

fn moved_body(d: &Document, m: FeatureId) -> BodyRef {
    match &d.feature(m).unwrap().kind {
        FeatureKind::Move { body, .. } => *body,
        k => panic!("{k:?}"),
    }
}

/// Wie `extrude_ops::reordered_participants_pin_unremembered_consumer`: M folgt B auf Platz 0 und
/// verschiebt nie still A.
#[test]
fn reordered_participants_of_a_revolve_pin_the_unremembered_consumer() {
    let (mut d, [a, b, e, m]) = unpinned_consumer_of_a_revolve();
    let list = Participants::Fixed(vec![body(b, 0), body(a, 0)]);
    set_revolve_op(&mut d, e, BodyOp::Cut, list);
    d.set_suppressed(m, false).unwrap();
    assert_eq!(status(&d, m), FeatureStatus::Ok);
    assert_eq!(moved_body(&d, m), body(e, 0), "M folgt B");
    assert_eq!(d.body_key(body(m, 0)), d.body_key(body(b, 0)));
}

/// Auch der Wechsel zu „Neuer Körper“ merkt vorher die Kennung: M meint danach B selbst.
#[test]
fn a_revolve_switched_to_new_body_pins_the_unremembered_consumer() {
    let (mut d, [_, b, e, m]) = unpinned_consumer_of_a_revolve();
    set_revolve_op(&mut d, e, BodyOp::NewBody, Participants::default());
    d.set_suppressed(m, false).unwrap();
    assert_eq!(status(&d, m), FeatureStatus::Ok);
    assert_eq!(moved_body(&d, m), body(b, 0));
}
