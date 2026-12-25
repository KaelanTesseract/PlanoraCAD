//! Elliptische Zylinder und Kegel (TP 9 E3) in den Fenstern: Ihre Achse lässt sich überall wählen,
//! wo die Achse einer runden Fläche gilt.

use planora_app::align_dialog::align_pick;
use planora_app::axis_dialog::AxisDialog;
use planora_app::axis_info::AxisCommand;
use planora_app::move_dialog::{MoveDialog, MoveSlot, MoveType};
use planora_app::plane_dialog::{PlaneClick, PlaneCommand, PlaneDialog};
use planora_app::revolve_dialog::{RevolveField, RevolveForm};
use planora_app::snap_pick::snap_candidates;
use planora_app::state::AppState;
use planora_app::ucs_dialog::{UcsDialog, UcsSlot};
use planora_feature::{
    AlignRef, FaceAt, FeatureId, NewStepBody, SketchPlane, SnapRef, StandardPlane, StepShape,
};
use planora_kernel::{AnalyticKernel, Kernel};
use planora_math::{DVec2, DVec3};
use planora_render::{FaceRef, OrbitCamera, Pick};
use std::sync::Arc;

/// Gestreckter Zylinder oder Kegel als Körper; dazu ein Klick auf seinen Mantel.
fn scene(cone: bool) -> (AppState, Pick) {
    let k = AnalyticKernel::default();
    let round = if cone {
        k.make_cone(5.0, 12.0)
    } else {
        k.make_cylinder(5.0, 12.0)
    };
    let solid = round
        .unwrap()
        .scaled(DVec3::ZERO, DVec3::new(1.0, 0.4, 1.0))
        .unwrap();
    let mut s = AppState::default();
    let shape = Arc::new(StepShape::with_solid(String::new(), 1e-6, solid));
    let name = "Oval".to_string();
    s.document
        .add_step_bodies(vec![NewStepBody { name, shape }])
        .unwrap();
    s.refresh();
    let solid = &s.bodies[0].solid;
    let mantle = |(_, f): &(_, &planora_kernel::Face)| f.surface.is_elliptic();
    let face = solid.faces.iter().find(mantle).unwrap().0;
    (s, Pick::Face(FaceRef { body: 0, face }))
}

/// Skizze mit einem Rechteck neben dem Körper, quer zu dessen Achse gesehen.
fn profile(s: &mut AppState) -> FeatureId {
    let plane = SketchPlane::Standard(StandardPlane::XZ);
    let id = s.add_sketch(plane).unwrap();
    s.open_sketch(id).unwrap();
    let sketch = s.session_sketch_mut().unwrap().1;
    sketch
        .add_rectangle(DVec2::new(10.0, 1.0), DVec2::new(14.0, 6.0))
        .unwrap();
    s.close_sketch();
    id
}

#[test]
fn the_axis_of_an_elliptic_cylinder_is_pickable() {
    for cone in [false, true] {
        let (mut s, pick) = scene(cone);
        let click = PlaneClick::View(pick);

        // „Achse durch Zylinder, Kegel oder Torus“.
        let mut d = AxisDialog::new(AxisCommand::Revolved);
        assert!(d.take_click(&s, click), "{:?}", d.error());
        let line = d.preview(&s).unwrap();
        assert!(line.dir.cross(DVec3::Z).length() < 1e-9);

        // Richtung eines Koordinatensystems.
        let mut d = UcsDialog::new();
        d.set_active(UcsSlot::ZAxis);
        assert!(d.take_click(&s, click), "{:?}", d.error());

        // „Verschieben“: Drehachse und Richtung.
        let mut d = MoveDialog::new(&s);
        for (kind, slot) in [
            (MoveType::Rotate, MoveSlot::Axis),
            (MoveType::Translate, MoveSlot::Direction),
        ] {
            d.set_type(&s, kind);
            d.set_active(slot);
            assert!(d.take_click(&s, click), "{slot:?}");
        }

        // Tangentiale und lotrechte Ebene.
        for command in [PlaneCommand::Tangent, PlaneCommand::Perpendicular] {
            let mut d = PlaneDialog::new(command);
            assert!(d.take_click(&s, click), "{command:?}");
        }

        // Fangpunkte: Anfang, Mitte und Ende der Achse, kein Kreismittelpunkt.
        let spots: Vec<FaceAt> = snap_candidates(&s, &pick)
            .into_iter()
            .map(|h| match h.snap {
                SnapRef::Face { at, .. } => at,
                other => panic!("{other:?}"),
            })
            .collect();
        let axis = [FaceAt::AxisStart, FaceAt::AxisMiddle, FaceAt::AxisEnd];
        assert_eq!(spots, axis);

        // „Drehen“ um eine Fläche geht wie bei runden Flächen nur um einen Zylinder.
        let sketch = profile(&mut s);
        let mut f = RevolveForm::new_create(&s, sketch, None);
        f.set_active(RevolveField::Axis);
        f.take_click(&s, click);
        assert_eq!(f.error(&s).is_some(), cone);
    }
}

/// „Ausrichten“: ein Klick mitten auf den Mantel nimmt die Fläche, also ihre Achse.
#[test]
fn align_takes_an_elliptic_face() {
    let (mut s, _) = scene(false);
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1200.0, 900.0));
    let look_at = glam::Vec3::new(0.0, 0.0, 6.0);
    *s.camera_mut() = OrbitCamera::from_yaw_pitch(look_at, 60.0, -0.9, 0.2);
    s.camera_mut().set_viewport(screen.width(), screen.height());
    let (body, at) = align_pick(&s, screen, screen.center() + egui::vec2(0.0, 25.0)).unwrap();
    assert_eq!(body, s.document.visible_bodies()[0].body);
    assert!(matches!(at, AlignRef::Face(_)), "{at:?}");
}
