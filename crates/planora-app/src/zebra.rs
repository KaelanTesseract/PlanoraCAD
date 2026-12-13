//! Flächenanalysen in der Modellansicht (Spec Zebra, Task 8; Krümmung 10f, Task 7; Entformschräge
//! 10g, Task 5 und 7): welche Analyse (Zebra, Krümmungskarte, Minimalradius, Entformschräge,
//! Zugänglichkeit) welchen Körper zeichnet, die Puffer dazu und
//! was die Ansicht je Bild zeichnet. Die Puffer baut nur [`sync`] (je Bild vor dem Zeichnen);
//! die Szene ([`AppState::rebuild_scene`]) baut sie nie.

use crate::curvature_map::{
    access_look, curvature_look, draft_direction, draft_look, min_radius_look,
};
use crate::state::{AppState, Body, BodyKind};
use planora_drawing::BodyKey;
use planora_feature::{BodyRef, SurfaceRef, ZebraDef, ZebraDirection, ZebraView};
use planora_i18n::tr;
use planora_render::OrbitCamera;
use planora_render::analysis::{
    AnalysisBody, AnalysisData, AnalysisLimits, AnalysisParams, MAX_ANALYSIS_SLOTS, MeshCurvatures,
    StripeDirection, StripeFrame, UploadReport, ZebraLook, build_analysis,
    degenerate_curvature_faces, mesh_vertex_curvatures, plan_upload, restyle_analysis,
    stripe_frame,
};
use planora_render::gpu::{AnalysisDraw, report_too_large};
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

/// Vorschau des offenen Fensters „Zebra-Analyse“: neue Analyse (`editing == None`) oder die
/// bearbeitete Analyse `editing` mit den Eingaben des Fensters.
#[derive(Clone, Debug, PartialEq)]
pub struct ZebraPreview {
    pub editing: Option<u32>,
    pub def: ZebraDef,
}

/// Wem ein Körper in der Analyse gehört: einer Flächenanalyse des Dokuments (Zebra,
/// Krümmungskarte, Minimalradius, Entformschräge, Zugänglichkeit) oder der Vorschau des offenen
/// Fensters ([`active_preview`]).
/// Die Ordnung (Analysen nach Kennung, die Vorschau zuletzt) ist die der Plätze.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Owner {
    Analysis(u32),
    Preview,
}

/// Art einer Flächenanalyse (für Schlüssel und Protokoll).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SurfaceKind {
    Zebra,
    Curvature,
    MinRadius,
    Draft,
    Accessibility,
}

fn kind_of(def: SurfaceRef<'_>) -> SurfaceKind {
    match def {
        SurfaceRef::Zebra(_) => SurfaceKind::Zebra,
        SurfaceRef::Curvature(_) => SurfaceKind::Curvature,
        SurfaceRef::MinRadius(_) => SurfaceKind::MinRadius,
        SurfaceRef::Draft(_) => SurfaceKind::Draft,
        SurfaceRef::Accessibility(_) => SurfaceKind::Accessibility,
    }
}

/// Hat `def` ihre Richtung verloren (Entformschräge und Zugänglichkeit: der Bezug löst sich am
/// aktuellen Stand nicht mehr auf)? Andere Arten haben keine Richtung zu verlieren.
fn direction_gone(state: &AppState, def: SurfaceRef<'_>) -> bool {
    match def {
        SurfaceRef::Draft(d) => draft_direction(state, d).is_none(),
        SurfaceRef::Accessibility(d) => {
            crate::direction_cache::resolved_direction(state, &d.direction).is_none()
        }
        _ => false,
    }
}

/// Färbt die Analyse die Körperflächen über die Plätze dieses Moduls? Eine Entformschräge oder
/// Zugänglichkeit ohne auflösbare Richtung bekommt keinen Platz (der Körper behält seine Farbe).
fn colours(state: &AppState, def: SurfaceRef<'_>) -> bool {
    !direction_gone(state, def)
}

