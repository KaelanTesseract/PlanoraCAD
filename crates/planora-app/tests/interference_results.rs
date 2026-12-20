//! Kollision Task 6: Ergebnisfenster „Interferenzergebnisse“ und die durchscheinende Anzeige der
//! Überschneidungen in der Ansicht. Echte Maus- und Tastenereignisse mit der ganzen App bei
//! 1920 × 1080; die Ergebnisse stammen aus dem echten Auftrag (vier Quader) oder, für Fehlerfälle,
//! aus eingesetzten Gruppen.

mod common;

use eframe::App as _;
use egui::epaint::Shape;
use egui::{Event, Modifiers, PointerButton, Pos2, Rect, pos2};
use planora_app::app::PlanoraApp;
use planora_app::interference::{self, Column, Group, Results, Stage};
use planora_app::state::AppState;
use planora_app::theme;
use planora_app::workspace::Workspace;
use planora_drawing::BodyKey;
use planora_math::DVec3;
use planora_project::config::Config;
use planora_project::library::Library;
use planora_render::OverlayDraw;

const VIEW: glam::Vec2 = glam::Vec2::new(1920.0, 1080.0);
const SCREEN: Rect = Rect {
    min: pos2(0.0, 0.0),
    max: pos2(1920.0, 1080.0),
};

struct Seen {
    text: String,
    rect: Rect,
    /// Farbe des ersten Textabschnitts (`PLACEHOLDER`, wenn die Farbe vom Stil kommt).
    color: egui::Color32,
}

fn scan(out: &egui::FullOutput) -> Vec<Seen> {
    fn walk(shape: &Shape, texts: &mut Vec<Seen>) {
        match shape {
            Shape::Vec(s) => s.iter().for_each(|x| walk(x, texts)),
            Shape::Text(t) => texts.push(Seen {
                text: t.galley.text().to_string(),
                rect: Rect::from_min_size(t.pos, t.galley.size()),
                color: t
                    .galley
                    .job
                    .sections
                    .first()
                    .map_or(egui::Color32::PLACEHOLDER, |s| s.format.color),
            }),
            _ => {}
        }
    }
    let mut texts = Vec::new();
    for c in &out.shapes {
        walk(&c.shape, &mut texts);
    }
    texts
}

struct Frame {
    seen: Vec<Seen>,
}

impl Frame {
    fn has(&self, text: &str) -> bool {
        self.seen.iter().any(|s| s.text == text)
    }

    fn all(&self) -> Vec<&str> {
        self.seen.iter().map(|s| s.text.as_str()).collect()
    }

    fn at(&self, text: &str) -> Pos2 {
        self.seen
            .iter()
            .filter(|s| s.text == text)
            .max_by(|a, b| a.rect.top().total_cmp(&b.rect.top()))
            .map(|s| s.rect.center())
            .unwrap_or_else(|| panic!("„{text}“ nicht sichtbar: {:?}", self.all()))
    }
}

fn tr(id: &str) -> String {
    planora_i18n::t(id)
}

fn workspace(prefix: &str) -> Workspace {
    let root = common::temp_root(prefix);
    let mut ws = Workspace::new(Some(Library::open(&root).unwrap()), Config::default());
    let cfg = common::temp_root(&format!("{prefix}-cfg"));
    std::fs::create_dir_all(&cfg).unwrap();
    ws.config_path = cfg.join("config.json");
    ws
}

/// Ein Quader mit Kantenlänge `size`, dessen Minimum bei `at` liegt.
fn boxed(tab: &mut planora_app::workspace::DocTab, size: f64, at: DVec3) {
    tab.state.create_box(DVec3::splat(size)).unwrap();
    tab.observe_history(false);
    let i = tab.state.bodies.len() - 1;
    let min = tab.state.bodies[i].bounds.0;
    tab.state.move_body(i, at - min).unwrap();
    tab.observe_history(false);
}

