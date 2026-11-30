//! Der `PluginHost` (Plug-ins Etappe 1, Task 4): Start im Hintergrund, Befehle, Ausfälle, Neustart,
//! Rechte-Nachfrage und Netz über das Ereignis-Postfach. Die Test-Pakete werden in eigene
//! Temp-Fundorte installiert.

use planora_plugin_host::command_places::CommandPlace;
use planora_plugin_host::manifest::Right;
use planora_plugin_host::package::Package;
use planora_plugin_host::places::{self, Places};
use planora_plugin_host::rights::{Answer, Grant};
use planora_plugin_host::runtime::{
    BodyInfo, BodyProps, BodyRecipe, CommandContext, DocumentEvent, Environment, FileMode,
    HttpResponse, LengthUnit, Level, Placement, PluginError, Profile, RequestResult, Section,
    Segment, SketchInfo, Theme, TreeEvent,
};
use planora_plugin_host::{EntryState, HostEvent, HostServices, PluginHost, PluginState};
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const HALLO: &str = "planora.beispiel-hallo";
const FAELLE: &str = "planora.test-faelle";

fn orte(name: &str, pakete: &[&str]) -> Places {
    let root =
        std::env::temp_dir().join(format!("planora-plugin-host-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let p = Places {
        bundled: vec![root.join("mitgeliefert")],
        user: root.join("benutzer"),
        cache: root.join("cache"),
    };
    for paket in pakete {
        let file = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/data")
            .join(format!("{paket}.pcplugin"));
        let pkg = Package::read(&std::fs::read(file).unwrap()).unwrap();
        places::install(&p, &pkg, None).unwrap();
    }
    p
}

fn aufraeumen(p: &Places) {
    let _ = std::fs::remove_dir_all(p.user.parent().unwrap());
}

fn state(h: &PluginHost, id: &str) -> EntryState {
    h.entries()
        .iter()
        .find(|e| e.id == id)
        .unwrap()
        .state
        .clone()
}

fn failures(h: &PluginHost, id: &str) -> u8 {
    h.entries().iter().find(|e| e.id == id).unwrap().failures
}

/// Ruft `poll` auf, bis `id` nicht mehr lädt (höchstens 60 s); gibt alle Ereignisse zurück.
fn warten(h: &mut PluginHost, id: &str) -> Vec<HostEvent> {
    let start = Instant::now();
    let mut events = Vec::new();
    loop {
        events.extend(h.poll());
        if state(h, id) != EntryState::Loading {
            return events;
        }
        assert!(start.elapsed() < Duration::from_secs(60), "lädt zu lange");
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn gestartet(name: &str, pakete: &[&str]) -> (PluginHost, Places) {
    let p = orte(name, pakete);
    let mut h = PluginHost::new(p.clone());
    h.start_all(&BTreeMap::new());
    for id in pakete {
        let id = format!("planora.{id}");
        warten(&mut h, &id);
        assert_eq!(state(&h, &id), EntryState::Running);
    }
    (h, p)
}

fn ausfaelle(events: &[HostEvent]) -> usize {
    events
        .iter()
        .filter(|e| matches!(e, HostEvent::Failed { .. }))
        .count()
}

#[test]
fn start_registers_commands() {
    let (h, p) = gestartet("befehle", &["beispiel-hallo"]);
    let cmds = h.commands();
    let hallo = cmds
        .iter()
        .find(|c| c.full_id == "planora.beispiel-hallo.hallo")
        .expect("Befehl fehlt");
    assert_eq!(hallo.plugin, HALLO);
    assert_eq!(hallo.label, "Say hello");
    aufraeumen(&p);
}

#[test]
fn disabled_not_started() {
    let p = orte("aus", &["beispiel-hallo"]);
    let mut h = PluginHost::new(p.clone());
    let config = BTreeMap::from([(
        HALLO.to_string(),
        PluginState {
            enabled: false,
            ..Default::default()
        },
    )]);
    h.start_all(&config);
    assert_eq!(state(&h, HALLO), EntryState::Off);
    std::thread::sleep(Duration::from_millis(300));
    assert!(h.poll().is_empty());
    assert_eq!(state(&h, HALLO), EntryState::Off);
    assert!(h.commands().is_empty());
    assert_eq!(h.plugin_states().get(HALLO).map(|c| c.enabled), Some(false));

    // Einschalten startet es und meldet die Änderung zum Speichern.
    h.set_enabled(HALLO, true);
    let events = warten(&mut h, HALLO);
    assert!(events.iter().any(|e| matches!(e, HostEvent::Changed)));
    assert_eq!(state(&h, HALLO), EntryState::Running);
    assert!(
        !h.plugin_states().contains_key(HALLO),
        "Voreinstellung wird nicht geschrieben"
    );
    h.set_enabled(HALLO, false);
    assert_eq!(state(&h, HALLO), EntryState::Off);
    assert!(h.commands().is_empty());
    assert!(h.poll().iter().any(|e| matches!(e, HostEvent::Changed)));
    aufraeumen(&p);
}

#[test]
fn failure_counts_and_stops() {
    let (mut h, p) = gestartet("stopp", &["test-faelle"]);
    for n in 1..=3u8 {
        h.run_command("planora.test-faelle", "panik");
        h.poll();
        assert_eq!(failures(&h, FAELLE), n);
        if n < 3 {
            assert!(matches!(state(&h, FAELLE), EntryState::Failed(_)));
            assert!(
                h.commands().is_empty(),
                "ein ausgefallenes Plug-in hat keine Befehle"
            );
            h.restart(FAELLE);
            warten(&mut h, FAELLE);
            assert_eq!(state(&h, FAELLE), EntryState::Running);
        }
    }
    assert_eq!(state(&h, FAELLE), EntryState::Stopped);
    h.restart(FAELLE);
    std::thread::sleep(Duration::from_millis(300));
    h.poll();
    assert_eq!(state(&h, FAELLE), EntryState::Stopped);
    h.set_enabled(FAELLE, true);
    assert_eq!(state(&h, FAELLE), EntryState::Stopped);

    // Erst ein neuer Host (Programmneustart) startet es wieder.
    let mut h = PluginHost::new(p.clone());
    h.start_all(&BTreeMap::new());
    warten(&mut h, FAELLE);
    assert_eq!(state(&h, FAELLE), EntryState::Running);
    assert_eq!(failures(&h, FAELLE), 0);
    aufraeumen(&p);
}

#[test]
fn failure_event_once_per_failure() {
    let (mut h, p) = gestartet("ereignis", &["test-faelle"]);
    h.run_command("planora.test-faelle", "panik");
    let events = h.poll();
    assert_eq!(ausfaelle(&events), 1, "{events:?}");
    let Some(HostEvent::Failed {
        plugin,
        reason,
        kind,
    }) = events
        .iter()
        .find(|e| matches!(e, HostEvent::Failed { .. }))
    else {
        unreachable!()
    };
    assert_eq!(plugin, FAELLE);
    assert!(!reason.is_empty());
    // Eine Panik ist ein Trap: Absturz.
    assert_eq!(*kind, planora_plugin_host::FailKind::Crash);
    assert_eq!(ausfaelle(&h.poll()), 0);
    // Weitere Befehle an das ausgefallene Plug-in tun nichts.
    h.run_command("planora.test-faelle", "panik");
    assert_eq!(ausfaelle(&h.poll()), 0);
    assert_eq!(failures(&h, FAELLE), 1);

    // Ein Fehler, den das Plug-in selbst meldet, ist kein Ausfall, sondern eine Meldung.
    h.restart(FAELLE);
    warten(&mut h, FAELLE);
    h.run_command("planora.test-faelle", "fehler");
    let events = h.poll();
    assert_eq!(ausfaelle(&events), 0);
    assert!(events.iter().any(
        |e| matches!(e, HostEvent::Message { plugin, text, .. } if plugin == FAELLE && text.contains("absichtlich"))
    ));
    assert_eq!(state(&h, FAELLE), EntryState::Running);
    aufraeumen(&p);
}

/// Die Nachfragen (`Ask`) in `events`: (Anfrage, Recht, Generation).
fn asks(events: &[HostEvent]) -> Vec<(u64, Right, u64)> {
    events
        .iter()
        .filter_map(|e| match e {
            HostEvent::Ask {
                plugin,
                request,
                right,
                generation,
            } if plugin == FAELLE => Some((*request, *right, *generation)),
            _ => None,
        })
        .collect()
}

/// Die Netzanfragen in `events`: (Anfrage, Adresse, Generation).
fn nets(events: &[HostEvent]) -> Vec<(u64, String, u64)> {
    events
        .iter()
        .filter_map(|e| match e {
            HostEvent::Net {
                plugin,
                request,
                url,
                generation,
            } if plugin == FAELLE => Some((*request, url.clone(), *generation)),
            _ => None,
        })
        .collect()
}

#[test]
fn restart_resets_instance() {
    let (mut h, p) = gestartet("neustart", &["test-faelle"]);
    h.run_command("planora.test-faelle", "recht");
    let first = asks(&h.poll());
    assert_eq!(first.len(), 1);
    let (_, _, g1) = first[0];

    h.run_command("planora.test-faelle", "panik");
    h.poll();
    h.restart(FAELLE);
    warten(&mut h, FAELLE);
    assert_eq!(state(&h, FAELLE), EntryState::Running);
    assert!(
        h.commands()
            .iter()
            .any(|c| c.full_id == "planora.test-faelle.panik")
    );

    h.run_command("planora.test-faelle", "recht");
    let second = asks(&h.poll());
    assert_eq!(second.len(), 1, "die neue Instanz fragt wieder");
    let (req2, _, g2) = second[0];
    assert_ne!(g1, g2, "neue Generation");

    // Eine Antwort an die alte Generation wird still verworfen.
    h.answer(FAELLE, g1, req2, Answer::Allow);
    assert!(h.poll().is_empty());
    assert!(!h.plugin_states().contains_key(FAELLE));
    h.answer(FAELLE, g2, req2, Answer::Allow);
    assert!(h.poll().iter().any(|e| matches!(e, HostEvent::Changed)));
    assert_eq!(
        h.plugin_states()[FAELLE]
            .rights
            .get("net")
            .map(String::as_str),
        Some("allowed")
    );
    aufraeumen(&p);
}

#[test]
fn rights_and_net_through_mailbox() {
    let (mut h, p) = gestartet("netz", &["test-faelle"]);
    // Zwei Netzanfragen, solange gefragt wird: nur eine Nachfrage.
    h.run_command("planora.test-faelle", "netz");
    h.run_command("planora.test-faelle", "netz");
    let events = h.poll();
    let a = asks(&events);
    assert_eq!(a.len(), 1, "{events:?}");
    assert!(nets(&events).is_empty());
    let (req, right, g) = a[0];
    assert_eq!(right, Right::Net);

    // „Nur diesmal“: beide Anfragen gehen ins Netz, nichts zu speichern.
    h.answer(FAELLE, g, req, Answer::Once);
    let events = h.poll();
    let n = nets(&events);
    assert_eq!(n.len(), 2, "{events:?}");
    assert!(
        n.iter()
            .all(|(_, url, generation)| url == "https://example.org/" && *generation == g)
    );
    assert!(!events.iter().any(|e| matches!(e, HostEvent::Changed)));

    // Ergebnisse kommen beim nächsten `poll` an; eine alte Generation wird verworfen.
    h.net_result(
        FAELLE,
        g,
        n[0].0,
        RequestResult::Http(HttpResponse {
            status: 200,
            body: b"ok".to_vec(),
        }),
    );
    h.net_result(FAELLE, g + 1000, n[1].0, RequestResult::Failed("x".into()));
    assert!(h.poll().is_empty());
    assert_eq!(state(&h, FAELLE), EntryState::Running);

    // „Nur diesmal“ galt nur für diese Anfragen: die nächste fragt wieder.
    h.run_command("planora.test-faelle", "netz");
    let events = h.poll();
    let a = asks(&events);
    assert_eq!(a.len(), 1, "{events:?}");
    assert!(nets(&events).is_empty());
    h.answer(FAELLE, g, a[0].0, Answer::Allow);
    let events = h.poll();
    assert_eq!(nets(&events).len(), 1);
    assert!(events.iter().any(|e| matches!(e, HostEvent::Changed)));

    // Jetzt ist `net` dauerhaft erlaubt: direkt ins Netz, ohne Nachfrage.
    h.run_command("planora.test-faelle", "netz");
    let events = h.poll();
    assert!(asks(&events).is_empty());
    assert_eq!(nets(&events).len(), 1);

    // Zurückgenommen: es wird wieder gefragt, und die Änderung ist zu speichern.
    h.revoke(FAELLE, Right::Net);
    h.run_command("planora.test-faelle", "netz");
    let events = h.poll();
    assert!(events.iter().any(|e| matches!(e, HostEvent::Changed)));
    assert_eq!(asks(&events).len(), 1, "{events:?}");
    aufraeumen(&p);
}

#[test]
fn saved_rights_from_config() {
    let p = orte("gespeichert", &["test-faelle"]);
    let mut h = PluginHost::new(p.clone());
    let config = BTreeMap::from([(
        FAELLE.to_string(),
        PluginState {
            enabled: true,
            rights: BTreeMap::from([("net".to_string(), "denied".to_string())]),
            author: Some("Dennis Guse".to_string()),
            net_hosts: vec!["example.org".to_string()],
            source: Some("file".to_string()),
            settings: BTreeMap::new(),
        },
    )]);
    h.start_all(&config);
    warten(&mut h, FAELLE);
    // Abgelehnt: keine Nachfrage, kein Netz; das Ergebnis geht still an das Plug-in.
    h.run_command("planora.test-faelle", "netz");
    h.run_command("planora.test-faelle", "recht");
    let events = h.poll();
    assert!(asks(&events).is_empty(), "{events:?}");
    assert!(nets(&events).is_empty());
    assert_eq!(state(&h, FAELLE), EntryState::Running);
    assert_eq!(h.plugin_states(), config);
    aufraeumen(&p);
}

/// Ereignisse von `FAELLE`, die zur Instanz gehören (Nachfrage, Netz, Dialog).
fn instanz_ereignisse(events: &[HostEvent]) -> usize {
    events
        .iter()
        .filter(|e| match e {
            HostEvent::Ask { plugin, .. }
            | HostEvent::Net { plugin, .. }
            | HostEvent::OpenDialog { plugin, .. } => plugin == FAELLE,
            _ => false,
        })
        .count()
}

#[test]
fn events_dropped_after_failure_or_stop() {
    let (mut h, p) = gestartet("verworfen", &["test-faelle"]);
    // Dialog und Nachfrage stehen noch im Ausgang, dann fällt das Plug-in aus.
    h.run_command("planora.test-faelle", "langsam-dialog");
    h.run_command("planora.test-faelle", "recht");
    h.run_command("planora.test-faelle", "panik");
    let events = h.poll();
    assert_eq!(instanz_ereignisse(&events), 0, "{events:?}");
    assert_eq!(ausfaelle(&events), 1);

    // Dasselbe beim Neustart und beim Ausschalten.
    h.restart(FAELLE);
    warten(&mut h, FAELLE);
    h.run_command("planora.test-faelle", "recht");
    h.restart(FAELLE);
    let events = warten(&mut h, FAELLE);
    assert_eq!(instanz_ereignisse(&events), 0, "{events:?}");
    h.run_command("planora.test-faelle", "netz");
    h.set_enabled(FAELLE, false);
    let events = h.poll();
    assert_eq!(instanz_ereignisse(&events), 0, "{events:?}");
    assert!(events.iter().any(|e| matches!(e, HostEvent::Changed)));
    aufraeumen(&p);
}

#[test]
fn rescan_restarts_changed_only() {
    let (mut h, p) = gestartet("rescan", &["test-faelle", "beispiel-hallo"]);
    h.run_command("planora.test-faelle", "recht");
    let (_, _, g1) = asks(&h.poll())[0];

    // Neuere Version installiert (wie „Plug-in installieren…“ mit einem neueren Paket).
    let toml = p.user.join(FAELLE).join("plugin.toml");
    let text = std::fs::read_to_string(&toml).unwrap();
    std::fs::write(
        &toml,
        text.replace("version = \"0.1.0\"", "version = \"0.2.0\""),
    )
    .unwrap();
    h.rescan(&BTreeMap::new());
    assert_eq!(state(&h, FAELLE), EntryState::Loading);
    assert_eq!(
        state(&h, HALLO),
        EntryState::Running,
        "unverändert läuft weiter"
    );
    warten(&mut h, FAELLE);
    assert_eq!(state(&h, FAELLE), EntryState::Running);
    let e = h.entries().iter().find(|e| e.id == FAELLE).unwrap();
    assert_eq!(
        e.found[e.active.unwrap()].manifest.version.to_string(),
        "0.2.0"
    );
    h.run_command("planora.test-faelle", "recht");
    let (_, _, g2) = asks(&h.poll())[0];
    assert_ne!(g1, g2, "neue Generation");
    assert!(
        h.commands()
            .iter()
            .any(|c| c.full_id == "planora.beispiel-hallo.hallo")
    );

    // Entfernt: verschwindet; neu installiert und in `states` ausgeschaltet: bleibt aus.
    places::uninstall(&p, HALLO).unwrap();
    h.rescan(&BTreeMap::new());
    assert!(h.entries().iter().all(|e| e.id != HALLO));
    assert!(h.commands().iter().all(|c| c.plugin != HALLO));
    let file = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/data/beispiel-hallo.pcplugin");
    places::install(
        &p,
        &Package::read(&std::fs::read(file).unwrap()).unwrap(),
        None,
    )
    .unwrap();
    let aus = BTreeMap::from([(
        HALLO.to_string(),
        PluginState {
            enabled: false,
            ..Default::default()
        },
    )]);
    h.rescan(&aus);
    assert_eq!(state(&h, HALLO), EntryState::Off);
    assert_eq!(state(&h, FAELLE), EntryState::Running);
    aufraeumen(&p);
}

/// test-faelle installiert und gestartet, `net` dauerhaft erlaubt (wie aus der Konfiguration).
fn mit_netzrecht(name: &str, bundled_too: bool) -> (PluginHost, Places) {
    let p = orte(name, &["test-faelle"]);
    if bundled_too {
        let bundled = Places {
            bundled: Vec::new(),
            user: p.bundled[0].clone(),
            cache: p.cache.clone(),
        };
        let file =
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/data/test-faelle.pcplugin");
        places::install(
            &bundled,
            &Package::read(&std::fs::read(file).unwrap()).unwrap(),
            None,
        )
        .unwrap();
    }
    let mut h = PluginHost::new(p.clone());
    h.start_all(&BTreeMap::from([(
        FAELLE.to_string(),
        PluginState {
            enabled: true,
            rights: BTreeMap::from([("net".to_string(), "allowed".to_string())]),
            author: Some("Dennis Guse".to_string()),
            net_hosts: vec!["example.org".to_string()],
            source: Some("file".to_string()),
            settings: BTreeMap::new(),
        },
    )]));
    warten(&mut h, FAELLE);
    assert_eq!(state(&h, FAELLE), EntryState::Running);
    assert_eq!(net(&h), Some(Grant::Allowed));
    (h, p)
}

fn net(h: &PluginHost) -> Option<Grant> {
    h.entries()
        .iter()
        .find(|e| e.id == FAELLE)
        .unwrap()
        .rights
        .state(Right::Net)
}

/// Ändert das installierte plugin.toml von test-faelle (wie ein Ersetzen durch ein neues Paket).
fn manifest_aendern(p: &Places, from: &str, to: &str) {
    let toml = p.user.join(FAELLE).join("plugin.toml");
    let text = std::fs::read_to_string(&toml).unwrap();
    assert!(text.contains(from), "{text}");
    std::fs::write(&toml, text.replace(from, to)).unwrap();
}

#[test]
fn replace_keeps_rights_of_same_author_only() {
    // Gleicher Autor, neue Version: das Recht bleibt.
    let (mut h, p) = mit_netzrecht("ersetzen-autor", false);
    manifest_aendern(&p, "version = \"0.1.0\"", "version = \"0.2.0\"");
    h.rescan(&BTreeMap::new());
    warten(&mut h, FAELLE);
    assert_eq!(net(&h), Some(Grant::Allowed), "gleicher Autor");
    // Rechner nur anders geschrieben: bleibt (ohne Rücksicht auf Groß- und Kleinschreibung).
    manifest_aendern(&p, "\"example.org\"", "\"EXAMPLE.org\"");
    manifest_aendern(&p, "version = \"0.2.0\"", "version = \"0.2.1\"");
    h.rescan(&BTreeMap::new());
    warten(&mut h, FAELLE);
    assert_eq!(net(&h), Some(Grant::Allowed), "gleiche Rechner");
    // Andere Rechner: `net` fällt weg.
    manifest_aendern(&p, "\"EXAMPLE.org\"", "\"example.com\"");
    manifest_aendern(&p, "version = \"0.2.1\"", "version = \"0.3.0\"");
    h.rescan(&BTreeMap::new());
    warten(&mut h, FAELLE);
    assert_eq!(net(&h), None, "andere Rechner");
    assert!(
        !h.plugin_states().contains_key(FAELLE),
        "nichts mehr zu speichern"
    );
    aufraeumen(&p);

    // Anderer Autor: alle Rechte fallen weg.
    let (mut h, p) = mit_netzrecht("ersetzen-fremd", false);
    manifest_aendern(&p, "author = \"Dennis Guse\"", "author = \"Jemand anders\"");
    manifest_aendern(&p, "version = \"0.1.0\"", "version = \"0.2.0\"");
    h.rescan(&BTreeMap::new());
    warten(&mut h, FAELLE);
    assert_eq!(net(&h), None, "anderer Autor");
    aufraeumen(&p);

    // Ein Recht, das die neue Version nicht mehr verlangt, fällt weg.
    let (mut h, p) = mit_netzrecht("ersetzen-ohne-netz", false);
    manifest_aendern(&p, "rights = [\"net\"]", "rights = []");
    manifest_aendern(&p, "net-hosts = [\"example.org\"]", "");
    manifest_aendern(&p, "version = \"0.1.0\"", "version = \"0.2.0\"");
    h.rescan(&BTreeMap::new());
    warten(&mut h, FAELLE);
    assert_eq!(state(&h, FAELLE), EntryState::Running);
    assert_eq!(net(&h), None, "nicht mehr verlangt");
    aufraeumen(&p);
}

#[test]
fn forget_state_leaves_bundled_copy_without_rights() {
    let (mut h, p) = mit_netzrecht("vergessen", true);
    let e = h.entries().iter().find(|e| e.id == FAELLE).unwrap();
    assert_eq!(e.found.len(), 2);
    assert_eq!(e.found[e.active.unwrap()].origin, places::Origin::User);
    places::uninstall(&p, FAELLE).unwrap();
    h.forget_state(FAELLE);
    // Der Stand der Konfiguration (noch mit dem Recht) zählt nach dem Vergessen nicht mehr.
    h.rescan(&BTreeMap::new());
    warten(&mut h, FAELLE);
    let e = h.entries().iter().find(|e| e.id == FAELLE).unwrap();
    assert_eq!(e.found[e.active.unwrap()].origin, places::Origin::Bundled);
    assert_eq!(state(&h, FAELLE), EntryState::Running);
    assert_eq!(net(&h), None);
    assert!(!h.plugin_states().contains_key(FAELLE));
    aufraeumen(&p);
}

#[test]
fn replaced_restarts_same_version() {
    let (mut h, p) = mit_netzrecht("gleiche-version", false);
    h.run_command("planora.test-faelle", "netz");
    let g1 = h.poll().iter().find_map(|e| match e {
        HostEvent::Net { generation, .. } | HostEvent::Ask { generation, .. } => Some(*generation),
        _ => None,
    });
    let old = {
        let e = h.entries().iter().find(|e| e.id == FAELLE).unwrap();
        e.found[e.active.unwrap()].clone()
    };
    // Gleiche Version erneut installiert (anderer Autor): rescan lässt es laufen, `replaced`
    // gleicht die Rechte ab und startet neu.
    manifest_aendern(&p, "author = \"Dennis Guse\"", "author = \"Jemand anders\"");
    h.rescan(&BTreeMap::new());
    assert_eq!(
        state(&h, FAELLE),
        EntryState::Running,
        "rescan allein startet nicht neu"
    );
    h.replaced(FAELLE, Some(&old));
    assert_eq!(state(&h, FAELLE), EntryState::Loading, "neu gestartet");
    assert_eq!(net(&h), None, "anderer Autor");
    warten(&mut h, FAELLE);
    assert_eq!(state(&h, FAELLE), EntryState::Running);
    h.run_command("planora.test-faelle", "netz");
    let g2 = h.poll().iter().find_map(|e| match e {
        HostEvent::Net { generation, .. } | HostEvent::Ask { generation, .. } => Some(*generation),
        _ => None,
    });
    assert!(
        g1.is_some() && g2.is_some() && g1 != g2,
        "neue Generation: {g1:?} {g2:?}"
    );
    aufraeumen(&p);
}

/// Gespeicherte Rechte gelten beim Start nur für dasselbe Plug-in wie beim Erteilen: gleicher
/// Autor, für `net` dieselben Rechner (Groß- und Kleinschreibung egal); Rechte, die das Manifest
/// nicht verlangt, fallen weg. Einträge ohne gespeicherten Autor (frühere Stände dieses Zweigs)
/// gelten als unbekannt: neu fragen.
#[test]
fn saved_rights_need_same_author_and_hosts() {
    let faelle_von = |author: Option<&str>, hosts: &[&str], source: Option<&str>| PluginState {
        enabled: true,
        rights: BTreeMap::from([
            ("net".to_string(), "allowed".to_string()),
            ("model-read".to_string(), "allowed".to_string()),
        ]),
        author: author.map(str::to_string),
        net_hosts: hosts.iter().map(|h| h.to_string()).collect(),
        source: source.map(str::to_string),
        settings: BTreeMap::new(),
    };
    let faelle = |author: Option<&str>, hosts: &[&str]| faelle_von(author, hosts, Some("file"));
    let cases = [
        (
            "gleich",
            faelle(Some("Dennis Guse"), &["example.org"]),
            Some(Grant::Allowed),
        ),
        (
            "gross",
            faelle(Some("Dennis Guse"), &["EXAMPLE.org"]),
            Some(Grant::Allowed),
        ),
        ("unbekannt", faelle(None, &["example.org"]), None),
        (
            "fremd",
            faelle(Some("Jemand anderes"), &["example.org"]),
            None,
        ),
        (
            "rechner",
            faelle(Some("Dennis Guse"), &["example.com"]),
            None,
        ),
        ("ohne-rechner", faelle(Some("Dennis Guse"), &[]), None),
        // Herkunft: unbekannt (früherer Stand) oder eine andere als die Datei: neu fragen.
        (
            "herkunft-fehlt",
            faelle_von(Some("Dennis Guse"), &["example.org"], None),
            None,
        ),
        (
            "herkunft-link",
            faelle_von(
                Some("Dennis Guse"),
                &["example.org"],
                Some("https://github.com/a/b"),
            ),
            None,
        ),
        (
            "herkunft-mitgeliefert",
            faelle_von(Some("Dennis Guse"), &["example.org"], Some("bundled")),
            None,
        ),
    ];
    for (name, saved, expected) in cases {
        let p = orte(&format!("autor-{name}"), &["test-faelle"]);
        let mut h = PluginHost::new(p.clone());
        h.start_all(&BTreeMap::from([(FAELLE.to_string(), saved)]));
        warten(&mut h, FAELLE);
        assert_eq!(net(&h), expected, "{name}");
        let e = h.entries().iter().find(|e| e.id == FAELLE).unwrap();
        assert_eq!(
            e.rights.state(Right::ModelRead),
            None,
            "{name}: nicht verlangt"
        );
        // Gespeichert wird mit Autor und Rechnern des laufenden Manifests.
        let states = h.plugin_states();
        match expected {
            Some(_) => {
                let s = &states[FAELLE];
                assert_eq!(s.author.as_deref(), Some("Dennis Guse"), "{name}");
                assert_eq!(s.net_hosts, ["example.org"], "{name}");
                assert_eq!(s.source.as_deref(), Some("file"), "{name}");
                assert_eq!(
                    s.rights,
                    BTreeMap::from([("net".to_string(), "allowed".to_string())])
                );
            }
            None => assert!(!states.contains_key(FAELLE), "{name}: {states:?}"),
        }
        aufraeumen(&p);
    }
}

/// Messung für Task 9 (Start der Plug-ins ohne und mit Zwischenspeicher):
/// `cargo test --release -p planora-plugin-host --test host messung_start -- --ignored --nocapture`.
/// Kein Test im üblichen Sinn: sie schreibt nur Zeiten nach stderr.
#[test]
#[ignore = "Messung, siehe docs/plugins/entwickler.md"]
fn messung_start() {
    let leer = orte("messung-leer", &[]);
    let t = Instant::now();
    let mut h = PluginHost::new(leer.clone());
    h.start_all(&BTreeMap::new());
    let ohne = t.elapsed();
    drop(h);
    aufraeumen(&leer);

    let p = orte("messung", &["beispiel-hallo", "test-faelle"]);
    let mut zeiten = Vec::new();
    for _ in 0..2 {
        let t = Instant::now();
        let mut h = PluginHost::new(p.clone());
        h.start_all(&BTreeMap::new());
        for id in [HALLO, FAELLE] {
            warten(&mut h, id);
            assert_eq!(state(&h, id), EntryState::Running);
        }
        zeiten.push(t.elapsed());
        drop(h);
    }
    aufraeumen(&p);
    eprintln!("MESSUNG ohne Plug-ins: {ohne:?}");
    eprintln!("MESSUNG erster Start (Übersetzen): {:?}", zeiten[0]);
    eprintln!("MESSUNG zweiter Start (Zwischenspeicher): {:?}", zeiten[1]);
}

/// Ein Plug-in, das in jedem `on-result` ~100 ms rechnet und neue Arbeit anfordert, hält die
/// Oberfläche je Bild höchstens ~200 ms plus eine Frist auf und wird nach drei solchen Bildern
/// angehalten (ein Ausfall „zu viel Arbeit“).
#[test]
fn endless_work_in_on_result_is_stopped() {
    let (mut h, p) = gestartet("dauerlast", &["test-faelle"]);
    h.run_command(FAELLE, "dauerlast");
    let mut events = Vec::new();
    let mut bilder = 0;
    while matches!(state(&h, FAELLE), EntryState::Running) {
        bilder += 1;
        assert!(bilder <= 10, "nicht angehalten");
        let t = Instant::now();
        events.extend(h.poll());
        let dauer = t.elapsed();
        // Budget 200 ms, eine angefangene Zustellung darf bis zu ihrer Frist (200 ms) laufen.
        assert!(
            dauer < Duration::from_millis(700),
            "Bild {bilder}: {dauer:?}"
        );
    }
    assert_eq!(bilder, 3, "drei Bilder hintereinander über dem Budget");
    let reason = planora_i18n::tr!("plugin-too-much-work");
    assert_eq!(state(&h, FAELLE), EntryState::Failed(reason.clone()));
    assert!(events.iter().any(
        |e| matches!(e, HostEvent::Failed { plugin, reason: r, kind: planora_plugin_host::FailKind::Timeout } if plugin == FAELLE && *r == reason)
    ));
    assert_eq!(failures(&h, FAELLE), 1);
    aufraeumen(&p);
}

/// WASI-Sockets sind aus: der Versuch scheitert als Fehler des Plug-ins (kein Ausfall), und es
/// kommt keine Verbindung an.
#[test]
fn sockets_are_refused() {
    let listener = std::net::TcpListener::bind("127.0.0.1:47613").ok();
    if let Some(l) = &listener {
        l.set_nonblocking(true).unwrap();
    }
    let (mut h, p) = gestartet("socket", &["test-faelle"]);
    h.run_command(FAELLE, "socket");
    let events = h.poll();
    let text = events
        .iter()
        .find_map(|e| match e {
            HostEvent::Message { plugin, text, .. } if plugin == FAELLE => Some(text.clone()),
            _ => None,
        })
        .unwrap_or_else(|| panic!("keine Fehlermeldung: {events:?}"));
    assert!(text.starts_with("socket: "), "{text}");
    assert_eq!(state(&h, FAELLE), EntryState::Running);
    if let Some(l) = &listener {
        std::thread::sleep(Duration::from_millis(100));
        assert!(l.accept().is_err(), "eine Verbindung kam an");
    }
    aufraeumen(&p);
}

/// Ein neuer Stand (andere Version) beginnt ohne Ausfälle, auch ein angehaltenes Plug-in.
#[test]
fn new_version_resets_failures() {
    let (mut h, p) = gestartet("ausfaelle-neu", &["test-faelle"]);
    for _ in 0..3 {
        h.run_command(FAELLE, "panik");
        h.poll();
        h.restart(FAELLE);
        warten(&mut h, FAELLE);
    }
    assert_eq!(state(&h, FAELLE), EntryState::Stopped);
    // Gleicher Stand: bleibt angehalten.
    h.rescan(&BTreeMap::new());
    assert_eq!(state(&h, FAELLE), EntryState::Stopped);
    manifest_aendern(&p, "version = \"0.1.0\"", "version = \"0.2.0\"");
    h.rescan(&BTreeMap::new());
    warten(&mut h, FAELLE);
    assert_eq!(state(&h, FAELLE), EntryState::Running);
    assert_eq!(failures(&h, FAELLE), 0);
    aufraeumen(&p);
}

/// Die Laufzeit (mit Epochen-Takt) entsteht erst mit dem ersten Plug-in.
#[test]
fn runtime_only_with_plugins() {
    let leer = orte("ohne-laufzeit", &[]);
    let mut h = PluginHost::new(leer.clone());
    h.start_all(&BTreeMap::new());
    h.poll();
    assert!(!h.runtime_started());
    aufraeumen(&leer);

    let p = orte("mit-laufzeit", &["beispiel-hallo"]);
    let mut h = PluginHost::new(p.clone());
    assert!(!h.runtime_started());
    h.start_all(&BTreeMap::new());
    assert!(h.runtime_started());
    warten(&mut h, HALLO);
    aufraeumen(&p);
}

/// Beim Start fallen Einträge des Zwischenspeichers weg, die keinem gefundenen Plug-in gehören.
#[test]
fn cache_pruned_at_start() {
    let p = orte("cache-aufraeumen", &["beispiel-hallo"]);
    let mut h = PluginHost::new(p.clone());
    h.start_all(&BTreeMap::new());
    warten(&mut h, HALLO);
    drop(h);
    let eintraege = |p: &Places| -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(&p.cache)
            .unwrap()
            .filter_map(Result::ok)
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.ends_with(".cwasm"))
            .collect();
        v.sort();
        v
    };
    let eigen = eintraege(&p);
    assert_eq!(eigen.len(), 1, "{eigen:?}");
    let fremd = p
        .cache
        .join(format!("{}-0011223344556677.cwasm", "ab".repeat(32)));
    std::fs::write(&fremd, b"alt").unwrap();
    let mut h = PluginHost::new(p.clone());
    h.start_all(&BTreeMap::new());
    warten(&mut h, HALLO);
    let start = Instant::now();
    while fremd.exists() {
        assert!(
            start.elapsed() < Duration::from_secs(20),
            "nicht aufgeräumt"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(eintraege(&p), eigen, "der eigene Eintrag bleibt");
    drop(h);
    aufraeumen(&p);
}

/// Rechte gehen beim Ersetzen nur auf ein Plug-in derselben Herkunft über: aus einer Datei
/// installiert, dann über einen Repo-Link ersetzt (`herkunft.json`), fällt `net`.
#[test]
fn replace_from_other_source_drops_rights() {
    let (mut h, p) = mit_netzrecht("ersetzen-herkunft", false);
    manifest_aendern(&p, "version = \"0.1.0\"", "version = \"0.2.0\"");
    places::write_provenance(
        &p.user.join(FAELLE),
        &places::Provenance {
            link: "https://github.com/jemand/faelle".into(),
            tag: "v0.2.0".into(),
            catalog: false,
        },
    )
    .unwrap();
    h.rescan(&BTreeMap::new());
    warten(&mut h, FAELLE);
    assert_eq!(net(&h), None, "andere Herkunft");
    aufraeumen(&p);
}

// ---------------------------------------------------------------------------------------------
// Etappe 2, Task 3: Dokument, Baum, Modell und Dateien mit einer Nachbildung der
// `HostServices` des Programms.
// ---------------------------------------------------------------------------------------------

/// Was die Nachbildung der Programmdienste mitschreibt und liefert.
#[derive(Default)]
struct DiensteStand {
    /// Aufrufe in Reihenfolge, z. B. `"begin:schritt"`, `"set:1:a"`, `"commit"`.
    aufrufe: Vec<String>,
    /// Die fertigen Namen der Schritte aus `begin`.
    namen: Vec<String>,
    /// Rechte, die das Programm umsetzt.
    angebot: BTreeSet<Right>,
    /// So lange braucht jeder Aufruf (eine langsame Platte).
    verzoegerung: Duration,
    /// Eingefügte Körper (Kennungen ab 101).
    koerper: u64,
}

#[derive(Clone, Default)]
struct Dienste(Arc<Mutex<DiensteStand>>);

impl Dienste {
    fn mit_angebot(rechte: &[Right]) -> Dienste {
        let d = Dienste::default();
        d.0.lock().unwrap().angebot = rechte.iter().copied().collect();
        d
    }

    fn aufrufe(&self) -> Vec<String> {
        self.0.lock().unwrap().aufrufe.clone()
    }

    fn merken(&self, plugin: &str, aufruf: String) {
        assert_eq!(plugin, FAELLE);
        let mut s = self.0.lock().unwrap();
        s.aufrufe.push(aufruf);
        let d = s.verzoegerung;
        drop(s);
        std::thread::sleep(d);
    }
}

impl HostServices for Dienste {
    fn offers(&self, right: Right) -> bool {
        self.0.lock().unwrap().angebot.contains(&right)
    }
    fn document_get(&mut self, plugin: &str) -> Option<Section> {
        self.merken(plugin, "get".into());
        Some(Section {
            schema: 1,
            bytes: b"alt".to_vec(),
        })
    }
    fn document_begin(
        &mut self,
        plugin: &str,
        label_key: &str,
        label: &str,
        long: bool,
    ) -> Result<(), String> {
        self.0.lock().unwrap().namen.push(label.to_string());
        let art = if long { "begin-long" } else { "begin" };
        self.merken(plugin, format!("{art}:{label_key}"));
        Ok(())
    }
    fn document_set(&mut self, plugin: &str, section: Section) -> Result<(), String> {
        let text = String::from_utf8_lossy(&section.bytes).into_owned();
        self.merken(plugin, format!("set:{}:{text}", section.schema));
        Ok(())
    }
    fn document_remove(&mut self, plugin: &str) -> Result<(), String> {
        self.merken(plugin, "remove".into());
        Ok(())
    }
    fn document_commit(&mut self, plugin: &str) -> Result<(), String> {
        self.merken(plugin, "commit".into());
        Ok(())
    }
    fn document_rollback(&mut self, plugin: &str) {
        self.merken(plugin, "rollback".into());
    }
    fn files_read(&mut self, plugin: &str, handle: u64) -> Result<Vec<u8>, String> {
        self.merken(plugin, format!("files-read:{handle}"));
        Ok(b"abc".to_vec())
    }
    fn files_write(&mut self, plugin: &str, handle: u64, bytes: &[u8]) -> Result<(), String> {
        self.merken(plugin, format!("files-write:{handle}:{}", bytes.len()));
        Ok(())
    }
    fn folder_list(&mut self, plugin: &str, rel: &str) -> Result<Vec<String>, String> {
        self.merken(plugin, format!("folder-list:{rel}"));
        Ok(Vec::new())
    }
    fn folder_read(&mut self, plugin: &str, rel: &str) -> Result<Vec<u8>, String> {
        self.merken(plugin, format!("folder-read:{rel}"));
        Ok(Vec::new())
    }
    fn folder_write(&mut self, plugin: &str, rel: &str, bytes: &[u8]) -> Result<(), String> {
        self.merken(plugin, format!("folder-write:{rel}:{}", bytes.len()));
        Ok(())
    }
    fn model_sketches(&mut self, plugin: &str) -> Result<Vec<SketchInfo>, String> {
        self.merken(plugin, "sketches".into());
        Ok(vec![SketchInfo {
            id: 7,
            name: "Skizze1".into(),
            plane: Placement {
                origin: (0.0, 0.0, 0.0),
                x_dir: (1.0, 0.0, 0.0),
                normal: (0.0, 0.0, 1.0),
            },
        }])
    }
    fn model_profiles(&mut self, plugin: &str, sketch: u64) -> Result<Vec<Profile>, String> {
        self.merken(plugin, format!("profiles:{sketch}"));
        Ok(vec![Profile {
            outer: vec![Segment::Line((0.0, 0.0, 1.0, 0.0))],
            holes: Vec::new(),
            key: String::new(),
        }])
    }
    fn bodies_insert(
        &mut self,
        plugin: &str,
        recipe: BodyRecipe,
        props: BodyProps,
        params: Vec<u8>,
    ) -> Result<u64, String> {
        let text = format!(
            "insert:{}:{}:{}",
            anleitung(&recipe),
            merkmale(&props),
            params.len()
        );
        self.merken(plugin, text);
        let mut s = self.0.lock().unwrap();
        s.koerper += 1;
        Ok(100 + s.koerper)
    }
    fn bodies_replace(
        &mut self,
        plugin: &str,
        body: u64,
        recipe: BodyRecipe,
        props: BodyProps,
        params: Vec<u8>,
    ) -> Result<(), String> {
        let text = format!(
            "replace:{body}:{}:{}:{}",
            anleitung(&recipe),
            merkmale(&props),
            params.len()
        );
        self.merken(plugin, text);
        Ok(())
    }
    fn bodies_remove(&mut self, plugin: &str, body: u64) -> Result<(), String> {
        self.merken(plugin, format!("remove-body:{body}"));
        Ok(())
    }
    fn bodies_own(&mut self, plugin: &str) -> Result<Vec<BodyInfo>, String> {
        self.merken(plugin, "own".into());
        Ok(vec![BodyInfo {
            id: 101,
            name: "Quader".into(),
            owner: Some(plugin.into()),
            min: (0.0, 0.0, 0.0),
            max: (10.0, 10.0, 5.0),
            volume: Some(500.0),
        }])
    }
}

/// Kurzform eines Profils: Segmente außen, je Loch die Segmente, Punkte der Polylinien, Schlüssel.
fn profil_text(p: &Profile) -> String {
    let punkte = |segs: &[Segment]| -> usize {
        segs.iter()
            .map(|s| match s {
                Segment::Polyline(v) => v.len(),
                _ => 0,
            })
            .sum()
    };
    let loecher: Vec<String> = p.holes.iter().map(|h| h.len().to_string()).collect();
    let alle = punkte(&p.outer) + p.holes.iter().map(|h| punkte(h)).sum::<usize>();
    format!("{}/{}/{alle}/{}", p.outer.len(), loecher.join("+"), p.key)
}

/// Kurzform einer Bauanleitung, wie sie beim Programm ankommt.
fn anleitung(r: &BodyRecipe) -> String {
    match r {
        BodyRecipe::Extrude(e) => format!("extrude {} {}", profil_text(&e.profile), e.depth),
        BodyRecipe::Revolve(d) => format!("revolve {} {}", profil_text(&d.profile), d.angle),
        BodyRecipe::Step(s) => {
            format!("step {} {}", String::from_utf8_lossy(&s.bytes), s.pose.r2.2)
        }
        BodyRecipe::Mesh(m) => format!("mesh {} {:?} {}", m.points.len(), m.indices, m.points[1].0),
    }
}

/// Kurzform der Eigenschaften.
fn merkmale(p: &BodyProps) -> String {
    format!("{} {:?} {:?} {:?}", p.name, p.color, p.folder, p.note)
}

/// Startet test-faelle mit den Rechten `rechte` im Manifest und der Nachbildung `d`.
fn mit_diensten(name: &str, rechte: &str, d: &Dienste) -> (PluginHost, Places) {
    let p = orte(name, &["test-faelle"]);
    manifest_aendern(&p, "rights = [\"net\"]", rechte);
    let mut h = PluginHost::new(p.clone());
    h.set_services(Box::new(d.clone()));
    h.start_all(&BTreeMap::new());
    warten(&mut h, FAELLE);
    assert_eq!(state(&h, FAELLE), EntryState::Running);
    (h, p)
}

/// Die Meldungen von test-faelle in `events`.
fn meldungen(events: &[HostEvent]) -> Vec<(Level, String)> {
    events
        .iter()
        .filter_map(|e| match e {
            HostEvent::Message {
                plugin,
                level,
                text,
            } if plugin == FAELLE => Some((*level, text.clone())),
            _ => None,
        })
        .collect()
}

const NUR_NETZ: &str = "rights = [\"net\"]";

#[test]
fn transaction_commit_once() {
    let d = Dienste::default();
    let (mut h, p) = mit_diensten("tx-einmal", NUR_NETZ, &d);
    h.run_command(FAELLE, "transaktion");
    assert!(meldungen(&h.poll()).is_empty());
    assert_eq!(
        d.aufrufe(),
        ["begin:schritt", "set:1:a", "set:1:b", "commit"]
    );
    // `commit` ohne `set`/`remove`: Ok, aber kein Schritt (kein `commit` beim Programm).
    h.run_command(FAELLE, "leer-commit");
    assert!(meldungen(&h.poll()).is_empty());
    let aufrufe = d.aufrufe();
    assert_eq!(aufrufe[4..], ["begin:leer", "rollback"]);
    assert_eq!(aufrufe.iter().filter(|a| *a == "commit").count(), 1);
    aufraeumen(&p);
}

/// Der Name des Schritts wird während des Aufrufs übersetzt (Sprache des Plug-ins); ohne
/// Übersetzung heißt er „{Name}: {Schlüssel}“.
#[test]
fn begin_label_is_translated_during_call() {
    let d = Dienste::default();
    let p = orte("tx-name", &["test-faelle"]);
    let mut h = PluginHost::new(p.clone());
    h.set_language("de");
    h.set_services(Box::new(d.clone()));
    h.start_all(&BTreeMap::new());
    warten(&mut h, FAELLE);
    h.run_command(FAELLE, "transaktion");
    h.run_command(FAELLE, "offen");
    assert_eq!(d.0.lock().unwrap().namen, ["Schritt", "Test-Fälle: offen"]);
    aufraeumen(&p);
}

#[test]
fn open_transaction_rolled_back_after_call() {
    let d = Dienste::default();
    let (mut h, p) = mit_diensten("tx-offen", NUR_NETZ, &d);
    h.run_command(FAELLE, "offen");
    assert!(meldungen(&h.poll()).is_empty());
    assert_eq!(d.aufrufe(), ["begin:offen", "set:1:x", "rollback"]);
    // Danach ist keine Transaktion mehr offen: `set` scheitert.
    h.run_command(FAELLE, "ohne-begin");
    let m = meldungen(&h.poll());
    assert_eq!(m.len(), 1, "{m:?}");
    assert_eq!(m[0].0, Level::Error);
    assert_eq!(d.aufrufe().len(), 3);
    aufraeumen(&p);
}

#[test]
fn open_transaction_rolled_back_on_trap() {
    let d = Dienste::default();
    let (mut h, p) = mit_diensten("tx-absturz", NUR_NETZ, &d);
    h.run_command(FAELLE, "offen-panik");
    let events = h.poll();
    assert_eq!(ausfaelle(&events), 1, "{events:?}");
    assert_eq!(d.aufrufe(), ["begin:panik", "set:1:y", "rollback"]);
    aufraeumen(&p);
}

/// Etappe 5, Task 7: Der Schritt-Text bekommt die Argumente; ein langer Schritt bleibt über das
/// Ende des Aufrufs offen, ein zweites `begin` scheitert mit `transaction-open`, und nach dem
/// Verwerfen durch das Programm wirkt nichts mehr auf ihn.
#[test]
fn long_step_survives_calls() {
    let d = Dienste::default();
    let p = orte("tx-lang", &["test-faelle"]);
    let mut h = PluginHost::new(p.clone());
    h.set_language("de");
    h.set_services(Box::new(d.clone()));
    h.start_all(&BTreeMap::new());
    warten(&mut h, FAELLE);
    h.run_command(FAELLE, "schritt-wert");
    h.run_command(FAELLE, "lang-beginn");
    assert!(h.has_long_step(FAELLE));
    h.run_command(FAELLE, "lang-setzen-a");
    h.run_command(FAELLE, "lang-beginn");
    let m = meldungen(&h.poll());
    assert!(
        m.iter().any(|(_, t)| t.contains("transaction-open")),
        "{m:?}"
    );
    h.run_command(FAELLE, "lang-ende");
    assert!(!h.has_long_step(FAELLE));
    assert_eq!(
        d.0.lock().unwrap().namen,
        ["Rechteck 3 verschieben", "Rechteck 1 verschieben"]
    );
    assert_eq!(
        d.aufrufe()[3..],
        ["begin-long:schritt-zug", "set:1:a", "commit"]
    );
    // Vom Programm verworfen: `set` danach scheitert ohne Aufruf der Dienste.
    h.run_command(FAELLE, "lang-beginn");
    h.long_step_cancelled(FAELLE);
    assert!(!h.has_long_step(FAELLE));
    let n = d.aufrufe().len();
    h.run_command(FAELLE, "lang-setzen-a");
    assert_eq!(d.aufrufe().len(), n);
    // Ende der Instanz mit offenem Schritt: das Programm bekommt `rollback`.
    h.run_command(FAELLE, "lang-beginn");
    h.restart(FAELLE);
    assert_eq!(d.aufrufe().last().map(String::as_str), Some("rollback"));
    aufraeumen(&p);
}

/// E5-024: Ein offener langer Schritt endet mit dem Plug-in in jedem Fall mit genau einem
/// `rollback` an die Dienste: beim Absturz, beim Abschalten und beim Neustart.
#[test]
fn end_long_step_closes_sections() {
    for (name, ende) in [("absturz", 0), ("abschalten", 1), ("neustart", 2)] {
        let d = Dienste::default();
        let (mut h, p) = mit_diensten(&format!("lang-ende-{name}"), NUR_NETZ, &d);
        h.run_command(FAELLE, "lang-beginn");
        assert!(h.has_long_step(FAELLE));
        match ende {
            0 => h.run_command(FAELLE, "panik"),
            1 => h.set_enabled(FAELLE, false),
            _ => h.restart(FAELLE),
        }
        let rollbacks = d.aufrufe().iter().filter(|a| *a == "rollback").count();
        assert_eq!(rollbacks, 1, "{name}: {:?}", d.aufrufe());
        assert!(!h.has_long_step(FAELLE), "{name}");
        aufraeumen(&p);
    }
}

/// E5-041: Nach „Neu starten“ eines Ausfalls gibt es `recovered` erst, wenn die Instanz läuft,
/// genau einmal; scheitert das Laden ein zweites Mal, bleibt davon nichts hängen.
#[test]
fn second_crash_while_loading_keeps_order() {
    let p = orte("zweiter-absturz-laden", &["test-faelle"]);
    let wasm = p.user.join(FAELLE).join("plugin.wasm");
    let versteck = wasm.with_extension("versteck");
    let starts = Arc::new(Mutex::new(0usize));
    let mut h = PluginHost::new(p.clone());
    {
        let (starts, wasm, versteck) = (Arc::clone(&starts), wasm.clone(), versteck.clone());
        h.set_start_hook(Arc::new(move || {
            let mut n = starts.lock().unwrap();
            *n += 1;
            // Der zweite Start (der Neustart nach dem ersten Absturz) findet das Programm nicht.
            if *n == 2 {
                std::fs::rename(&wasm, &versteck).unwrap();
            }
        }));
    }
    h.start_all(&BTreeMap::new());
    warten(&mut h, FAELLE);
    assert_eq!(state(&h, FAELLE), EntryState::Running);
    // Erster Absturz, Neustart: während des Ladens gibt es noch kein `recovered`.
    h.run_command(FAELLE, "panik");
    assert!(matches!(state(&h, FAELLE), EntryState::Failed(_)));
    h.restart(FAELLE);
    assert_eq!(state(&h, FAELLE), EntryState::Loading);
    assert!(h.take_recovered().is_empty());
    // Das zweite Laden scheitert: Ausfall, kein `recovered`, auch später nicht.
    warten(&mut h, FAELLE);
    assert!(matches!(state(&h, FAELLE), EntryState::Failed(_)));
    assert!(h.take_recovered().is_empty());
    // Das Programm ist wieder da: der nächste Neustart läuft, `recovered` kommt genau einmal.
    std::fs::rename(&versteck, &wasm).unwrap();
    h.restart(FAELLE);
    assert!(h.take_recovered().is_empty(), "noch Loading");
    warten(&mut h, FAELLE);
    assert_eq!(state(&h, FAELLE), EntryState::Running);
    assert_eq!(h.take_recovered(), [FAELLE]);
    assert!(h.take_recovered().is_empty());
    assert_eq!(*starts.lock().unwrap(), 3);
    aufraeumen(&p);
}

#[test]
fn set_outside_transaction_err() {
    let d = Dienste::default();
    let (mut h, p) = mit_diensten("tx-ohne", NUR_NETZ, &d);
    h.run_command(FAELLE, "ohne-begin");
    let m = meldungen(&h.poll());
    assert_eq!(m.len(), 1, "{m:?}");
    assert_eq!(m[0].0, Level::Error);
    assert!(m[0].1.contains("Transaktion"), "{m:?}");
    assert!(d.aufrufe().is_empty(), "{:?}", d.aufrufe());
    assert_eq!(state(&h, FAELLE), EntryState::Running);
    aufraeumen(&p);
}

#[test]
fn section_upgrade_called() {
    let d = Dienste::default();
    let (mut h, p) = mit_diensten("upgrade", NUR_NETZ, &d);
    assert_eq!(
        h.upgrade_section(FAELLE, 3, b"daten".to_vec()),
        Ok(b"v3:daten".to_vec())
    );
    // Ein Fehler des Plug-ins kommt als Text zurück und ist kein Ausfall.
    assert!(h.upgrade_section(FAELLE, 0, Vec::new()).is_err());
    assert_eq!(state(&h, FAELLE), EntryState::Running);
    assert_eq!(failures(&h, FAELLE), 0);
    aufraeumen(&p);
}

#[test]
fn tree_roundtrip() {
    let d = Dienste::default();
    let (mut h, p) = mit_diensten("baum", NUR_NETZ, &d);
    let baum = h.tree(FAELLE).unwrap();
    assert_eq!(baum.len(), 2);
    assert_eq!(baum[0].id, "wurzel");
    assert_eq!(baum[0].parent, None);
    assert_eq!(baum[0].visible, Some(true));
    assert_eq!(baum[0].commands, ["umbenennen"]);
    assert_eq!(baum[1].parent.as_deref(), Some("wurzel"));
    h.tree_event(FAELLE, "kind", TreeEvent::Command("umbenennen".into()));
    h.tree_event(FAELLE, "wurzel", TreeEvent::SetVisible(false));
    h.tree_event(FAELLE, "wurzel", TreeEvent::Select);
    assert_eq!(
        meldungen(&h.poll()),
        [
            (Level::Info, "baum kind: command umbenennen".to_string()),
            (Level::Info, "baum wurzel: visible false".to_string()),
            (Level::Info, "baum wurzel: select".to_string()),
        ]
    );
    aufraeumen(&p);
}

#[test]
fn tree_limits() {
    let d = Dienste::default();
    let (mut h, p) = mit_diensten("baum-riese", NUR_NETZ, &d);
    h.run_command(FAELLE, "riesenbaum");
    h.poll();
    let Err(PluginError::Plugin(text)) = h.tree(FAELLE) else {
        panic!("Fehler erwartet");
    };
    assert!(text.contains("10000"), "{text}");
    // Kein Ausfall: das Plug-in läuft weiter, der Zähler bleibt.
    let events = h.poll();
    assert_eq!(ausfaelle(&events), 0, "{events:?}");
    assert_eq!(state(&h, FAELLE), EntryState::Running);
    assert_eq!(failures(&h, FAELLE), 0);
    aufraeumen(&p);
}

#[test]
fn installed_0_4_plugin_is_listed_as_incompatible() {
    // Ein Plug-in für eine ältere Fassung (hier 0.4) bleibt in der Liste, wird aber nicht
    // übersetzt und nicht gestartet: kein Ausfall-Ereignis.
    let p = orte("api-alt", &["test-faelle"]);
    manifest_aendern(&p, "api = \"1.0\"", "api = \"0.4\"");
    let mut h = PluginHost::new(p.clone());
    assert_eq!(
        state(&h, FAELLE),
        EntryState::Incompatible { api: "0.4".into() }
    );
    h.start_all(&BTreeMap::new());
    let mut events = h.poll();
    h.set_enabled(FAELLE, true);
    h.restart(FAELLE);
    events.extend(h.poll());
    assert_eq!(ausfaelle(&events), 0, "{events:?}");
    assert_eq!(
        state(&h, FAELLE),
        EntryState::Incompatible { api: "0.4".into() }
    );
    assert!(h.commands().is_empty());
    // Nach dem Durchsuchen bleibt es dabei.
    h.rescan(&BTreeMap::new());
    assert_eq!(
        state(&h, FAELLE),
        EntryState::Incompatible { api: "0.4".into() }
    );
    aufraeumen(&p);
}

#[test]
fn install_rejects_old_api_package() {
    let p = orte("api-alt-install", &[]);
    let file = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/data/test-faelle.pcplugin");
    let mut pkg = Package::read(&std::fs::read(file).unwrap()).unwrap();
    pkg.manifest.api = "0.4".into();
    let err = places::install(&p, &pkg, None).unwrap_err();
    let text = err.to_string();
    assert!(text.contains("0.4") && text.contains("1.0"), "{text}");
    assert!(
        !p.user.exists() || std::fs::read_dir(&p.user).unwrap().next().is_none(),
        "nichts im Plug-in-Ordner"
    );
    aufraeumen(&p);
}

#[test]
fn model_read_needs_right() {
    let mit_modell = "rights = [\"net\", \"model-read\"]";
    // Ohne Programmdienst für `model-read` wird ohne Nachfrage abgelehnt.
    let ohne = Dienste::default();
    let (mut h, p) = mit_diensten("modell-ohne", mit_modell, &ohne);
    assert!(!h.right_available(Right::ModelRead));
    h.run_command(FAELLE, "modell-recht");
    let events = h.poll();
    assert!(asks(&events).is_empty(), "{events:?}");
    assert!(!h.granted(FAELLE, Right::ModelRead));
    drop(h);
    aufraeumen(&p);

    let d = Dienste::mit_angebot(&[Right::ModelRead]);
    let (mut h, p) = mit_diensten("modell", mit_modell, &d);
    assert!(h.right_available(Right::ModelRead));
    // Ohne erteiltes Recht: Fehler, das Programm wird nicht gefragt.
    h.run_command(FAELLE, "modell");
    let m = meldungen(&h.poll());
    assert_eq!(m.len(), 1, "{m:?}");
    assert_eq!(m[0].0, Level::Error);
    assert!(d.aufrufe().is_empty(), "{:?}", d.aufrufe());
    // Nachfrage, erlauben: jetzt liest das Plug-in.
    h.run_command(FAELLE, "modell-recht");
    let a = asks(&h.poll());
    assert_eq!(a.len(), 1);
    assert_eq!(a[0].1, Right::ModelRead);
    assert!(!h.granted(FAELLE, Right::ModelRead), "noch nicht erlaubt");
    h.answer(FAELLE, a[0].2, a[0].0, Answer::Allow);
    h.poll();
    // Für die Oberfläche (Feld „Im Modell wählen“): erteilt, aber nur für dieses Plug-in.
    assert!(h.granted(FAELLE, Right::ModelRead));
    assert!(!h.granted(FAELLE, Right::FsFolder));
    assert!(!h.granted("planora.unbekannt", Right::ModelRead));
    h.run_command(FAELLE, "modell");
    assert_eq!(
        meldungen(&h.poll()),
        [(Level::Info, "skizzen: 1, Skizze1, profile: 1".to_string())]
    );
    assert_eq!(d.aufrufe(), ["sketches", "profiles:7"]);
    aufraeumen(&p);
}

// ---------------------------------------------------------------------------------------------
// Körper schreiben (Vertrag 0.6, Recht `model-write`). test-faelle: Befehl `koerper`, das Ziel
// wählt den Fall.

const MIT_SCHREIBEN: &str = "rights = [\"net\", \"model-write\"]";
const KOERPER_RECHT: u64 = 1;
const KOERPER_OHNE_SCHRITT: u64 = 2;
const KOERPER_GROSS: u64 = 3;
const KOERPER_EINFUEGEN: u64 = 4;

/// Ruft den Körper-Fall `fall` von test-faelle auf.
fn koerper(h: &mut PluginHost, fall: u64) {
    h.run_command_in(
        FAELLE,
        "koerper",
        CommandContext {
            workspace: None,
            target: Some(fall),
        },
    );
}

/// Startet test-faelle mit `model-write` im Manifest und Diensten, die es anbieten; der Nutzer
/// erlaubt es auf die erste Nachfrage.
fn mit_schreibrecht(name: &str, d: &Dienste) -> (PluginHost, Places) {
    let (mut h, p) = mit_diensten(name, MIT_SCHREIBEN, d);
    koerper(&mut h, KOERPER_RECHT);
    let a = asks(&h.poll());
    assert_eq!(a.len(), 1, "{a:?}");
    h.answer(FAELLE, a[0].2, a[0].0, Answer::Allow);
    h.poll();
    assert!(h.granted(FAELLE, Right::ModelWrite));
    (h, p)
}

/// Aufrufe der Körper-Dienste.
fn koerper_aufrufe(d: &Dienste) -> Vec<String> {
    d.aufrufe()
        .into_iter()
        .filter(|a| {
            ["insert:", "replace:", "remove-body:", "own"]
                .iter()
                .any(|k| a.starts_with(k))
        })
        .collect()
}

#[test]
fn model_write_wird_angeboten_und_gefragt() {
    // Ohne Dienst, der `model-write` anbietet: ohne Nachfrage abgelehnt.
    let ohne = Dienste::mit_angebot(&[Right::ModelRead, Right::FsFolder]);
    let (mut h, p) = mit_diensten("schreiben-ohne", MIT_SCHREIBEN, &ohne);
    assert!(!h.right_available(Right::ModelWrite));
    koerper(&mut h, KOERPER_RECHT);
    let events = h.poll();
    assert!(asks(&events).is_empty(), "{events:?}");
    assert_eq!(
        meldungen(&events),
        [(Level::Info, "ergebnis: denied".to_string())]
    );
    drop(h);
    aufraeumen(&p);

    // Mit Angebot: verfügbar, die erste Anfrage fragt den Nutzer.
    let d = Dienste::mit_angebot(&[Right::ModelWrite]);
    let (mut h, p) = mit_diensten("schreiben", MIT_SCHREIBEN, &d);
    assert!(h.right_available(Right::ModelWrite));
    koerper(&mut h, KOERPER_RECHT);
    let a = asks(&h.poll());
    assert_eq!(a.len(), 1, "{a:?}");
    assert_eq!(a[0].1, Right::ModelWrite);
    assert!(!h.granted(FAELLE, Right::ModelWrite), "noch nicht erlaubt");
    h.answer(FAELLE, a[0].2, a[0].0, Answer::Allow);
    assert_eq!(
        meldungen(&h.poll()),
        [(Level::Info, "ergebnis: granted".to_string())]
    );
    assert!(h.granted(FAELLE, Right::ModelWrite));
    assert!(h.allowed_now(FAELLE, Right::ModelWrite));
    // Erlaubt: die nächste Anfrage fragt nicht mehr.
    koerper(&mut h, KOERPER_RECHT);
    let events = h.poll();
    assert!(asks(&events).is_empty(), "{events:?}");
    assert_eq!(
        meldungen(&events),
        [(Level::Info, "ergebnis: granted".to_string())]
    );
    aufraeumen(&p);
}

#[test]
fn ohne_recht_kein_koerper() {
    let d = Dienste::mit_angebot(&[Right::ModelWrite]);
    let (mut h, p) = mit_diensten("koerper-ohne-recht", MIT_SCHREIBEN, &d);
    // Das Recht wird vor dem offenen Schritt geprüft.
    koerper(&mut h, KOERPER_OHNE_SCHRITT);
    assert_eq!(
        meldungen(&h.poll()),
        [(
            Level::Error,
            planora_i18n::tr!("plugin-right-missing", right = "model-write")
        )]
    );
    assert!(koerper_aufrufe(&d).is_empty(), "{:?}", d.aufrufe());
    aufraeumen(&p);
}

#[test]
fn koerper_ohne_schritt_ist_no_transaction() {
    let d = Dienste::mit_angebot(&[Right::ModelWrite]);
    let (mut h, p) = mit_schreibrecht("koerper-ohne-schritt", &d);
    koerper(&mut h, KOERPER_OHNE_SCHRITT);
    assert_eq!(
        meldungen(&h.poll()),
        [(Level::Error, "no-transaction".to_string())]
    );
    assert_eq!(planora_plugin_host::NO_TRANSACTION, "no-transaction");
    assert!(koerper_aufrufe(&d).is_empty(), "{:?}", d.aufrufe());
    aufraeumen(&p);
}

#[test]
fn params_ueber_1_mib() {
    let d = Dienste::mit_angebot(&[Right::ModelWrite]);
    let (mut h, p) = mit_schreibrecht("koerper-gross", &d);
    koerper(&mut h, KOERPER_GROSS);
    assert_eq!(
        meldungen(&h.poll()),
        [(Level::Error, "params-too-large".to_string())]
    );
    assert_eq!(planora_plugin_host::PARAMS_TOO_LARGE, "params-too-large");
    // Der Dienst wird nicht gerufen; der offene Schritt wird zurückgerollt.
    assert_eq!(d.aufrufe(), ["begin:koerper", "rollback"]);
    aufraeumen(&p);
}

/// Bauanleitung und Eigenschaften kommen roh gehoben vollständig beim Programm an; Ersetzen,
/// Entfernen und `own` gehen an die Dienste; der Schritt endet mit `commit`.
#[test]
fn koerper_kommen_beim_programm_an() {
    let d = Dienste::mit_angebot(&[Right::ModelWrite]);
    let (mut h, p) = mit_schreibrecht("koerper-einfuegen", &d);
    koerper(&mut h, KOERPER_EINFUEGEN);
    assert_eq!(
        meldungen(&h.poll()),
        [(Level::Info, "koerper 101 102 103 eigene 1".to_string())]
    );
    let teile = "Some(4278190335) Some(\"Teile\") None";
    assert_eq!(
        d.aufrufe(),
        [
            "begin:koerper".to_string(),
            format!("insert:extrude 4/1+1/4/quadrat 5:Quader {teile}:3"),
            format!("insert:step ISO-10303-21; 1:Teil {teile}:0"),
            format!("insert:mesh 3 [0, 1, 2] 1:Netz {teile}:0"),
            format!("replace:101:revolve 4/1+1/4/quadrat 360:Walze {teile}:2"),
            "remove-body:102".to_string(),
            "own".to_string(),
            "commit".to_string(),
        ]
    );
    aufraeumen(&p);
}

#[test]
fn edit_body_nur_bei_laufendem_plugin() {
    let p = orte("bearbeiten", &["test-faelle"]);
    let mut h = PluginHost::new(p.clone());
    // Nicht geladen (noch nicht gestartet) und unbekannt.
    assert!(!h.edit_body(FAELLE, 5, vec![1, 2, 3]));
    assert!(!h.edit_body("planora.unbekannt", 5, vec![1, 2, 3]));
    h.start_all(&BTreeMap::new());
    // Lädt noch.
    assert_eq!(state(&h, FAELLE), EntryState::Loading);
    assert!(!h.edit_body(FAELLE, 5, vec![1, 2, 3]));
    warten(&mut h, FAELLE);
    assert_eq!(state(&h, FAELLE), EntryState::Running);
    assert!(h.edit_body(FAELLE, 5, vec![1, 2, 3]));
    assert_eq!(
        meldungen(&h.poll()),
        [(Level::Info, "bearbeiten 5 3".to_string())]
    );
    // Ausgeschaltet: nicht mehr.
    h.set_enabled(FAELLE, false);
    assert!(!h.edit_body(FAELLE, 5, Vec::new()));
    assert!(meldungen(&h.poll()).is_empty());
    aufraeumen(&p);
}

/// Zeit in den Programmdiensten zählt nicht zur Frist: drei Lesezugriffe zu je 150 ms in einem
/// Oberflächenaufruf (Frist 200 ms) sind kein Ausfall.
#[test]
fn host_services_time_not_counted() {
    let d = Dienste::default();
    d.0.lock().unwrap().verzoegerung = Duration::from_millis(150);
    let (mut h, p) = mit_diensten("dienste-zeit", NUR_NETZ, &d);
    h.tree_event(FAELLE, "lesen", TreeEvent::Select);
    let events = h.poll();
    assert_eq!(ausfaelle(&events), 0, "{events:?}");
    assert_eq!(
        meldungen(&events),
        [(Level::Info, "gelesen: 3".to_string())]
    );
    assert_eq!(d.aufrufe(), ["get", "get", "get"]);
    aufraeumen(&p);
}

#[test]
fn document_and_model_events_delivered() {
    let d = Dienste::default();
    let (mut h, p) = mit_diensten("ereignisse", NUR_NETZ, &d);
    h.deliver_document_event(FAELLE, DocumentEvent::ChangedByUndo);
    h.model_changed(FAELLE, vec![3, 4]);
    assert_eq!(
        meldungen(&h.poll()),
        [
            (
                Level::Info,
                "dokument changed-by-undo, schreiben: In diesem Aufruf nicht erlaubt (er darf nur lesen)."
                    .to_string()
            ),
            (
                Level::Info,
                "modell [3, 4], schreiben: In diesem Aufruf nicht erlaubt (er darf nur lesen)."
                    .to_string()
            ),
        ]
    );
    aufraeumen(&p);
}

/// Der Datei-Dialog: Anfrage als Ereignis, Griff über `on-result`; nur dieser Griff gilt.
#[test]
fn file_handle_roundtrip() {
    let d = Dienste::default();
    let (mut h, p) = mit_diensten("datei", NUR_NETZ, &d);
    // Ein fremder Griff gilt nicht.
    h.run_command(FAELLE, "fremder-griff");
    let m = meldungen(&h.poll());
    assert_eq!(m.len(), 1, "{m:?}");
    assert_eq!(m[0].0, Level::Error);
    assert!(d.aufrufe().is_empty());

    h.run_command(FAELLE, "datei");
    let events = h.poll();
    let wahl: Vec<_> = events
        .iter()
        .filter_map(|e| match e {
            HostEvent::ChooseFile {
                plugin,
                generation,
                request,
                mode,
                filters,
                suggested,
            } if plugin == FAELLE => {
                assert_eq!(*mode, FileMode::Open);
                assert_eq!(filters[0].extensions, ["txt"]);
                assert_eq!(suggested, "a.txt");
                Some((*generation, *request))
            }
            _ => None,
        })
        .collect();
    assert_eq!(wahl.len(), 1, "{events:?}");
    let (g, req) = wahl[0];
    // Falsche Generation: verworfen.
    h.file_chosen(FAELLE, g + 1000, req, Some(5));
    assert!(h.poll().is_empty());
    h.file_chosen(FAELLE, g, req, Some(42));
    assert_eq!(
        meldungen(&h.poll()),
        [(Level::Info, "datei 42: 3 Bytes".to_string())]
    );
    assert_eq!(d.aufrufe(), ["files-read:42"]);
    aufraeumen(&p);
}

// Fix-Runde 1: Obergrenze der Dienst-Zeit, Nur-Lesen-Aufrufe, Budget ohne Dienst-Zeit, Griffe.

/// Teure Dienste in einer Schleife: die Gutschrift endet bei 2 s Wanduhrzeit (Oberfläche), dann
/// eine Zeitüberschreitung (ein Ausfall).
#[test]
fn service_time_credit_is_capped() {
    let d = Dienste::default();
    d.0.lock().unwrap().verzoegerung = Duration::from_millis(50);
    let (mut h, p) = mit_diensten("dienste-grenze", NUR_NETZ, &d);
    let t = Instant::now();
    h.tree_event(FAELLE, "lesen-schleife", TreeEvent::Select);
    let dauer = t.elapsed();
    let events = h.poll();
    assert_eq!(ausfaelle(&events), 1, "{events:?}");
    assert!(
        events
            .iter()
            .any(|e| matches!(e, HostEvent::Failed { reason, .. }
            if *reason == PluginError::Timeout.to_string())),
        "{events:?}"
    );
    assert!(dauer >= Duration::from_millis(1900), "{dauer:?}");
    assert!(dauer < Duration::from_secs(4), "{dauer:?}");
    assert!(d.aufrufe().len() < 100, "{}", d.aufrufe().len());
    aufraeumen(&p);
}

/// Eine bei der Zeitüberschreitung offene Transaktion wird zurückgerollt.
#[test]
fn open_transaction_rolled_back_on_timeout() {
    let d = Dienste::default();
    let (mut h, p) = mit_diensten("tx-frist", NUR_NETZ, &d);
    h.tree_event(FAELLE, "offen-endlos", TreeEvent::Command("x".into()));
    let events = h.poll();
    assert_eq!(ausfaelle(&events), 1, "{events:?}");
    assert_eq!(d.aufrufe(), ["begin:endlos", "set:1:e", "rollback"]);
    aufraeumen(&p);
}

/// `tree`, `section-upgrade`, `on-document`, `on-model` und `on-tree(select)` dürfen nur lesen;
/// Sichtbarkeit und Befehle im Baum dürfen schreiben.
#[test]
fn read_only_calls_cannot_write() {
    let d = Dienste::default();
    let (mut h, p) = mit_diensten("nur-lesen", NUR_NETZ, &d);
    let verboten = "In diesem Aufruf nicht erlaubt (er darf nur lesen).";
    h.deliver_document_event(FAELLE, DocumentEvent::Opened);
    h.model_changed(FAELLE, vec![1]);
    h.tree_event(FAELLE, "schreiben", TreeEvent::Select);
    assert_eq!(
        meldungen(&h.poll()),
        [
            (
                Level::Info,
                format!("dokument opened, schreiben: {verboten}")
            ),
            (Level::Info, format!("modell [1], schreiben: {verboten}")),
            (Level::Info, format!("schreiben: {verboten}")),
        ]
    );
    assert_eq!(
        h.upgrade_section(FAELLE, 9, Vec::new()),
        Ok(verboten.as_bytes().to_vec())
    );
    h.run_command(FAELLE, "baum-schreibt");
    h.poll();
    let baum = h.tree(FAELLE).unwrap();
    assert_eq!(baum[0].label, verboten);
    assert_eq!(baum[1].label, verboten);
    assert!(d.aufrufe().is_empty(), "{:?}", d.aufrufe());
    // Ein Befehl im Baum darf schreiben.
    h.tree_event(FAELLE, "schreiben", TreeEvent::Command("x".into()));
    assert_eq!(
        meldungen(&h.poll()),
        [(Level::Info, "schreiben: ok".to_string())]
    );
    assert_eq!(d.aufrufe(), ["begin:versuch", "set:1:w", "commit"]);
    aufraeumen(&p);
}

/// Das Zustell-Budget je Bild zählt die Zeit in Programmdiensten nicht: drei Zustellungen zu je
/// 150 ms in einem langsamen Dienst sind keine Überlast.
#[test]
fn poll_budget_ignores_service_time() {
    let d = Dienste::default();
    let (mut h, p) = mit_diensten("dienst-last", NUR_NETZ, &d);
    d.0.lock().unwrap().verzoegerung = Duration::from_millis(150);
    h.run_command(FAELLE, "dienst-last");
    for _ in 0..4 {
        let events = h.poll();
        assert_eq!(ausfaelle(&events), 0, "{events:?}");
    }
    assert_eq!(state(&h, FAELLE), EntryState::Running);
    assert!(d.aufrufe().len() >= 12, "{}", d.aufrufe().len());
    aufraeumen(&p);
}

/// Ein Griff gilt nur für die Instanz, die ihn bekam: nach einem Neustart nicht mehr.
#[test]
fn file_handle_dies_with_generation() {
    let d = Dienste::default();
    let (mut h, p) = mit_diensten("griff-neustart", NUR_NETZ, &d);
    h.run_command(FAELLE, "datei");
    let events = h.poll();
    let (g, req) = events
        .iter()
        .find_map(|e| match e {
            HostEvent::ChooseFile {
                generation,
                request,
                ..
            } => Some((*generation, *request)),
            _ => None,
        })
        .unwrap();
    h.file_chosen(FAELLE, g, req, Some(7));
    assert_eq!(
        meldungen(&h.poll()),
        [(Level::Info, "datei 7: 3 Bytes".to_string())]
    );
    h.restart(FAELLE);
    warten(&mut h, FAELLE);
    assert_eq!(state(&h, FAELLE), EntryState::Running);
    h.run_command(FAELLE, "fremder-griff");
    let m = meldungen(&h.poll());
    assert_eq!(m.len(), 1, "{m:?}");
    assert_eq!(m[0].0, Level::Error);
    assert_eq!(d.aufrufe(), ["files-read:7"]);
    aufraeumen(&p);
}

/// Fix-Runde 2: Langsame Dienste je Zustellung (je ~1 s, unter der Frist) halten ein Bild höchstens
/// ~2 s auf; nach drei solchen Bildern fällt das Plug-in aus („zu viel Arbeit“).
#[test]
fn slow_services_in_on_result_are_stopped() {
    let d = Dienste::default();
    let (mut h, p) = mit_diensten("dienst-dauerlast", NUR_NETZ, &d);
    d.0.lock().unwrap().verzoegerung = Duration::from_millis(1000);
    h.run_command(FAELLE, "dienst-last");
    let mut events = Vec::new();
    let mut bilder = 0;
    while state(&h, FAELLE) == EntryState::Running {
        bilder += 1;
        assert!(bilder <= 3, "nicht angehalten");
        let t = Instant::now();
        events.extend(h.poll());
        let dauer = t.elapsed();
        assert!(
            dauer < Duration::from_millis(3200),
            "Bild {bilder}: {dauer:?}"
        );
    }
    assert_eq!(bilder, 3);
    assert!(
        events
            .iter()
            .any(|e| matches!(e, HostEvent::Failed { reason, .. }
            if reason.contains("zu viel Arbeit"))),
        "{events:?}"
    );
    aufraeumen(&p);
}

#[test]
fn host_lists_workspaces() {
    let (h, p) = gestartet("faelle-bereiche", &["test-faelle"]);
    let w = h.workspaces();
    assert_eq!(w.len(), 1);
    assert_eq!(
        (w[0].plugin.as_str(), w[0].id.as_str()),
        ("planora.test-faelle", "pruef")
    );
    assert_eq!(w[0].toolbar.len(), 1);
    assert_eq!(
        w[0].toolbar[0].buttons,
        ["fl-werkzeug", "fl-zeichnen", "kontext"]
    );
    assert!(
        h.commands()
            .iter()
            .any(|c| c.workspace.as_deref() == Some("pruef"))
    );
    let (hallo, p2) = gestartet("hallo-bereiche", &["beispiel-hallo"]);
    assert!(hallo.workspaces().is_empty());
    aufraeumen(&p);
    aufraeumen(&p2);
}

/// Der Befehl `id` von test-faelle.
fn befehl(h: &PluginHost, id: &str) -> planora_plugin_host::PluginCommand {
    h.commands()
        .into_iter()
        .find(|c| c.full_id == format!("{FAELLE}.{id}"))
        .unwrap_or_else(|| panic!("Befehl {id} fehlt"))
}

#[test]
fn commands_carry_places() {
    let p = orte("plaetze", &["test-faelle"]);
    let mut h = PluginHost::new(p.clone());
    h.start_all(&BTreeMap::new());
    let events = warten(&mut h, FAELLE);
    assert_eq!(state(&h, FAELLE), EntryState::Running);
    assert_eq!(
        befehl(&h, "platz-erstellen").places,
        vec![CommandPlace::MenuCreate, CommandPlace::ToolbarCreate]
    );
    assert_eq!(
        befehl(&h, "platz-koerper").places,
        vec![CommandPlace::TreeBody]
    );
    assert_eq!(
        befehl(&h, "platz-pruefen").places,
        vec![CommandPlace::ToolbarInspect]
    );
    // Ohne Angabe und mit unbekanntem Platz: Menü „Zusatzmodule“.
    assert_eq!(befehl(&h, "endlos").places, vec![CommandPlace::MenuAddins]);
    assert_eq!(
        befehl(&h, "platz-unbekannt").places,
        vec![CommandPlace::MenuAddins]
    );
    let logs: Vec<String> = events
        .iter()
        .filter_map(|e| match e {
            HostEvent::Log { plugin, text, .. } if plugin == FAELLE => Some(text.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(
        logs.iter().filter(|t| t.contains("menu.nirgends")).count(),
        1,
        "{logs:?}"
    );
    aufraeumen(&p);
}

#[test]
fn old_commands_stay_in_addins() {
    let (h, p) = gestartet("plaetze-alt", &["beispiel-hallo"]);
    let cmds = h.commands();
    assert!(!cmds.is_empty());
    assert!(
        cmds.iter()
            .all(|c| c.places == vec![CommandPlace::MenuAddins])
    );
    aufraeumen(&p);
}

/// Plug-ins Etappe 4, Task 9: Einstellungen kommen beim Start an (`host-info.settings`,
/// `settings.get`), „OK“ meldet geänderte Kennungen (`on-settings`), unbekannte bleiben.
#[test]
fn settings_reach_plugin_and_survive() {
    use planora_plugin_host::runtime::{FieldKind, FieldValue};
    let p = orte("einstellungen", &["test-faelle"]);
    let mut h = PluginHost::new(p.clone());
    let gespeichert = BTreeMap::from([
        ("gitter".to_string(), "7".to_string()),
        ("alt".to_string(), "x".to_string()),
    ]);
    h.start_all(&BTreeMap::from([(
        FAELLE.to_string(),
        PluginState {
            settings: gespeichert.clone(),
            ..Default::default()
        },
    )]));
    warten(&mut h, FAELLE);
    assert_eq!(state(&h, FAELLE), EntryState::Running);
    // Der Dialog ist mit dem gespeicherten Wert vorbelegt.
    let d = h.settings_dialog(FAELLE).expect("Einstellungsdialog");
    assert!(matches!(&d.fields[0].kind, FieldKind::Number(n) if n.value == 7.0));
    h.run_command(FAELLE, "einstellung-lesen");
    let m = meldungen(&h.poll());
    assert!(
        m.iter().any(|(_, t)| t == "einstellung Some(\"7\")"),
        "{m:?}"
    );
    // Gleicher Wert und die Vorgabe (leerer Name): nichts geändert, kein `on-settings`; der
    // Name wird trotzdem gemerkt.
    let werte = |g: f64| {
        vec![
            ("gitter".to_string(), FieldValue::Number((g, String::new()))),
            ("name".to_string(), FieldValue::Text(String::new())),
        ]
    };
    h.apply_settings(FAELLE, &werte(7.0)).unwrap();
    assert!(meldungen(&h.poll()).is_empty());
    assert_eq!(h.settings(FAELLE)["name"], "");
    h.apply_settings(FAELLE, &werte(10.0)).unwrap();
    let m = meldungen(&h.poll());
    assert!(
        m.iter().any(|(_, t)| t == "einstellungen [\"gitter\"]"),
        "{m:?}"
    );
    h.run_command(FAELLE, "einstellung-lesen");
    let m = meldungen(&h.poll());
    assert!(
        m.iter().any(|(_, t)| t == "einstellung Some(\"10\")"),
        "{m:?}"
    );
    // Über der Grenze: abgelehnt, alles bleibt.
    let riesig = vec![("name".to_string(), FieldValue::Text("x".repeat(5000)))];
    assert!(h.apply_settings(FAELLE, &riesig).is_err());
    assert_eq!(h.settings(FAELLE)["gitter"], "10");
    // Ausgeschaltet bleiben die Einstellungen im Zustand, auch die unbekannte Kennung.
    h.set_enabled(FAELLE, false);
    let s = &h.plugin_states()[FAELLE];
    assert_eq!(s.settings["gitter"], "10");
    assert_eq!(s.settings["alt"], "x");
    assert!(h.settings_dialog(FAELLE).is_none());
    aufraeumen(&p);
}

/// Ein eingeschaltetes Plug-in ohne Rechte, aber mit Einstellungen, fällt beim Speichern nicht
/// als „Vorgabe“ weg.
#[test]
fn settings_alone_are_saved() {
    let p = orte("einstellungen-allein", &["test-faelle"]);
    let mut h = PluginHost::new(p.clone());
    h.start_all(&BTreeMap::from([(
        FAELLE.to_string(),
        PluginState {
            settings: BTreeMap::from([("gitter".to_string(), "3".to_string())]),
            ..Default::default()
        },
    )]));
    warten(&mut h, FAELLE);
    let s = h.plugin_states();
    assert_eq!(s[FAELLE].settings["gitter"], "3");
    assert!(s[FAELLE].enabled);
    aufraeumen(&p);
}

/// Plug-ins Etappe 4, Task 10: Die Zwischenablage beschreibt nur ein vom Nutzer ausgelöster Aufruf
/// (hier ein Befehl); `init`, `tooltip`, `context-menu` und `on-settings` werden abgewiesen.
#[test]
fn clipboard_write_only_when_user_triggered() {
    use planora_plugin_host::runtime::FieldValue;
    let p = orte("ablage", &["test-faelle"]);
    let mut h = PluginHost::new(p.clone());
    h.start_all(&BTreeMap::new());
    let start = warten(&mut h, FAELLE);
    assert_eq!(state(&h, FAELLE), EntryState::Running);
    // `init` darf nicht schreiben.
    assert!(
        meldungen(&start)
            .iter()
            .any(|(_, t)| t.contains("ablage-verboten")),
        "{:?}",
        meldungen(&start)
    );
    assert!(
        !start
            .iter()
            .any(|e| matches!(e, HostEvent::ClipboardWrite { .. }))
    );
    // Ein Befehl darf.
    h.run_command(FAELLE, "ablage-schreiben");
    let ev = h.poll();
    assert!(
        ev.iter()
            .any(|e| matches!(e, HostEvent::ClipboardWrite { text, .. } if text == "hallo")),
        "{ev:?}"
    );
    // `on-settings` ist kein Nutzeraufruf.
    h.apply_settings(
        FAELLE,
        &[(
            "gitter".to_string(),
            FieldValue::Number((7.0, String::new())),
        )],
    )
    .unwrap();
    let ev = h.poll();
    assert!(
        meldungen(&ev)
            .iter()
            .any(|(_, t)| t.contains("ablage-verboten")),
        "{:?}",
        meldungen(&ev)
    );
    assert!(
        !ev.iter()
            .any(|e| matches!(e, HostEvent::ClipboardWrite { .. }))
    );
    // `tooltip` und `context-menu` ebenso.
    let _ = h.tooltip(FAELLE, "pruef", 1);
    let _ = h.context_menu(FAELLE, "pruef", (0.0, 0.0), vec![1]);
    let ev = h.poll();
    let n = meldungen(&ev)
        .iter()
        .filter(|(_, t)| t.contains("ablage-verboten"))
        .count();
    assert_eq!(n, 2, "{:?}", meldungen(&ev));
    assert!(
        !ev.iter()
            .any(|e| matches!(e, HostEvent::ClipboardWrite { .. }))
    );
    // `on-environment` ebenso.
    h.set_environment(umgebung(Theme::Dark, LengthUnit::Mm, "en"));
    assert!(h.deliver_environment());
    let ev = h.poll();
    assert_eq!(
        meldungen(&ev)
            .iter()
            .filter(|(_, t)| t.contains("ablage-verboten"))
            .count(),
        1,
        "{:?}",
        meldungen(&ev)
    );
    assert!(
        !ev.iter()
            .any(|e| matches!(e, HostEvent::ClipboardWrite { .. }))
    );
    aufraeumen(&p);
}

/// E4-013: Das Schreiben in die Zwischenablage wird je Aufrufer einzeln geprüft: ein Befehl und ein
/// Dialog (Nutzeraufrufe) dürfen, `init` und die lesenden Aufrufe nicht (siehe oben), ein Job nie
/// (`not-in-job`, kein Ausfall des Plug-ins).
#[test]
fn clipboard_write_checked_per_caller() {
    use planora_plugin_host::runtime::DialogEvent;
    let (mut h, p) = gestartet("ablage-aufrufer", &["test-faelle"]);
    let ablage = |ev: &[HostEvent]| -> Vec<String> {
        ev.iter()
            .filter_map(|e| match e {
                HostEvent::ClipboardWrite { text, .. } => Some(text.clone()),
                _ => None,
            })
            .collect()
    };
    // Befehl: darf.
    h.run_command(FAELLE, "ablage-schreiben");
    assert_eq!(ablage(&h.poll()), ["hallo"]);
    // Dialog: darf; Abbrechen schreibt nichts.
    h.dialog_event(FAELLE, "ablage", DialogEvent::Cancel);
    assert!(ablage(&h.poll()).is_empty());
    h.dialog_event(FAELLE, "ablage", DialogEvent::Ok(Vec::new()));
    let ev = h.poll();
    assert_eq!(ablage(&ev), ["dialog"]);
    assert!(meldungen(&ev).is_empty(), "{:?}", meldungen(&ev));
    // Job: nie. Der Job meldet die Kennung des Hosts als Ergebnis, nichts erreicht die Ablage.
    h.run_command_in(
        FAELLE,
        "job",
        planora_plugin_host::runtime::CommandContext {
            workspace: None,
            target: Some(17),
        },
    );
    let start = Instant::now();
    let mut ev = h.poll();
    let fertig = loop {
        let jobs = h.take_finished_jobs();
        if let Some(j) = jobs.into_iter().next() {
            break j;
        }
        assert!(start.elapsed() < Duration::from_secs(30), "Job endet nicht");
        std::thread::sleep(Duration::from_millis(5));
        ev.extend(h.poll());
    };
    assert_eq!(
        fertig.outcome,
        planora_plugin_host::JobOutcome::Done(b"not-in-job".to_vec())
    );
    ev.extend(h.poll());
    assert!(ablage(&ev).is_empty(), "{ev:?}");
    assert_eq!(state(&h, FAELLE), EntryState::Running);
    aufraeumen(&p);
}

#[test]
fn giant_clipboard_refused() {
    let (mut h, p) = gestartet("ablage-riesig", &["test-faelle"]);
    h.run_command(FAELLE, "ablage-riesig");
    let ev = h.poll();
    assert!(
        !ev.iter()
            .any(|e| matches!(e, HostEvent::ClipboardWrite { .. }))
    );
    let m = meldungen(&ev);
    assert!(m.iter().any(|(_, t)| t.contains("ablage-fehler")), "{m:?}");
    aufraeumen(&p);
}

fn umgebung(theme: Theme, unit: LengthUnit, language: &str) -> Environment {
    Environment {
        theme,
        unit,
        decimal: if language == "de" { "," } else { "." }.to_string(),
        language: language.to_string(),
    }
}

/// Meldungstexte, die mit `anfang` beginnen.
fn meldungen_mit(ev: &[HostEvent], anfang: &str) -> Vec<String> {
    meldungen(ev)
        .into_iter()
        .map(|(_, t)| t)
        .filter(|t| t.starts_with(anfang))
        .collect()
}

/// Ein Sprachwechsel erreicht auch ein laufendes Plug-in: `i18n.text` liefert danach die neue
/// Sprache.
#[test]
fn language_change_reaches_running_plugin() {
    let (mut h, _p) = gestartet("umgebung-sprache", &["test-faelle"]);
    h.poll();
    h.set_environment(umgebung(Theme::Light, LengthUnit::Mm, "de"));
    assert!(h.deliver_environment());
    assert_eq!(
        meldungen_mit(&h.poll(), "sprachtext"),
        ["sprachtext Umgebung zeigen"]
    );
    h.set_environment(umgebung(Theme::Light, LengthUnit::Mm, "en"));
    assert!(h.deliver_environment());
    assert_eq!(
        meldungen_mit(&h.poll(), "sprachtext"),
        ["sprachtext umgebung-befehl"]
    );
}

/// Mehrere Änderungen vor der Zustellung werden eine Meldung mit dem letzten Stand.
#[test]
fn environment_once_per_frame() {
    let (mut h, p) = gestartet("umgebung-einmal", &["test-faelle"]);
    h.poll();
    h.set_environment(umgebung(Theme::Dark, LengthUnit::Mm, "de"));
    h.set_environment(umgebung(Theme::Dark, LengthUnit::Inch, "de"));
    assert!(h.deliver_environment());
    let ev = h.poll();
    assert_eq!(meldungen_mit(&ev, "umgebung"), ["umgebung dark inch , de"]);
    // Kein Nutzeraufruf: die Zwischenablage bleibt gesperrt.
    assert!(
        meldungen(&ev)
            .iter()
            .any(|(_, t)| t.contains("ablage-verboten"))
    );
    assert!(
        !ev.iter()
            .any(|e| matches!(e, HostEvent::ClipboardWrite { .. }))
    );
    assert!(!h.deliver_environment());
    // Derselbe Stand noch einmal ändert nichts.
    h.set_environment(umgebung(Theme::Dark, LengthUnit::Inch, "de"));
    assert!(!h.deliver_environment());
    aufraeumen(&p);
}

/// Eine vor dem Start gesetzte Umgebung steht ab dem ersten `init` in `host-info`.
#[test]
fn host_info_carries_environment() {
    let p = orte("umgebung-start", &["test-faelle"]);
    let mut h = PluginHost::new(p.clone());
    h.set_environment(umgebung(Theme::Dark, LengthUnit::Inch, "de"));
    h.start_all(&BTreeMap::new());
    let ev = warten(&mut h, FAELLE);
    assert_eq!(meldungen_mit(&ev, "start"), ["start dark inch , de"]);
    // Der Start brauchte keine Zustellung mehr: keine Meldung `umgebung`.
    h.deliver_environment();
    assert!(meldungen_mit(&h.poll(), "umgebung").is_empty());
    aufraeumen(&p);
}

/// Eine Änderung zwischen Start und „läuft“ erreicht die Instanz doch (genau einmal).
#[test]
fn environment_change_while_loading_is_delivered() {
    let p = orte("umgebung-laden", &["test-faelle"]);
    let mut h = PluginHost::new(p.clone());
    h.set_environment(umgebung(Theme::Light, LengthUnit::Mm, "de"));
    h.start_all(&BTreeMap::new());
    // Die Instanz lädt noch (der Zustand wechselt erst in `poll`).
    assert_eq!(state(&h, FAELLE), EntryState::Loading);
    h.set_environment(umgebung(Theme::Dark, LengthUnit::Inch, "de"));
    // Eine Zustellung noch während des Ladens verbraucht die Änderung, erreicht die Instanz aber
    // nicht.
    assert!(h.deliver_environment());
    assert_eq!(state(&h, FAELLE), EntryState::Loading);
    let ev = warten(&mut h, FAELLE);
    assert_eq!(meldungen_mit(&ev, "start"), ["start light mm , de"]);
    // Die späte Zustellung meldet sich als Änderung (die Zwischenspeicher der App leeren sich).
    assert!(h.deliver_environment());
    let ev = h.poll();
    assert_eq!(meldungen_mit(&ev, "umgebung"), ["umgebung dark inch , de"]);
    assert!(!h.deliver_environment(), "nichts Neues");
    assert!(meldungen_mit(&h.poll(), "umgebung").is_empty());
    aufraeumen(&p);
}

/// `replaced` startet auch ein Plug-in neu, das noch lädt: sein Lade-Faden las womöglich schon
/// die ersetzten Dateien, sein Ergebnis gilt nicht mehr.
#[test]
fn replaced_restarts_loading_plugin() {
    // Ohne Ersetzen: die Generation des ersten Starts (jeder Host zählt von vorn).
    let (h0, p0) = gestartet("ersetzen-laedt-0", &["test-faelle"]);
    let erste = h0.generation(FAELLE).unwrap();
    aufraeumen(&p0);

    let p = orte("ersetzen-laedt", &["test-faelle"]);
    let mut h = PluginHost::new(p.clone());
    h.start_all(&BTreeMap::new());
    assert_eq!(state(&h, FAELLE), EntryState::Loading);
    h.replaced(FAELLE, None);
    assert_eq!(state(&h, FAELLE), EntryState::Loading);
    let events = warten(&mut h, FAELLE);
    assert_eq!(ausfaelle(&events), 0, "{events:?}");
    assert_eq!(state(&h, FAELLE), EntryState::Running);
    assert_eq!(
        h.generation(FAELLE),
        Some(erste + 1),
        "ein zweiter Start: der erste galt nicht mehr"
    );
    assert!(!h.commands().is_empty());
    aufraeumen(&p);
}

/// Wer beim Laden ausgeschaltet wird, bleibt aus: das späte Ergebnis des Starts wird verworfen.
#[test]
fn disable_while_loading_stays_off() {
    let p = orte("aus-laedt", &["test-faelle"]);
    let mut h = PluginHost::new(p.clone());
    h.start_all(&BTreeMap::new());
    assert_eq!(state(&h, FAELLE), EntryState::Loading);
    h.set_enabled(FAELLE, false);
    assert_eq!(state(&h, FAELLE), EntryState::Off);
    // Der Lade-Faden liefert sein Ergebnis irgendwann ab; es darf nichts mehr ändern.
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(3) {
        let events = h.poll();
        assert_eq!(ausfaelle(&events), 0);
        assert_eq!(state(&h, FAELLE), EntryState::Off);
        assert!(h.commands().is_empty());
        std::thread::sleep(Duration::from_millis(50));
    }
    // Wieder eingeschaltet startet es sauber.
    h.set_enabled(FAELLE, true);
    warten(&mut h, FAELLE);
    assert_eq!(state(&h, FAELLE), EntryState::Running);
    aufraeumen(&p);
}

/// test-faelle, `vertrag` Fall 24: meldet die Zahl der `on-result`-Aufrufe der Instanz.
const VERTRAG_ERGEBNISSE: u64 = 24;

/// „Ablehnen“ bei zwei wartenden Netzanfragen: keine geht ins Netz, beide werden dem Plug-in
/// als abgelehnt gemeldet.
#[test]
fn deny_answers_all_waiting_net_requests() {
    let (mut h, p) = gestartet("netz-ablehnen", &["test-faelle"]);
    h.run_command(FAELLE, "netz");
    h.run_command(FAELLE, "netz");
    let events = h.poll();
    let a = asks(&events);
    assert_eq!(a.len(), 1, "{events:?}");
    let (req, right, g) = a[0];
    assert_eq!(right, Right::Net);
    h.answer(FAELLE, g, req, Answer::Deny);
    let events = h.poll();
    assert!(nets(&events).is_empty(), "{events:?}");
    // Beide Anfragen sind beantwortet (`on-result` zweimal); das Plug-in zählt sie.
    h.poll();
    h.run_command_in(
        FAELLE,
        "vertrag",
        CommandContext {
            workspace: None,
            target: Some(VERTRAG_ERGEBNISSE),
        },
    );
    let ms = meldungen(&h.poll());
    assert_eq!(
        ms.last().map(|(_, t)| t.as_str()),
        Some("ergebnisse 2"),
        "{ms:?}"
    );
    aufraeumen(&p);
}

/// Wird ein laufendes Plug-in deinstalliert, beendet `rescan` es und entfernt seine Befehle.
#[test]
fn uninstall_while_running_stops_plugin() {
    let (mut h, p) = gestartet("deinstallieren", &["test-faelle"]);
    assert!(!h.commands().is_empty());
    places::uninstall(&p, FAELLE).unwrap();
    h.forget_state(FAELLE);
    h.rescan(&BTreeMap::new());
    assert!(
        h.entries()
            .iter()
            .all(|e| e.id != FAELLE || e.found.is_empty())
    );
    assert!(h.commands().is_empty());
    assert!(
        h.entries()
            .iter()
            .find(|e| e.id == FAELLE)
            .is_none_or(|e| e.state != EntryState::Running)
    );
    assert!(ausfaelle(&h.poll()) == 0);
    aufraeumen(&p);
}
