//! TP 7 Etappe 1, Task 6: die Felder der neuen Ebenenmethoden im Fenster
//! „Konstruktionsgeometrie“ (Lotrechte Ebene, Durch zwei Kanten, Entlang Pfad), Versatz,
//! Ausdehnung („Größe“ in Fusion) und Anzeigegröße Standard/Erweitert (Spec 5.1, 5.3). Ohne
//! Fenster: Zustand und `Workspace`.

mod common;

use planora_app::commands;
use planora_app::construct_dialog::{ConstructDialog, ConstructMethod};
use planora_app::keymap::Action;
use planora_app::plane_dialog::{ExtentChoice, PlaneClick, PlaneCommand, PlaneDialog, SlotValue};
use planora_app::state::AppState;
use planora_app::workspace::Workspace;
use planora_feature::planes::{
    AxisRef, PathExtent, PathRef, PerpBase, PlaneBase, PlaneDef, PlaneFeature, PlaneSize, StdAxis,
    UvDirection,
};
use planora_feature::{AxisEdgeRef, FeatureId, FeatureKind, SketchPlane, StandardPlane};
use planora_math::DVec3;
use planora_project::config::Config;
use planora_project::library::Library;
use planora_render::Pick;

fn ws() -> Workspace {
    let root = common::temp_root("planora-plane-methods");
    Workspace::new(Some(Library::open(&root).unwrap()), Config::default())
}

fn undo_len(w: &Workspace) -> usize {
    w.active_tab().history().undo_len()
}

/// Kante des ersten Körpers von `p` nach `q` (in beliebiger Richtung).
fn edge_between(s: &AppState, p: DVec3, q: DVec3) -> Pick {
    let solid = &s.bodies[0].solid;
    let edge = solid
        .edges
        .iter()
        .find(|(_, e)| {
            let (a, b) = (solid.vertices[e.start].point, solid.vertices[e.end].point);
            (a.distance(p) < 1e-9 && b.distance(q) < 1e-9)
                || (a.distance(q) < 1e-9 && b.distance(p) < 1e-9)
        })
        .map(|(id, _)| id)
        .expect("Kante");
    Pick::Edge(planora_render::EdgeRef { body: 0, edge })
}

#[test]
fn two_edges_second_slot_rejects_skew_edge() {
    let mut s = AppState::new();
    s.create_box(DVec3::splat(20.0)).unwrap();
    let mut d = PlaneDialog::new(PlaneCommand::TwoEdges);
    // Erstes Feld: die X-Achse (Wahl ohne Klick).
    d.fill(SlotValue::Axis(AxisRef::Standard(StdAxis::X)));
    assert_eq!(d.active_slot(), 1);
    // Windschief zur X-Achse: die obere Kante entlang y bei x = 20, z = 20.
    let skew = edge_between(
        &s,
        DVec3::new(20.0, 0.0, 20.0),
        DVec3::new(20.0, 20.0, 20.0),
    );
    assert!(!d.take_click(&s, PlaneClick::View(skew)));
    assert_eq!(d.slot(1), None, "Feld bleibt leer");
    assert!(d.error().is_some(), "Meldung");
    // Schneidend: die untere Kante entlang y bei x = 20, z = 0.
    let cutting = edge_between(&s, DVec3::new(20.0, 0.0, 0.0), DVec3::new(20.0, 20.0, 0.0));
    assert!(d.take_click(&s, PlaneClick::View(cutting)));
    assert!(matches!(d.slot(1), Some(SlotValue::Axis(AxisRef::Edge(_)))));
    let (def, frame) = d.preview(&s).unwrap_or_else(|e| panic!("{}", e.text()));
    assert!(matches!(def, PlaneDef::TwoEdges { .. }));
    assert!(frame.z.z.abs() > 1.0 - 1e-9, "Ebene z = 0: {frame:?}");
    // Eine Kurve ist keine gerade Kante.
    let mut c = PlaneDialog::new(PlaneCommand::TwoEdges);
    c.set_active(0);
    let face = Pick::Face(planora_render::FaceRef {
        body: 0,
        face: s.bodies[0].solid.faces.iter().next().unwrap().0,
    });
    assert!(!c.take_click(&s, PlaneClick::View(face)));
}

