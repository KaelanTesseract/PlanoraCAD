//! Kosmetische Gewinde in der Ansicht (TP 11): je Gewinde eine dünne Schraubenlinie auf seiner
//! Wand, mit Tiefenprüfung wie die übrigen Linien. Der Körper behält die glatte Wand.
//!
//! [`planora_feature::cosmetic_thread_walls`] rechnet bei jedem Aufruf neu (es bohrt nach). Darum
//! hält [`ThreadCache`] die Gewinde samt Linienzug je Ergebnisstand des Dokuments (Änderungszähler
//! der Körper und Ergebnisstand jedes Features, wie [`crate::finished_cache`] je Tab); ein Bild
//! ohne Änderung, auch eines, in dem sich nur die Kamera bewegt, rechnet nichts neu. Ob ein
//! Körper gerade gezeigt wird (Auge, Ordner, Isolierung) und der Schalter „Kosmetische Gewinde“
//! der „Objektsichtbarkeit“ gelten je Bild und stehen nicht im Schlüssel.

use crate::sketch_view::{stroke_rgba, view_usable};
use crate::state::AppState;
use crate::theme;
use planora_feature::{
    CosmeticThread, Document, FeatureId, FeatureStatus, WallTrim, cosmetic_thread_walls,
};
use planora_math::{DMat3, DVec3};
use planora_render::{StrokeVertex, StrokeView, push_stroke};
use std::cell::{Cell, RefCell};
use std::f64::consts::TAU;
use std::sync::Arc;

/// Stützpunkte je Gang.
pub const POINTS_PER_TURN: usize = 24;
/// Abstand der Linie von der Wand in mm, vom Körper weg (im Loch zur Achse hin, außen von ihr
/// weg); so besteht sie die Tiefenprüfung gegen die Wand.
pub const WALL_INSET: f64 = 0.02;
/// So genau (mm) endet eine Linie am Rand ihrer Wand.
const TRIM_ACCURACY: f64 = 1e-3;
/// Weniger Punkte je Gang zeichnet auch ein gekürzter Linienzug nicht; er bekommt dann weniger
/// Gänge.
pub const MIN_POINTS_PER_TURN: usize = 8;
/// Höchstens so viele Schritte hat ein Linienzug: alle, die das Dokument hat. Eine einzelne lange
/// Gewindestange wird so nicht gröber, solange die übrigen Gewinde Platz lassen.
pub const MAX_LINE_STEPS: usize = MAX_TOTAL_STEPS;
/// Höchstens so viele Schritte haben alle Gewinde eines Dokuments zusammen (je Linie bleibt
/// mindestens einer): Jeder Schritt wird in jedem Bild gezeichnet.
pub const MAX_TOTAL_STEPS: usize = 100_000;
/// Strichstärke in logischen Punkten: dünner als eine Körperkante.
const THREAD_WIDTH: f32 = 1.0;

/// Linienzug eines Gewindes in Weltkoordinaten: [`POINTS_PER_TURN`] Punkte je Gang, der erste bei
/// `start`, der letzte genau bei `end`, [`WALL_INSET`] (am fertigen Körper) vor der Wand. Ein
/// Rechtsgewinde dreht mit wachsender Tiefe positiv um `dir` (Rechte-Hand-Regel), ein Linksgewinde
/// andersherum.
/// Der Winkel hängt nur von der Tiefe ab (null bei Tiefe 0 an einer festen Querrichtung zu `dir`),
/// nicht von `start`: Ändert sich die Länge, bleibt die Linie, wo sie war, solange sie ihre echte
/// Steigung zeigt. Bei `half_angle > 0` nimmt der Radius mit der Tiefe ab.
///
/// Mehr als [`MAX_LINE_STEPS`] Schritte gibt es nicht: Dann werden erst die Schritte gröber (bis
/// [`MIN_POINTS_PER_TURN`] je Gang), danach steht ein gezeichneter Gang für mehrere. In diesem
/// Bereich hängt die gezeichnete Steigung von der Länge ab, und die Linie wandert mit ihr.
pub fn thread_polyline(t: &CosmeticThread) -> Vec<DVec3> {
    polyline(t, MAX_LINE_STEPS)
}

