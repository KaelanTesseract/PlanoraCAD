//! Operation und beteiligte Körper der Extrusion (TP 5a, Task 6, Spec §6 und §6.1): Verbinden,
//! Ausschneiden, Schnittmenge, feste und automatische Beteiligte, Kennung und Namen der
//! Ergebnisse, Zeitleiste und spätere Bezüge.
//!
//! Profile liegen in der XY-Skizze; die Extrusion beginnt mit Startversatz −5 (nie in einer
//! Ebene mit den Quaderflächen bei z = 0).

use planora_feature::*;
use planora_i18n::tr;
use planora_kernel::blend::topo::{edge_uses, face_name};
use planora_kernel::{BoolOp, Edge, Id, Solid};
use planora_math::{DVec2, DVec3, Frame, Tolerance};
use planora_mesh::{TessellationOptions, mass_properties, tessellate};
use planora_sketch::model::Sketch;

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

/// Skizze auf XY mit je einem Rechteck je Eckenpaar.
fn skizze(
    d: &mut Document,
    rects: &[(DVec2, DVec2)],
) -> (FeatureId, Vec<planora_sketch::ProfileRef>) {
    let mut sk = Sketch::new(Frame::WORLD, "Skizze", Tolerance::default());
    for (a, b) in rects {
        sk.add_rectangle(*a, *b).unwrap();
    }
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
    (s, refs)
}

/// Extrusion von z = −5 um `height` mit Operation und Beteiligten.
fn extrusion(
    d: &mut Document,
    s: FeatureId,
    refs: Vec<planora_sketch::ProfileRef>,
    height: f64,
    op: BodyOp,
    participants: Participants,
) -> FeatureId {
    d.add_feature(
        "Extrusion 1",
        FeatureKind::Extrude {
            sketch: s,
            profiles: ProfileSel::Refs(refs),
            height,
            taper: 0.0,
            options: Some(Box::new(ExtrudeOptions {
                start: ExtrudeStart::Offset(-5.0),
                op,
                participants,
                ..Default::default()
            })),
        },
    )
    .unwrap()
}

fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> (DVec2, DVec2) {
    (DVec2::new(x0, y0), DVec2::new(x1, y1))
}

fn assert_error_contains(d: &Document, id: FeatureId, text: &str) {
    match status(d, id) {
        FeatureStatus::Error(m) => assert!(m.contains(text), "{m}"),
        s => panic!("{s:?}"),
    }
}

#[test]
fn join_two_boxes_one_body_keeps_first_key() {
    let mut d = Document::new();
    let a = quader(&mut d, "Quader 1", DVec3::splat(10.0), DVec3::ZERO);
    let b = quader(
        &mut d,
        "Quader 2",
        DVec3::splat(10.0),
        DVec3::new(20.0, 0.0, 0.0),
    );
    let (s, refs) = skizze(&mut d, &[rect(5.0, 2.0, 25.0, 8.0)]);
    let e = extrusion(
        &mut d,
        s,
        refs,
        30.0,
        BodyOp::Join,
        Participants::Fixed(vec![body(a, 0), body(b, 0)]),
    );
    assert_eq!(status(&d, e), FeatureStatus::Ok);
    assert_eq!(visible(&d), vec![body(e, 0)]);
    // 2 × 1000 + Steg 20 × 6 × 30 − 2 × Überlappung 5 × 6 × 10.
    assert_volume(d.body(body(e, 0)).unwrap(), 5000.0);
    assert_eq!(d.body_key(body(e, 0)), d.body_key(body(a, 0)));
    assert_eq!(d.body_display_name(body(e, 0)).unwrap(), "Quader 1");
    let mut used = d.consumed_by(e);
    used.sort_by_key(|r| r.feature);
    assert_eq!(used, vec![body(a, 0), body(b, 0)]);
    d.check_invariants().unwrap();
}

#[test]
fn cut_hole_keeps_name_and_key_of_target() {
    let mut d = Document::new();
    let cube = quader(&mut d, "Quader 1", DVec3::splat(20.0), DVec3::ZERO);
    let (s, refs) = skizze(&mut d, &[rect(5.0, 5.0, 10.0, 10.0)]);
    let ext = extrusion(
        &mut d,
        s,
        refs,
        30.0,
        BodyOp::Cut,
        Participants::Fixed(vec![body(cube, 0)]),
    );
    assert_eq!(status(&d, ext), FeatureStatus::Ok);
    assert_eq!(visible(&d), vec![body(ext, 0)]);
    assert_volume(d.body(body(ext, 0)).unwrap(), 8000.0 - 25.0 * 20.0);
    assert_eq!(d.body_key(body(ext, 0)), d.body_key(body(cube, 0)));
    assert_eq!(d.naming_origin(body(ext, 0)), body(cube, 0));
    assert_eq!(d.body_display_name(body(ext, 0)).unwrap(), "Quader 1");
    assert!(d.feature(ext).unwrap().warning().is_none());
    d.check_invariants().unwrap();
}

/// Plan Review Focus 2: Ein Schlitz teilt den Quader; das größte Stück behält Platz und
/// Kennung, das andere ist ein neuer Körper dahinter.
#[test]
fn cut_through_middle_gives_two_bodies_largest_keeps_key() {
    let mut d = Document::new();
    let cube = quader(
        &mut d,
        "Quader 1",
        DVec3::new(100.0, 20.0, 20.0),
        DVec3::ZERO,
    );
    let (s, refs) = skizze(&mut d, &[rect(28.0, -5.0, 30.0, 25.0)]);
    let ext = extrusion(
        &mut d,
        s,
        refs,
        30.0,
        BodyOp::Cut,
        Participants::Fixed(vec![body(cube, 0)]),
    );
    assert_eq!(status(&d, ext), FeatureStatus::Ok);
    assert_eq!(visible(&d), vec![body(ext, 0), body(ext, 1)]);
    assert_volume(d.body(body(ext, 0)).unwrap(), 70.0 * 400.0);
    assert_volume(d.body(body(ext, 1)).unwrap(), 28.0 * 400.0);
    assert_eq!(d.body_key(body(ext, 0)), d.body_key(body(cube, 0)));
    // Stück 2 ist ein neuer Körper mit fester Kennung der Extrusion (nicht der Platz-Index).
    let k1 = d.body_key(body(ext, 1));
    assert_eq!(k1.feature, ext.0);
    assert_ne!(k1.index, 1);
    assert_ne!(k1, d.body_key(body(cube, 0)));
    // Jedes Stück ist ein eigener Körper mit einer Schale.
    for i in 0..2 {
        assert_eq!(d.body(body(ext, i)).unwrap().shells.len(), 1);
    }
    d.check_invariants().unwrap();
}

/// Ein hohler Körper (Hohlraum-Schale) bleibt beim Ausschneiden, das den Hohlraum nicht
/// berührt, ein Körper mit seinem Hohlraum (Garantie von `split_lumps`, Task 1).
#[test]
fn hollow_body_cut_keeps_its_void() {
    let mut d = Document::new();
    let outer = quader(&mut d, "Quader 1", DVec3::splat(40.0), DVec3::ZERO);
    let inner = quader(&mut d, "Quader 2", DVec3::splat(10.0), DVec3::splat(15.0));
    let hollow = d
        .add_feature(
            "Kombinieren 1",
            FeatureKind::Boolean {
                target: body(outer, 0),
                tool: body(inner, 0),
                op: BoolOp::Difference,
            },
        )
        .unwrap();
    assert_eq!(status(&d, hollow), FeatureStatus::Ok);
    assert_eq!(d.body(body(hollow, 0)).unwrap().shells.len(), 2);
    let (s, refs) = skizze(&mut d, &[rect(2.0, 2.0, 6.0, 6.0)]);
    let ext = extrusion(
        &mut d,
        s,
        refs,
        50.0,
        BodyOp::Cut,
        Participants::Fixed(vec![body(hollow, 0)]),
    );
    assert_eq!(status(&d, ext), FeatureStatus::Ok);
    assert_eq!(visible(&d), vec![body(ext, 0)]);
    let solid = d.body(body(ext, 0)).unwrap();
    assert_eq!(solid.shells.len(), 2, "Hohlraum bleibt beim Körper");
    assert_volume(solid, 64000.0 - 1000.0 - 16.0 * 40.0);
    assert_eq!(d.body_key(body(ext, 0)), d.body_key(body(outer, 0)));
}

#[test]
fn intersect_keeps_common_part() {
    let mut d = Document::new();
    let cube = quader(&mut d, "Quader 1", DVec3::splat(20.0), DVec3::ZERO);
    let (s, refs) = skizze(&mut d, &[rect(10.0, 10.0, 30.0, 30.0)]);
    let ext = extrusion(
        &mut d,
        s,
        refs,
        30.0,
        BodyOp::Intersect,
        Participants::Fixed(vec![body(cube, 0)]),
    );
    assert_eq!(status(&d, ext), FeatureStatus::Ok);
    assert_eq!(visible(&d), vec![body(ext, 0)]);
    assert_volume(d.body(body(ext, 0)).unwrap(), 10.0 * 10.0 * 20.0);
    assert_eq!(d.body_key(body(ext, 0)), d.body_key(body(cube, 0)));
}

#[test]
fn fixed_untouched_body_passes_with_warning() {
    let mut d = Document::new();
    let a = quader(&mut d, "Quader 1", DVec3::splat(10.0), DVec3::ZERO);
    let b = quader(
        &mut d,
        "Quader 2",
        DVec3::splat(10.0),
        DVec3::new(50.0, 0.0, 0.0),
    );
    let (s, refs) = skizze(&mut d, &[rect(2.0, 2.0, 4.0, 4.0)]);
    let ext = extrusion(
        &mut d,
        s,
        refs,
        30.0,
        BodyOp::Cut,
        Participants::Fixed(vec![body(a, 0), body(b, 0)]),
    );
    assert_eq!(status(&d, ext), FeatureStatus::Ok);
    let warning = d.feature(ext).unwrap().warning().unwrap().to_string();
    assert_eq!(warning, tr!("extrude-body-untouched", name = "Quader 2"));
    assert_eq!(visible(&d), vec![body(ext, 0), body(ext, 1)]);
    assert_volume(d.body(body(ext, 0)).unwrap(), 1000.0 - 4.0 * 10.0);
    assert_volume(d.body(body(ext, 1)).unwrap(), 1000.0);
    assert_eq!(d.body_key(body(ext, 1)), d.body_key(body(b, 0)));
    assert_eq!(d.body_display_name(body(ext, 1)).unwrap(), "Quader 2");
}

#[test]
fn fixed_consumed_body_is_error() {
    let mut d = Document::new();
    let a = quader(&mut d, "Quader 1", DVec3::splat(10.0), DVec3::ZERO);
    let b = quader(
        &mut d,
        "Quader 2",
        DVec3::splat(10.0),
        DVec3::new(5.0, 0.0, 0.0),
    );
    let u = d
        .add_feature(
            "Kombinieren 1",
            FeatureKind::Boolean {
                target: body(a, 0),
                tool: body(b, 0),
                op: BoolOp::Union,
            },
        )
        .unwrap();
    assert_eq!(status(&d, u), FeatureStatus::Ok);
    let (s, refs) = skizze(&mut d, &[rect(2.0, 2.0, 4.0, 4.0)]);
    let ext = extrusion(
        &mut d,
        s,
        refs,
        30.0,
        BodyOp::Cut,
        Participants::Fixed(vec![body(a, 0)]),
    );
    let expected = FeatureError::BodyNotFound {
        feature: a.0,
        index: 0,
    }
    .to_string();
    assert_error_contains(&d, ext, &expected);
    // Der Fehler lässt die Körper unberührt.
    assert_eq!(visible(&d), vec![body(u, 0)]);
}

#[test]
fn cut_without_any_contact_is_error() {
    for (op, participants) in [
        (BodyOp::Cut, None),
        (BodyOp::Intersect, None),
        (BodyOp::Cut, Some(Participants::Auto)),
        (BodyOp::Intersect, Some(Participants::Auto)),
        (BodyOp::Cut, Some(Participants::Fixed(vec![]))),
    ] {
        let mut d = Document::new();
        let cube = quader(&mut d, "Quader 1", DVec3::splat(10.0), DVec3::ZERO);
        let (s, refs) = skizze(&mut d, &[rect(50.0, 50.0, 60.0, 60.0)]);
        let participants = participants.unwrap_or_else(|| Participants::Fixed(vec![body(cube, 0)]));
        let ext = extrusion(&mut d, s, refs, 30.0, op, participants.clone());
        assert_error_contains(&d, ext, &tr!("extrude-no-target"));
        assert_eq!(visible(&d), vec![body(cube, 0)], "{op:?} {participants:?}");
    }
}

/// Verbinden ohne Berührung (leere feste Liste): wie Fusion ein neuer Körper, nichts verbraucht.
#[test]
fn join_without_contact_makes_a_new_body() {
    let mut d = Document::new();
    let cube = quader(&mut d, "Quader 1", DVec3::splat(10.0), DVec3::ZERO);
    let (s, refs) = skizze(&mut d, &[rect(50.0, 50.0, 60.0, 60.0)]);
    let ext = extrusion(
        &mut d,
        s,
        refs,
        30.0,
        BodyOp::Join,
        Participants::Fixed(vec![]),
    );
    assert_eq!(status(&d, ext), FeatureStatus::Ok);
    assert_eq!(visible(&d), vec![body(cube, 0), body(ext, 0)]);
    assert!(d.consumed_by(ext).is_empty());
    assert_eq!(d.body_key(body(ext, 0)).feature, ext.0);
}

