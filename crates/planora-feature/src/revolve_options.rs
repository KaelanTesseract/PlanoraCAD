//! Optionen des Drehens wie in Fusion (TP 5b, Spec §4 und §6): Achse, Grenztyp je Seite,
//! Richtung, Operation und beteiligte Körper.
//!
//! Das Feld `options` von [`FeatureKind::Revolve`](crate::FeatureKind) ist `None`, solange alles
//! beim Alten ist (volle Drehung um die Achse des Features, neuer Körper); nur dann bleibt die
//! Projektdatei in ihrem alten Format. Dieses Modul hält nur Daten; gerechnet wird anderswo.

use crate::extrude_options::{BodyOp, ExtentTarget, Participants};
use crate::formulas::FieldKey;
use crate::model::FeatureId;
use crate::planes::{AxisRef, edge_dependencies};
use crate::refs::FaceRef;

/// Die Drehachse der Optionen: eine Achse wie bei Konstruktionsebenen (Ursprungsachse, gerade
/// Körperkante, Skizzenlinie) oder die Achse einer zylindrischen Körperfläche.
#[derive(Clone, Debug, PartialEq)]
pub enum RevolveAxisRef {
    Axis(AxisRef),
    CylinderFace(FaceRef),
}

/// Grenztyp einer Seite des Drehens. Der Winkel steht nicht hier, sondern in
/// [`RevolveOptions::angle`] bzw. [`RevolveSide2::angle`].
#[derive(Clone, Debug, Default, PartialEq)]
pub enum RevolveExtent {
    /// Volle Drehung (360°).
    #[default]
    Full,
    /// Ein Winkel.
    Angle,
    /// Bis zu einem Objekt (Ebene, Fläche oder Eckpunkt).
    ToObject(ExtentTarget),
}

/// Die zweite Seite bei „Zwei Seiten“ (nur `Angle` oder `ToObject`).
#[derive(Clone, Debug, PartialEq)]
pub struct RevolveSide2 {
    pub extent: RevolveExtent,
    /// Winkel in Grad, wenn `extent` ein [`RevolveExtent::Angle`] ist.
    pub angle: f64,
}

/// Richtung des Drehens.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum RevolveDirection {
    /// Eine Seite.
    #[default]
    OneSide,
    /// Zwei Seiten mit eigenem Grenztyp und Winkel.
    TwoSides(RevolveSide2),
    /// Gleichmäßig zu beiden Seiten der Profilebene.
    Symmetric,
}

/// Alle Optionen des Drehens jenseits von Profil.
#[derive(Clone, Debug, PartialEq)]
pub struct RevolveOptions {
    /// Überschreibt das Feld `axis` des Features (dieses bleibt dann ein Platzhalter).
    pub axis: Option<RevolveAxisRef>,
    /// Eine Achse, die nicht in der Profilebene liegt, wird in sie projiziert.
    pub project_axis: bool,
    /// Grenztyp der Seite 1.
    pub extent: RevolveExtent,
    /// Winkel der Seite 1 in Grad (mit Vorzeichen), wenn `extent` ein `Angle` ist.
    pub angle: f64,
    pub direction: RevolveDirection,
    pub op: BodyOp,
    pub participants: Participants,
    /// Beim Verbinden gleiche Flächen an der Berührung zusammenführen (wie Fusion, Handtest
    /// Drehen Befund 5). Neue Features setzen das; gespeicherte ohne Merker rechnen wie bisher
    /// ohne Zusammenführen (Fix-Runde 1, I1).
    pub merge_faces: bool,
    /// Mit [`Self::merge_faces`]: so lange, bis keine Naht an der Berührung bleibt. Verbindet ein
    /// Schritt zwei Körper, stehen sonst zwei. Schritte bis 0.0.2-dev.9 haben den Merker nicht und
    /// behalten ihre Flächen (Restpunkte M-E4).
    pub merge_whole: bool,
}

impl Default for RevolveOptions {
    fn default() -> Self {
        RevolveOptions {
            axis: None,
            project_axis: true,
            extent: RevolveExtent::Full,
            angle: 360.0,
            direction: RevolveDirection::OneSide,
            op: BodyOp::NewBody,
            participants: Participants::default(),
            merge_faces: false,
            merge_whole: false,
        }
    }
}

