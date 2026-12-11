//! Querschnittanalyse 10c, Task 9: Zeilen der Querschnitte im Ordner „Analyse“ (gemischt mit
//! Schwerpunkten), Auge und Eine-sichtbar-Regel, Warnsymbol bei ungültiger Ebene, Aktionen auf
//! der gemeinsamen Kennung, Rückgängig-Texte und Versionsansicht. Echte Zeiger- und Tastenereignisse
//! mit der ganzen App bei 1920 × 1080.

mod common;

use eframe::App as _;
use egui::epaint::Shape;
use egui::{Event, Modifiers, PointerButton, Pos2, Rect, pos2};
use planora_app::app::PlanoraApp;
use planora_app::browser;
use planora_app::commands;
use planora_app::keymap::Action;
use planora_app::plane_dialog::PlaneClick;
use planora_app::section_analysis;
use planora_app::state::{AppState, StandardPlane};
use planora_app::workspace::Workspace;
use planora_feature::planes::PlaneBase;
use planora_feature::{AnalysisKind, SectionDef};
use planora_math::DVec3;
use planora_project::config::Config;
use planora_project::library::Library;

const SCREEN: Rect = Rect {
    min: pos2(0.0, 0.0),
    max: pos2(1920.0, 1080.0),
};

/// Zeichen der Symbole (Phosphor „scissors“ und „warning“).
const SCISSORS: &str = "\u{eae0}";
const WARNING: &str = "\u{e4e0}";

struct Seen {
    text: String,
    rect: Rect,
}

