//! Bedienung der Fenster „Verschieben/Kopieren“, „Ausrichten“ und „Maßstab“ mit echten Klicks und
//! Tasten (Handtest TP 9): Das Fenster bleibt unter dem Zeiger stehen, Enter bestätigt, die
//! Leertaste schaltet.

mod common;

use common::window_rig::*;
use egui::{Id, Key, LayerId, Order, Rect};
use planora_app::keymap::Action;
use planora_app::move_dialog::MoveType;
use planora_app::plane_dialog::PlaneClick;
use planora_feature::{BodyRef, FeatureKind, FieldKey};
use planora_i18n::tr;
use planora_math::DVec3;
use planora_render::{FaceRef, Pick};

/// Ein gewählter Quader und das offene Fenster der Aktion `a`.
fn open(a: Action) -> Rig {
    let (mut rig, _) = box_rig();
    rig.st().set_body_selection(vec![0]);
    run_action(&mut rig, a);
    rig
}

/// Die anklickbaren Elemente des Fensters `window` rechts neben der Bezeichnung `label`, von links.
fn beside(rig: &mut Rig, window: &str, label: &str) -> Vec<(Id, Rect)> {
    let seen = rig.settle();
    let layer = LayerId::new(Order::Foreground, Id::unique(window));
    let area = rig.ctx.memory(|m| m.area_rect(layer.id)).expect("Fenster");
    let inside: Vec<Seen> = seen
        .into_iter()
        .filter(|s| area.contains_rect(s.rect))
        .collect();
    let l = label_of(&inside, label);
    let mut found: Vec<(Id, Rect)> = rig.ctx.viewport(|v| {
        v.prev_pass
            .widgets
            .get_layer(layer)
            .filter(|w| w.sense.senses_click() && w.rect.left() > l.right())
            .filter(|w| (w.rect.center().y - l.center().y).abs() < 6.0)
            .map(|w| (w.id, w.rect))
            .collect()
    });
    found.sort_by(|a, b| a.1.left().total_cmp(&b.1.left()));
    found
}

/// Gibt dem Element `id` den Tastaturfokus.
fn focus(rig: &mut Rig, id: Id) {
    rig.ctx.memory_mut(|m| m.request_focus(id));
    rig.settle();
    assert_eq!(rig.ctx.memory(|m| m.focused()), Some(id));
}

/// Das Element mit dem Text `text` im Fenster `window`.
fn with_text(rig: &mut Rig, window: &str, text: &str) -> Id {
    let at = rig.settle();
    let layer = LayerId::new(Order::Foreground, Id::unique(window));
    let area = rig.ctx.memory(|m| m.area_rect(layer.id)).expect("Fenster");
    let at = at
        .iter()
        .rfind(|s| s.text == text && area.contains_rect(s.rect))
        .unwrap_or_else(|| panic!("„{text}“ fehlt: {}", all(&at)))
        .rect;
    rig.ctx.viewport(|v| {
        v.prev_pass
            .widgets
            .get_layer(layer)
            .filter(|w| w.sense.senses_click() && w.rect.contains(at.center()))
            .min_by(|a, b| a.rect.area().total_cmp(&b.rect.area()))
            .expect("Element")
            .id
    })
}

/// Die Schritte nach dem Quader.
fn steps(rig: &mut Rig) -> Vec<&'static str> {
    let kind = |k: &FeatureKind| match k {
        FeatureKind::CopyBodies(_) => "Kopie",
        FeatureKind::MoveBodies(_) => "Verschieben",
        FeatureKind::ScaleBodies(_) => "Maßstab",
        _ => "",
    };
    let all = rig.st().document.features().iter();
    all.map(|f| kind(&f.kind))
        .filter(|k| !k.is_empty())
        .collect()
}

fn window(rig: &mut Rig) -> bool {
    let s = rig.st();
    s.move_dialog.is_some() || s.align_dialog.is_some() || s.scale_dialog.is_some()
}

