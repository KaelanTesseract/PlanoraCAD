//! Krümmung Task 9: Scharfe Kanten der Minimalradius-Analysen rot (10f).
//!
//! Die Kantenliste je Körper rechnet ein [`Job`] im Hintergrund auf einer Kopie des `Solid`
//! (Schlüssel wie beim kleinsten Radius: `(BodyKey, bodies_revision)`). Solange er läuft, bleiben
//! die Kanten schwarz; fertig, färbt [`sync`] sie über `BodyStyle::edges` rot und baut die Szene
//! neu. Gezeigt wird nur für Körper, deren Besitzer laut gemeinsamer Zuordnung eine
//! Minimalradius-Analyse oder -Vorschau mit „Scharfe Kanten“ ist (nicht ausgeblendet). Das
//! Ergebnis liegt im App-Zustand, nie im Dokument.

use crate::jobs::{Job, Poll};
use crate::mass_cache::body_index;
use crate::state::{AppState, BodyKind};
use crate::zebra::{Owner, active_preview, visible_assignment};
use planora_drawing::BodyKey;
use planora_feature::SurfaceRef;
use planora_kernel::curvature::sharp_edges;
use planora_kernel::{Edge, Id};
use std::collections::HashMap;

/// Die rot gezeichneten scharfen Kanten je Körper (Index in `state.bodies`) am Stand
/// `revision` der Körperliste.
#[derive(Debug, Default, PartialEq)]
pub struct SharpEdges {
    pub revision: u64,
    pub bodies: Vec<(usize, Vec<Id<Edge>>)>,
}

struct Entry {
    /// Laufender Auftrag; `None`, wenn fertig oder verloren.
    job: Option<Job<Vec<Id<Edge>>>>,
    /// `None`, solange gerechnet wird.
    result: Option<Vec<Id<Edge>>>,
}

/// Aufträge und Ergebnisse je `(Körper, Stand der Körperliste)`.
#[derive(Default)]
pub struct SharpEdgeCache {
    entries: HashMap<(BodyKey, u64), Entry>,
    /// Zahl der gestarteten Aufträge (für Tests).
    pub started: u32,
    /// Nur für Tests: so lange wartet jeder Auftrag (abbrechbar), bevor er rechnet.
    pub delay: std::time::Duration,
}

impl std::fmt::Debug for SharpEdgeCache {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SharpEdgeCache")
            .field("entries", &self.entries.len())
            .field("started", &self.started)
            .finish()
    }
}

impl SharpEdgeCache {
    /// Holt fertige Aufträge ab (mit `block` wartend); `true` = es läuft noch einer.
    fn poll(&mut self, block: bool) -> bool {
        let mut busy = false;
        for e in self.entries.values_mut() {
            if let Some(job) = &e.job {
                match job.fetch(block) {
                    Poll::Pending => busy = true,
                    Poll::Ready(edges) => {
                        e.result = Some(edges);
                        e.job = None;
                    }
                    // Ein verlorener Thread (Panik) liefert nichts: keine roten Kanten bis zum
                    // nächsten Stand der Körper, kein Neustart je Bild.
                    Poll::Lost => e.job = None,
                }
            }
        }
        busy
    }
}

/// Körper (Index in `state.bodies`, aufsteigend), die ihre scharfen Kanten rot zeigen: Besitzer
/// laut Zuordnung ist eine sichtbare Minimalradius-Analyse oder die Vorschau mit
/// `sharp_edges`; Netzkörper haben keine Kanten dieser Art.
pub fn wanted(state: &AppState) -> Vec<usize> {
    let preview = active_preview(state).and_then(|(_, def)| match def {
        SurfaceRef::MinRadius(d) => Some(d.sharp_edges),
        _ => None,
    });
    visible_assignment(state)
        .into_iter()
        .filter(|&(i, owner)| {
            state.bodies[i].kind != BodyKind::Mesh
                && match owner {
                    Owner::Analysis(id) => state
                        .document
                        .analysis(id)
                        .and_then(|a| a.min_radius())
                        .is_some_and(|d| d.sharp_edges),
                    Owner::Preview => preview.unwrap_or(false),
                }
        })
        .map(|(i, _)| i)
        .collect()
}

/// Je Bild aus der Ansicht: Aufträge für die gewünschten Körper am aktuellen Stand starten, nicht
/// mehr gebrauchte laufende abbrechen, veraltete Ergebnisse verwerfen, fertige abholen und bei
/// Änderung der roten Kanten die Szene neu bauen. `true` = es läuft noch ein Auftrag, die Ansicht
/// soll bald neu zeichnen.
pub fn sync(state: &mut AppState) -> bool {
    sync_with(state, false)
}

/// Wie [`sync`], wartet aber auf alle laufenden Aufträge (für Tests).
pub fn settle(state: &mut AppState) {
    sync_with(state, true);
}

fn sync_with(state: &mut AppState, block: bool) -> bool {
    let rev = state.bodies_revision;
    let want: Vec<(usize, BodyKey)> = wanted(state)
        .into_iter()
        .map(|i| (i, state.document.body_key(state.bodies[i].source)))
        // Wie bei den übrigen Zwischenspeichern gilt der erste Körper zum Schlüssel.
        .filter(|&(i, k)| body_index(state, k) == Some(i))
        .collect();
    let mut cache = std::mem::take(&mut state.sharp_edge_cache);
    // Fertige Ergebnisse des Stands bleiben (Umschalten der Vorschau rechnet nicht neu), laufende
    // Aufträge ungewollter Körper fallen weg und brechen damit ab.
    cache
        .entries
        .retain(|&(k, r), e| r == rev && (e.result.is_some() || want.iter().any(|&(_, w)| w == k)));
    for &(i, k) in &want {
        if !cache.entries.contains_key(&(k, rev)) {
            let solid = state.bodies[i].solid.clone();
            cache.started += 1;
            let delay = cache.delay;
            cache.entries.insert(
                (k, rev),
                Entry {
                    job: Some(Job::spawn(move |p| {
                        let until = std::time::Instant::now() + delay;
                        while std::time::Instant::now() < until && !p.is_cancelled() {
                            std::thread::sleep(std::time::Duration::from_millis(2));
                        }
                        sharp_edges(&solid)
                    })),
                    result: None,
                },
            );
        }
    }
    let busy = cache.poll(block);
    let shown: Vec<(usize, Vec<Id<Edge>>)> = want
        .iter()
        .filter_map(|&(i, k)| {
            let edges = cache.entries.get(&(k, rev))?.result.as_ref()?;
            (!edges.is_empty()).then(|| (i, edges.clone()))
        })
        .collect();
    state.sharp_edge_cache = cache;
    let now = SharpEdges {
        revision: rev,
        bodies: shown,
    };
    if state.sharp_edges != now {
        let changed = !state.sharp_edges.bodies.is_empty() || !now.bodies.is_empty();
        state.sharp_edges = now;
        // Ohne rote Kanten vorher und jetzt ändert ein neuer Stand nichts an der Szene.
        if changed {
            state.rebuild_scene();
        }
    }
    busy
}
