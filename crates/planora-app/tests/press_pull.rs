//! „Drücken/Ziehen“ (Q, TP 13 Etappe 2, Task 7): Die Auswahl entscheidet, welches Fenster sich
//! öffnet. Bei Flächen ändert „Automatisch“ wie in Fusion die Extrusion bzw. Rundung, aus der die
//! Fläche stammt, ohne neuen Schritt; „Neuer Versatz“ legt einen Schritt an.

mod common;

use common::window_rig::*;
use egui::Key;
use planora_app::command_catalog::availability;
use planora_app::commands;
use planora_app::create_dialog::CreateDialog;
use planora_app::extrude_preview::ExtrudePreview;
use planora_app::face_edit_step::FaceStep;
use planora_app::keymap::Action;
use planora_app::offset_face_dialog::{OffsetFaceForm, OffsetType};
use planora_app::state::AppState;
use planora_feature::planes::{AxisRef, PlaneBase, PointRef};
use planora_feature::{
    AlignRef, BlendArt, BodyMove, BodyRef, BodyScale, DirRef, Extent, ExtrudeDirection2,
    ExtrudeOptions, FaceAt, FacePick, FeatureId, FeatureKind, FeatureStatus, FieldKey, LineRef,
    Motion, ProfileSel, ScaleFactors, Side2, SketchPlane, SnapRef, Space, StandardPlane,
    TaperExtent, TaperSpec, TaperType,
};
use planora_kernel::{Face, Id, Surface};
use planora_math::{DQuat, DVec2, DVec3, Tolerance};
use planora_render::{EdgeRef, FaceRef, Pick};
use planora_sketch::constraint::ConstraintKind;

const D: FieldKey = FieldKey::Abstand;

fn form(rig: &mut Rig) -> &mut OffsetFaceForm {
    match rig.tab().dialog.as_mut() {
        Some(CreateDialog::OffsetFace(f)) => f,
        d => panic!("„Fläche versetzen“ ist nicht offen: {d:?}"),
    }
}

fn select(rig: &mut Rig, body: usize, face: Id<Face>) {
    rig.st()
        .set_selection(Some(Pick::Face(FaceRef { body, face })));
}

/// Skizze 40×30 auf XY, `height` hoch extrudiert.
fn extruded(height: f64) -> (Rig, FeatureId) {
    let mut w = ws();
    let s = &mut w.active_tab_mut().state;
    let sk = s
        .add_sketch(SketchPlane::Standard(StandardPlane::XY))
        .unwrap();
    s.open_sketch(sk).unwrap();
    let (_, sketch) = s.session_sketch_mut().unwrap();
    sketch
        .add_rectangle(DVec2::ZERO, DVec2::new(40.0, 30.0))
        .unwrap();
    s.close_sketch();
    let kind = FeatureKind::Extrude {
        sketch: sk,
        profiles: ProfileSel::Index(0),
        height,
        taper: 0.0,
        options: Some(Box::new(ExtrudeOptions::default())),
    };
    let id = s.document.add_feature("Extrusion 1", kind).unwrap();
    s.refresh();
    s.set_selection(None);
    s.selected_body = None;
    s.selected_feature = None;
    w.observe_history(false);
    (Rig::new(w), id)
}

fn height(rig: &mut Rig, id: FeatureId) -> f64 {
    let f = rig.st().document.feature(id).unwrap();
    assert_eq!(f.status, FeatureStatus::Ok);
    match &f.kind {
        FeatureKind::Extrude { height, .. } => *height,
        k => panic!("{k:?}"),
    }
}

/// Quader mit gerundeter Kante (r 5) und seine Rundungsfläche.
fn rounded() -> (Rig, FeatureId, Id<Face>) {
    let (mut rig, _) = box_rig();
    let s = rig.st();
    let solid = &s.bodies[0].solid;
    let up =
        |a: DVec3, b: DVec3| (a - b).length() > 1.0 && (a - b).x.abs() + (a - b).y.abs() < 1e-9;
    let edge = solid
        .edges
        .iter()
        .find(|(_, e)| {
            let p = |v| solid.vertices.get(v).unwrap().point;
            up(p(e.start), p(e.end))
        })
        .unwrap()
        .0;
    s.add_blend(0, &[edge], BlendArt::Rundung { radius: 5.0 }, false)
        .unwrap();
    s.set_selection(None);
    s.selected_body = None;
    let id = s.document.features().last().unwrap().id;
    let solid = &s.bodies[0].solid;
    let round = solid
        .faces
        .iter()
        .find(|(_, f)| matches!(f.surface, planora_kernel::Surface::Cylinder { .. }))
        .unwrap()
        .0;
    rig.settle();
    (rig, id, round)
}

fn radius(rig: &mut Rig, id: FeatureId) -> f64 {
    match &rig.st().document.feature(id).unwrap().kind {
        FeatureKind::Verrunden {
            art: BlendArt::Rundung { radius },
            ..
        } => *radius,
        k => panic!("{k:?}"),
    }
}

// ---- Flächen --------------------------------------------------------------------------------

/// Quader ohne Skizze: Es gibt nichts Vorhandenes zu ändern, also ein neuer Versatz.
#[test]
fn face_opens_offset() {
    let (mut rig, _) = box_rig();
    let top = face(rig.st(), 0, DVec3::Z);
    select(&mut rig, 0, top);
    rig.press(Key::Q);
    let f = form(&mut rig);
    assert_eq!((f.pick_count(), f.value(D)), (1, 0.0));
    assert_eq!(f.offset_type(), Some(OffsetType::Automatic));
    let seen = rig.settle();
    let tops: Vec<f32> = ["Flächen", "Versatztyp", "Abstand"]
        .iter()
        .map(|t| label_of(&seen, t).top())
        .collect();
    assert!(tops.windows(2).all(|w| w[0] < w[1]), "{tops:?}");
    form(&mut rig).set_text(D, "5");
    rig.press(Key::Enter);
    let last = rig.st().document.features().last().unwrap().kind.clone();
    assert!(matches!(last, FeatureKind::OffsetFaces(s) if s.distance == 5.0));
}

/// Fusion: Q auf die Oberseite zeigt den Abstand der Extrusion und ändert ihn.
#[test]
fn end_face_changes_the_extrusion() {
    let (mut rig, id) = extruded(20.0);
    let steps = rig.tab().history().undo_len();
    let top = face(rig.st(), 0, DVec3::Z);
    select(&mut rig, 0, top);
    rig.press(Key::Q);
    assert_eq!(form(&mut rig).value(D), 20.0);
    // Der Pfeil sitzt auf der Fläche, gemessen ab der Skizze.
    let g = rig.st().extrude_grip.expect("Pfeil").spec;
    assert!((g.origin.z).abs() < 1e-9 && (g.dir - DVec3::Z).length() < 1e-9);
    assert_eq!(g.side1, 20.0);
    drag_grip(&mut rig, &[28.0]);
    assert_eq!(form(&mut rig).value(D), 28.0);
    wait_ready(&mut rig);
    rig.settle();
    let pv = rig.st().extrude_preview.as_ref().unwrap();
    assert_eq!(pv.error(), None);
    assert!((mesh_top(pv.marks()) - 28.0).abs() < 1e-6);
    assert_eq!(height(&mut rig, id), 20.0, "die Vorschau ändert nichts");
    rig.press(Key::Enter);
    assert!(rig.tab().dialog.is_none());
    assert_eq!(height(&mut rig, id), 28.0);
    assert_eq!(rig.st().document.features().len(), 2, "kein neuer Schritt");
    assert_eq!(rig.tab().history().undo_len(), steps + 1);
    run_action(&mut rig, Action::Undo);
    assert_eq!(height(&mut rig, id), 20.0);
}

fn whole(id: FeatureId) -> BodyRef {
    BodyRef {
        feature: id,
        index: 0,
    }
}

/// Ein verschobener und gedrehter Körper behält die Zahl seiner Extrusion (TP 9): Q ändert sie, und
/// der Pfeil steht auf der gedrehten Fläche.
#[test]
fn end_face_of_a_moved_body_changes_the_extrusion() {
    let (mut rig, id) = extruded(20.0);
    let motion = Motion::Free {
        // Hochachse → X.
        rotation: DQuat::from_rotation_y(std::f64::consts::FRAC_PI_2),
        translation: DVec3::new(0.0, 50.0, 0.0),
    };
    let kind = FeatureKind::MoveBodies(BodyMove {
        bodies: vec![whole(id)],
        motion,
    });
    rig.st().add_feature(None, kind).unwrap();
    let top = face(rig.st(), 0, DVec3::X);
    select(&mut rig, 0, top);
    rig.press(Key::Q);
    assert_eq!(form(&mut rig).value(D), 20.0);
    let g = rig.st().extrude_grip.expect("Pfeil").spec;
    assert!((g.dir - DVec3::X).length() < 1e-9 && g.origin.x.abs() < 1e-9);
    drag_grip(&mut rig, &[28.0]);
    wait_ready(&mut rig);
    rig.press(Key::Enter);
    assert_eq!(height(&mut rig, id), 28.0);
    assert_eq!(rig.st().document.features().len(), 3, "kein neuer Schritt");
}

/// Nach „Maßstab“ passt die Zahl der Extrusion nicht mehr zum Weg der Fläche: Q legt einen neuen
/// Versatz an, in wahrer Größe.
#[test]
fn end_face_of_a_scaled_body_gets_a_new_offset() {
    let (mut rig, id) = extruded(20.0);
    let kind = FeatureKind::ScaleBodies(BodyScale {
        bodies: vec![whole(id)],
        point: PointRef::Origin,
        factors: ScaleFactors::Uniform(2.0),
    });
    rig.st().add_feature(None, kind).unwrap();
    let top = face(rig.st(), 0, DVec3::Z);
    select(&mut rig, 0, top);
    rig.press(Key::Q);
    assert_eq!(form(&mut rig).value(D), 0.0);
    drag_grip(&mut rig, &[8.0]);
    wait_ready(&mut rig);
    rig.press(Key::Enter);
    assert_eq!(height(&mut rig, id), 20.0);
    let steps = rig.st().document.features();
    assert!(matches!(
        steps.last().unwrap().kind,
        FeatureKind::OffsetFaces(_)
    ));
    let solid = &rig.st().bodies[0].solid;
    let top = solid.vertices.iter().map(|(_, v)| v.point.z);
    let top = top.fold(f64::MIN, f64::max);
    assert!((top - 48.0).abs() < 1e-6, "{top}");
}

