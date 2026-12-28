//! Muster (Rechteckige und Runde Anordnung) mit gehaltenen Exemplaren.
//!
//! Ein Muster steht als eigene Art ([`PatternData`]) in der Skizze. Die Lage jedes Exemplars ist
//! eine reine Funktion der Vorlage und der Musterwerte ([`Sketch::pattern_transforms`]). Die
//! Variablen der Exemplare sind für den Löser Konstanten: keine Spalte, kein Freiheitsgrad. Vor
//! und nach jedem Lauf schreibt [`Sketch::refresh_patterns`] sie neu (Entscheidungen 1, 4 und 5 des
//! Plans Skizzen 5). Ein Muster kann die Skizze so nicht überbestimmen.
//!
//! Die Musterwerte (Anzahl, Abstand, Winkel) sind Maße ohne Zeile
//! ([`ConstraintKind::PatternValue`]); so laufen Liste, Formeln und Rückgängig ohne eigenen Weg.

use crate::constraint::{ConstraintId, ConstraintKind};
use crate::error::SketchError;
use crate::model::{CurveId, CurveKind, MAX_COORD, PointId, Sketch};
use crate::path::{Path, PathPiece, PathRun, chain, path_steps};
use crate::transform::Similarity;
use planora_i18n::tr;
use planora_kernel::Id;
use planora_math::{DMat4, DVec2, DVec3, Frame, TAU};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, TryLockError};

pub type PatternId = Id<PatternData>;

/// Linienzüge der Exemplare je Lage, siehe [`Sketch::pattern_preview`].
pub type PatternPreview = Vec<([i32; 2], Vec<Vec<DVec2>>)>;

/// Höchstzahl der Lagen eines Musters, die Vorlage mitgezählt (Entscheidung 2).
pub const PATTERN_MAX_INSTANCES: usize = 900;
/// Höchstzahl der Kurven aller Exemplare eines Musters.
pub const PATTERN_MAX_CURVES: usize = 3600;
/// So oft löst der Löser höchstens nach, wenn Gruppen Exemplare lesen, deren Lage sich im Lauf
/// geändert hat (Entscheidung 5).
pub(crate) const PATTERN_ROUNDS: usize = 3;

/// Arbeitskopie der Mustervorschau: Die Vorschau legt die Exemplare auf einer Kopie der Skizze an.
/// Die Kopie entsteht nur, wenn sich der Stand ([`Sketch::revision`]) geändert hat; nach jeder
/// Vorschau werden die angehängten Objekte wieder abgeschnitten (Härtung nach Skizzen 5).
#[derive(Default)]
pub(crate) struct PreviewScratch {
    /// Stand der Skizze, von dem die Kopie stammt, und die Kopie.
    copy: Mutex<Option<(u64, Box<Sketch>)>>,
    /// Zahl der Kopien bisher (für Tests).
    clones: AtomicUsize,
}

impl Clone for PreviewScratch {
    /// Eine Kopie der Skizze beginnt ohne Arbeitskopie.
    fn clone(&self) -> Self {
        Self::default()
    }
}

impl std::fmt::Debug for PreviewScratch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PreviewScratch")
    }
}

/// Ergebnis von [`Sketch::refresh_patterns`].
#[derive(Clone, Copy, Debug)]
pub(crate) struct PatternRefresh {
    /// Ein Wert hat sich geändert (dann neuer Stand).
    pub moved: bool,
    /// Die Lage eines lebenden Musters ging nicht (der erste Grund); seine Exemplare stehen noch
    /// an der alten Lage.
    pub failed: Option<PatternProblem>,
}

/// Richtung eines Rechteckmusters: die Achsen der Skizze, eine Linie (folgt ihr) oder, nur als
/// zweite Richtung, senkrecht zur ersten (Fusion; folgt der ersten, auch einer drehenden Linie).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PatternDir {
    SketchX,
    SketchY,
    Line(CurveId),
    /// Die erste Richtung um 90° gegen den Uhrzeigersinn gedreht; nur in `dirs[1]`.
    Perpendicular,
}

/// Feld eines Musterwerts: Anzahl und Abstand je Richtung (Rechteck), Anzahl und Winkel (Kreis),
/// Anzahl, `Spacing1` und Startpunkt (Pfad).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PatternSlot {
    Count1,
    Spacing1,
    Count2,
    Spacing2,
    Count,
    Angle,
    /// Startpunkt auf dem Pfad als Anteil seiner Länge, 0 bis 1.
    Start,
}

impl PatternSlot {
    /// Eine Anzahl (ganzzahlig, 1 bis [`PATTERN_MAX_INSTANCES`])?
    pub fn is_count(self) -> bool {
        matches!(
            self,
            PatternSlot::Count1 | PatternSlot::Count2 | PatternSlot::Count
        )
    }

    /// Ein Abstand (Länge)?
    pub fn is_spacing(self) -> bool {
        matches!(self, PatternSlot::Spacing1 | PatternSlot::Spacing2)
    }

    pub(crate) fn fits(self, kind: &PatternKind) -> bool {
        match kind {
            PatternKind::Rect { .. } => matches!(
                self,
                PatternSlot::Count1
                    | PatternSlot::Spacing1
                    | PatternSlot::Count2
                    | PatternSlot::Spacing2
            ),
            PatternKind::Circular { mode, .. } => {
                self == PatternSlot::Count
                    || (self == PatternSlot::Angle && *mode != CircularMode::Full)
            }
            PatternKind::Path { .. } => matches!(
                self,
                PatternSlot::Count | PatternSlot::Spacing1 | PatternSlot::Start
            ),
        }
    }
}

/// Art des Kreismusters: voller Umlauf, Winkel ab der Vorlage, Winkel symmetrisch zur Vorlage.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CircularMode {
    Full,
    Angle,
    Symmetric,
}

/// Art eines Musters. `extent`: der Wert ist die Gesamtlänge statt des Abstands; `symmetric`:
/// Exemplare zu beiden Seiten der Vorlage, die Anzahl zählt je Seite einschließlich Vorlage (auf
/// einem Pfad zählt sie wie im Modell insgesamt).
#[derive(Clone, Debug, PartialEq)]
pub enum PatternKind {
    Rect {
        dirs: [PatternDir; 2],
        extent: [bool; 2],
        symmetric: [bool; 2],
    },
    Circular {
        center: PointId,
        mode: CircularMode,
    },
    Path {
        /// Verbundene Kurven; die Laufrichtung folgt der ersten.
        curves: Vec<CurveId>,
        extent: bool,
        symmetric: bool,
        /// Läuft gegen die Richtung der ersten Kurve.
        flip: bool,
        /// Die Exemplare drehen sich mit dem Pfad.
        along: bool,
    },
}

impl PatternKind {
    /// Kurven, nach denen sich das Muster richtet: Richtungslinien oder der Pfad.
    pub fn guides(&self) -> Vec<CurveId> {
        match self {
            PatternKind::Rect { dirs, .. } => {
                let line = |d: &PatternDir| match d {
                    PatternDir::Line(l) => Some(*l),
                    _ => None,
                };
                dirs.iter().filter_map(line).collect()
            }
            PatternKind::Circular { .. } => Vec::new(),
            PatternKind::Path { curves, .. } => curves.clone(),
        }
    }

    pub fn center(&self) -> Option<PointId> {
        match self {
            PatternKind::Circular { center, .. } => Some(*center),
            _ => None,
        }
    }
}

/// Ein Muster auf einem Pfad vor einer Änderung an dessen Kurven
/// ([`Sketch::pattern_paths_at`]).
pub(crate) struct PathBefore {
    id: PatternId,
    /// Alle geänderten Kurven liegen auf dem Pfad (sonst gehören neue Stücke nicht dazu).
    whole: bool,
    ends: Option<[DVec3; 2]>,
    closed: bool,
}

/// Ein Exemplar an der Lage `at`: Punkte parallel zu `PatternData::source_points`, Kurven
/// parallel zu `PatternData::sources`.
#[derive(Clone, Debug, PartialEq)]
pub struct PatternInstance {
    pub at: [i32; 2],
    pub points: Vec<PointId>,
    pub curves: Vec<CurveId>,
}

/// Ein Muster in der Skizze.
#[derive(Clone, Debug, PartialEq)]
pub struct PatternData {
    pub kind: PatternKind,
    pub sources: Vec<CurveId>,
    /// Alle Punkte der Vorlagen, ohne Doppelte, in der Reihenfolge der Kurven.
    pub source_points: Vec<PointId>,
    /// Die Musterwerte (`ConstraintKind::PatternValue`).
    pub values: Vec<ConstraintId>,
    /// Ohne Vorlage und ohne abgewählte Lagen.
    pub instances: Vec<PatternInstance>,
    pub suppressed: Vec<[i32; 2]>,
    pub(crate) alive: bool,
}

/// Was ein Muster werden soll. `values`: die Abstände (oder Gesamtlängen) je Richtung, beim
/// Kreismuster `[Winkel, 0]`, auf einem Pfad `[Abstand, Startpunkt]`; `counts[1]` zählt nur beim
/// Rechteckmuster.
#[derive(Clone, Debug, PartialEq)]
pub struct PatternPlan {
    pub kind: PatternKind,
    pub sources: Vec<CurveId>,
    pub counts: [u32; 2],
    pub values: [f64; 2],
    pub suppressed: Vec<[i32; 2]>,
}

