//! Handtest dev.10, Teil 4: „Erzeugen“ und „Abbrechen“ rollten bei 720 Punkten Höhe aus dem
//! Bohrungsfenster, und die Maßstabsliste zeigte nur sieben ihrer zehn Einträge.

mod common;

use common::window_rig::*;
use egui::{Key, Rect, vec2};
use planora_app::create_dialog::CreateDialog;
use planora_app::drawing_dialog::NewDrawingDialog;
use planora_app::hole_dialog::{HoleShapeKind, HoleTapKind};
use planora_app::keymap::Action;
use planora_drawing::Scale;

/// Die Knöpfe des offenen Fensters: tiefster Treffer je Text.
fn buttons(seen: &[Seen], confirm: &str) -> [Rect; 2] {
    [confirm, "Abbrechen"].map(|text| {
        let all_of = seen.iter().filter(|s| s.text == text).map(|s| s.rect);
        all_of
            .max_by(|a, b| a.top().total_cmp(&b.top()))
            .unwrap_or_else(|| panic!("„{text}“ fehlt: {}", all(seen)))
    })
}

#[test]
fn the_buttons_of_the_hole_window_stay_visible_in_a_low_window() {
    for height in [1080.0, 720.0, 500.0] {
        let (mut rig, _) = box_rig();
        rig.size = vec2(1920.0, height);
        rig.st().request_hole_dialog();
        rig.settle();
        let tab = rig.tab();
        let Some(CreateDialog::Hole(f)) = tab.dialog.as_mut() else {
            panic!("Fenster „Bohrung“")
        };
        f.set_tap(&tab.state, HoleTapKind::Tapped);
        f.set_shape(&tab.state, HoleShapeKind::Counterbore);
        rig.settle();
        let seen = rig.settle();
        let [ok, cancel] = buttons(&seen, "Erzeugen");
        for r in [ok, cancel] {
            assert!(r.bottom() < height - 2.0, "{height}: {r:?}");
        }
        assert!((ok.center().y - cancel.center().y).abs() < 3.0);
        // Der Knopf gehört zum Fenster und wirkt.
        rig.click(cancel.center());
        assert!(rig.tab().dialog.is_none(), "{height}: Abbrechen");
    }
}

#[test]
fn the_buttons_of_other_windows_stay_visible_in_a_low_window() {
    for (action, confirm) in [
        (Action::Shell, "OK"),
        (Action::OffsetFace, "OK"),
        (Action::MoveCopy, "OK"),
        (Action::CreateBox, "Erzeugen"),
    ] {
        let (mut rig, _) = box_rig();
        rig.size = vec2(1920.0, 260.0);
        run_action(&mut rig, action);
        let seen = rig.settle();
        let known = [confirm, "OK", "Erzeugen", "Übernehmen"];
        let confirm = known.into_iter().find(|t| has(&seen, t));
        let confirm = confirm.unwrap_or_else(|| panic!("{action:?}: {}", all(&seen)));
        for r in buttons(&seen, confirm) {
            assert!(r.bottom() < 258.0, "{action:?}: {r:?}");
        }
        rig.press(Key::Escape);
    }
}

#[test]
fn the_scale_list_shows_every_scale() {
    let (mut rig, _) = box_rig();
    let dialog = NewDrawingDialog::new(rig.st());
    rig.tab().drawing_dialog = Some(dialog);
    let before = rig.settle();
    let label = label_of(&before, "Maßstab");
    let field = before.iter().filter(|s| {
        s.rect.left() > label.right() && (s.rect.center().y - label.center().y).abs() < 6.0
    });
    let field = field.min_by(|a, b| a.rect.left().total_cmp(&b.rect.left()));
    rig.click(field.expect("Liste").rect.center());
    let open = rig.settle();
    let screen = Rect::from_min_size(egui::Pos2::ZERO, rig.size);
    let mut rows: Vec<Rect> = Vec::new();
    for scale in Scale::SERIES {
        let all_of = open.iter().filter(|s| s.text == scale.label());
        let row = all_of.max_by(|a, b| a.rect.top().total_cmp(&b.rect.top()));
        let row = row
            .unwrap_or_else(|| panic!("{} fehlt", scale.label()))
            .rect;
        assert!(screen.contains_rect(row), "{row:?}");
        rows.push(row);
    }
    // Die letzte Zeile liegt frei: Ein Klick darauf wählt sie.
    rig.click(rows[rows.len() - 1].center());
    let last = Scale::SERIES[Scale::SERIES.len() - 1].label();
    let after = rig.settle();
    assert!(
        has(&after, &last) && after.len() < open.len(),
        "{}",
        all(&after)
    );
}

/// Handtest dev.10, Teil 6: „Verschieben“, „Maßstab“ und „Ausrichten“ öffneten sich im Prüfskript
/// bei Innenhöhe 521 nicht. Das Menü „Bearbeiten“ rollt, die Einträge sind mit der Maus erreichbar.
#[test]
fn the_long_edit_menu_reaches_its_entries_in_a_low_window() {
    let titles = [
        planora_app::icons::move_copy_entry().0,
        planora_app::icons::scale_entry().0,
        planora_app::icons::align_entry().0,
    ];
    for height in [681.0, 521.0, 400.0] {
        for title in &titles {
            let (mut rig, _) = box_rig();
            rig.size = vec2(1920.0, height);
            let seen = rig.settle();
            let menu = seen.iter().find(|s| s.text == "Bearbeiten").expect("Menü");
            let bar = menu.rect;
            rig.click(bar.center());
            let mut notches = 0;
            let entry = loop {
                let seen = rig.settle();
                let hit = seen.iter().filter(|s| s.text.trim_end() == title.as_str());
                let hit = hit.max_by(|a, b| a.rect.top().total_cmp(&b.rect.top()));
                // Unter dem sichtbaren Teil des Menüs zeichnet die App den Eintrag nicht.
                if let Some(s) = hit.filter(|s| s.rect.bottom() < height - 30.0) {
                    break s.rect;
                }
                notches += 1;
                assert!(notches < 40, "{height}: „{title}“: {}", all(&seen));
                let over = seen.iter().filter(|s| s.rect.left() > bar.left());
                let mut over = over.filter(|s| s.text == "Parameter …" || s.text == "Schale …");
                let over = over
                    .next_back()
                    .map_or(egui::pos2(bar.center().x, 200.0), |s| s.rect.center());
                rig.frame(vec![egui::Event::PointerMoved(over)]);
                rig.frame(vec![egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Line,
                    delta: vec2(0.0, -1.0),
                    phase: egui::TouchPhase::Move,
                    source: egui::MouseWheelSource::Unknown,
                    modifiers: egui::Modifiers::NONE,
                }]);
                for _ in 0..12 {
                    rig.frame(vec![]);
                }
            };
            // Ohne Rollen geht es nur im höheren Fenster.
            assert_eq!(notches > 0, height < 600.0, "{height}: „{title}“");
            rig.click(entry.center());
            let seen = rig.settle();
            assert!(has(&seen, "OK"), "{height}: „{title}“: {}", all(&seen));
            for r in buttons(&seen, "OK") {
                assert!(r.bottom() < height - 2.0, "{height}: „{title}“ {r:?}");
            }
        }
    }
}
