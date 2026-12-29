//! Optionen der Extrusion wie in Fusion (TP 5a, Spec §4 und §6): Start, Grenztyp je Seite,
//! Richtung, dünnwandig, Operation und beteiligte Körper.
//!
//! Das Feld `options` von [`FeatureKind::Extrude`](crate::FeatureKind) ist `None`, solange alles
//! beim Alten ist (eine Seite ab der Profilebene, Abstand, neuer Körper); nur dann bleibt die
//! Projektdatei in ihrem alten Format. Dieses Modul hält nur Daten; gerechnet wird anderswo.

use crate::formulas::FieldKey;
use crate::model::{BodyRef, FeatureId, VertexRef};
use crate::planes::{PlaneBase, edge_dependencies};

/// Operation der Extrusion (Fusion: Neuer Körper, Verbinden, Ausschneiden, Schnittmenge).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BodyOp {
    #[default]
    NewBody,
    Join,
    Cut,
    Intersect,
}

/// Beteiligte Körper bei Verbinden, Ausschneiden und Schnittmenge.
#[derive(Clone, Debug, PartialEq)]
pub enum Participants {
    /// Bei jeder Neuberechnung alle vorhandenen Körper, die das Werkzeug berührt (kein
    /// gespeicherter Verweis).
    Auto,
    /// Genau diese Körper (Verweise auf Ergebniskörper früherer Features).
    Fixed(Vec<BodyRef>),
}

impl Default for Participants {
    fn default() -> Self {
        Participants::Fixed(Vec::new())
    }
}

/// Wo die Extrusion beginnt.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum ExtrudeStart {
    /// In der Ebene des Profils.
    #[default]
    ProfilePlane,
    /// Um den Versatz (mit Vorzeichen) entlang der Normalen der Profilebene verschoben.
    Offset(f64),
    /// Ab einer Konstruktionsebene, Grundebene oder ebenen Körperfläche.
    Object(PlaneBase),
}

/// Wie weit sich „Auf Objekt“ über die gewählte Fläche hinaus erstreckt.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ExtendMode {
    /// Nur bis zur gewählten Fläche.
    #[default]
    SelectedFace,
    /// Bis zu ihren angrenzenden Flächen („Dehnen“).
    AdjacentFaces,
}

/// Ziel von „Auf Objekt“: eine Ebene oder Fläche bzw. ein Eckpunkt.
#[derive(Clone, Debug, PartialEq)]
pub enum ExtentTarget {
    Base(PlaneBase),
    Vertex(VertexRef),
}

/// Grenztyp einer Seite.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Extent {
    /// Ein Abstand (Seite 1: `height` des Features, Seite 2: [`Side2::distance`]); ein
    /// negativer Wert kehrt die Richtung um.
    #[default]
    Distance,
    /// Bis zu einem Objekt, mit Versatz (mm, mit Vorzeichen) hinter bzw. vor dem Ziel.
    ToObject {
        target: ExtentTarget,
        extend: ExtendMode,
        offset: f64,
    },
    /// Durch alle Körper; `flip` kehrt die Richtung um.
    All { flip: bool },
}

/// Die zweite Seite bei „Zwei Seiten“.
#[derive(Clone, Debug, PartialEq)]
pub struct Side2 {
    pub extent: Extent,
    /// Abstand (mm), wenn `extent` ein [`Extent::Distance`] ist.
    pub distance: f64,
    /// Konuswinkel in Grad (wie `taper` der Seite 1).
    pub taper: f64,
}

/// Richtung der Extrusion.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum ExtrudeDirection2 {
    /// Eine Seite.
    #[default]
    OneSide,
    /// Zwei Seiten mit eigenem Grenztyp, Abstand und Konuswinkel.
    TwoSides(Side2),
    /// Gleich weit auf beide Seiten; `full_length`: der Abstand ist die gesamte Länge, sonst
    /// die halbe (je Seite).
    Symmetric { full_length: bool },
}

/// Lage der Wand zur Profilkurve bei „Dünn“.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WallLocation {
    #[default]
    Side1,
    Side2,
    Center,
}

/// Dünnwandige Extrusion: Wand aus den Profilkurven.
#[derive(Clone, Debug, PartialEq)]
pub struct Thin {
    pub thickness: f64,
    pub location: WallLocation,
    pub tangent_chain: bool,
}

/// Alle Optionen einer Extrusion jenseits von Profil, Abstand und Konuswinkel der Seite 1.
#[derive(Clone, Debug, PartialEq)]
pub struct ExtrudeOptions {
    pub start: ExtrudeStart,
    /// Grenztyp der Seite 1; der Abstand steht in `height` des Features.
    pub extent: Extent,
    pub direction: ExtrudeDirection2,
    pub thin: Option<Thin>,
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

impl Default for ExtrudeOptions {
    fn default() -> Self {
        ExtrudeOptions {
            start: ExtrudeStart::ProfilePlane,
            extent: Extent::Distance,
            direction: ExtrudeDirection2::OneSide,
            thin: None,
            op: BodyOp::NewBody,
            participants: Participants::default(),
            merge_faces: false,
            merge_whole: false,
        }
    }
}

impl ExtrudeOptions {
    /// Sind alle Optionen auf der Vorgabe? Dann steht in der Datei kein `options`.
    pub fn is_default(&self) -> bool {
        *self == ExtrudeOptions::default()
    }

