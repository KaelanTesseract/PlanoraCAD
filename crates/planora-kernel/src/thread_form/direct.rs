//! Gewinde an einer Wand, die über der Spitze steht, ohne sie vorher auf Maß zu bringen. So gehen
//! auch gerundete Kanten an ihr, die beim Versetzen der Wand mitwanderten.
//!
//! Der Gewindekörper schneidet die Wand selbst ab. Sie endet danach dort, wo ihre Nachbarn den
//! Radius der Spitze erreichen, an denselben Stellen wie nach dem Versetzen:
//!
//! - an einer Ebene quer zur Achse unverändert,
//! - an einer Fase unverändert, denn die wandert wie in Fusion mit,
//! - an einem anderen Kegel höher oder tiefer. Wird die Wand kürzer, etwa an einem Bohrgrund, setzt
//!   ein schmaler Ring den Kegel vorher bis zur Spitze fort.

use super::build::{END_ROLE, check_length, raised, tag};
use super::profile::MIN_SIZE;
use super::trimmed::{
    CLEARANCE, CUT, CutWall, MARGIN, OWN, Trimmer, face_heights, from_boolean, mark, own_index,
    points, provisional, rejoined, trim,
};
use super::{ThreadCut, ThreadFormError};
use crate::boolean::{BoolOp, BooleanError, boolean_cancellable};
use crate::face_ops::detail::{Detail, Details};
use crate::geometry::Surface;
use crate::ids::Id;
use crate::profile::{ProfileLoop, Segment};
use crate::revolve::revolve;
use crate::topology::{Face, Solid};
use crate::validate::NURBS_EDGE_TOL;
use planora_math::{DVec2, DVec3, Tolerance};
use std::sync::atomic::AtomicBool;

/// Punkte je Kante für die Suche nach dem nächsten Stück einer Fase.
const SAMPLES: u32 = 64;
/// Vielfache des Abstands, mit denen [`Body::check_clear`] nach Vorsprüngen sucht. Scheitert der Schnitt mit
/// einem, weil eine Fläche des Körpers dort ungünstig liegt, folgt der nächste.
const GAP_PARTS: [f64; 5] = [1.0, 0.5, 1.5, 2.0, 0.2];

/// Gewinde an der Wand, zu der `face` gehört. Ihre Enden müssen Ebenen quer zur Achse oder Kegel um
/// sie sein; sonst ist es [`Trim`](ThreadFormError::Trim) ohne Text, den der Aufrufer ersetzt.
pub(super) fn insert_direct(
    solid: &Solid,
    face: Id<Face>,
    cut: &ThreadCut,
    tol: &Tolerance,
    cancel: &AtomicBool,
) -> Result<Solid, ThreadFormError> {
    let wall = CutWall::new(solid, face, tol).ok_or(ThreadFormError::Wall)?;
    let (mut span, asked) = cut.on_wall([wall.low, wall.high], tol)?;
    let body = Body {
        solid: solid.clone(),
        face,
        crest: cut.form.crest,
        tol,
        cancel,
    };
    let body = body.with_cones_in_place()?;
    let wall = body.wall()?;
    let ends = [body.end(&wall, 0)?, body.end(&wall, 1)?];
    let low = ends[0].height;
    let mut reaches = [false; 2];
    let mut range = [wall.low, wall.high];
    for i in 0..2 {
        let end = ends[i].height;
        if asked[i] || (span[i] - end) * [-1.0, 1.0][i] > -MIN_SIZE {
            span[i] = end;
            reaches[i] = true;
        }
        if let Some(beyond) = ends[i].beyond {
            // Der Kegel läuft weiter; das Gewinde endet mit einer Ebene in ihm.
            range[i] = beyond;
            reaches[i] = false;
        }
    }
    check_length(&cut.form, span)?;
    let trimmer = Trimmer {
        wall: &wall,
        form: cut.form,
        span,
        reaches,
        range,
        flush: [false; 2],
        crest_ahead: false,
        anchor: low,
        tol,
        cancel,
    };
    trimmer.run(&[0.0])
}

/// Der Körper auf dem Weg zum Schnitt, mit seinen eigenen Marken.
struct Body<'a> {
    solid: Solid,
    /// Ein Stück der Wand.
    face: Id<Face>,
    crest: f64,
    tol: &'a Tolerance,
    cancel: &'a AtomicBool,
}

