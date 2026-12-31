//! Blattmodell: die Linien aller berechneten Ansichten in Blattkoordinaten (mm, y nach oben,
//! Ursprung unten links) mit Maßstab und Lage.

use crate::ViewLines;
use crate::Visibility;
use crate::annotate::{
    DimEntry, GroupBase, Mark, ResolvedDims, group_base, layout_centerline, layout_dimension_unit,
    layout_lost_in,
};
use crate::center_mark::layout_center_mark;
use crate::dimension::{ChainMode, DimId, Measured};
use crate::layout::{align_dir, view_extent};
use crate::model::ViewSpec;
use crate::model::{Drawing, Placement, Sheet, ViewId};
use crate::out2d::{Out2d, piece_to_outs};
use crate::sheet_marks::SheetFrame;
use crate::stroke::StrokeOrigin;
use planora_i18n::DisplayUnit;
use planora_math::DVec2;
use std::collections::BTreeMap;

/// Abbildung von Ansichtskoordinaten auf das Blatt: `Blatt = scale·(p − bbox_center) + (tx, ty)`.
#[derive(Clone, Copy, Debug)]
pub struct SheetTransform {
    pub scale: f64,
    pub tx: f64,
    pub ty: f64,
    pub bbox_center: DVec2,
}

impl SheetTransform {
    /// Bildet einen Punkt der Ansicht auf das Blatt ab.
    pub fn apply(&self, p: DVec2) -> DVec2 {
        (p - self.bbox_center) * self.scale + DVec2::new(self.tx, self.ty)
    }
}

/// Eine Linie auf dem Blatt.
#[derive(Clone, Debug)]
pub struct SheetLine {
    pub vis: Visibility,
    pub curve: Out2d,
    /// Herkunft des Strichs, aus dem die Linie stammt (Kante oder Umriss).
    pub origin: StrokeOrigin,
}

/// Eine Ansicht auf dem Blatt.
#[derive(Clone, Debug)]
pub struct SheetView {
    pub id: ViewId,
    pub name: String,
    pub lines: Vec<SheetLine>,
    /// Breite und Höhe auf dem Blatt in mm.
    pub extent_mm: (f64, f64),
    /// Markierungen der Ansicht in Blattkoordinaten: Mittellinien (nur bei
    /// `ViewSpec.centerlines`), Maße und verlorene Maße.
    pub marks: Vec<Mark>,
}

/// Alle Linien eines Blatts.
#[derive(Clone, Debug)]
pub struct SheetModel {
    pub sheet: Sheet,
    /// Blattrahmen mit Schriftfeld und Tabellen; `None`: nur der Inhalt (Rahmen schaltet der
    /// Aufrufer zu).
    pub frame: Option<SheetFrame>,
    pub views: Vec<SheetView>,
    /// Freie Texte, über den Ansichten.
    pub texts: Vec<Mark>,
}

/// Mitte der Ansicht auf dem Blatt: frei platziert `(x, y)`, abgeleitet Mitte des Elternbildes
/// plus `distance · align_dir`. `None`, wenn die Ansicht unbekannt ist, das Elternbild fehlt oder
/// nicht berechnet ist, die Ansicht nicht abgeleitet werden kann oder eine Zahl nicht endlich ist.
pub fn view_center(
    drawing: &Drawing,
    view: ViewId,
    results: &BTreeMap<ViewId, &ViewLines>,
) -> Option<DVec2> {
    center_rec(drawing, view, results, drawing.views.len())
}

fn center_rec(
    drawing: &Drawing,
    view: ViewId,
    results: &BTreeMap<ViewId, &ViewLines>,
    depth: usize,
) -> Option<DVec2> {
    let spec = drawing.view(view)?;
    let c = match spec.placement {
        Placement::Free { x, y } => DVec2::new(x, y),
        Placement::Aligned { distance } => {
            // Tiefe begrenzt: ein Kreis in den Elternverweisen (fremde Datei) ergibt `None`.
            let depth = depth.checked_sub(1)?;
            let parent = drawing.view(spec.parent?)?;
            // Ein Elternbild, das `build_sheet` auslässt, positioniert kein Kind.
            if !is_drawable(parent, results) {
                return None;
            }
            let pc = center_rec(drawing, parent.id, results, depth)?;
            let (dx, dy) = align_dir(drawing.projection, parent.kind, spec.kind)?;
            pc + DVec2::new(dx, dy) * distance
        }
    };
    c.is_finite().then_some(c)
}

/// Kann die Ansicht gezeichnet werden: Ergebnis vorhanden, gültiger Maßstab, endliche Hüllbox?
/// Gemeinsame Regel von `build_sheet` (Ansicht erscheint) und `view_center` (Elternbild
/// positioniert Kinder).
fn is_drawable(spec: &ViewSpec, results: &BTreeMap<ViewId, &ViewLines>) -> bool {
    let Some(lines) = results.get(&spec.id) else {
        return false;
    };
    let ((x0, y0), (x1, y1)) = lines.bbox;
    spec.scale.is_valid() && [x0, y0, x1, y1].iter().all(|v| v.is_finite())
}

