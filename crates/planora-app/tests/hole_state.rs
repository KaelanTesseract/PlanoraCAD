//! Bohrung im App-Zustand (TP 11, Task 11, Spec §6): Anlegen und Bearbeiten als je ein
//! Rückgängig-Schritt, Meldungen mit Feld, Auswahl aus der Gewindebibliothek.

mod common;

use planora_app::hole_state::*;
use planora_app::state::*;
use planora_app::thread_choice::*;
use planora_app::workspace::*;
use planora_feature::planes::PlaneBase;
use planora_feature::thread_library::{
    self, CustomClass, CustomThread, ThreadLibrary, ThreadStandard,
};
use planora_feature::*;
use planora_i18n::tr;
use planora_math::{DVec2, DVec3, Tolerance};
use planora_project::config::Config;
use planora_project::library::Library;

fn ws() -> Workspace {
    let root = common::temp_root("planora-hole-state");
    Workspace::new(Some(Library::open(&root).unwrap()), Config::default())
}

/// Quader 60×60×40 mit einer Ecke im Ursprung.
fn quader(s: &mut AppState) -> FeatureId {
    let kind = FeatureKind::Box {
        size: DVec3::new(60.0, 60.0, 40.0),
        origin: DVec3::ZERO,
    };
    let id = s.document.add_feature("Quader", kind).unwrap();
    s.refresh();
    id
}

fn oberseite(s: &AppState, q: FeatureId) -> PlaneBase {
    let r = BodyRef {
        feature: q,
        index: 0,
    };
    let solid = s.document.body(r).unwrap();
    let (id, _) = solid
        .faces
        .iter()
        .find(|(f, _)| {
            planora_sketch::plane_of_face(solid, *f).is_some_and(|p| p.z.dot(DVec3::Z) > 0.999)
        })
        .unwrap();
    PlaneBase::Face(FaceRef::from_face(solid, id, &Tolerance::default()).unwrap())
}

fn bohrung(s: &AppState, q: FeatureId) -> HoleSpec {
    HoleSpec {
        feature: HoleFeature {
            placement: HolePlacement::AtPoint {
                plane: oberseite(s, q),
                point: HolePoint::Free(DVec2::ZERO),
                edges: Vec::new(),
            },
            shape: HoleShape::Simple,
            tap: HoleTap::None,
            diameter: 10.0,
            tip_angle: Some(118.0),
            extent: HoleExtent::Distance(20.0),
            flip: false,
            participants: Participants::Auto,
        },
        formulas: Formulas::new(),
    }
}

fn status(s: &AppState, id: FeatureId) -> FeatureStatus {
    s.document.feature(id).unwrap().status.clone()
}

fn schritte(w: &mut Workspace) -> usize {
    w.observe_history(false);
    w.active_tab().history().undo_len()
}

#[test]
fn create_is_one_undo_step_and_a_failure_none() {
    let mut w = ws();
    let q = quader(&mut w.active_tab_mut().state);
    let vorher = schritte(&mut w);
    let s = &mut w.active_tab_mut().state;
    let spec = bohrung(s, q);
    let id = s.create_hole(spec.clone()).unwrap();
    assert_eq!(status(s, id), FeatureStatus::Ok);
    assert_eq!(s.document.feature(id).unwrap().kind, spec.kind());
    assert_eq!(
        s.document.feature(id).unwrap().name,
        format!("{} 1", tr!("feature-label-hole"))
    );
    assert_eq!(schritte(&mut w), vorher + 1);

    // Neben dem Körper: nichts bleibt, auch kein Schritt und kein verbrauchter Name.
    let s = &mut w.active_tab_mut().state;
    let mut daneben = spec.clone();
    if let HolePlacement::AtPoint { point, .. } = &mut daneben.feature.placement {
        *point = HolePoint::Free(DVec2::new(500.0, 0.0));
    }
    let n = s.document.features().len();
    let e = s.create_hole(daneben).unwrap_err();
    assert!(e.ends_with(&tr!("extrude-no-target")), "{e}");
    assert_eq!(s.document.features().len(), n);
    assert_eq!(schritte(&mut w), vorher + 1);
    let s = &mut w.active_tab_mut().state;
    // Größer als die erste an derselben Stelle: sonst bliebe nichts wegzunehmen.
    let mut groesser = spec;
    groesser.feature.diameter += 2.0;
    let zweite = s.create_hole(groesser).unwrap();
    assert_eq!(
        s.document.feature(zweite).unwrap().name,
        format!("{} 2", tr!("feature-label-hole"))
    );
}

