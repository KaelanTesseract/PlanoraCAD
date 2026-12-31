//! Zeichnungsstand der App (Teilprojekt 11, Aufgabe 14): geöffneter Arbeitsbereich, gewählte
//! Ansicht, Zoom und Verschiebung des Blatts sowie die Berechnung der Ansichtslinien im
//! Hintergrund.
//!
//! Ein Ergebnis hängt nur am Modellstand und am Ansichtsschlüssel (Festlegung F8): Schlüssel
//! `(Document::model_edit_count(), ViewKey)` – die Ansichtsart oder bei einer Schnittansicht die
//! Schnittebene (Art und Lage). Maßstab, Lage, Schraffur und andere Zeichnungsänderungen
//! rechnen nichts neu. Jeder Arbeitsthread bekommt eigene Kopien der exakten Körper; es gibt
//! keinen geteilten veränderlichen Zustand (Festlegung F11).

use crate::export_dialog::shorten_for_display;
use crate::jobs::{Job, Poll};
use crate::msg::Msg;
use crate::state::{Body, BodyKind};
use planora_drawing::dimension::DimId;
use planora_drawing::sheet_frame::{REV_VISIBLE, sheet_layout};
use planora_drawing::{
    BalloonId, Basis, DrawBody, DrawError, Drawing, DrawingId, MAX_SECTIONS, Projection, Scale,
    SectionData, Sheet, ViewId, ViewKey, ViewKind, ViewLines, ViewSpec, compute_section_keyed,
    compute_view,
};
use planora_drawing::{GAP_MM, align_dir};
use planora_exchange::Progress;
use planora_feature::Document;
use planora_kernel::Solid;
use planora_math::DVec3;
use planora_step::display_name;
use std::collections::BTreeMap;
use std::sync::Arc;

/// Höchstzahl der Einträge im Zwischenspeicher: einer je Ansichtsart und einer je Schnittansicht.
pub const MAX_CACHED: usize = 7 + MAX_SECTIONS;
const _: () = assert!(MAX_CACHED >= ViewKind::ALL.len() + MAX_SECTIONS);

/// Meldung, wenn ein Arbeitsthread ohne Ergebnis endet (Absturz).
pub fn lost_text() -> Msg {
    crate::msg!("drawing-lost")
}

/// Meldung zu einem Fehler der Zeichnungsrechnung mit den Ids der Bibliothek `planora-drawing`
/// (übersetzt erst beim Zeichnen). Mitgegebene Gründe und Namen (z. B. bei
/// [`DrawError::Unsupported`]) bleiben in der Sprache, in der der Fehler entstand; Schreibfehler
/// als Text (die Meldung des Betriebssystems lässt sich nicht nachträglich übersetzen).
pub fn draw_error_msg(e: &DrawError) -> Msg {
    match e {
        DrawError::NoBodies => crate::msg!("drawing-no-bodies"),
        DrawError::MeshBodiesOnly => crate::msg!("drawing-mesh-bodies-only"),
        DrawError::AmbiguousVisibility(what) => crate::msg!("drawing-err-ambiguous", what = what),
        DrawError::TooComplex(n) => crate::msg!("drawing-err-too-complex", n = n.to_string()),
        DrawError::SectionMisses => crate::msg!("drawing-err-section-misses"),
        DrawError::SectionFailed(what) => crate::msg!("drawing-err-section-failed", what = what),
        DrawError::NonFinite => crate::msg!("drawing-err-non-finite"),
        DrawError::Cancelled => crate::msg!("drawing-err-cancelled"),
        DrawError::InvalidBody(detail) => {
            crate::msg!("drawing-err-invalid-body", detail = detail)
        }
        DrawError::Unsupported(detail) => crate::msg!("drawing-err-unsupported", detail = detail),
        DrawError::ModeledThread(_) => crate::msg!("drawing-err-modeled-thread"),
        DrawError::Io(_) => Msg::Raw(e.to_string()),
    }
}

/// Geöffneter Arbeitsbereich.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum WorkArea {
    #[default]
    Model,
    Drawing(DrawingId),
    /// Arbeitsbereich eines Plug-ins (Plug-ins Etappe 3). Abweichung von der Spec
    /// (`Plugin { plugin, workspace }`): `WsRef` ist ein Index in die Sitzungstabelle der Namen
    /// ([`crate::canvas::registry`]), weil `WorkArea` `Copy` bleibt; das Verhalten ist gleich.
    Plugin(crate::canvas::registry::WsRef),
}

/// Stand der Linien einer Ansicht.
#[derive(Clone, Debug)]
pub enum ViewResult {
    /// Wird berechnet (oder ist noch nicht angefangen: `fraction` 0).
    Pending {
        fraction: f32,
    },
    Ready(Arc<ViewLines>),
    /// Verständliche Meldung, warum es keine Linien gibt (übersetzt erst beim Zeichnen).
    Failed(Msg),
}

