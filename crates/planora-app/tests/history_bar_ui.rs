//! Zeitleiste am unteren Rand (Oberfläche): ein Symbol je Feature des Dokuments, ein Marker,
//! Marker ziehen oder mit den Pfeiltasten bewegen, Abspielen, Hinweise und die Lage zwischen den
//! anderen Feldern. Ohne Fenster: Rohereignisse je Bild gegen einen egui-Kontext.

mod common;

use egui::{Event, Key, Modifiers, PointerButton, Pos2, Rect, Vec2, pos2, vec2};
use planora_app::app::PlanoraApp;
use planora_app::history_bar::{self, BarRects};
use planora_app::state::*;
use planora_app::workspace::Workspace;
use planora_app::{fonts, shell_panels, theme};
use planora_feature::{FeatureId, SketchPlane};
use planora_math::{DVec2, DVec3};
use planora_project::config::Config;
use planora_project::library::Library;

const SIZE: Vec2 = vec2(1400.0, 900.0);

/// Fenster mit eigener Zeit (Bildabstand `step` Sekunden).
struct Bar {
    ctx: egui::Context,
    size: Vec2,
    time: f64,
    step: f64,
}

impl Bar {
    fn new(size: Vec2) -> Bar {
        let ctx = egui::Context::default();
        ctx.set_fonts(fonts::definitions());
        theme::apply(&ctx, true);
        Bar {
            ctx,
            size,
            time: 0.0,
            step: 1.0 / 60.0,
        }
    }

    /// Ein Bild nur mit der Leiste; liefert alle gezeichneten Texte.
    fn frame(&mut self, s: &mut AppState, events: Vec<Event>) -> Vec<String> {
        self.time += self.step;
        let raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size)),
            time: Some(self.time),
            events,
            ..Default::default()
        };
        let out = self
            .ctx
            .run_ui(raw, |ui| history_bar::show(ui.ctx(), &mut *s));
        let texts = planora_app::testing::collect_texts(&out)
            .lines()
            .map(str::to_owned)
            .collect();
        out.drop_without_applying_deltas();
        texts
    }

    fn settle(&mut self, s: &mut AppState) -> Vec<String> {
        let mut t = Vec::new();
        for _ in 0..3 {
            t = self.frame(s, vec![]);
        }
        t
    }

    fn rects(&self) -> BarRects {
        history_bar::bar_rects(&self.ctx)
    }

    fn click(&mut self, s: &mut AppState, p: Pos2) {
        for events in [
            vec![Event::PointerMoved(p)],
            vec![button(p, true)],
            vec![button(p, false)],
            vec![],
        ] {
            self.frame(s, events);
        }
    }

    fn key(&mut self, s: &mut AppState, key: Key) {
        let ev = |pressed| Event::Key {
            key,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: Modifiers::NONE,
        };
        self.frame(s, vec![ev(true), ev(false)]);
        self.frame(s, vec![]);
    }
}

fn button(p: Pos2, pressed: bool) -> Event {
    Event::PointerButton {
        pos: p,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    }
}

/// Index des sichtbaren Körpers, den `feature` erzeugt.
fn body_of(s: &AppState, feature: FeatureId) -> usize {
    s.bodies
        .iter()
        .position(|b| b.source.feature == feature)
        .expect("Körper sichtbar")
}

/// Skizze, Extrusion, Verschieben: eine Kette aus drei Schritten. Liefert `[s, e, m]`.
fn chain_model() -> (AppState, [FeatureId; 3]) {
    let mut s = AppState::new();
    let sk = s
        .add_sketch(SketchPlane::Standard(StandardPlane::XY))
        .unwrap();
    s.open_sketch(sk).unwrap();
    s.session_sketch_mut()
        .unwrap()
        .1
        .add_rectangle(DVec2::ZERO, DVec2::new(5.0, 10.0))
        .unwrap();
    s.close_sketch();
    let e = s.extrude_sketch(sk, 0, 2.0).unwrap();
    s.move_body(body_of(&s, e), DVec3::X).unwrap();
    let m = s.document.features().last().unwrap().id;
    (s, [sk, e, m])
}

