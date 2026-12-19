//! Querbohrung, T-Stück und Kreuzstück (TP 6 Raumkurven, Task 5): Zylinder gegen Zylinder im
//! Booleschen Weg mit dem exakten Schnitt. Aufbau und Sollwerte aus der Fusion-Messung
//! (Spec 2026-12-17-tp6-raumkurven-design.md, Abschnitt 6, „Messwerte“): Welle r = 10, Achse z,
//! z −20 … 20; Werkzeugzylinder entlang x von −30 bis 30 (Fall 4 nur 0 … 30). Fälle 1–3 und 7
//! sind Differenzen, 4–6 Vereinigungen.
//!
//! **Zählung:** Unser Kernel stellt einen Zylindermantel mit einer Nahtkante dar und teilt
//! geschlossene Kurven an der Naht (eine Ecke je Nahtkreuzung). Fusion zählt beides nicht. Die
//! Sollzahlen von Fusion werden darum mit [`fusion_counts`] verglichen: Nahtkanten fallen weg,
//! und Kanten, die an einer Ecke glatt ineinander übergehen (dieselbe Kurve, nur an der Naht
//! geteilt), zählen als eine; eine geschlossene Kante ohne echte Ecke hat eine Ecke (wie Fusion).
//! Ecken mit Knick (Kreuzungspunkte der Ellipsen, Berührpunkt der Acht) bleiben.
//!
//! **Volumen:** Die Fusion-Werte der Fälle mit Freiformkanten (1–3, 6, 7) weichen um 3e-5 bis
//! 1,2e-4 relativ vom exakten Wert ab (vermutlich rechnet Fusion die Masseneigenschaften dort
//! genähert); unsere Werte treffen den exakten Wert, ein eindimensionales Integral über die
//! Bohrung, auf 1e-6 relativ. Geprüft wird darum gegen den exakten Wert auf 1e-6 und gegen
//! Fusion auf [`FUSION_VOLUME_REL`]. Fälle 4 und 5 (Ellipsenkanten) trifft auch Fusion auf 1e-6.

use planora_kernel::*;
use planora_math::*;

mod fusion_count;
use fusion_count::{fusion_counts, has_freeform};

/// Abweichung der Fusion-Volumen vom exakten Wert (gemessen höchstens 1,2e-4 relativ, Fall 1).
const FUSION_VOLUME_REL: f64 = 2e-4;

fn k() -> AnalyticKernel {
    AnalyticKernel::default()
}

/// Welle r = 10, Achse z, z −20 … 20.
fn shaft() -> Solid {
    k().transform(
        &k().make_cylinder(10.0, 40.0).unwrap(),
        &DMat4::from_translation(DVec3::new(0.0, 0.0, -20.0)),
    )
    .unwrap()
}

/// Werkzeugzylinder mit Radius `r` entlang x von `x0` bis `x1`, Achse bei `y` (z = 0).
fn tool_x(r: f64, y: f64, x0: f64, x1: f64) -> Solid {
    k().transform(
        &k().make_cylinder(r, x1 - x0).unwrap(),
        &(DMat4::from_translation(DVec3::new(x0, y, 0.0)) * DMat4::from_rotation_y(PI / 2.0)),
    )
    .unwrap()
}

fn volume(s: &Solid) -> f64 {
    planora_measure::mass_properties(s, 1e-9, &|| false)
        .unwrap()
        .volume
}

/// Gemeinsames Volumen der Welle (r = 10, Achse z) mit einem quer liegenden Zylinder (Radius
/// `r`, Achse entlang x bei y = `o`, ganz durch die Welle): `∫ 2√(r² − (y−o)²) · 2√(100 − y²) dy`
/// mit `y = o + r sin φ` (Mittelpunktregel, die Wurzelstellen am Rand fallen so weg).
fn overlap(r: f64, o: f64) -> f64 {
    const N: usize = 400_000;
    let h = PI / N as f64;
    (0..N)
        .map(|i| {
            let phi = -PI / 2.0 + (i as f64 + 0.5) * h;
            let y = o + r * phi.sin();
            let c = r * phi.cos();
            4.0 * c * c * (100.0 - y * y).max(0.0).sqrt() * h
        })
        .sum()
}

const SHAFT: f64 = PI * 100.0 * 40.0;