impl PartialEq for ViewResult {
    /// Fertige Ergebnisse sind gleich, wenn es dieselbe Berechnung ist.
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (ViewResult::Pending { fraction: a }, ViewResult::Pending { fraction: b }) => a == b,
            (ViewResult::Ready(a), ViewResult::Ready(b)) => Arc::ptr_eq(a, b),
            (ViewResult::Failed(a), ViewResult::Failed(b)) => a == b,
            _ => false,
        }
    }
}

/// Die Rechnung einer Ansicht (austauschbar nur für Tests).
pub type ComputeFn = fn(&[DrawBody], ViewKind, &Progress) -> Result<ViewLines, DrawError>;

/// Ergebnis eines Auftrags: die Linien und bei einer Schnittansicht die Daten der Schnittflächen.
type JobResult = Result<(ViewLines, Option<SectionData>), DrawError>;

type ViewJob = Job<JobResult>;

/// Fertiges Ergebnis eines Eintrags.
struct Done {
    lines: Arc<ViewLines>,
    data: Option<Arc<SectionData>>,
}

enum EntryState {
    Running {
        job: ViewJob,
        progress: Arc<Progress>,
    },
    Ready(Done),
    Failed(Msg),
}

struct Entry {
    /// Modellstand, zu dem das Ergebnis gehört.
    model: u64,
    /// Welche Körper das Ergebnis zeigt (Augen im Browser, je Index in `bodies`).
    shown: Vec<bool>,
    key: ViewKey,
    state: EntryState,
}

/// Gleicher Schlüssel? Die Lage der Schnittebene zählt bitgleich (ein nicht endlicher Wert
/// bliebe mit `==` ewig „fehlend“ und würde in jedem Bild neu gerechnet).
impl Entry {
    fn is_running(&self) -> bool {
        matches!(self.state, EntryState::Running { .. })
    }
}

fn same_key(a: &ViewKey, b: &ViewKey) -> bool {
    match (a, b) {
        (ViewKey::Plain(x), ViewKey::Plain(y)) => x == y,
        (ViewKey::Section(x), ViewKey::Section(y)) => {
            x.kind == y.kind && x.offset.to_bits() == y.offset.to_bits()
        }
        _ => false,
    }
}

/// Zustand des Zeichnungsbereichs.
pub struct DrawingUi {
    pub area: WorkArea,
    pub selected_view: Option<ViewId>,
    /// Im Zeichnungsbereich gewähltes Maß (schließt eine gewählte Ansicht aus).
    pub selected_dim: Option<DimId>,
    /// Im Zeichnungsbereich gewählter Nummernkreis (schließt Ansicht und Maß aus).
    pub selected_balloon: Option<BalloonId>,
    /// Gewählte Mittelpunktmarke (schließt die drei anderen aus).
    pub picked: Option<crate::sheet_tool::Picked>,
    /// Letzte Meldung zu den Maßen (etwa nach „Maße vorschlagen“) für die Hinweiszeile.
    pub dim_message: Option<Msg>,
    /// Stand zur Meldung (Änderungszähler, gewählte Ansicht, gewähltes Maß); weicht der
    /// aktuelle Stand ab, verfällt die Meldung.
    pub dim_message_key: Option<(u64, Option<ViewId>, Option<DimId>)>,
    /// Im Browser gewählte Zeichnung (unabhängig davon, ob sie geöffnet ist).
    pub selected_drawing: Option<DrawingId>,
    pub zoom: f32,
    pub pan: egui::Vec2,
    /// Höchstens ein Eintrag je Schlüssel.
    cache: Vec<Entry>,
    /// Zeichnung, die beim letzten `tick` (oder `open`) offen war; ein Wechsel setzt Auswahl,
    /// Zoom und Verschiebung zurück (Ansichtskennungen zählen je Zeichnung).
    last_drawing: Option<DrawingId>,
    spawned: u64,
    compute: ComputeFn,
}

impl Default for DrawingUi {
    fn default() -> Self {
        DrawingUi {
            area: WorkArea::Model,
            selected_view: None,
            selected_dim: None,
            selected_balloon: None,
            picked: None,
            dim_message: None,
            dim_message_key: None,
            selected_drawing: None,
            zoom: 1.0,
            pan: egui::Vec2::ZERO,
            cache: Vec::new(),
            last_drawing: None,
            spawned: 0,
            compute: compute_view,
        }
    }
}

impl std::fmt::Debug for DrawingUi {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DrawingUi")
            .field("area", &self.area)
            .field("selected_view", &self.selected_view)
            .field("zoom", &self.zoom)
            .field("pan", &self.pan)
            .field("cached", &self.cache.len())
            .field("spawned", &self.spawned)
            .finish()
    }
}

/// Exakte Körper als eigene Kopien für einen Arbeitsthread (Netz-Körper ausgelassen).
/// Welche der Körper das Auge im Browser zeigt (Zeichnungen lassen ausgeblendete weg, wie
/// Fusion).
fn shown_bodies(bodies: &[Body], document: &Document) -> Vec<bool> {
    bodies
        .iter()
        .map(|b| document.body_shown(b.source))
        .collect()
}

