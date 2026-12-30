use crate::viewcube::{CubeRegion, ISO_VIEW, ViewFace};
use glam::{DMat4, Mat3, Mat4, Quat, Vec2, Vec3};
use std::f32::consts::FRAC_PI_2;

/// Ab diesem Betrag von `back().z` ist die Drehung um z aus der Blickrichtung nicht mehr
/// eindeutig; `yaw()` liest sie dann aus der rechten Bildachse.
const NEAR_VERTICAL: f32 = 0.999;

/// Ausrichtung (Kamera nach Welt) für Drehung um z und Höhenwinkel, z oben. Die rechte Achse ist
/// auch am Pol festgelegt.
fn orient(yaw: f32, pitch: f32) -> Quat {
    let (sp, cp) = pitch.sin_cos();
    let (sy, cy) = yaw.sin_cos();
    let back = Vec3::new(cp * cy, cp * sy, sp);
    let right = Vec3::new(-sy, cy, 0.0);
    let up = back.cross(right);
    Quat::from_mat3(&Mat3::from_cols(right, up, back)).normalize()
}

/// Art der Abbildung: Perspektive oder Parallelprojektion.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Projection {
    #[default]
    Perspective,
    Orthographic,
}

/// Umlaufkamera um einen Zielpunkt. Z zeigt nach oben.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OrbitCamera {
    pub target: Vec3,
    pub distance: f32,
    /// Volle Ausrichtung (Kamera nach Welt): Spalten rechts, oben, zurück (vom Ziel zum Auge).
    rotation: Quat,
    pub fov_y: f32,
    /// Seitenverhältnis des ganzen Fensters.
    pub aspect: f32,
    /// Verschiebung der Bildmitte nach der Perspektive (normierte Gerätekoordinaten, x nach
    /// rechts, y nach oben): Das Ziel erscheint in der Mitte des freien Rechtecks.
    pub ndc_offset: Vec2,
    /// Seitenverhältnis des freien Rechtecks (ohne Felder gleich `aspect`).
    pub visible_aspect: f32,
    /// Höhe des freien Rechtecks im Verhältnis zur Fensterhöhe (ohne Felder 1).
    pub visible_height_fraction: f32,
    /// Perspektive oder Parallelprojektion. Der Maßstab am Ziel bleibt beim Wechsel gleich.
    pub projection: Projection,
}

impl Default for OrbitCamera {
    fn default() -> Self {
        Self {
            target: Vec3::ZERO,
            distance: Self::DEFAULT_DISTANCE,
            rotation: orient(Self::DEFAULT_YAW, Self::DEFAULT_PITCH),
            fov_y: 45.0_f32.to_radians(),
            aspect: 1.0,
            ndc_offset: Vec2::ZERO,
            visible_aspect: 1.0,
            visible_height_fraction: 1.0,
            projection: Projection::Perspective,
        }
    }
}

impl OrbitCamera {
    /// Vorgabewerte der Umlaufkamera.
    pub const DEFAULT_DISTANCE: f32 = 150.0;
    /// Der Blick beim Start ist der des Haus-Knopfs ([`Self::home`]).
    pub const DEFAULT_YAW: f32 = ISO_VIEW.0;
    pub const DEFAULT_PITCH: f32 = ISO_VIEW.1;

    /// Kamera mit Ziel, Abstand und Winkeln; alle übrigen Werte wie bei `Default`.
    pub fn from_yaw_pitch(target: Vec3, distance: f32, yaw: f32, pitch: f32) -> Self {
        Self {
            target,
            distance,
            rotation: orient(yaw, pitch),
            ..Self::default()
        }
    }

    /// Volle Ausrichtung (Kamera nach Welt).
    pub fn rotation(&self) -> Quat {
        self.rotation
    }

    /// Setzt die volle Ausrichtung (wird normiert).
    pub fn set_rotation(&mut self, q: Quat) {
        self.rotation = q.normalize();
    }

    /// Rechte Bildachse in Weltkoordinaten.
    pub fn right(&self) -> Vec3 {
        self.rotation * Vec3::X
    }

    /// Obere Bildachse in Weltkoordinaten.
    pub fn up(&self) -> Vec3 {
        self.rotation * Vec3::Y
    }

