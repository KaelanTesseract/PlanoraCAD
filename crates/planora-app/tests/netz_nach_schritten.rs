//! Netz-Körper nach Rückgängig, Wiederholen und anderen Schritten (dev.10, Restpunkte 3q): Ein
//! unverändertes Netz wird nicht neu aufgebaut, und jeder Weg zeigt genau das, was ein neu
//! gerechnetes Dokument zeigt. Gegenstück zu `koerper_nach_schritten.rs` für Netze.

mod common;

use common::window_rig::*;
use planora_app::keymap::Action;
use planora_app::mesh_body::built_meshes;
use planora_app::state::*;
use planora_app::{browser, commands, history_bar};
use planora_exchange::{ExchangeMesh, MeshTransform};
use planora_feature::*;
use planora_math::{DQuat, DVec3};
use planora_render::{FaceRef as PickedFace, Pick};
use std::sync::Arc;

/// Welliges Gitter mit 2·n² Dreiecken.
fn waves(n: usize) -> Arc<ExchangeMesh> {
    let mut positions = Vec::new();
    for y in 0..=n {
        for x in 0..=n {
            let (a, b) = (x as f32 * 0.1, y as f32 * 0.1);
            positions.push([a, b, (a.sin() + b.cos()) * 2.0]);
        }
    }
    let at = |x: usize, y: usize| (y * (n + 1) + x) as u32;
    let mut indices = Vec::new();
    for y in 0..n {
        for x in 0..n {
            let (a, b, c, d) = (at(x, y), at(x + 1, y), at(x + 1, y + 1), at(x, y + 1));
            indices.extend([a, b, c, a, c, d]);
        }
    }
    Arc::new(ExchangeMesh { positions, indices })
}

/// Die App mit einem Netz-Körper; `background`: rechnet wie im Programm im Hintergrund.
fn mesh_rig(background: bool) -> Rig {
    let mut w = ws();
    w.active_tab_mut()
        .state
        .import_mesh("Netz", waves(12), 1.0)
        .unwrap();
    w.observe_history(false);
    let mut rig = Rig::new(w);
    rig.app.ws_mut().background_on = background;
    rig.st().background_on = background;
    rig
}

/// Der Netz-Körper in der Körperliste.
fn at(rig: &mut Rig) -> usize {
    let all = &rig.st().bodies;
    all.iter().position(|b| b.kind == BodyKind::Mesh).unwrap()
}

fn step(rig: &mut Rig) {
    rig.app.ws_mut().observe_history(false);
    rig.settle();
}

