//! Anzeige der Schritte „Fläche versetzen“ und „Fläche ersetzen“ (TP 13 Etappe 2):
//! Eigenschaften, Symbol, Rückgängig-Text.

use planora_app::state::AppState;
use planora_app::{icons, properties, undo_labels};
use planora_feature::planes::PlaneBase;
use planora_feature::{
    FacePick, FaceRef, FeatureKind, OffsetFacesSpec, ReplaceFacesSpec, ReplaceWith, StandardPlane,
};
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
