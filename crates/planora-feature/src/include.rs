//! Herkunft aus Skizzen 10 (Spec 5 und 10): eingezogene 3D-Geometrie (Kanten, Flächenränder,
//! Ecken, Ebenen, Achsen, Ursprung, Kurven früherer Skizzen) und Kurven früherer Skizzen als
//! Quelle von Projizieren und Schneiden.
//!
//! Eine Quelle kann mehrere Stücke ergeben (Flächenrand, Ebene, Schnittpunkte). Ihre Kopien
//! bilden eine Gruppe mit derselben Herkunft; die Neuberechnung rechnet die Gruppe zusammen
//! neu. Ergibt sie eine andere Stückzahl, bleibt alles stehen, und die Skizze warnt „Bezug passt
//! nicht mehr“ (siehe `compute_sketch`).
//!
//! Die Rechnung ist rein: Sie liest die sichtbaren Körper, Konstruktionsebenen und die schon
//! berechneten Skizzen vor der Skizze im Verlauf.

use crate::axes::{AxisSource, axis_source_segment};
use crate::model::{
    CopySource, Document, FeatureKind, IncludeRef, PlaneId, VertexRef, include_plane_half,
};
use crate::refs::{EdgeRef, FaceRef, resolve_edge, resolve_face};
use planora_kernel::boolean::{CurveSurface, curve_surface_roots};
use planora_kernel::{Curve, Solid, Surface};
use planora_math::{DVec3, Frame, Tolerance};
use planora_sketch::Sketch;
use planora_sketch::helpers::{Included, include_curve};

/// Ein neu gerechnetes Stück einer Quelle.
#[derive(Clone, Debug)]
pub(crate) enum Piece {
    /// Einbezogene Geometrie in Skizzenkoordinaten (Kurve oder Punkt).
    Include(Included),
    /// Kurvenstück im Raum, das wie eine Kante in die Skizzenebene projiziert wird.
    Project(Curve, f64, f64),
}

/// Was die Rechnung liest: das Dokument, die Stelle der Skizze im Verlauf, die sichtbaren
/// Körper davor, die Skizzenebene und die Toleranz.
pub(crate) struct IncludeCtx<'a> {
    pub(crate) doc: &'a Document,
    pub(crate) idx: usize,
    pub(crate) solids: &'a [&'a Solid],
    pub(crate) frame: &'a Frame,
    pub(crate) tol: &'a Tolerance,
}

/// Die einbezogenen Stücke des Verweises `r` für eine Skizze mit der Ebene `frame` an der Stelle
/// `at` des Verlaufs (sichtbare Körper und Skizzen davor), in Skizzenkoordinaten und in der
/// Reihenfolge der Stücke ([`crate::EdgeCopy::piece`]). Grundlage für das Werkzeug
/// „3D-Geometrie einbeziehen“ (Task 16): dieselbe Rechnung wie die Neuberechnung. `None`, wenn
/// sich der Verweis nicht auflösen lässt.
pub fn included_pieces(
    doc: &Document,
    at: usize,
    frame: &Frame,
    r: &IncludeRef,
) -> Option<Vec<Included>> {
    with_ctx(doc, at, frame, |ctx| {
        include_ref_pieces(ctx, r).map(|(_, g)| g)
    })
}

/// Die Achse `r` einer Skizze an der Stelle `at` des Verlaufs als Kurvenstück in
/// Weltkoordinaten, Grundlage für „Projizieren“ einer Achse (`CopySource::Projected`),
/// dieselbe Rechnung wie die Neuberechnung. `None`, wenn `r` keine Achse vor `at` ist.
pub fn axis_piece(
    doc: &Document,
    at: usize,
    frame: &Frame,
    r: &IncludeRef,
) -> Option<(Curve, f64, f64)> {
    with_ctx(doc, at, frame, |ctx| {
        let (p0, p1) = axis_segment(ctx, r)?;
        segment_curve(p0, p1)
    })
}

/// Der Punkt `r` (siehe [`IncludeRef::is_point`]) senkrecht in die Skizzenebene `frame` geworfen,
/// in Skizzenkoordinaten (z = 0): Grundlage für „Projizieren“ einer Ecke, dieselbe Rechnung wie
/// die Neuberechnung. `None`, wenn `r` kein Punkt vor `at` ist.
pub fn projected_point(doc: &Document, at: usize, frame: &Frame, r: &IncludeRef) -> Option<DVec3> {
    with_ctx(doc, at, frame, |ctx| {
        projected_point_of(ctx, r).map(|(_, p)| p)
    })
}

