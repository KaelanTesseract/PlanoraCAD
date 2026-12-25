use planora_app::feature_dialog::FeatureDialog;
use planora_app::state::AppState;
use planora_feature::{FeatureKind, FeatureStatus};
use planora_math::DVec3;

#[test]
fn the_dialog_edits_parameters_and_the_bodies_follow() {
    let mut s = AppState::new();
    let id = s.create_box(DVec3::splat(4.0)).unwrap();
    let mut d = FeatureDialog::new(&s, id).expect("Dialog für Quader");
    d.set_box_size(DVec3::new(5.0, 6.0, 7.0));
    d.apply(&mut s).unwrap();
    match &s.document.feature(id).unwrap().kind {
        FeatureKind::Box { size, .. } => assert_eq!(*size, DVec3::new(5.0, 6.0, 7.0)),
        k => panic!("{k:?}"),
    }
    assert!((s.bodies[0].bounds.1.z - s.bodies[0].bounds.0.z - 7.0).abs() < 1e-6);
}

#[test]
fn invalid_values_become_an_error_status_not_a_panic() {
    let mut s = AppState::new();
    let id = s.create_box(DVec3::splat(4.0)).unwrap();
    let mut d = FeatureDialog::new(&s, id).unwrap();
    d.set_box_size(DVec3::new(-1.0, 6.0, 7.0));
    let r = d.apply(&mut s);
    assert!(
        r.is_err()
            || matches!(
                s.document.feature(id).unwrap().status,
                FeatureStatus::Error(_)
            )
    );
    assert!(s.bodies.is_empty() || r.is_err());
}

#[test]
fn sketches_have_no_dialog_and_unknown_ids_none() {
    let mut s = AppState::new();
    let sk = s
        .add_sketch(planora_feature::SketchPlane::Standard(
            planora_feature::StandardPlane::XY,
        ))
        .unwrap();
    assert!(FeatureDialog::new(&s, sk).is_none());
    assert!(FeatureDialog::new(&s, planora_feature::FeatureId(99)).is_none());
}

// ---- Zusätzliche Tests (über den Brief hinaus) ----------------------------------------------

#[test]
fn numbers_are_read_with_comma_or_dot_and_bad_text_is_rejected() {
    let mut s = AppState::new();
    let id = s.create_cylinder(1.0, 4.0).unwrap();
    let mut d = FeatureDialog::new(&s, id).unwrap();
    assert!(d.set_text("Radius", "2,5"));
    assert!(d.set_text("Höhe", "6.0"));
    d.apply(&mut s).unwrap();
    match &s.document.feature(id).unwrap().kind {
        FeatureKind::Cylinder { radius, height, .. } => {
            assert_eq!((*radius, *height), (2.5, 6.0));
        }
        k => panic!("{k:?}"),
    }
    assert!(d.set_text("Radius", "zwei"));
    let e = d.apply(&mut s).unwrap_err();
    assert!(e.contains("Radius"), "{e}");
    assert!(!d.set_text("Gibt es nicht", "1"));
}

#[test]
fn editing_an_extrusion_changes_its_height_and_the_body_follows() {
    use planora_feature::{SketchPlane, StandardPlane};
    use planora_math::DVec2;
    let mut s = AppState::new();
    let sk = s
        .add_sketch(SketchPlane::Standard(StandardPlane::XY))
        .unwrap();
    s.open_sketch(sk).unwrap();
    s.session_sketch_mut()
        .unwrap()
        .1
        .add_rectangle(DVec2::ZERO, DVec2::new(4.0, 3.0))
        .unwrap();
    s.close_sketch();
    let e = s.extrude_sketch(sk, 0, 2.0).unwrap();
    let mut d = FeatureDialog::new(&s, e).unwrap();
    assert!(d.set_text("Höhe", "5"));
    d.apply(&mut s).unwrap();
    let (lo, hi) = s.bodies[0].bounds;
    assert!((hi.z - lo.z - 5.0).abs() < 1e-6, "{lo:?} {hi:?}");
}