/// Gültig, nur exakte Kanten, Rohzahlen (Flächen, Kanten, Ecken unseres Kernels mit Naht),
/// Zählung wie Fusion, Volumen exakt auf 1e-6 und wie Fusion auf [`FUSION_VOLUME_REL`].
fn check(
    what: &str,
    s: &Solid,
    expected_raw: (usize, usize, usize),
    fusion: (usize, usize, usize),
    exact: f64,
    fusion_vol: f64,
) {
    let raw = (s.faces.len(), s.edges.len(), s.vertices.len());
    assert_eq!(raw, expected_raw, "{what}: raw faces, edges, vertices");
    check_like_fusion(what, s, fusion, exact, fusion_vol);
}

/// Wie [`check`], ohne die Rohzahlen (sie hängen von der Lage der Nähte ab).
fn check_like_fusion(
    what: &str,
    s: &Solid,
    fusion: (usize, usize, usize),
    exact: f64,
    fusion_vol: f64,
) {
    validate(s).unwrap_or_else(|e| panic!("{what}: invalid: {e:?}"));
    assert!(!has_freeform(s), "{what}: exact edges only");
    let raw = (s.faces.len(), s.edges.len(), s.vertices.len());
    let v = volume(s);
    assert!(
        (v - exact).abs() <= 1e-6 * exact,
        "{what}: volume {v} != exact {exact} (raw counts {raw:?})"
    );
    assert!(
        (v - fusion_vol).abs() <= FUSION_VOLUME_REL * fusion_vol,
        "{what}: volume {v} far from Fusion {fusion_vol}"
    );
    assert_eq!(
        fusion_counts(s),
        fusion,
        "{what}: faces, edges, vertices like Fusion (raw {raw:?})"
    );
}

/// Fall 1: Welle Ø20 × 40 minus Bohrung Ø8 quer durch die Mitte.
#[test]
fn cross_hole_through_the_middle() {
    let r = k()
        .boolean(&shaft(), &tool_x(4.0, 0.0, -30.0, 30.0), BoolOp::Difference)
        .unwrap();
    check(
        "case 1",
        &r,
        (4, 8, 5),
        (4, 4, 4),
        SHAFT - overlap(4.0, 0.0),
        11582.971379,
    );
}

/// Fall 2: Bohrung Ø8 mit Achse bei y = 3.
#[test]
fn offset_cross_hole() {
    let r = k()
        .boolean(&shaft(), &tool_x(4.0, 3.0, -30.0, 30.0), BoolOp::Difference)
        .unwrap();
    check(
        "case 2",
        &r,
        (4, 9, 6),
        (4, 4, 4),
        SHAFT - overlap(4.0, 3.0),
        11630.990100,
    );
}

/// Fall 3: Bohrung Ø8 mit Achse bei y = 6 (= 10 − 4): innere Tangentialität, die Schnittkurve
/// ist eine Acht aus zwei Schleifen mit gemeinsamer Ecke im Berührpunkt (0, 10, 0). Fusion baut
/// den Körper (4 Flächen, 4 Kanten, 3 Ecken); unsere Pipeline ebenso. Der Test verlangt das
/// Ergebnis wie Fusion (eine benannte Meldung wäre hier ein Fehler).
#[test]
fn tangent_cross_hole_is_like_fusion() {
    let r = k()
        .boolean(&shaft(), &tool_x(4.0, 6.0, -30.0, 30.0), BoolOp::Difference)
        .unwrap();
    check(
        "case 3",
        &r,
        (4, 7, 5),
        (4, 4, 3),
        SHAFT - overlap(4.0, 6.0),
        11809.724186,
    );
    // Die gemeinsame Ecke liegt im Berührpunkt; dort enden genau vier Kanten (beide Schleifen
    // der Acht mit je zwei Enden).
    let touch = DVec3::new(0.0, 10.0, 0.0);
    let at_touch: Vec<Id<Vertex>> = r
        .vertices
        .iter()
        .filter(|(_, v)| v.point.distance(touch) <= 1e-6)
        .map(|(id, _)| id)
        .collect();
    assert_eq!(at_touch.len(), 1, "one vertex at the touching point");
    let ends = r
        .edges
        .iter()
        .map(|(_, e)| usize::from(e.start == at_touch[0]) + usize::from(e.end == at_touch[0]))
        .sum::<usize>();
    assert_eq!(ends, 4, "edge ends at the touching point");
}

