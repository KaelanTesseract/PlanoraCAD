//! Werkzeugkörper der Extrusion wie in Fusion (TP 5a, Spec §4.1 bis §4.5): Profile aus der
//! Skizze, aus ebenen Körperflächen oder als dünne Wand aus Skizzenkurven; Start, Richtung,
//! Abstand und Konuswinkel je Seite. Das Ergebnis sind die Werkzeugkörper als neue Körper (eine
//! je Profilgruppe); Operation und beteiligte Körper kommen später.

use crate::combine::Hull;
use crate::compute::{
    BaseRef, boolean_error, checked, input_sketch, resolve_base_frame, selected_profiles,
};
use crate::error::FeatureError;
use crate::extent::{SideLength, side_length, travel_sign};
use crate::extrude_options::{Extent, ExtrudeDirection2, ExtrudeOptions, ExtrudeStart, Thin};
use crate::extrude_thin::{ChainKind, chain_kinds, thin_profiles, thin_profiles_from_loops};
use crate::model::{BodyRef, FeatureId, FeatureKind, ProfileSel};
use crate::planes::PlaneBase;
use crate::refs::{FaceRef, resolve_face};
use planora_i18n::tr;
use planora_kernel::{
    AnalyticKernel, BoolOp, Kernel, KernelError, Profile, ProfileLoop, Segment, Solid,
    planar_face_profile,
};
use planora_math::{DVec2, Frame};

/// Eine Hälfte des Werkzeugs: von der Profilebene aus in Richtung `dir` (+1: entlang der
/// Normalen, −1: dagegen) um `dist` (> 0), mit Konuswinkel `taper` (positiv: der Querschnitt
/// wächst in Richtung der Hälfte).
struct Arm {
    dir: f64,
    dist: f64,
    taper: f64,
    /// Seite 2: Wände heißen „…, unten“.
    second: bool,
    /// Schräges Ziel: das Werkzeug wird an dieser Ebene abgeschnitten (Normale vom Profil weg).
    clip: Option<Frame>,
    /// Dünne Extrusion: Ein Rohr (Profil mit Loch) neigt sich mit Konus als Ganzes.
    thin: bool,
}

/// Rahmen des Profils nach dem Start: Profilebene `base`, Versatz oder Ebene eines Objekts. Eine
/// parallele Ebene: Das Profil wandert entlang der Normalen in sie. Eine schräge Ebene (wie
/// Fusion, Handtest D6): Der Rahmen bleibt, die Ebene kommt als zweiter Wert zurück; jeder Punkt
/// des Profils startet dann auf ihr ([`slanted_start`]). Eine Ebene längs der Normalen ist eine
/// benannte Ablehnung.
pub(crate) fn profile_frame(
    doc: &crate::model::Document,
    base: Frame,
    start: &ExtrudeStart,
    visible: &[BodyRef],
) -> Result<(Frame, Option<Frame>), FeatureError> {
    let mut f = base;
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
                if pf.z.dot(f.z).abs() < 1e-3 {
                    return Err(FeatureError::InvalidInput(tr!(
                        "extrude-start-not-parallel"
                    )));
                }
                return Ok((f, Some(pf)));
            }
            f.origin += f.z * (pf.origin - f.origin).dot(f.z);
        }
    }
    Ok((f, None))
}

