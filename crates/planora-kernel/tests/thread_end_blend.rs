//! Fase und Rundung an der Stirn eines fertigen modellierten Gewindes (T-C5).
//!
//! Zwei Vergleiche: mit Fusion (Messung vom 28.12.2026) und mit [`removed`], einer Auszählung,
//! die nur die Gewindemaße kennt und die Streifen ohne den Kernel nachbaut.

mod face_common;
mod shell_common;
mod thread_common;

use face_common::*;
use planora_i18n::tr;
use planora_kernel::thread_form::{ThreadCut, ThreadForm, insert_thread, thread_body};
use planora_kernel::*;
use planora_math::{DVec2, DVec3, Frame, PI, TAU, Tolerance};
use shell_common::*;
use thread_common::*;

const M6: [f64; 4] = [2.96, 2.387, 2.675, 1.0];
const M6_INNER: [f64; 4] = [2.5175, 3.073464, 2.7125, 1.0];
const M20_INNER: [f64; 4] = [8.71, 10.13, 9.25, 2.5];

/// Alle Kanten in der Höhe `z`, höchstens `r` von der Achse entfernt.
fn rim(s: &Solid, z: f64, r: f64) -> Vec<BlendEdge> {
    let on = |p: DVec3| (p.z - z).abs() < 1e-9 && p.x.hypot(p.y) < r;
    s.edges
        .iter()
        .filter(|(_, e)| on(e.curve.point(e.t0)) && on(e.curve.point(0.5 * (e.t0 + e.t1))))
        .map(|(edge, _)| BlendEdge {
            edge,
            first_face: None,
        })
        .collect()
}

fn try_blend(s: &Solid, edges: Vec<BlendEdge>, kind: BlendKind) -> Result<Blended, BlendError> {
    let request = BlendRequest {
        edges,
        kind,
        tangent_chain: true,
    };
    k().blend(s, &request)
}

fn chamfer(distance: f64) -> BlendKind {
    BlendKind::ChamferEqual { distance }
}

fn fillet(radius: f64) -> BlendKind {
    BlendKind::Fillet { radius }
}

/// Bolzen r 5, Länge 20, M10x1,5 6g auf der ganzen Länge.
fn fusion_bolt() -> Solid {
    let s = cylinder(5.0, 0.0, 20.0);
    threaded(&s, form(M10), [0.0, 20.0])
}

fn threaded(s: &Solid, form: ThreadForm, [start, end]: [f64; 2]) -> Solid {
    let wall = cylinder_r(s, 5.0)[0];
    let cut = ThreadCut { form, start, end };
    insert_thread(s, wall, &cut, &Tolerance::default(), None).unwrap()
}

fn threaded_plate(f: ThreadForm, h: f64, half: f64) -> Solid {
    let block = extrude_at(rect(-half, -half, half, half), 0.0, h);
    let hole = minus(&block, &cylinder(f.crest, -1.0, h + 2.0));
    let cut = ThreadCut {
        form: f,
        start: 0.0,
        end: h,
    };
    insert_thread(&hole, wall(&hole, &f), &cut, &Tolerance::default(), None).unwrap()
}