/// Verschieben um 5 mm in X, mit dem Typ `kind`.
fn moved(kind: MoveType, key: FieldKey) -> Rig {
    let mut rig = open(Action::MoveCopy);
    let s = rig.st();
    let mut d = s.move_dialog.take().unwrap();
    d.set_type(s, kind);
    d.set_text(s, key, "5");
    s.move_dialog = Some(d);
    rig.settle();
    rig
}

// ---- H1: Das Fenster springt nicht --------------------------------------------------------------

/// Die Typen nacheinander an den Stellen des ersten Bilds geklickt: Jeder Klick trifft.
#[test]
fn the_type_symbols_stay_under_the_pointer() {
    let mut rig = open(Action::MoveCopy);
    let symbols = beside(&mut rig, "move_dialog", &tr!("move-type"));
    assert_eq!(symbols.len(), MoveType::ALL.len());
    for i in [1, 2, 3, 4, 0] {
        rig.click(symbols[i].1.center());
        rig.settle();
        let now = rig.st().move_dialog.as_ref().unwrap().move_type();
        assert_eq!(now, MoveType::ALL[i], "Klick auf {:?}", MoveType::ALL[i]);
    }
}

// ---- H2: Enter bestätigt ------------------------------------------------------------------------

/// Zahl, Tab, Enter: Der Fokus steht auf „Kopie erstellen“, Enter bestätigt ohne Kopie. Die
/// Leertaste schaltet das Kästchen.
#[test]
fn enter_confirms_with_the_focus_on_the_copy_box() {
    for space in [false, true] {
        let mut rig = open(Action::MoveCopy);
        let s = rig.st();
        let mut d = s.move_dialog.take().unwrap();
        d.set_type(s, MoveType::Translate);
        s.move_dialog = Some(d);
        let title = Action::MoveCopy.label();
        rig.type_beside(&title, &tr!("move-field-distance-z"), "5");
        rig.press(Key::Tab);
        let copy = with_text(&mut rig, "move_dialog", &tr!("sketch-move-copy"));
        assert_eq!(rig.ctx.memory(|m| m.focused()), Some(copy));
        if space {
            rig.press(Key::Space);
            assert!(rig.st().move_dialog.as_ref().unwrap().copy());
        }
        rig.press(Key::Enter);
        assert!(!window(&mut rig), "Leertaste {space}: Fenster zu");
        let want: &[&str] = if space {
            &["Kopie", "Verschieben"]
        } else {
            &["Verschieben"]
        };
        assert_eq!(steps(&mut rig), want);
    }
}

/// Enter mit Strg, Umschalt oder Alt tut dasselbe wie Enter allein, und nur einmal.
#[test]
fn enter_with_a_modifier_has_one_effect() {
    for modifiers in [
        egui::Modifiers::COMMAND | egui::Modifiers::CTRL,
        egui::Modifiers::SHIFT,
        egui::Modifiers::ALT,
    ] {
        for (text, want) in [
            (tr!("sketch-move-copy"), &["Verschieben"][..]),
            (tr!("common-cancel"), &[][..]),
        ] {
            let mut rig = moved(MoveType::Translate, FieldKey::X);
            let id = with_text(&mut rig, "move_dialog", &text);
            focus(&mut rig, id);
            rig.frame(vec![key(Key::Enter, modifiers)]);
            rig.settle();
            assert!(!window(&mut rig), "{text}, {modifiers:?}");
            assert_eq!(steps(&mut rig), want, "{text}, {modifiers:?}");
        }
    }
}

