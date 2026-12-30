//! Verlauf für Rückgängig und Wiederholen: rein, ohne Oberfläche, ohne egui-Typen.
//!
//! * **R3 – Schritt = Bild vorher:** `History::current` ist das Zustandsbild nach dem letzten
//!   Schritt. Jeder Eintrag in der Rückgängig-Liste hält das Bild *vor* einem Schritt samt dessen
//!   Nummer und dem Namen des Schritts; der Eintrag in der Wiederholen-Liste hält das Bild
//!   *nach* dem Schritt. Wer einen Schritt anlegt, vergleicht vorher mit nachher (gleicher
//!   Inhalt ergibt keinen Schritt) und gibt das neue Bild mit `record` ab.
//! * **R4 – Geste:** Der `Tracker` vergleicht je Bild den Änderungszähler des Dokuments mit dem
//!   zuletzt gesehenen. Solange eine Geste läuft (Maustaste gedrückt oder Eingabefeld aktiv),
//!   bleibt die Änderung offen; erst im ersten Bild ohne Geste entsteht ein einziger Schritt.
//! * **R7 – Gespeichert-Marke:** `History` merkt die Nummer des gespeicherten Stands. Jeder
//!   Schritt bekommt eine neue, nie wiederverwendete Nummer; Rückgängig und Wiederholen
//!   stellen die Nummern wieder her. „Ungespeichert“ heißt: aktuelle Nummer ≠ Marke.
//!
//! Grenzen: höchstens [`MAX_STEPS`] Schritte und [`MAX_BYTES`] geschätzte Bytes (Summe aus
//! Rückgängig-Liste, Wiederholen-Liste und aktuellem Bild); die ältesten fallen still heraus.

use planora_drawing::Drawing;
use planora_drawing::model::{Balloon, ViewSpec};
use planora_feature::{
    FeatureKind, Parameter, PluginSection, SectionData, SketchFeature, Snapshot, SnapshotFeature,
};
use std::collections::VecDeque;
use std::mem::size_of;
use std::sync::Arc;

/// Höchstzahl der Schritte je Verlauf.
pub const MAX_STEPS: usize = 100;
/// Höchstgröße (geschätzt) je Verlauf in Bytes.
pub const MAX_BYTES: usize = 200 * 1024 * 1024;

/// Nummer eines Zustands im Verlauf.
pub type StepId = u64;

struct Entry<T> {
    state: T,
    bytes: usize,
    id: StepId,
    label: String,
}

/// Verlauf von Zustandsbildern mit Rückgängig- und Wiederholen-Liste.
pub struct History<T> {
    current: T,
    current_id: StepId,
    current_bytes: usize,
    undo: VecDeque<Entry<T>>,
    redo: Vec<Entry<T>>,
    next_id: StepId,
    saved: Option<StepId>,
    max_steps: usize,
    max_bytes: usize,
    /// Zählt ein Bild ohne Rücksicht auf seinen Vorgänger (siehe [`History::with_rebase`]).
    rebase: Option<fn(&T) -> usize>,
}

impl<T> History<T> {
    /// Neuer Verlauf mit den üblichen Grenzen; der Anfangsstand hat die Nummer 0 und gilt als
    /// gespeichert.
    pub fn new(initial: T, bytes: usize) -> History<T> {
        History::with_limits(initial, bytes, MAX_STEPS, MAX_BYTES)
    }

    pub fn with_limits(initial: T, bytes: usize, max_steps: usize, max_bytes: usize) -> History<T> {
        History {
            current: initial,
            current_id: 0,
            current_bytes: bytes,
            undo: VecDeque::new(),
            redo: Vec::new(),
            next_id: 1,
            saved: Some(0),
            max_steps,
            max_bytes,
            rebase: None,
        }
    }

    /// Die Größe eines Bildes hängt vom Vorgänger ab (zwischen zwei Bildern geteilte Teile zählen
    /// nur beim älteren, [`step_bytes`]). Fällt der älteste Schritt aus dem Verlauf, zählt der
    /// Nachfolger deshalb neu mit `size`, ohne Rücksicht auf den Vorgänger: Was er mit dem
    /// gefallenen Bild geteilt hat, kostet nun bei ihm, sonst unterschätzte die Summe den Verlauf.
    pub fn with_rebase(mut self, size: fn(&T) -> usize) -> History<T> {
        self.rebase = Some(size);
        self
    }

    pub fn current(&self) -> &T {
        &self.current
    }