/// Fall 4: T-Stück aus zwei Ø20-Zylindern; die zwei Ellipsenbögen treffen sich an zwei Ecken.
#[test]
fn tee_of_equal_pipes() {
    let r = k()
        .boolean(&shaft(), &tool_x(10.0, 0.0, 0.0, 30.0), BoolOp::Union)
        .unwrap();
    // Steinmetz-Körper zweier Zylinder r = 10: 16/3 r³, davon die Hälfte.
    let exact = SHAFT + PI * 100.0 * 30.0 - 8.0 / 3.0 * 1000.0;
    check("case 4", &r, (5, 10, 7), (5, 5, 5), exact, 19324.481908);
    for p in [DVec3::new(0.0, 10.0, 0.0), DVec3::new(0.0, -10.0, 0.0)] {
        assert!(
            r.vertices.iter().any(|(_, v)| v.point.distance(p) <= 1e-6),
            "vertex at the crossing {p}"
        );
    }
}

/// Fall 5: Kreuzstück aus zwei Ø20-Zylindern.
#[test]
fn cross_of_equal_pipes() {
    let r = k()
        .boolean(&shaft(), &tool_x(10.0, 0.0, -30.0, 30.0), BoolOp::Union)
        .unwrap();
    let exact = SHAFT + PI * 100.0 * 60.0 - 16.0 / 3.0 * 1000.0;
    check("case 5", &r, (8, 15, 9), (8, 8, 6), exact, 26082.593203);
}

/// Fall 6: gleiche Radien, Achsen um 0,5 versetzt: eine geschlossene Schnittkurve.
#[test]
fn offset_equal_pipes() {
    let r = k()
        .boolean(&shaft(), &tool_x(10.0, 0.5, -30.0, 30.0), BoolOp::Union)
        .unwrap();
    let exact = SHAFT + PI * 100.0 * 60.0 - overlap(10.0, 0.5);
    check("case 6", &r, (6, 12, 8), (6, 5, 5), exact, 26106.624457);
}

/// Fall 7: Bohrung Ø8 in der xz-Ebene, 60° zur Welle.
#[test]
fn oblique_hole() {
    let angle = PI / 3.0;
    let dir = DVec3::new(angle.sin(), 0.0, angle.cos());
    let tool = k()
        .transform(
            &k().make_cylinder(4.0, 60.0).unwrap(),
            &(DMat4::from_translation(-dir * 30.0) * DMat4::from_rotation_y(angle)),
        )
        .unwrap();
    let r = k().boolean(&shaft(), &tool, BoolOp::Difference).unwrap();
    // Schräg durch die Welle: jede Mantellinie der Bohrung ist um 1/sin 60° länger.
    let exact = SHAFT - overlap(4.0, 0.0) / angle.sin();
    check("case 7", &r, (4, 8, 5), (4, 4, 4), exact, 11429.802324);
}

/// Zweite Querbohrung nach Fall 1: Der Zwischenkörper hat nur exakte Kanten und bleibt auf dem
/// einfachen (analytischen) Weg; die zweite Bohrung Ø6 läuft um 90° gedreht (entlang y) durch.
#[test]
fn second_cross_hole_stays_on_the_simple_path() {
    let hole_x = || tool_x(4.0, 0.0, -30.0, 30.0);
    let hole_y = || {
        k().transform(
            &tool_x(3.0, 0.0, -30.0, 30.0),
            &DMat4::from_rotation_z(PI / 2.0),
        )
        .unwrap()
    };
    let first = k()
        .boolean(&shaft(), &hole_x(), BoolOp::Difference)
        .unwrap();
    assert!(
        !has_freeform(&first),
        "intermediate body has exact edges only"
    );
    let r = k().boolean(&first, &hole_y(), BoolOp::Difference).unwrap();
    validate(&r).unwrap();
    assert!(!has_freeform(&r));
    // Gegenprobe über die Reihenfolge: dieselben Bohrungen andersherum.
    let swapped = k()
        .boolean(
            &k().boolean(&shaft(), &hole_y(), BoolOp::Difference)
                .unwrap(),
            &hole_x(),
            BoolOp::Difference,
        )
        .unwrap();
    validate(&swapped).unwrap();
    let (v, w) = (volume(&r), volume(&swapped));
    assert!((v - w).abs() <= 1e-6 * v, "{v} != {w}");
    // Welle minus beide Bohrungen plus ihr gemeinsames Stück (zwei sich rechtwinklig
    // schneidende Zylinder r = 4 und r = 3, ganz im Inneren der Welle).
    let both: f64 = {
        const N: usize = 400_000;
        let h = PI / N as f64;
        (0..N)
            .map(|i| {
                let phi = -PI / 2.0 + (i as f64 + 0.5) * h;
                let z = 3.0 * phi.sin();
                let c = 3.0 * phi.cos();
                4.0 * c * c * (16.0 - z * z).sqrt() * h
            })
            .sum()
    };
    let exact = SHAFT - overlap(4.0, 0.0) - overlap(3.0, 0.0) + both;
    assert!((v - exact).abs() <= 1e-6 * exact, "{v} != {exact}");
}

