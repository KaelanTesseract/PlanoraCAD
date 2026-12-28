//! Kernel-Daten einer NURBS-Fläche: die Fläche selbst, Kennzeichen für geschlossene Richtungen
//! (Naht wie beim Zylinder), erkannte Pole und ein beim ersten Gebrauch aufgebautes Raster aus
//! Stützpunkten für die Suche nach dem nächsten Punkt.

mod pole;
mod ray;
pub mod ray_tree;
mod sheets;

pub use ray::RAY_GRAZING_COS;

use crate::error::KernelError;
use planora_i18n::tr;
use planora_math::nurbs::{BezierPatch, MAX_CONTROL_TOTAL, NurbsSurface, uncounted};
use planora_math::{DVec3, Frame};
use std::sync::OnceLock;

/// Zwei Kontrollpunkte, die höchstens so weit (mm) auseinander liegen, gelten als derselbe Punkt
/// (Nahtprüfung periodischer Flächen, Erkennung zusammengefallener Kontrollpunktreihen).
const SAME_POINT_TOL: f64 = 1e-9;
/// Zwei Gewichte, deren relativer Unterschied höchstens so groß ist, gelten als gleich.
const SAME_WEIGHT_RATIO: f64 = 1e-9;
/// Rasterpunkte je Kontrollpunkt und Richtung.
const GRID_PER_CONTROL: usize = 4;
/// Kleinste Zahl Rasterpunkte je Richtung.
const GRID_MIN: usize = 16;
/// Höchstzahl Rasterpunkte insgesamt (begrenzt Speicher und Suchaufwand).
const GRID_MAX_POINTS: usize = 250_000;
/// Zahl der besten örtlichen Rasterminima, von denen die Newton-Suche startet.
const NEWTON_STARTS: usize = 3;
/// Höchstzahl Newton-Schritte je Start.
const NEWTON_STEPS: usize = 40;
/// Newton endet, wenn der Schritt kleiner als dieser Bruchteil des Parameterbereichs ist
/// (oder kleiner als die Auflösung des Parameters, siehe `PARAM_RESOLUTION_ULPS`).
const STEP_RATIO: f64 = 1e-12;
/// Auflösung eines Parameterwerts in Vielfachen von `f64::EPSILON · |Wert|`: Liegt der Bereich
/// weit von 0 (etwa `[1e5, 1e5 + 1]`), ist ein Schritt von `STEP_RATIO` · Bereich in `f64` gar
/// nicht darstellbar; dann gilt die Auflösung als Schrittgrenze und als Rest beim Gradienten.
const PARAM_RESOLUTION_ULPS: f64 = 4.0;
/// Größter Newton-Schritt je Richtung als Bruchteil des Parameterbereichs (Dämpfung).
const MAX_STEP_FRACTION: f64 = 0.5;
/// Höchstzahl Halbierungen des Schritts, bis der Abstand sinkt.
const MAX_HALVINGS: usize = 30;
/// Regularisierung der Hesse-Matrix als Bruchteil ihrer Spur (Pole, flache Richtungen).
const HESSIAN_REGULARIZATION: f64 = 1e-12;
/// Untergrenze der Regularisierung (Spur null).
const HESSIAN_FLOOR: f64 = 1e-300;
/// Versätze (Bruchteil des Wegs zur Bereichsmitte), an denen die Ersatznormale eines entarteten
/// Punkts (Pol) gesucht wird.
const NORMAL_OFFSETS: [f64; 3] = [1e-6, 1e-4, 1e-2];
/// Gegenprobe über die Bézier-Flicken: gesucht wird nur ein um mindestens diesen Anteil näherer
/// Fußpunkt (grobe Fehlgriffe des Rasters); höchstens so viele Newton-Starts.
const PATCH_CHECK_GAP: f64 = 0.25;
const PATCH_CHECK_WORK: usize = 16;
/// Teilungstiefe der Blätter je Bézier-Flicken (4^2 = 16) und Höchstzahl Flicken mit Blättern.
const PATCH_LEAF_DEPTH: usize = 2;
const PATCH_TREE_MAX: usize = 4096;
/// … und nur für Abstände zwischen diesen Vielfachen der größten Rasterzelle.
const PATCH_CHECK_MIN: f64 = 0.05;
const PATCH_CHECK_REACH: f64 = 2.0;
/// Dünne Flächen, bei denen das Raster zwei Seiten nicht trennt. Geschlossen (flach gedrückte
/// Kugel oder Torus): Die dünnste Ausdehnung liegt unter diesem Vielfachen der größten Rasterzelle.
/// Geschlossen oder offen (Teildrehung, gezogener Spline): scharf gefaltet ([`FOLD_COS`]) oder mit
/// zwei Seiten, die enger beieinanderliegen als die Rasterpunkte ([`sheets::sheets_close`]). Dort
/// sucht [`NurbsSurfaceData::deep_check`] weiter, sobald der Abstand über der Rundung liegt.
const THIN_CELLS: f64 = 1.0;
const THIN_ROUNDING: f64 = 1e-9;
/// Dreht sich die Normale zwischen zwei benachbarten Rasterpunkten so weit (Kosinus, 45°), ist
/// die Fläche dort schärfer gefaltet, als das Raster auflöst. Ein Kreis dreht je Rasterschritt nur
/// um etwa 15°.
const FOLD_COS: f64 = 0.7;
/// Höchstzahl geteilter Flicken je Suche in [`NurbsSurfaceData::deep_check`].
const DEEP_WORK: usize = 1200;
/// So viel näher (Anteil) muss ein Flicken liegen, damit die Suche ihn noch prüft: höchstens so
/// weit kann ihr Ergebnis über dem kleinsten Abstand liegen.
const DEEP_GAP: f64 = 0.01;
/// Rasternormalen, entlang derer die Ausdehnung gemessen wird.
const THIN_DIRECTIONS: usize = 64;
/// Feineres Raster je Richtung über den Zellen um den besten Rasterpunkt, wenn die grobe Suche
/// nichts oder nur einen Randpunkt findet.
const REFINE_SAMPLES: usize = 16;
/// Meridiane, auf denen neben einem Pol neu gestartet wird, und der Abstand dieser Startpunkte
/// vom Pol als Bruchteil des v-Bereichs.
const POLE_MERIDIANS: usize = 16;
const POLE_START_FRACTION: f64 = 1e-3;
/// Ergebnis von `signed_distance` für nicht endliche Punkte (sehr weit weg, nie NaN).
const FAR_AWAY: f64 = f64::MAX;
/// Rasterpunkte je Kachel und Richtung (Kacheln mit Hüllquader beschleunigen die Rastersuche).
const TILE: usize = 8;
/// Stationarität einer freien Richtung: `|r · S_i| ≤ |S_i| · (ORTHO_TOL · |r| + ROUND_TOL · Größe)`
/// (Kosinus zwischen Abstandsvektor und Tangente; der zweite Term deckt Rundung bei Punkten auf
/// der Fläche ab, `Größe` = Betrag der beteiligten Koordinaten).
const ORTHO_TOL: f64 = 1e-6;
const ROUND_TOL: f64 = 1e-12;
/// Ein Startwert-Ergebnis gilt als nicht global, wenn ein Rasterpunkt um mehr als diesen
/// Bruchteil (des Abstandsquadrats) näher liegt.
const VERIFY_RATIO: f64 = 1e-9;