/// Die Tangentenkette der Verjüngung lässt den Deckel hinter einer Rundung stehen: Q ändert dort
/// weiter die Höhe der Extrusion.
#[test]
fn a_lid_beside_a_leaned_wall_still_changes_the_extrusion() {
    let (mut rig, _) = extruded(20.0);
    let solid = rig.st().bodies[0].solid.clone();
    let on = |v| {
        let p: DVec3 = solid.vertices[v].point;
        (p.x - 40.0).abs() < 1e-9 && (p.z - 20.0).abs() < 1e-9
    };
    let mut edges = solid.edges.iter();
    let rim = edges.find(|(_, e)| on(e.start) && on(e.end)).unwrap().0;
    rig.st()
        .add_blend(0, &[rim], BlendArt::Rundung { radius: 2.0 }, false)
        .unwrap();
    let right = face(rig.st(), 0, DVec3::X);
    let s = &rig.st().bodies[0];
    let r = planora_feature::FaceRef::from_face(&s.solid, right, &Tolerance::default()).unwrap();
    let body = whole(rig.st().document.features().last().unwrap().id);
    let kind = FeatureKind::Taper(TaperSpec {
        picks: vec![FacePick {
            body,
            faces: vec![r],
        }],
        tangent_chain: true,
        pull: PlaneBase::Standard(StandardPlane::XY),
        flip: false,
        kind: TaperType::Plane {
            absolute: false,
            sides: TaperExtent::One,
        },
        angle: 5.0,
        angle2: 0.0,
    });
    let id = rig.st().add_feature(None, kind).unwrap();
    let step = rig.st().document.feature(id).unwrap();
    assert_eq!(step.status, FeatureStatus::Ok);
    let top = face(rig.st(), 0, DVec3::Z);
    select(&mut rig, 0, top);
    rig.press(Key::Q);
    assert_eq!(form(&mut rig).value(D), 20.0);
}

/// Eine geneigte Deckfläche wandert nicht mehr gerade mit der Höhe: Q legt einen Versatz an.
#[test]
fn a_leaned_end_face_gets_a_new_offset() {
    for chain in [false, true] {
        let (mut rig, id) = extruded(20.0);
        let top = face(rig.st(), 0, DVec3::Z);
        let r = planora_feature::FaceRef::from_face(
            &rig.st().bodies[0].solid,
            top,
            &Tolerance::default(),
        );
        let kind = FeatureKind::Taper(TaperSpec {
            picks: vec![FacePick {
                body: whole(id),
                faces: vec![r.unwrap()],
            }],
            tangent_chain: chain,
            pull: PlaneBase::Standard(StandardPlane::XZ),
            flip: false,
            kind: TaperType::Plane {
                absolute: false,
                sides: TaperExtent::One,
            },
            angle: 5.0,
            angle2: 0.0,
        });
        rig.st().add_feature(None, kind).unwrap();
        let solid = rig.st().bodies[0].solid.clone();
        let up = |f: &Face| f.surface.frame().z.z * if f.same_sense { 1.0 } else { -1.0 };
        let mut faces = solid.faces.iter();
        let (leaned, _) = faces.find(|(_, f)| up(f) > 0.99).unwrap();
        select(&mut rig, 0, leaned);
        rig.press(Key::Q);
        assert_eq!(form(&mut rig).value(D), 0.0);
        assert_eq!(height(&mut rig, id), 20.0);
    }
}

/// Ein späterer Schritt, der nicht gerechnet werden konnte, hat die Fläche nicht geändert: Q
/// ändert weiter die Extrusion.
#[test]
fn a_failed_later_step_does_not_count() {
    use planora_feature::points::{PointDef, PointFeature};
    let (mut rig, id) = extruded(20.0);
    let s = rig.st();
    let def = PointDef::AtPoint(PointRef::Origin);
    let point = s
        .add_feature(None, FeatureKind::Point(PointFeature { def }))
        .unwrap();
    let kind = FeatureKind::ScaleBodies(BodyScale {
        bodies: vec![whole(id)],
        point: PointRef::Construction(point),
        factors: ScaleFactors::Uniform(2.0),
    });
    let scale = s.add_feature(None, kind).unwrap();
    s.document.set_suppressed(point, true).unwrap();
    s.refresh();
    let status = s.document.feature(scale).unwrap().status.clone();
    assert!(
        !matches!(status, FeatureStatus::Ok | FeatureStatus::Suppressed),
        "{status:?}"
    );
    let top = face(s, 0, DVec3::Z);
    select(&mut rig, 0, top);
    rig.press(Key::Q);
    assert_eq!(form(&mut rig).value(D), 20.0);
}

/// Mit einer Bohrung im Körper und einem Schritt dahinter entscheidet dasselbe wie ohne: Die
/// Oberseite führt zur Extrusion, außer der Schritt skaliert.
#[test]
fn a_hole_before_the_step_changes_nothing() {
    use planora_app::hole_state::HoleSpec;
    use planora_feature::{Formulas, HoleExtent, HoleFeature, HolePlacement, HolePoint};
    use planora_feature::{HoleShape, HoleTap, Participants};
    for (what, new_offset) in [
        ("nur die Bohrung", false),
        ("frei verschoben", false),
        // T-B26: „Ausrichten“ hält die Fläche nicht fest.
        ("an der Oberseite ausgerichtet", false),
        ("skaliert", true),
    ] {
        let (mut rig, id) = extruded(20.0);
        let of = |s: &AppState, b: BodyRef, n: DVec3| {
            let solid = s.document.body(b).unwrap();
            planora_feature::FaceRef::from_face(solid, face(s, 0, n), &Tolerance::default())
                .unwrap()
        };
        let side = of(rig.st(), whole(id), -DVec3::Y);
        let spec = HoleSpec {
            feature: HoleFeature {
                placement: HolePlacement::AtPoint {
                    plane: PlaneBase::Face(side),
                    point: HolePoint::Free(DVec2::new(10.0, 10.0)),
                    edges: Vec::new(),
                },
                shape: HoleShape::Simple,
                tap: HoleTap::None,
                diameter: 4.0,
                tip_angle: None,
                extent: HoleExtent::Distance(10.0),
                flip: false,
                participants: Participants::Auto,
                kept: Vec::new(),
            },
            formulas: Formulas::new(),
        };
        let hole = rig.st().create_hole(spec).unwrap();
        let bodies = vec![whole(hole)];
        let kind = match what {
            "frei verschoben" => Some(FeatureKind::MoveBodies(BodyMove {
                bodies,
                motion: Motion::Translate {
                    space: Space::Design,
                    delta: DVec3::new(5.0, 0.0, 0.0),
                },
            })),
            "an der Oberseite ausgerichtet" => Some(FeatureKind::MoveBodies(BodyMove {
                bodies,
                motion: Motion::Align {
                    from: AlignRef::Face(of(rig.st(), whole(hole), DVec3::Z)),
                    to: AlignRef::Point(PointRef::Origin),
                    flip: false,
                    quarter_turns: 0,
                },
            })),
            "skaliert" => Some(FeatureKind::ScaleBodies(BodyScale {
                bodies,
                point: PointRef::Origin,
                factors: ScaleFactors::Uniform(2.0),
            })),
            _ => None,
        };
        if let Some(kind) = kind {
            let step = rig.st().add_feature(None, kind).unwrap();
            let status = &rig.st().document.feature(step).unwrap().status;
            assert_eq!(*status, FeatureStatus::Ok, "{what}");
        }
        let is_top = |f: &Face| f.tag.as_ref().is_some_and(|t| t.role == "Deckel");
        let faces = &rig.st().bodies[0].solid.faces;
        let top = faces.iter().find(|(_, f)| is_top(f)).unwrap().0;
        select(&mut rig, 0, top);
        rig.press(Key::Q);
        let shown = if new_offset { 0.0 } else { 20.0 };
        assert_eq!(form(&mut rig).value(D), shown, "{what}");
        assert!(form(&mut rig).set_text(D, if new_offset { "7" } else { "27" }));
        rig.settle();
        rig.press(Key::Enter);
        assert!(rig.tab().dialog.is_none(), "{what}");
        let want = if new_offset { 20.0 } else { 27.0 };
        assert_eq!(height(&mut rig, id), want, "{what}");
        let doc = &rig.st().document;
        for f in doc.features() {
            assert_eq!(f.status, FeatureStatus::Ok, "{what}: {}", f.name);
        }
    }
}

/// T-B26, in Fusion gemessen: Nach „Ausrichten“ an einer Ecke der Deckfläche ändert Q auf der
/// Deckfläche die Extrusion (kein neuer Schritt). Die Ecke bleibt am Ziel, die Unterseite wandert.
#[test]
fn an_aligned_corner_stays_at_its_target() {
    let (mut rig, id) = extruded(20.0);
    let s = rig.st();
    let solid = s.document.body(whole(id)).unwrap();
    let at = |v: Id<planora_kernel::Vertex>| solid.vertices[v].point;
    let corner = DVec3::new(40.0, 30.0, 20.0);
    let hit = |p: DVec3| p.distance(corner) < 1e-9;
    let (k, e) = solid
        .edges
        .iter()
        .find(|(_, e)| hit(at(e.start)) || hit(at(e.end)))
        .unwrap();
    let from = AlignRef::Point(PointRef::EdgeEnd {
        edge: planora_feature::EdgeRef::from_edge(solid, k, &Tolerance::default()).unwrap(),
        end: hit(at(e.end)),
    });
    let kind = FeatureKind::MoveBodies(BodyMove {
        bodies: vec![whole(id)],
        motion: Motion::Align {
            from,
            to: AlignRef::Point(PointRef::Origin),
            flip: false,
            quarter_turns: 0,
        },
    });
    rig.st().add_feature(None, kind).unwrap();
    let span = |rig: &mut Rig| {
        let (lo, hi) = rig.st().bodies[0].bounds;
        (lo.z, hi.z)
    };
    let near = |(a, b): (f64, f64), (c, d): (f64, f64)| {
        assert!((a - c).abs() < 1e-6 && (b - d).abs() < 1e-6, "{a}..{b}");
    };
    near(span(&mut rig), (-20.0, 0.0));
    let top = face(rig.st(), 0, DVec3::Z);
    select(&mut rig, 0, top);
    rig.press(Key::Q);
    assert_eq!(form(&mut rig).value(D), 20.0);
    form(&mut rig).set_text(D, "10");
    rig.settle();
    rig.press(Key::Enter);
    assert_eq!(height(&mut rig, id), 10.0);
    assert_eq!(rig.st().document.features().len(), 3, "kein neuer Schritt");
    near(span(&mut rig), (-10.0, 0.0));
}

