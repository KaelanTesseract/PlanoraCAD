//! Flächen teilen (Teilprojekt 13, Etappe 3): Schnittkurven in die gewählten Flächen prägen, ohne
//! den Körper zu verändern. Alle Stücke behalten die Marke der alten Fläche.

use super::cutter::{Cutter, reach_past};
use super::error::FaceOpError;
use super::free_split::lengthened;
use crate::boolean::budget;
use crate::boolean::{
    Class, Containment, FaceGeom, PairKind, Piece, Region, Seg, Side, face_geom, mutual_sections,
    point_in_face, seam_segments, seg_intersections, select_piece, sew, split_face,
};
use crate::geometry::Curve;
use crate::ids::Id;
use crate::topology::{Face, Solid};
use crate::validate::validate_with;
use crate::{BoolOp, BooleanError};
use planora_i18n::tr;
use planora_math::{DVec3, Tolerance};
use std::sync::atomic::AtomicBool;

/// Womit Flächen geteilt werden.
#[derive(Clone, Debug)]
pub enum FaceCutter<'a> {
    /// Schnitt mit dem Werkzeug; `extend` verlängert es.
    Surface { cutter: Cutter<'a>, extend: bool },
    /// Kurven, die schon auf den Flächen liegen (Projektion entlang Vektor, nächster Punkt).
    Curves(Vec<Seg>),
}

/// Der geteilte Körper.
#[derive(Clone, Debug)]
pub struct FacesSplit {
    pub solid: Solid,
    /// Zahl der Flächen, die wirklich geteilt wurden. 0: Das Werkzeug liegt genau auf dem Rand.
    pub changed: usize,
    /// Je Fläche von `solid`, in dessen Reihenfolge: die alte Fläche, aus der sie stammt.
    pub from: Vec<Id<Face>>,
}

/// Teilt die Flächen mit allen Werkzeugen nacheinander. Trifft ein Werkzeug keine der Flächen:
/// [`FaceOpError::NoIntersection`]; träfe es nur verlängert: [`FaceOpError::ToolTooShort`].
pub fn split_faces(
    solid: &Solid,
    faces: &[Id<Face>],
    cutters: &[FaceCutter<'_>],
    tol: &Tolerance,
    cancel: Option<&AtomicBool>,
) -> Result<FacesSplit, FaceOpError> {
    if faces.iter().any(|f| solid.faces.get(*f).is_none()) {
        let text = tr!("kernel-face-op-unknown-face");
        return Err(FaceOpError::Unsupported(text));
    }
    let _scope = budget::Scope::start(None, cancel);
    let mut work = Work {
        solid: solid.clone(),
        chosen: solid
            .faces
            .iter()
            .map(|(id, _)| faces.contains(&id))
            .collect(),
        from: solid.faces.iter().map(|(id, _)| id).collect(),
        changed: 0,
        tol,
    };
    for c in cutters {
        budget::check()?;
        match c {
            FaceCutter::Curves(curves) => {
                let curves = without_crossings(curves, tol);
                work.apply(&|g, _| on_face(g, &curves, tol))?;
            }
            FaceCutter::Surface { cutter, extend } => {
                if let Some(sheet) = cutter.free_face() {
                    let reach = reach_past(&work.solid, &sheet, tol);
                    let long = extend.then(|| lengthened(&sheet, reach)).flatten();
                    let covers = |s: &Seg| {
                        let at = |i| point_in_face(&sheet, s.at(f64::from(i) / 8.0), tol);
                        *extend || (0..=8).all(|i| at(i) != Containment::Outside)
                    };
                    work.cut_with(&covers, &[long.unwrap_or(sheet.clone())])?;
                    continue;
                }
                let tool = cutter.fill(&work.solid, tol)?;
                let all = |_: &Seg| true;
                let covered = |s: &Seg| tool.covers(s, tol);
                let drawn = tool.cutting_faces(false);
                let long = tool.cutting_faces(true);
                if *extend {
                    work.cut_with(&all, &long)?;
                    continue;
                }
                match work.cut_with(&covered, &drawn) {
                    Err(FaceOpError::NoIntersection) => {
                        work.cut_with(&all, &long)?;
                        return Err(FaceOpError::ToolTooShort);
                    }
                    other => other?,
                }
            }
        }
    }
    if work.changed > 0 {
        validate_with(&work.solid, tol)
            .map_err(|e| FaceOpError::Boolean(BooleanError::ResultInvalid(e.to_string())))?;
    }
    Ok(FacesSplit {
        solid: work.solid,
        changed: work.changed,
        from: work.from,
    })
}

struct Work<'t> {
    solid: Solid,
    /// Je Fläche (in der Reihenfolge des Körpers): gewählt oder Stück einer gewählten?
    chosen: Vec<bool>,
    /// Je Fläche die alte Fläche, aus der sie stammt.
    from: Vec<Id<Face>>,
    changed: usize,
    tol: &'t Tolerance,
}

