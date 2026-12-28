//! Fehler des Feature-Baums (Meldungen für die Oberfläche, in der Sprache des Programms).

use planora_i18n::tr;
use std::fmt;
use thiserror::Error;

/// Woran eine Bohrung scheitert, soweit es zu einem Feld gehört (die Oberfläche nennt das Feld).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HoleFault {
    /// Ein Maß ist nicht positiv.
    Size,
    Angle,
    CounterboreDepth,
    SinkDiameter,
    ThreadLength,
    ThreadOffset,
    /// Das Ziel von „Bis“.
    Target,
}

#[derive(Debug, Clone, PartialEq, Error)]
pub enum FeatureError {
    UnknownFeature,
    ForwardReference,
    FaceNotFound {
        origin: u64,
        role: String,
    },
    EdgeNotFound {
        a: String,
        b: String,
    },
    UntaggedFace,
    UntaggedEdge,
    BodyNotFound {
        feature: u64,
        index: usize,
    },
    Kernel(String),
    Sketch(String),
    ImplausibleResult,
    ImplausibleFreeformResult,
    ImplausibleBlend,
    MeshBodyLocked,
    MeshMissing(u64),
    StepShapeMissing(u64),
    /// Der gespeicherte STEP-Text lässt sich nicht zu einem Körper bauen (P14: nur dieses
    /// Feature bekommt den Fehlerstatus, das Dokument lädt).
    StepShape(String),
    /// Ein Import wurde ganz zurückgenommen; Meldung „„{Name}“: {Grund}“, fertig für die
    /// Oberfläche ([`crate::Document::add_step_bodies`]).
    StepImport(String),
    /// Ablehnung eines Plug-in-Körper-Schritts; der Text beginnt mit der festen Kennung des
    /// Vertrags (`not-owner`, `unknown-body`, `in-use: …`, `invalid-recipe: …` …).
    PluginBody(String),
    HasDependents(Vec<u64>),
    InvalidInput(String),
    /// Wie [`FeatureError::InvalidInput`], zu einem Feld der Bohrung.
    Hole(HoleFault, String),
    OutOfRange(String),
    /// Ungültige Formel oder Parametertabelle (Meldung fertig für die Oberfläche).
    Formula(String),
    /// Ein Parameter lässt sich nicht löschen, weil Formeln ihn nennen.
    ParameterInUse {
        name: String,
        users: Vec<String>,
    },
    /// Die Berechnung wurde über die Abbruchmarke beendet (Status „Berechnung abgebrochen“);
    /// wird nicht als Fehlschlag gemerkt, ein späteres Neuberechnen rechnet wieder.
    Cancelled,
    /// Umordnen in der Zeitleiste abgelehnt ([`crate::Document::move_steps`]); nichts geändert.
    MoveRefused(crate::MoveRefusal),
}

impl fmt::Display for FeatureError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            FeatureError::UnknownFeature => tr!("feature-err-unknown-feature"),
            FeatureError::ForwardReference => tr!("feature-err-forward-reference"),
            FeatureError::FaceNotFound { origin, role } => {
                let (role, dropped) = crate::face_refs::strip_dropped(role);
                let role = crate::role_label::role_label(role);
                if dropped {
                    tr!(
                        "feature-err-face-profile-dropped",
                        role = role.as_str(),
                        origin = origin.to_string()
                    )
                } else {
                    tr!(
                        "feature-err-face-not-found",
                        role = role.as_str(),
                        origin = origin.to_string()
                    )
                }
            }
            FeatureError::EdgeNotFound { a, b } => {
                let a = crate::role_label::role_label(crate::face_refs::strip_dropped(a).0);
                let b = crate::role_label::role_label(crate::face_refs::strip_dropped(b).0);
                tr!("feature-err-edge-not-found", a = a.as_str(), b = b.as_str())
            }
            FeatureError::UntaggedFace => tr!("feature-err-untagged-face"),
            FeatureError::UntaggedEdge => tr!("feature-err-untagged-edge"),
            FeatureError::BodyNotFound { feature, index } => tr!(
                "feature-err-body-not-found",
                index = index.to_string(),
                feature = feature.to_string()
            ),
            FeatureError::Kernel(d) => tr!("feature-err-kernel", detail = d.as_str()),
            FeatureError::Sketch(d) => tr!("feature-err-sketch", detail = d.as_str()),
            FeatureError::ImplausibleResult => tr!("feature-err-implausible"),
            FeatureError::ImplausibleFreeformResult => tr!("feature-err-implausible-freeform"),
            FeatureError::ImplausibleBlend => tr!("feature-err-implausible-blend"),
            FeatureError::MeshBodyLocked => tr!("feature-mesh-locked"),
            FeatureError::MeshMissing(id) => tr!("feature-err-mesh-missing", id = id.to_string()),
            FeatureError::StepShapeMissing(id) => {
                tr!("feature-err-step-shape-missing", id = id.to_string())
            }
            FeatureError::StepShape(d) => tr!("feature-err-step-shape", detail = d.as_str()),
            FeatureError::StepImport(m) | FeatureError::PluginBody(m) => m.clone(),
            FeatureError::HasDependents(ids) => {
                tr!("feature-err-dependents", ids = join_ids(ids))
            }
            FeatureError::InvalidInput(d) | FeatureError::Hole(_, d) => {
                tr!("feature-err-invalid-input", detail = d.as_str())
            }
            FeatureError::OutOfRange(what) => tr!(
                "feature-err-out-of-range",
                what = what.as_str(),
                max = planora_i18n::len_arg(
                    crate::compute::MAX_COORD_MM,
                    format!("{:e}", crate::compute::MAX_COORD_MM)
                ),
                unit = planora_i18n::unit_symbol()
            ),
            FeatureError::Formula(m) => m.clone(),
            FeatureError::Cancelled => tr!("feature-err-cancelled"),
            FeatureError::ParameterInUse { name, users } => tr!(
                "feature-err-parameter-in-use",
                name = name.as_str(),
                users = users.join(", ")
            ),
            // Ohne Dokument keine Namen: die Kennungen der Schritte stehen an ihrer Stelle.
            FeatureError::MoveRefused(r) => r.message_with(|id| format!("#{}", id.0)),
        };
        f.write_str(&text)
    }
}

fn join_ids(ids: &[u64]) -> String {
    ids.iter()
        .map(u64::to_string)
        .collect::<Vec<_>>()
        .join(", ")
}
