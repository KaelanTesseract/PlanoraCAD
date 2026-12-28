//! Fehler der Zeichnungserzeugung (Meldungen in der aktuellen Sprache).

use crate::DrawBody;
use planora_exchange::ExchangeError;
use planora_i18n::tr;
use planora_kernel::thread_form::is_thread_flank;

/// Fehler beim Berechnen oder Schreiben einer Zeichnung. Der Text entsteht in der aktuellen
/// Sprache ([`planora_i18n::current`]).
#[derive(Debug, thiserror::Error)]
#[error("{}", self.text())]
pub enum DrawError {
    NoBodies,
    MeshBodiesOnly,
    AmbiguousVisibility(String),
    /// Eine Arbeitsgrenze ist überschritten; die Zahl kann Striche, Teilstücke, Paartests,
    /// Sichtprüfungen oder Umrisspunkte zählen.
    TooComplex(u64),
    SectionMisses,
    SectionFailed(String),
    NonFinite,
    Cancelled,
    Io(#[from] std::io::Error),
    InvalidBody(String),
    Unsupported(String),
    /// Die Ansicht scheitert aus dem inneren Grund, und ein Körper trägt ein modelliertes Gewinde.
    ModeledThread(Box<DrawError>),
}

impl DrawError {
    /// Ließ sich nicht entscheiden, was verdeckt ist?
    pub(crate) fn is_ambiguous(&self) -> bool {
        match self {
            DrawError::AmbiguousVisibility(_) => true,
            DrawError::ModeledThread(why) => why.is_ambiguous(),
            _ => false,
        }
    }

    /// Nennt das modellierte Gewinde, wenn `bodies` eines haben: Seine Flanken sind so gut wie immer
    /// der Grund, und ohne „Modelliert“ geht die Ansicht.
    pub(crate) fn for_view(self, bodies: &[DrawBody]) -> DrawError {
        let by_shape = matches!(
            self,
            DrawError::AmbiguousVisibility(_)
                | DrawError::TooComplex(_)
                | DrawError::Unsupported(_)
        );
        let has_flank = || {
            bodies
                .iter()
                .flat_map(|b| b.solid.faces.iter())
                .any(|(_, f)| is_thread_flank(&f.surface, f.tag.as_ref()))
        };
        if by_shape && has_flank() {
            DrawError::ModeledThread(Box::new(self))
        } else {
            self
        }
    }

    /// Die Meldung in der aktuellen Sprache.
    fn text(&self) -> String {
        match self {
            DrawError::NoBodies => tr!("drawing-no-bodies"),
            DrawError::MeshBodiesOnly => tr!("drawing-mesh-bodies-only"),
            DrawError::AmbiguousVisibility(what) => {
                tr!("drawing-err-ambiguous", what = what.as_str())
            }
            DrawError::TooComplex(n) => tr!("drawing-err-too-complex", n = n.to_string()),
            DrawError::SectionMisses => tr!("drawing-err-section-misses"),
            DrawError::SectionFailed(what) => {
                tr!("drawing-err-section-failed", what = what.as_str())
            }
            DrawError::NonFinite => tr!("drawing-err-non-finite"),
            DrawError::Cancelled => tr!("drawing-err-cancelled"),
            DrawError::Io(e) => io_text(e),
            DrawError::InvalidBody(detail) => {
                tr!("drawing-err-invalid-body", detail = detail.as_str())
            }
            DrawError::Unsupported(detail) => {
                tr!("drawing-err-unsupported", detail = detail.as_str())
            }
            DrawError::ModeledThread(_) => tr!("drawing-err-modeled-thread"),
        }
    }
}

/// Meldung zu einem Schreibfehler; Windows-Fehler 32/33 (Datei gesperrt) bekommen einen Hinweis.
fn io_text(e: &std::io::Error) -> String {
    let mut t = tr!("drawing-err-io", msg = e.to_string());
    if matches!(e.raw_os_error(), Some(32 | 33)) {
        t.push(' ');
        t.push_str(&tr!("drawing-err-io-locked"));
    }
    t
}

impl From<ExchangeError> for DrawError {
    fn from(e: ExchangeError) -> Self {
        match e {
            ExchangeError::Cancelled => DrawError::Cancelled,
            other => DrawError::Unsupported(other.to_string()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use planora_kernel::thread_form::{ThreadCut, ThreadForm, insert_thread};
    use planora_kernel::{AnalyticKernel, Face, Kernel, Surface};
    use planora_math::{PI, Tolerance};

    #[test]
    fn messages_name_what_helps_and_stay_neutral() {
        assert_eq!(
            DrawError::AmbiguousVisibility("Kante 3".into()).to_string(),
            "Bei „Kante 3“ lässt sich nicht sicher sagen, ob die Linie verdeckt ist. Ein anderer Maßstab hilft nicht; eine andere Ansicht kann gehen."
        );
        assert_eq!(
            DrawError::TooComplex(123).to_string(),
            "Der Körper ist für diese Ansicht zu aufwendig (123 Arbeitsschritte)."
        );
        assert_eq!(
            DrawError::SectionMisses.to_string(),
            "Die Schnittebene trifft den Körper nicht."
        );
        assert_eq!(
            DrawError::SectionFailed("Körper 2".into()).to_string(),
            "Bei „Körper 2“ lässt sich der Schnitt nicht berechnen."
        );
    }

    /// Nur Körper mit modelliertem Gewinde bekommen den Rat, „Modelliert“ auszuschalten, und nur bei
    /// Fehlern, an denen die Form schuld ist.
    #[test]
    fn a_modeled_thread_is_named_with_the_way_out() {
        let plain = AnalyticKernel::default().make_cylinder(4.925, 3.0).unwrap();
        let form = ThreadForm {
            crest: 4.925,
            root: 4.0705,
            flank: 4.464,
            pitch: 1.5,
            half_angle: PI / 6.0,
            right_handed: true,
        };
        let round = |f: &Face| matches!(f.surface, Surface::Cylinder { .. });
        let wall = plain.faces.iter().find(|(_, f)| round(f)).unwrap().0;
        let cut = ThreadCut {
            form,
            start: 0.0,
            end: 3.0,
        };
        let threaded = insert_thread(&plain, wall, &cut, &Tolerance::default(), None).unwrap();
        let body = |solid| DrawBody {
            name: "Bolzen".into(),
            solid,
        };
        let e = DrawError::TooComplex(1).for_view(&[body(&plain), body(&threaded)]);
        assert!(
            matches!(&e, DrawError::ModeledThread(why) if matches!(**why, DrawError::TooComplex(1)))
        );
        assert!(e.to_string().contains("„Modelliert“ ausschalten"), "{e}");
        let e = DrawError::AmbiguousVisibility("Kante 3".into()).for_view(&[body(&threaded)]);
        assert!(e.is_ambiguous(), "{e:?}");
        let e = DrawError::TooComplex(1).for_view(&[body(&plain)]);
        assert!(matches!(e, DrawError::TooComplex(1)), "{e:?}");
        let e = DrawError::Cancelled.for_view(&[body(&threaded)]);
        assert!(matches!(e, DrawError::Cancelled), "{e:?}");
    }
}