/// Schlüssel des Baus: `bodies_revision`, Zuordnung der sichtbaren analysierten Körper und die
/// Art der Vorschau (eine Vorschau kann bei gleicher Zuordnung die Art wechseln; das Protokoll
/// hängt an der Art) und die Grenzen der Grafikkarte ([`ZebraMemo::limits`]).
type SyncKey = (
    u64,
    Vec<(usize, Owner)>,
    Option<SurfaceKind>,
    AnalysisLimits,
);

/// Merker der letzten Abstimmung ([`sync`]): Schlüssel der Geometrie, Szenenstand, Plätze und
/// was schon protokolliert ist.
#[derive(Debug, Default)]
pub struct ZebraMemo {
    /// Schlüssel ([`SyncKey`]) beim letzten Bau.
    key: Option<SyncKey>,
    /// `scene_version` beim letzten Bau oder Neufärben.
    scene_version: u64,
    /// Besitzer je Platz (Index = Platz).
    slots: Vec<Owner>,
    /// Gebaute Körper mit ihrem Platz, in der Reihenfolge des Baus.
    entries: Vec<(usize, u32)>,
    logged: Logged,
    /// Zuletzt gebaute Tiefenkarten der Zugänglichkeit ([`crate::access_layers::access_maps`]).
    pub(crate) access: crate::access_layers::AccessMemo,
    /// Grenzen der Grafikkarte für den Bau (`Workspace::analysis_limits`). Darin der Rückfall
    /// ohne Speicherpuffer (die Grafikkarte rechnet nicht exakt, `analysis_exact` falsch): beim
    /// Bau je Netzecke die exakten Werte mitbauen (`AnalysisLimits::vertex_evals`). Setzt die
    /// App vor jedem Bild; eine Änderung baut neu.
    pub(crate) limits: AnalysisLimits,
    /// Was beim letzten Bau auf die Grafikkarte passt ([`plan_upload`], TP 10 Paket 3, P3-6):
    /// hochgeladene und zu große Körper, Flächen über den NURBS-Grenzen.
    upload: UploadReport,
    /// `analysis_geometry_version`, für die „zu groß“ schon im Protokoll steht.
    too_large_reported: Option<u64>,
    /// Diskrete Krümmung der Netzkörper (Schlüssel: Quelle und Stand des Körpers). Nach jedem
    /// Neubau bleiben nur die Einträge der gebauten Körper; ein anderer Stand (z. B. anderer
    /// Maßstab) ist ein anderer Schlüssel und verwirft den alten Eintrag.
    mesh_curvatures: HashMap<(BodyRef, u64), MeshCurvatures>,
}

/// Zuletzt protokollierte Zahlen (nur Änderungen werden protokolliert).
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
struct Logged {
    /// Zebra-Besitzer: Flächen über den GPU-Grenzen (Netznormalen).
    fallback_faces: usize,
    /// Zebra-Besitzer: NURBS-Flächen mit Polen (Netznormalen nahe den Polen).
    pole_faces: usize,
    /// Krümmungs- und Minimalradius-Besitzer: Flächen mit entarteter Krümmung (grau).
    degenerate_faces: usize,
    /// Krümmungs- und Minimalradius-Besitzer: Flächen über den GPU-Grenzen (grau; Preflight F11).
    grey_fallback_faces: usize,
    dropped_slots: usize,
}

static NEXT_VERSION: AtomicU64 = AtomicU64::new(1);

/// Stände der Analyse sind über alle Tabs eindeutig (wie `scene_version`): der Renderer merkt
/// sich nur ein hochgeladenes Paar, ein Tab-Wechsel lädt so sicher neu.
fn next_version() -> u64 {
    NEXT_VERSION.fetch_add(1, Ordering::Relaxed)
}

