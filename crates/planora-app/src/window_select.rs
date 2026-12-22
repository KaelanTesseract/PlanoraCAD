//! Fenster- und Freihandauswahl der 3D-Ansicht (TP 8, Spec §5.3): reine Geometrie, ohne egui.
//!
//! Der Bereich ([`Region`]) ist ein Rechteck oder ein geschlossener Freihand-Linienzug in
//! Bildschirmpunkten. Ohne Kreuzung zählt nur, was ganz drin liegt (alle Punkte); mit Kreuzung
//! alles, was ihn berührt (ein Punkt drin, oder ein Strich bzw. Dreieck schneidet den Rand).
//! Punkte hinter der Kamera sind nie drin. Ohne „Durch alles wählen“ muss ein Element irgendwo
//! unverdeckt sein: Strahl von der Kamera gegen die `PickBvh` aller sichtbaren Körper (und gegen
//! Konstruktionsebenen wie beim Klick). Zuerst höchstens [`MAX_PROBES_PER_ITEM`] Prüfpunkte;
//! ist keiner sichtbar, ein Raster aus Bildpunkt-Proben ([`RASTER_STEP_PX`], höchstens
//! [`MAX_RASTER_PROBES`]) über die zugewandten Dreiecke bzw. entlang der Kante, damit auch ein
//! schmaler sichtbarer Streifen zählt. Die Enden einer Kante zählen nicht. Ausgeblendetes und
//! von Slice/Querschnitt Weggeschnittenes zählt wie bei [`AppState::pick_with`] nicht.
//!
//! [`find`] läuft in Durchgängen (Körper, Skizzen, Konstruktion, Leinwände) über einen
//! gemeinsamen [`Ctx`]; ein weiterer Durchgang (etwa Skizzenprofile für Dialoge, Task 6) kommt
//! als eigene Funktion daneben, ohne die anderen zu ändern.

use crate::select_filter::SelectFilter;
use crate::state::{AppState, BodyKind};
use glam::{DMat4, Mat4, Vec2};
use planora_feature::UcsPart;
use planora_kernel::{Edge, Id};
use planora_math::DVec3;
use planora_mesh::{FaceRange, Mesh};
use planora_render::{
    Cuts, EdgeRef, FaceRef, OrbitCamera, Pick, PlaneRect, Projection, Ray, pick_plane,
};
use std::cell::Cell;
use std::collections::{HashMap, HashSet};

/// Höchstzahl der Prüfpunkte je Element in der ersten Stufe der Verdeckung (Spec §5.3: feste
/// Zahl). Gewählt im Bau von TP 8 Task 4: genug, damit ein meist sichtbares Element gleich
/// gefunden wird (zuerst Stellen im Bereich und der Kamera zugewandte Dreiecke), und klein genug
/// für ein Fenster über einige tausend Flächen in wenigen Millisekunden. Was hier verdeckt
/// bleibt, prüft das Raster ([`RASTER_STEP_PX`]) nach.
pub const MAX_PROBES_PER_ITEM: usize = 16;

/// Relative Toleranz der Verdeckung (Anteil der Strahllänge, mindestens 1 mm Bezug): Ein
/// Prüfpunkt gilt als verdeckt, wenn der erste Treffer davor liegt. Wie beim Klick auf fertige
/// Skizzen (`1e-3`), damit Punkte auf der eigenen Fläche nicht von ihr selbst verdeckt werden.
pub const OCCLUSION_EPS: f64 = 1.0e-3;

/// Zusätzliche Toleranz der Verdeckung in Bildpunkten (Weltmaß eines Bildpunkts in der Tiefe
/// des Prüfpunkts): Kanten und Ecken liegen auf dem Rand der Dreiecke, deren Netz bei
/// gekrümmten Flächen etwas von der Kante abweicht (wie die Toleranz in `pick_edge`).
const OCCLUSION_PX: f64 = 2.0;

/// Rand um das Bildrechteck eines Körpers beim Aussortieren der Verdecker (Rundung der
/// Abbildung in f32).
const BOX_MARGIN_PX: f32 = 2.0;

/// Abstand der Rasterproben in Bildpunkten (zweite Stufe der Verdeckung, Handtest-Befund 1):
/// Findet die erste Stufe keinen sichtbaren Prüfpunkt, wird die Bildfläche der zugewandten
/// Dreiecke bzw. die Bildlänge der Kante in diesem Abstand abgetastet, damit auch ein schmaler
/// sichtbarer Streifen zählt.
pub const RASTER_STEP_PX: f32 = 4.0;

/// Höchstzahl der Rasterproben je Element; bei größerer Bildfläche wächst der Abstand. Die Proben
/// laufen grob nach fein (erst jedes 2⁸-te Rasterfeld, dann dazwischen), ein sichtbares Element
/// ist also meist nach wenigen Proben gefunden; nur ganz verdeckte zahlen alle.
pub const MAX_RASTER_PROBES: usize = 1024;

/// Rasterproben halten diesen Abstand in Bildpunkten zum Umriss der geprüften Dreiecke (nicht
/// zu inneren Dreieckskanten) und zu den Enden einer Kante: Dort stößt das Element an seinen
/// Verdecker (Ecke auf dem Umriss, verdeckte Fläche unter einem aufsitzenden Körper), und die
/// Toleranz der Verdeckung (`OCCLUSION_EPS`, `OCCLUSION_PX`) ließe eine verdeckte Stelle als
/// sichtbar durchgehen.
const RASTER_INSET_PX: f32 = 4.0;

/// Höchstzahl der Rasterstrahlen je Aufruf von [`find`], über alle Elemente geteilt (Runde 2
/// der Handtest-Nacharbeit): Viele ganz verdeckte Elemente (große Platte vor vielen Teilen)
/// zahlten sonst je bis zu [`MAX_RASTER_PROBES`] Strahlen und rissen die Zeitgrenze. Ist der
/// Vorrat aufgebraucht, gilt für die übrigen Elemente nur noch die erste Stufe.
pub const MAX_RASTER_RAYS: usize = 8192;

/// Bereich einer Fenster- oder Freihandauswahl in Bildschirmpunkten (Ursprung oben links).
#[derive(Clone, Debug, PartialEq)]
pub enum Region {
    /// Rechteck vom Start `a` zum Ende `b` des Ziehens.
    Rect { a: Vec2, b: Vec2 },
    /// Freihand: der Linienzug in Zeichenreihenfolge, beim Loslassen geschlossen.
    Lasso(Vec<Vec2>),
}