    /// Vom Ziel zum Auge (Weltkoordinaten).
    pub fn back(&self) -> Vec3 {
        self.rotation * Vec3::Z
    }

    /// Blickrichtung (vom Auge zum Ziel).
    pub fn view_dir(&self) -> Vec3 {
        -self.back()
    }

    /// Drehung um die z-Achse (0 = Kamera steht auf der +x-Seite). Am Pol aus der rechten
    /// Bildachse gelesen.
    pub fn yaw(&self) -> f32 {
        let back = self.back();
        if back.z.abs() < NEAR_VERTICAL {
            back.y.atan2(back.x)
        } else {
            let right = self.right();
            (-right.x).atan2(right.y)
        }
    }

    /// Höhenwinkel (0 = waagerecht, positiv = von oben, bis `±π/2`).
    pub fn pitch(&self) -> f32 {
        self.back().z.clamp(-1.0, 1.0).asin()
    }

    /// Setzt die Drehung um z; Höhenwinkel bleibt, eine Neigung (Roll) geht verloren.
    pub fn set_yaw(&mut self, yaw: f32) {
        self.rotation = orient(yaw, self.pitch());
    }

    /// Setzt den Höhenwinkel ohne Klemmen; die Drehung um z bleibt.
    pub fn set_pitch(&mut self, pitch: f32) {
        self.rotation = orient(self.yaw(), pitch);
    }

    pub fn eye(&self) -> Vec3 {
        self.target + self.distance * self.back()
    }

    /// Blickmatrix. Über `look_at` mit `up()` (wie vor der Quaternionen-Kamera mit z oben): Die
    /// reine Drehmatrix aus der Quaternion wich um einige ulp ab und verschob gerasterte Pixel
    /// (Referenzbilder `analysis_reference`); `up()` steht senkrecht auf `back()`, also auch am
    /// Pol und mit Neigung eindeutig.
    pub fn view(&self) -> Mat4 {
        glam::camera::rh::view::look_at_mat4(self.eye(), self.target, self.up())
    }

    /// Bildhöhe am Ziel in Weltmaß (bei Parallelprojektion die ganze Bildhöhe).
    pub fn view_height(&self) -> f32 {
        2.0 * self.distance * (self.fov_y * 0.5).tan()
    }

    /// Kleinere Kantenlänge des freien Rechtecks in der Entfernung des Blickziels (Weltmaß), bei
    /// beiden Projektionen gleich.
    pub fn visible_extent(&self) -> f32 {
        let (tan_h, tan_v) = self.visible_tangents();
        2.0 * self.distance * tan_h.min(tan_v)
    }

    /// Weltmaß je Pixel quer zur Blickrichtung in Tiefe `depth` (Abstand vor dem Auge). Bei
    /// Parallelprojektion unabhängig von `depth`.
    pub fn world_per_pixel(&self, depth: f32, viewport_h: f32) -> f32 {
        let h = viewport_h.max(1.0);
        match self.projection {
            Projection::Perspective => 2.0 * depth * (self.fov_y * 0.5).tan() / h,
            Projection::Orthographic => self.view_height() / h,
        }
    }

    /// Abstand vom Auge zu einem Punkt, der `along` vom Ursprung eines Strahls aus [`Self::ray`]
    /// entfernt liegt, für relative Tiefentoleranzen (Wahl, Verdeckung). Perspektivisch gilt
    /// `along` selbst (der Ursprung liegt auf der nahen Nahebene, wie bisher). Parallel liegt der
    /// Ursprung weit hinter dem virtuellen Auge; dort zählt der Abstand von dessen Ebene, der
    /// negativ ist, wenn der Punkt hinter dem Auge liegt (Toleranzen nehmen den Betrag).
    pub fn eye_depth(&self, along: f64) -> f64 {
        match self.projection {
            Projection::Perspective => along,
            Projection::Orthographic => along + f64::from(self.depth_range().0),
        }
    }

    /// Auge für Glanzlicht und Zebra: bei Parallelprojektion sehr weit entlang `back()`, damit
    /// die Blickrichtung für alle Punkte praktisch gleich ist.
    pub fn shading_eye(&self) -> Vec3 {
        match self.projection {
            Projection::Perspective => self.eye(),
            Projection::Orthographic => self.target + self.back() * (1000.0 * self.distance),
        }
    }