/// Werkzeug mit schräger Startebene `start` (Handtest D6, wie Fusion): Jeder Punkt des Profils
/// wird entlang der Normalen auf die Ebene gelegt; das Werkzeug reicht von dort um die Strecke
/// `[t_lo, t_hi]` entlang der Normalen (Volumen wie das gerade Prisma). Gebaut als Prisma über
/// die ganze Höhe, an den beiden verschobenen Ebenen abgeschnitten.
fn slanted_start(
    kernel: &AnalyticKernel,
    profile: &Profile,
    frame: &Frame,
    start: &Frame,
    (t_lo, t_hi): (f64, f64),
) -> Result<Solid, FeatureError> {
    let z = frame.z;
    let k = z.dot(start.z);
    // Höhe der Startebene über dem Profilpunkt `q` entlang der Normalen.
    let height = |q: DVec2| (start.origin - frame.point_2d(q)).dot(start.z) / k;
    let hs: Vec<f64> = profile.outer.sample(64).into_iter().map(height).collect();
    let h_lo = hs.iter().copied().fold(f64::INFINITY, f64::min);
    let h_hi = hs.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let mut f = *frame;
    f.origin += z * (h_lo + t_lo - MARGIN_SLANT);
    let len = (h_hi - h_lo) + (t_hi - t_lo) + 2.0 * MARGIN_SLANT;
    let prism = kernel.extrude(profile, &f, len).map_err(kernel_err)?;
    // Normale der Schnittebene vom Werkzeug weg: unten gegen, oben mit der Richtung.
    let up = if k > 0.0 { start.z } else { -start.z };
    let lower = Frame::from_origin_normal(start.origin + z * t_lo, -up);
    let upper = Frame::from_origin_normal(start.origin + z * t_hi, up);
    let s = clip_at(kernel, prism, &lower, "Boden")?;
    clip_at(kernel, s, &upper, "Deckel")
}

/// Zuschlag über die Schnittebenen hinaus beim schrägen Start (mm).
const MARGIN_SLANT: f64 = 1.0;

fn kernel_err(e: impl std::fmt::Display) -> FeatureError {
    FeatureError::Kernel(e.to_string())
}

/// Ebene Körperflächen als Profile, alle im Rahmen der ersten Fläche (Normale aus dem Körper
/// heraus: positiver Abstand geht nach außen). Eine Fläche, die es nicht mehr gibt (Körper
/// verschwunden oder verbraucht), ist ein Fehler am Feature ([`FeatureError::FaceNotFound`]),
/// keine Warnung (Spec §6.1). Flächen, die nicht in derselben Ebene mit derselben Außennormale
/// liegen, sind eine benannte Ablehnung. Jede Fläche ergibt einen eigenen Körper.
fn face_profiles(
    doc: &crate::model::Document,
    faces: &[FaceRef],
    visible: &[BodyRef],
) -> Result<(Frame, Vec<Profile>), FeatureError> {
    let solids: Vec<&Solid> = visible.iter().filter_map(|r| doc.body(*r)).collect();
    let tol = &doc.kernel.tolerance;
    let mut base: Option<Frame> = None;
    let mut out = Vec::with_capacity(faces.len());
    for r in faces {
        let found = resolve_face(&solids, r, tol)?;
        let (p, f) =
            planar_face_profile(solids[found.body], found.face, tol).map_err(|e| match e {
                KernelError::FaceNotPlanar => {
                    FeatureError::InvalidInput(tr!("extrude-face-not-planar"))
                }
                e => kernel_err(e),
            })?;
        let Some(b) = base else {
            base = Some(f);
            out.push(p);
            continue;
        };
        let same_plane =
            f.z.dot(b.z) >= 1.0 - 1e-9 && (f.origin - b.origin).dot(b.z).abs() <= tol.linear;
        if !same_plane {
            return Err(FeatureError::InvalidInput(tr!(
                "extrude-profiles-not-coplanar"
            )));
        }
        out.push(transfer_profile(&p, &f, &b)?);
    }
    let base = base.ok_or_else(|| FeatureError::InvalidInput(tr!("feature-profile-lost")))?;
    Ok((base, out))
}

