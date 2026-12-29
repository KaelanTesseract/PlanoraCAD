//! TP 5c, Task 10: Eine Konstruktionsachse als Achse wählen: im Achsfeld von „Drehen“, bei „Ebene
//! unter Winkel“, im Drehprofil und als Zugrichtung (Entformung, Zugänglichkeit). Der Klick
//! `Pick::Axis` (Ansicht) bzw. die Zeile im Baum füllt das aktive Feld; das Feature bekommt
//! `AxisRef::Construction` bzw. `DirectionRef::ConstructionAxis`. 1920×1080, ohne Fenster.

mod common;

use common::Screen;
use egui::{Event, Modifiers, PointerButton, Pos2, Rect, pos2};
use planora_app::browser;
use planora_app::fonts;
use planora_app::plane_dialog::{
    PlaneClick, PlaneCommand, PlaneDialog, PlanePick, SlotKind, SlotValue, describe,
};
use planora_app::pull_dialog::describe_direction;
use planora_app::pull_pick::{self, PickField, PullPick};
use planora_app::revolve_dialog::{AxisChoice, RevolveField, RevolveForm};
use planora_app::spun_profile_dialog::{SpunField, SpunProfileDialog};
use planora_app::state::{AppState, IncludePick, PickFilter, StandardPlane};
use planora_app::surface_project_dialog::{self as spd, SurfaceDialog};
use planora_app::theme;
use planora_feature::planes::{AxisRef, PlaneBase, PlaneDef, PointRef};
use planora_feature::{
    AxisDef, AxisFeature, DirectionRef, FeatureId, FeatureKind, FeatureStatus, RevolveAxisRef,
    SketchPlane, SpunAxis,
};
use planora_i18n::tr;
use planora_math::{DVec2, DVec3};
use planora_render::Pick;

const SCREEN: Rect = Rect {
    min: pos2(0.0, 0.0),
    max: pos2(1920.0, 1080.0),
};

fn ctx() -> egui::Context {
    let c = egui::Context::default();
    c.set_fonts(fonts::definitions());
    theme::apply(&c, true);
    c
}

/// Konstruktionsachse durch den Ursprung längs +y (Ebenen XY und YZ).
fn y_axis(s: &mut AppState) -> FeatureId {
    s.add_axis(AxisDef::TwoPlanes(
        PlaneBase::Standard(StandardPlane::XY),
        PlaneBase::Standard(StandardPlane::YZ),
    ))
    .unwrap()
}

/// Konstruktionsachse durch den Ursprung längs +z (Ebenen YZ und XZ).
fn z_axis(s: &mut AppState) -> FeatureId {
    s.add_axis(AxisDef::TwoPlanes(
        PlaneBase::Standard(StandardPlane::YZ),
        PlaneBase::Standard(StandardPlane::XZ),
    ))
    .unwrap()
}

/// Eine Achse mit Fehler (zweimal derselbe Punkt): Sie hat keine Gerade.
fn failed_axis(s: &mut AppState) -> FeatureId {
    let id = s
        .document
        .add_feature(
            "Achse X",
            FeatureKind::Axis(AxisFeature {
                def: AxisDef::TwoPoints(PointRef::Origin, PointRef::Origin),
            }),
        )
        .unwrap();
    s.refresh();
    assert!(matches!(
        s.document.feature(id).unwrap().status,
        FeatureStatus::Error(_)
    ));
    id
}

/// Skizze auf XY mit dem Rechteck (0,0)–(5,10) und einer Konstruktionslinie als Achse.
fn revolve_sketch(s: &mut AppState) -> FeatureId {
    let sk = s
        .add_sketch(SketchPlane::Standard(StandardPlane::XY))
        .unwrap();
    s.open_sketch(sk).unwrap();
    {
        let session = s.session_sketch_mut().unwrap().1;
        session
            .add_rectangle(DVec2::new(0.0, 0.0), DVec2::new(5.0, 10.0))
            .unwrap();
        let a = session.add_point(0.0, -2.0).unwrap();
        let b = session.add_point(0.0, 12.0).unwrap();
        let axis = session.add_line(a, b).unwrap();
        session.set_construction(axis, true).unwrap();
    }
    s.close_sketch();
    sk
}

