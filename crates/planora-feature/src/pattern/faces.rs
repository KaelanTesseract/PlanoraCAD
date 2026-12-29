//! Flächen anordnen und spiegeln, und „Optimiert“ für Arbeitsschritte (TP 12 E4): Flächen des
//! fertigen Körpers werden kopiert und eingesetzt ([`planora_kernel::face_ops::paste`]).

use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use planora_drawing::parts::BodyKey;
use planora_i18n::tr;
use planora_kernel::boolean::{Location, face_geom, face_probe_point, solid_contains};
use planora_kernel::face_ops::{FaceOpError, PasteTool, face_groups, paste_tool};
use planora_kernel::{AnalyticKernel, Face, FaceTag, Id, Solid, Surface, copy_role};
use planora_math::{DMat4, DVec3, Tolerance};

use super::bodies::place_number;
use super::features::{
    Action, Bench, BenchBody, Compute, Move, Moves, Play, Stock, invalid, path_of, play, plays_of,
    unsupported_reason,
};
use super::smooth::{guests, origins, smooth, thread_play, thread_steps, wall_under};
use super::step::PatternStep;
use crate::combine::{Hull, Refused, one_by_one};
use crate::compute::{Computed, visible_body};
use crate::error::FeatureError;
use crate::extrude_options::BodyOp;
use crate::face_edit::{FacePick, kernel_error};
use crate::model::{BodyRef, Document, FeatureId};
use crate::refs::find_face;

/// Die ganze Bewegung eines Exemplars.
fn whole(m: &Moves) -> DMat4 {
    m.iter().fold(DMat4::IDENTITY, |all, m| m.matrix * all)
}

/// Marke einer Fläche am Exemplar `m`.
fn marker(m: &Moves) -> impl Fn(&FaceTag) -> FaceTag + '_ {
    |t| {
        m.iter().fold(t.clone(), |t, m| FaceTag {
            role: copy_role(&t.role, m.place, t.origin),
            origin: m.id.0,
        })
    }
}

/// Flächen eines Körpers, so wie er vor der Anordnung aussieht.
pub(super) struct FaceSource {
    solid: Solid,
    key: BodyKey,
    body: BodyRef,
    faces: Vec<Id<Face>>,
}

impl FaceSource {
    /// Ein Schritt, der die Flächen an alle Lagen `at` kopiert. Verändert wird nur ihr Körper.
    fn play(self, step: FeatureId, at: &[Move]) -> Play {
        Play {
            step,
            changed: vec![self.key],
            action: Action::Paste {
                source: Arc::new(self),
                moves: at.iter().map(|m| vec![m.clone()]).collect(),
            },
        }
    }

    /// Läge die Spitze eines Kegellochs an der Lage `motion` im Material von `body`? Der Kegel
    /// endet dort, bevor er die Oberfläche erreicht; das Einsetzen kann das nur mit einem ganzen Kegel (M-F3).
    fn tip_in(&self, body: &Solid, motion: &DMat4, tol: &Tolerance) -> bool {
        let tip = |f: &Id<Face>| {
            let face = &self.solid.faces[*f];
            let Surface::Cone {
                frame,
                radius,
                slope,
            } = &face.surface
            else {
                return None;
            };
            let (u, v) = (0.0, 0.0);
            let p = face.surface.point(u, v);
            let out = face.surface.normal(u, v) * if face.same_sense { 1.0 } else { -1.0 };
            let across = (p - frame.origin).reject_from_normalized(frame.z);
            let hole = out.dot(across) < 0.0 && slope.abs() > tol.angular;
            hole.then(|| frame.origin - frame.z * (radius / slope))
        };
        let mut tips = self.faces.iter().filter_map(tip).peekable();
        if tips.peek().is_none() {
            return false;
        }
        let ids = body.faces.iter().map(|(id, _)| id);
        let geoms: Vec<_> = ids.map(|id| face_geom(body, id)).collect();
        tips.any(|t| {
            let there = solid_contains(&geoms, motion.transform_point3(t), tol);
            there == Ok(Location::Inside)
        })
    }
}

fn moves_of(id: FeatureId, steps: Arc<[FeatureId]>, places: &[(usize, DMat4)]) -> Moves {
    let one = |(place, matrix): &(usize, DMat4)| Move {
        id,
        place: *place,
        matrix: *matrix,
        compute: Compute::Optimized,
        steps: steps.clone(),
    };
    places.iter().map(one).collect()
}