fn scan(out: &egui::FullOutput) -> Vec<Seen> {
    fn walk(shape: &Shape, texts: &mut Vec<Seen>) {
        match shape {
            Shape::Vec(s) => s.iter().for_each(|x| walk(x, texts)),
            Shape::Text(t) => texts.push(Seen {
                text: t.galley.text().to_string(),
                rect: Rect::from_min_size(t.pos, t.galley.size()),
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
    fn all(&self) -> Vec<&str> {
        self.seen.iter().map(|s| s.text.as_str()).collect()
    }

    fn contains(&self, part: &str) -> bool {
        self.seen.iter().any(|s| s.text.contains(part))
    }

    fn at(&self, text: &str) -> Pos2 {
        self.seen
            .iter()
            .filter(|s| s.text == text)
            .max_by(|a, b| a.rect.top().total_cmp(&b.rect.top()))
            .map(|s| s.rect.center())
            .unwrap_or_else(|| panic!("„{text}“ nicht sichtbar: {:?}", self.all()))
    }

    /// Steht `glyph` in der Höhe der Zeile `row` (links der Zeilenmitte, im Browser)?
    fn glyph_in_row(&self, glyph: &str, row: Pos2) -> bool {
        self.seen.iter().any(|s| {
            s.text == glyph
                && (s.rect.center().y - row.y).abs() < 6.0
                && s.rect.max.x < row.x + 400.0
        })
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

fn std_section(offset: f64) -> SectionDef {
    SectionDef {
        offset_mm: offset,
        ..SectionDef::new(PlaneBase::Standard(StandardPlane::XY))
    }
}

struct App {
    ctx: egui::Context,
    app: PlanoraApp,
    time: f64,
}

impl App {
    /// Ein Würfel 20 mm im Ursprung.
    fn new(prefix: &str) -> App {
        let mut ws = workspace(prefix);
        {
            let tab = ws.active_tab_mut();
            tab.state.create_box(DVec3::splat(20.0)).unwrap();
            tab.observe_history(false);
        }
        let ctx = egui::Context::default();
        ctx.set_fonts(planora_app::fonts::definitions());
        let mut a = App {
            ctx,
            app: PlanoraApp::for_tests(ws),
            time: 0.0,
        };
        a.settle(3);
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
        let mut events = events;
        events.insert(0, Event::ModifiersChanged(Modifiers::NONE));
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

    fn button(&mut self, at: Pos2, button: PointerButton) -> Frame {
        let ev = |pressed| Event::PointerButton {
            pos: at,
            button,
            pressed,
            modifiers: Modifiers::NONE,
        };
        self.frame(vec![Event::PointerMoved(at)]);
        self.frame(vec![ev(true)]);
        let f = self.frame(vec![ev(false)]);
        self.settle(3);
        f
    }

    fn click(&mut self, at: Pos2) -> Frame {
        self.button(at, PointerButton::Primary)
    }

    /// Wartet, bis kein Schnittauftrag mehr läuft oder aussteht. Sonst kann der Hinweis
    /// „Kontur wird berechnet“ zwischen Suchen und Klicken verschwinden und die Knöpfe
    /// darunter verschieben (die Entprellung läuft mit echter Uhrzeit, unter Last später).
    fn wait_section_jobs(&mut self) {
        for _ in 0..500 {
            self.state().section_cache.settle();
            self.settle(1);
            if !self.st().section_cache.busy() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        panic!("Schnittauftrag wird nicht fertig");
    }

    fn click_text(&mut self, text: &str) -> Frame {
        self.wait_section_jobs();
        let at = self.settle(2).at(text);
        self.click(at)
    }

    fn double_click(&mut self, at: Pos2) {
        self.frame(vec![Event::PointerMoved(at)]);
        for n in 0..2 {
            for pressed in [true, false] {
                self.frame(vec![Event::PointerButton {
                    pos: at,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                }]);
            }
            if n == 0 {
                self.time -= 0.9;
            }
        }
        self.settle(3);
    }

    /// Rechtsklick bei `at`, dann Klick auf den neu erschienenen Menüeintrag `entry`.
    fn menu(&mut self, at: Pos2, entry: &str) {
        let before = self.settle(2);
        self.button(at, PointerButton::Secondary);
        let after = self.settle(2);
        let item = after
            .seen
            .iter()
            .filter(|s| s.text == entry)
            .find(|s| {
                !before
                    .seen
                    .iter()
                    .any(|b| b.text == entry && b.rect == s.rect)
            })
            .unwrap_or_else(|| panic!("Menüeintrag „{entry}“ fehlt: {:?}", after.all()))
            .rect
            .center();
        self.click(item);
    }

    fn row(&self, name: &str) -> Pos2 {
        browser::row_rects(&self.ctx)
            .into_iter()
            .find(|(n, _)| n == name)
            .map(|(_, r)| r.center())
            .unwrap_or_else(|| panic!("Zeile „{name}“ fehlt"))
    }

    fn rows(&self) -> Vec<String> {
        browser::row_rects(&self.ctx)
            .into_iter()
            .map(|(n, _)| n)
            .collect()
    }

    fn eye(&self, name: &str) -> Pos2 {
        browser::eye_rects(&self.ctx)
            .into_iter()
            .find(|(n, _)| n == name)
            .map(|(_, r)| r.center())
            .unwrap_or_else(|| panic!("Auge „{name}“ fehlt"))
    }

    fn analyses(&self) -> Vec<planora_feature::Analysis> {
        self.st().document.materials().analyses.clone()
    }

    fn visible(&self) -> Vec<(u32, bool)> {
        self.analyses().iter().map(|a| (a.id, a.visible)).collect()
    }

    fn steps(&self) -> usize {
        self.app.ws().active_tab().history().undo_len()
    }

    fn undo_label(&self) -> Option<String> {
        self.app.ws().active_tab().undo_label()
    }

    /// Legt einen Querschnitt (wie das Fenster) an und gibt seine Kennung.
    fn add_section(&mut self, def: SectionDef) -> u32 {
        let tab = self.app.ws_mut().active_tab_mut();
        let id = tab.state.document.add_section(def);
        tab.observe_history(false);
        self.settle(3);
        id
    }

    fn add_center_of_mass(&mut self) -> u32 {
        let tab = self.app.ws_mut().active_tab_mut();
        let key = tab.state.document.body_key(tab.state.bodies[0].source);
        let id = tab.state.document.add_center_of_mass(vec![key]);
        tab.observe_history(false);
        self.settle(3);
        id
    }

    fn undo(&mut self) {
        commands::run_action(self.app.ws_mut(), Action::Undo);
        self.settle(3);
    }
}

/// Verweis auf die Fläche des Körpers 0, deren Normale nach +z zeigt.
fn top_face(s: &AppState) -> planora_feature::FaceRef {
    let solid = &s.bodies[0].solid;
    let (id, _) = solid
        .faces
        .iter()
        .find(|(f, _)| {
            planora_sketch::plane_of_face(solid, *f).is_some_and(|fr| fr.z.dot(DVec3::Z) > 0.999)
        })
        .expect("Fläche fehlt");
    planora_feature::FaceRef::from_face(solid, id, &s.kernel.tolerance).unwrap()
}

// ---------------------------------------------------------------------------------------------

#[test]
fn mixed_rows_in_creation_order_with_own_icons() {
    let mut a = App::new("planora-qb-gemischt");
    let c1 = a.add_center_of_mass();
    let s2 = a.add_section(std_section(5.0));
    let c3 = a.add_center_of_mass();
    assert_eq!((c1, s2, c3), (1, 2, 3));
    let f = a.settle(3);
    let rows: Vec<String> = a
        .rows()
        .into_iter()
        .filter(|n| n.starts_with("Schwerpunkt") || n.starts_with("Querschnitt"))
        .collect();
    assert_eq!(rows, ["Schwerpunkt1", "Querschnitt2", "Schwerpunkt3"]);
    let (r1, r2, r3) = (
        a.row("Schwerpunkt1"),
        a.row("Querschnitt2"),
        a.row("Schwerpunkt3"),
    );
    assert!(f.glyph_in_row(SCISSORS, r2), "Schere: {:?}", f.all());
    assert!(!f.glyph_in_row(SCISSORS, r1) && !f.glyph_in_row(SCISSORS, r3));
    assert!(!f.glyph_in_row(WARNING, r2), "gültige Ebene: keine Warnung");
}

#[test]
fn eye_on_section_hides_other_sections_in_one_undo_step() {
    let mut a = App::new("planora-qb-auge");
    a.add_center_of_mass();
    let s2 = a.add_section(std_section(2.0));
    let s3 = a.add_section(std_section(7.0));
    // Nur der zuletzt angelegte Querschnitt ist sichtbar; der Schwerpunkt unabhängig davon.
    assert_eq!(a.visible(), [(1, true), (s2, false), (s3, true)]);
    let steps = a.steps();
    let eye = a.eye("Querschnitt2");
    a.click(eye);
    assert_eq!(a.visible(), [(1, true), (s2, true), (s3, false)]);
    assert_eq!(a.steps(), steps + 1, "ein Schritt");
    assert_eq!(
        a.undo_label().as_deref(),
        Some("Querschnittanalyse ein- oder ausblenden")
    );
    assert_eq!(a.st().active_section().and_then(|s| s.id), Some(s2));
    // Ein Strg+Z stellt beide Augen wieder her; das Schwerpunkt-Auge blieb unberührt.
    a.undo();
    assert_eq!(a.visible(), [(1, true), (s2, false), (s3, true)]);
    // Das Schwerpunkt-Auge allein berührt die Querschnitte nicht.
    let eye = a.eye("Schwerpunkt1");
    a.click(eye);
    assert_eq!(a.visible(), [(1, false), (s2, false), (s3, true)]);
    assert_eq!(
        a.undo_label().as_deref(),
        Some("Analyse ein- oder ausblenden")
    );
}

#[test]
fn folder_eye_hides_all_and_shows_only_center_of_mass() {
    let mut a = App::new("planora-qb-ordner");
    a.add_center_of_mass();
    let s2 = a.add_section(std_section(2.0));
    assert_eq!(a.visible(), [(1, true), (s2, true)]);
    let folder = tr("tree-folder-analysis");
    let steps = a.steps();
    let eye = a.eye(&folder);
    a.click(eye);
    assert_eq!(a.visible(), [(1, false), (s2, false)], "alles aus");
    assert_eq!(a.steps(), steps + 1);
    // Einblenden zeigt die Schwerpunkte und den zuletzt sichtbaren Querschnitt (ein Schritt).
    let eye = a.eye(&folder);
    a.click(eye);
    assert_eq!(a.visible(), [(1, true), (s2, true)]);
    assert_eq!(a.steps(), steps + 2);
    assert_eq!(a.st().active_section().and_then(|s| s.id), Some(s2));
    // Ein Strg+Z nimmt das Einblenden ganz zurück.
    a.undo();
    assert_eq!(a.visible(), [(1, false), (s2, false)]);
    // Ist ein Querschnitt sichtbar, blendet das Auge alles aus.
    let eye = a.eye("Querschnitt2");
    a.click(eye);
    assert_eq!(a.visible(), [(1, false), (s2, true)]);
    let eye = a.eye(&folder);
    a.click(eye);
    assert_eq!(a.visible(), [(1, false), (s2, false)]);
}

#[test]
fn folder_eye_with_only_sections_shows_the_newest() {
    let mut a = App::new("planora-qb-ordner-nur-schnitte");
    let s1 = a.add_section(std_section(2.0));
    let s2 = a.add_section(std_section(5.0));
    let s3 = a.add_section(std_section(7.0));
    let folder = tr("tree-folder-analysis");
    // Der älteste ist zuletzt sichtbar; das Ordner-Auge blendet alles aus (merkt ihn sich).
    let eye = a.eye("Querschnitt1");
    a.click(eye);
    let eye = a.eye(&folder);
    a.click(eye);
    assert_eq!(a.visible(), [(s1, false), (s2, false), (s3, false)]);
    // Der gemerkte fällt weg: Einblenden nimmt den neuesten, nicht einen anderen.
    {
        let tab = a.app.ws_mut().active_tab_mut();
        tab.state.document.delete_analysis(s1);
        tab.observe_history(false);
    }
    a.settle(3);
    let steps = a.steps();
    let eye = a.eye(&folder);
    a.click(eye);
    assert_eq!(a.visible(), [(s2, false), (s3, true)], "der neueste");
    assert_eq!(a.steps(), steps + 1, "ein Schritt");
    assert_eq!(a.st().active_section().and_then(|s| s.id), Some(s3));
}

#[test]
fn folder_eye_keeps_remembered_section_after_adding_center_of_mass() {
    let mut a = App::new("planora-qb-ordner-schwerpunkt-neu");
    let s1 = a.add_section(std_section(2.0));
    let s2 = a.add_section(std_section(7.0));
    let eye = a.eye("Querschnitt1");
    a.click(eye);
    let folder = tr("tree-folder-analysis");
    let eye = a.eye(&folder);
    a.click(eye);
    // Ein neuer Schwerpunkt (wieder ausgeblendet, damit der Ordner aus ist) ändert den
    // gemerkten Querschnitt nicht.
    let c = a.add_center_of_mass();
    let eye = a.eye(&format!("Schwerpunkt{c}"));
    a.click(eye);
    assert_eq!(a.visible(), [(s1, false), (s2, false), (c, false)]);
    let eye = a.eye(&folder);
    a.click(eye);
    assert_eq!(a.visible(), [(s1, true), (s2, false), (c, true)]);
}

#[test]
fn properties_show_section_fields_not_center_of_mass_fields() {
    let mut a = App::new("planora-qb-eigenschaften");
    a.add_center_of_mass();
    let s2 = a.add_section(SectionDef {
        offset_mm: 2.5,
        angle_deg: 30.0,
        flipped: true,
        ..SectionDef::new(PlaneBase::Standard(StandardPlane::XY))
    });
    let row = a.row("Querschnitt2");
    a.click(row);
    assert_eq!(a.st().selected_analysis_id(), Some(s2));
    let f = a.settle(3);
    for label in [
        "props-name",
        "section-plane",
        "section-offset",
        "section-angle",
        "section-flip",
        "section-color",
        "props-section-hatch",
    ] {
        assert!(f.contains(&tr(label)), "{label} fehlt: {:?}", f.all());
    }
    assert!(f.contains(&tr("tree-plane-xy")), "{:?}", f.all());
    assert!(f.contains("2,50 mm"), "{:?}", f.all());
    assert!(f.contains("30,00 °"), "{:?}", f.all());
    assert!(f.contains(&tr("section-color-from-body")), "{:?}", f.all());
    for label in [
        "props-analysis-coords",
        "props-total-mass",
        "analysis-no-bodies",
    ] {
        assert!(
            !f.contains(&tr(label)),
            "{label} beim Querschnitt: {:?}",
            f.all()
        );
    }
    // Der Schwerpunkt zeigt weiter seine Felder.
    let row = a.row("Schwerpunkt1");
    a.click(row);
    let f = a.settle(3);
    assert!(f.contains(&tr("props-analysis-coords")), "{:?}", f.all());
    assert!(f.contains(&tr("props-total-mass")), "{:?}", f.all());
    assert!(!f.contains(&tr("props-section-hatch")), "{:?}", f.all());
}

#[test]
fn double_click_opens_section_dialog_for_section_and_center_of_mass_dialog_for_center_of_mass() {
    let mut a = App::new("planora-qb-doppel");
    a.add_center_of_mass();
    let s2 = a.add_section(std_section(2.0));
    let row = a.row("Querschnitt2");
    a.double_click(row);
    let d = a.app.ws().active_tab().section_dialog.as_ref();
    assert_eq!(d.map(|d| d.editing), Some(Some(s2)), "Querschnitt-Fenster");
    assert!(a.app.ws().active_tab().com_dialog.is_none());
    a.click_text(&tr("common-cancel"));
    assert!(a.app.ws().active_tab().section_dialog.is_none());
    let row = a.row("Schwerpunkt1");
    a.double_click(row);
    assert!(
        a.app.ws().active_tab().com_dialog.is_some(),
        "Schwerpunkt-Fenster"
    );
    assert!(a.app.ws().active_tab().section_dialog.is_none());
}

#[test]
fn rename_and_delete_use_shared_id_and_own_undo_texts() {
    let mut a = App::new("planora-qb-umbenennen");
    a.add_center_of_mass();
    let s2 = a.add_section(std_section(2.0));
    let row = a.row("Querschnitt2");
    a.menu(row, &tr("tree-rename"));
    assert_eq!(a.st().analysis_rename_draft.as_ref().map(|d| d.0), Some(s2));
    a.state().analysis_rename_draft = Some((s2, "Mein Schnitt".into()));
    a.click_text(&tr("tree-apply"));
    assert_eq!(a.analyses()[1].name, "Mein Schnitt");
    assert_eq!(
        a.analyses()[0].name,
        "Schwerpunkt1",
        "Schwerpunkt unberührt"
    );
    assert_eq!(
        a.undo_label().as_deref(),
        Some("Querschnittanalyse umbenennen")
    );
    let row = a.row("Mein Schnitt");
    a.menu(row, &tr("tree-delete"));
    a.settle(3);
    assert_eq!(a.analyses().len(), 1);
    assert_eq!(
        a.undo_label().as_deref(),
        Some("Querschnittanalyse löschen")
    );
    a.undo();
    assert_eq!(a.analyses().len(), 2);
    assert_eq!(a.analyses()[1].name, "Mein Schnitt");
    // Das Umbenennen und Löschen eines Schwerpunkts behält die alten Texte.
    let row = a.row("Schwerpunkt1");
    a.menu(row, &tr("tree-delete"));
    assert_eq!(a.undo_label().as_deref(), Some("Analyse löschen"));
}

#[test]
fn delete_key_deletes_selected_section() {
    let mut a = App::new("planora-qb-entf");
    let id = a.add_section(std_section(2.0));
    let row = a.row("Querschnitt1");
    a.click(row);
    assert_eq!(a.st().selected_analysis_id(), Some(id));
    let bodies = a.st().bodies.len();
    let key = |pressed| Event::Key {
        key: egui::Key::Delete,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers: Modifiers::NONE,
    };
    a.frame(vec![Event::PointerMoved(pos2(960.0, 540.0))]);
    a.frame(vec![key(true)]);
    a.frame(vec![key(false)]);
    a.settle(3);
    assert!(
        a.analyses().is_empty(),
        "Entf löscht den gewählten Querschnitt"
    );
    assert_eq!(a.st().bodies.len(), bodies, "kein Körper gelöscht");
    assert_eq!(
        a.undo_label().as_deref(),
        Some("Querschnittanalyse löschen")
    );
}

#[test]
fn invalid_section_warns_in_browser() {
    let mut a = App::new("planora-qb-ungueltig");
    let top = top_face(a.st());
    let def = SectionDef {
        offset_mm: -5.0,
        ..SectionDef::new(PlaneBase::Face(top))
    };
    let id = a.add_section(def);
    let f = a.settle(3);
    let row = a.row("Querschnitt1");
    assert!(!f.glyph_in_row(WARNING, row));
    assert!(!section_analysis::has_warning(a.st(), id));
    // Der Körper fällt weg, mit ihm die Fläche.
    let feature = a.st().document.features()[0].id;
    a.state().delete_feature(feature).unwrap();
    a.app.ws_mut().active_tab_mut().observe_history(false);
    let f = a.settle(3);
    assert!(section_analysis::has_warning(a.st(), id));
    let row = a.row("Querschnitt1");
    assert!(f.glyph_in_row(WARNING, row), "Warnsymbol: {:?}", f.all());
    assert!(!f.glyph_in_row(SCISSORS, row), "Warnsymbol statt Schere");
    assert_eq!(
        section_analysis::row_hint(a.st(), id),
        tr("section-base-invalid")
    );
    assert!(a.st().active_section().is_none(), "schneidet nicht");
    assert_eq!(a.analyses().len(), 1, "Eintrag bleibt");
    // Der Tooltip der Zeile zeigt den Hinweis.
    a.ctx.all_styles_mut(|s| s.interaction.tooltip_delay = 0.0);
    for _ in 0..5 {
        a.frame(vec![Event::PointerMoved(row)]);
    }
    let f = a.frame(vec![Event::PointerMoved(row)]);
    assert!(
        f.contains(&tr("section-base-invalid")),
        "Tooltip: {:?}",
        f.all()
    );
    // Bearbeiten erlaubt eine neue Ebene und heilt.
    a.double_click(row);
    {
        let tab = a.app.ws_mut().active_tab_mut();
        let d = tab.section_dialog.as_mut().expect("Fenster");
        assert!(d.take_click(&tab.state, PlaneClick::Standard(StandardPlane::XY)));
    }
    a.settle(2);
    a.click_text(&tr("common-ok"));
    let AnalysisKind::Section(def) = a.analyses()[0].kind.clone() else {
        panic!()
    };
    assert_eq!(def.base, PlaneBase::Standard(StandardPlane::XY));
    assert!(!section_analysis::has_warning(a.st(), id), "geheilt");
    assert!(a.st().active_section().is_some());
    assert_eq!(
        a.undo_label().as_deref(),
        Some("Querschnittanalyse bearbeiten")
    );
}

#[test]
fn version_view_allows_eye_only() {
    let mut a = App::new("planora-qb-version");
    let s1 = a.add_section(std_section(2.0));
    let s2 = a.add_section(std_section(7.0));
    assert_eq!(a.visible(), [(s1, false), (s2, true)]);
    a.app.ws_mut().active_tab_mut().read_only = true;
    a.settle(3);
    // Das Auge geht und zeigt den Schnitt.
    let eye = a.eye("Querschnitt1");
    a.click(eye);
    assert_eq!(a.visible(), [(s1, true), (s2, false)]);
    assert_eq!(a.st().active_section().and_then(|s| s.id), Some(s1));
    // Bearbeiten, Umbenennen und Löschen sind gesperrt (Doppelklick, Menü, Entf).
    let row = a.row("Querschnitt1");
    a.double_click(row);
    assert!(a.app.ws().active_tab().section_dialog.is_none());
    a.menu_disabled(row, &tr("tree-edit"));
    a.menu_disabled(row, &tr("tree-rename"));
    a.menu_disabled(row, &tr("tree-delete"));
    assert!(a.st().analysis_rename_draft.is_none());
    assert_eq!(a.analyses().len(), 2);
    commands::run_action(a.app.ws_mut(), Action::DeleteSelection);
    assert_eq!(a.analyses().len(), 2, "Entf löscht nichts");
}

#[test]
fn section_does_not_enter_timeline_or_model_undo() {
    let mut a = App::new("planora-qb-zeitleiste");
    let features = a.st().document.features().len();
    let model = a.st().document.model_edit_count();
    let id = a.add_section(std_section(2.0));
    let eye = a.eye("Querschnitt1");
    a.click(eye);
    a.click(eye);
    let row = a.row("Querschnitt1");
    a.menu(row, &tr("tree-rename"));
    assert_eq!(a.st().analysis_rename_draft.as_ref().map(|d| d.0), Some(id));
    a.state().analysis_rename_draft = Some((id, "Y".into()));
    a.click_text(&tr("tree-apply"));
    assert_eq!(
        a.st().document.features().len(),
        features,
        "keine Zeitleiste"
    );
    assert_eq!(a.st().document.model_edit_count(), model);
}

impl App {
    /// Rechtsklick auf `at`: Der Eintrag `entry` ist da, ein Klick darauf bewirkt nichts.
    fn menu_disabled(&mut self, at: Pos2, entry: &str) {
        let before = self.settle(2);
        self.button(at, PointerButton::Secondary);
        let after = self.settle(2);
        let item = after
            .seen
            .iter()
            .filter(|s| s.text == entry)
            .find(|s| {
                !before
                    .seen
                    .iter()
                    .any(|b| b.text == entry && b.rect == s.rect)
            })
            .map(|s| s.rect.center());
        if let Some(item) = item {
            self.click(item);
        }
        self.settle(2);
        self.frame(vec![Event::Key {
            key: egui::Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        }]);
        self.settle(2);
    }
}

#[test]
fn folder_eye_of_analysis_works_in_version_view() {
    let mut a = App::new("planora-qb-ordner-version");
    let s1 = a.add_section(std_section(2.0));
    assert_eq!(a.visible(), [(s1, true)]);
    a.app.ws_mut().active_tab_mut().read_only = true;
    a.settle(3);
    let folder = tr("tree-folder-analysis");
    let eye = a.eye(&folder);
    a.click(eye);
    assert_eq!(
        a.visible(),
        [(s1, false)],
        "Ordner-Auge geht wie die Zeilen-Augen"
    );
}

#[test]
fn properties_show_invalid_reference_hint_for_section() {
    let mut a = App::new("planora-qb-eigenschaften-ungueltig");
    let top = top_face(a.st());
    let id = a.add_section(SectionDef {
        offset_mm: -5.0,
        ..SectionDef::new(PlaneBase::Face(top))
    });
    let feature = a.st().document.features()[0].id;
    a.state().delete_feature(feature).unwrap();
    a.app.ws_mut().active_tab_mut().observe_history(false);
    a.settle(3);
    let row = a.row("Querschnitt1");
    a.click(row);
    assert_eq!(a.st().selected_analysis_id(), Some(id));
    // Zeiger weg vom Browser, damit kein Tooltip den Hinweis zeigt.
    a.frame(vec![Event::PointerMoved(pos2(1000.0, 500.0))]);
    let f = a.settle(3);
    assert!(f.contains(&tr("section-plane")), "{:?}", f.all());
    assert!(
        f.contains(&tr("section-base-invalid")),
        "Hinweis im Eigenschaftenfeld: {:?}",
        f.all()
    );
    assert!(!f.contains(&tr("analysis-no-bodies")), "{:?}", f.all());
}

#[test]
fn face_centre_is_reused_for_drawing_edits_and_follows_body_changes() {
    let mut a = App::new("planora-qb-flaechenmitte");
    let top = top_face(a.st());
    let id = a.add_section(SectionDef {
        offset_mm: -5.0,
        angle_deg: 30.0,
        ..SectionDef::new(PlaneBase::Face(top))
    });
    a.settle(3);
    let origin = |a: &App| a.st().active_section().expect("schneidet").frame.origin;
    assert!(
        (origin(&a) - DVec3::new(10.0, 10.0, 15.0)).length() < 1e-6,
        "{}",
        origin(&a)
    );
    let runs = a.st().section_frames.anchor_runs();
    assert!(runs >= 1);
    // Zeichnungsänderungen (Umbenennen, Auge) zerlegen den Körper nicht neu.
    {
        let tab = a.app.ws_mut().active_tab_mut();
        tab.state.document.rename_analysis(id, "Schnitt A".into());
        tab.observe_history(false);
    }
    a.settle(3);
    let eye = a.eye("Schnitt A");
    a.click(eye);
    a.click(eye);
    assert_eq!(
        a.st().section_frames.anchor_runs(),
        runs,
        "keine neue Zerlegung"
    );
    // Der Körper ändert sich: Die Mitte folgt.
    let feature = a.st().document.features()[0].id;
    {
        let st = a.state();
        st.document
            .update(feature, |k| {
                if let planora_feature::FeatureKind::Box { size, .. } = k {
                    *size = DVec3::new(40.0, 30.0, 20.0);
                }
            })
            .unwrap();
        st.refresh();
    }
    a.app.ws_mut().active_tab_mut().observe_history(false);
    a.settle(3);
    assert!(
        (origin(&a) - DVec3::new(20.0, 15.0, 15.0)).length() < 1e-6,
        "{}",
        origin(&a)
    );
    assert!(a.st().section_frames.anchor_runs() > runs);
}