    /// Nah- und Fernebene als Abstand vor dem Augpunkt. Bei Parallelprojektion darf die Nahebene
    /// negativ sein: Geometrie hinter dem Augpunkt bleibt sichtbar.
    pub fn depth_range(&self) -> (f32, f32) {
        match self.projection {
            Projection::Perspective => (
                (self.distance * 0.01).max(0.001),
                self.distance * 100.0 + 10_000.0,
            ),
            Projection::Orthographic => {
                let d = self.distance * 100.0 + 10_000.0;
                (self.distance - d, self.distance + d)
            }
        }
    }

    pub fn projection(&self) -> Mat4 {
        let (near, far) = self.depth_range();
        let proj = match self.projection {
            Projection::Perspective => {
                glam::camera::rh::proj::directx::perspective(self.fov_y, self.aspect, near, far)
            }
            Projection::Orthographic => {
                let h = self.view_height();
                let w = h * self.aspect;
                glam::camera::rh::proj::directx::orthographic(
                    -w * 0.5,
                    w * 0.5,
                    -h * 0.5,
                    h * 0.5,
                    near,
                    far,
                )
            }
        };
        if self.ndc_offset == Vec2::ZERO {
            // Ohne Versatz bitgleich zur bisherigen Projektion.
            return proj;
        }
        Mat4::from_translation(self.ndc_offset.extend(0.0)) * proj
    }

    pub fn view_proj(&self) -> Mat4 {
        self.projection() * self.view()
    }

    /// Setzt das Seitenverhältnis. Zu kleine (oder nicht endliche) Größen werden ignoriert.
    /// Ohne Versatz folgt das sichtbare Seitenverhältnis dem Fenster. Das gilt auch für ein
    /// mittig liegendes, kleineres freies Rechteck (Versatz 0): Aufrufer mit freiem Rechteck
    /// rufen daher in jedem Bild `set_visible` nach `set_viewport` auf (oder nur `set_visible`).
    pub fn set_viewport(&mut self, width: f32, height: f32) {
        if width >= 1.0 && height >= 1.0 && width.is_finite() && height.is_finite() {
            self.aspect = width / height;
            if self.ndc_offset == Vec2::ZERO {
                self.visible_aspect = self.aspect;
            }
        }
    }

    /// `full`: Größe des ganzen Fensters in Pixeln; `visible`: freies Rechteck (Ecke oben links
    /// und Größe in Pixeln, Ursprung oben links des Fensters). Setzt `aspect`, `ndc_offset`,
    /// `visible_aspect` und `visible_height_fraction`. Zu kleine (oder nicht endliche) Größen
    /// werden ignoriert.
    pub fn set_visible(&mut self, full: Vec2, visible: (Vec2, Vec2)) {
        let (min, size) = visible;
        let ok = |v: Vec2| v.is_finite() && v.x >= 1.0 && v.y >= 1.0;
        if !ok(full) || !ok(size) || !min.is_finite() {
            return;
        }
        let centre = min + size * 0.5;
        self.aspect = full.x / full.y;
        self.ndc_offset = Vec2::new(centre.x / full.x * 2.0 - 1.0, 1.0 - centre.y / full.y * 2.0);
        self.visible_aspect = size.x / size.y;
        self.visible_height_fraction = size.y / full.y;
    }

    /// Kein freies Rechteck: Versatz 0, sichtbares Seitenverhältnis gleich dem des Fensters.
    pub fn clear_visible(&mut self) {
        self.ndc_offset = Vec2::ZERO;
        self.visible_aspect = self.aspect;
        self.visible_height_fraction = 1.0;
    }

    /// Eingeschränkter Orbit: z bleibt oben, der Höhenwinkel reicht bis exakt `±π/2`. Eine
    /// vorherige Neigung (freier Orbit) geht dabei verloren.
    pub fn orbit(&mut self, dx: f32, dy: f32) {
        let yaw = self.yaw() - dx * 0.01;
        let pitch = (self.pitch() + dy * 0.01).clamp(-FRAC_PI_2, FRAC_PI_2);
        self.rotation = orient(yaw, pitch);
    }

