//! Programmlogo und Dialog „Über PlanoraCAD“: eingebettete Bilder lesbar, Fenstersymbol fällt bei
//! einem Fehler still weg, Menüeintrag im Menü „Hilfe“, Inhalt des Dialogs, kleines Zeichen im
//! oberen Feld (Größe, Lage, Feldbreite bei der Prüfauflösung 1920 × 1080 und absichtlich bei
//! 1100 × 700 und 800 × 600). Ohne Fenster: Rohereignisse je Bild gegen einen egui-Kontext.

mod common;

use eframe::App as _;
use egui::epaint::Shape;
use egui::{Event, Modifiers, PointerButton, Pos2, Rect, Vec2, vec2};
use planora_app::app::PlanoraApp;
use planora_app::dialog::{DialogSize, close_label};
use planora_app::icons::{self, Icon};
use planora_app::workspace::Workspace;
use planora_app::{about_dialog, fonts, logo, shell_panels, theme};
use planora_project::config::Config;
use planora_project::library::Library;

const BIG: Vec2 = vec2(1400.0, 900.0);
const MID: Vec2 = vec2(1100.0, 700.0);
const SMALL: Vec2 = vec2(800.0, 600.0);
/// Kleinstes Fenster, in dem das obere Feld (Menü bis „Hilfe“ und ein Tab) ganz hineinpasst.
/// Bis TP 7 waren es 800 Punkte; seit dem Menü „Auswählen“ (TP 8) ist die Menüleiste breiter,
/// das Feld passt erst ab 866,5 Punkten (gemessen; bei 866,25 ragt es hinaus).
const NARROW: Vec2 = vec2(867.0, 600.0);
const FULL: Vec2 = vec2(1920.0, 1080.0);

fn context() -> egui::Context {
    let c = egui::Context::default();
    c.set_fonts(fonts::definitions());
    theme::apply(&c, true);
    c
}

thread_local! {
    static TIME: std::cell::Cell<f64> = const { std::cell::Cell::new(0.0) };
}

fn input(size: Vec2, events: Vec<Event>) -> egui::RawInput {
    let time = TIME.with(|t| {
        t.set(t.get() + 1.0 / 60.0);
        t.get()
    });
    egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
        time: Some(time),
        events,
        ..Default::default()
    }
}

fn new_app() -> PlanoraApp {
    let root = common::temp_root("planora-about");
    PlanoraApp::for_tests(Workspace::new(
        Some(Library::open(&root).unwrap()),
        Config::default(),
    ))
}

/// Was ein Bild zeigt: Texte und die Rechtecke aller Bilder (Netze mit Textur).
#[derive(Default)]
struct Shot {
    texts: Vec<(String, Rect)>,
    images: Vec<Rect>,
}

impl Shot {
    fn of(out: &egui::FullOutput) -> Shot {
        fn walk(shape: &Shape, s: &mut Shot) {
            match shape {
                Shape::Vec(v) => v.iter().for_each(|x| walk(x, s)),
                Shape::Text(t) => s.texts.push((
                    t.galley.text().to_string(),
                    Rect::from_min_size(t.pos, t.galley.size()),
                )),
                Shape::Rect(r) if r.fill_texture_id() != egui::TextureId::default() => {
                    s.images.push(r.rect);
                }
                Shape::Mesh(m) if m.texture_id != egui::TextureId::default() => {
                    s.images.push(m.calc_bounds());
                }
                _ => {}
            }
        }
        let mut s = Shot::default();
        for c in &out.shapes {
            walk(&c.shape, &mut s);
        }
        s
    }

    fn rect(&self, text: &str) -> Option<Rect> {
        self.texts.iter().find(|t| t.0 == text).map(|t| t.1)
    }

    fn has(&self, text: &str) -> bool {
        self.rect(text).is_some()
    }
}

