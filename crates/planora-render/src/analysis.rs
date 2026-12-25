//! Zebra-Analyse auf der CPU: Eckpunkte, Indizes und Flächentabelle der analysierten Körper
//! (Spec Zebra, Plan Task 4). Ein gemeinsamer Satz Puffer für alle analysierten Körper; die
//! Grafikkarte wertet je Pixel die exakte Fläche aus der Flächentabelle aus.

use crate::camera::OrbitCamera;
use crate::cap::BodyRange;
use crate::scene::{BodyStyle, Highlight, HighlightSets, Palette, Pick, face_look};
use bytemuck::{Pod, Zeroable};
use egui_wgpu::wgpu;
use glam::Vec3;
use planora_kernel::curvature::{limit_normal, spindle_torus, torus_on_axis};
use planora_kernel::mesh_curvature::vertex_curvatures;
use planora_kernel::{Face, Id, NurbsSurfaceData, Solid, Surface};
use planora_math::{DVec2, DVec3, Frame};
use planora_mesh::Mesh;
use std::cell::Cell;
use std::ops::Range;
use std::sync::Arc;

/// Art einer Zeile der Flächentabelle ([`GpuFace::kind`]).
pub const FACE_PLANE: u32 = 0;
pub const FACE_CYLINDER: u32 = 1;
pub const FACE_CONE: u32 = 2;
pub const FACE_SPHERE: u32 = 3;
pub const FACE_TORUS: u32 = 4;
pub const FACE_NURBS: u32 = 5;
/// Keine exakte Fläche: der Shader nimmt die Netznormale (Netzkörper, Rückfall über Grenzen).
/// Krümmung: bei Netzkörpern die diskreten Eckenwerte ([`MESH_VERTEX_CURVATURE`]), sonst grau.
pub const FACE_MESH: u32 = 6;

/// [`GpuFace::a`] einer [`FACE_MESH`]-Zeile eines Netzkörpers (TP 10 Paket 3, P3-14): `uv` seiner
/// Ecken trägt auf dem exakten Weg die diskreten Hauptkrümmungen `(k1, k2)` aus
/// [`planora_kernel::mesh_curvature::vertex_curvatures`]; der Shader liest sie wie das
/// Ersatzmodul. Rückfall-Zeilen über den Grenzen haben `a = 0` und bleiben grau. Steht
/// gleichlautend in `surface_eval.wgsl`.
pub const MESH_VERTEX_CURVATURE: f32 = 1.0;

/// Krümmung einer Ecke ohne Wert (Rand eines Netzkörpers, Kegelspitze, Ecke außerhalb der
/// Textur): so groß, dass `k1 · k2` überall im Dreieck (bis auf Gewichte unter 1e-11) nicht
/// endlich ist, also grau. Steht gleichlautend in `analysis_params.wgsl`.
pub const VERTEX_INVALID_K: f32 = 1e30;

/// Höchster NURBS-Grad je Richtung, den der Shader auswertet (Felder der de-Boor-Auswertung in
/// `surface_eval.wgsl` mit `MAX_GPU_DEGREE + 1` Plätzen). 10 nach der Spec (TP 10 Paket 3, P3-4):
/// damit liegt die GPU über dem Kernel (`planora_math::nurbs::MAX_DEGREE` = 9), jede Fläche, die
/// der Kernel bauen kann, läuft vom Grad her exakt; über der Grenze bleiben nur Steuerpunkte und
/// Knoten. Ein Test hält `MAX_GPU_DEGREE >= MAX_DEGREE` fest.
pub const MAX_GPU_DEGREE: usize = 10;

/// Entartete NURBS-Normale: `|S_u × S_v| ≤ DEGENERATE_SIN · |S_u| · |S_v|` nimmt die
/// Grenzwert-Regel ([`LIMIT_STEP`]), erst danach die Netznormale (Pol, zusammenfallende
/// Tangenten). Steht gleichlautend in `surface_eval.wgsl`.
pub const DEGENERATE_SIN: f32 = 1e-6;

/// Pol einer NURBS-Fläche im Shader: eine Tangente, die (auf den ganzen Parameterbereich
/// hochgerechnet) unter `POLE_TANGENT_RATIO` mal dem Pol-Maß des Kernels
/// (`planora_kernel::curvature::pole_scale`, in [`GpuFace::a`]) bleibt, gilt als null: dort gilt
/// die Grenzwert-Regel ([`LIMIT_STEP`]), erst danach Netznormale und grau. Derselbe Test wie
/// im Kernel; in `f32` rauscht die Tangente am Pol in beliebiger Richtung, der Winkeltest mit [`DEGENERATE_SIN`] allein fängt das nicht.
/// Steht gleichlautend in `surface_eval.wgsl`.
pub const POLE_TANGENT_RATIO: f32 = 1e-4;

/// Spielraum des Newton-Schritts: Ergebnisse außerhalb `[uv_min − UV_MARGIN · Spanne,
/// uv_max + UV_MARGIN · Spanne]` verwirft der Shader und nimmt das interpolierte `(u, v)`.
pub const UV_MARGIN: f32 = 1e-3;

/// Newton-Schritte je Pixel von der interpolierten Lage zum nächsten Flächenpunkt. Einer
/// reicht nicht, wo sich das Maß der Parameter über ein Dreieck stark ändert (Kegelstumpf,
/// Ringe am Pol); zwei drücken den Fehler überall unter 1e-4 rad. Steht gleichlautend in
/// `surface_eval.wgsl`.
pub const NEWTON_STEPS: u32 = 2;

/// Grenzwert-Regel an entarteten NURBS-Punkten (Pol, Winkeltest): Die Normale kommt aus den
/// Ableitungen am Pol (`±S_uv × S_v`), die Krümmung wertet der Shader um `LIMIT_STEP` des Wegs
/// zur Mitte des uv-Bereichs verschoben aus; erst wenn das scheitert, gilt die Netznormale bzw.
/// grau. Gleich `planora_kernel::curvature::LIMIT_STEP`; steht gleichlautend in
/// `surface_eval.wgsl`.
pub const LIMIT_STEP: f32 = 1e-2;

/// Größter Winkel (rad), um den die Grenz-Normalen längs einer Pollinie voneinander abweichen
/// dürfen; darüber laufen sie auseinander (Spitze eines NURBS-Kegels), es gibt keinen Grenzwert:
/// Netznormale und grau. Gleich `planora_kernel::curvature::LIMIT_NORMAL_SPREAD`; steht
/// gleichlautend in `surface_eval.wgsl`.
pub const LIMIT_NORMAL_SPREAD: f32 = 1e-3;

/// Breite der Eckenwert-Textur des Rückfalls ohne Speicherpuffer: Ecke `i` liegt bei
/// `(i % Breite, i / Breite)` (Geräte mit kleinerer `max_texture_dimension_2d` nehmen deren
/// Grenze).
pub const VERTEX_EVAL_WIDTH: u32 = 4096;

/// WGSL-Modul der exakten Flächenauswertung (Flächentabelle, Steuerpunkte, Knoten in Gruppe 1,
/// Bindungen 1–3); wird dem Analyse-Shader vorangestellt.
pub const SURFACE_EVAL_WGSL: &str = include_str!("surface_eval.wgsl");

/// Ersatz für [`SURFACE_EVAL_WGSL`] ohne Speicherpuffer (Geräte ohne Speicherpuffer im
/// Fragment-Shader): liest je Netzecke die exakten Werte ([`VertexEval`]) aus einer Textur
/// (Gruppe 1, Bindung 6) und interpoliert sie über das Dreieck.
pub const SURFACE_STUB_WGSL: &str = include_str!("surface_stub.wgsl");

/// Bindungsfreies WGSL-Modul vor Flächenmodul, Streifen und Analyse-Shader: `AnalysisParams`,
/// `CurvEval`, `SUBSAMPLE_OFFSETS`.
pub const ANALYSIS_PARAMS_WGSL: &str = include_str!("analysis_params.wgsl");

/// WGSL-Modul der Zebra-Streifen (bindungsfrei): `stripe_reflect`, `stripe_coordinate`,
/// `stripe_band`, `stripe_value`. Die Formel steht nur dort, nicht als CPU-Zwilling.
pub const STRIPES_WGSL: &str = include_str!("stripes.wgsl");

/// WGSL-Modul der Krümmungsfarben (bindungsfrei, hinter dem Flächenmodul): Palette,
/// `gauss_c`, `curvature_rgb` und `curvature_pixel` (hohe Qualität über `SUBSAMPLE_OFFSETS`).
pub const CURVATURE_WGSL: &str = include_str!("curvature.wgsl");

/// WGSL-Modul der Entformschräge (bindungsfrei, hinter dem Flächenmodul): Zonenfarben,
/// `draft_angle`, `draft_rgb` und `draft_pixel` (hohe Qualität über `SUBSAMPLE_OFFSETS`).
pub const DRAFT_WGSL: &str = include_str!("draft.wgsl");

/// Zugänglichkeit: `access_visible` und `access_pixel` gegen die Tiefenkarten
/// ([`crate::access_map`]), Bindungen 4 und 5 der Gruppe 1.
pub const ACCESS_WGSL: &str = include_str!("access.wgsl");

/// Gemeinsamer Teil der Analyse-Pipelines (`vs_analysis`, `analysed_rgb`, `ANALYSIS_LIGHT`,
/// Parameter in Gruppe 1, Bindung 0); `fs_analysis` steht je Gruppe in
/// [`analysis_fragment_wgsl`].
pub const ANALYSIS_WGSL: &str = include_str!("analysis.wgsl");

/// Zahl der Analysearten = Modusstufen in [`AnalysisParams::mode`]`[0]` (0 Zebra, 1–4
/// Krümmung, 5 Entformschräge, 6 Zugänglichkeit).
pub const ANALYSIS_KINDS: usize = 7;

/// Zahl der Pipeline-Gruppen ([`AnalysisGroup`]).
pub const ANALYSIS_GROUPS: usize = 4;

