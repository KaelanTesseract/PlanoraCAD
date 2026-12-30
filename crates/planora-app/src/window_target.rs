//! Fenster, Freihand und Malen in Dialogfeldern (TP 8, Spec §5.2 „Linksziehen in solchen
//! Dialogen“, wie Fusion): Ist in einem offenen Dialog ein Feld mit mehreren Werten aktiv, füllt
//! das aktive Werkzeug dieses Feld statt die Modellauswahl. Es gilt der Filter des Felds
//! ([`FieldKind::filter`]) statt des Nutzerfilters; Nutzerfilter und Modellauswahl bleiben
//! unberührt. Ohne Umschalttaste ersetzt das Ergebnis den Inhalt des Felds, mit Umschalt kommt es
//! dazu, mit Strg wird jedes gefundene Element umgeschaltet.
//!
//! Gemeinsame Schnittstelle: [`AppState::active_multi_field`] meldet das Feld (in der Reihenfolge
//! der Klickkette in `viewport.rs`), [`AppState::deliver_window`] nimmt die Treffer. Die Felder
//! mit Klicklisten (`clicked`) bekommen das Ergebnis samt Modus in ihr eigenes `window`; das
//! Fenster des Dialogs wendet den Modus beim Abholen an. Verrunden/Fase wenden ihn sofort auf
//! `marked_edges` an. „Umgrenzung“ von „Anfangsknoten und Umgrenzung“ nimmt Flächen und Kanten.
//! Ein Einzelfeld (Messen, Ebene, Skizzenebene, Richtung, „Schwerpunkt“, „Ausgangsfläche“, „Im
//! Modell wählen“ eines Plug-ins) oder ein anderer Wahlmodus (Material ziehen, Kalibrieren, Griffe, Skizze)
//! bekommt kein Fenster: Linksziehen tut dort nichts.

use crate::center_of_mass::ComPick;
use crate::select_filter::SelectFilter;
use crate::selection::SelectMode;
use crate::state::AppState;
use planora_drawing::BodyKey;
use planora_feature::FeatureId;
use planora_render::{EdgeRef, Pick};

/// Art eines Dialogfelds mit mehreren Werten, das ein Fenster füllen kann.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldKind {
    /// Ganze Körper (Schwerpunkt, Interferenz, Zebra, Krümmungskarte, Minimalradius,
    /// Entformschräge und Zugänglichkeit im Feld „Körper“).
    Bodies,
    /// Flächen (derzeit kein Dialog; für Felder, die nur Flächen nehmen).
    Faces,
    /// Kanten (Verrunden/Fase, Krümmungskammanalyse).
    Edges,
    /// Flächen und Kanten („Umgrenzung“ von „Anfangsknoten und Umgrenzung“).
    FacesAndEdges,
    /// Profile der Skizze (Extrudieren, Drehen, Bearbeiten).
    Profiles(FeatureId),
    /// Körper oder Flächen (Isokurvenanalyse); ein Fenster liefert wie beim Modell die gröbste
    /// Art, also ganze Körper.
    SurfaceTargets,
}

impl FieldKind {
    /// Filter des Felds statt des Nutzerfilters: nur die Arten, die das Feld nimmt. „Durch
    /// alles wählen“ ist aus; der Aufrufer übernimmt die Einstellung des Werkzeugs.
    pub fn filter(&self) -> SelectFilter {
        let none = SelectFilter {
            through: false,
            bodies: false,
            body_edges: false,
            body_faces: false,
            body_vertices: false,
            canvas: false,
            mesh_bodies: false,
            sketch_curves: false,
            sketch_points: false,
            construction: false,
        };
        match self {
            FieldKind::Bodies => SelectFilter {
                bodies: true,
                mesh_bodies: true,
                ..none
            },
            FieldKind::Faces => SelectFilter {
                body_faces: true,
                ..none
            },
            FieldKind::Edges => SelectFilter {
                body_edges: true,
                ..none
            },
            FieldKind::FacesAndEdges => SelectFilter {
                body_faces: true,
                body_edges: true,
                ..none
            },
            // Profile findet ein eigener Durchgang (`window_select::find_profiles`).
            FieldKind::Profiles(_) => none,
            // Isokurven nehmen keine Netzkörper.
            FieldKind::SurfaceTargets => SelectFilter {
                bodies: true,
                body_faces: true,
                ..none
            },
        }
    }
}