fn jump(rig: &mut Rig, action: Action) {
    commands::run_action_from(rig.app.ws_mut(), action, commands::Origin::Menu);
    for _ in 0..500 {
        rig.settle();
        if !planora_app::background::running(rig.st()) {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    panic!("wird nicht fertig");
}

fn undo(rig: &mut Rig) {
    jump(rig, Action::Undo);
}

fn redo(rig: &mut Rig) {
    jump(rig, Action::Redo);
}

fn add_box(rig: &mut Rig) {
    rig.st().create_box(DVec3::splat(10.0)).unwrap();
    step(rig);
}

fn placed(offset: DVec3) -> MeshTransform {
    MeshTransform {
        offset,
        rotation: DQuat::from_rotation_z(0.5),
        scale: 2.0,
    }
}

fn place(rig: &mut Rig, offset: DVec3) {
    let i = at(rig);
    rig.st().set_mesh_transform(i, placed(offset)).unwrap();
    step(rig);
}

/// Was ein Körper zeigt, ohne seine Zwischenspeicher.
fn shown(s: &AppState) -> Vec<String> {
    s.bodies
        .iter()
        .map(|b| {
            format!(
                "{} {:?} {:?} {} {:?} {:?} {:?} {} {:?}",
                b.name,
                b.kind,
                b.source,
                b.stamp,
                b.bounds,
                b.mass,
                b.mesh_report,
                b.preview,
                b.mesh.face_ranges
            )
        })
        .collect()
}

/// Die Ansicht zeigt dasselbe wie ein frisch gerechnetes Dokument, und der Körper ist wählbar und
/// lässt sich verschieben.
fn check(rig: &mut Rig, what: &str) {
    let s = rig.st();
    let mut fresh = AppState::new();
    let snapshot = s.document.snapshot();
    fresh.document = Document::from_snapshot(snapshot, s.chord_tolerance).unwrap();
    fresh.display_triangles = s.display_triangles;
    fresh.dark = s.dark;
    fresh.refresh();
    assert_eq!(shown(s), shown(&fresh), "{what}");
    s.set_selection(None);
    s.selected_body = None;
    s.rebuild_scene();
    fresh.rebuild_scene();
    for (a, b) in s.scene.face_vertices.iter().zip(&fresh.scene.face_vertices) {
        assert_eq!(format!("{a:?}"), format!("{b:?}"), "{what}");
    }
    assert_eq!(s.scene.face_indices, fresh.scene.face_indices, "{what}");
    for (a, b) in s.bodies.iter().zip(&fresh.bodies) {
        assert_eq!(a.mesh.positions, b.mesh.positions, "{what}");
        assert_eq!(a.mesh.normals, b.mesh.normals, "{what}");
        assert_eq!(a.mesh.indices, b.mesh.indices, "{what}");
    }
    s.document.check_invariants().unwrap();
    if !s.bodies.iter().any(|b| b.kind == BodyKind::Mesh) {
        return;
    }
    let i = at(rig);
    let s = rig.st();
    let face = s.bodies[i].mesh.face_ranges[0].face;
    s.set_selection(Some(Pick::Face(PickedFace { body: i, face })));
    assert_eq!(s.selection.items().len(), 1, "{what}: wählbar");
    let before = s.bodies[i].bounds.0;
    let delta = DVec3::new(1.0, 2.0, 3.0);
    s.move_body(i, delta).unwrap();
    let i = at(rig);
    let moved = rig.st().bodies[i].bounds.0 - before;
    assert!(
        (moved - delta).length() < 1e-4,
        "{what}: verschoben {moved}"
    );
}

type Way = (&'static str, fn(&mut Rig));

/// Wege, nach denen das Netz dasselbe ist wie direkt davor: nichts darf neu gebaut werden.
fn same_mesh() -> Vec<Way> {
    vec![
        ("Strg+Z", |rig| undo(rig)),
        ("Strg+Z und Strg+Y", |rig| {
            undo(rig);
            redo(rig);
        }),
        ("anderen Körper löschen, Strg+Z", |rig| {
            let i = 1 - at(rig);
            rig.st().delete_body(i).unwrap();
            step(rig);
            undo(rig);
        }),
        ("umbenennen, Strg+Z", |rig| {
            let i = at(rig);
            let r = rig.st().bodies[i].source;
            rig.st().rename_feature(r.feature, "Anders").unwrap();
            step(rig);
            assert!(rig.st().bodies.iter().any(|b| b.name == "Anders"));
            undo(rig);
        }),
        ("Farbe geben", |rig| {
            let i = at(rig);
            let s = rig.st();
            let key = s.document.body_key(s.bodies[i].source);
            let red = planora_material::builtin_appearance("paint-red").unwrap();
            s.document.assign_appearance(&[key], red);
            s.refresh();
            step(rig);
        }),
        ("Farbe geben, Strg+Z", |rig| {
            let i = at(rig);
            let s = rig.st();
            let key = s.document.body_key(s.bodies[i].source);
            let red = planora_material::builtin_appearance("paint-red").unwrap();
            s.document.assign_appearance(&[key], red);
            s.refresh();
            step(rig);
            undo(rig);
        }),
        ("Material geben, Strg+Z, Strg+Y", |rig| {
            let i = at(rig);
            let s = rig.st();
            let key = s.document.body_key(s.bodies[i].source);
            let steel = planora_material::library()[0].clone();
            s.document.assign_material(&[key], &steel);
            s.refresh();
            step(rig);
            undo(rig);
            redo(rig);
        }),
        ("ausblenden", |rig| {
            let i = at(rig);
            rig.st().set_body_hidden(i, true);
            step(rig);
        }),
        ("ausblenden, Strg+Z", |rig| {
            let i = at(rig);
            rig.st().set_body_hidden(i, true);
            step(rig);
            undo(rig);
            let i = at(rig);
            assert!(!rig.st().is_body_hidden(i));
        }),
    ]
}

/// Wege, auf denen sich das Netz ändert.
fn changed_mesh() -> Vec<Way> {
    vec![
        ("verschieben", |rig| place(rig, DVec3::X * 5.0)),
        ("verschieben, Strg+Z", |rig| {
            place(rig, DVec3::X * 5.0);
            undo(rig);
        }),
        ("verschieben, Strg+Z, Strg+Y", |rig| {
            place(rig, DVec3::X * 5.0);
            undo(rig);
            redo(rig);
        }),
        ("zweimal verschieben, zweimal Strg+Z", |rig| {
            place(rig, DVec3::X * 5.0);
            place(rig, DVec3::Y * 5.0);
            undo(rig);
            undo(rig);
        }),
        ("löschen", |rig| {
            let i = at(rig);
            rig.st().delete_body(i).unwrap();
            step(rig);
        }),
        ("löschen, Strg+Z", |rig| {
            let i = at(rig);
            rig.st().delete_body(i).unwrap();
            step(rig);
            undo(rig);
        }),
        ("Import zurücknehmen, wiederholen", |rig| {
            undo(rig);
            undo(rig);
            assert!(rig.st().bodies.is_empty());
            redo(rig);
        }),
        // Dieselbe Kennung bekommt danach ein anderes Netz.
        ("Import zurücknehmen, anderes Netz", |rig| {
            undo(rig);
            undo(rig);
            rig.st().import_mesh("Zwei", waves(9), 1.0).unwrap();
            step(rig);
        }),
        ("unterdrücken und aktivieren", |rig| {
            let i = at(rig);
            let id = rig.st().bodies[i].source.feature;
            browser::toggle_suppress(rig.st(), id).unwrap();
            browser::toggle_suppress(rig.st(), id).unwrap();
        }),
        ("Zeitleiste zurück und vor", |rig| {
            history_bar::move_marker(rig.st(), 0).unwrap();
            browser::roll_to_end(rig.st()).unwrap();
        }),
        ("weniger Dreiecke zeigen", |rig| {
            rig.st().display_triangles = 50;
            rig.st().refresh();
            assert!(rig.st().bodies.iter().any(|b| b.preview));
        }),
        ("ganzes Dokument neu gerechnet", |rig| {
            let s = rig.st();
            let again = Document::from_snapshot(s.document.snapshot(), s.chord_tolerance);
            s.document = again.unwrap();
            s.refresh();
        }),
    ]
}

#[test]
fn an_unchanged_mesh_is_not_built_again() {
    for background in [false, true] {
        for (what, go) in same_mesh() {
            let mut rig = mesh_rig(background);
            add_box(&mut rig);
            let before = built_meshes();
            go(&mut rig);
            assert_eq!(built_meshes(), before, "{what}, {background}: neu gebaut");
            check(&mut rig, what);
        }
    }
}

#[test]
fn a_changed_mesh_shows_what_the_document_says() {
    for background in [false, true] {
        for (what, go) in changed_mesh() {
            let mut rig = mesh_rig(background);
            add_box(&mut rig);
            go(&mut rig);
            check(&mut rig, what);
        }
    }
}

/// Muss das Netz neu gebaut werden, geschieht es nur im Hintergrund, nicht noch einmal im Fenster.
#[test]
fn a_mesh_built_in_the_background_is_taken_over() {
    let mut rig = mesh_rig(true);
    add_box(&mut rig);
    place(&mut rig, DVec3::X * 5.0);
    let before = built_meshes();
    undo(&mut rig);
    assert_eq!(built_meshes() - before, 1);
    let before = built_meshes();
    redo(&mut rig);
    assert_eq!(built_meshes() - before, 1);
    check(&mut rig, "verschieben, Strg+Z, Strg+Y");
}
