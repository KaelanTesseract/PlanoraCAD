//! Liegt ein Bild ganz auf dem anderen? Etwa die Kanten vieler gleicher Schichten von oben: Jede liegt
//! auf Teilen der anderen, aber mit anderen Kontrollpunkten und anderen Enden. Gleich im Sinn von
//! `same_net` sind sie dann nicht, und die Zerlegung liefe auf der ganzen Länge bis zu den kleinsten
//! Stücken hinab und fände dort nur das Rauschen der angenäherten Kurven.

use super::*;

/// Größter Abstand an den Probestellen. Zwischen ihnen ist er höchstens etwa das Dreifache (siehe
/// [`cover`]), also [`ARC_TOL`].
const COVER_TOL: f64 = ARC_TOL / 3.0;
/// Kürzere Bilder (mm) gelten nie als aufliegend: Sie könnten die andere Linie auch in einem merklichen
/// Winkel kreuzen und blieben trotzdem überall im Abstand [`COVER_TOL`].
const COVER_MIN_LEN: f64 = 1e3 * ARC_TOL;
/// Kürzere Bilder (mm) sind so gut wie ein Punkt ([`is_dot`]).
const DOT_LEN: f64 = COVER_TOL;
/// Schritte, mit denen das aufliegende Bild einmal abgelaufen wird.
const WALK: usize = FOOT_SAMPLES;
/// Höchstzahl der Probestellen je gemeinsamem glatten Stück.
const MAX_NODES: usize = 26;
/// Schritte je Fußpunkt; liegt das Bild auf, genügen zwei bis drei.
const FOOT_STEPS: usize = 12;

/// Ist das Bild praktisch ein Punkt (eine senkrechte Kante von oben, um ein paar Nanometer schief)? Eine
/// Freiformkurve daneben fände darin nur Rauschen; ihre Teilstelle dort liefern die Enden.
pub(super) fn is_dot(e: &Ev) -> bool {
    image_len(e) <= DOT_LEN
}

/// Länge des Bilds (aus den Proben).
fn image_len(e: &Ev) -> f64 {
    let points = &e.samples().1;
    points.windows(2).map(|w| w[0].distance(w[1])).sum()
}

/// Liegt das ganze Bild von `x` auf dem von `y`? Dann der Parameterbereich, den es dort bedeckt
/// (aufsteigend; bei einem geschlossenen `y` darf er über die Naht hinausreichen).
///
/// `x` wird vom Anfang bis zum Ende abgelaufen, der Fußpunkt auf `y` läuft dabei stetig in einer
/// Richtung mit. Danach wird jedes Stück geprüft, auf dem beide Kurven glatt sind: Setzt man eine
/// Kurve vom Grad `m` in die Gleichung einer Kurve vom Grad `n` ein, entsteht ein Polynom vom Grad
/// `m·n`. Ist es an `m·n + 1` Tschebyschow-Stellen klein, dann überall (höchstens etwa dreimal so
/// groß).
pub(super) fn cover(ctx: &Ctx, x: &Ev, y: &Ev) -> Result<Option<(f64, f64)>, DrawError> {
    let (lo, hi) = range(&x.s);
    // Fast alle Paare scheiden an einer dieser drei Stellen aus.
    for t in [hi, 0.5 * (lo + hi)] {
        if starts(y, x.p(t)).is_empty() {
            return Ok(None);
        }
    }
    if !exceeds(image_len(x), COVER_MIN_LEN) {
        return Ok(None);
    }
    for u in starts(y, x.p(lo)) {
        if let Some(r) = walk(ctx, x, y, u)? {
            return Ok(Some(r));
        }
    }
    Ok(None)
}

