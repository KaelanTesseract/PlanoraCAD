//! Plug-ins Etappe 5, Task 10: Jobs in der App. Der Balken eines Jobs steht in der Statuszeile mit
//! „Abbrechen“; fertige Jobs gehen jedes Bild nach `poll` an `on-job`, in Reihenfolge, und erst
//! nach einem offenen langen Schritt. Der Stand (`watch`) wird bei der Zustellung geprüft, nicht
//! beim Ende des Jobs: ein anderes aktives Tab oder ein bewegter Zähler machen aus `done` `stale`.
//!
//! test-faelle startet Jobs mit dem Befehl `job`, das Ziel wählt den Fall: 3 `endlos`, 10 `echo`
//! „3“ ohne `watch`, 11 `echo` „5“ mit `watch section`, 12 `echo` „7“ mit `watch document`; die
//! Fälle 10 bis 12 schreiben bei `done` einen Schritt „Fertig: <n>“.

mod common;

use common::plugin_rig::{Rig, Shot, rig_with};
use planora_app::plugin_document;
use planora_app::plugins;
use planora_app::shell_panels;
use planora_feature::SectionData;
use planora_plugin_host::runtime::CommandContext;
use planora_project::config::Config;
use std::time::{Duration, Instant};

const FAELLE: &str = "planora.test-faelle";

const ENDLOS: u64 = 3;
const OHNE: u64 = 10;
const ABSCHNITT: u64 = 11;
const DOKUMENT: u64 = 12;

fn neu(name: &str) -> Rig {
    rig_with(&format!("jobs-{name}"), None, Config::default())
}

/// Startet den Job-Fall `fall` im aktiven Tab (wie ein Befehl aus dem Menü).
fn job(r: &mut Rig, fall: u64) {
    plugin_document::run_command_in(
        r.ws_mut(),
        FAELLE,
        "job",
        CommandContext {
            workspace: None,
            target: Some(fall),
        },
    );
}

fn befehl(r: &mut Rig, id: &str) {
    plugin_document::run_command(r.ws_mut(), FAELLE, id);
}

/// Alle Meldungen der Plug-ins bisher (Verlauf der Statuszeile, älteste zuerst).
fn verlauf(r: &Rig) -> Vec<String> {
    let mut v: Vec<String> = r
        .ws()
        .plugins
        .status
        .history()
        .map(|e| e.text.clone())
        .collect();
    v.reverse();
    v
}

fn gemeldet(r: &Rig, text: &str) -> bool {
    verlauf(r).iter().any(|t| t.ends_with(text))
}

