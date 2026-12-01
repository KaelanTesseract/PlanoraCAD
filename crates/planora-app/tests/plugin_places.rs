//! Plug-ins Etappe 4, Task 5: Befehle der Plug-ins an ihren Plätzen (`command.places`) im Menü
//! „Erzeugen“/„Einfügen“/„Prüfen“, in der Modell-Leiste und im Kontextmenü eines Körpers.
//! Ohne Plug-ins bleiben Menüs und Leiste unverändert. `test-faelle` hat `platz-erstellen`
//! (menu.create, toolbar.create), `platz-erstellen-2` (menu.create), `platz-pruefen`
//! (toolbar.inspect), `platz-koerper` (tree.body) und `platz-unbekannt` (nur menu.addins).

mod common;

use common::plugin_rig::{Rig, rig, rig_mit, rig_modellrecht, rig_ohne_plugins};
use egui::{Event, Modifiers, PointerButton, Pos2, Rect};
use planora_app::workspace::Workspace;
use planora_app::{app, shell_panels};

type MenuFn = fn(&mut egui::Ui, &mut Workspace);

/// Die Texte eines Menüs in Zeichenreihenfolge.
fn menu_labels(r: &mut Rig, menu: MenuFn) -> Vec<String> {
    let mut last = Vec::new();
    for _ in 0..2 {
        let ws = r.app.ws_mut();
        let out = r.ctx.run_ui(common::plugin_rig::raw(Vec::new()), |ui| {
            menu(ui, ws);
        });
        last = common::plugin_rig::texts(&out)
            .0
            .into_iter()
            .map(|(t, _)| t)
            .collect();
        out.drop_without_applying_deltas();
    }
    last
}

/// Gesperrt-Zustand des Eintrags `label` in einem Menü (über AccessKit).
fn menu_disabled(r: &mut Rig, menu: MenuFn, label: &str) -> bool {
    r.ctx.enable_accesskit();
    let mut found = None;
    for _ in 0..2 {
        let ws = r.app.ws_mut();
        let mut out = r.ctx.run_ui(common::plugin_rig::raw(Vec::new()), |ui| {
            menu(ui, ws);
        });
        if let Some(u) = out.platform_output.accesskit_update.take() {
            for (_, n) in &u.nodes {
                if n.label().is_some_and(|l| l.contains(label)) {
                    found = Some(n.is_disabled());
                }
            }
        }
        out.drop_without_applying_deltas();
    }
    found.unwrap_or_else(|| panic!("Eintrag {label}"))
}

/// Klickt den Eintrag `label` des Menüs an und liefert die Meldungen danach.
fn menu_click(r: &mut Rig, menu: MenuFn, label: &str) -> Vec<String> {
    let mut at = None;
    for _ in 0..2 {
        let ws = r.app.ws_mut();
        let out = r.ctx.run_ui(common::plugin_rig::raw(Vec::new()), |ui| {
            menu(ui, ws);
        });
        at = common::plugin_rig::texts(&out).rect_of(label);
        out.drop_without_applying_deltas();
    }
    let at = at.unwrap_or_else(|| panic!("Eintrag {label}")).center();
    let b = |pressed| Event::PointerButton {
        pos: at,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::default(),
    };
    for events in [vec![Event::PointerMoved(at)], vec![b(true)], vec![b(false)]] {
        let ws = r.app.ws_mut();
        let out = r.ctx.run_ui(common::plugin_rig::raw(events), |ui| {
            menu(ui, ws);
        });
        out.drop_without_applying_deltas();
    }
    let mut seen = Vec::new();
    for _ in 0..4 {
        r.frame(Vec::new());
        seen.extend(r.ws().active_tab().state.message.clone());
    }
    seen
}

/// Die Texte, die beim Überfahren des Eintrags `label` erscheinen (Hinweis des gesperrten Eintrags).
fn menu_hover_texts(r: &mut Rig, menu: MenuFn, label: &str) -> Vec<String> {
    let mut at = None;
    for _ in 0..2 {
        let ws = r.app.ws_mut();
        let out = r
            .ctx
            .run_ui(common::plugin_rig::raw(Vec::new()), |ui| menu(ui, ws));
        at = common::plugin_rig::texts(&out).rect_of(label);
        out.drop_without_applying_deltas();
    }
    let at = at.unwrap_or_else(|| panic!("Eintrag {label}")).center();
    let mut seen = Vec::new();
    for i in 0..8 {
        let ws = r.app.ws_mut();
        let events = if i == 0 {
            vec![Event::PointerMoved(at)]
        } else {
            Vec::new()
        };
        let mut raw = common::plugin_rig::raw(events);
        raw.time = Some(f64::from(i) * 0.3);
        let out = r.ctx.run_ui(raw, |ui| menu(ui, ws));
        seen = common::plugin_rig::texts(&out)
            .0
            .into_iter()
            .map(|(t, _)| t)
            .collect();
        out.drop_without_applying_deltas();
    }
    seen
}

