//! Schritt „Anordnung“: Eingaben, Prüfung und Lage der Exemplare im Raum.

use std::collections::{BTreeMap, HashSet};

use planora_i18n::tr;
use planora_kernel::Solid;
use planora_math::{DMat4, DVec3, Tolerance};

use super::construct::ConstructionRef;
use super::features::FeatureSet;
use super::layout::{MAX_INSTANCES, MAX_STEP_INSTANCES, Spread, Way, circle_steps, line_steps};
use crate::axes::AxisEdgeRef;
use crate::compute::in_range;
use crate::error::FeatureError;
use crate::face_edit::{FacePick, check_picks, pick_bodies, pick_dependencies};
use crate::model::{BodyRef, Document, FeatureId};
use crate::placement::LineRef;
use crate::plane_rect::exact_box;
use crate::planes::{AxisRef, axis_dependencies, path_edge_dependencies, resolve_path};
use planora_sketch::path::{Path, PathRun, path_steps};

/// Namen der Kopien, nach der Nummer ihrer Kennung ([`planora_drawing::parts::BodyKey::index`]).
/// Das Rechnen trägt neue ein; ein Name bleibt auch, wenn sein Exemplar gerade fehlt.
pub type CopyNames = BTreeMap<u32, String>;

/// Was ein Schritt „Anordnung“ oder „Spiegeln“ kopiert: immer nur eine Art.
#[derive(Clone, Debug, PartialEq)]
pub enum PlacedObjects {
    Bodies(Vec<BodyRef>),
    /// Fusion nimmt genau ein Objekt je Schritt.
    Construction(ConstructionRef),
    /// Arbeitsschritte (TP 12 E3).
    Features(FeatureSet),
    /// Flächen, je Körper zusammengefasst (TP 12 E4).
    Faces(Vec<FacePick>),
}

pub(super) fn too_many(max: usize) -> FeatureError {
    invalid(tr!("pattern-error-too-many", max = max.to_string()))
}

impl PlacedObjects {
    /// So viele Exemplare gehen höchstens, mit Original.
    pub fn max_instances(&self) -> usize {
        match self {
            PlacedObjects::Features(_) | PlacedObjects::Faces(_) => MAX_STEP_INSTANCES,
            PlacedObjects::Bodies(_) | PlacedObjects::Construction(_) => MAX_INSTANCES,
        }
    }

    pub fn bodies(&self) -> &[BodyRef] {
        match self {
            PlacedObjects::Bodies(b) => b,
            _ => &[],
        }
    }

    /// Körper, auf die sich die Auswahl bezieht: die Körper selbst oder die der Flächen.
    pub(crate) fn body_refs(&self) -> Vec<BodyRef> {
        match self {
            PlacedObjects::Faces(picks) => pick_bodies(picks),
            _ => self.bodies().to_vec(),
        }
    }

    pub(crate) fn body_refs_mut(&mut self) -> Vec<&mut BodyRef> {
        match self {
            PlacedObjects::Bodies(b) => b.iter_mut().collect(),
            PlacedObjects::Faces(picks) => picks.iter_mut().map(|p| &mut p.body).collect(),
            PlacedObjects::Construction(_) | PlacedObjects::Features(_) => Vec::new(),
        }
    }

    pub fn faces(&self) -> &[FacePick] {
        match self {
            PlacedObjects::Faces(picks) => picks,
            _ => &[],
        }
    }

    /// Schritte, die nur gelesen werden: Quelle von Konstruktion, Arbeitsschritten und Flächen.
    pub(super) fn sources(&self, out: &mut Vec<FeatureId>) {
        if !matches!(self, PlacedObjects::Bodies(_)) {
            self.dependencies(out);
        }
    }

    pub fn construction(&self) -> Option<&ConstructionRef> {
        match self {
            PlacedObjects::Construction(c) => Some(c),
            _ => None,
        }
    }

    pub fn features(&self) -> Option<&FeatureSet> {
        match self {
            PlacedObjects::Features(set) => Some(set),
            _ => None,
        }
    }

    /// Prüft die Auswahl: mindestens ein Körper, keiner doppelt; nur Konstruktionsgeometrie.
    pub(super) fn check(&self) -> Result<(), FeatureError> {
        match self {
            PlacedObjects::Bodies(b) => check_objects(b),
            PlacedObjects::Construction(c) => c.check(),
            PlacedObjects::Features(set) => set.check(),
            PlacedObjects::Faces(picks) => check_picks(picks),
        }
    }

    pub(super) fn dependencies(&self, out: &mut Vec<FeatureId>) {
        match self {
            PlacedObjects::Bodies(b) => out.extend(b.iter().map(|b| b.feature)),
            PlacedObjects::Construction(c) => c.dependencies(out),
            PlacedObjects::Features(set) => out.extend(&set.steps),
            PlacedObjects::Faces(picks) => out.extend(pick_dependencies(picks)),
        }
    }
}

