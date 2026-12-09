//! Bau eines Verbund-Körpers im Test-Host (Merkmal `kern`): dieselbe Baufunktion wie das Programm
//! (`planora_compound::build`, mit derselben Volumenprobe nach Verrunden und Fase), davor die Umwandlung der Anleitung des Vertrags in die Kernfassung
//! (wie `compound_from_wit` im Programm).

use super::{Fehler, Grund, Huelle, schritt_text};
use crate::Result;
use crate::test_host::koerper::{nicht_gebaut, ungueltig};
use crate::types::{
    BlendStep as WitBlend, CompoundRecipe as WitRecipe, CompoundStep as WitStep,
    Copies as WitCopies, EdgePick as WitEdge, ExtrudeDirection, FaceKind as WitFaceKind,
    FacePick as WitFace, Placement, Profile as WitProfile, Segment, Shape as WitShape,
    StepOp as WitOp,
};
use planora_compound as pc;
use planora_kernel::{AnalyticKernel, Kernel, Profile, ProfileLoop, Segment as KSegment};
use planora_math::{DVec2, DVec3, Frame};
use std::f64::consts::TAU;

/// Abweichung, ab der x-Richtung und Normale nicht mehr senkrecht stehen (wie im Programm).
const SENKRECHT_EPS: f64 = 1e-6;
/// Genauigkeit des Volumens (relativ), wie bei den Tests von `planora-compound`.
const VOLUMEN_GENAUIGKEIT: f64 = 1e-9;

impl From<&pc::ErrorKind> for Grund {
    fn from(k: &pc::ErrorKind) -> Self {
        use pc::ErrorKind as K;
        match k {
            K::FirstNotNew => Grund::ErstNichtNeu,
            K::LaterNew => Grund::SpaeterNeu,
            K::FirstIsBlend => Grund::ErstVerrunden,
            K::BadKey => Grund::Schluessel,
            K::DuplicateKey => Grund::Doppelt,
            K::TooManySteps => Grund::ZuVieleSchritte,
            K::TooManyCopies => Grund::ZuVieleKopien,
            K::TooManyEdgePicks => Grund::ZuVieleKanten,
            K::BadTaper(a) => Grund::Verjuengung(*a),
            K::BadSize(v) => Grund::Groesse(*v),
            K::BadDepth(v) => Grund::Dicke(*v),
            K::BadGrid => Grund::Kopien,
            K::BadAxis => Grund::Achse,
            K::Empty => Grund::Leer,
            K::NoEdge => Grund::KeineKante,
            K::Splits => Grund::Zerfaellt,
            K::Vanished => Grund::Verschwindet,
            K::Kernel(m) => Grund::Kern(m.clone()),
            K::Boolean(m) => Grund::Boolesch(m.clone()),
            K::Blend(m) => Grund::Rundung(m.clone()),
            K::TaperTooLarge => Grund::VerjuengungGross,
            K::Cancelled => Grund::Abgebrochen,
        }
    }
}

/// Die Ebene als Rahmen: x = x-Richtung, z = Normale, y = z × x (beide normiert).
fn rahmen(p: &Placement) -> Option<Frame> {
    let v = |t: (f64, f64, f64)| DVec3::new(t.0, t.1, t.2);
    let (origin, x, z) = (v(p.origin), v(p.x_dir), v(p.normal));
    let (x, z) = (x.try_normalize()?, z.try_normalize()?);
    if x.dot(z).abs() > SENKRECHT_EPS {
        return None;
    }
    Some(Frame {
        origin,
        x,
        y: z.cross(x),
        z,
    })
}

/// Anfang und Ende eines Segments.
fn enden(s: &Segment) -> Option<(DVec2, DVec2)> {
    Some(match s {
        Segment::Line((x1, y1, x2, y2)) => (DVec2::new(*x1, *y1), DVec2::new(*x2, *y2)),
        Segment::Arc((cx, cy, r, a0, a1, _)) => {
            let c = DVec2::new(*cx, *cy);
            let bei = |grad: f64| {
                let w = grad.to_radians();
                c + *r * DVec2::new(w.cos(), w.sin())
            };
            (bei(*a0), bei(*a1))
        }
        Segment::Polyline(p) => {
            let (a, b) = (p.first()?, p.last()?);
            (DVec2::new(a.0, a.1), DVec2::new(b.0, b.1))
        }
    })
}