fn tasten(r: &mut Rig, at: Pos2, button: PointerButton) -> Vec<String> {
    let b = |pressed| Event::PointerButton {
        pos: at,
        button,
        pressed,
        modifiers: Modifiers::default(),
    };
    let mut seen = Vec::new();
    for events in [
        vec![Event::PointerMoved(at)],
        vec![b(true)],
        vec![b(false)],
        Vec::new(),
        Vec::new(),
    ] {
        r.frame(events);
        seen.extend(r.ws().active_tab().state.message.clone());
    }
    seen
}

fn hat(m: &[String], text: &str) -> bool {
    m.iter().any(|t| t.ends_with(text))
}

/// Beschriftungen und Rechtecke der Modell-Leiste nach einigen Bildern.
fn leiste(r: &mut Rig) -> Vec<(String, Rect)> {
    r.settle();
    shell_panels::bottom_buttons(&r.ctx)
}

#[test]
fn builtin_menus_unchanged_without_places() {
    // Ein Plug-in ohne Plätze (beispiel-hallo) ändert die Menüs nicht.
    for menu in [
        app::create_menu as MenuFn,
        app::insert_menu as MenuFn,
        app::inspect_menu as MenuFn,
    ] {
        let leer = menu_labels(&mut rig_ohne_plugins(), menu);
        let hallo = menu_labels(&mut rig_mit(&["beispiel-hallo"]), menu);
        assert!(!leer.is_empty());
        assert_eq!(leer, hallo);
    }
}

#[test]
fn builtin_toolbar_unchanged_without_places() {
    let mut leer = rig_ohne_plugins();
    let mut hallo = rig_mit(&["beispiel-hallo"]);
    assert_eq!(leiste(&mut leer), leiste(&mut hallo));
}

#[test]
fn placed_commands_at_end_of_create() {
    let leer = menu_labels(&mut rig_ohne_plugins(), app::create_menu);
    let l = menu_labels(&mut rig(), app::create_menu);
    assert_eq!(&l[..leer.len()], &leer[..]);
    // Zwei Befehle von test-faelle an menu.create: ein Untermenü mit dem Plug-in-Namen.
    assert!(l[leer.len()..].iter().any(|t| t == "Test-Fälle"), "{l:?}");
    assert!(!l.iter().any(|t| t == "Platz Erstellen"), "{l:?}");
}

#[test]
fn toolbar_create_button_runs() {
    let mut r = rig();
    let knoepfe = leiste(&mut r);
    let (_, rect) = knoepfe
        .iter()
        .find(|(t, _)| t == "Platz Erstellen")
        .unwrap_or_else(|| panic!("Knopf: {knoepfe:?}"));
    let m = tasten(&mut r, rect.center(), PointerButton::Primary);
    assert!(hat(&m, "befehl platz-erstellen"), "{m:?}");
}

#[test]
fn toolbar_inspect_falls_back_to_menu() {
    let mut r = rig();
    let knoepfe = leiste(&mut r);
    assert!(!knoepfe.iter().any(|(t, _)| t == "Platz Prüfen"));
    let l = menu_labels(&mut r, app::inspect_menu);
    assert!(l.iter().any(|t| t == "Platz Prüfen"), "{l:?}");
}

#[test]
fn inspect_fallback_no_duplicate() {
    // `platz-erstellen-2` hat nur menu.create: nie unter „Prüfen“; `platz-pruefen` genau einmal.
    let mut r = rig();
    let l = menu_labels(&mut r, app::inspect_menu);
    assert_eq!(
        l.iter().filter(|t| *t == "Platz Prüfen").count(),
        1,
        "{l:?}"
    );
    assert!(!l.iter().any(|t| t == "Platz Erstellen 2"), "{l:?}");
}

#[test]
fn placed_inspect_command_runs() {
    let mut r = rig();
    let m = menu_click(&mut r, app::inspect_menu, "Platz Prüfen");
    assert!(hat(&m, "befehl platz-pruefen"), "{m:?}");
}

