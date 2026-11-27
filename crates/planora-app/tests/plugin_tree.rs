//! Plug-ins Etappe 2, Task 6: Baumknoten der Plug-ins im Modellbrowser. Wurzel mit dem Namen des
//! Plug-ins, Zwischenspeicher je (Tab, Plug-in) mit Neuabfrage nach `commit`, Rückgängig und
//! Tab-Wechsel, Auge (`set-visible`), Rechtsklick-Befehle, ausgefallene Plug-ins ohne Baum.
//!
//! Das Test-Plug-in `test-faelle` (Befehl `baum-plus`: Zähler im Abschnitt, `tree()` zeigt ihn)
//! wird in Temp-Fundorte installiert; Konfiguration und Projektverzeichnis liegen in Temp.

mod common;

use egui::{Event, Modifiers, PointerButton, Pos2, Rect, vec2};
use planora_app::plugin_document::{self, PluginTreeNode};
use planora_app::plugins::{self, Plugins};
use planora_app::project_actions::{ProjectsUi, create_project, open_node};
use planora_app::workspace::{Prompt, Workspace};
use planora_app::{browser, fonts, theme};
use planora_feature::PluginSection;
use planora_plugin_host::EntryState;
use planora_plugin_host::package::Package;
use planora_plugin_host::places::{self as plugin_places, Places};
use planora_project::config::Config;
use planora_project::docstore::{DocStore, LockMode};
use planora_project::library::{Library, NodePath};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

const FAELLE: &str = "planora.test-faelle";

/// Fundorte in Temp mit `test-faelle`.
fn orte(root: &Path) -> Places {
    let p = Places {
        bundled: vec![root.join("mitgeliefert")],
        user: root.join("benutzer"),
        cache: root.join("cache"),
    };
    let file = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../planora-plugin-host/tests/data/test-faelle.pcplugin");
    let pkg = Package::read(&std::fs::read(file).unwrap()).unwrap();
    plugin_places::install(&p, &pkg, None).unwrap();
    p
}

/// Arbeitsbereich mit Projektverzeichnis und Konfiguration in Temp und laufendem `test-faelle`.
fn arbeitsbereich(name: &str) -> (Workspace, egui::Context, PathBuf) {
    planora_i18n::set_global(planora_i18n::german());
    let root = common::temp_root(&format!("planora-plugtree-{name}"));
    let mut ws = Workspace::new(
        Some(Library::open(&root.join("projekte")).unwrap()),
        Config::default(),
    );
    std::fs::create_dir_all(root.join("cfg")).unwrap();
    ws.config_path = root.join("cfg").join("config.json");
    ws.plugins = Plugins::new(orte(&root.join("plugins")), &ws.config);
    ws.plugins.host.set_language("de");
    let ctx = egui::Context::default();
    ctx.set_fonts(fonts::definitions());
    theme::apply(&ctx, true);
    warten(&mut ws, &ctx);
    assert_eq!(state(&ws), EntryState::Running);
    (ws, ctx, root)
}

fn state(ws: &Workspace) -> EntryState {
    ws.plugins
        .host
        .entries()
        .iter()
        .find(|e| e.id == FAELLE)
        .unwrap()
        .state
        .clone()
}

/// Ein Bild der Plug-ins ([`plugins::show`]).
fn bild(ws: &mut Workspace, ctx: &egui::Context) {
    let raw = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1920.0, 1080.0))),
        ..Default::default()
    };
    let out = ctx.run_ui(raw, |ui| plugins::show(ui.ctx(), ws));
    out.drop_without_applying_deltas();
}

