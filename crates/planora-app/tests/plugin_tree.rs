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

// ---- Restpunkte Task 13: Klappzustand je Tab, Symbole und Bilder des Pakets ----------------------

/// E2-026: Der Klappzustand eines Plug-in-Baums gilt je Tab: Zuklappen im einen Tab lässt den
/// Baum im anderen offen, und zurück bleibt er zu.
#[test]
fn tree_fold_per_tab() {
    let (mut ws, ctx, _root) = arbeitsbereich("klapp-tabs");
    let a = ws.active_tab().id;
    let key = knoten(&ws, "Test-Fälle").fold;
    browser::toggle_plugin_fold(&mut ws.active_tab_mut().state, key);
    assert!(ws.active_tab().state.plugin_tree_closed.contains(&key));
    ws.new_tab();
    bild(&mut ws, &ctx);
    let mut zeit = 0.0;
    let texte: Vec<String> = browser_bild(&mut ws, &ctx, &mut zeit, vec![])
        .into_iter()
        .map(|s| s.text)
        .collect();
    assert!(texte.iter().any(|t| t == "Test-Fälle"), "{texte:?}");
    assert!(
        texte.iter().any(|t| t == "wurzel"),
        "im neuen Tab offen: {texte:?}"
    );
    let i = ws.tab_index(a).unwrap();
    ws.activate(i);
    bild(&mut ws, &ctx);
    let texte: Vec<String> = browser_bild(&mut ws, &ctx, &mut zeit, vec![])
        .into_iter()
        .map(|s| s.text)
        .collect();
    assert!(
        !texte.iter().any(|t| t == "wurzel"),
        "im ersten Tab zu: {texte:?}"
    );
}

/// Ein PNG mit `w` × `h` Pixeln (RGBA).
fn png(w: u32, h: u32) -> Vec<u8> {
    let mut out = Vec::new();
    let mut e = png::Encoder::new(&mut out, w, h);
    e.set_color(png::ColorType::Rgba);
    e.set_depth(png::BitDepth::Eight);
    let mut wr = e.write_header().unwrap();
    wr.write_image_data(&vec![200; (w * h * 4) as usize])
        .unwrap();
    wr.finish().unwrap();
    out
}

/// E2-027: Ein Bild des Pakets, das in jedem Bild gezeichnet wird, fasst die Platte nur einmal
/// an (nicht je Bild die Dateizeit).
#[test]
fn icon_mtime_read_once() {
    let dir = common::temp_root("planora-icon-einmal");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("a.png"), png(4, 4)).unwrap();
    let ctx = egui::Context::default();
    planora_app::plugin_tree::note_package_stand(&ctx, 1);
    for _ in 0..10 {
        let t = planora_app::canvas::view::image_of(&ctx, Some(&dir), "a.png").expect("Bild");
        assert_eq!(t.size(), [4, 4]);
    }
    assert_eq!(
        planora_app::plugin_tree::icon_disk_reads(&ctx, &dir.join("a.png")),
        1
    );
}

/// E2-028: Nach einem Update (neuer Paketstand, Datei ersetzt) gilt die neue Datei, und die
/// Textur des alten Stands ist freigegeben.
#[test]
fn old_icon_textures_freed_after_update() {
    let dir = common::temp_root("planora-icon-update");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("a.png"), png(4, 4)).unwrap();
    let ctx = egui::Context::default();
    let vorher = ctx.tex_manager().read().num_allocated();
    planora_app::plugin_tree::note_package_stand(&ctx, 1);
    let t = planora_app::canvas::view::image_of(&ctx, Some(&dir), "a.png").unwrap();
    assert_eq!(t.size(), [4, 4]);
    drop(t);
    std::fs::write(dir.join("a.png"), png(8, 8)).unwrap();
    // Ein echtes Update ersetzt die Datei viel später. Hier folgen beide Schreibvorgänge
    // unmittelbar, und unter Windows haben sie oft dieselbe Änderungszeit (Zeitgeber-Takt);
    // die beiden PNGs sind zudem gleich groß (88 Byte). Darum die Zeit des Updates ausdrücklich.
    let later = std::time::SystemTime::now() + std::time::Duration::from_secs(2);
    std::fs::File::options()
        .write(true)
        .open(dir.join("a.png"))
        .unwrap()
        .set_modified(later)
        .unwrap();
    planora_app::plugin_tree::note_package_stand(&ctx, 2);
    let t = planora_app::canvas::view::image_of(&ctx, Some(&dir), "a.png").unwrap();
    assert_eq!(t.size(), [8, 8], "neue Datei nach dem Update");
    drop(t);
    assert_eq!(
        ctx.tex_manager().read().num_allocated(),
        vorher + 1,
        "nur die Textur des neuen Stands"
    );
}

