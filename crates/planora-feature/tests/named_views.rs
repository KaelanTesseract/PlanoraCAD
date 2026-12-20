//! TP 8 E2 Task 16: Benannte Ansichten, Home-Ansicht und Rahmen „Vorne“ im Dokument (Spec §5.5).
//! Sie gehören zu Datei und Rückgängig, zählen aber nicht zum Modell (keine Neuberechnung).

use planora_feature::*;
use planora_math::{DQuat, DVec3, Frame};

fn cam(distance: f64) -> ViewCam {
    ViewCam {
        target: DVec3::new(1.0, 2.0, 3.0),
        distance,
        rotation: DQuat::from_rotation_z(0.5),
        mode: CameraMode::Orthographic,
    }
}

fn names(d: &Document) -> Vec<String> {
    d.named_views()
        .user
        .iter()
        .map(|v| v.name.clone())
        .collect()
}

#[test]
fn create_uses_smallest_free_number() {
    let mut d = Document::new();
    let stem = "Benannte Ansicht";
    assert_eq!(d.named_views().next_default_name(stem), "Benannte Ansicht1");
    let a = d.create_named_view("Benannte Ansicht1", cam(10.0)).unwrap();
    let n = d.named_views().next_default_name(stem);
    assert_eq!(n, "Benannte Ansicht2");
    d.create_named_view(&n, cam(11.0)).unwrap();
    // Eine Lücke wird zuerst gefüllt.
    assert!(d.remove_named_view(a));
    assert_eq!(d.named_views().next_default_name(stem), "Benannte Ansicht1");
    // Die Kennung der gelöschten Ansicht wird nicht wiederverwendet.
    let c = d.create_named_view("Benannte Ansicht1", cam(12.0)).unwrap();
    assert!(c.0 > a.0);
    assert_eq!(names(&d), ["Benannte Ansicht2", "Benannte Ansicht1"]);
}

#[test]
fn rename_rejects_empty_duplicate_and_long() {
    let mut d = Document::new();
    let a = d.create_named_view("Eins", cam(1.0)).unwrap();
    d.create_named_view("Zwei", cam(2.0)).unwrap();
    let edits = d.edit_count();
    for bad in [
        "".to_string(),
        "   ".to_string(),
        " zwei ".to_string(),
        "ZWEI".to_string(),
        "x".repeat(MAX_NAMED_VIEW_NAME_CHARS + 1),
    ] {
        assert!(d.rename_named_view(a, &bad).is_err(), "{bad:?}");
        assert_eq!(names(&d), ["Eins", "Zwei"]);
    }
    // Auch beim Anlegen.
    assert!(d.create_named_view("zwei", cam(3.0)).is_err());
    assert!(d.create_named_view(" ", cam(3.0)).is_err());
    assert_eq!(d.edit_count(), edits);
    // Unbekannte Ansicht.
    assert!(d.rename_named_view(NamedViewId(99), "Drei").is_err());
    // Gültig: getrimmt, ändert den Zähler.
    assert!(d.rename_named_view(a, "  Drei ").unwrap());
    assert_eq!(names(&d), ["Drei", "Zwei"]);
    assert!(d.edit_count() > edits);
}

#[test]
fn unchanged_rename_is_no_change() {
    let mut d = Document::new();
    let a = d.create_named_view("Eins", cam(1.0)).unwrap();
    let edits = d.edit_count();
    // Gleicher Name, auch mit Leerzeichen am Rand: keine Änderung. (Nur die Schreibweise zu
    // ändern, etwa „EINS“, ist dagegen eine echte Änderung.)
    assert!(!d.rename_named_view(a, "Eins").unwrap());
    assert!(!d.rename_named_view(a, " Eins ").unwrap());
    assert_eq!(d.edit_count(), edits);
    // Home und Rahmen zählen nur bei echter Änderung.
    let home = HomeView {
        cam: cam(5.0),
        fit: true,
    };
    assert!(d.set_home_view(Some(home)).unwrap());
    let e1 = d.edit_count();
    assert!(e1 > edits);
    assert!(!d.set_home_view(Some(home)).unwrap());
    assert_eq!(d.edit_count(), e1);
    assert!(d.set_home_view(None).unwrap());
    assert!(!d.set_home_view(None).unwrap());
    let frame = Frame {
        origin: DVec3::ZERO,
        x: DVec3::Y,
        y: DVec3::Z,
        z: DVec3::X,
    };
    let e2 = d.edit_count();
    assert!(d.set_front_frame(Some(frame)).unwrap());
    assert!(!d.set_front_frame(Some(frame)).unwrap());
    assert!(d.edit_count() > e2);
    // Entfernen einer unbekannten Ansicht zählt nicht.
    let e3 = d.edit_count();
    assert!(!d.remove_named_view(NamedViewId(99)));
    assert_eq!(d.edit_count(), e3);
}

