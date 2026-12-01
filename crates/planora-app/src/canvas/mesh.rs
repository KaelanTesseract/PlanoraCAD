//! Zwischenspeicher der Netze je Ebene (Plug-ins Etappe 3, Task 8). Je sichtbarer Ebene steht
//! ein fertiges `egui::Mesh` im Speicher: Punkte in Pixeln beim Maßstab `built_px_per_mm`, y nach
//! unten, um `origin` (Weltpunkt) verschoben, siehe `CanvasXform::to_tst`. Die Ansicht skaliert
//! und verschiebt das Netz mit einem `TSTransform` auf der Ebene; neu gebaut wird nur, wenn sich
//! die Ebene ändert oder wenn Bildschirm-Strichbreiten (und gestrichelte Linien, deren Striche in
//! Pixeln gelten) einen anderen Maßstab brauchen, dann höchstens alle 50 ms (dazwischen skaliert).
//!
//! Schrift und Bilder stehen nicht im Netz: Sie brauchen die Schriftarten und Texturen des
//! Programms und werden beim Zeichnen mit dem aktuellen Maßstab gesetzt (`labels`, `images`).

use super::role_color;
use super::store::{CanvasStore, Layer, LayerColor};
use super::xform::CanvasXform;
use egui::emath::TSTransform;
use egui::epaint::{TessellationOptions, Tessellator};
use egui::layers::ShapeIdx;
use egui::{Align2, Color32, Mesh, Painter, Pos2, Rect, Shape, Stroke, pos2, vec2};
use planora_math::DVec2;
use planora_plugin_api::draw::{Align, Color, ColorRole, Element, Geometry, Units};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Abstand zwischen zwei Neubauten wegen des Maßstabs.
const REBUILD_INTERVAL: Duration = Duration::from_millis(50);
/// Bereich des Maßstabs (Faktor auf `built_px_per_mm`), in dem das Netz nur skaliert wird.
const KEEP_BAND: (f32, f32) = (0.8, 1.25);
/// Ebenen mit Kreisen und Bögen werden neu gebaut, wenn der Maßstab über das Doppelte des
/// Baumaßstabs steigt (sonst werden die Rundungen eckig); beim Verkleinern nie.
const CURVE_RISE: f32 = 2.0;
/// Erlaubte Abweichung der Rundung in Pixeln.
const ROUND_TOL_PX: f64 = 0.1;
/// Strich und Lücke gestrichelter Linien in Pixeln (mindestens, sonst Vielfache der Breite).
const DASH_PX: f32 = 6.0;
const GAP_PX: f32 = 4.0;
/// Zusatzbreite der Hervorhebung in Pixeln.
const OVERLAY_EXTRA_PX: f32 = 2.0;
/// Kleinste Schrifthöhe in Pixeln, die noch gezeichnet wird.
const MIN_TEXT_PX: f32 = 3.0;

/// Ein Text, der beim Zeichnen gesetzt wird.
#[derive(Clone, Debug, PartialEq)]
pub struct Label {
    pub at: [f64; 2],
    pub text: String,
    pub height: f32,
    pub height_units: Units,
    pub align: Align,
    pub rotation_deg: f32,
    pub color: Color32,
}

/// Ein Bild, das beim Zeichnen gesetzt wird.
#[derive(Clone, Debug, PartialEq)]
pub struct ImageItem {
    pub path: String,
    pub min: [f64; 2],
    pub size: [f64; 2],
}

/// Das Netz einer Ebene.
#[derive(Clone, Debug)]
pub struct LayerMesh {
    pub mesh: Arc<Mesh>,
    pub origin: [f64; 2],
    pub built_px_per_mm: f32,
    pub revision: u64,
    /// Strichbreiten oder gestrichelte Linien in Bildschirmpunkten: beim Zoomen neu bauen.
    pub screen_units: bool,
    /// Die Ebene hat Kreise oder Bögen (Rundung hängt vom Maßstab ab).
    pub curves: bool,
    pub labels: Arc<Vec<Label>>,
    pub images: Arc<Vec<ImageItem>>,
}

