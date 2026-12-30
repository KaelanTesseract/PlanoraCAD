//! Vorschau der Extrusion im Fenster „Extrudieren“ (TP 5a, Task 9, Spec §7) und, mit denselben
//! Mitteln, der Drehung im Fenster „Drehen“ (TP 5b, Task 9, [`PreviewSpec`]): Ein Hintergrundauftrag
//! ([`crate::jobs::Job`]) rechnet die Eingaben ([`ExtrudeSpec`]) auf einer Kopie des Dokuments und
//! liefert das Werkzeug als Netze; die Ansicht zeigt sie halbdurchsichtig über dem Modell
//! ([`ExtrudePreview::overlay`], wie die Interferenz): Verbinden und Neuer Körper in
//! Körperfarbe, Ausschneiden rot; dazu bei Verbinden, Ausschneiden und Schnittmenge das
//! verrechnete Ergebnis (die Körper nach der Operation), während die beteiligten Körper
//! ausgeblendet sind ([`ExtrudePreview::hides`]). Höchstens ein Auftrag läuft zugleich: Neue
//! Eingaben brechen ihn ab und überschreiben nur den nächsten Wunsch, der startet, sobald der
//! alte beendet ist (beim Ziehen erst nach einer kurzen Ruhe). Dauert das länger als
//! [`DRAFT_AFTER`], steht bis zum Ergebnis das Werkzeug allein da ([`ExtrudePreview::drafted`]),
//! nicht der Stand zu alten Eingaben. Lässt sich die Extrusion nicht
//! rechnen, steht dieselbe Meldung wie beim Übernehmen im Fenster ([`ExtrudePreview::error`]).
//! Das Fenster „Bohrung“ (TP 11) nutzt dieselbe Vorschau: Werkzeug sind dort die Bohrkörper, dazu
//! kommen die Linien der kosmetischen Gewinde.

use crate::background::Stop;
use crate::face_edit_step::{FaceStep, face_step_on_copy};
use crate::hole_state::{HoleBodies, HoleRun, HoleSpec, hole_run};
use crate::jobs::{Job, Poll};
use crate::shell_step::{ShellStep, shell_on_copy};
use crate::state::{
    AppState, CHORD_TOLERANCE, ExtrudeSpec, RevolveSpec, extrude_on_copy, revolve_on_copy,
};
use crate::thread_strokes::{ThreadLine, thread_lines};
use planora_exchange::Progress;
use planora_feature::pattern::construct::{ConstructionGeom, ConstructionRef};
use planora_feature::{
    BodyOp, BodyRef, Document, FeatureId, FeatureKind, Participants, ShellTarget, resolve_face,
};
use planora_kernel::boolean::with_cancel;
use planora_kernel::face_ops::tangent_faces;
use planora_kernel::{Edge, Face, FaceTag, Id, Solid};
use planora_math::{DMat4, DVec3, Tolerance};
use planora_mesh::{FaceRange, Mesh, TessellationOptions, closest_on_triangle, tessellate};
use planora_render::{
    OverlayDraw, Palette, overlay_edges, overlay_edges_by, overlay_parts, overlay_triangles,
};
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

/// Deckkraft der Flächen des Werkzeugs.
const FACE_ALPHA: f32 = 0.45;
/// Deckkraft der Flächen des Ergebnisses.
const RESULT_ALPHA: f32 = 0.35;
/// Rot des Werkzeugs beim Ausschneiden.
const CUT_RGB: [f32; 3] = [0.90, 0.22, 0.20];
/// Farben der Stücke eines geteilten Körpers, der Reihe nach.
const PIECE_RGB: [[f32; 3]; 4] = [
    [0.25, 0.55, 0.85],
    [0.90, 0.60, 0.20],
    [0.35, 0.70, 0.40],
    [0.65, 0.45, 0.80],
];
/// Ruhe nach der letzten Eingabe, ehe beim Ziehen ein Auftrag startet.
pub const QUIET: Duration = Duration::from_millis(120);
/// So lange darf das Bild den Stand zu alten Eingaben zeigen; danach zeigt es das Werkzeug allein.
/// Kürzere Rechnungen wechseln ohne Zwischenbild.
pub const DRAFT_AFTER: Duration = Duration::from_millis(100);
/// So lange wartet das Bild auf das Werkzeug allein.
const DRAFT_PATIENCE: Duration = Duration::from_millis(30);

/// Was ein Auftrag liefert: Netze des Werkzeugs und des Ergebnisses, dazu die Körper, die
/// solange nicht gezeichnet werden.
#[derive(Clone, Debug, Default)]
pub struct Shown {
    pub tool: Vec<Mesh>,
    /// Die Körper nach der Operation (leer bei „Neuer Körper“: dort ist das Werkzeug das Ergebnis).
    pub result: Vec<Mesh>,
    /// Beteiligte Körper bzw. beim Bearbeiten das alte Ergebnis der Extrusion.
    pub hidden: Vec<BodyRef>,
    /// Die Gewinde aller Körper, wie sie nach dem Übernehmen stehen; nur bei Bohrung und Gewinde.
    /// `None`: Die Linien des Dokuments bleiben, auch an ersetzten Körpern.
    pub threads: Option<PreviewThreads>,
    /// In der Auswahlfarbe: gewählte Flächen, die das Ergebnis nicht mehr hat (Schale), oder die
    /// geänderten Flächen am Ergebnis; `result` lässt sie dann aus.
    pub marks: Vec<Mesh>,
    /// Das Ergebnis sind Stücke eines geteilten Körpers: jedes in seiner Farbe, wie in Fusion.
    pub pieces: bool,
    /// Die geänderten Flächen in `marks` sind zu teilende Flächen: blau wie im Fenster (T-A20).
    pub split_faces: bool,
    /// Die neuen Trennkanten von „Fläche teilen“, je Netz in `result` seine Kanten: Sie liegen
    /// genau auf dem Werkzeug und bekommen dessen Farbe.
    pub split_edges: Vec<Vec<Id<Edge>>>,
    /// Je Netz in `result` seine Dreiecke (Eckenlisten), getrennt nach denen auf dem Werkzeug
    /// (Lochwand) und den übrigen; leer: alle zählen als übrige.
    pub walls: Vec<[Vec<u32>; 2]>,
    /// Warnung des gerechneten Schritts ([`planora_feature::Feature::warning`]).
    pub warning: Option<String>,
    /// Die Ebenen, Achsen oder Punkte, die „Anordnung“ oder „Spiegeln“ anlegen würde.
    pub copies: Vec<ShownCopy>,
}

/// Eine Kopie von Konstruktionsgeometrie in der Vorschau.
#[derive(Clone, Debug)]
pub struct ShownCopy {
    pub source: ConstructionRef,
    /// Bringt das Vorbild an die Stelle der Kopie.
    pub motion: DMat4,
    pub geom: ConstructionGeom,
}