/// Bilder, bis `text` gemeldet ist (höchstens 30 s).
fn bis_gemeldet(r: &mut Rig, text: &str) {
    let start = Instant::now();
    while !gemeldet(r, text) {
        assert!(
            start.elapsed() < Duration::from_secs(30),
            "{text} fehlt: {:?}",
            verlauf(r)
        );
        r.frame(Vec::new());
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Holt die Ereignisse des Hosts ohne Bild ab, bis `n` Jobs fertig auf die Zustellung warten
/// (sie gehen erst im nächsten Bild an das Plug-in).
fn bis_fertig(r: &mut Rig, n: usize) {
    let start = Instant::now();
    loop {
        let ws = r.ws_mut();
        ws.plugins.update(&mut ws.config);
        if ws.plugins.waiting_jobs() >= n {
            return;
        }
        assert!(start.elapsed() < Duration::from_secs(30), "Job endet nicht");
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Der Abschnitt von test-faelle im aktiven Tab.
fn abschnitt(r: &Rig) -> Option<Vec<u8>> {
    let s = r
        .ws()
        .active_tab()
        .state
        .document
        .plugin_section(FAELLE)?
        .clone();
    match &s.data {
        SectionData::Loaded { bytes, .. } => Some(bytes.to_vec()),
        SectionData::Damaged { .. } => panic!("beschädigt"),
    }
}

fn schritte(r: &Rig) -> usize {
    r.ws().active_tab().history().undo_len()
}

fn label(r: &Rig) -> Option<String> {
    r.ws().active_tab().undo_label()
}

/// Texte in der Statuszeile.
fn in_status(r: &Rig, shot: &Shot) -> Vec<(String, egui::Rect)> {
    let feld = shell_panels::field_rects(&r.ctx)
        .into_iter()
        .find(|(n, _)| *n == "Status")
        .map(|(_, rect)| rect)
        .expect("Statuszeile");
    shot.0
        .iter()
        .filter(|(_, at)| feld.contains_rect(*at))
        .cloned()
        .collect()
}

#[test]
fn job_shows_bar_and_cancel_button() {
    let mut r = neu("balken");
    // `endlos` fragt den Abbruch nie ab: der Balken bleibt, bis „Abbrechen“ ihn hart beendet.
    job(&mut r, ENDLOS);
    let shot = r.settle();
    let (bar, n) = r.ws().plugins.status.shown_progress().expect("Balken");
    assert_eq!((bar.cancellable, n), (Some(1), 1));
    let status = in_status(&r, &shot);
    assert!(
        status.iter().any(|(t, _)| t == "Rechnet endlos"),
        "{status:?}"
    );
    let knopf = status
        .iter()
        .find(|(t, _)| t == "Abbrechen")
        .unwrap_or_else(|| panic!("Abbrechen fehlt: {status:?}"))
        .1;
    // Rechts neben dem Balken.
    let balken = status
        .iter()
        .find(|(t, _)| t == "Rechnet endlos")
        .unwrap()
        .1;
    assert!(knopf.left() >= balken.right() - 1.0, "{knopf:?} {balken:?}");
    r.click(knopf.center());
    bis_gemeldet(&mut r, "job 1 cancelled");
    assert!(r.ws().plugins.status.shown_progress().is_none());
    let shot = r.settle();
    assert!(
        !shot.0.iter().any(|(t, _)| t == "Abbrechen"),
        "{:?}",
        shot.0
    );
}

#[test]
fn job_result_is_one_undo_step_with_args() {
    let mut r = neu("schritt");
    job(&mut r, OHNE);
    bis_gemeldet(&mut r, "job 1 done 3");
    assert_eq!(abschnitt(&r), Some(b"3".to_vec()));
    assert_eq!(schritte(&r), 1, "genau ein Schritt");
    assert_eq!(label(&r).as_deref(), Some("Fertig: 3"));
    assert!(r.ws().plugins.status.shown_progress().is_none());
}

#[test]
fn stale_is_checked_at_delivery() {
    let mut r = neu("veraltet");
    job(&mut r, ABSCHNITT);
    // Der Job ist fertig, aber noch nicht zugestellt; dann schreibt ein anderer Befehl.
    bis_fertig(&mut r, 1);
    befehl(&mut r, "baum-plus");
    let nach_plus = abschnitt(&r);
    assert_eq!(schritte(&r), 1);
    bis_gemeldet(&mut r, "job 1 stale");
    assert!(!gemeldet(&r, "job 1 done"));
    assert_eq!(abschnitt(&r), nach_plus, "Abschnitt unverändert");
    assert_eq!(schritte(&r), 1);
    // Ohne Änderung dazwischen kommt dasselbe als `done` an.
    job(&mut r, ABSCHNITT);
    bis_fertig(&mut r, 1);
    bis_gemeldet(&mut r, "job 2 done 5");
    assert_eq!(abschnitt(&r), Some(b"5".to_vec()));
    assert_eq!(schritte(&r), 2);
}

#[test]
fn other_tab_makes_result_stale() {
    let mut r = neu("anderer-tab");
    job(&mut r, ABSCHNITT);
    bis_fertig(&mut r, 1);
    r.ws_mut().new_tab();
    bis_gemeldet(&mut r, "job 1 stale");
    assert_eq!(abschnitt(&r), None);
    assert_eq!(schritte(&r), 0);
    r.ws_mut().activate(0);
    r.settle();
    assert_eq!(abschnitt(&r), None);
    assert_eq!(schritte(&r), 0);
}

#[test]
fn switching_back_before_delivery_is_not_stale() {
    let mut r = neu("zurueck");
    r.ws_mut().new_tab();
    r.ws_mut().activate(0);
    r.settle();
    job(&mut r, ABSCHNITT);
    bis_fertig(&mut r, 1);
    r.ws_mut().activate(1);
    r.ws_mut().activate(0);
    bis_gemeldet(&mut r, "job 1 done 5");
    assert!(!gemeldet(&r, "stale"));
    assert_eq!(abschnitt(&r), Some(b"5".to_vec()));
    assert_eq!(label(&r).as_deref(), Some("Fertig: 5"));
}

#[test]
fn result_waits_for_open_long_step() {
    let mut r = neu("langer-schritt");
    befehl(&mut r, "lang-beginn");
    job(&mut r, OHNE);
    bis_fertig(&mut r, 1);
    for _ in 0..5 {
        r.frame(Vec::new());
    }
    assert!(!gemeldet(&r, "job 1"), "{:?}", verlauf(&r));
    assert_eq!(r.ws().plugins.waiting_jobs(), 1, "zurückgestellt");
    assert_eq!(schritte(&r), 0);
    befehl(&mut r, "lang-setzen-a");
    befehl(&mut r, "lang-ende");
    assert_eq!(schritte(&r), 1);
    assert!(!gemeldet(&r, "job 1"));
    // Im nächsten Bild: zwei getrennte Schritte.
    r.frame(Vec::new());
    assert!(gemeldet(&r, "job 1 done 3"), "{:?}", verlauf(&r));
    assert_eq!(schritte(&r), 2);
    assert_eq!(label(&r).as_deref(), Some("Fertig: 3"));
    r.ws_mut().active_tab_mut().undo().unwrap();
    assert_eq!(label(&r).as_deref(), Some("Rechteck 1 verschieben"));
}

/// Ist das aktive Tab für Plug-ins gesperrt (hier: eine Skizze offen), wartet das Ergebnis, statt
/// im gescheiterten `document.begin` verloren zu gehen; nach dem Schließen kommt es an.
#[test]
fn result_waits_while_tab_is_blocked() {
    let mut r = neu("skizze-offen");
    job(&mut r, OHNE);
    let state = &mut r.ws_mut().active_tab_mut().state;
    let sk = state
        .add_sketch(planora_feature::SketchPlane::Standard(
            planora_app::state::StandardPlane::XY,
        ))
        .unwrap();
    state.open_sketch(sk).unwrap();
    bis_fertig(&mut r, 1);
    for _ in 0..5 {
        r.frame(Vec::new());
    }
    assert!(!gemeldet(&r, "job 1"), "{:?}", verlauf(&r));
    assert_eq!(r.ws().plugins.waiting_jobs(), 1, "zurückgestellt");
    r.ws_mut().active_tab_mut().state.close_sketch();
    bis_gemeldet(&mut r, "job 1 done 3");
    assert!(!gemeldet(&r, "schreiben"), "{:?}", verlauf(&r));
    assert_eq!(abschnitt(&r), Some(b"3".to_vec()));
    assert_eq!(label(&r).as_deref(), Some("Fertig: 3"));
}

#[test]
fn watch_none_always_done() {
    let mut r = neu("ohne-watch");
    job(&mut r, OHNE);
    bis_fertig(&mut r, 1);
    // Abschnitt geändert und Tab gewechselt: ohne `watch` zählt beides nicht.
    befehl(&mut r, "baum-plus");
    r.ws_mut().new_tab();
    bis_gemeldet(&mut r, "job 1 done 3");
    assert_eq!(abschnitt(&r), Some(b"3".to_vec()), "im aktiven Tab");
    assert_eq!(label(&r).as_deref(), Some("Fertig: 3"));
}

#[test]
fn document_watch_sees_model_change() {
    use planora_math::DVec3;
    let mut r = neu("dokument");
    job(&mut r, DOKUMENT);
    bis_fertig(&mut r, 1);
    // Ein Körper ändert das Dokument, nicht den Abschnitt.
    let tab = r.ws_mut().active_tab_mut();
    tab.state.create_box(DVec3::splat(10.0)).unwrap();
    tab.observe_history(false);
    bis_gemeldet(&mut r, "job 1 stale");
    assert_eq!(abschnitt(&r), None);
    // Unverändert: `done`.
    job(&mut r, DOKUMENT);
    bis_fertig(&mut r, 1);
    bis_gemeldet(&mut r, "job 2 done 7");
    assert_eq!(abschnitt(&r), Some(b"7".to_vec()));
}

#[test]
fn only_done_turns_stale() {
    use planora_app::plugins::job_outcome;
    use planora_plugin_host::runtime::Watch;
    use planora_plugin_host::{DocState, FinishedJob, JobOutcome};
    let s = |doc, section, model| DocState {
        doc,
        section,
        model,
    };
    let fertig = |watch, outcome| FinishedJob {
        plugin: FAELLE.into(),
        generation: 1,
        id: 1,
        watch,
        started: Some(s(1, 2, 3)),
        outcome,
    };
    let done = JobOutcome::Done(b"x".to_vec());
    let j = fertig(Watch::Section, done.clone());
    assert_eq!(
        job_outcome(&j, Some(s(1, 2, 9))),
        done,
        "Modell zählt nicht"
    );
    assert_eq!(job_outcome(&j, Some(s(1, 3, 3))), JobOutcome::Stale);
    assert_eq!(job_outcome(&j, Some(s(2, 2, 3))), JobOutcome::Stale);
    assert_eq!(job_outcome(&j, None), JobOutcome::Stale);
    let j = fertig(Watch::Document, done.clone());
    assert_eq!(job_outcome(&j, Some(s(1, 2, 3))), done);
    assert_eq!(job_outcome(&j, Some(s(1, 2, 4))), JobOutcome::Stale);
    assert_eq!(job_outcome(&j, Some(s(2, 2, 3))), JobOutcome::Stale);
    let j = fertig(Watch::None, done.clone());
    assert_eq!(job_outcome(&j, None), done);
    // Andere Ausgänge bleiben, auch wenn sich alles geändert hat.
    for o in [
        JobOutcome::Failed("f".into()),
        JobOutcome::Cancelled,
        JobOutcome::Crashed("c".into()),
    ] {
        let j = fertig(Watch::Section, o.clone());
        assert_eq!(job_outcome(&j, Some(s(9, 9, 9))), o);
    }
}

/// Ein Bild wie in eframe (`logic`, dann `ui`, mit laufender Uhr). Gibt zurück, wie lange die App
/// bis zum nächsten Bild ohne Eingabe warten will, und was das Bild an Text zeichnete.
fn bild_wie_eframe(r: &mut Rig, uhr: Instant) -> (Duration, Shot) {
    use eframe::App as _;
    let mut f = eframe::Frame::_new_kittest();
    let mut raw = common::plugin_rig::raw(Vec::new());
    raw.time = Some(uhr.elapsed().as_secs_f64());
    let app = &mut r.app;
    let out = r.ctx.run_ui(raw, |ui| {
        app.logic(ui.ctx(), &mut f);
        app.ui(ui, &mut f);
    });
    let d = out.viewport_output[&egui::ViewportId::ROOT].repaint_delay;
    let shot = common::plugin_rig::texts(&out);
    out.drop_without_applying_deltas();
    (d, shot)
}

/// Handtest Etappe 5 („Raster füllen“ in `beispiel-flaeche`): Ohne Eingabe zeichnet eframe nur,
/// wenn die App ein Bild verlangt. Ein Job, der im Hintergrund endet, muss ohne Mausbewegung
/// zugestellt **und gezeichnet** werden: Nach dem Bild, in dem `poll` das Ende abholt und
/// `deliver_jobs` das Ergebnis zustellt (beides erst nach Zeichenfläche und Statuszeile), muss
/// noch ein Bild folgen.
#[test]
fn finished_job_is_drawn_without_input() {
    let mut r = common::plugin_rig::rig_pakete(
        "jobs-ohne-eingabe",
        &["beispiel-flaeche"],
        None,
        Config::default(),
    );
    let flaeche = planora_app::canvas::registry::intern("planora.beispiel-flaeche", "flaeche-a");
    planora_app::plugin_canvas::switch_area(
        r.ws_mut(),
        planora_app::drawing_state::WorkArea::Plugin(flaeche),
    );
    let uhr = Instant::now();
    // Die Bilder des Aufbaus abklingen lassen (Leerlauf: die App wartet nur auf die Autosicherung).
    let ruhig = |d: Duration| d >= Duration::from_secs(1);
    let start = Instant::now();
    loop {
        let (d, _) = bild_wie_eframe(&mut r, uhr);
        if ruhig(d) {
            break;
        }
        assert!(
            start.elapsed() < Duration::from_secs(30),
            "kommt nicht zur Ruhe"
        );
        std::thread::sleep(d.min(Duration::from_millis(50)));
    }
    plugin_document::run_command(r.ws_mut(), "planora.beispiel-flaeche", "raster-a");
    // Wie die Ereignisschleife: ein Bild nach dem Start (der Klick im Menü), danach nur, wenn
    // die App eins verlangt hat.
    let mut bilder_danach = None;
    let mut letztes;
    let start = Instant::now();
    loop {
        let vorher = schritte(&r);
        let (d, shot) = bild_wie_eframe(&mut r, uhr);
        letztes = shot.0;
        if schritte(&r) > vorher {
            bilder_danach = Some(0);
        } else if let Some(n) = &mut bilder_danach {
            *n += 1;
        }
        if ruhig(d) {
            break;
        }
        assert!(
            start.elapsed() < Duration::from_secs(30),
            "Bilder enden nicht"
        );
        std::thread::sleep(d.min(Duration::from_millis(50)));
    }
    assert_eq!(
        label(&r).as_deref(),
        Some("Raster füllen: 400 Rechtecke"),
        "ohne Eingabe nicht zugestellt (wartend: {})",
        r.ws().plugins.waiting_jobs()
    );
    assert!(
        bilder_danach.is_some_and(|n| n >= 1),
        "nach der Zustellung kam ohne Eingabe kein Bild mehr"
    );
    assert!(r.ws().plugins.status.shown_progress().is_none());
    assert!(
        !letztes.iter().any(|(t, _)| t == "Abbrechen"),
        "das letzte Bild zeigt noch den Balken: {letztes:?}"
    );
}

/// Ein erfundener fertiger Job von `plugin` (Restpunkte Task 7: Obergrenze der wartenden
/// Ergebnisse).
fn erfunden(
    plugin: &str,
    generation: u64,
    id: u64,
    outcome: planora_plugin_host::JobOutcome,
) -> planora_plugin_host::FinishedJob {
    planora_plugin_host::FinishedJob {
        plugin: plugin.into(),
        generation,
        id,
        watch: planora_plugin_host::runtime::Watch::None,
        started: None,
        outcome,
    }
}

/// Die Ausgänge der wartenden Jobs von `plugin` (Id, abgebrochen?), in Reihenfolge.
fn wartend(r: &Rig, plugin: &str) -> Vec<(u64, bool)> {
    r.ws()
        .plugins
        .waiting()
        .filter(|j| j.plugin == plugin)
        .map(|j| {
            (
                j.id,
                j.outcome == planora_plugin_host::JobOutcome::Cancelled,
            )
        })
        .collect()
}

/// E5-036/E5-046: Wartende Ergebnisse haben je Plug-in eine Obergrenze (64 Ergebnisse,
/// 256 MiB). Darüber wird das älteste zu `cancelled` (zugestellt, sobald es darf) und
/// protokolliert; ein anderes Plug-in zählt für sich. Keine Zeitgrenze.
#[test]
fn held_results_have_a_limit() {
    use planora_app::plugins::{MAX_HELD_BYTES, MAX_HELD_RESULTS};
    use planora_plugin_host::JobOutcome;
    assert_eq!((MAX_HELD_RESULTS, MAX_HELD_BYTES), (64, 256 << 20));
    let mut r = neu("obergrenze");
    befehl(&mut r, "lang-beginn");
    let g = r.ws().plugins.host.generation(FAELLE).expect("läuft");
    // Ein Ergebnis eines anderen Plug-ins zählt nicht bei test-faelle mit.
    let fremd = erfunden("planora.anderes", 1, 1, JobOutcome::Done(b"x".to_vec()));
    let jobs: Vec<_> = (1001..=1065)
        .map(|id| erfunden(FAELLE, g, id, JobOutcome::Done(b"x".to_vec())))
        .collect();
    r.ws_mut().plugins.hold_finished([fremd]);
    r.ws_mut().plugins.hold_finished(jobs);
    assert_eq!(wartend(&r, "planora.anderes"), vec![(1, false)]);
    // Bilder ändern daran nichts (das fremde Plug-in läuft nicht: sein Ergebnis fällt weg).
    for _ in 0..3 {
        r.frame(Vec::new());
    }
    let w = wartend(&r, FAELLE);
    assert_eq!(w.len(), 65, "nichts verworfen, nur umgewandelt");
    assert_eq!(w[0], (1001, true), "das älteste wird `cancelled`");
    assert!(w[1..].iter().all(|(_, c)| !c), "{w:?}");
    let key = r.ws().plugins.host.state_key(FAELLE);
    let protokoll: Vec<String> = r
        .ws()
        .plugins
        .log
        .entries(&key)
        .map(|e| e.text.clone())
        .collect();
    assert!(
        protokoll.iter().any(|t| t.contains("1001")),
        "protokolliert: {protokoll:?}"
    );
    // Zugestellt, sobald es darf: nach dem langen Schritt alle, in Reihenfolge (je Bild
    // höchstens `MAX_DELIVERIES_PER_FRAME`).
    befehl(&mut r, "lang-setzen-a");
    befehl(&mut r, "lang-ende");
    for _ in 0..5 {
        r.frame(Vec::new());
    }
    assert_eq!(wartend(&r, FAELLE), Vec::new());
    assert!(gemeldet(&r, "job 1065 done x"), "{:?}", verlauf(&r));

    // Bytes: fünf Ergebnisse zu je 64 MiB sind 320 MiB; das älteste fällt, dann passen 256.
    let mut r = neu("obergrenze-bytes");
    befehl(&mut r, "lang-beginn");
    let g = r.ws().plugins.host.generation(FAELLE).expect("läuft");
    let jobs: Vec<_> = (1..=5)
        .map(|id| erfunden(FAELLE, g, id, JobOutcome::Done(vec![0; 64 << 20])))
        .collect();
    r.ws_mut().plugins.hold_finished(jobs);
    assert_eq!(
        wartend(&r, FAELLE),
        vec![(1, true), (2, false), (3, false), (4, false), (5, false)]
    );
}

/// E5-037: Endet das Plug-in, fallen seine wartenden Ergebnisse weg (auch solange das Tab
/// gesperrt ist); eine neue Instanz bekommt sie nie.
#[test]
fn held_results_dropped_after_plugin_end() {
    let mut r = neu("ende");
    job(&mut r, OHNE);
    let state = &mut r.ws_mut().active_tab_mut().state;
    let sk = state
        .add_sketch(planora_feature::SketchPlane::Standard(
            planora_app::state::StandardPlane::XY,
        ))
        .unwrap();
    state.open_sketch(sk).unwrap();
    bis_fertig(&mut r, 1);
    r.frame(Vec::new());
    assert_eq!(r.ws().plugins.waiting_jobs(), 1, "zurückgestellt");
    r.ws_mut().plugins.set_enabled(FAELLE, false);
    r.frame(Vec::new());
    assert_eq!(
        r.ws().plugins.waiting_jobs(),
        0,
        "mit dem Plug-in verworfen"
    );
    assert!(r.ws().plugins.status.shown_progress().is_none());
    // Wieder an, Skizze zu: nichts kommt mehr an.
    r.ws_mut().plugins.set_enabled(FAELLE, true);
    r.ws_mut().active_tab_mut().state.close_sketch();
    for _ in 0..5 {
        r.frame(Vec::new());
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(!gemeldet(&r, "job 1"), "{:?}", verlauf(&r));
    assert_eq!(abschnitt(&r), None);
}

/// E5-038: Der Balken eines fertigen Jobs bleibt stehen, solange sein Ergebnis noch wartet
/// (ohne „Abbrechen“: zu brechen gibt es nichts mehr); mit der Zustellung verschwindet er.
#[test]
fn bar_stays_while_result_waits() {
    let mut r = neu("balken-wartet");
    befehl(&mut r, "lang-beginn");
    job(&mut r, OHNE);
    bis_fertig(&mut r, 1);
    let shot = r.settle();
    let (bar, n) = r
        .ws()
        .plugins
        .status
        .shown_progress()
        .expect("Balken bleibt, solange das Ergebnis wartet");
    assert_eq!((bar.cancellable, n), (Some(1), 1));
    let status = in_status(&r, &shot);
    assert!(
        !status.iter().any(|(t, _)| t == "Abbrechen"),
        "nichts mehr abzubrechen: {status:?}"
    );
    befehl(&mut r, "lang-setzen-a");
    befehl(&mut r, "lang-ende");
    r.frame(Vec::new());
    assert!(gemeldet(&r, "job 1 done 3"), "{:?}", verlauf(&r));
    assert!(r.ws().plugins.status.shown_progress().is_none());
}

/// Fix-Runde 1 zu E5-036: Starten und Abbrechen in einer Schleife (ein wartender Job endet beim
/// Abbrechen sofort mit `cancelled`) füllt die Warteschlange nicht ohne Grenze. Der Host lehnt
/// `start` mit `too-many-jobs` ab, solange zu viele Ergebnisse auf die Zustellung warten.
#[test]
fn start_cancel_loop_stays_bounded() {
    use planora_app::plugins::MAX_HELD_RESULTS;
    let mut r = neu("abbruchschleife");
    befehl(&mut r, "lang-beginn");
    // Vier laufen endlos: jeder weitere Job wartet auf einen Platz.
    for _ in 0..4 {
        job(&mut r, ENDLOS);
    }
    let mut abgelehnt = 0;
    let mut letzte = 4;
    for _ in 0..1000 {
        job(&mut r, ENDLOS);
        let ws = r.ws_mut();
        ws.plugins.update(&mut ws.config);
        // Die Id des eben gestarteten Jobs steht in der jüngsten Meldung „job-gestartet <id>“.
        let id = ws
            .plugins
            .status
            .history()
            .next()
            .and_then(|e| e.text.split("job-gestartet ").nth(1).map(str::to_owned))
            .and_then(|t| t.trim().parse::<u64>().ok())
            .filter(|id| *id > letzte);
        match id {
            Some(id) => {
                letzte = id;
                ws.plugins.host.cancel_job(FAELLE, id);
            }
            None => abgelehnt += 1,
        }
        assert!(
            ws.plugins.waiting_jobs() <= MAX_HELD_RESULTS,
            "wartend: {}",
            ws.plugins.waiting_jobs()
        );
    }
    let ws = r.ws_mut();
    ws.plugins.update(&mut ws.config);
    assert!(ws.plugins.waiting_jobs() <= MAX_HELD_RESULTS);
    assert!(abgelehnt > 900, "too-many-jobs: {abgelehnt}");
    assert!(gemeldet(&r, "too-many-jobs"), "{:?}", verlauf(&r));
}

/// Fix-Runde 1: Je Bild gehen höchstens `MAX_DELIVERIES_PER_FRAME` fertige Jobs an `on-job`; der
/// Rest folgt in den nächsten Bildern, in Reihenfolge.
#[test]
fn deliveries_per_frame_are_limited() {
    use planora_app::plugins::MAX_DELIVERIES_PER_FRAME;
    use planora_plugin_host::JobOutcome;
    assert_eq!(MAX_DELIVERIES_PER_FRAME, 16);
    let mut r = neu("je-bild");
    befehl(&mut r, "lang-beginn");
    let g = r.ws().plugins.host.generation(FAELLE).expect("läuft");
    let jobs: Vec<_> = (2001..=2040)
        .map(|id| erfunden(FAELLE, g, id, JobOutcome::Done(b"x".to_vec())))
        .collect();
    r.ws_mut().plugins.hold_finished(jobs);
    befehl(&mut r, "lang-setzen-a");
    befehl(&mut r, "lang-ende");
    // Die Zustellung eines Bilds (in `plugins::show` einmal je Durchgang).
    let zustellen = |r: &mut Rig| {
        let rest = plugins::deliver_jobs(r.ws_mut());
        let ws = r.ws_mut();
        // Die Meldungen der Plug-ins abholen (sonst erst im nächsten Bild).
        ws.plugins.update(&mut ws.config);
        rest
    };
    assert!(zustellen(&mut r), "Rest bleibt für das nächste Bild");
    assert_eq!(r.ws().plugins.waiting_jobs(), 24);
    assert!(gemeldet(&r, "job 2016 done x"), "{:?}", verlauf(&r));
    assert!(!gemeldet(&r, "job 2017 done x"));
    assert!(zustellen(&mut r));
    assert_eq!(r.ws().plugins.waiting_jobs(), 8);
    assert!(!zustellen(&mut r));
    assert_eq!(r.ws().plugins.waiting_jobs(), 0);
    assert!(gemeldet(&r, "job 2040 done x"));
}