/// Bilder, bis kein Plug-in mehr lädt (höchstens 60 s).
fn warten(ws: &mut Workspace, ctx: &egui::Context) {
    let start = Instant::now();
    loop {
        bild(ws, ctx);
        let busy = ws
            .plugins
            .host
            .entries()
            .iter()
            .any(|e| e.state == EntryState::Loading);
        if !busy {
            return;
        }
        assert!(start.elapsed() < Duration::from_secs(60), "lädt zu lange");
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Ein Browserbild des aktiven Tabs mit `events`; liefert die gezeichneten Texte mit Lage. Danach
/// ein Durchgang der Plug-ins (gibt Klicks an sie weiter und frischt den Baum auf).
fn browser_bild(
    ws: &mut Workspace,
    ctx: &egui::Context,
    zeit: &mut f64,
    events: Vec<Event>,
) -> Vec<common::Seen> {
    *zeit += 0.05;
    let raw = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1920.0, 1080.0))),
        time: Some(*zeit),
        events,
        ..Default::default()
    };
    // Browser und Plug-ins im selben Durchgang: egui merkt sich, was unter der Maus lag.
    let out = ctx.run_ui(raw, |ui| {
        browser::show(ui, &mut ws.active_tab_mut().state);
        plugins::show(ui.ctx(), ws);
    });
    let seen = common::collect_seen(&out.shapes);
    out.drop_without_applying_deltas();
    seen
}

fn knopf(pos: Pos2, button: PointerButton, pressed: bool) -> Event {
    Event::PointerButton {
        pos,
        button,
        pressed,
        modifiers: Modifiers::NONE,
    }
}

/// Klick mit `button` an `pos` (Bewegen, Drücken, Loslassen, ein Bild danach); liefert die
/// Meldungen der Plug-ins in der Statuszeile während des Klicks.
fn klick(
    ws: &mut Workspace,
    ctx: &egui::Context,
    zeit: &mut f64,
    pos: Pos2,
    b: PointerButton,
) -> Vec<String> {
    let mut meldungen = Vec::new();
    for events in [
        vec![Event::PointerMoved(pos)],
        vec![knopf(pos, b, true)],
        vec![knopf(pos, b, false)],
        vec![],
    ] {
        ws.active_tab_mut().state.message = None;
        browser_bild(ws, ctx, zeit, events);
        meldungen.extend(ws.active_tab().state.message.clone());
    }
    meldungen
}

/// Die Zeilen der Plug-ins im aktiven Tab: (Beschriftung, Tiefe, Wurzel).
fn zeilen(ws: &Workspace) -> Vec<(String, u16, bool)> {
    ws.active_tab()
        .state
        .plugin_nodes
        .iter()
        .map(|n| (n.label.clone(), n.depth, n.root))
        .collect()
}

fn knoten<'a>(ws: &'a Workspace, label: &str) -> &'a PluginTreeNode {
    ws.active_tab()
        .state
        .plugin_nodes
        .iter()
        .find(|n| n.label == label)
        .unwrap_or_else(|| panic!("Knoten „{label}“ fehlt: {:?}", zeilen(ws)))
}

/// Klappt alle Zweige der Plug-in-Bäume auf (sie starten zugeklappt).
fn alles_auf(ws: &mut Workspace) {
    let keys: Vec<u64> = ws
        .active_tab()
        .state
        .plugin_nodes
        .iter()
        .filter(|n| n.has_children)
        .map(|n| n.fold)
        .collect();
    ws.active_tab_mut().state.plugin_tree_open.extend(keys);
}

fn abrufe(ws: &Workspace) -> u64 {
    ws.plugins.document.tree.fetches()
}

/// Ein gespeichertes Dokument „Teil“, dessen neueste Version den Abschnitt `id` hat; der Tab
/// ist wieder zu.
fn dokument_mit(ws: &mut Workspace, id: &str, schema: u32, bytes: &[u8]) -> NodePath {
    let mut st = ProjectsUi::default();
    let p = create_project(ws, &mut st, "P").unwrap();
    let doc = ws.save_as(&p, "Teil", "").unwrap();
    ws.close_tab(ws.tab_for_path(&doc).unwrap());
    let dir = ws.library.as_ref().unwrap().document_dir(&doc).unwrap();
    let (mut store, _) = DocStore::open(&dir, LockMode::Acquire).unwrap();
    let mut snap = store.load_version(1).unwrap();
    snap.plugin_sections.insert(
        id.into(),
        Arc::new(PluginSection::new(schema, bytes.to_vec())),
    );
    store.save(None, &snap, "", None).unwrap();
    doc
}

fn hinweis(ws: &mut Workspace) -> String {
    match ws.prompt.take() {
        Some(Prompt::Notice(m)) => m,
        other => panic!("Hinweis erwartet, war {other:?}"),
    }
}