/// Pipeline-Gruppe der Analyse: je Gruppe eine eigene Pipeline aus eigener, gekürzter Quelle
/// ([`analysis_group_source`]), im Hintergrund nacheinander gebaut. Die vier Krümmungsarten
/// teilen sich eine Pipeline (getrennt kostete jede kalt über 30 s, TP 10 Rest Task 3).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AnalysisGroup {
    /// Stufe 0.
    Zebra,
    /// Stufen 1–4 (Gauß, Minimum, Maximum, Minimalradius), Verzweigung nach `p.mode.x`.
    Curvature,
    /// Stufe 5.
    Draft,
    /// Stufe 6, mit dem Tiefendurchgang der Zugänglichkeit.
    Access,
}

impl AnalysisGroup {
    /// Alle Gruppen in der Reihenfolge von [`AnalysisGroup::index`].
    pub const ALL: [AnalysisGroup; ANALYSIS_GROUPS] = [
        AnalysisGroup::Zebra,
        AnalysisGroup::Curvature,
        AnalysisGroup::Draft,
        AnalysisGroup::Access,
    ];

    /// Bau-Reihenfolge nach den gewünschten Arten ([`next_analysis_group`]): die billigen
    /// zuerst, die Krümmung (kalt rund 35 s) zuletzt.
    pub const BUILD_ORDER: [AnalysisGroup; ANALYSIS_GROUPS] = [
        AnalysisGroup::Zebra,
        AnalysisGroup::Access,
        AnalysisGroup::Draft,
        AnalysisGroup::Curvature,
    ];

    /// Platz in [`AnalysisGroup::ALL`] (und in Feldern je Gruppe).
    pub fn index(self) -> usize {
        self as usize
    }

    /// Gruppe der Modusstufe `kind`; unbekannte Stufen zeichnet die Krümmung grau.
    pub fn of_kind(kind: u32) -> AnalysisGroup {
        match kind {
            0 => AnalysisGroup::Zebra,
            5 => AnalysisGroup::Draft,
            6 => AnalysisGroup::Access,
            _ => AnalysisGroup::Curvature,
        }
    }

    /// Gruppe des Werts `mode[0]` mit den Schwellen des Shaders (`< 0.5` Zebra, `< 4.5`
    /// Krümmung, `< 5.5` Entformschräge, `< 6.5` Zugänglichkeit).
    pub fn of_mode(mode: f32) -> AnalysisGroup {
        AnalysisGroup::of_kind(kind_of_mode(mode))
    }

    /// Englischer Name (Protokoll, Messung).
    pub fn name(self) -> &'static str {
        match self {
            AnalysisGroup::Zebra => "zebra",
            AnalysisGroup::Curvature => "curvature",
            AnalysisGroup::Draft => "draft",
            AnalysisGroup::Access => "access",
        }
    }
}

/// Modusstufe des Werts `mode[0]`: gerundet wie die Schwellen des Shaders (`x.5` gehört zur
/// höheren Stufe), negative Werte sind Zebra.
pub fn kind_of_mode(mode: f32) -> u32 {
    // `as` sättigt: NaN wird 0, sehr große Werte `u32::MAX` (Krümmung, grau).
    (mode.max(0.0) + 0.5).floor() as u32
}

/// Nächste zu bauende Gruppe: zuerst die der gewünschten Arten `preferred` (Modusstufen, in
/// ihrer Reihenfolge), dann [`AnalysisGroup::BUILD_ORDER`]; `built` je Gruppe
/// ([`AnalysisGroup::index`]). `None`, wenn alle gebaut sind.
pub fn next_analysis_group(
    preferred: &[u32],
    built: &[bool; ANALYSIS_GROUPS],
) -> Option<AnalysisGroup> {
    preferred
        .iter()
        .map(|&kind| AnalysisGroup::of_kind(kind))
        .chain(AnalysisGroup::BUILD_ORDER)
        .find(|g| !built[g.index()])
}

/// Ein Körper (oder mehrere) im gemeinsamen Analysepuffer: Indexbereich, Platz im
/// Parameterfeld und die Körper als Bereich in [`AnalysisData::bodies`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AnalysisBodyDraw {
    pub indices: std::ops::Range<u32>,
    pub slot: u32,
    pub bodies: std::ops::Range<usize>,
}

/// Je Körper von `data` sein Indexbereich (aus [`AnalysisData::body_ends`]) und sein Platz (der
/// Eckpunkt seines ersten Index). Ohne passende `body_ends` (von Hand gebaute Daten) ein
/// Eintrag für den ganzen Puffer mit dem Platz des ersten Eckpunkts.
pub fn analysis_body_draws(data: &AnalysisData) -> Vec<AnalysisBodyDraw> {
    let index_count = u32::try_from(data.indices.len()).unwrap_or(u32::MAX);
    let at = |i: usize| u32::try_from(i).unwrap_or(u32::MAX).min(index_count);
    let slot_at = |first: u32| {
        data.indices
            .get(first as usize)
            .and_then(|&v| data.vertices.get(v as usize))
            .map_or(0, |v| v.slot)
    };
    if data.body_ends.len() != data.bodies.len() {
        if data.bodies.is_empty() {
            return Vec::new();
        }
        return vec![AnalysisBodyDraw {
            indices: 0..index_count,
            slot: slot_at(0),
            bodies: 0..data.bodies.len(),
        }];
    }
    let mut start = 0;
    data.body_ends
        .iter()
        .enumerate()
        .map(|(i, ends)| {
            let end = at(ends.indices).max(start);
            let draw = AnalysisBodyDraw {
                indices: start..end,
                slot: slot_at(start),
                bodies: i..i + 1,
            };
            start = end;
            draw
        })
        .collect()
}

/// `fs_analysis` der Gruppe `group` (eigene Datei je Gruppe).
pub fn analysis_fragment_wgsl(group: AnalysisGroup) -> &'static str {
    match group {
        AnalysisGroup::Zebra => include_str!("analysis_zebra.wgsl"),
        AnalysisGroup::Curvature => include_str!("analysis_curvature.wgsl"),
        AnalysisGroup::Draft => include_str!("analysis_draft.wgsl"),
        AnalysisGroup::Access => include_str!("analysis_access.wgsl"),
    }
}

/// Art der Analyse in [`AnalysisParams::mode`]`[0]`.
pub const ANALYSIS_ZEBRA: f32 = 0.0;
/// Krümmungskarte Gauß: `mode = [1, Bänder 0/1, gauss_factor, Deckkraft]`.
pub const ANALYSIS_GAUSS: f32 = 1.0;
/// Krümmungskarte Hauptkrümmung Minimum: `mode = [2, 0, Grenze in 1/mm, Deckkraft]`.
pub const ANALYSIS_PRINCIPAL_MIN: f32 = 2.0;
/// Krümmungskarte Hauptkrümmung Maximum: `mode = [3, 0, Grenze in 1/mm, Deckkraft]`.
pub const ANALYSIS_PRINCIPAL_MAX: f32 = 3.0;
/// Minimalradius: `mode = [4, 1/Minimalradius, 1/Werkzeugradius, Deckkraft]` (1/mm).
pub const ANALYSIS_MIN_RADIUS: f32 = 4.0;
/// Entformschräge: `mode = [5, Toleranzzone 0/1, 0, Deckkraft]`, `eye = [Start, Stopp,
/// Toleranz-Start, Toleranz-Stopp]` (Grad), `right` = Entformrichtung (siehe
/// [`AnalysisParams::draft`]).
pub const ANALYSIS_DRAFT: f32 = 5.0;
/// Zugänglichkeit: `mode = [6, Ebene A, Ebene B, Deckkraft]` mit Ebenen 0..3 der Tiefenkarten,
/// −1 = keine (siehe [`AnalysisParams::access`]).
pub const ANALYSIS_ACCESS: f32 = 6.0;

/// Farben der Krümmungskarte (sRGB) von `c = −1` nach `c = +1`: violett, indigo, blau, grün,
/// gelb, orange, rot. Glatt: Stützstellen bei `c = −1 + i/3`; Bänder: 7 gleich breite Stufen.
/// Hauptkrümmung und Minimalradius nutzen grün (3), gelb (4) und rot (6). Steht gleichlautend
/// in `curvature.wgsl` (Test `colors_match_cpu`).
pub const CURVATURE_PALETTE: [[f32; 3]; 7] = [
    [0.55, 0.15, 0.75],
    [0.30, 0.20, 0.70],
    [0.10, 0.40, 0.90],
    [0.10, 0.70, 0.20],
    [0.95, 0.85, 0.10],
    [0.95, 0.50, 0.10],
    [0.90, 0.10, 0.10],
];

/// Farbe entarteter oder nicht auswertbarer Punkte (Kegelspitze, Torus auf der Achse,
/// Netzflächen); NURBS-Pole nehmen den Grenzwert.
pub const CURVATURE_GREY: [f32; 3] = [0.5, 0.5, 0.5];

/// Anteil der Beleuchtung an der Analysefarbe: `mix(farbe, lit(farbe, …), ANALYSIS_LIGHT)`
/// (`analysed_rgb` in `analysis.wgsl`).
pub const ANALYSIS_LIGHT: f32 = 0.5;

/// Farbe scharfer Kanten beim Minimalradius (Linienliste, RGBA).
pub const SHARP_EDGE_COLOR: [f32; 4] = [0.90, 0.10, 0.10, 1.0];

/// Plätze im Uniform-Feld der Parameter (`array<AnalysisParams, 32>` in `analysis.wgsl`):
/// 32 · 96 Byte bleiben unter den 16 KiB, die jedes Gerät für einen Uniform-Puffer zusagt.
pub const MAX_ANALYSIS_SLOTS: usize = 32;