#[test]
fn edit_is_one_undo_step_and_only_takes_holes() {
    let mut w = ws();
    let s = &mut w.active_tab_mut().state;
    let q = quader(s);
    let mut spec = bohrung(s, q);
    let id = s.create_hole(spec.clone()).unwrap();
    let vorher = schritte(&mut w);
    let s = &mut w.active_tab_mut().state;
    spec.formulas.insert(FieldKey::Tiefe, "10+15".into());
    assert_eq!(
        s.apply_hole_edit(id, spec.clone(), &[]),
        Ok(EditOutcome::default())
    );
    let f = s.document.feature(id).unwrap();
    assert_eq!(field_value(&f.kind, FieldKey::Tiefe), Some(25.0));
    assert_eq!(f.formulas()[&FieldKey::Tiefe], "10+15");
    assert!(s.apply_hole_edit(q, spec, &[]).is_err());
    assert_eq!(schritte(&mut w), vorher + 1);
}

#[test]
fn copy_reports_the_same_error_and_leaves_the_document() {
    let mut s = AppState::new();
    let q = quader(&mut s);
    let mut spec = bohrung(&s, q);
    let n = s.document.features().len();
    assert!(hole_on_copy(&s.document, &spec, None, &[], &|| false).is_ok());
    spec.feature.shape = HoleShape::Counterbore {
        diameter: 18.0,
        depth: 25.0,
    };
    let e = hole_on_copy(&s.document, &spec, None, &[], &|| false).unwrap_err();
    assert!(
        e.message.ends_with(&tr!("hole-error-counterbore-depth")),
        "{e:?}"
    );
    assert_eq!(s.document.features().len(), n);
}

/// Jede Meldung zu einem Maß nennt das Feld, in dem es steht.
#[test]
fn errors_name_their_field() {
    let mut s = AppState::new();
    let q = quader(&mut s);
    let grund = bohrung(&s, q).feature;
    let gewinde = |length, offset| HoleTap::Tapped {
        thread: ThreadSpec::from_library(
            &ThreadLibrary::default(),
            ThreadStandard::IsoMetric,
            "M10x1.5",
            "6H",
            true,
            true,
        )
        .unwrap(),
        range: Some(ThreadRange { length, offset }),
        modeled: false,
    };
    let faelle: Vec<(FieldKey, HoleFeature)> = vec![
        (
            FieldKey::Durchmesser,
            HoleFeature {
                diameter: 0.0,
                ..grund.clone()
            },
        ),
        (
            FieldKey::Tiefe,
            HoleFeature {
                extent: HoleExtent::Distance(-1.0),
                ..grund.clone()
            },
        ),
        (
            FieldKey::Tiefe,
            HoleFeature {
                shape: HoleShape::Counterbore {
                    diameter: 18.0,
                    depth: 20.0,
                },
                ..grund.clone()
            },
        ),
        (
            FieldKey::SenkDurchmesser,
            HoleFeature {
                shape: HoleShape::Countersink {
                    diameter: 9.0,
                    angle: 90.0,
                },
                ..grund.clone()
            },
        ),
        (
            FieldKey::SenkWinkel,
            HoleFeature {
                shape: HoleShape::Countersink {
                    diameter: 20.0,
                    angle: 180.0,
                },
                ..grund.clone()
            },
        ),
        (
            FieldKey::SpitzenWinkel,
            HoleFeature {
                tip_angle: Some(200.0),
                ..grund.clone()
            },
        ),
        (
            FieldKey::GewindeLaenge,
            HoleFeature {
                tap: gewinde(21.0, 0.0),
                ..grund.clone()
            },
        ),
        (
            FieldKey::GewindeVersatz,
            HoleFeature {
                tap: gewinde(10.0, -1.0),
                ..grund.clone()
            },
        ),
    ];
    for (key, feature) in faelle {
        let spec = HoleSpec {
            feature,
            formulas: Formulas::new(),
        };
        let e = hole_on_copy(&s.document, &spec, None, &[], &|| false).unwrap_err();
        let label = field_label(&spec.kind(), key);
        let intro = tr!("feature-err-invalid-input", detail = "");
        let detail = e.message.strip_prefix(&intro).expect("ohne Einleitung");
        assert_eq!(
            named_error(&spec.feature, &e),
            tr!("field-error", label = label, error = detail),
            "{key:?}"
        );
    }
    // Ein Ziel, das nicht unter dem ganzen Loch liegt, gehört zum Feld „Ziel“.
    let target = |text: &String| HoleError {
        message: text.clone(),
        fault: Some((HoleFault::Target, text.clone())),
    };
    let partial = tr!("hole-error-target-partial");
    assert_eq!(
        named_error(&grund, &target(&partial)),
        tr!(
            "field-error",
            label = tr!("revolve-target"),
            error = partial
        )
    );
    // Eine ovale Zielfläche (aus „Nicht einheitlich“) ebenso; ihre Meldung nennt die Fläche.
    let side = FaceRef {
        origin: 1,
        role: "Mantel".into(),
        ..FaceRef::from_face(
            s.document
                .body(BodyRef {
                    feature: q,
                    index: 0,
                })
                .unwrap(),
            s.document
                .body(BodyRef {
                    feature: q,
                    index: 0,
                })
                .unwrap()
                .faces
                .iter()
                .next()
                .unwrap()
                .0,
            &Tolerance::default(),
        )
        .unwrap()
    };
    let oval = tr!("hole-error-target-elliptic", face = role_label(&side.role));
    let to_side = HoleFeature {
        extent: HoleExtent::To {
            target: HoleTarget::Base(PlaneBase::Face(side)),
        },
        ..grund.clone()
    };
    assert_eq!(
        named_error(&to_side, &target(&oval)),
        tr!("field-error", label = tr!("revolve-target"), error = oval)
    );
    // Ohne Feld bleibt die Meldung, wie sie ist.
    let other = HoleError {
        message: "Irgendwas".into(),
        fault: None,
    };
    assert_eq!(named_error(&grund, &other), "Irgendwas");
}

