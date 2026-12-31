//! Vorschau und Ziehgriffe des Fensters „Schale“ (TP 13 Etappe 1, Entwurf §6.1): Die Vorschau
//! zeigt genau das Ergebnis, bricht bei neuer Eingabe ab und meldet ein Scheitern im Fenster;
//! je sichtbarer Dicke ein Pfeil an der ersten gewählten Fläche. Headless, feste Kamera.

mod common;

use egui::{Pos2, Rect, pos2};
use planora_app::extrude_grip::{Pointer, grip_input, grip_point, world_for};
use planora_app::shell_dialog::ShellForm;
use planora_app::state::*;
use planora_feature::{BodyRef, FeatureKind, FieldKey, ShellDirection};
use planora_kernel::{Face, Id};
use planora_math::DVec3;
use planora_mesh::Mesh;
use planora_render::{FaceRef, OrbitCamera};

const RECT: Rect = Rect {
    min: pos2(0.0, 0.0),
    max: pos2(1920.0, 1080.0),
};

// ---- Hilfen ---------------------------------------------------------------------------------

/// Quader 40×30×20 und das Fenster mit der Deckfläche als Öffnung.
fn open_top() -> (AppState, ShellForm, BodyRef) {
    let mut s = AppState::new();
    let kind = FeatureKind::Box {
        size: DVec3::new(40.0, 30.0, 20.0),
        origin: DVec3::ZERO,
    };
    let feature = s.document.add_feature("Quader 1", kind).unwrap();
    s.refresh();
    s.set_selection(None);
    s.selected_body = None;
    let target = glam::Vec3::new(20.0, 15.0, 20.0);
    *s.camera_mut() = OrbitCamera::from_yaw_pitch(target, 200.0, 0.6, 0.5);
    s.camera_mut().set_viewport(RECT.width(), RECT.height());
    let mut f = ShellForm::new_create(&mut s);
    let top = face(&s, DVec3::Z);
    f.click_face(&s, FaceRef { body: 0, face: top });
    (s, f, BodyRef { feature, index: 0 })
}

fn face(s: &AppState, n: DVec3) -> Id<Face> {
    let solid = &s.bodies[0].solid;
    let hit = solid.faces.iter().find(|(_, f)| {
        let v = f.surface.normal(0.0, 0.0) * if f.same_sense { 1.0 } else { -1.0 };
        v.dot(n) > 0.999
    });
    hit.expect("Fläche").0
}

/// Volumen eines geschlossenen Netzes.
fn volume(m: &Mesh) -> f64 {
    let p = |i: u32| m.positions[i as usize];
    let t = m.indices.chunks(3);
    t.map(|t| p(t[0]).dot(p(t[1]).cross(p(t[2]))) / 6.0).sum()
}

/// Rechnet die Vorschau zu Ende.
fn settle(s: &mut AppState, f: &ShellForm) {
    f.sync_preview(s);
    let mut pv = s.extrude_preview.take().unwrap();
    pv.settle(s);
    s.extrude_preview = Some(pv);
}

fn preview_volume(s: &AppState) -> f64 {
    let pv = s.extrude_preview.as_ref().unwrap();
    pv.result().iter().map(volume).sum()
}

fn held(p: Pos2) -> Pointer {
    Pointer {
        down: true,
        pos: Some(p),
        ..Pointer::default()
    }
}

/// Zieht den Griff `i` auf den Wert `to` und übernimmt ihn ins Feld.
fn drag(s: &mut AppState, f: &mut ShellForm, i: usize, to: f64) {
    f.publish_grip(s);
    let p0 = grip_point(s, RECT, i).expect("Griff im Bild");
    let p1 = world_for(s, RECT, i, p0, to).expect("Ziel im Bild");
    let pressed = Pointer {
        pressed: true,
        ..held(p0)
    };
    grip_input(s, RECT, Some(p0), pressed);
    grip_input(s, RECT, Some(p1), held(p1));
    f.take_grip(s);
    grip_input(s, RECT, Some(p1), Pointer::default());
}

// ---- Vorschau -------------------------------------------------------------------------------

#[test]
fn preview_matches_result() {
    let (mut s, mut f, b) = open_top();
    f.set_text(FieldKey::InnereDicke, "2");
    settle(&mut s, &f);
    let pv = s.extrude_preview.as_ref().unwrap();
    assert_eq!(pv.error(), None);
    assert_eq!(pv.hidden(), [b], "der volle Körper weicht der Vorschau");
    assert_eq!(pv.marks().len(), 1, "die geöffnete Fläche bleibt zu sehen");
    assert!((preview_volume(&s) - 7152.0).abs() < 1e-6);
    // Die Vorschau ändert das Dokument nicht; das Anlegen ergibt denselben Körper.
    assert_eq!(s.document.features().len(), 1);
    assert!(f.run(&mut s));
    assert!((volume(&s.bodies[0].mesh) - 7152.0).abs() < 1e-6);
}

