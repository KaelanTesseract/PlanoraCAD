//! Formeln in den Zahlenfeldern der Features (Spec §4a.1, Plan P1–P3).
//!
//! Die Formeln liegen als Text in einer Nebentabelle je Feature ([`Formulas`], Feldschlüssel →
//! Text); die `f64`-Felder der [`FeatureKind`] bleiben der zuletzt berechnete Wert. Vor jeder
//! Neuberechnung wertet ein Durchgang alle Formeln mit den aktuellen Parametern aus, schreibt die
//! Werte in die Felder und gibt nur Features mit geänderten Werten (bitgenau) oder geändertem
//! Formelfehler eine neue Version; so bleibt der Zwischenspeicher richtig und Unverändertes wird
//! nicht neu gerechnet.
//!
//! Fehler je Formel (P3): „Formelfehler“ ([`FormulaIssue::Broken`], die Formel selbst lässt sich
//! nicht auswerten) oder „Wertfehler“ ([`FormulaIssue::Value`], das Ergebnis passt nicht, etwa
//! eine Breite ≤ 0; der Wert wird trotzdem geschrieben). Ein Feature mit Fehler bekommt den
//! Status `Error(meldung)` und kein Ergebnis. Öffentliche Änderungen werden vorher auf einer Kopie
//! geprüft und abgelehnt, wenn danach eine Formel einen Formelfehler hätte, den sie vorher nicht
//! hatte; beim Laden entstehen Formelfehler ohne Ablehnung.
//!
//! Skizzen (Aufgabe 6) tragen ihre Formeln in [`SketchFeature::formulas`] (Abhängigkeit →
//! Text). Der Durchgang schreibt die Werte mit [`Sketch::set_constraint_value`] in die Definition
//! der Skizze, nur bei bitweise anderem Wert (sonst bliebe der Stand der Skizze nicht gleich).
//! Winkelformeln ergeben Grad, gespeichert wird Bogenmaß. Ein Wert, den die Skizze ablehnt
//! (etwa ein Abstand 0), ist ein Wertfehler; das Maß behält dann seinen letzten Wert.

use crate::body_scale::{ScaleFactors, valid_factor};
use crate::error::FeatureError;
use crate::expr::{self, ParamUnit};
use crate::face_move::MoveFacesSpec;
use crate::hole::{HoleExtent, HoleFeature, HolePlacement, HoleTap};
use crate::hole_profile::HoleShape;
use crate::model::{
    BlendArt, Document, FeatureId, FeatureKind, MAX_CHAMFER_ANGLE_DEG, MAX_MESH_SCALE,
    MIN_CHAMFER_ANGLE_DEG, MIN_MESH_SCALE, SketchFeature,
};
use crate::params::ParamScope;
use crate::pattern::step::{CircleSpread, PatternLayout};
use crate::placement::{BodyMove, Motion};
use crate::planes::{PathExtent, PlaneDef};
use crate::points::PointDef;
use planora_i18n::tr;
use planora_sketch::pattern::PatternSlot;
use planora_sketch::{ConstraintId, ConstraintKind, Sketch, SketchError, TextId};
use std::collections::{BTreeMap, HashSet};

/// Ein formelfähiges Zahlenfeld eines Features.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum FieldKey {
    Breite,
    Tiefe,
    Hoehe,
    Radius,
    X,
    Y,
    Z,
    Abstand,
    Abstand1,
    Abstand2,
    Winkel,
    Massstab,
    /// Faktoren je Weltachse beim Skalieren von Körpern (ohne Einheit, TP 9; ab Format 47).
    /// „Einheitlich“ nutzt `Massstab`.
    MassstabX,
    MassstabY,
    MassstabZ,
    /// Verjüngungswinkel der Extrusion (Grad).
    Verjuengung,
    /// Versatz des Starts der Extrusion (mm).
    StartVersatz,
    /// Versatz am Ziel „Auf Objekt“ der Seite 1 (mm).
    ZielVersatz,
    /// Versatz am Ziel „Auf Objekt“ der Seite 2 (mm).
    ZielVersatz2,
    /// Wandstärke der dünnwandigen Extrusion (mm).
    Wandstaerke,
    /// Verjüngungswinkel der zweiten Seite (Grad).
    Verjuengung2,
    /// Winkel der zweiten Seite beim Drehen (Grad).
    Winkel2,
    /// Zusätzlicher Versatz einer Konstruktionsebene (mm, TP 7; ab Format 38).
    Versatz,
    /// Anteil der Pfadlänge der Ebene entlang Pfad mit „Proportional“ (ohne Einheit, TP 7; ab
    /// Format 38). „Absolut“ nutzt `Abstand`.
    Anteil,
    /// Drehwinkel des Benutzerkoordinatensystems um X, Y, Z (Grad, TP 7 E3).
    WinkelX,
    WinkelY,
    WinkelZ,
    /// Versatz des Benutzerkoordinatensystems entlang X, Y, Z (mm, TP 7 E3).
    VersatzX,
    VersatzY,
    VersatzZ,
    /// Innere und äußere Dicke der Schale (mm, TP 13; ab Format 44).
    InnereDicke,
    AeussereDicke,
    /// Bohrung (TP 11): Durchmesser der Bohrung, nur ohne Gewinde.
    Durchmesser,
    /// Durchmesser der zylindrischen oder konischen Senkung.
    SenkDurchmesser,
    /// Tiefe der zylindrischen Senkung.
    SenkTiefe,
    /// Winkel der konischen Senkung.
    SenkWinkel,
    /// Winkel der Bohrerspitze.
    SpitzenWinkel,
    /// Länge des Gewindes, nur ohne „Volle Länge“.
    GewindeLaenge,
    /// Versatz des Gewindes, nur ohne „Volle Länge“.
    GewindeVersatz,
    /// Anzahl der Exemplare einer Anordnung (in Richtung 1 oder um die Achse).
    Anzahl1,
    /// Anzahl der Exemplare in Richtung 2.
    Anzahl2,
}

/// Formeln eines Features: Feld → Formeltext.
pub type Formulas = BTreeMap<FieldKey, String>;

impl FieldKey {
    const ALL: [FieldKey; 41] = [
        FieldKey::Breite,
        FieldKey::Tiefe,
        FieldKey::Hoehe,
        FieldKey::Radius,
        FieldKey::X,
        FieldKey::Y,
        FieldKey::Z,
        FieldKey::Abstand,
        FieldKey::Abstand1,
        FieldKey::Abstand2,
        FieldKey::Winkel,
        FieldKey::Massstab,
        FieldKey::MassstabX,
        FieldKey::MassstabY,
        FieldKey::MassstabZ,
        FieldKey::Verjuengung,
        FieldKey::StartVersatz,
        FieldKey::ZielVersatz,
        FieldKey::ZielVersatz2,
        FieldKey::Wandstaerke,
        FieldKey::Verjuengung2,
        FieldKey::Winkel2,
        FieldKey::Versatz,
        FieldKey::Anteil,
        FieldKey::WinkelX,
        FieldKey::WinkelY,
        FieldKey::WinkelZ,
        FieldKey::VersatzX,
        FieldKey::VersatzY,
        FieldKey::VersatzZ,
        FieldKey::InnereDicke,
        FieldKey::AeussereDicke,
        FieldKey::Durchmesser,
        FieldKey::SenkDurchmesser,
        FieldKey::SenkTiefe,
        FieldKey::SenkWinkel,
        FieldKey::SpitzenWinkel,
        FieldKey::GewindeLaenge,
        FieldKey::GewindeVersatz,
        FieldKey::Anzahl1,
        FieldKey::Anzahl2,
    ];

