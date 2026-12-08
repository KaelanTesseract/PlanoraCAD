//! Flächenanalysen in der Modellansicht (Spec Zebra, Task 8; Krümmung 10f, Task 7; Entformschräge
//! 10g, Task 5): welche Analyse (Zebra, Krümmungskarte, Minimalradius, Entformschräge) welchen Körper zeichnet, die Puffer dazu und
//! was die Ansicht je Bild zeichnet. Die Puffer baut nur [`sync`] (je Bild vor dem Zeichnen);
//! die Szene ([`AppState::rebuild_scene`]) baut sie nie.

use crate::curvature_map::{curvature_look, draft_direction, draft_look, min_radius_look};
use crate::state::{AppState, Body, BodyKind};
use planora_drawing::BodyKey;
use planora_feature::{SurfaceRef, ZebraDef, ZebraDirection, ZebraView};
use planora_i18n::tr;
use planora_render::OrbitCamera;
use planora_render::analysis::{
    AnalysisBody, AnalysisData, AnalysisLimits, AnalysisParams, MAX_ANALYSIS_SLOTS,
    StripeDirection, StripeFrame, ZebraLook, build_analysis, degenerate_curvature_faces,
    restyle_analysis, stripe_frame,
};
use planora_render::gpu::AnalysisDraw;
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
/// Krümmungskarte, Minimalradius) oder der Vorschau des offenen Fensters ([`active_preview`]).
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
}

fn kind_of(def: SurfaceRef<'_>) -> SurfaceKind {
    match def {
        SurfaceRef::Zebra(_) => SurfaceKind::Zebra,
        SurfaceRef::Curvature(_) => SurfaceKind::Curvature,
        SurfaceRef::MinRadius(_) => SurfaceKind::MinRadius,
        SurfaceRef::Draft(_) => SurfaceKind::Draft,
        // Zugänglichkeit bekommt Platz und Farbe erst später ([`counts`] schließt sie bis dahin
        // aus); die Zebra-Art ist hier nur der unschädliche Ersatz.
        SurfaceRef::Accessibility(_) => SurfaceKind::Zebra,
    }
}

/// Gehört die Analyse schon zu den Flächenanalysen dieses Moduls? Zugänglichkeit noch nicht: sie
/// bekommt weder Platz noch Farbe noch Warnung.
fn counts(def: SurfaceRef<'_>) -> bool {
    !matches!(def, SurfaceRef::Accessibility(_))
}

/// Hat `def` eine Entformrichtung verloren (nur Entformschräge: der Bezug löst sich am aktuellen
/// Stand nicht mehr auf)? Andere Arten haben keine Richtung zu verlieren.
fn direction_gone(state: &AppState, def: SurfaceRef<'_>) -> bool {
    match def {
        SurfaceRef::Draft(d) => draft_direction(state, d).is_none(),
        _ => false,
    }
}

/// Färbt die Analyse die Körperflächen über die Plätze dieses Moduls? Eine Entformschräge ohne
/// auflösbare Richtung bekommt keinen Platz (der Körper behält seine Farbe).
fn colours(state: &AppState, def: SurfaceRef<'_>) -> bool {
    counts(def) && !direction_gone(state, def)
}

/// Schlüssel des Baus: `bodies_revision`, Zuordnung der sichtbaren analysierten Körper und die
/// Art der Vorschau (eine Vorschau kann bei gleicher Zuordnung die Art wechseln; das Protokoll
/// hängt an der Art).
type SyncKey = (u64, Vec<(usize, Owner)>, Option<SurfaceKind>);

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
/// Krümmungs-, Minimalradius- und Entformschrägen-Vorschau, mit der bearbeiteten Kennung (`None`: neue Analyse).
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
    debug_assert!(
        [
            zebra.is_some(),
            curvature.is_some(),
            min_radius.is_some(),
            draft.is_some()
        ]
        .into_iter()
        .filter(|&set| set)
        .count()
            <= 1,
        "at most one surface analysis preview"
    );
    zebra.or(curvature).or(min_radius).or(draft)
}

/// Je vorhandenem Körper (Index in `state.bodies`, aufsteigend) seine Flächenanalyse (Zebra,
/// Krümmungskarte, Minimalradius oder Entformschräge, gemeinsam): die zuletzt angelegte sichtbare (größte
/// Kennung). Die Vorschau ([`active_preview`]) ohne `editing` gilt als neueste; mit `editing`
/// ersetzt sie diese Analyse (auch wenn sie ausgeblendet ist) und hat deren Alter.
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
    if let Some((editing, def)) = preview.filter(|&(_, d)| colours(state, d)) {
        offer(
            def.bodies(),
            editing.map_or(u64::MAX, u64::from),
            Owner::Preview,
        );
    }
    best.into_iter()
        .enumerate()
        .filter_map(|(i, b)| b.map(|(_, owner)| (i, owner)))
        .collect()
}

