//! Benutzerkoordinatensystem (TP 7 Etappe 3) in der Bedienung von TP 8 Etappe 3 (Spec §7, §8):
//! Sperre („Auswählbar/Nicht auswählbar“) mit den Kindern, Isolieren, „Auswahl invertieren“,
//! „In Fenster/Zeitachse suchen“ und „Löschen“ bleiben wie bei der übrigen Konstruktionsgeometrie.
//! Nicht gegen Fusion gemessen (offene-punkte.md, Prüfpunkt Handtest).

use glam::{Vec2, Vec3};
use planora_app::find_in::{self, FindIn};
use planora_app::plane_dialog::PlaneClick;
use planora_app::select_filter::SelectFilter;
use planora_app::select_tools;
use planora_app::state::{AppState, StandardPlane};
use planora_app::window_select::{self, Region};
use planora_feature::planes::{PlaneBase, PlaneDef, PointRef, StdAxis};
use planora_feature::points::{PointDef, PointFeature};
use planora_feature::{CameraMode, FeatureId, FeatureKind, Formulas, SnapRef, UcsFeature, UcsPart};
use planora_math::DVec3;
use planora_render::{OrbitCamera, Pick};

const VIEW: Vec2 = Vec2::new(1920.0, 1080.0);
/// Ursprung des BKS der Szene.
const AT: DVec3 = DVec3::new(30.0, 20.0, 10.0);

fn look(s: &mut AppState) {
    s.set_camera_mode(CameraMode::Perspective);
    *s.camera_mut() = OrbitCamera::from_yaw_pitch(
        Vec3::new(20.0, 15.0, 5.0),
        220.0,
        OrbitCamera::DEFAULT_YAW,
        OrbitCamera::DEFAULT_PITCH,
    );
    s.camera_mut()
        .look_along(Vec3::new(0.6, -0.8, 0.9), Vec3::Z);
    s.camera_mut().set_viewport(VIEW.x, VIEW.y);
}

fn add(s: &mut AppState, kind: FeatureKind) -> FeatureId {
    let id = s.add_feature_with(None, kind, Formulas::new()).unwrap();
    s.selected_feature = None;
    id
}

/// Ausgeblendeter Konstruktionspunkt bei `p` (über drei ausgeblendete Versatzebenen).
fn point_at(s: &mut AppState, p: DVec3) -> FeatureId {
    let mut plane = |base, distance| {
        let id = s
            .add_plane(PlaneDef::Offset {
                base: PlaneBase::Standard(base),
                distance,
                to: None,
            })
            .unwrap();
        s.set_feature_hidden(id, true);
        PlaneBase::Plane(id)
    };
    let planes = [
        plane(StandardPlane::XY, p.z),
        plane(StandardPlane::YZ, p.x),
        plane(StandardPlane::XZ, -p.y),
    ];
    let id = add(
        s,
        FeatureKind::Point(PointFeature {
            def: PointDef::ThreePlanes(planes),
        }),
    );
    s.set_feature_hidden(id, true);
    id
}

/// BKS bei [`AT`]; Kinder nach `parts` eingeblendet.
fn ucs(s: &mut AppState, parts: bool) -> FeatureId {
    let p = point_at(s, AT);
    let u = add(
        s,
        FeatureKind::Ucs(UcsFeature::new(SnapRef::Point(PointRef::Construction(p)))),
    );
    for part in UcsPart::ALL {
        s.set_ucs_part_shown(u, part, parts);
    }
    s.set_selection(None);
    s.selected_feature = None;
    s.selected_body = None;
    u
}

fn scene(parts: bool) -> (AppState, FeatureId) {
    planora_i18n::set_global(planora_i18n::german());
    let mut s = AppState::new();
    let u = ucs(&mut s, parts);
    look(&mut s);
    (s, u)
}

fn screen(s: &AppState, p: DVec3) -> Vec2 {
    s.camera().project(p.as_vec3(), VIEW).expect("im Bild")
}

fn click_at(s: &AppState, p: DVec3) -> Option<PlaneClick> {
    s.view_click_at(screen(s, p), VIEW)
}

fn window_at(s: &AppState, p: DVec3) -> Vec<Pick> {
    let c = screen(s, p);
    let region = Region::Rect {
        a: c + Vec2::splat(25.0),
        b: c - Vec2::splat(25.0),
    };
    window_select::find(s, s.camera(), VIEW, &region, &SelectFilter::default())
}

fn is_ucs(p: &Pick) -> bool {
    matches!(p, Pick::Ucs(_) | Pick::UcsPart(..))
}