/// Schnittstücke in einer Fläche; `touching`: Das Werkzeug liegt auf ihrem Rand.
struct Marks {
    sections: Vec<Seg>,
    touching: bool,
}

impl Work<'_> {
    fn cut_with(
        &mut self,
        covers: &dyn Fn(&Seg) -> bool,
        cut: &[FaceGeom],
    ) -> Result<(), FaceOpError> {
        let tol = self.tol;
        self.apply(&|g, _| {
            let mut list = vec![g.clone()];
            list.extend(cut.iter().cloned());
            let kind = |i: usize, _: usize| match i {
                0 => PairKind::Any,
                _ => PairKind::Apart,
            };
            let mut sections = mutual_sections(&list, &kind, tol)?.swap_remove(0);
            sections.retain(covers);
            let on_tool = |p: DVec3| cut.iter().any(|c| on(c, p, tol));
            let touching = g
                .loops
                .iter()
                .flatten()
                .any(|s| [0.0, 0.5, 1.0].iter().all(|f| on_tool(s.at(*f))));
            Ok(Marks {
                sections: joined(sections, g, tol),
                touching,
            })
        })
    }

    fn apply(
        &mut self,
        marks: &dyn Fn(&FaceGeom, usize) -> Result<Marks, FaceOpError>,
    ) -> Result<(), FaceOpError> {
        let mut pieces: Vec<Piece> = Vec::new();
        let mut chosen = Vec::new();
        let mut from = Vec::new();
        let (mut changed, mut met) = (0, false);
        for (i, (id, _)) in self.solid.faces.iter().enumerate() {
            budget::check()?;
            let g = face_geom(&self.solid, id);
            let mut sections = Vec::new();
            if self.chosen[i] {
                let m = marks(&g, i)?;
                met |= m.touching || !m.sections.is_empty();
                sections = m.sections;
            }
            let regions = split_face(&g, &sections, self.tol)?;
            changed += usize::from(regions.len() > 1);
            for r in regions {
                pieces.extend(kept(&g, r));
                chosen.push(self.chosen[i]);
                from.push(self.from[i]);
            }
        }
        if !met {
            return Err(FaceOpError::NoIntersection);
        }
        if changed == 0 {
            return Ok(());
        }
        let solid = sew(pieces, self.tol)?;
        if solid.faces.len() != chosen.len() {
            return Err(BooleanError::NotClosed.into());
        }
        self.solid = solid;
        self.chosen = chosen;
        self.from = from;
        self.changed += changed;
        Ok(())
    }
}

/// Das Stück, unverändert übernommen.
fn kept(g: &FaceGeom, r: Region) -> Option<Piece> {
    select_piece(BoolOp::Union, Side::A, Class::Outside, g, r)
}

/// Liegt `p` auf der Fläche samt Rand?
fn on(g: &FaceGeom, p: DVec3, tol: &Tolerance) -> bool {
    let (u, v) = g.surface.project(p);
    g.surface.point(u, v).distance(p) <= tol.linear * 10.0
        && point_in_face(g, p, tol) != Containment::Outside
}

/// Teile der fertigen Kurven, die in der Fläche liegen.
fn on_face(g: &FaceGeom, curves: &[Seg], tol: &Tolerance) -> Result<Marks, FaceOpError> {
    let edges: Vec<Seg> = g.loops.iter().flatten().cloned().collect();
    let seams = seam_segments(g, &edges, tol);
    let mut inside = Vec::new();
    let mut touching = false;
    for c in curves {
        let mut stops = vec![0.0, 1.0];
        for e in g.loops.iter().flatten() {
            stops.extend(seg_intersections(c, e, tol).iter().map(|x| x.0));
        }
        for part in cut_at(c, stops, tol) {
            // Eine Naht ist keine Kante: Dort trennt die Kurve wie überall sonst.
            let on_edge = |p: DVec3| {
                let near = |e: &&Seg| e.closest(p).1 <= tol.linear * 10.0;
                let seam = seams.iter().any(|e| near(&e));
                !seam && g.loops.iter().flatten().any(|e| near(&e))
            };
            let probes = [0.25, 0.5, 0.75].map(|f| part.at(f));
            if probes.iter().all(|p| on_edge(*p)) {
                touching = true;
            } else if probes.iter().all(|p| on(g, *p, tol)) {
                inside.push(part);
            }
        }
    }
    Ok(Marks {
        sections: joined(inside, g, tol),
        touching,
    })
}

