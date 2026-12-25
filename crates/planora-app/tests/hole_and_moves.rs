//! „Bohrung“ zusammen mit „Verschieben/Kopieren“, „Ausrichten“ und „Maßstab“ in der ganzen App: ein
//! Fenster zur Zeit, Esc bei offener Auswahlliste, Tasten.

mod common;

use common::window_rig::*;
use egui::Key;
use planora_app::keymap::{Action, Area, KeyChord, Keymap};
use planora_app::move_dialog::{MoveDirection, MoveType};
use planora_i18n::tr;
use planora_math::DVec3;

fn rig() -> Rig {
    let mut w = ws();
    let s = &mut w.active_tab_mut().state;
    s.create_box(DVec3::splat(20.0)).unwrap();
    w.observe_history(false);
    Rig::new(w)
}

/// Esc schließt zuerst nur die offene Auswahlliste, erst das nächste Esc das Fenster.
#[test]
fn esc_closes_an_open_list_before_the_window() {
    let cases = [
        (Action::MoveCopy, tr!("move-direction-pick")),
        (Action::Scale, tr!("scale-type-uniform")),
    ];
    for (action, current) in cases {
        let mut rig = rig();
        let steps = rig.tab().history().undo_len();
        rig.st().selected_body = Some(0);
        run_action(&mut rig, action);
        // „Maßlich“ hat eine Auswahlliste, sobald ein Körper gewählt ist.
        let s = rig.st();
        if let Some(mut d) = s.move_dialog.take() {
            d.set_type(s, MoveType::Translate);
            d.set_direction(MoveDirection::Pick);
            s.move_dialog = Some(d);
        }
        rig.settle();
        let open = |rig: &mut Rig| {
            let s = rig.st();
            s.move_dialog.is_some() || s.scale_dialog.is_some()
        };
        assert!(open(&mut rig), "{action:?}");
        rig.click_text(&action.label(), &current);
        assert!(
            egui::Popup::is_any_open(&rig.ctx),
            "{action:?}: Liste offen"
        );
        rig.press(Key::Escape);
        assert!(!egui::Popup::is_any_open(&rig.ctx), "{action:?}: Liste zu");
        assert!(open(&mut rig), "{action:?}: das Fenster bleibt");
        rig.press(Key::Escape);
        assert!(!open(&mut rig), "{action:?}: Fenster zu");
        assert_eq!(rig.tab().history().undo_len(), steps);
    }
}

/// H und M öffnen je ihr Fenster. Ist das andere offen, ruhen beide Tasten wie jede Werkzeugtaste
/// bei offenem Fenster; nie sind beide offen.
#[test]
fn h_and_m_take_turns() {
    let km = Keymap::defaults();
    for (key, action) in [(Key::H, Action::Hole), (Key::M, Action::MoveCopy)] {
        let chord = KeyChord {
            key,
            ctrl: false,
            shift: false,
            alt: false,
        };
        assert_eq!(km.action_for_key(Area::Model, &chord), Some(action));
    }
    let mut rig = rig();
    let open = |rig: &mut Rig| (rig.tab().dialog.is_some(), rig.st().move_dialog.is_some());
    for (own, other, want) in [
        (Key::H, Key::M, (true, false)),
        (Key::M, Key::H, (false, true)),
    ] {
        rig.press(own);
        rig.settle();
        assert_eq!(open(&mut rig), want, "{own:?}");
        rig.press(other);
        rig.settle();
        assert_eq!(open(&mut rig), want, "{own:?}, dann {other:?}");
        rig.press(Key::Escape);
        rig.settle();
        assert_eq!(open(&mut rig), (false, false), "Esc nach {own:?}");
    }
    assert!(rig.st().hole_pick.is_none() && rig.st().hole_grip.is_none());
}