/// Netze aller sichtbaren Ebenen eines Arbeitsbereichs.
#[derive(Debug, Default)]
pub struct LayerCache {
    layers: HashMap<String, LayerMesh>,
    last_rebuild: Option<Instant>,
    pending: Option<Duration>,
    dark: bool,
    /// Wie viele Ebenennetze insgesamt gebaut wurden (Tests prüfen damit, dass nichts doppelt
    /// gebaut wird).
    layer_builds: u64,
}

impl LayerCache {
    pub fn build(store: &CanvasStore, px_per_mm: f32) -> LayerCache {
        let mut c = LayerCache::default();
        c.update(store, px_per_mm, Instant::now());
        c.last_rebuild = None;
        c
    }

    /// Das Thema hat gewechselt: alle Farben sind neu zu setzen (der nächste `update` baut neu).
    pub fn set_dark(&mut self, dark: bool) {
        if self.dark != dark {
            self.dark = dark;
            self.layers.clear();
        }
    }

    /// Zahl aller bisher gebauten Ebenennetze.
    pub fn layer_builds(&self) -> u64 {
        self.layer_builds
    }

    /// Das Thema, für das die Netze gebaut sind.
    pub fn dark(&self) -> bool {
        self.dark
    }

    /// Wartet ein Neubau wegen des Maßstabs auf die Drosselung? Dann die Zeit bis dahin: Die
    /// Ansicht ruft damit `request_repaint_after`, sonst bleibt das Bild bis zur nächsten Eingabe
    /// unscharf.
    pub fn pending(&self) -> Option<Duration> {
        self.pending
    }

    /// Bringt die Netze auf den Stand von `store`; liefert die Zahl neu gebauter Ebenen.
    pub fn update(&mut self, store: &CanvasStore, px_per_mm: f32, now: Instant) -> usize {
        self.layers.retain(|id, _| {
            store
                .layers()
                .iter()
                .any(|l| l.info.visible && l.info.id == *id)
        });
        let zoom_ok = self
            .last_rebuild
            .is_none_or(|t| now.saturating_duration_since(t) >= REBUILD_INTERVAL);
        let (mut built, mut zoomed) = (0, false);
        let mut waiting = false;
        for l in store.layers().iter().filter(|l| l.info.visible) {
            let by_zoom = match self.layers.get(&l.info.id) {
                Some(m) if m.revision == l.revision => {
                    let k = px_per_mm / m.built_px_per_mm;
                    let due = (m.screen_units && !(KEEP_BAND.0..=KEEP_BAND.1).contains(&k))
                        || (m.curves && k > CURVE_RISE);
                    if !due {
                        continue;
                    }
                    if !zoom_ok {
                        waiting = true;
                        continue;
                    }
                    true
                }
                _ => false,
            };
            self.layers
                .insert(l.info.id.clone(), build_layer(l, px_per_mm, self.dark));
            built += 1;
            self.layer_builds += 1;
            zoomed |= by_zoom;
        }
        if zoomed {
            self.last_rebuild = Some(now);
        }
        self.pending = waiting.then(|| {
            self.last_rebuild.map_or(Duration::ZERO, |t| {
                REBUILD_INTERVAL.saturating_sub(now.saturating_duration_since(t))
            })
        });
        built
    }

    pub fn get(&self, layer: &str) -> Option<&LayerMesh> {
        self.layers.get(layer)
    }
}

type P = [f64; 2];

fn union(a: Option<[P; 2]>, b: [P; 2]) -> [P; 2] {
    match a {
        None => b,
        Some(o) => [
            [o[0][0].min(b[0][0]), o[0][1].min(b[0][1])],
            [o[1][0].max(b[1][0]), o[1][1].max(b[1][1])],
        ],
    }
}

fn build_layer(l: &Layer, px_per_mm: f32, dark: bool) -> LayerMesh {
    let els = || l.elements.values().chain(&l.anonymous);
    let b = els().fold(None, |a, e| Some(union(a, e.bounds())));
    let origin = b.map_or([0.0, 0.0], |b| {
        [(b[0][0] + b[1][0]) / 2.0, (b[0][1] + b[1][1]) / 2.0]
    });
    let layer_color = match l.info.color {
        LayerColor::Role(r) => role_color(r, dark),
        LayerColor::Rgba(c) => Color32::from_rgba_unmultiplied(c[0], c[1], c[2], c[3]),
    };
    let mut t = Tess::new(origin, px_per_mm as f64, dark, layer_color, None);
    for e in els() {
        t.element(e);
    }
    LayerMesh {
        mesh: Arc::new(t.mesh),
        origin,
        built_px_per_mm: px_per_mm,
        revision: l.revision,
        screen_units: t.screen,
        curves: t.curves,
        labels: Arc::new(t.labels),
        images: Arc::new(t.images),
    }
}

