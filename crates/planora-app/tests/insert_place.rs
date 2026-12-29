//! Ein neuer Schritt landet nie am vorübergehenden Marker einer Bearbeitung: Jeder Befehl, der
//! einen Schritt einfügt, beendet sie vorher ohne Übernehmen. Der Marker, den der Nutzer selbst
//! zurückgesetzt hat, bleibt die Stelle zum Einfügen.

mod common;

use std::sync::Arc;

use eframe::App as _;
use egui::{Pos2, Rect, vec2};
use planora_app::app::{self, PlanoraApp};
use planora_app::command_catalog::availability;
use planora_app::commands::{self, Origin};
use planora_app::create_dialog::CreateDialog;
use planora_app::face_edit_step::{self, FaceStep};
use planora_app::hole_state::HoleSpec;
use planora_app::keymap::Action;
use planora_app::state::{AppState, SketchRequest};
use planora_app::workspace::{DocTab, Workspace};
use planora_app::{browser, fonts, history_bar, theme};
use planora_exchange::ExchangeMesh;
use planora_feature::planes::{PlaneBase, PlaneDef, PlaneFeature, PointRef};
use planora_feature::ucs::UcsFeature;
use planora_feature::*;
use planora_i18n::tr;
use planora_kernel::boolean::BoolOp;
use planora_math::{DQuat, DVec2, DVec3, Tolerance};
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

    /// Öffnet das Bearbeiten von `id` wie ein Doppelklick.
    fn edit(&mut self, id: FeatureId) {
        browser::open_editor(self.st(), id);
        self.settle(2);
        let e = self.st().edit_marker.expect("Bearbeitung");
        assert_eq!(e.step, id);
    }

    fn run(&mut self, a: Action) {
        commands::run_action_from(self.app.ws_mut(), a, Origin::Menu);
    }

    fn undo_len(&mut self) -> usize {
        self.tab().history().undo_len()
    }

    /// Ist noch ein Fenster offen, das einen alten Schritt bearbeitet?
    fn edits(&mut self) -> bool {
        let t = self.tab();
        t.feature_dialog.is_some()
            || t.construct_dialog
                .as_ref()
                .is_some_and(|d| d.editing().is_some())
            || t.ucs_dialog.as_ref().is_some_and(|d| d.editing().is_some())
            || t.canvas_dialog.as_ref().is_some_and(|d| d.edit.is_some())
            || t.state.editing_body_step().is_some()
    }
}

/// Quader A, B, C, D, Kopien von B und C (ein Schritt), danach je ein Schritt zum Bearbeiten und
/// am Ende eine Verschiebung von B.
struct Doc {
    rig: Rig,
    a: BodyRef,
    /// Körper B am Ende des Verlaufs.
    b_end: BodyRef,
    /// B vor seinem Verschieben.
    b: BodyRef,
    d: BodyRef,
    copy: BodyRef,
    sketch: FeatureId,
    plane: FeatureId,
    edits: Vec<FeatureId>,
}

fn by_z(body: BodyRef) -> FeatureKind {
    let (space, delta) = (Space::Component, DVec3::Z * 50.0);
    FeatureKind::MoveBodies(BodyMove {
        bodies: vec![body],
        motion: Motion::Translate { space, delta },
    })
}

fn block(s: &mut AppState, name: &str, x: f64) -> BodyRef {
    let kind = FeatureKind::Box {
        size: DVec3::splat(20.0),
        origin: DVec3::new(x, 0.0, 0.0),
    };
    let feature = s.document.add_feature(name, kind).unwrap();
    BodyRef { feature, index: 0 }
}

fn plane() -> FeatureKind {
    FeatureKind::Plane(PlaneFeature::new(PlaneDef::Offset {
        base: PlaneBase::Standard(StandardPlane::XY),
        distance: 10.0,
        to: None,
    }))
}

fn add_step(s: &mut AppState, name: &str, kind: FeatureKind) -> FeatureId {
    s.document.add_feature(name, kind).unwrap()
}

/// Die Oberseite von `body` als Auswahl.
fn top_of(s: &AppState, body: BodyRef) -> FacePick {
    let solid = s.document.body(body).unwrap();
    let is_top = |f: &planora_kernel::Face| f.tag.as_ref().is_some_and(|t| t.role == "Deckel");
    let (id, _) = solid.faces.iter().find(|(_, f)| is_top(f)).unwrap();
    let faces = vec![FaceRef::from_face(solid, id, &Tolerance::default()).unwrap()];
    FacePick { body, faces }
}

fn face_step(kind: FeatureKind) -> FaceStep {
    FaceStep {
        repicked: Vec::new(),
        kind,
        formulas: Formulas::default(),
        existing: None,
    }
}

