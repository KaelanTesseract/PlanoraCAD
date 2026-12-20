//! Striche mit Breite in Pixeln, die der Shader aus Weltpunkten aufspannt (TP 10 Nacharbeit, N8).
//!
//! Der CPU-Weg in [`crate::stroke`] zerlegt jede Linie bei jedem Bild neu in Dreiecke. Hier liegen
//! nur die Strecken in Weltkoordinaten ([`WorldSegment`]) einmal je Geometriestand im GPU-Speicher;
//! `vs_world_stroke` in `world_stroke.wgsl` projiziert sie je Bild und macht daraus ein Viereck.
//! Aussehen wie beim CPU-Weg: gleiche Breite, gleicher Tiefenversatz, gleiche Kantenglättung.
//! Verbindungsstücke gibt es nicht: Jedes Ende ist um die halbe Linienbreite verlängert (eckiger
//! Abschluss), so schließen auch Polylinien ohne Lücke.

use std::sync::Arc;

use bytemuck::{Pod, Zeroable};
use glam::{DVec3, Mat4, Vec2, Vec3};

use crate::stroke::{
    SLICE_EPS, STROKE_FEATHER_PX, StrokeVertex, StrokeView, clip_segment, section_plane,
};

/// Flag einer Strecke: Die Schnittebene gilt für sie nicht (etwa Kammzähne, deren Fuß über die
/// Sichtbarkeit entscheidet).
pub const SEGMENT_KEEP_CUT: u32 = 1;

/// Flag einer Strecke: Liegt ihr Punkt `a` auf der weggeschnittenen Seite, fällt sie ganz weg
/// (Kammzähne: `a` ist der Fuß). Mit [`SEGMENT_KEEP_CUT`] zusammen bleibt sonst der ganze Zahn,
/// auch über die Ebene hinaus. Der Schnitt gehört so nicht zum Stand der Strecken: Schnitt
/// verschieben baut nichts neu.
pub const SEGMENT_CUT_BY_A: u32 = 2;

/// Toleranz der Schnittebene in mm, dieselbe wie bei Flächen und Kanten ([`SLICE_EPS`]): Der
/// Shader rechnet `n·p + d` in f32 mit interpolierter Weltposition, 1e-4 reichte bei Koordinaten
/// um 1 m nicht (Flackern). Zusammen mit dem Versatz der Ebene in [`crate::section_plane`] bleibt,
/// was bis `2 · SLICE_EPS` hinter der Ebene liegt. Muss zu `WORLD_CUT_EPS` in `world_stroke.wgsl`
/// passen.
pub const WORLD_CUT_EPS: f32 = SLICE_EPS;

/// Eine Strecke in Weltkoordinaten (mm) mit Farbe und Breite in Punkten. 48 Byte, ein Eintrag des
/// Instanzpuffers.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct WorldSegment {
    pub a: [f32; 3],
    pub b: [f32; 3],
    pub color: [f32; 4],
    /// Breite in logischen Punkten; der Shader multipliziert mit `pixels_per_point`.
    pub width_pt: f32,
    /// [`SEGMENT_KEEP_CUT`], [`SEGMENT_CUT_BY_A`] (verknüpft) oder 0.
    pub flags: u32,
}

/// Alle Strecken eines Geometriestands. `version` ändert sich mit jedem neuen Stand; nur dann
/// schreibt die GPU den Instanzpuffer neu.
#[derive(Clone, Debug, Default)]
pub struct WorldStrokes {
    pub segments: Vec<WorldSegment>,
    pub version: u64,
}

impl WorldStrokes {
    /// Hängt die Strecken eines Linienzugs an. Zwischen gleichen Nachbarpunkten entsteht keine.
    pub fn push_path(&mut self, path: &[DVec3], width_pt: f32, color: [f32; 4], flags: u32) {
        for pair in path.windows(2) {
            if pair[0] == pair[1] {
                continue;
            }
            self.segments.push(WorldSegment {
                a: pair[0].as_vec3().to_array(),
                b: pair[1].as_vec3().to_array(),
                color,
                width_pt,
                flags,
            });
        }
    }
}