#[test]
fn auto_picks_touching_bodies_only() {
    let mut d = Document::new();
    let a = quader(&mut d, "Quader 1", DVec3::splat(10.0), DVec3::ZERO);
    let b = quader(
        &mut d,
        "Quader 2",
        DVec3::splat(10.0),
        DVec3::new(50.0, 0.0, 0.0),
    );
    // Zylinder um (100, 0) mit Radius 10: Seine Hülle trifft das zweite Werkzeug, er selbst nicht.
    let c = d
        .add_feature(
            "Zylinder 1",
            FeatureKind::Cylinder {
                radius: 10.0,
                height: 10.0,
                origin: DVec3::new(100.0, 0.0, 0.0),
            },
        )
        .unwrap();
    let (s, refs) = skizze(
        &mut d,
        &[rect(2.0, 2.0, 4.0, 4.0), rect(108.0, 8.0, 110.0, 10.0)],
    );
    let ext = extrusion(&mut d, s, refs, 30.0, BodyOp::Cut, Participants::Auto);
    assert_eq!(status(&d, ext), FeatureStatus::Ok);
    assert!(
        d.feature(ext).unwrap().warning().is_none(),
        "Auto warnt nicht"
    );
    assert_eq!(d.consumed_by(ext), vec![body(a, 0)]);
    assert_eq!(visible(&d), vec![body(ext, 0), body(b, 0), body(c, 0)]);
    assert_volume(d.body(body(ext, 0)).unwrap(), 1000.0 - 4.0 * 10.0);
    assert_eq!(d.body_key(body(ext, 0)), d.body_key(body(a, 0)));
    // Der Quader 2 rückt unter das Werkzeug: Auto nimmt ihn bei der nächsten Rechnung mit.
    d.update(b, |k| {
        if let FeatureKind::Box { origin, .. } = k {
            *origin = DVec3::new(3.0, 3.0, 0.0);
        }
    })
    .unwrap();
    assert_eq!(status(&d, ext), FeatureStatus::Ok);
    assert_eq!(d.consumed_by(ext), vec![body(a, 0), body(b, 0)]);
    assert_eq!(visible(&d), vec![body(ext, 0), body(ext, 1), body(c, 0)]);
}

#[test]
fn consumed_bodies_disappear_from_visible_list() {
    let mut d = Document::new();
    let cube = quader(&mut d, "Quader 1", DVec3::splat(20.0), DVec3::ZERO);
    let (s, refs) = skizze(&mut d, &[rect(5.0, 5.0, 10.0, 10.0)]);
    let neu = extrusion(
        &mut d,
        s,
        refs.clone(),
        30.0,
        BodyOp::NewBody,
        Participants::Fixed(vec![body(cube, 0)]),
    );
    assert!(
        d.consumed_by(neu).is_empty(),
        "Neuer Körper verbraucht nichts"
    );
    assert_eq!(visible(&d), vec![body(cube, 0), body(neu, 0)]);
    let cut = extrusion(
        &mut d,
        s,
        refs,
        30.0,
        BodyOp::Cut,
        Participants::Fixed(vec![body(cube, 0)]),
    );
    assert_eq!(d.consumed_by(cut), vec![body(cube, 0)]);
    assert_eq!(visible(&d), vec![body(cut, 0), body(neu, 0)]);
    assert!(d.visible_bodies().iter().all(|v| v.body != body(cube, 0)));
    // Für andere Arten dieselbe Liste wie `consumed_bodies`.
    let u = d
        .add_feature(
            "Kombinieren 1",
            FeatureKind::Boolean {
                target: body(cut, 0),
                tool: body(neu, 0),
                op: BoolOp::Union,
            },
        )
        .unwrap();
    assert_eq!(
        d.consumed_by(u),
        d.feature(u).unwrap().kind.consumed_bodies()
    );
    assert!(d.consumed_by(FeatureId(9999)).is_empty());
}

