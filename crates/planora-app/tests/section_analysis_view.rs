//! Querschnittanalyse 10c, Task 5: Die Schnittebene wird am aktuellen Stand (auch am Marker)
//! aufgelöst; ein sichtbarer Querschnitt (oder die Vorschau des offenen Fensters) schneidet
//! Anzeige und Anklicken überall, auch zusammen mit Slice und während anderer Befehle.
//!
//! Prüfkörper ist ein Quader 40 × 20 × 10 im Ursprung (z 0..10).

mod common;

use glam::{Vec2, Vec3};
use planora_app::feature_dialog::FeatureDialog;
use planora_app::history_bar;
use planora_app::measure_target::{MeasureFilter, MeasureTarget, Mods, measure_pick};
use planora_app::section_analysis::{SectionLive, SectionStatus};
use planora_app::sketch_view;
use planora_app::state::{AppState, PickFilter, StandardPlane};
use planora_app::viewport::stroke_view;
use planora_app::workspace::Workspace;
use planora_feature::planes::{PlaneBase, PlaneDef};
use planora_feature::{FeatureId, FeatureKind, SectionDef, SketchPlane};
use planora_math::{DVec2, DVec3};
use planora_project::config::Config;
use planora_project::library::Library;
use planora_render::Pick;

const VIEW: Vec2 = Vec2::new(1920.0, 1080.0);
const SCREEN: egui::Rect =
    egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1920.0, 1080.0));

fn with_box() -> AppState {
    let mut s = AppState::new();
    s.camera_mut().set_viewport(VIEW.x, VIEW.y);
    s.create_box(DVec3::new(40.0, 20.0, 10.0)).unwrap();
    s
}

/// Verweis auf die Fläche des Körpers `body`, deren Normale nach `dir` zeigt.
fn face_towards(s: &AppState, body: usize, dir: DVec3) -> planora_feature::FaceRef {
    let solid = &s.bodies[body].solid;
    let (id, _) = solid
        .faces
        .iter()
        .find(|(f, _)| {
            planora_sketch::plane_of_face(solid, *f).is_some_and(|fr| fr.z.dot(dir) > 0.999)
        })
        .expect("Fläche fehlt");
    planora_feature::FaceRef::from_face(solid, id, &s.kernel.tolerance).unwrap()
}

fn std_section(plane: StandardPlane, offset: f64) -> SectionDef {
    SectionDef {
        offset_mm: offset,
        ..SectionDef::new(PlaneBase::Standard(plane))
    }
}

/// Punkte im Inneren und auf dem Rand des Quaders (Raster 5 mm).
fn box_points() -> Vec<DVec3> {
    let mut out = Vec::new();
    for i in 0..=8 {
        for j in 0..=4 {
            for k in 0..=2 {
                out.push(DVec3::new(
                    f64::from(i) * 5.0,
                    f64::from(j) * 5.0,
                    f64::from(k) * 5.0,
                ));
            }
        }
    }
    out
}

/// Bildschirmort eines Weltpunkts in der Ansicht `VIEW`.
fn screen_of(s: &AppState, p: DVec3) -> Vec2 {
    let clip = s.camera().view_proj() * p.as_vec3().extend(1.0);
    let ndc = clip.truncate() / clip.w;
    Vec2::new((ndc.x + 1.0) * 0.5 * VIEW.x, (1.0 - ndc.y) * 0.5 * VIEW.y)
}

/// Blick fast senkrecht von oben auf die Mitte des Quaders.
fn look_from_above(s: &mut AppState) {
    s.camera_mut().target = Vec3::new(20.0, 10.0, 5.0);
    s.camera_mut().distance = 150.0;
    s.camera_mut().set_yaw(0.3);
    s.camera_mut().set_pitch(1.3);
}