/// Was [`Sketch::edit_pattern`] oder das Angleichen an eine neue Anzahl geändert hat:
/// angelegte und entfernte Exemplare und die Abhängigkeiten, die mit entfernten Exemplaren
/// entfallen sind (Meldung `sketch-pattern-dropped`).
#[derive(Clone, Debug, PartialEq, Default)]
pub struct PatternEdit {
    pub added: usize,
    pub removed: usize,
    pub dropped_constraints: usize,
}

impl PatternPlan {
    /// Der Plan mit dem Wert `v` im Feld `slot`; eine Anzahl wird gerundet (auf 0 bis
    /// `u32::MAX` begrenzt). Auch für die Felder des Musterwerkzeugs.
    pub fn with_value(mut self, slot: PatternSlot, v: f64) -> PatternPlan {
        let count = v.round().clamp(0.0, u32::MAX as f64) as u32;
        match slot {
            PatternSlot::Count1 | PatternSlot::Count => self.counts[0] = count,
            PatternSlot::Count2 => self.counts[1] = count,
            PatternSlot::Spacing1 | PatternSlot::Angle => self.values[0] = v,
            PatternSlot::Spacing2 | PatternSlot::Start => self.values[1] = v,
        }
        self
    }
}

/// Warum ein Muster nicht geht.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PatternProblem {
    /// Keine, doppelte oder gelöschte Vorlagen, oder Anzahl 0.
    Empty,
    /// Mehr als [`PATTERN_MAX_INSTANCES`] Lagen oder [`PATTERN_MAX_CURVES`] Kurven.
    TooMany,
    /// Abstand oder Winkel null, nicht endlich oder zu groß; Schritt null.
    ZeroStep,
    /// Richtungslinie oder Mitte fehlt oder ist entartet.
    BadDirection,
    /// Die Kurven des Pfads hängen nicht zusammen oder haben keine Länge.
    BadPath,
    /// Der Startpunkt liegt nicht auf dem Pfad.
    BadStart,
    /// Der Abstand zählt ab dem Anfang des Pfads und endet vor dem Startpunkt.
    BeforeStart,
    /// Eine Kurve ist zugleich Pfad und Vorlage.
    PathIsSource,
    /// Beide Richtungen eines Rechteckmusters sind parallel: Das Gitter hat keine Fläche.
    ParallelDirections,
    /// Ein Exemplar soll Vorlage, Richtungslinie oder Mitte sein.
    InstanceAsSource,
    /// Eine Abhängigkeit verbindet Vorlage, Richtung oder Mitte mit einem eigenen Exemplar.
    Cycle,
    /// Eine (nicht interne) Abhängigkeit liest nur Exemplare: Sie hätte keine Wirkung, weil
    /// Exemplare der Vorlage folgen (Schlusskorrektur I1). Maße werden stattdessen anzeigend.
    InstanceOnly,
    /// Ein fester Spline soll Vorlage sein: Er hat keine Kopie (Skizzen 7).
    FixedSpline,
    /// Eine erzeugte Kurve eines Textes soll Vorlage sein (Spec E).
    Text,
    /// Eine Vorlage oder Richtungslinie ist eine 3D-Kurve (Skizzen 10).
    NotIn3d,
}

impl PatternProblem {
    /// Id der Meldung in den Sprachdateien. Nur [`PatternProblem::TooMany`] braucht Werte
    /// (`max` = [`PATTERN_MAX_INSTANCES`], `curves` = [`PATTERN_MAX_CURVES`]). Damit kann die
    /// Oberfläche den Grund als Schlüssel halten, der mit der Sprache wechselt (Reste von Punkt 8).
    pub fn key(self) -> &'static str {
        match self {
            PatternProblem::Empty => "sketch-pattern-empty",
            PatternProblem::TooMany => "sketch-pattern-too-many",
            PatternProblem::ZeroStep => "sketch-pattern-zero-step",
            PatternProblem::BadDirection => "sketch-pattern-direction",
            PatternProblem::BadPath => "sketch-pattern-path",
            PatternProblem::BadStart => "sketch-pattern-start",
            PatternProblem::BeforeStart => "sketch-pattern-before-start",
            PatternProblem::PathIsSource => "sketch-pattern-path-source",
            PatternProblem::ParallelDirections => "sketch-pattern-grid-parallel",
            PatternProblem::InstanceAsSource => "sketch-pattern-instance-source",
            PatternProblem::Cycle => "sketch-pattern-cycle",
            PatternProblem::InstanceOnly => "sketch-pattern-instance-only",
            PatternProblem::FixedSpline => "sketch-fixed-spline-no-copy",
            PatternProblem::Text => "sketch-text-no-pattern",
            PatternProblem::NotIn3d => "sketch-err-tool-not-in-3d",
        }
    }

    /// Meldung für die Oberfläche.
    pub fn message(self) -> String {
        match self {
            PatternProblem::TooMany => tr!(
                "sketch-pattern-too-many",
                max = PATTERN_MAX_INSTANCES.to_string(),
                curves = PATTERN_MAX_CURVES.to_string()
            ),
            other => planora_i18n::t(other.key()),
        }
    }

    /// Der Fehler, mit dem [`Sketch::add_pattern`] und [`Sketch::add_constraint`] ablehnen.
    pub fn error(self) -> SketchError {
        match self {
            PatternProblem::ZeroStep
            | PatternProblem::BadDirection
            | PatternProblem::BadPath
            | PatternProblem::ParallelDirections => SketchError::Degenerate(self.message()),
            _ => SketchError::InvalidInput(self.message()),
        }
    }
}

/// Die Punkte der Kurven `curves` ohne Doppelte, in der Reihenfolge der Kurven.
fn points_of(sk: &Sketch, curves: &[CurveId]) -> Vec<PointId> {
    let mut out: Vec<PointId> = Vec::new();
    for &c in curves {
        for p in sk.curves[c].kind.points() {
            if !out.contains(&p) {
                out.push(p);
            }
        }
    }
    out
}

/// Die Umkehrung von `t`: `t.apply(inverse(t, p)) = p`.
fn inverse_apply(t: &Similarity, p: DVec2) -> DVec2 {
    let v = (p - t.base - t.offset) / t.factor;
    let (sin, cos) = (-t.angle).sin_cos();
    t.base + DVec2::new(v.x * cos - v.y * sin, v.x * sin + v.y * cos)
}

/// Eine Bewegung in der Skizzenebene als Ähnlichkeit.
fn in_plane(m: &DMat4) -> Similarity {
    let mut t = Similarity::identity(DVec2::ZERO);
    t.offset = m.w_axis.truncate().truncate();
    t.angle = m.x_axis.y.atan2(m.x_axis.x);
    t
}

/// Die Musterwerte eines Plans: bei „Voll“ ohne Winkel, beim Rechteck auch Anzahl und Abstand
/// der zweiten Richtung bei Anzahl 1.
fn pattern_slots(plan: &PatternPlan) -> Vec<(PatternSlot, f64)> {
    let count = |n: u32| f64::from(n);
    match plan.kind {
        PatternKind::Rect { .. } => vec![
            (PatternSlot::Count1, count(plan.counts[0])),
            (PatternSlot::Spacing1, plan.values[0]),
            (PatternSlot::Count2, count(plan.counts[1])),
            (PatternSlot::Spacing2, plan.values[1]),
        ],
        PatternKind::Circular {
            mode: CircularMode::Full,
            ..
        } => vec![(PatternSlot::Count, count(plan.counts[0]))],
        PatternKind::Circular { .. } => vec![
            (PatternSlot::Count, count(plan.counts[0])),
            (PatternSlot::Angle, plan.values[0]),
        ],
        PatternKind::Path { .. } => vec![
            (PatternSlot::Count, count(plan.counts[0])),
            (PatternSlot::Spacing1, plan.values[0]),
            (PatternSlot::Start, plan.values[1]),
        ],
    }
}

/// Die Abwahl eines Plans, wie sie gespeichert wird: nur Lagen des Gitters, ohne Doppelte, in der
/// Reihenfolge des Plans.
fn suppressed_in(plan: &PatternPlan, lattice: &[([i32; 2], Similarity)]) -> Vec<[i32; 2]> {
    let mut out: Vec<[i32; 2]> = Vec::new();
    for at in &plan.suppressed {
        if lattice.iter().any(|(x, _)| x == at) && !out.contains(at) {
            out.push(*at);
        }
    }
    out
}

impl Sketch {
    /// Ein lebendes Muster.
    pub fn pattern(&self, id: PatternId) -> Option<&PatternData> {
        self.patterns.get(id).filter(|d| d.alive)
    }

    /// Alle lebenden Muster.
    pub fn patterns(&self) -> impl Iterator<Item = (PatternId, &PatternData)> {
        self.patterns.iter().filter(|(_, d)| d.alive)
    }

    /// Steht in der Skizze eine Anordnung auf einem Pfad? Auch eine aufgelöste zählt, sie steht
    /// weiter in der Datei.
    pub fn uses_path_patterns(&self) -> bool {
        let mut all = self.patterns.iter();
        all.any(|(_, d)| matches!(d.kind, PatternKind::Path { .. }))
    }

    pub fn pattern_count(&self) -> usize {
        self.patterns().count()
    }