/// Parameterpaar `(u, v)`.
type Uv = (f64, f64);

/// Bézier-Flicken als Knoten des Baums für `patch_check`: Hüllquader und Blätter
/// (Hüllquader, Parametermitte).
struct PatchNode {
    bounds: (DVec3, DVec3),
    leaves: Vec<((DVec3, DVec3), Uv)>,
    /// Der Flicken selbst, nur bei dünnen Flächen (zum Weiterteilen).
    patch: Option<BezierPatch>,
}

/// Kachel des Rasters `(i0, i1, j0, j1, lo, hi)`: Indexbereiche `[i0, i1) × [j0, j1)` und der
/// Hüllquader ihrer Rasterpunkte.
type Tile = (usize, usize, usize, usize, DVec3, DVec3);

/// Raster aus Stützpunkten mit Position und Normale, Index `i * nv + j`, dazu Kacheln mit dem
/// Hüllquader ihrer Rasterpunkte.
struct Grid {
    /// Punkte der Pole, wie `poles_v`.
    poles: Vec<DVec3>,
    nu: usize,
    nv: usize,
    us: Vec<f64>,
    vs: Vec<f64>,
    points: Vec<DVec3>,
    normals: Vec<DVec3>,
    tiles: Vec<Tile>,
    /// Größte Diagonale einer Rasterzelle: jeder Flächenpunkt liegt höchstens so weit von einem
    /// Eckpunkt seiner Zelle entfernt (bis auf die Wölbung innerhalb der Zelle).
    cell_reach: f64,
    /// Fläche mit eng benachbarten Seiten oder scharfer Falte (siehe [`THIN_CELLS`]).
    thin: bool,
}

/// Dünnste Ausdehnung der Punkte entlang einiger der Normalen.
fn thinnest(points: &[DVec3], normals: &[DVec3]) -> f64 {
    normals
        .iter()
        .step_by(normals.len().div_ceil(THIN_DIRECTIONS).max(1))
        .filter(|n| **n != DVec3::ZERO)
        .map(|n| {
            let (lo, hi) = points
                .iter()
                .map(|p| p.dot(*n))
                .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), x| {
                    (a.min(x), b.max(x))
                });
            hi - lo
        })
        .fold(f64::INFINITY, f64::min)
}

/// Quadrat des Abstands von `p` zum Quader `[lo, hi]` (untere Schranke für alle Punkte darin).
fn box_distance2(p: DVec3, lo: DVec3, hi: DVec3) -> f64 {
    let d = (lo - p).max(DVec3::ZERO).max(p - hi);
    d.length_squared()
}

/// NURBS-Fläche im Kernel (siehe Modulbeschreibung). Wird über `Arc` geteilt.
///
/// Die natürliche Normale `S_u × S_v` folgt allein der Parametrisierung. Bei einer Drehfläche aus
/// `NurbsSurface::revolve` (u = Winkel gegen den Uhrzeigersinn um die Achse) zeigt sie nach außen,
/// wenn die Profilkurve (v) in Achsrichtung läuft, und nach innen, wenn sie gegen die
/// Achsrichtung läuft – etwa bei einem Halbkreis von oben nach unten (Kugel mit Innennormale).
/// Wer Körper baut, muss `same_sense` deshalb aus der Geometrie bestimmen, nicht annehmen.
pub struct NurbsSurfaceData {
    surface: NurbsSurface,
    frame: Frame,
    periodic_u: bool,
    periodic_v: bool,
    poles_v: Vec<f64>,
    grid: OnceLock<Grid>,
    /// Bézier-Flicken für `patch_check` (`None`, wenn die Zerlegung zu groß wäre).
    patches: OnceLock<Vec<PatchNode>>,
    /// Bézier-Flicken für den Strahlschnitt (None, wenn die Zerlegung zu groß wäre).
    bezier: OnceLock<Option<Vec<BezierPatch>>>,
}

impl std::fmt::Debug for NurbsSurfaceData {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NurbsSurfaceData")
            .field("surface", &self.surface)
            .field("periodic_u", &self.periodic_u)
            .field("periodic_v", &self.periodic_v)
            .field("poles_v", &self.poles_v)
            .finish_non_exhaustive()
    }
}

fn same_point(a: DVec3, b: DVec3) -> bool {
    a.distance(b) <= SAME_POINT_TOL
}

fn same_weight(a: f64, b: f64) -> bool {
    (a - b).abs() <= SAME_WEIGHT_RATIO * a.abs().max(b.abs())
}

impl NurbsSurfaceData {
    /// Prüft die Kennzeichen und erkennt die Pole:
    /// - `periodic_u` nur, wenn erste und letzte Kontrollpunktreihe in u übereinstimmen
    ///   (Punkte und Gewichte), analog `periodic_v`;
    /// - eine in u zusammengefallene Kontrollpunktreihe (Pol) nur am Rand `v0` oder `v1`;
    /// - keine in v zusammengefallene Reihe (Pole in u-Richtung werden nicht unterstützt);
    /// - höchstens `MAX_CONTROL_TOTAL` Kontrollpunkte.
    pub fn new(
        surface: NurbsSurface,
        periodic_u: bool,
        periodic_v: bool,
    ) -> Result<Self, KernelError> {
        let (nu, nv) = surface.counts();
        if nu.saturating_mul(nv) > MAX_CONTROL_TOTAL {
            return Err(KernelError::InvalidSurface(tr!(
                "kernel-surface-too-many-points",
                max = MAX_CONTROL_TOTAL
            )));
        }
        let same = |a: (usize, usize), b: (usize, usize)| {
            same_point(surface.control_at(a.0, a.1), surface.control_at(b.0, b.1))
                && same_weight(surface.weight_at(a.0, a.1), surface.weight_at(b.0, b.1))
        };
        if periodic_u && !(0..nv).all(|j| same((0, j), (nu - 1, j))) {
            return Err(KernelError::InvalidSurface(tr!(
                "kernel-surface-not-closed-u"
            )));
        }
        if periodic_v && !(0..nu).all(|i| same((i, 0), (i, nv - 1))) {
            return Err(KernelError::InvalidSurface(tr!(
                "kernel-surface-not-closed-v"
            )));
        }
        // Reihe mit festem u-Index zusammengefallen: Pol in u-Richtung.
        let column_collapsed = |i: usize| {
            (1..nv).all(|j| same_point(surface.control_at(i, j), surface.control_at(i, 0)))
        };
        if (0..nu).any(column_collapsed) {
            return Err(KernelError::InvalidSurface(tr!("kernel-surface-pole-u")));
        }
        let (_, (v0, v1)) = surface.domain();
        let mut poles_v = Vec::new();
        for j in 0..nv {
            let collapsed =
                (1..nu).all(|i| same_point(surface.control_at(i, j), surface.control_at(0, j)));
            if !collapsed {
                continue;
            }
            if j == 0 {
                poles_v.push(v0);
            } else if j == nv - 1 {
                poles_v.push(v1);
            } else {
                return Err(KernelError::InvalidSurface(tr!(
                    "kernel-surface-inner-pole"
                )));
            }
        }
        let mut data = NurbsSurfaceData {
            surface,
            frame: Frame::WORLD,
            periodic_u,
            periodic_v,
            poles_v,
            grid: OnceLock::new(),
            patches: OnceLock::new(),
            bezier: OnceLock::new(),
        };
        let (lo, hi) = data.control_bounds();
        data.frame.origin = (lo + hi) * 0.5;
        Ok(data)
    }