fn projected_point_of(ctx: &IncludeCtx<'_>, r: &IncludeRef) -> Option<(IncludeRef, DVec3)> {
    if !r.is_point() {
        return None;
    }
    let (r, pieces) = include_ref_pieces(ctx, r)?;
    match pieces[..] {
        [Included::Point(p)] => Some((r, DVec3::new(p.x, p.y, 0.0))),
        _ => None,
    }
}

/// Rechnet `f` mit den sichtbaren Körpern vor der Stelle `at` des Verlaufs.
fn with_ctx<T>(
    doc: &Document,
    at: usize,
    frame: &Frame,
    f: impl FnOnce(&IncludeCtx<'_>) -> Option<T>,
) -> Option<T> {
    let at = at.min(doc.features.len());
    let visible = doc.visible_at(at);
    let solids: Vec<&Solid> = visible.iter().filter_map(|b| doc.body(*b)).collect();
    f(&IncludeCtx {
        doc,
        idx: at,
        solids: &solids,
        frame,
        tol: &doc.kernel.tolerance,
    })
}

/// Die Schnittpunkte der Kurve `curve` der Skizze `sketch` mit der Ebene `frame` einer Skizze an
/// der Stelle `at` des Verlaufs, als Punkte in Skizzenkoordinaten und in der Reihenfolge der
/// Stücke: Grundlage für „Schneiden“ mit einer Skizzenkurve (Task 16), dieselbe Rechnung wie die
/// Neuberechnung (`CopySource::SketchCurve` mit Punkten als Zielen). `None`, wenn die Quelle
/// nicht vor `at` steht, die Kurve fehlt oder in der Ebene liegt.
pub fn sketch_curve_points(
    doc: &Document,
    at: usize,
    frame: &Frame,
    sketch: crate::FeatureId,
    curve: planora_sketch::model::CurveId,
) -> Option<Vec<DVec3>> {
    let at = at.min(doc.features.len());
    let tol = doc.kernel.tolerance;
    let ctx = IncludeCtx {
        doc,
        idx: at,
        solids: &[],
        frame,
        tol: &tol,
    };
    let (_, pieces) =
        source_pieces(&ctx, &CopySource::SketchCurve { sketch, curve }, true, None).ok()?;
    pieces
        .into_iter()
        .map(|p| match p {
            Piece::Include(Included::Point(q)) => Some(q),
            _ => None,
        })
        .collect()
}

/// Warum sich die Stücke einer Herkunft nicht neu rechnen lassen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Unfollowed {
    /// Der Bezug ist verloren.
    Lost,
    /// Die Rechnung überschreitet die Zeitgrenze (Spec 10): Die Lage bleibt, die Skizze warnt.
    TooSlow,
}