#[test]
fn face_offset_zero_cuts_only_air() {
    let mut s = with_box();
    let top = face_towards(&s, 0, DVec3::Z);
    let mut def = SectionDef::new(PlaneBase::Face(top));
    let id = s.document.add_section(def.clone());
    assert_ne!(id, 0);
    let active = s.active_section().expect("Deckfläche ist gültig");
    assert_eq!(active.id, Some(id));
    assert!((active.frame.origin.z - 10.0).abs() < 1e-9);
    let cuts = s.active_cuts();
    assert!(cuts.section.is_some());
    for p in box_points() {
        assert!(!cuts.cuts(p), "Abstand 0 schneidet nur Luft: {p}");
    }
    assert!(
        cuts.cuts(DVec3::new(20.0, 10.0, 11.0)),
        "Luft darüber fällt weg"
    );

    // Abstand −1: 1 mm der Oberseite fällt weg.
    def.offset_mm = -1.0;
    s.document.edit_section(id, def.clone());
    let cuts = s.active_cuts();
    assert!(cuts.cuts(DVec3::new(20.0, 10.0, 9.5)));
    assert!(cuts.cuts(DVec3::new(0.0, 0.0, 10.0)));
    assert!(!cuts.cuts(DVec3::new(20.0, 10.0, 8.5)));
    assert!(!cuts.cuts(DVec3::new(20.0, 10.0, 0.0)));

    // Umkehren: alles darunter fällt weg.
    def.flipped = true;
    s.document.edit_section(id, def);
    let cuts = s.active_cuts();
    assert!(!cuts.cuts(DVec3::new(20.0, 10.0, 9.5)));
    assert!(cuts.cuts(DVec3::new(20.0, 10.0, 8.5)));
    assert!(cuts.cuts(DVec3::new(20.0, 10.0, 0.0)));
}

#[test]
fn rotated_section_hides_the_normal_side() {
    let mut s = with_box();
    let mut def = SectionDef {
        angle_deg: 30.0,
        ..std_section(StandardPlane::XY, 5.0)
    };
    let id = s.document.add_section(def.clone());
    let a = s.active_section().unwrap();
    // XY dreht um X: Die Normale kippt von +Z nach −Y.
    let n = DVec3::new(0.0, -30f64.to_radians().sin(), 30f64.to_radians().cos());
    assert!(a.hidden.distance(n) < 1e-9, "{}", a.hidden);
    assert!(a.frame.origin.distance(DVec3::new(0.0, 0.0, 5.0)) < 1e-9);
    let mid = DVec3::new(20.0, 0.0, 5.0); // auf der Drehachse
    let cuts = s.active_cuts();
    assert!(cuts.cuts(mid + n * 2.0));
    assert!(!cuts.cuts(mid - n * 2.0));
    // Ein Punkt über der ungedrehten Ebene, aber unter der gedrehten bleibt.
    let p = DVec3::new(20.0, 18.0, 7.0);
    assert!(n.dot(p - DVec3::new(0.0, 0.0, 5.0)) < 0.0);
    assert!(!cuts.cuts(p));

    def.flipped = true;
    s.document.edit_section(id, def);
    let a = s.active_section().unwrap();
    assert!(a.hidden.distance(-n) < 1e-9);
    let cuts = s.active_cuts();
    assert!(!cuts.cuts(mid + n * 2.0));
    assert!(cuts.cuts(mid - n * 2.0));
}

