//! Aufbau der Gewindeflächen: Abschnitte von etwa einem halben Gang, dazwischen je vier Flächen
//! (großer Bogen, Flanke, kleiner Bogen, Flanke).

use super::profile::{DEGREE, MIN_SIZE, Outline, even_knots, greville, interpolate};
use super::{MAX_MODELED_TURNS, ThreadForm, ThreadFormError};
use crate::geometry::{Curve, Surface, UvRect};
use crate::ids::Id;
use crate::nurbs_surface::NurbsSurfaceData;
use crate::topology::{Face, FaceTag, HalfEdge, Loop, Solid, Vertex};
use planora_math::nurbs::{KnotVector, NurbsCurve, NurbsSurface};
use planora_math::{DVec2, DVec3, Frame, TAU, Tolerance};
use std::f64::consts::FRAC_PI_2;
use std::sync::Arc;

/// Länge des ersten Abschnitts in halben Gängen. Krumm, damit keine Abschnittsgrenze auf einem
/// runden Bruchteil der Steigung liegt: Dort setzen spätere Schnitte gern an.
const FIRST_SECTION: f64 = 0.4137;
/// Ein kürzerer Rest (in halben Gängen, mindestens [`MIN_SIZE`]) am Ende gehört zum letzten
/// Abschnitt.
const MIN_SECTION: f64 = 0.01;
/// Stützabschnitte je Abschnitt entlang der Schraubenlinie.
///
/// Die angenäherte Schraubenlinie weicht auf einem halben Gang um 2,2e-8 des Radius ab, die
/// Abweichung wächst also mit dem Radius: M64 7e-7 mm, G 6 1,8e-6 mm. Bis etwa 450 mm Radius bleibt
/// sie unter `NURBS_EDGE_TOL` (1e-5 mm); [`ThreadForm::check`] lehnt größere Radien vorher ab. Mit 8 Abschnitten sind es
/// 2,7e-7 des Radius, dann wäre schon ab etwa 37 mm Schluss.
const ALONG_SPANS: usize = 12;
/// Rundungsspielraum beim Zählen der Gänge.
const TURNS_SLACK: f64 = 1e-9;

const CREST_ROLE: &str = "gewinde:spitze";
const ROOT_ROLE: &str = "gewinde:grund";
const FLANK_ROLES: [&str; 2] = ["gewinde:flanke-a", "gewinde:flanke-b"];
const END_ROLE: &str = "gewinde:ende";

/// Umrisse an beiden Enden eingesetzter Gewindeflächen. Beide laufen gegen den Uhrzeigersinn um
/// `frame.z`: großer Bogen, Flanke, kleiner Bogen, Flanke.
pub(super) struct ThreadEnds {
    pub(super) start: [HalfEdge; 4],
    pub(super) end: [HalfEdge; 4],
}

/// Freier Gewindekörper von `z0` bis `z1` in `frame`. Beim Innengewinde ist es der Kern, der im
/// Loch steckt. In der Höhe `anchor` liegt außen die Mitte der Spitze, innen die Mitte der Nut auf
/// der +Y-Achse.
pub fn thread_body(
    form: &ThreadForm,
    frame: &Frame,
    z0: f64,
    z1: f64,
    anchor: f64,
) -> Result<Solid, ThreadFormError> {
    let mut solid = Solid::new();
    let ends = add_thread_faces(&mut solid, form, frame, z0, z1, anchor)?;
    let start = Loop {
        half_edges: ends.start.to_vec(),
    };
    let end = Loop {
        half_edges: ends.end.to_vec(),
    };
    for (z, outer, same_sense) in [(z0, start.reversed(), false), (z1, end, true)] {
        solid.add_face(Face {
            surface: Surface::Plane {
                frame: raised(frame, z),
            },
            same_sense,
            outer,
            inner: Vec::new(),
            patch: None,
            tag: tag(END_ROLE),
        });
    }
    solid.seal();
    Ok(solid)
}

