//! Zeitleiste wie Fusion, Task 9: Schritte in der Leiste ziehen (Umordnen) mit Rückmeldung.
//! Ohne Fenster: Rohereignisse je Bild gegen einen egui-Kontext, mit Arbeitsbereich für das
//! Rückgängig.

mod common;

use egui::{Event, Key, Modifiers, PointerButton, Pos2, Rect, Vec2, pos2, vec2};
use planora_app::history_bar::{self, DRAG_THRESHOLD_PX};
use planora_app::state::*;
use planora_app::workspace::Workspace;
use planora_app::{fonts, theme};
use planora_feature::{FeatureId, SketchPlane};
use planora_math::{DVec2, DVec3};
use planora_project::config::Config;
use planora_project::library::Library;

const SIZE: Vec2 = vec2(1400.0, 900.0);

struct Rig {
    ctx: egui::Context,
    ws: Workspace,
    time: f64,
    cursor: egui::CursorIcon,
    accesskit: Vec<String>,
    mods: Modifiers,
    focused: bool,
    /// Zeilen des Hinweises „Hier nicht möglich“ im letzten Bild (0: nicht da).
    refusal_rows: usize,
}

impl Rig {
    fn new(ws: Workspace) -> Rig {
        let ctx = egui::Context::default();
        ctx.set_fonts(fonts::definitions());
        ctx.enable_accesskit();
        theme::apply(&ctx, true);
        let mut rig = Rig {
            ctx,
            ws,
            time: 0.0,
            cursor: egui::CursorIcon::Default,
            accesskit: Vec::new(),
            mods: Modifiers::NONE,
            focused: true,
            refusal_rows: 0,
        };
        rig.settle();
        rig
    }

    /// Ein Bild; liefert die gezeichneten Texte.
    fn frame(&mut self, events: Vec<Event>) -> Vec<String> {
        self.time += 1.0 / 60.0;
        let mut events = events;
        if self.mods != Modifiers::NONE {
            events.insert(0, Event::ModifiersChanged(self.mods));
        }
        let raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SIZE)),
            time: Some(self.time),
            focused: self.focused,
            events,
            ..Default::default()
        };
        let ws = &mut self.ws;
        let mut out = self.ctx.run_ui(raw, |ui| {
            history_bar::show(ui.ctx(), &mut ws.active_tab_mut().state)
        });
        self.ws.observe_history(history_bar::is_playing(&self.ctx));
        self.cursor = out.platform_output.cursor_icon;
        self.accesskit = out
            .platform_output
            .accesskit_update
            .take()
            .map(|u| {
                u.nodes
                    .iter()
                    .filter_map(|(_, n)| n.label().map(str::to_owned))
                    .collect()
            })
            .unwrap_or_default();
        fn rows(shape: &egui::Shape) -> usize {
            match shape {
                egui::Shape::Vec(v) => v.iter().map(rows).max().unwrap_or(0),
                egui::Shape::Text(t) if t.galley.text().starts_with("Hier nicht") => {
                    t.galley.rows.len()
                }
                _ => 0,
            }
        }
        self.refusal_rows = out.shapes.iter().map(|s| rows(&s.shape)).max().unwrap_or(0);
        let texts = planora_app::testing::collect_texts(&out)
            .lines()
            .map(str::to_owned)
            .collect();
        out.drop_without_applying_deltas();
        texts
    }

    fn settle(&mut self) {
        for _ in 0..3 {
            self.frame(vec![]);
        }
    }

    fn state(&self) -> &AppState {
        &self.ws.active_tab().state
    }

    fn state_mut(&mut self) -> &mut AppState {
        &mut self.ws.active_tab_mut().state
    }

    fn order(&self) -> Vec<FeatureId> {
        self.state()
            .document
            .features()
            .iter()
            .map(|f| f.id)
            .collect()
    }

    fn undo_len(&self) -> usize {
        self.ws.active_tab().history().undo_len()
    }

    fn step_center(&self, id: FeatureId) -> Pos2 {
        history_bar::bar_rects(&self.ctx)
            .steps
            .iter()
            .find(|(i, _)| *i == id)
            .expect("Schritt in der Leiste")
            .1
            .center()
    }

    /// x der Lücke vor dem Schritt `id` (die Mitte zwischen ihm und seinem Vorgänger).
    fn gap_before(&self, id: FeatureId) -> Pos2 {
        let c = self.step_center(id);
        pos2(c.x - 15.0 - 2.0, c.y)
    }

    fn gap_after(&self, id: FeatureId) -> Pos2 {
        let c = self.step_center(id);
        pos2(c.x + 15.0 + 2.0, c.y)
    }

    fn press(&mut self, p: Pos2) {
        self.frame(vec![Event::PointerMoved(p)]);
        self.frame(vec![button(p, PointerButton::Primary, true)]);
    }

    fn move_to(&mut self, from: Pos2, to: Pos2) -> Vec<String> {
        let mid = from + (to - from) * 0.5;
        self.frame(vec![Event::PointerMoved(mid)]);
        self.frame(vec![Event::PointerMoved(to)]);
        self.frame(vec![])
    }

    fn release(&mut self, p: Pos2) {
        self.frame(vec![button(p, PointerButton::Primary, false)]);
        self.settle();
    }

    /// Von `from` nach `to` ziehen und loslassen; liefert die Texte mitten im Zug.
    fn drag(&mut self, from: Pos2, to: Pos2) -> Vec<String> {
        self.press(from);
        let during = self.move_to(from, to);
        self.release(to);
        during
    }

    /// Ein Bild ohne die Leiste (anderer Tab, Skizze).
    fn frame_without_bar(&mut self) {
        self.time += 1.0 / 60.0;
        let raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SIZE)),
            time: Some(self.time),
            ..Default::default()
        };
        let out = self.ctx.run_ui(raw, |_ui| {});
        out.drop_without_applying_deltas();
    }

    fn esc(&mut self) {
        let ev = |pressed| Event::Key {
            key: Key::Escape,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: Modifiers::NONE,
        };
        self.frame(vec![ev(true), ev(false)]);
    }
}

