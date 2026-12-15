use planora_kernel::boolean::*;
use planora_kernel::*;
use planora_math::*;

fn k() -> AnalyticKernel {
    AnalyticKernel::default()
}

fn moved(s: &Solid, v: DVec3) -> Solid {
    k().transform(s, &DMat4::from_translation(v)).unwrap()
}

fn cube(size: f64) -> Solid {
    k().make_box(DVec3::splat(size)).unwrap()
}

#[test]
fn overlapping_boxes_union_difference_intersection_are_valid() {
    let a = cube(10.0);
    let b = moved(&cube(10.0), DVec3::splat(5.0));
    for op in [BoolOp::Union, BoolOp::Difference, BoolOp::Intersection] {
        let r = k()
            .boolean(&a, &b, op)
            .unwrap_or_else(|e| panic!("{op:?}: {e}"));
        let report = validate(&r).unwrap_or_else(|e| panic!("{op:?}: {e}"));
        assert_eq!(report.genus, 0, "{op:?}");
        assert_eq!(r.shells.len(), 1, "{op:?}");
    }
}

#[test]
fn contained_box_gives_a_cavity_with_two_shells() {
    let a = cube(10.0);
    let b = moved(&cube(2.0), DVec3::splat(4.0));
    let r = k().boolean(&a, &b, BoolOp::Difference).unwrap();
    assert_eq!(r.shells.len(), 2);
    validate(&r).unwrap();
    let u = k().boolean(&a, &b, BoolOp::Union).unwrap();
    assert_eq!(u.shells.len(), 1);
    let i = k().boolean(&a, &b, BoolOp::Intersection).unwrap();
    assert_eq!(i.shells.len(), 1);
    assert_eq!(i.faces.len(), 6);
}

#[test]
fn disjoint_boxes() {
    let a = cube(10.0);
    let b = moved(&cube(10.0), DVec3::new(30.0, 0.0, 0.0));
    assert_eq!(k().boolean(&a, &b, BoolOp::Union).unwrap().shells.len(), 2);
    assert_eq!(
        k().boolean(&a, &b, BoolOp::Difference).unwrap().faces.len(),
        6
    );
    assert_eq!(
        k().boolean(&a, &b, BoolOp::Intersection).unwrap_err(),
        BooleanError::EmptyResult
    );
}

#[test]
fn boxes_touching_at_a_face() {
    let a = cube(10.0);
    let b = moved(&cube(10.0), DVec3::new(10.0, 0.0, 0.0));
    let u = k().boolean(&a, &b, BoolOp::Union).unwrap();
    validate(&u).unwrap();
    assert_eq!(u.shells.len(), 1);
    assert_eq!(
        k().boolean(&a, &b, BoolOp::Intersection).unwrap_err(),
        BooleanError::EmptyResult
    );
    let d = k().boolean(&a, &b, BoolOp::Difference).unwrap();
    assert_eq!(d.faces.len(), 6);
}

#[test]
fn identical_operands() {
    let a = cube(10.0);
    assert_eq!(k().boolean(&a, &a, BoolOp::Union).unwrap().faces.len(), 6);
    assert_eq!(
        k().boolean(&a, &a, BoolOp::Intersection)
            .unwrap()
            .faces
            .len(),
        6
    );
    assert_eq!(
        k().boolean(&a, &a, BoolOp::Difference).unwrap_err(),
        BooleanError::EmptyResult
    );
}

#[test]
fn boxes_touching_only_at_an_edge_do_not_panic() {
    // Heutiges, festgeschriebenes Verhalten bei reiner Kantenberührung (Spec-Nicht-Ziel):
    // Vereinigen → Berührungsfehler, Abziehen → A unverändert, Schneiden → leer.
    let a = cube(10.0);
    let b = moved(&cube(10.0), DVec3::new(10.0, 10.0, 0.0));
    assert_eq!(
        k().boolean(&a, &b, BoolOp::Union).unwrap_err(),
        BooleanError::AmbiguousContact
    );
    let d = k().boolean(&a, &b, BoolOp::Difference).unwrap();
    validate(&d).unwrap();
    assert_eq!((d.shells.len(), d.faces.len()), (1, 6));
    assert_eq!(
        k().boolean(&a, &b, BoolOp::Intersection).unwrap_err(),
        BooleanError::EmptyResult
    );
}

