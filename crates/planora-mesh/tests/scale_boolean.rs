//! Boolesche Operationen mit ungleichmäßig skalierten Körpern (TP 9 E3): Quader und runder Zylinder
//! gegen elliptische Zylinder und Kegel sowie gegen Freiformflächen aus Kugel und Torus. Geprüft
//! wird immer der Aufbau, das Netz und das Volumen gegen einen unabhängigen Wert.

use planora_kernel::primitives::{make_box, make_cone, make_cylinder, make_sphere, make_torus};
use planora_kernel::{
    AnalyticKernel, BoolOp, BooleanError, Kernel, Profile, ProfileLoop, Segment, Solid,
    SurfaceKind, edge_surface_tol, merge_same_faces, revolve_sweep, validate,
};
use planora_math::nurbs::NurbsCurve;
use planora_math::{DMat4, DVec2, DVec3, Frame, PI, Tolerance};
use planora_measure::mass_properties;
use planora_mesh::{TessellationOptions, is_watertight, tessellate};
use std::f64::consts::{FRAC_PI_2, FRAC_PI_4};
use std::sync::Arc;

const TOL: Tolerance = Tolerance {
    linear: 1e-6,
    angular: 1e-9,
};
const K: AnalyticKernel = AnalyticKernel { tolerance: TOL };
const OPS: [BoolOp; 3] = [BoolOp::Union, BoolOp::Difference, BoolOp::Intersection];

