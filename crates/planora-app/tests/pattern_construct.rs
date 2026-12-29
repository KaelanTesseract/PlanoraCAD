//! Ebenen, Achsen und Punkte anordnen und spiegeln (TP 12 Etappe 2): Fenster, Vorschau, Zeilen im
//! Browser, Auge, Name, Sperre, Isolieren, Löschen und Skizzen auf Kopien.

mod common;

use common::window_rig::*;
use egui::Key;
use planora_app::browser;
use planora_app::command_catalog;
use planora_app::construct_object::ConstructKind;
use planora_app::create_dialog::CreateDialog;
use planora_app::keymap::Action;
use planora_app::mirror_dialog::{MirrorForm, MirrorSlot};
use planora_app::pattern_dialog::{ObjectType, PatternForm, PatternSlot};
use planora_app::plane_dialog::PlaneClick;
use planora_app::sketch_kinds::ToolKind;
use planora_app::spun_profile_dialog::SpunField;
use planora_app::state::IncludePick;
use planora_app::surface_project_dialog::{self as spd, SurfaceDialog};
use planora_feature::pattern::construct::ConstructionRef;
use planora_feature::planes::{PlaneBase, PlaneDef, PlaneFeature};
use planora_feature::{
    AxisDef, AxisFeature, FeatureId, FeatureKind, FeatureStatus, FieldKey, PlaneId, SketchPlane,
    StandardPlane,
};
use planora_i18n::tr;
use planora_math::DVec3;
use planora_render::{EdgeRef, Pick};

const FOLDER: &str = "Konstruktion";

fn plane(rig: &mut Rig, distance: f64) -> FeatureId {
    let def = PlaneDef::Offset {
        base: PlaneBase::Standard(StandardPlane::YZ),
        distance,
        to: None,
    };
    let kind = FeatureKind::Plane(PlaneFeature::new(def));
    rig.st().add_feature(None, kind).unwrap()
}

fn form(rig: &mut Rig) -> &mut PatternForm {
    let tab = rig.tab();
    if let Some(CreateDialog::Pattern(f)) = tab.dialog.as_mut() {
        return f;
    }
    let d = tab.feature_dialog.as_mut().expect("Fenster offen");
    d.pattern_form_mut().expect("Anordnung")
}

fn mirror(rig: &mut Rig) -> &mut MirrorForm {
    match rig.tab().dialog.as_mut() {
        Some(CreateDialog::Mirror(f)) => f,
        _ => panic!("Spiegeln offen"),
    }
}

fn click(rig: &mut Rig, click: PlaneClick) {
    rig.st().plane_pick.as_mut().expect("wählt").clicked = Some(click);
    rig.settle();
}

/// Eine Kante des Quaders in X.
fn x_edge(rig: &mut Rig) -> PlaneClick {
    let solid = &rig.st().bodies[0].solid;
    let along = solid.edges.iter().find(|(_, e)| {
        let ends = [e.start, e.end].map(|v| solid.vertices.get(v).unwrap().point);
        (ends[1] - ends[0]).normalize().x.abs() > 0.999
    });
    let edge = along.expect("Kante").0;
    PlaneClick::View(Pick::Edge(EdgeRef { body: 0, edge }))
}

/// Quader, „Ebene 1“ bei x = 10 und das Fenster mit dieser Ebene, drei Exemplaren und 20 mm.
fn open() -> (Rig, FeatureId) {
    let (mut rig, _) = box_rig();
    let p = plane(&mut rig, 10.0);
    run_action(&mut rig, Action::PatternRect);
    form(&mut rig).set_object_type(ObjectType::Construction);
    rig.settle();
    click(&mut rig, PlaneClick::View(Pick::Plane(p)));
    let x = x_edge(&mut rig);
    click(&mut rig, x);
    let f = form(&mut rig);
    f.set_text(FieldKey::Anzahl1, "3");
    f.set_text(FieldKey::Abstand1, "20");
    (rig, p)
}

