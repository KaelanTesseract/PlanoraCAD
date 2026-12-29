//! Zeichnungswerkzeuge nach Fusion (O-A9) – mit echten egui-Ereignissen über
//! dem Blatt wie `tests/balloon_tool.rs`.

use egui::epaint::Shape;
use egui::{Color32, Event, Key, Modifiers, PointerButton, Pos2, Rect, Vec2, vec2};
use planora_app::drawing_view;
use planora_app::fonts;
use planora_app::sheet_tool::{Picked, SheetToolKind, toggle};
use planora_app::state::AppState;
use planora_drawing::annotate::{Mark, MarkKind};
use planora_drawing::sheet::SheetModel;
use planora_drawing::{DrawingId, Paper, Placement, Projection, Scale, Sheet, ViewId, ViewKind};
use planora_feature::FeatureKind;
use planora_i18n::tr;
use planora_math::{DVec2, DVec3};

const SIZE: Vec2 = vec2(1920.0, 1080.0);
const ONE: Scale = Scale { num: 1, den: 1 };

struct Rig {
    ctx: egui::Context,
    st: AppState,
    d: DrawingId,
    time: f64,
    editable: bool,
    texts: Vec<String>,
    lines: Vec<(Vec<Pos2>, Color32)>,
}

fn collect(s: &Shape, texts: &mut Vec<String>, lines: &mut Vec<(Vec<Pos2>, Color32)>) {
    match s {
        Shape::Vec(v) => v.iter().for_each(|x| collect(x, texts, lines)),
        Shape::Text(t) => texts.push(t.galley.text().to_string()),
        Shape::LineSegment { points, stroke } => lines.push((points.to_vec(), stroke.color)),
        Shape::Path(p) => {
            if let egui::epaint::ColorMode::Solid(c) = p.stroke.color {
                lines.push((p.points.clone(), c));
            }
        }
        _ => {}
    }
}

fn button(pos: Pos2, pressed: bool) -> Event {
    Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    }
}

impl Rig {
    /// Zylinder Ø 40, Höhe 30: A3 quer, Draufsicht (100, 180) und Vorderansicht (250, 180).
    fn cylinder() -> (Rig, ViewId, ViewId) {
        let mut st = AppState::new();
        st.document
            .add_feature(
                "Zylinder",
                FeatureKind::Cylinder {
                    radius: 20.0,
                    height: 30.0,
                    origin: DVec3::ZERO,
                },
            )
            .unwrap();
        st.refresh();
        let sheet = Sheet {
            paper: Paper::A3,
            landscape: true,
        };
        let d = st
            .document
            .add_drawing("Blatt 1", sheet, Projection::First)
            .unwrap();
        let mut add = |kind, x| {
            st.document
                .add_view(d, kind, ONE, Placement::Free { x, y: 180.0 }, None)
                .unwrap()
        };
        let (top, front) = (add(ViewKind::Top, 100.0), add(ViewKind::Front, 250.0));
        (Rig::open(st, d), top, front)
    }

    fn open(mut st: AppState, d: DrawingId) -> Rig {
        st.drawing_ui.open(d);
        st.drawing_ui.tick(&st.bodies, &st.document, true);
        let ctx = egui::Context::default();
        ctx.set_fonts(fonts::definitions());
        let mut r = Rig {
            ctx,
            st,
            d,
            time: 0.0,
            editable: true,
            texts: Vec::new(),
            lines: Vec::new(),
        };
        r.idle();
        r.idle();
        r
    }