/// Genaue Normalen brauchen drei Speicherpuffer im Fragment-Shader (Flächentabelle,
/// Steuerpunkte, Knoten): genug bewilligte Speicherpuffer je Stufe und Speicherpuffer im
/// Fragment-Shader überhaupt (`DownlevelFlags::FRAGMENT_STORAGE`).
pub fn exact_normals_supported(
    max_storage_buffers_per_shader_stage: u32,
    fragment_storage: bool,
) -> bool {
    max_storage_buffers_per_shader_stage >= 3 && fragment_storage
}

/// [`exact_normals_supported`] für ein Gerät: maßgeblich sind die Grenzen, die das Gerät
/// bewilligt hat (nicht die höheren des Adapters), dazu die Downlevel-Fähigkeiten des Adapters.
pub fn exact_from(adapter: &wgpu::Adapter, device: &wgpu::Device) -> bool {
    exact_normals_supported(
        device.limits().max_storage_buffers_per_shader_stage,
        adapter
            .get_downlevel_capabilities()
            .flags
            .contains(wgpu::DownlevelFlags::FRAGMENT_STORAGE),
    )
}

/// WGSL-Quelle der Pipeline-Gruppe `group`: gemeinsame Teile, Parameter, Flächenauswertung
/// (`exact`: mit Speicherpuffern, sonst Ersatz mit Eckenwert-Textur), nur das Modul der Gruppe
/// (Streifen, Krümmungsfarben, Entformschräge oder Zugänglichkeit), der gemeinsame Teil der
/// Pipeline und `fs_analysis` der Gruppe. Jede Konstante steht in genau einem Modul.
pub fn analysis_group_source(group: AnalysisGroup, exact: bool) -> String {
    let surface = if exact {
        SURFACE_EVAL_WGSL
    } else {
        SURFACE_STUB_WGSL
    };
    let module = match group {
        AnalysisGroup::Zebra => STRIPES_WGSL,
        AnalysisGroup::Curvature => CURVATURE_WGSL,
        AnalysisGroup::Draft => DRAFT_WGSL,
        AnalysisGroup::Access => ACCESS_WGSL,
    };
    let fragment = analysis_fragment_wgsl(group);
    format!(
        "{}\n{ANALYSIS_PARAMS_WGSL}\n{surface}\n{module}\n{ANALYSIS_WGSL}\n{fragment}",
        crate::gpu::COMMON_WGSL
    )
}

/// Streifenbasis: Augenpunkt und Achsen rechts, oben, nach hinten (Welt). Ohne „fixieren“ die
/// aktuelle Kamera, mit „fixieren“ die beim Ankreuzen gespeicherte (Spec Zebra, Darstellung
/// der Streifen).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StripeFrame {
    pub eye: Vec3,
    pub right: Vec3,
    pub up: Vec3,
    pub back: Vec3,
}

impl StripeFrame {
    /// Basis der Kamera: Zeilen 0–2 der Blickmatrix und der Augenpunkt (bei Parallelprojektion
    /// weit entlang der Blickachse, [`OrbitCamera::shading_eye`]).
    pub fn from_camera(cam: &OrbitCamera) -> StripeFrame {
        let view = cam.view();
        StripeFrame {
            eye: cam.shading_eye(),
            right: view.row(0).truncate(),
            up: view.row(1).truncate(),
            back: view.row(2).truncate(),
        }
    }
}

/// Streifenbasis für das Bild: die fixierte, sonst die der aktuellen Kamera.
pub fn stripe_frame(fixed: Option<StripeFrame>, camera: &OrbitCamera) -> StripeFrame {
    fixed.unwrap_or_else(|| StripeFrame::from_camera(camera))
}

/// Richtung der Streifen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StripeDirection {
    /// Am Winkel der Spiegelrichtung um die Oben-Achse.
    Vertical,
    /// Am Höhenwinkel der Spiegelrichtung.
    Horizontal,
}

/// Aussehen einer Zebra-Analyse für ein Bild.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ZebraLook {
    pub direction: StripeDirection,
    /// Streifenpaare über die volle Umdrehung (senkrecht) bzw. den halben Kreis (waagerecht).
    pub repetitions: u32,
    /// 0..1; 1 = nur Streifen.
    pub opacity: f32,
    pub high_quality: bool,
    pub frame: StripeFrame,
}

/// Art einer Krümmungsanalyse samt ihren Werten (Grenzen in 1/mm, Radien in mm).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CurvatureMode {
    /// Gauß-Krümmung; `factor` = [`gauss_factor`] aus Bezugslänge und Skala.
    Gauss { bands: bool, factor: f32 },
    /// Kleinerer Betrag der Hauptkrümmungen, rot ab `limit`.
    PrincipalMin { limit: f32 },
    /// Größerer Betrag der Hauptkrümmungen, rot ab `limit`.
    PrincipalMax { limit: f32 },
    /// Minimalradius: rot unter `min_radius`, gelb unter `tool_radius`, sonst grün.
    MinRadius { min_radius: f32, tool_radius: f32 },
}

/// Aussehen einer Krümmungs- oder Minimalradius-Analyse für ein Bild.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CurvatureLook {
    pub mode: CurvatureMode,
    /// 0..1; 1 = nur Analysefarbe.
    pub opacity: f32,
    /// Mittel über 4 Unterpunkte je Pixel (nicht beim Minimalradius).
    pub high_quality: bool,
}

/// Aussehen einer Entformschrägen-Analyse für ein Bild. Winkel in Grad mit
/// `−90 ≤ angle_neg ≤ 0 ≤ angle_pos ≤ 90`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DraftLook {
    /// Entformrichtung als Einheitsvektor (Umkehrung schon angewandt).
    pub direction: Vec3,
    /// Start (≤ 0): darunter keine rote Zone mehr.
    pub angle_neg: f32,
    /// Stopp (≥ 0): darüber keine rote Zone mehr.
    pub angle_pos: f32,
    /// Toleranzzone `(Toleranz-Start, Toleranz-Stopp)`; `None` = aus (kein Gelb, kein Türkis).
    pub tolerance: Option<(f32, f32)>,
    /// 0..1; 1 = nur Analysefarbe.
    pub opacity: f32,
    /// Mittel über 4 Unterpunkte je Pixel.
    pub high_quality: bool,
}

/// Aussehen einer Zugänglichkeitsanalyse für ein Bild: Ebenen A und B der Tiefenkarten
/// (0..3, −1 = keine) und Deckkraft 0..1. Beide −1: grau.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AccessLook {
    pub layers: [i32; 2],
    pub opacity: f32,
}

/// Zonenfarben der Entformschräge (sRGB), je Zone Farbe 1 (t = 0) und Farbe 2 (t = 1). Steht
/// gleichlautend in `draft.wgsl` (Test `draft_gpu_matches_cpu`).
const DRAFT_GREEN: [[f32; 3]; 2] = [[0.55, 0.85, 0.45], [0.10, 0.55, 0.15]];
const DRAFT_YELLOW: [[f32; 3]; 2] = [[1.00, 0.90, 0.20], [0.80, 0.80, 0.10]];
const DRAFT_RED: [[f32; 3]; 2] = [[0.65, 0.05, 0.05], [0.95, 0.35, 0.30]];
const DRAFT_CYAN: [[f32; 3]; 2] = [[0.25, 0.90, 0.95], [0.10, 0.70, 0.85]];
const DRAFT_BLUE: [[f32; 3]; 2] = [[0.45, 0.60, 0.95], [0.10, 0.20, 0.70]];

/// Anteil `t` von `x` zwischen `from` (t = 0) und `to` (t = 1), auf [0, 1] geklemmt; Zone ohne
/// Breite: 0 (Farbe 1). Wie `draft_t` in `draft.wgsl`.
fn draft_t(x: f32, from: f32, to: f32) -> f32 {
    let width = to - from;
    if width == 0.0 {
        return 0.0;
    }
    ((x - from) / width).clamp(0.0, 1.0)
}

fn draft_mix(zone: [[f32; 3]; 2], t: f32) -> [f32; 3] {
    let [a, b] = zone;
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

/// Farbe der Entformschräge zum Winkel `alpha_deg` (CPU-Zwilling von `draft_rgb` in
/// `draft.wgsl`). Grenzen: α ≥ Toleranz-Stopp grün, α ≥ Stopp gelb, α ≤ Toleranz-Start blau,
/// α ≤ Start türkis, dazwischen rot (dunkel bei 0, hell an Start und Stopp). Ohne Toleranzzone
/// gelten Start und Stopp als Toleranzgrenzen; bei Start = 0 = Stopp gehört 0 zur positiven
/// Seite.
pub fn draft_rgb_cpu(alpha_deg: f32, look: &DraftLook) -> [f32; 3] {
    let (start, stop) = (look.angle_neg, look.angle_pos);
    let (tol_start, tol_stop) = look.tolerance.unwrap_or((start, stop));
    let a = alpha_deg;
    if a >= tol_stop {
        draft_mix(DRAFT_GREEN, draft_t(a, tol_stop, 90.0))
    } else if a >= stop {
        draft_mix(DRAFT_YELLOW, draft_t(a, stop, tol_stop))
    } else if a <= tol_start {
        draft_mix(DRAFT_BLUE, draft_t(a, tol_start, -90.0))
    } else if a <= start {
        draft_mix(DRAFT_CYAN, draft_t(a, start, tol_start))
    } else if a > 0.0 {
        draft_mix(DRAFT_RED, draft_t(a, 0.0, stop))
    } else {
        draft_mix(DRAFT_RED, draft_t(a, 0.0, start))
    }
}

/// Faktor der Gauß-Krümmung: `L² · 10^((Skala − 50) / 25)` mit der Bezugslänge `L` (mm,
/// Raumdiagonale der Körper); `c = (2/π) · atan(K · Faktor)`. In `f64` gerechnet.
pub fn gauss_factor(reference_length: f64, scale: u32) -> f32 {
    let exponent = (scale as f64 - 50.0) / 25.0;
    (reference_length * reference_length * 10f64.powf(exponent)) as f32
}

/// Parameter einer Analyse für einen Platz im Uniform-Feld (96 Byte, Lage wie
/// `struct AnalysisParams` in `analysis_params.wgsl`). `mode = [Art, a, b, Deckkraft]`
/// (Zebra: `a` = Richtung 0/1, `b` = Wiederholungen; Krümmung siehe [`AnalysisParams::curvature`]),
/// `flags = [hohe Qualität 0/1, 0, 0, 0]`, `eye` mit `w = 1`, Achsen mit `w = 0`.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct AnalysisParams {
    pub mode: [f32; 4],
    pub flags: [f32; 4],
    pub eye: [f32; 4],
    pub right: [f32; 4],
    pub up: [f32; 4],
    pub back: [f32; 4],
}

