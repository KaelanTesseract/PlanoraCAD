//! Vorschau der Extrusion im Fenster „Extrudieren“ (TP 5a, Task 9, Spec §7): Ein Hintergrundauftrag
//! ([`crate::jobs::Job`]) rechnet die Eingaben ([`ExtrudeSpec`]) auf einer Kopie des Dokuments und
//! liefert das Werkzeug als Netze; die Ansicht zeigt sie halbdurchsichtig über dem Modell
//! ([`ExtrudePreview::overlay`], wie die Interferenz): Verbinden und Neuer Körper in
//! Körperfarbe, Ausschneiden rot. Jede neue Eingabe bricht den laufenden Auftrag ab. Lässt sich
//! die Extrusion nicht rechnen, steht dieselbe Meldung wie beim Übernehmen im Fenster
//! ([`ExtrudePreview::error`]).

use crate::jobs::{Job, Poll};
use crate::state::{AppState, CHORD_TOLERANCE, ExtrudeSpec, extrude_on_copy};
use planora_exchange::Progress;
use planora_feature::{BodyOp, BodyRef, Document, FeatureId, Participants};
use planora_math::DVec3;
use planora_mesh::{Mesh, TessellationOptions, tessellate};
use planora_render::{OverlayDraw, Palette, overlay_edges, overlay_triangles};

/// Deckkraft der Flächen der Vorschau.
const FACE_ALPHA: f32 = 0.45;
/// Rot des Werkzeugs beim Ausschneiden.
const CUT_RGB: [f32; 3] = [0.90, 0.22, 0.20];

/// Ergebnis eines Auftrags: die Netze des Werkzeugs oder die Meldung des Scheiterns.
pub type Outcome = Result<Vec<Mesh>, String>;

/// Woran sich ein Auftrag erkennen lässt: gleiche Eingaben am gleichen Modellstand brauchen
/// keinen neuen.
#[derive(Clone, Debug, PartialEq)]
pub struct PreviewKey {
    pub spec: ExtrudeSpec,
    pub editing: Option<FeatureId>,
    /// Stand des Modells ([`Document::model_edit_count`]).
    pub model: u64,
}

/// Die Vorschau samt laufendem Auftrag.
#[derive(Default)]
pub struct ExtrudePreview {
    key: Option<PreviewKey>,
    run: Option<Job<Outcome>>,
    /// Zuletzt berechnete Netze des Werkzeugs.
    meshes: Vec<Mesh>,
    /// Operation der gezeigten Netze (Farbe).
    op: Option<BodyOp>,
    error: Option<String>,
}

impl ExtrudePreview {
    pub fn new() -> ExtrudePreview {
        ExtrudePreview::default()
    }

    /// Verlangt die Vorschau für `spec` (beim Bearbeiten von `editing`). Gleiche Eingaben am
    /// gleichen Modellstand tun nichts; neue brechen den laufenden Auftrag ab und starten einen
    /// neuen. `true`, wenn ein neuer Auftrag lief.
    pub fn request(
        &mut self,
        state: &AppState,
        spec: ExtrudeSpec,
        editing: Option<FeatureId>,
    ) -> bool {
        let key = PreviewKey {
            spec,
            editing,
            model: state.document.model_edit_count(),
        };
        if self.key.as_ref() == Some(&key) {
            return false;
        }
        let doc = state.document.clone();
        let tol = state.kernel.tolerance.linear;
        let (spec, op) = (key.spec.clone(), key.spec.options.op);
        self.request_with(key, op, move |progress| {
            compute(&doc, tol, &spec, editing, progress)
        });
        true
    }

    /// Wie [`ExtrudePreview::request`] mit eigener Rechnung `work` (für Tests des Abbrechens).
    /// Der bisherige Auftrag wird fallengelassen und damit abgebrochen.
    pub fn request_with(
        &mut self,
        key: PreviewKey,
        op: BodyOp,
        work: impl FnOnce(&Progress) -> Outcome + Send + 'static,
    ) {
        // Fallenlassen setzt das Abbruchflag des alten Auftrags.
        self.run = None;
        self.key = Some(key);
        self.op = Some(op);
        self.run = Some(Job::spawn(work));
    }