    /// Freier Orbit: dreht um die obere und die rechte Bildachse, auch über den Pol.
    pub fn orbit_free(&mut self, dx: f32, dy: f32) {
        let delta = Quat::from_axis_angle(self.up(), -dx * 0.01)
            * Quat::from_axis_angle(self.right(), -dy * 0.01);
        self.rotation = (delta * self.rotation).normalize();
    }

    /// Orbit um einen Punkt: Blickrichtung und Ziel drehen mit, `pivot` bleibt auf dem Bildschirm
    /// an derselben Stelle. `free` wählt freien oder eingeschränkten Orbit.
    pub fn orbit_about(&mut self, pivot: Vec3, dx: f32, dy: f32, free: bool) {
        let old = self.rotation;
        if free {
            self.orbit_free(dx, dy);
        } else {
            self.orbit(dx, dy);
        }
        let delta = self.rotation * old.inverse();
        self.target = pivot + delta * (self.target - pivot);
    }

    /// Verschiebt das Ziel parallel zum Bildschirm; `dx`, `dy` in Pixeln.
    pub fn pan(&mut self, dx: f32, dy: f32, viewport_height: f32) {
        let height = viewport_height.max(1.0);
        let scale = 2.0 * self.distance * (self.fov_y * 0.5).tan() / height;
        let inv = self.view().inverse();
        let right = inv.x_axis.truncate();
        let up = inv.y_axis.truncate();
        self.target += (-right * dx + up * dy) * scale;
    }

    /// `scroll` in Punkten; positiv = hineinzoomen.
    pub fn zoom(&mut self, scroll: f32) {
        self.distance = (self.distance * (-scroll * 0.002).exp()).clamp(0.01, 1.0e6);
    }

    /// Wie [`OrbitCamera::zoom`], aber auf den Punkt `cursor` (Punkte im Fenster der Größe
    /// `viewport`): Was dort auf der Zielebene liegt, bleibt unter dem Zeiger (wie Fusion).
    pub fn zoom_at(&mut self, scroll: f32, cursor: Vec2, viewport: Vec2) {
        let hold = self.on_target_plane(cursor, viewport);
        let before = self.distance;
        self.zoom(scroll);
        if let Some(p) = hold {
            // Streckung um `p`: Auge und Ziel rücken im selben Verhältnis, der Strahl zu `p`
            // bleibt. Mit dem wirklichen Verhältnis, falls der Abstand an seine Grenze stieß.
            self.target = p + (self.target - p) * (self.distance / before);
        }
    }

    /// Der Punkt unter `cursor` (Punkte im Fenster `viewport`) auf der Ebene durch das Ziel quer
    /// zur Blickrichtung.
    fn on_target_plane(&self, cursor: Vec2, viewport: Vec2) -> Option<Vec3> {
        if viewport.x < 1.0 || viewport.y < 1.0 {
            return None;
        }
        let ndc = Vec2::new(
            2.0 * cursor.x / viewport.x - 1.0,
            1.0 - 2.0 * cursor.y / viewport.y,
        );
        let (o, d) = self.ray(ndc);
        let vd = self.view_dir();
        let denom = d.dot(vd);
        (denom.abs() > 1e-9).then(|| o + d * ((self.target - o).dot(vd) / denom))
    }

    /// Strahl durch einen Punkt in normierten Gerätekoordinaten (x, y in [-1, 1], y nach oben).
    pub fn ray(&self, ndc: Vec2) -> (Vec3, Vec3) {
        if self.projection == Projection::Orthographic {
            // Parallel: Ursprung auf der Nahebene unter `ndc` (kann hinter dem virtuellen Auge
            // liegen), Richtung für alle gleich. Alles vor der Nahebene hat so t >= 0. In f64
            // gerechnet, erst am Ende nach f32 gewandelt.
            let h = self.view_height() as f64;
            let w = h * self.aspect as f64;
            let x = (ndc.x - self.ndc_offset.x) as f64 * w * 0.5;
            let y = (ndc.y - self.ndc_offset.y) as f64 * h * 0.5;
            let near = self.depth_range().0 as f64 - self.distance as f64;
            let origin = self.target.as_dvec3()
                + self.right().as_dvec3() * x
                + self.up().as_dvec3() * y
                + self.view_dir().as_dvec3() * near;
            return (origin.as_vec3(), self.view_dir());
        }
        // Inverse in f64: in f32 liegt der Strahl sonst bis etwa 1e-3 mm neben dem Punkt.
        let inv = self.view_proj().as_dmat4().inverse();
        let near = inv.project_point3(glam::DVec3::new(ndc.x as f64, ndc.y as f64, 0.0));
        let far = inv.project_point3(glam::DVec3::new(ndc.x as f64, ndc.y as f64, 1.0));
        (near.as_vec3(), (far - near).normalize().as_vec3())
    }