/// Bewegungen, die ihren Bezug von der gezogenen Fläche nehmen: Sie bliebe beim Ändern der
/// Extrusion stehen, und die Gegenseite wanderte. Q legt dann einen neuen Versatz an. Alle
/// anderen Bezüge ändern weiter die Extrusion.
#[test]
fn a_move_held_by_the_pulled_face_gets_a_new_offset() {
    let origin = || SnapRef::Point(PointRef::Origin);
    // Senkrechte Kante, ihr Ende oben bzw. unten.
    fn corner(s: &AppState, id: FeatureId, up: bool) -> SnapRef {
        let solid = s.document.body(whole(id)).unwrap();
        let at = |v: Id<planora_kernel::Vertex>| solid.vertices[v].point;
        let upright = |e: &planora_kernel::Edge| {
            let d = at(e.end) - at(e.start);
            d.z.abs() > 1.0 && d.truncate().length() < 1e-9
        };
        let (k, e) = solid.edges.iter().find(|(_, e)| upright(e)).unwrap();
        let end = (at(e.end).z > at(e.start).z) == up;
        let edge = planora_feature::EdgeRef::from_edge(solid, k, &Tolerance::default()).unwrap();
        SnapRef::Point(PointRef::EdgeEnd { edge, end })
    }
    fn face_ref(s: &AppState, id: FeatureId, n: DVec3) -> planora_feature::FaceRef {
        let solid = s.document.body(whole(id)).unwrap();
        planora_feature::FaceRef::from_face(solid, face(s, 0, n), &Tolerance::default()).unwrap()
    }
    let align = |from| Motion::Align {
        from: AlignRef::Face(from),
        to: AlignRef::Point(PointRef::Origin),
        flip: false,
        quarter_turns: 0,
    };
    type Make<'a> = &'a dyn Fn(&AppState, FeatureId) -> Motion;
    let cases: [(&str, bool, Make); 7] = [
        // Ausrichten zählt nicht dazu, siehe `an_aligned_corner_stays_at_its_target`.
        ("Ausrichten an der Oberseite", false, &|s, id| {
            align(face_ref(s, id, DVec3::Z))
        }),
        ("Ausrichten an der Unterseite", false, &|s, id| {
            align(face_ref(s, id, -DVec3::Z))
        }),
        ("Punkt zu Punkt, Ecke oben", true, &|s, id| {
            let from = corner(s, id, true);
            Motion::PointToPoint { from, to: origin() }
        }),
        ("Punkt zu Punkt, Ecke unten", false, &|s, id| {
            let from = corner(s, id, false);
            Motion::PointToPoint { from, to: origin() }
        }),
        ("Punkt zu Position, Mitte der Oberseite", true, &|s, id| {
            Motion::PointToPosition {
                point: SnapRef::Face {
                    face: face_ref(s, id, DVec3::Z),
                    at: FaceAt::Center,
                },
                space: Space::Component,
                position: DVec3::ZERO,
            }
        }),
        ("Drehen um eine Kante oben", true, &|s, id| {
            let solid = s.document.body(whole(id)).unwrap();
            let top = |e: &planora_kernel::Edge| {
                let at = |v: Id<planora_kernel::Vertex>| solid.vertices[v].point.z;
                at(e.start) > 19.0 && at(e.end) > 19.0
            };
            let edge = solid.edges.iter().find(|(_, e)| top(e)).unwrap().0;
            let tol = Tolerance::default();
            let edge = planora_feature::EdgeRef::from_edge(solid, edge, &tol).unwrap();
            Motion::Rotate {
                axis: LineRef::Axis(AxisRef::Edge(edge)),
                angle_deg: 180.0,
            }
        }),
        ("Entlang der Oberseite", false, &|s, id| Motion::Along {
            dir: DirRef::Plane(PlaneBase::Face(face_ref(s, id, DVec3::Z))),
            distance: 5.0,
        }),
    ];
    for (what, held, motion) in cases {
        let (mut rig, id) = extruded(20.0);
        let kind = FeatureKind::MoveBodies(BodyMove {
            bodies: vec![whole(id)],
            motion: motion(rig.st(), id),
        });
        let step = rig.st().add_feature(None, kind).unwrap();
        let status = &rig.st().document.feature(step).unwrap().status;
        assert_eq!(*status, FeatureStatus::Ok, "{what}");
        let is_top = |f: &Face| f.tag.as_ref().is_some_and(|t| t.role == "Deckel");
        let faces = &rig.st().bodies[0].solid.faces;
        let top = faces.iter().find(|(_, f)| is_top(f)).unwrap().0;
        select(&mut rig, 0, top);
        rig.press(Key::Q);
        let shown = if held { 0.0 } else { 20.0 };
        assert_eq!(form(&mut rig).value(D), shown, "{what}");
        assert!(form(&mut rig).set_text(D, if held { "7" } else { "27" }));
        rig.settle();
        rig.press(Key::Enter);
        assert!(rig.tab().dialog.is_none(), "{what}");
        assert_eq!(height(&mut rig, id), if held { 20.0 } else { 27.0 });
        let steps = rig.st().document.features().len();
        assert_eq!(steps, if held { 4 } else { 3 }, "{what}");
    }
}

/// „Vorhandenes Element ändern“ nennt den späteren Schritt als Grund, wenn es das Element gibt.
#[test]
fn existing_element_behind_a_scale_is_named() {
    let (mut rig, id) = extruded(20.0);
    let kind = FeatureKind::ScaleBodies(BodyScale {
        bodies: vec![whole(id)],
        point: PointRef::Origin,
        factors: ScaleFactors::Axes(DVec3::new(1.0, 2.0, 1.0)),
    });
    rig.st().add_feature(None, kind).unwrap();
    let top = face(rig.st(), 0, DVec3::Z);
    select(&mut rig, 0, top);
    rig.press(Key::Q);
    form(&mut rig).set_offset_type(OffsetType::Existing);
    rig.settle();
    assert!(form(&mut rig).set_text(D, "3"));
    let seen = rig.settle();
    let name = rig.st().document.feature(id).unwrap().name.clone();
    let want = planora_i18n::tr!("press-pull-scaled-later", step = name);
    assert!(has(&seen, &want), "{}", all(&seen));
    rig.press(Key::Enter);
    assert!(rig.tab().dialog.is_some());
    assert_eq!(rig.st().document.features().len(), 3);
}

/// Andere Flächen der Extrusion haben keinen Wert, der sie bewegt.
#[test]
fn side_and_start_faces_get_a_new_offset() {
    for n in [DVec3::X, -DVec3::Z] {
        let (mut rig, _) = extruded(20.0);
        let side = face(rig.st(), 0, n);
        select(&mut rig, 0, side);
        rig.press(Key::Q);
        assert_eq!(form(&mut rig).value(D), 0.0, "{n:?}");
        // „Vorhandenes Element ändern“ sagt, dass es keines gibt.
        form(&mut rig).set_offset_type(OffsetType::Existing);
        form(&mut rig).set_text(D, "3");
        rig.press(Key::Enter);
        assert!(rig.tab().dialog.is_some());
        assert_eq!(rig.st().document.features().len(), 2);
    }
}

/// Nach unten extrudiert ist die Unterseite das Ende.
#[test]
fn negative_extrusion_ends_below() {
    let (mut rig, id) = extruded(-20.0);
    let bottom = face(rig.st(), 0, -DVec3::Z);
    select(&mut rig, 0, bottom);
    rig.press(Key::Q);
    assert_eq!(form(&mut rig).value(D), -20.0);
    drag_grip(&mut rig, &[-10.0]);
    rig.press(Key::Enter);
    assert_eq!(height(&mut rig, id), -10.0);
}

#[test]
fn new_offset_adds_a_step() {
    let (mut rig, id) = extruded(20.0);
    let top = face(rig.st(), 0, DVec3::Z);
    select(&mut rig, 0, top);
    rig.press(Key::Q);
    rig.choose("Fläche versetzen", "Automatisch", "Neuer Versatz");
    assert_eq!(form(&mut rig).value(D), 0.0, "Fusion: beginnt bei 0");
    form(&mut rig).set_text(D, "5");
    rig.press(Key::Enter);
    assert_eq!(height(&mut rig, id), 20.0);
    assert_eq!(rig.st().document.features().len(), 3);
    assert!((bounds(rig.st(), 0).1.z - 25.0).abs() < 1e-9);
    // Die versetzte Fläche steht nicht mehr am Ende der Extrusion: wieder ein neuer Versatz.
    let top = face(rig.st(), 0, DVec3::Z);
    select(&mut rig, 0, top);
    rig.press(Key::Q);
    assert_eq!(form(&mut rig).value(D), 0.0);
}

/// Fusion: Q auf eine Rundung zeigt ihren Radius; OK ändert ihn ohne neuen Schritt.
#[test]
fn fillet_face_edits_fillet() {
    let (mut rig, id, round) = rounded();
    let count = rig.st().document.features().len();
    select(&mut rig, 0, round);
    rig.press(Key::Q);
    let seen = rig.settle();
    assert!(
        has(&seen, "Radius") && !has(&seen, "Abstand"),
        "{}",
        all(&seen)
    );
    assert_eq!(form(&mut rig).value(FieldKey::Radius), 5.0);
    form(&mut rig).set_text(FieldKey::Radius, "3");
    wait_ready(&mut rig);
    rig.press(Key::Enter);
    assert_eq!(radius(&mut rig, id), 3.0);
    assert_eq!(rig.st().document.features().len(), count);
}

/// Geht der Wert nicht, bleibt das Modell, wie es war, und die Meldung steht im Fenster.
#[test]
fn impossible_radius_changes_nothing() {
    let (mut rig, id, round) = rounded();
    select(&mut rig, 0, round);
    rig.press(Key::Q);
    form(&mut rig).set_text(FieldKey::Radius, "500");
    wait_ready(&mut rig);
    rig.press(Key::Enter);
    assert!(rig.tab().dialog.is_some());
    assert_eq!(radius(&mut rig, id), 5.0);
    assert_eq!(
        rig.st().document.feature(id).unwrap().status,
        FeatureStatus::Ok
    );
}

/// Die Formel der Extrusion steht im Feld und bleibt ohne Änderung erhalten.
#[test]
fn formula_of_the_extrusion_is_kept() {
    let (mut rig, id) = extruded(20.0);
    let s = rig.st();
    let kind = s.document.feature(id).unwrap().kind.clone();
    let formulas = [(FieldKey::Hoehe, "4 * 5".to_string())]
        .into_iter()
        .collect();
    s.document
        .update_with_formulas(id, |k| *k = kind, formulas)
        .unwrap();
    s.refresh();
    let top = face(rig.st(), 0, DVec3::Z);
    select(&mut rig, 0, top);
    rig.press(Key::Q);
    form(&mut rig).set_text(D, "4 * 6");
    rig.press(Key::Enter);
    assert_eq!(height(&mut rig, id), 24.0);
    let f = rig.st().document.feature(id).unwrap();
    let text = f.formulas().get(&FieldKey::Hoehe).map(String::as_str);
    assert_eq!(text, Some("4 * 6"));
}

