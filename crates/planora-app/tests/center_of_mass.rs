//! Material 10b, Task 6: Befehl „Schwerpunkt“ (Prüfen → Schwerpunkt …), Ordner „Analyse“ im
//! Browser, Schwerpunktsymbol in der Ansicht (assoziativ) und das Symbol als Fangpunkt beim
//! Messen. Echte Maus- und Tastenereignisse mit der ganzen App bei 1920 × 1080; Messen und die
//! Auswahl im Feld „Körper“ mit Fenster und Ansicht in einem Bild.

mod common;

use eframe::App as _;
use egui::epaint::Shape;
use egui::{Event, Modifiers, PointerButton, Pos2, Rect, pos2};
use planora_app::app::PlanoraApp;
use planora_app::browser::{self, Folder};
use planora_app::center_of_mass::{self, ComStatus};
use planora_app::commands;
use planora_app::keymap::Action;
use planora_app::measure_dialog;
use planora_app::measure_target::MeasureTarget;
use planora_app::state::AppState;
use planora_app::viewport;
use planora_app::workspace::Workspace;
use planora_drawing::BodyKey;
use planora_material::builtin;
use planora_math::DVec3;
use planora_project::config::Config;
use planora_project::library::Library;

const VIEW: glam::Vec2 = glam::Vec2::new(1920.0, 1080.0);
const SCREEN: Rect = Rect {
    min: pos2(0.0, 0.0),
    max: pos2(1920.0, 1080.0),
};

struct Seen {
    text: String,
    rect: Rect,
}

/// Texte und Mittelpunkte der Schwerpunktsymbole (Kreise vom Radius 8) eines Bilds.
fn scan(out: &egui::FullOutput) -> (Vec<Seen>, Vec<Pos2>) {
    fn walk(shape: &Shape, texts: &mut Vec<Seen>, glyphs: &mut Vec<Pos2>) {
        match shape {
            Shape::Vec(s) => s.iter().for_each(|x| walk(x, texts, glyphs)),
            Shape::Text(t) => texts.push(Seen {
                text: t.galley.text().to_string(),
                rect: Rect::from_min_size(t.pos, t.galley.size()),
            }),
            Shape::Circle(c)
                if (c.radius - center_of_mass::GLYPH_RADIUS).abs() < 1e-3
                    && !glyphs.iter().any(|g| g.distance(c.center) < 0.5) =>
            {
                glyphs.push(c.center);
            }
            _ => {}
        }
    }
    let (mut texts, mut glyphs) = (Vec::new(), Vec::new());
    for c in &out.shapes {
        walk(&c.shape, &mut texts, &mut glyphs);
    }
    (texts, glyphs)
}

