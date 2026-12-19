use planora_kernel::boolean::*;
use planora_kernel::*;
use planora_math::*;
use planora_mesh::*;

fn k() -> AnalyticKernel {
    AnalyticKernel::default()
}

fn opts() -> TessellationOptions {
    TessellationOptions {
        chord_tolerance: 0.001,
    }
}

fn moved(s: &Solid, v: DVec3) -> Solid {
    k().transform(s, &DMat4::from_translation(v)).unwrap()
}

fn rel(a: f64, b: f64) -> f64 {
    ((a - b) / b).abs()
}

fn checked(s: &Solid) -> f64 {
    validate(s).unwrap();
    let m = tessellate(s, &opts()).unwrap();
    assert!(is_watertight(&m, 1e-6), "Netz nicht geschlossen");
    assert_oriented(&m);
    mass_properties(&m).volume
}

/// Jedes nicht entartete Dreieck ist wie die Normalen seiner Ecken orientiert.
fn assert_oriented(m: &Mesh) {
    for t in m.indices.as_chunks::<3>().0 {
        let (a, b, c) = (
            m.positions[t[0] as usize],
            m.positions[t[1] as usize],
            m.positions[t[2] as usize],
        );
        let n = (b - a).cross(c - a);
        if n.length() < 1e-14 {
            continue;
        }
        let avg = m.normals[t[0] as usize] + m.normals[t[1] as usize] + m.normals[t[2] as usize];
        assert!(n.dot(avg) > 0.0, "Dreieck entgegen der Normalen orientiert");
    }
}

#[test]
fn box_minus_cylinder_through() {
    let a = k().make_box(DVec3::splat(10.0)).unwrap();
    let cyl = moved(
        &k().make_cylinder(2.0, 14.0).unwrap(),
        DVec3::new(5.0, 5.0, -2.0),
    );
    let d = k().boolean(&a, &cyl, BoolOp::Difference).unwrap();
    let v = checked(&d);
    assert!(rel(v, 1000.0 - PI * 4.0 * 10.0) < 0.005, "{v}");
    assert_eq!(validate(&d).unwrap().genus, 1);
}

#[test]
fn box_minus_cylinder_blind_hole() {
    let a = k().make_box(DVec3::splat(10.0)).unwrap();
    let cyl = moved(
        &k().make_cylinder(2.0, 10.0).unwrap(),
        DVec3::new(5.0, 5.0, 5.0),
    );
    let d = k().boolean(&a, &cyl, BoolOp::Difference).unwrap();
    let v = checked(&d);
    assert!(rel(v, 1000.0 - PI * 4.0 * 5.0) < 0.005, "{v}");
}

#[test]
fn box_minus_flush_cylinder_of_equal_height() {
    let a = k().make_box(DVec3::splat(10.0)).unwrap();
    let cyl = moved(
        &k().make_cylinder(2.0, 10.0).unwrap(),
        DVec3::new(5.0, 5.0, 0.0),
    );
    let d = k().boolean(&a, &cyl, BoolOp::Difference).unwrap();
    let v = checked(&d);
    assert!(rel(v, 1000.0 - PI * 4.0 * 10.0) < 0.005, "{v}");
}

#[test]
fn cylinder_and_box_union_and_intersection() {
    let a = k().make_box(DVec3::splat(10.0)).unwrap();
    let cyl = moved(
        &k().make_cylinder(2.0, 14.0).unwrap(),
        DVec3::new(5.0, 5.0, -2.0),
    );
    let u = k().boolean(&a, &cyl, BoolOp::Union).unwrap();
    let i = k().boolean(&a, &cyl, BoolOp::Intersection).unwrap();
    let (vu, vi) = (checked(&u), checked(&i));
    assert!(rel(vi, PI * 4.0 * 10.0) < 0.005, "{vi}");
    assert!(rel(vu, 1000.0 + PI * 4.0 * 4.0) < 0.005, "{vu}");
}

