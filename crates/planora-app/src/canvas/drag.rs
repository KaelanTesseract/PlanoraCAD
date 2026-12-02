//! Ziehen der Auswahl auf der Zeichenfläche (Plug-ins Etappe 3, Task 11).
//!
//! Ein linker Druck auf ein gewähltes Element ohne Werkzeug, weiter als
//! [`super::tool::CLICK_SLOP_PX`] bewegt, beginnt das Ziehen ([`CanvasViewState::begin_drag`]);
//! auch wenn Bewegung und Loslassen im selben Bild ankommen.
//! Dabei wird ein Netz der Auswahl samt Zieh-Ebene des Plug-ins (`set-drag-layer`) gebaut und je
//! Bild nur mit einem `TSTransform` versetzt gezeichnet, die Originale gedämpft darunter
//! ([`CanvasViewState::drag_frame`]); neu gebaut wird es nur bei anderem Maßstab oder geändertem
//! Speicher. Gefangen wird der Ankerpunkt (der nächste Eckpunkt der
//! gezogenen Elemente am Druckpunkt, sonst der Druckpunkt) an Fangpunkten und Gitter
//! ([`super::snap::snap`]); die eigenen Fangpunkte der gezogenen Elemente fangen dabei nicht
//! ([`own_snap_points`]). Während des Ziehens wird das Plug-in nicht aufgerufen.
//!
//! Loslassen legt `drag-finished(ids, dx, dy)` in die `outbox`; der Versatz bleibt bis zur
//! Zustellung im selben Bild gezeichnet, danach leert [`crate::plugin_canvas::deliver`] das
//! Ziehen: Hat das Plug-in neu geschrieben, zeigt der Speicher den neuen Stand, sonst springt die
//! Auswahl zurück. Esc, Rechtsklick, ein Befehl, Rückgängig und ein Tab-Wechsel brechen ab, ohne
//! etwas zu melden ([`CanvasViewState::cancel_drag`]).

use super::index::select_bounds;
use super::mesh;
use super::snap::{self, SnapExclude, SnapSettings};
use super::store::CanvasStore;
use super::tool::CanvasViewState;
use egui::{Mesh, Painter, Pos2, Rect};
use planora_plugin_api::draw::Geometry;
use planora_plugin_host::runtime::SnapKind;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// Ein laufendes Ziehen in Weltmaß (mm).
#[derive(Clone, Debug, PartialEq)]
pub struct Drag {
    /// Die gezogenen Elemente (die Auswahl beim Beginn).
    pub ids: Vec<u64>,
    /// Der Druckpunkt.
    pub start: [f64; 2],
    /// Der Versatz seit dem Druck.
    pub offset: [f64; 2],
    /// Der Punkt der gezogenen Elemente, der fängt.
    pub anchor: [f64; 2],
    /// Wie der versetzte Anker gefangen ist (für die Fangmarke).
    pub snap: SnapKind,
    /// Die eigenen Fangpunkte der gezogenen Elemente (und der Zieh-Ebene): Sie fangen nicht,
    /// sonst klebte das Ziehen in 8 px um die Ausgangslage fest. Neu bestimmt, wenn sich der
    /// Speicher während des Ziehens ändert ([`CanvasViewState::drag_frame`]).
    pub exclude: Arc<SnapExclude>,
}

impl Drag {
    /// Beginnt ein Ziehen der Elemente `ids` am Druckpunkt `start` mit dem Ankerpunkt `anchor`.
    pub fn begin(ids: Vec<u64>, start: [f64; 2], anchor: [f64; 2]) -> Drag {
        Drag {
            ids,
            start,
            offset: [0.0, 0.0],
            anchor,
            snap: SnapKind::None,
            exclude: Arc::default(),
        }
    }

    /// Dasselbe Ziehen, ohne die Fangpunkte `exclude`.
    pub fn excluding(mut self, exclude: SnapExclude) -> Drag {
        self.exclude = Arc::new(exclude);
        self
    }

    /// Das Ziehen mit dem Zeiger am Weltpunkt `p`: der Versatz so, dass der Anker fängt.
    pub fn moved_to(
        &self,
        p: [f64; 2],
        store: &CanvasStore,
        grid_mm: f64,
        tol_mm: f64,
        s: SnapSettings,
    ) -> Drag {
        let target = [
            self.anchor[0] + p[0] - self.start[0],
            self.anchor[1] + p[1] - self.start[1],
        ];
        let (q, kind) = snap::snap_excluding(target, store, grid_mm, tol_mm, s, &self.exclude);
        Drag {
            ids: self.ids.clone(),
            start: self.start,
            offset: [q[0] - self.anchor[0], q[1] - self.anchor[1]],
            anchor: self.anchor,
            snap: kind,
            exclude: self.exclude.clone(),
        }
    }
}

