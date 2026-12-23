//! Nacharbeit nach dem Handtest von TP 5a (Extrudieren wie Fusion): stille falsche Körper
//! (Profilwechsel, zwei Seiten mit negativem Abstand), ganz weggeschnittene Körper, Dünn mit
//! negativem Konus, Ziel hinter dem Start und Symmetrisch nur mit Abstand.
//!
//! Die Zahlen der zwei Seiten sind in Fusion gemessen (Rechteck 40 × 20, Volumen in mm³).

use planora_feature::*;
use planora_i18n::tr;
use planora_kernel::Solid;
use planora_math::{DVec2, DVec3, Frame, Tolerance};
use planora_mesh::{TessellationOptions, mass_properties, tessellate};
use planora_sketch::ProfileRef;
use planora_sketch::model::Sketch;

fn volume(s: &Solid) -> f64 {
    let options = TessellationOptions {
        chord_tolerance: 1e-3,
    };
    mass_properties(&tessellate(s, &options).unwrap()).volume
}

fn range(s: &Solid, axis: fn(DVec3) -> f64) -> (f64, f64) {
    let vs: Vec<f64> = s.vertices.iter().map(|(_, v)| axis(v.point)).collect();
    (
        vs.iter().cloned().fold(f64::MAX, f64::min),
        vs.iter().cloned().fold(f64::MIN, f64::max),
    )
}

fn close(a: f64, b: f64, abs: f64) -> bool {
    (a - b).abs() <= abs
}

fn assert_z(s: &Solid, lo: f64, hi: f64) {
    let (a, b) = range(s, |p| p.z);
    assert!(
        close(a, lo, 1e-6) && close(b, hi, 1e-6),
        "z ∈ [{a}, {b}] statt [{lo}, {hi}]"
    );
}

fn assert_volume(s: &Solid, want: f64, abs: f64) {
    let got = volume(s);
    assert!(close(got, want, abs), "Volumen {got} statt {want}");
}

fn bodies_of(d: &Document, e: FeatureId) -> Vec<&Solid> {
    d.visible_bodies()
        .into_iter()
        .filter(|v| v.body.feature == e)
        .map(|v| v.solid)
        .collect()
}

fn one_body(d: &Document, e: FeatureId) -> &Solid {
    assert_eq!(d.feature(e).unwrap().status, FeatureStatus::Ok);
    let b = bodies_of(d, e);
    assert_eq!(b.len(), 1);
    b[0]
}

fn assert_error(d: &Document, e: FeatureId, key_text: &str) {
    match &d.feature(e).unwrap().status {
        FeatureStatus::Error(m) => assert!(m.contains(key_text), "{m}"),
        s => panic!("{s:?}"),
    }
}

fn add_sketch(d: &mut Document, sk: Sketch) -> FeatureId {
    d.add_feature(
        "Skizze 1",
        FeatureKind::Sketch(SketchFeature {
            sketch: sk,
            plane: SketchPlane::Standard(StandardPlane::XY),
            copies: vec![],
            formulas: Default::default(),
            text_formulas: Default::default(),
        }),
    )
    .unwrap()
}

fn extrude(
    d: &mut Document,
    name: &str,
    sketch: FeatureId,
    profiles: ProfileSel,
    height: f64,
    taper: f64,
    options: Option<ExtrudeOptions>,
) -> FeatureId {
    d.add_feature(
        name,
        FeatureKind::Extrude {
            sketch,
            profiles,
            height,
            taper,
            options: options.map(Box::new),
        },
    )
    .unwrap()
}

// ---------------------------------------------------------------------------------------------
// S1: Profilwechsel bei „Neuer Körper“ → spätere Flächenbezüge nie still auf anderer Fläche
// ---------------------------------------------------------------------------------------------

/// Kleinstes x eines Profils (aus Punkten auf dem Umriss).
fn min_x(sk: &Sketch, r: &ProfileRef) -> f64 {
    let p = sk.profiles();
    let i = p.find(r).unwrap();
    p.profiles[i]
        .outer
        .sample(16)
        .iter()
        .map(|q| q.x)
        .fold(f64::MAX, f64::min)
}

/// Skizze mit drei verschachtelten Quadraten (0..30, 5..25, 10..20): Ring außen, Zwischenring,
/// Innenteil. Liefert Dokument, Skizze und die Verweise (Ring, Zwischenring, Innenteil).
fn nested() -> (Document, FeatureId, [ProfileRef; 3]) {
    let mut sk = Sketch::new(Frame::WORLD, "Skizze", Tolerance::default());
    for (a, b) in [(0.0, 30.0), (5.0, 25.0), (10.0, 20.0)] {
        sk.add_rectangle(DVec2::splat(a), DVec2::splat(b)).unwrap();
    }
    let mut refs = sk.profiles().refs;
    assert_eq!(refs.len(), 3);
    refs.sort_by(|a, b| min_x(&sk, a).total_cmp(&min_x(&sk, b)));
    let mut d = Document::new();
    let s = add_sketch(&mut d, sk);
    let [a, b, c]: [ProfileRef; 3] = refs.try_into().unwrap();
    (d, s, [a, b, c])
}

fn top_of(e: FeatureId, at: DVec3) -> FaceRef {
    FaceRef {
        origin: e.0,
        role: "Deckel".into(),
        hint: at,
    }
}

