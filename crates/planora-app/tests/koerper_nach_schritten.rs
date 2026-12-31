//! Ein unveränderter Körper bleibt bedienbar, wenn das Modell neu gerechnet wurde (dev.10,
//! Handtest Teil 5): Nach Strg+Z ließ er sich nicht mehr projizieren, weil die Ansicht den alten
//! Körper mit alten Kennungen behielt. Jeder Weg einmal mit jedem Befehl.

mod common;

use common::window_rig::*;
use egui::{Key, Pos2, Rect};
use planora_app::align_dialog::align_pick;
use planora_app::browser;
use planora_app::hole_state::HoleSpec;
use planora_app::keymap::Action;
use planora_app::measure_target::{MeasureFilter, MeasureTarget, Mods, measure_pick, snap_points};
use planora_app::state::*;
use planora_feature::*;
use planora_kernel::{Edge, Face, Id};
use planora_math::DVec2;
use planora_render::{EdgeRef as PickedEdge, FaceRef as PickedFace, Pick};

const VIEW: glam::Vec2 = glam::Vec2::new(1920.0, 1080.0);

/// Fertige leere Skizze auf XY als eigener Schritt.
fn empty_sketch(rig: &mut Rig) -> FeatureId {
    let id = rig
        .st()
        .add_sketch(SketchPlane::Standard(StandardPlane::XY))
        .unwrap();
    rig.st().try_close_sketch().unwrap();
    rig.app.ws_mut().observe_history(false);
    id
}

fn undo(rig: &mut Rig) {
    rig.tab().undo().unwrap();
}

fn block(rig: &mut Rig) -> FeatureId {
    rig.st().document.features()[0].id
}