/// Baut das Blattmodell: je Ansicht mit Ergebnis die Stücke (verdeckte nur bei `show_hidden`)
/// als Ausgabekurven. Ansichten ohne Ergebnis, ohne berechenbare Lage, mit ungültigem Maßstab
/// oder nicht endlicher Hüllbox (oder ohne zeichenbares Elternbild) fehlen in `views`; Stücke mit nicht endlichen Zahlen entfallen.
/// Namen: `ViewKind::label`, bei mehrfach gleicher Art ` 2`, ` 3` (in Reihenfolge der Ansichten
/// der Zeichnung, auch wenn eine frühere Ansicht gerade nicht berechnet ist).
pub fn build_sheet(drawing: &Drawing, results: &BTreeMap<ViewId, &ViewLines>) -> SheetModel {
    build_sheet_with(drawing, results, &ResolvedDims::default())
}

/// Wie [`build_sheet`], dazu je Ansicht die Markierungen (`SheetView.marks`): die Mittellinien
/// der Ansicht (`ViewLines.centerlines`, nur bei `ViewSpec.centerlines`, mit Überstand nach
/// [`layout_centerline`]) und die Maße aus `dims.by_view` (gemessene nach
/// [`layout_dimension_unit`] in der Einheit der Zeichnung, fehlgeschlagene als verlorene Maße nach [`layout_lost`] mit der
/// letzten bekannten Lage aus `dims.last_known` und dem Fehlertext als Grund). Gruppen
/// (`ChainSpec.group`) teilen ihren Bezug quer zur Messrichtung ([`group_base`]); Bezugsmaße
/// stapeln um `order · DIM_STEP`. Linien und Ausdehnung sind dieselben wie ohne Markierungen.
/// Maße von Ansichten, die nicht gezeichnet werden, entfallen.
pub fn build_sheet_with(
    drawing: &Drawing,
    results: &BTreeMap<ViewId, &ViewLines>,
    dims: &ResolvedDims,
) -> SheetModel {
    let names = drawing.view_names();
    let mut views = Vec::new();
    for spec in &drawing.views {
        let name = names.get(&spec.id).cloned().unwrap_or_default();
        let Some((lines, xf)) = drawable_view(drawing, spec, results) else {
            continue;
        };
        let mut out = Vec::new();
        for p in &lines.pieces {
            if p.vis == Visibility::Hidden && !spec.show_hidden {
                continue;
            }
            let Some(stroke) = lines.strokes.get(p.stroke) else {
                continue;
            };
            for curve in piece_to_outs(stroke, &lines.basis, p.t0, p.t1, &xf) {
                out.push(SheetLine {
                    vis: p.vis,
                    curve,
                    origin: stroke.origin.clone(),
                });
            }
        }
        let mut marks = Vec::new();
        let own = dims.centers.get(&spec.id).map_or(&[][..], |l| l.as_slice());
        if spec.centerlines {
            for c in &lines.centerlines {
                // Eine selbst gesetzte Marke ersetzt das automatische Kreuz an ihrer Stelle.
                if !own.iter().any(|(_, s)| s.is_some_and(|s| s.covers(c))) {
                    marks.extend(layout_centerline(c, &xf));
                }
            }
        }
        for (m, spot) in own {
            if let Some(spot) = spot {
                marks.extend(layout_center_mark(spot, &m.over, &xf));
            }
        }
        if let Some(list) = dims.by_view.get(&spec.id) {
            marks.extend(view_dimension_marks(list, dims, &xf, drawing.unit));
        }
        views.push(SheetView {
            id: spec.id,
            name,
            lines: out,
            extent_mm: view_extent(lines.bbox, spec.scale),
            marks,
        });
    }
    SheetModel {
        sheet: drawing.sheet,
        frame: None,
        views,
        texts: drawing.texts.iter().flat_map(|t| t.marks()).collect(),
    }
}

/// Linien und Abbildung aufs Blatt einer Ansicht, wenn sie gezeichnet wird (Regeln wie in
/// [`build_sheet`]).
fn drawable_view<'a>(
    drawing: &Drawing,
    spec: &ViewSpec,
    results: &BTreeMap<ViewId, &'a ViewLines>,
) -> Option<(&'a ViewLines, SheetTransform)> {
    if !is_drawable(spec, results) {
        return None;
    }
    let lines = *results.get(&spec.id)?;
    let center = view_center(drawing, spec.id, results)?;
    let ((x0, y0), (x1, y1)) = lines.bbox;
    let xf = SheetTransform {
        scale: spec.scale.factor(),
        tx: center.x,
        ty: center.y,
        bbox_center: DVec2::new(0.5 * (x0 + x1), 0.5 * (y0 + y1)),
    };
    Some((lines, xf))
}