/// Rückrollstellen der Verlaufsleiste: Die Körperspitze des Quaders läuft über den
/// Extrusionsschritt (auch bei `Auto` und hinter dem Marker).
#[test]
fn timeline_body_markers_follow_cut() {
    for participants in [Participants::Auto, Participants::Fixed(vec![])] {
        let mut d = Document::new();
        let cube = quader(&mut d, "Quader 1", DVec3::splat(20.0), DVec3::ZERO);
        let (s, refs) = skizze(&mut d, &[rect(5.0, 5.0, 10.0, 10.0)]);
        let participants = match participants {
            Participants::Auto => Participants::Auto,
            Participants::Fixed(_) => Participants::Fixed(vec![body(cube, 0)]),
        };
        let ext = extrusion(&mut d, s, refs, 30.0, BodyOp::Cut, participants);
        assert_eq!(status(&d, ext), FeatureStatus::Ok);
        assert_eq!(d.body_tips(), vec![ext]);
        assert_eq!(d.chain(ext), vec![cube, s, ext]);
        // Zurückgerollt vor die Extrusion: Die Spitze bleibt (hängt nicht vom Status ab).
        d.set_marker(2).unwrap();
        assert_eq!(d.body_tips(), vec![ext]);
        assert_eq!(visible(&d), vec![body(cube, 0)]);
        d.set_marker(3).unwrap();
        assert_eq!(visible(&d), vec![body(ext, 0)]);
        // Die Extrusion vor den Quader zu schieben verstößt gegen die Körperlinie.
        assert!(!d.order_violations(&[s, ext, cube]).is_empty());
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

/// Flächen- und Kantenbezüge auf das Ziel überstehen das Ausschneiden: Eine Verrundung an der
/// Quaderkante nach dem Ausschnitt rechnet weiter, auch wenn sich das Loch ändert.
#[test]
fn face_refs_on_target_survive_cut() {
    let mut d = Document::new();
    let cube = quader(&mut d, "Quader 1", DVec3::splat(20.0), DVec3::ZERO);
    let cube_solid = d.body(body(cube, 0)).unwrap();
    let edge = EdgeRef::from_edge(
        cube_solid,
        edge_between(cube_solid, "Deckel", "Wand 1"),
        &Tolerance::default(),
    )
    .unwrap();
    let (s, refs) = skizze(&mut d, &[rect(5.0, 5.0, 10.0, 10.0)]);
    let ext = extrusion(
        &mut d,
        s,
        refs,
        30.0,
        BodyOp::Cut,
        Participants::Fixed(vec![body(cube, 0)]),
    );
    let fillet = d
        .add_feature(
            "Rundung 1",
            FeatureKind::Verrunden {
                body: body(ext, 0),
                edges: vec![edge],
                art: BlendArt::Rundung { radius: 2.0 },
                tangentenkette: true,
            },
        )
        .unwrap();
    assert_eq!(status(&d, fillet), FeatureStatus::Ok);
    assert_eq!(visible(&d), vec![body(fillet, 0)]);
    assert_eq!(d.body_key(body(fillet, 0)), d.body_key(body(cube, 0)));
    let v_before = volume(d.body(body(fillet, 0)).unwrap());
    // Tieferer Startversatz und längere Extrusion: das Loch bleibt durchgehend.
    d.update(ext, |k| {
        if let FeatureKind::Extrude { height, .. } = k {
            *height = 40.0;
        }
    })
    .unwrap();
    assert_eq!(status(&d, ext), FeatureStatus::Ok);
    assert_eq!(status(&d, fillet), FeatureStatus::Ok);
    let v_after = volume(d.body(body(fillet, 0)).unwrap());
    assert!((v_before - v_after).abs() < 1e-3, "{v_before} → {v_after}");
}

// --- Fix-Runde 1 ---------------------------------------------------------------------------

fn verschieben(d: &mut Document, of: BodyRef, delta: DVec3) -> FeatureId {
    d.add_feature("Verschieben 1", FeatureKind::Move { body: of, delta })
        .unwrap()
}

fn move_body(d: &Document, m: FeatureId) -> BodyRef {
    match &d.feature(m).unwrap().kind {
        FeatureKind::Move { body, .. } => *body,
        k => panic!("{k:?}"),
    }
}

fn set_origin(d: &mut Document, f: FeatureId, to: DVec3) {
    d.update(f, |k| {
        if let FeatureKind::Box { origin, .. } = k {
            *origin = to;
        }
    })
    .unwrap();
}

/// Prüfbericht Punkt 1: A steht vor B; die Auto-Extrusion schneidet erst nur B, ein späteres
/// Verschieben meint B. Trifft das Werkzeug danach auch A, wechseln die Plätze; der Bezug folgt
/// der Kennung von B (nie still A).
#[test]
fn later_ref_follows_body_key_when_auto_slots_change() {
    let mut d = Document::new();
    let a = quader(
        &mut d,
        "Quader 1",
        DVec3::splat(10.0),
        DVec3::new(50.0, 0.0, 0.0),
    );
    let b = quader(&mut d, "Quader 2", DVec3::splat(10.0), DVec3::ZERO);
    let (s, refs) = skizze(&mut d, &[rect(2.0, 2.0, 4.0, 4.0)]);
    let ext = extrusion(&mut d, s, refs, 30.0, BodyOp::Cut, Participants::Auto);
    assert_eq!(d.consumed_by(ext), vec![body(b, 0)]);
    let m = verschieben(&mut d, body(ext, 0), DVec3::new(0.0, 0.0, 100.0));
    assert_eq!(status(&d, m), FeatureStatus::Ok);
    let b_key = d.body_key(body(b, 0));
    assert_eq!(d.body_key(body(m, 0)), b_key);
    // A rückt unter das Werkzeug: Platz 0 ist jetzt A.
    set_origin(&mut d, a, DVec3::new(1.0, 1.0, 0.0));
    assert_eq!(d.consumed_by(ext), vec![body(a, 0), body(b, 0)]);
    assert_eq!(d.body_key(body(ext, 0)), d.body_key(body(a, 0)));
    assert_eq!(status(&d, m), FeatureStatus::Ok);
    assert_eq!(move_body(&d, m), body(ext, 1), "Bezug folgt B");
    assert_eq!(d.body_key(body(m, 0)), b_key);
    // Verschoben ist B (Ecke bei x = 0), A bleibt unten.
    let moved = d.body(body(m, 0)).unwrap();
    assert!(moved.vertices.iter().all(|(_, v)| v.point.z >= 99.0));
    assert!(moved.vertices.iter().any(|(_, v)| v.point.x.abs() < 1e-9));
    assert!(visible(&d).contains(&body(ext, 0)));
    // Zurück: A wieder weg, der Bezug folgt B auf Platz 0.
    set_origin(&mut d, a, DVec3::new(50.0, 0.0, 0.0));
    assert_eq!(status(&d, m), FeatureStatus::Ok);
    assert_eq!(move_body(&d, m), body(ext, 0));
    d.check_invariants().unwrap();
}

/// Verbinden mit `Auto`: Zuerst ist nur B beteiligt; kommt A (davor in der Zeitleiste) hinzu,
/// geht B in der Vereinigung auf dem Platz von A auf. Der spätere Bezug folgt in die Vereinigung.
#[test]
fn later_ref_follows_into_join_when_slot_changes() {
    let mut d = Document::new();
    let a = quader(
        &mut d,
        "Quader 1",
        DVec3::splat(10.0),
        DVec3::new(-60.0, 0.0, 0.0),
    );
    let b = quader(
        &mut d,
        "Quader 2",
        DVec3::splat(10.0),
        DVec3::new(20.0, 0.0, 0.0),
    );
    let (s, refs) = skizze(&mut d, &[rect(5.0, 2.0, 25.0, 8.0)]);
    let ext = extrusion(&mut d, s, refs, 30.0, BodyOp::Join, Participants::Auto);
    assert_eq!(d.consumed_by(ext), vec![body(b, 0)]);
    let m = verschieben(&mut d, body(ext, 0), DVec3::new(0.0, 0.0, 100.0));
    assert_eq!(status(&d, m), FeatureStatus::Ok);
    set_origin(&mut d, a, DVec3::ZERO);
    assert_eq!(d.consumed_by(ext), vec![body(a, 0), body(b, 0)]);
    assert_eq!(d.body_key(body(ext, 0)), d.body_key(body(a, 0)));
    assert_eq!(status(&d, m), FeatureStatus::Ok);
    assert_eq!(
        move_body(&d, m),
        body(ext, 0),
        "B ist in der Vereinigung aufgegangen"
    );
    assert_volume(d.body(body(m, 0)).unwrap(), 5000.0);
    // A wieder weg: Der Bezug meint weiter B.
    set_origin(&mut d, a, DVec3::new(-60.0, 0.0, 0.0));
    assert_eq!(status(&d, m), FeatureStatus::Ok);
    assert_eq!(d.body_key(body(m, 0)), d.body_key(body(b, 0)));
}

/// Abgetrennte Stücke haben eine feste Kennung: Zerfällt ein anderer Beteiligter nicht mehr,
/// rutscht das Stück nach vorn, der spätere Bezug folgt ihm.
#[test]
fn later_ref_follows_cut_off_piece() {
    let mut d = Document::new();
    let size = DVec3::new(100.0, 20.0, 20.0);
    let a = quader(&mut d, "Quader 1", size, DVec3::ZERO);
    let b = quader(&mut d, "Quader 2", size, DVec3::new(0.0, 40.0, 0.0));
    let (s, refs) = skizze(&mut d, &[rect(28.0, -5.0, 30.0, 65.0)]);
    let ext = extrusion(
        &mut d,
        s,
        refs,
        30.0,
        BodyOp::Cut,
        Participants::Fixed(vec![body(a, 0), body(b, 0)]),
    );
    assert_eq!(visible(&d).len(), 4);
    // Das Stück von B steht hinter dem Stück von A.
    let piece_b = d.body_key(body(ext, 3));
    assert_ne!(piece_b, d.body_key(body(ext, 2)));
    let m = verschieben(&mut d, body(ext, 3), DVec3::new(0.0, 0.0, 100.0));
    assert_eq!(status(&d, m), FeatureStatus::Ok);
    // A rückt aus dem Schlitz: A zerfällt nicht mehr (unverändert mit Warnung).
    set_origin(&mut d, a, DVec3::new(200.0, 0.0, 0.0));
    assert_eq!(status(&d, ext), FeatureStatus::Ok);
    assert_eq!(visible(&d).len(), 3);
    assert_eq!(status(&d, m), FeatureStatus::Ok);
    assert_eq!(move_body(&d, m), body(ext, 2));
    assert_eq!(d.body_key(body(m, 0)), piece_b);
    assert_volume(d.body(body(m, 0)).unwrap(), 28.0 * 400.0);
}

/// Gibt es die gemerkte Kennung unter den Ergebnissen nicht mehr, wird das spätere Feature
/// rot, mit dem Namen des Körpers.
#[test]
fn lost_body_key_is_an_error_at_the_later_feature() {
    let mut d = Document::new();
    let a = quader(
        &mut d,
        "Quader 1",
        DVec3::splat(10.0),
        DVec3::new(0.0, 20.0, 0.0),
    );
    let b = quader(&mut d, "Quader 2", DVec3::splat(10.0), DVec3::ZERO);
    let (s, refs) = skizze(&mut d, &[rect(2.0, 2.0, 4.0, 24.0)]);
    let ext = extrusion(
        &mut d,
        s,
        refs,
        30.0,
        BodyOp::Cut,
        Participants::Fixed(vec![body(b, 0)]),
    );
    let m = verschieben(&mut d, body(ext, 0), DVec3::new(0.0, 0.0, 100.0));
    assert_eq!(status(&d, m), FeatureStatus::Ok);
    let to_a = |d: &mut Document| {
        d.update(ext, |k| {
            if let FeatureKind::Extrude {
                options: Some(o), ..
            } = k
            {
                o.participants = Participants::Fixed(vec![body(a, 0)]);
            }
        })
        .unwrap();
    };
    // Handtest F4 (wie Fusion): B liegt wieder unverändert vor der Extrusion, der Bezug folgt B.
    let mut follow = d.clone();
    to_a(&mut follow);
    assert_eq!(status(&follow, ext), FeatureStatus::Ok);
    assert_eq!(status(&follow, m), FeatureStatus::Ok);
    assert_eq!(
        move_body(&follow, m),
        body(b, 0),
        "folgt dem freien Ausgangskörper"
    );
    // Gibt es B an dieser Stelle gar nicht (unterdrückt), ist das ein Fehler am späteren
    // Feature, nie still A.
    d.set_suppressed(b, true).unwrap();
    to_a(&mut d);
    assert_eq!(status(&d, ext), FeatureStatus::Ok);
    assert_error_contains(&d, m, &tr!("feature-body-key-lost", name = "Quader 2"));
    assert_eq!(move_body(&d, m), body(ext, 0), "nichts still umgehängt");
    // Auch beim nächsten Rechnen bleibt der Fehler (kein stilles Weiterrechnen).
    d.recompute();
    assert!(matches!(status(&d, m), FeatureStatus::Error(_)));
    // Ist B wieder da, rechnet es wieder.
    d.set_suppressed(b, false).unwrap();
    assert_eq!(status(&d, m), FeatureStatus::Ok);
}

/// Prüfbericht Punkt 2: Ein kleiner echter Schnitt (0,8 × 0,8 × 2 mm in 200 × 200 × 50) zählt.
#[test]
fn small_hole_in_large_body_is_cut() {
    for auto in [true, false] {
        let mut d = Document::new();
        let big = quader(
            &mut d,
            "Quader 1",
            DVec3::new(200.0, 200.0, 50.0),
            DVec3::ZERO,
        );
        let (s, refs) = skizze(&mut d, &[rect(100.0, 100.0, 100.8, 100.8)]);
        let participants = if auto {
            Participants::Auto
        } else {
            Participants::Fixed(vec![body(big, 0)])
        };
        let ext = extrusion(&mut d, s, refs, 7.0, BodyOp::Cut, participants);
        assert_eq!(status(&d, ext), FeatureStatus::Ok);
        assert!(d.feature(ext).unwrap().warning().is_none());
        assert_eq!(d.consumed_by(ext), vec![body(big, 0)]);
        let v = volume(d.body(body(ext, 0)).unwrap());
        assert!((2_000_000.0 - v - 1.28).abs() < 1e-3, "{v}");
    }
}

/// Prüfbericht Punkt 4: Verbinden hängt nicht von der Reihenfolge ab. C berührt nur D, nicht
/// das Werkzeug: Bei `Auto` bleibt C draußen, bei fester Liste bleibt C unverändert (Warnung).
#[test]
fn join_does_not_depend_on_order() {
    for c_first in [true, false] {
        for auto in [true, false] {
            let mut d = Document::new();
            let c_at = DVec3::new(8.0, 0.0, 0.0);
            let (c, dd) = if c_first {
                let c = quader(&mut d, "Quader C", DVec3::splat(10.0), c_at);
                (
                    c,
                    quader(&mut d, "Quader D", DVec3::splat(10.0), DVec3::ZERO),
                )
            } else {
                let dd = quader(&mut d, "Quader D", DVec3::splat(10.0), DVec3::ZERO);
                (quader(&mut d, "Quader C", DVec3::splat(10.0), c_at), dd)
            };
            let (s, refs) = skizze(&mut d, &[rect(2.0, 2.0, 4.0, 4.0)]);
            let participants = if auto {
                Participants::Auto
            } else if c_first {
                Participants::Fixed(vec![body(c, 0), body(dd, 0)])
            } else {
                Participants::Fixed(vec![body(dd, 0), body(c, 0)])
            };
            let ext = extrusion(&mut d, s, refs, 30.0, BodyOp::Join, participants);
            let case = format!("c_first {c_first} auto {auto}");
            assert_eq!(status(&d, ext), FeatureStatus::Ok, "{case}");
            let joined = (0..2)
                .map(|i| body(ext, i))
                .find(|r| d.body(*r).is_some() && d.body_key(*r) == d.body_key(body(dd, 0)))
                .unwrap();
            // D + Werkzeug 2 × 2 × 30 − Überlappung 2 × 2 × 10.
            assert_volume(d.body(joined).unwrap(), 1000.0 + 80.0);
            if auto {
                assert_eq!(d.consumed_by(ext), vec![body(dd, 0)], "{case}");
                assert!(visible(&d).contains(&body(c, 0)), "{case}");
            } else {
                assert!(d.feature(ext).unwrap().warning().is_some(), "{case}");
                let other = (0..2).map(|i| body(ext, i)).find(|r| *r != joined).unwrap();
                assert_eq!(d.body_key(other), d.body_key(body(c, 0)), "{case}");
                assert_volume(d.body(other).unwrap(), 1000.0);
            }
        }
    }
}

// --- Fix-Runde 2 ---------------------------------------------------------------------------

/// Der stille Pfad aus der Nachprüfung: Verschieben M (auf B) ist unterdrückt, während A unter
/// das Werkzeug rückt; danach gehen die Kennungen über das Bild (Laden bzw. Rückgängig über den
/// vollen Weg). Eingeschaltet folgt M weiter B.
fn suppressed_consumer_model() -> (Document, [FeatureId; 4]) {
    let mut d = Document::new();
    let a = quader(
        &mut d,
        "Quader 1",
        DVec3::splat(10.0),
        DVec3::new(50.0, 0.0, 0.0),
    );
    let b = quader(&mut d, "Quader 2", DVec3::splat(10.0), DVec3::ZERO);
    let (s, refs) = skizze(&mut d, &[rect(2.0, 2.0, 4.0, 4.0)]);
    let ext = extrusion(&mut d, s, refs, 30.0, BodyOp::Cut, Participants::Auto);
    let m = verschieben(&mut d, body(ext, 0), DVec3::new(0.0, 0.0, 100.0));
    assert_eq!(status(&d, m), FeatureStatus::Ok);
    d.set_suppressed(m, true).unwrap();
    set_origin(&mut d, a, DVec3::new(1.0, 1.0, 0.0));
    assert_eq!(d.body_key(body(ext, 0)), d.body_key(body(a, 0)));
    assert_eq!(
        move_body(&d, m),
        body(ext, 0),
        "unterdrückt: nicht umgehängt"
    );
    (d, [a, b, ext, m])
}

fn assert_follows_b(d: &mut Document, [_, b, ext, m]: [FeatureId; 4]) {
    d.set_suppressed(m, false).unwrap();
    assert_eq!(status(d, m), FeatureStatus::Ok);
    assert_eq!(move_body(d, m), body(ext, 1), "M folgt B");
    assert_eq!(d.body_key(body(m, 0)), d.body_key(body(b, 0)));
}

#[test]
fn body_keys_survive_a_rebuild_from_the_snapshot() {
    let (d, ids) = suppressed_consumer_model();
    let snap = d.snapshot();
    let m = snap.features.iter().find(|f| f.id == ids[3]).unwrap();
    assert_eq!(m.body_keys.len(), 1, "Kennung steht im Bild");
    let mut d2 = Document::from_snapshot(snap, 0.05).unwrap();
    assert_follows_b(&mut d2, ids);
}

#[test]
fn body_keys_survive_undo_and_redo() {
    let (mut d, ids) = suppressed_consumer_model();
    let before = d.snapshot();
    // Eine Modelländerung und zurück über den vollen Weg (Rückgängig/Wiederholen).
    d.update(ids[0], |k| {
        if let FeatureKind::Box { size, .. } = k {
            *size = DVec3::splat(11.0);
        }
    })
    .unwrap();
    let after = d.snapshot();
    assert_eq!(d.restore(before).unwrap(), RestoreKind::Full);
    assert_eq!(d.restore(after.clone()).unwrap(), RestoreKind::Full);
    assert_follows_b(&mut d, ids);
    // Alte Dokumente ohne Bezug auf eine Extrusion mit Operation haben keine Kennungen im Bild.
    let mut plain = Document::new();
    let q = quader(&mut plain, "Quader 1", DVec3::splat(10.0), DVec3::ZERO);
    verschieben(&mut plain, body(q, 0), DVec3::X);
    assert!(
        plain
            .snapshot()
            .features
            .iter()
            .all(|f| f.body_keys.is_empty())
    );
}

/// Nachprüfung Punkt 2: Ändert der Nutzer nur einen Bezug, bleibt der verlorene andere ein Fehler.
#[test]
fn changing_one_ref_keeps_the_lost_other_as_error() {
    let mut d = Document::new();
    let a = quader(
        &mut d,
        "Quader 1",
        DVec3::splat(10.0),
        DVec3::new(0.0, 20.0, 0.0),
    );
    let b = quader(&mut d, "Quader 2", DVec3::splat(10.0), DVec3::ZERO);
    let c = quader(
        &mut d,
        "Quader 3",
        DVec3::splat(4.0),
        DVec3::new(8.0, 8.0, 8.0),
    );
    let e = quader(
        &mut d,
        "Quader 4",
        DVec3::splat(4.0),
        DVec3::new(8.0, 0.0, 8.0),
    );
    let (s, refs) = skizze(&mut d, &[rect(2.0, 2.0, 4.0, 24.0)]);
    let ext = extrusion(
        &mut d,
        s,
        refs,
        30.0,
        BodyOp::Cut,
        Participants::Fixed(vec![body(b, 0)]),
    );
    let u = d
        .add_feature(
            "Kombinieren 1",
            FeatureKind::Boolean {
                target: body(ext, 0),
                tool: body(c, 0),
                op: BoolOp::Union,
            },
        )
        .unwrap();
    assert_eq!(status(&d, u), FeatureStatus::Ok);
    // B gibt es an dieser Stelle gar nicht (unterdrückt; sonst folgte das Ziel B, Handtest F4).
    d.set_suppressed(b, true).unwrap();
    d.update(ext, |k| {
        if let FeatureKind::Extrude {
            options: Some(o), ..
        } = k
        {
            o.participants = Participants::Fixed(vec![body(a, 0)]);
        }
    })
    .unwrap();
    let lost = tr!("feature-body-key-lost", name = "Quader 2");
    assert_error_contains(&d, u, &lost);
    // Nur das Werkzeug wird neu gewählt: Das Ziel bleibt ein Fehler.
    d.update(u, |k| {
        if let FeatureKind::Boolean { tool, .. } = k {
            *tool = body(e, 0);
        }
    })
    .unwrap();
    assert_error_contains(&d, u, &lost);
    d.recompute();
    assert_error_contains(&d, u, &lost);
}

/// Nachprüfung Punkt 5: Platzwechsel beim Verbinden mit fester Liste. Erst berührt nur B (A
/// bleibt mit Warnung auf Platz 0, die Vereinigung mit B liegt auf Platz 1); rückt A unter das
/// Werkzeug, liegt die Vereinigung auf Platz 0 und B ist darin aufgegangen. Der Bezug folgt.
#[test]
fn later_ref_follows_join_slot_change_with_fixed_list() {
    let mut d = Document::new();
    let a = quader(
        &mut d,
        "Quader 1",
        DVec3::splat(10.0),
        DVec3::new(-60.0, 0.0, 0.0),
    );
    let b = quader(
        &mut d,
        "Quader 2",
        DVec3::splat(10.0),
        DVec3::new(20.0, 0.0, 0.0),
    );
    let (s, refs) = skizze(&mut d, &[rect(5.0, 2.0, 25.0, 8.0)]);
    let ext = extrusion(
        &mut d,
        s,
        refs,
        30.0,
        BodyOp::Join,
        Participants::Fixed(vec![body(a, 0), body(b, 0)]),
    );
    assert!(d.feature(ext).unwrap().warning().is_some());
    assert_eq!(d.body_key(body(ext, 1)), d.body_key(body(b, 0)));
    let m = verschieben(&mut d, body(ext, 1), DVec3::new(0.0, 0.0, 100.0));
    assert_eq!(status(&d, m), FeatureStatus::Ok);
    set_origin(&mut d, a, DVec3::ZERO);
    assert!(d.feature(ext).unwrap().warning().is_none());
    assert_eq!(visible(&d), vec![body(m, 0)]);
    assert_eq!(status(&d, m), FeatureStatus::Ok);
    assert_eq!(
        move_body(&d, m),
        body(ext, 0),
        "B ist in der Vereinigung aufgegangen"
    );
    assert_volume(d.body(body(m, 0)).unwrap(), 5000.0);
    // A wieder weg: zurück auf Platz 1 (B).
    set_origin(&mut d, a, DVec3::new(-60.0, 0.0, 0.0));
    assert_eq!(status(&d, m), FeatureStatus::Ok);
    assert_eq!(move_body(&d, m), body(ext, 1));
}

// --- Task 7: Umstellen der Operation ------------------------------------------------------

fn set_op(d: &mut Document, ext: FeatureId, op: BodyOp, participants: Participants) {
    d.update(ext, |k| {
        if let FeatureKind::Extrude {
            options: Some(o), ..
        } = k
        {
            o.op = op;
            o.participants = participants;
        }
    })
    .unwrap();
}

/// Ledger-Entscheidung 19: Verschieben M auf den neuen Körper der Extrusion ist unterdrückt und
/// geht über das Bild (Laden bzw. voller Neubau). Wird die Extrusion danach zu Ausschneiden, ist
/// M eingeschaltet ein Fehler und verschiebt nie den ausgeschnittenen Quader.
#[test]
fn new_body_switched_to_cut_after_rebuild_never_moves_another_body() {
    let mut d = Document::new();
    let b = quader(&mut d, "Quader 1", DVec3::splat(10.0), DVec3::ZERO);
    let (s, refs) = skizze(&mut d, &[rect(2.0, 2.0, 4.0, 4.0)]);
    let ext = extrusion(
        &mut d,
        s,
        refs,
        30.0,
        BodyOp::NewBody,
        Participants::default(),
    );
    let m = verschieben(&mut d, body(ext, 0), DVec3::new(0.0, 0.0, 100.0));
    assert_eq!(status(&d, m), FeatureStatus::Ok);
    d.set_suppressed(m, true).unwrap();
    let snap = d.snapshot();
    let ms = snap.features.iter().find(|f| f.id == m).unwrap();
    assert!(ms.body_keys.is_empty(), "alte Dokumente bleiben bytegleich");
    let mut d = Document::from_snapshot(snap, 0.05).unwrap();
    set_op(
        &mut d,
        ext,
        BodyOp::Cut,
        Participants::Fixed(vec![body(b, 0)]),
    );
    assert_eq!(status(&d, ext), FeatureStatus::Ok);
    // Die Kennung aus der Zeit als neuer Körper geht mit Bild und Datei.
    let snap = d.snapshot();
    let ms = snap.features.iter().find(|f| f.id == m).unwrap();
    assert_eq!(ms.body_keys.len(), 1);
    let mut d = Document::from_snapshot(snap, 0.05).unwrap();
    d.set_suppressed(m, false).unwrap();
    assert_error_contains(&d, m, &tr!("feature-body-key-lost", name = "Extrusion 1"));
    assert_eq!(move_body(&d, m), body(ext, 0), "nichts still umgehängt");
}

/// Umgekehrt: Aus Ausschneiden wird „Neuer Körper“. Der spätere Bezug meinte den
/// ausgeschnittenen Quader und nimmt nie still den neuen Werkzeugkörper an Platz 0, auch nach
/// dem Laden nicht: Er folgt dem nun unveränderten Quader (Handtest F4, wie Fusion).
#[test]
fn cut_switched_to_new_body_never_retargets_silently() {
    let mut d = Document::new();
    let b = quader(&mut d, "Quader 1", DVec3::splat(10.0), DVec3::ZERO);
    let (s, refs) = skizze(&mut d, &[rect(2.0, 2.0, 4.0, 4.0)]);
    let ext = extrusion(
        &mut d,
        s,
        refs,
        30.0,
        BodyOp::Cut,
        Participants::Fixed(vec![body(b, 0)]),
    );
    let m = verschieben(&mut d, body(ext, 0), DVec3::new(0.0, 0.0, 100.0));
    assert_eq!(status(&d, m), FeatureStatus::Ok);
    set_op(&mut d, ext, BodyOp::NewBody, Participants::default());
    assert_eq!(status(&d, ext), FeatureStatus::Ok);
    assert_eq!(status(&d, m), FeatureStatus::Ok);
    assert_eq!(move_body(&d, m), body(b, 0), "nie der neue Werkzeugkörper");
    let d = Document::from_snapshot(d.snapshot(), 0.05).unwrap();
    assert_eq!(status(&d, m), FeatureStatus::Ok);
    assert_eq!(move_body(&d, m), body(b, 0));
}

/// Hülle des Werkzeugs und berührte Körper für den Vorschlag der Operation.
#[test]
fn tool_bounds_and_touched_bodies() {
    let mut d = Document::new();
    let b = quader(&mut d, "Quader 1", DVec3::splat(10.0), DVec3::ZERO);
    quader(
        &mut d,
        "Quader 2",
        DVec3::splat(10.0),
        DVec3::new(50.0, 0.0, 0.0),
    );
    let (s, refs) = skizze(&mut d, &[rect(2.0, 2.0, 4.0, 4.0)]);
    let kind = FeatureKind::Extrude {
        sketch: s,
        profiles: ProfileSel::Refs(refs),
        height: 30.0,
        taper: 0.0,
        options: Some(Box::new(ExtrudeOptions {
            start: ExtrudeStart::Offset(-5.0),
            ..Default::default()
        })),
    };
    let (lo, hi) = extrude_tool_bounds(&d, &kind, None).unwrap();
    assert!((lo - DVec3::new(2.0, 2.0, -5.0)).length() < 1e-6, "{lo:?}");
    assert!((hi - DVec3::new(4.0, 4.0, 25.0)).length() < 1e-6, "{hi:?}");
    assert_eq!(
        extrude_touched_bodies(&d, &kind, None).unwrap(),
        vec![body(b, 0)]
    );
    // Vor dem ersten Quader gibt es keinen Körper.
    assert!(
        extrude_touched_bodies(&d, &kind, Some(b))
            .unwrap()
            .is_empty()
    );
    assert!(
        extrude_tool_bounds(
            &d,
            &FeatureKind::Box {
                size: DVec3::ONE,
                origin: DVec3::ZERO
            },
            None
        )
        .is_err()
    );
}

// --- Task 7 Fix-Runde 1: Gegenrichtung ohne gemerkte Kennung -----------------------------

/// Ausschneiden mit fester Liste `[A, B]`, Verschieben M auf B (Platz 1), unterdrückt; im Bild
/// fehlt M die gemerkte Kennung (nie gelungen gerechnet bzw. ältere Datei). Liefert das aus dem
/// Bild neu gebaute Dokument.
fn unpinned_consumer_model() -> (Document, [FeatureId; 4]) {
    let mut d = Document::new();
    let a = quader(
        &mut d,
        "Quader 1",
        DVec3::splat(10.0),
        DVec3::new(0.0, 20.0, 0.0),
    );
    let b = quader(&mut d, "Quader 2", DVec3::splat(10.0), DVec3::ZERO);
    let (s, refs) = skizze(&mut d, &[rect(2.0, 2.0, 4.0, 24.0)]);
    let ext = extrusion(
        &mut d,
        s,
        refs,
        30.0,
        BodyOp::Cut,
        Participants::Fixed(vec![body(a, 0), body(b, 0)]),
    );
    let m = verschieben(&mut d, body(ext, 1), DVec3::new(0.0, 0.0, 100.0));
    assert_eq!(status(&d, m), FeatureStatus::Ok);
    d.set_suppressed(m, true).unwrap();
    let mut snap = d.snapshot();
    snap.features
        .iter_mut()
        .find(|f| f.id == m)
        .unwrap()
        .body_keys
        .clear();
    (Document::from_snapshot(snap, 0.05).unwrap(), [a, b, ext, m])
}

/// Andere Reihenfolge der Beteiligten: Ohne Eintrag nähme M still A (jetzt Platz 1); mit der vor
/// der Änderung gemerkten Kennung folgt M B auf Platz 0.
#[test]
fn reordered_participants_pin_unremembered_consumer() {
    let (mut d, [a, b, ext, m]) = unpinned_consumer_model();
    set_op(
        &mut d,
        ext,
        BodyOp::Cut,
        Participants::Fixed(vec![body(b, 0), body(a, 0)]),
    );
    d.set_suppressed(m, false).unwrap();
    assert_eq!(status(&d, m), FeatureStatus::Ok);
    assert_eq!(move_body(&d, m), body(ext, 0), "M folgt B");
    assert_eq!(d.body_key(body(m, 0)), d.body_key(body(b, 0)));
}

/// Operation → Neuer Körper ohne Eintrag: M folgt B (vor der Änderung gemerkt), nie still dem
/// neuen Werkzeugkörper an Platz 1.
#[test]
fn cut_to_new_body_pins_unremembered_consumer() {
    let (mut d, [_, b, ext, m]) = unpinned_consumer_model();
    set_op(&mut d, ext, BodyOp::NewBody, Participants::default());
    d.set_suppressed(m, false).unwrap();
    assert_eq!(status(&d, m), FeatureStatus::Ok);
    assert_eq!(move_body(&d, m), body(b, 0));
}

// --- Abschluss-Fixwelle I2: ausdrückliche Neuwahl ersetzt die gemerkte Kennung ------------

/// Feste Beteiligte B → A: Das spätere Verschieben auf (E, 0) meinte B und wird ein Fehler. Ein
/// Bearbeiten ohne Berühren des Bezugs lässt den Fehler stehen; wählt der Nutzer (E, 0)
/// ausdrücklich neu, meint der Bezug den Körper dort (A) und rechnet.
#[test]
fn explicit_repick_of_same_slot_replaces_lost_key() {
    let mut d = Document::new();
    let a = quader(
        &mut d,
        "Quader 1",
        DVec3::splat(10.0),
        DVec3::new(0.0, 20.0, 0.0),
    );
    let b = quader(&mut d, "Quader 2", DVec3::splat(10.0), DVec3::ZERO);
    let (s, refs) = skizze(&mut d, &[rect(2.0, 2.0, 4.0, 24.0)]);
    let ext = extrusion(
        &mut d,
        s,
        refs,
        30.0,
        BodyOp::Cut,
        Participants::Fixed(vec![body(b, 0)]),
    );
    let m = verschieben(&mut d, body(ext, 0), DVec3::new(0.0, 0.0, 100.0));
    assert_eq!(status(&d, m), FeatureStatus::Ok);
    // B gibt es an dieser Stelle gar nicht (unterdrückt; sonst folgte der Bezug B, Handtest F4).
    d.set_suppressed(b, true).unwrap();
    set_op(
        &mut d,
        ext,
        BodyOp::Cut,
        Participants::Fixed(vec![body(a, 0)]),
    );
    let lost = tr!("feature-body-key-lost", name = "Quader 2");
    assert_error_contains(&d, m, &lost);
    // Bearbeiten ohne Berühren des Bezugs (nur der Weg): der Fehler bleibt.
    let set_delta = |k: &mut FeatureKind| {
        if let FeatureKind::Move { delta, .. } = k {
            *delta = DVec3::new(0.0, 0.0, 50.0);
        }
    };
    d.update(m, set_delta).unwrap();
    assert_error_contains(&d, m, &lost);
    d.update_with_formulas_repicked(m, |_| {}, Formulas::default(), &[])
        .unwrap();
    assert_error_contains(&d, m, &lost);
    // Ausdrückliche Neuwahl desselben Platzes: Ok auf A.
    d.update_with_formulas_repicked(
        m,
        |k| {
            if let FeatureKind::Move { body: r, .. } = k {
                *r = body(ext, 0);
            }
        },
        Formulas::default(),
        &[body(ext, 0)],
    )
    .unwrap();
    assert_eq!(status(&d, m), FeatureStatus::Ok);
    assert_eq!(move_body(&d, m), body(ext, 0));
    assert_eq!(
        d.remembered_body_key(m, body(ext, 0)),
        Some(d.body_key(body(a, 0)))
    );
    // A verschoben: z ∈ [50, 60].
    let moved = d.body(body(m, 0)).unwrap();
    let zs: Vec<f64> = moved.vertices.iter().map(|(_, v)| v.point.z).collect();
    let lo = zs.iter().cloned().fold(f64::MAX, f64::min);
    assert!((lo - 50.0).abs() < 1e-9, "{lo}");
    let ys = moved.vertices.iter().map(|(_, v)| v.point.y);
    assert!(ys.fold(f64::MAX, f64::min) >= 20.0 - 1e-9, "A, nicht B");
    d.recompute();
    assert_eq!(status(&d, m), FeatureStatus::Ok);
}

// --- Abschluss-Fixwelle I3: berührte Körper topologisch statt über die Hülle --------------

/// Ring (Quader 30 × 30 × 10 mit Loch 10 × 10) und eine zweite Skizze; liefert Dokument, Ring
/// und Skizze mit dem Rechteck `inner`.
fn ring_with_sketch(
    inner: (DVec2, DVec2),
) -> (
    Document,
    BodyRef,
    FeatureId,
    Vec<planora_sketch::ProfileRef>,
) {
    let mut d = Document::new();
    let q = quader(
        &mut d,
        "Quader 1",
        DVec3::new(30.0, 30.0, 10.0),
        DVec3::ZERO,
    );
    let (s, refs) = skizze(&mut d, &[rect(10.0, 10.0, 20.0, 20.0)]);
    let hole = extrusion(
        &mut d,
        s,
        refs,
        30.0,
        BodyOp::Cut,
        Participants::Fixed(vec![body(q, 0)]),
    );
    assert_eq!(status(&d, hole), FeatureStatus::Ok);
    let (s2, refs2) = skizze(&mut d, &[inner]);
    (d, body(hole, 0), s2, refs2)
}

fn probe_kind(s: FeatureId, refs: Vec<planora_sketch::ProfileRef>, op: BodyOp) -> FeatureKind {
    FeatureKind::Extrude {
        sketch: s,
        profiles: ProfileSel::Refs(refs),
        height: 30.0,
        taper: 0.0,
        options: Some(Box::new(ExtrudeOptions {
            start: ExtrudeStart::Offset(-5.0),
            op,
            ..Default::default()
        })),
    }
}

/// Das Werkzeug läuft frei durch das Loch: Die Hüllen treffen sich, berührt ist der Ring nicht.
#[test]
fn ring_around_tool_in_its_hole_is_not_touched() {
    let (d, ring, s, refs) = ring_with_sketch(rect(12.0, 12.0, 18.0, 18.0));
    for op in [
        BodyOp::NewBody,
        BodyOp::Join,
        BodyOp::Cut,
        BodyOp::Intersect,
    ] {
        let kind = probe_kind(s, refs.clone(), op);
        let (lo, hi) = extrude_tool_bounds(&d, &kind, None).unwrap();
        assert!(lo.x > 0.0 && hi.x < 30.0, "Hülle liegt im Ring");
        assert_eq!(
            extrude_touched_bodies(&d, &kind, None).unwrap(),
            Vec::<BodyRef>::new(),
            "{op:?}: {ring:?} nicht berührt"
        );
    }
}

/// Greift das Werkzeug in den Ring, ist er berührt.
#[test]
fn tool_cutting_into_ring_touches_it() {
    let (d, ring, s, refs) = ring_with_sketch(rect(5.0, 12.0, 15.0, 18.0));
    for op in [
        BodyOp::NewBody,
        BodyOp::Join,
        BodyOp::Cut,
        BodyOp::Intersect,
    ] {
        assert_eq!(
            extrude_touched_bodies(&d, &probe_kind(s, refs.clone(), op), None).unwrap(),
            vec![ring],
            "{op:?}"
        );
    }
}

/// Fläche an Fläche: Beim Verbinden zählt die Berührung, beim Ausschneiden nicht (nichts wird
/// weggenommen).
#[test]
fn face_contact_touches_for_join_but_not_for_cut() {
    let (d, ring, s, refs) = ring_with_sketch(rect(10.0, 12.0, 15.0, 18.0));
    assert_eq!(
        extrude_touched_bodies(&d, &probe_kind(s, refs.clone(), BodyOp::Join), None).unwrap(),
        vec![ring]
    );
    assert!(
        extrude_touched_bodies(&d, &probe_kind(s, refs, BodyOp::Cut), None)
            .unwrap()
            .is_empty()
    );
}

/// Handtest 2, H1: Das Werkzeug sitzt Fläche an Fläche auf Quader 2; Quader 3 daneben (Deckfläche
/// bündig) berührt es nur an einer Kante. Wie in Fusion zählt auch die Kante als Berührung.
fn edge_neighbour_model() -> (Document, FeatureId, FeatureId, FeatureKind) {
    let mut d = Document::new();
    let size = DVec3::new(20.0, 20.0, 10.0);
    let q2 = quader(&mut d, "Quader 2", size, DVec3::new(0.0, 0.0, -10.0));
    let q3 = quader(&mut d, "Quader 3", size, DVec3::new(20.0, 0.0, -10.0));
    let (s, refs) = skizze(&mut d, &[rect(0.0, 0.0, 20.0, 20.0)]);
    let kind = FeatureKind::Extrude {
        sketch: s,
        profiles: ProfileSel::Refs(refs),
        height: 10.0,
        taper: 0.0,
        options: Some(Box::new(ExtrudeOptions {
            op: BodyOp::Join,
            ..Default::default()
        })),
    };
    (d, q2, q3, kind)
}

#[test]
fn edge_contact_of_a_neighbour_counts_as_touch() {
    let (d, q2, q3, kind) = edge_neighbour_model();
    assert_eq!(
        extrude_touched_bodies(&d, &kind, None).unwrap(),
        vec![body(q2, 0), body(q3, 0)]
    );
}

fn with_participants(kind: &FeatureKind, participants: Participants) -> FeatureKind {
    let mut kind = kind.clone();
    if let FeatureKind::Extrude {
        options: Some(o), ..
    } = &mut kind
    {
        o.participants = participants;
    }
    kind
}

/// Fusion: Verbinden nimmt den Nachbarn an der Kante mit auf, ein Körper aus Quader 2, Quader 3
/// und Werkzeug. Nur Quader 2 fest gewählt: Quader 3 bleibt, wie er ist.
#[test]
fn join_with_edge_touching_neighbour_joins_both() {
    let (d0, q2, q3, kind) = edge_neighbour_model();
    for (participants, volumes) in [
        (Participants::Auto, vec![12000.0]),
        (
            Participants::Fixed(vec![body(q2, 0), body(q3, 0)]),
            vec![12000.0],
        ),
        (Participants::Fixed(vec![body(q2, 0)]), vec![8000.0, 4000.0]),
    ] {
        let mut d = d0.clone();
        let e = d
            .add_feature(
                "Extrusion 1",
                with_participants(&kind, participants.clone()),
            )
            .unwrap();
        assert_eq!(status(&d, e), FeatureStatus::Ok, "{participants:?}");
        assert!(
            d.feature(e).unwrap().warning().is_none(),
            "{participants:?}"
        );
        let mut vols: Vec<f64> = d.visible_bodies().iter().map(|v| volume(v.solid)).collect();
        vols.sort_by(|a, b| b.total_cmp(a));
        assert_eq!(vols.len(), volumes.len(), "{participants:?}: {vols:?}");
        for (v, expected) in vols.iter().zip(&volumes) {
            assert!((v - expected).abs() < 1e-3, "{participants:?}: {vols:?}");
        }
        // Der Körper mit dem Werkzeug behält die Kennung von Quader 2.
        assert_eq!(d.body_key(body(e, 0)), d.body_key(body(q2, 0)));
        assert_volume(d.body(body(e, 0)).unwrap(), volumes[0]);
        d.check_invariants().unwrap();
    }
}

/// Review I1: Eine Skizze mit zwei getrennten Rechtecken. Das eine sitzt Fläche an Fläche auf
/// Quader 2, das andere liegt daneben und berührt Quader 2 nur an dessen oberer Kante (x = 20).
/// Die Kante des einen Werkzeugs darf die Flächenberührung des anderen nicht verdecken.
fn two_tools_model() -> (Document, FeatureId, FeatureKind) {
    let mut d = Document::new();
    let q2 = quader(
        &mut d,
        "Quader 2",
        DVec3::new(20.0, 20.0, 10.0),
        DVec3::new(0.0, 0.0, -10.0),
    );
    let (s, refs) = skizze(
        &mut d,
        &[rect(2.0, 2.0, 18.0, 18.0), rect(20.0, 0.0, 40.0, 20.0)],
    );
    assert_eq!(refs.len(), 2);
    let kind = FeatureKind::Extrude {
        sketch: s,
        profiles: ProfileSel::Refs(refs),
        height: 10.0,
        taper: 0.0,
        options: Some(Box::new(ExtrudeOptions {
            op: BodyOp::Join,
            participants: Participants::Auto,
            ..Default::default()
        })),
    };
    (d, q2, kind)
}

#[test]
fn edge_contact_of_one_tool_does_not_hide_face_contact_of_another() {
    let (d, q2, kind) = two_tools_model();
    assert_eq!(
        extrude_touched_bodies(&d, &kind, None).unwrap(),
        vec![body(q2, 0)]
    );
}

#[test]
fn join_with_one_tool_on_the_face_and_one_at_the_edge() {
    let (d0, q2, kind) = two_tools_model();
    for participants in [Participants::Auto, Participants::Fixed(vec![body(q2, 0)])] {
        let mut d = d0.clone();
        let e = d
            .add_feature(
                "Extrusion 1",
                with_participants(&kind, participants.clone()),
            )
            .unwrap();
        assert_eq!(status(&d, e), FeatureStatus::Ok, "{participants:?}");
        assert!(
            d.feature(e).unwrap().warning().is_none(),
            "{participants:?}"
        );
        let vols: Vec<f64> = d.visible_bodies().iter().map(|v| volume(v.solid)).collect();
        // Wie Fusion: Quader 2 mit beiden Werkzeugen ein Körper, auch das an der Kante.
        assert_eq!(vols.len(), 1, "{participants:?}: {vols:?}");
        assert!(
            (vols[0] - (4000.0 + 16.0 * 16.0 * 10.0 + 4000.0)).abs() < 1e-3,
            "{vols:?}"
        );
        assert_eq!(d.body_key(body(e, 0)), d.body_key(body(q2, 0)));
    }
}

/// Review N1: EIN zusammenhängendes Werkzeug (Haken-Profil), das Quader 2 Fläche an Fläche
/// berührt und woanders nur an seinen oberen Kanten (x = 20 und y = 20). Wie in Fusion ein Körper
/// mit nicht mannigfaltigen Kanten.
fn hook_tool_model() -> (Document, FeatureId, FeatureKind) {
    let mut d = Document::new();
    let q2 = quader(
        &mut d,
        "Quader 2",
        DVec3::new(20.0, 20.0, 10.0),
        DVec3::new(0.0, 0.0, -10.0),
    );
    let mut sk = Sketch::new(Frame::WORLD, "Skizze", Tolerance::default());
    let corners = [
        (2.0, 2.0),
        (18.0, 2.0),
        (18.0, 20.0),
        (20.0, 20.0),
        (20.0, 5.0),
        (30.0, 5.0),
        (30.0, 25.0),
        (2.0, 25.0),
    ];
    let ids: Vec<_> = corners
        .iter()
        .map(|&(x, y)| sk.add_point(x, y).unwrap())
        .collect();
    for i in 0..ids.len() {
        sk.add_line(ids[i], ids[(i + 1) % ids.len()]).unwrap();
    }
    let refs = sk.profiles().refs;
    assert_eq!(refs.len(), 1);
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
    let kind = FeatureKind::Extrude {
        sketch: s,
        profiles: ProfileSel::Refs(refs),
        height: 10.0,
        taper: 0.0,
        options: Some(Box::new(ExtrudeOptions {
            op: BodyOp::Join,
            participants: Participants::Auto,
            ..Default::default()
        })),
    };
    (d, q2, kind)
}

#[test]
fn one_tool_touching_by_face_and_by_edge_is_one_body() {
    let (d0, q2, kind) = hook_tool_model();
    assert_eq!(
        extrude_touched_bodies(&d0, &kind, None).unwrap(),
        vec![body(q2, 0)]
    );
    for participants in [Participants::Auto, Participants::Fixed(vec![body(q2, 0)])] {
        let mut d = d0.clone();
        let e = d
            .add_feature(
                "Extrusion 1",
                with_participants(&kind, participants.clone()),
            )
            .unwrap();
        assert_eq!(status(&d, e), FeatureStatus::Ok, "{participants:?}");
        let bodies = d.visible_bodies();
        assert_eq!(bodies.len(), 1, "{participants:?}");
        // Quader 2 (4000) und das Haken-Profil (Fläche 578) 10 hoch.
        assert_volume(bodies[0].solid, 4000.0 + 5780.0);
        assert_eq!(bodies[0].solid.shells.len(), 1);
        assert_eq!(d.body_key(body(e, 0)), d.body_key(body(q2, 0)));
        d.check_invariants().unwrap();
    }
}

/// Fusion: Eine Skizze mit zwei Rechtecken, die sich nur an einer Ecke berühren, als neuer
/// Körper 10 hoch: ein Körper (an der senkrechten Kante verbunden), 2000 mm³.
#[test]
fn two_profiles_corner_to_corner_new_body_is_one_body() {
    let mut d = Document::new();
    let (s, refs) = skizze(
        &mut d,
        &[rect(0.0, 0.0, 10.0, 10.0), rect(10.0, 10.0, 20.0, 20.0)],
    );
    assert_eq!(refs.len(), 2);
    let ext = extrusion(&mut d, s, refs, 10.0, BodyOp::NewBody, Participants::Auto);
    assert_eq!(status(&d, ext), FeatureStatus::Ok);
    assert_eq!(visible(&d), vec![body(ext, 0)]);
    let solid = d.body(body(ext, 0)).unwrap();
    assert_eq!(solid.shells.len(), 1);
    assert_volume(solid, 2000.0);
    d.check_invariants().unwrap();
}

/// Handtest 3 K4: Quader 40×40×10, Skizze auf seiner Deckfläche mit zwei Quadraten 20×20, die
/// sich nur an einer Ecke berühren, „Neuer Körper“ +10 nur mit Vorgaben (ohne Optionen, so
/// legt die App sie an). Fusion: ein Körper (8000 mm³). Gegenprobe: getrennte Quadrate zwei.
fn corner_squares_on_top_face(second: (DVec2, DVec2)) -> (Document, FeatureId) {
    let mut d = Document::new();
    let q = quader(
        &mut d,
        "Quader 1",
        DVec3::new(40.0, 40.0, 10.0),
        DVec3::ZERO,
    );
    let solid = d.body(body(q, 0)).unwrap();
    let (top, _) = solid
        .faces
        .iter()
        .find(|(f, _)| {
            planora_sketch::plane_of_face(solid, *f).is_some_and(|fr| fr.z.dot(DVec3::Z) > 0.999)
        })
        .unwrap();
    let face = FaceRef::from_face(solid, top, &Tolerance::default()).unwrap();
    let mut frame = Frame::WORLD;
    frame.origin.z = 10.0;
    let mut sk = Sketch::new(frame, "Skizze", Tolerance::default());
    sk.add_rectangle(DVec2::new(0.0, 0.0), DVec2::new(20.0, 20.0))
        .unwrap();
    sk.add_rectangle(second.0, second.1).unwrap();
    let refs = sk.profiles().refs;
    assert_eq!(refs.len(), 2);
    let s = d
        .add_feature(
            "Skizze 1",
            FeatureKind::Sketch(SketchFeature {
                sketch: sk,
                plane: SketchPlane::OnFace(face),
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
                options: None,
            },
        )
        .unwrap();
    assert_eq!(status(&d, e), FeatureStatus::Ok);
    (d, e)
}

#[test]
fn corner_touching_profiles_without_options_are_one_body() {
    let (d, e) = corner_squares_on_top_face(rect(20.0, 20.0, 40.0, 40.0));
    let mine: Vec<_> = visible(&d).into_iter().filter(|b| b.feature == e).collect();
    assert_eq!(mine, vec![body(e, 0)]);
    let solid = d.body(body(e, 0)).unwrap();
    assert_eq!(solid.shells.len(), 1);
    assert_volume(solid, 8000.0);
    d.check_invariants().unwrap();
}

#[test]
fn separate_profiles_without_options_stay_two_bodies() {
    let (d, e) = corner_squares_on_top_face(rect(25.0, 25.0, 40.0, 40.0));
    let mine: Vec<_> = visible(&d).into_iter().filter(|b| b.feature == e).collect();
    assert_eq!(mine, vec![body(e, 0), body(e, 1)]);
    assert_volume(d.body(body(e, 0)).unwrap(), 4000.0);
    assert_volume(d.body(body(e, 1)).unwrap(), 2250.0);
    d.check_invariants().unwrap();
}

/// Skizze auf XY aus geschlossenen Vielecken; je Profil der Bezug und die Fläche (ohne Löcher).
fn poly_sketch(
    d: &mut Document,
    polys: &[&[(f64, f64)]],
) -> (FeatureId, Vec<(planora_sketch::ProfileRef, f64)>) {
    let mut sk = Sketch::new(Frame::WORLD, "Skizze", Tolerance::default());
    for poly in polys {
        let ids: Vec<_> = poly
            .iter()
            .map(|&(x, y)| sk.add_point(x, y).unwrap())
            .collect();
        for i in 0..ids.len() {
            sk.add_line(ids[i], ids[(i + 1) % ids.len()]).unwrap();
        }
    }
    let extracted = sk.profiles();
    let shoelace = |pts: &[DVec2]| {
        let n = pts.len();
        (0..n)
            .map(|i| pts[i].perp_dot(pts[(i + 1) % n]))
            .sum::<f64>()
            .abs()
            * 0.5
    };
    let areas = extracted.outlines.iter().map(|loops| {
        let outer = shoelace(&loops[0]);
        outer - loops[1..].iter().map(|l| shoelace(l)).sum::<f64>()
    });
    let profiles = extracted.refs.iter().cloned().zip(areas).collect();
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
    (s, profiles)
}

/// Global Constraint: Gewöhnliche Modelle (getrennte Stücke, keine Kanten- oder Eckberührung)
/// behalten Körperzahl, Reihenfolge und Körper-Schlüssel. Die Erwartung ist festgehalten
/// (Stand vor der Zusammenfassung an Kanten).
#[test]
fn ordinary_models_keep_body_keys() {
    let mut d = Document::new();
    let cube = quader(
        &mut d,
        "Quader 1",
        DVec3::new(100.0, 20.0, 20.0),
        DVec3::ZERO,
    );
    let _far = quader(
        &mut d,
        "Quader 2",
        DVec3::splat(20.0),
        DVec3::new(200.0, 0.0, 0.0),
    );
    // Zwei Schlitze: drei getrennte Stücke.
    let (s, refs) = skizze(
        &mut d,
        &[rect(28.0, -5.0, 30.0, 25.0), rect(60.0, -5.0, 62.0, 25.0)],
    );
    let cut = extrusion(
        &mut d,
        s,
        refs,
        30.0,
        BodyOp::Cut,
        Participants::Fixed(vec![body(cube, 0)]),
    );
    // Verbinden ohne Berührung mit zwei getrennten Werkzeugen: neue Körper.
    let (s, refs) = skizze(
        &mut d,
        &[rect(300.0, 0.0, 310.0, 10.0), rect(320.0, 0.0, 335.0, 10.0)],
    );
    let join = extrusion(&mut d, s, refs, 10.0, BodyOp::Join, Participants::Auto);
    // Neuer Körper aus zwei getrennten Profilen.
    let (s, refs) = skizze(
        &mut d,
        &[rect(400.0, 0.0, 410.0, 10.0), rect(420.0, 0.0, 440.0, 10.0)],
    );
    let new = extrusion(&mut d, s, refs, 10.0, BodyOp::NewBody, Participants::Auto);
    // Hüllen treffen sich, Werkzeuge berühren sich nicht (Review I2): Ring mit freier Insel im
    // Loch, zwei ineinandergreifende L-Profile mit 1 mm Spalt.
    let (s, profiles) = poly_sketch(
        &mut d,
        &[
            &[(500.0, 0.0), (530.0, 0.0), (530.0, 30.0), (500.0, 30.0)],
            &[(505.0, 5.0), (525.0, 5.0), (525.0, 25.0), (505.0, 25.0)],
            &[(510.0, 10.0), (520.0, 10.0), (520.0, 20.0), (510.0, 20.0)],
        ],
    );
    // Ring (500) und Insel (100), nicht der Spalt dazwischen (300).
    let refs = profiles
        .into_iter()
        .filter(|(_, a)| (a - 300.0).abs() > 1e-6)
        .map(|(r, _)| r)
        .collect::<Vec<_>>();
    assert_eq!(refs.len(), 2);
    let ring = extrusion(&mut d, s, refs, 10.0, BodyOp::NewBody, Participants::Auto);
    let (s, profiles) = poly_sketch(
        &mut d,
        &[
            &[
                (600.0, 0.0),
                (620.0, 0.0),
                (620.0, 5.0),
                (605.0, 5.0),
                (605.0, 20.0),
                (600.0, 20.0),
            ],
            &[
                (621.0, 1.0),
                (625.0, 1.0),
                (625.0, 25.0),
                (606.0, 25.0),
                (606.0, 21.0),
                (621.0, 21.0),
            ],
        ],
    );
    let refs = profiles.into_iter().map(|(r, _)| r).collect::<Vec<_>>();
    assert_eq!(refs.len(), 2);
    let ls = extrusion(&mut d, s, refs, 10.0, BodyOp::NewBody, Participants::Auto);
    for f in [cut, join, new, ring, ls] {
        assert_eq!(status(&d, f), FeatureStatus::Ok);
    }
    let got: Vec<(u64, usize, u64, u32, i64)> = d
        .visible_bodies()
        .iter()
        .map(|v| {
            let k = d.body_key(v.body);
            (
                v.body.feature.0,
                v.body.index,
                k.feature,
                k.index,
                volume(v.solid).round() as i64,
            )
        })
        .collect();
    // (Feature, Platz, Schlüssel-Feature, Schlüssel-Index, Volumen)
    let expected = vec![
        (4, 0, 1, 0, 15200),
        (4, 1, 4, 2_402_767_713, 12000),
        (4, 2, 4, 2_586_221_954, 11200),
        (2, 0, 2, 0, 8000),
        (6, 0, 6, 4_066_131_457, 1500),
        (6, 1, 6, 3_882_677_216, 1000),
        (8, 0, 8, 0, 1000),
        (8, 1, 8, 1, 2000),
        (10, 0, 10, 0, 5000),
        (10, 1, 10, 1, 1000),
        (12, 0, 12, 0, 1750),
        (12, 1, 12, 1, 1560),
    ];
    assert_eq!(got, expected);
}

/// Schriftähnliche Skizze (Review I1): 20 ineinandergreifende L-Profile mit 1 mm Spalt; die
/// Hüllen benachbarter Werkzeuge treffen sich, die Profile nicht. Ergebnis: 20 getrennte Körper
/// in Reihenfolge der Profile. Die Zeit wird ausgegeben (`--nocapture`).
#[test]
fn text_like_profiles_with_meeting_hulls_stay_separate() {
    let mut d = Document::new();
    let polys: Vec<Vec<(f64, f64)>> = (0..20)
        .map(|k| {
            let (x, y) = (10.0 * k as f64, 3.0 * k as f64);
            vec![
                (x, y),
                (x + 15.0, y),
                (x + 15.0, y + 2.0),
                (x + 3.0, y + 2.0),
                (x + 3.0, y + 20.0),
                (x, y + 20.0),
            ]
        })
        .collect();
    let slices: Vec<&[(f64, f64)]> = polys.iter().map(Vec::as_slice).collect();
    let (s, profiles) = poly_sketch(&mut d, &slices);
    assert_eq!(profiles.len(), 20);
    let refs: Vec<_> = profiles.into_iter().map(|(r, _)| r).collect();
    let t = std::time::Instant::now();
    let ext = extrusion(&mut d, s, refs, 10.0, BodyOp::NewBody, Participants::Auto);
    eprintln!("20 L-Profile, Extrusion: {:?}", t.elapsed());
    assert_eq!(status(&d, ext), FeatureStatus::Ok);
    let bodies = visible(&d);
    assert_eq!(bodies, (0..20).map(|i| body(ext, i)).collect::<Vec<_>>());
    for b in bodies {
        assert_volume(d.body(b).unwrap(), (15.0 * 2.0 + 3.0 * 18.0) * 10.0);
    }
    d.check_invariants().unwrap();
    // Vergleich: dieselben Profile so weit auseinander, dass sich keine Hüllen treffen.
    let mut d = Document::new();
    let polys: Vec<Vec<(f64, f64)>> = polys
        .iter()
        .enumerate()
        .map(|(k, p)| p.iter().map(|&(x, y)| (x + 10.0 * k as f64, y)).collect())
        .collect();
    let slices: Vec<&[(f64, f64)]> = polys.iter().map(Vec::as_slice).collect();
    let (s, profiles) = poly_sketch(&mut d, &slices);
    let refs: Vec<_> = profiles.into_iter().map(|(r, _)| r).collect();
    let t = std::time::Instant::now();
    let ext = extrusion(&mut d, s, refs, 10.0, BodyOp::NewBody, Participants::Auto);
    eprintln!("20 L-Profile ohne Hüllentreffer: {:?}", t.elapsed());
    assert_eq!(visible(&d).len(), 20);
    assert_eq!(status(&d, ext), FeatureStatus::Ok);
}

/// Review M1: Profile A, B, C in dieser Auswahlfolge, nur A und C berühren sich an einer Ecke, B
/// liegt frei in der gemeinsamen Hülle. Das vereinigte Werkzeug steht am Platz von A, B dahinter
/// (früher hinten: [B, A ∪ C]).
#[test]
fn corner_merged_tool_keeps_the_place_of_its_first_profile() {
    let mut d = Document::new();
    let (s, profiles) = poly_sketch(
        &mut d,
        &[
            &[(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)],
            &[(11.0, 0.0), (20.0, 0.0), (20.0, 9.0), (11.0, 9.0)],
            &[(10.0, 10.0), (22.0, 10.0), (22.0, 20.0), (10.0, 20.0)],
        ],
    );
    // Auswahl fest in der Folge A (100), B (81), C (120).
    let pick = |area: f64| {
        profiles
            .iter()
            .find(|(_, a)| (a - area).abs() < 1e-6)
            .unwrap()
            .0
            .clone()
    };
    let refs = vec![pick(100.0), pick(81.0), pick(120.0)];
    let ext = extrusion(&mut d, s, refs, 10.0, BodyOp::NewBody, Participants::Auto);
    assert_eq!(status(&d, ext), FeatureStatus::Ok);
    assert_eq!(visible(&d), vec![body(ext, 0), body(ext, 1)]);
    assert_volume(d.body(body(ext, 0)).unwrap(), 2200.0);
    assert_volume(d.body(body(ext, 1)).unwrap(), 810.0);
    assert_eq!(d.body(body(ext, 0)).unwrap().shells.len(), 1);
}

fn thin_kind(s: FeatureId, refs: Vec<planora_sketch::ProfileRef>) -> FeatureKind {
    FeatureKind::Extrude {
        sketch: s,
        profiles: ProfileSel::Refs(refs),
        height: 10.0,
        taper: 0.0,
        options: Some(Box::new(ExtrudeOptions {
            thin: Some(Thin {
                thickness: 1.0,
                location: WallLocation::Side1,
                tangent_chain: true,
            }),
            ..Default::default()
        })),
    }
}

/// Fusion gemessen (Review I1): Dünn 1 mm Seite 1, zwei Rechtecke Ecke an Ecke, Neuer Körper,
/// Abstand 10 → ein Körper; getrennte Rechtecke → zwei Körper in der Reihenfolge der Profile.
#[test]
fn thin_profiles_corner_to_corner_are_one_body() {
    let mut d = Document::new();
    let (s, refs) = skizze(
        &mut d,
        &[rect(0.0, 0.0, 10.0, 10.0), rect(10.0, 10.0, 20.0, 20.0)],
    );
    assert_eq!(refs.len(), 2);
    let ext = d.add_feature("Extrusion 1", thin_kind(s, refs)).unwrap();
    assert_eq!(status(&d, ext), FeatureStatus::Ok);
    assert_eq!(visible(&d), vec![body(ext, 0)]);
    let solid = d.body(body(ext, 0)).unwrap();
    assert_eq!(solid.shells.len(), 1);
    planora_kernel::validate(solid).unwrap();
    d.check_invariants().unwrap();
}

#[test]
fn thin_separate_profiles_stay_two_bodies_in_order() {
    let mut d = Document::new();
    let (s, refs) = skizze(
        &mut d,
        &[rect(0.0, 0.0, 10.0, 10.0), rect(30.0, 0.0, 50.0, 10.0)],
    );
    let ext = d.add_feature("Extrusion 1", thin_kind(s, refs)).unwrap();
    assert_eq!(status(&d, ext), FeatureStatus::Ok);
    assert_eq!(visible(&d), vec![body(ext, 0), body(ext, 1)]);
    let max_x = |r: BodyRef| {
        d.body(r)
            .unwrap()
            .vertices
            .iter()
            .map(|(_, v)| v.point.x)
            .fold(f64::MIN, f64::max)
    };
    assert!(max_x(body(ext, 0)) < 20.0, "erst das linke Rechteck");
    assert!(max_x(body(ext, 1)) > 40.0);
}

/// Entscheidung A1: Eine ältere Datei, deren Folge-Feature den zweiten Körper einer solchen
/// Extrusion (Ecke an Ecke, früher zwei Körper) nutzt, lädt und meldet am Folge-Feature den
/// klaren Fehler „Körper verloren“; kein Absturz, nie still ein anderer Körper.
#[test]
fn old_reference_to_second_corner_body_is_a_clear_error() {
    let mut d = Document::new();
    let (s, refs) = skizze(
        &mut d,
        &[rect(0.0, 0.0, 10.0, 10.0), rect(10.0, 10.0, 20.0, 20.0)],
    );
    let ext = extrusion(&mut d, s, refs, 10.0, BodyOp::NewBody, Participants::Auto);
    assert_eq!(visible(&d), vec![body(ext, 0)]);
    let m = verschieben(&mut d, body(ext, 0), DVec3::new(0.0, 0.0, 100.0));
    // So hätte die alte Fassung gespeichert: Bezug auf den zweiten Körper; Kennungen für Bezüge
    // auf „Neuer Körper“ stehen nicht in der Datei.
    let mut snap = d.snapshot();
    let f = snap.features.iter_mut().find(|f| f.id == m).unwrap();
    if let FeatureKind::Move { body: b, .. } = &mut f.kind {
        *b = body(ext, 1);
    }
    assert!(f.body_keys.is_empty());
    let d2 = Document::from_snapshot(snap, 0.05).unwrap();
    assert_eq!(status(&d2, ext), FeatureStatus::Ok);
    match status(&d2, m) {
        FeatureStatus::Error(msg) => {
            // Der Satz bis zum Namen (der Name selbst hängt vom Körper ab).
            let lost = tr!("feature-body-key-lost", name = "\u{1}");
            let head = lost.split('\u{1}').next().unwrap();
            let head = head.trim_end_matches('\u{2068}');
            assert!(!head.is_empty() && msg.contains(head), "{msg}");
        }
        st => panic!("{st:?}"),
    }
    assert_eq!(move_body(&d2, m), body(ext, 1), "nichts still umgehängt");
    // Der eine Körper der Extrusion bleibt unverändert sichtbar.
    assert!(visible(&d2).contains(&body(ext, 0)));
}

/// Offene Linie von Punkt zu Punkt.
type Line = ((f64, f64), (f64, f64));

/// Offene Linien dünn (Mitte, 1 mm), Neuer Körper, Abstand 10.
fn thin_lines(lines: &[Line]) -> (Document, FeatureId) {
    let mut sk = Sketch::new(Frame::WORLD, "Skizze", Tolerance::default());
    let mut curves = Vec::new();
    for &((x0, y0), (x1, y1)) in lines {
        let a = sk.add_point(x0, y0).unwrap();
        let b = sk.add_point(x1, y1).unwrap();
        curves.push(sk.add_line(a, b).unwrap());
    }
    let mut d = Document::new();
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
                profiles: ProfileSel::Curves(curves),
                height: 10.0,
                taper: 0.0,
                options: Some(Box::new(ExtrudeOptions {
                    thin: Some(Thin {
                        thickness: 1.0,
                        location: WallLocation::Center,
                        tangent_chain: true,
                    }),
                    ..Default::default()
                })),
            },
        )
        .unwrap();
    (d, e)
}

/// Fusion gemessen (Runde 2): zwei sich kreuzende offene Linien dünn (Mitte, 1 mm), Neuer
/// Körper, Abstand 10 → ein Körper, 0,39 cm³.
#[test]
fn thin_crossing_lines_are_one_body() {
    let (d, e) = thin_lines(&[((0.0, 0.0), (20.0, 0.0)), ((10.0, -10.0), (10.0, 10.0))]);
    assert_eq!(status(&d, e), FeatureStatus::Ok);
    assert_eq!(visible(&d), vec![body(e, 0)]);
    let solid = d.body(body(e, 0)).unwrap();
    assert_eq!(solid.shells.len(), 1);
    planora_kernel::validate(solid).unwrap();
    assert_volume(solid, 390.0);
}

/// Getrennte parallele Linien bleiben zwei Körper in der Reihenfolge der Auswahl; eine einzelne
/// Linie bleibt ein Körper wie bisher.
#[test]
fn thin_separate_lines_stay_two_bodies_in_order() {
    let (d, e) = thin_lines(&[((0.0, 0.0), (20.0, 0.0)), ((0.0, 10.0), (30.0, 10.0))]);
    assert_eq!(status(&d, e), FeatureStatus::Ok);
    assert_eq!(visible(&d), vec![body(e, 0), body(e, 1)]);
    assert_volume(d.body(body(e, 0)).unwrap(), 200.0);
    assert_volume(d.body(body(e, 1)).unwrap(), 300.0);

    let (d, e) = thin_lines(&[((0.0, 0.0), (20.0, 0.0))]);
    assert_eq!(status(&d, e), FeatureStatus::Ok);
    assert_eq!(visible(&d), vec![body(e, 0)]);
    assert_volume(d.body(body(e, 0)).unwrap(), 200.0);
}

/// Fusion gemessen (Runde 3): zwei Rechtecke 10 × 10 mit gemeinsamer Seite, dünn 1 mm Seite 1,
/// 10 tief → ein Körper, 0,56 cm³.
#[test]
fn thin_profiles_sharing_a_side_are_one_body() {
    let mut d = Document::new();
    let (s, refs) = skizze(
        &mut d,
        &[rect(0.0, 0.0, 10.0, 10.0), rect(10.0, 0.0, 20.0, 10.0)],
    );
    let ext = d.add_feature("Extrusion 1", thin_kind(s, refs)).unwrap();
    assert_eq!(status(&d, ext), FeatureStatus::Ok);
    assert_eq!(visible(&d), vec![body(ext, 0)]);
    let solid = d.body(body(ext, 0)).unwrap();
    assert_eq!(solid.shells.len(), 1);
    assert_volume(solid, 560.0);
}

/// Review M-a: Ein L-Profil und ein Kreis in seiner Ecke (Hüllen überlappen, 2 mm Spalt): wie
/// bisher zwei Körper in der Auswahlfolge, kein Fehler.
#[test]
fn arc_profile_in_the_corner_of_an_l_stays_separate() {
    let mut d = Document::new();
    let mut sk = Sketch::new(Frame::WORLD, "Skizze", Tolerance::default());
    let corners = [
        (0.0, 0.0),
        (30.0, 0.0),
        (30.0, 5.0),
        (5.0, 5.0),
        (5.0, 30.0),
        (0.0, 30.0),
    ];
    let ids: Vec<_> = corners
        .iter()
        .map(|&(x, y)| sk.add_point(x, y).unwrap())
        .collect();
    for i in 0..ids.len() {
        sk.add_line(ids[i], ids[(i + 1) % ids.len()]).unwrap();
    }
    let c = sk.add_point(12.0, 12.0).unwrap();
    sk.add_circle(c, 5.0).unwrap();
    let extracted = sk.profiles();
    assert_eq!(extracted.refs.len(), 2);
    // Das L zuerst gewählt (der Kreis hat die kleinere Fläche).
    let mut refs: Vec<_> = extracted
        .refs
        .iter()
        .cloned()
        .zip(extracted.profiles.iter().map(|p| p.outer.segments.len()))
        .collect();
    refs.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
    let refs: Vec<_> = refs.into_iter().map(|(r, _)| r).collect();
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
    let ext = extrusion(&mut d, s, refs, 10.0, BodyOp::NewBody, Participants::Auto);
    assert_eq!(status(&d, ext), FeatureStatus::Ok);
    assert_eq!(visible(&d), vec![body(ext, 0), body(ext, 1)]);
    assert_volume(d.body(body(ext, 0)).unwrap(), 2750.0);
    assert_volume(
        d.body(body(ext, 1)).unwrap(),
        25.0 * std::f64::consts::PI * 10.0,
    );
}

/// Review A4: Ausschneiden und Schnittmenge mit einem vereinigten Werkzeug, das eine Klemmkante
/// hat (zwei Rechtecke Ecke an Ecke): gültiges Ergebnis, richtiges Volumen.
#[test]
fn cut_and_intersect_with_a_pinched_tool() {
    for (op, expected) in [(BodyOp::Cut, 7000.0), (BodyOp::Intersect, 2000.0)] {
        let mut d = Document::new();
        let b = quader(
            &mut d,
            "Quader 1",
            DVec3::new(30.0, 30.0, 10.0),
            DVec3::new(-5.0, -5.0, 0.0),
        );
        let (s, refs) = skizze(
            &mut d,
            &[rect(0.0, 0.0, 10.0, 10.0), rect(10.0, 10.0, 20.0, 20.0)],
        );
        let ext = extrusion(
            &mut d,
            s,
            refs,
            20.0,
            op,
            Participants::Fixed(vec![body(b, 0)]),
        );
        assert_eq!(status(&d, ext), FeatureStatus::Ok, "{op:?}");
        assert_eq!(visible(&d), vec![body(ext, 0)], "{op:?}");
        let solid = d.body(body(ext, 0)).unwrap();
        planora_kernel::validate(solid).unwrap();
        assert_volume(solid, expected);
        assert_eq!(d.body_key(body(ext, 0)), d.body_key(body(b, 0)), "{op:?}");
        d.check_invariants().unwrap();
    }
}

// --- TP 5c Task 4: Belege --------------------------------------------------------------------

/// Gemessen in Fusion (M4): Quadrat 40 × 40 mit Kreis r 10 in der Mitte, dünn 2 mm, Seite 1,
/// Höhe 10 gibt zwei Körper: den Rahmen (3040 mm³) und den Ring um das Loch (44π·10 mm³).
/// Beleg ohne Verhaltensänderung.
#[test]
fn fusion_thin_with_hole_gives_one_body_per_loop() {
    let mut sk = Sketch::new(Frame::WORLD, "Skizze", Tolerance::default());
    sk.add_rectangle(DVec2::new(-20.0, -20.0), DVec2::new(20.0, 20.0))
        .unwrap();
    let c = sk.add_point(0.0, 0.0).unwrap();
    sk.add_circle(c, 10.0).unwrap();
    let ex = sk.profiles();
    let with_hole = ex
        .profiles
        .iter()
        .position(|p| !p.holes.is_empty())
        .expect("Quadrat mit Loch");
    let refs = vec![ex.refs[with_hole].clone()];
    let mut d = Document::new();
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
                    thin: Some(Thin {
                        thickness: 2.0,
                        location: WallLocation::Side1,
                        tangent_chain: false,
                    }),
                    ..Default::default()
                })),
            },
        )
        .unwrap();
    assert_eq!(status(&d, e), FeatureStatus::Ok);
    let mut volumes: Vec<f64> = d
        .visible_bodies()
        .into_iter()
        .filter(|v| v.body.feature == e)
        .map(|v| volume(v.solid))
        .collect();
    assert_eq!(volumes.len(), 2, "ein Körper je Schleife");
    volumes.sort_by(f64::total_cmp);
    let ring = 44.0 * std::f64::consts::PI * 10.0;
    assert!((volumes[0] - ring).abs() <= 1e-3 * ring, "{}", volumes[0]);
    assert!(
        (volumes[1] - 3040.0).abs() <= 1e-3 * 3040.0,
        "{}",
        volumes[1]
    );
}

