//! Zebra-Analyse in der Modellansicht (Spec Zebra, Task 8): welche Analyse welchen Körper
//! zeichnet, die Puffer dazu und was die Ansicht je Bild zeichnet. Die Puffer baut nur
//! [`sync`] (je Bild vor dem Zeichnen); die Szene ([`AppState::rebuild_scene`]) baut sie nie.

use crate::state::{AppState, Body, BodyKind};
use planora_drawing::BodyKey;
use planora_feature::{ZebraDef, ZebraDirection, ZebraView};
use planora_i18n::tr;
use planora_render::OrbitCamera;
use planora_render::analysis::{
    AnalysisBody, AnalysisData, AnalysisLimits, AnalysisParams, MAX_ANALYSIS_SLOTS,
    StripeDirection, StripeFrame, ZebraLook, build_analysis, restyle_analysis, stripe_frame,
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

/// Wem ein Körper in der Analyse gehört: einer Zebra-Analyse des Dokuments oder der Vorschau.
/// Die Ordnung (Analysen nach Kennung, die Vorschau zuletzt) ist die der Plätze.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Owner {
    Analysis(u32),
    Preview,
}

/// Merker der letzten Abstimmung ([`sync`]): Schlüssel der Geometrie, Szenenstand, Plätze und
/// was schon protokolliert ist.
#[derive(Debug, Default)]
pub struct ZebraMemo {
    /// `(bodies_revision, Zuordnung der sichtbaren analysierten Körper)` beim letzten Bau.
    key: Option<(u64, Vec<(usize, Owner)>)>,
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
    fallback_faces: usize,
    pole_faces: usize,
    dropped_slots: usize,
}

static NEXT_VERSION: AtomicU64 = AtomicU64::new(1);

/// Stände der Analyse sind über alle Tabs eindeutig (wie `scene_version`): der Renderer merkt
/// sich nur ein hochgeladenes Paar, ein Tab-Wechsel lädt so sicher neu.
fn next_version() -> u64 {
    NEXT_VERSION.fetch_add(1, Ordering::Relaxed)
}

/// Je vorhandenem Körper (Index in `state.bodies`, aufsteigend) seine Zebra-Analyse: die zuletzt
/// angelegte sichtbare (größte Kennung). Die Vorschau ohne `editing` gilt als neueste; mit
/// `editing` ersetzt sie diese Analyse (auch wenn sie ausgeblendet ist) und hat deren Alter.
/// Gelöschte oder zurückgerollte Körper fehlen; ausgeblendete Körper sind dabei.
pub fn assignment(state: &AppState) -> Vec<(usize, Owner)> {
    // Wie `mass_cache::body_index` (erster Treffer), einmal für alle Körper.
    let mut index: HashMap<BodyKey, usize> = HashMap::new();
    for (i, b) in state.bodies.iter().enumerate() {
        index.entry(state.document.body_key(b.source)).or_insert(i);
    }
    let mut best: Vec<Option<(u64, Owner)>> = vec![None; state.bodies.len()];
    let mut offer = |def: &ZebraDef, rank: u64, owner: Owner| {
        for key in &def.bodies {
            if let Some(&i) = index.get(key)
                && best[i].is_none_or(|(r, _)| r < rank)
            {
                best[i] = Some((rank, owner));
            }
        }
    };
    let editing = state.zebra_preview.as_ref().and_then(|p| p.editing);
    for a in &state.document.materials().analyses {
        let Some(def) = a.zebra() else {
            continue;
        };
        if a.visible && Some(a.id) != editing {
            offer(def, u64::from(a.id), Owner::Analysis(a.id));
        }
    }
    if let Some(p) = &state.zebra_preview {
        offer(
            &p.def,
            p.editing.map_or(u64::MAX, u64::from),
            Owner::Preview,
        );
    }
    best.into_iter()
        .enumerate()
        .filter_map(|(i, b)| b.map(|(_, owner)| (i, owner)))
        .collect()
}

