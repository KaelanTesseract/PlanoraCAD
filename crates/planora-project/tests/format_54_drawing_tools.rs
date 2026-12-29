//! Format 54 (O-A9): Mittelpunktmarken und projizierte
//! Isometrien einer Zeichnung. Nur ein Dokument mit so etwas wird als
//! Format 54 geschrieben; dieselbe Zeichnung ohne bleibt Byte für Byte wie bisher.

use planora_drawing::dimension::{GeoRef, GeoRefData, TagData};
use planora_drawing::{DrawingId, Paper, Placement, Projection, Scale, Sheet, ViewId, ViewKind};
use planora_feature::{Document, FeatureKind, Snapshot};
use planora_math::DVec3;
use planora_project::{decode_version, encode_version, required_format};

const ONE: Scale = Scale { num: 1, den: 1 };

fn with_drawing() -> (Document, DrawingId, ViewId) {
    let mut d = Document::new();
    let kind = FeatureKind::Cylinder {
        radius: 5.0,
        height: 9.0,
        origin: DVec3::ZERO,
    };
    d.add_feature("Zylinder", kind).unwrap();
    let sheet = Sheet {
        paper: Paper::A4,
        landscape: true,
    };
    let dr = d.add_drawing("Z", sheet, Projection::First).unwrap();
    let place = Placement::Free { x: 80.0, y: 90.0 };
    let v = d.add_view(dr, ViewKind::Top, ONE, place, None).unwrap();
    (d, dr, v)
}

fn face(role: &str) -> GeoRef {
    GeoRef::Face(GeoRefData::Face(TagData {
        origin: 1,
        role: role.into(),
        hint: DVec3::new(5.0, 0.0, 1.0),
    }))
}

fn text(s: &Snapshot) -> String {
    encode_version(s).unwrap()
}

#[test]
fn center_marks_survive_and_need_format_54() {
    let (mut d, dr, v) = with_drawing();
    let plain = text(&d.snapshot());
    let old = required_format(&d.snapshot());
    assert!(old < 54, "{old}");
    d.update_drawing(dr, |x| {
        let a = x.add_center_mark(v, face("Mantel"));
        x.add_center_mark(v, face("Boden"));
        x.remove_center_mark(a);
        x.center_marks[0].over = [3.0, -1.5, 8.0, 0.0];
    })
    .unwrap();
    let snap = d.snapshot();
    assert_eq!(required_format(&snap), 54);
    let written = text(&snap);
    let back = decode_version(&written, "neu").unwrap();
    assert_eq!(back.drawings, snap.drawings);
    assert_eq!(text(&back), written);

    // Eine niedrigere Nummer mit Marken ist beschädigt.
    let mut file: serde_json::Value = serde_json::from_str(&written).unwrap();
    file["format"] = 53.into();
    assert!(decode_version(&file.to_string(), "alt").is_err());

    // Ohne Marken steht wieder genau die alte Datei da.
    let id = d.drawing(dr).unwrap().center_marks[0].id;
    d.update_drawing(dr, |x| {
        x.remove_center_mark(id);
    })
    .unwrap();
    assert_eq!(text(&d.snapshot()), plain);
}

#[test]
fn a_center_mark_of_a_missing_view_is_refused() {
    let (mut d, dr, v) = with_drawing();
    d.update_drawing(dr, |x| {
        x.add_center_mark(v, face("Mantel"));
    })
    .unwrap();
    let mut file: serde_json::Value = serde_json::from_str(&text(&d.snapshot())).unwrap();
    file["zeichnungen"][0]["mittelpunktmarken"][0]["ansicht"] = 7.into();
    assert!(decode_version(&file.to_string(), "falsch").is_err());
}

#[test]
fn projected_isometric_views_survive_and_need_format_54() {
    let (mut d, dr, _) = with_drawing();
    let front = d
        .add_view(
            dr,
            ViewKind::Front,
            ONE,
            Placement::Free { x: 150.0, y: 90.0 },
            None,
        )
        .unwrap();
    let old = required_format(&d.snapshot());
    assert!(old < 54, "{old}");
    // Eine gerade projizierte Ansicht gab es schon: keine neue Nummer.
    let side = Placement::Aligned { distance: 50.0 };
    d.add_view(dr, ViewKind::Left, ONE, side, Some(front))
        .unwrap();
    assert_eq!(required_format(&d.snapshot()), old);

    // Alle acht Ecken, auch die alte Isometrie, jetzt mit Ausgangsansicht.
    for i in 0..8 {
        let s = |bit: i32| if i & bit == 0 { -1.0 } else { 1.0 };
        let kind = ViewKind::corner(DVec3::new(s(1), s(2), s(4)));
        let at = Placement::Free { x: 200.0, y: 40.0 };
        let mut one = d.clone();
        one.add_view(dr, kind, ONE, at, Some(front)).unwrap();
        let snap = one.snapshot();
        assert_eq!(required_format(&snap), 54, "{kind:?}");
        let written = text(&snap);
        let back = decode_version(&written, "neu").unwrap();
        assert_eq!(back.drawings, snap.drawings);
        assert_eq!(text(&back), written);
        let mut file: serde_json::Value = serde_json::from_str(&written).unwrap();
        file["format"] = 53.into();
        assert!(decode_version(&file.to_string(), "alt").is_err());
    }
}
