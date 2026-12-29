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
/// Ein kürzerer Rest (in halben Gängen) am Ende gehört zum letzten Abschnitt.
const MIN_SECTION: f64 = 0.01;
/// Stützabschnitte je Abschnitt entlang der Schraubenlinie.
///
/// Die angenäherte Schraubenlinie weicht auf einem halben Gang um 2,2e-8 des Radius ab, die
/// Abweichung wächst also mit dem Radius: M64 7e-7 mm, G 6 1,8e-6 mm. Bis etwa 450 mm Radius bleibt
/// sie unter `NURBS_EDGE_TOL` (1e-5 mm); [`ThreadForm::check`] lehnt größere Radien vorher ab. Mit 8 Abschnitten sind es
/// 2,7e-7 des Radius, dann wäre schon ab etwa 37 mm Schluss.
const ALONG_SPANS: usize = 12;
/// So weit (in halben Gängen) laufen die Flanken als Träger über die Enden des Gewindes hinaus; die
/// Fläche selbst endet genau dort. Sonst liefe eine Ebene, die später genau am Ende schneidet,
/// längs des Rands der Freiformfläche, und der Schnitt scheiterte je nach Rundung. Genau am Ende des
/// Überstands scheitert er weiter; der Wert ist deshalb krumm wie [`FIRST_SECTION`].
const OVERHANG: f64 = 0.0537;
/// Rundungsspielraum beim Zählen der Gänge.
const TURNS_SLACK: f64 = 1e-9;

pub(super) const CREST_ROLE: &str = "gewinde:spitze";
const ROOT_ROLE: &str = "gewinde:grund";
pub(super) const FLANK_ROLES: [&str; 2] = ["gewinde:flanke-a", "gewinde:flanke-b"];
pub(super) const END_ROLE: &str = "gewinde:ende";

/// Wie Gewindeflächen in einem Körper sitzen.
pub(super) struct Skin {
    /// Marke der Flächen an der Spitze.
    pub(super) crest_tag: Option<FaceTag>,
    /// Die Normalen zeigen zur Achse: Wand eines Lochs.
    pub(super) inward: bool,
}

/// Eingesetzte Gewindeflächen mit den Umrissen an beiden Enden. Die Umrisse laufen gegen den
/// Uhrzeigersinn um `frame.z`: großer Bogen, Flanke, kleiner Bogen, Flanke.
pub(super) struct ThreadFaces {
    pub(super) faces: Vec<Id<Face>>,
    pub(super) start: [HalfEdge; 4],
    pub(super) end: [HalfEdge; 4],
}