    pub fn surface(&self) -> &NurbsSurface {
        &self.surface
    }

    /// Referenzsystem (Mitte des Hüllquaders der Kontrollpunkte, Weltachsen); ohne geometrische
    /// Bedeutung.
    pub fn frame(&self) -> &Frame {
        &self.frame
    }

    pub fn is_periodic_u(&self) -> bool {
        self.periodic_u
    }

    pub fn is_periodic_v(&self) -> bool {
        self.periodic_v
    }

    /// v-Werte, an denen die u-Linie zu einem Punkt zusammenfällt (an den Rändern erkannt).
    pub fn poles_v(&self) -> &[f64] {
        &self.poles_v
    }

    /// Hüllquader der Kontrollpunkte (enthält die ganze Fläche).
    pub fn control_bounds(&self) -> (DVec3, DVec3) {
        let (nu, nv) = self.surface.counts();
        (0..nu)
            .flat_map(|i| (0..nv).map(move |j| (i, j)))
            .map(|(i, j)| self.surface.control_at(i, j))
            .fold(
                (DVec3::splat(f64::INFINITY), DVec3::splat(f64::NEG_INFINITY)),
                |(lo, hi), p| (lo.min(p), hi.max(p)),
            )
    }

    /// Dieselben Kennzeichen für die abgebildete Fläche; die Prüfungen laufen erneut.
    pub fn transformed(&self, f: impl Fn(DVec3) -> DVec3) -> Result<Self, KernelError> {
        let s = self
            .surface
            .transformed(f)
            .map_err(|e| KernelError::InvalidSurface(e.to_string()))?;
        NurbsSurfaceData::new(s, self.periodic_u, self.periodic_v)
    }

    /// Faltet Parameter geschlossener Richtungen in den Bereich (nur außerhalb des Bereichs,
    /// damit die Ränder selbst erhalten bleiben).
    pub fn wrap(&self, u: f64, v: f64) -> (f64, f64) {
        let ((u0, u1), (v0, v1)) = self.surface.domain();
        let fold = |x: f64, a: f64, b: f64, periodic: bool| {
            if periodic && x.is_finite() && (x < a || x > b) {
                a + (x - a).rem_euclid(b - a)
            } else {
                x
            }
        };
        (
            fold(u, u0, u1, self.periodic_u),
            fold(v, v0, v1, self.periodic_v),
        )
    }

    pub fn point(&self, u: f64, v: f64) -> DVec3 {
        let (u, v) = self.wrap(u, v);
        self.surface.point(u, v)
    }

    /// Einheitsnormale `S_u × S_v`; an entarteten Stellen (Pol) die Normale eines leicht zur
    /// Bereichsmitte versetzten Punkts. `DVec3::ZERO` nur, wenn auch dort keine existiert.
    pub fn normal(&self, u: f64, v: f64) -> DVec3 {
        let (u, v) = self.wrap(u, v);
        let n = self.surface.normal(u, v);
        if n != DVec3::ZERO {
            return n;
        }
        let ((u0, u1), (v0, v1)) = self.surface.domain();
        let (u, v) = (
            if u.is_finite() { u.clamp(u0, u1) } else { u0 },
            if v.is_finite() { v.clamp(v0, v1) } else { v0 },
        );
        let (uc, vc) = (0.5 * (u0 + u1), 0.5 * (v0 + v1));
        NORMAL_OFFSETS
            .iter()
            .map(|f| self.surface.normal(u + (uc - u) * f, v + (vc - v) * f))
            .find(|n| *n != DVec3::ZERO)
            .unwrap_or(DVec3::ZERO)
    }

    fn grid(&self) -> &Grid {
        self.grid.get_or_init(|| {
            // Zwischenspeicher: Auswertungen nicht zählen (siehe `uncounted`).
            uncounted(|| {
                let (cu, cv) = self.surface.counts();
                let mut nu = (GRID_PER_CONTROL * cu).max(GRID_MIN);
                let mut nv = (GRID_PER_CONTROL * cv).max(GRID_MIN);
                if nu * nv > GRID_MAX_POINTS {
                    let f = (GRID_MAX_POINTS as f64 / (nu * nv) as f64).sqrt();
                    nu = ((nu as f64 * f) as usize).max(2);
                    nv = ((nv as f64 * f) as usize).max(2);
                    nv = nv.min(GRID_MAX_POINTS / nu);
                }
                let ((u0, u1), (v0, v1)) = self.surface.domain();
                let at =
                    |a: f64, b: f64, k: usize, n: usize| a + (b - a) * k as f64 / (n - 1) as f64;
                let us: Vec<f64> = (0..nu).map(|i| at(u0, u1, i, nu)).collect();
                let vs: Vec<f64> = (0..nv).map(|j| at(v0, v1, j, nv)).collect();
                let mut points = Vec::with_capacity(nu * nv);
                let mut normals = Vec::with_capacity(nu * nv);
                for &u in &us {
                    for &v in &vs {
                        points.push(self.surface.point(u, v));
                        normals.push(self.normal(u, v));
                    }
                }
                let mut tiles = Vec::new();
                for i0 in (0..nu).step_by(TILE) {
                    for j0 in (0..nv).step_by(TILE) {
                        let (i1, j1) = ((i0 + TILE).min(nu), (j0 + TILE).min(nv));
                        let (mut lo, mut hi) =
                            (DVec3::splat(f64::INFINITY), DVec3::splat(f64::NEG_INFINITY));
                        for i in i0..i1 {
                            for q in &points[i * nv + j0..i * nv + j1] {
                                lo = lo.min(*q);
                                hi = hi.max(*q);
                            }
                        }
                        tiles.push((i0, i1, j0, j1, lo, hi));
                    }
                }
                let mut cell_reach = 0.0_f64;
                for i in 0..nu - 1 {
                    for j in 0..nv - 1 {
                        let at = |a: usize, b: usize| points[a * nv + b];
                        cell_reach = cell_reach
                            .max(at(i, j).distance(at(i + 1, j + 1)))
                            .max(at(i + 1, j).distance(at(i, j + 1)));
                    }
                }
                let folded = || {
                    let sharp = |a: usize, b: usize| {
                        let (m, n) = (normals[a], normals[b]);
                        m != DVec3::ZERO && n != DVec3::ZERO && m.dot(n) < FOLD_COS
                    };
                    (0..nu * nv).any(|k| {
                        (k % nv + 1 < nv && sharp(k, k + 1))
                            || (k + nv < nu * nv && sharp(k, k + nv))
                    })
                };
                let closed = self.periodic_u || self.periodic_v;
                let thin = (closed && thinnest(&points, &normals) < THIN_CELLS * cell_reach)
                    || folded()
                    || sheets::sheets_close(&points, &normals, nv);
                let poles = self
                    .poles_v
                    .iter()
                    .map(|v| self.surface.point(u0, *v))
                    .collect();
                Grid {
                    thin,
                    poles,
                    nu,
                    nv,
                    us,
                    vs,
                    points,
                    normals,
                    tiles,
                    cell_reach,
                }
            })
        })
    }