#[test]
fn a_locked_ucs_and_its_children_are_transparent_for_picks() {
    // Ohne Kinder trifft der Klick das Dreibein.
    let (mut s, u) = scene(false);
    assert_eq!(click_at(&s, AT), Some(PlaneClick::View(Pick::Ucs(u))));
    assert!(window_at(&s, AT).contains(&Pick::Ucs(u)));
    s.toggle_selectable(&[Pick::Ucs(u)]);
    assert!(s.is_feature_locked(u));
    assert!(s.document.visibility().locked.features.contains(&u));
    assert!(s.is_pick_locked(&Pick::Ucs(u)));
    for part in UcsPart::ALL {
        assert!(s.is_pick_locked(&Pick::UcsPart(u, part)), "{part:?}");
    }
    assert_ne!(click_at(&s, AT), Some(PlaneClick::View(Pick::Ucs(u))));
    assert!(!window_at(&s, AT).iter().any(is_ucs));
    // Mit eingeblendeten Kindern ebenso: kein Kind, kein Dreibein.
    for part in UcsPart::ALL {
        s.set_ucs_part_shown(u, part, true);
    }
    assert!(!window_at(&s, AT).iter().any(is_ucs));
    assert!(
        !matches!(click_at(&s, AT), Some(PlaneClick::View(p)) if is_ucs(&p)),
        "{:?}",
        click_at(&s, AT)
    );
    // Entsperrt: wieder wählbar, das Kind am Ursprung zuerst.
    s.toggle_selectable(&[Pick::Ucs(u)]);
    assert!(!s.is_feature_locked(u));
    assert!(window_at(&s, AT).iter().any(is_ucs));
}

#[test]
fn ucs_children_have_no_own_lock() {
    let (mut s, u) = scene(true);
    // Ein gewähltes Kind allein ist kein Ziel von „Auswählbar“ (wie eine Grundebene).
    s.selection
        .set_single(Some(Pick::UcsPart(u, UcsPart::Origin)));
    s.selected_feature = None;
    assert_eq!(s.selectable_targets(), (vec![], vec![]));
    assert_eq!(s.targets_selectable(&[], &[]), None);
    // Das BKS selbst (Klick auf das Dreibein oder im Browser) schon.
    s.selection.set_single(Some(Pick::Ucs(u)));
    assert_eq!(s.selectable_targets(), (vec![], vec![u]));
    assert_eq!(s.targets_selectable(&[], &[u]), Some(true));
    s.selection.set_single(None);
    s.selected_feature = Some(u);
    assert_eq!(s.selectable_targets(), (vec![], vec![u]));
}

#[test]
fn isolating_a_body_hides_the_ucs_with_its_children() {
    let (mut s, u) = scene(true);
    s.create_box(DVec3::splat(10.0)).unwrap();
    assert_eq!(s.ucs_markers().len(), 1);
    assert_eq!(s.ucs_origins().len(), 1);
    s.isolate(&[0]);
    assert!(s.is_feature_hidden(u), "das BKS ist wegisoliert");
    assert!(
        !s.document.visibility().features.contains(&u),
        "sein Auge bleibt"
    );
    assert!(s.ucs_markers().is_empty());
    assert!(s.ucs_origins().is_empty());
    assert!(s.ucs_axis_segments().is_empty());
    assert!(s.ucs_plane_rects().is_empty());
    assert!(!window_at(&s, AT).iter().any(is_ucs));
    s.unisolate();
    assert!(!s.is_feature_hidden(u));
    assert_eq!(s.ucs_markers().len(), 1);
    assert_eq!(s.ucs_origins().len(), 1);
}

#[test]
fn invert_counts_ucs_as_construction_geometry() {
    let (mut s, u) = scene(true);
    // Das Kind am Ursprung zuletzt gewählt: die übrige Konstruktionsgeometrie, BKS und die
    // anderen eingeblendeten Kinder eingeschlossen.
    s.selection
        .set_single(Some(Pick::UcsPart(u, UcsPart::Origin)));
    let inv = select_tools::inverted(&s);
    assert!(inv.contains(&Pick::Ucs(u)), "{inv:?}");
    assert!(inv.contains(&Pick::UcsPart(u, UcsPart::Axis(StdAxis::X))));
    assert!(inv.contains(&Pick::UcsPart(u, UcsPart::Plane(StandardPlane::XY))));
    assert!(!inv.contains(&Pick::UcsPart(u, UcsPart::Origin)));
    // Leere Auswahl: „alles Sichtbare“ ohne Konstruktionsgeometrie (gemessen), also kein BKS.
    s.selection.set_single(None);
    assert!(!select_tools::inverted(&s).iter().any(is_ucs));
    // Gesperrt: weder das BKS noch seine Kinder.
    s.toggle_selectable(&[Pick::Ucs(u)]);
    s.selection
        .set_single(Some(Pick::UcsPart(u, UcsPart::Origin)));
    assert!(!select_tools::inverted(&s).iter().any(is_ucs));
}

#[test]
fn find_in_window_and_timeline_know_the_ucs() {
    let (mut s, u) = scene(true);
    s.selection.set_single(Some(Pick::Ucs(u)));
    s.selected_feature = Some(u);
    find_in::run(&mut s, FindIn::Window, false);
    let t = s.camera().target.as_dvec3();
    assert!((t - AT).length() < 1e-3, "{t:?}");
    assert!(s.camera().distance.is_finite() && s.camera().distance > 0.0);
    // Ein Kind: Die Zeitachse findet das BKS.
    s.selection
        .set_single(Some(Pick::UcsPart(u, UcsPart::Axis(StdAxis::Z))));
    s.selected_feature = None;
    find_in::run(&mut s, FindIn::Timeline, false);
    assert_eq!(s.timeline_selection, vec![u]);
    // Die Kinderebene: eingepasst auf ihr Rechteck um den Ursprung.
    s.selection
        .set_single(Some(Pick::UcsPart(u, UcsPart::Plane(StandardPlane::XY))));
    find_in::run(&mut s, FindIn::Window, false);
    let t = s.camera().target.as_dvec3();
    assert!((t - AT).length() < 1e-3, "{t:?}");
}