/// Fertige Skizze auf XY mit drei Linien (0,0)–(10,0)–(20,0)–(20,10): Die ersten beiden stoßen
/// ohne Knick aneinander, die dritte mit 90°.
fn three_lines(s: &mut AppState) -> (FeatureId, [planora_sketch::model::CurveId; 3]) {
    let id = s
        .add_sketch(SketchPlane::Standard(StandardPlane::XY))
        .unwrap();
    s.open_sketch(id).unwrap();
    s.observe_sketch(false);
    let curves = {
        let (_, sk) = s.session_sketch_mut().unwrap();
        let p0 = sk.add_point(0.0, 0.0).unwrap();
        let p1 = sk.add_point(10.0, 0.0).unwrap();
        let p2 = sk.add_point(20.0, 0.0).unwrap();
        let p3 = sk.add_point(20.0, 10.0).unwrap();
        [
            sk.add_line(p0, p1).unwrap(),
            sk.add_line(p1, p2).unwrap(),
            sk.add_line(p2, p3).unwrap(),
        ]
    };
    s.observe_sketch(false);
    s.close_sketch();
    (id, curves)
}

#[test]
fn path_slot_takes_tangent_chain() {
    let mut s = AppState::new();
    let (sketch, [a, b, _]) = three_lines(&mut s);
    let click = PlaneClick::View(Pick::SketchCurve { sketch, curve: a });
    let mut d = PlaneDialog::new(PlaneCommand::AlongPath);
    assert!(
        d.tangent_chain(),
        "Tangentenkette ist vorgewählt (wie Fusion)"
    );
    assert!(d.take_click(&s, click), "{:?}", d.error());
    let edge = |curve| AxisEdgeRef::Sketch { sketch, curve };
    assert_eq!(
        d.slot(0),
        Some(&SlotValue::Path(PathRef::Edges(vec![edge(a), edge(b)]))),
        "die angeklickte Linie zuerst, die tangentiale dazu, die geknickte nicht"
    );
    // Häkchen aus: nur die angeklickte Kante.
    d.set_tangent_chain(&s, false);
    assert_eq!(
        d.slot(0),
        Some(&SlotValue::Path(PathRef::Edges(vec![edge(a)])))
    );
    let mut single = PlaneDialog::new(PlaneCommand::AlongPath);
    single.set_tangent_chain(&s, false);
    assert!(single.take_click(&s, click));
    assert_eq!(
        single.slot(0),
        Some(&SlotValue::Path(PathRef::Edges(vec![edge(a)])))
    );
    // Die Ebene steht senkrecht auf dem Pfad (Anteil 0,5 der 20 mm langen Kette).
    d.set_tangent_chain(&s, true);
    assert_eq!(d.extent(), Some(ExtentChoice::Proportional));
    d.set_text("0.5");
    let (_, frame) = d.preview(&s).unwrap_or_else(|e| panic!("{}", e.text()));
    assert!(
        (frame.origin - DVec3::new(10.0, 0.0, 0.0)).length() < 1e-6,
        "{frame:?}"
    );
    assert!(frame.z.x.abs() > 1.0 - 1e-9);
}

#[test]
fn offset_field_hidden_for_mid_and_perpendicular() {
    for cmd in PlaneCommand::ALL {
        let d = PlaneDialog::new(cmd);
        let expected = !matches!(
            cmd,
            PlaneCommand::Mid | PlaneCommand::Perpendicular | PlaneCommand::AlongPath
        );
        assert_eq!(d.offset_offered(), expected, "{cmd:?}");
    }
    // Entlang Pfad: nur bei „Auf Objekt“.
    let mut d = PlaneDialog::new(PlaneCommand::AlongPath);
    d.set_extent(ExtentChoice::ToObject);
    assert!(d.offset_offered());
    // Ausdehnung je Methode (Fusion „Größe“; gemessen: Versatz, Lotrechte Ebene).
    let extents = |cmd| PlaneDialog::new(cmd).extents().to_vec();
    assert_eq!(
        extents(PlaneCommand::Offset),
        [ExtentChoice::Distance, ExtentChoice::ToObject]
    );
    assert_eq!(
        extents(PlaneCommand::Perpendicular),
        [ExtentChoice::Distance, ExtentChoice::ToObject]
    );
    assert_eq!(
        extents(PlaneCommand::AlongPath),
        [
            ExtentChoice::Proportional,
            ExtentChoice::Absolute,
            ExtentChoice::ToObject
        ]
    );
    assert!(extents(PlaneCommand::Mid).is_empty());
    // Versatz wirkt: Versatzebene 10 mm über XY mit 5 mm Versatz liegt bei 15 mm.
    let s = AppState::new();
    let mut o = PlaneDialog::new(PlaneCommand::Offset);
    o.fill(SlotValue::Base(PlaneBase::Standard(StandardPlane::XY)));
    o.set_text("10");
    o.set_offset_text("5");
    let (pf, _) = o.feature(&s).unwrap();
    assert_eq!(pf.offset, 5.0);
    let (_, frame) = o.preview(&s).unwrap();
    assert!((frame.origin.z - 15.0).abs() < 1e-9, "{frame:?}");
    // „Auf Objekt“ blendet den Abstand aus und verlangt ein Objekt.
    o.set_extent(ExtentChoice::ToObject);
    assert_eq!(o.number_label(), None);
    assert!(o.preview(&s).is_err(), "Objekt fehlt noch");
}