/// Abbildung der Ansicht `view` aufs Blatt, wenn sie gezeichnet wird (dieselbe wie in
/// [`build_sheet_with`]); sonst `None`. Für die Oberfläche (Ziehen von Ø/R-Führungslinien um
/// die Kreismitte).
pub fn view_transform(
    drawing: &Drawing,
    view: ViewId,
    results: &BTreeMap<ViewId, &ViewLines>,
) -> Option<SheetTransform> {
    let spec = drawing.view(view)?;
    drawable_view(drawing, spec, results).map(|(_, xf)| xf)
}

/// Markierungen eines einzelnen Maßes auf dem Blatt (für Auswahl und Hinweise der Oberfläche).
#[derive(Clone, Debug, PartialEq)]
pub struct DimMarks {
    pub view: ViewId,
    pub id: DimId,
    pub marks: Vec<Mark>,
}

/// Die Markierungen jedes Maßes einzeln, genau wie [`build_sheet_with`] sie zeichnet (gleiche
/// Lage, gleicher Gruppenbezug), aber ohne das Zusammenfassen gemeinsamer Hilfslinien einer
/// Kette. Maße von Ansichten, die nicht gezeichnet werden, fehlen. Reihenfolge: Ansichten der
/// Zeichnung, darin die Maße wie in `dims.by_view`.
pub fn dimension_marks(
    drawing: &Drawing,
    results: &BTreeMap<ViewId, &ViewLines>,
    dims: &ResolvedDims,
) -> Vec<DimMarks> {
    let mut out = Vec::new();
    for spec in &drawing.views {
        let Some(list) = dims.by_view.get(&spec.id) else {
            continue;
        };
        let Some((_, xf)) = drawable_view(drawing, spec, results) else {
            continue;
        };
        out.extend(
            per_dimension_marks(list, dims, &xf, drawing.unit)
                .into_iter()
                .map(|(id, marks)| DimMarks {
                    view: spec.id,
                    id,
                    marks,
                }),
        );
    }
    out
}

/// Markierungen je Maß einer Ansicht (ohne Entdoppeln).
fn per_dimension_marks(
    list: &[DimEntry],
    dims: &ResolvedDims,
    xf: &SheetTransform,
    unit: DisplayUnit,
) -> Vec<(DimId, Vec<Mark>)> {
    let mut members: BTreeMap<u64, Vec<&Measured>> = BTreeMap::new();
    for (s, r) in list {
        if let (Some(c), Ok(m)) = (s.chain, r) {
            members.entry(c.group).or_default().push(m);
        }
    }
    let bases: BTreeMap<u64, GroupBase> = members
        .iter()
        .filter_map(|(g, ms)| group_base(ms, xf).map(|b| (*g, b)))
        .collect();
    list.iter()
        .map(|(s, r)| {
            let base = s.chain.and_then(|c| bases.get(&c.group));
            let level = match s.chain {
                Some(c) if c.mode == ChainMode::Baseline => c.order as usize,
                _ => 0,
            };
            let marks = match r {
                Ok(m) => layout_dimension_unit(s, m, xf, level, base, unit),
                Err(e) => layout_lost_in(s, dims.last_known.get(&s.id), xf, &e.to_string(), base),
            };
            (s.id, marks)
        })
        .collect()
}

/// Markierungen der Maße einer Ansicht (Regeln siehe [`build_sheet_with`]).
fn view_dimension_marks(
    list: &[DimEntry],
    dims: &ResolvedDims,
    xf: &SheetTransform,
    unit: DisplayUnit,
) -> Vec<Mark> {
    let mut marks = Vec::new();
    // Bereits gezeichnete Linien je Gruppe: Hilfslinien an gemeinsamen Punkten einer Kette
    // erscheinen nur einmal.
    let mut drawn: BTreeMap<u64, Vec<Mark>> = BTreeMap::new();
    for ((s, _), (_, new)) in list.iter().zip(per_dimension_marks(list, dims, xf, unit)) {
        match s.chain {
            Some(c) => {
                let seen = drawn.entry(c.group).or_default();
                for mk in new {
                    if matches!(mk, Mark::Line { .. }) && seen.iter().any(|o| same_line(o, &mk)) {
                        continue;
                    }
                    seen.push(mk.clone());
                    marks.push(mk);
                }
            }
            None => marks.extend(new),
        }
    }
    marks
}

/// Gleiche Linie (Art gleich, Enden bis auf 1e-9 gleich, Richtung egal)?
fn same_line(a: &Mark, b: &Mark) -> bool {
    const EPS: f64 = 1e-9;
    let near = |p: DVec2, q: DVec2| (p.x - q.x).abs() <= EPS && (p.y - q.y).abs() <= EPS;
    match (a, b) {
        (
            Mark::Line {
                a: p,
                b: q,
                kind: k,
            },
            Mark::Line {
                a: p2,
                b: q2,
                kind: k2,
            },
        ) => k == k2 && ((near(*p, *p2) && near(*q, *q2)) || (near(*p, *q2) && near(*q, *p2))),
        _ => false,
    }
}
