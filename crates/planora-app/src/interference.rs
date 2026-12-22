//! Befehl „Interferenz“ (Prüfen → Interferenz …, Kollision, Spec „Ablauf wie Fusion“): Das
//! Eingabefenster hat eine Körperliste und das Kästchen „Berührende Flächen einbeziehen“. Solange
//! es offen ist, nehmen Klicks auf Körper in Ansicht und Browser den Körper in die Liste auf oder
//! heraus ([`InterferencePick`], wie beim Schwerpunkt). „Berechnen“ startet einen [`Job`], der
//! alle Paare der prüfbaren Körper nacheinander rechnet ([`crate::interference_job`]); die
//! Oberfläche bleibt bedienbar, der Balken zählt fertige Paare.
//!
//! Der Befehl ändert das Dokument nie: Kein Eintrag, kein Rückgängig-Schritt, kein „•“ am Tab.
//! Das Fenster liegt am Tab ([`crate::workspace::DocTab::interference_dialog`]); wechselt der Tab,
//! läuft der Auftrag weiter und das Fenster ist beim Zurückkehren wieder da.
//!
//! Das Ende der Rechnung: Mit Treffern entsteht [`Stage::Results`] (die Gruppen nummeriert), ohne
//! [`Stage::NothingFound`]. Das Ergebnisfenster „Interferenzergebnisse“ zeigt die Gruppen als
//! sortierbare Liste; die Überschneidungen werden durchscheinend über dem Modell gezeichnet
//! ([`overlay_of`], Berührungen nur als Umriss). Haben sich Körper oder Zeitleiste geändert, gelten
//! die Ergebnisse nicht mehr: Das Fenster sagt es und bietet „Neu berechnen“ an.

use crate::dialog::{Dialog, DialogSize};
use crate::interference_job::{
    PairCheck, PairOutcome, candidate_pairs, check_pair, overlap_threshold,
};
use crate::interference_mesh::{is_closed, mesh_pair_overlaps};
use crate::jobs::{Job, Poll};
use crate::mass_cache::body_index;
use crate::state::{AppState, BodyKind};
use crate::theme;
use crate::view_panes::PaneView;
use crate::workspace::{DocTab, Workspace};
use egui::{Rect, Shape, Stroke};
use planora_drawing::BodyKey;
use planora_exchange::{ExchangeMesh, MeshTransform, Progress};
use planora_i18n::tr;
use planora_kernel::Solid;
use planora_math::{DVec3, Tolerance};
use planora_mesh::Mesh;
use planora_render::{OverlayDraw, overlay_edges, overlay_triangles};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// Klicks auf Körper für das Feld „Körper“ des offenen Fensters.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct InterferencePick {
    /// Angeklickte Körper (Indizes in `bodies`), noch nicht vom Fenster abgeholt.
    pub clicked: Vec<usize>,
    /// Körper unter dem Zeiger (Hervorhebung).
    pub hover: Option<usize>,
    /// Die Körper in der Liste (das Fenster setzt sie je Bild): Umrisse in der Ansicht.
    pub chosen: Vec<usize>,
    /// Ergebnis eines Fensters in der Ansicht (Körperindizes) mit seinem Modus, noch nicht
    /// abgeholt ([`crate::window_target`]).
    pub window: Option<(Vec<usize>, crate::selection::SelectMode)>,
}

/// Wovon ein Ergebnis abhängt: ändert sich eines davon, ist es veraltet.
#[derive(Clone, Debug, PartialEq)]
pub struct ResultKey {
    /// Die gewählten Körper.
    pub bodies: Vec<BodyKey>,
    /// Das Kästchen „Berührende Flächen einbeziehen“.
    pub include_contacts: bool,
    /// Stand der Körperliste ([`AppState::bodies_revision`]).
    pub revision: u64,
    /// Stand der Zeitleiste (`Document::marker`).
    pub marker: usize,
}

/// Spalten der Ergebnisliste.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Column {
    Group,
    BodyA,
    BodyB,
    Volume,
}

/// Eine Gruppe: ein Körperpaar mit Durchdringung, Berührung oder Fehler.
#[derive(Clone, Debug)]
pub struct Group {
    /// Nummer ab 1 (Überlappungen nach Volumen absteigend, dann Fehler, dann Berührungen).
    pub number: usize,
    pub a: BodyKey,
    pub b: BodyKey,
    pub outcome: PairOutcome,
}

/// Ergebnis einer Rechnung mit Treffern.
#[derive(Clone, Debug)]
pub struct Results {
    pub key: ResultKey,
    pub groups: Vec<Group>,
    /// Die Berührprüfung kannte bei mindestens einem Paar nicht alle Flächenarten.
    pub contact_unsupported: bool,
    /// Sortierung der Liste: Spalte und aufsteigend.
    pub sort: (Column, bool),
    /// „Alle Interferenzen zeigen“.
    pub show_all: bool,
    /// Die gewählte Gruppe (Index in `groups`).
    pub selected: Option<usize>,
    /// Zeichendaten je Gruppe (gleiche Reihenfolge wie `groups`), einmal beim Ergebnis gebaut.
    pub draws: Arc<Vec<GroupDraw>>,
}

/// Was die Ansicht von einer Gruppe zeichnet.
#[derive(Clone, Debug, Default)]
pub struct GroupDraw {
    /// Gruppennummer (bestimmt die Farbe).
    pub number: usize,
    /// Überschneidungskörper (nur bei Überlappung).
    pub mesh: Option<Mesh>,
    /// Umrisse der Berührflächen (nur bei Berührung) als Linienzüge; geschlossene wiederholen
    /// den Anfangspunkt am Ende, offene nicht.
    pub outlines: Vec<Vec<DVec3>>,
}

impl Results {
    /// Ergebnisse aus den Gruppen: Sortierung nach Gruppennummer aufsteigend, „Alle Interferenzen
    /// zeigen“ an, keine Zeile gewählt.
    pub fn from_groups(key: ResultKey, groups: Vec<Group>) -> Results {
        let draws = groups
            .iter()
            .map(|g| match &g.outcome {
                PairOutcome::Overlap { mesh, .. } => GroupDraw {
                    number: g.number,
                    mesh: Some(mesh.clone()),
                    outlines: Vec::new(),
                },
                PairOutcome::Contact { outlines } => GroupDraw {
                    number: g.number,
                    mesh: None,
                    outlines: outlines.clone(),
                },
                _ => GroupDraw {
                    number: g.number,
                    ..GroupDraw::default()
                },
            })
            .collect();
        Results {
            key,
            groups,
            contact_unsupported: false,
            sort: (Column::Group, true),
            show_all: true,
            selected: None,
            draws: Arc::new(draws),
        }
    }

