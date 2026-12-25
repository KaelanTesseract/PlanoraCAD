//! Skizzenlinien und -flächen mit Tiefenprüfung (Skizzen 12): reine Geometrie ohne GPU.
//!
//! Die Linien werden auf der CPU in Dreiecke in Bildschirmbreite zerlegt, damit die Breite
//! in Pixeln stimmt und die Strichelung über die ganze Polylinie läuft. Die Eckpunkte liegen
//! schon in Bildschirmkoordinaten (NDC); der Shader reicht sie nur durch.

use bytemuck::{Pod, Zeroable};
use glam::{DMat4, DVec3, Mat4, Vec2, Vec3, Vec4};

use crate::camera::{OrbitCamera, Projection};

/// Tiefenversatz als Bruchteil des Abstands zur Kamera: Die Linie wird in Blickrichtung um
/// `depth_bias * w` zur Kamera hin geschoben (siehe [`StrokeView::depth_bias`]). 2e-3 = 0,2 %.
///
/// Ein fester Versatz in NDC-Tiefe wüchse mit dem Quadrat des Abstands (bei 3 facher Entfernung
/// 9 fach so tief in der Welt) und ließe weit entfernte Linien durch dünne Wände scheinen; ein
/// Versatz in Abstandsbruchteilen wächst nur linear. Bei `near = 0,01 * Abstand` sind das im
/// Abstand der Szene rund 2e-5 NDC (weit über der f32-Genauigkeit 6e-8), im Dreifachen
/// Abstand 0,6 % des Szenenabstands. Gegen die Fläche zusätzlich wirkt deren Hardware-Bias
/// (`slope_scale` 2,0 in `gpu.rs`): bei streifendem Blick trägt er die Hauptlast, siehe
/// den Test `stroke_bias_covers_half_width_at_grazing_angles`.
pub const STROKE_DEPTH_BIAS: f32 = 2e-3;

/// `slope_scale` des Tiefenversatzes der Flächen-Pipeline in `gpu.rs`: Flächen rutschen bei
/// schrägem Blick um das Doppelte ihres Tiefengefälles je Pixel nach hinten. Die Linien
/// verlassen sich bei streifendem Blick darauf (siehe Test).
pub const FACE_SLOPE_SCALE: f32 = 2.0;

/// Toleranz der Schnittebene von Slice in mm: Was höchstens so weit vor der Skizzenebene liegt,
/// bleibt (die Fläche unter einer Skizze auf einer Körperfläche verschwindet nicht). 1e-3 statt
/// 1e-4, weil der Shader `n·p + d` in f32 rechnet: Bei Koordinaten um 1 m liegt der Rundungsfehler
/// schon nahe 1e-4. Muss zu `SLICE_EPS` in `common.wgsl` passen (Test in `gpu.rs`).
pub const SLICE_EPS: f32 = 1e-3;

/// Schnittebene von Slice (Skizzen 12) als `[n.x, n.y, n.z, d]` mit `n·x + d = 0`, `n`
/// normiert. Das Vorzeichen folgt der Kamera: Die Seite von `eye` ist positiv, dort schneidet der
/// Shader weg (`n·p + d > SLICE_EPS`). Dreht man die Kamera hinter die Ebene, wechselt die Seite.
pub fn slice_plane(origin: DVec3, normal: DVec3, eye: DVec3) -> [f32; 4] {
    let mut n = normal.normalize_or_zero();
    if n.dot(eye - origin) < 0.0 {
        n = -n;
    }
    let d = -n.dot(origin);
    [n.x as f32, n.y as f32, n.z as f32, d as f32]
}

/// Dieselbe Regel wie im Shader, auf der CPU (Anklicken): Wird `p` von `plane` weggeschnitten?
pub fn slice_cuts(plane: [f32; 4], p: DVec3) -> bool {
    let [nx, ny, nz, d] = plane.map(f64::from);
    nx * p.x + ny * p.y + nz * p.z + d > f64::from(SLICE_EPS)
}