/// Der Bezug eines späteren Features auf eine Extrusion, die beim Merken „Neuer Körper“ war,
/// ist nach dem Laden so geschützt wie in der Sitzung: dieselbe Änderung der Extrusion gibt in
/// beiden Wegen denselben Status und denselben Körper.
#[test]
fn body_ref_to_new_body_extrusion_is_protected_after_reload_like_in_session() {
    let build = || {
        let mut d = Document::new();
        let b = quader(&mut d, "Quader 1", DVec3::splat(10.0), DVec3::ZERO);
        let (s, refs) = skizze(&mut d, &[rect(2.0, 2.0, 4.0, 4.0)]);
        let e = extrusion(
            &mut d,
            s,
            refs,
            30.0,
            BodyOp::NewBody,
            Participants::default(),
        );
        let f = verschieben(&mut d, body(e, 0), DVec3::new(0.0, 0.0, 100.0));
        assert_eq!(status(&d, f), FeatureStatus::Ok);
        (d, b, e, f)
    };
    let outcome = |d: &Document, f: FeatureId| match status(d, f) {
        FeatureStatus::Ok => (true, Some(move_body(d, f))),
        _ => (false, None),
    };
    // Weg 1: in der Sitzung auf Verbinden mit dem Quader umstellen.
    let (mut d1, b, e, f) = build();
    set_op(
        &mut d1,
        e,
        BodyOp::Join,
        Participants::Fixed(vec![body(b, 0)]),
    );
    // Weg 2: erst Bild, Datei und wieder Bild, dann dieselbe Änderung.
    let (d2, b2, e2, f2) = build();
    let snap = d2.snapshot();
    let mut d2 = Document::from_snapshot(snap, 0.05).unwrap();
    set_op(
        &mut d2,
        e2,
        BodyOp::Join,
        Participants::Fixed(vec![body(b2, 0)]),
    );
    assert_eq!(outcome(&d1, f), outcome(&d2, f2));
    assert_eq!(status(&d1, f), status(&d2, f2));
}