/// Auch ein Typ-Symbol und ein Auswahlfeld mit Fokus halten Enter nicht auf.
#[test]
fn enter_confirms_with_the_focus_on_a_symbol_or_field() {
    let label = tr!("move-type");
    let mut rig = moved(MoveType::Free, FieldKey::X);
    let symbol = beside(&mut rig, "move_dialog", &label)[2].0;
    focus(&mut rig, symbol);
    rig.press(Key::Enter);
    assert!(!window(&mut rig));
    assert_eq!(steps(&mut rig), ["Verschieben"]);

    let mut rig = moved(MoveType::Translate, FieldKey::X);
    let list = beside(&mut rig, "move_dialog", &tr!("move-direction"))[0].0;
    focus(&mut rig, list);
    rig.press(Key::Enter);
    assert!(!egui::Popup::is_any_open(&rig.ctx), "Liste bleibt zu");
    assert!(!window(&mut rig));
    assert_eq!(steps(&mut rig), ["Verschieben"]);
}

/// Ist OK gesperrt, tut Enter nichts, auch nicht am Kästchen.
#[test]
fn enter_does_nothing_while_ok_is_locked() {
    let mut rig = open(Action::MoveCopy);
    let copy = with_text(&mut rig, "move_dialog", &tr!("sketch-move-copy"));
    focus(&mut rig, copy);
    rig.press(Key::Enter);
    let d = rig.st().move_dialog.as_ref().expect("offen");
    assert!(!d.copy());
}

/// Auf einem Knopf der Fußzeile oder dem Schließen-Symbol wirkt Enter auf diesen.
#[test]
fn enter_on_a_button_of_the_frame_presses_it() {
    for button in [
        tr!("common-ok"),
        tr!("common-cancel"),
        planora_app::icons::glyph(planora_app::icons::Icon::Close).to_string(),
    ] {
        let mut rig = moved(MoveType::Free, FieldKey::X);
        let id = with_text(&mut rig, "move_dialog", &button);
        focus(&mut rig, id);
        rig.press(Key::Enter);
        assert!(!window(&mut rig), "{button}");
        let want: &[&str] = if button == tr!("common-ok") {
            &["Verschieben"]
        } else {
            &[]
        };
        assert_eq!(steps(&mut rig), want, "{button}");
    }
}

/// Bei offener Liste wählt Enter darin; das Fenster bleibt offen.
#[test]
fn enter_picks_from_an_open_list() {
    let mut rig = open(Action::Scale);
    let s = rig.st();
    let mut d = s.scale_dialog.take().unwrap();
    d.set_text(FieldKey::Massstab, "2");
    s.scale_dialog = Some(d);
    let title = Action::Scale.label();
    rig.click_text(&title, &tr!("scale-type-uniform"));
    assert!(egui::Popup::is_any_open(&rig.ctx));
    let seen = rig.settle();
    let entry = seen
        .iter()
        .rfind(|s| s.text == tr!("scale-type-non-uniform"))
        .expect("Eintrag")
        .rect;
    let id = rig.ctx.viewport(|v| {
        let widgets = &v.prev_pass.widgets;
        let mut all = widgets.layers().flat_map(|(_, w)| w.iter());
        all.find(|w| {
            w.sense.senses_click()
                && w.rect.contains(entry.center())
                && w.rect.height() < 40.0
                && w.layer_id.id != Id::unique("scale_dialog")
        })
        .expect("Eintrag")
        .id
    });
    focus(&mut rig, id);
    rig.press(Key::Enter);
    assert!(window(&mut rig), "das Fenster bleibt");
    assert!(steps(&mut rig).is_empty());
    let kind = rig.st().scale_dialog.as_ref().unwrap().scale_type();
    assert_eq!(kind.label(), tr!("scale-type-non-uniform"));
}

/// „Maßstab“: Fokus auf dem Auswahlfeld, Enter bestätigt.
#[test]
fn enter_confirms_the_scale() {
    let mut rig = open(Action::Scale);
    let s = rig.st();
    let mut d = s.scale_dialog.take().unwrap();
    d.set_text(FieldKey::Massstab, "2");
    s.scale_dialog = Some(d);
    let list = beside(&mut rig, "scale_dialog", &tr!("scale-type"))[0].0;
    focus(&mut rig, list);
    rig.press(Key::Enter);
    assert!(!window(&mut rig));
    assert_eq!(steps(&mut rig), ["Maßstab"]);
}