    /// Bildschirmposition in Pixeln (Ursprung oben links) oder `None` hinter der Kamera.
    pub fn project(&self, p: Vec3, viewport: Vec2) -> Option<Vec2> {
        Self::project_with(&self.view_proj(), p, viewport)
    }

    /// Wie [`OrbitCamera::project`] mit der vorab berechneten Matrix `view_proj`
    /// ([`OrbitCamera::view_proj`]): für viele Punkte je Bild, denn die Matrix neu aufzubauen
    /// kostet mehr als das Abbilden selbst (Skizzen 12, Task 12b).
    pub fn project_with(view_proj: &Mat4, p: Vec3, viewport: Vec2) -> Option<Vec2> {
        let clip = *view_proj * p.extend(1.0);
        if clip.w <= 1e-6 {
            return None;
        }
        let ndc = clip.truncate() / clip.w;
        Some(Vec2::new(
            (ndc.x * 0.5 + 0.5) * viewport.x,
            (0.5 - ndc.y * 0.5) * viewport.y,
        ))
    }

    /// Richtet die Kamera so aus, dass der Quader `min..max` ins freie Rechteck passt.
    pub fn frame_bounds(&mut self, min: Vec3, max: Vec3) {
        self.target = (min + max) * 0.5;
        let radius = ((max - min).length() * 0.5).max(1e-3);
        // Öffnungswinkel und Seitenverhältnis des freien Rechtecks. „Kein freies Rechteck“
        // heißt Versatz 0 und Anteil 1: Dann gelten genau `fov_y` und `aspect`, und
        // `visible_aspect` wird nicht beachtet. Grund: Kameras aus Strukturliteralen
        // (`aspect: 1.5, ..OrbitCamera::default()`) setzen nur `aspect`, `visible_aspect`
        // bliebe dort auf dem Standardwert 1 stehen und würde das Einpassen verändern.
        let (fov_vis, aspect_vis) =
            if self.ndc_offset == Vec2::ZERO && self.visible_height_fraction == 1.0 {
                (self.fov_y, self.aspect)
            } else {
                let fov = 2.0 * ((self.fov_y * 0.5).tan() * self.visible_height_fraction).atan();
                (fov, self.visible_aspect)
            };
        let half = (fov_vis * 0.5)
            .min((fov_vis * aspect_vis).atan() * 0.5)
            .max(0.05);
        self.distance = match self.projection {
            Projection::Perspective => radius / half.sin() * 1.15,
            Projection::Orthographic => {
                // Die Eckpunkte quer zur Blickrichtung müssen mit Rand in Höhe und Breite des
                // freien Rechtecks passen.
                let frac = if self.ndc_offset == Vec2::ZERO && self.visible_height_fraction == 1.0 {
                    1.0
                } else {
                    self.visible_height_fraction
                };
                let (right, up) = (self.right(), self.up());
                let half_ext = (max - min) * 0.5;
                let ex = half_ext.dot(right.abs());
                let ey = half_ext.dot(up.abs());
                let view_h = 2.0 * 1.15 * ey.max(ex / aspect_vis.max(1e-3)).max(1e-3) / frac;
                view_h / (2.0 * (self.fov_y * 0.5).tan())
            }
        }
        .clamp(0.01, 1.0e6);
    }