#[test]
fn edge_touch_union_is_reported_as_contact() {
    // Kantenberührung ohne gemeinsame Fläche: klarer Berührungsfehler statt
    // „Kante N wird 4-mal verwendet“ (ResultInvalid)
    let a = cube(10.0);
    let b = moved(&cube(10.0), DVec3::new(10.0, 10.0, 0.0));
    let e = k().boolean(&a, &b, BoolOp::Union).unwrap_err();
    assert_eq!(e, BooleanError::AmbiguousContact);
    let text = e.to_string();
    assert!(text.contains("Kante"), "{text}");
    // Eckberührung liefert einen (nicht mannigfaltigen) Körper, keinen Fehler: nicht nennen
    assert!(!text.contains("Ecke"), "{text}");
}

#[test]
fn box_stacked_flush_on_a_box() {
    let a = cube(10.0);
    let small = k().make_box(DVec3::new(6.0, 6.0, 10.0)).unwrap();
    let b = moved(&small, DVec3::new(2.0, 2.0, 10.0));
    let u = k().boolean(&a, &b, BoolOp::Union).unwrap();
    validate(&u).unwrap();
    assert_eq!(u.shells.len(), 1);
}

#[test]
fn invalid_input_is_rejected() {
    let a = cube(10.0);
    let mut bad = cube(10.0);
    let id = Id::<Face>::from_index(0);
    bad.faces[id].outer.half_edges[0].forward = !bad.faces[id].outer.half_edges[0].forward;
    assert!(matches!(
        k().boolean(&a, &bad, BoolOp::Union),
        Err(BooleanError::InvalidInput(_))
    ));
}

#[test]
fn validator_checks_euler_per_shell() {
    let a = cube(10.0);
    let b = moved(&cube(2.0), DVec3::splat(4.0));
    let r = k().boolean(&a, &b, BoolOp::Difference).unwrap();
    let report = validate(&r).unwrap();
    assert_eq!(report.genus, 0);
    assert_eq!(report.faces, 12);
}

#[test]
fn boxes_touching_at_part_of_a_face_are_sewn_across_t_junctions() {
    let a = cube(10.0);
    let b = moved(&cube(10.0), DVec3::new(10.0, 5.0, 5.0));
    let u = k().boolean(&a, &b, BoolOp::Union).unwrap();
    validate(&u).unwrap();
    assert_eq!(u.shells.len(), 1);
    let d = k().boolean(&a, &b, BoolOp::Difference).unwrap();
    validate(&d).unwrap();
    let corner = moved(
        &k().make_box(DVec3::splat(5.0)).unwrap(),
        DVec3::new(0.0, 0.0, 10.0),
    );
    let u = k().boolean(&a, &corner, BoolOp::Union).unwrap();
    validate(&u).unwrap();
    assert_eq!(u.shells.len(), 1);
}

#[test]
fn coaxial_cylinder_stack_keeps_flush_faces_only_from_a() {
    let a = k().make_cylinder(5.0, 10.0).unwrap();
    let same = moved(&a, DVec3::new(0.0, 0.0, 10.0));
    let u = k().boolean(&a, &same, BoolOp::Union).unwrap();
    validate(&u).unwrap();
    // Mantel A, Mantel B, Boden A, Deckel B: die bündigen Kreisflächen entfallen
    assert_eq!(u.faces.len(), 4);
    let small = moved(
        &k().make_cylinder(3.0, 10.0).unwrap(),
        DVec3::new(0.0, 0.0, 10.0),
    );
    let u = k().boolean(&a, &small, BoolOp::Union).unwrap();
    validate(&u).unwrap();
    assert_eq!(u.shells.len(), 1);
    assert_eq!(k().boolean(&a, &a, BoolOp::Union).unwrap().faces.len(), 3);
    assert_eq!(
        k().boolean(&a, &a, BoolOp::Difference).unwrap_err(),
        BooleanError::EmptyResult
    );
}

#[test]
fn shells_must_cover_every_face_once() {
    let mut s = cube(10.0);
    s.shells[0].faces.pop();
    assert!(matches!(
        validate(&s),
        Err(ValidationError::ShellMembership(_))
    ));
}