    /// Schlüssel in der Projektdatei.
    pub fn file_key(self) -> &'static str {
        match self {
            FieldKey::Breite => "breite",
            FieldKey::Tiefe => "tiefe",
            FieldKey::Hoehe => "hoehe",
            FieldKey::Radius => "radius",
            FieldKey::X => "x",
            FieldKey::Y => "y",
            FieldKey::Z => "z",
            FieldKey::Abstand => "abstand",
            FieldKey::Abstand1 => "abstand1",
            FieldKey::Abstand2 => "abstand2",
            FieldKey::Winkel => "winkel",
            FieldKey::Massstab => "massstab",
            FieldKey::MassstabX => "massstab_x",
            FieldKey::MassstabY => "massstab_y",
            FieldKey::MassstabZ => "massstab_z",
            FieldKey::Verjuengung => "verjuengung",
            FieldKey::StartVersatz => "startversatz",
            FieldKey::ZielVersatz => "zielversatz",
            FieldKey::ZielVersatz2 => "zielversatz2",
            FieldKey::Wandstaerke => "wandstaerke",
            FieldKey::Verjuengung2 => "verjuengung2",
            FieldKey::Winkel2 => "winkel2",
            FieldKey::Versatz => "versatz",
            FieldKey::Anteil => "anteil",
            FieldKey::WinkelX => "winkel_x",
            FieldKey::WinkelY => "winkel_y",
            FieldKey::WinkelZ => "winkel_z",
            FieldKey::VersatzX => "versatz_x",
            FieldKey::VersatzY => "versatz_y",
            FieldKey::VersatzZ => "versatz_z",
            FieldKey::InnereDicke => "innere_dicke",
            FieldKey::AeussereDicke => "aeussere_dicke",
            FieldKey::Durchmesser => "durchmesser",
            FieldKey::SenkDurchmesser => "senkdurchmesser",
            FieldKey::SenkTiefe => "senktiefe",
            FieldKey::SenkWinkel => "senkwinkel",
            FieldKey::SpitzenWinkel => "spitzenwinkel",
            FieldKey::GewindeLaenge => "gewindelaenge",
            FieldKey::GewindeVersatz => "gewindeversatz",
            FieldKey::Anzahl1 => "anzahl1",
            FieldKey::Anzahl2 => "anzahl2",
        }
    }

    /// Umkehrung von [`FieldKey::file_key`] (genaue Schreibweise).
    pub fn from_file_key(s: &str) -> Option<FieldKey> {
        FieldKey::ALL.into_iter().find(|k| k.file_key() == s)
    }
}

/// Die formelfähigen Felder der Art, in der Reihenfolge des Fensters „bearbeiten“.
pub fn field_keys(kind: &FeatureKind) -> Vec<FieldKey> {
    use FieldKey::*;
    match kind {
        FeatureKind::Box { .. } => vec![Breite, Tiefe, Hoehe, X, Y, Z],
        FeatureKind::Cylinder { .. } | FeatureKind::Cone { .. } => vec![Radius, Hoehe, X, Y, Z],
        FeatureKind::Sphere { .. } => vec![Radius, X, Y, Z],
        FeatureKind::Extrude { options, .. } => {
            let mut keys = vec![Hoehe, Verjuengung];
            if let Some(o) = options {
                keys.extend(o.field_keys());
            }
            keys
        }
        FeatureKind::Revolve { options, .. } => options
            .as_deref()
            .map(|o| o.field_keys())
            .unwrap_or_default(),
        FeatureKind::Move { .. } => vec![X, Y, Z],
        FeatureKind::MoveBodies(BodyMove { motion, .. })
        | FeatureKind::MoveFaces(MoveFacesSpec { motion, .. }) => match motion {
            Motion::Translate { .. } | Motion::PointToPosition { .. } => vec![X, Y, Z],
            Motion::Along { .. } => vec![Abstand],
            Motion::Rotate { .. } => vec![Winkel],
            Motion::Free { .. } | Motion::PointToPoint { .. } | Motion::Align { .. } => Vec::new(),
        },
        FeatureKind::ScaleBodies(s) => match s.factors {
            ScaleFactors::Uniform(_) => vec![Massstab],
            ScaleFactors::Axes(_) => vec![MassstabX, MassstabY, MassstabZ],
        },
        // Die Drehung bleibt ein Ziehfeld (P10); nur ihre Winkel aus den Optionen (TP 5b) sind
        // Formelfelder.
        FeatureKind::MeshBody { .. } => vec![X, Y, Z, Massstab],
        // Ein Plug-in-Netzkörper lässt sich verschieben, sein Maßstab bleibt 1 (Ruling 20).
        FeatureKind::PluginBody(b) if b.mesh_pose().is_some() => vec![X, Y, Z],
        FeatureKind::Verrunden { art, .. } => match art {
            BlendArt::Rundung { .. } => vec![Radius],
            BlendArt::FaseGleich { .. } => vec![Abstand],
            BlendArt::FaseZwei { .. } => vec![Abstand1, Abstand2],
            BlendArt::FaseWinkel { .. } => vec![Abstand, Winkel],
            // Die Punkte der variablen Rundung bleiben ohne Formeln (Spec §4a.2).
            BlendArt::RundungVariabel { .. } => Vec::new(),
        },
        FeatureKind::Pattern(p) => match p.layout {
            PatternLayout::Rect { .. } => vec![Anzahl1, Anzahl2, Abstand1, Abstand2],
            // „Voll“ hat kein Winkelfeld.
            PatternLayout::Circle {
                spread: CircleSpread::Full,
                ..
            } => vec![Anzahl1],
            PatternLayout::Circle { .. } => vec![Anzahl1, Winkel],
            PatternLayout::Path(_) => vec![Anzahl1, Abstand1, Anteil],
        },
        FeatureKind::OffsetFaces(_) => vec![Abstand],
        FeatureKind::Taper(s) if s.kind.two_angles() => vec![Winkel, Winkel2],
        FeatureKind::Taper(_) => vec![Winkel],
        FeatureKind::Thread(t) => match t.part {
            Some(_) => vec![GewindeLaenge, GewindeVersatz],
            None => Vec::new(),
        },
        FeatureKind::ReplaceFaces(_)
        | FeatureKind::Combine(_)
        | FeatureKind::SplitBody(_)
        | FeatureKind::SplitFace(_)
        | FeatureKind::SilhouetteSplit(_) => Vec::new(),
        // Nur die Dicken, die in dieser Richtung gelten (wie im Fenster).
        FeatureKind::Shell(s) => {
            let mut keys = Vec::new();
            if s.uses_inside() {
                keys.push(InnereDicke);
            }
            if s.uses_outside() {
                keys.push(AeussereDicke);
            }
            keys
        }
        // Konstruktionsebenen: das Zahlenfeld der Methode, dazu der Versatz, wo es ihn gibt (TP 7). Entlang Pfad
        // ist der Wert je nach Ausdehnung ein Anteil (eigener Schlüssel ohne Einheit) oder eine
        // Länge; bei „Auf Objekt“ hat er kein Feld.
        FeatureKind::Plane(p) => {
            let mut keys = match &p.def {
                PlaneDef::Offset { .. } | PlaneDef::Perpendicular { .. } => vec![Abstand],
                PlaneDef::Angle { .. } | PlaneDef::Tangent { .. } => vec![Winkel],
                PlaneDef::AlongPath {
                    extent: PathExtent::Proportional,
                    ..
                } => vec![Anteil],
                PlaneDef::AlongPath {
                    extent: PathExtent::Absolute,
                    ..
                } => vec![Abstand],
                PlaneDef::AlongPath { .. }
                | PlaneDef::Mid { .. }
                | PlaneDef::ThreePoints(_)
                | PlaneDef::TwoEdges { .. } => Vec::new(),
            };
            // Den Versatz nur, wo das Fenster ihn anbietet (sonst bekäme die Ebene über die
            // Parameter einen Versatz, den das Fenster nicht zeigt).
            if p.def.offset_offered() {
                keys.push(Versatz);
            }
            keys
        }
        // Punkt entlang Pfad (TP 7 E2): der Wert wie bei der Ebene entlang Pfad, als Anteil oder
        // Länge; „Auf Objekt“ und die übrigen Punkte haben kein Zahlenfeld.
        FeatureKind::Point(p) => match &p.def {
            PointDef::AlongPath {
                mode: PathExtent::Proportional,
                ..
            } => vec![Anteil],
            PointDef::AlongPath {
                mode: PathExtent::Absolute,
                ..
            } => vec![Abstand],
            _ => Vec::new(),
        },
        // Benutzerkoordinatensystem (TP 7 E3): drei Winkel und drei Versätze.
        FeatureKind::Ucs(_) => vec![WinkelX, WinkelY, WinkelZ, VersatzX, VersatzY, VersatzZ],
        // Konstruktionsachsen und die Leinwand haben noch keine formelfähigen Felder (Lage der
        // Leinwand über das Fenster und Kalibrieren).
        FeatureKind::Sketch(_)
        | FeatureKind::Boolean { .. }
        | FeatureKind::CopyBodies(_)
        | FeatureKind::Mirror(_)
        | FeatureKind::RemoveBody { .. }
        | FeatureKind::StepBody { .. }
        | FeatureKind::PluginBody(_)
        | FeatureKind::Axis(_)
        | FeatureKind::Canvas(_) => Vec::new(),
        FeatureKind::Hole(h) => hole_keys(h),
    }
}

