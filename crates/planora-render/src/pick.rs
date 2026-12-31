use crate::camera::OrbitCamera;
use crate::pick_bvh::{EdgeBoxes, PickBvh};
use crate::stroke::{Cuts, SLICE_EPS};
use glam::{Vec2, Vec3};
use planora_kernel::{Edge, Face, Id};
use planora_math::{DVec2, DVec3, Frame};
use planora_mesh::Mesh;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FaceHit {
    pub face: Id<Face>,
    pub distance: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EdgeHit {
    pub edge: Id<Edge>,
    pub pixel_distance: f32,
    /// Tiefe der getroffenen Stelle entlang des Mausstrahls, ab seinem Ursprung.
    pub depth: f32,
}

/// Bis zu so vielen Pixeln Unterschied gelten zwei Kanten oder Ecken unter dem Zeiger als
/// deckungsgleich: Dann entscheidet die Tiefe. Gezeichnet sind Kanten als Streckenzüge, darum
/// liegen auch deckungsgleiche Bögen im Bild bis zu etwa einem Pixel auseinander.
const SAME_SPOT_PX: f32 = 1.5;
/// So viele Pixelgrößen muss die vordere näher am Auge liegen, damit sie gewinnt. Was in derselben
/// Tiefe liegt (zwei Kanten an ihrer gemeinsamen Ecke), entscheidet der Bildabstand.
const SAME_DEPTH_PX: f32 = 2.0;

/// Der Treffer, der unter dem Zeiger gilt: der nächste im Bild; liegen mehrere übereinander
/// (von oben gesehen Kanten, die sich genau decken), der vorderste. `spot` liefert Bildabstand und
/// Tiefe eines Treffers; bei Gleichstand gilt der erste.
pub fn frontmost<T>(
    hits: impl IntoIterator<Item = T>,
    spot: impl Fn(&T) -> (f32, f32),
    camera: &OrbitCamera,
    viewport: Vec2,
) -> Option<T> {
    let mut near: Vec<T> = Vec::new();
    let mut least = f32::INFINITY;
    for hit in hits {
        let (dist, _) = spot(&hit);
        if dist <= least + SAME_SPOT_PX {
            least = least.min(dist);
            near.push(hit);
        }
    }
    near.retain(|h| spot(h).0 <= least + SAME_SPOT_PX);
    let front = near.iter().map(|h| spot(h).1).reduce(f32::min)?;
    let eye = camera.eye_depth(f64::from(front)) as f32;
    let same = SAME_DEPTH_PX * camera.world_per_pixel(eye, viewport.y);
    near.into_iter()
        .filter(|h| spot(h).1 <= front + same)
        .min_by(|a, b| spot(a).0.total_cmp(&spot(b).0))
}

pub(crate) fn to_vec3(p: DVec3) -> Vec3 {
    Vec3::new(p.x as f32, p.y as f32, p.z as f32)
}

/// Strahl gegen Dreieck, beidseitig und ohne Fugen (nach Woop, Benthin und Wald, „Watertight
/// Ray/Triangle Intersection“). Liefert die Strahllänge bis zum Treffer.
///
/// Die Ecken werden so geschert, dass der Strahl auf der z-Achse läuft; das Vorzeichen je Kante sagt,
/// auf welcher Seite er liegt. Zwei Dreiecke mit gemeinsamer Kante rechnen dafür mit denselben Zahlen
/// und bekommen genau entgegengesetzte Vorzeichen: Ein Strahl auf der Fuge trifft mindestens eines
/// von beiden. Das braucht keine Toleranz, knapp neben dem Körper trifft also nichts.
pub(crate) fn ray_triangle(o: Vec3, d: Vec3, a: Vec3, b: Vec3, c: Vec3) -> Option<f32> {
    // Größte Richtungskomponente als z.
    let m = d.abs();
    let kz = if m.x > m.y && m.x > m.z {
        0
    } else if m.y > m.z {
        1
    } else {
        2
    };
    let (kx, ky) = ((kz + 1) % 3, (kz + 2) % 3);
    let dz = f64::from(d[kz]);
    if dz == 0.0 {
        return None;
    }
    let (sx, sy) = (f64::from(d[kx]) / dz, f64::from(d[ky]) / dz);
    let shear = |p: Vec3| {
        let q = p.as_dvec3() - o.as_dvec3();
        DVec3::new(q[kx] - sx * q[kz], q[ky] - sy * q[kz], q[kz])
    };
    let (a, b, c) = (shear(a), shear(b), shear(c));
    let u = c.x * b.y - c.y * b.x;
    let v = a.x * c.y - a.y * c.x;
    let w = b.x * a.y - b.y * a.x;
    // Nur gleiche Vorzeichen (oder null) liegen innen; NaN trifft nie.
    let inside = (u >= 0.0 && v >= 0.0 && w >= 0.0) || (u <= 0.0 && v <= 0.0 && w <= 0.0);
    let det = u + v + w;
    if !inside || det.abs() < 1e-12 {
        return None;
    }
    let t = ((u * a.z + v * b.z + w * c.z) / (det * dz)) as f32;
    (t > 1e-6).then_some(t)
}

/// Nächstgelegene Fläche, die der Strahl trifft.
pub fn pick_face(mesh: &Mesh, origin: Vec3, dir: Vec3) -> Option<FaceHit> {
    let mut best: Option<FaceHit> = None;
    for range in &mesh.face_ranges {
        let start = range.first_index as usize;
        let end = start + range.index_count as usize;
        let Some(indices) = mesh.indices.get(start..end) else {
            continue;
        };
        for tri in indices.as_chunks::<3>().0 {
            let (Some(a), Some(b), Some(c)) = (
                mesh.positions.get(tri[0] as usize),
                mesh.positions.get(tri[1] as usize),
                mesh.positions.get(tri[2] as usize),
            ) else {
                continue;
            };
            if let Some(t) = ray_triangle(origin, dir, to_vec3(*a), to_vec3(*b), to_vec3(*c))
                && best.is_none_or(|h| t < h.distance)
            {
                best = Some(FaceHit {
                    face: range.face,
                    distance: t,
                });
            }
        }
    }
    best
}

/// Wie [`pick_face`], aber über den Suchbaum `index` ([`PickBvh::build`] für dasselbe Netz): Gleiche
/// Fläche und bitgleicher Abstand, bei Gleichstand das Dreieck, das in `pick_face` zuerst käme.
/// `pick_face` bleibt die Vergleichsimplementierung.
pub fn pick_face_indexed(mesh: &Mesh, index: &PickBvh, origin: Vec3, dir: Vec3) -> Option<FaceHit> {
    let (range, distance) = index.nearest(origin, dir)?;
    let face = mesh.face_ranges.get(range as usize)?.face;
    Some(FaceHit { face, distance })
}

fn closest_on_segment(p: Vec2, a: Vec2, b: Vec2) -> (Vec2, f32) {
    let ab = b - a;
    let len2 = ab.length_squared();
    let s = if len2 > 1e-12 {
        ((p - a).dot(ab) / len2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (a + ab * s, s)
}

/// Der Teil der Strecke `a..b`, den eine Ebene stehen lässt (`n·p + d <= SLICE_EPS`); `None`, wenn
/// sie ganz weggeschnitten ist.
fn keep_segment_plane(plane: [f32; 4], a: DVec3, b: DVec3) -> Option<(DVec3, DVec3)> {
    let [nx, ny, nz, d] = plane.map(f64::from);
    let n = DVec3::new(nx, ny, nz);
    let eps = f64::from(SLICE_EPS);
    let (va, vb) = (n.dot(a) + d - eps, n.dot(b) + d - eps);
    match (va > 0.0, vb > 0.0) {
        (false, false) => Some((a, b)),
        (true, true) => None,
        // Genau eine Seite ist weggeschnitten: an der Grenze kürzen.
        _ => {
            let at = a + (b - a) * (va / (va - vb));
            Some(if va > 0.0 { (at, b) } else { (a, at) })
        }
    }
}

/// Der Teil der Strecke `a..b`, den beide Ebenen von `cuts` stehen lassen; ohne Ebene die ganze
/// Strecke, `None`, wenn sie ganz weggeschnitten ist.
fn keep_segment(cuts: Cuts, a: DVec3, b: DVec3) -> Option<(DVec3, DVec3)> {
    let mut seg = (a, b);
    for plane in [cuts.slice, cuts.section].into_iter().flatten() {
        seg = keep_segment_plane(plane, seg.0, seg.1)?;
    }
    Some(seg)
}

/// Punkt der Strecke `a..b`, der dem Strahl am nächsten liegt (Parameter auf 0..1 begrenzt).
/// `None` bei entarteter oder fast paralleler Strecke.
fn ray_segment_closest(origin: Vec3, dir: Vec3, a: Vec3, b: Vec3) -> Option<Vec3> {
    let e = b - a;
    let r = a - origin;
    let ee = e.dot(e);
    let de = e.dot(dir);
    let denom = ee - de * de;
    if ee.is_nan() || ee <= 1e-12 || denom <= 1e-6 * ee {
        return None;
    }
    let s = ((de * dir.dot(r) - e.dot(r)) / denom).clamp(0.0, 1.0);
    s.is_finite().then(|| a + e * s)
}

/// Kante, die der Mausposition (in Pixeln, Ursprung oben links) am nächsten liegt, höchstens `max_px` entfernt.
/// `occluder` ist die Entfernung der vordersten getroffenen Fläche entlang des Mausstrahls, gemessen vom
/// Strahlursprung aus, also genau das, was `pick_face` für `camera.ray(..)` derselben Mausposition liefert.
/// Weiter entfernte Kanten gelten als verdeckt.
pub fn pick_edge(
    mesh: &Mesh,
    camera: &OrbitCamera,
    viewport: Vec2,
    cursor: Vec2,
    max_px: f32,
    occluder: Option<f32>,
) -> Option<EdgeHit> {
    pick_edge_sliced(
        mesh,
        camera,
        viewport,
        cursor,
        max_px,
        occluder,
        Cuts::default(),
    )
}

/// Wie [`pick_edge`], mit den Schnittebenen ([`Cuts`]: Slice und Querschnitt): Jede Strecke wird
/// vorher an den Ebenen gekürzt, ganz weggeschnittene zählen nicht. So verdrängt keine
/// weggeschnittene Kante eine sichtbare, und der weggeschnittene Teil einer Kante trifft nicht.
pub fn pick_edge_sliced(
    mesh: &Mesh,
    camera: &OrbitCamera,
    viewport: Vec2,
    cursor: Vec2,
    max_px: f32,
    occluder: Option<f32>,
    cuts: Cuts,
) -> Option<EdgeHit> {
    pick_edge_impl(mesh, None, camera, viewport, cursor, max_px, occluder, cuts)
}

/// Wie [`pick_edge_sliced`], aber Linien, deren Hüllbox ([`EdgeBoxes::build`] für dasselbe Netz)
/// weiter als `max_px` vom Zeiger abgebildet wird, werden gar nicht erst gerechnet. Gleiches
/// Ergebnis wie ohne Vorfilter.
#[allow(clippy::too_many_arguments)]
pub fn pick_edge_boxed(
    mesh: &Mesh,
    boxes: &EdgeBoxes,
    camera: &OrbitCamera,
    viewport: Vec2,
    cursor: Vec2,
    max_px: f32,
    occluder: Option<f32>,
    cuts: Cuts,
) -> Option<EdgeHit> {
    pick_edge_impl(
        mesh,
        Some(boxes),
        camera,
        viewport,
        cursor,
        max_px,
        occluder,
        cuts,
    )
}

#[allow(clippy::too_many_arguments)]
fn pick_edge_impl(
    mesh: &Mesh,
    boxes: Option<&EdgeBoxes>,
    camera: &OrbitCamera,
    viewport: Vec2,
    cursor: Vec2,
    max_px: f32,
    occluder: Option<f32>,
    cuts: Cuts,
) -> Option<EdgeHit> {
    if !(viewport.x >= 1.0 && viewport.y >= 1.0 && viewport.is_finite() && cursor.is_finite()) {
        return None;
    }
    // Gleicher Bezugspunkt wie bei `pick_face`: Ursprung und Richtung des Mausstrahls.
    let ndc = Vec2::new(
        2.0 * cursor.x / viewport.x - 1.0,
        1.0 - 2.0 * cursor.y / viewport.y,
    );
    let (ray_origin, ray_dir) = camera.ray(ndc);
    let view_proj = camera.view_proj();
    let mut hits: Vec<EdgeHit> = Vec::new();
    let mut least = f32::INFINITY;
    for (li, line) in mesh.edge_lines.iter().enumerate() {
        if boxes.is_some_and(|b| b.rejects(li, &view_proj, viewport, cursor, max_px)) {
            continue;
        }
        for seg in line.points.windows(2) {
            let Some((da, db)) = keep_segment(cuts, seg[0], seg[1]) else {
                continue;
            };
            let (wa, wb) = (to_vec3(da), to_vec3(db));
            let (Some(a), Some(b)) = (camera.project(wa, viewport), camera.project(wb, viewport))
            else {
                continue;
            };
            let (closest, s) = closest_on_segment(cursor, a, b);
            let dist = (cursor - closest).length();
            if dist > max_px || dist > least + SAME_SPOT_PX {
                continue;
            }
            // Tiefe aus der echten 3D-Geometrie: der Punkt der Kante, der dem Mausstrahl am
            // nächsten liegt (`s` aus dem Bildschirm ist nicht perspektivisch korrekt).
            let world = ray_segment_closest(ray_origin, ray_dir, wa, wb)
                .unwrap_or_else(|| wa + (wb - wa) * s);
            let along = (world - ray_origin).dot(ray_dir);
            // Toleranz: relativ (Tessellierung, f32) plus die Verschiebung, die entsteht, weil der
            // Cursor bis zu `max_px` Pixel neben der Kante liegen darf (Pixelgröße in der Tiefe `od`,
            // doppelt gerechnet für schräg verlaufende Kanten) plus ein kleiner absoluter Anteil.
            if occluder
                .is_some_and(|od| along > od + occlusion_tolerance(camera, od, viewport, max_px))
            {
                continue;
            }
            least = least.min(dist);
            hits.push(EdgeHit {
                edge: line.edge,
                pixel_distance: dist,
                depth: along,
            });
        }
    }
    frontmost(hits, |h| (h.pixel_distance, h.depth), camera, viewport)
}

/// Spielraum, um den eine Kante oder Ecke hinter dem Verdecker in der Strahltiefe `od` liegen
/// darf und doch sichtbar ist: 0,1 % des Abstands vom Auge (Tessellierung, f32), dazu die
/// Pixelgröße dort mal `2·max_px` und 0,01 absolut. Bei Parallelprojektion zählt der Abstand
/// vom virtuellen Auge ([`OrbitCamera::eye_depth`]), nicht die Strahllänge ab dem weit
/// entfernten Ursprung; perspektivisch ist beides dasselbe.
fn occlusion_tolerance(camera: &OrbitCamera, od: f32, viewport: Vec2, max_px: f32) -> f32 {
    let depth = camera.eye_depth(f64::from(od)) as f32;
    let pixel_world = camera.world_per_pixel(depth, viewport.y);
    1.0e-3 * depth.abs() + 2.0 * max_px * pixel_world + 0.01
}

/// Kanten, deren Bildschirmhülle den Zeiger enthält: das Rechteck um alle nicht weggeschnittenen
/// Punkte von `mesh.edge_lines` im Bild (Abbildung in Pixeln, Ursprung oben links), um `reach_px`
/// erweitert. Die Hülle ist grob (eine Kreiskante umfasst auch ihre Mitte); wer die Kanten weiter
/// prüft, rechnet ihre eigenen Punkte nach. Ohne Sichtprüfung: Verdeckte Kanten zählen mit.
/// Reihenfolge wie in `edge_lines`, jede Kante höchstens einmal.
pub fn edges_near(
    mesh: &Mesh,
    camera: &OrbitCamera,
    viewport: Vec2,
    cursor: Vec2,
    reach_px: f32,
    cuts: Cuts,
) -> Vec<Id<Edge>> {
    if !(viewport.x >= 1.0 && viewport.y >= 1.0 && viewport.is_finite() && cursor.is_finite()) {
        return Vec::new();
    }
    // Hülle je Kante (min, max); eine Kante kann aus mehreren Linienzügen bestehen.
    let mut hulls: Vec<(Id<Edge>, Vec2, Vec2)> = Vec::new();
    let mut index: std::collections::HashMap<Id<Edge>, usize> = std::collections::HashMap::new();
    for line in &mesh.edge_lines {
        for &p in &line.points {
            if cuts.cuts(p) {
                continue;
            }
            let Some(s) = camera.project(to_vec3(p), viewport) else {
                continue;
            };
            if !s.is_finite() {
                continue;
            }
            // Die Punkte einer Kante liegen in `edge_lines` zusammenhängend: meist ist es die
            // zuletzt begonnene Hülle; sonst gibt der Index (O(1)) die frühere.
            let slot = match hulls.last() {
                Some(h) if h.0 == line.edge => Some(hulls.len() - 1),
                _ => index.get(&line.edge).copied(),
            };
            match slot {
                Some(i) => {
                    hulls[i].1 = hulls[i].1.min(s);
                    hulls[i].2 = hulls[i].2.max(s);
                }
                None => {
                    index.insert(line.edge, hulls.len());
                    hulls.push((line.edge, s, s));
                }
            }
        }
    }
    hulls
        .into_iter()
        .filter(|&(_, lo, hi)| {
            cursor.x >= lo.x - reach_px
                && cursor.x <= hi.x + reach_px
                && cursor.y >= lo.y - reach_px
                && cursor.y <= hi.y + reach_px
        })
        .map(|(edge, _, _)| edge)
        .collect()
}

/// Strahl in Weltkoordinaten; `dir` muss nicht normiert sein (Abstände gelten in Vielfachen von
/// `dir`, bei normiertem `dir` also in mm wie [`FaceHit::distance`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ray {
    pub origin: DVec3,
    pub dir: DVec3,
}

/// Rechteck einer Konstruktionsebene (Skizzen 6): Mitte `frame.origin`, Kanten entlang
/// `frame.x` und `frame.y`, halbe Kantenlängen `half`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlaneRect {
    pub frame: Frame,
    pub half: DVec2,
}

impl PlaneRect {
    /// Die vier Ecken in Weltkoordinaten, gegen den Uhrzeigersinn um `frame.z`.
    pub fn corners(&self) -> [DVec3; 4] {
        let (hx, hy) = (self.half.x, self.half.y);
        [
            self.frame.point(-hx, -hy, 0.0),
            self.frame.point(hx, -hy, 0.0),
            self.frame.point(hx, hy, 0.0),
            self.frame.point(-hx, hy, 0.0),
        ]
    }
}

/// Trifft der Strahl das Rechteck (beidseitig)? Liefert die Strahllänge bis zum Treffer; parallel
/// zur Ebene, hinter dem Ursprung oder außerhalb des Rechtecks `None`.
pub fn pick_plane(ray: &Ray, rect: &PlaneRect) -> Option<f64> {
    let n = rect.frame.z;
    let denom = ray.dir.dot(n);
    if !denom.is_finite() || denom.abs() < 1e-12 {
        return None;
    }
    let t = (rect.frame.origin - ray.origin).dot(n) / denom;
    if !(t.is_finite() && t > 1e-9) {
        return None;
    }
    let local = rect.frame.to_local(ray.origin + ray.dir * t);
    (local.x.abs() <= rect.half.x && local.y.abs() <= rect.half.y).then_some(t)
}

/// Trifft der Strahl (ab `t >= 0`) die Strecke `a`–`b` innerhalb von `radius`? Liefert die
/// Strahllänge am Punkt des Strahls, der der Strecke am nächsten liegt; weiter entfernt, hinter
/// dem Anfang des Strahls oder bei ungültigen Werten `None`.
pub fn pick_axis(ray: &Ray, a: DVec3, b: DVec3, radius: f64) -> Option<f64> {
    let d = ray.dir;
    let e = b - a;
    let w = ray.origin - a;
    let (dd, de, ee) = (d.dot(d), d.dot(e), e.dot(e));
    if !(dd.is_finite() && ee.is_finite() && radius.is_finite() && dd > 1e-24) {
        return None;
    }
    // Das Minimum der (konvexen) Abstandsfunktion über t >= 0, s in [0, 1] liegt im Inneren
    // oder auf einer der drei Randgeraden; alle Kandidaten durchrechnen, den besten nehmen.
    let dist2 = |t: f64, s: f64| (w + d * t - e * s).length_squared();
    let mut best: Option<(f64, f64)> = None;
    let mut offer = |t: f64, s: f64| {
        let q = dist2(t, s);
        if q.is_finite() && best.is_none_or(|(bq, _)| q < bq) {
            best = Some((q, t));
        }
    };
    let (dw, ew) = (d.dot(w), e.dot(w));
    let denom = dd * ee - de * de;
    if ee > 1e-24 && denom > 1e-12 * dd * ee {
        let t = (de * ew - ee * dw) / denom;
        let s = (dd * ew - de * dw) / denom;
        if t >= 0.0 && (0.0..=1.0).contains(&s) {
            offer(t, s);
        }
    }
    // Strahlanfang: Lotfuß auf die Strecke.
    offer(
        0.0,
        if ee > 1e-24 {
            (ew / ee).clamp(0.0, 1.0)
        } else {
            0.0
        },
    );
    // Streckenenden: Lotfuß auf den Strahl.
    offer((-dw / dd).max(0.0), 0.0);
    offer(((de - dw) / dd).max(0.0), 1.0);
    let (q, t) = best?;
    (q <= radius * radius).then_some(t)
}

/// Eckpunkt (Anfang oder Ende einer Kante) nächst der Mausposition, höchstens `max_px` entfernt,
/// unter den Netzen `meshes` (je mit dem Index ihres Körpers). Liefert Körper, Kante und
/// `end` (`false` = Anfang). `occluder` wie bei [`pick_edge`]: Weiter entfernte Ecken gelten als
/// verdeckt und zählen nicht.
pub fn pick_vertex(
    meshes: &[(usize, &Mesh)],
    camera: &OrbitCamera,
    viewport: Vec2,
    cursor: Vec2,
    max_px: f32,
    occluder: Option<f32>,
) -> Option<(usize, Id<Edge>, bool)> {
    pick_vertex_sliced(
        meshes,
        camera,
        viewport,
        cursor,
        max_px,
        occluder,
        Cuts::default(),
    )
}

/// Wie [`pick_vertex`], mit den Schnittebenen ([`Cuts`]): weggeschnittene Ecken zählen nicht und
/// verdrängen keine sichtbaren.
pub fn pick_vertex_sliced(
    meshes: &[(usize, &Mesh)],
    camera: &OrbitCamera,
    viewport: Vec2,
    cursor: Vec2,
    max_px: f32,
    occluder: Option<f32>,
    cuts: Cuts,
) -> Option<(usize, Id<Edge>, bool)> {
    pick_vertex_impl(
        meshes.iter().map(|&(body, mesh)| (body, mesh, None)),
        camera,
        viewport,
        cursor,
        max_px,
        occluder,
        cuts,
    )
}

/// Wie [`pick_vertex_sliced`], mit dem Vorfilter [`EdgeBoxes`] je Netz (gleiches Ergebnis).
pub fn pick_vertex_boxed(
    meshes: &[(usize, &Mesh, &EdgeBoxes)],
    camera: &OrbitCamera,
    viewport: Vec2,
    cursor: Vec2,
    max_px: f32,
    occluder: Option<f32>,
    cuts: Cuts,
) -> Option<(usize, Id<Edge>, bool)> {
    pick_vertex_impl(
        meshes.iter().map(|&(body, mesh, b)| (body, mesh, Some(b))),
        camera,
        viewport,
        cursor,
        max_px,
        occluder,
        cuts,
    )
}

fn pick_vertex_impl<'a>(
    meshes: impl Iterator<Item = (usize, &'a Mesh, Option<&'a EdgeBoxes>)>,
    camera: &OrbitCamera,
    viewport: Vec2,
    cursor: Vec2,
    max_px: f32,
    occluder: Option<f32>,
    cuts: Cuts,
) -> Option<(usize, Id<Edge>, bool)> {
    if !(viewport.x >= 1.0 && viewport.y >= 1.0 && viewport.is_finite() && cursor.is_finite()) {
        return None;
    }
    let ndc = Vec2::new(
        2.0 * cursor.x / viewport.x - 1.0,
        1.0 - 2.0 * cursor.y / viewport.y,
    );
    let (ray_origin, ray_dir) = camera.ray(ndc);
    // Treffer: Körper, Kante, Ende, Abstand in Pixeln und Tiefe.
    let mut hits: Vec<(usize, Id<Edge>, bool, f32, f32)> = Vec::new();
    let mut least = f32::INFINITY;
    let view_proj = camera.view_proj();
    for (body, mesh, boxes) in meshes {
        for (li, line) in mesh.edge_lines.iter().enumerate() {
            if boxes.is_some_and(|b| b.rejects(li, &view_proj, viewport, cursor, max_px)) {
                continue;
            }
            let (Some(first), Some(last)) = (line.points.first(), line.points.last()) else {
                continue;
            };
            for (end, p) in [(false, *first), (true, *last)] {
                if cuts.cuts(p) {
                    continue;
                }
                let world = to_vec3(p);
                let Some(at) = camera.project(world, viewport) else {
                    continue;
                };
                let dist = (cursor - at).length();
                if dist.is_nan() || dist > max_px || dist > least + SAME_SPOT_PX {
                    continue;
                }
                // Gleiche Toleranz wie bei `pick_edge`: Der Zeiger darf bis `max_px` neben der
                // Ecke liegen, der Strahl trifft dann eine Fläche etwas davor oder dahinter.
                let along = (world - ray_origin).dot(ray_dir);
                if occluder.is_some_and(|od| {
                    along > od + occlusion_tolerance(camera, od, viewport, max_px)
                }) {
                    continue;
                }
                least = least.min(dist);
                hits.push((body, line.edge, end, dist, along));
            }
        }
    }
    frontmost(hits, |h| (h.3, h.4), camera, viewport).map(|(body, edge, end, ..)| (body, edge, end))
}