/// Quader daneben, bewegt mit `motion`.
fn move_far_box(d: &mut Document, motion: Motion) -> FeatureId {
    let size = DVec3::ONE;
    let origin = DVec3::splat(100.0);
    let feature = d
        .add_feature("Quader", FeatureKind::Box { size, origin })
        .unwrap();
    let bodies = vec![BodyRef { feature, index: 0 }];
    let m = d
        .add_feature(
            "Verschieben",
            FeatureKind::MoveBodies(BodyMove { bodies, motion }),
        )
        .unwrap();
    assert_eq!(d.feature(m).unwrap().status, FeatureStatus::Ok);
    m
}

/// Stellt die Extrusion `e` auf das Profil `p` um.
fn switch_profile(d: &mut Document, e: FeatureId, p: &ProfileRef) {
    d.update(e, |k| {
        if let FeatureKind::Extrude { profiles, .. } = k {
            *profiles = ProfileSel::Refs(vec![p.clone()]);
        }
    })
    .unwrap();
}

/// Drehung um eine Körperkante: Die Kante des Rings ist nach dem Wechsel auf das Innenteil weg.
#[test]
fn profile_change_never_moves_a_rotation_edge() {
    let (mut d, s, [ring, _, inner]) = nested();
    let sel = ProfileSel::Refs(vec![ring]);
    let r = extrude(&mut d, "Ring", s, sel, 10.0, 0.0, None);
    let body = one_body(&d, r);
    let id = body
        .edges
        .iter()
        .find(|(_, e)| {
            let (a, b) = (body.vertices[e.start].point, body.vertices[e.end].point);
            a.z == 10.0 && b.z == 10.0
        })
        .unwrap()
        .0;
    let edge = EdgeRef::from_edge(body, id, &Tolerance::default()).unwrap();
    let motion = Motion::Rotate {
        axis: LineRef::Axis(planes::AxisRef::Edge(edge.clone())),
        angle_deg: 30.0,
    };
    let m = move_far_box(&mut d, motion);
    switch_profile(&mut d, r, &inner);
    let lost = FeatureError::EdgeNotFound {
        a: edge.a.role,
        b: edge.b.role,
    };
    assert_error(&d, m, &lost.to_string());
}

/// Drehung um eine Drehfläche: Der Mantel des einen Zylinders wird nie still der des anderen.
#[test]
fn profile_change_never_moves_a_revolved_face() {
    let mut sk = Sketch::new(Frame::WORLD, "Skizze", Tolerance::default());
    for x in [0.0, 40.0] {
        let center = sk.add_point(x, 0.0).unwrap();
        sk.add_circle(center, 5.0).unwrap();
    }
    let refs = sk.profiles().refs;
    let mut d = Document::new();
    let s = add_sketch(&mut d, sk);
    let sel = ProfileSel::Refs(vec![refs[0].clone()]);
    let r = extrude(&mut d, "Zylinder", s, sel, 10.0, 0.0, None);
    let body = one_body(&d, r);
    let id = body
        .faces
        .iter()
        .find(|(_, f)| f.tag.as_ref().unwrap().role.starts_with("Wand"))
        .unwrap()
        .0;
    let face = FaceRef::from_face(body, id, &Tolerance::default()).unwrap();
    let motion = Motion::Rotate {
        axis: LineRef::Revolved(face.clone()),
        angle_deg: 30.0,
    };
    let m = move_far_box(&mut d, motion);
    switch_profile(&mut d, r, &refs[1]);
    let dropped = tr!(
        "feature-err-face-profile-dropped",
        role = face.role,
        origin = r.0.to_string()
    );
    assert_error(&d, m, &dropped);
}

/// Auch die Bezüge einer Bewegung (TP 9) wandern nie still auf ein anderes Profil.
#[test]
fn profile_change_never_moves_a_motion_reference() {
    let at = DVec3::new(2.5, 15.0, 10.0);
    let snap = |r| SnapRef::Face {
        face: top_of(r, at),
        at: ucs::FaceAt::Center,
    };
    let origin = || SnapRef::Point(planes::PointRef::Origin);
    let motions: [&dyn Fn(FeatureId) -> Motion; 4] = [
        &|r| Motion::Along {
            dir: DirRef::Plane(planes::PlaneBase::Face(top_of(r, at))),
            distance: 1.0,
        },
        &|r| Motion::PointToPoint {
            from: snap(r),
            to: origin(),
        },
        &|r| Motion::PointToPoint {
            from: origin(),
            to: snap(r),
        },
        &|r| Motion::PointToPosition {
            point: snap(r),
            space: Space::Design,
            position: DVec3::ZERO,
        },
    ];
    for motion in motions {
        let (mut d, s, [ring, _, inner]) = nested();
        let sel = |p: &ProfileRef| ProfileSel::Refs(vec![p.clone()]);
        let r = extrude(&mut d, "Ring", s, sel(&ring), 10.0, 0.0, None);
        let motion = motion(r);
        let m = move_far_box(&mut d, motion);
        switch_profile(&mut d, r, &inner);
        let dropped = tr!(
            "feature-err-face-profile-dropped",
            role = "Deckel",
            origin = r.0.to_string()
        );
        assert_error(&d, m, &dropped);
    }
}