/// Profil `p` aus dem Rahmen `from` in den Rahmen `to` derselben Ebene (gleiche Normale).
fn transfer_profile(p: &Profile, from: &Frame, to: &Frame) -> Result<Profile, FeatureError> {
    let map = |q: DVec2| {
        let l = to.to_local(from.point_2d(q));
        DVec2::new(l.x, l.y)
    };
    let lp = |l: &ProfileLoop| -> Result<ProfileLoop, FeatureError> {
        let segments = l
            .segments
            .iter()
            .map(|s| {
                Ok(match s {
                    Segment::Line { to } => Segment::Line { to: map(*to) },
                    Segment::Arc { center, sweep } => Segment::Arc {
                        center: map(*center),
                        sweep: *sweep,
                    },
                    Segment::Nurbs { curve } => Segment::Nurbs {
                        curve: std::sync::Arc::new(
                            curve
                                .transformed(|q| map(DVec2::new(q.x, q.y)).extend(0.0))
                                .map_err(kernel_err)?,
                        ),
                    },
                })
            })
            .collect::<Result<Vec<_>, FeatureError>>()?;
        Ok(ProfileLoop {
            start: map(l.start),
            segments,
        })
    };
    Ok(Profile {
        outer: lp(&p.outer)?,
        holes: p.holes.iter().map(lp).collect::<Result<_, _>>()?,
    })
}

/// Baut eine Hälfte; mit Schnittebene wird sie dort abgeschnitten.
fn build_arm(
    kernel: &AnalyticKernel,
    profile: &Profile,
    frame: &Frame,
    a: &Arm,
) -> Result<Solid, FeatureError> {
    let s = if a.thin && a.taper != 0.0 && !profile.holes.is_empty() {
        thin_tapered(kernel, profile, frame, a)?
    } else {
        build_straight(kernel, profile, frame, a)?
    };
    match &a.clip {
        None => Ok(s),
        Some(plane) => clip_at(kernel, s, plane, end_role(a)),
    }
}

/// Dünnes Rohr mit Konus (Handtest F1, wie Fusion): Außen- und Lochschleife verjüngen sich mit
/// demselben Winkel in dieselbe Richtung, die Wand neigt sich als Ganzes und behält ihre Stärke
/// quer zur Richtung. Gebaut als Außenkörper minus je Loch ein eigener Körper mit demselben Konus;
/// abgelehnt wird nur, wenn eine Schleife selbst zusammenfällt (wie beim Volumenkörper).
fn thin_tapered(
    kernel: &AnalyticKernel,
    profile: &Profile,
    frame: &Frame,
    a: &Arm,
) -> Result<Solid, FeatureError> {
    let outer = Profile {
        outer: profile.outer.clone(),
        holes: vec![],
    };
    let mut s = build_straight(kernel, &outer, frame, a)?;
    for (j, h) in profile.holes.iter().enumerate() {
        let hole = Profile {
            outer: h.try_reversed().map_err(kernel_err)?,
            holes: vec![],
        };
        let mut hs = build_straight(kernel, &hole, frame, a)?;
        // Die Wände des Lochkörpers werden die Lochwände des Rohrs (Rollen wie beim Kernel).
        planora_compound::rename_roles(&mut hs, |r| format!("Loch {}, {r}", j + 1));
        s = kernel
            .boolean(&s, &hs, BoolOp::Difference)
            .map_err(|e| boolean_error(&s, &hs, &e))?;
    }
    Ok(s)
}

