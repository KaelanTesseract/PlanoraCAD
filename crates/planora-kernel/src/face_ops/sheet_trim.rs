//! Einen Körper an einem Flächenstück abschneiden (Bohrung „Bis“ an Torus und Freiform): Das Stück
//! wird selbst zum Deckel. Einen Hilfskörper hinter ihm braucht es nicht; eine Freiformfläche
//! begrenzt für sich genommen keinen.

use super::error::FaceOpError;
use super::split_faces::joined;
use crate::boolean::{
    BooleanError, Containment, FaceGeom, Location, PairKind, Piece, Region, Seg,
    check_freeform_result, interior_point, mutual_sections, pipeline_tol, point_in_face,
    reverse_loop, sew, solid_contains, solid_faces, split_face,
};
use crate::geometry::Surface;
use crate::topology::{FaceTag, Solid};
use crate::validate::validate_with;
use planora_math::{DVec3, Tolerance};

/// Ein Stück einer Fläche: `face` zählt in der Liste, aus der sie stammt.
#[derive(Clone)]
pub(super) struct Part {
    pub(super) face: usize,
    pub(super) region: Region,
    /// Je Randstück, ob es auf dem Schnitt liegt.
    pub(super) edges: Vec<(Seg, bool)>,
}

impl Part {
    /// Das Stück der Fläche `g` zum Nähen, mit `flip` umgedreht.
    pub(super) fn piece(&self, g: &FaceGeom, flip: bool, tag: Option<FaceTag>) -> Piece {
        let run = |l: &Vec<Seg>| if flip { reverse_loop(l) } else { l.clone() };
        Piece {
            surface: g.surface.clone(),
            same_sense: g.same_sense != flip,
            domain: g.domain,
            outer: run(&self.region.outer),
            holes: self.region.holes.iter().map(run).collect(),
            tag,
            source: None,
        }
    }
}

/// Zerlegt jede Fläche an ihren Schnittkurven.
pub(super) fn cut_up(
    all: &[FaceGeom],
    sections: Vec<Vec<Seg>>,
    gap: f64,
    tol: &Tolerance,
) -> Result<Vec<Part>, FaceOpError> {
    let mut parts = Vec::new();
    for (face, (g, cuts)) in all.iter().zip(sections).enumerate() {
        let cuts = joined(cuts, g, tol);
        for region in split_face(g, &cuts, tol)? {
            let rim = region.outer.iter().chain(region.holes.iter().flatten());
            let on_cut = |s: &Seg| cuts.iter().any(|c| c.closest(s.at(0.5)).1 <= gap);
            let edges = rim.map(|s| (s.clone(), on_cut(s))).collect();
            parts.push(Part {
                face,
                region,
                edges,
            });
        }
    }
    Ok(parts)
}

