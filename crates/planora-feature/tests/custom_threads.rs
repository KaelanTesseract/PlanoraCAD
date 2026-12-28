//! Eigene Gewinde in der Bibliothek (TP 11 Etappe 2). Alle Maße sind erfunden.

use ThreadStandard::Custom;
use planora_feature::thread_library::{
    self as norm, CustomClass, CustomFault, CustomThread, MAX_CUSTOM_THREADS,
    MAX_THREAD_NAME_CHARS, ThreadDims, ThreadLibrary, ThreadStandard,
};
use planora_feature::*;
use planora_kernel::Surface;
use planora_math::{DVec3, Tolerance};

fn class(name: &str, [major, pitch_diameter, minor]: [f64; 3]) -> CustomClass {
    CustomClass {
        name: name.into(),
        major,
        pitch_diameter,
        minor,
    }
}

/// Eintrag mit einer Außenklasse „a“ und einer Innenklasse „A“.
fn entry(size: &str, designation: &str, nominal: f64, pitch: f64) -> CustomThread {
    let at = |shift: f64| {
        [
            nominal + shift,
            nominal + shift - 0.6 * pitch,
            nominal + shift - 1.2 * pitch,
        ]
    };
    CustomThread {
        size: size.into(),
        designation: designation.into(),
        nominal,
        pitch,
        external: vec![class("a", at(-0.1))],
        internal: vec![class("A", at(0.1))],
    }
}

fn bolt_only() -> CustomThread {
    CustomThread {
        external: vec![class("a", [19.9, 18.6, 17.4])],
        internal: Vec::new(),
        ..entry("20", "Test 20x2", 20.0, 2.0)
    }
}

fn library(list: Vec<CustomThread>) -> ThreadLibrary {
    let (library, faults) = ThreadLibrary::new(list);
    assert_eq!(faults, []);
    library
}

fn designations_of(library: &ThreadLibrary) -> Vec<String> {
    let sizes = library.sizes(Custom);
    let all = sizes.iter().map(|(s, _)| library.designations(Custom, s));
    all.flatten().collect()
}

#[test]
fn custom_entries_join_the_library() {
    let l = library(vec![bolt_only()]);
    let want = ThreadDims {
        major: 19.9,
        pitch_diameter: 18.6,
        minor: 17.4,
        pitch: 2.0,
    };
    assert_eq!(l.dims(Custom, "Test 20x2", "a", false), Some(want));
    assert_eq!(l.dims(Custom, "Test 20x2", "a", true), None);
    assert_eq!(l.dims(Custom, "Test 20x2", "b", false), None);
    assert_eq!(l.dims(Custom, "Test 20x3", "a", false), None);
    assert_eq!(l.standards(false).last(), Some(&Custom));
    assert_eq!(l.standards(false).len(), norm::standards(false).len() + 1);
    assert_eq!(l.standards(true), norm::standards(true));
    assert_eq!(l.sizes(Custom), [("20".to_string(), 20.0)]);
    assert_eq!(l.designations(Custom, "20"), ["Test 20x2"]);
    assert_eq!(l.classes(Custom, false), ["a"]);
    assert!(l.classes(Custom, true).is_empty());
    let spec = ThreadSpec::from_library(&l, Custom, "Test 20x2", "a", false, true).unwrap();
    assert_eq!((spec.standard, spec.dims), (Custom, want));
    let none = ThreadLibrary::default();
    ThreadSpec::from_library(&none, Custom, "Test 20x2", "a", false, true).unwrap_err();
}

