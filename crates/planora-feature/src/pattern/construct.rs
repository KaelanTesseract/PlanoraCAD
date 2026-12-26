//! Kopien von Ebenen, Achsen und Punkten: Rechnung, Kennungen, Namen.
//!
//! Eine Kopie ist kein eigener Schritt, wird aber überall wie einer gewählt und als Bezug
//! genommen. Dafür hat sie eine eigene [`FeatureId`], die ihren Schritt und die Nummer des
//! Exemplars enthält ([`FeatureId::copy`]); neue Arten von Bezügen braucht es nicht.

use planora_i18n::tr;
use planora_kernel::Solid;
use planora_math::{DMat4, DVec3, Frame, Tolerance};

use super::bodies::{copy_names, copy_names_mut, place_number};
use super::step::{PatternLayout, PatternStep, instance_count};
use crate::axes::{AxisLine, ORIGIN_AXIS_SPAN_MM, UCS_AXIS_SPAN_MM};
use crate::compute::Computed;
use crate::error::FeatureError;
use crate::model::{Document, Feature, FeatureId, FeatureKind, FeatureStatus};
use crate::planes::{
    AxisRef, PlaneBase, PointRef, axis_dependencies, fusion_normal, resolve_axis,
    resolve_plane_base, resolve_point,
};

/// Stelle, ab der die Nummer des Exemplars in der Kennung steht. Schritte zählen ab 1 hoch und
/// kommen nie so weit.
const COPY_SHIFT: u32 = 32;

impl FeatureId {
    /// Kennung der Kopie `number` (nie 0) des Schritts `step`.
    pub fn copy(step: FeatureId, number: u32) -> FeatureId {
        FeatureId(step.0 | u64::from(number) << COPY_SHIFT)
    }

    /// Der Schritt, zu dem die Kennung gehört: bei einer Kopie ihr Schritt, sonst sie selbst.
    pub fn owner(self) -> FeatureId {
        FeatureId(self.0 & ((1 << COPY_SHIFT) - 1))
    }

    /// Nummer des Exemplars, wenn die Kennung eine Kopie meint.
    pub fn copy_number(self) -> Option<u32> {
        u32::try_from(self.0 >> COPY_SHIFT).ok().filter(|n| *n != 0)
    }
}

/// Ebene, Achse oder Punkt als Quelle eines Schritts. Flächen, Kanten, Skizzen und Ecken sind
/// keine Konstruktionsgeometrie und werden abgelehnt.
#[derive(Clone, Debug, PartialEq)]
pub enum ConstructionRef {
    Plane(PlaneBase),
    Axis(AxisRef),
    Point(PointRef),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ConstructionGeom {
    Plane(Frame),
    Axis(AxisLine),
    Point(DVec3),
}

/// Ergebnis eines Schritts: ein Exemplar.
#[derive(Clone, Debug)]
pub(crate) struct ConstructionCopy {
    number: u32,
    geom: ConstructionGeom,
    /// Bringt die Quelle hierher.
    motion: DMat4,
}

/// Eine berechnete Kopie, wie sie im Baum steht und gezeichnet wird.
#[derive(Clone, Debug)]
pub struct PlacedConstruction<'a> {
    pub id: FeatureId,
    pub name: &'a str,
    pub geom: ConstructionGeom,
}

impl ConstructionRef {
    pub(super) fn check(&self) -> Result<(), FeatureError> {
        let ok = match self {
            ConstructionRef::Plane(b) => !matches!(b, PlaneBase::Face(_)),
            ConstructionRef::Axis(a) => {
                !matches!(a, AxisRef::Edge(_) | AxisRef::SketchLine { .. })
            }
            ConstructionRef::Point(p) => {
                !matches!(p, PointRef::EdgeEnd { .. } | PointRef::SketchPoint { .. })
            }
        };
        if ok {
            Ok(())
        } else {
            Err(FeatureError::InvalidInput(tr!(
                "pattern-error-not-construction"
            )))
        }
    }

    pub(crate) fn dependencies(&self, out: &mut Vec<FeatureId>) {
        match self {
            ConstructionRef::Plane(b) => b.dependencies(out),
            ConstructionRef::Axis(a) => axis_dependencies(a, out),
            ConstructionRef::Point(p) => p.dependencies(out),
        }
    }

