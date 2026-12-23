//! Kosmetische Gewinde in der Ansicht (TP 11): je Gewindebohrung eine dünne Schraubenlinie auf der
//! Bohrungswand, mit Tiefenprüfung wie die übrigen Linien. Der Körper behält die glatte Wand.
//!
//! [`planora_feature::cosmetic_threads`] rechnet bei jedem Aufruf neu (es bohrt nach). Darum
//! hält [`ThreadCache`] die Gewinde samt Linienzug je Ergebnisstand des Dokuments (Änderungszähler
//! der Körper und Ergebnisstand jedes Features, wie [`crate::finished_cache`] je Tab); ein Bild
//! ohne Änderung, auch eines, in dem sich nur die Kamera bewegt, rechnet nichts neu. Ob ein
//! Körper gerade gezeigt wird (Auge, Ordner, Isolierung) und der Schalter „Kosmetische Gewinde“
//! der „Objektsichtbarkeit“ gelten je Bild und stehen nicht im Schlüssel.

use crate::sketch_view::{stroke_rgba, view_usable};
use crate::state::AppState;
use crate::theme;
use planora_feature::{CosmeticThread, Document, FeatureId, cosmetic_threads};
use planora_math::DVec3;
use planora_render::{StrokeVertex, StrokeView, push_stroke};
use std::cell::{Cell, RefCell};
use std::f64::consts::TAU;
use std::sync::Arc;

/// Stützpunkte je Gang.
pub const POINTS_PER_TURN: usize = 24;
/// Abstand der Linie von der Wand zur Achse hin in mm; so liegt sie im Hohlraum und besteht die
/// Tiefenprüfung gegen die Wand.
pub const WALL_INSET: f64 = 0.02;
/// Strichstärke in logischen Punkten: dünner als eine Körperkante.
const THREAD_WIDTH: f32 = 1.0;

/// Linienzug eines Gewindes in Weltkoordinaten: [`POINTS_PER_TURN`] Punkte je Gang, der erste bei
/// `start`, der letzte genau bei `end`, 0,02 mm innerhalb der Wand zur Achse hin. Ein Rechtsgewinde
/// dreht mit wachsender Tiefe positiv um `dir` (Rechte-Hand-Regel), ein Linksgewinde andersherum.
/// Der Winkel hängt nur von der Tiefe ab (null bei Tiefe 0 an einer festen Querrichtung zu `dir`),
/// nicht von `start`: Ändert sich die Länge, bleibt die Linie, wo sie war. Bei `half_angle > 0`
/// nimmt der Radius mit der Tiefe ab.
pub fn thread_polyline(t: &CosmeticThread) -> Vec<DVec3> {
    let length = t.end - t.start;
    if !(length > 0.0 && t.pitch > 0.0 && t.pitch.is_finite() && length.is_finite()) {
        return Vec::new();
    }
    // Querrichtungen: die Weltachse, die am wenigsten mit `dir` fluchtet, ergibt die Bezugsrichtung.
    let dir = t.dir.normalize();
    let least = [DVec3::X, DVec3::Y, DVec3::Z]
        .into_iter()
        .min_by(|a, b| a.dot(dir).abs().total_cmp(&b.dot(dir).abs()))
        .unwrap_or(DVec3::X);
    let u = (least - dir * least.dot(dir)).normalize();
    let v = dir.cross(u);
    let sign = if t.right_handed { 1.0 } else { -1.0 };
    let slope = t.half_angle.to_radians().tan();
    let step = t.pitch / POINTS_PER_TURN as f64;
    // Rundungsfehler von `length / step` (10 / 1,5 · 24 = 160,000…03) sollen keinen Punkt kosten.
    let steps = (length / step - 1e-9).ceil().max(1.0) as usize;
    (0..=steps)
        .map(|k| {
            let depth = if k == steps {
                t.end
            } else {
                t.start + k as f64 * step
            };
            let angle = sign * TAU * depth / t.pitch;
            let radius = (t.radius - (depth - t.start) * slope - WALL_INSET).max(0.0);
            t.origin + dir * depth + (u * angle.cos() + v * angle.sin()) * radius
        })
        .collect()
}

/// Ein Gewinde mit fertigem Linienzug.
#[derive(Debug)]
pub struct ThreadLine {
    pub thread: CosmeticThread,
    pub points: Vec<DVec3>,
}

/// Wozu ein Eintrag gilt: Stand der Körper des Dokuments.
#[derive(Debug, PartialEq, Eq)]
struct Key {
    model_edits: u64,
    results: Vec<(FeatureId, u64)>,
}

impl Key {
    fn of(doc: &Document) -> Key {
        Key {
            model_edits: doc.model_edit_count(),
            results: doc
                .features()
                .iter()
                .map(|f| (f.id, doc.result_version(f.id)))
                .collect(),
        }
    }
}

/// Zwischenspeicher der Gewinde; liegt im [`AppState`], nicht im Dokument (je Tab).
#[derive(Debug, Default)]
pub struct ThreadCache {
    entry: RefCell<Option<(Key, Arc<Vec<ThreadLine>>)>>,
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
        let lines: Vec<ThreadLine> = cosmetic_threads(doc)
            .into_iter()
            .map(|thread| ThreadLine {
                points: thread_polyline(&thread),
                thread,
            })
            .collect();
        let data = Arc::new(lines);
        self.computed.set(self.computed.get() + 1);
        *self.entry.borrow_mut() = Some((key, Arc::clone(&data)));
        data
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
    let lines = state.thread_cache.get(&state.document);
    let color = stroke_rgba(theme::sketch_colors(state.dark).thread);
    // Körper, die die Vorschau der Bohrung ersetzt, tragen deren Gewinde. Andere Vorschauen
    // bringen keine mit; dort bleiben die Linien stehen.
    let preview = state.extrude_preview.as_ref();
    let preview = preview.and_then(|p| Some((p, p.threads()?)));
    let kept = lines.iter().filter(|l| {
        state.body_ref_shown(l.thread.body) && !preview.is_some_and(|(p, _)| p.hides(l.thread.body))
    });
    let previewed = preview.map_or(&[][..], |(_, lines)| lines);
    for points in kept.map(|l| &l.points).chain(previewed) {
        push_stroke(
            out,
            view,
            points,
            THREAD_WIDTH * view.pixels_per_point,
            color,
            None,
        );
    }
}
