//! Teilen an einer Freiformfläche (T-C16, Restpunkte 5.9). Sie begrenzt für sich genommen keinen
//! Körper; darum wird der Körper direkt am Flächenstück getrennt.

use super::error::FaceOpError;
use super::free_outline::straight;
use super::offset_fit::extended;
use super::sheet_trim::{Part, cut_up, reached, same};
use super::split_body::BodySplit;
use crate::boolean::{
    BooleanError, FaceGeom, Location, PairKind, Piece, Seg, check_freeform_result, interior_point,
    mutual_sections, pipeline_tol, reverse_loop, sew, solid_contains, solid_faces,
};
use crate::geometry::{Curve, Surface, UvRect};
use crate::lumps::split_lumps;
use crate::nurbs_surface::NurbsSurfaceData;
use crate::topology::{FaceTag, Solid};
use crate::validate::validate_with;
use planora_i18n::tr;
use planora_math::nurbs::NurbsSurface;
use planora_math::{DVec3, Tolerance};
use std::sync::Arc;

/// Anteil des letzten Stücks, um den eine freie Richtung verlängert wird, größter zuerst.
const LONGER: [f64; 4] = [0.5, 0.25, 0.1, 0.0];

/// Das Flächenstück `g` so weit verlängert, wie es geht: seine ganze Fläche, in geraden Richtungen
/// um `reach`, in krummen ein Stück natürlich weiter. `None`: Es bleibt, wie es ist.
pub(super) fn lengthened(g: &FaceGeom, reach: f64) -> Option<FaceGeom> {
    let Surface::Nurbs(d) = &g.surface else {
        return None;
    };
    let mut now = Arc::clone(d);
    let closed = (d.is_periodic_u(), d.is_periodic_v());
    let mut done = [closed.0, closed.1];
    for (i, along_v) in [(1, true), (0, false)] {
        if !done[i]
            && let Some(dir) = straight(&now, along_v)
            && let Some(long) = ruled(now.surface(), along_v, dir * reach)
            && let Ok(long) = NurbsSurfaceData::new(long, closed.0, closed.1)
        {
            now = Arc::new(long);
            done[i] = true;
        }
    }
    let ((u0, u1), (v0, v1)) = now.surface().domain();
    let ends = |knots: &[f64], (lo, hi): (f64, f64)| {
        let first = knots.iter().find(|k| **k > lo).map_or(0.0, |k| k - lo);
        let last = knots
            .iter()
            .rev()
            .find(|k| **k < hi)
            .map_or(0.0, |k| hi - k);
        (first, last)
    };
    let (a, b) = ends(now.surface().knots_u().knots(), (u0, u1));
    let (c, e) = ends(now.surface().knots_v().knots(), (v0, v1));
    // An einem Pol ist die Fläche zu Ende.
    let open = |v: f64| {
        !now.poles_v()
            .iter()
            .any(|p| (p - v).abs() < 1e-9 * (v1 - v0))
    };
    let (fu, fv) = (f64::from(!done[0]), f64::from(!done[1]));
    let (low, high) = (f64::from(open(v0)), f64::from(open(v1)));
    let long = LONGER.iter().find_map(|f| {
        let range = UvRect {
            u0: u0 - a * f * fu,
            u1: u1 + b * f * fu,
            v0: v0 - c * f * fv * low,
            v1: v1 + e * f * fv * high,
        };
        let s = extended(&now, range).ok()?;
        NurbsSurfaceData::new(s, closed.0, closed.1).ok()
    })?;
    whole(long, g)
}

/// Dieselbe Fläche, ihre geraden Linien an beiden Enden um `by` länger.
fn ruled(s: &NurbsSurface, along_v: bool, by: DVec3) -> Option<NurbsSurface> {
    let (nu, nv) = s.counts();
    let (degree, n) = if along_v {
        (s.degree_v(), nv)
    } else {
        (s.degree_u(), nu)
    };
    if (degree, n) != (1, 2) {
        return None;
    }
    let (mut control, mut weights) = (Vec::new(), Vec::new());
    for i in 0..nu {
        for j in 0..nv {
            let end = if along_v { j } else { i };
            control.push(s.control_at(i, j) + if end == 0 { -by } else { by });
            weights.push(s.weight_at(i, j));
        }
    }
    NurbsSurface::new(
        s.degree_u(),
        s.degree_v(),
        s.knots_u().knots().to_vec(),
        s.knots_v().knots().to_vec(),
        nu,
        nv,
        control,
        weights,
    )
    .ok()
}

/// Die ganze Fläche `d` als Flächenstück, sonst wie `like`.
fn whole(d: NurbsSurfaceData, like: &FaceGeom) -> Option<FaceGeom> {
    let s = d.surface();
    let ((u0, u1), (v0, v1)) = s.domain();
    let run = |c: planora_math::nurbs::NurbsCurve, back: bool| {
        let (a, b) = c.domain();
        let seg = Seg::new(Curve::nurbs(c), a, b);
        if back { seg.reversed() } else { seg }
    };
    let pole = |v: f64| d.poles_v().iter().any(|p| (p - v).abs() < 1e-9 * (v1 - v0));
    let mut ring = Vec::new();
    if !pole(v0) {
        ring.push(run(s.iso_curve_v(v0).ok()?, false));
    }
    ring.push(run(s.iso_curve_u(u1).ok()?, false));
    if !pole(v1) {
        ring.push(run(s.iso_curve_v(v1).ok()?, true));
    }
    ring.push(run(s.iso_curve_u(u0).ok()?, true));
    let ring = if like.same_sense {
        ring
    } else {
        reverse_loop(&ring)
    };
    Some(FaceGeom {
        domain: Some(UvRect { u0, u1, v0, v1 }),
        loops: vec![ring],
        surface: Surface::Nurbs(Arc::new(d)),
        ..like.clone()
    })
}