/// Die Netze eines Ziehens, bei Beginn gebaut (siehe [`mesh::drag_meshes`]) und neu nur, wenn
/// sich Maßstab oder Speicher ändern.
#[derive(Debug)]
pub struct DragMesh {
    /// Was im Netz steht: die Auswahl, dann die Zieh-Ebene des Plug-ins.
    pub ids: Vec<u64>,
    pub moved: Arc<Mesh>,
    pub dim: Arc<Mesh>,
    pub origin: [f64; 2],
    pub built_px_per_mm: f32,
    /// Die Revision des Speichers beim Bau.
    pub built_revision: u64,
}

/// Die Eckpunkte eines Elements (Fangpunkte der Form).
fn corners(g: &Geometry, out: &mut Vec<[f64; 2]>) {
    match g {
        Geometry::Line { a, b } => out.extend([*a, *b]),
        Geometry::Polyline { points, .. } => out.extend(points),
        Geometry::Arc {
            center,
            radius,
            start_deg,
            end_deg,
        } => {
            out.push(*center);
            for d in [start_deg, end_deg] {
                let (s, c) = d.to_radians().sin_cos();
                out.push([center[0] + radius * c, center[1] + radius * s]);
            }
        }
        Geometry::Circle { center, .. } => out.push(*center),
        Geometry::Area { outer, holes } => {
            out.extend(outer);
            out.extend(holes.iter().flatten());
        }
        Geometry::Text { at, .. } => out.push(*at),
        Geometry::Image { min, size, .. } => out.extend([
            *min,
            [min[0] + size[0], min[1]],
            [min[0] + size[0], min[1] + size[1]],
            [min[0], min[1] + size[1]],
        ]),
    }
}

/// So nah (mm) muss ein Fangpunkt an einem Eckpunkt liegen, damit er zum Element gehört.
const OWN_SNAP_EPS_MM: f64 = 1e-6;

/// Die eigenen Fangpunkte der Elemente `ids`: die Fangpunkte ihrer Ebene, die auf einem ihrer
/// Eckpunkte liegen (höchstens [`OWN_SNAP_EPS_MM`] entfernt). Fangpunkte tragen im Vertrag keine
/// Kennung des Elements; die Ebene ordnet sie zu. Ein Fangpunkt einer anderen Ebene an derselben
/// Stelle gehört nicht dazu und fängt weiter.
pub fn own_snap_points(store: &CanvasStore, ids: &[u64]) -> SnapExclude {
    let cell = |v: f64| (v / OWN_SNAP_EPS_MM).round() as i64;
    let mut keys: HashMap<&str, HashSet<(i64, i64)>> = HashMap::new();
    let mut pts = Vec::new();
    for id in ids {
        if let Some((l, e)) = store.element(*id) {
            pts.clear();
            corners(&e.geometry, &mut pts);
            keys.entry(l.info.id.as_str())
                .or_default()
                .extend(pts.iter().map(|p| (cell(p[0]), cell(p[1]))));
        }
    }
    let mut out = SnapExclude::new();
    for (layer, snap) in store.snap_layers() {
        let Some(keys) = keys.get(layer) else {
            continue;
        };
        for &q in snap {
            let (x, y) = (cell(q[0]), cell(q[1]));
            // Auch die Nachbarzellen: ein Rundungsfehler an der Zellgrenze trennt sonst Gleiches.
            let near = (-1..=1).any(|dx| (-1..=1).any(|dy| keys.contains(&(x + dx, y + dy))));
            if near {
                out.insert(layer, q);
            }
        }
    }
    out
}

/// Der Ankerpunkt: der nächste Eckpunkt der Elemente `ids` höchstens `tol_mm` vom Druckpunkt
/// `start`, sonst `start`.
pub fn anchor_of(store: &CanvasStore, ids: &[u64], start: [f64; 2], tol_mm: f64) -> [f64; 2] {
    let tol2 = tol_mm.max(0.0).powi(2);
    let mut best: Option<(f64, [f64; 2])> = None;
    let mut pts = Vec::new();
    for id in ids {
        let Some((_, e)) = store.element(*id) else {
            continue;
        };
        // Nur Elemente in Reichweite ansehen.
        let b = select_bounds(e);
        let near = start[0] >= b[0][0] - tol_mm
            && start[0] <= b[1][0] + tol_mm
            && start[1] >= b[0][1] - tol_mm
            && start[1] <= b[1][1] + tol_mm;
        if !near {
            continue;
        }
        pts.clear();
        corners(&e.geometry, &mut pts);
        for q in &pts {
            let d2 = (q[0] - start[0]).powi(2) + (q[1] - start[1]).powi(2);
            if d2 <= tol2 && best.is_none_or(|(bd, _)| d2 < bd) {
                best = Some((d2, *q));
            }
        }
    }
    best.map_or(start, |(_, q)| q)
}

impl CanvasViewState {
    /// Die Fangtoleranz der Ansicht in mm (8 Bildpunkte wie in der Skizze).
    pub fn snap_tol_mm(&self) -> f64 {
        f64::from(crate::sketch_view::PICK_RADIUS_PX) / f64::from(self.xform.px_per_mm)
    }

