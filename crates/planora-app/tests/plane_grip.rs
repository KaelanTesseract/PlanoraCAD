//! Ziehgriff an der Vorschau einer Konstruktionsebene (wie Fusion): Pfeil für den Abstand der
//! Versatzebene, Drehpfeil für den Winkel der Ebene unter Winkel. Mit echten Zeigerereignissen
//! durch Ansicht und Fenster im selben Kontext.

use egui::{Event, Key, Modifiers, PointerButton, Pos2, Rect, pos2, vec2};
use planora_app::plane_dialog::{PlaneClick, PlaneCommand, PlaneDialog, SlotValue};
use planora_app::plane_grip::{self, GripShape};
use planora_app::state::{AppState, StandardPlane};
use planora_app::{fonts, viewport};
use planora_feature::FeatureKind;
use planora_feature::planes::{AxisRef, PlaneDef, StdAxis};

const SCREEN: Rect = Rect {
    min: pos2(0.0, 0.0),
    max: pos2(1920.0, 1080.0),
};

struct Rig {
    ctx: egui::Context,
    s: AppState,
    d: planora_app::construct_dialog::ConstructDialog,
    open: bool,
    /// Ein Zahlenfeld neben der Ansicht hält die Tastatur.
    typing: bool,
}

impl Rig {
    fn new(d: PlaneDialog) -> Rig {
        let mut s = AppState::new();
        s.create_box(planora_math::DVec3::splat(20.0)).unwrap();
        Rig::with_state(d, s)
    }

    fn with_state(d: PlaneDialog, mut s: AppState) -> Rig {
        let ctx = egui::Context::default();
        ctx.set_fonts(fonts::definitions());
        // Schräg von vorn oben: Normale und Achse stehen sichtbar im Bild.
        s.set_camera_mode(planora_feature::CameraMode::Perspective);
        *s.camera_mut() = planora_render::OrbitCamera::from_yaw_pitch(
            glam::Vec3::new(-140.0, 60.0, 0.0),
            400.0,
            0.6,
            0.5,
        );
        s.camera_mut().set_viewport(SCREEN.width(), SCREEN.height());
        let mut r = Rig {
            ctx,
            s,
            d: d.into(),
            open: true,
            typing: false,
        };
        r.frame(vec![]);
        r.frame(vec![]);
        r
    }

    fn frame(&mut self, events: Vec<Event>) {
        let raw = egui::RawInput {
            screen_rect: Some(SCREEN),
            events,
            ..Default::default()
        };
        let (s, d, open) = (&mut self.s, &mut self.d, &mut self.open);
        let typing = self.typing;
        let id = egui::Id::unique("probe-feld");
        if typing {
            self.ctx.memory_mut(|m| m.request_focus(id));
        }
        let out = self.ctx.run_ui(raw, |ui| {
            if typing {
                let mut text = String::from("5");
                let r = Rect::from_min_size(pos2(5.0, 5.0), vec2(40.0, 20.0));
                ui.put(r, egui::TextEdit::singleline(&mut text).id(id));
            }
            viewport::show_in(ui, s, None);
            *open = d.show(ui.ctx(), s);
            // Wie die App: egui nimmt dem Feld zu Esc gleich den Fokus.
            viewport::remember_keyboard_focus(ui.ctx());
        });
        out.drop_without_applying_deltas();
    }

    fn grip(&self) -> GripShape {
        self.s.plane_pick.and_then(|p| p.grip).expect("Griff").shape
    }

    fn grip_at(&self) -> Pos2 {
        let p = plane_grip::grip_point(&self.s, SCREEN).expect("Griff im Bild");
        assert!(
            p.x < 600.0 && SCREEN.contains(p),
            "Griff frei neben dem Fenster: {p:?}"
        );
        p
    }

    fn press(&mut self, p: Pos2) {
        self.frame(vec![Event::PointerMoved(p)]);
        self.frame(vec![button(p, true)]);
    }

    fn move_to(&mut self, p: Pos2) {
        self.frame(vec![Event::PointerMoved(p)]);
        self.frame(vec![]);
    }

    fn release(&mut self, p: Pos2) {
        self.frame(vec![button(p, false)]);
        self.frame(vec![]);
    }

    fn value(&self) -> f64 {
        match self.d.plane().unwrap().definition(&self.s).unwrap().0 {
            PlaneDef::Offset { distance, .. } => distance,
            PlaneDef::Angle { angle, .. } | PlaneDef::Tangent { angle, .. } => angle,
            other => panic!("{other:?}"),
        }
    }
}

fn button(pos: Pos2, pressed: bool) -> Event {
    Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::default(),
    }
}