/// Das letzte Drehen-Feature des Dokuments.
fn last_revolve(s: &AppState) -> (FeatureId, Option<RevolveAxisRef>) {
    s.document
        .features()
        .iter()
        .rev()
        .find_map(|f| match &f.kind {
            FeatureKind::Revolve { options, .. } => {
                Some((f.id, options.as_ref().and_then(|o| o.axis.clone())))
            }
            _ => None,
        })
        .expect("ein Drehen-Feature")
}

fn pick_state(filter: PickFilter) -> PlanePick {
    PlanePick {
        filter,
        clicked: None,
        hit: None,
        missed: false,
        preview: None,
        axis_preview: None,
        point_preview: None,
        grip: None,
        second: None,
    }
}

// ---- Drehen --------------------------------------------------------------------------------

#[test]
fn revolve_dialog_takes_a_construction_axis() {
    let mut s = AppState::new();
    let sk = revolve_sketch(&mut s);
    let a = y_axis(&mut s);
    let mut f = RevolveForm::new_create(&s, sk, None);
    f.set_active(RevolveField::Axis);
    f.take_click(&s, PlaneClick::View(Pick::Axis(a)));
    assert_eq!(f.error(&s), None);
    let want = RevolveAxisRef::Axis(AxisRef::Construction(a));
    assert_eq!(*f.axis(), AxisChoice::Other(want.clone()));
    assert_eq!(f.spec(&s).unwrap().options.axis, Some(want.clone()));
    // Der Feldtext ist der Name der Achse; danach wählt das Fenster wieder die Profile.
    assert_eq!(
        describe(&s, &SlotValue::Axis(AxisRef::Construction(a))),
        "Achse 1"
    );
    assert_eq!(f.active(), RevolveField::Profiles);
    // OK dreht um die Achse: ganze Drehung des Rechtecks 5 × 10 um die y-Achse, V = 250π.
    assert!(f.run(&mut s));
    assert_eq!(last_revolve(&s).1, Some(want));
    assert_eq!(s.bodies.len(), 1);
    let v = s.bodies[0].mass.volume;
    let want_v = 250.0 * std::f64::consts::PI;
    assert!((v - want_v).abs() / want_v < 2e-2, "{v} statt {want_v}");
    // Eine Achse mit Fehler lässt sich nicht wählen.
    let bad = failed_axis(&mut s);
    let mut g = RevolveForm::new_create(&s, sk, None);
    g.set_active(RevolveField::Axis);
    g.take_click(&s, PlaneClick::View(Pick::Axis(bad)));
    assert_eq!(g.error(&s), Some(tr!("axis-pick-failed")));
    assert!(!matches!(g.axis(), AxisChoice::Other(_)));
}

// ---- Ebene unter Winkel ---------------------------------------------------------------------

#[test]
fn plane_at_angle_takes_a_construction_axis() {
    let mut s = AppState::new();
    let a = y_axis(&mut s);
    let mut d = PlaneDialog::new(PlaneCommand::Angle);
    assert!(d.take_click(&s, PlaneClick::View(Pick::Axis(a))));
    assert_eq!(d.error(), None);
    let value = SlotValue::Axis(AxisRef::Construction(a));
    assert_eq!(d.slot(0), Some(&value));
    assert_eq!(describe(&s, &value), "Achse 1");
    d.set_text("30");
    let plane = d.ok(&mut s).unwrap();
    let FeatureKind::Plane(p) = &s.document.feature(plane).unwrap().kind else {
        panic!("Ebene erwartet");
    };
    assert_eq!(
        p.def,
        PlaneDef::Angle {
            axis: AxisRef::Construction(a),
            angle: 30.0
        }
    );
    assert!(s.document.plane_frame(plane).is_some());
    // Eine Achse mit Fehler wird abgelehnt, das Feld bleibt leer.
    let bad = failed_axis(&mut s);
    let mut e = PlaneDialog::new(PlaneCommand::Angle);
    assert!(!e.take_click(&s, PlaneClick::View(Pick::Axis(bad))));
    assert_eq!(e.error(), Some(tr!("axis-pick-failed")));
    assert_eq!(e.slot(0), None);
}