    /// Ein Klick auf die Überschrift `col`: sortiert danach aufsteigend, ein zweiter Klick auf
    /// dieselbe Spalte kehrt die Reihenfolge um. Die Gruppennummer bleibt am Paar.
    pub fn click_header(&mut self, col: Column) {
        self.sort = if self.sort.0 == col {
            (col, !self.sort.1)
        } else {
            (col, true)
        };
    }

    /// Die Indizes der Gruppen in der Reihenfolge der Liste.
    pub fn order(&self, state: &AppState) -> Vec<usize> {
        let names: Vec<(String, String)> = self
            .groups
            .iter()
            .map(|g| {
                (
                    body_name(state, g.a).to_lowercase(),
                    body_name(state, g.b).to_lowercase(),
                )
            })
            .collect();
        let volume = |i: usize| match &self.groups[i].outcome {
            PairOutcome::Overlap { volume, .. } => *volume,
            PairOutcome::Contact { .. } => 0.0,
            // Netzüberschneidung ohne Volumen: unter den Volumen, über „nicht berechenbar“.
            PairOutcome::MeshOverlap => -0.5,
            // Nicht berechenbar: unter allen Volumen.
            _ => -1.0,
        };
        let mut idx: Vec<usize> = (0..self.groups.len()).collect();
        idx.sort_by(|&x, &y| {
            let by_number = self.groups[x].number.cmp(&self.groups[y].number);
            match self.sort.0 {
                Column::Group => by_number,
                Column::BodyA => names[x].0.cmp(&names[y].0).then(by_number),
                Column::BodyB => names[x].1.cmp(&names[y].1).then(by_number),
                Column::Volume => volume(x).total_cmp(&volume(y)).then(by_number),
            }
        });
        if !self.sort.1 {
            idx.reverse();
        }
        idx
    }

    /// Die Ergebnisse stammen von einem anderen Stand der Körper oder der Zeitleiste.
    pub fn is_stale(&self, state: &AppState) -> bool {
        self.key.revision != state.bodies_revision || self.key.marker != state.document.marker()
    }
}

/// Name des Körpers `key`; ein Körper, den es nicht mehr gibt, heißt „gelöscht“.
fn body_name(state: &AppState, key: BodyKey) -> String {
    body_index(state, key)
        .map(|i| state.bodies[i].name.clone())
        .unwrap_or_else(|| tr!("analysis-body-gone"))
}

/// Text der Spalte „Volumen“ und, wo es kein Volumen gibt (nicht berechenbar, Netzkörper), der
/// Grund (Tooltip).
pub fn volume_cell(outcome: &PairOutcome) -> (String, Option<String>) {
    match outcome {
        PairOutcome::Overlap { volume, .. } => (planora_i18n::fmt_volume(*volume), None),
        PairOutcome::MeshOverlap => (
            tr!("interference-mesh-overlap"),
            Some(tr!("interference-mesh-no-volume")),
        ),
        PairOutcome::Failed(reason) => (tr!("interference-not-computable"), Some(reason.clone())),
        _ => (planora_i18n::fmt_volume(0.0), None),
    }
}

/// Was die Ansicht von den Ergebnissen zeichnet; das Fenster setzt es je Bild
/// ([`crate::state::AppState::interference_view`]).
#[derive(Clone, Debug)]
pub struct InterferenceView {
    draws: Arc<Vec<GroupDraw>>,
    show_all: bool,
    selected: Option<usize>,
    /// Die Körper der gewählten Zeile (Indizes in `bodies`): Auswahlumrandung.
    pub outlined: Vec<usize>,
}

/// Deckkraft der Überschneidungskörper (Spec „Anzeige“), blass wenn eine andere Zeile gewählt ist.
const FACE_ALPHA: f32 = 0.55;
const FACE_ALPHA_DIM: f32 = 0.18;
/// Deckkraft der Kanten und Umrisse: voll, blass bei anderer gewählter Zeile.
const EDGE_ALPHA: f32 = 1.0;
const EDGE_ALPHA_DIM: f32 = 0.35;

fn rgba(c: egui::Color32, alpha: f32) -> [f32; 4] {
    [
        c.r() as f32 / 255.0,
        c.g() as f32 / 255.0,
        c.b() as f32 / 255.0,
        alpha,
    ]
}

/// Die Überlagerung dieses Bildes aus den Ergebnissen des Tabs; `eye` sortiert die Dreiecke nach
/// Tiefe. Leer, wenn keine (oder veraltete) Ergebnisse offen sind.
pub fn overlay_of(state: &AppState, eye: DVec3) -> OverlayDraw {
    let mut out = OverlayDraw::default();
    let Some(v) = &state.interference_view else {
        return out;
    };
    let mut faces: Vec<(&Mesh, [f32; 4])> = Vec::new();
    for (i, d) in v.draws.iter().enumerate() {
        let chosen = v.selected == Some(i);
        if !(v.show_all || chosen) {
            continue;
        }
        let dimmed = v.selected.is_some() && !chosen;
        let color = theme::interference_color(d.number);
        let edge = if dimmed { EDGE_ALPHA_DIM } else { EDGE_ALPHA };
        if let Some(mesh) = &d.mesh {
            let face = if dimmed { FACE_ALPHA_DIM } else { FACE_ALPHA };
            faces.push((mesh, rgba(color, face)));
            out.lines.extend(overlay_edges(mesh, rgba(color, edge)));
        } else {
            let line = if chosen {
                color
            } else {
                theme::INTERFERENCE_CONTACT
            };
            for o in &d.outlines {
                out.lines.extend(outline_lines(o, rgba(line, edge)));
            }
        }
    }
    out.triangles = overlay_triangles(&faces, eye);
    out
}