fn button(p: Pos2, b: PointerButton, pressed: bool) -> Event {
    Event::PointerButton {
        pos: p,
        button: b,
        pressed,
        modifiers: Modifiers::NONE,
    }
}

fn body_of(s: &AppState, feature: FeatureId) -> usize {
    s.bodies
        .iter()
        .position(|b| b.source.feature == feature)
        .expect("Körper sichtbar")
}

/// Skizze, Extrusion, Verschieben und zwei lose Quader: `[skizze, extrusion, verschieben, a, b]`.
fn build(s: &mut AppState) -> [FeatureId; 5] {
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
    s.move_body(body_of(s, e), DVec3::X).unwrap();
    let m = s.document.features().last().unwrap().id;
    let a = s.create_box(DVec3::splat(4.0)).unwrap();
    let b = s.create_box(DVec3::splat(2.0)).unwrap();
    [sk, e, m, a, b]
}

fn neu() -> (Rig, [FeatureId; 5]) {
    let root = common::temp_root("planora-timeline-drag");
    let mut ws = Workspace::new(Some(Library::open(&root).unwrap()), Config::default());
    let ids = build(&mut ws.active_tab_mut().state);
    ws.observe_history(false);
    (Rig::new(ws), ids)
}

fn has(texts: &[String], needle: &str) -> bool {
    texts.iter().any(|t| t.contains(needle))
}

#[test]
fn unter_vier_pixeln_bleibt_es_ein_klick() {
    let (mut rig, [_, e, ..]) = neu();
    let order = rig.order();
    let undo = rig.undo_len();
    let from = rig.step_center(e);
    rig.drag(from, from + vec2(DRAG_THRESHOLD_PX - 1.0, 0.0));
    assert_eq!(rig.state().selected_feature, Some(e), "ein Klick wählt");
    assert_eq!(rig.order(), order);
    assert_eq!(rig.undo_len(), undo, "kein Rückgängig-Eintrag");
}

#[test]
fn erlaubtes_ziehen_ist_ein_schritt_schritte_verschieben() {
    let (mut rig, [sk, e, m, a, b]) = neu();
    let undo = rig.undo_len();
    let selected = rig.state().selected_feature;
    let from = rig.step_center(a);
    let to = rig.gap_before(sk);
    let during = rig.drag(from, to);
    assert!(has(&during, "Hier einfügen"), "Rückmeldung: {during:?}");
    assert_eq!(rig.order(), vec![a, sk, e, m, b]);
    assert_eq!(rig.undo_len(), undo + 1, "ein Rückgängig-Schritt");
    assert_eq!(
        rig.ws.active_tab().history().undo_label(),
        Some("Schritte verschieben")
    );
    assert_eq!(
        rig.state().selected_feature,
        selected,
        "das Ziehen wählt nichts"
    );
}

#[test]
fn ziehen_ans_ende_und_mehrere_gewaehlte() {
    let (mut rig, [sk, e, m, a, b]) = neu();
    // Wahl: a und b; ziehen an a nimmt beide mit.
    let c = rig.step_center(a);
    rig.click(c);
    let c2 = rig.step_center(b);
    rig.ctrl_click(c2);
    let undo = rig.undo_len();
    let from = rig.step_center(a);
    let to = rig.gap_before(e);
    rig.drag(from, to);
    assert_eq!(rig.order(), vec![sk, a, b, e, m]);
    assert_eq!(rig.undo_len(), undo + 1);
    // Ans Ende: die Lücke hinter dem letzten Schritt.
    let (mut rig, [sk, e, m, a, b]) = neu();
    let from = rig.step_center(a);
    let to = rig.gap_after(b);
    rig.drag(from, to);
    assert_eq!(rig.order(), vec![sk, e, m, b, a]);
}