impl From<Vec<BodyRef>> for PlacedObjects {
    fn from(bodies: Vec<BodyRef>) -> Self {
        PlacedObjects::Bodies(bodies)
    }
}

/// Schritt „Rechteckige/Runde Anordnung“ und „Anordnung auf Pfad“. Die Originale bleiben; Ergebnisse sind die Kopien, erst
/// alle des ersten Körpers, dann die des nächsten.
#[derive(Clone, Debug, PartialEq)]
pub struct PatternStep {
    pub objects: PlacedObjects,
    pub layout: PatternLayout,
    /// Abgewählte Exemplare (Nummer je Richtung). Das Original `[0, 0]` ist nicht abwählbar.
    pub suppressed: Vec<[i32; 2]>,
    pub names: CopyNames,
}

#[derive(Clone, Debug, PartialEq)]
pub enum PatternLayout {
    /// Ohne zweite Achse oder mit einer gleichlaufenden steht Richtung 2 senkrecht auf Richtung 1.
    Rect {
        first: Row,
        second: Row,
    },
    Circle {
        axis: LineRef,
        /// Wird gerundet, mindestens 1.
        count: f64,
        /// In Grad; bei [`CircleSpread::Full`] ohne Wirkung.
        angle: f64,
        spread: CircleSpread,
    },
    Path(PathRow),
}

/// Exemplare entlang eines Pfads.
#[derive(Clone, Debug, PartialEq)]
pub struct PathRow {
    /// Zusammenhängende Kanten und Skizzenkurven; Laufrichtung ist die der ersten.
    pub edges: Vec<AxisEdgeRef>,
    /// Läuft andersherum. Das Fenster stellt es beim Wählen so ein, dass der Pfad am Ende neben
    /// den Objekten beginnt; danach bleibt es, auch wenn sich Objekte oder Pfad bewegen.
    pub flip: bool,
    /// Der Pfad war beim Wählen geschlossen. Ist er es nicht mehr, weil eine Ecke gerundet oder
    /// gefast wurde, beginnt er am freien Ende der ersten Kurve (M-D6).
    pub closed: bool,
    /// Wird gerundet, mindestens 1.
    pub count: f64,
    pub spread: Spread,
    /// Abstand oder Ausdehnung in mm; zählt wie in Fusion ab dem Anfang des Pfads und endet
    /// deshalb hinter dem Startpunkt.
    pub value: f64,
    /// Startpunkt als Anteil der Pfadlänge, 0…1, ab dem Anfang in Laufrichtung.
    pub start: f64,
    pub way: Way,
    /// „Pfadrichtung“: Die Exemplare drehen sich mit dem Pfad. Sonst „Identisch“.
    pub along: bool,
}

/// Eine Richtung der rechteckigen Anordnung.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub axis: Option<AxisRef>,
    /// Wird gerundet, mindestens 1.
    pub count: f64,
    pub spread: Spread,
    /// Abstand oder Ausdehnung in mm, negativ läuft andersherum.
    pub value: f64,
    pub way: Way,
}

/// Verteilung der runden Anordnung.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CircleSpread {
    #[default]
    Full,
    Angle,
    Symmetric,
}

/// Anzahl nach der Eingabe: gerundet, mindestens 1 (nur das Original).
pub fn instance_count(count: f64) -> u32 {
    count.round().clamp(1.0, f64::from(u32::MAX)) as u32
}

fn invalid(text: String) -> FeatureError {
    FeatureError::InvalidInput(text)
}

impl Row {
    fn steps(&self) -> Vec<(i32, f64)> {
        line_steps(
            instance_count(self.count),
            self.value,
            self.spread,
            self.way,
        )
    }
}

/// Nummer eines Exemplars und sein Weg je Richtung (mm oder Grad).
type Numbered = ([i32; 2], [f64; 2]);

impl PatternLayout {
    fn check(&self) -> Result<(), FeatureError> {
        let (counts, values) = match self {
            PatternLayout::Rect { first, second } => {
                if first.axis.is_none() {
                    return Err(invalid(tr!("pattern-error-no-axis")));
                }
                ([first.count, second.count], [first.value, second.value])
            }
            PatternLayout::Circle { count, angle, .. } => ([*count, 1.0], [*angle, 0.0]),
            PatternLayout::Path(p) => {
                if p.edges.is_empty() {
                    return Err(invalid(tr!("pattern-error-no-path")));
                }
                if p.value < 0.0 || p.value == 0.0 && instance_count(p.count) > 1 {
                    return Err(invalid(tr!("pattern-error-negative")));
                }
                if !(0.0..=1.0).contains(&p.start) {
                    return Err(invalid(tr!("pattern-error-start")));
                }
                ([p.count, 1.0], [p.value, p.start])
            }
        };
        if !values.into_iter().all(in_range) || !counts.into_iter().all(f64::is_finite) {
            return Err(FeatureError::OutOfRange(tr!("feature-label-pattern")));
        }
        self.check_count(MAX_INSTANCES)?;
        self.numbered().map(drop)
    }