/// Linienpaare eines Umrisses: nur Strecken zwischen benachbarten Punkten. Geschlossene Umrisse
/// wiederholen den Anfangspunkt am Ende, offene bekommen so keine Schlussstrecke.
fn outline_lines(
    outline: &[DVec3],
    color: [f32; 4],
) -> impl Iterator<Item = planora_render::LineVertex> + '_ {
    outline
        .windows(2)
        .flatten()
        .map(move |p| planora_render::LineVertex {
            position: [p.x as f32, p.y as f32, p.z as f32],
            color,
        })
}

/// Was die Rechnung liefert: die Paare mit Befund und ob die Berührprüfung Lücken hatte.
struct Output {
    hits: Vec<(BodyKey, BodyKey, PairOutcome)>,
    contact_unsupported: bool,
}

/// Eine laufende Rechnung.
pub struct Run {
    job: Job<Option<Output>>,
    cancel: Arc<AtomicBool>,
    key: ResultKey,
}

impl Run {
    /// Anteil fertiger Paare (0 bis 1).
    pub fn fraction(&self) -> f32 {
        self.job.fraction()
    }

    /// Bricht ab: der Kernel prüft das Zeichen bei jedem Rechenschritt.
    fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
        self.job.cancel();
    }
}

impl Drop for Run {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

impl std::fmt::Debug for Run {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Run").field("key", &self.key).finish()
    }
}

/// Wo das Fenster steht.
#[derive(Debug)]
pub enum Stage {
    /// Körper wählen.
    Input,
    /// Die Paare werden gerechnet.
    Running(Run),
    /// Es gibt Treffer.
    Results(Results),
    /// Die Rechnung fand nichts: die Meldung steht im Eingabefenster.
    NothingFound,
}

/// Befehlsfenster „Interferenz“ eines Tabs.
#[derive(Debug)]
pub struct InterferenceDialog {
    /// Die gewählten Körper (Liste „Körper“).
    pub bodies: Vec<BodyKey>,
    /// „Berührende Flächen einbeziehen“ (am Anfang aus).
    pub include_contacts: bool,
    pub stage: Stage,
}

// ---- Auswahl im Befehlsfenster ----------------------------------------------------------------

/// Eingabe der Ansicht, solange das Eingabefenster offen ist: Der Körper unter dem Zeiger wird
/// Hover, ein Klick darauf nimmt ihn in die Liste auf oder heraus.
pub fn pick_input(response: &egui::Response, rect: Rect, state: &mut AppState) {
    let mut hover = None;
    let mut clicked = None;
    if let Some(p) = response.hover_pos() {
        let cursor = glam::Vec2::new(p.x - rect.left(), p.y - rect.top());
        let viewport = glam::Vec2::new(rect.width(), rect.height());
        hover = state
            .pick_with(cursor, viewport, crate::state::PickFilter::GEOMETRY)
            .and_then(crate::state::pick_body_of);
        if response.clicked() {
            clicked = hover;
        }
    }
    if let Some(pick) = state.interference_pick.as_mut() {
        pick.hover = hover;
        if let Some(b) = clicked {
            pick.clicked.push(b);
        }
    }
}

/// Umrisse der Körper in der Liste des Eingabefensters.
pub fn pick_outlines(state: &AppState, pv: &PaneView) -> Vec<Shape> {
    let stroke = Stroke::new(2.0, theme::accent(state.dark));
    let (chosen, hover) = match &state.interference_pick {
        Some(p) => (p.chosen.as_slice(), p.hover),
        None => (&[][..], None),
    };
    // Im Ergebnisfenster: die beiden Körper der gewählten Zeile.
    let outlined = state
        .interference_view
        .as_ref()
        .map_or(&[][..], |v| v.outlined.as_slice());
    chosen
        .iter()
        .chain(outlined)
        .copied()
        .chain(hover)
        .filter(|&b| b < state.bodies.len() && !state.is_body_hidden(b))
        .flat_map(|b| crate::material_dialog::body_outline(state, pv, b, stroke))
        .collect()
}

// ---- Rechnung ---------------------------------------------------------------------------------

/// Die prüfbaren Körper der Liste (Indizes in `bodies`): alle, die es noch gibt. Netzkörper und
/// ausgeblendete Körper zählen mit (Spec Z. 205).
fn checkable(state: &AppState, keys: &[BodyKey]) -> Vec<usize> {
    keys.iter().filter_map(|&k| body_index(state, k)).collect()
}

/// Ein Körper für die Rechnung: der exakte Körper (B-Rep) oder das Netz (Netzkörper).
enum BodyShape {
    /// `mesh`: das Anzeigenetz, nur gefüllt, wenn ein Netzkörper in der Liste steht.
    Solid { solid: Solid, mesh: Mesh },
    /// Netzkörper aus seiner Quelle (das volle Netz, nicht das gekürzte Anzeigenetz); `closed`
    /// aus dem Prüfbericht, falls es einen gibt. Der Auftrag baut daraus [`BodyShape::Mesh`].
    Source {
        mesh: Arc<ExchangeMesh>,
        transform: MeshTransform,
        closed: Option<bool>,
    },
    /// Das volle Netz in Millimetern und ob es geschlossen ist (einmal je Körper bestimmt).
    Mesh { mesh: Mesh, closed: bool },
}

impl BodyShape {
    /// Baut aus einer Netzquelle das volle Netz; andere Körper bleiben.
    fn resolved(self) -> BodyShape {
        let BodyShape::Source {
            mesh,
            transform,
            closed,
        } = self
        else {
            return self;
        };
        let full = Mesh {
            positions: mesh
                .positions
                .iter()
                .map(|p| transform.apply(DVec3::new(p[0].into(), p[1].into(), p[2].into())))
                .collect(),
            indices: mesh.indices.clone(),
            ..Mesh::default()
        };
        let closed = closed.unwrap_or_else(|| is_closed(&full));
        BodyShape::Mesh { mesh: full, closed }
    }

    /// Das Netz und ob es ein Innen hat (B-Rep-Körper sind geschlossen).
    fn mesh(&self) -> (&Mesh, bool) {
        match self {
            BodyShape::Solid { mesh, .. } => (mesh, true),
            BodyShape::Mesh { mesh, closed } => (mesh, *closed),
            BodyShape::Source { .. } => unreachable!("sources are resolved before checking"),
        }
    }
}