// ---- Drehprofil -----------------------------------------------------------------------------

/// Offene Skizze auf XZ nach einer Welle und der Konstruktionsachse `axis_id`; der Dialog
/// „Drehprofil“ steht offen. Liefert Zustand, Körper-Index und die Achse.
fn spun_rig() -> (AppState, usize, FeatureId) {
    use planora_app::sketch_kinds::ToolKind;
    let mut s = AppState::new();
    let axis = z_axis(&mut s);
    let cyl = s
        .document
        .add_feature(
            "Zylinder",
            FeatureKind::Cylinder {
                radius: 10.0,
                height: 30.0,
                origin: DVec3::ZERO,
            },
        )
        .unwrap();
    s.refresh();
    let body = s
        .bodies
        .iter()
        .position(|b| b.source.feature == cyl)
        .expect("Körper sichtbar");
    let sk = s
        .add_sketch(SketchPlane::Standard(StandardPlane::XZ))
        .unwrap();
    s.open_sketch(sk).unwrap();
    s.observe_sketch(false);
    let (se, sketch) = s.session_sketch_mut().unwrap();
    se.choose_kind(sketch, ToolKind::SpunProfile);
    spd::sync(&mut s);
    (s, body, axis)
}

fn spun(s: &mut AppState) -> &mut SpunProfileDialog {
    match s.surface_dialog.as_mut() {
        Some(SurfaceDialog::Spun(d)) => d,
        other => panic!("Dialog „Drehprofil“ erwartet: {other:?}"),
    }
}

fn some_face(s: &AppState, body: usize) -> IncludePick {
    let (id, _) = s.bodies[body].solid.faces.iter().next().expect("Fläche");
    IncludePick::Face(body, id)
}

#[test]
fn spun_profile_takes_a_construction_axis() {
    let (mut s, body, axis) = spun_rig();
    // Nur im Feld „Achse“ trifft die Ansicht Konstruktionsachsen.
    assert!(!planora_app::spun_profile_dialog::pick_filter(&s).axes);
    let face = some_face(&s, body);
    assert!(spd::deliver(&mut s, face));
    spun(&mut s).focus = SpunField::Axis;
    assert!(planora_app::spun_profile_dialog::pick_filter(&s).axes);
    assert!(spd::deliver(&mut s, IncludePick::ConstructionAxis(axis)));
    let d = spun(&mut s);
    assert_eq!(d.error(), None);
    assert_eq!(
        d.spec().map(|x| x.axis),
        Some(SpunAxis::Ref(AxisRef::Construction(axis)))
    );
    assert!(d.ok_enabled(), "{:?}", d.error());
    // OK legt das Profil an; die Skizze zieht die Achse nicht ein (nur die Kurven des Körpers).
    let mut screen = Screen::new(1920.0, 1080.0);
    let out = {
        let mut out = None;
        screen.frame(
            vec![Event::Key {
                key: egui::Key::Enter,
                physical_key: Some(egui::Key::Enter),
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            }],
            &mut |ctx| {
                if let Some(o) = spd::show_open(ctx, &mut s) {
                    out = Some(o);
                }
            },
        );
        out
    };
    assert_eq!(out, Some(spd::DialogOutcome::Applied));
    let sk = s.session_sketch().unwrap();
    let pts: Vec<DVec3> = sk
        .curves()
        .flat_map(|(c, _)| {
            let (k, t0, t1) = sk.curve_world(c).unwrap();
            [k.point(t0), k.point(t1)]
        })
        .collect();
    assert!(!pts.is_empty());
    // Die Welle liegt um Z: das Profil in XZ reicht bis zum Radius 10.
    assert!(pts.iter().any(|p| p.x.abs() > 9.0), "{pts:?}");
}