/// Wand einer offenen Linie `(p, q)` mit Konus (Handtest F1, wie Fusion gemessen): Der
/// Querschnitt ist das Rechteck aus Wandlänge (Abstand / cos Konus) und Stärke (`w0..w1` quer,
/// positiv links), um den Konuswinkel gegen die Senkrechte gedreht (positiv zur rechten Seite,
/// Seite 2); Boden und Deckel stehen senkrecht zur Wand. Entlang der Linie extrudiert.
fn open_line_wall(
    kernel: &AnalyticKernel,
    (p, q): (DVec2, DVec2),
    (w0, w1): (f64, f64),
    frame: &Frame,
    a: &Arm,
) -> Result<Solid, FeatureError> {
    let (sin, cos) = a.taper.to_radians().sin_cos();
    let along = q - p;
    let len = along.length();
    let e = along / len;
    let left = DVec2::new(-e.y, e.x);
    // Querschnitt: x quer (links), y in Extrusionsrichtung der Hälfte.
    let d = DVec2::new(-sin, a.dir * cos);
    let n = DVec2::new(cos, a.dir * sin);
    let lw = a.dist / cos;
    let at = |w: f64, l: f64| n * w + d * l;
    let mut pts = vec![at(w0, 0.0), at(w1, 0.0), at(w1, lw), at(w0, lw)];
    // Rollen je Kante (Kante i von Punkt i zu i + 1): Fuß, Wand bei w1, Ende, Wand bei w0.
    let foot = if end_role(a) == "Deckel" {
        "Boden"
    } else {
        "Deckel"
    };
    let mut roles = [foot, "Wand 1", end_role(a), "Wand 2"];
    let area: f64 = (0..4).map(|i| pts[i].perp_dot(pts[(i + 1) % 4])).sum();
    if area < 0.0 {
        pts.reverse();
        roles = [end_role(a), "Wand 1", foot, "Wand 2"];
    }
    let lp = ProfileLoop::polygon(&pts).map_err(kernel_err)?;
    let cs = Frame {
        origin: frame.point_2d(p),
        x: frame.x * left.x + frame.y * left.y,
        y: frame.z,
        z: frame.x * e.x + frame.y * e.y,
    };
    let mut s = kernel
        .extrude(
            &Profile {
                outer: lp,
                holes: vec![],
            },
            &cs,
            len,
        )
        .map_err(kernel_err)?;
    planora_compound::rename_roles(&mut s, |r| match r {
        "Boden" => "Anfang".into(),
        "Deckel" => "Ende".into(),
        r => match r
            .strip_prefix("Wand ")
            .and_then(|k| k.parse::<usize>().ok())
        {
            Some(k) if (1..=4).contains(&k) => roles[k - 1].into(),
            _ => r.into(),
        },
    });
    Ok(s)
}

/// Rolle der Endfläche einer Hälfte (wie `build_straight` sie vergibt): Seite 1 nach oben
/// „Deckel“, sonst „Boden“.
fn end_role(a: &Arm) -> &'static str {
    if a.dir > 0.0 && !a.second {
        "Deckel"
    } else {
        "Boden"
    }
}

/// Schneidet `s` an der Ebene `plane` ab (Normale vom Profil weg): Schnittmenge mit einem
/// Quader (Kante 4 × Hüllendiagonale), dessen Boden in der Ebene liegt. Die Fläche in der Ebene
/// heißt danach `role`; die übrigen Quaderflächen liegen weit außerhalb des Werkzeugs.
fn clip_at(
    kernel: &AnalyticKernel,
    s: Solid,
    plane: &Frame,
    role: &str,
) -> Result<Solid, FeatureError> {
    let (lo, hi) = crate::plane_rect::solid_bounds(&s)
        .ok_or_else(|| FeatureError::InvalidInput(tr!("extrude-target-unsupported")))?;
    let edge = 4.0 * (hi - lo).length();
    let center = (lo + hi) * 0.5;
    let foot = center - plane.z * (center - plane.origin).dot(plane.z);
    let bf = Frame::from_origin_normal(foot, -plane.z);
    let half = edge / 2.0;
    let rect = Profile {
        outer: planora_kernel::ProfileLoop::rectangle(
            planora_math::DVec2::splat(-half),
            planora_math::DVec2::splat(half),
        ),
        holes: vec![],
    };
    let mut cutter = kernel.extrude(&rect, &bf, edge).map_err(kernel_err)?;
    planora_compound::rename_roles(&mut cutter, |r| match r {
        "Boden" => role.into(),
        other => format!("Zielquader {other}"),
    });
    kernel
        .boolean(&s, &cutter, BoolOp::Intersection)
        .map_err(|e| boolean_error(&s, &cutter, &e))
}