/// Der Teil von `body` mit der Stelle `keep` seiner Oberfläche, abgeschnitten an den Flächen `sheet`; sie
/// bekommen dort die Marke `cap`. Es zählt nur, wo ihre Außennormale zur Seite von `facing` zeigt.
/// [`FaceOpError::NoIntersection`]: Sie treffen den Körper nicht.
/// [`FaceOpError::ToolTooShort`]: Sie durchtrennen ihn nicht ganz.
pub fn trim_by_sheet(
    body: &Solid,
    sheet: &[FaceGeom],
    (keep, facing): (DVec3, DVec3),
    cap: &FaceTag,
    tol: &Tolerance,
) -> Result<Solid, FaceOpError> {
    let own = solid_faces(body);
    let count = own.len();
    let all: Vec<FaceGeom> = own.iter().chain(sheet).cloned().collect();
    let kind = |i: usize, j: usize| match (i < count) != (j < count) {
        true => PairKind::Any,
        false => PairKind::Apart,
    };
    let mut sections = mutual_sections(&all, &kind, tol)?;
    let counts = |s: &Seg| {
        let p = s.at(0.5);
        let near = |g: &&FaceGeom| {
            let (u, v) = g.surface.project(p);
            g.surface.point(u, v).distance(p)
        };
        let g = sheet
            .iter()
            .min_by(|a, b| near(a).total_cmp(&near(b)))
            .unwrap_or(&all[0]);
        let (u, v) = g.surface.project(p);
        (g.surface.normal(u, v).dot(facing) > 0.0) == g.same_sense
    };
    for cuts in &mut sections {
        cuts.retain(counts);
    }
    if sections.iter().all(Vec::is_empty) {
        return Err(FaceOpError::NoIntersection);
    }
    // Schnittkurven gekrümmter Flächen sind angenähert.
    let gap = pipeline_tol(tol, true).linear * 2.0;
    let parts = cut_up(&all, sections, gap, tol)?;
    let (body_parts, sheet_parts) = {
        let at = parts.iter().position(|p| p.face >= count);
        parts.split_at(at.unwrap_or(parts.len()))
    };

    // Von dort aus über alle Kanten, die nicht auf dem Schnitt liegen.
    let first = |p: &Part| {
        let mut loops = vec![p.region.outer.clone()];
        loops.extend(p.region.holes.iter().cloned());
        let g = FaceGeom {
            loops,
            ..all[p.face].clone()
        };
        let (u, v) = g.surface.project(keep);
        g.surface.point(u, v).distance(keep) <= tol.linear
            && point_in_face(&g, keep, tol) != Containment::Outside
    };
    let kept = reached(body_parts, &first, gap);
    if kept.len() == body_parts.len() {
        return Err(FaceOpError::ToolTooShort);
    }
    let rim: Vec<&Seg> = kept
        .iter()
        .flat_map(|p| &p.edges)
        .filter(|(_, cut)| *cut)
        .map(|(s, _)| s)
        .collect();
    // Von den Stücken am selben Rand zählt das im Körper.
    let mut inside = Vec::new();
    for (i, p) in sheet_parts.iter().enumerate() {
        let touches = p
            .edges
            .iter()
            .any(|(s, _)| rim.iter().any(|r| same(s, r, gap)));
        let probe = || interior_point(&all[p.face], &p.region, tol);
        if touches
            && let Some(at) = probe()
            && solid_contains(&own, at, tol)? == Location::Inside
        {
            inside.push(i);
        }
    }
    let index = |p: &Part| {
        let at = sheet_parts.iter().position(|q| std::ptr::eq(p, q));
        at.is_some_and(|i| inside.contains(&i))
    };
    let caps = reached(sheet_parts, &index, gap);
    if caps.is_empty() {
        return Err(FaceOpError::ToolTooShort);
    }
    // Der Deckel läuft gegen den Rand des Körpers. Läuft er mit, zeigt seine Fläche falsch herum.
    let mut caps_edges = caps.iter().flat_map(|p| &p.edges);
    let turned = caps_edges.any(|(s, _)| {
        rim.iter()
            .any(|r| same(s, r, gap) && s.at(0.25).distance(r.at(0.25)) <= gap)
    });

    let piece = |p: &Part, flip, tag| p.piece(&all[p.face], flip, tag);
    let mut pieces: Vec<Piece> = kept
        .iter()
        .map(|p| piece(p, false, all[p.face].tag.clone()))
        .collect();
    pieces.extend(caps.iter().map(|p| piece(p, turned, Some(cap.clone()))));
    // Offen bleibt der Körper, wo das Flächenstück im Inneren endet.
    let solid = match sew(pieces, tol) {
        Err(BooleanError::NotClosed) => return Err(FaceOpError::ToolTooShort),
        other => other?,
    };
    validate_with(&solid, tol).map_err(|e| BooleanError::ResultInvalid(e.to_string()))?;
    let free = |g: &FaceGeom| matches!(g.surface, Surface::Nurbs(_));
    if sheet.iter().any(free) {
        check_freeform_result(&solid, tol)?;
    }
    Ok(solid)
}

/// Dieselbe Strecke, gleich in welcher Richtung?
pub(super) fn same(a: &Seg, b: &Seg, gap: f64) -> bool {
    let along = |f: &dyn Fn(f64) -> f64| {
        [0.0, 0.25, 0.75, 1.0]
            .iter()
            .all(|&t| a.at(t).distance(b.at(f(t))) <= gap)
    };
    along(&|t| t) || along(&|t| 1.0 - t)
}

/// Alle Stücke, die man von denen in `first` über Kanten abseits des Schnitts erreicht.
pub(super) fn reached<'p>(
    parts: &'p [Part],
    first: &dyn Fn(&Part) -> bool,
    gap: f64,
) -> Vec<&'p Part> {
    let mut seen: Vec<bool> = parts.iter().map(first).collect();
    let mut open: Vec<usize> = (0..parts.len()).filter(|&i| seen[i]).collect();
    while let Some(i) = open.pop() {
        for (j, q) in parts.iter().enumerate() {
            let inner = |p: &'p Part| p.edges.iter().filter(|(_, cut)| !cut).map(|(s, _)| s);
            if !seen[j] && inner(&parts[i]).any(|a| inner(q).any(|b| same(a, b, gap))) {
                seen[j] = true;
                open.push(j);
            }
        }
    }
    parts
        .iter()
        .zip(seen)
        .filter(|(_, s)| *s)
        .map(|(p, _)| p)
        .collect()
}
