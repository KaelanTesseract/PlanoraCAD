//! Feature „Bohrung“ (TP 11): Datentypen, Bezüge und Prüfung der Eingaben. Das Profil rechnet
//! `hole_profile`, die Werkzeugkörper baut `hole_build`.

use std::fmt;

use planora_i18n::tr;
use planora_math::{DVec2, DVec3};
use planora_sketch::PointId;

use crate::clearance::{ClearanceStandard, Fastener, Fit};
use crate::compute::MAX_COORD_MM;
use crate::error::FeatureError;
use crate::extrude_options::Participants;
use crate::hole_profile::HoleShape;
use crate::model::FeatureId;
use crate::planes::{PlaneBase, PointRef, edge_dependencies};
use crate::points::CenterRef;
use crate::refs::EdgeRef;
use crate::thread_library::{self, TaperDims, ThreadDims, ThreadLibrary, ThreadStandard};

/// So viele Skizzenpunkte nimmt eine Bohrung höchstens; mehr entstehen nur in kaputten oder
/// präparierten Dateien und rechneten ohne Ende.
pub const MAX_HOLE_POINTS: usize = 10_000;

/// Beständige Nummer einer Bohrung in ihren Flächennamen (`Bohrung {Nummer} {Zone}`). Punkt-Ids
/// beginnen in jeder Skizze von vorn, darum gehört die Id der Skizze dazu. Beide Ids werden nicht
/// neu vergeben: Punkte bleiben nach dem Löschen als leerer Platz stehen, Feature-Ids zählen nur
/// hoch und stehen in der Datei.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum HoleKey {
    /// Einzelne Bohrung „An Punkt“; Anzeige „0“.
    Single,
    /// Bohrung aus einem Skizzenpunkt; Anzeige „{Skizze}.{Punkt}“, etwa „3.7“.
    Sketch { sketch: FeatureId, point: PointId },
}

impl fmt::Display for HoleKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            HoleKey::Single => f.write_str("0"),
            HoleKey::Sketch { sketch, point } => write!(f, "{}.{}", sketch.0, point.index()),
        }
    }
}

/// Punkt der Platzierung „An Punkt“: frei in Koordinaten der Platzierungsebene oder als Bezug.
#[derive(Clone, Debug, PartialEq)]
pub enum HolePoint {
    Free(DVec2),
    At(PointRef),
    Center(CenterRef),
    EdgeMid(EdgeRef),
}

/// Bezugskante der Platzierung „An Punkt“. Die Seite steht fest und hängt nicht am Punkt, damit
/// die Bohrung beim Ändern des Körpers auf ihrer Seite bleibt.
#[derive(Clone, Debug, PartialEq)]
pub struct HoleEdge {
    pub edge: EdgeRef,
    /// Abstand in mm zur Innenseite: dorthin, wo an dieser Kante die Platzierungsfläche liegt
    /// (für fremde Kanten siehe [`crate::hole_edge_at`]). Negativ nimmt die andere Seite.
    pub distance: f64,
    /// Der Abstand zählt zur anderen Seite, von der Fläche weg.
    pub opposite: bool,
}

/// Lage der Bohrungen.
#[derive(Clone, Debug, PartialEq)]
pub enum HolePlacement {
    AtPoint {
        plane: PlaneBase,
        point: HolePoint,
        /// Höchstens zwei Bezugskanten.
        edges: Vec<HoleEdge>,
    },
    /// Je Skizzenpunkt eine Bohrung.
    FromSketch(Vec<(FeatureId, PointId)>),
}

/// Ziel der Grenze „Bis“.
#[derive(Clone, Debug, PartialEq)]
pub enum HoleTarget {
    Base(PlaneBase),
    Point(PointRef),
}

/// Grenze der Bohrung; der Abstand zählt ab der Platzierungsebene bis zur Schulter (mm). „Bis“ hat
/// wie in Fusion keinen Versatz, und „Richtung umkehren“ wirkt dort nicht.
#[derive(Clone, Debug, PartialEq)]
pub enum HoleExtent {
    Distance(f64),
    To { target: HoleTarget },
    All,
}

/// Zylindrisches Gewinde mit den gerechneten Maßen. Gerechnet wird immer mit `dims`; die
/// Bezeichnung wird nur beim Anlegen in der Bibliothek nachgeschlagen ([`ThreadSpec::from_library`]).
#[derive(Clone, Debug, PartialEq)]
pub struct ThreadSpec {
    pub standard: ThreadStandard,
    pub designation: String,
    pub class: String,
    pub right_handed: bool,
    pub dims: ThreadDims,
}

impl ThreadSpec {
    /// Innen- oder Außengewinde aus der Bibliothek; `InvalidInput`, wenn sie Bezeichnung oder Klasse nicht kennt.
    pub fn from_library(
        library: &ThreadLibrary,
        standard: ThreadStandard,
        designation: &str,
        class: &str,
        internal: bool,
        right_handed: bool,
    ) -> Result<ThreadSpec, FeatureError> {
        let dims = library
            .dims(standard, designation, class, internal)
            .ok_or_else(|| {
                FeatureError::InvalidInput(tr!(
                    "hole-error-thread-unknown",
                    designation = designation,
                    class = class
                ))
            })?;
        Ok(ThreadSpec {
            standard,
            designation: designation.to_string(),
            class: class.to_string(),
            right_handed,
            dims,
        })
    }
}

/// Gewindebereich: Länge ab der Platzierungsebene, Versatz ab dem Boden der Senkung (mm).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ThreadRange {
    pub length: f64,
    pub offset: f64,
}