    /// Beginnt das Ziehen der Elemente `ids` am Druckpunkt `start` (Welt): Anker bestimmen und
    /// das Netz der Auswahl samt Zieh-Ebene bauen.
    pub fn begin_drag(&mut self, store: &CanvasStore, ids: Vec<u64>, start: [f64; 2]) {
        let anchor = anchor_of(store, &ids, start, self.snap_tol_mm());
        self.drag = Some(Drag::begin(ids, start, anchor));
        self.rebuild_drag(store);
        self.drag_sent = false;
        self.drag_press = None;
        self.boxing = None;
    }

    /// Baut Netz und eigene Fangpunkte des laufenden Ziehens zum jetzigen Maßstab und Speicher.
    fn rebuild_drag(&mut self, store: &CanvasStore) {
        let Some(d) = &mut self.drag else {
            return;
        };
        let own: HashSet<u64> = d.ids.iter().copied().collect();
        let mut all = d.ids.clone();
        all.extend(store.drag_layer.iter().filter(|id| !own.contains(id)));
        d.exclude = Arc::new(own_snap_points(store, &all));
        let (moved, dim) = mesh::drag_meshes(store, &all, &d.ids, &self.xform, self.cache.dark());
        self.drag_mesh = Some(DragMesh {
            ids: all,
            moved: Arc::new(moved),
            dim: Arc::new(dim),
            origin: self.xform.center_mm,
            built_px_per_mm: self.xform.px_per_mm,
            built_revision: store.revision,
        });
    }

    /// Der Zeiger am Weltpunkt `p` (Welt) zieht weiter; nach dem Loslassen nicht mehr.
    pub fn drag_to(&mut self, store: &CanvasStore, p: [f64; 2]) {
        if self.drag_sent {
            return;
        }
        let tol = self.snap_tol_mm();
        if let Some(d) = &self.drag {
            self.drag = Some(d.moved_to(p, store, store.grid_mm, tol, self.snap));
        }
    }

    /// Ein Bild des Ziehens (Programmseite): Fangen und Versatz zum Zeiger `pointer`
    /// (Bildschirm), dann die gedämpften Originale, das versetzte Netz und die Fangmarke. Ruft das
    /// Plug-in nicht auf; ohne Ziehen tut es nichts.
    pub fn drag_frame(
        &mut self,
        painter: &Painter,
        store: &CanvasStore,
        rect: Rect,
        pointer: Pos2,
    ) {
        if self.drag.is_none() {
            return;
        }
        // Zoom (`view-changed`) oder eine Änderung des Speichers während des Ziehens: Netz und
        // eigene Fangpunkte neu (Strichbreiten in Bildschirmpunkten, Rundungen, Zieh-Ebene).
        let stale = self.drag_mesh.as_ref().is_none_or(|m| {
            m.built_px_per_mm != self.xform.px_per_mm || m.built_revision != store.revision
        });
        if stale && !self.drag_sent {
            self.rebuild_drag(store);
        }
        let p = self.xform.to_world(rect, pointer);
        self.drag_to(store, p);
        let (Some(d), Some(m)) = (&self.drag, &self.drag_mesh) else {
            return;
        };
        let x = &self.xform;
        if !m.dim.is_empty() {
            let tst = x.to_tst(rect, m.origin, m.built_px_per_mm);
            mesh::add_transformed(painter, rect, m.dim.clone(), tst);
        }
        if !m.moved.is_empty() {
            let o = [m.origin[0] + d.offset[0], m.origin[1] + d.offset[1]];
            let tst = x.to_tst(rect, o, m.built_px_per_mm);
            mesh::add_transformed(painter, rect, m.moved.clone(), tst);
        }
        if !self.drag_sent {
            let at = [d.anchor[0] + d.offset[0], d.anchor[1] + d.offset[1]];
            snap::paint_mark(painter, x.to_screen(rect, at), d.snap, self.cache.dark());
        }
    }

    /// Ein Ziehen läuft (begonnen und noch nicht losgelassen) oder ein Druck auf die Auswahl
    /// wartet auf die Ziehschwelle.
    pub fn drag_active(&self) -> bool {
        (self.drag.is_some() && !self.drag_sent) || self.drag_press.is_some()
    }

    /// Bricht ein laufendes Ziehen ab, ohne etwas zu melden; ein schon gemeldetes (losgelassenes)
    /// bleibt bis zur Zustellung stehen. `true`, wenn etwas abgebrochen wurde.
    pub fn cancel_drag(&mut self) -> bool {
        if !self.drag_active() {
            return false;
        }
        self.drag_press = None;
        self.drag = None;
        self.drag_mesh = None;
        true
    }

    /// Nach der Zustellung von `drag-finished`: Netz und Versatz entfallen.
    pub fn finish_drag(&mut self) {
        self.drag = None;
        self.drag_mesh = None;
        self.drag_sent = false;
    }
}