impl AnalysisParams {
    pub fn zebra(look: &ZebraLook) -> AnalysisParams {
        let direction = match look.direction {
            StripeDirection::Vertical => 0.0,
            StripeDirection::Horizontal => 1.0,
        };
        let f = &look.frame;
        AnalysisParams {
            mode: [
                ANALYSIS_ZEBRA,
                direction,
                look.repetitions as f32,
                look.opacity,
            ],
            flags: [if look.high_quality { 1.0 } else { 0.0 }, 0.0, 0.0, 0.0],
            eye: f.eye.extend(1.0).to_array(),
            right: f.right.extend(0.0).to_array(),
            up: f.up.extend(0.0).to_array(),
            back: f.back.extend(0.0).to_array(),
        }
    }

    /// Krümmungskarte oder Minimalradius: `mode = [Art, a, b, Deckkraft]` mit Gauß
    /// `[1, Bänder 0/1, Faktor]`, Minimum/Maximum `[2|3, 0, Grenze]`, Minimalradius
    /// `[4, 1/Minimalradius, 1/Werkzeugradius]` (ohne hohe Qualität); Streifenbasis leer.
    pub fn curvature(look: &CurvatureLook) -> AnalysisParams {
        let (kind, a, b) = match look.mode {
            CurvatureMode::Gauss { bands, factor } => {
                (ANALYSIS_GAUSS, if bands { 1.0 } else { 0.0 }, factor)
            }
            CurvatureMode::PrincipalMin { limit } => (ANALYSIS_PRINCIPAL_MIN, 0.0, limit),
            CurvatureMode::PrincipalMax { limit } => (ANALYSIS_PRINCIPAL_MAX, 0.0, limit),
            CurvatureMode::MinRadius {
                min_radius,
                tool_radius,
            } => (ANALYSIS_MIN_RADIUS, 1.0 / min_radius, 1.0 / tool_radius),
        };
        let high_quality =
            look.high_quality && !matches!(look.mode, CurvatureMode::MinRadius { .. });
        AnalysisParams {
            mode: [kind, a, b, look.opacity],
            flags: [if high_quality { 1.0 } else { 0.0 }, 0.0, 0.0, 0.0],
            ..AnalysisParams::zeroed()
        }
    }

    /// Entformschräge: `mode = [5, Toleranzzone 0/1, 0, Deckkraft]`, `flags = [hohe Qualität
    /// 0/1, 0, 0, 0]`, `eye = [Start, Stopp, Toleranz-Start, Toleranz-Stopp]` in Grad (ohne
    /// Toleranzzone tragen die Toleranzfelder Start und Stopp), `right = [d, 0]`.
    pub fn draft(look: &DraftLook) -> AnalysisParams {
        let (start, stop) = (look.angle_neg, look.angle_pos);
        let (tol_start, tol_stop) = look.tolerance.unwrap_or((start, stop));
        AnalysisParams {
            mode: [
                ANALYSIS_DRAFT,
                if look.tolerance.is_some() { 1.0 } else { 0.0 },
                0.0,
                look.opacity,
            ],
            flags: [if look.high_quality { 1.0 } else { 0.0 }, 0.0, 0.0, 0.0],
            eye: [start, stop, tol_start, tol_stop],
            right: look.direction.extend(0.0).to_array(),
            ..AnalysisParams::zeroed()
        }
    }

    /// Zugänglichkeit: `mode = [6, Ebene A, Ebene B, Deckkraft]` (−1 = keine Ebene), sonst 0.
    pub fn access(look: &AccessLook) -> AnalysisParams {
        AnalysisParams {
            mode: [
                ANALYSIS_ACCESS,
                look.layers[0] as f32,
                look.layers[1] as f32,
                look.opacity,
            ],
            ..AnalysisParams::zeroed()
        }
    }
}

/// Bit in `GpuFace::nurbs[3]`: geschlossen (periodisch) in u bzw. v.
const PERIODIC_U: u32 = 1;
const PERIODIC_V: u32 = 2;

/// Eine Zeile der Flächentabelle (128 Byte, Speicherpuffer im Shader).
///
/// Analytische Flächen: `origin/x/y/z` = Flächenrahmen (`w` = 0); `a`, `b`: Zylinder und Kugel
/// `radius`; Kegel `radius`, `slope`; Torus `major`, `minor`. Elliptische Zylinder und Kegel sind
/// die runde Zeile mit der großen Halbachse, `y` mal Achsenverhältnis `k` und `y.w = 1/k² − 1`
/// (rund: 0). NURBS: `a` = Pol-Maß des Kernels
/// (`planora_kernel::curvature::pole_scale`), `origin` = Mitte des Hüllquaders der
/// Steuerpunkte, `x/y/z` = Weltachsen, `nurbs = [Steuerpunkt-Offset,
/// Knoten-u-Offset, Knoten-v-Offset, Bits (1 = periodisch u, 2 = periodisch v)]`,
/// `nurbs_dims = [grad_u, grad_v, nu, nv]`. `uv_min`/`uv_max`: Bereich der Flächenparameter der
/// Netzpunkte (bei NURBS um den ersten Knoten verschoben).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct GpuFace {
    pub kind: u32,
    /// +1 bei `same_sense`, sonst −1.
    pub sign: f32,
    pub a: f32,
    pub b: f32,
    pub origin: [f32; 4],
    pub x: [f32; 4],
    pub y: [f32; 4],
    pub z: [f32; 4],
    pub uv_min: [f32; 2],
    pub uv_max: [f32; 2],
    pub nurbs: [u32; 4],
    pub nurbs_dims: [u32; 4],
}

/// Eckpunkt der Analyse-Pipeline (80 Byte). Nur als Eckpunktpuffer gedacht: in einem
/// Speicherpuffer hätten die `vec3`-Felder in WGSL eine andere Ausrichtung (16 Byte).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct AnalysisVertex {
    pub position: [f32; 3],
    /// Netznormale (Rückfall des Shaders).
    pub normal: [f32; 3],
    /// Flächenparameter (bei NURBS um den ersten Knoten verschoben).
    pub uv: [f32; 2],
    /// Aussehen des Körpers ohne Hervorhebung.
    pub color: [f32; 4],
    /// Auswahl-/Hover-Farbe mit `a = 0.5`, sonst `[0; 4]`.
    pub tint: [f32; 4],
    pub gloss: f32,
    /// Zeile in [`AnalysisData::faces`].
    pub face: u32,
    /// Platz der Analyse (Parameter im Uniform-Feld).
    pub slot: u32,
    pub _pad: u32,
}

/// Exakte Werte einer Netzecke für den Rückfall ohne Speicherpuffer: nach außen zeigende
/// Normale (Grenzwert an Polen, `[0; 3]` ohne Grenzwert: dann die Netznormale) und die
/// Hauptkrümmungen nach außen (`k1 ≥ k2`, NaN an entarteten Stellen ohne Grenzwert: grau).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct VertexEval {
    pub normal: [f32; 3],
    pub k1: f32,
    pub k2: f32,
}

impl VertexEval {
    /// Ecke ohne Wert (Rand eines Netzkörpers, fehlende Fläche): Netznormale, grau.
    pub const NONE: VertexEval = VertexEval {
        normal: [0.0; 3],
        k1: f32::NAN,
        k2: f32::NAN,
    };

    /// Diskrete Hauptkrümmungen einer Netzkörper-Ecke (P3-14): Netznormale, `k1`, `k2`.
    pub fn mesh((k1, k2): (f32, f32)) -> VertexEval {
        VertexEval {
            normal: [0.0; 3],
            k1,
            k2,
        }
    }

    /// Exakte Werte der Fläche `face` am Kernel-Parameter `uv`: Normale über
    /// [`limit_normal`], Krümmung über `Face::curvature` (an NURBS-Polen der Grenzwert).
    pub fn of(face: &Face, uv: DVec2) -> VertexEval {
        let sign = if face.same_sense { 1.0 } else { -1.0 };
        let normal = limit_normal(&face.surface, uv.x, uv.y)
            .filter(|n| n.is_finite() && *n != DVec3::ZERO)
            .map_or([0.0; 3], |n| f3(n * sign));
        let c = face.curvature(uv.x, uv.y);
        let (k1, k2) = if c.is_finite() {
            (c.k1 as f32, c.k2 as f32)
        } else {
            (f32::NAN, f32::NAN)
        };
        VertexEval { normal, k1, k2 }
    }
}

/// Grenzen für NURBS auf der Grafikkarte; darüber läuft die Fläche mit [`FACE_MESH`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AnalysisLimits {
    /// Höchster Grad je Richtung.
    pub max_degree: usize,
    /// Höchstzahl Steuerpunkte je Fläche.
    pub max_face_controls: usize,
    /// Höchstzahl Steuerpunkte aller Flächen zusammen.
    pub max_total_controls: usize,
    /// Höchstzahl Knoten aller Flächen zusammen.
    pub max_total_knots: usize,
    /// Rückfall ohne Speicherpuffer (`exact == false` in `GpuScene::new`): je Netzecke die
    /// exakten Werte ([`VertexEval`]) mitbauen. Sonst bleibt [`AnalysisData::vertex_evals`] leer.
    /// Dann gibt es auch keine Speicherpuffer, die [`plan_upload`] prüfen müsste.
    pub vertex_evals: bool,
    /// Größter Puffer des Geräts in Byte (`wgpu::Limits::max_buffer_size`) für
    /// [`plan_upload`]; ohne Gerät unbegrenzt.
    pub max_buffer_size: u64,
    /// Größte Bindung eines Speicherpuffers in Byte
    /// (`wgpu::Limits::max_storage_buffer_binding_size`); ohne Gerät unbegrenzt.
    pub max_storage_binding: u64,
    /// Größte Kantenlänge einer 2D-Textur (`wgpu::Limits::max_texture_dimension_2d`): die
    /// Eckenwert-Textur des Rückfalls ([`crate::gpu::vertex_eval_size`]) muss darunter passen;
    /// ohne Gerät unbegrenzt.
    pub max_texture_dimension_2d: u32,
}