struct Frame {
    seen: Vec<Seen>,
    glyphs: Vec<Pos2>,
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

/// Arbeitsbereich mit Einstellung „Standardmaterial: Stahl“ (bewusst gesetzt, Spec §6).
fn workspace(prefix: &str) -> Workspace {
    let mut config = Config::default();
    config.materials.default = Some("steel".into());
    workspace_with(prefix, config)
}

fn workspace_with(prefix: &str, config: Config) -> Workspace {
    let root = common::temp_root(prefix);
    let mut ws = Workspace::new(Some(Library::open(&root).unwrap()), config);
    let cfg = common::temp_root(&format!("{prefix}-cfg"));
    std::fs::create_dir_all(&cfg).unwrap();
    ws.config_path = cfg.join("config.json");
    ws
}

/// Würfel 10 bei x = 0 und x = 25 (Mittelpunkte (5, 5, 5) und (30, 5, 5)).
fn cubes(ws: &mut Workspace) {
    let tab = ws.active_tab_mut();
    tab.state.create_box(DVec3::splat(10.0)).unwrap();
    tab.observe_history(false);
    tab.state.create_box(DVec3::splat(10.0)).unwrap();
    tab.observe_history(false);
    let x = tab.state.bodies[1].bounds.0.x;
    tab.state
        .move_body(1, DVec3::new(25.0 - x, 0.0, 0.0))
        .unwrap();
    tab.observe_history(false);
}

/// Kamera schräg von oben; die Würfel liegen links vom mittigen Fenster.
fn aim(s: &mut AppState) {
    s.set_camera_mode(planora_feature::CameraMode::Perspective);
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

fn near(a: DVec3, b: DVec3) -> bool {
    a.distance(b) < 1e-6
}

/// Dichte in kg/m³.
fn rho(id: &str) -> f64 {
    builtin(id).unwrap().density
}

// ---------------------------------------------------------------------------------------------
// Ganze App
// ---------------------------------------------------------------------------------------------

struct App {
    ctx: egui::Context,
    app: PlanoraApp,
    time: f64,
}

impl App {
    fn cubes(prefix: &str) -> App {
        App::cubes_in(workspace(prefix))
    }

    /// Würfel ohne Material (Werkseinstellung „Kein Material“).
    fn bare_cubes(prefix: &str) -> App {
        App::cubes_in(workspace_with(prefix, Config::default()))
    }

    fn cubes_in(mut ws: Workspace) -> App {
        cubes(&mut ws);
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

    fn frame_with(&mut self, events: Vec<Event>, modifiers: Modifiers) -> Frame {
        let pause = events
            .iter()
            .any(|e| matches!(e, Event::PointerButton { pressed: true, .. }));
        self.time += if pause { 1.0 } else { 0.05 };
        let mut events = events;
        events.insert(0, Event::ModifiersChanged(modifiers));
        let raw = egui::RawInput {
            screen_rect: Some(SCREEN),
            events,
            time: Some(self.time),
            ..Default::default()
        };
        let mut f = eframe::Frame::_new_kittest();
        let app = &mut self.app;
        let out = self.ctx.run_ui(raw, |ui| app.ui(ui, &mut f));
        let (seen, glyphs) = scan(&out);
        out.drop_without_applying_deltas();
        Frame { seen, glyphs }
    }

    fn frame(&mut self, events: Vec<Event>) -> Frame {
        self.frame_with(events, Modifiers::NONE)
    }

    fn settle(&mut self, n: usize) -> Frame {
        let mut f = self.frame(vec![]);
        for _ in 1..n {
            f = self.frame(vec![]);
        }
        f
    }

    /// Wartet die Rechnungen ab und zeichnet danach.
    fn computed(&mut self) -> Frame {
        self.settle(2);
        self.state().mass_cache.settle();
        self.settle(3)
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

    fn click_text(&mut self, text: &str) -> Frame {
        let at = self.settle(2).at(text);
        self.click(at)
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

    fn eye(&self, name: &str) -> Pos2 {
        browser::eye_rects(&self.ctx)
            .into_iter()
            .find(|(n, _)| n == name)
            .map(|(_, r)| r.center())
            .unwrap_or_else(|| panic!("Auge „{name}“ fehlt"))
    }

    fn has_folder(&self) -> bool {
        browser::folder_rects(&self.ctx)
            .iter()
            .any(|(f, _)| *f == Folder::Analysis)
    }

    fn analyses(&self) -> Vec<planora_feature::Analysis> {
        self.st().document.materials().analyses.clone()
    }

    fn steps(&self) -> usize {
        self.app.ws().active_tab().history().undo_len()
    }

    fn undo_label(&self) -> Option<String> {
        self.app.ws().active_tab().undo_label()
    }

    fn dialog_bodies(&self) -> Option<Vec<BodyKey>> {
        self.app
            .ws()
            .active_tab()
            .com_dialog
            .as_ref()
            .map(|d| d.bodies.clone())
    }

    /// Prüfen → Schwerpunkt … mit den Körpern `bodies` vorgewählt; gibt das Bild mit Fenster.
    fn open_via_menu(&mut self, bodies: &[usize]) -> Frame {
        self.state().set_body_selection(bodies.to_vec());
        self.click_text(&tr("menu-inspect"));
        self.click_text(&tr("menu-inspect-center-of-mass"));
        self.settle(2)
    }

    /// Legt über das Menü die Analyse der beiden Würfel an (OK) und rechnet fertig.
    fn make_both(&mut self) {
        self.open_via_menu(&[0, 1]);
        self.click_text(&tr("analysis-ok"));
        self.computed();
    }
}

#[test]
fn menu_creates_analysis_in_new_folder_with_one_undo_step() {
    let mut a = App::cubes("planora-schwerpunkt-menue");
    assert!(!a.has_folder(), "ohne Analyse kein Ordner");
    let steps = a.steps();
    let f = a.open_via_menu(&[0, 1]);
    // Vorauswahl: beide Körper, das Fenster steht da.
    assert!(f.has(&tr("analysis-title")), "{:?}", f.all());
    let want = vec![key_of(a.st(), 0), key_of(a.st(), 1)];
    assert_eq!(a.dialog_bodies(), Some(want.clone()));
    assert!(a.analyses().is_empty(), "noch nichts angelegt");
    a.click_text(&tr("analysis-ok"));
    let f = a.computed();
    assert!(a.dialog_bodies().is_none(), "Fenster zu");
    let list = a.analyses();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].name, "Schwerpunkt1");
    assert_eq!(list[0].bodies(), want);
    // Ordner und Zeile erscheinen.
    assert!(a.has_folder(), "Ordner Analyse");
    let _ = a.row("Schwerpunkt1");
    // Symbol am gemeinsamen Schwerpunkt (gleiche Dichte: Mitte zwischen den Würfeln).
    let p = center_of_mass::point_of(a.st(), list[0].id).expect("Ort");
    assert!(near(p, DVec3::new(17.5, 5.0, 5.0)), "{p:?}");
    assert_eq!(f.glyphs.len(), 1, "ein Symbol in der Ansicht");
    // Genau ein Rückgängig-Schritt mit eigenem Namen.
    assert_eq!(a.steps(), steps + 1);
    assert_eq!(a.undo_label().as_deref(), Some("Schwerpunkt anlegen"));
    commands::run_action(a.app.ws_mut(), Action::Undo);
    a.settle(3);
    assert!(a.analyses().is_empty());
    assert!(!a.has_folder(), "Ordner mit der Analyse weg");
    commands::run_action(a.app.ws_mut(), Action::Redo);
    a.computed();
    assert_eq!(a.analyses().len(), 1);
    assert!(a.has_folder());
}

#[test]
fn second_analysis_is_named_two_and_cancel_adds_nothing() {
    let mut a = App::cubes("planora-schwerpunkt-zwei");
    a.make_both();
    a.open_via_menu(&[0]);
    a.click_text(&tr("common-cancel"));
    assert_eq!(a.analyses().len(), 1, "Abbrechen legt nichts an");
    assert!(a.dialog_bodies().is_none());
    a.open_via_menu(&[1]);
    a.click_text(&tr("analysis-ok"));
    a.computed();
    let names: Vec<String> = a.analyses().into_iter().map(|x| x.name).collect();
    assert_eq!(names, ["Schwerpunkt1", "Schwerpunkt2"]);
    let p = center_of_mass::point_of(a.st(), 2).unwrap();
    assert!(near(p, DVec3::new(30.0, 5.0, 5.0)), "{p:?}");
}

#[test]
fn ok_is_disabled_without_bodies() {
    let mut a = App::cubes("planora-schwerpunkt-leer");
    a.state().set_body_selection(vec![]);
    a.state().set_selection(None);
    a.click_text(&tr("menu-inspect"));
    a.click_text(&tr("menu-inspect-center-of-mass"));
    assert_eq!(a.dialog_bodies(), Some(vec![]));
    a.click_text(&tr("analysis-ok"));
    assert!(a.analyses().is_empty(), "OK ohne Körper tut nichts");
    assert!(a.dialog_bodies().is_some(), "Fenster bleibt offen");
}

#[test]
fn material_change_moves_the_symbol_and_undo_moves_it_back() {
    let mut a = App::cubes("planora-schwerpunkt-material");
    a.make_both();
    let key1 = key_of(a.st(), 1);
    let pla = builtin("pla").unwrap().clone();
    a.state().document.assign_material(&[key1], &pla);
    a.computed();
    // Massengewichtet: Würfel 1 aus Stahl bei x = 5, Würfel 2 aus PLA bei x = 30.
    let (w0, w1) = (rho("steel"), rho("pla"));
    let x = (5.0 * w0 + 30.0 * w1) / (w0 + w1);
    let p = center_of_mass::point_of(a.st(), 1).unwrap();
    assert!(near(p, DVec3::new(x, 5.0, 5.0)), "{p:?} statt x = {x}");
    commands::run_action(a.app.ws_mut(), Action::Undo);
    a.computed();
    let p = center_of_mass::point_of(a.st(), 1).unwrap();
    assert!(near(p, DVec3::new(17.5, 5.0, 5.0)), "zurück: {p:?}");
}

#[test]
fn center_of_mass_geometric_when_none_have_material() {
    // Spec §6 (Dennis, 2026-11-29): alle Körper ohne Material → geometrischer Mittelpunkt
    // (gleiche Dichte), Symbol da, keine Warnung, Masse „–“.
    let mut a = App::bare_cubes("planora-schwerpunkt-ohne");
    a.make_both();
    let p = center_of_mass::point_of(a.st(), 1).expect("Symbol");
    assert!(near(p, DVec3::new(17.5, 5.0, 5.0)), "{p:?}");
    assert!(!center_of_mass::has_warning(a.st(), 1));
    let v = &a.st().com_view[&1];
    assert_eq!(v.status, ComStatus::Ready);
    assert_eq!(v.mass_kg, None, "keine Masse ohne Material");
    assert_eq!(center_of_mass::mass_text(v), "–");
    let f = a.settle(2);
    assert_eq!(f.glyphs.len(), 1, "ein Symbol");
}

/// Fehlertexte als Schlüssel (P1-24): Der Grund steht ohne Text im Ergebnis; nach einem
/// Sprachwechsel zeigt schon das nächste Bild ihn in der neuen Sprache, ohne neue Rechnung.
#[test]
fn center_of_mass_warning_follows_the_language() {
    let mut a = App::bare_cubes("planora-schwerpunkt-sprache");
    a.make_both();
    let key1 = key_of(a.st(), 1);
    let pla = builtin("pla").unwrap().clone();
    a.state().document.assign_material(&[key1], &pla);
    a.computed();
    let missing = a.st().bodies[0].name.clone();
    assert_eq!(
        a.st().com_view[&1].status,
        ComStatus::MaterialMissing(vec![missing.clone()])
    );
    assert_eq!(
        center_of_mass::row_hint(a.st(), 1),
        format!("Material fehlt bei: {missing}")
    );
    let english = planora_i18n::with_lang(&planora_i18n::english(), || {
        a.settle(1);
        center_of_mass::row_hint(a.st(), 1)
    });
    assert_eq!(english, format!("Material missing for: {missing}"));
}

#[test]
fn center_of_mass_warns_when_mixed() {
    // Gemischt mit/ohne Material: kein Symbol, Eintrag mit Warnsymbol und Tooltip
    // „Material fehlt bei: <Namen>“.
    let mut a = App::bare_cubes("planora-schwerpunkt-gemischt");
    a.make_both();
    let key1 = key_of(a.st(), 1);
    let pla = builtin("pla").unwrap().clone();
    a.state().document.assign_material(&[key1], &pla);
    let f = a.computed();
    assert!(center_of_mass::point_of(a.st(), 1).is_none());
    assert!(f.glyphs.is_empty(), "kein Symbol");
    assert!(center_of_mass::has_warning(a.st(), 1));
    let missing = a.st().bodies[0].name.clone();
    assert_eq!(
        center_of_mass::row_hint(a.st(), 1),
        format!("Material fehlt bei: {missing}")
    );
    // Alle mit Material: massengewichtet wie bisher.
    let key0 = key_of(a.st(), 0);
    let steel = builtin("steel").unwrap().clone();
    a.state().document.assign_material(&[key0], &steel);
    a.computed();
    let (w0, w1) = (rho("steel"), rho("pla"));
    let x = (5.0 * w0 + 30.0 * w1) / (w0 + w1);
    let p = center_of_mass::point_of(a.st(), 1).unwrap();
    assert!(near(p, DVec3::new(x, 5.0, 5.0)), "{p:?} statt x = {x}");
    assert!(!center_of_mass::has_warning(a.st(), 1));
}

#[test]
fn deleting_bodies_keeps_the_rest_and_the_entry_with_a_warning() {
    let mut a = App::cubes("planora-schwerpunkt-weg");
    a.make_both();
    // Ein Körper weg: nur der Rest zählt.
    a.state().delete_body(0).unwrap();
    a.computed();
    let p = center_of_mass::point_of(a.st(), 1).unwrap();
    assert!(near(p, DVec3::new(30.0, 5.0, 5.0)), "{p:?}");
    assert!(!center_of_mass::has_warning(a.st(), 1));
    // Alle weg: Eintrag bleibt, Warnsymbol und Hinweis, kein Symbol, kein Absturz.
    a.state().delete_body(0).unwrap();
    let f = a.computed();
    assert_eq!(a.analyses().len(), 1, "Eintrag bleibt");
    assert_eq!(a.st().com_view[&1].status, ComStatus::NoBodies);
    assert!(center_of_mass::has_warning(a.st(), 1));
    assert_eq!(
        center_of_mass::row_hint(a.st(), 1),
        "Keine Körper mehr vorhanden"
    );
    assert!(center_of_mass::point_of(a.st(), 1).is_none());
    assert!(f.glyphs.is_empty(), "kein Symbol");
    assert!(a.has_folder());
    // Wählen und Bearbeiten ohne Körper stürzt nicht ab.
    let row = a.row("Schwerpunkt1");
    a.click(row);
    assert_eq!(a.st().selected_analysis_id(), Some(1));
    let f = a.computed();
    assert!(f.has(&tr("props-analysis-coords")), "{:?}", f.all());
}

#[test]
fn eye_hides_the_symbol_and_the_folder_eye_hides_all() {
    let mut a = App::cubes("planora-schwerpunkt-auge");
    a.make_both();
    a.open_via_menu(&[0]);
    a.click_text(&tr("analysis-ok"));
    let f = a.computed();
    assert_eq!(f.glyphs.len(), 2, "zwei Symbole");
    let eye = a.eye("Schwerpunkt1");
    let steps = a.steps();
    let f = {
        a.click(eye);
        a.computed()
    };
    assert!(!a.analyses()[0].visible);
    assert_eq!(f.glyphs.len(), 1, "Auge aus: ein Symbol weg");
    assert_eq!(a.steps(), steps + 1, "ein Rückgängig-Schritt");
    assert_eq!(
        a.undo_label().as_deref(),
        Some("Analyse ein- oder ausblenden")
    );
    // Auge am Ordner: alle aus.
    let folder_eye = a.eye(&tr("tree-folder-analysis"));
    a.click(folder_eye);
    let f = a.computed();
    assert!(a.analyses().iter().all(|x| !x.visible));
    assert!(f.glyphs.is_empty());
    // Noch einmal: alle wieder an.
    let folder_eye = a.eye(&tr("tree-folder-analysis"));
    a.click(folder_eye);
    let f = a.computed();
    assert!(a.analyses().iter().all(|x| x.visible));
    assert_eq!(f.glyphs.len(), 2);
}

#[test]
fn edit_reopens_the_window_with_the_saved_bodies_and_changes_them() {
    let mut a = App::cubes("planora-schwerpunkt-bearbeiten");
    a.make_both();
    let row = a.row("Schwerpunkt1");
    a.menu(row, &tr("tree-edit"));
    let both = vec![key_of(a.st(), 0), key_of(a.st(), 1)];
    assert_eq!(a.dialog_bodies(), Some(both), "gespeicherte Auswahl");
    // Den ersten Körper entfernen, OK.
    a.click_text(&tr("analysis-remove"));
    a.click_text(&tr("analysis-ok"));
    a.computed();
    let list = a.analyses();
    assert_eq!(list.len(), 1, "dieselbe Analyse");
    assert_eq!(list[0].bodies().len(), 1);
    assert_eq!(a.undo_label().as_deref(), Some("Schwerpunkt bearbeiten"));
    let p = center_of_mass::point_of(a.st(), 1).unwrap();
    let kept = list[0].bodies()[0];
    let at = if kept == key_of(a.st(), 0) { 5.0 } else { 30.0 };
    assert!(near(p, DVec3::new(at, 5.0, 5.0)), "{p:?}");
    // Doppelklick auf die Zeile bearbeitet ebenfalls.
    let row = a.row("Schwerpunkt1");
    a.frame(vec![Event::PointerMoved(row)]);
    for n in 0..2 {
        for pressed in [true, false] {
            a.frame(vec![Event::PointerButton {
                pos: row,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            }]);
        }
        // Die Pause vor jedem Drücken (frame_with) zurücknehmen: zwei Klicks kurz nacheinander.
        if n == 0 {
            a.time -= 0.9;
        }
    }
    a.settle(3);
    assert!(a.dialog_bodies().is_some(), "Doppelklick öffnet Bearbeiten");
    a.click_text(&tr("common-cancel"));
    assert!(a.dialog_bodies().is_none());
}

#[test]
fn rename_and_delete_from_the_context_menu() {
    let mut a = App::cubes("planora-schwerpunkt-umbenennen");
    a.make_both();
    let row = a.row("Schwerpunkt1");
    a.menu(row, &tr("tree-rename"));
    assert!(a.st().analysis_rename_draft.is_some(), "Umbenennen-Fenster");
    a.state().analysis_rename_draft = Some((1, "Mein Punkt".into()));
    a.click_text(&tr("tree-apply"));
    assert_eq!(a.analyses()[0].name, "Mein Punkt");
    assert_eq!(a.undo_label().as_deref(), Some("Analyse umbenennen"));
    let _ = a.row("Mein Punkt");
    // Löschen: Eintrag und Ordner weg, ein Schritt.
    let row = a.row("Mein Punkt");
    a.menu(row, &tr("tree-delete"));
    a.computed();
    assert!(a.analyses().is_empty());
    assert!(!a.has_folder(), "Ordner nur mit Analyse");
    assert_eq!(a.undo_label().as_deref(), Some("Analyse löschen"));
    commands::run_action(a.app.ws_mut(), Action::Undo);
    a.computed();
    assert_eq!(a.analyses()[0].name, "Mein Punkt");
    assert!(a.has_folder());
}

#[test]
fn clicking_the_symbol_selects_it_and_shows_coordinates_and_total_mass() {
    let mut a = App::cubes("planora-schwerpunkt-wahl");
    a.make_both();
    let f = a.settle(2);
    let at = *f.glyphs.first().expect("Symbol");
    a.click(at);
    assert_eq!(a.st().selected_analysis_id(), Some(1), "Symbol gewählt");
    assert!(a.st().selected_body.is_none());
    let f = a.settle(3);
    // Eigenschaftenfeld: Koordinaten (Welt) und Gesamtmasse (Würfel aus Stahl, 2 · 1000 mm³).
    assert!(f.has(&tr("props-analysis-coords")), "{:?}", f.all());
    assert!(f.has("17,50 / 5,00 / 5,00 mm"), "{:?}", f.all());
    let u = planora_app::properties_dialog::current_mass_units();
    let kg = 2.0 * 1000e-9 * rho("steel");
    let mass = format!(
        "{} {}",
        planora_app::properties_dialog::fmt3(kg / u.mass_kg),
        u.mass
    );
    assert!(f.has(&tr("props-total-mass")), "{:?}", f.all());
    assert!(f.has(&mass), "Gesamtmasse {mass}: {:?}", f.all());
    // Tooltip: die Koordinaten.
    let tip = center_of_mass::tooltip_text(a.st(), 1);
    assert!(
        tip.contains("Schwerpunkt1") && tip.contains("17,5"),
        "{tip}"
    );
    // Ein Klick ins Leere hebt die Wahl auf.
    a.click(pos2(30.0, 700.0));
    assert_eq!(a.st().selected_analysis_id(), None);
}

#[test]
fn old_versions_cannot_create_analyses() {
    let mut a = App::cubes("planora-schwerpunkt-alt");
    a.app.ws_mut().active_tab_mut().read_only = true;
    commands::run_action(a.app.ws_mut(), Action::CenterOfMass);
    assert!(a.dialog_bodies().is_none());
}

#[test]
fn command_has_no_default_key_and_a_dock_key() {
    let km = planora_app::keymap::Keymap::defaults();
    assert!(
        planora_app::keymap::shortcut_hint(&km, Action::CenterOfMass).is_empty(),
        "ohne Standardtaste"
    );
    assert_eq!(Action::CenterOfMass.id(), "pruefen.schwerpunkt");
    assert!(planora_app::detach::DIALOG_KEYS.contains(&"center_of_mass"));
}

// ---------------------------------------------------------------------------------------------
// Fenster und Ansicht in einem Bild (Feld „Körper“ und Messen)
// ---------------------------------------------------------------------------------------------

struct Rig {
    ctx: egui::Context,
    ws: Workspace,
    time: f64,
}

impl Rig {
    fn new(prefix: &str) -> Rig {
        let mut ws = workspace(prefix);
        cubes(&mut ws);
        aim(&mut ws.active_tab_mut().state);
        let ctx = egui::Context::default();
        ctx.set_fonts(planora_app::fonts::definitions());
        Rig { ctx, ws, time: 0.0 }
    }

    fn state(&mut self) -> &mut AppState {
        &mut self.ws.active_tab_mut().state
    }

    fn frame(&mut self, events: Vec<Event>) -> Frame {
        self.time += 0.05;
        let raw = egui::RawInput {
            screen_rect: Some(SCREEN),
            events,
            time: Some(self.time),
            ..Default::default()
        };
        let ws = &mut self.ws;
        let out = self.ctx.run_ui(raw, |ui| {
            center_of_mass::show_in_ws(ui.ctx(), ws);
            measure_dialog::show_in_ws(ui.ctx(), ws);
            viewport::show_in(ui, &mut ws.active_tab_mut().state, None);
        });
        let (seen, glyphs) = scan(&out);
        out.drop_without_applying_deltas();
        Frame { seen, glyphs }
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
        self.frame(vec![]);
        f
    }

    fn settle(&mut self, n: usize) -> Frame {
        let mut f = self.frame(vec![]);
        for _ in 1..n {
            f = self.frame(vec![]);
        }
        f
    }

    /// Rechnet die Körper fertig und zeichnet.
    fn computed(&mut self) -> Frame {
        self.frame(vec![]);
        self.state().mass_cache.settle();
        self.frame(vec![]);
        self.frame(vec![])
    }

    fn screen(&self, p: DVec3) -> Pos2 {
        let s = &self.ws.active_tab().state;
        let v = s
            .camera()
            .project(glam::Vec3::new(p.x as f32, p.y as f32, p.z as f32), VIEW)
            .expect("im Bild");
        pos2(v.x, v.y)
    }
}

/// Das Feld „Körper“ nimmt Körper per Klick in der Ansicht auf und wieder heraus; die Auswahl
/// der Ansicht bleibt dabei unberührt.
#[test]
fn clicking_bodies_in_the_view_toggles_them_in_the_field() {
    let mut r = Rig::new("planora-schwerpunkt-feld");
    r.state().set_body_selection(vec![]);
    r.state().set_selection(None);
    commands::run_action(&mut r.ws, Action::CenterOfMass);
    assert_eq!(
        r.ws.active_tab().com_dialog.as_ref().unwrap().bodies,
        vec![]
    );
    let key = |r: &mut Rig, i: usize| key_of(r.state(), i);
    let (k0, k1) = (key(&mut r, 0), key(&mut r, 1));
    let on0 = r.screen(DVec3::new(5.0, 5.0, 10.0));
    let on1 = r.screen(DVec3::new(30.0, 5.0, 10.0));
    r.click(on0);
    assert_eq!(r.ws.active_tab().com_dialog.as_ref().unwrap().bodies, [k0]);
    r.click(on1);
    assert_eq!(
        r.ws.active_tab().com_dialog.as_ref().unwrap().bodies,
        [k0, k1]
    );
    r.click(on0);
    assert_eq!(r.ws.active_tab().com_dialog.as_ref().unwrap().bodies, [k1]);
    assert!(r.state().selected_body.is_none(), "wählt nicht");
    // OK legt die Analyse für den verbliebenen Körper an.
    let ok = r.settle(3).at(&tr("analysis-ok"));
    r.click(ok);
    assert_eq!(
        r.state().document.materials().analyses[0].bodies(),
        vec![k1]
    );
    assert!(r.ws.active_tab().com_dialog.is_none());
    assert!(r.state().com_pick.is_none(), "Wahlmodus beendet");
}

/// Messen (10a): Das Symbol ist Fangpunkt wie ein Eckpunkt; Klick auf das Symbol als Auswahl 1,
/// Ecke als Auswahl 2 gibt den richtigen Abstand.
#[test]
fn measure_snaps_to_the_symbol_like_a_vertex() {
    let mut r = Rig::new("planora-schwerpunkt-messen");
    r.state().set_body_selection(vec![0, 1]);
    commands::run_action(&mut r.ws, Action::CenterOfMass);
    let ok = r.settle(3).at(&tr("analysis-ok"));
    r.click(ok);
    r.computed();
    let com = DVec3::new(17.5, 5.0, 5.0);
    assert!(near(center_of_mass::point_of(r.state(), 1).unwrap(), com));
    // Messen öffnen: der Befehl schließt das Fenster nicht, das Messen übernimmt.
    commands::run_action(&mut r.ws, Action::Measure);
    assert!(r.ws.active_tab().measure_dialog.is_some());
    r.computed();
    let at = r.screen(com);
    assert!(at.x < 700.0, "{at:?} liegt nicht neben dem Fenster");
    let f = r.frame(vec![Event::PointerMoved(at)]);
    assert_eq!(f.glyphs.len(), 1);
    assert_eq!(
        r.state().measure_pick.and_then(|m| m.hover),
        Some(MeasureTarget::CenterOfMass(1)),
        "unter dem Zeiger"
    );
    r.click(at);
    let sel = r.ws.active_tab().measure_dialog.as_ref().unwrap().sel;
    assert_eq!(sel[0], Some(MeasureTarget::CenterOfMass(1)));
    // Eine sichtbare Ecke der Deckfläche des ersten Würfels als Auswahl 2.
    let corner = [(0.0, 0.0), (10.0, 0.0), (0.0, 10.0), (10.0, 10.0)]
        .into_iter()
        .map(|(x, y)| DVec3::new(x, y, 10.0))
        .find(|&c| {
            let p = r.screen(c);
            r.frame(vec![Event::PointerMoved(p)]);
            matches!(
                r.state().measure_pick.and_then(|m| m.hover),
                Some(MeasureTarget::Point { at, .. }) if at.distance(c) < 1e-9
            )
        })
        .expect("keine Ecke unter dem Zeiger");
    let p = r.screen(corner);
    r.click(p);
    let sel = r.ws.active_tab().measure_dialog.as_ref().unwrap().sel;
    assert!(
        matches!(sel[1], Some(MeasureTarget::Point { at, .. }) if at.distance(corner) < 1e-9),
        "{sel:?}"
    );
    // Abstand wie zwischen zwei Eckpunkten.
    let want = com.distance(corner);
    let mut f = r.frame(vec![]);
    let start = std::time::Instant::now();
    let text = planora_app::measure_format::value_text(
        want,
        planora_app::measure_format::ValueKind::Length,
        3,
        None,
    );
    while !f.has(&text) && start.elapsed().as_secs() < 30 {
        std::thread::sleep(std::time::Duration::from_millis(5));
        f = r.frame(vec![]);
    }
    assert!(f.has(&text), "Abstand {text}: {:?}", f.all());
    // Das Symbol folgt einer Änderung, die gewählte Auswahl rechnet neu.
    let pla = builtin("pla").unwrap().clone();
    let k0 = key_of(r.state(), 0);
    r.state().document.assign_material(&[k0], &pla);
    r.computed();
    let moved = center_of_mass::point_of(r.state(), 1).unwrap();
    assert!(moved.x > 17.5 + 1.0, "{moved:?}");
    let sel = r.ws.active_tab().measure_dialog.as_ref().unwrap().sel;
    assert_eq!(sel[0], Some(MeasureTarget::CenterOfMass(1)));
}

/// Beim Markieren von Kanten (Verrunden, Fase) gilt der Klick der Kante, nicht dem Symbol.
#[test]
fn symbol_does_not_steal_clicks_while_edges_are_picked() {
    let mut r = Rig::new("planora-schwerpunkt-kantenwahl");
    r.state().set_body_selection(vec![0, 1]);
    commands::run_action(&mut r.ws, Action::CenterOfMass);
    let ok = r.settle(3).at(&tr("analysis-ok"));
    r.click(ok);
    r.computed();
    let at = r.screen(DVec3::new(17.5, 5.0, 5.0));
    r.state().edge_picking = true;
    r.click(at);
    assert_eq!(
        r.state().selected_analysis_id(),
        None,
        "Symbol nicht gewählt"
    );
    r.state().edge_picking = false;
    r.click(at);
    assert_eq!(r.state().selected_analysis_id(), Some(1), "sonst schon");
}

/// Nach Rückgängig ist die Wahl der Analyse weg; eine neue mit derselben Kennung ist nicht
/// gewählt und heißt wieder „Schwerpunkt1“.
#[test]
fn undo_forgets_the_selection_and_a_new_analysis_is_not_selected() {
    let mut a = App::cubes("planora-schwerpunkt-rueckgaengig-wahl");
    a.make_both();
    let f = a.settle(2);
    a.click(*f.glyphs.first().expect("Symbol"));
    assert_eq!(a.st().selected_analysis_id(), Some(1));
    commands::run_action(a.app.ws_mut(), Action::Undo);
    a.settle(3);
    assert!(a.analyses().is_empty());
    a.make_both();
    assert_eq!(a.analyses()[0].name, "Schwerpunkt1");
    assert_eq!(
        a.st().selected_analysis_id(),
        None,
        "neue Analyse nicht gewählt"
    );
}

/// Abbrechen und Esc beenden den Wahlmodus; „Eigenschaften“ aus dem Kontextmenü wählt auch bei
/// offenem Fenster wirklich.
#[test]
fn cancel_and_escape_end_the_pick_mode_and_menus_still_select() {
    let mut a = App::cubes("planora-schwerpunkt-abbruch");
    a.open_via_menu(&[0]);
    assert!(a.st().com_pick.is_some());
    a.click_text(&tr("common-cancel"));
    assert!(a.st().com_pick.is_none(), "nach Abbrechen");
    a.open_via_menu(&[0]);
    a.frame(vec![Event::Key {
        key: egui::Key::Escape,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    }]);
    a.settle(3);
    assert!(a.dialog_bodies().is_none());
    assert!(a.st().com_pick.is_none(), "nach Esc");
    // Offenes Fenster: der Menüeintrag „Eigenschaften“ wählt den Körper, ohne das Feld zu ändern.
    a.state().set_body_selection(vec![]);
    a.open_via_menu(&[]);
    let name = a.st().bodies[1].name.clone();
    let row = a.row(&name);
    a.menu(row, &tr("menu-properties"));
    assert_eq!(a.dialog_bodies(), Some(vec![]), "Feld unverändert");
    assert_eq!(a.st().body_selection(), vec![1], "Körper gewählt");
}

/// Gesperrt-Zustand der Einträge „Messen“ und „Schwerpunkt“ im Menü „Prüfen“ (über AccessKit).
fn inspect_entries_disabled(ws: &mut Workspace) -> (bool, bool) {
    let ctx = egui::Context::default();
    ctx.set_fonts(planora_app::fonts::definitions());
    ctx.enable_accesskit();
    let (measure, com) = (
        tr("menu-inspect-measure"),
        tr("menu-inspect-center-of-mass"),
    );
    let mut found = (None, None);
    for _ in 0..2 {
        let raw = egui::RawInput {
            screen_rect: Some(SCREEN),
            ..Default::default()
        };
        let mut out = ctx.run_ui(raw, |ui| planora_app::app::inspect_menu(ui, ws));
        if let Some(u) = out.platform_output.accesskit_update.take() {
            for (_, n) in &u.nodes {
                let Some(l) = n.label() else { continue };
                if l.contains(measure.as_str()) {
                    found.0 = Some(n.is_disabled());
                } else if l.contains(com.as_str()) {
                    found.1 = Some(n.is_disabled());
                }
            }
        }
        out.drop_without_applying_deltas();
    }
    (
        found.0.expect("Eintrag Messen"),
        found.1.expect("Eintrag Schwerpunkt"),
    )
}

#[test]
fn inspect_menu_locks_center_of_mass_in_old_versions() {
    let mut ws = workspace("planora-schwerpunkt-menue-alt");
    cubes(&mut ws);
    assert_eq!(inspect_entries_disabled(&mut ws), (false, false));
    ws.active_tab_mut().read_only = true;
    // Messen ändert nichts und bleibt (wie bisher); Schwerpunkt legt eine Analyse an: gesperrt.
    assert_eq!(inspect_entries_disabled(&mut ws), (false, true));
}

#[test]
fn delete_key_deletes_the_selected_analysis() {
    let mut a = App::cubes("planora-schwerpunkt-entf");
    a.make_both();
    let row = a.row("Schwerpunkt1");
    a.click(row);
    assert_eq!(a.st().selected_analysis_id(), Some(1));
    let bodies = a.st().bodies.len();
    let key = |pressed| Event::Key {
        key: egui::Key::Delete,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers: Modifiers::NONE,
    };
    // Maus über die Ansicht, damit die Taste dort ankommt (wie ein Klick vorher).
    a.frame(vec![Event::PointerMoved(pos2(960.0, 540.0))]);
    a.frame(vec![key(true)]);
    a.frame(vec![key(false)]);
    a.computed();
    assert!(a.analyses().is_empty(), "Entf löscht die gewählte Analyse");
    assert_eq!(a.st().bodies.len(), bodies, "kein Körper gelöscht");
    assert_eq!(a.undo_label().as_deref(), Some("Analyse löschen"));
}

/// P1-13: Ein ausgeblendeter Schwerpunkt ist kein Messpunkt. Ist er gewählt und wird dann
/// ausgeblendet, wird die Auswahl leer; fangen lässt er sich nicht mehr.
#[test]
fn hidden_center_of_mass_is_not_a_measure_point() {
    let mut r = Rig::new("planora-schwerpunkt-verborgen");
    r.state().set_body_selection(vec![0, 1]);
    commands::run_action(&mut r.ws, Action::CenterOfMass);
    let ok = r.settle(3).at(&tr("analysis-ok"));
    r.click(ok);
    r.computed();
    commands::run_action(&mut r.ws, Action::Measure);
    r.computed();
    let at = r.screen(DVec3::new(17.5, 5.0, 5.0));
    r.click(at);
    let sel = r.ws.active_tab().measure_dialog.as_ref().unwrap().sel;
    assert_eq!(sel[0], Some(MeasureTarget::CenterOfMass(1)));
    r.state().document.set_analysis_visible(1, false);
    r.settle(3);
    let sel = r.ws.active_tab().measure_dialog.as_ref().unwrap().sel;
    assert_eq!(
        sel[0], None,
        "hidden center of mass must leave the selection"
    );
    let cursor = glam::Vec2::new(at.x, at.y);
    assert_eq!(center_of_mass::glyph_at(r.state(), cursor, VIEW), None);
}

/// P1-35: Ist die Grenze der Analysen erreicht, meldet OK das, statt still nichts zu tun.
#[test]
fn limit_of_analyses_gives_a_message() {
    let mut a = Rig::new("planora-schwerpunkt-grenze");
    let key = key_of(a.state(), 0);
    let max = planora_feature::MAX_ANALYSES;
    for _ in 0..max {
        assert_ne!(a.state().document.add_center_of_mass(vec![key]), 0);
    }
    a.state().message = None;
    let id = center_of_mass::CenterOfMassDialog::new(vec![key]).apply(a.state());
    assert_eq!(id, 0);
    assert_eq!(a.state().document.materials().analyses.len(), max);
    assert_eq!(
        a.state().message,
        Some(planora_i18n::tr!(
            "analysis-limit-reached",
            max = max.to_string()
        ))
    );
}

/// P1-35: Andere Gründe, aus denen keine Analyse entsteht (hier zu viele Körper), melden nicht
/// fälschlich die Grenze der Analysen.
#[test]
fn too_many_bodies_is_not_the_analysis_limit() {
    let mut a = Rig::new("planora-schwerpunkt-zu-viele");
    let bodies: Vec<BodyKey> = (0..=planora_feature::MAX_ANALYSIS_BODIES as u32)
        .map(|index| BodyKey {
            feature: u64::MAX,
            index,
        })
        .collect();
    a.state().message = None;
    let id = center_of_mass::CenterOfMassDialog::new(bodies).apply(a.state());
    assert_eq!(id, 0);
    assert!(a.state().document.materials().analyses.is_empty());
    assert_eq!(a.state().message, None);
}

// ---------------------------------------------------------------------------------------------
// Task 15: Testlücken 10b (P1-39)
// ---------------------------------------------------------------------------------------------

/// Legt mit dem Fenster die Analyse der Würfel 0 und 1 an und rechnet fertig.
fn rig_with_analysis(prefix: &str) -> Rig {
    let mut r = Rig::new(prefix);
    r.state().set_body_selection(vec![0, 1]);
    commands::run_action(&mut r.ws, Action::CenterOfMass);
    let ok = r.settle(3).at(&tr("analysis-ok"));
    r.click(ok);
    r.computed();
    r
}

/// Eine Geometrieänderung (Würfel 1 um 10 in x verschoben) verschiebt Schwerpunkt und Symbol.
#[test]
fn com_glyph_moves_after_a_geometry_change() {
    let mut r = rig_with_analysis("planora-schwerpunkt-geometrie");
    let before = DVec3::new(17.5, 5.0, 5.0);
    assert!(near(
        center_of_mass::point_of(r.state(), 1).unwrap(),
        before
    ));
    let f = r.computed();
    assert_eq!(f.glyphs.len(), 1);
    assert!(
        f.glyphs[0].distance(r.screen(before)) < 1.0,
        "{:?}",
        f.glyphs
    );
    r.state().move_body(1, DVec3::new(10.0, 0.0, 0.0)).unwrap();
    let f = r.computed();
    let after = DVec3::new(22.5, 5.0, 5.0);
    let p = center_of_mass::point_of(r.state(), 1).unwrap();
    assert!(near(p, after), "{p:?}");
    assert_eq!(f.glyphs.len(), 1);
    assert!(
        f.glyphs[0].distance(r.screen(after)) < 1.0,
        "Symbol bei {:?} statt {:?}",
        f.glyphs[0],
        r.screen(after)
    );
    assert!(
        f.glyphs[0].distance(r.screen(before)) > 5.0,
        "Symbol gewandert"
    );
}

fn dialog(r: &Rig) -> &measure_dialog::MeasureDialog {
    r.ws.active_tab().measure_dialog.as_ref().unwrap()
}

/// Messen am Schwerpunkt, dann Körper löschen: Mit einem Rest folgt der Punkt dem neuen
/// Schwerpunkt; ohne Körper fällt er aus der Auswahl (kein alter Wert, kein Absturz).
#[test]
fn measuring_after_deleting_the_body_clears_the_point() {
    let mut r = rig_with_analysis("planora-schwerpunkt-messen-loeschen");
    commands::run_action(&mut r.ws, Action::Measure);
    r.computed();
    let at = r.screen(DVec3::new(17.5, 5.0, 5.0));
    r.click(at);
    assert_eq!(dialog(&r).sel[0], Some(MeasureTarget::CenterOfMass(1)));
    r.state().delete_body(0).unwrap();
    r.computed();
    assert!(near(
        center_of_mass::point_of(r.state(), 1).unwrap(),
        DVec3::new(30.0, 5.0, 5.0)
    ));
    assert_eq!(dialog(&r).sel[0], Some(MeasureTarget::CenterOfMass(1)));
    let start = std::time::Instant::now();
    let x = |r: &Rig| {
        dialog(r).result.as_ref().and_then(|res| {
            res.sel[0]
                .iter()
                .find(|v| v.id == measure_dialog::ValueId::X)
                .map(|v| v.mm)
        })
    };
    while x(&r).is_none_or(|v| (v - 30.0).abs() > 1e-6) && start.elapsed().as_secs() < 30 {
        std::thread::sleep(std::time::Duration::from_millis(5));
        r.frame(vec![]);
    }
    assert!((x(&r).unwrap() - 30.0).abs() < 1e-6, "X folgt dem Rest");
    r.state().delete_body(0).unwrap();
    r.computed();
    r.settle(3);
    assert!(center_of_mass::point_of(r.state(), 1).is_none());
    assert_eq!(dialog(&r).sel[0], None, "Punkt ohne Körper weg");
    assert!(
        dialog(&r)
            .result
            .as_ref()
            .is_none_or(|res| res.sel[0].is_empty()),
        "kein alter Wert"
    );
}

/// Eine Kante eines dritten Körpers (nicht in der Analyse) läuft unter dem Symbol durch: Beim
/// Markieren von Kanten wählt der Klick auf das Symbol diese Kante; beim Messen ist die Kante
/// knapp neben dem Symbol wählbar.
#[test]
fn edge_next_to_the_glyph_is_still_pickable() {
    let mut r = rig_with_analysis("planora-schwerpunkt-kante");
    // Würfel 2 bei x 12,5..22,5, y 5..15, z −5..5: seine Kante y = 5, z = 5 läuft durch den
    // Schwerpunkt (17,5; 5; 5) der beiden anderen.
    r.state().create_box(DVec3::splat(10.0)).unwrap();
    let lo = r.state().bodies[2].bounds.0;
    r.state()
        .move_body(2, DVec3::new(12.5, 5.0, -5.0) - lo)
        .unwrap();
    r.computed();
    // Ein neuer Körper richtet die Ansicht neu aus: wieder wie die anderen Tests zielen.
    aim(r.state());
    let f = r.computed();
    let com = DVec3::new(17.5, 5.0, 5.0);
    assert!(near(center_of_mass::point_of(r.state(), 1).unwrap(), com));
    assert_eq!(f.glyphs.len(), 1);
    let at = r.screen(com);
    assert!(at.x < 700.0, "{at:?} liegt nicht neben dem Fenster");
    // Markieren von Kanten: der Klick auf das Symbol trifft die Kante darunter.
    r.state().edge_picking = true;
    r.click(at);
    let marked = r.state().marked_edges.clone();
    assert_eq!(marked.len(), 1, "Kante markiert: {marked:?}");
    assert_eq!(marked[0].body, 2);
    assert_eq!(r.state().selected_analysis_id(), None);
    r.state().edge_picking = false;
    r.state().marked_edges.clear();
    // Messen: auf dem Symbol der Schwerpunkt, knapp daneben auf der Kante die Kante.
    commands::run_action(&mut r.ws, Action::Measure);
    r.computed();
    r.frame(vec![Event::PointerMoved(at)]);
    assert_eq!(
        r.state().measure_pick.and_then(|m| m.hover),
        Some(MeasureTarget::CenterOfMass(1))
    );
    // Richtung −x (nach +x verdeckt Würfel 1 die Kante in dieser Ansicht).
    let along = r.screen(DVec3::new(15.0, 5.0, 5.0)) - at;
    let dir = along / along.length();
    let beside = at + dir * (center_of_mass::GLYPH_RADIUS + 4.0);
    r.frame(vec![Event::PointerMoved(beside)]);
    let hover = r.state().measure_pick.and_then(|m| m.hover);
    assert!(
        matches!(hover, Some(MeasureTarget::Edge(e)) if e.body == 2),
        "Kante neben dem Symbol: {hover:?}"
    );
    r.click(beside);
    let sel = r.ws.active_tab().measure_dialog.as_ref().unwrap().sel;
    assert!(
        matches!(sel[0], Some(MeasureTarget::Edge(e)) if e.body == 2),
        "{sel:?}"
    );
}

// ---- TP 10 Paket 3, Task 13 (P3-23) ----------------------------------------------------------

/// Eine ausgeblendete Analyse wird weiter gerechnet: Verliert sie ihren Körper, zeigt die Zeile
/// das Warnzeichen wie bei einer sichtbaren.
#[test]
fn hidden_analysis_with_lost_target_warns() {
    let mut s = AppState::new();
    s.create_box(DVec3::new(10.0, 10.0, 10.0)).unwrap();
    let key = s.document.body_key(s.bodies[0].source);
    let id = s.document.add_center_of_mass(vec![key]);
    assert_ne!(id, 0);
    s.document.set_analysis_visible(id, false);
    center_of_mass::update(&mut s);
    assert!(!center_of_mass::has_warning(&s, id));
    s.delete_body(0).unwrap();
    center_of_mass::update(&mut s);
    assert!(center_of_mass::has_warning(&s, id), "hidden analysis warns");
    let (warn, hint) = browser::analysis_row_hint(&s, id, browser::AnalysisRow::CenterOfMass);
    assert!(warn);
    assert_eq!(hint, planora_i18n::tr!("analysis-no-bodies"));
}
