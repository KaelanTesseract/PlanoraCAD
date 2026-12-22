//! Anzeige des Messens im Ansichtsfenster (Teilprojekt 10a, Spec §7): Messlinie mit Endpunkten
//! und Wertschild, ΔX/ΔY/ΔZ-Schenkel in den Achsfarben, Winkelbogen, Hervorhebung des Werts unter
//! dem Zeiger, die beiden Auswahlen und die Fangpunkt-Symbole.
//!
//! Gezeichnet wird nur aus dem Zustand des Fensters ([`MeasureView`], eine Momentaufnahme, die
//! das Fenster je Bild in [`AppState::measure_view`] ablegt); nichts wird hier neu gemessen.
//! Linien gehen über [`planora_render::push_stroke`] (mit Tiefenprüfung wie die übrigen Striche
//! der Ansicht), Schilder, Endpunkte und Fangsymbole liegen als egui-Formen obenauf.

use crate::measure_dialog::{MeasureResult, ValueId};
use crate::measure_format::{SecondaryUnit, value_text};
use crate::measure_target::{
    MeasureTarget, SketchSource, SnapKind, plane_target_rect, snap_points, to_element,
};
use crate::sketch_view::stroke_rgba;
use crate::state::{AppState, BodyKind};
use crate::theme::sketch_colors;
use crate::view_panes::PaneView;
use egui::{Color32, FontId, Pos2, Rect, Shape, Stroke, Vec2, vec2};
use planora_kernel::Curve;
use planora_math::DVec3;
use planora_measure::{Closest, Element};
use planora_render::{OrbitCamera, StrokeVertex, StrokeView, push_stroke};
use std::collections::HashSet;
use std::sync::Arc;

/// Strichbreite der Messlinien in Punkten; der überfahrene Wert zeichnet seine Linie doppelt so
/// breit.
const LINE_WIDTH: f32 = 2.0;
/// Strichbreite der Umrisse gewählter Elemente.
const SELECT_WIDTH: f32 = 3.0;
/// Radius der Endpunkte der Messlinie (Punkte).
const END_DOT: f32 = 3.5;
/// Halbe Seite bzw. Radius der Fangsymbole (Punkte).
const SNAP_HALF: f32 = 5.0;
/// Schriftgröße der Wertschilder.
const LABEL_SIZE: f32 = 14.0;
/// Stützstellen je gekrümmter Kurve im Umriss.
const CURVE_STEPS: usize = 48;
/// Stützstellen des Winkelbogens.
const ARC_STEPS: usize = 32;

/// Winkelbogen zwischen zwei Kanten mit gemeinsamem Punkt: Scheitel, die beiden Einheits-
/// richtungen (so gewählt, dass sie den spitzen Winkel einschließen, wie der Wert) und Radius.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ArcMark {
    pub apex: DVec3,
    pub u: DVec3,
    pub v: DVec3,
    pub radius: f64,
}

/// Was die Anzeige vom Fenster „Messen“ braucht.
#[derive(Clone, Debug)]
pub struct MeasureView {
    pub sel: [Option<MeasureTarget>; 2],
    pub result: Option<MeasureResult>,
    pub precision: u8,
    pub secondary: Option<SecondaryUnit>,
    /// Wert unter dem Zeiger im Fenster und sein Block (0, 1 = Auswahl, 2 = Paar).
    pub hovered: Option<(usize, ValueId)>,
    /// Umrisse der gewählten Elemente.
    pub paths: [Arc<Vec<Vec<DVec3>>>; 2],
    /// Umriss dessen, was ein Klick wählen würde, wenn die Szene es nicht selbst hervorhebt
    /// (Körper, Ebene, Profil, Kurve einer fertigen Skizze; Spec §12.1).
    pub hover_paths: Arc<Vec<Vec<DVec3>>>,
    pub arc: Option<ArcMark>,
}

// ---------------------------------------------------------------------------------------------
// Geometrie aus dem Element
// ---------------------------------------------------------------------------------------------

/// Stützpunkte einer Kurve von `t0` bis `t1`.
fn sample(curve: &Curve, t0: f64, t1: f64) -> Vec<DVec3> {
    if matches!(curve, Curve::Line { .. }) {
        return vec![curve.point(t0), curve.point(t1)];
    }
    (0..=CURVE_STEPS)
        .map(|i| curve.point(t0 + (t1 - t0) * i as f64 / CURVE_STEPS as f64))
        .collect()
}