/// Abbruchflag (Spec: `budget::check` auch für die neuen Wege): Wird das Flag an irgendeiner
/// Prüfstelle der Querbohrung gesetzt, endet die Operation mit `Cancelled` und liefert keinen
/// Körper.
#[test]
fn a_cancel_flag_ends_the_cross_hole() {
    use planora_kernel::boolean::{
        BooleanError, boolean_cancellable, cancel_at_check_for_tests, checks_for_tests,
    };
    use std::sync::atomic::AtomicBool;
    let (a, b) = (shaft(), tool_x(4.0, 3.0, -30.0, 30.0));
    let tol = Tolerance::default();
    let flag = AtomicBool::new(false);
    let c0 = checks_for_tests();
    let _guard = cancel_at_check_for_tests(u64::MAX);
    boolean_cancellable(&a, &b, BoolOp::Difference, &tol, &flag).unwrap();
    let total = checks_for_tests() - c0;
    assert!(total > 2, "{total}");
    drop(_guard);
    let step = (total / 25).max(1);
    for at in (1..=total).step_by(step as usize) {
        let flag = AtomicBool::new(false);
        let c0 = checks_for_tests();
        let _guard = cancel_at_check_for_tests(c0 + at);
        match boolean_cancellable(&a, &b, BoolOp::Difference, &tol, &flag) {
            Err(BooleanError::Cancelled) => {}
            other => panic!("cancel at check {at} of {total}: {:?}", other.map(|_| ())),
        }
    }
}

/// Werkzeug wie [`tool_x`], die Naht aber um `seam` um die Achse gedreht: bei 0 in Richtung +y
/// (so legt die Skizzenextrusion auf der YZ-Ebene sie an, Handtest-Befund 4a), bei π/2 in +z.
fn tool_x_seam(r: f64, y: f64, x0: f64, x1: f64, seam: f64) -> Solid {
    let (s, c) = seam.sin_cos();
    let xd = DVec3::new(0.0, c, s);
    let m = DMat4::from_cols(
        xd.extend(0.0),
        DVec3::X.cross(xd).extend(0.0),
        DVec3::X.extend(0.0),
        DVec3::new(x0, y, 0.0).extend(1.0),
    );
    k().transform(&k().make_cylinder(r, x1 - x0).unwrap(), &m)
        .unwrap()
}

/// Welle wie [`shaft`], die Naht um `seam` um die z-Achse gedreht (bei π/2 in +y).
fn shaft_seam(seam: f64) -> Solid {
    k().transform(&shaft(), &DMat4::from_rotation_z(seam))
        .unwrap()
}

