//! Anzeige der Schritte „Fläche versetzen“, „Fläche ersetzen“ (TP 13 Etappe 2) und „Gewinde“ (TP 11):
//! Eigenschaften, Symbol, Rückgängig-Text.

use planora_app::state::AppState;
use planora_app::{icons, properties, undo_labels};
use planora_feature::planes::PlaneBase;
use planora_feature::thread_library::{ThreadLibrary, ThreadStandard};
use planora_feature::{
    FacePick, FaceRef, FeatureKind, FeatureStatus, OffsetFacesSpec, ReplaceFacesSpec, ReplaceWith,
    StandardPlane, ThreadEnd, ThreadFeature, ThreadPart, ThreadSpec,
};
use planora_kernel::Surface;
use planora_math::{DVec3, Tolerance};

fn kinds(s: &mut AppState) -> (FeatureKind, FeatureKind, FeatureKind) {
    s.create_box(DVec3::splat(10.0)).unwrap();
    let body = s.bodies[0].source;
    let solid = s.document.body(body).unwrap();
    let is_top = |f: &planora_kernel::Face| f.tag.as_ref().is_some_and(|t| t.role == "Deckel");
    let (id, _) = solid.faces.iter().find(|(_, f)| is_top(f)).unwrap();
    let face = FaceRef::from_face(solid, id, &Tolerance::default()).unwrap();
    let picks = vec![FacePick {
        body,
        faces: vec![face.clone()],
    }];
    let replace = |target| {
        FeatureKind::ReplaceFaces(ReplaceFacesSpec {
            picks: picks.clone(),
            tangent_chain: false,
            target,
        })
    };
    (
        FeatureKind::OffsetFaces(OffsetFacesSpec {
            picks: picks.clone(),
            distance: 2.5,
        }),
        replace(ReplaceWith::Plane(PlaneBase::Standard(StandardPlane::XY))),
        replace(ReplaceWith::Face(face)),
    )
}

fn rows(s: &AppState, kind: &FeatureKind) -> Vec<(String, String)> {
    properties::parameter_rows(s, kind)
}

fn own(rows: &[(&str, &str)]) -> Vec<(String, String)> {
    rows.iter()
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect()
}

#[test]
fn the_properties_show_every_value() {
    let mut s = AppState::new();
    let (offset, plane, face) = kinds(&mut s);
    let body = s.bodies[0].name.clone();
    let first = [("Körper", body.as_str()), ("Flächen", "1")];
    let with = |more: &[(&str, &str)]| own(&[&first[..], more].concat());
    assert_eq!(rows(&s, &offset), with(&[("Abstand", "2,50 mm")]));
    let chain = ("Tangentenkette", "aus");
    let xy = planora_app::browser::origin_plane_name(StandardPlane::XY);
    let want = with(&[chain, ("Ziel", &xy)]);
    assert_eq!(rows(&s, &plane), want);
    let name = &s.document.features()[0].name;
    let target = format!("Fläche von {name}");
    assert_eq!(rows(&s, &face), with(&[chain, ("Ziel", &target)]));
}

#[test]
fn icons_and_undo_texts() {
    let mut s = AppState::new();
    let (offset, plane, _) = kinds(&mut s);
    use icons::FeatureIcon as I;
    for (kind, icon, text) in [
        (offset, I::OffsetFaces, "Fläche versetzen"),
        (plane, I::ReplaceFaces, "Fläche ersetzen"),
    ] {
        assert_eq!(I::of(&kind), icon);
        let before = s.document.snapshot();
        let _ = s.document.add_feature("Schritt", kind);
        let after = s.document.snapshot();
        assert_eq!(undo_labels::describe_change(&before, &after), text);
        s.document.restore(before).unwrap();
    }
}