/// Die gewählten Flächen an jeder Lage, je Körper ein Schritt.
pub(super) fn face_plays(
    doc: &Document,
    kernel: &AnalyticKernel,
    id: FeatureId,
    picks: &[FacePick],
    places: &[(usize, DMat4)],
    visible: &[BodyRef],
    cancel: Option<&AtomicBool>,
) -> Result<Vec<Play>, FeatureError> {
    let at = moves_of(id, Arc::new([]), places);
    let mut threads = Vec::new();
    thread_steps(doc, &origins(picks), &mut threads);
    if !threads.is_empty()
        && let Some(flat) = smooth(doc, id, cancel)?
        && let Some(plays) = smooth_face_plays(doc, &flat, id, picks, places, &threads, cancel)?
    {
        return Ok(plays);
    }
    let one = |pick: &FacePick| {
        let faces = picked(doc, visible, pick, &kernel.tolerance)?;
        let source = FaceSource {
            solid: visible_body(doc, visible, pick.body)?.clone(),
            key: doc.body_key(pick.body),
            body: pick.body,
            faces,
        };
        Ok(source.play(id, &at))
    };
    picks.iter().map(one).collect()
}

/// [`face_plays`] mit den glatten Wänden aus `flat`, danach die Gewinde der Schritte `threads`.
/// `None`, wenn sich eine Fläche dort nicht wiederfindet.
fn smooth_face_plays(
    doc: &Document,
    flat: &Document,
    id: FeatureId,
    picks: &[FacePick],
    places: &[(usize, DMat4)],
    threads: &[FeatureId],
    cancel: Option<&AtomicBool>,
) -> Result<Option<Vec<Play>>, FeatureError> {
    let at = moves_of(id, Arc::new([]), places);
    let mut out = Vec::new();
    let mut own = threads.to_vec();
    for pick in picks {
        let Some(solid) = flat.body(pick.body) else {
            return Ok(None);
        };
        let mut faces = Vec::new();
        for r in &pick.faces {
            let found = find_face(&[solid], r, &doc.kernel.tolerance);
            let Some(face) = found.map(|f| f.face).ok().or_else(|| wall_under(solid, r)) else {
                return Ok(None);
            };
            if !faces.contains(&face) {
                own.extend(solid.faces[face].tag.as_ref().map(|t| FeatureId(t.origin)));
                faces.push(face);
            }
        }
        let source = FaceSource {
            solid: solid.clone(),
            key: doc.body_key(pick.body),
            body: pick.body,
            faces,
        };
        out.push(source.play(id, &at));
    }
    let at = moves_of(id, own.into(), places);
    let keys: Vec<BodyKey> = picks.iter().map(|p| doc.body_key(p.body)).collect();
    // Über die Schritte der gewählten Flächen: Eine Kopie bringt ihren Weg vom Original mit.
    for mut play in thread_plays(doc, &origins(picks), cancel)? {
        play.changed.clone_from(&keys);
        out.push(play.at_each(&at));
    }
    Ok(Some(out))
}

/// Die Gewinde der Schritte `steps`, auch in Anordnungen.
fn thread_plays(
    doc: &Document,
    steps: &[FeatureId],
    cancel: Option<&AtomicBool>,
) -> Result<Vec<Play>, FeatureError> {
    let mut out = Vec::new();
    for step in steps {
        let mut leaves = Vec::new();
        thread_steps(doc, &[*step], &mut leaves);
        if !leaves.is_empty() {
            let all = plays_of(doc, &doc.kernel, *step, cancel)?;
            out.extend(
                all.into_iter()
                    .filter(|p| matches!(p.action, Action::Thread { .. })),
            );
        }
    }
    Ok(out)
}

fn picked(
    doc: &Document,
    visible: &[BodyRef],
    pick: &FacePick,
    tol: &Tolerance,
) -> Result<Vec<Id<Face>>, FeatureError> {
    let solid = visible_body(doc, visible, pick.body)?;
    let mut out = Vec::with_capacity(pick.faces.len());
    for r in &pick.faces {
        let face = find_face(&[solid], r, tol)?.face;
        if !out.contains(&face) {
            out.push(face);
        }
    }
    Ok(out)
}

