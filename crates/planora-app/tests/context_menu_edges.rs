//! Rad und Liste des Markierungsmenüs an der Zeigerstelle bleiben im Fenster: die Liste der offenen
//! Skizze (Kopieren/Ausschneiden/Einfügen) und die fertiger Skizzengeometrie (Skizze bearbeiten,
//! Ausblenden). Ein Rechtsklick nahe der unteren rechten Ecke der Ansicht öffnet sie ganz im Bild.
//! Echte Klicks, 1920 × 1080.

use egui::{Event, Modifiers, PointerButton, Pos2, Rect, pos2};
use glam::{Vec2, Vec3};
use planora_app::sketch_state::{Item, Tool};
use planora_app::state::{AppState, StandardPlane};
use planora_app::viewport;
use planora_feature::SketchPlane;
use planora_math::DVec3;

const SCREEN: Rect = Rect {
    min: pos2(0.0, 0.0),
    max: pos2(1920.0, 1080.0),
};
const VIEW: Vec2 = Vec2::new(1920.0, 1080.0);
/// Rechtsklick knapp vor der unteren rechten Ecke.
const CORNER: Pos2 = pos2(1890.0, 1050.0);

fn t(id: &str) -> String {
    planora_i18n::t(id)
}

struct Seen {
    text: String,
    rect: Rect,
}

fn texts(out: &egui::FullOutput) -> Vec<Seen> {
    fn walk(shape: &egui::epaint::Shape, v: &mut Vec<Seen>) {
        match shape {
            egui::epaint::Shape::Vec(s) => s.iter().for_each(|x| walk(x, v)),
            egui::epaint::Shape::Text(t) => v.push(Seen {
                text: t.galley.text().to_string(),
                rect: Rect::from_min_size(t.pos, t.galley.size()),
            }),
            _ => {}
        }
    }
    let mut v = Vec::new();
    for c in &out.shapes {
        walk(&c.shape, &mut v);
    }
    v
}

struct Rig {
    ctx: egui::Context,
    s: AppState,
    time: f64,
}

impl Rig {
    fn new(s: AppState) -> Rig {
        let ctx = egui::Context::default();
        ctx.set_fonts(planora_app::fonts::definitions());
        Rig { ctx, s, time: 0.0 }
    }

    fn frame(&mut self, events: Vec<Event>) -> Vec<Seen> {
        self.time += 0.05;
        let raw = egui::RawInput {
            screen_rect: Some(SCREEN),
            events,
            time: Some(self.time),
            ..Default::default()
        };
        let s = &mut self.s;
        let out = self.ctx.run_ui(raw, |ui| viewport::show_in(ui, s, None));
        let seen = texts(&out);
        out.drop_without_applying_deltas();
        seen
    }

    fn right_click(&mut self, at: Pos2) -> Vec<Seen> {
        let ev = |pressed| Event::PointerButton {
            pos: at,
            button: PointerButton::Secondary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        self.frame(vec![Event::PointerMoved(at)]);
        self.frame(vec![ev(true)]);
        self.frame(vec![ev(false)]);
        let mut seen = self.frame(vec![]);
        for _ in 0..3 {
            seen = self.frame(vec![]);
        }
        seen
    }
}

/// Alle Einträge `labels` sind zu sehen und liegen ganz im Fenster.
fn assert_inside(seen: &[Seen], labels: &[String]) {
    for l in labels {
        let r = seen
            .iter()
            .find(|s| &s.text == l)
            .unwrap_or_else(|| panic!("Eintrag „{l}“ fehlt"))
            .rect;
        assert!(SCREEN.contains_rect(r), "„{l}“ {r:?} ragt aus dem Fenster");
    }
}

/// Blick von oben (die Ansicht hat das ganze Bild).
fn from_above(s: &mut AppState) {
    s.camera_mut().target = Vec3::ZERO;
    s.camera_mut().distance = 200.0;
    s.camera_mut().look_along(Vec3::Z, Vec3::Y);
    s.camera_mut().set_viewport(VIEW.x, VIEW.y);
}

#[test]
fn open_sketch_menu_stays_inside_at_the_corner() {
    let mut s = AppState::new();
    let id = s
        .add_sketch(SketchPlane::Standard(StandardPlane::XY))
        .unwrap();
    s.open_sketch(id).unwrap();
    {
        let (se, sk) = s.session_sketch_mut().unwrap();
        se.choose_tool(sk, Tool::Line);
        se.place_point_3d(sk, DVec3::ZERO, None).unwrap();
        se.place_point_3d(sk, DVec3::new(10.0, 0.0, 0.0), None)
            .unwrap();
        se.choose_tool(sk, Tool::Select);
        let p = sk.points().next().map(|(p, _)| p).expect("Punkt");
        se.selection = vec![Item::Point(p)];
    }
    from_above(&mut s);
    let mut r = Rig::new(s);
    r.frame(vec![]);
    let seen = r.right_click(CORNER);
    assert!(
        r.s.marking.as_ref().is_some_and(|m| m.is_open()),
        "Menü offen"
    );
    assert_inside(
        &seen,
        &[
            t("action-sketch-copy"),
            t("action-sketch-cut"),
            t("action-sketch-paste"),
        ],
    );
}

#[test]
fn finished_sketch_menu_stays_inside_at_the_corner() {
    let mut s = AppState::new();
    from_above(&mut s);
    // Punkt der Ebene z = 0 unter der Ecke, dort eine kurze Linie einer fertigen Skizze.
    let ndc = Vec2::new(2.0 * CORNER.x / VIEW.x - 1.0, 1.0 - 2.0 * CORNER.y / VIEW.y);
    let (o, d) = s.camera().ray(ndc);
    let hit = o - d * (o.z / d.z);
    let p = DVec3::new(hit.x as f64, hit.y as f64, 0.0);
    let back = s.camera().project(hit, VIEW).expect("im Bild");
    assert!(
        (back - Vec2::new(CORNER.x, CORNER.y)).length() < 1.0,
        "{back}"
    );
    let id = s
        .add_sketch(SketchPlane::Standard(StandardPlane::XY))
        .unwrap();
    s.open_sketch(id).unwrap();
    s.observe_sketch(false);
    {
        let (se, sk) = s.session_sketch_mut().unwrap();
        se.set_three_d(sk, true);
        se.choose_tool(sk, Tool::Line);
        se.place_point_3d(sk, p - DVec3::new(20.0, 0.0, 0.0), None)
            .unwrap();
        se.place_point_3d(sk, p + DVec3::new(20.0, 0.0, 0.0), None)
            .unwrap();
        se.choose_tool(sk, Tool::Select);
    }
    s.observe_sketch(false);
    s.close_sketch();
    from_above(&mut s);
    let mut r = Rig::new(s);
    r.frame(vec![]);
    let seen = r.right_click(CORNER);
    assert!(
        r.s.marking.as_ref().is_some_and(|m| m.is_open()),
        "Menü offen"
    );
    assert_inside(
        &seen,
        &[
            t("action-sketch-edit-picked"),
            t("action-toggle-visibility"),
        ],
    );
}