    /// Die Seite-2-Grenze bei „Zwei Seiten“.
    pub fn side2(&self) -> Option<&Side2> {
        match &self.direction {
            ExtrudeDirection2::TwoSides(s) => Some(s),
            _ => None,
        }
    }

    /// Die harten Bezüge der Optionen (unsortiert, mit Doppelten): Startobjekt, Ziele von „Auf
    /// Objekt“ (Basis bzw. Ursprung der Eckpunkt-Kante) und die festen Körper.
    pub(crate) fn dependencies(&self, out: &mut Vec<FeatureId>) {
        if let ExtrudeStart::Object(base) = &self.start {
            base.dependencies(out);
        }
        let mut extent = |e: &Extent| {
            if let Extent::ToObject { target, .. } = e {
                match target {
                    ExtentTarget::Base(b) => b.dependencies(out),
                    ExtentTarget::Vertex(v) => edge_dependencies(&v.edge, out),
                }
            }
        };
        extent(&self.extent);
        if let ExtrudeDirection2::TwoSides(s) = &self.direction {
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
    /// Die formelfähigen Felder der Optionen (ohne `Hoehe` und `Verjuengung` der Seite 1), je
    /// nach gewählten Optionen.
    pub(crate) fn field_keys(&self) -> Vec<FieldKey> {
        let mut keys = Vec::new();
        if matches!(self.start, ExtrudeStart::Offset(_)) {
            keys.push(FieldKey::StartVersatz);
        }
        if matches!(self.extent, Extent::ToObject { .. }) {
            keys.push(FieldKey::ZielVersatz);
        }
        if let Some(s) = self.side2() {
            // Der Abstand gilt nur bei der Grenze „Abstand“; der Versatz nur bei „Auf Objekt“.
            match s.extent {
                Extent::Distance => keys.push(FieldKey::Abstand2),
                Extent::ToObject { .. } => keys.push(FieldKey::ZielVersatz2),
                Extent::All { .. } => {}
            }
            keys.push(FieldKey::Verjuengung2);
        }
        if self.thin.is_some() {
            keys.push(FieldKey::Wandstaerke);
        }
        keys
    }

    /// Versatz der „Auf Objekt“-Grenze der Seite 1.
    fn target_offset(&self) -> Option<&f64> {
        match &self.extent {
            Extent::ToObject { offset, .. } => Some(offset),
            _ => None,
        }
    }

    fn target_offset_mut(&mut self) -> Option<&mut f64> {
        match &mut self.extent {
            Extent::ToObject { offset, .. } => Some(offset),
            _ => None,
        }
    }

    /// Versatz der „Auf Objekt“-Grenze der Seite 2.
    fn target_offset2(&self) -> Option<&f64> {
        match &self.direction {
            ExtrudeDirection2::TwoSides(Side2 {
                extent: Extent::ToObject { offset, .. },
                ..
            }) => Some(offset),
            _ => None,
        }
    }

    fn target_offset2_mut(&mut self) -> Option<&mut f64> {
        match &mut self.direction {
            ExtrudeDirection2::TwoSides(Side2 {
                extent: Extent::ToObject { offset, .. },
                ..
            }) => Some(offset),
            _ => None,
        }
    }

    /// Verweis auf das Zahlenfeld `key` der Optionen; `None`, wenn die Optionen es nicht haben.
    pub(crate) fn number(&self, key: FieldKey) -> Option<&f64> {
        match key {
            FieldKey::StartVersatz => match &self.start {
                ExtrudeStart::Offset(v) => Some(v),
                _ => None,
            },
            FieldKey::ZielVersatz => self.target_offset(),
            FieldKey::ZielVersatz2 => self.target_offset2(),
            FieldKey::Abstand2 => self
                .side2()
                .filter(|s| s.extent == Extent::Distance)
                .map(|s| &s.distance),
            FieldKey::Verjuengung2 => self.side2().map(|s| &s.taper),
            FieldKey::Wandstaerke => self.thin.as_ref().map(|t| &t.thickness),
            _ => None,
        }
    }

    /// Wie [`ExtrudeOptions::number`], zum Schreiben.
    pub(crate) fn number_mut(&mut self, key: FieldKey) -> Option<&mut f64> {
        match key {
            FieldKey::StartVersatz => match &mut self.start {
                ExtrudeStart::Offset(v) => Some(v),
                _ => None,
            },
            FieldKey::ZielVersatz => self.target_offset_mut(),
            FieldKey::ZielVersatz2 => self.target_offset2_mut(),
            FieldKey::Abstand2 => match &mut self.direction {
                ExtrudeDirection2::TwoSides(s) if s.extent == Extent::Distance => {
                    Some(&mut s.distance)
                }
                _ => None,
            },
            FieldKey::Verjuengung2 => match &mut self.direction {
                ExtrudeDirection2::TwoSides(s) => Some(&mut s.taper),
                _ => None,
            },
            FieldKey::Wandstaerke => self.thin.as_mut().map(|t| &mut t.thickness),
            _ => None,
        }
    }
}