#[test]
fn without_custom_entries_nothing_changes() {
    let (empty, faults) = ThreadLibrary::new(Vec::new());
    assert_eq!(faults, []);
    let filled = library(vec![entry("20", "Test 20x2", 20.0, 2.0)]);
    for tapered in [false, true] {
        assert_eq!(empty.standards(tapered), norm::standards(tapered));
    }
    for l in [&ThreadLibrary::default(), &empty, &filled] {
        for &s in norm::standards(false).iter().chain(norm::standards(true)) {
            let sizes: Vec<_> = norm::sizes(s)
                .iter()
                .map(|z| (z.label.to_string(), z.nominal))
                .collect();
            assert_eq!(l.sizes(s), sizes);
            for internal in [false, true] {
                assert_eq!(l.classes(s, internal), norm::classes(s, internal));
            }
            for (size, nominal) in &sizes {
                assert_eq!(l.designations(s, size), norm::designations(s, size));
                for d in norm::designations(s, size) {
                    for internal in [false, true] {
                        for c in norm::classes(s, internal) {
                            let want = norm::dims(s, &d, c, internal);
                            assert_eq!(l.dims(s, &d, c, internal), want, "{d} {c}");
                        }
                    }
                }
                for v in [*nominal, nominal * 1.07] {
                    for internal in [false, true] {
                        assert_eq!(l.suggest(s, v, internal), norm::suggest(s, v, internal));
                    }
                    assert_eq!(l.suggest_for_hole(s, v), norm::suggest_for_hole(s, v));
                }
            }
        }
    }
    // Die freien Funktionen und eine leere Bibliothek kennen keine eigenen Gewinde.
    assert!(norm::sizes(Custom).is_empty() && empty.sizes(Custom).is_empty());
    assert!(norm::designations(Custom, "20").is_empty());
    assert!(empty.designations(Custom, "20").is_empty());
    for internal in [false, true] {
        assert!(norm::classes(Custom, internal).is_empty());
        assert!(empty.classes(Custom, internal).is_empty());
        assert_eq!(norm::dims(Custom, "Test 20x2", "a", internal), None);
        assert_eq!(norm::suggest(Custom, 20.0, internal), None);
        assert_eq!(empty.suggest(Custom, 20.0, internal), None);
    }
    assert_eq!(norm::taper_dims(Custom, "Test 20x2"), None);
    assert_eq!(norm::suggest_for_hole(Custom, 20.0), None);
    assert_eq!(empty.suggest_for_hole(Custom, 20.0), None);
}

#[test]
fn sizes_come_once_and_ascending() {
    let l = library(vec![
        entry("30", "Test 30x3", 30.0, 3.0),
        entry("12", "Test 12x2", 12.0, 2.0),
        entry(" 30 ", "Test 30x1", 30.0, 1.0),
    ]);
    let want = [("12".to_string(), 12.0), ("30".to_string(), 30.0)];
    assert_eq!(l.sizes(Custom), want);
    // In der Reihenfolge der Einträge: Der erste ist die Vorgabe der Größe.
    assert_eq!(l.designations(Custom, "30"), ["Test 30x3", "Test 30x1"]);
    assert_eq!(l.designations(Custom, "12"), ["Test 12x2"]);
}

#[test]
fn classes_are_the_union_of_all_entries() {
    let mut second = entry("30", "Test 30x3", 30.0, 3.0);
    second.external = vec![
        class("b", [29.8, 28.0, 26.2]),
        class("a", [29.9, 28.1, 26.3]),
    ];
    let l = library(vec![entry("20", "Test 20x2", 20.0, 2.0), second]);
    assert_eq!(l.classes(Custom, false), ["a", "b"]);
    assert_eq!(l.classes(Custom, true), ["A"]);
    assert_eq!(l.dims(Custom, "Test 20x2", "b", false), None);
    assert_eq!(l.dims(Custom, "Test 30x3", "b", false).unwrap().major, 29.8);
}

#[test]
fn suggestions_follow_the_rules_of_the_norms() {
    let l = library(vec![
        entry("30", "Test 30x3", 30.0, 3.0),
        entry("20", "Test 20x2", 20.0, 2.0),
        entry("20", "Test 20x1", 20.0, 1.0),
    ]);
    for (d, internal, want) in [
        (21.0, true, "Test 20x2"),
        (29.0, false, "Test 30x3"),
        // Gleichstand: innen die kleinere, außen die größere Größe.
        (25.0, true, "Test 20x2"),
        (25.0, false, "Test 30x3"),
    ] {
        assert_eq!(l.suggest(Custom, d, internal).as_deref(), Some(want), "{d}");
    }
    // Kern innen: 17,7 (20x2) und 26,5 (30x3).
    for (drill, want) in [
        (17.7, "Test 20x2"),
        (22.0, "Test 20x2"),
        (23.0, "Test 30x3"),
    ] {
        let got = l.suggest_for_hole(Custom, drill);
        assert_eq!(got.as_deref(), Some(want), "{drill}");
    }
    for bad in [f64::NAN, f64::INFINITY, 0.0, -1.0] {
        assert_eq!(l.suggest(Custom, bad, true), None);
        assert_eq!(l.suggest_for_hole(Custom, bad), None);
    }
    assert_eq!(
        library(vec![bolt_only()]).suggest_for_hole(Custom, 17.0),
        None
    );
}