#[test]
fn spun_profile_refuses_a_failed_or_later_axis() {
    let (mut s, body, _) = spun_rig();
    let face = some_face(&s, body);
    assert!(spd::deliver(&mut s, face));
    spun(&mut s).focus = SpunField::Axis;
    // Eine Achse mit Fehler.
    let bad = failed_axis(&mut s);
    assert!(!spd::deliver(&mut s, IncludePick::ConstructionAxis(bad)));
    assert_eq!(spun(&mut s).error(), Some(tr!("axis-pick-failed")));
    assert_eq!(spun(&mut s).spec().map(|x| x.axis), None);
    // Eine Achse nach der offenen Skizze im Verlauf.
    let later = s
        .document
        .add_feature(
            "Achse später",
            FeatureKind::Axis(AxisFeature {
                def: AxisDef::TwoPlanes(
                    PlaneBase::Standard(StandardPlane::XY),
                    PlaneBase::Standard(StandardPlane::YZ),
                ),
            }),
        )
        .unwrap();
    s.refresh();
    let open = s.open_sketch_id().unwrap();
    assert!(
        s.document.index_of(later) > s.document.index_of(open),
        "die Achse steht nach der Skizze"
    );
    assert!(!spd::deliver(&mut s, IncludePick::ConstructionAxis(later)));
    assert_eq!(spun(&mut s).error(), Some(tr!("spun-axis-later")));
}

// ---- Zugrichtung ----------------------------------------------------------------------------

#[test]
fn pull_direction_takes_a_construction_axis() {
    let mut s = AppState::new();
    let a = y_axis(&mut s);
    assert!(pull_pick::filter_for(PickField::Direction).axes);
    let found = pull_pick::direction_from_pick(&mut s, Pick::Axis(a));
    assert_eq!(found, Some(DirectionRef::ConstructionAxis(a)));
    assert_eq!(s.message, None);
    assert_eq!(
        describe_direction(&s, &DirectionRef::ConstructionAxis(a)),
        "Achse 1"
    );
    // Auch das Klicken über `PlaneClick` kommt an.
    assert_eq!(
        pull_pick::direction_from_click(&mut s, PlaneClick::View(Pick::Axis(a))),
        Some(DirectionRef::ConstructionAxis(a))
    );
    // Eine Achse mit Fehler taugt nicht: Meldung in der Statuszeile.
    let bad = failed_axis(&mut s);
    assert_eq!(
        pull_pick::direction_from_pick(&mut s, Pick::Axis(bad)),
        None
    );
    assert_eq!(s.message, Some(tr!("pull-direction-bad")));
}

// ---- Verlauf, Filter, Baum -------------------------------------------------------------------

#[test]
fn later_axis_is_refused_when_editing() {
    // Drehen: Die Achse entsteht erst nach dem Drehen.
    let mut s = AppState::new();
    let sk = revolve_sketch(&mut s);
    let early = y_axis(&mut s);
    let mut f = RevolveForm::new_create(&s, sk, None);
    f.set_active(RevolveField::Axis);
    f.take_click(&s, PlaneClick::View(Pick::Axis(early)));
    assert!(f.run(&mut s));
    let (rev, _) = last_revolve(&s);
    let late = z_axis(&mut s);
    let mut e = RevolveForm::edit(&s, rev).expect("Drehen bearbeiten");
    e.set_active(RevolveField::Axis);
    e.take_click(&s, PlaneClick::View(Pick::Axis(late)));
    assert_eq!(e.error(&s), Some(tr!("revolve-axis-later")));
    assert_eq!(
        e.spec(&s).unwrap().options.axis,
        Some(RevolveAxisRef::Axis(AxisRef::Construction(early)))
    );
    // Die frühere Achse bleibt wählbar.
    e.set_active(RevolveField::Axis);
    e.take_click(&s, PlaneClick::View(Pick::Axis(early)));
    assert_eq!(e.error(&s), None);

    // Ebene unter Winkel: dieselbe Regel mit der Meldung der Ebenen.
    let mut s = AppState::new();
    let a = y_axis(&mut s);
    let plane = s
        .add_plane(PlaneDef::Angle {
            axis: AxisRef::Construction(a),
            angle: 45.0,
        })
        .unwrap();
    let later = z_axis(&mut s);
    let mut d = PlaneDialog::edit(&s, plane).expect("Ebene bearbeiten");
    assert!(!d.take_click(&s, PlaneClick::View(Pick::Axis(later))));
    assert_eq!(d.error(), Some(tr!("plane-later-geometry")));
    assert!(d.take_click(&s, PlaneClick::View(Pick::Axis(a))));
}