/// Umriss eines Elements als Linienzüge in Weltkoordinaten: Kante und Skizzenkurve je einer, eine
/// Fläche alle ihre Randkanten, ein Profil seine Schleifen. Punkte, Körper und Ebenen haben hier
/// keinen (siehe [`target_paths`]).
pub fn element_paths(e: &Element) -> Vec<Vec<DVec3>> {
    match e {
        // Kante einer Eckenschleife (Länge 0): kein Linienzug.
        Element::Edge { solid, edge } => {
            let ed = &solid.edges[*edge];
            if ed.is_point() {
                return Vec::new();
            }
            vec![sample(&ed.curve, ed.t0, ed.t1)]
        }
        Element::Curve { curve, t0, t1 } => vec![sample(curve, *t0, *t1)],
        Element::Face { solid, face } => {
            let f = &solid.faces[*face];
            let mut seen = HashSet::new();
            std::iter::once(&f.outer)
                .chain(f.inner.iter())
                .flat_map(|l| l.half_edges.iter())
                .filter(|he| seen.insert(he.edge) && !solid.edges[he.edge].is_point())
                .map(|he| {
                    let ed = &solid.edges[he.edge];
                    sample(&ed.curve, ed.t0, ed.t1)
                })
                .collect()
        }
        Element::Profile { loops, .. } => loops
            .iter()
            .flatten()
            .map(|(c, t0, t1)| sample(c, *t0, *t1))
            .collect(),
        _ => Vec::new(),
    }
}

/// Die zwölf Kanten eines achsparallelen Quaders.
fn box_paths((lo, hi): (DVec3, DVec3)) -> Vec<Vec<DVec3>> {
    let c = |i: usize| {
        DVec3::new(
            if i & 1 == 0 { lo.x } else { hi.x },
            if i & 2 == 0 { lo.y } else { hi.y },
            if i & 4 == 0 { lo.z } else { hi.z },
        )
    };
    let mut out = Vec::with_capacity(12);
    for i in 0..8 {
        for bit in [1, 2, 4] {
            if i & bit == 0 {
                out.push(vec![c(i), c(i | bit)]);
            }
        }
    }
    out
}

/// Umriss einer Messauswahl im jetzigen Stand: exakter Körper über die Kantenlinien seines
/// Netzes, Netz-Körper als Hüllquader, Ebene als Rechteck, alles andere aus seinem Element
/// ([`element_paths`]).
pub fn target_paths(state: &AppState, t: &MeasureTarget) -> Vec<Vec<DVec3>> {
    match *t {
        MeasureTarget::Body(i) => match state.bodies.get(i) {
            Some(b) if b.kind == BodyKind::Mesh => box_paths(b.bounds),
            Some(b) => b.mesh.edge_lines.iter().map(|l| l.points.clone()).collect(),
            None => Vec::new(),
        },
        MeasureTarget::Plane(_) | MeasureTarget::UcsPlane(..) => plane_target_rect(state, t)
            .map(|r| {
                let c = r.corners();
                vec![vec![c[0], c[1], c[2], c[3], c[0]]]
            })
            .unwrap_or_default(),
        _ => to_element(state, t)
            .map(|e| element_paths(&e))
            .unwrap_or_default(),
    }
}

/// Umriss einer gewählten Auswahl `t` mit ihrem Element `e`: ein exakter Körper hat keinen (die
/// Szene markiert alle seine Flächen), Netz-Körper und Ebene wie [`target_paths`], sonst aus dem
/// Element.
pub fn selection_paths(state: &AppState, t: &MeasureTarget, e: &Element) -> Vec<Vec<DVec3>> {
    match *t {
        MeasureTarget::Body(i) if !state.is_mesh(i) => Vec::new(),
        MeasureTarget::Body(_) | MeasureTarget::Plane(_) | MeasureTarget::UcsPlane(..) => {
            target_paths(state, t)
        }
        _ => element_paths(e),
    }
}

/// Bekommt `t` unter dem Zeiger einen Umriss der Überlagerung? Flächen und Kanten hebt die Szene
/// hervor (Schnittkanten und -regionen nicht: sie sind keine Modellelemente, 10c), Kurven der
/// offenen Skizze die Skizzenansicht, Punkte zeigen ihre Fangsymbole.
///
/// Nur, wenn `t` im jetzigen Stand ein Element ergibt (P1-33): Was sich nicht messen ließe,
/// bekommt keinen Umriss. Körper und Ebenen prüfen nur, ob es sie gibt (das Element eines
/// Netz-Körpers ist sein volles Netz, das erst entsteht; der Hüllquader steht schon vorher).
pub fn hover_outlined(state: &AppState, t: &MeasureTarget) -> bool {
    match *t {
        MeasureTarget::Body(i) => state.bodies.get(i).is_some(),
        MeasureTarget::Plane(_) | MeasureTarget::UcsPlane(..) => {
            plane_target_rect(state, t).is_some()
        }
        MeasureTarget::SketchProfile { .. }
        | MeasureTarget::SectionEdge { .. }
        | MeasureTarget::SectionRegion { .. }
        | MeasureTarget::SketchCurve {
            sketch: SketchSource::Finished(_),
            ..
        } => to_element(state, t).is_some(),
        _ => false,
    }
}

