//! Querschnittanalyse 10c, Task 10: Messen auf dem Schnitt. Kanten der genauen Kontur und ihre
//! gefüllten Regionen sind im Fenster „Messen“ wählbar (Länge, Abstand, Radius, Fläche, Umfang),
//! nur mit fertigem Ergebnis des Konturjobs, nie hinter einer sichtbaren Körperfläche, nie in der
//! Auswahl anderer Befehle. Ändert sich das Ergebnis, fallen gewählte Schnittziele weg.
//!
//! Prüfkörper ist ein Rohr außen R 10, innen r 8, z 0..20, geschnitten in der XY-Ebene bei z 10
//! (die obere Hälfte ist ausgeblendet). Bild 1920 × 1080.

use glam::{Vec2, Vec3};
use planora_app::measure_dialog::{self, MeasureDialog, ValueId};
use planora_app::measure_format::{ValueKind, value_text};
use planora_app::measure_target::{
    MeasureFilter, MeasureTarget, Mods, SnapKind, measure_pick, snap_points, to_element,
};
use planora_app::section_cache::{self, BodyContour};
use planora_app::state::{AppState, StandardPlane};
use planora_feature::planes::PlaneBase;
use planora_feature::{FeatureKind, SectionDef};
use planora_kernel::boolean::BoolOp;
use planora_kernel::{Curve, Profile, ProfileLoop, Segment, revolve_about_line};
use planora_math::nurbs::NurbsCurve;
use planora_math::{DVec2, DVec3, Frame, PI, TAU};
use planora_measure::{Element, SectionContour, section_polylines_for_tests};
use planora_project::config::MeasureConfig;
use std::sync::Arc;
use std::time::{Duration, Instant};

const VIEW: Vec2 = Vec2::new(1920.0, 1080.0);

/// Rohr R 10 / r 8, z 0..20, Achse = Z.
fn tube() -> AppState {
    let mut s = AppState::new();
    s.document
        .add_feature(
            "Außen",
            FeatureKind::Cylinder {
                radius: 10.0,
                height: 20.0,
                origin: DVec3::ZERO,
            },
        )
        .unwrap();
    s.document
        .add_feature(
            "Bohrung",
            FeatureKind::Cylinder {
                radius: 8.0,
                height: 30.0,
                origin: DVec3::new(0.0, 0.0, -5.0),
            },
        )
        .unwrap();
    s.refresh();
    s.add_boolean(0, 1, BoolOp::Difference).unwrap();
    s.refresh();
    assert_eq!(s.bodies.len(), 1);
    look_from_above(&mut s);
    s
}

/// Schräg von oben auf die Schnittebene.
fn look_from_above(s: &mut AppState) {
    s.camera_mut().set_viewport(VIEW.x, VIEW.y);
    s.camera_mut().target = Vec3::new(0.0, 0.0, 10.0);
    s.camera_mut().distance = 80.0;
    s.camera_mut().set_yaw(0.4);
    s.camera_mut().set_pitch(1.0);
}

fn xy(offset: f64) -> SectionDef {
    SectionDef {
        offset_mm: offset,
        ..SectionDef::new(PlaneBase::Standard(StandardPlane::XY))
    }
}

/// Legt den Querschnitt an und wartet auf die genauen Konturen.
fn cut(s: &mut AppState, offset: f64) -> u32 {
    let id = s.document.add_section(xy(offset));
    assert!(id > 0);
    section_cache::update_view(s, Instant::now());
    s.section_cache.settle();
    assert!(s.section_cache.result().is_some(), "Kontur fertig");
    id
}

fn contour(s: &AppState, body: usize) -> Arc<SectionContour> {
    match &s.section_cache.result().expect("Ergebnis").bodies[&body] {
        BodyContour::Exact(c) => Arc::clone(c),
        other => panic!("Kontur nicht genau: {other:?}"),
    }
}

/// Punkt auf dem Kreis mit Radius `r` in der Höhe `z` unter dem Winkel `deg`.
fn on_circle(r: f64, deg: f64, z: f64) -> DVec3 {
    let a = deg.to_radians();
    DVec3::new(r * a.cos(), r * a.sin(), z)
}

fn at(s: &AppState, p: DVec3) -> Vec2 {
    s.camera()
        .project(Vec3::new(p.x as f32, p.y as f32, p.z as f32), VIEW)
        .expect("im Bild")
}