/// Handtest F3: Ring und Innenteil je als Neuer Körper, dann beide Oberseiten als Flächen
/// extrudiert. Die Ring-Extrusion wechselt auf das Innenteil-Profil. Die Flächen-Extrusion darf
/// danach nie still eine Kopie des Innenteils werden: Ihr Bezug auf die Ringoberseite ist
/// verloren (Fehler am Feature).
#[test]
fn profile_change_never_moves_face_ref_to_other_profile() {
    let (mut d, s, [ring, _mid, inner]) = nested();
    let r = extrude(
        &mut d,
        "Ring",
        s,
        ProfileSel::Refs(vec![ring.clone()]),
        10.0,
        0.0,
        None,
    );
    let i = extrude(
        &mut d,
        "Innen",
        s,
        ProfileSel::Refs(vec![inner.clone()]),
        10.0,
        0.0,
        None,
    );
    let faces = vec![
        top_of(r, DVec3::new(2.5, 15.0, 10.0)),
        top_of(i, DVec3::new(15.0, 15.0, 10.0)),
    ];
    let f = extrude(
        &mut d,
        "Flächen",
        r,
        ProfileSel::Faces(faces),
        5.0,
        0.0,
        None,
    );
    let before: f64 = bodies_of(&d, f).iter().map(|s| volume(s)).sum();
    assert!(close(before, (500.0 + 100.0) * 5.0, 1e-3), "{before}");

    d.update(r, |k| {
        if let FeatureKind::Extrude { profiles, .. } = k {
            *profiles = ProfileSel::Refs(vec![inner.clone()]);
        }
    })
    .unwrap();
    assert_eq!(d.feature(r).unwrap().status, FeatureStatus::Ok);
    // Nie still zwei gleiche Körper: Der Bezug auf die Ringoberseite ist verloren.
    let dropped = tr!(
        "feature-err-face-profile-dropped",
        role = "Deckel",
        origin = r.0.to_string()
    );
    match &d.feature(f).unwrap().status {
        FeatureStatus::Error(m) => assert!(m.contains(&dropped), "{m}"),
        s => panic!(
            "{s:?}, Volumen {:?}",
            bodies_of(&d, f)
                .iter()
                .map(|s| volume(s))
                .collect::<Vec<_>>()
        ),
    }
}

/// Ein Profil, das bleibt, behält seine Bezüge: Kommt ein getrenntes Profil hinzu, folgt die
/// Flächen-Extrusion der Ringoberseite weiter.
#[test]
fn profile_added_keeps_face_ref_of_kept_profile() {
    let (mut d, s, [ring, _mid, inner]) = nested();
    let r = extrude(
        &mut d,
        "Ring",
        s,
        ProfileSel::Refs(vec![ring.clone()]),
        10.0,
        0.0,
        None,
    );
    let f = extrude(
        &mut d,
        "Fläche",
        r,
        ProfileSel::Faces(vec![top_of(r, DVec3::new(2.5, 15.0, 10.0))]),
        5.0,
        0.0,
        None,
    );
    d.update(r, |k| {
        if let FeatureKind::Extrude { profiles, .. } = k {
            *profiles = ProfileSel::Refs(vec![ring.clone(), inner.clone()]);
        }
    })
    .unwrap();
    let b = one_body(&d, f);
    assert_volume(b, (900.0 - 400.0) * 5.0, 1e-3);
    assert_z(b, 10.0, 15.0);
}

/// Abschluss TP 7 E1 (B): Eine Ebene mit Versatz „Bis Objekt“ an einer Ecke der Ring-Extrusion.
/// Wechselt die Extrusion auf das Innenteil, nimmt der Punktbezug nie still eine Ecke des
/// Innenteils: Er ist verloren (Fehler an der Ebene). Kommt nur ein Profil hinzu, folgt er.
#[test]
fn profile_change_never_moves_offset_plane_point_to_other_profile() {
    use planora_feature::planes::{PlaneBase, PlaneDef, PlaneFeature, PointRef};
    let corner = |s: &Solid, p: DVec3| {
        let tol = Tolerance::default();
        for (id, e) in s.edges.iter() {
            for (v, end) in [(e.start, false), (e.end, true)] {
                if s.vertices[v].point.distance(p) < 1e-9 {
                    return PointRef::EdgeEnd {
                        edge: EdgeRef::from_edge(s, id, &tol).unwrap(),
                        end,
                    };
                }
            }
        }
        panic!("Ecke {p} fehlt");
    };
    for keep_ring in [false, true] {
        let (mut d, s, [ring, _mid, inner]) = nested();
        let r = extrude(
            &mut d,
            "Ring",
            s,
            ProfileSel::Refs(vec![ring.clone()]),
            10.0,
            0.0,
            None,
        );
        let to = corner(one_body(&d, r), DVec3::new(0.0, 0.0, 10.0));
        let p = d
            .add_feature(
                "Ebene1",
                FeatureKind::Plane(PlaneFeature::new(PlaneDef::Offset {
                    base: PlaneBase::Standard(StandardPlane::XY),
                    distance: 0.0,
                    to: Some(to),
                })),
            )
            .unwrap();
        assert_eq!(d.feature(p).unwrap().status, FeatureStatus::Ok);
        let new = if keep_ring {
            vec![ring.clone(), inner.clone()]
        } else {
            vec![inner.clone()]
        };
        d.update(r, |k| {
            if let FeatureKind::Extrude { profiles, .. } = k {
                *profiles = ProfileSel::Refs(new.clone());
            }
        })
        .unwrap();
        let FeatureKind::Plane(pf) = &d.feature(p).unwrap().kind else {
            panic!()
        };
        let PlaneDef::Offset {
            to: Some(PointRef::EdgeEnd { edge, .. }),
            ..
        } = &pf.def
        else {
            panic!("{:?}", pf.def)
        };
        let dropped = [&edge.a, &edge.b]
            .iter()
            .any(|f| f.role.starts_with('\u{2205}'));
        assert_eq!(dropped, !keep_ring, "{edge:?}");
        if keep_ring {
            assert_eq!(d.feature(p).unwrap().status, FeatureStatus::Ok);
        } else {
            assert!(
                matches!(d.feature(p).unwrap().status, FeatureStatus::Error(_)),
                "{:?}",
                d.feature(p).unwrap().status
            );
        }
    }
}

