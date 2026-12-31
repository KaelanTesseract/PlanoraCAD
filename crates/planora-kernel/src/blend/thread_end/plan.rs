//! Netz der Flächen an der Stirn: welche Teile des Umrisses wo aneinanderstoßen.
//!
//! Schräge Schnitte rund um die Achse zeigen je eine Folge von Teilen zwischen Stirn und unterem
//! Rand. Wo sich die Folge ändert, liegt eine Ecke; sie wird als Schnitt dreier Teile genau
//! bestimmt. Die Schnitte laufen gegen die Drehung der Gänge, darum kreuzt jede Grenze sie nur
//! einmal.

use super::shape::{Part, Shape};
use planora_math::TAU;

/// Schnitte je Umdrehung.
const COLUMNS: usize = 240;
/// Proben je Schnitt im Bereich der Streifen und darunter.
const FINE: usize = 100;
const COARSE: usize = 30;
/// Abstand der Proben neben festen Grenzen, als Anteil ihrer Tiefe.
const BESIDE: f64 = 1e-9;
/// So oft wird zwischen zwei Schnitten halbiert, bis nur noch eine Ecke dazwischenliegt.
const HALVINGS: usize = 36;
/// So genau wird in einem Schnitt der Wechsel zweier Teile eingegrenzt, als Anteil der Tiefe.
const THIN: f64 = 1e-13;
const STEPS: usize = 60;
/// Schrittweite der Ableitungen.
const STEP: f64 = 1e-6;
/// So genau müssen alle drei Teile an einer Ecke übereinstimmen (mm).
const AGREE: f64 = 1e-8;

#[derive(Clone, Copy, Debug)]
pub(super) struct Point {
    pub phi: f64,
    pub w: f64,
}

/// Grenze zweier Teile von links nach rechts, `parts[0]` liegt näher an der Stirn.
#[derive(Clone, Debug)]
pub(super) struct Border {
    pub parts: [Part; 2],
    pub ends: [Point; 2],
    pub corners: [usize; 2],
    pub regions: [usize; 2],
}

/// Alle Ecken, Grenzen und Bereiche. Ein Bereich ist eine zusammenhängende Fläche.
#[derive(Debug, Default)]
pub(super) struct Plan {
    pub corners: Vec<Corner>,
    pub borders: Vec<Border>,
    pub regions: Vec<Part>,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Corner {
    pub at: Point,
    pub s: f64,
}

/// Teile eines Schnitts mit der Stelle, an der jeder beginnt.
#[derive(Clone, Debug)]
struct Column {
    parts: Vec<Part>,
    from: Vec<f64>,
}

/// Was sich zwischen zwei Schnitten ändert.
#[derive(Clone, Copy, Debug)]
enum Change {
    /// Der Teil an dieser Stelle endet bzw. beginnt.
    One(usize),
    /// Mitten in einem Teil enden bzw. beginnen zwei andere.
    Two(usize),
    /// Ein Teil löst den anderen ab: Hier kreuzt eine Kante des Gewindes eine Abschnittsgrenze.
    Swap(usize),
}

struct Event {
    at: Point,
    s: f64,
    change: Change,
    after: Vec<Part>,
    /// Kommt etwas dazu?
    more: bool,
}

struct Planner<'a> {
    shape: &'a Shape,
    /// Winkel je Tiefe, um den die Schnitte zurückweichen.
    lean: f64,
    probes: Vec<f64>,
}

/// Baut das Netz. `None`: Es hat eine Gestalt, die hier nicht vorgesehen ist.
pub(super) fn plan(shape: &Shape, fine_to: f64) -> Option<Plan> {
    let fine = (0..FINE).map(|k| fine_to * (k as f64 + 0.5) / FINE as f64);
    let rest = shape.floor - fine_to;
    let coarse = (0..COARSE).map(|k| fine_to + rest * (k as f64 + 0.5) / COARSE as f64);
    // Dicht an festen Grenzen zeigen Proben beiderseits auch hauchdünne Teile.
    let levels = shape.bands.iter().chain([&shape.floor]);
    let beside = levels.flat_map(|w| [w * (1.0 - BESIDE), w * (1.0 + BESIDE)]);
    let mut probes: Vec<f64> = fine.chain(coarse).chain(beside).collect();
    probes.retain(|w| *w < shape.floor);
    probes.sort_by(f64::total_cmp);
    let planner = Planner {
        shape,
        lean: 0.7 * shape.turn,
        probes,
    };
    planner.build()
}