/// Eine Schleife des Vertrags als Kernschleife (wie `loop_from_wit` im Programm).
fn schleife(segmente: &[Segment]) -> Option<ProfileLoop> {
    let start = enden(segmente.first()?)?.0;
    let mut out = Vec::with_capacity(segmente.len());
    for s in segmente {
        match s {
            Segment::Line(_) => out.push(KSegment::Line { to: enden(s)?.1 }),
            Segment::Arc((cx, cy, _, a0, a1, ccw)) => {
                // Gleicher Start- und Endwinkel: der volle Kreis.
                let umlauf = if *ccw { a1 - a0 } else { a0 - a1 }.rem_euclid(360.0);
                let umlauf = if umlauf < 1e-9 { 360.0 } else { umlauf };
                let sweep = umlauf.to_radians().min(TAU);
                out.push(KSegment::Arc {
                    center: DVec2::new(*cx, *cy),
                    sweep: if *ccw { sweep } else { -sweep },
                });
            }
            Segment::Polyline(p) => out.extend(p[1..].iter().map(|q| KSegment::Line {
                to: DVec2::new(q.0, q.1),
            })),
        }
    }
    Some(ProfileLoop {
        start,
        segments: out,
    })
}

fn profil(p: &WitProfile) -> Option<Profile> {
    Some(Profile {
        outer: schleife(&p.outer)?,
        holes: p.holes.iter().map(|h| schleife(h)).collect::<Option<_>>()?,
    })
}

fn flaeche(f: &WitFace) -> pc::FacePick {
    pc::FacePick {
        key: f.key.clone(),
        instance: f.instance,
        face: match f.face {
            WitFaceKind::Top => pc::FaceKind::Top,
            WitFaceKind::Bottom => pc::FaceKind::Bottom,
            WitFaceKind::Side(n) => pc::FaceKind::Side(n),
            WitFaceKind::HoleSide((j, n)) => pc::FaceKind::HoleSide(j, n),
            WitFaceKind::AllSides => pc::FaceKind::AllSides,
            WitFaceKind::Any => pc::FaceKind::Any,
        },
    }
}

fn kanten(edges: &[WitEdge]) -> Vec<pc::EdgePick> {
    edges
        .iter()
        .map(|e| pc::EdgePick {
            a: flaeche(&e.a),
            b: flaeche(&e.b),
        })
        .collect()
}

fn verrunden(b: &WitBlend) -> pc::BlendStep {
    pc::BlendStep {
        key: b.key.clone(),
        edges: kanten(&b.edges),
        size: b.size,
    }
}

/// Die Anleitung des Vertrags in der Fassung von `planora-compound`. `None`, wenn Ebene oder
/// Profil nicht taugen (das haben die Prüfungen davor schon abgelehnt).
pub(super) fn zu_kern(r: &WitRecipe) -> Option<pc::CompoundRecipe> {
    let mut steps = Vec::with_capacity(r.steps.len());
    for step in &r.steps {
        steps.push(match step {
            WitStep::Shape(s) => {
                let shape = match &s.shape {
                    WitShape::Extrude(e) => pc::Shape::Extrude {
                        frame: rahmen(&e.base.plane)?,
                        profile: profil(&e.base.profile)?,
                        depth: e.base.depth,
                        direction: match e.base.direction {
                            ExtrudeDirection::OneSide => pc::Direction::OneSide,
                            ExtrudeDirection::Symmetric => pc::Direction::Symmetric,
                            ExtrudeDirection::Reverse => pc::Direction::Reverse,
                        },
                        taper_deg: e.taper,
                    },
                    WitShape::Revolve(d) => pc::Shape::Revolve {
                        frame: rahmen(&d.plane)?,
                        profile: profil(&d.profile)?,
                        axis: (
                            DVec2::new(d.axis.0, d.axis.1),
                            DVec2::new(d.axis.2, d.axis.3),
                        ),
                        angle_deg: d.angle,
                    },
                };
                pc::Step::Shape(pc::ShapeStep {
                    key: s.key.clone(),
                    op: match s.op {
                        WitOp::New => pc::StepOp::New,
                        WitOp::Join => pc::StepOp::Join,
                        WitOp::Cut => pc::StepOp::Cut,
                        WitOp::Intersect => pc::StepOp::Intersect,
                    },
                    shape,
                    copies: match &s.copies {
                        WitCopies::Once => pc::Copies::Once,
                        WitCopies::Grid(g) => pc::Copies::Grid {
                            count1: g.count_1,
                            count2: g.count_2,
                            step1: g.step_1,
                            step2: g.step_2,
                        },
                        WitCopies::At(l) => {
                            pc::Copies::At(l.iter().map(|p| DVec3::new(p.0, p.1, p.2)).collect())
                        }
                    },
                })
            }
            WitStep::Fillet(b) => pc::Step::Fillet(verrunden(b)),
            WitStep::Chamfer(b) => pc::Step::Chamfer(verrunden(b)),
        });
    }
    Some(pc::CompoundRecipe { steps })
}