/// Ende der Wand nach dem Schnitt.
struct End {
    height: f64,
    /// Der Kegel läuft hinter diesem Ende weiter; hier lässt sich der Körper gut trennen.
    beyond: Option<f64>,
}

impl Body<'_> {
    fn wall(&self) -> Result<CutWall<'_>, ThreadFormError> {
        CutWall::new(&self.solid, self.face, self.tol).ok_or(ThreadFormError::Wall)
    }

    /// Dasselbe mit dem geänderten Körper `solid`, dessen Flächen vorläufige Marken tragen.
    fn with(self, mut solid: Solid) -> Result<Self, ThreadFormError> {
        let face = solid
            .faces
            .iter()
            .find(|(_, f)| own_index(f) == Some(self.face.index()))
            .map(|(id, _)| id)
            .ok_or(ThreadFormError::Wall)?;
        for id in solid.faces.iter().map(|(id, _)| id).collect::<Vec<_>>() {
            let face = &mut solid.faces[id];
            face.tag = match own_index(face) {
                Some(i) => self.solid.faces[self.solid.faces.nth(i)].tag.clone(),
                None => tag(END_ROLE),
            };
        }
        Ok(Body {
            solid,
            face,
            ..self
        })
    }

    /// Nachbarn der Wand an ihrem unteren (0) oder oberen (1) Ende.
    fn beside(&self, wall: &CutWall<'_>, end: usize) -> Vec<Id<Face>> {
        let mut faces: Vec<Id<Face>> = wall
            .rim()
            .into_iter()
            .filter(|(edge, _)| wall.is_at(edge, [wall.low, wall.high][end], self.tol))
            .map(|(_, at)| at.0)
            .collect();
        faces.sort_by_key(|f| f.index());
        faces.dedup();
        faces
    }

    /// Radius und Steigung längs der Achse der Wand am Kegel `f` in der Höhe `z`; `None`, wenn er
    /// kein Kegel um diese Achse ist.
    fn cone_at(&self, wall: &CutWall<'_>, f: Id<Face>, z: f64) -> Option<[f64; 2]> {
        let Surface::Cone {
            frame,
            radius,
            slope,
        } = &self.solid.faces[f].surface
        else {
            return None;
        };
        let base = wall.frame.to_local(frame.origin);
        let coaxial = frame.z.cross(wall.frame.z).length() * wall.radius <= self.tol.linear
            && base.truncate().length() <= self.tol.linear;
        let slope = slope * frame.z.dot(wall.frame.z).signum();
        (coaxial && slope != 0.0).then(|| [radius + slope * (z - base.z), slope])
    }

    /// Wo die Wand an diesem Ende auf den Radius der Spitze trifft.
    fn end(&self, wall: &CutWall<'_>, end: usize) -> Result<End, ThreadFormError> {
        let z = [wall.low, wall.high][end];
        let out = [-1.0, 1.0][end];
        let unsuitable = || trim("");
        let beside = self.beside(wall, end);
        let mut found: Option<End> = None;
        for f in &beside {
            let face = &self.solid.faces[*f];
            let here = if wall.is_across(face, self.tol) {
                End {
                    height: z,
                    beyond: None,
                }
            } else {
                let [radius, slope] = self.cone_at(wall, *f, z).ok_or_else(unsuitable)?;
                let height = z + (self.crest - radius) / slope;
                let [a, b] = face_heights(&self.solid, face, &wall.frame);
                let far = [a, b][end];
                let beyond = 0.5 * (height + far);
                if (height - z) * out < self.tol.linear || (beyond - height) * out < 2.0 * MIN_SIZE
                {
                    return Err(unsuitable());
                }
                // Bis `beyond` schneidet das Gewinde alles bis zur Spitze weg, nach außen bis zum Rand
                // seines Kerns.
                let body = [(z, radius), (height, self.crest), (beyond, self.crest)];
                self.check_clear(wall, &body, wall.beyond(MARGIN * wall.radius))?;
                End {
                    height,
                    beyond: Some(beyond),
                }
            };
            let same = |e: &End| {
                (e.height - here.height).abs() <= self.tol.linear
                    && e.beyond.is_some() == here.beyond.is_some()
            };
            if found.as_ref().is_some_and(|e| !same(e)) {
                return Err(unsuitable());
            }
            found.get_or_insert(here);
        }
        found.ok_or_else(unsuitable)
    }

    /// Bringt die Kegel an den Enden in die Lage, die sie nach dem Versetzen der Wand hätten: Eine
    /// Fase wandert mit. Wird die Wand an einem Kegel kürzer, reicht er danach bis zum Radius der
    /// Spitze, und die Wand endet an einer Ebene.
    fn with_cones_in_place(mut self) -> Result<Self, ThreadFormError> {
        for end in 0..2 {
            let details = Details::find(&self.solid, self.tol);
            let wall = self.wall()?;
            let z = [wall.low, wall.high][end];
            let out = [-1.0, 1.0][end];
            let beside = self.beside(&wall, end);
            let Some(&cone) = beside.first() else {
                continue;
            };
            let Some([radius, slope]) = self.cone_at(&wall, cone, z) else {
                continue;
            };
            // Ein Kegel um dieselbe Achse; Stücke davon sind durch die Aussparungen getrennt.
            let same = |f: &Id<Face>| {
                self.cone_at(&wall, *f, z).is_some_and(|[r, s]| {
                    (r - radius).abs() <= self.tol.linear && (s - slope).abs() <= self.tol.angular
                })
            };
            if !beside.iter().all(same) {
                return Err(trim(""));
            }
            let gap = self.crest - radius;
            let longer = gap * slope * out > 0.0;
            let far = face_heights(&self.solid, &self.solid.faces[cone], &wall.frame)[end];
            let ring = if let Some(Detail::Chamfer { supports, .. }) = details.get(cone) {
                let Some(flat) = supports.iter().find(|f| {
                    let face = &self.solid.faces[**f];
                    wall.is_across(face, self.tol)
                }) else {
                    return Err(trim(""));
                };
                // Um `gap` verschoben, trifft der Kegel die Spitze wieder in der Höhe `z`.
                let shifted = |at: f64| (at, self.crest + slope * (at - z));
                if longer {
                    // Beiderseits etwas über den Körper hinaus.
                    let before = z - 1.5 * gap / slope;
                    ConeRing {
                        from: shifted(before),
                        to: shifted(far + out * gap.abs()),
                        step: false,
                        flat: None,
                    }
                } else {
                    ConeRing {
                        from: shifted(z),
                        to: shifted(far),
                        step: true,
                        flat: Some(flat.index()),
                    }
                }
            } else if longer {
                continue;
            } else {
                ConeRing {
                    from: (z + gap / slope, self.crest),
                    to: (z, radius),
                    step: true,
                    flat: None,
                }
            };
            // Umriss des Körpers ohne Vorsprünge im Bereich des Rings.
            let edge = radius + slope * (far - z);
            let mut body = vec![(ring.from.0, wall.radius), (z, wall.radius)];
            if ring.flat.is_some() {
                body = vec![(z, wall.radius), (far, edge)];
            } else if !ring.step {
                // Hinter der Stirn ist kein Körper mehr, dort zählt der Ring selbst.
                let behind = far + out * self.gap(&wall);
                body.extend([(behind, edge), (behind, ring.radius_at(behind)), ring.to]);
            }
            self.check_clear(&wall, &body, self.clear_of(&wall, &ring))?;
            let cut = self.carved(&wall, &beside, &ring)?;
            self = self.with(cut)?;
        }
        Ok(self)
    }

    /// Radius, bis zu dem ein Ring schneidet, der überall vor der Wand liegt.
    fn clear_of(&self, wall: &CutWall<'_>, ring: &ConeRing) -> f64 {
        let (a, b) = (ring.from.1, ring.to.1);
        let gap = (wall.radius - self.crest).abs();
        if wall.inward {
            a.min(b).min(wall.radius) - gap
        } else {
            a.max(b).max(wall.radius) + gap
        }
    }

    /// Abstand, den die Suche nach Vorsprüngen zum Körper hält, damit sie ihn selbst nicht trifft.
    fn gap(&self, wall: &CutWall<'_>) -> f64 {
        CLEARANCE.min(0.25 * (wall.radius - self.crest).abs())
    }

    /// Ein Fehler, wenn zwischen dem Umriss `body` (Höhe und Radius) und dem Radius `clear` Material
    /// steht: Es fehlte nach dem Schnitt. Was weniger als etwa [`gap`](Self::gap) vorsteht, zählt nicht.
    fn check_clear(
        &self,
        wall: &CutWall<'_>,
        body: &[(f64, f64)],
        clear: f64,
    ) -> Result<(), ThreadFormError> {
        let length = (body[body.len() - 1].0 - body[0].0).abs();
        let gap = self.gap(wall).min(0.2 * length);
        let mut failed = trim("");
        for part in GAP_PARTS {
            let found =
                self.zone(wall, body, clear, part * gap).and_then(
                    |zone| match boolean_cancellable(
                        &self.solid,
                        &zone,
                        BoolOp::Intersection,
                        self.tol,
                        self.cancel,
                    ) {
                        Err(BooleanError::EmptyResult) => Ok(false),
                        found => found.map(|_| true).map_err(from_boolean),
                    },
                );
            match found {
                Ok(false) => return Ok(()),
                Ok(true) => return Err(ThreadFormError::Protrusion),
                Err(e @ ThreadFormError::Trim(_)) => failed = e,
                Err(e) => return Err(e),
            }
        }
        Err(failed)
    }

    /// Der Raum zwischen dem Umriss `body` und dem Radius `clear`, um `gap` vom Körper abgerückt.
    ///
    /// Setzt an Fasen gleiche Schenkel (45°) voraus, wie `Detail::Chamfer` sie verlangt: An den Enden
    /// wird nur die Höhe um `gap` begrenzt, der Radius nicht nachgeführt. Bei anderen Winkeln passte
    /// die Zone an einer Fase in einer Innenecke dort nicht mehr zum Körper.
    fn zone(
        &self,
        wall: &CutWall<'_>,
        body: &[(f64, f64)],
        clear: f64,
        gap: f64,
    ) -> Result<Solid, ThreadFormError> {
        let (first, last) = (body[0].0, body[body.len() - 1].0);
        // Auch an den Enden Abstand: Dort liegen Flächen, an denen der Schnitt aufhört, etwa die
        // unter einem Kopf.
        let (low, high) = (first.min(last) + gap, first.max(last) - gap);
        let away = if wall.inward { -gap } else { gap };
        let mut line: Vec<(f64, f64)> = body
            .iter()
            .map(|&(h, r)| (r + away, h.clamp(low, high)))
            .collect();
        if last < first {
            line.reverse();
        }
        // Drehkörper unter der Linie; `over` steht er oben und unten über.
        let under = |line: &[(f64, f64)], over: f64| {
            let (a, b) = (line[0].0, line[line.len() - 1].0);
            let mut points = vec![(0.0, low - over), (a, low - over)];
            if over > 0.0 {
                points.push((a, low));
            }
            points.extend(&line[1..line.len() - 1]);
            if over > 0.0 {
                points.push((b, high));
            }
            points.extend([(b, high + over), (0.0, high + over)]);
            self.turned(wall, &points)
        };
        let round = [(clear, low), (clear, high)];
        let (whole, inner) = if wall.inward {
            (under(&line, 0.0)?, under(&round, 1.0)?)
        } else {
            (under(&round, 0.0)?, under(&line, 1.0)?)
        };
        boolean_cancellable(&whole, &inner, BoolOp::Difference, self.tol, self.cancel)
            .map_err(from_boolean)
    }

    /// Drehkörper um die Achse der Wand aus Punkten (Radius, Höhe), auf der Achse beginnend und endend.
    fn turned(&self, wall: &CutWall<'_>, points: &[(f64, f64)]) -> Result<Solid, ThreadFormError> {
        let low = points[0].1;
        let to = |&(r, z): &(f64, f64)| DVec2::new(r, z - low);
        let chain = ProfileLoop {
            start: to(&points[0]),
            segments: points[1..]
                .iter()
                .map(|p| Segment::Line { to: to(p) })
                .collect(),
        };
        revolve(&chain, &raised(&wall.frame, low), self.tol).map_err(trim)
    }

    /// Das Stück des Kegels `pieces`, das in Richtung der neuen Kegelfläche `new` liegt. Die Stücke sind
    /// durch Aussparungen getrennt.
    fn piece_at(&self, wall: &CutWall<'_>, pieces: &[Id<Face>], cut: &Solid, new: &Face) -> usize {
        let toward = |p: DVec3| wall.frame.to_local(p).truncate().normalize_or_zero();
        // Die Mitte einer Kante quer zur Achse liegt sicher neben den Aussparungen.
        let across = |s: &Solid, f: &Face, n: u32| -> Vec<Vec<DVec2>> {
            let edges = f.outer.half_edges.iter().map(|he| &s.edges[he.edge]);
            edges
                .map(|e| points(e, n))
                .filter(|p| {
                    let z = |p: DVec3| wall.frame.to_local(p).z;
                    p.iter().all(|q| (z(*q) - z(p[0])).abs() <= NURBS_EDGE_TOL)
                })
                .map(|p| p.into_iter().map(toward).collect())
                .collect()
        };
        let mid = across(cut, new, 2).first().map_or(DVec2::ZERO, |p| p[1]);
        let near = |f: &Id<Face>| {
            let edges = across(&self.solid, &self.solid.faces[*f], SAMPLES);
            let near = edges.iter().flatten().map(|p| p.dot(mid));
            near.fold(-1.0, f64::max)
        };
        let best = pieces.iter().max_by(|a, b| near(a).total_cmp(&near(b)));
        best.map_or(self.face, |f| *f).index()
    }

    /// Zieht den Ring ab. Seine Kegelfläche gilt als Fortsetzung der Stücke `cones`. Träfe er anderes
    /// Material als das am Kegel, ist es ein Fehler.
    fn carved(
        &self,
        wall: &CutWall<'_>,
        cones: &[Id<Face>],
        ring: &ConeRing,
    ) -> Result<Solid, ThreadFormError> {
        let mut marked = self.solid.clone();
        mark(&mut marked, |i, _| Some(provisional(OWN, i)));
        let height = |f: &Face| wall.frame.to_local(f.surface.frame().origin).z;
        let is_at = |f: &Face, z: f64| {
            wall.is_across(f, self.tol) && (height(f) - z).abs() <= self.tol.linear
        };
        let mut tool = self.ring(wall, ring)?;
        for id in tool.faces.iter().map(|(id, _)| id).collect::<Vec<_>>() {
            let face = &mut tool.faces[id];
            face.tag = Some(match ring.flat {
                _ if matches!(face.surface, Surface::Cone { .. }) => provisional(CUT, 1),
                Some(flat) if is_at(face, ring.to.0) => provisional(OWN, flat),
                _ => provisional(CUT, 0),
            });
        }
        let mut cut =
            boolean_cancellable(&marked, &tool, BoolOp::Difference, self.tol, self.cancel)
                .map_err(from_boolean)?;
        for id in cut.faces.iter().map(|(id, _)| id).collect::<Vec<_>>() {
            if cut.faces[id].tag == Some(provisional(CUT, 1)) {
                let piece = self.piece_at(wall, cones, &cut, &cut.faces[id]);
                cut.faces[id].tag = Some(provisional(OWN, piece));
            }
        }
        let cut = rejoined(cut, self.tol);
        let clean = cut
            .faces
            .iter()
            .all(|(_, f)| own_index(f).is_some() || ring.step && is_at(f, ring.from.0));
        if clean { Ok(cut) } else { Err(trim("")) }
    }

    /// Ring um die Achse mit kegliger Seite zum Material und gerader Seite davor.
    fn ring(&self, wall: &CutWall<'_>, ring: &ConeRing) -> Result<Solid, ThreadFormError> {
        let (from, to) = (ring.from, ring.to);
        let [(low, a), (high, b)] = if from.0 < to.0 {
            [from, to]
        } else {
            [to, from]
        };
        let clear = self.clear_of(wall, ring);
        let cone = self.turned(wall, &[(0.0, low), (a, low), (b, high), (0.0, high)])?;
        // Was innen wegkommt, steht oben und unten über.
        let far = if wall.inward { high - low } else { 0.0 };
        let round = self.turned(
            wall,
            &[
                (0.0, low - far),
                (clear, low - far),
                (clear, high + far),
                (0.0, high + far),
            ],
        )?;
        let (whole, inside) = if wall.inward {
            (cone, round)
        } else {
            (round, cone)
        };
        boolean_cancellable(&whole, &inside, BoolOp::Difference, self.tol, self.cancel)
            .map_err(from_boolean)
    }
}

/// Ring, der einen Kegel am Ende der Wand auf seine neue Lage schneidet.
struct ConeRing {
    /// Höhe und Radius am Ende zur Wand hin.
    from: (f64, f64),
    /// Dasselbe auf der anderen Seite.
    to: (f64, f64),
    /// Bleibt bei `from` eine Stufe zur Wand stehen?
    step: bool,
    /// Ebene des Körpers, die der Ring bei `to` fortsetzt.
    flat: Option<usize>,
}

impl ConeRing {
    /// Radius der kegligen Seite in der Höhe `z`.
    fn radius_at(&self, z: f64) -> f64 {
        let ((z0, r0), (z1, r1)) = (self.from, self.to);
        r0 + (r1 - r0) * (z - z0) / (z1 - z0)
    }
}