/// Prüft das Paar `(a, b)`: zwei B-Rep-Körper über den Kern, sonst (mindestens ein Netzkörper)
/// über die Netze, ohne Volumen.
fn check_shapes(
    a: &BodyShape,
    b: &BodyShape,
    bounds: ((DVec3, DVec3), (DVec3, DVec3)),
    include_contacts: bool,
    mass_tol: f64,
    cancel: &AtomicBool,
) -> Option<PairCheck> {
    match (a, b) {
        (BodyShape::Solid { solid: sa, .. }, BodyShape::Solid { solid: sb, .. }) => check_pair(
            sa,
            sb,
            include_contacts,
            mass_tol,
            overlap_threshold(bounds.0, bounds.1),
            cancel,
        ),
        _ => {
            let ((ma, ca), (mb, cb)) = (a.mesh(), b.mesh());
            let hit = mesh_pair_overlaps(ma, ca, mb, cb, cancel)?;
            Some(PairCheck {
                outcome: if hit {
                    PairOutcome::MeshOverlap
                } else {
                    PairOutcome::Clear
                },
                contact_unsupported: false,
            })
        }
    }
}

/// Hüllquader des Netzes (leer: Nullquader).
fn mesh_bounds(mesh: &Mesh) -> (DVec3, DVec3) {
    let Some(&first) = mesh.positions.first() else {
        return (DVec3::ZERO, DVec3::ZERO);
    };
    mesh.positions
        .iter()
        .fold((first, first), |(lo, hi), p| (lo.min(*p), hi.max(*p)))
}

/// Rechnet alle Paare der Körper nacheinander; `None`, wenn abgebrochen. Der Fortschritt zählt
/// fertige Paare.
fn compute(
    bodies: Vec<(BodyKey, BodyShape, (DVec3, DVec3))>,
    include_contacts: bool,
    mass_tol: f64,
    cancel: &AtomicBool,
    progress: &Progress,
) -> Option<Output> {
    // Netzkörper: das volle Netz aus der Quelle, samt eigener Hülle (das Anzeigenetz kann gekürzt sein).
    let bodies: Vec<_> = bodies
        .into_iter()
        .map(|(key, shape, bounds)| match shape.resolved() {
            BodyShape::Mesh { mesh, closed } => {
                let bounds = mesh_bounds(&mesh);
                (key, BodyShape::Mesh { mesh, closed }, bounds)
            }
            other => (key, other, bounds),
        })
        .collect();
    let bounds: Vec<_> = bodies.iter().map(|b| b.2).collect();
    let pairs = candidate_pairs(&bounds, Tolerance::default().linear);
    progress.set_total(pairs.len() as u64);
    let mut out = Output {
        hits: Vec::new(),
        contact_unsupported: false,
    };
    for (i, j) in pairs {
        if progress.is_cancelled() || cancel.load(Ordering::Relaxed) {
            return None;
        }
        let check = check_shapes(
            &bodies[i].1,
            &bodies[j].1,
            (bodies[i].2, bodies[j].2),
            include_contacts,
            mass_tol,
            cancel,
        )?;
        out.contact_unsupported |= check.contact_unsupported;
        if !matches!(check.outcome, PairOutcome::Clear) {
            out.hits.push((bodies[i].0, bodies[j].0, check.outcome));
        }
        progress.advance(1);
    }
    Some(out)
}

/// Startet die Rechnung über die prüfbaren Körper der Liste; `None`, wenn weniger als zwei
/// übrig sind.
fn start(ctx: &egui::Context, state: &AppState, dialog: &InterferenceDialog) -> Option<Run> {
    let ok = checkable(state, &dialog.bodies);
    if ok.len() < 2 {
        return None;
    }
    // Anzeigenetze der B-Rep-Körper nur, wenn ein Netzkörper dabei ist (Netz gegen B-Rep).
    let with_meshes = ok.iter().any(|&i| state.bodies[i].kind == BodyKind::Mesh);
    let bodies: Vec<_> = ok
        .iter()
        .map(|&i| {
            let b = &state.bodies[i];
            let shape = if let Some((mesh, transform)) = (b.kind == BodyKind::Mesh)
                .then(|| state.document.mesh_body(b.source.feature))
                .flatten()
            {
                BodyShape::Source {
                    mesh: Arc::clone(mesh),
                    transform,
                    closed: b.mesh_report.as_ref().map(|r| r.closed),
                }
            } else if b.kind == BodyKind::Mesh {
                // Ohne Quelle bleibt das Anzeigenetz.
                BodyShape::Mesh {
                    mesh: b.mesh.clone(),
                    closed: b.mesh_report.as_ref().is_some_and(|r| r.closed),
                }
            } else {
                BodyShape::Solid {
                    solid: Solid::clone(&b.solid),
                    mesh: if with_meshes {
                        b.mesh.clone()
                    } else {
                        Mesh::default()
                    },
                }
            };
            (state.document.body_key(b.source), shape, b.bounds)
        })
        .collect();
    let key = ResultKey {
        bodies: dialog.bodies.clone(),
        include_contacts: dialog.include_contacts,
        revision: state.bodies_revision,
        marker: state.document.marker(),
    };
    let include_contacts = dialog.include_contacts;
    // Wie im Fenster „Eigenschaften“: Das Volumen rechnet mit der Genauigkeit der Einstellung.
    let mass_tol = state.mass_cache.accuracy.tolerance();
    let cancel = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&cancel);
    let repaint = ctx.clone();
    let job = Job::spawn_notify(
        Arc::new(Progress::new()),
        move || repaint.request_repaint(),
        move |progress| compute(bodies, include_contacts, mass_tol, &flag, progress),
    );
    Some(Run { job, cancel, key })
}

/// Baut aus dem Befund die Gruppen: Überlappungen nach Volumen absteigend, dann Netzüberschneidungen,
/// dann Fehler, dann Berührungen, durchnummeriert ab 1. Paare ohne Befund kommen nicht vor.
fn groups_of(hits: Vec<(BodyKey, BodyKey, PairOutcome)>) -> Vec<Group> {
    let rank = |o: &PairOutcome| match o {
        PairOutcome::Overlap { .. } => 0,
        PairOutcome::MeshOverlap => 1,
        PairOutcome::Failed(_) => 2,
        _ => 3,
    };
    let volume = |o: &PairOutcome| match o {
        PairOutcome::Overlap { volume, .. } => *volume,
        _ => 0.0,
    };
    let mut hits: Vec<_> = hits
        .into_iter()
        .filter(|h| !matches!(h.2, PairOutcome::Clear))
        .collect();
    hits.sort_by(|x, y| {
        rank(&x.2)
            .cmp(&rank(&y.2))
            .then_with(|| volume(&y.2).total_cmp(&volume(&x.2)))
    });
    hits.into_iter()
        .enumerate()
        .map(|(n, (a, b, outcome))| Group {
            number: n + 1,
            a,
            b,
            outcome,
        })
        .collect()
}