/// Gewindelinien der Vorschau „Bohrung“, „Gewinde“, „Anordnung“ oder „Spiegeln“. Es sind alle des Dokuments, weil sie sich
/// eine Grenze teilen ([`crate::thread_strokes::thread_lines`]).
#[derive(Clone, Debug)]
pub struct PreviewThreads {
    /// Die gerechnete Bohrung bzw. das Gewinde: Ihre Körper zeigt die Vorschau selbst.
    pub feature: FeatureId,
    pub lines: Vec<ThreadLine>,
}

/// Ergebnis eines Auftrags oder die Meldung des Scheiterns.
pub type Outcome = Result<Shown, String>;

/// Was ein Auftrag abliefert.
struct Done {
    outcome: Outcome,
    /// Bei der Bohrung die getroffenen Körper, auch wenn sie selbst scheitert.
    touched: Option<Vec<BodyRef>>,
}

impl From<Outcome> for Done {
    fn from(outcome: Outcome) -> Done {
        Done {
            outcome,
            touched: None,
        }
    }
}

/// Wozu die getroffenen Körper einer Bohrung gehören: Bohrung mit automatischer Körperwahl,
/// Bearbeitung und Stand des Modells.
#[derive(Clone, Debug, PartialEq)]
struct TouchKey {
    kind: FeatureKind,
    editing: Option<FeatureId>,
    model: u64,
}

impl TouchKey {
    fn of(key: &PreviewKey) -> Option<TouchKey> {
        let PreviewSpec::Hole { spec, .. } = &key.spec else {
            return None;
        };
        Some(TouchKey {
            kind: spec.kind(),
            editing: key.editing,
            model: key.model,
        })
    }
}

/// Die Eingaben, für die die Vorschau gerechnet wird: Extrusion, Drehung, Bohrung, Schale
/// oder geänderte Flächen.
#[derive(Clone, Debug, PartialEq)]
pub enum PreviewSpec {
    Extrude(ExtrudeSpec),
    Revolve(RevolveSpec),
    Hole {
        /// Mit automatischer Körperwahl; die Beteiligten ergibt erst der Auftrag aus `bodies`.
        spec: HoleSpec,
        bodies: Box<HoleBodies>,
    },
    Shell(ShellStep),
    Faces(FaceStep),
}

impl From<ExtrudeSpec> for PreviewSpec {
    fn from(spec: ExtrudeSpec) -> PreviewSpec {
        PreviewSpec::Extrude(spec)
    }
}

impl From<RevolveSpec> for PreviewSpec {
    fn from(spec: RevolveSpec) -> PreviewSpec {
        PreviewSpec::Revolve(spec)
    }
}

impl From<ShellStep> for PreviewSpec {
    fn from(step: ShellStep) -> PreviewSpec {
        PreviewSpec::Shell(step)
    }
}

impl From<FaceStep> for PreviewSpec {
    fn from(step: FaceStep) -> PreviewSpec {
        PreviewSpec::Faces(step)
    }
}

impl PreviewSpec {
    /// Die Operation der Eingaben (Farbe und Auswahl der Netze).
    pub fn op(&self) -> BodyOp {
        match self {
            PreviewSpec::Extrude(s) => s.options.op,
            PreviewSpec::Revolve(s) => s.options.op,
            PreviewSpec::Hole { .. } => BodyOp::Cut,
            // Das Ergebnis erscheint in der Körperfarbe.
            PreviewSpec::Shell(_) | PreviewSpec::Faces(_) => BodyOp::Join,
        }
    }

    /// Die Eingaben der Extrusion, wenn es eine ist.
    pub fn as_extrude(&self) -> Option<&ExtrudeSpec> {
        match self {
            PreviewSpec::Extrude(s) => Some(s),
            _ => None,
        }
    }

    /// Die Eingaben der Drehung, wenn es eine ist.
    pub fn as_revolve(&self) -> Option<&RevolveSpec> {
        match self {
            PreviewSpec::Revolve(s) => Some(s),
            _ => None,
        }
    }

    /// Der Schritt zu Eingaben mit Werkzeug; `None` bei Schale und Flächen.
    fn step_kind(&self) -> Option<FeatureKind> {
        match self {
            PreviewSpec::Extrude(s) => Some(s.kind()),
            PreviewSpec::Revolve(s) => Some(s.kind()),
            PreviewSpec::Hole { spec, .. } => Some(spec.kind()),
            PreviewSpec::Shell(_) | PreviewSpec::Faces(_) => None,
        }
    }

    /// Dieselben Eingaben als „Neuer Körper“ ohne Vorgaben: das Werkzeug allein.
    fn tool_only(&self) -> PreviewSpec {
        let mut alone = self.clone();
        match &mut alone {
            PreviewSpec::Extrude(s) => {
                s.options.op = BodyOp::NewBody;
                s.options.participants = Participants::default();
            }
            PreviewSpec::Revolve(s) => {
                s.options.op = BodyOp::NewBody;
                s.options.participants = Participants::default();
            }
            // Die Bohrkörper kommen aus der berechneten Bohrung ([`tool_meshes`]).
            PreviewSpec::Hole { .. } => {}
            // Schale und Flächen haben kein Werkzeug (`compute` fragt nicht danach).
            PreviewSpec::Shell(_) | PreviewSpec::Faces(_) => {}
        }
        alone
    }