    /// Das Muster, zu dem die Kurve gehört: als Vorlage (`None`) oder als Exemplar an der Lage.
    pub fn pattern_of_curve(&self, c: CurveId) -> Option<(PatternId, Option<[i32; 2]>)> {
        self.patterns().find_map(|(id, d)| {
            if d.sources.contains(&c) {
                return Some((id, None));
            }
            d.instances
                .iter()
                .find(|i| i.curves.contains(&c))
                .map(|i| (id, Some(i.at)))
        })
    }

    /// Lagen der Exemplare: je Lage die Ähnlichkeit, die die Vorlage dorthin bringt. Ohne die
    /// Vorlage und ohne abgewählte Lagen. Rein; dieselbe Rechnung für Vorschau, Anlegen und
    /// Nachführen.
    pub fn pattern_transforms(
        &self,
        plan: &PatternPlan,
    ) -> Result<Vec<([i32; 2], Similarity)>, PatternProblem> {
        self.check_pattern_refs(plan)?;
        let mut all = self.pattern_lattice(plan)?;
        all.retain(|(at, _)| !plan.suppressed.contains(at));
        Ok(all)
    }

    /// Linienzüge der Exemplare je Lage (wie [`Sketch::curve_polyline`]), aus derselben Rechnung
    /// wie [`Sketch::add_pattern`]: Die Exemplare werden auf einer Kopie angelegt. Fehler wie
    /// `add_pattern`: ein [`PatternProblem`] als [`PatternProblem::error`], sonst der Fehler beim
    /// Anlegen eines Exemplars (etwa Koordinaten über `MAX_COORD`).
    pub fn pattern_preview(
        &self,
        plan: &PatternPlan,
        steps_per_turn: usize,
    ) -> Result<PatternPreview, SketchError> {
        let plan = &self.with_handle_sources(plan);
        let transforms = self
            .pattern_transforms(plan)
            .map_err(PatternProblem::error)?;
        // Die Arbeitskopie gilt, solange sich der Stand nicht ändert; sonst neu kopieren. Ist sie
        // gerade in Gebrauch (eine zweite Vorschau aus einem anderen Faden), eine eigene Kopie.
        let mut slot = match self.preview_scratch.copy.try_lock() {
            Ok(slot) => slot,
            // Brach eine Vorschau ab, ist die Kopie womöglich nicht zurückgeschnitten: verwerfen.
            Err(TryLockError::Poisoned(e)) => {
                let mut slot = e.into_inner();
                *slot = None;
                slot
            }
            Err(TryLockError::WouldBlock) => {
                self.preview_scratch.clones.fetch_add(1, Ordering::Relaxed);
                return self.preview_on(&mut self.clone(), plan, &transforms, steps_per_turn);
            }
        };
        let s = match &mut *slot {
            Some((revision, s)) if *revision == self.revision() => s,
            _ => {
                self.preview_scratch.clones.fetch_add(1, Ordering::Relaxed);
                &mut slot.insert((self.revision(), Box::new(self.clone()))).1
            }
        };
        // Name und Haken „3D-Skizze“ sind offene Felder und ändern den Stand nicht.
        s.name.clone_from(&self.name);
        s.three_d = self.three_d;
        let mark = s.append_mark();
        let out = self.preview_on(s, plan, &transforms, steps_per_turn);
        s.cut_back(mark);
        debug_assert!(
            s.to_data() == self.to_data(),
            "preview scratch differs from the sketch after cutting back"
        );
        out
    }

    /// Legt die Exemplare auf der Kopie `s` an und liefert ihre Linienzüge.
    fn preview_on(
        &self,
        s: &mut Sketch,
        plan: &PatternPlan,
        transforms: &[([i32; 2], Similarity)],
        steps_per_turn: usize,
    ) -> Result<PatternPreview, SketchError> {
        let source_points = points_of(s, &plan.sources);
        let parts = self.handle_curves();
        let mut out = Vec::with_capacity(transforms.len());
        for (at, t) in transforms {
            let inst = s.add_instance(&plan.sources, &source_points, *at, t)?;
            // Griffe gehören zum Exemplar, aber nicht in die Vorschau.
            let lines = inst
                .curves
                .iter()
                .zip(&plan.sources)
                .filter(|(_, source)| !parts.contains(source))
                .filter_map(|(&c, _)| s.curve_polyline(c, steps_per_turn))
                .collect();
            out.push((*at, lines));
        }
        Ok(out)
    }

    /// Legt das Muster an: Kopien an den Lagen aus [`Sketch::pattern_transforms`], je Wert ein
    /// `PatternValue` (bei „Voll“ ohne Winkel; Anzahl und Abstand der zweiten Richtung auch bei
    /// Anzahl 1), dann einmal lösen. Bei einem Fehler bleibt die Skizze unverändert.
    pub fn add_pattern(&mut self, plan: &PatternPlan) -> Result<PatternId, SketchError> {
        let plan = &self.with_handle_sources(plan);
        let transforms = self
            .pattern_transforms(plan)
            .map_err(PatternProblem::error)?;
        let lattice = self.pattern_lattice(plan).map_err(PatternProblem::error)?;
        let suppressed = suppressed_in(plan, &lattice);
        self.atomically(|s| {
            let source_points = points_of(s, &plan.sources);
            let mut instances = Vec::with_capacity(transforms.len());
            for (at, t) in &transforms {
                instances.push(s.add_instance(&plan.sources, &source_points, *at, t)?);
            }
            let id = s.patterns.push(PatternData {
                kind: plan.kind.clone(),
                sources: plan.sources.clone(),
                source_points,
                values: Vec::new(),
                instances,
                suppressed,
                alive: true,
            });
            for (slot, v) in pattern_slots(plan) {
                let c = s.push_pattern_value(ConstraintKind::PatternValue(id, slot, v))?;
                s.patterns[id].values.push(c);
            }
            s.touch_structure();
            s.solve();
            Ok(id)
        })
    }

    /// Wie oft [`Sketch::pattern_preview`] die Skizze bisher kopiert hat (nur für Tests).
    #[doc(hidden)]
    pub fn preview_clones(&self) -> usize {
        self.preview_scratch.clones.load(Ordering::Relaxed)
    }

    /// Der Plan mit den Griffen der Vorlagen als weiteren Vorlagen (und dem Spline eines gewählten
    /// Griffs): So gehören ihre Kopien zum Exemplar, und dessen Kurven passen weiter zu den Vorlagen.
    fn with_handle_sources(&self, plan: &PatternPlan) -> PatternPlan {
        let mut out = plan.clone();
        out.sources = self.with_handle_family(&plan.sources);
        out
    }

    /// Der gespeicherte Wert eines lebenden Musters im Feld `slot`.
    pub(crate) fn pattern_value(&self, id: PatternId, slot: PatternSlot) -> Option<f64> {
        self.pattern(id)?
            .values
            .iter()
            .find_map(|&c| match self.constraints.get(c)?.kind {
                ConstraintKind::PatternValue(_, x, v) if x == slot => Some(v),
                _ => None,
            })
    }

    /// Der Plan eines lebenden Musters aus seinen gespeicherten Werten (das Werkzeug bearbeitet
    /// ihn und gibt ihn an [`Sketch::edit_pattern`]).
    pub fn pattern_plan(&self, id: PatternId) -> Option<PatternPlan> {
        let d = self.pattern(id)?;
        let value = |slot: PatternSlot| self.pattern_value(id, slot);
        let count = |v: f64| {
            if v.is_finite() && v >= 0.0 {
                v.round().min(u32::MAX as f64) as u32
            } else {
                0
            }
        };
        let (counts, values) = match d.kind {
            PatternKind::Rect { .. } => (
                [
                    count(value(PatternSlot::Count1)?),
                    count(value(PatternSlot::Count2)?),
                ],
                [value(PatternSlot::Spacing1)?, value(PatternSlot::Spacing2)?],
            ),
            PatternKind::Circular { mode, .. } => (
                [count(value(PatternSlot::Count)?), 1],
                [
                    if mode == CircularMode::Full {
                        0.0
                    } else {
                        value(PatternSlot::Angle)?
                    },
                    0.0,
                ],
            ),
            PatternKind::Path { .. } => (
                [count(value(PatternSlot::Count)?), 1],
                [value(PatternSlot::Spacing1)?, value(PatternSlot::Start)?],
            ),
        };
        Some(PatternPlan {
            kind: d.kind.clone(),
            sources: self.without_handle_parts(&d.sources),
            counts,
            values,
            suppressed: d.suppressed.clone(),
        })
    }

