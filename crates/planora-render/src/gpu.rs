use crate::access_map::{
    AccessDepthPass, AccessMaps, AccessMapsUniform, MAX_ACCESS_LAYERS, access_layer_attempts,
    access_map_size, access_texture_view, create_access_texture, create_access_texture_checked,
};
use crate::analysis::{
    ANALYSIS_GROUPS, AnalysisBodyDraw, AnalysisData, AnalysisGroup, AnalysisLimits, AnalysisParams,
    AnalysisVertex, MAX_ANALYSIS_SLOTS, UploadReport, VERTEX_EVAL_WIDTH, VertexEval,
    analysis_body_draws, analysis_group_source, exact_from, face_draw_ranges, kind_of_mode,
    next_analysis_group, plan_upload,
};
use crate::canvas::{CanvasDraw, CanvasGpu, CanvasTexture};
use crate::cap::{BodyRange, CapCut, CapVertex, cap_vertices};
use crate::moved::{MovedBodies, face_draws, face_range, line_draws, placed_bodies};
use crate::overlay::OverlayDraw;
use crate::scene::{FaceVertex, LineVertex, SceneData};
use crate::stroke::StrokeVertex;
use crate::style::{HiddenEdges, VisualStyle};
use crate::world_stroke::{WorldSegment, WorldStrokeDraw, WorldStrokeUniform};
use bytemuck::{Pod, Zeroable};
use egui_wgpu::wgpu::util::DeviceExt as _;
use egui_wgpu::{self, wgpu};
use std::ops::Range;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub use crate::cap::SectionDraw;

/// Muss zu `NativeOptions::multisampling` passen.
pub const MSAA_SAMPLES: u32 = 4;

/// Abtastungen je Bildpunkt in diesem Lauf: [`MSAA_SAMPLES`], mit OpenGL 1.
static SAMPLES: AtomicU32 = AtomicU32::new(MSAA_SAMPLES);

/// Mit so vielen Abtastungen zeichnen die Pipelines der Szene.
pub fn msaa_samples() -> u32 {
    SAMPLES.load(Ordering::Relaxed)
}

/// Legt die Abtastungen fest; vor dem Anlegen der Szene ([`GpuScene`]) aufrufen, passend zu
/// `NativeOptions::multisampling`.
pub fn set_msaa_samples(n: u32) {
    SAMPLES.store(n, Ordering::Relaxed);
}

/// Tiefe mit Stencil: der Stencil zählt die Füllung der Querschnitte ([`crate::cap_bodies`]).
/// Muss zu `NativeOptions::depth_buffer` = [`DEPTH_BUFFER_BITS`] und
/// `NativeOptions::stencil_buffer` = [`STENCIL_BUFFER_BITS`] passen (Test in `section_cap.rs`).
pub const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth24PlusStencil8;
/// Bits der Tiefe für `NativeOptions::depth_buffer`.
pub const DEPTH_BUFFER_BITS: u8 = 24;
/// Bits des Stencils für `NativeOptions::stencil_buffer`.
pub const STENCIL_BUFFER_BITS: u8 = 8;

/// Gemeinsame WGSL-Teile der Ansicht und der Analyse (Uniforms, `sliced`, `sectioned`,
/// `clipped`, `lit`); stehen nur hier und werden den Quellen vorangestellt.
pub const COMMON_WGSL: &str = include_str!("common.wgsl");

/// WGSL-Quelle der Ansicht: [`COMMON_WGSL`] + `shader.wgsl`.
pub fn viewport_shader_source() -> String {
    format!("{COMMON_WGSL}\n{}", include_str!("shader.wgsl"))
}

/// Ein Eckpunkt-Attribut von [`AnalysisVertex`] am Ort `location`.
const fn analysis_attribute(
    location: u32,
    format: wgpu::VertexFormat,
    offset: usize,
) -> wgpu::VertexAttribute {
    wgpu::VertexAttribute {
        format,
        offset: offset as u64,
        shader_location: location,
    }
}

/// Eckpunkt-Attribute der Analyse-Pipeline in der Reihenfolge von `vs_analysis` (Test in
/// `analysis_pipeline.rs`).
pub const ANALYSIS_ATTRIBUTES: [wgpu::VertexAttribute; 8] = {
    use std::mem::offset_of;
    use wgpu::VertexFormat as F;
    [
        analysis_attribute(0, F::Float32x3, offset_of!(AnalysisVertex, position)),
        analysis_attribute(1, F::Float32x3, offset_of!(AnalysisVertex, normal)),
        analysis_attribute(2, F::Float32x2, offset_of!(AnalysisVertex, uv)),
        analysis_attribute(3, F::Float32x4, offset_of!(AnalysisVertex, color)),
        analysis_attribute(4, F::Float32x4, offset_of!(AnalysisVertex, tint)),
        analysis_attribute(5, F::Float32, offset_of!(AnalysisVertex, gloss)),
        analysis_attribute(6, F::Uint32, offset_of!(AnalysisVertex, face)),
        analysis_attribute(7, F::Uint32, offset_of!(AnalysisVertex, slot)),
    ]
};

/// Höchstzahl der Ansichtsfenster mit eigenen GPU-Puffern ([`ViewportCallback::pane`], Spec §5.8).
pub const MAX_PANES: usize = 4;

/// Platz des Fensters `pane`. Eine Nummer ab [`MAX_PANES`] ist ein Fehler des Aufrufers: in
/// Debug-Bauten ein Abbruch, im Programm teilt sie sich still den letzten Platz.
fn pane_index(pane: usize) -> usize {
    debug_assert!(pane < MAX_PANES, "pane {pane} beyond MAX_PANES");
    pane.min(MAX_PANES - 1)
}

/// Größe des Uniform-Felds der Analyse-Parameter (alle Plätze).
const ANALYSIS_PARAMS_SIZE: usize = MAX_ANALYSIS_SLOTS * std::mem::size_of::<AnalysisParams>();

/// Was die Modellansicht in diesem Bild an Analysen zeichnet (nur die Modellansicht, nie
/// Zeichnungen, Exporte oder Vorschaubilder).
#[derive(Clone, Debug)]
pub struct AnalysisDraw {
    /// Gemeinsamer Satz Puffer aller analysierten Körper ([`crate::analysis::build_analysis`]).
    pub data: Arc<AnalysisData>,
    /// Neu bei geänderten Körpern oder Zuordnungen: alle Puffer neu hochladen.
    pub geometry_version: u64,
    /// Neu bei geändertem Hover, Auswahl oder Aussehen: nur die Eckpunkte neu schreiben.
    pub look_version: u64,
    /// Parameter je Platz (höchstens [`MAX_ANALYSIS_SLOTS`]; freie Plätze werden 0).
    pub params: Vec<AnalysisParams>,
    /// Tiefenkarten der Zugänglichkeit; `None` oder ohne Ebenen = keine (Platzhaltertextur).
    /// Neu gerendert nur bei geändertem [`AccessMaps::key`].
    pub access: Option<Arc<AccessMaps>>,
}

/// Was beim Hochladen einer Analyse zu tun ist ([`upload_plan`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Upload {
    Nothing,
    VerticesOnly,
    All,
}

/// Hochladeplan aus den hochgeladenen (`geometry_version`, `look_version`) und denen des Bildes:
/// neue Geometrie oder noch nichts hochgeladen → alles; nur neues Aussehen → nur Eckpunkte.
pub fn upload_plan(uploaded: Option<(u64, u64)>, next: (u64, u64)) -> Upload {
    match uploaded {
        Some((geometry, _)) if geometry != next.0 => Upload::All,
        Some((_, look)) if look != next.1 => Upload::VerticesOnly,
        Some(_) => Upload::Nothing,
        None => Upload::All,
    }
}

/// Was mit den Tiefenkarten der Zugänglichkeit zu tun ist ([`access_step`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AccessStep {
    /// Nichts: Karten aktuell, oder keine Karten und keine Textur.
    Nothing,
    /// Keine Zugänglichkeit mehr: Textur freigeben, Platzhalter binden.
    Release,
    /// Karten rendern; `create`: vorher die Textur anlegen.
    Render { create: bool },
}

/// Ebenen der Kartentextur für `needed` Ebenen: mindestens 2 (Minimum von GL, wie beim
/// Platzhalter), sonst genau so viele wie gebraucht.
pub fn access_texture_layers(needed: usize) -> u32 {
    needed.clamp(2, MAX_ACCESS_LAYERS) as u32
}

/// Wie [`access_step_within`] ohne gesenkte Grenze ([`MAX_ACCESS_LAYERS`]).
pub fn access_step(
    texture_layers: Option<u32>,
    rendered_key: Option<u64>,
    maps: Option<&AccessMaps>,
) -> AccessStep {
    access_step_within(texture_layers, rendered_key, maps, MAX_ACCESS_LAYERS as u32)
}

/// Schritt der Tiefenkarten aus den Ebenen der vorhandenen Textur (`None`: keine), dem Schlüssel
/// der gerenderten Karten, den Karten dieses Bildes und der Grenze `limit` der Ebenen (nach
/// Speichermangel die frühere, [`crate::access_map::ACCESS_FALLBACK_LAYERS`]): die Textur gibt
/// es nur, solange Karten mit Ebenen gezeichnet werden; sie wächst, wenn mehr Ebenen gebraucht
/// werden und die Grenze es erlaubt (kleiner wird sie nicht); gerendert wird nur bei neuem
/// Schlüssel.
pub fn access_step_within(
    texture_layers: Option<u32>,
    rendered_key: Option<u64>,
    maps: Option<&AccessMaps>,
    limit: u32,
) -> AccessStep {
    let wanted = |m: &AccessMaps| access_texture_layers(m.layers.len()).min(limit.max(2));
    match (maps.filter(|m| !m.layers.is_empty()), texture_layers) {
        (None, Some(_)) => AccessStep::Release,
        (None, None) => AccessStep::Nothing,
        (Some(_), None) => AccessStep::Render { create: true },
        (Some(m), Some(have)) if have < wanted(m) => AccessStep::Render { create: true },
        (Some(m), Some(_)) if rendered_key != Some(m.key) => AccessStep::Render { create: false },
        (Some(_), Some(_)) => AccessStep::Nothing,
    }
}

/// Ob die Zugänglichkeit ruht: keine Karten mit Ebenen zu zeichnen und keine Textur (mehr).
/// Dann sind ein gemerkter Speicherfehler und die gesenkte Ebenengrenze zu vergessen, damit der
/// nächste Versuch frisch beginnt.
pub fn access_bookkeeping_idle(maps: Option<&AccessMaps>, texture_layers: Option<u32>) -> bool {
    maps.is_none_or(|m| m.layers.is_empty()) && texture_layers.is_none()
}

/// Legt die Kartentextur neu an: die alte (`old`) gibt `release` vorher frei (Textur und die
/// Bind-Gruppe, die sie hält), im selben Bild, damit ihr Speicher dem neuen Versuch `create`
/// schon zur Verfügung steht (P3-18).
pub fn replace_access_texture<T>(
    old: Option<T>,
    release: impl FnOnce(T),
    create: impl FnOnce() -> Option<T>,
) -> Option<T> {
    if let Some(old) = old {
        release(old);
    }
    create()
}

/// Nach einem Speicherfehler der Kartentextur wird einmal neu versucht, frühestens nach dieser
/// Zeit (Festlegung 10h).
pub const ACCESS_RETRY_AFTER: Duration = Duration::from_secs(5);

/// Letzter Speicherfehler der Kartentextur für die Karten mit Schlüssel `key`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AccessFailure {
    /// Gescheitert zur Zeit `at`; der eine automatische neue Versuch nach
    /// [`ACCESS_RETRY_AFTER`] steht noch aus.
    Waiting { key: u64, at: Instant },
    /// Auch der neue Versuch ist gescheitert: grau, Knopf „Erneut versuchen“, kein Neuzeichnen
    /// mehr ([`access_repaint_after`]).
    NeedsRetry { key: u64 },
    /// „Erneut versuchen“ geklickt: genau ein neuer Versuch im nächsten Bild.
    RetryRequested { key: u64 },
}

impl AccessFailure {
    /// Schlüssel der gescheiterten Karten.
    pub fn key(&self) -> u64 {
        match *self {
            AccessFailure::Waiting { key, .. }
            | AccessFailure::NeedsRetry { key }
            | AccessFailure::RetryRequested { key } => key,
        }
    }

    /// Braucht es für die Karten `key` den Knopf „Erneut versuchen“?
    pub fn needs_retry(&self, key: u64) -> bool {
        *self == AccessFailure::NeedsRetry { key }
    }

    /// Nach dem Klick auf „Erneut versuchen“: aus [`AccessFailure::NeedsRetry`] wird
    /// [`AccessFailure::RetryRequested`]; sonst bleibt alles.
    pub fn retry_requested(self) -> AccessFailure {
        match self {
            AccessFailure::NeedsRetry { key } => AccessFailure::RetryRequested { key },
            other => other,
        }
    }
}

/// Fehlschlag nach dem Versuch `attempt` für die Karten `key` zur Zeit `now`: nach einem
/// neuen Versuch (automatisch oder geklickt) der Knopf, sonst warten auf den einen
/// automatischen neuen Versuch.
pub fn access_failure_after(attempt: AccessAttempt, key: u64, now: Instant) -> AccessFailure {
    match attempt {
        AccessAttempt::Retry => AccessFailure::NeedsRetry { key },
        AccessAttempt::Try | AccessAttempt::Skip => AccessFailure::Waiting { key, at: now },
    }
}

/// Wann die App für die Karten `key` spätestens wieder zeichnet (für den einen neuen Versuch
/// und damit ein Fehlschlag in der Ansicht ankommt): nach [`ACCESS_RETRY_AFTER`]; nach dem
/// zweiten Fehlschlag dieser Karten nicht mehr (`None`, bis „Erneut versuchen“).
pub fn access_repaint_after(failed: Option<&AccessFailure>, key: u64) -> Option<Duration> {
    match failed {
        Some(f) if f.needs_retry(key) => None,
        _ => Some(ACCESS_RETRY_AFTER),
    }
}

/// Ob die Karten mit Schlüssel `key` in diesem Bild versucht werden ([`access_attempt`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AccessAttempt {
    /// Normal: kein Fehlschlag für diese Karten.
    Try,
    /// Der eine neue Versuch nach [`ACCESS_RETRY_AFTER`] oder nach „Erneut versuchen“.
    Retry,
    /// Nicht versuchen (zu früh oder schon neu versucht): grau.
    Skip,
}

/// Versuch für die Karten `key` zur Zeit `now` nach dem letzten Fehlschlag `failed`.
pub fn access_attempt(failed: Option<&AccessFailure>, key: u64, now: Instant) -> AccessAttempt {
    match failed {
        Some(f) if f.key() != key => AccessAttempt::Try,
        Some(AccessFailure::Waiting { at, .. }) => {
            if now.saturating_duration_since(*at) >= ACCESS_RETRY_AFTER {
                AccessAttempt::Retry
            } else {
                AccessAttempt::Skip
            }
        }
        Some(AccessFailure::NeedsRetry { .. }) => AccessAttempt::Skip,
        Some(AccessFailure::RetryRequested { .. }) => AccessAttempt::Retry,
        None => AccessAttempt::Try,
    }
}

/// Ob nach einem Bild ohne Wartezeit gleich noch eines angefordert wird: nur für den einen
/// Neuversuch und nur bei sichtbarem Fenster. Ein minimiertes Fenster malt nicht, der Zustand
/// `Retry` bliebe also stehen, und die Anforderung wäre eine Dauerschleife.
pub fn access_retry_repaint(attempt: AccessAttempt, minimized: bool) -> bool {
    attempt == AccessAttempt::Retry && !minimized
}

/// Einträge der Bind-Gruppe 1 der Analyse: 0 Parameter, bei `exact` 1..=3 die Speicherpuffer
/// der Flächenauswertung, immer 4 die Tiefenkarten (`texture_2d_array<f32>`) und 5 ihr Uniform,
/// ohne `exact` dazu 6 die Eckenwerte des Rückfalls (`texture_2d_array<f32>`, nur
/// `textureLoad` im Eckpunkt-Shader, also ohne Filterung).
pub fn analysis_layout_entries(exact: bool) -> Vec<wgpu::BindGroupLayoutEntry> {
    let uniform = |binding| wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    };
    let mut entries = vec![uniform(0)];
    if exact {
        entries.extend((1..=3).map(analysis_storage_entry));
    }
    entries.push(wgpu::BindGroupLayoutEntry {
        binding: 4,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Texture {
            sample_type: crate::access_map::ACCESS_SAMPLE_TYPE,
            view_dimension: wgpu::TextureViewDimension::D2Array,
            multisampled: false,
        },
        count: None,
    });
    entries.push(uniform(5));
    if !exact {
        entries.push(wgpu::BindGroupLayoutEntry {
            binding: 6,
            visibility: wgpu::ShaderStages::VERTEX,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: false },
                view_dimension: wgpu::TextureViewDimension::D2Array,
                multisampled: false,
            },
            count: None,
        });
    }
    entries
}

/// Größe der Eckenwert-Textur für `count` Ecken: Breite [`VERTEX_EVAL_WIDTH`] (höchstens
/// `max_dim`), Höhe `⌈count / Breite⌉` (mindestens 1). `None`, wenn die Höhe über `max_dim`
/// läge (dann bleibt der Rückfall grau).
pub fn vertex_eval_size(count: usize, max_dim: u32) -> Option<(u32, u32)> {
    let width = VERTEX_EVAL_WIDTH.min(max_dim).max(1);
    let height = u32::try_from(count.div_ceil(width as usize).max(1)).ok()?;
    (height <= max_dim).then_some((width, height))
}

/// Texel der Eckenwert-Textur (`width × height`, zwei Schichten nacheinander): Schicht 0 =
/// (Normale xyz, k1), Schicht 1 = (k2, Krümmung gültig 1/0, 0, 0); Ecke `i` bei
/// `(i % width, i / width)`, freie Texel 0 (keine Normale, grau). Lage wie in
/// `surface_stub.wgsl`.
pub fn vertex_eval_texels(evals: &[VertexEval], width: u32, height: u32) -> Vec<[f32; 4]> {
    let layer = width as usize * height as usize;
    let mut texels = vec![[0.0f32; 4]; 2 * layer];
    for (i, e) in evals.iter().enumerate().take(layer) {
        let valid = e.k1.is_finite() && e.k2.is_finite();
        let (k1, k2) = if valid { (e.k1, e.k2) } else { (0.0, 0.0) };
        texels[i] = [e.normal[0], e.normal[1], e.normal[2], k1];
        texels[layer + i] = [k2, if valid { 1.0 } else { 0.0 }, 0.0, 0.0];
    }
    texels
}

/// Warnung ins Programmprotokoll, wenn die Eckenwerte des Rückfalls nicht auf das Gerät passen.
pub const VERTEX_EVALS_TOO_LARGE_WARNING: &str =
    "Surface analysis: vertex values exceed the texture limits, curvature is shown grey";

/// Eckenwert-Textur (Rgba32Float, zwei Schichten) für die Ecken von `data`; `None` ohne
/// passende Werte oder über den Grenzen des Geräts (dann grau, einmal je `geometry_version`
/// gemeldet).
fn vertex_eval_texture(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    data: &AnalysisData,
    reported: &mut Option<u64>,
    geometry_version: u64,
) -> Option<wgpu::TextureView> {
    if data.vertex_evals.len() != data.vertices.len() {
        return None;
    }
    let max_dim = device.limits().max_texture_dimension_2d;
    let Some((width, height)) = vertex_eval_size(data.vertex_evals.len(), max_dim) else {
        if *reported != Some(geometry_version) {
            *reported = Some(geometry_version);
            eprintln!("Warning: {VERTEX_EVALS_TOO_LARGE_WARNING}");
            crate::protokoll::warn(VERTEX_EVALS_TOO_LARGE_WARNING);
        }
        return None;
    };
    let texels = vertex_eval_texels(&data.vertex_evals, width, height);
    let texture = device.create_texture_with_data(
        queue,
        &wgpu::TextureDescriptor {
            label: Some("planora-analysis-vertex-evals"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 2,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba32Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        },
        wgpu::util::TextureDataOrder::LayerMajor,
        bytemuck::cast_slice(&texels),
    );
    Some(texture.create_view(&wgpu::TextureViewDescriptor {
        dimension: Some(wgpu::TextureViewDimension::D2Array),
        ..Default::default()
    }))
}

/// Platzhalter der Eckenwerte (1×1, zwei Schichten, alles 0: Netznormale, grau) für den Rückfall
/// ohne hochgeladene Werte.
fn vertex_eval_dummy(device: &wgpu::Device) -> wgpu::TextureView {
    device
        .create_texture(&wgpu::TextureDescriptor {
            label: Some("planora-analysis-vertex-evals-dummy"),
            size: wgpu::Extent3d {
                width: 1,
                height: 1,
                depth_or_array_layers: 2,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba32Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        })
        .create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::D2Array),
            ..Default::default()
        })
}

/// Indexbereiche des normalen Flächenwegs: ohne Analyse (`None`) alle Körper wie bisher, sonst
/// ohne die analysierten ([`face_draw_ranges`]).
pub fn face_ranges_for(bodies: &[BodyRange], analysed: Option<&[usize]>) -> Vec<Range<u32>> {
    face_draw_ranges(bodies, analysed.unwrap_or(&[]))
}

/// Welche Körper der normale Flächenweg auslässt: nur wenn die Analyse wirklich hochgeladen ist
/// (sonst erschienen die Körper gar nicht), dann genau die analysierten.
pub fn analysed_for_paint(uploaded: bool, bodies: &[usize]) -> Option<&[usize]> {
    uploaded.then_some(bodies)
}

/// Tiefe der Flächen (normaler Weg und Analyse): Tiefentest, schreibend, leicht nach hinten
/// geschoben, damit Kanten darüber sauber erscheinen.
fn face_depth_stencil() -> wgpu::DepthStencilState {
    wgpu::DepthStencilState {
        format: DEPTH_FORMAT,
        depth_write_enabled: Some(true),
        depth_compare: Some(wgpu::CompareFunction::Less),
        stencil: no_stencil(),
        bias: wgpu::DepthBiasState {
            constant: 2,
            slope_scale: crate::stroke::FACE_SLOPE_SCALE,
            clamp: 0.0,
        },
    }
}

/// Wie [`face_depth_stencil`], aber mit weniger Versatz: Bei bündigen Flächen gewinnt dieser
/// Körper ([`BodyRange::front`]). Kanten liegen weiter davor: [`crate::stroke::STROKE_DEPTH_BIAS`]
/// ist ein Vielfaches dieser 32 Schritte der Tiefe.
fn front_depth_stencil() -> wgpu::DepthStencilState {
    let mut state = face_depth_stencil();
    state.bias.constant = -32;
    state.bias.slope_scale = crate::stroke::FACE_SLOPE_SCALE / 2.0;
    state
}

/// Eintrag eines Speicherpuffers der Analyse (nur lesend, im Fragment-Shader).
fn analysis_storage_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Storage { read_only: true },
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    }
}

/// Hochgeladene Analyse: gemeinsamer Satz Puffer und Bind-Gruppe 1.
struct AnalysisGpu {
    vertex_buffer: wgpu::Buffer,
    /// Zahl der Eckpunkte im Puffer: nur bei gleicher Zahl schreibt `VerticesOnly` hinein.
    vertex_count: usize,
    index_buffer: wgpu::Buffer,
    /// Speicherpuffer der Flächenauswertung (nur bei `exact`), für neue Bind-Gruppen.
    storage_buffers: Vec<wgpu::Buffer>,
    /// Eckenwerte des Rückfalls (nur ohne `exact`), für neue Bind-Gruppen.
    vertex_evals: Option<wgpu::TextureView>,
    /// Hochgeladene Körperindizes (in Pufferreihenfolge).
    bodies: Vec<usize>,
    /// Je Körper Indexbereich und Platz ([`analysis_body_draws`]): danach wählt jedes Bild die
    /// Pipeline-Gruppe aus dem Modus des Platzes.
    body_draws: Vec<AnalysisBodyDraw>,
}

/// Tiefenkarten der Zugänglichkeit: `size × size × layers` ([`access_texture_layers`]).
struct AccessTexture {
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    size: u32,
    layers: u32,
}

/// Stencil aller Pipelines außer `cap_mark`/`cap_fill`: weder geprüft noch geschrieben.
pub(crate) fn no_stencil() -> wgpu::StencilState {
    wgpu::StencilState::default()
}

/// Tiefe und Stencil von `cap_mark`: jedes nicht verworfene Dreieck des Körpers kehrt den
/// Stencil um, ohne Tiefentest und ohne Tiefe zu schreiben (beide Seiten zählen).
fn cap_mark_depth_stencil() -> wgpu::DepthStencilState {
    let face = wgpu::StencilFaceState {
        compare: wgpu::CompareFunction::Always,
        fail_op: wgpu::StencilOperation::Keep,
        depth_fail_op: wgpu::StencilOperation::Keep,
        pass_op: wgpu::StencilOperation::Invert,
    };
    wgpu::DepthStencilState {
        format: DEPTH_FORMAT,
        depth_write_enabled: Some(false),
        depth_compare: Some(wgpu::CompareFunction::Always),
        stencil: wgpu::StencilState {
            front: face,
            back: face,
            read_mask: 0xff,
            write_mask: 0xff,
        },
        bias: wgpu::DepthBiasState::default(),
    }
}