/// „Ausrichten“ mit gewählten Stellen an zwei Quadern.
fn align() -> (Rig, BodyRef) {
    let mut w = ws();
    let s = &mut w.active_tab_mut().state;
    let a = quader(s, "Quader 1", DVec3::ZERO);
    quader(s, "Quader 2", DVec3::new(100.0, 0.0, 0.0));
    s.set_selection(None);
    s.selected_body = None;
    w.observe_history(false);
    let mut rig = Rig::new(w);
    run_action(&mut rig, Action::Align);
    let s = rig.st();
    let mut d = s.align_dialog.take().expect("Fenster");
    for (body, n) in [(0, DVec3::Z), (1, DVec3::Z)] {
        let face = face(s, body, n);
        let _ = d.take_click(s, PlaneClick::View(Pick::Face(FaceRef { body, face })));
    }
    s.align_dialog = Some(d);
    rig.settle();
    (rig, a)
}

/// „Ausrichten“: Fokus auf „180°“, Enter bestätigt, die Leertaste kehrt um.
#[test]
fn enter_confirms_the_alignment() {
    for space in [false, true] {
        let (mut rig, _) = align();
        let flip = beside(&mut rig, "align_dialog", &tr!("align-flip"))[0].0;
        focus(&mut rig, flip);
        if space {
            rig.press(Key::Space);
        }
        rig.press(Key::Enter);
        assert!(!window(&mut rig), "Leertaste {space}");
        let last = rig.st().document.features().last().unwrap().kind.clone();
        let FeatureKind::MoveBodies(m) = last else {
            panic!("{last:?}")
        };
        let planora_feature::Motion::Align { flip, .. } = m.motion else {
            panic!("{m:?}")
        };
        assert_eq!(flip, space);
    }
}

// ---- H6: „180°“ sieht aus wie ein Knopf ---------------------------------------------------------

/// Fläche und Rand des Knopfs in `at`; `None`, wenn dort nichts gezeichnet ist.
fn look(rig: &mut Rig, at: Rect) -> Option<(egui::Color32, egui::Stroke)> {
    type Look = Option<(egui::Color32, egui::Stroke)>;
    fn walk(s: &egui::epaint::Shape, at: Rect, out: &mut Look) {
        match s {
            egui::epaint::Shape::Vec(v) => v.iter().for_each(|s| walk(s, at, out)),
            egui::epaint::Shape::Rect(r)
                if r.rect.expand(1.0).contains_rect(at)
                    && r.rect.height() < at.height() + 6.0
                    && r.rect.width() < at.width() + 6.0
                    && (r.fill != egui::Color32::TRANSPARENT || !r.stroke.is_empty()) =>
            {
                *out = Some((r.fill, r.stroke));
            }
            _ => {}
        }
    }
    let mut out = None;
    for c in rig.shapes() {
        walk(&c, at, &mut out);
    }
    out
}

/// Im Ruhezustand hat „180°“ denselben Rand wie „Ursprung“, umgekehrt ist es hervorgehoben.
#[test]
fn the_flip_button_looks_like_a_button() {
    let (mut rig, _) = align();
    // Zeiger weg vom Fenster.
    rig.frame(vec![egui::Event::PointerMoved(egui::pos2(5.0, 1000.0))]);
    let flip = beside(&mut rig, "align_dialog", &tr!("align-flip"))[0].1;
    let origin = beside(&mut rig, "align_dialog", &tr!("align-slot-to"));
    let origin = origin.last().unwrap().1;
    let rest = look(&mut rig, flip);
    assert!(rest.is_some(), "„180°“ ist nur Text");
    assert_eq!(rest, look(&mut rig, origin), "wie „Ursprung“");
    rig.st().align_dialog.as_mut().unwrap().toggle_flip();
    rig.settle();
    let on = look(&mut rig, flip);
    assert!(on.is_some() && on != rest, "umgekehrt: {on:?} / {rest:?}");
}