/// Kopien der eingeblendeten exakten Körper mit Anzeigenamen, dazu je Kopie ihre Stelle unter
/// allen exakten Körpern (Herkunft ihrer Schnittfläche, unabhängig vom Ausblenden anderer).
fn exact_copies_keyed(bodies: &[Body], shown: &[bool]) -> (Vec<(String, Solid)>, Vec<usize>) {
    let mut keys = Vec::new();
    let solids = bodies
        .iter()
        .enumerate()
        .filter(|(_, b)| b.kind != BodyKind::Mesh)
        .enumerate()
        .filter(|(_, (i, _))| shown.get(*i).copied().unwrap_or(true))
        .map(|(k, (i, b))| {
            keys.push(k);
            (display_name(&b.name, i), Solid::clone(&b.solid))
        })
        .collect();
    (solids, keys)
}

impl DrawingUi {
    /// Zahl gestarteter Berechnungen (für Tests).
    pub fn spawned(&self) -> u64 {
        self.spawned
    }

    /// Die Zeichnung, die zuletzt offen war (auch wenn der Bereich jetzt ein anderer ist).
    pub fn last_drawing(&self) -> Option<DrawingId> {
        self.last_drawing
    }

    /// Zahl der Einträge im Zwischenspeicher (für Tests).
    #[doc(hidden)]
    pub fn cached(&self) -> usize {
        self.cache.len()
    }

    /// Öffnet die Zeichnung `id`: Bereich setzen, Auswahl leeren, Zoom und Verschiebung auf
    /// die Vorgaben.
    pub fn open(&mut self, id: DrawingId) {
        self.area = WorkArea::Drawing(id);
        self.last_drawing = Some(id);
        self.reset_sheet_view();
    }

    /// Zeigt die Zeichnung `id` im Arbeitsbereich. War es die zuletzt offene, bleiben Auswahl,
    /// Zoom und Verschiebung erhalten (etwa nach dem Wechsel zum 3D-Modell und zurück);
    /// sonst beginnt die Zeichnung frisch wie bei [`DrawingUi::open`].
    pub fn show_drawing(&mut self, id: DrawingId) {
        if self.last_drawing == Some(id) {
            self.area = WorkArea::Drawing(id);
        } else {
            self.open(id);
        }
    }

    /// Nach dem Austausch des Dokuments (Rückgängig/Wiederholen): Gibt es die geöffnete
    /// Zeichnung nicht mehr, geht der Bereich zurück zum Modell (wie in [`DrawingUi::tick`]);
    /// gewählte Zeichnung, Ansicht, Maß und Positionsnummer entfallen, wenn es ihr Ziel nicht
    /// mehr gibt. Zoom, Verschiebung und der Zwischenspeicher bleiben (veraltete Ergebnisse
    /// verwirft `tick` über den Modellstand).
    pub fn forget_missing(&mut self, doc: &Document) {
        if self
            .selected_drawing
            .is_some_and(|d| doc.drawing(d).is_none())
        {
            self.selected_drawing = None;
        }
        if let WorkArea::Drawing(id) = self.area
            && doc.drawing(id).is_none()
        {
            self.area = WorkArea::Model;
        }
        if self.last_drawing.is_some_and(|d| doc.drawing(d).is_none()) {
            self.last_drawing = None;
        }
        // Ansicht, Maß und Positionsnummer gehören zur offenen bzw. zuletzt offenen Zeichnung.
        let open = match self.area {
            WorkArea::Drawing(id) => Some(id),
            WorkArea::Model | WorkArea::Plugin(_) => self.last_drawing,
        };
        let Some(drawing) = open.and_then(|id| doc.drawing(id)) else {
            self.selected_view = None;
            self.selected_dim = None;
            self.selected_balloon = None;
            self.picked = None;
            return;
        };
        if self
            .selected_view
            .is_some_and(|v| drawing.view(v).is_none())
        {
            self.selected_view = None;
        }
        if self.picked.is_some_and(|p| !p.exists(drawing)) {
            self.picked = None;
        }
        if self
            .selected_dim
            .is_some_and(|m| drawing.dimension(m).is_none())
        {
            self.selected_dim = None;
        }
        if self
            .selected_balloon
            .is_some_and(|b| drawing.balloon(b).is_none())
        {
            self.selected_balloon = None;
        }
    }

    /// Auf dem Blatt ist nichts mehr gewählt.
    pub fn clear_selection(&mut self) {
        self.selected_view = None;
        self.selected_dim = None;
        self.selected_balloon = None;
        self.picked = None;
    }

    fn reset_sheet_view(&mut self) {
        self.selected_view = None;
        self.selected_dim = None;
        self.selected_balloon = None;
        self.picked = None;
        self.dim_message = None;
        self.dim_message_key = None;
        self.zoom = 1.0;
        self.pan = egui::Vec2::ZERO;
    }

    /// Ersetzt die Rechnung (nur für Tests: Abstürze, Fehler, lange Rechnungen).
    #[doc(hidden)]
    pub fn set_compute(&mut self, f: ComputeFn) {
        self.compute = f;
    }