impl Rig {
    fn click(&mut self, p: Pos2) {
        self.press(p);
        self.release(p);
    }

    fn ctrl_click(&mut self, p: Pos2) {
        self.mods = Modifiers::COMMAND | Modifiers::CTRL;
        self.click(p);
        self.mods = Modifiers::NONE;
        self.frame(vec![Event::ModifiersChanged(Modifiers::NONE)]);
    }
}

#[test]
fn verbotenes_ziehen_zeigt_grund_und_aendert_nichts() {
    let (mut rig, [sk, e, ..]) = neu();
    let order = rig.order();
    let undo = rig.undo_len();
    let selected = rig.state().selected_feature;
    let from = rig.step_center(e);
    let to = rig.gap_before(sk);
    rig.press(from);
    let during = rig.move_to(from, to);
    assert!(
        has(&during, "„Extrusion: Skizze 1“ braucht „Skizze 1“ davor."),
        "Grund im Tooltip: {during:?}"
    );
    assert!(has(&during, "Hier nicht möglich"), "{during:?}");
    assert_eq!(rig.cursor, egui::CursorIcon::NotAllowed);
    rig.release(to);
    assert_eq!(rig.order(), order, "nichts geändert");
    assert_eq!(rig.undo_len(), undo);
    assert_eq!(rig.state().selected_feature, selected, "auch kein Klick");
    assert_eq!(
        rig.state().message,
        None,
        "ein verbotenes Ziel meldet beim Loslassen nichts"
    );
}

/// Handtest dev.10, Teil 5: Der Grund stand ein Wort je Zeile, sechs Zeilen hoch.
#[test]
fn der_grund_am_verbotenen_ziel_ist_breit_genug() {
    let (mut rig, [sk, _, m, _, last]) = neu();
    let from = rig.step_center(m);
    let allowed = rig.gap_after(last);
    let refused = rig.gap_before(sk);
    rig.press(from);
    // Erst ein erlaubtes Ziel (kurzer Text), dann das verbotene.
    let text = rig.move_to(from, allowed);
    assert!(has(&text, "Hier einfügen"), "{text:?}");
    // Ohne Bild dazwischen: War der Hinweis zu, misst egui ihn neu und der Fehler bleibt aus.
    rig.frame(vec![Event::PointerMoved(refused)]);
    rig.frame(vec![]);
    assert!(
        (1..=2).contains(&rig.refusal_rows),
        "{} Zeilen",
        rig.refusal_rows
    );
    rig.release(refused);
}

#[test]
fn esc_und_rechtsklick_brechen_ohne_spur_ab() {
    for right_click in [false, true] {
        let (mut rig, [sk, _, _, a, _]) = neu();
        let order = rig.order();
        let undo = rig.undo_len();
        let selected = rig.state().selected_feature;
        let from = rig.step_center(a);
        let to = rig.gap_before(sk);
        rig.press(from);
        let during = rig.move_to(from, to);
        assert!(has(&during, "Hier einfügen"), "läuft: {during:?}");
        if right_click {
            rig.frame(vec![button(to, PointerButton::Secondary, true)]);
            rig.frame(vec![button(to, PointerButton::Secondary, false)]);
        } else {
            rig.esc();
        }
        let after = rig.frame(vec![]);
        assert!(!has(&after, "Hier einfügen"), "Anzeige weg: {after:?}");
        rig.release(to);
        assert_eq!(rig.order(), order, "rechts: {right_click}");
        assert_eq!(rig.undo_len(), undo, "rechts: {right_click}");
        assert_eq!(rig.state().selected_feature, selected);
        assert!(rig.state().timeline_selection.is_empty());
    }
}

#[test]
fn ziehen_ohne_aenderung_legt_keinen_schritt_an() {
    let (mut rig, [_, e, m, ..]) = neu();
    let order = rig.order();
    let undo = rig.undo_len();
    // Die eigene Lücke (hinter dem Schritt, vor dem Nachfolger) und die davor.
    for to in [rig.gap_after(e), rig.gap_before(e)] {
        let from = rig.step_center(e);
        let during = rig.drag(from, to);
        assert!(!has(&during, "Hier nicht möglich"), "{during:?}");
        assert_eq!(rig.order(), order);
        assert_eq!(rig.undo_len(), undo);
    }
    // Eine Lücke zwischen zwei Gewählten.
    let ce = rig.step_center(e);
    rig.click(ce);
    let cm = rig.step_center(m);
    rig.ctrl_click(cm);
    let undo = rig.undo_len();
    let from = rig.step_center(e);
    let to = rig.gap_before(m);
    rig.drag(from, to);
    assert_eq!(rig.order(), order);
    assert_eq!(rig.undo_len(), undo);
}