/// Flächen, die nicht alle aus demselben Wert stammen, versetzt „Automatisch“ neu.
#[test]
fn several_faces_get_a_new_offset() {
    let (mut rig, _) = extruded(20.0);
    let top = face(rig.st(), 0, DVec3::Z);
    select(&mut rig, 0, top);
    rig.press(Key::Q);
    assert_eq!(form(&mut rig).value(D), 20.0);
    let side = face(rig.st(), 0, DVec3::X);
    rig.pick(0, side);
    assert_eq!(form(&mut rig).value(D), 0.0);
}

// ---- Kanten, Skizzen, nichts ----------------------------------------------------------------

fn first_edge(rig: &mut Rig) -> Pick {
    let edge = rig.st().bodies[0].solid.edges.iter().next().unwrap().0;
    Pick::Edge(EdgeRef { body: 0, edge })
}

#[test]
fn edge_opens_fillet() {
    let (mut rig, _) = box_rig();
    let edge = first_edge(&mut rig);
    rig.st().set_selection(Some(edge));
    rig.press(Key::Q);
    assert!(rig.tab().blend_dialog.is_some() && rig.tab().dialog.is_none());
}

#[test]
fn profile_opens_extrude() {
    let (mut rig, id) = extruded(20.0);
    let sketch = match rig.st().document.feature(id).unwrap().kind {
        FeatureKind::Extrude { sketch, .. } => sketch,
        _ => unreachable!(),
    };
    rig.st().selected_feature = Some(sketch);
    rig.press(Key::Q);
    let d = rig.tab().dialog.as_ref();
    assert!(
        matches!(
            d,
            Some(CreateDialog::Extrude(_) | CreateDialog::ExtrudeSketch { .. })
        ),
        "{d:?}"
    );
}

fn asks(rig: &mut Rig) -> bool {
    matches!(rig.tab().dialog, Some(CreateDialog::PressPull))
}

/// Ohne Auswahl fragt das Fenster „Drücken/Ziehen“; die erste Wahl entscheidet.
#[test]
fn empty_asks_and_first_pick_decides() {
    let (mut rig, _) = box_rig();
    rig.press(Key::Q);
    assert!(asks(&mut rig));
    let seen = rig.settle();
    assert!(has(&seen, "Drücken/Ziehen"), "{}", all(&seen));
    let top = face(rig.st(), 0, DVec3::Z);
    rig.pick(0, top);
    assert_eq!(form(&mut rig).pick_count(), 1);

    let (mut rig, _) = box_rig();
    rig.press(Key::Q);
    let edge = first_edge(&mut rig);
    let pick = rig.st().plane_pick.as_mut().expect("Wahlmodus");
    pick.clicked = Some(planora_app::plane_dialog::PlaneClick::View(edge));
    rig.settle();
    assert!(rig.tab().blend_dialog.is_some() && rig.tab().dialog.is_none());
}

#[test]
fn mixed_asks_and_keeps_selection() {
    let (mut rig, _) = box_rig();
    let top = face(rig.st(), 0, DVec3::Z);
    let edge = first_edge(&mut rig);
    let both = vec![Pick::Face(FaceRef { body: 0, face: top }), edge];
    both.iter().for_each(|p| rig.st().selection.add(*p));
    let before = rig.st().document.snapshot();
    let steps = rig.tab().history().undo_len();
    rig.press(Key::Q);
    assert!(asks(&mut rig));
    rig.press(Key::Escape);
    assert_clean(&mut rig, &before, steps);
    assert_eq!(rig.st().selection.items(), both);
}

#[test]
fn cancel_leaves_nothing() {
    let (mut rig, id) = extruded(20.0);
    let before = rig.st().document.snapshot();
    let steps = rig.tab().history().undo_len();
    let top = face(rig.st(), 0, DVec3::Z);
    select(&mut rig, 0, top);
    rig.press(Key::Q);
    form(&mut rig).set_text(D, "30");
    wait_ready(&mut rig);
    rig.press(Key::Escape);
    assert_clean(&mut rig, &before, steps);
    assert_eq!(height(&mut rig, id), 20.0);
}

/// Ausgeschnittene Tasche: Ihr Boden zeigt gegen die Extrusion, der Pfeil trotzdem mit ihr.
#[test]
fn pocket_floor_changes_its_depth() {
    let (mut rig, _) = extruded(20.0);
    let s = rig.st();
    let sk = s
        .add_sketch(SketchPlane::Standard(StandardPlane::XY))
        .unwrap();
    s.open_sketch(sk).unwrap();
    let (_, sketch) = s.session_sketch_mut().unwrap();
    sketch
        .add_rectangle(DVec2::splat(10.0), DVec2::splat(20.0))
        .unwrap();
    s.close_sketch();
    let options = ExtrudeOptions {
        op: planora_feature::BodyOp::Cut,
        participants: planora_feature::Participants::Auto,
        ..ExtrudeOptions::default()
    };
    let kind = FeatureKind::Extrude {
        sketch: sk,
        profiles: ProfileSel::Index(0),
        height: 5.0,
        taper: 0.0,
        options: Some(Box::new(options)),
    };
    let cut = s.document.add_feature("Tasche", kind).unwrap();
    s.refresh();
    s.selected_feature = None;
    let solid = &s.bodies[0].solid;
    let floor = solid
        .faces
        .iter()
        .find(|(_, f)| {
            let tag = f.tag.as_ref();
            tag.is_some_and(|t| t.origin == cut.0 && t.role == "Deckel")
        })
        .unwrap()
        .0;
    select(&mut rig, 0, floor);
    rig.press(Key::Q);
    assert_eq!(form(&mut rig).value(D), 5.0);
    let g = rig.st().extrude_grip.expect("Pfeil").spec;
    assert!(g.origin.z.abs() < 1e-9 && (g.dir - DVec3::Z).length() < 1e-9);
    form(&mut rig).set_text(D, "8");
    rig.press(Key::Enter);
    assert_eq!(height(&mut rig, cut), 8.0);
}

/// B20, in Fusion gemessen: Ein Zapfen, 5 hoch, auf −8 gezogen, behält seinen Schritt mit dem Maß
/// −8 und verschwindet ohne Meldung im Körper; „Neuer Versatz“ macht daraus eine Tasche.
#[test]
fn a_boss_pulled_below_its_base_vanishes() {
    let (mut rig, _) = extruded(20.0);
    let s = rig.st();
    let solid = &s.bodies[0].solid;
    fn volume(s: &planora_app::state::AppState) -> f64 {
        planora_mesh::mass_properties(&s.bodies[0].mesh).volume
    }
    let plain = volume(s);
    let base = planora_feature::FaceRef::from_face(
        solid,
        face(s, 0, DVec3::Z),
        &planora_math::Tolerance::default(),
    );
    let sk = s.add_sketch(SketchPlane::OnFace(base.unwrap())).unwrap();
    s.open_sketch(sk).unwrap();
    let (_, sketch) = s.session_sketch_mut().unwrap();
    let (a, b) = (DVec2::splat(10.0), DVec2::splat(20.0));
    sketch.add_rectangle(a, b).unwrap();
    s.close_sketch();
    let options = ExtrudeOptions {
        op: planora_feature::BodyOp::Join,
        participants: planora_feature::Participants::Auto,
        ..ExtrudeOptions::default()
    };
    let kind = FeatureKind::Extrude {
        sketch: sk,
        profiles: ProfileSel::Index(0),
        height: 5.0,
        taper: 0.0,
        options: Some(Box::new(options)),
    };
    let boss = s.document.add_feature("Zapfen", kind).unwrap();
    s.refresh();
    s.selected_feature = None;
    assert!((volume(s) - plain - 500.0).abs() < 1e-6);
    let solid = &s.bodies[0].solid;
    let top = solid.faces.iter().find(|(_, f)| {
        let tag = f.tag.as_ref();
        tag.is_some_and(|t| t.origin == boss.0 && t.role == "Deckel")
    });
    let top = top.unwrap().0;
    select(&mut rig, 0, top);
    rig.press(Key::Q);
    assert_eq!(form(&mut rig).value(D), 5.0);
    form(&mut rig).set_text(D, "-8");
    rig.press(Key::Enter);
    assert!(rig.tab().dialog.is_none());
    assert_eq!(height(&mut rig, boss), -8.0);
    assert_eq!(rig.st().bodies.len(), 1);
    assert!((volume(rig.st()) - plain).abs() < 1e-6, "Zapfen weg");
}

/// Liegt der Schritt weiter zurück, zeigt die Vorschau den heutigen Körper samt dem, was danach
/// kam, und die Zeitleiste bleibt am Ende.
#[test]
fn later_steps_stay_in_the_preview() {
    let (mut rig, id) = extruded(20.0);
    let side = face(rig.st(), 0, DVec3::X);
    select(&mut rig, 0, side);
    run_action(&mut rig, Action::OffsetFace);
    form(&mut rig).set_text(D, "10");
    rig.press(Key::Enter);
    let top = face(rig.st(), 0, DVec3::Z);
    select(&mut rig, 0, top);
    rig.press(Key::Q);
    assert_eq!(form(&mut rig).value(D), 20.0);
    form(&mut rig).set_text(D, "25");
    wait_ready(&mut rig);
    rig.settle();
    let pv = rig.st().extrude_preview.as_ref().unwrap();
    assert_eq!(pv.error(), None);
    let used = pv
        .marks()
        .iter()
        .flat_map(|m| m.indices.iter().map(|i| m.positions[*i as usize].x));
    let wide = used.fold(0.0, f64::max);
    assert!((wide - 50.0).abs() < 1e-3, "{wide}");
    rig.press(Key::Enter);
    assert_eq!(height(&mut rig, id), 25.0);
    let doc = &rig.st().document;
    assert_eq!((doc.features().len(), doc.marker()), (3, 3));
    let (_, max) = bounds(rig.st(), 0);
    assert!((max - DVec3::new(50.0, 30.0, 25.0)).length() < 1e-9);
}

/// Rauminhalt und Grenzen aller Netze zusammen.
fn extent<'a>(meshes: impl Iterator<Item = &'a planora_mesh::Mesh>) -> (f64, DVec3, DVec3) {
    let mut out = (0.0, DVec3::INFINITY, DVec3::NEG_INFINITY);
    for m in meshes {
        for t in m.indices.chunks(3) {
            let [a, b, c] = [t[0], t[1], t[2]].map(|i| m.positions[i as usize]);
            out.0 += a.dot(b.cross(c)) / 6.0;
            out.1 = out.1.min(a).min(b).min(c);
            out.2 = out.2.max(a).max(b).max(c);
        }
    }
    out
}