#[test]
fn hidden_side_is_not_pickable() {
    let mut s = with_box();
    look_from_above(&mut s);
    let center = screen_of(&s, DVec3::new(20.0, 10.0, 10.0));
    let (_, top, at) = s.face_point_under(center, VIEW).unwrap();
    assert!(
        (at.z - 10.0).abs() < 1e-3,
        "ohne Schnitt die Deckfläche: {at}"
    );

    // Etwas schräger, damit Kanten und Ecken der Oberseite frei liegen.
    s.camera_mut().set_pitch(0.6);
    s.camera_mut().set_yaw(-0.5);
    let edge_at = screen_of(&s, DVec3::new(20.0, 0.0, 10.0));
    let corner_at = screen_of(&s, DVec3::new(40.0, 0.0, 10.0));
    let Some(edge) = s.pick_with(edge_at, VIEW, PickFilter::EDGES) else {
        panic!("ohne Schnitt die obere Kante");
    };
    assert!(matches!(edge, Pick::Edge(_)));
    let Some(corner) = s.pick_with(corner_at, VIEW, PickFilter::VERTICES) else {
        panic!("ohne Schnitt die Ecke");
    };
    assert!(matches!(corner, Pick::Vertex { .. }));
    let selected = s.pick_with(edge_at, VIEW, PickFilter::SELECT);
    assert_eq!(selected, Some(edge));
    let measured = measure_pick(
        &s,
        edge_at,
        VIEW,
        MeasureFilter::FaceEdgeVertex,
        false,
        Mods::default(),
    );
    assert!(
        matches!(measured, Some(MeasureTarget::Edge(_))),
        "{measured:?}"
    );

    // Querschnitt XY bei z = 5: die obere Hälfte fällt weg.
    s.document.add_section(std_section(StandardPlane::XY, 5.0));
    assert_ne!(s.pick_with(edge_at, VIEW, PickFilter::EDGES), Some(edge));
    assert_ne!(
        s.pick_with(corner_at, VIEW, PickFilter::VERTICES),
        Some(corner)
    );
    assert_ne!(s.pick_with(edge_at, VIEW, PickFilter::SELECT), Some(edge));
    assert_ne!(
        measure_pick(
            &s,
            edge_at,
            VIEW,
            MeasureFilter::FaceEdgeVertex,
            false,
            Mods::default()
        ),
        measured
    );

    look_from_above(&mut s);
    let center = screen_of(&s, DVec3::new(20.0, 10.0, 10.0));
    let (_, below, at) = s
        .face_point_under(center, VIEW)
        .expect("trifft unter der Ebene");
    assert!(at.z < 5.0 + 1e-3, "Treffer unter der Schnittebene: {at}");
    assert_ne!(below, top);
    let Some(Pick::Face(f)) = s.pick_with(center, VIEW, PickFilter::GEOMETRY) else {
        panic!("Fläche erwartet");
    };
    assert_eq!(f.face, below);
}

#[test]
fn section_and_slice_both_cut() {
    let mut s = with_box();
    let plane = s
        .add_plane(PlaneDef::Offset {
            base: PlaneBase::Standard(StandardPlane::XY),
            distance: 5.0,
            to: None,
        })
        .unwrap();
    let sk = s.add_sketch(SketchPlane::OnPlane(plane)).unwrap();
    let mut d = s.document.sketch_display(sk);
    d.slice = true;
    s.document.set_sketch_display(sk, d);
    s.open_sketch(sk).unwrap();
    look_from_above(&mut s);
    // Querschnitt YZ bei x = 20: x > 20 fällt weg; Slice nimmt z > 5 (Kameraseite).
    s.document.add_section(std_section(StandardPlane::YZ, 20.0));
    let cuts = s.active_cuts();
    assert!(cuts.slice.is_some() && cuts.section.is_some());
    assert!(cuts.cuts(DVec3::new(30.0, 10.0, 3.0)), "Querschnitt");
    assert!(cuts.cuts(DVec3::new(10.0, 10.0, 8.0)), "Slice");
    assert!(!cuts.cuts(DVec3::new(10.0, 10.0, 3.0)), "beide lassen es");
    // Anklicken folgt beiden: von oben links unten der Boden, rechts nichts Sichtbares darüber.
    let left = screen_of(&s, DVec3::new(10.0, 10.0, 10.0));
    let (_, _, at) = s.face_point_under(left, VIEW).unwrap();
    assert!(at.z < 5.0 + 1e-3 && at.x < 20.0 + 1e-3, "{at}");
}

#[test]
fn live_preview_goes_before_document_section() {
    let mut s = with_box();
    let id = s.document.add_section(std_section(StandardPlane::XY, 5.0));
    s.section_live = Some(SectionLive {
        def: std_section(StandardPlane::XY, 2.0),
    });
    let a = s.active_section().unwrap();
    assert_eq!(a.id, None, "Vorschau des Fensters");
    assert!((a.frame.origin.z - 2.0).abs() < 1e-9);
    assert!(s.active_cuts().cuts(DVec3::new(20.0, 10.0, 3.0)));
    s.section_live = None;
    let a = s.active_section().unwrap();
    assert_eq!(a.id, Some(id));
    assert!(!s.active_cuts().cuts(DVec3::new(20.0, 10.0, 3.0)));
    // Eine Vorschau ohne gültige Ebene schneidet nicht, auch nicht der Dokument-Querschnitt.
    s.section_live = Some(SectionLive {
        def: SectionDef::new(PlaneBase::Plane(FeatureId(9999))),
    });
    assert!(s.active_section().is_none());
    assert!(s.active_cuts().section.is_none());
}