#[test]
fn root_node_shows_plugin_name() {
    let (mut ws, ctx, _root) = arbeitsbereich("wurzel");
    // Ohne Befehle zeigt `test-faelle` seine Vorgabe-Knoten: Wurzel mit dem Namen, darunter zwei.
    assert_eq!(
        zeilen(&ws),
        vec![
            ("Test-Fälle".to_string(), 0, true),
            ("wurzel".to_string(), 1, false),
            ("kind".to_string(), 2, false),
        ]
    );
    assert!(knoten(&ws, "wurzel").has_children);
    // Ein Befehl, den das Plug-in nicht angemeldet hat, steht nicht im Menü.
    assert!(knoten(&ws, "wurzel").commands.is_empty());
    let mut zeit = 0.0;
    alles_auf(&mut ws);
    let texte: Vec<String> = browser_bild(&mut ws, &ctx, &mut zeit, vec![])
        .into_iter()
        .map(|s| s.text)
        .collect();
    for t in ["Test-Fälle", "wurzel", "kind"] {
        assert!(texte.iter().any(|x| x == t), "{t}: {texte:?}");
    }
    // Die eingebauten Knoten stehen vor dem der Plug-ins.
    let pos = |t: &str| texte.iter().position(|x| x == t).unwrap();
    assert!(pos("Ursprung") < pos("Test-Fälle"), "{texte:?}");
    // Nie in jedem Bild: viele Bilder, ein Abruf.
    let n = abrufe(&ws);
    for _ in 0..10 {
        browser_bild(&mut ws, &ctx, &mut zeit, vec![]);
    }
    assert_eq!(abrufe(&ws), n);
}

#[test]
fn plugin_root_starts_open_and_stays_closed() {
    let (mut ws, ctx, _root) = arbeitsbereich("wurzel-auf");
    let mut zeit = 0.0;
    let texte = |ws: &mut Workspace, ctx: &egui::Context, zeit: &mut f64| -> Vec<String> {
        browser_bild(ws, ctx, zeit, vec![])
            .into_iter()
            .map(|s| s.text)
            .collect()
    };
    // Ohne Zutun: Wurzel aufgeklappt (ihre Knoten stehen da), tiefere Zweige zu.
    let t = texte(&mut ws, &ctx, &mut zeit);
    assert!(t.iter().any(|x| x == "Test-Fälle"), "{t:?}");
    assert!(t.iter().any(|x| x == "wurzel"), "{t:?}");
    assert!(!t.iter().any(|x| x == "kind"), "{t:?}");
    // Der Nutzer klappt die Wurzel zu: sie bleibt zu.
    let key = knoten(&ws, "Test-Fälle").fold;
    browser::toggle_plugin_fold(&mut ws.active_tab_mut().state, key);
    for _ in 0..3 {
        let t = texte(&mut ws, &ctx, &mut zeit);
        assert!(t.iter().any(|x| x == "Test-Fälle"), "{t:?}");
        assert!(!t.iter().any(|x| x == "wurzel"), "{t:?}");
    }
    browser::toggle_plugin_fold(&mut ws.active_tab_mut().state, key);
    let t = texte(&mut ws, &ctx, &mut zeit);
    assert!(t.iter().any(|x| x == "wurzel"), "{t:?}");
}

