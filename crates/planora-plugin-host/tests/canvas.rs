//! Canvas-Aufrufe und Ereignisse der Zeichenfläche im Host (Plug-ins Etappe 3, Task 5): die
//! Aufrufe des Plug-ins kommen als `CanvasCall` bei den Diensten an, kaputte Bytes und fremde
//! Arbeitsbereiche sind Fehler (kein Ausfall), Ereignisse haben die Frist der Oberfläche, ein
//! langsames Plug-in steht einmal im Protokoll, und ein Lese-Ereignis kann nichts übernehmen.

use planora_plugin_host::canvas::{CanvasCall, CanvasMode};
use planora_plugin_host::package::Package;
use planora_plugin_host::places::{self, Places};
use planora_plugin_host::runtime::{
    CanvasEvent, CommandContext, Level, Modifiers, MouseButton, PluginError, Pointer, Section,
    SnapKind, ToolEnd, TreeEvent,
};
use planora_plugin_host::{EntryState, HostEvent, HostServices, PluginHost};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const FAELLE: &str = "planora.test-faelle";
/// Fälle des Befehls `vertrag` von test-faelle (Ziel des Aufrufs; gleiche Namen im Plug-in).
const VERTRAG_FL_ENTFERNEN: u64 = 6;
const VERTRAG_FL_HOVER: u64 = 7;
const VERTRAG_FL_FANG: u64 = 8;
const VERTRAG_FL_HINWEIS: u64 = 9;
const VERTRAG_FL_EBENEN: u64 = 14;
const VERTRAG_FL_AUSWAHL: u64 = 15;
const VERTRAG_FL_EINPASSEN: u64 = 16;
const VERTRAG_ABSCHNITT_WEG: u64 = 17;
const VERTRAG_FL_RASTER: u64 = 18;

/// Löscht den Temp-Fundort am Ende des Tests.
struct Ort(Places);

impl Drop for Ort {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(self.0.user.parent().unwrap());
    }
}

/// Was die Nachbildung der Dienste mitschreibt.
#[derive(Default)]
struct Stand {
    canvas: Vec<CanvasCall>,
    dokument: Vec<String>,
}