fn v(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

fn volume(s: &Solid) -> f64 {
    mass_properties(s, 1e-8, &|| false).unwrap().volume
}

fn moved(s: &Solid, m: DMat4) -> Solid {
    s.transformed(&m).unwrap()
}

fn at(x: f64, y: f64, z: f64) -> DMat4 {
    DMat4::from_translation(v(x, y, z))
}

/// Quader von `lo` bis `hi`.
fn block(lo: DVec3, hi: DVec3) -> Solid {
    moved(
        &make_box(hi - lo, &TOL).unwrap(),
        DMat4::from_translation(lo),
    )
}

fn squeezed(s: &Solid, k: DVec3) -> Solid {
    s.scaled(DVec3::ZERO, k).unwrap()
}

/// Zylinder um z, Höhe von −`h` bis `h`.
fn post(r: f64, h: f64) -> Solid {
    moved(&make_cylinder(r, 2.0 * h, &TOL).unwrap(), at(0.0, 0.0, -h))
}

/// Zylinder, dessen Achse in der xy-Ebene um `turn` gegen x gedreht liegt, mittig in `c`.
fn bore(r: f64, h: f64, turn: f64, c: DVec3) -> Solid {
    moved(
        &post(r, h),
        DMat4::from_translation(c)
            * DMat4::from_rotation_z(turn)
            * DMat4::from_rotation_y(FRAC_PI_2),
    )
}

fn check(name: &str, s: &Solid, want: f64, rel: f64) {
    validate(s).unwrap_or_else(|e| panic!("{name}: {e}"));
    let options = TessellationOptions {
        chord_tolerance: 0.01,
    };
    let mesh = tessellate(s, &options).unwrap_or_else(|e| panic!("{name}: {e}"));
    assert!(is_watertight(&mesh, 1e-7), "{name}: Netz offen");
    let got = volume(s);
    assert!(
        (got - want).abs() < rel * want,
        "{name}: {got} statt {want}"
    );
    let rough = planora_mesh::mass_properties(&mesh).volume;
    assert!(
        (rough - want).abs() < 0.02 * want,
        "{name}: Netz {rough} statt {want}"
    );
}

/// Alle drei Operationen in beiden Reihenfolgen gegen die Volumen von `a`, `b` und ihrem Schnitt.
fn check_all(name: &str, a: &Solid, b: &Solid, common: f64, rel: f64) {
    let (va, vb) = (volume(a), volume(b));
    for (x, y, vx, name) in [
        (a, b, va, format!("{name}, a·b")),
        (b, a, vb, format!("{name}, b·a")),
    ] {
        for op in OPS {
            let want = match op {
                BoolOp::Union => va + vb - common,
                BoolOp::Difference => vx - common,
                BoolOp::Intersection => common,
            };
            let name = format!("{name} {op:?}");
            let s = K
                .boolean(x, y, op)
                .unwrap_or_else(|e| panic!("{name}: {e}"));
            check(&name, &s, want, rel);
        }
    }
}

/// Vergleich mit dem nicht skalierten Paar: Das gemeinsame Volumen ist das Produkt der Faktoren.
fn check_scaled_pair(name: &str, a: &Solid, b: &Solid, k: DVec3, rel: f64) {
    let common = volume(&K.boolean(a, b, BoolOp::Intersection).unwrap()) * k.element_product();
    check_all(name, &squeezed(a, k), &squeezed(b, k), common, rel);
}

/// ∫ über die gemeinsame y-Richtung: elliptischer Zylinder (Halbachsen `a`, `b`) um z und runder
/// Zylinder (Radius `r`) um x, beide länger als der Schnitt.
fn crossing_volume(a: f64, b: f64, r: f64) -> f64 {
    let m = b.min(r);
    let n = 20_000;
    let h = PI / n as f64;
    (0..n)
        .map(|i| {
            let t = -FRAC_PI_2 + (i as f64 + 0.5) * h;
            let y = m * t.sin();
            let x = 2.0 * a * (1.0 - (y / b).powi(2)).max(0.0).sqrt();
            let z = 2.0 * (r * r - y * y).max(0.0).sqrt();
            x * z * m * t.cos() * h
        })
        .sum()
}

#[test]
fn an_elliptic_cylinder_and_a_box() {
    let k = v(2.0, 1.0, 1.0);
    let c = post(5.0, 8.0);
    // Schräg angeschnitten, ganz durchstoßen, bündig aufsitzend.
    for (name, lo, hi) in [
        ("Ecke", v(2.0, 1.0, 3.0), v(9.0, 9.0, 12.0)),
        ("Schlitz", v(-9.0, -1.0, -2.0), v(9.0, 1.5, 2.0)),
        ("bündig", v(-9.0, -2.0, 8.0 - 3.0), v(1.0, 2.0, 8.0)),
        ("Kern", v(-1.0, -1.0, -9.0), v(1.0, 1.0, 9.0)),
    ] {
        check_scaled_pair(name, &c, &block(lo, hi), k, 1e-6);
    }
    // Aufgesetzt: nur eine gemeinsame Fläche.
    let e = squeezed(&c, k);
    let foot = block(v(-12.0, -7.0, 8.0), v(12.0, 7.0, 10.0));
    let s = K.boolean(&e, &foot, BoolOp::Union).unwrap();
    check("aufgesetzt", &s, volume(&e) + volume(&foot), 1e-6);
}

#[test]
fn an_oblique_elliptic_cylinder_and_a_box() {
    let turn = DMat4::from_axis_angle(v(1.0, 2.0, 0.5).normalize(), 0.8);
    let c = moved(&post(5.0, 9.0), turn);
    let b = block(v(-1.0, -3.0, -4.0), v(12.0, 6.0, 5.0));
    check_scaled_pair("schräg", &c, &b, v(2.0, 1.0, 0.7), 1e-6);
}

#[test]
fn an_elliptic_and_a_round_cylinder() {
    let e = squeezed(&post(5.0, 8.0), v(2.0, 1.0, 1.0));
    // Quer: dünner und dicker als der elliptische.
    for r in [2.0, 7.0] {
        let b = bore(r, 14.0, 0.0, DVec3::ZERO);
        check_all(
            &format!("quer r = {r}"),
            &e,
            &b,
            crossing_volume(10.0, 5.0, r),
            2e-6,
        );
    }
    // Gleiche Achse, der runde ganz innen: ein Rohr.
    check_all("Rohr", &e, &post(3.0, 10.0), PI * 9.0 * 16.0, 1e-6);
    // Gleiche Achse, die Mäntel schneiden sich in vier Mantellinien: r² = 100·25 / (25c² + 100s²).
    let r: f64 = 7.0;
    let s = ((2500.0 / (r * r) - 25.0) / 75.0).sqrt();
    let t = s.asin();
    // Kreissektoren um x innen, Ellipsensektoren um y.
    let round = 2.0 * r * r * t;
    let elliptic = 2.0 * 50.0 * (FRAC_PI_2 - (t.sin() / 5.0).atan2(t.cos() / 10.0));
    check_all(
        "gleiche Achse",
        &e,
        &post(r, 10.0),
        (round + elliptic) * 16.0,
        1e-6,
    );
}

#[test]
fn an_elliptic_cone_and_a_box() {
    let k = v(2.0, 1.0, 1.0);
    let c = make_cone(6.0, 10.0, &TOL).unwrap();
    for (name, lo, hi) in [
        ("Spitze ab", v(-9.0, -9.0, 5.0), v(9.0, 9.0, 12.0)),
        ("Viertel", v(0.5, 0.7, -1.0), v(9.0, 9.0, 12.0)),
        ("Durchbruch", v(-9.0, -1.0, 2.0), v(9.0, 1.0, 4.0)),
    ] {
        check_scaled_pair(name, &c, &block(lo, hi), k, 2e-6);
    }
}

#[test]
fn an_elliptic_cone_and_a_round_cylinder() {
    let c = make_cone(6.0, 10.0, &TOL).unwrap();
    let e = squeezed(&c, v(2.0, 1.0, 1.0));
    let b = bore(1.2, 14.0, 0.0, v(0.0, 0.0, 3.0));
    let cut = K.boolean(&e, &b, BoolOp::Intersection).unwrap();
    // Länge entlang x durch den Kegel, über den Kreis summiert.
    let (n, m) = (400, 400);
    let mut want = 0.0;
    for i in 0..n {
        let rho = 1.2 * (i as f64 + 0.5) / n as f64;
        for j in 0..m {
            let t = 2.0 * PI * j as f64 / m as f64;
            let (y, z) = (rho * t.cos(), 3.0 + rho * t.sin());
            let r = 6.0 - 0.6 * z;
            want += 4.0 * (r * r - y * y).sqrt() * rho;
        }
    }
    want *= (1.2 / n as f64) * (2.0 * PI / m as f64);
    check("Schnitt", &cut, want, 1e-5);
    check_all("Kegel quer", &e, &b, volume(&cut), 1e-5);
}

#[test]
fn sphere_and_torus_as_freeform() {
    let k = v(1.5, 1.0, 0.8);
    let ball = make_sphere(5.0, &TOL).unwrap();
    let ring = make_torus(7.0, 2.0);
    let b = block(v(1.0, -2.0, -1.0), v(12.0, 12.0, 9.0));
    check_scaled_pair("Kugel", &ball, &b, k, 1e-5);
    check_scaled_pair("Torus", &ring, &b, k, 1e-5);
    // Auch rund: Wo sich die beiden Nähte kreuzen, bleibt von einer ein Schlitz stehen.
    let common = volume(&K.boolean(&ring, &b, BoolOp::Intersection).unwrap());
    check_all("runder Torus", &ring, &b, common, 1e-5);
}

/// Zwei Hälften desselben elliptischen Zylinders oder Kegels werden wieder ein Mantel mit einer
/// Naht, wie beim runden (`merge_same_faces`).
#[test]
fn two_halves_of_an_elliptic_cylinder_join_again() {
    let cone = make_cone(6.0, 10.0, &TOL).unwrap();
    let stub = K
        .boolean(
            &cone,
            &block(v(-9.0, -9.0, 5.0), v(9.0, 9.0, 12.0)),
            BoolOp::Difference,
        )
        .unwrap();
    for (name, whole) in [("Zylinder", post(5.0, 8.0)), ("Kegelstumpf", stub)] {
        for k in [v(2.0, 1.0, 1.0), v(1.0, 3.0, 0.5)] {
            for cut in [0.0, 1.3] {
                let e = squeezed(&whole, k);
                let side = block(v(-40.0, cut, -40.0), v(40.0, 40.0, 40.0));
                let a = K.boolean(&e, &side, BoolOp::Difference).unwrap();
                let b = K.boolean(&e, &side, BoolOp::Intersection).unwrap();
                let name = format!("{name} {k} {cut}");
                assert!((volume(&a) + volume(&b) - volume(&e)).abs() < 1e-6 * volume(&e));
                let joined = K.boolean(&a, &b, BoolOp::Union).unwrap();
                check(&name, &joined, volume(&e), 1e-6);
                // Der Kegel zerfällt neben der Achse längs einer Hyperbel; solche Stücke bleiben
                // getrennt, auch beim runden.
                if cut != 0.0 && name.starts_with("Kegel") {
                    continue;
                }
                let one = merge_same_faces(&joined, &TOL).expect("gleiche Flächen");
                check(&name, &one, volume(&e), 1e-6);
                assert_eq!(one.faces.len(), 3, "{name}");
                // Neben der alten Naht geschnitten, bleiben deren Ecken auf den Rändern stehen
                // (wie beim runden Zylinder).
                let edges = if cut == 0.0 { 3 } else { 5 };
                assert_eq!(one.edges.len(), edges, "{name}");
            }
        }
    }
}

/// Getrennt stehende Flächen gleicher Art verschmelzen nicht.
#[test]
fn different_elliptic_mantles_stay_apart() {
    let half = |k: DVec3, up: bool| {
        let (lo, hi) = if up { (0.0, 40.0) } else { (-40.0, 0.0) };
        K.boolean(
            &squeezed(&post(5.0, 8.0), k),
            &block(v(-40.0, lo, -40.0), v(40.0, hi, 40.0)),
            BoolOp::Intersection,
        )
        .unwrap()
    };
    // Gleiche große Halbachse, verschiedene kleine.
    let (a, b) = (half(v(2.0, 1.0, 1.0), true), half(v(2.0, 0.6, 1.0), false));
    let joined = K.boolean(&a, &b, BoolOp::Union).unwrap();
    let one = merge_same_faces(&joined, &TOL).expect("die Deckel werden eins");
    check("verschieden", &one, volume(&a) + volume(&b), 1e-6);
    let mantles = one
        .faces
        .iter()
        .filter(|(_, f)| f.surface.kind() == SurfaceKind::EllipticCylinder);
    assert_eq!(mantles.count(), 2);
}

/// Zwei gleiche, sich kreuzende Bohrungen: erst bohren und dann skalieren oder umgekehrt.
#[test]
fn equal_crossing_bores_in_a_scaled_body() {
    for turn in [FRAC_PI_2, FRAC_PI_4] {
        let body = block(v(-30.0, -15.0, -5.0), v(30.0, 15.0, 5.0));
        let bores = [
            bore(2.0, 40.0, 0.0, DVec3::ZERO),
            bore(2.0, 40.0, turn, DVec3::ZERO),
        ];
        let drill = |body: &Solid, bores: &[Solid]| {
            bores.iter().fold(body.clone(), |s, b| {
                K.boolean(&s, b, BoolOp::Difference)
                    .unwrap_or_else(|e| panic!("{turn}: {e}"))
            })
        };
        let plain = drill(&body, &bores);
        // Gemeinsam ist beiden der Steinmetzkörper: 16 r³ / (3 sin). Die zweite Bohrung tritt durch
        // die Längsseiten aus (y = ±15).
        let common = 16.0 * 8.0 / (3.0 * turn.sin());
        let (l1, l2) = (60.0, 30.0 / turn.sin());
        let want = 18000.0 - PI * 4.0 * (l1 + l2) + common;
        check("ohne Maßstab", &plain, want, 1e-6);
        for k in [v(2.0, 1.0, 1.0), v(1.0, 1.0, 1.7), v(1.0, 0.4, 1.0)] {
            let name = format!("{turn} {k}");
            let want = want * k.element_product();
            check(&format!("{name} danach"), &squeezed(&plain, k), want, 1e-6);
            let bores: Vec<Solid> = bores.iter().map(|b| squeezed(b, k)).collect();
            let first = drill(&squeezed(&body, k), &bores);
            check(&format!("{name} davor"), &first, want, 1e-6);
        }
    }
}

/// Ein Körper mit elliptischen Flächen bleibt nach mehreren Schritten brauchbar.
#[test]
fn a_scaled_body_can_be_worked_on() {
    let e = squeezed(&post(5.0, 8.0), v(2.0, 1.0, 1.0));
    let tube = K.boolean(&e, &post(3.0, 10.0), BoolOp::Difference).unwrap();
    let half = K
        .boolean(
            &tube,
            &block(v(-20.0, 0.0, -20.0), v(20.0, 20.0, 20.0)),
            BoolOp::Intersection,
        )
        .unwrap();
    let plain = 0.5 * PI * (50.0 - 9.0) * 16.0;
    check("halbes Rohr", &half, plain, 1e-6);
    let again = half.scaled(v(1.0, 2.0, 3.0), v(0.5, 1.0, 1.0)).unwrap();
    check("zurück", &again, 0.5 * plain, 1e-6);
    let kinds: Vec<SurfaceKind> = again.faces.iter().map(|(_, f)| f.surface.kind()).collect();
    assert!(
        kinds.contains(&SurfaceKind::Cylinder) && kinds.contains(&SurfaceKind::EllipticCylinder)
    );
    let slot = block(v(-9.0, -1.0, -2.0), v(9.0, 9.0, 2.0));
    let cut = K.boolean(&again, &slot, BoolOp::Difference).unwrap();
    check("geschlitzt", &cut, 0.5 * plain * 0.75, 1e-6);
}

/// Berührung ohne Durchdringung ändert nichts; nicht lösbare Schnitte sind Fehler, kein Körper.
#[test]
fn touching_changes_nothing() {
    let e = squeezed(&post(5.0, 8.0), v(2.0, 1.0, 1.0));
    let beside = block(v(-3.0, 5.0, -3.0), v(3.0, 9.0, 3.0));
    let s = K.boolean(&e, &beside, BoolOp::Difference).unwrap();
    check("berührt", &s, volume(&e), 1e-9);
    assert_eq!(s.faces.len(), 3);
    match K.boolean(&e, &beside, BoolOp::Intersection) {
        Err(BooleanError::EmptyResult) => {}
        other => panic!("{other:?}"),
    }
}

/// Volumen aus einem feinen Netz, mit seiner Genauigkeit; sonst genau. Eine Freiformfläche mit
/// Loch misst planora-measure falsch, wenn das Loch in einer anderen Periode liegt als der Rand.
fn sure_volume(s: &Solid) -> (f64, f64) {
    sure_volume_at(s, 0.01)
}

fn sure_volume_at(s: &Solid, chord_tolerance: f64) -> (f64, f64) {
    let holes =
        |f: &planora_kernel::Face| f.surface.kind() == SurfaceKind::Nurbs && !f.inner.is_empty();
    if !s.faces.iter().any(|(_, f)| holes(f)) {
        return (volume(s), 1e-5);
    }
    let options = TessellationOptions { chord_tolerance };
    let volume = tessellate(s, &options)
        .map_or(f64::NAN, |mesh| planora_mesh::mass_properties(&mesh).volume);
    (volume, 1e-2)
}

/// Zufällige Paare (feste Startwerte) aus skalierten und runden Körpern in beliebiger Lage: Jedes
/// Ergebnis ist ein gültiger, dichter Körper, und die Volumen von Vereinigung, Differenz und Schnitt
/// passen zusammen. Eine Ablehnung ist erlaubt, aber selten; ein stiller Fehler nie.
#[test]
fn random_pairs_are_consistent_or_refused() {
    const PAIRS: usize = 60;
    let mut state = 0x9e37_79b9_7f4a_7c15_u64;
    let mut next = move |lo: f64, hi: f64| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        lo + (hi - lo) * (state >> 11) as f64 / (1u64 << 53) as f64
    };
    let mut pairs = Vec::new();
    for i in 0..PAIRS {
        let mut place = |s: Solid, by: f64| {
            let axis = v(next(-1.0, 1.0), next(-1.0, 1.0), next(-1.0, 1.0)).normalize();
            let to = v(next(-by, by), next(-by, by), next(-by, by));
            moved(
                &s,
                DMat4::from_translation(to) * DMat4::from_axis_angle(axis, next(0.0, 3.0)),
            )
        };
        let shape = |k: usize| match k {
            0 => post(4.0, 7.0),
            1 => make_cone(5.0, 12.0, &TOL).unwrap(),
            _ => block(v(-4.0, -3.0, -5.0), v(4.0, 3.0, 5.0)),
        };
        // Zylinder und Kegel gegen Zylinder, Kegel, Quader, Kugel und Torus; der Partner jedes
        // zweite Mal ebenfalls skaliert (Kugel und Torus dann Freiform).
        let (kind, both) = (i / 2 % 5, i / 10 % 2 == 1);
        let a = place(shape(i % 2), 1.0);
        let b = place(
            match kind {
                3 => make_sphere(4.0, &TOL).unwrap(),
                4 => make_torus(5.0, 1.5),
                k => shape(k),
            },
            4.0,
        );
        let mut k = || next(0.3, 2.5);
        let a = squeezed(&a, v(k(), k(), k()));
        let b = if both {
            squeezed(&b, v(k(), k(), k()))
        } else {
            b
        };
        pairs.push((format!("Paar {i}"), a, b));
    }
    let threads = 4;
    let found: Vec<Found> = std::thread::scope(|scope| {
        let work: Vec<_> = (0..threads)
            .map(|t| {
                let pairs = &pairs;
                scope.spawn(move || {
                    let mine = pairs.iter().skip(t).step_by(threads);
                    mine.map(|(name, a, b)| try_pair(name, a, b))
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        work.into_iter().flat_map(|w| w.join().unwrap()).collect()
    });
    let wrong: Vec<_> = found.iter().flat_map(|f| &f.wrong).collect();
    let refused: Vec<_> = found.iter().flat_map(|f| &f.refused).collect();
    assert!(wrong.is_empty(), "{wrong:#?}\n{refused:#?}");
    assert!(refused.len() <= PAIRS / 20, "{refused:#?}");
}

#[derive(Default)]
struct Found {
    wrong: Vec<String>,
    refused: Vec<String>,
}

fn try_pair(name: &str, a: &Solid, b: &Solid) -> Found {
    let mut found = Found::default();
    let (va, vb) = (volume(a), volume(b));
    let (common, common_rel) = match K.boolean(a, b, BoolOp::Intersection) {
        Ok(s) => sure_volume(&s),
        Err(BooleanError::EmptyResult) => (0.0, 0.0),
        Err(e) => {
            found.refused.push(format!("{name}: {e}"));
            return found;
        }
    };
    for (x, y, op, want) in [
        (a, b, BoolOp::Union, va + vb - common),
        (a, b, BoolOp::Difference, va - common),
        (b, a, BoolOp::Difference, vb - common),
        (b, a, BoolOp::Intersection, common),
    ] {
        let s = match K.boolean(x, y, op) {
            Ok(s) => s,
            Err(BooleanError::EmptyResult) if want < 1e-5 * (va + vb) => continue,
            Err(e) => {
                found.refused.push(format!("{name} {op:?}: {e}"));
                continue;
            }
        };
        let mut wrong = |what: String| found.wrong.push(format!("{name} {op:?}: {what}"));
        if let Err(e) = validate(&s) {
            wrong(e.to_string());
        }
        let options = TessellationOptions {
            chord_tolerance: 0.01,
        };
        match tessellate(&s, &options) {
            Ok(mesh) if is_watertight(&mesh, 1e-7) => {}
            Ok(_) => wrong("Netz offen".into()),
            Err(e) => {
                wrong(e.to_string());
                continue;
            }
        }
        let (got, rel) = sure_volume(&s);
        let near = (got - want).abs() < rel.max(common_rel) * (va + vb);
        if !near {
            wrong(format!("Volumen {got} statt {want}"));
        }
    }
    found
}

/// Größter Abstand der Kanten zu ihren Flächen, dicht abgetastet, und der Kantenenden zu ihren
/// Ecken; je als Anteil des Erlaubten.
fn worst_gap(s: &Solid) -> f64 {
    let mut worst: f64 = 0.0;
    for (_, f) in s.faces.iter() {
        for h in std::iter::once(&f.outer)
            .chain(&f.inner)
            .flat_map(|l| &l.half_edges)
        {
            let e = &s.edges[h.edge];
            let limit = edge_surface_tol(&e.curve, &f.surface, &TOL);
            for i in 0..=400 {
                let t = e.t0 + (e.t1 - e.t0) * f64::from(i) / 400.0;
                worst = worst.max(f.surface.implicit(e.curve.point(t)).abs() / limit);
            }
        }
    }
    for (_, e) in s.edges.iter() {
        for (t, v) in [(e.t0, e.start), (e.t1, e.end)] {
            worst = worst.max(e.curve.point(t).distance(s.vertices[v].point) / 2e-5);
        }
    }
    worst
}

/// Körper mit angenäherten Schnittkanten: Bohrung durch einen Ring, Ring aus einem Zylinder,
/// Freiformkörper gegen Zylinder und Quader, gekreuzte Zylinder.
fn cut_bodies() -> Vec<(&'static str, Solid)> {
    let ring = make_torus(7.0, 2.0);
    let ball = squeezed(&make_sphere(5.0, &TOL).unwrap(), v(1.3, 1.0, 0.8));
    let cut = |a: &Solid, b: &Solid| K.boolean(a, b, BoolOp::Difference).unwrap();
    let post_at = |r: f64, x: f64| moved(&post(r, 12.0), at(x, 0.4, 0.0));
    vec![
        (
            "Zylinder ohne Ring",
            cut(&post_at(6.0, 1.0), &moved(&ring, at(0.0, 0.0, 1.0))),
        ),
        ("Ring mit Bohrung", cut(&ring, &post_at(1.2, 7.3))),
        (
            "Ring angeschnitten",
            cut(&ring, &bore(3.0, 20.0, 0.3, v(0.0, 6.0, 1.5))),
        ),
        ("Freiform mit Bohrung", cut(&ball, &post_at(2.0, 2.5))),
        (
            "Freiform mit Ecke",
            cut(&ball, &block(v(1.0, 1.0, -9.0), v(9.0, 9.0, 9.0))),
        ),
        (
            "gekreuzte Zylinder",
            cut(&post(5.0, 8.0), &bore(3.0, 20.0, 0.4, v(0.0, 0.7, 0.0))),
        ),
    ]
}

/// Vergrößern vergrößert den Restfehler angenäherter Schnittkanten; sie werden auf den Flächen neu
/// gerechnet, gleichmäßig und entlang einer Achse.
#[test]
fn enlarged_cut_bodies_stay_within_tolerance() {
    let bodies = cut_bodies();
    let wrong: Vec<String> = std::thread::scope(|scope| {
        let work: Vec<_> = bodies
            .iter()
            .map(|(name, body)| scope.spawn(move || enlarged(name, body)))
            .collect();
        work.into_iter().flat_map(|w| w.join().unwrap()).collect()
    });
    assert!(wrong.is_empty(), "{wrong:#?}");
}

fn enlarged(name: &str, body: &Solid) -> Vec<String> {
    let mut wrong = Vec::new();
    let (before, rel) = sure_volume(body);
    let factors = [
        DVec3::splat(10.0),
        DVec3::splat(25.4),
        DVec3::splat(100.0),
        v(10.0, 1.0, 1.0),
        v(1.0, 1.0, 25.4),
        v(26.8, 1.0, 1.0),
        v(100.0, 1.0, 1.0),
    ];
    for k in factors {
        let mut fail = |what: String| wrong.push(format!("{name} {k}: {what}"));
        let out = match body.scaled(v(1.0, 2.0, 3.0), k) {
            Ok(s) => s,
            Err(e) => {
                fail(format!("{e:?}"));
                continue;
            }
        };
        if let Err(e) = validate(&out) {
            fail(e.to_string());
        }
        let gap = worst_gap(&out);
        if gap.is_nan() || gap > 1.0 {
            fail(format!("{gap:.2}-faches der Toleranz"));
        }
        let chord_tolerance = 0.01 * k.max_element().sqrt();
        let options = TessellationOptions { chord_tolerance };
        match tessellate(&out, &options) {
            Ok(m) if is_watertight(&m, 1e-7) => {}
            Ok(_) => fail("Netz offen".into()),
            Err(e) => fail(e.to_string()),
        }
        let (got, want) = (
            sure_volume_at(&out, chord_tolerance).0,
            before * k.element_product(),
        );
        let near = (got - want).abs() < 2.0 * rel * want;
        if !near {
            fail(format!("Volumen {got} statt {want}"));
        }
    }
    wrong
}

/// Ring minus Ring in Lagen, die eine Zufallssuche gefunden hat. Bei „schräg“ und „über die Naht“
/// läuft eine Schnittkante über die Naht ihrer geschlossenen Kurve.
fn ring_cuts() -> Vec<(&'static str, Solid)> {
    let cut = |a: &Solid, b: &Solid| K.boolean(a, b, BoolOp::Difference).unwrap();
    let tilted = |offset: DMat4, angle: f64| offset * DMat4::from_rotation_x(angle);
    vec![
        (
            "flach versetzt",
            cut(
                &make_torus(7.2, 1.68),
                &moved(&make_torus(6.64, 1.44), at(-2.24, -1.46, 0.17)),
            ),
        ),
        (
            "fast gleich",
            cut(
                &make_torus(6.17, 1.36),
                &moved(&make_torus(6.4, 1.26), at(-1.65, 2.69, -0.76)),
            ),
        ),
        (
            "schräg",
            cut(
                &moved(
                    &make_torus(4.95, 1.86),
                    tilted(at(-1.78, -1.37, 0.41), 0.233),
                ),
                &make_torus(5.13, 1.17),
            ),
        ),
        (
            "über die Naht",
            cut(
                &moved(
                    &make_torus(6.74, 1.65),
                    tilted(at(-2.51, -0.48, 1.43), 0.813),
                ),
                &make_torus(7.81, 1.16),
            ),
        ),
    ]
}

/// Ringe minus Ringe, gestaucht und vergrößert: Stauchen bringt keine Kante von ihren Flächen ab
/// (der Fußpunkt auf der dünnen Fläche darf nicht auf der Gegenseite landen).
#[test]
fn ring_cuts_scale_without_refusal() {
    let factors = [
        v(1.0, 1.0, 0.04),
        v(1.0, 1.0, 0.02),
        v(1.0, 1.0, 0.01),
        v(1.0, 0.04, 1.0),
        v(1.0, 0.01, 1.0),
        DVec3::splat(25.4),
        v(19.15, 1.0, 1.0),
        v(1.0, 1.0, 24.36),
    ];
    let check = |name: &str, body: &Solid| {
        let mut wrong = Vec::new();
        for k in factors {
            match body.scaled(DVec3::ZERO, k) {
                Ok(out) => {
                    let gap = worst_gap(&out);
                    if gap.is_nan() || gap > 1.0 {
                        wrong.push(format!("{name} {k}: {gap:.2}-faches der Toleranz"));
                    }
                }
                Err(e) => wrong.push(format!("{name} {k}: {e:?}")),
            }
        }
        wrong
    };
    let bodies = ring_cuts();
    let wrong: Vec<String> = std::thread::scope(|scope| {
        let work: Vec<_> = bodies
            .iter()
            .map(|(name, body)| scope.spawn(|| check(name, body)))
            .collect();
        work.into_iter().flat_map(|w| w.join().unwrap()).collect()
    });
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// Eiförmiger Körper minus Zylinder, dessen Wand durch den Pol geht: Radius und Drehung um Z.
fn cut_through_pole(radius: f64, turn: f64) -> Solid {
    let egg = squeezed(&make_sphere(4.0, &TOL).unwrap(), v(1.3, 1.0, 0.8));
    let place = DMat4::from_rotation_z(turn) * at(radius, 0.0, -15.0);
    let tool = moved(&make_cylinder(radius, 30.0, &TOL).unwrap(), place);
    K.boolean(&egg, &tool, BoolOp::Difference).unwrap()
}

/// Kanten durch den Pol einer Freiformfläche: Stauchen wird nie abgelehnt, Vergrößern gelingt, und
/// jedes Ergebnis ist gültig, dicht vernetzt und hat das Volumen mal die Faktoren.
#[test]
fn cuts_through_a_pole_scale() {
    let factors = [
        v(1.0, 1.0, 0.5),
        v(1.0, 1.0, 0.1),
        v(1.0, 1.0, 0.05),
        v(1.0, 1.0, 0.02),
        v(1.0, 0.1, 1.0),
        v(0.05, 1.0, 1.0),
        v(0.3, 0.7, 0.1),
        v(10.0, 1.0, 1.0),
        v(1.0, 10.0, 1.0),
        v(10.0, 10.0, 1.0),
        DVec3::splat(10.0),
    ];
    let check = |radius: f64, turn: f64| {
        let body = cut_through_pole(radius, turn);
        let measure = |s: &Solid, chord_tolerance: f64| {
            let mesh = tessellate(s, &TessellationOptions { chord_tolerance })?;
            let volume = planora_mesh::mass_properties(&mesh).volume;
            Ok::<_, planora_mesh::MeshError>((volume, is_watertight(&mesh, 1e-5)))
        };
        let (before, _) = measure(&body, 0.004).unwrap();
        let mut wrong = Vec::new();
        for k in factors {
            let mut fail = |what: String| wrong.push(format!("r {radius} um {turn} {k}: {what}"));
            let out = match body.scaled(DVec3::ZERO, k) {
                Ok(s) => s,
                Err(e) => {
                    fail(format!("{e:?}"));
                    continue;
                }
            };
            if let Err(e) = validate(&out) {
                fail(e.to_string());
            }
            let chord = 0.004 * k.max_element().max(1.0).sqrt() * k.min_element().min(1.0).sqrt();
            match measure(&out, chord) {
                Ok((got, dense)) => {
                    let want = before * k.element_product();
                    if !dense {
                        fail("Netz offen".into());
                    }
                    let near = (got - want).abs() < 0.02 * want;
                    if !near {
                        fail(format!("Volumen {got} statt {want}"));
                    }
                }
                Err(e) => fail(e.to_string()),
            }
        }
        wrong
    };
    let cuts = [
        (1.5, 0.0),
        (1.5, 0.7),
        (1.5, 2.68),
        (1.5, 5.69),
        (1.0, 2.0),
        (2.0, 4.0),
        (1.2, 5.0),
    ];
    let wrong: Vec<String> = std::thread::scope(|scope| {
        let work: Vec<_> = cuts
            .map(|(r, a)| scope.spawn(move || check(r, a)))
            .into_iter()
            .collect();
        work.into_iter().flat_map(|w| w.join().unwrap()).collect()
    });
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// Schnitte durch den Pol schon gestauchter Kugeln: Der Fußpunkt neben dem Pol muss als Pol gelten,
/// sonst findet der Beschnitt dort keinen eindeutigen Anschluss.
#[test]
fn a_squashed_ball_can_be_cut_through_its_pole() {
    let mut wrong = Vec::new();
    for k in [
        v(1.3, 1.0, 0.8),
        v(1.0, 1.0, 0.1),
        v(1.3, 1.0, 0.05),
        v(1.0, 0.1, 1.0),
    ] {
        let ball = squeezed(&make_sphere(4.0, &TOL).unwrap(), k);
        for radius in [0.7, 1.0, 1.5] {
            for turn in [0.1, 0.65, 0.82, 5.69] {
                let place = DMat4::from_rotation_z(turn) * at(radius, 0.0, -15.0);
                let tool = moved(&make_cylinder(radius, 30.0, &TOL).unwrap(), place);
                let valid = K
                    .boolean(&ball, &tool, BoolOp::Difference)
                    .map_err(|e| format!("{e:?}"))
                    .and_then(|s| validate(&s).map_err(|e| e.to_string()));
                if let Err(e) = valid {
                    wrong.push(format!("{k} r {radius} um {turn}: {e}"));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// Profil aus einem Spline und der Sehne zurück zum Anfang.
fn spline_profile(points: &[(f64, f64)]) -> Profile {
    let q: Vec<DVec3> = points.iter().map(|a| v(a.0, a.1, 0.0)).collect();
    let t: Vec<f64> = (0..q.len()).map(|i| i as f64).collect();
    let curve = Arc::new(NurbsCurve::natural_cubic(&q, &t).unwrap());
    let start = DVec2::new(points[0].0, points[0].1);
    Profile {
        outer: ProfileLoop {
            start,
            segments: vec![Segment::Nurbs { curve }, Segment::Line { to: start }],
        },
        holes: vec![],
    }
}

/// Teilweise gedrehte Splineprofile (offene Freiformflächen, mit Pol und ohne: „Vase“) und ein
/// gezogener Flügel.
fn open_bodies() -> Vec<(String, Solid)> {
    let egg = [(0.0, -4.0), (3.0, -2.6), (4.0, 0.0), (3.0, 2.6), (0.0, 4.0)];
    let cone = [(0.0, -5.0), (2.0, -2.0), (3.0, 0.5), (1.5, 3.0), (0.0, 6.0)];
    let bowl = [
        (0.0, 0.0),
        (3.0, 1.0),
        (5.0, 3.5),
        (4.6, 3.9),
        (2.8, 1.8),
        (0.0, 0.8),
    ];
    let dimple = [
        (0.0, -1.0),
        (3.0, -0.5),
        (5.0, -1.0),
        (4.0, 2.0),
        (2.0, 2.0),
        (1.0, 0.4),
        (0.0, 0.0),
    ];
    let vase = [(1.0, -3.0), (3.0, -2.0), (4.0, 0.0), (2.5, 2.0), (1.0, 3.0)];
    let mut out = Vec::new();
    let profiles: [(&str, &[(f64, f64)]); 5] = [
        ("Ei", &egg),
        ("Kegel", &cone),
        ("Schale", &bowl),
        ("Delle", &dimple),
        ("Vase", &vase),
    ];
    for (name, points) in profiles {
        for sweep in [FRAC_PI_2, 4.0] {
            let body = revolve_sweep(&spline_profile(points), &Frame::WORLD, 0.0, sweep, &TOL);
            out.push((format!("{name} {sweep:.1}"), body.unwrap()));
        }
    }
    let wing = [
        (0.0, 0.0),
        (1.0, 2.0),
        (6.0, 2.5),
        (9.0, 0.5),
        (5.0, -1.5),
        (0.4, -0.6),
    ];
    let wing = K.extrude(&spline_profile(&wing), &Frame::WORLD, 12.0);
    out.push(("Flügel".into(), wing.unwrap()));
    out
}

/// Offene Freiformflächen: Stauchen bis 0,01 und Vergrößern um 10 entlang einer oder zweier Achsen
/// werden nie abgelehnt und geben gültige, dicht vernetzbare Körper mit dem Volumen mal die Faktoren.
/// Die Delle ist zusätzlich durch ihren Pol geschnitten.
#[test]
fn open_faces_scale_along_any_axis() {
    let mut bodies = open_bodies();
    for (name, body) in open_bodies() {
        if !name.starts_with("Delle") {
            continue;
        }
        for (radius, turn) in [(1.0, 0.3), (1.5, 2.0), (0.6, 4.0)] {
            let place = DMat4::from_rotation_y(turn)
                * at(radius, 20.0, 0.0)
                * DMat4::from_rotation_x(FRAC_PI_2);
            let tool = moved(&make_cylinder(radius, 40.0, &TOL).unwrap(), place);
            // Manche Lagen lehnt schon der Schnitt ab (Berührung an der offenen Kante).
            if let Ok(cut) = K.boolean(&body, &tool, BoolOp::Difference) {
                bodies.push((format!("{name} ohne Zylinder {radius}"), cut));
            }
        }
    }
    assert!(bodies.len() >= open_bodies().len() + 3, "{}", bodies.len());
    let mut factors = vec![DVec3::splat(10.0)];
    for f in [0.1, 0.03, 0.01, 10.0] {
        factors.extend([v(1.0, f, 1.0), v(f, 1.0, 1.0), v(1.0, 1.0, f)]);
    }
    factors.extend([v(10.0, 1.0, 10.0), v(10.0, 10.0, 1.0), v(1.0, 10.0, 10.0)]);
    let measure = |s: &Solid, chord_tolerance: f64| {
        let mesh = tessellate(s, &TessellationOptions { chord_tolerance })?;
        let volume = planora_mesh::mass_properties(&mesh).volume;
        Ok::<_, planora_mesh::MeshError>((volume, is_watertight(&mesh, 1e-5)))
    };
    let chord = |k: DVec3| 0.02 * k.max_element().sqrt() * k.min_element().sqrt();
    let check = |name: &str, body: &Solid| {
        let (before, dense) = measure(body, 0.01).unwrap();
        assert!(dense, "{name}");
        let mut wrong = Vec::new();
        for &k in &factors {
            let mut fail = |what: String| wrong.push(format!("{name} {k}: {what}"));
            let out = match body.scaled(DVec3::ZERO, k) {
                Ok(s) => s,
                Err(e) => {
                    fail(format!("{e:?}"));
                    continue;
                }
            };
            if let Err(e) = validate(&out) {
                fail(e.to_string());
            }
            match measure(&out, chord(k)) {
                Ok((got, dense)) => {
                    let want = before * k.element_product();
                    if !dense {
                        fail("Netz offen".into());
                    }
                    let near = (got - want).abs() < 0.015 * want;
                    if !near {
                        fail(format!("Volumen {got} statt {want}"));
                    }
                }
                Err(e) => fail(e.to_string()),
            }
        }
        wrong
    };
    // Höchstens vier Körper gleichzeitig.
    let wrong: Vec<String> = std::thread::scope(|scope| {
        let (bodies, check) = (&bodies, &check);
        let work: Vec<_> = (0..4)
            .map(|first| {
                scope.spawn(move || {
                    let mine = bodies.iter().skip(first).step_by(4);
                    mine.flat_map(|(name, body)| check(name, body))
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        work.into_iter().flat_map(|w| w.join().unwrap()).collect()
    });
    assert!(wrong.is_empty(), "{wrong:#?}");
}