#[test]
fn only_first_visible_section_is_drawn() {
    let s = with_box();
    let mut doc = s.snapshot();
    let mut d = planora_feature::Document::from_snapshot(doc.clone(), 0.05).unwrap();
    let a = d.add_section(std_section(StandardPlane::XY, 2.0));
    let b = d.add_section(std_section(StandardPlane::XY, 7.0));
    doc = d.snapshot();
    // Wie aus einer von Hand geschriebenen Datei: beide sichtbar.
    for x in &mut doc.materials.analyses {
        x.visible = true;
    }
    let s = AppState::from_snapshot(doc).unwrap();
    let visible = s
        .document
        .materials()
        .analyses
        .iter()
        .filter(|x| x.visible)
        .count();
    assert_eq!(visible, 2);
    let active = s.active_section().unwrap();
    assert_eq!(active.id, Some(a));
    assert_ne!(active.id, Some(b));
    assert!((active.frame.origin.z - 2.0).abs() < 1e-9);
}

/// Stand aus einer Datei mit drei Querschnitten (sichtbar, sichtbar, aus), so wie
/// `format_29::every_section_keeps_its_stored_visibility_on_load` sie lädt.
fn loaded_three_sections() -> planora_feature::Snapshot {
    let mut d = planora_feature::Document::new();
    d.add_feature(
        "Quader1",
        FeatureKind::Box {
            size: DVec3::new(40.0, 20.0, 10.0),
            origin: DVec3::ZERO,
        },
    )
    .unwrap();
    for z in [2.0, 5.0, 7.0] {
        d.add_section(std_section(StandardPlane::XY, z));
    }
    let mut snap = d.snapshot();
    for (a, on) in snap.materials.analyses.iter_mut().zip([true, true, false]) {
        a.visible = on;
    }
    let text = planora_project::encode_version(&snap).unwrap();
    planora_project::decode_version(&text, "x.json").unwrap()
}

#[test]
fn two_visible_after_load_cut_with_first_and_showing_another_hides_rest() {
    let root = common::temp_root("planora-sav-laden");
    let mut ws = Workspace::new(Some(Library::open(&root).unwrap()), Config::default());
    let cfg = common::temp_root("planora-sav-laden-cfg");
    std::fs::create_dir_all(&cfg).unwrap();
    ws.config_path = cfg.join("config.json");
    let tab = ws.active_tab_mut();
    // Wie beim Öffnen einer Datei: neuer Stand, neuer Verlauf.
    tab.replace_state(AppState::from_snapshot(loaded_three_sections()).unwrap());
    let vis = |t: &planora_app::workspace::DocTab| -> Vec<bool> {
        t.state
            .document
            .materials()
            .analyses
            .iter()
            .map(|a| a.visible)
            .collect()
    };
    let ids: Vec<u32> = tab
        .state
        .document
        .materials()
        .analyses
        .iter()
        .map(|a| a.id)
        .collect();
    // Geladen: beide bleiben sichtbar, geschnitten wird mit dem ersten.
    assert_eq!(vis(tab), [true, true, false]);
    assert_eq!(tab.state.active_section().unwrap().id, Some(ids[0]));
    // Den dritten einblenden: nur er ist sichtbar und schneidet.
    tab.state.document.set_analysis_visible(ids[2], true);
    tab.observe_history(false);
    assert_eq!(vis(tab), [false, false, true]);
    assert_eq!(tab.state.active_section().unwrap().id, Some(ids[2]));
    // Ein Rückgängig stellt den geladenen Stand wieder her.
    tab.undo().unwrap();
    assert_eq!(vis(tab), [true, true, false]);
    assert_eq!(tab.state.active_section().unwrap().id, Some(ids[0]));
}

#[test]
fn invalid_base_keeps_entry_and_does_not_cut() {
    let mut s = with_box();
    let feature = s.document.features()[0].id;
    let top = face_towards(&s, 0, DVec3::Z);
    let def = SectionDef {
        offset_mm: -5.0,
        ..SectionDef::new(PlaneBase::Face(top))
    };
    let id = s.document.add_section(def.clone());
    assert_eq!(s.section_status(&def), SectionStatus::Ready);
    s.delete_feature(feature).unwrap();
    assert!(matches!(
        s.section_status(&def),
        SectionStatus::InvalidBase(_)
    ));
    assert!(s.active_section().is_none());
    assert!(s.active_cuts().section.is_none());
    let kept = s.document.analysis(id).expect("Eintrag bleibt");
    assert!(kept.visible);
    assert_eq!(kept.section(), Some(&def));
}