    /// Kacheln nach unterer Abstandsschranke zu `p` geordnet: `(Schranke², Kachel)`.
    fn tile_order(&self, p: DVec3) -> Vec<(f64, usize)> {
        let g = self.grid();
        let mut order: Vec<(f64, usize)> = g
            .tiles
            .iter()
            .enumerate()
            .map(|(k, t)| (box_distance2(p, t.4, t.5), k))
            .collect();
        order.sort_by(|a, b| a.0.total_cmp(&b.0));
        order
    }

    /// Ist der Rasterpunkt `(i, j)` mit Abstandsquadrat `here` ein örtliches Minimum
    /// (8er-Nachbarschaft, über die Naht hinweg bei geschlossenen Richtungen)?
    fn is_grid_minimum(&self, p: DVec3, i: usize, j: usize, here: f64) -> bool {
        let g = self.grid();
        let neighbour = |k: isize, n: usize, periodic: bool| -> Option<usize> {
            if (0..n as isize).contains(&k) {
                Some(k as usize)
            } else if periodic {
                // Erster und letzter Rasterpunkt fallen zusammen: über die Naht hinweg den
                // vorletzten bzw. zweiten nehmen.
                Some(if k < 0 { n - 2 } else { 1 })
            } else {
                None
            }
        };
        for di in -1isize..=1 {
            for dj in -1isize..=1 {
                if di == 0 && dj == 0 {
                    continue;
                }
                let (Some(a), Some(b)) = (
                    neighbour(i as isize + di, g.nu, self.periodic_u),
                    neighbour(j as isize + dj, g.nv, self.periodic_v),
                ) else {
                    continue;
                };
                if g.points[a * g.nv + b].distance_squared(p) < here {
                    return false;
                }
            }
        }
        true
    }

    /// Die bis zu `k` besten Rasterpunkte (nur örtliche Minima, wenn `local`), aufsteigend nach
    /// Abstandsquadrat, gleich gute nur einmal. Bei `local` zählen nur Minima, deren Abstand
    /// höchstens um `cell_reach` über dem besten liegt (weiter entfernte Minima können nicht im
    /// Einzugsbereich des nächsten Flächenpunkts liegen, denn dessen Zelle hat einen Eckpunkt
    /// innerhalb `cell_reach`). Kacheln, deren Schranke nicht unter der aktuellen Grenze liegt,
    /// werden übersprungen.
    fn grid_best(&self, p: DVec3, k: usize, local: bool) -> Vec<(usize, f64)> {
        let g = self.grid();
        let mut best: Vec<(usize, f64)> = Vec::with_capacity(k + 1);
        let limit_of = |best: &[(usize, f64)]| {
            let kth = if best.len() == k {
                best[k - 1].1
            } else {
                f64::INFINITY
            };
            match best.first() {
                Some(b) if local => kth.min((b.1.sqrt() + g.cell_reach).powi(2)),
                _ => kth,
            }
        };
        for (bound, t) in self.tile_order(p) {
            if bound >= limit_of(&best) {
                break;
            }
            let (i0, i1, j0, j1, ..) = g.tiles[t];
            for i in i0..i1 {
                for j in j0..j1 {
                    let idx = i * g.nv + j;
                    let d2 = g.points[idx].distance_squared(p);
                    if d2 >= limit_of(&best)
                        || best.iter().any(|b| b.1 == d2)
                        || (local && !self.is_grid_minimum(p, i, j, d2))
                    {
                        continue;
                    }
                    let pos = best.partition_point(|b| b.1 < d2);
                    best.insert(pos, (idx, d2));
                    best.truncate(k);
                    // Ein neues Bestes kann früher gefundene Minima aus dem Fenster schieben.
                    let limit = limit_of(&best);
                    best.retain(|b| b.1 <= limit);
                }
            }
        }
        best
    }

    /// Liegt ein Rasterpunkt mit Abstandsquadrat unter `limit2`?
    fn grid_has_closer(&self, p: DVec3, limit2: f64) -> bool {
        let g = self.grid();
        g.tiles.iter().any(|&(i0, i1, j0, j1, lo, hi)| {
            box_distance2(p, lo, hi) < limit2
                && (i0..i1).any(|i| {
                    g.points[i * g.nv + j0..i * g.nv + j1]
                        .iter()
                        .any(|q| q.distance_squared(p) < limit2)
                })
        })
    }

    /// Nächster Rasterpunkt: `(u, v, Index, Abstand)`.
    fn nearest_grid_point(&self, p: DVec3) -> (f64, f64, usize, f64) {
        let g = self.grid();
        let (k, d2) = self.grid_best(p, 1, false)[0];
        (g.us[k / g.nv], g.vs[k % g.nv], k, d2.sqrt())
    }

    /// Örtliche Minima des Abstands über dem Raster, die besten `NEWTON_STARTS` als
    /// Parameterpaare, und der beste Rasterpunkt samt Abstandsquadrat (für `extra_starts`).
    fn grid_starts(&self, p: DVec3) -> (Vec<Uv>, Option<(usize, f64)>) {
        let g = self.grid();
        let best = self.grid_best(p, NEWTON_STARTS, true);
        let starts = best
            .iter()
            .map(|&(k, _)| (g.us[k / g.nv], g.vs[k % g.nv]))
            .collect();
        (starts, best.first().copied())
    }

    /// Zusätzliche Startpunkte, wenn das Ergebnis am Rand liegt oder keine Suche konvergiert:
    /// die Ecken des Bereichs im Fenster des besten Rasterpunkts und die Mitten der vier Zellen
    /// um ihn. An Rändern können zwei Minima (etwa Rand- und Eckminimum) in derselben
    /// Rasterzelle liegen, die nur einen Startpunkt hätte.
    fn extra_starts(&self, p: DVec3, (best, d0): (usize, f64)) -> Vec<(f64, f64)> {
        let g = self.grid();
        let window = (d0.sqrt() + g.cell_reach).powi(2);
        let corners = [0, g.nv - 1, (g.nu - 1) * g.nv, g.nu * g.nv - 1];
        let mut starts: Vec<(f64, f64)> = corners
            .into_iter()
            .filter(|&c| g.points[c].distance_squared(p) <= window)
            .map(|k| (g.us[k / g.nv], g.vs[k % g.nv]))
            .collect();
        let (bi, bj) = (best / g.nv, best % g.nv);
        for (di, dj) in [(0, 0), (0, 1), (1, 0), (1, 1)] {
            let (Some(i0), Some(j0)) = ((bi + di).checked_sub(1), (bj + dj).checked_sub(1)) else {
                continue;
            };
            if i0 + 1 < g.nu && j0 + 1 < g.nv {
                starts.push((
                    0.5 * (g.us[i0] + g.us[i0 + 1]),
                    0.5 * (g.vs[j0] + g.vs[j0 + 1]),
                ));
            }
        }
        starts
    }

    /// Liegt `(u, v)` auf dem Rand einer offenen Richtung?
    fn on_open_edge(&self, u: f64, v: f64) -> bool {
        let ((u0, u1), (v0, v1)) = self.surface.domain();
        (!self.periodic_u && (u <= u0 || u >= u1)) || (!self.periodic_v && (v <= v0 || v >= v1))
    }