/// Vier Quader: A (0) und B (5) überschneiden sich mit 500; D (15) berührt B an der Fläche
/// x = 15; F (Kantenlänge 2) liegt ganz in D und überschneidet es mit 8.
fn four_boxes(ws: &mut Workspace) {
    let tab = ws.active_tab_mut();
    boxed(tab, 10.0, DVec3::new(0.0, 0.0, 0.0));
    boxed(tab, 10.0, DVec3::new(5.0, 0.0, 0.0));
    boxed(tab, 10.0, DVec3::new(15.0, 0.0, 0.0));
    boxed(tab, 2.0, DVec3::new(22.0, 4.0, 4.0));
}

/// Kamera schräg von oben; die Würfel liegen links vom mittigen Fenster.
fn aim(s: &mut AppState) {
    *s.camera_mut() = planora_render::OrbitCamera::from_yaw_pitch(
        glam::Vec3::new(125.0, 5.0, 5.0),
        160.0,
        planora_render::OrbitCamera::DEFAULT_YAW,
        1.0,
    );
    s.camera_mut().set_viewport(VIEW.x, VIEW.y);
    s.fit_pending = false;
}

fn key_of(s: &AppState, i: usize) -> BodyKey {
    s.document.body_key(s.bodies[i].source)
}

struct App {
    ctx: egui::Context,
    app: PlanoraApp,
    time: f64,
}

impl App {
    /// Die vier Quader.
    fn boxes(prefix: &str) -> App {
        let mut ws = workspace(prefix);
        four_boxes(&mut ws);
        App::with(ws)
    }

    fn with(ws: Workspace) -> App {
        let ctx = egui::Context::default();
        ctx.set_fonts(planora_app::fonts::definitions());
        let mut a = App {
            ctx,
            app: PlanoraApp::for_tests(ws),
            time: 0.0,
        };
        a.settle(3);
        aim(a.state());
        a.settle(2);
        a
    }

    fn state(&mut self) -> &mut AppState {
        &mut self.app.ws_mut().active_tab_mut().state
    }

    fn st(&self) -> &AppState {
        &self.app.ws().active_tab().state
    }

    fn frame(&mut self, events: Vec<Event>) -> Frame {
        let pause = events
            .iter()
            .any(|e| matches!(e, Event::PointerButton { pressed: true, .. }));
        self.time += if pause { 1.0 } else { 0.05 };
        let raw = egui::RawInput {
            screen_rect: Some(SCREEN),
            events,
            time: Some(self.time),
            ..Default::default()
        };
        let mut f = eframe::Frame::_new_kittest();
        let app = &mut self.app;
        let out = self.ctx.run_ui(raw, |ui| app.ui(ui, &mut f));
        let seen = scan(&out);
        out.drop_without_applying_deltas();
        Frame { seen }
    }

    fn settle(&mut self, n: usize) -> Frame {
        let mut f = self.frame(vec![]);
        for _ in 1..n {
            f = self.frame(vec![]);
        }
        f
    }