/// Baut eine Hälfte über die volle Länge `a.dist`.
fn build_straight(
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

/// Eine Seite als Hälfte: Richtung und Länge aus dem Grenztyp (Abstand, Auf Objekt, Alle).
#[allow(clippy::too_many_arguments)]
fn side_arm(
    doc: &crate::model::Document,
    frame: &Frame,
    extent: &Extent,
    distance: f64,
    taper: f64,
    second: bool,
    visible: &[BodyRef],
    profiles: &[Profile],
) -> Result<Arm, FeatureError> {
    let (turn, length) = side_length(doc, frame, extent, distance, visible, profiles, taper)?;
    let dir = travel_sign(extent, distance) * turn;
    let (dist, clip) = match length {
        SideLength::Exact(l) => (l, None),
        SideLength::ClipToPlane { length, plane } => (length, Some(plane)),
    };
    Ok(Arm {
        dir,
        dist,
        taper,
        second,
        clip,
        thin: false,
    })
}

/// Die Hälften der Richtung (Symmetrisch nur mit Abstand).
fn arms(
    doc: &crate::model::Document,
    frame: &Frame,
    height: f64,
    taper: f64,
    options: &ExtrudeOptions,
    visible: &[BodyRef],
    profiles: &[Profile],
) -> Result<Vec<Arm>, FeatureError> {
    let first = |second| {
        side_arm(
            doc,
            frame,
            &options.extent,
            height,
            taper,
            second,
            visible,
            profiles,
        )
    };
    Ok(match &options.direction {
        ExtrudeDirection2::OneSide => vec![first(false)?],
        ExtrudeDirection2::Symmetric { full_length } if options.extent == Extent::Distance => {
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
                    clip: None,
                    thin: false,
                },
                Arm {
                    dir: -1.0,
                    dist: half,
                    taper,
                    second: true,
                    clip: None,
                    thin: false,
                },
            ]
        }
        // Symmetrisch gibt es nur mit Abstand (wie Fusion; das Modell lässt anderes nicht zu).
        ExtrudeDirection2::Symmetric { .. } => return Err(symmetric_needs_distance()),
        ExtrudeDirection2::TwoSides(s2) => {
            // Wie Fusion: Seite 2 läuft immer gegen die Profilnormale (Strecke 0..d2 entlang
            // −n), ein negativer Abstand dreht sie nach +n, unabhängig vom Vorzeichen der
            // Seite 1. Zeigen beide Seiten in dieselbe Richtung, fällt ihre Überlappung weg
            // (`tools`).
            let b = if s2.extent == Extent::Distance {
                let d2 = if s2.distance < 0.0 { -1.0 } else { 1.0 };
                Arm {
                    dir: -d2,
                    dist: s2.distance.abs(),
                    taper: s2.taper,
                    second: true,
                    clip: None,
                    thin: false,
                }
            } else {
                side_arm(
                    doc, frame, &s2.extent, -1.0, s2.taper, true, visible, profiles,
                )?
            };
            vec![first(false)?, b]
        }
    })
}