#[test]
fn thread_lists_hold_only_entries_with_dimensions() {
    use ThreadStandard::*;
    let lib = ThreadLibrary::default();
    for s in [IsoMetric, Unified, PipeParallel, Npt, RcTaper] {
        assert!(!thread_sizes(&lib, s, true).is_empty(), "{s:?}");
        for size in thread_sizes(&lib, s, true) {
            let list = thread_designations(&lib, s, &size, true);
            assert!(!list.is_empty(), "{s:?} {size}");
            for d in list {
                assert_eq!(size_of(&lib, s, &d).map(|z| z.0), Some(size.clone()), "{d}");
                if matches!(s, Npt | RcTaper) {
                    assert!(thread_library::taper_dims(s, &d).is_some());
                    continue;
                }
                let classes = thread_classes(&lib, s, &d, true);
                assert!(!classes.is_empty(), "{d}");
                for c in &classes {
                    assert!(
                        thread_library::dims(s, &d, c, true).is_some(),
                        "{d} {c:?} hat keine Maße"
                    );
                }
                assert!(classes.contains(&default_class(&lib, s, &d, true).unwrap()));
            }
        }
    }
    assert_eq!(
        default_class(&lib, IsoMetric, "M10x1.5", true).as_deref(),
        Some("6H")
    );
    assert_eq!(
        default_class(&lib, Unified, "1/4-20 UNC", true).as_deref(),
        Some("2B")
    );
    assert_eq!(
        thread_classes(&lib, Unified, "1/4-20 UNC", true),
        ["1B", "2B", "3B"]
    );
    // UNEF kennt 1B nicht, G hat innen nur die Klasse ohne Namen.
    let unef = thread_designations(&lib, Unified, "1/4", true)
        .pop()
        .unwrap();
    assert_eq!(
        thread_classes(&lib, Unified, &unef, true),
        ["2B", "3B"],
        "{unef}"
    );
    let g = &thread_designations(
        &lib,
        PipeParallel,
        &thread_sizes(&lib, PipeParallel, true)[0],
        true,
    )[0];
    assert_eq!(thread_classes(&lib, PipeParallel, g, true), [""]);
    assert_eq!(default_class(&lib, IsoMetric, "M7,3 von Hand", true), None);
}