    /// Schreibt die Variablen aller Exemplare aus der aktuellen Vorlage und den Musterwerten neu.
    /// Exemplare, Vorlagen und Punkte, die nicht mehr leben oder deren Art nicht mehr passt,
    /// bleiben, wie sie sind; ebenso Muster, deren Lage gerade nicht geht (etwa eine
    /// Richtungslinie der Länge null): Das sagt [`PatternRefresh::failed`], damit kein Exemplar
    /// still überholt bleibt.
    pub(crate) fn refresh_patterns(&mut self) -> PatternRefresh {
        let ids: Vec<PatternId> = self.patterns().map(|(id, _)| id).collect();
        let mut writes: Vec<(usize, f64)> = Vec::new();
        let mut failed = None;
        for id in ids {
            let Some(plan) = self.pattern_plan(id) else {
                continue;
            };
            let lattice = match self.pattern_lattice(&plan) {
                Ok(lattice) => lattice,
                Err(problem) => {
                    failed.get_or_insert(problem);
                    continue;
                }
            };
            let lattice: HashMap<[i32; 2], Similarity> = lattice.into_iter().collect();
            let d = &self.patterns[id];
            for inst in &d.instances {
                let Some(t) = lattice.get(&inst.at) else {
                    continue;
                };
                for (&q, &p) in inst.points.iter().zip(&d.source_points) {
                    if !(self.points[q].alive && self.points[p].alive) {
                        continue;
                    }
                    let to = t.apply(self.pos(p));
                    writes.push((self.points[q].x, to.x));
                    writes.push((self.points[q].y, to.y));
                }
                for (&c, &src) in inst.curves.iter().zip(&d.sources) {
                    if !(self.curves[c].alive && self.curves[src].alive) {
                        continue;
                    }
                    match (&self.curves[src].kind, &self.curves[c].kind) {
                        (
                            CurveKind::Circle { radius: from, .. },
                            CurveKind::Circle { radius: to, .. },
                        ) => writes.push((*to, self.vars[*from] * t.factor)),
                        (
                            CurveKind::Ellipse {
                                ax, ay, minor: mi, ..
                            }
                            | CurveKind::EllipticArc {
                                ax, ay, minor: mi, ..
                            },
                            CurveKind::Ellipse {
                                ax: bx,
                                ay: by,
                                minor: mj,
                                ..
                            }
                            | CurveKind::EllipticArc {
                                ax: bx,
                                ay: by,
                                minor: mj,
                                ..
                            },
                        ) => {
                            let a = t.linear(DVec2::new(self.vars[*ax], self.vars[*ay]));
                            writes.push((*bx, a.x));
                            writes.push((*by, a.y));
                            writes.push((*mj, self.vars[*mi] * t.factor));
                        }
                        _ => {}
                    }
                }
            }
        }
        let mut changed = false;
        for (v, x) in writes {
            if self.vars[v].to_bits() != x.to_bits() {
                self.vars[v] = x;
                changed = true;
            }
        }
        if changed {
            self.touch_values();
        }
        PatternRefresh {
            moved: changed,
            failed,
        }
    }

    /// Die Variablen aller lebenden Exemplare (Punkte, Radien, Halbachsen): für den Löser
    /// Konstanten.
    pub(crate) fn pattern_vars(&self) -> HashSet<usize> {
        let mut out = HashSet::new();
        for (_, d) in self.patterns() {
            for inst in &d.instances {
                for &q in &inst.points {
                    if self.points[q].alive {
                        out.extend([self.points[q].x, self.points[q].y]);
                    }
                }
                for &c in &inst.curves {
                    if self.curves[c].alive {
                        out.extend(crate::solver::own_vars(&self.curves[c].kind));
                    }
                }
            }
        }
        out
    }

    /// Eingänge und Ausgänge eines lebenden Musters als Variablen: Vorlagen (Punkte und eigene
    /// Variablen), Richtungslinien und Mitte; die Variablen seiner Exemplare.
    pub(crate) fn pattern_io(&self, id: PatternId) -> (HashSet<usize>, HashSet<usize>) {
        let d = &self.patterns[id];
        let mut inputs = HashSet::new();
        let point = |p: PointId, set: &mut HashSet<usize>| {
            set.extend([self.points[p].x, self.points[p].y]);
        };
        for &p in &d.source_points {
            point(p, &mut inputs);
        }
        for &c in &d.sources {
            inputs.extend(crate::solver::own_vars(&self.curves[c].kind));
        }
        for c in d.kind.guides() {
            for p in self.curves[c].kind.points() {
                point(p, &mut inputs);
            }
            inputs.extend(crate::solver::own_vars(&self.curves[c].kind));
        }
        if let Some(center) = d.kind.center() {
            point(center, &mut inputs);
        }
        let mut outputs = HashSet::new();
        for inst in &d.instances {
            for &q in &inst.points {
                point(q, &mut outputs);
            }
            for &c in &inst.curves {
                outputs.extend(crate::solver::own_vars(&self.curves[c].kind));
            }
        }
        (inputs, outputs)
    }

    /// Ist `p` Punkt eines Exemplars? Dann sein Vorlagenpunkt und die Lage des Exemplars.
    pub(crate) fn instance_source_point(&self, p: PointId) -> Option<(PointId, Similarity)> {
        let (id, inst, k) = self.patterns().find_map(|(id, d)| {
            d.instances.iter().find_map(|inst| {
                inst.points
                    .iter()
                    .position(|&q| q == p)
                    .map(|k| (id, inst.at, k))
            })
        })?;
        let plan = self.pattern_plan(id)?;
        let (_, t) = self
            .pattern_lattice(&plan)
            .ok()?
            .into_iter()
            .find(|(at, _)| *at == inst)?;
        Some((self.patterns[id].source_points[k], t))
    }

    /// Ist `c` Kurve eines Exemplars? Dann ihre Vorlage.
    pub(crate) fn instance_source_curve(&self, c: CurveId) -> Option<CurveId> {
        self.patterns().find_map(|(_, d)| {
            d.instances.iter().find_map(|inst| {
                inst.curves
                    .iter()
                    .position(|&x| x == c)
                    .map(|k| d.sources[k])
            })
        })
    }

    /// Ziel für die Vorlage, wenn ein Exemplarpunkt nach `target` gezogen wird: die Umkehrung
    /// der Lage des Exemplars (Zug am Exemplar bewegt die Vorlage, **Annahme**).
    pub(crate) fn instance_drag_target(
        &self,
        p: PointId,
        target: DVec2,
    ) -> Option<(PointId, DVec2)> {
        // Ist der Vorlagenpunkt gelöscht, zieht der Zug den Punkt selbst.
        let (source, t) = self
            .instance_source_point(p)
            .filter(|(s, _)| self.points[*s].alive)?;
        Some((source, inverse_apply(&t, target)))
    }

    /// Vorlagen vorhanden, lebend, ohne Doppelte; keine erzeugte Kurve eines Textes als Vorlage oder
    /// Richtungslinie (Spec E, wie die Spiegelachse); kein Exemplar als Vorlage, Richtungslinie oder
    /// Mitte.
    fn check_pattern_refs(&self, plan: &PatternPlan) -> Result<(), PatternProblem> {
        if plan.sources.is_empty() {
            return Err(PatternProblem::Empty);
        }
        for (i, &c) in plan.sources.iter().enumerate() {
            if self.check_curve(c).is_err() || plan.sources[..i].contains(&c) {
                return Err(PatternProblem::Empty);
            }
            if self.refuse_fixed_spline(c).is_err() {
                return Err(PatternProblem::FixedSpline);
            }
        }
        // Richtungslinie oder Mitte an einem Buchstaben: Sie hält der Text, nicht das Muster.
        let (guides, center) = (plan.kind.guides(), plan.kind.center());
        let glyph_ref = self.has_glyph(&guides) || center.is_some_and(|p| self.is_text_point(p));
        if let PatternKind::Path { curves, .. } = &plan.kind
            && curves.iter().any(|c| plan.sources.contains(c))
        {
            return Err(PatternProblem::PathIsSource);
        }
        if self.has_glyph(&plan.sources) || glyph_ref {
            return Err(PatternProblem::Text);
        }
        if plan
            .sources
            .iter()
            .chain(&guides)
            .any(|&c| self.is_3d_curve(c))
        {
            return Err(PatternProblem::NotIn3d);
        }
        let mut curves: HashSet<CurveId> = HashSet::new();
        let mut points: HashSet<PointId> = HashSet::new();
        for (_, d) in self.patterns() {
            for inst in &d.instances {
                curves.extend(inst.curves.iter().copied());
                points.extend(inst.points.iter().copied());
            }
        }
        let instance_curve = plan.sources.iter().any(|c| curves.contains(c))
            || points_of(self, &plan.sources)
                .iter()
                .any(|p| points.contains(p));
        let instance_ref = guides.iter().any(|c| curves.contains(c))
            || center.is_some_and(|p| points.contains(&p));
        if instance_curve || instance_ref {
            return Err(PatternProblem::InstanceAsSource);
        }
        Ok(())
    }

    /// Einheitsvektor einer Richtung zum Zeitpunkt der Rechnung.
    fn pattern_dir(&self, dir: PatternDir) -> Result<DVec2, PatternProblem> {
        match dir {
            PatternDir::SketchX => Ok(DVec2::X),
            PatternDir::SketchY => Ok(DVec2::Y),
            // Braucht die erste Richtung; `pattern_lattice` dreht sie.
            PatternDir::Perpendicular => Err(PatternProblem::BadDirection),
            PatternDir::Line(l) => {
                let Some(CurveKind::Line { a, b }) = self.curve(l).map(|c| &c.kind) else {
                    return Err(PatternProblem::BadDirection);
                };
                let d = self.pos(*b) - self.pos(*a);
                let len = d.length();
                if len.is_finite() && len > self.tol.linear {
                    Ok(d / len)
                } else {
                    Err(PatternProblem::BadDirection)
                }
            }
        }
    }

