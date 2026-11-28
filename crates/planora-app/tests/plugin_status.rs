//! Plug-ins Etappe 4, Task 8: Statusmeldungen mit Knopf, Verlauf und Fortschritt in der
//! Statuszeile. Das Test-Plug-in `test-faelle` meldet mit `status-knopf` „Fertig: 3“ mit dem
//! Knopf „Rückgängig“ (Befehl `status-ziel`), mit `status-viele` 60 Meldungen in einem Aufruf und
//! zeigt mit `fortschritt` einen Balken, den `fortschritt-fertig` wieder wegnimmt.

mod common;

use common::plugin_rig::{Rig, Shot, rig};
use egui::{Event, Modifiers, PointerButton, Pos2, Rect};
use planora_app::{plugins, shell_panels};

const FAELLE: &str = "planora.test-faelle";

fn befehl(r: &mut Rig, id: &str) {
    plugins::run_keys(r.ws_mut(), &[format!("{FAELLE}.{id}")]);
}

/// Das Feld der Statuszeile im letzten Bild.
fn status_rect(r: &Rig) -> Rect {
    shell_panels::field_rects(&r.ctx)
        .into_iter()
        .find(|(n, _)| *n == "Status")
        .map(|(_, rect)| rect)
        .expect("Statuszeile")
}

/// Texte in der Statuszeile (die jüngsten zuerst nicht nötig: alle im Feld).
fn in_status(r: &Rig, shot: &Shot) -> Vec<(String, Rect)> {
    let feld = status_rect(r);
    shot.0
        .iter()
        .filter(|(_, at)| feld.contains_rect(*at))
        .cloned()
        .collect()
}

/// Klickt bei `at` und sammelt dabei die Meldungen des aktiven Tabs.
fn klick_mit_meldungen(r: &mut Rig, at: Pos2) -> Vec<String> {
    let mut seen = Vec::new();
    let b = |pressed| Event::PointerButton {
        pos: at,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::default(),
    };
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

#[test]
fn status_with_button_runs_command() {
    let mut r = rig();
    befehl(&mut r, "status-knopf");
    let shot = r.settle();
    let status = in_status(&r, &shot);
    assert!(
        status.iter().any(|(t, _)| t.ends_with("Fertig: 3")),
        "{status:?}"
    );
    let knopf = status
        .iter()
        .find(|(t, _)| t == "Rückgängig")
        .unwrap_or_else(|| panic!("Knopf fehlt: {status:?}"))
        .1;
    let m = klick_mit_meldungen(&mut r, knopf.center());
    assert!(m.iter().any(|t| t.ends_with("befehl status-ziel")), "{m:?}");
}

#[test]
fn all_messages_of_a_frame_reach_history() {
    let mut r = rig();
    befehl(&mut r, "status-viele");
    let shot = r.settle();
    let log = &r.ws().plugins.status;
    assert_eq!(log.history().count(), 50);
    assert!(log.history().next().unwrap().text.ends_with("Nr. 60"));
    let status = in_status(&r, &shot);
    assert!(
        status.iter().any(|(t, _)| t.ends_with("Nr. 60")),
        "{status:?}"
    );
    // Ein Klick auf die Statuszeile zeigt den Verlauf als Liste.
    let text = status
        .iter()
        .find(|(t, _)| t.ends_with("Nr. 60"))
        .unwrap()
        .1;
    r.click(text.center());
    let shot = r.frame(Vec::new());
    let zeilen = shot.0.iter().filter(|(t, _)| t.contains("Nr. ")).count();
    assert!(zeilen > 10, "Verlauf offen: {:?}", shot.0);
}

#[test]
fn progress_appears_and_goes() {
    let mut r = rig();
    befehl(&mut r, "fortschritt");
    let shot = r.settle();
    let (bar, n) = r.ws().plugins.status.shown_progress().expect("Balken");
    assert_eq!((bar.fraction, n), (Some(0.5), 1));
    assert!(
        in_status(&r, &shot).iter().any(|(t, _)| t == "Rechnet"),
        "{:?}",
        shot.0
    );
    befehl(&mut r, "fortschritt-fertig");
    let shot = r.settle();
    assert!(r.ws().plugins.status.shown_progress().is_none());
    assert!(!shot.0.iter().any(|(t, _)| t == "Rechnet"));
}

#[test]
fn stopped_plugin_locks_history_buttons() {
    let mut r = rig();
    befehl(&mut r, "status-knopf");
    befehl(&mut r, "fortschritt");
    r.settle();
    assert!(
        r.ws()
            .plugins
            .status
            .history_with_buttons()
            .any(|(_, an)| an)
    );
    r.ws_mut().plugins.set_enabled(FAELLE, false);
    let shot = r.settle();
    let log = &r.ws().plugins.status;
    assert!(log.shown_progress().is_none(), "Balken weg");
    assert!(log.history().any(|e| e.button.is_some()), "Eintrag bleibt");
    assert!(
        log.history_with_buttons().all(|(_, an)| !an),
        "Knopf gesperrt"
    );
    // Die Statuszeile zeigt den Knopf gesperrt: ein Klick führt nichts aus.
    let (_, at) = in_status(&r, &shot)
        .into_iter()
        .find(|(t, _)| t == "Rückgängig")
        .unwrap_or_else(|| panic!("gesperrter Knopf fehlt: {:?}", shot.0));
    let m = klick_mit_meldungen(&mut r, at.center());
    assert!(
        !m.iter().any(|t| t.ends_with("befehl status-ziel")),
        "{m:?}"
    );
}

#[test]
fn status_never_clears_program_message() {
    let mut r = rig();
    r.ws_mut().active_tab_mut().state.message = Some("Speichern misslang".into());
    befehl(&mut r, "status-knopf");
    let shot = r.settle();
    assert_eq!(
        r.ws().active_tab().state.message.as_deref(),
        Some("Speichern misslang")
    );
    let status = in_status(&r, &shot);
    assert!(
        status.iter().any(|(t, _)| t == "Speichern misslang"),
        "{status:?}"
    );
    assert!(
        !status.iter().any(|(t, _)| t.ends_with("Fertig: 3")),
        "{status:?}"
    );
    // Die Meldung steht trotzdem im Verlauf.
    assert!(r.ws().plugins.status.history().next().is_some());
}

#[test]
fn status_yields_to_pick_mode_hint() {
    let mut r = rig();
    befehl(&mut r, "status-knopf");
    r.settle();
    // „Skizze erstellen“ ohne Vorauswahl wartet auf die Wahl einer Ebene.
    r.ws_mut()
        .active_tab_mut()
        .state
        .start_create_sketch()
        .expect("Skizze erstellen");
    assert!(r.ws().active_tab().state.pending_pick.is_some());
    let shot = r.settle();
    let status = in_status(&r, &shot);
    assert!(
        !status.iter().any(|(t, _)| t.ends_with("Fertig: 3")),
        "{status:?}"
    );
    assert!(!status.iter().any(|(t, _)| t == "Rückgängig"), "{status:?}");
    // Ohne Wahlmodus ist die Meldung (noch nicht abgelaufen) wieder da.
    r.ws_mut().active_tab_mut().state.cancel_pending_pick();
    let shot = r.settle();
    assert!(
        in_status(&r, &shot)
            .iter()
            .any(|(t, _)| t.ends_with("Fertig: 3")),
        "{:?}",
        shot.0
    );
}