impl Planner<'_> {
    fn point(&self, x: f64, w: f64) -> Point {
        Point {
            phi: x - self.lean * self.shape.depth(w),
            w,
        }
    }

    fn column(&self, x: f64) -> Column {
        let mut out = Column {
            parts: vec![Part::Plane],
            from: vec![0.0],
        };
        let part = |w: f64| {
            let at = self.point(x, w);
            self.shape.top(at.phi, at.w).0
        };
        let (mut above, mut last) = (0.0, Part::Plane);
        for w in &self.probes {
            let here = part(*w);
            // Zwischen zwei Proben können weitere, hauchdünne Teile liegen: Jeder Wechsel wird
            // eingegrenzt, und was dahinter kommt, ist der nächste Teil.
            while last != here {
                let (mut from, mut to, mut next) = (above, *w, here);
                while to - from > THIN * self.shape.floor {
                    let middle = 0.5 * (from + to);
                    let seen = part(middle);
                    if seen == last {
                        from = middle;
                    } else {
                        (to, next) = (middle, seen);
                    }
                }
                out.parts.push(next);
                out.from.push(to);
                (above, last) = (to, next);
            }
            above = *w;
        }
        out.parts.push(Part::Floor);
        out.from.push(self.shape.floor);
        out
    }

    fn events(&self, a: (f64, &Column), b: (f64, &Column), left: usize) -> Option<Vec<Event>> {
        if a.1.parts == b.1.parts {
            return Some(Vec::new());
        }
        if let Some((change, more)) = change(&a.1.parts, &b.1.parts) {
            let full = if more { b } else { a };
            if let Some((at, s)) = self.corner(full, change) {
                return Some(vec![Event {
                    at,
                    s,
                    change,
                    after: b.1.parts.clone(),
                    more,
                }]);
            }
        }
        if left == 0 {
            return None;
        }
        let middle = 0.5 * (a.0 + b.0);
        let column = self.column(middle);
        let mut out = self.events(a, (middle, &column), left - 1)?;
        out.extend(self.events((middle, &column), b, left - 1)?);
        Some(out)
    }

    /// Ecke, an der die drei Teile zusammenstoßen.
    fn corner(&self, (x, column): (f64, &Column), change: Change) -> Option<(Point, f64)> {
        let (i, trio) = match change {
            Change::One(i) => (i, [i - 1, i, i + 1]),
            Change::Two(i) | Change::Swap(i) => (i, [i - 1, i, i + 1]),
        };
        let parts = trio.map(|k| column.parts[k]);
        let next = column.from.get(i + 1).copied().unwrap_or(self.shape.floor);
        let at = self.point(x, 0.5 * (column.from[i] + next));
        let at = self.solve(parts, at)?;
        let (_, s) = self.shape.top(at.phi, at.w);
        for part in parts {
            if let Some(own) = self.shape.value(part, at.phi, at.w)
                && (own - s).abs() > AGREE
            {
                return None;
            }
        }
        let far =
            (at.phi + self.lean * self.shape.depth(at.w) - x).abs() > 4.0 * TAU / COLUMNS as f64;
        (!far && at.w > -AGREE && at.w < self.shape.floor + AGREE).then_some((at, s))
    }

    /// Newton für die beiden Grenzen der drei Teile.
    fn solve(&self, [a, b, c]: [Part; 3], mut at: Point) -> Option<Point> {
        // An Stirn und unterem Rand steht der Laufwert fest.
        let fixed = [a, b, c].iter().find_map(|p| match p {
            Part::Plane => Some(0.0),
            Part::Floor => Some(self.shape.floor),
            _ => None,
        });
        let others: Vec<Part> = [a, b, c]
            .into_iter()
            .filter(|p| !matches!(p, Part::Plane | Part::Floor))
            .collect();
        if let Some(w) = fixed {
            at.w = w;
        }
        let shape = self.shape;
        for _ in 0..STEPS {
            let Point { phi, w } = at;
            let f = |i: Part, j: Part, phi: f64, w: f64| shape.gap(i, j, phi, w);
            let g = |i: Part, j: Part| {
                Some([
                    f(i, j, phi, w)?,
                    (f(i, j, phi + STEP, w)? - f(i, j, phi - STEP, w)?) / (2.0 * STEP),
                    (f(i, j, phi, w + STEP)? - f(i, j, phi, w - STEP)?) / (2.0 * STEP),
                ])
            };
            let step = if fixed.is_some() {
                let [v, p, _] = g(*others.first()?, *others.get(1)?)?;
                [-v / p, 0.0]
            } else {
                let ([v0, p0, w0], [v1, p1, w1]) = (g(a, b)?, g(b, c)?);
                let det = p0 * w1 - p1 * w0;
                [(v1 * w0 - v0 * w1) / det, (v0 * p1 - v1 * p0) / det]
            };
            if !step.iter().all(|s| s.is_finite()) {
                return None;
            }
            let long = step[0].abs().max(step[1].abs());
            let damp = (0.2 / long).min(1.0);
            at.phi += damp * step[0];
            at.w = (at.w + damp * step[1]).clamp(0.0, shape.floor);
            if long < 1e-13 {
                return Some(at);
            }
        }
        // Der Rest ist Rundungsrauschen; die Probe an der Ecke entscheidet.
        Some(at)
    }

    fn build(&self) -> Option<Plan> {
        let width = TAU / COLUMNS as f64;
        // Ein Anfang, der auf keiner Ecke liegt.
        let begin = 0.317 * width;
        let first = self.column(begin);
        let mut events = Vec::new();
        let mut last = (begin, first.clone());
        for k in 1..=COLUMNS {
            let x = begin + k as f64 * width;
            let column = self.column(x);
            events.extend(self.events((last.0, &last.1), (x, &column), HALVINGS)?);
            last = (x, column);
        }
        let turned: Vec<Part> = first.parts.iter().map(|p| p.next_turn()).collect();
        if turned != last.1.parts {
            return None;
        }
        Weaver::new(first.parts).weave(events)
    }
}