/// Tiefe und Stencil von `cap_reset`: nach dem Füllen dasselbe Rechteck ohne Tiefentest; jeder
/// Bildpunkt setzt den Stencil auf 0. Bleibt sonst eine ungerade Zahl stehen (etwa wo Slice das
/// Füllrechteck verwirft), kippte sie die Parität aller späteren Körper dieses Bildes.
fn cap_reset_depth_stencil() -> wgpu::DepthStencilState {
    let face = wgpu::StencilFaceState {
        compare: wgpu::CompareFunction::Always,
        fail_op: wgpu::StencilOperation::Zero,
        depth_fail_op: wgpu::StencilOperation::Zero,
        pass_op: wgpu::StencilOperation::Zero,
    };
    wgpu::DepthStencilState {
        format: DEPTH_FORMAT,
        depth_write_enabled: Some(false),
        depth_compare: Some(wgpu::CompareFunction::Always),
        stencil: wgpu::StencilState {
            front: face,
            back: face,
            read_mask: 0xff,
            write_mask: 0xff,
        },
        bias: wgpu::DepthBiasState::default(),
    }
}

/// Ein Zeichenschritt des Querschnitts für den Körper an Position `.0` von `caps`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CapStep {
    Mark(usize),
    Fill(usize),
    Reset(usize),
}

/// Reihenfolge der Zeichenschritte für `count` Körper: je Körper markieren, füllen, zurücksetzen.
fn cap_steps(count: usize) -> impl Iterator<Item = CapStep> {
    (0..count).flat_map(|k| [CapStep::Mark(k), CapStep::Fill(k), CapStep::Reset(k)])
}

/// Farbziel von `cap_mark` und `cap_reset`: schreibt keine Farbe.
fn cap_mark_target(format: wgpu::TextureFormat) -> wgpu::ColorTargetState {
    wgpu::ColorTargetState {
        format,
        blend: None,
        write_mask: wgpu::ColorWrites::empty(),
    }
}

/// Tiefe und Stencil von `cap_fill`: gezeichnet, wo der Stencil nicht 0 ist (Referenz 0), mit
/// Tiefentest; jeder gezeichnete Bildpunkt setzt den Stencil für den nächsten Körper auf 0.
/// Versatz wie die Flächen: Skizzenlinien und Raster in der Schnittebene bleiben darüber sichtbar.
fn cap_fill_depth_stencil() -> wgpu::DepthStencilState {
    let face = wgpu::StencilFaceState {
        compare: wgpu::CompareFunction::NotEqual,
        fail_op: wgpu::StencilOperation::Keep,
        depth_fail_op: wgpu::StencilOperation::Zero,
        pass_op: wgpu::StencilOperation::Zero,
    };
    wgpu::DepthStencilState {
        format: DEPTH_FORMAT,
        depth_write_enabled: Some(true),
        depth_compare: Some(wgpu::CompareFunction::LessEqual),
        stencil: wgpu::StencilState {
            front: face,
            back: face,
            read_mask: 0xff,
            write_mask: 0xff,
        },
        bias: face_depth_stencil().bias,
    }
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Uniforms {
    view_proj: [[f32; 4]; 4],
    light_dir: [f32; 4],
    /// Schnittebene von Slice (siehe [`crate::slice_plane`]).
    slice: [f32; 4],
    /// Augenpunkt der Kamera (Welt, w = 1) für das Glanzlicht.
    eye: [f32; 4],
    /// 1,0 = Slice an; der Rest füllt auf 16 Byte auf (WGSL-Ausrichtung).
    slice_on: f32,
    _pad: [f32; 3],
    /// Schnittebene der Querschnittanalyse (siehe [`crate::section_plane`]).
    section: [f32; 4],
    /// 1,0 = Querschnitt an; der Rest füllt auf 16 Byte auf.
    section_on: f32,
    _pad2: [f32; 3],
    /// Bildgröße in physischen Pixeln (x, y; z, w ungenutzt) für das Strichmuster der verdeckten
    /// Kanten ([`ViewportCallback::viewport_px`]).
    viewport_px: [f32; 4],
    /// Kantenfarbe der Szene und ihr Ersatz in diesem Fenster ([`SceneData::edge_wire`]); in den
    /// schattierten Stilen gleich.
    edge_base: [f32; 4],
    edge_wire: [f32; 4],
    /// Lage der Körper mit der Instanznummer 1 ([`crate::moved`]).
    moved: [[f32; 4]; 4],
}

/// Ecke der verdeckten Kanten (`vs_hidden_line`): je Strecke beide Ecken hintereinander, jede mit
/// dem jeweils anderen Endpunkt, damit der Shader die Länge im Bild kennt.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
struct HiddenLineVertex {
    pos: [f32; 3],
    other: [f32; 3],
    color: [f32; 4],
    /// Weltlänge vom Anfang des Kantenzugs bis zum Anfang dieser Strecke (bei beiden Ecken
    /// gleich): das Strichmuster läuft so über die kurzen Strecken eines Bogens weiter.
    start: f32,
}

/// Die Ecken der verdeckten Kanten aus der Linienliste der Körperkanten (Paare von Ecken).
/// Beginnt eine Strecke genau am Ende der vorigen, gehört sie zum selben Kantenzug
/// (`scene.rs` legt die Strecken einer Kante so hintereinander) und `start` zählt weiter;
/// sonst beginnt ein neuer Zug bei 0.
fn hidden_line_vertices(lines: &[LineVertex]) -> Vec<HiddenLineVertex> {
    let mut previous_end: Option<[f32; 3]> = None;
    let mut length = 0.0f32;
    let mut out = Vec::with_capacity(lines.len());
    for &[a, b] in lines.as_chunks::<2>().0 {
        if previous_end != Some(a.position) {
            length = 0.0;
        }
        let start = length;
        length += glam::Vec3::from(b.position).distance(glam::Vec3::from(a.position));
        previous_end = Some(b.position);
        out.push(HiddenLineVertex {
            pos: a.position,
            other: b.position,
            color: a.color,
            start,
        });
        out.push(HiddenLineVertex {
            pos: b.position,
            other: a.position,
            color: b.color,
            start,
        });
    }
    out
}

/// Tiefe der Körperkanten ohne Schreiben: `LessEqual` für sichtbare, `Always` im Drahtkörper
/// (alle Kanten durchgezogen), `Greater` für verdeckte (nur hinter den Flächen).
fn line_depth_stencil(depth_compare: wgpu::CompareFunction) -> wgpu::DepthStencilState {
    wgpu::DepthStencilState {
        format: DEPTH_FORMAT,
        depth_write_enabled: Some(false),
        depth_compare: Some(depth_compare),
        stencil: no_stencil(),
        bias: wgpu::DepthBiasState::default(),
    }
}

/// Tiefe der Körperkanten im Stil „Drahtkörper“: ohne Prüfung, alle Kanten durchgezogen.
fn line_always_depth_stencil() -> wgpu::DepthStencilState {
    line_depth_stencil(wgpu::CompareFunction::Always)
}

/// Tiefe der verdeckten Kanten: nur wo eine Fläche davor liegt.
fn hidden_line_depth_stencil() -> wgpu::DepthStencilState {
    line_depth_stencil(wgpu::CompareFunction::Greater)
}

/// Ziel der Flächen in den Drahtkörper-Stilen: nur Tiefe, keine Farbe.
fn face_depth_target(format: wgpu::TextureFormat) -> wgpu::ColorTargetState {
    wgpu::ColorTargetState {
        format,
        blend: None,
        write_mask: wgpu::ColorWrites::empty(),
    }
}

/// Braucht der Stil Pipelines über die Vorgabe hinaus ([`StylePipelines`])?
fn style_needs_pipelines(style: VisualStyle) -> bool {
    !style.faces_colored() || style.hidden_edges() != HiddenEdges::None
}

/// Ein Bild wollte eine Analyse zeichnen, deren Pipeline noch im Hintergrund entsteht.
static ANALYSIS_WAITING: AtomicBool = AtomicBool::new(false);

/// Eine gewünschte Analyseart ist nicht verfügbar: der Bau ihrer Gruppe ist gescheitert (Fehler
/// der Grafikkarte, Panik oder kein Faden). Setzt jedes Bild aus den gewünschten Arten und
/// [`ANALYSIS_GROUPS_FAILED`] neu, der Faden beim Scheitern einer gewünschten Gruppe.
static ANALYSIS_FAILED: AtomicBool = AtomicBool::new(false);

/// Gruppen, deren Bau gescheitert ist (Bitmaske, [`group_bit`]); die übrigen baut der Faden
/// weiter.
static ANALYSIS_GROUPS_FAILED: AtomicU8 = AtomicU8::new(0);

/// Wartet die Analyse gerade auf ihre Pipeline? Die App zeigt dann einen Hinweis.
pub fn analysis_pipeline_waiting() -> bool {
    ANALYSIS_WAITING.load(Ordering::Relaxed)
}

/// Ist der Bau der Gruppe einer gewünschten Analyseart gescheitert? Die App zeigt dann „nicht
/// verfügbar“. Eine gescheiterte Gruppe, die gerade keiner will, zählt nicht.
pub fn analysis_pipeline_failed() -> bool {
    ANALYSIS_FAILED.load(Ordering::SeqCst)
}

/// Merkt die gescheiterten Gruppen `groups` (Bitmaske). `wanted`: Gruppen der gewünschten Arten;
/// ist eine davon gescheitert, „fehlgeschlagen“. „Wartet“ endet, wenn keine gewünschte Gruppe
/// mehr offen ist (fertig oder gescheitert).
fn mark_groups_failed(groups: u8, wanted: u8, reason: &str) {
    crate::protokoll::warn(&format!("analysis pipelines not available: {reason}"));
    let failed = ANALYSIS_GROUPS_FAILED.fetch_or(groups, Ordering::SeqCst) | groups;
    if wanted & failed != 0 {
        ANALYSIS_FAILED.store(true, Ordering::SeqCst);
    }
    if wanted & !(failed | ANALYSIS_GROUPS_READY.load(Ordering::SeqCst)) == 0 {
        ANALYSIS_WAITING.store(false, Ordering::SeqCst);
    }
}

/// Absichtlicher Fehler im Hintergrund-Bau (nur Tests, [`GpuScene::inject_analysis_fault`]).
#[doc(hidden)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnalysisBuildFault {
    /// Ein Shader ohne die Einstiegspunkte der Analyse: wgpu meldet einen Validierungsfehler.
    InvalidShader,
    /// Der Bau bricht mit einer Panik ab.
    Panic,
    /// Nur der Bau dieser Gruppe bricht mit einer Panik ab; die übrigen gelingen.
    PanicInGroup(AnalysisGroup),
}

/// Neuzeichnen anfordern, wenn der Hintergrund-Bau endet (fertig oder gescheitert).
pub type OnReady = Arc<dyn Fn() + Send + Sync>;

/// Nur ein Faden schreibt zugleich die Cache-Datei (Analyse-Faden und Kappen-Faden).
static SAVE: Mutex<()> = Mutex::new(());

/// Datei des Pipeline-Caches dieses Adapters unter `base`; nur unter Vulkan gibt es einen
/// Schlüssel ([`wgpu::util::pipeline_cache_key`]), sonst `None` (kein Cache).
pub fn pipeline_cache_path(
    info: &wgpu::AdapterInfo,
    base: &std::path::Path,
) -> Option<std::path::PathBuf> {
    if info.backend != wgpu::Backend::Vulkan {
        return None;
    }
    Some(base.join(wgpu::util::pipeline_cache_key(info)?))
}

/// Ordner der Cache-Dateien: Windows `%LOCALAPPDATA%\PlanoraCAD\cache`, sonst
/// `$XDG_CACHE_HOME/planora-cad` bzw. `~/.cache/planora-cad`. `None`, wenn kein Ort bekannt ist.
pub fn pipeline_cache_dir() -> Option<std::path::PathBuf> {
    let env = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty());
    if cfg!(windows) {
        return env("LOCALAPPDATA")
            .map(|d| std::path::PathBuf::from(d).join("PlanoraCAD").join("cache"));
    }
    let base = env("XDG_CACHE_HOME")
        .map(std::path::PathBuf::from)
        .or_else(|| env("HOME").map(|h| std::path::PathBuf::from(h).join(".cache")))?;
    Some(base.join("planora-cad"))
}

/// Pipeline-Cache samt Datei, in die er geschrieben wird.
#[doc(hidden)]
#[derive(Clone)]
pub struct PipelineCacheFile {
    cache: wgpu::PipelineCache,
    path: std::path::PathBuf,
    /// Inhalt der Datei beim Öffnen; unverändert wird nicht neu geschrieben.
    loaded: Option<Vec<u8>>,
    /// Programmversion, an die der Cache gebunden ist (Datei `<Schlüssel>.version`).
    version: String,
}

/// Datei neben dem Cache, in der die Programmversion steht, die ihn geschrieben hat.
fn cache_version_path(path: &std::path::Path) -> std::path::PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(".version");
    path.with_file_name(name)
}

/// Läuft der Prozess `pid` noch? Wo das nicht prüfbar ist, gilt er als laufend (dann greift nur
/// die Stundengrenze).
fn process_alive(pid: u32) -> bool {
    #[cfg(windows)]
    {
        use windows_sys::Win32::Foundation::{
            CloseHandle, ERROR_INVALID_PARAMETER, GetLastError, STILL_ACTIVE,
        };
        use windows_sys::Win32::System::Threading::{
            GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
        };
        // SAFETY: Das Handle wird nur hier benutzt und gleich wieder geschlossen.
        unsafe {
            let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if handle.is_null() {
                // Nur „ungültiger Parameter“ heißt: keinen Prozess mit dieser Nummer. Andere
                // Fehler (etwa „Zugriff verweigert“ bei einem Prozess eines anderen Nutzers)
                // heißen, dass er läuft.
                return GetLastError() != ERROR_INVALID_PARAMETER;
            }
            let mut code = 0u32;
            let ok = GetExitCodeProcess(handle, &mut code) != 0;
            CloseHandle(handle);
            !ok || code == STILL_ACTIVE as u32
        }
    }
    #[cfg(target_os = "linux")]
    {
        std::path::Path::new(&format!("/proc/{pid}")).exists()
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        let _ = pid;
        true
    }
}

/// Räumt in `dir` Temp-Dateien (`<Name>.<pid>.tmp`) ab, die ein abgestürzter Lauf liegen ließ:
/// die eines nicht mehr laufenden Prozesses und alle, die älter als eine Stunde sind.
pub fn cleanup_stale_tmp(dir: &std::path::Path, now: std::time::SystemTime) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(stem) = name.to_str().and_then(|n| n.strip_suffix(".tmp")) else {
            continue;
        };
        let Some(pid) = stem.rsplit('.').next().and_then(|p| p.parse::<u32>().ok()) else {
            continue;
        };
        let old = entry
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| now.duration_since(t).ok())
            .is_some_and(|age| age > std::time::Duration::from_secs(3600));
        if old || !process_alive(pid) {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

/// Name der Temp-Datei neben `path`, je Prozess eigen (zwei laufende Programme stören sich
/// nicht).
fn cache_tmp_path(path: &std::path::Path, pid: u32) -> std::path::PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(format!(".{pid}.tmp"));
    path.with_file_name(name)
}

/// Muss `new` geschrieben werden, nachdem beim Öffnen `loaded` in der Datei stand?
fn cache_needs_write(loaded: Option<&[u8]>, new: &[u8]) -> bool {
    loaded != Some(new)
}

impl PipelineCacheFile {
    /// Legt den Cache an, mit dem Inhalt der Datei (fehlend oder unlesbar: leer). `None`, wenn
    /// das Gerät keinen Pipeline-Cache kann oder der Adapter keinen Schlüssel hat. Meldet
    /// wgpu für die Datei einen Fehler (etwa ein Cache eines anderen Treibers), wird sie
    /// verworfen und der Cache leer angelegt: ein Cache darf nie den Start abbrechen.
    pub fn open(
        device: &wgpu::Device,
        info: &wgpu::AdapterInfo,
        base: &std::path::Path,
        version: &str,
    ) -> Option<Self> {
        if !device.features().contains(wgpu::Features::PIPELINE_CACHE) {
            return None;
        }
        let path = pipeline_cache_path(info, base)?;
        // Ein Cache anderer (oder unbekannter) Programmversion wird nicht geladen.
        let same_version =
            std::fs::read(cache_version_path(&path)).is_ok_and(|v| v == version.as_bytes());
        let loaded = if same_version {
            std::fs::read(&path).ok()
        } else {
            None
        };
        let create = |data: Option<&[u8]>| {
            let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
            // SAFETY: Die Daten stammen aus unserer eigenen Datei, die nur `save` aus
            // `PipelineCache::get_data` schreibt. wgpu prüft nur Kopf und Schlüssel, nicht den
            // Inhalt dahinter; eine beschädigte Datei kann also bis zum Treiber gelangen, der
            // seinen Cache selbst prüft. Fehler meldet der Fehlerbereich hier, statt dass der
            // Standard-Fehlerhandler das Programm abbricht; mit `fallback: true` entsteht sonst
            // ein leerer Cache.
            let cache = unsafe {
                device.create_pipeline_cache(&wgpu::PipelineCacheDescriptor {
                    label: Some("planora-pipelines"),
                    data,
                    fallback: true,
                })
            };
            (cache, pollster::block_on(scope.pop()))
        };
        let (cache, error) = create(loaded.as_deref());
        let (cache, loaded) = match error {
            None => (cache, loaded),
            Some(e) => {
                crate::protokoll::warn(&format!("pipeline cache file ignored: {e}"));
                let (cache, error) = create(None);
                if let Some(e) = error {
                    crate::protokoll::warn(&format!("pipeline cache not available: {e}"));
                    return None;
                }
                (cache, None)
            }
        };
        Some(Self {
            cache,
            path,
            loaded,
            version: version.to_owned(),
        })
    }

    /// Die beim Öffnen geladenen Daten (nur für Tests).
    #[doc(hidden)]
    pub fn loaded_for_tests(&self) -> Option<&[u8]> {
        self.loaded.as_deref()
    }

    /// Die Daten des Caches (für Tests und [`PipelineCacheFile::save`]).
    #[doc(hidden)]
    pub fn data(&self) -> Option<Vec<u8>> {
        self.cache.get_data()
    }

    /// Schreibt den Cache über eine Temp-Datei und Umbenennen, aber nur, wenn er sich gegenüber
    /// der geladenen Datei geändert hat; Fehler nur ins Protokoll.
    pub fn save(&self) {
        let _one_at_a_time = SAVE.lock().unwrap_or_else(|e| e.into_inner());
        let Some(data) = self.data() else {
            return;
        };
        if !cache_needs_write(self.loaded.as_deref(), &data) {
            return;
        }
        let result = (|| -> std::io::Result<()> {
            if let Some(dir) = self.path.parent() {
                std::fs::create_dir_all(dir)?;
            }
            let tmp = cache_tmp_path(&self.path, std::process::id());
            std::fs::write(&tmp, &data)?;
            std::fs::rename(&tmp, &self.path)?;
            let tmp = cache_tmp_path(&cache_version_path(&self.path), std::process::id());
            std::fs::write(&tmp, self.version.as_bytes())?;
            std::fs::rename(&tmp, cache_version_path(&self.path))
        })();
        if let Err(e) = result {
            crate::protokoll::warn(&format!("pipeline cache not written: {e}"));
        }
    }
}

/// Was zum Bauen der späten Pipelines nötig ist; Layouts und Shader-Module entstehen schon in
/// [`GpuScene::new`]. Alles darin ist `Clone` und `Send`, damit die Analyse-Pipeline in einem
/// Hintergrund-Faden entstehen kann.
#[derive(Clone)]
struct LazySource {
    shader: wgpu::ShaderModule,
    pipeline_layout: wgpu::PipelineLayout,
    /// Flächenmodul der Analyse: genaue Auswertung oder Ersatz ([`analysis_group_source`]).
    exact: bool,
    /// Nur Tests: WGSL-Quelle für jede Gruppe statt [`analysis_group_source`]
    /// ([`GpuScene::new_with_analysis_source`], [`AnalysisBuildFault::InvalidShader`]).
    analysis_source_for_tests: Option<String>,
    analysis_pipeline_layout: wgpu::PipelineLayout,
    target_format: wgpu::TextureFormat,
    multisample: wgpu::MultisampleState,
}

/// Die Pipelines der Analyse, je Gruppe eine ([`AnalysisGroup`]): mit der Flächenauswertung
/// braucht jede kalt auf NVIDIA/Vulkan Sekunden (Krümmung über 30 s), darum entstehen sie nie
/// im Bild, sondern nacheinander im Hintergrund ([`GpuScene::spawn_analysis_build`]). Was
/// fehlt, ist `None`; Körper dieser Gruppen erscheinen normal.
#[derive(Default)]
struct AnalysisPipelines {
    /// Flächen analysierter Körper, je Gruppe ([`AnalysisGroup::index`]).
    groups: [Option<wgpu::RenderPipeline>; ANALYSIS_GROUPS],
    /// Tiefendurchgang der Zugänglichkeit (entsteht mit [`AnalysisGroup::Access`]).
    access_pass: Option<AccessDepthPass>,
}

impl AnalysisPipelines {
    /// Vorhandene Gruppen als Bitmaske ([`group_bit`]).
    fn mask(&self) -> u8 {
        AnalysisGroup::ALL
            .into_iter()
            .filter(|g| self.groups[g.index()].is_some())
            .fold(0, |m, g| m | group_bit(g))
    }

    /// Legt eine fertige Gruppe ab.
    fn put(&mut self, group: AnalysisGroup, built: GroupBuild) {
        self.groups[group.index()] = Some(built.pipeline);
        if let Some(pass) = built.access_pass {
            self.access_pass = Some(pass);
        }
    }

    /// Übernimmt alles, was in `from` liegt (`from` ist danach leer).
    fn take_from(&mut self, from: &mut AnalysisPipelines) {
        for (mine, theirs) in self.groups.iter_mut().zip(from.groups.iter_mut()) {
            if theirs.is_some() {
                *mine = theirs.take();
            }
        }
        if from.access_pass.is_some() {
            self.access_pass = from.access_pass.take();
        }
    }
}

/// Ergebnis des Baus einer Gruppe.
struct GroupBuild {
    pipeline: wgpu::RenderPipeline,
    /// Nur bei [`AnalysisGroup::Access`].
    access_pass: Option<AccessDepthPass>,
}

/// Bit der Gruppe `group` in Masken je Gruppe.
fn group_bit(group: AnalysisGroup) -> u8 {
    1 << group.index()
}

/// Alle Gruppen als Bitmaske.
fn all_groups_mask() -> u8 {
    AnalysisGroup::ALL
        .into_iter()
        .fold(0, |m, g| m | group_bit(g))
}

/// Analysearten (Modusstufen), die `draw` zeichnen will: je Körper der Modus seines Platzes,
/// ohne Doppelte, in Körperreihenfolge. Ohne Körper (die App schickt dann keine Analyse) die
/// Arten aller belegten Plätze.
fn wanted_kinds(draw: &AnalysisDraw) -> Vec<u32> {
    let bodies = analysis_body_draws(&draw.data);
    let modes: Vec<f32> = if bodies.is_empty() {
        draw.params.iter().map(|p| p.mode[0]).collect()
    } else {
        bodies
            .iter()
            .map(|b| draw.params.get(b.slot as usize).map_or(0.0, |p| p.mode[0]))
            .collect()
    };
    let mut kinds = Vec::new();
    for kind in modes.into_iter().map(kind_of_mode) {
        if !kinds.contains(&kind) {
            kinds.push(kind);
        }
    }
    kinds
}

/// Gruppen der Arten `kinds` als Bitmaske.
fn kinds_mask(kinds: &[u32]) -> u8 {
    kinds
        .iter()
        .fold(0, |m, &k| m | group_bit(AnalysisGroup::of_kind(k)))
}

/// Bezeichnung der Pipeline einer Gruppe (Grafik-Debugger, Fehlermeldungen von wgpu).
fn group_label(group: AnalysisGroup) -> &'static str {
    match group {
        AnalysisGroup::Zebra => "planora-analysis-zebra",
        AnalysisGroup::Curvature => "planora-analysis-curvature",
        AnalysisGroup::Draft => "planora-analysis-draft",
        AnalysisGroup::Access => "planora-analysis-access",
    }
}

/// Render-Pipeline der Analyse (`vs_analysis`/`fs_analysis` aus `module`): Tiefe, MSAA und Cull
/// wie die Flächen, ohne Mischung. `constants` = Override-Konstanten des Fragment-Shaders
/// (das Programm übergibt keine).
#[allow(clippy::too_many_arguments)]
fn create_analysis_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    module: &wgpu::ShaderModule,
    target_format: wgpu::TextureFormat,
    multisample: wgpu::MultisampleState,
    constants: &[(&str, f64)],
    cache: Option<&wgpu::PipelineCache>,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("planora-analysis"),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module,
            entry_point: Some("vs_analysis"),
            buffers: &[Some(wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<AnalysisVertex>() as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &ANALYSIS_ATTRIBUTES,
            })],
            compilation_options: wgpu::PipelineCompilationOptions::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module,
            entry_point: Some("fs_analysis"),
            targets: &[Some(target_format.into())],
            compilation_options: wgpu::PipelineCompilationOptions {
                constants,
                ..Default::default()
            },
        }),
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            cull_mode: None,
            ..Default::default()
        },
        depth_stencil: Some(face_depth_stencil()),
        multisample,
        multiview_mask: None,
        cache,
    })
}