#[test]
fn body_menu_needs_model_read() {
    // Ohne das Recht: der Eintrag ist gesperrt.
    let mut r = rig_modellrecht(false);
    let name = körper(&mut r);
    let rect = zeile(&mut r, &name);
    let m = tasten(&mut r, rect.center(), PointerButton::Secondary);
    drop(m);
    let shot = r.frame(Vec::new());
    let eintrag = shot.rect_of("Platz Körper").expect("Eintrag im Menü");
    let m = tasten(&mut r, eintrag.center(), PointerButton::Primary);
    assert!(!hat(&m, "kontext"), "gesperrt, kein Aufruf: {m:?}");

    // Mit dem Recht: Klick ruft den Befehl mit der Kennung des Körpers (die Kennung des Features,
    // das ihn angelegt hat; bei diesem einfachen Körper ist sie zugleich die Spitze).
    let mut r = rig_modellrecht(true);
    let name = körper(&mut r);
    let tip = r.ws().active_tab().state.document.body_tips()[0].0;
    let rect = zeile(&mut r, &name);
    tasten(&mut r, rect.center(), PointerButton::Secondary);
    let shot = r.frame(Vec::new());
    let eintrag = shot.rect_of("Platz Körper").expect("Eintrag im Menü");
    let m = tasten(&mut r, eintrag.center(), PointerButton::Primary);
    assert!(hat(&m, &format!("kontext None Some({tip})")), "{m:?}");
}

#[test]
fn no_body_entry_without_commands() {
    let mut r = rig_ohne_plugins();
    let name = körper(&mut r);
    let rect = zeile(&mut r, &name);
    tasten(&mut r, rect.center(), PointerButton::Secondary);
    let shot = r.frame(Vec::new());
    assert!(shot.rect_of("Platz Körper").is_none());
}

#[test]
fn open_sketch_locks_placed_entries() {
    let mut r = rig();
    assert!(!menu_disabled(&mut r, app::inspect_menu, "Platz Prüfen"));
    assert!(!menu_disabled(&mut r, app::create_menu, "Test-Fälle"));
    let state = &mut r.ws_mut().active_tab_mut().state;
    let sk = state
        .add_sketch(planora_feature::SketchPlane::Standard(
            planora_app::state::StandardPlane::XY,
        ))
        .unwrap();
    state.open_sketch(sk).unwrap();
    // Wie der Aufruf aus dem Menü: ein Plug-in ändert bei offener Skizze das Dokument nicht.
    assert!(menu_disabled(&mut r, app::inspect_menu, "Platz Prüfen"));
    assert!(menu_disabled(&mut r, app::create_menu, "Test-Fälle"));
    // Der Grund steht beim Überfahren, wie bei den eingebauten Einträgen.
    let hover = menu_hover_texts(&mut r, app::inspect_menu, "Platz Prüfen");
    let why = planora_i18n::tr!("plugin-doc-sketch-open");
    assert!(hover.iter().any(|t| t.contains(&why)), "{hover:?}");
    let m = menu_click(&mut r, app::inspect_menu, "Platz Prüfen");
    assert!(!hat(&m, "befehl platz-pruefen"), "{m:?}");
}

#[test]
fn addins_menu_keeps_unplaced_and_unknown_commands() {
    let mut r = rig();
    let run = |r: &mut Rig, events: Vec<Event>| {
        let ws = r.app.ws_mut();
        // Hohes Fenster: das Untermenü hat über 40 Einträge und rollt sonst.
        let mut raw = common::plugin_rig::raw(events);
        raw.screen_rect = Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(1920.0, 4000.0)));
        let out = r.ctx.run_ui(raw, |ui| {
            ws.plugins.addins_menu(ui, true, None);
        });
        let shot = common::plugin_rig::texts(&out);
        out.drop_without_applying_deltas();
        shot
    };
    run(&mut r, Vec::new());
    let at = run(&mut r, Vec::new())
        .rect_of("Test-Fälle")
        .expect("Untermenü")
        .center();
    let b = |pressed| Event::PointerButton {
        pos: at,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::default(),
    };
    run(&mut r, vec![Event::PointerMoved(at)]);
    run(&mut r, vec![b(true)]);
    run(&mut r, vec![b(false)]);
    let mut shot = run(&mut r, Vec::new());
    for _ in 0..3 {
        shot = run(&mut r, Vec::new());
    }
    let names: Vec<&str> = shot.0.iter().map(|(t, _)| t.as_str()).collect();
    assert!(names.contains(&"Platz unbekannt"), "{names:?}");
    assert!(names.contains(&"Kontext"), "{names:?}");
    // Was an anderen Plätzen steht, gehört nicht in dieses Menü.
    assert!(shot.rect_of("Platz Erstellen").is_none());
    assert!(shot.rect_of("Platz Körper").is_none());
    // Auch ein versteckter Befehl nicht.
    assert!(shot.rect_of("Platz versteckt").is_none(), "{names:?}");
}