    /// Nächster Punkt: `(u, v, Abstand)`. `hint` = Startwert (das Ergebnis ist dann der vom
    /// Startwert aus erreichte örtliche Fußpunkt); ohne Startwert (oder wenn die Suche vom
    /// Startwert aus nicht konvergiert) Rastersuche mit den besten drei örtlichen Rasterminima.
    /// `u`, `v` liegen immer im Parameterbereich (geschlossene Richtungen gefaltet, nicht
    /// fortlaufend entfaltet). `None`, wenn keine Suche konvergiert oder `p` nicht endlich ist.
    ///
    /// Bis 1e-5 mm um einen Pol kann das Ergebnis der Pol selbst sein (siehe `on_pole`), der Abstand
    /// ist dann der zum Pol; `signed_distance` ist auch dort genau.
    pub fn closest(&self, p: DVec3, hint: Option<(f64, f64)>) -> Option<(f64, f64, f64)> {
        if !p.is_finite() {
            return None;
        }
        // Ein Ergebnis am Pol kann falsch stationär sein (siehe `pole_starts`): dann global.
        if let Some(r) = self.newton_from_hint(p, hint)
            && self.pole_at(r.1).is_none()
        {
            return Some(r);
        }
        self.global_closest(p).map(|r| self.on_pole(p, r))
    }

    fn newton_from_hint(&self, p: DVec3, hint: Option<(f64, f64)>) -> Option<(f64, f64, f64)> {
        let (u, v) = hint.filter(|(u, v)| u.is_finite() && v.is_finite())?;
        let (u, v) = self.clamp(self.wrap(u, v));
        self.newton(p, u, v)
    }

    /// Globale Suche (`grid_search`), danach Gegenprobe über die Hüllquader der Bézier-Flicken
    /// (`patch_check`): Das Raster kann an steilen Stellen einen deutlich näheren Fußpunkt
    /// übersehen.
    fn global_closest(&self, p: DVec3) -> Option<(f64, f64, f64)> {
        let found = self.grid_search(p).or_else(|| {
            // Auf dünnen Flächen und an Polen finden die Suchen unten auch vom nächsten
            // Rasterpunkt aus zum Fußpunkt.
            let (u, v, _, d) = self.nearest_grid_point(p);
            (self.grid().thin || self.pole_doubt(p, d)).then_some((u, v, d))
        })?;
        let mut r = found;
        if self.wrong_sheet_possible(p, r.2) || self.pole_doubt(p, r.2) {
            r = self.pole_check(p, r);
        }
        // Nur wenn der Abstand in der Größenordnung der Rasterzellen liegt, kann das Raster
        // einen näheren Fußpunkt grob verfehlen: weiter weg ist jede Zelle klein dagegen, und
        // sehr nahe an der Fläche (unter `PATCH_CHECK_MIN` Zellen) müsste sich die Fläche auf
        // kürzestem Abstand zurückfalten (die Suche um den gefundenen Fußpunkt ist dort sicher).
        let reach = self.grid().cell_reach;
        if self.wrong_sheet_possible(p, r.2) {
            Some(self.deep_check(p, r))
        } else if found.2 >= PATCH_CHECK_MIN * reach
            && found.2 < PATCH_CHECK_REACH * reach
            && !self.at_rounding(p, r.2)
        {
            // Es zählt der Abstand der Rastersuche: Ein Pol als Kandidat ist oft näher, aber noch
            // nicht der Fußpunkt.
            Some(self.patch_check(p, r))
        } else {
            Some(r)
        }
    }

    /// Kann ein Fußpunkt im Abstand `d` auf der falschen Seite einer dünnen oder scharf gefalteten
    /// Fläche liegen (siehe [`THIN_CELLS`])?
    fn wrong_sheet_possible(&self, p: DVec3, d: f64) -> bool {
        let g = self.grid();
        g.thin && !self.at_rounding(p, d) && d < PATCH_CHECK_REACH * g.cell_reach
    }

    fn at_rounding(&self, p: DVec3, d: f64) -> bool {
        d <= THIN_ROUNDING * p.abs().max_element().max(self.grid().cell_reach)
    }

    /// Gegenprobe über einen beim ersten Gebrauch aufgebauten Baum aus Hüllquadern: die
    /// Bézier-Flicken und je Flicken `4^PATCH_LEAF_DEPTH` Teilflicken (Blätter, nur Quader und
    /// Parametermitte, keine Kopien zur Laufzeit). Ein Blatt, dessen Quader näher als
    /// `(1 − PATCH_CHECK_GAP) · Abstand` an `p` liegt, kann einen deutlich näheren Fußpunkt
    /// enthalten: Newton aus seiner Mitte. Nie ein schlechteres Ergebnis.
    fn patch_check(&self, p: DVec3, mut best: (f64, f64, f64)) -> (f64, f64, f64) {
        let tree = self.patch_tree();
        let box_dist = |(lo, hi): &(DVec3, DVec3)| box_distance2(p, *lo, *hi).sqrt();
        let limit = |d: f64| d * (1.0 - PATCH_CHECK_GAP);
        let mut newtons = 0usize;
        for node in tree {
            if box_dist(&node.bounds) >= limit(best.2) {
                continue;
            }
            for (b, uv) in &node.leaves {
                if box_dist(b) >= limit(best.2) {
                    continue;
                }
                newtons += 1;
                if newtons > PATCH_CHECK_WORK {
                    return best;
                }
                if let Some(r) = self.newton(p, uv.0, uv.1)
                    && r.2 < best.2
                {
                    best = r;
                }
            }
        }
        best
    }

    /// Wie `patch_check` für dünne und scharf gefaltete Flächen: teilt die Flicken, deren Quader `p`
    /// am nächsten liegt, immer weiter. So trennt die Suche auch Seiten, die enger als jedes Raster
    /// beieinanderliegen, und beginnt Newton erst dicht neben dem Fußpunkt.
    fn deep_check(&self, p: DVec3, mut best: (f64, f64, f64)) -> (f64, f64, f64) {
        let limit = |d: f64| d * (1.0 - DEEP_GAP);
        // Untere Schranke: Abstand zum Quader oder, neben dem Fußpunkt viel schärfer, zur Ebene
        // quer zur Richtung `toward`, hinter der alle Kontrollpunkte liegen.
        let bound = |q: &BezierPatch, toward: DVec3| {
            let (lo, hi) = q.bounds();
            let behind = |c: &DVec3| toward.dot(*c - p);
            let plane = q.control.iter().map(behind).fold(f64::INFINITY, f64::min);
            box_distance2(p, lo, hi).sqrt().max(plane)
        };
        let toward = |b: &(f64, f64, f64)| (self.surface.point(b.0, b.1) - p).normalize_or_zero();
        let mut ahead = toward(&best);
        // Neben dem Fußpunkt gibt es nichts Näheres (nur für echte Fußpunkte, nicht für den Rand).
        let foot = |b: &(f64, f64, f64), ahead: DVec3| {
            let normal = self.normal(b.0, b.1);
            (normal.dot(ahead).abs() > 0.9999).then_some(((b.0, b.1), normal))
        };
        let mut here = foot(&best, ahead);
        let mut open: Vec<(f64, BezierPatch)> = self
            .patch_tree()
            .iter()
            .filter_map(|node| node.patch.as_ref())
            .map(|q| (bound(q, ahead), q.clone()))
            .collect();
        for _ in 0..DEEP_WORK {
            if self.at_rounding(p, best.2) {
                return best;
            }
            // Kleinste Schranke zuerst, bei gleicher der kleinere Flicken.
            let next = (0..open.len()).min_by(|&i, &j| {
                let size =
                    |k: usize| (open[k].1.u.1 - open[k].1.u.0) * (open[k].1.v.1 - open[k].1.v.0);
                (open[i].0.total_cmp(&open[j].0)).then(size(i).total_cmp(&size(j)))
            });
            let Some(k) = next.filter(|&k| open[k].0 < limit(best.2)) else {
                return best;
            };
            let (_, q) = open.swap_remove(k);
            if bound(&q, ahead) >= limit(best.2) {
                continue;
            }
            let (u, v) = (0.5 * (q.u.0 + q.u.1), 0.5 * (q.v.0 + q.v.1));
            let d = self.surface.point(u, v).distance(p);
            if d < limit(best.2) {
                // Am Pol kommt Newton nicht voran: Dann zählt der Punkt selbst.
                best = match self.newton(p, u, v) {
                    Some(r) if r.2 < d => r,
                    _ => (u, v, d),
                };
                ahead = toward(&best);
                here = foot(&best, ahead);
            }
            for part in q.split_longer() {
                let d = bound(&part, ahead);
                let beside = || here.is_some_and(|(at, n)| sheets::flat_at_foot(&part, at, n));
                if d < limit(best.2) && !beside() {
                    open.push((d, part));
                }
            }
        }
        self.patch_check(p, best)
    }