/// Eine Datei mit „Neuer Körper“ und gespeicherter Liste rechnet wie ohne Liste, die Liste ist
/// inaktiv (kein Bezug, keine Kennung) und bleibt im Bild und beim erneuten Laden unverändert.
#[test]
fn an_old_new_body_with_a_stored_list_computes_the_same_and_is_kept() {
    let build = |with_list: bool| {
        let mut d = Document::new();
        let b = quader(&mut d, "Quader 1", DVec3::splat(10.0), DVec3::ZERO);
        let (s, refs) = skizze(&mut d, &[rect(2.0, 2.0, 4.0, 4.0)]);
        let list = if with_list {
            Participants::Fixed(vec![body(b, 0)])
        } else {
            Participants::default()
        };
        let e = extrusion(&mut d, s, refs, 30.0, BodyOp::NewBody, list);
        (d, e)
    };
    let (plain, pe) = build(false);
    let (listed, le) = build(true);
    assert_eq!(status(&listed, le), FeatureStatus::Ok);
    assert_eq!(visible(&plain), visible(&listed));
    let vol = |d: &Document, e: FeatureId| {
        let b = d.body(body(e, 0)).unwrap();
        volume(b)
    };
    assert!((vol(&plain, pe) - vol(&listed, le)).abs() < 1e-9);
    // Kein Bezug und keine gemerkte Kennung aus der inaktiven Liste.
    assert!(listed.body_refs_of(le).is_empty());
    // Die Liste bleibt im Bild und nach dem Laden erhalten.
    let kind_of = |d: &Document| d.feature(le).unwrap().kind.clone();
    let snap = listed.snapshot();
    assert!(snap.features.iter().all(|f| f.body_keys.is_empty()));
    let back = Document::from_snapshot(snap, 0.05).unwrap();
    assert_eq!(kind_of(&back), kind_of(&listed));
    assert_eq!(status(&back, le), FeatureStatus::Ok);
}