/// T-B28: Ändert sich mit der Tasche die Zahl der Körper, zeigt die Vorschau auch den Schritt dahinter
/// so, wie das Übernehmen ihn rechnet.
#[test]
fn preview_equals_the_result_when_the_number_of_bodies_changes() {
    for (from, to, moved, count) in [(5.0, 25.0, 0, 2), (25.0, 5.0, 1, 1), (25.0, 5.0, 0, 1)] {
        let (mut rig, _) = extruded(20.0);
        let s = rig.st();
        let slot = SketchPlane::Standard(StandardPlane::XY);
        let sk = s.add_sketch(slot).unwrap();
        s.open_sketch(sk).unwrap();
        let (_, sketch) = s.session_sketch_mut().unwrap();
        let (a, b) = (DVec2::new(15.0, -1.0), DVec2::new(28.0, 31.0));
        sketch.add_rectangle(a, b).unwrap();
        s.close_sketch();
        let kind = FeatureKind::Extrude {
            sketch: sk,
            profiles: ProfileSel::Index(0),
            height: from,
            taper: 0.0,
            options: Some(Box::new(ExtrudeOptions {
                op: planora_feature::BodyOp::Cut,
                participants: planora_feature::Participants::Auto,
                ..ExtrudeOptions::default()
            })),
        };
        let cut = s.document.add_feature("Nut", kind.clone()).unwrap();
        let kind_move = FeatureKind::MoveBodies(BodyMove {
            bodies: vec![BodyRef {
                feature: cut,
                index: moved,
            }],
            motion: Motion::Translate {
                space: Space::Design,
                delta: DVec3::new(0.0, 50.0, 0.0),
            },
        });
        s.document.add_feature("Verschieben", kind_move).unwrap();
        s.refresh();
        let mut kind = kind;
        if let FeatureKind::Extrude { height, .. } = &mut kind {
            *height = to;
        }
        let step = FaceStep {
            kind,
            formulas: Default::default(),
            existing: Some((cut, Vec::new())),
            repicked: Vec::new(),
        };
        let mut pv = ExtrudePreview::new();
        pv.request(s, step.clone(), None);
        pv.settle(s);
        assert_eq!(pv.error(), None);
        let kept = s.bodies.iter().filter(|b| !pv.hides(b.source)).count();
        assert_eq!(kept, 0, "{from} → {to}: alle Körper ändern sich");
        let shown = extent(pv.result().iter().chain(pv.marks()));
        s.add_face_step(step).unwrap();
        assert_eq!(s.bodies.len(), count);
        let meshes: Vec<_> = s
            .bodies
            .iter()
            .map(|b| planora_mesh::tessellate(&b.solid, &Default::default()).unwrap())
            .collect();
        let real = extent(meshes.iter());
        assert!(
            (shown.0 - real.0).abs() < 1e-3,
            "{from} → {to}: {shown:?} {real:?}"
        );
        assert!((shown.1 - real.1).length() < 1e-6, "{shown:?} {real:?}");
        assert!((shown.2 - real.2).length() < 1e-6, "{shown:?} {real:?}");
    }
}

/// „Letzten Befehl wiederholen“ merkt sich Drücken/Ziehen, auch ohne neuen Schritt.
#[test]
fn repeat_last() {
    let (mut rig, _) = extruded(20.0);
    let top = face(rig.st(), 0, DVec3::Z);
    select(&mut rig, 0, top);
    rig.press(Key::Q);
    form(&mut rig).set_text(D, "25");
    rig.press(Key::Enter);
    assert!(rig.tab().dialog.is_none());
    let top = face(rig.st(), 0, DVec3::Z);
    select(&mut rig, 0, top);
    commands::run_action(rig.app.ws_mut(), Action::RepeatLast);
    rig.settle();
    assert_eq!(form(&mut rig).value(D), 25.0);
}

#[test]
fn q_is_default_and_active() {
    let (rig, _) = box_rig();
    assert_eq!(availability(rig.app.ws(), Action::PressPull), Ok(()));
    let keys = planora_app::keymap::shortcut_hint(&rig.app.ws().keymap, Action::PressPull);
    assert_eq!(keys, "Q");
    // Ohne Körper und Skizze gibt es nichts zu ziehen.
    assert!(availability(&ws(), Action::PressPull).is_err());
}

#[test]
fn grey_in_old_version() {
    let (mut rig, _) = box_rig();
    rig.tab().read_only = true;
    let why = availability(rig.app.ws(), Action::PressPull).unwrap_err();
    assert_eq!(why, "In einer alten Version lässt sich nichts ändern.");
}

/// Die Menüfassung fragt nicht nach dem Versatztyp und ändert nie ein vorhandenes Element.
#[test]
fn menu_command_always_offsets() {
    let (mut rig, _) = extruded(20.0);
    let top = face(rig.st(), 0, DVec3::Z);
    select(&mut rig, 0, top);
    run_action(&mut rig, Action::OffsetFace);
    assert_eq!(form(&mut rig).offset_type(), None);
    assert_eq!(form(&mut rig).value(D), 0.0);
}

/// Rechteck 40×30 auf XY, extrudiert mit `height`, `taper` und `direction`; mit `width` hat die
/// Skizze ein Maß an ihrer unteren Linie.
fn shaped(
    height: f64,
    taper: f64,
    direction: ExtrudeDirection2,
    width: bool,
) -> (Rig, FeatureId, FeatureId) {
    let mut w = ws();
    let s = &mut w.active_tab_mut().state;
    let xy = SketchPlane::Standard(StandardPlane::XY);
    let sk = s.add_sketch(xy).unwrap();
    s.open_sketch(sk).unwrap();
    let (_, sketch) = s.session_sketch_mut().unwrap();
    let r = sketch
        .add_rectangle(DVec2::ZERO, DVec2::new(40.0, 30.0))
        .unwrap();
    if width {
        let [a, b, ..] = r.points;
        sketch
            .add_constraint(ConstraintKind::Distance(a, b, 40.0))
            .unwrap();
    }
    s.close_sketch();
    let options = ExtrudeOptions {
        direction,
        ..Default::default()
    };
    let kind = FeatureKind::Extrude {
        sketch: sk,
        profiles: ProfileSel::Index(0),
        height,
        taper,
        options: Some(Box::new(options)),
    };
    let id = s.document.add_feature("Extrusion 1", kind).unwrap();
    s.refresh();
    s.set_selection(None);
    s.selected_body = None;
    s.selected_feature = None;
    w.observe_history(false);
    (Rig::new(w), sk, id)
}

/// Fläche des ersten Körpers, deren Außennormale am weitesten in Richtung `d` zeigt.
fn toward(rig: &mut Rig, d: DVec3) -> Id<Face> {
    let solid = &rig.st().bodies[0].solid;
    let plane = |f| planora_sketch::plane_of_face(solid, f).map_or(f64::MIN, |p| p.z.dot(d));
    let ids = solid.faces.iter().map(|(id, _)| id);
    ids.max_by(|a, b| plane(*a).total_cmp(&plane(*b))).unwrap()
}

/// Q auf der Fläche in Richtung `d`.
fn press_q_on(rig: &mut Rig, d: DVec3) {
    let f = toward(rig, d);
    select(rig, 0, f);
    rig.press(Key::Q);
}

fn steps(rig: &mut Rig) -> usize {
    rig.st().document.features().len()
}

/// Messung B15: Q auf eine Fase zeigt ihr Maß und ändert es.
#[test]
fn chamfer_face_edits_the_chamfer() {
    let (mut rig, _) = box_rig();
    let s = rig.st();
    let edge = s.bodies[0].solid.edges.iter().next().unwrap().0;
    s.add_blend(0, &[edge], BlendArt::FaseGleich { abstand: 2.0 }, false)
        .unwrap();
    let id = s.document.features().last().unwrap().id;
    s.set_selection(None);
    let own = |f: &Face| f.tag.as_ref().is_some_and(|t| t.origin == id.0);
    let solid = s.bodies[0].solid.clone();
    let face = solid.faces.iter().find(|(_, f)| own(f)).unwrap().0;
    rig.settle();
    let count = steps(&mut rig);
    select(&mut rig, 0, face);
    rig.press(Key::Q);
    assert_eq!(form(&mut rig).value(D), 2.0);
    form(&mut rig).set_text(D, "3");
    wait_ready(&mut rig);
    rig.press(Key::Enter);
    assert_eq!(steps(&mut rig), count, "kein neuer Schritt");
    let kind = &rig.st().document.feature(id).unwrap().kind;
    let FeatureKind::Verrunden { art, .. } = kind else {
        panic!("{kind:?}")
    };
    assert_eq!(*art, BlendArt::FaseGleich { abstand: 3.0 });
}

/// Messung B16: „Symmetrisch“ zeigt das Gesamtmaß, beide Enden wandern um die Hälfte.
#[test]
fn a_symmetric_end_changes_the_whole_length() {
    for d in [DVec3::Z, -DVec3::Z] {
        let both = ExtrudeDirection2::Symmetric { full_length: true };
        let (mut rig, _, id) = shaped(20.0, 0.0, both, false);
        press_q_on(&mut rig, d);
        assert_eq!(form(&mut rig).value(D), 20.0);
        form(&mut rig).set_text(D, "25");
        rig.press(Key::Enter);
        assert_eq!(height(&mut rig, id), 25.0);
        assert_eq!(steps(&mut rig), 2);
        let (lo, hi) = bounds(rig.st(), 0);
        assert!((lo.z + 12.5).abs() < 1e-9 && (hi.z - 12.5).abs() < 1e-9);
    }
}

/// Messung B16: Bei „Zwei Seiten“ ändert das obere Ende nur die Seite 1.
#[test]
fn the_end_of_side_one_changes_only_that_side() {
    let two = ExtrudeDirection2::TwoSides(Side2 {
        extent: Extent::Distance,
        distance: 10.0,
        taper: 0.0,
    });
    let (mut rig, _, id) = shaped(10.0, 0.0, two, false);
    press_q_on(&mut rig, DVec3::Z);
    assert_eq!(form(&mut rig).value(D), 10.0);
    form(&mut rig).set_text(D, "15");
    rig.press(Key::Enter);
    assert_eq!(height(&mut rig, id), 15.0);
    assert_eq!(steps(&mut rig), 2);
    let (lo, hi) = bounds(rig.st(), 0);
    assert!((lo.z + 10.0).abs() < 1e-9 && (hi.z - 15.0).abs() < 1e-9);
}