    /// Hat die Anordnung höchstens `max` Exemplare?
    fn check_count(&self, max: usize) -> Result<(), FeatureError> {
        let [a, b] = match self {
            PatternLayout::Rect { first, second } => [first.count, second.count],
            PatternLayout::Circle { count, .. } => [*count, 1.0],
            PatternLayout::Path(p) => [p.count, 1.0],
        }
        .map(|n| u64::from(instance_count(n)));
        if a.saturating_mul(b) > max as u64 {
            return Err(too_many(max));
        }
        Ok(())
    }

    pub fn is_circle(&self) -> bool {
        matches!(self, PatternLayout::Circle { .. })
    }

    pub fn is_path(&self) -> bool {
        matches!(self, PatternLayout::Path(_))
    }

    /// Die Nummern aller Exemplare, mit Original.
    pub fn numbers(&self) -> Result<HashSet<[i32; 2]>, FeatureError> {
        self.check()?;
        Ok(self.numbered()?.into_iter().map(|(id, _)| id).collect())
    }

    /// Nummer und Weg jedes Exemplars je Richtung, mit Original; erst läuft Richtung 1.
    fn numbered(&self) -> Result<Vec<Numbered>, FeatureError> {
        let (first, second) = match self {
            PatternLayout::Rect { first, second } => (first.steps(), second.steps()),
            PatternLayout::Circle {
                count,
                angle,
                spread,
                ..
            } => {
                let (angle, way) = match spread {
                    CircleSpread::Full => (360.0, Way::One),
                    CircleSpread::Angle => (*angle, Way::One),
                    CircleSpread::Symmetric => (*angle, Way::Symmetric),
                };
                let n = instance_count(*count);
                (circle_steps(n, angle, way)?, vec![(0, 0.0)])
            }
            PatternLayout::Path(p) => (p.steps(p.value), vec![(0, 0.0)]),
        };
        Ok(second
            .iter()
            .flat_map(|(j, b)| first.iter().map(move |(i, a)| ([*i, *j], [*a, *b])))
            .collect())
    }

    /// Nummer und Bewegung jedes Exemplars, mit Original. `solids` ist der Stand vor dem Schritt,
    /// `middle` liefert die Mitte der Objekte (nur für „Pfadrichtung“ gefragt).
    pub fn motions(
        &self,
        doc: &Document,
        solids: &[&Solid],
        tol: &Tolerance,
        middle: impl FnOnce() -> DVec3,
    ) -> Result<Vec<([i32; 2], DMat4)>, FeatureError> {
        self.check()?;
        let numbered = self.numbered()?.into_iter();
        Ok(match self {
            PatternLayout::Rect { first, second } => {
                let [u, v] = rect_directions(first, second, doc, solids, tol)?;
                numbered
                    .map(|(at, [a, b])| (at, DMat4::from_translation(u * a + v * b)))
                    .collect()
            }
            PatternLayout::Circle { axis, .. } => {
                let (point, dir) = axis.resolve(doc, solids, tol)?;
                let (to, back) = (
                    DMat4::from_translation(point),
                    DMat4::from_translation(-point),
                );
                numbered
                    .map(|(at, [a, _])| {
                        let turn = DMat4::from_axis_angle(dir, a.to_radians());
                        (at, to * turn * back)
                    })
                    .collect()
            }
            PatternLayout::Path(p) => {
                let path = p.resolve(doc, solids, tol)?;
                let run = PathRun {
                    start: p.start,
                    along: p.along,
                    near: if p.along { middle() } else { DVec3::ZERO },
                };
                let span = run.span(&path, p.value);
                if span <= tol.linear && instance_count(p.count) > 1 {
                    return Err(invalid(tr!("pattern-error-before-start")));
                }
                p.steps(span)
                    .into_iter()
                    .map(|(k, s)| ([k, 0], run.motion(&path, s)))
                    .collect()
            }
        })
    }

    pub(crate) fn dependencies(&self, out: &mut Vec<FeatureId>) {
        match self {
            PatternLayout::Rect { first, second } => {
                for a in [&first.axis, &second.axis].into_iter().flatten() {
                    axis_dependencies(a, out);
                }
            }
            PatternLayout::Circle { axis, .. } => axis.dependencies(out),
            PatternLayout::Path(p) => path_edge_dependencies(&p.edges, out),
        }
    }
}