    pub fn current_id(&self) -> StepId {
        self.current_id
    }

    /// Legt einen Schritt an: das bisherige Bild wandert in die Rückgängig-Liste, `after` wird
    /// aktuell und bekommt eine neue Nummer; die Wiederholen-Liste wird geleert.
    pub fn record(&mut self, after: T, bytes: usize, label: impl Into<String>) {
        let before = std::mem::replace(&mut self.current, after);
        self.undo.push_back(Entry {
            state: before,
            bytes: self.current_bytes,
            id: self.current_id,
            label: label.into(),
        });
        self.current_bytes = bytes;
        self.current_id = self.next_id;
        self.next_id += 1;
        self.redo.clear();
        self.enforce_limits();
    }

    fn enforce_limits(&mut self) {
        while self.undo.len() > self.max_steps || self.bytes() > self.max_bytes {
            if self.undo.pop_front().is_none() {
                break;
            }
            if let Some(size) = self.rebase {
                match self.undo.front_mut() {
                    Some(next) => next.bytes = size(&next.state),
                    None => self.current_bytes = size(&self.current),
                }
            }
        }
    }

    /// Ändert die älteren Bilder (Rückgängig- und Wiederholen-Liste, nicht das aktuelle) an Ort
    /// und Stelle, ohne Schritt und ohne ihre Größe neu zu zählen.
    pub fn for_each_past_state(&mut self, mut f: impl FnMut(&mut T)) {
        for e in self.undo.iter_mut().chain(self.redo.iter_mut()) {
            f(&mut e.state);
        }
    }

    /// Wie [`History::for_each_past_state`], auch das aktuelle Bild (es behält seine Nummer).
    pub fn for_each_state(&mut self, mut f: impl FnMut(&mut T)) {
        f(&mut self.current);
        self.for_each_past_state(f);
    }

    pub fn undo_label(&self) -> Option<&str> {
        self.undo.back().map(|e| e.label.as_str())
    }

    pub fn redo_label(&self) -> Option<&str> {
        self.redo.last().map(|e| e.label.as_str())
    }

    /// Das Bild, das Rückgängig herstellen würde.
    pub fn peek_undo(&self) -> Option<&T> {
        self.undo.back().map(|e| &e.state)
    }

    /// Das Bild, das Wiederholen herstellen würde.
    pub fn peek_redo(&self) -> Option<&T> {
        self.redo.last().map(|e| &e.state)
    }

    /// Nach gelungenem Zurückladen: aktuelles Bild in die Wiederholen-Liste, oberstes Bild der
    /// Rückgängig-Liste wird aktuell (mit seiner Nummer). Liefert den Namen des Schritts.
    pub fn commit_undo(&mut self) -> Option<&str> {
        let e = self.undo.pop_back()?;
        let label = e.label;
        let old = std::mem::replace(&mut self.current, e.state);
        self.redo.push(Entry {
            state: old,
            bytes: self.current_bytes,
            id: self.current_id,
            label,
        });
        self.current_bytes = e.bytes;
        self.current_id = e.id;
        self.redo.last().map(|e| e.label.as_str())
    }

    /// Gegenstück zu [`History::commit_undo`].
    pub fn commit_redo(&mut self) -> Option<&str> {
        let e = self.redo.pop()?;
        let label = e.label;
        let old = std::mem::replace(&mut self.current, e.state);
        self.undo.push_back(Entry {
            state: old,
            bytes: self.current_bytes,
            id: self.current_id,
            label,
        });
        self.current_bytes = e.bytes;
        self.current_id = e.id;
        self.undo.back().map(|e| e.label.as_str())
    }

    /// Ersetzt das aktuelle Bild, ohne einen Schritt anzulegen (Rückgängig- und
    /// Wiederholen-Liste bleiben). Das neue Bild bekommt eine neue Nummer: Es ist ein anderer
    /// Stand als der gespeicherte, auch wenn das alte Bild gespeichert war (Skizzen 8, Spec G4:
    /// Texte nach dem Laden mit anderer Form neu gesetzt).
    pub fn replace_current(&mut self, state: T, bytes: usize) {
        self.current = state;
        self.current_bytes = bytes;
        self.current_id = self.next_id;
        self.next_id += 1;
        self.enforce_limits();
    }

    /// Verwirft nur den obersten Rückgängig-Schritt (Zurückladen fehlgeschlagen).
    pub fn discard_undo(&mut self) {
        self.undo.pop_back();
    }