#[test]
fn marker_nicht_am_ende_startet_kein_ziehen_und_meldet() {
    let (mut rig, [sk, _, _, a, _]) = neu();
    history_bar::move_marker(rig.state_mut(), 2).unwrap();
    rig.settle();
    let order = rig.order();
    let from = rig.step_center(a);
    let to = rig.gap_before(sk);
    let during = rig.drag(from, to);
    assert!(!has(&during, "Hier einfügen"), "{during:?}");
    assert_eq!(rig.order(), order);
    assert_eq!(
        rig.state().message.as_deref(),
        Some("Zum Umordnen zuerst ans Ende der Zeitleiste springen.")
    );
    assert_eq!(history_bar::marker_position(rig.state()), 2);
}

#[test]
fn schreibgeschuetzt_und_offene_skizze_ziehen_nicht() {
    // Alte Version: schreibgeschützt.
    let (mut rig, [sk, _, _, a, _]) = neu();
    rig.state_mut().read_only_view = true;
    assert!(history_bar::can_start_drag(rig.state()).is_err());
    let order = rig.order();
    let from = rig.step_center(a);
    let to = rig.gap_before(sk);
    rig.drag(from, to);
    assert_eq!(rig.order(), order);
    // Offene Skizze.
    let (mut rig, [sk, _, _, a, _]) = neu();
    rig.state_mut().open_sketch(sk).unwrap();
    assert!(history_bar::can_start_drag(rig.state()).is_err());
    rig.settle();
    let order = rig.order();
    let from = rig.step_center(a);
    let to = rig.gap_before(sk);
    rig.drag(from, to);
    assert_eq!(rig.order(), order);
    // Und ohne Hindernis geht es.
    let (rig, _) = neu();
    assert!(history_bar::can_start_drag(rig.state()).is_ok());
}

#[test]
fn accesskit_texte_fuer_schritt_und_einfuegelinie() {
    let (mut rig, [sk, e, _, a, _]) = neu();
    assert!(
        rig.accesskit
            .iter()
            .any(|l| l == "Schritt 2: Extrusion: Skizze 1, aktiv"),
        "{:?}",
        rig.accesskit
    );
    let from = rig.step_center(a);
    rig.press(from);
    rig.move_to(from, rig.gap_before(sk));
    assert!(
        rig.accesskit.iter().any(|l| l == "Hier einfügen"),
        "{:?}",
        rig.accesskit
    );
    rig.release(rig.gap_before(sk));
    let from = rig.step_center(e);
    let to = rig.gap_before(sk);
    rig.press(from);
    rig.move_to(from, to);
    assert!(
        rig.accesskit
            .iter()
            .any(|l| l.starts_with("Hier nicht möglich: ")),
        "{:?}",
        rig.accesskit
    );
    rig.release(to);
}

#[test]
fn am_rand_rollt_die_reihe() {
    let root = common::temp_root("planora-timeline-drag-scroll");
    let mut ws = Workspace::new(Some(Library::open(&root).unwrap()), Config::default());
    {
        let s = &mut ws.active_tab_mut().state;
        for _ in 0..70 {
            s.create_box(DVec3::splat(1.0)).unwrap();
        }
    }
    ws.observe_history(false);
    let mut rig = Rig::new(ws);
    let first = rig.order()[0];
    let strip = history_bar::bar_rects(&rig.ctx).strip;
    // Ein sichtbarer Schritt nahe dem linken Rand; losgelassen wird am linken Rand der Reihe:
    // die Reihe rollt nach rechts (zum Anfang hin).
    let near = rig
        .order()
        .into_iter()
        .min_by(|a, b| {
            let d = |id: &FeatureId| (rig.step_center(*id).x - (strip.left() + 80.0)).abs();
            d(a).total_cmp(&d(b))
        })
        .unwrap();
    let from = rig.step_center(near);
    let before = rig.step_center(first).x;
    let edge = pos2(strip.left() + 6.0, from.y);
    rig.press(from);
    rig.move_to(from, edge);
    for _ in 0..30 {
        rig.frame(vec![]);
    }
    let after = rig.step_center(first).x;
    assert!(after > before + 50.0, "gerollt: {before} -> {after}");
    rig.esc();
    rig.release(edge);
}