/// Schritte des ungekürzten Linienzugs; 0 ohne zeichenbares Gewinde.
fn wanted_steps(t: &CosmeticThread) -> f64 {
    let length = t.end - t.start;
    if !(length > 0.0 && t.pitch > 0.0 && t.pitch.is_finite() && length.is_finite()) {
        return 0.0;
    }
    // Rundungsfehler von `length / step` (10 / 1,5 · 24 = 160,000…03) sollen keinen Punkt kosten.
    (length / (t.pitch / POINTS_PER_TURN as f64) - 1e-9)
        .ceil()
        .max(1.0)
}

fn polyline(t: &CosmeticThread, max_steps: usize) -> Vec<DVec3> {
    let Some(helix) = Helix::new(t, max_steps) else {
        return Vec::new();
    };
    (0..=helix.steps)
        .map(|k| helix.point(helix.depth(k), true))
        .collect()
}

/// Die Stücke der Linie, die auf der Wand liegen (`trim`); ohne `trim` die ganze. Ihre Enden sitzen
/// auf [`TRIM_ACCURACY`] genau am Rand.
fn trimmed(t: &CosmeticThread, max_steps: usize, trim: Option<&WallTrim>) -> Vec<Vec<DVec3>> {
    let (Some(trim), Some(helix)) = (trim, Helix::new(t, max_steps)) else {
        return vec![polyline(t, max_steps)];
    };
    let on_wall = |depth: f64| trim.contains(helix.point(depth, false));
    // Der Übergang zwischen `inside` und `outside`, noch auf der Wand.
    let border = |mut inside: f64, mut outside: f64| {
        while (inside - outside).abs() * helix.per_depth > TRIM_ACCURACY {
            let middle = (inside + outside) / 2.0;
            if on_wall(middle) {
                inside = middle;
            } else {
                outside = middle;
            }
        }
        helix.point(inside, true)
    };
    let mut pieces = Vec::new();
    let mut piece: Vec<DVec3> = Vec::new();
    let mut last: Option<(f64, bool)> = None;
    for k in 0..=helix.steps {
        let depth = helix.depth(k);
        let on = on_wall(depth);
        match last {
            Some((before, false)) if on => piece.push(border(depth, before)),
            Some((before, true)) if !on => {
                piece.push(border(before, depth));
                pieces.push(std::mem::take(&mut piece));
            }
            _ => {}
        }
        if on {
            piece.push(helix.point(depth, true));
        }
        last = Some((depth, on));
    }
    pieces.push(piece);
    pieces.retain(|p| p.len() > 1);
    pieces
}

/// Die Schraubenlinie eines Gewindes in höchstens `max_steps` Schritten.
struct Helix<'a> {
    t: &'a CosmeticThread,
    steps: usize,
    step: f64,
    pitch: f64,
    u: DVec3,
    v: DVec3,
    dir: DVec3,
    normals: DMat3,
    /// Bogenlänge je mm Tiefe.
    per_depth: f64,
}