// ---------------------------------------------------------------------------------------------
// S2: Zwei Seiten mit negativem Abstand (Fusion: symmetrische Differenz der beiden Arme)
// ---------------------------------------------------------------------------------------------

/// Rechteck 40 × 20 auf XY, zwei Seiten mit `d1`/Konus `t1` und `d2`.
fn two_sides(d1: f64, t1: f64, d2: f64) -> (Document, FeatureId) {
    two_sides_thin(d1, t1, d2, None)
}

fn two_sides_thin(d1: f64, t1: f64, d2: f64, thin: Option<Thin>) -> (Document, FeatureId) {
    let mut sk = Sketch::new(Frame::WORLD, "Skizze", Tolerance::default());
    sk.add_rectangle(DVec2::ZERO, DVec2::new(40.0, 20.0))
        .unwrap();
    let refs = sk.profiles().refs;
    let mut d = Document::new();
    let s = add_sketch(&mut d, sk);
    let o = ExtrudeOptions {
        direction: ExtrudeDirection2::TwoSides(Side2 {
            extent: Extent::Distance,
            distance: d2,
            taper: 0.0,
        }),
        thin,
        ..Default::default()
    };
    let e = extrude(
        &mut d,
        "Extrusion 1",
        s,
        ProfileSel::Refs(refs),
        d1,
        t1,
        Some(o),
    );
    (d, e)
}

#[test]
fn two_sides_15_minus5() {
    let (d, e) = two_sides(15.0, 0.0, -5.0);
    let s = one_body(&d, e);
    assert_volume(s, 8000.0, 1e-3);
    assert_z(s, 5.0, 15.0);
}

#[test]
fn two_sides_minus15_5() {
    let (d, e) = two_sides(-15.0, 0.0, 5.0);
    let s = one_body(&d, e);
    assert_volume(s, 8000.0, 1e-3);
    assert_z(s, -15.0, -5.0);
}

#[test]
fn two_sides_minus15_minus5() {
    let (d, e) = two_sides(-15.0, 0.0, -5.0);
    let s = one_body(&d, e);
    assert_volume(s, 16000.0, 1e-3);
    assert_z(s, -15.0, 5.0);
}

#[test]
fn two_sides_15_minus20() {
    let (d, e) = two_sides(15.0, 0.0, -20.0);
    let s = one_body(&d, e);
    assert_volume(s, 4000.0, 1e-3);
    assert_z(s, 15.0, 20.0);
}

#[test]
fn two_sides_taper_15_minus5() {
    let (d, e) = two_sides(15.0, 5.0, -5.0);
    let s = one_body(&d, e);
    assert_volume(s, 9215.5, 0.1);
    assert_z(s, 0.0, 15.0);
    let (lo, hi) = range(s, |p| p.x);
    assert!(
        close(lo, -1.312, 1e-3) && close(hi, 41.312, 1e-3),
        "x {lo}..{hi}"
    );
}

#[test]
fn two_sides_taper_15_5_unchanged() {
    let (d, e) = two_sides(15.0, 5.0, 5.0);
    let s = one_body(&d, e);
    assert_volume(s, 17215.5, 0.1);
    assert_z(s, -5.0, 15.0);
}

/// Dünn rechnet die Seiten genauso: Rohr 40 × 20 mit Wand 1 (innen), z 5..15.
#[test]
fn two_sides_thin_15_minus5() {
    let thin = Thin {
        thickness: 1.0,
        location: WallLocation::Side1,
        tangent_chain: true,
    };
    let (d, e) = two_sides_thin(15.0, 0.0, -5.0, Some(thin));
    let s = one_body(&d, e);
    assert_volume(s, (800.0 - 38.0 * 18.0) * 10.0, 1e-3);
    assert_z(s, 5.0, 15.0);
}

/// Gleich lange Arme in dieselbe Richtung heben sich auf: benannter Fehler, kein Körper.
#[test]
fn two_sides_cancel_is_named_error() {
    let (d, e) = two_sides(10.0, 0.0, -10.0);
    assert_error(&d, e, &tr!("extrude-sides-cancel"));
}