    /// Verwirft nur den obersten Wiederholen-Schritt.
    pub fn discard_redo(&mut self) {
        self.redo.pop();
    }

    pub fn undo_len(&self) -> usize {
        self.undo.len()
    }

    pub fn redo_len(&self) -> usize {
        self.redo.len()
    }

    /// Geschätzte Größe: Rückgängig-Liste + Wiederholen-Liste + aktuelles Bild.
    pub fn bytes(&self) -> usize {
        self.undo.iter().map(|e| e.bytes).sum::<usize>()
            + self.redo.iter().map(|e| e.bytes).sum::<usize>()
            + self.current_bytes
    }

    pub fn mark_saved(&mut self) {
        self.saved = Some(self.current_id);
    }

    pub fn forget_saved(&mut self) {
        self.saved = None;
    }

    pub fn is_saved(&self) -> bool {
        self.saved == Some(self.current_id)
    }
}

/// Fasst Änderungen zu Schritten zusammen (R4): vergleicht je Bild den Änderungszähler mit dem
/// zuletzt gesehenen und hält Änderungen während einer Geste offen.
#[derive(Clone, Debug)]
pub struct Tracker {
    seen: u64,
    pending: bool,
}

impl Tracker {
    pub fn new(count: u64) -> Tracker {
        Tracker {
            seen: count,
            pending: false,
        }
    }

    /// `true`, wenn jetzt ein Schritt zu bilden ist: der Zähler hat sich verändert (in beide
    /// Richtungen) oder eine Änderung war offen, und es läuft keine Geste mehr.
    pub fn observe(&mut self, count: u64, gesture: bool) -> bool {
        if count != self.seen {
            self.seen = count;
            self.pending = true;
        }
        if self.pending && !gesture {
            self.pending = false;
            return true;
        }
        false
    }

    /// Nach dem Zurückladen: neuer Zählerstand ohne Schritt, nichts bleibt offen.
    pub fn reset(&mut self, count: u64) {
        self.seen = count;
        self.pending = false;
    }

    /// Gibt es Ungesehenes oder Offenes?
    pub fn is_pending(&self, count: u64) -> bool {
        self.pending || count != self.seen
    }
}

/// Geschätzter Platz einer Formel (Eintrag der Nebentabelle) außer ihrem Text.
const FORMULA_BYTES: usize = 32;

/// Geschätzter Platz eines Plug-in-Abschnitts außer seinen Bytes (Eintrag, Kennung, Hash).
const SECTION_BYTES: usize = 128;

/// Geschätzte Größe eines Zustandsbildes. Netze und STEP-Formen (`Snapshot::step_shapes`, Text
/// samt gebautem Körper) zählen nicht: Alle Bilder teilen dieselben `Arc`, ein Bild kostet je
/// STEP-Körper nur sein Feature. Parameter zählen
/// mit Name, Formel und Kommentar, Formeln (Feature und Skizze) mit ihrem Text. Plug-in-Abschnitte
/// zählen mit ihren geladenen Bytes (bis zu 64 MiB je Abschnitt); zwischen zwei Schritten
/// geteilte Abschnitte zählt [`step_bytes`] nur einmal.
pub fn snapshot_bytes(s: &Snapshot) -> usize {
    let mut total = size_of::<Snapshot>();
    for p in &s.parameters {
        total += size_of::<Parameter>() + p.name.len() + p.formula.len() + p.comment.len();
    }
    for f in &s.features {
        total += size_of::<SnapshotFeature>() + f.name.len() + formulas_bytes(f.formulas.values());
        if let FeatureKind::Sketch(sf) = &f.kind {
            total += sketch_data_bytes(sf);
        }
    }
    for d in &s.drawings {
        total += drawing_bytes(d);
    }
    total
        + s.parts_overrides.len() * 256
        + materials_bytes(&s.materials)
        + s.plugin_sections
            .iter()
            .map(|(id, p)| section_bytes(id, p))
            .sum::<usize>()
}

/// Größe eines neuen Schritts `after` nach dem Bild `before`: wie [`snapshot_bytes`], doch ein
/// Plug-in-Abschnitt, den beide Bilder teilen (derselbe `Arc`), zählt nur bei `before`. So
/// kostet jeder Abschnitt im Verlauf einmal, gleich wie viele Schritte ihn behalten.
///
/// Fällt der älteste Schritt aus dem Verlauf, zahlt ein Abschnitt, den er bezahlt hat und den
/// spätere Bilder teilen, das nächste Bild ([`History::with_rebase`]); er zählt also weiter genau
/// einmal.
pub fn step_bytes(before: &Snapshot, after: &Snapshot) -> usize {
    let shared: usize = after
        .plugin_sections
        .iter()
        .filter(|(id, p)| {
            before
                .plugin_sections
                .get(*id)
                .is_some_and(|b| Arc::ptr_eq(b, p))
        })
        .map(|(id, p)| section_bytes(id, p) - SECTION_BYTES - id.len())
        .sum();
    snapshot_bytes(after) - shared
}