    /// Alle Lagen außer der Vorlage, auch abgewählte (Entscheidung 4). Prüft Anzahl, Werte und
    /// Richtungen, nicht die Vorlagen.
    pub(crate) fn pattern_lattice(
        &self,
        plan: &PatternPlan,
    ) -> Result<Vec<([i32; 2], Similarity)>, PatternProblem> {
        let tol = self.tol;
        let count = |n: u32| -> Result<i32, PatternProblem> {
            if n == 0 {
                Err(PatternProblem::Empty)
            } else if n as usize > PATTERN_MAX_INSTANCES {
                Err(PatternProblem::TooMany)
            } else {
                Ok(n as i32)
            }
        };
        let too_many = |positions: usize| {
            positions > PATTERN_MAX_INSTANCES
                || (positions - 1) * plan.sources.len() > PATTERN_MAX_CURVES
        };
        let mut out = Vec::new();
        match &plan.kind {
            &PatternKind::Rect {
                dirs,
                extent,
                symmetric,
            } => {
                let n = [count(plan.counts[0])?, count(plan.counts[1])?];
                let lo = [0, 1].map(|k| if symmetric[k] { -(n[k] - 1) } else { 0 });
                let hi = [n[0] - 1, n[1] - 1];
                let positions = (0..2)
                    .map(|k| (hi[k] - lo[k] + 1) as usize)
                    .product::<usize>();
                if too_many(positions) {
                    return Err(PatternProblem::TooMany);
                }
                let mut step = [DVec2::ZERO; 2];
                let mut unit = [DVec2::ZERO; 2];
                for k in 0..2 {
                    let v = plan.values[k];
                    if !(v.is_finite() && v.abs() > tol.linear && v.abs() <= MAX_COORD) {
                        return Err(PatternProblem::ZeroStep);
                    }
                    let s = if extent[k] {
                        if n[k] > 1 {
                            v / f64::from(n[k] - 1)
                        } else {
                            0.0
                        }
                    } else {
                        v
                    };
                    if n[k] > 1 && s.abs() <= tol.linear {
                        return Err(PatternProblem::ZeroStep);
                    }
                    unit[k] = match (k, dirs[k]) {
                        (1, PatternDir::Perpendicular) => unit[0].perp(),
                        _ => self.pattern_dir(dirs[k])?,
                    };
                    step[k] = unit[k] * s;
                }
                if hi[0] > lo[0] && hi[1] > lo[1] && unit[0].perp_dot(unit[1]).abs() <= tol.angular
                {
                    return Err(PatternProblem::ParallelDirections);
                }
                for j in lo[1]..=hi[1] {
                    for i in lo[0]..=hi[0] {
                        if (i, j) == (0, 0) {
                            continue;
                        }
                        let mut t = Similarity::identity(DVec2::ZERO);
                        t.offset = step[0] * f64::from(i) + step[1] * f64::from(j);
                        out.push(([i, j], t));
                    }
                }
            }
            &PatternKind::Circular { center, mode } => {
                if self.check_point(center).is_err() {
                    return Err(PatternProblem::BadDirection);
                }
                let n = count(plan.counts[0])?;
                let symmetric = mode == CircularMode::Symmetric;
                let positions = if symmetric { 2 * n - 1 } else { n } as usize;
                if too_many(positions) {
                    return Err(PatternProblem::TooMany);
                }
                let step = if mode == CircularMode::Full {
                    TAU / f64::from(n)
                } else {
                    let theta = plan.values[0];
                    if !(theta.is_finite()
                        && theta.abs() > tol.angular
                        && theta.abs() <= TAU + tol.angular)
                    {
                        return Err(PatternProblem::ZeroStep);
                    }
                    // Ein voller Umlauf gilt wie „Voll“, sonst läge das letzte Exemplar auf der
                    // Vorlage (Annahme); symmetrisch dann gleichmäßig über alle 2n − 1 Lagen.
                    let full = theta.abs() >= TAU - tol.angular;
                    match (full, symmetric) {
                        (true, false) => theta.signum() * TAU / f64::from(n),
                        (true, true) => theta.signum() * TAU / f64::from(2 * n - 1),
                        (false, _) if n == 1 => 0.0,
                        (false, false) => theta / f64::from(n - 1),
                        (false, true) => 0.5 * theta / f64::from(n - 1),
                    }
                };
                if n > 1 && step.abs() <= tol.angular {
                    return Err(PatternProblem::ZeroStep);
                }
                let c = self.pos(center);
                let lo = if symmetric { -(n - 1) } else { 0 };
                for k in lo..n {
                    if k == 0 {
                        continue;
                    }
                    let mut t = Similarity::identity(c);
                    t.angle = step * f64::from(k);
                    out.push(([k, 0], t));
                }
            }
            PatternKind::Path {
                curves,
                extent,
                symmetric,
                flip,
                along,
            } => {
                let n = count(plan.counts[0])?;
                if too_many(n as usize) {
                    return Err(PatternProblem::TooMany);
                }
                let [value, start] = plan.values;
                if !(value.is_finite() && value > tol.linear && value <= MAX_COORD) {
                    return Err(PatternProblem::ZeroStep);
                }
                if !(0.0..=1.0).contains(&start) {
                    return Err(PatternProblem::BadStart);
                }
                let path = self.pattern_path(curves, *flip)?;
                let run = PathRun {
                    start,
                    along: *along,
                    near: self.middle_of(&plan.sources),
                };
                let span = run.span(&path, value);
                if span <= tol.linear {
                    return Err(PatternProblem::BeforeStart);
                }
                let steps = path_steps(n as u32, span, *extent, *symmetric);
                if steps.windows(2).any(|w| w[1].1 - w[0].1 <= tol.linear) {
                    return Err(PatternProblem::ZeroStep);
                }
                for (k, s) in steps.into_iter().filter(|(k, _)| *k != 0) {
                    out.push(([k, 0], in_plane(&run.motion(&path, s))));
                }
            }
        }
        Ok(out)
    }

    /// Der Pfad aus den Kurven in seiner Laufrichtung.
    pub fn pattern_path(&self, curves: &[CurveId], flip: bool) -> Result<Path, PatternProblem> {
        let pieces: Option<Vec<PathPiece>> = curves
            .iter()
            .map(|&c| self.path_piece(c, &Frame::WORLD))
            .collect();
        let tol = self.tol.linear;
        let path = pieces
            .and_then(|p| chain(p, |p| (p.start(), p.end()), PathPiece::reversed, tol))
            .and_then(|p| Path::new(p, tol))
            .ok_or(PatternProblem::BadPath)?;
        Ok(if flip { path.reversed() } else { path })
    }

    /// Mitte der gemeinsamen Hülle der Kurven.
    pub fn middle_of(&self, curves: &[CurveId]) -> DVec3 {
        let boxes = curves.iter().filter_map(|&c| Some(self.geom(c)?.bbox()));
        boxes
            .reduce(|(a, b), (c, d)| (a.min(c), b.max(d)))
            .map_or(DVec3::ZERO, |(lo, hi)| ((lo + hi) * 0.5).extend(0.0))
    }

    /// Legt ein Exemplar an der Lage `t` an: neue Punkte zu `source_points`, Kopien der Kurven
    /// `sources` mit Stil.
    fn add_instance(
        &mut self,
        sources: &[CurveId],
        source_points: &[PointId],
        at: [i32; 2],
        t: &Similarity,
    ) -> Result<PatternInstance, SketchError> {
        let mut map = HashMap::with_capacity(source_points.len());
        let mut points = Vec::with_capacity(source_points.len());
        for &p in source_points {
            let q = self.add_point_like(p, t.apply(self.pos(p)))?;
            map.insert(p, q);
            points.push(q);
        }
        let mut curves = Vec::with_capacity(sources.len());
        let mut copies = HashMap::with_capacity(sources.len());
        for &c in sources {
            let copy = self.copy_curve(c, &map, crate::helpers::CopyHow::Pattern(*t))?;
            curves.push(copy);
            copies.insert(c, copy);
        }
        for &c in sources {
            self.carry_handles(c, copies[&c], &map, &copies);
        }
        Ok(PatternInstance { at, points, curves })
    }
}

/// Ändern, Abwählen und Auflösen (Entscheidung 6).
impl Sketch {
    /// Bearbeitet ein Muster nach `plan` (Werte, Art, Abwahl, auch Vorlagen) als ein Befehl:
    /// Bleibende Exemplare behalten ihre Ids samt Bindungen, wegfallende nehmen ihre
    /// Abhängigkeiten mit; dann einmal lösen wie [`Sketch::add_pattern`]. Gleicht der Plan dem
    /// gespeicherten, ändert sich nichts. Bei einem Fehler bleibt die Skizze unverändert.
    pub fn edit_pattern(
        &mut self,
        id: PatternId,
        plan: &PatternPlan,
    ) -> Result<PatternEdit, SketchError> {
        let mut current = self.pattern_plan(id).ok_or(SketchError::UnknownObject)?;
        current.sources.clone_from(&self.patterns[id].sources);
        let plan = &self.with_handle_sources(plan);
        self.pattern_transforms(plan)
            .map_err(PatternProblem::error)?;
        let lattice = self.pattern_lattice(plan).map_err(PatternProblem::error)?;
        let mut wanted = plan.clone();
        wanted.suppressed = suppressed_in(plan, &lattice);
        if let PatternKind::Circular { mode, .. } = wanted.kind {
            wanted.counts[1] = 1;
            wanted.values[1] = 0.0;
            if mode == CircularMode::Full {
                wanted.values[0] = 0.0;
            }
        }
        if let PatternKind::Path { .. } = wanted.kind {
            wanted.counts[1] = 1;
        }
        if wanted == current {
            return Ok(PatternEdit::default());
        }
        self.atomically(|s| {
            let before = s.cyclic_patterns();
            let mut edit = PatternEdit::default();
            if s.patterns[id].sources != wanted.sources {
                // Andere Vorlagen: Die Exemplare passen nicht mehr, alle werden neu angelegt.
                let gone = std::mem::take(&mut s.patterns[id].instances);
                for inst in &gone {
                    edit.removed += 1;
                    edit.dropped_constraints += s.drop_instance(inst)?;
                }
                s.patterns[id].sources = wanted.sources.clone();
                s.patterns[id].source_points = points_of(s, &wanted.sources);
            }
            s.patterns[id].kind = wanted.kind.clone();
            s.patterns[id].suppressed = wanted.suppressed.clone();
            s.write_pattern_values(id, &wanted)?;
            let sync = s.sync_pattern(id)?;
            edit.added += sync.added;
            edit.removed += sync.removed;
            edit.dropped_constraints += sync.dropped_constraints;
            s.refuse_new_cycles(&before)?;
            s.touch_structure();
            s.solve();
            Ok(edit)
        })
    }