fn frame(c: &egui::Context, app: &mut PlanoraApp, size: Vec2, events: Vec<Event>) -> Shot {
    let mut f = eframe::Frame::_new_kittest();
    let out = c.run_ui(input(size, events), |ui| app.ui(ui, &mut f));
    let shot = Shot::of(&out);
    out.drop_without_applying_deltas();
    shot
}

fn settle(c: &egui::Context, app: &mut PlanoraApp, size: Vec2) -> Shot {
    frame(c, app, size, vec![]);
    frame(c, app, size, vec![]);
    frame(c, app, size, vec![])
}

fn click(c: &egui::Context, app: &mut PlanoraApp, size: Vec2, p: Pos2) -> Shot {
    let button = |pressed| Event::PointerButton {
        pos: p,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    frame(c, app, size, vec![Event::PointerMoved(p), button(true)]);
    frame(c, app, size, vec![button(false)]);
    frame(c, app, size, vec![])
}

fn field(c: &egui::Context, name: &str) -> Rect {
    shell_panels::field_rects(c)
        .into_iter()
        .find(|(n, _)| *n == name)
        .unwrap_or_else(|| panic!("Feld {name} fehlt"))
        .1
}

/// Menü „Hilfe“ öffnen und „Über PlanoraCAD“ wählen; liefert das Bild danach.
fn open_about(c: &egui::Context, app: &mut PlanoraApp, size: Vec2) -> Shot {
    let shot = settle(c, app, size);
    let hilfe = shot
        .rect(&planora_app::app::help_menu_title())
        .expect("Menü Hilfe");
    let shot = click(c, app, size, hilfe.center());
    let entry = shot
        .rect(about_dialog::title().as_str())
        .expect("Eintrag im Menü Hilfe");
    click(c, app, size, entry.center())
}

#[test]
fn embedded_icons_decode_to_rgba() {
    for (bytes, edge) in [(logo::ICON_256, 256u32), (logo::ICON_64, 64)] {
        let icon = logo::decode(bytes).expect("eingebettetes Bild lesbar");
        assert_eq!((icon.width, icon.height), (edge, edge));
        assert_eq!(icon.rgba.len(), (edge * edge * 4) as usize);
        assert!(
            icon.rgba.as_chunks::<4>().0.iter().any(|p| p[3] > 0),
            "Bild ist nicht ganz durchsichtig"
        );
        assert!(
            icon.rgba.iter().any(|&b| b != 0),
            "Bild ist nicht ganz schwarz"
        );
    }
    let window = logo::window_icon().expect("Fenstersymbol");
    assert_eq!((window.width, window.height), (256, 256));
}

#[test]
fn unreadable_icon_data_falls_back_without_panic() {
    assert!(logo::decode(&[]).is_none());
    assert!(logo::window_icon_from(b"kein PNG").is_none());
    let truncated = &logo::ICON_64[..logo::ICON_64.len() / 2];
    assert!(logo::window_icon_from(truncated).is_none());
    // Auch das Bild für die Oberfläche fehlt dann nur.
    let c = context();
    let mut shown = true;
    let out = c.run_ui(input(SMALL, vec![]), |ui| {
        shown = logo::image(ui.ctx(), "defekt", b"kein PNG", 24.0).is_some();
    });
    out.drop_without_applying_deltas();
    assert!(!shown);
}

#[test]
fn hilfe_menu_opens_the_about_dialog_and_it_closes() {
    let c = context();
    let mut app = new_app();
    let shot = open_about(&c, &mut app, BIG);
    assert!(app.ws_mut().about_open, "Dialog ist offen");

    let shot = if shot.has(about_dialog::NAME) {
        shot
    } else {
        settle(&c, &mut app, BIG)
    };
    assert!(shot.has(about_dialog::NAME), "Name");
    assert!(shot.has(&about_dialog::version_line()), "Version mit Kanal");
    assert!(shot.has("Lizenz: GPL-3.0-only"), "Lizenz");
    for line in [
        "Schrift Montserrat (SIL Open Font License)",
        "Symbole Phosphor Icons (MIT)",
        "Schrift Roboto (Apache-2.0)",
        "Logo-Schrift Rajdhani (SIL Open Font License)",
    ] {
        assert!(shot.has(line), "Quelle {line}");
    }
    assert!(
        shot.images
            .iter()
            .any(|r| (r.width() - logo::DIALOG_SIZE).abs() < 0.5
                && (r.height() - logo::DIALOG_SIZE).abs() < 0.5),
        "Logo mit {} Punkten: {:?}",
        logo::DIALOG_SIZE,
        shot.images
    );

    // Schließen-Symbol.
    let close = shot
        .texts
        .iter()
        .filter(|t| t.0 == icons::glyph(Icon::Close).to_string())
        .map(|t| t.1)
        .next_back()
        .expect("Schließen-Symbol");
    let shot = click(&c, &mut app, BIG, close.center());
    assert!(!app.ws_mut().about_open, "{} schließt", close_label());
    assert!(!shot.has(about_dialog::NAME), "Dialog ist weg");
}

#[test]
fn about_shows_system_and_gpu_lines() {
    let c = context();
    let mut app = new_app();
    let shot = open_about(&c, &mut app, BIG);
    let shot = if shot.has(about_dialog::NAME) {
        shot
    } else {
        settle(&c, &mut app, BIG)
    };
    let info = planora_app::build_info::build_info();
    assert!(shot.has(&info.system_line()), "Systemzeile");
    assert!(shot.has(&about_dialog::gpu_text(&info)), "Grafikzeile");
}

#[test]
fn about_texts_are_plain_language() {
    assert_eq!(about_dialog::title().as_str(), "Über PlanoraCAD");
    let mut all = vec![
        about_dialog::version_line(),
        about_dialog::license_line(),
        about_dialog::sources_heading(),
    ];
    all.extend(about_dialog::sources().iter().map(|s| s.to_string()));
    assert_eq!(about_dialog::sources().len(), 4);
    for t in &all {
        assert!(t.chars().count() <= 60, "kurz genug: {t}");
        for tech in ["TTF", "crate", "::", "Cargo", "bytes", "px"] {
            assert!(!t.contains(tech), "{t} enthält {tech}");
        }
    }
    let running = planora_app::running_version();
    assert_eq!(
        about_dialog::version_line(),
        format!("Version {} ({})", running, running.channel().label())
    );
}

#[test]
fn about_dialog_fits_the_smallest_window() {
    let c = context();
    let mut app = new_app();
    open_about(&c, &mut app, SMALL);
    settle(&c, &mut app, SMALL);
    let id = egui::Id::unique(about_dialog::title().as_str());
    let rect = c.memory(|m| m.area_rect(id)).expect("Dialog gezeigt");
    let window = Rect::from_min_size(Pos2::ZERO, SMALL);
    assert!(window.contains_rect(rect), "{rect:?} im Fenster");
    assert!(
        (rect.width() - DialogSize::Normal.width()).abs() < 0.5,
        "Normalbreite: {rect:?}"
    );
}

/// Das Zeichen im oberen Feld (falls gezeigt) und das Feld.
fn top_icon(shot: &Shot, top: Rect) -> Option<Rect> {
    let small: Vec<Rect> = shot
        .images
        .iter()
        .copied()
        .filter(|r| top.contains_rect(*r))
        .collect();
    assert!(small.len() <= 1, "höchstens ein Zeichen: {small:?}");
    small.first().copied()
}

/// Rechter Rand des „Neuer Tab“-Zeichens.
fn plus_right(shot: &Shot) -> f32 {
    shot.texts
        .iter()
        .find(|t| t.0 == icons::glyph(Icon::NewTab).to_string())
        .expect("Neuer Tab")
        .1
        .right()
}

/// Alles in der Zeile liegt im Feld, mit dem Rand wie links (kein Rollen nötig).
fn assert_no_scroll(shot: &Shot, top: Rect, what: &str) {
    let margin = shot.rect("Datei").unwrap().left() - top.left();
    let icon = top_icon(shot, top);
    let margin = icon.map_or(margin, |i| i.left() - top.left());
    assert!(
        plus_right(shot) + margin <= top.right() + 0.5,
        "{what}: „+“ passt nicht: {} in {top:?}",
        plus_right(shot)
    );
}

#[test]
fn small_icon_is_shown_only_when_the_whole_field_fits() {
    // Großes Fenster (1920 × 1080; mit dem Menü „Prüfen“ reicht 1400 nicht mehr): Zeichen da,
    // links vom Menü, 24 Punkte, nichts rollt.
    let c = context();
    let mut app = new_app();
    let shot = settle(&c, &mut app, FULL);
    let top = field(&c, "oben");
    let icon = top_icon(&shot, top).expect("Zeichen im großen Fenster");
    assert!(
        (icon.width() - logo::SMALL_SIZE).abs() < 0.5
            && (icon.height() - logo::SMALL_SIZE).abs() < 0.5,
        "Größe {icon:?}"
    );
    assert_eq!(logo::SMALL_SIZE, 24.0);
    assert!(icon.right() <= shot.rect("Datei").unwrap().left());
    assert_no_scroll(&shot, top, "1920x1080");

    // Mittleres und kleines Fenster ([`NARROW`], seit dem Menü „Auswählen“ statt 800): kein
    // Zeichen, das Feld wie vor dem Logo, „+“ passt.
    for size in [MID, NARROW] {
        let c = context();
        let mut app = new_app();
        let shot = settle(&c, &mut app, size);
        let top = field(&c, "oben");
        let window = Rect::from_min_size(Pos2::ZERO, size);
        assert!(window.contains_rect(top), "{size:?}: oben {top:?}");
        assert!(top_icon(&shot, top).is_none(), "{size:?}: kein Zeichen");
        assert_no_scroll(&shot, top, &format!("{size:?}"));
        for t in ["Datei", "Ansicht", "Unbenannt 1"] {
            let r = shot
                .rect(t)
                .unwrap_or_else(|| panic!("{size:?}: {t} fehlt"));
            assert!(top.contains_rect(r), "{size:?}: {t} {r:?} in {top:?}");
        }
    }
}

/// Viele offene Tabs verdrängen das Programmzeichen nicht: Die Tabs rollen, Zeichen, Menüs und
/// „Neu“ bleiben an ihrem Platz.
#[test]
fn many_tabs_leave_the_small_icon_and_the_menus_alone() {
    let c = context();
    let mut app = new_app();
    let one = settle(&c, &mut app, FULL);
    let top = field(&c, "oben");
    let offset = |shot: &Shot, top: Rect, text: &str| {
        let r = shot.rect(text).unwrap_or_else(|| panic!("{text} fehlt"));
        assert!(top.contains_rect(r), "{text}: {r:?} in {top:?}");
        r.left() - top.left()
    };
    let help = planora_app::app::help_menu_title();
    let before = (offset(&one, top, "Datei"), offset(&one, top, &help));
    for tabs in 2..=30 {
        app.ws_mut().new_tab();
        // Bis die Leiste zum neuen Tab gerollt ist.
        for _ in 0..10 {
            settle(&c, &mut app, FULL);
        }
        let shot = settle(&c, &mut app, FULL);
        let top = field(&c, "oben");
        assert!(top_icon(&shot, top).is_some(), "{tabs} Tabs: kein Zeichen");
        assert_no_scroll(&shot, top, &format!("{tabs} Tabs"));
        let now = (offset(&shot, top, "Datei"), offset(&shot, top, &help));
        assert!(
            (now.0 - before.0).abs() < 0.5 && (now.1 - before.1).abs() < 0.5,
            "{tabs} Tabs: {before:?} {now:?}"
        );
        // Der aktive (neueste) Tab ist ins Bild gerollt.
        let name = app.ws().active_tab().title();
        let tab = shot.rect(&name).expect("aktiver Tab");
        assert!(top.contains_rect(tab), "{tabs} Tabs: {tab:?} in {top:?}");
    }
}

#[test]
fn icon_rule_is_consistent_around_the_threshold() {
    // Reine Regel: genau an der Grenze passt es noch, einen Punkt darunter nicht.
    let lead = logo::SMALL_SIZE + 8.0;
    let between = planora_app::shell::between_columns(1200.0);
    assert!(planora_app::shell::top_icon_fits(
        1200.0,
        between - lead,
        lead
    ));
    assert!(!planora_app::shell::top_icon_fits(
        1200.0,
        between - lead + 1.0,
        lead
    ));
    assert!(planora_app::shell::top_icon_fits(1400.0, 536.0, lead));
    assert!(!planora_app::shell::top_icon_fits(1100.0, 536.0, lead));
    assert!(!planora_app::shell::top_icon_fits(800.0, 536.0, lead));

    // Im Fenster: mit einem und mit mehreren Tabs. Ist das Zeichen da, ist „Neu“ ganz zu sehen;
    // ist es nicht da, ist das Feld wie ohne Logo. Bis zwei Tabs steigt die Grenze, weitere Tabs
    // rollen. Je Tabzahl gibt es genau einen Übergang (erst ohne, dann mit Zeichen).
    for tabs in [1usize, 2, 4] {
        let mut shown = Vec::new();
        for w in (800..=2000).step_by(25) {
            let size = vec2(w as f32, 900.0);
            let c = context();
            let mut app = new_app();
            for _ in 1..tabs {
                app.ws_mut().new_tab();
            }
            let shot = settle(&c, &mut app, size);
            let top = field(&c, "oben");
            let icon = top_icon(&shot, top);
            if icon.is_some() {
                assert_no_scroll(&shot, top, &format!("{tabs} Tabs, Breite {w}"));
            }
            shown.push(icon.is_some());
        }
        let changes = shown.windows(2).filter(|p| p[0] != p[1]).count();
        assert!(!shown[0], "{tabs} Tabs: bei 800 kein Zeichen");
        assert!(*shown.last().unwrap(), "{tabs} Tabs: bei 2000 ein Zeichen");
        assert_eq!(changes, 1, "{tabs} Tabs: ein Übergang: {shown:?}");
    }
}

#[test]
fn top_field_keeps_its_width_rules_with_the_icon() {
    // Mit dem Zeichen reicht das Feld bei der kleinsten passenden Fensterbreite ([`NARROW`]; bis
    // TP 7 800 Punkte, seit dem Menü „Auswählen“ 867) noch für Menü und einen Tab, und es
    // überlappt kein anderes Feld.
    let c = context();
    let mut app = new_app();
    settle(&c, &mut app, NARROW);
    let top = field(&c, "oben");
    assert!(
        top.width() <= NARROW.x - 2.0 * planora_app::shell::SHELL_INSET + 0.5,
        "{top:?}"
    );
    // Das letzte Menü ist „Hilfe“.
    let menu_right = {
        let shot = settle(&c, &mut app, NARROW);
        shot.rect(&planora_app::app::help_menu_title())
            .unwrap()
            .right()
    };
    // Menü samt Zeichen und einem Rest für Tabs (mindestens 120 Punkte) passen hinein.
    assert!(
        menu_right + 120.0 <= top.right() + 0.5,
        "{menu_right} {top:?}"
    );
    for (name, r) in shell_panels::field_rects(&c) {
        if name != "oben" {
            assert!(!r.intersects(top), "{name} {r:?} überlappt {top:?}");
        }
    }
}
