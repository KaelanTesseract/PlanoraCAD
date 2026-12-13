//! TP 10 Zweig 2 (Z-10h-1), Task 1: Absicherung. Hält das Verhalten aller Aufrufer von
//! `Surface::pole_vs` für Spindel- und Horn-Torusflächen fest, bevor Task 2 dem Torus Pole gibt.
//!
//! Alle Zahlen sind auf dem unveränderten Stand gemessen (`// gemessen auf master b43afdaa`).
//! Werte, die sich durch die Pole ändern dürfen, tragen `// ÄNDERT SICH IN TASK 2`; alle
//! übrigen müssen danach gleich bleiben.
//!
//! Task 2 hat die Werte mit `ÄNDERT SICH IN TASK 2` auf das neue Ergebnis gestellt (alt → neu
//! im Kommentar). Befund aus Task 2: Der koaxiale Zylinder (Boolesche Operation) und die
//! Bodenkante (Rundung) scheiterten nicht vor, sondern in einem Aufrufer von `pole_vs`
//! (`points_to_uv_indexed`: ohne Polstrecke schließt die Schleife der Torusfläche in (u, v)
//! nicht). Mit den Polen gelingen sie; die Ergebnisse sind unten gegen Pappus bzw. eine
//! unabhängige Flächenintegration geprüft.
//!
//! Zur Reichweite: Die Fälle mit Torus/Ebene scheitern weiter vor den Aufrufern von `pole_vs`
//! (kein Flächenschnitt Torus/Ebene für Spindeln). Darum werden `uv.rs`
//! (`points_to_uv_indexed`) und `split.rs` (`split_face`) zusätzlich direkt aufgerufen.
//! `breaks.rs` und `blend/overlap.rs` sind nicht öffentlich und
//! über Körper nicht erreichbar; sie sind über `imprint`, `boolean` und `blend` mit abgedeckt,
//! deren Ergebnis hier festgehalten ist.

mod common;

use common::*;
use planora_i18n::tr;
use planora_kernel::blend::BlendError;
use planora_kernel::boolean::*;
use planora_kernel::*;
use planora_math::*;

fn k() -> AnalyticKernel {
    AnalyticKernel::default()
}

fn tol() -> Tolerance {
    Tolerance::default()
}