    /// Hat die Kamera ein freies Rechteck (Felder um die Ansicht)? Sonst gilt das ganze Fenster.
    fn has_free_rect(&self) -> bool {
        self.ndc_offset != Vec2::ZERO || self.visible_height_fraction != 1.0
    }

    /// Halbe Öffnung des freien Rechtecks als Tangens `(waagerecht, senkrecht)`; ohne freies
    /// Rechteck die des ganzen Fensters (wie in [`OrbitCamera::frame_bounds`]).
    fn visible_tangents(&self) -> (f32, f32) {
        let tan_v = (self.fov_y * 0.5).tan();
        if !self.has_free_rect() {
            (tan_v * self.aspect, tan_v)
        } else {
            let tan_v = tan_v * self.visible_height_fraction;
            (tan_v * self.visible_aspect, tan_v)
        }
    }

    /// Richtet die Kamera bei unveränderter Blickrichtung so aus, dass alle `points` ins freie
    /// Rechteck passen: Das Ziel kommt in die Mitte ihrer Hülle (quer zur Blickrichtung), der
    /// Abstand ist der kleinste, bei dem jeder Punkt mit dem Rand von `frame_bounds` (15 %)
    /// hineinpasst. Anders als `frame_bounds` (Kugel um den Quader) füllt eine ebene Fläche, auf
    /// die man senkrecht blickt, so die Breite oder Höhe des freien Rechtecks bis auf den Rand.
    /// Ohne endliche Punkte bleibt die Kamera unverändert.
    pub fn frame_points(&mut self, points: &[Vec3]) {
        let pts: Vec<Vec3> = points.iter().copied().filter(|p| p.is_finite()).collect();
        if pts.is_empty() {
            return;
        }
        let inv = self.view().inverse();
        let right = inv.x_axis.truncate();
        let up = inv.y_axis.truncate();
        let back = inv.z_axis.truncate();
        let local: Vec<Vec3> = pts
            .iter()
            .map(|p| Vec3::new(p.dot(right), p.dot(up), p.dot(back)))
            .collect();
        let (lo, hi) = local
            .iter()
            .fold((local[0], local[0]), |(a, b), &p| (a.min(p), b.max(p)));
        let c = (lo + hi) * 0.5;
        let (tan_h, tan_v) = self.visible_tangents();
        let (tan_h, tan_v) = (tan_h.max(1e-3), tan_v.max(1e-3));
        let margin = 1.15;
        // Ein Punkt im Abstand `dz` vor der Zielebene liegt `distance - dz` vor dem Auge.
        let ortho = self.projection == Projection::Orthographic;
        let mut distance = 1e-3_f32;
        for p in &local {
            let d = p - c;
            // Parallel gibt die Tiefe keinen Beitrag: nur die Ausdehnung quer zum Blick zählt.
            let dz = if ortho { 0.0 } else { d.z };
            distance = distance
                .max(dz + margin * d.x.abs() / tan_h)
                .max(dz + margin * d.y.abs() / tan_v);
        }
        if !ortho {
            // Mindestens doppelt so weit weg wie der vorderste Punkt vor der Zielebene (sonst
            // läge er bei sehr flachen Hüllen dicht am oder hinter dem Auge).
            distance = distance.max((hi.z - c.z) * 2.0);
        }
        self.target = right * c.x + up * c.y + back * c.z;
        self.distance = distance.clamp(0.01, 1.0e6);
    }

    /// Richtung zur Lichtquelle (leicht versetzt vom Betrachter, damit Flächen Tiefe bekommen).
    pub fn light_dir(&self) -> Vec3 {
        let inv = self.view().inverse();
        (inv.z_axis.truncate() + inv.y_axis.truncate() * 0.5 + inv.x_axis.truncate() * 0.3)
            .normalize()
    }

    /// Standardansicht von der gegebenen Seite (Blickrichtung auf das Ziel bleibt erhalten).
    pub fn set_view(&mut self, face: ViewFace) {
        let (yaw, pitch) = face.view();
        self.rotation = orient(yaw, pitch);
    }

