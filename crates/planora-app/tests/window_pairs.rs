//! Fenster, die auf Klicks in der Ansicht oder auf die Auswahl hören, gibt es nur einzeln: Jedes
//! schließt beim Öffnen jedes andere, beim Anlegen wie beim Bearbeiten und ohne Rückgängig-Schritt.

mod common;

use eframe::App as _;
use egui::{Pos2, Rect, vec2};
use planora_app::app::{self, PlanoraApp};
use planora_app::browser;
use planora_app::commands::{self, Origin};
use planora_app::create_dialog::CreateDialog;
use planora_app::extrude_dialog::ProfileInput;
use planora_app::feature_dialog::FeatureDialog;
use planora_app::keymap::Action;
use planora_app::press_pull::PressPullTarget;
use planora_app::state::{AppState, SketchRequest};
use planora_app::workspace::{DocTab, Workspace};
use planora_app::{fonts, theme};
use planora_feature::planes::{PlaneBase, PlaneDef, PlaneFeature, PointRef, StdAxis};
use planora_feature::thread_library::{ThreadLibrary, ThreadStandard};
use planora_feature::ucs::UcsFeature;
use planora_feature::*;
use planora_i18n::tr;
use planora_kernel::BoolOp;
use planora_kernel::face_ops::SilhouetteKind;
use planora_math::{DVec2, DVec3, Tolerance};
use planora_project::config::Config;
use planora_render::Pick;

struct Rig {
    ctx: egui::Context,
    app: PlanoraApp,
    time: f64,
}

impl Rig {
    fn new(w: Workspace) -> Rig {
        let ctx = egui::Context::default();
        ctx.set_fonts(fonts::definitions());
        theme::apply(&ctx, true);
        PlanoraApp::setup_context(&ctx);
        let app = PlanoraApp::for_tests(w);
        let mut rig = Rig {
            ctx,
            app,
            time: 0.0,
        };
        rig.settle(3);
        rig
    }

    fn tab(&mut self) -> &mut DocTab {
        self.app.ws_mut().active_tab_mut()
    }

    fn st(&mut self) -> &mut AppState {
        &mut self.tab().state
    }

    /// Zeichnet `frames` Bilder.
    fn settle(&mut self, frames: usize) {
        for _ in 0..frames {
            self.time += 1.0 / 60.0;
            let raw = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1920.0, 1080.0))),
                time: Some(self.time),
                ..Default::default()
            };
            let mut f = eframe::Frame::_new_kittest();
            let app = &mut self.app;
            let out = self.ctx.run_ui(raw, |ui| app.ui(ui, &mut f));
            out.drop_without_applying_deltas();
        }
    }

    fn undo_len(&mut self) -> usize {
        self.tab().history().undo_len()
    }

    /// Die offenen Fenster, die in der Ansicht wählen.
    fn open(&mut self) -> Vec<&'static str> {
        let tab = self.tab();
        let s = &tab.state;
        let creating = |f: fn(&CreateDialog) -> bool| tab.dialog.as_ref().is_some_and(f);
        let editing = tab.feature_dialog.as_ref();
        [
            ("Verschieben", s.move_dialog.is_some()),
            ("Ausrichten", s.align_dialog.is_some()),
            ("Maßstab", s.scale_dialog.is_some()),
            ("Verrunden", tab.blend_dialog.is_some()),
            ("Konstruktion", tab.construct_dialog.is_some()),
            ("BKS", tab.ucs_dialog.is_some()),
            ("Messen", tab.measure_dialog.is_some()),
            ("Anlegen", creating(CreateDialog::picks_in_view)),
            (
                "Bearbeiten",
                editing.is_some_and(FeatureDialog::picks_profiles),
            ),
        ]
        .into_iter()
        .filter_map(|(name, open)| open.then_some(name))
        .collect()
    }
}

#[derive(Clone, Copy, Debug)]
enum Way {
    New(Action),
    /// „Drücken/Ziehen“ mit passender Auswahl.
    PressPull(PressPullTarget),
    /// Kontextmenü einer Skizze im Baum.
    Request(SketchRequest),
    Edit(FeatureId),
}

