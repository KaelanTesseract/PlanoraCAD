//! Rückweg von der Kopie einer Anordnung zu ihrem Original: „Angepasst“ baut das Werkzeug am Ort
//! des Originals neu und holt dafür seine Grenzen („Auf Objekt“, „Alle“, Start „Objekt“) dorthin
//! zurück. Gehört das Ziel zu einem der angeordneten Schritte, wandert es wie in Fusion mit der
//! Kopie mit und liegt vom Original aus gesehen, wo es war.

use crate::extrude_options::ExtentTarget;
use crate::model::FeatureId;
use crate::planes::{PlaneBase, PointRef};
use crate::refs::EdgeRef;
use planora_kernel::Solid;
use planora_math::DMat4;
use std::sync::Arc;

/// Eine Ebene der Verschachtelung: Lage der Kopie, die Anordnung und ihre Schritte.
pub(crate) struct Level {
    pub(crate) matrix: DMat4,
    pub(crate) id: FeatureId,
    pub(crate) steps: Arc<[FeatureId]>,
}

/// Die Ebenen von innen nach außen; leer für das Original selbst.
#[derive(Default)]
pub(crate) struct Home(Vec<Level>);

impl Home {
    pub(crate) fn new(levels: Vec<Level>) -> Self {
        Self(levels)
    }

    pub(crate) fn is_original(&self) -> bool {
        self.0.is_empty()
    }

    /// Bringt etwas, das keiner der Schritte gemacht hat, vom Ort der Kopie zum Original.
    pub(crate) fn fixed(&self) -> DMat4 {
        self.back(None)
    }

    /// Wie [`Home::fixed`] für eine Fläche des Schritts `maker`.
    fn made_by(&self, maker: u64) -> DMat4 {
        self.back(Some(maker))
    }

    fn back(&self, maker: Option<u64>) -> DMat4 {
        let mut maker = maker;
        let (mut tool, mut target) = (DMat4::IDENTITY, DMat4::IDENTITY);
        let mut along = true;
        for l in &self.0 {
            tool = l.matrix * tool;
            if maker.is_some_and(|m| l.steps.contains(&FeatureId(m))) {
                target = l.matrix * target;
                maker = Some(l.id.0);
            } else {
                along = false;
            }
        }
        // Ohne Rundungsrest, wenn das Ziel jede Bewegung mitmacht.
        if along {
            DMat4::IDENTITY
        } else {
            tool.inverse() * target
        }
    }

    pub(crate) fn base(&self, base: &PlaneBase) -> DMat4 {
        match base {
            PlaneBase::Face(r) => self.made_by(r.origin),
            _ => self.fixed(),
        }
    }

    pub(crate) fn target(&self, target: &ExtentTarget) -> DMat4 {
        match target {
            ExtentTarget::Base(b) => self.base(b),
            ExtentTarget::Vertex(v) => self.edge(&v.edge),
        }
    }

    pub(crate) fn point(&self, point: &PointRef) -> DMat4 {
        match point {
            PointRef::EdgeEnd { edge, .. } => self.edge(edge),
            _ => self.fixed(),
        }
    }

    fn edge(&self, edge: &EdgeRef) -> DMat4 {
        let own = |o: &u64| self.0.iter().any(|l| l.steps.contains(&FeatureId(*o)));
        self.back([&edge.a, &edge.b].into_iter().map(|r| r.origin).find(own))
    }

    /// Alle Lagen, an denen der Körper `s` neben dem Werkzeug steht: sein eigener Ort und, wenn
    /// ein angeordneter Schritt an ihm mitgebaut hat, der seiner Kopie.
    pub(crate) fn body(&self, s: &Solid) -> Vec<DMat4> {
        let mut out = vec![self.fixed()];
        for tag in s.faces.iter().filter_map(|(_, f)| f.tag.as_ref()) {
            let m = self.made_by(tag.origin);
            if !out.contains(&m) {
                out.push(m);
            }
        }
        out
    }
}