/// Werkzeugkörper der Extrusion `kind`: ein Körper je Profilgruppe, sich berührende Werkzeuge
/// danach zu einem vereinigt ([`merge_touching`]), Flächen mit der Herkunft `id`. Ohne Konus und mit entgegengesetzten Hälften ein einziger Körper über die Gesamtlänge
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
        unreachable!("extrude_build::tools: only for extrusions");
    };
    let default = ExtrudeOptions::default();
    let options = options.as_deref().unwrap_or(&default);
    let sel = profiles;
    // Dünn: Art der Ketten (offene Linie?) und die Ausgangsprofile, um die Wand für den Konus
    // mit anderer Stärke neu zu bauen (Handtest F1).
    let mut kinds: Option<Vec<ChainKind>> = None;
    let mut loops: Option<Vec<Profile>> = None;
    let (base, profiles) = match (profiles, &options.thin) {
        (ProfileSel::Curves(curves), Some(thin)) => {
            let sk = input_sketch(doc, *sketch)?;
            kinds = Some(chain_kinds(sk, curves, thin)?);
            (*sk.frame(), thin_profiles(sk, curves, thin)?)
        }
        (ProfileSel::Curves(_), None) => {
            return Err(FeatureError::InvalidInput(tr!("extrude-curves-need-thin")));
        }
        (sel, thin) => {
            let (base, profiles) = match sel {
                ProfileSel::Faces(faces) => face_profiles(doc, faces, visible)?,
                sel => {
                    let sk = input_sketch(doc, *sketch)?;
                    (*sk.frame(), selected_profiles(sk, sel)?)
                }
            };
            // Dünn mit Skizzenprofil oder Fläche: Wand aus dem Versatz der Profilränder.
            match thin {
                Some(t) => {
                    let walls = thin_profiles_from_loops(&profiles, t, &doc.kernel.tolerance)?;
                    loops = Some(profiles);
                    (base, walls)
                }
                None => (base, profiles),
            }
        }
    };
    let (frame, slant) = profile_frame(doc, base, &options.start, visible)?;
    let mut arms = arms(doc, &frame, *height, *taper, options, visible, &profiles)?;
    for a in &mut arms {
        a.thin = options.thin.is_some();
    }
    if let Some(start) = slant {
        // Schräger Start: gerade Seiten mit Abstand (Konus und „Auf Objekt“ hier nicht).
        let distance_only = options.extent == Extent::Distance
            && match &options.direction {
                ExtrudeDirection2::TwoSides(s2) => s2.extent == Extent::Distance,
                _ => true,
            };
        if !distance_only || arms.iter().any(|a| a.taper != 0.0 || a.clip.is_some()) {
            return Err(FeatureError::InvalidInput(tr!(
                "extrude-start-slanted-limits"
            )));
        }
        let ends: Vec<f64> = arms.iter().map(|a| a.dir * a.dist).collect();
        let range = if arms.len() == 2 && arms[0].dir == arms[1].dir {
            // Zwei Seiten in dieselbe Richtung: die Strecke zwischen den Enden.
            (ends[0].min(ends[1]), ends[0].max(ends[1]))
        } else {
            let lo = ends.iter().copied().fold(0.0, f64::min);
            let hi = ends.iter().copied().fold(0.0, f64::max);
            (lo, hi)
        };
        if range.1 - range.0 <= kernel.tolerance.linear {
            return Err(sides_cancel());
        }
        let mut out = Vec::new();
        for p in &profiles {
            let solid = slanted_start(kernel, p, &frame, &start, range)?;
            out.push(checked(doc, solid, id.0)?);
        }
        if merges_touching_tools(kind) && out.len() > 1 {
            out = merge_touching(doc, kernel, out);
        }
        return Ok(out);
    }
    let opposite = arms.len() == 2
        && arms[0].dir != arms[1].dir
        && arms.iter().all(|a| a.taper == 0.0 && a.clip.is_none());
    // Dünn mit Konus (Handtest F1, in Fusion gemessen): Die Wand neigt sich als Ganzes; ihre
    // Stärke gilt quer zur geneigten Wand, waagerecht gemessen ist sie Stärke / cos(Konus).
    // Geschlossene Wände bekommen dafür eigene Profile je Hälfte; eine offene Linie wird als
    // gedrehter Wandquerschnitt entlang der Linie gebaut ([`open_line_wall`]).
    let sets: Vec<Option<Vec<Profile>>> = arms
        .iter()
        .map(|a| match &options.thin {
            Some(thin) if a.taper != 0.0 => {
                let t = Thin {
                    thickness: thin.thickness / a.taper.to_radians().cos(),
                    ..thin.clone()
                };
                match (sel, &loops) {
                    (ProfileSel::Curves(c), _) => {
                        thin_profiles(input_sketch(doc, *sketch)?, c, &t).map(Some)
                    }
                    (_, Some(l)) => {
                        thin_profiles_from_loops(l, &t, &doc.kernel.tolerance).map(Some)
                    }
                    _ => Ok(None),
                }
            }
            _ => Ok(None),
        })
        .collect::<Result<_, _>>()?;
    let kind_of = |i: usize| {
        kinds
            .as_ref()
            .and_then(|k| k.get(i).copied())
            .unwrap_or(ChainKind::Closed)
    };
    let arm_solid = |i: usize, k: usize| -> Result<Solid, FeatureError> {
        let a = &arms[k];
        let Some(set) = &sets[k] else {
            return build_arm(kernel, &profiles[i], &frame, a);
        };
        match kind_of(i) {
            ChainKind::Line { a: p, b: q, w0, w1 } => {
                let s = open_line_wall(kernel, (p, q), (w0, w1), &frame, a)?;
                match &a.clip {
                    None => Ok(s),
                    Some(plane) => clip_at(kernel, s, plane, end_role(a)),
                }
            }
            ChainKind::OpenOther => Err(FeatureError::InvalidInput(tr!(
                "extrude-thin-open-taper-limits"
            ))),
            ChainKind::Closed => build_arm(kernel, &set[i], &frame, a),
        }
    };
    let mut out = Vec::new();
    for (i, p) in profiles.iter().enumerate() {
        let p = p.clone();
        let solid = if arms.len() == 1 {
            arm_solid(i, 0)?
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
        } else if arms[0].dir == arms[1].dir {
            if sets.iter().any(Option::is_some) && kind_of(i) != ChainKind::Closed {
                return Err(FeatureError::InvalidInput(tr!(
                    "extrude-thin-open-taper-limits"
                )));
            }
            let q = sets.iter().flatten().next().map_or(&p, |s| &s[i]);
            same_direction(kernel, q, &frame, &arms[0], &arms[1])?
        } else {
            let a = arm_solid(i, 0)?;
            let b = arm_solid(i, 1)?;
            kernel
                .boolean(&a, &b, BoolOp::Union)
                .map_err(|e| boolean_error(&a, &b, &e))?
        };
        out.push(checked(doc, solid, id.0)?);
    }
    // Angrenzende Flächen einer Auswahl ergeben wie in Fusion ein Werkzeug (Handtest D5), ebenso
    // Skizzenprofile, die sich an einer Ecke berühren (ein Körper mit Klemmkante) oder deren
    // dünne Wände (auch offener Linien) sich treffen.
    if merges_touching_tools(kind) && out.len() > 1 {
        out = merge_touching(doc, kernel, out);
    }
    Ok(out)
}