    /// Schreibt die Werte des Plans in die `PatternValue` des Musters: Ein Feld, das bleibt,
    /// behält seine Id (und damit eine Formel); neue Felder kommen dazu, überzählige entfallen.
    fn write_pattern_values(
        &mut self,
        id: PatternId,
        plan: &PatternPlan,
    ) -> Result<(), SketchError> {
        let old = std::mem::take(&mut self.patterns[id].values);
        let mut values = Vec::new();
        for (slot, v) in pattern_slots(plan) {
            let kind = ConstraintKind::PatternValue(id, slot, v);
            let kept = old.iter().copied().find(|&c| {
                matches!(self.constraints[c].kind, ConstraintKind::PatternValue(_, x, _) if x == slot)
            });
            match kept {
                Some(c) => {
                    self.check_refs(&kind)?;
                    self.constraints[c].kind = kind;
                    values.push(c);
                }
                None => values.push(self.push_pattern_value(kind)?),
            }
        }
        for c in old {
            if !values.contains(&c) {
                self.constraints[c].alive = false;
            }
        }
        self.patterns[id].values = values;
        self.touch_structure();
        Ok(())
    }

    /// Gleicht die Exemplare eines Musters an seine gespeicherten Werte und seine Abwahl an:
    /// Lagen, die es nicht mehr gibt oder die abgewählt sind, verlieren ihr Exemplar samt
    /// Abhängigkeiten; neue Lagen bekommen eins. Bleibende behalten ihre Ids. Abgewählte Lagen
    /// außerhalb des Gitters werden vergessen. Bei einem Fehler (etwa Koordinaten über
    /// `MAX_COORD`) stellt der Aufrufer den Stand davor wieder her.
    pub(crate) fn sync_pattern(&mut self, id: PatternId) -> Result<PatternEdit, SketchError> {
        let plan = self.pattern_plan(id).ok_or(SketchError::UnknownObject)?;
        let lattice = self.pattern_lattice(&plan).map_err(PatternProblem::error)?;
        let suppressed = suppressed_in(&plan, &lattice);
        let order: HashMap<[i32; 2], usize> = lattice
            .iter()
            .filter(|(at, _)| !suppressed.contains(at))
            .enumerate()
            .map(|(k, (at, _))| (*at, k))
            .collect();
        let mut edit = PatternEdit::default();
        let (keep, gone): (Vec<PatternInstance>, Vec<PatternInstance>) =
            std::mem::take(&mut self.patterns[id].instances)
                .into_iter()
                .partition(|inst| order.contains_key(&inst.at));
        self.patterns[id].instances = keep;
        for inst in &gone {
            edit.removed += 1;
            edit.dropped_constraints += self.drop_instance(inst)?;
        }
        let have: HashSet<[i32; 2]> = self.patterns[id].instances.iter().map(|i| i.at).collect();
        let (sources, source_points) = {
            let d = &self.patterns[id];
            (d.sources.clone(), d.source_points.clone())
        };
        for (at, t) in &lattice {
            if order.contains_key(at) && !have.contains(at) {
                let inst = self.add_instance(&sources, &source_points, *at, t)?;
                self.patterns[id].instances.push(inst);
                edit.added += 1;
            }
        }
        self.patterns[id]
            .instances
            .sort_by_key(|inst| order[&inst.at]);
        self.patterns[id].suppressed = suppressed;
        // Exemplare, Reihenfolge oder Abwahl haben sich womöglich geändert, ohne dass danach eine
        // Variable dazukam: neuer Stand, sonst gälten fortgeführte Gruppen der Schleifenprüfung
        // weiter (Prüferfund K1, Reste der Härtungen).
        self.touch_structure();
        Ok(edit)
    }

    /// Entfernt die Kurven und Punkte eines Exemplars, das schon nicht mehr zum Muster gehört,
    /// samt ihren Abhängigkeiten. Eine fremde Kurve, die einen Punkt des Exemplars benutzt (ein
    /// Zeichenwerkzeug mit Fang legt sie so an), bekommt vorher einen eigenen Punkt an derselben
    /// Lage und bleibt, wo sie ist (wie `split_from_outsiders` beim Verschieben); Abhängigkeiten
    /// am Punkt des Exemplars gehen mit dem Exemplar. Liefert die Zahl der entfallenen (nicht
    /// internen) Abhängigkeiten.
    fn drop_instance(&mut self, inst: &PatternInstance) -> Result<usize, SketchError> {
        let before: Vec<ConstraintId> = self
            .constraints()
            .filter(|(_, d)| !d.internal)
            .map(|(c, _)| c)
            .collect();
        let own_points: HashSet<PointId> = inst.points.iter().copied().collect();
        let foreign: Vec<CurveId> = self
            .curves()
            .filter(|(c, d)| {
                !inst.curves.contains(c) && d.kind.points().iter().any(|p| own_points.contains(p))
            })
            .map(|(c, _)| c)
            .collect();
        let mut fresh: HashMap<PointId, PointId> = HashMap::new();
        for c in foreign {
            let kind = self.curves[c].kind.clone();
            for p in kind.points() {
                if own_points.contains(&p) && !fresh.contains_key(&p) {
                    let q = self.add_point_like(p, self.pos(p))?;
                    fresh.insert(p, q);
                }
            }
            let mapped =
                crate::transform::map_curve(&kind, |p| fresh.get(&p).copied().unwrap_or(p), |v| v);
            self.set_curve_kind(c, mapped);
        }
        for &c in &inst.curves {
            if self.check_curve(c).is_ok() {
                self.remove_curve(c)?;
            }
        }
        for &p in &inst.points {
            if self.check_point(p).is_ok() {
                self.remove_point(p)?;
            }
        }
        Ok(before
            .into_iter()
            .filter(|&c| self.constraint(c).is_none())
            .count())
    }

    /// Wählt das Exemplar an der Lage `at` ab (`on`) oder wieder an: Abgewählt hat es keine
    /// Kurven, seine Abhängigkeiten entfallen; wieder angewählt entsteht es neu an seiner Lage.
    /// So löscht die Oberfläche ein Exemplar, das Muster bleibt. Ist die Lage schon so, ändert
    /// sich nichts. Die Vorlage und Lagen außerhalb des Gitters gehen nicht. Bei einem Fehler
    /// bleibt die Skizze unverändert.
    pub fn suppress_instance(
        &mut self,
        id: PatternId,
        at: [i32; 2],
        on: bool,
    ) -> Result<(), SketchError> {
        let plan = self.pattern_plan(id).ok_or(SketchError::UnknownObject)?;
        let lattice = self.pattern_lattice(&plan).map_err(PatternProblem::error)?;
        if !lattice.iter().any(|(x, _)| *x == at) {
            return Err(SketchError::InvalidInput(tr!("sketch-pattern-no-instance")));
        }
        if plan.suppressed.contains(&at) == on {
            return Ok(());
        }
        self.atomically(|s| {
            let before = s.cyclic_patterns();
            let list = &mut s.patterns[id].suppressed;
            if on {
                list.push(at);
            } else {
                list.retain(|x| *x != at);
            }
            s.touch_structure();
            s.sync_pattern(id)?;
            s.refuse_new_cycles(&before)
        })
    }

    /// Löst das Muster auf: Muster und Werte verschwinden, die Exemplare bleiben als lose
    /// Geometrie an ihrer Stelle (bitgleich), ihre Variablen sind danach frei. Gerät dadurch ein
    /// anderes Muster in eine Schleife (ein frei gewordener Exemplarpunkt verbindet seine Vorlage
    /// mit einem eigenen Exemplar), wird es ebenfalls aufgelöst, wie beim Laden.
    pub fn dissolve_pattern(&mut self, id: PatternId) -> Result<(), SketchError> {
        if self.pattern(id).is_none() {
            return Err(SketchError::UnknownObject);
        }
        self.dissolve(id);
        self.dissolve_cycles();
        Ok(())
    }