/// Hervorhebung: feste Farbe, etwas breiter, ohne Füllung.
struct Overlay {
    color: Color32,
}

/// Zerlegt Elemente in Dreiecke.
struct Tess {
    tess: Tessellator,
    mesh: Mesh,
    origin: P,
    b: f64,
    dark: bool,
    layer_color: Color32,
    overlay: Option<Overlay>,
    screen: bool,
    curves: bool,
    labels: Vec<Label>,
    images: Vec<ImageItem>,
}

impl Tess {
    fn new(origin: P, b: f64, dark: bool, layer_color: Color32, overlay: Option<Overlay>) -> Tess {
        Tess {
            tess: Tessellator::new(
                1.0,
                // Ohne Kantenglättung: Sie bliebe beim Skalieren des Netzes so breit wie beim Bauen;
                // die Anwendung glättet über MSAA.
                TessellationOptions {
                    feathering: false,
                    ..TessellationOptions::default()
                },
                [1, 1],
                Vec::new(),
            ),
            mesh: Mesh::default(),
            origin,
            b,
            dark,
            layer_color,
            overlay,
            screen: false,
            curves: false,
            labels: Vec::new(),
            images: Vec::new(),
        }
    }

    fn pt(&self, p: P) -> Pos2 {
        pos2(
            ((p[0] - self.origin[0]) * self.b) as f32,
            (-(p[1] - self.origin[1]) * self.b) as f32,
        )
    }

    fn color(&self, c: Color) -> Color32 {
        match c {
            Color::Role(r) => role_color(r, self.dark),
            Color::Rgba(c) => Color32::from_rgba_unmultiplied(c[0], c[1], c[2], c[3]),
            Color::Layer => self.layer_color,
        }
    }

    fn add(&mut self, s: Shape) {
        self.tess.tessellate_shape(s, &mut self.mesh);
    }

    /// Anzahl der Teilstrecken für einen Bogen von `sweep_deg` Grad mit Radius `r_px`.
    fn segments(r_px: f64, sweep_deg: f64) -> usize {
        let step = if r_px > ROUND_TOL_PX {
            2.0 * (1.0 - ROUND_TOL_PX / r_px).acos()
        } else {
            std::f64::consts::PI
        };
        ((sweep_deg.to_radians() / step).ceil() as usize).clamp(8, 720)
    }

    fn line(&mut self, pts: Vec<Pos2>, closed: bool, stroke: Stroke, dashed: bool) {
        if stroke.width <= 0.0 || pts.len() < 2 {
            return;
        }
        if dashed {
            let mut pts = pts;
            if closed {
                pts.push(pts[0]);
            }
            let mut shapes = Vec::new();
            let w = stroke.width;
            Shape::dashed_line_many(
                &pts,
                stroke,
                DASH_PX.max(3.0 * w),
                GAP_PX.max(2.0 * w),
                &mut shapes,
            );
            for s in shapes {
                self.add(s);
            }
        } else if closed {
            self.add(Shape::closed_line(pts, stroke));
        } else {
            self.add(Shape::line(pts, stroke));
        }
    }

    /// Füllt die Fläche `rings[0]` ohne die Löcher `rings[1..]`.
    fn fill(&mut self, rings: &[Vec<Pos2>], color: Color32) {
        let outline: Vec<Vec<DVec2>> = rings
            .iter()
            .map(|r| {
                r.iter()
                    .map(|p| DVec2::new(p.x as f64, p.y as f64))
                    .collect()
            })
            .collect();
        for t in planora_sketch::triangulate::triangulate(&outline) {
            let base = self.mesh.vertices.len() as u32;
            for p in t {
                self.mesh
                    .colored_vertex(pos2(p.x as f32, p.y as f32), color);
            }
            self.mesh.add_triangle(base, base + 1, base + 2);
        }
    }