/// Fertig: „Ebene 1“ und die Kopien „Ebene 2“ und „Ebene 3“.
fn made() -> (Rig, FeatureId, [FeatureId; 2]) {
    let (mut rig, p) = open();
    wait_ready(&mut rig);
    rig.press(Key::Enter);
    let f = rig.st().document.features().last().unwrap();
    assert_eq!(f.status, FeatureStatus::Ok);
    let copies: Vec<_> = rig
        .st()
        .document
        .construction_copies()
        .map(|c| c.id)
        .collect();
    (rig, p, copies.try_into().expect("zwei Kopien"))
}

fn names(rig: &mut Rig) -> Vec<String> {
    let objects = rig.st().construct_objects();
    objects.into_iter().map(|o| o.name).collect()
}

fn xs(rig: &mut Rig) -> Vec<f64> {
    let rects = rig.st().plane_rects();
    let mut xs: Vec<f64> = rects
        .iter()
        .map(|(_, r)| (r.frame.origin.x * 1e6).round() / 1e6)
        .collect();
    xs.sort_by(f64::total_cmp);
    xs
}

#[test]
fn a_plane_becomes_three_rows() {
    let (mut rig, p) = open();
    let source = form(&mut rig).construction().cloned();
    assert_eq!(source, Some(ConstructionRef::Plane(PlaneBase::Plane(p))));
    wait_ready(&mut rig);
    let preview = rig.st().previewed_planes();
    assert_eq!(preview.len(), 2, "die Vorschau zeigt beide Kopien");
    let half = rig.st().plane_rect(p).unwrap().half;
    assert_eq!(preview[0].half, half);
    let steps = rig.tab().history().undo_len();
    rig.press(Key::Enter);
    assert!(rig.tab().dialog.is_none());
    assert_eq!(rig.tab().history().undo_len(), steps + 1);
    assert_eq!(names(&mut rig), ["Ebene 1", "Ebene 2", "Ebene 3"]);
    let all_x = xs(&mut rig);
    assert_eq!(all_x.len(), 3);
    assert!(
        all_x == [10.0, 30.0, 50.0] || all_x == [-30.0, -10.0, 10.0],
        "{all_x:?}"
    );
    assert!(rig.st().previewed_planes().is_empty());
    let seen = rig.settle();
    for name in ["Ebene 1", "Ebene 2", "Ebene 3"] {
        assert!(has(&seen, name), "{name}: {}", all(&seen));
    }
    // Eine neue Ebene bekommt den nächsten freien Namen.
    let next = plane(&mut rig, 77.0);
    assert_eq!(rig.st().document.feature(next).unwrap().name, "Ebene 4");
}

#[test]
fn a_copy_is_chosen_hidden_renamed_and_carries_a_sketch() {
    let (mut rig, _, [a, b]) = made();
    rig.click_text(FOLDER, "Ebene 2");
    assert_eq!(rig.st().selected_feature, Some(a));
    assert_eq!(rig.st().selected_plane(), Some(a));

    rig.st().set_feature_hidden(a, true);
    assert_eq!(xs(&mut rig).len(), 2);
    assert!(rig.st().own_feature_hidden(a) && !rig.st().own_feature_hidden(b));
    rig.st().set_feature_hidden(a, false);

    rig.st().rename_draft = Some((b, "Anschlag".into()));
    browser::apply_rename(rig.st()).unwrap();
    assert_eq!(names(&mut rig), ["Ebene 1", "Ebene 2", "Anschlag"]);

    let sketch = rig.st().new_sketch_on_plane(b).unwrap();
    let st = rig.st();
    assert_eq!(
        st.document.feature(sketch).unwrap().status,
        FeatureStatus::Ok
    );
    let origin = st.document.sketch_of(sketch).unwrap().frame().origin;
    let wanted = st.document.plane_frame(b).unwrap().origin;
    assert!((origin - wanted).length() < 1e-9);
}

#[test]
fn deleting_a_copy_explains_where_it_belongs() {
    let (mut rig, _, [a, _]) = made();
    let steps = rig.st().document.features().len();
    rig.st().selected_feature = Some(a);
    run_action(&mut rig, Action::DeleteSelection);
    assert_eq!(rig.st().document.features().len(), steps);
    assert_eq!(rig.st().document.construction_copies().count(), 2);
    let info = rig.st().info.as_ref().map(|i| format!("{i:?}"));
    let info = info.unwrap_or_default();
    assert!(info.contains("Rechteckige Anordnung 1"), "{info}");
}