impl<'a> Helix<'a> {
    fn new(t: &'a CosmeticThread, max_steps: usize) -> Option<Helix<'a>> {
        let wanted = wanted_steps(t);
        if wanted == 0.0 {
            return None;
        }
        let length = t.end - t.start;
        let (steps, step, pitch) = if wanted <= max_steps as f64 {
            (wanted as usize, t.pitch / POINTS_PER_TURN as f64, t.pitch)
        } else {
            let turns_drawable = max_steps as f64 / MIN_POINTS_PER_TURN as f64;
            let pitch = t.pitch.max(length / turns_drawable);
            (max_steps, length / max_steps as f64, pitch)
        };
        // Querrichtungen: die Weltachse, die am wenigsten mit `dir` fluchtet, ergibt die Bezugsrichtung.
        let dir = t.dir.normalize();
        let least = [DVec3::X, DVec3::Y, DVec3::Z]
            .into_iter()
            .min_by(|a, b| a.dot(dir).abs().total_cmp(&b.dot(dir).abs()))
            .unwrap_or(DVec3::X);
        let u = (least - dir * least.dot(dir)).normalize();
        let v = dir.cross(u);
        // Der Abstand zur Wand gilt am fertigen Körper: Die Abbildung seit dem Gewinde staucht oder
        // streckt ihn wie die Wand, also je Querrichtung vorher ausgleichen.
        let normals = DMat3::from_mat4(t.placed).inverse().transpose();
        Some(Helix {
            t,
            steps,
            step,
            pitch,
            u,
            v,
            dir,
            normals,
            per_depth: (TAU * t.radius / pitch).hypot(1.0),
        })
    }

    fn depth(&self, k: usize) -> f64 {
        if k == self.steps {
            self.t.end
        } else {
            self.t.start + k as f64 * self.step
        }
    }

    /// Der Punkt bei `depth`: auf der Wand oder, mit `inset`, dicht davor wie die gezeichnete Linie.
    fn point(&self, depth: f64, inset: bool) -> DVec3 {
        let t = self.t;
        let sign = if t.right_handed { 1.0 } else { -1.0 };
        let slope = t.half_angle.to_radians().tan();
        let side = if t.internal { -WALL_INSET } else { WALL_INSET };
        let angle = sign * TAU * depth / self.pitch;
        let out = self.u * angle.cos() + self.v * angle.sin();
        let inset = if inset {
            side * (self.normals * out).length()
        } else {
            0.0
        };
        let radius = (t.radius - (depth - t.start) * slope + inset).max(0.0);
        let at = t.origin + self.dir * depth + out * radius;
        t.placed.transform_point3(at)
    }
}

/// Die Linienzüge von `threads` in ihrer Reihenfolge. Brauchen sie zusammen mehr als
/// [`MAX_TOTAL_STEPS`] Schritte, werden alle im selben Verhältnis gröber.
pub fn thread_polylines(threads: &[CosmeticThread]) -> Vec<Vec<DVec3>> {
    let steps = shared_steps(threads);
    let lines = threads.iter().zip(steps);
    lines.map(|(t, n)| polyline(t, n)).collect()
}

/// Wie viele Schritte jede Linie bekommt, wenn sich alle [`MAX_TOTAL_STEPS`] teilen.
fn shared_steps(threads: &[CosmeticThread]) -> Vec<usize> {
    let wanted = |t| wanted_steps(t).min(MAX_LINE_STEPS as f64);
    let total: f64 = threads.iter().map(wanted).sum();
    let share = (MAX_TOTAL_STEPS as f64 / total).min(1.0);
    let steps = |t| ((wanted(t) * share) as usize).max(1);
    threads.iter().map(steps).collect()
}

/// Ein Gewinde mit einem fertigen Linienzug. Unterbricht etwas die Wand, gibt es je Stück einen.
#[derive(Clone, Debug)]
pub struct ThreadLine {
    pub thread: CosmeticThread,
    pub points: Vec<DVec3>,
}

/// Alle Gewinde von `doc` mit ihren Linien. Ansicht und Vorschau der Bohrung nehmen denselben Weg:
/// Die Grenze [`MAX_TOTAL_STEPS`] teilen sich immer alle Gewinde des Dokuments, damit nach dem
/// Übernehmen nichts springt.
pub fn thread_lines(doc: &Document) -> Vec<ThreadLine> {
    let walls = cosmetic_thread_walls(doc);
    let threads: Vec<CosmeticThread> = walls.iter().map(|w| w.thread).collect();
    let steps = shared_steps(&threads);
    walls
        .iter()
        .zip(steps)
        .flat_map(|(w, steps)| {
            let thread = w.thread;
            let pieces = trimmed(&thread, steps, w.trim(doc).as_ref());
            let line = move |points| ThreadLine { thread, points };
            pieces.into_iter().map(line)
        })
        .collect()
}

/// Wozu ein Eintrag gilt: Stand der Körper des Dokuments.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Key {
    model_edits: u64,
    /// Je Feature Ergebnisstand und ob es fehlerfrei ist: Nur solche Bohrungen haben ein Gewinde.
    results: Vec<(FeatureId, u64, bool)>,
}