/// Messung B17: Hat die Fläche schon einen Versatz, zeigt „Automatisch“ ihn und ändert ihn. Der
/// Versatztyp gilt beim nächsten Öffnen weiter.
#[test]
fn an_offset_face_changes_its_offset() {
    let (mut rig, id) = extruded(20.0);
    press_q_on(&mut rig, DVec3::Z);
    form(&mut rig).set_offset_type(OffsetType::New);
    rig.settle();
    form(&mut rig).set_text(D, "5");
    rig.press(Key::Enter);
    assert_eq!(steps(&mut rig), 3);
    press_q_on(&mut rig, DVec3::Z);
    assert_eq!(form(&mut rig).offset_type(), Some(OffsetType::New));
    form(&mut rig).set_offset_type(OffsetType::Automatic);
    rig.settle();
    assert_eq!(form(&mut rig).value(D), 5.0);
    let g = rig.st().extrude_grip.expect("Pfeil").spec;
    assert!((g.origin.z + g.side1 * g.dir.z - 25.0).abs() < 1e-9);
    form(&mut rig).set_text(D, "8");
    rig.press(Key::Enter);
    assert_eq!(steps(&mut rig), 3, "kein neuer Schritt");
    assert_eq!(height(&mut rig, id), 20.0);
    assert!((bounds(rig.st(), 0).1.z - 28.0).abs() < 1e-9);
    // Abbrechen merkt sich nichts.
    press_q_on(&mut rig, DVec3::Z);
    form(&mut rig).set_offset_type(OffsetType::New);
    rig.press(Key::Escape);
    press_q_on(&mut rig, DVec3::Z);
    assert_eq!(form(&mut rig).offset_type(), Some(OffsetType::Automatic));
}

/// Messung B22 (T-B27): Nach „Verschieben“ der Deckfläche beginnt Q bei 0 und legt einen neuen
/// Versatz an; die Extrusion bleibt.
#[test]
fn a_moved_end_face_gets_a_new_offset() {
    let (mut rig, id) = extruded(20.0);
    let s = rig.st();
    let solid = s.document.body(whole(id)).unwrap();
    let up = |f: &Id<Face>| {
        planora_sketch::plane_of_face(solid, *f).is_some_and(|p| (p.z - DVec3::Z).length() < 1e-9)
    };
    let top = solid.faces.iter().map(|(f, _)| f).find(up).unwrap();
    let face = planora_feature::FaceRef::from_face(solid, top, &Tolerance::default()).unwrap();
    let kind = FeatureKind::MoveFaces(planora_feature::MoveFacesSpec {
        picks: vec![FacePick {
            body: whole(id),
            faces: vec![face],
        }],
        motion: Motion::Free {
            rotation: DQuat::IDENTITY,
            translation: DVec3::Z * 5.0,
        },
    });
    s.document.add_feature("Verschieben", kind).unwrap();
    s.refresh();
    press_q_on(&mut rig, DVec3::Z);
    assert_eq!(form(&mut rig).value(D), 0.0);
    form(&mut rig).set_text(D, "7");
    rig.press(Key::Enter);
    assert_eq!(steps(&mut rig), 4);
    assert_eq!(height(&mut rig, id), 20.0);
    assert!((bounds(rig.st(), 0).1.z - 32.0).abs() < 1e-9);
}

/// Messung B19: An einer schrägen Wand ohne Skizzenmaß wandert die Skizzenlinie um
/// Wert × Kosinus des Winkels, ohne neuen Schritt; mit Maß entsteht ein Versatz.
#[test]
fn a_slanted_wall_moves_its_sketch_line() {
    for angle in [8.0f64, 11.0, 20.0, 45.0] {
        let (mut rig, sk, _) = shaped(5.0, -angle, ExtrudeDirection2::OneSide, false);
        press_q_on(&mut rig, DVec3::X);
        assert_eq!(form(&mut rig).value(D), 0.0);
        assert!(rig.st().extrude_grip.is_some());
        form(&mut rig).set_text(D, "1");
        rig.press(Key::Enter);
        assert!(rig.tab().dialog.is_none());
        assert_eq!(steps(&mut rig), 2, "{angle}: kein neuer Schritt");
        let sketch = rig.st().document.sketch_of(sk).unwrap();
        let xs = sketch.points().map(|(p, _)| sketch.point_xy(p).unwrap().x);
        let right = xs.fold(f64::MIN, f64::max);
        let want = 40.0 + angle.to_radians().cos();
        assert!((right - want).abs() < 1e-6, "{angle}: {right}");
        run_action(&mut rig, Action::Undo);
        let sketch = rig.st().document.sketch_of(sk).unwrap();
        let xs = sketch.points().map(|(p, _)| sketch.point_xy(p).unwrap().x);
        assert_eq!(xs.fold(f64::MIN, f64::max), 40.0);
    }
    let (mut rig, _, _) = shaped(5.0, -20.0, ExtrudeDirection2::OneSide, true);
    press_q_on(&mut rig, DVec3::X);
    form(&mut rig).set_text(D, "1");
    rig.press(Key::Enter);
    assert_eq!(steps(&mut rig), 3);
}

/// Messung B14: Auch der Radius einer Rundung hat einen Pfeil; er sitzt auf der Rundung.
#[test]
fn a_fillet_has_an_arrow_on_its_face() {
    let (mut rig, _, round) = rounded();
    select(&mut rig, 0, round);
    rig.press(Key::Q);
    let g = rig.st().extrude_grip.expect("Pfeil").spec;
    assert_eq!(g.side1, 5.0);
    let at = g.origin + g.dir * g.side1;
    let Surface::Cylinder { frame, radius } = rig.st().bodies[0].solid.faces[round].surface else {
        panic!()
    };
    let d = at - frame.origin;
    let d = d - frame.z * d.dot(frame.z);
    assert!((d.length() - radius).abs() < 1e-6);
    // Mit wachsendem Radius wandert die Fläche zur Achse.
    assert!(g.dir.dot(d) < 0.0);
}

/// Handtest dev.10: Der Pfeil einer Rundung springt nicht auf Ecken von Körpern (7,06066 …),
/// sondern geht in denselben runden Schritten wie die anderen Pfeile. Bei einer Fläche ohne
/// Rundung bleibt der Objektfang.
#[test]
fn the_arrow_of_a_fillet_moves_in_round_steps() {
    use planora_app::extrude_grip::Pointer;
    use planora_app::extrude_grip::{GripMove, grip_input, grip_point, world_for};
    let (mut rig, _, round) = rounded();
    select(&mut rig, 0, round);
    rig.press(Key::Q);
    let s = rig.st();
    let g = s.extrude_grip.expect("Pfeil").spec;
    let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1200.0, 900.0));
    let mut heights: Vec<f64> = s.bodies[0]
        .solid
        .vertices
        .iter()
        .map(|(_, v)| (v.point - g.origin).dot(g.dir))
        .filter(|h| *h > 0.5 && *h < 40.0)
        .collect();
    heights.sort_by(f64::total_cmp);
    assert!(!heights.is_empty(), "Ecken in Reichweite des Pfeils");
    for h in heights {
        let from = grip_point(s, rect, 0).expect("Griff im Bild");
        let to = world_for(s, rect, 0, from, h).expect("Ziel im Bild");
        let held = |p| Pointer {
            down: true,
            pos: Some(p),
            ..Pointer::default()
        };
        let press = Pointer {
            pressed: true,
            ..held(from)
        };
        grip_input(s, rect, Some(from), press);
        let moved = grip_input(s, rect, Some(to), held(to));
        grip_input(s, rect, Some(to), Pointer::default());
        let Some(GripMove::Side1(v)) = moved else {
            panic!("{moved:?} bei {h}");
        };
        let tenths = v * 10.0;
        assert!((tenths - tenths.round()).abs() < 1e-6, "{v} bei Ecke {h}");
    }
    rig.press(Key::Escape);
    let top = face(rig.st(), 0, DVec3::Z);
    select(&mut rig, 0, top);
    rig.press(Key::Q);
    assert!(rig.st().extrude_grip.expect("Pfeil").spec.catch);
}

/// Der Pfeil einer Rundung sitzt in der Mitte der Fläche, nicht an ihrem Fuß (Handtest dev.10).
#[test]
fn the_arrow_of_a_fillet_sits_in_the_middle_of_its_face() {
    let (mut rig, _, round) = rounded();
    select(&mut rig, 0, round);
    rig.press(Key::Q);
    let g = rig.st().extrude_grip.expect("Pfeil").spec;
    let at = g.origin + g.dir * g.side1;
    assert!((at.z - 10.0).abs() < 1e-6, "Quader 20 hoch: {at}");
    assert!((g.dir.x.abs() - g.dir.y.abs()).abs() < 1e-3, "{}", g.dir);
}

/// Kante des ersten Körpers, die bei `(x, y)` senkrecht steht.
fn upright(s: &AppState, x: f64, y: f64) -> Id<planora_kernel::Edge> {
    let solid = &s.bodies[0].solid;
    let on = |v| {
        let p = solid.vertices[v].point;
        (p.x - x).abs() < 1e-9 && (p.y - y).abs() < 1e-9
    };
    let mut all = solid.edges.iter();
    all.find(|(_, e)| on(e.start) && on(e.end))
        .expect("Kante")
        .0
}

/// Q auf der Fase (Abstand 2) der senkrechten Kante bei `(x, y)`: der Pfeil des Fensters.
fn chamfer_arrow(rig: &mut Rig, x: f64, y: f64) -> planora_app::extrude_grip::ExtrudeGripSpec {
    let s = rig.st();
    let edge = upright(s, x, y);
    s.add_blend(0, &[edge], BlendArt::FaseGleich { abstand: 2.0 }, false)
        .unwrap();
    let id = s.document.features().last().unwrap().id;
    s.set_selection(None);
    let own = |f: &Face| f.tag.as_ref().is_some_and(|t| t.origin == id.0);
    let solid = s.bodies[0].solid.clone();
    let face = solid.faces.iter().find(|(_, f)| own(f)).unwrap().0;
    rig.settle();
    select(rig, 0, face);
    rig.press(Key::Q);
    assert_eq!(form(rig).value(D), 2.0);
    rig.st().extrude_grip.expect("Pfeil").spec
}

/// Handtest dev.10: Auch eine Fase hat einen Pfeil, in der Mitte ihrer Fläche und quer zu ihr. An
/// einer Außenkante weicht sie mit wachsendem Abstand in den Körper zurück.
#[test]
fn a_chamfer_has_an_arrow_into_the_body() {
    let (mut rig, _) = box_rig();
    let (lo, hi) = bounds(rig.st(), 0);
    let g = chamfer_arrow(&mut rig, lo.x, lo.y);
    assert_eq!(g.side1, 2.0);
    let at = g.origin + g.dir * g.side1;
    let middle = DVec3::new(lo.x + 1.0, lo.y + 1.0, 0.5 * (lo.z + hi.z));
    assert!((at - middle).length() < 1e-6, "{at}");
    let inward = DVec3::new(1.0, 1.0, 0.0).normalize();
    assert!((g.dir - inward).length() < 1e-6, "{}", g.dir);
}