#[test]
fn extended_size_changes_display_not_include() {
    let mut s = AppState::new();
    s.create_box(DVec3::splat(20.0)).unwrap();
    let id = s
        .add_feature(
            None,
            FeatureKind::Plane(PlaneFeature::new(PlaneDef::Offset {
                base: PlaneBase::Standard(StandardPlane::XY),
                distance: 10.0,
                to: None,
            })),
        )
        .unwrap();
    let solids = |s: &AppState| -> f64 {
        let v: Vec<&planora_kernel::Solid> = s.bodies.iter().map(|b| &*b.solid).collect();
        planora_feature::include_plane_half(&v)
    };
    // Kamera weit weg: Die Ansicht ist größer als das Standardrechteck.
    s.camera_mut().distance = 300.0;
    let standard = s.plane_rect(id).unwrap();
    let include = solids(&s);
    let frame = s.document.plane_frame(id).unwrap();
    let mut pf = PlaneFeature::new(PlaneDef::Offset {
        base: PlaneBase::Standard(StandardPlane::XY),
        distance: 10.0,
        to: None,
    });
    pf.size = PlaneSize::Extended;
    s.update_plane(id, pf, Default::default()).unwrap();
    let extended = s.plane_rect(id).unwrap();
    assert!(
        extended.half.x > standard.half.x + 1.0,
        "{standard:?} / {extended:?}"
    );
    // Ansicht füllen: Abstand der Kamera mal tan(fov/2) mal Seitenverhältnis.
    let c = *s.camera();
    let fill = f64::from(c.distance * (c.fov_y * 0.5).tan() * c.aspect.max(1.0));
    assert!((extended.half.x - fill.max(standard.half.x)).abs() < 1e-3);
    // Nur die Anzeige: Lage und Rechteck von „3D-Geometrie einbeziehen“ bleiben.
    assert_eq!(s.document.plane_frame(id).unwrap(), frame);
    assert_eq!(solids(&s), include);
}

#[test]
fn incomplete_fields_preview_no_panic() {
    let mut s = AppState::new();
    s.create_box(DVec3::splat(20.0)).unwrap();
    for cmd in PlaneCommand::ALL {
        let mut d = PlaneDialog::new(cmd);
        for extent in std::iter::once(None).chain(d.extents().to_vec().into_iter().map(Some)) {
            if let Some(e) = extent {
                d.set_extent(e);
            }
            let result = d.sync(&mut s);
            assert!(result.is_err(), "{cmd:?} {extent:?}: leer rechnet nichts");
            assert!(s.plane_pick.is_some());
        }
        // Text, der keine Zahl ist: Meldung, keine Panik.
        d.set_text("x+");
        d.set_offset_text("y+");
        let _ = d.sync(&mut s);
    }
    PlaneDialog::finish(&mut s);
}

