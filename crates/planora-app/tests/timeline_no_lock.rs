//! Zeitleiste wie Fusion: Es gibt keine Sperre „zurückgesetzt“. Wer hinter dem Marker etwas
//! aufbaut, bekommt den neuen Schritt an der Markerstelle; Menüs, Befehlsfeld und Baum kennen
//! keinen gesperrten Zustand.

use planora_app::app::{self, CreateKind};
use planora_app::history_bar;
use planora_app::state::*;
use planora_app::workspace::Workspace;
use planora_feature::{BlendArt, FeatureId, SketchPlane, StandardPlane};
use planora_kernel::boolean::BoolOp;
use planora_math::{DVec2, DVec3};
use planora_project::config::Config;

fn body_of(s: &AppState, feature: FeatureId) -> usize {
    s.bodies
        .iter()
        .position(|b| b.source.feature == feature)
        .expect("Körper sichtbar")
}

/// Geschlossene Rechteckskizze auf XY.
fn rect_sketch(s: &mut AppState) -> FeatureId {
    let sk = s
        .add_sketch(SketchPlane::Standard(StandardPlane::XY))
        .unwrap();
    s.open_sketch(sk).unwrap();
    s.session_sketch_mut()
        .unwrap()
        .1
        .add_rectangle(DVec2::ZERO, DVec2::new(5.0, 10.0))
        .unwrap();
    s.close_sketch();
    sk
}

#[test]
fn aufbauen_hinter_dem_marker_ist_erlaubt() {
    // Quader, Extrusion; der Marker steht direkt hinter dem Quader.
    let mut s = AppState::new();
    let b = s.create_box(DVec3::splat(10.0)).unwrap();
    let sk = rect_sketch(&mut s);
    s.extrude_sketch(sk, 0, 2.0).unwrap();
    history_bar::marker_here(&mut s, b).unwrap();
    assert_eq!(history_bar::marker_position(&s), 1);
    let count = s.document.features().len();

    // Verrunden auf den Quader: kein Sperrtext, der Schritt kommt hinter den Quader.
    let i = body_of(&s, b);
    let edge = s.bodies[i].solid.edges.iter().next().unwrap().0;
    let fillet = s
        .add_blend(i, &[edge], BlendArt::Rundung { radius: 1.0 }, false)
        .expect("kein Sperrtext hinter dem Marker");
    assert!(s.message.is_none(), "{:?}", s.message);
    assert_eq!(s.document.features().len(), count + 1);
    assert_eq!(s.document.features()[1].id, fillet);
    assert_eq!(history_bar::marker_position(&s), 2);
}

#[test]
fn keine_sperre_in_menue_befehlsfeld_und_baum() {
    // Der Marker steht vor dem Verschieben des Quaders.
    let mut ws = Workspace::new(None, Config::default());
    let s = &mut ws.active_tab_mut().state;
    let b = s.create_box(DVec3::splat(10.0)).unwrap();
    s.move_body(0, DVec3::X).unwrap();
    let m = s.document.features().last().unwrap().id;
    let at = s.document.index_of(m).unwrap();
    s.document.set_marker(at).unwrap();
    s.refresh();
    let sk = rect_sketch(s);
    let i = body_of(s, b);
    let other = s.create_box(DVec3::splat(4.0)).unwrap();
    let j = body_of(s, other);

    // Menü und Befehlsfeld: „Skizze extrudieren“ geht, Verrunden, Boolesche Operationen auch.
    s.selected_feature = Some(sk);
    s.selected_body = Some(i);
    assert_eq!(s.boolean_blocked(), None);
    assert_eq!(s.blend_blocked(), None);
    assert_eq!(app::create_blocked(&ws, CreateKind::Extrusion), None);
    assert_eq!(app::create_blocked(&ws, CreateKind::Revolution), None);
    let s = &mut ws.active_tab_mut().state;

    // Alle Aktionen am „zurückgesetzten“ Körper laufen ohne Meldung.
    s.move_body(i, DVec3::Y).expect("Verschieben");
    // Der neue Schritt steht an der Markerstelle, nicht am Ende.
    let moved = s.document.features()[s.document.marker() - 1].id;
    let i = body_of(s, moved);
    s.add_boolean(i, j, BoolOp::Union).expect("Vereinigen");
    assert!(s.message.is_none(), "{:?}", s.message);
    let r = s.extrude_sketch(sk, 0, 3.0);
    assert!(r.is_ok(), "{r:?}");
    assert!(s.message.is_none(), "{:?}", s.message);
}