#[test]
fn marker_back_resolves_at_marker() {
    let mut s = with_box();
    // Zweiter Quader daneben (x 50..60, z 0..30), danach der erste um 5 nach oben verschoben.
    s.add_feature(
        Some("Quader"),
        FeatureKind::Box {
            size: DVec3::new(10.0, 10.0, 30.0),
            origin: DVec3::new(50.0, 0.0, 0.0),
        },
    )
    .unwrap();
    s.move_body(0, DVec3::new(0.0, 0.0, 5.0)).unwrap();
    assert_eq!(s.document.features().len(), 3);
    let first = s
        .bodies
        .iter()
        .position(|b| b.bounds.0.x < 1.0)
        .expect("erster Quader");
    let second = 1 - first;
    let tall = SectionDef::new(PlaneBase::Face(face_towards(&s, second, DVec3::Z)));
    let moved = SectionDef::new(PlaneBase::Face(face_towards(&s, first, DVec3::Z)));
    let id = s.document.add_section(moved.clone());
    assert!((s.active_section().unwrap().frame.origin.z - 15.0).abs() < 1e-9);
    assert_eq!(s.section_status(&tall), SectionStatus::Ready);

    // Marker vor das Verschieben: Die Fläche liegt dort bei z = 10, der Schnitt folgt.
    history_bar::move_marker(&mut s, 2).unwrap();
    let a = s.active_section().unwrap();
    assert_eq!(a.id, Some(id));
    assert!((a.frame.origin.z - 10.0).abs() < 1e-9, "{}", a.frame.origin);

    // Marker vor den zweiten Quader: Dessen Fläche gibt es dort nicht.
    history_bar::move_marker(&mut s, 1).unwrap();
    assert!(matches!(
        s.section_status(&tall),
        SectionStatus::InvalidBase(_)
    ));
    s.document.edit_section(id, tall.clone());
    assert!(s.active_section().is_none());

    // Marker wieder ans Ende: gültig.
    history_bar::move_marker(&mut s, 3).unwrap();
    assert_eq!(s.section_status(&tall), SectionStatus::Ready);
    assert!((s.active_section().unwrap().frame.origin.z - 30.0).abs() < 1e-9);
}

#[test]
fn no_scene_rebuild_for_section_changes() {
    let mut s = with_box();
    s.sync_scene_styles();
    let version = s.scene_version;
    let id = s.document.add_section(std_section(StandardPlane::XY, 5.0));
    s.sync_scene_styles();
    s.document
        .edit_section(id, std_section(StandardPlane::XY, 3.0));
    s.sync_scene_styles();
    s.document.set_analysis_visible(id, false);
    s.sync_scene_styles();
    s.section_live = Some(SectionLive {
        def: std_section(StandardPlane::XY, 1.0),
    });
    assert!(s.active_section().is_some());
    s.sync_scene_styles();
    assert_eq!(
        s.scene_version, version,
        "Querschnitte bauen die Szene nicht neu"
    );
}

#[test]
fn preview_body_of_a_command_is_cut() {
    let mut s = with_box();
    // Querschnitt YZ bei x = 45: x > 45 fällt weg.
    s.document.add_section(std_section(StandardPlane::YZ, 45.0));
    let sk = s
        .add_sketch(SketchPlane::Standard(StandardPlane::XY))
        .unwrap();
    s.open_sketch(sk).unwrap();
    s.session_sketch_mut()
        .unwrap()
        .1
        .add_rectangle(DVec2::new(50.0, 0.0), DVec2::new(60.0, 10.0))
        .unwrap();
    s.close_sketch();
    let e = s.extrude_sketch(sk, 0, 2.0).unwrap();
    // Wie das offene Fenster von Extrudieren: Ändern zeigt den Körper sofort neu.
    let mut d = FeatureDialog::new(&s, e).unwrap();
    assert!(d.set_text("Höhe", "5"));
    d.apply(&mut s).unwrap();
    let body = s
        .bodies
        .iter()
        .position(|b| b.bounds.0.x > 49.0)
        .expect("Extrusion");
    // Gezeichnet über dieselbe Szene: der Körper steht darin, ganz auf der ausgeblendeten Seite.
    assert!(s.scene.bodies.iter().any(|r| r.body == body));
    let cuts = s.active_cuts();
    let (lo, hi) = s.bodies[body].bounds;
    for x in [lo.x, hi.x] {
        for y in [lo.y, hi.y] {
            for z in [lo.z, hi.z] {
                assert!(cuts.cuts(DVec3::new(x, y, z)));
            }
        }
    }
    let plane = s.active_section().unwrap().plane;
    assert!(
        !planora_render::cap_bodies(&s.scene.bodies, plane)
            .iter()
            .any(|&i| s.scene.bodies[i].body == body),
        "ganz ausgeblendet: keine Füllung"
    );
    // Nicht anklickbar.
    look_from_above(&mut s);
    let at = screen_of(&s, DVec3::new(55.0, 5.0, 5.0));
    assert_eq!(s.pick_with(at, VIEW, PickFilter::GEOMETRY), None);
}

