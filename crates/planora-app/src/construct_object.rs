//! Ebenen, Achsen, Punkte und Benutzerkoordinatensysteme im Dokument: eigene Schritte und die
//! Kopien, die „Anordnung“ und „Spiegeln“ von ihnen anlegen (TP 12). Browser, Ansicht, Auswahl und
//! Sichtbarkeit fragen hier, damit eine Kopie sich überall wie ihr Vorbild verhält.

use crate::extrude_preview::ShownCopy;
use crate::isolate;
use crate::selectable::lockable;
use crate::state::AppState;
use planora_feature::pattern::construct::{ConstructionGeom, ConstructionRef};
use planora_feature::planes::PlaneBase;
use planora_feature::{FeatureId, FeatureKind};
use planora_i18n::tr;
use planora_math::{DMat4, DVec3, Frame};
use planora_render::PlaneRect;

/// Art eines Konstruktionsobjekts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConstructKind {
    Plane,
    Axis,
    Point,
    Ucs,
}

/// Ein Konstruktionsobjekt für Listen: ein Schritt oder eine Kopie.
#[derive(Clone, Debug, PartialEq)]
pub struct ConstructObject {
    pub id: FeatureId,
    pub kind: ConstructKind,
    pub name: String,
}

fn kind_of_step(kind: &FeatureKind) -> Option<ConstructKind> {
    match kind {
        FeatureKind::Plane(_) => Some(ConstructKind::Plane),
        FeatureKind::Axis(_) => Some(ConstructKind::Axis),
        FeatureKind::Point(_) => Some(ConstructKind::Point),
        FeatureKind::Ucs(_) => Some(ConstructKind::Ucs),
        _ => None,
    }
}

fn kind_of_geom(geom: &ConstructionGeom) -> ConstructKind {
    match geom {
        ConstructionGeom::Plane(_) => ConstructKind::Plane,
        ConstructionGeom::Axis(_) => ConstructKind::Axis,
        ConstructionGeom::Point(_) => ConstructKind::Point,
    }
}

impl AppState {
    /// Art des Konstruktionsobjekts `id` (Schritt oder vorhandene Kopie); sonst `None`.
    pub fn construct_kind(&self, id: FeatureId) -> Option<ConstructKind> {
        if id.copy_number().is_some() {
            return self
                .document
                .construction_copy(id)
                .map(|g| kind_of_geom(&g));
        }
        kind_of_step(&self.document.feature(id)?.kind)
    }

    /// Ist `id` eine Kopie von Konstruktionsgeometrie, die es gerade gibt?
    pub fn is_construction_copy(&self, id: FeatureId) -> bool {
        self.document.construction_copy(id).is_some()
    }

    /// Alle Konstruktionsobjekte in der Reihenfolge des Verlaufs; Kopien stehen an der Stelle
    /// ihrer Anordnung.
    pub fn construct_objects(&self) -> Vec<ConstructObject> {
        let mut copies = self.document.construction_copies().peekable();
        let mut out = Vec::new();
        for f in self.document.features() {
            if let Some(kind) = kind_of_step(&f.kind) {
                let name = f.name.clone();
                out.push(ConstructObject {
                    id: f.id,
                    kind,
                    name,
                });
            }
            while let Some(c) = copies.next_if(|c| c.id.owner() == f.id) {
                out.push(ConstructObject {
                    id: c.id,
                    kind: kind_of_geom(&c.geom),
                    name: c.name.to_string(),
                });
            }
        }
        out
    }

    /// Hat `id` ein Auge im Browser (Skizze, Konstruktionsobjekt, Leinwand)?
    pub(crate) fn can_hide(&self, id: FeatureId) -> bool {
        self.is_construction_copy(id)
            || self
                .document
                .feature(id)
                .is_some_and(|f| isolate::hideable(&f.kind))
    }

    /// Lässt sich `id` sperren („Nicht auswählbar“)?
    pub(crate) fn can_lock(&self, id: FeatureId) -> bool {
        self.is_construction_copy(id)
            || self.document.feature(id).is_some_and(|f| lockable(&f.kind))
    }

    /// Die sichtbaren Kopien, ohne die der gerade bearbeiteten Anordnung.
    pub(crate) fn copies_in_view(
        &self,
    ) -> impl Iterator<Item = (FeatureId, ConstructionGeom)> + '_ {
        self.document
            .construction_copies()
            .map(|c| (c.id, c.geom))
            .filter(|(id, _)| !self.feature_hidden_in_view(*id))
            .filter(|(id, _)| self.construct_editing != Some(id.owner()))
    }

    /// Rechteck einer Ebenenkopie: das Rechteck ihres Vorbilds an der neuen Lage.
    pub(crate) fn copied_plane_rect(&self, id: FeatureId) -> Option<PlaneRect> {
        let (source, motion) = self.document.copy_origin(id)?;
        self.moved_plane_rect(source, motion, self.document.plane_frame(id)?)
    }

    fn moved_plane_rect(
        &self,
        source: &ConstructionRef,
        motion: DMat4,
        mut frame: Frame,
    ) -> Option<PlaneRect> {
        let ConstructionRef::Plane(base) = source else {
            return None;
        };
        let source = match base {
            PlaneBase::Standard(p) => self.origin_plane_rect(*p)?,
            PlaneBase::Plane(p) => self.plane_rect(*p)?,
            PlaneBase::Ucs(u, p) => self.ucs_plane_rect(*u, *p)?,
            PlaneBase::Face(_) => return None,
        };
        let center: DVec3 = motion.transform_point3(source.frame.origin);
        frame.origin = center;
        center.is_finite().then_some(PlaneRect {
            frame,
            half: source.half,
        })
    }

    fn previewed_copies(&self) -> &[ShownCopy] {
        self.extrude_preview.as_ref().map_or(&[], |p| p.copies())
    }

    /// Ebenen, die das offene Fenster „Anordnung“ oder „Spiegeln“ anlegen würde.
    pub fn previewed_planes(&self) -> Vec<PlaneRect> {
        let rect = |c: &ShownCopy| match c.geom {
            ConstructionGeom::Plane(f) => self.moved_plane_rect(&c.source, c.motion, f),
            _ => None,
        };
        self.previewed_copies().iter().filter_map(rect).collect()
    }

    /// Wie [`Self::previewed_planes`] für Achsen, als gezeichnete Strecken.
    pub fn previewed_axes(&self) -> Vec<(DVec3, DVec3)> {
        let segment = |c: &ShownCopy| match &c.geom {
            ConstructionGeom::Axis(a) => self.axis_display(a),
            _ => None,
        };
        self.previewed_copies().iter().filter_map(segment).collect()
    }

    /// Wie [`Self::previewed_planes`] für Punkte.
    pub fn previewed_points(&self) -> Vec<DVec3> {
        let at = |c: &ShownCopy| match c.geom {
            ConstructionGeom::Point(p) => Some(p),
            _ => None,
        };
        self.previewed_copies().iter().filter_map(at).collect()
    }

    /// Hinweis, wenn eine Kopie gelöscht werden soll: Sie gehört zu ihrer Anordnung.
    pub(crate) fn copy_delete_hint(&self, id: FeatureId) -> Option<String> {
        self.is_construction_copy(id).then(|| {
            tr!(
                "pattern-copy-delete",
                name = self.document.object_name(id.owner())
            )
        })
    }
}