type Way = (&'static str, fn(&mut Rig));

/// Wege, nach denen der Quader derselbe ist wie vorher.
fn ways() -> Vec<Way> {
    vec![
        ("ohne", |_| {}),
        ("Strg+Z", |rig| {
            empty_sketch(rig);
            undo(rig);
        }),
        ("Strg+Z und Strg+Y", |rig| {
            empty_sketch(rig);
            undo(rig);
            rig.tab().redo().unwrap();
        }),
        ("Strg+Z nach Maßänderung", |rig| {
            let id = block(rig);
            let wider = |kind: &mut FeatureKind| {
                if let FeatureKind::Box { size, .. } = kind {
                    size.x = 50.0;
                }
            };
            rig.st().document.update(id, wider).unwrap();
            rig.st().refresh();
            rig.app.ws_mut().observe_history(false);
            undo(rig);
        }),
        ("ganzes Dokument neu gerechnet", |rig| {
            let s = rig.st();
            let again = Document::from_snapshot(s.document.snapshot(), s.chord_tolerance);
            s.document = again.unwrap();
            s.refresh();
        }),
        ("Quader unterdrücken und aktivieren", |rig| {
            let id = block(rig);
            browser::toggle_suppress(rig.st(), id).unwrap();
            browser::toggle_suppress(rig.st(), id).unwrap();
        }),
        ("anderen Schritt unterdrücken", |rig| {
            let id = empty_sketch(rig);
            browser::toggle_suppress(rig.st(), id).unwrap();
        }),
        ("Zeitleiste zurück und vor", |rig| {
            empty_sketch(rig);
            planora_app::history_bar::move_marker(rig.st(), 0).unwrap();
            browser::roll_to_end(rig.st()).unwrap();
        }),
        ("Schritt bearbeiten und abbrechen", |rig| {
            empty_sketch(rig);
            let id = block(rig);
            browser::open_editor(rig.st(), id);
            rig.settle();
            rig.press(Key::Escape);
            assert!(rig.tab().feature_dialog.is_none(), "abgebrochen");
        }),
        ("Version wiederherstellen", |rig| {
            let w = rig.app.ws_mut();
            let project = w.library.as_ref().unwrap().create_project("P").unwrap();
            let path = w.save_as(&project, "Teil", "").unwrap();
            empty_sketch(rig);
            let w = rig.app.ws_mut();
            w.save_active("zwei", None).unwrap();
            let v = w.open_version(&path, 1).unwrap();
            w.restore_version(v, 1).unwrap();
        }),
    ]
}

fn open_sketch(s: &mut AppState) -> Result<(), String> {
    let id = s.add_sketch(SketchPlane::Standard(StandardPlane::XY))?;
    s.open_sketch(id)
}

/// Die obere Fläche und eine ihrer Kanten, mit den Kennungen aus dem Netz wie nach einem Klick.
fn clicked(s: &AppState) -> (Id<Face>, Id<Edge>) {
    let b = &s.bodies[0];
    let up = b.mesh.face_ranges.iter().find(|r| {
        let from = r.first_index as usize;
        let of = &b.mesh.indices[from..from + r.index_count as usize];
        of.iter().all(|&i| b.mesh.positions[i as usize].z > 19.999)
    });
    let line = b.mesh.edge_lines.iter();
    let mut line = line.filter(|l| l.points.iter().all(|p| p.z > 19.999));
    (up.unwrap().face, line.next().unwrap().edge)
}

type Command = (&'static str, fn(&mut Rig) -> Result<(), String>);

fn commands() -> Vec<Command> {
    vec![
        ("Fläche projizieren", |rig| {
            let s = rig.st();
            open_sketch(s)?;
            let (face, _) = clicked(s);
            s.project_into_sketch(ProjectTarget::Face(0, face), true)
                .map(|n| assert_eq!(n, 4))
        }),
        ("Kante projizieren", |rig| {
            let s = rig.st();
            open_sketch(s)?;
            let (_, edge) = clicked(s);
            s.project_into_sketch(ProjectTarget::Edge(0, edge), true)
                .map(|n| assert_eq!(n, 1))
        }),
        ("Skizze auf Fläche", |rig| {
            let (face, _) = clicked(rig.st());
            rig.st().new_sketch_on_face(0, face).map(|_| ())
        }),
        ("Fase", |rig| {
            let (_, edge) = clicked(rig.st());
            let art = BlendArt::FaseGleich { abstand: 2.0 };
            rig.st().add_blend(0, &[edge], art, true).map(|_| ())
        }),
        ("Fläche versetzen", |rig| {
            let (face, _) = clicked(rig.st());
            let steps = rig.st().document.features().len();
            let at = Pick::Face(PickedFace { body: 0, face });
            rig.st().set_selection(Some(at));
            run_action(rig, Action::OffsetFace);
            rig.type_beside("Fläche versetzen", "Abstand", "5");
            rig.press(Key::Enter);
            let all = rig.st().document.features();
            match all.last().map(|f| (&f.kind, &f.status)) {
                Some((FeatureKind::OffsetFaces(_), FeatureStatus::Ok))
                    if all.len() == steps + 1 =>
                {
                    Ok(())
                }
                other => Err(format!("{other:?}")),
            }
        }),
        ("Bohrung", |rig| {
            let s = rig.st();
            let (face, _) = clicked(s);
            let tol = s.kernel.tolerance;
            let top = FaceRef::from_face(&s.bodies[0].solid, face, &tol);
            let feature = HoleFeature {
                placement: HolePlacement::AtPoint {
                    plane: planes::PlaneBase::Face(top.map_err(|e| e.to_string())?),
                    point: HolePoint::Free(DVec2::ZERO),
                    edges: Vec::new(),
                },
                shape: HoleShape::Simple,
                tap: HoleTap::None,
                diameter: 5.0,
                tip_angle: Some(118.0),
                extent: HoleExtent::All,
                flip: false,
                participants: Participants::Auto,
                kept: Vec::new(),
            };
            let formulas = Default::default();
            s.create_hole(HoleSpec { feature, formulas }).map(|_| ())
        }),
        ("Messen", |rig| {
            let s = rig.st();
            let (face, edge) = clicked(s);
            let face = MeasureTarget::Face(PickedFace { body: 0, face });
            let edge = MeasureTarget::Edge(PickedEdge { body: 0, edge });
            let found = snap_points(s, &edge).len();
            let top = s.camera().project(glam::vec3(20.0, 15.0, 20.0), VIEW);
            let mods = Mods::default();
            let filter = MeasureFilter::FaceEdgeVertex;
            let hit = measure_pick(s, top.unwrap(), VIEW, filter, true, mods);
            match (found, hit) {
                (3, Some(hit)) if hit == face => Ok(()),
                other => Err(format!("{other:?}")),
            }
        }),
        ("Ausrichten", |rig| {
            let s = rig.st();
            let rect = Rect::from_min_size(Pos2::ZERO, SIZE);
            let at = s.camera().project(glam::vec3(12.0, 11.0, 20.0), VIEW);
            let at = at.unwrap();
            match align_pick(s, rect, Pos2::new(at.x, at.y)) {
                Some((_, AlignRef::Face(_))) => Ok(()),
                other => Err(format!("{other:?}")),
            }
        }),
    ]
}

#[test]
fn an_unchanged_body_stays_usable_after_every_way_back() {
    let mut bad = Vec::new();
    for (way, go) in ways() {
        for (command, run) in commands() {
            let (mut rig, _) = box_rig();
            go(&mut rig);
            rig.settle();
            let s = rig.st();
            assert_eq!(s.bodies.len(), 1, "{way}");
            // Ansicht, Netz und Dokument meinen dieselben Flächen und Kanten.
            let shown = &s.bodies[0];
            let solid = s.document.body(shown.source).unwrap();
            let mut faces = shown.mesh.face_ranges.iter().map(|r| r.face);
            let mut edges = shown.mesh.edge_lines.iter();
            let mesh_fits = faces.all(|f| solid.faces.contains(f))
                && edges.all(|l| {
                    solid.edges.contains(l.edge) && l.faces.iter().all(|f| solid.faces.contains(*f))
                });
            if !solid.same_ids(&shown.solid) || !mesh_fits {
                bad.push(format!("{way}: fremde Kennungen"));
            }
            s.camera_mut().set_viewport(VIEW.x, VIEW.y);
            s.camera_mut().target = glam::vec3(20.0, 15.0, 10.0);
            s.camera_mut().distance = 150.0;
            let from = glam::vec3(0.6, -1.0, 1.2).normalize();
            s.camera_mut().look_along(from, glam::Vec3::Z);
            if let Err(e) = run(&mut rig) {
                bad.push(format!("{way} / {command}: {e}"));
            }
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}