// ---------------------------------------------------------------------------------------------
// F2: Ausschneiden, das einen Körper ganz entfernt (Fusion: kein Fehler, der Körper verschwindet)
// ---------------------------------------------------------------------------------------------

/// Quader 10³ im Ursprung (B) und einer bei x = 50 (A); Ausschnitt-Werkzeug über ganz B ab
/// z = −5 mit Höhe `height`.
fn cut_doc(height: f64, participants: Participants) -> (Document, [FeatureId; 3]) {
    let mut d = Document::new();
    let a = d
        .add_feature(
            "Quader 1",
            FeatureKind::Box {
                size: DVec3::splat(10.0),
                origin: DVec3::new(50.0, 0.0, 0.0),
            },
        )
        .unwrap();
    let b = d
        .add_feature(
            "Quader 2",
            FeatureKind::Box {
                size: DVec3::splat(10.0),
                origin: DVec3::ZERO,
            },
        )
        .unwrap();
    let mut sk = Sketch::new(Frame::WORLD, "Skizze", Tolerance::default());
    sk.add_rectangle(DVec2::splat(-1.0), DVec2::splat(11.0))
        .unwrap();
    let refs = sk.profiles().refs;
    let s = add_sketch(&mut d, sk);
    let o = ExtrudeOptions {
        start: ExtrudeStart::Offset(-5.0),
        op: BodyOp::Cut,
        participants: match participants {
            Participants::Fixed(_) => Participants::Fixed(vec![BodyRef {
                feature: b,
                index: 0,
            }]),
            p => p,
        },
        ..Default::default()
    };
    let e = extrude(
        &mut d,
        "Extrusion 1",
        s,
        ProfileSel::Refs(refs),
        height,
        0.0,
        Some(o),
    );
    (d, [a, b, e])
}

#[test]
fn cut_removing_whole_body_is_valid_and_body_disappears() {
    for p in [Participants::Auto, Participants::Fixed(vec![])] {
        let (d, [a, b, e]) = cut_doc(20.0, p.clone());
        assert_eq!(d.feature(e).unwrap().status, FeatureStatus::Ok, "{p:?}");
        let vis: Vec<BodyRef> = d.visible_bodies().into_iter().map(|v| v.body).collect();
        assert_eq!(
            vis,
            vec![BodyRef {
                feature: a,
                index: 0
            }],
            "{p:?}"
        );
        // Der Platz ist verbraucht.
        assert!(
            d.consumed_by(e).contains(&BodyRef {
                feature: b,
                index: 0
            }),
            "{p:?}"
        );
    }
}

/// Die Berührungsprobe des Fensters zählt einen ganz verschluckten Körper als berührt.
#[test]
fn swallowed_body_counts_as_touched() {
    let (d, [_, b, e]) = cut_doc(20.0, Participants::Auto);
    let kind = d.feature(e).unwrap().kind.clone();
    let touched = extrude_touched_bodies(&d, &kind, Some(e)).unwrap();
    assert_eq!(
        touched,
        vec![BodyRef {
            feature: b,
            index: 0
        }]
    );
}

/// Ein späterer Bezug auf den ganz entfernten Körper ist ein Fehler, nie still ein anderer.
#[test]
fn later_ref_to_removed_body_is_error() {
    let (mut d, [_, _, e]) = cut_doc(8.0, Participants::Auto);
    let m = d
        .add_feature(
            "Verschieben 1",
            FeatureKind::Move {
                body: BodyRef {
                    feature: e,
                    index: 0,
                },
                delta: DVec3::new(0.0, 0.0, 100.0),
            },
        )
        .unwrap();
    assert_eq!(d.feature(m).unwrap().status, FeatureStatus::Ok);
    d.update(e, |k| {
        if let FeatureKind::Extrude { height, .. } = k {
            *height = 20.0;
        }
    })
    .unwrap();
    assert_eq!(d.feature(e).unwrap().status, FeatureStatus::Ok);
    assert!(
        matches!(d.feature(m).unwrap().status, FeatureStatus::Error(_)),
        "{:?}",
        d.feature(m).unwrap().status
    );
}

// ---------------------------------------------------------------------------------------------
// F1: Dünn mit negativem Konus (Handtest: Rechteck 16 × 12, Wand 1, Abstand 10, ab −3° abgelehnt)
// ---------------------------------------------------------------------------------------------

/// Rechteck 16 × 12 als Skizzenprofil, dünn mit Wand `wall` (Seite 1), Abstand 10, Konus `deg`.
fn thin_rect(wall: f64, deg: f64) -> (Document, FeatureId) {
    thin_rect_at(wall, deg, WallLocation::Side1)
}

/// Wie [`thin_rect`], mit Wandposition `location`.
fn thin_rect_at(wall: f64, deg: f64, location: WallLocation) -> (Document, FeatureId) {
    let mut sk = Sketch::new(Frame::WORLD, "Skizze", Tolerance::default());
    sk.add_rectangle(DVec2::ZERO, DVec2::new(16.0, 12.0))
        .unwrap();
    let refs = sk.profiles().refs;
    let mut d = Document::new();
    let s = add_sketch(&mut d, sk);
    let o = ExtrudeOptions {
        thin: Some(Thin {
            thickness: wall,
            location,
            tangent_chain: true,
        }),
        ..Default::default()
    };
    let e = extrude(
        &mut d,
        "Extrusion 1",
        s,
        ProfileSel::Refs(refs),
        10.0,
        deg,
        Some(o),
    );
    (d, e)
}