/// Rechnet die Stücke der Herkunft `source` neu (nur die Arten aus Skizzen 10) und liefert die
/// Herkunft mit nachgeführten Hinweispunkten. `own` ist die Skizze selbst (für die eigene Achse
/// eines Drehprofils). `points` heißt: Die Ziele der Gruppe sind Punkte
/// (bei einer Skizzenkurve als Quelle: Schneiden statt Projizieren). „Auf Fläche projizieren“ und
/// „Schnittkurve“ rechnen mit der Zeitgrenze der Neuberechnung; trifft nichts mehr, sind es null
/// Stücke (also eine andere Stückzahl).
pub(crate) fn source_pieces(
    ctx: &IncludeCtx<'_>,
    source: &CopySource,
    points: bool,
    own: Option<&Sketch>,
) -> Result<(CopySource, Vec<Piece>), Unfollowed> {
    use crate::surface_project::{intersection_curve, project_to_surface, recompute_budget};
    let view = crate::surface_project::DocView::new(ctx.doc, ctx.idx, *ctx.frame);
    let lost = Unfollowed::Lost;
    match source {
        CopySource::Include(r) => {
            let (r, pieces) = include_ref_pieces(ctx, r).ok_or(lost)?;
            Ok((
                CopySource::Include(r),
                pieces.into_iter().map(Piece::Include).collect(),
            ))
        }
        CopySource::Projected(r) if r.is_point() => {
            let (r, p) = projected_point_of(ctx, r).ok_or(lost)?;
            Ok((
                CopySource::Projected(r),
                vec![Piece::Include(Included::Point(p))],
            ))
        }
        CopySource::Projected(r) => {
            let (p0, p1) = axis_segment(ctx, r).ok_or(lost)?;
            let (c, t0, t1) = segment_curve(p0, p1).ok_or(lost)?;
            Ok((source.clone(), vec![Piece::Project(c, t0, t1)]))
        }
        CopySource::SketchCurve { sketch, curve } => {
            let sk = source_sketch(ctx, *sketch).ok_or(lost)?;
            let (c, t0, t1) = sk.curve_world(*curve).ok_or(lost)?;
            let pieces = if points {
                section_points(&c, t0, t1, ctx.frame, ctx.tol)
                    .ok_or(lost)?
                    .into_iter()
                    .map(Piece::Include)
                    .collect()
            } else {
                vec![Piece::Project(c, t0, t1)]
            };
            Ok((source.clone(), pieces))
        }
        // Projektion und Schnittkurve ergeben Kurven (und Punkte aus Ecken); die Art des Ziels
        // prüft `apply_piece`.
        CopySource::OnSurface(p) => surface_pieces(
            source,
            project_to_surface(&view, p, ctx.tol, recompute_budget()),
            || CopySource::OnSurface(p.with_hints(ctx.solids, ctx.tol)),
        ),
        CopySource::Intersection(p) => surface_pieces(
            source,
            intersection_curve(&view, p, ctx.tol, recompute_budget()),
            || CopySource::Intersection(p.with_hints(ctx.solids, ctx.tol)),
        ),
        // Drehprofil: Stücke neu wie bei „Auf Fläche projizieren“. Ergibt die geänderte Quelle
        // keinen Drehkörper mehr (oder liegt die Achse nicht mehr passend), ist das ein
        // verlorener Bezug (Warnung, die Kurven bleiben), kein Fehler.
        CopySource::SpunProfile(p) => {
            use crate::spun_profile::{SpunAxis, SpunError, spun_profile};
            let own_axis = match &p.axis {
                SpunAxis::Own(c) => Some(own_axis(own, *c).ok_or(lost)?),
                SpunAxis::Ref(_) => None,
            };
            match spun_profile(&view, p, own_axis, ctx.tol) {
                Ok(g) => Ok((source.clone(), g.into_iter().map(Piece::Include).collect())),
                Err(SpunError::Nothing) => Ok((source.clone(), Vec::new())),
                Err(_) => Err(lost),
            }
        }
        // Isokurve: Stücke neu wie bei „Auf Fläche projizieren“ (Gruppe, Zeitgrenze, kein Stück
        // = null Stücke); eine verlorene Fläche ist eine Warnung, die Kurven bleiben.
        CopySource::Isoparametric {
            face,
            direction,
            value,
        } => surface_pieces(
            source,
            crate::isoparametric::iso_curves(
                &view,
                face,
                *direction,
                *value,
                ctx.tol,
                recompute_budget(),
            ),
            || CopySource::Isoparametric {
                face: crate::surface_project::face_hinted(ctx.solids, face, ctx.tol),
                direction: *direction,
                value: *value,
            },
        ),
        CopySource::Edge(_) | CopySource::Section { .. } | CopySource::Silhouette { .. } => {
            Err(lost)
        }
    }
}

/// Punkt und Richtung (Welt) der Linie `c` der eigenen Skizze `own` als Achse eines Drehprofils;
/// `None`, wenn die Kurve fehlt (gelöscht) oder keine Linie ist (Prüfauftrag aus Task 7).
fn own_axis(own: Option<&Sketch>, c: planora_sketch::CurveId) -> Option<(DVec3, DVec3)> {
    let sk = own?;
    if !matches!(
        sk.curve(c)?.kind,
        planora_sketch::model::CurveKind::Line { .. }
    ) {
        return None;
    }
    match sk.curve_world(c)? {
        (Curve::Line { origin, dir }, _, _) => Some((origin, dir)),
        _ => None,
    }
}

/// Die Stücke einer Schnittkurve, wie sie vor dem 30.12.2026 entstand (nur ein Schnittast,
/// [`crate::surface_project::nearest_intersection`]).
pub(crate) fn nearest_pieces(
    ctx: &IncludeCtx<'_>,
    spec: &crate::surface_project::IntersectionSpec,
) -> Result<(CopySource, Vec<Piece>), Unfollowed> {
    use crate::surface_project::{DocView, nearest_intersection, recompute_budget};
    let view = DocView::new(ctx.doc, ctx.idx, *ctx.frame);
    surface_pieces(
        &CopySource::Intersection(spec.clone()),
        nearest_intersection(&view, spec, ctx.tol, recompute_budget()),
        || CopySource::Intersection(spec.with_hints(ctx.solids, ctx.tol)),
    )
}