#[test]
fn axis_filters_follow_the_rule_for_axis_fields() {
    // Ruling F6: Achsen nur in der normalen Auswahl und in den Achsfeldern.
    const { assert!(PickFilter::SELECT.axes) };
    const { assert!(PickFilter::EDGES.axes) };
    assert!(SlotKind::Axis.filter().axes);
    assert!(pull_pick::filter_for(PickField::Direction).axes);
    for f in [
        PickFilter::GEOMETRY,
        PickFilter::POINTS,
        PickFilter::INCLUDE,
        PickFilter::BASES,
        PickFilter::FACES,
        PickFilter::VERTICES,
        SlotKind::Base.filter(),
        SlotKind::Face.filter(),
        SlotKind::Point.filter(),
        SlotKind::Edge.filter(),
        pull_pick::filter_for(PickField::Bodies),
    ] {
        assert!(!f.axes, "{f:?}");
    }
}

/// Baum wie in `axis_state.rs`.
struct Tree {
    ctx: egui::Context,
    time: f64,
}

impl Tree {
    fn new() -> Tree {
        Tree {
            ctx: ctx(),
            time: 0.0,
        }
    }

    fn frame(&mut self, s: &mut AppState, events: Vec<Event>) {
        self.time += 0.05;
        let raw = egui::RawInput {
            screen_rect: Some(SCREEN),
            time: Some(self.time),
            events,
            ..Default::default()
        };
        let out = self.ctx.run_ui(raw, |ui| browser::show(ui, s));
        out.drop_without_applying_deltas();
    }

    fn settle(&mut self, s: &mut AppState) {
        self.frame(s, vec![]);
        self.frame(s, vec![]);
    }