/// Bind-Gruppe 0 der Szene: ein Uniform für Eckpunkt- und Fragment-Shader.
fn viewport_bind_group_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("planora-viewport"),
        entries: &[wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        }],
    })
}

/// Layout der Analyse-Pipeline: Gruppe 0 der Szene, Gruppe 1 [`analysis_layout_entries`].
fn analysis_pipeline_layout(
    device: &wgpu::Device,
    viewport: &wgpu::BindGroupLayout,
    analysis: &wgpu::BindGroupLayout,
) -> wgpu::PipelineLayout {
    device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("planora-analysis"),
        bind_group_layouts: &[Some(viewport), Some(analysis)],
        immediate_size: 0,
    })
}

/// Nur Messungen (`pipeline_timing::cold_build_per_kind`): baut die Analyse-Pipeline genau wie
/// das Programm (Layout, Eckpunkte, Tiefe, MSAA), aber aus `module` und mit den
/// Override-Konstanten `constants`.
#[doc(hidden)]
pub fn analysis_pipeline_for_timing(
    device: &wgpu::Device,
    target_format: wgpu::TextureFormat,
    exact: bool,
    module: &wgpu::ShaderModule,
    constants: &[(&str, f64)],
    cache: Option<&wgpu::PipelineCache>,
) -> wgpu::RenderPipeline {
    let viewport = viewport_bind_group_layout(device);
    let analysis = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("planora-analysis"),
        entries: &analysis_layout_entries(exact),
    });
    let layout = analysis_pipeline_layout(device, &viewport, &analysis);
    let multisample = wgpu::MultisampleState {
        count: msaa_samples(),
        ..Default::default()
    };
    create_analysis_pipeline(
        device,
        &layout,
        module,
        target_format,
        multisample,
        constants,
        cache,
    )
}

/// Pipelines der Darstellungsstile außer der Vorgabe (TP 8, Spec §5.6), im ersten Bild mit
/// einem solchen Stil gebaut ([`GpuScene::ensure_style`]).
struct StylePipelines {
    /// Flächen nur in die Tiefe (Drahtkörper): gleiche Tiefe und gleicher Versatz wie die Flächen.
    face_depth: wgpu::RenderPipeline,
    /// Körperkanten ohne Tiefenprüfung (Drahtkörper).
    line_always: wgpu::RenderPipeline,
    /// Verdeckte Kanten: gestrichelt, gedämpft, nur hinter den Flächen.
    hidden_line: wgpu::RenderPipeline,
    /// Setzt die Tiefe des Fensters nach den Kanten zurück (Drahtkörper): Der unsichtbare
    /// Körper verdeckt dann keine Skizze und keine Ebene.
    depth_reset: wgpu::RenderPipeline,
}

/// Pipelines des Querschnitts; billig, sie entstehen im ersten Bild mit Schnitt.
struct CapPipelines {
    /// Körper im Stencil markieren, dann das Rechteck füllen ([`crate::cap`]).
    cap_mark: wgpu::RenderPipeline,
    /// Wie `cap_mark` für die Schnittflächen von Slice.
    cap_mark_slice: wgpu::RenderPipeline,
    cap_fill: wgpu::RenderPipeline,
    /// Wie `cap_fill`, aber nur in die Tiefe (Drahtkörper nach `depth_reset`).
    cap_depth: wgpu::RenderPipeline,
    /// Setzt den Stencil unter dem Rechteck ganz auf 0 (auch wo `fs_cap` verworfen hat).
    cap_reset: wgpu::RenderPipeline,
}

impl LazySource {
    /// Baut die Pipeline der Gruppe `group` aus ihrer eigenen Quelle (das Shader-Modul entsteht
    /// hier, im Faden des Baus); mit der Zugänglichkeit auch deren Tiefendurchgang.
    fn build_analysis_group(
        &self,
        device: &wgpu::Device,
        group: AnalysisGroup,
        cache_ref: Option<&wgpu::PipelineCache>,
    ) -> GroupBuild {
        let source = self
            .analysis_source_for_tests
            .clone()
            .unwrap_or_else(|| analysis_group_source(group, self.exact));
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some(group_label(group)),
            source: wgpu::ShaderSource::Wgsl(source.into()),
        });
        let pipeline = create_analysis_pipeline(
            device,
            &self.analysis_pipeline_layout,
            &module,
            self.target_format,
            self.multisample,
            &[],
            cache_ref,
        );
        let access_pass = (group == AnalysisGroup::Access)
            .then(|| AccessDepthPass::new_cached(device, cache_ref));
        GroupBuild {
            pipeline,
            access_pass,
        }
    }

    fn build_caps(
        &self,
        device: &wgpu::Device,
        cache_ref: Option<&wgpu::PipelineCache>,
    ) -> CapPipelines {
        let shader = &self.shader;
        let pipeline_layout = &self.pipeline_layout;
        let target_format = self.target_format;
        let multisample = self.multisample;
        // Querschnitt: Markieren mit den Flächenecken und `fs_cap_mark` (verwirft nur die
        // Querschnittseite, nicht Slice: sonst zählte die Parität ab der Slice-Ebene), ohne
        // Farbe; Füllen mit eigenem Rechteck (`vs_cap`/`fs_cap`). Für Slice umgekehrt.
        let make_mark = |label: &'static str, fragment: &'static str| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(pipeline_layout),
                vertex: wgpu::VertexState {
                    module: shader,
                    entry_point: Some("vs_face"),
                    buffers: &[Some(wgpu::VertexBufferLayout {
                        array_stride: std::mem::size_of::<FaceVertex>() as u64,
                        step_mode: wgpu::VertexStepMode::Vertex,
                        attributes: &wgpu::vertex_attr_array![
                            0 => Float32x3,
                            1 => Float32x3,
                            2 => Float32x4,
                            3 => Float32
                        ],
                    })],
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                },
                fragment: Some(wgpu::FragmentState {
                    module: shader,
                    entry_point: Some(fragment),
                    targets: &[Some(cap_mark_target(target_format))],
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                }),
                primitive: wgpu::PrimitiveState {
                    topology: wgpu::PrimitiveTopology::TriangleList,
                    cull_mode: None,
                    ..Default::default()
                },
                depth_stencil: Some(cap_mark_depth_stencil()),
                multisample,
                multiview_mask: None,
                cache: cache_ref,
            })
        };
        // Füllen und Zurücksetzen zeichnen dasselbe Rechteck (`vs_cap`).
        let make_cap_pipeline =
            |label: &'static str,
             fragment: &'static str,
             target: wgpu::ColorTargetState,
             depth_stencil: wgpu::DepthStencilState| {
                device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                    label: Some(label),
                    layout: Some(pipeline_layout),
                    vertex: wgpu::VertexState {
                        module: shader,
                        entry_point: Some("vs_cap"),
                        buffers: &[Some(wgpu::VertexBufferLayout {
                            array_stride: std::mem::size_of::<CapVertex>() as u64,
                            step_mode: wgpu::VertexStepMode::Vertex,
                            attributes: &wgpu::vertex_attr_array![
                                0 => Float32x3,
                                1 => Float32x4,
                                2 => Float32,
                                3 => Float32
                            ],
                        })],
                        compilation_options: wgpu::PipelineCompilationOptions::default(),
                    },
                    fragment: Some(wgpu::FragmentState {
                        module: shader,
                        entry_point: Some(fragment),
                        targets: &[Some(target)],
                        compilation_options: wgpu::PipelineCompilationOptions::default(),
                    }),
                    primitive: wgpu::PrimitiveState {
                        topology: wgpu::PrimitiveTopology::TriangleList,
                        cull_mode: None,
                        ..Default::default()
                    },
                    depth_stencil: Some(depth_stencil),
                    multisample,
                    multiview_mask: None,
                    cache: cache_ref,
                })
            };
        let cap_fill_pipeline = make_cap_pipeline(
            "planora-cap-fill",
            "fs_cap",
            target_format.into(),
            cap_fill_depth_stencil(),
        );
        let cap_depth_pipeline = make_cap_pipeline(
            "planora-cap-depth",
            "fs_cap",
            cap_mark_target(target_format),
            cap_fill_depth_stencil(),
        );
        let cap_reset_pipeline = make_cap_pipeline(
            "planora-cap-reset",
            "fs_cap_reset",
            cap_mark_target(target_format),
            cap_reset_depth_stencil(),
        );

        CapPipelines {
            cap_mark: make_mark("planora-cap-mark", "fs_cap_mark"),
            cap_mark_slice: make_mark("planora-cap-mark-slice", "fs_cap_mark_slice"),
            cap_fill: cap_fill_pipeline,
            cap_depth: cap_depth_pipeline,
            cap_reset: cap_reset_pipeline,
        }
    }

    /// Baut die Pipelines der Darstellungsstile ([`StylePipelines`]).
    fn build_style(
        &self,
        device: &wgpu::Device,
        cache_ref: Option<&wgpu::PipelineCache>,
    ) -> StylePipelines {
        let shader = &self.shader;
        let pipeline_layout = &self.pipeline_layout;
        let multisample = self.multisample;
        let face_depth = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("planora-faces-depth"),
            layout: Some(pipeline_layout),
            vertex: wgpu::VertexState {
                module: shader,
                entry_point: Some("vs_face"),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<FaceVertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![
                        0 => Float32x3,
                        1 => Float32x3,
                        2 => Float32x4,
                        3 => Float32
                    ],
                })],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            // `fs_face` verwirft wie gewohnt hinter Slice und Querschnitt; die Farbe fällt weg.
            fragment: Some(wgpu::FragmentState {
                module: shader,
                entry_point: Some("fs_face"),
                targets: &[Some(face_depth_target(self.target_format))],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: Some(face_depth_stencil()),
            multisample,
            multiview_mask: None,
            cache: cache_ref,
        });
        let line_always = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("planora-lines-always"),
            layout: Some(pipeline_layout),
            vertex: wgpu::VertexState {
                module: shader,
                entry_point: Some("vs_line"),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<LineVertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x4],
                })],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: shader,
                entry_point: Some("fs_line"),
                targets: &[Some(self.target_format.into())],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::LineList,
                ..Default::default()
            },
            depth_stencil: Some(line_always_depth_stencil()),
            multisample,
            multiview_mask: None,
            cache: cache_ref,
        });
        let hidden_line = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("planora-lines-hidden"),
            layout: Some(pipeline_layout),
            vertex: wgpu::VertexState {
                module: shader,
                entry_point: Some("vs_hidden_line"),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<HiddenLineVertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![
                        0 => Float32x3,
                        1 => Float32x3,
                        2 => Float32x4,
                        3 => Float32
                    ],
                })],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: shader,
                entry_point: Some("fs_hidden_line"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: self.target_format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::LineList,
                ..Default::default()
            },
            depth_stencil: Some(hidden_line_depth_stencil()),
            multisample,
            multiview_mask: None,
            cache: cache_ref,
        });
        let depth_reset = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("planora-depth-reset"),
            layout: Some(pipeline_layout),
            vertex: wgpu::VertexState {
                module: shader,
                entry_point: Some("vs_depth_reset"),
                buffers: &[],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: shader,
                entry_point: Some("fs_depth_reset"),
                targets: &[Some(face_depth_target(self.target_format))],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH_FORMAT,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::Always),
                stencil: no_stencil(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample,
            multiview_mask: None,
            cache: cache_ref,
        });
        StylePipelines {
            face_depth,
            line_always,
            hidden_line,
            depth_reset,
        }
    }
}

/// GPU-Puffer eines Ansichtsfensters (Spec §5.8): alles, was von Kamera, Fenstergröße oder Stil
/// des Fensters abhängt. Die Szene (Flächen, Kanten, Analysepuffer, Leinwände) teilen sich alle
/// Fenster in [`GpuScene`].
struct PaneGpu {
    /// Kamera, Licht, Schnitte und Fenstergröße ([`Uniforms`]), je Bild beschrieben.
    uniform_buffer: wgpu::Buffer,
    /// Gruppe 0 aller Pipelines mit `uniform_buffer`.
    bind_group: wgpu::BindGroup,
    /// Darstellungsstil dieses Fensters ([`ViewportCallback::style`]).
    style: VisualStyle,
    /// Vorschau beim Verschieben ([`ViewportCallback::moved`]).
    moved: Option<MovedBodies>,
    /// Raster und Achsen: ändern sich mit der Kamera, daher je Bild beschrieben.
    grid_vertex_buffer: Option<wgpu::Buffer>,
    grid_capacity: u32,
    grid_vertex_count: u32,
    /// Skizzenlinien und -flächen (Skizzen 12): fertig projizierte Dreiecke, je Bild beschrieben.
    stroke_vertex_buffer: Option<wgpu::Buffer>,
    stroke_capacity: u32,
    stroke_vertex_count: u32,
    /// Füllrechtecke dieses Bildes, je Körper sechs Ecken; wächst wie der Rasterpuffer.
    cap_vertex_buffer: Option<wgpu::Buffer>,
    cap_capacity: u32,
    /// Flächenindizes, Instanznummer und Schnitt der Körper mit Füllrechteck, in
    /// Pufferreihenfolge.
    caps: Vec<(Range<u32>, u32, CapCut)>,
    /// Weltstriche: Uniform und Instanzpuffer.
    world_stroke: WorldStrokePane,
    /// Je Bild neu beschriebene Puffer der Überlagerung samt Eckpunktzahl.
    overlay_triangles: OverlayBuffer,
    overlay_lines: OverlayBuffer,
    /// Umrisslinien gekrümmter Flächen ([`crate::silhouette`]), nur in den Drahtkörper-Stilen.
    silhouettes: OverlayBuffer,
    /// Szenenstand, Auge und Vorschau beim Verschieben, für die `silhouettes` gelten.
    silhouettes_for: Option<(u64, [u32; 3], Option<MovedBodies>)>,
    /// Uniform-Feld der Analyse-Parameter aller Plätze (Augpunkt und Bezugsrahmen der Streifen
    /// hängen an der Kamera), je Bild beschrieben.
    analysis_params: wgpu::Buffer,
    /// Bind-Gruppe 1 der hochgeladenen Analyse mit `analysis_params`; `None`, solange keine
    /// Analyse hochgeladen ist oder sich deren Puffer bzw. die Kartentextur geändert haben
    /// ([`GpuScene::invalidate_analysis_binds`]).
    analysis_bind_group: Option<wgpu::BindGroup>,
    /// Dieses Bild: Indexbereiche des Analysepuffers je Gruppe, deren Pipeline da ist.
    analysis_plan: Vec<(AnalysisGroup, Range<u32>)>,
    /// Dieses Bild: Körper, die die Analyse zeichnet (der normale Flächenweg lässt sie aus);
    /// Körper einer noch fehlenden Gruppe erscheinen normal.
    analysis_painted: Vec<usize>,
}

impl PaneGpu {
    fn new(
        device: &wgpu::Device,
        viewport_layout: &wgpu::BindGroupLayout,
        world_stroke: &WorldStrokeGpu,
    ) -> Self {
        let uniform_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("planora-uniforms"),
            contents: bytemuck::bytes_of(&Uniforms {
                view_proj: [[0.0; 4]; 4],
                light_dir: [0.0, 0.0, 1.0, 0.0],
                eye: [0.0, 0.0, 1.0, 1.0],
                slice: [0.0; 4],
                slice_on: 0.0,
                _pad: [0.0; 3],
                section: [0.0; 4],
                section_on: 0.0,
                _pad2: [0.0; 3],
                viewport_px: [1.0, 1.0, 0.0, 0.0],
                edge_base: [0.0; 4],
                edge_wire: [0.0; 4],
                moved: glam::Mat4::IDENTITY.to_cols_array_2d(),
            }),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::UNIFORM,
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("planora-viewport"),
            layout: viewport_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform_buffer.as_entire_binding(),
            }],
        });
        let analysis_params = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("planora-analysis-params"),
            size: ANALYSIS_PARAMS_SIZE as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::UNIFORM,
            mapped_at_creation: false,
        });
        Self {
            uniform_buffer,
            bind_group,
            style: VisualStyle::default(),
            moved: None,
            grid_vertex_buffer: None,
            grid_capacity: 0,
            grid_vertex_count: 0,
            stroke_vertex_buffer: None,
            stroke_capacity: 0,
            stroke_vertex_count: 0,
            cap_vertex_buffer: None,
            cap_capacity: 0,
            caps: Vec::new(),
            world_stroke: world_stroke.new_pane(device),
            overlay_triangles: OverlayBuffer::default(),
            overlay_lines: OverlayBuffer::default(),
            silhouettes: OverlayBuffer::default(),
            silhouettes_for: None,
            analysis_params,
            analysis_bind_group: None,
            analysis_plan: Vec::new(),
            analysis_painted: Vec::new(),
        }
    }

    /// Schreibt die Füllrechtecke von Querschnitt und Slice für dieses Bild ([`cap_vertices`]);
    /// ohne Schnitt oder ohne hochgeladene Flächen wird nichts gefüllt.
    /// `bodies` sind die Körper der hochgeladenen Szene, `faces` sagt, ob ihre Flächen da sind.
    fn upload_caps(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        cuts: [(Option<&SectionDraw>, CapCut); 2],
        bodies: &[BodyRange],
        faces: bool,
    ) {
        self.caps.clear();
        if !faces || cuts.iter().all(|(draw, _)| draw.is_none()) {
            return;
        }
        let (bodies, instances) = placed_bodies(bodies, self.moved.as_ref());
        let (mut vertices, mut caps) = (Vec::new(), Vec::new());
        for (draw, cut) in cuts {
            let Some(draw) = draw else { continue };
            let (quads, hit) = cap_vertices(&bodies, draw, cut);
            vertices.extend(quads);
            caps.extend(
                hit.iter()
                    .map(|&i| (face_range(&bodies[i]), instances[i], cut)),
            );
        }
        let Ok(count) = u32::try_from(vertices.len()) else {
            return;
        };
        if count == 0 {
            return;
        }
        if self.cap_vertex_buffer.is_none() || count > self.cap_capacity {
            let capacity = count.next_power_of_two().max(96);
            let bytes = u64::from(capacity) * std::mem::size_of::<CapVertex>() as u64;
            if bytes > device.limits().max_buffer_size {
                return;
            }
            self.cap_vertex_buffer = Some(device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("planora-cap-vertices"),
                size: bytes,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }));
            self.cap_capacity = capacity;
        }
        if let Some(buffer) = &self.cap_vertex_buffer {
            queue.write_buffer(buffer, 0, bytemuck::cast_slice(&vertices));
            self.caps = caps;
        }
    }

    /// Schreibt Raster und Achsen dieses Bildes; der Puffer wächst bei Bedarf (Zweierpotenz).
    fn upload_grid(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, grid: &[LineVertex]) {
        self.grid_vertex_count = 0;
        let Ok(count) = u32::try_from(grid.len()) else {
            return;
        };
        if count == 0 {
            return;
        }
        if self.grid_vertex_buffer.is_none() || count > self.grid_capacity {
            let capacity = count.next_power_of_two().max(1024);
            let bytes = u64::from(capacity) * std::mem::size_of::<LineVertex>() as u64;
            if bytes > device.limits().max_buffer_size {
                return;
            }
            self.grid_vertex_buffer = Some(device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("planora-grid-vertices"),
                size: bytes,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }));
            self.grid_capacity = capacity;
        }
        if let Some(buffer) = &self.grid_vertex_buffer {
            queue.write_buffer(buffer, 0, bytemuck::cast_slice(grid));
            self.grid_vertex_count = count;
        }
    }

    /// Schreibt die Skizzendreiecke dieses Bildes; wie beim Raster wächst der Puffer bei Bedarf.
    /// `limit_warned`: die Warnung „zu viele Skizzenlinien“ kam schon (für alle Fenster einmal).
    fn upload_strokes(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        strokes: &[StrokeVertex],
        limit_warned: &mut bool,
    ) {
        self.stroke_vertex_count = 0;
        // Passt nicht alles in einen Puffer, wird auf das Größtmögliche (ganze Dreiecke) begrenzt:
        // Es wird teilweise gezeichnet statt gar nicht.
        let vertex_bytes = std::mem::size_of::<StrokeVertex>() as u64;
        let max_count =
            u32::try_from(device.limits().max_buffer_size / vertex_bytes).unwrap_or(u32::MAX) / 3
                * 3;
        let wanted = u32::try_from(strokes.len()).unwrap_or(u32::MAX);
        let count = wanted.min(max_count);
        if count < wanted && !*limit_warned {
            *limit_warned = true;
            eprintln!(
                "Warning: too many sketch lines for the graphics card, only the first {count} of {wanted} vertices are drawn"
            );
        }
        if count == 0 {
            return;
        }
        let strokes = &strokes[..count as usize];
        if self.stroke_vertex_buffer.is_none() || count > self.stroke_capacity {
            let capacity = count.next_power_of_two().max(1024).min(max_count);
            let bytes = u64::from(capacity) * vertex_bytes;
            self.stroke_vertex_buffer = Some(device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("planora-stroke-vertices"),
                size: bytes,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }));
            self.stroke_capacity = capacity;
        }
        if let Some(buffer) = &self.stroke_vertex_buffer {
            queue.write_buffer(buffer, 0, bytemuck::cast_slice(strokes));
            self.stroke_vertex_count = count;
        }
    }
}