fn label<'a>(r: &'a BarRects, name: &str) -> &'a (String, Rect, bool) {
    r.buttons
        .iter()
        .find(|(n, ..)| n == name)
        .unwrap_or_else(|| panic!("Knopf „{name}“ fehlt: {:?}", r.buttons))
}

#[test]
fn bar_shows_one_icon_per_feature_of_the_document() {
    let (mut s, [sk, e, m]) = chain_model();
    let other = s.create_box(DVec3::splat(4.0)).unwrap();
    let mut bar = Bar::new(SIZE);
    let texts = bar.settle(&mut s);
    let r = bar.rects();
    let ids: Vec<FeatureId> = r.steps.iter().map(|(id, _)| *id).collect();
    assert_eq!(
        ids,
        vec![sk, e, m, other],
        "alle Features in Listenordnung, nicht nur eine Kette"
    );
    for pair in r.steps.windows(2) {
        assert!(pair[0].1.right() < pair[1].1.left(), "{:?}", r.steps);
    }
    for (_, rect) in &r.steps {
        assert!((rect.width() - rect.height()).abs() < 0.5, "quadratisch");
        assert!(r.bar.contains_rect(*rect), "{rect:?} in {:?}", r.bar);
    }
    assert!(r.dimmed.is_empty());
    assert!(texts.iter().any(|t| t == "Schritt 4 von 4"), "{texts:?}");
    // Der Marker steht hinter dem letzten Schritt.
    assert!(r.marker.center().x > r.steps[3].1.right());
}

#[test]
fn clicking_a_step_selects_it() {
    let (mut s, [_, e, _]) = chain_model();
    let mut bar = Bar::new(SIZE);
    bar.settle(&mut s);
    let r = bar.rects();
    bar.click(&mut s, r.steps[1].1.center());
    assert_eq!(s.selected_feature, Some(e));
    assert_eq!(
        history_bar::marker_position(&s),
        3,
        "Klick bewegt den Marker nicht"
    );
}

#[test]
fn dragging_the_marker_to_the_second_step_rolls_back() {
    let (mut s, _) = chain_model();
    let mut bar = Bar::new(SIZE);
    bar.settle(&mut s);
    let r = bar.rects();
    let from = r.marker.center();
    let to = pos2(r.steps[1].1.left() + 2.0, from.y);
    let mid = pos2((from.x + to.x) / 2.0, from.y);
    for events in [
        vec![Event::PointerMoved(from)],
        vec![button(from, true)],
        vec![Event::PointerMoved(mid)],
        vec![Event::PointerMoved(to)],
        vec![button(to, false)],
        vec![],
    ] {
        bar.frame(&mut s, events);
    }
    bar.settle(&mut s);
    assert_eq!(history_bar::marker_position(&s), 1);
    assert!(s.document.rollbacks().is_empty(), "keine Rückrollstelle");
    let r = bar.rects();
    assert!(
        (r.marker.center().x - r.steps[1].1.left()).abs() < 6.0,
        "Marker vor dem zweiten Schritt: {:?} {:?}",
        r.marker,
        r.steps[1].1
    );
}