    fn element(&mut self, e: &Element) {
        let s = &e.style;
        let overlay = self.overlay.as_ref().map(|o| o.color);
        let width_px = match s.width_units {
            Units::World => s.width as f64 * self.b,
            Units::Screen => s.width as f64,
        } as f32;
        let width_px = if overlay.is_some() {
            width_px.max(1.0) + OVERLAY_EXTRA_PX
        } else {
            width_px
        };
        let color = overlay.unwrap_or_else(|| self.color(s.color));
        let stroke = Stroke::new(width_px, color);
        let fill = if overlay.is_some() {
            None
        } else {
            s.fill.map(|c| self.color(c))
        };
        let dashed = s.dashed && overlay.is_none();
        // Texte und Bilder (ohne Hervorhebung) liegen nicht im Netz, sondern werden beim Malen
        // gesetzt ([`Label`], [`ImageItem`]): Ihre Strichbreite zwingt beim Zoomen keinen Neubau.
        let in_mesh = overlay.is_some()
            || !matches!(e.geometry, Geometry::Text { .. } | Geometry::Image { .. });
        if in_mesh && ((s.width_units == Units::Screen && s.width > 0.0) || dashed) {
            self.screen = true;
        }
        match &e.geometry {
            Geometry::Line { a, b } => {
                let pts = vec![self.pt(*a), self.pt(*b)];
                self.line(pts, false, stroke, dashed);
            }
            Geometry::Polyline { points, closed } => {
                let pts: Vec<Pos2> = points.iter().map(|p| self.pt(*p)).collect();
                if let (true, Some(f)) = (*closed, fill) {
                    self.fill(std::slice::from_ref(&pts), f);
                }
                self.line(pts, *closed, stroke, dashed);
            }
            Geometry::Circle { center, radius } => {
                self.curves = true;
                let c = self.pt(*center);
                let r = (*radius * self.b) as f32;
                if let Some(f) = fill {
                    self.add(Shape::circle_filled(c, r, f));
                }
                if dashed {
                    let n = Self::segments(r as f64, 360.0);
                    let pts = (0..n)
                        .map(|i| {
                            let a = std::f64::consts::TAU * i as f64 / n as f64;
                            pos2(c.x + r * a.cos() as f32, c.y - r * a.sin() as f32)
                        })
                        .collect();
                    self.line(pts, true, stroke, true);
                } else if stroke.width > 0.0 {
                    self.add(Shape::circle_stroke(c, r, stroke));
                }
            }
            Geometry::Arc {
                center,
                radius,
                start_deg,
                end_deg,
            } => {
                self.curves = true;
                let sweep = if (end_deg - start_deg).abs() >= 360.0 {
                    360.0
                } else {
                    (end_deg - start_deg).rem_euclid(360.0)
                };
                let n = Self::segments(*radius * self.b, sweep);
                let pts = (0..=n)
                    .map(|i| {
                        let a = (start_deg + sweep * i as f64 / n as f64).to_radians();
                        self.pt([center[0] + radius * a.cos(), center[1] + radius * a.sin()])
                    })
                    .collect();
                self.line(pts, false, stroke, dashed);
            }
            Geometry::Area { outer, holes } => {
                let rings: Vec<Vec<Pos2>> = std::iter::once(outer)
                    .chain(holes)
                    .map(|r| r.iter().map(|p| self.pt(*p)).collect())
                    .collect();
                // Eine Fläche ist immer gefüllt: mit der Füllfarbe, sonst der Linienfarbe.
                if overlay.is_none() {
                    let f = fill.unwrap_or(color);
                    self.fill(&rings, f);
                }
                for r in rings {
                    self.line(r, true, stroke, dashed);
                }
            }
            Geometry::Text {
                at,
                text,
                height,
                height_units,
                align,
                rotation_deg,
            } => {
                if overlay.is_some() {
                    let b = super::index::select_bounds(e);
                    let (lo, hi) = (self.pt(b[0]), self.pt(b[1]));
                    let r = Rect::from_two_pos(lo, hi);
                    self.line(rect_ring(r), true, stroke, false);
                } else {
                    // Auch in Bildschirmhöhe kein Neubau: Die Schrift setzt `paint` je Bild zum
                    // jetzigen Maßstab.
                    self.labels.push(Label {
                        at: *at,
                        text: text.clone(),
                        height: *height,
                        height_units: *height_units,
                        align: *align,
                        rotation_deg: *rotation_deg,
                        color,
                    });
                }
            }
            Geometry::Image { path, min, size } => {
                if overlay.is_some() {
                    let r = Rect::from_two_pos(
                        self.pt(*min),
                        self.pt([min[0] + size[0], min[1] + size[1]]),
                    );
                    self.line(rect_ring(r), true, stroke, false);
                } else {
                    self.images.push(ImageItem {
                        path: path.clone(),
                        min: *min,
                        size: *size,
                    });
                }
            }
        }
    }
}

