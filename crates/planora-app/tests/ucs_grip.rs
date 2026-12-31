//! TP 7 E3, Task 6: Griffe des Fensters „Benutzerkoordinatensystem (BKS)“ in der Ansicht: drei
//! Pfeile für den Versatz, drei Bögen für die Winkel. Mit echten Zeigerereignissen durch Ansicht
//! und Fenster im selben Kontext, 1920×1080.

mod common;

use egui::{Event, Key, Modifiers, PointerButton, Pos2, Rect, pos2, vec2};
use glam::DQuat;
use planora_app::sketch_triad::{TriadAxis, TriadPart};
use planora_app::snap_pick::snap_candidates;
use planora_app::state::AppState;
use planora_app::testing::{point_strokes, ucs_strokes};
use planora_app::ucs_dialog::{UcsDialog, UcsSlot};
use planora_app::{fonts, ucs_grip, viewport};
use planora_feature::planes::PointRef;
use planora_feature::{FeatureKind, FieldKey, SnapRef};
use planora_math::{DVec3, Frame};
use planora_render::{EdgeRef, Pick};

const SCREEN: Rect = Rect {
    min: pos2(0.0, 0.0),
    max: pos2(1920.0, 1080.0),
};
const ANGLES: [FieldKey; 3] = [FieldKey::WinkelX, FieldKey::WinkelY, FieldKey::WinkelZ];
const OFFSETS: [FieldKey; 3] = [FieldKey::VersatzX, FieldKey::VersatzY, FieldKey::VersatzZ];
/// Stelle auf dem Pfeil, an der die Tests greifen (mm vom Ursprung).
const ON_ARROW: f64 = 16.0;