/// Gewindetyp der Bohrung.
#[derive(Clone, Debug, PartialEq)]
pub enum HoleTap {
    None,
    /// Durchgangsloch. Die Schraube füllt nur die Felder vor; gebohrt wird mit `diameter`.
    Clearance {
        standard: ClearanceStandard,
        fastener: Fastener,
        size: String,
        fit: Fit,
    },
    Tapped {
        thread: ThreadSpec,
        /// `None` = volle Länge.
        range: Option<ThreadRange>,
        /// Echte Gänge am Körper; `false` = nur die Linie der Ansicht.
        modeled: bool,
    },
    Tapered {
        standard: ThreadStandard,
        designation: String,
        dims: TaperDims,
    },
}

impl HoleTap {
    /// Kegeliges Gewinde aus der Bibliothek; `InvalidInput` bei unbekannter Bezeichnung.
    pub fn tapered(standard: ThreadStandard, designation: &str) -> Result<HoleTap, FeatureError> {
        let dims = thread_library::taper_dims(standard, designation).ok_or_else(|| {
            FeatureError::InvalidInput(tr!("hole-error-taper-unknown", designation = designation))
        })?;
        Ok(HoleTap::Tapered {
            standard,
            designation: designation.to_string(),
            dims,
        })
    }
}

/// Eine oder mehrere gleiche Bohrungen. Maße in mm, Winkel in Grad.
#[derive(Clone, Debug, PartialEq)]
pub struct HoleFeature {
    pub placement: HolePlacement,
    pub shape: HoleShape,
    pub tap: HoleTap,
    /// Zählt nicht bei `Tapped` und `Tapered` ([`HoleFeature::drill_diameter`]).
    pub diameter: f64,
    /// `None` = flach.
    pub tip_angle: Option<f64>,
    pub extent: HoleExtent,
    /// Richtung umkehren: mit statt gegen die Normale der Platzierungsebene.
    pub flip: bool,
    pub participants: Participants,
    /// Letzte Lage gewählter Skizzenpunkte, die seither gelöscht wurden: Ihre Bohrungen bleiben mit
    /// einer Warnung stehen (Fusion-Messung A2). Leer, solange es alle Punkte gibt.
    pub kept: Vec<KeptPoint>,
}

/// Ein gelöschter Skizzenpunkt einer Bohrung, in Koordinaten der Skizze.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct KeptPoint {
    pub sketch: FeatureId,
    pub point: PointId,
    pub at: DVec3,
}

impl HoleFeature {
    /// Gebohrter Durchmesser: Kernmaß beim Gewinde, Kernloch beim kegeligen, sonst `diameter`.
    pub fn drill_diameter(&self) -> f64 {
        match &self.tap {
            HoleTap::None | HoleTap::Clearance { .. } => self.diameter,
            HoleTap::Tapped { thread, .. } => thread.dims.minor,
            HoleTap::Tapered { dims, .. } => dims.drill,
        }
    }

    /// Alle Features, auf die die Bohrung verweist; aufsteigend sortiert, ohne Doppelte.
    pub fn dependencies(&self) -> Vec<FeatureId> {
        let mut d = Vec::new();
        match &self.placement {
            HolePlacement::AtPoint {
                plane,
                point,
                edges,
            } => {
                plane.dependencies(&mut d);
                match point {
                    HolePoint::Free(_) => {}
                    HolePoint::At(p) => p.dependencies(&mut d),
                    HolePoint::Center(CenterRef::Edge(e)) | HolePoint::EdgeMid(e) => {
                        edge_dependencies(e, &mut d)
                    }
                    HolePoint::Center(CenterRef::SketchCurve { sketch, .. }) => d.push(*sketch),
                    HolePoint::Center(CenterRef::Face(f)) => d.push(FeatureId(f.origin)),
                }
                for e in edges {
                    edge_dependencies(&e.edge, &mut d);
                }
            }
            HolePlacement::FromSketch(points) => d.extend(points.iter().map(|(s, _)| *s)),
        }
        if let HoleExtent::To { target } = &self.extent {
            match target {
                HoleTarget::Base(b) => b.dependencies(&mut d),
                HoleTarget::Point(p) => p.dependencies(&mut d),
            }
        }
        if let Participants::Fixed(list) = &self.participants {
            d.extend(list.iter().map(|b| b.feature));
        }
        d.sort();
        d.dedup();
        d
    }

    /// Prüft vor jeder Rechnung, dass alle Zahlen endlich und im darstellbaren Bereich sind. Ob
    /// die Maße zueinander passen, prüft `hole_profile`.
    pub(crate) fn check(&self) -> Result<(), FeatureError> {
        // Beim Gewinde zählt das Feld `diameter` nicht.
        let mut values = vec![self.drill_diameter()];
        values.extend(self.tip_angle);
        match self.shape {
            HoleShape::Simple => {}
            HoleShape::Counterbore { diameter, depth } => values.extend([diameter, depth]),
            HoleShape::Countersink { diameter, angle } => values.extend([diameter, angle]),
        }
        match &self.extent {
            HoleExtent::Distance(v) => values.push(*v),
            HoleExtent::To { .. } | HoleExtent::All => {}
        }
        if let HolePlacement::AtPoint { point, edges, .. } = &self.placement {
            if let HolePoint::Free(p) = point {
                values.extend([p.x, p.y]);
            }
            values.extend(edges.iter().map(|e| e.distance));
        }
        if let HoleTap::Tapped { range: Some(r), .. } = &self.tap {
            values.extend([r.length, r.offset]);
        }
        if values
            .iter()
            .all(|v| v.is_finite() && v.abs() <= MAX_COORD_MM)
        {
            Ok(())
        } else {
            Err(FeatureError::OutOfRange(tr!("feature-what-hole")))
        }
    }
}