#[test]
fn an_old_boolean_step_takes_another_operation() {
    use planora_kernel::BoolOp;
    let mut s = AppState::new();
    s.create_box(DVec3::splat(10.0)).unwrap();
    s.create_cylinder(2.0, 14.0).unwrap();
    s.move_body(1, DVec3::new(-17.0, 5.0, -2.0)).unwrap();
    let b = s.add_boolean(0, 1, BoolOp::Union).unwrap();
    s.create_box(DVec3::splat(1.0)).unwrap(); // entsteht danach: keine Auswahl
    let mut d = FeatureDialog::new(&s, b).unwrap();
    assert_eq!(d.body_choices(&s).len(), 2);
    d.combine_form_mut().unwrap().op = BoolOp::Difference;
    d.apply(&mut s).unwrap();
    match &s.document.feature(b).unwrap().kind {
        FeatureKind::Boolean { op, .. } => assert_eq!(*op, BoolOp::Difference),
        k => panic!("{k:?}"),
    }
    assert_eq!(s.document.feature(b).unwrap().status, FeatureStatus::Ok);
}

#[test]
fn the_dialog_draws_without_input_and_stays_open() {
    let mut s = AppState::new();
    let id = s.create_box(DVec3::splat(4.0)).unwrap();
    let ctx = egui::Context::default();
    ctx.set_fonts(planora_app::fonts::definitions());
    let mut d = FeatureDialog::new(&s, id).unwrap();
    let mut text = String::new();
    for _ in 0..3 {
        let mut open = false;
        let out = ctx.run_ui(egui::RawInput::default(), |ui| {
            open = d.show(ui.ctx(), &mut s);
        });
        text = planora_app::testing::collect_texts(&out);
        out.drop_without_applying_deltas();
        assert!(open);
    }
    for must in ["Breite", "Übernehmen", "Abbrechen", "Quader 1"] {
        assert!(text.contains(must), "„{must}“ fehlt:\n{text}");
    }
}

// ---- Fix-Runde 1 ------------------------------------------------------------------------------

#[test]
fn a_dialog_on_a_changed_feature_refuses_and_reloads() {
    let mut s = AppState::new();
    let id = s.create_box(DVec3::splat(4.0)).unwrap();
    let mut d = FeatureDialog::new(&s, id).unwrap();
    // Das Feature ändert sich, während der Dialog offen ist.
    s.document
        .update(id, |k| {
            if let FeatureKind::Box { size, .. } = k {
                size.z = 9.0;
            }
        })
        .unwrap();
    s.refresh();
    d.set_box_size(DVec3::new(5.0, 6.0, 7.0));
    let e = d.apply(&mut s).unwrap_err();
    assert!(e.contains("inzwischen geändert"), "{e}");
    match &s.document.feature(id).unwrap().kind {
        FeatureKind::Box { size, .. } => assert_eq!(size.z, 9.0, "nicht überschrieben"),
        k => panic!("{k:?}"),
    }
    assert!(d.reload(&s));
    d.set_text("Breite", "5");
    d.apply(&mut s).unwrap();
    match &s.document.feature(id).unwrap().kind {
        FeatureKind::Box { size, .. } => assert_eq!(*size, DVec3::new(5.0, 4.0, 9.0)),
        k => panic!("{k:?}"),
    }
}

#[test]
fn the_move_dialog_edits_the_delta() {
    let mut s = AppState::new();
    s.create_box(DVec3::splat(4.0)).unwrap();
    let x0 = s.bodies[0].bounds.0.x;
    s.move_body(0, DVec3::X).unwrap();
    let m = s.bodies[0].source.feature;
    let mut d = FeatureDialog::new(&s, m).unwrap();
    assert!(d.set_text("Δx", "2,5"));
    assert!(d.set_text("Δz", "-1"));
    d.apply(&mut s).unwrap();
    match &s.document.feature(m).unwrap().kind {
        FeatureKind::Move { delta, .. } => assert_eq!(*delta, DVec3::new(2.5, 0.0, -1.0)),
        k => panic!("{k:?}"),
    }
    assert!((s.bodies[0].bounds.0.x - (x0 + 2.5)).abs() < 1e-9);
    assert!(!d.set_text("Höhe", "1"), "kein Höhenfeld beim Verschieben");
}