/// Endpunkte einer geraden Kante oder Skizzenkurve.
fn line_ends(e: &Element) -> Option<[DVec3; 2]> {
    let (curve, t0, t1) = match e {
        Element::Edge { solid, edge } => {
            let ed = &solid.edges[*edge];
            (&ed.curve, ed.t0, ed.t1)
        }
        Element::Curve { curve, t0, t1 } => (curve, *t0, *t1),
        _ => return None,
    };
    matches!(curve, Curve::Line { .. }).then(|| [curve.point(t0), curve.point(t1)])
}

/// Winkelbogen, wenn beide Elemente gerade Kanten sind, die sich in einem Punkt treffen.
pub fn angle_arc(a: &Element, b: &Element, c: &Closest) -> Option<ArcMark> {
    let (ea, eb) = (line_ends(a)?, line_ends(b)?);
    let scale = ea[0].distance(ea[1]).max(eb[0].distance(eb[1]));
    if c.distance.is_nan() || c.distance > 1e-6 * scale.max(1.0) {
        return None;
    }
    let apex = c.a;
    let far = |e: [DVec3; 2]| {
        let d = [e[0] - apex, e[1] - apex];
        if d[0].length() >= d[1].length() {
            d[0]
        } else {
            d[1]
        }
    };
    let (ru, rv) = (far(ea), far(eb));
    let (lu, lv) = (ru.length(), rv.length());
    if lu < 1e-9 || lv < 1e-9 {
        return None;
    }
    let (u, mut v) = (ru / lu, rv / lv);
    if u.dot(v) < 0.0 {
        v = -v;
    }
    // Parallele Kanten haben keinen Bogen.
    if u.cross(v).length() < 1e-9 {
        return None;
    }
    Some(ArcMark {
        apex,
        u,
        v,
        radius: 0.3 * lu.min(lv),
    })
}

/// Punkte des Winkelbogens.
fn arc_points(a: &ArcMark) -> Vec<DVec3> {
    let w = a.u.dot(a.v).clamp(-1.0, 1.0).acos();
    let n = a.u.cross(a.v).normalize();
    let t = n.cross(a.u);
    (0..=ARC_STEPS)
        .map(|i| {
            let th = w * i as f64 / ARC_STEPS as f64;
            a.apex + (a.u * th.cos() + t * th.sin()) * a.radius
        })
        .collect()
}

// ---------------------------------------------------------------------------------------------
// Gemeinsames
// ---------------------------------------------------------------------------------------------

/// Farbe der Messlinie (hebt sich von Auswahl und Achsfarben ab).
pub fn line_color(dark: bool) -> Color32 {
    crate::theme::measure_line(dark)
}

/// Farbe der Auswahl 1 bzw. 2 (die zweite etwas heller – unsere Entscheidung, Spec §7).
pub fn select_color(i: usize) -> Color32 {
    crate::theme::measure_selection(i)
}

/// Farbe eines Achsanteils in der Szene, wie die Achsen der Ansicht: ΔX nimmt `axis_x`, ΔY
/// `axis_y`, alles andere (ΔZ) `axis_z` aus der Palette des aktuellen Erscheinungsbilds.
pub fn axis_color(state: &AppState, id: ValueId) -> Color32 {
    let p = state.palette();
    let c = match id {
        ValueId::Dx => p.axis_x,
        ValueId::Dy => p.axis_y,
        _ => p.axis_z,
    };
    crate::theme::scene_color(c)
}

/// Ein Stück der Messung: die Linie, ein Schenkel oder der Bogen.
struct Piece {
    id: ValueId,
    path: Vec<DVec3>,
    color: Color32,
}