/// Bohrung (TP 11): nur die Felder, die in der gewählten Art vorkommen. Ein freier Punkt der
/// Platzierung hat keine Formeln.
fn hole_keys(h: &HoleFeature) -> Vec<FieldKey> {
    use FieldKey::*;
    let mut keys = Vec::new();
    if matches!(h.tap, HoleTap::None | HoleTap::Clearance { .. }) {
        keys.push(Durchmesser);
    }
    match h.extent {
        HoleExtent::Distance(_) => keys.push(Tiefe),
        HoleExtent::To { .. } | HoleExtent::All => {}
    }
    if let HolePlacement::AtPoint { edges, .. } = &h.placement {
        keys.extend([Abstand1, Abstand2].into_iter().take(edges.len()));
    }
    match h.shape {
        HoleShape::Simple => {}
        HoleShape::Counterbore { .. } => keys.extend([SenkDurchmesser, SenkTiefe]),
        HoleShape::Countersink { .. } => keys.extend([SenkDurchmesser, SenkWinkel]),
    }
    // Bei „Alle“ ist der Winkel grau: Eine Formel, die nichts bewirkt, darf auch nicht ausfallen.
    if h.tip_angle.is_some() && !matches!(h.extent, HoleExtent::All) {
        keys.push(SpitzenWinkel);
    }
    if matches!(h.tap, HoleTap::Tapped { range: Some(_), .. }) {
        keys.extend([GewindeLaenge, GewindeVersatz]);
    }
    keys
}

/// Bezeichnung des Feldes wie im Fenster „bearbeiten“.
pub fn field_label(kind: &FeatureKind, key: FieldKey) -> String {
    match (kind, key) {
        (
            FeatureKind::Move { .. }
            | FeatureKind::MoveBodies(BodyMove {
                motion: Motion::Translate { .. },
                ..
            })
            | FeatureKind::MoveFaces(MoveFacesSpec {
                motion: Motion::Translate { .. },
                ..
            }),
            FieldKey::X | FieldKey::Y | FieldKey::Z,
        ) => match key {
            FieldKey::X => tr!("move-field-distance-x"),
            FieldKey::Y => tr!("move-field-distance-y"),
            _ => tr!("move-field-distance-z"),
        },
        (
            FeatureKind::MoveBodies(BodyMove {
                motion: Motion::PointToPosition { .. },
                ..
            })
            | FeatureKind::MoveFaces(MoveFacesSpec {
                motion: Motion::PointToPosition { .. },
                ..
            }),
            FieldKey::X | FieldKey::Y | FieldKey::Z,
        ) => match key {
            FieldKey::X => tr!("move-field-position-x"),
            FieldKey::Y => tr!("move-field-position-y"),
            _ => tr!("move-field-position-z"),
        },
        (_, FieldKey::Breite) => tr!("feature-field-width"),
        (_, FieldKey::Tiefe) => tr!("feature-field-depth"),
        (_, FieldKey::Hoehe) => tr!("create-field-height"),
        (_, FieldKey::Radius) => tr!("create-field-radius"),
        (_, FieldKey::X) => tr!("props-position-x"),
        (_, FieldKey::Y) => tr!("props-position-y"),
        (_, FieldKey::Z) => tr!("props-position-z"),
        (_, FieldKey::Abstand) => tr!("blend-field-distance"),
        (FeatureKind::Pattern(p), FieldKey::Abstand1)
            if matches!(p.layout, PatternLayout::Path(_)) =>
        {
            tr!("pattern-field-distance")
        }
        (FeatureKind::Pattern(_), FieldKey::Anteil) => tr!("pattern-field-start"),
        (FeatureKind::Pattern(_), FieldKey::Abstand1) => tr!("pattern-field-distance-1"),
        (FeatureKind::Pattern(_), FieldKey::Abstand2) => tr!("pattern-field-distance-2"),
        (FeatureKind::Pattern(_), FieldKey::Winkel) => tr!("pattern-field-angle"),
        (_, FieldKey::Abstand1) => tr!("blend-field-distance-1"),
        (_, FieldKey::Abstand2) => tr!("blend-field-distance-2"),
        (FeatureKind::Taper(s), FieldKey::Winkel) if s.kind.two_angles() => {
            tr!("taper-field-angle-1")
        }
        (_, FieldKey::Winkel) => tr!("feature-unit-angle"),
        (FeatureKind::ScaleBodies(_), FieldKey::Massstab) => tr!("scale-field-factor"),
        (_, FieldKey::Massstab) => tr!("props-scale"),
        (_, FieldKey::MassstabX) => tr!("scale-field-x"),
        (_, FieldKey::MassstabY) => tr!("scale-field-y"),
        (_, FieldKey::MassstabZ) => tr!("scale-field-z"),
        (_, FieldKey::Verjuengung) => tr!("extrude-taper"),
        (_, FieldKey::StartVersatz) => tr!("extrude-field-start-offset"),
        (_, FieldKey::ZielVersatz) => tr!("extrude-field-target-offset"),
        (_, FieldKey::ZielVersatz2) => tr!("extrude-field-target-offset-2"),
        (_, FieldKey::Wandstaerke) => tr!("extrude-field-wall"),
        (_, FieldKey::Verjuengung2) => tr!("extrude-field-taper-2"),
        (_, FieldKey::Winkel2) => tr!("revolve-field-angle-2"),
        (_, FieldKey::Versatz) => tr!("construct-offset"),
        (_, FieldKey::Anteil) => tr!("feature-field-proportion"),
        (_, FieldKey::WinkelX) => tr!("ucs-field-angle-x"),
        (_, FieldKey::WinkelY) => tr!("ucs-field-angle-y"),
        (_, FieldKey::WinkelZ) => tr!("ucs-field-angle-z"),
        (_, FieldKey::VersatzX) => tr!("ucs-field-offset-x"),
        (_, FieldKey::VersatzY) => tr!("ucs-field-offset-y"),
        (_, FieldKey::VersatzZ) => tr!("ucs-field-offset-z"),
        (_, FieldKey::InnereDicke) => tr!("shell-field-inside"),
        (_, FieldKey::AeussereDicke) => tr!("shell-field-outside"),
        (_, FieldKey::Durchmesser) => tr!("hole-field-diameter"),
        (_, FieldKey::SenkDurchmesser) => tr!("hole-field-sink-diameter"),
        (_, FieldKey::SenkTiefe) => tr!("hole-field-sink-depth"),
        (_, FieldKey::SenkWinkel) => tr!("hole-field-sink-angle"),
        (_, FieldKey::SpitzenWinkel) => tr!("hole-field-tip-angle"),
        (_, FieldKey::GewindeLaenge) => tr!("hole-field-thread-length"),
        (_, FieldKey::GewindeVersatz) => tr!("hole-field-thread-offset"),
        (FeatureKind::Pattern(p), FieldKey::Anzahl1)
            if !matches!(p.layout, PatternLayout::Rect { .. }) =>
        {
            tr!("pattern-field-count")
        }
        (_, FieldKey::Anzahl1) => tr!("pattern-field-count-1"),
        (_, FieldKey::Anzahl2) => tr!("pattern-field-count-2"),
    }
}