#[test]
fn bad_entries_are_named() {
    use CustomFault::*;
    let good = || entry("20", "Test 20x2", 20.0, 2.0);
    let changed = |change: &dyn Fn(&mut CustomThread)| {
        let mut t = good();
        t.designation = "Falsch".into();
        change(&mut t);
        t
    };
    let mut bad: Vec<(CustomThread, CustomFault)> = vec![
        (changed(&|t| t.size = String::new()), Empty),
        (changed(&|t| t.designation = "  ".into()), Empty),
        (changed(&|t| t.external[0].name = String::new()), Empty),
        (changed(&|t| t.internal[0].name = " ".into()), Empty),
        (
            changed(&|t| {
                t.external.clear();
                t.internal.clear();
            }),
            Empty,
        ),
        (changed(&|t| t.pitch = 20.0), Order),
        (changed(&|t| t.pitch = 20.5), Order),
        (
            changed(&|t| t.external.push(class(" a ", [19.9, 18.6, 17.4]))),
            Duplicate,
        ),
        (
            changed(&|t| t.internal.push(t.internal[0].clone())),
            Duplicate,
        ),
    ];
    // Zählt in Zeichen, ohne Leerraum am Rand.
    let name = |n: usize| format!(" {} ", "ü".repeat(n));
    let mut longest = good();
    longest.designation = name(MAX_THREAD_NAME_CHARS);
    longest.external[0].name = name(MAX_THREAD_NAME_CHARS);
    longest.check().unwrap();
    let long = name(MAX_THREAD_NAME_CHARS + 1);
    bad.push((changed(&|t| t.size = long.clone()), TooLong));
    bad.push((changed(&|t| t.designation = long.clone()), TooLong));
    bad.push((changed(&|t| t.internal[0].name = long.clone()), TooLong));
    for v in [f64::NAN, 0.0, -1.0, f64::INFINITY, 1.01 * MAX_COORD_MM] {
        bad.push((changed(&|t| t.nominal = v), Number));
        bad.push((changed(&|t| t.pitch = v), Number));
        bad.push((changed(&|t| t.external[0].major = v), Number));
        bad.push((changed(&|t| t.external[0].pitch_diameter = v), Number));
        bad.push((changed(&|t| t.internal[0].minor = v), Number));
    }
    // Gleich heißt auch: gleich bis auf den Rundungsfehler.
    for dims in [
        [19.9, 18.6, 18.6],
        [19.9, 18.6, 18.7],
        [18.6, 18.6, 17.4],
        [18.5, 18.6, 17.4],
        [19.9, 0.3, 0.1 + 0.2 - 1e-13],
    ] {
        bad.push((changed(&|t| t.external[0] = class("a", dims)), Order));
        bad.push((changed(&|t| t.internal[0] = class("A", dims)), Order));
    }
    good().check().unwrap();
    for (t, want) in bad {
        assert_eq!(t.check(), Err(want), "{t:?}");
        // Gute Einträge daneben bleiben.
        let last = entry("30", "Test 30x3", 30.0, 3.0);
        let (l, faults) = ThreadLibrary::new(vec![good(), t, last]);
        assert_eq!(faults, [(1, want)]);
        assert_eq!(designations_of(&l), ["Test 20x2", "Test 30x3"]);
    }
}