#[test]
fn the_revolve_dialog_offers_the_axis_and_applies() {
    use planora_feature::{SketchPlane, StandardPlane};
    use planora_math::DVec2;
    let mut s = AppState::new();
    let sk = s
        .add_sketch(SketchPlane::Standard(StandardPlane::XY))
        .unwrap();
    s.open_sketch(sk).unwrap();
    let axis = {
        let sketch = s.session_sketch_mut().unwrap().1;
        sketch
            .add_rectangle(DVec2::new(0.0, 0.0), DVec2::new(5.0, 10.0))
            .unwrap();
        let a = sketch.add_point(0.0, -2.0).unwrap();
        let b = sketch.add_point(0.0, 12.0).unwrap();
        let axis = sketch.add_line(a, b).unwrap();
        sketch.set_construction(axis, true).unwrap();
        axis
    };
    s.close_sketch();
    let r = s.revolve_sketch(sk, 0, axis).unwrap();
    let mut d = FeatureDialog::new(&s, r).expect("Dialog für Rotation");
    assert!(!d.set_text("Höhe", "1"), "keine Zahlenfelder");
    let ctx = egui::Context::default();
    ctx.set_fonts(planora_app::fonts::definitions());
    let mut text = String::new();
    for _ in 0..3 {
        let out = ctx.run_ui(egui::RawInput::default(), |ui| {
            d.show(ui.ctx(), &mut s);
        });
        text = planora_app::testing::collect_texts(&out);
        out.drop_without_applying_deltas();
    }
    for must in ["Skizze 1", "Profil 1", "Achse", "Konstruktionslinie 1"] {
        assert!(text.contains(must), "„{must}“ fehlt:\n{text}");
    }
    d.apply(&mut s).unwrap();
    assert_eq!(s.document.feature(r).unwrap().status, FeatureStatus::Ok);
    assert_eq!(s.bodies.len(), 1);
}

// ---- Schlusswelle: riesige Zahlen ---------------------------------------------------------------

#[test]
fn huge_values_in_the_dialog_are_rejected_without_a_panic() {
    let mut s = AppState::new();
    let id = s.create_box(DVec3::splat(4.0)).unwrap();
    let mut d = FeatureDialog::new(&s, id).unwrap();
    assert!(d.set_text("Position x", "1e300"));
    assert!(d.set_text("Breite", "1e300"));
    let e = d.apply(&mut s).unwrap_err();
    assert!(e.contains("zu groß"), "{e}");
    assert_eq!(s.bodies.len(), 1, "Körper unverändert");
    // Knapp unter der Grenze der Eingabe, aber Lage plus Maß darüber: Fehlerstatus, kein Absturz
    let mut d = FeatureDialog::new(&s, id).unwrap();
    assert!(d.set_text("Position x", "9e8"));
    assert!(d.set_text("Breite", "9e8"));
    d.apply(&mut s).unwrap();
    assert!(matches!(
        s.document.feature(id).unwrap().status,
        FeatureStatus::Error(_)
    ));
    assert!(s.bodies.is_empty());
}

#[test]
fn huge_values_through_the_document_and_create_do_not_panic() {
    let mut s = AppState::new();
    let id = s.create_box(DVec3::splat(4.0)).unwrap();
    s.document
        .update(id, |k| {
            if let FeatureKind::Box { size, origin } = k {
                *size = DVec3::splat(1e300);
                *origin = DVec3::new(1e300, 0.0, 0.0);
            }
        })
        .unwrap();
    s.refresh();
    assert!(s.bodies.is_empty());
    assert!(s.create_box(DVec3::splat(1e300)).is_err());
    assert!(s.create_cylinder(1e300, 1.0).is_err());
    assert!(s.create_sphere(2e9).is_err());
}