/// Legt in `dir` einen Verweis `name` auf den Ordner `target` an (Windows: Junction, sonst
/// symbolischer Link).
fn verweis(dir: &Path, name: &str, target: &Path) {
    #[cfg(windows)]
    {
        let out = std::process::Command::new("cmd")
            .arg("/C")
            .arg("mklink")
            .arg("/J")
            .arg(dir.join(name))
            .arg(target)
            .output()
            .unwrap();
        assert!(out.status.success(), "mklink /J: {out:?}");
    }
    #[cfg(unix)]
    std::os::unix::fs::symlink(target, dir.join(name)).unwrap();
}

/// E3-036: Ein Bild hinter einem Verweis im Paketordner wird nicht gelesen (es könnte auf
/// fremde Dateien zeigen); ein echtes Bild daneben schon.
#[test]
fn package_image_refuses_link() {
    let root = common::temp_root("planora-icon-verweis");
    let paket = root.join("paket");
    let fremd = root.join("fremd");
    std::fs::create_dir_all(&paket).unwrap();
    std::fs::create_dir_all(&fremd).unwrap();
    std::fs::write(paket.join("a.png"), png(4, 4)).unwrap();
    std::fs::write(fremd.join("b.png"), png(4, 4)).unwrap();
    verweis(&paket, "bild", &fremd);
    assert!(planora_app::plugin_tree::package_image(&paket, "a.png").is_some());
    assert_eq!(
        planora_app::plugin_tree::package_image(&paket, "bild/b.png"),
        None
    );
    let ctx = egui::Context::default();
    assert!(planora_app::canvas::view::image_of(&ctx, Some(&paket), "bild/b.png").is_none());
    // Auch die Symbole im Ordner `icons/` folgen keinem Verweis.
    verweis(&paket, "icons", &fremd);
    let icon = planora_app::plugin_icons::Icon::new(&planora_app::plugin_icons::IconRef {
        dir: paket.join("icons"),
        key: "b".into(),
    });
    assert!(icon.is_none(), "Symbol hinter einem Verweis");
}

/// Ein SVG-Symbol: 16 × 16, ein Rechteck mit Verlauf.
const SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16">
<defs><linearGradient id="g"><stop offset="0" stop-color="#f00"/><stop offset="1" stop-color="#00f"/></linearGradient></defs>
<rect x="2" y="2" width="12" height="12" fill="url(#g)"/></svg>"##;

/// K-002: SVG-Symbole werden angenommen (Paket-Bilder, Symbole in `icons/`, Katalog) und auf
/// höchstens 256 × 256 Pixel gerastert.
#[test]
fn svg_icon_accepted() {
    let dir = common::temp_root("planora-icon-svg");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("s.svg"), SVG).unwrap();
    let ctx = egui::Context::default();
    let t = planora_app::canvas::view::image_of(&ctx, Some(&dir), "s.svg").expect("SVG-Bild");
    let [w, h] = t.size();
    assert!(w >= 16 && w == h && w <= 256, "{w} × {h}");
    // Ein großes SVG wird verkleinert, nicht abgelehnt.
    std::fs::write(
        dir.join("gross.svg"),
        SVG.replace(r#"width="16" height="16""#, r#"width="4000" height="2000""#),
    )
    .unwrap();
    let t = planora_app::canvas::view::image_of(&ctx, Some(&dir), "gross.svg").expect("groß");
    assert_eq!(t.size(), [256, 128]);
    // Symbol im Ordner `icons/`: `s` findet `s.svg`.
    let icon = planora_app::plugin_icons::Icon::new(&planora_app::plugin_icons::IconRef {
        dir: dir.clone(),
        key: "s".into(),
    })
    .expect("Symbol");
    assert!(planora_app::plugin_icons::texture(&ctx, &icon, false).is_some());
    // Katalog-Symbol.
    let img = planora_app::addins_window::decode_symbol(SVG.as_bytes()).expect("Katalog-SVG");
    assert!(img.size[0] >= 16 && img.size[0] <= 256);
}