fn esc() -> Event {
    Event::Key {
        key: Key::Escape,
        physical_key: Some(Key::Escape),
        pressed: true,
        repeat: false,
        modifiers: Modifiers::default(),
    }
}

fn offset_rig() -> Rig {
    let mut d = PlaneDialog::new(PlaneCommand::Offset);
    let s = AppState::new();
    assert!(d.take_click(&s, PlaneClick::Standard(StandardPlane::XY)));
    Rig::new(d)
}

#[test]
fn dragging_the_arrow_sets_the_offset_and_ok_keeps_it() {
    let mut r = offset_rig();
    let GripShape::Distance { dir, value, .. } = r.grip() else {
        panic!("Pfeil erwartet")
    };
    assert_eq!(value, 0.0, "beginnt bei 0 (wie Fusion)");
    assert!(
        (dir - planora_math::DVec3::Z).length() < 1e-9,
        "entlang der Normale"
    );
    // Nach oben ziehen: Die Normale von XY zeigt auf dem Bildschirm nach oben.
    let p = r.grip_at();
    r.press(p);
    assert!(
        r.s.plane_pick.unwrap().grip.unwrap().drag.is_some(),
        "gegriffen"
    );
    let camera = *r.s.camera();
    r.move_to(p - vec2(0.0, 120.0));
    assert_eq!(
        r.s.camera().yaw(),
        camera.yaw(),
        "die Ansicht dreht nicht mit"
    );
    assert_eq!(r.s.camera().pitch(), camera.pitch());
    let up = r.value();
    assert!(up > 5.0, "{up}");
    assert_eq!(
        (up * 100.0).round() / 100.0,
        up,
        "auf 0,01 mm gerundet (wie Fusion)"
    );
    // Die Vorschau wandert mit: Ihre Mitte liegt im neuen Abstand.
    let rect = r.s.plane_pick.unwrap().preview.unwrap();
    assert!((rect.frame.origin.z - up).abs() < 1e-6);
    // Der Pfeil sitzt an der Vorschau, die Rechnung aber gegen den Stand beim Greifen: weiter
    // nach oben heißt mehr.
    r.move_to(p - vec2(0.0, 200.0));
    let more = r.value();
    assert!(more > up, "{more} > {up}");
    r.release(p - vec2(0.0, 200.0));
    assert!(r.s.plane_pick.unwrap().grip.unwrap().drag.is_none());
    assert_eq!(r.value(), more, "Loslassen behält den Wert");
    // Nach unten: negativ.
    let p = r.grip_at();
    r.press(p);
    r.move_to(p + vec2(0.0, 400.0));
    r.release(p + vec2(0.0, 400.0));
    let down = r.value();
    assert!(down < more, "{down} < {more}");
    // OK legt die Ebene mit genau diesem Abstand an.
    let id = r.d.ok(&mut r.s).unwrap();
    match &r.s.document.feature(id).unwrap().kind {
        FeatureKind::Plane(pf) => match pf.def {
            PlaneDef::Offset { distance, .. } => assert_eq!(distance, down),
            ref other => panic!("{other:?}"),
        },
        other => panic!("{other:?}"),
    }
}

#[test]
fn esc_during_a_drag_takes_back_only_the_drag() {
    let mut r = offset_rig();
    let p = r.grip_at();
    r.press(p);
    r.move_to(p - vec2(0.0, 120.0));
    assert!(r.value() > 5.0);
    r.frame(vec![esc()]);
    r.frame(vec![]);
    assert!(r.open, "das Fenster bleibt offen");
    assert_eq!(r.value(), 0.0, "der Zug ist zurück");
    assert!(r.s.plane_pick.unwrap().grip.unwrap().drag.is_none());
    // Ohne Zug schließt Esc das Fenster wie bisher.
    r.release(p - vec2(0.0, 120.0));
    r.frame(vec![esc()]);
    assert!(!r.open);
}

/// Hält noch ein Zahlenfeld die Tastatur, gehört Esc trotzdem dem laufenden Zug.
#[test]
fn esc_ends_the_drag_even_while_a_field_has_the_keyboard() {
    let mut r = offset_rig();
    let p = r.grip_at();
    r.press(p);
    r.move_to(p - vec2(0.0, 120.0));
    assert!(r.value() > 5.0);
    r.typing = true;
    r.frame(vec![]);
    r.frame(vec![esc()]);
    r.typing = false;
    r.frame(vec![]);
    assert!(r.open, "das Fenster bleibt offen");
    assert_eq!(r.value(), 0.0, "der Zug ist zurück");
    assert!(r.s.plane_pick.unwrap().grip.unwrap().drag.is_none());
}