/// Die Vorschau des offenen Flächenanalyse-Fensters: die erste gesetzte von Zebra-,
/// Krümmungs-, Minimalradius-, Entformschrägen- und Zugänglichkeits-Vorschau, mit der
/// bearbeiteten Kennung (`None`: neue Analyse).
/// Die Fenster schließen sich gegenseitig, es ist höchstens eine gesetzt.
pub fn active_preview(state: &AppState) -> Option<(Option<u32>, SurfaceRef<'_>)> {
    let zebra = state
        .zebra_preview
        .as_ref()
        .map(|p| (p.editing, SurfaceRef::Zebra(&p.def)));
    let curvature = state
        .curvature_preview
        .as_ref()
        .map(|p| (p.editing, SurfaceRef::Curvature(&p.def)));
    let min_radius = state
        .min_radius_preview
        .as_ref()
        .map(|p| (p.editing, SurfaceRef::MinRadius(&p.def)));
    let draft = state
        .draft_preview
        .as_ref()
        .map(|p| (p.editing, SurfaceRef::Draft(&p.def)));
    let access = state
        .access_preview
        .as_ref()
        .map(|p| (p.editing, SurfaceRef::Accessibility(&p.def)));
    debug_assert!(
        [
            zebra.is_some(),
            curvature.is_some(),
            min_radius.is_some(),
            draft.is_some(),
            access.is_some()
        ]
        .into_iter()
        .filter(|&set| set)
        .count()
            <= 1,
        "at most one surface analysis preview"
    );
    zebra.or(curvature).or(min_radius).or(draft).or(access)
}

/// Je vorhandenem Körper (Index in `state.bodies`, aufsteigend) seine Flächenanalyse (Zebra,
/// Krümmungskarte, Minimalradius, Entformschräge oder Zugänglichkeit, gemeinsam): die zuletzt
/// angelegte sichtbare (größte Kennung). Die Vorschau ([`active_preview`]) gilt als neueste,
/// solange ein Fenster offen ist, auch beim Bearbeiten einer älteren Analyse (P3-10); mit
/// `editing` ersetzt sie diese Analyse (auch wenn sie ausgeblendet ist), die bearbeitete
/// Analyse selbst nimmt nicht teil. Nach dem Schließen gilt wieder die größte Kennung.
/// Gelöschte oder zurückgerollte Körper fehlen; ausgeblendete Körper sind dabei.
pub fn assignment(state: &AppState) -> Vec<(usize, Owner)> {
    // Wie `mass_cache::body_index` (erster Treffer), einmal für alle Körper.
    let mut index: HashMap<BodyKey, usize> = HashMap::new();
    for (i, b) in state.bodies.iter().enumerate() {
        index.entry(state.document.body_key(b.source)).or_insert(i);
    }
    let mut best: Vec<Option<(u64, Owner)>> = vec![None; state.bodies.len()];
    let mut offer = |bodies: &[BodyKey], rank: u64, owner: Owner| {
        for key in bodies {
            if let Some(&i) = index.get(key)
                && best[i].is_none_or(|(r, _)| r < rank)
            {
                best[i] = Some((rank, owner));
            }
        }
    };
    let preview = active_preview(state);
    let editing = preview.and_then(|(editing, _)| editing);
    for a in &state.document.materials().analyses {
        let Some(def) = a.surface().filter(|&d| colours(state, d)) else {
            continue;
        };
        if a.visible && Some(a.id) != editing {
            offer(def.bodies(), u64::from(a.id), Owner::Analysis(a.id));
        }
    }
    if let Some((_, def)) = preview.filter(|&(_, d)| colours(state, d)) {
        offer(def.bodies(), preview_rank(), Owner::Preview);
    }
    best.into_iter()
        .enumerate()
        .filter_map(|(i, b)| b.map(|(_, owner)| (i, owner)))
        .collect()
}

/// Alter der Vorschau: immer die neueste, ob neue Analyse oder Bearbeiten einer älteren (P3-10).
fn preview_rank() -> u64 {
    u64::MAX
}

/// Alter des Besitzers `owner` wie in [`assignment`] (größer = neuer).
pub(crate) fn rank(owner: Owner) -> u64 {
    match owner {
        Owner::Analysis(id) => u64::from(id),
        Owner::Preview => preview_rank(),
    }
}

