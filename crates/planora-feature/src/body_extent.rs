//! Hülle und Volumen der Körper eines Ersteller-Features (Festlegung 2: die Körper-Kennung ist
//! die Kennung des Features, das den Körper angelegt hat). Die einzige Stelle dafür: Die
//! Plug-in-Dienste `bodies.own` und `model.bodies` nutzen sie beide.

use crate::model::{Document, FeatureId};
use planora_kernel::Solid;
use planora_math::DVec3;
use planora_mesh::{Mesh, TessellationOptions, mass_properties, tessellate};

/// Hülle (Weltkoordinaten, mm) und Volumen (mm³) der sichtbaren Körper eines Erstellers.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BodyExtent {
    pub min: DVec3,
    pub max: DVec3,
    /// `None`, sobald ein Netz-Körper dabei ist oder ein Körper sich nicht geschlossen vernetzen
    /// lässt (das Volumen wäre dann keine Aussage).
    pub volume: Option<f64>,
}

impl Document {
    /// Hülle und Volumen der sichtbaren Körper, die `creator` angelegt hat (über Verschieben,
    /// Verrunden und Boolesch hinweg, [`Document::body_creator`]); `None`, wenn keiner sichtbar
    /// ist. B-rep-Körper werden mit der Vorgabe-Genauigkeit vernetzt (Volumen aus dem Netz),
    /// Netz-Körper liefern nur die Hülle ihrer Punkte.
    pub fn creator_extent(&self, creator: FeatureId) -> Option<BodyExtent> {
        let solids = self
            .visible_bodies()
            .into_iter()
            .filter(|v| self.body_creator(v.body) == creator)
            .map(|v| v.solid);
        let meshes: Vec<Mesh> = self
            .visible_meshes()
            .into_iter()
            .filter(|v| self.body_creator(v.body) == creator)
            .map(|v| v.mesh.placed(&v.transform))
            .collect();
        extent_of(solids, &meshes)
    }
}

/// Hülle und Volumen einer Gruppe von Körpern (die Körper eines Erstellers): B-rep-Körper
/// vernetzt, Netz-Körper (schon platziert) nur als Hülle ihrer Punkte. Die einzige Rechnung dafür;
/// [`Document::creator_extent`] und der Speicher der Plug-in-Dienste nutzen sie beide.
pub fn extent_of<'a>(
    solids: impl IntoIterator<Item = &'a Solid>,
    meshes: &[Mesh],
) -> Option<BodyExtent> {
    let mut lo = DVec3::splat(f64::INFINITY);
    let mut hi = DVec3::splat(f64::NEG_INFINITY);
    let mut volume = Some(0.0);
    let mut any = false;
    for solid in solids {
        any = true;
        match tessellate(solid, &TessellationOptions::default()) {
            Ok(mesh) => {
                let m = mass_properties(&mesh);
                lo = lo.min(m.bbox.0);
                hi = hi.max(m.bbox.1);
                volume = volume.filter(|_| m.closed).map(|s| s + m.volume.abs());
            }
            Err(_) => volume = None,
        }
    }
    for mesh in meshes {
        any = true;
        volume = None;
        for &p in &mesh.positions {
            lo = lo.min(p);
            hi = hi.max(p);
        }
    }
    if !any {
        return None;
    }
    if !(lo.is_finite() && hi.is_finite()) {
        // Kein Punkt (leere Vernetzung): Ursprung wie `planora_mesh::mass_properties`.
        lo = DVec3::ZERO;
        hi = DVec3::ZERO;
    }
    Some(BodyExtent {
        min: lo,
        max: hi,
        volume,
    })
}