/// Werden sich berührende Werkzeuge der Extrusion zu einem vereinigt? Bei jeder Extrusion
/// (Fusion gemessen: zwei Rechtecke Ecke an Ecke oder mit gemeinsamer Seite, auch dünn 1 mm,
/// und zwei sich kreuzende offene Linien dünn ergeben einen Körper, getrennte zwei).
fn merges_touching_tools(kind: &FeatureKind) -> bool {
    matches!(kind, FeatureKind::Extrude { .. })
}

/// Vereinigt Werkzeuge, die sich berühren oder überlappen, auch nur an einer Kante oder Ecke (die
/// Vereinigung ist ein zusammenhängender Körper); getrennte bleiben eigene Körper in der
/// Reihenfolge der Auswahl. Eine Vereinigung steht am Platz ihres ersten Werkzeugs. Werkzeuge,
/// deren Hüllen sich nicht treffen, werden nicht erst vereinigt; die Hüllen werden je Werkzeug
/// einmal gebildet. Scheitert die Vereinigung (gekrümmt tangential, Grenze des Kernels), bleiben
/// die beiden Werkzeuge getrennt wie vor dem Zusammenfassen.
fn merge_touching(
    doc: &crate::model::Document,
    kernel: &AnalyticKernel,
    tools: Vec<Solid>,
) -> Vec<Solid> {
    let hull = |s: &Solid| Hull::of(doc, kernel, s).ok();
    let meets = |a: &Option<Hull>, b: &Option<Hull>| match (a, b) {
        (Some(a), Some(b)) => a.meets(b),
        _ => true,
    };
    let mut out: Vec<(Solid, Option<Hull>)> = Vec::with_capacity(tools.len());
    for t in tools {
        let mut cur_hull = hull(&t);
        let mut cur = t;
        // Platz der Vereinigung: der des ersten aufgenommenen Werkzeugs.
        let mut at: Option<usize> = None;
        let mut i = 0;
        while i < out.len() {
            if !meets(&out[i].1, &cur_hull) {
                i += 1;
                continue;
            }
            match kernel.boolean(&out[i].0, &cur, BoolOp::Union) {
                Ok(u) if u.shells.len() == 1 => {
                    cur_hull = hull(&u);
                    cur = u;
                    out.remove(i);
                    at = Some(at.map_or(i, |a| a.min(i)));
                    i = 0;
                }
                // Getrennt oder nicht vereinbar (auch eine Grenze des Kernels, etwa bei
                // Freiform): die Werkzeuge bleiben wie früher eigene Körper; das Zusammenfassen
                // darf eine Extrusion nie scheitern lassen (Review M-a).
                _ => i += 1,
            }
        }
        match at {
            Some(a) => out.insert(a, (cur, cur_hull)),
            None => out.push((cur, cur_hull)),
        }
    }
    out.into_iter().map(|(s, _)| s).collect()
}