/// Die Stücke der Paar-Messung (Linie, Schenkel, Bogen) mit ihrer Kennung.
fn pieces(v: &MeasureView, state: &AppState) -> Vec<Piece> {
    let mut out = Vec::new();
    let Some(r) = &v.result else {
        return out;
    };
    if let Some(c) = r.closest
        && c.distance > 1e-9
    {
        let global = r.pair.iter().any(|x| x.id == ValueId::Dx);
        if global {
            let d = c.b - c.a;
            let mid1 = c.a + DVec3::new(d.x, 0.0, 0.0);
            let mid2 = mid1 + DVec3::new(0.0, d.y, 0.0);
            for (id, from, to) in [
                (ValueId::Dx, c.a, mid1),
                (ValueId::Dy, mid1, mid2),
                (ValueId::Dz, mid2, c.b),
            ] {
                if from.distance(to) > 1e-9 {
                    out.push(Piece {
                        id,
                        path: vec![from, to],
                        color: axis_color(state, id),
                    });
                }
            }
        }
        out.push(Piece {
            id: ValueId::Distance,
            path: vec![c.a, c.b],
            color: line_color(state.dark),
        });
    }
    if let Some(a) = &v.arc {
        out.push(Piece {
            id: ValueId::Angle,
            path: arc_points(a),
            color: line_color(state.dark),
        });
    }
    out
}

/// Gehört der überfahrene Wert zu diesem Stück?
fn hot(h: Option<(usize, ValueId)>, id: ValueId) -> bool {
    match h {
        Some((2, hid)) => {
            hid == id
                || (id == ValueId::Distance
                    && matches!(hid, ValueId::CenterDistance | ValueId::Min | ValueId::Max))
        }
        _ => false,
    }
}

// ---------------------------------------------------------------------------------------------
// Striche (GPU, mit Tiefenprüfung)
// ---------------------------------------------------------------------------------------------

/// Striche der Messung: Umrisse der Auswahlen, Linie, Schenkel und Bogen; was zum überfahrenen
/// Wert gehört, doppelt so breit.
pub fn strokes_of(
    v: &MeasureView,
    state: &AppState,
    view: &StrokeView,
    out: &mut Vec<StrokeVertex>,
) {
    let ppp = view.pixels_per_point;
    for i in 0..2 {
        let doubled = matches!(v.hovered, Some((b, _)) if b == i);
        let w = SELECT_WIDTH * if doubled { 2.0 } else { 1.0 };
        for path in v.paths[i].iter() {
            push_stroke(out, view, path, w * ppp, stroke_rgba(select_color(i)), None);
        }
    }
    // Was ein Klick wählen würde, in der Überfahrfarbe der Szene.
    let hover = state.palette().edge_hover;
    for path in v.hover_paths.iter() {
        push_stroke(out, view, path, SELECT_WIDTH * ppp, hover, None);
    }
    for p in pieces(v, state) {
        let w = LINE_WIDTH * if hot(v.hovered, p.id) { 2.0 } else { 1.0 };
        push_stroke(out, view, &p.path, w * ppp, stroke_rgba(p.color), None);
    }
}

// ---------------------------------------------------------------------------------------------
// Schilder und Punkte (egui, obenauf)
// ---------------------------------------------------------------------------------------------

fn to_screen(pv: &PaneView, p: DVec3) -> Option<Pos2> {
    let rect = pv.rect;
    let vp = glam::Vec2::new(rect.width(), rect.height());
    let s = OrbitCamera::project(&pv.camera, p.as_vec3(), vp)?;
    s.is_finite()
        .then(|| Pos2::new(rect.left() + s.x, rect.top() + s.y))
}

/// Lage eines Schilds der Größe `size` um `at` (Z-10a-4): Es weicht nach unten aus, wo schon
/// ein Schild steht, und bleibt in `bounds`. Überlappt es nach dem Klemmen an den Rand wieder ein
/// Schild, weicht es nach oben aus; reicht der Platz nicht, bleibt es am Rand (das nächste weicht
/// dann ihm aus). Die Lage kommt in `placed`.
pub fn place_label(size: Vec2, at: Pos2, bounds: Rect, placed: &mut Vec<Rect>) -> Rect {
    let mut r = Rect::from_center_size(at, size);
    for _ in 0..8 {
        match placed.iter().find(|p| p.intersects(r)) {
            Some(p) => r = r.translate(vec2(0.0, p.bottom() - r.top() + 1.0)),
            None => break,
        }
    }
    // Das Schild bleibt im Ansichtsfenster, auch wenn die Messung am Rand oder außerhalb liegt.
    let r = clamp_into(r, bounds);
    let mut up = r;
    for _ in 0..8 {
        match placed.iter().find(|p| p.intersects(up)) {
            Some(p) => up = up.translate(vec2(0.0, p.top() - up.bottom() - 1.0)),
            None => break,
        }
    }
    let r = if up.top() >= bounds.top() && !placed.iter().any(|p| p.intersects(up)) {
        up
    } else {
        r
    };
    placed.push(r);
    r
}