/// In einer Innenecke füllt die Fase auf: Mit wachsendem Abstand kommt sie heraus.
#[test]
fn a_chamfer_in_an_inner_corner_grows_outward() {
    let mut w = ws();
    let s = &mut w.active_tab_mut().state;
    let xy = SketchPlane::Standard(StandardPlane::XY);
    let sk = s.add_sketch(xy).unwrap();
    s.open_sketch(sk).unwrap();
    let (_, sketch) = s.session_sketch_mut().unwrap();
    let corners = [
        (0.0, 0.0),
        (40.0, 0.0),
        (40.0, 10.0),
        (10.0, 10.0),
        (10.0, 30.0),
        (0.0, 30.0),
    ];
    let points = corners.map(|(x, y)| sketch.add_point(x, y).unwrap());
    for i in 0..points.len() {
        let next = points[(i + 1) % points.len()];
        sketch.add_line(points[i], next).unwrap();
    }
    s.close_sketch();
    let kind = FeatureKind::Extrude {
        sketch: sk,
        profiles: ProfileSel::Index(0),
        height: 20.0,
        taper: 0.0,
        options: Some(Box::new(ExtrudeOptions::default())),
    };
    s.document.add_feature("Winkel", kind).unwrap();
    s.refresh();
    s.set_selection(None);
    s.selected_body = None;
    s.selected_feature = None;
    w.observe_history(false);
    let mut rig = Rig::new(w);
    let g = chamfer_arrow(&mut rig, 10.0, 10.0);
    let at = g.origin + g.dir * g.side1;
    let middle = DVec3::new(11.0, 11.0, 10.0);
    assert!((at - middle).length() < 1e-6, "{at}");
    let outward = DVec3::new(1.0, 1.0, 0.0).normalize();
    assert!((g.dir - outward).length() < 1e-6, "{}", g.dir);
}

/// Messung B14: Fragt „Drücken/Ziehen“ nach der Auswahl, hellt das Profil unter dem Zeiger auf.
#[test]
fn asking_lights_the_profile_under_the_pointer() {
    let mut w = ws();
    let s = &mut w.active_tab_mut().state;
    let xy = SketchPlane::Standard(StandardPlane::XY);
    let sk = drawn(s, xy, DVec2::splat(30.0), DVec2::splat(60.0));
    let mut rig = Rig::new(w);
    rig.press(Key::Q);
    let to = |rig: &mut Rig, p: DVec2| {
        let cam = *rig.st().camera();
        let size = glam::Vec2::new(SIZE.x, SIZE.y);
        let frame = planora_math::Frame::WORLD;
        let v = planora_app::sketch_view::sketch_to_screen(&cam, &frame, size, p).unwrap();
        rig.frame(vec![egui::Event::PointerMoved(egui::pos2(v.x, v.y))]);
        rig.settle();
        rig.st().press_pull_hover.map(|h| (h.sketch, h.index))
    };
    assert_eq!(to(&mut rig, DVec2::splat(50.0)), Some((sk, 0)));
    assert_eq!(to(&mut rig, DVec2::new(-75.0, -45.0)), None);
    to(&mut rig, DVec2::splat(50.0));
    rig.press(Key::Escape);
    assert_eq!(rig.st().press_pull_hover, None);
}

/// Rechteck auf XY, `height` hoch als eigener Körper.
fn block(s: &mut planora_app::state::AppState, a: DVec2, b: DVec2, height: f64) -> FeatureId {
    let sk = s
        .add_sketch(SketchPlane::Standard(StandardPlane::XY))
        .unwrap();
    s.open_sketch(sk).unwrap();
    let (_, sketch) = s.session_sketch_mut().unwrap();
    sketch.add_rectangle(a, b).unwrap();
    s.close_sketch();
    let kind = FeatureKind::Extrude {
        sketch: sk,
        profiles: ProfileSel::Index(0),
        height,
        taper: 0.0,
        options: Some(Box::new(ExtrudeOptions::default())),
    };
    let id = s.document.add_feature("Werkzeug", kind).unwrap();
    s.refresh();
    s.selected_feature = None;
    id
}

/// Die Tasche entstand über „Abziehen“ eines eigenen Körpers: Der Pfeil zeigt trotzdem in die
/// Richtung, in der der Abstand wächst.
#[test]
fn subtracted_tool_keeps_the_arrow_direction() {
    let (mut rig, base) = extruded(20.0);
    let s = rig.st();
    let tool = block(s, DVec2::splat(10.0), DVec2::splat(20.0), 5.0);
    let body = |feature| BodyRef { feature, index: 0 };
    let kind = FeatureKind::Boolean {
        op: planora_kernel::boolean::BoolOp::Difference,
        target: body(base),
        tool: body(tool),
    };
    s.document.add_feature("Abziehen", kind).unwrap();
    s.refresh();
    let faces = &s.bodies[0].solid.faces;
    let floor = faces.iter().find(|(_, f)| {
        let tag = f.tag.as_ref();
        tag.is_some_and(|t| t.origin == tool.0 && t.role == "Deckel")
    });
    let floor = floor.unwrap().0;
    select(&mut rig, 0, floor);
    rig.press(Key::Q);
    assert_eq!(form(&mut rig).value(D), 5.0);
    let g = rig.st().extrude_grip.expect("Pfeil").spec;
    assert!(g.origin.z.abs() < 1e-9 && (g.dir - DVec3::Z).length() < 1e-9);
}

/// Ein ausgeblendeter Körper, der sich mit ändert, bleibt in der Vorschau weg.
#[test]
fn preview_leaves_hidden_bodies_out() {
    let (mut rig, _) = extruded(20.0);
    let s = rig.st();
    let top = face(s, 0, DVec3::Z);
    let at = FaceRef { body: 0, face: top };
    let r = planora_feature::FaceRef::from_face(&s.bodies[0].solid, top, &s.kernel.tolerance);
    let on_top = SketchPlane::OnFace(r.unwrap());
    let sk = s.add_sketch(on_top).unwrap();
    s.open_sketch(sk).unwrap();
    let (_, sketch) = s.session_sketch_mut().unwrap();
    sketch
        .add_rectangle(DVec2::splat(1.0), DVec2::splat(5.0))
        .unwrap();
    s.close_sketch();
    let kind = FeatureKind::Extrude {
        sketch: sk,
        profiles: ProfileSel::Index(0),
        height: 50.0,
        taper: 0.0,
        options: Some(Box::new(ExtrudeOptions::default())),
    };
    s.document.add_feature("Aufsatz", kind).unwrap();
    s.refresh();
    s.selected_feature = None;
    s.set_selection(None);
    s.selected_body = Some(1);
    s.toggle_selected_visibility();
    s.selected_body = None;
    assert!(!s.body_ref_shown(s.bodies[1].source));
    s.set_selection(Some(Pick::Face(at)));
    rig.press(Key::Q);
    form(&mut rig).set_text(D, "25");
    wait_ready(&mut rig);
    rig.settle();
    let pv = rig.st().extrude_preview.as_ref().unwrap();
    assert_eq!(pv.error(), None);
    assert!((mesh_top(pv.marks()) - 25.0).abs() < 1e-6);
    assert!(mesh_top(pv.result()) < 25.1, "{}", mesh_top(pv.result()));
}

/// Geht ein späterer Schritt durch die Änderung kaputt, sagt das die Statuszeile.
#[test]
fn broken_later_step_is_reported() {
    let (mut rig, id) = extruded(20.0);
    let s = rig.st();
    let solid = &s.bodies[0].solid;
    let edge = solid
        .edges
        .iter()
        .find(|(_, e)| {
            let z = |v| solid.vertices.get(v).unwrap().point.z;
            z(e.start) == 20.0 && z(e.end) == 20.0
        })
        .unwrap()
        .0;
    s.add_blend(0, &[edge], BlendArt::Rundung { radius: 5.0 }, false)
        .unwrap();
    s.selected_body = None;
    s.selected_feature = None;
    let top = face(s, 0, DVec3::Z);
    select(&mut rig, 0, top);
    rig.press(Key::Q);
    form(&mut rig).set_text(D, "3");
    rig.press(Key::Enter);
    assert_eq!(height(&mut rig, id), 3.0);
    let said = rig.st().message.clone().unwrap_or_default();
    assert!(said.contains("späterer Schritt"), "{said}");
}

/// Klickt in der Ansicht auf den Punkt `p` der Ebene z = `z`.
fn click_plane(rig: &mut Rig, p: DVec2, z: f64) {
    let cam = *rig.st().camera();
    let size = glam::Vec2::new(SIZE.x, SIZE.y);
    let mut frame = planora_math::Frame::WORLD;
    frame.origin.z = z;
    let v = planora_app::sketch_view::sketch_to_screen(&cam, &frame, size, p).unwrap();
    rig.click(egui::pos2(v.x, v.y));
    rig.settle();
}

/// Rechteck als fertige Skizze auf `plane`.
fn drawn(
    s: &mut planora_app::state::AppState,
    plane: SketchPlane,
    a: DVec2,
    b: DVec2,
) -> FeatureId {
    let sk = s.add_sketch(plane).unwrap();
    s.open_sketch(sk).unwrap();
    let (_, sketch) = s.session_sketch_mut().unwrap();
    sketch.add_rectangle(a, b).unwrap();
    s.close_sketch();
    s.set_selection(None);
    s.selected_feature = None;
    sk
}

/// Das Profil im offenen Fenster „Extrudieren“: Skizze und Nummern.
fn profile_of(rig: &mut Rig) -> Option<(FeatureId, Vec<usize>)> {
    match rig.tab().dialog.as_ref() {
        Some(CreateDialog::Extrude(f)) => f.sketch_profiles().map(|(sk, v)| (sk, v.to_vec())),
        _ => None,
    }
}