/// Fehler „Symmetrisch nur mit Grenztyp Abstand“ (Handtest D2, wie Fusion).
pub(crate) fn symmetric_needs_distance() -> FeatureError {
    FeatureError::InvalidInput(tr!("extrude-symmetric-needs-distance"))
}

/// Fehler „Die beiden Seiten heben sich auf“.
fn sides_cancel() -> FeatureError {
    FeatureError::InvalidInput(tr!("extrude-sides-cancel"))
}

/// Zwei Seiten in dieselbe Richtung (negativer Abstand auf einer Seite, wie in Fusion
/// gemessen): Die Überlappung fällt weg, es bleibt die symmetrische Differenz der Hälften.
/// Gerade Hälften ohne Ziel ergeben die Strecke vom kürzeren bis zum längeren Ende als ein
/// Prisma; sonst Boolesche Differenzen in beide Richtungen, vereinigt. Bleibt nichts übrig
/// (gleich lang), ist das ein benannter Fehler.
fn same_direction(
    kernel: &AnalyticKernel,
    profile: &Profile,
    frame: &Frame,
    a: &Arm,
    b: &Arm,
) -> Result<Solid, FeatureError> {
    let tol = kernel.tolerance.linear;
    let straight = |x: &Arm| x.taper == 0.0 && x.clip.is_none();
    if straight(a) && straight(b) {
        let (short, long) = if a.dist <= b.dist { (a, b) } else { (b, a) };
        let len = long.dist - short.dist;
        if len <= tol {
            return Err(sides_cancel());
        }
        // Rahmen am kürzeren Ende; Deckel oben, Boden unten wie bei einer Hälfte.
        let mut f = *frame;
        f.origin += frame.z * (a.dir * short.dist);
        if a.dir < 0.0 {
            f.origin -= frame.z * len;
        }
        return kernel.extrude(profile, &f, len).map_err(kernel_err);
    }
    let sa = build_arm(kernel, profile, frame, a)?;
    let sb = build_arm(kernel, profile, frame, b)?;
    let minus = |x: &Solid, y: &Solid| match kernel.boolean(x, y, BoolOp::Difference) {
        Ok(s) => Ok(Some(s)),
        Err(planora_kernel::BooleanError::EmptyResult) => Ok(None),
        Err(e) => Err(boolean_error(x, y, &e)),
    };
    let ab = minus(&sa, &sb)?;
    let ba = minus(&sb, &sa)?;
    match (ab, ba) {
        (Some(x), None) | (None, Some(x)) => Ok(x),
        (Some(x), Some(y)) => kernel
            .boolean(&x, &y, BoolOp::Union)
            .map_err(|e| boolean_error(&x, &y, &e)),
        (None, None) => Err(sides_cancel()),
    }
}