#[test]
fn new_value_cancels_running_preview() {
    let (mut s, mut f, _) = open_top();
    f.set_text(FieldKey::InnereDicke, "2");
    f.sync_preview(&mut s);
    f.set_text(FieldKey::InnereDicke, "3");
    f.sync_preview(&mut s);
    let running = s.extrude_preview.as_ref().unwrap().live_jobs();
    assert!(running <= 1, "kein zweiter Auftrag daneben: {running}");
    settle(&mut s, &f);
    // S1 mit t = 3: 24000 − 34·24·17.
    assert!((preview_volume(&s) - 10128.0).abs() < 1e-6);
}

#[test]
fn no_preview_at_zero() {
    let (mut s, mut f, _) = open_top();
    settle(&mut s, &f);
    assert_eq!(s.extrude_preview.as_ref().unwrap().started(), 0);
    f.set_text(FieldKey::InnereDicke, "2");
    settle(&mut s, &f);
    f.set_text(FieldKey::InnereDicke, "0");
    settle(&mut s, &f);
    let pv = s.extrude_preview.as_ref().unwrap();
    assert!(pv.result().is_empty() && pv.hidden().is_empty());
    assert_eq!(pv.error(), None);
}

#[test]
fn too_thick_is_an_error_of_the_preview() {
    let (mut s, mut f, _) = open_top();
    f.set_text(FieldKey::InnereDicke, "16");
    settle(&mut s, &f);
    let pv = s.extrude_preview.as_ref().unwrap();
    let e = pv.error().expect("Meldung");
    assert!(e.contains("Die Wand ist zu dick für „Quader 1“"), "{e}");
    assert!(pv.result().is_empty() && !pv.hides(s.bodies[0].source));
}

// ---- Griffe ---------------------------------------------------------------------------------

#[test]
fn grip_direction() {
    let (mut s, mut f, _) = open_top();
    let lage = |f: &mut ShellForm, s: &mut AppState| {
        f.publish_grip(s);
        let g = s.extrude_grip.expect("Griff").spec;
        assert!((g.origin.z - 20.0).abs() < 1e-9, "an der Deckfläche");
        assert!(!g.taper_handle);
        (g.dir.z.round(), g.side1, g.side2)
    };
    f.set_text(FieldKey::InnereDicke, "2");
    f.set_text(FieldKey::AeussereDicke, "1");
    assert_eq!(lage(&mut f, &mut s), (-1.0, 2.0, None), "in den Körper");
    f.direction = ShellDirection::Outside;
    assert_eq!(lage(&mut f, &mut s), (1.0, 1.0, None), "heraus");
    f.direction = ShellDirection::Both;
    assert_eq!(lage(&mut f, &mut s), (-1.0, 2.0, Some(1.0)), "zwei Griffe");
    // Ohne Wahl kein Griff.
    let top = face(&s, DVec3::Z);
    f.click_face(&s, FaceRef { body: 0, face: top });
    f.publish_grip(&mut s);
    assert!(s.extrude_grip.is_none());
    // An einem ganzen Körper sitzt er an einer seiner Flächen.
    f.click_body(&s, 0);
    f.publish_grip(&mut s);
    assert!(s.extrude_grip.is_some());
}

#[test]
fn grip_drag_sets_thickness() {
    let (mut s, mut f, _) = open_top();
    // Schritt an diesem Zoom: 2 mm.
    drag(&mut s, &mut f, 0, 6.0);
    assert_eq!(f.value(FieldKey::InnereDicke), 6.0);
    f.direction = ShellDirection::Both;
    drag(&mut s, &mut f, 1, 4.0);
    assert_eq!(f.value(FieldKey::AeussereDicke), 4.0);
    assert_eq!(f.value(FieldKey::InnereDicke), 6.0);
    f.direction = ShellDirection::Outside;
    drag(&mut s, &mut f, 0, 6.0);
    assert_eq!(f.value(FieldKey::AeussereDicke), 6.0);
    // Über null hinaus: Die Dicke bleibt bei null, sie wird nie negativ.
    drag(&mut s, &mut f, 0, -5.0);
    assert_eq!(f.value(FieldKey::AeussereDicke), 0.0);
}