/// Volumen, das Fase oder Rundung an einer Stirn wegnehmen: ausgezählt auf einem Raster aus
/// Winkel und Tiefe. `s` ist der Radius, innen negativ; Material liegt bei kleinerem `s`. Jede
/// Fläche des Gewindes wird für sich angefast und bis über ihren Rand verlängert, dann gilt am
/// Zahn das kleinste und zwischen Zahn und Kern das größte `s`.
fn removed(f: &ThreadForm, kind: &BlendKind) -> f64 {
    const ANGLES: usize = 480;
    const DEPTHS: usize = 160;
    let side = if f.crest < f.root { -1.0 } else { 1.0 };
    let (crest, root) = (side * f.crest, side * f.root);
    let (a, b) = (f.half_width(f.crest), f.half_width(f.root));
    let turn = TAU / f.pitch;
    let slope = (crest - root) / (b - a);
    // Flanke `way` = ±1 zum Winkel und zur Tiefe.
    let flank = |way: f64, phi: f64, t: f64| crest - slope * (way * (phi - turn * t) - a);
    let (deep, reach) = match kind {
        BlendKind::Fillet { radius } => (2.0 * radius, 5.0 * radius),
        BlendKind::ChamferEqual { distance } => (*distance, 2.0 * distance),
        BlendKind::ChamferTwo {
            distance1,
            distance2,
        } => (*distance2, 2.0 * distance1.max(*distance2)),
        _ => unreachable!(),
    };
    // Abtrag an einem geraden Zylinder.
    let straight = |t: f64| match kind {
        BlendKind::Fillet { radius: r } if t < *r => r - (r * r - (r - t).powi(2)).sqrt(),
        BlendKind::ChamferEqual { distance: d } if t < *d => d - t,
        BlendKind::ChamferTwo {
            distance1: d1,
            distance2: d2,
        } if t < *d2 => d1 * (1.0 - t / d2),
        _ => 0.0,
    };
    // Querschnitt des Streifens an der Stelle `u`: Punkt zur Tiefe `t`, `None` hinter dem Ende.
    let strip = |way: f64, u: f64, t: f64| -> Option<DVec2> {
        let rate = -way * slope;
        let normal = |radius: f64| {
            let out = DVec2::from_angle(u);
            out * side - out.perp() * (rate / radius)
        };
        match kind {
            BlendKind::Fillet { radius: r } => {
                let mut contact = *r;
                for _ in 0..12 {
                    let radius = side * flank(way, u, contact);
                    let n = normal(radius);
                    let length = (n.length_squared() + (rate * turn).powi(2)).sqrt();
                    contact = r * (1.0 + rate * turn / length);
                }
                let radius = side * flank(way, u, contact);
                let n = normal(radius);
                let length = (n.length_squared() + (rate * turn).powi(2)).sqrt();
                let center = DVec2::from_angle(u) * radius - n * (r / length);
                let half = (r * r - (r - t).powi(2)).max(0.0).sqrt();
                (radius > 0.1 && t < contact).then(|| center + n.normalize() * half)
            }
            _ => {
                let (d1, d2) = match kind {
                    BlendKind::ChamferEqual { distance } => (*distance, *distance),
                    BlendKind::ChamferTwo {
                        distance1,
                        distance2,
                    } => (*distance1, *distance2),
                    _ => unreachable!(),
                };
                let radius = side * flank(way, u, 0.0);
                if radius < 0.1 {
                    return None;
                }
                let p = DVec2::from_angle(u) * radius;
                let into = -normal(radius).normalize();
                let point = |x: f64| p + into * (d2 * x.cos());
                let over = |x: f64| {
                    let q = point(x);
                    let phi = u + DVec2::from_angle(u).angle_to(q);
                    side * q.length() - flank(way, phi, d2 * x.sin())
                };
                let (mut low, mut high) = (0.0, PI);
                for _ in 0..45 {
                    let middle = 0.5 * (low + high);
                    if over(middle) < 0.0 {
                        low = middle;
                    } else {
                        high = middle;
                    }
                }
                let (from, end) = (p + into * d1, d2 * low.sin());
                (t < end).then(|| from + (point(low) - from) * (t / end))
            }
        }
    };
    let mut sum = 0.0;
    let dt = deep / DEPTHS as f64;
    let turns = 3;
    let step = TAU / ANGLES as f64;
    for j in 0..DEPTHS {
        let t = (j as f64 + 0.5) * dt;
        let cut = straight(t);
        // Grund und Zähne, auf eine Umdrehung gefaltet.
        let mut before = vec![root; ANGLES];
        let mut after = vec![root - cut; ANGLES];
        let n = (turns * ANGLES) as i64;
        // Streifen als Punktfolgen, auf das Raster übertragen.
        let table = |way: f64| {
            let mut out = vec![f64::INFINITY; 2 * n as usize + 1];
            let mut last: Option<(f64, f64)> = None;
            for i in -2 * n..=2 * n {
                let u = i as f64 * 0.5 * step * 1.1;
                let near = flank(way, u, 0.0);
                if near > crest + reach || near < root - reach {
                    last = None;
                    continue;
                }
                let Some(q) = strip(way, u, t) else {
                    last = None;
                    continue;
                };
                let here = (u + DVec2::from_angle(u).angle_to(q), side * q.length());
                if let Some(old) = last {
                    let (l, r) = if old.0 < here.0 {
                        (old, here)
                    } else {
                        (here, old)
                    };
                    let mut k = (l.0 / step).ceil() as i64;
                    while k as f64 * step <= r.0 {
                        if k.abs() <= n {
                            let x = (k as f64 * step - l.0) / (r.0 - l.0);
                            out[(k + n) as usize] = l.1 + (r.1 - l.1) * x;
                        }
                        k += 1;
                    }
                }
                last = Some(here);
            }
            out
        };
        let strips = [(1.0, table(1.0)), (-1.0, table(-1.0))];
        for k in -n..=n {
            let phi = k as f64 * step;
            let raw = flank(1.0, phi, t).min(flank(-1.0, phi, t));
            if raw < root - reach {
                continue;
            }
            let at = k.rem_euclid(ANGLES as i64) as usize;
            let mut tooth = raw.min(crest - cut);
            for (way, strip) in &strips {
                let s = strip[(k + n) as usize];
                if s < flank(*way, phi, t) {
                    tooth = tooth.min(s);
                }
            }
            before[at] = before[at].max(raw.min(crest));
            after[at] = after[at].max(tooth);
        }
        let slice: f64 = before.iter().zip(&after).map(|(b, a)| b * b - a * a).sum();
        sum += 0.5 * side * slice * step * dt;
    }
    sum
}