    /// Rechnet die Eingaben auf einer Kopie des Dokuments (wie das Übernehmen).
    fn on_copy(
        &self,
        doc: &Document,
        tol: f64,
        editing: Option<FeatureId>,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<(Document, FeatureId), String> {
        match self {
            PreviewSpec::Extrude(s) => extrude_on_copy(doc, tol, s, editing, cancelled),
            PreviewSpec::Revolve(s) => revolve_on_copy(doc, tol, s, editing, cancelled),
            PreviewSpec::Hole { spec, bodies } => {
                hole_run(doc, spec, bodies, editing, None, cancelled).result
            }
            PreviewSpec::Shell(s) => shell_on_copy(doc, s, editing, cancelled),
            PreviewSpec::Faces(s) => face_step_on_copy(doc, s, editing, cancelled),
        }
    }
}

/// Woran sich ein Wunsch erkennen lässt: gleiche Eingaben am gleichen Modellstand brauchen
/// keinen neuen Auftrag.
#[derive(Clone, Debug, PartialEq)]
pub struct PreviewKey {
    pub spec: PreviewSpec,
    pub editing: Option<FeatureId>,
    /// Stand des Modells ([`Document::model_edit_count`]).
    pub model: u64,
}

/// Der nächste Wunsch, noch nicht gestartet.
struct Wish {
    key: PreviewKey,
    at: Instant,
}

/// Das Werkzeug allein zu Eingaben, deren Ergebnis noch rechnet.
struct Draft {
    key: PreviewKey,
    /// `None`: fertig, das Bild zeigt es.
    job: Option<Job<Vec<Mesh>>>,
}

/// Die Vorschau samt laufendem Auftrag.
#[derive(Default)]
pub struct ExtrudePreview {
    /// Der neueste Wunsch (laufend, wartend oder fertig).
    key: Option<PreviewKey>,
    wanted: Option<Wish>,
    run: Option<Job<Done>>,
    /// Ein abgebrochener Auftrag, dessen Thread noch ausläuft: bis dahin startet kein neuer.
    retiring: Option<Job<Done>>,
    shown: Shown,
    /// Operation der gezeigten Netze (Farbe).
    op: Option<BodyOp>,
    /// Operation des laufenden Auftrags (gilt für die Netze erst mit seinem Ergebnis).
    run_op: Option<BodyOp>,
    error: Option<String>,
    /// Der letzte Auftrag endete ohne Ergebnis ([`Poll::Lost`]).
    lost: bool,
    /// Die zuletzt gerechneten getroffenen Körper einer Bohrung.
    touched: Option<(TouchKey, Vec<BodyRef>)>,
    started: usize,
    /// Bricht auch eine laufende Boolesche Operation des Auftrags ab.
    stop: Option<Stop>,
    /// Eingaben, deren berührte Körper noch nicht feststehen ([`ExtrudePreview::wait`]).
    waiting: Option<PreviewKey>,
    /// Das fertige Ergebnis zu `key`, solange `waiting` gilt.
    held: Option<Outcome>,
    /// Seit wann das Bild nicht zu den Eingaben passt.
    stale_since: Option<Instant>,
    /// Start des laufenden Auftrags.
    run_since: Option<Instant>,
    /// Der letzte Auftrag dauerte länger als [`DRAFT_AFTER`]: Der nächste zeigt das Werkzeug sofort.
    slow: bool,
    draft: Option<Draft>,
    /// `shown` ist nur das Werkzeug aus `draft` (oder leer, bis es fertig ist).
    drafted: bool,
}

impl ExtrudePreview {
    pub fn new() -> ExtrudePreview {
        ExtrudePreview::default()
    }

    /// Verlangt die Vorschau für `spec` (Extrusion oder Drehung; beim Bearbeiten von `editing`). Gleiche Eingaben am
    /// gleichen Modellstand tun nichts; neue brechen den laufenden Auftrag ab und werden der
    /// nächste Wunsch ([`ExtrudePreview::tick`] startet ihn). `true` bei einem neuen Wunsch.
    pub fn request(
        &mut self,
        state: &AppState,
        spec: impl Into<PreviewSpec>,
        editing: Option<FeatureId>,
    ) -> bool {
        let key = PreviewKey {
            spec: spec.into(),
            editing,
            model: state.document.model_edit_count(),
        };
        self.waiting = None;
        if self.key.as_ref() == Some(&key) {
            return false;
        }
        self.start(key);
        // Die alte Meldung gehört zu alten Eingaben.
        self.error = None;
        self.lost = false;
        true
    }

    /// Die Eingaben gelten, ihre berührten Körper stehen aber noch nicht fest. `guess` ist der
    /// vermutliche Schritt: Er rechnet schon, sein Ergebnis zeigt erst
    /// [`ExtrudePreview::request`] mit denselben Eingaben. Bis dahin bekommt das Bild das
    /// Werkzeug allein.
    pub(crate) fn wait(
        &mut self,
        state: &AppState,
        guess: impl Into<PreviewSpec>,
        editing: Option<FeatureId>,
    ) {
        let key = PreviewKey {
            spec: guess.into(),
            editing,
            model: state.document.model_edit_count(),
        };
        if self.waiting.as_ref() == Some(&key) {
            return;
        }
        self.waiting = Some(key.clone());
        self.error = None;
        if self.key.as_ref() != Some(&key) {
            self.start(key);
        }
    }

    fn start(&mut self, key: PreviewKey) {
        self.retire_run();
        self.held = None;
        self.mark_stale();
        self.key = Some(key.clone());
        self.wanted = Some(Wish {
            key,
            at: Instant::now(),
        });
    }

    fn mark_stale(&mut self) {
        self.stale_since.get_or_insert_with(Instant::now);
    }

    /// Zeigt das Bild statt des Ergebnisses nur das Werkzeug, weil noch gerechnet wird? Dann sagt
    /// es auch das Fenster.
    pub fn drafted(&self) -> bool {
        self.drafted
    }

    /// Was die Vorschau zu genau diesen Eingaben am jetzigen Modellstand weiß; `None`, solange
    /// sie dafür nicht fertig gerechnet hat (auch, wenn der Auftrag ohne Ergebnis endete).
    pub fn verdict(
        &self,
        state: &AppState,
        spec: &PreviewSpec,
        editing: Option<FeatureId>,
    ) -> Option<Result<(), String>> {
        let key = self.key.as_ref().filter(|_| !self.busy() && !self.lost)?;
        let model = state.document.model_edit_count();
        (key.spec == *spec && key.editing == editing && key.model == model)
            .then(|| self.error.clone().map_or(Ok(()), Err))
    }

    /// Steht das Ergebnis zu genau diesen Eingaben noch aus?
    pub(crate) fn awaits(
        &self,
        state: &AppState,
        spec: &PreviewSpec,
        editing: Option<FeatureId>,
    ) -> bool {
        self.busy()
            || self.key.as_ref().is_none_or(|k| {
                k.spec != *spec
                    || k.editing != editing
                    || k.model != state.document.model_edit_count()
            })
    }

    /// Die Gewinde, die statt derer des Dokuments gelten ([`Shown::threads`]).
    pub fn threads(&self) -> Option<&PreviewThreads> {
        self.shown.threads.as_ref()
    }

    /// Die Körper, die die Bohrung `spec` (mit automatischer Körperwahl) am jetzigen Modellstand
    /// trifft; `None`, solange der Hintergrund das nicht gerechnet hat.
    pub fn touched(
        &self,
        state: &AppState,
        spec: &HoleSpec,
        editing: Option<FeatureId>,
    ) -> Option<&[BodyRef]> {
        let (key, list) = self.touched.as_ref()?;
        (key.model == state.document.model_edit_count()
            && key.editing == editing
            && key.kind == spec.kind())
        .then_some(list)
    }

    /// Bricht den laufenden Auftrag ab; sein Thread läuft aus, bevor ein neuer startet.
    fn retire_run(&mut self) {
        self.stop = None;
        if let Some(job) = self.run.take() {
            job.cancel();
            // Ein noch auslaufender älterer Auftrag fällt hier weg (auch er ist abgebrochen).
            self.retiring = Some(job);
        }
    }

