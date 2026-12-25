//! Rauchtests ohne Fenster: Dialog und Eigenschaften werden mit einem egui-Kontext gezeichnet.

use planora_app::state::*;
use planora_app::{fonts, properties};
use planora_math::DVec3;

fn state() -> AppState {
    let mut s = AppState::new();
    s.create_box(DVec3::splat(10.0)).unwrap();
    s.create_cylinder(2.0, 14.0).unwrap();
    s
}

fn context() -> egui::Context {
    let ctx = egui::Context::default();
    ctx.set_fonts(fonts::definitions());
    ctx
}

#[test]
fn the_properties_panel_draws_the_position_without_moving_the_body() {
    let ctx = context();
    let mut s = state();
    s.selected_body = Some(1);
    let bounds = s.bodies[1].bounds;
    let version = s.scene_version;
    for _ in 0..3 {
        ctx.run_ui(egui::RawInput::default(), |ui| properties::show(ui, &mut s))
            .drop_without_applying_deltas();
    }
    assert_eq!(s.bodies[1].bounds, bounds);
    assert_eq!(s.scene_version, version);
    assert!(s.message.is_none());
}

#[test]
fn opening_a_sketch_drops_the_open_dialog() {
    use planora_app::app::drop_dialogs_in_sketch_mode;
    use planora_app::create_dialog::CreateDialog;
    let mut s = state();
    let mut create = Some(CreateDialog::Box {
        x: 1.0,
        y: 1.0,
        z: 1.0,
    });
    drop_dialogs_in_sketch_mode(&s, &mut create);
    assert!(create.is_some(), "ohne Skizze bleibt es offen");
    let i = s
        .add_sketch(planora_feature::SketchPlane::Standard(StandardPlane::XY))
        .unwrap();
    s.open_sketch(i).unwrap();
    drop_dialogs_in_sketch_mode(&s, &mut create);
    assert!(create.is_none());
}