#[test]
fn plugin_message_keeps_its_level() {
    let (mut ws, ctx, _root) = arbeitsbereich("meldungsstufe");
    // Die Meldungen aus `init` (Schreibversuch, Umgebung) stehen noch in der Statuszeile.
    let state = &mut ws.active_tab_mut().state;
    state.plugin_message = None;
    state.message = None;
    plugin_document::run_command(&mut ws, FAELLE, "fehler");
    let start = Instant::now();
    while ws.active_tab().state.plugin_message.is_none() && start.elapsed().as_secs() < 30 {
        bild(&mut ws, &ctx);
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let st = &ws.active_tab().state;
    let (text, level) = st.plugin_message.clone().expect("keine Meldung");
    assert_eq!(Some(&text), st.message.as_ref());
    assert_eq!(level, planora_plugin_host::runtime::Level::Error);
}

#[test]
fn tree_refreshes_after_commit() {
    let (mut ws, ctx, _root) = arbeitsbereich("commit");
    plugin_document::run_command(&mut ws, FAELLE, "baum-plus");
    bild(&mut ws, &ctx);
    assert_eq!(knoten(&ws, "Zähler 1").depth, 1);
    let n = abrufe(&ws);
    for _ in 0..5 {
        bild(&mut ws, &ctx);
    }
    assert_eq!(abrufe(&ws), n, "ohne Änderung kein neuer Abruf");
    plugin_document::run_command(&mut ws, FAELLE, "baum-plus");
    bild(&mut ws, &ctx);
    assert_eq!(knoten(&ws, "Zähler 2").depth, 1);
    assert_eq!(abrufe(&ws), n + 1);
    // Rückgängig und Wiederholen ziehen den Baum mit.
    ws.active_tab_mut().undo().unwrap();
    bild(&mut ws, &ctx);
    knoten(&ws, "Zähler 1");
    ws.active_tab_mut().redo().unwrap();
    bild(&mut ws, &ctx);
    knoten(&ws, "Zähler 2");
    // Zurück bis zum Anfang: kein Abschnitt, kein Knoten, keine Wurzel.
    ws.active_tab_mut().undo().unwrap();
    ws.active_tab_mut().undo().unwrap();
    bild(&mut ws, &ctx);
    assert!(zeilen(&ws).is_empty(), "{:?}", zeilen(&ws));
}

#[test]
fn tree_is_cached_per_tab() {
    let (mut ws, ctx, _root) = arbeitsbereich("tabs");
    plugin_document::run_command(&mut ws, FAELLE, "baum-plus");
    bild(&mut ws, &ctx);
    knoten(&ws, "Zähler 1");
    // Ein zweites Tab hat keinen Abschnitt: leerer Baum; zurück: wieder der Zähler.
    let a = ws.active_tab().id;
    ws.new_tab();
    bild(&mut ws, &ctx);
    assert!(zeilen(&ws).is_empty(), "{:?}", zeilen(&ws));
    let i = ws.tab_index(a).unwrap();
    ws.activate(i);
    bild(&mut ws, &ctx);
    knoten(&ws, "Zähler 1");
}

#[test]
fn eye_sends_set_visible() {
    let (mut ws, ctx, _root) = arbeitsbereich("auge");
    plugin_document::run_command(&mut ws, FAELLE, "baum-plus");
    bild(&mut ws, &ctx);
    assert_eq!(knoten(&ws, "Zähler 1").visible, Some(true));
    // Das Kind meldet keine Sichtbarkeit: kein Auge.
    assert_eq!(knoten(&ws, "Kind").visible, None);
    let mut zeit = 0.0;
    alles_auf(&mut ws);
    browser_bild(&mut ws, &ctx, &mut zeit, vec![]);
    let augen = browser::eye_rects(&ctx);
    assert!(augen.iter().any(|(n, _)| n == "Zähler 1"), "{augen:?}");
    assert!(!augen.iter().any(|(n, _)| n == "Kind"), "{augen:?}");
    let auge = augen.iter().find(|(n, _)| n == "Zähler 1").unwrap().1;
    let m = klick(
        &mut ws,
        &ctx,
        &mut zeit,
        auge.center(),
        PointerButton::Primary,
    );
    assert!(
        m.iter().any(|t| t.contains("baum z: visible false")),
        "{m:?}"
    );
    // Das Auge gehört zur Zeile: kein `select` dazu.
    assert!(!m.iter().any(|t| t.contains("select")), "{m:?}");
    assert_eq!(knoten(&ws, "Zähler 1").visible, Some(false));
    // Noch einmal: wieder an.
    let auge = browser::eye_rects(&ctx)
        .into_iter()
        .find(|(n, _)| n == "Zähler 1")
        .unwrap()
        .1;
    let m = klick(
        &mut ws,
        &ctx,
        &mut zeit,
        auge.center(),
        PointerButton::Primary,
    );
    assert!(m.iter().any(|t| t.contains("visible true")), "{m:?}");
    assert_eq!(knoten(&ws, "Zähler 1").visible, Some(true));
}

#[test]
fn context_command_runs() {
    let (mut ws, ctx, _root) = arbeitsbereich("befehl");
    plugin_document::run_command(&mut ws, FAELLE, "baum-plus");
    bild(&mut ws, &ctx);
    // Nur der angemeldete Befehl steht am Knoten, mit seiner Beschriftung.
    let z = knoten(&ws, "Zähler 1");
    assert_eq!(z.commands.len(), 1, "{:?}", z.commands);
    assert_eq!(z.commands[0].label, "Zähler erhöhen");
    let mut zeit = 0.0;
    alles_auf(&mut ws);
    let seen = browser_bild(&mut ws, &ctx, &mut zeit, vec![]);
    let zeile = seen.iter().find(|s| s.text == "Zähler 1").unwrap().rect;
    for events in [
        vec![Event::PointerMoved(zeile.center())],
        vec![knopf(zeile.center(), PointerButton::Secondary, true)],
        vec![knopf(zeile.center(), PointerButton::Secondary, false)],
    ] {
        browser_bild(&mut ws, &ctx, &mut zeit, events);
    }
    let seen = browser_bild(&mut ws, &ctx, &mut zeit, vec![]);
    assert!(
        seen.iter().all(|s| s.text != "gibt-es-nicht"),
        "unbekannte Befehle fehlen"
    );
    let eintrag = seen
        .iter()
        .find(|s| s.text == "Zähler erhöhen")
        .unwrap_or_else(|| panic!("{}", common::join(&seen)))
        .rect;
    let tiefe = ws.active_tab().history().undo_len();
    klick(
        &mut ws,
        &ctx,
        &mut zeit,
        eintrag.center(),
        PointerButton::Primary,
    );
    bild(&mut ws, &ctx);
    // Der Befehl lief: ein Schritt mehr, der Baum zeigt den neuen Stand.
    assert_eq!(ws.active_tab().history().undo_len(), tiefe + 1);
    knoten(&ws, "Zähler 2");
    assert_eq!(ws.active_tab().undo_label().as_deref(), Some("Schritt"));
}

#[test]
fn failed_plugin_tree_hidden() {
    let (mut ws, ctx, _root) = arbeitsbereich("ausfall");
    assert!(!zeilen(&ws).is_empty());
    plugin_document::run_command(&mut ws, FAELLE, "panik");
    for _ in 0..3 {
        bild(&mut ws, &ctx);
    }
    assert!(
        matches!(state(&ws), EntryState::Failed(_)),
        "{:?}",
        state(&ws)
    );
    // Wurzel und Knoten sind fort; ein grauer Knoten „nicht installiert“ kommt nicht dazu.
    assert!(zeilen(&ws).is_empty(), "{:?}", zeilen(&ws));
}

#[test]
fn missing_plugin_grey_node() {
    let (mut ws, ctx, _root) = arbeitsbereich("grau");
    let doc = dokument_mit(&mut ws, "de.fremd", 1, &[1; 300]);
    open_node(&mut ws, &doc);
    hinweis(&mut ws);
    bild(&mut ws, &ctx);
    let zeilen = zeilen(&ws);
    // Erst die Wurzel des laufenden Plug-ins mit ihren Knoten, dann der graue Knoten.
    assert_eq!(zeilen.first(), Some(&("Test-Fälle".to_string(), 0, true)));
    assert_eq!(
        zeilen.last(),
        Some(&("de.fremd (nicht installiert)".to_string(), 0, false))
    );
    let grau = ws
        .active_tab()
        .state
        .plugin_nodes
        .iter()
        .filter(|n| n.missing)
        .count();
    assert_eq!(grau, 1);
}

fn gezeichnet(ws: &mut Workspace, ctx: &egui::Context, zeit: &mut f64) -> Vec<String> {
    browser_bild(ws, ctx, zeit, vec![])
        .into_iter()
        .map(|s| s.text)
        .collect()
}

#[test]
fn roots_start_open_and_caret_closes() {
    let (mut ws, ctx, _root) = arbeitsbereich("zu");
    let mut zeit = 0.0;
    let texte = gezeichnet(&mut ws, &ctx, &mut zeit);
    assert!(texte.iter().any(|t| t == "Test-Fälle"), "{texte:?}");
    assert!(texte.iter().any(|t| t == "wurzel"), "{texte:?}");
    // Das Dreieck der Wurzel klappt zu.
    let zeile = browser::row_rects(&ctx)
        .into_iter()
        .find(|(n, _)| n == "Test-Fälle")
        .unwrap()
        .1;
    let dreieck = Pos2::new(zeile.min.x + theme::SPACE_2 + 4.0, zeile.center().y);
    klick(&mut ws, &ctx, &mut zeit, dreieck, PointerButton::Primary);
    let texte = gezeichnet(&mut ws, &ctx, &mut zeit);
    assert!(!texte.iter().any(|t| t == "wurzel"), "{texte:?}");
    // Und wieder auf.
    klick(&mut ws, &ctx, &mut zeit, dreieck, PointerButton::Primary);
    let texte = gezeichnet(&mut ws, &ctx, &mut zeit);
    assert!(texte.iter().any(|t| t == "wurzel"), "{texte:?}");
    // „wurzel“ hat Kinder und startet zugeklappt.
    assert!(!texte.iter().any(|t| t == "kind"), "{texte:?}");
}

#[test]
fn click_selects_node_with_children() {
    let (mut ws, ctx, _root) = arbeitsbereich("wahl");
    let mut zeit = 0.0;
    alles_auf(&mut ws);
    let seen = browser_bild(&mut ws, &ctx, &mut zeit, vec![]);
    let zeile = seen.iter().find(|s| s.text == "wurzel").unwrap().rect;
    // Klick auf den Namen: `select`, der Zweig bleibt wie er ist.
    let m = klick(
        &mut ws,
        &ctx,
        &mut zeit,
        zeile.center(),
        PointerButton::Primary,
    );
    assert!(m.iter().any(|t| t.contains("baum wurzel: select")), "{m:?}");
    let texte = gezeichnet(&mut ws, &ctx, &mut zeit);
    assert!(texte.iter().any(|t| t == "kind"), "{texte:?}");
}

#[test]
fn large_tree_draws_only_visible_rows() {
    let (mut ws, ctx, _root) = arbeitsbereich("gross");
    plugin_document::run_command(&mut ws, FAELLE, "baum-gross");
    // Der Befehl schreibt nichts ins Dokument: den Baum von Hand als veraltet melden.
    let tab = ws.active_tab().id;
    ws.plugins.document.tree.invalidate(tab, FAELLE);
    bild(&mut ws, &ctx);
    // 10 000 Knoten plus Wurzel sind im Zwischenspeicher, aber nur die Wurzel ist gezeichnet.
    assert_eq!(
        ws.active_tab()
            .state
            .plugin_nodes
            .iter()
            .filter(|n| !n.missing)
            .count(),
        10_001
    );
    let mut zeit = 0.0;
    // Die Wurzel startet aufgeklappt; zugeklappt ist nur sie gezeichnet.
    let key = ws.active_tab().state.plugin_nodes[0].fold;
    browser::toggle_plugin_fold(&mut ws.active_tab_mut().state, key);
    gezeichnet(&mut ws, &ctx, &mut zeit);
    let zeilen = |ctx: &egui::Context| {
        browser::row_rects(ctx)
            .iter()
            .filter(|(n, _)| n == "Test-Fälle" || n.starts_with('g'))
            .count()
    };
    assert_eq!(zeilen(&ctx), 1);
    // Aufgeklappt: nur die Zeilen im Bild (1080 Pixel) kommen dazu.
    browser::toggle_plugin_fold(&mut ws.active_tab_mut().state, key);
    alles_auf(&mut ws);
    let start = Instant::now();
    gezeichnet(&mut ws, &ctx, &mut zeit);
    let n = zeilen(&ctx);
    assert!(n > 5 && n < 100, "{n} Zeilen gezeichnet");
    // Großzügige Zeitgrenze (ungefaltet und ungeprüft wären es Sekunden im Debug-Bau).
    assert!(
        start.elapsed() < Duration::from_secs(2),
        "{:?}",
        start.elapsed()
    );
}