/// GPU-Ressourcen des Viewports. Liegen in `egui_wgpu::CallbackResources`.
pub struct GpuScene {
    /// Szenenstand, für den `contour_edges` geprüft ist.
    contour_version: Option<u64>,
    /// Mögliche Umrisskanten der Szene mit der Kennzahl ihrer Geometrie ([`crate::silhouette`]),
    /// erst beim ersten Fenster im Drahtkörper gebaut.
    contour_edges: Option<(u64, Vec<crate::silhouette::ContourEdge>)>,
    face_pipeline: wgpu::RenderPipeline,
    /// Körper, die bei bündigen Flächen vorn liegen ([`front_depth_stencil`]).
    front_pipeline: wgpu::RenderPipeline,
    line_pipeline: wgpu::RenderPipeline,
    grid_pipeline: wgpu::RenderPipeline,
    stroke_pipeline: wgpu::RenderPipeline,
    /// Weltstriche mit Breite im Shader (N8): Pipeline; Instanzpuffer und Uniform je Fenster.
    world_stroke: WorldStrokeGpu,
    /// Überlagerung der Kollisionsergebnisse (10d): Dreiecke und Kanten, ohne Tiefentest.
    overlay_triangle_pipeline: wgpu::RenderPipeline,
    overlay_line_pipeline: wgpu::RenderPipeline,
    /// Was die späten Pipelines zum Bauen brauchen, und sie selbst (erst ab dem ersten Bild mit
    /// Analyse oder Schnitt, [`GpuScene::ensure_caps`], [`GpuScene::spawn_analysis_build`]).
    lazy_source: LazySource,
    /// Fertige Analyse-Pipelines je Gruppe, aus dem Hintergrund übernommen
    /// ([`GpuScene::poll_analysis`]).
    analysis_pipelines: AnalysisPipelines,
    /// Übergabe vom Hintergrund-Faden an das nächste Bild (je fertiger Gruppe sofort).
    analysis_slot: Arc<Mutex<AnalysisPipelines>>,
    /// Gewünschte Analysearten des letzten Bildes ([`GpuScene::prefer_analysis_kinds`]): der
    /// Faden baut ihre Gruppen zuerst.
    analysis_preferred: Arc<Mutex<Vec<u32>>>,
    /// Der Hintergrund-Bau läuft, ist fertig oder gescheitert (nur einmal starten).
    analysis_build_started: bool,
    /// Nur Tests: der Hintergrund-Bau bricht mit einer Panik ab ([`AnalysisBuildFault::Panic`]).
    analysis_panic_for_tests: bool,
    /// Nur Tests: der Bau dieser Gruppe bricht mit einer Panik ab
    /// ([`AnalysisBuildFault::PanicInGroup`]).
    analysis_panic_group_for_tests: Option<AnalysisGroup>,
    /// Nur Tests: hält den Hintergrund-Bau an (siehe [`GpuScene::hold_analysis_build_for_tests`]).
    /// In einer Sperre, weil `Receiver` nicht `Sync` ist.
    analysis_hold_for_tests: Option<Mutex<std::sync::mpsc::Receiver<()>>>,
    /// Querschnitts-Pipelines, im ersten Bild mit Schnitt gebaut.
    cap_pipelines: Option<CapPipelines>,
    /// Pipelines der Darstellungsstile, im ersten Bild mit einem Stil außer der Vorgabe gebaut.
    style_pipelines: Option<StylePipelines>,
    /// Der Bau der Querschnitts-Pipelines ist gescheitert: Schnitte bleiben ohne Deckfläche.
    caps_failed: bool,
    /// Der Bau der Stil-Pipelines ist gescheitert: Es gilt die Vorgabe.
    style_failed: bool,
    /// Pipeline-Cache auf der Platte (nur Vulkan, [`PipelineCacheFile`]).
    pipeline_cache: Option<PipelineCacheFile>,
    /// Gruppe 0 (Kamera-Uniform) aller Pipelines; daraus die Bind-Gruppe jedes Fensters.
    viewport_layout: wgpu::BindGroupLayout,
    /// Puffer je Ansichtsfenster ([`ViewportCallback::pane`]), erst beim ersten Bild des Fensters
    /// angelegt. Alle `prepare` eines Bildes laufen vor allen `paint`: Was von der Kamera abhängt,
    /// darf darum nicht in einem gemeinsamen Puffer liegen (Spec §5.8).
    panes: [Option<PaneGpu>; MAX_PANES],
    face_vertex_buffer: Option<wgpu::Buffer>,
    face_index_buffer: Option<wgpu::Buffer>,
    line_vertex_buffer: Option<wgpu::Buffer>,
    /// Linienecken je Körper ([`SceneData::line_ranges`]).
    line_ranges: Vec<(usize, Range<u32>)>,
    /// Verdeckte Kanten ([`HiddenLineVertex`]): dieselben Strecken wie `line_vertex_buffer`.
    hidden_line_buffer: Option<wgpu::Buffer>,
    /// Szenen-Version, deren verdeckte Kanten nicht in einen Puffer passten
    /// ([`hidden_line_bytes`]): für sie wird nicht erneut gerechnet und gemeldet.
    hidden_lines_too_large: Option<u64>,
    /// Die Warnung „zu viele Skizzenlinien“ kam schon (nur einmal melden, für alle Fenster).
    stroke_limit_warned: bool,
    uploaded_version: Option<u64>,
    /// Zahl der Szenen-Hochladungen ([`GpuScene::upload_count`]).
    scene_uploads: u32,
    /// Körper der hochgeladenen Szene ([`SceneData::bodies`]).
    bodies: Vec<BodyRange>,
    /// Leinwände (Skizzen 9): vierte Pipeline samt Texturen.
    canvases: CanvasGpu,
    /// Analyse (Zebra): Layout `[viewport, analysis]` der Pipeline in [`AnalysisPipelines`].
    analysis_layout: wgpu::BindGroupLayout,
    /// Shader mit genauen Normalen aus Speicherpuffern ([`exact_from`]), sonst Rückfall mit den
    /// exakten Eckenwerten als Textur (Bindung 6).
    exact: bool,
    analysis: Option<AnalysisGpu>,
    /// Uniform `AccessMaps` (Bindung 5).
    access_uniform: wgpu::Buffer,
    /// Platzhalter 1×1 für Bindung 4 ohne Zugänglichkeit.
    access_dummy: wgpu::TextureView,
    /// Platzhalter der Eckenwerte für Bindung 6 (nur ohne `exact`).
    vertex_eval_dummy: Option<wgpu::TextureView>,
    /// `geometry_version`, für die „Eckenwerte zu groß“ schon gemeldet ist.
    vertex_evals_reported: Option<u64>,
    /// Echte Karten, nur solange eine Zugänglichkeitsanalyse gezeichnet wird.
    access_maps: Option<AccessTexture>,
    /// [`AccessMaps::key`] der gerenderten Karten.
    access_key: Option<u64>,
    /// Letzter Speicherfehler der Kartentextur: für diese Karten wird nur einmal nach
    /// [`ACCESS_RETRY_AFTER`] neu versucht ([`access_attempt`]), sonst bleibt die Analyse grau.
    access_failed: Option<AccessFailure>,
    /// Höchstens so viele Ebenen legt die Kartentextur an: [`MAX_ACCESS_LAYERS`], nach
    /// Speichermangel die frühere Grenze, bis keine Karten mehr gezeichnet werden (P3-17).
    access_layer_limit: usize,
    /// (`geometry_version`, `look_version`) der zuletzt behandelten Analyse, auch wenn sie zu
    /// groß war (dann warnt sie nur einmal je Geometrie).
    analysis_uploaded: Option<(u64, u64)>,
    /// `geometry_version`, für die „zu groß“ schon gemeldet ist ([`report_too_large`]).
    too_large_reported: Option<u64>,
}

thread_local! {
    /// Wie tief dieser Faden gerade in [`catch_analysis_panic`] steckt.
    static CAUGHT: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

/// Setzt [`CAUGHT`] beim Verlassen zurück, auch nach einer Panik.
struct CaughtGuard;

impl Drop for CaughtGuard {
    fn drop(&mut self) {
        let _ = CAUGHT.try_with(|c| c.set(c.get().saturating_sub(1)));
    }
}

/// Führt `f` aus und fängt seine Panik (Bau der Analyse-Pipeline). Solange `f` läuft, meldet
/// [`analysis_panic_caught`] diesem Faden „abgefangen“: Der Panik-Hook der App schreibt dann
/// keinen Absturzbericht (Rust ruft den Hook vor dem Abwickeln).
#[doc(hidden)]
pub fn catch_analysis_panic<R>(f: impl FnOnce() -> R) -> std::thread::Result<R> {
    let _ = CAUGHT.try_with(|c| c.set(c.get().saturating_add(1)));
    let _guard = CaughtGuard;
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f))
}

/// Steckt dieser Faden gerade in [`catch_analysis_panic`]?
#[doc(hidden)]
pub fn analysis_panic_caught() -> bool {
    CAUGHT.try_with(|c| c.get() > 0).unwrap_or(false)
}

/// Gruppen, die der Hintergrund-Faden schon in den Slot gelegt hat (Bitmaske, [`group_bit`]).
static ANALYSIS_GROUPS_READY: AtomicU8 = AtomicU8::new(0);

/// Hat der Hintergrund-Faden die Pipeline der Analyseart `kind` (Modusstufe 0..=6, wie
/// `p.mode.x`) schon gebaut? Arten einer Gruppe werden zusammen fertig ([`AnalysisGroup`]).
pub fn analysis_kind_ready(kind: u32) -> bool {
    ANALYSIS_GROUPS_READY.load(Ordering::SeqCst) & group_bit(AnalysisGroup::of_kind(kind)) != 0
}

/// Der Hintergrund-Faden steckt im Bau der Analyse-Pipelines (siehe [`analysis_build_running`]).
static ANALYSIS_RUNNING: AtomicBool = AtomicBool::new(false);

/// Das Programm wird beendet: der Hintergrund-Faden baut nichts Neues mehr und speichert nicht.
static ANALYSIS_EXIT: AtomicBool = AtomicBool::new(false);

/// [`prepare_exit`] hält die Speichersperre [`SAVE`] schon (nur einmal nehmen).
static EXIT_SAVE_HELD: AtomicBool = AtomicBool::new(false);

/// Wie das Programm nach [`prepare_exit`] endet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExitMode {
    /// Gewöhnlich: `main` kehrt zurück, alles wird abgebaut.
    Normal,
    /// Sofort und ohne Abbau: der Hintergrund-Faden steckt im Bau der Analyse-Pipelines, der
    /// Treiber bräuchte sonst bis zu einer Minute (Kaltbau), bevor das Gerät freigegeben ist.
    Hard,
}

/// Steckt der Hintergrund-Faden gerade im Bau der Analyse-Pipelines? Gilt vom Eintritt in den
/// Bau bis zu seinem Ende, auch wenn er später mehrere Pipelines nacheinander baut.
pub fn analysis_build_running() -> bool {
    ANALYSIS_RUNNING.load(Ordering::SeqCst)
}

/// Hat [`prepare_exit`] das Ende angekündigt? Der Hintergrund-Faden fragt das vor jedem Bau
/// und vor dem Speichern.
pub(crate) fn analysis_exit_requested() -> bool {
    ANALYSIS_EXIT.load(Ordering::SeqCst)
}

/// Bereitet das Programmende vor: der Hintergrund-Faden baut und speichert nichts mehr, und die
/// Speichersperre des Pipeline-Caches bleibt bis zum Prozessende genommen. So ist beim Beenden
/// kein Cache halb geschrieben (ein laufendes Speichern wird erst abgewartet). Liefert
/// [`ExitMode::Hard`], wenn der Faden gerade baut; dann soll das Programm sofort enden.
pub fn prepare_exit() -> ExitMode {
    // Reihenfolge wie im Faden (dort erst `ANALYSIS_RUNNING`, dann `ANALYSIS_EXIT`), beides
    // `SeqCst`: mindestens eine Seite sieht die andere. Entweder der Faden baut gar nicht erst,
    // oder hier steht `Hard`.
    ANALYSIS_EXIT.store(true, Ordering::SeqCst);
    if !EXIT_SAVE_HELD.swap(true, Ordering::SeqCst) {
        // Absichtlich nie freigegeben: bis zum Prozessende speichert niemand mehr.
        std::mem::forget(SAVE.lock().unwrap_or_else(|e| e.into_inner()));
    }
    if analysis_build_running() {
        ExitMode::Hard
    } else {
        ExitMode::Normal
    }
}

/// Soll die App „Analyse wird vorbereitet …“ zeigen? `wants`: das Bild will eine Analyse,
/// `have`: die Pipelines aller gewünschten Gruppen sind übernommen, `ready`: der Faden hat sie
/// alle gebaut, `failed`: er ist gescheitert.
#[doc(hidden)]
pub fn analysis_waiting(wants: bool, have: bool, ready: bool, failed: bool) -> bool {
    wants && !have && !ready && !failed
}

/// Baut die Analyse-Pipelines im Hintergrund-Faden, Fehler wie [`guarded_build`].
fn build_analysis_guarded(
    source: &LazySource,
    device: &wgpu::Device,
    group: AnalysisGroup,
    file: Option<&PipelineCacheFile>,
    panic_for_tests: bool,
    hold_for_tests: Option<&std::sync::mpsc::Receiver<()>>,
) -> Result<GroupBuild, String> {
    // Nur Tests: im Bau stehen bleiben, bis der Test freigibt.
    if let Some(hold) = hold_for_tests {
        let _ = hold.recv();
    }
    guarded_build(device, || {
        if panic_for_tests {
            panic!("injected analysis build panic (test)");
        }
        source.build_analysis_group(device, group, file.map(|c| &c.cache))
    })
}

/// Baut Pipelines mit `build` und gibt Fehler der Grafikkarte und Paniken als englischen Text
/// zurück, statt das Programm abzubrechen.
fn guarded_build<T>(device: &wgpu::Device, build: impl FnOnce() -> T) -> Result<T, String> {
    // Drei Bereiche: Scheitert die Übersetzung im Treiber oder Shader-Compiler (etwa FXC unter
    // DX12), meldet wgpu das als `Error::Internal`, nicht als Validierungsfehler (der Text
    // beginnt trotzdem mit „Validation Error“); ohne eigenen Bereich ginge es an den
    // Standard-Handler, und der löst eine Panik aus (CI-Lauf 49165227374).
    let validation = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let internal = device.push_error_scope(wgpu::ErrorFilter::Internal);
    let memory = device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
    let built = catch_analysis_panic(build);
    // Umgekehrte Reihenfolge des Anlegens.
    let memory = pollster::block_on(memory.pop());
    let internal = pollster::block_on(internal.pop());
    let validation = pollster::block_on(validation.pop());
    let built = built.map_err(|panic| {
        let text = panic
            .downcast_ref::<&str>()
            .map(|s| s.to_string())
            .or_else(|| panic.downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "unknown panic".to_string());
        format!("build panicked: {text}")
    })?;
    match memory.or(internal).or(validation) {
        Some(e) => Err(format!("GPU error: {e}")),
        None => Ok(built),
    }
}

impl GpuScene {
    /// Legt die Start-Pipelines an, hinterlegt sie in den Callback-Ressourcen von egui und startet
    /// den Hintergrund-Bau der Analyse (`repaint` meldet dessen Ende). Liefert, ob die Analyse
    /// genaue Normalen rechnet ([`exact_from`]).
    pub fn install(render_state: &egui_wgpu::RenderState, repaint: OnReady, version: &str) -> bool {
        let exact = exact_from(&render_state.adapter, &render_state.device);
        let cache = pipeline_cache_dir().and_then(|base| {
            cleanup_stale_tmp(&base, std::time::SystemTime::now());
            PipelineCacheFile::open(
                &render_state.device,
                &render_state.adapter.get_info(),
                &base,
                version,
            )
        });
        let mut gpu = Self::new_cached(
            &render_state.device,
            render_state.target_format,
            exact,
            cache,
        );
        if let Some(file) = &gpu.pipeline_cache {
            file.save();
        }
        // Die Analyse-Pipelines brauchen kalt Sekunden (Krümmung über 30 s): je Gruppe im
        // Hintergrund vorbauen, gewünschte Arten zuerst ([`GpuScene::prefer_analysis_kinds`]);
        // das Bild wartet nie darauf.
        gpu.spawn_analysis_build(&render_state.device, repaint);
        render_state.renderer.write().callback_resources.insert(gpu);
        exact
    }

    /// Gibt die Kartentextur der Zugänglichkeit frei, wenn die Modellansicht nicht mehr gemalt
    /// wird (Tabwechsel, Zeichnung): ohne Bild der Modellansicht läuft `update_analysis` nicht.
    pub fn release_access(render_state: &egui_wgpu::RenderState) {
        let mut renderer = render_state.renderer.write();
        if let Some(scene) = renderer.callback_resources.get_mut::<GpuScene>() {
            scene.release_access_maps(&render_state.device, &render_state.queue);
        }
    }

    /// Gibt die Kartentextur frei und vergisst ihren Schlüssel: dieselben Karten entstehen im
    /// nächsten Bild der Modellansicht neu. Ein gemerkter Speicherfehler und die gesenkte
    /// Ebenengrenze werden vergessen: der nächste Versuch beginnt frisch. Die Analyse bleibt
    /// hochgeladen (ihre Bind-Gruppe bindet danach den Platzhalter).
    pub fn release_access_maps(&mut self, _device: &wgpu::Device, queue: &wgpu::Queue) {
        self.reset_access_bookkeeping();
        if self.access_maps.is_none() && self.access_key.is_none() {
            return;
        }
        self.drop_access_texture(queue);
        // Die Bind-Gruppen der Fenster hielten die Textur sonst am Leben.
        self.invalidate_analysis_binds();
    }

    /// Vergisst den Speicherfehler der Karten und senkt die Ebenengrenze nicht mehr.
    fn reset_access_bookkeeping(&mut self) {
        self.access_failed = None;
        self.access_layer_limit = MAX_ACCESS_LAYERS;
    }

    /// Kartentextur und Schlüssel weg, Uniform auf 0 (die Bind-Gruppe baut der Aufrufer neu).
    fn drop_access_texture(&mut self, queue: &wgpu::Queue) {
        self.access_maps = None;
        self.access_key = None;
        queue.write_buffer(
            &self.access_uniform,
            0,
            bytemuck::bytes_of(&AccessMapsUniform::zeroed()),
        );
    }

    /// Ob gerade eine Kartentextur der Zugänglichkeit besteht.
    pub fn has_access_texture(&self) -> bool {
        self.access_maps.is_some()
    }

    /// Letzter Speicherfehler der Kartentextur (`None`: keiner oder behoben).
    pub fn access_failure(&self) -> Option<AccessFailure> {
        self.access_failed
    }

    /// Höchstzahl der Ebenen auf diesem Gerät gerade ([`MAX_ACCESS_LAYERS`] oder nach
    /// Speichermangel die frühere Grenze).
    pub fn access_layer_limit(&self) -> usize {
        self.access_layer_limit
    }

    /// „Erneut versuchen“: nach dem zweiten Fehlschlag genau ein neuer Versuch im nächsten Bild
    /// ([`AccessFailure::retry_requested`]); sonst nichts.
    pub fn retry_access(&mut self) {
        self.access_failed = self.access_failed.map(AccessFailure::retry_requested);
    }

    /// Stand der Kartentextur für die App: letzter Speicherfehler und Höchstzahl der Ebenen.
    /// Bei `retry` vorher „Erneut versuchen“ ([`GpuScene::retry_access`]).
    pub fn access_status(
        render_state: &egui_wgpu::RenderState,
        retry: bool,
    ) -> (Option<AccessFailure>, usize) {
        let mut renderer = render_state.renderer.write();
        match renderer.callback_resources.get_mut::<GpuScene>() {
            Some(scene) => {
                if retry {
                    scene.retry_access();
                }
                (scene.access_failed, scene.access_layer_limit)
            }
            None => (None, MAX_ACCESS_LAYERS),
        }
    }

    /// Nur für Tests öffentlich; das Programm nimmt [`GpuScene::install`].
    #[doc(hidden)]
    pub fn new(device: &wgpu::Device, target_format: wgpu::TextureFormat, exact: bool) -> Self {
        let mut scene = Self::new_cached(device, target_format, exact, None);
        // Tests wollen die Analyse sofort; das Programm baut sie im Hintergrund.
        scene.build_groups_now(device, &AnalysisGroup::ALL);
        scene.analysis_build_started = true;
        scene
    }

    /// Baut die fehlenden Gruppen `groups` sofort, in diesem Faden (nur Tests).
    fn build_groups_now(&mut self, device: &wgpu::Device, groups: &[AnalysisGroup]) {
        for &group in groups {
            if self.analysis_pipelines.groups[group.index()].is_none() {
                let built = self.lazy_source.build_analysis_group(device, group, None);
                self.analysis_pipelines.put(group, built);
            }
        }
    }

    /// Nur Tests: baut die Gruppen der Analysearten `kinds` (Modusstufen) sofort, in diesem
    /// Faden; die übrigen fehlen weiter (so wie mitten im Hintergrund-Bau).
    #[doc(hidden)]
    pub fn build_analysis_kinds_for_tests(&mut self, device: &wgpu::Device, kinds: &[u32]) {
        let groups: Vec<AnalysisGroup> = kinds.iter().map(|&k| AnalysisGroup::of_kind(k)).collect();
        self.build_groups_now(device, &groups);
        self.analysis_build_started = true;
    }

    /// Nur Tests (Referenzbilder der Analyse): eine Szene, in der nur die Gruppe `group` da
    /// ist, gebaut aus der WGSL-Quelle `source` statt aus [`analysis_group_source`]. Bindungen
    /// und Eckpunkte müssen zu denen des Programms passen.
    #[doc(hidden)]
    pub fn new_with_analysis_source(
        device: &wgpu::Device,
        target_format: wgpu::TextureFormat,
        exact: bool,
        group: AnalysisGroup,
        source: &str,
    ) -> Self {
        let mut scene = Self::new_cached(device, target_format, exact, None);
        scene.lazy_source.analysis_source_for_tests = Some(source.to_owned());
        scene.build_groups_now(device, &[group]);
        scene.analysis_build_started = true;
        scene
    }

