//! Werkzeugkörper der Extrusion wie in Fusion (TP 5a, Spec §4.3 bis §4.5): Start, Richtung,
//! Abstand und Konuswinkel je Seite. Das Ergebnis sind die Werkzeugkörper als neue Körper (eine
//! je Profilgruppe); Operation und beteiligte Körper kommen später.

use crate::compute::{
    BaseRef, boolean_error, checked, input_sketch, resolve_base_frame, selected_profiles,
};
use crate::error::FeatureError;
use crate::extrude_options::{Extent, ExtrudeDirection2, ExtrudeOptions, ExtrudeStart};
use crate::model::{BodyRef, FeatureId, FeatureKind};
use crate::planes::PlaneBase;
use planora_i18n::tr;
use planora_kernel::{AnalyticKernel, BoolOp, Kernel, Profile, Solid};
use planora_math::Frame;
use planora_sketch::model::Sketch;

/// Eine Hälfte des Werkzeugs: von der Profilebene aus in Richtung `dir` (+1: entlang der
/// Normalen, −1: dagegen) um `dist` (> 0), mit Konuswinkel `taper` (positiv: der Querschnitt
/// wächst in Richtung der Hälfte).
struct Arm {
    dir: f64,
    dist: f64,
    taper: f64,
    /// Seite 2: Wände heißen „…, unten“.
    second: bool,
}

/// Rahmen des Profils nach dem Start: Profilebene, Versatz oder Ebene eines Objekts. Eine Ebene,
/// die nicht parallel zur Skizzenebene liegt, ist eine benannte Ablehnung; sonst wandert das
/// Profil entlang der Normalen in diese Ebene.
pub(crate) fn profile_frame(
    doc: &crate::model::Document,
    sk: &Sketch,
    start: &ExtrudeStart,
    visible: &[BodyRef],
) -> Result<Frame, FeatureError> {
    let mut f = *sk.frame();
    match start {
        ExtrudeStart::ProfilePlane => {}
        ExtrudeStart::Offset(d) => f.origin += f.z * *d,
        ExtrudeStart::Object(base) => {
            let solids: Vec<&Solid> = visible.iter().filter_map(|r| doc.body(*r)).collect();
            let b = match base {
                PlaneBase::Standard(p) => BaseRef::Standard(*p),
                PlaneBase::Face(r) => BaseRef::Face(r),
                PlaneBase::Plane(id) => BaseRef::Plane(*id),
            };
            let (pf, _) = resolve_base_frame(doc, b, &solids, || tr!("feature-face-not-flat"))?;
            if pf.z.cross(f.z).length() > 1e-6 {
                return Err(FeatureError::InvalidInput(tr!(
                    "extrude-start-not-parallel"
                )));
            }
            f.origin += f.z * (pf.origin - f.origin).dot(f.z);
        }
    }
    Ok(f)
}

fn kernel_err(e: impl std::fmt::Display) -> FeatureError {
    FeatureError::Kernel(e.to_string())
}

/// Baut eine Hälfte.
fn build_arm(
    kernel: &AnalyticKernel,
    profile: &Profile,
    frame: &Frame,
    a: &Arm,
) -> Result<Solid, FeatureError> {
    let walls_down = |s: &mut Solid| {
        // Seite 2: Deckel heißt Boden, Wände und Löcher „…, unten“ (wie im Konus-Zweig).
        planora_compound::rename_roles(s, |r| match r {
            "Deckel" => "Boden".into(),
            r if r.starts_with("Wand ") || r.starts_with("Loch ") => format!("{r}, unten"),
            other => other.into(),
        });
    };
    if a.dir > 0.0 {
        let mut s = if a.taper == 0.0 {
            kernel.extrude(profile, frame, a.dist)
        } else {
            kernel.extrude_tapered(profile, frame, a.dist, a.taper)
        }
        .map_err(kernel_err)?;
        if a.second {
            walls_down(&mut s);
        }
        return Ok(s);
    }
    if a.taper == 0.0 {
        // Rahmen um den Abstand zurückgesetzt: Deckel in der Profilebene, Boden am Ende.
        let mut f = *frame;
        f.origin -= frame.z * a.dist;
        let mut s = kernel.extrude(profile, &f, a.dist).map_err(kernel_err)?;
        if a.second {
            walls_down(&mut s);
        }
        return Ok(s);
    }
    // Mit Konus: nach oben bauen und an der Profilebene spiegeln (wie im Plug-in-Bau).
    let up = kernel
        .extrude_tapered(profile, frame, a.dist, a.taper)
        .map_err(kernel_err)?;
    let mut s = planora_compound::mirror(kernel, &up, frame).map_err(kernel_err)?;
    if a.second {
        planora_compound::rename_roles(&mut s, |r| match r {
            "Deckel" => "Boden".into(),
            r if r.starts_with("Wand ") || r.starts_with("Loch ") => format!("{r}, unten"),
            other => other.into(),
        });
    } else {
        planora_compound::rename_roles(&mut s, |r| match r {
            "Deckel" => "Boden".into(),
            "Boden" => "Deckel".into(),
            other => other.into(),
        });
    }
    Ok(s)
}