    fn patch_tree(&self) -> &[PatchNode] {
        self.patches
            .get_or_init(|| uncounted(|| self.build_patch_tree()))
    }

    /// Kommt die Fläche dem Quader `(lo, hi)` bis auf `gap` nahe? `false` ist sicher (kein
    /// Hüllquader ihrer geteilten Bézier-Flicken kommt so nahe), `true` heißt nur „vielleicht“.
    /// Ohne Auswertung.
    pub(crate) fn may_meet_box(&self, (lo, hi): (DVec3, DVec3), gap: f64) -> bool {
        let tree = self.patch_tree();
        let apart = |b: &(DVec3, DVec3)| (lo - b.1).max(b.0 - hi).max(DVec3::ZERO).length() > gap;
        tree.is_empty()
            || tree
                .iter()
                .any(|n| !apart(&n.bounds) && n.leaves.iter().any(|(b, _)| !apart(b)))
    }

    /// Baum für `patch_check` (leer, wenn die Zerlegung zu groß wäre; Blätter nur bis
    /// `PATCH_TREE_MAX` Flicken, sonst ist jeder Flicken sein eigenes Blatt).
    fn build_patch_tree(&self) -> Vec<PatchNode> {
        let Ok(patches) = self.surface.bezier_patches() else {
            return Vec::new();
        };
        let depth = if patches.len() <= PATCH_TREE_MAX {
            PATCH_LEAF_DEPTH
        } else {
            0
        };
        patches
            .into_iter()
            .map(|q| {
                let mut level = vec![q.clone()];
                for _ in 0..depth {
                    level = level.iter().flat_map(|x| x.subdivide()).collect();
                }
                let leaves = level
                    .iter()
                    .map(|x| (x.bounds(), (0.5 * (x.u.0 + x.u.1), 0.5 * (x.v.0 + x.v.1))))
                    .collect();
                PatchNode {
                    bounds: q.bounds(),
                    leaves,
                    patch: self.grid().thin.then_some(q),
                }
            })
            .collect()
    }

    fn grid_search(&self, p: DVec3) -> Option<(f64, f64, f64)> {
        let (starts, best) = self.grid_starts(p);
        let run = |starts: Vec<(f64, f64)>| {
            starts
                .into_iter()
                .filter_map(|(u, v)| self.newton(p, u, v))
                .min_by(|a, b| a.2.total_cmp(&b.2))
        };
        let result = run(starts);
        let Some(best) = best else {
            return result;
        };
        // Ein Ergebnis, dem ein Rasterpunkt näher liegt, ist sicher kein globales Minimum (etwa
        // ein örtliches Minimum an einer steilen Ecke, während das wahre in einer Zelle ohne
        // Startpunkt liegt): dann wie am Rand weitersuchen.
        let beaten =
            |r: &(f64, f64, f64)| self.grid_has_closer(p, r.2 * r.2 * (1.0 - VERIFY_RATIO));
        if result.is_some_and(|r| !self.on_open_edge(r.0, r.1) && !beaten(&r)) {
            return result;
        }
        let result = [result, run(self.extra_starts(p, best))]
            .into_iter()
            .flatten()
            .min_by(|a, b| a.2.total_cmp(&b.2));
        // Immer noch nichts oder ein verdächtiger Randpunkt (der Abstieg zeigt dort ins Innere,
        // es ist also kein echtes Randminimum): feineres Raster in den Zellen um den besten
        // Rasterpunkt (steile Ecken: eine Rasterzelle ist dort im Raum groß, und keiner der
        // groben Startpunkte liegt im Einzugsbereich).
        let result = match result {
            Some(r) if !self.on_open_edge(r.0, r.1) || self.edge_minimum_ok(p, r.0, r.1) => Some(r),
            r => [r, run(self.refined_starts(p, best.0))]
                .into_iter()
                .flatten()
                .min_by(|a, b| a.2.total_cmp(&b.2)),
        };
        match result {
            Some(r) if self.pole_at(r.1).is_some() => [Some(r), run(self.pole_starts(p, r.1))]
                .into_iter()
                .flatten()
                .min_by(|a, b| a.2.total_cmp(&b.2)),
            // Keine Suche konvergiert: neben den Polen neu starten (Pole bremsen die Suche).
            None => self
                .poles_v
                .iter()
                .filter_map(|pv| run(self.pole_starts(p, *pv)))
                .min_by(|a, b| a.2.total_cmp(&b.2)),
            r => r,
        }
    }

    /// Ist der Randpunkt `(u, v)` ein echtes Randminimum des Abstands zu `p`? In jeder Richtung,
    /// die am Rand liegt, muss der Abstieg (−Gradient) nach außen zeigen (oder null sein).
    fn edge_minimum_ok(&self, p: DVec3, u: f64, v: f64) -> bool {
        let ((u0, u1), (v0, v1)) = self.surface.domain();
        let d = self.surface.derivs(u, v, 1);
        let r = d[0][0] - p;
        let (gu, gv) = (r.dot(d[1][0]), r.dot(d[0][1]));
        let size = d[0][0].abs().max(p.abs()).max_element();
        let slack = |s: DVec3| s.length() * (ORTHO_TOL * r.length() + ROUND_TOL * size);
        let ok = |x: f64, a: f64, b: f64, g: f64, periodic: bool, s: DVec3| {
            periodic || (x > a && x < b) || (x <= a && g >= -slack(s)) || (x >= b && g <= slack(s))
        };
        ok(u, u0, u1, gu, self.periodic_u, d[1][0]) && ok(v, v0, v1, gv, self.periodic_v, d[0][1])
    }