/// Zerlegt `c` an den Bruchteilen `stops`.
fn cut_at(c: &Seg, mut stops: Vec<f64>, tol: &Tolerance) -> Vec<Seg> {
    stops.sort_by(f64::total_cmp);
    stops
        .windows(2)
        .map(|w| c.sub(w[0], w[1]))
        .filter(|s| s.length() > tol.linear * 4.0)
        .collect()
}

/// Teilt die Kurven dort, wo sie einander kreuzen.
fn without_crossings(curves: &[Seg], tol: &Tolerance) -> Vec<Seg> {
    curves
        .iter()
        .enumerate()
        .flat_map(|(i, c)| {
            let mut stops = vec![0.0, 1.0];
            for (j, d) in curves.iter().enumerate() {
                if i != j {
                    stops.extend(seg_intersections(c, d, tol).iter().map(|x| x.0));
                }
            }
            cut_at(c, stops, tol)
        })
        .collect()
}

/// Verbindet gerade Stücke, die sich ohne Knick fortsetzen: Das Ende der gezeichneten Linie gibt wie
/// in Fusion keine Ecke.
fn straightened(mut sections: Vec<Seg>, tol: &Tolerance) -> Vec<Seg> {
    while let Some((i, j, whole)) = continued(&sections, tol) {
        sections[i] = whole;
        sections.remove(j);
    }
    sections
}

/// Zwei Stücke derselben Geraden, an deren gemeinsamem Ende sonst nichts liegt, und ihre Verbindung.
fn continued(sections: &[Seg], tol: &Tolerance) -> Option<(usize, usize, Seg)> {
    let gap = tol.linear * 10.0;
    let ends = |s: &Seg| [(s.start(), s.end()), (s.end(), s.start())];
    let line = |s: &Seg| matches!(s.curve, Curve::Line { .. });
    for (i, a) in sections.iter().enumerate().filter(|(_, s)| line(s)) {
        for (j, b) in sections.iter().enumerate().skip(i + 1) {
            if !line(b) {
                continue;
            }
            for (from, meet) in ends(a) {
                for (start, to) in ends(b) {
                    let (da, db) = ((meet - from).normalize(), (to - start).normalize());
                    let alone = || {
                        let mut others = sections.iter().enumerate();
                        others.all(|(k, s)| k == i || k == j || s.closest(meet).1 > gap)
                    };
                    if meet.distance(start) <= gap && da.dot(db) > 1.0 - 1e-12 && alone() {
                        let dir = (to - from).normalize();
                        let c = Curve::Line { origin: from, dir };
                        return Some((i, j, Seg::new(c, 0.0, from.distance(to))));
                    }
                }
            }
        }
    }
    None
}

/// Lässt Stücke weg, die mit einem Ende frei in der Fläche stehen: Sie trennen nichts.
pub(super) fn joined(mut sections: Vec<Seg>, g: &FaceGeom, tol: &Tolerance) -> Vec<Seg> {
    let gap = tol.linear * 10.0;
    loop {
        let free = |i: usize, p: DVec3, other_end: DVec3| {
            let closed = p.distance(other_end) <= gap;
            let at_edge = || g.loops.iter().flatten().any(|e| e.closest(p).1 <= gap);
            let at_other = || {
                sections
                    .iter()
                    .enumerate()
                    .any(|(j, s)| j != i && s.closest(p).1 <= gap)
            };
            !(closed || at_edge() || at_other())
        };
        let loose = (0..sections.len()).find(|&i| {
            let (a, b) = (sections[i].start(), sections[i].end());
            free(i, a, b) || free(i, b, a)
        });
        match loose {
            Some(i) => drop(sections.remove(i)),
            None => return straightened(sections, tol),
        }
    }
}
