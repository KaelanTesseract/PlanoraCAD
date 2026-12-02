//! Modell der Zeitleiste (ohne Oberfläche): eine Leiste über alle Features, ein globaler Marker,
//! Farbe der Schritte, Sperre.

use planora_app::history_bar::{self, StepState, lock_hint, status, step_color, steps};
use planora_app::icons::FeatureIcon;
use planora_app::state::*;
use planora_app::theme;
use planora_feature::planes::{PlaneBase, PlaneDef};
use planora_feature::{
    CanvasBase, CanvasFeature, CanvasImage, ExtrudeDirection, FeatureId, FeatureKind,
    NewPluginBody, NewRecipe, PluginBodyOp, ProfileSel, SketchPlane, StandardPlane, image_hash,
};
use planora_kernel::boolean::BoolOp;
use planora_kernel::{Profile as KProfile, ProfileLoop};
use planora_math::{DVec2, DVec3, Frame};
use std::sync::Arc;

const BOX: DVec3 = DVec3::new(10.0, 20.0, 30.0);

/// Index des sichtbaren Körpers, den `feature` erzeugt.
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

/// Skizze, Extrusion, Verschieben: eine Kette aus drei Schritten. Liefert `[s, e, m]`.
fn chain_model() -> (AppState, [FeatureId; 3]) {
    let mut s = AppState::new();
    let sk = rect_sketch(&mut s);
    let e = s.extrude_sketch(sk, 0, 2.0).unwrap();
    s.move_body(body_of(&s, e), DVec3::X).unwrap();
    let m = s.document.features().last().unwrap().id;
    assert!(matches!(
        s.document.feature(m).unwrap().kind,
        FeatureKind::Move { .. }
    ));
    assert_eq!(s.document.body_tips(), vec![m]);
    (s, [sk, e, m])
}

fn ids(s: &AppState) -> Vec<FeatureId> {
    steps(s).iter().map(|v| v.id).collect()
}

/// Quadratisches Profil 10 × 10 für Plug-in-Körper.
fn profil() -> KProfile {
    KProfile {
        outer: ProfileLoop::polygon(&[
            DVec2::new(0.0, 0.0),
            DVec2::new(10.0, 0.0),
            DVec2::new(10.0, 10.0),
            DVec2::new(0.0, 10.0),
        ])
        .unwrap(),
        holes: Vec::new(),
    }
}

/// Fügt dem Dokument einen Plug-in-Körper (Name `name`) mit Rezept `recipe` hinzu.
fn plugin_koerper(s: &mut AppState, name: &str, recipe: NewRecipe) -> FeatureId {
    let id = s.document.next_id();
    s.document
        .apply_plugin_bodies(
            "planora.test",
            "Test",
            vec![PluginBodyOp::Insert {
                id: FeatureId(id),
                name: name.into(),
                body: NewPluginBody {
                    recipe,
                    color: None,
                    folder: None,
                    note: None,
                    params: b"x".to_vec().into(),
                    probe: None,
                },
            }],
        )
        .unwrap();
    s.refresh();
    FeatureId(id)
}

fn extrusion() -> NewRecipe {
    NewRecipe::Extrude {
        frame: Frame::WORLD,
        profile: profil(),
        depth: 4.0,
        direction: ExtrudeDirection::OneSide,
    }
}

fn netz() -> NewRecipe {
    NewRecipe::Mesh {
        mesh: Arc::new(planora_exchange::ExchangeMesh {
            positions: vec![
                [0.0, 0.0, 0.0],
                [10.0, 0.0, 0.0],
                [0.0, 10.0, 0.0],
                [0.0, 0.0, 10.0],
            ],
            indices: vec![0, 2, 1, 0, 1, 3, 0, 3, 2, 1, 2, 3],
        }),
        rotation: planora_math::DQuat::IDENTITY,
        offset: DVec3::ZERO,
    }
}