#[test]
fn esc_beim_ziehen_leert_die_auswahl_nicht() {
    let (mut rig, [sk, e, _, a, _]) = neu();
    // Ein Klick wählt `e` und gibt dem Marker den Fokus (Esc leert sonst die Auswahl).
    let ce = rig.step_center(e);
    rig.click(ce);
    assert_eq!(rig.state().selected_feature, Some(e));
    let from = rig.step_center(a);
    let to = rig.gap_before(sk);
    rig.press(from);
    rig.move_to(from, to);
    rig.esc();
    rig.release(to);
    assert_eq!(
        rig.state().selected_feature,
        Some(e),
        "Esc brach nur das Ziehen ab"
    );
    // Ohne Ziehen leert Esc die Auswahl weiterhin.
    rig.esc();
    rig.settle();
    assert!(rig.state().timeline_selection.is_empty());
}

#[test]
fn tooltip_am_schritt_nennt_den_weg_zum_umordnen_nur_abseits_des_endes() {
    let hover = |rig: &mut Rig, id: FeatureId| {
        let p = rig.step_center(id);
        rig.frame(vec![Event::PointerMoved(p)]);
        let mut texts = Vec::new();
        for _ in 0..90 {
            texts = rig.frame(vec![]);
        }
        texts
    };
    let (mut rig, [_, e, ..]) = neu();
    let at_end = hover(&mut rig, e);
    assert!(has(&at_end, "Doppelklick"), "Tooltip erscheint: {at_end:?}");
    assert!(!has(&at_end, "Zum Umordnen erst ans Ende springen."));
    history_bar::move_marker(rig.state_mut(), 2).unwrap();
    rig.settle();
    let elsewhere = hover(&mut rig, e);
    assert!(
        has(&elsewhere, "Zum Umordnen erst ans Ende springen."),
        "{elsewhere:?}"
    );
}

/// Nach dem Abbruch: nichts verändert, und ein neuer Zug geht wieder.
fn assert_ohne_spur(rig: &mut Rig, order: &[FeatureId], undo: usize, selected: Option<FeatureId>) {
    assert_eq!(rig.order(), order);
    assert_eq!(rig.undo_len(), undo, "kein Rückgängig-Eintrag");
    assert_eq!(rig.state().selected_feature, selected);
    assert_eq!(rig.state().message, None);
    assert_eq!(history_bar::marker_position(rig.state()), order.len());
}

#[test]
fn fensterfokus_verloren_bricht_den_zug_ohne_spur_ab() {
    let (mut rig, [sk, _, _, a, _]) = neu();
    let order = rig.order();
    let undo = rig.undo_len();
    let selected = rig.state().selected_feature;
    let from = rig.step_center(a);
    let to = rig.gap_before(sk);
    rig.press(from);
    let during = rig.move_to(from, to);
    assert!(has(&during, "Hier einfügen"));
    rig.focused = false;
    rig.frame(vec![Event::WindowFocused(false)]);
    let after = rig.frame(vec![]);
    assert!(!has(&after, "Hier einfügen"), "Anzeige weg: {after:?}");
    // Das Loslassen kommt erst nach der Rückkehr (oder nie): kein Verschieben.
    rig.focused = true;
    rig.frame(vec![Event::WindowFocused(true)]);
    rig.release(to);
    assert_ohne_spur(&mut rig, &order, undo, selected);
}

#[test]
fn tabwechsel_bricht_den_zug_ohne_spur_ab() {
    let (mut rig, [sk, _, _, a, _]) = neu();
    let order = rig.order();
    let undo = rig.undo_len();
    let selected = rig.state().selected_feature;
    let from = rig.step_center(a);
    let to = rig.gap_before(sk);
    rig.press(from);
    let during = rig.move_to(from, to);
    assert!(has(&during, "Hier einfügen"));
    // Die Leiste dieses Tabs wird ein paar Bilder nicht gezeichnet.
    for _ in 0..3 {
        rig.frame_without_bar();
    }
    // Die Maustaste wird woanders losgelassen, danach ist die Leiste wieder da.
    rig.release(to);
    assert_ohne_spur(&mut rig, &order, undo, selected);
    // Und auch bei noch gedrückter Taste: kein Weiterziehen auf altem Urteil.
    rig.press(from);
    rig.move_to(from, to);
    rig.frame_without_bar();
    rig.frame_without_bar();
    let back = rig.frame(vec![]);
    assert!(!has(&back, "Hier einfügen"), "{back:?}");
    rig.release(to);
    assert_ohne_spur(&mut rig, &order, undo, selected);
}