    /// Fortschritt der laufenden Berechnung einer Art (nur für Tests).
    #[doc(hidden)]
    pub fn progress_of(&self, kind: ViewKind) -> Option<Arc<Progress>> {
        let key = ViewKey::Plain(kind);
        self.cache.iter().find_map(|e| match &e.state {
            EntryState::Running { progress, .. } if same_key(&e.key, &key) => {
                Some(Arc::clone(progress))
            }
            _ => None,
        })
    }

    /// Startet fehlende oder veraltete Berechnungen für die Ansichtsarten der aktuellen
    /// Zeichnung; holt fertige ab (mit `block` wartend).
    ///
    /// Ohne geöffnete Zeichnung enden nur Berechnungen, deren Ergebnis niemand mehr braucht (die
    /// Zeichnung, ihre Ansicht oder der Modellstand ist weg, etwa nach Rückgängig). Gibt es die geöffnete Zeichnung nicht (mehr),
    /// geht der Bereich zurück zum Modell. Einträge eines älteren Modellstands werden verworfen
    /// (laufende Berechnungen dadurch abgebrochen); ebenso laufende Berechnungen für Arten, die
    /// die geöffnete Zeichnung nicht braucht. Fertige Ergebnisse des aktuellen Stands bleiben
    /// (höchstens eines je Art, [`MAX_CACHED`]).
    ///
    /// `state_bodies` müssen zum aktuellen Modellstand von `document` gehören (nach
    /// `AppState::refresh`); sonst gehörte ein Ergebnis zum falschen Stand.
    ///
    /// Wurde der Bereich direkt (ohne [`DrawingUi::open`]) auf eine andere Zeichnung gesetzt,
    /// werden Auswahl, Zoom und Verschiebung hier zurückgesetzt.
    pub fn tick(&mut self, state_bodies: &[Body], document: &Document, block: bool) {
        let WorkArea::Drawing(id) = self.area else {
            self.drop_outdated_jobs(state_bodies, document);
            return;
        };
        let Some(drawing) = document.drawing(id) else {
            self.cache.retain(|e| !e.is_running());
            self.area = WorkArea::Model;
            self.selected_view = None;
            self.selected_dim = None;
            self.selected_balloon = None;
            self.picked = None;
            // Die Zeichnung gibt es nicht mehr: eine neue mit derselben Kennung (anderes
            // Dokument) beginnt frisch.
            self.last_drawing = None;
            return;
        };
        if self.last_drawing != Some(id) {
            self.last_drawing = Some(id);
            self.reset_sheet_view();
        }
        if self
            .selected_view
            .is_some_and(|v| drawing.view(v).is_none())
        {
            self.selected_view = None;
        }
        if self.picked.is_some_and(|p| !p.exists(drawing)) {
            self.picked = None;
        }
        if self
            .selected_dim
            .is_some_and(|m| drawing.dimension(m).is_none())
        {
            self.selected_dim = None;
        }
        if self
            .selected_balloon
            .is_some_and(|b| drawing.balloon(b).is_none())
        {
            self.selected_balloon = None;
        }
        let mut needed: Vec<ViewKey> = Vec::new();
        for v in &drawing.views {
            let key = ViewKey::of(v);
            if !needed.iter().any(|k| same_key(k, &key)) {
                needed.push(key);
            }
        }
        let model = document.model_edit_count();
        let shown = shown_bodies(state_bodies, document);
        // Veraltete Einträge (auch nach einem Klick auf ein Auge) und nicht gebrauchte laufende
        // Berechnungen verwerfen; `Drop` des Auftrags bricht ab.
        self.cache.retain(|e| {
            e.model == model
                && e.shown == shown
                && (needed.iter().any(|k| same_key(k, &e.key))
                    || !matches!(e.state, EntryState::Running { .. }))
        });
        // Erst die vorhandenen abholen, dann neue starten: Ein frisch gestarteter Auftrag wird
        // ohne `block` erst im nächsten Bild gefragt.
        for e in &mut self.cache {
            Self::fetch(e, false);
        }
        for key in &needed {
            if self.cache.iter().any(|e| same_key(&e.key, key)) {
                continue;
            }
            let state = self.start(state_bodies, &shown, *key);
            self.cache.push(Entry {
                model,
                shown: shown.clone(),
                key: *key,
                state,
            });
        }
        // Nicht mehr gebrauchte fertige Ergebnisse (etwa von früheren Ebenen beim Ziehen einer
        // Schnittlinie) verdrängen, die ältesten zuerst; gebrauchte bleiben immer.
        while self.cache.len() > MAX_CACHED {
            let Some(i) = self
                .cache
                .iter()
                .position(|e| !needed.iter().any(|k| same_key(k, &e.key)))
            else {
                break;
            };
            self.cache.remove(i);
        }
        if block {
            for e in &mut self.cache {
                Self::fetch(e, true);
            }
        }
    }