    /// Lage der Quelle. Konstruktionsgeometrie liest keine Körper.
    pub fn resolve(
        &self,
        doc: &Document,
        tol: &Tolerance,
    ) -> Result<ConstructionGeom, FeatureError> {
        Ok(match self {
            ConstructionRef::Plane(b) => {
                ConstructionGeom::Plane(resolve_plane_base(doc, b, &[], tol)?)
            }
            ConstructionRef::Axis(a) => {
                let (point, dir, _) = resolve_axis(doc, a, &[], tol)?;
                let own = match a {
                    AxisRef::Construction(id) => doc.axis_line(*id),
                    _ => None,
                };
                let span = match a {
                    AxisRef::Ucs(..) => UCS_AXIS_SPAN_MM,
                    _ => ORIGIN_AXIS_SPAN_MM,
                };
                ConstructionGeom::Axis(own.unwrap_or(AxisLine {
                    point,
                    dir,
                    span: Some(span),
                }))
            }
            ConstructionRef::Point(p) => ConstructionGeom::Point(resolve_point(doc, p, &[], tol)?),
        })
    }

    fn label(&self) -> String {
        match self {
            ConstructionRef::Plane(_) => tr!("feature-label-plane"),
            ConstructionRef::Axis(_) => tr!("feature-label-axis"),
            ConstructionRef::Point(_) => tr!("feature-label-point"),
        }
    }
}

impl ConstructionGeom {
    /// Punkt, dessen nächster Pfadpunkt die Drehung auf einem Pfad bestimmt (gemessen).
    pub fn middle(&self) -> DVec3 {
        match self {
            ConstructionGeom::Plane(f) => f.origin,
            // Mitte der gezeichneten Strecke, nicht der Anfang.
            ConstructionGeom::Axis(a) => {
                let (lo, hi) = a.span.unwrap_or_default();
                a.point + a.dir * ((lo + hi) * 0.5)
            }
            ConstructionGeom::Point(p) => *p,
        }
    }

    fn moved(&self, m: &DMat4) -> ConstructionGeom {
        match self {
            // Gespiegelt bleiben Normale und U; V macht den Rahmen wieder rechtshändig.
            ConstructionGeom::Plane(f) => {
                let (x, z) = (m.transform_vector3(f.x), m.transform_vector3(f.z));
                ConstructionGeom::Plane(Frame {
                    origin: m.transform_point3(f.origin),
                    x,
                    y: z.cross(x),
                    z,
                })
            }
            ConstructionGeom::Axis(a) => ConstructionGeom::Axis(AxisLine {
                point: m.transform_point3(a.point),
                dir: m.transform_vector3(a.dir),
                span: a.span,
            }),
            ConstructionGeom::Point(p) => ConstructionGeom::Point(m.transform_point3(*p)),
        }
    }
}

fn invalid(text: String) -> FeatureError {
    FeatureError::InvalidInput(text)
}

/// Eine gewählte Richtung darf eine Ebene oder Achse nicht nur in sich selbst verschieben. Die
/// freie zweite Richtung wird wie in Fusion nicht geprüft.
fn check_rows(
    layout: &PatternLayout,
    source: &ConstructionGeom,
    doc: &Document,
    solids: &[&Solid],
    tol: &Tolerance,
) -> Result<(), FeatureError> {
    let PatternLayout::Rect { first, second } = layout else {
        return Ok(());
    };
    for row in [first, second] {
        let Some(axis) = row.axis.as_ref().filter(|_| instance_count(row.count) > 1) else {
            continue;
        };
        let u = resolve_axis(doc, axis, solids, tol)?.1.normalize_or_zero();
        match source {
            ConstructionGeom::Plane(f) if u.dot(f.z).abs() <= tol.angular => {
                return Err(invalid(tr!("pattern-error-in-plane")));
            }
            ConstructionGeom::Axis(a) if u.cross(a.dir).length() <= tol.angular => {
                return Err(invalid(tr!("pattern-error-along-axis")));
            }
            _ => {}
        }
    }
    Ok(())
}

