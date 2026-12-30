//! Befehle rechnen im Hintergrund, abbrechbar (T-B7; Entwurf
//! `docs/superpowers/specs/2026-12-29-rechnen-im-hintergrund-design.md`).
//!
//! Ein Befehl läuft zuerst auf einer Kopie des Tabs in einem Arbeitsthread
//! ([`AppState::rehearsal`]) und danach am richtigen Tab, der die fertigen Ergebnisse nur noch
//! übernimmt ([`planora_feature::ahead`]). Bis dahin ändert sich am Dokument nichts: Abbrechen
//! hinterlässt nichts, und der Befehl bleibt ein Rückgängig-Schritt.

use crate::jobs::{Job, Poll};
use crate::mesh_body::MeshOrigin;
use crate::msg::Msg;
use crate::state::{AppState, Body};
use crate::thread_strokes::{ThreadCache, ThreadEntry};
use planora_feature::ahead::{self, Ahead};
use planora_feature::{BodyRef, Document};
use planora_i18n::tr;
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// So lange wartet das Fenster auf einen Befehl, bevor es weiterzeichnet: Kurze Befehle enden im
/// selben Bild.
pub(crate) const PATIENCE: Duration = Duration::from_millis(100);

/// Fertige Körper mit Netz, je Körper und Ergebnisstand seines Schritts.
type Bodies = HashMap<(BodyRef, u64), Body>;

/// Was ein Befehl außer den Körpern selbst gerechnet hat.
#[derive(Default)]
struct Extras {
    bodies: Bodies,
    /// Neu gebaute Netz-Körper; jeder gilt nur für sein Netz in seiner Lage.
    meshes: HashMap<BodyRef, Body>,
    /// Die Gewindelinien nach dem Befehl.
    threads: Option<ThreadEntry>,
}

#[derive(Default)]
enum Store {
    #[default]
    Off,
    Record(Extras),
    Replay(Extras),
}

thread_local! {
    static STORE: RefCell<Store> = RefCell::default();
}

/// Räumt [`STORE`] auf, auch nach einer Panik.
struct Reset;

impl Drop for Reset {
    fn drop(&mut self) {
        STORE.with(RefCell::take);
    }
}

/// Der Körper `r` mit Netz: aus dem Vorausrechnen, wenn er noch zum Dokument passt, sonst aus
/// `make`. Während des Vorausrechnens hebt er sich dafür auf.
pub(crate) fn body<E>(
    doc: &Document,
    r: BodyRef,
    make: impl FnOnce() -> Result<Body, E>,
) -> Result<Body, E> {
    let key = (r, doc.result_version(r.feature));
    let ready = STORE.with(|s| match &*s.borrow() {
        Store::Replay(all) if ahead::all_taken_over() => all.bodies.get(&key).cloned(),
        _ => None,
    });
    if let Some(body) = ready {
        return Ok(body);
    }
    let body = make()?;
    STORE.with(|s| {
        if let Store::Record(all) = &mut *s.borrow_mut() {
            all.bodies.insert(key, body.clone());
        }
    });
    Ok(body)
}

/// Der im Voraus gebaute Netz-Körper `r`, wenn er aus genau `origin` gebaut ist.
pub(crate) fn mesh_body(r: BodyRef, origin: &MeshOrigin) -> Option<Body> {
    STORE.with(|s| match &mut *s.borrow_mut() {
        Store::Replay(all) => all
            .meshes
            .get(&r)
            .is_some_and(|b| b.mesh_origin.as_ref().is_some_and(|o| o.same(origin)))
            .then(|| all.meshes.remove(&r))?,
        _ => None,
    })
}

/// Hebt einen neu gebauten Netz-Körper beim Vorausrechnen auf.
pub(crate) fn keep_mesh_body(body: &Body) {
    STORE.with(|s| {
        if let Store::Record(all) = &mut *s.borrow_mut() {
            all.meshes.insert(body.source, body.clone());
        }
    });
}