    /// Stellt die Kamera vom Ziel aus in Richtung `to_camera`, ohne zu klemmen (auch exakt
    /// senkrecht). +z bleibt oben; nur bei (fast) senkrechter Richtung (`|z| > NEAR_VERTICAL`)
    /// ist die Bildschirm-Aufwärtsrichtung die Projektion von `up_hint` auf die Bildebene (bei
    /// verschwindender Projektion +y).
    pub fn look_along(&mut self, to_camera: Vec3, up_hint: Vec3) {
        let back = to_camera.normalize_or_zero();
        if back == Vec3::ZERO {
            return;
        }
        let project = |hint: Vec3| hint - back * hint.dot(back);
        let hint = if back.z.abs() > NEAR_VERTICAL {
            up_hint
        } else {
            Vec3::Z
        };
        let mut up = project(hint);
        if up.length_squared() < 1e-12 {
            up = project(Vec3::Y);
        }
        let up = up.normalize();
        let right = up.cross(back);
        self.rotation = Quat::from_mat3(&Mat3::from_cols(right, up, back)).normalize();
    }

    pub fn set_iso_view(&mut self) {
        self.rotation = orient(ISO_VIEW.0, ISO_VIEW.1);
    }

    /// Startansicht des Würfels (Home-Knopf): die isometrische Standardansicht. Das Einpassen
    /// übernimmt der Aufrufer.
    pub fn home(&mut self) {
        self.set_iso_view();
    }

    /// Die Kamera, gesehen im Rahmen des Würfels `frame` (Würfel nach Welt): gleiche Lage, die
    /// Ausrichtung relativ zum Rahmen. Damit rechnen Würfel, aktueller Bereich und Standardansichten
    /// in der Würfelorientierung („Vorderseite festlegen“). Einheitsrahmen: die Kamera unverändert.
    pub fn in_frame(&self, frame: Quat) -> OrbitCamera {
        if frame == Quat::IDENTITY {
            return *self;
        }
        let mut c = *self;
        c.rotation = (frame.inverse() * self.rotation).normalize();
        c
    }

    /// Die Kamera, starr mit `m` bewegt: Sie sieht einen ebenso bewegten Körper im selben Bild.
    pub fn moved(&self, m: &DMat4) -> OrbitCamera {
        let (_, turn, _) = m.to_scale_rotation_translation();
        let mut c = *self;
        c.target = m.transform_point3(self.target.as_dvec3()).as_vec3();
        c.rotation = (turn.as_quat() * self.rotation).normalize();
        c
    }

    /// Bringt eine im Würfelrahmen `frame` gerechnete Ausrichtung in die Welt.
    fn rotate_into_world(&mut self, frame: Quat) {
        if frame != Quat::IDENTITY {
            self.rotation = (frame * self.rotation).normalize();
        }
    }

    /// Standardansicht `face` des Würfels in seinem Rahmen `frame` (siehe [`Self::in_frame`]).
    pub fn set_view_framed(&mut self, face: ViewFace, frame: Quat) {
        self.set_view(face);
        self.rotate_into_world(frame);
    }

    /// Ansicht des Würfelbereichs `region` in seinem Rahmen `frame` (siehe [`Self::in_frame`]);
    /// ein ungültiger Bereich lässt die Kamera unverändert.
    pub fn set_view_region_framed(&mut self, region: CubeRegion, frame: Quat) {
        if !region.is_valid() {
            return;
        }
        self.set_view_region(region);
        self.rotate_into_world(frame);
    }

    /// Isometrische Ansicht des Würfels in seinem Rahmen `frame`.
    pub fn set_iso_view_framed(&mut self, frame: Quat) {
        self.set_iso_view();
        self.rotate_into_world(frame);
    }

    /// Blickt auf einen Bereich des Navigationswürfels: Flächen wie `set_view`, Kanten und Ecken
    /// entlang ihrer Normalen (Kante 45° zwischen den Seiten, Ecke im Isometrie-Winkel). Ein
    /// ungültiger Bereich (`CubeRegion::is_valid`) lässt die Kamera unverändert.
    pub fn set_view_region(&mut self, region: CubeRegion) {
        if !region.is_valid() {
            return;
        }
        match region {
            CubeRegion::Face(face) => self.set_view(face),
            // Kanten und Ecken sind nie senkrecht (|z| ≤ 1/√2), der Aufwärts-Hinweis wirkt nicht.
            _ => self.look_along(region.normal(), Vec3::Z),
        }
    }

