//! Zeichnen der Isokurven und Krümmungskämme (10h): je sichtbarer Analyse die Linien, Zähne und
//! Hüllen als Striche mit Tiefenprüfung im Viewport (nie in Zeichnungen, Ausgaben, Vorschaubildern).
//!
//! Die Striche entstehen aus den Ergebnissen des Hintergrund-Caches ([`crate::isocurve_cache`])
//! und den Kanten der Körper. Gemerkt wird je Analyse nur das Gezeichnete ([`ShapeDrawn`]); es
//! wird neu gebaut, wenn sich der Stand der Körper, ein Cache-Ergebnis oder die Eingaben ändern,
//! nie je Bild. Der Maßstab steckt in den Eingaben und baut nur die Zähne neu, startet aber keinen
//! Auftrag (er gehört nicht zum Schlüssel des Caches).
//!
//! Die Schnittebene eines sichtbaren Querschnitts schneidet erst beim Zeichnen ([`drawn_cut`],
//! P3-22): Die gemerkte Zeichnung bleibt ganz, Skizzen schneidet sie nie.

use crate::isocurve_cache::face_result;
use crate::shape_targets::{
    merge_resolved, missing_targets, resolve_comb, resolve_iso, visible_comb, visible_iso,
};
use crate::sketch_view::{stroke_rgba, view_usable};
use crate::state::AppState;
use crate::theme;
use crate::zebra::Owner;
use planora_feature::{
    Analysis, CombAnalysisDef, EdgeRef, FaceIso, IsoDirection, IsocurveDef, edge_comb_piece,
};
use planora_math::DVec3;
use planora_render::{SEGMENT_KEEP_CUT, StrokeVertex, StrokeView, WorldStrokes, push_stroke};
use planora_sketch::comb::{CombDrawing, CombPiece, comb_drawing};
use std::cell::Cell;
use std::collections::HashSet;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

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
    /// Linien konstanten u (laufen in v). Eine geschlossene Linie wiederholt ihren ersten Punkt
    /// am Ende.
    pub u_lines: Vec<Vec<DVec3>>,
    /// Linien konstanten v (laufen in u).
    pub v_lines: Vec<Vec<DVec3>>,
    /// Je Linie von `u_lines`: geschlossen (der erste Punkt steht am Ende wiederholt).
    pub closed_u: Vec<bool>,
    /// Wie `closed_u` für `v_lines`.
    pub closed_v: Vec<bool>,
    /// Zähne und Hüllen des Kamms.
    pub comb: CombDrawing,
}

/// Eingaben einer gemerkten Analyse; ändert sich eines, wird neu gebaut.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum ShapeDef {
    Iso(IsocurveDef),
    Comb(CombAnalysisDef),
}

/// Schlüssel eines Eintrags: Stand der Körper, Ergebnisstand der Analyse im Cache (nur bei
/// Isokurven), welche Körper ausgeblendet sind und die Eingaben.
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

/// Abstand (mm), unter dem ein Stützpunkt auf der Strecke seiner Nachbarn liegt und beim
/// Zeichnen entfällt. Weit unter einem Pixel.
const THIN_COLLINEAR_MM: f64 = 1e-6;