#[test]
fn ziehen_des_markers_rastet_bis_ans_ende() {
    // Zwei Körper: Der Marker lässt sich über die Körpergrenze hinweg bis ganz ans Ende ziehen.
    let (mut s, _) = chain_model();
    s.create_box(DVec3::splat(4.0)).unwrap();
    history_bar::to_start(&mut s).unwrap();
    let mut bar = Bar::new(SIZE);
    bar.settle(&mut s);
    let r = bar.rects();
    assert_eq!(history_bar::marker_position(&s), 0);
    let from = r.marker.center();
    let last = r.steps.last().unwrap().1;
    // Weit hinter den letzten Schritt: die nächste Lücke ist die ganz am Ende.
    let to = pos2(last.right() + 3.0, from.y);
    let mid = pos2((from.x + to.x) / 2.0, from.y);
    for events in [
        vec![Event::PointerMoved(from)],
        vec![button(from, true)],
        vec![Event::PointerMoved(mid)],
        vec![Event::PointerMoved(to)],
        vec![button(to, false)],
        vec![],
    ] {
        bar.frame(&mut s, events);
    }
    bar.settle(&mut s);
    assert_eq!(history_bar::marker_position(&s), 4, "ganz am Ende");
    assert_eq!(s.document.marker(), s.document.features().len());
    // Und wieder nach vorn bis an den Anfang.
    let r = bar.rects();
    let from = r.marker.center();
    let to = pos2(r.steps[0].1.left() - 3.0, from.y);
    let mid = pos2((from.x + to.x) / 2.0, from.y);
    for events in [
        vec![Event::PointerMoved(from)],
        vec![button(from, true)],
        vec![Event::PointerMoved(mid)],
        vec![Event::PointerMoved(to)],
        vec![button(to, false)],
        vec![],
    ] {
        bar.frame(&mut s, events);
    }
    bar.settle(&mut s);
    assert_eq!(history_bar::marker_position(&s), 0, "ganz am Anfang");
}

#[test]
fn pfeiltasten_am_marker_bewegen_ihn() {
    let (mut s, _) = chain_model();
    let mut bar = Bar::new(SIZE);
    bar.settle(&mut s);
    // Ohne Fokus bleibt alles.
    bar.key(&mut s, Key::ArrowLeft);
    assert_eq!(history_bar::marker_position(&s), 3);
    let marker = bar.rects().marker.center();
    bar.click(&mut s, marker);
    bar.key(&mut s, Key::ArrowLeft);
    assert_eq!(history_bar::marker_position(&s), 2);
    bar.key(&mut s, Key::ArrowLeft);
    assert_eq!(history_bar::marker_position(&s), 1);
    bar.key(&mut s, Key::ArrowRight);
    assert_eq!(history_bar::marker_position(&s), 2);
    bar.key(&mut s, Key::ArrowRight);
    assert_eq!(history_bar::marker_position(&s), 3);
    assert!(s.document.rollbacks().is_empty());
}

#[test]
fn playback_buttons_move_the_marker() {
    let (mut s, _) = chain_model();
    let mut bar = Bar::new(SIZE);
    bar.settle(&mut s);
    let r = bar.rects();
    assert!(!label(&r, "Einen Schritt vor").2, "am Ende gesperrt");
    bar.click(&mut s, label(&r, "Zum Anfang").1.center());
    assert_eq!(history_bar::marker_position(&s), 0);
    let r = bar.rects();
    assert!(!label(&r, "Einen Schritt zurück").2, "am Anfang gesperrt");
    bar.click(&mut s, label(&r, "Einen Schritt vor").1.center());
    assert_eq!(history_bar::marker_position(&s), 1);
    bar.click(&mut s, label(&r, "Zum Ende").1.center());
    assert_eq!(history_bar::marker_position(&s), 3);
    bar.click(&mut s, label(&r, "Einen Schritt zurück").1.center());
    assert_eq!(history_bar::marker_position(&s), 2);
}