/// `faces` und alle Flächen mit gleicher Marke auf derselben Trägerfläche: die Stücke einer
/// geteilten Fläche.
fn with_pieces(solid: &Solid, faces: &[Id<Face>], tol: &Tolerance) -> Vec<Id<Face>> {
    let mut out = faces.to_vec();
    for f in faces {
        let face = &solid.faces[*f];
        let Some(tag) = &face.tag else { continue };
        for g in solid.faces_with_tag(tag) {
            let on_same = || {
                let p = face_probe_point(solid, g, tol)?;
                let (u, v) = face.surface.project(p);
                Some(face.surface.point(u, v).distance(p) <= tol.linear * 10.0)
            };
            if !out.contains(&g) && on_same() == Some(true) {
                out.push(g);
            }
        }
    }
    out
}

/// „Optimiert“: alles, was am fertigen Körper von den Schritten `steps` stammt.
pub(super) fn optimized_plays(
    doc: &Document,
    id: FeatureId,
    steps: &Arc<[FeatureId]>,
    places: &[(usize, DMat4)],
    cancel: Option<&AtomicBool>,
) -> Result<Vec<Play>, FeatureError> {
    for step in steps.iter() {
        let f = doc.feature(*step).ok_or(FeatureError::UnknownFeature)?;
        if let Some(reason) = unsupported_reason(&f.kind) {
            return Err(invalid(reason));
        }
    }
    let at = moves_of(id, steps.clone(), places);
    let until = doc.index_of(id).unwrap_or(doc.features.len());
    let mut threads = Vec::new();
    thread_steps(doc, steps, &mut threads);
    let guests = guests(doc, id, steps);
    threads.extend(
        guests
            .iter()
            .filter(|g| !threads.contains(g))
            .copied()
            .collect::<Vec<_>>(),
    );
    let flat = if threads.is_empty() {
        None
    } else {
        smooth(doc, id, cancel)?
    };
    let with_threads = flat.is_some();
    let real = doc;
    let doc = flat.as_ref().unwrap_or(doc);
    let mut out = Vec::new();
    for r in doc.visible_at(until) {
        let Some(solid) = doc.body(r) else {
            continue;
        };
        let own = |f: &Face| {
            let origin = f.tag.as_ref().map(|t| FeatureId(t.origin));
            origin.is_some_and(|o| steps.contains(&o))
        };
        let faces: Vec<_> = solid.faces.iter().filter(|(_, f)| own(f)).collect();
        if faces.is_empty() {
            continue;
        }
        let source = FaceSource {
            faces: faces.into_iter().map(|(n, _)| n).collect(),
            solid: solid.clone(),
            key: doc.body_key(r),
            body: r,
        };
        out.push(source.play(id, &at));
    }
    if out.is_empty() {
        return Err(invalid(tr!("pattern-error-no-faces")));
    }
    if with_threads {
        let keys: Vec<BodyKey> = out.iter().flat_map(|p| p.changed.clone()).collect();
        let mut after = thread_plays(real, steps, cancel)?;
        for step in guests {
            after.extend(thread_play(real, step)?);
        }
        for mut play in after {
            play.changed.clone_from(&keys);
            out.push(play.at_each(&at));
        }
    }
    Ok(out)
}

/// Kopiert die gewählten Flächen an die Lagen `places`.
pub(super) fn repeat_faces(
    doc: &Document,
    kernel: &AnalyticKernel,
    id: FeatureId,
    picks: &[FacePick],
    places: &[(usize, DMat4)],
    visible: &[BodyRef],
    cancel: Option<&AtomicBool>,
) -> Result<Computed, FeatureError> {
    let plays = face_plays(doc, kernel, id, picks, places, visible, cancel)?;
    let compute = Compute::Optimized;
    let idle = places.is_empty();
    play(doc, kernel, id, compute, plays, idle, visible, cancel)
}

