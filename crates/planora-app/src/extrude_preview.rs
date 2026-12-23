//! Vorschau der Extrusion im Fenster „Extrudieren“ (TP 5a, Task 9, Spec §7) und, mit denselben
//! Mitteln, der Drehung im Fenster „Drehen“ (TP 5b, Task 9, [`PreviewSpec`]): Ein Hintergrundauftrag
//! ([`crate::jobs::Job`]) rechnet die Eingaben ([`ExtrudeSpec`]) auf einer Kopie des Dokuments und
//! liefert das Werkzeug als Netze; die Ansicht zeigt sie halbdurchsichtig über dem Modell
//! ([`ExtrudePreview::overlay`], wie die Interferenz): Verbinden und Neuer Körper in
//! Körperfarbe, Ausschneiden rot; dazu bei Verbinden, Ausschneiden und Schnittmenge das
//! verrechnete Ergebnis (die Körper nach der Operation), während die beteiligten Körper
//! ausgeblendet sind ([`ExtrudePreview::hides`]). Höchstens ein Auftrag läuft zugleich: Neue
//! Eingaben brechen ihn ab und überschreiben nur den nächsten Wunsch, der startet, sobald der
//! alte beendet ist (beim Ziehen erst nach einer kurzen Ruhe). Lässt sich die Extrusion nicht
//! rechnen, steht dieselbe Meldung wie beim Übernehmen im Fenster ([`ExtrudePreview::error`]).
//! Das Fenster „Bohrung“ (TP 11) nutzt dieselbe Vorschau: Werkzeug sind dort die Bohrkörper, dazu
//! kommen die Linien der kosmetischen Gewinde.

use crate::hole_state::{HoleSpec, hole_on_copy, named_error};
use crate::jobs::{Job, Poll};
use crate::state::{
    AppState, CHORD_TOLERANCE, ExtrudeSpec, RevolveSpec, extrude_on_copy, revolve_on_copy,
};
use planora_exchange::Progress;
use planora_feature::{BodyOp, BodyRef, Document, FeatureId, Participants};
use planora_kernel::Solid;
use planora_math::DVec3;
use planora_mesh::{Mesh, TessellationOptions, tessellate};
use planora_render::{OverlayDraw, Palette, overlay_edges, overlay_triangles};
use std::time::{Duration, Instant};

/// Deckkraft der Flächen des Werkzeugs.
const FACE_ALPHA: f32 = 0.45;
/// Deckkraft der Flächen des Ergebnisses.
const RESULT_ALPHA: f32 = 0.35;
/// Rot des Werkzeugs beim Ausschneiden.
const CUT_RGB: [f32; 3] = [0.90, 0.22, 0.20];
/// Ruhe nach der letzten Eingabe, ehe beim Ziehen ein Auftrag startet.
pub const QUIET: Duration = Duration::from_millis(120);

/// Was ein Auftrag liefert: Netze des Werkzeugs und des Ergebnisses, dazu die Körper, die
/// solange nicht gezeichnet werden.
#[derive(Clone, Debug, Default)]
pub struct Shown {
    pub tool: Vec<Mesh>,
    /// Die Körper nach der Operation (leer bei „Neuer Körper“: dort ist das Werkzeug das Ergebnis).
    pub result: Vec<Mesh>,
    /// Beteiligte Körper bzw. beim Bearbeiten das alte Ergebnis der Extrusion.
    pub hidden: Vec<BodyRef>,
    /// Linien der Gewinde an den Körpern in `result`, wie sie nach dem Übernehmen stehen; nur bei
    /// der Bohrung. `None`: Die Linien des Dokuments bleiben, auch an ersetzten Körpern.
    pub threads: Option<Vec<Vec<DVec3>>>,
}

/// Ergebnis eines Auftrags oder die Meldung des Scheiterns.
pub type Outcome = Result<Shown, String>;