    /// Die besten `NEWTON_STARTS` Punkte eines feineren Rasters (`REFINE_SAMPLES²`) über den
    /// bis zu vier Rasterzellen um den Rasterpunkt `best`.
    fn refined_starts(&self, p: DVec3, best: usize) -> Vec<(f64, f64)> {
        let g = self.grid();
        let (bi, bj) = (best / g.nv, best % g.nv);
        let (i0, i1) = (bi.saturating_sub(1), (bi + 1).min(g.nu - 1));
        let (j0, j1) = (bj.saturating_sub(1), (bj + 1).min(g.nv - 1));
        let (u0, u1, v0, v1) = (g.us[i0], g.us[i1], g.vs[j0], g.vs[j1]);
        let n = REFINE_SAMPLES;
        let mut samples: Vec<(f64, f64, f64)> = Vec::with_capacity((n + 1) * (n + 1));
        for i in 0..=n {
            for j in 0..=n {
                let u = u0 + (u1 - u0) * i as f64 / n as f64;
                let v = v0 + (v1 - v0) * j as f64 / n as f64;
                samples.push((u, v, self.surface.point(u, v).distance_squared(p)));
            }
        }
        samples.sort_by(|a, b| a.2.total_cmp(&b.2));
        samples
            .into_iter()
            .take(NEWTON_STARTS)
            .map(|(u, v, _)| (u, v))
            .collect()
    }

    /// Pol, an dem `v` liegt (`v` gleich einem Polwert).
    fn pole_at(&self, v: f64) -> Option<f64> {
        self.poles_v.iter().copied().find(|pv| *pv == v)
    }

    /// Startpunkte neben einem Pol: Am Pol ist `S_u = 0`, die Suche hält dort jede u-Richtung
    /// für stationär und bleibt am Pol hängen, obwohl der nächste Punkt auf dem Meridian zu `p`
    /// knapp daneben liegt. Gestartet wird deshalb ein Stück neben dem Pol auf
    /// `POLE_MERIDIANS` Meridianen (der zu `p` zeigende zuerst).
    fn pole_starts(&self, p: DVec3, pv: f64) -> Vec<(f64, f64)> {
        let ((u0, u1), (v0, v1)) = self.surface.domain();
        let inward = if pv <= v0 { 1.0 } else { -1.0 };
        let v = pv + inward * POLE_START_FRACTION * (v1 - v0);
        let pole = self.surface.point(u0, pv);
        let us: Vec<f64> = (0..POLE_MERIDIANS)
            .map(|k| u0 + (u1 - u0) * (k as f64 + 0.5) / POLE_MERIDIANS as f64)
            .collect();
        let toward = |u: f64| {
            let d = self.surface.point(u, v) - pole;
            d.dot(p - pole) / d.length().max(f64::MIN_POSITIVE)
        };
        let mut starts: Vec<(f64, f64)> = us.iter().map(|&u| (u, v)).collect();
        // der beste Meridian zuerst (gleich gute Ergebnisse: der erste gewinnt)
        starts.sort_by(|a, b| toward(b.0).total_cmp(&toward(a.0)));
        starts
    }

    /// Wie `closest`, aber ein Startwert-Ergebnis wird nur genommen, wenn kein Rasterpunkt
    /// näher liegt (sonst globale Suche): der Startwert beschleunigt, ändert aber das Ergebnis
    /// nicht gegenüber der Suche ohne Startwert (bis auf Minima, die tiefer als der
    /// Rasterabstand zwischen zwei Rasterpunkten liegen).
    fn closest_verified(&self, p: DVec3, hint: Option<(f64, f64)>) -> Option<(f64, f64, f64)> {
        if !p.is_finite() {
            return None;
        }
        if let Some(r) = self.newton_from_hint(p, hint)
            && self.pole_at(r.1).is_none()
            && !self.grid_has_closer(p, r.2 * r.2 * (1.0 - VERIFY_RATIO))
            && !self.wrong_sheet_possible(p, r.2)
        {
            return Some(r);
        }
        self.global_closest(p)
    }

    /// `(u, v)` des nächsten Punkts (im Parameterbereich, gefaltet). Konvergiert die Suche nicht
    /// (oder ist `p` nicht endlich), der nächste Rasterpunkt – ein echter Flächenpunkt, aber nicht
    /// unbedingt der nächste; wer das unterscheiden muss, nimmt `closest` (liefert dann `None`).
    pub fn project(&self, p: DVec3) -> (f64, f64) {
        self.project_near_opt(p, None)
    }

    /// Wie `project`, mit Startwert. Das Ergebnis ist im Parameterbereich gefaltet (nicht
    /// fortlaufend zum Startwert entfaltet); das Entfalten an der Naht ist Sache des Aufrufers.
    pub fn project_near(&self, p: DVec3, hint: (f64, f64)) -> (f64, f64) {
        self.project_near_opt(p, Some(hint))
    }

    fn project_near_opt(&self, p: DVec3, hint: Option<(f64, f64)>) -> (f64, f64) {
        match self.closest(p, hint) {
            Some((u, v, _)) => (u, v),
            None if p.is_finite() => {
                let (u, v, ..) = self.nearest_grid_point(p);
                (u, v)
            }
            None => {
                let g = self.grid();
                (g.us[0], g.vs[0])
            }
        }
    }

    /// Vorzeichenbehafteter Abstand: Abstand zum nächsten Punkt `S`, Vorzeichen aus
    /// `(p − S) · n` (bei `n = 0` positiv). Konvergiert die Suche nicht, gilt der nächste
    /// Rasterpunkt mit dessen Normale. Nie NaN: nicht endliche Punkte ergeben `f64::MAX`.
    pub fn signed_distance(&self, p: DVec3) -> f64 {
        self.signed_distance_hinted(p, None).0
    }

    /// Wie `signed_distance`, mit Startwert für die Fußpunktsuche (geprüft wie in
    /// `closest_verified`); liefert auch den gefundenen Fußpunkt als Startwert für den nächsten
    /// Aufruf.
    pub fn signed_distance_hinted(
        &self,
        p: DVec3,
        hint: Option<(f64, f64)>,
    ) -> (f64, Option<(f64, f64)>) {
        if !p.is_finite() {
            return (FAR_AWAY, None);
        }
        let (q, n, d, foot) = match self.closest_verified(p, hint) {
            Some((u, v, d)) => (self.surface.point(u, v), self.normal(u, v), d, (u, v)),
            None => {
                let (u, v, k, d) = self.nearest_grid_point(p);
                let g = self.grid();
                (g.points[k], g.normals[k], d, (u, v))
            }
        };
        if !d.is_finite() {
            return (FAR_AWAY, None);
        }
        (if (p - q).dot(n) < 0.0 { -d } else { d }, Some(foot))
    }

    fn clamp(&self, (u, v): (f64, f64)) -> (f64, f64) {
        let ((u0, u1), (v0, v1)) = self.surface.domain();
        (u.clamp(u0, u1), v.clamp(v0, v1))
    }