/// Einheit, die eine Formel in diesem Feld ergeben muss (eine reine Zahl passt immer, P4). Der
/// Fasenwinkel steht wie im Fenster in Grad im Feld (`BlendArt::FaseWinkel::winkel`); eine
/// Winkelformel ergibt Grad, der Wert wird ohne Umrechnung geschrieben.
pub fn field_unit(_kind: &FeatureKind, key: FieldKey) -> ParamUnit {
    match key {
        FieldKey::Winkel
        | FieldKey::Verjuengung
        | FieldKey::Verjuengung2
        | FieldKey::Winkel2
        | FieldKey::WinkelX
        | FieldKey::WinkelY
        | FieldKey::WinkelZ
        | FieldKey::SenkWinkel
        | FieldKey::SpitzenWinkel => ParamUnit::Angle,
        FieldKey::Massstab
        | FieldKey::MassstabX
        | FieldKey::MassstabY
        | FieldKey::MassstabZ
        | FieldKey::Anteil
        | FieldKey::Anzahl1
        | FieldKey::Anzahl2 => ParamUnit::Number,
        _ => ParamUnit::Length,
    }
}

/// Die **eine** Zuordnung Feldschlüssel → Feld der Art. `$r` ist `&` oder `&mut`; daraus
/// entstehen [`field_ref`] (Lesen) und [`field_mut`] (Schreiben), damit jedes Feld nur einmal
/// eingetragen wird (Aufgaben 5–6 ergänzen hier).
macro_rules! field_table {
    ($kind:expr, $key:expr, $opt:ident, $($r:tt)+) => {{
        use FieldKey::*;
        match $kind {
            FeatureKind::Box { size, origin } => match $key {
                Breite => Some($($r)+ size.x),
                Tiefe => Some($($r)+ size.y),
                Hoehe => Some($($r)+ size.z),
                X => Some($($r)+ origin.x),
                Y => Some($($r)+ origin.y),
                Z => Some($($r)+ origin.z),
                _ => None,
            },
            FeatureKind::Cylinder {
                radius,
                height,
                origin,
            }
            | FeatureKind::Cone {
                radius,
                height,
                origin,
            } => match $key {
                Radius => Some($($r)+ *radius),
                Hoehe => Some($($r)+ *height),
                X => Some($($r)+ origin.x),
                Y => Some($($r)+ origin.y),
                Z => Some($($r)+ origin.z),
                _ => None,
            },
            FeatureKind::Sphere { radius, origin } => match $key {
                Radius => Some($($r)+ *radius),
                X => Some($($r)+ origin.x),
                Y => Some($($r)+ origin.y),
                Z => Some($($r)+ origin.z),
                _ => None,
            },
            FeatureKind::Extrude {
                height,
                taper,
                options,
                ..
            } => match $key {
                Hoehe => Some($($r)+ *height),
                Verjuengung => Some($($r)+ *taper),
                _ => match options {
                    Some(o) => o.$opt($key),
                    None => None,
                },
            },
            FeatureKind::Revolve { options: Some(o), .. } => o.$opt($key),
            FeatureKind::Move { delta, .. } => match $key {
                X => Some($($r)+ delta.x),
                Y => Some($($r)+ delta.y),
                Z => Some($($r)+ delta.z),
                _ => None,
            },
            FeatureKind::MoveBodies(BodyMove { motion, .. })
            | FeatureKind::MoveFaces(MoveFacesSpec { motion, .. }) => match (motion, $key) {
                (Motion::Translate { delta, .. }, X) => Some($($r)+ delta.x),
                (Motion::Translate { delta, .. }, Y) => Some($($r)+ delta.y),
                (Motion::Translate { delta, .. }, Z) => Some($($r)+ delta.z),
                (Motion::PointToPosition { position, .. }, X) => Some($($r)+ position.x),
                (Motion::PointToPosition { position, .. }, Y) => Some($($r)+ position.y),
                (Motion::PointToPosition { position, .. }, Z) => Some($($r)+ position.z),
                (Motion::Along { distance, .. }, Abstand) => Some($($r)+ *distance),
                (Motion::Rotate { angle_deg, .. }, Winkel) => Some($($r)+ *angle_deg),
                _ => None,
            },
            FeatureKind::ScaleBodies(s) => match ($($r)+ s.factors, $key) {
                (ScaleFactors::Uniform(f), Massstab) => Some($($r)+ *f),
                (ScaleFactors::Axes(f), MassstabX) => Some($($r)+ f.x),
                (ScaleFactors::Axes(f), MassstabY) => Some($($r)+ f.y),
                (ScaleFactors::Axes(f), MassstabZ) => Some($($r)+ f.z),
                _ => None,
            },
            FeatureKind::MeshBody { offset, scale, .. } => match $key {
                X => Some($($r)+ offset.x),
                Y => Some($($r)+ offset.y),
                Z => Some($($r)+ offset.z),
                Massstab => Some($($r)+ *scale),
                _ => None,
            },
            FeatureKind::Pattern(p) => match ($($r)+ p.layout, $key) {
                (PatternLayout::Rect { first, .. }, Anzahl1) => Some($($r)+ first.count),
                (PatternLayout::Rect { second, .. }, Anzahl2) => Some($($r)+ second.count),
                (PatternLayout::Rect { first, .. }, Abstand1) => Some($($r)+ first.value),
                (PatternLayout::Rect { second, .. }, Abstand2) => Some($($r)+ second.value),
                (PatternLayout::Circle { count, .. }, Anzahl1) => Some(count),
                (PatternLayout::Circle { angle, .. }, Winkel) => Some(angle),
                (PatternLayout::Path(p), Anzahl1) => Some($($r)+ p.count),
                (PatternLayout::Path(p), Abstand1) => Some($($r)+ p.value),
                (PatternLayout::Path(p), Anteil) => Some($($r)+ p.start),
                _ => None,
            },
            FeatureKind::OffsetFaces(s) => match $key {
                Abstand => Some($($r)+ s.distance),
                _ => None,
            },
            FeatureKind::Taper(s) => match $key {
                Winkel => Some($($r)+ s.angle),
                Winkel2 => Some($($r)+ s.angle2),
                _ => None,
            },
            FeatureKind::Thread(t) => match ($($r)+ t.part, $key) {
                (Some(p), GewindeLaenge) => Some($($r)+ p.length),
                (Some(p), GewindeVersatz) => Some($($r)+ p.offset),
                _ => None,
            },
            FeatureKind::Shell(s) => match $key {
                InnereDicke => Some($($r)+ s.inside),
                AeussereDicke => Some($($r)+ s.outside),
                _ => None,
            },
            FeatureKind::Verrunden { art, .. } => match (art, $key) {
                (BlendArt::Rundung { radius }, Radius) => Some($($r)+ *radius),
                (BlendArt::FaseGleich { abstand }, Abstand) => Some($($r)+ *abstand),
                (BlendArt::FaseZwei { abstand1, .. }, Abstand1) => Some($($r)+ *abstand1),
                (BlendArt::FaseZwei { abstand2, .. }, Abstand2) => Some($($r)+ *abstand2),
                (BlendArt::FaseWinkel { abstand, .. }, Abstand) => Some($($r)+ *abstand),
                (BlendArt::FaseWinkel { winkel, .. }, Winkel) => Some($($r)+ *winkel),
                _ => None,
            },
            FeatureKind::Plane(p) => match ($($r)+ p.def, $key) {
                (_, Versatz) => Some($($r)+ p.offset),
                (PlaneDef::Offset { distance, .. }, Abstand) => Some($($r)+ *distance),
                (PlaneDef::Perpendicular { distance, .. }, Abstand) => Some($($r)+ *distance),
                (PlaneDef::Angle { angle, .. }, Winkel) => Some($($r)+ *angle),
                (PlaneDef::Tangent { angle, .. }, Winkel) => Some($($r)+ *angle),
                (
                    PlaneDef::AlongPath {
                        extent: PathExtent::Absolute,
                        value,
                        ..
                    },
                    Abstand,
                ) => Some($($r)+ *value),
                (
                    PlaneDef::AlongPath {
                        extent: PathExtent::Proportional,
                        value,
                        ..
                    },
                    Anteil,
                ) => Some($($r)+ *value),
                _ => None,
            },
            FeatureKind::Hole(h) => match $key {
                Durchmesser if matches!(h.tap, HoleTap::None | HoleTap::Clearance { .. }) => {
                    Some($($r)+ h.diameter)
                }
                Tiefe => match $($r)+ h.extent {
                    HoleExtent::Distance(d) => Some($($r)+ *d),
                    _ => None,
                },
                Abstand1 | Abstand2 => match $($r)+ h.placement {
                    HolePlacement::AtPoint { edges, .. } => match $($r)+ edges[..] {
                        [e, ..] if $key == Abstand1 => Some($($r)+ e.distance),
                        [_, e, ..] if $key == Abstand2 => Some($($r)+ e.distance),
                        _ => None,
                    },
                    _ => None,
                },
                SenkDurchmesser => match $($r)+ h.shape {
                    HoleShape::Counterbore { diameter, .. }
                    | HoleShape::Countersink { diameter, .. } => Some($($r)+ *diameter),
                    HoleShape::Simple => None,
                },
                SenkTiefe => match $($r)+ h.shape {
                    HoleShape::Counterbore { depth, .. } => Some($($r)+ *depth),
                    _ => None,
                },
                SenkWinkel => match $($r)+ h.shape {
                    HoleShape::Countersink { angle, .. } => Some($($r)+ *angle),
                    _ => None,
                },
                SpitzenWinkel => match $($r)+ h.tip_angle {
                    Some(a) => Some($($r)+ *a),
                    None => None,
                },
                GewindeLaenge => match $($r)+ h.tap {
                    HoleTap::Tapped { range: Some(r), .. } => Some($($r)+ r.length),
                    _ => None,
                },
                GewindeVersatz => match $($r)+ h.tap {
                    HoleTap::Tapped { range: Some(r), .. } => Some($($r)+ r.offset),
                    _ => None,
                },
                _ => None,
            },
            FeatureKind::Ucs(u) => match $key {
                WinkelX => Some($($r)+ u.angles[0]),
                WinkelY => Some($($r)+ u.angles[1]),
                WinkelZ => Some($($r)+ u.angles[2]),
                VersatzX => Some($($r)+ u.offsets[0]),
                VersatzY => Some($($r)+ u.offsets[1]),
                VersatzZ => Some($($r)+ u.offsets[2]),
                _ => None,
            },
            FeatureKind::Point(p) => match ($($r)+ p.def, $key) {
                (
                    PointDef::AlongPath {
                        mode: PathExtent::Absolute,
                        value,
                        ..
                    },
                    Abstand,
                ) => Some($($r)+ *value),
                (
                    PointDef::AlongPath {
                        mode: PathExtent::Proportional,
                        value,
                        ..
                    },
                    Anteil,
                ) => Some($($r)+ *value),
                _ => None,
            },
            _ => None,
        }
    }};
}