/// Welcher Wahlmodus das Fenster bekommt (das Ziel von [`AppState::deliver_window`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Target {
    Profiles(FeatureId),
    /// Ein Feld „Körper“ mit [`ComPick`].
    Com(ComSlot),
    Interference,
    Iso,
    Comb,
    /// „Umgrenzung“ von „Anfangsknoten und Umgrenzung“ ([`crate::select_seed::SeedPick`]).
    SeedBoundary,
    /// Verrunden/Fase: `marked_edges`.
    MarkedEdges,
}

/// Die Wahlmodi mit [`ComPick`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ComSlot {
    Com,
    Zebra,
    Curvature,
    MinRadius,
    Draft,
    Access,
}

impl Target {
    fn kind(self) -> FieldKind {
        match self {
            Target::Profiles(sk) => FieldKind::Profiles(sk),
            Target::Com(_) | Target::Interference => FieldKind::Bodies,
            Target::Iso => FieldKind::SurfaceTargets,
            Target::Comb | Target::MarkedEdges => FieldKind::Edges,
            Target::SeedBoundary => FieldKind::FacesAndEdges,
        }
    }
}

/// Wendet `mode` mit den gefundenen Elementen `found` auf die Liste `list` an: ersetzen,
/// dazunehmen (ohne Doppel) oder jedes umschalten. `true`, wenn sich die Liste geändert hat. Ein
/// leeres Ergebnis ändert nichts, auch beim Ersetzen: Ein Fenster ins Leere (oder ein Klick, der
/// knapp zum Fenster wurde) leert kein Dialogfeld (Abschlussprüfung TP 8).
pub fn apply_mode<T: PartialEq + Clone>(list: &mut Vec<T>, found: &[T], mode: SelectMode) -> bool {
    if found.is_empty() {
        return false;
    }
    let before = list.clone();
    match mode {
        SelectMode::Replace => {
            list.clear();
            for f in found {
                if !list.contains(f) {
                    list.push(f.clone());
                }
            }
        }
        SelectMode::Add => {
            for f in found {
                if !list.contains(f) {
                    list.push(f.clone());
                }
            }
        }
        SelectMode::Toggle => {
            let mut seen: Vec<&T> = Vec::new();
            for f in found {
                if seen.contains(&f) {
                    continue;
                }
                seen.push(f);
                match list.iter().position(|x| x == f) {
                    Some(i) => {
                        list.remove(i);
                    }
                    None => list.push(f.clone()),
                }
            }
        }
    }
    *list != before
}

/// Holt das Fenster eines Felds „Körper“ ab und wendet es auf `bodies` an (Körperindizes in
/// `state.bodies`, unbekannte fallen weg). `true`, wenn sich das Feld geändert hat.
pub fn take_body_window(
    state: &AppState,
    window: Option<(Vec<usize>, SelectMode)>,
    bodies: &mut Vec<BodyKey>,
) -> bool {
    let Some((found, mode)) = window else {
        return false;
    };
    let keys: Vec<BodyKey> = found
        .iter()
        .filter_map(|&i| state.bodies.get(i))
        .map(|b| state.document.body_key(b.source))
        .collect();
    apply_mode(bodies, &keys, mode)
}

/// Körperindizes der Treffer (ganze Körper).
fn bodies_of(picks: &[Pick]) -> Vec<usize> {
    picks
        .iter()
        .filter_map(|p| match p {
            Pick::Body(j) => Some(*j),
            _ => None,
        })
        .collect()
}

fn edges_of(picks: &[Pick]) -> Vec<EdgeRef> {
    picks
        .iter()
        .filter_map(|p| match p {
            Pick::Edge(e) => Some(*e),
            _ => None,
        })
        .collect()
}

impl AppState {
    /// Ein Wahlmodus eines Dialogs oder ein anderer Modus, der die linke Taste in der Ansicht
    /// braucht (die Zweige der Klickkette in `viewport.rs` vor der normalen Auswahl, dazu das
    /// Markieren von Kanten und die Skizze).
    pub(crate) fn pick_mode_active(&self) -> bool {
        self.pending_pick.is_some()
            || self.pull_pick.is_some()
            || self.plane_pick.is_some()
            || self.extrude_view_pick
            || self.measure_pick.is_some()
            || self.com_pick.is_some()
            || self.boundary_pick.is_some()
            || self.seed_pick.is_some()
            || self.interference_pick.is_some()
            || self.zebra_pick.is_some()
            || self.curvature_pick.is_some()
            || self.draft_pick.is_some()
            || self.access_pick.is_some()
            || self.min_radius_pick.is_some()
            || self.iso_pick.is_some()
            || self.comb_pick.is_some()
            || self.profile_pick.is_some()
            // Wie die Klickkette: „Im Modell wählen“ gilt nur, solange nichts gewählt ist.
            || self.model_pick.as_ref().is_some_and(|p| p.done.is_none())
            || self.edge_picking
            || self.material_drag.is_some()
            || self.appearance_drag.is_some()
            || self.calibrate.is_some()
            || self.sketch_session.is_some()
    }