/// [`assignment`] ohne ausgeblendete Körper.
fn visible_assignment(state: &AppState) -> Vec<(usize, Owner)> {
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

/// Die Eingaben des Besitzers: Analyse des Dokuments oder Vorschau.
fn def_of(state: &AppState, owner: Owner) -> Option<&ZebraDef> {
    match owner {
        Owner::Analysis(id) => state.document.analysis(id)?.zebra(),
        Owner::Preview => state.zebra_preview.as_ref().map(|p| &p.def),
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
/// `(bodies_revision, Zuordnung der sichtbaren analysierten Körper)`: neu bauen, beide Stände
/// neu. Sonst nur geänderte Szene (Hover, Auswahl, Aussehen): neu färben, nur `look_version`
/// neu.
pub fn sync(state: &mut AppState) {
    let key = (state.bodies_revision, visible_assignment(state));
    if state.zebra_memo.key.as_ref() != Some(&key) {
        rebuild(state, key);
    } else if state.zebra_memo.scene_version != state.scene_version {
        restyle(state);
    }
}

fn rebuild(state: &mut AppState, key: (u64, Vec<(usize, Owner)>)) {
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
    let memo = &mut state.zebra_memo;
    log_changes(&mut memo.logged, data.as_ref(), dropped);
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

/// Protokolliert Rückfälle auf Netznormalen und verworfene Plätze, wenn sich ihre Zahl
/// geändert hat (einmal je Änderung, nicht je Bild oder je Neubau mit gleichem Ergebnis).
fn log_changes(logged: &mut Logged, data: Option<&AnalysisData>, dropped_slots: usize) {
    let now = Logged {
        fallback_faces: data.map_or(0, |d| d.fallback_faces),
        pole_faces: data.map_or(0, |d| d.pole_faces),
        dropped_slots,
    };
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
    if now.dropped_slots != logged.dropped_slots && now.dropped_slots > 0 {
        crate::diag::info(&format!(
            "Zebra analysis: {} analyses exceed the {MAX_ANALYSIS_SLOTS} slots; the oldest are not shown",
            now.dropped_slots
        ));
    }
    *logged = now;
}

/// Was die Modellansicht in diesem Bild an Zebra-Analysen zeichnet (`None` ohne analysierte
/// Körper). Parameter je Platz aus den aktuellen Eingaben und der Kamera.
pub fn draw(state: &AppState, camera: &OrbitCamera) -> Option<AnalysisDraw> {
    let data = state.analysis.as_ref().filter(|d| !d.bodies.is_empty())?;
    let fallback = ZebraDef::new(Vec::new());
    let params: Vec<AnalysisParams> = state
        .zebra_memo
        .slots
        .iter()
        .map(|&owner| {
            let def = def_of(state, owner).unwrap_or(&fallback);
            AnalysisParams::zebra(&look_for(def, camera))
        })
        .collect();
    debug_assert!(params.len() <= MAX_ANALYSIS_SLOTS);
    Some(AnalysisDraw {
        data: data.clone(),
        geometry_version: state.analysis_geometry_version,
        look_version: state.analysis_look_version,
        params,
    })
}

/// Hat die Zebra-Analyse `id` eine Warnung (keiner ihrer Körper ist am aktuellen Stand
/// vorhanden)? Andere Analysen und unbekannte Kennungen: nein.
pub fn has_warning(state: &AppState, id: u32) -> bool {
    let Some(def) = state.document.analysis(id).and_then(|a| a.zebra()) else {
        return false;
    };
    !def.bodies
        .iter()
        .any(|&key| crate::mass_cache::body_index(state, key).is_some())
}

/// Hinweis zur Zeile im Browser: bei einer Warnung „keine Körper“, sonst leer.
pub fn row_hint(state: &AppState, id: u32) -> String {
    if has_warning(state, id) {
        tr!("analysis-no-bodies")
    } else {
        String::new()
    }
}