    /// Bricht im Hintergrund laufende Berechnungen ab, die zum jetzigen Stand nicht mehr passen,
    /// während keine Zeichnung zu sehen ist. Die übrigen laufen für die Rückkehr weiter.
    fn drop_outdated_jobs(&mut self, bodies: &[Body], document: &Document) {
        if !self.cache.iter().any(Entry::is_running) {
            return;
        }
        let drawing = self.last_drawing.and_then(|id| document.drawing(id));
        let model = document.model_edit_count();
        let shown = shown_bodies(bodies, document);
        self.cache.retain(|e| {
            !e.is_running()
                || (e.model == model
                    && e.shown == shown
                    && drawing.is_some_and(|d| {
                        let mut keys = d.views.iter().map(ViewKey::of);
                        keys.any(|k| same_key(&k, &e.key))
                    }))
        });
    }

    /// „Abbrechen“ auf dem Blatt: beendet die laufende Berechnung der Ansicht `spec` (und aller
    /// mit derselben Blickrichtung); sie steht dann als abgebrochen da, bis sich das Modell
    /// ändert oder [`DrawingUi::recompute`] sie neu startet.
    pub fn cancel(&mut self, spec: &ViewSpec) {
        let key = ViewKey::of(spec);
        for e in &mut self.cache {
            if e.is_running() && same_key(&e.key, &key) {
                // `Drop` des Auftrags bricht ab.
                e.state = EntryState::Failed(draw_error_msg(&DrawError::Cancelled));
            }
        }
    }

    /// Wurde die Berechnung der Ansicht `spec` abgebrochen?
    pub fn is_cancelled(&self, spec: &ViewSpec, model: u64) -> bool {
        self.result_of(spec, model) == ViewResult::Failed(draw_error_msg(&DrawError::Cancelled))
    }

    /// „Neu berechnen“ nach [`DrawingUi::cancel`]: Der nächste [`DrawingUi::tick`] startet sie.
    pub fn recompute(&mut self, spec: &ViewSpec) {
        let key = ViewKey::of(spec);
        self.cache
            .retain(|e| e.is_running() || !same_key(&e.key, &key));
    }

    /// Startet die Berechnung eines Schlüssels (Ansichtsart oder Schnittebene); ohne exakte
    /// Körper steht die Meldung sofort fest.
    fn start(&mut self, bodies: &[Body], shown: &[bool], key: ViewKey) -> EntryState {
        let (solids, keys) = exact_copies_keyed(bodies, shown);
        if solids.is_empty() {
            let e = if !shown.iter().any(|s| *s) {
                DrawError::NoBodies
            } else {
                DrawError::MeshBodiesOnly
            };
            return EntryState::Failed(draw_error_msg(&e));
        }
        let compute = self.compute;
        let progress = Arc::new(Progress::new());
        let job = Job::spawn_with(Arc::clone(&progress), move |p| {
            let refs: Vec<DrawBody> = solids
                .iter()
                .map(|(name, solid)| DrawBody {
                    name: name.clone(),
                    solid,
                })
                .collect();
            match key {
                ViewKey::Plain(kind) => compute(&refs, kind, p).map(|l| (l, None)),
                ViewKey::Section(plane) => compute_section_keyed(&refs, &keys, &plane, compute, p)
                    .map(|s| (s.lines, Some(s.data))),
            }
        });
        self.spawned += 1;
        EntryState::Running { job, progress }
    }

    fn fetch(e: &mut Entry, block: bool) {
        let EntryState::Running { job, .. } = &e.state else {
            return;
        };
        e.state = match job.fetch(block) {
            Poll::Pending => return,
            Poll::Ready(Ok((lines, data))) => EntryState::Ready(Done {
                lines: Arc::new(lines),
                data: data.map(Arc::new),
            }),
            Poll::Ready(Err(err)) => EntryState::Failed(draw_error_msg(&err)),
            Poll::Lost => EntryState::Failed(lost_text()),
        };
    }

    /// Eintrag zum Schlüssel und Modellstand.
    fn entry(&self, key: &ViewKey, model: u64) -> Option<&EntryState> {
        self.cache
            .iter()
            .find(|e| e.model == model && same_key(&e.key, key))
            .map(|e| &e.state)
    }

    fn result_for_key(&self, key: &ViewKey, model: u64) -> ViewResult {
        match self.entry(key, model) {
            None => ViewResult::Pending { fraction: 0.0 },
            Some(EntryState::Running { job, .. }) => ViewResult::Pending {
                fraction: job.fraction(),
            },
            Some(EntryState::Ready(d)) => ViewResult::Ready(Arc::clone(&d.lines)),
            Some(EntryState::Failed(m)) => ViewResult::Failed(m.clone()),
        }
    }

    /// Stand der Linien einer Art (ohne Schnitt) zum Modellstand `model`
    /// (`Document::model_edit_count`). Ein Eintrag eines anderen Stands zählt als fehlend
    /// (`Pending` mit 0): alte Linien erscheinen nie als aktuell, auch nicht vor dem nächsten
    /// `tick`.
    pub fn result(&self, kind: ViewKind, model: u64) -> ViewResult {
        self.result_for_key(&ViewKey::Plain(kind), model)
    }

    /// Stand der Linien einer Ansicht der Zeichnung (Art oder Schnittebene, [`ViewKey::of`]).
    pub fn result_of(&self, spec: &ViewSpec, model: u64) -> ViewResult {
        self.result_for_key(&ViewKey::of(spec), model)
    }