fn v(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

fn button(pos: Pos2, button: PointerButton, pressed: bool) -> Event {
    Event::PointerButton {
        pos,
        button,
        pressed,
        modifiers: Modifiers::default(),
    }
}

fn axis(f: &Frame, k: usize) -> DVec3 {
    [f.x, f.y, f.z][k]
}

struct Rig {
    ctx: egui::Context,
    s: AppState,
    d: UcsDialog,
    open: bool,
    modifiers: Modifiers,
}

impl Rig {
    /// Quader 40×30×20 am Ursprung und das Fenster ohne Fangpunkt.
    fn empty() -> Rig {
        let ctx = egui::Context::default();
        ctx.set_fonts(fonts::definitions());
        let mut s = AppState::new();
        s.create_box(v(40.0, 30.0, 20.0)).unwrap();
        s.set_camera_mode(planora_feature::CameraMode::Perspective);
        // Das Modell links im Bild: Die Mitte gehört dem Fenster. Der Blick so, dass in allen
        // Lagen der Tests jeder Griff frei neben den anderen und der Mitte steht.
        *s.camera_mut() = planora_render::OrbitCamera::from_yaw_pitch(
            glam::Vec3::new(-182.0, 31.0, 0.0),
            400.0,
            1.4,
            0.5,
        );
        s.camera_mut().set_viewport(SCREEN.width(), SCREEN.height());
        let mut r = Rig {
            ctx,
            s,
            d: UcsDialog::new(),
            open: true,
            modifiers: Modifiers::default(),
        };
        r.frame(vec![]);
        r
    }

    fn new(snap: SnapRef) -> Rig {
        let mut r = Rig::empty();
        assert!(r.d.take_snap(&r.s, snap));
        r.frame(vec![]);
        r.frame(vec![]);
        r
    }

    fn origin() -> Rig {
        Rig::new(SnapRef::Point(PointRef::Origin))
    }

    fn frame(&mut self, mut events: Vec<Event>) {
        events.insert(0, Event::ModifiersChanged(self.modifiers));
        let raw = egui::RawInput {
            screen_rect: Some(SCREEN),
            events,
            ..Default::default()
        };
        let (s, d, open) = (&mut self.s, &mut self.d, &mut self.open);
        let out = self.ctx.run_ui(raw, |ui| {
            viewport::show_in(ui, s, None);
            *open = d.show(ui.ctx(), s);
        });
        out.drop_without_applying_deltas();
    }

    fn set(&mut self, key: FieldKey, text: &str) {
        self.d.set_text(key, text);
        self.frame(vec![]);
    }

    fn stages(&self) -> [Frame; 4] {
        self.s.ucs_grip.as_ref().expect("Griffe").stages
    }

    fn px(&self, p: DVec3) -> Pos2 {
        let c = self
            .s
            .camera()
            .project(
                p.as_vec3(),
                glam::Vec2::new(SCREEN.width(), SCREEN.height()),
            )
            .expect("im Bild");
        let c = pos2(c.x, c.y);
        assert!(
            c.x < 600.0 && SCREEN.contains(c),
            "frei neben dem Fenster: {c:?}"
        );
        c
    }

    /// Mitte des Bogens um die Achse `k`.
    fn arc(&self, k: usize) -> Pos2 {
        let p = ucs_grip::grip_point(&self.s, SCREEN, TriadPart::Handle(TriadAxis::ALL[k]));
        p.expect("Bogen im Bild")
    }

    /// Bildpunkt, auf den der Zeiger beim Bogen `k` zeigt, wenn er von der Mitte des Bogens aus
    /// um `deg` weitergedreht ist (Lage der Stufen `st` beim Greifen).
    fn turned(&self, st: &[Frame; 4], k: usize, deg: f64) -> Pos2 {
        let f = &st[k + 1];
        let arm = (axis(f, (k + 1) % 3) + axis(f, (k + 2) % 3)).normalize() * 18.0;
        let q = DQuat::from_axis_angle(axis(&st[k], k), deg.to_radians());
        self.px(f.origin + q * arm)
    }

    fn press(&mut self, p: Pos2) {
        self.frame(vec![Event::PointerMoved(p)]);
        self.frame(vec![button(p, PointerButton::Primary, true)]);
    }

    fn move_to(&mut self, p: Pos2) {
        self.frame(vec![Event::PointerMoved(p)]);
        self.frame(vec![]);
    }

    fn release(&mut self, p: Pos2) {
        self.frame(vec![button(p, PointerButton::Primary, false)]);
        self.frame(vec![]);
    }

    fn esc(&mut self) {
        self.frame(vec![Event::Key {
            key: Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::default(),
        }]);
    }

    /// Greift den Pfeil `k`; liefert den Punkt der Welt, an dem er gefasst ist.
    fn grab_arrow(&mut self, k: usize) -> DVec3 {
        let f = self.stages()[0];
        let at = f.origin + axis(&f, k) * ON_ARROW;
        let p = self.px(at);
        self.press(p);
        let part = TriadPart::Axis(TriadAxis::ALL[k]);
        assert_eq!(self.part(), Some(part), "Pfeil {k} gefasst");
        at
    }

    fn part(&self) -> Option<TriadPart> {
        self.s.ucs_grip.as_ref()?.drag.map(|d| d.part)
    }

    fn values(&self) -> [f64; 6] {
        let (uf, _) = self.d.definition(&self.s).unwrap();
        let ([a, b, c], [x, y, z]) = (uf.angles, uf.offsets);
        [a, b, c, x, y, z]
    }

    fn expect(&self, want: [f64; 6]) {
        let got = self.values();
        let same = got.iter().zip(&want).all(|(a, b)| (a - b).abs() < 0.05);
        assert!(same, "{got:?} statt {want:?}");
    }
}

/// Kante von (40,30,0) nach (0,30,0), Mitte (Fall U2).
fn edge_middle(s: &AppState) -> SnapRef {
    let edges = s.bodies[0].solid.edges.iter();
    edges
        .flat_map(|(edge, _)| snap_candidates(s, &Pick::Edge(EdgeRef { body: 0, edge })))
        .find(|h| h.pos.distance(v(20.0, 30.0, 0.0)) < 1e-6)
        .expect("Kantenmitte")
        .snap
}

#[test]
fn grips_wait_for_the_snap_point_and_replace_the_preview_triad() {
    let mut r = Rig::empty();
    assert!(r.s.ucs_grip.is_none(), "ohne Fangpunkt kein Griff");
    assert!(
        r.d.take_snap(&r.s, SnapRef::Point(PointRef::Origin)),
        "Fangpunkt"
    );
    r.frame(vec![]);
    assert!(r.s.ucs_grip.is_some());
    assert!(ucs_strokes(&r.s, SCREEN).is_empty(), "nicht doppelt");
    // Ein ungültiges Feld: keine Lage, keine Griffe.
    r.set(FieldKey::WinkelX, "abc");
    assert!(r.s.ucs_grip.is_none());
    UcsDialog::finish(&mut r.s);
    assert!(r.s.ucs_grip.is_none());
}

#[test]
fn an_arrow_changes_only_its_offset_along_the_axes_before_the_angles() {
    for k in 0..3 {
        let mut r = Rig::origin();
        for (key, text) in ANGLES.into_iter().zip(["30", "40", "50"]) {
            r.set(key, text);
        }
        for (key, text) in OFFSETS.into_iter().zip(["1", "2", "3"]) {
            r.set(key, text);
        }
        let dir = [DVec3::X, DVec3::Y, DVec3::Z][k];
        let at = r.grab_arrow(k);
        // Schritt an diesem Zoom: 5 mm.
        for to in [10.0, -5.0] {
            let by = to - [1.0, 2.0, 3.0][k];
            let p = r.px(at + dir * by);
            r.move_to(p);
            let mut want = [30.0, 40.0, 50.0, 1.0, 2.0, 3.0];
            want[3 + k] += by;
            r.expect(want);
            // Der Griff läuft mit.
            let o = r.stages()[0].origin;
            assert!(o.distance(v(1.0, 2.0, 3.0) + dir * by) < 0.05, "{o}");
        }
    }
}

#[test]
fn u32_offset_x_moves_along_world_z() {
    let mut r = Rig::empty();
    let snap = edge_middle(&r.s);
    assert!(r.d.take_snap(&r.s, snap));
    r.set(FieldKey::WinkelZ, "90");
    let before = r.d.preview(&r.s).unwrap().origin;
    let at = r.grab_arrow(0);
    let p = r.px(at + DVec3::Z * 10.0);
    r.move_to(p);
    r.release(p);
    r.expect([0.0, 0.0, 90.0, 10.0, 0.0, 0.0]);
    let moved = r.d.preview(&r.s).unwrap().origin - before;
    assert!(moved.distance(DVec3::Z * 10.0) < 0.05, "{moved}");
}

#[test]
fn an_arc_changes_only_its_angle_about_the_turned_axis() {
    for k in 0..3 {
        let mut r = Rig::origin();
        for (key, text) in ANGLES.into_iter().zip(["30", "40", "50"]) {
            r.set(key, text);
        }
        let st = r.stages();
        // X um das X des Grundsystems, Y um das nach X mitgedrehte Y, Z um das endgültige Z.
        let rx = DQuat::from_rotation_x(30f64.to_radians());
        let ry = DQuat::from_rotation_y(40f64.to_radians());
        let want_axis = [DVec3::X, rx * DVec3::Y, rx * ry * DVec3::Z][k];
        assert!(axis(&st[k], k).distance(want_axis) < 1e-9);
        r.press(r.arc(k));
        assert_eq!(r.part(), Some(TriadPart::Handle(TriadAxis::ALL[k])));
        for by in [20.0, -10.0] {
            let p = r.turned(&st, k, by);
            r.move_to(p);
            let mut want = [30.0, 40.0, 50.0, 0.0, 0.0, 0.0];
            want[k] += by;
            r.expect(want);
            // Der Bogen läuft mit: Seine Mitte steht in Richtung des Zeigers.
            let mid = r.turned(&r.stages(), k, 0.0);
            assert!(mid.distance(p) < 1.0, "Bogen {k}: {mid:?} statt {p:?}");
        }
    }
}

#[test]
fn a_typed_value_moves_the_grips() {
    let mut r = Rig::origin();
    let (arrow, arc) = (r.stages()[0].origin, r.arc(2));
    r.set(FieldKey::VersatzY, "12");
    assert!(r.stages()[0].origin.distance(arrow + DVec3::Y * 12.0) < 1e-9);
    r.set(FieldKey::VersatzY, "0");
    r.set(FieldKey::WinkelZ, "90");
    assert!(r.arc(2).distance(arc) > 20.0);
}

#[test]
fn a_drag_continues_over_half_and_full_turns() {
    for (start, sign) in [(170.0, 1.0), (400.0, 1.0), (-170.0, -1.0)] {
        let mut r = Rig::origin();
        r.set(FieldKey::WinkelZ, &format!("{start}"));
        let st = r.stages();
        r.press(r.arc(2));
        for i in 1..=10 {
            let by = sign * 50.0 * f64::from(i);
            let p = r.turned(&st, 2, by);
            r.move_to(p);
            r.expect([0.0, 0.0, start + by, 0.0, 0.0, 0.0]);
        }
    }
}

#[test]
fn angles_snap_like_the_sketch_triad_and_ctrl_frees_them() {
    let mut r = Rig::origin();
    let st = r.stages();
    r.press(r.arc(2));
    let p = r.turned(&st, 2, 43.6);
    r.move_to(p);
    r.expect([0.0, 0.0, 45.0, 0.0, 0.0, 0.0]);
    let p = r.turned(&st, 2, 37.3);
    r.move_to(p);
    r.expect([0.0, 0.0, 37.0, 0.0, 0.0, 0.0]);
    r.modifiers = Modifiers::CTRL;
    let p = r.turned(&st, 2, 43.6);
    r.move_to(p);
    let a = r.values()[2];
    assert!((a - 43.6).abs() < 0.11, "{a}");
}

#[test]
fn a_drag_replaces_a_formula_and_cancel_restores_it() {
    for right in [false, true] {
        let mut r = Rig::origin();
        r.set(FieldKey::VersatzX, "2*3");
        let at = r.grab_arrow(0);
        let p = r.px(at + DVec3::X * 5.0);
        r.move_to(p);
        r.expect([0.0, 0.0, 0.0, 10.0, 0.0, 0.0]);
        let (_, formulas) = r.d.definition(&r.s).unwrap();
        assert!(formulas.is_empty(), "Zahl statt Formel");
        if right {
            r.frame(vec![button(p, PointerButton::Secondary, true)]);
        } else {
            r.esc();
        }
        assert!(r.open, "nur der Zug bricht ab");
        assert_eq!(r.d.text(FieldKey::VersatzX), "2*3", "wie vor dem Zug");
        r.expect([0.0, 0.0, 0.0, 6.0, 0.0, 0.0]);
        // Weiterziehen und Loslassen gehören noch zum abgebrochenen Zug.
        let q = p + vec2(30.0, 0.0);
        r.move_to(q);
        if right {
            r.frame(vec![button(q, PointerButton::Secondary, false)]);
        }
        r.release(q);
        r.expect([0.0, 0.0, 0.0, 6.0, 0.0, 0.0]);
        assert_eq!(r.d.snap(), Some(&SnapRef::Point(PointRef::Origin)));
        assert_eq!(r.part(), None);
        r.esc();
        assert!(!r.open, "ohne Zug schließt Esc");
        assert!(r.s.ucs_grip.is_none());
    }
}

#[test]
fn a_mere_click_on_a_grip_changes_nothing() {
    let mut r = Rig::origin();
    r.set(FieldKey::VersatzX, "2*3");
    r.set(FieldKey::WinkelZ, "22,4+0");
    let camera = *r.s.camera();
    let at = r.grab_arrow(0);
    let p = r.px(at);
    r.release(p);
    let p = r.arc(2);
    r.press(p);
    r.release(p);
    assert_eq!(r.d.text(FieldKey::VersatzX), "2*3");
    assert_eq!(r.d.text(FieldKey::WinkelZ), "22,4+0");
    assert_eq!(r.d.snap(), Some(&SnapRef::Point(PointRef::Origin)));
    assert_eq!(*r.s.camera(), camera);
}

#[test]
fn a_grip_takes_the_pointer_but_the_centre_stays_clickable() {
    let corner = v(40.0, 30.0, 20.0);
    let mut r = Rig::new(SnapRef::Point(PointRef::Origin));
    // Die Griffe an die Ecke schieben, ohne sie zu wählen.
    for (key, text) in OFFSETS.into_iter().zip(["40", "30", "20"]) {
        r.set(key, text);
    }
    assert_eq!(r.d.active(), UcsSlot::Snap);
    let centre = r.px(corner);
    r.move_to(centre);
    let hover = |r: &Rig| r.s.snap_pick.as_ref().unwrap().hover.clone();
    let hit = hover(&r).expect("Fangpunkt unter der Mitte");
    assert!(hit.pos.distance(corner) < 1e-6);
    // Auf dem Pfeil gilt der Griff.
    let on = r.px(corner + DVec3::Z * ON_ARROW);
    r.move_to(on);
    assert_eq!(
        r.s.ucs_grip.as_ref().unwrap().hot,
        Some(TriadPart::Axis(TriadAxis::Z))
    );
    let pick = r.s.snap_pick.as_ref().unwrap();
    assert!(pick.hover.is_none() && pick.hits.is_empty());
    // Der Klick in die Mitte wählt die Ecke.
    r.press(centre);
    assert_eq!(r.part(), None);
    r.release(centre);
    assert!(
        matches!(r.d.snap(), Some(SnapRef::Point(p)) if *p != PointRef::Origin),
        "{:?}",
        r.d.snap()
    );
}

/// Stellt die Ansicht auf Parallelprojektion (Vorgabe seit TP 8 E2); mit `behind_eye` liegt das
/// Modell hinter dem virtuellen Auge, fern der Zieltiefe (das Bild bleibt gleich).
fn ortho(r: &mut Rig, behind_eye: bool) {
    r.s.set_camera_mode(planora_feature::CameraMode::Orthographic);
    common::make_ortho(r.s.camera_mut(), behind_eye);
    r.frame(vec![]);
}

#[test]
fn in_parallel_projection_an_arrow_grip_takes_and_drags() {
    for behind_eye in [false, true] {
        let mut r = Rig::origin();
        ortho(&mut r, behind_eye);
        let at = r.grab_arrow(0);
        let p = r.px(at + DVec3::X * 10.0);
        r.move_to(p);
        r.expect([0.0, 0.0, 0.0, 10.0, 0.0, 0.0]);
        r.release(p);
    }
}

/// Die Fangpunkt-Marken liegen auch parallel um 90 % des Abstands vorn (`SNAP_DEPTH_BIAS`, linear
/// wie die Konstruktionspunkte).
#[test]
fn in_parallel_projection_snap_markers_lie_in_front_of_the_bodies() {
    let corner = v(40.0, 30.0, 20.0);
    for behind_eye in [false, true] {
        let mut r = Rig::empty();
        ortho(&mut r, behind_eye);
        let p = r.px(corner);
        r.move_to(p);
        let hover = r.s.snap_pick.as_ref().unwrap().hover.clone();
        let hit = hover.expect("Fangpunkt unter dem Zeiger");
        assert!(hit.pos.distance(corner) < 1e-6);
        let view = viewport::stroke_view(r.s.camera(), SCREEN, 1.0);
        let clip = view.view_proj * corner.as_vec3().extend(1.0);
        let lift = planora_render::ortho_stroke_bias(r.s.camera(), 0.9).unwrap();
        let want = clip.z / clip.w - lift;
        let strokes = point_strokes(&r.s, SCREEN);
        assert!(
            strokes.iter().any(|v| (v.ndc[2] - want).abs() <= 1e-5),
            "hinter dem Auge {behind_eye}: keine Marke in Tiefe {want}"
        );
    }
}

#[test]
fn a_drag_leaves_the_document_alone_and_ok_is_one_feature() {
    let mut r = Rig::origin();
    let count = r.s.document.features().len();
    let at = r.grab_arrow(1);
    let p = r.px(at + DVec3::Y * 5.0);
    r.move_to(p);
    r.release(p);
    assert_eq!(r.s.document.features().len(), count);
    let id = r.d.ok(&mut r.s).unwrap();
    assert_eq!(r.s.document.features().len(), count + 1);
    let FeatureKind::Ucs(uf) = &r.s.document.feature(id).unwrap().kind else {
        panic!("BKS");
    };
    assert!((uf.offsets[1] - 5.0).abs() < 0.05 && uf.offsets[0] == 0.0);
}

/// Blick entlang einer Achse (`yaw`, `pitch`), der Ursprung oben im Bild über dem Fenster und
/// `side` Pixel neben der Mitte.
fn along_an_axis(yaw: f32, pitch: f32, side: f32) -> Rig {
    let mut r = Rig::origin();
    let (sp, cp) = pitch.sin_cos();
    let (sy, cy) = yaw.sin_cos();
    let right = glam::Vec3::new(-sy, cy, 0.0);
    let up = glam::Vec3::new(-sp * cy, -sp * sy, cp);
    let c = r.s.camera_mut();
    c.set_pitch(pitch);
    c.set_yaw(yaw);
    // 400 mm Abstand, 45° Öffnung: 1080 px sind 331 mm.
    let mm = 331.0 / 1080.0;
    c.target = right * (-side * mm) + up * (-400.0 * mm);
    r.frame(vec![]);
    r.frame(vec![]);
    r
}

#[test]
fn an_arc_seen_edge_on_is_neither_drawn_nor_taken() {
    use std::f32::consts::FRAC_PI_2;
    let top = FRAC_PI_2 - 0.01;
    // Vorder-, Drauf- und Seitenansicht: Blick, Bogen auf der Kante, senkrechter Pfeil davor.
    for (yaw, pitch, arc, arrow) in [
        (-FRAC_PI_2, 0.0, 0, 2),
        (-FRAC_PI_2, top, 0, 1),
        (0.0, 0.0, 1, 2),
    ] {
        for side in [-20.0, 0.0, 20.0] {
            let (part, over) = (
                TriadPart::Handle(TriadAxis::ALL[arc]),
                TriadPart::Axis(TriadAxis::ALL[arrow]),
            );
            let r = along_an_axis(yaw, pitch, side);
            assert_eq!(ucs_grip::grip_point(&r.s, SCREEN, part), None, "Bogen");
            for dx in [-6.0, -3.0, -1.0, 1.0, 3.0, 6.0] {
                let mut r = along_an_axis(yaw, pitch, side);
                let f = r.stages()[0];
                let view = glam::Vec2::new(SCREEN.width(), SCREEN.height());
                let px = |p: DVec3| {
                    let c = r.s.camera().project(p.as_vec3(), view).unwrap();
                    pos2(c.x, c.y)
                };
                let p = px(f.origin + axis(&f, arrow) * 14.0) + vec2(dx, 0.0);
                r.press(p);
                assert_eq!(r.part(), Some(over), "{yaw} {pitch} {side} {dx}");
                for by in [1.0, 2.0, -9.0] {
                    r.move_to(p + vec2(by, 0.0));
                    assert_eq!(r.values()[..3], [0.0; 3], "kein Winkel");
                }
            }
        }
    }
}

#[test]
fn a_drag_adds_steps_to_an_uneven_start_without_a_jump() {
    for (start, text) in [(44.0, "44"), (22.4, "22,4+0")] {
        let mut r = Rig::origin();
        r.set(FieldKey::WinkelZ, text);
        let st = r.stages();
        r.press(r.arc(2));
        // Unter der ersten Stufe bleibt das Feld, wie es ist (auch die Formel).
        let p = r.turned(&st, 2, 1.5);
        r.move_to(p);
        assert_eq!(r.d.text(FieldKey::WinkelZ), text);
        for (by, step) in [(8.2, 8.0), (13.6, 15.0), (-7.1, -7.0), (0.6, 0.0)] {
            let p = r.turned(&st, 2, by);
            r.move_to(p);
            r.expect([0.0, 0.0, start + step, 0.0, 0.0, 0.0]);
        }
    }
}

#[test]
fn a_button_released_elsewhere_ends_the_drag_without_a_value() {
    let mut r = Rig::origin();
    let at = r.grab_arrow(0);
    let p = r.px(at + DVec3::X * 5.0);
    r.move_to(p);
    r.expect([0.0, 0.0, 0.0, 5.0, 0.0, 0.0]);
    // Ein Bild ohne diese Ansicht (anderer Tab): Dort wird losgelassen.
    let q = r.px(at + DVec3::X * 12.0);
    let raw = egui::RawInput {
        screen_rect: Some(SCREEN),
        events: vec![
            Event::PointerMoved(q),
            button(q, PointerButton::Primary, false),
        ],
        ..Default::default()
    };
    r.ctx.run_ui(raw, |_| {}).drop_without_applying_deltas();
    r.frame(vec![]);
    r.frame(vec![]);
    assert_eq!(r.part(), None);
    r.expect([0.0, 0.0, 0.0, 5.0, 0.0, 0.0]);
}

#[test]
fn crossing_a_grip_keeps_the_held_face() {
    let mut r = Rig::origin();
    r.modifiers = Modifiers::CTRL | Modifiers::COMMAND;
    let on_top = r.px(v(32.0, 25.0, 20.0));
    r.move_to(on_top);
    let held = |r: &Rig| r.s.snap_pick.as_ref().unwrap().held;
    let face = held(&r).expect("gehaltene Fläche");
    let grip = r.px(DVec3::X * ON_ARROW);
    r.move_to(grip);
    assert!(r.s.ucs_grip.as_ref().unwrap().hot.is_some());
    // Neben dem Körper gilt noch dieselbe Fläche.
    r.move_to(pos2(60.0, 1000.0));
    assert_eq!(held(&r), Some(face));
    assert!(r.s.snap_pick.as_ref().unwrap().hover.is_some());
    // Strg auf dem Griff losgelassen: nichts mehr gehalten.
    r.move_to(grip);
    r.modifiers = Modifiers::default();
    r.frame(vec![]);
    assert_eq!(held(&r), None);
}

#[test]
fn grips_are_passive_while_an_axis_field_waits() {
    for (slot, k) in [(UcsSlot::ZAxis, 1), (UcsSlot::XAxis, 0)] {
        let mut r = Rig::empty();
        let solid = &r.s.bodies[0].solid;
        let corner = solid
            .edges
            .iter()
            .flat_map(|(edge, e)| [(edge, e.start, false), (edge, e.end, true)])
            .find(|(_, at, _)| solid.vertices[*at].point.distance(v(0.0, 0.0, 20.0)) < 1e-9)
            .map(|(edge, _, end)| Pick::Vertex { body: 0, edge, end })
            .unwrap();
        let snap = snap_candidates(&r.s, &corner).remove(0).snap;
        assert!(r.d.take_snap(&r.s, snap));
        r.frame(vec![]);
        // Der Pfeil liegt genau auf der Körperkante.
        let dir = [DVec3::X, DVec3::Y][k];
        let p = r.px(v(0.0, 0.0, 20.0) + dir * ON_ARROW);
        r.move_to(p);
        let hot = |r: &Rig| r.s.ucs_grip.as_ref().unwrap().hot;
        assert_eq!(hot(&r), Some(TriadPart::Axis(TriadAxis::ALL[k])));
        r.d.set_active(slot);
        r.frame(vec![]);
        r.move_to(p);
        assert_eq!(hot(&r), None, "passiv");
        for a in TriadAxis::ALL {
            let shown = ucs_grip::grip_point(&r.s, SCREEN, TriadPart::Axis(a));
            assert!(shown.is_some(), "weiter gezeichnet");
        }
        r.press(p);
        assert_eq!(r.part(), None);
        r.release(p);
        assert!(r.d.axis(slot).is_some(), "Kante unter dem Pfeil gewählt");
        assert_eq!(r.values(), [0.0; 6]);
        // Das Feld ist gefüllt: Die Griffe nehmen den Zeiger wieder.
        assert_eq!(r.d.active(), slot);
        let f = r.stages()[0];
        let live = (0..3).any(|k| {
            let p = r.px(f.origin + axis(&f, k) * ON_ARROW);
            r.move_to(p);
            hot(&r).is_some()
        });
        assert!(live, "wieder greifbar");
        // Geleert wartet es wieder.
        r.d.clear_axis(slot);
        r.frame(vec![]);
        r.move_to(p);
        assert_eq!(hot(&r), None);
    }
}