/// Was sich beim Spiegeln nicht ändert oder nur umdreht, lehnt Fusion ab.
fn check_mirror(
    source: &ConstructionGeom,
    mirror: &Frame,
    tol: &Tolerance,
) -> Result<(), FeatureError> {
    let n = mirror.z.normalize_or_zero();
    let on = |p: DVec3| (p - mirror.origin).dot(n).abs() <= tol.linear;
    match source {
        ConstructionGeom::Plane(f) => {
            let across = f.z.dot(n).abs() <= tol.angular;
            let same = f.z.cross(n).length() <= tol.angular && on(f.origin);
            if across || same {
                return Err(invalid(tr!("mirror-error-plane")));
            }
        }
        ConstructionGeom::Axis(a) => {
            let across = a.dir.cross(n).length() <= tol.angular;
            let inside = a.dir.dot(n).abs() <= tol.angular && on(a.point);
            if across || inside {
                return Err(invalid(tr!("mirror-error-axis")));
            }
        }
        ConstructionGeom::Point(p) if on(*p) => {
            return Err(invalid(tr!("mirror-error-point")));
        }
        ConstructionGeom::Point(_) => {}
    }
    Ok(())
}

impl PatternStep {
    pub(super) fn compute_construction(
        &self,
        source: &ConstructionRef,
        doc: &Document,
        solids: &[&Solid],
        tol: &Tolerance,
    ) -> Result<Computed, FeatureError> {
        let geom = source.resolve(doc, tol)?;
        check_rows(&self.layout, &geom, doc, solids, tol)?;
        let motions = self.layout.motions(doc, solids, tol, || geom.middle())?;
        let placed = motions.into_iter().filter(|(at, _)| self.is_copy(at));
        Ok(Computed {
            placed: placed
                .map(|(at, motion)| ConstructionCopy {
                    number: place_number(at) as u32,
                    geom: geom.moved(&motion),
                    motion,
                })
                .collect(),
            ..Computed::default()
        })
    }
}

/// Nummer der einzigen Kopie beim Spiegeln.
const MIRRORED: u32 = 1;

pub(super) fn mirror_construction(
    source: &ConstructionRef,
    mirror: &Frame,
    motion: DMat4,
    doc: &Document,
    tol: &Tolerance,
) -> Result<Computed, FeatureError> {
    let geom = source.resolve(doc, tol)?;
    check_mirror(&geom, mirror, tol)?;
    Ok(Computed {
        placed: vec![ConstructionCopy {
            number: MIRRORED,
            geom: geom.moved(&motion),
            motion,
        }],
        ..Computed::default()
    })
}

/// Die Konstruktionsgeometrie, die ein Schritt „Anordnung“ oder „Spiegeln“ kopiert.
pub fn construction_source(kind: &FeatureKind) -> Option<&ConstructionRef> {
    let objects = match kind {
        FeatureKind::Pattern(p) => &p.objects,
        FeatureKind::Mirror(m) => &m.objects,
        _ => return None,
    };
    objects.construction()
}

fn placed_of(f: &Feature) -> &[ConstructionCopy] {
    match &f.result {
        Some(r) if f.status == FeatureStatus::Ok => &r.placed,
        _ => &[],
    }
}

fn copy_name(f: &Feature, number: u32) -> &str {
    copy_names(&f.kind)
        .and_then(|n| n.get(&number))
        .map_or("", String::as_str)
}

/// Zahl hinter `label` in einem Vorgabenamen wie „Ebene 2“.
fn default_number(name: &str, label: &str) -> Option<u64> {
    name.strip_prefix(label)?.strip_prefix(' ')?.parse().ok()
}