/// Stücke aus „Auf Fläche projizieren“ oder „Schnittkurve“: bei Erfolg mit nachgeführten
/// Hinweispunkten (`refreshed`); trifft nichts mehr, null Stücke; zu lange gerechnet oder Bezug
/// verloren als Grund.
fn surface_pieces(
    source: &CopySource,
    got: Result<Vec<Included>, crate::surface_project::ProjectError>,
    refreshed: impl FnOnce() -> CopySource,
) -> Result<(CopySource, Vec<Piece>), Unfollowed> {
    use crate::surface_project::ProjectError;
    match got {
        Ok(g) => Ok((refreshed(), g.into_iter().map(Piece::Include).collect())),
        Err(ProjectError::NoHit) => Ok((source.clone(), Vec::new())),
        Err(ProjectError::TooSlow) => Err(Unfollowed::TooSlow),
        Err(ProjectError::Lost) => Err(Unfollowed::Lost),
    }
}

/// Die berechnete Skizze `id`, wenn sie vor der Skizze im Verlauf steht (Spec 10); sonst ist der
/// Bezug verloren.
fn source_sketch<'a>(ctx: &IncludeCtx<'a>, id: crate::FeatureId) -> Option<&'a Sketch> {
    let i = ctx.doc.index_of(id)?;
    if i >= ctx.idx || !matches!(ctx.doc.features[i].kind, FeatureKind::Sketch(_)) {
        return None;
    }
    ctx.doc.sketch_of(id)
}

/// Schnittpunkte der Kurve `c(t0 … t1)` mit der Skizzenebene, nach dem Parameter geordnet, als
/// Punkte in Skizzenkoordinaten. Liegt die Kurve in der Ebene, ist das kein Schnitt (`None`).
fn section_points(
    c: &Curve,
    t0: f64,
    t1: f64,
    frame: &Frame,
    tol: &Tolerance,
) -> Option<Vec<Included>> {
    let plane = Surface::Plane { frame: *frame };
    match curve_surface_roots(c, t0, t1, &plane, tol) {
        CurveSurface::Roots(roots) => {
            let mut ts: Vec<f64> = roots.iter().map(|r| r.t).collect();
            ts.sort_by(f64::total_cmp);
            Some(
                ts.into_iter()
                    .map(|t| {
                        let mut p = frame.to_local(c.point(t));
                        // Der Schnittpunkt liegt in der Ebene; Rundungsreste fallen weg.
                        p.z = 0.0;
                        Included::Point(p)
                    })
                    .collect(),
            )
        }
        CurveSurface::Lies => None,
    }
}

/// Die Strecke der Achse `r` in Weltkoordinaten; `None`, wenn `r` keine Achse oder ihr Bezug
/// verloren ist.
fn axis_segment(ctx: &IncludeCtx<'_>, r: &IncludeRef) -> Option<(DVec3, DVec3)> {
    let src = match r {
        IncludeRef::Axis(a) => AxisSource::Origin(*a),
        IncludeRef::UcsAxis(id, a) => AxisSource::Ucs(*id, *a),
        IncludeRef::ConstructionAxis(id) => AxisSource::Construction(*id),
        _ => return None,
    };
    axis_source_segment(ctx.doc, src, ctx.idx, ctx.solids)
}

/// Die Strecke von `p0` nach `p1` als Kurve mit Bereich; `None` ohne Länge.
fn segment_curve(p0: DVec3, p1: DVec3) -> Option<(Curve, f64, f64)> {
    let dir = (p1 - p0).try_normalize()?;
    Some((Curve::Line { origin: p0, dir }, 0.0, p0.distance(p1)))
}

