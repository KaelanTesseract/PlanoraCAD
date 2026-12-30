//! Gemeinsamer Zustand mehrerer Griffe eines Fensters („Extrudieren“, „Drehen“, „Bohrung“): welcher
//! „heiß“ ist, welcher gezogen wird, der neueste Wert und der Abbruch. Form der Griffe und Bedeutung
//! der Werte liegen in den Modulen der Fenster, Zugmathematik und Zeichnen im Ebenen-Griff
//! ([`crate::plane_grip`]).

use crate::plane_grip::{GripDrag, GripShape, Map, PlaneGrip, nearest};
use crate::state::AppState;
use egui::{PointerButton, Pos2, Rect};
use planora_math::DVec3;

/// Zeiger und Tasten eines Bildes.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pointer {
    pub down: bool,
    pub pressed: bool,
    pub pos: Option<Pos2>,
    /// Rechte Maustaste in diesem Bild gedrückt.
    pub secondary: bool,
    /// Esc in diesem Bild. Es zählt nur, solange ein Griff zieht: Der Zug hat die Maus, Esc gehört
    /// ihm auch, wenn noch ein Zahlenfeld die Tastatur hält.
    pub esc: bool,
}

impl Pointer {
    /// Zeiger und Tasten dieses Bildes aus egui.
    pub(crate) fn read(ui: &egui::Ui) -> Pointer {
        ui.input(|i| Pointer {
            down: i.pointer.primary_down(),
            pressed: i.pointer.primary_pressed(),
            pos: i.pointer.latest_pos(),
            secondary: i.pointer.button_pressed(PointerButton::Secondary),
            esc: i.key_pressed(egui::Key::Escape),
        })
    }
}

/// `N` Griffe zur Lage `spec` und ihr Zustand zwischen den Bildern; ein gezogener Wert ist ein `M`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GripSet<S, M, const N: usize> {
    pub spec: S,
    grips: [Option<PlaneGrip>; N],
    /// Neuester gezogener Wert, den das Fenster noch nicht abgeholt hat.
    pending: Option<M>,
    /// Ein Zug wurde mit Esc oder Rechtsklick abgebrochen (das Fenster stellt das Feld zurück).
    cancelled: bool,
}

impl<S, M: Copy, const N: usize> GripSet<S, M, N> {
    /// Griffe zur Lage `spec` mit den Formen `shapes`; Zug und Zeigerzustand der Griffe bleiben,
    /// die schon da waren.
    pub(crate) fn with_shapes(
        old: Option<&Self>,
        spec: S,
        shapes: [Option<GripShape>; N],
    ) -> GripSet<S, M, N> {
        let prev = old.map_or([None; N], |o| o.grips);
        let grip = |i: usize| shapes[i].map(|s| PlaneGrip::follow(prev[i], s));
        GripSet {
            spec,
            grips: std::array::from_fn(grip),
            pending: old.and_then(|o| o.pending),
            cancelled: old.is_some_and(|o| o.cancelled),
        }
    }

    /// Nimmt ein Griff den Zeiger (unter dem Zeiger oder im Zug)?
    pub fn busy(&self) -> bool {
        self.grips.iter().flatten().any(PlaneGrip::busy)
    }

    /// Der Griff, der gerade gezogen wird.
    pub fn drag_index(&self) -> Option<usize> {
        self.grips
            .iter()
            .position(|g| g.is_some_and(|g| g.drag.is_some()))
    }

    /// Zieht gerade ein Griff?
    pub fn dragging(&self) -> bool {
        self.drag_index().is_some()
    }

    /// Hat Esc in diesem Bild nur einen Zug abgebrochen (das Fenster schließt darauf nicht)?
    pub fn esc_taken(&self) -> bool {
        self.grips.iter().flatten().any(|g| g.esc_taken)
    }

    /// Holt den neuesten gezogenen Wert ab.
    pub fn take_move(&mut self) -> Option<M> {
        self.pending.take()
    }