/// Was von `y` neben `x` übrig bleibt, wenn `x` den Bereich `on` bedeckt. Läuft das Bild von `y` auf
/// derselben Linie zurück, liegt auch der Rückweg auf `x` und zählt nicht zum Rest.
pub(super) fn beside(
    ctx: &Ctx,
    x: &Ev,
    y: &Ev,
    on: (f64, f64),
) -> Result<Vec<(f64, f64)>, DrawError> {
    let mut out = Vec::new();
    for range in rest(y, on) {
        let part = y.part(range);
        if cover(ctx, &part, x)?.is_some() {
            continue;
        }
        // Jedes bedeckte Stück ist länger als COVER_MIN_LEN, also endet das.
        match cover(ctx, x, &part)? {
            Some(on) => out.extend(beside(ctx, x, &part, on)?),
            None => out.push(range),
        }
    }
    Ok(out)
}

/// Was von `y` neben dem bedeckten Bereich `(ua, ub)` übrig bleibt.
fn rest(y: &Ev, (ua, ub): (f64, f64)) -> Vec<(f64, f64)> {
    let (lo, hi) = range(&y.s);
    let parts = if is_closed(&y.s) {
        let a = fold(y, ua);
        let b = a + (ub - ua);
        if b <= hi {
            vec![(lo, a), (b, hi)]
        } else {
            vec![(lo + (b - hi), a)]
        }
    } else {
        vec![(lo, ua), (ub, hi)]
    };
    let e = slack(&y.s);
    parts.into_iter().filter(|(a, b)| b - a > e).collect()
}

/// Bei einem geschlossenen Strich der gleichwertige Parameter in seinem Bereich.
fn fold(y: &Ev, u: f64) -> f64 {
    let (lo, hi) = range(&y.s);
    if is_closed(&y.s) && !(lo..=hi).contains(&u) {
        lo + (u - lo).rem_euclid(hi - lo)
    } else {
        u
    }
}

/// Fußpunkt von `q` auf `y` nahe dem Startwert `u` und sein Abstand. An einem kleinen Haken der Kurve
/// (etwa am Ende einer Kante, deren Bild dort kurz umkehrt) führt der Startwert selbst nicht hin; dann
/// zählt der erste Nachbar, von dem aus `q` auf der Kurve liegt.
fn foot(y: &Ev, q: DVec2, u: f64) -> (f64, f64) {
    let first = descend(y, q, u);
    if first.1 <= COVER_TOL {
        return first;
    }
    let step = y.s.param_len() / WALK as f64;
    [0.25, 0.5, 1.0, 1.5]
        .into_iter()
        .flat_map(|k| [u - k * step, u + k * step])
        .map(|v| descend(y, q, v))
        .find(|(_, d)| *d <= COVER_TOL)
        .unwrap_or(first)
}

/// Nächste Stelle von `y` zu `q` in Schritten ab `u` und ihr Abstand.
fn descend(y: &Ev, q: DVec2, mut u: f64) -> (f64, f64) {
    let (lo, hi) = range(&y.s);
    let closed = is_closed(&y.s);
    if !closed {
        u = u.clamp(lo, hi);
    }
    for _ in 0..FOOT_STEPS {
        let at = fold(y, u);
        let d = y.d(at);
        let step = (q - y.p(at)).dot(d) / d.length_squared();
        if !step.is_finite() {
            break;
        }
        let next = if closed {
            u + step
        } else {
            (u + step).clamp(lo, hi)
        };
        let moved = (next - u).abs();
        u = next;
        if moved <= 1e-10 * (hi - lo) {
            break;
        }
    }
    (u, y.p(fold(y, u)).distance(q))
}

/// Alle Stellen von `y`, auf denen `q` liegt.
fn starts(y: &Ev, q: DVec2) -> Vec<f64> {
    let (ts, pts) = y.samples();
    let n = pts.len() - 1;
    let step = y.s.param_len() / n as f64;
    let dist: Vec<f64> = pts.iter().map(|p| p.distance(q)).collect();
    let mut out: Vec<f64> = Vec::new();
    for i in 0..=n {
        let near = [i.wrapping_sub(1), i + 1];
        let near = near.iter().filter(|&&k| k <= n);
        if near.clone().any(|&k| dist[k] < dist[i]) {
            continue;
        }
        let reach = near.map(|&k| pts[k].distance(pts[i])).fold(0.0, f64::max);
        if !exceeds(2.0 * reach + COVER_TOL, dist[i]) {
            continue;
        }
        // Ein Haken, kleiner als der Abstand der Proben, kann `q` mehrmals treffen.
        for k in [0.0, -0.25, 0.25, -0.5, 0.5, -1.0, 1.0] {
            let (u, d) = descend(y, q, ts[i] + k * step);
            if d <= COVER_TOL && out.iter().all(|v| (u - v).abs() > 1e-6 * y.s.param_len()) {
                out.push(u);
            }
        }
    }
    out
}