/// Die Gewindelinien des neu gerechneten Dokuments: Das Vorausrechnen füllt `cache` und hebt den
/// Eintrag auf (Gewinde bohren dafür nach, das dauert an modellierten Gängen Sekunden); danach
/// bekommt ihn der richtige Tab. Er gilt nur, wenn er genau zu dessen Stand passt.
pub(crate) fn threads(doc: &Document, cache: &ThreadCache) {
    let recording = STORE.with(|s| matches!(&*s.borrow(), Store::Record(_)));
    let entry = recording.then(|| cache.computed_entry(doc));
    STORE.with(|s| match &mut *s.borrow_mut() {
        Store::Record(all) => all.threads = entry,
        Store::Replay(all) if ahead::all_taken_over() => {
            if let Some(entry) = &all.threads {
                cache.adopt(entry.clone());
            }
        }
        _ => {}
    });
}

/// Was ein Befehl im Voraus gerechnet hat.
pub struct Done {
    ahead: Ahead,
    extras: Extras,
}

impl Done {
    /// Rechnet `command` im Voraus; `None`: abgebrochen.
    pub fn of(cancel: &Arc<AtomicBool>, command: impl FnOnce()) -> Option<Done> {
        STORE.with(|s| s.replace(Store::Record(Extras::default())));
        let _reset = Reset;
        let ((), ahead) = ahead::record(cancel, command)?;
        match STORE.with(RefCell::take) {
            Store::Record(extras) => Some(Done { ahead, extras }),
            _ => None,
        }
    }

    /// Führt den Befehl am richtigen Tab aus; seine Rechnungen übernehmen das Ergebnis.
    pub fn replay<R>(self, command: impl FnOnce() -> R) -> R {
        STORE.with(|s| s.replace(Store::Replay(self.extras)));
        let _reset = Reset;
        ahead::replay(self.ahead, command)
    }
}

type Command = Box<dyn FnOnce(&mut AppState)>;
type WindowCommand = Box<dyn FnOnce(&mut AppState, &mut Option<Msg>) -> bool>;

/// Das Fenster, dem eine Rechnung gehört; nur dieses holt sie ab ([`window_done_as`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Owner {
    /// Das Fenster des laufenden Befehls; davon ist höchstens eins offen.
    Command,
    /// Das Fenster „Parameter“, das neben einem Befehl offen sein kann.
    Parameters,
}

/// Wer den Befehl zu Ende bringt.
enum Then {
    /// Ein Befehlsfenster ([`in_window`]); `seen`: Es hat in diesem Bild nachgesehen.
    Window {
        command: WindowCommand,
        owner: Owner,
        seen: bool,
    },
    /// Ein Befehl ohne Fenster ([`run`]).
    Command(Command),
    /// Rückgängig (`undo`) oder Wiederholen ([`jump`]).
    History { undo: bool },
}

thread_local! {
    static HOLD: RefCell<Option<Arc<AtomicBool>>> = const { RefCell::new(None) };
}

/// Hält Befehle, die dieser Thread startet, an ihrem Anfang fest, solange `hold` gesetzt ist (nur
/// für Prüfungen: So dauert eine Rechnung unabhängig vom Rechner lange).
#[doc(hidden)]
pub fn hold_for_tests(hold: Option<Arc<AtomicBool>>) {
    HOLD.with(|h| h.replace(hold));
}

/// Wartet, solange [`hold_for_tests`] den Befehl festhält.
pub(crate) fn held() -> impl FnOnce(&AtomicBool) + Send + 'static {
    let hold = HOLD.with(|h| h.borrow().clone());
    move |cancel| {
        while hold.as_ref().is_some_and(|h| h.load(Ordering::Relaxed))
            && !cancel.load(Ordering::Relaxed)
        {
            std::thread::sleep(Duration::from_millis(1));
        }
    }
}

/// Setzt das Flag, wenn der Befehl wegfällt (Tab oder Fenster geschlossen).
pub(crate) struct Stop(pub(crate) Arc<AtomicBool>);