    /// Klickt die Zeile `name`.
    fn click_row(&mut self, s: &mut AppState, name: &str) {
        self.settle(s);
        let p: Pos2 = browser::row_rects(&self.ctx)
            .into_iter()
            .find(|(n, _)| n == name)
            .unwrap_or_else(|| panic!("Zeile „{name}“ fehlt"))
            .1
            .center();
        let button = |pressed| Event::PointerButton {
            pos: p,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        for events in [
            vec![Event::PointerMoved(p)],
            vec![button(true)],
            vec![button(false)],
            vec![],
        ] {
            self.frame(s, events);
        }
    }
}

#[test]
fn tree_click_on_an_axis_fills_the_active_axis_field() {
    // Je Fall ein neuer Baum: Zwei Klicks an derselben Stelle kurz nacheinander wären ein
    // Doppelklick.
    let mut t = Tree::new();

    // Zugrichtung: Das Fenster wählt gerade die Richtung.
    let mut s = AppState::new();
    let a = y_axis(&mut s);
    s.pull_pick = Some(PullPick::new(PickField::Direction));
    t.click_row(&mut s, "Achse 1");
    assert_eq!(
        s.pull_pick.as_ref().unwrap().clicked,
        Some(DirectionRef::ConstructionAxis(a))
    );

    // Eine Achse mit Fehler wird im Baum wie in der Ansicht abgelehnt: kein Eintrag, Meldung.
    let mut s = AppState::new();
    let _ = failed_axis(&mut s);
    s.pull_pick = Some(PullPick::new(PickField::Direction));
    let mut t = Tree::new();
    t.click_row(&mut s, "Achse X");
    assert_eq!(s.pull_pick.as_ref().unwrap().clicked, None);
    assert_eq!(s.message, Some(tr!("pull-direction-bad")));
    assert_eq!(s.pull_pick.as_ref().map(|p| p.rejected), Some(true));

    // Achsfeld eines Ebenen-Fensters (Ebene unter Winkel): Der Klick geht als `Pick::Axis`
    // ans Fenster, das ihn wie einen Klick in der Ansicht nimmt.
    let mut s = AppState::new();
    let a = y_axis(&mut s);
    s.plane_pick = Some(pick_state(SlotKind::Axis.filter()));
    let mut t = Tree::new();
    t.click_row(&mut s, "Achse 1");
    let click = s.plane_pick.as_ref().unwrap().clicked;
    assert_eq!(click, Some(PlaneClick::View(Pick::Axis(a))));
    let mut d = PlaneDialog::new(PlaneCommand::Angle);
    assert!(d.take_click(&s, click.unwrap()));
    assert_eq!(d.slot(0), Some(&SlotValue::Axis(AxisRef::Construction(a))));

    // Achsfeld des Fensters „Drehen“: derselbe Weg über `plane_pick`, das Formular nimmt den Klick.
    let mut s = AppState::new();
    let sk = revolve_sketch(&mut s);
    let a = y_axis(&mut s);
    let mut f = RevolveForm::new_create(&s, sk, None);
    f.set_active(RevolveField::Axis);
    s.plane_pick = Some(pick_state(PickFilter {
        edges: true,
        faces: true,
        sketch_curves: true,
        axes: true,
        points: false,
        ..PickFilter::VERTICES
    }));
    let mut t = Tree::new();
    t.click_row(&mut s, "Achse 1");
    let click = s.plane_pick.as_ref().unwrap().clicked.expect("Klick");
    f.take_click(&s, click);
    assert_eq!(f.error(&s), None);
    assert_eq!(
        *f.axis(),
        AxisChoice::Other(RevolveAxisRef::Axis(AxisRef::Construction(a)))
    );

    // Achsfeld des Drehprofils.
    let (mut s, body, axis) = spun_rig();
    let face = some_face(&s, body);
    assert!(spd::deliver(&mut s, face));
    spun(&mut s).focus = SpunField::Axis;
    let mut t = Tree::new();
    t.click_row(&mut s, "Achse 1");
    assert_eq!(
        spun(&mut s).spec().map(|x| x.axis),
        Some(SpunAxis::Ref(AxisRef::Construction(axis)))
    );
}

/// Handtest TP 5c, Befund A: Ist schon eine Achse gewählt (Fenster wieder bei den Profilen),
/// ersetzt ein Klick auf eine andere Konstruktionsachse sie, wie in Fusion. Eine Achse ist nie
/// ein Profil; Baumzeile und Ansicht melden sie daher auch bei der Profilwahl an.
#[test]
fn revolve_construction_axis_replaces_chosen_axis() {
    let mut s = AppState::new();
    let sk = revolve_sketch(&mut s);
    let a = y_axis(&mut s);
    let b = z_axis(&mut s);
    let mut f = RevolveForm::new_create(&s, sk, None);
    f.set_active(RevolveField::Axis);
    f.take_click(&s, PlaneClick::View(Pick::Axis(a)));
    assert_eq!(f.active(), RevolveField::Profiles);
    f.publish(&mut s);
    assert!(s.plane_pick.as_ref().is_some_and(|p| p.filter.axes));
    f.take_click(&s, PlaneClick::View(Pick::Axis(b)));
    assert_eq!(f.error(&s), None);
    assert_eq!(
        *f.axis(),
        AxisChoice::Other(RevolveAxisRef::Axis(AxisRef::Construction(b)))
    );
    assert_eq!(f.active(), RevolveField::Profiles);
}

// ---- Baumklick in der offenen Skizze (Restpunkte M-B6) ---------------------------------------------

/// Offene Skizze auf XZ mit dem Werkzeug `kind` nach der Achse „Achse 1“ und dem Punkt „Punkt 1“.
fn sketch_with_axis_and_point(
    kind: planora_app::sketch_kinds::ToolKind,
) -> (AppState, FeatureId, FeatureId) {
    use planora_feature::planes::PlaneBase;
    use planora_feature::points::{PointDef, PointFeature};
    let mut s = AppState::new();
    let axis = z_axis(&mut s);
    let planes = [StandardPlane::XY, StandardPlane::XZ, StandardPlane::YZ];
    let point = s
        .document
        .add_feature(
            "Punkt 1",
            FeatureKind::Point(PointFeature {
                def: PointDef::ThreePlanes(planes.map(PlaneBase::Standard)),
            }),
        )
        .unwrap();
    s.refresh();
    let sk = s
        .add_sketch(SketchPlane::Standard(StandardPlane::XZ))
        .unwrap();
    s.open_sketch(sk).unwrap();
    s.observe_sketch(false);
    let (se, sketch) = s.session_sketch_mut().unwrap();
    se.choose_kind(sketch, kind);
    planora_app::surface_project_dialog::sync(&mut s);
    (s, axis, point)
}

/// „3D-Geometrie einbeziehen“ und „Projizieren“ nehmen Achse und Punkt auch aus dem Baum, wie
/// beim Klick in der Ansicht.
#[test]
fn tree_click_feeds_include_and_project() {
    use planora_app::sketch_kinds::ToolKind;
    use planora_feature::{CopySource, IncludeRef};
    let sources = |s: &AppState| -> Vec<CopySource> {
        let copies = &s.sketch_draft.as_ref().unwrap().copies;
        copies.iter().map(|c| c.source.clone()).collect()
    };
    let (mut s, axis, _) = sketch_with_axis_and_point(ToolKind::Include3d);
    Tree::new().click_row(&mut s, "Achse 1");
    let include = CopySource::Include(IncludeRef::ConstructionAxis(axis));
    assert_eq!(sources(&s), vec![include]);

    let (mut s, _, point) = sketch_with_axis_and_point(ToolKind::Include3d);
    Tree::new().click_row(&mut s, "Punkt 1");
    let include = CopySource::Include(IncludeRef::ConstructionPoint(point));
    assert_eq!(sources(&s), vec![include]);

    let (mut s, axis, _) = sketch_with_axis_and_point(ToolKind::Project);
    Tree::new().click_row(&mut s, "Achse 1");
    let projected = CopySource::ProjectedAxis(IncludeRef::ConstructionAxis(axis));
    assert_eq!(sources(&s), vec![projected]);

    // Ohne passendes Werkzeug bleibt der Klick eine gewöhnliche Wahl im Baum.
    let (mut s, ..) = sketch_with_axis_and_point(ToolKind::Silhouette);
    Tree::new().click_row(&mut s, "Achse 1");
    assert_eq!(sources(&s), vec![]);
}

/// „Auf Fläche projizieren“, Feld „Kurven“: Achse und Punkt aus dem Baum werden Quellen.
#[test]
fn tree_click_feeds_the_curves_field_of_project_to_surface() {
    use planora_app::sketch_kinds::ToolKind;
    use planora_app::surface_project_dialog::Field;
    use planora_feature::surface_project::CurveSource;
    let (mut s, axis, point) = sketch_with_axis_and_point(ToolKind::ProjectToSurface);
    let Some(SurfaceDialog::Project(d)) = s.surface_dialog.as_mut() else {
        panic!("Dialog „Auf Fläche projizieren“ fehlt");
    };
    d.focus = Field::Curves;
    Tree::new().click_row(&mut s, "Achse 1");
    Tree::new().click_row(&mut s, "Punkt 1");
    let Some(SurfaceDialog::Project(d)) = s.surface_dialog.as_ref() else {
        panic!("Dialog „Auf Fläche projizieren“ fehlt");
    };
    assert_eq!(
        d.curves,
        vec![
            CurveSource::ConstructionAxis(axis),
            CurveSource::ConstructionPoint(point)
        ]
    );
}

/// Der Hinweis der Richtungswahl nennt auch die Konstruktionsachsen und -ebenen (O-A12), die
/// Ansicht und Baum annehmen.
#[test]
fn the_direction_hint_names_construction_geometry() {
    use planora_i18n::{english, german, tr, with_lang};
    with_lang(&german(), || {
        let text = tr!("draft-pick-direction");
        assert!(text.contains("Konstruktionsachse"), "{text}");
        assert!(text.contains("Konstruktionsebene"), "{text}");
    });
    with_lang(&english(), || {
        let text = tr!("draft-pick-direction");
        assert!(text.contains("construction axis"), "{text}");
        assert!(text.contains("construction plane"), "{text}");
    });
}