/// Teilt `body` am Flächenstück `sheet`; die Schnittflächen bekommen die Marke `cap`. Innen ist die
/// Gegenseite seiner Außennormale. [`FaceOpError::NoIntersection`]: Es liegt nicht im Körper.
/// [`FaceOpError::ToolTooShort`]: Es endet darin.
pub(super) fn split_by_sheet(
    body: &Solid,
    sheet: &FaceGeom,
    cap: &FaceTag,
    tol: &Tolerance,
) -> Result<BodySplit, FaceOpError> {
    let own = solid_faces(body);
    let count = own.len();
    let mut all = own.clone();
    all.push(sheet.clone());
    let kind = |i: usize, j: usize| match (i < count) != (j < count) {
        true => PairKind::Any,
        false => PairKind::Apart,
    };
    let sections = mutual_sections(&all, &kind, tol)?;
    let gap = pipeline_tol(tol, true).linear * 2.0;
    let parts = cut_up(&all, sections, gap, tol)?;
    let mut caps = Vec::new();
    for p in parts.iter().filter(|p| p.face == count) {
        if let Some(at) = interior_point(sheet, &p.region, tol)
            && solid_contains(&own, at, tol)? == Location::Inside
        {
            caps.push(p);
        }
    }
    if caps.is_empty() {
        return Err(FaceOpError::NoIntersection);
    }
    // Jeder Rand der Schnittfläche liegt auf dem Körper oder ist ihre eigene Naht.
    let edges: Vec<&(Seg, bool)> = caps.iter().flat_map(|p| &p.edges).collect();
    let seam = |s: &Seg| edges.iter().filter(|(o, _)| same(s, o, gap)).count() > 1;
    if edges.iter().any(|(s, cut)| !cut && !seam(s)) {
        return Err(FaceOpError::ToolTooShort);
    }
    let own_parts: Vec<Part> = parts.iter().filter(|p| p.face < count).cloned().collect();
    // Auf welcher Seite ein Stück liegt, zeigt sein Rand am Schnitt.
    let side = |p: &Part| -> Option<bool> {
        let g = &all[p.face];
        let normal = |g: &FaceGeom, at: DVec3| {
            let (u, v) = g.surface.project(at);
            g.surface.normal(u, v) * if g.same_sense { 1.0 } else { -1.0 }
        };
        let on_cap = |s: &Seg| edges.iter().any(|(o, cut)| *cut && same(s, o, gap));
        let votes = p
            .edges
            .iter()
            .filter(|(s, cut)| *cut && on_cap(s))
            .map(|(s, _)| {
                let at = s.at(0.5);
                let along = (s.at(0.51) - s.at(0.49)).normalize_or_zero();
                normal(g, at).cross(along).dot(normal(sheet, at))
            });
        let best = votes.max_by(|a, b| a.abs().total_cmp(&b.abs()))?;
        Some(best > 0.0)
    };
    let sides: Vec<Option<bool>> = own_parts.iter().map(side).collect();
    let of = |p: &Part| {
        let at = own_parts.iter().position(|q| std::ptr::eq(p, q));
        at.and_then(|i| sides[i])
    };
    let piece = |p: &Part, flip: bool| {
        let tag = (p.face == count).then(|| cap.clone());
        p.piece(&all[p.face], flip, tag.or_else(|| all[p.face].tag.clone()))
    };
    let build = |pieces: Vec<Piece>| -> Result<Solid, FaceOpError> {
        let solid = match sew(pieces, tol) {
            Err(BooleanError::NotClosed) => return Err(FaceOpError::ToolTooShort),
            other => other?,
        };
        validate_with(&solid, tol).map_err(|e| BooleanError::ResultInvalid(e.to_string()))?;
        check_freeform_result(&solid, tol)?;
        Ok(solid)
    };
    let inner = reached(&own_parts, &|p| of(p) == Some(false), gap);
    let outer = reached(&own_parts, &|p| of(p) == Some(true), gap);
    let has = |l: &[&Part], p: &Part| l.iter().any(|q| std::ptr::eq(*q, p));
    if inner.iter().any(|p| has(&outer, p)) {
        return Err(FaceOpError::ToolTooShort);
    }
    let mut pieces = [Vec::new(), Vec::new()];
    for (i, list) in [&inner, &outer].into_iter().enumerate() {
        pieces[i].extend(list.iter().map(|p| piece(p, false)));
        pieces[i].extend(caps.iter().map(|p| piece(p, i == 1)));
    }
    // Hohlräume, die der Schnitt nicht trifft, gehören zu der Seite, in der sie liegen.
    let apart: Vec<&Part> = own_parts
        .iter()
        .filter(|p| !has(&inner, p) && !has(&outer, p))
        .collect();
    if !apart.is_empty() {
        let core = solid_faces(&build(pieces[0].clone())?);
        for p in apart {
            let at = interior_point(&all[p.face], &p.region, tol).ok_or(BooleanError::NotClosed)?;
            let within = solid_contains(&core, at, tol)? == Location::Inside;
            pieces[usize::from(!within)].push(piece(p, false));
        }
    }
    let [inside, outside] = pieces.map(build);
    let got = BodySplit {
        inside: split_lumps(&inside?, tol),
        outside: split_lumps(&outside?, tol),
    };
    Ok(got)
}

/// Die Meldung, wenn auch das verlängerte Flächenstück im Körper endet.
pub(super) fn too_short() -> FaceOpError {
    FaceOpError::Unsupported(tr!("kernel-face-op-cutter-freeform-short"))
}