/// Freier Gewindekörper von `z0` bis `z1` in `frame`. Beim Innengewinde ist es der Kern, der im
/// Loch steckt. In der Höhe `anchor` liegt die Mitte der Nut auf der −Y-Achse, außen also die Mitte
/// der Spitze auf der +Y-Achse (Fusion, T-D5).
pub fn thread_body(
    form: &ThreadForm,
    frame: &Frame,
    z0: f64,
    z1: f64,
    anchor: f64,
) -> Result<Solid, ThreadFormError> {
    check_length(form, [z0, z1])?;
    let mut solid = Solid::new();
    let skin = Skin {
        crest_tag: tag(CREST_ROLE),
        inward: false,
    };
    let ends = add_thread_faces(&mut solid, form, frame, [z0, z1], anchor, &skin)?;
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

/// Prüft die Maße und ob das Gewinde lang genug ist und nicht zu viele Gänge hat.
pub(super) fn check_length(form: &ThreadForm, [z0, z1]: [f64; 2]) -> Result<(), ThreadFormError> {
    form.check()?;
    if !z0.is_finite() || !z1.is_finite() {
        Err(ThreadFormError::Dimensions)
    } else if z1 - z0 <= MIN_SIZE {
        Err(ThreadFormError::TooShort)
    } else if (z1 - z0) / form.pitch > f64::from(MAX_MODELED_TURNS) + TURNS_SLACK {
        Err(ThreadFormError::TooManyTurns)
    } else {
        Ok(())
    }
}

/// Fügt `solid` die Gewindeflächen ohne Enden hinzu.
pub(super) fn add_thread_faces(
    solid: &mut Solid,
    form: &ThreadForm,
    frame: &Frame,
    [z0, z1]: [f64; 2],
    anchor: f64,
    skin: &Skin,
) -> Result<ThreadFaces, ThreadFormError> {
    form.check()?;
    let finite = [z0, z1, anchor].iter().all(|z| z.is_finite());
    if !finite || !frame.is_orthonormal(Tolerance::default().linear) {
        return Err(ThreadFormError::Dimensions);
    }
    let builder = Builder {
        form,
        frame,
        anchor,
        skin,
        outline: Outline::new(form).map_err(out_of_range)?,
        along: even_knots(ALONG_SPANS).map_err(out_of_range)?,
    };
    let sections = section_heights(z0, z1, 0.5 * form.pitch)
        .into_iter()
        .map(|z| builder.section(solid, z))
        .collect::<Result<Vec<_>, _>>()?;
    let mut faces = Vec::with_capacity(4 * sections.len());
    let last = sections.len() - 2;
    for (i, pair) in sections.windows(2).enumerate() {
        let at_end = [i == 0, i == last];
        faces.extend(builder.connect(solid, &pair[0], &pair[1], at_end)?);
    }
    Ok(ThreadFaces {
        faces,
        start: sections[0].outline,
        end: sections[sections.len() - 1].outline,
    })
}

/// Nach den Prüfungen scheitern Freiformen nur noch an Koordinaten außerhalb des Zahlenbereichs.
fn out_of_range<E>(_: E) -> ThreadFormError {
    ThreadFormError::Dimensions
}

pub(super) fn tag(role: &str) -> Option<FaceTag> {
    Some(FaceTag {
        origin: 0,
        role: role.to_owned(),
    })
}

pub(super) fn raised(frame: &Frame, z: f64) -> Frame {
    Frame {
        origin: frame.point(0.0, 0.0, z),
        ..*frame
    }
}

/// Höhen der Abschnittsgrenzen, beide Enden eingeschlossen.
fn section_heights(z0: f64, z1: f64, half_turn: f64) -> Vec<f64> {
    let last = z1 - MIN_SECTION * half_turn;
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

/// Weg von einem Abschnitt zum nächsten: Drehung ab dem ersten und Höhe je Kontrollpunkt.
struct Climb {
    turn: Vec<DVec2>,
    height: Vec<f64>,
}

struct Builder<'a> {
    form: &'a ThreadForm,
    frame: &'a Frame,
    anchor: f64,
    skin: &'a Skin,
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
        // Beim Winkel 0 liegt außen die Spitze auf der X-Achse, innen die Nut.
        let base = if self.form.is_internal() {
            -FRAC_PI_2
        } else {
            FRAC_PI_2
        };
        let angle = (base + self.turn(z - self.anchor)).rem_euclid(TAU);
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

    /// Weg von der Höhe `z0` zur Höhe `z1`; die Drehung zählt ab der Höhe `base`.
    fn climb(
        &self,
        knots: &KnotVector,
        base: f64,
        [z0, z1]: [f64; 2],
    ) -> Result<Climb, ThreadFormError> {
        let height = |x: f64| z0 * (1.0 - x) + z1 * x;
        let turn = |x: f64| DVec2::from_angle(self.turn(height(x) - base));
        Ok(Climb {
            turn: interpolate(knots, turn).map_err(out_of_range)?,
            height: greville(knots).into_iter().map(height).collect(),
        })
    }

    /// Schraubenlinie durch den Umrisspunkt `p`. Kanten und Flächenränder kommen beide von hier
    /// und stimmen deshalb genau überein.
    fn helix(&self, p: DVec2, from: &Section, climb: &Climb) -> Vec<DVec3> {
        let p = DVec2::from_angle(from.angle).rotate(p);
        let steps = climb.turn.iter().zip(&climb.height);
        steps
            .map(|(turn, height)| {
                let q = turn.rotate(p);
                self.frame.point(q.x, q.y, *height)
            })
            .collect()
    }

    /// Die vier Flächen zwischen zwei Abschnitten. `at_end`: Der erste oder zweite ist ein Ende des
    /// Gewindes.
    fn connect(
        &self,
        solid: &mut Solid,
        from: &Section,
        to: &Section,
        at_end: [bool; 2],
    ) -> Result<[Id<Face>; 4], ThreadFormError> {
        let climb = self.climb(&self.along, from.z, [from.z, to.z])?;
        let mut rails = Vec::with_capacity(4);
        for (i, p) in self.outline.corners().into_iter().enumerate() {
            let curve = self.curve(&self.along, self.helix(p, from, &climb))?;
            rails.push(solid.add_edge(curve, 0.0, 1.0, from.corners[i], to.corners[i]));
        }
        let mut faces = [Id::from_index(0); 4];
        for (i, face) in faces.iter_mut().enumerate() {
            let (surface, patch, tag) = match i {
                0 | 2 => self.arc_face(i / 2, from, to),
                _ => self.flank_face(i / 2, from, to, &climb, at_end)?,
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
            let outer = Loop { half_edges };
            *face = solid.add_face(Face {
                surface,
                same_sense: !self.skin.inward,
                outer: if self.skin.inward {
                    outer.reversed()
                } else {
                    outer
                },
                inner: Vec::new(),
                patch: Some(patch),
                tag,
            });
        }
        Ok(faces)
    }

    fn arc_face(
        &self,
        arc: usize,
        from: &Section,
        to: &Section,
    ) -> (Surface, UvRect, Option<FaceTag>) {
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
        let tag = if is_crest {
            self.skin.crest_tag.clone()
        } else {
            tag(ROOT_ROLE)
        };
        (surface, patch, tag)
    }

    fn flank_face(
        &self,
        flank: usize,
        from: &Section,
        to: &Section,
        climb: &Climb,
        at_end: [bool; 2],
    ) -> Result<(Surface, UvRect, Option<FaceTag>), ThreadFormError> {
        let overhang = 0.5 * OVERHANG * self.form.pitch;
        let short = even_knots(1).map_err(out_of_range)?;
        let before = self.climb(&short, from.z, [from.z - overhang, from.z])?;
        let after = self.climb(&short, from.z, [to.z, to.z + overhang])?;
        let points = &self.outline.flanks[flank];
        let mut control = Vec::new();
        let mut rows = 0;
        for p in points {
            let mut row = self.helix(*p, from, climb);
            // Am Übergang gehört der Punkt beiden Stücken.
            if at_end[0] {
                let mut longer = self.helix(*p, from, &before);
                longer.pop();
                longer.append(&mut row);
                row = longer;
            }
            if at_end[1] {
                row.extend(self.helix(*p, from, &after).into_iter().skip(1));
            }
            rows = row.len();
            control.extend(row);
        }
        // Ein Knoten mit der Vielfachheit des Grads: Die Fläche geht dort genau durch den Umriss.
        let step = overhang / (to.z - from.z);
        let mut knots = self.along.knots().to_vec();
        if at_end[0] {
            knots.splice(..1, [-step; DEGREE + 1]);
        }
        if at_end[1] {
            knots.pop();
            knots.extend([1.0 + step; DEGREE + 1]);
        }
        let weights = vec![1.0; control.len()];
        let surface = NurbsSurface::new(
            DEGREE,
            DEGREE,
            self.outline.across.knots().to_vec(),
            knots,
            points.len(),
            rows,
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
        Ok((
            Surface::Nurbs(Arc::new(data)),
            patch,
            tag(FLANK_ROLES[flank]),
        ))
    }
}