/// Der Besitzer, der die Analyse `id` gerade zeichnet: die Vorschau, wenn sie `id` bearbeitet.
pub(crate) fn owner_of(state: &AppState, id: u32) -> Owner {
    match active_preview(state) {
        Some((Some(editing), _)) if editing == id => Owner::Preview,
        _ => Owner::Analysis(id),
    }
}

/// Besitzer je Platz seit der letzten Abstimmung ([`sync`]).
pub(crate) fn slots(state: &AppState) -> &[Owner] {
    &state.zebra_memo.slots
}

/// [`assignment`] ohne ausgeblendete Körper.
pub(crate) fn visible_assignment(state: &AppState) -> Vec<(usize, Owner)> {
    let mut a = assignment(state);
    a.retain(|&(i, _)| !state.is_body_hidden(i));
    a
}

/// Plätze: die verschiedenen Besitzer nach Kennung (Vorschau zuletzt); über
/// [`MAX_ANALYSIS_SLOTS`] fallen die ältesten weg. Die Grenze gilt je sichtbarer Analyse:
/// `assigned` kommt aus [`visible_assignment`], ausgeblendete Analysen und ausgeblendete Körper
/// belegen keinen Platz (TP 10 Paket 3, P3-5). Liefert die Plätze und die Zahl verworfener.
fn slots_of(assigned: &[(usize, Owner)]) -> (Vec<Owner>, usize) {
    let mut owners: Vec<Owner> = assigned.iter().map(|&(_, o)| o).collect();
    owners.sort_unstable();
    owners.dedup();
    let dropped = owners.len().saturating_sub(MAX_ANALYSIS_SLOTS);
    owners.drain(..dropped);
    (owners, dropped)
}

/// Aussehen der Analyse `def` für ein Bild mit der Kamera `camera` (fixiert: die gespeicherte
/// Kamera, sonst die aktuelle).
pub fn look_for(def: &ZebraDef, camera: &OrbitCamera) -> ZebraLook {
    ZebraLook {
        direction: match def.direction {
            ZebraDirection::Vertical => StripeDirection::Vertical,
            ZebraDirection::Horizontal => StripeDirection::Horizontal,
        },
        repetitions: def.repetitions,
        opacity: def.opacity_pct as f32 / 100.0,
        high_quality: def.high_quality,
        frame: stripe_frame(def.fixed.map(frame_of), camera),
    }
}

fn frame_of(v: ZebraView) -> StripeFrame {
    StripeFrame {
        eye: v.eye.as_vec3(),
        right: v.right.as_vec3(),
        up: v.up.as_vec3(),
        back: v.back.as_vec3(),
    }
}

/// Die Eingaben des Besitzers: Flächenanalyse des Dokuments oder Vorschau.
pub(crate) fn def_of(state: &AppState, owner: Owner) -> Option<SurfaceRef<'_>> {
    match owner {
        Owner::Analysis(id) => state
            .document
            .analysis(id)?
            .surface()
            .filter(|&d| colours(state, d)),
        Owner::Preview => active_preview(state).map(|(_, def)| def),
    }
}

/// Parameter des Platzes von `owner` für ein Bild mit der Kamera `camera`: Zebra-Streifen,
/// Krümmungskarte (Gauß-Skala über die Bezugslänge ihrer Körper am aktuellen Stand),
/// Minimalradius, Entformschräge oder Zugänglichkeit (mit ihren Ebenen aus `layers`, ohne Ebene
/// grau). Ohne Eingaben (kann zwischen Abstimmung und Bild nicht vorkommen): Zebra-Vorgaben.
fn params_for(
    state: &AppState,
    owner: Owner,
    camera: &OrbitCamera,
    layers: &[(Owner, [i32; 2])],
) -> AnalysisParams {
    match def_of(state, owner) {
        Some(SurfaceRef::Zebra(def)) => AnalysisParams::zebra(&look_for(def, camera)),
        Some(SurfaceRef::Curvature(def)) => AnalysisParams::curvature(&curvature_look(state, def)),
        Some(SurfaceRef::MinRadius(def)) => AnalysisParams::curvature(&min_radius_look(def)),
        Some(SurfaceRef::Draft(def)) => draft_look(state, def).map_or_else(
            || AnalysisParams::zebra(&look_for(&ZebraDef::new(Vec::new()), camera)),
            |look| AnalysisParams::draft(&look),
        ),
        Some(SurfaceRef::Accessibility(def)) => {
            let own = layers
                .iter()
                .find(|&&(o, _)| o == owner)
                .map_or(crate::access_layers::NO_LAYER, |&(_, l)| l);
            AnalysisParams::access(&access_look(def, own))
        }
        None => AnalysisParams::zebra(&look_for(&ZebraDef::new(Vec::new()), camera)),
    }
}