/// Verweis auf das Feld; `None`, wenn die Art es nicht hat.
fn field_ref(kind: &FeatureKind, key: FieldKey) -> Option<&f64> {
    field_table!(kind, key, number, &)
}

/// Veränderbarer Verweis auf das Feld; `None`, wenn die Art es nicht hat.
fn field_mut(kind: &mut FeatureKind, key: FieldKey) -> Option<&mut f64> {
    field_table!(kind, key, number_mut, &mut)
}

/// Wert des Feldes; `None`, wenn die Art es nicht hat.
pub fn field_value(kind: &FeatureKind, key: FieldKey) -> Option<f64> {
    if let FeatureKind::PluginBody(b) = kind {
        return plugin_axis(key).and_then(|i| Some(b.mesh_pose()?.offset[i]));
    }
    field_ref(kind, key).copied()
}

/// Achse der Position eines Plug-in-Netzkörpers zum Feld `key` (nur x/y/z).
fn plugin_axis(key: FieldKey) -> Option<usize> {
    match key {
        FieldKey::X => Some(0),
        FieldKey::Y => Some(1),
        FieldKey::Z => Some(2),
        _ => None,
    }
}

/// Schreibt den Wert in das Feld; `false`, wenn die Art es nicht hat.
pub fn set_field_value(kind: &mut FeatureKind, key: FieldKey, v: f64) -> bool {
    // Plug-in-Netzkörper: Die Position wird die Lage des Nutzers (Ruling 20).
    if let FeatureKind::PluginBody(b) = kind {
        let (Some(i), Some(mut pose)) = (plugin_axis(key), b.mesh_pose()) else {
            return false;
        };
        pose.offset[i] = v;
        b.user_pose = Some(pose);
        return true;
    }
    match field_mut(kind, key) {
        Some(slot) => {
            *slot = v;
            true
        }
        None => false,
    }
}

/// Wertfehler eines Formelergebnisses `v` im Feld, sonst `None`. Maße (Breite, Tiefe, Höhe,
/// Radius, auch die Extrusionshöhe, die der Kernel nur positiv kennt, und die Fasenabstände)
/// müssen größer als 0 sein; der Maßstab eines Netz-Körpers muss in
/// `MIN_MESH_SCALE..=MAX_MESH_SCALE` liegen (wie beim Eintippen); der Fasenwinkel in
/// `MIN_CHAMFER_ANGLE_DEG..=MAX_CHAMFER_ANGLE_DEG` (Grenzen eingeschlossen, wie im Fenster
/// „Fase“); Lagen und Verschiebungen dürfen jedes Vorzeichen haben. Das Kleinstmaß einer Rundung
/// oder Fase prüft der Kernel beim Rechnen (Fehlerstatus mit seiner Meldung).
fn value_issue(kind: &FeatureKind, key: FieldKey, v: f64, tolerance: f64) -> Option<String> {
    // Konstruktionsebenen: Abstand mit jedem Vorzeichen (andere Seite der Basis), Winkel ohne
    // Grenzen (Skizzen 6, wie Fusion); die Bereichsprüfung macht die Berechnung.
    // Drehen: Winkel mit Vorzeichen bis ±360° (die Berechnung prüft den Bereich).
    // Verschieben (Körper, Flächen): Abstand und Winkel mit jedem Vorzeichen; Verjüngung ebenso, ihre
    // Grenze prüft die Berechnung.
    // Fläche versetzen: negativ = in den Körper hinein; 0 weist die Berechnung ab.
    // Anordnung: jedes Vorzeichen; Anzahl und Winkel prüft die Berechnung.
    // Punkt entlang Pfad: wie die Ebene entlang Pfad (auch vor dem Anfang, gerade verlängert).
    if matches!(
        kind,
        FeatureKind::Plane(_)
            | FeatureKind::Point(_)
            | FeatureKind::Ucs(_)
            | FeatureKind::Revolve { .. }
            | FeatureKind::OffsetFaces(_)
            | FeatureKind::MoveBodies(_)
            | FeatureKind::MoveFaces(_)
            | FeatureKind::Taper(_)
            | FeatureKind::Pattern(_)
    ) {
        return None;
    }
    // Gewinde: Länge und Versatz dürfen 0 sein, negativ nicht.
    if matches!(kind, FeatureKind::Thread(_)) {
        return crate::thread::field_fault(key, v);
    }
    // Körper skalieren (TP 9): jeder Faktor über 0 (S3, S4), ohne die Grenzen des Netz-Maßstabs.
    if matches!(kind, FeatureKind::ScaleBodies(_)) {
        return (!valid_factor(v)).then(|| {
            tr!(
                "feature-value-scale-positive",
                field = field_label(kind, key),
                value = expr::display_number(&scale_text(v))
            )
        });
    }
    // Bohrung: Der Abstand zur Bezugskante darf 0 sein (Punkt auf der Kante); ob er zur Lage
    // passt, prüft die Berechnung. Winkel und Versätze prüft sie ebenfalls.
    if matches!(kind, FeatureKind::Hole(_))
        && matches!(key, FieldKey::Abstand1 | FieldKey::Abstand2)
    {
        return None;
    }
    match key {
        FieldKey::Breite
        | FieldKey::Tiefe
        | FieldKey::Hoehe
        | FieldKey::Radius
        | FieldKey::Abstand
        | FieldKey::Abstand1
        | FieldKey::Abstand2
        | FieldKey::Wandstaerke
        | FieldKey::Durchmesser
        | FieldKey::SenkDurchmesser
        | FieldKey::SenkTiefe
        | FieldKey::GewindeLaenge
            if v <= tolerance =>
        {
            Some(tr!(
                "feature-value-length",
                field = (field_label(kind, key)).to_string(),
                value = if planora_i18n::current_unit() == planora_i18n::DisplayUnit::Millimeter {
                    expr::display_number(&expr::short_number(v))
                } else {
                    planora_i18n::len_arg(v, String::new())
                },
                unit = planora_i18n::unit_symbol()
            ))
        }
        FieldKey::Massstab if !(MIN_MESH_SCALE..=MAX_MESH_SCALE).contains(&v) => Some(tr!(
            "feature-value-scale",
            value = expr::display_number(&scale_text(v))
        )),
        FieldKey::Winkel if !(MIN_CHAMFER_ANGLE_DEG..=MAX_CHAMFER_ANGLE_DEG).contains(&v) => {
            Some(tr!(
                "feature-value-angle",
                value = expr::display_number(&angle_text(v))
            ))
        }
        _ => None,
    }
}