impl Region {
    /// Kreuzung (alles Berührte) statt Fenster (nur Umschlossenes)? Rechteck: von rechts nach
    /// links gezogen; Freihand: siehe [`lasso_crossing`].
    pub fn crossing(&self) -> bool {
        match self {
            Region::Rect { a, b } => b.x < a.x,
            Region::Lasso(points) => lasso_crossing(points),
        }
    }

    /// Der Rand als Vieleck.
    fn polygon(&self) -> Vec<Vec2> {
        match self {
            Region::Rect { a, b } => vec![*a, Vec2::new(b.x, a.y), *b, Vec2::new(a.x, b.y)],
            Region::Lasso(points) => points.clone(),
        }
    }
}

/// Richtungsregel der Freihandauswahl: Liegt der letzte Punkt links vom ersten, ist es eine
/// Kreuzung, sonst ein Fenster (Spec §5.3). Die Fusion-Hilfe widerspricht sich hier; der
/// Handtest vergleicht mit Fusion, deshalb steht die Regel allein in dieser Funktion.
pub fn lasso_crossing(points: &[Vec2]) -> bool {
    match (points.first(), points.last()) {
        (Some(first), Some(last)) => last.x < first.x,
        _ => false,
    }
}

/// Alles, was der Bereich `region` nach den Regeln von Spec §5.3 wählt, in stabiler Reihenfolge:
/// Körper nach Index (je Körper: ganzer Körper, sonst Flächen, Kanten, Ecken nach Kennung),
/// danach Skizzenkurven und -punkte, Konstruktionsebenen, Achsen, Grundebenen und Leinwände.
/// Gröbste erlaubte Art: Ist `filter.bodies` an, gibt ein getroffener Körper `Pick::Body` und
/// keine seiner Flächen, Kanten oder Ecken. Netzkörper zählen nur als ganze Körper unter
/// `filter.mesh_bodies`. Leer bei ungültiger Kamera, Ansicht oder Bereich.
pub fn find(
    state: &AppState,
    cam: &OrbitCamera,
    viewport: Vec2,
    region: &Region,
    filter: &SelectFilter,
) -> Vec<Pick> {
    let Some(ctx) = Ctx::new(state, cam, viewport, region, filter) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    pass_bodies(&ctx, filter, &mut out);
    if filter.sketch_curves || filter.sketch_points {
        pass_sketches(&ctx, filter, &mut out);
    }
    if filter.construction {
        pass_construction(&ctx, &mut out);
    }
    if filter.canvas {
        pass_canvases(&ctx, &mut out);
    }
    out
}

/// Ein Punkt nach dem Abbilden auf den Bildschirm.
#[derive(Clone, Copy, Debug)]
enum Pt {
    /// Von Slice oder Querschnitt weggeschnitten: zählt nicht mit.
    Cut,
    /// Hinter der Kamera (oder nicht endlich): nie im Bereich.
    Behind,
    At(Vec2),
}

impl Pt {
    fn at(self) -> Option<Vec2> {
        match self {
            Pt::At(s) => Some(s),
            _ => None,
        }
    }
}

/// Der Bereich als Vieleck mit Hüllrechteck.
struct Shape {
    pts: Vec<Vec2>,
    min: Vec2,
    max: Vec2,
    /// Konvex (Rechteck): Dann liegt ein Strich mit beiden Enden drin ganz drin.
    convex: bool,
}

impl Shape {
    fn new(region: &Region) -> Option<Shape> {
        let pts = region.polygon();
        if pts.len() < 3 || pts.iter().any(|p| !p.is_finite()) {
            return None;
        }
        let min = pts
            .iter()
            .copied()
            .fold(Vec2::splat(f32::INFINITY), Vec2::min);
        let max = pts
            .iter()
            .copied()
            .fold(Vec2::splat(f32::NEG_INFINITY), Vec2::max);
        if !(max.x > min.x && max.y > min.y) {
            return None;
        }
        Some(Shape {
            pts,
            min,
            max,
            convex: matches!(region, Region::Rect { .. }),
        })
    }

    /// Überlappt das Rechteck `lo`..`hi` das Hüllrechteck?
    fn box_overlaps(&self, lo: Vec2, hi: Vec2) -> bool {
        !(hi.x < self.min.x || lo.x > self.max.x || hi.y < self.min.y || lo.y > self.max.y)
    }

    /// Liegt `p` im Bereich? Gerade-ungerade-Regel (in f64, auch für sehr große Werte).
    fn contains(&self, p: Vec2) -> bool {
        if !self.box_overlaps(p, p) {
            return false;
        }
        let (px, py) = (f64::from(p.x), f64::from(p.y));
        let mut inside = false;
        let n = self.pts.len();
        for i in 0..n {
            let a = self.pts[i].as_dvec2();
            let b = self.pts[(i + 1) % n].as_dvec2();
            if (a.y > py) != (b.y > py) {
                let x = a.x + (py - a.y) / (b.y - a.y) * (b.x - a.x);
                if px < x {
                    inside = !inside;
                }
            }
        }
        inside
    }

    /// Schneidet der Strich `a`–`b` den Rand?
    fn crosses(&self, a: Vec2, b: Vec2) -> bool {
        if !self.box_overlaps(a.min(b), a.max(b)) {
            return false;
        }
        let n = self.pts.len();
        (0..n).any(|i| segments_cross(a, b, self.pts[i], self.pts[(i + 1) % n]))
    }

    /// Berührt (überlappt) das Dreieck `t` den Bereich?
    fn touches_triangle(&self, t: [Vec2; 3]) -> bool {
        if !self.box_overlaps(t[0].min(t[1]).min(t[2]), t[0].max(t[1]).max(t[2])) {
            return false;
        }
        t.iter().any(|p| self.contains(*p))
            || (0..3).any(|i| self.crosses(t[i], t[(i + 1) % 3]))
            // Bereich ganz im Dreieck: ein Randpunkt genügt.
            || in_triangle(self.pts[0], t)
    }
}

/// Orientierung von `c` zu `a`→`b` (in f64).
fn orient(a: Vec2, b: Vec2, c: Vec2) -> f64 {
    let (a, b, c) = (a.as_dvec2(), b.as_dvec2(), c.as_dvec2());
    (b - a).perp_dot(c - a)
}

