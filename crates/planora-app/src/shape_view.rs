//! Zeichnen der Isokurven und Krümmungskämme (10h): je sichtbarer Analyse die Linien, Zähne und
//! Hüllen als Striche mit Tiefenprüfung im Viewport (nie in Zeichnungen, Ausgaben, Vorschaubildern).
//!
//! Die Striche entstehen aus den Ergebnissen des Hintergrund-Caches ([`crate::isocurve_cache`])
//! und den Kanten der Körper. Gemerkt wird je Analyse nur das Gezeichnete ([`ShapeDrawn`]); es
//! wird neu gebaut, wenn sich der Stand der Körper, ein Cache-Ergebnis oder die Eingaben ändern,
//! nie je Bild. Der Maßstab steckt in den Eingaben und baut nur die Zähne neu, startet aber keinen
//! Auftrag (er gehört nicht zum Schlüssel des Caches).

use crate::isocurve_cache::face_result;
use crate::shape_targets::{merge_resolved, resolve_comb, resolve_iso, visible_comb, visible_iso};
use crate::sketch_view::{stroke_rgba, view_usable};
use crate::state::AppState;
use crate::theme;
use crate::zebra::Owner;
use planora_feature::{
    CombAnalysisDef, EdgeRef, FaceIso, IsoDirection, IsocurveDef, edge_comb_piece,
};
use planora_math::DVec3;
use planora_render::{StrokeVertex, StrokeView, push_stroke};
use planora_sketch::comb::{CombDrawing, CombPiece, comb_drawing};
use std::cell::Cell;
use std::collections::HashSet;
use std::sync::Arc;

thread_local! {
    /// Zahl der gerechneten Kammstücke von Kanten dieses Fadens (für Tests: ein neuer Maßstab
    /// oder eine weitere Kante rechnet die vorhandenen Stücke nicht neu).
    static COMB_PIECE_BUILDS: Cell<usize> = const { Cell::new(0) };
}

/// Wie viele Kammstücke von Kanten dieser Faden bisher gerechnet hat (für Tests).
pub fn comb_piece_builds() -> usize {
    COMB_PIECE_BUILDS.with(Cell::get)
}

/// Was eine Analyse zeichnet.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ShapeDrawn {
    /// Linien konstanten u (laufen in v).
    pub u_lines: Vec<Vec<DVec3>>,
    /// Linien konstanten v (laufen in u).
    pub v_lines: Vec<Vec<DVec3>>,
    /// Je Linie von `u_lines`: geschlossen (der Strich kehrt zum ersten Punkt zurück).
    pub closed_u: Vec<bool>,
    /// Wie `closed_u` für `v_lines`.
    pub closed_v: Vec<bool>,
    /// Zähne und Hüllen des Kamms.
    pub comb: CombDrawing,
}

/// Eingaben einer gemerkten Analyse; ändert sich eines, wird neu gebaut.
#[derive(Clone, Debug, PartialEq)]
enum ShapeDef {
    Iso(IsocurveDef),
    Comb(CombAnalysisDef),
}

/// Schlüssel eines Eintrags: Stand der Körper, Stand des Caches (nur bei Isokurven), welche
/// Körper ausgeblendet sind und die Eingaben.
#[derive(Clone, Debug, PartialEq)]
struct ShapeKey {
    revision: u64,
    generation: u64,
    hidden: Vec<bool>,
    def: ShapeDef,
}

/// Die Kammstücke der Kanten einer Kamm-Analyse, gerechnet für `(revision, edges, density)`:
/// Sie ändern sich weder mit dem Maßstab noch mit der Auswahl der übrigen Kanten, ihre
/// Bogenlängentabellen sind das Teure.
#[derive(Clone, Debug)]
struct CombPieces {
    revision: u64,
    density: u32,
    /// Die Verweise der aufgelösten Kanten, in der Reihenfolge der Stücke.
    edges: Vec<EdgeRef>,
    /// Je Kante ihr Stück; `None`, wenn die Kante entartet ist.
    pieces: Vec<Option<Arc<CombPiece>>>,
}

/// Gemerkte Zeichnung einer Analyse samt Zahl der nicht gefundenen Ziele.
#[derive(Clone, Debug)]
pub struct ShapeMemoEntry {
    key: ShapeKey,
    drawn: Arc<ShapeDrawn>,
    missing: usize,
    /// Nur bei Kamm-Analysen: die gemerkten Stücke.
    pieces: Option<CombPieces>,
}