/// Ergebnis gültig, Netz dicht, Volumen wie ausgezählt.
#[track_caller]
fn like_counted(what: &str, s: &Solid, f: &ThreadForm, z: f64, kind: &BlendKind) -> Solid {
    let near = f.crest.max(f.root) + 1e-6;
    let got = try_blend(s, rim(s, z, near), kind.clone());
    let got = got.unwrap_or_else(|e| panic!("{what}: {e} ({e:?})"));
    assert_sound(&got.solid, what);
    let change = volume(s) - volume(&got.solid);
    let want = removed(f, kind);
    assert!(
        (change - want).abs() < 2e-3 * want + 1e-5,
        "{what}: {change} weg, ausgezählt {want}"
    );
    assert!(
        (got.volume_change + want).abs() < 0.02 * want + 1e-5,
        "{what}: Schätzung {} statt {}",
        got.volume_change,
        -want
    );
    got.solid
}

/// T-C5: Fusion-Werte am Bolzen. Schon das Gewinde ohne Fase rechnet Fusion um 0,034 mm³ kleiner,
/// als es nach seinen Maßen ist (1264,965); in dieser Größe liegen auch die übrigen Abstände.
#[test]
fn end_of_a_finished_thread_matches_fusion() {
    let s = fusion_bolt();
    assert!((volume(&s) - 1264.965).abs() < 1e-3, "{}", volume(&s));
    for (kind, want) in [
        (chamfer(0.2), 1264.572),
        (chamfer(0.5), 1262.647),
        (chamfer(0.8), 1259.200),
        (fillet(0.5), 1259.313),
    ] {
        let what = format!("{kind:?}");
        for z in [0.0, 20.0] {
            let got = like_counted(&what, &s, &form(M10), z, &kind);
            let v = volume(&got);
            assert!((v - want).abs() < 0.035, "{what} bei {z}: {v} statt {want}");
        }
    }
}