impl RevolveOptions {
    /// Sind alle Optionen auf der Vorgabe? Dann steht in der Datei kein `options`.
    pub fn is_default(&self) -> bool {
        *self == RevolveOptions::default()
    }

    /// Bei voller Drehung gelten Richtung und Winkel nicht: Sie werden auf die Vorgabe gesetzt,
    /// damit keine Geisterwerte die Optionen „nicht Vorgabe“ machen.
    pub fn normalized(mut self) -> Self {
        if self.extent == RevolveExtent::Full {
            self.direction = RevolveDirection::OneSide;
            self.angle = 360.0;
        }
        self
    }

    /// Die Seite-2-Grenze bei „Zwei Seiten“.
    pub fn side2(&self) -> Option<&RevolveSide2> {
        match &self.direction {
            RevolveDirection::TwoSides(s) => Some(s),
            _ => None,
        }
    }

    /// Die harten Bezüge der Optionen (unsortiert, mit Doppelten): Achse, Ziele von „Bis
    /// Objekt“ und die festen Körper. Das Feld `axis` des Features zählt hier nicht.
    pub(crate) fn dependencies(&self, out: &mut Vec<FeatureId>) {
        match &self.axis {
            Some(RevolveAxisRef::Axis(AxisRef::Standard(_))) | None => {}
            Some(RevolveAxisRef::Axis(AxisRef::Edge(e))) => edge_dependencies(e, out),
            Some(RevolveAxisRef::Axis(AxisRef::SketchLine { sketch, .. })) => out.push(*sketch),
            Some(RevolveAxisRef::Axis(AxisRef::Construction(id) | AxisRef::Ucs(id, _))) => {
                out.push(id.owner())
            }
            Some(RevolveAxisRef::CylinderFace(f)) => out.push(FeatureId(f.origin)),
        }
        let mut extent = |e: &RevolveExtent| {
            if let RevolveExtent::ToObject(target) = e {
                match target {
                    ExtentTarget::Base(b) => b.dependencies(out),
                    ExtentTarget::Vertex(v) => edge_dependencies(&v.edge, out),
                }
            }
        };
        extent(&self.extent);
        if let RevolveDirection::TwoSides(s) = &self.direction {
            extent(&s.extent);
        }
        // Bei „Neuer Körper“ gibt es keine beteiligten Körper: eine gespeicherte Liste bleibt in
        // der Datei, bindet das Feature aber nicht an andere (Fusion, TP 5c M3).
        if self.op != BodyOp::NewBody
            && let Participants::Fixed(list) = &self.participants
        {
            out.extend(list.iter().map(|b| b.feature));
        }
    }

    /// Die formelfähigen Felder der Optionen je nach gewählten Optionen: `Winkel` bei einem
    /// Winkel der Seite 1, `Winkel2` bei „Zwei Seiten“ mit einem Winkel der Seite 2.
    pub(crate) fn field_keys(&self) -> Vec<FieldKey> {
        let mut keys = Vec::new();
        if self.extent == RevolveExtent::Angle {
            keys.push(FieldKey::Winkel);
        }
        if self
            .side2()
            .is_some_and(|s| s.extent == RevolveExtent::Angle)
        {
            keys.push(FieldKey::Winkel2);
        }
        keys
    }

    /// Verweis auf das Zahlenfeld `key` der Optionen; `None`, wenn die Optionen es nicht haben.
    pub(crate) fn number(&self, key: FieldKey) -> Option<&f64> {
        match key {
            FieldKey::Winkel => (self.extent == RevolveExtent::Angle).then_some(&self.angle),
            FieldKey::Winkel2 => self
                .side2()
                .filter(|s| s.extent == RevolveExtent::Angle)
                .map(|s| &s.angle),
            _ => None,
        }
    }

    /// Wie [`RevolveOptions::number`], zum Schreiben.
    pub(crate) fn number_mut(&mut self, key: FieldKey) -> Option<&mut f64> {
        match key {
            FieldKey::Winkel => (self.extent == RevolveExtent::Angle).then_some(&mut self.angle),
            FieldKey::Winkel2 => match &mut self.direction {
                RevolveDirection::TwoSides(s) if s.extent == RevolveExtent::Angle => {
                    Some(&mut s.angle)
                }
                _ => None,
            },
            _ => None,
        }
    }
}