/// Legt die Ebene `pf` an, öffnet „Bearbeiten“ und prüft Methode und Werte; OK ohne Änderung
/// ergibt keinen Schritt und lässt das Feature gleich.
fn edit_roundtrip(pf: PlaneFeature, command: PlaneCommand, check: impl Fn(&PlaneDialog)) {
    let mut w = ws();
    let id = w
        .active_tab_mut()
        .state
        .add_feature(None, FeatureKind::Plane(pf.clone()))
        .unwrap();
    w.observe_history(false);
    let before = undo_len(&w);
    let tab = w.active_tab_mut();
    tab.open_edit(id);
    let mut d = tab.construct_dialog.take().expect("Fenster der Ebene");
    assert_eq!(d.method(), ConstructMethod::Plane(command));
    check(d.plane().unwrap());
    d.sync(&mut tab.state);
    d.ok(&mut tab.state)
        .unwrap_or_else(|e| panic!("{command:?}: {e}"));
    ConstructDialog::finish(&mut tab.state);
    w.observe_history(false);
    assert_eq!(
        undo_len(&w),
        before,
        "{command:?}: kein Schritt ohne Änderung"
    );
    match &w.active_tab().state.document.feature(id).unwrap().kind {
        FeatureKind::Plane(after) => assert_eq!(after, &pf, "{command:?}"),
        k => panic!("{k:?}"),
    }
}

#[test]
fn edit_perpendicular_opens_with_its_values() {
    let mut pf = PlaneFeature::new(PlaneDef::Perpendicular {
        base: PerpBase::Flat(PlaneBase::Standard(StandardPlane::XY)),
        direction: UvDirection::V,
        distance: 7.0,
        reference: None,
    });
    pf.size = PlaneSize::Extended;
    edit_roundtrip(pf, PlaneCommand::Perpendicular, |d| {
        assert_eq!(d.direction(), UvDirection::V);
        assert_eq!(d.extent(), Some(ExtentChoice::Distance));
        assert!(d.text().contains('7'), "{}", d.text());
        assert_eq!(d.size(), PlaneSize::Extended);
        assert_eq!(
            d.slot(0),
            Some(&SlotValue::Base(PlaneBase::Standard(StandardPlane::XY)))
        );
    });
}

#[test]
fn edit_two_edges_opens_with_its_values() {
    let mut pf = PlaneFeature::new(PlaneDef::TwoEdges {
        a: AxisRef::Standard(StdAxis::X),
        b: AxisRef::Standard(StdAxis::Y),
    });
    pf.offset = 3.0;
    edit_roundtrip(pf, PlaneCommand::TwoEdges, |d| {
        assert_eq!(
            d.slot(1),
            Some(&SlotValue::Axis(AxisRef::Standard(StdAxis::Y)))
        );
        assert!(d.offset_text().contains('3'), "{}", d.offset_text());
    });
}

#[test]
fn edit_along_path_opens_with_its_values() {
    let pf = PlaneFeature::new(PlaneDef::AlongPath {
        path: PathRef::Axis(AxisRef::Standard(StdAxis::X)),
        extent: PathExtent::Absolute,
        value: 12.0,
        tangent_chain: false,
    });
    edit_roundtrip(pf, PlaneCommand::AlongPath, |d| {
        assert_eq!(d.extent(), Some(ExtentChoice::Absolute));
        assert!(!d.tangent_chain());
        assert!(d.text().contains("12"), "{}", d.text());
        assert_eq!(
            d.slot(0),
            Some(&SlotValue::Path(PathRef::Axis(AxisRef::Standard(
                StdAxis::X
            ))))
        );
    });
}

#[test]
fn repeat_remembers_method_after_switch() {
    let mut w = ws();
    w.observe_history(false);
    // Geöffnet als Versatzebene, umgestellt auf Mittelebene, mit OK angelegt.
    commands::run_action(&mut w, Action::PlaneOffset);
    {
        let tab = w.active_tab_mut();
        let d = tab.construct_dialog.as_mut().expect("Fenster");
        d.set_method(ConstructMethod::Plane(PlaneCommand::Mid));
    }
    // Das Fenster ist nach dem Wechsel weiter offen: Der Befehl läuft noch.
    commands::observe(&mut w);
    {
        let tab = w.active_tab_mut();
        let mut d = tab.construct_dialog.take().unwrap();
        let p = d.plane_mut().unwrap();
        p.fill(SlotValue::Base(PlaneBase::Standard(StandardPlane::XY)));
        p.fill(SlotValue::Base(PlaneBase::Standard(StandardPlane::XZ)));
        d.sync(&mut tab.state);
        tab.construct_dialog = Some(d);
    }
    commands::observe(&mut w);
    assert_eq!(w.last_command.last(), None, "noch nichts angelegt");
    {
        let tab = w.active_tab_mut();
        let mut d = tab.construct_dialog.take().unwrap();
        d.ok(&mut tab.state).unwrap();
        ConstructDialog::finish(&mut tab.state);
    }
    commands::observe(&mut w);
    assert_eq!(
        w.last_command.last(),
        Some(Action::PlaneMid),
        "gemerkt wird die benutzte Methode"
    );
}