    fn frame(&mut self, dt: f64, events: Vec<Event>) {
        self.time += dt;
        let raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SIZE)),
            events,
            time: Some(self.time),
            ..Default::default()
        };
        let (st, editable) = (&mut self.st, self.editable);
        let out = self
            .ctx
            .run_ui(raw, |ui| drawing_view::show_with(ui, st, editable));
        self.texts.clear();
        self.lines.clear();
        for c in &out.shapes {
            collect(&c.shape, &mut self.texts, &mut self.lines);
        }
        out.drop_without_applying_deltas();
    }

    fn idle(&mut self) {
        self.st
            .drawing_ui
            .tick(&self.st.bodies, &self.st.document, true);
        self.frame(0.5, vec![]);
        self.frame(0.5, vec![]);
    }

    fn at(&self, p: DVec2) -> Pos2 {
        let l = drawing_view::last_layout(&self.ctx).unwrap();
        drawing_view::sheet_to_screen(l.canvas, l.sheet_mm, l.zoom, l.pan, p)
    }

    fn click(&mut self, x: f64, y: f64) {
        let p = self.at(DVec2::new(x, y));
        self.frame(0.5, vec![Event::PointerMoved(p)]);
        self.frame(0.02, vec![button(p, true)]);
        self.frame(0.02, vec![button(p, false)]);
        self.idle();
    }

    /// Zieht von `a` nach `b` (Blatt-mm); vor dem Loslassen läuft `mid`.
    fn drag(&mut self, a: DVec2, b: DVec2, mid: impl FnOnce(&Rig)) {
        let (from, to) = (self.at(a), self.at(b));
        self.frame(0.5, vec![Event::PointerMoved(from)]);
        self.frame(0.02, vec![button(from, true)]);
        for f in [0.3, 0.7, 1.0] {
            self.frame(0.02, vec![Event::PointerMoved(from.lerp(to, f))]);
        }
        mid(self);
        self.frame(0.02, vec![button(to, false)]);
        self.idle();
    }

    fn key(&mut self, key: Key) {
        for pressed in [true, false] {
            self.frame(
                0.1,
                vec![Event::Key {
                    key,
                    physical_key: None,
                    pressed,
                    repeat: false,
                    modifiers: Modifiers::NONE,
                }],
            );
        }
        self.idle();
    }

    fn drawing(&self) -> &planora_drawing::Drawing {
        self.st.document.drawing(self.d).unwrap()
    }

    fn edits(&self) -> u64 {
        self.st.document.edit_count()
    }

    fn sheet(&self) -> std::sync::Arc<SheetModel> {
        drawing_view::last_sheet(&self.ctx).expect("kein Blatt")
    }

    /// Mittellinien einer Ansicht als (Anfang, Ende).
    fn centre_lines(&self, view: ViewId) -> Vec<(DVec2, DVec2)> {
        let sheet = self.sheet();
        let v = sheet.views.iter().find(|v| v.id == view).unwrap();
        v.marks
            .iter()
            .filter_map(|m| match m {
                Mark::Line {
                    a,
                    b,
                    kind: MarkKind::CenterLine,
                } => Some((*a, *b)),
                _ => None,
            })
            .collect()
    }

    fn sees(&self, text: &str) -> bool {
        self.texts.iter().any(|t| t == text)
    }
}

fn close(a: DVec2, x: f64, y: f64) -> bool {
    a.distance(DVec2::new(x, y)) < 0.2
}

// ---- Mittelpunktmarke -------------------------------------------------------------------------

#[test]
fn a_center_mark_sits_on_the_clicked_circle_and_replaces_the_automatic_cross() {
    let (mut r, top, _) = Rig::cylinder();
    let before = r.edits();
    toggle(&mut r.st, SheetToolKind::CenterMark);
    r.idle();
    assert!(r.sees(&tr!("center-mark-hint")), "{:?}", r.texts);
    r.click(120.0, 180.0);
    assert_eq!(r.drawing().center_marks.len(), 1);
    assert_eq!(r.edits(), before + 1, "ein Schritt");
    assert!(r.st.sheet_tool.is(SheetToolKind::CenterMark), "bleibt an");
    let lines = r.centre_lines(top);
    assert_eq!(lines.len(), 2, "kein doppeltes Kreuz: {lines:?}");
    assert!(close(lines[0].0, 77.0, 180.0) && close(lines[0].1, 123.0, 180.0));
    assert!(close(lines[1].0, 100.0, 157.0) && close(lines[1].1, 100.0, 203.0));

    // Derselbe Kreis noch einmal: Meldung, keine zweite Marke.
    r.click(100.0, 200.0);
    assert_eq!(r.drawing().center_marks.len(), 1);
    assert!(r.sees(&tr!("center-mark-twice")), "{:?}", r.texts);
    r.key(Key::Escape);
    assert_eq!(r.st.sheet_tool.active(), None);
}