#[test]
fn isolating_and_locking_cover_the_copies() {
    let (mut rig, _, [a, b]) = made();
    rig.st().isolate(&[0]);
    assert!(xs(&mut rig).is_empty());
    rig.st().unisolate();
    assert_eq!(xs(&mut rig).len(), 3);
    rig.st().toggle_selectable(&[Pick::Plane(a)]);
    assert!(rig.st().is_feature_locked(a) && !rig.st().is_feature_locked(b));
}

#[test]
fn editing_shows_the_state_before_and_cancel_restores_it() {
    let (mut rig, _, [a, _]) = made();
    rig.st().new_sketch_on_plane(a).unwrap();
    rig.settle();
    browser::open_editor(rig.st(), a.owner());
    wait_ready(&mut rig);
    assert_eq!(xs(&mut rig).len(), 1, "nur das Vorbild");
    assert_eq!(rig.st().previewed_planes().len(), 2);
    form(&mut rig).set_text(FieldKey::Anzahl1, "4");
    wait_ready(&mut rig);
    assert_eq!(rig.st().previewed_planes().len(), 3);
    rig.press(Key::Escape);
    assert_eq!(xs(&mut rig).len(), 3);
}

#[test]
fn the_object_type_empties_the_choice() {
    let (mut rig, _) = box_rig();
    rig.st().selection.add(Pick::Body(0));
    run_action(&mut rig, Action::PatternRect);
    assert_eq!(form(&mut rig).objects().len(), 1);
    form(&mut rig).set_object_type(ObjectType::Construction);
    let f = form(&mut rig);
    assert!(f.objects().is_empty() && f.construction().is_none());
    // Auch eine Grundebene lässt sich anordnen.
    rig.settle();
    click(&mut rig, PlaneClick::Standard(StandardPlane::YZ));
    let origin = ConstructionRef::Plane(PlaneBase::Standard(StandardPlane::YZ));
    assert_eq!(form(&mut rig).construction(), Some(&origin));
    form(&mut rig).set_object_type(ObjectType::Bodies);
    assert!(form(&mut rig).construction().is_none());
}

#[test]
fn an_axis_is_mirrored() {
    let (mut rig, _) = box_rig();
    let p = PlaneBase::Plane(plane(&mut rig, 10.0));
    let def = AxisDef::TwoPlanes(PlaneBase::Standard(StandardPlane::XZ), p);
    let kind = FeatureKind::Axis(AxisFeature { def });
    let axis = rig.st().add_feature(None, kind).unwrap();
    run_action(&mut rig, Action::MirrorBodies);
    mirror(&mut rig).set_object_type(ObjectType::Construction);
    rig.settle();
    let seen = rig.settle();
    assert!(!has(&seen, "Operation"), "{}", all(&seen));
    click(&mut rig, PlaneClick::View(Pick::Axis(axis)));
    click(&mut rig, PlaneClick::Standard(StandardPlane::YZ));
    wait_ready(&mut rig);
    assert_eq!(rig.st().previewed_axes().len(), 1);
    rig.press(Key::Enter);
    let objects = rig.st().construct_objects();
    let copy = objects.last().unwrap();
    assert_eq!(
        (copy.kind, copy.name.as_str()),
        (ConstructKind::Axis, "Achse 2")
    );
    let line = rig.st().document.axis_line(copy.id).unwrap();
    assert!((line.point.x + 10.0).abs() < 1e-9 && line.dir.cross(DVec3::Z).length() < 1e-9);
    assert_eq!(rig.st().axis_segments().len(), 2);
}