fn doc() -> Doc {
    let mut w = Workspace::new(None, Config::default());
    let s = &mut w.active_tab_mut().state;
    let [a, b, c, d, e] = [
        ("A", 0.0),
        ("B", 100.0),
        ("C", 200.0),
        ("D", 210.0),
        ("E", 300.0),
    ]
    .map(|(n, x)| block(s, n, x));
    let copies = s.document.add_body_copy("Kopien", &[b, c]).unwrap();
    let sketch = s
        .add_sketch(SketchPlane::Standard(StandardPlane::XY))
        .unwrap();
    s.open_sketch(sketch).unwrap();
    let (_, sk) = s.session_sketch_mut().unwrap();
    sk.add_rectangle(DVec2::new(10.0, 100.0), DVec2::new(20.0, 110.0))
        .unwrap();
    s.close_sketch();
    let extrude = s.extrude_sketch(sketch, 0, 5.0).unwrap();
    let mut add = |name: &str, kind| s.document.add_feature(name, kind).unwrap();
    let moved = add("Verschieben 1", by_z(a));
    let of_a = BodyRef {
        feature: moved,
        index: 0,
    };
    let scale = add(
        "Maßstab 1",
        FeatureKind::ScaleBodies(BodyScale {
            bodies: vec![of_a],
            point: PointRef::Origin,
            factors: ScaleFactors::Uniform(2.0),
        }),
    );
    let of_a = BodyRef {
        feature: scale,
        index: 0,
    };
    let shell = add(
        "Schale 1",
        FeatureKind::Shell(ShellSpec {
            targets: vec![ShellTarget {
                body: of_a,
                faces: vec![],
            }],
            tangent_chain: true,
            kind: ShellKind::Sharp,
            direction: ShellDirection::Inside,
            inside: 2.0,
            outside: 0.0,
        }),
    );
    let plane = add("Ebene 1", plane());
    let ucs = FeatureKind::Ucs(UcsFeature::new(SnapRef::Point(PointRef::Origin)));
    let ucs = add("BKS 1", ucs);
    let offset = FeatureKind::OffsetFaces(OffsetFacesSpec {
        picks: vec![top_of(s, e)],
        distance: 5.0,
    });
    let offset = add_step(s, "Fläche versetzen 1", offset);
    let of_e = BodyRef {
        feature: offset,
        index: 0,
    };
    let replace = FeatureKind::ReplaceFaces(ReplaceFacesSpec {
        picks: vec![top_of(s, of_e)],
        tangent_chain: false,
        target: ReplaceWith::Plane(PlaneBase::Plane(plane)),
    });
    let replace = add_step(s, "Fläche ersetzen 1", replace);
    let mut add = |name: &str, kind| s.document.add_feature(name, kind).unwrap();
    let last = add("Verschieben 2", by_z(b));
    for f in s.document.features() {
        assert_eq!(f.status, FeatureStatus::Ok, "{}", f.name);
    }
    s.refresh();
    s.set_selection(None);
    s.selected_body = None;
    w.observe_history(false);
    Doc {
        rig: Rig::new(w),
        a,
        b_end: BodyRef {
            feature: last,
            index: 0,
        },
        b,
        d,
        copy: BodyRef {
            feature: copies,
            index: 0,
        },
        sketch,
        plane,
        edits: vec![extrude, moved, scale, shell, plane, ucs, offset, replace],
    }
}

fn tetra() -> Arc<ExchangeMesh> {
    Arc::new(ExchangeMesh {
        positions: vec![
            [0.0, 0.0, 0.0],
            [10.0, 0.0, 0.0],
            [0.0, 10.0, 0.0],
            [0.0, 0.0, 10.0],
        ],
        indices: vec![0, 2, 1, 0, 1, 3, 0, 3, 2, 1, 2, 3],
    })
}

/// Öffnet jede Bearbeitung, führt `command` aus und prüft: ein Schritt am Ende, die Bearbeitung
/// ist fort, alles andere unverändert, ein Rückgängig-Schritt.
#[track_caller]
fn lands_at_the_end(what: &str, command: impl Fn(&mut Doc)) {
    for i in 0..doc().edits.len() {
        let mut d = doc();
        let id = d.edits[i];
        let before = d.rig.st().document.features().to_vec();
        let undo = d.rig.undo_len();
        d.rig.edit(id);
        command(&mut d);
        d.rig.settle(2);
        let edited = before.iter().find(|f| f.id == id).unwrap();
        let at = format!("{what} beim Bearbeiten von {}", edited.name);
        assert!(d.rig.st().edit_marker.is_none(), "{at}");
        assert!(!d.rig.edits(), "{at}: Fenster offen");
        let s = d.rig.st();
        let doc = &s.document;
        assert_eq!(
            doc.features().len(),
            before.len() + 1,
            "{at}: {:?}",
            s.message
        );
        assert_eq!(doc.marker(), before.len() + 1, "{at}");
        for (old, new) in before.iter().zip(doc.features()) {
            assert_eq!((old.id, &old.kind), (new.id, &new.kind), "{at}");
            assert_eq!(new.status, FeatureStatus::Ok, "{at}: {}", new.name);
        }
        assert_eq!(doc.features()[before.len()].status, FeatureStatus::Ok);
        assert_eq!(d.rig.undo_len(), undo + 1, "{at}");
        d.rig.run(Action::Undo);
        let ids: Vec<_> = d
            .rig
            .st()
            .document
            .features()
            .iter()
            .map(|f| f.id)
            .collect();
        assert!(ids.iter().eq(before.iter().map(|f| &f.id)), "{at}");
    }
}