#[test]
fn a_click_on_the_arrow_fills_no_slot() {
    let mut r = offset_rig();
    let before = r.d.plane().unwrap().slot(0).cloned();
    let p = r.grip_at();
    r.press(p);
    r.release(p);
    assert_eq!(
        r.d.plane().unwrap().slot(0).cloned(),
        before,
        "der Klick gehört dem Griff"
    );
    assert_eq!(r.value(), 0.0);
}

#[test]
fn dragging_the_turn_arrow_sets_the_angle() {
    let mut d = PlaneDialog::new(PlaneCommand::Angle);
    d.fill(SlotValue::Axis(AxisRef::Standard(StdAxis::X)));
    let mut r = Rig::new(d);
    let GripShape::Angle { axis, value, .. } = r.grip() else {
        panic!("Drehpfeil erwartet")
    };
    assert_eq!(value, 0.0);
    assert!(
        (axis - planora_math::DVec3::X).length() < 1e-9,
        "um die gewählte Achse"
    );
    let p = r.grip_at();
    r.press(p);
    r.move_to(p + vec2(0.0, 150.0));
    r.release(p + vec2(0.0, 150.0));
    let a = r.value();
    assert!(a.abs() > 5.0 && a.abs() < 180.0, "{a}");
    assert_eq!(
        (a * 10.0).round() / 10.0,
        a,
        "auf 0,1° gerundet (wie Fusion)"
    );
    // Zurück an den Ausgangspunkt: wieder (fast) 0.
    let q = r.grip_at();
    r.press(q);
    r.move_to(q - vec2(0.0, 150.0));
    r.release(q - vec2(0.0, 150.0));
    assert!(r.value().abs() < a.abs(), "{} < {a}", r.value());
}

/// O-A4: Blickt die Ansicht fast streifend (unter 5°) auf die Drehebene, ist der Drehpfeil weder
/// zu sehen noch zu greifen; der Winkel springt nicht.
#[test]
fn a_turn_arrow_seen_edge_on_is_neither_drawn_nor_taken() {
    for (yaw_off_deg, usable) in [(0.0f64, false), (3.0, false), (12.0, true)] {
        let mut d = PlaneDialog::new(PlaneCommand::Angle);
        d.fill(SlotValue::Axis(AxisRef::Standard(StdAxis::X)));
        let mut r = Rig::new(d);
        // Blick entlang y, um `yaw_off_deg` zur x-Achse gedreht; die Drehebene steht auf x.
        let off = yaw_off_deg.to_radians();
        let to_camera = glam::Vec3::new(off.sin() as f32, -off.cos() as f32, 0.0);
        // Die Ansicht setzt die Projektion je Bild aus der Kameraart.
        r.s.set_camera_mode(planora_feature::CameraMode::Orthographic);
        r.s.camera_mut().look_along(to_camera, glam::Vec3::Z);
        r.frame(vec![]);
        let GripShape::Angle { handle, .. } = r.grip() else {
            panic!("Drehpfeil erwartet")
        };
        let p = plane_grip::screen_of(&r.s, SCREEN, handle).expect("im Bild");
        assert_eq!(
            plane_grip::grip_point(&r.s, SCREEN).is_some(),
            usable,
            "{yaw_off_deg}°"
        );
        r.press(p);
        r.move_to(p + vec2(3.0, 40.0));
        r.release(p + vec2(3.0, 40.0));
        assert_eq!(r.value() != 0.0, usable, "{yaw_off_deg}°: {}", r.value());
    }
}

#[test]
fn other_plane_commands_have_no_grip() {
    for cmd in [PlaneCommand::Mid, PlaneCommand::ThreePoints] {
        let r = Rig::new(PlaneDialog::new(cmd));
        assert!(r.s.plane_pick.unwrap().grip.is_none(), "{cmd:?}");
    }
}

#[test]
fn enter_after_a_drag_creates_the_plane() {
    let mut r = offset_rig();
    let p = r.grip_at();
    r.press(p);
    r.move_to(p - vec2(0.0, 120.0));
    r.release(p - vec2(0.0, 120.0));
    let v = r.value();
    r.frame(vec![Event::Key {
        key: Key::Enter,
        physical_key: Some(Key::Enter),
        pressed: true,
        repeat: false,
        modifiers: Modifiers::default(),
    }]);
    assert!(!r.open, "Enter übernimmt (wie Fusion)");
    let planes: Vec<_> =
        r.s.document
            .features()
            .iter()
            .filter_map(|f| match &f.kind {
                FeatureKind::Plane(pf) => Some(pf.def.clone()),
                _ => None,
            })
            .collect();
    assert!(
        matches!(planes.as_slice(), [PlaneDef::Offset { distance, .. }] if *distance == v),
        "{planes:?}"
    );
}