fn bodies() -> [(&'static str, Solid); 3] {
    [
        ("apple", apple()),
        ("half_spindle", half_spindle()),
        ("horn", horn()),
    ]
}

fn mass(s: &Solid) -> Result<planora_measure::BodyMass, planora_measure::MassError> {
    planora_measure::mass_properties(s, 1e-9, &|| false)
}

fn moved(s: &Solid, v: DVec3) -> Solid {
    k().transform(s, &DMat4::from_translation(v)).unwrap()
}

fn torus_face(s: &Solid) -> Id<Face> {
    s.faces
        .iter()
        .find(|(_, f)| f.surface.kind() == SurfaceKind::Torus)
        .map(|(id, _)| id)
        .expect("Torusfläche")
}

fn close(a: f64, b: f64, rel: f64) -> bool {
    (a - b).abs() <= rel * a.abs().max(b.abs())
}

/// Pappus-Volumen der halben Spindel: `π ∫₀^pv (10 + 15 cos θ)² · 15 cos θ dθ` (Körper aus dem
/// Randintegral `V = π ∮ x² dy` des Profils).
fn half_spindle_pappus() -> f64 {
    let pv = spindle_pole_v();
    let (s1, s2) = (pv.sin(), (2.0 * pv).sin());
    let cos1 = s1;
    let cos2 = pv / 2.0 + s2 / 4.0;
    let cos3 = s1 - s1.powi(3) / 3.0;
    PI * (1500.0 * cos1 + 4500.0 * cos2 + 3375.0 * cos3)
}

#[test]
fn spindle_bodies_build_and_validate() {
    // (Ecken, Kanten, Flächen, innere Schleifen, Geschlecht, Flächenarten)
    let want = [
        (2, 1, 1, 0, 0, vec![SurfaceKind::Torus]),
        (2, 2, 2, 0, 0, vec![SurfaceKind::Plane, SurfaceKind::Torus]),
        (2, 2, 2, 0, 0, vec![SurfaceKind::Plane, SurfaceKind::Torus]),
    ];
    for ((name, s), w) in bodies().iter().zip(&want) {
        let r = validate(s).unwrap_or_else(|e| panic!("{name}: {e}"));
        // gemessen auf master b43afdaa
        assert_eq!(
            (r.vertices, r.edges, r.faces, r.inner_loops, r.genus),
            (w.0, w.1, w.2, w.3, w.4),
            "{name}"
        );
        let mut kinds: Vec<_> = s.faces.iter().map(|(_, f)| f.surface.kind()).collect();
        kinds.sort_by_key(|k| format!("{k:?}"));
        assert_eq!(kinds, w.5, "{name}: genau eine Torusfläche");
        // Der Torus ist ein Spindeltorus (apple, half_spindle) bzw. Horntorus (horn).
        let Surface::Torus { major, minor, .. } = &s.faces[torus_face(s)].surface else {
            unreachable!()
        };
        let want_minor = if *name == "horn" { 10.0 } else { 15.0 };
        assert!(
            (major - 10.0).abs() < 1e-9 && (minor - want_minor).abs() < 1e-9,
            "{name}: {major} {minor}"
        );
    }
}

#[test]
fn spindle_pole_vs() {
    // Task 2 (alt: alle drei `[]`): Spindel (apple, half_spindle) hat zwei Pole ±acos(−2/3),
    // das Horn einen bei v = π.
    let pv = spindle_pole_v();
    for (name, s) in bodies() {
        let want = if name == "horn" {
            vec![PI]
        } else {
            vec![-pv, pv]
        };
        let got = s.faces[torus_face(&s)].surface.pole_vs();
        assert_eq!(got.len(), want.len(), "{name}");
        assert!(
            got.iter().zip(&want).all(|(a, b)| (a - b).abs() < 1e-12),
            "{name}: {got:?}"
        );
    }
    // Der Ring (minor < major) bleibt ohne Pole; das muss nach Task 2 so bleiben.
    let ring = Surface::Torus {
        frame: Frame::WORLD,
        major: 10.0,
        minor: 2.0,
    };
    assert!(ring.pole_vs().is_empty());
}

#[test]
fn lemon_is_rejected_by_revolve_today() {
    // Die Zitrone (Bogen um (−10, 0), bauchig nach außen) lehnt `revolve` ab: Der Bogenmittelpunkt
    // liegt auf der negativen Seite der Achse. Es gibt also keinen Körper; festgehalten wird
    // genau dieser Fehler. gemessen auf master b43afdaa
    assert!(lemon().is_none());
    assert!(matches!(
        lemon_result(),
        Err(KernelError::UnsupportedSegment(_))
    ));
}

/// Pappus-Fläche der Torusfläche der halben Spindel: `2π ∫₀^pv (10 + 15 cos θ) · 15 dθ`.
fn half_spindle_torus_area() -> f64 {
    let pv = spindle_pole_v();
    TAU * 15.0 * (10.0 * pv + 15.0 * pv.sin())
}

#[test]
fn spindle_body_volumes() {
    // Task 2: Mit den Polen stimmen Volumen und Fläche mit Pappus überein (1e-9 relativ).
    let pappus = half_spindle_pappus();
    assert!(close(pappus, 22700.0, 5e-3), "Pappus {pappus}");
    let disk = |r: f64| PI * r * r;
    // apple (alt: `Err(NotSolid)`): zwei halbe Spindeln, Fläche zweimal die Torusfläche.
    let m = mass(&apple()).unwrap();
    assert!(close(m.volume, 2.0 * pappus, 1e-9), "{}", m.volume);
    assert!(
        close(m.area, 2.0 * half_spindle_torus_area(), 1e-9),
        "{}",
        m.area
    );
    assert!(m.reached);
    // half_spindle (alt: Volumen 4910,7289616688095, Fläche 1963,7342613449102, nicht erreicht)
    let m = mass(&half_spindle()).unwrap();
    assert!(close(m.volume, pappus, 1e-9), "{}", m.volume);
    assert!(
        close(m.area, half_spindle_torus_area() + disk(25.0), 1e-9),
        "{}",
        m.area
    );
    assert!(m.reached);
    // horn: Pappus des Halbkreises 1000 π², Fläche 200 π² + Boden π·20²
    // (alt: Volumen 2095,264908137794, Fläche 1256,7675322969758, nicht erreicht)
    let m = mass(&horn()).unwrap();
    assert!(close(m.volume, 1000.0 * PI * PI, 1e-9), "{}", m.volume);
    assert!(
        close(m.area, 200.0 * PI * PI + disk(20.0), 1e-9),
        "{}",
        m.area
    );
    assert!(m.reached);
}

/// Ergebnis einer Booleschen Operation als Zeichenkette (ohne sprachabhängigen Text).
fn boolean_outcome(a: &Solid, b: &Solid, op: BoolOp) -> String {
    match k().boolean(a, b, op) {
        Ok(r) => format!(
            "Ok {:?}",
            validate(&r).map(|v| (v.vertices, v.edges, v.faces, v.genus))
        ),
        Err(BooleanError::UnsupportedIntersection { a, b }) => {
            format!("UnsupportedIntersection {a}/{b}")
        }
        Err(BooleanError::AmbiguousContact) => "AmbiguousContact".to_string(),
        Err(e) => format!("anderer Fehler: {e:?}"),
    }
}

#[test]
fn boolean_with_spindle_bodies() {
    let h = spindle_pole_h();
    // Quader 8×8×8 an (−4, −4, 0): schneidet durch die Achse, beim apple nicht durch den Pol.
    let big = moved(
        &k().make_box(DVec3::splat(8.0)).unwrap(),
        DVec3::new(-4.0, -4.0, 0.0),
    );
    // Quader 4×4×4 an (−2, −2, h − 2): genau durch die obere Polspitze von apple und
    // half_spindle (beim Horn liegt der Pol bei (0, 0, 0) und wird nicht getroffen).
    let tip = moved(
        &k().make_box(DVec3::splat(4.0)).unwrap(),
        DVec3::new(-2.0, -2.0, h - 2.0),
    );
    // Zylinder r 3 um die Achse und Halbraum x ≥ 0 (Ebene durch die Achse).
    let cyl = moved(
        &k().make_cylinder(3.0, 30.0).unwrap(),
        DVec3::new(0.0, 0.0, -5.0),
    );
    let half_space = moved(
        &k().make_box(DVec3::splat(40.0)).unwrap(),
        DVec3::new(0.0, -20.0, -20.0),
    );
    // Torus/Ebene ist für den Spindeltorus nicht lösbar: Diese Fälle scheitern vor dem Teilen
    // der Flächen und bleiben unverändert. gemessen auf master b43afdaa
    let plane = "UnsupportedIntersection Torus/Ebene";
    for (name, s) in bodies() {
        for (cut_name, cut, want) in [
            ("Quader 8", &big, plane),
            ("Polspitze", &tip, plane),
            ("Halbraum", &half_space, plane),
        ] {
            for op in [BoolOp::Difference, BoolOp::Union, BoolOp::Intersection] {
                assert_eq!(
                    boolean_outcome(&s, cut, op),
                    want,
                    "{name} {op:?} {cut_name}"
                );
            }
        }
    }
    // Befund Task 2: Der koaxiale Zylinder r 3 (z −5 bis 25) ergab `AmbiguousContact`, weil
    // die Torusfläche ohne Polstrecke in (u, v) nicht teilbar war. Mit den Polen gelingt jede
    // Operation; (Ecken, Kanten, Flächen, Geschlecht) und Volumen sind geprüft. Der Kern
    // r < 3 über z = 0 bis zur Fläche ist `core` (unabhängig integriert, oben
    // z(r) = 15·√(1 − ((r − 10)/15)²)).
    let core = {
        let n = 200_000;
        (0..n)
            .map(|i| {
                let r = 3.0 * (f64::from(i) + 0.5) / f64::from(n);
                let c = (r - 10.0) / 15.0;
                TAU * r * 15.0 * (1.0 - c * c).sqrt() * 3.0 / f64::from(n)
            })
            .sum::<f64>()
    };
    let pappus = half_spindle_pappus();
    let cyl_vol = PI * 9.0 * 30.0;
    // Kern beim Horn: z(r) = √(100 − (r − 10)²)
    let horn_core = {
        let n = 200_000;
        (0..n)
            .map(|i| {
                let r = 3.0 * (f64::from(i) + 0.5) / f64::from(n);
                TAU * r * (100.0 - (r - 10.0).powi(2)).sqrt() * 3.0 / f64::from(n)
            })
            .sum::<f64>()
    };
    let horn_full = 1000.0 * PI * PI;
    // (Körper, Operation, Topologie, Volumen); apple: Zylinder endet bei z = −5 im Inneren.
    let want = [
        (
            "apple",
            BoolOp::Difference,
            (3, 4, 3, 0),
            2.0 * pappus - core - PI * 9.0 * 5.0,
        ),
        (
            "apple",
            BoolOp::Union,
            (3, 4, 3, 0),
            2.0 * pappus + PI * 9.0 * (30.0 - 5.0) - core,
        ),
        (
            "apple",
            BoolOp::Intersection,
            (3, 4, 3, 0),
            core + PI * 9.0 * 5.0,
        ),
        (
            "half_spindle",
            BoolOp::Difference,
            (3, 5, 3, 1),
            pappus - core,
        ),
        (
            "half_spindle",
            BoolOp::Union,
            (5, 8, 6, 0),
            pappus + cyl_vol - core,
        ),
        ("half_spindle", BoolOp::Intersection, (3, 4, 3, 0), core),
        (
            "horn",
            BoolOp::Difference,
            (3, 5, 3, 1),
            horn_full - horn_core,
        ),
        (
            "horn",
            BoolOp::Union,
            (5, 8, 6, 0),
            horn_full + cyl_vol - horn_core,
        ),
        ("horn", BoolOp::Intersection, (3, 4, 3, 0), horn_core),
    ];
    for (name, op, topo, vol) in want {
        let s = match name {
            "apple" => apple(),
            "half_spindle" => half_spindle(),
            _ => horn(),
        };
        let r = k()
            .boolean(&s, &cyl, op)
            .unwrap_or_else(|e| panic!("{name} {op:?}: {e:?}"));
        let v = validate(&r).unwrap();
        assert_eq!(
            (v.vertices, v.edges, v.faces, v.genus),
            topo,
            "{name} {op:?}"
        );
        let m = mass(&r).unwrap();
        assert!(
            close(m.volume, vol, 1e-8),
            "{name} {op:?}: {} statt {vol}",
            m.volume
        );
    }
}

#[test]
fn imprint_split_and_uv_with_spindle_bodies() {
    let big = moved(
        &k().make_box(DVec3::splat(8.0)).unwrap(),
        DVec3::new(-4.0, -4.0, 0.0),
    );
    for (name, s) in bodies() {
        // imprint (breaks.rs: `breakpoints` mit Polen): scheitert heute schon am Flächenschnitt.
        assert!(
            matches!(
                imprint(&s, &big, &tol()),
                Err(BooleanError::UnsupportedIntersection {
                    a: "Torus",
                    b: "Ebene"
                })
            ),
            "{name}: imprint"
        );
        let g = face_geom(&s, torus_face(&s));
        let Surface::Torus { major, minor, .. } = g.surface else {
            unreachable!()
        };
        let pole_v = (-major / minor).acos();
        // split_face (split.rs: Knotenrahmen am Pol): ein Meridian vom Rand (v = 0, bei apple
        // im Inneren der Fläche) zum Pol (u = π/2, Mittelpunkt (0, major, 0)). `AmbiguousContact` bei allen drei, auch nach
        // Task 2 unverändert (ein einzelner offener Meridian teilt die Fläche nicht).
        // gemessen auf master b43afdaa
        let frame = Frame {
            origin: DVec3::new(0.0, major, 0.0),
            x: DVec3::Y,
            y: DVec3::Z,
            z: DVec3::X,
        };
        let meridian = Seg::new(
            Curve::Circle {
                frame,
                radius: minor,
            },
            0.0,
            pole_v,
        );
        assert!(
            meridian
                .end()
                .distance(DVec3::new(0.0, 0.0, minor * pole_v.sin()))
                < 1e-9,
            "{name}: Meridian endet am Pol"
        );
        assert!(
            matches!(
                split_face(&g, &[meridian], &tol()),
                Err(BooleanError::AmbiguousContact)
            ),
            "{name}: split_face"
        );
        // points_to_uv_indexed (uv.rs): sieben Punkte auf dem Meridian u = 1 von v = 0 bis zum Pol.
        // Task 2 (alt: 7 Einträge, alle mit Eingangsindex; u am Pol apple/horn 0,0,
        // half_spindle 1,0): Die ersten sechs Punkte behalten ihren Index, der Polpunkt wird zur
        // Polstrecke (zwei Einträge ohne Index bei v = Pol): von u = 1 einen vollen Umlauf
        // zurück auf u = 1 − 2π (die Folge endet am Pol und schließt zum Anfangspunkt).
        let pts: Vec<DVec3> = (0..=6)
            .map(|i| g.surface.point(1.0, pole_v * f64::from(i) / 6.0))
            .collect();
        let uv = points_to_uv_indexed(&g.surface, g.same_sense, &pts);
        assert_eq!(uv.len(), 8, "{name}");
        assert!(
            uv[..6]
                .iter()
                .enumerate()
                .all(|(i, (p, idx))| *idx == Some(i) && (p.x - 1.0).abs() < 1e-9),
            "{name}"
        );
        assert!(
            uv[6..]
                .iter()
                .all(|(p, idx)| idx.is_none() && (p.y - pole_v).abs() < 1e-9),
            "{name}: {uv:?}"
        );
        assert!((uv[6].0.x - 1.0).abs() < 1e-9, "{name}");
        assert!((uv[7].0.x - (1.0 - TAU)).abs() < 1e-9, "{name}");
    }
}

/// Kurzname des Rundungsergebnisses: die Fehlerart mit dem Flächennamen aus dem Fehler. Die
/// Flächennamen („Fläche 2“, „Wand 1“) und der Text bei `Unsupported` sind übersetzt; die
/// Erwartungen gelten für die Testsprache Deutsch. Bei Erfolg nur „Ok“, die Volumenschätzung
/// liefert [`blend_change`].
fn blend_outcome(s: &Solid, edge: Id<Edge>, radius: f64) -> String {
    let req = BlendRequest {
        edges: vec![BlendEdge {
            edge,
            first_face: None,
        }],
        kind: BlendKind::Fillet { radius },
        tangent_chain: false,
    };
    match k().blend(s, &req) {
        Ok(_) => "Ok".to_string(),
        Err(BlendError::TooLarge { face }) => format!("TooLarge {face}"),
        Err(BlendError::CurvatureTooSmall { face }) => format!("CurvatureTooSmall {face}"),
        Err(BlendError::SeamEdge) => "SeamEdge".to_string(),
        Err(BlendError::Unsupported(m)) => format!("Unsupported {m}"),
        Err(e) => format!("anderer Fehler: {e:?}"),
    }
}

/// Volumen, das die Rundung r an der Bodenkante wegnimmt: Profil aus Boden `z = 0` und Bogen
/// um `(r0, 0)` mit Radius `rm` (Kante bei `(r0 + rm, 0)`), Rundungskreis berührt beide.
/// Pappus über `V = π ∮ x² dz` am Rand des weggenommenen Stücks (Simpson auf den beiden Bögen).
fn bottom_fillet_removed(r0: f64, rm: f64, rho: f64) -> f64 {
    let (cx, cz) = (r0 + ((rm - rho).powi(2) - rho * rho).sqrt(), rho);
    // Berührpunkt auf dem Bogen: Winkel um (r0, 0) und um den Rundungsmittelpunkt
    let t_top = cz.atan2(cx - r0);
    let simpson = |f: &dyn Fn(f64) -> f64, a: f64, b: f64| {
        let n = 2000;
        let h = (b - a) / f64::from(n);
        (0..=n)
            .map(|i| {
                let w = if i == 0 || i == n {
                    1.0
                } else if i % 2 == 1 {
                    4.0
                } else {
                    2.0
                };
                w * f(a + h * f64::from(i))
            })
            .sum::<f64>()
            * h
            / 3.0
    };
    // äußerer Bogen nach oben: x = r0 + rm cos t, dz = rm cos t dt
    let outer = simpson(
        &|t: f64| (r0 + rm * t.cos()).powi(2) * rm * t.cos(),
        0.0,
        t_top,
    );
    // Rundungsbogen zurück nach unten: x = cx + ρ cos s, dz = ρ cos s ds, s von t_top bis −π/2
    let fillet = simpson(
        &|s: f64| (cx + rho * s.cos()).powi(2) * rho * s.cos(),
        t_top,
        -PI / 2.0,
    );
    PI * (outer + fillet)
}

/// `volume_change` der gelungenen Rundung (Schätzung des Kernels, mm³).
fn blend_change(s: &Solid, edge: Id<Edge>, radius: f64) -> f64 {
    let req = BlendRequest {
        edges: vec![BlendEdge {
            edge,
            first_face: None,
        }],
        kind: BlendKind::Fillet { radius },
        tangent_chain: false,
    };
    k().blend(s, &req).expect("Rundung").volume_change
}

#[test]
fn blend_near_spindle() {
    // Die Nahtkante (Kante 1) und die einzige Kante des Apfels: `SeamEdge`; die Bodenkante
    // (Kante 0) bei r 30: `CurvatureTooSmall Fläche 2`. Unverändert, gemessen auf master
    // b43afdaa.
    // Befund Task 2: Die Bodenkante (half_spindle, horn: Kante 0) bei r 0,5 bis 2 ergab
    // `TooLarge Fläche 2`, weil die Torusfläche ohne Polstrecke in (u, v) nicht beschnitten
    // werden konnte (`points_to_uv_indexed`). Mit den Polen gelingt die Rundung; der Körper
    // verliert genau das Volumen aus `bottom_fillet_removed`. `volume_change` ist die
    // Schätzung der Rundung (kleiner als das echte Volumen, weil die Torusfläche nach innen
    // wegkrümmt).
    // gemessen unter Windows; als Zahl mit 1e-6 relativ (plattformfest)
    let estimate = |name: &str, r: f64| match (name, r) {
        ("half_spindle", 0.5) => -8.728541956,
        ("half_spindle", 1.0) => -36.175239734,
        ("half_spindle", 2.0) => -155.676602625,
        ("horn", 0.5) => -7.115628331,
        ("horn", 1.0) => -30.083853396,
        _ => -135.138535395,
    };
    for (name, s) in bodies() {
        let ids: Vec<Id<Edge>> = s.edges.iter().map(|(id, _)| id).collect();
        for r in [0.5, 1.0, 2.0, 30.0] {
            for (i, &e) in ids.iter().enumerate() {
                let want = match (name, i, r) {
                    ("apple", _, _) | (_, 1, _) => "SeamEdge".to_string(),
                    (_, 0, r) if r < 10.0 => "Ok".to_string(),
                    _ => "CurvatureTooSmall Fläche 2".to_string(),
                };
                assert_eq!(blend_outcome(&s, e, r), want, "{name} Kante {i} r {r}");
                if want == "Ok" {
                    let c = blend_change(&s, e, r);
                    let w = estimate(name, r);
                    assert!(close(c, w, 1e-6), "{name} Kante {i} r {r}: {c} statt {w}");
                }
            }
        }
    }
    for (name, s, rm) in [
        ("half_spindle", half_spindle(), 15.0),
        ("horn", horn(), 10.0),
    ] {
        let base = mass(&s).unwrap().volume;
        let edge = s.edges.iter().map(|(id, _)| id).next().unwrap();
        for r in [0.5, 1.0, 2.0] {
            let req = BlendRequest {
                edges: vec![BlendEdge {
                    edge,
                    first_face: None,
                }],
                kind: BlendKind::Fillet { radius: r },
                tangent_chain: false,
            };
            let b = k().blend(&s, &req).unwrap();
            let v = validate(&b.solid).unwrap();
            assert_eq!((v.vertices, v.edges, v.faces), (3, 4, 3), "{name} r {r}");
            let removed = base - mass(&b.solid).unwrap().volume;
            let want = bottom_fillet_removed(10.0, rm, r);
            assert!(
                close(removed, want, 1e-6),
                "{name} r {r}: {removed} statt {want}"
            );
        }
    }
    // Eine Rundung neben Kugel- und Torusfläche, die nicht am Spindeltorus liegt, bleibt: der
    // Zylinder r 25, h 40 mit r 5 (Ok) und die Kugelbahn nahe der Achse bei r 15 und r 20.
    // Muss nach Task 2 gleich bleiben. gemessen auf master b43afdaa
    let cyl = k().make_cylinder(25.0, 40.0).unwrap();
    let circles: Vec<Id<Edge>> = cyl
        .edges
        .iter()
        .filter(|(_, e)| e.curve.kind() == CurveKind::Circle)
        .map(|(id, _)| id)
        .collect();
    assert_eq!(circles.len(), 2);
    let near_axis = format!("Unsupported {}", tr!("kernel-blend-ball-near-axis"));
    for &e in &circles {
        assert_eq!(blend_outcome(&cyl, e, 5.0), "Ok");
        let c = blend_change(&cyl, e, 5.0);
        assert!(close(c, -805.378388425, 1e-6), "{c}");
        assert_eq!(blend_outcome(&cyl, e, 15.0), near_axis);
        assert_eq!(blend_outcome(&cyl, e, 20.0), near_axis);
        // r 30 (größer als der Zylinder): nicht „nahe der Achse“, sondern zu kleine Krümmung.
        assert_eq!(blend_outcome(&cyl, e, 30.0), "CurvatureTooSmall Wand 1");
    }
}

#[test]
fn nearly_touching_arc_becomes_a_horn_torus() {
    // Bogen um (10, 0) mit Radius 10 − 1e-8: Das Bogenende liegt 1e-8 neben der Achse, also
    // innerhalb der Längentoleranz. `revolve` macht daraus einen Horntorus (major == minor) mit
    // Pol bei π statt eines Ringtorus ohne Pol (sonst falsches Volumen, offenes Netz).
    let r = 10.0 - 1e-8;
    let s = k()
        .revolve(
            &ProfileLoop {
                start: DVec2::ZERO,
                segments: vec![
                    Segment::Line {
                        to: DVec2::new(10.0 + r, 0.0),
                    },
                    Segment::Arc {
                        center: DVec2::new(10.0, 0.0),
                        sweep: PI,
                    },
                ],
            },
            &Frame::WORLD,
        )
        .unwrap();
    validate(&s).unwrap();
    let Surface::Torus { major, minor, .. } = &s.faces[torus_face(&s)].surface else {
        unreachable!()
    };
    assert_eq!(major, minor, "Horntorus");
    assert_eq!(s.faces[torus_face(&s)].surface.pole_vs(), vec![PI]);
    let m = mass(&s).unwrap();
    assert!(close(m.volume, 1000.0 * PI * PI, 1e-9), "{}", m.volume);
}

// TP 10 Rest Task 8 (Z-10h-1a): Ordnung am Spitzen-Pol des Horntorus (v = π). Die Boolesche
// Operation erreicht den Punkt nicht (kein Flächenschnitt Torus/Ebene), darum direkt über die
// Testzugänge von `split.rs`.

/// Torusfläche des Horn-Halbkörpers (obere Schale, v ∈ [0, π]) und ihr Rahmen.
fn horn_geom(s: &Solid) -> (FaceGeom, Frame, f64) {
    let g = face_geom(s, torus_face(s));
    let Surface::Torus {
        frame,
        major,
        minor,
    } = g.surface.clone()
    else {
        unreachable!()
    };
    assert_eq!(major, minor, "Horntorus");
    (g, frame, major)
}

/// Horn-Halbkörper an der XY-Ebene gespiegelt (untere Schale, Abgänge längs `−z`).
fn horn_mirrored() -> Solid {
    k().transform(&horn(), &DMat4::from_scale(DVec3::new(1.0, 1.0, -1.0)))
        .unwrap()
}

/// Meridian des Horntorus vom Spitzen-Pol weg: Rohrkreis beim Winkel `az_deg` um die Achse,
/// Mittelpunkt im Abstand `r` von der Achse. `up`: Abgang längs `+frame.z` (obere Schale),
/// sonst längs `−frame.z`. Die Tangente am Pol ist genau die Achse; `noise` kippt sie um
/// diesen Winkel in Richtung `noise_deg` (Winkel um die Achse, unabhängig vom Abgang).
fn cusp_branch(frame: &Frame, r: f64, az_deg: f64, up: bool, noise: f64, noise_deg: f64) -> Seg {
    let rad = |deg: f64| {
        let a = deg.to_radians();
        frame.x * a.cos() + frame.y * a.sin()
    };
    let radial = rad(az_deg);
    let axis = if up { frame.z } else { -frame.z };
    let y = (axis + rad(noise_deg) * noise).normalize();
    let x = (-radial - y * (-radial).dot(y)).normalize();
    let circle = Frame {
        origin: frame.origin + radial * r,
        x,
        y,
        z: x.cross(y),
    };
    Seg::new(
        Curve::Circle {
            frame: circle,
            radius: r,
        },
        0.0,
        PI / 2.0,
    )
}

/// Die drei Abgänge bei 30°, 150°, 270°; Rauschen je Abgang in verschiedene Richtungen, deren
/// Reihenfolge (0°, 240°, 120°) der Azimut-Reihenfolge widerspricht.
fn three_branches(frame: &Frame, r: f64, up: bool, noise: f64) -> Vec<Seg> {
    [(30.0, 0.0), (150.0, 240.0), (270.0, 120.0)]
        .iter()
        .map(|&(az, nd)| cusp_branch(frame, r, az, up, noise, nd))
        .collect()
}

fn flipped(g: &FaceGeom) -> FaceGeom {
    FaceGeom {
        same_sense: !g.same_sense,
        ..g.clone()
    }
}

#[test]
fn horn_cusp_orders_branches_by_azimuth() {
    let (g, frame, r) = horn_geom(&horn());
    let pole = g.surface.point(0.0, PI);
    let segs = three_branches(&frame, r, true, 0.0);
    for s in &segs {
        assert!(s.start().distance(pole) < 1e-12);
        let t = s.tangent_at(0.0).normalize();
        assert!(t.distance(frame.z) < 1e-15, "Tangente längs der Achse: {t}");
    }
    // Steigender Winkel um n: same_sense → 30 → 150 → 270 (steigendes u), sonst umgekehrt.
    let sgn = if g.same_sense { 1.0 } else { -1.0 };
    let (fwd, back) = (vec![0, 1, 2], vec![0, 2, 1]);
    let expect = |same: bool| if same { fwd.clone() } else { back.clone() };
    assert_eq!(
        order_at_node_for_tests(&g, pole, &segs, &tol()),
        expect(sgn > 0.0)
    );
    assert_eq!(
        order_at_node_for_tests(&flipped(&g), pole, &segs, &tol()),
        expect(sgn < 0.0)
    );
}

#[test]
fn horn_cusp_order_is_stable_under_noise() {
    let (g, frame, r) = horn_geom(&horn());
    let pole = g.surface.point(0.0, PI);
    let clean = three_branches(&frame, r, true, 0.0);
    for noise in [1e-12, -1e-12] {
        let noisy = three_branches(&frame, r, true, noise);
        for face in [g.clone(), flipped(&g)] {
            assert_eq!(
                order_at_node_for_tests(&face, pole, &noisy, &tol()),
                order_at_node_for_tests(&face, pole, &clean, &tol()),
                "noise {noise}, same_sense {}",
                face.same_sense
            );
        }
    }
}

#[test]
fn horn_cusp_order_mirrors() {
    let (g, frame, r) = horn_geom(&horn());
    let (gm, frame_m, rm) = horn_geom(&horn_mirrored());
    assert_eq!(g.same_sense, gm.same_sense);
    let pole = g.surface.point(0.0, PI);
    let pole_m = gm.surface.point(0.0, PI);
    let segs = three_branches(&frame, r, true, 0.0);
    // Gespiegelte Abgänge: gleiche Azimute, Abgang längs −z (untere Schale der gespiegelten
    // Fläche). Spiegeln kehrt die Orientierung um, also die Reihenfolge.
    let mirror = DMat4::from_scale(DVec3::new(1.0, 1.0, -1.0));
    let segs_m = three_branches(&frame_m, rm, false, 0.0);
    for (s, sm) in segs.iter().zip(&segs_m) {
        for f in [0.0, 0.3, 1.0] {
            assert!(mirror.transform_point3(s.at(f)).distance(sm.at(f)) < 1e-12);
        }
    }
    for (a, b) in [(g.clone(), gm.clone()), (flipped(&g), flipped(&gm))] {
        let mut o = order_at_node_for_tests(&a, pole, &segs, &tol());
        o[1..].reverse();
        assert_eq!(
            order_at_node_for_tests(&b, pole_m, &segs_m, &tol()),
            o,
            "same_sense {}",
            a.same_sense
        );
    }
}

#[test]
fn horn_cusp_normal_side_ignores_sin_pi() {
    for (s, side) in [(horn(), 1.0), (horn_mirrored(), -1.0)] {
        let (g, frame, _) = horn_geom(&s);
        for face in [g.clone(), flipped(&g)] {
            let sgn = if face.same_sense { 1.0 } else { -1.0 };
            for u in [0.0, 1.0] {
                for v in [PI, PI + 1e-15, PI - 1e-15] {
                    let (n, e1) = node_frame_for_tests(&face, face.surface.point(u, v), &tol());
                    assert_eq!(n, frame.z * (side * sgn), "u {u}, v {v}");
                    assert!(e1.dot(n).abs() < 1e-15);
                }
            }
        }
    }
}

#[test]
fn horn_cusp_split_face_three_meridians() {
    // Drei Meridiane vom Spitzen-Pol bis zum Rand (v = 0, Radius 2r) teilen die Torusfläche des
    // Horn-Halbkörpers in drei Stücke. Geht durch das Drehsystem von `split_face` (Gegenkante
    // und abgehende Kanten am Pol), auch gespiegelt und mit umgekehrter Reihenfolge der Schnitte.
    for (s, up) in [(horn(), true), (horn_mirrored(), false)] {
        let (g, frame, r) = horn_geom(&s);
        let mut cuts: Vec<Seg> = [30.0, 150.0, 270.0]
            .iter()
            .map(|&az| {
                let b = cusp_branch(&frame, r, az, up, 0.0, 0.0);
                Seg::new(b.curve, 0.0, PI)
            })
            .collect();
        for _ in 0..2 {
            let regions = split_face(&g, &cuts, &tol()).expect("split_face am Spitzen-Pol");
            assert_eq!(regions.len(), 3, "up {up}");
            assert!(regions.iter().all(|r| r.holes.is_empty()));
            cuts.reverse();
        }
    }
}