/// Text eines unzulässigen Fasenwinkels: kurz ([`expr::short_number`], „200“), außer wenn die
/// gerundete Zahl selbst zulässig wäre (0,999 → „1“, 179,004 → „179“); dann verlustfrei
/// ([`expr::number_text`]), damit die Meldung sich nicht selbst widerspricht.
fn angle_text(v: f64) -> String {
    let short = expr::short_number(v);
    let rounded_inside = short
        .replace(',', ".")
        .parse::<f64>()
        .is_ok_and(|r| (MIN_CHAMFER_ANGLE_DEG..=MAX_CHAMFER_ANGLE_DEG).contains(&r));
    if rounded_inside {
        expr::number_text(v)
    } else {
        short
    }
}

/// Verlustfreier, kurzer Text eines Maßstabs für die Wertfehler-Meldung: nie gerundet (eine
/// gerundete Zahl wie „0“ für 5e-7 oder „1000000“ für 1000000,0000001 widerspräche dem Satz);
/// sehr kleine und sehr große Beträge in Exponentschreibweise („5e-7“, „1e20“), sonst
/// [`expr::number_text`] („1000000,0000001“). Dezimalkomma.
fn scale_text(v: f64) -> String {
    let a = v.abs();
    if v != 0.0 && a.is_finite() && !(MIN_MESH_SCALE..1e15).contains(&a) {
        format!("{v:e}").replace('.', ",")
    } else {
        expr::number_text(v)
    }
}

/// Fehler einer Formel nach dem Durchgang (P3).
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum FormulaIssue {
    /// Die Formel lässt sich nicht auswerten; das Feld behält seinen letzten Wert.
    Broken(String),
    /// Das Ergebnis passt nicht zum Feld; der Wert steht trotzdem im Feld.
    Value(String),
}

impl FormulaIssue {
    pub(crate) fn message(&self) -> &str {
        match self {
            FormulaIssue::Broken(m) | FormulaIssue::Value(m) => m,
        }
    }
}

/// Ergebnis der Auswertung eines Features.
pub(crate) struct Evaluated {
    /// Art mit den Formelwerten (Felder mit Formelfehler unverändert).
    pub(crate) kind: FeatureKind,
    /// Erster Fehler in Feldreihenfolge.
    pub(crate) issue: Option<FormulaIssue>,
}

/// Wertet alle Formeln eines Features aus. Schlüssel, die die Art nicht hat, bleiben
/// unbeachtet (sie werden an den Eingängen abgelehnt).
pub(crate) fn evaluate(
    kind: &FeatureKind,
    formulas: &Formulas,
    scope: &ParamScope,
    tolerance: f64,
) -> Evaluated {
    let mut out = kind.clone();
    let mut issue = None;
    if !has_formulas(kind, formulas) {
        return Evaluated { kind: out, issue };
    }
    if let (FeatureKind::Sketch(sf), FeatureKind::Sketch(target)) = (kind, &mut out) {
        let (sketch, sketch_issue) = evaluate_sketch(sf, scope);
        target.sketch = sketch;
        issue = sketch_issue;
    }
    for key in field_keys(kind) {
        let Some(text) = formulas.get(&key) else {
            continue;
        };
        match scope.eval(text, field_unit(kind, key)) {
            Err(m) => {
                issue.get_or_insert(FormulaIssue::Broken(m));
            }
            Ok(v) => {
                set_field_value(&mut out, key, v);
                if let Some(m) = value_issue(kind, key, v, tolerance) {
                    issue.get_or_insert(FormulaIssue::Value(m));
                }
            }
        }
    }
    Evaluated { kind: out, issue }
}

/// Hat das Feature Formeln (in Feldern oder, bei Skizzen, an Maßen)?
pub(crate) fn has_formulas(kind: &FeatureKind, formulas: &Formulas) -> bool {
    !formulas.is_empty()
        || matches!(kind, FeatureKind::Sketch(sf)
            if !sf.formulas.is_empty() || !sf.text_formulas.is_empty())
}

/// Einheit, die eine Formel an diesem Skizzenmaß ergeben muss: Winkel bei Winkelmaßen (auch
/// dem Winkel einer Ellipse), sonst Länge. Eine reine Zahl passt immer (P4).
pub fn constraint_unit(kind: &ConstraintKind) -> ParamUnit {
    match kind {
        ConstraintKind::Angle(..) | ConstraintKind::EllipseAngle(..) => ParamUnit::Angle,
        // Musterwerte (Skizzen 5): Anzahl ohne Einheit, Winkel in Grad, Abstand als Länge.
        ConstraintKind::PatternValue(_, PatternSlot::Start, _) => ParamUnit::Number,
        ConstraintKind::PatternValue(_, slot, _) if slot.is_count() => ParamUnit::Number,
        ConstraintKind::PatternValue(_, PatternSlot::Angle, _) => ParamUnit::Angle,
        _ => ParamUnit::Length,
    }
}

/// Gespeicherter Zahlenwert eines Maßes ([`ConstraintKind::value`]), auch eines Musterwerts;
/// `None` für Abhängigkeiten ohne Zahlenwert.
fn dimension_value(kind: &ConstraintKind) -> Option<f64> {
    kind.value()
}

/// Text einer Ablehnung durch die Skizze ohne die Vorsilbe der Fehlerart.
fn sketch_reason(e: &SketchError) -> String {
    match e {
        SketchError::InvalidInput(m) | SketchError::Degenerate(m) | SketchError::WrongType(m) => {
            m.clone()
        }
        other => other.to_string(),
    }
}

/// Meldung zu einer Formel der Texthöhe („Formel der Texthöhe: …“).
fn text_height_message(reason: &str) -> String {
    tr!("feature-formula-in-text-height", msg = reason.to_string())
}

/// Ein ausgewerteter Maßwert, der noch in die Skizze muss.
struct DimValue {
    id: ConstraintId,
    /// Wert in der Skizze (Bogenmaß bei Winkeln).
    stored: f64,
    /// Wert der Formel (Grad bei Winkeln) für die Meldung.
    shown: f64,
    unit: ParamUnit,
}