#[test]
fn the_first_of_two_equal_designations_stays() {
    let mut second = entry("30", " Test 20x2 ", 30.0, 3.0);
    let (l, faults) = ThreadLibrary::new(vec![entry("20", "Test 20x2", 20.0, 2.0), second.clone()]);
    assert_eq!(faults, [(1, CustomFault::Duplicate)]);
    assert_eq!(l.sizes(Custom), [("20".to_string(), 20.0)]);
    // Ein abgelehnter Eintrag belegt seine Bezeichnung nicht.
    let mut broken = entry("20", "Test 20x2", 20.0, 2.0);
    broken.nominal = f64::NAN;
    second.external[0].name = " a ".into();
    let (l, faults) = ThreadLibrary::new(vec![broken, second]);
    assert_eq!(faults, [(0, CustomFault::Number)]);
    // Leerraum am Rand gehört nicht zum Namen.
    assert!(l.dims(Custom, "Test 20x2", "a", false).is_some());
}

#[test]
fn too_many_entries_are_refused() {
    let many = |n: usize| -> Vec<_> {
        (0..n)
            .map(|i| entry("20", &format!("Test {i}"), 20.0, 2.0))
            .collect()
    };
    assert_eq!(MAX_CUSTOM_THREADS, 2000);
    assert_eq!(ThreadLibrary::new(many(2000)).1, []);
    let (l, faults) = ThreadLibrary::new(many(2002));
    let want = [(2000, CustomFault::TooMany), (2001, CustomFault::TooMany)];
    assert_eq!(faults, want);
    assert_eq!(l.designations(Custom, "20").len(), 2000);
}

/// Bolzen Ø 20 mit einem Gewinde, das nur im Schritt steht: Gerechnet wird mit seinen Maßen.
#[test]
fn a_thread_step_computes_without_the_library() {
    let mut d = Document::new();
    let kind = FeatureKind::Cylinder {
        radius: 10.0,
        height: 30.0,
        origin: DVec3::ZERO,
    };
    let feature = d.add_feature("Bolzen", kind).unwrap();
    let body = BodyRef { feature, index: 0 };
    let solid = d.body(body).unwrap();
    let round = |s: &Surface| matches!(s, Surface::Cylinder { .. });
    let (side, _) = solid.faces.iter().find(|(_, f)| round(&f.surface)).unwrap();
    let faces = vec![FaceRef::from_face(solid, side, &Tolerance::default()).unwrap()];
    let thread = ThreadSpec {
        standard: Custom,
        designation: "Test 20x2".into(),
        class: "a".into(),
        right_handed: true,
        dims: ThreadDims {
            major: 19.9,
            pitch_diameter: 18.6,
            minor: 17.4,
            pitch: 2.0,
        },
    };
    let kind = FeatureKind::Thread(Box::new(ThreadFeature {
        picks: vec![FacePick { body, faces }],
        thread,
        internal: false,
        part: None,
        modeled: false,
    }));
    let feature = d.add_feature("Gewinde", kind).unwrap();
    assert_eq!(d.feature(feature).unwrap().status, FeatureStatus::Ok);
    let solid = d.body(BodyRef { feature, index: 0 }).unwrap();
    let radii: Vec<f64> = solid
        .faces
        .iter()
        .filter_map(|(_, f)| match f.surface {
            Surface::Cylinder { radius, .. } => Some(radius),
            _ => None,
        })
        .collect();
    assert_eq!(radii.len(), 1);
    assert!((radii[0] - 9.95).abs() < 1e-9, "{radii:?}");
}

fn nut_only(size: &str, designation: &str, nominal: f64) -> CustomThread {
    CustomThread {
        external: Vec::new(),
        ..entry(size, designation, nominal, 2.0)
    }
}

fn screw_only(size: &str, designation: &str, nominal: f64) -> CustomThread {
    CustomThread {
        internal: Vec::new(),
        ..entry(size, designation, nominal, 2.0)
    }
}