    /// Keine Vorschau (die Eingaben ergeben keine Extrusion): laufender Auftrag, Netze und
    /// Meldung fallen weg.
    pub fn clear(&mut self) {
        self.run = None;
        self.key = None;
        self.meshes.clear();
        self.error = None;
    }

    /// Holt ein fertiges Ergebnis ab (jedes Bild). `true`, wenn sich die Anzeige geändert hat.
    pub fn poll(&mut self) -> bool {
        self.fetch(false)
    }

    /// Wartet auf den laufenden Auftrag (Tests und Abläufe ohne Fenster).
    pub fn settle(&mut self) {
        self.fetch(true);
    }

    fn fetch(&mut self, block: bool) -> bool {
        let Some(job) = &self.run else {
            return false;
        };
        match job.fetch(block) {
            Poll::Pending => false,
            Poll::Lost => {
                self.run = None;
                false
            }
            Poll::Ready(result) => {
                self.run = None;
                match result {
                    Ok(meshes) => {
                        self.meshes = meshes;
                        self.error = None;
                    }
                    Err(e) => {
                        self.meshes.clear();
                        self.error = Some(e);
                    }
                }
                true
            }
        }
    }

    /// Läuft noch ein Auftrag?
    pub fn running(&self) -> bool {
        self.run.is_some()
    }

    /// Die Meldung, wenn sich die Extrusion nicht rechnen ließ (wie beim Übernehmen).
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// Anzahl der gezeigten Netze.
    pub fn mesh_count(&self) -> usize {
        self.meshes.len()
    }

    /// Die Eingaben, zu denen der letzte Auftrag gehört.
    pub fn key(&self) -> Option<&PreviewKey> {
        self.key.as_ref()
    }

    /// Die durchscheinende Überlagerung für ein Auge bei `eye`: Verbinden und Neuer Körper in
    /// Körperfarbe, Ausschneiden rot.
    pub fn overlay(&self, dark: bool, eye: DVec3) -> OverlayDraw {
        let mut out = OverlayDraw::default();
        if self.meshes.is_empty() {
            return out;
        }
        let color = color_of(self.op.unwrap_or(BodyOp::NewBody), dark);
        let face = [color[0], color[1], color[2], FACE_ALPHA];
        let faces: Vec<(&Mesh, [f32; 4])> = self.meshes.iter().map(|m| (m, face)).collect();
        out.triangles = overlay_triangles(&faces, eye);
        for m in &self.meshes {
            out.lines.extend(overlay_edges(m, color));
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

/// Die Rechnung des Auftrags: erst die Extrusion mit ihrer Operation (scheitert sie, steht die
/// Meldung des Übernehmens im Ergebnis), dann das Werkzeug allein als Netze.
fn compute(
    doc: &Document,
    tol: f64,
    spec: &ExtrudeSpec,
    editing: Option<FeatureId>,
    progress: &Progress,
) -> Outcome {
    let (real, id) = extrude_on_copy(doc, tol, spec, editing)?;
    if progress.is_cancelled() {
        return Ok(Vec::new());
    }
    let (tool_doc, tool_id) = if spec.options.op == BodyOp::NewBody {
        (real, id)
    } else {
        let mut alone = spec.clone();
        alone.options.op = BodyOp::NewBody;
        // „Automatisch“ statt der Vorgabe: Mit Vorgaben allein ginge keine negative Höhe
        // (altes Dateiformat); bei „Neuer Körper“ spielt die Liste keine Rolle.
        alone.options.participants = Participants::Auto;
        extrude_on_copy(doc, tol, &alone, editing)?
    };
    let mut meshes = Vec::new();
    for index in 0.. {
        if progress.is_cancelled() {
            return Ok(Vec::new());
        }
        let Some(solid) = tool_doc.body(BodyRef {
            feature: tool_id,
            index,
        }) else {
            break;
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
    Ok(meshes)
}