    /// Gedämpfte, projizierte Newton-Suche nach dem nächsten Punkt von `(u, v)` aus.
    ///
    /// Offene Richtungen sind auf den Bereich begrenzt, geschlossene laufen um. Welche
    /// Randbedingung aktiv ist, entscheidet der Gradient (nicht der Newton-Schritt): Eine
    /// Richtung am Rand ist fest, wenn der Abstieg (−Gradient) nach außen zeigt; für die freien
    /// Richtungen wird das verkleinerte System gelöst und geprüft, ob deren Schritt nun selbst
    /// über einen Rand führt (dann auch fest). `Some((u, v, Abstand))` bei Konvergenz: Schritt
    /// kleiner als `STEP_RATIO` · Bereich (mindestens die Parameterauflösung), oder kein Abstieg mehr möglich **und** der Gradient in
    /// den freien Richtungen ist null (bis auf `ORTHO_TOL`/`ROUND_TOL`). Sonst `None`.
    fn newton(&self, p: DVec3, mut u: f64, mut v: f64) -> Option<(f64, f64, f64)> {
        let ((u0, u1), (v0, v1)) = self.surface.domain();
        let (ru, rv) = (u1 - u0, v1 - v0);
        let (pu, pv) = (self.periodic_u, self.periodic_v);
        // Kleinster darstellbarer Parameterschritt je Richtung (absolut).
        let resolution =
            |a: f64, b: f64| PARAM_RESOLUTION_ULPS * f64::EPSILON * a.abs().max(b.abs());
        let (res_u, res_v) = (resolution(u0, u1), resolution(v0, v1));
        let dist2 = |u: f64, v: f64| self.surface.point(u, v).distance_squared(p);
        let mut f = dist2(u, v);
        for _ in 0..NEWTON_STEPS {
            let d = self.surface.derivs(u, v, 2);
            let r = d[0][0] - p;
            let (su, sv) = (d[1][0], d[0][1]);
            let (suu, suv, svv) = (d[2][0], d[1][1], d[0][2]);
            let g = [r.dot(su), r.dot(sv)];
            if !g[0].is_finite() || !g[1].is_finite() {
                return None;
            }
            // Volle Hesse-Matrix und Gauß-Newton-Näherung (positiv semidefinit), beide mit
            // Regularisierung; welche gilt, entscheidet der freie Block (siehe `solve`).
            let regularize = |mut m: [[f64; 2]; 2]| {
                let reg =
                    (HESSIAN_REGULARIZATION * (m[0][0].abs() + m[1][1].abs())).max(HESSIAN_FLOOR);
                m[0][0] += reg;
                m[1][1] += reg;
                m
            };
            let gn = regularize([[su.dot(su), su.dot(sv)], [su.dot(sv), sv.dot(sv)]]);
            let full = regularize([
                [su.dot(su) + r.dot(suu), su.dot(sv) + r.dot(suv)],
                [su.dot(sv) + r.dot(suv), sv.dot(sv) + r.dot(svv)],
            ]);
            // Aktive Randbedingungen aus dem Gradienten.
            let at_bound_out = |x: f64, gx: f64, a: f64, b: f64, periodic: bool| {
                !periodic && ((x <= a && gx > 0.0) || (x >= b && gx < 0.0))
            };
            let mut fix = [
                at_bound_out(u, g[0], u0, u1, pu),
                at_bound_out(v, g[1], v0, v1, pv),
            ];
            // Newton im freien Block; ist er nicht positiv definit, Gauß-Newton (sonst führte
            // eine konkave feste Richtung dazu, die Krümmung der freien zu verlieren).
            let solve = |fix: [bool; 2]| -> [f64; 2] {
                match fix {
                    [true, true] => [0.0, 0.0],
                    [true, false] => {
                        let h = if full[1][1] > 0.0 {
                            full[1][1]
                        } else {
                            gn[1][1]
                        };
                        [0.0, -g[1] / h]
                    }
                    [false, true] => {
                        let h = if full[0][0] > 0.0 {
                            full[0][0]
                        } else {
                            gn[0][0]
                        };
                        [-g[0] / h, 0.0]
                    }
                    [false, false] => {
                        let det_full = full[0][0] * full[1][1] - full[0][1] * full[1][0];
                        let h = if full[0][0] > 0.0 && det_full > 0.0 {
                            full
                        } else {
                            gn
                        };
                        let det = h[0][0] * h[1][1] - h[0][1] * h[1][0];
                        [
                            -(h[1][1] * g[0] - h[0][1] * g[1]) / det,
                            -(h[0][0] * g[1] - h[1][0] * g[0]) / det,
                        ]
                    }
                }
            };
            let mut step = solve(fix);
            // Führt der Schritt einer freien Richtung am Rand nach außen, wird sie auch fest.
            let outward = |x: f64, dx: f64, a: f64, b: f64, periodic: bool| {
                !periodic && ((x <= a && dx < 0.0) || (x >= b && dx > 0.0))
            };
            let more = [
                !fix[0] && outward(u, step[0], u0, u1, pu),
                !fix[1] && outward(v, step[1], v0, v1, pv),
            ];
            if more[0] || more[1] {
                fix = [fix[0] || more[0], fix[1] || more[1]];
                step = solve(fix);
            }
            // Stationär in den freien Richtungen?
            let size = d[0][0].abs().max(p.abs()).max_element();
            let rl = r.length();
            // Rest durch die Parameterauflösung: `|S_i| · res_i` Abstand ist nicht zu unterbieten.
            let flat = |gi: f64, si: DVec3, res: f64| {
                let l = si.length();
                gi.abs() <= l * (ORTHO_TOL * rl + ROUND_TOL * size + l * res)
            };
            let stationary = (fix[0] || flat(g[0], su, res_u)) && (fix[1] || flat(g[1], sv, res_v));
            if !step[0].is_finite() || !step[1].is_finite() {
                return None;
            }
            let Some((nu, nv, fnew)) = self.line_search(u, v, step, f, &dist2).or_else(|| {
                // Newton-Richtung ohne Abstieg: Gradientenschritt (skaliert mit der
                // Diagonale) in den freien Richtungen versuchen.
                let gs = [
                    if fix[0] { 0.0 } else { -g[0] / gn[0][0] },
                    if fix[1] { 0.0 } else { -g[1] / gn[1][1] },
                ];
                self.line_search(u, v, gs, f, &dist2)
            }) else {
                // Kein Abstieg mehr möglich: nur bei verschwindendem Gradienten ein Minimum.
                return stationary.then(|| (u, v, f.sqrt()));
            };
            let step_u = periodic_delta(nu - u, ru, pu).abs();
            let step_v = periodic_delta(nv - v, rv, pv).abs();
            (u, v, f) = (nu, nv, fnew);
            if step_u < (STEP_RATIO * ru).max(res_u) && step_v < (STEP_RATIO * rv).max(res_v) {
                return Some((u, v, f.sqrt()));
            }
        }
        None
    }

    /// Rückwärts-Halbierung entlang `step` (begrenzt auf `MAX_STEP_FRACTION` des Bereichs je
    /// Richtung, projiziert auf den Bereich), bis der Abstand echt sinkt.
    fn line_search(
        &self,
        u: f64,
        v: f64,
        step: [f64; 2],
        f: f64,
        dist2: &impl Fn(f64, f64) -> f64,
    ) -> Option<(f64, f64, f64)> {
        let ((u0, u1), (v0, v1)) = self.surface.domain();
        let scale = 1.0_f64
            .min(MAX_STEP_FRACTION * (u1 - u0) / step[0].abs().max(f64::MIN_POSITIVE))
            .min(MAX_STEP_FRACTION * (v1 - v0) / step[1].abs().max(f64::MIN_POSITIVE));
        let (du, dv) = (step[0] * scale, step[1] * scale);
        if du == 0.0 && dv == 0.0 {
            return None;
        }
        let mut t = 1.0;
        for _ in 0..MAX_HALVINGS {
            let (nu, nv) = self.clamp(self.wrap(u + du * t, v + dv * t));
            let fnew = dist2(nu, nv);
            if fnew < f {
                return Some((nu, nv, fnew));
            }
            t *= 0.5;
        }
        None
    }
}

/// Kürzeste Differenz über die Naht hinweg (in geschlossenen Richtungen).
fn periodic_delta(d: f64, period: f64, periodic: bool) -> f64 {
    if periodic {
        d - period * (d / period).round()
    } else {
        d
    }
}