/// Schnittebene der Querschnittanalyse als `[n.x, n.y, n.z, d]` mit `n·x + d = 0`, `n` normiert.
/// Anders als [`slice_plane`] hat die Ebene eine feste Seite: `hidden_normal` zeigt zur
/// ausgeblendeten Seite, dort schneidet der Shader weg (`n·p + d > SLICE_EPS`). Die Ebene liegt
/// dazu um `SLICE_EPS` in die ausgeblendete Seite versetzt, damit Flächen in der Ebene bleiben.
pub fn section_plane(origin: DVec3, hidden_normal: DVec3) -> [f32; 4] {
    let n = hidden_normal.normalize_or_zero();
    let d = -n.dot(origin) - f64::from(SLICE_EPS);
    [n.x as f32, n.y as f32, n.z as f32, d as f32]
}

/// Beide Schnittebenen zusammen (Slice und Querschnitt): Sichtbar bleibt, was keine der beiden
/// wegschneidet. Eine Quelle für das Anklicken, damit es zum Shader passt.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Cuts {
    /// Ebene von Slice ([`slice_plane`]).
    pub slice: Option<[f32; 4]>,
    /// Ebene der Querschnittanalyse ([`section_plane`]).
    pub section: Option<[f32; 4]>,
}

impl Cuts {
    /// Beide Ebenen, starr mit `m` bewegt.
    pub fn moved(&self, m: &DMat4) -> Cuts {
        let plane = |[x, y, z, d]: [f32; 4]| {
            let n = m.transform_vector3(Vec3::new(x, y, z).as_dvec3());
            let d = f64::from(d) - n.dot(m.w_axis.truncate());
            [n.x as f32, n.y as f32, n.z as f32, d as f32]
        };
        Cuts {
            slice: self.slice.map(plane),
            section: self.section.map(plane),
        }
    }

    fn planes(&self) -> impl Iterator<Item = [f32; 4]> {
        self.slice.into_iter().chain(self.section)
    }

    /// Wird `p` von einer der beiden Ebenen weggeschnitten?
    pub fn cuts(&self, p: DVec3) -> bool {
        self.planes().any(|plane| slice_cuts(plane, p))
    }

    /// Ab welcher Strahllänge liegt der Strahl im Sichtbaren? Der größte Start beider Ebenen;
    /// `None`, wenn der Strahl ganz im Weggeschnittenen liegt (oder die Bereiche der beiden
    /// Ebenen sich nicht überlappen).
    pub fn ray_start(&self, origin: DVec3, dir: DVec3) -> Option<f32> {
        let eps = f64::from(SLICE_EPS);
        let (mut start, mut end) = (0.0_f64, f64::INFINITY);
        for plane in self.planes() {
            let [nx, ny, nz, d] = plane.map(f64::from);
            let n = DVec3::new(nx, ny, nz);
            // Sichtbar, solange `side + t·along <= 0`.
            let side = n.dot(origin) + d - eps;
            let along = n.dot(dir);
            if along.abs() <= 1e-12 {
                if side > 0.0 {
                    return None;
                }
            } else {
                let t = -side / along;
                if along > 0.0 {
                    end = end.min(t);
                } else {
                    start = start.max(t);
                }
            }
        }
        (start <= end).then_some(start as f32)
    }
}

/// Kleinster erlaubter `w`-Wert; davor wird abgeschnitten.
pub(crate) const W_EPSILON: f32 = 1e-4;

/// Kleinste Musterlänge (Strich + Lücke) in Pixeln; kürzer wird durchgezogen gezeichnet.
const MIN_DASH_PERIOD_PX: f32 = 0.5;

/// Ein Eckpunkt der Skizzendreiecke. `ndc` ist fertig projiziert (x, y in −1…1, z Tiefe 0…1),
/// `edge` läuft quer zur Linie von −1 bis 1 (Mitte 0, Flächen 0) für die Kantenglättung.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct StrokeVertex {
    pub ndc: [f32; 3],
    pub color: [f32; 4],
    pub edge: f32,
}

/// Saum der Kantenglättung in Pixeln je Seite (Handtest 1, Fund 2): Das Viereck einer Linie
/// reicht `STROKE_FEATHER_PX` über die halbe Breite hinaus, die Deckkraft fällt über 1 px von
/// `halbe Breite + Saum` bis `halbe Breite − Saum` ab (wie die Federung von egui). So deckt
/// jede Linie in Summe ihre Breite, egal wie sie zum Pixelraster liegt. Vorher lag der Abfall
/// innerhalb der Breite: Eine 1,2-px-Linie, deren Mitte zwischen zwei Pixelmitten lag, kam
/// auf rund 10 % Deckkraft, ein Kreis wirkte gestrichelt.
pub const STROKE_FEATHER_PX: f32 = 0.5;