/// Wie in Fusion kommen bei der Fase vier Flächen dazu.
#[test]
fn chamfer_adds_four_named_faces() {
    let s = fusion_bolt();
    let got = try_blend(&s, rim(&s, 20.0, 9.0), chamfer(0.2)).unwrap();
    let mut names: Vec<String> = got
        .solid
        .faces
        .iter()
        .filter_map(|(_, f)| f.tag.as_ref().map(|t| t.role.clone()))
        .filter(|r| r.starts_with("Fase"))
        .collect();
    names.sort();
    assert_eq!(names, ["Fase 1", "Fase 2", "Fase 3", "Fase 4"]);
    assert_eq!(got.edges.len(), 4);
}

/// Die ebene Stirn an den Kanten `edges`.
fn end_face(s: &Solid, edges: &[BlendEdge]) -> Id<Face> {
    let touches = |l: &Loop| {
        let mut own = l.half_edges.iter();
        own.any(|h| edges.iter().any(|e| e.edge == h.edge))
    };
    let mut faces = s.faces.iter();
    let found = faces.find(|(_, f)| {
        matches!(f.surface, Surface::Plane { .. })
            && (touches(&f.outer) || f.inner.iter().any(touches))
    });
    found.unwrap().0
}

/// Vier Fälle an beiden Stirnen: Fase und Rundung, klein und groß.
fn both_ends(name: &str, f: ThreadForm, s: &Solid, length: f64) {
    let depth = (f.root - f.crest).abs();
    for (z, kind) in [
        (0.0, chamfer(0.6 * depth)),
        (length, chamfer(0.3 * depth)),
        (0.0, fillet(0.25 * depth)),
        (length, fillet(0.75 * depth)),
    ] {
        let what = format!("{name} rechts {} bei {z} {kind:?}", f.right_handed);
        like_counted(&what, s, &f, z, &kind);
    }
}

fn outside(name: &str, sizes: [f64; 4], right_handed: bool) {
    let f = ThreadForm {
        right_handed,
        ..form(sizes)
    };
    let length = 5.3 * f.pitch;
    let s = thread_body(&f, &Frame::WORLD, 0.0, length, 0.0).unwrap();
    both_ends(name, f, &s, length);
}

fn inside(name: &str, sizes: [f64; 4], right_handed: bool) {
    let f = ThreadForm {
        right_handed,
        ..form(sizes)
    };
    let h = 4.4 * f.pitch;
    let s = threaded_plate(f, h, 2.0 * f.root);
    both_ends(name, f, &s, h);
}

#[test]
fn m6_bolt_ends() {
    outside("M6", M6, true);
    outside("M6", M6, false);
}

#[test]
fn m10_left_handed_bolt_ends() {
    outside("M10", M10, false);
}

#[test]
fn m20_bolt_ends() {
    outside("M20", M20, true);
    outside("M20", M20, false);
}

#[test]
fn m6_nut_ends() {
    inside("M6", M6_INNER, true);
    inside("M6", M6_INNER, false);
}

#[test]
fn m10_nut_ends() {
    inside("M10", M10_INNER, true);
    inside("M10", M10_INNER, false);
}

#[test]
fn m20_nut_ends() {
    inside("M20", M20_INNER, true);
    inside("M20", M20_INNER, false);
}

/// Kurzer Bolzen M10 zum Weiterbauen.
fn short_bolt() -> (Solid, ThreadForm) {
    let f = form(M10);
    let s = thread_body(&f, &Frame::WORLD, 0.0, 9.0, 0.0).unwrap();
    (s, f)
}

/// Zwei Abstände: Der erste gilt auf Fläche 1, hier der Stirn oder dem Gewinde.
#[test]
fn two_distances() {
    let (s, f) = short_bolt();
    let [first, second] = [0.3, 0.55];
    let kind = BlendKind::ChamferTwo {
        distance1: first,
        distance2: second,
    };
    let swapped = BlendKind::ChamferTwo {
        distance1: second,
        distance2: first,
    };
    let mut edges = rim(&s, 9.0, 9.0);
    let top = end_face(&s, &edges);
    // Tiefer als breit kippt die Fase an einer Flanke zur anderen Achsrichtung.
    for (on_top, counted) in [(true, &kind), (false, &swapped)] {
        for e in &mut edges {
            let mut uses = s.faces.iter().filter(|(id, g)| {
                (*id == top) == on_top && g.outer.half_edges.iter().any(|h| h.edge == e.edge)
            });
            e.first_face = Some(uses.next().unwrap().0);
        }
        let got = try_blend(&s, edges.clone(), kind.clone()).unwrap();
        assert_sound(&got.solid, "zwei Abstände");
        let (change, want) = (volume(&s) - volume(&got.solid), removed(&f, counted));
        assert!((change - want).abs() < 2e-3 * want, "{change} statt {want}");
    }
    // Einmal so, einmal so herum gibt es nicht.
    edges[0].first_face = Some(top);
    let e = try_blend(&s, edges, kind).unwrap_err();
    assert_eq!(e.to_string(), tr!("kernel-blend-thread-same-side"));
}