/// Baut die Linien der Isokurven aus den Ergebnissen des Caches; Flächen ohne Ergebnis (noch in
/// Arbeit oder gescheitert) fehlen.
fn build_iso(state: &AppState, owner: Owner, def: &IsocurveDef) -> (ShapeDrawn, usize) {
    // Die Ziele hat `isocurve_cache::update` im selben Bild schon aufgelöst und gemerkt; neu
    // aufgelöst wird nur, wenn dieser Stand fehlt.
    let fallback;
    let resolved = match state.iso_cache.resolved_for(state, owner, def) {
        Some(r) => r,
        None => {
            fallback = resolve_iso(state, def);
            &fallback
        }
    };
    let params = def.params();
    let results: Vec<Arc<FaceIso>> = resolved
        .items
        .iter()
        .filter_map(|&(body, face)| {
            let key = state.document.body_key(state.bodies[body].source);
            face_result(state, key, face, params)
        })
        .collect();
    let mut drawn = ShapeDrawn::default();
    let mut combs: Vec<&CombPiece> = Vec::new();
    for piece in results.iter().flat_map(|r| r.pieces.iter()) {
        let (lines, closed) = match piece.dir {
            IsoDirection::U => (&mut drawn.u_lines, &mut drawn.closed_u),
            IsoDirection::V => (&mut drawn.v_lines, &mut drawn.closed_v),
        };
        lines.push(piece.points.clone());
        closed.push(piece.closed);
        combs.extend(piece.comb.as_ref());
    }
    if let Some(c) = &def.comb {
        drawn.comb = comb_drawing(&combs, c.scale);
    }
    (drawn, resolved.missing)
}

/// Baut den Kamm der gewählten Kanten (auf dem UI-Faden: wenige Kanten, 1024 Schritte je Kante).
/// Stücke aus `old` mit gleichem Stand der Körper und gleicher Dichte werden übernommen; nur
/// fehlende werden gerechnet, danach folgt [`comb_drawing`] mit dem aktuellen Maßstab.
fn build_comb(
    state: &AppState,
    def: &CombAnalysisDef,
    old: Option<&CombPieces>,
) -> (ShapeDrawn, usize, CombPieces) {
    let resolved = resolve_comb(state, def);
    let edges: Vec<EdgeRef> = resolved
        .items
        .iter()
        .map(|&(_, _, n)| def.edges[n].clone())
        .collect();
    let density = def.comb.density;
    let reuse = old
        .filter(|c| c.revision == state.bodies_revision && c.density == density)
        .map(|c| (c.edges.as_slice(), c.pieces.as_slice()));
    let pieces = merge_resolved(reuse, &edges, |i, _| {
        let (body, edge, _) = resolved.items[i];
        COMB_PIECE_BUILDS.with(|n| n.set(n.get() + 1));
        edge_comb_piece(&state.bodies[body].solid, edge, density).map(Arc::new)
    });
    let refs: Vec<&CombPiece> = pieces.iter().flatten().map(|p| p.as_ref()).collect();
    let drawn = ShapeDrawn {
        comb: comb_drawing(&refs, def.comb.scale),
        ..ShapeDrawn::default()
    };
    let memo = CombPieces {
        revision: state.bodies_revision,
        density,
        edges,
        pieces,
    };
    (drawn, resolved.missing, memo)
}