/// Eingaben für [`build_analysis`]: Netz, Körper (`None` bei Netzkörpern, deren Flächen keine
/// Flächenparameter haben; die Krümmungskarte färbt sie mit der diskreten Krümmung ihrer Ecken,
/// TP 10 Paket 3, P3-14) und Platz.
///
/// Die diskrete Krümmung ([`AnalysisBody::curvature`]) bekommen nur Netzkörper, deren Platz eine
/// Krümmungskarte oder ein Minimalradius ist (`kinds[slot]`); sie kommt aus `cache` und wird
/// dort bei Bedarf einmal gerechnet. Mit `None` als `cache` (Neufärben, Zählen) bleibt sie leer.
fn analysis_bodies<'a>(
    bodies: &'a [Body],
    entries: &[(usize, u32)],
    kinds: &[SurfaceKind],
    mut cache: Option<&mut HashMap<(BodyRef, u64), MeshCurvatures>>,
) -> Vec<AnalysisBody<'a>> {
    entries
        .iter()
        .filter_map(|&(i, slot)| {
            let b = bodies.get(i)?;
            let needs = b.kind == BodyKind::Mesh
                && matches!(
                    kinds.get(slot as usize),
                    Some(SurfaceKind::Curvature | SurfaceKind::MinRadius)
                );
            let curvature = match cache.as_deref_mut() {
                Some(cache) if needs => Some(
                    cache
                        .entry((b.source, b.stamp))
                        .or_insert_with(|| mesh_vertex_curvatures(&b.mesh))
                        .clone(),
                ),
                _ => None,
            };
            Some(AnalysisBody {
                body: i,
                mesh: &b.mesh,
                solid: (b.kind != BodyKind::Mesh).then_some(&b.solid),
                slot,
                curvature,
            })
        })
        .collect()
}

/// Stimmt die Analyse je Bild ab (einziger Ort, der ihre Puffer baut). Geänderter Schlüssel
/// ([`SyncKey`]): neu bauen, beide Stände neu. Sonst nur geänderte Szene (Hover, Auswahl,
/// Aussehen): neu färben, nur `look_version` neu.
pub fn sync(state: &mut AppState) {
    let preview_kind = active_preview(state).map(|(_, def)| kind_of(def));
    let key = (
        state.bodies_revision,
        visible_assignment(state),
        preview_kind,
        state.zebra_memo.limits,
    );
    if state.zebra_memo.key.as_ref() != Some(&key) {
        rebuild(state, key);
    } else if state.zebra_memo.scene_version != state.scene_version {
        restyle(state);
    }
}