/// Der Platz `hidden`: der Befehl steht in keinem Menü und nicht in der Tastenbelegung, ist aber
/// über `run_command_in` (Kontextmenü, Statusknopf) ausführbar.
#[test]
fn hidden_command_is_nowhere_but_runs() {
    let mut r = rig();
    r.settle();
    for menu in [
        app::inspect_menu as MenuFn,
        app::create_menu,
        app::insert_menu,
    ] {
        let labels = menu_labels(&mut r, menu);
        assert!(!hat(&labels, "Platz versteckt"), "{labels:?}");
    }
    let ids = r.ws().keymap.plugin_ids();
    assert!(
        ids.iter().any(|i| i.ends_with(".platz-erstellen")),
        "Gegenprobe: {ids:?}"
    );
    assert!(
        !ids.iter().any(|i| i.ends_with(".platz-versteckt")),
        "{ids:?}"
    );
    let ctx = planora_plugin_host::runtime::CommandContext {
        workspace: None,
        target: None,
    };
    planora_app::plugin_document::run_command_in(
        r.ws_mut(),
        "planora.test-faelle",
        "platz-versteckt",
        ctx,
    );
    r.settle();
    let texte: Vec<String> = r
        .ws()
        .plugins
        .status
        .history()
        .map(|e| e.text.clone())
        .collect();
    assert!(hat(&texte, "befehl platz-versteckt"), "{texte:?}");
}

#[test]
fn read_only_locks_placed_entries() {
    let mut r = rig();
    r.ws_mut().active_tab_mut().read_only = true;
    assert!(menu_disabled(&mut r, app::inspect_menu, "Platz Prüfen"));
}

/// Legt einen Quader an und liefert den Namen seiner Zeile im Baum.
fn körper(r: &mut Rig) -> String {
    let tab = r.ws_mut().active_tab_mut();
    tab.state.create_box(glam::DVec3::splat(10.0)).unwrap();
    tab.observe_history(false);
    let name = tab.state.bodies[0].name.clone();
    r.settle();
    name
}

fn zeile(r: &mut Rig, name: &str) -> Rect {
    r.settle()
        .rect_of(name)
        .unwrap_or_else(|| panic!("Zeile {name}"))
}

/// E4-007: Zwei Einträge mit gleicher Beschriftung (aus verschiedenen Plug-ins oder Befehlen)
/// haben je ihre eigene Bedienkennung; sie hängt von Plug-in und Befehl ab, nicht von der
/// Beschriftung. Beide sind einzeln anklickbar.
#[test]
fn same_label_places_have_own_ids() {
    let ctx = egui::Context::default();
    let mut ids = Vec::new();
    let mut clicked = Vec::new();
    let mut at = Vec::new();
    for pass in 0..3 {
        let events = match pass {
            // Zweiter Durchlauf: Klick auf den zweiten Eintrag.
            2 => {
                let p = at[1];
                let b = |pressed| Event::PointerButton {
                    pos: p,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::default(),
                };
                vec![Event::PointerMoved(p), b(true), b(false)]
            }
            _ => Vec::new(),
        };
        ids.clear();
        at.clear();
        let out = ctx.run_ui(common::plugin_rig::raw(events), |ui| {
            for ident in ["planora.eins/mach", "planora.zwei/mach"] {
                let r = planora_app::plugin_places::menu_entry(ui, ident, None, "Gleich", "", true);
                ids.push(r.id);
                at.push(r.rect.center());
                if r.clicked() {
                    clicked.push(ident);
                }
            }
        });
        out.drop_without_applying_deltas();
    }
    assert_ne!(ids[0], ids[1], "gleiche Bedienkennung trotz anderem Befehl");
    assert_eq!(
        clicked,
        ["planora.zwei/mach"],
        "nur der zweite wurde geklickt"
    );
}