/// Die Nachbildung der Programmdienste: schreibt Canvas-Aufrufe und Dokument-Aufrufe mit.
#[derive(Clone)]
struct Dienste(Arc<Mutex<Stand>>, #[allow(dead_code)] Arc<Ort>);

impl Dienste {
    fn calls(&self) -> Vec<CanvasCall> {
        self.0.lock().unwrap().canvas.clone()
    }

    fn dokument(&self) -> Vec<String> {
        self.0.lock().unwrap().dokument.clone()
    }

    fn doc(&self, plugin: &str, was: &str) {
        assert_eq!(plugin, FAELLE);
        self.0.lock().unwrap().dokument.push(was.to_string());
    }
}

impl HostServices for Dienste {
    fn document_get(&mut self, _plugin: &str) -> Option<Section> {
        None
    }
    fn document_begin(
        &mut self,
        plugin: &str,
        label_key: &str,
        _label: &str,
        _long: bool,
    ) -> Result<(), String> {
        self.doc(plugin, &format!("begin:{label_key}"));
        Ok(())
    }
    fn document_set(&mut self, plugin: &str, _section: Section) -> Result<(), String> {
        self.doc(plugin, "set");
        Ok(())
    }
    fn document_remove(&mut self, plugin: &str) -> Result<(), String> {
        self.doc(plugin, "remove");
        Ok(())
    }
    fn document_commit(&mut self, plugin: &str) -> Result<(), String> {
        self.doc(plugin, "commit");
        Ok(())
    }
    fn document_rollback(&mut self, plugin: &str) {
        self.doc(plugin, "rollback");
    }
    fn files_read(&mut self, _plugin: &str, _handle: u64) -> Result<Vec<u8>, String> {
        Err("-".into())
    }
    fn files_write(&mut self, _plugin: &str, _handle: u64, _bytes: &[u8]) -> Result<(), String> {
        Err("-".into())
    }
    fn canvas(&mut self, plugin: &str, call: CanvasCall) -> Result<(), String> {
        assert_eq!(plugin, FAELLE);
        self.0.lock().unwrap().canvas.push(call);
        Ok(())
    }
}

fn state(h: &PluginHost, id: &str) -> EntryState {
    h.entries()
        .iter()
        .find(|e| e.id == id)
        .unwrap()
        .state
        .clone()
}

/// test-faelle läuft mit der Nachbildung der Dienste (eigener Temp-Fundort je Aufruf).
fn faelle_mit_diensten() -> (PluginHost, Dienste) {
    static N: AtomicUsize = AtomicUsize::new(0);
    let n = N.fetch_add(1, Ordering::SeqCst);
    let root =
        std::env::temp_dir().join(format!("planora-plugin-canvas-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let p = Places {
        bundled: vec![root.join("mitgeliefert")],
        user: root.join("benutzer"),
        cache: root.join("cache"),
    };
    let file = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/data/test-faelle.pcplugin");
    let pkg = Package::read(&std::fs::read(file).unwrap()).unwrap();
    places::install(&p, &pkg, None).unwrap();
    let d = Dienste(Arc::default(), Arc::new(Ort(p.clone())));
    let mut h = PluginHost::new(p);
    h.set_services(Box::new(d.clone()));
    h.start_all(&BTreeMap::new());
    let start = Instant::now();
    while state(&h, FAELLE) == EntryState::Loading {
        h.poll();
        assert!(start.elapsed() < Duration::from_secs(60), "lädt zu lange");
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(state(&h, FAELLE), EntryState::Running);
    h.poll();
    (h, d)
}

fn meldungen(events: &[HostEvent]) -> Vec<String> {
    events
        .iter()
        .filter_map(|e| match e {
            HostEvent::Message { plugin, text, .. } if plugin == FAELLE => Some(text.clone()),
            _ => None,
        })
        .collect()
}

fn logs(events: &[HostEvent]) -> Vec<String> {
    events
        .iter()
        .filter_map(|e| match e {
            HostEvent::Log {
                plugin,
                level: Level::Warning,
                text,
            } if plugin == FAELLE => Some(text.clone()),
            _ => None,
        })
        .collect()
}

fn zeiger(x: f64, y: f64) -> Pointer {
    Pointer {
        pos: (x, y),
        raw: (x, y),
        snap: SnapKind::None,
        button: MouseButton::Left,
        mods: Modifiers::empty(),
    }
}

#[test]
fn upsert_reaches_services() {
    let (mut h, rec) = faelle_mit_diensten();
    h.run_command(FAELLE, "fl-zeichnen"); // 3 Elemente in Ebene "a"
    let c = rec.calls();
    assert!(
        matches!(&c[..], [CanvasCall::Upsert { workspace, layer, elements }]
            if workspace == "pruef" && layer == "a" && elements.len() == 3),
        "{c:?}"
    );
    assert!(meldungen(&h.poll()).is_empty());
}

#[test]
fn broken_bytes_are_an_error_not_a_failure() {
    let (mut h, rec) = faelle_mit_diensten();
    h.run_command(FAELLE, "fl-kaputt");
    assert!(rec.calls().is_empty());
    let m = meldungen(&h.poll());
    assert!(m.iter().any(|t| t.contains("Zeichenbefehle")), "{m:?}");
    assert_eq!(state(&h, FAELLE), EntryState::Running);
}

#[test]
fn unknown_workspace_refused() {
    let (mut h, rec) = faelle_mit_diensten();
    h.run_command(FAELLE, "fl-fremd");
    assert!(rec.calls().is_empty());
    let m = meldungen(&h.poll());
    assert!(m.iter().any(|t| t.contains("fremd")), "{m:?}");
    assert_eq!(state(&h, FAELLE), EntryState::Running);
    // Auch Ereignisse für einen Arbeitsbereich, den das Plug-in nicht anmeldet, gehen nicht hin.
    assert!(matches!(
        h.canvas_event(FAELLE, "fremd", CanvasEvent::Escape, CanvasMode::Write),
        Err(PluginError::Load(_))
    ));
}

/// Bewegung und Auswahländerung sind keine Handlung des Nutzers: Schreiben in die Zwischenablage
/// ist dort „nicht erlaubt“.
#[test]
fn clipboard_write_refused_outside_user_events() {
    let (mut h, _rec) = faelle_mit_diensten();
    h.poll();
    for e in [
        CanvasEvent::PointerMove(zeiger(-1.0, 0.0)),
        CanvasEvent::SelectionChanged(vec![1]),
    ] {
        h.canvas_event(FAELLE, "pruef", e, CanvasMode::Write)
            .unwrap();
        let m = meldungen(&h.poll());
        assert!(m.iter().any(|t| t.contains("ablage-verboten")), "{m:?}");
    }
}

#[test]
fn pointer_down_echo() {
    let (mut h, rec) = faelle_mit_diensten();
    h.canvas_event(
        FAELLE,
        "pruef",
        CanvasEvent::PointerDown(zeiger(1.0, 2.0)),
        CanvasMode::Write,
    )
    .unwrap();
    let c = rec.calls();
    assert!(
        matches!(&c[..], [CanvasCall::Upsert { elements, .. }] if elements[0].bounds()[0] == [1.0, 2.0]),
        "{c:?}"
    );
}

#[test]
fn canvas_event_deadline() {
    let (mut h, _) = faelle_mit_diensten();
    h.run_command(FAELLE, "fl-endlos-an");
    assert_eq!(
        h.canvas_event(FAELLE, "pruef", CanvasEvent::Escape, CanvasMode::Write),
        Err(PluginError::Timeout)
    );
    assert!(matches!(state(&h, FAELLE), EntryState::Failed(_)));
}

#[test]
fn slow_plugin_logged_once() {
    let (mut h, _) = faelle_mit_diensten();
    h.run_command(FAELLE, "fl-langsam-an"); // on-canvas wartet 10 ms
    for _ in 0..130 {
        h.canvas_event(
            FAELLE,
            "pruef",
            CanvasEvent::PointerMove(zeiger(0.0, 0.0)),
            CanvasMode::Write,
        )
        .unwrap();
    }
    let l = logs(&h.poll());
    assert_eq!(l.iter().filter(|t| t.contains("8 ms")).count(), 1, "{l:?}");
    // Die Schwelle ist ein eigenes Argument: der Text nennt sie unabhängig vom Messwert.
    let text = planora_i18n::tr!("plugin-canvas-slow", plugin = "x", ms = "50", limit = "8");
    assert!(text.contains("8 ms") && text.contains("50 ms"), "{text}");
}

#[test]
fn read_only_event_cannot_commit() {
    let (mut h, rec) = faelle_mit_diensten();
    // test-faelle versucht bei `tool-ended` begin/set/commit.
    h.canvas_event(
        FAELLE,
        "pruef",
        CanvasEvent::ToolEnded(ToolEnd::Cancelled),
        CanvasMode::ReadOnly,
    )
    .unwrap();
    assert!(rec.dokument().is_empty(), "{:?}", rec.dokument());
    // Die Fläche selbst darf es auch dann leeren (kein Dokument).
    assert!(
        rec.calls()
            .iter()
            .any(|c| matches!(c, CanvasCall::ClearLayer { layer, .. } if layer == "vorschau"))
    );
}

#[test]
fn tool_commits_one_step_on_second_click() {
    let (mut h, rec) = faelle_mit_diensten();
    h.run_command(FAELLE, "fl-werkzeug");
    assert!(
        matches!(&rec.calls()[..], [CanvasCall::BeginTool { workspace }] if workspace == "pruef")
    );
    let klick = |h: &mut PluginHost, x| {
        h.canvas_event(
            FAELLE,
            "pruef",
            CanvasEvent::PointerDown(zeiger(x, 0.0)),
            CanvasMode::Write,
        )
        .unwrap()
    };
    klick(&mut h, 0.0);
    assert!(rec.dokument().is_empty());
    assert!(
        rec.calls()
            .iter()
            .any(|c| matches!(c, CanvasCall::Upsert { layer, .. } if layer == "vorschau"))
    );
    klick(&mut h, 5.0);
    assert_eq!(rec.dokument(), ["begin:linie", "set", "commit"]);
    // Die Vorschau wird geleert (`clear-layer`), bevor das Werkzeug endet.
    assert!(rec.calls().iter().any(
        |c| matches!(c, CanvasCall::ClearLayer { workspace, layer } if workspace == "pruef" && layer == "vorschau")
    ));
    assert!(
        rec.calls()
            .iter()
            .any(|c| matches!(c, CanvasCall::EndTool { .. }))
    );
}

#[test]
fn failure_mid_tool_leaves_nothing() {
    let (mut h, rec) = faelle_mit_diensten();
    h.run_command(FAELLE, "fl-fehler-an");
    let r = h.canvas_event(
        FAELLE,
        "pruef",
        CanvasEvent::PointerDown(zeiger(0.0, 0.0)),
        CanvasMode::Write,
    );
    assert!(matches!(r, Err(PluginError::Trap(_))), "{r:?}");
    // Die offene Transaktion wird verworfen.
    assert_eq!(rec.dokument(), ["begin:fehler", "set", "rollback"]);
    assert!(matches!(state(&h, FAELLE), EntryState::Failed(_)));
}

#[test]
fn workspace_tree_one_node_per_element() {
    let (mut h, _) = faelle_mit_diensten();
    assert!(h.workspace_tree(FAELLE, "pruef").unwrap().is_empty());
    h.run_command(FAELLE, "fl-zeichnen");
    let nodes = h.workspace_tree(FAELLE, "pruef").unwrap();
    assert_eq!(nodes.len(), 3);
    h.workspace_tree_event(FAELLE, "pruef", &nodes[0].id, TreeEvent::Select);
    assert!(
        meldungen(&h.poll())
            .iter()
            .any(|t| t.contains(&nodes[0].id))
    );
    assert!(matches!(
        h.workspace_tree(FAELLE, "fremd"),
        Err(PluginError::Load(_))
    ));
}

// Kontextmenü (Vertrag 0.4, Task 6).

#[test]
fn context_menu_is_asked_and_checked() {
    use planora_plugin_host::runtime::MenuKind;
    let (mut h, _) = faelle_mit_diensten();
    // Ohne Treffer: kein Menü.
    assert!(
        h.context_menu(FAELLE, "pruef", (0.0, 0.0), vec![])
            .is_empty()
    );
    // Mit Treffer: Befehl, Trennlinie, Untermenü mit Befehl.
    let m = h.context_menu(FAELLE, "pruef", (0.0, 0.0), vec![1]);
    let kinds: Vec<_> = m.iter().map(|i| (i.level, i.kind.clone())).collect();
    assert_eq!(
        kinds,
        vec![
            (0, MenuKind::Command("fl-zeichnen".into())),
            (0, MenuKind::Separator),
            (0, MenuKind::Submenu("menue-ebene".into())),
            (1, MenuKind::Command("kontext".into())),
        ]
    );
    // Ein fremder Arbeitsbereich fragt das Plug-in gar nicht erst.
    assert!(
        h.context_menu(FAELLE, "fremd", (0.0, 0.0), vec![1])
            .is_empty()
    );
    // 1000 Einträge der Tiefe 5: höchstens 64, ein Hinweis im Protokoll, kein Ausfall.
    let m = h.context_menu(FAELLE, "pruef", (0.0, 0.0), vec![99]);
    assert!(!m.is_empty() && m.len() <= planora_plugin_host::MAX_MENU_ITEMS);
    assert!(
        m.iter()
            .all(|i| i.level < planora_plugin_host::MAX_MENU_DEPTH)
    );
    let _ = h.context_menu(FAELLE, "pruef", (0.0, 0.0), vec![99]);
    let l = logs(&h.poll());
    assert_eq!(l.len(), 1, "{l:?}");
    assert_eq!(state(&h, FAELLE), EntryState::Running);
}

#[test]
fn endless_context_menu_hits_deadline() {
    let (mut h, _) = faelle_mit_diensten();
    h.run_command(FAELLE, "menue-endlos-an");
    let t = Instant::now();
    assert!(
        h.context_menu(FAELLE, "pruef", (0.0, 0.0), vec![1])
            .is_empty()
    );
    assert!(t.elapsed() < Duration::from_secs(2), "{:?}", t.elapsed());
    assert!(matches!(state(&h, FAELLE), EntryState::Failed(_)));
}

// Tooltip (Vertrag 0.4, Task 7).

#[test]
fn tooltip_is_asked_and_clipped() {
    let (mut h, _) = faelle_mit_diensten();
    assert_eq!(h.tooltip(FAELLE, "pruef", 1).as_deref(), Some("Maß 10 × 5"));
    // Ohne Antwort und für einen fremden Arbeitsbereich: kein Tooltip.
    assert_eq!(h.tooltip(FAELLE, "pruef", 3), None);
    assert_eq!(h.tooltip(FAELLE, "fremd", 1), None);
    // 2 KiB vom Plug-in: gekürzt auf höchstens 1 KiB, kein Ausfall.
    let t = h.tooltip(FAELLE, "pruef", 2).expect("Text");
    assert!(t.len() <= planora_plugin_host::MAX_TOOLTIP, "{}", t.len());
    assert!(t.ends_with('\u{2026}'), "{t:?}");
    assert_eq!(state(&h, FAELLE), EntryState::Running);
}

/// Plug-ins Etappe 4, Task 10 (Fix): Aktivieren und Deaktivieren eines Arbeitsbereichs ist kein
/// Nutzeraufruf, das Plug-in darf dabei nicht in die Zwischenablage schreiben.
#[test]
fn workspace_switch_is_not_a_user_call() {
    let (mut h, _rec) = faelle_mit_diensten();
    h.poll();
    for e in [
        CanvasEvent::WorkspaceActivated,
        CanvasEvent::WorkspaceDeactivated,
    ] {
        h.canvas_event(FAELLE, "pruef", e, CanvasMode::Write)
            .unwrap();
        let ev = h.poll();
        assert!(
            !ev.iter()
                .any(|e| matches!(e, planora_plugin_host::HostEvent::ClipboardWrite { .. }))
        );
        assert!(
            meldungen(&ev).iter().any(|t| t.contains("ablage-verboten")),
            "{:?}",
            meldungen(&ev)
        );
    }
}

/// Führt den Fall `fall` des Befehls `vertrag` aus (Ziel des Aufrufs).
fn vertrag(h: &mut PluginHost, fall: u64) {
    h.run_command_in(
        FAELLE,
        "vertrag",
        CommandContext {
            workspace: None,
            target: Some(fall),
        },
    );
}

/// Beweis vor dem Einfrieren (Task 18): `canvas.remove`, `canvas.want-hover`,
/// `canvas.set-snap-points` und `canvas.set-cursor-hint` (übersetzt) kommen geprüft und gelesen
/// bei den Diensten des Programms an (`vertrag` Fall 6 bis 9).
#[test]
fn remove_hover_snap_and_hint_reach_services() {
    let (mut h, rec) = faelle_mit_diensten();
    vertrag(&mut h, VERTRAG_FL_ENTFERNEN);
    let calls = rec.calls();
    assert!(
        matches!(&calls[..], [
            CanvasCall::Upsert { layer, elements, .. },
            CanvasCall::Remove { workspace, layer: l2, ids },
        ] if layer == "vertrag" && elements.len() == 2 && workspace == "pruef" && l2 == "vertrag" && ids == &[41]),
        "{calls:?}"
    );
    vertrag(&mut h, VERTRAG_FL_HOVER);
    assert!(
        matches!(rec.calls().last(), Some(CanvasCall::WantHover { workspace, on: true }) if workspace == "pruef"),
        "{:?}",
        rec.calls()
    );
    vertrag(&mut h, VERTRAG_FL_FANG);
    assert!(
        matches!(rec.calls().last(), Some(CanvasCall::SetSnapPoints { workspace, layer, points })
            if workspace == "pruef" && layer == "vertrag" && points == &[[1.0, 2.0], [3.0, 4.0]]),
        "{:?}",
        rec.calls()
    );
    vertrag(&mut h, VERTRAG_FL_HINWEIS);
    let hinweis = match rec.calls().last() {
        Some(CanvasCall::SetCursorHint { text }) => text.clone(),
        other => panic!("{other:?}"),
    };
    assert!(
        matches!(
            hinweis.as_deref(),
            Some("Vertrag: Punkt wählen" | "Contract: select point")
        ),
        "{hinweis:?}"
    );
    assert!(meldungen(&h.poll()).is_empty());
}

/// Beweis vor dem Einfrieren (Task 18): `canvas.set-layers`, `canvas.set-selection`,
/// `canvas.fit-view`, `canvas.set-grid` und `document.remove` (in einem Schritt) aus test-faelle kommen geprüft bei
/// den Diensten an (`vertrag` Fall 14 bis 18).
#[test]
fn layers_selection_fit_and_section_remove_reach_services() {
    let (mut h, rec) = faelle_mit_diensten();
    vertrag(&mut h, VERTRAG_FL_EBENEN);
    assert!(
        matches!(rec.calls().last(), Some(CanvasCall::SetLayers { workspace, layers })
            if workspace == "pruef" && layers.len() == 1 && layers[0].id == "vertrag" && layers[0].order == 3),
        "{:?}",
        rec.calls()
    );
    vertrag(&mut h, VERTRAG_FL_AUSWAHL);
    assert!(
        matches!(rec.calls().last(), Some(CanvasCall::SetSelection { workspace, ids })
            if workspace == "pruef" && ids == &[42]),
        "{:?}",
        rec.calls()
    );
    vertrag(&mut h, VERTRAG_FL_EINPASSEN);
    assert!(
        matches!(rec.calls().last(), Some(CanvasCall::FitView { workspace }) if workspace == "pruef"),
        "{:?}",
        rec.calls()
    );
    vertrag(&mut h, VERTRAG_FL_RASTER);
    assert!(
        matches!(rec.calls().last(), Some(CanvasCall::SetGrid { workspace, spacing })
            if workspace == "pruef" && *spacing == 2.5),
        "{:?}",
        rec.calls()
    );
    assert!(rec.dokument().is_empty());
    vertrag(&mut h, VERTRAG_ABSCHNITT_WEG);
    assert_eq!(rec.dokument(), ["begin:vertrag", "remove", "commit"]);
    assert!(meldungen(&h.poll()).is_empty());
}