#[test]
fn steps_listet_alle_features_in_listenordnung_mit_zustaenden() {
    let (mut s, [sk, e, m]) = chain_model();
    let other = s.create_box(BOX).unwrap();
    let list = steps(&s);
    assert_eq!(
        ids(&s),
        vec![sk, e, m, other],
        "alle Features, nicht nur eine Kette"
    );
    for v in &list {
        let f = s.document.feature(v.id).unwrap();
        assert_eq!(v.name, f.name);
        assert_eq!(v.icon, FeatureIcon::of(&f.kind));
        assert_eq!(v.state, StepState::Active);
    }
    assert_eq!(list[0].icon, FeatureIcon::Sketch);
    // Hinter dem Marker abgeblendet.
    history_bar::move_marker(&mut s, 2).unwrap();
    let states: Vec<StepState> = steps(&s).into_iter().map(|v| v.state).collect();
    assert_eq!(
        states,
        vec![
            StepState::Active,
            StepState::Active,
            StepState::Inactive,
            StepState::Inactive
        ]
    );
    // Fehler eines Schritts aus seinem Status.
    let (mut s, [_, e, _]) = chain_model();
    s.document
        .update(e, |k| {
            if let FeatureKind::Extrude { profiles, .. } = k {
                *profiles = ProfileSel::Index(7);
            }
        })
        .unwrap();
    s.refresh();
    let v = &steps(&s)[1];
    assert!(
        matches!(&v.state, StepState::Error(t) if !t.is_empty()),
        "{:?}",
        v.state
    );
}

#[test]
fn leeres_dokument_hat_keine_schritte_und_steht_vor_schritt_1() {
    let s = AppState::new();
    assert!(steps(&s).is_empty());
    assert_eq!(history_bar::marker_position(&s), 0);
    assert_eq!(status(&s), "Vor Schritt 1");
}

#[test]
fn zwei_plugin_koerper_ohne_eltern_schritt_2_von_2() {
    let mut s = AppState::new();
    plugin_koerper(&mut s, "A", extrusion());
    plugin_koerper(&mut s, "B", extrusion());
    assert_eq!(steps(&s).len(), 2);
    assert_eq!(status(&s), "Schritt 2 von 2");
    assert!(steps(&s).iter().all(|v| v.state == StepState::Active));
    assert!(
        steps(&s)
            .iter()
            .all(|v| v.plugin.as_deref() == Some("planora.test"))
    );
}

#[test]
fn plugin_netzkoerper_erscheint_in_eigener_farbe() {
    let mut s = AppState::new();
    let box_ = s.create_box(BOX).unwrap();
    let mesh = plugin_koerper(&mut s, "Netz", netz());
    let v = steps(&s)
        .into_iter()
        .find(|v| v.id == mesh)
        .expect("Netzkörper fehlt");
    assert_eq!(
        v.color,
        theme::BODY_COLORS[mesh.0 as usize % theme::BODY_COLORS.len()]
    );
    assert_ne!(v.color, theme::STEP_NEUTRAL);
    assert_eq!(step_color(&s, mesh), v.color);
    // Der Quader daneben behält seine Körperfarbe.
    assert_eq!(step_color(&s, box_), history_bar::body_color(&s, box_));
    assert_eq!(status(&s), "Schritt 2 von 2");
}

/// Leinwand mit einem Bild ohne echte Bildpunkte (die Leiste liest nur die Art des Features).
fn leinwand(s: &mut AppState) -> FeatureId {
    let bytes = vec![1u8, 2, 3, 4];
    let img = CanvasImage {
        hash: image_hash(&bytes),
        bytes: Arc::from(bytes),
        format: planora_exchange::ImageFormat::Png,
        width: 8,
        height: 8,
    };
    let f = CanvasFeature::new(
        planora_feature::ImageId(0),
        CanvasBase::Standard(StandardPlane::XY),
    );
    s.insert_canvas(img, f).unwrap()
}