    /// Die geschnittenen Körper und Schnittflächen einer fertigen Schnittansicht; `None` ohne
    /// Schnitt oder ohne fertiges Ergebnis dieses Stands.
    pub fn section_of(&self, spec: &ViewSpec, model: u64) -> Option<Arc<SectionData>> {
        match self.entry(&ViewKey::of(spec), model)? {
            EntryState::Ready(d) => d.data.clone(),
            _ => None,
        }
    }

    /// Die Körper, auf denen Maße und Positionsnummern einer Schnittansicht arbeiten (Spec §9.3):
    /// die geschnittenen Körper mit ihrer Herkunft (`SectionData::source`), wie
    /// [`DrawingUi::section_of`]. `None` ohne Schnitt oder solange der Schnitt dieses Stands
    /// rechnet bzw. gescheitert ist.
    pub fn view_solids(&self, spec: &ViewSpec, model: u64) -> Option<Arc<SectionData>> {
        self.section_of(spec, model)
    }

    /// Wie [`DrawingUi::view_solids`], aber geliehen (für Werkzeuge, die Bezüge auf die Körper
    /// halten, solange der Zustand geliehen ist).
    pub(crate) fn section_ref(&self, spec: &ViewSpec, model: u64) -> Option<&SectionData> {
        match self.entry(&ViewKey::of(spec), model)? {
            EntryState::Ready(d) => d.data.as_deref(),
            _ => None,
        }
    }

    /// Fertige Linien je Ansicht der Zeichnung zum Modellstand `model` (Ansichten ohne
    /// fertiges Ergebnis dieses Stands fehlen).
    pub fn results_for(&self, drawing: &Drawing, model: u64) -> BTreeMap<ViewId, Arc<ViewLines>> {
        drawing
            .views
            .iter()
            .filter_map(|v| match self.result_of(v, model) {
                ViewResult::Ready(lines) => Some((v.id, lines)),
                _ => None,
            })
            .collect()
    }

    /// Fertige Schnittdaten je Schnittansicht der Zeichnung zum Modellstand `model`.
    pub fn sections_for(
        &self,
        drawing: &Drawing,
        model: u64,
    ) -> BTreeMap<ViewId, Arc<SectionData>> {
        drawing
            .views
            .iter()
            .filter_map(|v| self.section_of(v, model).map(|d| (v.id, d)))
            .collect()
    }

    /// Hinweis zu den Körpern: keine Körper, nur Netz-Körper, oder welche Netz-Körper nicht
    /// gezeichnet werden. `None`, wenn alle Körper exakt sind.
    pub fn note(&self, bodies: &[Body]) -> Option<String> {
        if bodies.is_empty() {
            return Some(draw_error_msg(&DrawError::NoBodies).text());
        }
        let meshes: Vec<String> = bodies
            .iter()
            .enumerate()
            .filter(|(_, b)| b.kind == BodyKind::Mesh)
            .map(|(i, b)| shorten_for_display(&display_name(&b.name, i)))
            .collect();
        if meshes.is_empty() {
            None
        } else if meshes.len() == bodies.len() {
            Some(draw_error_msg(&DrawError::MeshBodiesOnly).text())
        } else {
            Some(planora_i18n::tr!(
                "drawing-meshes-skipped",
                names = meshes.join(", ")
            ))
        }
    }
}

/// Gemeinsame Hüllbox aller exakten Körper; `None` ohne exakte Körper.
fn exact_bounds(bodies: &[Body]) -> Option<(DVec3, DVec3)> {
    bodies
        .iter()
        .filter(|b| b.kind != BodyKind::Mesh)
        .map(|b| b.bounds)
        .reduce(|(a0, a1), (b0, b1)| (a0.min(b0), a1.max(b1)))
}

/// Ausdehnung der gemeinsamen Hüllbox entlang `dir` (8 Ecken projiziert).
fn extent_along(bounds: (DVec3, DVec3), dir: DVec3) -> f64 {
    let (lo, hi) = bounds;
    let mut min = f64::INFINITY;
    let mut max = f64::NEG_INFINITY;
    for i in 0..8 {
        let c = DVec3::new(
            if i & 1 == 0 { lo.x } else { hi.x },
            if i & 2 == 0 { lo.y } else { hi.y },
            if i & 4 == 0 { lo.z } else { hi.z },
        );
        let t = c.dot(dir);
        min = min.min(t);
        max = max.max(t);
    }
    max - min
}

/// Geschätzte Breite und Höhe einer Ansicht (ungeskaliert, mm) aus der Hüllbox der exakten
/// Körper; ohne exakte Körper `(0, 0)`.
pub fn estimate_view_size(bodies: &[Body], kind: ViewKind) -> (f64, f64) {
    let Some(b) = exact_bounds(bodies) else {
        return (0.0, 0.0);
    };
    let basis = Basis::of(kind);
    (extent_along(b, basis.ex), extent_along(b, basis.ey))
}