fn pick(s: &AppState, p: DVec3) -> Option<MeasureTarget> {
    measure_pick(
        s,
        at(s, p),
        VIEW,
        MeasureFilter::FaceEdgeVertex,
        true,
        Mods::default(),
    )
}

fn is_section(t: &Option<MeasureTarget>) -> bool {
    matches!(
        t,
        Some(MeasureTarget::SectionEdge { .. } | MeasureTarget::SectionRegion { .. })
    )
}

/// Radius der Schnittkante `edge` des Körpers 0.
fn edge_radius(s: &AppState, edge: usize) -> f64 {
    match &contour(s, 0).edges[edge].0 {
        Curve::Circle { radius, .. } => *radius,
        other => panic!("kein Kreis: {other:?}"),
    }
}

/// Wählt `t` im Fenster (wie ein Klick in die Ansicht) und wartet auf alle Werte.
fn choose(d: &mut MeasureDialog, s: &mut AppState, t: MeasureTarget) {
    s.measure_pick.as_mut().expect("Fenster offen").clicked = Some(t);
    settle(d, s);
}

fn settle(d: &mut MeasureDialog, s: &mut AppState) {
    let start = Instant::now();
    loop {
        d.sync(s);
        if !d.busy() {
            d.sync(s);
            return;
        }
        assert!(
            start.elapsed() < Duration::from_secs(60),
            "rechnet zu lange"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn value(values: &[measure_dialog::Value], id: ValueId) -> f64 {
    values
        .iter()
        .find(|v| v.id == id)
        .unwrap_or_else(|| panic!("{id:?} fehlt in {values:?}"))
        .mm
}

fn rel(a: f64, b: f64, eps: f64) {
    assert!((a - b).abs() <= eps * b.abs().max(1.0), "{a} statt {b}");
}

#[test]
fn click_on_section_edge_selects_it() {
    let mut s = tube();
    cut(&mut s, 10.0);
    let t = pick(&s, on_circle(10.0, 250.0, 10.0));
    let Some(MeasureTarget::SectionEdge { body, edge }) = t else {
        panic!("keine Schnittkante: {t:?}");
    };
    assert_eq!(body, 0);
    rel(edge_radius(&s, edge), 10.0, 1e-9);
    let Some(Element::Curve { curve, .. }) = to_element(&s, &t.unwrap()) else {
        panic!("keine Kurve");
    };
    assert!(matches!(curve, Curve::Circle { radius, .. } if (radius - 10.0).abs() < 1e-9));

    // Im Fenster: Länge 2π·10, Radius 10.
    let mut d = MeasureDialog::open(&mut s, &MeasureConfig::default());
    choose(&mut d, &mut s, t.unwrap());
    assert_eq!(d.sel[0], t);
    let r = d.result.clone().expect("Werte");
    rel(value(&r.sel[0], ValueId::Length), TAU * 10.0, 1e-9);
    rel(value(&r.sel[0], ValueId::Radius), 10.0, 1e-9);
}

#[test]
fn click_on_ring_region_measures_area() {
    let mut s = tube();
    cut(&mut s, 10.0);
    let t = pick(&s, on_circle(9.0, 200.0, 10.0));
    let Some(MeasureTarget::SectionRegion { body: 0, region: 0 }) = t else {
        panic!("keine Schnittfläche: {t:?}");
    };
    // In der Bohrung liegt keine Schnittfläche.
    assert!(
        !matches!(
            pick(&s, DVec3::new(0.0, 0.0, 10.0)),
            Some(MeasureTarget::SectionRegion { .. })
        ),
        "Loch ist keine Fläche"
    );
    let mut d = MeasureDialog::open(&mut s, &MeasureConfig::default());
    choose(&mut d, &mut s, t.unwrap());
    let r = d.result.clone().expect("Werte");
    rel(value(&r.sel[0], ValueId::Area), PI * (100.0 - 64.0), 1e-9);
    rel(value(&r.sel[0], ValueId::LoopLength), TAU * 18.0, 1e-9);
}

#[test]
fn two_edges_of_a_pipe_give_wall_thickness() {
    let mut s = tube();
    cut(&mut s, 10.0);
    let outer = pick(&s, on_circle(10.0, 250.0, 10.0)).expect("Außenkante");
    let inner = pick(&s, on_circle(8.0, 250.0, 10.0)).expect("Innenkante");
    let (MeasureTarget::SectionEdge { edge: a, .. }, MeasureTarget::SectionEdge { edge: b, .. }) =
        (outer, inner)
    else {
        panic!("keine Schnittkanten: {outer:?} {inner:?}");
    };
    rel(edge_radius(&s, a), 10.0, 1e-9);
    rel(edge_radius(&s, b), 8.0, 1e-9);

    let mut d = MeasureDialog::open(
        &mut s,
        &MeasureConfig {
            precision: 2,
            ..MeasureConfig::default()
        },
    );
    choose(&mut d, &mut s, outer);
    choose(&mut d, &mut s, inner);
    let r = d.result.clone().expect("Paar");
    let dist = value(&r.pair, ValueId::Distance);
    rel(dist, 2.0, 1e-9);
    let text = planora_i18n::with_lang(&planora_i18n::german(), || {
        value_text(dist, ValueKind::Length, d.precision, d.secondary)
    });
    assert_eq!(text, "2,00 mm");
    // Der Kreispaar-Block kennt beide Mitten (gleich: Abstand 0).
    rel(value(&r.pair, ValueId::CenterDistance), 0.0, 1e-9);
}

#[test]
fn no_pick_while_job_runs() {
    let mut s = tube();
    s.document.add_section(xy(10.0));
    s.section_cache.delay = Duration::from_millis(400);
    assert!(section_cache::update_view(&mut s, Instant::now()));
    assert!(s.section_cache.result().is_none());
    let edge = on_circle(10.0, 250.0, 10.0);
    let ring = on_circle(9.0, 200.0, 10.0);
    assert!(!is_section(&pick(&s, edge)), "Job läuft: keine Kante");
    assert!(!is_section(&pick(&s, ring)), "Job läuft: keine Fläche");
    s.section_cache.settle();
    assert!(is_section(&pick(&s, edge)));
    assert!(is_section(&pick(&s, ring)));
}

#[test]
fn measure_hover_does_not_rediscretize_the_section() {
    let mut s = tube();
    cut(&mut s, 10.0);
    let edge = on_circle(10.0, 250.0, 10.0);
    let ring = on_circle(9.0, 200.0, 10.0);
    let c0 = section_polylines_for_tests();
    for _ in 0..10 {
        assert!(matches!(
            pick(&s, edge),
            Some(MeasureTarget::SectionEdge { body: 0, .. })
        ));
        assert!(matches!(
            pick(&s, ring),
            Some(MeasureTarget::SectionRegion { body: 0, .. })
        ));
    }
    assert_eq!(
        section_polylines_for_tests(),
        c0,
        "Linienzüge und Ringe kommen aus dem Cache"
    );
}

#[test]
fn no_pick_for_partial_body_without_edges() {
    // Drehkörper mit Freiformmantel, der die Ebene z = 10 an einem Wendepunkt ringsum berührt: Der
    // Kernel schneidet ihn dort nicht, die Teilkontur hat keine Kanten.
    let mut s = AppState::new();
    s.document
        .add_feature(
            "Zylinder",
            FeatureKind::Cylinder {
                radius: 10.0,
                height: 20.0,
                origin: DVec3::ZERO,
            },
        )
        .unwrap();
    s.refresh();
    look_from_above(&mut s);
    let tol = s.kernel.tolerance;
    let side = [(10.0, 0.0), (12.0, 20.0), (14.0, 0.0), (10.0, 20.0)];
    let side = NurbsCurve::new(
        3,
        vec![0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0],
        side.map(|(r, z)| DVec3::new(r, z, 0.0)).to_vec(),
        vec![1.0; 4],
    )
    .unwrap();
    let line = |x: f64, y: f64| Segment::Line {
        to: DVec2::new(x, y),
    };
    let profile = Profile {
        outer: ProfileLoop {
            start: DVec2::ZERO,
            segments: vec![
                line(10.0, 0.0),
                Segment::Nurbs {
                    curve: Arc::new(side),
                },
                line(0.0, 20.0),
                line(0.0, 0.0),
            ],
        },
        holes: vec![],
    };
    let upright = Frame {
        origin: DVec3::ZERO,
        x: DVec3::X,
        y: DVec3::Z,
        z: -DVec3::Y,
    };
    let turned = revolve_about_line(&profile, DVec2::ZERO, DVec2::Y, &upright, 0.0, TAU, &tol);
    s.bodies[0].solid = Arc::new(turned.unwrap());
    s.bodies_revision += 1;
    s.document.add_section(xy(10.0));
    section_cache::update_view(&mut s, Instant::now());
    s.section_cache.settle();
    let r = s.section_cache.result().expect("Ergebnis");
    match &r.bodies[&0] {
        BodyContour::Partial { contour, missing } => {
            assert_eq!(*missing, 1);
            assert!(contour.edges.is_empty(), "{contour:?}");
        }
        other => panic!("Teilkontur erwartet: {other:?}"),
    }
    assert!(!is_section(&pick(&s, on_circle(10.0, 250.0, 10.0))));
    assert!(!is_section(&pick(&s, on_circle(5.0, 200.0, 10.0))));
}

#[test]
fn hidden_side_edges_not_pickable_in_measure() {
    let mut s = tube();
    // Ohne Schnitt: die obere Außenkante (z 20) ist eine Kante.
    let top = on_circle(10.0, 250.0, 20.0);
    assert!(
        matches!(pick(&s, top), Some(MeasureTarget::Edge(_))),
        "{:?}",
        pick(&s, top)
    );
    cut(&mut s, 10.0);
    let t = pick(&s, top);
    assert!(
        !matches!(
            t,
            Some(MeasureTarget::Edge(_) | MeasureTarget::Point { .. })
        ),
        "weggeschnittene Kante: {t:?}"
    );
    // Auch keine Schnittkante an dieser Stelle (die liegt bei z 10).
    assert!(
        !matches!(t, Some(MeasureTarget::SectionEdge { .. })),
        "{t:?}"
    );
}

#[test]
fn front_face_wins_over_section_behind_it() {
    let mut s = tube();
    cut(&mut s, 10.0);
    // Von unten (sichtbare Seite): Boden und Mantel verdecken die Schnittfläche.
    s.camera_mut().set_pitch(-1.2);
    let t = pick(&s, on_circle(9.0, 200.0, 10.0));
    assert!(matches!(t, Some(MeasureTarget::Face(_))), "{t:?}");
    // Von oben dagegen gewinnt die Schnittfläche vor dem Körper an derselben Stelle.
    look_from_above(&mut s);
    assert!(matches!(
        pick(&s, on_circle(9.0, 200.0, 10.0)),
        Some(MeasureTarget::SectionRegion { .. })
    ));
}

#[test]
fn section_targets_do_not_enter_other_commands() {
    let mut s = tube();
    cut(&mut s, 10.0);
    // Die Boolesche Operation hat ihr Ergebnis gewählt: vorher nichts gewählt.
    s.selected_body = None;
    s.selection.set_single(None);
    let edge = on_circle(10.0, 250.0, 10.0);
    let mut d = MeasureDialog::open(&mut s, &MeasureConfig::default());

    // Echter Klick in die Ansicht.
    let ctx = egui::Context::default();
    let p = at(&s, edge);
    let p = egui::pos2(p.x, p.y);
    let screen = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(VIEW.x, VIEW.y));
    let mut time = 0.0;
    let mut frame = |s: &mut AppState, events: Vec<egui::Event>| {
        time += 0.05;
        let raw = egui::RawInput {
            screen_rect: Some(screen),
            events,
            time: Some(time),
            ..Default::default()
        };
        let out = ctx.run_ui(raw, |ui| planora_app::viewport::show_in(ui, s, None));
        out.drop_without_applying_deltas();
    };
    let button = |pressed| egui::Event::PointerButton {
        pos: p,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    frame(&mut s, vec![]);
    frame(&mut s, vec![egui::Event::PointerMoved(p)]);
    frame(&mut s, vec![]);
    let hover = s.measure_pick.and_then(|m| m.hover);
    assert!(
        matches!(hover, Some(MeasureTarget::SectionEdge { .. })),
        "{hover:?}"
    );
    assert_eq!(s.hover, None, "keine Hervorhebung als Modellelement");
    frame(&mut s, vec![button(true)]);
    frame(&mut s, vec![button(false)]);
    settle(&mut d, &mut s);
    assert!(matches!(d.sel[0], Some(MeasureTarget::SectionEdge { .. })));
    assert_eq!(s.primary_pick(), None, "nicht in der Auswahl");
    assert_eq!(s.selected_body, None);
    assert!(s.dialog_marks.is_empty(), "keine Markierung im Modell");
    // Nach dem Schließen sieht ein anderer Befehl nichts davon.
    MeasureDialog::finish(&mut s);
    assert_eq!(s.primary_pick(), None);
    assert!(s.dialog_marks.is_empty());
}

#[test]
fn target_dropped_when_plane_changes() {
    let mut s = tube();
    let id = cut(&mut s, 10.0);
    let edge = pick(&s, on_circle(10.0, 250.0, 10.0)).expect("Kante");
    let ring = pick(&s, on_circle(9.0, 200.0, 10.0)).expect("Fläche");
    let mut d = MeasureDialog::open(&mut s, &MeasureConfig::default());
    choose(&mut d, &mut s, edge);
    choose(&mut d, &mut s, ring);
    assert!(d.sel.iter().all(Option::is_some));

    // Neue Ebene: das Ergebnis passt nicht mehr, beide Ziele fallen weg.
    s.document.edit_section(id, xy(12.0));
    section_cache::update_view(&mut s, Instant::now());
    d.sync(&mut s);
    assert_eq!(d.sel, [None, None]);
    assert_eq!(d.active, 0, "Feld 1 nimmt den nächsten Klick");
    // Auch nach dem neuen Ergebnis bleiben sie weg (es ist ein anderes).
    std::thread::sleep(section_cache::SECTION_DEBOUNCE);
    section_cache::update_view(&mut s, Instant::now());
    s.section_cache.settle();
    assert!(s.section_cache.result().is_some());
    d.sync(&mut s);
    assert_eq!(d.sel, [None, None]);

    // Ebenso nach einer Modelländerung.
    let edge = pick(&s, on_circle(10.0, 250.0, 12.0)).expect("Kante");
    choose(&mut d, &mut s, edge);
    assert!(d.sel[0].is_some());
    s.bodies_revision += 1;
    section_cache::update_view(&mut s, Instant::now());
    s.section_cache.settle();
    assert!(s.section_cache.result().is_some());
    d.sync(&mut s);
    assert_eq!(d.sel[0], None);
}

#[test]
fn target_labels_in_de_and_en() {
    let edge = MeasureTarget::SectionEdge { body: 0, edge: 1 };
    let region = MeasureTarget::SectionRegion { body: 0, region: 0 };
    let de = planora_i18n::with_lang(&planora_i18n::german(), || {
        (
            measure_dialog::target_label(&edge),
            measure_dialog::target_label(&region),
        )
    });
    assert_eq!(
        de,
        ("Schnittkante".to_string(), "Schnittfläche".to_string())
    );
    let en = planora_i18n::with_lang(&planora_i18n::english(), || {
        (
            measure_dialog::target_label(&edge),
            measure_dialog::target_label(&region),
        )
    });
    assert_eq!(
        en,
        ("Section edge".to_string(), "Section region".to_string())
    );
}

/// Schnitt knapp über der Unterkante des Rohrs: Schnittkreis (z 0,5) und Kreis der Unterkante
/// (z 0) liegen im Bild nur wenige Punkte auseinander, beide innerhalb des Fangbereichs.
#[test]
fn close_model_edge_beats_section_edge_but_section_wins_when_closer() {
    let mut s = tube();
    cut(&mut s, 0.5);
    // Auf dem Schnittkreis: die Schnittkante ist näher.
    let on_section = pick(&s, on_circle(10.0, 250.0, 0.5));
    assert!(
        matches!(on_section, Some(MeasureTarget::SectionEdge { .. })),
        "Schnittkante näher: {on_section:?}"
    );
    // Auf der Unterkante des Rohrs: die Modellkante ist näher, obwohl die Schnittkante auch
    // noch innerhalb von 6 Punkten liegt.
    let p = on_circle(10.0, 250.0, 0.0);
    let gap = at(&s, p).distance(at(&s, on_circle(10.0, 250.0, 0.5)));
    assert!(gap > 1.0 && gap < 6.0, "Abstand im Bild {gap}");
    let on_model = pick(&s, p);
    assert!(
        matches!(on_model, Some(MeasureTarget::Edge(_))),
        "Modellkante näher: {on_model:?}"
    );
}

const TOL: f64 = 1e-9;

fn near(a: DVec3, b: DVec3) -> bool {
    a.distance(b) < TOL
}

/// Quader 40 x 20 x 10 mit Querschnitt bei z = 5.
fn cut_box() -> (AppState, u32) {
    let mut s = AppState::new();
    s.create_box(DVec3::new(40.0, 20.0, 10.0)).unwrap();
    s.refresh();
    look_from_above(&mut s);
    let id = cut(&mut s, 5.0);
    (s, id)
}

#[test]
fn section_edges_offer_end_mid_and_center_snaps() {
    // Rohr: jede Kreiskante nur mit Mittelpunkt, ohne Enden.
    let mut s = tube();
    cut(&mut s, 10.0);
    let edges = contour(&s, 0).edges.len();
    assert!(edges >= 2);
    for edge in 0..edges {
        let snaps = snap_points(&s, &MeasureTarget::SectionEdge { body: 0, edge });
        let centers: Vec<_> = snaps.iter().filter(|p| p.1 == SnapKind::Center).collect();
        assert_eq!(centers.len(), 1, "Kante {edge}: {snaps:?}");
        assert!(near(centers[0].0, DVec3::new(0.0, 0.0, 10.0)), "{snaps:?}");
        assert!(snaps.iter().all(|p| p.1 != SnapKind::End), "{snaps:?}");
    }

    // Quader: je Kante zwei Enden an Ecken und eine Mitte.
    let (s, _) = cut_box();
    let (lo, hi) = s.bodies[0].bounds;
    let corners: Vec<DVec3> = [lo.x, hi.x]
        .into_iter()
        .flat_map(|x| [lo.y, hi.y].map(|y| DVec3::new(x, y, 5.0)))
        .collect();
    let edges = contour(&s, 0).edges.len();
    assert_eq!(edges, 4);
    for edge in 0..edges {
        let snaps = snap_points(&s, &MeasureTarget::SectionEdge { body: 0, edge });
        let ends: Vec<DVec3> = snaps
            .iter()
            .filter(|p| p.1 == SnapKind::End)
            .map(|p| p.0)
            .collect();
        let mids: Vec<DVec3> = snaps
            .iter()
            .filter(|p| p.1 == SnapKind::Mid)
            .map(|p| p.0)
            .collect();
        assert_eq!(ends.len(), 2, "Kante {edge}: {snaps:?}");
        assert!(
            ends.iter().all(|e| corners.iter().any(|c| near(*c, *e))),
            "{ends:?}"
        );
        assert_eq!(mids.len(), 1, "{snaps:?}");
        assert!(near(mids[0], (ends[0] + ends[1]) * 0.5), "{snaps:?}");
        assert!(snaps.iter().all(|p| p.1 != SnapKind::Center), "{snaps:?}");
    }
}

#[test]
fn ctrl_click_on_section_edge_snaps_to_its_center() {
    let mut s = tube();
    cut(&mut s, 10.0);
    let t = measure_pick(
        &s,
        at(&s, on_circle(10.0, 250.0, 10.0)),
        VIEW,
        MeasureFilter::FaceEdgeVertex,
        true,
        Mods {
            ctrl: true,
            shift: false,
        },
    );
    match t {
        Some(MeasureTarget::Point {
            at,
            snap: Some(SnapKind::Center),
            ..
        }) => assert!(near(at, DVec3::new(0.0, 0.0, 10.0)), "{at:?}"),
        other => panic!("kein Mittelpunkt: {other:?}"),
    }
}

#[test]
fn section_snap_dropped_when_plane_changes() {
    let (mut s, id) = cut_box();
    let snap = snap_points(&s, &MeasureTarget::SectionEdge { body: 0, edge: 0 })
        .into_iter()
        .find(|p| p.1 == SnapKind::End)
        .expect("Ende");
    let t = MeasureTarget::Point {
        at: snap.0,
        snap: Some(SnapKind::End),
        origin: Some(planora_app::measure_target::PointOrigin::Snap {
            on: planora_app::measure_target::SnapOn::SectionEdge { body: 0, edge: 0 },
            kind: SnapKind::End,
            nth: 0,
        }),
    };
    let mut d = MeasureDialog::open(&mut s, &MeasureConfig::default());
    choose(&mut d, &mut s, t);
    assert!(d.sel[0].is_some());

    s.document.edit_section(id, xy(6.0));
    section_cache::update_view(&mut s, Instant::now());
    d.sync(&mut s);
    assert_eq!(d.sel, [None, None]);
    assert_eq!(d.active, 0);
    // Auch nach dem neuen Ergebnis kein Punkt einer anderen Kante.
    std::thread::sleep(section_cache::SECTION_DEBOUNCE);
    section_cache::update_view(&mut s, Instant::now());
    s.section_cache.settle();
    d.sync(&mut s);
    assert_eq!(d.sel, [None, None]);
}

/// Strg-Fang (N2): von oben auf das Rohr, Zeiger knapp neben der Mitte.
const CTRL_ONLY: Mods = Mods {
    ctrl: true,
    shift: false,
};

/// Kamera senkrecht von oben auf die Rohrachse; Boden- und Deckelmitte fallen im Bild zusammen.
fn look_straight_down(s: &mut AppState) {
    s.camera_mut().set_viewport(VIEW.x, VIEW.y);
    s.camera_mut().target = Vec3::new(0.0, 0.0, 10.0);
    s.camera_mut().distance = 80.0;
    s.camera_mut().look_along(Vec3::Z, Vec3::Y);
}

fn ctrl_point_near_centre(s: &AppState) -> Option<MeasureTarget> {
    let cursor = at(s, DVec3::new(0.0, 0.0, 15.0)) + Vec2::new(2.0, 0.0);
    measure_pick(
        s,
        cursor,
        VIEW,
        MeasureFilter::FaceEdgeVertex,
        true,
        CTRL_ONLY,
    )
}

/// Befund 3 des Handtests: Von oben gewinnt der Schnittkreis (z = 15), nicht der verdeckte
/// Bodenkreis (z = 0), obwohl beide Mitten im Bild auf demselben Punkt liegen.
#[test]
fn ctrl_near_the_centre_snaps_the_section_circle_from_above() {
    let mut s = tube();
    look_straight_down(&mut s);
    cut(&mut s, 15.0);
    match ctrl_point_near_centre(&s) {
        Some(MeasureTarget::Point {
            at,
            snap: Some(SnapKind::Center),
            ..
        }) => assert!(
            at.distance(DVec3::new(0.0, 0.0, 15.0)) < 1e-6,
            "falsche Mitte: {at:?}"
        ),
        other => panic!("kein Mittelpunkt: {other:?}"),
    }
}

/// Handtest 2026-12-13: Perspektivische Draufsicht, leicht gedreht. Die Bodenmitte (z = 0) ist
/// durch die Bohrung sichtbar und liegt im Bild 1,5 px näher am Zeiger als die Schnittmitte
/// (z = 15), beide nur wenige Pixel auseinander. Dann gewinnt der Punkt näher zur Kamera.
#[test]
fn ctrl_prefers_the_front_centre_when_centres_nearly_overlap() {
    let mut s = tube();
    s.camera_mut().set_viewport(VIEW.x, VIEW.y);
    s.camera_mut().target = Vec3::new(0.0, 0.0, 10.0);
    s.camera_mut().distance = 80.0;
    s.camera_mut()
        .look_along(Vec3::new(0.01, 0.0, 1.0).normalize(), Vec3::Y);
    cut(&mut s, 15.0);
    let bottom = at(&s, DVec3::new(0.0, 0.0, 0.0));
    let section = at(&s, DVec3::new(0.0, 0.0, 15.0));
    let sep = bottom.distance(section);
    assert!(
        (2.0..=5.0).contains(&sep),
        "Abstand der Mitten im Bild: {sep}"
    );
    // Zeiger auf der Verbindungslinie, 1,5 px näher an der Bodenmitte.
    let dir = (section - bottom) / sep;
    let cursor = bottom + dir * ((sep - 1.5) / 2.0);
    let t = measure_pick(
        &s,
        cursor,
        VIEW,
        MeasureFilter::FaceEdgeVertex,
        true,
        CTRL_ONLY,
    );
    match t {
        Some(MeasureTarget::Point {
            at,
            snap: Some(SnapKind::Center),
            ..
        }) => assert!(
            at.distance(DVec3::new(0.0, 0.0, 15.0)) < 1e-6,
            "falsche Mitte: {at:?}"
        ),
        other => panic!("kein Mittelpunkt: {other:?}"),
    }
}

/// Ohne Schnitt fängt Strg von oben die obere Kreismitte, nicht die untere.
#[test]
fn without_section_ctrl_snaps_the_top_centre() {
    let mut s = tube();
    look_straight_down(&mut s);
    match ctrl_point_near_centre(&s) {
        Some(MeasureTarget::Point {
            at,
            snap: Some(SnapKind::Center),
            ..
        }) => assert!(
            at.distance(DVec3::new(0.0, 0.0, 20.0)) < 1e-6,
            "falsche Mitte: {at:?}"
        ),
        other => panic!("kein Mittelpunkt: {other:?}"),
    }
}