/// Stand nach der Rechnung: mit Treffern die Ergebnisse, sonst „nichts gefunden“.
fn finish(run: Run, out: Output) -> Stage {
    let groups = groups_of(out.hits);
    if groups.is_empty() {
        return Stage::NothingFound;
    }
    Stage::Results(Results {
        contact_unsupported: out.contact_unsupported,
        ..Results::from_groups(run.key.clone(), groups)
    })
}

// ---- Fenster ----------------------------------------------------------------------------------

/// Was der Nutzer im Eingabefenster getan hat.
enum Event {
    None,
    Compute,
    /// „Abbrechen“ in der Eingabe: Fenster schließen.
    Close,
    /// „Abbrechen“ während der Rechnung: zurück zur Eingabe.
    StopRun,
}

/// Was der Nutzer im Ergebnisfenster getan hat (Sortieren und Wählen ändern die Ergebnisse selbst).
enum ResultsEvent {
    None,
    /// „Schließen“, Esc oder das Kreuz: der Befehl endet.
    Close,
    /// „Zurück“: zur Eingabe mit der bisherigen Körperwahl.
    Back,
    /// „Neu berechnen“ bei veralteten Ergebnissen.
    Recompute,
}

impl InterferenceDialog {
    /// Neues Fenster mit der Vorauswahl `bodies`.
    pub fn new(bodies: Vec<BodyKey>) -> InterferenceDialog {
        InterferenceDialog {
            bodies,
            include_contacts: false,
            stage: Stage::Input,
        }
    }

    /// Nimmt den Körper `key` in die Liste auf oder heraus; eine frühere Meldung „Keine
    /// Interferenzen gefunden“ gilt dann nicht mehr.
    pub fn toggle(&mut self, key: BodyKey) {
        match self.bodies.iter().position(|&b| b == key) {
            Some(i) => {
                self.bodies.remove(i);
            }
            None => self.bodies.push(key),
        }
        if matches!(self.stage, Stage::NothingFound) {
            self.stage = Stage::Input;
        }
    }

    /// „Abbrechen“ während der Rechnung: sie hört auf, es bleibt kein Teilergebnis, das Fenster
    /// geht zurück zur Eingabe.
    fn stop_run(&mut self) {
        if let Stage::Running(run) = &self.stage {
            run.cancel();
        }
        self.stage = Stage::Input;
    }