/// Schneiden oder berühren sich die Striche `p1`–`p2` und `q1`–`q2`?
fn segments_cross(p1: Vec2, p2: Vec2, q1: Vec2, q2: Vec2) -> bool {
    let (lo_p, hi_p, lo_q, hi_q) = (p1.min(p2), p1.max(p2), q1.min(q2), q1.max(q2));
    if hi_p.x < lo_q.x || hi_q.x < lo_p.x || hi_p.y < lo_q.y || hi_q.y < lo_p.y {
        return false;
    }
    let d1 = orient(q1, q2, p1);
    let d2 = orient(q1, q2, p2);
    let d3 = orient(p1, p2, q1);
    let d4 = orient(p1, p2, q2);
    d1 * d2 <= 0.0 && d3 * d4 <= 0.0
}

/// Liegt `p` im Dreieck `t` (Rand eingeschlossen)?
fn in_triangle(p: Vec2, t: [Vec2; 3]) -> bool {
    let d = [
        orient(t[0], t[1], p),
        orient(t[1], t[2], p),
        orient(t[2], t[0], p),
    ];
    let neg = d.iter().any(|v| *v < 0.0);
    let pos = d.iter().any(|v| *v > 0.0);
    !(neg && pos) && d.iter().all(|v| v.is_finite())
}

/// Stufe einer Rasterzahl für die Reihenfolge grob nach fein: Zahl der Nullbits am Ende (höchstens
/// 8, die 0 hat 8).
fn level(i: i64) -> u32 {
    i.trailing_zeros().min(8)
}

/// Ruft `f(ix, iy, p)` für jede Rastermitte `p = ((ix + ½)·step, (iy + ½)·step)` im Dreieck `t`
/// auf (Zeile für Zeile, nur die Spannen im Dreieck; Raster am Bildursprung, damit benachbarte
/// Dreiecke dasselbe Raster teilen).
fn raster_triangle(t: [Vec2; 3], step: f64, mut f: impl FnMut(i64, i64, Vec2)) {
    let t = t.map(|p| p.as_dvec2());
    let lo = t[0].min(t[1]).min(t[2]);
    let hi = t[0].max(t[1]).max(t[2]);
    if !(lo.is_finite() && hi.is_finite()) {
        return;
    }
    let row0 = (lo.y / step - 0.5).ceil() as i64;
    let row1 = (hi.y / step - 0.5).floor() as i64;
    for iy in row0..=row1 {
        let y = (iy as f64 + 0.5) * step;
        // Schnitt der Zeile mit den drei Kanten.
        let (mut x0, mut x1) = (f64::INFINITY, f64::NEG_INFINITY);
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            if (a.y <= y && y <= b.y) || (b.y <= y && y <= a.y) {
                let x = if (b.y - a.y).abs() < 1e-12 {
                    a.x
                } else {
                    a.x + (y - a.y) / (b.y - a.y) * (b.x - a.x)
                };
                x0 = x0.min(x);
                x1 = x1.max(x);
            }
        }
        if x0 > x1 {
            continue;
        }
        let col0 = (x0 / step - 0.5).ceil() as i64;
        let col1 = (x1 / step - 0.5).floor() as i64;
        for ix in col0..=col1 {
            let p = glam::DVec2::new((ix as f64 + 0.5) * step, y);
            f(ix, iy, p.as_vec2());
        }
    }
}

/// Liegt `p` mindestens [`RASTER_INSET_PX`] von allen Randstrichen `outline` entfernt?
fn inset(p: Vec2, outline: &[(Vec2, Vec2)]) -> bool {
    let r = RASTER_INSET_PX;
    outline.iter().all(|(a, b)| {
        // Schneller Ausschluss über das Rechteck des Strichs.
        if p.x < a.x.min(b.x) - r
            || p.x > a.x.max(b.x) + r
            || p.y < a.y.min(b.y) - r
            || p.y > a.y.max(b.y) + r
        {
            return true;
        }
        let ab = *b - *a;
        let t = if ab.length_squared() > 0.0 {
            ((p - *a).dot(ab) / ab.length_squared()).clamp(0.0, 1.0)
        } else {
            0.0
        };
        p.distance(*a + ab * t) >= r
    })
}

/// Ein Prüfpunkt mit Rang (kleiner = zuerst genommen).
type Cand = (u8, DVec3);

/// Höchstens [`MAX_PROBES_PER_ITEM`] Prüfpunkte, die besten Ränge zuerst; aus einem Rang, der
/// nicht mehr ganz passt, gleichmäßig verteilt.
fn choose_probes(mut cands: Vec<Cand>) -> Vec<DVec3> {
    cands.sort_by_key(|c| c.0);
    let mut out = Vec::with_capacity(MAX_PROBES_PER_ITEM.min(cands.len()));
    let mut i = 0;
    while i < cands.len() && out.len() < MAX_PROBES_PER_ITEM {
        let rank = cands[i].0;
        let end = cands[i..]
            .iter()
            .position(|c| c.0 != rank)
            .map_or(cands.len(), |k| i + k);
        let group = &cands[i..end];
        let room = MAX_PROBES_PER_ITEM - out.len();
        if group.len() <= room {
            out.extend(group.iter().map(|c| c.1));
        } else {
            out.extend((0..room).map(|k| group[k * group.len() / room].1));
        }
        i = end;
    }
    out
}

/// Was alle Durchgänge teilen: Kamera, Bereich, Schnitte und Verdecker.
struct Ctx<'a> {
    state: &'a AppState,
    /// Kamera des Fensters, in dem gesucht wird.
    cam: OrbitCamera,
    viewport: Vec2,
    view_proj: Mat4,
    inv: DMat4,
    eye: DVec3,
    /// Bei Parallelprojektion `back()` (vom Bild zur Kamera, für alle Punkte gleich), sonst
    /// `None` (Richtung zum Auge `eye`).
    ortho_back: Option<DVec3>,
    shape: Shape,
    crossing: bool,
    through: bool,
    cuts: Cuts,
    /// Die sichtbaren Körper (einmal vorab bestimmt; der Blick ins Dokument je Körper kostet)
    /// mit ihrem Bildrechteck (`None`: teils hinter der Kamera, immer prüfen).
    shown: Vec<(usize, Option<(Vec2, Vec2)>)>,
    /// Konstruktionsebenen als Verdecker (nur bei eingeschalteter Konstruktionsgeometrie, wie
    /// beim Klick).
    planes: Vec<PlaneRect>,
    /// Restlicher Vorrat an Rasterstrahlen ([`MAX_RASTER_RAYS`]).
    raster_left: Cell<usize>,
}