// ---- Korrekturrunde 1 ----------------------------------------------------------------------

/// Parameter `name` mit `formula` und Einheit `unit` (neu oder geändert).
fn set_param(
    s: &mut AppState,
    id: Option<planora_feature::ParamId>,
    name: &str,
    formula: &str,
    unit: planora_feature::ParamUnit,
) -> planora_feature::ParamId {
    let id = id.unwrap_or_else(|| s.add_parameter().unwrap());
    s.edit_parameter(
        id,
        planora_feature::ParamEdit {
            name: name.into(),
            formula: formula.into(),
            unit,
            comment: String::new(),
        },
    )
    .unwrap();
    id
}

#[test]
fn along_path_formula_follows_parameter() {
    use planora_feature::ParamUnit;
    let mut w = ws();
    let s = &mut w.active_tab_mut().state;
    let t = set_param(s, None, "t", "4", ParamUnit::Number);
    let mut d = PlaneDialog::new(PlaneCommand::AlongPath);
    d.fill(SlotValue::Path(PathRef::Axis(AxisRef::Standard(
        StdAxis::X,
    ))));
    assert_eq!(d.extent(), Some(ExtentChoice::Proportional));
    d.set_text("t");
    let id = d.ok(s).unwrap();
    let x = |s: &AppState| s.document.plane_frame(id).unwrap().origin.x;
    assert!((x(s) - 4.0).abs() < 1e-9);
    set_param(s, Some(t), "t", "6", ParamUnit::Number);
    assert!((x(s) - 6.0).abs() < 1e-9, "die Ebene folgt dem Parameter");
    // Absolut: die Formel steht unter „Abstand“ (Länge).
    let l = set_param(s, None, "l", "3 mm", ParamUnit::Length);
    let mut a = PlaneDialog::new(PlaneCommand::AlongPath);
    a.fill(SlotValue::Path(PathRef::Axis(AxisRef::Standard(
        StdAxis::X,
    ))));
    a.set_extent(ExtentChoice::Absolute);
    a.set_text("l");
    let abs = a.ok(s).unwrap();
    set_param(s, Some(l), "l", "5 mm", ParamUnit::Length);
    assert!((s.document.plane_frame(abs).unwrap().origin.x - 5.0).abs() < 1e-9);
    // Bearbeiten zeigt die Formel wieder.
    w.observe_history(false);
    let tab = w.active_tab_mut();
    tab.open_edit(id);
    let e = tab.construct_dialog.take().unwrap();
    assert_eq!(e.plane().unwrap().text(), "t");
    tab.open_edit(abs);
    let e = tab.construct_dialog.take().unwrap();
    assert_eq!(e.plane().unwrap().text(), "l");
}

#[test]
fn offset_formula_follows_parameter() {
    use planora_feature::ParamUnit;
    let mut w = ws();
    let s = &mut w.active_tab_mut().state;
    let v = set_param(s, None, "v", "5 mm", ParamUnit::Length);
    let mut d = PlaneDialog::new(PlaneCommand::Offset);
    d.fill(SlotValue::Base(PlaneBase::Standard(StandardPlane::XY)));
    d.set_text("10");
    d.set_offset_text("v");
    let id = d.ok(s).unwrap();
    let z = |s: &AppState| s.document.plane_frame(id).unwrap().origin.z;
    assert!((z(s) - 15.0).abs() < 1e-9);
    set_param(s, Some(v), "v", "7 mm", ParamUnit::Length);
    assert!(
        (z(s) - 17.0).abs() < 1e-9,
        "der Versatz folgt dem Parameter"
    );
    w.observe_history(false);
    let before = undo_len(&w);
    let tab = w.active_tab_mut();
    tab.open_edit(id);
    let mut e = tab.construct_dialog.take().unwrap();
    assert_eq!(e.plane().unwrap().offset_text(), "v");
    e.sync(&mut tab.state);
    e.ok(&mut tab.state).unwrap();
    ConstructDialog::finish(&mut tab.state);
    w.observe_history(false);
    assert_eq!(undo_len(&w), before, "kein Schritt ohne Änderung");
    let f = w.active_tab().state.document.feature(id).unwrap();
    assert_eq!(
        f.formulas().get(&planora_feature::FieldKey::Versatz),
        Some(&"v".to_string())
    );
}

