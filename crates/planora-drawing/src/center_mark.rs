//! Mittelpunktmarken, die der Benutzer einzeln setzt (O-A9): Kreuz im Mittelpunkt eines runden
//! Bezugs, gebunden an eine Ansicht. Die automatischen Achsenkreuze einer Ansicht stehen in
//! [`crate::centerline`].

use crate::annotate::{CENTER_OVERSHOOT, Mark, MarkKind};
use crate::centerline::CenterLine;
use crate::dimension::{Anchor, GeoRef};
use crate::model::{Drawing, ViewId};
use crate::sheet::SheetTransform;
use planora_math::DVec2;

/// Höchstzahl der Mittelpunktmarken einer Zeichnung.
pub const MAX_CENTER_MARKS: usize = 500;

/// Kürzester Arm eines Kreuzes auf dem Blatt (mm).
pub const MIN_ARM_MM: f64 = 1.0;

/// Richtungen der vier Arme in der Reihenfolge von [`CenterMark::over`].
pub const ARMS: [DVec2; 4] = [
    DVec2::new(1.0, 0.0),
    DVec2::new(0.0, 1.0),
    DVec2::new(-1.0, 0.0),
    DVec2::new(0.0, -1.0),
];

/// Kennung einer Mittelpunktmarke innerhalb einer Zeichnung.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CenterMarkId(pub u64);

/// Eine Mittelpunktmarke der Ansicht `view` am runden Bezug `geo` (wie beim Radiusmaß).
#[derive(Clone, Debug, PartialEq)]
pub struct CenterMark {
    pub id: CenterMarkId,
    pub view: ViewId,
    pub geo: GeoRef,
    /// Überstand je Arm (rechts, oben, links, unten) in Blatt-mm: beim vollen Kreis über den Rand
    /// hinaus (auch negativ), beim Bogen ab dem Mittelpunkt.
    pub over: [f64; 4],
}

impl CenterMark {
    /// Überstand einer neuen Marke: wie die automatischen Achsenkreuze.
    pub const DEFAULT_OVER: [f64; 4] = [CENTER_OVERSHOOT; 4];
}

/// Mittelpunkt und Maß eines aufgelösten Bezugs in Ansichtskoordinaten; `full`: voller Kreis.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MarkSpot {
    pub center: DVec2,
    pub radius: f64,
    pub full: bool,
}

impl MarkSpot {
    /// Aus dem Anker eines Radiusmaßes; `None` bei jedem anderen Anker.
    pub fn of(anchor: &Anchor) -> Option<MarkSpot> {
        match anchor {
            Anchor::Round {
                center,
                radius,
                arc,
            } => Some(MarkSpot {
                center: *center,
                radius: *radius,
                full: arc.is_none(),
            }),
            _ => None,
        }
    }

    /// Länge der Arme vor dem Überstand auf dem Blatt (mm).
    pub fn base(&self, xf: &SheetTransform) -> f64 {
        if self.full {
            self.radius * xf.scale
        } else {
            0.0
        }
    }

    /// Enden der vier Arme auf dem Blatt (Reihenfolge [`ARMS`]).
    pub fn ends(&self, over: &[f64; 4], xf: &SheetTransform) -> [DVec2; 4] {
        let c = xf.apply(self.center);
        let base = self.base(xf);
        std::array::from_fn(|i| c + ARMS[i] * (base + over[i]).max(MIN_ARM_MM))
    }

    /// Liegt die automatische Mittellinie `line` als Durchmesser dieses Kreises? Dann ersetzt
    /// die Marke sie.
    pub fn covers(&self, line: &CenterLine) -> bool {
        let tol = 1e-6 * (1.0 + self.radius);
        self.full
            && (line.a.distance(self.center) - self.radius).abs() < tol
            && ((line.a + line.b) / 2.0).distance(self.center) < tol
    }
}

/// Die zwei Linien einer Marke auf dem Blatt; nicht endliche Lagen ergeben nichts.
pub fn layout_center_mark(spot: &MarkSpot, over: &[f64; 4], xf: &SheetTransform) -> Vec<Mark> {
    let [r, t, l, b] = spot.ends(over, xf);
    if ![r, t, l, b].iter().all(|p| p.is_finite()) {
        return Vec::new();
    }
    let line = |a, b| Mark::Line {
        a,
        b,
        kind: MarkKind::CenterLine,
    };
    vec![line(l, r), line(b, t)]
}

impl Drawing {
    /// Setzt eine Mittelpunktmarke mit dem Vorgabeüberstand.
    pub fn add_center_mark(&mut self, view: ViewId, geo: GeoRef) -> CenterMarkId {
        let id = CenterMarkId(self.next_center_mark);
        self.next_center_mark += 1;
        self.center_marks.push(CenterMark {
            id,
            view,
            geo,
            over: CenterMark::DEFAULT_OVER,
        });
        id
    }

    /// Sucht eine Mittelpunktmarke.
    pub fn center_mark(&self, id: CenterMarkId) -> Option<&CenterMark> {
        self.center_marks.iter().find(|m| m.id == id)
    }

    /// Entfernt eine Mittelpunktmarke; `false`, wenn es die Kennung nicht gibt.
    pub fn remove_center_mark(&mut self, id: CenterMarkId) -> bool {
        let before = self.center_marks.len();
        self.center_marks.retain(|m| m.id != id);
        self.center_marks.len() != before
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::centerline::CenterSource;

    const XF: SheetTransform = SheetTransform {
        scale: 2.0,
        tx: 100.0,
        ty: 50.0,
        bbox_center: DVec2::new(1.0, 0.0),
    };

    #[test]
    fn full_circles_reach_over_the_rim_and_arcs_get_a_small_cross() {
        let mut s = MarkSpot {
            center: DVec2::new(6.0, 5.0),
            radius: 4.0,
            full: true,
        };
        let over = [3.0, 4.0, 5.0, -100.0];
        let c = DVec2::new(110.0, 60.0);
        let at = |x, y| c + DVec2::new(x, y);
        let want = [
            at(11.0, 0.0),
            at(0.0, 12.0),
            at(-13.0, 0.0),
            at(0.0, -MIN_ARM_MM),
        ];
        assert_eq!(s.ends(&over, &XF), want);
        s.full = false;
        let ends = s.ends(&CenterMark::DEFAULT_OVER, &XF);
        assert_eq!(ends[0], at(CENTER_OVERSHOOT, 0.0));
        assert_eq!(layout_center_mark(&s, &over, &XF).len(), 2);
    }

    #[test]
    fn only_the_own_diameter_is_covered() {
        let s = MarkSpot {
            center: DVec2::new(6.0, 5.0),
            radius: 4.0,
            full: true,
        };
        let line = |x0: f64, x1: f64| CenterLine {
            a: DVec2::new(x0, 5.0),
            b: DVec2::new(x1, 5.0),
            source: CenterSource::Circle { body: 0, edge: 0 },
        };
        assert!(s.covers(&line(2.0, 10.0)));
        assert!(!s.covers(&line(1.0, 11.0)) && !s.covers(&line(3.0, 11.0)));
        assert!(!MarkSpot { full: false, ..s }.covers(&line(2.0, 10.0)));
    }
}