#[test]
fn skizzen_ebenen_leinwaende_neutral_koerperschritte_in_koerperfarbe() {
    let mut s = AppState::new();
    let sk = rect_sketch(&mut s);
    let e = s.extrude_sketch(sk, 0, 2.0).unwrap();
    let plane = s
        .add_plane(PlaneDef::Offset {
            base: PlaneBase::Standard(StandardPlane::XY),
            distance: 10.0,
        })
        .unwrap();
    let canvas = leinwand(&mut s);
    assert_eq!(ids(&s), vec![sk, e, plane, canvas]);
    assert_eq!(step_color(&s, sk), theme::STEP_NEUTRAL);
    assert_eq!(step_color(&s, plane), theme::STEP_NEUTRAL);
    assert_eq!(step_color(&s, canvas), theme::STEP_NEUTRAL);
    assert_eq!(step_color(&s, e), history_bar::body_color(&s, e));
    assert_ne!(step_color(&s, e), theme::STEP_NEUTRAL);
    // Die Farben der Leiste sind dieselben.
    let colors: Vec<_> = steps(&s).into_iter().map(|v| v.color).collect();
    assert_eq!(
        colors,
        vec![
            theme::STEP_NEUTRAL,
            history_bar::body_color(&s, e),
            theme::STEP_NEUTRAL,
            theme::STEP_NEUTRAL
        ]
    );
    // Unbekannter Schritt: neutral.
    assert_eq!(step_color(&s, FeatureId(999)), theme::STEP_NEUTRAL);
}

#[test]
fn neutrale_farbe_ist_lesbar_und_von_den_koerperfarben_verschieden() {
    for dark in [true, false] {
        let bg = theme::palette(dark).bg_panel;
        let r = theme::contrast_ratio(theme::STEP_NEUTRAL.get(dark), bg);
        assert!(r >= 3.0, "Neutral ({dark}): {r}");
    }
    for c in &theme::BODY_COLORS {
        assert_ne!(c.dark, theme::STEP_NEUTRAL.dark);
        assert_ne!(c.light, theme::STEP_NEUTRAL.light);
    }
}

#[test]
fn schritte_eines_vereinigens_nehmen_die_farbe_der_kleineren_koerperwurzel() {
    // Quader A, Quader B (verschoben), Vereinigen: eine Kette mit der Wurzel A.
    let mut s = AppState::new();
    let a = s.create_box(DVec3::splat(10.0)).unwrap();
    let b = s.create_box(DVec3::splat(10.0)).unwrap();
    let c = s.create_box(DVec3::splat(10.0)).unwrap();
    let (pa, pb) = (s.bodies[0].bounds.0, s.bodies[1].bounds.0);
    s.move_body(body_of(&s, b), pa - pb + DVec3::new(5.0, 0.0, 0.0))
        .unwrap();
    let mb = s.document.features().last().unwrap().id;
    let u = s
        .add_boolean(body_of(&s, a), body_of(&s, mb), BoolOp::Union)
        .unwrap();
    assert_eq!(s.document.body_tips(), vec![c, u]);
    let n = theme::BODY_COLORS.len();
    for id in [a, b, mb, u] {
        assert_eq!(
            step_color(&s, id),
            theme::BODY_COLORS[a.0 as usize % n],
            "Schritt {id:?} trägt die Farbe der Wurzel"
        );
    }
    assert_eq!(step_color(&s, c), theme::BODY_COLORS[c.0 as usize % n]);
    assert_ne!(step_color(&s, c), step_color(&s, u));
}