impl PathRow {
    /// Nummern und Wege ab dem Startpunkt, verteilt auf die Strecke `span`.
    pub fn steps(&self, span: f64) -> Vec<(i32, f64)> {
        path_steps(
            instance_count(self.count),
            span,
            self.spread == Spread::Extent,
            self.way == Way::Symmetric,
        )
    }

    /// Der Pfad in seiner Laufrichtung.
    pub fn resolve(
        &self,
        doc: &Document,
        solids: &[&Solid],
        tol: &Tolerance,
    ) -> Result<Path, FeatureError> {
        let mut path = resolve_path(doc, &self.edges, solids, tol)?;
        if self.closed && !path.is_closed() {
            let parts = self.edges.iter().filter_map(|e| {
                let p = resolve_path(doc, std::slice::from_ref(e), solids, tol).ok()?;
                Some([p.at(0.0).0, p.at(p.length()).0])
            });
            path = path.from_first_free_end(parts, tol.linear);
        }
        Ok(if self.flip { path.reversed() } else { path })
    }
}

/// Mitte der gemeinsamen Hülle der Körper; ohne Körper der Ursprung.
pub fn middle_of(solids: &[&Solid], tol: &Tolerance) -> DVec3 {
    let boxes = solids.iter().filter_map(|s| exact_box(s, tol));
    boxes
        .reduce(|(a, b), (c, d)| (a.min(c), b.max(d)))
        .map_or(DVec3::ZERO, |(lo, hi)| (lo + hi) * 0.5)
}

/// Einheitsrichtungen beider Reihen.
pub fn rect_directions(
    first: &Row,
    second: &Row,
    doc: &Document,
    solids: &[&Solid],
    tol: &Tolerance,
) -> Result<[DVec3; 2], FeatureError> {
    let Some(axis) = &first.axis else {
        return Err(invalid(tr!("pattern-error-no-axis")));
    };
    let direction = |a: &AxisRef| {
        LineRef::Axis(a.clone())
            .resolve(doc, solids, tol)
            .map(|r| r.1)
    };
    let u = direction(axis)?;
    if let Some(a) = &second.axis {
        let v = direction(a)?;
        if u.cross(v).length() > tol.angular {
            return Ok([u, v]);
        }
    }
    // Wie in Fusion gemessen: waagerecht und senkrecht zu Richtung 1; steht diese selbst senkrecht,
    // gilt X (nach unten −X).
    let flat = DVec3::Z.cross(u);
    let v = if flat.length() > tol.angular {
        flat.normalize()
    } else {
        DVec3::X * u.z.signum()
    };
    Ok([u, v])
}

/// Prüft die gewählten Körper: mindestens einer, keiner doppelt.
fn check_objects(objects: &[BodyRef]) -> Result<(), FeatureError> {
    if objects.is_empty() {
        return Err(invalid(tr!("move-error-no-body")));
    }
    let mut seen = HashSet::new();
    if !objects.iter().all(|r| seen.insert(*r)) {
        return Err(invalid(tr!("feature-shell-body-twice")));
    }
    Ok(())
}

impl PatternStep {
    pub fn label(&self) -> String {
        match self.layout {
            PatternLayout::Rect { .. } => tr!("feature-label-pattern"),
            PatternLayout::Circle { .. } => tr!("feature-label-pattern-circle"),
            PatternLayout::Path(_) => tr!("feature-label-pattern-path"),
        }
    }

    pub(crate) fn check(&self) -> Result<(), FeatureError> {
        self.objects.check()?;
        self.layout.check()?;
        self.layout.check_count(self.objects.max_instances())
    }

    /// Nummern der Kopien in der Reihenfolge der Ergebnisse je Körper: ohne Original und
    /// Abgewählte.
    pub fn places(&self) -> Vec<[i32; 2]> {
        let all = self.layout.numbered().unwrap_or_default();
        all.into_iter()
            .map(|(at, _)| at)
            .filter(|at| self.is_copy(at))
            .collect()
    }

    pub(super) fn is_copy(&self, at: &[i32; 2]) -> bool {
        *at != [0, 0] && !self.suppressed.contains(at)
    }

    /// Schritte, an denen die Achsen und eine kopierte Konstruktionsgeometrie hängen.
    pub(crate) fn axis_dependencies(&self) -> Vec<FeatureId> {
        let mut out = Vec::new();
        self.objects.sources(&mut out);
        self.layout.dependencies(&mut out);
        out
    }

    pub(crate) fn dependencies(&self) -> Vec<FeatureId> {
        let mut out = Vec::new();
        self.objects.dependencies(&mut out);
        self.layout.dependencies(&mut out);
        out
    }
}