/// Abschluss-Fixwelle I2: Die Extrusion schneidet erst B, dann A (feste Beteiligte). Das spätere
/// Kombinieren auf (Extrusion, 0) meinte B und wird ein Fehler. Übernehmen ohne neue Wahl lässt
/// ihn stehen; wählt der Nutzer in der Liste denselben Platz ausdrücklich neu, rechnet es mit A.
#[test]
fn repicking_the_same_body_in_the_boolean_dialog_clears_a_lost_key() {
    use planora_feature::{
        BodyOp, BodyRef, ExtrudeOptions, ExtrudeStart, Participants, ProfileSel, SketchFeature,
        SketchPlane, StandardPlane,
    };
    use planora_kernel::BoolOp;
    use planora_math::{DVec2, Frame, Tolerance};
    let mut s = AppState::new();
    let doc = &mut s.document;
    let boxed = |doc: &mut planora_feature::Document, name: &str, size: f64, at: DVec3| {
        doc.add_feature(
            name,
            FeatureKind::Box {
                size: DVec3::splat(size),
                origin: at,
            },
        )
        .unwrap()
    };
    let a = boxed(doc, "Quader 1", 10.0, DVec3::new(0.0, 20.0, 0.0));
    let b = boxed(doc, "Quader 2", 10.0, DVec3::ZERO);
    let c = boxed(doc, "Quader 3", 4.0, DVec3::new(8.0, 28.0, 8.0));
    let mut sk = planora_sketch::model::Sketch::new(Frame::WORLD, "Skizze", Tolerance::default());
    sk.add_rectangle(DVec2::new(2.0, 2.0), DVec2::new(4.0, 24.0))
        .unwrap();
    let refs = sk.profiles().refs;
    let skf = doc
        .add_feature(
            "Skizze 1",
            FeatureKind::Sketch(SketchFeature {
                sketch: sk,
                plane: SketchPlane::Standard(StandardPlane::XY),
                copies: vec![],
                formulas: Default::default(),
                text_formulas: Default::default(),
            }),
        )
        .unwrap();
    let options = |on: planora_feature::FeatureId| ExtrudeOptions {
        start: ExtrudeStart::Offset(-5.0),
        op: BodyOp::Cut,
        participants: Participants::Fixed(vec![BodyRef {
            feature: on,
            index: 0,
        }]),
        ..Default::default()
    };
    let e = doc
        .add_feature(
            "Extrusion 1",
            FeatureKind::Extrude {
                sketch: skf,
                profiles: ProfileSel::Refs(refs),
                height: 30.0,
                taper: 0.0,
                options: Some(Box::new(options(b))),
            },
        )
        .unwrap();
    let slot = BodyRef {
        feature: e,
        index: 0,
    };
    let k = doc
        .add_feature(
            "Kombinieren 1",
            FeatureKind::Boolean {
                target: slot,
                tool: BodyRef {
                    feature: c,
                    index: 0,
                },
                op: BoolOp::Union,
            },
        )
        .unwrap();
    // B gibt es an dieser Stelle gar nicht (unterdrückt); sonst folgte das Ziel B (Handtest F4).
    doc.set_suppressed(b, true).unwrap();
    doc.update(e, |kind| {
        if let FeatureKind::Extrude { options: o, .. } = kind {
            *o = Some(Box::new(options(a)));
        }
    })
    .unwrap();
    s.refresh();
    let lost = |s: &AppState| {
        matches!(&s.document.feature(k).unwrap().status, FeatureStatus::Error(m)
            if m.contains("Quader 2"))
    };
    assert!(lost(&s), "{:?}", s.document.feature(k).unwrap().status);
    // Übernehmen ohne neue Wahl: der Fehler bleibt.
    FeatureDialog::new(&s, k).unwrap().apply(&mut s).unwrap();
    assert!(lost(&s));
    // Denselben Platz ausdrücklich neu wählen: Ok mit A.
    let mut d = FeatureDialog::new(&s, k).unwrap();
    let form = d.combine_form_mut().unwrap();
    let at = s.body_index(slot).unwrap();
    for _ in 0..2 {
        // Der erste Klick nimmt das alte Ziel heraus, der zweite wählt es neu.
        form.click_body(&s, at);
    }
    d.apply(&mut s).unwrap();
    assert_eq!(s.document.feature(k).unwrap().status, FeatureStatus::Ok);
    assert_eq!(
        s.document.remembered_body_key(k, slot),
        Some(s.document.body_key(BodyRef {
            feature: a,
            index: 0
        }))
    );
}