/// Die Hälften der Richtung; Grenztypen, die noch nicht gerechnet werden, sind abgelehnt.
fn arms(height: f64, taper: f64, options: &ExtrudeOptions) -> Result<Vec<Arm>, FeatureError> {
    let not_ready = || FeatureError::InvalidInput(tr!("extrude-extent-not-ready"));
    if options.extent != Extent::Distance {
        return Err(not_ready());
    }
    let s1 = if height < 0.0 { -1.0 } else { 1.0 };
    Ok(match &options.direction {
        ExtrudeDirection2::OneSide => vec![Arm {
            dir: s1,
            dist: height.abs(),
            taper,
            second: false,
        }],
        ExtrudeDirection2::Symmetric { full_length } => {
            let half = if *full_length {
                height.abs() / 2.0
            } else {
                height.abs()
            };
            vec![
                Arm {
                    dir: 1.0,
                    dist: half,
                    taper,
                    second: false,
                },
                Arm {
                    dir: -1.0,
                    dist: half,
                    taper,
                    second: true,
                },
            ]
        }
        ExtrudeDirection2::TwoSides(s2) => {
            if s2.extent != Extent::Distance {
                return Err(not_ready());
            }
            let d2 = if s2.distance < 0.0 { -1.0 } else { 1.0 };
            vec![
                Arm {
                    dir: s1,
                    dist: height.abs(),
                    taper,
                    second: false,
                },
                Arm {
                    dir: -s1 * d2,
                    dist: s2.distance.abs(),
                    taper: s2.taper,
                    second: true,
                },
            ]
        }
    })
}

/// Werkzeugkörper der Extrusion `kind`: ein Körper je Profilgruppe, Flächen mit der Herkunft
/// `id`. Ohne Konus und mit entgegengesetzten Hälften ein einziger Körper über die Gesamtlänge
/// (keine Vereinigung); sonst werden die Hälften an der Profilebene vereinigt.
pub(crate) fn tools(
    doc: &crate::model::Document,
    kernel: &AnalyticKernel,
    id: FeatureId,
    kind: &FeatureKind,
    visible: &[BodyRef],
) -> Result<Vec<Solid>, FeatureError> {
    let FeatureKind::Extrude {
        sketch,
        profiles,
        height,
        taper,
        options,
    } = kind
    else {
        // `compute_unchecked` ruft `tools` nur für `FeatureKind::Extrude` auf.
        unreachable!("extrude_build::tools nur für Extrusionen");
    };
    let default = ExtrudeOptions::default();
    let options = options.as_deref().unwrap_or(&default);
    if options.thin.is_some() {
        return Err(FeatureError::InvalidInput(tr!("extrude-thin-not-ready")));
    }
    if matches!(
        profiles,
        crate::model::ProfileSel::Faces(_) | crate::model::ProfileSel::Curves(_)
    ) {
        return Err(FeatureError::InvalidInput(tr!(
            "extrude-profile-kind-not-ready"
        )));
    }
    let arms = arms(*height, *taper, options)?;
    let sk = input_sketch(doc, *sketch)?;
    let frame = profile_frame(doc, sk, &options.start, visible)?;
    let opposite =
        arms.len() == 2 && arms[0].dir != arms[1].dir && arms.iter().all(|a| a.taper == 0.0);
    let mut out = Vec::new();
    for p in selected_profiles(sk, profiles)? {
        let solid = if arms.len() == 1 {
            build_arm(kernel, &p, &frame, &arms[0])?
        } else if opposite {
            // Beide Hälften gerade und gegenläufig: ein Körper über die Gesamtlänge.
            let (up, down) = if arms[0].dir > 0.0 {
                (&arms[0], &arms[1])
            } else {
                (&arms[1], &arms[0])
            };
            let mut f = frame;
            f.origin -= frame.z * down.dist;
            kernel
                .extrude(&p, &f, up.dist + down.dist)
                .map_err(kernel_err)?
        } else {
            let a = build_arm(kernel, &p, &frame, &arms[0])?;
            let b = build_arm(kernel, &p, &frame, &arms[1])?;
            kernel
                .boolean(&a, &b, BoolOp::Union)
                .map_err(|e| boolean_error(&a, &b, &e))?
        };
        out.push(checked(doc, solid, id.0)?);
    }
    Ok(out)
}