#[test]
fn check_rejects_broken_ids() {
    let mut v = NamedViews::default();
    assert!(v.check().is_ok());
    v.create("A", cam(1.0)).unwrap();
    v.create("B", cam(1.0)).unwrap();
    assert!(v.check().is_ok());
    // Doppelte Kennung.
    let mut w = v.clone();
    w.user[1].id = w.user[0].id;
    assert!(w.check().is_err());
    // Kennung 0.
    let mut w = v.clone();
    w.user[0].id = NamedViewId(0);
    assert!(w.check().is_err());
    // Zähler nicht größer als die größte Kennung.
    let mut w = v.clone();
    w.next_id = w.user[1].id.0;
    assert!(w.check().is_err());
    // Doppelter Name (Groß/klein egal) und leerer Name.
    let mut w = v.clone();
    w.user[1].name = "a".into();
    assert!(w.check().is_err());
    let mut w = v.clone();
    w.user[1].name = " ".into();
    assert!(w.check().is_err());
}

#[test]
fn is_default_ignores_the_counter() {
    let mut v = NamedViews::default();
    assert!(v.is_default());
    let id = v.create("A", cam(1.0)).unwrap();
    assert!(!v.is_default());
    assert!(v.remove(id));
    assert!(v.next_id > 1);
    assert!(v.is_default());
    v.front_frame = Some(Frame::WORLD);
    assert!(!v.is_default());
}

#[test]
fn snapshot_roundtrip_restores_views() {
    let mut d = Document::new();
    let before = d.snapshot();
    let edits = d.edit_count();
    let a = d.create_named_view("Eins", cam(10.0)).unwrap();
    d.set_home_view(Some(HomeView {
        cam: cam(7.0),
        fit: false,
    }))
    .unwrap();
    d.set_front_frame(Some(Frame::WORLD)).unwrap();
    assert!(d.edit_count() > edits);
    let after = d.snapshot();
    assert!(!before.same_content(&after));
    assert_eq!(after.views.user.len(), 1);
    // Zurück: die Ansichten sind weg, das Modell wird nicht neu gerechnet.
    assert_eq!(d.restore(before.clone()).unwrap(), RestoreKind::Annotations);
    assert!(d.named_views().is_default());
    assert!(d.named_views().get(a).is_none());
    // Wieder vor.
    assert_eq!(d.restore(after.clone()).unwrap(), RestoreKind::Annotations);
    assert_eq!(d.named_views(), &after.views);
    assert_eq!(d.named_views().get(a).unwrap().name, "Eins");
    // Aus einem Stand bauen.
    let built = Document::from_snapshot(after.clone(), 0.01).unwrap();
    assert_eq!(built.named_views(), &after.views);
    // Ein beschädigter Stand wird abgelehnt.
    let mut bad = after;
    bad.views.user[0].id = NamedViewId(0);
    assert!(Document::from_snapshot(bad.clone(), 0.01).is_err());
    assert!(d.restore(bad).is_err());
}

#[test]
fn invalid_camera_is_refused_and_changes_nothing() {
    let mut d = Document::new();
    let ok = cam(5.0);
    let bads = [
        ViewCam {
            target: DVec3::new(f64::NAN, 0.0, 0.0),
            ..ok
        },
        ViewCam {
            target: DVec3::new(0.0, 1e12, 0.0),
            ..ok
        },
        ViewCam {
            distance: 0.0,
            ..ok
        },
        ViewCam {
            distance: -1.0,
            ..ok
        },
        ViewCam {
            distance: f64::INFINITY,
            ..ok
        },
        ViewCam {
            rotation: DQuat::from_xyzw(0.0, 0.0, 0.0, 2.0),
            ..ok
        },
        ViewCam {
            rotation: DQuat::from_xyzw(f64::NAN, 0.0, 0.0, 1.0),
            ..ok
        },
    ];
    let edits = d.edit_count();
    let snap = d.snapshot();
    for b in bads {
        assert!(b.check().is_err());
        assert!(d.create_named_view("X", b).is_err());
        assert!(
            d.set_home_view(Some(HomeView { cam: b, fit: false }))
                .is_err()
        );
        // Auch `check` eines von außen gebauten Stands lehnt sie ab.
        let mut v = NamedViews::default();
        v.create("A", ok).unwrap();
        v.user[0].cam = b;
        assert!(v.check().is_err());
        v.user[0].cam = ok;
        v.home = Some(HomeView { cam: b, fit: true });
        assert!(v.check().is_err());
    }
    assert_eq!(d.edit_count(), edits);
    assert!(d.snapshot().same_content(&snap));
    assert!(d.named_views().is_default());
    assert_eq!(d.named_views().next_id, 0);
}

#[test]
fn front_frame_must_be_orthonormal() {
    let mut d = Document::new();
    let mut f = Frame::WORLD;
    f.x = DVec3::new(2.0, 0.0, 0.0);
    assert!(d.set_front_frame(Some(f)).is_err());
    // Linkshändig.
    let mut f = Frame::WORLD;
    f.z = -DVec3::Z;
    assert!(d.set_front_frame(Some(f)).is_err());
    let mut f = Frame::WORLD;
    f.origin = DVec3::new(f64::NAN, 0.0, 0.0);
    assert!(d.set_front_frame(Some(f)).is_err());
    assert!(d.named_views().is_default());
    // Ein von außen gesetzter schiefer Rahmen fällt in `check`.
    let v = NamedViews {
        front_frame: Some(Frame {
            x: DVec3::new(1.0, 1.0, 0.0),
            ..Frame::WORLD
        }),
        ..Default::default()
    };
    assert!(v.check().is_err());
}