impl<'a> Ctx<'a> {
    fn new(
        state: &'a AppState,
        cam: &OrbitCamera,
        viewport: Vec2,
        region: &Region,
        filter: &SelectFilter,
    ) -> Option<Ctx<'a>> {
        if !(viewport.is_finite() && viewport.x >= 1.0 && viewport.y >= 1.0) {
            return None;
        }
        let view_proj = cam.view_proj();
        if !view_proj.is_finite() {
            return None;
        }
        let inv = view_proj.as_dmat4().inverse();
        let eye = cam.eye().as_dvec3();
        if !inv.is_finite() || !eye.is_finite() {
            return None;
        }
        let planes = if filter.construction && !filter.through {
            // Gesperrte Ebenen und BKS (Spec §8) verdecken bei der Wahl nichts.
            let children = state
                .ucs_plane_rects()
                .into_iter()
                .filter(|(id, _, _)| !state.is_feature_locked(*id))
                .map(|(_, _, r)| r);
            let planes = state
                .plane_rects()
                .into_iter()
                .filter(|(id, _)| !state.is_feature_locked(*id))
                .map(|(_, r)| r);
            planes.chain(children).collect()
        } else {
            Vec::new()
        };
        Some(Ctx {
            state,
            cam: *cam,
            viewport,
            view_proj,
            inv,
            eye,
            ortho_back: (cam.projection == Projection::Orthographic).then(|| cam.back().as_dvec3()),
            shape: Shape::new(region)?,
            crossing: region.crossing(),
            through: filter.through,
            cuts: state.active_cuts(),
            // Gesperrte Körper (Spec §8) sind für die Wahl durchsichtig: weder Treffer noch
            // Verdecker.
            shown: (0..state.bodies.len())
                .filter(|j| state.is_body_pickable(*j))
                .map(|j| (j, screen_box(&view_proj, viewport, state.bodies[j].bounds)))
                .collect(),
            planes,
            raster_left: Cell::new(MAX_RASTER_RAYS),
        })
    }

    /// Zeigt die Normale `n` am Punkt `c` von der Kamera weg? Perspektivisch vom Auge aus
    /// gesehen, parallel gegen die feste Blickrichtung (das virtuelle Auge kann dort sogar hinter
    /// `c` liegen).
    fn faces_away(&self, n: DVec3, c: DVec3) -> bool {
        match self.ortho_back {
            Some(back) => n.dot(back) < 0.0,
            None => n.dot(c - self.eye) > 0.0,
        }
    }

    /// Nimmt einen Rasterstrahl aus dem Vorrat; `false`, wenn er aufgebraucht ist.
    fn take_raster_ray(&self) -> bool {
        let left = self.raster_left.get();
        if left == 0 {
            return false;
        }
        self.raster_left.set(left - 1);
        true
    }

    /// Bildschirmlage eines Weltpunkts (ohne Schnittprüfung); `None` hinter der Kamera.
    fn screen(&self, p: DVec3) -> Option<Vec2> {
        OrbitCamera::project_with(&self.view_proj, p.as_vec3(), self.viewport)
            .filter(|s| s.is_finite())
    }

    /// Weltpunkt auf dem Bildschirm, mit Schnitten.
    fn pt(&self, p: DVec3) -> Pt {
        if self.cuts.cuts(p) {
            Pt::Cut
        } else {
            self.screen(p).map_or(Pt::Behind, Pt::At)
        }
    }

    /// Der Strahl der Kamera durch die Bildschirmstelle `s` (wie `OrbitCamera::ray`, mit der
    /// einmal berechneten Inversen). Gilt für beide Projektionen: Der Ursprung liegt auf der
    /// Nahebene (parallel weit hinter dem virtuellen Auge), sichtbare Punkte haben `t ≥ 0`.
    fn ray(&self, s: Vec2) -> (DVec3, DVec3) {
        let ndc = glam::DVec2::new(
            2.0 * f64::from(s.x) / f64::from(self.viewport.x) - 1.0,
            1.0 - 2.0 * f64::from(s.y) / f64::from(self.viewport.y),
        );
        let near = self.inv.project_point3(DVec3::new(ndc.x, ndc.y, 0.0));
        let far = self.inv.project_point3(DVec3::new(ndc.x, ndc.y, 1.0));
        (near, (far - near).normalize())
    }

    /// Ist der Weltpunkt `p` von der Kamera aus zu sehen? Verdecker sind sichtbare Körper (mit
    /// Slice und Querschnitt) und, wenn `with_planes`, Konstruktionsebenen.
    fn visible(&self, p: DVec3, with_planes: bool) -> bool {
        let Some(s) = self.screen(p) else {
            return false;
        };
        let (origin, dir) = self.ray(s);
        if !dir.is_finite() {
            return false;
        }
        let along = (p - origin).dot(dir);
        // Abstand vom Auge; parallel vom virtuellen Auge, denn der Strahlursprung liegt dort weit
        // dahinter (ein Bruchteil der Strahllänge wäre viel zu grob).
        let depth = self.cam.eye_depth(along).abs();
        let pixel_world = f64::from(self.cam.world_per_pixel(depth as f32, self.viewport.y));
        let limit = along - OCCLUSION_EPS * depth.max(1.0) - OCCLUSION_PX * pixel_world;
        // Nur Körper, deren Bildrechteck die Stelle enthält, können sie verdecken.
        let near: Vec<usize> = self
            .shown
            .iter()
            .filter(|(_, r)| {
                r.is_none_or(|(lo, hi)| {
                    let m = Vec2::splat(BOX_MARGIN_PX);
                    s.cmpge(lo - m).all() && s.cmple(hi + m).all()
                })
            })
            .map(|(j, _)| *j)
            .collect();
        if self
            .state
            .body_hit_distance_among(origin, dir, self.cuts, &near)
            .is_some_and(|hit| hit < limit)
        {
            return false;
        }
        let ray = Ray { origin, dir };
        !(with_planes
            && self
                .planes
                .iter()
                .any(|r| pick_plane(&ray, r).is_some_and(|t| t < limit)))
    }

    /// Mindestens ein Prüfpunkt sichtbar (oder „Durch alles wählen“)?
    fn any_visible(&self, cands: Vec<Cand>, with_planes: bool) -> bool {
        self.through
            || choose_probes(cands)
                .into_iter()
                .any(|p| self.visible(p, with_planes))
    }

    /// Rang eines Prüfpunkts an der Bildschirmstelle `s`: im Bereich zuerst.
    fn rank(&self, s: Vec2) -> u8 {
        u8::from(!self.shape.contains(s))
    }

    /// Wählt der Bereich den Linienzug `world` (Kante, Achse)? Geometrie und Verdeckung; die
    /// Punkte werden geschnitten (`cut`) oder nicht (Skizzen schneiden Slice und Querschnitt
    /// nicht).
    fn polyline_hit(&self, world: &[DVec3], cut: bool, with_planes: bool) -> bool {
        let pts: Vec<Pt> = world
            .iter()
            .map(|p| {
                if cut {
                    self.pt(*p)
                } else {
                    self.screen(*p).map_or(Pt::Behind, Pt::At)
                }
            })
            .collect();
        if !self.polyline_geometry(&pts) {
            return false;
        }
        if self.through {
            return true;
        }
        // Prüfpunkte: Strichmitten vor inneren Stützpunkten (die Enden einer Kante liegen genau
        // an Nachbarflächen, die Mitte nicht); im Bereich zuerst. Die beiden Enden des
        // Linienzugs zählen nicht: Eine verdeckte Kante, die an einer Ecke auf dem Umriss endet,
        // wäre sonst über diese Ecke sichtbar (Handtest-Befund 2).
        let mut cands: Vec<Cand> = Vec::new();
        let last = pts.len().saturating_sub(1);
        for (i, p) in pts.iter().enumerate() {
            if let Some(s) = p.at()
                && i != 0
                && i != last
            {
                cands.push((self.rank(s) * 2 + 1, world[i]));
            }
            if let Some(q) = pts.get(i + 1)
                && p.at().is_some()
                && q.at().is_some()
            {
                let m = (world[i] + world[i + 1]) * 0.5;
                if let Some(s) = self.screen(m) {
                    cands.push((self.rank(s) * 2, m));
                }
            }
        }
        self.any_visible(cands, with_planes)
            || self.polyline_raster_visible(world, &pts, cut, with_planes)
    }

    /// Zweite Stufe für einen Linienzug: Proben im Abstand [`RASTER_STEP_PX`] entlang seiner
    /// Bildlänge (nur Striche mit beiden Enden im Bild), mit [`RASTER_INSET_PX`] Abstand zu den
    /// Enden des Linienzugs und nur im Bereich.
    fn polyline_raster_visible(
        &self,
        world: &[DVec3],
        pts: &[Pt],
        cut: bool,
        with_planes: bool,
    ) -> bool {
        // Bildlänge vom Anfang bis zum Beginn jedes Strichs (Striche ohne Bildlage zählen nicht).
        let segs: Vec<(usize, Vec2, Vec2)> = (0..pts.len().saturating_sub(1))
            .filter_map(|i| Some((i, pts[i].at()?, pts[i + 1].at()?)))
            .collect();
        let total: f32 = segs.iter().map(|(_, a, b)| a.distance(*b)).sum();
        let span = total - 2.0 * RASTER_INSET_PX;
        if !(span.is_finite() && span > 0.0) || self.raster_left.get() == 0 {
            return false;
        }
        let step = RASTER_STEP_PX.max(span / MAX_RASTER_PROBES as f32);
        let count = (span / step).floor() as usize + 1;
        let mut order: Vec<usize> = (0..count.min(MAX_RASTER_PROBES)).collect();
        order.sort_by_key(|k| std::cmp::Reverse(level(*k as i64)));
        order.into_iter().any(|k| {
            let mut u = RASTER_INSET_PX + k as f32 * step;
            for (i, a, b) in &segs {
                let len = a.distance(*b);
                if u > len {
                    u -= len;
                    continue;
                }
                let t = if len > 0.0 { u / len } else { 0.0 };
                if !self.shape.contains(a.lerp(*b, t)) {
                    return false;
                }
                let p = world[*i].lerp(world[*i + 1], f64::from(t));
                return !(cut && self.cuts.cuts(p))
                    && self.take_raster_ray()
                    && self.visible(p, with_planes);
            }
            false
        })
    }

    /// Zweite Stufe für Dreiecke (Fläche, Körper): Rasterproben im Abstand [`RASTER_STEP_PX`] in
    /// der Bildfläche der zugewandten Dreiecke mit allen Ecken im Bild, mit [`RASTER_INSET_PX`]
    /// Abstand zum Umriss dieser Dreiecke und nur im Bereich, höchstens [`MAX_RASTER_PROBES`]
    /// Strahlen und nur aus dem Vorrat [`MAX_RASTER_RAYS`]; der Weltpunkt liegt auf dem Dreieck unter
    /// der Probe. Abgewandte Dreiecke zählen hier nicht (ein geschlossener Körper verdeckt sie
    /// selbst; für offene Flächen und Schnitte bleibt die erste Stufe).
    fn triangles_raster_visible(
        &self,
        mesh: &Mesh,
        pos: &[Pt],
        tri_list: &[[u32; 3]],
        with_planes: bool,
    ) -> bool {
        if self.raster_left.get() == 0 {
            return false;
        }
        let normals = mesh.normals.len() == mesh.positions.len();
        let corner = |i: u32| pos.get(i as usize).and_then(|p| p.at());
        let tris: Vec<(&[u32; 3], [Vec2; 3])> = tri_list
            .iter()
            .filter_map(|t| Some((t, [corner(t[0])?, corner(t[1])?, corner(t[2])?])))
            .filter(|(t, _)| {
                !normals || {
                    let c = (mesh.positions[t[0] as usize]
                        + mesh.positions[t[1] as usize]
                        + mesh.positions[t[2] as usize])
                        / 3.0;
                    let n = mesh.normals[t[0] as usize]
                        + mesh.normals[t[1] as usize]
                        + mesh.normals[t[2] as usize];
                    !self.faces_away(n, c)
                }
            })
            .collect();
        let area: f64 = tris
            .iter()
            .map(|(_, s)| orient(s[0], s[1], s[2]).abs() * 0.5)
            .sum();
        if !(area.is_finite() && area > 0.0) {
            return false;
        }
        let step = f64::from(RASTER_STEP_PX).max((area / MAX_RASTER_PROBES as f64).sqrt());
        // Umriss der zugewandten Dreiecke: Striche, die nur ein Dreieck der Menge hat (innere
        // Diagonalen zählen nicht, sonst fielen bei schmalen Streifendreiecken gekrümmter Flächen
        // alle Proben weg).
        let mut uses: HashMap<(u32, u32), (usize, Vec2, Vec2)> = HashMap::new();
        for (t, s) in &tris {
            for k in 0..3 {
                let (i, j) = (t[k], t[(k + 1) % 3]);
                uses.entry((i.min(j), i.max(j)))
                    .or_insert((0, s[k], s[(k + 1) % 3]))
                    .0 += 1;
            }
        }
        let outline: Vec<(Vec2, Vec2)> = uses
            .into_values()
            .filter(|(n, _, _)| *n == 1)
            .map(|(_, a, b)| (a, b))
            .collect();
        // (Stufe, Dreieck, Bildstelle)
        let mut samples: Vec<(u32, usize, Vec2)> = Vec::new();
        for (ti, (_, s)) in tris.iter().enumerate() {
            raster_triangle(*s, step, |ix, iy, p| {
                samples.push((level(ix).min(level(iy)), ti, p));
            });
        }
        samples.sort_by_key(|(l, _, _)| std::cmp::Reverse(*l));
        let mut rays = 0;
        samples.into_iter().any(|(_, ti, s)| {
            if rays >= MAX_RASTER_PROBES || !self.shape.contains(s) || !inset(s, &outline) {
                return false;
            }
            let t = tris[ti].0;
            let p = |k: usize| mesh.positions[t[k] as usize];
            let n = (p(1) - p(0)).cross(p(2) - p(0));
            let (origin, dir) = self.ray(s);
            let d = dir.dot(n);
            if d.abs() < 1e-12 || !dir.is_finite() {
                return false;
            }
            let w = origin + dir * ((p(0) - origin).dot(n) / d);
            if !w.is_finite() || self.cuts.cuts(w) || !self.take_raster_ray() {
                return false;
            }
            rays += 1;
            self.visible(w, with_planes)
        })
    }

    /// Nur die Geometrie eines Linienzugs (ohne Verdeckung).
    fn polyline_geometry(&self, pts: &[Pt]) -> bool {
        let mut segments = pts
            .windows(2)
            .filter_map(|w| Some((w[0].at()?, w[1].at()?)));
        if self.crossing {
            pts.iter()
                .any(|p| p.at().is_some_and(|s| self.shape.contains(s)))
                || segments.any(|(a, b)| self.shape.crosses(a, b))
        } else {
            self.points_enclosed(pts.iter().copied())
                && (self.shape.convex || !segments.any(|(a, b)| self.shape.crosses(a, b)))
        }
    }

    /// Sind alle (nicht weggeschnittenen) Punkte vor der Kamera und im Bereich, und gibt es
    /// mindestens einen?
    fn points_enclosed(&self, pts: impl Iterator<Item = Pt>) -> bool {
        let mut any = false;
        for p in pts {
            match p {
                Pt::Cut => {}
                Pt::Behind => return false,
                Pt::At(s) => {
                    if !self.shape.contains(s) {
                        return false;
                    }
                    any = true;
                }
            }
        }
        any
    }

    /// Wählt der Bereich die Dreiecke `tris` (Indizes in `mesh.positions`, abgebildet in
    /// `pos`)? `outline` sind die Randstriche für nicht konvexe Bereiche (leer: die
    /// Dreieckskanten).
    fn triangles_hit(
        &self,
        mesh: &Mesh,
        pos: &[Pt],
        tris: &[u32],
        outline: &[(Vec2, Vec2)],
        with_planes: bool,
    ) -> bool {
        let corner = |i: u32| pos.get(i as usize).copied().unwrap_or(Pt::Behind);
        let tri_pts =
            |t: &[u32; 3]| Some([corner(t[0]).at()?, corner(t[1]).at()?, corner(t[2]).at()?]);
        let (tri_list, _) = tris.as_chunks::<3>();
        let geometry = if self.crossing {
            tris.iter()
                .any(|&i| corner(i).at().is_some_and(|s| self.shape.contains(s)))
                || tri_list
                    .iter()
                    .filter_map(tri_pts)
                    .any(|t| self.shape.touches_triangle(t))
        } else {
            self.points_enclosed(tris.iter().map(|&i| corner(i)))
                && (self.shape.convex
                    || if outline.is_empty() {
                        !tri_list
                            .iter()
                            .filter_map(tri_pts)
                            .any(|t| (0..3).any(|k| self.shape.crosses(t[k], t[(k + 1) % 3])))
                    } else {
                        !outline.iter().any(|(a, b)| self.shape.crosses(*a, *b))
                    })
        };
        if !geometry {
            return false;
        }
        if self.through {
            return true;
        }
        // Prüfpunkte: Schwerpunkte der Dreiecke; im Bereich und der Kamera zugewandt zuerst
        // (Rückseiten eines geschlossenen Körpers sind immer von ihm selbst verdeckt).
        let normals = mesh.normals.len() == mesh.positions.len();
        let cands: Vec<Cand> = tri_list
            .iter()
            .filter(|t| tri_pts(t).is_some())
            .filter_map(|t| {
                let p = |k: usize| mesh.positions[t[k] as usize];
                let c = (p(0) + p(1) + p(2)) / 3.0;
                let s = self.screen(c)?;
                let back = normals && {
                    let n = mesh.normals[t[0] as usize]
                        + mesh.normals[t[1] as usize]
                        + mesh.normals[t[2] as usize];
                    self.faces_away(n, c)
                };
                Some((self.rank(s) * 2 + u8::from(back), c))
            })
            .collect();
        self.any_visible(cands, with_planes)
            || self.triangles_raster_visible(mesh, pos, tri_list, with_planes)
    }

    /// Wählt der Bereich das ebene Viereck `corners` (Ebene, Grundebene, Leinwand)? Verdeckt nur
    /// durch Körper (Ebenen sind halbdurchsichtig).
    fn quad_hit(&self, corners: [DVec3; 4]) -> bool {
        let pts = corners.map(|p| self.pt(p));
        let geometry = if self.crossing {
            pts.iter()
                .any(|p| p.at().is_some_and(|s| self.shape.contains(s)))
                || [[0, 1, 2], [0, 2, 3]].iter().any(|t| {
                    let tri = || Some([pts[t[0]].at()?, pts[t[1]].at()?, pts[t[2]].at()?]);
                    tri().is_some_and(|t| self.shape.touches_triangle(t))
                })
        } else {
            self.points_enclosed(pts.iter().copied())
                && (self.shape.convex
                    || !(0..4).any(|k| match (pts[k].at(), pts[(k + 1) % 4].at()) {
                        (Some(a), Some(b)) => self.shape.crosses(a, b),
                        _ => false,
                    }))
        };
        if !geometry || self.through {
            return geometry;
        }
        // Prüfpunkte: Mitte, Kantenmitten und Ecken.
        let mut world = vec![(corners[0] + corners[2]) * 0.5];
        world.extend((0..4).map(|k| (corners[k] + corners[(k + 1) % 4]) * 0.5));
        world.extend(corners);
        let cands: Vec<Cand> = world
            .into_iter()
            .filter(|p| !self.cuts.cuts(*p))
            .filter_map(|p| Some((self.rank(self.screen(p)?), p)))
            .collect();
        self.any_visible(cands, false)
    }
}