#[test]
fn combine_lands_at_the_end() {
    for a in [Action::BooleanSubtract, Action::BooleanUnion] {
        lands_at_the_end("Kombinieren", |d| {
            d.rig.run(a);
            d.rig.settle(1);
            assert!(!d.rig.edits());
            // C und D überlappen; keine Bearbeitung ändert ihre Stelle im Verlauf.
            let c = BodyRef {
                feature: FeatureId(d.d.feature.0 - 1),
                index: 0,
            };
            let Some(CreateDialog::Combine(mut w)) = d.rig.tab().dialog.take() else {
                panic!("Fenster")
            };
            let s = d.rig.st();
            w.click_body(s, s.body_index(c).unwrap());
            w.click_body(s, s.body_index(d.d).unwrap());
            assert!(face_edit_step::run(&mut *w, s), "{:?}", w.error());
        });
    }
}

#[test]
fn primitives_land_at_the_end() {
    for a in [
        Action::CreateBox,
        Action::CreateCylinder,
        Action::CreateSphere,
        Action::CreateCone,
    ] {
        lands_at_the_end("Grundkörper", |d| {
            d.rig.run(a);
            d.rig.settle(1);
            assert!(
                !d.rig.edits(),
                "beide Fenster offen: ein Enter gälte beiden"
            );
            let w = d.rig.tab().dialog.take().expect("Fenster");
            assert!(w.create(d.rig.st()));
        });
    }
}

/// Der Baum nennt Stellen in der Körperliste; am Ende des Verlaufs heißt B anders.
#[test]
fn remove_in_the_tree_lands_at_the_end() {
    lands_at_the_end("Entfernen", |d| {
        let j = d.rig.st().body_index(d.b).unwrap();
        browser::remove_rows(d.rig.st(), vec![j]);
        let last = d.rig.st().document.features().last().unwrap();
        assert_eq!(last.kind, FeatureKind::RemoveBody { body: d.b_end });
    });
}

#[test]
fn deleting_one_copy_lands_at_the_end() {
    for keys in [true, false] {
        lands_at_the_end("Löschen", |d| {
            let j = d.rig.st().body_index(d.copy);
            assert!(j.is_some());
            if keys {
                // Wie ein Klick auf den Körper: Der bearbeitete Schritt ist nicht mehr gewählt.
                d.rig.st().selected_feature = None;
                d.rig.st().select_single_body(j);
                d.rig.run(Action::DeleteSelection);
            } else {
                browser::request_delete_bodies(d.rig.st(), &[d.copy]);
            }
        });
    }
}

/// Die übrigen Wege, die keinen Umweg über ein Fenster nehmen oder deren Fenster schon offen war.
#[test]
fn direct_inserts_land_at_the_end() {
    type Way = fn(&mut Doc);
    let ways: [(&str, Way); 10] = [
        ("Bohrung", |d| {
            let plane = PlaneBase::Face(top_of(d.rig.st(), d.d).faces.remove(0));
            let feature = HoleFeature {
                placement: HolePlacement::AtPoint {
                    plane,
                    point: HolePoint::Free(DVec2::ZERO),
                    edges: vec![],
                },
                shape: HoleShape::Simple,
                tap: HoleTap::None,
                diameter: 4.0,
                tip_angle: None,
                extent: HoleExtent::Distance(3.0),
                flip: false,
                participants: Participants::Auto,
                kept: Vec::new(),
            };
            let formulas = Formulas::new();
            let spec = HoleSpec { feature, formulas };
            d.rig.st().create_hole(spec).unwrap();
        }),
        ("Netz", |d| {
            d.rig.st().import_mesh("", tetra(), 1.0).unwrap();
        }),
        ("Ebene", |d| {
            let FeatureKind::Plane(p) = plane() else {
                unreachable!()
            };
            d.rig.st().add_plane(p.def).unwrap();
        }),
        ("Skizze", |d| {
            let xy = SketchPlane::Standard(StandardPlane::XY);
            d.rig.st().add_sketch(xy).unwrap();
        }),
        ("Kugel", |d| {
            d.rig.st().create_sphere(5.0).unwrap();
        }),
        ("Eigenschaften, Lage", |d| {
            let j = d.rig.st().body_index(d.d).unwrap();
            d.rig.st().move_body(j, DVec3::Y * 90.0).unwrap();
        }),
        ("Kopieren", |d| {
            let s = d.rig.st();
            let j = s.body_index(d.d);
            s.select_single_body(j);
            s.copy_bodies();
            s.paste_bodies().unwrap();
        }),
        ("Fläche versetzen", |d| {
            let picks = vec![top_of(d.rig.st(), d.d)];
            let distance = 3.0;
            let kind = FeatureKind::OffsetFaces(OffsetFacesSpec { picks, distance });
            d.rig.st().add_face_step(face_step(kind)).unwrap();
        }),
        ("Fläche ersetzen", |d| {
            let kind = FeatureKind::ReplaceFaces(ReplaceFacesSpec {
                picks: vec![top_of(d.rig.st(), d.d)],
                tangent_chain: false,
                target: ReplaceWith::Plane(PlaneBase::Plane(d.plane)),
            });
            d.rig.st().add_face_step(face_step(kind)).unwrap();
        }),
        ("Kombinieren", |d| {
            let s = d.rig.st();
            let (j, k) = (s.body_index(d.d).unwrap(), s.body_index(d.d).unwrap() - 1);
            s.add_boolean(j, k, BoolOp::Difference).unwrap();
        }),
    ];
    for (name, way) in ways {
        lands_at_the_end(name, way);
    }
}