    /// Lehnt ab (`sketch-pattern-cycle`), wenn jetzt ein Muster in einer Schleife liegt, das in
    /// `before` (den Mustern in Schleifen vor der Änderung) nicht stand. Für Befehle, die Muster
    /// ändern: Fallen Exemplare weg, bekommen fremde Kurven freie Punkte, und das verbindet
    /// Gruppen, auch die eines anderen Musters.
    pub(crate) fn refuse_new_cycles(&self, before: &[PatternId]) -> Result<(), SketchError> {
        if self.cyclic_patterns().iter().any(|id| !before.contains(id)) {
            Err(PatternProblem::Cycle.error())
        } else {
            Ok(())
        }
    }

    /// Löst jedes Muster in einer Schleife auf, bis keins mehr in einer liegt (nach jedem Auflösen
    /// sind andere Variablen gehalten). Die Geometrie bleibt. Liefert die Zahl der aufgelösten
    /// Muster.
    pub(crate) fn dissolve_cycles(&mut self) -> usize {
        let mut n = 0;
        loop {
            let cyclic = self.cyclic_patterns();
            if cyclic.is_empty() {
                return n;
            }
            for id in cyclic {
                self.dissolve(id);
                n += 1;
            }
        }
    }

    pub(crate) fn dissolve(&mut self, id: PatternId) {
        self.patterns[id].alive = false;
        for c in self.patterns[id].values.clone() {
            self.constraints[c].alive = false;
        }
        self.touch_structure();
    }

    /// Löst jedes lebende Muster auf, für das `hit` gilt.
    fn dissolve_where(&mut self, hit: impl Fn(&PatternData) -> bool) {
        let ids: Vec<PatternId> = self
            .patterns()
            .filter(|(_, d)| hit(d))
            .map(|(id, _)| id)
            .collect();
        if ids.is_empty() {
            return;
        }
        for id in ids {
            self.dissolve(id);
        }
        self.dissolve_cycles();
    }

    /// Vor Stutzen, Dehnen, Brechen, Rundung und Fase und beim Ändern der Art einer Kurve: Muster,
    /// deren Vorlage oder Exemplar eine der Kurven ist, werden aufgelöst (**Annahme**: Fusion
    /// löst die Verbindung dort ebenfalls).
    pub(crate) fn dissolve_patterns_at(&mut self, curves: &[CurveId]) {
        if self.patterns().next().is_none() {
            return;
        }
        self.dissolve_where(|d| {
            curves
                .iter()
                .any(|c| d.sources.contains(c) || d.instances.iter().any(|i| i.curves.contains(c)))
        });
    }

    /// Vor Stutzen, Dehnen, Brechen, Rundung und Fase: die Muster, auf deren Pfad alle `curves`
    /// liegen, mit Anfang und Ende ihres Pfads. Danach gehört [`Sketch::mend_pattern_paths`]
    /// gerufen.
    pub(crate) fn pattern_paths_at(&self, curves: &[CurveId]) -> Vec<PathBefore> {
        let on_path = |(id, d): (PatternId, &PatternData)| match &d.kind {
            PatternKind::Path {
                curves: path, flip, ..
            } if curves.iter().any(|c| path.contains(c)) => {
                let run = self.pattern_path(path, *flip).ok();
                Some(PathBefore {
                    id,
                    whole: curves.iter().all(|c| path.contains(c)),
                    closed: run.as_ref().is_some_and(Path::is_closed),
                    ends: run.map(|p| [p.at(0.0).0, p.at(p.length()).0]),
                })
            }
            _ => None,
        };
        self.patterns().filter_map(on_path).collect()
    }

    /// Nach der Änderung: Die neuen Stücke `new` gehören zum Pfad, wenn er damit denselben Weg von
    /// Anfang bis Ende hat. Bekäme er eine Lücke oder einen anderen Anfang, wird das Muster
    /// aufgelöst; die Exemplare bleiben liegen.
    pub(crate) fn mend_pattern_paths(&mut self, before: Vec<PathBefore>, new: &[CurveId]) {
        let tol = self.tol.linear;
        for b in before {
            let Some(PatternKind::Path { curves, flip, .. }) =
                self.pattern(b.id).map(|d| d.kind.clone())
            else {
                continue;
            };
            let mut path = curves;
            let grows = b.whole && !new.is_empty();
            if grows {
                path.extend_from_slice(new);
            }
            let same = self.pattern_path(&path, flip).is_ok_and(|p| {
                let now = [p.at(0.0).0, p.at(p.length()).0];
                !grows
                    || b.ends
                        .is_some_and(|old| (0..2).all(|i| old[i].distance(now[i]) <= tol))
            });
            if !same {
                self.dissolve(b.id);
            } else if grows && let PatternKind::Path { curves, .. } = &mut self.patterns[b.id].kind
            {
                *curves = path;
                self.touch_structure();
            }
        }
        self.dissolve_cycles();
    }

    /// Nach Rundung oder Fase mit dem neuen Stück `new`: Ein geschlossener Pfad behält wie in
    /// Fusion nur seine bisherigen Kurven, ist danach offen und beginnt am freien Ende der ersten
    /// (M-D6). Für alle anderen gilt [`Sketch::mend_pattern_paths`].
    pub(crate) fn mend_pattern_corners(&mut self, before: Vec<PathBefore>, new: CurveId) {
        let (rings, rest): (Vec<_>, Vec<_>) = before.into_iter().partition(|b| b.closed && b.whole);
        for b in rings {
            let Some(PatternKind::Path { curves, .. }) =
                self.pattern(b.id).map(|d| d.kind.clone())
            else {
                continue;
            };
            let Ok(open) = self.pattern_path(&curves, false) else {
                self.dissolve(b.id);
                continue;
            };
            let parts = curves.iter().filter_map(|&c| {
                let p = self.path_piece(c, &Frame::WORLD)?;
                Some([p.start(), p.end()])
            });
            let head = open.at(0.0).0;
            let turned = open.from_first_free_end(parts, self.tol.linear);
            if turned.at(0.0).0.distance(head) > self.tol.linear
                && let PatternKind::Path { flip, .. } = &mut self.patterns[b.id].kind
            {
                *flip = !*flip;
            }
            self.touch_structure();
        }
        self.mend_pattern_paths(rest, &[new]);
    }

    /// Beim Löschen der Kurve `c`: Muster, deren Vorlage, Exemplar oder Richtungslinie sie ist,
    /// werden aufgelöst.
    pub(crate) fn dissolve_patterns_of_curve(&mut self, c: CurveId) {
        if self.patterns().next().is_none() {
            return;
        }
        self.dissolve_where(|d| {
            d.kind.guides().contains(&c)
                || d.sources.contains(&c)
                || d.instances.iter().any(|i| i.curves.contains(&c))
        });
    }

    /// Beim Löschen des Punkts `p`: Muster, deren Mitte, Vorlagen- oder Exemplarpunkt er ist,
    /// werden aufgelöst.
    pub(crate) fn dissolve_patterns_of_point(&mut self, p: PointId) {
        if self.patterns().next().is_none() {
            return;
        }
        self.dissolve_where(|d| {
            d.kind.center() == Some(p)
                || d.source_points.contains(&p)
                || d.instances.iter().any(|i| i.points.contains(&p))
        });
    }

    /// Die Mitten aller lebenden Kreismuster: Sie gelten als benutzt, auch ohne Kurve.
    pub(crate) fn pattern_centers(&self) -> Vec<PointId> {
        self.patterns()
            .filter_map(|(_, d)| d.kind.center())
            .collect()
    }

    /// Kurven und Punkte aller Exemplare lebender Muster.
    pub(crate) fn instance_parts(&self) -> (HashSet<CurveId>, HashSet<PointId>) {
        let mut curves = HashSet::new();
        let mut points = HashSet::new();
        for (_, d) in self.patterns() {
            for inst in &d.instances {
                curves.extend(inst.curves.iter().copied());
                points.extend(inst.points.iter().copied());
            }
        }
        (curves, points)
    }

    /// Die Kurven, die den Stil der Kurve `c` teilen: Vorlage und alle ihre Exemplare, wenn `c`
    /// eins davon ist („Stil wie die Vorlage, auch nach späterem Umschalten“), sonst nur `c`.
    pub(crate) fn pattern_style_group(&self, c: CurveId) -> Vec<CurveId> {
        for (_, d) in self.patterns() {
            let k = d.sources.iter().position(|&x| x == c).or_else(|| {
                d.instances
                    .iter()
                    .find_map(|i| i.curves.iter().position(|&x| x == c))
            });
            if let Some(k) = k {
                let mut out = vec![d.sources[k]];
                out.extend(d.instances.iter().map(|i| i.curves[k]));
                return out;
            }
        }
        vec![c]
    }