#[test]
fn play_moves_one_step_every_600_ms_and_stops_at_the_end() {
    let (mut s, _) = chain_model();
    history_bar::to_start(&mut s).unwrap();
    let mut bar = Bar::new(SIZE);
    bar.settle(&mut s);
    let play = label(&bar.rects(), "Abspielen").1.center();
    bar.click(&mut s, play);
    assert!(
        bar.rects().buttons.iter().any(|(n, ..)| n == "Anhalten"),
        "läuft"
    );
    let start = history_bar::marker_position(&s);
    assert!(start <= 1, "{start}");
    // 0,1 s je Bild: nach 0,6 s ein Schritt weiter.
    bar.step = 0.1;
    let mut seen = vec![start];
    for _ in 0..40 {
        bar.frame(&mut s, vec![]);
        let p = history_bar::marker_position(&s);
        if seen.last() != Some(&p) {
            seen.push(p);
        }
    }
    assert_eq!(*seen.last().unwrap(), 3, "{seen:?}");
    for pair in seen.windows(2) {
        assert_eq!(
            pair[1],
            pair[0] + 1,
            "ein Schritt nach dem anderen: {seen:?}"
        );
    }
    let r = bar.rects();
    assert!(
        r.buttons.iter().any(|(n, ..)| n == "Abspielen"),
        "angehalten: {:?}",
        r.buttons
    );
    // Angehalten: kein Neuzeichnen mehr angefordert.
    bar.time += 1.0;
    let raw = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SIZE)),
        time: Some(bar.time),
        ..Default::default()
    };
    let out = bar
        .ctx
        .run_ui(raw, |ui| history_bar::show(ui.ctx(), &mut s));
    let delay = out
        .viewport_output
        .get(&egui::ViewportId::ROOT)
        .map_or(std::time::Duration::MAX, |v| v.repaint_delay);
    out.drop_without_applying_deltas();
    assert!(delay > std::time::Duration::from_secs(10), "{delay:?}");
}

#[test]
fn empty_document_shows_before_step_one_and_disabled_buttons() {
    let mut s = AppState::new();
    let mut bar = Bar::new(SIZE);
    let texts = bar.settle(&mut s);
    assert!(texts.iter().any(|t| t == "Vor Schritt 1"), "{texts:?}");
    let r = bar.rects();
    assert!(r.steps.is_empty());
    assert_eq!(r.buttons.len(), 5, "{:?}", r.buttons);
    assert!(r.buttons.iter().all(|(.., on)| !on), "{:?}", r.buttons);
    assert!(r.bar.width() > 100.0);
}

#[test]
fn leiste_zeigt_keinen_koerper_waehlen_text() {
    // Weder ohne noch mit Körpern fordert die Leiste, einen Körper zu wählen: sie gilt dem ganzen
    // Dokument.
    let mut s = AppState::new();
    let mut bar = Bar::new(SIZE);
    let texts = bar.settle(&mut s);
    assert!(
        !texts.iter().any(|t| t.contains("Körper wählen")),
        "{texts:?}"
    );
    let (mut s, _) = chain_model();
    s.create_box(DVec3::splat(4.0)).unwrap();
    let texts = bar.settle(&mut s);
    assert!(
        !texts.iter().any(|t| t.contains("Körper wählen")),
        "{texts:?}"
    );
    let r = bar.rects();
    assert!(
        r.buttons.iter().all(|(n, ..)| n != "Alles aktivieren"),
        "{:?}",
        r.buttons
    );
}

#[test]
fn inactive_steps_are_dimmed() {
    let (mut s, [_, e, m]) = chain_model();
    history_bar::move_marker(&mut s, 1).unwrap();
    let mut bar = Bar::new(SIZE);
    let texts = bar.settle(&mut s);
    let r = bar.rects();
    assert_eq!(r.dimmed, vec![e, m]);
    assert!(texts.iter().any(|t| t == "Schritt 1 von 3"), "{texts:?}");
}

#[test]
fn status_at_the_start_does_not_say_step_zero() {
    let (mut s, _) = chain_model();
    history_bar::to_start(&mut s).unwrap();
    let mut bar = Bar::new(SIZE);
    let texts = bar.settle(&mut s);
    assert!(texts.iter().any(|t| t == "Vor Schritt 1"), "{texts:?}");
    assert!(!texts.iter().any(|t| t.contains("Schritt 0")), "{texts:?}");
}