/// Jeder Befehl mit eigenem Fenster beendet die Bearbeitung, bevor es sich öffnet.
#[test]
fn every_inserting_window_ends_the_edit() {
    let end = doc().rig.st().document.marker();
    for a in [
        Action::Fillet,
        Action::Chamfer,
        Action::Shell,
        Action::PressPull,
        Action::OffsetFace,
        Action::ReplaceFace,
        Action::ExtrudeSketch,
        Action::RevolveSketch,
        Action::Hole,
        Action::MoveCopy,
        Action::Align,
        Action::Scale,
        Action::PlaneOffset,
        Action::AxisEdge,
        Action::PointAtPoint,
        Action::Ucs,
        Action::CreateSketch,
        Action::ImportMesh,
        Action::ImportStep,
        Action::InsertDxf,
        Action::InsertSvg,
        Action::InsertCanvas,
        Action::BooleanIntersect,
        Action::CreateBox,
    ] {
        let mut d = doc();
        for id in d.edits.clone() {
            d.rig.edit(id);
            d.rig.st().selected_feature = Some(d.sketch);
            d.rig.run(a);
            let s = d.rig.st();
            assert!(s.edit_marker.is_none(), "{a:?} bei {id:?}");
            assert_eq!(s.document.marker(), end, "{a:?} bei {id:?}");
            assert!(!d.rig.edits(), "{a:?} bei {id:?}");
            d.rig.tab().close_dialogs();
            d.rig.settle(1);
        }
    }
}

/// „Drücken/Ziehen“ in jeder Form: Fläche, Kante, Skizze, nichts gewählt und ein Profil, das im
/// Fragefenster angeklickt wurde.
#[test]
fn press_pull_ends_the_edit_in_every_form() {
    let end = doc().rig.st().document.marker();
    for form in ["Fläche", "Kante", "Skizze", "nichts", "Profil"] {
        let mut d = doc();
        for id in d.edits.clone() {
            d.rig.edit(id);
            let (sketch, b) = (d.sketch, d.b);
            let s = d.rig.st();
            let body = s.body_index(b).unwrap();
            let solid = &s.bodies[body].solid;
            let face = solid.faces.iter().next().unwrap().0;
            let edge = solid.edges.iter().next().unwrap().0;
            let pick = match form {
                "Fläche" => Some(Pick::Face(planora_render::FaceRef { body, face })),
                "Kante" => Some(Pick::Edge(planora_render::EdgeRef { body, edge })),
                _ => None,
            };
            s.set_selection(pick);
            s.selected_body = None;
            s.selected_feature = (form == "Skizze").then_some(sketch);
            s.press_pull_profile =
                (form == "Profil").then_some(planora_app::state::ProfileHover { sketch, index: 0 });
            d.rig.run(Action::PressPull);
            let t = d.rig.tab();
            let at = format!("{form} bei {id:?}");
            let right = match form {
                "Fläche" => matches!(t.dialog, Some(CreateDialog::OffsetFace(_))),
                "Kante" => t.blend_dialog.is_some(),
                "nichts" => matches!(t.dialog, Some(CreateDialog::PressPull)),
                _ => matches!(t.dialog, Some(CreateDialog::Extrude(_))),
            };
            assert!(right, "{at}: Fenster");
            assert!(t.state.edit_marker.is_none(), "{at}");
            assert_eq!(t.state.document.marker(), end, "{at}");
            assert!(!d.rig.edits(), "{at}");
            let t = d.rig.tab();
            t.close_blend_dialog();
            t.close_dialogs();
            d.rig.settle(1);
        }
    }
}

/// Umgekehrt: Ein offenes Fenster zum Anlegen schließt, wenn eine Bearbeitung beginnt.
#[test]
fn an_edit_closes_the_window_for_a_new_step() {
    for a in [
        Action::BooleanUnion,
        Action::CreateBox,
        Action::ImportMesh,
        Action::ImportStep,
        Action::Fillet,
    ] {
        let mut d = doc();
        for id in d.edits.clone() {
            d.rig.run(a);
            d.rig.settle(1);
            let open = |t: &DocTab| {
                t.dialog.is_some()
                    || t.import_dialog.is_some()
                    || t.step_import_dialog.is_some()
                    || t.blend_dialog.is_some()
            };
            assert!(open(d.rig.tab()), "{a:?}");
            d.rig.edit(id);
            assert!(!open(d.rig.tab()), "{a:?} dann {id:?}");
            d.rig.tab().close_dialogs();
            d.rig.settle(1);
        }
    }
}

/// „Letzten Befehl wiederholen“ geht denselben Weg wie der Befehl selbst.
#[test]
fn repeating_the_last_command_ends_the_edit() {
    let mut d = doc();
    d.rig.run(Action::CreateBox);
    d.rig.settle(1);
    let w = d.rig.tab().dialog.take().unwrap();
    w.create(d.rig.st());
    d.rig.settle(2);
    assert_eq!(
        d.rig.app.ws_mut().last_command.last(),
        Some(Action::CreateBox)
    );
    d.rig.edit(d.edits[1]);
    d.rig.run(Action::RepeatLast);
    assert!(d.rig.st().edit_marker.is_none());
    assert!(!d.rig.edits());
}

