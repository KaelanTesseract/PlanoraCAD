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

use crate::face_edit_step::{FaceStep, face_step_on_copy};
use crate::jobs::{Job, Poll};
use crate::shell_step::{ShellStep, shell_on_copy};
use crate::state::{
    AppState, CHORD_TOLERANCE, ExtrudeSpec, RevolveSpec, extrude_on_copy, revolve_on_copy,
};
use planora_exchange::Progress;
use planora_feature::{
    BodyOp, BodyRef, Document, FeatureId, FeatureKind, Participants, ShellTarget, resolve_face,
};
use planora_kernel::face_ops::tangent_faces;
use planora_kernel::{Face, FaceTag, Id, Solid};
use planora_math::{DVec3, Tolerance};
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
    /// In der Auswahlfarbe: gewählte Flächen, die das Ergebnis nicht mehr hat (Schale), oder die
    /// geänderten Flächen am Ergebnis; `result` lässt sie dann aus.
    pub marks: Vec<Mesh>,
}

/// Ergebnis eines Auftrags oder die Meldung des Scheiterns.
pub type Outcome = Result<Shown, String>;

/// Die Eingaben, für die die Vorschau gerechnet wird: Extrusion, Drehung, Schale
/// oder geänderte Flächen.
#[derive(Clone, Debug, PartialEq)]
pub enum PreviewSpec {
    Extrude(ExtrudeSpec),
    Revolve(RevolveSpec),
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
        true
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
                Poll::Lost => self.run = None,
                Poll::Ready(result) => {
                    self.run = None;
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
        for m in &self.shown.result {
            faces.push((m, [body[0], body[1], body[2], RESULT_ALPHA]));
        }
        let picked = palette(dark).face_selected;
        for m in &self.shown.marks {
            faces.push((m, [picked[0], picked[1], picked[2], FACE_ALPHA]));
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
        let mesh = tessellate(
            solid,
            &TessellationOptions {
                chord_tolerance: CHORD_TOLERANCE,
            },
        )
        .map_err(|e| planora_i18n::tr!("state-tessellation-failed", error = e.to_string()))?;
        meshes.push(mesh);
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
        return Ok(Shown {
            result,
            hidden,
            marks,
            ..Shown::default()
        });
    }
    let (result, tool) = if new_body {
        let Some(t) = meshes_of(&real, id, progress)? else {
            return gone();
        };
        (Vec::new(), t)
    } else {
        let Some(r) = meshes_of(&real, id, progress)? else {
            return gone();
        };
        // Bei „Neuer Körper“ spielt die Liste keine Rolle; mit Vorgaben allein (auch bei
        // negativem Abstand) rechnet das Werkzeug wie eine Extrusion ohne Optionen.
        let tool = spec.tool_only().on_copy(doc, tol, editing, &cancelled);
        if cancelled() {
            return gone();
        }
        let (tool_doc, tool_id) = tool?;
        let Some(t) = meshes_of(&tool_doc, tool_id, progress)? else {
            return gone();
        };
        (r, t)
    };
    Ok(Shown {
        tool,
        result,
        hidden,
        ..Shown::default()
    })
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
        (None, FeatureKind::ReplaceFaces(s)) => (&s.picks, s.tangent_chain),
        _ => return Vec::new(),
    };
    let mut tags: Vec<FaceTag> = Vec::new();
    for p in picks {
        let Some(solid) = doc.body(p.body) else {
            continue;
        };
        let target = ShellTarget {
            body: p.body,
            faces: p.faces.clone(),
        };
        let faces = opened_of(solid, &target, chain).into_iter();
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