/// Hülle der gewählten Flächen.
pub fn faces_box(doc: &Document, picks: &[FacePick]) -> Option<(DVec3, DVec3)> {
    let tol = &doc.kernel.tolerance;
    let boxes = picks.iter().flat_map(|p| {
        let solid = doc.body(p.body);
        let faces = solid.map(|s| {
            let found = p.faces.iter().filter_map(|r| find_face(&[s], r, tol).ok());
            found.map(|f| planora_kernel::bounds::face_bounds(s, f.face, tol))
        });
        faces.into_iter().flatten()
    });
    boxes.reduce(|(a, b), (c, d)| (a.min(c), b.max(d)))
}

impl PatternStep {
    /// Die nicht abgewählten Lagen für Flächen, ohne Original.
    pub(super) fn face_places(
        &self,
        doc: &Document,
        kernel: &AnalyticKernel,
        solids: &[&Solid],
        picks: &[FacePick],
    ) -> Result<Vec<(usize, DMat4)>, FeatureError> {
        let middle = || faces_box(doc, picks).map_or(DVec3::ZERO, |(lo, hi)| (lo + hi) * 0.5);
        let motions = self
            .layout
            .motions(doc, solids, &kernel.tolerance, middle)?;
        let copies = motions.into_iter().filter(|(at, _)| self.is_copy(at));
        Ok(copies.map(|(at, m)| (place_number(at), m)).collect())
    }
}