#[test]
fn straight_edges_and_empty_places_are_refused() {
    let (mut r, _, _) = Rig::cylinder();
    let before = r.edits();
    toggle(&mut r.st, SheetToolKind::CenterMark);
    // Mantellinie der Vorderansicht.
    r.click(270.0, 185.0);
    assert!(r.sees(&tr!("center-mark-not-round")), "{:?}", r.texts);
    r.click(180.0, 60.0);
    assert!(r.sees(&tr!("center-mark-missed")), "{:?}", r.texts);
    assert_eq!(r.edits(), before);
}

#[test]
fn a_grip_stretches_one_arm_and_delete_removes_the_mark() {
    let (mut r, top, _) = Rig::cylinder();
    toggle(&mut r.st, SheetToolKind::CenterMark);
    r.click(120.0, 180.0);
    r.key(Key::Escape);
    // Wählen: Klick auf die Linie, abseits der Mitte.
    r.click(110.0, 180.0);
    let id = r.drawing().center_marks[0].id;
    assert_eq!(r.st.drawing_ui.picked, Some(Picked::Mark(id)));
    assert_eq!(r.st.drawing_ui.selected_view, None);
    let before = r.edits();
    let (a, b) = (DVec2::new(123.0, 180.0), DVec2::new(133.0, 180.0));
    r.drag(a, b, |r| {
        assert_eq!(r.edits(), before, "erst beim Loslassen")
    });
    assert_eq!(r.edits(), before + 1);
    let over = r.drawing().center_marks[0].over;
    assert!((over[0] - 13.0).abs() < 0.3, "{over:?}");
    assert_eq!(over[1..], [3.0, 3.0, 3.0]);
    assert!(r.centre_lines(top)[0].1.x > 132.5);
    r.key(Key::Delete);
    assert!(r.drawing().center_marks.is_empty());
    assert_eq!(r.st.drawing_ui.picked, None);
    // Das automatische Kreuz ist wieder da.
    assert_eq!(r.centre_lines(top).len(), 2);
}

#[test]
fn a_center_mark_follows_the_model_and_goes_with_its_view() {
    let (mut r, top, _) = Rig::cylinder();
    toggle(&mut r.st, SheetToolKind::CenterMark);
    r.click(120.0, 180.0);
    toggle(&mut r.st, SheetToolKind::CenterMark);
    let f = r.st.document.features()[0].id;
    r.st.document
        .update(f, |k| {
            if let FeatureKind::Cylinder { radius, .. } = k {
                *radius = 10.0;
            }
        })
        .unwrap();
    r.st.refresh();
    r.idle();
    r.idle();
    let lines = r.centre_lines(top);
    assert_eq!(lines.len(), 2);
    assert!(close(lines[0].1, 113.0, 180.0), "{lines:?}");
    r.st.document
        .update_drawing(r.d, |d| {
            d.remove_view(top);
        })
        .unwrap();
    assert!(r.drawing().center_marks.is_empty());
}

// ---- Projizierte Ansicht ----------------------------------------------------------------------

