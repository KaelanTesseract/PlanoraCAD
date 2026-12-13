//! TP 10 Zweig 2 (Z-10h-1), Task 1: Absicherung. Hält das Verhalten aller Aufrufer von
//! `Surface::pole_vs` für Spindel- und Horn-Torusflächen fest, bevor Task 2 dem Torus Pole gibt.
//!
//! Alle Zahlen sind auf dem unveränderten Stand gemessen (`// gemessen auf master b43afdaa`).
//! Werte, die sich durch die Pole ändern dürfen, tragen `// ÄNDERT SICH IN TASK 2`; alle
//! übrigen müssen danach gleich bleiben.
//!
//! Zur Reichweite: Heute scheitert jede Boolesche Operation und jede Rundung mit diesen Körpern
//! schon vor den Aufrufern von `pole_vs` (kein Flächenschnitt Torus/Ebene für Spindeln, kein
//! Rundungsweg). Darum werden `uv.rs` (`points_to_uv_indexed`) und `split.rs` (`split_face`)
//! zusätzlich direkt aufgerufen. `breaks.rs` und `blend/overlap.rs` sind nicht öffentlich und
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
fn spindle_pole_vs_is_empty_today() {
    // ÄNDERT SICH IN TASK 2: Spindel (apple, half_spindle) bekommt zwei Pole, das Horn einen
    // bei v = π. gemessen auf master b43afdaa
    for (name, s) in bodies() {
        assert!(
            s.faces[torus_face(&s)].surface.pole_vs().is_empty(),
            "{name}"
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

#[test]
fn spindle_body_volumes_as_today() {
    // gemessen auf master b43afdaa
    // apple: das Massenmodul kennt den Körper nicht als massiv.
    assert!(
        matches!(mass(&apple()), Err(planora_measure::MassError::NotSolid)),
        "apple"
    );
    // half_spindle: Volumen, Fläche und `reached` heute. Der Pappus-Wert ist ein ganz anderer;
    // der heutige Wert ist falsch (Torus mit Pol, aber ohne Polstrecke im Parameterbereich).
    // ÄNDERT SICH IN TASK 2 (darf sich dem Pappus-Wert nähern).
    let m = mass(&half_spindle()).unwrap();
    assert!(close(m.volume, 4910.7289616688095, 1e-9), "{}", m.volume);
    assert!(close(m.area, 1963.7342613449102, 1e-9), "{}", m.area);
    assert!(!m.reached);
    let pappus = half_spindle_pappus();
    assert!(close(pappus, 22700.0, 5e-3), "Pappus {pappus}");
    assert!((m.volume - pappus).abs() > 0.5 * pappus);
    // horn: Pappus des Halbkreises 1000 π² ≈ 9869,6; heute ein anderer Wert.
    // ÄNDERT SICH IN TASK 2
    let m = mass(&horn()).unwrap();
    assert!(close(m.volume, 2095.264908137794, 1e-9), "{}", m.volume);
    assert!(close(m.area, 1256.7675322969758, 1e-9), "{}", m.area);
    assert!(!m.reached);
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
fn boolean_with_spindle_bodies_as_today() {
    let h = spindle_pole_h();
    // Quader 8×8×8 an (−4, −4, 0): schneidet durch die Achse, beim apple nicht durch den Pol.
    let big = moved(
        &k().make_box(DVec3::splat(8.0)).unwrap(),
        DVec3::new(-4.0, -4.0, 0.0),
    );
    // Quader 4×4×4 an (−2, −2, h − 2): genau durch die obere Polspitze von apple und half_spindle (beim Horn liegt der Pol bei
    // (0, 0, 0) und wird nicht getroffen).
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
    // Heute scheitert jede Operation vor dem Teilen der Flächen: Torus/Ebene ist für den
    // Spindeltorus nicht lösbar, der koaxiale Zylinder ergibt `AmbiguousContact`.
    // Muss nach Task 2 gleich bleiben (scheitert vor jedem pole_vs-Aufrufer); eine Änderung ist
    // als Befund zu begründen. gemessen auf master b43afdaa
    let plane = "UnsupportedIntersection Torus/Ebene";
    for (name, s) in bodies() {
        for (cut_name, cut, want) in [
            ("Quader 8", &big, plane),
            ("Polspitze", &tip, plane),
            ("Zylinder", &cyl, "AmbiguousContact"),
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
}

#[test]
fn imprint_split_and_uv_with_spindle_bodies_as_today() {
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
        // split_face (split.rs: Knotenrahmen am Pol): ein Meridian vom Rand (v = 0, bei apple im Inneren der Fläche) zum Pol
        // (u = π/2, Mittelpunkt (0, major, 0)). Heute `AmbiguousContact` bei allen drei.
        // ÄNDERT SICH IN TASK 2 möglich; gemessen auf master b43afdaa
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
        // Heute liefert es genau die sieben Punkte, alle mit Eingangsindex (keine Polstrecke).
        // ÄNDERT SICH IN TASK 2: mit Pol kommen Polpunkte ohne Eingangsindex dazu.
        let pts: Vec<DVec3> = (0..=6)
            .map(|i| g.surface.point(1.0, pole_v * f64::from(i) / 6.0))
            .collect();
        let uv = points_to_uv_indexed(&g.surface, g.same_sense, &pts);
        assert_eq!(uv.len(), 7, "{name}");
        assert!(
            uv.iter().enumerate().all(|(i, (_, idx))| *idx == Some(i)),
            "{name}"
        );
        // am Pol selbst ist u beliebig: apple und horn 0,0; half_spindle behält u = 1
        let last_u = uv[6].0.x;
        let want_last_u = if name == "half_spindle" { 1.0 } else { 0.0 };
        assert!(
            (last_u - want_last_u).abs() < 1e-9,
            "{name}: u am Pol {last_u}"
        );
    }
}

/// Kurzname des Rundungsergebnisses (ohne sprachabhängigen Text).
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
        Ok(b) => format!("Ok {:.9}", b.volume_change),
        Err(BlendError::TooLarge { face }) => format!("TooLarge {face}"),
        Err(BlendError::CurvatureTooSmall { face }) => format!("CurvatureTooSmall {face}"),
        Err(BlendError::SeamEdge) => "SeamEdge".to_string(),
        Err(BlendError::Unsupported(m)) => format!("Unsupported {m}"),
        Err(e) => format!("anderer Fehler: {e:?}"),
    }
}

#[test]
fn blend_near_spindle_as_today() {
    // Heute gelingt keine Rundung an den Spindelkörpern: Die Kreiskante zwischen Boden und
    // Torus (half_spindle, horn: Kante 0) scheitert mit `TooLarge` (r 0,5 bis 2) bzw.
    // `CurvatureTooSmall` (r 30) an der Torusfläche (`Fläche 2`), die Nahtkante (Kante 1) und
    // die einzige Kante des Apfels mit `SeamEdge`. gemessen auf master b43afdaa
    // Muss nach Task 2 gleich bleiben (scheitert vor jedem pole_vs-Aufrufer); eine Änderung ist
    // als Befund zu begründen.
    for (name, s) in bodies() {
        let ids: Vec<Id<Edge>> = s.edges.iter().map(|(id, _)| id).collect();
        for r in [0.5, 1.0, 2.0, 30.0] {
            for (i, &e) in ids.iter().enumerate() {
                let want = match (name, i, r) {
                    ("apple", _, _) | (_, 1, _) => "SeamEdge".to_string(),
                    (_, 0, r) if r < 10.0 => "TooLarge Fläche 2".to_string(),
                    _ => "CurvatureTooSmall Fläche 2".to_string(),
                };
                assert_eq!(blend_outcome(&s, e, r), want, "{name} Kante {i} r {r}");
            }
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
        assert_eq!(blend_outcome(&cyl, e, 5.0), "Ok -805.378388425");
        assert_eq!(blend_outcome(&cyl, e, 15.0), near_axis);
        assert_eq!(blend_outcome(&cyl, e, 20.0), near_axis);
        // r 30 (größer als der Zylinder): nicht „nahe der Achse“, sondern zu kleine Krümmung.
        assert_eq!(blend_outcome(&cyl, e, 30.0), "CurvatureTooSmall Wand 1");
    }
}