#[test]
fn the_global_marker_is_the_only_marker() {
    let (mut s, [_, _, m]) = chain_model();
    // Der Marker des Dokuments steht hinter der Extrusion: das Verschieben ist zurückgesetzt.
    s.document.set_marker(2).unwrap();
    s.refresh();
    let mut bar = Bar::new(SIZE);
    let texts = bar.settle(&mut s);
    assert!(texts.iter().any(|t| t == "Schritt 2 von 3"), "{texts:?}");
    let r = bar.rects();
    assert_eq!(r.dimmed, vec![m]);
    // Vorwärts geht es bis ans Ende, ohne „Alles aktivieren“ und ohne Rückrollstelle.
    assert!(r.buttons.iter().all(|(n, ..)| n != "Alles aktivieren"));
    assert!(label(&r, "Einen Schritt vor").2);
    assert!(label(&r, "Zum Ende").2);
    bar.click(&mut s, label(&r, "Einen Schritt zurück").1.center());
    assert_eq!(history_bar::marker_position(&s), 1);
    bar.click(&mut s, label(&r, "Zum Ende").1.center());
    assert_eq!(history_bar::marker_position(&s), 3);
    assert!(s.document.rollbacks().is_empty());
    assert!(!history_bar::is_locked(&s, m));
    bar.settle(&mut s);
    assert!(bar.rects().dimmed.is_empty());
}

#[test]
fn long_chain_scrolls_and_marker_stays_reachable() {
    let mut s = AppState::new();
    s.create_box(DVec3::splat(4.0)).unwrap();
    // Jedes Verschieben ein eigener Schritt (`move_body` erhöhte das letzte).
    for _ in 0..59 {
        let body = s.bodies[0].source;
        s.add_feature(
            None,
            planora_feature::FeatureKind::Move {
                body,
                delta: DVec3::X,
            },
        )
        .unwrap();
    }
    assert_eq!(history_bar::steps(&s).len(), 60);
    let mut bar = Bar::new(vec2(1100.0, 700.0));
    bar.settle(&mut s);
    let r = bar.rects();
    assert_eq!(r.steps.len(), 60);
    let content: f32 = r.steps.iter().map(|(_, x)| x.width()).sum();
    assert!(content > r.strip.width(), "Leiste schmaler als die Kette");
    assert!(r.bar.contains_rect(r.strip));
    // Am Ende: der Marker ist sichtbar.
    assert!(
        r.strip.contains(r.marker.center()),
        "{:?} in {:?}",
        r.marker,
        r.strip
    );
    // Zum Anfang: die Leiste rollt mit.
    bar.click(&mut s, label(&r, "Zum Anfang").1.center());
    bar.settle(&mut s);
    assert_eq!(history_bar::marker_position(&s), 0);
    let r = bar.rects();
    assert!(
        r.strip.contains(r.marker.center()),
        "{:?} in {:?}",
        r.marker,
        r.strip
    );
    assert!(
        r.strip.contains(r.steps[0].1.center()),
        "erster Schritt sichtbar"
    );
}

// ---- In der App -------------------------------------------------------------------------------

fn library_ws() -> Workspace {
    let root = common::temp_root("planora-history-bar");
    Workspace::new(Some(Library::open(&root).unwrap()), Config::default())
}

fn overlaps(a: Rect, b: Rect) -> bool {
    let i = a.intersect(b);
    i.width() > 0.5 && i.height() > 0.5
}