    /// Zeigt das Eingabefenster (Eingabe, Rechnung, „nichts gefunden“).
    fn show_input(&mut self, ctx: &egui::Context, state: &AppState) -> Event {
        let names: Vec<(BodyKey, String)> = self
            .bodies
            .iter()
            .map(|&k| {
                let name = body_index(state, k)
                    .map(|i| state.bodies[i].name.clone())
                    .unwrap_or_else(|| tr!("analysis-body-gone"));
                (k, name)
            })
            .collect();
        let ok = checkable(state, &self.bodies);
        let can_compute = ok.len() >= 2 && matches!(self.stage, Stage::Input | Stage::NothingFound);
        let running = match &self.stage {
            Stage::Running(run) => Some(run.fraction()),
            _ => None,
        };
        let nothing = matches!(self.stage, Stage::NothingFound);
        let some_bodies = !self.bodies.is_empty();
        let popup_open = egui::Popup::is_any_open(ctx);
        let mut include = self.include_contacts;
        let mut remove = None;
        let (mut compute_clicked, mut cancel, mut esc) = (false, false, false);
        let mut open = true;
        Dialog::new(tr!("interference-title"), DialogSize::Normal)
            .dock_key("interference")
            .id(egui::Id::unique("planora_interference_dialog"))
            .open(&mut open)
            .show_with_footer(
                ctx,
                |ui| {
                    ui.label(egui::RichText::new(tr!("interference-bodies")).strong());
                    if names.is_empty() {
                        ui.weak(tr!("interference-pick-bodies"));
                    }
                    for (k, name) in &names {
                        ui.horizontal(|ui| {
                            ui.label(name);
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    let remove_button =
                                        egui::Button::new(tr!("interference-remove")).small();
                                    if ui.add_enabled(running.is_none(), remove_button).clicked() {
                                        remove = Some(*k);
                                    }
                                },
                            );
                        });
                    }
                    ui.add_enabled(
                        running.is_none(),
                        egui::Checkbox::new(&mut include, tr!("interference-contacts")),
                    );
                    if some_bodies && ok.len() < 2 {
                        ui.weak(tr!("interference-too-few"));
                    }
                    if nothing {
                        ui.label(tr!("interference-none-found"));
                    }
                    if let Some(f) = running {
                        ui.add_space(4.0);
                        ui.label(tr!("interference-running"));
                        ui.add(egui::ProgressBar::new(f));
                    }
                    if !popup_open && crate::dialog::escape_pressed(ui, true) {
                        esc = true;
                    }
                },
                |ui| {
                    // Eigene Zeile: sonst belegt die Rechts-nach-links-Anordnung die ganze freie Höhe.
                    ui.horizontal(|ui| {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            // OK von außen (Rad) wie „Berechnen“.
                            let ok_request =
                                crate::dialog::ok_pressed(ui, running.is_none() && can_compute);
                            if running.is_none()
                                && (ok_request
                                    | ui.add_enabled(
                                        can_compute,
                                        egui::Button::new(tr!("interference-compute")),
                                    )
                                    .clicked())
                            {
                                compute_clicked = true;
                            }
                            if ui.button(tr!("common-cancel")).clicked() {
                                cancel = true;
                            }
                        });
                    });
                },
            );
        // Das Kästchen gilt für die nächste Rechnung; eine laufende behält ihren Stand.
        if running.is_none() {
            // Ein geändertes Kästchen macht die Meldung „Keine Interferenzen gefunden“ ungültig.
            if include != self.include_contacts && nothing {
                self.stage = Stage::Input;
            }
            self.include_contacts = include;
        }
        if let Some(k) = remove {
            self.toggle(k);
        }
        let stop = cancel || esc || !open;
        match (stop, running.is_some()) {
            (true, true) => Event::StopRun,
            (true, false) => Event::Close,
            _ if compute_clicked => Event::Compute,
            _ => Event::None,
        }
    }

    /// Das Ergebnisfenster „Interferenzergebnisse“: die Liste der Gruppen (Klick auf eine
    /// Überschrift sortiert, Klick auf eine Zeile wählt sie), „Alle Interferenzen zeigen“, die
    /// Hinweise und „Zurück“ / „Schließen“. Bei veralteten Ergebnissen stehen statt der Liste die
    /// Meldung und „Neu berechnen“ („Zurück“ und „Schließen“ bleiben).
    fn show_results(
        ctx: &egui::Context,
        state: &AppState,
        results: &mut Results,
        stale: bool,
    ) -> ResultsEvent {
        let order = results.order(state);
        let names: Vec<(String, String)> = results
            .groups
            .iter()
            .map(|g| (body_name(state, g.a), body_name(state, g.b)))
            .collect();
        let (mut close, mut back, mut recompute, mut esc) = (false, false, false, false);
        let mut open = true;
        let popup_open = egui::Popup::is_any_open(ctx);
        let mut header = None;
        let mut picked = None;
        let mut show_all = results.show_all;
        Dialog::new(tr!("interference-results-title"), DialogSize::Wide)
            .dock_key("interference_results")
            .id(egui::Id::unique("planora_interference_results"))
            .open(&mut open)
            .show_with_footer(
                ctx,
                |ui| {
                    if stale {
                        ui.label(tr!("interference-stale"));
                    } else {
                        let n = results.groups.len();
                        ui.label(tr!("interference-results-count", n = n));
                        ui.add_space(4.0);
                        egui::Grid::new("planora_interference_table")
                            .num_columns(4)
                            .striped(true)
                            .spacing([16.0, 4.0])
                            .show(ui, |ui| {
                                let heads = [
                                    (Column::Group, tr!("interference-col-group")),
                                    (Column::BodyA, tr!("interference-col-body1")),
                                    (Column::BodyB, tr!("interference-col-body2")),
                                    (Column::Volume, tr!("interference-col-volume")),
                                ];
                                for (col, label) in heads {
                                    let current = results.sort.0 == col;
                                    let text = egui::RichText::new(label).strong();
                                    let r = ui.add(egui::Button::new(text).frame(false));
                                    if current {
                                        sort_marker(ui, &r, results.sort.1);
                                    }
                                    if r.clicked() {
                                        header = Some(col);
                                    }
                                }
                                ui.end_row();
                                for &i in &order {
                                    let g = &results.groups[i];
                                    let sel = results.selected == Some(i);
                                    let contact = matches!(g.outcome, PairOutcome::Contact { .. });
                                    let (volume, reason) = volume_cell(&g.outcome);
                                    let swatch = if contact {
                                        theme::INTERFERENCE_CONTACT
                                    } else {
                                        theme::interference_color(g.number)
                                    };
                                    let grey = |t: String| {
                                        let t = egui::RichText::new(t);
                                        if contact {
                                            t.color(theme::INTERFERENCE_CONTACT)
                                        } else {
                                            t
                                        }
                                    };
                                    let mut hit = false;
                                    ui.horizontal(|ui| {
                                        let (r, _) = ui.allocate_exact_size(
                                            egui::vec2(10.0, 10.0),
                                            egui::Sense::hover(),
                                        );
                                        ui.painter().rect_filled(r, 2.0, swatch);
                                        hit |= ui
                                            .selectable_label(sel, grey(g.number.to_string()))
                                            .clicked();
                                    });
                                    hit |= ui
                                        .selectable_label(sel, grey(names[i].0.clone()))
                                        .clicked();
                                    hit |= ui
                                        .selectable_label(sel, grey(names[i].1.clone()))
                                        .clicked();
                                    let mut cell = ui.selectable_label(sel, grey(volume));
                                    if let Some(reason) = reason {
                                        cell = cell.on_hover_text(reason);
                                    }
                                    hit |= cell.clicked();
                                    if hit {
                                        picked = Some(i);
                                    }
                                    ui.end_row();
                                }
                            });
                        ui.add_space(4.0);
                        ui.checkbox(&mut show_all, tr!("interference-show-all"));
                        if results.contact_unsupported {
                            ui.weak(tr!("interference-contact-unsupported"));
                        }
                    }
                    if !popup_open && crate::dialog::escape_pressed(ui, true) {
                        esc = true;
                    }
                },
                |ui| {
                    ui.horizontal(|ui| {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button(tr!("interference-close")).clicked() {
                                close = true;
                            }
                            // „Zurück“ immer; bei veralteten Ergebnissen zusätzlich „Neu berechnen“.
                            if stale && ui.button(tr!("interference-recompute")).clicked() {
                                recompute = true;
                            }
                            if ui.button(tr!("interference-back")).clicked() {
                                back = true;
                            }
                        });
                    });
                },
            );
        if let Some(col) = header {
            results.click_header(col);
        }
        if picked.is_some() {
            results.selected = picked;
        }
        results.show_all = show_all;
        if close || esc || !open {
            ResultsEvent::Close
        } else if back {
            ResultsEvent::Back
        } else if recompute {
            ResultsEvent::Recompute
        } else {
            ResultsEvent::None
        }
    }
}

/// Kleines Dreieck rechts neben der Überschrift der Sortierspalte (nach oben: aufsteigend).
fn sort_marker(ui: &egui::Ui, header: &egui::Response, ascending: bool) {
    let c = egui::pos2(header.rect.right() + 6.0, header.rect.center().y);
    let (up, w) = (if ascending { -1.0 } else { 1.0 }, 4.0);
    let tri = vec![
        egui::pos2(c.x - w, c.y - up * 2.0),
        egui::pos2(c.x + w, c.y - up * 2.0),
        egui::pos2(c.x, c.y + up * 2.0),
    ];
    ui.painter().add(Shape::convex_polygon(
        tri,
        ui.visuals().text_color(),
        Stroke::NONE,
    ));
}

// ---- Arbeitsbereich ---------------------------------------------------------------------------