/// Vorgeschlagen wird nur, was auf der gewünschten Seite eine Klasse hat.
#[test]
fn suggestions_look_at_the_wanted_side() {
    let l = library(vec![
        screw_only("12", "Bolzen 12", 12.0),
        nut_only("12", "Mutter 12", 12.0),
        nut_only("20", "Mutter 20", 20.0),
        screw_only("20", "Bolzen 20", 20.0),
        screw_only("25", "Bolzen 25", 25.0),
        nut_only("30", "Mutter 30", 30.0),
    ]);
    for (d, internal, want) in [
        (12.0, true, "Mutter 12"),
        (12.0, false, "Bolzen 12"),
        (20.0, true, "Mutter 20"),
        (20.0, false, "Bolzen 20"),
        (25.5, true, "Mutter 30"),
        (30.0, false, "Bolzen 25"),
    ] {
        let got = l.suggest(Custom, d, internal);
        assert_eq!(got.as_deref(), Some(want), "{d} {internal}");
    }
    let screws = library(vec![screw_only("12", "Bolzen 12", 12.0)]);
    assert_eq!(screws.suggest(Custom, 12.0, true), None);
}

#[test]
fn a_hole_takes_the_first_designation_with_an_internal_class() {
    let l = library(vec![
        screw_only("12", "Bolzen 12", 12.0),
        nut_only("12", "Mutter 12", 12.0),
        nut_only("30", "Mutter 30", 30.0),
    ]);
    // Kern innen: 9,7 und 27,7.
    for (drill, want) in [(9.7, "Mutter 12"), (27.7, "Mutter 30")] {
        let got = l.suggest_for_hole(Custom, drill);
        assert_eq!(got.as_deref(), Some(want), "{drill}");
    }
}

/// Bei gleichem Nenndurchmesser gewinnt auf beiden Seiten der erste Eintrag.
#[test]
fn equal_nominal_diameters_take_the_first_size() {
    let l = library(vec![
        entry("20 grob", "Test 20x3", 20.0, 3.0),
        entry("20 fein", "Test 20x1", 20.0, 1.0),
    ]);
    for internal in [false, true] {
        for d in [18.0, 20.0, 23.0] {
            let got = l.suggest(Custom, d, internal);
            assert_eq!(got.as_deref(), Some("Test 20x3"), "{d} {internal}");
        }
    }
}

/// Die erste Nennung einer Größe bestimmt ihren Nenndurchmesser und damit Platz und Vorschlag.
#[test]
fn the_first_entry_sets_the_nominal_diameter_of_a_size() {
    let l = library(vec![
        entry("A", "Test A1", 30.0, 2.0),
        entry("B", "Test B1", 20.0, 2.0),
        entry("A", "Test A2", 10.0, 2.0),
    ]);
    let want = [("B".to_string(), 20.0), ("A".to_string(), 30.0)];
    assert_eq!(l.sizes(Custom), want);
    assert_eq!(l.designations(Custom, "A"), ["Test A1", "Test A2"]);
    assert_eq!(l.suggest(Custom, 10.0, true).as_deref(), Some("Test B1"));
}

/// Die Klassen einer Bezeichnung stehen in der Reihenfolge ihres Eintrags.
#[test]
fn classes_of_a_designation_keep_its_order() {
    let mut first = entry("20", "Test 20x2", 20.0, 2.0);
    first.internal = vec![
        class("fein", [20.1, 18.9, 17.7]),
        class("grob", [20.3, 19.1, 17.9]),
    ];
    let mut second = entry("30", "Test 30x2", 30.0, 2.0);
    second.internal = vec![
        class("grob", [30.3, 29.1, 27.9]),
        class("fein", [30.1, 28.9, 27.7]),
    ];
    let l = library(vec![first, second]);
    let of = |d: &str, internal| l.classes_of(Custom, d, internal);
    assert_eq!(of("Test 20x2", true), ["fein", "grob"]);
    assert_eq!(of("Test 30x2", true), ["grob", "fein"]);
    assert_eq!(of("Test 30x2", false), ["a"]);
    assert!(of("Test 40x2", true).is_empty());
    // Bei den Normen: die Klassen, für die es Maße gibt.
    for &s in norm::standards(false) {
        for z in norm::sizes(s) {
            for d in norm::designations(s, z.label) {
                for internal in [false, true] {
                    let mut want = norm::classes(s, internal).to_vec();
                    want.retain(|c| norm::dims(s, &d, c, internal).is_some());
                    assert_eq!(l.classes_of(s, &d, internal), want, "{d}");
                }
            }
        }
    }
}