/// Handtest-Befund 4a: Die Fälle 1 bis 6 mit Nähten in allen Lagen. Bei Naht in +y läuft die
/// Naht des Werkzeugs durch den Berührpunkt (0, 10, 0) der Acht (Fall 3) bzw. die Ecken der
/// Ellipsenbögen (Fälle 4, 5) und berührt dort die Welle; die doppelte Nullstelle liegt nur auf
/// etwa 1e-7 genau. Früher lief die geschlossene Schleife der Acht dann um 1e-7 über ihren Knick
/// hinaus, die Ordnung am Knoten kippte, und das Ergebnis war „nicht geschlossen“.
#[test]
fn cases_do_not_depend_on_the_seams() {
    type Case = (
        &'static str,
        f64,
        f64,
        f64,
        f64,
        BoolOp,
        (usize, usize, usize),
        f64,
        f64,
    );
    let cases: [Case; 6] = [
        (
            "case 1",
            4.0,
            0.0,
            -30.0,
            30.0,
            BoolOp::Difference,
            (4, 4, 4),
            SHAFT - overlap(4.0, 0.0),
            11582.971379,
        ),
        (
            "case 2",
            4.0,
            3.0,
            -30.0,
            30.0,
            BoolOp::Difference,
            (4, 4, 4),
            SHAFT - overlap(4.0, 3.0),
            11630.990100,
        ),
        (
            "case 3",
            4.0,
            6.0,
            -30.0,
            30.0,
            BoolOp::Difference,
            (4, 4, 3),
            SHAFT - overlap(4.0, 6.0),
            11809.724186,
        ),
        (
            "case 4",
            10.0,
            0.0,
            0.0,
            30.0,
            BoolOp::Union,
            (5, 5, 5),
            SHAFT + PI * 100.0 * 30.0 - 8.0 / 3.0 * 1000.0,
            19324.481908,
        ),
        (
            "case 5",
            10.0,
            0.0,
            -30.0,
            30.0,
            BoolOp::Union,
            (8, 8, 6),
            SHAFT + PI * 100.0 * 60.0 - 16.0 / 3.0 * 1000.0,
            26082.593203,
        ),
        (
            "case 6",
            10.0,
            0.5,
            -30.0,
            30.0,
            BoolOp::Union,
            (6, 5, 5),
            SHAFT + PI * 100.0 * 60.0 - overlap(10.0, 0.5),
            26106.624457,
        ),
    ];
    for (what, r, y, x0, x1, op, fusion, exact, fusion_vol) in cases {
        for shaft_turn in [0.0, PI / 2.0] {
            for step in 0..8 {
                let seam = step as f64 * PI / 4.0;
                let tool = tool_x_seam(r, y, x0, x1, seam);
                let name = format!("{what}, shaft seam {shaft_turn:.2}, tool seam {step}·45°");
                let res = k()
                    .boolean(&shaft_seam(shaft_turn), &tool, op)
                    .unwrap_or_else(|e| panic!("{name}: {e}"));
                check_like_fusion(&name, &res, fusion, exact, fusion_vol);
            }
        }
    }
}

/// Befund 4a, Nachprüfung I1: dieselbe Acht um `scale` vergrößert (Welle r = 10·scale). Die
/// doppelte Nullstelle der berührenden Naht ist nur auf etwa r·√ε genau; ab r ≈ 70 ist das mehr
/// als die Längentoleranz.
#[test]
fn scaled_figure_eight_is_like_fusion() {
    for scale in [1.0, 10.0, 100.0] {
        let m = DMat4::from_scale(DVec3::splat(scale));
        let shaft = k().transform(&shaft(), &m).unwrap();
        for step in 0..8 {
            let seam = step as f64 * PI / 4.0;
            let tool = k()
                .transform(&tool_x_seam(4.0, 6.0, -30.0, 30.0, seam), &m)
                .unwrap();
            let name = format!("scale {scale}, tool seam {step}·45°");
            let res = k()
                .boolean(&shaft, &tool, BoolOp::Difference)
                .unwrap_or_else(|e| panic!("{name}: {e}"));
            // Genau eine Ecke nahe dem Berührpunkt: keine Kantenstücke von r·√ε Länge am Knick.
            let touch = DVec3::new(0.0, 10.0 * scale, 0.0);
            let near = res
                .vertices
                .iter()
                .filter(|(_, v)| v.point.distance(touch) <= 1e-3 * scale)
                .count();
            assert_eq!(near, 1, "{name}: corners near the touching point");
            assert!(
                res.vertices
                    .iter()
                    .any(|(_, v)| v.point.distance(touch) <= 1e-9 * scale),
                "{name}: corner exactly at the touching point"
            );
            let k3 = scale * scale * scale;
            check_like_fusion(
                &name,
                &res,
                (4, 4, 3),
                (SHAFT - overlap(4.0, 6.0)) * k3,
                11809.724186 * k3,
            );
        }
    }
}