/// Entfernt Stützpunkte, die auf der Strecke zwischen dem letzten behaltenen und dem nächsten
/// Punkt liegen. Isokurven ebener Flächen sind gerade, die Rechnung liefert dennoch 65 Punkte je
/// Linie; gezeichnet kostet jeder Punkt Eckpunkte je Bild (Task 14: 53 von 60 ms). Anfang und
/// Ende bleiben, das Bild ändert sich nicht.
fn thin_collinear(points: Vec<DVec3>) -> Vec<DVec3> {
    if points.len() < 3 {
        return points;
    }
    let mut out = Vec::with_capacity(2);
    out.push(points[0]);
    for k in 1..points.len() - 1 {
        let (a, b, c) = (
            *out.last().expect("first point kept"),
            points[k],
            points[k + 1],
        );
        let ac = c - a;
        let len2 = ac.length_squared();
        // Abstand von b zur Geraden a–c; bei a == c (geschlossene Linie) bleibt b.
        let on_line = len2 > 0.0 && {
            let t = (b - a).dot(ac) / len2;
            (0.0..=1.0).contains(&t) && (b - (a + ac * t)).length() <= THIN_COLLINEAR_MM
        };
        if !on_line {
            out.push(b);
        }
    }
    out.push(points[points.len() - 1]);
    out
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
        // Ein geschlossenes Stück kehrt im Strich zum ersten Punkt zurück: der Punkt wird hier
        // einmal angehängt, damit beim Zeichnen je Bild nichts kopiert werden muss.
        let mut points = piece.points.clone();
        if piece.closed
            && let Some(&first) = points.first()
        {
            points.push(first);
        }
        lines.push(thin_collinear(points));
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
    // Eine entartete Kante hat kein Stück: Sie zählt als fehlendes Ziel (Warnzeichen).
    let degenerate = pieces.iter().filter(|p| p.is_none()).count();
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
    (drawn, resolved.missing + degenerate, memo)
}