#[test]
fn rueckgaengig_mitten_im_zug_bricht_ohne_spur_ab() {
    let (mut rig, [sk, _, _, a, b]) = neu();
    let original = rig.order();
    // Ein erster Zug (ein Rückgängig-Eintrag), den Strg+Z mitten im zweiten wieder aufhebt.
    let from = rig.step_center(a);
    let to = rig.gap_before(sk);
    rig.drag(from, to);
    assert_ne!(rig.order(), original);
    let from = rig.step_center(b);
    let to = rig.gap_before(sk);
    rig.press(from);
    let during = rig.move_to(from, to);
    assert!(has(&during, "Hier einfügen"));
    rig.ws.active_tab_mut().undo().unwrap();
    let after = rig.frame(vec![]);
    assert!(!has(&after, "Hier einfügen"), "Anzeige weg: {after:?}");
    let undo = rig.undo_len();
    rig.release(to);
    assert_eq!(rig.order(), original, "nur das Rückgängig wirkte");
    assert_eq!(rig.undo_len(), undo, "der Zug legte nichts an");
    assert_eq!(rig.state().message, None);
}

// ---------- Task 13: Ziehen mit Gruppen ----------

/// Fünf lose Quader `[a, b, c, d, e]`, die Schritte `members` gruppiert (aufgeklappt, ohne
/// Umbenennen).
fn mit_gruppe(members: &[usize]) -> (Rig, [FeatureId; 5], planora_feature::TimelineGroupId) {
    let root = common::temp_root("planora-timeline-drag-groups");
    let mut ws = Workspace::new(Some(Library::open(&root).unwrap()), Config::default());
    let s = &mut ws.active_tab_mut().state;
    let ids: Vec<FeatureId> = (0..5)
        .map(|i| s.create_box(DVec3::splat(1.0 + i as f64)).unwrap())
        .collect();
    ws.observe_history(false);
    let s = &mut ws.active_tab_mut().state;
    let chosen: Vec<FeatureId> = members.iter().map(|i| ids[*i]).collect();
    history_bar::click_step(s, chosen[0], history_bar::SelectMods::default());
    for id in &chosen[1..] {
        history_bar::click_step(
            s,
            *id,
            history_bar::SelectMods {
                ctrl: true,
                ..Default::default()
            },
        );
    }
    let g = history_bar::create_group(s).unwrap();
    s.timeline_group_rename = None;
    history_bar::clear_selection(s);
    ws.observe_history(false);
    (Rig::new(ws), ids.try_into().unwrap(), g)
}

impl Rig {
    fn members(&self, g: planora_feature::TimelineGroupId) -> Vec<FeatureId> {
        self.state()
            .document
            .timeline_groups()
            .group(g)
            .map(|x| x.members.clone())
            .unwrap_or_default()
    }

    fn group_box(&self) -> history_bar::GroupBox {
        history_bar::bar_rects(&self.ctx).groups[0].clone()
    }

    /// Außenrand vorn: die Lücke vor dem Kopf der Klammer.
    fn outer_front(&self) -> Pos2 {
        let h = self.group_box().head;
        pos2(h.left() - 2.0, h.center().y)
    }
}

#[test]
fn ziehen_auf_innenrand_macht_zum_mitglied_aussen_nicht() {
    // Innenrand vorn: e kommt vor b in die Gruppe.
    let (mut rig, [a, b, c, d, e], g) = mit_gruppe(&[1, 2]);
    let undo = rig.undo_len();
    let (from, to) = (rig.step_center(e), rig.gap_before(b));
    let during = rig.drag(from, to);
    assert!(has(&during, "Hier einfügen"), "{during:?}");
    assert_eq!(rig.order(), vec![a, e, b, c, d]);
    assert_eq!(rig.members(g), vec![e, b, c], "Innenrand vorn: Mitglied");
    assert_eq!(rig.undo_len(), undo + 1, "ein Rückgängig-Schritt");
    // Außenrand vorn: d kommt vor die Klammer, nicht hinein.
    let (mut rig, [a, b, c, d, e], g) = mit_gruppe(&[1, 2]);
    let (from, to) = (rig.step_center(d), rig.outer_front());
    rig.drag(from, to);
    assert_eq!(rig.order(), vec![a, d, b, c, e]);
    assert_eq!(rig.members(g), vec![b, c], "Außenrand vorn: kein Mitglied");
    // Innenrand hinten: a kommt hinter c in die Gruppe.
    let (mut rig, [a, b, c, d, e], g) = mit_gruppe(&[1, 2]);
    let (from, to) = (rig.step_center(a), rig.gap_after(c));
    rig.drag(from, to);
    assert_eq!(rig.order(), vec![b, c, a, d, e]);
    assert_eq!(rig.members(g), vec![b, c, a], "Innenrand hinten: Mitglied");
    // Außenrand hinten (die Lücke vor d): a bleibt draußen.
    let (mut rig, [a, b, c, d, e], g) = mit_gruppe(&[1, 2]);
    let (from, to) = (rig.step_center(a), rig.gap_before(d));
    rig.drag(from, to);
    assert_eq!(rig.order(), vec![b, c, a, d, e]);
    assert_eq!(
        rig.members(g),
        vec![b, c],
        "Außenrand hinten: kein Mitglied"
    );
    // Zwischen zwei Mitgliedern: Mitglied.
    let (mut rig, [a, b, c, d, e], g) = mit_gruppe(&[1, 2]);
    let (from, to) = (rig.step_center(e), rig.gap_before(c));
    rig.drag(from, to);
    assert_eq!(rig.order(), vec![a, b, e, c, d]);
    assert_eq!(rig.members(g), vec![b, e, c]);
}