/// Grad der Kurve; Kegelschnitte sind rational vom Grad 2.
fn degree(e: &Ev) -> usize {
    match &e.kind {
        Kind::Line { .. } => 1,
        Kind::Conic { .. } => 2,
        Kind::Free { segs, .. } => segs.iter().map(|g| g.control.len() - 1).max().unwrap_or(1),
    }
}

/// Parameter echt innerhalb `(a, b)`, an denen die Kurve nicht glatt sein muss.
fn breaks(e: &Ev, a: f64, b: f64) -> Vec<f64> {
    let quarter = std::f64::consts::FRAC_PI_2;
    let (at, period): (Vec<f64>, Option<f64>) = match &e.kind {
        Kind::Line { .. } => (Vec::new(), None),
        Kind::Conic { .. } => (vec![0.0], Some(quarter)),
        Kind::Free { segs, period, .. } => (segs.iter().map(|g| g.u.0).collect(), *period),
    };
    let mut out = Vec::new();
    for t in at {
        let Some(p) = period.filter(|p| *p > 0.0 && p.is_finite()) else {
            out.push(t);
            continue;
        };
        let k = ((a - t) / p).floor();
        let laps = (((b - a) / p).ceil() as usize + 1).min(4 * MAX_LAPS);
        out.extend((0..=laps).map(|i| t + (k + i as f64) * p));
    }
    out.retain(|t| *t > a && *t < b);
    out.sort_by(f64::total_cmp);
    out
}

/// Läuft `x` ab, beginnend bei `u` auf `y` (siehe [`cover`]).
fn walk(ctx: &Ctx, x: &Ev, y: &Ev, u: f64) -> Result<Option<(f64, f64)>, DrawError> {
    let (lo, hi) = range(&x.s);
    let wide = y.s.param_len();
    let mut path: Vec<(f64, f64)> = vec![(lo, u)];
    for i in 1..=WALK {
        ctx.count()?;
        let t = lo + (hi - lo) * i as f64 / WALK as f64;
        let (v, d) = foot(y, x.p(t), path[i - 1].1);
        if !exceeds(COVER_TOL, d) {
            return Ok(None);
        }
        path.push((t, v));
    }
    let end = path[WALK].1;
    let along = (end - u).signum();
    // Läuft `x` auf derselben Linie zurück, bedeckt es keinen Bereich in einer Richtung (umgekehrt
    // kann `y` aber auf `x` liegen).
    let back: f64 = path
        .windows(2)
        .map(|w| ((w[0].1 - w[1].1) * along).max(0.0))
        .sum();
    if (end - u).abs() > wide * (1.0 + BISECT_TOL) || back > wide / WALK as f64 {
        return Ok(None);
    }
    // Knicke von `y` und die Mitten dazwischen, zurück auf `x` übertragen: So bleibt auch keine Schleife
    // von `y` zwischen zwei Schritten unbemerkt.
    let (ua, ub) = (u.min(end), u.max(end));
    let mut bends = vec![ua];
    bends.extend(breaks(y, ua, ub));
    bends.push(ub);
    let mut cuts = vec![lo, hi];
    cuts.extend(breaks(x, lo, hi));
    for w in bends.windows(2) {
        for (v, bend) in [(w[0], true), (0.5 * (w[0] + w[1]), false)] {
            ctx.count()?;
            let (t, d) = foot(
                x,
                y.p(fold(y, v)),
                between(&path, v, |p| (p.1 * along, p.0), along),
            );
            if !exceeds(COVER_TOL, d) {
                return Ok(None);
            }
            if bend {
                cuts.push(t.clamp(lo, hi));
            }
        }
    }
    cuts.sort_by(f64::total_cmp);
    let n = (degree(x) * degree(y) + 1).min(MAX_NODES);
    for w in cuts.windows(2) {
        if w[1] - w[0] <= slack(&x.s) {
            continue;
        }
        for k in 0..n {
            ctx.count()?;
            let c = (std::f64::consts::PI * (k as f64 + 0.5) / n as f64).cos();
            let t = 0.5 * (w[0] + w[1]) + 0.5 * (w[1] - w[0]) * c;
            let (_, d) = foot(y, x.p(t), between(&path, t, |p| *p, 1.0));
            if !exceeds(COVER_TOL, d) {
                return Ok(None);
            }
        }
    }
    Ok(Some((ua, ub)))
}