/// Körper der Auswahl als Schlüssel.
fn selection_keys(tab: &DocTab) -> Vec<BodyKey> {
    tab.state
        .body_selection()
        .into_iter()
        .filter_map(|i| tab.state.bodies.get(i))
        .map(|b| tab.state.document.body_key(b.source))
        .collect()
}

/// Befehl „Interferenz“ (Menü Prüfen): das Fenster mit den gewählten Körpern vorbelegt. Andere
/// Fenster und Wahlmodi schließen (nur eines wählt in der Ansicht); in der Zeichnung und in alten
/// Versionen ohne Wirkung; ein schon offenes Fenster bleibt, wie es ist.
pub fn open(ws: &mut Workspace) {
    let tab = ws.active_tab_mut();
    if tab.read_only
        || tab.interference_dialog.is_some()
        || matches!(
            tab.state.drawing_ui.area,
            crate::drawing_state::WorkArea::Drawing(_) | crate::drawing_state::WorkArea::Plugin(_)
        )
    {
        return;
    }
    crate::inspect_windows::close_others(tab, crate::inspect_windows::InspectWindow::Interference);
    let d = InterferenceDialog::new(selection_keys(tab));
    tab.state.interference_pick = Some(InterferencePick::default());
    tab.interference_dialog = Some(d);
}

/// Schließt das Fenster des Tabs (ohne Wirkung auf das Dokument); eine laufende Rechnung bricht ab.
pub fn close(tab: &mut DocTab) {
    tab.interference_dialog = None;
    tab.state.interference_pick = None;
    tab.state.interference_view = None;
}