#[test]
fn mitglied_aus_der_klammer_ziehen_nimmt_es_heraus_leere_gruppe_entfaellt() {
    let (mut rig, [a, b, c, d, e], g) = mit_gruppe(&[1, 2, 3]);
    // Das letzte Mitglied auf den Außenrand hinten: gleiche Reihenfolge, nur die Gruppe ändert
    // sich, ein Rückgängig-Schritt.
    let undo = rig.undo_len();
    let (from, to) = (rig.step_center(d), rig.gap_before(e));
    rig.drag(from, to);
    assert_eq!(rig.order(), vec![a, b, c, d, e]);
    assert_eq!(rig.members(g), vec![b, c]);
    assert_eq!(rig.undo_len(), undo + 1);
    // Das erste Mitglied auf den Außenrand vorn (die Lücke vor dem Kopf): ebenso.
    let (from, to) = (rig.step_center(b), rig.outer_front());
    rig.drag(from, to);
    assert_eq!(rig.order(), vec![a, b, c, d, e]);
    assert_eq!(rig.members(g), vec![c]);
    assert_eq!(rig.undo_len(), undo + 2);
    // Das einzige Mitglied ist die ganze Gruppe: Sie wandert mit, statt leer zu werden (Task 10,
    // Ruling „ganze Gruppen als Einheit“). Leer wird sie nur durch Löschen; dann entfällt sie.
    let (from, to) = (rig.step_center(c), rig.gap_after(e));
    rig.drag(from, to);
    assert_eq!(rig.order(), vec![a, b, d, e, c]);
    assert_eq!(rig.members(g), vec![c]);
    history_bar::clear_selection(rig.state_mut());
    planora_app::browser::request_delete(rig.state_mut(), c);
    assert!(
        rig.state().document.timeline_groups().is_empty(),
        "leere Gruppe entfällt"
    );
}

#[test]
fn zugeklappte_gruppe_ziehen_zieht_alle_mitglieder() {
    let (mut rig, [a, b, c, d, e], g) = mit_gruppe(&[1, 2]);
    history_bar::set_expanded(rig.state_mut(), g, false).unwrap();
    rig.settle();
    let undo = rig.undo_len();
    let head = rig.group_box().head.center();
    let to = rig.gap_after(e);
    let during = rig.drag(head, to);
    assert!(has(&during, "Hier einfügen"), "{during:?}");
    assert_eq!(rig.order(), vec![a, d, e, b, c], "alle Mitglieder");
    assert_eq!(rig.members(g), vec![b, c], "die Gruppe bleibt ganz");
    assert_eq!(rig.undo_len(), undo + 1, "ein Rückgängig-Schritt");
    assert_eq!(
        rig.ws.active_tab().history().undo_label(),
        Some("Schritte verschieben")
    );
    assert!(
        rig.state().timeline_selection.is_empty(),
        "das Ziehen wählt nichts"
    );
    assert!(
        rig.state().timeline_group_rename.is_none(),
        "kein Umbenennen"
    );
    // Ein Klick ohne Weg bleibt ein Klick: Er wählt alle Mitglieder.
    let head = rig.group_box().head.center();
    rig.click(head);
    assert_eq!(rig.state().timeline_selection, vec![b, c]);
    // Esc bricht den Zug am Eintrag ab, ohne Spur.
    let order = rig.order();
    let undo = rig.undo_len();
    let to = rig.gap_before(a);
    rig.press(head);
    rig.move_to(head, to);
    rig.esc();
    rig.release(to);
    assert_eq!(rig.order(), order);
    assert_eq!(rig.undo_len(), undo);
}