/// Die Eingaben, für die die Vorschau gerechnet wird: Extrusion, Drehung oder Bohrung.
#[derive(Clone, Debug, PartialEq)]
pub enum PreviewSpec {
    Extrude(ExtrudeSpec),
    Revolve(RevolveSpec),
    Hole {
        spec: HoleSpec,
        /// Ausdrücklich neu angehakte Körper ([`AppState::apply_hole_edit`]).
        repicked: Vec<BodyRef>,
    },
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

impl PreviewSpec {
    /// Die Operation der Eingaben (Farbe und Auswahl der Netze).
    pub fn op(&self) -> BodyOp {
        match self {
            PreviewSpec::Extrude(s) => s.options.op,
            PreviewSpec::Revolve(s) => s.options.op,
            PreviewSpec::Hole { .. } => BodyOp::Cut,
        }
    }

    /// Die Eingaben der Extrusion, wenn es eine ist.
    pub fn as_extrude(&self) -> Option<&ExtrudeSpec> {
        match self {
            PreviewSpec::Extrude(s) => Some(s),
            PreviewSpec::Revolve(_) | PreviewSpec::Hole { .. } => None,
        }
    }

    /// Die Eingaben der Drehung, wenn es eine ist.
    pub fn as_revolve(&self) -> Option<&RevolveSpec> {
        match self {
            PreviewSpec::Revolve(s) => Some(s),
            PreviewSpec::Extrude(_) | PreviewSpec::Hole { .. } => None,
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
            PreviewSpec::Hole { spec, repicked } => {
                hole_on_copy(doc, spec, editing, repicked, cancelled)
                    .map_err(|e| named_error(&spec.feature, &e))
            }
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

/// Die Vorschau samt laufendem Auftrag.
#[derive(Default)]
pub struct ExtrudePreview {
    /// Der neueste Wunsch (laufend, wartend oder fertig).
    key: Option<PreviewKey>,
    wanted: Option<Wish>,
    run: Option<Job<Outcome>>,
    /// Ein abgebrochener Auftrag, dessen Thread noch ausläuft: bis dahin startet kein neuer.
    retiring: Option<Job<Outcome>>,
    shown: Shown,
    /// Operation der gezeigten Netze (Farbe).
    op: Option<BodyOp>,
    /// Operation des laufenden Auftrags (gilt für die Netze erst mit seinem Ergebnis).
    run_op: Option<BodyOp>,
    error: Option<String>,
    /// Der letzte Auftrag endete ohne Ergebnis ([`Poll::Lost`]).
    lost: bool,
    started: usize,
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
        if self.key.as_ref() == Some(&key) {
            return false;
        }
        self.retire_run();
        self.key = Some(key.clone());
        self.wanted = Some(Wish {
            key,
            at: Instant::now(),
        });
        // Die alte Meldung gehört zu alten Eingaben.
        self.error = None;
        self.lost = false;
        true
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

    /// Linien der Gewinde, die an den ersetzten Körpern statt der alten gelten
    /// ([`Shown::threads`]).
    pub fn threads(&self) -> Option<&[Vec<DVec3>]> {
        self.shown.threads.as_deref()
    }

    /// Bricht den laufenden Auftrag ab; sein Thread läuft aus, bevor ein neuer startet.
    fn retire_run(&mut self) {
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
        self.wanted = None;
        self.key = Some(key);
        self.run_op = Some(op);
        self.started += 1;
        self.run = Some(Job::spawn(work));
    }

    /// Keine Vorschau (die Eingaben ergeben keine Extrusion): Auftrag, Wunsch, Netze und
    /// Meldung fallen weg.
    pub fn clear(&mut self) {
        self.retire_run();
        self.wanted = None;
        self.key = None;
        self.shown = Shown::default();
        self.run_op = None;
        self.op = None;
        self.error = None;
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
                }
                Poll::Ready(result) => {
                    self.run = None;
                    self.lost = false;
                    changed = true;
                    match result {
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
            self.run_op = Some(spec.op());
            self.started += 1;
            self.run = Some(Job::spawn(move |progress| {
                compute(&doc, tol, &spec, editing, progress)
            }));
        }
        changed
    }

    /// Wartet, bis alles gerechnet ist (Tests und Abläufe ohne Fenster).
    pub fn settle(&mut self, state: &AppState) {
        let start = Instant::now();
        loop {
            self.tick(state, false);
            if !self.busy() || start.elapsed() > Duration::from_secs(60) {
                break;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    /// Läuft oder wartet noch etwas?
    pub fn busy(&self) -> bool {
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

    /// Anzahl der gezeigten Netze des Werkzeugs.
    pub fn mesh_count(&self) -> usize {
        self.shown.tool.len()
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
        for m in &self.shown.result {
            faces.push((m, [body[0], body[1], body[2], RESULT_ALPHA]));
        }
        out.triangles = overlay_triangles(&faces, eye);
        for m in &self.shown.tool {
            out.lines.extend(overlay_edges(m, tool));
        }
        for m in &self.shown.result {
            out.lines.extend(overlay_edges(m, body));
        }
        out
    }
}

/// Farbe (RGBA, voll deckend) der Vorschau zur Operation.
pub fn color_of(op: BodyOp, dark: bool) -> [f32; 4] {
    match op {
        BodyOp::Cut => [CUT_RGB[0], CUT_RGB[1], CUT_RGB[2], 1.0],
        _ => {
            let p = if dark {
                Palette::dark()
            } else {
                Palette::light()
            };
            let c = p.face_base;
            [c[0], c[1], c[2], 1.0]
        }
    }
}

fn meshes_of(
    doc: &Document,
    id: FeatureId,
    progress: &Progress,
) -> Result<Option<Vec<Mesh>>, String> {
    let mut meshes = Vec::new();
    for index in 0.. {
        if progress.is_cancelled() {
            return Ok(None);
        }
        let Some(solid) = doc.body(BodyRef { feature: id, index }) else {
            break;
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
    progress: &Progress,
) -> Outcome {
    let cancelled = || progress.is_cancelled();
    let gone = || Ok(Shown::default());
    let real = spec.on_copy(doc, tol, editing, &cancelled);
    if cancelled() {
        return gone();
    }
    let (real, id) = real?;
    let new_body = spec.op() == BodyOp::NewBody;
    let before: Vec<BodyRef> = doc.visible_bodies().iter().map(|v| v.body).collect();
    let after: Vec<BodyRef> = real.visible_bodies().iter().map(|v| v.body).collect();
    let hidden = before
        .into_iter()
        .filter(|r| !after.contains(r) || editing == Some(r.feature))
        .collect();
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
            // Alle Gewinde der gezeigten Körper: Die Ansicht blendet deren alte mit aus.
            let lines = planora_feature::cosmetic_threads(&real);
            let own = lines.iter().filter(|t| t.body.feature == id);
            threads = Some(own.map(crate::thread_strokes::thread_polyline).collect());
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
    Ok(Shown {
        tool,
        result,
        hidden,
        threads,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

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
        };
        let spec = PreviewSpec::Hole {
            spec: HoleSpec {
                feature,
                formulas: Default::default(),
            },
            repicked: Vec::new(),
        };
        let mut pv = ExtrudePreview::default();
        pv.request(&state, spec.clone(), None);
        pv.wanted = None;
        pv.run = Some(Job::spawn(|_| -> Outcome { panic!("gewollt") }));
        pv.settle(&state);
        assert!(!pv.busy());
        assert_eq!(pv.verdict(&state, &spec, None), None);
        // Mit einem Ergebnis steht das Urteil; neue Eingaben nehmen es zurück.
        pv.run = Some(Job::spawn(|_| Ok(Shown::default())));
        pv.settle(&state);
        assert_eq!(pv.verdict(&state, &spec, None), Some(Ok(())));
        pv.clear();
        assert_eq!(pv.verdict(&state, &spec, None), None);
    }
}