impl Drop for Stop {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

/// Ein Befehl, der im Hintergrund rechnet.
pub struct Run {
    job: Job<Option<Done>>,
    stop: Stop,
    /// Modellstand des Dokuments beim Start.
    model: u64,
    then: Then,
}

/// Was aus einem Befehl geworden ist.
enum End {
    Ready(Done),
    Cancelled,
    /// Mit Meldung: Das Modell hat sich geändert, oder die Rechnung endete ohne Ergebnis.
    Failed(String),
}

/// Startet `ahead` auf einer Kopie des Tabs; `then` bringt den Befehl danach zu Ende.
fn start(state: &mut AppState, ahead: impl FnOnce(&mut AppState) + Send + 'static, then: Then) {
    let cancel = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&cancel);
    let (copy, wait) = (state.rehearsal(), held());
    state.background = Some(Run {
        job: Job::spawn(move |_| {
            wait(&flag);
            Done::of(&flag, || ahead(&mut copy.into_state()))
        }),
        stop: Stop(cancel),
        model: state.document.model_edit_count(),
        then,
    });
}

/// Sieht nach dem laufenden Befehl und nimmt ihn heraus, wenn er zu Ende ist.
fn ended(state: &mut AppState, wait: Duration) -> Option<(End, Then)> {
    let run = state.background.as_ref()?;
    let end = if run.stop.0.load(Ordering::Relaxed) {
        End::Cancelled
    } else if run.model != state.document.model_edit_count() {
        End::Failed(tr!("background-changed"))
    } else {
        match run.job.wait_for(wait) {
            Poll::Pending => return None,
            Poll::Ready(Some(done)) => End::Ready(done),
            Poll::Ready(None) => End::Cancelled,
            Poll::Lost => End::Failed(tr!("background-lost")),
        }
    };
    state.background.take().map(|run| (end, run.then))
}

/// Führt den Befehl eines Fensters aus: im Hintergrund, wenn das Programm es eingeschaltet hat
/// ([`AppState::background_on`]) und er länger dauert. `true`: ausgeführt, das Fenster schließt.
/// Sonst steht der Grund in `error`, oder er rechnet noch ([`running`]) und das Fenster fragt
/// jedes Bild mit [`window_done`] nach.
pub fn in_window(
    state: &mut AppState,
    error: &mut Option<Msg>,
    command: impl FnOnce(&mut AppState, &mut Option<Msg>) -> bool + Clone + Send + 'static,
) -> bool {
    in_window_as(Owner::Command, state, error, command)
}

/// Wie [`in_window`] für das Fenster `owner`.
pub(crate) fn in_window_as(
    owner: Owner,
    state: &mut AppState,
    error: &mut Option<Msg>,
    command: impl FnOnce(&mut AppState, &mut Option<Msg>) -> bool + Clone + Send + 'static,
) -> bool {
    if !state.background_on {
        return command(state, error);
    }
    if running(state) {
        return false;
    }
    let ahead = command.clone();
    let then = Then::Window {
        command: Box::new(command),
        owner,
        seen: true,
    };
    let ahead = move |st: &mut AppState| {
        ahead(st, &mut None);
    };
    start(state, ahead, then);
    *error = None;
    finish_window(owner, state, error, PATIENCE)
}

/// Fragt im Fenster nach seinem laufenden Befehl; `true`: ausgeführt, das Fenster schließt.
pub fn window_done(state: &mut AppState, error: &mut Option<Msg>) -> bool {
    window_done_as(Owner::Command, state, error)
}

/// Wie [`window_done`] für das Fenster `owner`.
pub(crate) fn window_done_as(owner: Owner, state: &mut AppState, error: &mut Option<Msg>) -> bool {
    finish_window(owner, state, error, Duration::ZERO)
}

fn finish_window(
    owner: Owner,
    state: &mut AppState,
    error: &mut Option<Msg>,
    wait: Duration,
) -> bool {
    match state.background.as_mut().map(|r| &mut r.then) {
        Some(Then::Window { seen, owner: o, .. }) if *o == owner => *seen = true,
        _ => return false,
    }
    match ended(state, wait) {
        Some((End::Ready(done), Then::Window { command, .. })) => {
            done.replay(|| command(state, error))
        }
        Some((End::Failed(why), _)) => {
            state.message = Some(why.clone());
            *error = Some(Msg::Raw(why));
            false
        }
        _ => false,
    }
}