#[test]
fn a_thread_shows_its_values() {
    let mut s = AppState::new();
    let kind = FeatureKind::Cylinder {
        radius: 5.0,
        height: 30.0,
        origin: DVec3::ZERO,
    };
    s.document.add_feature("Zylinder", kind).unwrap();
    s.refresh();
    let body = s.bodies[0].source;
    let name = s.bodies[0].name.clone();
    let solid = s.document.body(body).unwrap();
    let is_round = |f: &planora_kernel::Face| matches!(f.surface, Surface::Cylinder { .. });
    let (id, _) = solid.faces.iter().find(|(_, f)| is_round(f)).unwrap();
    let face = FaceRef::from_face(solid, id, &Tolerance::default()).unwrap();
    let thread = |part| {
        FeatureKind::Thread(Box::new(ThreadFeature {
            picks: vec![FacePick {
                body,
                faces: vec![face.clone()],
            }],
            thread: ThreadSpec::from_library(
                &ThreadLibrary::default(),
                ThreadStandard::IsoMetric,
                "M10x1.5",
                "6g",
                false,
                true,
            )
            .unwrap(),
            internal: false,
            part,
            modeled: false,
        }))
    };
    let part = ThreadPart {
        end: ThreadEnd::Low,
        length: 10.0,
        offset: 5.0,
    };
    let first = [
        ("Körper", name.as_str()),
        ("Flächen", "1"),
        ("Gewinde", "M10x1.5 6g"),
        ("Modelliert", "aus"),
    ];
    assert_eq!(rows(&s, &thread(None)), own(&first));
    let long = [("Gewindelänge", "10,00 mm"), ("Gewindeversatz", "5,00 mm")];
    assert_eq!(
        rows(&s, &thread(Some(part))),
        own(&[&first[..], &long].concat())
    );
    let before = s.document.snapshot();
    let id = s.document.add_feature("Gewinde", thread(None)).unwrap();
    assert_eq!(s.document.feature(id).unwrap().status, FeatureStatus::Ok);
    let after = s.document.snapshot();
    assert_eq!(undo_labels::describe_change(&before, &after), "Gewinde");
}

/// Ein Linksgewinde steht in den Eigenschaften; eine Klasse ohne Namen (G innen) lässt kein
/// Leerzeichen am Ende der Bezeichnung.
#[test]
fn a_left_hand_thread_and_a_nameless_class_show_cleanly() {
    use planora_app::thread_choice::{thread_designations, thread_sizes};
    let mut s = AppState::new();
    let kind = FeatureKind::Cylinder {
        radius: 5.0,
        height: 30.0,
        origin: DVec3::ZERO,
    };
    s.document.add_feature("Zylinder", kind).unwrap();
    s.refresh();
    let body = s.bodies[0].source;
    let name = s.bodies[0].name.clone();
    let solid = s.document.body(body).unwrap();
    let is_round = |f: &planora_kernel::Face| matches!(f.surface, Surface::Cylinder { .. });
    let (id, _) = solid.faces.iter().find(|(_, f)| is_round(f)).unwrap();
    let face = FaceRef::from_face(solid, id, &Tolerance::default()).unwrap();
    let lib = ThreadLibrary::default();
    let made = |standard, designation: &str, class, internal, right, modeled| {
        FeatureKind::Thread(Box::new(ThreadFeature {
            picks: vec![FacePick {
                body,
                faces: vec![face.clone()],
            }],
            thread: ThreadSpec::from_library(&lib, standard, designation, class, internal, right)
                .unwrap(),
            internal,
            part: None,
            modeled,
        }))
    };
    let thread = |standard, designation: &str, class, internal, right| {
        made(standard, designation, class, internal, right, false)
    };
    let g_size = &thread_sizes(&lib, ThreadStandard::PipeParallel, true)[0];
    let g = &thread_designations(&lib, ThreadStandard::PipeParallel, g_size, true)[0];
    let base = |last: &str| {
        own(&[
            ("Körper", name.as_str()),
            ("Flächen", "1"),
            ("Gewinde", last),
            ("Modelliert", "aus"),
        ])
    };
    let right = thread(ThreadStandard::PipeParallel, g, "", true, true);
    assert_eq!(rows(&s, &right), base(g));
    let left = thread(ThreadStandard::PipeParallel, g, "", true, false);
    let mut want = base(g);
    want.push(("Richtung".into(), "Links".into()));
    assert_eq!(rows(&s, &left), want);
    let iso = thread(ThreadStandard::IsoMetric, "M10x1.5", "6g", false, false);
    let mut want = base("M10x1.5 6g");
    want.push(("Richtung".into(), "Links".into()));
    assert_eq!(rows(&s, &iso), want);
    let iso = made(
        ThreadStandard::IsoMetric,
        "M10x1.5",
        "6g",
        false,
        true,
        true,
    );
    let mut want = base("M10x1.5 6g");
    want.last_mut().unwrap().1 = "an".into();
    assert_eq!(rows(&s, &iso), want);
}