/// Zahlen fürs Protokoll nach einem Bau: Rückfall- und Polflächen nur bei Zebra-Besitzern;
/// bei Krümmungs- und Minimalradius-Besitzern entartete Flächen
/// ([`degenerate_curvature_faces`]) und Flächen über den GPU-Grenzen, beide grau.
fn counts_of(
    state: &AppState,
    slots: &[Owner],
    entries: &[(usize, u32)],
    data: Option<&AnalysisData>,
    dropped_slots: usize,
) -> Logged {
    let kinds: Vec<SurfaceKind> = slots
        .iter()
        .map(|&o| def_of(state, o).map_or(SurfaceKind::Zebra, kind_of))
        .collect();
    let kind_of_body: HashMap<usize, SurfaceKind> = entries
        .iter()
        .map(|&(i, slot)| (i, kinds[slot as usize]))
        .collect();
    let mut now = Logged {
        dropped_slots,
        ..Logged::default()
    };
    if let Some(d) = data {
        for (body, &(fallback, pole)) in d.bodies.iter().zip(&d.body_fallbacks) {
            match kind_of_body.get(body) {
                Some(SurfaceKind::Zebra) => {
                    now.fallback_faces += fallback;
                    now.pole_faces += pole;
                }
                // Entformschräge und Zugänglichkeit nehmen bei Flächen ohne genaue Normale die
                // Netznormale: kein grauer Rückfall, kein Hinweis.
                Some(SurfaceKind::Draft | SurfaceKind::Accessibility) => {}
                _ => now.grey_fallback_faces += fallback,
            }
        }
    }
    let curvature_entries: Vec<(usize, u32)> = entries
        .iter()
        .copied()
        .filter(|&(_, slot)| {
            matches!(
                kinds[slot as usize],
                SurfaceKind::Curvature | SurfaceKind::MinRadius
            )
        })
        .collect();
    now.degenerate_faces = analysis_bodies(&state.bodies, &curvature_entries, &kinds, None)
        .iter()
        .map(degenerate_curvature_faces)
        .sum();
    now
}

fn rebuild(state: &mut AppState, key: SyncKey) {
    let (slots, dropped) = slots_of(&key.1);
    let entries: Vec<(usize, u32)> = key
        .1
        .iter()
        .filter_map(|&(i, owner)| {
            let slot = slots.iter().position(|&s| s == owner)?;
            Some((i, slot as u32))
        })
        .collect();
    let limits = state.zebra_memo.limits;
    let kinds: Vec<SurfaceKind> = slots
        .iter()
        .map(|&o| def_of(state, o).map_or(SurfaceKind::Zebra, kind_of))
        .collect();
    let mut curvatures = std::mem::take(&mut state.zebra_memo.mesh_curvatures);
    let mut data = (!entries.is_empty()).then(|| {
        let (highlight, marked) = state.scene_marks();
        let styles = state.body_styles();
        let palette = state.scene_palette();
        build_analysis(
            &analysis_bodies(&state.bodies, &entries, &kinds, Some(&mut curvatures)),
            &highlight,
            &marked,
            &styles,
            &palette,
            &limits,
        )
    });
    // Nur Einträge der gebauten Körper behalten (ein anderer Stand ist ein anderer Schlüssel).
    let built: std::collections::HashSet<(BodyRef, u64)> = entries
        .iter()
        .filter_map(|&(i, _)| state.bodies.get(i).map(|b| (b.source, b.stamp)))
        .collect();
    curvatures.retain(|key, _| built.contains(key));
    state.zebra_memo.mesh_curvatures = curvatures;
    // Zu groß für die Grafikkarte (P3-6): nur die Körper, die passen; die übrigen normal.
    let upload = data
        .as_ref()
        .map(|d| plan_upload(d, &limits))
        .unwrap_or_default();
    if let Some(d) = data.as_mut() {
        d.keep_bodies(upload.uploaded.len());
    }
    let now = counts_of(state, &slots, &entries, data.as_ref(), dropped);
    let memo = &mut state.zebra_memo;
    log_changes(&mut memo.logged, now);
    memo.key = Some(key);
    memo.scene_version = state.scene_version;
    memo.slots = slots;
    memo.entries = entries;
    state.analysis = data.filter(|d| !d.bodies.is_empty()).map(Arc::new);
    state.analysis_geometry_version = next_version();
    state.analysis_look_version = next_version();
    // Ins Programmprotokoll einmal je Geometrie-Stand (wie der Renderer).
    if !upload.too_large.is_empty() {
        report_too_large(
            &mut state.zebra_memo.too_large_reported,
            state.analysis_geometry_version,
        );
    }
    state.zebra_memo.upload = upload;
}