/// Führt einen Befehl ohne Fenster aus, wie [`in_window`]. Läuft schon einer, geschieht nichts,
/// und die Statuszeile sagt es.
pub fn run(state: &mut AppState, command: impl FnOnce(&mut AppState) + Clone + Send + 'static) {
    if !state.background_on {
        return command(state);
    }
    if running(state) {
        state.message = Some(tr!("background-locked"));
        return;
    }
    start(state, command.clone(), Then::Command(Box::new(command)));
    finish_command(state, PATIENCE);
}

/// `true`, wenn sich das Dokument geändert haben kann.
fn finish_command(state: &mut AppState, wait: Duration) -> bool {
    if !matches!(
        state.background.as_ref().map(|r| &r.then),
        Some(Then::Command(_))
    ) {
        return false;
    }
    match ended(state, wait) {
        Some((End::Ready(done), Then::Command(command))) => {
            done.replay(|| command(state));
            true
        }
        Some((End::Failed(why), _)) => {
            state.message = Some(why);
            true
        }
        Some(_) => true,
        None => false,
    }
}

/// Rückgängig oder Wiederholen auf den Stand `target`: das Vorausgerechnete, wenn es gleich
/// fertig ist; sonst rechnet es weiter ([`serve`]).
pub(crate) fn jump(
    state: &mut AppState,
    undo: bool,
    target: planora_feature::Snapshot,
) -> Option<Done> {
    let ahead = move |st: &mut AppState| {
        let _ = st.restore_document(target);
    };
    start(state, ahead, Then::History { undo });
    match ended(state, PATIENCE) {
        Some((End::Ready(done), _)) => Some(done),
        _ => None,
    }
}

/// Rechnet in diesem Tab gerade ein Befehl?
pub fn running(state: &AppState) -> bool {
    state.background.is_some()
}

/// Bricht den laufenden Befehl ab.
pub fn cancel(state: &AppState) {
    if let Some(run) = &state.background {
        run.stop.0.store(true, Ordering::Relaxed);
    }
}

/// Einmal je Bild, nach den Fenstern: bringt Befehle ohne Fenster zu Ende. Fragt im Tab vorn
/// (`shown`) kein Fenster mehr nach seinem Befehl, ist es geschlossen, und er endet. Liefert einen fertigen Sprung im Verlauf (`true`: Rückgängig);
/// den führt der Tab aus.
pub fn serve(state: &mut AppState, shown: bool) -> Option<(bool, Done)> {
    match state.background.as_mut().map(|r| &mut r.then) {
        Some(Then::Window { seen, .. }) => {
            if shown && !std::mem::take(seen) {
                state.background = None;
            }
        }
        Some(Then::Command(_)) => {
            finish_command(state, Duration::ZERO);
        }
        Some(Then::History { undo }) => {
            let undo = *undo;
            match ended(state, Duration::ZERO) {
                Some((End::Ready(done), _)) => return Some((undo, done)),
                Some((End::Failed(why), _)) => state.message = Some(why),
                _ => {}
            }
        }
        None => {}
    }
    None
}

/// `text` mit „Abbrechen“ unten im Hauptfenster, auch über offenen Fenstern (etwa „Projekte“).
/// Sperrt nichts.
pub(crate) fn banner(ctx: &egui::Context, text: &str, cancel: impl FnOnce()) {
    egui::Area::new(egui::Id::unique("planora_background"))
        .order(egui::Order::Tooltip)
        .anchor(egui::Align2::CENTER_BOTTOM, [0.0, -96.0])
        .show(ctx, |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(text);
                    if ui.button(tr!("common-cancel")).clicked() {
                        cancel();
                    }
                });
            });
        });
    ctx.request_repaint_after(Duration::from_millis(50));
}