    /// Multipliziert die Abstände der Rechteck- und Pfadmuster mit `factor`, deren Vorlagen alle in
    /// `curves` liegen und deren Richtungslinien in `curves` liegen oder festgehalten sind
    /// (`held_line`). Anzahl und Winkel bleiben. Liefert die geänderten Werte; `None`, wenn ein
    /// Abstand aus dem erlaubten Bereich fiele.
    pub(crate) fn scale_pattern_spacings(
        &mut self,
        curves: &HashSet<CurveId>,
        held_line: impl Fn(CurveId) -> bool,
        factor: f64,
    ) -> Option<Vec<ConstraintId>> {
        let mut out = Vec::new();
        let ids: Vec<PatternId> = self.patterns().map(|(id, _)| id).collect();
        for id in ids {
            let d = &self.patterns[id];
            let lines_ok = match &d.kind {
                PatternKind::Circular { .. } => continue,
                kind @ PatternKind::Rect { .. } => kind
                    .guides()
                    .iter()
                    .all(|l| curves.contains(l) || held_line(*l)),
                // Ein festgehaltener Pfad wächst nicht mit.
                PatternKind::Path { curves: path, .. } => path.iter().all(|c| curves.contains(c)),
            };
            if !lines_ok || !d.sources.iter().all(|c| curves.contains(c)) {
                continue;
            }
            for c in d.values.clone() {
                if let ConstraintKind::PatternValue(m, slot, v) = self.constraints[c].kind
                    && slot.is_spacing()
                {
                    let w = v * factor;
                    if !(w.is_finite() && w.abs() > self.tol.linear && w.abs() <= MAX_COORD) {
                        return None;
                    }
                    self.constraints[c].kind = ConstraintKind::PatternValue(m, slot, w);
                    out.push(c);
                }
            }
        }
        if !out.is_empty() {
            self.touch_structure();
        }
        Some(out)
    }

    /// Welches Exemplar des Plans liegt an der Stelle `at` (Abstand höchstens `radius`)? Auch
    /// abgewählte Lagen zählen, damit ein Klick sie wieder anwählt. `None` auf der Vorlage (sie hat
    /// Vorrang) und ins Leere. Rein; geht ohne angelegtes Muster (Vorschau).
    pub fn pattern_instance_at(
        &self,
        plan: &PatternPlan,
        at: DVec2,
        radius: f64,
    ) -> Option<[i32; 2]> {
        if !(at.is_finite() && radius.is_finite()) {
            return None;
        }
        self.check_pattern_refs(plan).ok()?;
        let lattice = self.pattern_lattice(plan).ok()?;
        let to_source = |q: DVec2| {
            plan.sources
                .iter()
                .filter_map(|&c| self.distance_to_curve(c, q))
                .fold(f64::INFINITY, f64::min)
        };
        if to_source(at) <= radius {
            return None;
        }
        lattice
            .iter()
            .map(|(index, t)| (*index, to_source(inverse_apply(t, at)) * t.factor))
            .filter(|(_, d)| *d <= radius)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(index, _)| index)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::solver::SolveStatus;
    use planora_math::{Frame, Tolerance};

    fn plan(sources: Vec<CurveId>, n: u32, spacing: f64) -> PatternPlan {
        PatternPlan {
            kind: PatternKind::Rect {
                dirs: [PatternDir::SketchX, PatternDir::SketchY],
                extent: [false, false],
                symmetric: [false, false],
            },
            sources,
            counts: [n, 1],
            values: [spacing, 10.0],
            suppressed: vec![],
        }
    }

    fn corner(s: &Sketch, id: PatternId, src: PointId, at: [i32; 2]) -> PointId {
        let d = &s.patterns[id];
        let k = d.source_points.iter().position(|&x| x == src).unwrap();
        d.instances.iter().find(|i| i.at == at).unwrap().points[k]
    }

    /// Prüferfund zu den Resten von Punkt 8: Die Ids aus [`PatternProblem::key`] stehen nicht in
    /// `tr!`, die Quelltextprüfung der Sprachdateien sieht sie also nicht. Jede muss in beiden
    /// Sprachen einen Text haben.
    #[test]
    fn every_pattern_problem_key_has_a_text() {
        use PatternProblem::*;
        let all = [
            Empty,
            TooMany,
            ZeroStep,
            BadDirection,
            ParallelDirections,
            InstanceAsSource,
            Cycle,
            InstanceOnly,
            FixedSpline,
            Text,
            NotIn3d,
        ];
        for lang in [planora_i18n::german(), planora_i18n::english()] {
            planora_i18n::with_lang(&lang, || {
                for p in all {
                    let text = planora_i18n::t(p.key());
                    assert_ne!(text, p.key(), "{p:?} ohne Text");
                }
            });
        }
    }

    /// Reste der Härtungen nach Skizzen 5 (2026-11-22): Eine Schleife zwischen Vorlage und
    /// eigenem Exemplar (hier erzwungen, an der Prüfung vorbei) läuft nie zusammen. Nach den
    /// Musterrunden ist die Gruppe, die das Exemplar liest, überholt: Sie macht „nicht lösbar“
    /// und zählt nicht mehr bei den Freiheitsgraden; der freie Punkt daneben zählt weiter.
    #[test]
    fn a_stale_pattern_group_does_not_count_its_freedom() {
        let mut s = Sketch::new(Frame::WORLD, "S", Tolerance::default());
        let a = s.add_point(0.0, 0.0).unwrap();
        let b = s.add_point(10.0, 0.0).unwrap();
        let line = s.add_line(a, b).unwrap();
        let id = s.add_pattern(&plan(vec![line], 2, 15.0)).unwrap();
        let free = s.add_point(0.0, 50.0).unwrap();
        let before = s.solve();
        assert_eq!(before.status, SolveStatus::Solved);
        // Linie 4, freier Punkt 2; die Musterwerte stehen fest.
        assert_eq!(before.dof, 6);
        // Vorlagenpunkt senkrecht über dem eigenen Exemplar (15 daneben): Jede Runde schiebt den
        // Punkt hinüber, jede Nachführung das Exemplar wieder 15 weiter. Die Höhe von a bleibt
        // frei (ein Freiheitsgrad der Gruppe).
        let q = corner(&s, id, a, [1, 0]);
        s.push_internal(ConstraintKind::Vertical(
            crate::constraint::LineOrPoints::Points(a, q),
        ));
        let report = s.solve();
        assert_eq!(report.status, SolveStatus::NotConverged);
        // Punkt b der Linie (2) und der freie Punkt (2) zählen; die überholte Gruppe um a (ihre
        // Höhe) nicht.
        assert_eq!(report.dof, 4, "die überholte Gruppe zählt nicht");
        assert!(report.free_points.contains(&free));
        assert!(report.free_points.contains(&b));
        // Reste von Punkt 8: Passend dazu nennt die Liste den Punkt der überholten Gruppe nicht,
        // auch nicht sein Exemplar oder die Linie.
        assert!(
            !report.free_points.contains(&a),
            "a gehört zur überholten Gruppe"
        );
        assert!(
            !report.free_points.contains(&q),
            "Exemplar folgt seiner Vorlage"
        );
        // Die Musterrunden liefen bis zur Höchstzahl (jede Runde rechnet die Gruppe neu).
        assert!(
            report.group_solves >= PATTERN_ROUNDS,
            "nur {} Gruppenläufe",
            report.group_solves
        );
    }

    /// Eine Skizze, die schon ein Muster Q in einer Schleife hält (nur über eine Entwicklerdatei
    /// oder ein Auflösen ohne Nachprüfung erreichbar): Befehle an einem anderen Muster R, die
    /// keine neue Schleife schaffen, gehen weiter; Q bleibt, wie es ist.
    #[test]
    fn edits_of_another_pattern_work_beside_an_existing_loop() {
        let mut s = Sketch::new(Frame::WORLD, "S", Tolerance::default());
        let rq = s
            .add_rectangle(DVec2::new(0.0, 0.0), DVec2::new(10.0, 6.0))
            .unwrap();
        let q = s.add_pattern(&plan(rq.lines.to_vec(), 3, 20.0)).unwrap();
        let src = rq.points[0];
        let qi1 = corner(&s, q, src, [1, 0]);
        let rp = s
            .add_rectangle(DVec2::new(10.0, 50.0), DVec2::new(14.0, 54.0))
            .unwrap();
        let p = s.add_pattern(&plan(rp.lines.to_vec(), 3, 10.0)).unwrap();
        let vpt = corner(&s, p, rp.points[0], [1, 0]);
        let d0 = s.pos(vpt).distance(s.pos(src));
        s.add_constraint(ConstraintKind::Distance(src, vpt, d0))
            .unwrap();
        let d1 = s.pos(vpt).distance(s.pos(qi1));
        // Nur Exemplare: `add_constraint` legt es anzeigend an; treibend wie aus einer alten Datei.
        let between = s
            .add_constraint(ConstraintKind::Distance(vpt, qi1, d1))
            .unwrap();
        s.constraints[between].driven = false;
        let rr = s
            .add_rectangle(DVec2::new(-300.0, 0.0), DVec2::new(-290.0, 5.0))
            .unwrap();
        let r = s.add_pattern(&plan(rr.lines.to_vec(), 3, 15.0)).unwrap();
        // P ohne Nachprüfung auflösen: Q liegt danach in einer Schleife.
        s.dissolve(p);
        assert_eq!(s.cyclic_patterns(), vec![q]);

        s.edit_pattern(r, &plan(rr.lines.to_vec(), 4, 15.0))
            .unwrap();
        let count = s.patterns[r]
            .values
            .iter()
            .copied()
            .find(|&c| {
                matches!(
                    s.constraints[c].kind,
                    ConstraintKind::PatternValue(_, PatternSlot::Count1, _)
                )
            })
            .unwrap();
        s.set_constraint_value(count, 2.0).unwrap();
        s.suppress_instance(r, [1, 0], true).unwrap();
        assert!(s.pattern(r).unwrap().instances.is_empty());
        assert!(s.pattern(q).is_some(), "Q bleibt");
        assert_eq!(s.cyclic_patterns(), vec![q]);
    }
}
