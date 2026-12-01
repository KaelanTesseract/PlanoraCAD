//! Die Tests des Beispiel-Plug-ins `beispiel-flaeche` mit dem Test-Host des SDK (Feature
//! `test-host`): ohne das Programm zu starten (`cargo test`).

use beispiel_flaeche::Flaeche;
use planora_plugin::test_host::TestHost;
use planora_plugin::types::{CanvasEvent, ClipTarget, CommandContext};

const BEREICH: &str = "flaeche-a";

/// Ein gestartetes Plug-in (englisch).
fn gestartet() -> TestHost {
    let mut host = TestHost::new()
        .with_plugin_id("planora.beispiel-flaeche")
        .with_language("en")
        .with_texts("de", include_str!("../languages/de.ftl"))
        .with_texts("en", include_str!("../languages/en.ftl"));
    host.start(Flaeche::default()).unwrap();
    host
}

fn im_bereich() -> CommandContext {
    CommandContext {
        workspace: Some(BEREICH.into()),
        target: None,
    }
}

/// Die Kennungen der Rechtecke im Bereich (Ebene „Rahmen“), aufsteigend.
fn rechtecke(host: &TestHost) -> Vec<u64> {
    host.canvas_layer(BEREICH, "rahmen")
        .iter()
        .map(|e| e.id)
        .collect()
}

/// Wählt `ids` und ruft „Löschen“.
fn loeschen(host: &mut TestHost, ids: &[u64]) {
    host.canvas_event(BEREICH, CanvasEvent::SelectionChanged(ids.to_vec()))
        .unwrap();
    host.run_command("loeschen-a", im_bereich()).unwrap();
}

/// Der Knopf „Rückgängig“ der Statuszeile.
fn rueckgaengig(host: &mut TestHost) {
    host.run_command("rueckgaengig-a", im_bereich()).unwrap();
}

fn status(host: &TestHost) -> String {
    host.status().expect("Statuszeile").text_key.clone()
}

/// E4-014: Zwei „Löschen“ nacheinander, dann zweimal „Rückgängig“: Beide kommen zurück (das
/// zuletzt gelöschte zuerst), danach gibt es nichts mehr zurückzuholen.
#[test]
fn delete_twice_undo_restores_both() {
    let mut host = gestartet();
    host.paste(
        ClipTarget::Canvas(BEREICH.into()),
        "rechteck 0 0 1 1\nrechteck 2 2 3 3\nrechteck 4 4 5 5\n",
    )
    .unwrap();
    assert_eq!(rechtecke(&host), vec![1, 2, 3]);
    loeschen(&mut host, &[1]);
    loeschen(&mut host, &[3]);
    assert_eq!(rechtecke(&host), vec![2]);
    assert_eq!(status(&host), "status-geloescht-eins");
    // Das zuletzt gelöschte zuerst, dann das frühere; die freien Kennungen bleiben.
    rueckgaengig(&mut host);
    assert_eq!(rechtecke(&host), vec![2, 3]);
    rueckgaengig(&mut host);
    assert_eq!(rechtecke(&host), vec![1, 2, 3]);
    rueckgaengig(&mut host);
    assert_eq!(status(&host), "status-nichts-zurueck");
    assert_eq!(rechtecke(&host), vec![1, 2, 3]);
    // Ein anderer Schritt zwischen zwei „Löschen“ beginnt den Stapel neu: Das frühere „Löschen“
    // passt nicht mehr zum Dokument und kommt nicht zurück.
    loeschen(&mut host, &[1]);
    host.paste(ClipTarget::Canvas(BEREICH.into()), "rechteck 6 6 7 7\n")
        .unwrap();
    loeschen(&mut host, &[2]);
    assert_eq!(rechtecke(&host), vec![3, 4]);
    rueckgaengig(&mut host);
    assert_eq!(rechtecke(&host), vec![2, 3, 4]);
    rueckgaengig(&mut host);
    assert_eq!(status(&host), "status-nichts-zurueck");
    assert_eq!(rechtecke(&host), vec![2, 3, 4]);
}