impl Bench<'_> {
    pub(super) fn paste(
        &mut self,
        source: &FaceSource,
        moves: &[Moves],
        changed: &[BodyKey],
    ) -> Result<(), FeatureError> {
        let tol = self.kernel.tolerance;
        let places: Vec<DMat4> = moves.iter().map(whole).collect();
        let tools = |faces: &[Id<Face>]| -> Result<Vec<PasteTool>, FaceOpError> {
            face_groups(&source.solid, faces)
                .iter()
                .map(|g| paste_tool(&source.solid, g, &places, &tol))
                .collect()
        };
        // Bilden die gefundenen Flächen keine Form, kann ein früherer Schritt eine davon nach der
        // Wahl geteilt haben: Dann gehören alle ihre Stücke dazu.
        let tools = tools(&source.faces).or_else(|e| {
            let all = with_pieces(&source.solid, &source.faces, &tol);
            if matches!(e, FaceOpError::NotPatternable) && all.len() > source.faces.len() {
                tools(&all).map_err(|_| e)
            } else {
                Err(e)
            }
        });
        let tools = tools.map_err(kernel_error)?;
        let alone = |t: &PasteTool| t.whole().is_some() || t.rounds_rims();
        let bulk = !one_by_one() && !tools.iter().any(alone);
        // Lagen, die zusammen dran sind; geht es nicht glatt, halbiert, am Ende einzeln.
        let size = if bulk { moves.len() } else { 1 };
        let ranges = (0..moves.len()).step_by(size.max(1));
        let mut ranges: Vec<_> = ranges.map(|a| a..(a + size).min(moves.len())).collect();
        ranges.reverse();
        while let Some(range) = ranges.pop() {
            if range.len() > 1 {
                if !self.paste_together(source, &tools, &moves[range.clone()], changed) {
                    let mid = range.start + range.len() / 2;
                    ranges.extend([mid..range.end, range.start..mid]);
                }
                continue;
            }
            let (m, matrix) = (&moves[range.start], &places[range.start]);
            let mark = marker(m);
            for tool in &tools {
                if let Some(copy) = tool.whole_at(matrix, &mark) {
                    let key = self.copy_key(source.key, m);
                    let stock = Stock::Copied(source.key, path_of(m));
                    self.add(copy.map_err(kernel_error)?, key, stock, Some(source.body));
                    continue;
                }
                let with = self.bodies.iter().filter(|b| Self::takes_part(b, changed));
                let with: Vec<BodyRef> = with.map(|b| b.handle).collect();
                let mut fits = false;
                for handle in &with {
                    fits |= self.paste_into(*handle, tool, matrix, &mark)?;
                }
                if !fits {
                    let there = |b: &&BenchBody| with.contains(&b.handle);
                    let mut there = self.bodies.iter().filter(there);
                    self.tips += usize::from(there.any(|b| source.tip_in(&b.solid, matrix, &tol)));
                }
            }
        }
        Ok(())
    }

    /// Schneidet die Exemplare an den Lagen `moves` in einem Zug aus. `false`, und nichts ist
    /// geändert, wenn sie sich treffen könnten, eines nicht nur schneidet oder sich die Zahl der
    /// Körper ändert: Dann hängt das Ergebnis an der Reihenfolge.
    fn paste_together(
        &mut self,
        source: &FaceSource,
        tools: &[PasteTool],
        moves: &[Moves],
        changed: &[BodyKey],
    ) -> bool {
        let tol = self.kernel.tolerance;
        let with = self.bodies.iter().filter(|b| Self::takes_part(b, changed));
        let with: Vec<BodyRef> = with.map(|b| b.handle).collect();
        let solid_of = |bodies: &[BenchBody], h: &BodyRef| {
            let mut bodies = bodies.iter();
            bodies.find(|b| b.handle == *h).map(|b| b.solid.clone())
        };
        let (mut cuts, mut missed, mut tips) = (Vec::new(), Vec::new(), 0);
        let mut hulls: Vec<Vec<Hull>> = vec![Vec::new(); with.len()];
        let mut solids = Vec::with_capacity(with.len());
        for h in &with {
            let Some(s) = solid_of(&self.bodies, h) else {
                return false;
            };
            solids.push(s);
            cuts.push(Vec::new());
        }
        for m in moves {
            let (matrix, mark) = (whole(m), marker(m));
            for tool in tools {
                let mut fits = false;
                for (n, solid) in solids.iter().enumerate() {
                    match tool.fit(solid, &matrix, &mark, &tol) {
                        Ok(Some(fit)) if fit.cut => {
                            let own = fit.tools.iter().map(|t| Hull::of(self.doc, self.kernel, t));
                            let Ok(own) = own.collect::<Result<Vec<_>, _>>() else {
                                return false;
                            };
                            if own.iter().any(|a| hulls[n].iter().any(|b| a.meets(b))) {
                                return false;
                            }
                            hulls[n].extend(own);
                            cuts[n].extend(fit.tools);
                            fits = true;
                        }
                        Ok(None) => missed.push((n, tool, m)),
                        _ => return false,
                    }
                }
                if !fits && solids.iter().any(|s| source.tip_in(s, &matrix, &tol)) {
                    tips += 1;
                    missed.extend((0..with.len()).map(|n| (n, tool, m)));
                }
            }
        }
        let before = self.bodies.clone();
        let mut same = true;
        for (h, tools) in with.iter().zip(cuts) {
            if !tools.is_empty() {
                let done = self.apply_to(BodyOp::Cut, true, Refused::Error, tools, &[*h]);
                same &= done.is_ok() && self.bodies.len() == before.len();
            }
        }
        // Wo eines nicht passte, darf es auch neben den Ausschnitten der anderen nicht passen.
        same = same
            && missed.iter().all(|(n, tool, m)| {
                let (matrix, mark) = (whole(m), marker(m));
                let tip = |s: &Solid| source.tip_in(s, &matrix, &tol);
                solid_of(&self.bodies, &with[*n]).is_some_and(|s| {
                    matches!(tool.fit(&s, &matrix, &mark, &tol), Ok(None))
                        && tip(&s) == tip(&solids[*n])
                })
            });
        if same {
            self.tips += tips;
        } else {
            self.bodies = before;
        }
        same
    }

    /// Setzt ein Exemplar in den Körper `handle` ein, falls es dort passt. Hat es gepasst?
    fn paste_into(
        &mut self,
        handle: BodyRef,
        tool: &PasteTool,
        matrix: &DMat4,
        mark: &dyn Fn(&FaceTag) -> FaceTag,
    ) -> Result<bool, FeatureError> {
        let tol = self.kernel.tolerance;
        let Some(body) = self.bodies.iter().find(|b| b.handle == handle) else {
            return Ok(false);
        };
        let fit = tool.fit(&body.solid, matrix, mark, &tol);
        let Some(fit) = fit.map_err(kernel_error)? else {
            return Ok(false);
        };
        let op = if fit.cut { BodyOp::Cut } else { BodyOp::Join };
        self.apply_to(op, true, Refused::Error, fit.tools, &[handle])?;
        if tool.rounds_rims() {
            for b in self.bodies.iter_mut().filter(|b| b.touched) {
                b.solid = tool
                    .round(&b.solid, matrix, mark, &tol)
                    .map_err(kernel_error)?;
            }
        }
        Ok(true)
    }
}
