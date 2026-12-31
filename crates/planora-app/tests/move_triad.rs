//! Triade der freien Verschiebung (TP 9 E1, Messung O5 bis O10): Lage, Felder, Griffe und
//! Drehpunkt. Mit echten Zeigerereignissen durch Ansicht und Fenster im selben Kontext, 1920×1080.

mod common;

use egui::{Event, Key, Modifiers, PointerButton, Pos2, Rect, pos2, vec2};
use planora_app::detach::{self, DetachState, Place};
use planora_app::move_dialog::{MoveDialog, MoveDirection, MoveSlot, MoveType};
use planora_app::move_triad::{ANGLE_STEP_DEG, MoveTriad, grip_point};
use planora_app::plane_dialog::PlaneClick;
use planora_app::plane_grip::drag_step_mm;
use planora_app::sketch_triad::{Triad, TriadAxis, TriadPart, TriadPlane};
use planora_app::state::AppState;
use planora_app::{fonts, viewport};
use planora_feature::{CameraMode, FieldKey, StandardPlane};
use planora_math::{DMat4, DVec3};
use planora_project::config::DetachedWindow;
use planora_render::Pick;

const SCREEN: Rect = Rect {
    min: pos2(0.0, 0.0),
    max: pos2(1920.0, 1080.0),
};
const DISTANCES: [FieldKey; 3] = [FieldKey::X, FieldKey::Y, FieldKey::Z];
const ANGLES: [FieldKey; 3] = [FieldKey::WinkelX, FieldKey::WinkelY, FieldKey::WinkelZ];