/// Wertet die Maßformeln einer Skizze aus und schreibt die Werte in eine Kopie der Definition,
/// nur bitweise andere Werte (sonst bleibt der Stand der Skizze gleich). Formeln an fehlenden,
/// anzeigenden oder nicht maßgebenden Abhängigkeiten bleiben unbeachtet (die Eingänge entfernen
/// sie). Lehnt die Skizze einen Wert ab, wird er nach den übrigen noch einmal versucht (die
/// kleine Halbachse einer Ellipse darf nicht länger als die große sein, beide können zugleich
/// wechseln); bleibt es bei der Ablehnung, ist das ein Wertfehler und das Maß behält seinen
/// letzten Wert.
fn evaluate_sketch(sf: &SketchFeature, scope: &ParamScope) -> (Sketch, Option<FormulaIssue>) {
    let mut sketch = sf.sketch.clone();
    let mut issue = None;
    let mut pending = Vec::new();
    for (id, text) in &sf.formulas {
        let Some(c) = sketch.constraint(*id) else {
            continue;
        };
        if !c.kind.is_dimension() || c.driven {
            continue;
        }
        let unit = constraint_unit(&c.kind);
        match scope.eval(text, unit) {
            Err(m) => {
                issue.get_or_insert(FormulaIssue::Broken(m));
            }
            Ok(v) => {
                let stored = if unit == ParamUnit::Angle {
                    v.to_radians()
                } else {
                    v
                };
                pending.push(DimValue {
                    id: *id,
                    stored,
                    shown: v,
                    unit,
                });
            }
        }
    }
    loop {
        let mut rejected = Vec::new();
        let mut progress = false;
        for d in pending {
            let kind = &sketch.constraint(d.id).expect("checked above").kind;
            if dimension_value(kind).map(f64::to_bits) == Some(d.stored.to_bits()) {
                continue;
            }
            let candidate = kind.with_value(d.stored).expect("a dimension");
            let checked = sketch
                .check_constraint_value(&candidate)
                .and_then(|()| sketch.set_constraint_value(d.id, d.stored));
            match checked {
                Ok(()) => progress = true,
                Err(e) => rejected.push((d, e)),
            }
        }
        if rejected.is_empty() {
            break;
        }
        if !progress {
            let (d, e) = &rejected[0];
            // Winkel lehnt die Skizze nur bei nicht endlichen Werten ab, die eine Formel nie
            // ergibt: Der Zweig „°“ ist derzeit unerreichbar und bleibt als Absicherung.
            let (suffix, value) = if d.unit == ParamUnit::Angle {
                (
                    "°".to_string(),
                    expr::display_number(&expr::short_number(d.shown)),
                )
            } else {
                let unit = planora_i18n::current_unit();
                let value = if unit == planora_i18n::DisplayUnit::Millimeter {
                    expr::display_number(&expr::short_number(d.shown))
                } else {
                    planora_i18n::len_arg(d.shown, String::new())
                };
                (format!(" {}", unit.symbol()), value)
            };
            issue.get_or_insert(FormulaIssue::Value(tr!(
                "feature-value-dimension",
                value = value,
                suffix = suffix,
                reason = (sketch_reason(e)).to_string()
            )));
            break;
        }
        pending = rejected.into_iter().map(|(d, _)| d).collect();
    }
    // Texthöhen (Skizzen 11b): vor dem Lösen, ein Fehler lässt dem Text seine letzte Höhe.
    for (id, text) in &sf.text_formulas {
        if sketch.text(*id).is_none() {
            continue;
        }
        // Ein nicht auswertbarer Text ist ein Formelfehler, eine Ablehnung der Skizze (Höhe ≤ 0)
        // ein Wertfehler.
        match scope.eval(text, ParamUnit::Length) {
            Err(m) => {
                issue.get_or_insert(FormulaIssue::Broken(text_height_message(&m)));
            }
            Ok(v) => {
                if let Err(e) = sketch.set_text_height(*id, v) {
                    issue.get_or_insert(FormulaIssue::Value(text_height_message(&sketch_reason(
                        &e,
                    ))));
                }
            }
        }
    }
    (sketch, issue)
}

/// Gleiche Werte in allen Formelfeldern (bitgenau) und bei Skizzen derselbe Stand der
/// Definition (der Durchgang ändert ihn nur bei einem anderen Maßwert).
pub(crate) fn same_values(a: &FeatureKind, b: &FeatureKind) -> bool {
    let sketches_same = match (a, b) {
        (FeatureKind::Sketch(x), FeatureKind::Sketch(y)) => {
            x.sketch.revision() == y.sketch.revision()
        }
        _ => true,
    };
    sketches_same && field_keys(a).into_iter().all(|k| same_fields(a, b, k))
}

/// Stelle einer Formel: ein Feld des Features oder ein Maß der Skizze.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Slot {
    Field(FieldKey),
    Dim(ConstraintId),
    /// Höhe eines Textes in der Skizze (Skizzen 11b).
    TextHeight(TextId),
}