impl Key {
    fn of(doc: &Document) -> Key {
        Key {
            model_edits: doc.model_edit_count(),
            results: doc
                .features()
                .iter()
                .map(|f| {
                    let ok = f.status == FeatureStatus::Ok;
                    (f.id, doc.result_version(f.id), ok)
                })
                .collect(),
        }
    }
}

/// Linien und der Stand, zu dem sie gelten.
pub(crate) type ThreadEntry = (Key, Arc<Vec<ThreadLine>>);

/// Zwischenspeicher der Gewinde; liegt im [`AppState`], nicht im Dokument (je Tab).
#[derive(Debug, Default)]
pub struct ThreadCache {
    entry: RefCell<Option<ThreadEntry>>,
    computed: Cell<usize>,
}

impl ThreadCache {
    /// Die Gewinde von `doc`, aus dem Speicher, wenn sich der Stand nicht geändert hat.
    pub fn get(&self, doc: &Document) -> Arc<Vec<ThreadLine>> {
        let key = Key::of(doc);
        if let Some((k, data)) = &*self.entry.borrow()
            && *k == key
        {
            return Arc::clone(data);
        }
        let data = Arc::new(thread_lines(doc));
        self.computed.set(self.computed.get() + 1);
        *self.entry.borrow_mut() = Some((key, Arc::clone(&data)));
        data
    }

    /// Der Eintrag zu `doc`, gerechnet, wenn er fehlt.
    pub(crate) fn computed_entry(&self, doc: &Document) -> ThreadEntry {
        (Key::of(doc), self.get(doc))
    }

    /// Nimmt einen Eintrag, den ein anderer Thread zum selben Stand gerechnet hat; ein fremder
    /// Stand schadet nicht, [`ThreadCache::get`] vergleicht ihn.
    pub(crate) fn adopt(&self, entry: ThreadEntry) {
        *self.entry.borrow_mut() = Some(entry);
    }

    /// Wie oft bisher tatsächlich gerechnet wurde (für Tests).
    pub fn computations(&self) -> usize {
        self.computed.get()
    }
}

/// Die Linien der sichtbaren Gewinde in der Farbe des Themas. Ohne Schalter oder ohne gezeigten
/// Körper kommt nichts.
pub fn thread_strokes(state: &AppState, view: &StrokeView, out: &mut Vec<StrokeVertex>) {
    if !state.object_visibility.cosmetic_threads || !view_usable(view) {
        return;
    }
    let color = stroke_rgba(theme::sketch_colors(state.dark).thread);
    // Die Vorschau von Bohrung, Gewinde, Anordnung und Spiegeln bringt alle Gewinde mit, die danach gelten. Andere
    // Vorschauen bringen keine; dort bleiben die Linien des Dokuments stehen.
    let preview = state.extrude_preview.as_ref().and_then(|p| p.threads());
    let cached = preview
        .is_none()
        .then(|| state.thread_cache.get(&state.document));
    let lines = match (preview, &cached) {
        (Some(p), _) => &p.lines[..],
        (None, Some(lines)) => &lines[..],
        (None, None) => &[],
    };
    // Die Körper des gerechneten Schritts kennt das Dokument noch nicht (oder nur ihr altes
    // Ergebnis).
    let own = |l: &ThreadLine| preview.is_some_and(|p| p.feature == l.thread.body.feature);
    for line in lines
        .iter()
        .filter(|l| own(l) || state.body_ref_shown(l.thread.body))
    {
        let mut push = |points: &[DVec3]| {
            let width = THREAD_WIDTH * view.pixels_per_point;
            push_stroke(out, view, points, width, color, None);
        };
        // „Verschieben/Kopieren“, „Ausrichten“ und „Maßstab“ zeichnen ihre Körper während der
        // Vorschau nur mit einer Matrix; die Linien gehen mit.
        let placed = state.move_preview.as_ref();
        let placed = placed.filter(|p| p.bodies.contains(&line.thread.body));
        if placed.is_none_or(|p| p.keep_original) {
            push(&line.points);
        }
        if let Some(p) = placed {
            let moved = |q: &DVec3| p.matrix.transform_point3(*q);
            push(&line.points.iter().map(moved).collect::<Vec<_>>());
        }
    }
}