/// Vorschlag wie Fusion: In der Bohrung zählt der Kerndurchmesser, sonst (etwa beim Wechsel der
/// Norm) der Nenndurchmesser.
#[test]
fn size_proposal_uses_the_core_or_the_nominal_diameter() {
    let some = |size: &str, d: &str| Some((size.to_string(), d.to_string()));
    let lib = ThreadLibrary::default();
    let iso = |d| propose(&lib, ThreadStandard::IsoMetric, d, true);
    assert_eq!(iso(8.5), some("M8", "M8x1.25"));
    for d in [9.9, 10.0, 10.3] {
        assert_eq!(iso(d), some("M10", "M10x1.5"));
    }
    let hole = |d| propose_for_hole(&lib, ThreadStandard::IsoMetric, d);
    assert_eq!(hole(8.5), some("M10", "M10x1.5"));
    assert_eq!(hole(10.0), some("M12", "M12x1.75"));
    assert_eq!(hole(20.0), some("M22", "M22x2.5"));
    assert_eq!(hole(f64::NAN), None);
    let taper = |s, d| (propose(&lib, s, d, true), propose_for_hole(&lib, s, d));
    // Kegelige Gewinde: Der Vorschlag nach dem Nennmaß und der nach dem Kernlochdurchmesser.
    let pair = |a: (&str, &str), b: (&str, &str)| {
        let some = |(size, name): (&str, &str)| Some((size.to_string(), name.to_string()));
        (some(a), some(b))
    };
    assert_eq!(
        taper(ThreadStandard::Npt, 10.0),
        pair(("1/8", "1/8 - 27 NPT"), ("1/4", "1/4 - 18 NPT"))
    );
    assert_eq!(
        taper(ThreadStandard::Npt, 21.0),
        pair(("1/2", "1/2 - 14 NPT"), ("3/4", "3/4 - 14 NPT"))
    );
    assert_eq!(
        taper(ThreadStandard::RcTaper, 10.0),
        pair(("1/8", "Rc 1/8"), ("1/4", "Rc 1/4"))
    );
    assert_eq!(
        taper(ThreadStandard::RcTaper, 13.0),
        pair(("1/4", "Rc 1/4"), ("3/8", "Rc 3/8"))
    );
}

/// Bei eigenen Gewinden folgen Klassen und Vorgabe dem Eintrag, auch wenn eine wie in der Norm
/// heißt.
#[test]
fn custom_classes_follow_their_entry() {
    let entry = |designation: &str, names: [&str; 2]| CustomThread {
        size: designation.into(),
        designation: designation.into(),
        nominal: 20.0,
        pitch: 2.0,
        external: Vec::new(),
        internal: names
            .map(|name| CustomClass {
                name: name.into(),
                major: 20.1,
                pitch_diameter: 18.8,
                minor: 17.6,
            })
            .to_vec(),
    };
    let (lib, faults) = ThreadLibrary::new(vec![
        entry("Test 1", ["fein", "grob"]),
        entry("Test 2", ["grob", "fein"]),
        entry("Test 3", ["grob", "6H"]),
    ]);
    assert_eq!(faults, []);
    for (d, want) in [
        ("Test 1", ["fein", "grob"]),
        ("Test 2", ["grob", "fein"]),
        ("Test 3", ["grob", "6H"]),
    ] {
        assert_eq!(thread_classes(&lib, ThreadStandard::Custom, d, true), want);
        let first = default_class(&lib, ThreadStandard::Custom, d, true);
        assert_eq!(first.as_deref(), Some(want[0]));
    }
}

/// Das Feld steht auch vor einer Meldung, die in einer anderen Sprache gerechnet ist (Sprachwechsel
/// während der Rechnung im Hintergrund).
#[test]
fn the_field_is_named_whatever_language_the_message_is_in() {
    let mut s = AppState::new();
    let q = quader(&mut s);
    let mut spec = bohrung(&s, q);
    spec.feature.shape = HoleShape::Counterbore {
        diameter: 18.0,
        depth: 25.0,
    };
    let english = planora_i18n::english();
    let (e, detail) = planora_i18n::with_lang(&english, || {
        let e = hole_on_copy(&s.document, &spec, None, &[], &|| false).unwrap_err();
        (e, tr!("hole-error-counterbore-depth"))
    });
    assert_ne!(detail, tr!("hole-error-counterbore-depth"));
    let label = field_label(&spec.kind(), FieldKey::Tiefe);
    assert_eq!(
        named_error(&spec.feature, &e),
        tr!("field-error", label = label, error = detail)
    );
}
