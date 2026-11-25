use planora_kernel::{Curve, Edge, Face, Id, Solid};
use planora_math::{DVec3, Frame};
use planora_mesh::Mesh;
use std::sync::Arc;

/// Ein messbares Element, alles in Weltkoordinaten.
#[derive(Clone, Debug)]
pub enum Element {
    Point(DVec3),
    Edge {
        solid: Arc<Solid>,
        edge: Id<Edge>,
    },
    Face {
        solid: Arc<Solid>,
        face: Id<Face>,
    },
    Body {
        solid: Arc<Solid>,
    },
    MeshBody {
        mesh: Arc<Mesh>,
    },
    /// Unbeschränkte Ebene.
    Plane {
        frame: Frame,
    },
    /// Skizzenkurve in Weltkoordinaten.
    Curve {
        curve: Curve,
        t0: f64,
        t1: f64,
    },
    /// Skizzenprofil: Schleifen aus Kurvenstücken.
    Profile {
        loops: Vec<Vec<(Curve, f64, f64)>>,
        frame: Frame,
    },
}

/// Kürzester Abstand mit den beiden Fußpunkten (`a` auf dem ersten, `b` auf dem zweiten Element).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Closest {
    pub distance: f64,
    pub a: DVec3,
    pub b: DVec3,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MeasureError {
    Cancelled,
    Unsupported,
}

/// Abbruchprüfung: liefert `true`, sobald die Rechnung enden soll.
pub type Cancel<'a> = &'a dyn Fn() -> bool;
