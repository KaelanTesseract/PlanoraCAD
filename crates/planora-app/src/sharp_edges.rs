//! Krümmung Task 9: Scharfe Kanten der Minimalradius-Analysen rot (10f).
//!
//! Die Kantenliste je Körper rechnet ein [`Job`] im Hintergrund auf einer Kopie des `Solid`
//! (Schlüssel wie beim kleinsten Radius: `(BodyKey, bodies_revision)`). Solange er läuft, bleiben
//! die Kanten schwarz; fertig, färbt [`sync`] sie über `BodyStyle::edges` rot und baut die Szene
//! neu. Gezeigt wird nur für Körper, deren Besitzer laut gemeinsamer Zuordnung eine
//! Minimalradius-Analyse oder -Vorschau mit „Scharfe Kanten“ ist (nicht ausgeblendet). Das
//! Ergebnis liegt im App-Zustand, nie im Dokument.
//!
//! Je Körper läuft höchstens ein Auftrag: Ein veralteter (neuer Stand, Körper nicht mehr gewollt)
//! wird abgebrochen (der Kernel fragt je Kante) und bleibt im Zwischenspeicher, bis sein Thread
//! geendet hat; erst dann startet der Auftrag für den neuen Stand.

use crate::jobs::{Job, Poll};
use crate::mass_cache::body_index;
use crate::state::{AppState, BodyKind};
use crate::zebra::{Owner, active_preview, visible_assignment};
use planora_drawing::BodyKey;
use planora_feature::SurfaceRef;
use planora_kernel::curvature::{Cancelled, sharp_edges};
use planora_kernel::{Edge, Id};
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

/// Die rot gezeichneten scharfen Kanten je Körper (Index in `state.bodies`) am Stand
/// `revision` der Körperliste.
#[derive(Debug, Default, PartialEq)]
pub struct SharpEdges {
    pub revision: u64,
    pub bodies: Vec<(usize, Vec<Id<Edge>>)>,
}

struct Entry {
    /// Laufender Auftrag; `None`, wenn fertig oder verloren.
    job: Option<Job<Result<Vec<Id<Edge>>, Cancelled>>>,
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
    /// Nur für Tests: solange gesetzt, wartet jeder Auftrag vor der Rechnung, auch wenn er
    /// abgebrochen ist (wie eine lange Kernel-Rechnung ohne Prüfpunkt).
    pub hold: Arc<AtomicBool>,
    /// Zahl der Auftragsthreads, die gerade laufen (für Tests).
    pub running: Arc<AtomicU32>,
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
    /// Holt fertige Aufträge ab (mit `block` wartend); abgebrochene fallen weg.
    fn poll(&mut self, block: bool) {
        self.entries.retain(|&(key, rev), e| {
            let Some(job) = &e.job else {
                return true;
            };
            match job.fetch(block) {
                Poll::Pending => true,
                Poll::Ready(Ok(edges)) => {
                    e.result = Some(edges);
                    e.job = None;
                    true
                }
                Poll::Ready(Err(Cancelled)) => false,
                // Ein verlorener Thread (Panik) liefert nichts: keine roten Kanten bis zum
                // nächsten Stand der Körper, kein Neustart je Bild.
                Poll::Lost => {
                    crate::diag::warn(&format!(
                        "Sharp edge job failed for body {key:?} at body revision {rev}"
                    ));
                    e.job = None;
                    true
                }
            }
        });
    }

    /// Läuft für den Körper `key` noch ein Auftrag (gleich welcher Stand)?
    fn running(&self, key: BodyKey) -> bool {
        self.entries
            .iter()
            .any(|(&(k, _), e)| k == key && e.job.is_some())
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
    let wanted = |k: BodyKey| want.iter().any(|&(_, w)| w == k);
    let mut cache = std::mem::take(&mut state.sharp_edge_cache);
    // Veraltete und ungewollte Aufträge abbrechen. Sie bleiben, bis ihr Thread endet, damit je
    // Körper nie zwei laufen.
    for (&(k, r), e) in &cache.entries {
        if let Some(job) = &e.job
            && (r != rev || !wanted(k))
        {
            job.cancel();
        }
    }
    cache.poll(block);
    // Fertige Ergebnisse des Stands bleiben (Umschalten der Vorschau rechnet nicht neu).
    cache
        .entries
        .retain(|&(k, r), e| e.job.is_some() || (r == rev && (e.result.is_some() || wanted(k))));
    for &(i, k) in &want {
        // Läuft für den Körper noch ein (abgebrochener) Auftrag, wartet der neue auf sein Ende.
        if !cache.entries.contains_key(&(k, rev)) && !cache.running(k) {
            let solid = state.bodies[i].solid.clone();
            cache.started += 1;
            let delay = cache.delay;
            let hold = Arc::clone(&cache.hold);
            let running = Arc::clone(&cache.running);
            cache.entries.insert(
                (k, rev),
                Entry {
                    job: Some(Job::spawn(move |p| {
                        running.fetch_add(1, Ordering::SeqCst);
                        while hold.load(Ordering::SeqCst) {
                            std::thread::sleep(std::time::Duration::from_millis(2));
                        }
                        let cancel = || p.is_cancelled();
                        let until = std::time::Instant::now() + delay;
                        while std::time::Instant::now() < until && !cancel() {
                            std::thread::sleep(std::time::Duration::from_millis(2));
                        }
                        let out = if cancel() {
                            Err(Cancelled)
                        } else {
                            sharp_edges(&solid, &cancel)
                        };
                        running.fetch_sub(1, Ordering::SeqCst);
                        out
                    })),
                    result: None,
                },
            );
        }
    }
    cache.poll(block);
    let busy = cache.entries.values().any(|e| e.job.is_some());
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
