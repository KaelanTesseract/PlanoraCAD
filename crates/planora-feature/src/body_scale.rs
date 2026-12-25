//! Schritt „Maßstab“ für Körper (TP 9 E3, Messung S1 bis S8): streckt die gewählten Körper entlang
//! der Weltachsen um einen gemeinsamen Punkt. Die Form rechnet [`Solid::scaled`] im Kernel.

use planora_i18n::tr;
use planora_kernel::{KernelError, Solid};
use planora_math::{DMat4, DQuat, DVec3};

use crate::compute::check_extent;
use crate::error::FeatureError;
use crate::model::{BodyRef, Document, FeatureId};
use crate::placement::{chosen_bodies, snap_point, solids_at};
use crate::planes::PointRef;
use crate::ucs::SnapRef;

/// Schritt „Maßstab“: dieselben Faktoren für alle Körper. `point` bleibt liegen; er gilt am Stand
/// direkt vor dem Schritt, auch wenn er an einem der skalierten Körper sitzt.
#[derive(Clone, Debug, PartialEq)]
pub struct BodyScale {
    pub bodies: Vec<BodyRef>,
    pub point: PointRef,
    pub factors: ScaleFactors,
}

/// „Skalierungstyp“ mit seinen Faktoren (ohne Einheit, größer als 0).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ScaleFactors {
    /// „Einheitlich“.
    Uniform(f64),
    /// „Nicht einheitlich“: je ein Faktor entlang der Weltachsen X, Y, Z.
    Axes(DVec3),
}

impl ScaleFactors {
    /// Faktoren entlang der Weltachsen.
    pub fn per_axis(self) -> DVec3 {
        match self {
            ScaleFactors::Uniform(f) => DVec3::splat(f),
            ScaleFactors::Axes(f) => f,
        }
    }
}

/// Ist `f` als Faktor zulässig? Fusion nimmt jede Zahl über 0 (S3, S4); zu kleine oder zu große
/// Ergebnisse lehnt erst die Rechnung ab.
pub(crate) fn valid_factor(f: f64) -> bool {
    f.is_finite() && f > 0.0
}

impl BodyScale {
    /// Features, auf die der Schritt verweist (unsortiert, mit Doppelten).
    pub fn dependencies(&self) -> Vec<FeatureId> {
        let mut out = self.point_dependencies();
        out.extend(self.bodies.iter().map(|b| b.feature));
        out
    }

    /// Features, an denen der Punkt hängt.
    pub(crate) fn point_dependencies(&self) -> Vec<FeatureId> {
        let mut out = Vec::new();
        self.point.dependencies(&mut out);
        out
    }

    /// Prüft Auswahl und Faktoren, bevor der Kernel rechnet.
    pub(crate) fn check(&self) -> Result<(), FeatureError> {
        if self.bodies.is_empty() {
            return Err(FeatureError::InvalidInput(tr!("move-error-no-body")));
        }
        let factors = self.factors.per_axis().to_array();
        if factors.into_iter().all(valid_factor) {
            Ok(())
        } else {
            Err(FeatureError::InvalidInput(
                KernelError::InvalidScale.to_string(),
            ))
        }
    }

    /// Der Punkt, der liegen bleibt; `visible` ist der Stand direkt vor dem Schritt.
    fn fixed_point(&self, doc: &Document, visible: &[BodyRef]) -> Result<DVec3, FeatureError> {
        let (_, solids) = solids_at(doc, visible);
        let snap = SnapRef::Point(self.point.clone());
        snap_point(doc, &snap, &solids, &doc.kernel.tolerance)
    }

    /// Die Streckung des Schritts als Abbildung; `visible` wie bei [`BodyScale::compute`].
    pub(crate) fn matrix(
        &self,
        doc: &Document,
        visible: &[BodyRef],
    ) -> Result<DMat4, FeatureError> {
        let point = self.fixed_point(doc, visible)?;
        let factors = self.factors.per_axis();
        Ok(DMat4::from_scale_rotation_translation(
            factors,
            DQuat::IDENTITY,
            point - point * factors,
        ))
    }

    /// Die skalierten Körper in der Reihenfolge von `bodies`; `visible` ist der Stand direkt vor
    /// dem Schritt. Lässt sich ein Körper nicht skalieren, nennt der Fehler ihn und den Grund.
    pub(crate) fn compute(
        &self,
        doc: &Document,
        visible: &[BodyRef],
    ) -> Result<Vec<Solid>, FeatureError> {
        let bodies = chosen_bodies(doc, visible, &self.bodies)?;
        let point = self.fixed_point(doc, visible)?;
        let factors = self.factors.per_axis();
        self.bodies
            .iter()
            .zip(bodies)
            .map(|(r, s)| {
                let out = s
                    .scaled(point, factors)
                    .map_err(|e| failed(doc, *r, &e.to_string()))?;
                check_extent(&out).map_err(|e| failed(doc, *r, &e.to_string()))?;
                Ok(out)
            })
            .collect()
    }
}

fn failed(doc: &Document, body: BodyRef, reason: &str) -> FeatureError {
    FeatureError::InvalidInput(tr!(
        "scale-error-body",
        name = doc.body_display_name(body).unwrap_or_default(),
        reason = reason
    ))
}