    /// Das Ziel eines Fensters: der erste Wahlmodus in der Reihenfolge der Klickkette; ein
    /// Einzelfeld oder ein anderer Modus davor ergibt `None`.
    fn window_target(&self) -> Option<Target> {
        if self.sketch_session.is_some()
            || self.material_drag.is_some()
            || self.appearance_drag.is_some()
            || self.calibrate.is_some()
            || self.model_pick.as_ref().is_some_and(|p| p.done.is_none())
        {
            return None;
        }
        if let Some(p) = &self.profile_pick {
            return Some(Target::Profiles(p.sketch));
        }
        if self.pending_pick.is_some() {
            return None;
        }
        // Entformschräge und Zugänglichkeit: im Feld „Richtung“ ein Einzelfeld.
        let direction = crate::pull_pick::picking_direction(self);
        let target = if self.com_pick.is_some() {
            Target::Com(ComSlot::Com)
        } else if let Some(p) = &self.seed_pick {
            // „Anfangsknoten und Umgrenzung“: „Umgrenzung“ nimmt mehrere Flächen und Kanten,
            // „Ausgangsfläche“ ist ein Einzelfeld.
            if p.field != crate::select_seed::SeedField::Boundary {
                return None;
            }
            Target::SeedBoundary
        } else if self.interference_pick.is_some() {
            Target::Interference
        } else if self.zebra_pick.is_some() {
            Target::Com(ComSlot::Zebra)
        } else if self.curvature_pick.is_some() {
            Target::Com(ComSlot::Curvature)
        } else if self.min_radius_pick.is_some() {
            Target::Com(ComSlot::MinRadius)
        } else if self.iso_pick.is_some() {
            Target::Iso
        } else if self.comb_pick.is_some() {
            Target::Comb
        } else if self.draft_pick.is_some() {
            if direction {
                return None;
            }
            Target::Com(ComSlot::Draft)
        } else if self.access_pick.is_some() {
            if direction {
                return None;
            }
            Target::Com(ComSlot::Access)
        } else if self.measure_pick.is_some()
            || self.plane_pick.is_some()
            // „Schwerpunkt“ von „Nach Begrenzung auswählen“ ist ein Einzelfeld.
            || self.boundary_pick.is_some()
        {
            return None;
        } else if self.edge_picking {
            Target::MarkedEdges
        } else {
            return None;
        };
        Some(target)
    }

    /// Das aktive Dialogfeld mit mehreren Werten, das ein Fenster füllt; `None` ohne Dialog
    /// (dann wählt das Fenster im Modell) oder bei einem Einzelfeld bzw. anderen Wahlmodus.
    pub fn active_multi_field(&self) -> Option<FieldKind> {
        self.window_target().map(Target::kind)
    }

    fn com_slot(&mut self, slot: ComSlot) -> &mut Option<ComPick> {
        match slot {
            ComSlot::Com => &mut self.com_pick,
            ComSlot::Zebra => &mut self.zebra_pick,
            ComSlot::Curvature => &mut self.curvature_pick,
            ComSlot::MinRadius => &mut self.min_radius_pick,
            ComSlot::Draft => &mut self.draft_pick,
            ComSlot::Access => &mut self.access_pick,
        }
    }