impl Default for AnalysisLimits {
    /// Die festen Grenzen ohne Gerät (vor TP 10 Paket 3 die einzigen), Puffer unbegrenzt.
    fn default() -> Self {
        Self {
            max_degree: MAX_GPU_DEGREE,
            max_face_controls: 65_536,
            max_total_controls: 4_194_304,
            max_total_knots: 1_048_576,
            vertex_evals: false,
            max_buffer_size: u64::MAX,
            max_storage_binding: u64::MAX,
            max_texture_dimension_2d: u32::MAX,
        }
    }
}

impl AnalysisLimits {
    /// Grenzen für das Gerät mit `limits` (TP 10 Paket 3, P3-4): Steuerpunkte und Knoten doppelt
    /// so viele wie ohne Gerät, wenn die doppelten Speicherpuffer (Steuerpunkte `vec4<f32>`,
    /// Knoten `f32`) nach [`crate::gpu::analysis_fits`] auf das Gerät passen; sonst die festen
    /// Werte. Die Puffergrenzen des Geräts kommen für [`plan_upload`] mit.
    pub fn for_device(limits: &wgpu::Limits) -> AnalysisLimits {
        let base = AnalysisLimits {
            max_buffer_size: limits.max_buffer_size,
            max_storage_binding: limits.max_storage_buffer_binding_size,
            max_texture_dimension_2d: limits.max_texture_dimension_2d,
            ..AnalysisLimits::default()
        };
        let doubled = AnalysisLimits {
            max_face_controls: base.max_face_controls * 2,
            max_total_controls: base.max_total_controls * 2,
            max_total_knots: base.max_total_knots * 2,
            ..base
        };
        let storage = [
            doubled.max_total_controls * std::mem::size_of::<[f32; 4]>(),
            doubled.max_total_knots * std::mem::size_of::<f32>(),
        ];
        if crate::gpu::analysis_fits(
            0,
            0,
            &storage,
            base.max_buffer_size,
            base.max_storage_binding,
        ) {
            doubled
        } else {
            base
        }
    }
}

/// Pufferenden nach einem Körper ([`AnalysisData::body_ends`]): Längen von `vertices`,
/// `indices`, `faces`, `controls`, `knots`, `vertex_copies` und `over_limit_faces`, nachdem
/// der Körper angehängt ist.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BufferEnds {
    pub vertices: usize,
    pub indices: usize,
    pub faces: usize,
    pub controls: usize,
    pub knots: usize,
    pub copies: usize,
    pub over_limit: usize,
}

/// Was von einer Analyse auf die Grafikkarte kommt ([`plan_upload`]): die Körper, die passen
/// (in der Reihenfolge des Baus), die übrigen (zu groß, normal gezeichnet) und die Flächen der
/// hochgeladenen Körper, die über den NURBS-Grenzen mit der Netznormale rechnen (Körper,
/// Fläche).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UploadReport {
    pub uploaded: Vec<usize>,
    pub too_large: Vec<usize>,
    pub over_limit_faces: Vec<(usize, Id<Face>)>,
}

impl AnalysisData {
    /// Byte der Puffer, wenn die ersten Körper bis `ends` hochkommen: Eckpunkte, Indizes und
    /// (mit `storage`) die drei Speicherpuffer, leere als 16-Byte-Platzhalter wie beim
    /// Hochladen.
    fn bytes_until(ends: &BufferEnds, storage: bool) -> (usize, usize, Vec<usize>) {
        let vertices = ends
            .vertices
            .saturating_mul(std::mem::size_of::<AnalysisVertex>());
        let indices = ends.indices.saturating_mul(std::mem::size_of::<u32>());
        let placeholder = |b: usize| if b == 0 { 16 } else { b };
        let storages = if storage {
            vec![
                placeholder(ends.faces.saturating_mul(std::mem::size_of::<GpuFace>())),
                placeholder(
                    ends.controls
                        .saturating_mul(std::mem::size_of::<[f32; 4]>()),
                ),
                placeholder(ends.knots.saturating_mul(std::mem::size_of::<f32>())),
            ]
        } else {
            Vec::new()
        };
        (vertices, indices, storages)
    }

    /// Behält nur die ersten `n` Körper (ein Anfang aller Puffer, [`BufferEnds`]); die
    /// Rückfall-Textur (`vertex_evals`) bleibt so Ecke für Ecke bei ihren Eckpunkten.
    pub fn keep_bodies(&mut self, n: usize) {
        if n >= self.bodies.len() {
            return;
        }
        let ends = n
            .checked_sub(1)
            .map_or(BufferEnds::default(), |last| self.body_ends[last]);
        self.vertices.truncate(ends.vertices);
        self.indices.truncate(ends.indices);
        self.faces.truncate(ends.faces);
        self.controls.truncate(ends.controls);
        self.knots.truncate(ends.knots);
        self.vertex_copies.truncate(ends.copies);
        self.over_limit_faces.truncate(ends.over_limit);
        if !self.vertex_evals.is_empty() {
            self.vertex_evals.truncate(ends.vertices);
        }
        self.bodies.truncate(n);
        self.body_ends.truncate(n);
        self.body_fallbacks.truncate(n);
        self.fallback_faces = self.body_fallbacks.iter().map(|f| f.0).sum();
        self.pole_faces = self.body_fallbacks.iter().map(|f| f.1).sum();
    }
}

/// Plan des Hochladens (TP 10 Paket 3, P3-6): die Körper kommen in der Reihenfolge des Baus,
/// solange alle Puffer bis einschließlich des Körpers unter die Grenzen aus `limits` passen
/// ([`crate::gpu::analysis_fits`]); ab dem ersten, der nicht mehr passt, sind alle übrigen zu
/// groß. Speicherpuffer zählen nur ohne Rückfall (`limits.vertex_evals == false`); mit Rückfall
/// muss stattdessen die Eckenwert-Textur der Körper unter `limits.max_texture_dimension_2d`
/// passen, sonst würde sie grau.
pub fn plan_upload(data: &AnalysisData, limits: &AnalysisLimits) -> UploadReport {
    let storage = !limits.vertex_evals;
    let ok = |ends: &BufferEnds| {
        let (vertices, indices, storages) = AnalysisData::bytes_until(ends, storage);
        u32::try_from(ends.indices).is_ok()
            && (!limits.vertex_evals
                || crate::gpu::vertex_eval_size(ends.vertices, limits.max_texture_dimension_2d)
                    .is_some())
            && crate::gpu::analysis_fits(
                vertices,
                indices,
                &storages,
                limits.max_buffer_size,
                limits.max_storage_binding,
            )
    };
    // Ohne Enden je Körper (Puffer nicht aus `build_analysis`): alles oder nichts.
    let whole = BufferEnds {
        vertices: data.vertices.len(),
        indices: data.indices.len(),
        faces: data.faces.len(),
        controls: data.controls.len(),
        knots: data.knots.len(),
        copies: data.vertex_copies.len(),
        over_limit: data.over_limit_faces.len(),
    };
    let (fits, over_limit) = if data.body_ends.len() == data.bodies.len() {
        let fits = data.body_ends.iter().take_while(|e| ok(e)).count();
        let over = fits
            .checked_sub(1)
            .map_or(0, |last| data.body_ends[last].over_limit);
        (fits, over)
    } else if ok(&whole) {
        (data.bodies.len(), whole.over_limit)
    } else {
        (0, 0)
    };
    UploadReport {
        uploaded: data.bodies[..fits].to_vec(),
        too_large: data.bodies[fits..].to_vec(),
        over_limit_faces: data.over_limit_faces[..over_limit].to_vec(),
    }
}

/// Ein analysierter Körper: Index in der Körperliste, sein Netz, sein Körper (`None` bei
/// Netzkörpern) und der Platz seiner Analyse.
pub struct AnalysisBody<'a> {
    pub body: usize,
    pub mesh: &'a Mesh,
    pub solid: Option<&'a Solid>,
    pub slot: u32,
    /// Diskrete Krümmung des Netzes (nur Netzkörper, nur wenn die Ansicht sie braucht); `None`
    /// macht die Ecken ungültig grau, `build_analysis` rechnet sie nie selbst.
    pub curvature: Option<MeshCurvatures>,
}

/// Diskrete Hauptkrümmungen je Netzpunkt, geteilt zwischen Neubauten.
pub type MeshCurvatures = Arc<[Option<(f32, f32)>]>;

thread_local! {
    /// Zahl der Krümmungsberechnungen dieses Fadens (für Tests).
    static MESH_CURVATURE_RUNS: Cell<usize> = const { Cell::new(0) };
}

/// Wie oft dieser Faden bisher Netzkrümmungen gerechnet hat (für Tests).
#[doc(hidden)]
pub fn mesh_curvature_runs() -> usize {
    MESH_CURVATURE_RUNS.with(Cell::get)
}