/// Alle Formeln eines Features mit Stelle und verlangter Einheit: erst die Felder in
/// Feldreihenfolge, dann die Skizzenmaße nach Kennung (nur lebende Abhängigkeiten).
pub(crate) fn formula_slots<'a>(
    kind: &'a FeatureKind,
    formulas: &'a Formulas,
) -> Vec<(Slot, &'a str, ParamUnit)> {
    let mut out: Vec<(Slot, &'a str, ParamUnit)> = field_keys(kind)
        .into_iter()
        .filter_map(|k| {
            formulas
                .get(&k)
                .map(|t| (Slot::Field(k), t.as_str(), field_unit(kind, k)))
        })
        .collect();
    if let FeatureKind::Sketch(sf) = kind {
        for (id, text) in &sf.formulas {
            if let Some(c) = sf.sketch.constraint(*id) {
                out.push((Slot::Dim(*id), text.as_str(), constraint_unit(&c.kind)));
            }
        }
        for (id, text) in &sf.text_formulas {
            if sf.sketch.text(*id).is_some() {
                out.push((Slot::TextHeight(*id), text.as_str(), ParamUnit::Length));
            }
        }
    }
    out
}

/// Nennt eine Formel des Features (Feld oder Skizzenmaß) den Parameter `name` direkt?
pub(crate) fn mentions(kind: &FeatureKind, formulas: &Formulas, name: &str) -> bool {
    formulas.values().any(|t| expr::references(t, name))
        || matches!(kind, FeatureKind::Sketch(sf)
            if sf.formulas.values().any(|t| expr::references(t, name))
                || sf.text_formulas.values().any(|t| expr::references(t, name)))
}

/// Schreibt alle Formeltexte des Features um (Felder und Skizzenmaße); `None` entfernt die
/// Formel. Liefert die Art (mit den neuen Skizzenformeln) und die Feldformeln.
pub(crate) fn rewrite_formulas(
    kind: &FeatureKind,
    formulas: &Formulas,
    f: impl Fn(&str) -> Option<String>,
) -> (FeatureKind, Formulas) {
    let mut kind = kind.clone();
    if let FeatureKind::Sketch(sf) = &mut kind {
        sf.formulas = rewrite_map(&sf.formulas, &f);
        sf.text_formulas = rewrite_map(&sf.text_formulas, &f);
    }
    (kind, rewrite_map(formulas, &f))
}

fn rewrite_map<K: Ord + Copy>(
    map: &BTreeMap<K, String>,
    f: &impl Fn(&str) -> Option<String>,
) -> BTreeMap<K, String> {
    map.iter()
        .filter_map(|(k, t)| f(t).map(|t| (*k, t)))
        .collect()
}

/// Entfernt bei einer Skizze die Formeln an Abhängigkeiten, die keine haben können.
pub(crate) fn prune_sketch(kind: &mut FeatureKind) {
    if let FeatureKind::Sketch(sf) = kind {
        sf.prune_formulas();
    }
}

/// P2 für Skizzen: Formeln an Maßen, deren Wert sich gegenüber `old` geändert hat, entfallen,
/// außer der Formeltext wurde zugleich neu gesetzt (dann gilt die neue Formel).
pub(crate) fn drop_overwritten_dims(old: &FeatureKind, new: &mut FeatureKind) {
    let (FeatureKind::Sketch(o), FeatureKind::Sketch(n)) = (old, new) else {
        return;
    };
    let value = |sk: &Sketch, id: ConstraintId| {
        sk.constraint(id)
            .and_then(|c| dimension_value(&c.kind))
            .map(f64::to_bits)
    };
    let sketch = &n.sketch;
    n.formulas.retain(|id, text| {
        o.formulas.get(id) != Some(text) || value(&o.sketch, *id) == value(sketch, *id)
    });
    // Ebenso die Höhenformel eines Textes, dessen Höhe von Hand geändert wurde.
    let height = |sk: &Sketch, id: TextId| sk.text(id).map(|t| t.height.to_bits());
    n.text_formulas.retain(|id, text| {
        o.text_formulas.get(id) != Some(text) || height(&o.sketch, *id) == height(sketch, *id)
    });
}

/// Alle Schlüssel müssen Felder der Art sein.
pub(crate) fn check_keys(kind: &FeatureKind, formulas: &Formulas) -> Result<(), FeatureError> {
    let keys = field_keys(kind);
    if formulas.keys().all(|k| keys.contains(k)) {
        Ok(())
    } else {
        Err(FeatureError::InvalidInput(tr!("state-field-no-formula")))
    }
}

/// Gleiche Felder bitgenau (−0 ≠ 0, NaN = NaN mit gleichem Bitmuster).
pub(crate) fn same_fields(a: &FeatureKind, b: &FeatureKind, key: FieldKey) -> bool {
    field_value(a, key).map(f64::to_bits) == field_value(b, key).map(f64::to_bits)
}

/// Formelfehler, die schon bestehen: (Feature, Stelle, Formeltext).
pub(crate) type BrokenSet = HashSet<(FeatureId, Slot, String)>;

impl Document {
    /// Die Formeln, die mit den aktuellen Parametern einen Formelfehler haben. Mit `renamed`
    /// (alter, neuer Parametername) stehen die Texte so darin, wie das Umbenennen sie umschreibt.
    pub(crate) fn broken_set(&self, renamed: Option<(&str, &str)>) -> BrokenSet {
        let scope = self.param_scope();
        let mut set = BrokenSet::new();
        for f in &self.features {
            for (slot, text, unit) in formula_slots(&f.kind, &f.formulas) {
                if scope.eval(text, unit).is_err() {
                    let text = match renamed {
                        Some((old, new)) => expr::rename_in(text, old, new),
                        None => text.to_string(),
                    };
                    set.insert((f.id, slot, text));
                }
            }
        }
        set
    }

    /// Strenge Prüfung eines Kandidaten (P3): Lehnt ab, wenn eine Formel mit `scope` einen
    /// Formelfehler hat, der nicht schon in `known` steht. Meldung „{Feature}, {Feld}: {Text}“,
    /// bei Skizzenmaßen „{Skizze}: {Text}“.
    pub(crate) fn check_new_broken(
        id: Option<FeatureId>,
        name: &str,
        kind: &FeatureKind,
        formulas: &Formulas,
        scope: &ParamScope,
        known: &BrokenSet,
    ) -> Result<(), FeatureError> {
        for (slot, text, unit) in formula_slots(kind, formulas) {
            if let Err(m) = scope.eval(text, unit)
                && !id.is_some_and(|id| known.contains(&(id, slot, text.to_string())))
            {
                return Err(FeatureError::Formula(match slot {
                    Slot::Field(key) => tr!(
                        "feature-formula-in-field",
                        name = name.to_string(),
                        field = (field_label(kind, key)).to_string(),
                        msg = m.to_string()
                    ),
                    Slot::Dim(_) => tr!(
                        "feature-formula-in-dim",
                        name = name.to_string(),
                        msg = m.to_string()
                    ),
                    Slot::TextHeight(_) => tr!(
                        "feature-formula-in-dim",
                        name = name.to_string(),
                        msg = text_height_message(&m)
                    ),
                }));
            }
        }
        Ok(())
    }

    /// Auswertungsdurchgang (P1): schreibt die Formelwerte aller Features in ihre Felder und
    /// setzt die Formelfehler. Nur Features mit bitgenau geänderten Werten oder geändertem
    /// Fehler bekommen eine neue Version.
    pub(crate) fn apply_formula_pass(&mut self) {
        let scope = self.param_scope();
        let tolerance = self.kernel.tolerance.linear;
        for idx in 0..self.features.len() {
            let f = &self.features[idx];
            if !has_formulas(&f.kind, &f.formulas) && f.issue.is_none() {
                continue;
            }
            let ev = evaluate(&f.kind, &f.formulas, &scope, tolerance);
            if !same_values(&f.kind, &ev.kind) || ev.issue != f.issue {
                let version = self.bump();
                let f = &mut self.features[idx];
                f.kind = ev.kind;
                f.issue = ev.issue;
                f.version = version;
            }
        }
    }

    /// Wie [`Document::add_feature`], mit Formeln. Schlüssel, die die Art nicht hat →
    /// [`FeatureError::InvalidInput`]; eine Formel, die sich nicht auswerten lässt →
    /// [`FeatureError::Formula`] („{name}, {Feld}: {Meldung}“). Bei einem Fehler bleibt das
    /// Dokument unverändert. Ein unzulässiges Ergebnis (etwa Breite ≤ 0) ist keine Ablehnung,
    /// sondern ergibt den Fehlerstatus.
    pub fn add_feature_with_formulas(
        &mut self,
        name: impl Into<String>,
        kind: FeatureKind,
        formulas: Formulas,
    ) -> Result<FeatureId, FeatureError> {
        let name = name.into();
        let mut kind = kind;
        prune_sketch(&mut kind);
        self.check_references(&kind, self.marker)?;
        check_keys(&kind, &formulas)?;
        crate::thread::check_plain_values(&kind, &formulas)?;
        Document::check_new_broken(
            None,
            &name,
            &kind,
            &formulas,
            &self.param_scope(),
            &BrokenSet::new(),
        )?;
        self.insert_feature(name, kind, formulas)
    }

    /// Ändert Art und Formeln eines Features in einem Schritt; `formulas` ersetzt die ganze
    /// Tabelle des Features. Prüfungen wie [`Document::update_with_report`] und
    /// [`Document::add_feature_with_formulas`]; ein Formelfehler, den das Feature schon vorher
    /// mit demselben Text hatte (etwa nach dem Laden), wird geduldet.
    pub fn update_with_formulas(
        &mut self,
        id: FeatureId,
        f: impl FnOnce(&mut FeatureKind),
        formulas: Formulas,
    ) -> Result<crate::RecomputeReport, FeatureError> {
        self.update_with_formulas_repicked(id, f, formulas, &[])
    }

    /// Wie [`Document::update_with_formulas`]; dazu hat der Nutzer in diesem Bearbeiten die
    /// Körperbezüge `repicked` ausdrücklich gewählt (Auswahlliste, Häkchen), auch wenn es derselbe
    /// Platz wie vorher ist. Deren gemerkte Kennung (Spec §6.1) entfällt: Ein Bezug, dessen Körper
    /// „nicht mehr vorhanden“ war, meint danach den Körper, der heute an diesem Platz liegt. Nur
    /// eine ausdrückliche Wahl ersetzt den Eintrag, nie ein bloßes Übernehmen.
    pub fn update_with_formulas_repicked(
        &mut self,
        id: FeatureId,
        f: impl FnOnce(&mut FeatureKind),
        formulas: Formulas,
        repicked: &[crate::model::BodyRef],
    ) -> Result<crate::RecomputeReport, FeatureError> {
        let (idx, kind) = self.updated_kind(id, f)?;
        check_keys(&kind, &formulas)?;
        self.commit_update(idx, kind, formulas, repicked)
    }
}
