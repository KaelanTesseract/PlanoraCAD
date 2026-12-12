//! Ziele der Isokurven- und Krümmungskamm-Analysen (10h): Vorschauen der offenen Fenster, die
//! sichtbaren Analysen und das Auflösen der Ziele am aktuellen Stand der Körper.
//!
//! Aufgelöst wird gegen alle Körper (`state.bodies`, Indizes wie bei `ResolvedFace::body`).
//! Ohne Warnung übersprungen werden ausgeblendete Körper, Netzkörper und eine Fläche, deren
//! Körper selbst als Ziel gewählt ist. Als fehlend gezählt wird ein Ziel, das sich nicht mehr
//! auflösen lässt (Fläche oder Kante) oder dessen Körper es nicht mehr gibt.

use crate::mass_cache::body_index;
use crate::state::{AppState, BodyKind};
use crate::zebra::Owner;
use planora_feature::{
    Analysis, CombAnalysisDef, IsocurveDef, SurfaceTarget, resolve_edge, resolve_face,
};
use planora_kernel::{Edge, Face, Id, Solid};
use std::cell::Cell;
use std::collections::HashSet;

thread_local! {
    /// Zahl der Aufrufe von [`resolve_iso`] dieses Fadens (für Tests: die Ansicht löst die Ziele
    /// nicht ein zweites Mal auf).
    static ISO_RESOLUTIONS: Cell<usize> = const { Cell::new(0) };
}

/// Wie oft dieser Faden [`resolve_iso`] aufgerufen hat (für Tests).
pub fn iso_resolutions() -> usize {
    ISO_RESOLUTIONS.with(Cell::get)
}

/// Vorschau des offenen Fensters „Isokurven“: neue Analyse (`editing == None`) oder die
/// bearbeitete Analyse `editing` mit den Eingaben des Fensters.
#[derive(Clone, Debug, PartialEq)]
pub struct IsoPreview {
    pub editing: Option<u32>,
    pub def: IsocurveDef,
}

/// Vorschau des offenen Fensters „Krümmungskamm“ (wie [`IsoPreview`]).
#[derive(Clone, Debug, PartialEq)]
pub struct CombPreview {
    pub editing: Option<u32>,
    pub def: CombAnalysisDef,
}

/// Aufgelöste Ziele einer Analyse.
#[derive(Clone, Debug, PartialEq)]
pub struct Resolved<T> {
    pub items: Vec<T>,
    /// Zahl der Ziele, die sich nicht auflösen ließen.
    pub missing: usize,
}

impl<T> Default for Resolved<T> {
    fn default() -> Self {
        Resolved {
            items: Vec::new(),
            missing: 0,
        }
    }
}

/// Löst `new` auf und übernimmt dabei die Ergebnisse aus `old` (Ziele und ihre Ergebnisse am
/// selben Stand der Körper), soweit ein Ziel dort noch vorkommt. Die Reihenfolge der übrigen
/// Ziele muss die von `old` sein (Entfernen und Anhängen); `resolve` (mit Stelle und Ziel) läuft
/// nur für neue Ziele.
pub fn merge_resolved<T: PartialEq, S: Clone>(
    old: Option<(&[T], &[S])>,
    new: &[T],
    mut resolve: impl FnMut(usize, &T) -> S,
) -> Vec<S> {
    let (old_targets, old_spots) = old.unwrap_or((&[], &[]));
    let mut from = 0;
    new.iter()
        .enumerate()
        .map(|(n, t)| {
            match old_targets[from.min(old_targets.len())..]
                .iter()
                .position(|o| o == t)
            {
                Some(k) => {
                    let s = old_spots[from + k].clone();
                    from += k + 1;
                    s
                }
                None => resolve(n, t),
            }
        })
        .collect()
}

/// Wird der Körper `i` überhaupt gezeichnet und gerechnet (sichtbar, B-rep)?
fn usable(state: &AppState, i: usize) -> bool {
    !state.is_body_hidden(i) && state.bodies[i].kind != BodyKind::Mesh
}