/// Tangentialebene an der Mantelfläche eines Körpers aus `make` (Bezug: XZ).
fn tangent_rig(make: impl FnOnce(&mut AppState)) -> Rig {
    use planora_kernel::Surface;
    let mut s = AppState::new();
    make(&mut s);
    let solid = &s.bodies[0].solid;
    let (id, _) = solid
        .faces
        .iter()
        .find(|(_, f)| matches!(f.surface, Surface::Cylinder { .. } | Surface::Sphere { .. }))
        .expect("gekrümmte Fläche");
    let face = planora_feature::FaceRef::from_face(solid, id, &planora_math::Tolerance::default())
        .unwrap();
    let mut d = PlaneDialog::new(PlaneCommand::Tangent);
    d.fill(SlotValue::Face(face));
    d.fill(SlotValue::Base(
        planora_feature::planes::PlaneBase::Standard(StandardPlane::XZ),
    ));
    Rig::with_state(d, s)
}

#[test]
fn dragging_the_turn_arrow_turns_the_tangent_plane() {
    let mut r = tangent_rig(|s| {
        s.create_cylinder(10.0, 20.0).unwrap();
    });
    let GripShape::Angle { axis, value, .. } = r.grip() else {
        panic!("Drehpfeil erwartet (wie Fusion)")
    };
    assert_eq!(value, 0.0);
    assert!(
        axis.cross(planora_math::DVec3::Z).length() < 1e-9,
        "um die Zylinderachse: {axis:?}"
    );
    let p = r.grip_at();
    r.press(p);
    r.move_to(p + vec2(0.0, 150.0));
    r.release(p + vec2(0.0, 150.0));
    let a = r.value();
    assert!(a.abs() > 5.0 && a.abs() < 180.0, "{a}");
    assert_eq!((a * 10.0).round() / 10.0, a, "auf 0,1° gerundet");
    assert!(r.open, "das Fenster bleibt offen");
}

#[test]
fn tangent_grip_on_a_sphere_turns_about_its_axis() {
    let r = tangent_rig(|s| {
        s.create_sphere(10.0).unwrap();
    });
    let GripShape::Angle { axis, .. } = r.grip() else {
        panic!("Drehpfeil erwartet")
    };
    assert!(
        axis.cross(planora_math::DVec3::Z).length() < 1e-9,
        "um die Achse der Kugel: {axis:?}"
    );
}

#[test]
fn hot_grip_is_wider_larger_and_has_a_halo() {
    let (cold, hot) = (plane_grip::grip_look(false), plane_grip::grip_look(true));
    assert_eq!((cold.width, hot.width), (2.0, 4.0));
    assert!((hot.head_len - cold.head_len * 1.4).abs() < 1e-6);
    assert!((hot.disc - cold.disc * 1.4).abs() < 1e-6);
    assert_eq!(cold.halo_width, 0.0);
    assert!(hot.halo_width > hot.width);
}

/// Abschluss TP 7 E1 (C): Der Versatzpfeil beginnt beim getippten Versatz, nicht beim zuletzt
/// gezogenen: 10 getippt, dann ein Stück nach oben gezogen, ergibt etwas mehr als 10.
#[test]
fn offset_arrow_starts_at_the_typed_offset() {
    let mut d = PlaneDialog::new(PlaneCommand::TwoEdges);
    d.fill(SlotValue::Axis(AxisRef::Standard(StdAxis::X)));
    d.fill(SlotValue::Axis(AxisRef::Standard(StdAxis::Y)));
    let mut r = Rig::new(d);
    assert!(
        r.s.plane_pick.and_then(|p| p.grip).is_none(),
        "kein Hauptgriff"
    );
    r.d.plane_mut().unwrap().set_offset_text("10");
    r.frame(vec![]);
    let second = r.s.plane_pick.and_then(|p| p.second).expect("Versatzpfeil");
    let GripShape::Distance { value, .. } = second.shape else {
        panic!("Pfeil erwartet")
    };
    assert_eq!(value, 10.0, "der Pfeil kennt den getippten Versatz");
    let p = plane_grip::second_grip_point(&r.s, SCREEN).expect("Versatzpfeil im Bild");
    r.press(p);
    r.move_to(p - vec2(0.0, 20.0));
    r.release(p - vec2(0.0, 20.0));
    let offset = r.d.plane().unwrap().feature(&r.s).unwrap().0.offset;
    assert!(
        offset > 10.0 && offset < 20.0,
        "vom getippten Versatz aus gezogen: {offset}"
    );
}