#[test]
fn marker_knoepfe_bis_ganz_ans_ende() {
    let (mut s, [first, _, last]) = chain_model();
    assert_eq!(history_bar::marker_position(&s), 3);
    assert_eq!(status(&s), "Schritt 3 von 3");
    history_bar::step(&mut s, false).unwrap();
    assert_eq!(history_bar::marker_position(&s), 2);
    assert_eq!(status(&s), "Schritt 2 von 3");
    history_bar::to_start(&mut s).unwrap();
    assert_eq!(history_bar::marker_position(&s), 0);
    assert_eq!(status(&s), "Vor Schritt 1");
    assert!(s.bodies.is_empty(), "nichts berechnet");
    history_bar::step(&mut s, false).unwrap();
    assert_eq!(
        history_bar::marker_position(&s),
        0,
        "am Anfang bleibt es dort"
    );
    history_bar::to_end(&mut s).unwrap();
    assert_eq!(history_bar::marker_position(&s), 3);
    history_bar::step(&mut s, true).unwrap();
    assert_eq!(
        history_bar::marker_position(&s),
        3,
        "am Ende bleibt es dort"
    );
    history_bar::marker_here(&mut s, first).unwrap();
    assert_eq!(history_bar::marker_position(&s), 1);
    history_bar::step(&mut s, true).unwrap();
    assert_eq!(history_bar::marker_position(&s), 2);
    history_bar::marker_here(&mut s, last).unwrap();
    assert_eq!(history_bar::marker_position(&s), 3);
    assert_eq!(s.bodies.len(), 1);
    // Unbekannter Schritt: Fehler, nichts geändert.
    assert!(history_bar::marker_here(&mut s, FeatureId(999)).is_err());
    assert!(s.message.is_some());
    assert_eq!(history_bar::marker_position(&s), 3);
}

#[test]
fn move_marker_ausserhalb_der_liste_aendert_nichts() {
    let (mut s, _) = chain_model();
    let edits = s.document.edit_count();
    let before = s.snapshot();
    assert!(history_bar::move_marker(&mut s, 4).is_err());
    assert!(s.message.is_some());
    assert_eq!(s.document.edit_count(), edits, "kein Rückgängig-Schritt");
    assert!(before.same_content(&s.snapshot()));
    assert_eq!(history_bar::marker_position(&s), 3);
}

#[test]
fn der_marker_geht_ueber_koerper_hinweg() {
    // Zwei Körper in einer Leiste: Ein Schritt zurück nimmt nur den letzten Körper weg.
    let mut s = AppState::new();
    let a = s.create_box(BOX).unwrap();
    let b = s.create_box(BOX).unwrap();
    assert_eq!(ids(&s), vec![a, b]);
    history_bar::step(&mut s, false).unwrap();
    assert_eq!(s.bodies.len(), 1);
    assert_eq!(s.bodies[0].source.feature, a);
    history_bar::to_end(&mut s).unwrap();
    assert_eq!(s.bodies.len(), 2);
}

#[test]
fn body_color_is_stable_when_other_bodies_are_deleted() {
    let mut s = AppState::new();
    let a = s.create_box(BOX).unwrap();
    let b = s.create_box(BOX).unwrap();
    let c = s.create_box(BOX).unwrap();
    let colors: Vec<_> = [a, b, c]
        .iter()
        .map(|&t| history_bar::body_color(&s, t))
        .collect();
    assert_ne!(colors[0], colors[1]);
    assert_ne!(colors[1], colors[2]);
    s.delete_feature(b).unwrap();
    assert_eq!(history_bar::body_color(&s, c), colors[2]);
    assert_eq!(history_bar::body_color(&s, a), colors[0]);
    // Ein Verschieben behält die Farbe des ersten Schritts.
    s.move_body(body_of(&s, c), DVec3::X).unwrap();
    let m = s.document.features().last().unwrap().id;
    assert_eq!(history_bar::body_color(&s, m), colors[2]);
    // Die Reihe stammt aus dem Theme: kleinste Kennung modulo Länge.
    let n = theme::BODY_COLORS.len();
    assert_eq!(n, 8);
    assert_eq!(colors[2], theme::BODY_COLORS[(c.0 as usize) % n]);
}