#[test]
fn two_edges_origin_menu_rejects_skew_axis() {
    let mut s = AppState::new();
    s.create_box(DVec3::splat(20.0)).unwrap();
    let mut d = PlaneDialog::new(PlaneCommand::TwoEdges);
    // Erste Kante: oben entlang y bei x = 20, z = 20 (windschief zur X-Achse).
    let top = edge_between(
        &s,
        DVec3::new(20.0, 0.0, 20.0),
        DVec3::new(20.0, 20.0, 20.0),
    );
    assert!(d.take_click(&s, PlaneClick::View(top)));
    // Zweite über das Menü „Ursprung → Achse“: die X-Achse lässt sich nicht wählen.
    assert!(!d.choose(&s, 1, SlotValue::Axis(AxisRef::Standard(StdAxis::X))));
    assert_eq!(d.slot(1), None);
    assert!(d.error().is_some());
    // Die Y-Achse ist parallel: wählbar.
    assert!(d.choose(&s, 1, SlotValue::Axis(AxisRef::Standard(StdAxis::Y))));
    assert!(d.preview(&s).is_ok());
}

/// Abschluss E1 (A): Entlang Pfad „Auf Objekt“ hat kein Zahlenfeld; der Wert einer bei
/// „Absolut“ gespeicherten Ebene (30 mm) darf nach dem Wechsel die Ebene nicht verschieben, nur
/// das Feld „Versatz“ tut das.
#[test]
fn along_path_to_object_ignores_leftover_number() {
    let pf = PlaneFeature::new(PlaneDef::AlongPath {
        path: PathRef::Axis(AxisRef::Standard(StdAxis::X)),
        extent: PathExtent::Absolute,
        value: 30.0,
        tangent_chain: false,
    });
    let mut w = ws();
    let id = w
        .active_tab_mut()
        .state
        .add_feature(None, FeatureKind::Plane(pf))
        .unwrap();
    w.observe_history(false);
    let frame = w.active_tab().state.document.plane_frame(id).unwrap();
    assert!((frame.origin - DVec3::new(30.0, 0.0, 0.0)).length() < 1e-6);
    let tab = w.active_tab_mut();
    tab.open_edit(id);
    let mut d = tab.construct_dialog.take().expect("Fenster der Ebene");
    {
        let p = d.plane_mut().unwrap();
        p.set_extent(ExtentChoice::ToObject);
        p.fill(SlotValue::Point(planora_feature::planes::PointRef::Origin));
        let (pf, _) = p
            .feature(&tab.state)
            .unwrap_or_else(|e| panic!("{}", e.text()));
        match &pf.def {
            PlaneDef::AlongPath { extent, value, .. } => {
                assert!(matches!(extent, PathExtent::ToObject(_)));
                assert_eq!(*value, 0.0, "kein übrig gebliebener Wert");
            }
            def => panic!("{def:?}"),
        }
        let (_, frame) = p
            .preview(&tab.state)
            .unwrap_or_else(|e| panic!("{}", e.text()));
        assert!(
            frame.origin.length() < 1e-6,
            "durch den Punkt des Objekts: {frame:?}"
        );
        p.set_offset_text("5");
    }
    d.sync(&mut tab.state);
    d.ok(&mut tab.state).unwrap_or_else(|e| panic!("{e}"));
    ConstructDialog::finish(&mut tab.state);
    w.observe_history(false);
    let frame = w.active_tab().state.document.plane_frame(id).unwrap();
    assert!(
        (frame.origin.length() - 5.0).abs() < 1e-6 && frame.origin.y.abs() < 1e-9,
        "nur der Versatz verschiebt: {frame:?}"
    );
}