/// Körper und ihre Flächen, Kanten und Ecken.
fn pass_bodies(ctx: &Ctx, filter: &SelectFilter, out: &mut Vec<Pick>) {
    let state = ctx.state;
    for &(j, screen) in &ctx.shown {
        let b = &state.bodies[j];
        // Netzkörper nur als ganze Körper unter ihrem eigenen Filter.
        let whole = if b.kind == BodyKind::Mesh {
            if !filter.mesh_bodies {
                continue;
            }
            true
        } else {
            filter.bodies
        };
        if !whole && !(filter.body_faces || filter.body_edges || filter.body_vertices) {
            continue;
        }
        // Liegen alle acht Ecken des Hüllquaders vor der Kamera und ihr Bildrechteck neben dem
        // Bereich, kann der Körper ihn nicht berühren.
        if screen.is_some_and(|(lo, hi)| !ctx.shape.box_overlaps(lo, hi)) {
            continue;
        }
        let mesh = &b.mesh;
        let pos: Vec<Pt> = mesh.positions.iter().map(|p| ctx.pt(*p)).collect();
        if whole {
            // Randstriche des Körpers für nicht konvexe Fenster: seine Kanten.
            let outline = if ctx.shape.convex || ctx.crossing {
                Vec::new()
            } else {
                edge_segments(ctx, mesh)
            };
            let tris: Vec<u32> = mesh
                .face_ranges
                .iter()
                .flat_map(|r| face_indices(mesh, r))
                .copied()
                .collect();
            if ctx.triangles_hit(mesh, &pos, &tris, &outline, true) {
                out.push(Pick::Body(j));
            }
            continue;
        }
        if filter.body_faces {
            let mut faces: Vec<_> = mesh
                .face_ranges
                .iter()
                .filter(|r| ctx.triangles_hit(mesh, &pos, face_indices(mesh, r), &[], true))
                .map(|r| r.face)
                .collect();
            faces.sort();
            out.extend(
                faces
                    .into_iter()
                    .map(|face| Pick::Face(FaceRef { body: j, face })),
            );
        }
        if filter.body_edges {
            let mut edges: Vec<_> = mesh
                .edge_lines
                .iter()
                .filter(|l| ctx.polyline_hit(&l.points, true, true))
                .map(|l| l.edge)
                .collect();
            edges.sort();
            out.extend(
                edges
                    .into_iter()
                    .map(|edge| Pick::Edge(EdgeRef { body: j, edge })),
            );
        }
        if filter.body_vertices {
            pass_vertices(ctx, j, mesh, out);
        }
    }
}