#[test]
fn body_colors_are_distinct_and_legible_on_panels() {
    for (i, c) in theme::BODY_COLORS.iter().enumerate() {
        for dark in [true, false] {
            let bg = theme::palette(dark).bg_panel;
            let r = theme::contrast_ratio(c.get(dark), bg);
            assert!(r >= 3.0, "Farbe {i} ({dark}): {r}");
        }
        for (j, d) in theme::BODY_COLORS.iter().enumerate() {
            if i != j {
                assert_ne!(c.dark, d.dark);
                assert_ne!(c.light, d.light);
            }
        }
    }
}

#[test]
fn locked_body_reports_hint() {
    // Die UI setzt keine Rückrollstellen mehr; alte Dateien tragen sie noch (Sperre bis Task 2).
    let (mut s, [_, e, m]) = chain_model();
    let other = s.create_box(BOX).unwrap();
    assert!(!history_bar::is_locked(&s, m));
    s.document.set_rollback(m, e).unwrap();
    s.refresh();
    assert!(history_bar::is_locked(&s, m));
    assert!(!history_bar::is_locked(&s, other), "andere Körper nicht");
    assert_eq!(
        lock_hint(),
        "Dieser Körper ist zurückgesetzt. Springe zuerst zum Ende des Verlaufs."
    );
    s.document.clear_rollbacks(m).unwrap();
    s.refresh();
    assert!(!history_bar::is_locked(&s, m));
}

#[test]
fn move_marker_ends_an_open_sketch() {
    let mut s = AppState::new();
    let sk = s
        .add_sketch(SketchPlane::Standard(StandardPlane::XY))
        .unwrap();
    s.close_sketch();
    let _a = s.create_box(BOX).unwrap();
    s.open_sketch(sk).unwrap();
    s.session_sketch_mut()
        .unwrap()
        .1
        .add_rectangle(DVec2::ZERO, DVec2::new(5.0, 10.0))
        .unwrap();
    let curves = |s: &AppState| match &s.document.feature(sk).unwrap().kind {
        FeatureKind::Sketch(f) => f.sketch.curves().count(),
        k => panic!("{k:?}"),
    };
    assert_eq!(curves(&s), 0, "Entwurf noch nicht im Dokument");
    history_bar::move_marker(&mut s, 1).unwrap();
    assert_eq!(s.open_sketch_id(), None, "Skizze beendet");
    assert_eq!(curves(&s), 4, "Entwurf übernommen");
    assert_eq!(history_bar::marker_position(&s), 1);
    assert!(s.document.is_active(sk));
}

#[test]
fn move_marker_vor_die_offene_skizze_laesst_alles_stehen() {
    let mut s = AppState::new();
    let _a = s.create_box(BOX).unwrap();
    let sk = s
        .add_sketch(SketchPlane::Standard(StandardPlane::XY))
        .unwrap();
    s.open_sketch(sk).unwrap();
    // Marker hinter die Quader-Zeile = vor die offene Skizze: die Skizze selbst wäre betroffen.
    assert!(history_bar::move_marker(&mut s, 1).is_err());
    assert_eq!(s.open_sketch_id(), Some(sk), "Skizze bleibt offen");
    assert_eq!(history_bar::marker_position(&s), 2);
}

#[test]
fn bodies_from_one_sketch_get_different_colours() {
    let mut s = AppState::new();
    let sk = rect_sketch(&mut s);
    let e1 = s.extrude_sketch(sk, 0, 2.0).unwrap();
    let e2 = s.extrude_sketch(sk, 0, 4.0).unwrap();
    assert_ne!(
        history_bar::body_color(&s, e1),
        history_bar::body_color(&s, e2)
    );
    let n = theme::BODY_COLORS.len();
    assert_eq!(
        history_bar::body_color(&s, e2),
        theme::BODY_COLORS[(e2.0 as usize) % n]
    );
    // In der Leiste trägt die Skizze das neutrale Grau, jede Extrusion ihre eigene Farbe.
    assert_eq!(step_color(&s, sk), theme::STEP_NEUTRAL);
    assert_eq!(step_color(&s, e1), history_bar::body_color(&s, e1));
    assert_eq!(step_color(&s, e2), history_bar::body_color(&s, e2));
}