/// Kontextmenü einer Skizze im Baum: das Fenster kommt im nächsten Bild.
#[test]
fn a_sketch_request_ends_the_edit() {
    let mut d = doc();
    for id in d.edits.clone() {
        d.rig.edit(id);
        d.rig
            .st()
            .request_sketch_dialog(SketchRequest::Extrude(d.sketch));
        d.rig.settle(1);
        assert!(d.rig.st().edit_marker.is_none(), "{id:?}");
        assert!(!d.rig.edits());
        assert!(d.rig.tab().dialog.is_some());
        d.rig.tab().close_dialogs();
        d.rig.settle(1);
    }
}

/// Die gewählten Körper gehen mit; einen, den es am Ende nicht mehr gibt, nennt die Statuszeile.
#[test]
fn chosen_bodies_follow_and_a_lost_one_is_named() {
    let mut w = Workspace::new(None, Config::default());
    let s = &mut w.active_tab_mut().state;
    let [a, b] = [("KoerperA", 0.0), ("KoerperB", 100.0)].map(|(n, x)| block(s, n, x));
    let plane = s.document.add_feature("Ebene 1", plane()).unwrap();
    let kind = FeatureKind::RemoveBody { body: a };
    s.document.add_feature("Weg", kind).unwrap();
    let moved = s.document.add_feature("Verschieben 1", by_z(b)).unwrap();
    s.refresh();
    w.observe_history(false);
    let steps = 5;
    let gone = tr!("edit-left-bodies-gone", names = "KoerperA");
    let end = BodyRef {
        feature: moved,
        index: 0,
    };
    let mut rig = Rig::new(w);

    rig.edit(plane);
    rig.st().set_body_selection(vec![0, 1]);
    rig.run(Action::MoveCopy);
    let s = rig.st();
    assert_eq!(s.move_dialog.as_ref().unwrap().bodies(), [end]);
    assert_eq!(s.info, Some(gone.clone()));
    rig.tab().close_dialogs();
    rig.settle(1);

    // Bleibt nichts zu tun, steht der Grund da und kein Schritt entsteht.
    for tree in [true, false] {
        rig.edit(plane);
        let s = rig.st();
        s.info = None;
        if tree {
            browser::remove_rows(s, vec![0]);
        } else {
            s.set_body_selection(vec![0]);
            rig.run(Action::RemoveBody);
        }
        let s = rig.st();
        assert_eq!(s.document.features().len(), steps, "Baum {tree}");
        assert_eq!(s.info, Some(gone.clone()), "Baum {tree}");
        assert!(s.edit_marker.is_none());
        rig.settle(1);
    }

    // Von zweien geht noch einer; der Hinweis zum anderen überlebt den Schritt.
    rig.edit(plane);
    browser::remove_rows(rig.st(), vec![0, 1]);
    rig.settle(2);
    let s = rig.st();
    let last = s.document.features().last().unwrap();
    assert_eq!(last.kind, FeatureKind::RemoveBody { body: end });
    assert_eq!(s.info, Some(gone));
}

/// Hat der Nutzer den Marker selbst zurückgesetzt, fügt ein Befehl dort ein, auch nach einer
/// abgebrochenen Bearbeitung.
#[test]
fn a_marker_set_by_hand_stays_the_place_to_insert() {
    for edit in [false, true] {
        let mut d = doc();
        history_bar::move_marker(d.rig.st(), 8).unwrap();
        d.rig.settle(1);
        if edit {
            d.rig.edit(d.edits[1]);
        }
        d.rig.run(Action::CreateBox);
        d.rig.settle(1);
        let w = d.rig.tab().dialog.take().unwrap();
        w.create(d.rig.st());
        let doc = &d.rig.st().document;
        assert_eq!(doc.marker(), 9, "{edit}");
        assert!(matches!(doc.features()[8].kind, FeatureKind::Box { .. }));

        let j = d.rig.st().body_index(d.d).unwrap();
        browser::remove_rows(d.rig.st(), vec![j]);
        let doc = &d.rig.st().document;
        assert_eq!(doc.marker(), 10, "{edit}");
        let kind = FeatureKind::RemoveBody { body: d.d };
        assert_eq!(doc.features()[9].kind, kind);
    }
}

/// Eine bearbeitete Skizze wird wie bisher fertig gestellt, dann kommt der Schritt ans Ende.
#[test]
fn a_command_while_a_sketch_is_edited_lands_at_the_end() {
    let mut d = doc();
    let n = d.rig.st().document.features().len();
    let sketch = d.sketch;
    browser::open_editor(d.rig.st(), sketch);
    assert!(d.rig.st().edit_marker.is_some());
    d.rig.run(Action::CreateBox);
    assert!(d.rig.st().edit_marker.is_none());
    let w = d.rig.tab().dialog.take().unwrap();
    w.create(d.rig.st());
    let doc = &d.rig.st().document;
    assert!(matches!(doc.features()[n].kind, FeatureKind::Box { .. }));
}