/// Indizes der Dreiecke einer Fläche (leer bei kaputtem Bereich).
fn face_indices<'m>(mesh: &'m Mesh, r: &FaceRange) -> &'m [u32] {
    let start = r.first_index as usize;
    mesh.indices
        .get(start..start + r.index_count as usize)
        .unwrap_or(&[])
}

/// Alle Kantenstriche eines Netzes auf dem Bildschirm (beide Enden vor der Kamera).
fn edge_segments(ctx: &Ctx, mesh: &Mesh) -> Vec<(Vec2, Vec2)> {
    let mut out = Vec::new();
    for line in &mesh.edge_lines {
        let pts: Vec<Pt> = line.points.iter().map(|p| ctx.pt(*p)).collect();
        out.extend(
            pts.windows(2)
                .filter_map(|w| Some((w[0].at()?, w[1].at()?))),
        );
    }
    out
}

/// Bildrechteck des Hüllquaders `bounds`; `None`, wenn eine Ecke hinter der Kamera liegt.
fn screen_box(view_proj: &Mat4, viewport: Vec2, (lo, hi): (DVec3, DVec3)) -> Option<(Vec2, Vec2)> {
    let mut min = Vec2::splat(f32::INFINITY);
    let mut max = Vec2::splat(f32::NEG_INFINITY);
    for i in 0..8 {
        let p = DVec3::new(
            if i & 1 == 0 { lo.x } else { hi.x },
            if i & 2 == 0 { lo.y } else { hi.y },
            if i & 4 == 0 { lo.z } else { hi.z },
        );
        let s = OrbitCamera::project_with(view_proj, p.as_vec3(), viewport)
            .filter(|s| s.is_finite())?;
        min = min.min(s);
        max = max.max(s);
    }
    Some((min, max))
}