// --- Beteiligte nachträglich aufnehmen und herausnehmen -------------------------------------

/// A (0…10) und B (20…30) mit einem Werkzeug durch beide; die Extrusion nimmt nur A, danach
/// verschiebt M den freien Körper B. Liefert (Dokument, [A, B, Extrusion, M]).
fn free_neighbour_model(op: BodyOp) -> (Document, [FeatureId; 4]) {
    let mut d = Document::new();
    let a = quader(&mut d, "Quader 1", DVec3::splat(10.0), DVec3::ZERO);
    let b = quader(
        &mut d,
        "Quader 2",
        DVec3::splat(10.0),
        DVec3::new(20.0, 0.0, 0.0),
    );
    let (s, refs) = skizze(&mut d, &[rect(5.0, 2.0, 25.0, 8.0)]);
    let only_a = Participants::Fixed(vec![body(a, 0)]);
    let ext = extrusion(&mut d, s, refs, 10.0, op, only_a);
    let m = verschieben(&mut d, body(b, 0), DVec3::new(0.0, 0.0, 100.0));
    assert_eq!(status(&d, ext), FeatureStatus::Ok);
    assert_eq!(status(&d, m), FeatureStatus::Ok);
    (d, [a, b, ext, m])
}

/// Nimmt man B nachträglich in das Ausschneiden auf, folgt das spätere Verschieben dem Platz
/// von B; beim Herausnehmen hängt es wieder an B selbst. Je eine Änderung.
#[test]
fn body_taken_into_a_cut_later_keeps_its_later_move() {
    let (mut d, [a, b, ext, m]) = free_neighbour_model(BodyOp::Cut);
    let start = d.snapshot();
    let edits = d.model_edit_count();
    let both = Participants::Fixed(vec![body(a, 0), body(b, 0)]);
    set_op(&mut d, ext, BodyOp::Cut, both);
    assert_eq!(d.model_edit_count(), edits + 1, "ein Rückgängig-Schritt");
    assert_eq!(status(&d, ext), FeatureStatus::Ok);
    assert_eq!(status(&d, m), FeatureStatus::Ok);
    assert_eq!(move_body(&d, m), body(ext, 1));
    assert_eq!(d.body_key(body(m, 0)), d.body_key(body(b, 0)));
    // B ohne den Schlitz 5 × 6 × 5.
    assert_volume(d.body(body(m, 0)).unwrap(), 850.0);
    d.check_invariants().unwrap();

    // Rückgängig und Wiederholen über das Bild.
    let taken = d.snapshot();
    d.restore(start.clone()).unwrap();
    assert_eq!(move_body(&d, m), body(b, 0));
    assert_eq!(status(&d, m), FeatureStatus::Ok);
    d.restore(taken.clone()).unwrap();
    assert_eq!(move_body(&d, m), body(ext, 1));
    assert_eq!(status(&d, m), FeatureStatus::Ok);

    // Herausnehmen, auch nach dem Laden: genau der Stand von vorher.
    for mut d in [d, Document::from_snapshot(taken, 0.05).unwrap()] {
        let only_a = Participants::Fixed(vec![body(a, 0)]);
        set_op(&mut d, ext, BodyOp::Cut, only_a);
        assert_eq!(status(&d, m), FeatureStatus::Ok);
        assert_eq!(move_body(&d, m), body(b, 0));
        assert_volume(d.body(body(m, 0)).unwrap(), 1000.0);
        assert!(d.snapshot().same_content(&start), "wie vor dem Aufnehmen");
    }
}