/// `r` so verschoben, dass es in `bounds` liegt (oben und links gehen vor, wenn es nicht passt).
fn clamp_into(r: Rect, bounds: Rect) -> Rect {
    let dx = (bounds.left() - r.left()).max(0.0) - (r.right() - bounds.right()).max(0.0);
    let dy = (bounds.top() - r.top()).max(0.0) - (r.bottom() - bounds.bottom()).max(0.0);
    r.translate(vec2(dx, dy))
}

/// Schild mit `text` um `at` ([`place_label`]).
fn label(
    ctx: &egui::Context,
    state: &AppState,
    text: String,
    at: Pos2,
    bounds: Rect,
    placed: &mut Vec<Rect>,
    out: &mut Vec<Shape>,
) {
    let col = sketch_colors(state.dark);
    let galley = ctx.fonts_mut(|f| {
        f.layout_job(egui::text::LayoutJob::simple_singleline(
            text,
            FontId::proportional(LABEL_SIZE),
            col.text,
        ))
    });
    let r = place_label(galley.size() + vec2(8.0, 4.0), at, bounds, placed);
    out.push(Shape::rect_filled(r, 3.0, col.label_bg));
    out.push(Shape::galley(r.min + vec2(4.0, 2.0), galley, col.text));
}

/// Schilder, Endpunkte und Punkte der Auswahl (Spec §7); gezeichnet über allem anderen der
/// Ansicht, also nie verdeckt.
pub fn labels_of(
    ctx: &egui::Context,
    v: &MeasureView,
    state: &AppState,
    pv: &PaneView,
) -> Vec<Shape> {
    let rect = pv.rect;
    let mut out = Vec::new();
    if rect.width() < 2.0 || rect.height() < 2.0 {
        return out;
    }
    // Gewählte Punkte.
    for (i, t) in v.sel.iter().enumerate() {
        let at = match t {
            Some(MeasureTarget::Point { at, .. }) => Some(*at),
            Some(MeasureTarget::CenterOfMass(id)) => crate::center_of_mass::point_of(state, *id),
            _ => None,
        };
        if let Some(at) = at
            && let Some(s) = to_screen(pv, at)
        {
            out.push(Shape::circle_filled(s, END_DOT, select_color(i)));
        }
    }
    let Some(r) = &v.result else {
        return out;
    };
    let mut placed = Vec::new();
    let text = |id: ValueId| {
        r.pair.iter().find(|x| x.id == id).map(|x| {
            if x.measurable() {
                value_text(x.mm, x.kind, v.precision, v.secondary)
            } else {
                String::new()
            }
        })
    };
    // Endpunkte der Messlinie.
    if let Some(c) = r.closest
        && c.distance > 1e-9
    {
        let col = line_color(state.dark);
        for p in [c.a, c.b] {
            if let Some(s) = to_screen(pv, p) {
                out.push(Shape::circle_filled(s, END_DOT, col));
            }
        }
    }
    for p in pieces(v, state) {
        let Some(t) = text(p.id).filter(|t| !t.is_empty()) else {
            continue;
        };
        let mid = if p.id == ValueId::Angle {
            p.path[p.path.len() / 2]
        } else {
            (p.path[0] + p.path[p.path.len() - 1]) * 0.5
        };
        if let Some(s) = to_screen(pv, mid) {
            label(ctx, state, t, s, rect, &mut placed, &mut out);
        }
    }
    out
}

/// Fangsymbole beim Überfahren von `hover`: Quadrat = Ende, Kreis = Mitte bzw. Mittelpunkt.
pub fn snap_marks(state: &AppState, hover: &MeasureTarget, pv: &PaneView) -> Vec<Shape> {
    let rect = pv.rect;
    let mut out = Vec::new();
    if rect.width() < 2.0 || rect.height() < 2.0 {
        return out;
    }
    let col = line_color(state.dark);
    let stroke = Stroke::new(1.5, col);
    for (p, kind) in snap_points(state, hover) {
        let Some(s) = to_screen(pv, p) else {
            continue;
        };
        match kind {
            SnapKind::End => {
                let h = SNAP_HALF;
                out.push(Shape::closed_line(
                    vec![
                        s + vec2(-h, -h),
                        s + vec2(h, -h),
                        s + vec2(h, h),
                        s + vec2(-h, h),
                    ],
                    stroke,
                ));
            }
            SnapKind::Mid | SnapKind::Center => {
                out.push(Shape::circle_stroke(s, SNAP_HALF, stroke));
            }
        }
    }
    out
}
