//! Gleichmäßiges Raster je Arbeitsbereich (Plug-ins Etappe 3, Task 8): Welche Elemente liegen
//! in einem Ausschnitt? Für Sichtbarkeit, Treffer und Rahmenauswahl. Aufgenommen werden nur
//! Elemente mit Kennung ≠ 0 in sichtbaren, wählbaren Ebenen.

use super::store::CanvasStore;
use planora_plugin_api::draw::{Align, Element, Geometry, Units};
use std::collections::HashMap;

/// Kleinste Zellweite in mm (1 µm).
const MIN_CELL_MM: f64 = 1e-3;
/// So viele Zellen je Achse über die größte Ausdehnung.
const CELLS_PER_EXTENT: f64 = 64.0;
/// Breite eines Zeichens im Verhältnis zur Texthöhe (grobe Schätzung für Treffer).
const CHAR_WIDTH: f64 = 0.55;

/// Das Rechteck, das ein Element für Treffer und Rahmen belegt: wie `Element::bounds`, nur
/// Text bekommt eine geschätzte Ausdehnung (Texthöhe in Bildschirmpunkten bleibt ein Punkt, der
/// Host kennt hier den Maßstab nicht).
pub fn select_bounds(e: &Element) -> [[f64; 2]; 2] {
    select_bounds_at(e, None)
}

/// Wie [`select_bounds`]; mit `px_per_mm` bekommt auch Text mit Höhe in Bildschirmpunkten seine
/// Ausdehnung (Höhe / Maßstab in mm).
pub fn select_bounds_at(e: &Element, px_per_mm: Option<f64>) -> [[f64; 2]; 2] {
    let Geometry::Text {
        at,
        text,
        height,
        height_units,
        align,
        rotation_deg,
    } = &e.geometry
    else {
        return e.bounds();
    };
    let h = match (height_units, px_per_mm) {
        (Units::World, _) => *height as f64,
        (Units::Screen, Some(k)) if k > 0.0 => *height as f64 / k,
        (Units::Screen, _) => return [*at, *at],
    };
    let w = text.chars().count() as f64 * h * CHAR_WIDTH;
    let (fx, fy) = match align {
        Align::TopLeft => (0.0, 1.0),
        Align::Top => (0.5, 1.0),
        Align::TopRight => (1.0, 1.0),
        Align::Left => (0.0, 0.5),
        Align::Center => (0.5, 0.5),
        Align::Right => (1.0, 0.5),
        Align::BottomLeft => (0.0, 0.0),
        Align::Bottom => (0.5, 0.0),
        Align::BottomRight => (1.0, 0.0),
    };
    // Ecken relativ zum Anker (y oben), dann gedreht.
    let (s, c) = (*rotation_deg as f64).to_radians().sin_cos();
    let mut b = [[f64::MAX; 2], [f64::MIN; 2]];
    for (x, y) in [
        (-fx * w, -fy * h),
        ((1.0 - fx) * w, -fy * h),
        ((1.0 - fx) * w, (1.0 - fy) * h),
        (-fx * w, (1.0 - fy) * h),
    ] {
        let p = [at[0] + x * c - y * s, at[1] + x * s + y * c];
        for i in 0..2 {
            b[0][i] = b[0][i].min(p[i]);
            b[1][i] = b[1][i].max(p[i]);
        }
    }
    b
}

/// Halbe Strichbreite in mm, soweit sie in Weltmaß gilt (Bildschirmbreiten deckt die Toleranz des
/// Aufrufers ab; Text und Bilder haben keinen Strich).
pub fn half_width(e: &Element) -> f64 {
    match (&e.geometry, e.style.width_units) {
        (Geometry::Text { .. } | Geometry::Image { .. }, _) | (_, Units::Screen) => 0.0,
        _ => e.style.width.max(0.0) as f64 / 2.0,
    }
}

/// Ist die Höhe des Textes in Bildschirmpunkten angegeben?
fn is_screen_text(e: &Element) -> bool {
    matches!(
        &e.geometry,
        Geometry::Text {
            height_units: Units::Screen,
            ..
        }
    )
}

/// Schneiden sich die Rechtecke (Rand gehört dazu)?
pub fn overlaps(a: [[f64; 2]; 2], b: [[f64; 2]; 2]) -> bool {
    a[0][0] <= b[1][0] && b[0][0] <= a[1][0] && a[0][1] <= b[1][1] && b[0][1] <= a[1][1]
}