/// Beim Verbinden geht B in A auf: Das Verschieben meint dann die Vereinigung, nach dem
/// Herausnehmen wieder B und nie still A.
#[test]
fn body_taken_into_a_join_later_and_out_again() {
    let (mut d, [a, b, ext, m]) = free_neighbour_model(BodyOp::Join);
    let both = Participants::Fixed(vec![body(a, 0), body(b, 0)]);
    set_op(&mut d, ext, BodyOp::Join, both);
    assert_eq!(status(&d, m), FeatureStatus::Ok);
    assert_eq!(move_body(&d, m), body(ext, 0));
    assert_eq!(visible(&d), vec![body(m, 0)]);
    let reloaded = Document::from_snapshot(d.snapshot(), 0.05).unwrap();
    for mut d in [d, reloaded] {
        let only_a = Participants::Fixed(vec![body(a, 0)]);
        set_op(&mut d, ext, BodyOp::Join, only_a);
        assert_eq!(status(&d, m), FeatureStatus::Ok);
        assert_eq!(move_body(&d, m), body(b, 0), "B, nicht A");
        assert_volume(d.body(body(m, 0)).unwrap(), 1000.0);
    }
}

/// Wie im Bearbeiten-Fenster: Der Marker steht hinter der Extrusion, das Verschieben dahinter
/// rechnet erst, wenn er zurückkehrt.
#[test]
fn body_taken_in_while_the_marker_stands_at_the_edited_step() {
    for op in [BodyOp::Cut, BodyOp::Join] {
        let (mut d, [a, b, ext, m]) = free_neighbour_model(op);
        // Aus dem Bild mit zurückgestelltem Verschieben: Es hat noch keine gemerkte Kennung.
        let at = d.features().iter().position(|f| f.id == ext).unwrap() + 1;
        d.set_marker(at).unwrap();
        let mut d = Document::from_snapshot(d.snapshot(), 0.05).unwrap();
        let end = d.features().len();
        let both = Participants::Fixed(vec![body(a, 0), body(b, 0)]);
        set_op(&mut d, ext, op, both);
        let mut open = d.clone();
        d.set_marker(end).unwrap();
        assert_eq!(status(&d, m), FeatureStatus::Ok);
        assert_eq!(move_body(&d, m).feature, ext);
        // Herausnehmen, bevor das Verschieben je gerechnet hat.
        let only_a = Participants::Fixed(vec![body(a, 0)]);
        set_op(&mut open, ext, op, only_a);
        open.set_marker(end).unwrap();
        assert_eq!(status(&open, m), FeatureStatus::Ok);
        assert_eq!(move_body(&open, m), body(b, 0));
    }
}