    /// Wie [`GpuScene::new`], mit einem Pipeline-Cache für alle Pipelines (Start und spät).
    /// Die Pipelines der Analyse und Zugänglichkeit baut [`GpuScene::spawn_analysis_build`] im
    /// Hintergrund, die der Kappen [`GpuScene::ensure_caps`] im ersten Bild mit Schnitt;
    /// Layouts und Shader-Module liegen schon hier.
    #[doc(hidden)]
    pub fn new_cached(
        device: &wgpu::Device,
        target_format: wgpu::TextureFormat,
        exact: bool,
        pipeline_cache: Option<PipelineCacheFile>,
    ) -> Self {
        let cache_ref = pipeline_cache.as_ref().map(|c| &c.cache);
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("planora-viewport"),
            source: wgpu::ShaderSource::Wgsl(viewport_shader_source().into()),
        });

        let bind_group_layout = viewport_bind_group_layout(device);

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("planora-viewport"),
            bind_group_layouts: &[Some(&bind_group_layout)],
            immediate_size: 0,
        });

        let canvases = CanvasGpu::new(device, target_format, &bind_group_layout, cache_ref);

        let multisample = wgpu::MultisampleState {
            count: msaa_samples(),
            ..Default::default()
        };

        let face_pipeline_with = |label, depth| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs_face"),
                    buffers: &[Some(wgpu::VertexBufferLayout {
                        array_stride: std::mem::size_of::<FaceVertex>() as u64,
                        step_mode: wgpu::VertexStepMode::Vertex,
                        attributes: &wgpu::vertex_attr_array![
                            0 => Float32x3,
                            1 => Float32x3,
                            2 => Float32x4,
                            3 => Float32
                        ],
                    })],
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some("fs_face"),
                    targets: &[Some(target_format.into())],
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                }),
                primitive: wgpu::PrimitiveState {
                    topology: wgpu::PrimitiveTopology::TriangleList,
                    cull_mode: None,
                    ..Default::default()
                },
                depth_stencil: Some(depth),
                multisample,
                multiview_mask: None,
                cache: cache_ref,
            })
        };
        let face_pipeline = face_pipeline_with("planora-faces", face_depth_stencil());
        let front_pipeline = face_pipeline_with("planora-front-faces", front_depth_stencil());

        // Analyse: Gruppe 1 mit den Parametern, bei `exact` dazu die drei Speicherpuffer der
        // Flächenauswertung, immer die Tiefenkarten der Zugänglichkeit
        // ([`analysis_layout_entries`]). Tiefe, MSAA und Cull wie die Flächen, ohne Mischung.
        let analysis_entries = analysis_layout_entries(exact);
        let analysis_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("planora-analysis"),
            entries: &analysis_entries,
        });
        let analysis_pipeline_layout =
            analysis_pipeline_layout(device, &bind_group_layout, &analysis_layout);
        let access_uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("planora-access-uniform"),
            size: std::mem::size_of::<AccessMapsUniform>() as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::UNIFORM,
            mapped_at_creation: false,
        });
        // Zwei Ebenen statt einer: unter GL wäre eine einzelne Ebene keine Array-Textur.
        let access_dummy = access_texture_view(&create_access_texture(device, 1, 2));
        let vertex_eval_dummy = (!exact).then(|| vertex_eval_dummy(device));

        // Kantenlinien der Körper (deckend, Slice schneidet sie) und Raster (mit Alphamischung,
        // blendet aus, ohne Slice).
        let make_line_pipeline =
            |label: &'static str,
             fragment: &'static str,
             blend: Option<wgpu::BlendState>,
             topology: wgpu::PrimitiveTopology,
             depth_compare: wgpu::CompareFunction| {
                device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                    label: Some(label),
                    layout: Some(&pipeline_layout),
                    vertex: wgpu::VertexState {
                        module: &shader,
                        entry_point: Some("vs_line"),
                        buffers: &[Some(wgpu::VertexBufferLayout {
                            array_stride: std::mem::size_of::<LineVertex>() as u64,
                            step_mode: wgpu::VertexStepMode::Vertex,
                            attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x4],
                        })],
                        compilation_options: wgpu::PipelineCompilationOptions::default(),
                    },
                    fragment: Some(wgpu::FragmentState {
                        module: &shader,
                        entry_point: Some(fragment),
                        targets: &[Some(wgpu::ColorTargetState {
                            format: target_format,
                            blend,
                            write_mask: wgpu::ColorWrites::ALL,
                        })],
                        compilation_options: wgpu::PipelineCompilationOptions::default(),
                    }),
                    primitive: wgpu::PrimitiveState {
                        topology,
                        ..Default::default()
                    },
                    depth_stencil: Some(line_depth_stencil(depth_compare)),
                    multisample,
                    multiview_mask: None,
                    cache: cache_ref,
                })
            };
        let line_pipeline = make_line_pipeline(
            "planora-lines",
            "fs_line",
            None,
            wgpu::PrimitiveTopology::LineList,
            wgpu::CompareFunction::LessEqual,
        );
        let grid_pipeline = make_line_pipeline(
            "planora-grid",
            "fs_grid",
            Some(wgpu::BlendState::ALPHA_BLENDING),
            wgpu::PrimitiveTopology::LineList,
            wgpu::CompareFunction::LessEqual,
        );
        // Überlagerung der Kollision (10d): ohne Tiefentest gegen die Szene, durchscheinend.
        let overlay_triangle_pipeline = make_line_pipeline(
            "planora-overlay-triangles",
            "fs_overlay",
            Some(wgpu::BlendState::ALPHA_BLENDING),
            wgpu::PrimitiveTopology::TriangleList,
            wgpu::CompareFunction::Always,
        );
        let overlay_line_pipeline = make_line_pipeline(
            "planora-overlay-lines",
            "fs_overlay",
            Some(wgpu::BlendState::ALPHA_BLENDING),
            wgpu::PrimitiveTopology::LineList,
            wgpu::CompareFunction::Always,
        );

        // Skizzenlinien: Dreiecke, Tiefe LessEqual ohne Schreiben, Alphamischung.
        let stroke_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("planora-strokes"),
            source: wgpu::ShaderSource::Wgsl(include_str!("stroke.wgsl").into()),
        });
        let stroke_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("planora-strokes"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &stroke_shader,
                entry_point: Some("vs_stroke"),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<StrokeVertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![
                        0 => Float32x3, 1 => Float32x4, 2 => Float32
                    ],
                })],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &stroke_shader,
                entry_point: Some("fs_stroke"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: target_format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH_FORMAT,
                depth_write_enabled: Some(false),
                depth_compare: Some(wgpu::CompareFunction::LessEqual),
                stencil: no_stencil(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample,
            multiview_mask: None,
            cache: cache_ref,
        });

        Self {
            face_pipeline,
            front_pipeline,
            line_pipeline,
            grid_pipeline,
            stroke_pipeline,
            world_stroke: WorldStrokeGpu::new(device, target_format, multisample, cache_ref),
            lazy_source: LazySource {
                shader,
                pipeline_layout,
                exact,
                analysis_source_for_tests: None,
                analysis_pipeline_layout,
                target_format,
                multisample,
            },
            analysis_pipelines: AnalysisPipelines::default(),
            analysis_slot: Arc::new(Mutex::new(AnalysisPipelines::default())),
            analysis_preferred: Arc::new(Mutex::new(Vec::new())),
            analysis_build_started: false,
            analysis_panic_for_tests: false,
            analysis_hold_for_tests: None,
            analysis_panic_group_for_tests: None,
            cap_pipelines: None,
            style_pipelines: None,
            caps_failed: false,
            style_failed: false,
            pipeline_cache,
            viewport_layout: bind_group_layout,
            panes: Default::default(),
            face_vertex_buffer: None,
            face_index_buffer: None,
            line_vertex_buffer: None,
            line_ranges: Vec::new(),
            hidden_line_buffer: None,
            hidden_lines_too_large: None,
            stroke_limit_warned: false,
            contour_version: None,
            contour_edges: None,
            overlay_triangle_pipeline,
            overlay_line_pipeline,
            uploaded_version: None,
            scene_uploads: 0,
            bodies: Vec::new(),
            canvases,
            analysis_layout,
            exact,
            analysis: None,
            access_uniform,
            access_dummy,
            vertex_eval_dummy,
            vertex_evals_reported: None,
            access_maps: None,
            access_key: None,
            access_failed: None,
            access_layer_limit: MAX_ACCESS_LAYERS,
            analysis_uploaded: None,
            too_large_reported: None,
        }
    }

    /// Schreibt die Parameter und lädt die Analyse nach [`upload_plan`] hoch; ohne Analyse
    /// wird nichts gezeichnet und der normale Flächenweg zeichnet alle Körper. Liefert den
    /// Tiefendurchgang der Zugänglichkeit, falls die Karten neu entstehen ([`access_step`]).
    fn update_analysis(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        draw: Option<&AnalysisDraw>,
    ) -> Option<wgpu::CommandBuffer> {
        let Some(draw) = draw else {
            if self.analysis.take().is_some() {
                self.invalidate_analysis_binds();
            }
            self.analysis_uploaded = None;
            self.update_access(device, queue, None);
            return None;
        };
        let (view_changed, access_commands) =
            self.update_access(device, queue, draw.access.as_deref());
        let next = (draw.geometry_version, draw.look_version);
        match upload_plan(self.analysis_uploaded, next) {
            Upload::Nothing => {}
            Upload::VerticesOnly => match &self.analysis {
                // Nur ein Teil hochgeladen (P3-6): dessen Eckpunkte sind der Anfang des Puffers.
                Some(a)
                    if draw.data.bodies.starts_with(&a.bodies)
                        && a.vertex_count <= draw.data.vertices.len() =>
                {
                    queue.write_buffer(
                        &a.vertex_buffer,
                        0,
                        bytemuck::cast_slice(&draw.data.vertices[..a.vertex_count]),
                    )
                }
                // Andere Körper (sollte bei reinem Aussehen nicht vorkommen): alles neu.
                Some(_) => {
                    self.upload_analysis(device, queue, draw);
                }
                // Nicht hochgeladen (leer oder zu groß): bleibt so bis zur nächsten Geometrie.
                None => {}
            },
            Upload::All => {
                self.upload_analysis(device, queue, draw);
            }
        }
        self.analysis_uploaded = Some(next);
        // Andere Kartentextur (angelegt oder freigegeben): Bind-Gruppen der Fenster neu.
        if view_changed {
            self.invalidate_analysis_binds();
        }
        access_commands
    }

    /// Legt die Kartentextur an, rendert die Karten oder gibt die Textur frei
    /// ([`access_step_within`]). Liefert, ob sich die gebundene Textur geändert hat, und den
    /// Tiefendurchgang (vor dem Hauptdurchgang abzuschicken).
    fn update_access(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        maps: Option<&AccessMaps>,
    ) -> (bool, Option<wgpu::CommandBuffer>) {
        let have_layers = self.access_maps.as_ref().map(|t| t.layers);
        if access_bookkeeping_idle(maps, have_layers) {
            // Nichts zu zeichnen und keine Textur (Zweig ohne Karten): frisch beginnen.
            self.reset_access_bookkeeping();
        }
        let attempt =
            maps.map(|m| access_attempt(self.access_failed.as_ref(), m.key, Instant::now()));
        if attempt == Some(AccessAttempt::Skip) {
            return (false, None);
        }
        let mut step = access_step_within(
            have_layers,
            self.access_key,
            maps,
            self.access_layer_limit as u32,
        );
        if attempt == Some(AccessAttempt::Retry) {
            // Der eine neue Versuch: auf dem normalen Weg mit neuer Textur.
            step = AccessStep::Render { create: true };
        }
        match (step, maps) {
            (AccessStep::Nothing, _) | (AccessStep::Render { .. }, None) => (false, None),
            // Ohne Tiefendurchgang (Gruppe Zugänglichkeit noch im Bau) keine Textur anlegen;
            // ein späteres Bild rendert die Karten, sobald er da ist.
            (AccessStep::Render { .. }, Some(_))
                if self.analysis_pipelines.access_pass.is_none() =>
            {
                (false, None)
            }
            (AccessStep::Release, _) => {
                self.drop_access_texture(queue);
                // Ohne Karten darf der nächste Versuch wieder alle Ebenen anlegen.
                self.reset_access_bookkeeping();
                (true, None)
            }
            (AccessStep::Render { create }, Some(maps)) => {
                let target = match self.access_maps.take() {
                    Some(t) if !create => t,
                    old => {
                        let wanted = access_texture_layers(maps.layers.len())
                            .min(self.access_layer_limit.max(2) as u32);
                        let size = access_map_size(&device.limits());
                        // Die alte Textur ist vor dem Versuch frei, im selben Bild (P3-18).
                        let created = replace_access_texture(
                            old.map(|t| (t.texture, t.size, t.layers)),
                            |old| {
                                drop(old);
                                self.drop_access_texture(queue);
                                self.invalidate_analysis_binds();
                            },
                            || {
                                // Erst alle Ebenen, sonst die frühere Grenze (P3-17).
                                access_layer_attempts(wanted)
                                    .into_iter()
                                    .find_map(|layers| {
                                        create_access_texture_checked(device, size, layers)
                                            .map(|(texture, size)| (texture, size, layers))
                                    })
                            },
                        );
                        let Some((texture, size, layers)) = created else {
                            // Kein Speicher für die Karten: grau zeichnen; ein neuer Versuch
                            // nach ACCESS_RETRY_AFTER, nach dessen Scheitern „Erneut versuchen“.
                            crate::protokoll::warn(
                                "accessibility maps: out of GPU memory, analysis stays grey",
                            );
                            self.access_failed = Some(access_failure_after(
                                attempt.unwrap_or(AccessAttempt::Try),
                                maps.key,
                                Instant::now(),
                            ));
                            self.drop_access_texture(queue);
                            return (true, None);
                        };
                        if layers < wanted {
                            crate::protokoll::warn(&format!(
                                "accessibility maps: only {layers} of {wanted} layers fit in GPU memory"
                            ));
                            self.access_layer_limit = layers as usize;
                        }
                        let view = access_texture_view(&texture);
                        AccessTexture {
                            texture,
                            view,
                            size,
                            layers,
                        }
                    }
                };
                // Oben geprüft; ohne Tiefendurchgang keine Karten.
                let Some(access_pass) = &self.analysis_pipelines.access_pass else {
                    return (false, None);
                };
                let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("planora-access-depth"),
                });
                let uniform =
                    access_pass.encode(device, &mut encoder, maps, target.size, &target.texture);
                queue.write_buffer(&self.access_uniform, 0, bytemuck::bytes_of(&uniform));
                self.access_maps = Some(target);
                self.access_key = Some(maps.key);
                self.access_failed = None;
                (create, Some(encoder.finish()))
            }
        }
    }

    /// Wirft die Bind-Gruppen der Analyse aller Fenster weg: Analysepuffer oder Kartentextur
    /// haben sich geändert, und eine alte Gruppe hielte eine freigegebene Textur am Leben. Jedes
    /// Fenster baut seine Gruppe im nächsten `prepare` neu ([`GpuScene::analysis_bind_group`]).
    fn invalidate_analysis_binds(&mut self) {
        for pane in self.panes.iter_mut().flatten() {
            pane.analysis_bind_group = None;
        }
    }

    /// Bind-Gruppe 1 der hochgeladenen Analyse mit den Parametern `params` eines Fensters, den
    /// Speicherpuffern (leer ohne `exact`) und den aktuellen Tiefenkarten (sonst dem
    /// Platzhalter); `None` ohne hochgeladene Analyse.
    fn analysis_bind_group(
        &self,
        device: &wgpu::Device,
        params: &wgpu::Buffer,
    ) -> Option<wgpu::BindGroup> {
        let a = self.analysis.as_ref()?;
        let (storages, vertex_evals) = (&a.storage_buffers, a.vertex_evals.as_ref());
        let access_view = self
            .access_maps
            .as_ref()
            .map_or(&self.access_dummy, |t| &t.view);
        let mut entries = vec![wgpu::BindGroupEntry {
            binding: 0,
            resource: params.as_entire_binding(),
        }];
        entries.extend(
            (1u32..)
                .zip(storages)
                .map(|(binding, buffer)| wgpu::BindGroupEntry {
                    binding,
                    resource: buffer.as_entire_binding(),
                }),
        );
        entries.push(wgpu::BindGroupEntry {
            binding: 4,
            resource: wgpu::BindingResource::TextureView(access_view),
        });
        entries.push(wgpu::BindGroupEntry {
            binding: 5,
            resource: self.access_uniform.as_entire_binding(),
        });
        // Ohne `exact`: Eckenwerte, sonst der Platzhalter.
        if let Some(view) = vertex_evals.or(self.vertex_eval_dummy.as_ref()) {
            entries.push(wgpu::BindGroupEntry {
                binding: 6,
                resource: wgpu::BindingResource::TextureView(view),
            });
        }
        Some(device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("planora-analysis"),
            layout: &self.analysis_layout,
            entries: &entries,
        }))
    }

    /// Lädt die Analyse hoch, soweit sie passt (TP 10 Paket 3, P3-6, [`plan_upload`]): die
    /// Körper in der Reihenfolge des Baus, bis ein Puffer die Grenzen des Geräts überschritte.
    /// Die übrigen erscheinen normal, mit Warnung im Protokoll (einmal je `geometry_version`).
    /// Die App plant mit denselben Grenzen ([`AnalysisLimits::for_device`]) schon beim Bau;
    /// hier ist es die Sicherung. Liefert, was hochkam.
    fn upload_analysis(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        draw: &AnalysisDraw,
    ) -> UploadReport {
        let limits = AnalysisLimits {
            vertex_evals: !self.exact,
            ..AnalysisLimits::for_device(&device.limits())
        };
        let report = plan_upload(&draw.data, &limits);
        let cut;
        let data = if report.too_large.is_empty() {
            &*draw.data
        } else {
            report_too_large(&mut self.too_large_reported, draw.geometry_version);
            let mut part = (*draw.data).clone();
            part.keep_bodies(report.uploaded.len());
            cut = part;
            &cut
        };
        self.analysis = self.create_analysis(device, queue, data, draw.geometry_version);
        self.invalidate_analysis_binds();
        report
    }

    /// Legt die Puffer für `data` an (alles passt, [`plan_upload`]); `None`, wenn nichts zu
    /// zeichnen ist.
    fn create_analysis(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        data: &AnalysisData,
        geometry_version: u64,
    ) -> Option<AnalysisGpu> {
        if data.indices.is_empty() || data.vertices.is_empty() {
            return None;
        }
        let limits = device.limits();
        // Leere Speicherpuffer dürfen nicht gebunden werden: 16 Byte Platzhalter.
        let storage = |bytes: &[u8]| -> Vec<u8> {
            if bytes.is_empty() {
                vec![0; 16]
            } else {
                bytes.to_vec()
            }
        };
        let vertices: &[u8] = bytemuck::cast_slice(&data.vertices);
        let indices: &[u8] = bytemuck::cast_slice(&data.indices);
        let storages = if self.exact {
            vec![
                storage(bytemuck::cast_slice(&data.faces)),
                storage(bytemuck::cast_slice(&data.controls)),
                storage(bytemuck::cast_slice(&data.knots)),
            ]
        } else {
            Vec::new()
        };
        let storage_lens: Vec<usize> = storages.iter().map(Vec::len).collect();
        let fits = analysis_fits(
            vertices.len(),
            indices.len(),
            &storage_lens,
            limits.max_buffer_size,
            limits.max_storage_buffer_binding_size,
        );
        let index_count = u32::try_from(data.indices.len());
        let (true, Ok(_)) = (fits, index_count) else {
            report_too_large(&mut self.too_large_reported, geometry_version);
            return None;
        };
        let vertex_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("planora-analysis-vertices"),
            contents: vertices,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        });
        let index_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("planora-analysis-indices"),
            contents: indices,
            usage: wgpu::BufferUsages::INDEX,
        });
        let storage_buffers: Vec<wgpu::Buffer> = storages
            .iter()
            .map(|bytes| {
                device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("planora-analysis-storage"),
                    contents: bytes,
                    usage: wgpu::BufferUsages::STORAGE,
                })
            })
            .collect();
        // Rückfall ohne Speicherpuffer: exakte Eckenwerte als Textur (sonst kein Speicher dafür).
        let vertex_evals = if self.exact {
            None
        } else {
            vertex_eval_texture(
                device,
                queue,
                data,
                &mut self.vertex_evals_reported,
                geometry_version,
            )
        };
        Some(AnalysisGpu {
            vertex_buffer,
            vertex_count: data.vertices.len(),
            index_buffer,
            storage_buffers,
            vertex_evals,
            bodies: data.bodies.clone(),
            body_draws: analysis_body_draws(data),
        })
    }

    fn upload(&mut self, device: &wgpu::Device, scene: &SceneData) {
        let max_buffer_size = device.limits().max_buffer_size;
        let mut too_large: Vec<&str> = Vec::new();
        let mut buffer = |label: &'static str, bytes: &[u8], usage| {
            if bytes.is_empty() {
                return None;
            }
            if !buffer_fits(bytes.len(), max_buffer_size) {
                too_large.push(label);
                return None;
            }
            Some(
                device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some(label),
                    contents: bytes,
                    usage,
                }),
            )
        };
        let face_vertex_buffer = buffer(
            "planora-face-vertices",
            bytemuck::cast_slice(&scene.face_vertices),
            wgpu::BufferUsages::VERTEX,
        );
        let face_index_buffer = buffer(
            "planora-face-indices",
            bytemuck::cast_slice(&scene.face_indices),
            wgpu::BufferUsages::INDEX,
        );
        let line_vertex_buffer = buffer(
            "planora-line-vertices",
            bytemuck::cast_slice(&scene.line_vertices),
            wgpu::BufferUsages::VERTEX,
        );

        // Ohne passende Puffer bzw. bei nicht darstellbarer Anzahl wird der Teil nicht gezeichnet.
        match (
            face_vertex_buffer,
            face_index_buffer,
            u32::try_from(scene.face_indices.len()),
        ) {
            (Some(vb), Some(ib), Ok(_)) => {
                self.face_vertex_buffer = Some(vb);
                self.face_index_buffer = Some(ib);
                self.bodies = scene.bodies.clone();
            }
            _ => {
                self.face_vertex_buffer = None;
                self.face_index_buffer = None;
                self.bodies.clear();
            }
        }
        match (line_vertex_buffer, u32::try_from(scene.line_vertices.len())) {
            (Some(lvb), Ok(_)) => {
                self.line_vertex_buffer = Some(lvb);
                self.line_ranges.clone_from(&scene.line_ranges);
                // Verdeckte Kanten erst, wenn ein Stil sie zeigt ([`GpuScene::ensure_hidden_lines`]).
                self.hidden_line_buffer = None;
            }
            _ => {
                self.line_vertex_buffer = None;
                self.line_ranges.clear();
                self.hidden_line_buffer = None;
            }
        }
        if !too_large.is_empty() {
            eprintln!(
                "Warning: scene too large for the graphics card (max. {max_buffer_size} bytes per buffer), not drawn: {}",
                too_large.join(", ")
            );
        }
    }

    /// Schreibt alles für dieses Bild; liefert den Tiefendurchgang der Zugänglichkeit, falls
    /// nötig (vor dem Hauptdurchgang abzuschicken).
    fn update(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        cb: &ViewportCallback,
    ) -> Option<wgpu::CommandBuffer> {
        // Gemeinsamer Teil: Szene, Pipelines, Analysepuffer und Leinwände. Die Szene kommt je
        // `scene_version` einmal hoch, gleich welches Fenster zuerst vorbereitet wird.
        if self.uploaded_version != Some(cb.scene_version) {
            self.upload(device, &cb.scene);
            self.uploaded_version = Some(cb.scene_version);
            self.scene_uploads += 1;
        }
        if cb.section.is_some() || cb.slice.is_some() {
            self.ensure_caps(device);
        }
        if style_needs_pipelines(cb.style) {
            self.ensure_style(device);
        }
        // Noch in `prepare`, also vor dem Zeichnen: kein Bild ohne verdeckte Kanten nach dem
        // Umschalten.
        if cb.style.hidden_edges() == HiddenEdges::Dashed {
            self.ensure_hidden_lines(device, &cb.scene, cb.scene_version);
        }
        // Die Analyse-Pipelines kommen je Gruppe aus dem Hintergrund ([`GpuScene::install`]);
        // der Faden baut die gewünschten Arten zuerst. Bis eine Gruppe da ist, zeichnet das Bild
        // ihre Körper normal und die App zeigt einen Hinweis. Nie warten. Ist der Bau
        // gescheitert, bleibt es dabei und der Hinweis lautet „nicht verfügbar“.
        self.poll_analysis();
        let wanted = cb.analysis.as_ref().map(wanted_kinds).unwrap_or_default();
        self.prefer_analysis_kinds(&wanted);
        let wanted = kinds_mask(&wanted);
        let have = self.analysis_pipelines.mask();
        let draw = if wanted & have != 0 {
            cb.analysis.as_ref()
        } else {
            None
        };
        // „Nicht verfügbar“ nur, wenn eine gewünschte Art zu einer gescheiterten Gruppe gehört;
        // die übrigen Gruppen bleiben nutzbar. Gescheiterte Gruppen zählen als erledigt.
        let settled = || {
            ANALYSIS_GROUPS_READY.load(Ordering::SeqCst)
                | ANALYSIS_GROUPS_FAILED.load(Ordering::SeqCst)
        };
        let failed = wanted & ANALYSIS_GROUPS_FAILED.load(Ordering::SeqCst) != 0;
        ANALYSIS_FAILED.store(failed, Ordering::SeqCst);
        let waiting = analysis_waiting(
            cb.analysis.is_some(),
            wanted & !have == 0,
            wanted & !settled() == 0,
            failed,
        );
        ANALYSIS_WAITING.store(waiting, Ordering::SeqCst);
        // Wurde der Faden zwischen Lesen und Merken fertig, hat er „wartet“ schon zurückgenommen
        // und dieses Bild hätte es wieder gesetzt: noch einmal prüfen.
        if waiting && wanted & !settled() == 0 {
            ANALYSIS_WAITING.store(false, Ordering::SeqCst);
        }
        let access_commands = self.update_analysis(device, queue, draw);
        self.canvases
            .update(device, queue, &cb.canvases, &cb.canvas_textures);
        // Fensterteil: eigene Puffer, beim ersten Bild des Fensters angelegt.
        let index = pane_index(cb.pane);
        let mut pane = self.panes[index]
            .take()
            .unwrap_or_else(|| PaneGpu::new(device, &self.viewport_layout, &self.world_stroke));
        self.update_pane(&mut pane, device, queue, cb, draw);
        self.panes[index] = Some(pane);
        access_commands
    }

    /// Schreibt die Puffer des Fensters `pane` für dieses Bild: Kamera-Uniform, Stil,
    /// Analyse-Parameter samt Bind-Gruppe, Querschnitt, Raster, Striche und Überlagerung.
    fn update_pane(
        &mut self,
        pane: &mut PaneGpu,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        cb: &ViewportCallback,
        draw: Option<&AnalysisDraw>,
    ) {
        let uniforms = Uniforms {
            view_proj: cb.view_proj,
            light_dir: [cb.light_dir[0], cb.light_dir[1], cb.light_dir[2], 0.0],
            slice: cb.slice.map_or([0.0; 4], |s| s.plane),
            eye: [cb.eye[0], cb.eye[1], cb.eye[2], 1.0],
            slice_on: if cb.slice.is_some() { 1.0 } else { 0.0 },
            _pad: [0.0; 3],
            section: cb.section.map_or([0.0; 4], |s| s.plane),
            section_on: if cb.section.is_some() { 1.0 } else { 0.0 },
            _pad2: [0.0; 3],
            viewport_px: [cb.viewport_px[0], cb.viewport_px[1], 0.0, 0.0],
            edge_base: cb.scene.edge_base,
            edge_wire: if cb.style.faces_colored() {
                cb.scene.edge_base
            } else {
                cb.scene.edge_wire
            },
            moved: cb
                .moved
                .as_ref()
                .map_or(glam::Mat4::IDENTITY, |m| m.matrix)
                .to_cols_array_2d(),
        };
        queue.write_buffer(&pane.uniform_buffer, 0, bytemuck::bytes_of(&uniforms));
        pane.style = cb.style;
        pane.moved.clone_from(&cb.moved);
        if let Some(draw) = draw {
            let mut params = [AnalysisParams::zeroed(); MAX_ANALYSIS_SLOTS];
            for (slot, p) in params.iter_mut().zip(&draw.params) {
                *slot = *p;
            }
            queue.write_buffer(&pane.analysis_params, 0, bytemuck::cast_slice(&params));
        }
        if pane.analysis_bind_group.is_none() {
            pane.analysis_bind_group = self.analysis_bind_group(device, &pane.analysis_params);
        }
        self.plan_analysis(
            draw.map_or(&[], |d| d.params.as_slice()),
            &mut pane.analysis_plan,
            &mut pane.analysis_painted,
        );
        pane.upload_caps(
            device,
            queue,
            [
                (cb.section.as_ref(), CapCut::Section),
                (cb.slice.as_ref(), CapCut::Slice),
            ],
            &self.bodies,
            self.face_index_buffer.is_some(),
        );
        pane.upload_grid(device, queue, &cb.grid);
        pane.upload_strokes(device, queue, &cb.strokes, &mut self.stroke_limit_warned);
        pane.world_stroke
            .update(device, queue, cb.world_strokes.as_ref());
        pane.overlay_triangles
            .upload(device, queue, &cb.overlay.triangles, 3);
        pane.overlay_lines
            .upload(device, queue, &cb.overlay.lines, 2);
        // Umrisslinien folgen dem Auge: neu nur, wenn sich Szene oder Auge geändert haben.
        if !cb.style.faces_colored() {
            let key = Some((cb.scene_version, cb.eye.map(f32::to_bits), cb.moved.clone()));
            if pane.silhouettes_for != key {
                if self.contour_version != Some(cb.scene_version) {
                    let geometry = crate::silhouette::geometry_key(&cb.scene);
                    if self.contour_edges.as_ref().is_none_or(|c| c.0 != geometry) {
                        let edges = crate::silhouette::contour_edges(&cb.scene);
                        self.contour_edges = Some((geometry, edges));
                    }
                    self.contour_version = Some(cb.scene_version);
                }
                let edges = self.contour_edges.as_ref().map_or(&[][..], |c| &c.1);
                let lines = crate::silhouette::placed_silhouette_lines(
                    &cb.scene,
                    edges,
                    cb.eye.into(),
                    cb.moved.as_ref(),
                );
                pane.silhouettes.upload(device, queue, &lines, 2);
                pane.silhouettes_for = key;
            }
        }
    }

    /// Wie oft die Szene hochgeladen wurde (für Tests): einmal je `scene_version`, gleich wie
    /// viele Fenster sie zeichnen.
    #[doc(hidden)]
    pub fn upload_count(&self) -> u32 {
        self.scene_uploads
    }

    /// Wie oft der Instanzpuffer der Weltstriche beschrieben wurde (für Tests).
    #[doc(hidden)]
    pub fn world_stroke_uploads(&self) -> u32 {
        self.panes
            .iter()
            .flatten()
            .map(|p| p.world_stroke.uploads)
            .sum()
    }

    /// Ist gerade eine Analyse hochgeladen (für Tests)?
    pub fn has_analysis(&self) -> bool {
        self.analysis.is_some()
    }

    /// Nur für Tests: Ist mindestens eine Gruppe der Analyse-Pipelines schon übernommen?
    #[doc(hidden)]
    pub fn has_analysis_pipeline(&self) -> bool {
        self.analysis_pipelines.mask() != 0
    }

    /// Nur für Tests: Sind die Querschnitts-Pipelines schon gebaut?
    #[doc(hidden)]
    pub fn has_cap_pipelines(&self) -> bool {
        self.cap_pipelines.is_some()
    }

    /// Nur für Tests: Die späten Pipelines (Querschnitt, Darstellungsstile) lassen sich nicht mehr
    /// bauen (ein Tiefenformat als Farbziel weist wgpu ab).
    #[doc(hidden)]
    pub fn break_late_pipelines_for_tests(&mut self) {
        self.lazy_source.target_format = DEPTH_FORMAT;
    }

    /// Baut die Querschnitts-Pipelines beim ersten Bild mit Schnitt (billig, im Bild). Ein
    /// Schnitt wartet nie auf die Analyse-Pipeline. Scheitert der Bau, steht es einmal im Protokoll
    /// und Schnitte bleiben ohne Deckfläche.
    #[doc(hidden)]
    pub fn ensure_caps(&mut self, device: &wgpu::Device) {
        if self.cap_pipelines.is_some() || self.caps_failed {
            return;
        }
        let cache = self.pipeline_cache.as_ref().map(|c| &c.cache);
        match guarded_build(device, || self.lazy_source.build_caps(device, cache)) {
            Ok(built) => self.cap_pipelines = Some(built),
            Err(e) => {
                crate::protokoll::warn(&format!("section cap pipelines failed: {e}"));
                self.caps_failed = true;
                return;
            }
        }
        self.save_pipeline_cache();
    }

    /// Baut die Pipelines der Darstellungsstile, falls noch nicht da ([`StylePipelines`]). Scheitert
    /// der Bau, gilt die Vorgabe.
    pub fn ensure_style(&mut self, device: &wgpu::Device) {
        if self.style_pipelines.is_some() || self.style_failed {
            return;
        }
        let cache = self.pipeline_cache.as_ref().map(|c| &c.cache);
        match guarded_build(device, || self.lazy_source.build_style(device, cache)) {
            Ok(built) => self.style_pipelines = Some(built),
            Err(e) => {
                crate::protokoll::warn(&format!("visual style pipelines failed: {e}"));
                self.style_failed = true;
                return;
            }
        }
        self.save_pipeline_cache();
    }

    /// Legt den Puffer der verdeckten Kanten zur hochgeladenen Szene an, falls noch nicht da
    /// (nur in Stilen mit gestrichelten verdeckten Kanten; die Vorgabe braucht ihn nicht).
    /// Passen sie nicht in einen Puffer, gilt das für die ganze Szenen-Version `version`.
    fn ensure_hidden_lines(&mut self, device: &wgpu::Device, scene: &SceneData, version: u64) {
        if self.hidden_line_buffer.is_some() || self.line_vertex_buffer.is_none() {
            return;
        }
        let Some(bytes) = hidden_line_bytes(
            &scene.line_vertices,
            version,
            device.limits().max_buffer_size,
            &mut self.hidden_lines_too_large,
        ) else {
            return;
        };
        self.hidden_line_buffer = Some(device.create_buffer_init(
            &wgpu::util::BufferInitDescriptor {
                label: Some("planora-hidden-line-vertices"),
                contents: &bytes,
                usage: wgpu::BufferUsages::VERTEX,
            },
        ));
    }

    /// Schreibt den Pipeline-Cache nach einem späten Bau auf die Platte.
    fn save_pipeline_cache(&self) {
        // Die Datei schreibt ein kurzer Faden, nie das Bild.
        if let Some(file) = self.pipeline_cache.clone() {
            let spawned = std::thread::Builder::new()
                .name("planora-pipeline-cache".into())
                .spawn(move || file.save());
            if let Err(e) = spawned {
                crate::protokoll::warn(&format!("pipeline cache: thread not started: {e}"));
            }
        }
    }

    /// Übernimmt die Gruppen der Analyse-Pipelines, die der Hintergrund-Faden schon abgegeben
    /// hat.
    fn poll_analysis(&mut self) {
        if self.analysis_pipelines.mask() != all_groups_mask() {
            let mut slot = self.analysis_slot.lock().unwrap_or_else(|e| e.into_inner());
            self.analysis_pipelines.take_from(&mut slot);
        }
    }

    /// Merkt die Analysearten (Modusstufen wie `p.mode.x`), die gerade gezeichnet werden
    /// sollen: der Hintergrund-Faden baut ihre Gruppen vor den übrigen
    /// ([`next_analysis_group`]). Das Bild ruft das in jedem `update`; leer = keine Vorliebe.
    pub fn prefer_analysis_kinds(&self, kinds: &[u32]) {
        let mut preferred = self
            .analysis_preferred
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if preferred.as_slice() != kinds {
            preferred.clear();
            preferred.extend_from_slice(kinds);
        }
    }

    /// Plant die Analyse dieses Bildes: je hochgeladenem Körper die Gruppe aus dem Modus seines
    /// Platzes (`params`); nur Gruppen mit Pipeline zeichnet die Analyse, die übrigen Körper
    /// bleiben dem normalen Flächenweg.
    fn plan_analysis(
        &self,
        params: &[AnalysisParams],
        plan: &mut Vec<(AnalysisGroup, Range<u32>)>,
        painted: &mut Vec<usize>,
    ) {
        plan.clear();
        painted.clear();
        let Some(a) = &self.analysis else {
            return;
        };
        for body in &a.body_draws {
            let mode = params.get(body.slot as usize).map_or(0.0, |p| p.mode[0]);
            let group = AnalysisGroup::of_mode(mode);
            if self.analysis_pipelines.groups[group.index()].is_none() {
                continue;
            }
            painted.extend_from_slice(&a.bodies[body.bodies.clone()]);
            if body.indices.is_empty() {
                continue;
            }
            match plan.last_mut() {
                Some((g, range)) if *g == group && range.end == body.indices.start => {
                    range.end = body.indices.end;
                }
                _ => plan.push((group, body.indices.clone())),
            }
        }
    }

    /// Startet den Bau der Analyse-Pipelines in einem Hintergrund-Faden (einmal): die Gruppen
    /// nacheinander, zuerst die der gewünschten Arten ([`GpuScene::prefer_analysis_kinds`]),
    /// dann Zebra, Zugänglichkeit (mit Tiefendurchgang), Entformschräge, Krümmung. `on_ready`
    /// läuft nach jeder Gruppe im Faden und fordert das Neuzeichnen an, auch wenn der Bau
    /// scheitert. Der Cache wird nach jeder Gruppe ebenfalls dort geschrieben, nie im Bild.
    pub fn spawn_analysis_build(&mut self, device: &wgpu::Device, on_ready: OnReady) {
        self.spawn_inner(device, None, on_ready);
    }

    /// Wie [`GpuScene::spawn_analysis_build`], aber der Faden beginnt erst, wenn `gate` etwas
    /// empfängt (Tests).
    #[doc(hidden)]
    pub fn spawn_analysis_build_gated(
        &mut self,
        device: &wgpu::Device,
        gate: std::sync::mpsc::Receiver<()>,
        on_ready: OnReady,
    ) {
        self.spawn_inner(device, Some(gate), on_ready);
    }

    /// Nur Tests: lässt den folgenden Hintergrund-Bau absichtlich scheitern.
    #[doc(hidden)]
    pub fn inject_analysis_fault(&mut self, _device: &wgpu::Device, fault: AnalysisBuildFault) {
        match fault {
            AnalysisBuildFault::InvalidShader => {
                // Gültiges WGSL, aber ohne `vs_analysis`/`fs_analysis` (für jede Gruppe).
                self.lazy_source.analysis_source_for_tests =
                    Some("@compute @workgroup_size(1) fn unused() {}".into());
            }
            AnalysisBuildFault::Panic => self.analysis_panic_for_tests = true,
            AnalysisBuildFault::PanicInGroup(group) => {
                self.analysis_panic_group_for_tests = Some(group);
            }
        }
    }

    /// Nur Tests: der folgende Hintergrund-Bau bleibt in [`build_analysis_guarded`] stehen
    /// (dann gilt [`analysis_build_running`]), bis `hold` etwas empfängt.
    #[doc(hidden)]
    pub fn hold_analysis_build_for_tests(&mut self, hold: std::sync::mpsc::Receiver<()>) {
        self.analysis_hold_for_tests = Some(Mutex::new(hold));
    }

    fn spawn_inner(
        &mut self,
        device: &wgpu::Device,
        gate: Option<std::sync::mpsc::Receiver<()>>,
        on_ready: OnReady,
    ) {
        if self.analysis_build_started {
            return;
        }
        ANALYSIS_FAILED.store(false, Ordering::SeqCst);
        ANALYSIS_GROUPS_FAILED.store(0, Ordering::SeqCst);
        ANALYSIS_GROUPS_READY.store(0, Ordering::SeqCst);
        let (source, device) = (self.lazy_source.clone(), device.clone());
        let file = self.pipeline_cache.clone();
        let slot = Arc::clone(&self.analysis_slot);
        let preferred = Arc::clone(&self.analysis_preferred);
        let panic_for_tests = self.analysis_panic_for_tests;
        let panic_group_for_tests = self.analysis_panic_group_for_tests;
        let mut hold_for_tests = self
            .analysis_hold_for_tests
            .take()
            .map(|m| m.into_inner().unwrap_or_else(|e| e.into_inner()));
        let ready = Arc::clone(&on_ready);
        // Der Faden wird nie abgewartet: beim Beenden mitten im Bau endet der Prozess sofort
        // (`prepare_exit` → `ExitMode::Hard`), sonst baut und speichert er nach dem Abbruch-Flag
        // nichts mehr. Er baut die Gruppen nacheinander, je Gruppe: in den Slot, Cache
        // speichern, `on_ready`. `ANALYSIS_RUNNING` gilt über die ganze Folge.
        let spawned = std::thread::Builder::new()
            .name("planora-analysis-pipelines".into())
            .spawn(move || {
                if let Some(gate) = gate {
                    let _ = gate.recv();
                }
                // Erst „baut“ melden, dann nach dem Ende fragen (Gegenstück in `prepare_exit`).
                ANALYSIS_RUNNING.store(true, Ordering::SeqCst);
                if analysis_exit_requested() {
                    ANALYSIS_RUNNING.store(false, Ordering::SeqCst);
                    // Kein `ANALYSIS_GROUPS_READY`, und `ANALYSIS_WAITING` bleibt, wie es ist
                    // (Review M2-3): das Programm endet gerade, es kommt kein Bild mehr, das den
                    // Hinweis zeigen könnte. `ready` nur, damit Wartende nicht hängen.
                    ready();
                    return;
                }
                loop {
                    if analysis_exit_requested() {
                        break;
                    }
                    // Gescheiterte Gruppen zählen als erledigt: kein zweiter Versuch.
                    let built_mask = ANALYSIS_GROUPS_READY.load(Ordering::SeqCst)
                        | ANALYSIS_GROUPS_FAILED.load(Ordering::SeqCst);
                    let built = AnalysisGroup::ALL.map(|g| built_mask & group_bit(g) != 0);
                    let wanted = preferred.lock().unwrap_or_else(|e| e.into_inner()).clone();
                    let Some(group) = next_analysis_group(&wanted, &built) else {
                        break;
                    };
                    let result = build_analysis_guarded(
                        &source,
                        &device,
                        group,
                        file.as_ref(),
                        panic_for_tests || panic_group_for_tests == Some(group),
                        hold_for_tests.take().as_ref(),
                    );
                    let wanted = kinds_mask(&preferred.lock().unwrap_or_else(|e| e.into_inner()));
                    let built_ok = match result {
                        Ok(built) => {
                            slot.lock()
                                .unwrap_or_else(|e| e.into_inner())
                                .put(group, built);
                            let done = ANALYSIS_GROUPS_READY
                                .fetch_or(group_bit(group), Ordering::SeqCst)
                                | group_bit(group);
                            // Das nächste Bild übernimmt sie; ist damit keine gewünschte Gruppe
                            // mehr offen, keinen Hinweis mehr (sonst bliebe er etwa im
                            // Zeichnungs-Tab stehen, wo kein Bild der Modellansicht ihn
                            // zurücknimmt).
                            let failed = ANALYSIS_GROUPS_FAILED.load(Ordering::SeqCst);
                            if wanted & !(done | failed) == 0 {
                                ANALYSIS_WAITING.store(false, Ordering::SeqCst);
                            }
                            true
                        }
                        Err(reason) => {
                            // Nur diese Gruppe ist auf dieser Grafikkarte nicht verfügbar (kein
                            // zweiter Versuch); die übrigen werden weiter gebaut.
                            mark_groups_failed(
                                group_bit(group),
                                wanted,
                                &format!("{} group: {reason}", group.name()),
                            );
                            false
                        }
                    };
                    if analysis_exit_requested() {
                        // Nach `prepare_exit` nicht mehr speichern (die Sperre hält es ohnehin)
                        // und keine weitere Gruppe bauen.
                        break;
                    }
                    if built_ok && let Some(file) = file.as_ref() {
                        file.save();
                    }
                    let settled = ANALYSIS_GROUPS_READY.load(Ordering::SeqCst)
                        | ANALYSIS_GROUPS_FAILED.load(Ordering::SeqCst);
                    if settled == all_groups_mask() {
                        break;
                    }
                    ready();
                }
                ANALYSIS_RUNNING.store(false, Ordering::SeqCst);
                ready();
            });
        match spawned {
            Ok(_) => self.analysis_build_started = true,
            Err(e) => {
                // Ohne Faden gibt es keine Analyse; nicht bei jedem Bild neu versuchen.
                self.analysis_build_started = true;
                // Alle Gruppen gescheitert: jede gewünschte Art ist „nicht verfügbar“.
                mark_groups_failed(
                    all_groups_mask(),
                    all_groups_mask(),
                    &format!("thread not started: {e}"),
                );
                on_ready();
            }
        }
    }

    /// Zeichnet die Deckflächen von Querschnitt und Slice; `depth_only` nur in die Tiefe.
    fn paint_caps(&self, pane: &PaneGpu, render_pass: &mut wgpu::RenderPass<'_>, depth_only: bool) {
        if let (Some(vb), Some(ib)) = (&self.face_vertex_buffer, &self.face_index_buffer) {
            // Je Körper markieren, füllen, Stencil zurücksetzen ([`cap_steps`]).
            // Markieren nutzt die Flächenpuffer, also auch für analysierte Körper.
            if let (Some(cvb), Some(lazy), false) = (
                &pane.cap_vertex_buffer,
                &self.cap_pipelines,
                pane.caps.is_empty(),
            ) {
                render_pass.set_index_buffer(ib.slice(..), wgpu::IndexFormat::Uint32);
                render_pass.set_stencil_reference(0);
                for step in cap_steps(pane.caps.len()) {
                    let quad = |k: usize| {
                        let k = u32::try_from(k).unwrap_or(u32::MAX / 6) * 6;
                        k..k + 6
                    };
                    match step {
                        CapStep::Mark(k) => {
                            let (range, instance, cut) = pane.caps[k].clone();
                            render_pass.set_pipeline(match cut {
                                CapCut::Section => &lazy.cap_mark,
                                CapCut::Slice => &lazy.cap_mark_slice,
                            });
                            render_pass.set_vertex_buffer(0, vb.slice(..));
                            render_pass.draw_indexed(range, 0, instance..instance + 1);
                        }
                        CapStep::Fill(k) => {
                            render_pass.set_pipeline(if depth_only {
                                &lazy.cap_depth
                            } else {
                                &lazy.cap_fill
                            });
                            render_pass.set_vertex_buffer(0, cvb.slice(..));
                            render_pass.draw(quad(k), 0..1);
                        }
                        CapStep::Reset(k) => {
                            render_pass.set_pipeline(&lazy.cap_reset);
                            render_pass.set_vertex_buffer(0, cvb.slice(..));
                            render_pass.draw(quad(k), 0..1);
                        }
                    }
                }
            }
        }
    }

    /// Raster und Achsen des Fensters.
    fn paint_grid(&self, pane: &PaneGpu, render_pass: &mut wgpu::RenderPass<'_>) {
        if let (Some(gvb), true) = (&pane.grid_vertex_buffer, pane.grid_vertex_count > 0) {
            render_pass.set_pipeline(&self.grid_pipeline);
            render_pass.set_vertex_buffer(0, gvb.slice(..));
            render_pass.draw(0..pane.grid_vertex_count, 0..1);
        }
    }

    /// Zeichnet das Fenster `pane` mit seinen in `prepare` beschriebenen Puffern; ein Fenster
    /// ohne `prepare` zeichnet nichts.
    fn paint(&self, pane: usize, render_pass: &mut wgpu::RenderPass<'_>) {
        let Some(pane) = &self.panes[pane_index(pane)] else {
            return;
        };
        render_pass.set_bind_group(0, &pane.bind_group, &[]);
        // Darstellungsstil (Spec §5.6); fehlen seine Pipelines (Bau gescheitert), wie die
        // Vorgabe.
        let style = self.style_pipelines.as_ref();
        let style_kind = if style.is_none() && style_needs_pipelines(pane.style) {
            VisualStyle::default()
        } else {
            pane.style
        };
        // Drahtkörper: Flächen nur in die Tiefe, keine Analyse färbt sie.
        let face_pipeline = match style {
            Some(p) if !style_kind.faces_colored() => &p.face_depth,
            _ => &self.face_pipeline,
        };
        let analysis_on = style_kind.faces_colored();
        // Analysierte Körper zeichnet nur die Analyse, und nur wenn sie hochgeladen ist und die
        // Pipeline ihrer Gruppe da ist ([`GpuScene::plan_analysis`]).
        let analysis_bind = pane
            .analysis_bind_group
            .as_ref()
            .filter(|_| analysis_on && self.analysis.is_some());
        let analysed = analysed_for_paint(analysis_bind.is_some(), &pane.analysis_painted);
        // Drahtkörper: Querschnitt und Raster zuerst. Ohne Flächentiefe bleibt das Raster auch
        // hinter den Körpern sichtbar, nur der Querschnitt verdeckt es.
        let wire = !style_kind.faces_colored();
        if wire {
            self.paint_caps(pane, render_pass, false);
            self.paint_grid(pane, render_pass);
        }
        // Ganz durchgezogen (`Solid`) braucht auch keine Tiefe der Flächen.
        if let (Some(vb), Some(ib), true) = (
            &self.face_vertex_buffer,
            &self.face_index_buffer,
            style_kind.hidden_edges() != HiddenEdges::Solid,
        ) {
            render_pass.set_vertex_buffer(0, vb.slice(..));
            render_pass.set_index_buffer(ib.slice(..), wgpu::IndexFormat::Uint32);
            let skip = analysed.unwrap_or(&[]);
            let front = |b: &BodyRange| b.front && style_kind.faces_colored();
            let (ahead, others): (Vec<_>, Vec<_>) = self.bodies.iter().partition(|b| front(b));
            for (bodies, pipeline) in [(others, face_pipeline), (ahead, &self.front_pipeline)] {
                let draws = face_draws(&bodies, skip, pane.moved.as_ref());
                if draws.is_empty() {
                    continue;
                }
                render_pass.set_pipeline(pipeline);
                for (range, i) in draws {
                    render_pass.draw_indexed(range, 0, i..i + 1);
                }
            }
        }
        if let (Some(a), Some(bind_group)) = (&self.analysis, analysis_bind)
            && !pane.analysis_plan.is_empty()
        {
            render_pass.set_bind_group(1, bind_group, &[]);
            render_pass.set_vertex_buffer(0, a.vertex_buffer.slice(..));
            render_pass.set_index_buffer(a.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
            // Je Gruppe ihre Pipeline; Bereiche hintereinander liegender Körper derselben Gruppe
            // sind zusammengefasst.
            for (group, range) in &pane.analysis_plan {
                if let Some(pipeline) = &self.analysis_pipelines.groups[group.index()] {
                    render_pass.set_pipeline(pipeline);
                    render_pass.draw_indexed(range.clone(), 0, 0..1);
                }
            }
        }
        // Querschnitt.
        if !wire {
            self.paint_caps(pane, render_pass, false);
        }
        // Raster vor den Kanten, damit es sie nicht überdeckt.
        if !wire {
            self.paint_grid(pane, render_pass);
        }
        // Verdeckte Kanten gestrichelt vor den sichtbaren (`Greater`: nur hinter den Flächen).
        if let (Some(p), Some(hvb), HiddenEdges::Dashed) =
            (style, &self.hidden_line_buffer, style_kind.hidden_edges())
        {
            render_pass.set_pipeline(&p.hidden_line);
            render_pass.set_vertex_buffer(0, hvb.slice(..));
            for (range, i) in line_draws(&self.line_ranges, pane.moved.as_ref()) {
                render_pass.draw(range, i..i + 1);
            }
        }
        // Sichtbare Kanten; im Drahtkörper ohne Tiefenprüfung, dann sind auch die verdeckten
        // durchgezogen da.
        if let (Some(lvb), true) = (&self.line_vertex_buffer, style_kind.visible_edges()) {
            let pipeline = match style {
                Some(p) if style_kind.hidden_edges() == HiddenEdges::Solid => &p.line_always,
                _ => &self.line_pipeline,
            };
            render_pass.set_pipeline(pipeline);
            render_pass.set_vertex_buffer(0, lvb.slice(..));
            for (range, i) in line_draws(&self.line_ranges, pane.moved.as_ref()) {
                render_pass.draw(range, i..i + 1);
            }
            if wire {
                pane.silhouettes.draw(render_pass, pipeline);
            }
        }
        // Der Körper ist im Drahtkörper durchsichtig: Seine Tiefe gilt nur für die Kanten.
        if let (Some(p), true) = (
            style,
            wire && style_kind.hidden_edges() != HiddenEdges::Solid,
        ) {
            render_pass.set_pipeline(&p.depth_reset);
            render_pass.draw(0..3, 0..1);
            // Der Querschnitt deckt in allen Stilen: seine Tiefe wiederherstellen.
            self.paint_caps(pane, render_pass, true);
        }
        // Leinwände nach Flächen und Linien; die Skizzen zeichnet egui ohnehin darüber.
        self.canvases.paint(render_pass);
        // Weltstriche (Kämme, Hüllen, Isolinien) vor den CPU-Strichen, damit Skizzen und
        // Messlinien darüber liegen.
        self.world_stroke.paint(&pane.world_stroke, render_pass);
        // Skizzenlinien zuletzt: sie mischen sich über Flächen, Kanten und Leinwände.
        if let (Some(svb), true) = (&pane.stroke_vertex_buffer, pane.stroke_vertex_count > 0) {
            render_pass.set_pipeline(&self.stroke_pipeline);
            render_pass.set_vertex_buffer(0, svb.slice(..));
            render_pass.draw(0..pane.stroke_vertex_count, 0..1);
        }
        // Überlagerung ganz zuletzt: Dreiecke, dann Kanten in voller Farbe.
        pane.overlay_triangles
            .draw(render_pass, &self.overlay_triangle_pipeline);
        pane.overlay_lines
            .draw(render_pass, &self.overlay_line_pipeline);
    }
}