/// Ein Netz aus einem Plug-in, darauf ein Quader; der Plug-in-Körper wird bearbeitet.
fn plugin_edit() -> (Workspace, BodyRef) {
    let mut w = Workspace::new(None, Config::default());
    let s = &mut w.active_tab_mut().state;
    let a = block(s, "A", 0.0);
    s.document.add_body_copy("Kopien", &[a, a]).unwrap();
    let id = FeatureId(s.document.next_id());
    let body = NewPluginBody {
        recipe: NewRecipe::Mesh {
            mesh: tetra(),
            rotation: DQuat::IDENTITY,
            offset: DVec3::ZERO,
        },
        color: None,
        folder: None,
        note: None,
        params: b"x".to_vec().into(),
        probe: None,
    };
    let name = "Netz".to_string();
    let ops = vec![PluginBodyOp::Insert { id, name, body }];
    s.document
        .apply_plugin_bodies("planora.test", "Test", ops)
        .unwrap();
    s.document.add_feature("Ebene 1", plane()).unwrap();
    s.refresh();
    s.select_single_body(Some(0));
    assert_eq!(s.copy_bodies(), 1);
    w.observe_history(false);
    let s = &mut w.active_tab_mut().state;
    browser::open_editor(s, id);
    assert!(s.edit_marker.is_some());
    (w, a)
}

/// Solange ein Plug-in-Körper bearbeitet wird, fügt kein eigener Befehl etwas ein: Katalog
/// (Menüs, Befehlsbox), Tasten, Einfügen und Baum nennen den Grund.
#[test]
fn inserting_commands_wait_for_a_plugin_edit() {
    let why = tr!("plugin-doc-editing");
    let (mut w, a) = plugin_edit();
    let steps = w.active_tab().state.document.features().len();
    let marker = w.active_tab().state.document.marker();
    let actions = [
        Action::BooleanUnion,
        Action::CreateBox,
        Action::CreateCylinder,
        Action::CreateSphere,
        Action::CreateCone,
        Action::Fillet,
        Action::Chamfer,
        Action::Shell,
        Action::PressPull,
        Action::OffsetFace,
        Action::ReplaceFace,
        Action::ExtrudeSketch,
        Action::RevolveSketch,
        Action::Hole,
        Action::MoveCopy,
        Action::Align,
        Action::Scale,
        Action::BodyPaste,
        Action::RemoveBody,
        Action::PlaneOffset,
        Action::AxisEdge,
        Action::PointAtPoint,
        Action::Ucs,
        Action::CreateSketch,
        Action::ImportMesh,
        Action::ImportStep,
        Action::InsertDxf,
        Action::InsertSvg,
        Action::InsertCanvas,
    ];
    for x in actions {
        assert_eq!(availability(&w, x), Err(why.clone()), "{x:?}");
        for origin in [Origin::Key, Origin::Menu] {
            let s = &mut w.active_tab_mut().state;
            s.select_single_body(Some(0));
            s.info = None;
            commands::run_action_from(&mut w, x, origin);
            let tab = w.active_tab();
            assert!(!tab.dialog_open(), "{x:?}");
            assert!(tab.state.pending_pick.is_none(), "{x:?}");
            assert_eq!(tab.state.info, Some(why.clone()), "{x:?}");
        }
    }
    // Kopieren fügt nichts ein.
    assert_eq!(availability(&w, Action::BodyCopy), Ok(()));
    app::paste_bodies(&mut w);
    let s = &mut w.active_tab_mut().state;
    assert_eq!(s.message.take(), Some(why.clone()));
    browser::remove_rows(s, vec![0]);
    assert_eq!(s.message.take(), Some(why.clone()));
    let copy = BodyRef {
        feature: FeatureId(a.feature.0 + 1),
        index: 0,
    };
    browser::request_delete_bodies(s, &[copy]);
    assert_eq!(s.message.take(), Some(why.clone()));
    assert!(s.create_box(DVec3::splat(5.0)).is_err());
    assert_eq!(s.document.features().len(), steps);
    assert_eq!(s.document.marker(), marker);
    assert!(s.edit_marker.is_some(), "die Bearbeitung läuft weiter");
}

/// Eine gewählte Fläche bleibt für „Skizze erstellen“, auch wenn ihr Körper dabei die Stelle in
/// der Liste wechselt.
#[test]
fn a_face_stays_chosen_for_a_new_sketch() {
    let mut d = doc();
    d.rig.edit(d.edits[1]);
    let s = d.rig.st();
    let body = s.body_index(d.d).unwrap();
    let solid = s.bodies[body].solid.clone();
    let (face, _) = solid.faces.iter().next().unwrap();
    let want = FaceRef::from_face(&solid, face, &Tolerance::default()).unwrap();
    s.set_selection(Some(Pick::Face(planora_render::FaceRef { body, face })));
    d.rig.run(Action::CreateSketch);
    let doc = &d.rig.st().document;
    match &doc.features().last().unwrap().kind {
        FeatureKind::Sketch(f) => assert_eq!(f.plane, SketchPlane::OnFace(want)),
        k => panic!("{k:?}"),
    }
    assert_eq!(doc.marker(), doc.features().len());
    let _ = d.a;
}

/// Wie ein späterer Schritt zur Bearbeitung steht: Er wirkt, ist unterdrückt oder liegt hinter
/// einem Marker, den der Nutzer selbst gesetzt hat.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Later {
    Active,
    Suppressed,
    Behind,
}