/// Beide Stirnen in einem Schritt geben dasselbe wie nacheinander.
#[test]
fn both_ends_at_once_or_one_after_the_other() {
    let (s, _) = short_bolt();
    let mut edges = rim(&s, 0.0, 9.0);
    edges.extend(rim(&s, 9.0, 9.0));
    let once = try_blend(&s, edges, chamfer(0.5)).unwrap();
    assert_sound(&once.solid, "beide");
    assert_eq!(once.edges.len(), 8);
    let one = try_blend(&s, rim(&s, 0.0, 9.0), chamfer(0.5))
        .unwrap()
        .solid;
    let two = try_blend(&one, rim(&one, 9.0, 9.0), chamfer(0.5))
        .unwrap()
        .solid;
    let gap = volume(&once.solid) - volume(&two);
    assert!(gap.abs() < 1e-6, "{gap}");
}

/// Kanten der Platte und die Stirn der Gewindebohrung in einem Schritt.
#[test]
fn together_with_edges_elsewhere() {
    let f = form(M10_INNER);
    let s = threaded_plate(f, 8.0, 10.0);
    let straight = |s: &Solid| -> Vec<BlendEdge> {
        let at = |e: &Edge| e.curve.point(0.5 * (e.t0 + e.t1));
        let mut all = rim(s, 8.0, 20.0);
        all.retain(|b| at(&s.edges[b.edge]).x > 9.9);
        all
    };
    let hole = rim(&s, 8.0, 5.2);
    let [a, b] = [straight(&s), hole.clone()]
        .map(|edges| volume(&s) - volume(&try_blend(&s, edges, fillet(0.4)).unwrap().solid));
    let mut both = hole;
    both.extend(straight(&s));
    assert_eq!(both.len(), 5);
    let got = try_blend(&s, both, fillet(0.4)).unwrap();
    assert_sound(&got.solid, "zusammen");
    let change = volume(&s) - volume(&got.solid);
    assert!((change - a - b).abs() < 1e-6, "{change} statt {a} + {b}");
}

/// Abgeschnittenes Gewinde: Die neue Stirn ist eine Schnittfläche mit genäherten Kanten.
#[test]
fn the_end_left_by_a_cut() {
    let (s, f) = short_bolt();
    let low = extrude_at(rect(-6.0, -6.0, 6.0, 6.0), -1.0, 6.0);
    let s = minus(&s, &low);
    for kind in [chamfer(0.5), fillet(0.3)] {
        let done = like_counted("Schnitt", &s, &f, 5.0, &kind);
        like_counted("Schnitt, dann oben", &done, &f, 9.0, &kind);
    }
}

/// Der gefaste Bolzen trägt weitere Schritte: Querbohrung durch die Fase und Teilen im Gewinde.
#[test]
fn later_steps_work_on_the_result() {
    let (s, _) = short_bolt();
    let s = try_blend(&s, rim(&s, 9.0, 9.0), chamfer(0.5))
        .unwrap()
        .solid;
    for (what, tool) in [
        ("längs", cylinder(2.0, -1.0, 12.0)),
        ("Schlitz", extrude_at(rect(-6.0, -0.5, 6.0, 0.5), 7.0, 3.0)),
        ("kürzen", extrude_at(rect(-6.0, -6.0, 6.0, 6.0), 6.1, 4.0)),
    ] {
        let cut = minus(&s, &tool);
        assert_sound(&cut, what);
        let common = k().boolean(&s, &tool, BoolOp::Intersection).unwrap();
        let gap = volume(&cut) + volume(&common) - volume(&s);
        assert!(gap.abs() < 1e-3, "{what}: {gap}");
    }
}