/// Je Bild neu beschriebener Eckpunktpuffer der Überlagerung; wächst bei Bedarf.
#[derive(Default)]
struct OverlayBuffer {
    buffer: Option<wgpu::Buffer>,
    capacity: u32,
    count: u32,
    limit_warned: bool,
}

impl OverlayBuffer {
    /// Schreibt `vertices`, auf ganze Primitive (`group` Eckpunkte) und die Gerätegrenze begrenzt.
    fn upload(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        vertices: &[LineVertex],
        group: u32,
    ) {
        self.count = 0;
        let vertex_bytes = std::mem::size_of::<LineVertex>() as u64;
        let max_count = u32::try_from(device.limits().max_buffer_size / vertex_bytes)
            .unwrap_or(u32::MAX)
            / group
            * group;
        let wanted = u32::try_from(vertices.len()).unwrap_or(u32::MAX);
        let count = wanted.min(max_count);
        if count < wanted && !self.limit_warned {
            self.limit_warned = true;
            eprintln!(
                "Warning: overlay too large for the graphics card, only the first {count} of {wanted} vertices are drawn"
            );
        }
        if count == 0 {
            return;
        }
        if self.buffer.is_none() || count > self.capacity {
            let capacity = count.next_power_of_two().max(1024).min(max_count);
            self.buffer = Some(device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("planora-overlay-vertices"),
                size: u64::from(capacity) * vertex_bytes,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }));
            self.capacity = capacity;
        }
        if let Some(buffer) = &self.buffer {
            queue.write_buffer(buffer, 0, bytemuck::cast_slice(&vertices[..count as usize]));
            self.count = count;
        }
    }

    /// Ohne Eckpunkte kein Zeichenaufruf.
    fn draw(&self, render_pass: &mut wgpu::RenderPass<'_>, pipeline: &wgpu::RenderPipeline) {
        if let (Some(buffer), true) = (&self.buffer, self.count > 0) {
            render_pass.set_pipeline(pipeline);
            render_pass.set_vertex_buffer(0, buffer.slice(..));
            render_pass.draw(0..self.count, 0..1);
        }
    }
}

/// Passen die Puffer einer Analyse (Eckpunkte, Indizes, Speicherpuffer, je in Byte) unter die
/// Grenzen des Geräts? Speicherpuffer müssen zusätzlich ganz bindbar sein.
pub fn analysis_fits(
    vertex_bytes: usize,
    index_bytes: usize,
    storage_bytes: &[usize],
    max_buffer_size: u64,
    max_storage_binding: u64,
) -> bool {
    buffer_fits(vertex_bytes, max_buffer_size)
        && buffer_fits(index_bytes, max_buffer_size)
        && storage_bytes
            .iter()
            .all(|&s| buffer_fits(s, max_buffer_size) && buffer_fits(s, max_storage_binding))
}