/// Was hinter dem umgehängten Schritt steht, sieht keinen Zwischenstand: Eine zweite Extrusion
/// und ein weiteres Verschieben behalten ihre Bezüge.
#[test]
fn steps_behind_the_rewired_one_keep_their_references() {
    let (mut d, [a, b, ext, m]) = free_neighbour_model(BodyOp::Cut);
    let (s, refs) = skizze(&mut d, &[rect(21.0, 3.0, 23.0, 5.0)]);
    let second = extrusion(&mut d, s, refs, 200.0, BodyOp::Cut, Participants::Auto);
    let last = verschieben(&mut d, body(second, 0), DVec3::new(0.0, 50.0, 0.0));
    assert_eq!(status(&d, last), FeatureStatus::Ok);
    assert_eq!(d.body_key(body(last, 0)), d.body_key(body(b, 0)));
    for list in [vec![body(a, 0), body(b, 0)], vec![body(a, 0)]] {
        set_op(&mut d, ext, BodyOp::Cut, Participants::Fixed(list));
        for id in [ext, m, second, last] {
            assert_eq!(status(&d, id), FeatureStatus::Ok);
        }
        assert_eq!(move_body(&d, last), body(second, 0));
        assert_eq!(d.body_key(body(last, 0)), d.body_key(body(b, 0)));
    }
}

/// Ein späteres Ausschneiden mit fester Liste [A, B]: Gehen beide in einer Vereinigung auf,
/// zeigen beide Bezüge auf denselben Platz; beim Herausnehmen von B trennen sie sich wieder.
#[test]
fn two_references_into_one_join_separate_again() {
    let mut d = Document::new();
    let a = quader(&mut d, "Quader 1", DVec3::splat(10.0), DVec3::ZERO);
    let b = quader(
        &mut d,
        "Quader 2",
        DVec3::splat(10.0),
        DVec3::new(20.0, 0.0, 0.0),
    );
    let (s, refs) = skizze(&mut d, &[rect(5.0, 2.0, 25.0, 8.0)]);
    let only_a = Participants::Fixed(vec![body(a, 0)]);
    let join = extrusion(&mut d, s, refs, 10.0, BodyOp::Join, only_a.clone());
    let (s, refs) = skizze(
        &mut d,
        &[rect(1.0, 1.0, 2.0, 2.0), rect(28.0, 1.0, 29.0, 2.0)],
    );
    let list = Participants::Fixed(vec![body(join, 0), body(b, 0)]);
    let cut = extrusion(&mut d, s, refs, 30.0, BodyOp::Cut, list);
    assert_eq!(status(&d, cut), FeatureStatus::Ok);
    let both = Participants::Fixed(vec![body(a, 0), body(b, 0)]);
    set_op(&mut d, join, BodyOp::Join, both);
    assert_eq!(status(&d, cut), FeatureStatus::Ok);
    assert_eq!(d.body_refs_of(cut), vec![body(join, 0); 2]);
    let reloaded = Document::from_snapshot(d.snapshot(), 0.05).unwrap();
    for mut d in [d, reloaded] {
        set_op(&mut d, join, BodyOp::Join, only_a.clone());
        assert_eq!(status(&d, cut), FeatureStatus::Ok);
        assert_eq!(d.body_refs_of(cut), vec![body(join, 0), body(b, 0)]);
    }
}

/// Schneidet das Werkzeug den aufgenommenen Körper ganz weg, bleibt der spätere Bezug ein
/// benannter Fehler (nie still ein anderer Körper); nach dem Herausnehmen rechnet er wieder.
#[test]
fn body_cut_away_when_taken_in_is_a_named_error() {
    let mut d = Document::new();
    let a = quader(&mut d, "Quader 1", DVec3::splat(10.0), DVec3::ZERO);
    let b = quader(
        &mut d,
        "Quader 2",
        DVec3::splat(2.0),
        DVec3::new(20.0, 4.0, 0.0),
    );
    let (s, refs) = skizze(&mut d, &[rect(5.0, 2.0, 25.0, 8.0)]);
    let only_a = Participants::Fixed(vec![body(a, 0)]);
    let ext = extrusion(&mut d, s, refs, 10.0, BodyOp::Cut, only_a.clone());
    let m = verschieben(&mut d, body(b, 0), DVec3::new(0.0, 0.0, 100.0));
    let both = Participants::Fixed(vec![body(a, 0), body(b, 0)]);
    set_op(&mut d, ext, BodyOp::Cut, both);
    assert_eq!(status(&d, ext), FeatureStatus::Ok);
    assert!(matches!(status(&d, m), FeatureStatus::Error(_)));
    assert_eq!(move_body(&d, m), body(b, 0));
    set_op(&mut d, ext, BodyOp::Cut, only_a);
    assert_eq!(status(&d, m), FeatureStatus::Ok);
}

/// Umstellen von „Neuer Körper“ auf Ausschneiden an B und zurück: Das Verschieben von B folgt.
#[test]
fn switching_to_cut_takes_the_later_move_along() {
    let (mut d, [_, b, ext, m]) = free_neighbour_model(BodyOp::NewBody);
    let only_b = Participants::Fixed(vec![body(b, 0)]);
    set_op(&mut d, ext, BodyOp::Cut, only_b);
    assert_eq!(status(&d, m), FeatureStatus::Ok);
    assert_eq!(move_body(&d, m), body(ext, 0));
    assert_volume(d.body(body(m, 0)).unwrap(), 850.0);
    set_op(&mut d, ext, BodyOp::NewBody, Participants::default());
    assert_eq!(status(&d, m), FeatureStatus::Ok);
    assert_eq!(move_body(&d, m), body(b, 0));
}