/// Kanten-Berührungsfall: Die Kugel berührt die Schnittfläche x = 5 genau an deren Randkanten
/// (Tangentialpunkte und Pole auf den Quaderkanten). Solche Fälle sind laut Spec §12 kein Ziel;
/// der Kernel darf sie mit dem benannten Fehler `AmbiguousContact` ablehnen. Liefert er ein
/// Ergebnis, muss es vollständig stimmen. Die Geometrie selbst (Schnitt durch beide Pole) deckt
/// `half_sphere_by_a_larger_box` in `boolean_curved.rs` ohne Kantenberührung ab.
#[test]
fn half_sphere_by_a_box() {
    let sph = moved(&k().make_sphere(5.0).unwrap(), DVec3::new(5.0, 5.0, 5.0));
    let boxx = moved(
        &k().make_box(DVec3::new(10.0, 10.0, 10.0)).unwrap(),
        DVec3::new(5.0, 0.0, 0.0),
    );
    match k().boolean(&sph, &boxx, BoolOp::Intersection) {
        Ok(i) => {
            let v = checked(&i);
            assert!(rel(v, 2.0 / 3.0 * PI * 125.0) < 0.01, "{v}");
        }
        Err(BooleanError::AmbiguousContact) => {}
        Err(e) => panic!("unerwarteter Fehler: {e:?}"),
    }
}

#[test]
fn sphere_inside_a_box_makes_a_cavity() {
    let a = k().make_box(DVec3::splat(10.0)).unwrap();
    let sph = moved(&k().make_sphere(3.0).unwrap(), DVec3::splat(5.0));
    let d = k().boolean(&a, &sph, BoolOp::Difference).unwrap();
    assert_eq!(d.shells.len(), 2);
    let v = checked(&d);
    assert!(rel(v, 1000.0 - 4.0 / 3.0 * PI * 27.0) < 0.01, "{v}");
}

#[test]
fn coaxial_cylinders_union() {
    let a = k().make_cylinder(3.0, 10.0).unwrap();
    let b = moved(
        &k().make_cylinder(2.0, 10.0).unwrap(),
        DVec3::new(0.0, 0.0, 6.0),
    );
    let u = k().boolean(&a, &b, BoolOp::Union).unwrap();
    let v = checked(&u);
    assert!(rel(v, PI * 9.0 * 10.0 + PI * 4.0 * 6.0) < 0.005, "{v}");
}

#[test]
fn cone_cut_by_a_box() {
    let cone = k().make_cone(4.0, 8.0).unwrap();
    let boxx = moved(
        &k().make_box(DVec3::new(20.0, 20.0, 10.0)).unwrap(),
        DVec3::new(-10.0, -10.0, 4.0),
    );
    let d = k().boolean(&cone, &boxx, BoolOp::Difference).unwrap();
    // Stumpf von z = 0 bis 4: Kegelstumpf mit r = 4 → 2, h = 4
    let expect = PI * 4.0 / 3.0 * (16.0 + 8.0 + 4.0);
    let v = checked(&d);
    assert!(rel(v, expect) < 0.01, "{v} vs {expect}");
}

/// Gleich dicke, sich rechtwinklig kreuzende Zylinder (Achsen schneiden sich in der Mitte beider):
/// Die Vereinigung gelingt seit TP 6 exakt (zwei Ellipsen als Schnitt, wie in Fusion). Volumen =
/// Summe beider Zylinder minus Steinmetz-Schnitt 16·r³/3.
#[test]
fn equal_crossing_cylinders_unite_exactly() {
    let (r, l) = (2.0, 10.0);
    let a = k().make_cylinder(r, l).unwrap();
    let rot =
        DMat4::from_translation(DVec3::new(-5.0, 0.0, 5.0)) * DMat4::from_rotation_y(PI / 2.0);
    let b = k()
        .transform(&k().make_cylinder(r, l).unwrap(), &rot)
        .unwrap();
    let u = k().boolean(&a, &b, BoolOp::Union).unwrap();
    let expect = 2.0 * PI * r * r * l - 16.0 * r * r * r / 3.0;
    let v = checked(&u);
    assert!(rel(v, expect) < 0.005, "{v} vs {expect}");
}