/// Was eine sichtbare Analyse gerade zeichnen soll (geliehen: verglichen wird ohne Kopie).
enum Wanted<'a> {
    Iso(&'a IsocurveDef),
    Comb(&'a CombAnalysisDef),
}

impl ShapeKey {
    /// Gehört dieser Schlüssel zu genau diesen Eingaben? Vergleicht, ohne die Eingaben zu
    /// kopieren (das geschieht je Bild, ein Schlüssel nur bei einem Neubau).
    fn is_for(&self, revision: u64, generation: u64, hidden: &[bool], wanted: &Wanted) -> bool {
        self.revision == revision
            && self.generation == generation
            && self.hidden == hidden
            && match (&self.def, wanted) {
                (ShapeDef::Iso(a), Wanted::Iso(b)) => a == *b,
                (ShapeDef::Comb(a), Wanted::Comb(b)) => a == *b,
                _ => false,
            }
    }
}

/// Stimmt die gemerkte Zeichnung jeder sichtbaren Analyse ab: neu gebaut wird nur bei geändertem
/// Schlüssel, Einträge nicht mehr sichtbarer Besitzer entfallen. Nach
/// [`crate::isocurve_cache::update`] aufrufen.
pub fn sync(state: &mut AppState) {
    // Die Vorschauen beider Fenster teilen sich einen Platz im Zeichenspeicher: Es ist nie
    // mehr als eines offen (das Öffnen schließt das andere).
    debug_assert!(
        state.iso_preview.is_none() || state.comb_preview.is_none(),
        "isocurve and comb previews are never open together"
    );
    let mut memo = std::mem::take(&mut state.shape_memo);
    let hidden: Vec<bool> = (0..state.bodies.len())
        .map(|i| state.is_body_hidden(i))
        .collect();
    let mut live: HashSet<Owner> = HashSet::new();
    let wanted: Vec<(Owner, Wanted)> = visible_iso(state)
        .into_iter()
        .map(|(o, d)| (o, Wanted::Iso(d)))
        .chain(
            visible_comb(state)
                .into_iter()
                .map(|(o, d)| (o, Wanted::Comb(d))),
        )
        .collect();
    let revision = state.bodies_revision;
    for (owner, want) in wanted {
        live.insert(owner);
        // Nur der eigene Ergebnisstand: Ein fertiger Auftrag für eine andere Analyse baut diese
        // Darstellung nicht neu.
        let generation = match want {
            Wanted::Iso(_) => state.iso_cache.generation_of(owner),
            Wanted::Comb(_) => 0,
        };
        if memo
            .get(&owner)
            .is_some_and(|e| e.key.is_for(revision, generation, &hidden, &want))
        {
            continue;
        }
        let (drawn, missing, pieces, def) = match want {
            Wanted::Iso(def) => {
                let (drawn, missing) = build_iso(state, owner, def);
                (drawn, missing, None, ShapeDef::Iso(def.clone()))
            }
            Wanted::Comb(def) => {
                let old = memo.get(&owner).and_then(|e| e.pieces.as_ref());
                let (drawn, missing, pieces) = build_comb(state, def, old);
                (drawn, missing, Some(pieces), ShapeDef::Comb(def.clone()))
            }
        };
        memo.insert(
            owner,
            ShapeMemoEntry {
                key: ShapeKey {
                    revision,
                    generation,
                    hidden: hidden.clone(),
                    def,
                },
                drawn: Arc::new(drawn),
                missing,
                pieces,
            },
        );
    }
    memo.retain(|owner, _| live.contains(owner));
    state.shape_memo = memo;
    sync_world(state);
}

/// Nächste Version der Weltstriche; über alle Tabs eindeutig, weil die GPU nur an ihr erkennt,
/// dass der Instanzpuffer neu geschrieben werden muss.
fn next_world_version() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

/// Wovon die Weltstriche abhängen: die gemerkten Zeichnungen (nach Besitzer sortiert, verglichen
/// per Zeiger), die Schnittebene (sie entscheidet über die Zähne) und die Farbwelt des Kamms.
#[derive(Clone, Debug)]
pub(crate) struct WorldKey {
    drawn: Vec<(Owner, Arc<ShapeDrawn>)>,
    cut: Option<(DVec3, DVec3)>,
    dark: bool,
}

impl WorldKey {
    fn is_for(&self, state: &AppState, cut: Option<(DVec3, DVec3)>) -> bool {
        self.cut == cut
            && self.dark == state.dark
            && self.drawn.len() == state.shape_memo.len()
            && self.drawn.iter().all(|(o, d)| {
                state
                    .shape_memo
                    .get(o)
                    .is_some_and(|e| Arc::ptr_eq(&e.drawn, d))
            })
    }
}

/// Baut die Weltstriche neu, wenn sich Zeichnungen, Schnittebene oder Farbwelt geändert haben;
/// sonst bleibt der alte Stand (und seine Version) stehen. Je Bild nur ein Vergleich.
fn sync_world(state: &mut AppState) {
    if state.shape_memo.is_empty() {
        state.shape_world = None;
        state.shape_world_key = None;
        return;
    }
    let cut = section_cut(state);
    if state
        .shape_world_key
        .as_ref()
        .is_some_and(|k| k.is_for(state, cut))
    {
        return;
    }
    let mut owners: Vec<Owner> = state.shape_memo.keys().copied().collect();
    owners.sort();
    let drawn: Vec<(Owner, Arc<ShapeDrawn>)> = owners
        .into_iter()
        .map(|o| (o, state.shape_memo[&o].drawn.clone()))
        .collect();
    let comb_color = stroke_rgba(theme::sketch_colors(state.dark).comb);
    let (u_color, v_color) = (
        stroke_rgba(theme::ISOCURVE_U),
        stroke_rgba(theme::ISOCURVE_V),
    );
    let mut out = WorldStrokes {
        segments: Vec::new(),
        version: next_world_version(),
    };
    for (_, d) in &drawn {
        // Linien und Hüllen ungeschnitten: Den Schnitt macht der Shader.
        for (paths, color) in [(&d.u_lines, u_color), (&d.v_lines, v_color)] {
            for path in paths {
                out.push_path(path, theme::ISOCURVE_WIDTH, color, 0);
            }
        }
        // Zähne entscheiden über ihren Fuß (wie `cut_drawn`); die übrigen schneidet der Shader
        // nicht an.
        for &(foot, tip) in &d.comb.teeth {
            let kept = cut.is_none_or(|(o, n)| (foot - o).dot(n) <= SECTION_CUT_EPS);
            if kept {
                out.push_path(
                    &[foot, tip],
                    theme::COMB_TOOTH_WIDTH,
                    comb_color,
                    SEGMENT_KEEP_CUT,
                );
            }
        }
        for hull in &d.comb.hulls {
            out.push_path(hull, theme::COMB_HULL_WIDTH, comb_color, 0);
        }
    }
    state.shape_world = Some(Arc::new(out));
    state.shape_world_key = Some(WorldKey {
        drawn,
        cut,
        dark: state.dark,
    });
}

/// Die Weltstriche aller sichtbaren Analysen nach dem letzten [`sync`] (`None` ohne Striche).
pub fn world_strokes(state: &AppState) -> Option<Arc<WorldStrokes>> {
    state.shape_world.clone()
}

/// Zeichnung der Analyse `owner` nach dem letzten [`sync`].
pub fn drawn(state: &AppState, owner: Owner) -> Option<Arc<ShapeDrawn>> {
    state.shape_memo.get(&owner).map(|e| e.drawn.clone())
}

/// Toleranz des Abschneidens an der Schnittebene in mm: Was höchstens so weit auf der
/// weggeschnittenen Seite liegt, bleibt (Linien in der Ebene flackern nicht durch Rundung).
/// Klein gegen 1e-6, damit auch gekürzte Enden samt Rundung darunter bleiben.
const SECTION_CUT_EPS: f64 = 1e-7;

/// Schnittebene der sichtbaren Querschnittanalyse (oder der Vorschau ihres Fensters) als Punkt
/// und Normale der weggeschnittenen Seite; dieselbe Quelle wie
/// [`crate::section_analysis::section_draw`].
pub fn section_cut(state: &AppState) -> Option<(DVec3, DVec3)> {
    let a = state.active_section()?;
    let n = a.hidden.normalize_or_zero();
    (n != DVec3::ZERO).then_some((a.frame.origin, n))
}

/// Hängt `p` an, außer er wiederholt den letzten Punkt (ein Schnittpunkt genau auf einem
/// Stützpunkt ergäbe sonst eine Strecke der Länge 0).
fn push_new(line: &mut Vec<DVec3>, p: DVec3) {
    if line.last() != Some(&p) {
        line.push(p);
    }
}

/// Die Teile des Linienzugs `path`, die auf der stehenbleibenden Seite liegen; an der Ebene
/// gekürzt. Ein geschlossener Zug (erster Punkt am Ende wiederholt), dessen Anfang stehen bleibt,
/// wird über den Anfang hinweg zu einem Stück verbunden.
fn clip_path(path: &[DVec3], closed: bool, cut: (DVec3, DVec3)) -> Vec<Vec<DVec3>> {
    let side = |p: DVec3| (p - cut.0).dot(cut.1) - SECTION_CUT_EPS;
    let mut pieces: Vec<Vec<DVec3>> = Vec::new();
    let mut cur: Vec<DVec3> = Vec::new();
    for (k, &p) in path.iter().enumerate() {
        let sp = side(p);
        if k > 0 {
            let q = path[k - 1];
            let sq = side(q);
            if (sq > 0.0) != (sp > 0.0) {
                // Die Strecke kreuzt die Ebene: am Schnittpunkt kürzen.
                let at = q + (p - q) * (sq / (sq - sp));
                push_new(&mut cur, at);
                if sp > 0.0 {
                    pieces.push(std::mem::take(&mut cur));
                }
            }
        }
        if sp <= 0.0 {
            push_new(&mut cur, p);
        }
    }
    if !cur.is_empty() {
        pieces.push(cur);
    }
    pieces.retain(|piece| piece.len() >= 2);
    // Geschlossen und am Anfang (= Ende) nicht geschnitten: letztes und erstes Stück verbinden.
    // Nur, wenn das erste Stück wirklich am Anfang beginnt und das letzte am Ende endet; fiel das
    // erste Stück weg (zu kurz), wäre ein mittleres Stück sonst falsch angehängt.
    if closed
        && pieces.len() >= 2
        && path.first().is_some_and(|&p| side(p) <= 0.0)
        && pieces[0].first() == path.first()
        && pieces.last().and_then(|p| p.last()) == path.last()
    {
        let first = pieces.remove(0);
        let last = pieces.last_mut().expect("at least one piece left");
        last.extend(first.into_iter().skip(1));
    }
    pieces
}

/// Linien eines Satzes samt ihrer Geschlossenheit, an der Ebene geschnitten. Ein ganz
/// stehenbleibender Zug behält seine Geschlossenheit, Teilstücke sind offen.
fn clip_lines(
    lines: &[Vec<DVec3>],
    closed: &[bool],
    cut: (DVec3, DVec3),
) -> (Vec<Vec<DVec3>>, Vec<bool>) {
    let mut out_lines = Vec::new();
    let mut out_closed = Vec::new();
    for (k, line) in lines.iter().enumerate() {
        let was_closed = closed.get(k).copied().unwrap_or(false);
        let pieces = clip_path(line, was_closed, cut);
        // Ganz stehen geblieben: ein Stück von genau dem Anfang bis genau zum Ende.
        let whole = pieces.len() == 1
            && pieces[0].first() == line.first()
            && pieces[0].last() == line.last();
        for piece in pieces {
            out_lines.push(piece);
            out_closed.push(was_closed && whole);
        }
    }
    (out_lines, out_closed)
}

/// Die Zeichnung `d` an der Ebene `cut` geschnitten: Linien und Hüllen enden an der Ebene, Zähne
/// mit Fußpunkt auf der weggeschnittenen Seite fallen weg.
fn cut_drawn(d: &ShapeDrawn, cut: (DVec3, DVec3)) -> ShapeDrawn {
    let (u_lines, closed_u) = clip_lines(&d.u_lines, &d.closed_u, cut);
    let (v_lines, closed_v) = clip_lines(&d.v_lines, &d.closed_v, cut);
    let teeth = d
        .comb
        .teeth
        .iter()
        .copied()
        .filter(|&(foot, _)| (foot - cut.0).dot(cut.1) <= SECTION_CUT_EPS)
        .collect();
    let hulls = d
        .comb
        .hulls
        .iter()
        .flat_map(|hull| clip_path(hull, hull.len() > 2 && hull.first() == hull.last(), cut))
        .collect();
    ShapeDrawn {
        u_lines,
        v_lines,
        closed_u,
        closed_v,
        comb: CombDrawing { teeth, hulls },
    }
}

/// Zeichnung der Analyse `owner`, wie sie in der Ansicht erscheint: an der Schnittebene der
/// sichtbaren Querschnittanalyse geschnitten (P3-22, eigene Festlegung); ohne Querschnitt die
/// gemerkte Zeichnung selbst.
pub fn drawn_cut(state: &AppState, owner: Owner) -> Option<Arc<ShapeDrawn>> {
    let d = drawn(state, owner)?;
    Some(match section_cut(state) {
        Some(cut) => Arc::new(cut_drawn(&d, cut)),
        None => d,
    })
}

/// Konnte die Analyse `id` ein Ziel nicht finden? Wird sie gerade in ihrem Fenster bearbeitet,
/// zählt die Vorschau (die Zeichnung der gespeicherten Eingaben ist dann ersetzt). Eine
/// gezeichnete Analyse nimmt die gemerkte Zahl (dort zählen auch entartete Kanten des Kamms);
/// eine ausgeblendete hat keinen Eintrag und rechnet aus dem Dokument
/// ([`missing_targets`], P3-23).
pub fn has_warning(state: &AppState, id: u32) -> bool {
    let editing = state.iso_preview.as_ref().and_then(|p| p.editing) == Some(id)
        || state.comb_preview.as_ref().and_then(|p| p.editing) == Some(id);
    let owner = if editing {
        Owner::Preview
    } else {
        Owner::Analysis(id)
    };
    if let Some(e) = state.shape_memo.get(&owner) {
        return e.missing > 0;
    }
    !editing
        && state
            .document
            .analysis(id)
            .is_some_and(|a| missing_memoized(state, a) > 0)
}

/// Gemerkte Zahl nicht gefundener Ziele einer ausgeblendeten Analyse: Stand der Körper, Eingaben
/// und Zahl.
pub(crate) type MissingMemo = (u64, ShapeDef, usize);

/// [`missing_targets`] je Stand der Körper und Eingaben nur einmal: Die Zeile im Browser fragt
/// je Bild, und das Auflösen von 1000 Zielen kostete 38 ms (Task 14).
fn missing_memoized(state: &AppState, a: &Analysis) -> usize {
    let def = match (a.isocurve(), a.curvature_comb()) {
        (Some(d), _) => ShapeDef::Iso(d.clone()),
        (_, Some(d)) => ShapeDef::Comb(d.clone()),
        _ => return 0,
    };
    let mut memo = state.missing_memo.borrow_mut();
    if let Some((rev, d, n)) = memo.get(&a.id)
        && *rev == state.bodies_revision
        && *d == def
    {
        return *n;
    }
    let n = missing_targets(state, a);
    trim_missing_memo(&mut memo, state.bodies_revision, |id| {
        state.document.analysis(id).is_some()
    });
    memo.insert(a.id, (state.bodies_revision, def, n));
    n
}

/// Ab dieser Zahl Einträge kürzt [`trim_missing_memo`] das Memo.
const MISSING_MEMO_LIMIT: usize = 256;

/// Kürzt das Memo ab [`MISSING_MEMO_LIMIT`] Einträgen auf die veralteten (anderer Stand der
/// Körper) und die gelöschten Analysen (`alive` ist falsch); die gültigen bleiben, damit das
/// Memo auch bei sehr vielen ausgeblendeten Analysen wirkt.
fn trim_missing_memo(
    memo: &mut std::collections::HashMap<u32, MissingMemo>,
    revision: u64,
    alive: impl Fn(u32) -> bool,
) {
    if memo.len() > MISSING_MEMO_LIMIT {
        memo.retain(|&id, (rev, _, _)| *rev == revision && alive(id));
    }
}

/// Hinweis der Zeile der Analyse `id`: „Ziel nicht gefunden“, sonst leer.
pub fn row_hint(state: &AppState, id: u32) -> String {
    if has_warning(state, id) {
        planora_i18n::tr!("analysis-target-missing")
    } else {
        String::new()
    }
}

/// Ein Linienzug (ein geschlossener trägt seinen ersten Punkt schon am Ende).
fn push_path(
    out: &mut Vec<StrokeVertex>,
    view: &StrokeView,
    path: &[DVec3],
    width_pt: f32,
    color: [f32; 4],
) {
    push_stroke(
        out,
        view,
        path,
        width_pt * view.pixels_per_point,
        color,
        None,
    );
}

/// Striche aller sichtbaren Analysen: Linien in U und V, Zähne und Hüllen des Kamms, in der
/// Reihenfolge der Besitzer, an der Schnittebene geschnitten wie [`drawn_cut`].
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
    // Die Schnittebene einmal je Bild; geschnitten wird beim Zeichnen, die gemerkte Zeichnung
    // bleibt ungeschnitten (Verschieben der Ebene baut nichts neu und startet keinen Auftrag).
    let cut = section_cut(state);
    for owner in owners {
        let Some(d) = drawn(state, owner) else {
            continue;
        };
        let d = match cut {
            Some(cut) => Arc::new(cut_drawn(&d, cut)),
            None => d,
        };
        let lines = [(&d.u_lines, u_color), (&d.v_lines, v_color)];
        for (paths, color) in lines {
            for path in paths {
                push_path(out, view, path, theme::ISOCURVE_WIDTH, color);
            }
        }
        for &(foot, tip) in &d.comb.teeth {
            push_path(out, view, &[foot, tip], theme::COMB_TOOTH_WIDTH, comb_color);
        }
        for hull in &d.comb.hulls {
            push_path(out, view, hull, theme::COMB_HULL_WIDTH, comb_color);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Abstand von der Ebene, positiv auf der weggeschnittenen Seite.
    fn dist(p: DVec3, cut: (DVec3, DVec3)) -> f64 {
        (p - cut.0).dot(cut.1)
    }

    /// Kreis in der XY-Ebene als geschlossener Zug (erster Punkt am Ende wiederholt).
    fn circle(n: usize) -> Vec<DVec3> {
        let mut pts: Vec<DVec3> = (0..n)
            .map(|k| {
                let a = std::f64::consts::TAU * k as f64 / n as f64;
                DVec3::new(a.cos(), a.sin(), 0.0)
            })
            .collect();
        pts.push(pts[0]);
        pts
    }

    // Prüfbericht Minor 3: Ein geschlossener Kreis, von einer schrägen Ebene geschnitten, bleibt
    // ein einziges Stück; beide Enden liegen auf der Ebene, keine Strecke liegt auf der
    // weggeschnittenen Seite.
    #[test]
    fn clip_path_closed_circle_oblique_plane_is_one_piece() {
        let cut = (
            DVec3::new(0.5, 0.0, 0.0),
            DVec3::new(-1.0, 0.3, 0.2).normalize(),
        );
        let path = circle(64);
        let pieces = clip_path(&path, true, cut);
        assert_eq!(pieces.len(), 1, "one piece across the closed start");
        let piece = &pieces[0];
        assert!(dist(piece[0], cut).abs() < 1e-6, "start on the plane");
        assert!(
            dist(*piece.last().unwrap(), cut).abs() < 1e-6,
            "end on the plane"
        );
        for w in piece.windows(2) {
            assert!(
                dist((w[0] + w[1]) * 0.5, cut) <= 1e-6,
                "segment midpoint on the cut-away side"
            );
        }
    }

    // Randfall: Der Anfangspunkt liegt genau am Rand der Toleranz, das erste Stück hat nur einen
    // Punkt und fällt weg. Das mittlere Stück darf dann nicht ans Ende gehängt werden.
    #[test]
    fn clip_path_start_on_plane_does_not_join_wrong_piece() {
        let cut = (DVec3::ZERO, DVec3::new(0.0, 1.0, 0.0));
        // Genau SECTION_CUT_EPS hinter der Ebene: side(a) == 0.0, bleibt stehen.
        let a = DVec3::new(1.0, SECTION_CUT_EPS, 0.0);
        let b = DVec3::new(0.5, 1.0, 0.0);
        let c = DVec3::new(0.0, -1.0, 0.0);
        let e = DVec3::new(-0.5, 1.0, 0.0);
        let f = DVec3::new(0.5, -1.0, 0.0);
        let path = [a, b, c, e, f, a];
        let pieces = clip_path(&path, true, cut);
        assert_eq!(pieces.len(), 2);
        assert!(
            !pieces
                .iter()
                .any(|p| p.windows(2).any(|w| w[0] == a && w[1] == c)),
            "the middle piece must not be glued to the end"
        );
        assert_eq!(pieces[0].first().map(|p| p.x < 0.5), Some(true));
    }

    // Prüfbericht Minor 4: Ab 256 Einträgen fliegen nur die veralteten und die der gelöschten
    // Analysen raus; die gültigen bleiben, auch wenn es mehr als 256 sind.
    #[test]
    fn missing_memo_trim_keeps_valid_entries() {
        let def = ShapeDef::Iso(IsocurveDef::new(Vec::new()));
        let mut memo: std::collections::HashMap<u32, MissingMemo> =
            std::collections::HashMap::new();
        // 300 gültige Analysen (Stand 7), dazu 20 veraltete (Stand 6) und 20 gelöschte.
        for id in 0..300u32 {
            memo.insert(id, (7, def.clone(), 1));
        }
        for id in 300..320u32 {
            memo.insert(id, (6, def.clone(), 1));
        }
        for id in 320..340u32 {
            memo.insert(id, (7, def.clone(), 1));
        }
        let alive = |id: u32| id < 320;
        trim_missing_memo(&mut memo, 7, alive);
        assert_eq!(
            memo.len(),
            300,
            "only the 300 current, existing entries stay"
        );
        assert!(memo.contains_key(&0) && memo.contains_key(&299));
        // Ein zweiter Aufruf ändert nichts: das Memo bleibt wirksam.
        trim_missing_memo(&mut memo, 7, alive);
        assert_eq!(memo.len(), 300);
        // Unter der Grenze wird nichts angefasst.
        let mut small: std::collections::HashMap<u32, MissingMemo> =
            std::collections::HashMap::new();
        small.insert(1, (6, def, 1));
        trim_missing_memo(&mut small, 7, alive);
        assert_eq!(small.len(), 1);
    }
}