/// Setzt die Gewindeflächen ohne Enden in `solid` ein; die Normalen zeigen von der Achse weg.
pub(super) fn add_thread_faces(
    solid: &mut Solid,
    form: &ThreadForm,
    frame: &Frame,
    z0: f64,
    z1: f64,
    anchor: f64,
) -> Result<ThreadEnds, ThreadFormError> {
    form.check()?;
    let finite = [z0, z1, anchor].iter().all(|z| z.is_finite());
    if !finite || !frame.is_orthonormal(Tolerance::default().linear) {
        return Err(ThreadFormError::Dimensions);
    }
    if z1 - z0 <= MIN_SIZE {
        return Err(ThreadFormError::TooShort);
    }
    if (z1 - z0) / form.pitch > f64::from(MAX_MODELED_TURNS) + TURNS_SLACK {
        return Err(ThreadFormError::TooManyTurns);
    }
    let builder = Builder {
        form,
        frame,
        anchor,
        outline: Outline::new(form).map_err(out_of_range)?,
        along: even_knots(ALONG_SPANS).map_err(out_of_range)?,
    };
    let sections = section_heights(z0, z1, 0.5 * form.pitch)
        .into_iter()
        .map(|z| builder.section(solid, z))
        .collect::<Result<Vec<_>, _>>()?;
    for pair in sections.windows(2) {
        builder.connect(solid, &pair[0], &pair[1])?;
    }
    Ok(ThreadEnds {
        start: sections[0].outline,
        end: sections[sections.len() - 1].outline,
    })
}

/// Nach den Prüfungen scheitern Freiformen nur noch an Koordinaten außerhalb des Zahlenbereichs.
fn out_of_range<E>(_: E) -> ThreadFormError {
    ThreadFormError::Dimensions
}

fn tag(role: &str) -> Option<FaceTag> {
    Some(FaceTag {
        origin: 0,
        role: role.to_owned(),
    })
}

fn raised(frame: &Frame, z: f64) -> Frame {
    Frame {
        origin: frame.point(0.0, 0.0, z),
        ..*frame
    }
}

/// Höhen der Abschnittsgrenzen, beide Enden eingeschlossen.
fn section_heights(z0: f64, z1: f64, half_turn: f64) -> Vec<f64> {
    let last = z1 - (MIN_SECTION * half_turn).max(MIN_SIZE);
    let mut heights = vec![z0];
    heights.extend(
        (0..)
            .map(|k| z0 + (f64::from(k) + FIRST_SECTION) * half_turn)
            .take_while(|z| *z < last),
    );
    heights.push(z1);
    heights
}

/// Umriss des Gewindes in einer Höhe.
struct Section {
    z: f64,
    /// Winkel der Mitte des großen Bogens.
    angle: f64,
    corners: [Id<Vertex>; 4],
    outline: [HalfEdge; 4],
}

/// Weg von einem Abschnitt zum nächsten: Drehung und Höhe je Kontrollpunkt.
struct Climb {
    turn: Vec<DVec2>,
    height: Vec<f64>,
}

struct Builder<'a> {
    form: &'a ThreadForm,
    frame: &'a Frame,
    anchor: f64,
    outline: Outline,
    along: KnotVector,
}