/// Linear zwischen den Stellen des Wegs: `key` liefert (aufsteigende Größe, gesuchte Größe).
fn between(
    path: &[(f64, f64)],
    at: f64,
    key: impl Fn(&(f64, f64)) -> (f64, f64),
    sign: f64,
) -> f64 {
    let at = at * sign;
    let i = path
        .partition_point(|p| key(p).0 < at)
        .clamp(1, path.len() - 1);
    let ((a, x), (b, y)) = (key(&path[i - 1]), key(&path[i]));
    if b > a {
        x + (y - x) * ((at - a) / (b - a)).clamp(0.0, 1.0)
    } else {
        x
    }
}

/// Je Strich die Nummer des ersten mit demselben Bild und derselben Parametrisierung (höchstens
/// [`Ctx::near`] auseinander): Was für ein Paar solcher Striche gilt, gilt für alle Paare ihrer Klassen.
pub(super) fn classes(ctx: &Ctx, evs: &[Ev]) -> Vec<usize> {
    let cell = 4.0 * ctx.near();
    // Der Anfang des Bilds wählt das Fach; Gleiche liegen im selben oder im Nachbarfach.
    let mut slots: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
    let mut out = Vec::with_capacity(evs.len());
    for (i, e) in evs.iter().enumerate() {
        let at = (e.p(range(&e.s).0) / cell).floor();
        let (x, y) = (at.x as i64, at.y as i64);
        let around = (-1..=1).flat_map(|dx| (-1..=1).map(move |dy| (x + dx, y + dy)));
        let known = around
            .filter_map(|k| slots.get(&k))
            .flatten()
            .copied()
            .filter(|&j| same_image(ctx, &evs[j], e))
            .min();
        if known.is_none() {
            slots.entry((x, y)).or_default().push(i);
        }
        out.push(known.unwrap_or(i));
    }
    out
}

fn same_image(ctx: &Ctx, a: &Ev, b: &Ev) -> bool {
    let near = ctx.near();
    let ((a0, a1), (b0, b1)) = (range(&a.s), range(&b.s));
    // Kopien haben oft um Rundungen andere Knoten: Es zählt, was der Unterschied im Bild ausmacht.
    let speed = a.max_speed();
    let same = |x: f64, y: f64| (x - y).abs() * speed <= near;
    if !(same(a0, b0) && same(a1, b1)) {
        return false;
    }
    match (&a.kind, &b.kind) {
        (Kind::Line { .. }, Kind::Line { .. }) => {
            a.p(a0).distance(b.p(b0)) <= near && a.p(a1).distance(b.p(b1)) <= near
        }
        (Kind::Conic { c, u, v }, Kind::Conic { c: d, u: x, v: y }) => {
            c.distance(*d) + u.distance(*x) + v.distance(*y) <= near
        }
        (Kind::Free { segs: x, .. }, Kind::Free { segs: y, .. }) => {
            x.len() == y.len()
                && x.iter()
                    .zip(y)
                    .all(|(g, h)| same(g.u.0, h.u.0) && same(g.u.1, h.u.1))
                && same_net_forward(ctx, x, y)
        }
        _ => false,
    }
}