#[test]
fn freiraum_hinten_in_der_klammer_gehoert_zum_innenrand() {
    // Etwas hinter dem Innenrand (näher daran als am Außenrand dank `GROUP_TAIL`): noch in die
    // Gruppe.
    let (mut rig, [a, b, c, d, e], g) = mit_gruppe(&[1, 2]);
    let (from, to) = (rig.step_center(a), rig.gap_after(c) + vec2(5.0, 0.0));
    rig.drag(from, to);
    assert_eq!(rig.order(), vec![b, c, a, d, e]);
    assert_eq!(rig.members(g), vec![b, c, a], "Innenrand hinten: Mitglied");
}

#[test]
fn fensterfokus_verloren_bricht_den_gruppenzug_ohne_spur_ab() {
    let (mut rig, [a, ..], g) = mit_gruppe(&[1, 2]);
    history_bar::set_expanded(rig.state_mut(), g, false).unwrap();
    rig.settle();
    let order = rig.order();
    let undo = rig.undo_len();
    let head = rig.group_box().head.center();
    let to = rig.gap_before(a);
    rig.press(head);
    let during = rig.move_to(head, to);
    assert!(has(&during, "Hier einfügen"), "{during:?}");
    rig.focused = false;
    rig.frame(vec![Event::WindowFocused(false)]);
    let after = rig.frame(vec![]);
    assert!(!has(&after, "Hier einfügen"), "Anzeige weg: {after:?}");
    rig.focused = true;
    rig.frame(vec![Event::WindowFocused(true)]);
    rig.release(to);
    assert_ohne_spur(&mut rig, &order, undo, None);
    assert!(rig.state().timeline_selection.is_empty(), "kein Klick");
}

/// Gesamtprüfung I1 (Spec §4.4): Solange im Tab ein Erzeugen- oder Bearbeiten-Dialog offen ist,
/// beginnt kein Ziehen, `move_steps` lehnt ab, der Tooltip nennt den Grund, und ein Dialog, der
/// mitten im Zug aufgeht, bricht den Zug ohne Spur ab.
#[test]
fn offener_dialog_sperrt_das_umordnen() {
    use planora_app::combine_dialog::CombineForm;
    use planora_app::create_dialog::CreateDialog;
    let grund = "Zum Umordnen erst den offenen Dialog schließen.";
    let open_dialog = |rig: &mut Rig| {
        let tab = rig.ws.active_tab_mut();
        let form = CombineForm::new_create(&mut tab.state, planora_kernel::BoolOp::Union);
        tab.dialog = Some(CreateDialog::Combine(Box::new(form)));
        rig.settle();
    };
    // Ziehen beginnt nicht; die Statuszeile nennt den Grund.
    let (mut rig, [sk, _, _, a, _]) = neu();
    open_dialog(&mut rig);
    assert_eq!(
        history_bar::can_start_drag(rig.state()),
        Err(grund.to_string())
    );
    let order = rig.order();
    let undo = rig.undo_len();
    let (from, to) = (rig.step_center(a), rig.gap_before(sk));
    let during = rig.drag(from, to);
    assert!(!has(&during, "Hier einfügen"), "{during:?}");
    assert_eq!(rig.order(), order);
    assert_eq!(rig.state().message.as_deref(), Some(grund));
    // Auch der direkte Weg lehnt ab und hinterlässt nichts.
    let r = history_bar::move_steps(
        rig.state_mut(),
        &[a],
        planora_feature::DropTarget::Before(sk),
        planora_feature::DropGroup::Outside,
    );
    assert_eq!(r, Err(grund.to_string()));
    rig.settle();
    assert_eq!(rig.order(), order);
    assert_eq!(rig.undo_len(), undo);
    // Der Tooltip am Schritt nennt den Grund statt des Wegs ans Ende.
    rig.frame(vec![Event::PointerMoved(rig.step_center(a))]);
    let mut texts = Vec::new();
    for _ in 0..90 {
        texts = rig.frame(vec![]);
    }
    assert!(has(&texts, grund), "{texts:?}");
    // Nach dem Schließen geht es wieder.
    rig.ws.active_tab_mut().dialog = None;
    rig.settle();
    assert!(history_bar::can_start_drag(rig.state()).is_ok());

    // Ein Dialog, der mitten im Zug aufgeht (etwa per Taste), bricht ohne Spur ab.
    let (mut rig, [sk, _, _, a, _]) = neu();
    let order = rig.order();
    let undo = rig.undo_len();
    let (from, to) = (rig.step_center(a), rig.gap_before(sk));
    rig.press(from);
    let during = rig.move_to(from, to);
    assert!(has(&during, "Hier einfügen"), "{during:?}");
    open_dialog(&mut rig);
    rig.release(to);
    assert_eq!(rig.order(), order);
    assert_eq!(rig.undo_len(), undo, "kein Rückgängig-Eintrag");
    assert_eq!(rig.state().message, None, "abgebrochen, nicht abgelehnt");
}