/// Die Stücke eines Einbeziehen-Verweises mit nachgeführten Hinweispunkten.
fn include_ref_pieces(ctx: &IncludeCtx<'_>, r: &IncludeRef) -> Option<(IncludeRef, Vec<Included>)> {
    let local = |p: DVec3| ctx.frame.to_local(p);
    match r {
        IncludeRef::Edge(e) => {
            let (e, solid, edge) = edge_of(ctx, e)?;
            let edge = &solid.edges[edge];
            let g = include_curve(ctx.frame, &edge.curve, edge.t0, edge.t1).ok()?;
            Some((IncludeRef::Edge(e), vec![g]))
        }
        IncludeRef::FaceBoundary(f) => {
            let found = resolve_face(ctx.solids, f, ctx.tol).ok()?;
            let solid = ctx.solids[found.body];
            let face = solid.faces.get(found.face)?;
            let mut seen = Vec::new();
            let mut pieces = Vec::new();
            for he in face
                .outer
                .half_edges
                .iter()
                .chain(face.inner.iter().flat_map(|l| l.half_edges.iter()))
            {
                // Eine Naht läuft zweimal durch die Schleife, sie zählt einmal.
                if seen.contains(&he.edge) {
                    continue;
                }
                seen.push(he.edge);
                let edge = solid.edges.get(he.edge)?;
                // Entartete Kanten (etwa an Polen) ergeben kein Stück.
                if let Ok(g) = include_curve(ctx.frame, &edge.curve, edge.t0, edge.t1) {
                    pieces.push(g);
                }
            }
            if pieces.is_empty() {
                return None;
            }
            let f = FaceRef {
                hint: found.hint,
                ..f.clone()
            };
            Some((IncludeRef::FaceBoundary(f), pieces))
        }
        IncludeRef::Vertex(v) => {
            let (edge_ref, solid, edge) = edge_of(ctx, &v.edge)?;
            let e = &solid.edges[edge];
            let p = solid
                .vertices
                .get(if v.end { e.end } else { e.start })?
                .point;
            Some((
                IncludeRef::Vertex(VertexRef {
                    edge: edge_ref,
                    end: v.end,
                }),
                vec![Included::Point(local(p))],
            ))
        }
        IncludeRef::Plane(id) => {
            use crate::plane_extent::{origin_plane_extent, ucs_plane_extent};
            let half = || include_plane_half(ctx.solids);
            let rect = match id {
                PlaneId::Standard(p) => origin_plane_extent(*p),
                PlaneId::Feature(f) => {
                    if ctx.doc.index_of(f.owner())? >= ctx.idx {
                        return None;
                    }
                    ctx.doc.plane_extent(*f, &half)?
                }
                PlaneId::Ucs(f, p) => {
                    let ucs = crate::ucs::ucs_frame_before(ctx.doc, *f, ctx.idx)?;
                    ucs_plane_extent(&crate::ucs::child_plane(&ucs, *p), half())
                }
            };
            let ring = rect.corners().map(local);
            let lines = (0..4)
                .map(|k| Included::Line(ring[k], ring[(k + 1) % 4]))
                .collect();
            Some((r.clone(), lines))
        }
        // Achsen werden wie in Fusion endliche Strecken (TP 7 Nachtrag): Ursprungs- und
        // BKS-Achsen fest in Plusrichtung, Konstruktionsachsen (loser Verweis wie der
        // Konstruktionspunkt) ihre angezeigte Strecke.
        IncludeRef::Axis(_) | IncludeRef::UcsAxis(..) | IncludeRef::ConstructionAxis(_) => {
            let (p0, p1) = axis_segment(ctx, r)?;
            Some((r.clone(), vec![Included::Line(local(p0), local(p1))]))
        }
        IncludeRef::UcsOrigin(id) => {
            let ucs = crate::ucs::ucs_frame_before(ctx.doc, *id, ctx.idx)?;
            Some((r.clone(), vec![Included::Point(local(ucs.origin))]))
        }
        // Konstruktionspunkt: loser Verweis; nur ein Punkt vor der Skizze gilt, gelöscht,
        // dahinter oder fehlerhaft ist der Bezug verloren (Warnung, Kurve bleibt).
        IncludeRef::ConstructionPoint(id) => {
            let p = crate::points::construction_point_before(ctx.doc, *id, ctx.idx)?;
            Some((r.clone(), vec![Included::Point(local(p))]))
        }
        IncludeRef::Origin => Some((r.clone(), vec![Included::Point(local(DVec3::ZERO))])),
        IncludeRef::SketchCurve { sketch, curve } => {
            let sk = source_sketch(ctx, *sketch)?;
            let (c, t0, t1) = sk.curve_world(*curve)?;
            let g = include_curve(ctx.frame, &c, t0, t1).ok()?;
            Some((r.clone(), vec![g]))
        }
    }
}

/// Löst die Kante `e` auf: Verweis mit neuem Hinweispunkt, Körper und Kante.
fn edge_of<'a>(
    ctx: &IncludeCtx<'a>,
    e: &EdgeRef,
) -> Option<(EdgeRef, &'a Solid, planora_kernel::Id<planora_kernel::Edge>)> {
    let found = resolve_edge(ctx.solids, e, ctx.tol).ok()?;
    let solid = ctx.solids[found.body];
    solid.edges.get(found.edge)?;
    Some((
        EdgeRef {
            hint: found.hint,
            ..e.clone()
        },
        solid,
        found.edge,
    ))
}