/// Größte Stufe der Maßstabsreihe, bei der Grundansicht, Seitenansicht und Draufsicht samt
/// [`GAP_MM`] dazwischen in den freien Bereich des Blatts (`free`: Breite und Höhe in mm) passen.
/// Die Seitenansicht liegt waagerecht neben der Grundansicht (Breite = Tiefe der Grundansicht),
/// die Draufsicht senkrecht (Höhe = Tiefe); für Erst- und Drittwinkel ergeben sich dieselben
/// Summen. Passt keine Stufe: die kleinste (1:100). Ohne exakte Körper gibt es nichts zu
/// messen: 1:1.
pub fn suggest_scale_in(bodies: &[Body], free: (f64, f64), base: ViewKind) -> Scale {
    let (free_w, free_h) = free;
    let basis = Basis::of(base);
    let (ex, ey, ed) = match exact_bounds(bodies) {
        Some(b) => (
            extent_along(b, basis.ex),
            extent_along(b, basis.ey),
            extent_along(b, basis.d),
        ),
        None => return Scale { num: 1, den: 1 },
    };
    let fits = |s: Scale| {
        let f = s.factor();
        f * (ex + ed) + GAP_MM <= free_w && f * (ey + ed) + GAP_MM <= free_h
    };
    let smallest = Scale::SERIES
        .into_iter()
        .min_by(|a, b| a.factor().total_cmp(&b.factor()))
        .unwrap_or(Scale { num: 1, den: 100 });
    Scale::SERIES
        .into_iter()
        .filter(|s| fits(*s))
        .max_by(|a, b| a.factor().total_cmp(&b.factor()))
        .unwrap_or(smallest)
}

/// Wie [`suggest_scale_in`] für das Blatt einer neuen Zeichnung (mit Platz für die volle
/// Änderungstabelle und den drei Hinweiszeilen der Vorgabe).
pub fn suggest_scale(
    bodies: &[Body],
    sheet: Sheet,
    projection: Projection,
    base: ViewKind,
) -> Scale {
    // Erst- und Drittwinkel vertauschen nur die Seiten, nicht die Summen.
    let _ = projection;
    let (lo, hi) = sheet_layout(sheet, REV_VISIBLE, 3).free;
    suggest_scale_in(bodies, (hi.x - lo.x, hi.y - lo.y), base)
}

/// Der freie Bereich des Blatts als (links unten, rechts oben).
pub type FreeArea = ((f64, f64), (f64, f64));

/// Einheitsrichtung zur ersten Nachbaransicht der Grundansicht `base` unter den Arten `kinds`,
/// die rein waagerecht (`horizontal`) oder rein senkrecht liegt.
fn neighbour_dir(
    projection: Projection,
    base: ViewKind,
    kinds: [ViewKind; 4],
    horizontal: bool,
) -> f64 {
    kinds
        .into_iter()
        .filter(|k| *k != base)
        .filter_map(|k| align_dir(projection, base, k))
        .find_map(|(dx, dy)| {
            if horizontal && dx != 0.0 && dy == 0.0 {
                Some(dx)
            } else if !horizontal && dy != 0.0 && dx == 0.0 {
                Some(dy)
            } else {
                None
            }
        })
        .unwrap_or(0.0)
}

/// Mitte der Grundansicht `base` im Maßstab `scale`, so dass der ganze Block aus Grundansicht,
/// Seitenansicht (waagerecht daneben) und Draufsicht (senkrecht daneben) samt [`GAP_MM`]
/// dazwischen in der Mitte des freien Bereichs liegt. Die Seiten folgen der Projektionsart
/// (Erstwinkel: Seitenansicht rechts, Draufsicht unten; Drittwinkel umgekehrt). Ohne exakte
/// Körper gibt es nichts zu messen: die Mitte des freien Bereichs.
pub fn block_origin(
    bodies: &[Body],
    free: FreeArea,
    projection: Projection,
    base: ViewKind,
    scale: Scale,
) -> (f64, f64) {
    let (cx, cy) = ((free.0.0 + free.1.0) / 2.0, (free.0.1 + free.1.1) / 2.0);
    let Some(b) = exact_bounds(bodies) else {
        return (cx, cy);
    };
    let shift = (GAP_MM + extent_along(b, Basis::of(base).d) * scale.factor()) / 2.0;
    let sides = [
        ViewKind::Left,
        ViewKind::Right,
        ViewKind::Front,
        ViewKind::Back,
    ];
    let tops = [
        ViewKind::Top,
        ViewKind::Bottom,
        ViewKind::Front,
        ViewKind::Back,
    ];
    let dx = neighbour_dir(projection, base, sides, true);
    let dy = neighbour_dir(projection, base, tops, false);
    (cx - dx * shift, cy - dy * shift)
}