/// Beim Bearbeiten eines späteren Schritts steht das Muster davor: Seine Kopien sind wählbar. Vor
/// dem Muster gibt es sie noch nicht.
#[test]
fn a_later_plane_can_move_onto_a_copy_while_editing() {
    let (mut rig, first, [a, _]) = made();
    let later = plane(&mut rig, 55.0);
    let base = |rig: &mut Rig, id| match &rig.st().document.feature(id).unwrap().kind {
        FeatureKind::Plane(p) => p.def.clone(),
        k => panic!("{k:?}"),
    };
    browser::open_editor(rig.st(), later);
    rig.settle();
    click(&mut rig, PlaneClick::View(Pick::Plane(a)));
    rig.press(Key::Enter);
    let on = |d: &PlaneDef, id| matches!(d, PlaneDef::Offset { base: PlaneBase::Plane(b), .. } if *b == id);
    let now = base(&mut rig, later);
    assert!(on(&now, a), "{now:?}");

    browser::open_editor(rig.st(), first);
    rig.settle();
    click(&mut rig, PlaneClick::View(Pick::Plane(a)));
    rig.press(Key::Enter);
    let now = base(&mut rig, first);
    assert!(!on(&now, a), "kein Kreis: {now:?}");
}

/// Eine Skizze nach dem Muster bezieht eine Ebenenkopie ein, das Drehprofil eine Achskopie.
#[test]
fn a_later_sketch_uses_the_copies() {
    let (mut rig, p, [a, _]) = made();
    let def = AxisDef::TwoPlanes(PlaneBase::Standard(StandardPlane::XZ), PlaneBase::Plane(p));
    let kind = FeatureKind::Axis(AxisFeature { def });
    let axis = rig.st().add_feature(None, kind).unwrap();
    run_action(&mut rig, Action::MirrorBodies);
    mirror(&mut rig).set_object_type(ObjectType::Construction);
    rig.settle();
    click(&mut rig, PlaneClick::View(Pick::Axis(axis)));
    click(&mut rig, PlaneClick::Standard(StandardPlane::YZ));
    wait_ready(&mut rig);
    rig.press(Key::Enter);
    let axis = rig.st().construct_objects().last().unwrap().id;

    let s = rig.st();
    let sk = s
        .add_sketch(SketchPlane::Standard(StandardPlane::XY))
        .unwrap();
    s.open_sketch(sk).unwrap();
    s.observe_sketch(false);
    s.include_into_sketch(IncludePick::Plane(PlaneId::Feature(a)))
        .unwrap();
    s.observe_sketch(false);
    let (se, sketch) = s.session_sketch_mut().unwrap();
    se.choose_kind(sketch, ToolKind::SpunProfile);
    spd::sync(s);
    let Some(SurfaceDialog::Spun(d)) = s.surface_dialog.as_mut() else {
        panic!("Drehprofil offen");
    };
    d.focus = SpunField::Axis;
    assert!(spd::deliver(s, IncludePick::ConstructionAxis(axis)));
}

/// Das Eigenschaftenfeld kennt die gewählte Kopie und nennt die Ebene einer Skizze darauf.
#[test]
fn the_properties_know_the_copies() {
    let (mut rig, _, [a, _]) = made();
    rig.click_text(FOLDER, "Ebene 2");
    let seen = rig.settle();
    let step = rig.st().document.feature(a.owner()).unwrap().name.clone();
    for text in ["Gehört zu", step.as_str()] {
        assert!(has(&seen, text), "{text}: {}", all(&seen));
    }
    assert!(!has(&seen, "Nichts ausgewählt."), "{}", all(&seen));

    let sk = rig.st().new_sketch_on_plane(a).unwrap();
    let kind = rig.st().document.feature(sk).unwrap().kind.clone();
    let rows = planora_app::properties::parameter_rows(rig.st(), &kind);
    assert!(rows.iter().any(|(_, v)| v == "Ebene 2"), "{rows:?}");
}