/// Zeile im Protokoll, wenn eine Analyse nicht auf die Grafikkarte passt.
pub const TOO_LARGE_WARNING: &str = "Surface analysis too large for the graphics card; the bodies that do not fit are drawn without analysis";

/// Meldet „Analyse zu groß“ ins Programmprotokoll ([`crate::protokoll`]), aber nur einmal je
/// `geometry_version` (nicht je Bild und nicht erneut beim Neuladen derselben Geometrie).
/// `reported` merkt die zuletzt gemeldete Version. Liefert, ob gemeldet wurde.
pub fn report_too_large(reported: &mut Option<u64>, geometry_version: u64) -> bool {
    if *reported == Some(geometry_version) {
        return false;
    }
    *reported = Some(geometry_version);
    eprintln!("Warning: {TOO_LARGE_WARNING}");
    crate::protokoll::warn(TOO_LARGE_WARNING);
    true
}

/// Meldung, wenn die verdeckten Kanten einer Szene nicht in einen Puffer der Grafikkarte passen.
pub const HIDDEN_LINES_TOO_LARGE: &str = "Hidden edges too large for the graphics card, not drawn";

/// Eckpunkte der verdeckten Kanten von `lines` als Bytes für den Puffer, wenn sie unter
/// `max_buffer_size` passen. Passen sie nicht, merkt `too_large` die Szenen-Version `version`
/// und meldet es einmal ins Programmprotokoll; für dieselbe Version wird danach weder gerechnet
/// noch gemeldet (sonst in jedem Bild und Fenster neu). Eine neue Version prüft erneut.
fn hidden_line_bytes(
    lines: &[LineVertex],
    version: u64,
    max_buffer_size: u64,
    too_large: &mut Option<u64>,
) -> Option<Vec<u8>> {
    if *too_large == Some(version) {
        return None;
    }
    let vertices = hidden_line_vertices(lines);
    let bytes: &[u8] = bytemuck::cast_slice(&vertices);
    if !buffer_fits(bytes.len(), max_buffer_size) {
        *too_large = Some(version);
        eprintln!("Warning: {HIDDEN_LINES_TOO_LARGE}");
        crate::protokoll::warn(HIDDEN_LINES_TOO_LARGE);
        return None;
    }
    Some(bytes.to_vec())
}

/// Passt ein Puffer mit `bytes` Byte unter die Obergrenze des Geräts?
fn buffer_fits(bytes: usize, max_buffer_size: u64) -> bool {
    u64::try_from(bytes).is_ok_and(|b| b <= max_buffer_size)
}

/// GPU-Seite der Weltstriche ([`crate::world_stroke`]), gemeinsam für alle Fenster: Pipeline und
/// Layout der Bind-Gruppe. Uniform und Instanzpuffer hat jedes Fenster ([`WorldStrokePane`]).
struct WorldStrokeGpu {
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
}

/// Weltstriche eines Fensters: Uniform (jedes Bild) und der Instanzpuffer, der nur bei neuer
/// `version` der Strecken neu geschrieben wird.
struct WorldStrokePane {
    uniform_buffer: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
    instance_buffer: Option<wgpu::Buffer>,
    /// Platz des Instanzpuffers in Strecken.
    capacity: u32,
    /// Zuletzt hochgeladene `version` (die Strecken im Puffer).
    version: Option<u64>,
    /// Zahl der Strecken im Puffer.
    count: u32,
    /// Wird in diesem Bild gezeichnet (es gab `world_strokes`)?
    active: bool,
    limit_warned: bool,
    /// Anzahl der Beschreibungen des Instanzpuffers (für Tests).
    uploads: u32,
}

impl WorldStrokeGpu {
    fn new(
        device: &wgpu::Device,
        target_format: wgpu::TextureFormat,
        multisample: wgpu::MultisampleState,
        cache: Option<&wgpu::PipelineCache>,
    ) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("planora-world-strokes"),
            source: wgpu::ShaderSource::Wgsl(include_str!("world_stroke.wgsl").into()),
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("planora-world-strokes"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("planora-world-strokes"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        // Tiefe und Mischung wie die CPU-Striche: LessEqual ohne Schreiben, Alphamischung.
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("planora-world-strokes"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_world_stroke"),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<WorldSegment>() as u64,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &wgpu::vertex_attr_array![
                        0 => Float32x3, 1 => Float32x3, 2 => Float32x4, 3 => Float32, 4 => Uint32
                    ],
                })],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_world_stroke"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: target_format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH_FORMAT,
                depth_write_enabled: Some(false),
                depth_compare: Some(wgpu::CompareFunction::LessEqual),
                stencil: no_stencil(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample,
            multiview_mask: None,
            cache,
        });
        Self { pipeline, layout }
    }

    /// Weltstriche eines neuen Fensters: eigenes Uniform, noch ohne Strecken.
    fn new_pane(&self, device: &wgpu::Device) -> WorldStrokePane {
        let uniform_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("planora-world-stroke-uniform"),
            size: std::mem::size_of::<WorldStrokeUniform>() as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::UNIFORM,
            mapped_at_creation: false,
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("planora-world-strokes"),
            layout: &self.layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform_buffer.as_entire_binding(),
            }],
        });
        WorldStrokePane {
            uniform_buffer,
            bind_group,
            instance_buffer: None,
            capacity: 0,
            version: None,
            count: 0,
            active: false,
            limit_warned: false,
            uploads: 0,
        }
    }

    fn paint(&self, pane: &WorldStrokePane, render_pass: &mut wgpu::RenderPass<'_>) {
        if let (Some(buffer), true) = (&pane.instance_buffer, pane.active) {
            render_pass.set_pipeline(&self.pipeline);
            render_pass.set_bind_group(0, &pane.bind_group, &[]);
            render_pass.set_vertex_buffer(0, buffer.slice(..));
            render_pass.draw(0..6, 0..pane.count);
        }
    }
}

impl WorldStrokePane {
    /// Schreibt das Uniform dieses Bildes und, nur bei neuer `version`, die Strecken.
    fn update(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        draw: Option<&WorldStrokeDraw>,
    ) {
        self.active = false;
        let Some(draw) = draw else {
            return;
        };
        queue.write_buffer(&self.uniform_buffer, 0, bytemuck::bytes_of(&draw.uniform));
        if self.version != Some(draw.strokes.version) {
            self.upload(device, queue, &draw.strokes.segments);
            self.version = Some(draw.strokes.version);
        }
        self.active = self.count > 0;
    }

    fn upload(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, segments: &[WorldSegment]) {
        self.count = 0;
        let bytes_each = std::mem::size_of::<WorldSegment>() as u64;
        // Passt nicht alles in einen Puffer, wird teilweise gezeichnet statt gar nicht.
        let max_count =
            u32::try_from(device.limits().max_buffer_size / bytes_each).unwrap_or(u32::MAX);
        let wanted = u32::try_from(segments.len()).unwrap_or(u32::MAX);
        let count = wanted.min(max_count);
        if count < wanted && !self.limit_warned {
            self.limit_warned = true;
            let text = format!(
                "too many surface lines for the graphics card, \
                 only the first {count} of {wanted} segments are drawn"
            );
            eprintln!("Warning: {text}");
            crate::protokoll::warn(&text);
        }
        if count == 0 {
            return;
        }
        if self.instance_buffer.is_none() || count > self.capacity {
            let capacity = count.next_power_of_two().max(1024).min(max_count);
            self.instance_buffer = Some(device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("planora-world-stroke-instances"),
                size: u64::from(capacity) * bytes_each,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }));
            self.capacity = capacity;
        }
        if let Some(buffer) = &self.instance_buffer {
            queue.write_buffer(buffer, 0, bytemuck::cast_slice(&segments[..count as usize]));
            self.count = count;
            self.uploads += 1;
        }
    }
}

/// Wird pro Frame mit `egui_wgpu::Callback::new_paint_callback(rect, …)` in egui eingehängt.
pub struct ViewportCallback {
    pub view_proj: [[f32; 4]; 4],
    pub light_dir: [f32; 3],
    /// Augenpunkt der Kamera ([`crate::OrbitCamera::eye`]) für das Glanzlicht der Flächen.
    pub eye: [f32; 3],
    pub scene: Arc<SceneData>,
    /// Erhöht sich, wenn sich `scene` geändert hat; steuert das Neuladen der Puffer.
    pub scene_version: u64,
    /// Raster und Achsen (Linienliste) für dieses Bild, aus der Kamera berechnet.
    pub grid: Vec<LineVertex>,
    /// Leinwände dieses Bildes (Skizzen 9).
    pub canvases: Vec<CanvasDraw>,
    /// Die Bilder **aller** gezeichneten Leinwände, in jedem Bild (`Arc`, billig). Die GPU legt nur
    /// Texturen für noch unbekannte `key` an und behält genau die, deren `key` in `canvases`
    /// dieses Bildes vorkommt. So schadet auch ein verworfener egui-Durchlauf nicht.
    pub canvas_textures: Vec<CanvasTexture>,
    /// Skizzenlinien und -flächen dieses Bildes (Skizzen 12), fertig projiziert, mit Tiefenprüfung.
    pub strokes: Vec<StrokeVertex>,
    /// Weltstriche mit Breite im Shader (Kämme, Hüllen, Isolinien; N8), vor den `strokes`
    /// gezeichnet. `None` = keine. Der Instanzpuffer wird nur bei neuer `version` beschrieben.
    pub world_strokes: Option<WorldStrokeDraw>,
    /// Schnitt von Slice (Skizzen 12, [`crate::slice_plane`]) samt Füllung der Schnittflächen;
    /// `None` = kein Schnitt. Wirkt nur auf Flächen und Kanten der Körper, nicht auf Raster,
    /// Leinwände und Skizzenlinien.
    pub slice: Option<SectionDraw>,
    /// Schnittebene der Querschnittanalyse (10c); `None` = kein Schnitt. Wirkt wie `slice` nur auf
    /// Flächen und Kanten der Körper.
    pub section: Option<SectionDraw>,
    /// Kollisionsergebnisse (10d): durchscheinend über dem Modell, ohne Tiefentest, nach den
    /// Skizzenlinien gezeichnet.
    pub overlay: OverlayDraw,
    /// Analysen (Zebra) der Modellansicht; `None` = keine, alle Körper über den Flächenweg.
    pub analysis: Option<AnalysisDraw>,
    /// Darstellungsstil (TP 8, Spec §5.6): Flächen, sichtbare und verdeckte Kanten der Körper.
    pub style: VisualStyle,
    /// Größe des Callback-Rechtecks in physischen Pixeln (Breite, Höhe); der Strichabstand der
    /// verdeckten Kanten rechnet damit. `prepare` kennt das Rechteck nicht, darum hier.
    pub viewport_px: [f32; 2],
    /// Vorschau beim Verschieben (TP 9): Körper, die nur im Bild an anderer Stelle stehen (mit
    /// [`MovedBodies::keep_original`] zusätzlich zu ihrer eigenen);
    /// `None` = keine. Analysierte Körper zeichnet die Analyse an der alten Stelle, darum gibt
    /// die App währenddessen keine `analysis` mit.
    pub moved: Option<MovedBodies>,
    /// Ansichtsfenster dieses Callbacks (`0..MAX_PANES`, Spec §5.8): Jedes Fenster hat eigene
    /// GPU-Puffer für Kamera, Raster, Striche und Überlagerung, die Szene ist gemeinsam.
    pub pane: usize,
}

impl egui_wgpu::CallbackTrait for ViewportCallback {
    fn prepare(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        _screen_descriptor: &egui_wgpu::ScreenDescriptor,
        _egui_encoder: &mut wgpu::CommandEncoder,
        resources: &mut egui_wgpu::CallbackResources,
    ) -> Vec<wgpu::CommandBuffer> {
        // Der Tiefendurchgang der Zugänglichkeit läuft vor dem Hauptdurchgang.
        resources
            .get_mut::<GpuScene>()
            .and_then(|gpu| gpu.update(device, queue, self))
            .into_iter()
            .collect()
    }

    fn paint(
        &self,
        _info: egui::PaintCallbackInfo,
        render_pass: &mut wgpu::RenderPass<'static>,
        resources: &egui_wgpu::CallbackResources,
    ) {
        if let Some(gpu) = resources.get::<GpuScene>() {
            gpu.paint(self.pane, render_pass);
        }
    }
}

#[cfg(test)]
mod tests {
    /// Schlussprüfung M1-1: Der eigene Prozess läuft, eine nie vergebene Nummer nicht. Unter
    /// Windows gilt auch ein Prozess, den dieser Nutzer nicht öffnen darf, als laufend (der
    /// Systemprozess, Nummer 4).
    #[test]
    fn process_alive_only_dead_for_unknown_pids() {
        assert!(super::process_alive(std::process::id()));
        assert!(!super::process_alive(4_000_000_000));
        #[cfg(windows)]
        assert!(super::process_alive(4), "System process");
    }

    /// Task 12 Fix 5: Die Temp-Datei trägt die Prozessnummer, und geschrieben wird nur bei
    /// geändertem Inhalt.
    #[test]
    fn cache_file_is_written_only_when_changed() {
        let path = std::path::Path::new("dir").join("key");
        assert_eq!(
            super::cache_tmp_path(&path, 42),
            std::path::Path::new("dir").join("key.42.tmp")
        );
        assert!(super::cache_needs_write(None, b"new"));
        assert!(super::cache_needs_write(Some(b"old"), b"new"));
        assert!(super::cache_needs_write(Some(b"ab"), b"abc"));
        assert!(!super::cache_needs_write(Some(b"same"), b"same"));
    }

    /// Task 12 (N9): den Pipeline-Cache gibt es nur unter Vulkan; der Dateiname trägt den
    /// Schlüssel des Adapters.
    #[test]
    fn pipeline_cache_path_only_on_vulkan() {
        use egui_wgpu::wgpu;
        use std::path::Path;
        let base = Path::new("cache-base");
        let mut info = wgpu::AdapterInfo::new(wgpu::DeviceType::DiscreteGpu, wgpu::Backend::Vulkan);
        info.vendor = 0x10de;
        info.device = 0x2c02;
        let key = wgpu::util::pipeline_cache_key(&info).expect("Vulkan has a cache key");
        assert_eq!(
            super::pipeline_cache_path(&info, base),
            Some(base.join(key))
        );
        for backend in [wgpu::Backend::Gl, wgpu::Backend::Dx12] {
            let info = wgpu::AdapterInfo::new(wgpu::DeviceType::DiscreteGpu, backend);
            assert_eq!(super::pipeline_cache_path(&info, base), None, "{backend:?}");
        }
    }

    use naga::valid::{Capabilities, ValidationFlags, Validator};

    #[test]
    fn access_texture_lives_only_with_maps() {
        use super::{AccessStep, access_step};
        use crate::access_map::{AccessLayerInput, AccessMaps};
        let maps = |key| AccessMaps {
            key,
            layers: vec![AccessLayerInput::default()],
        };
        let empty = AccessMaps {
            key: 7,
            layers: Vec::new(),
        };
        // Erste Karten: Textur anlegen und rendern.
        assert_eq!(
            access_step(None, None, Some(&maps(1))),
            AccessStep::Render { create: true }
        );
        // Gleicher Schlüssel (etwa nur Kamera bewegt): nichts.
        assert_eq!(
            access_step(Some(2), Some(1), Some(&maps(1))),
            AccessStep::Nothing
        );
        // Neuer Schlüssel: neu rendern in die vorhandene Textur.
        assert_eq!(
            access_step(Some(2), Some(1), Some(&maps(2))),
            AccessStep::Render { create: false }
        );
        // Keine Karten mehr (oder ohne Ebenen): Textur freigeben, dann nichts.
        assert_eq!(access_step(Some(2), Some(2), None), AccessStep::Release);
        assert_eq!(
            access_step(Some(2), Some(2), Some(&empty)),
            AccessStep::Release
        );
        assert_eq!(access_step(None, None, None), AccessStep::Nothing);
        assert_eq!(access_step(None, None, Some(&empty)), AccessStep::Nothing);
    }

    #[test]
    fn oom_retries_once_after_5s() {
        use super::{
            ACCESS_RETRY_AFTER, AccessAttempt, AccessFailure, access_attempt, access_failure_after,
        };
        use std::time::{Duration, Instant};
        assert_eq!(ACCESS_RETRY_AFTER, Duration::from_secs(5));
        let t0 = Instant::now();
        // Ohne Fehlschlag: normal versuchen.
        assert_eq!(access_attempt(None, 1, t0), AccessAttempt::Try);
        let failed = access_failure_after(AccessAttempt::Try, 1, t0);
        assert_eq!(failed, AccessFailure::Waiting { key: 1, at: t0 });
        // Vor Ablauf der 5 s: nichts, danach genau ein neuer Versuch.
        assert_eq!(access_attempt(Some(&failed), 1, t0), AccessAttempt::Skip);
        assert_eq!(
            access_attempt(Some(&failed), 1, t0 + Duration::from_millis(4900)),
            AccessAttempt::Skip
        );
        assert_eq!(
            access_attempt(Some(&failed), 1, t0 + Duration::from_secs(5)),
            AccessAttempt::Retry
        );
        // Nach dem neuen Versuch (wieder gescheitert): von selbst nie mehr, auch viel später nicht.
        let failed = access_failure_after(AccessAttempt::Retry, 1, t0 + Duration::from_secs(5));
        for s in [5, 10, 11, 3600] {
            assert_eq!(
                access_attempt(Some(&failed), 1, t0 + Duration::from_secs(s)),
                AccessAttempt::Skip,
                "no second retry at {s} s"
            );
        }
        // Neue Karten (anderer Schlüssel): normal versuchen.
        assert_eq!(access_attempt(Some(&failed), 2, t0), AccessAttempt::Try);
    }

    // N10.3: Der Neuversuch wird nur bei sichtbarem Fenster angestoßen.
    #[test]
    fn retry_repaint_only_while_window_visible() {
        use super::{AccessAttempt, access_retry_repaint};
        assert!(access_retry_repaint(AccessAttempt::Retry, false));
        assert!(!access_retry_repaint(AccessAttempt::Retry, true));
        assert!(!access_retry_repaint(AccessAttempt::Try, false));
        assert!(!access_retry_repaint(AccessAttempt::Skip, false));
    }

    // Prüfbericht Minor 6: Ohne gezeichnete Karten und ohne Textur sind Fehlschlag und gesenkte
    // Ebenengrenze zu vergessen; mit Karten oder Textur nicht.
    #[test]
    fn access_bookkeeping_resets_only_when_idle() {
        use super::{AccessMaps, access_bookkeeping_idle};
        use crate::access_map::AccessLayerInput;
        use glam::Vec3;
        use std::sync::Arc;
        let empty = AccessMaps {
            key: 1,
            layers: Vec::new(),
        };
        // Keine Karten, keine Textur: zurücksetzen.
        assert!(access_bookkeeping_idle(None, None));
        // Karten ohne Ebenen zählen als „nichts zu zeichnen“.
        assert!(access_bookkeeping_idle(Some(&empty), None));
        // Noch eine Textur da: das Freigeben erledigt der Zweig `Release`.
        assert!(!access_bookkeeping_idle(None, Some(2)));
        let with_layers = AccessMaps {
            key: 2,
            layers: vec![AccessLayerInput {
                direction: Vec3::Z,
                positions: Arc::new(vec![[0.0; 3]; 3]),
                indices: Arc::new(vec![0, 1, 2]),
            }],
        };
        // Karten mit Ebenen und ohne Textur: Es gibt zu zeichnen, also nicht zurücksetzen.
        assert!(!access_bookkeeping_idle(Some(&with_layers), None));
    }

    // TP 10 Paket 3 Task 11 (P3-18): Der zweite Fehlschlag zeigt „Erneut versuchen“ und beendet
    // das Neuzeichnen alle 5 s; ein Klick versucht genau einmal neu.
    #[test]
    fn second_failure_shows_retry_and_stops_repainting() {
        use super::{
            ACCESS_RETRY_AFTER, AccessAttempt, AccessFailure, access_attempt, access_failure_after,
            access_repaint_after,
        };
        use std::time::{Duration, Instant};
        let t0 = Instant::now();
        let t5 = t0 + ACCESS_RETRY_AFTER;
        // Ohne Fehlschlag: ein Bild spätestens nach 5 s (ein erster Fehlschlag soll auffallen).
        assert_eq!(access_repaint_after(None, 1), Some(ACCESS_RETRY_AFTER));
        // Erster Fehlschlag: warten auf den einen automatischen neuen Versuch.
        let first = access_failure_after(AccessAttempt::Try, 1, t0);
        assert!(!first.needs_retry(1));
        assert_eq!(
            access_repaint_after(Some(&first), 1),
            Some(ACCESS_RETRY_AFTER)
        );
        assert_eq!(access_attempt(Some(&first), 1, t5), AccessAttempt::Retry);
        // Zweiter Fehlschlag: Knopf, kein Neuzeichnen mehr.
        let second = access_failure_after(AccessAttempt::Retry, 1, t5);
        assert_eq!(second, AccessFailure::NeedsRetry { key: 1 });
        assert!(second.needs_retry(1));
        assert!(!second.needs_retry(2), "only for these maps");
        assert_eq!(access_repaint_after(Some(&second), 1), None);
        // Andere Karten: wie ohne Fehlschlag.
        assert_eq!(
            access_repaint_after(Some(&second), 2),
            Some(ACCESS_RETRY_AFTER)
        );
        // Klick auf „Erneut versuchen“: genau ein neuer Versuch, dann wieder der Knopf.
        let clicked = second.retry_requested();
        assert_eq!(clicked, AccessFailure::RetryRequested { key: 1 });
        assert!(!clicked.needs_retry(1));
        assert_eq!(access_attempt(Some(&clicked), 1, t5), AccessAttempt::Retry);
        assert_eq!(
            access_repaint_after(Some(&clicked), 1),
            Some(ACCESS_RETRY_AFTER)
        );
        let again = access_failure_after(AccessAttempt::Retry, 1, t5 + Duration::from_secs(1));
        assert_eq!(again, AccessFailure::NeedsRetry { key: 1 });
        assert_eq!(
            access_attempt(Some(&again), 1, t5 + Duration::from_secs(3600)),
            AccessAttempt::Skip
        );
        // Ein Klick ohne zweiten Fehlschlag ändert nichts.
        assert_eq!(first.retry_requested(), first);
    }

    // TP 10 Paket 3 Task 11 (P3-18): Muss die Kartentextur neu angelegt werden, ist die alte schon
    // vor dem neuen Versuch frei (im selben `prepare`, nicht erst im nächsten Bild).
    #[test]
    fn oom_releases_in_the_same_frame() {
        use super::replace_access_texture;
        use std::cell::Cell;
        use std::rc::Rc;
        struct Texture(Rc<Cell<u32>>);
        impl Drop for Texture {
            fn drop(&mut self) {
                self.0.set(self.0.get() + 1);
            }
        }
        let dropped = Rc::new(Cell::new(0));
        let released = Cell::new(0);
        let tries = Cell::new(0);
        // Speichermangel: alte Textur und ihre Bind-Gruppe sind vor dem Versuch fort.
        let got = replace_access_texture(
            Some(Texture(dropped.clone())),
            |old| {
                drop(old);
                released.set(released.get() + 1);
            },
            || {
                tries.set(tries.get() + 1);
                assert_eq!(dropped.get(), 1, "old texture freed before the new attempt");
                assert_eq!(released.get(), 1, "released before the new attempt");
                None
            },
        );
        assert!(got.is_none());
        assert_eq!((dropped.get(), released.get(), tries.get()), (1, 1, 1));
        // Ohne alte Textur: nichts freizugeben.
        let got = replace_access_texture(
            None,
            |_| released.set(released.get() + 1),
            || Some(Texture(dropped.clone())),
        );
        assert!(got.is_some());
        assert_eq!(released.get(), 1);
    }

    #[test]
    fn access_texture_falls_back_to_smaller_sizes() {
        use crate::access_map::{access_fallback_sizes, access_texture_bytes};
        assert_eq!(access_fallback_sizes(4096), vec![4096, 2048, 1024]);
        assert_eq!(access_fallback_sizes(2048), vec![2048, 1024]);
        assert_eq!(access_fallback_sizes(1024), vec![1024]);
        assert_eq!(access_fallback_sizes(512), vec![512]);
        // 64 MiB je Ebene bei 4096².
        assert_eq!(access_texture_bytes(4096, 1), 64 * 1024 * 1024);
        assert_eq!(access_texture_bytes(2048, 2), 32 * 1024 * 1024);
    }