/// Die „Acht“ (TP 6, Fall 3): Welle r = 10 minus Bohrung quer, die den Mantel innen in
/// (0, 10, 0) berührt (Bohrungsradius 4 wie im Handtest, dazu 2 und 9). In der Spitze an der
/// Berührecke legten Welle und Bohrung dasselbe Dreieck aus drei Randpunkten ab; das Netz war
/// deshalb nie dicht (Nachtest 4a). Geprüft: dicht, nicht als ungenau gemeldet, Dreiecke wie die
/// Normalen orientiert, Volumen nahe am feinsten Netz.
#[test]
fn figure_eight_mesh_is_watertight_at_the_touch() {
    for rb in [4.0, 2.0, 9.0] {
        let shaft = moved(
            &k().make_cylinder(10.0, 40.0).unwrap(),
            DVec3::new(0.0, 0.0, -20.0),
        );
        let rot = DMat4::from_translation(DVec3::new(-15.0, 10.0 - rb, 0.0))
            * DMat4::from_rotation_y(PI / 2.0);
        let bore = k()
            .transform(&k().make_cylinder(rb, 30.0).unwrap(), &rot)
            .unwrap();
        let s = k().boolean(&shaft, &bore, BoolOp::Difference).unwrap();
        validate(&s).unwrap();
        let fine = checked(&s);
        for tol in [0.01, 0.05, 0.1, 0.5] {
            let m = tessellate(
                &s,
                &TessellationOptions {
                    chord_tolerance: tol,
                },
            )
            .unwrap();
            assert!(
                m.inexact_faces.is_empty(),
                "r {rb}, Sehnentoleranz {tol}: ungenau"
            );
            assert!(
                is_watertight(&m, 1e-6),
                "r {rb}, Sehnentoleranz {tol}: Netz nicht dicht"
            );
            assert_oriented(&m);
            // Das Vieleck der Welle allein verliert bei Sehnentoleranz t etwa 0,13 · t Volumen.
            let v = mass_properties(&m).volume;
            assert!(
                rel(v, fine) < 0.2 * tol,
                "r {rb}, Sehnentoleranz {tol}: {v} statt {fine}"
            );
        }
    }
}

#[test]
fn volume_balance_holds_for_curved_operands() {
    let a = k().make_box(DVec3::splat(10.0)).unwrap();
    let cyl = moved(
        &k().make_cylinder(3.0, 14.0).unwrap(),
        DVec3::new(4.0, 6.0, -2.0),
    );
    let (va, vb) = (checked(&a), checked(&cyl));
    let vu = checked(&k().boolean(&a, &cyl, BoolOp::Union).unwrap());
    let vi = checked(&k().boolean(&a, &cyl, BoolOp::Intersection).unwrap());
    let vd = checked(&k().boolean(&a, &cyl, BoolOp::Difference).unwrap());
    assert!(
        (vu + vi - (va + vb)).abs() < 0.01 * (va + vb),
        "{vu} + {vi} != {va} + {vb}"
    );
    assert!((vd - (va - vi)).abs() < 0.01 * va, "{vd} != {va} - {vi}");
    for (op, v) in [
        (BoolOp::Union, vu),
        (BoolOp::Difference, vd),
        (BoolOp::Intersection, vi),
    ] {
        assert!(boolean_volume_plausible(op, va, vb, v, 0.01), "{op:?}");
    }
    assert!(!boolean_volume_plausible(
        BoolOp::Union,
        va,
        vb,
        0.5 * va,
        0.01
    ));
    assert!(!boolean_volume_plausible(
        BoolOp::Intersection,
        va,
        vb,
        va + vb,
        0.01
    ));
    assert!(!boolean_volume_plausible(
        BoolOp::Difference,
        va,
        vb,
        va * 1.2,
        0.01
    ));
}