/// Zeigt das Fenster des aktiven Tabs und setzt Klicks aus Ansicht und Browser um.
pub fn show_in_ws(ctx: &egui::Context, ws: &mut Workspace) {
    let tab = ws.active_tab_mut();
    // Die Markierungen der Ansicht setzt nur ein offenes Ergebnisfenster (unten) je Bild neu.
    tab.state.interference_view = None;
    let Some(mut dialog) = tab.interference_dialog.take() else {
        tab.state.interference_pick = None;
        return;
    };
    // Ein anderes Fenster oder ein anderer Wahlmodus beendet den Befehl (wie Schwerpunkt).
    let s = &tab.state;
    let other = tab.dialog_open()
        || s.pending_pick.is_some()
        || s.profile_pick.is_some()
        || s.calibrate.is_some()
        || s.plane_pick.is_some()
        || s.edge_picking
        || s.measure_pick.is_some()
        || crate::inspect_windows::other_picking(
            s,
            crate::inspect_windows::InspectWindow::Interference,
        );
    if other {
        tab.state.interference_pick = None;
        return;
    }
    // Gewählt wird nur in der Eingabe, nicht während der Rechnung und nicht im Ergebnis.
    let picking = matches!(dialog.stage, Stage::Input | Stage::NothingFound);
    if !picking {
        tab.state.interference_pick = None;
    }
    // Klicks auf Körper aus Ansicht und Browser.
    let clicked = tab
        .state
        .interference_pick
        .as_mut()
        .map(|p| std::mem::take(&mut p.clicked))
        .unwrap_or_default();
    for i in clicked {
        if let Some(b) = tab.state.bodies.get(i) {
            dialog.toggle(tab.state.document.body_key(b.source));
        }
    }
    // Ein Fenster in der Ansicht füllt die Liste (Ersetzen, Umschalt, Strg).
    let window = tab
        .state
        .interference_pick
        .as_mut()
        .and_then(|p| p.window.take());
    if crate::window_target::take_body_window(&tab.state, window, &mut dialog.bodies)
        && matches!(dialog.stage, Stage::NothingFound)
    {
        dialog.stage = Stage::Input;
    }
    if picking {
        let chosen: Vec<usize> = dialog
            .bodies
            .iter()
            .filter_map(|&k| body_index(&tab.state, k))
            .collect();
        tab.state
            .interference_pick
            .get_or_insert_with(InterferencePick::default)
            .chosen = chosen;
    }
    // Rechnung abfragen.
    if let Stage::Running(run) = &dialog.stage {
        match run.job.poll() {
            Poll::Pending => ctx.request_repaint_after(Duration::from_millis(50)),
            Poll::Ready(Some(out)) => {
                if let Stage::Running(run) = std::mem::replace(&mut dialog.stage, Stage::Input) {
                    dialog.stage = finish(run, out);
                }
            }
            // Abgebrochen oder verloren: keine Teilergebnisse, zurück zur Eingabe.
            Poll::Ready(None) | Poll::Lost => dialog.stage = Stage::Input,
        }
    }
    if let Stage::Results(results) = &mut dialog.stage {
        let stale = results.is_stale(&tab.state);
        let event = InterferenceDialog::show_results(ctx, &tab.state, results, stale);
        if matches!(event, ResultsEvent::Close) {
            tab.state.interference_pick = None;
            return;
        }
        if !stale {
            let outlined = results
                .selected
                .and_then(|i| results.groups.get(i))
                .map(|g| {
                    [g.a, g.b]
                        .into_iter()
                        .filter_map(|k| body_index(&tab.state, k))
                        .collect()
                })
                .unwrap_or_default();
            tab.state.interference_view = Some(InterferenceView {
                draws: Arc::clone(&results.draws),
                show_all: results.show_all,
                selected: results.selected,
                outlined,
            });
        }
        match event {
            ResultsEvent::Back => {
                dialog.stage = Stage::Input;
                ctx.request_repaint();
            }
            ResultsEvent::Recompute => {
                dialog.stage = match start(ctx, &tab.state, &dialog) {
                    Some(run) => Stage::Running(run),
                    None => Stage::Input,
                };
                ctx.request_repaint();
            }
            _ => {}
        }
        tab.interference_dialog = Some(dialog);
        return;
    }
    match dialog.show_input(ctx, &tab.state) {
        Event::None => {}
        Event::Close => {
            tab.state.interference_pick = None;
            return;
        }
        Event::StopRun => dialog.stop_run(),
        Event::Compute => {
            if let Some(run) = start(ctx, &tab.state, &dialog) {
                dialog.stage = Stage::Running(run);
            }
        }
    }
    if !matches!(dialog.stage, Stage::Input | Stage::NothingFound) {
        tab.state.interference_pick = None;
    } else {
        tab.state
            .interference_pick
            .get_or_insert_with(InterferencePick::default);
    }
    tab.interference_dialog = Some(dialog);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(n: u32) -> BodyKey {
        BodyKey {
            feature: n as u64,
            index: 0,
        }
    }

    #[test]
    fn groups_are_numbered_overlaps_first_by_volume() {
        let mesh = |v: f64| PairOutcome::Overlap {
            volume: v,
            mesh: planora_mesh::Mesh::default(),
        };
        let hits = vec![
            (key(1), key(2), PairOutcome::Contact { outlines: vec![] }),
            (key(1), key(3), mesh(5.0)),
            (key(2), key(3), PairOutcome::Clear),
            (key(1), key(4), PairOutcome::Failed("x".into())),
            (key(2), key(4), mesh(9.0)),
        ];
        let g = groups_of(hits);
        let order: Vec<_> = g
            .iter()
            .map(|g| (g.number, matches!(g.outcome, PairOutcome::Overlap { .. })))
            .collect();
        assert_eq!(order, [(1, true), (2, true), (3, false), (4, false)]);
        assert!(matches!(g[0].outcome, PairOutcome::Overlap { volume, .. } if volume == 9.0));
        assert!(matches!(g[2].outcome, PairOutcome::Failed(_)));
        assert!(matches!(g[3].outcome, PairOutcome::Contact { .. }));
    }

    /// Eine Rechnung, die erst endet, wenn das Abbruchzeichen gesetzt ist; `seen` meldet, dass der
    /// Auftrag den Abbruch bemerkt hat.
    fn blocking_run(seen: Arc<AtomicBool>) -> Run {
        let cancel = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&cancel);
        let job = Job::spawn_notify(
            Arc::new(Progress::new()),
            || {},
            move |_progress| {
                while !flag.load(Ordering::Relaxed) {
                    std::thread::sleep(Duration::from_millis(5));
                }
                seen.store(true, Ordering::Relaxed);
                None::<Output>
            },
        );
        Run {
            job,
            cancel,
            key: ResultKey {
                bodies: vec![key(1), key(2)],
                include_contacts: false,
                revision: 0,
                marker: 0,
            },
        }
    }

    #[test]
    fn cancel_during_run_returns_to_input_without_partial_results() {
        let seen = Arc::new(AtomicBool::new(false));
        let mut d = InterferenceDialog::new(vec![key(1), key(2)]);
        d.stage = Stage::Running(blocking_run(Arc::clone(&seen)));
        d.stop_run();
        assert!(matches!(d.stage, Stage::Input), "{:?}", d.stage);
        assert_eq!(d.bodies, [key(1), key(2)], "die Körperwahl bleibt");
        // Der Auftrag im Hintergrund bekommt das Zeichen und endet.
        for _ in 0..400 {
            if seen.load(Ordering::Relaxed) {
                return;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        panic!("job never saw the cancel flag");
    }

    #[test]
    fn ascending_and_descending_order_keep_group_numbers() {
        let hit = |n: usize, v: f64| Group {
            number: n,
            a: key(1),
            b: key(2),
            outcome: PairOutcome::Overlap {
                volume: v,
                mesh: Mesh::default(),
            },
        };
        let groups = vec![hit(1, 500.0), hit(2, 8.0)];
        let mut r = Results::from_groups(
            ResultKey {
                bodies: vec![],
                include_contacts: false,
                revision: 0,
                marker: 0,
            },
            groups,
        );
        let state = AppState::new();
        r.click_header(Column::Volume);
        assert_eq!(r.order(&state), [1, 0]);
        r.click_header(Column::Volume);
        assert_eq!(r.order(&state), [0, 1]);
        r.click_header(Column::Group);
        assert_eq!(r.sort, (Column::Group, true));
        assert_eq!([r.groups[0].number, r.groups[1].number], [1, 2]);
    }

    #[test]
    fn open_outline_has_no_closing_segment() {
        let p = [
            DVec3::ZERO,
            DVec3::new(1.0, 0.0, 0.0),
            DVec3::new(1.0, 1.0, 0.0),
        ];
        let lines: Vec<_> = outline_lines(&p, [1.0; 4]).map(|v| v.position).collect();
        // Zwei Strecken (vier Endpunkte), keine von (1, 1, 0) zurück nach (0, 0, 0).
        assert_eq!(
            lines,
            [
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [1.0, 1.0, 0.0]
            ]
        );
        // Geschlossen (Anfangspunkt wiederholt): drei Strecken.
        let closed = [p[0], p[1], p[2], p[0]];
        assert_eq!(outline_lines(&closed, [1.0; 4]).count(), 6);
    }

    #[test]
    fn failed_pair_shows_not_computable_with_reason() {
        let failed = PairOutcome::Failed("too complex".into());
        let (text, reason) = volume_cell(&failed);
        assert_eq!(text, tr!("interference-not-computable"));
        assert_eq!(reason.as_deref(), Some("too complex"));
        let contact = PairOutcome::Contact { outlines: vec![] };
        let (_, none) = volume_cell(&contact);
        assert_eq!(none, None);
    }

    #[test]
    fn mesh_overlap_has_its_own_text_and_reason() {
        let (text, reason) = volume_cell(&PairOutcome::MeshOverlap);
        assert_eq!(text, tr!("interference-mesh-overlap"));
        assert_eq!(reason, Some(tr!("interference-mesh-no-volume")));
    }

    #[test]
    fn mesh_overlaps_rank_after_volumes_and_before_failures() {
        let hits = vec![
            (key(1), key(2), PairOutcome::Failed("x".into())),
            (key(1), key(3), PairOutcome::MeshOverlap),
            (key(2), key(3), PairOutcome::Contact { outlines: vec![] }),
            (
                key(1),
                key(4),
                PairOutcome::Overlap {
                    volume: 1.0,
                    mesh: planora_mesh::Mesh::default(),
                },
            ),
        ];
        let g = groups_of(hits);
        assert!(matches!(g[0].outcome, PairOutcome::Overlap { .. }));
        assert!(matches!(g[1].outcome, PairOutcome::MeshOverlap));
        assert!(matches!(g[2].outcome, PairOutcome::Failed(_)));
        assert!(matches!(g[3].outcome, PairOutcome::Contact { .. }));
    }
}