/// Handtest F1, in Fusion gemessen (Dünn, Abstand 10, Wand 1, Konus auf Seite 1; Rechteck
/// 16 × 12): Die Wand neigt sich als Ganzes, waagerecht ist sie 1 / cos(Konus) stark, Boden und
/// Deckel bleiben eben. Volumen auf 0,01 mm³ (Fusion zeigt zwei Nachkommastellen), Hülle auf
/// 0,001 mm.
#[test]
fn thin_closed_taper_matches_fusion() {
    let cases = [
        (WallLocation::Side1, 5.0, 556.96, (-0.875, 16.875)),
        (WallLocation::Side1, -5.0, 486.70, (0.0, 16.0)),
        (WallLocation::Side1, 0.0, 520.0, (0.0, 16.0)),
        (WallLocation::Side2, 5.0, 637.57, (-1.879, 17.879)),
        (WallLocation::Side2, -5.0, 567.32, (-1.004, 17.004)),
        (WallLocation::Side2, 0.0, 600.0, (-1.0, 17.0)),
    ];
    for (loc, deg, vol, (x0, x1)) in cases {
        let (d, e) = thin_rect_at(1.0, deg, loc);
        let s = one_body(&d, e);
        let got = volume(s);
        assert!(
            close(got, vol, 0.01),
            "{loc:?} {deg}°: Volumen {got} statt {vol}"
        );
        let (lo, hi) = range(s, |p| p.x);
        assert!(
            close(lo, x0, 1e-3) && close(hi, x1, 1e-3),
            "{loc:?} {deg}°: x {lo}..{hi} statt {x0}..{x1}"
        );
        assert_z(s, 0.0, 10.0);
    }
}

/// Handtest F1, in Fusion gemessen: offene Linie (0,0)→(16,0), Wand Seite 1 (y 0..1), Abstand
/// 10, Wand 1. Die Wand neigt sich als Ganzes (gleiches Volumen bei ±5°), Boden und Deckel
/// stehen senkrecht zur Wand; keine Grenze an der Wandstärke.
#[test]
fn thin_open_line_taper_matches_fusion() {
    for (deg, (y0, y1), (z0, z1)) in [
        (5.0, (-0.875, 0.996), (0.0, 10.087)),
        (-5.0, (0.0, 1.871), (-0.087, 10.0)),
        // Nicht gemessen, aus derselben Regel: bei 30° keine Grenze an der Wandstärke.
        (30.0, (-5.774, 0.866), (0.0, 10.5)),
    ] {
        let mut sk = Sketch::new(Frame::WORLD, "Skizze", Tolerance::default());
        let pa = sk.add_point(0.0, 0.0).unwrap();
        let pb = sk.add_point(16.0, 0.0).unwrap();
        let c = sk.add_line(pa, pb).unwrap();
        let mut d = Document::new();
        let s = add_sketch(&mut d, sk);
        let o = ExtrudeOptions {
            thin: Some(Thin {
                thickness: 1.0,
                location: WallLocation::Side1,
                tangent_chain: true,
            }),
            ..Default::default()
        };
        let e = extrude(
            &mut d,
            "E",
            s,
            ProfileSel::Curves(vec![c]),
            10.0,
            deg,
            Some(o),
        );
        let b = one_body(&d, e);
        let want = 160.0 / f64::to_radians(deg).cos();
        assert_volume(b, want, 0.01);
        let (lo, hi) = range(b, |p| p.y);
        assert!(
            close(lo, y0, 1e-3) && close(hi, y1, 1e-3),
            "{deg}°: y {lo}..{hi}"
        );
        let (lo, hi) = range(b, |p| p.z);
        assert!(
            close(lo, z0, 1e-3) && close(hi, z1, 1e-3),
            "{deg}°: z {lo}..{hi}"
        );
        let (lo, hi) = range(b, |p| p.x);
        assert!(
            close(lo, 0.0, 1e-9) && close(hi, 16.0, 1e-9),
            "x {lo}..{hi}"
        );
    }
}

/// Abgelehnt wird erst, wenn das Profil selbst zusammenfällt (das Loch bei 10 mm und
/// atan(5/10) ≈ 26,6°).
#[test]
fn thin_taper_rejected_only_when_profile_collapses() {
    let (d, e) = thin_rect(1.0, -30.0);
    assert!(matches!(
        d.feature(e).unwrap().status,
        FeatureStatus::Error(_)
    ));
}

// ---------------------------------------------------------------------------------------------
// F4: Verbinden → Neuer Körper; der spätere Bezug folgt dem wieder freien Ausgangskörper
// ---------------------------------------------------------------------------------------------