    fn click(&mut self, at: Pos2) -> Frame {
        let ev = |pressed| Event::PointerButton {
            pos: at,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        self.frame(vec![Event::PointerMoved(at)]);
        self.frame(vec![ev(true)]);
        let f = self.frame(vec![ev(false)]);
        self.settle(3);
        f
    }

    fn click_text(&mut self, text: &str) -> Frame {
        let at = self.settle(2).at(text);
        self.click(at)
    }

    fn steps(&self) -> usize {
        self.app.ws().active_tab().history().undo_len()
    }

    fn dialog_bodies(&self) -> Option<Vec<BodyKey>> {
        self.app
            .ws()
            .active_tab()
            .interference_dialog
            .as_ref()
            .map(|d| d.bodies.clone())
    }

    fn stage(&self) -> Option<&Stage> {
        self.app
            .ws()
            .active_tab()
            .interference_dialog
            .as_ref()
            .map(|d| &d.stage)
    }

    /// Prüfen → Interferenz … mit den Körpern `bodies` vorgewählt.
    fn open_via_menu(&mut self, bodies: &[usize]) -> Frame {
        self.state().set_body_selection(bodies.to_vec());
        self.click_text(&tr("menu-inspect"));
        self.click_text(&tr("menu-inspect-interference"));
        self.settle(2)
    }

    /// Bilder, bis die Rechnung fertig ist (Auftrag im Hintergrund).
    fn wait_done(&mut self) {
        for _ in 0..600 {
            self.frame(vec![]);
            if !matches!(self.stage(), Some(Stage::Running(_))) {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        panic!("Rechnung wird nicht fertig");
    }
}

fn dialog(a: &mut App) -> &mut planora_app::interference::InterferenceDialog {
    a.app
        .ws_mut()
        .active_tab_mut()
        .interference_dialog
        .as_mut()
        .expect("Fenster offen")
}

impl App {
    fn results(&self) -> &Results {
        match self.stage() {
            Some(Stage::Results(r)) => r,
            other => panic!("keine Ergebnisse: {other:?}"),
        }
    }

    fn results_mut(&mut self) -> &mut Results {
        match &mut dialog(self).stage {
            Stage::Results(r) => r,
            other => panic!("keine Ergebnisse: {other:?}"),
        }
    }

    fn overlay(&self) -> OverlayDraw {
        let s = self.st();
        interference::overlay_of(s, s.camera().eye().as_dvec3())
    }

    /// Öffnet die Interferenz mit allen vier Quadern, rechnet und wartet auf das Ergebnis.
    fn compute(&mut self, contacts: bool) {
        self.open_via_menu(&[0, 1, 2, 3]);
        dialog(self).include_contacts = contacts;
        self.click_text(&tr("interference-compute"));
        self.wait_done();
        self.settle(3);
    }

    fn results_app(prefix: &str, contacts: bool) -> App {
        let mut a = App::boxes(prefix);
        a.compute(contacts);
        a
    }
}

/// Die verschiedenen Farben (RGB) der Eckpunkte, mit ihrem Alpha.
fn colors(v: &[planora_render::LineVertex]) -> Vec<([u32; 3], f32)> {
    let mut out: Vec<([u32; 3], f32)> = Vec::new();
    for p in v {
        let rgb = [
            p.color[0].to_bits(),
            p.color[1].to_bits(),
            p.color[2].to_bits(),
        ];
        if !out.iter().any(|(c, a)| *c == rgb && *a == p.color[3]) {
            out.push((rgb, p.color[3]));
        }
    }
    out
}

fn rgb_of(c: egui::Color32) -> [u32; 3] {
    [
        (c.r() as f32 / 255.0).to_bits(),
        (c.g() as f32 / 255.0).to_bits(),
        (c.b() as f32 / 255.0).to_bits(),
    ]
}

fn alpha_of(v: &[planora_render::LineVertex], c: egui::Color32) -> Vec<f32> {
    colors(v)
        .into_iter()
        .filter(|(rgb, _)| *rgb == rgb_of(c))
        .map(|(_, a)| a)
        .collect()
}

#[test]
fn groups_numbered_by_volume_then_failed_then_contacts() {
    let a = App::results_app("kollision-t6-num", true);
    let r = a.results();
    let kinds: Vec<_> = r
        .groups
        .iter()
        .map(|g| (g.number, &g.outcome))
        .map(|(n, o)| match o {
            planora_app::interference_job::PairOutcome::Overlap { volume, .. } => {
                (n, format!("overlap {}", volume.round()))
            }
            planora_app::interference_job::PairOutcome::Contact { .. } => (n, "contact".into()),
            other => (n, format!("{other:?}")),
        })
        .collect();
    assert_eq!(
        kinds,
        [
            (1, "overlap 500".to_string()),
            (2, "overlap 8".to_string()),
            (3, "contact".to_string())
        ]
    );
    assert!(r.show_all && r.selected.is_none());
    assert!(a.stage().is_some());
}

#[test]
fn header_click_sorts_and_second_click_reverses() {
    let mut a = App::results_app("kollision-t6-sort", true);
    let numbers = |a: &App| -> Vec<usize> {
        let r = a.results();
        r.order(a.st())
            .iter()
            .map(|&i| r.groups[i].number)
            .collect()
    };
    assert_eq!(numbers(&a), [1, 2, 3]);
    let pair_of_1 = {
        let g = &a.results().groups[0];
        (g.a, g.b)
    };
    a.click_text(&tr("interference-col-volume"));
    assert_eq!(a.results().sort, (Column::Volume, true));
    assert_eq!(numbers(&a), [3, 2, 1], "Berührung 0 < 8 < 500");
    a.click_text(&tr("interference-col-volume"));
    assert_eq!(a.results().sort, (Column::Volume, false));
    assert_eq!(numbers(&a), [1, 2, 3]);
    a.click_text(&tr("interference-col-group"));
    assert_eq!(a.results().sort, (Column::Group, true));
    let g = &a.results().groups[0];
    assert_eq!(
        (g.number, (g.a, g.b)),
        (1, pair_of_1),
        "Nummer bleibt am Paar"
    );
}

#[test]
fn contact_rows_are_grey_and_only_with_option() {
    let off = App::results_app("kollision-t6-off", false);
    assert_eq!(off.results().groups.len(), 2, "ohne Option keine Berührung");
    drop(off);
    let mut a = App::results_app("kollision-t6-on", true);
    assert_eq!(a.results().groups.len(), 3);
    let f = a.settle(2);
    let zero = planora_i18n::fmt_volume(0.0);
    let cell = f
        .seen
        .iter()
        .find(|s| s.text == zero)
        .expect("Zeile 0 Volumen");
    assert_eq!(cell.color, theme::INTERFERENCE_CONTACT);
    let big = f
        .seen
        .iter()
        .find(|s| s.text == planora_i18n::fmt_volume(500.0))
        .expect("Zeile 500");
    assert_ne!(big.color, theme::INTERFERENCE_CONTACT);
    // In der Ansicht: der Umriss der Berührung ist grau, ohne gewählte Zeile.
    let o = a.overlay();
    assert!(
        !alpha_of(&o.lines, theme::INTERFERENCE_CONTACT).is_empty(),
        "graue Umrisslinien"
    );
}

#[test]
fn failed_pair_shows_not_computable_with_reason_tooltip() {
    let mut a = App::boxes("kollision-t6-failed");
    a.open_via_menu(&[0, 1]);
    let (ka, kb) = (key_of(a.st(), 0), key_of(a.st(), 1));
    let key = {
        let s = a.st();
        planora_app::interference::ResultKey {
            bodies: vec![ka, kb],
            include_contacts: false,
            revision: s.bodies_revision,
            marker: s.document.marker(),
        }
    };
    let group = Group {
        number: 1,
        a: ka,
        b: kb,
        outcome: planora_app::interference_job::PairOutcome::Failed("budget exceeded".into()),
    };
    dialog(&mut a).stage = Stage::Results(Results::from_groups(key, vec![group]));
    let f = a.settle(3);
    assert!(f.has(&tr("interference-not-computable")), "{:?}", f.all());
    let (_, reason) = interference::volume_cell(&a.results().groups[0].outcome);
    assert_eq!(reason.as_deref(), Some("budget exceeded"));
    // Eine nicht berechenbare Gruppe hat nichts zu zeichnen.
    let o = a.overlay();
    assert!(o.triangles.is_empty() && o.lines.is_empty());
}

#[test]
fn show_all_on_draws_every_group_in_its_color() {
    let a = App::results_app("kollision-t6-all", true);
    let o = a.overlay();
    assert!(!o.triangles.is_empty());
    for n in [1, 2] {
        let alphas = alpha_of(&o.triangles, theme::interference_color(n));
        assert!(!alphas.is_empty(), "Farbe {n} fehlt");
        assert!(
            alphas.iter().all(|x| (x - 0.55).abs() <= 0.05),
            "{alphas:?}"
        );
        // Kanten in voller Farbe.
        assert_eq!(alpha_of(&o.lines, theme::interference_color(n)), [1.0]);
    }
    assert_ne!(
        theme::interference_color(1),
        theme::interference_color(2),
        "Farben unterscheiden sich"
    );
    assert_eq!(theme::interference_color(1), theme::INTERFERENCE_COLORS[0]);
}

#[test]
fn show_all_off_draws_only_selected_row() {
    let mut a = App::results_app("kollision-t6-sel", true);
    a.click_text(&tr("interference-show-all"));
    assert!(!a.results().show_all);
    let o = a.overlay();
    assert!(
        o.triangles.is_empty() && o.lines.is_empty(),
        "nichts gewählt"
    );
    // Zeile anklicken: über das Volumen, das nur in dieser Zeile steht.
    a.click_text(&planora_i18n::fmt_volume(8.0));
    assert_eq!(a.results().selected, Some(1));
    let o = a.overlay();
    let colors1 = colors(&o.triangles);
    assert_eq!(colors1.len(), 1, "{colors1:?}");
    assert_eq!(
        alpha_of(&o.triangles, theme::interference_color(2)).len(),
        1
    );
    // Die beiden Körper der Zeile haben die Auswahlumrandung.
    assert!(
        !interference::pick_outlines(
            a.st(),
            &planora_app::view_panes::PaneView {
                camera: *a.st().camera(),
                rect: SCREEN
            }
        )
        .is_empty(),
        "Umrandung der Körper"
    );
    // Mit „Alle zeigen“ sind die anderen blasser als die gewählte Zeile.
    a.click_text(&tr("interference-show-all"));
    let o = a.overlay();
    let chosen = alpha_of(&o.triangles, theme::interference_color(2));
    let other = alpha_of(&o.triangles, theme::interference_color(1));
    assert_eq!(chosen.len(), 1);
    assert_eq!(other.len(), 1);
    assert!(other[0] < chosen[0], "{other:?} < {chosen:?}");
    assert!((chosen[0] - 0.55).abs() <= 0.05);
}

#[test]
fn selected_contact_is_drawn_in_group_color() {
    let mut a = App::results_app("kollision-t6-contact", true);
    a.results_mut().selected = Some(2);
    a.settle(2);
    let o = a.overlay();
    assert_eq!(alpha_of(&o.lines, theme::interference_color(3)), [1.0]);
    assert!(alpha_of(&o.lines, theme::INTERFERENCE_CONTACT).is_empty());
}

#[test]
fn model_change_marks_results_stale() {
    let mut a = App::results_app("kollision-t6-stale", true);
    assert!(!a.overlay().triangles.is_empty());
    {
        let tab = a.app.ws_mut().active_tab_mut();
        tab.state.delete_body(3).unwrap();
        tab.observe_history(false);
    }
    let f = a.settle(3);
    assert!(f.has(&tr("interference-stale")), "{:?}", f.all());
    assert!(f.has(&tr("interference-recompute")));
    assert!(
        f.has(&tr("interference-back")),
        "Zurück auch bei veralteten Ergebnissen"
    );
    assert!(!f.has(&tr("interference-show-all")), "keine Liste mehr");
    let o = a.overlay();
    assert!(o.triangles.is_empty() && o.lines.is_empty(), "kein Overlay");
    assert!(a.st().interference_view.is_none());
    // Neu berechnen: wieder Ergebnisse, jetzt ohne den gelöschten Körper (500 und Berührung).
    a.click_text(&tr("interference-recompute"));
    a.wait_done();
    a.settle(3);
    assert_eq!(a.results().groups.len(), 2);
    assert!(!a.results().is_stale(a.st()));
    assert!(!a.overlay().triangles.is_empty());
}

#[test]
fn stale_results_still_offer_back() {
    let mut a = App::results_app("kollision-t6-stale-back", true);
    {
        let tab = a.app.ws_mut().active_tab_mut();
        tab.state.delete_body(3).unwrap();
        tab.observe_history(false);
    }
    let f = a.settle(3);
    assert!(f.has(&tr("interference-stale")), "{:?}", f.all());
    assert!(f.has(&tr("interference-recompute")));
    assert!(
        f.has(&tr("interference-back")),
        "Zurück auch bei veralteten Ergebnissen"
    );
    a.click_text(&tr("interference-back"));
    a.settle(3);
    assert!(matches!(a.stage(), Some(Stage::Input)), "{:?}", a.stage());
    assert!(a.st().interference_pick.is_some(), "Wahl wieder an");
    let f = a.settle(2);
    assert!(f.has(&tr("interference-title")), "{:?}", f.all());
}

#[test]
fn tab_switch_keeps_results() {
    let mut a = App::results_app("kollision-t6-tab", true);
    let before = a.overlay().triangles.len();
    assert!(before > 0);
    let n = a.app.ws_mut().new_tab();
    a.app.ws_mut().activate(n);
    a.settle(3);
    assert!(a.overlay().triangles.is_empty(), "anderer Tab: nichts");
    assert!(a.stage().is_none());
    a.app.ws_mut().activate(0);
    let f = a.settle(3);
    assert!(f.has(&tr("interference-results-title")), "{:?}", f.all());
    assert_eq!(a.results().groups.len(), 3);
    assert_eq!(a.overlay().triangles.len(), before);
}

#[test]
fn back_returns_to_input_with_same_bodies() {
    let mut a = App::results_app("kollision-t6-back", true);
    let bodies = a.dialog_bodies().unwrap();
    a.click_text(&tr("interference-back"));
    a.settle(3);
    assert!(matches!(a.stage(), Some(Stage::Input)), "{:?}", a.stage());
    assert_eq!(a.dialog_bodies().unwrap(), bodies);
    assert!(a.st().interference_pick.is_some(), "Wahl wieder an");
    assert!(a.overlay().triangles.is_empty());
    let f = a.settle(2);
    assert!(f.has(&tr("interference-title")), "{:?}", f.all());
}

#[test]
fn close_removes_overlay() {
    let mut a = App::results_app("kollision-t6-close", true);
    let steps = a.steps();
    assert!(!a.overlay().triangles.is_empty());
    a.click_text(&tr("interference-close"));
    a.settle(3);
    assert!(a.stage().is_none(), "Befehl beendet");
    assert!(a.st().interference_view.is_none());
    assert!(a.st().interference_pick.is_none());
    let o = a.overlay();
    assert!(o.triangles.is_empty() && o.lines.is_empty());
    assert!(
        interference::pick_outlines(
            a.st(),
            &planora_app::view_panes::PaneView {
                camera: *a.st().camera(),
                rect: SCREEN
            }
        )
        .is_empty()
    );
    assert_eq!(a.steps(), steps, "das Dokument bleibt unberührt");
}

#[test]
fn volume_uses_fmt_volume() {
    let mut a = App::results_app("kollision-t6-vol", true);
    let f = a.settle(2);
    assert!(f.has(&planora_i18n::fmt_volume(500.0)), "{:?}", f.all());
    assert!(f.has(&tr("interference-results-title")));
}

#[test]
fn hint_for_unchecked_contacts_is_shown() {
    let mut a = App::results_app("kollision-t6-hint", true);
    a.results_mut().contact_unsupported = true;
    let f = a.settle(2);
    assert!(
        f.has(&tr("interference-contact-unsupported")),
        "{:?}",
        f.all()
    );
}