#[test]
fn boxes_touching_only_at_a_corner_give_two_shells() {
    // Eckberührung (Spec-Nicht-Ziel): kein Fehler, sondern ein Körper aus zwei Schalen mit
    // gemeinsamer Ecke (nicht mannigfaltig, bewusst akzeptiert; siehe offene-punkte.md)
    let a = cube(10.0);
    let b = moved(&cube(10.0), DVec3::splat(10.0));
    let u = k().boolean(&a, &b, BoolOp::Union).unwrap();
    validate(&u).unwrap();
    assert_eq!((u.shells.len(), u.faces.len()), (2, 12));
}

fn invalid_message(r: Result<Solid, BooleanError>) -> String {
    match r {
        Err(BooleanError::InvalidInput(m)) => m,
        other => panic!("InvalidInput erwartet, war {:?}", other.map(|_| ())),
    }
}

#[test]
fn empty_solid_is_rejected() {
    let a = cube(10.0);
    let m = invalid_message(k().boolean(&a, &Solid::new(), BoolOp::Union));
    assert!(m.contains("Körper B"), "{m}");
    let m = invalid_message(k().boolean(&Solid::new(), &a, BoolOp::Difference));
    assert!(m.contains("Körper A"), "{m}");
}

#[test]
fn non_finite_vertex_is_rejected() {
    let a = cube(10.0);
    let mut bad = cube(10.0);
    bad.vertices[Id::<Vertex>::from_index(0)].point.x = f64::NAN;
    invalid_message(k().boolean(&a, &bad, BoolOp::Union));
    bad.vertices[Id::<Vertex>::from_index(0)].point.x = f64::INFINITY;
    invalid_message(k().boolean(&bad, &a, BoolOp::Intersection));
}

#[test]
fn non_finite_curve_parameter_is_rejected() {
    let a = cube(10.0);
    let mut bad = k().make_cylinder(2.0, 5.0).unwrap();
    let e = Id::<Edge>::from_index(0);
    bad.edges[e].t1 = f64::INFINITY;
    invalid_message(k().boolean(&a, &bad, BoolOp::Union));
    bad.edges[e].t1 = f64::NAN;
    invalid_message(k().boolean(&a, &bad, BoolOp::Difference));
}

/// Quader 40×30×20 und Kugel r = 20, deren Mitte auf Quaderkanten bzw. -ecken liegt: Der
/// Schnittkreis einer Seitenfläche berührt dort eine Nachbarkante tangential (Kugelhöhe =
/// Quaderhöhe), zwei abgehende Kurven haben am Knoten dieselbe Richtung. Früher
/// `AmbiguousContact`; die Reihenfolge entscheidet jetzt die Krümmung.
#[test]
fn sphere_on_box_corner_with_tangent_section_circles() {
    let r = 20.0;
    let b = k().make_box(DVec3::new(40.0, 30.0, 20.0)).unwrap();
    let vol = |s: &Solid| {
        planora_measure::mass_properties(s, 1e-8, &|| false)
            .unwrap()
            .volume
    };
    let v_box = 40.0 * 30.0 * 20.0;
    let v_sphere = 4.0 / 3.0 * PI * r * r * r;
    let near = |a: f64, b: f64, what: &str| {
        assert!((a - b).abs() < 1e-6 * v_box, "{what}: {a} != {b}");
    };
    // Mitte und erwartetes Schnittvolumen als Anteil der Kugel (None: kein einfacher Anteil)
    for (c, part) in [
        (DVec3::new(40.0, 0.0, 0.0), Some(1.0 / 8.0)),
        (DVec3::new(20.0, 0.0, 0.0), Some(1.0 / 4.0)),
        (DVec3::new(40.0, 15.0, 0.0), None),
        (DVec3::new(0.0, 0.0, 0.0), Some(1.0 / 8.0)),
        (DVec3::new(40.0, 0.0, 20.0), Some(1.0 / 8.0)),
    ] {
        let s = moved(&k().make_sphere(r).unwrap(), c);
        let v: Vec<f64> = [BoolOp::Intersection, BoolOp::Difference, BoolOp::Union]
            .into_iter()
            .map(|op| {
                let res = boolean(&b, &s, op, &Tolerance::default())
                    .unwrap_or_else(|e| panic!("{c} {op:?}: {e:?}"));
                validate(&res).unwrap_or_else(|e| panic!("{c} {op:?}: {e}"));
                vol(&res)
            })
            .collect();
        near(v[0] + v[1], v_box, &format!("{c} I + D"));
        near(v[2], v_box + v_sphere - v[0], &format!("{c} U"));
        if let Some(p) = part {
            near(v[0], p * v_sphere, &format!("{c} I"));
        }
    }
}