struct Parts {
    sketch: FeatureId,
    /// Körper B; die Schale gehört nur zu A.
    b: BodyRef,
    shell: FeatureId,
    ways: Vec<(&'static str, Way)>,
}

/// Die Oberseite von `body` als Auswahl.
fn top_of(s: &AppState, body: BodyRef) -> FacePick {
    let solid = s.document.body(body).unwrap();
    let is_top = |f: &planora_kernel::Face| f.tag.as_ref().is_some_and(|t| t.role == "Deckel");
    let (id, _) = solid.faces.iter().find(|(_, f)| is_top(f)).unwrap();
    let faces = vec![FaceRef::from_face(solid, id, &Tolerance::default()).unwrap()];
    FacePick { body, faces }
}

/// M10 an der Mantelfläche des Bolzens `bolt`.
fn thread_of(s: &AppState, bolt: FeatureId) -> ThreadFeature {
    let body = BodyRef {
        feature: bolt,
        index: 0,
    };
    let solid = s.document.body(body).unwrap();
    let round =
        |f: &planora_kernel::Face| matches!(f.surface, planora_kernel::Surface::Cylinder { .. });
    let (face, _) = solid.faces.iter().find(|(_, f)| round(f)).unwrap();
    let faces = vec![FaceRef::from_face(solid, face, &Tolerance::default()).unwrap()];
    let library = ThreadLibrary::default();
    let iso = ThreadStandard::IsoMetric;
    ThreadFeature {
        picks: vec![FacePick { body, faces }],
        thread: ThreadSpec::from_library(&library, iso, "M10x1.5", "6g", false, true).unwrap(),
        internal: false,
        part: None,
        modeled: false,
    }
}

fn setup() -> (Rig, Parts) {
    let mut w = Workspace::new(None, Config::default());
    let s = &mut w.active_tab_mut().state;
    let block = |s: &mut AppState, name: &str, x: f64| {
        let kind = FeatureKind::Box {
            size: DVec3::new(40.0, 30.0, 20.0),
            origin: DVec3::new(x, 0.0, 0.0),
        };
        let feature = s.document.add_feature(name, kind).unwrap();
        BodyRef { feature, index: 0 }
    };
    let [a, b, c, e, f] = [
        ("A", 0.0),
        ("B", 100.0),
        ("C", 200.0),
        ("D", 300.0),
        ("E", 400.0),
    ]
    .map(|(name, x)| block(s, name, x));
    let xy = SketchPlane::Standard(StandardPlane::XY);
    let sketch = s.add_sketch(xy).unwrap();
    s.open_sketch(sketch).unwrap();
    let (_, sk) = s.session_sketch_mut().unwrap();
    sk.add_rectangle(DVec2::new(10.0, 100.0), DVec2::new(20.0, 110.0))
        .unwrap();
    let ends = [(0.0, 100.0), (0.0, 110.0)].map(|(x, y)| sk.add_point(x, y).unwrap());
    let axis = sk.add_line(ends[0], ends[1]).unwrap();
    s.close_sketch();
    let extrude = s.extrude_sketch(sketch, 0, 5.0).unwrap();
    let revolve = s.revolve_sketch(sketch, 0, axis).unwrap();
    let solid = s.document.body(e).unwrap();
    let (face, _) = solid.faces.iter().next().unwrap();
    let from = AlignRef::Face(FaceRef::from_face(solid, face, &Tolerance::default()).unwrap());
    let mut add = |name: &str, kind| s.document.add_feature(name, kind).unwrap();
    let shell = add(
        "Schale 1",
        FeatureKind::Shell(ShellSpec {
            targets: vec![ShellTarget {
                body: a,
                faces: vec![],
            }],
            tangent_chain: true,
            kind: ShellKind::Sharp,
            direction: ShellDirection::Inside,
            inside: 2.0,
            outside: 0.0,
        }),
    );
    let mut moved = |name: &str, body, motion| {
        let bodies = vec![body];
        add(name, FeatureKind::MoveBodies(BodyMove { bodies, motion }))
    };
    let delta = DVec3::new(0.0, 0.0, 50.0);
    let space = Space::Component;
    let mv = moved("Verschieben 1", c, Motion::Translate { space, delta });
    let align = moved(
        "Ausrichten 1",
        e,
        Motion::Align {
            from,
            to: AlignRef::Point(PointRef::Origin),
            flip: false,
            quarter_turns: 0,
        },
    );
    let scale = FeatureKind::ScaleBodies(BodyScale {
        bodies: vec![BodyRef {
            feature: mv,
            index: 0,
        }],
        point: PointRef::Origin,
        factors: ScaleFactors::Uniform(2.0),
    });
    let scale = add("Maßstab 1", scale);
    let plane = FeatureKind::Plane(PlaneFeature::new(PlaneDef::Offset {
        base: PlaneBase::Standard(StandardPlane::XY),
        distance: 10.0,
        to: None,
    }));
    let plane = add("Ebene 1", plane);
    let ucs = FeatureKind::Ucs(UcsFeature::new(SnapRef::Point(PointRef::Origin)));
    let ucs = add("BKS 1", ucs);
    let offset = FeatureKind::OffsetFaces(OffsetFacesSpec {
        picks: vec![top_of(s, f)],
        distance: 5.0,
    });
    let offset = s.document.add_feature("Fläche versetzen 1", offset);
    let offset = offset.unwrap();
    let of_f = BodyRef {
        feature: offset,
        index: 0,
    };
    let replace = FeatureKind::ReplaceFaces(ReplaceFacesSpec {
        picks: vec![top_of(s, of_f)],
        tangent_chain: false,
        target: ReplaceWith::Plane(PlaneBase::Plane(plane)),
    });
    let replace = s.document.add_feature("Fläche ersetzen 1", replace);
    let replace = replace.unwrap();
    let bolt = FeatureKind::Cylinder {
        radius: 5.0,
        height: 30.0,
        origin: DVec3::new(500.0, 0.0, 0.0),
    };
    let bolt = s.document.add_feature("Bolzen", bolt).unwrap();
    let thread = FeatureKind::Thread(Box::new(thread_of(s, bolt)));
    let thread = s.document.add_feature("Gewinde 1", thread).unwrap();
    // Teilen und Kombinieren an eigenen Quadern.
    let own = [600.0, 700.0, 800.0].map(|x| block(s, "Quader", x));
    let half = PlaneFeature::new(PlaneDef::Offset {
        base: PlaneBase::Standard(StandardPlane::XY),
        distance: 5.0,
        to: None,
    });
    let half = s.document.add_feature("Ebene 2", FeatureKind::Plane(half));
    let tools = vec![SplitTool::Plane(PlaneBase::Plane(half.unwrap()))];
    let mut add = |name: &str, kind| s.document.add_feature(name, kind).unwrap();
    let split_body = FeatureKind::SplitBody(SplitBodySpec {
        bodies: vec![own[0]],
        tools: tools.clone(),
        extend: true,
    });
    let split_body = add("Körper teilen 1", split_body);
    let combine = FeatureKind::Combine(CombineSpec {
        target: own[1],
        tools: vec![BodyRef {
            feature: split_body,
            index: 1,
        }],
        op: BoolOp::Union,
        keep_tools: true,
    });
    let combine = add("Kombinieren 1", combine);
    let round = FeatureKind::Cylinder {
        radius: 5.0,
        height: 30.0,
        origin: DVec3::new(900.0, 0.0, 0.0),
    };
    let round = BodyRef {
        feature: add("Zylinder", round),
        index: 0,
    };
    let silhouette = FeatureKind::SilhouetteSplit(SilhouetteSpec {
        body: round,
        view: DirectionRef::Axis(StdAxis::X),
        kind: SilhouetteKind::Solid,
    });
    let silhouette = add("Silhouette geteilt 1", silhouette);
    let side = {
        let solid = s.document.body(own[2]).unwrap();
        let upright = |f: &planora_kernel::Face| matches!(f.surface, planora_kernel::Surface::Plane { frame } if frame.z.z.abs() < 0.5);
        let (id, _) = solid.faces.iter().find(|(_, f)| upright(f)).unwrap();
        let faces = vec![FaceRef::from_face(solid, id, &Tolerance::default()).unwrap()];
        FacePick {
            body: own[2],
            faces,
        }
    };
    let split_face = FeatureKind::SplitFace(SplitFaceSpec {
        faces: vec![side],
        tools,
        kind: FaceSplitKind::Surface { extend: true },
    });
    let split_face = s.document.add_feature("Fläche teilen 1", split_face);
    let split_face = split_face.unwrap();
    // Am Rand von B: Seine Mitte brauchen die anderen Tests.
    let top = top_of(s, b).faces.remove(0);
    let hole = FeatureKind::Hole(Box::new(HoleFeature {
        placement: HolePlacement::AtPoint {
            plane: PlaneBase::Face(top),
            point: HolePoint::Free(DVec2::new(3.0, 3.0)),
            edges: vec![],
        },
        shape: HoleShape::Simple,
        tap: HoleTap::None,
        diameter: 2.0,
        tip_angle: None,
        extent: HoleExtent::Distance(4.0),
        flip: false,
        participants: Participants::Auto,
        kept: Vec::new(),
    }));
    let hole = s.document.add_feature("Bohrung 1", hole).unwrap();
    let b = BodyRef {
        feature: hole,
        index: 0,
    };
    for f in s.document.features() {
        assert_eq!(f.status, FeatureStatus::Ok, "{}", f.name);
    }
    s.refresh();
    s.set_selection(None);
    s.selected_body = None;
    w.observe_history(false);
    let ways = vec![
        ("Verschieben", Way::New(Action::MoveCopy)),
        ("Ausrichten", Way::New(Action::Align)),
        ("Maßstab", Way::New(Action::Scale)),
        ("Verrunden", Way::New(Action::Fillet)),
        ("Konstruktion", Way::New(Action::PlaneOffset)),
        ("BKS", Way::New(Action::Ucs)),
        ("Messen", Way::New(Action::Measure)),
        ("Anlegen", Way::New(Action::Shell)),
        ("Anlegen", Way::New(Action::OffsetFace)),
        ("Anlegen", Way::New(Action::ReplaceFace)),
        ("Anlegen", Way::New(Action::PressPull)),
        ("Anlegen", Way::PressPull(PressPullTarget::OffsetFace)),
        ("Anlegen", Way::PressPull(PressPullTarget::Extrude)),
        ("Verrunden", Way::PressPull(PressPullTarget::Fillet)),
        ("Anlegen", Way::New(Action::ExtrudeSketch)),
        ("Anlegen", Way::New(Action::RevolveSketch)),
        ("Anlegen", Way::New(Action::Hole)),
        ("Anlegen", Way::New(Action::Thread)),
        ("Anlegen", Way::New(Action::BooleanUnion)),
        ("Anlegen", Way::New(Action::SplitBody)),
        ("Anlegen", Way::New(Action::SplitFace)),
        ("Anlegen", Way::New(Action::SilhouetteSplit)),
        ("Anlegen", Way::Request(SketchRequest::Extrude(sketch))),
        ("Anlegen", Way::Request(SketchRequest::Revolve(sketch))),
        ("Verschieben", Way::Edit(mv)),
        ("Ausrichten", Way::Edit(align)),
        ("Maßstab", Way::Edit(scale)),
        ("Bearbeiten", Way::Edit(shell)),
        ("Bearbeiten", Way::Edit(offset)),
        ("Bearbeiten", Way::Edit(replace)),
        ("Bearbeiten", Way::Edit(extrude)),
        ("Bearbeiten", Way::Edit(revolve)),
        ("Bearbeiten", Way::Edit(hole)),
        ("Bearbeiten", Way::Edit(thread)),
        ("Bearbeiten", Way::Edit(combine)),
        ("Bearbeiten", Way::Edit(split_body)),
        ("Bearbeiten", Way::Edit(split_face)),
        ("Bearbeiten", Way::Edit(silhouette)),
        ("Konstruktion", Way::Edit(plane)),
        ("BKS", Way::Edit(ucs)),
    ];
    let parts = Parts {
        sketch,
        b,
        shell,
        ways,
    };
    (Rig::new(w), parts)
}

fn go(rig: &mut Rig, sketch: FeatureId, way: Way, frames: usize) {
    match way {
        Way::New(a) => {
            if matches!(a, Action::ExtrudeSketch | Action::RevolveSketch) {
                rig.st().selected_feature = Some(sketch);
            }
            if a == Action::PressPull {
                rig.st().set_selection(None);
            }
            commands::run_action_from(rig.app.ws_mut(), a, Origin::Menu);
        }
        Way::PressPull(target) => {
            let s = rig.st();
            let solid = &s.bodies[0].solid;
            let face = solid.faces.iter().next().unwrap().0;
            let edge = solid.edges.iter().next().unwrap().0;
            let body = 0;
            s.set_selection(match target {
                PressPullTarget::OffsetFace => {
                    Some(Pick::Face(planora_render::FaceRef { body, face }))
                }
                PressPullTarget::Fillet => Some(Pick::Edge(planora_render::EdgeRef { body, edge })),
                _ => None,
            });
            s.selected_feature = (target == PressPullTarget::Extrude).then_some(sketch);
            commands::run_action_from(rig.app.ws_mut(), Action::PressPull, Origin::Menu);
        }
        Way::Request(r) => rig.st().sketch_request = Some(r),
        Way::Edit(id) => browser::open_editor(rig.st(), id),
    }
    rig.settle(frames);
}

/// Der Weg über den Baum öffnet dieselben Fenster und zählt deshalb nur als zweiter.
#[test]
fn a_window_for_a_new_step_is_closed_by_every_other() {
    pairs(|a| matches!(a, Way::New(_) | Way::PressPull(_)));
}

#[test]
fn a_window_for_an_old_step_is_closed_by_every_other() {
    pairs(|a| matches!(a, Way::Edit(_)));
}

/// Jedes Fenster schließt jedes andere, hier für die zuerst offenen mit `first`; danach ist das
/// Dokument, wie es war.
#[track_caller]
fn pairs(first: impl Fn(Way) -> bool) {
    let (mut rig, p) = setup();
    let steps = rig.undo_len();
    let before = rig.st().document.snapshot();
    let mut wrong = Vec::new();
    for (first, a) in p.ways.iter().filter(|(_, a)| first(*a)) {
        for (second, b) in &p.ways {
            go(&mut rig, p.sketch, *a, 1);
            assert_eq!(rig.open(), [*first], "{a:?}");
            go(&mut rig, p.sketch, *b, 2);
            let open = rig.open();
            if open != [*second] {
                wrong.push(format!("{a:?} dann {b:?}: {open:?}"));
            } else {
                let marker = rig.st().edit_marker.map(|e| e.step);
                let edited = match b {
                    Way::Edit(id) => Some(*id),
                    _ => None,
                };
                assert_eq!(marker, edited, "{a:?} dann {b:?}");
            }
            let tab = rig.tab();
            tab.close_blend_dialog();
            tab.close_dialogs();
            tab.measure_dialog = None;
            tab.state.measure_pick = None;
            tab.state.set_selection(None);
            tab.state.selected_body = None;
            tab.state.selected_feature = None;
            rig.settle(1);
            assert_eq!(rig.open(), [""; 0], "{a:?} dann {b:?}");
            assert_eq!(rig.undo_len(), steps, "{a:?} dann {b:?}");
            let same = rig.st().document.snapshot().same_content(&before);
            assert!(same, "{a:?} dann {b:?}");
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Ein neues Fenster entsteht mit dem ganzen Verlauf, nicht mit dem Stand vor dem Schritt, den das
/// geschlossene Fenster bearbeitet hat: Der Marker ist schon zurück, bevor ein Bild vergeht.
#[test]
fn a_new_window_starts_at_the_end_of_the_timeline() {
    let (mut rig, p) = setup();
    let end = rig.st().document.marker();
    let edits = p.ways.iter().filter(|(_, w)| matches!(w, Way::Edit(_)));
    for (_, edit) in edits {
        for a in [
            Action::Shell,
            Action::OffsetFace,
            Action::ReplaceFace,
            Action::PressPull,
            Action::ExtrudeSketch,
            Action::RevolveSketch,
            Action::Hole,
            Action::MoveCopy,
            Action::Align,
            Action::Scale,
        ] {
            go(&mut rig, p.sketch, *edit, 2);
            assert!(rig.st().edit_marker.is_some(), "{edit:?}");
            rig.st().selected_feature = Some(p.sketch);
            commands::run_action_from(rig.app.ws_mut(), a, Origin::Menu);
            let s = rig.st();
            assert!(s.edit_marker.is_none(), "{edit:?} dann {a:?}");
            assert_eq!(s.document.marker(), end, "{edit:?} dann {a:?}");
            rig.tab().close_dialogs();
            rig.settle(1);
        }
    }
}

/// Quader A und B, eine Ebene und danach `last`; die Ebene (sonst `last` selbst) ist zum Bearbeiten
/// offen und eine Fläche des Körpers an der Stelle `body` gewählt. Eine Skizze gibt es nicht.
fn face_in_an_edit(
    last: impl Fn(BodyRef) -> FeatureKind,
    edit_plane: bool,
    body: usize,
) -> (Rig, FaceRef) {
    let mut w = Workspace::new(None, Config::default());
    let s = &mut w.active_tab_mut().state;
    let [a, _] = [("A", 0.0), ("B", 100.0)].map(|(name, x)| {
        let kind = FeatureKind::Box {
            size: DVec3::splat(20.0),
            origin: DVec3::new(x, 0.0, 0.0),
        };
        let feature = s.document.add_feature(name, kind).unwrap();
        BodyRef { feature, index: 0 }
    });
    let plane = FeatureKind::Plane(PlaneFeature::new(PlaneDef::Offset {
        base: PlaneBase::Standard(StandardPlane::XY),
        distance: 10.0,
        to: None,
    }));
    let plane = s.document.add_feature("Ebene 1", plane).unwrap();
    let last = s.document.add_feature("Zuletzt", last(a)).unwrap();
    s.refresh();
    w.observe_history(false);
    let mut rig = Rig::new(w);
    browser::open_editor(rig.st(), if edit_plane { plane } else { last });
    rig.settle(2);
    let s = rig.st();
    assert!(s.edit_marker.is_some());
    assert_eq!(s.bodies.len(), 2);
    let solid = &s.bodies[body].solid;
    let (face, _) = solid.faces.iter().next().unwrap();
    let want = FaceRef::from_face(solid, face, &Tolerance::default()).unwrap();
    s.set_selection(Some(Pick::Face(planora_render::FaceRef { body, face })));
    (rig, want)
}

/// Eine gewählte Fläche bleibt das Profil, auch wenn der Marker beim Schließen des alten Fensters
/// zurückkehrt und ihr Körper dabei seine Stelle in der Liste wechselt.
#[test]
fn a_selected_face_survives_the_end_of_an_edit() {
    for action in [Action::ExtrudeSketch, Action::RevolveSketch] {
        let (mut rig, want) = face_in_an_edit(|body| FeatureKind::RemoveBody { body }, true, 1);
        commands::run_action_from(rig.app.ws_mut(), action, Origin::Menu);
        let s = rig.st();
        assert!(s.edit_marker.is_none(), "{action:?}");
        assert_eq!(s.bodies.len(), 1, "B steht jetzt vorn");
        match &rig.tab().dialog {
            Some(CreateDialog::Extrude(form)) => {
                assert_eq!(form.profiles(), &ProfileInput::Faces(vec![want]));
            }
            Some(CreateDialog::Revolve(_)) => assert_eq!(action, Action::RevolveSketch),
            _ => panic!("{action:?}: kein Fenster"),
        }
    }
}

/// Gibt es die gewählte Fläche am Ende des Verlaufs nicht mehr und auch keine Skizze, sagt die
/// Statuszeile, was fehlt.
#[test]
fn a_face_lost_with_the_edit_is_named() {
    let moved = |body| {
        let (space, delta) = (Space::Component, DVec3::X * 50.0);
        FeatureKind::MoveBodies(BodyMove {
            bodies: vec![body],
            motion: Motion::Translate { space, delta },
        })
    };
    for action in [Action::ExtrudeSketch, Action::RevolveSketch] {
        for edit_plane in [true, false] {
            let (mut rig, _) = face_in_an_edit(moved, edit_plane, 0);
            commands::run_action_from(rig.app.ws_mut(), action, Origin::Menu);
            assert!(rig.tab().dialog.is_none());
            let s = rig.st();
            assert!(s.edit_marker.is_none());
            let want = Some(tr!("menu-create-need-sketch"));
            assert_eq!(s.info, want, "{action:?} {edit_plane}");
        }
    }
}

/// Kopien kommen ans Ende des Verlaufs, gleich welches Fenster gerade einen Schritt bearbeitet.
/// (Das Tastenkürzel ist dabei gesperrt; geprüft ist die Funktion selbst.)
#[test]
fn pasted_bodies_land_at_the_end_of_the_timeline() {
    let ways = setup().1.ways;
    for (_, edit) in ways.into_iter().filter(|(_, w)| matches!(w, Way::Edit(_))) {
        let (mut rig, p) = setup();
        let s = rig.st();
        let j = s.body_index(p.b);
        s.select_single_body(j);
        assert_eq!(s.copy_bodies(), 1);
        let steps = s.document.features().len();
        go(&mut rig, p.sketch, edit, 2);
        assert!(rig.st().edit_marker.is_some(), "{edit:?}");
        app::paste_bodies(rig.app.ws_mut());
        let s = rig.st();
        assert!(s.edit_marker.is_none(), "{edit:?}");
        let doc = &s.document;
        let ends = (doc.features().len(), doc.marker());
        assert_eq!(ends, (steps + 1, steps + 1), "{edit:?}");
        let last = doc.features().last().unwrap();
        assert!(matches!(last.kind, FeatureKind::CopyBodies(_)), "{edit:?}");
        assert!(s.move_dialog.is_some(), "{edit:?}");
    }
}

/// „DXF einfügen“, „SVG einfügen“ und „Leinwand“ zeichnen in dieselbe Ansicht: Ein
/// Bearbeiten-Fenster schließt sie.
#[test]
fn editing_a_step_closes_the_insert_windows() {
    let (mut rig, p) = setup();
    for (_, edit) in p.ways.iter().filter(|(_, w)| matches!(w, Way::Edit(_))) {
        for a in [Action::InsertDxf, Action::InsertSvg, Action::InsertCanvas] {
            commands::run_action_from(rig.app.ws_mut(), a, Origin::Menu);
            rig.settle(1);
            let inserting = |t: &DocTab| {
                t.dxf_dialog.is_some() || t.svg_dialog.is_some() || t.canvas_dialog.is_some()
            };
            assert!(inserting(rig.tab()), "{a:?}");
            go(&mut rig, p.sketch, *edit, 2);
            assert!(!inserting(rig.tab()), "{a:?} dann {edit:?}");
            assert_eq!(rig.open().len(), 1, "{a:?} dann {edit:?}");
            rig.tab().close_dialogs();
            rig.settle(1);
        }
    }
}

/// „Verschieben/Kopieren“ mit B wählt B in jedem Bild neu; die Schale von A darf B nicht aufnehmen.
#[test]
fn editing_a_shell_keeps_the_moved_body_out() {
    let (mut rig, p) = setup();
    let steps = rig.undo_len();
    let j = rig.st().body_index(p.b);
    assert!(j.is_some());
    rig.st().select_single_body(j);
    go(&mut rig, p.sketch, Way::New(Action::MoveCopy), 3);
    let s = rig.st();
    let mut d = s.move_dialog.take().expect("Fenster");
    assert_eq!(d.bodies(), [p.b]);
    d.set_text(s, FieldKey::X, "7");
    s.move_dialog = Some(d);
    rig.settle(1);
    assert!(rig.st().move_preview.is_some());
    go(&mut rig, p.sketch, Way::Edit(p.shell), 3);
    assert!(rig.st().move_preview.is_none());
    for _ in 0..2 {
        rig.settle(1);
        let d = rig.tab().feature_dialog.as_mut().expect("Schale");
        assert_eq!(d.shell_form_mut().unwrap().pick_count(), 1);
        assert_eq!(rig.undo_len(), steps);
    }
}