/// Deckkraft eines Linienpixels wie `fs_stroke` in `stroke.wgsl` (muss dazu passen):
/// `edge` am Pixelmittelpunkt (±1 am äußeren Rand des Saums), `grad` = Änderung von `edge` je
/// Pixel in x und y (`dpdx`, `dpdy`). `(1 − |edge|) / |grad|` ist der Abstand zum äußeren Rand
/// in Pixeln; voll deckend ab 1 px Abstand. Flächen (`edge` = 0, kein Gefälle) decken voll.
pub fn stroke_alpha(edge: f32, grad: Vec2) -> f32 {
    let g = grad.length().max(0.0001);
    ((1.0 - edge.abs()) / g).clamp(0.0, 1.0)
}

/// Tiefenversatz der Linien bei Parallelprojektion ([`StrokeView::ortho_bias`]): derselbe
/// Bruchteil `depth_bias` des Abstands wie perspektivisch, in linearer NDC-Tiefe also
/// `depth_bias · distance / (far − near)`, mindestens [`ORTHO_BIAS_MIN`]. `None` bei
/// perspektivischer Kamera.
pub fn ortho_stroke_bias(cam: &OrbitCamera, depth_bias: f32) -> Option<f32> {
    if cam.projection != Projection::Orthographic {
        return None;
    }
    let (near, far) = cam.depth_range();
    Some((depth_bias * cam.distance / (far - near)).max(ORTHO_BIAS_MIN))
}

/// Kleinster paralleler Tiefenversatz (16·ε in NDC-Tiefe, um 0,5 rund 32 f32-Stufen): Bei
/// starkem Hineinzoomen (Abstand ≲ 10) läge die Formel sonst unter der Genauigkeit der Tiefe,
/// koplanare Linien flimmerten mit der Fläche. In Weltmaß sind das `16·ε·(far − near)`, bei
/// Abstand 1 etwa 0,04 mm.
pub const ORTHO_BIAS_MIN: f32 = 16.0 * f32::EPSILON;

/// Ansicht, in die projiziert wird.
#[derive(Clone, Copy, Debug)]
pub struct StrokeView {
    pub view_proj: Mat4,
    /// Größe des Viewports in physischen Pixeln.
    pub size_px: Vec2,
    /// Bruchteil des Abstands, um den die Linien zur Kamera hin geschoben werden
    /// (siehe [`STROKE_DEPTH_BIAS`]); 0 = kein Versatz.
    pub depth_bias: f32,
    /// Physische Pixel je logischem Punkt (egui `pixels_per_point`). [`push_stroke`] rechnet
    /// in Pixeln; Aufrufer mit Breiten und Mustern in Punkten multiplizieren damit.
    pub pixels_per_point: f32,
    /// Tiefenversatz bei Parallelprojektion ([`ortho_stroke_bias`]): Dort ist die Tiefe linear,
    /// die Linie rückt um genau diesen Betrag in NDC-Tiefe vor (statt der perspektivischen
    /// Formel mit `depth_bias`). `None` bei perspektivischer Ansicht.
    pub ortho_bias: Option<f32>,
}

impl StrokeView {
    fn clip(&self, p: DVec3) -> Vec4 {
        self.view_proj * Vec3::new(p.x as f32, p.y as f32, p.z as f32).extend(1.0)
    }

    /// Bildschirmpunkt in Pixeln (Mitte = Ursprung) und Tiefe.
    pub(crate) fn screen(&self, c: Vec4) -> (Vec2, f32) {
        let ndc = c.truncate() / c.w;
        (
            Vec2::new(ndc.x * self.size_px.x * 0.5, ndc.y * self.size_px.y * 0.5),
            self.biased_depth(ndc.z),
        )
    }

    /// Tiefe nach Verschiebung um `depth_bias * w` zur Kamera. Mit `d = -A + B / w`
    /// (`A ≈ -1` bei `far >> near`) ist die neue Tiefe `d - k / (1 - k) * (1 - d)`. Bei
    /// Parallelprojektion (`ortho_bias`) ist die Tiefe linear: `d - ortho_bias`.
    pub fn biased_depth(&self, d: f32) -> f32 {
        if let Some(b) = self.ortho_bias {
            return d - b;
        }
        let k = self.depth_bias;
        if k == 0.0 {
            return d;
        }
        d - k / (1.0 - k) * (1.0 - d).max(0.0)
    }