#[test]
fn skizze_auf_ebene_und_flaeche_ohne_sperre() {
    let mut s = AppState::new();
    let b = s.create_box(DVec3::splat(10.0)).unwrap();
    s.move_body(0, DVec3::X).unwrap();
    let m = s.document.features().last().unwrap().id;
    let at = s.document.index_of(m).unwrap();
    s.document.set_marker(at).unwrap();
    s.refresh();
    let i = body_of(&s, b);
    let face = s.bodies[i]
        .solid
        .faces
        .iter()
        .find(|(id, _)| planora_sketch::plane_of_face(&s.bodies[i].solid, *id).is_some())
        .map(|(id, _)| id)
        .unwrap();
    s.set_selection(Some(planora_render::Pick::Face(planora_render::FaceRef {
        body: i,
        face,
    })));
    assert_eq!(s.sketch_on_face_blocked(), None);
    s.new_sketch_on_face(i, face).expect("Skizze auf Fläche");
    assert!(s.message.is_none(), "{:?}", s.message);
}

/// Gesamtprüfung C1: Scheitert ein Einfügen hinter dem Marker (Verrunden mit zu großem Radius vor
/// einer Vereinigung), bleibt alles wie vorher: Vereinigung und Folgendes mit ihren Bezügen,
/// Reihenfolge, Marker, und es entsteht kein Rückgängig-Schritt.
#[test]
fn gescheitertes_einfuegen_vor_vereinigung_laesst_alles_stehen() {
    use planora_feature::{BodyRef, FeatureKind};
    let mut ws = Workspace::new(None, Config::default());
    let (x, y, c, d) = {
        let s = &mut ws.active_tab_mut().state;
        let size = DVec3::splat(10.0);
        let x = s
            .document
            .add_feature(
                "Quader X",
                FeatureKind::Box {
                    size,
                    origin: DVec3::ZERO,
                },
            )
            .unwrap();
        let y = s
            .document
            .add_feature(
                "Quader Y",
                FeatureKind::Box {
                    size,
                    origin: DVec3::new(5.0, 0.0, 0.0),
                },
            )
            .unwrap();
        s.refresh();
        let c = s
            .add_boolean(body_of(s, x), body_of(s, y), BoolOp::Union)
            .unwrap();
        s.move_body(body_of(s, c), DVec3::Z).unwrap();
        let d = s.document.features().last().unwrap().id;
        (x, y, c, d)
    };
    ws.observe_history(false);
    history_bar::marker_here(&mut ws.active_tab_mut().state, y).unwrap();
    ws.observe_history(false);
    let before = ws.active_tab().state.document.snapshot();
    let steps = ws.active_tab().history().undo_len();

    let s = &mut ws.active_tab_mut().state;
    assert_eq!(history_bar::marker_position(s), 2);
    let i = body_of(s, x);
    let edge = s.bodies[i].solid.edges.iter().next().unwrap().0;
    let r = s.add_blend(i, &[edge], BlendArt::Rundung { radius: 50.0 }, false);
    assert!(r.is_err(), "{r:?}");
    assert!(s.message.is_some());
    ws.observe_history(false);

    let s = &ws.active_tab().state;
    let after = s.document.snapshot();
    assert_eq!(after.features, before.features, "Reihenfolge und Bezüge");
    assert_eq!(s.document.marker(), 2);
    let FeatureKind::Boolean { target, .. } = &s.document.feature(c).unwrap().kind else {
        panic!("Vereinigung fehlt");
    };
    assert_eq!(
        *target,
        BodyRef {
            feature: x,
            index: 0
        }
    );
    assert!(
        s.document.feature(d).is_some(),
        "Verschieben dahinter fehlt"
    );
    assert_eq!(
        ws.active_tab().history().undo_len(),
        steps,
        "kein Rückgängig-Schritt"
    );
}