    /// Wie [`ExtrudePreview::request`], aber mit eigener Rechnung `work`, die sofort läuft (für
    /// Tests des Abbrechens). Der bisherige Auftrag wird abgebrochen.
    pub fn request_with(
        &mut self,
        key: PreviewKey,
        op: BodyOp,
        work: impl FnOnce(&Progress) -> Outcome + Send + 'static,
    ) {
        self.retire_run();
        self.mark_stale();
        self.waiting = None;
        self.held = None;
        self.wanted = None;
        self.key = Some(key);
        self.run_since = Some(Instant::now());
        self.run_op = Some(op);
        self.started += 1;
        self.run = Some(Job::spawn(|progress: &Progress| Done::from(work(progress))));
    }

    /// Keine Vorschau (die Eingaben ergeben keine Extrusion): Auftrag, Wunsch, Netze und
    /// Meldung fallen weg.
    pub fn clear(&mut self) {
        self.retire_run();
        self.settled();
        self.waiting = None;
        self.held = None;
        self.wanted = None;
        self.key = None;
        self.shown = Shown::default();
        self.run_op = None;
        self.op = None;
        self.error = None;
    }

    /// Das Bild passt wieder zu den Eingaben.
    fn settled(&mut self) {
        self.stale_since = None;
        self.draft = None;
        self.drafted = false;
    }

    /// Ersetzt den Stand zu alten Eingaben durch das Werkzeug allein, sobald er zu lange steht.
    /// `true`, wenn sich die Anzeige geändert hat.
    fn tick_draft(&mut self, state: &AppState) -> bool {
        let running = self.run.is_some() || self.retiring.is_some();
        let since = match running {
            true => self.run_since,
            false => self.stale_since.filter(|_| self.waiting.is_some()),
        };
        let long = since.is_some_and(|t| t.elapsed() >= DRAFT_AFTER);
        // Beim Ziehen an einem schnellen Modell bleibt das Ergebnis bis zur nächsten Ruhe stehen.
        if self.stale_since.is_none() || !(self.slow || long) {
            return false;
        }
        let Some(key) = self.waiting.as_ref().or(self.key.as_ref()) else {
            return false;
        };
        let Some(kind) = key.spec.tool_only().step_kind() else {
            return false;
        };
        let mut wait = Duration::ZERO;
        if self.draft.as_ref().is_none_or(|d| d.key != *key) {
            let (doc, editing) = (state.document.clone(), key.editing);
            let job = Job::spawn(move |progress: &Progress| {
                let tools = planora_feature::step_tools(&doc, &kind, editing);
                let tools = tools.unwrap_or_default();
                let live = tools.iter().take_while(|_| !progress.is_cancelled());
                live.filter_map(|t| mesh_of(t).ok()).collect()
            });
            self.draft = Some(Draft {
                key: key.clone(),
                job: Some(job),
            });
            wait = DRAFT_PATIENCE;
        }
        let Some(draft) = self.draft.as_mut() else {
            return false;
        };
        let Some(job) = &draft.job else {
            return false;
        };
        let tool = match job.wait_for(wait) {
            // Der alte Stand geht auch, ehe das Werkzeug da ist.
            Poll::Pending if self.drafted => return false,
            Poll::Pending => Vec::new(),
            Poll::Lost => {
                draft.job = None;
                Vec::new()
            }
            Poll::Ready(tool) => {
                draft.job = None;
                tool
            }
        };
        let op = draft.key.spec.op();
        // Beim Bearbeiten eines neuen Körpers ist er selbst der alte Stand.
        let own = draft.key.editing.filter(|_| op == BodyOp::NewBody);
        self.shown = Shown {
            tool,
            hidden: own.map_or_else(Vec::new, |id| bodies_of(&state.document, id)),
            ..Shown::default()
        };
        self.op = Some(op);
        self.drafted = true;
        true
    }

    /// Einmal je Bild: holt ein fertiges Ergebnis ab und startet den nächsten Wunsch, wenn
    /// kein Auftrag mehr läuft (beim Ziehen erst nach [`QUIET`] ohne neue Eingabe). `true`, wenn
    /// sich die Anzeige geändert hat.
    pub fn tick(&mut self, state: &AppState, dragging: bool) -> bool {
        if let Some(j) = &self.retiring
            && !matches!(j.poll(), Poll::Pending)
        {
            self.retiring = None;
        }
        let mut changed = false;
        if let Some(job) = &self.run {
            match job.poll() {
                Poll::Pending => {}
                Poll::Lost => {
                    self.run = None;
                    self.lost = true;
                    self.settled();
                }
                Poll::Ready(done) => {
                    self.run = None;
                    self.lost = false;
                    self.slow = self.run_since.is_some_and(|t| t.elapsed() >= DRAFT_AFTER);
                    // Der laufende Auftrag gehört immer zu `key` (ein neuer Wunsch bricht ihn ab).
                    let key = self.key.as_ref().and_then(TouchKey::of);
                    if let Some(found) = key.zip(done.touched) {
                        self.touched = Some(found);
                    }
                    self.held = Some(done.outcome);
                }
            }
        }
        if self.waiting.is_none()
            && let Some(outcome) = self.held.take()
        {
            changed = true;
            self.settled();
            match outcome {
                Ok(shown) => {
                    self.shown = shown;
                    self.op = self.run_op;
                    self.error = None;
                }
                Err(e) => {
                    self.shown = Shown::default();
                    self.error = Some(e);
                }
            }
        }
        if self.run.is_none()
            && self.retiring.is_none()
            && self
                .wanted
                .as_ref()
                .is_some_and(|w| !dragging || w.at.elapsed() >= QUIET)
            && let Some(w) = self.wanted.take()
        {
            let doc = state.document.clone();
            let tol = state.kernel.tolerance.linear;
            let (spec, editing) = (w.key.spec.clone(), w.key.editing);
            let known = self.touched.as_ref();
            let known = known.filter(|(k, _)| TouchKey::of(&w.key).as_ref() == Some(k));
            let known = known.map(|(_, list)| list.clone());
            self.run_op = Some(spec.op());
            self.run_since = Some(Instant::now());
            self.started += 1;
            let flag = Arc::new(AtomicBool::new(false));
            self.stop = Some(Stop(Arc::clone(&flag)));
            self.run = Some(Job::spawn(move |progress| {
                with_cancel(&flag, || {
                    compute(&doc, tol, &spec, editing, known, progress)
                })
            }));
        }
        self.tick_draft(state) || changed
    }