    #[test]
    fn access_texture_grows_with_the_layer_count() {
        use super::{AccessStep, access_step, access_texture_layers};
        use crate::access_map::{AccessLayerInput, AccessMaps};
        let maps = |key, layers: usize| AccessMaps {
            key,
            layers: vec![AccessLayerInput::default(); layers],
        };
        // Mindestens 2 Ebenen (GL-Minimum), höchstens MAX_ACCESS_LAYERS.
        assert_eq!(access_texture_layers(1), 2);
        assert_eq!(access_texture_layers(2), 2);
        assert_eq!(access_texture_layers(3), 3);
        assert_eq!(access_texture_layers(4), 4);
        assert_eq!(access_texture_layers(8), 8);
        assert_eq!(access_texture_layers(9), 8);
        // P3-17: Passen acht Ebenen nicht, die frühere Grenze (vier).
        use crate::access_map::{ACCESS_FALLBACK_LAYERS, access_layer_attempts};
        assert_eq!(ACCESS_FALLBACK_LAYERS, 4);
        assert_eq!(access_layer_attempts(8), vec![8, 4]);
        assert_eq!(access_layer_attempts(5), vec![5, 4]);
        assert_eq!(access_layer_attempts(4), vec![4]);
        assert_eq!(access_layer_attempts(2), vec![2]);
        // Mit der früheren Grenze reicht eine Textur mit vier Ebenen auch für mehr Karten.
        use super::access_step_within;
        assert_eq!(
            access_step_within(Some(4), Some(1), Some(&maps(2, 8)), 4),
            AccessStep::Render { create: false }
        );
        assert_eq!(
            access_step_within(Some(4), Some(2), Some(&maps(2, 8)), 4),
            AccessStep::Nothing
        );
        // Mehr Ebenen als die Textur hat: neu anlegen, auch bei gleichem Schlüssel.
        assert_eq!(
            access_step(Some(2), Some(1), Some(&maps(1, 3))),
            AccessStep::Render { create: true }
        );
        // Weniger Ebenen als die Textur hat: sie bleibt (kein Neuanlegen).
        assert_eq!(
            access_step(Some(4), Some(1), Some(&maps(2, 1))),
            AccessStep::Render { create: false }
        );
        assert_eq!(
            access_step(Some(4), Some(2), Some(&maps(2, 1))),
            AccessStep::Nothing
        );
    }

    #[test]
    fn buffers_above_the_device_limit_are_refused() {
        let limit = 256 * 1024 * 1024;
        assert!(super::buffer_fits(16, limit));
        assert!(super::buffer_fits(limit as usize, limit));
        assert!(!super::buffer_fits(limit as usize + 1, limit));
        assert!(!super::buffer_fits(usize::MAX, 0));
    }

    /// Eine Analyse passt nur, wenn jeder Puffer unter die Gerätegrenze passt und jeder
    /// Speicherpuffer zusätzlich ganz bindbar ist.
    #[test]
    fn analysis_fits_checks_every_buffer() {
        let (buf, bind) = (1000, 100);
        assert!(super::analysis_fits(1000, 1000, &[100, 16], buf, bind));
        assert!(super::analysis_fits(1000, 1000, &[], buf, bind));
        assert!(!super::analysis_fits(1001, 10, &[], buf, bind));
        assert!(!super::analysis_fits(10, 1001, &[], buf, bind));
        assert!(!super::analysis_fits(10, 10, &[16, 101], buf, bind));
    }

    /// TP 10 Paket 3 Task 6 (P3-4): die Steuerpunkt- und Knotengrenzen verdoppeln sich nur, wenn
    /// die doppelten Speicherpuffer auf das Gerät passen; sonst die alten Werte. Die
    /// Puffergrenzen des Geräts kommen mit.
    #[test]
    fn limits_double_only_when_the_device_allows() {
        use crate::analysis::{AnalysisLimits, MAX_GPU_DEGREE};
        use egui_wgpu::wgpu;
        let small = wgpu::Limits {
            max_storage_buffer_binding_size: 64 << 20,
            max_buffer_size: 256 << 20,
            ..wgpu::Limits::default()
        };
        let old = AnalysisLimits::for_device(&small);
        assert_eq!(old.max_degree, MAX_GPU_DEGREE);
        assert_eq!(old.max_face_controls, 65_536);
        assert_eq!(old.max_total_controls, 4_194_304);
        assert_eq!(old.max_total_knots, 1_048_576);
        assert_eq!(old.max_buffer_size, 256 << 20);
        assert_eq!(old.max_storage_binding, 64 << 20);
        assert!(!old.vertex_evals);
        let large = wgpu::Limits {
            max_storage_buffer_binding_size: 128 << 20,
            max_buffer_size: 256 << 20,
            ..wgpu::Limits::default()
        };
        let doubled = AnalysisLimits::for_device(&large);
        assert_eq!(doubled.max_face_controls, 131_072);
        assert_eq!(doubled.max_total_controls, 8_388_608);
        assert_eq!(doubled.max_total_knots, 2_097_152);
        assert_eq!(doubled.max_storage_binding, 128 << 20);
        // Puffergröße allein zu klein: alte Werte.
        let narrow = wgpu::Limits {
            max_buffer_size: 64 << 20,
            ..large
        };
        assert_eq!(
            AnalysisLimits::for_device(&narrow).max_total_controls,
            4_194_304
        );
    }

    /// „Analyse zu groß“ kommt einmal je Geometrie-Version ins Protokoll, nicht je Bild und
    /// nicht erneut, wenn dieselbe Geometrie (andere Eckpunktzahl beim Neufärben) noch einmal
    /// hochgeladen wird; eine neue Geometrie, die wieder nicht passt, meldet erneut.
    #[test]
    fn too_large_is_reported_once_per_geometry() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static SEEN: AtomicUsize = AtomicUsize::new(0);
        crate::protokoll::set_sink(|text| {
            if text == super::TOO_LARGE_WARNING {
                SEEN.fetch_add(1, Ordering::SeqCst);
            }
        });
        // Krümmung Task 6: die Meldung gilt für alle Analysearten.
        assert!(
            super::TOO_LARGE_WARNING.starts_with("Surface analysis too large"),
            "warning must name the surface analysis: {}",
            super::TOO_LARGE_WARNING
        );
        let mut reported = None;
        assert!(super::report_too_large(&mut reported, 7));
        for _frame in 0..5 {
            assert!(!super::report_too_large(&mut reported, 7));
        }
        assert_eq!(SEEN.load(Ordering::SeqCst), 1);
        assert!(super::report_too_large(&mut reported, 8));
        assert!(!super::report_too_large(&mut reported, 8));
        assert_eq!(SEEN.load(Ordering::SeqCst), 2);
    }

    /// Prüft ohne GPU, dass der Shader syntaktisch und typseitig gültig ist.
    #[test]
    fn shader_is_valid_wgsl() {
        let module = naga::front::wgsl::parse_str(&super::viewport_shader_source())
            .expect("WGSL muss sich parsen lassen");
        Validator::new(ValidationFlags::all(), Capabilities::empty())
            .validate(&module)
            .expect("WGSL muss die Validierung bestehen");
        let entries: Vec<_> = module
            .entry_points
            .iter()
            .map(|e| e.name.as_str())
            .collect();
        for name in [
            "vs_face",
            "fs_face",
            "vs_line",
            "fs_line",
            "fs_grid",
            "fs_overlay",
            "vs_cap",
            "fs_cap",
            "fs_cap_mark",
            "fs_cap_mark_slice",
            "fs_cap_reset",
        ] {
            assert!(entries.contains(&name), "Einstiegspunkt {name} fehlt");
        }
    }

    #[test]
    fn shader_slice_eps_matches_cpu() {
        // Shader und Anklicken müssen dieselbe Toleranz nehmen.
        let line = format!("const SLICE_EPS: f32 = {};", crate::SLICE_EPS);
        assert!(
            super::COMMON_WGSL.contains(&line),
            "common.wgsl braucht `{line}`"
        );
    }

    #[test]
    fn uniforms_match_the_wgsl_layout() {
        // mat4 (64) + vec4 (16) + vec4 (16) + vec4 Auge (16) + f32 (auf 16) + vec4 + f32 (auf 16)
        // + vec4 Bildgröße + 2 × vec4 Kantenfarbe + mat4 Vorschau beim Verschieben.
        assert_eq!(std::mem::size_of::<super::Uniforms>(), 272);
    }

    /// Die Uniform-Struktur ist ein Vielfaches von 16 Byte, und ihre Felder liegen dort, wo WGSL
    /// sie erwartet (vec4 auf 16er-Grenzen); `eye` steht im Shader an derselben Stelle.
    #[test]
    fn uniform_layout_is_16_byte_aligned() {
        use std::mem::{offset_of, size_of};
        assert_eq!(size_of::<super::Uniforms>() % 16, 0);
        assert_eq!(offset_of!(super::Uniforms, light_dir), 64);
        assert_eq!(offset_of!(super::Uniforms, slice), 80);
        assert_eq!(offset_of!(super::Uniforms, eye), 96);
        assert_eq!(offset_of!(super::Uniforms, slice_on), 112);
        assert_eq!(offset_of!(super::Uniforms, section), 128);
        assert_eq!(offset_of!(super::Uniforms, section_on), 144);
        assert_eq!(offset_of!(super::Uniforms, viewport_px), 160);
        assert_eq!(offset_of!(super::Uniforms, edge_base), 176);
        assert_eq!(offset_of!(super::Uniforms, edge_wire), 192);
        assert_eq!(offset_of!(super::Uniforms, moved), 208);
        let module = naga::front::wgsl::parse_str(&super::viewport_shader_source()).unwrap();
        let (_, ty) = module
            .types
            .iter()
            .find(|(_, t)| t.name.as_deref() == Some("Uniforms"))
            .expect("Uniforms im Shader");
        let naga::TypeInner::Struct { members, span } = &ty.inner else {
            panic!("Uniforms ist eine Struktur");
        };
        assert_eq!(*span as usize, size_of::<super::Uniforms>());
        let at = |name: &str| {
            members
                .iter()
                .find(|m| m.name.as_deref() == Some(name))
                .unwrap_or_else(|| panic!("Feld {name} fehlt im Shader"))
                .offset as usize
        };
        assert_eq!(at("light_dir"), offset_of!(super::Uniforms, light_dir));
        assert_eq!(at("slice"), offset_of!(super::Uniforms, slice));
        assert_eq!(at("eye"), offset_of!(super::Uniforms, eye));
        assert_eq!(at("slice_on"), offset_of!(super::Uniforms, slice_on));
        assert_eq!(at("section"), offset_of!(super::Uniforms, section));
        assert_eq!(at("section_on"), offset_of!(super::Uniforms, section_on));
        assert_eq!(at("viewport_px"), offset_of!(super::Uniforms, viewport_px));
        assert_eq!(at("edge_base"), offset_of!(super::Uniforms, edge_base));
        assert_eq!(at("edge_wire"), offset_of!(super::Uniforms, edge_wire));
    }

    /// Strichmuster und Dämpfung der verdeckten Kanten stehen im Shader wie in `style.rs`.
    #[test]
    fn shader_hidden_edge_constants_match_cpu() {
        let source = super::viewport_shader_source();
        for (name, value) in [
            ("HIDDEN_DASH_PX", crate::HIDDEN_DASH_PX),
            ("HIDDEN_GAP_PX", crate::HIDDEN_GAP_PX),
            ("HIDDEN_ALPHA", crate::HIDDEN_ALPHA),
        ] {
            let line = format!("const {name}: f32 = {value:?};");
            assert!(source.contains(&line), "shader.wgsl braucht `{line}`");
        }
    }

    /// Eine Fensternummer ab `MAX_PANES` ist ein Fehler des Aufrufers: in Debug-Bauten laut.
    #[test]
    #[cfg(debug_assertions)]
    #[should_panic(expected = "MAX_PANES")]
    fn pane_index_beyond_max_panes_asserts_in_debug() {
        let _ = super::pane_index(super::MAX_PANES);
    }

    #[test]
    fn pane_index_keeps_valid_panes() {
        for pane in 0..super::MAX_PANES {
            assert_eq!(super::pane_index(pane), pane);
        }
    }

    /// Passen die verdeckten Kanten nicht in einen Puffer, wird das einmal je Szenen-Version
    /// gerechnet und gemeldet, nicht in jedem Bild und Fenster; eine neue Szene prüft erneut.
    #[test]
    fn hidden_lines_too_large_are_built_and_reported_once_per_scene_version() {
        use crate::LineVertex;
        use std::sync::atomic::{AtomicUsize, Ordering};
        static SEEN: AtomicUsize = AtomicUsize::new(0);
        crate::protokoll::set_sink(|text| {
            if text == super::HIDDEN_LINES_TOO_LARGE {
                SEEN.fetch_add(1, Ordering::SeqCst);
            }
        });
        let v = |x: f32| LineVertex {
            position: [x, 0.0, 0.0],
            color: [1.0, 1.0, 1.0, 1.0],
        };
        let lines = [v(0.0), v(1.0)];
        let mut too_large = None;
        for _frame in 0..5 {
            assert_eq!(super::hidden_line_bytes(&lines, 7, 0, &mut too_large), None);
        }
        assert_eq!(too_large, Some(7));
        assert_eq!(SEEN.load(Ordering::SeqCst), 1, "einmal je Version gemeldet");
        // Neue Szene, wieder zu groß: erneut gerechnet und gemeldet.
        assert_eq!(super::hidden_line_bytes(&lines, 8, 0, &mut too_large), None);
        assert_eq!(SEEN.load(Ordering::SeqCst), 2);
        // Passt die Szene, kommen die Bytes.
        let bytes = super::hidden_line_bytes(&lines, 9, u64::MAX, &mut too_large).expect("passt");
        assert_eq!(
            bytes.len(),
            2 * std::mem::size_of::<super::HiddenLineVertex>()
        );
    }

    /// Je Strecke zwei Ecken, jede mit dem anderen Endpunkt; gerade Ecken sind Anfänge.
    #[test]
    fn hidden_line_vertices_pair_each_end_with_the_other() {
        use crate::LineVertex;
        let v = |x: f32, c: f32| LineVertex {
            position: [x, 0.0, 0.0],
            color: [c, 0.0, 0.0, 1.0],
        };
        let out =
            super::hidden_line_vertices(&[v(1.0, 0.1), v(2.0, 0.2), v(3.0, 0.3), v(4.0, 0.4)]);
        assert_eq!(out.len(), 4);
        // Zwei getrennte Strecken: jede beginnt bei 0.
        assert_eq!(out.iter().map(|v| v.start).collect::<Vec<_>>(), [0.0; 4]);
        assert_eq!(
            (out[0].pos[0], out[0].other[0], out[0].color[0]),
            (1.0, 2.0, 0.1)
        );
        assert_eq!(
            (out[1].pos[0], out[1].other[0], out[1].color[0]),
            (2.0, 1.0, 0.2)
        );
        assert_eq!((out[2].pos[0], out[2].other[0]), (3.0, 4.0));
        assert_eq!((out[3].pos[0], out[3].other[0]), (4.0, 3.0));
        // Attribute 0 => Float32x3, 1 => Float32x3, 2 => Float32x4, 3 => Float32.
        assert_eq!(std::mem::offset_of!(super::HiddenLineVertex, other), 12);
        assert_eq!(std::mem::offset_of!(super::HiddenLineVertex, color), 24);
        assert_eq!(std::mem::offset_of!(super::HiddenLineVertex, start), 40);
        assert_eq!(std::mem::size_of::<super::HiddenLineVertex>(), 44);
    }

    /// Ein Kantenzug (Strecken hintereinander, Ende = nächster Anfang) zählt seine Länge weiter,
    /// ein neuer Zug beginnt wieder bei 0.
    #[test]
    fn hidden_line_start_accumulates_along_a_chain() {
        use crate::LineVertex;
        let v = |x: f32, y: f32| LineVertex {
            position: [x, y, 0.0],
            color: [0.0, 0.0, 0.0, 1.0],
        };
        let lines = [
            v(0.0, 0.0),
            v(3.0, 0.0),
            v(3.0, 0.0),
            v(3.0, 4.0),
            v(3.0, 4.0),
            v(0.0, 0.0),
            // Neuer Zug: beginnt nicht am Ende des vorigen.
            v(9.0, 9.0),
            v(9.0, 8.0),
        ];
        let starts: Vec<f32> = super::hidden_line_vertices(&lines)
            .iter()
            .map(|v| v.start)
            .collect();
        assert_eq!(starts, [0.0, 0.0, 3.0, 3.0, 7.0, 7.0, 0.0, 0.0]);
    }

    /// Tiefe der Stil-Pipelines (Spec §5.6), wie `build_style` sie nimmt: Flächen im
    /// Drahtkörper nur Tiefe wie die Flächen, Kanten nicht schreibend, verdeckte nur hinter den
    /// Flächen, Drahtkörper ohne Prüfung.
    #[test]
    fn style_pipelines_depth_and_colour() {
        use egui_wgpu::wgpu::{ColorWrites, CompareFunction, TextureFormat};
        for (state, compare) in [
            (super::line_always_depth_stencil(), CompareFunction::Always),
            (super::hidden_line_depth_stencil(), CompareFunction::Greater),
        ] {
            assert_eq!(state.format, super::DEPTH_FORMAT);
            assert_eq!(state.depth_write_enabled, Some(false));
            assert_eq!(state.depth_compare, Some(compare));
            assert!(!state.stencil.is_enabled());
        }
        let face = super::face_depth_stencil();
        assert_eq!(face.depth_write_enabled, Some(true));
        assert_eq!(face.depth_compare, Some(CompareFunction::Less));
        let target = super::face_depth_target(TextureFormat::Bgra8Unorm);
        assert_eq!(target.write_mask, ColorWrites::empty());
    }

    /// Nur Stile mit Drahtkörper oder gestrichelten Kanten brauchen eigene Pipelines; die
    /// Vorgabe zeichnet wie bisher.
    #[test]
    fn only_non_default_styles_need_pipelines() {
        use crate::VisualStyle::*;
        let need: Vec<_> = crate::VisualStyle::ALL
            .into_iter()
            .filter(|s| super::style_needs_pipelines(*s))
            .collect();
        assert_eq!(
            need,
            [
                ShadedHiddenEdges,
                Wireframe,
                WireframeHiddenEdges,
                WireframeVisibleEdges
            ]
        );
    }

    /// Der Eckpunkt der Flächen trägt den Glanz als viertes Attribut hinter der Farbe.
    #[test]
    fn face_vertex_carries_gloss() {
        use std::mem::{offset_of, size_of};
        assert_eq!(offset_of!(crate::FaceVertex, gloss), 40);
        assert_eq!(size_of::<crate::FaceVertex>(), 44);
    }

    #[test]
    fn stroke_shader_is_valid_wgsl() {
        let module = naga::front::wgsl::parse_str(include_str!("stroke.wgsl"))
            .expect("WGSL muss sich parsen lassen");
        Validator::new(ValidationFlags::all(), Capabilities::empty())
            .validate(&module)
            .expect("WGSL muss die Validierung bestehen");
        let entries: Vec<_> = module
            .entry_points
            .iter()
            .map(|e| e.name.as_str())
            .collect();
        for name in ["vs_stroke", "fs_stroke"] {
            assert!(entries.contains(&name), "Einstiegspunkt {name} fehlt");
        }
    }

    #[test]
    fn world_stroke_shader_is_valid_wgsl() {
        let module = naga::front::wgsl::parse_str(include_str!("world_stroke.wgsl"))
            .expect("WGSL muss sich parsen lassen");
        Validator::new(ValidationFlags::all(), Capabilities::empty())
            .validate(&module)
            .expect("WGSL muss die Validierung bestehen");
        let entries: Vec<_> = module
            .entry_points
            .iter()
            .map(|e| e.name.as_str())
            .collect();
        for name in ["vs_world_stroke", "fs_world_stroke"] {
            assert!(entries.contains(&name), "Einstiegspunkt {name} fehlt");
        }
        // Die im Shader wiederholten Konstanten müssen zu den Rust-Werten passen.
        let source = include_str!("world_stroke.wgsl");
        for line in [
            format!(
                "const STROKE_FEATHER_PX: f32 = {};",
                crate::STROKE_FEATHER_PX
            ),
            format!("const W_EPSILON: f32 = {};", crate::stroke::W_EPSILON),
            format!("const WORLD_CUT_EPS: f32 = {};", crate::WORLD_CUT_EPS),
            format!(
                "const SEGMENT_KEEP_CUT: u32 = {}u;",
                crate::SEGMENT_KEEP_CUT
            ),
            format!(
                "const SEGMENT_CUT_BY_A: u32 = {}u;",
                crate::SEGMENT_CUT_BY_A
            ),
        ] {
            assert!(source.contains(&line), "world_stroke.wgsl braucht `{line}`");
        }
    }

    /// Alle übrigen Pipelines lassen den Stencil in Ruhe; nur `cap_mark`/`cap_fill` nutzen ihn.
    #[test]
    fn other_pipelines_leave_the_stencil_alone() {
        assert!(!super::no_stencil().is_enabled());
        assert!(super::DEPTH_FORMAT.has_stencil_aspect());
        assert!(super::DEPTH_FORMAT.has_depth_aspect());
    }

    #[test]
    fn cap_mark_inverts_without_depth_test_or_writes() {
        use egui_wgpu::wgpu::{ColorWrites, CompareFunction, StencilOperation};
        let state = super::cap_mark_depth_stencil();
        assert_eq!(state.format, super::DEPTH_FORMAT);
        assert_eq!(state.depth_write_enabled, Some(false));
        assert_eq!(state.depth_compare, Some(CompareFunction::Always));
        assert_eq!(
            state.stencil.front, state.stencil.back,
            "beide Seiten zählen"
        );
        let face = state.stencil.front;
        assert_eq!(face.compare, CompareFunction::Always);
        assert_eq!(face.pass_op, StencilOperation::Invert);
        assert_eq!(face.fail_op, StencilOperation::Keep);
        assert_ne!(state.stencil.write_mask, 0);
        let target = super::cap_mark_target(egui_wgpu::wgpu::TextureFormat::Bgra8Unorm);
        assert_eq!(target.write_mask, ColorWrites::empty());
    }

    #[test]
    fn cap_fill_tests_stencil_and_depth_and_resets() {
        use egui_wgpu::wgpu::{CompareFunction, StencilOperation};
        let state = super::cap_fill_depth_stencil();
        assert_eq!(state.format, super::DEPTH_FORMAT);
        assert_eq!(state.depth_compare, Some(CompareFunction::LessEqual));
        assert_eq!(state.stencil.front, state.stencil.back);
        let face = state.stencil.front;
        assert_eq!(face.compare, CompareFunction::NotEqual);
        assert_eq!(face.pass_op, StencilOperation::Zero);
        // Auch verdeckte Bildpunkte setzen zurück, sonst füllte der nächste Körper dort.
        assert_eq!(face.depth_fail_op, StencilOperation::Zero);
        assert_ne!(state.stencil.read_mask & state.stencil.write_mask, 0);
    }

    #[test]
    fn cap_vertex_matches_vs_cap() {
        // position (12) + color (16) + hatch (4) + slice (4); Attribute 0 => Float32x3,
        // 1 => Float32x4, 2 und 3 => Float32.
        assert_eq!(std::mem::offset_of!(crate::CapVertex, color), 12);
        assert_eq!(std::mem::offset_of!(crate::CapVertex, hatch), 28);
        assert_eq!(std::mem::offset_of!(crate::CapVertex, slice), 32);
        assert_eq!(std::mem::size_of::<crate::CapVertex>(), 36);
    }

    #[test]
    fn cap_reset_zeroes_everywhere_without_depth_or_colour() {
        use egui_wgpu::wgpu::{ColorWrites, CompareFunction, StencilOperation};
        let state = super::cap_reset_depth_stencil();
        assert_eq!(state.format, super::DEPTH_FORMAT);
        assert_eq!(state.depth_write_enabled, Some(false));
        assert_eq!(state.depth_compare, Some(CompareFunction::Always));
        assert_eq!(state.stencil.front, state.stencil.back);
        let face = state.stencil.front;
        assert_eq!(face.compare, CompareFunction::Always);
        assert_eq!(face.pass_op, StencilOperation::Zero);
        assert_eq!(face.fail_op, StencilOperation::Zero);
        assert_eq!(face.depth_fail_op, StencilOperation::Zero);
        assert_eq!(state.stencil.write_mask, 0xff);
        let target = super::cap_mark_target(egui_wgpu::wgpu::TextureFormat::Bgra8Unorm);
        assert_eq!(target.write_mask, ColorWrites::empty());
    }

    #[test]
    fn cap_steps_mark_fill_reset_per_body() {
        use super::CapStep::{Fill, Mark, Reset};
        let steps: Vec<_> = super::cap_steps(2).collect();
        assert_eq!(
            steps,
            [Mark(0), Fill(0), Reset(0), Mark(1), Fill(1), Reset(1)]
        );
        assert_eq!(super::cap_steps(0).count(), 0);
    }

    /// Rumpf der WGSL-Funktion `name` (bis zur schließenden Klammer am Zeilenanfang).
    fn wgsl_fn_body(name: &str) -> String {
        let src = super::viewport_shader_source();
        let head = format!("fn {name}(");
        let start = src.find(&head).unwrap_or_else(|| panic!("{name} fehlt"));
        let end = start + src[start..].find("\n}").expect("Ende der Funktion");
        src[start..end].to_string()
    }

    #[test]
    fn cap_mark_discards_only_its_own_side() {
        // Slice darf die Zählung nicht beschneiden, sonst stimmt die Parität nicht.
        let mark = wgsl_fn_body("fs_cap_mark");
        assert!(mark.contains("sectioned("), "{mark}");
        assert!(!mark.contains("sliced("), "{mark}");
        // Die Schnittflächen von Slice umgekehrt.
        let slice = wgsl_fn_body("fs_cap_mark_slice");
        assert!(slice.contains("sliced("), "{slice}");
        assert!(!slice.contains("sectioned("), "{slice}");
        let reset = wgsl_fn_body("fs_cap_reset");
        assert!(!reset.contains("discard"), "{reset}");
    }
}