/// Je Bild geschriebene Daten des Shaders. 112 Byte, Aufbau wie `WorldUniform` im Shader.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct WorldStrokeUniform {
    pub view_proj: [[f32; 4]; 4],
    /// Schnittebene wie [`crate::section_plane`] (`[n, −n·o − SLICE_EPS]`); `n` zeigt zur
    /// weggeschnittenen Seite. Ohne Schnitt `[0, 0, 0, −1]` (nie überschritten).
    pub cut: [f32; 4],
    pub size_px: [f32; 2],
    pub pixels_per_point: f32,
    pub depth_bias: f32,
    /// [`StrokeView::ortho_bias`] bei Parallelprojektion, sonst −1 (perspektivische Formel).
    pub ortho_bias: f32,
    /// Auffüllung auf ein Vielfaches von 16 Byte (Uniform-Ausrichtung in WGSL).
    pub _pad: [f32; 3],
}

impl WorldStrokeUniform {
    /// `cut` = (Punkt auf der Ebene `o`, Normale `n` der weggeschnittenen Seite), dieselbe
    /// Reihenfolge wie bei [`crate::section_plane`].
    pub fn new(view: &StrokeView, cut: Option<(DVec3, DVec3)>) -> Self {
        // Wie der Querschnitt der Flächen: Die Ebene liegt um `SLICE_EPS` zur weggeschnittenen
        // Seite versetzt, damit Linien genau in der Ebene bleiben.
        let cut = cut.map_or([0.0, 0.0, 0.0, -1.0], |(o, n)| section_plane(o, n));
        Self {
            view_proj: view.view_proj.to_cols_array_2d(),
            cut,
            size_px: view.size_px.to_array(),
            pixels_per_point: view.pixels_per_point,
            depth_bias: view.depth_bias,
            ortho_bias: view.ortho_bias.unwrap_or(-1.0),
            _pad: [0.0; 3],
        }
    }
}

/// Was ein Bild an Weltstrichen zeichnet: die Strecken (billig geteilt) und das Uniform.
#[derive(Clone, Debug)]
pub struct WorldStrokeDraw {
    pub strokes: Arc<WorldStrokes>,
    pub uniform: WorldStrokeUniform,
}

/// CPU-Spiegel von `vs_world_stroke` (für Tests): die sechs Ecken der zwei Dreiecke einer Strecke
/// in der Reihenfolge des Shaders. `None`, wenn die Strecke ganz hinter der Kamera liegt (oder in
/// Bildschirmrichtung entartet ist) oder mit [`SEGMENT_CUT_BY_A`] ihr Punkt `a` weggeschnitten
/// ist; der Shader zeichnet dann ein leeres Dreieck.
pub fn expand_cpu(seg: &WorldSegment, u: &WorldStrokeUniform) -> Option<[StrokeVertex; 6]> {
    let cut = glam::Vec4::from(u.cut);
    if seg.flags & SEGMENT_CUT_BY_A != 0
        && cut.truncate().dot(Vec3::from(seg.a)) + cut.w > WORLD_CUT_EPS
    {
        return None;
    }
    let view = StrokeView {
        view_proj: Mat4::from_cols_array_2d(&u.view_proj),
        size_px: Vec2::from(u.size_px),
        depth_bias: u.depth_bias,
        pixels_per_point: u.pixels_per_point,
        ortho_bias: (u.ortho_bias >= 0.0).then_some(u.ortho_bias),
    };
    let to_clip = |p: [f32; 3]| view.view_proj * Vec3::from(p).extend(1.0);
    let (ca, cb) = clip_segment(to_clip(seg.a), to_clip(seg.b))?;
    let (pa, za) = view.screen(ca);
    let (pb, zb) = view.screen(cb);
    let dir = (pb - pa).normalize_or_zero();
    if dir == Vec2::ZERO {
        return None;
    }
    let width_px = seg.width_pt * u.pixels_per_point;
    let n = Vec2::new(-dir.y, dir.x) * (width_px * 0.5 + STROKE_FEATHER_PX);
    // Längs um die halbe Linienbreite verlängert (ohne Saum: der Abschluss hat keine Glättung).
    let ext = dir * (width_px * 0.5);
    let (pa, pb) = (pa - ext, pb + ext);
    let v = |p: Vec2, z: f32, e: f32| view.vertex(p, z, seg.color, e);
    let (a_hi, a_lo) = (v(pa + n, za, 1.0), v(pa - n, za, -1.0));
    let (b_hi, b_lo) = (v(pb + n, zb, 1.0), v(pb - n, zb, -1.0));
    Some([a_hi, a_lo, b_hi, b_hi, a_lo, b_lo])
}