/// Körperecken: die Enden der Kantenzüge, je Lage nur einmal (die kleinste Kante gewinnt).
fn pass_vertices(ctx: &Ctx, body: usize, mesh: &Mesh, out: &mut Vec<Pick>) {
    let mut ends: Vec<(Id<Edge>, bool, DVec3)> = Vec::new();
    for line in &mesh.edge_lines {
        if let (Some(first), Some(last)) = (line.points.first(), line.points.last()) {
            ends.push((line.edge, false, *first));
            ends.push((line.edge, true, *last));
        }
    }
    ends.sort_by_key(|e| (e.0, e.1));
    let mut seen: HashSet<[i64; 3]> = HashSet::new();
    for (edge, end, p) in ends {
        // Gleiche Lage bis auf 1e-6 mm: dieselbe Ecke.
        let key = [p.x, p.y, p.z].map(|v| (v * 1.0e6).round() as i64);
        if !seen.insert(key) {
            continue;
        }
        // Ein Punkt ist drin oder nicht: Fenster und Kreuzung gleich.
        if ctx.pt(p).at().is_some_and(|s| ctx.shape.contains(s))
            && (ctx.through || ctx.visible(p, true))
        {
            out.push(Pick::Vertex { body, edge, end });
        }
    }
}

/// Kurven und Punkte fertiger, sichtbarer Skizzen (wie `finished_sketch_under`): Skizzen werden
/// nicht geschnitten, nur Körper verdecken sie.
fn pass_sketches(ctx: &Ctx, filter: &SelectFilter, out: &mut Vec<Pick>) {
    let state = ctx.state;
    for (id, sk) in crate::sketch_view::finished_sketches(state) {
        if state.feature_hidden_in_view(id) || state.is_feature_locked(id) {
            continue;
        }
        let cached = crate::sketch_view::finished_data(state, id, sk);
        if filter.sketch_curves {
            for (c, world) in &cached.curves {
                if world.len() >= 2 && ctx.polyline_hit(world, false, false) {
                    out.push(Pick::SketchCurve {
                        sketch: id,
                        curve: *c,
                    });
                }
            }
        }
        if filter.sketch_points {
            let frame = *sk.frame();
            for (pt, _) in sk.points() {
                if cached.hidden.points.contains(&pt)
                    || cached.handles.points.contains(&pt)
                    || cached.glyphs.contains(&pt)
                {
                    continue;
                }
                let Ok(local) = sk.point_xyz(pt) else {
                    continue;
                };
                let world = frame.point(local.x, local.y, local.z);
                if ctx.screen(world).is_some_and(|s| ctx.shape.contains(s))
                    && (ctx.through || ctx.visible(world, false))
                {
                    out.push(Pick::SketchPoint {
                        sketch: id,
                        point: pt,
                    });
                }
            }
        }
    }
}