fn change(a: &[Part], b: &[Part]) -> Option<(Change, bool)> {
    let (long, short, more) = if b.len() > a.len() {
        (b, a, true)
    } else {
        (a, b, false)
    };
    let same = long.iter().zip(short).take_while(|(x, y)| x == y).count();
    match long.len() - short.len() {
        1 => {
            let fits = long[same + 1..] == short[same..];
            let apart = same > 0 && same + 1 < long.len() && long[same - 1] != long[same + 1];
            (fits && apart).then_some((Change::One(same), more))
        }
        3 => {
            // `i` gegen `i a b i`.
            let fits =
                same > 0 && long[same + 2] == long[same - 1] && long[same + 3..] == short[same..];
            fits.then_some((Change::Two(same), more))
        }
        0 => {
            let (x, y) = (*a.get(same)?, *b.get(same)?);
            let (above, below) = (*a.get(same.checked_sub(1)?)?, *a.get(same + 1)?);
            let crossed = (above.same_face(x) && y.same_face(below))
                || (above.same_face(y) && x.same_face(below));
            (crossed && a[same + 1..] == b[same + 1..]).then_some((Change::Swap(same), false))
        }
        _ => None,
    }
}

/// Offene Grenze: ihr linkes Ende, falls schon bekannt.
#[derive(Clone, Copy, Debug)]
struct Open {
    left: Option<usize>,
    id: usize,
}

struct Weaver {
    parts: Vec<Part>,
    regions: Vec<usize>,
    open: Vec<Open>,
    /// Zusammengehörige Bereiche.
    parent: Vec<usize>,
    names: Vec<Part>,
    corners: Vec<Corner>,
    done: Vec<Border>,
    /// Rechte Enden der Grenzen, die schon am ersten Schnitt offen waren.
    wrapped: Vec<Option<(usize, [usize; 2])>>,
}

impl Weaver {
    fn new(parts: Vec<Part>) -> Weaver {
        let n = parts.len();
        Weaver {
            regions: (0..n).collect(),
            open: (0..n - 1).map(|id| Open { left: None, id }).collect(),
            parent: (0..n).collect(),
            names: parts.clone(),
            corners: Vec::new(),
            done: Vec::new(),
            wrapped: vec![None; n - 1],
            parts,
        }
    }

    fn root(&self, mut i: usize) -> usize {
        while self.parent[i] != i {
            i = self.parent[i];
        }
        i
    }

    fn join(&mut self, a: usize, b: usize) {
        let (a, b) = (self.root(a), self.root(b));
        self.parent[a.max(b)] = a.min(b);
    }

    fn region(&mut self, part: Part) -> usize {
        self.parent.push(self.parent.len());
        self.names.push(part);
        self.parent.len() - 1
    }

    /// Beendet die Grenze unter dem Teil `i`.
    fn close(&mut self, i: usize, corner: usize) {
        let open = self.open[i];
        let regions = [self.regions[i], self.regions[i + 1]];
        match open.left {
            None => self.wrapped[open.id] = Some((corner, regions)),
            Some(left) => self.done.push(Border {
                parts: [self.parts[i], self.parts[i + 1]],
                ends: [self.corners[left].at, self.corners[corner].at],
                corners: [left, corner],
                regions,
            }),
        }
    }