#[test]
fn sketches_and_planes_are_not_cut() {
    let mut s = with_box();
    s.camera_mut().set_iso_view();
    s.add_plane(PlaneDef::Offset {
        base: PlaneBase::Standard(StandardPlane::XY),
        distance: 8.0,
        to: None,
    })
    .unwrap();
    let mut before = Vec::new();
    sketch_view::plane_strokes(&s, &stroke_view(s.camera(), SCREEN, 1.0), &mut before);
    assert!(!before.is_empty());
    s.document.add_section(std_section(StandardPlane::XY, 5.0));
    assert!(s.active_section().is_some());
    let mut after = Vec::new();
    sketch_view::plane_strokes(&s, &stroke_view(s.camera(), SCREEN, 1.0), &mut after);
    assert_eq!(format!("{before:?}"), format!("{after:?}"));
}

#[test]
fn closed_mesh_bodies_are_filled_open_ones_not() {
    use planora_exchange::ExchangeMesh;
    let cube = ExchangeMesh {
        positions: vec![
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [1.0, 1.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, 0.0, 1.0],
            [1.0, 0.0, 1.0],
            [1.0, 1.0, 1.0],
            [0.0, 1.0, 1.0],
        ],
        indices: vec![
            0, 2, 1, 0, 3, 2, 4, 5, 6, 4, 6, 7, 0, 1, 5, 0, 5, 4, 3, 7, 6, 3, 6, 2, 0, 4, 7, 0, 7,
            3, 1, 2, 6, 1, 6, 5,
        ],
    };
    // Geschlossen: Würfel mit zwölf Dreiecken. Offen: ohne die zwei letzten Dreiecke.
    let mut open = cube.clone();
    open.indices.truncate(open.indices.len() - 6);
    for (mesh, filled) in [(cube, true), (open, false)] {
        let mut s = with_box();
        s.import_mesh("Würfel", std::sync::Arc::new(mesh), 10.0)
            .unwrap();
        let mesh = (0..s.bodies.len()).find(|&j| s.is_mesh(j)).unwrap();
        let solid = 1 - mesh;
        let range = |j: usize| s.scene.bodies.iter().find(|r| r.body == j).unwrap();
        assert_eq!(range(mesh).cap, filled, "Netzkörper gefüllt: {filled}");
        assert!(range(solid).cap);
    }
}

#[test]
fn section_draw_follows_color_and_hatch() {
    use planora_feature::SectionColor;
    use planora_render::SectionFill;
    let mut s = with_box();
    assert!(planora_app::section_analysis::section_draw(&s).is_none());
    let id = s.document.add_section(std_section(StandardPlane::XY, 5.0));
    let draw = planora_app::section_analysis::section_draw(&s).unwrap();
    assert_eq!(draw.fill, SectionFill::FromBody);
    assert!(draw.hatch);
    assert_eq!(draw.plane, s.active_section().unwrap().plane);
    s.document.edit_section(
        id,
        SectionDef {
            color: SectionColor::Custom([255, 0, 51]),
            hatch: false,
            ..std_section(StandardPlane::XY, 5.0)
        },
    );
    let draw = planora_app::section_analysis::section_draw(&s).unwrap();
    assert_eq!(draw.fill, SectionFill::Custom([1.0, 0.0, 0.2]));
    assert!(!draw.hatch);
}