impl Document {
    /// Alle berechneten Kopien von Ebenen, Achsen und Punkten in der Reihenfolge des Verlaufs,
    /// auch hinter der Marke berechnete nicht (die haben kein Ergebnis).
    pub fn construction_copies(&self) -> impl Iterator<Item = PlacedConstruction<'_>> {
        self.features().iter().flat_map(|f| {
            placed_of(f).iter().map(|c| PlacedConstruction {
                id: FeatureId::copy(f.id, c.number),
                name: copy_name(f, c.number),
                geom: c.geom,
            })
        })
    }

    fn placed_copy(&self, id: FeatureId) -> Option<&ConstructionCopy> {
        let number = id.copy_number()?;
        placed_of(self.feature(id.owner())?)
            .iter()
            .find(|c| c.number == number)
    }

    /// Lage der Kopie `id`; sonst `None`.
    pub fn construction_copy(&self, id: FeatureId) -> Option<ConstructionGeom> {
        self.placed_copy(id).map(|c| c.geom)
    }

    /// Quelle der Kopie `id` und die Bewegung, die sie zur Kopie bringt.
    pub fn copy_origin(&self, id: FeatureId) -> Option<(&ConstructionRef, DMat4)> {
        let motion = self.placed_copy(id)?.motion;
        let source = construction_source(&self.feature(id.owner())?.kind)?;
        Some((source, motion))
    }

    /// Normale der Ebenenkopie `id`, wie Fusion sie zählt: die bewegte Normale der Quelle.
    pub(crate) fn copy_fusion_normal(&self, id: FeatureId, tol: &Tolerance) -> Option<DVec3> {
        let (ConstructionRef::Plane(base), motion) = self.copy_origin(id)? else {
            return None;
        };
        let n = fusion_normal(self, base, &[], tol).ok()?;
        Some(motion.transform_vector3(n))
    }

    /// Name eines Schritts oder einer Kopie von Konstruktionsgeometrie; leer, wenn es sie nie gab.
    pub fn object_name(&self, id: FeatureId) -> &str {
        match (self.feature(id.owner()), id.copy_number()) {
            (Some(f), None) => &f.name,
            (Some(f), Some(n)) => copy_name(f, n),
            (None, _) => "",
        }
    }

    /// Fehler für einen Bezug auf `id`, der keine Lage hat: bei einer Kopie, dass ihr Exemplar
    /// fehlt, sonst `other`.
    pub(crate) fn no_place(
        &self,
        id: FeatureId,
        other: impl FnOnce(String) -> String,
    ) -> FeatureError {
        let name = self.object_name(id).to_string();
        invalid(if id.copy_number().is_some() {
            tr!("pattern-error-copy-missing", name = name)
        } else {
            other(name)
        })
    }

    /// Benennt die Kopie `id` um.
    pub(crate) fn rename_construction_copy(
        &mut self,
        id: FeatureId,
        name: String,
    ) -> Result<(), FeatureError> {
        let slot = id.copy_number().and_then(|n| {
            let idx = self.index_of(id.owner())?;
            copy_names_mut(&mut self.features[idx].kind)?.get_mut(&n)
        });
        let slot = slot.ok_or(FeatureError::UnknownFeature)?;
        if *slot != name {
            *slot = name;
            self.edits += 1;
        }
        Ok(())
    }

    /// Größte Zahl in den Vorgabenamen „`label` n“ der Kopien, sonst 0.
    pub fn last_copy_number(&self, label: &str) -> u64 {
        self.features()
            .iter()
            .filter(|f| construction_source(&f.kind).is_some())
            .filter_map(|f| copy_names(&f.kind))
            .flat_map(|names| names.values())
            .filter_map(|n| default_number(n, label))
            .max()
            .unwrap_or(0)
    }

    /// Gibt neuen Kopien nach dem Rechnen den nächsten Vorgabenamen („Ebene 2“, wie Fusion). Ein
    /// vorhandener Name bleibt.
    pub(super) fn name_construction_copies(&mut self) {
        for idx in 0..self.features.len() {
            let f = &self.features[idx];
            let Some(source) = construction_source(&f.kind) else {
                continue;
            };
            let known = copy_names(&f.kind);
            let new: Vec<u32> = placed_of(f)
                .iter()
                .map(|c| c.number)
                .filter(|n| known.is_none_or(|k| !k.contains_key(n)))
                .collect();
            if new.is_empty() {
                continue;
            }
            let label = source.label();
            let steps = self.features.iter();
            let mut last = steps
                .filter_map(|f| default_number(&f.name, &label))
                .max()
                .unwrap_or(0)
                .max(self.last_copy_number(&label));
            if let Some(names) = copy_names_mut(&mut self.features[idx].kind) {
                for n in new {
                    last = last.saturating_add(1);
                    names.insert(n, format!("{label} {last}"));
                }
            }
        }
    }
}