    fn weave(mut self, events: Vec<Event>) -> Option<Plan> {
        for event in events {
            let corner = self.corners.len();
            self.corners.push(Corner {
                at: event.at,
                s: event.s,
            });
            let begun = Open {
                left: Some(corner),
                id: 0,
            };
            match (event.change, event.more) {
                (Change::One(i), false) => {
                    self.close(i - 1, corner);
                    self.close(i, corner);
                    self.open.splice(i - 1..=i, [begun]);
                    self.regions.remove(i);
                }
                (Change::One(i), true) => {
                    self.close(i - 1, corner);
                    self.open.splice(i - 1..i, [begun, begun]);
                    let new = self.region(event.after[i]);
                    self.regions.insert(i, new);
                }
                (Change::Swap(i), _) => {
                    self.close(i - 1, corner);
                    self.close(i, corner);
                    self.open[i - 1] = begun;
                    self.open[i] = begun;
                    self.regions[i] = self.region(event.after[i]);
                }
                (Change::Two(i), false) => {
                    for k in i - 1..=i + 1 {
                        self.close(k, corner);
                    }
                    self.join(self.regions[i - 1], self.regions[i + 2]);
                    self.open.drain(i - 1..=i + 1);
                    self.regions.drain(i..=i + 2);
                }
                (Change::Two(i), true) => {
                    self.open.splice(i - 1..i - 1, [begun; 3]);
                    let new = [self.region(event.after[i]), self.region(event.after[i + 1])];
                    let around = self.regions[i - 1];
                    self.regions.splice(i..i, [new[0], new[1], around]);
                }
            }
            self.parts = event.after;
            if self.regions.len() != self.parts.len() || self.open.len() + 1 != self.parts.len() {
                return None;
            }
        }
        self.finish()
    }

    /// Schließt den Kreis: Was am Ende offen ist, geht am Anfang weiter.
    fn finish(mut self) -> Option<Plan> {
        for i in 0..self.regions.len() {
            self.join(i, self.regions[i]);
        }
        for i in 0..self.open.len() {
            let open = self.open[i];
            // Eine Grenze ganz herum ohne Ecke ist nicht vorgesehen; ein Stück, das am Anfang
            // offen war und noch offen ist, auch nicht.
            let (left, (right, _)) = (open.left?, self.wrapped[i]?);
            let mut end = self.corners[right].at;
            end.phi += TAU;
            self.done.push(Border {
                parts: [self.parts[i], self.parts[i + 1]],
                ends: [self.corners[left].at, end],
                corners: [left, right],
                regions: [self.regions[i], self.regions[i + 1]],
            });
        }
        let roots: Vec<usize> = (0..self.parent.len()).map(|i| self.root(i)).collect();
        for border in &mut self.done {
            border.regions = border.regions.map(|r| roots[r]);
        }
        Some(Plan {
            corners: self.corners,
            borders: self.done,
            regions: self.names,
        })
    }
}

impl Shape {
    /// Grenze zweier Gewindeflächen: gleichmäßig in der Tiefe, dort genau der richtige Winkel.
    fn on_helix(&self, border: &Border, x: f64) -> Option<Point> {
        let [a, b] = border.ends;
        let [d0, d1] = [a.w, b.w].map(|w| self.depth(w));
        let mut phi = a.phi + (b.phi - a.phi) * x;
        let w = if x <= 0.0 {
            a.w
        } else if x >= 1.0 {
            b.w
        } else {
            self.run(d0 + (d1 - d0) * x)
        };
        let [i, j] = border.parts;
        for _ in 0..STEPS {
            let f = self.gap(i, j, phi, w)?;
            let slope =
                (self.gap(i, j, phi + STEP, w)? - self.gap(i, j, phi - STEP, w)?) / (2.0 * STEP);
            let step = -f / slope;
            if !step.is_finite() || step.abs() > 1.0 {
                return None;
            }
            phi += step;
            if step.abs() < 1e-12 {
                break;
            }
        }
        Some(Point { phi, w })
    }

    /// Punkt der Grenze beim Anteil `x` von 0 bis 1 zwischen ihren Enden.
    pub fn on_border(&self, border: &Border, x: f64) -> Option<Point> {
        let [a, b] = border.ends;
        if border.parts.iter().all(|p| p.is_thread()) && a.w != b.w {
            return self.on_helix(border, x);
        }
        let (dphi, dw) = (b.phi - a.phi, b.w - a.w);
        let (mut phi, mut w) = (a.phi + dphi * x, a.w + dw * x);
        if x <= 0.0 || x >= 1.0 {
            return Some(Point { phi, w });
        }
        let [i, j] = border.parts;
        // Quer zur Sehne.
        let (nx, ny) = (-dw, dphi);
        let long = nx.hypot(ny);
        let (nx, ny) = (nx / long, ny / long);
        for _ in 0..STEPS {
            let f = self.gap(i, j, phi, w)?;
            let up = self.gap(i, j, phi + nx * STEP, w + ny * STEP)?;
            let down = self.gap(i, j, phi - nx * STEP, w - ny * STEP)?;
            let step = -f * 2.0 * STEP / (up - down);
            if !step.is_finite() || step.abs() > 1.0 {
                return None;
            }
            phi += step * nx;
            w += step * ny;
            if step.abs() < 1e-12 {
                break;
            }
        }
        Some(Point { phi, w })
    }
}