/// Was nach dem bearbeiteten Schritt noch mit A und B geschieht.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Chain {
    /// „A minus B“ und „A plus B“.
    Boolean(BoolOp),
    /// „Verschieben“ von B.
    Move,
    /// „Verschieben“ von A und B in einem Schritt.
    MoveBoth,
    /// B verschoben, dann Ziel von „B minus A“; das Ergebnis wieder verschoben. Der letzte
    /// Schritt steht wie in [`Later`].
    MovedTargetMoved,
    /// Wie eben, aber der mittlere Schritt („B minus A“) steht wie in [`Later`].
    MovedTarget,
}

const CHAINS: [Chain; 6] = [
    Chain::Boolean(BoolOp::Difference),
    Chain::Boolean(BoolOp::Union),
    Chain::Move,
    Chain::MoveBoth,
    Chain::MovedTargetMoved,
    Chain::MovedTarget,
];

/// A und B überlappen, dann „Ebene 1“, dann die Schritte aus `chain`. Dazu, was am Ende des
/// Verlaufs aus A und aus B geworden ist.
struct Mapped {
    rig: Rig,
    a: BodyRef,
    b: BodyRef,
    plane: FeatureId,
    end_a: Option<BodyRef>,
    end_b: Option<BodyRef>,
}

fn mapped(chain: Chain, later: Later) -> Mapped {
    let mut w = Workspace::new(None, Config::default());
    let s = &mut w.active_tab_mut().state;
    let [a, b] = [("KoerperA", 0.0), ("KoerperB", 10.0)].map(|(n, x)| block(s, n, x));
    let plane = s.document.add_feature("Ebene 1", plane()).unwrap();
    let mut add = |name: &str, kind: FeatureKind| BodyRef {
        feature: s.document.add_feature(name, kind).unwrap(),
        index: 0,
    };
    let cut = |op, target, tool| FeatureKind::Boolean { op, target, tool };
    let on = later == Later::Active;
    // Der Schritt, den `later` betrifft, und A und B danach.
    let (step, end_a, end_b) = match chain {
        Chain::Boolean(op) => {
            let r = add("Kombinieren", cut(op, a, b));
            if on {
                (r, Some(r), None)
            } else {
                (r, Some(a), Some(b))
            }
        }
        Chain::Move => {
            let r = add("Verschieben 1", by_z(b));
            (r, Some(a), Some(if on { r } else { b }))
        }
        Chain::MoveBoth => {
            let (space, delta) = (Space::Component, DVec3::Z * 50.0);
            let kind = FeatureKind::MoveBodies(BodyMove {
                bodies: vec![a, b],
                motion: Motion::Translate { space, delta },
            });
            let r = add("Verschieben 1", kind);
            let second = BodyRef { index: 1, ..r };
            if on {
                (r, Some(r), Some(second))
            } else {
                (r, Some(a), Some(b))
            }
        }
        Chain::MovedTargetMoved | Chain::MovedTarget => {
            let kind = FeatureKind::MoveBodies(BodyMove {
                bodies: vec![b],
                motion: Motion::Translate {
                    space: Space::Component,
                    delta: DVec3::Z * 5.0,
                },
            });
            let m = add("Verschieben 1", kind);
            let r = add("Kombinieren", cut(BoolOp::Difference, m, a));
            if chain == Chain::MovedTarget {
                if on {
                    (r, None, Some(r))
                } else {
                    (r, Some(a), Some(m))
                }
            } else {
                let n = add("Verschieben 2", by_z(r));
                (n, None, Some(if on { n } else { r }))
            }
        }
    };
    s.refresh();
    match later {
        Later::Active => {}
        Later::Suppressed => browser::set_suppressed_many(s, &[step.feature], true).unwrap(),
        Later::Behind => {
            let at = s.document.index_of(step.feature).unwrap();
            history_bar::move_marker(s, at).unwrap();
        }
    }
    w.observe_history(false);
    let mut rig = Rig::new(w);
    for r in [end_a, end_b].into_iter().flatten() {
        assert!(
            rig.st().body_index(r).is_some(),
            "{chain:?} {later:?}: {r:?}"
        );
    }
    let shown = [end_a, end_b].into_iter().flatten().count();
    assert_eq!(rig.st().bodies.len(), shown, "{chain:?} {later:?}");
    Mapped {
        rig,
        a,
        b,
        plane,
        end_a,
        end_b,
    }
}

/// Alles, woran sich die Wirkung eines Befehls zeigt: Verlauf, Marker, Rückfrage, Fenster.
fn effect(rig: &mut Rig) -> String {
    let undo = rig.undo_len();
    let t = rig.tab();
    let s = &t.state;
    let steps: Vec<String> = s
        .document
        .features()
        .iter()
        .map(|f| format!("{:?} {} {} {:?}", f.id, f.name, f.suppressed, f.kind))
        .collect();
    format!(
        "{steps:#?}\nMarker {}, Rückgängig {undo}, Rückfrage {:?}\nVerschieben {:?}\n\
         Ausrichten {:?}\nMaßstab {:?}\nKombinieren {:?}",
        s.document.marker(),
        s.pending_delete,
        s.move_dialog.as_ref().map(|d| d.bodies().to_vec()),
        s.align_dialog.as_ref().map(|d| d.bodies().to_vec()),
        s.scale_dialog.as_ref().map(|d| d.bodies().to_vec()),
        match t.dialog.as_ref() {
            Some(CreateDialog::Combine(d)) => Some((d.target(), d.tools().to_vec())),
            _ => None,
        },
    )
}