fn rect_ring(r: Rect) -> Vec<Pos2> {
    vec![
        r.left_top(),
        r.right_top(),
        r.right_bottom(),
        r.left_bottom(),
    ]
}

fn align2(a: Align) -> Align2 {
    match a {
        Align::TopLeft => Align2::LEFT_TOP,
        Align::Top => Align2::CENTER_TOP,
        Align::TopRight => Align2::RIGHT_TOP,
        Align::Left => Align2::LEFT_CENTER,
        Align::Center => Align2::CENTER_CENTER,
        Align::Right => Align2::RIGHT_CENTER,
        Align::BottomLeft => Align2::LEFT_BOTTOM,
        Align::Bottom => Align2::CENTER_BOTTOM,
        Align::BottomRight => Align2::RIGHT_BOTTOM,
    }
}

/// Zeichnet die Netze aller sichtbaren Ebenen in `rect`, in der Reihenfolge der Ebenen: je Ebene
/// erst das Netz, dann Bilder und Schrift der Ebene. Alles geht in dieselbe Egui-Ebene des
/// `painter`s (so ist die Reihenfolge festgelegt); das Netz wird nach dem Zerlegen mit
/// `transform_after_rounding_range` auf den Bildschirm gelegt, ohne seine Punkte anzufassen.
/// `images` liefert die Textur zu einem Bildpfad des Pakets.
pub fn paint(
    painter: &Painter,
    cache: &LayerCache,
    store: &CanvasStore,
    x: &CanvasXform,
    rect: Rect,
    images: &dyn Fn(&str) -> Option<egui::TextureHandle>,
) {
    let flat = painter.with_clip_rect(rect);
    for l in store.layers().iter().filter(|l| l.info.visible) {
        let Some(m) = cache.get(&l.info.id) else {
            continue;
        };
        if !m.mesh.is_empty() {
            let tst = x.to_tst(rect, m.origin, m.built_px_per_mm);
            add_transformed(painter, rect, m.mesh.clone(), tst);
        }
        for im in m.images.iter() {
            let (a, b) = (
                x.to_screen(rect, im.min),
                x.to_screen(rect, [im.min[0] + im.size[0], im.min[1] + im.size[1]]),
            );
            if let Some(t) = images(&im.path) {
                let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
                flat.image(t.id(), Rect::from_two_pos(a, b), uv, Color32::WHITE);
            }
        }
        for t in m.labels.iter() {
            let px = match t.height_units {
                Units::World => t.height * x.px_per_mm,
                Units::Screen => t.height,
            };
            let at = x.to_screen(rect, t.at);
            if px < MIN_TEXT_PX || !rect.expand(px * t.text.len() as f32).contains(at) {
                continue;
            }
            let galley =
                flat.layout_no_wrap(t.text.clone(), egui::FontId::proportional(px), t.color);
            let a = align2(t.align);
            let top_left = at
                - vec2(
                    a.x().to_factor() * galley.size().x,
                    a.y().to_factor() * galley.size().y,
                );
            // Weltwinkel gegen den Uhrzeigersinn, Bildschirm im Uhrzeigersinn.
            flat.add(
                egui::epaint::TextShape::new(top_left, galley, t.color)
                    .with_angle_and_anchor(-t.rotation_deg.to_radians(), a),
            );
        }
    }
}