/// Wird aus der Ebene eine Achse, heißen auch die Kopien neu; bei derselben Art bleiben die Namen.
#[test]
fn another_kind_of_object_renames_the_copies() {
    let (mut rig, _) = box_rig();
    let p = plane(&mut rig, 10.0);
    let other = plane(&mut rig, 12.0);
    let def = AxisDef::TwoPlanes(PlaneBase::Standard(StandardPlane::XZ), PlaneBase::Plane(p));
    let kind = FeatureKind::Axis(AxisFeature { def });
    let axis = rig.st().add_feature(None, kind).unwrap();
    run_action(&mut rig, Action::MirrorBodies);
    mirror(&mut rig).set_object_type(ObjectType::Construction);
    rig.settle();
    click(&mut rig, PlaneClick::View(Pick::Plane(p)));
    click(&mut rig, PlaneClick::Standard(StandardPlane::YZ));
    wait_ready(&mut rig);
    rig.press(Key::Enter);
    let copy = rig.st().document.construction_copies().next().unwrap().id;
    rig.st().rename_feature(copy, "Anschlag").unwrap();

    let mut change = |to: PlaneClick| {
        browser::open_editor(rig.st(), copy.owner());
        rig.settle();
        let d = rig.tab().feature_dialog.as_mut().expect("Fenster offen");
        let f = d.mirror_form_mut().expect("Spiegeln");
        f.activate(MirrorSlot::Objects);
        rig.settle();
        click(&mut rig, to);
        wait_ready(&mut rig);
        rig.press(Key::Enter);
        rig.st().document.object_name(copy).to_string()
    };
    assert_eq!(change(PlaneClick::View(Pick::Plane(other))), "Anschlag");
    assert_eq!(change(PlaneClick::View(Pick::Axis(axis))), "Achse 2");
}

/// Handtest 2026-12-27: Ohne Körper waren die Befehle gesperrt, obwohl Ebenen, Achsen und Punkte
/// auch dann angeordnet und gespiegelt werden können.
#[test]
fn without_a_body_the_windows_offer_construction() {
    let actions = [
        Action::PatternRect,
        Action::PatternCircle,
        Action::PatternPath,
        Action::MirrorBodies,
    ];
    for a in actions {
        let mut rig = Rig::new(ws());
        assert_eq!(
            command_catalog::availability(rig.app.ws(), a),
            Ok(()),
            "{a:?}"
        );
        run_action(&mut rig, a);
        let kind = match a {
            Action::MirrorBodies => mirror(&mut rig).object_type(),
            _ => form(&mut rig).object_type(),
        };
        assert_eq!(kind, ObjectType::Construction, "{a:?}");
    }
}

/// Handtest 2026-12-27: Die Wahl über einen Knopf führt wie ein Klick in der Ansicht ins nächste
/// Feld; die Knöpfe für Grundebene und Ursprung heißen verschieden.
#[test]
fn a_button_choice_moves_on_to_the_next_field() {
    let (mut rig, _) = box_rig();
    run_action(&mut rig, Action::PatternPath);
    let title = tr!("pattern-title");
    form(&mut rig).set_object_type(ObjectType::Construction);
    rig.settle();
    assert_eq!(form(&mut rig).active(), PatternSlot::Objects);
    rig.click_text(&title, &tr!("plane-value-origin"));
    rig.settle();
    assert!(form(&mut rig).construction().is_some());
    assert_eq!(form(&mut rig).active(), PatternSlot::Axes);

    let (mut rig, _) = box_rig();
    run_action(&mut rig, Action::MirrorBodies);
    let title = tr!("feature-label-mirror");
    mirror(&mut rig).set_object_type(ObjectType::Construction);
    rig.settle();
    rig.click_text(&title, &tr!("plane-slot-plane"));
    rig.click_text(&title, "XZ-Ebene");
    rig.settle();
    let xz = ConstructionRef::Plane(PlaneBase::Standard(StandardPlane::XZ));
    assert_eq!(mirror(&mut rig).construction(), Some(&xz));
    assert_eq!(mirror(&mut rig).active(), MirrorSlot::Plane);
}

/// M-D4: „In Browser suchen“ an der Anordnung einer Ebene öffnet den Ordner „Konstruktion“,
/// nicht „Körper“.
#[test]
fn find_in_browser_opens_the_construction_folder_for_plane_copies() {
    use planora_app::browser::Folder;
    let (mut rig, _, _) = made();
    let pattern = rig.st().document.features().last().unwrap().id;
    let s = rig.st();
    s.tree_folders.set_open(Folder::Construction, false);
    s.tree_folders.set_open(Folder::Bodies, false);
    planora_app::history_bar::reveal_in_browser(s, &[pattern]);
    assert!(s.tree_folders.is_open(Folder::Construction));
    assert!(!s.tree_folders.is_open(Folder::Bodies));
    assert_eq!(s.tree_reveal, Some(pattern));
}