/// Abschluss E1 (A): Eine gespeicherte Ebene „Auf Objekt“ mit Verschiebung im Wert öffnet mit
/// dieser Verschiebung im Versatz; OK schreibt den Wert 0, die Lage bleibt.
#[test]
fn along_path_to_object_folds_stored_value_into_offset() {
    let mut pf = PlaneFeature::new(PlaneDef::AlongPath {
        path: PathRef::Axis(AxisRef::Standard(StdAxis::X)),
        extent: PathExtent::ToObject(planora_feature::planes::PointRef::Origin),
        value: 4.0,
        tangent_chain: false,
    });
    pf.offset = 1.0;
    let mut w = ws();
    let id = w
        .active_tab_mut()
        .state
        .add_feature(None, FeatureKind::Plane(pf.clone()))
        .unwrap();
    w.observe_history(false);
    let before = w.active_tab().state.document.plane_frame(id).unwrap();
    let tab = w.active_tab_mut();
    tab.open_edit(id);
    let mut d = tab.construct_dialog.take().expect("Fenster der Ebene");
    assert!(
        d.plane().unwrap().offset_text().contains('5'),
        "{}",
        d.plane().unwrap().offset_text()
    );
    d.sync(&mut tab.state);
    d.ok(&mut tab.state).unwrap_or_else(|e| panic!("{e}"));
    ConstructDialog::finish(&mut tab.state);
    w.observe_history(false);
    let state = &w.active_tab().state;
    match &state.document.feature(id).unwrap().kind {
        FeatureKind::Plane(after) => {
            assert!(matches!(after.def, PlaneDef::AlongPath { value, .. } if value == 0.0));
            assert!((after.offset - 5.0).abs() < 1e-9, "{after:?}");
        }
        k => panic!("{k:?}"),
    }
    let after = state.document.plane_frame(id).unwrap();
    assert!(
        (after.origin - before.origin).length() < 1e-6,
        "{before:?} {after:?}"
    );
}

/// Die Einheit wechselt bei offenem Fenster: Abstand und Versatz bleiben, die Texte folgen.
#[test]
fn changing_the_unit_keeps_the_distances() {
    let mut s = AppState::new();
    let mut o = PlaneDialog::new(PlaneCommand::Offset);
    o.fill(SlotValue::Base(PlaneBase::Standard(StandardPlane::XY)));
    o.set_text("10");
    o.set_offset_text("2 mm + 3 mm");
    let _ = o.sync(&mut s);
    planora_i18n::with_unit(planora_i18n::DisplayUnit::Zoll, || {
        let _ = o.sync(&mut s);
        let (pf, _) = o.feature(&s).unwrap();
        assert!((pf.offset - 5.0).abs() < 1e-6, "{}", pf.offset);
        let (_, frame) = o.preview(&s).unwrap();
        assert!((frame.origin.z - 15.0).abs() < 1e-6, "{frame:?}");
    });
}

/// 4720: Ein Wechsel zwischen „Proportional“ und „Absolut“ rechnet die Zahl um (Anteil mal
/// Pfadlänge und zurück), statt bei 0 zu beginnen: dieselbe Ebene vor und nach dem Wechsel.
#[test]
fn switching_proportional_and_absolute_converts_the_number() {
    let mut s = AppState::new();
    let (sketch, [a, _, _]) = three_lines(&mut s);
    let mut d = PlaneDialog::new(PlaneCommand::AlongPath);
    assert!(d.take_click(&s, PlaneClick::View(Pick::SketchCurve { sketch, curve: a })));
    // Die Kette aus zwei Linien ist 20 mm lang: Anteil 0,25 ist 5 mm.
    assert_eq!(d.extent(), Some(ExtentChoice::Proportional));
    d.set_text("0.25");
    let at = |d: &PlaneDialog| {
        d.preview(&s)
            .unwrap_or_else(|e| panic!("{}", e.text()))
            .1
            .origin
    };
    assert!((at(&d) - DVec3::new(5.0, 0.0, 0.0)).length() < 1e-6);
    d.set_extent_in(&s, ExtentChoice::Absolute);
    assert_eq!(d.extent(), Some(ExtentChoice::Absolute));
    assert!(
        (at(&d) - DVec3::new(5.0, 0.0, 0.0)).length() < 1e-6,
        "{}",
        d.text()
    );
    d.set_text("10");
    d.set_extent_in(&s, ExtentChoice::Proportional);
    assert!(
        (at(&d) - DVec3::new(10.0, 0.0, 0.0)).length() < 1e-6,
        "{}",
        d.text()
    );
}
