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

    /// Nennt das modellierte Gewinde, wenn es nach `blame` der Grund ist: Ohne „Modelliert“ geht die
    /// Ansicht dann.
    pub(crate) fn for_view(self, bodies: &[DrawBody], blame: &Blame) -> DrawError {
        let by_shape = matches!(
            self,
            DrawError::AmbiguousVisibility(_)
                | DrawError::TooComplex(_)
                | DrawError::Unsupported(_)
        );
        let has_flank = |i: usize| {
            let mut faces = bodies[i].solid.faces.iter();
            faces.any(|(_, f)| is_thread_flank(&f.surface, f.tag.as_ref()))
        };
        if by_shape && blame.falls_on(bodies.len(), has_flank) {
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

/// Welche Körper einer Ansicht am Fehler schuld sind (Nummern in der Liste der Körper). Die Rechnung
/// trägt es vor jeder Stufe ein, die scheitern kann.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) enum Blame {
    /// Nicht bekannt: Es kann jeder sein.
    #[default]
    Anyone,
    /// Einer von diesen.
    OneOf(Vec<usize>),
    /// Aufwand je Körper: Schuld hat, wer den größten Teil davon macht.
    Work(Vec<u64>),
}

impl Blame {
    /// Der Aufwand je Körper, gezählt an den Körpernummern `of`.
    pub(crate) fn count(bodies: usize, of: impl Iterator<Item = usize>) -> Blame {
        let mut work = vec![0; bodies];
        of.for_each(|b| work[b] += 1);
        Blame::Work(work)
    }

    /// Sind die Körper mit `marked` schuld? Beim Aufwand müssen sie zusammen mindestens die Hälfte
    /// machen.
    fn falls_on(&self, bodies: usize, marked: impl Fn(usize) -> bool) -> bool {
        match self {
            Blame::Anyone => (0..bodies).any(marked),
            Blame::OneOf(list) => list.iter().any(|b| marked(*b)),
            Blame::Work(work) => {
                let all: u64 = work.iter().sum();
                let share: u64 = (0..work.len())
                    .filter(|b| work[*b] > 0 && marked(*b))
                    .map(|b| work[b])
                    .sum();
                share > 0 && share >= all - share
            }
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

    /// Ein kurzer Bolzen, glatt und mit modelliertem Gewinde M10.
    fn bolt() -> (planora_kernel::Solid, planora_kernel::Solid) {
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
        (plain, threaded)
    }

    /// Nur Körper mit modelliertem Gewinde bekommen den Rat, „Modelliert“ auszuschalten, und nur bei
    /// Fehlern, an denen die Form schuld ist.
    #[test]
    fn a_modeled_thread_is_named_with_the_way_out() {
        let (plain, threaded) = bolt();
        let body = |solid| DrawBody {
            name: "Bolzen".into(),
            solid,
        };
        let any = Blame::Anyone;
        let e = DrawError::TooComplex(1).for_view(&[body(&plain), body(&threaded)], &any);
        assert!(
            matches!(&e, DrawError::ModeledThread(why) if matches!(**why, DrawError::TooComplex(1)))
        );
        assert!(e.to_string().contains("„Modelliert“ ausschalten"), "{e}");
        let e = DrawError::AmbiguousVisibility("Kante 3".into()).for_view(&[body(&threaded)], &any);
        assert!(e.is_ambiguous(), "{e:?}");
        let e = DrawError::TooComplex(1).for_view(&[body(&plain)], &any);
        assert!(matches!(e, DrawError::TooComplex(1)), "{e:?}");
        let e = DrawError::Cancelled.for_view(&[body(&threaded)], &any);
        assert!(matches!(e, DrawError::Cancelled), "{e:?}");
    }

    /// T-A2: Machen andere Körper die Ansicht zu aufwendig, nennt die Meldung nicht „Modelliert“,
    /// obwohl auch ein Gewinde dabei ist.
    #[test]
    fn a_view_too_complex_because_of_other_bodies_does_not_name_the_thread() {
        let (_, threaded) = bolt();
        let block = AnalyticKernel::default()
            .make_box(planora_math::DVec3::ONE)
            .unwrap();
        let view = |blocks: usize, bolts: usize| {
            let body = |solid| DrawBody {
                name: "Körper".into(),
                solid,
            };
            let mut bodies: Vec<_> = (0..blocks).map(|_| body(&block)).collect();
            bodies.extend((0..bolts).map(|_| body(&threaded)));
            crate::compute_view(&bodies, crate::ViewKind::Front, &Default::default()).unwrap_err()
        };
        // 3000 Quader haben 24 000 Kanten im Bild, mehr als `MAX_STROKES`.
        let e = view(3000, 1);
        assert!(matches!(e, DrawError::TooComplex(_)), "{e:?}");
        // Andersherum bleibt der Rat.
        let e = view(1, 3000);
        assert!(matches!(e, DrawError::ModeledThread(_)), "{e:?}");
    }

    /// Bei einer unklaren Sichtbarkeit zählt nur, wer an der Stelle liegt; beim Aufwand der größte
    /// Teil.
    #[test]
    fn the_thread_is_named_only_when_the_blame_falls_on_it() {
        let (plain, threaded) = bolt();
        let body = |solid| DrawBody {
            name: "Bolzen".into(),
            solid,
        };
        let bodies = [body(&plain), body(&threaded)];
        let named = |blame: Blame| {
            let e = DrawError::AmbiguousVisibility("Kante 3".into()).for_view(&bodies, &blame);
            assert!(e.is_ambiguous(), "{e:?}");
            matches!(e, DrawError::ModeledThread(_))
        };
        assert!(!named(Blame::OneOf(vec![0])));
        assert!(named(Blame::OneOf(vec![0, 1])));
        assert!(!named(Blame::Work(vec![60, 40])));
        assert!(named(Blame::Work(vec![40, 60])));
        assert!(!named(Blame::Work(vec![0, 0])));
    }
}
