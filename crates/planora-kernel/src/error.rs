use planora_i18n::tr;
use std::fmt;

#[derive(Debug, Clone, PartialEq)]
pub enum KernelError {
    ProfileNotClosed,
    DegenerateSegment,
    ZeroAreaProfile,
    InvalidDimension(f64),
    ProfileOffAxis,
    ProfileCrossesAxis,
    UnsupportedSegment(String),
    NonSimilarityTransform,
    InvalidFrame,
    HoleOutsideOuter,
    ProfileLoopsIntersect,
    NestedHoles,
    ProfileSelfIntersects,
    InvalidSurface(String),
    InvalidCurve(String),
    /// Die Verjüngung lässt eine Kontur zusammenfallen oder sich selbst schneiden.
    TaperTooLarge,
    /// Verjüngung an einer Ecke mit Bogen ohne tangentialen Übergang (noch nicht unterstützt).
    TaperCornerUnsupported,
    /// Drehen: Das Profil hat ein Loch (noch nicht unterstützt).
    RevolveHole,
    /// Drehen: Die Achse ist nicht endlich oder kürzer als die Toleranz.
    RevolveAxisZero,
    /// Drehen: Kein Linienstück des Profils liegt auf der Achse.
    RevolveNoAxisEdge,
    /// Drehen: Das Profil liegt auf beiden Seiten der Achse.
    RevolveBothSides,
    /// Drehen: Der Winkel liegt nicht in (0, 360°] oder ist keine endliche Zahl.
    RevolveAngle,
    /// Drehen um versetzte Achse: Die Achse liegt nicht parallel zur Profilebene oder in ihr.
    RevolveOffsetPlacement,
    /// Drehen um versetzte Achse: Bögen, Freiformkurven oder schräge Linien im Profil.
    RevolveOffsetShape,
    /// Drehen um versetzte Achse: Das Profil berührt oder kreuzt die Fußlinie der Achse.
    RevolveOffsetSide,
    /// Drehen um versetzte Achse: Der Teilwinkel überdeckt das Profil mit sich selbst.
    RevolveOffsetOverlap,
    /// Die gewählte Fläche ist nicht eben und lässt sich nicht als Profil lesen.
    FaceNotPlanar,
    /// Die Fläche gibt es im Körper nicht.
    FaceNotFound,
    /// Skalieren: Ein Faktor ist nicht größer als 0 oder keine endliche Zahl.
    InvalidScale,
    /// Skalieren: Ecken, Kanten und Flächen passen danach nicht mehr innerhalb der
    /// Modelltoleranz zusammen. Die Ursache steht nur in der Debug-Ausgabe.
    ScaleMisfit(String),
}

impl fmt::Display for KernelError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            KernelError::ProfileNotClosed => tr!("kernel-profile-not-closed"),
            KernelError::DegenerateSegment => tr!("kernel-degenerate-segment"),
            KernelError::ZeroAreaProfile => tr!("kernel-zero-area-profile"),
            KernelError::InvalidDimension(x) => {
                tr!("kernel-invalid-dimension", x = x.to_string())
            }
            KernelError::ProfileOffAxis => tr!("kernel-profile-off-axis"),
            KernelError::ProfileCrossesAxis => tr!("kernel-profile-crosses-axis"),
            KernelError::UnsupportedSegment(what) => {
                tr!("kernel-unsupported-segment", what = what)
            }
            KernelError::NonSimilarityTransform => tr!("kernel-non-similarity"),
            KernelError::InvalidFrame => tr!("kernel-invalid-frame"),
            KernelError::HoleOutsideOuter => tr!("kernel-hole-outside-outer"),
            KernelError::ProfileLoopsIntersect => tr!("kernel-profile-loops-intersect"),
            KernelError::NestedHoles => tr!("kernel-nested-holes"),
            KernelError::ProfileSelfIntersects => tr!("kernel-profile-self-intersects"),
            KernelError::InvalidSurface(m) => tr!("kernel-invalid-surface", msg = m),
            KernelError::InvalidCurve(m) => tr!("kernel-invalid-curve", msg = m),
            KernelError::TaperTooLarge => tr!("kernel-taper-too-large"),
            KernelError::TaperCornerUnsupported => tr!("kernel-taper-corner-unsupported"),
            KernelError::RevolveHole => tr!("kernel-revolve-hole"),
            KernelError::RevolveAxisZero => tr!("kernel-revolve-axis-zero"),
            KernelError::RevolveNoAxisEdge => tr!("kernel-revolve-no-axis-edge"),
            KernelError::RevolveBothSides => tr!("kernel-revolve-both-sides"),
            KernelError::RevolveAngle => tr!("kernel-revolve-angle"),
            KernelError::RevolveOffsetPlacement => tr!("kernel-revolve-offset-placement"),
            KernelError::RevolveOffsetShape => tr!("kernel-revolve-offset-shape"),
            KernelError::RevolveOffsetSide => tr!("kernel-revolve-offset-side"),
            KernelError::RevolveOffsetOverlap => tr!("kernel-revolve-offset-overlap"),
            KernelError::FaceNotPlanar => tr!("kernel-face-not-planar"),
            KernelError::FaceNotFound => tr!("kernel-face-not-found"),
            KernelError::InvalidScale => tr!("kernel-invalid-scale"),
            KernelError::ScaleMisfit(_) => tr!("kernel-scale-misfit"),
        };
        f.write_str(&text)
    }
}

impl std::error::Error for KernelError {}