/// Der Fehler des Baus wie im Programm: `unsupported` oder `invalid-recipe`, mit „Schritt n (key)“.
fn bau_fehler(e: pc::CompoundError) -> String {
    let f = Fehler::neu(e.step, &e.key, Grund::from(&e.kind));
    let text = schritt_text(f.schritt, &f.key, super::grund_text(&f.grund));
    if e.unsupported {
        nicht_gebaut(text)
    } else {
        ungueltig(text)
    }
}

/// Baut den Körper und misst Volumen und Hülle.
pub(super) fn bauen(r: &WitRecipe) -> Result<Option<Huelle>> {
    let Some(rezept) = zu_kern(r) else {
        // Ebene und Profil hat die Prüfung davor schon abgelehnt.
        return Ok(None);
    };
    let kernel = AnalyticKernel::default();
    let solid =
        pc::build(&kernel, &rezept, None, Some(&pc::blend_volume_check)).map_err(bau_fehler)?;
    kernel
        .validate(&solid)
        .map_err(|e| ungueltig(e.to_string()))?;
    let huelle = match planora_measure::mass_properties(&solid, VOLUMEN_GENAUIGKEIT, &|| false) {
        Ok(m) => Huelle {
            min: (m.bbox.0.x, m.bbox.0.y, m.bbox.0.z),
            max: (m.bbox.1.x, m.bbox.1.y, m.bbox.1.z),
            volume: Some(m.volume),
        },
        // Nicht messbar: wie ein Körper ohne Volumen.
        Err(_) => Huelle {
            min: (0.0, 0.0, 0.0),
            max: (0.0, 0.0, 0.0),
            volume: None,
        },
    };
    Ok(Some(huelle))
}

/// Die eigene Fassung des Aufbaus (`aufbau_pruefen`) gibt bei jeder Anleitung dasselbe wie
/// `planora_compound::check_structure`: dieselbe Reihenfolge, dieselben Schritte und Gründe.
#[cfg(test)]
mod tests {
    use super::super::{aufbau_pruefen, fakten};
    use super::*;
    use crate::Compound;
    use crate::types::{
        CompoundRecipe, Copies, EdgePick, FaceKind, FacePick, GridCopies, Placement, Profile,
        Segment, Shape, StepOp,
    };

    fn ebene() -> Placement {
        Placement {
            origin: (0.0, 0.0, 0.0),
            x_dir: (1.0, 0.0, 0.0),
            normal: (0.0, 0.0, 1.0),
        }
    }

    fn quadrat() -> Profile {
        Profile {
            outer: vec![
                Segment::Line((0.0, 0.0, 1.0, 0.0)),
                Segment::Line((1.0, 0.0, 1.0, 1.0)),
                Segment::Line((1.0, 1.0, 0.0, 1.0)),
                Segment::Line((0.0, 1.0, 0.0, 0.0)),
            ],
            holes: vec![],
            key: String::new(),
        }
    }

    fn extrusion(tiefe: f64, taper: f64) -> Shape {
        Shape::extrude(ebene(), quadrat(), tiefe).taper(taper)
    }

    fn kante(key: &str) -> EdgePick {
        let f = |face| FacePick {
            key: key.into(),
            instance: None,
            face,
        };
        EdgePick {
            a: f(FaceKind::Top),
            b: f(FaceKind::Side(1)),
        }
    }

    fn gitter(c1: u32, c2: u32, s1: f64, s2: f64) -> Copies {
        Copies::Grid(GridCopies {
            count_1: c1,
            count_2: c2,
            step_1: s1,
            step_2: s2,
        })
    }

    fn eins(key: &str, op: StepOp, shape: Shape) -> Compound {
        let mut c = Compound::new();
        c.shape(key, op, shape);
        c
    }