/// [`assignment`] ohne ausgeblendete Körper.
pub(crate) fn visible_assignment(state: &AppState) -> Vec<(usize, Owner)> {
    let mut a = assignment(state);
    a.retain(|&(i, _)| !state.is_body_hidden(i));
    a
}

/// Plätze: die verschiedenen Besitzer nach Kennung (Vorschau zuletzt); über
/// [`MAX_ANALYSIS_SLOTS`] fallen die ältesten weg. Liefert die Plätze und die Zahl verworfener.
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
fn def_of(state: &AppState, owner: Owner) -> Option<SurfaceRef<'_>> {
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
/// Minimalradius oder Entformschräge. Ohne Eingaben (kann zwischen Abstimmung und Bild nicht vorkommen): Zebra-Vorgaben.
fn params_for(state: &AppState, owner: Owner, camera: &OrbitCamera) -> AnalysisParams {
    match def_of(state, owner) {
        Some(SurfaceRef::Zebra(def)) => AnalysisParams::zebra(&look_for(def, camera)),
        Some(SurfaceRef::Curvature(def)) => AnalysisParams::curvature(&curvature_look(state, def)),
        Some(SurfaceRef::MinRadius(def)) => AnalysisParams::curvature(&min_radius_look(def)),
        Some(SurfaceRef::Draft(def)) => draft_look(state, def).map_or_else(
            || AnalysisParams::zebra(&look_for(&ZebraDef::new(Vec::new()), camera)),
            |look| AnalysisParams::draft(&look),
        ),
        Some(SurfaceRef::Accessibility(_)) | None => {
            AnalysisParams::zebra(&look_for(&ZebraDef::new(Vec::new()), camera))
        }
    }
}

/// Eingaben für [`build_analysis`]: Netz, Körper (`None` bei Netzkörpern, deren Flächen keine
/// Flächenparameter haben) und Platz.
fn analysis_bodies<'a>(bodies: &'a [Body], entries: &[(usize, u32)]) -> Vec<AnalysisBody<'a>> {
    entries
        .iter()
        .filter_map(|&(i, slot)| {
            let b = bodies.get(i)?;
            Some(AnalysisBody {
                body: i,
                mesh: &b.mesh,
                solid: (b.kind != BodyKind::Mesh).then_some(&b.solid),
                slot,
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
                // Die Entformschräge nimmt bei Flächen ohne genaue Normale die Netznormale: kein
                // grauer Rückfall, kein Hinweis.
                Some(SurfaceKind::Draft) => {}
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
    now.degenerate_faces = analysis_bodies(&state.bodies, &curvature_entries)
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
    let data = (!entries.is_empty()).then(|| {
        let (highlight, marked) = state.scene_marks();
        let styles = state.body_styles();
        let palette = state.scene_palette();
        build_analysis(
            &analysis_bodies(&state.bodies, &entries),
            &highlight,
            &marked,
            &styles,
            &palette,
            &AnalysisLimits::default(),
        )
    });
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
}

fn restyle(state: &mut AppState) {
    state.zebra_memo.scene_version = state.scene_version;
    if state.analysis.is_none() {
        return;
    }
    let (highlight, marked) = state.scene_marks();
    let styles = state.body_styles();
    let palette = state.scene_palette();
    let bodies = analysis_bodies(&state.bodies, &state.zebra_memo.entries);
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
    let params: Vec<AnalysisParams> = state
        .zebra_memo
        .slots
        .iter()
        .map(|&owner| params_for(state, owner, camera))
        .collect();
    debug_assert!(params.len() <= MAX_ANALYSIS_SLOTS);
    Some(AnalysisDraw {
        data: data.clone(),
        geometry_version: state.analysis_geometry_version,
        look_version: state.analysis_look_version,
        params,
        // Tiefenkarten der Zugänglichkeit folgen in Task 7.
        access: None,
    })
}

/// Hat die Flächenanalyse `id` (Zebra, Krümmungskarte, Minimalradius, Entformschräge) eine
/// Warnung (keiner ihrer Körper ist am aktuellen Stand vorhanden, oder die Entformrichtung
/// fehlt)? Andere Analysen und unbekannte Kennungen: nein.
pub fn has_warning(state: &AppState, id: u32) -> bool {
    let Some(def) = state
        .document
        .analysis(id)
        .and_then(|a| a.surface())
        .filter(|&d| counts(d))
    else {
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

/// Hinweis zur Zeile im Browser: bei einer Warnung „keine Körper“ oder „Richtung fehlt“, sonst
/// leer.
pub fn row_hint(state: &AppState, id: u32) -> String {
    let Some(def) = state
        .document
        .analysis(id)
        .and_then(|a| a.surface())
        .filter(|&d| counts(d))
    else {
        return String::new();
    };
    if no_body_left(state, def) {
        tr!("analysis-no-bodies")
    } else if direction_gone(state, def) {
        tr!("draft-direction-gone")
    } else {
        String::new()
    }
}