/// Fertige Puffer der Analyse für die Grafikkarte.
#[derive(Clone, Debug, Default)]
pub struct AnalysisData {
    pub vertices: Vec<AnalysisVertex>,
    pub indices: Vec<u32>,
    pub faces: Vec<GpuFace>,
    /// Homogene Steuerpunkte `[w·(P − o), w]` aller NURBS-Flächen.
    pub controls: Vec<[f32; 4]>,
    /// Knoten aller NURBS-Flächen, je Richtung um den ersten Knoten verschoben.
    pub knots: Vec<f32>,
    /// Körperindizes, die die Analyse zeichnet (in der Reihenfolge der Puffer).
    pub bodies: Vec<usize>,
    /// Flächen mit [`FACE_MESH`] wegen der Grenzen (nicht wegen Netzkörpern).
    pub fallback_faces: usize,
    /// NURBS-Flächen, deren Kernel-Normale an mindestens einem ihrer Netzpunkte `DVec3::ZERO`
    /// ist; dort greift im Shader die Grenzwert-Regel ([`LIMIT_STEP`]), die Flächen sind nicht
    /// grau. Der Zähler bleibt für das Protokoll.
    pub pole_faces: usize,
    /// Je Eintrag in `bodies`: `(Rückfallflächen, Polflächen)` dieses Körpers (Summen:
    /// `fallback_faces`, `pole_faces`), damit die App sie je Analyseart meldet.
    pub body_fallbacks: Vec<(usize, usize)>,
    /// Kopien von Eckpunkten an einer Parameter-Entartung (Pol, Kegelspitze): `(Kopie,
    /// Original)` als Indizes in `vertices`. Je Dreieck eine Kopie mit dem mittleren `u` der
    /// beiden anderen Ecken; die Kopien eines Körpers folgen direkt auf seine Netzpunkte.
    pub vertex_copies: Vec<(u32, u32)>,
    /// Rückfall ohne Speicherpuffer: je Eintrag in `vertices` die exakten Werte (nur mit
    /// [`AnalysisLimits::vertex_evals`], sonst leer).
    pub vertex_evals: Vec<VertexEval>,
    /// Je Eintrag in `bodies`: die Pufferenden nach diesem Körper. Die Körper liegen
    /// nacheinander in allen Puffern, die ersten `n` Körper sind also ein Anfang jedes Puffers
    /// ([`AnalysisData::keep_bodies`], [`plan_upload`]).
    pub body_ends: Vec<BufferEnds>,
    /// NURBS-Flächen über den Grenzen aus [`AnalysisLimits`] (Grad, Steuerpunkte, Knoten), die
    /// mit der Netznormale rechnen: (Körperindex, Fläche), in der Reihenfolge des Baus.
    pub over_limit_faces: Vec<(usize, Id<Face>)>,
}

fn f4(v: DVec3) -> [f32; 4] {
    [v.x as f32, v.y as f32, v.z as f32, 0.0]
}

fn f3(v: DVec3) -> [f32; 3] {
    [v.x as f32, v.y as f32, v.z as f32]
}

fn f2(v: DVec2) -> [f32; 2] {
    [v.x as f32, v.y as f32]
}

/// Zeile ohne exakte Fläche: der Shader nimmt die Netznormale.
fn mesh_face(sign: f32, uv_bounds: (DVec2, DVec2)) -> GpuFace {
    GpuFace {
        kind: FACE_MESH,
        sign,
        uv_min: f2(uv_bounds.0),
        uv_max: f2(uv_bounds.1),
        ..GpuFace::zeroed()
    }
}

fn analytic_face(kind: u32, frame: &Frame, a: f64, b: f64, sign: f32) -> GpuFace {
    GpuFace {
        kind,
        sign,
        a: a as f32,
        b: b as f32,
        origin: f4(frame.origin),
        x: f4(frame.x),
        y: f4(frame.y),
        z: f4(frame.z),
        ..GpuFace::zeroed()
    }
}

/// Zeile eines elliptischen Zylinders oder Kegels: die runde Zeile mit der großen Halbachse, `y`
/// um das Achsenverhältnis `ratio` gestaucht.
fn elliptic_face(kind: u32, frame: &Frame, ab: (f64, f64), ratio: f64, sign: f32) -> GpuFace {
    let y = frame.y * ratio;
    let excess = ratio.powi(-2) - 1.0;
    GpuFace {
        y: [y.x as f32, y.y as f32, y.z as f32, excess as f32],
        ..analytic_face(kind, frame, ab.0, ab.1, sign)
    }
}

/// Erster Knoten je Richtung einer NURBS-Fläche (Verschiebung der Parameter auf der GPU).
fn first_knots(d: &NurbsSurfaceData) -> DVec2 {
    let s = d.surface();
    DVec2::new(s.knots_u().knots()[0], s.knots_v().knots()[0])
}

/// Zeile der Flächentabelle für `surface`. `uv_bounds` sind die Grenzen der Netzpunkt-Parameter
/// (bei NURBS schon um den ersten Knoten verschoben). Eine NURBS-Fläche hängt ihre Steuerpunkte
/// und Knoten an `controls` und `knots` an; überschreitet sie eine Grenze aus `limits` (auch
/// zusammen mit den schon vorhandenen Einträgen), kommt eine [`FACE_MESH`]-Zeile zurück und die
/// Puffer bleiben unverändert.
pub fn gpu_face(
    surface: &Surface,
    same_sense: bool,
    uv_bounds: (DVec2, DVec2),
    limits: &AnalysisLimits,
    controls: &mut Vec<[f32; 4]>,
    knots: &mut Vec<f32>,
) -> GpuFace {
    let sign = if same_sense { 1.0 } else { -1.0 };
    let mut face = match surface {
        Surface::Plane { frame } => analytic_face(FACE_PLANE, frame, 0.0, 0.0, sign),
        Surface::Cylinder { frame, radius } => {
            analytic_face(FACE_CYLINDER, frame, *radius, 0.0, sign)
        }
        Surface::Cone {
            frame,
            radius,
            slope,
        } => analytic_face(FACE_CONE, frame, *radius, *slope, sign),
        Surface::Sphere { frame, radius } => analytic_face(FACE_SPHERE, frame, *radius, 0.0, sign),
        Surface::Torus {
            frame,
            major,
            minor,
        } => analytic_face(FACE_TORUS, frame, *major, *minor, sign),
        Surface::EllipticCylinder {
            frame,
            major,
            minor,
        } => elliptic_face(FACE_CYLINDER, frame, (*major, 0.0), minor / major, sign),
        Surface::EllipticCone {
            frame,
            radius,
            slope,
            ratio,
        } => elliptic_face(FACE_CONE, frame, (*radius, *slope), *ratio, sign),
        Surface::Nurbs(d) => match nurbs_face(d, sign, limits, controls, knots) {
            Some(face) => face,
            None => return mesh_face(sign, uv_bounds),
        },
    };
    face.uv_min = f2(uv_bounds.0);
    face.uv_max = f2(uv_bounds.1);
    face
}

/// NURBS-Zeile samt Steuerpunkten und Knoten; `None`, wenn eine Grenze überschritten wäre.
fn nurbs_face(
    d: &NurbsSurfaceData,
    sign: f32,
    limits: &AnalysisLimits,
    controls: &mut Vec<[f32; 4]>,
    knots: &mut Vec<f32>,
) -> Option<GpuFace> {
    let s = d.surface();
    let (p, q) = (s.degree_u(), s.degree_v());
    let (nu, nv) = s.counts();
    let (ku, kv) = (s.knots_u().knots(), s.knots_v().knots());
    let count = nu.checked_mul(nv)?;
    let total_controls = controls.len().checked_add(count)?;
    let total_knots = knots.len().checked_add(ku.len())?.checked_add(kv.len())?;
    if p > limits.max_degree
        || q > limits.max_degree
        || count > limits.max_face_controls
        || total_controls > limits.max_total_controls
        || total_knots > limits.max_total_knots
    {
        return None;
    }
    let offsets = (
        u32::try_from(controls.len()).ok()?,
        u32::try_from(knots.len()).ok()?,
        u32::try_from(knots.len() + ku.len()).ok()?,
    );
    let dims = [
        u32::try_from(p).ok()?,
        u32::try_from(q).ok()?,
        u32::try_from(nu).ok()?,
        u32::try_from(nv).ok()?,
    ];
    let o = d.frame().origin;
    // Reihenfolge wie im Kernel: Index `i * nv + j`.
    for i in 0..nu {
        for j in 0..nv {
            let w = s.weight_at(i, j);
            let c = (s.control_at(i, j) - o) * w;
            controls.push([c.x as f32, c.y as f32, c.z as f32, w as f32]);
        }
    }
    knots.extend(ku.iter().map(|k| (k - ku[0]) as f32));
    knots.extend(kv.iter().map(|k| (k - kv[0]) as f32));
    let bits = if d.is_periodic_u() { PERIODIC_U } else { 0 }
        | if d.is_periodic_v() { PERIODIC_V } else { 0 };
    Some(GpuFace {
        kind: FACE_NURBS,
        sign,
        a: planora_kernel::curvature::pole_scale(d) as f32,
        origin: f4(o),
        x: f4(DVec3::X),
        y: f4(DVec3::Y),
        z: f4(DVec3::Z),
        nurbs: [offsets.0, offsets.1, offsets.2, bits],
        nurbs_dims: dims,
        ..GpuFace::zeroed()
    })
}

/// Der Körper hat keine exakten Flächen in der Analyse: Netzkörper (ohne Körper oder ohne
/// Flächenparameter) bekommen eine einzige [`FACE_MESH`]-Zeile mit diskreter Krümmung je Ecke
/// ([`MESH_VERTEX_CURVATURE`]).
fn is_mesh_body(entry: &AnalysisBody<'_>) -> bool {
    let mesh = entry.mesh;
    entry.solid.is_none()
        || mesh.uvs.is_empty()
        || mesh.uvs.len() != mesh.positions.len()
        || mesh.face_ranges.is_empty()
}

/// Ausgeblendeter Körper (leeres Netz): nichts zu zeichnen.
fn is_hidden(mesh: &Mesh) -> bool {
    mesh.positions.is_empty() || mesh.indices.is_empty()
}