/// Das Raster.
#[derive(Clone, Debug, Default)]
pub struct SpatialIndex {
    cell_mm: f64,
    cells: HashMap<(i32, i32), Vec<u64>>,
    boxes: HashMap<u64, [[f64; 2]; 2]>,
    /// Größte halbe Weltstrichbreite: so weit reicht ein Strich über das Rechteck seines Elements.
    pad_mm: f64,
    /// Texte mit Höhe in Bildschirmpunkten: ihre Ausdehnung hängt vom Maßstab ab und wird erst
    /// bei der Abfrage bestimmt (siehe [`SpatialIndex::screen_texts`]).
    screen_texts: Vec<u64>,
    /// Der Stand des Speichers beim Bau (`CanvasStore::revision`); `None`: nie gebaut.
    revision: Option<u64>,
}

impl SpatialIndex {
    pub fn build(store: &CanvasStore) -> SpatialIndex {
        let mut boxes = HashMap::new();
        let mut pad_mm = 0.0_f64;
        let mut screen_texts = Vec::new();
        let mut all: Option<[[f64; 2]; 2]> = None;
        for l in store
            .layers()
            .iter()
            .filter(|l| l.info.visible && l.info.selectable)
        {
            for (id, e) in &l.elements {
                if *id == 0 {
                    continue;
                }
                let b = select_bounds(e);
                pad_mm = pad_mm.max(half_width(e));
                if is_screen_text(e) {
                    screen_texts.push(*id);
                }
                all = Some(match all {
                    None => b,
                    Some(o) => [
                        [o[0][0].min(b[0][0]), o[0][1].min(b[0][1])],
                        [o[1][0].max(b[1][0]), o[1][1].max(b[1][1])],
                    ],
                });
                boxes.insert(*id, b);
            }
        }
        let extent = all.map_or(0.0, |b| (b[1][0] - b[0][0]).max(b[1][1] - b[0][1]));
        let cell_mm = (extent / CELLS_PER_EXTENT).max(MIN_CELL_MM);
        let mut idx = SpatialIndex {
            cell_mm,
            cells: HashMap::new(),
            boxes,
            pad_mm,
            screen_texts,
            revision: Some(store.revision),
        };
        let mut cells: HashMap<(i32, i32), Vec<u64>> = HashMap::new();
        for (id, b) in &idx.boxes {
            let (x0, y0) = idx.cell_of(b[0]);
            let (x1, y1) = idx.cell_of(b[1]);
            for x in x0..=x1 {
                for y in y0..=y1 {
                    cells.entry((x, y)).or_default().push(*id);
                }
            }
        }
        idx.cells = cells;
        idx
    }

    fn cell_of(&self, p: [f64; 2]) -> (i32, i32) {
        (
            (p[0] / self.cell_mm).floor() as i32,
            (p[1] / self.cell_mm).floor() as i32,
        )
    }

    /// Die Kennungen, deren Rechteck `r` (min, max) schneidet; aufsteigend, ohne Doppelte.
    pub fn query(&self, r: [[f64; 2]; 2]) -> Vec<u64> {
        let (x0, y0) = self.cell_of(r[0]);
        let (x1, y1) = self.cell_of(r[1]);
        let mut out = Vec::new();
        // Ein sehr großer Ausschnitt (mehr Zellen als belegt sind): einfach alles prüfen.
        let n = (x1 as i64 - x0 as i64 + 1) * (y1 as i64 - y0 as i64 + 1);
        if n > self.cells.len() as i64 {
            out.extend(
                self.boxes
                    .iter()
                    .filter(|(_, b)| overlaps(**b, r))
                    .map(|(id, _)| *id),
            );
        } else {
            for x in x0..=x1 {
                for y in y0..=y1 {
                    if let Some(c) = self.cells.get(&(x, y)) {
                        out.extend(c.iter().copied().filter(|id| overlaps(self.boxes[id], r)));
                    }
                }
            }
        }
        out.sort_unstable();
        out.dedup();
        out
    }

    /// So weit reicht ein Weltstrich über das Rechteck seines Elements (mm).
    pub fn pad_mm(&self) -> f64 {
        self.pad_mm
    }

    /// Die Texte mit Höhe in Bildschirmpunkten: Abfragen müssen sie immer prüfen.
    pub fn screen_texts(&self) -> &[u64] {
        &self.screen_texts
    }

    /// Das Rechteck eines aufgenommenen Elements.
    pub fn bounds(&self, id: u64) -> Option<[[f64; 2]; 2]> {
        self.boxes.get(&id).copied()
    }

    /// Der Stand des Speichers, aus dem das Raster gebaut ist (neu bauen, wenn er sich ändert).
    pub fn revision(&self) -> Option<u64> {
        self.revision
    }

    pub fn len(&self) -> usize {
        self.boxes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.boxes.is_empty()
    }
}