/// Ein Befehl auf A oder B während der Bearbeitung von „Ebene 1“ tut dasselbe wie nach ihr auf
/// den Körper, der aus A oder B geworden ist. Gibt es ihn nicht mehr, bleibt alles, wie es war,
/// und der Hinweis nennt ihn.
#[track_caller]
fn acts_like_at_the_end(what: &str, command: impl Fn(&mut Rig, BodyRef)) {
    for chain in CHAINS {
        for later in [Later::Active, Later::Suppressed, Later::Behind] {
            for first in [true, false] {
                let name = if first { "KoerperA" } else { "KoerperB" };
                let case = format!("{what} {name}, {chain:?} {later:?}");
                let mut there = mapped(chain, later);
                let end = if first { there.end_a } else { there.end_b };
                if let Some(end) = end {
                    command(&mut there.rig, end);
                }
                there.rig.settle(2);

                let mut m = mapped(chain, later);
                m.rig.edit(m.plane);
                let body = if first { m.a } else { m.b };
                m.rig.st().info = None;
                command(&mut m.rig, body);
                assert!(m.rig.st().edit_marker.is_none(), "{case}");
                let gone = tr!("edit-left-bodies-gone", names = name);
                let named = m.rig.st().info == Some(gone);
                assert_eq!(named, end.is_none(), "{case}: {:?}", m.rig.st().info);
                m.rig.settle(2);
                assert_eq!(effect(&mut m.rig), effect(&mut there.rig), "{case}");
            }
        }
    }
}

#[test]
fn remove_acts_on_what_the_body_became() {
    acts_like_at_the_end("Entfernen", |rig, body| {
        let j = rig.st().body_index(body).unwrap();
        browser::remove_rows(rig.st(), vec![j]);
    });
}

#[test]
fn delete_acts_on_what_the_body_became() {
    acts_like_at_the_end("Löschen", |rig, body| {
        browser::request_delete_bodies(rig.st(), &[body]);
    });
    acts_like_at_the_end("Entf", |rig, body| {
        let j = rig.st().body_index(body);
        rig.st().selected_feature = None;
        rig.st().select_single_body(j);
        rig.run(Action::DeleteSelection);
    });
}

#[test]
fn the_position_field_acts_on_what_the_body_became() {
    acts_like_at_the_end("Position", |rig, body| {
        let j = rig.st().body_index(body).unwrap();
        let _ = rig.st().move_body(j, DVec3::X * 3.0);
    });
}

#[test]
fn windows_start_with_what_the_bodies_became() {
    for a in [
        Action::MoveCopy,
        Action::Align,
        Action::Scale,
        Action::BooleanSubtract,
    ] {
        for chain in CHAINS {
            for later in [Later::Active, Later::Suppressed, Later::Behind] {
                let case = format!("{a:?}, {chain:?} {later:?}");
                let choose = |rig: &mut Rig, bodies: &[Option<BodyRef>]| {
                    let s = rig.st();
                    let at = bodies.iter().flatten();
                    let at = at.map(|r| s.body_index(*r).unwrap()).collect();
                    s.selected_feature = None;
                    s.set_body_selection(at);
                    rig.run(a);
                };
                let mut there = mapped(chain, later);
                let ends = [there.end_a, there.end_b];
                choose(&mut there.rig, &ends);

                let mut m = mapped(chain, later);
                m.rig.edit(m.plane);
                choose(&mut m.rig, &[Some(m.a), Some(m.b)]);
                assert!(m.rig.st().edit_marker.is_none(), "{case}");
                assert_eq!(effect(&mut m.rig), effect(&mut there.rig), "{case}");
            }
        }
    }
}

/// „Einfügen“ findet einen kopierten Körper auch dann, wenn ihn nur ein Schritt verbraucht, der
/// nicht wirkt.
#[test]
fn paste_finds_a_body_whose_consumer_has_no_effect() {
    for chain in CHAINS {
        for later in [Later::Active, Later::Suppressed, Later::Behind] {
            for first in [true, false] {
                let case = format!("{chain:?} {later:?}, A: {first}");
                let mut m = mapped(chain, later);
                let (body, end) = if first {
                    (m.a, m.end_a)
                } else {
                    (m.b, m.end_b)
                };
                m.rig.edit(m.plane);
                let s = m.rig.st();
                let steps = s.document.features().len();
                let j = s.body_index(body).unwrap();
                s.set_body_selection(vec![j]);
                assert_eq!(s.copy_bodies(), 1);
                let pasted = s.paste_bodies().unwrap();
                assert_eq!(pasted.len(), usize::from(end.is_some()), "{case}");
                let doc = &s.document;
                assert_eq!(doc.features().len(), steps + pasted.len(), "{case}");
                if let (Some(p), Some(end)) = (pasted.first(), end) {
                    let kind = &doc.feature(p.feature).unwrap().kind;
                    let FeatureKind::CopyBodies(c) = kind else {
                        panic!("{case}: {kind:?}");
                    };
                    assert_eq!(c.bodies().collect::<Vec<_>>(), [end], "{case}");
                }
            }
        }
    }
}