    /// Fenster-Zoom: Das Rechteck `a`–`b` (Bildpunkte, Ursprung oben links) in einem Fenster der
    /// Größe `viewport` füllt danach das Fenster. Das Ziel wandert in die Mitte des Rechtecks (auf
    /// der Ebene des alten Ziels quer zur Blickrichtung), der Abstand wird mit dem größeren Anteil
    /// des Rechtecks am Fenster malgenommen (gilt für beide Projektionen, die Bildhöhe am Ziel ist
    /// zum Abstand proportional). Rechtecke unter 4 px Seitenlänge tun nichts.
    pub fn window_zoom(&mut self, a: Vec2, b: Vec2, viewport: Vec2) {
        if viewport.x < 1.0 || viewport.y < 1.0 {
            return;
        }
        let (w, h) = ((b.x - a.x).abs(), (b.y - a.y).abs());
        if w < 4.0 || h < 4.0 {
            return;
        }
        if let Some(p) = self.on_target_plane((a + b) * 0.5, viewport) {
            self.target = p;
        }
        // Gefüllt wird das freie Rechteck (ohne Felder das ganze Fenster).
        let (vw, vh) = if self.has_free_rect() {
            let vh = viewport.y * self.visible_height_fraction;
            (vh * self.visible_aspect, vh)
        } else {
            (viewport.x, viewport.y)
        };
        let f = (w / vw.max(1.0)).max(h / vh.max(1.0));
        self.distance = (self.distance * f).clamp(0.01, 1.0e6);
    }

    /// Blickt senkrecht auf eine Fläche mit der Außennormale `normal` (Blick auf). „Oben“ ist die
    /// nächstliegende Bildachse, also so wenig Drehung wie möglich: Mit `axes` (zwei Achsen `u`, `v`
    /// der Fläche) das von `±u`, `±v` mit dem größten Skalarprodukt zum bisherigen `up()`, sonst die
    /// Projektion des bisherigen `up()` in die Ebene (bei verschwindender Länge das um 90° gedrehte
    /// bisherige `right()`). Ziel und Abstand bleiben.
    ///
    /// Gleichstand: Liegen mehrere Achsen innerhalb von `1e-3` des besten Skalarprodukts (etwa aus
    /// der isometrischen Startansicht auf die XY-Ebene, wo das projizierte „oben“ genau die
    /// Diagonale ist), entscheidet nicht das Rauschen der Rechnung, sondern die feste Reihenfolge
    /// `+v`, `+u`, `−v`, `−u`. Für Ebenen und Skizzen ist `v` = `frame.y`: auf XY steht `+Y` oben,
    /// wie bei der Draufsicht des Würfels von vorn.
    pub fn look_at_normal(&mut self, normal: Vec3, axes: Option<(Vec3, Vec3)>) {
        const TIE: f32 = 1e-3;
        let back = normal.normalize_or_zero();
        if back == Vec3::ZERO {
            return;
        }
        let project = |v: Vec3| v - back * v.dot(back);
        let old_up = self.up();
        let up = axes.and_then(|(u, v)| {
            let cands: Vec<(Vec3, f32)> = [v, u, -v, -u]
                .into_iter()
                .map(project)
                .filter(|c| c.length_squared() > 1e-12)
                .map(Vec3::normalize)
                .map(|c| (c, old_up.dot(c)))
                .collect();
            let best = cands.iter().map(|c| c.1).fold(f32::MIN, f32::max);
            cands.iter().find(|c| c.1 >= best - TIE).map(|c| c.0)
        });
        let up = up.unwrap_or_else(|| {
            let p = project(old_up);
            if p.length_squared() >= 1e-12 {
                p.normalize()
            } else {
                // „oben“ liegt in der Blickrichtung: das bisherige `right()` um 90° gedreht.
                let r = project(self.right());
                let r = if r.length_squared() >= 1e-12 {
                    r.normalize()
                } else {
                    back.any_orthonormal_vector()
                };
                back.cross(r)
            }
        });
        let right = up.cross(back);
        self.rotation = Quat::from_mat3(&Mat3::from_cols(right, up, back)).normalize();
    }
}