/// Geschätzte Größe der Materialdaten eines Bildes (Kopien, Zuweisungen, Analysen); im
/// Grundzustand 0.
fn materials_bytes(m: &planora_feature::DocMaterials) -> usize {
    m.in_design
        .iter()
        .map(|x| 96 + x.id.len() + x.name.len())
        .sum::<usize>()
        + m.assigned.values().map(|id| 48 + id.len()).sum::<usize>()
        + m.analyses
            .iter()
            .map(|a| 64 + a.name.len() + analysis_kind_bytes(&a.kind))
            .sum::<usize>()
}

/// Geschätzte Größe der Eingaben einer Analyse je Art: Körperliste (16 Byte je Körper) und die
/// feste Größe der Eingaben (bei Zebra samt fixierter Kamera).
fn analysis_kind_bytes(kind: &planora_feature::AnalysisKind) -> usize {
    use planora_feature::{
        AccessibilityDef, AnalysisKind, CombAnalysisDef, CurvatureDef, DraftDef, IsocurveDef,
        MinRadiusDef, SectionDef, SurfaceTarget, ZebraDef,
    };
    match kind {
        AnalysisKind::CenterOfMass { bodies } => bodies.len() * 16,
        AnalysisKind::Section(_) => size_of::<SectionDef>(),
        AnalysisKind::Zebra(d) => size_of::<ZebraDef>() + d.bodies.len() * 16,
        AnalysisKind::Curvature(d) => size_of::<CurvatureDef>() + d.bodies.len() * 16,
        AnalysisKind::MinRadius(d) => size_of::<MinRadiusDef>() + d.bodies.len() * 16,
        AnalysisKind::Draft(d) => size_of::<DraftDef>() + d.bodies.len() * 16,
        AnalysisKind::Accessibility(d) => size_of::<AccessibilityDef>() + d.bodies.len() * 16,
        AnalysisKind::Isocurve(d) => {
            size_of::<IsocurveDef>()
                + d.targets
                    .iter()
                    .map(|t| {
                        size_of::<SurfaceTarget>()
                            + match t {
                                SurfaceTarget::Face(r) => r.role.len(),
                                SurfaceTarget::Body(_) => 0,
                            }
                    })
                    .sum::<usize>()
        }
        AnalysisKind::CurvatureComb(d) => {
            size_of::<CombAnalysisDef>()
                + d.edges
                    .iter()
                    .map(|e| {
                        size_of::<planora_feature::EdgeRef>() + e.a.role.len() + e.b.role.len()
                    })
                    .sum::<usize>()
        }
    }
}

fn section_bytes(id: &str, p: &PluginSection) -> usize {
    let data = match &p.data {
        SectionData::Loaded { bytes, .. } => bytes.len(),
        SectionData::Damaged { file, hash_hex, .. } => file.len() + hash_hex.len(),
    };
    SECTION_BYTES + id.len() + data
}

/// Geschätzte Größe eines Skizzenentwurfs (Eintrag im Skizzenverlauf, R10), samt Formeln.
pub fn sketch_bytes(sf: &SketchFeature) -> usize {
    size_of::<SketchFeature>() + sf.sketch.name.len() + sketch_data_bytes(sf)
}

fn sketch_data_bytes(sf: &SketchFeature) -> usize {
    sf.sketch.variable_count() * 8
        + (sf.sketch.points().count() + sf.sketch.curves().count()) * 64
        + sf.sketch.constraints().count() * 64
        + sf.copies.len() * 64
        + formulas_bytes(sf.formulas.values())
}

fn formulas_bytes<'a>(texts: impl Iterator<Item = &'a String>) -> usize {
    texts.map(|t| FORMULA_BYTES + t.len()).sum()
}

fn drawing_bytes(d: &Drawing) -> usize {
    size_of::<Drawing>()
        + d.name.len()
        + d.views.len() * size_of::<ViewSpec>()
        + d.dimensions.len() * 256
        + d.balloons.len() * size_of::<Balloon>()
        + 1024
}