    /// Wartet, bis alles gerechnet ist (Tests und Abläufe ohne Fenster).
    pub fn settle(&mut self, state: &AppState) {
        let start = Instant::now();
        loop {
            self.tick(state, false);
            if !self.computing() || start.elapsed() > Duration::from_secs(60) {
                break;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    /// Läuft oder wartet noch etwas?
    pub fn busy(&self) -> bool {
        self.computing() || self.waiting.is_some() || self.held.is_some()
    }

    fn computing(&self) -> bool {
        self.run.is_some() || self.retiring.is_some() || self.wanted.is_some()
    }

    /// Wie viele Auftragsthreads leben (laufend oder auslaufend); höchstens einer.
    pub fn live_jobs(&self) -> usize {
        usize::from(self.run.is_some()) + usize::from(self.retiring.is_some())
    }

    /// Wie viele Aufträge seit dem Anlegen gestartet wurden.
    pub fn started(&self) -> usize {
        self.started
    }

    /// Die Meldung, wenn sich die Extrusion nicht rechnen ließ (wie beim Übernehmen).
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// Was am Ergebnis fehlt, obwohl der Schritt gelingt (etwa eine unvollständige Bohrung); derselbe
    /// Text steht danach am Schritt.
    pub fn warning(&self) -> Option<&str> {
        self.shown.warning.as_deref()
    }

    /// Anzahl der gezeigten Netze des Werkzeugs.
    pub fn mesh_count(&self) -> usize {
        self.shown.tool.len()
    }

    /// Die gezeigten Kopien von Konstruktionsgeometrie.
    pub fn copies(&self) -> &[ShownCopy] {
        &self.shown.copies
    }

    /// Die Netze des Werkzeugs.
    pub fn tool(&self) -> &[Mesh] {
        &self.shown.tool
    }

    /// Die Netze des Ergebnisses.
    pub fn result(&self) -> &[Mesh] {
        &self.shown.result
    }

    /// Die hervorgehobenen Netze: Flächen, die der Schritt öffnet (Schale) oder ändert
    /// (Fläche versetzen, Fläche ersetzen).
    pub fn marks(&self) -> &[Mesh] {
        &self.shown.marks
    }

    /// Anzahl der gezeigten Netze des Ergebnisses.
    pub fn result_count(&self) -> usize {
        self.shown.result.len()
    }

    /// Die Dreiecke des gezeigten Ergebnisses (für Tests).
    pub fn result_triangles(&self) -> usize {
        self.shown.result.iter().map(|m| m.indices.len() / 3).sum()
    }

    /// Die Körper, die bei gültiger Vorschau nicht gezeichnet werden.
    pub fn hidden(&self) -> &[BodyRef] {
        &self.shown.hidden
    }

    /// Wird der Körper `r` durch die Vorschau ersetzt (nicht zeichnen)?
    pub fn hides(&self, r: BodyRef) -> bool {
        self.error.is_none() && self.shown.hidden.contains(&r)
    }

    /// Die Eingaben des neuesten Wunsches.
    pub fn key(&self) -> Option<&PreviewKey> {
        self.key.as_ref()
    }

    /// Die durchscheinende Überlagerung für ein Auge bei `eye`: Werkzeug (Verbinden und Neuer
    /// Körper in Körperfarbe, Ausschneiden rot) und Ergebnis (Körperfarbe).
    pub fn overlay(&self, dark: bool, eye: DVec3) -> OverlayDraw {
        let mut out = OverlayDraw::default();
        if self.shown.tool.is_empty() && self.shown.result.is_empty() {
            return out;
        }
        let op = self.op.unwrap_or(BodyOp::NewBody);
        let tool = color_of(op, dark);
        let body = color_of(BodyOp::NewBody, dark);
        let mut faces: Vec<(&Mesh, [f32; 4])> = Vec::new();
        for m in &self.shown.tool {
            faces.push((m, [tool[0], tool[1], tool[2], FACE_ALPHA]));
        }
        for (i, m) in self.shown.result.iter().enumerate() {
            let rgb = match self.shown.pieces {
                true => PIECE_RGB[i % PIECE_RGB.len()],
                false => [body[0], body[1], body[2]],
            };
            faces.push((m, [rgb[0], rgb[1], rgb[2], RESULT_ALPHA]));
        }
        // Nach Dreiecken sortieren geht nur bei einer Farbe gut: Große Dreiecke liegen oft in der
        // falschen Reihenfolge, und die Mischung wechselte mitten auf einer Fläche. Stücke kommen
        // deshalb je am Stück, das hintere zuerst, und die Markierung zuletzt.
        if self.shown.pieces {
            let far = |m: &Mesh| (center(m) - eye).length_squared();
            faces.sort_by(|a, b| far(b.0).total_cmp(&far(a.0)));
            for piece in &faces {
                out.triangles
                    .extend(overlay_triangles(std::slice::from_ref(piece), eye));
            }
        } else {
            // Werkzeug und Lochwand liegen aufeinander, mit verschiedenen Dreiecken: Nach Abstand
            // sortiert läge mal das eine, mal das andere vorn (Streifen). Die Wand kommt zuerst,
            // das Werkzeug liegt also immer davor.
            let tools = self.shown.tool.len();
            let (mut walls, mut others) = (Vec::new(), Vec::new());
            for (i, (m, color)) in faces.iter().enumerate() {
                let split = i.checked_sub(tools).and_then(|i| self.shown.walls.get(i));
                match split {
                    Some([wall, other]) => {
                        walls.push((&m.positions[..], &wall[..], *color));
                        others.push((&m.positions[..], &other[..], *color));
                    }
                    None => others.push((&m.positions[..], &m.indices[..], *color)),
                }
            }
            out.triangles = overlay_parts(&walls, eye);
            out.triangles.extend(overlay_parts(&others, eye));
        }
        let picked = match self.shown.split_faces {
            true => crate::sketch_view::stroke_rgba(crate::theme::sketch_colors(dark).split_target),
            false => palette(dark).face_selected,
        };
        let picked = [picked[0], picked[1], picked[2], FACE_ALPHA];
        let marks: Vec<_> = self.shown.marks.iter().map(|m| (m, picked)).collect();
        out.triangles.extend(overlay_triangles(&marks, eye));
        for m in &self.shown.tool {
            out.lines.extend(overlay_edges(m, tool));
        }
        let cut =
            crate::sketch_view::stroke_rgba(crate::theme::sketch_colors(dark).split_tool_line);
        for (i, m) in self.shown.result.iter().enumerate() {
            let new = self.shown.split_edges.get(i);
            out.lines.extend(overlay_edges_by(m, |e| {
                let cuts = new.is_some_and(|new| new.contains(&e));
                if cuts { cut } else { body }
            }));
        }
        out
    }
}

fn indices_of<'a>(mesh: &'a Mesh, range: &FaceRange) -> &'a [u32] {
    let first = range.first_index as usize;
    &mesh.indices[first..first + range.index_count as usize]
}

/// Die Dreiecke von `result` auf Flächen, die auf einem der Werkzeuge `tools` liegen, und die
/// übrigen. Eine Fläche liegt darauf, wenn die Mitten einiger ihrer Dreiecke nicht weiter vom
/// Werkzeug weg sind, als beide Netze ungenau sind.
fn split_walls(result: &Mesh, tools: &[Mesh]) -> [Vec<u32>; 2] {
    const SAMPLES: usize = 5;
    let near = 2.0 * CHORD_TOLERANCE + 1e-6;
    let corners = |m: &Mesh, t: &[u32; 3]| t.map(|i| m.positions[i as usize]);
    let hulls: Vec<_> = tools.iter().map(|m| (m, hull(m))).collect();
    let on_tool = |p: DVec3| {
        let tool = |(m, (low, high)): &(&Mesh, (DVec3, DVec3))| {
            let far = p.cmplt(*low - near).any() || p.cmpgt(*high + near).any();
            !far && m.indices.as_chunks::<3>().0.iter().any(|t| {
                let [a, b, c] = corners(m, t);
                let (low, high) = (a.min(b).min(c) - near, a.max(b).max(c) + near);
                let close = p.cmpge(low).all() && p.cmple(high).all();
                close && closest_on_triangle(p, [a, b, c]).distance(p) <= near
            })
        };
        hulls.iter().any(tool)
    };
    let mut out = [Vec::new(), Vec::new()];
    for range in &result.face_ranges {
        let indices = indices_of(result, range);
        let all = indices.as_chunks::<3>().0;
        let step = all.len().div_ceil(SAMPLES).max(1);
        let wall = all.iter().step_by(step).all(|t| {
            let [a, b, c] = corners(result, t);
            on_tool((a + b + c) / 3.0)
        });
        out[usize::from(!wall)].extend_from_slice(indices);
    }
    out
}

/// Kleinste und größte Ecke des Netzes.
fn hull(mesh: &Mesh) -> (DVec3, DVec3) {
    let points = mesh.positions.iter();
    points.fold((DVec3::INFINITY, DVec3::NEG_INFINITY), |(l, h), p| {
        (l.min(*p), h.max(*p))
    })
}

/// Mitte des Quaders um das Netz.
fn center(mesh: &Mesh) -> DVec3 {
    let mut points = mesh.positions.iter();
    let Some(&first) = points.next() else {
        return DVec3::ZERO;
    };
    let (low, high) = points.fold((first, first), |(l, h), p| (l.min(*p), h.max(*p)));
    (low + high) / 2.0
}

fn palette(dark: bool) -> Palette {
    if dark {
        Palette::dark()
    } else {
        Palette::light()
    }
}

/// Farbe (RGBA, voll deckend) der Vorschau zur Operation.
pub fn color_of(op: BodyOp, dark: bool) -> [f32; 4] {
    match op {
        BodyOp::Cut => [CUT_RGB[0], CUT_RGB[1], CUT_RGB[2], 1.0],
        _ => {
            let c = palette(dark).face_base;
            [c[0], c[1], c[2], 1.0]
        }
    }
}

fn meshes_of(
    doc: &Document,
    id: FeatureId,
    progress: &Progress,
) -> Result<Option<Vec<Mesh>>, String> {
    meshes_of_bodies(doc, &bodies_of(doc, id), progress)
}

/// Die Ergebniskörper des Schritts `id`.
fn bodies_of(doc: &Document, id: FeatureId) -> Vec<BodyRef> {
    (0..)
        .map(|index| BodyRef { feature: id, index })
        .take_while(|r| doc.body(*r).is_some())
        .collect()
}

fn meshes_of_bodies(
    doc: &Document,
    bodies: &[BodyRef],
    progress: &Progress,
) -> Result<Option<Vec<Mesh>>, String> {
    let mut meshes = Vec::new();
    for body in bodies {
        if progress.is_cancelled() {
            return Ok(None);
        }
        let Some(solid) = doc.body(*body) else {
            continue;
        };
        meshes.push(mesh_of(solid)?);
    }
    Ok(Some(meshes))
}

fn mesh_of(solid: &Solid) -> Result<Mesh, String> {
    let options = TessellationOptions {
        chord_tolerance: CHORD_TOLERANCE,
    };
    tessellate(solid, &options)
        .map_err(|e| planora_i18n::tr!("state-tessellation-failed", error = e.to_string()))
}

/// Netze der Bohrkörper der Bohrung `id` in `doc`; `None` bei Abbruch.
fn tool_meshes(
    doc: &Document,
    id: FeatureId,
    progress: &Progress,
) -> Result<Option<Vec<Mesh>>, String> {
    let mut meshes = Vec::new();
    for solid in planora_feature::hole_tools(doc, id).map_err(|e| e.to_string())? {
        if progress.is_cancelled() {
            return Ok(None);
        }
        meshes.push(mesh_of(&solid)?);
    }
    Ok(Some(meshes))
}

/// Die Rechnung des Auftrags: erst die Extrusion bzw. Drehung mit ihrer Operation (scheitert sie, steht die
/// Meldung des Übernehmens im Ergebnis; das Ergebnis sind die Körper des Features), dann das
/// Werkzeug allein. Zwischen den Stufen wird der Abbruch geprüft; ein abgebrochener Auftrag
/// liefert leere Netze (sie werden nicht mehr abgeholt).
fn compute(
    doc: &Document,
    tol: f64,
    spec: &PreviewSpec,
    editing: Option<FeatureId>,
    known: Option<Vec<BodyRef>>,
    progress: &Progress,
) -> Done {
    let cancelled = || progress.is_cancelled();
    let run = match spec {
        PreviewSpec::Hole { spec, bodies } => {
            hole_run(doc, spec, bodies, editing, known, &cancelled)
        }
        _ => HoleRun {
            touched: None,
            result: spec.on_copy(doc, tol, editing, &cancelled),
        },
    };
    Done {
        outcome: shown_of(doc, tol, spec, editing, run.result, progress),
        touched: run.touched,
    }
}

/// Die Netze zu `real`, dem Dokument mit dem Feature (oder der Meldung).
fn shown_of(
    doc: &Document,
    tol: f64,
    spec: &PreviewSpec,
    editing: Option<FeatureId>,
    real: Result<(Document, FeatureId), String>,
    progress: &Progress,
) -> Outcome {
    let cancelled = || progress.is_cancelled();
    let gone = || Ok(Shown::default());
    if cancelled() {
        return gone();
    }
    let (real, id) = real?;
    let new_body = spec.op() == BodyOp::NewBody;
    let before: Vec<BodyRef> = doc.visible_bodies().iter().map(|v| v.body).collect();
    let after: Vec<BodyRef> = real.visible_bodies().iter().map(|v| v.body).collect();
    let mut hidden: Vec<BodyRef> = before
        .into_iter()
        .filter(|r| !after.contains(r) || editing == Some(r.feature))
        .collect();
    if let PreviewSpec::Shell(step) = spec {
        let Some(result) = meshes_of(&real, id, progress)? else {
            return gone();
        };
        return Ok(Shown {
            result,
            hidden,
            marks: opened_faces(doc, step),
            ..Shown::default()
        });
    }
    if let PreviewSpec::Faces(step) = spec {
        // Ein geänderter vorhandener Schritt kann viele Schritte zurückliegen: Es zählen die
        // Körper, die danach anders aussehen.
        let shown: Vec<BodyRef> = match step.existing {
            None => bodies_of(&real, id),
            Some(_) => {
                let version = |d: &Document, r: &BodyRef| d.result_version(r.feature);
                after
                    .into_iter()
                    .filter(|r| doc.body(*r).is_none() || version(doc, r) != version(&real, r))
                    .filter(|r| !crate::state::body_key_hidden(&real, &real.body_key(*r), true))
                    .collect()
            }
        };
        if step.existing.is_some() {
            hidden.extend(shown.iter().copied());
        }
        let Some(mut result) = meshes_of_bodies(&real, &shown, progress)? else {
            return gone();
        };
        let marks = split_changed(doc, &real, &shown, step, &mut result);
        let split_edges = match &step.kind {
            FeatureKind::SplitFace(s) => new_split_edges(doc, &real, &shown, s, &result),
            _ => Vec::new(),
        };
        // An den Kopien einer Anordnung oder Spiegelung liegen auch Gewinde.
        let threaded = matches!(
            step.kind,
            FeatureKind::Thread(_) | FeatureKind::Pattern(_) | FeatureKind::Mirror(_)
        );
        let threads = threaded.then(|| PreviewThreads {
            feature: id,
            lines: thread_lines(&real),
        });
        // Etwa ein Gewinde, das an der neuen Stelle keine Wand findet.
        let placed = matches!(step.kind, FeatureKind::Pattern(_) | FeatureKind::Mirror(_));
        let warning = real.feature(id).filter(|_| placed);
        return Ok(Shown {
            warning: warning.and_then(|f| f.warning()).map(str::to_string),
            result,
            hidden,
            marks,
            threads,
            pieces: matches!(
                step.kind,
                FeatureKind::SplitBody(_) | FeatureKind::SilhouetteSplit(_)
            ),
            split_faces: matches!(step.kind, FeatureKind::SplitFace(_)),
            split_edges,
            copies: copies_of(&real, id),
            ..Shown::default()
        });
    }
    let mut threads = None;
    let (result, tool) = if new_body {
        let Some(t) = meshes_of(&real, id, progress)? else {
            return gone();
        };
        (Vec::new(), t)
    } else {
        let Some(r) = meshes_of(&real, id, progress)? else {
            return gone();
        };
        let t = if matches!(spec, PreviewSpec::Hole { .. }) {
            threads = Some(PreviewThreads {
                feature: id,
                lines: thread_lines(&real),
            });
            tool_meshes(&real, id, progress)?
        } else {
            // Bei „Neuer Körper“ spielt die Liste keine Rolle; mit Vorgaben allein (auch bei
            // negativem Abstand) rechnet das Werkzeug wie eine Extrusion ohne Optionen.
            let tool = spec.tool_only().on_copy(doc, tol, editing, &cancelled);
            if cancelled() {
                return gone();
            }
            let (tool_doc, tool_id) = tool?;
            meshes_of(&tool_doc, tool_id, progress)?
        };
        let Some(t) = t else {
            return gone();
        };
        (r, t)
    };
    let warning = match spec {
        PreviewSpec::Hole { .. } => real.feature(id).and_then(|f| f.warning()),
        _ => None,
    };
    let walls = result.iter().map(|m| split_walls(m, &tool)).collect();
    Ok(Shown {
        walls,
        tool,
        result,
        hidden,
        threads,
        warning: warning.map(str::to_string),
        ..Shown::default()
    })
}

fn copies_of(doc: &Document, step: FeatureId) -> Vec<ShownCopy> {
    let copies = doc.construction_copies().filter(|c| c.id.owner() == step);
    let shown = copies.filter_map(|c| {
        let (source, motion) = doc.copy_origin(c.id)?;
        Some(ShownCopy {
            source: source.clone(),
            motion,
            geom: c.geom,
        })
    });
    shown.collect()
}

/// Je Ziel der Schale ein Netz seiner geöffneten Flächen (mit Tangentenkette alle der Kette).
/// Sie zeigen die Wahl, während der volle Körper der Vorschau weicht.
fn opened_faces(doc: &Document, step: &ShellStep) -> Vec<Mesh> {
    let options = TessellationOptions {
        chord_tolerance: CHORD_TOLERANCE,
    };
    let mut out = Vec::new();
    for t in &step.spec.targets {
        let Some(solid) = doc.body(t.body).filter(|_| !t.faces.is_empty()) else {
            continue;
        };
        let faces = opened_of(solid, t, step.spec.tangent_chain);
        let Ok(mut mesh) = tessellate(solid, &options) else {
            continue;
        };
        keep_faces(&mut mesh, |f| faces.contains(&f));
        out.push(mesh);
    }
    out
}

/// Lässt im Netz nur die Dreiecke der Flächen mit `keep`.
fn keep_faces(mesh: &mut Mesh, keep: impl Fn(Id<Face>) -> bool) {
    let ranges = std::mem::take(&mut mesh.face_ranges);
    let kept = ranges.iter().filter(|r| keep(r.face));
    mesh.indices = kept
        .flat_map(|r| {
            let first = r.first_index as usize;
            mesh.indices[first..first + r.index_count as usize].to_vec()
        })
        .collect();
}

/// Nimmt die geänderten Flächen aus den Netzen `result` des Schritts heraus und liefert sie für
/// sich. Sie sind an der Marke zu erkennen, die jede Fläche beim Ändern behält.
fn split_changed(
    doc: &Document,
    real: &Document,
    shown: &[BodyRef],
    step: &FaceStep,
    result: &mut [Mesh],
) -> Vec<Mesh> {
    let (picks, chain) = match (&step.existing, &step.kind) {
        (Some((_, picks)), _) => (picks, false),
        (None, FeatureKind::OffsetFaces(s)) => (&s.picks, false),
        (None, FeatureKind::Thread(t)) => (&t.picks, false),
        (None, FeatureKind::MoveFaces(s)) => (&s.picks, false),
        (None, FeatureKind::ReplaceFaces(s)) => (&s.picks, s.tangent_chain),
        (None, FeatureKind::SplitFace(s)) => (&s.faces, false),
        (None, FeatureKind::Taper(s)) => (&s.picks, s.tangent_chain),
        _ => return Vec::new(),
    };
    let mut tags: Vec<FaceTag> = Vec::new();
    for p in picks {
        let Some(solid) = doc.body(p.body) else {
            continue;
        };
        let faces = if let FeatureKind::Taper(s) = &step.kind {
            let before = doc.visible_bodies();
            let solids: Vec<_> = before.iter().map(|b| b.solid).collect();
            s.leaned(doc, &solids, solid, p, &Tolerance::default())
        } else {
            let target = ShellTarget {
                body: p.body,
                faces: p.faces.clone(),
            };
            opened_of(solid, &target, chain)
        };
        let faces = faces.into_iter();
        tags.extend(faces.filter_map(|f| solid.faces.get(f)?.tag.clone()));
    }
    let mut out = Vec::new();
    for (body, mesh) in shown.iter().zip(result) {
        let Some(solid) = real.body(*body) else {
            continue;
        };
        let changed = |f: Id<Face>| {
            let tag = solid.faces.get(f).and_then(|f| f.tag.as_ref());
            tag.is_some_and(|t| tags.contains(t))
        };
        let mut marks = mesh.clone();
        keep_faces(&mut marks, changed);
        keep_faces(mesh, |f| !changed(f));
        out.push(marks);
    }
    out
}

/// Je Netz in `result` (Körper `shown`) die Kanten, die der Schritt `step` neu in seine Flächen
/// zieht: Beide Nachbarn tragen dieselbe Flächenmarke, und davor lief dort noch keine solche Kante.
fn new_split_edges(
    doc: &Document,
    real: &Document,
    shown: &[BodyRef],
    step: &planora_feature::SplitFaceSpec,
    result: &[Mesh],
) -> Vec<Vec<Id<Edge>>> {
    let inner = |solid: &Solid, faces: &[Id<Face>]| match faces {
        [a, b] => {
            let tag = |f| solid.faces.get(f).and_then(|f| f.tag.as_ref());
            tag(*a).is_some() && tag(*a) == tag(*b)
        }
        _ => false,
    };
    let tol = Tolerance::default();
    let mut old = Vec::new();
    for solid in step.faces.iter().filter_map(|p| doc.body(p.body)) {
        let mut at: HashMap<Id<Edge>, Vec<Id<Face>>> = HashMap::new();
        for (f, face) in solid.faces.iter() {
            let loops = std::iter::once(&face.outer).chain(&face.inner);
            for h in loops.flat_map(|l| &l.half_edges) {
                at.entry(h.edge).or_default().push(f);
            }
        }
        let same = at
            .iter()
            .filter(|(_, faces)| faces[0] != *faces.last().unwrap_or(&faces[0]));
        let same = same.filter(|(_, faces)| inner(solid, faces));
        old.extend(same.map(|(e, _)| solid.edges[*e].curve.clone()));
    }
    let was_there = |p: DVec3| {
        let near = |c: &planora_kernel::Curve| c.point(c.project(p)).distance(p) <= tol.linear;
        old.iter().any(near)
    };
    shown
        .iter()
        .zip(result)
        .map(|(body, mesh)| {
            let Some(solid) = real.body(*body) else {
                return Vec::new();
            };
            let lines = mesh.edge_lines.iter().filter(|l| inner(solid, &l.faces));
            // Ein Endpunkt eines Stücks liegt auf der Kurve, die Mitte der Sehne nicht immer.
            let fresh = lines.filter(|l| !l.points.iter().all(|p| was_there(*p)));
            fresh.map(|l| l.edge).collect()
        })
        .collect()
}

fn opened_of(solid: &Solid, target: &ShellTarget, chain: bool) -> Vec<Id<Face>> {
    let tol = Tolerance::default();
    let hits = target.faces.iter();
    let hits = hits.filter_map(|r| resolve_face(&[solid], r, &tol).ok());
    hits.flat_map(|at| {
        if chain {
            tangent_faces(solid, at.face, &tol)
        } else {
            vec![at.face]
        }
    })
    .collect()
}

/// Rechnet die Vorschau des offenen Fensters noch?
pub fn busy(state: &AppState) -> bool {
    state.extrude_preview.as_ref().is_some_and(|p| p.busy())
}

/// Bestellt nach dem Abgleich der Vorschau die nächsten Bilder: solange sie rechnet, um das
/// Ergebnis abzuholen, und eines sofort, wenn sie gerade fertig wurde (`was_busy`). Die Ansicht
/// ist vor dem Fenster gezeichnet; ohne dieses Bild erschiene das Ergebnis erst mit der nächsten
/// Mausbewegung.
pub fn request_frames(ctx: &egui::Context, state: &AppState, was_busy: bool) {
    if busy(state) {
        ctx.request_repaint_after(Duration::from_millis(30));
    } else if was_busy {
        ctx.request_repaint();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::operation_ui::OpChoice;

    /// Endet der Auftrag ohne Ergebnis (Panik, kein Thread), weiß die Vorschau nichts über die
    /// Eingaben; ein „Ok“ ließe eine ungeprüfte Bohrung ins Dokument.
    #[test]
    fn a_lost_job_gives_no_verdict() {
        let state = AppState::new();
        let feature = planora_feature::HoleFeature {
            placement: planora_feature::HolePlacement::FromSketch(Vec::new()),
            shape: planora_feature::HoleShape::Simple,
            tap: planora_feature::HoleTap::None,
            diameter: 1.0,
            tip_angle: None,
            extent: planora_feature::HoleExtent::All,
            flip: false,
            participants: Participants::Auto,
            kept: Vec::new(),
        };
        let spec = PreviewSpec::Hole {
            spec: HoleSpec {
                feature,
                formulas: Default::default(),
            },
            bodies: Box::new(HoleBodies::new(
                &state.document,
                OpChoice::new(),
                false,
                None,
            )),
        };
        let mut pv = ExtrudePreview::default();
        pv.request(&state, spec.clone(), None);
        pv.wanted = None;
        pv.run = Some(Job::spawn(|_| -> Done { panic!("gewollt") }));
        pv.settle(&state);
        assert!(!pv.busy());
        assert_eq!(pv.verdict(&state, &spec, None), None);
        // Mit einem Ergebnis steht das Urteil; neue Eingaben nehmen es zurück.
        pv.run = Some(Job::spawn(|_| Ok(Shown::default()).into()));
        pv.settle(&state);
        assert_eq!(pv.verdict(&state, &spec, None), Some(Ok(())));
        pv.clear();
        assert_eq!(pv.verdict(&state, &spec, None), None);
    }
}
