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
    if *height_units == Units::Screen {
        return [*at, *at];
    }
    let h = *height as f64;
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
}

impl SpatialIndex {
    pub fn build(store: &CanvasStore) -> SpatialIndex {
        let mut boxes = HashMap::new();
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

    /// Das Rechteck eines aufgenommenen Elements.
    pub fn bounds(&self, id: u64) -> Option<[[f64; 2]; 2]> {
        self.boxes.get(&id).copied()
    }

    pub fn len(&self) -> usize {
        self.boxes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.boxes.is_empty()
    }
}