    /// Holt ab, ob ein Zug abgebrochen wurde.
    pub fn take_cancel(&mut self) -> bool {
        std::mem::take(&mut self.cancelled)
    }

    /// Der Griff `i`, soweit es ihn gibt.
    pub fn grip(&self, i: usize) -> Option<PlaneGrip> {
        self.grips.get(i).copied().flatten()
    }

    /// Setzt die Form jedes vorhandenen Griffs neu, soweit `shape` eine liefert.
    pub(crate) fn reshape(&mut self, shape: impl Fn(&S, usize) -> Option<GripShape>) {
        for (i, g) in self.grips.iter_mut().enumerate() {
            if let Some(g) = g
                && let Some(s) = shape(&self.spec, i)
            {
                g.shape = s;
            }
        }
    }

    /// Ein Bild der Griffe: Zieht einer, gilt nur er; sonst ist nur der Griff unter dem Zeiger
    /// `hover` „heiß“. `start` liefert den Weltpunkt, an dem ein Zug beginnt, `value` den gezogenen
    /// Wert und `found` dessen Bedeutung. Der Wert geht zugleich an [`GripSet::take_move`]; ein
    /// Abbruch (Esc, Rechtsklick) an [`GripSet::take_cancel`].
    pub(crate) fn step(
        &mut self,
        map: &Map,
        hover: Option<Pos2>,
        p: Pointer,
        start: impl Fn(&S, usize, GripShape, Pos2) -> Option<DVec3>,
        value: impl Fn(&S, usize, GripDrag, Pos2) -> Option<f64>,
        found: impl Fn(&S, usize, GripDrag, f64) -> M,
    ) -> Option<M> {
        let Some(i) = self.drag_index() else {
            let near = hover.and_then(|q| nearest(map, &self.grips, q));
            for (j, g) in self.grips.iter_mut().enumerate() {
                let Some(g) = g else { continue };
                g.hot = near == Some(j);
                if g.hot
                    && p.pressed
                    && let Some(at) = hover.and_then(|q| start(&self.spec, j, g.shape, q))
                {
                    g.drag = Some(GripDrag {
                        start_value: g.shape.value(),
                        start: at,
                        shape: g.shape,
                    });
                }
            }
            return None;
        };
        // Die anderen Griffe warten, solange einer zieht.
        for (j, g) in self.grips.iter_mut().enumerate() {
            if let Some(g) = g
                && j != i
            {
                g.hot = false;
            }
        }
        let g = self.grips[i].as_mut()?;
        let d = g.drag?;
        if p.secondary || p.esc {
            // Wie beim Ebenen-Griff: Esc oder Rechtsklick nimmt nur den Zug zurück.
            g.drag = None;
            g.moved = None;
            g.esc_taken = p.esc;
            self.cancelled = true;
            self.pending = None;
            return None;
        }
        if !p.down {
            g.drag = None;
            return None;
        }
        // Ein bloßer Klick ändert nichts: erst eine Bewegung setzt den Wert.
        let v = p
            .pos
            .and_then(|q| value(&self.spec, i, d, q))
            .filter(|v| v.is_finite() && (v - d.start_value).abs() > 1e-9)?;
        let m = found(&self.spec, i, d, v);
        self.pending = Some(m);
        Some(m)
    }
}

/// Zeichnet beim Ziehen die Zahl `text` neben den Zeiger. Farben wie beim Maßtext (Theme), damit sie
/// in hell und dunkel lesbar bleibt.
pub(crate) fn paint_value(painter: &egui::Painter, state: &AppState, text: String) {
    let Some(p) = painter.ctx().input(|i| i.pointer.latest_pos()) else {
        return;
    };
    let col = crate::theme::sketch_colors(state.dark);
    let galley = painter.layout_no_wrap(text, egui::FontId::proportional(14.0), col.text);
    let at = p + egui::vec2(16.0, -26.0);
    let bg = Rect::from_min_size(at, galley.size()).expand(4.0);
    painter.rect_filled(bg, 4.0, col.label_bg);
    painter.galley(at, galley, col.text);
}