/// K-002, Sicherheit: zu große Dateien, externe Verweise (Dateien, Netz), Bilder, Filter und
/// eine explodierende `<use>`-Kette werden abgelehnt.
#[test]
fn oversized_svg_refused() {
    let dir = common::temp_root("planora-icon-svg-boese");
    std::fs::create_dir_all(&dir).unwrap();
    let ctx = egui::Context::default();
    let mut boese: Vec<(&str, String)> = Vec::new();
    // Über 256 KiB (Kommentar als Füllung).
    let gross = SVG.replace(
        "<defs>",
        &format!("<!-- {} --><defs>", "x".repeat(257 * 1024)),
    );
    boese.push(("gross.svg", gross));
    std::fs::write(dir.join("geheim.png"), png(4, 4)).unwrap();
    boese.push((
        "datei.svg",
        SVG.replace(
            "<rect",
            r#"<image href="geheim.png" width="16" height="16"/><rect"#,
        ),
    ));
    boese.push((
        "netz.svg",
        SVG.replace(
            "<rect",
            r#"<use href="https://example.invalid/a.svg#x"/><rect"#,
        ),
    ));
    boese.push((
        "stil.svg",
        SVG.replace(
            "<defs>",
            r#"<style>@import url(https://example.invalid/a.css);</style><defs>"#,
        ),
    ));
    boese.push((
        "filter.svg",
        SVG.replace(
            "<defs>",
            r#"<defs><filter id="f"><feGaussianBlur stdDeviation="9"/></filter>"#,
        ),
    ));
    // Zehn Stufen mit je zehn `<use>`: 10^10 Knoten nach dem Auflösen.
    let mut kette = String::from(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16"><defs><rect id="a0" width="1" height="1"/>"#,
    );
    for i in 1..=10 {
        kette.push_str(&format!(r#"<g id="a{i}">"#));
        for _ in 0..10 {
            kette.push_str(&format!(r##"<use href="#a{}"/>"##, i - 1));
        }
        kette.push_str("</g>");
    }
    kette.push_str(r##"</defs><use href="#a10"/></svg>"##);
    boese.push(("kette.svg", kette));
    for (name, text) in &boese {
        std::fs::write(dir.join(name), text).unwrap();
        assert!(
            planora_app::canvas::view::image_of(&ctx, Some(&dir), name).is_none(),
            "{name} angenommen"
        );
        assert!(
            planora_app::addins_window::decode_symbol(text.as_bytes()).is_none(),
            "{name} im Katalog angenommen"
        );
    }
}

// ---- Restpunkte Task 13 (E2-040): Rechtsklick am Knoten „Hallo ({n})“ des Beispiel-Plug-ins -------

const HALLO: &str = "planora.beispiel-hallo";

/// Arbeitsbereich wie [`arbeitsbereich`], aber mit dem Beispiel-Plug-in 0.2 statt `test-faelle`.
fn arbeitsbereich_hallo(name: &str) -> (Workspace, egui::Context) {
    planora_i18n::set_global(planora_i18n::german());
    let root = common::temp_root(&format!("planora-plugtree-{name}"));
    let mut ws = Workspace::new(
        Some(Library::open(&root.join("projekte")).unwrap()),
        Config::default(),
    );
    std::fs::create_dir_all(root.join("cfg")).unwrap();
    ws.config_path = root.join("cfg").join("config.json");
    let p = Places {
        bundled: vec![root.join("plugins").join("mitgeliefert")],
        user: root.join("plugins").join("benutzer"),
        cache: root.join("plugins").join("cache"),
    };
    let file = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../planora-plugin-host/tests/data/beispiel-hallo.pcplugin");
    let pkg = Package::read(&std::fs::read(file).unwrap()).unwrap();
    plugin_places::install(&p, &pkg, None).unwrap();
    ws.plugins = Plugins::new(p, &ws.config);
    ws.plugins.host.set_language("de");
    let ctx = egui::Context::default();
    ctx.set_fonts(fonts::definitions());
    theme::apply(&ctx, true);
    warten(&mut ws, &ctx);
    let running = ws
        .plugins
        .host
        .entries()
        .iter()
        .any(|e| e.id == HALLO && e.state == EntryState::Running);
    assert!(running, "Beispiel-Hallo läuft");
    (ws, ctx)
}

/// Der Knoten „Hallo ({n})“ bietet im Rechtsklick „Hallo zählen“ an; der Eintrag zählt als ein
/// Rückgängig-Schritt mit dem Text des Plug-ins, und der Knoten zeigt den neuen Stand.
#[test]
fn hallo_node_context_menu() {
    let (mut ws, ctx) = arbeitsbereich_hallo("hallo-knoten");
    // Ohne Abschnitt kein Knoten; „Hallo zählen“ legt ihn an.
    assert!(
        !zeilen(&ws).iter().any(|(l, ..)| l.starts_with("Hallo (")),
        "{:?}",
        zeilen(&ws)
    );
    plugin_document::run_command(&mut ws, HALLO, "zaehlen");
    bild(&mut ws, &ctx);
    let k = knoten(&ws, "Hallo (1)");
    assert_eq!(k.commands.len(), 1, "{:?}", k.commands);
    assert_eq!(k.commands[0].label, "Hallo zählen");
    let mut zeit = 0.0;
    alles_auf(&mut ws);
    let seen = browser_bild(&mut ws, &ctx, &mut zeit, vec![]);
    let zeile = seen
        .iter()
        .find(|s| s.text == "Hallo (1)")
        .unwrap_or_else(|| panic!("{}", common::join(&seen)))
        .rect;
    for events in [
        vec![Event::PointerMoved(zeile.center())],
        vec![knopf(zeile.center(), PointerButton::Secondary, true)],
        vec![knopf(zeile.center(), PointerButton::Secondary, false)],
    ] {
        browser_bild(&mut ws, &ctx, &mut zeit, events);
    }
    let seen = browser_bild(&mut ws, &ctx, &mut zeit, vec![]);
    let eintrag = seen
        .iter()
        .find(|s| s.text == "Hallo zählen")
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
    assert_eq!(ws.active_tab().history().undo_len(), tiefe + 1);
    assert_eq!(
        ws.active_tab().undo_label().as_deref(),
        Some("Hallo zählen")
    );
    knoten(&ws, "Hallo (2)");
}

/// K-002, Fix-Runde 1: Die Prüfung ist eine Positivliste. Marker, Masken, tiefe Verschachtelung,
/// ein Verlauf mit `href`-Kreis und das Attribut `style` werden abgelehnt (Paket und Katalog);
/// ein normales Symbol mit Verlauf wird angenommen. (Die `<use>`-Ketten prüft
/// `planora-plugin-package` selbst; sie hier zu rastern könnte ohne Prüfung hängen.)
#[test]
fn svg_positive_list_enforced() {
    let dir = common::temp_root("planora-icon-svg-liste");
    std::fs::create_dir_all(&dir).unwrap();
    let ctx = egui::Context::default();
    let svg = |inner: &str| {
        format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16">{inner}</svg>"#)
    };
    let boese = [
        (
            "marker.svg",
            svg(
                r##"<defs><marker id="m"><path d="M0 0h1"/></marker></defs><path d="M0 0L1 1L2 2" stroke="#000" marker-mid="url(#m)"/>"##,
            ),
        ),
        (
            "maske.svg",
            svg(
                r##"<defs><mask id="k"><rect width="9" height="9" fill="#fff"/></mask></defs><rect width="9" height="9" mask="url(#k)"/>"##,
            ),
        ),
        (
            "tief.svg",
            svg(&format!(
                "{}<rect width=\"9\" height=\"9\"/>{}",
                "<g>".repeat(100),
                "</g>".repeat(100)
            )),
        ),
        (
            "kreis.svg",
            svg(
                r##"<defs><linearGradient id="a" href="#b"/><linearGradient id="b" href="#a"/></defs><rect width="9" height="9" fill="url(#a)"/>"##,
            ),
        ),
        (
            "stil.svg",
            svg(r#"<rect width="9" height="9" style="fill:red"/>"#),
        ),
    ];
    for (name, text) in &boese {
        std::fs::write(dir.join(name), text).unwrap();
        assert!(
            planora_app::canvas::view::image_of(&ctx, Some(&dir), name).is_none(),
            "{name} angenommen"
        );
        assert!(
            planora_app::addins_window::decode_symbol(text.as_bytes()).is_none(),
            "{name} im Katalog angenommen"
        );
    }
    std::fs::write(dir.join("gut.svg"), SVG).unwrap();
    assert!(planora_app::canvas::view::image_of(&ctx, Some(&dir), "gut.svg").is_some());
    assert!(planora_app::addins_window::decode_symbol(SVG.as_bytes()).is_some());
}