/// Stimmt die gemerkte Zeichnung jeder sichtbaren Analyse ab: neu gebaut wird nur bei geändertem
/// Schlüssel, Einträge nicht mehr sichtbarer Besitzer entfallen. Nach
/// [`crate::isocurve_cache::update`] aufrufen.
pub fn sync(state: &mut AppState) {
    let mut memo = std::mem::take(&mut state.shape_memo);
    let hidden: Vec<bool> = (0..state.bodies.len())
        .map(|i| state.is_body_hidden(i))
        .collect();
    let mut live: HashSet<Owner> = HashSet::new();
    let mut wanted: Vec<(Owner, ShapeKey)> = Vec::new();
    for (owner, def) in visible_iso(state) {
        wanted.push((
            owner,
            ShapeKey {
                revision: state.bodies_revision,
                generation: state.iso_cache.generation,
                hidden: hidden.clone(),
                def: ShapeDef::Iso(def.clone()),
            },
        ));
    }
    for (owner, def) in visible_comb(state) {
        wanted.push((
            owner,
            ShapeKey {
                revision: state.bodies_revision,
                generation: 0,
                hidden: hidden.clone(),
                def: ShapeDef::Comb(def.clone()),
            },
        ));
    }
    for (owner, key) in wanted {
        live.insert(owner);
        if memo.get(&owner).is_some_and(|e| e.key == key) {
            continue;
        }
        let (drawn, missing, pieces) = match &key.def {
            ShapeDef::Iso(def) => {
                let (drawn, missing) = build_iso(state, owner, def);
                (drawn, missing, None)
            }
            ShapeDef::Comb(def) => {
                let old = memo.get(&owner).and_then(|e| e.pieces.as_ref());
                let (drawn, missing, pieces) = build_comb(state, def, old);
                (drawn, missing, Some(pieces))
            }
        };
        memo.insert(
            owner,
            ShapeMemoEntry {
                key,
                drawn: Arc::new(drawn),
                missing,
                pieces,
            },
        );
    }
    memo.retain(|owner, _| live.contains(owner));
    state.shape_memo = memo;
}

/// Zeichnung der Analyse `owner` nach dem letzten [`sync`].
pub fn drawn(state: &AppState, owner: Owner) -> Option<Arc<ShapeDrawn>> {
    state.shape_memo.get(&owner).map(|e| e.drawn.clone())
}

/// Konnte die Analyse `id` ein Ziel nicht finden?
pub fn has_warning(state: &AppState, id: u32) -> bool {
    state
        .shape_memo
        .get(&Owner::Analysis(id))
        .is_some_and(|e| e.missing > 0)
}

/// Hinweis der Zeile der Analyse `id`: „Ziel nicht gefunden“, sonst leer.
pub fn row_hint(state: &AppState, id: u32) -> String {
    if has_warning(state, id) {
        planora_i18n::tr!("analysis-target-missing")
    } else {
        String::new()
    }
}

/// Ein Linienzug; ein geschlossener kehrt zu seinem ersten Punkt zurück.
fn push_path(
    out: &mut Vec<StrokeVertex>,
    view: &StrokeView,
    path: &[DVec3],
    closed: bool,
    width_pt: f32,
    color: [f32; 4],
) {
    let width = width_pt * view.pixels_per_point;
    match (closed, path.first()) {
        (true, Some(&first)) => {
            let mut looped = path.to_vec();
            looped.push(first);
            push_stroke(out, view, &looped, width, color, None);
        }
        _ => push_stroke(out, view, path, width, color, None),
    }
}

/// Striche aller sichtbaren Analysen: Linien in U und V, Zähne und Hüllen des Kamms, in der
/// Reihenfolge der Besitzer.
pub fn strokes(state: &AppState, view: &StrokeView, out: &mut Vec<StrokeVertex>) {
    if state.shape_memo.is_empty() || !view_usable(view) {
        return;
    }
    let comb_color = stroke_rgba(theme::sketch_colors(state.dark).comb);
    let (u_color, v_color) = (
        stroke_rgba(theme::ISOCURVE_U),
        stroke_rgba(theme::ISOCURVE_V),
    );
    let mut owners: Vec<Owner> = state.shape_memo.keys().copied().collect();
    owners.sort();
    for owner in owners {
        let Some(d) = drawn(state, owner) else {
            continue;
        };
        let lines = [
            (&d.u_lines, &d.closed_u, u_color),
            (&d.v_lines, &d.closed_v, v_color),
        ];
        for (paths, closed, color) in lines {
            for (path, &closed) in paths.iter().zip(closed) {
                push_path(out, view, path, closed, theme::ISOCURVE_WIDTH, color);
            }
        }
        for &(foot, tip) in &d.comb.teeth {
            push_path(
                out,
                view,
                &[foot, tip],
                false,
                theme::COMB_TOOTH_WIDTH,
                comb_color,
            );
        }
        for hull in &d.comb.hulls {
            push_path(out, view, hull, false, theme::COMB_HULL_WIDTH, comb_color);
        }
    }
}