    /// Legt die Treffer `picks` eines Fensters mit dem Modus `mode` in das aktive Feld der Art
    /// `kind` (sonst nichts). Die Klicklisten bekommen das Ergebnis samt Modus in ihr `window`
    /// (das Fenster des Dialogs wendet ihn beim Abholen an); Verrunden/Fase wenden ihn sofort
    /// auf `marked_edges` an. Profile kommen über [`AppState::deliver_profile_window`].
    /// Modellauswahl und Nutzerfilter bleiben unberührt. Findet das Fenster nichts von der Art
    /// des Felds, ändert sich das Feld in keinem Modus (es bekommt gar kein Ergebnis).
    pub fn deliver_window(&mut self, kind: FieldKind, picks: Vec<Pick>, mode: SelectMode) {
        let Some(target) = self.window_target().filter(|t| t.kind() == kind) else {
            return;
        };
        match target {
            Target::Profiles(_) => {}
            Target::Com(slot) => {
                let found = bodies_of(&picks);
                if let Some(p) = self.com_slot(slot).as_mut()
                    && !found.is_empty()
                {
                    p.window = Some((found, mode));
                }
            }
            Target::Interference => {
                let found = bodies_of(&picks);
                if let Some(p) = self.interference_pick.as_mut()
                    && !found.is_empty()
                {
                    p.window = Some((found, mode));
                }
            }
            Target::Iso => {
                let found = picks
                    .iter()
                    .filter_map(|p| match p {
                        Pick::Body(j) => Some(crate::iso_dialog::IsoClick::Body(*j)),
                        Pick::Face(f) => Some(crate::iso_dialog::IsoClick::Face {
                            body: f.body,
                            face: f.face,
                        }),
                        _ => None,
                    })
                    .collect::<Vec<_>>();
                if let Some(p) = self.iso_pick.as_mut()
                    && !found.is_empty()
                {
                    p.window = Some((found, mode));
                }
            }
            Target::Comb => {
                let found = edges_of(&picks)
                    .into_iter()
                    .map(|e| (e.body, e.edge))
                    .collect::<Vec<_>>();
                if let Some(p) = self.comb_pick.as_mut()
                    && !found.is_empty()
                {
                    p.window = Some((found, mode));
                }
            }
            Target::SeedBoundary => {
                let found: Vec<Pick> = picks
                    .into_iter()
                    .filter(|p| matches!(p, Pick::Face(_) | Pick::Edge(_)))
                    .collect();
                if let Some(p) = self.seed_pick.as_mut()
                    && !found.is_empty()
                {
                    p.window = Some((found, mode));
                }
            }
            Target::MarkedEdges => self.window_edge_marks(&edges_of(&picks), mode),
        }
    }

    /// Profile eines Fensters (Indizes in `profiles()` der Skizze `sketch`) für die Profilwahl;
    /// der Dialog wendet den Modus beim Abholen an ([`crate::profile_pick::take_click`]).
    pub fn deliver_profile_window(
        &mut self,
        sketch: FeatureId,
        found: Vec<usize>,
        mode: SelectMode,
    ) {
        if let Some(p) = self.profile_pick.as_mut()
            && p.sketch == sketch
            && !found.is_empty()
        {
            p.window = Some((found, mode));
        }
    }

    /// Verrunden/Fase: `mode` auf die markierten Kanten anwenden. Jede gefundene Kante zählt mit
    /// `chain_marking` samt ihrer Tangentenkette (wie [`AppState::toggle_edge_mark`]). Die
    /// Markierung gehört zu einem Körper: Es gilt der Körper der bestehenden Markierung, wenn das
    /// Fenster Kanten von ihm fand, sonst der erste gefundene Körper; Kanten anderer Körper fallen
    /// weg. Wechselt der Körper, ersetzen seine Kanten die Markierung (wie ein Klick auf die
    /// Kante eines anderen Körpers). Die Modellauswahl bleibt, wie sie ist.
    pub(crate) fn window_edge_marks(&mut self, found: &[EdgeRef], mode: SelectMode) {
        let current = self.marked_edges.first().map(|m| m.body);
        let body = match current {
            Some(b) if found.iter().any(|e| e.body == b) => Some(b),
            _ => found.first().map(|e| e.body),
        };
        let mut group: Vec<EdgeRef> = Vec::new();
        if let Some(body) = body
            && let Some(b) = self.bodies.get(body)
        {
            for e in found.iter().filter(|e| e.body == body) {
                if b.solid.edges.get(e.edge).is_none() {
                    continue;
                }
                let chain: Vec<EdgeRef> = if self.chain_marking {
                    planora_kernel::blend::chain::tangent_chain(&b.solid, e.edge)
                        .into_iter()
                        .map(|edge| EdgeRef { body, edge })
                        .collect()
                } else {
                    vec![*e]
                };
                for g in chain {
                    if !group.contains(&g) {
                        group.push(g);
                    }
                }
            }
        }
        let mut marks = self.marked_edges.clone();
        let changed = match body {
            // Leeres Ergebnis: Die Markierung bleibt in jedem Modus.
            _ if group.is_empty() => false,
            Some(b) if current.is_some_and(|c| c != b) => {
                marks = group;
                true
            }
            _ => apply_mode(&mut marks, &group, mode),
        };
        if changed {
            self.marked_edges = marks;
            self.rebuild_scene();
        }
    }
}