    fn faelle() -> Vec<CompoundRecipe> {
        let ok = || eins("a", StepOp::New, extrusion(1.0, 0.0));
        let lang = "k".repeat(65);
        let viele = ok().build().steps.remove(0);
        let kanten = vec![kante("a"); 1001];
        let mut v = vec![
            CompoundRecipe { steps: vec![] },
            ok().build(),
            eins("a", StepOp::Join, extrusion(1.0, 0.0)).build(),
            eins("a", StepOp::Cut, extrusion(1.0, 0.0)).build(),
            eins("", StepOp::New, extrusion(1.0, 0.0)).build(),
            eins("A", StepOp::New, extrusion(1.0, 0.0)).build(),
            eins("a b", StepOp::New, extrusion(1.0, 0.0)).build(),
            eins("a-b_9", StepOp::New, extrusion(1.0, 0.0)).build(),
            eins(&lang, StepOp::New, extrusion(1.0, 0.0)).build(),
            ok().shape("b", StepOp::New, extrusion(1.0, 0.0)).build(),
            ok().shape("a", StepOp::Join, extrusion(1.0, 0.0)).build(),
            ok().shape("b", StepOp::Intersect, extrusion(1.0, 0.0))
                .build(),
            ok().fillet("r", &[kante("a")], 1.0).build(),
            ok().chamfer("r", &[kante("a")], 0.5).build(),
            ok().fillet("r", &[kante("a")], 0.0).build(),
            ok().fillet("r", &[kante("a")], f64::NAN).build(),
            ok().chamfer("r", &[kante("a")], -1.0).build(),
            ok().fillet("r", &kanten, 1.0).build(),
            Compound::new().fillet("r", &[kante("a")], 1.0).build(),
            CompoundRecipe {
                steps: vec![viele; 10_001],
            },
        ];
        for (tiefe, taper) in [
            (0.0, 0.0),
            (1e-6, 0.0),
            (2e-6, 0.0),
            (f64::NAN, 0.0),
            (f64::INFINITY, 0.0),
            (1.0, 88.9),
            (1.0, 89.0),
            (1.0, -89.0),
            (1.0, -88.0),
            (1.0, f64::NAN),
        ] {
            v.push(eins("a", StepOp::New, extrusion(tiefe, taper)).build());
        }
        for k in [
            gitter(0, 1, 1.0, 1.0),
            gitter(1, 0, 1.0, 1.0),
            gitter(1, 1, 0.0, 1.0),
            gitter(1, 1, 1.0, 1e-6),
            gitter(1, 1, f64::NAN, 1.0),
            gitter(100, 100, 1.0, 1.0),
            gitter(100, 101, 1.0, 1.0),
            gitter(u32::MAX, u32::MAX, 1.0, 1.0),
            Copies::At(vec![]),
            Copies::At(vec![(0.0, 0.0, f64::NAN)]),
            Copies::At(vec![(0.0, 0.0, 1.0); 10_000]),
            Copies::At(vec![(0.0, 0.0, 1.0); 10_001]),
            Copies::Once,
        ] {
            v.push(ok().copies(k).build());
        }
        // Die Kopien zählen über alle Schritte zusammen.
        v.push(
            ok().copies(gitter(100, 50, 1.0, 1.0))
                .shape("b", StepOp::Join, extrusion(1.0, 0.0))
                .copies(gitter(50, 100, 1.0, 1.0))
                .build(),
        );
        v.push(
            ok().copies(gitter(100, 50, 1.0, 1.0))
                .shape("b", StepOp::Join, extrusion(1.0, 0.0))
                .copies(gitter(10, 50, 1.0, 1.0))
                .build(),
        );
        // Die Drehung hat im Aufbau nichts zu prüfen.
        v.push(
            eins(
                "w",
                StepOp::New,
                Shape::revolve(ebene(), quadrat(), (0.0, 0.0, 0.0, 0.0), 0.0),
            )
            .build(),
        );
        v
    }

    #[test]
    fn aufbau_wie_check_structure() {
        for (i, r) in faelle().iter().enumerate() {
            let eigen = aufbau_pruefen(&fakten(r));
            let kern = pc::check_structure(&zu_kern(r).expect("gültige Ebenen und Profile"));
            match (eigen, kern) {
                (Ok(()), Ok(())) => {}
                // Über `Debug` verglichen: NaN ist nicht gleich NaN.
                (Err(a), Err(b)) => assert_eq!(
                    format!("{:?}", (a.schritt, a.key, a.grund)),
                    format!("{:?}", (b.step, b.key.clone(), Grund::from(&b.kind))),
                    "Fall {i}"
                ),
                (a, b) => panic!("Fall {i}: eigene Fassung {a:?}, planora-compound {b:?}"),
            }
        }
    }
}