    pub(crate) fn vertex(&self, px: Vec2, z: f32, color: [f32; 4], edge: f32) -> StrokeVertex {
        StrokeVertex {
            ndc: [px.x * 2.0 / self.size_px.x, px.y * 2.0 / self.size_px.y, z],
            color,
            edge,
        }
    }
}

/// Abstand von den Beschneidungsebenen: `w ≥ ε` und Nahebene (`z ≥ 0`). Negativ = außerhalb.
fn plane_distances(c: Vec4) -> [f32; 2] {
    [c.w - W_EPSILON, c.z]
}

/// Schneidet eine Strecke im Clip-Raum an `w = ε` und an der Nahebene ab.
pub(crate) fn clip_segment(mut a: Vec4, mut b: Vec4) -> Option<(Vec4, Vec4)> {
    for plane in 0..2 {
        let da = plane_distances(a)[plane];
        let db = plane_distances(b)[plane];
        if da < 0.0 && db < 0.0 {
            return None;
        }
        if da < 0.0 {
            a += (b - a) * (da / (da - db));
        } else if db < 0.0 {
            b = a + (b - a) * (da / (da - db));
        }
    }
    Some((a, b))
}

/// Eine Strecke im Bild: Anfang und Ende in Pixeln samt Tiefe.
#[derive(Clone, Copy)]
struct Seg {
    p0: Vec2,
    z0: f32,
    p1: Vec2,
    z1: f32,
}

fn emit_quad(
    out: &mut Vec<StrokeVertex>,
    view: &StrokeView,
    a: (Vec2, f32),
    b: (Vec2, f32),
    half: f32,
    color: [f32; 4],
) {
    let dir = (b.0 - a.0).normalize_or_zero();
    if dir == Vec2::ZERO {
        return;
    }
    let n = Vec2::new(-dir.y, dir.x) * half;
    let v = |p: Vec2, z: f32, e: f32| view.vertex(p, z, color, e);
    let (a_hi, a_lo) = (v(a.0 + n, a.1, 1.0), v(a.0 - n, a.1, -1.0));
    let (b_hi, b_lo) = (v(b.0 + n, b.1, 1.0), v(b.0 - n, b.1, -1.0));
    out.extend_from_slice(&[a_hi, a_lo, b_hi, b_hi, a_lo, b_lo]);
}

/// Dreieck auf der Außenseite einer Ecke, damit zwischen zwei Vierecken keine Lücke bleibt.
fn emit_join(
    out: &mut Vec<StrokeVertex>,
    view: &StrokeView,
    prev: &Seg,
    next: &Seg,
    half: f32,
    color: [f32; 4],
) {
    let d0 = (prev.p1 - prev.p0).normalize_or_zero();
    let d1 = (next.p1 - next.p0).normalize_or_zero();
    let cross = d0.x * d1.y - d0.y * d1.x;
    if d0 == Vec2::ZERO || d1 == Vec2::ZERO || (cross.abs() < 1e-6 && d0.dot(d1) > 0.0) {
        return;
    }
    // Linkskurve: außen liegt die rechte Seite (−n), sonst die linke.
    let sign = if cross > 0.0 { -1.0 } else { 1.0 };
    let n0 = Vec2::new(-d0.y, d0.x) * half * sign;
    let n1 = Vec2::new(-d1.y, d1.x) * half * sign;
    let at = prev.p1;
    let z = prev.z1;
    out.extend_from_slice(&[
        view.vertex(at, z, color, 0.0),
        view.vertex(at + n0, z, color, sign),
        view.vertex(at + n1, z, color, sign),
    ]);
}

/// Teil der Strecke (als Anteile 0…1), der in einem Rechteck um die Bildmitte liegt
/// (Liang-Barsky). `None`, wenn nichts davon im Rechteck liegt.
fn visible_range(seg: &Seg, half_extent: Vec2) -> Option<(f64, f64)> {
    let p0 = seg.p0.as_dvec2();
    let d = seg.p1.as_dvec2() - p0;
    let h = half_extent.as_dvec2();
    let (mut t0, mut t1) = (0.0_f64, 1.0_f64);
    for (p, q) in [
        (-d.x, p0.x + h.x),
        (d.x, h.x - p0.x),
        (-d.y, p0.y + h.y),
        (d.y, h.y - p0.y),
    ] {
        if p == 0.0 {
            if q < 0.0 {
                return None;
            }
        } else {
            let r = q / p;
            if p < 0.0 {
                t0 = t0.max(r);
            } else {
                t1 = t1.min(r);
            }
        }
    }
    (t0 < t1).then_some((t0, t1))
}

