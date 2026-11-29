//! Plug-ins Etappe 4, Task 4: Befehle laufen mit Arbeitsbereich und Ziel (`run-command-in`).
//! Das Test-Plug-in `test-faelle` meldet beim Befehl `kontext`, womit er aufgerufen wurde.
//! Menü, Leiste und Tastenkürzel reichen den angemeldeten Arbeitsbereich des Befehls durch;
//! der Arbeitsbereich wird dabei nicht gewechselt.

mod common;

use common::plugin_rig::{Rig, rig, rig_modellrecht};
use egui::{Event, Modifiers, PointerButton, Pos2};
use planora_app::canvas::registry::intern;
use planora_app::drawing_state::WorkArea;
use planora_app::{plugin_canvas, plugins, shell_panels};
use planora_feature::{BodyRef, FeatureKind};

const FAELLE: &str = "planora.test-faelle";

/// Die Meldungen der Plug-ins in der Statuszeile des aktiven Tabs, über einige Bilder.
fn meldungen(r: &mut Rig) -> Vec<String> {
    let mut seen: Vec<String> = r
        .ws()
        .active_tab()
        .state
        .message
        .clone()
        .into_iter()
        .collect();
    for _ in 0..4 {
        r.frame(Vec::new());
        seen.extend(r.ws().active_tab().state.message.clone());
    }
    seen
}

/// Klickt in der Mitte von `at` und sammelt dabei die Meldungen.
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
    ] {
        r.frame(events);
        seen.extend(r.ws().active_tab().state.message.clone());
    }
    seen
}

fn hat(m: &[String], text: &str) -> bool {
    m.iter().any(|t| t.ends_with(text))
}

#[test]
fn canvas_toolbar_passes_workspace() {
    let mut r = rig();
    plugin_canvas::switch_area(r.ws_mut(), WorkArea::Plugin(intern(FAELLE, "pruef")));
    let shot = r.settle();
    let tool = shell_panels::last_layout(&r.ctx)
        .and_then(|l| l.tool)
        .expect("Werkzeugfeld");
    let knopf = shot.rect_of("Kontext").expect("Knopf „Kontext“");
    assert!(tool.contains_rect(knopf), "{tool:?} {knopf:?}");
    let m = klick_mit_meldungen(&mut r, knopf.center());
    assert!(hat(&m, "kontext Some(\"pruef\") None"), "{m:?}");
}

#[test]
fn keys_pass_registered_workspace() {
    let mut r = rig();
    // Ein Kürzel führt den Befehl mit dem angemeldeten Arbeitsbereich aus, ohne ihn zu wechseln.
    plugins::run_keys(r.ws_mut(), &[format!("{FAELLE}.kontext")]);
    let m = meldungen(&mut r);
    assert!(hat(&m, "kontext Some(\"pruef\") None"), "{m:?}");
    assert_eq!(r.area(), WorkArea::Model);
}

#[test]
fn addins_menu_runs_as_one_step() {
    let mut r = rig();
    let vorher = r.ws().active_tab().history().undo_len();
    let mut shot = r.settle();
    for text in ["Datei", "Zusatzmodule", "Test-Fälle", "Transaktion"] {
        // Der jüngste Treffer liegt im Menü (der Baum nennt „Test-Fälle“ ebenfalls).
        let at = shot
            .0
            .iter()
            .rfind(|(t, _)| t == text)
            .unwrap_or_else(|| panic!("„{text}“ fehlt: {:?}", shot.0))
            .1
            .center();
        r.click(at);
        shot = r.settle();
    }
    assert_eq!(r.ws().active_tab().history().undo_len(), vorher + 1);
}

/// Etappe 6, Task 7: Der Befehl am Körper (`tree.body`) bekommt die Kennung des Features, das den
/// Körper angelegt hat (Festlegung 2), nicht die Spitze: Nach einem Verschieben ist die Spitze
/// das Verschieben-Feature.
#[test]
fn ziel_ist_der_ersteller() {
    let mut r = rig_modellrecht(true);
    let (quader, verschieben, name) = {
        let tab = r.ws_mut().active_tab_mut();
        tab.state.create_box(glam::DVec3::splat(10.0)).unwrap();
        tab.observe_history(false);
        let quader = tab.state.document.body_tips()[0];
        let verschieben = tab
            .state
            .add_feature(
                Some("Verschieben"),
                FeatureKind::Move {
                    body: BodyRef {
                        feature: quader,
                        index: 0,
                    },
                    delta: glam::DVec3::X,
                },
            )
            .unwrap();
        tab.observe_history(false);
        (quader, verschieben, tab.state.bodies[0].name.clone())
    };
    assert_ne!(quader, verschieben);
    let tip = r.ws().active_tab().state.document.body_tips()[0];
    assert_eq!(tip, verschieben, "die Spitze ist das Verschieben");
    let rect = r.settle().rect_of(&name).expect("Zeile des Körpers");
    klick(&mut r, rect.center(), PointerButton::Secondary);
    let shot = r.frame(Vec::new());
    let eintrag = shot.rect_of("Platz Körper").expect("Eintrag im Menü");
    let m = klick(&mut r, eintrag.center(), PointerButton::Primary);
    assert!(
        hat(&m, &format!("kontext None Some({})", quader.0)),
        "Ziel ist der Quader: {m:?}"
    );
    assert!(
        !hat(&m, &format!("kontext None Some({})", verschieben.0)),
        "nicht die Spitze: {m:?}"
    );
}

/// Eine Taste wie in der Oberfläche: Bewegen, Drücken, Loslassen, Meldungen sammeln.
fn klick(r: &mut Rig, at: Pos2, button: PointerButton) -> Vec<String> {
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