/// Konstruktionsebenen, -achsen und -punkte, Benutzerkoordinatensysteme mit ihren eingeblendeten
/// Kindern und Grundebenen (Filter „Konstruktionsgeometrie“).
fn pass_construction(ctx: &Ctx, out: &mut Vec<Pick>) {
    let state = ctx.state;
    let planes = state.plane_rects().into_iter();
    let children = state.ucs_plane_rects().into_iter();
    let planes = planes
        .map(|(id, rect)| (Pick::Plane(id), rect))
        .chain(children.map(|(id, p, rect)| (Pick::UcsPart(id, UcsPart::Plane(p)), rect)));
    // Gesperrtes (Spec §8) fällt weg, BKS-Kinder mit ihrem BKS.
    for (pick, rect) in planes.filter(|(p, _)| !state.is_pick_locked(p)) {
        if ctx.quad_hit(rect.corners()) {
            out.push(pick);
        }
    }
    let axes = state.axis_segments().into_iter();
    let children = state.ucs_axis_segments().into_iter();
    let axes = axes
        .map(|(id, a, b, _)| (Pick::Axis(id), a, b))
        .chain(children.map(|(id, x, a, b)| (Pick::UcsPart(id, UcsPart::Axis(x)), a, b)));
    for (pick, a, b) in axes.filter(|(p, _, _)| !state.is_pick_locked(p)) {
        // Die Strecke in Stücken, damit die Prüfpunkte über die ganze Länge verteilt liegen.
        let n = MAX_PROBES_PER_ITEM;
        let world: Vec<DVec3> = (0..=n).map(|k| a.lerp(b, k as f64 / n as f64)).collect();
        if ctx.polyline_hit(&world, true, true) {
            out.push(pick);
        }
    }
    // Konstruktionspunkte: ein Punkt im Bereich (wie ein Skizzenpunkt), verdeckt nur ohne
    // „Durch alles wählen“. Ein BKS zählt ebenso über seinen Ursprung: Das Dreibein hat
    // Bildschirmgröße.
    let points = state.point_markers().into_iter();
    let origins = state.ucs_origins().into_iter();
    let triads = state.ucs_markers().into_iter();
    let points = points
        .map(|(id, p, _)| (Pick::Point(id), p))
        .chain(origins.map(|(id, p, _)| (Pick::UcsPart(id, UcsPart::Origin), p)))
        .chain(triads.map(|(id, f, _)| (Pick::Ucs(id), f.origin)));
    for (pick, p) in points.filter(|(p, _)| !state.is_pick_locked(p)) {
        if ctx.screen(p).is_some_and(|s| ctx.shape.contains(s))
            && (ctx.through || ctx.visible(p, false))
        {
            out.push(pick);
        }
    }
    for (plane, rect) in state.origin_plane_rects() {
        if ctx.quad_hit(rect.corners()) {
            out.push(Pick::OriginPlane(plane));
        }
    }
}

/// Wählbare, gezeichnete Leinwände (Filter „Leinwand“).
fn pass_canvases(ctx: &Ctx, out: &mut Vec<Pick>) {
    for (id, corners) in ctx.state.selectable_canvas_quads() {
        if ctx.quad_hit(corners) {
            out.push(Pick::Canvas(id));
        }
    }
}

/// Profile der Skizze `sketch` im Bereich, für die Profilwahl eines Dialogs (Extrudieren, Drehen,
/// Bearbeiten; TP 8 Task 6), als Indizes in `profiles()` der berechneten Skizze, aufsteigend.
/// Ein Profil zählt über seinen projizierten äußeren Rand: umschlossen, wenn der ganze Rand im
/// Bereich liegt; bei Kreuzung, wenn der Rand den Bereich berührt oder der Bereich im Profil
/// liegt (wie ein Klick auf das Profil, Löcher ausgenommen). Profile werden wie beim Klick nicht
/// verdeckt und nicht geschnitten. Leer ohne die Skizze oder bei ungültiger Kamera.
pub fn find_profiles(
    state: &AppState,
    cam: &OrbitCamera,
    viewport: Vec2,
    region: &Region,
    sketch: planora_feature::FeatureId,
) -> Vec<usize> {
    // Ohne Verdeckung (`through`) und ohne Ebenen als Verdecker.
    let filter = SelectFilter {
        through: true,
        construction: false,
        ..SelectFilter::default()
    };
    let Some(ctx) = Ctx::new(state, cam, viewport, region, &filter) else {
        return Vec::new();
    };
    let Some(sk) = state.document.sketch_of(sketch) else {
        return Vec::new();
    };
    let frame = *sk.frame();
    let extracted = state.profile_cache.get(sk);
    // Liegt der Bereich (sein erster Punkt) in einem Profil? Nur bei Kreuzung von Belang.
    let first = match region {
        Region::Rect { a, .. } => Some(*a),
        Region::Lasso(pts) => pts.first().copied(),
    };
    let inside = if ctx.crossing {
        first
            .and_then(|p| crate::sketch_view::screen_to_sketch(cam, &frame, viewport, p))
            .and_then(|at| extracted.profile_at(at))
    } else {
        None
    };
    let mut out = Vec::new();
    for (i, loops) in extracted.outlines.iter().enumerate() {
        let Some(outer) = loops.first() else {
            continue;
        };
        let mut pts: Vec<Pt> = outer
            .iter()
            .map(|p| {
                ctx.screen(frame.point(p.x, p.y, 0.0))
                    .map_or(Pt::Behind, Pt::At)
            })
            .collect();
        // Der Rand ist geschlossen gedacht.
        if let Some(&p) = pts.first() {
            pts.push(p);
        }
        if inside == Some(i) || ctx.polyline_geometry(&pts) {
            out.push(i);
        }
    }
    out
}