#[test]
fn projected_views_are_placed_with_the_mouse_and_kept_with_enter_in_one_step() {
    let (mut r, _, front) = Rig::cylinder();
    let before = r.edits();
    r.st.document
        .update_drawing(r.d, |d| {
            let v = d.views.iter_mut().find(|v| v.id == front).unwrap();
            v.show_hidden = false;
        })
        .unwrap();
    assert_eq!(r.edits(), before + 1);
    toggle(&mut r.st, SheetToolKind::ProjectedView);
    r.idle();
    assert!(r.sees(&tr!("projected-view-hint-parent")), "{:?}", r.texts);
    r.click(20.0, 60.0);
    assert!(r.sees(&tr!("projected-view-missed")), "{:?}", r.texts);
    r.click(250.0, 180.0);
    assert_eq!(r.st.sheet_tool.parent(), Some(front));
    assert!(r.sees(&tr!("projected-view-hint-place")), "{:?}", r.texts);
    r.click(330.0, 183.0);
    r.click(253.0, 100.0);
    r.click(330.0, 100.0);
    assert_eq!(r.st.sheet_tool.placed().len(), 3);
    assert_eq!(r.edits(), before + 1, "bis Enter steht nichts im Dokument");
    r.key(Key::Enter);
    assert_eq!(r.edits(), before + 2, "ein Schritt");
    assert_eq!(r.st.sheet_tool.active(), None);

    let v = &r.drawing().views[2..];
    // Erste Winkelprojektion: rechts steht die Ansicht von links, unten die Draufsicht.
    assert_eq!(v[0].kind, ViewKind::Left);
    assert_eq!(v[1].kind, ViewKind::Top);
    let Placement::Aligned { distance } = v[0].placement else {
        panic!("{:?}", v[0]);
    };
    assert!((distance - 80.0).abs() < 0.2, "{distance}");
    let Placement::Aligned { distance } = v[1].placement else {
        panic!("{:?}", v[1]);
    };
    assert!((distance + 80.0).abs() < 0.2 || (distance - 80.0).abs() < 0.2);
    // Diagonal: Isometrie aus der Ecke links vorn oben, frei am Zeiger.
    assert_eq!(v[2].kind, ViewKind::corner(DVec3::new(-1.0, -1.0, 1.0)));
    let Placement::Free { x, y } = v[2].placement else {
        panic!("{:?}", v[2]);
    };
    assert!(close(DVec2::new(x, y), 330.0, 100.0));
    assert!(v.iter().all(|v| v.parent == Some(front) && v.scale == ONE));
    assert!(
        !v[0].show_hidden && !v[1].show_hidden,
        "Eigenschaften geerbt"
    );

    // Auf dem Blatt liegen sie dort, wo geklickt wurde.
    let ids: Vec<ViewId> = v.iter().map(|v| v.id).collect();
    let sheet = r.sheet();
    for id in ids {
        assert!(sheet.views.iter().any(|v| v.id == id), "{id:?} fehlt");
    }
}

#[test]
fn escape_drops_projected_views_and_a_selected_view_is_the_parent() {
    let (mut r, _, front) = Rig::cylinder();
    r.st.drawing_ui.selected_view = Some(front);
    let before = r.edits();
    r.key(Key::Escape);
    r.st.drawing_ui.selected_view = Some(front);
    toggle(&mut r.st, SheetToolKind::ProjectedView);
    r.idle();
    assert_eq!(r.st.sheet_tool.parent(), Some(front));
    r.click(330.0, 180.0);
    assert_eq!(r.st.sheet_tool.placed().len(), 1);
    r.key(Key::Escape);
    assert_eq!(r.st.sheet_tool.active(), None);
    assert_eq!(r.edits(), before);
    assert_eq!(r.drawing().views.len(), 2);
}

#[test]
fn an_isometric_view_is_no_parent() {
    let (mut r, _, _) = Rig::cylinder();
    let at = Placement::Free { x: 330.0, y: 80.0 };
    r.st.document
        .add_view(r.d, ViewKind::Isometric, ONE, at, None)
        .unwrap();
    r.idle();
    toggle(&mut r.st, SheetToolKind::ProjectedView);
    r.click(330.0, 80.0);
    assert_eq!(r.st.sheet_tool.parent(), None);
    assert!(r.sees(&tr!("projected-view-isometric")), "{:?}", r.texts);
}