/// Legt ein fertiges Netz (Punkte in Pixeln um seinen Ursprung) mit `tst` auf den Bildschirm,
/// beschnitten auf `rect`, ohne seine Punkte anzufassen.
pub(super) fn add_transformed(painter: &Painter, rect: Rect, mesh: Arc<Mesh>, tst: TSTransform) {
    // Der Ausschnitt (Bildschirm: Ausschnitt des Painters geschnitten mit `rect`) gilt vor der
    // Umrechnung in den Koordinaten des Netzes. `set_clip_rect` schneidet nicht mit dem alten
    // Ausschnitt, anders als `with_clip_rect`.
    let mut mp = painter.clone();
    mp.set_clip_rect(tst.inverse() * painter.clip_rect().intersect(rect));
    let at: ShapeIdx = mp.add(Shape::mesh(mesh));
    painter.ctx().graphics_mut(|g| {
        g.entry(painter.layer_id())
            .transform_after_rounding_range(at, ShapeIdx(at.0 + 1), tst)
    });
}

/// Zeichnet die Elemente `ids` als Hervorhebung (Rolle `Highlight` für den Zeiger, `Selection`
/// für die Auswahl) über den Ebenen: ein kleines Netz je Bild, die Ebenen bleiben unberührt. Es
/// gehört in dieselbe Egui-Ebene wie [`paint`] und wird danach aufgerufen; `view` ist die Ansicht
/// und die Fläche.
pub fn paint_overlay(
    painter: &Painter,
    store: &CanvasStore,
    ids: &[u64],
    role: ColorRole,
    (x, rect): (&CanvasXform, Rect),
    dark: bool,
) {
    let mut t = Tess::new(
        x.center_mm,
        x.px_per_mm as f64,
        dark,
        Color32::WHITE,
        Some(Overlay {
            color: role_color(role, dark),
        }),
    );
    for id in ids {
        if let Some((_, e)) = store.element(*id) {
            t.element(e);
        }
    }
    if t.mesh.is_empty() {
        return;
    }
    // Das Netz liegt um die Weltmitte; die liegt in der Mitte der Fläche.
    t.mesh.translate(rect.center().to_vec2());
    painter.with_clip_rect(rect).add(Shape::mesh(t.mesh));
}

/// Die Netze eines Ziehens (Task 11), einmal bei Beginn gebaut, um die Weltmitte `x.center_mm`
/// beim Maßstab `x.px_per_mm`: `moved` die Elemente `ids` (Auswahl und Zieh-Ebene) in ihrem Stil
/// und die Auswahl `selected` darüber hervorgehoben; `dim` die Originale gedämpft (Rolle `Muted`,
/// über ihnen gezeichnet). Schrift und Bilder der Zieh-Ebene stehen nicht im Netz (gewählte
/// Schrift zeigt die Hervorhebung als Rahmen).
pub fn drag_meshes(
    store: &CanvasStore,
    ids: &[u64],
    selected: &[u64],
    x: &CanvasXform,
    dark: bool,
) -> (Mesh, Mesh) {
    let b = x.px_per_mm as f64;
    let mut moved = Mesh::default();
    // Je Ebene ein Zerleger (die Farbe der Ebene gilt für alle ihre Elemente).
    let mut by_layer: Vec<(&Layer, Vec<&Element>)> = Vec::new();
    for id in ids {
        if let Some((l, e)) = store.element(*id) {
            match by_layer.iter_mut().find(|(o, _)| std::ptr::eq(*o, l)) {
                Some((_, v)) => v.push(e),
                None => by_layer.push((l, vec![e])),
            }
        }
    }
    for (l, els) in by_layer {
        let layer_color = match l.info.color {
            LayerColor::Role(r) => role_color(r, dark),
            LayerColor::Rgba(c) => Color32::from_rgba_unmultiplied(c[0], c[1], c[2], c[3]),
        };
        let mut t = Tess::new(x.center_mm, b, dark, layer_color, None);
        for e in els {
            t.element(e);
        }
        moved.append(t.mesh);
    }
    let overlay = |list: &[u64], role: ColorRole| {
        let mut t = Tess::new(
            x.center_mm,
            b,
            dark,
            Color32::WHITE,
            Some(Overlay {
                color: role_color(role, dark),
            }),
        );
        for id in list {
            if let Some((_, e)) = store.element(*id) {
                t.element(e);
            }
        }
        t.mesh
    };
    moved.append(overlay(selected, ColorRole::Selection));
    (moved, overlay(ids, ColorRole::Muted))
}