/// Baut die Puffer der Analyse aus den analysierten Körpern `bodies` (Körperindex, Netz,
/// Körper, Platz). Leere Netze (ausgeblendet) werden übersprungen. Aussehen wie in der Szene
/// ([`crate::build_scene_styled`]), die Hervorhebung aber getrennt in `tint`.
pub fn build_analysis(
    bodies: &[AnalysisBody<'_>],
    highlight: &Highlight,
    marked: &[Pick],
    styles: &[BodyStyle],
    palette: &Palette,
    limits: &AnalysisLimits,
) -> AnalysisData {
    let mut data = AnalysisData::default();
    let sets = HighlightSets::new(highlight, marked, palette);
    for entry in bodies {
        let mesh = entry.mesh;
        if is_hidden(mesh) {
            continue;
        }
        // Alle Eckpunkte und Flächenzeilen müssen mit `u32` adressierbar bleiben.
        // Obergrenze: jeder Index kann eine Kopie an einer Entartung bekommen.
        let fits = data
            .vertices
            .len()
            .checked_add(mesh.positions.len())
            .and_then(|n| n.checked_add(mesh.indices.len()))
            .is_some_and(|n| n <= u32::MAX as usize)
            && data
                .faces
                .len()
                .checked_add(mesh.face_ranges.len().max(1))
                .is_some_and(|n| n <= u32::MAX as usize);
        if !fits {
            // Ins Programmprotokoll; `build_analysis` läuft einmal je Geometrie-Version.
            let text = format!(
                "Surface analysis too large, body {} is not analysed",
                entry.body + 1
            );
            eprintln!("Warning: {text}");
            crate::protokoll::warn(&text);
            continue;
        }
        let vertex_base = data.vertices.len() as u32;
        let first_face = data.faces.len() as u32;
        data.vertices.extend(
            mesh.positions
                .iter()
                .enumerate()
                .map(|(i, p)| AnalysisVertex {
                    position: f3(*p),
                    normal: f3(mesh.normals.get(i).copied().unwrap_or(DVec3::ZERO)),
                    uv: [0.0; 2],
                    face: first_face,
                    slot: entry.slot,
                    ..AnalysisVertex::zeroed()
                }),
        );
        let mut indices: Vec<u32> = mesh.indices.iter().map(|i| i + vertex_base).collect();
        let first_copy = data.vertex_copies.len();
        let counted = (data.fallback_faces, data.pole_faces);
        // Netzkörper: diskrete Krümmung je Ecke (P3-14), exakt in `uv`, im Rückfall in der
        // Eckentextur.
        let mut discrete = None;
        match entry.solid {
            Some(solid) if !is_mesh_body(entry) => {
                add_faces(
                    &mut data,
                    entry.body,
                    solid,
                    mesh,
                    vertex_base,
                    &mut indices,
                    limits,
                );
            }
            _ => {
                let k = entry.curvature.clone();
                if !limits.vertex_evals {
                    for (i, v) in data.vertices[vertex_base as usize..].iter_mut().enumerate() {
                        v.uv = k
                            .as_ref()
                            .and_then(|k| k.get(i).copied().flatten())
                            .map_or([VERTEX_INVALID_K; 2], |(k1, k2)| [k1, k2]);
                    }
                }
                data.faces.push(GpuFace {
                    a: MESH_VERTEX_CURVATURE,
                    ..mesh_face(1.0, (DVec2::ZERO, DVec2::ZERO))
                });
                discrete = Some(k);
            }
        }
        data.indices.extend(indices);
        data.bodies.push(entry.body);
        data.body_ends.push(BufferEnds {
            vertices: data.vertices.len(),
            indices: data.indices.len(),
            faces: data.faces.len(),
            controls: data.controls.len(),
            knots: data.knots.len(),
            copies: data.vertex_copies.len(),
            over_limit: data.over_limit_faces.len(),
        });
        data.body_fallbacks
            .push((data.fallback_faces - counted.0, data.pole_faces - counted.1));
        paint(
            &mut data.vertices[vertex_base as usize..],
            entry,
            &sets,
            styles,
            palette,
        );
        copy_looks(&mut data.vertices, &data.vertex_copies[first_copy..]);
        if limits.vertex_evals {
            match discrete {
                Some(k) => {
                    data.vertex_evals
                        .resize(vertex_base as usize, VertexEval::NONE);
                    data.vertex_evals.extend((0..mesh.positions.len()).map(|i| {
                        k.as_ref()
                            .and_then(|k| k.get(i).copied().flatten())
                            .map_or(VertexEval::NONE, VertexEval::mesh)
                    }));
                }
                None => add_vertex_evals(
                    &mut data,
                    entry.solid,
                    mesh,
                    vertex_base,
                    first_face,
                    first_copy,
                ),
            }
        }
    }
    data
}

/// Diskrete Hauptkrümmungen `(k1, k2)` je Netzpunkt eines Netzkörpers
/// ([`planora_kernel::mesh_curvature::vertex_curvatures`]); `None` am Rand und wo das Netz
/// keinen Wert hergibt (grau).
pub fn mesh_vertex_curvatures(mesh: &Mesh) -> MeshCurvatures {
    MESH_CURVATURE_RUNS.with(|n| n.set(n.get() + 1));
    let (triangles, _) = mesh.indices.as_chunks::<3>();
    vertex_curvatures(&mesh.positions, triangles)
        .iter()
        .map(|c| {
            let k = (c.k1 as f32, c.k2 as f32);
            (k.0.is_finite() && k.1.is_finite()).then_some(k)
        })
        .collect::<Vec<_>>()
        .into()
}

/// Exakte Werte ([`VertexEval`]) aller Eckpunkte eines Körpers ab `vertex_base` (Netzpunkte,
/// dann seine Kopien an Entartungen ab `vertex_copies[first_copy]`). Die Fläche einer Ecke kommt
/// aus ihrer Zeile (`face − first_face` = Index in `mesh.face_ranges`), der Kernel-Parameter aus
/// dem Netz; Kopien nehmen ihr eigenes `u` (verschoben zurück) und das `v` des Originals.
fn add_vertex_evals(
    data: &mut AnalysisData,
    solid: Option<&Solid>,
    mesh: &Mesh,
    vertex_base: u32,
    first_face: u32,
    first_copy: usize,
) {
    data.vertex_evals
        .resize(vertex_base as usize, VertexEval::NONE);
    let originals: std::collections::HashMap<u32, u32> =
        data.vertex_copies[first_copy..].iter().copied().collect();
    for index in vertex_base as usize..data.vertices.len() {
        let v = &data.vertices[index];
        let face = solid.and_then(|solid| {
            let range = mesh
                .face_ranges
                .get(v.face.checked_sub(first_face)? as usize)?;
            solid.faces.get(range.face)
        });
        let local = |i: usize| i.checked_sub(vertex_base as usize);
        let uv = match originals.get(&(index as u32)) {
            None => local(index).and_then(|i| mesh.uvs.get(i).copied()),
            Some(&o) => local(o as usize)
                .and_then(|i| mesh.uvs.get(i).copied())
                .zip(face)
                .map(|(uv, face)| {
                    let shift = match &face.surface {
                        Surface::Nurbs(d) => first_knots(d).x,
                        _ => 0.0,
                    };
                    DVec2::new(f64::from(v.uv[0]) + shift, uv.y)
                }),
        };
        let eval = match (face, uv) {
            (Some(face), Some(uv)) => VertexEval::of(face, uv),
            _ => VertexEval::NONE,
        };
        data.vertex_evals.push(eval);
    }
}

/// Flächenzeilen eines Körpers mit exakten Flächen; setzt `face` und `uv` seiner Eckpunkte.
/// `indices` sind die Indizes des Körpers (schon um `vertex_base` verschoben); Ecken an einer
/// Parameter-Entartung werden je Dreieck durch eine Kopie ersetzt ([`split_singular_corners`]).
fn add_faces(
    data: &mut AnalysisData,
    body: usize,
    solid: &Solid,
    mesh: &Mesh,
    vertex_base: u32,
    indices: &mut [u32],
    limits: &AnalysisLimits,
) {
    for range in &mesh.face_ranges {
        let row = data.faces.len() as u32;
        let start = range.first_index as usize;
        let end = (start + range.index_count as usize).min(mesh.indices.len());
        let mut corners: Vec<usize> = mesh.indices[start.min(end)..end]
            .iter()
            .map(|&i| i as usize)
            .filter(|&i| i < mesh.positions.len())
            .collect();
        corners.sort_unstable();
        corners.dedup();
        let Some(face) = solid.faces.get(range.face) else {
            // Fläche fehlt im Körper: Netznormale, kein Rückfall wegen Grenzen.
            for &i in &corners {
                data.vertices[vertex_base as usize + i].face = row;
            }
            data.faces.push(mesh_face(1.0, (DVec2::ZERO, DVec2::ZERO)));
            continue;
        };
        // NURBS: Parameter um den ersten Knoten verschoben (f64 rechnen, dann f32).
        let shift = match &face.surface {
            Surface::Nurbs(d) => first_knots(d),
            _ => DVec2::ZERO,
        };
        let mut lo = DVec2::splat(f64::INFINITY);
        let mut hi = DVec2::splat(f64::NEG_INFINITY);
        for &i in &corners {
            let uv = mesh.uvs[i] - shift;
            lo = lo.min(uv);
            hi = hi.max(uv);
            let v = &mut data.vertices[vertex_base as usize + i];
            v.uv = f2(uv);
            v.face = row;
        }
        if corners.is_empty() {
            (lo, hi) = (DVec2::ZERO, DVec2::ZERO);
        }
        let gpu = gpu_face(
            &face.surface,
            face.same_sense,
            (lo, hi),
            limits,
            &mut data.controls,
            &mut data.knots,
        );
        if let Surface::Nurbs(d) = &face.surface {
            if gpu.kind == FACE_MESH {
                data.fallback_faces += 1;
                data.over_limit_faces.push((body, range.face));
            } else if corners.iter().any(|&i| {
                let uv = mesh.uvs[i];
                d.surface().normal(uv.x, uv.y) == DVec3::ZERO
            }) {
                data.pole_faces += 1;
            }
        }
        if gpu.kind != FACE_MESH {
            let tris = &mut indices[start.min(end)..end];
            split_singular_corners(data, &face.surface, mesh, vertex_base, tris);
        }
        data.faces.push(gpu);
    }
}

/// Zahl der Flächen des Körpers, deren Krümmung (`Face::curvature`) an mindestens einem ihrer
/// Netzpunkte nicht endlich ist (Kegelspitze, Spindeltorus auf der Achse; NURBS-Pole haben seit
/// TP 10 Paket 3 Task 5 einen Grenzwert, außer an einer Spitze, wo die Grenz-Normalen
/// auseinanderlaufen); die GPU zeichnet genau dort grau (dieselben Schwellen und dieselbe
/// Regel, [`LIMIT_NORMAL_SPREAD`]). Netzkörper und ausgeblendete Körper: 0.
///
/// Geprüft werden nur Kegel, Spindeltori und NURBS (Preflight N16, läuft im UI-Faden): Ebene,
/// Zylinder, analytische Kugel und Ringtorus sind per Festlegung nie entartet. Beim Kegel hängt
/// die Krümmung nur von `v` ab, darum reichen die Netzpunkte mit kleinstem und größtem `v` (die
/// Spitze liegt am Rand des Bereichs).
pub fn degenerate_curvature_faces(body: &AnalysisBody<'_>) -> usize {
    let mesh = body.mesh;
    let Some(solid) = body.solid else {
        return 0;
    };
    if is_hidden(mesh) || is_mesh_body(body) {
        return 0;
    }
    let degenerate =
        |face: &planora_kernel::Face, uv: DVec2| !face.curvature(uv.x, uv.y).is_finite();
    mesh.face_ranges
        .iter()
        .filter(|range| {
            let Some(face) = solid.faces.get(range.face) else {
                return false;
            };
            let start = range.first_index as usize;
            let end = (start + range.index_count as usize).min(mesh.indices.len());
            let mut corners: Vec<usize> = mesh.indices[start.min(end)..end]
                .iter()
                .map(|&i| i as usize)
                .filter(|&i| i < mesh.uvs.len())
                .collect();
            corners.sort_unstable();
            corners.dedup();
            let uvs = corners.iter().map(|&i| mesh.uvs[i]);
            match &face.surface {
                Surface::Cone { .. } | Surface::EllipticCone { .. } => {
                    let lowest = uvs.clone().min_by(|a, b| a.y.total_cmp(&b.y));
                    let highest = uvs.max_by(|a, b| a.y.total_cmp(&b.y));
                    lowest
                        .into_iter()
                        .chain(highest)
                        .any(|uv| degenerate(face, uv))
                }
                Surface::Torus { major, minor, .. } if spindle_torus(*major, *minor) => {
                    uvs.into_iter().any(|uv| degenerate(face, uv))
                }
                Surface::Nurbs(_) => uvs.into_iter().any(|uv| degenerate(face, uv)),
                _ => false,
            }
        })
        .count()
}

/// Liegt der Flächenparameter `uv` (Kernel-Parameter) auf einer Entartung, an der ein Punkt zu
/// allen `u` gehört (Kugelpol, Kegelspitze, Spindeltorus auf der Achse, Pol einer NURBS-Fläche)?
fn is_singular(surface: &Surface, uv: DVec2) -> bool {
    match surface {
        Surface::Sphere { .. } => uv.y.cos().abs() < 1e-9,
        Surface::Cone { radius, slope, .. } | Surface::EllipticCone { radius, slope, .. } => {
            let r = radius + slope * uv.y;
            r.abs() <= 1e-9 * radius.abs().max((slope * uv.y).abs())
        }
        Surface::Torus { major, minor, .. } => torus_on_axis(*major, *minor, uv.y),
        Surface::Nurbs(d) => d.surface().normal(uv.x, uv.y) == DVec3::ZERO,
        _ => false,
    }
}

/// Am Pol oder an der Kegelspitze teilen sich mehrere Dreiecke einen Netzpunkt mit
/// willkürlichem `u`; interpoliert wäre `u` im ganzen Fächer falsch (bis π bei einem einzigen
/// Polpunkt). Darum bekommt jedes Dreieck eine eigene Kopie dieser Ecke mit dem mittleren `u`
/// der beiden anderen Ecken (`v`, Lage und Netznormale bleiben). Nur das Analyse-Netz.
fn split_singular_corners(
    data: &mut AnalysisData,
    surface: &Surface,
    mesh: &Mesh,
    vertex_base: u32,
    tris: &mut [u32],
) {
    // Nur Netzpunkte des Körpers (Kernel-Parameter aus dem Netz), nie schon gemachte Kopien.
    let singular = |i: u32| {
        i.checked_sub(vertex_base)
            .and_then(|local| mesh.uvs.get(local as usize))
            .is_some_and(|&uv| is_singular(surface, uv))
    };
    let end = vertex_base.saturating_add(mesh.positions.len() as u32);
    let (tris, _) = tris.as_chunks_mut::<3>();
    for t in tris {
        let original = *t;
        // Kaputte Indizes (außerhalb der Netzpunkte) lassen das Dreieck unverändert.
        if original.iter().any(|&i| !(vertex_base..end).contains(&i)) {
            continue;
        }
        for k in 0..3 {
            if !singular(original[k]) {
                continue;
            }
            let a = data.vertices[original[(k + 1) % 3] as usize].uv[0];
            let b = data.vertices[original[(k + 2) % 3] as usize].uv[0];
            let mut copy = data.vertices[original[k] as usize];
            copy.uv[0] = 0.5 * (a + b);
            let index = data.vertices.len() as u32;
            data.vertices.push(copy);
            data.vertex_copies.push((index, original[k]));
            t[k] = index;
        }
    }
}

/// Kopien an Entartungen sehen aus wie ihr Original (Farbe, Glanz, Hervorhebung).
fn copy_looks(vertices: &mut [AnalysisVertex], copies: &[(u32, u32)]) {
    for &(copy, original) in copies {
        let o = vertices[original as usize];
        let c = &mut vertices[copy as usize];
        c.color = o.color;
        c.gloss = o.gloss;
        c.tint = o.tint;
    }
}

/// Setzt `color`, `gloss` und `tint` der Eckpunkte eines Körpers (`vertices` beginnt beim
/// ersten Eckpunkt des Körpers). Eckpunkte außerhalb aller Flächen behalten das Körperaussehen.
fn paint(
    vertices: &mut [AnalysisVertex],
    entry: &AnalysisBody<'_>,
    sets: &HighlightSets,
    styles: &[BodyStyle],
    palette: &Palette,
) {
    let plain = BodyStyle::default();
    let style = styles.get(entry.body).unwrap_or(&plain);
    let (color, gloss) = style.base.unwrap_or((palette.face_base, 0.0));
    let count = entry.mesh.positions.len().min(vertices.len());
    for v in &mut vertices[..count] {
        v.color = color;
        v.gloss = gloss;
        v.tint = [0.0; 4];
    }
    let mesh = entry.mesh;
    for range in &mesh.face_ranges {
        let ((color, gloss), mark) = face_look(entry.body, range.face, sets, style, palette);
        let tint = mark.map_or([0.0; 4], |c| [c[0], c[1], c[2], 0.5]);
        let start = range.first_index as usize;
        let end = (start + range.index_count as usize).min(mesh.indices.len());
        for &i in &mesh.indices[start.min(end)..end] {
            if let Some(v) = vertices[..count].get_mut(i as usize) {
                v.color = color;
                v.gloss = gloss;
                v.tint = tint;
            }
        }
    }
}

/// Setzt nur das Aussehen (`color`, `gloss`, `tint`) der Eckpunkte neu, etwa nach Hover oder
/// Auswahl. `bodies` müssen dieselben sein wie beim Bau ([`build_analysis`]); Geometrie,
/// Flächentabelle und Puffergrößen bleiben unverändert.
pub fn restyle_analysis(
    data: &mut AnalysisData,
    bodies: &[AnalysisBody<'_>],
    highlight: &Highlight,
    marked: &[Pick],
    styles: &[BodyStyle],
    palette: &Palette,
) {
    let sets = HighlightSets::new(highlight, marked, palette);
    let mut drawn = data.bodies.iter().copied().peekable();
    let mut base = 0usize;
    for entry in bodies {
        // Beim Bau übersprungene Körper (leer, zu groß) stehen nicht in `data.bodies`.
        if is_hidden(entry.mesh) || drawn.peek() != Some(&entry.body) {
            continue;
        }
        drawn.next();
        let end = (base + entry.mesh.positions.len()).min(data.vertices.len());
        paint(&mut data.vertices[base..end], entry, &sets, styles, palette);
        // Die Kopien an Entartungen folgen direkt auf die Netzpunkte des Körpers.
        let first = data.vertex_copies.partition_point(|c| (c.0 as usize) < end);
        let copies = data.vertex_copies[first..]
            .iter()
            .enumerate()
            .take_while(|(k, c)| c.0 as usize == end + k)
            .count();
        base = end + copies;
    }
    let copies = std::mem::take(&mut data.vertex_copies);
    copy_looks(&mut data.vertices, &copies);
    data.vertex_copies = copies;
    debug_assert!(
        drawn.peek().is_none(),
        "restyle_analysis: bodies differ from the build"
    );
}

/// Indexbereiche des normalen Flächenwegs ohne die Körper in `skip` (Körperindizes, etwa die
/// analysierten); aneinanderstoßende Bereiche werden zusammengefasst.
pub fn face_draw_ranges(bodies: &[BodyRange], skip: &[usize]) -> Vec<Range<u32>> {
    let mut ranges: Vec<Range<u32>> = Vec::new();
    for b in bodies {
        if b.index_count == 0 || skip.contains(&b.body) {
            continue;
        }
        let range = b.first_index..b.first_index.saturating_add(b.index_count);
        match ranges.last_mut() {
            Some(last) if last.end == range.start => last.end = range.end,
            _ => ranges.push(range),
        }
    }
    ranges
}