/// Extrusion 1 verbindet ein Werkzeug mit Quader 1; ein späteres Verschieben meint das Ergebnis
/// (Kennung von Quader 1). Nach dem Umstellen auf „Neuer Körper“ liegt Quader 1 wieder
/// unverändert da: Der Bezug folgt ihm (wie das Fenster ankündigt: „wird umgehängt“), statt zu
/// melden, Quader 1 sei nicht mehr vorhanden.
#[test]
fn join_to_new_body_later_ref_follows_original_body() {
    let mut d = Document::new();
    let q = d
        .add_feature(
            "Quader 1",
            FeatureKind::Box {
                size: DVec3::splat(10.0),
                origin: DVec3::ZERO,
            },
        )
        .unwrap();
    let mut sk = Sketch::new(Frame::WORLD, "Skizze", Tolerance::default());
    sk.add_rectangle(DVec2::splat(2.0), DVec2::splat(4.0))
        .unwrap();
    let refs = sk.profiles().refs;
    let s = add_sketch(&mut d, sk);
    let o = ExtrudeOptions {
        start: ExtrudeStart::Offset(10.0),
        op: BodyOp::Join,
        participants: Participants::Fixed(vec![BodyRef {
            feature: q,
            index: 0,
        }]),
        ..Default::default()
    };
    let e = extrude(
        &mut d,
        "Extrusion 1",
        s,
        ProfileSel::Refs(refs),
        5.0,
        0.0,
        Some(o),
    );
    assert_eq!(d.feature(e).unwrap().status, FeatureStatus::Ok);
    let m = d
        .add_feature(
            "Verschieben 1",
            FeatureKind::Move {
                body: BodyRef {
                    feature: e,
                    index: 0,
                },
                delta: DVec3::new(100.0, 0.0, 0.0),
            },
        )
        .unwrap();
    assert_eq!(d.feature(m).unwrap().status, FeatureStatus::Ok);
    d.update(e, |k| {
        if let FeatureKind::Extrude {
            options: Some(o), ..
        } = k
        {
            o.op = BodyOp::NewBody;
        }
    })
    .unwrap();
    assert_eq!(d.feature(m).unwrap().status, FeatureStatus::Ok);
    match &d.feature(m).unwrap().kind {
        FeatureKind::Move { body, .. } => assert_eq!(
            *body,
            BodyRef {
                feature: q,
                index: 0
            }
        ),
        k => panic!("{k:?}"),
    }
    // Verschoben ist Quader 1 (Volumen 1000), das Werkzeug bleibt als eigener Körper stehen.
    let moved = bodies_of(&d, m);
    assert_eq!(moved.len(), 1);
    assert_volume(moved[0], 1000.0, 1e-3);
    assert_eq!(bodies_of(&d, e).len(), 1);
}

// ---------------------------------------------------------------------------------------------
// D5: angrenzende ebene Flächen ergeben einen Körper; D6: schräge Startebene (in Fusion gemessen)
// ---------------------------------------------------------------------------------------------

/// Handtest D5 (Fusion): zwei Quader 20×20×10 nebeneinander, beide Deckflächen als Profil,
/// Neuer Körper, Abstand 5 → ein Körper x 0..40, z 10..15.
#[test]
fn adjacent_faces_make_one_body() {
    let mut d = Document::new();
    let mut ids = Vec::new();
    for x in [0.0, 20.0] {
        let mut sk = Sketch::new(Frame::WORLD, "Skizze", Tolerance::default());
        sk.add_rectangle(DVec2::new(x, 0.0), DVec2::new(x + 20.0, 20.0))
            .unwrap();
        let refs = sk.profiles().refs;
        let s = add_sketch(&mut d, sk);
        ids.push(extrude(
            &mut d,
            "Quader",
            s,
            ProfileSel::Refs(refs),
            10.0,
            0.0,
            None,
        ));
    }
    let faces = vec![
        top_of(ids[0], DVec3::new(10.0, 10.0, 10.0)),
        top_of(ids[1], DVec3::new(30.0, 10.0, 10.0)),
    ];
    let e = extrude(
        &mut d,
        "Flächen",
        ids[0],
        ProfileSel::Faces(faces),
        5.0,
        0.0,
        Some(ExtrudeOptions {
            op: BodyOp::NewBody,
            ..Default::default()
        }),
    );
    let b = one_body(&d, e);
    assert_volume(b, 4000.0, 1e-6);
    assert_z(b, 10.0, 15.0);
    let (lo, hi) = range(b, |p| p.x);
    assert!(
        close(lo, 0.0, 1e-6) && close(hi, 40.0, 1e-6),
        "x {lo}..{hi}"
    );
}

/// Getrennte Flächen bleiben eigene Körper.
#[test]
fn separate_faces_stay_separate_bodies() {
    let mut d = Document::new();
    let mut ids = Vec::new();
    for x in [0.0, 30.0] {
        let mut sk = Sketch::new(Frame::WORLD, "Skizze", Tolerance::default());
        sk.add_rectangle(DVec2::new(x, 0.0), DVec2::new(x + 20.0, 20.0))
            .unwrap();
        let refs = sk.profiles().refs;
        let s = add_sketch(&mut d, sk);
        ids.push(extrude(
            &mut d,
            "Quader",
            s,
            ProfileSel::Refs(refs),
            10.0,
            0.0,
            None,
        ));
    }
    let faces = vec![
        top_of(ids[0], DVec3::new(10.0, 10.0, 10.0)),
        top_of(ids[1], DVec3::new(40.0, 10.0, 10.0)),
    ];
    let e = extrude(
        &mut d,
        "Flächen",
        ids[0],
        ProfileSel::Faces(faces),
        5.0,
        0.0,
        Some(ExtrudeOptions {
            op: BodyOp::NewBody,
            ..Default::default()
        }),
    );
    assert_eq!(bodies_of(&d, e).len(), 2);
}