impl Builder<'_> {
    /// Drehwinkel auf dem Höhenunterschied `dz`.
    fn turn(&self, dz: f64) -> f64 {
        let turn = TAU * dz / self.form.pitch;
        if self.form.right_handed { turn } else { -turn }
    }

    /// Punkt des Umrisses (Lage beim Winkel 0) im Abschnitt mit `angle` und `z`.
    fn place(&self, p: DVec2, angle: f64, z: f64) -> DVec3 {
        let p = DVec2::from_angle(angle).rotate(p);
        self.frame.point(p.x, p.y, z)
    }

    fn curve(&self, knots: &KnotVector, control: Vec<DVec3>) -> Result<Curve, ThreadFormError> {
        let weights = vec![1.0; control.len()];
        let curve = NurbsCurve::new(DEGREE, knots.knots().to_vec(), control, weights);
        Ok(Curve::Nurbs(Arc::new(curve.map_err(out_of_range)?)))
    }

    /// Winkelbereich des großen (`0`) oder kleinen Bogens (`1`) im Abschnitt mit `angle`.
    fn arc_range(&self, arc: usize, angle: f64) -> (f64, f64) {
        let o = &self.outline;
        match arc {
            0 => (angle - o.ridge, angle + o.ridge),
            _ => (angle + o.foot, angle + TAU - o.foot),
        }
    }

    fn section(&self, solid: &mut Solid, z: f64) -> Result<Section, ThreadFormError> {
        let angle = (FRAC_PI_2 + self.turn(z - self.anchor)).rem_euclid(TAU);
        let o = &self.outline;
        let corners = o
            .corners()
            .map(|p| solid.add_vertex(self.place(p, angle, z)));
        let mut arc = |arc: usize, radius: f64, from: usize, to: usize| {
            let (t0, t1) = self.arc_range(arc, angle);
            let circle = Curve::Circle {
                frame: raised(self.frame, z),
                radius,
            };
            solid.add_edge(circle, t0, t1, corners[from], corners[to])
        };
        let (big, small) = (arc(0, o.outer, 3, 0), arc(1, o.inner, 1, 2));
        let mut flank = |flank: usize, from: usize, to: usize| {
            let control = o.flanks[flank].iter().map(|p| self.place(*p, angle, z));
            let curve = self.curve(&o.across, control.collect())?;
            Ok(solid.add_edge(curve, 0.0, 1.0, corners[from], corners[to]))
        };
        let edges = [big, flank(0, 0, 1)?, small, flank(1, 2, 3)?];
        Ok(Section {
            z,
            angle,
            corners,
            outline: edges.map(|edge| HalfEdge {
                edge,
                forward: true,
            }),
        })
    }

    fn climb(&self, dz: f64) -> Climb {
        let turn = self.turn(dz);
        Climb {
            turn: interpolate(&self.along, |x| DVec2::from_angle(turn * x)),
            height: greville(&self.along).iter().map(|x| x * dz).collect(),
        }
    }

    /// Schraubenlinie durch den Umrisspunkt `p`. Kanten und Flächenränder kommen beide von hier
    /// und stimmen deshalb genau überein.
    fn helix(&self, p: DVec2, from: &Section, climb: &Climb) -> Vec<DVec3> {
        let p = DVec2::from_angle(from.angle).rotate(p);
        let steps = climb.turn.iter().zip(&climb.height);
        steps
            .map(|(turn, height)| {
                let q = turn.rotate(p);
                self.frame.point(q.x, q.y, from.z + height)
            })
            .collect()
    }

    /// Die vier Flächen zwischen zwei Abschnitten.
    fn connect(
        &self,
        solid: &mut Solid,
        from: &Section,
        to: &Section,
    ) -> Result<(), ThreadFormError> {
        let climb = self.climb(to.z - from.z);
        let mut rails = Vec::with_capacity(4);
        for (i, p) in self.outline.corners().into_iter().enumerate() {
            let curve = self.curve(&self.along, self.helix(p, from, &climb))?;
            rails.push(solid.add_edge(curve, 0.0, 1.0, from.corners[i], to.corners[i]));
        }
        for i in 0..4 {
            let (surface, patch, role) = match i {
                0 | 2 => self.arc_face(i / 2, from, to),
                _ => self.flank_face(i / 2, from, &climb)?,
            };
            let top = to.outline[i];
            let half_edges = vec![
                from.outline[i],
                HalfEdge {
                    edge: rails[i],
                    forward: true,
                },
                HalfEdge {
                    edge: top.edge,
                    forward: !top.forward,
                },
                HalfEdge {
                    edge: rails[(i + 3) % 4],
                    forward: false,
                },
            ];
            solid.add_face(Face {
                surface,
                same_sense: true,
                outer: Loop { half_edges },
                inner: Vec::new(),
                patch: Some(patch),
                tag: tag(role),
            });
        }
        Ok(())
    }

    fn arc_face(
        &self,
        arc: usize,
        from: &Section,
        to: &Section,
    ) -> (Surface, UvRect, &'static str) {
        let radius = [self.outline.outer, self.outline.inner][arc];
        let (u0, u1) = self.arc_range(arc, from.angle);
        let turn = self.turn(to.z - from.z);
        let surface = Surface::Cylinder {
            frame: *self.frame,
            radius,
        };
        let patch = UvRect {
            u0: u0 + turn.min(0.0),
            u1: u1 + turn.max(0.0),
            v0: from.z,
            v1: to.z,
        };
        let is_crest = (arc == 1) == self.form.is_internal();
        (
            surface,
            patch,
            if is_crest { CREST_ROLE } else { ROOT_ROLE },
        )
    }

    fn flank_face(
        &self,
        flank: usize,
        from: &Section,
        climb: &Climb,
    ) -> Result<(Surface, UvRect, &'static str), ThreadFormError> {
        let points = &self.outline.flanks[flank];
        let control: Vec<DVec3> = points
            .iter()
            .flat_map(|p| self.helix(*p, from, climb))
            .collect();
        let weights = vec![1.0; control.len()];
        let surface = NurbsSurface::new(
            DEGREE,
            DEGREE,
            self.outline.across.knots().to_vec(),
            self.along.knots().to_vec(),
            points.len(),
            climb.height.len(),
            control,
            weights,
        )
        .map_err(out_of_range)?;
        let data = NurbsSurfaceData::new(surface, false, false).map_err(out_of_range)?;
        let patch = UvRect {
            u0: 0.0,
            u1: 1.0,
            v0: 0.0,
            v1: 1.0,
        };
        Ok((Surface::Nurbs(Arc::new(data)), patch, FLANK_ROLES[flank]))
    }
}