/// Läuft das Strichmuster ab `phase` über eine Strecke und gibt die Striche aus.
/// Gibt die Phase am Ende der Strecke zurück. Gezeichnet wird nur, was im Bild (mit Rand)
/// liegt; die Phase läuft über den abgeschnittenen Teil trotzdem weiter. Die Striche werden aus
/// ihrer laufenden Nummer berechnet (f64), nicht durch Aufsummieren, damit es immer endet.
fn emit_dashed(
    out: &mut Vec<StrokeVertex>,
    view: &StrokeView,
    seg: &Seg,
    pattern: [f32; 2],
    phase: f32,
    half: f32,
    color: [f32; 4],
) -> f32 {
    let dash = f64::from(pattern[0]);
    let period = dash + f64::from(pattern[1]);
    let len = f64::from((seg.p1 - seg.p0).length());
    if len <= 0.0 {
        return phase;
    }
    let phase0 = f64::from(phase);
    let next_phase = ((phase0 + len) % period) as f32;
    let guard = view.size_px.max_element() + half * 2.0;
    let Some((t0, t1)) = visible_range(seg, view.size_px * 0.5 + Vec2::splat(guard)) else {
        return next_phase;
    };
    let (s0, s1) = (t0 * len, t1 * len);
    let at = |s: f64| {
        let t = (s / len) as f32;
        (seg.p0.lerp(seg.p1, t), seg.z0 + (seg.z1 - seg.z0) * t)
    };
    let mut k = ((s0 + phase0) / period).floor().max(0.0);
    loop {
        let start = k * period - phase0;
        if start >= s1 {
            break;
        }
        let (a, b) = (start.max(s0), (start + dash).min(s1));
        if b > a {
            emit_quad(out, view, at(a), at(b), half, color);
        }
        k += 1.0;
    }
    next_phase
}

/// Polylinie als Dreiecke in Bildschirmbreite. `width_px` in physischen Pixeln; `dash_px` =
/// [Strich, Lücke] in Pixeln, das Muster läuft über die Stützstellen weiter. Teile hinter
/// der Kamera werden abgeschnitten.
pub fn push_stroke(
    out: &mut Vec<StrokeVertex>,
    view: &StrokeView,
    path: &[DVec3],
    width_px: f32,
    color: [f32; 4],
    dash_px: Option<[f32; 2]>,
) {
    push_stroke_phased(out, view, path, width_px, color, dash_px, 0.0);
}

/// Wie [`push_stroke`], das Strichmuster beginnt aber `phase_px` Pixel weit in seiner Periode
/// (0 = mit einem Strich). Zwei Aufrufe mit versetzten Mustern ergeben ein Muster aus
/// verschieden langen Strichen (Strichpunkt der Mittellinie).
pub fn push_stroke_phased(
    out: &mut Vec<StrokeVertex>,
    view: &StrokeView,
    path: &[DVec3],
    width_px: f32,
    color: [f32; 4],
    dash_px: Option<[f32; 2]>,
    phase_px: f32,
) {
    // Mit Saum der Kantenglättung (siehe [`STROKE_FEATHER_PX`]).
    let half = width_px * 0.5 + STROKE_FEATHER_PX;
    let pattern = dash_px.filter(|[d, g]| {
        *d > 0.0 && *g >= 0.0 && d.is_finite() && g.is_finite() && d + g >= MIN_DASH_PERIOD_PX
    });
    let mut phase = match pattern {
        Some([d, g]) if phase_px.is_finite() => phase_px.rem_euclid(d + g),
        _ => 0.0,
    };
    let mut prev: Option<Seg> = None;
    for pair in path.windows(2) {
        let (a, b) = (view.clip(pair[0]), view.clip(pair[1]));
        let Some((ca, cb)) = clip_segment(a, b) else {
            prev = None;
            continue;
        };
        let (p0, z0) = view.screen(ca);
        let (p1, z1) = view.screen(cb);
        let seg = Seg { p0, z0, p1, z1 };
        if !(p0.is_finite() && p1.is_finite() && z0.is_finite() && z1.is_finite()) {
            prev = None;
            continue;
        }
        // Abgeschnittene Anfänge schließen nicht an das Vorherige an.
        let connected = prev.is_some() && ca == a;
        // Strecken ohne Länge ändern weder Phase noch Anschluss.
        if (p1 - p0).length() <= 1e-6 {
            continue;
        }
        match pattern {
            Some(pat) => {
                if connected
                    && let Some(p) = &prev
                    && phase > 0.0
                    && phase < pat[0]
                {
                    emit_join(out, view, p, &seg, half, color);
                }
                phase = emit_dashed(out, view, &seg, pat, phase, half, color);
            }
            _ => {
                if connected && let Some(p) = &prev {
                    emit_join(out, view, p, &seg, half, color);
                }
                emit_quad(out, view, (p0, z0), (p1, z1), half, color);
            }
        }
        // Wurde am Ende abgeschnitten, hängt das nächste Stück nicht mehr an.
        prev = if cb == b { Some(seg) } else { None };
    }
}