/// Hinweiszeilen für das Fenster der offenen Analyse (Zebra, Krümmungskarte, Minimalradius,
/// Entformschräge, Zugänglichkeit; TP 10 Paket 3, P3-4/P3-6): ihre Körper, die nicht auf die
/// Grafikkarte passen, und ihre Flächen über den NURBS-Grenzen. Gezählt wird bei den Körpern
/// der Vorschau; die bearbeitete Analyse zählt über sie, denn [`assignment`] gibt ihre Körper
/// der Vorschau, nie ihr selbst. Leer ohne offenes Fenster oder ohne Befund.
pub fn upload_hints(state: &AppState) -> Vec<String> {
    if active_preview(state).is_none() {
        return Vec::new();
    }
    let memo = &state.zebra_memo;
    let mine = |body: usize| {
        memo.entries.iter().any(|&(b, slot)| {
            b == body
                && memo
                    .slots
                    .get(slot as usize)
                    .is_some_and(|&o| o == Owner::Preview)
        })
    };
    let bodies = memo.upload.too_large.iter().filter(|&&b| mine(b)).count();
    let faces = memo
        .upload
        .over_limit_faces
        .iter()
        .filter(|&&(b, _)| mine(b))
        .count();
    let mut hints = Vec::new();
    if bodies > 0 {
        hints.push(tr!("analysis-too-large", n = bodies));
    }
    if faces > 0 {
        hints.push(tr!("analysis-face-over-limit", n = faces));
    }
    hints
}

/// Hinweis zur Analyse-Pipeline aus dem Hintergrund-Bau ([`planora_render::gpu`]): gescheitert
/// geht vor „wird vorbereitet“; sonst keiner.
pub fn pipeline_hint(waiting: bool, failed: bool) -> Option<String> {
    if failed {
        Some(tr!("status-analysis-unavailable"))
    } else if waiting {
        Some(tr!("status-analysis-preparing"))
    } else {
        None
    }
}

/// [`pipeline_hint`] mit dem aktuellen Stand der Grafik.
pub(crate) fn current_pipeline_hint() -> Option<String> {
    pipeline_hint(
        planora_render::gpu::analysis_pipeline_waiting(),
        planora_render::gpu::analysis_pipeline_failed(),
    )
}

/// Zeigt den Hinweis zur Analyse-Pipeline ([`current_pipeline_hint`]) und [`upload_hints`] als
/// schwache Zeilen im Fenster (unter den übrigen Hinweisen). Die Pipeline steht auch hier, weil
/// eine andere Meldung der Statuszeile sie verdecken kann.
pub(crate) fn show_upload_hints(ui: &mut egui::Ui, state: &AppState) {
    for text in current_pipeline_hint()
        .into_iter()
        .chain(upload_hints(state))
    {
        ui.add_space(crate::theme::SPACE_1);
        ui.add(egui::Label::new(egui::RichText::new(text).weak()).wrap());
    }
}

fn restyle(state: &mut AppState) {
    state.zebra_memo.scene_version = state.scene_version;
    if state.analysis.is_none() {
        return;
    }
    let (highlight, marked) = state.scene_marks();
    let styles = state.body_styles();
    let palette = state.scene_palette();
    let bodies = analysis_bodies(&state.bodies, &state.zebra_memo.entries, &[], None);
    if let Some(data) = state.analysis.as_mut() {
        restyle_analysis(
            Arc::make_mut(data),
            &bodies,
            &highlight,
            &marked,
            &styles,
            &palette,
        );
    }
    state.analysis_look_version = next_version();
}