#[test]
fn bar_does_not_overlap_toolbar() {
    for size in [vec2(1400.0, 900.0), vec2(1100.0, 700.0)] {
        let mut app = PlanoraApp::for_tests(library_ws());
        let state = &mut app.ws_mut().active_tab_mut().state;
        state.create_box(DVec3::splat(100.0)).unwrap();
        let c = egui::Context::default();
        c.set_fonts(fonts::definitions());
        theme::apply(&c, true);
        let mut free = Rect::NOTHING;
        for i in 0..4 {
            let out = c.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
                    time: Some(f64::from(i) / 60.0),
                    ..Default::default()
                },
                |ui| free = shell_panels::show_fields(ui.ctx(), &mut app),
            );
            out.drop_without_applying_deltas();
        }
        let bar = history_bar::bar_rects(&c).bar;
        assert!(bar.width() > 100.0, "{size:?}: Leiste fehlt {bar:?}");
        let fields = shell_panels::field_rects(&c);
        let names: Vec<&str> = fields.iter().map(|(n, _)| *n).collect();
        assert!(names.contains(&"Verlauf"), "{names:?}");
        for (name, rect) in &fields {
            if *name != "Verlauf" {
                assert!(
                    !overlaps(bar, *rect),
                    "{size:?}: Leiste {bar:?} überlappt {name} {rect:?}"
                );
            }
        }
        let bottom = fields.iter().find(|(n, _)| *n == "unten").unwrap().1;
        assert!(bar.bottom() < bottom.top(), "über dem Befehlsfeld");
        assert!(
            !overlaps(bar, free),
            "{size:?}: über der freien Fläche {free:?}"
        );
        assert!(Rect::from_min_size(Pos2::ZERO, size).contains_rect(bar));
    }
}

#[test]
fn bar_is_locked_while_a_prompt_is_open() {
    let (mut s, _) = chain_model();
    let mut bar = Bar::new(SIZE);
    let rect = history_bar::default_rect(Rect::from_min_size(Pos2::ZERO, SIZE));
    for _ in 0..3 {
        bar.time += bar.step;
        let raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SIZE)),
            time: Some(bar.time),
            ..Default::default()
        };
        let out = bar.ctx.run_ui(raw, |ui| {
            history_bar::show_with(
                ui.ctx(),
                &mut s,
                rect,
                Some("Zuerst die Rückfrage beantworten."),
            )
        });
        out.drop_without_applying_deltas();
    }
    let r = bar.rects();
    assert!(r.buttons.iter().all(|(.., on)| !on), "{:?}", r.buttons);
    assert_eq!(history_bar::marker_position(&s), 3);
}

#[test]
fn hover_shows_the_most_important_dimensions() {
    let (s, [_, e, _]) = chain_model();
    let kind = &s.document.feature(e).unwrap().kind;
    let rows = history_bar::hover_rows(&s, kind);
    assert!(rows.len() <= 2, "{rows:?}");
    assert_eq!(
        rows[0].0, "Höhe",
        "bei der Extrusion zuerst die Höhe: {rows:?}"
    );
}

// ---- Fenstertest: schmale Leiste (800 × 600) ---------------------------------------------------

/// Die Schrittreihe überdeckt den Stand rechts nicht und bleibt mindestens `min` breit.
fn assert_strip_clear_of_status(r: &BarRects, what: &str, min: f32) {
    assert!(
        !r.strip.intersects(r.status),
        "{what}: Reihe {:?} überdeckt den Stand {:?}",
        r.strip,
        r.status
    );
    assert!(
        r.bar.contains_rect(r.strip),
        "{what}: {:?} in {:?}",
        r.strip,
        r.bar
    );
    assert!(
        r.strip.width() >= min,
        "{what}: Reihe zu schmal: {:?}",
        r.strip
    );
}

#[test]
fn narrow_bar_keeps_the_status_text_clear_of_the_steps() {
    let mut s = AppState::new();
    s.create_box(DVec3::splat(4.0)).unwrap();
    s.move_body(0, DVec3::X).unwrap();
    let mut bar = Bar::new(vec2(800.0, 600.0));
    bar.settle(&mut s);
    // Die Leiste ist hier nur gut 240 px breit: Der Stand entfällt, die Reihe zeigt zwei
    // Schritte.
    let r = bar.rects();
    assert_strip_clear_of_status(&r, "zwei Schritte", 2.0 * 30.0);
    // Marker am Anfang: der Stand heißt „Vor Schritt 1“ (kurz „0/2“), die Reihe bleibt frei.
    history_bar::to_start(&mut s).unwrap();
    bar.settle(&mut s);
    let r = bar.rects();
    assert_strip_clear_of_status(&r, "am Anfang", 2.0 * 30.0);
}