/// Band zwischen zwei gleich langen Linienzügen `a` und `b` mit eigener Tiefe je Ecke, für kleine Zeichen
/// wie Punkte: [`push_stroke`] gibt der ganzen Breite die Tiefe der Linienmitte. `edges` ist der Wert der
/// Kantenglättung an `a` und `b` (siehe [`stroke_alpha`]; beide 0 = Fläche ohne Glättung). Stücke, die
/// vor der Nahebene liegen, fallen weg.
pub fn push_band(
    out: &mut Vec<StrokeVertex>,
    view: &StrokeView,
    a: &[DVec3],
    b: &[DVec3],
    edges: [f32; 2],
    color: [f32; 4],
) {
    let vertex = |p: DVec3, edge: f32| {
        let c = view.clip(p);
        if !plane_distances(c).iter().all(|d| *d >= 0.0) {
            return None;
        }
        let (px, z) = view.screen(c);
        (px.is_finite() && z.is_finite()).then(|| view.vertex(px, z, color, edge))
    };
    for (pa, pb) in a.windows(2).zip(b.windows(2)) {
        let corners = (
            vertex(pa[0], edges[0]),
            vertex(pa[1], edges[0]),
            vertex(pb[0], edges[1]),
            vertex(pb[1], edges[1]),
        );
        let (Some(a0), Some(a1), Some(b0), Some(b1)) = corners else {
            continue;
        };
        out.extend_from_slice(&[a0, b0, b1]);
        // Um einen Mittelpunkt (alle Ecken von `a` gleich) bleibt ein Fächer.
        if pa[0] != pa[1] {
            out.extend_from_slice(&[a0, b1, a1]);
        }
    }
}

/// Dreiecke (Profilflächen) projiziert; Teile hinter der Kamera werden abgeschnitten.
pub fn push_fill(
    out: &mut Vec<StrokeVertex>,
    view: &StrokeView,
    triangles: &[[DVec3; 3]],
    color: [f32; 4],
) {
    for tri in triangles {
        let mut poly: Vec<Vec4> = tri.iter().map(|p| view.clip(*p)).collect();
        for plane in 0..2 {
            poly = clip_polygon(&poly, plane);
            if poly.len() < 3 {
                break;
            }
        }
        if poly.len() < 3 {
            continue;
        }
        let pts: Vec<(Vec2, f32)> = poly.iter().map(|c| view.screen(*c)).collect();
        if pts.iter().any(|(p, z)| !(p.is_finite() && z.is_finite())) {
            continue;
        }
        for i in 1..pts.len() - 1 {
            for (p, z) in [pts[0], pts[i], pts[i + 1]] {
                out.push(view.vertex(p, z, color, 0.0));
            }
        }
    }
}

/// Sutherland-Hodgman gegen eine der Ebenen aus `plane_distances`.
fn clip_polygon(poly: &[Vec4], plane: usize) -> Vec<Vec4> {
    let mut out = Vec::with_capacity(poly.len() + 1);
    for i in 0..poly.len() {
        let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
        let (da, db) = (plane_distances(a)[plane], plane_distances(b)[plane]);
        if da >= 0.0 {
            out.push(a);
        }
        if (da >= 0.0) != (db >= 0.0) {
            out.push(a + (b - a) * (da / (da - db)));
        }
    }
    out
}