/// Protokolliert Rückfälle auf Netznormalen, grau gezeichnete Krümmungsflächen und verworfene
/// Plätze, wenn sich ihre Zahl geändert hat (einmal je Änderung, nicht je Bild oder je Neubau
/// mit gleichem Ergebnis).
fn log_changes(logged: &mut Logged, now: Logged) {
    if now.fallback_faces != logged.fallback_faces && now.fallback_faces > 0 {
        crate::diag::info(&format!(
            "Zebra analysis: {} faces exceed GPU limits and use mesh normals",
            now.fallback_faces
        ));
    }
    if now.pole_faces != logged.pole_faces && now.pole_faces > 0 {
        crate::diag::info(&format!(
            "Zebra analysis: {} pole faces use mesh normals near poles",
            now.pole_faces
        ));
    }
    if now.degenerate_faces != logged.degenerate_faces && now.degenerate_faces > 0 {
        crate::diag::info(&format!(
            "Curvature analysis: {} faces have degenerate points drawn grey",
            now.degenerate_faces
        ));
    }
    if now.grey_fallback_faces != logged.grey_fallback_faces && now.grey_fallback_faces > 0 {
        crate::diag::info(&format!(
            "Curvature analysis: {} faces exceed GPU limits and are drawn grey",
            now.grey_fallback_faces
        ));
    }
    if now.dropped_slots != logged.dropped_slots && now.dropped_slots > 0 {
        crate::diag::info(&format!(
            "Surface analysis: {} analyses exceed the {MAX_ANALYSIS_SLOTS} slots; the oldest are not shown",
            now.dropped_slots
        ));
    }
    *logged = now;
}

/// Was die Modellansicht in diesem Bild an Flächenanalysen zeichnet (`None` ohne analysierte
/// Körper). Parameter je Platz aus den aktuellen Eingaben und der Kamera ([`params_for`]).
pub fn draw(state: &AppState, camera: &OrbitCamera) -> Option<AnalysisDraw> {
    let data = state.analysis.as_ref().filter(|d| !d.bodies.is_empty())?;
    let layers = crate::access_layers::layers(state);
    let params: Vec<AnalysisParams> = state
        .zebra_memo
        .slots
        .iter()
        .map(|&owner| params_for(state, owner, camera, &layers))
        .collect();
    debug_assert!(params.len() <= MAX_ANALYSIS_SLOTS);
    Some(AnalysisDraw {
        data: data.clone(),
        geometry_version: state.analysis_geometry_version,
        look_version: state.analysis_look_version,
        params,
        access: crate::access_layers::access_maps(state),
    })
}

/// Hat die Flächenanalyse `id` (Zebra, Krümmungskarte, Minimalradius, Entformschräge,
/// Zugänglichkeit) eine Warnung (keiner ihrer Körper ist am aktuellen Stand vorhanden, oder die
/// Richtung fehlt)? Andere Analysen und unbekannte Kennungen: nein.
pub fn has_warning(state: &AppState, id: u32) -> bool {
    let Some(def) = state.document.analysis(id).and_then(|a| a.surface()) else {
        return false;
    };
    no_body_left(state, def) || direction_gone(state, def)
}

/// Ist keiner der Körper von `def` am aktuellen Stand vorhanden?
fn no_body_left(state: &AppState, def: SurfaceRef<'_>) -> bool {
    !def.bodies()
        .iter()
        .any(|&key| crate::mass_cache::body_index(state, key).is_some())
}

/// Hinweis zur Zeile im Browser: bei einer Warnung „keine Körper“ oder „Richtung fehlt“; bei
/// einer Zugänglichkeit ohne freie Ebene „zu viele sichtbar“, mit Ebene, aber nach dem zweiten
/// Speicherfehler der Karten „zu wenig Grafikspeicher“ (beides keine Warnung); sonst leer.
pub fn row_hint(state: &AppState, id: u32) -> String {
    let Some(def) = state.document.analysis(id).and_then(|a| a.surface()) else {
        return String::new();
    };
    if no_body_left(state, def) {
        tr!("analysis-no-bodies")
    } else if direction_gone(state, def) {
        tr!("draft-direction-gone")
    } else if crate::access_layers::lacks_layer(state, id) {
        tr!("access-too-many")
    } else if crate::access_layers::needs_retry_for(state, id) {
        tr!("access-out-of-memory")
    } else {
        String::new()
    }
}