/// Ebene `angle` Grad um die x-Achse durch den Ursprung gekippt.
fn tilted(d: &mut Document, angle: f64) -> FeatureId {
    d.add_feature(
        "Ebene 1",
        FeatureKind::Plane(planes::PlaneFeature::new(planes::PlaneDef::Angle {
            axis: planes::AxisRef::Standard(planes::StdAxis::X),
            angle,
        })),
    )
    .unwrap()
}

/// Handtest D6 (Fusion): Rechteck 40×20 auf XY von (0,10) bis (40,30), Startebene um die
/// x-Achse 20° gekippt, Abstand 10 → Volumen 8000, z 3,64..20,919.
#[test]
fn slanted_start_plane_like_fusion() {
    let mut d = Document::new();
    let mut sk = Sketch::new(Frame::WORLD, "Skizze", Tolerance::default());
    sk.add_rectangle(DVec2::new(0.0, 10.0), DVec2::new(40.0, 30.0))
        .unwrap();
    let refs = sk.profiles().refs;
    let s = add_sketch(&mut d, sk);
    let p = tilted(&mut d, 20.0);
    let e = extrude(
        &mut d,
        "E",
        s,
        ProfileSel::Refs(refs),
        10.0,
        0.0,
        Some(ExtrudeOptions {
            start: ExtrudeStart::Object(planes::PlaneBase::Plane(p)),
            ..Default::default()
        }),
    );
    let b = one_body(&d, e);
    assert_volume(b, 8000.0, 1e-3);
    let t = 20f64.to_radians().tan();
    assert_z(b, 10.0 * t, 30.0 * t + 10.0);
}

/// Schräger Start mit Konus: benannte Ablehnung statt eines falschen Körpers.
#[test]
fn slanted_start_with_taper_is_named_error() {
    let mut d = Document::new();
    let mut sk = Sketch::new(Frame::WORLD, "Skizze", Tolerance::default());
    sk.add_rectangle(DVec2::new(0.0, 10.0), DVec2::new(40.0, 30.0))
        .unwrap();
    let refs = sk.profiles().refs;
    let s = add_sketch(&mut d, sk);
    let p = tilted(&mut d, 20.0);
    let e = extrude(
        &mut d,
        "E",
        s,
        ProfileSel::Refs(refs),
        10.0,
        5.0,
        Some(ExtrudeOptions {
            start: ExtrudeStart::Object(planes::PlaneBase::Plane(p)),
            ..Default::default()
        }),
    );
    assert_error(&d, e, &tr!("extrude-start-slanted-limits"));
}

// ---------------------------------------------------------------------------------------------
// Handtest 2, H2 b: Ausschneiden mit der Grundfläche eines Zapfens nach unten
// ---------------------------------------------------------------------------------------------

/// Quader 40 × 30 × 20 (Deckfläche z = 0), Zapfen 16 × 12 × 10 mit Verbinden darauf, dann
/// dieselbe Skizze 10 nach unten ausgeschnitten. Seitenflächen von Werkzeug und Zapfen sind
/// deckungsgleich; der Zapfen hängt danach nur an seinen Bodenkanten. Früher: „Kante N wird
/// 4-mal verwendet“. Jetzt wie Fusion: ein Körper mit nicht mannigfaltigen Kanten.
#[test]
fn cut_below_boss_with_same_footprint_is_valid() {
    let mut d = Document::new();
    d.add_feature(
        "Quader 1",
        FeatureKind::Box {
            size: DVec3::new(40.0, 30.0, 20.0),
            origin: DVec3::new(-20.0, -15.0, -20.0),
        },
    )
    .unwrap();
    let mut sk = Sketch::new(Frame::WORLD, "Skizze", Tolerance::default());
    sk.add_rectangle(DVec2::new(-8.0, -6.0), DVec2::new(8.0, 6.0))
        .unwrap();
    let s = add_sketch(&mut d, sk);
    let op = |op| ExtrudeOptions {
        op,
        participants: Participants::Auto,
        ..Default::default()
    };
    let boss = extrude(
        &mut d,
        "Zapfen",
        s,
        ProfileSel::Index(0),
        10.0,
        0.0,
        Some(op(BodyOp::Join)),
    );
    assert_eq!(d.feature(boss).unwrap().status, FeatureStatus::Ok);
    let cut = extrude(
        &mut d,
        "Tasche",
        s,
        ProfileSel::Index(0),
        -10.0,
        0.0,
        Some(op(BodyOp::Cut)),
    );
    assert_eq!(d.feature(cut).unwrap().status, FeatureStatus::Ok);
    let bodies: Vec<&Solid> = d.visible_bodies().into_iter().map(|v| v.solid).collect();
    assert_eq!(bodies.len(), 1);
    assert_eq!(bodies[0].shells.len(), 1);
    assert_z(bodies[0], -20.0, 10.0);
    // Die Tasche nimmt so viel weg, wie der Zapfen dazugibt.
    assert_volume(bodies[0], 40.0 * 30.0 * 20.0, 1e-3);
}