/// Lage und Maßstab der isometrischen Ansicht neben dem Block aus Grundansicht `base` (Mitte
/// `centre`, Ausdehnung `base_size` in mm auf dem Blatt), Seitenansicht und Draufsicht.
///
/// Die Isometrie kommt in das leere Viertel des Blocks – Erstwinkel rechts unten (Seitenansicht
/// rechts, Draufsicht unten), Drittwinkel links oben –, mit [`GAP_MM`] Abstand zu den Kanten der
/// Grundansicht. Maßstab: der der Grundansicht (`base_scale`), wenn die Isometrie
/// (ungeskalierte Ausdehnung `iso_size`) damit ganz in dieses Viertel des freien Bereichs passt,
/// sonst die nächstkleinere Stufe der Reihe, wenn sie damit passt (höchstens eine Stufe kleiner,
/// damit sie nicht winzig wird). Passt sie auch so nicht, bleibt es beim Maßstab der Grundansicht,
/// und sie sitzt bündig in der Ecke des freien Bereichs auf der Seite des leeren Viertels; dann
/// kann sie den Block überdecken (nach bestem Wissen). Liefert die Projektionsart für `base`
/// keine Seite, gilt rechts oben.
pub fn iso_placement(
    projection: Projection,
    base: ViewKind,
    centre: (f64, f64),
    base_size: (f64, f64),
    iso_size: (f64, f64),
    base_scale: Scale,
    free: FreeArea,
) -> ((f64, f64), Scale) {
    let sides = [
        ViewKind::Left,
        ViewKind::Right,
        ViewKind::Front,
        ViewKind::Back,
    ];
    let tops = [
        ViewKind::Top,
        ViewKind::Bottom,
        ViewKind::Front,
        ViewKind::Back,
    ];
    let or_one = |d: f64| if d == 0.0 { 1.0 } else { d.signum() };
    let dx = or_one(neighbour_dir(projection, base, sides, true));
    let dy = or_one(neighbour_dir(projection, base, tops, false));
    // Ecke des leeren Viertels an der Grundansicht und seine Größe im freien Bereich.
    let corner = (
        centre.0 + dx * (base_size.0 / 2.0 + GAP_MM),
        centre.1 + dy * (base_size.1 / 2.0 + GAP_MM),
    );
    let room = (
        if dx > 0.0 {
            free.1.0 - corner.0
        } else {
            corner.0 - free.0.0
        },
        if dy > 0.0 {
            free.1.1 - corner.1
        } else {
            corner.1 - free.0.1
        },
    );
    let fits = |s: Scale| {
        let f = s.factor();
        iso_size.0 * f <= room.0 && iso_size.1 * f <= room.1
    };
    let one_step_smaller = Scale::SERIES
        .into_iter()
        .filter(|s| s.factor() < base_scale.factor())
        .max_by(|a, b| a.factor().total_cmp(&b.factor()));
    let scale = [Some(base_scale), one_step_smaller]
        .into_iter()
        .flatten()
        .find(|s| fits(*s))
        .unwrap_or(base_scale);
    let size = (iso_size.0 * scale.factor(), iso_size.1 * scale.factor());
    let want = (corner.0 + dx * size.0 / 2.0, corner.1 + dy * size.1 / 2.0);
    let axis = |w: f64, len: f64, lo: f64, hi: f64, dir: f64| {
        if len <= hi - lo {
            w.clamp(lo + len / 2.0, hi - len / 2.0)
        } else if dir > 0.0 {
            hi - len / 2.0
        } else {
            lo + len / 2.0
        }
    };
    (
        (
            axis(want.0, size.0, free.0.0, free.1.0, dx),
            axis(want.1, size.1, free.0.1, free.1.1, dy),
        ),
        scale,
    )
}

/// Mitte einer Ansicht der Ausdehnung `size`, die möglichst bei `want` liegt, aber im freien
/// Bereich bleibt. Passt die Ausdehnung auf einer Achse nicht hinein, sitzt die Ansicht dort
/// bündig an der rechten bzw. oberen Kante (sie ragt dann nach links bzw. unten hinaus).
pub fn keep_in_free(want: (f64, f64), size: (f64, f64), free: FreeArea) -> (f64, f64) {
    let axis = |w: f64, len: f64, lo: f64, hi: f64| {
        if len <= hi - lo {
            w.clamp(lo + len / 2.0, hi - len / 2.0)
        } else {
            hi - len / 2.0
        }
    };
    (
        axis(want.0, size.0, free.0.0, free.1.0),
        axis(want.1, size.1, free.0.1, free.1.1),
    )
}

/// Vorgabeabstand der Mitten einer abgeleiteten Ansicht `child` von ihrer Ausgangsansicht
/// `parent`: halbe Ausdehnung der Ausgangsansicht entlang der Ausrichtungsachse (mit ihrem
/// Maßstab), [`GAP_MM`] und halbe Ausdehnung der neuen Ansicht (mit ihrem Maßstab).
pub fn default_distance(
    bodies: &[Body],
    parent: ViewKind,
    child: ViewKind,
    parent_scale: Scale,
    child_scale: Scale,
) -> f64 {
    // Die Achse (waagerecht oder senkrecht) hängt nicht von der Projektionsart ab.
    let horizontal = align_dir(Projection::First, parent, child).is_none_or(|(x, _)| x != 0.0);
    let (pw, ph) = estimate_view_size(bodies, parent);
    let (cw, ch) = estimate_view_size(bodies, child);
    let (p, c) = if horizontal { (pw, cw) } else { (ph, ch) };
    p * parent_scale.factor() / 2.0 + GAP_MM + c * child_scale.factor() / 2.0
}