/// Handtest I2-Rest: Auch Verschieben bekommt bei einem verlorenen Körper eine Auswahlliste; die
/// ausdrückliche Wahl desselben Platzes ersetzt die gemerkte Kennung.
#[test]
fn the_move_dialog_offers_a_body_choice_for_a_lost_body() {
    use planora_feature::{
        BodyOp, BodyRef, ExtrudeOptions, ExtrudeStart, Participants, ProfileSel, SketchFeature,
        SketchPlane, StandardPlane,
    };
    use planora_math::{DVec2, Frame, Tolerance};
    let mut s = AppState::new();
    let doc = &mut s.document;
    let boxed = |doc: &mut planora_feature::Document, name: &str, at: DVec3| {
        doc.add_feature(
            name,
            FeatureKind::Box {
                size: DVec3::splat(10.0),
                origin: at,
            },
        )
        .unwrap()
    };
    let a = boxed(doc, "Quader 1", DVec3::new(0.0, 20.0, 0.0));
    let b = boxed(doc, "Quader 2", DVec3::ZERO);
    let mut sk = planora_sketch::model::Sketch::new(Frame::WORLD, "Skizze", Tolerance::default());
    sk.add_rectangle(DVec2::new(2.0, 2.0), DVec2::new(4.0, 24.0))
        .unwrap();
    let refs = sk.profiles().refs;
    let skf = doc
        .add_feature(
            "Skizze 1",
            FeatureKind::Sketch(SketchFeature {
                sketch: sk,
                plane: SketchPlane::Standard(StandardPlane::XY),
                copies: vec![],
                formulas: Default::default(),
                text_formulas: Default::default(),
            }),
        )
        .unwrap();
    let options = |on: planora_feature::FeatureId| ExtrudeOptions {
        start: ExtrudeStart::Offset(-5.0),
        op: BodyOp::Cut,
        participants: Participants::Fixed(vec![BodyRef {
            feature: on,
            index: 0,
        }]),
        ..Default::default()
    };
    let e = doc
        .add_feature(
            "Extrusion 1",
            FeatureKind::Extrude {
                sketch: skf,
                profiles: ProfileSel::Refs(refs),
                height: 30.0,
                taper: 0.0,
                options: Some(Box::new(options(b))),
            },
        )
        .unwrap();
    let slot = BodyRef {
        feature: e,
        index: 0,
    };
    let m = doc
        .add_feature(
            "Verschieben 1",
            FeatureKind::Move {
                body: slot,
                delta: DVec3::new(0.0, 0.0, 50.0),
            },
        )
        .unwrap();
    doc.set_suppressed(b, true).unwrap();
    doc.update(e, |kind| {
        if let FeatureKind::Extrude { options: o, .. } = kind {
            *o = Some(Box::new(options(a)));
        }
    })
    .unwrap();
    s.refresh();
    assert!(
        matches!(&s.document.feature(m).unwrap().status, FeatureStatus::Error(t) if t.contains("Quader 2")),
        "{:?}",
        s.document.feature(m).unwrap().status
    );
    let mut d = FeatureDialog::new(&s, m).unwrap();
    assert!(d.body_choices(&s).iter().any(|(r, _)| *r == slot));
    // Das Fenster zeigt statt der festen Zeile „Körper: …“ eine Auswahlliste „Körper“.
    let ctx = egui::Context::default();
    ctx.set_fonts(planora_app::fonts::definitions());
    let mut text = String::new();
    for _ in 0..3 {
        let out = ctx.run_ui(egui::RawInput::default(), |ui| {
            d.show(ui.ctx(), &mut s);
        });
        text = planora_app::testing::collect_texts(&out);
        out.drop_without_applying_deltas();
    }
    assert!(
        text.contains("Körper") && !text.contains("Körper:"),
        "{text}"
    );
    d.pick_body(slot);
    d.apply(&mut s).unwrap();
    assert_eq!(s.document.feature(m).unwrap().status, FeatureStatus::Ok);
    assert_eq!(
        s.document.remembered_body_key(m, slot),
        Some(s.document.body_key(BodyRef {
            feature: a,
            index: 0
        }))
    );
}