fn block(min: DVec3, size: DVec3) -> Solid {
    moved(&k().make_box(size).unwrap(), min)
}

/// Quader 40 × 30 × 20 mit einem Zapfen 16 × 12 × 10 obendrauf (ein Körper).
fn block_with_boss() -> Solid {
    let base = block(
        DVec3::new(-20.0, -15.0, -20.0),
        DVec3::new(40.0, 30.0, 20.0),
    );
    let boss = block(DVec3::new(-8.0, -6.0, 0.0), DVec3::new(16.0, 12.0, 10.0));
    k().boolean(&base, &boss, BoolOp::Union).unwrap()
}

#[test]
fn cut_below_boss_with_same_footprint_leaves_two_lumps_touching_at_edges() {
    // Handtest 2, H2 b: Ausschneiden mit der Grundfläche des Zapfens nach unten. Seitenflächen
    // von Werkzeug und Zapfen sind deckungsgleich; der Zapfen hängt danach nur noch an seinen
    // vier Bodenkanten. Früher: „Kante N wird 4-mal verwendet“.
    let body = block_with_boss();
    let tool = block(DVec3::new(-8.0, -6.0, -10.0), DVec3::new(16.0, 12.0, 10.0));
    let r = k()
        .boolean(&body, &tool, BoolOp::Difference)
        .unwrap_or_else(|e| panic!("{e}"));
    validate(&r).unwrap();
    assert_eq!(r.shells.len(), 2);
    let lumps = split_lumps(&r, &k().tolerance);
    assert_eq!(lumps.len(), 2);
    for l in &lumps {
        validate(l).unwrap();
    }
    // Ein Stück ist der Zapfen (z 0 … 10), das andere der Quader mit Tasche (z −20 … 0).
    let z = |s: &Solid| {
        s.vertices
            .iter()
            .map(|(_, v)| v.point.z)
            .fold((f64::MAX, f64::MIN), |(a, b), z| (a.min(z), b.max(z)))
    };
    let mut ranges: Vec<(f64, f64)> = lumps.iter().map(z).collect();
    ranges.sort_by(|a, b| a.0.total_cmp(&b.0));
    assert_eq!(ranges, vec![(-20.0, 0.0), (0.0, 10.0)]);
}

#[test]
fn union_overlapping_one_lump_and_edge_touching_another_is_valid() {
    // H2 a im Kleinen: Das Werkzeug überlappt einen Körperteil und berührt einen zweiten nur an
    // einer Kante. Das Ergebnis besteht aus zwei Stücken, die sich an der Kante berühren.
    let two = k()
        .boolean(
            &block(DVec3::splat(-5.0), DVec3::splat(10.0)),
            &block(DVec3::new(10.0, 10.0, 0.0), DVec3::splat(10.0)),
            BoolOp::Union,
        )
        .unwrap();
    assert_eq!(two.shells.len(), 2);
    let tool = cube(10.0);
    let r = k()
        .boolean(&tool, &two, BoolOp::Union)
        .unwrap_or_else(|e| panic!("{e}"));
    validate(&r).unwrap();
    assert_eq!(r.shells.len(), 2);
    let r = k()
        .boolean(&two, &tool, BoolOp::Union)
        .unwrap_or_else(|e| panic!("{e}"));
    validate(&r).unwrap();
    assert_eq!(r.shells.len(), 2);
}

#[test]
fn body_touching_itself_at_an_edge_stays_an_error() {
    // Offener Rest von H2: Hängt das Ergebnis als EIN Stück zusammen und berührt es sich selbst
    // an einer Kante, bliebe eine nicht mannigfaltige Ecke. Das bleibt ein Fehler.
    let u = |a: &Solid, b: &Solid| k().boolean(a, b, BoolOp::Union).unwrap();
    let hook = u(
        &u(
            &block(DVec3::new(10.0, 10.0, 0.0), DVec3::splat(10.0)),
            &block(DVec3::new(2.0, 20.0, 0.0), DVec3::new(18.0, 5.0, 10.0)),
        ),
        &block(DVec3::new(2.0, 8.0, 0.0), DVec3::new(6.0, 17.0, 10.0)),
    );
    assert_eq!(hook.shells.len(), 1);
    assert!(matches!(
        k().boolean(&cube(10.0), &hook, BoolOp::Union),
        Err(BooleanError::ResultInvalid(_))
    ));
}
