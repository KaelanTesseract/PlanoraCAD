//! Bauer für Verbund-Anleitungen (`bodies::insert_compound` und `bodies::replace_compound`).
//!
//! ```
//! use planora_plugin::Compound;
//! use planora_plugin::types::{ExtrudeDirection, Placement, Profile, Segment, Shape, StepOp};
//!
//! fn rechteck(x1: f64, y1: f64) -> Profile {
//!     Profile {
//!         outer: vec![
//!             Segment::Line((0.0, 0.0, x1, 0.0)),
//!             Segment::Line((x1, 0.0, x1, y1)),
//!             Segment::Line((x1, y1, 0.0, y1)),
//!             Segment::Line((0.0, y1, 0.0, 0.0)),
//!         ],
//!         holes: vec![],
//!         key: String::new(),
//!     }
//! }
//! let xy = Placement { origin: (0.0, 0.0, 0.0), x_dir: (1.0, 0.0, 0.0), normal: (0.0, 0.0, 1.0) };
//! let rezept = Compound::new()
//!     .shape("block", StepOp::New, Shape::extrude(xy, rechteck(40.0, 40.0), 20.0))
//!     .shape(
//!         "konisch",
//!         StepOp::Join,
//!         Shape::extrude(xy, rechteck(10.0, 10.0), 5.0).direction(ExtrudeDirection::Reverse).taper(10.0),
//!     )
//!     .build();
//! assert_eq!(rezept.steps.len(), 2);
//! ```

use crate::types::{
    BlendStep, CompoundRecipe, CompoundStep, Copies, EdgePick, ExtrudeDirection, ExtrudeRecipe,
    Placement, Profile, RevolveRecipe, Shape, ShapeStep, StepOp, TaperedExtrude,
};

impl Shape {
    /// Extrusion des Profils auf der Ebene `plane` um `depth` mm in Richtung der Normalen, gerade
    /// Wände. Richtung und Verjüngung stellen [`Shape::direction`] und [`Shape::taper`] ein.
    #[must_use]
    pub fn extrude(plane: Placement, profile: Profile, depth: f64) -> Shape {
        Shape::Extrude(TaperedExtrude {
            base: ExtrudeRecipe {
                plane,
                profile,
                depth,
                direction: ExtrudeDirection::OneSide,
            },
            taper: 0.0,
        })
    }

    /// Drehung des Profils auf der Ebene `plane` um die Achse `axis` (x1, y1, x2, y2 in der
    /// Ebene) um `angle` Grad.
    #[must_use]
    pub fn revolve(
        plane: Placement,
        profile: Profile,
        axis: (f64, f64, f64, f64),
        angle: f64,
    ) -> Shape {
        Shape::Revolve(RevolveRecipe {
            plane,
            profile,
            axis,
            angle,
        })
    }

    /// Verjüngungswinkel in Grad (positiv: Der Querschnitt wird entlang der Extrusionsrichtung
    /// größer, Löcher werden kleiner). Bei einer Drehung ohne Wirkung.
    #[must_use]
    pub fn taper(mut self, deg: f64) -> Shape {
        if let Shape::Extrude(e) = &mut self {
            e.taper = deg;
        }
        self
    }

    /// Richtung der Extrusion. Bei einer Drehung ohne Wirkung.
    #[must_use]
    pub fn direction(mut self, direction: ExtrudeDirection) -> Shape {
        if let Shape::Extrude(e) = &mut self {
            e.base.direction = direction;
        }
        self
    }
}

/// Baut eine Verbund-Anleitung Schritt für Schritt auf.
///
/// Die Schlüssel der Schritte sind eindeutig und bestehen aus 1 bis 64 Zeichen aus `a-z`, `0-9`,
/// `-` und `_`; der erste Schritt ist ein Formteil mit [`StepOp::New`], alle späteren verknüpfen
/// mit dem bisherigen Körper. Was die Anleitung verletzt, meldet erst `insert_compound` (im
/// Programm und im Test-Host gleich).
#[derive(Clone, Debug, Default)]
pub struct Compound {
    steps: Vec<CompoundStep>,
}

impl Compound {
    /// Eine leere Anleitung.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Hängt ein Formteil an, einmal und ohne Kopien ([`Compound::copies`] ändert das).
    pub fn shape(&mut self, key: &str, op: StepOp, shape: Shape) -> &mut Self {
        self.steps.push(CompoundStep::Shape(ShapeStep {
            key: key.to_string(),
            op,
            shape,
            copies: Copies::Once,
        }));
        self
    }

    /// Setzt die Kopien des zuletzt hinzugefügten Formteils. Gibt es noch kein Formteil, ist das
    /// ein Fehler des Aufrufers und endet mit einer Panik: Eine stille Wirkungslosigkeit fände der
    /// Test erst am Programm.
    pub fn copies(&mut self, copies: Copies) -> &mut Self {
        let letztes = self.steps.iter_mut().rev().find_map(|s| match s {
            CompoundStep::Shape(s) => Some(s),
            _ => None,
        });
        match letztes {
            Some(s) => s.copies = copies,
            None => panic!("Compound::copies gilt für das zuletzt hinzugefügte Formteil"),
        }
        self
    }

    /// Verrundet die Kanten `edges` mit dem Radius `radius` (mm) im Stand nach allen vorigen
    /// Schritten.
    pub fn fillet(&mut self, key: &str, edges: &[EdgePick], radius: f64) -> &mut Self {
        self.steps
            .push(CompoundStep::Fillet(blend(key, edges, radius)));
        self
    }

    /// Fasen der Kanten `edges` mit dem Abstand `distance` (mm, gleichschenklig).
    pub fn chamfer(&mut self, key: &str, edges: &[EdgePick], distance: f64) -> &mut Self {
        self.steps
            .push(CompoundStep::Chamfer(blend(key, edges, distance)));
        self
    }

    /// Die fertige Anleitung (der Bauer bleibt benutzbar).
    #[must_use]
    pub fn build(&self) -> CompoundRecipe {
        CompoundRecipe {
            steps: self.steps.clone(),
        }
    }
}

fn blend(key: &str, edges: &[EdgePick], size: f64) -> BlendStep {
    BlendStep {
        key: key.to_string(),
        edges: edges.to_vec(),
        size,
    }
}