#[test]
fn wide_bar_shows_the_full_status_text() {
    let mut s = AppState::new();
    s.create_box(DVec3::splat(4.0)).unwrap();
    s.move_body(0, DVec3::X).unwrap();
    let mut bar = Bar::new(SIZE);
    let texts = bar.settle(&mut s);
    assert!(texts.iter().any(|t| t == "Schritt 2 von 2"), "{texts:?}");
    let r = bar.rects();
    assert!(r.status != Rect::NOTHING);
    assert_strip_clear_of_status(&r, "breit", 3.0 * 30.0);
}

/// Ein Bild der Leiste mit anschließender Beobachtung für Rückgängig, wie in `PlanoraApp`.
fn gesture_frame(ctx: &egui::Context, ws: &mut Workspace, time: f64, events: Vec<Event>) {
    let raw = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SIZE)),
        time: Some(time),
        events,
        ..Default::default()
    };
    let out = ctx.run_ui(raw, |ui| {
        history_bar::show(ui.ctx(), &mut ws.active_tab_mut().state)
    });
    out.drop_without_applying_deltas();
    ws.observe_history(history_bar::is_playing(ctx));
}

#[test]
fn abspielen_ist_ein_rueckgaengig_schritt() {
    let mut ws = library_ws();
    {
        let s = &mut ws.active_tab_mut().state;
        s.create_box(DVec3::splat(4.0)).unwrap();
        s.move_body(0, DVec3::X).unwrap();
        s.create_box(DVec3::splat(2.0)).unwrap();
    }
    ws.observe_history(false);
    history_bar::to_start(&mut ws.active_tab_mut().state).unwrap();
    ws.observe_history(false);
    let ctx = egui::Context::default();
    ctx.set_fonts(fonts::definitions());
    theme::apply(&ctx, true);
    let mut time = 0.0;
    gesture_frame(&ctx, &mut ws, time, vec![]);
    gesture_frame(&ctx, &mut ws, time + 0.01, vec![]);
    let before = ws.active_tab().history().undo_len();
    let play = history_bar::bar_rects(&ctx)
        .buttons
        .iter()
        .find(|b| b.0 == "Abspielen")
        .expect("Knopf Abspielen")
        .1
        .center();
    for pressed in [true, false] {
        time += 0.1;
        let ev = vec![
            Event::PointerMoved(play),
            Event::PointerButton {
                pos: play,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            },
        ];
        gesture_frame(&ctx, &mut ws, time, ev);
    }
    let mut max_during = before;
    for _ in 0..80 {
        time += 0.1;
        gesture_frame(&ctx, &mut ws, time, vec![]);
        if !history_bar::is_playing(&ctx) {
            break;
        }
        // Solange es läuft, kommt kein Eintrag dazu; erst das Ende der Geste schreibt ihn.
        max_during = max_during.max(ws.active_tab().history().undo_len());
    }
    assert!(!history_bar::is_playing(&ctx), "Wiedergabe ist zu Ende");
    assert_eq!(max_during, before, "während der Wiedergabe kein Eintrag");
    gesture_frame(&ctx, &mut ws, time + 0.1, vec![]);
    let state = &ws.active_tab().state;
    assert_eq!(history_bar::marker_position(state), 3, "am Ende");
    let h = ws.active_tab().history();
    assert_eq!(
        h.undo_len(),
        before + 1,
        "die ganze Wiedergabe: ein Schritt"
    );
    assert_eq!(h.undo_label(), Some("Zeitleistenmarke setzen"));
}