/// Handtest 2026-12-24: Im Fragefenster wählt ein Klick in die Fläche eines Profils dieses Profil,
/// auch bei mehreren Skizzen.
#[test]
fn asking_takes_a_click_inside_a_profile() {
    let mut w = ws();
    let s = &mut w.active_tab_mut().state;
    let xy = SketchPlane::Standard(StandardPlane::XY);
    let (a, b) = (DVec2::new(-60.0, -60.0), DVec2::new(-30.0, -30.0));
    let first = drawn(s, xy.clone(), a, b);
    let second = drawn(s, xy, DVec2::new(30.0, 30.0), DVec2::new(60.0, 60.0));
    let mut rig = Rig::new(w);
    rig.press(Key::Q);
    assert!(asks(&mut rig));
    // Daneben: Das Fenster fragt weiter.
    click_plane(&mut rig, DVec2::new(-75.0, -45.0), 0.0);
    assert!(asks(&mut rig));
    click_plane(&mut rig, DVec2::new(-50.0, -50.0), 0.0);
    assert_eq!(profile_of(&mut rig), Some((first, vec![0])));
    rig.press(Key::Escape);
    rig.press(Key::Q);
    assert!(asks(&mut rig));
    click_plane(&mut rig, DVec2::new(50.0, 50.0), 0.0);
    assert_eq!(profile_of(&mut rig), Some((second, vec![0])));
    // Das Kreuz neben „Profile“ leert das Feld (E2-005).
    let seen = rig.settle();
    let line = label_of(&seen, "Profile");
    let x = planora_app::icons::glyph(planora_app::icons::Icon::Close).to_string();
    let beside = |s: &&Seen| (s.rect.center().y - line.center().y).abs() < 6.0;
    let cross = seen.iter().filter(|s| s.text == x).find(beside);
    rig.click(
        cross
            .unwrap_or_else(|| panic!("{line:?} {seen:?}"))
            .rect
            .center(),
    );
    let left = profile_of(&mut rig);
    assert!(left.is_none_or(|(_, v)| v.is_empty()), "geleert");
}

/// Liegt das Profil auf einer Körperfläche, gilt es vor der Fläche; ist es schon verbraucht
/// (hier die Skizze der Tasche), gilt die Fläche.
#[test]
fn asking_prefers_a_free_profile_on_a_face() {
    for used in [false, true] {
        let mut w = ws();
        let s = &mut w.active_tab_mut().state;
        block(s, DVec2::splat(-60.0), DVec2::splat(60.0), 20.0);
        let top = face(s, 0, DVec3::Z);
        let r = planora_feature::FaceRef::from_face(&s.bodies[0].solid, top, &s.kernel.tolerance);
        let plane = SketchPlane::OnFace(r.unwrap());
        let sk = drawn(s, plane, DVec2::splat(-50.0), DVec2::splat(-30.0));
        if used {
            let kind = FeatureKind::Extrude {
                sketch: sk,
                profiles: ProfileSel::Index(0),
                height: -3.0,
                taper: 0.0,
                options: Some(Box::new(ExtrudeOptions {
                    op: planora_feature::BodyOp::Cut,
                    participants: planora_feature::Participants::Auto,
                    ..Default::default()
                })),
            };
            s.document.add_feature("Tasche", kind).unwrap();
            s.refresh();
        }
        let mut rig = Rig::new(w);
        let frame = *rig.st().document.sketch_of(sk).unwrap().frame();
        let mid = frame.point_2d(DVec2::splat(-40.0));
        rig.press(Key::Q);
        assert!(asks(&mut rig));
        click_plane(
            &mut rig,
            DVec2::new(mid.x, mid.y),
            if used { 17.0 } else { 20.0 },
        );
        if used {
            assert_eq!(form(&mut rig).pick_count(), 1);
        } else {
            assert_eq!(profile_of(&mut rig), Some((sk, vec![0])));
        }
    }
}

/// Handtest 2026-12-24: Zeigt die Vorschau die geänderte Fläche, liegt die Markierung der alten
/// nicht mehr darunter (beim Startwert flimmerten beide ineinander).
#[test]
fn old_face_mark_gives_way_to_the_preview() {
    let (mut rig, _) = extruded(20.0);
    let top = face(rig.st(), 0, DVec3::Z);
    select(&mut rig, 0, top);
    rig.press(Key::Q);
    wait_ready(&mut rig);
    rig.settle();
    let pv = rig.st().extrude_preview.as_ref().unwrap();
    assert!(!pv.marks().is_empty());
    assert_eq!(marked(&mut rig), 0);
}

/// Ein nach unten extrudierter Körper trägt seine Skizze auf der Oberseite: Die Skizze ist
/// verbraucht, der Klick meint die Fläche.
#[test]
fn asking_takes_the_face_over_its_own_used_sketch() {
    let mut w = ws();
    let s = &mut w.active_tab_mut().state;
    let xy = SketchPlane::Standard(StandardPlane::XY);
    let sketch = drawn(s, xy, DVec2::splat(-40.0), DVec2::splat(40.0));
    let kind = FeatureKind::Extrude {
        sketch,
        profiles: ProfileSel::Index(0),
        height: -20.0,
        taper: 0.0,
        options: None,
    };
    s.document.add_feature("Block", kind).unwrap();
    s.refresh();
    let mut rig = Rig::new(w);
    rig.press(Key::Q);
    assert!(asks(&mut rig));
    click_plane(&mut rig, DVec2::ZERO, 0.0);
    assert_eq!(form(&mut rig).pick_count(), 1);
}

/// Verschwindet die gewählte Fläche im Ergebnis, bleibt ihre Markierung am alten Platz: Sonst wäre
/// nicht zu sehen, was gewählt ist.
#[test]
fn vanished_face_keeps_its_mark() {
    use planora_app::extrude_preview::ExtrudePreview;
    let mut w = ws();
    let s = &mut w.active_tab_mut().state;
    block(s, DVec2::splat(-40.0), DVec2::splat(40.0), 20.0);
    let xy = SketchPlane::Standard(StandardPlane::XY);
    let sk = s.add_sketch(xy).unwrap();
    s.open_sketch(sk).unwrap();
    let (_, sketch) = s.session_sketch_mut().unwrap();
    let c = sketch.add_point(0.0, 0.0).unwrap();
    sketch.add_circle(c, 5.0).unwrap();
    s.close_sketch();
    let kind = FeatureKind::Extrude {
        sketch: sk,
        profiles: ProfileSel::Index(0),
        height: 20.0,
        taper: 0.0,
        options: Some(Box::new(ExtrudeOptions {
            op: planora_feature::BodyOp::Cut,
            participants: planora_feature::Participants::Auto,
            ..Default::default()
        })),
    };
    s.document.add_feature("Loch", kind).unwrap();
    s.set_selection(None);
    s.selected_feature = None;
    s.refresh();
    let wall = s.bodies[0]
        .solid
        .faces
        .iter()
        .find(|(_, f)| matches!(f.surface, planora_kernel::Surface::Cylinder { .. }))
        .map(|(id, _)| id)
        .unwrap();
    let mut rig = Rig::new(w);
    run_action(&mut rig, Action::OffsetFace);
    rig.pick(0, wall);
    rig.type_beside("Fläche versetzen", "Abstand", "6");
    wait_ready(&mut rig);
    rig.settle();
    let pv: &ExtrudePreview = rig.st().extrude_preview.as_ref().unwrap();
    assert!(pv.marks().iter().all(|m| m.indices.is_empty()));
    assert_eq!(marked(&mut rig), 1);
}

/// T-A13: Q ohne Auswahl, dann Klick auf eine Fläche eines Netzkörpers: „Fläche versetzen“ öffnet
/// sich nicht stumm mit leerer Wahl, sondern nennt den Grund.
#[test]
fn mesh_face_from_q_says_why_nothing_is_picked() {
    let (mut rig, _) = box_rig();
    let mesh = planora_exchange::ExchangeMesh {
        positions: vec![
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [1.0, 1.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, 0.0, 1.0],
            [1.0, 0.0, 1.0],
            [1.0, 1.0, 1.0],
            [0.0, 1.0, 1.0],
        ],
        indices: vec![
            0, 2, 1, 0, 3, 2, 4, 5, 6, 4, 6, 7, 0, 1, 5, 0, 5, 4, 3, 7, 6, 3, 6, 2, 0, 4, 7, 0, 7,
            3, 1, 2, 6, 1, 6, 5,
        ],
    };
    rig.st()
        .import_mesh("Netz", std::sync::Arc::new(mesh), 10.0)
        .unwrap();
    rig.settle();
    let i = rig.st().bodies.len() - 1;
    assert!(rig.st().is_mesh(i));
    select(&mut rig, i, Id::from_index(0));
    rig.press(Key::Q);
    let f = form(&mut rig);
    assert_eq!(
        f.pick_count(),
        0,
        "ein Netzkörper hat keine Flächen zum Versetzen"
    );
    assert_eq!(f.error(), Some(planora_app::state::mesh_locked_hint()));
}

/// T-A16: Ein schneller Zug am Pfeil über den Punkt, an dem eine Tasche zum Zapfen wird (Tiefe
/// über null und darunter), ohne Bild dazwischen: Das Fenster zeigt den letzten Wert, und
/// „Übernehmen“ legt einen gültigen Schritt mit genau diesem Wert an.
#[test]
fn fast_grip_pull_across_the_pocket_tenon_switch() {
    let (mut rig, _) = extruded(20.0);
    let s = rig.st();
    let sk = s
        .add_sketch(SketchPlane::Standard(StandardPlane::XY))
        .unwrap();
    s.open_sketch(sk).unwrap();
    let (_, sketch) = s.session_sketch_mut().unwrap();
    sketch
        .add_rectangle(DVec2::splat(10.0), DVec2::splat(20.0))
        .unwrap();
    s.close_sketch();
    let options = ExtrudeOptions {
        op: planora_feature::BodyOp::Cut,
        participants: planora_feature::Participants::Auto,
        ..ExtrudeOptions::default()
    };
    let kind = FeatureKind::Extrude {
        sketch: sk,
        profiles: ProfileSel::Index(0),
        height: 5.0,
        taper: 0.0,
        options: Some(Box::new(options)),
    };
    let cut = s.document.add_feature("Tasche", kind).unwrap();
    s.refresh();
    s.selected_feature = None;
    let floor = s.bodies[0]
        .solid
        .faces
        .iter()
        .find(|(_, f)| {
            let tag = f.tag.as_ref();
            tag.is_some_and(|t| t.origin == cut.0 && t.role == "Deckel")
        })
        .unwrap()
        .0;
    select(&mut rig, 0, floor);
    rig.press(Key::Q);
    assert_eq!(form(&mut rig).value(D), 5.0);
    // Über null hinweg, mehrmals hin und her, ohne Bild dazwischen.
    drag_grip(&mut rig, &[2.0, -0.5, -3.0, 1.0, 8.0]);
    assert_eq!(form(&mut rig).value(D), 8.0);
    wait_ready(&mut rig);
    let steps = rig.tab().history().undo_len();
    rig.press(Key::Enter);
    assert!(rig.tab().dialog.is_none(), "übernommen");
    assert_eq!(height(&mut rig, cut), 8.0);
    assert_eq!(
        rig.st().document.feature(cut).unwrap().status,
        FeatureStatus::Ok
    );
    assert_eq!(rig.tab().history().undo_len(), steps + 1);
}