fn v(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

fn near(a: DVec3, b: DVec3) -> bool {
    a.distance(b) < 1e-6
}

fn button(pos: Pos2, button: PointerButton, pressed: bool) -> Event {
    Event::PointerButton {
        pos,
        button,
        pressed,
        modifiers: Modifiers::default(),
    }
}

fn escape() -> Event {
    Event::Key {
        key: Key::Escape,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::default(),
    }
}

/// Quader „A“ (Kante 20, am Ursprung) und „B“ (Kante 10, daneben); keiner ist gewählt.
fn two_boxes() -> AppState {
    let mut s = AppState::new();
    s.create_box(DVec3::splat(20.0)).unwrap();
    s.create_box(DVec3::splat(10.0)).unwrap();
    s.select_single_body(None);
    s
}

fn low(s: &AppState, body: usize) -> DVec3 {
    s.body_extent(body).unwrap().min
}

struct Rig {
    ctx: egui::Context,
    s: AppState,
    time: f64,
    focused: bool,
    /// So weit vom Drehpunkt fassen die Tests einen Pfeil (mm, je nach Zoom).
    arm: f64,
}

impl Rig {
    /// Fenster mit den Körpern `chosen`; das Modell steht links neben dem Fenster.
    fn new(chosen: &[usize]) -> Rig {
        let ctx = egui::Context::default();
        ctx.set_fonts(fonts::definitions());
        let mut s = two_boxes();
        s.set_camera_mode(CameraMode::Perspective);
        *s.camera_mut() = planora_render::OrbitCamera::from_yaw_pitch(
            glam::Vec3::new(-42.0, 132.0, 0.0),
            340.0,
            0.4,
            0.5,
        );
        s.camera_mut().set_viewport(SCREEN.width(), SCREEN.height());
        s.set_body_selection(chosen.to_vec());
        s.move_dialog = Some(MoveDialog::new(&s));
        let mut r = Rig {
            ctx,
            s,
            time: 0.0,
            focused: true,
            arm: 12.0,
        };
        r.frame(vec![]);
        r.frame(vec![]);
        r
    }

    fn frame(&mut self, events: Vec<Event>) {
        self.time += 1.0 / 60.0;
        let raw = egui::RawInput {
            screen_rect: Some(SCREEN),
            time: Some(self.time),
            focused: self.focused,
            events,
            ..Default::default()
        };
        let s = &mut self.s;
        let out = self.ctx.run_ui(raw, |ui| {
            viewport::show_in(ui, s, None);
            show_dialog(ui.ctx(), s);
        });
        out.drop_without_applying_deltas();
    }

    fn d(&self) -> &MoveDialog {
        self.s.move_dialog.as_ref().expect("Fenster")
    }

    fn edit(&mut self, change: impl FnOnce(&mut MoveDialog, &AppState)) {
        let mut d = self.s.move_dialog.take().expect("Fenster");
        change(&mut d, &self.s);
        self.s.move_dialog = Some(d);
        self.frame(vec![]);
    }

    fn set(&mut self, key: FieldKey, text: &str) {
        self.edit(|d, s| d.set_text(s, key, text));
    }

    fn rect(&self) -> Rect {
        self.s.panes().active().rect
    }

    fn px(&self, p: DVec3) -> Pos2 {
        let rect = self.rect();
        let size = glam::Vec2::new(rect.width(), rect.height());
        let c = self.s.camera().project(p.as_vec3(), size).expect("im Bild");
        rect.min + vec2(c.x, c.y)
    }

    fn grip(&self, part: TriadPart) -> Pos2 {
        grip_point(&self.s, self.rect(), part).expect("Griff im Bild")
    }

    fn press(&mut self, p: Pos2) {
        self.time += 1.0;
        self.frame(vec![Event::PointerMoved(p)]);
        self.frame(vec![button(p, PointerButton::Primary, true)]);
    }

    fn move_to(&mut self, p: Pos2) {
        self.frame(vec![Event::PointerMoved(p)]);
    }

    fn release(&mut self, p: Pos2) {
        self.frame(vec![button(p, PointerButton::Primary, false)]);
        self.frame(vec![]);
    }

    fn click(&mut self, p: Pos2) {
        self.press(p);
        self.release(p);
    }

    fn origin(&self) -> DVec3 {
        self.d().triad().shown().origin
    }

    /// Fasst den Pfeil `a` und zieht ihn um etwa `mm` weiter; die Taste bleibt unten.
    fn pull(&mut self, a: TriadAxis, mm: f64) {
        let t = self.d().triad().shown();
        let at = t.origin + t.axis(a) * self.arm;
        self.press(self.px(at));
        self.move_to(self.px(at + t.axis(a) * mm));
    }

    fn drag(&mut self, a: TriadAxis, mm: f64) {
        self.pull(a, mm);
        let p = self.ctx.input(|i| i.pointer.latest_pos()).unwrap();
        self.release(p);
    }

    /// Fasst den Drehgriff `a` in seiner Mitte und dreht ihn um etwa `deg` weiter.
    fn turn(&mut self, a: TriadAxis, deg: f64) {
        let t = self.d().triad().shown();
        let (u, w) = match a {
            TriadAxis::X => (TriadAxis::Y, TriadAxis::Z),
            TriadAxis::Y => (TriadAxis::Z, TriadAxis::X),
            TriadAxis::Z => (TriadAxis::X, TriadAxis::Y),
        };
        let arm = (t.axis(u) + t.axis(w)).normalize() * 15.0;
        self.press(self.grip(TriadPart::Handle(a)));
        let q = glam::DQuat::from_axis_angle(t.axis(a), deg.to_radians());
        let p = self.px(t.origin + q * arm);
        self.move_to(p);
        self.release(p);
    }

    fn number(&self, key: FieldKey) -> f64 {
        let text = self.d().text(&self.s, key);
        let text = text.split(' ').next().unwrap().replace(',', ".");
        text.parse().unwrap_or_else(|_| panic!("Zahl: {text}"))
    }

    fn numbers(&self) -> [f64; 6] {
        let [a, b, c] = DISTANCES.map(|k| self.number(k));
        let [x, y, z] = ANGLES.map(|k| self.number(k));
        [a, b, c, x, y, z]
    }

    fn total(&self) -> DMat4 {
        self.d().preview(&self.s).unwrap()
    }
}

/// Zeigt das Fenster wie die App.
fn show_dialog(ctx: &egui::Context, s: &mut AppState) {
    if let Some(mut d) = s.move_dialog.take()
        && d.show(ctx, s)
    {
        s.move_dialog = Some(d);
    }
}

// ---- Lage der Triade --------------------------------------------------------------------------

#[test]
fn a_click_puts_the_triad_there_with_the_face_normal() {
    let mut r = Rig::new(&[]);
    let part = TriadPart::Axis(TriadAxis::X);
    assert_eq!(grip_point(&r.s, r.rect(), part), None, "ohne Körper keine");
    r.click(r.px(v(12.0, 7.0, 20.0)));
    assert_eq!(r.d().bodies().len(), 1);
    let t = r.d().triad().shown();
    assert!(t.origin.distance(v(12.0, 7.0, 20.0)) < 0.01, "{t:?}");
    assert!((t.origin.z - 20.0).abs() < 1e-9, "genau in der Fläche");
    assert!(near(t.axis(TriadAxis::Z), DVec3::Z));
    assert_eq!(r.total(), DMat4::IDENTITY, "der Körper bleibt stehen");
    // Ein weiterer Körper lässt sie, wo sie ist, auch wenn der erste danach entfällt.
    let b = low(&r.s, 1);
    r.click(r.px(b + v(5.0, 5.0, 10.0)));
    assert_eq!(r.d().bodies().len(), 2);
    assert_eq!(r.origin(), t.origin);
    r.click(r.px(v(3.0, 17.0, 20.0)));
    assert_eq!(r.d().bodies(), [r.s.bodies[1].source]);
    assert_eq!(r.origin(), t.origin);
    // Der Typwechsel stellt sie auf die Ecke.
    r.edit(|d, s| {
        d.set_type(s, MoveType::Rotate);
        d.set_type(s, MoveType::Free);
    });
    assert!(near(r.origin(), b));
}

#[test]
fn preselection_uses_the_low_corner_of_the_first_body() {
    let mut r = Rig::new(&[0, 1]);
    let (a, b) = (low(&r.s, 0), low(&r.s, 1));
    let t = r.d().triad().shown();
    assert!(near(t.origin, a));
    assert_eq!(t.rot, glam::DQuat::IDENTITY);
    // Ohne Bewegung folgt sie dem Körper, der jetzt der erste ist.
    let body = |j| PlaneClick::View(Pick::Body(j));
    r.edit(|d, s| assert!(d.take_click(s, body(0))));
    assert!(near(r.origin(), b));
    // Nach einer Bewegung bleibt sie.
    r.edit(|d, s| assert!(d.take_click(s, body(0))));
    r.set(FieldKey::X, "5");
    r.edit(|d, s| assert!(d.take_click(s, body(1))));
    assert!(near(r.origin(), b + v(5.0, 0.0, 0.0)));
}

/// Nur die freie Verschiebung hat eine Triade: In den anderen Typen lässt das Ab- und Anwählen
/// des Körpers in der Ansicht die Zahlen stehen.
#[test]
fn picking_the_body_again_keeps_the_component_fields() {
    let mut r = Rig::new(&[0]);
    r.edit(|d, s| {
        d.set_type(s, MoveType::Translate);
        d.set_direction(MoveDirection::Component);
        d.set_active(MoveSlot::Bodies);
    });
    r.set(FieldKey::X, "5");
    let pose = r.total();
    r.click(r.px(v(12.0, 7.0, 20.0)));
    assert!(r.d().bodies().is_empty());
    assert_eq!(r.number(FieldKey::X), 5.0, "abgewählt");
    r.click(r.px(v(12.0, 7.0, 20.0)));
    assert_eq!(r.d().bodies(), [r.s.bodies[0].source]);
    assert_eq!(r.number(FieldKey::X), 5.0, "wieder gewählt");
    assert_eq!(r.total(), pose);
    // Zurück zur freien Verschiebung: Alles beginnt neu, die Triade an der Ecke.
    r.edit(|d, s| d.set_type(s, MoveType::Free));
    assert_eq!(r.numbers(), [0.0; 6]);
    assert!(near(r.origin(), DVec3::ZERO));
}

#[test]
fn picking_the_body_again_keeps_the_position() {
    let mut r = Rig::new(&[0, 1]);
    r.edit(|d, s| {
        d.set_type(s, MoveType::PointToPosition);
        d.set_active(MoveSlot::Point);
    });
    r.click(r.px(v(20.0, 20.0, 20.0)));
    assert_eq!(DISTANCES.map(|k| r.number(k)), [20.0; 3], "Punkt gewählt");
    r.set(FieldKey::Z, "45");
    let pose = r.total();
    r.edit(|d, _| d.set_active(MoveSlot::Bodies));
    let (a, b) = (v(12.0, 7.0, 20.0), low(&r.s, 1) + v(5.0, 5.0, 10.0));
    for (at, left) in [(a, 1), (b, 0), (a, 1), (b, 2)] {
        r.click(r.px(at));
        assert_eq!(r.d().bodies().len(), left);
        assert_eq!(DISTANCES.map(|k| r.number(k)), [20.0, 20.0, 45.0]);
        assert_eq!(r.total(), pose);
    }
    // Der Typwechsel hin und zurück nimmt Punkt und Zahlen zusammen weg: OK ist gesperrt.
    r.edit(|d, s| {
        d.set_type(s, MoveType::Free);
        d.set_type(s, MoveType::PointToPosition);
    });
    assert!(r.d().preview(&r.s).is_err());
    assert!(!r.d().ready(&r.s));
}

#[test]
fn only_a_free_move_shows_the_triad() {
    let mut r = Rig::new(&[0]);
    let part = TriadPart::Handle(TriadAxis::Z);
    assert!(grip_point(&r.s, r.rect(), part).is_some());
    for kind in &MoveType::ALL[1..] {
        r.edit(|d, s| d.set_type(s, *kind));
        assert_eq!(grip_point(&r.s, r.rect(), part), None, "{kind:?}");
    }
}

#[test]
fn fields_count_along_the_triad() {
    let mut r = Rig::new(&[]);
    // Fläche x = 20: Z der Triade zeigt nach +X.
    r.click(r.px(v(20.0, 7.0, 12.0)));
    let t = r.d().triad().shown();
    assert!(near(t.axis(TriadAxis::Z), DVec3::X), "{t:?}");
    r.set(FieldKey::Z, "2*2");
    assert!(near(
        r.total().transform_point3(DVec3::ZERO),
        v(4.0, 0.0, 0.0)
    ));
    assert!(near(r.origin(), t.origin + v(4.0, 0.0, 0.0)), "wandert mit");
    r.set(FieldKey::WinkelZ, "90");
    // Gedreht wird um +X durch die Triade.
    let p = r.total().transform_point3(t.origin + DVec3::Y);
    assert!(near(p, t.origin + v(4.0, 0.0, 1.0)), "{p}");
}

// ---- Griffe -----------------------------------------------------------------------------------

#[test]
fn drag_step_follows_the_zoom() {
    for (units, step) in [
        (0.08, 1.0),
        (0.1, 2.0),
        (1.0, 20.0),
        (0.2, 5.0),
        (0.4, 5.0),
        (0.008, 0.1),
        (8.0, 100.0),
        (f64::NAN, 1.0),
        (0.0, 1.0),
    ] {
        assert_eq!(drag_step_mm(units), step, "{units} mm je Pixel");
    }
}

#[test]
fn dragging_snaps_to_one_millimetre_and_five_degrees() {
    assert_eq!(ANGLE_STEP_DEG, 5.0);
    for a in TriadAxis::ALL {
        let mut r = Rig::new(&[0]);
        // Näher heran: 0,1 bis 0,16 mm je Pixel ergeben die Stufe 1 mm.
        r.arm = 5.0;
        r.s.camera_mut().distance = 150.0;
        r.s.camera_mut().target = glam::Vec3::new(-13.0, 63.0, 0.0);
        r.frame(vec![]);
        r.drag(a, 6.3);
        let mut want = [0.0; 6];
        want[TriadAxis::ALL.iter().position(|b| *b == a).unwrap()] = 6.0;
        assert_eq!(r.numbers(), want, "Pfeil {a:?}");
        assert!(r.s.move_preview.is_some());

        let mut r = Rig::new(&[0]);
        r.turn(a, 37.0);
        let mut want = [0.0; 6];
        want[3 + TriadAxis::ALL.iter().position(|b| *b == a).unwrap()] = 35.0;
        assert_eq!(r.numbers(), want, "Drehgriff {a:?}");
        assert!(near(r.origin(), DVec3::ZERO), "um den Drehpunkt");
    }
}

#[test]
fn a_plane_drags_both_axes() {
    for (plane, by, zero) in [
        (TriadPlane::Xy, v(10.0, 20.0, 0.0), 2),
        (TriadPlane::Yz, v(0.0, 10.0, 20.0), 0),
        (TriadPlane::Zx, v(20.0, 0.0, 10.0), 1),
    ] {
        let mut r = Rig::new(&[0]);
        let from = r.grip(TriadPart::Plane(plane));
        r.press(from);
        let to = from + (r.px(by) - r.px(DVec3::ZERO));
        r.move_to(to);
        r.release(to);
        let got = r.total().transform_point3(DVec3::ZERO);
        // Das Raster ist hier 1 bis 2 mm, dazu die Perspektive.
        assert!(got.distance(by) < 3.0, "{plane:?}: {got}");
        assert_eq!(got.to_array()[zero], 0.0, "{plane:?}");
        for c in got.to_array() {
            assert_eq!(c.fract(), 0.0, "{plane:?}: {got}");
        }
    }
}

/// Der Griff liegt über dem Körper: Der Klick nimmt nicht den Körper aus der Auswahl.
#[test]
fn a_handle_wins_over_the_body_behind_it() {
    let mut r = Rig::new(&[]);
    r.click(r.px(v(12.0, 7.0, 20.0)));
    let before = r.d().triad().shown();
    let p = r.px(before.origin + before.axis(TriadAxis::X) * 5.0);
    assert!(
        r.s.face_point_under(glam::Vec2::new(p.x, p.y), glam::Vec2::new(1920.0, 1080.0))
            .is_some()
    );
    r.click(p);
    assert_eq!(r.d().bodies().len(), 1);
    assert_eq!(r.d().triad().shown(), before);
    assert_eq!(r.numbers(), [0.0; 6], "ein bloßer Klick bewegt nichts");
}

#[test]
fn the_next_handle_starts_at_zero_and_keeps_the_pose() {
    let mut r = Rig::new(&[0]);
    r.turn(TriadAxis::Z, 90.0);
    assert_eq!(r.number(FieldKey::WinkelZ), 90.0);
    let turned = r.total();
    // Das Loslassen allein leert nichts, erst der nächste Griff.
    r.drag(TriadAxis::X, 10.0);
    let x = r.number(FieldKey::X);
    assert!(x > 5.0, "{x}");
    assert_eq!(r.numbers(), [x, 0.0, 0.0, 0.0, 0.0, 0.0]);
    // X der Triade zeigt jetzt nach +Y.
    let want = DMat4::from_translation(v(0.0, x, 0.0)) * turned;
    assert!(r.total().abs_diff_eq(want, 1e-9));
    // OK macht daraus einen Schritt.
    let steps = r.s.document.features().len();
    let mut d = r.s.move_dialog.take().unwrap();
    let done = d.ok(&mut r.s).unwrap();
    assert_eq!(r.s.document.features().len(), steps + 1);
    let j = r.s.body_index(done[0]).unwrap();
    assert!(near(low(&r.s, j), v(-20.0, x, 0.0)));
}

/// Viele Griffe nacheinander: Die Lage ist das Produkt aller Schritte im Anfangssystem der Triade
/// (`F · L1 · … · Ln · F⁻¹`), die Drehungen bleiben Drehungen.
#[test]
fn a_hundred_handles_keep_the_pose_rigid() {
    let start = Triad {
        origin: v(12.0, -7.0, 30.0),
        rot: glam::DQuat::from_axis_angle(v(1.0, 2.0, -0.5).normalize(), 0.7),
        ..Triad::default()
    };
    let mut m = MoveTriad {
        triad: start,
        ..MoveTriad::default()
    };
    let frame = DMat4::from_rotation_translation(start.rot, start.origin);
    let mut steps = DMat4::IDENTITY;
    for i in 0..100 {
        let f = f64::from(i);
        let d = v(f % 7.0 - 3.0, f % 5.0 - 1.0, f % 3.0);
        let deg = [f % 11.0 * 5.0, f % 13.0 * -5.0, f % 17.0 * 5.0];
        m.live = m.motion(d, deg);
        let [x, y, z] = deg.map(f64::to_radians);
        steps *= DMat4::from_translation(d)
            * DMat4::from_rotation_x(x)
            * DMat4::from_rotation_y(y)
            * DMat4::from_rotation_z(z);
        m.commit_handle();
        assert_eq!(m.live, DMat4::IDENTITY);
    }
    let want = frame * steps * frame.inverse();
    assert!(m.total().abs_diff_eq(want, 1e-8), "{} {want}", m.total());
    let turn = glam::DMat3::from_mat4(m.done);
    let unit = turn.transpose() * turn;
    assert!(unit.abs_diff_eq(glam::DMat3::IDENTITY, 1e-12), "{unit}");
    assert!((turn.determinant() - 1.0).abs() < 1e-12);
    assert!((m.triad.rot.length() - 1.0).abs() < 1e-12);
    assert!(m.triad.origin.distance(want.transform_point3(start.origin)) < 1e-8);
}

#[test]
fn copy_locks_after_a_free_motion() {
    let mut r = Rig::new(&[0]);
    assert!(!r.d().copy_locked());
    r.drag(TriadAxis::X, 10.0);
    assert!(r.d().copy_locked());
    // Auch wenn die Bewegung schon übernommen ist und die Felder auf 0 stehen oder ungültig sind.
    r.turn(TriadAxis::Z, 30.0);
    r.set(FieldKey::WinkelZ, "0");
    assert!(r.d().copy_locked());
    r.set(FieldKey::WinkelZ, "x");
    assert!(r.d().copy_locked());
    assert!(r.s.move_preview.is_some(), "die früheren Griffe gelten");
}

#[test]
fn a_drag_is_cancelled_by_escape() {
    for way in ["Esc", "Rechtsklick", "Fokus"] {
        let mut r = Rig::new(&[0]);
        r.set(FieldKey::Y, "7");
        let (pose, numbers) = (r.total(), r.numbers());
        r.pull(TriadAxis::X, 20.0);
        assert_ne!(r.total(), pose, "{way}: im Zug");
        let p = r.ctx.input(|i| i.pointer.latest_pos()).unwrap();
        match way {
            "Esc" => r.frame(vec![escape()]),
            "Fokus" => {
                r.focused = false;
                r.frame(vec![Event::WindowFocused(false)]);
                r.focused = true;
            }
            _ => {
                r.frame(vec![button(p, PointerButton::Secondary, true)]);
                assert!(r.s.marking.is_none(), "kein Markierungsmenü");
                r.frame(vec![button(p, PointerButton::Secondary, false)]);
            }
        }
        assert_eq!(r.total(), pose, "{way}");
        assert_eq!(r.numbers(), numbers, "{way}");
        // Der noch gedrückte Zeiger bewegt nichts mehr, das Loslassen wählt nichts.
        r.move_to(p + vec2(40.0, 10.0));
        r.release(p + vec2(40.0, 10.0));
        assert_eq!(r.total(), pose, "{way}");
        assert_eq!(r.d().bodies().len(), 1, "{way}");
        assert!(r.s.marking.is_none(), "{way}");
        // Danach greift der nächste Zug wieder, und Esc ohne Zug schließt das Fenster.
        r.drag(TriadAxis::X, 20.0);
        assert_ne!(r.total(), pose, "{way}");
        r.frame(vec![escape()]);
        assert!(r.s.move_dialog.is_none(), "{way}");
        assert!(r.s.move_preview.is_none(), "{way}");
    }
}

/// Neben den Griffen öffnet der Rechtsklick weiter das Markierungsmenü.
#[test]
fn a_right_click_elsewhere_opens_the_marking_menu() {
    let mut r = Rig::new(&[0]);
    let p = pos2(200.0, 900.0);
    r.frame(vec![Event::PointerMoved(p)]);
    r.frame(vec![button(p, PointerButton::Secondary, true)]);
    r.frame(vec![button(p, PointerButton::Secondary, false)]);
    assert!(r.s.marking.is_some());
}

#[test]
fn handles_work_in_parallel_and_split_views() {
    let mut r = Rig::new(&[0]);
    r.s.set_camera_mode(CameraMode::Orthographic);
    r.frame(vec![]);
    r.drag(TriadAxis::Y, 20.0);
    let y = r.number(FieldKey::Y);
    assert!((y - 20.0).abs() <= 2.0, "{y}");

    r.s.split_view_four();
    r.frame(vec![]);
    r.frame(vec![]);
    assert_eq!(r.s.panes().panes().len(), 4);
    assert!(r.rect().width() < 1000.0);
    // Das aktive Viertel zeigt die Triade frei neben dem Fenster in der Mitte.
    let before = r.total();
    let t = r.d().triad().shown();
    let len = |a: TriadAxis| r.grip(TriadPart::Axis(a)).distance(r.px(t.origin));
    let axis = TriadAxis::ALL
        .into_iter()
        .max_by(|a, b| len(*a).total_cmp(&len(*b)))
        .unwrap();
    let (from, tip) = (r.px(t.origin), r.grip(TriadPart::Axis(axis)));
    // Parallelprojektion: Bildpunkte je mm entlang des Pfeils und quer zum Blick.
    let per_mm = |a: TriadAxis| f64::from(r.px(t.origin + t.axis(a) * 10.0).distance(from)) / 10.0;
    let across = (TriadAxis::ALL
        .map(|a| per_mm(a).powi(2))
        .iter()
        .sum::<f64>()
        / 2.0)
        .sqrt();
    let (way, step) = (
        f64::from(tip.distance(from)) / per_mm(axis),
        drag_step_mm(1.0 / across),
    );
    let at = from + (tip - from) * 0.95;
    r.press(at);
    r.move_to(at + (tip - from));
    r.release(at + (tip - from));
    // Der Pfeil folgt dem Zeiger bis auf eine halbe Stufe; die anderen Felder bleiben auf 0.
    let i = TriadAxis::ALL.iter().position(|a| *a == axis).unwrap();
    let mut got = r.numbers();
    assert!(
        (got[i] - way).abs() <= step * 0.55,
        "{got:?} statt {way}, Stufe {step}"
    );
    let want = DMat4::from_translation(t.axis(axis) * got[i]) * before;
    assert!(r.total().abs_diff_eq(want, 1e-9), "Griff im Viertel");
    got[i] = 0.0;
    assert_eq!(got, [0.0; 6]);
}

// ---- Drehpunkt --------------------------------------------------------------------------------

#[test]
fn set_pivot_moves_the_triad_not_the_body() {
    let mut r = Rig::new(&[0]);
    // Der Körper steht in der Vorschau 30 mm höher.
    r.set(FieldKey::Z, "30");
    let pose = r.total();
    r.edit(|d, _| d.set_active(MoveSlot::Pivot));
    // Die Ecke, wo man sie sieht; ein Griff nimmt den Zeiger dabei nicht.
    r.click(r.px(v(20.0, 20.0, 50.0)));
    let t = r.d().triad().shown();
    assert!(near(t.origin, v(20.0, 20.0, 50.0)), "{t:?}");
    assert!(r.total().abs_diff_eq(pose, 1e-12), "der Körper bleibt");
    assert_eq!(r.numbers(), [0.0; 6]);
    assert_eq!(r.d().active(), MoveSlot::Pivot, "bis zum Haken");
    // Auch an einem anderen Körper; an der alten Stelle steht A nicht mehr.
    let b = low(&r.s, 1) + v(10.0, 10.0, 10.0);
    r.click(r.px(b));
    assert!(near(r.origin(), b));
    r.click(r.px(v(0.0, 20.0, 20.0)));
    assert!(near(r.origin(), b), "die alte Ecke trifft nichts");
    // Die nächste Drehung geht um den neuen Drehpunkt.
    r.edit(|d, _| d.set_active(MoveSlot::Bodies));
    r.set(FieldKey::WinkelZ, "90");
    assert!(near(
        r.total()
            .transform_point3(pose.inverse().transform_point3(b)),
        b
    ));
}

/// Dreht die Vorschau den Körper, gehen die Achsen des Drehpunkts mit.
#[test]
fn a_pivot_on_a_turned_body_has_its_axes() {
    let mut r = Rig::new(&[0]);
    r.set(FieldKey::WinkelX, "90");
    // Der Deckel (Normale +Z) zeigt nach −Y, seine Mitte liegt bei (10, −20, 10).
    let m = r.total();
    let center = m.transform_point3(v(10.0, 10.0, 20.0));
    assert!(near(center, v(10.0, -20.0, 10.0)), "{center}");
    // Eine Seite, die zur Kamera zeigt: x = 20, Mitte (20, −10, 10).
    r.edit(|d, _| d.set_active(MoveSlot::Pivot));
    let side = m.transform_point3(v(20.0, 10.0, 10.0));
    r.click(r.px(side));
    let t = r.d().triad().shown();
    assert!(near(t.origin, side), "{t:?}");
    assert!(near(t.axis(TriadAxis::Z), DVec3::X), "{t:?}");
    // X der Fläche im Dokument ist senkrecht zu ihrer Normale, gedreht mit dem Körper.
    assert!(t.axis(TriadAxis::X).dot(DVec3::X).abs() < 1e-9);
    assert!(r.total().abs_diff_eq(m, 1e-12));
}

/// Mit „Kopie erstellen“ stehen Original und Vorschau im Bild: Beide sind wählbar.
#[test]
fn a_copy_offers_both_places_for_the_pivot() {
    let mut r = Rig::new(&[0]);
    r.edit(|d, _| d.set_copy(true));
    r.set(FieldKey::Z, "40");
    r.edit(|d, _| d.set_active(MoveSlot::Pivot));
    for z in [20.0, 60.0, 20.0] {
        let p = v(20.0, 20.0, z);
        r.click(r.px(p));
        assert!(near(r.origin(), p), "{:?} statt {p}", r.origin());
    }
}

/// Die übrigen Felder wählen weiter an der Stelle im Dokument.
#[test]
fn other_fields_pick_the_body_at_its_old_place() {
    let mut r = Rig::new(&[0]);
    r.edit(|d, s| {
        d.set_type(s, MoveType::Translate);
        d.set_text(s, FieldKey::Z, "60");
    });
    assert!(r.s.move_preview.is_some());
    r.click(r.px(v(12.0, 7.0, 20.0)));
    assert!(r.d().bodies().is_empty(), "A ist abgewählt");
}

#[test]
fn a_base_plane_is_no_pivot() {
    let mut r = Rig::new(&[0]);
    let before = r.origin();
    r.edit(|d, s| {
        d.set_active(MoveSlot::Pivot);
        assert!(!d.take_click(s, PlaneClick::Standard(StandardPlane::XY)));
        assert!(d.error().is_some());
    });
    assert_eq!(r.origin(), before);
}

// ---- Abgedocktes Fenster ----------------------------------------------------------------------

/// Die Triade zieht auch bei abgedocktem Fenster; Esc dort nimmt im Zug nur den Zug zurück.
#[test]
fn the_triad_works_with_a_detached_window() {
    let r = Rig::new(&[0]);
    let mut s = r.s;
    let place = Place::Dialog("move_bodies");
    let id = detach::viewport_id(place);
    let mut state = DetachState::default();
    state.set(
        place,
        DetachedWindow {
            x: 200.0,
            y: 150.0,
            width: 480.0,
            height: 500.0,
        },
    );
    let mut screen = common::Screen::with_viewports(SCREEN.width(), SCREEN.height());
    let mut frame = |screen: &mut common::Screen, s: &mut AppState, events, child: Vec<Event>| {
        screen.queue_child(id, child);
        screen.frame_ui(events, &mut |ui| {
            let ctx = ui.ctx().clone();
            detach::install(&ctx, &mut state);
            viewport::show_in(ui, s, None);
            show_dialog(&ctx, s);
            detach::uninstall(&ctx, &mut state);
        });
    };
    for _ in 0..4 {
        frame(&mut screen, &mut s, vec![], vec![]);
    }
    assert!(!screen.child_seen(id).is_empty(), "abgedockt");
    let part = TriadPart::Axis(TriadAxis::Y);
    let tip = grip_point(&s, s.panes().active().rect, part).expect("Pfeil");
    let to = tip + vec2(60.0, 20.0);
    let moved = |s: &AppState| s.move_preview.is_some();
    frame(&mut screen, &mut s, vec![Event::PointerMoved(tip)], vec![]);
    let down = button(tip, PointerButton::Primary, true);
    frame(&mut screen, &mut s, vec![down], vec![]);
    frame(&mut screen, &mut s, vec![Event::PointerMoved(to)], vec![]);
    assert!(moved(&s), "Zug");
    frame(&mut screen, &mut s, vec![], vec![escape()]);
    assert!(s.move_dialog.is_some(), "Esc nimmt nur den Zug zurück");
    assert!(!moved(&s));
    let up = button(to, PointerButton::Primary, false);
    frame(&mut screen, &mut s, vec![up], vec![]);
    frame(&mut screen, &mut s, vec![], vec![]);
    frame(&mut screen, &mut s, vec![], vec![escape()]);
    assert!(s.move_dialog.is_none(), "ohne Zug schließt Esc");
}