/// Löst die Ziele der Isokurven auf: je Fläche (Körperindex, Fläche), ohne Doppelte.
pub fn resolve_iso(state: &AppState, def: &IsocurveDef) -> Resolved<(usize, Id<Face>)> {
    ISO_RESOLUTIONS.with(|n| n.set(n.get() + 1));
    let solids: Vec<&Solid> = state.bodies.iter().map(|b| &*b.solid).collect();
    let mut out = Resolved::default();
    // Körper, die als Ganzes Ziel sind (auch ausgeblendete): ihre Einzelflächen entfallen.
    let mut whole: HashSet<usize> = HashSet::new();
    for t in &def.targets {
        if let SurfaceTarget::Body(key) = t
            && let Some(i) = body_index(state, *key)
        {
            whole.insert(i);
        }
    }
    let mut seen: HashSet<(usize, Id<Face>)> = HashSet::new();
    let mut push = |out: &mut Resolved<(usize, Id<Face>)>, item: (usize, Id<Face>)| {
        if seen.insert(item) {
            out.items.push(item);
        }
    };
    for t in &def.targets {
        match t {
            SurfaceTarget::Body(key) => match body_index(state, *key) {
                None => out.missing += 1,
                Some(i) if usable(state, i) => {
                    for (face, _) in state.bodies[i].solid.faces.iter() {
                        push(&mut out, (i, face));
                    }
                }
                Some(_) => {}
            },
            SurfaceTarget::Face(r) => match resolve_face(&solids, r, &state.kernel.tolerance) {
                Err(_) => out.missing += 1,
                Ok(f) if usable(state, f.body) && !whole.contains(&f.body) => {
                    push(&mut out, (f.body, f.face));
                }
                Ok(_) => {}
            },
        }
    }
    out
}

/// Löst die Kanten des Krümmungskamms auf: (Körperindex, Kante, Stelle des Verweises in
/// `def.edges`), ohne Doppelte.
pub fn resolve_comb(state: &AppState, def: &CombAnalysisDef) -> Resolved<(usize, Id<Edge>, usize)> {
    let solids: Vec<&Solid> = state.bodies.iter().map(|b| &*b.solid).collect();
    let mut out = Resolved::default();
    let mut seen: HashSet<(usize, Id<Edge>)> = HashSet::new();
    for (n, r) in def.edges.iter().enumerate() {
        match resolve_edge(&solids, r, &state.kernel.tolerance) {
            Err(_) => out.missing += 1,
            Ok(e) if usable(state, e.body) => {
                if seen.insert((e.body, e.edge)) {
                    out.items.push((e.body, e.edge, n));
                }
            }
            Ok(_) => {}
        }
    }
    out
}

/// Sichtbare Isokurven-Analysen des Dokuments; die gerade bearbeitete ist durch die Vorschau
/// ersetzt, eine neue Vorschau kommt dazu (zuletzt).
pub fn visible_iso(state: &AppState) -> Vec<(Owner, &IsocurveDef)> {
    let editing = state.iso_preview.as_ref().and_then(|p| p.editing);
    let mut out: Vec<(Owner, &IsocurveDef)> = state
        .document
        .materials()
        .analyses
        .iter()
        .filter(|a| a.visible && Some(a.id) != editing)
        .filter_map(|a| a.isocurve().map(|d| (Owner::Analysis(a.id), d)))
        .collect();
    if let Some(p) = &state.iso_preview {
        out.push((Owner::Preview, &p.def));
    }
    out
}

/// Wie [`visible_iso`] für die Krümmungskämme.
pub fn visible_comb(state: &AppState) -> Vec<(Owner, &CombAnalysisDef)> {
    let editing = state.comb_preview.as_ref().and_then(|p| p.editing);
    let mut out: Vec<(Owner, &CombAnalysisDef)> = state
        .document
        .materials()
        .analyses
        .iter()
        .filter(|a| a.visible && Some(a.id) != editing)
        .filter_map(|a| a.curvature_comb().map(|d| (Owner::Analysis(a.id), d)))
        .collect();
    if let Some(p) = &state.comb_preview {
        out.push((Owner::Preview, &p.def));
    }
    out
}

/// Zahl der Ziele der Isokurven- oder Kamm-Analyse `analysis`, die sich am aktuellen Stand nicht
/// auflösen lassen (P3-23); andere Analysen: 0. Rechnet aus dem Dokument, nicht aus der
/// gemerkten Zeichnung, und gilt damit auch für ausgeblendete Analysen. Dieselben Regeln wie
/// [`resolve_iso`] und [`resolve_comb`] (verlorene Fläche, Kante oder Körper), ohne die Flächen
/// der Körper aufzuzählen.
pub fn missing_targets(state: &AppState, analysis: &Analysis) -> usize {
    let solids = || -> Vec<&Solid> { state.bodies.iter().map(|b| &*b.solid).collect() };
    if let Some(def) = analysis.isocurve() {
        let solids = solids();
        def.targets
            .iter()
            .filter(|t| match t {
                SurfaceTarget::Body(key) => body_index(state, *key).is_none(),
                SurfaceTarget::Face(r) => {
                    resolve_face(&solids, r, &state.kernel.tolerance).is_err()
                }
            })
            .count()
    } else if let Some(def) = analysis.curvature_comb() {
        let solids = solids();
        def.edges
            .iter()
            .filter(|r| resolve_edge(&solids, r, &state.kernel.tolerance).is_err())
            .count()
    } else {
        0
    }
}