/// Skizzen 11a Task 17 (Fix-Runde 1): Eine Skizze, die vor ihre Projektionsquelle geschoben ist,
/// gilt in der Leiste wie im Dokument als aktiv, wenn die Quelle eine Rückrollstelle ist; steht
/// die Quelle davor, ist sie erfasst.
#[test]
fn a_sketch_before_its_rolled_back_source_stays_active() {
    let mut s = AppState::new();
    let sk = rect_sketch(&mut s);
    let b = s.create_box(BOX).unwrap();
    let solid = s.bodies[body_of(&s, b)].solid.clone();
    let tol = s.kernel.tolerance;
    let edge = solid
        .edges
        .iter()
        .find_map(|(e, _)| planora_feature::EdgeRef::from_edge(&solid, e, &tol).ok())
        .unwrap();
    s.document
        .update(sk, |k| {
            if let FeatureKind::Sketch(sf) = k {
                let p = sf.sketch.add_point(50.0, 0.0).unwrap();
                let q = sf.sketch.add_point(60.0, 0.0).unwrap();
                let c = sf.sketch.add_line(p, q).unwrap();
                sf.copies.push(planora_feature::EdgeCopy {
                    target: planora_feature::CopyTarget::Curve(c),
                    piece: 0,
                    of: 1,
                    source: planora_feature::CopySource::Edge(edge),
                });
            }
        })
        .unwrap();
    s.refresh();
    let _e = s.extrude_sketch(sk, 0, 2.0).unwrap();
    assert!(s.document.index_of(sk) < s.document.index_of(b));
    s.document.set_rollback(b, b).unwrap();
    s.refresh();
    assert!(s.document.is_active(sk), "Dokument: aktiv");
    let state = |s: &AppState| steps(s).into_iter().find(|v| v.id == sk).unwrap().state;
    assert!(
        matches!(state(&s), StepState::Warning(_)),
        "Leiste: aktiv mit Warnung, {:?}",
        state(&s)
    );
    // Gegenprobe: Steht die Quelle vor der Skizze, erfasst die Rückrollstelle sie (wie bisher).
    let mut c = AppState::new();
    let b2 = c.create_box(BOX).unwrap();
    let sk2 = rect_sketch(&mut c);
    let solid = c.bodies[body_of(&c, b2)].solid.clone();
    let edge = solid
        .edges
        .iter()
        .find_map(|(e, _)| planora_feature::EdgeRef::from_edge(&solid, e, &tol).ok())
        .unwrap();
    c.document
        .update(sk2, |k| {
            if let FeatureKind::Sketch(sf) = k {
                let p = sf.sketch.add_point(50.0, 0.0).unwrap();
                let q = sf.sketch.add_point(60.0, 0.0).unwrap();
                let l = sf.sketch.add_line(p, q).unwrap();
                sf.copies.push(planora_feature::EdgeCopy {
                    target: planora_feature::CopyTarget::Curve(l),
                    piece: 0,
                    of: 1,
                    source: planora_feature::CopySource::Edge(edge),
                });
            }
        })
        .unwrap();
    c.refresh();
    let _e2 = c.extrude_sketch(sk2, 0, 2.0).unwrap();
    c.document.set_rollback(b2, b2).unwrap();
    c.refresh();
    assert!(!c.document.is_active(sk2));
    let v = steps(&c);
    let st = &v.iter().find(|v| v.id == sk2).unwrap().state;
    assert_eq!(*st, StepState::Inactive);
}