#[track_caller]
fn refused(s: &Solid, edges: Vec<BlendEdge>, kind: BlendKind, want: String) {
    let what = format!("{kind:?}");
    match try_blend(s, edges, kind) {
        Ok(_) => panic!("{what}: ging, erwartet: {want}"),
        Err(e) => assert_eq!(e.to_string(), want, "{what}"),
    }
}

/// Fusion scheitert bei Rundung 1 und zerstört den Körper bei Fase 1 und 1,5: hier eine Meldung.
#[test]
fn sizes_beyond_the_thread_depth_are_refused() {
    let s = fusion_bolt();
    let want = tr!(
        "kernel-blend-thread-too-large",
        limit = planora_i18n::len_arg(0.854, "0.854"),
        unit = planora_i18n::unit_symbol()
    );
    for kind in [chamfer(1.0), chamfer(1.5), fillet(1.0)] {
        refused(&s, rim(&s, 20.0, 9.0), kind, want.clone());
    }
}

#[test]
fn other_refusals_name_their_reason() {
    let (s, _) = short_bolt();
    let all = rim(&s, 9.0, 9.0);
    let some = all[..2].to_vec();
    refused(&s, some, chamfer(0.3), tr!("kernel-blend-thread-all-edges"));
    let angle = BlendKind::ChamferAngle {
        distance: 0.3,
        angle: 0.5,
    };
    refused(&s, all.clone(), angle, tr!("kernel-blend-thread-kind"));
    // Eine Bohrung dicht unter dem Grund, in die die Streifen reichen.
    let near = minus(&s, &circle_at(3.7, 0.0, 0.3, -1.0, 12.0));
    let mut edges = rim(&near, 9.0, 4.95);
    edges.retain(
        |b| !matches!(near.edges[b.edge].curve, Curve::Circle { radius, .. } if radius < 1.0),
    );
    assert_eq!(edges.len(), 4);
    refused(
        &near,
        edges,
        chamfer(0.5),
        tr!("kernel-blend-thread-neighbour"),
    );
    // Unter der Stirn bleiben nur 0,4 mm Gewinde.
    let low = extrude_at(rect(-6.0, -6.0, 6.0, 6.0), -1.0, 9.6);
    let short = minus(&s, &low);
    let edges = rim(&short, 9.0, 9.0);
    refused(
        &short,
        edges,
        chamfer(0.5),
        tr!("kernel-blend-thread-too-short"),
    );
}

/// Zufällige Größen, Längen, Lagen und Maße mit festem Startwert.
#[test]
fn random_ends() {
    let mut x = 0x9e37_79b9_7f4a_7c15u64;
    let mut next = || {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        (x >> 11) as f64 / (1u64 << 53) as f64
    };
    for _ in 0..8 {
        let sizes = [M6, M10, M20, M6_INNER, M10_INNER, M20_INNER];
        let f = ThreadForm {
            right_handed: next() < 0.5,
            ..form(sizes[(next() * 6.0) as usize])
        };
        let h = f.pitch * (3.6 + 3.0 * next());
        let s = if f.crest < f.root {
            threaded_plate(f, h, 2.0 * f.root)
        } else {
            thread_body(&f, &Frame::WORLD, 0.0, h, 7.0 * next()).unwrap()
        };
        let size = (0.03 + 0.95 * next()) * (f.root - f.crest).abs();
        let kind = if next() < 0.5 {
            chamfer(size)
        } else {
            fillet(size)
        };
        let z = if next() < 0.5 { 0.0 } else { h };
        like_counted(&format!("{f:?} {h} {z} {kind:?}"), &s, &f, z, &kind);
    }
}
