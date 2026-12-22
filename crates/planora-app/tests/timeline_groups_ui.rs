//! Zeitleiste Task 12: Gruppen in der Oberfläche (Spec §4.5, §4.6, §5.5). Das Modell der Gruppen
//! (Erstellen, Auf- und Zuklappen, Umbenennen, Auflösen, Beschriftungen) und die Leiste mit den
//! Rohereignissen eines Fensters ohne Bildschirm.

use egui::{Event, Key, Modifiers, PointerButton, Pos2, Rect, Vec2, pos2, vec2};
use planora_app::commands::run_action;
use planora_app::history_bar::{
    self, GroupView, SelectMods, TimelineItem, can_group, click_group, click_step, create_group,
    items, set_expanded,
};
use planora_app::keymap::{Action, Area, Keymap};
use planora_app::state::AppState;
use planora_app::undo_labels::describe_change;
use planora_app::workspace::Workspace;
use planora_app::{browser, fonts, theme};
use planora_feature::{DropGroup, DropTarget, FeatureId, TimelineGroupId};
use planora_math::DVec3;
use planora_project::config::Config;

const SIZE: Vec2 = vec2(1400.0, 900.0);

const NOT_CONTIGUOUS: &str = "Nur zusammenhängende Schritte lassen sich gruppieren.";
const NESTED: &str = "Gruppen lassen sich nicht verschachteln.";
const MARKER_INSIDE: &str = "Der Marker steht in der Gruppe.";

/// Ein Tab mit `n` unabhängigen Quadern (je ein Rückgängig-Schritt) und ihre Kennungen.
fn boxes(n: usize) -> (Workspace, Vec<FeatureId>) {
    let mut ws = Workspace::new(None, Config::default());
    let mut ids = Vec::new();
    for _ in 0..n {
        let tab = ws.active_tab_mut();
        ids.push(tab.state.create_box(DVec3::splat(1.0)).unwrap());
        tab.observe_history(false);
    }
    (ws, ids)
}

fn select(s: &mut AppState, ids: &[FeatureId]) {
    click_step(s, ids[0], SelectMods::default());
    for id in &ids[1..] {
        click_step(
            s,
            *id,
            SelectMods {
                ctrl: true,
                ..Default::default()
            },
        );
    }
}

/// Gruppe aus `ids` über die Befehlsfunktion; danach ist das Umbenennen beendet (ohne Spur).
fn group(ws: &mut Workspace, ids: &[FeatureId]) -> TimelineGroupId {
    let tab = ws.active_tab_mut();
    select(&mut tab.state, ids);
    let g = create_group(&mut tab.state).unwrap();
    tab.state.timeline_group_rename = None;
    tab.observe_history(false);
    g
}

fn names(s: &AppState) -> Vec<String> {
    s.document
        .timeline_groups()
        .groups
        .iter()
        .map(|g| g.name.clone())
        .collect()
}

#[test]
fn gruppe_erstellen_nur_zusammenhaengend() {
    let (mut ws, ids) = boxes(4);
    let s = &mut ws.active_tab_mut().state;
    select(s, &[ids[0], ids[2]]);
    assert_eq!(can_group(s), Err(NOT_CONTIGUOUS.to_string()));
    let before = s.snapshot();
    assert_eq!(create_group(s), Err(NOT_CONTIGUOUS.to_string()));
    assert_eq!(
        s.message.as_deref(),
        Some(NOT_CONTIGUOUS),
        "der Grund steht in der Meldung"
    );
    assert!(s.document.timeline_groups().is_empty());
    assert!(before.same_content(&s.snapshot()), "nichts geändert");
    assert!(
        s.timeline_group_rename.is_none(),
        "kein Umbenennen ohne Gruppe"
    );
    // Ohne Wahl gibt es nichts zu gruppieren.
    click_step(s, ids[0], SelectMods::default());
    clear(s);
    assert!(can_group(s).is_err());
    // Zusammenhängend geht; auch ein einzelner Schritt.
    select(s, &[ids[1], ids[2]]);
    assert_eq!(can_group(s), Ok(()));
    select(s, &[ids[3]]);
    assert_eq!(can_group(s), Ok(()));
}

fn clear(s: &mut AppState) {
    history_bar::clear_selection(s);
    s.selected_feature = None;
}

#[test]
fn teil_einer_gruppe_oder_ganze_gruppe_sperrt() {
    let (mut ws, ids) = boxes(4);
    let g = group(&mut ws, &[ids[0], ids[1]]);
    let s = &mut ws.active_tab_mut().state;
    // Ein Mitglied und sein Nachbar.
    select(s, &[ids[1], ids[2]]);
    assert_eq!(can_group(s), Err(NESTED.to_string()));
    // Die ganze Gruppe.
    select(s, &[ids[0], ids[1]]);
    assert_eq!(can_group(s), Err(NESTED.to_string()));
    let before = s.snapshot();
    assert_eq!(create_group(s), Err(NESTED.to_string()));
    assert!(before.same_content(&s.snapshot()), "nichts geändert");
    assert_eq!(s.document.timeline_groups().groups.len(), 1);
    // Der Menüpunkt am Schritt sperrt mit demselben Grund.
    assert_eq!(
        history_bar::group_create_blocked(s, ids[0]),
        Some(NESTED.to_string())
    );
    assert_eq!(history_bar::group_create_blocked(s, ids[3]), None);
    // Ein Klick auf die Gruppe wählt alle Mitglieder (sie zählt als ihre Mitglieder).
    clear(s);
    click_group(s, g, SelectMods::default());
    assert_eq!(s.timeline_selection, [ids[0], ids[1]]);
}

#[test]
fn neue_gruppe_ist_aufgeklappt_und_im_umbenennen_modus() {
    let (mut ws, ids) = boxes(3);
    {
        let tab = ws.active_tab_mut();
        select(&mut tab.state, &[ids[0], ids[1]]);
        let order: Vec<_> = tab.state.document.features().iter().map(|f| f.id).collect();
        let g = create_group(&mut tab.state).unwrap();
        let s = &tab.state;
        assert!(s.timeline_expanded.contains(&g), "aufgeklappt");
        assert_eq!(
            s.timeline_group_rename,
            Some((g, "Gruppe1".to_string())),
            "Umbenennen aktiv, mit dem Namen „Gruppe n“"
        );
        assert_eq!(names(s), ["Gruppe1"]);
        let now: Vec<_> = s.document.features().iter().map(|f| f.id).collect();
        assert_eq!(order, now, "keine Reihenfolge ändert sich");
        match &items(s)[0] {
            TimelineItem::Group(v) => {
                assert!(v.expanded);
                assert_eq!(
                    v.members.iter().map(|m| m.id).collect::<Vec<_>>(),
                    [ids[0], ids[1]]
                );
            }
            other => panic!("erst die Gruppe: {other:?}"),
        }
        assert!(matches!(items(s)[1], TimelineItem::Step(_)));
        assert_eq!(items(s).len(), 2);
    }
    // Genau ein Rückgängig-Schritt, benannt „Gruppe erstellen“; danach ist die Gruppe weg.
    let tab = ws.active_tab_mut();
    assert_eq!(tab.undo_label().as_deref(), Some("Gruppe erstellen"));
    tab.observe_history(false);
    tab.undo().unwrap();
    assert!(tab.state.document.timeline_groups().is_empty());
    assert!(
        tab.state.timeline_group_rename.is_none(),
        "das Umbenennen geht mit"
    );
    assert_ne!(
        tab.undo_label().as_deref(),
        Some("Gruppe erstellen"),
        "genau ein Schritt"
    );
    assert!(
        tab.state.document.features().len() == 3,
        "die Quader bleiben"
    );
}

#[test]
fn zuklappen_gesperrt_wenn_marker_innen() {
    let (mut ws, ids) = boxes(4);
    let g = group(&mut ws, &[ids[1], ids[2]]);
    let s = &mut ws.active_tab_mut().state;
    assert!(s.timeline_expanded.contains(&g));
    // Marker zwischen den beiden Mitgliedern: Stelle 2 (erste zwei Schritte aktiv).
    history_bar::move_marker(s, 2).unwrap();
    assert_eq!(set_expanded(s, g, false), Err(MARKER_INSIDE.to_string()));
    assert!(s.timeline_expanded.contains(&g), "bleibt aufgeklappt");
    assert_eq!(s.message.as_deref(), Some(MARKER_INSIDE));
    // Vor und hinter der Gruppe geht es.
    history_bar::move_marker(s, 1).unwrap();
    assert_eq!(set_expanded(s, g, false), Ok(()));
    assert!(!s.timeline_expanded.contains(&g));
    history_bar::move_marker(s, 3).unwrap();
    assert_eq!(set_expanded(s, g, true), Ok(()));
    assert_eq!(
        set_expanded(s, g, false),
        Ok(()),
        "die Stelle 3 liegt hinter dem letzten Mitglied"
    );
    // Eine unbekannte Gruppe.
    assert!(set_expanded(s, TimelineGroupId(99), false).is_err());
}

#[test]
fn umbenennen_enter_uebernimmt_esc_laesst_nichts() {
    let (mut ws, ids) = boxes(3);
    let g = group(&mut ws, &[ids[0], ids[1]]);
    let tab = ws.active_tab_mut();
    let before = tab.state.snapshot();
    let label_before = tab.undo_label();
    // Abbrechen (Esc): nichts bleibt, auch kein Eintrag.
    history_bar::begin_group_rename(&mut tab.state, g);
    tab.state.timeline_group_rename.as_mut().unwrap().1 = "Neu".to_string();
    history_bar::cancel_group_rename(&mut tab.state);
    assert!(tab.state.timeline_group_rename.is_none());
    assert_eq!(names(&tab.state), ["Gruppe1"]);
    assert!(before.same_content(&tab.state.snapshot()));
    assert_eq!(tab.undo_label(), label_before, "kein Rückgängig-Eintrag");
    // Leer heißt alter Name, ebenfalls ohne Eintrag.
    history_bar::begin_group_rename(&mut tab.state, g);
    tab.state.timeline_group_rename.as_mut().unwrap().1 = "   ".to_string();
    history_bar::commit_group_rename(&mut tab.state).unwrap();
    assert_eq!(names(&tab.state), ["Gruppe1"]);
    assert_eq!(tab.undo_label(), label_before);
    // Enter übernimmt: ein Schritt „Gruppe umbenennen“.
    history_bar::begin_group_rename(&mut tab.state, g);
    tab.state.timeline_group_rename.as_mut().unwrap().1 = "Fuß".to_string();
    history_bar::commit_group_rename(&mut tab.state).unwrap();
    assert_eq!(names(&tab.state), ["Fuß"]);
    assert!(tab.state.timeline_group_rename.is_none());
    assert_eq!(tab.undo_label().as_deref(), Some("Gruppe umbenennen"));
    tab.observe_history(false);
    tab.undo().unwrap();
    assert_eq!(names(&tab.state), ["Gruppe1"]);
    // Zu langer Name: Fehler, das Umbenennen bleibt offen, nichts ändert sich.
    history_bar::begin_group_rename(&mut tab.state, g);
    tab.state.timeline_group_rename.as_mut().unwrap().1 = "x".repeat(300);
    assert!(history_bar::commit_group_rename(&mut tab.state).is_err());
    assert!(tab.state.timeline_group_rename.is_some());
    assert_eq!(names(&tab.state), ["Gruppe1"]);
}

#[test]
fn strg_z_beim_umbenennen_bricht_ab_ohne_verlaufsschritt() {
    let (mut ws, ids) = boxes(3);
    let g = group(&mut ws, &[ids[0], ids[1]]);
    let tab = ws.active_tab_mut();
    history_bar::begin_group_rename(&mut tab.state, g);
    tab.state.timeline_group_rename.as_mut().unwrap().1 = "Neu".to_string();
    run_action(&mut ws, Action::Undo);
    let tab = ws.active_tab_mut();
    assert!(
        tab.state.timeline_group_rename.is_none(),
        "das Umbenennen ist abgebrochen"
    );
    assert_eq!(
        names(&tab.state),
        ["Gruppe1"],
        "dieser Druck springt nicht im Verlauf"
    );
    // Der nächste Druck nimmt die Gruppe zurück.
    run_action(&mut ws, Action::Undo);
    assert!(ws.active_tab().state.document.timeline_groups().is_empty());
}

#[test]
fn aufloesen_nur_gruppe_und_mit_inhalt() {
    let (mut ws, ids) = boxes(3);
    let g = group(&mut ws, &[ids[0], ids[1]]);
    // „Nur Gruppe löschen“: die Schritte bleiben, wo sie sind; ein Schritt „Gruppe auflösen“.
    {
        let tab = ws.active_tab_mut();
        history_bar::request_group_delete(&mut tab.state, g);
        assert_eq!(
            tab.state.pending_timeline_group_delete,
            Some(g),
            "erst die Rückfrage"
        );
        assert_eq!(
            tab.state.document.features().len(),
            3,
            "bis zur Antwort bleibt alles"
        );
        tab.state.pending_timeline_group_delete = None;
        history_bar::dissolve_group(&mut tab.state, g).unwrap();
        let order: Vec<_> = tab.state.document.features().iter().map(|f| f.id).collect();
        assert_eq!(order, ids);
        assert!(tab.state.document.timeline_groups().is_empty());
        assert!(!tab.state.timeline_expanded.contains(&g));
        assert_eq!(tab.undo_label().as_deref(), Some("Gruppe auflösen"));
        tab.observe_history(false);
        tab.undo().unwrap();
        assert_eq!(tab.state.document.timeline_groups().groups.len(), 1);
    }
    // „Gruppe und Inhalt löschen“: wie Löschen mehrerer Schritte; die Gruppe fällt mit weg.
    let tab = ws.active_tab_mut();
    history_bar::delete_group_with_content(&mut tab.state, g);
    let left: Vec<_> = tab.state.document.features().iter().map(|f| f.id).collect();
    assert_eq!(left, [ids[2]]);
    assert!(tab.state.document.timeline_groups().is_empty());
    assert_eq!(
        tab.undo_label().as_deref(),
        Some("Feature löschen"),
        "ein Schritt"
    );
    tab.observe_history(false);
    tab.undo().unwrap();
    assert_eq!(
        tab.state.document.features().len(),
        3,
        "mit einem Rückgängig wieder da"
    );
    assert_eq!(tab.state.document.timeline_groups().groups.len(), 1);
}

#[test]
fn klappzustand_kein_rueckgaengig_und_nach_oeffnen_zu() {
    let (mut ws, ids) = boxes(4);
    let g = group(&mut ws, &[ids[1], ids[2]]);
    let tab = ws.active_tab_mut();
    let label = tab.undo_label();
    let before = tab.state.snapshot();
    set_expanded(&mut tab.state, g, false).unwrap();
    set_expanded(&mut tab.state, g, true).unwrap();
    history_bar::toggle_expanded(&mut tab.state, g).unwrap();
    assert!(
        before.same_content(&tab.state.snapshot()),
        "der Klappzustand ist nicht im Bild"
    );
    assert_eq!(tab.undo_label(), label, "kein Rückgängig-Schritt");
    // Gespeichert wird er nicht: Nach dem Öffnen ist alles zu, außer der Gruppe mit dem Marker.
    let snap = tab.state.snapshot();
    let reopened = AppState::from_snapshot(snap.clone()).unwrap();
    assert!(
        reopened.timeline_expanded.is_empty(),
        "Marker am Ende: alles zu"
    );
    let mut inside = AppState::from_snapshot(snap).unwrap();
    history_bar::move_marker(&mut inside, 2).unwrap();
    let snap = inside.snapshot();
    let reopened = AppState::from_snapshot(snap).unwrap();
    let id = reopened.document.timeline_groups().groups[0].id;
    assert_eq!(
        reopened
            .timeline_expanded
            .iter()
            .copied()
            .collect::<Vec<_>>(),
        [id],
        "nur die Gruppe, in der der Marker zwischen zwei Mitgliedern steht"
    );
    match &items(&reopened)[1] {
        TimelineItem::Group(v) => assert!(v.expanded),
        other => panic!("{other:?}"),
    }
}

/// Bild davor, Aktion, Bild danach; liefert den Namen.
fn label(s: &mut AppState, act: impl FnOnce(&mut AppState)) -> String {
    let before = s.snapshot();
    act(s);
    let after = s.snapshot();
    assert!(
        !before.same_content(&after),
        "die Aktion hat nichts geändert"
    );
    describe_change(&before, &after)
}

#[test]
fn undo_beschriftungen_der_gruppen() {
    let (mut ws, ids) = boxes(4);
    let s = &mut ws.active_tab_mut().state;
    select(s, &[ids[0], ids[1]]);
    let mut g = TimelineGroupId(0);
    // Mehr Gruppen bei gleichen Schritten.
    assert_eq!(
        label(s, |s| g = create_group(s).unwrap()),
        "Gruppe erstellen"
    );
    // Gleiche Kennungen, anderer Name.
    s.timeline_group_rename = None;
    assert_eq!(
        label(s, |s| s.document.rename_timeline_group(g, "Fuß").unwrap()),
        "Gruppe umbenennen"
    );
    // Gleiche Reihenfolge, andere Mitglieder: ein Randmitglied an derselben Stelle aus der Klammer.
    assert_eq!(
        label(s, |s| {
            s.document
                .move_steps(&[ids[1]], DropTarget::Before(ids[2]), DropGroup::Outside)
                .unwrap();
        }),
        "Schritte verschieben"
    );
    // Und wieder hinein: auch die Mitglieder.
    assert_eq!(
        label(s, |s| {
            s.document
                .move_steps(&[ids[1]], DropTarget::Before(ids[2]), DropGroup::Into(g))
                .unwrap();
        }),
        "Schritte verschieben"
    );
    // Weniger Gruppen bei gleichen Schritten.
    assert_eq!(
        label(s, |s| s.document.dissolve_timeline_group(g).unwrap()),
        "Gruppe auflösen"
    );
    // Umordnen mit Gruppen bleibt „Schritte verschieben“ (Schritte haben Vorrang).
    select(s, &[ids[0], ids[1]]);
    let g = create_group(s).unwrap();
    s.timeline_group_rename = None;
    assert_eq!(
        label(s, |s| {
            s.document
                .move_steps(&[ids[3]], DropTarget::Before(ids[0]), DropGroup::Outside)
                .unwrap();
        }),
        "Schritte verschieben"
    );
    let _ = g;
}

#[test]
fn gruppe_erstellen_ist_belegbar() {
    let km = Keymap::defaults();
    assert!(
        km.bindings(Action::TimelineGroupCreate).is_empty(),
        "keine Voreinstellung"
    );
    assert_eq!(Action::TimelineGroupCreate.area(), Area::Model);
    assert_eq!(
        Action::TimelineGroupCreate.id(),
        "zeitleiste.gruppe_erstellen"
    );
    // Die Taste führt „Gruppe erstellen“ mit der Wahl aus.
    let (mut ws, ids) = boxes(3);
    select(&mut ws.active_tab_mut().state, &[ids[1], ids[2]]);
    run_action(&mut ws, Action::TimelineGroupCreate);
    let s = &ws.active_tab().state;
    assert_eq!(s.document.timeline_groups().groups.len(), 1);
    assert_eq!(
        s.document.timeline_groups().groups[0].members,
        [ids[1], ids[2]]
    );
    // Nicht erlaubt: nichts ändert sich, der Grund steht in der Meldung.
    let s = &mut ws.active_tab_mut().state;
    select(s, &[ids[0], ids[1]]);
    run_action(&mut ws, Action::TimelineGroupCreate);
    let s = &ws.active_tab().state;
    assert_eq!(s.document.timeline_groups().groups.len(), 1);
    assert_eq!(s.message.as_deref(), Some(NESTED));
}

#[test]
fn schlechtester_zustand_einer_gruppe_fehler_vor_warnung() {
    use history_bar::StepState;
    let (mut ws, ids) = boxes(3);
    group(&mut ws, &[ids[0], ids[1], ids[2]]);
    let s = &mut ws.active_tab_mut().state;
    let view = |s: &AppState| -> GroupView {
        match items(s).remove(0) {
            TimelineItem::Group(g) => g,
            other => panic!("{other:?}"),
        }
    };
    assert_eq!(view(s).worst, StepState::Active);
    browser::set_suppressed_many(s, &ids, true).unwrap();
    assert_eq!(view(s).worst, StepState::Inactive, "alle abgeblendet");
    browser::set_suppressed_many(s, &ids[..1], false).unwrap();
    assert_eq!(view(s).worst, StepState::Active, "nicht alle abgeblendet");
    // Gruppe unterdrücken: alle oder keine.
    let g = view(s).id;
    history_bar::suppress_group(s, g).unwrap();
    assert!(
        ids.iter()
            .all(|i| s.document.feature(*i).unwrap().suppressed)
    );
    history_bar::suppress_group(s, g).unwrap();
    assert!(
        ids.iter()
            .all(|i| !s.document.feature(*i).unwrap().suppressed)
    );
}

// ---------- die Leiste ----------

/// Fenster mit eigener Zeit.
struct Win {
    ctx: egui::Context,
    time: f64,
}

impl Win {
    fn new() -> Win {
        let ctx = egui::Context::default();
        ctx.set_fonts(fonts::definitions());
        theme::apply(&ctx, true);
        Win { ctx, time: 0.0 }
    }

    fn frame(&mut self, s: &mut AppState, events: Vec<Event>) -> String {
        self.time += 1.0 / 60.0;
        let raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SIZE)),
            time: Some(self.time),
            events,
            ..Default::default()
        };
        let out = self
            .ctx
            .run_ui(raw, |ui| history_bar::show(ui.ctx(), &mut *s));
        let texts = planora_app::testing::collect_texts(&out);
        out.drop_without_applying_deltas();
        texts
    }

    fn settle(&mut self, s: &mut AppState) -> String {
        let mut t = String::new();
        for _ in 0..4 {
            t = self.frame(s, vec![]);
        }
        t
    }

    fn click(&mut self, s: &mut AppState, p: Pos2) {
        for events in [
            vec![Event::PointerMoved(p)],
            vec![button(p, true)],
            vec![button(p, false)],
            vec![],
        ] {
            self.frame(s, events);
        }
    }

    fn key(&mut self, s: &mut AppState, key: Key) {
        let ev = |pressed| Event::Key {
            key,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: Modifiers::NONE,
        };
        self.frame(s, vec![ev(true), ev(false)]);
        self.frame(s, vec![]);
    }

    fn rects(&self) -> history_bar::BarRects {
        history_bar::bar_rects(&self.ctx)
    }
}

fn button(p: Pos2, pressed: bool) -> Event {
    Event::PointerButton {
        pos: p,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    }
}

#[test]
fn leiste_zeigt_zugeklappte_gruppe_als_ein_eintrag() {
    let (mut ws, ids) = boxes(4);
    let g = group(&mut ws, &[ids[1], ids[2]]);
    let s = &mut ws.active_tab_mut().state;
    set_expanded(s, g, false).unwrap();
    let mut win = Win::new();
    let texts = win.settle(s);
    let r = win.rects();
    let shown: Vec<FeatureId> = r.steps.iter().map(|(i, _)| *i).collect();
    assert_eq!(
        shown,
        [ids[0], ids[3]],
        "die Mitglieder haben keine eigene Fläche"
    );
    assert_eq!(r.groups.len(), 1);
    assert!(!r.groups[0].expanded);
    assert!(
        texts.contains("Gruppe1"),
        "der Name steht am Eintrag: {texts}"
    );
    // Plus klappt auf: die Mitglieder stehen einzeln, das Minus ersetzt das Plus.
    win.click(s, r.groups[0].toggle.center());
    assert!(s.timeline_expanded.contains(&g));
    let r = win.rects();
    let shown: Vec<FeatureId> = r.steps.iter().map(|(i, _)| *i).collect();
    assert_eq!(shown, ids);
    assert!(r.groups[0].expanded);
    assert!(
        r.groups[0].whole.contains(r.steps[1].1.center()),
        "die Klammer umfasst die Mitglieder"
    );
    assert!(!r.groups[0].whole.contains(r.steps[0].1.center()));
    // Minus klappt zu; kein Rückgängig-Schritt.
    let label = ws.active_tab().undo_label();
    let s = &mut ws.active_tab_mut().state;
    win.click(s, r.groups[0].toggle.center());
    assert!(!s.timeline_expanded.contains(&g));
    assert_eq!(ws.active_tab().undo_label(), label);
}

#[test]
fn minus_bei_marker_innen_sagt_den_grund() {
    let (mut ws, ids) = boxes(3);
    let g = group(&mut ws, &[ids[0], ids[1]]);
    let s = &mut ws.active_tab_mut().state;
    history_bar::move_marker(s, 1).unwrap();
    let mut win = Win::new();
    win.settle(s);
    let r = win.rects();
    win.click(s, r.groups[0].toggle.center());
    assert!(s.timeline_expanded.contains(&g), "bleibt aufgeklappt");
    assert_eq!(s.message.as_deref(), Some(MARKER_INSIDE));
}

#[test]
fn namensfeld_enter_uebernimmt_esc_und_fokusverlust_brechen_ab() {
    for how in ["enter", "esc", "klick-daneben"] {
        let (mut ws, ids) = boxes(3);
        let tab = ws.active_tab_mut();
        select(&mut tab.state, &[ids[0], ids[1]]);
        let g = create_group(&mut tab.state).unwrap();
        tab.observe_history(false);
        let label = tab.undo_label();
        let s = &mut tab.state;
        let mut win = Win::new();
        win.settle(s);
        // Der Fokus liegt im Feld; getippter Text ersetzt den ganzen Namen.
        win.frame(s, vec![Event::Text("Fuß".to_string())]);
        win.frame(s, vec![]);
        assert_eq!(
            s.timeline_group_rename.as_ref().map(|r| r.1.as_str()),
            Some("Fuß"),
            "{how}: getippt"
        );
        match how {
            "enter" => win.key(s, Key::Enter),
            "esc" => win.key(s, Key::Escape),
            _ => {
                let at = win.rects().steps[2].1.center();
                win.click(s, at);
            }
        }
        win.settle(s);
        assert!(
            s.timeline_group_rename.is_none(),
            "{how}: das Umbenennen endet"
        );
        let name = s.document.timeline_groups().group(g).unwrap().name.clone();
        if how == "enter" {
            assert_eq!(name, "Fuß");
        } else {
            assert_eq!(name, "Gruppe1", "{how}: der Name bleibt");
            assert_eq!(
                ws.active_tab().undo_label(),
                label,
                "{how}: keine Spur im Verlauf"
            );
        }
    }
}

#[test]
fn rueckfrage_loeschen_an_der_gruppe() {
    let (mut ws, ids) = boxes(3);
    let g = group(&mut ws, &[ids[0], ids[1]]);
    let s = &mut ws.active_tab_mut().state;
    history_bar::request_group_delete(s, g);
    let mut win = Win::new();
    let texts = win.settle(s);
    for want in [
        "Gruppe löschen",
        "Nur Gruppe löschen",
        "Gruppe und Inhalt löschen",
        "Abbrechen",
    ] {
        assert!(texts.contains(want), "{want} fehlt: {texts}");
    }
    // Esc bricht ab: nichts ändert sich.
    win.key(s, Key::Escape);
    assert_eq!(s.pending_timeline_group_delete, None);
    assert_eq!(s.document.features().len(), 3);
    assert_eq!(s.document.timeline_groups().groups.len(), 1);
}

#[test]
fn kontextmenue_der_gruppe_und_des_schritts() {
    let (mut ws, ids) = boxes(3);
    let g = group(&mut ws, &[ids[0], ids[1]]);
    let s = &mut ws.active_tab_mut().state;
    assert_eq!(
        history_bar::group_menu_labels(s, g),
        [
            "Gruppe zuklappen",
            "Umbenennen",
            "Unterdrücken",
            "In Browser suchen",
            "Löschen"
        ]
    );
    set_expanded(s, g, false).unwrap();
    assert_eq!(history_bar::group_menu_labels(s, g)[0], "Gruppe aufklappen");
    browser::set_suppressed_many(s, &ids[..2], true).unwrap();
    assert_eq!(history_bar::group_menu_labels(s, g)[2], "Aktivieren");
    // Der Schritt bekommt als siebten Punkt (nach „In Fenster suchen“, TP 8 E3) „Gruppe
    // erstellen“, auch bei nur einem Schritt.
    let labels = history_bar::step_menu_labels(s, ids[2]);
    assert_eq!(labels[6], "Gruppe erstellen", "{labels:?}");
    assert_eq!(history_bar::group_create_blocked(s, ids[2]), None);
}

#[test]
fn gruppe_ist_kein_schritt_der_leiste_in_items() {
    let (mut ws, ids) = boxes(5);
    let g = group(&mut ws, &[ids[1], ids[2]]);
    let s = &ws.active_tab().state;
    let it = items(s);
    assert_eq!(it.len(), 4);
    let flat: usize = it
        .iter()
        .map(|i| match i {
            TimelineItem::Step(_) => 1,
            TimelineItem::Group(v) => v.members.len(),
        })
        .sum();
    assert_eq!(flat, 5);
    match &it[1] {
        TimelineItem::Group(v) => {
            assert_eq!(v.id, g);
            assert_eq!(v.name, "Gruppe1");
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(
        history_bar::group_label(match &it[1] {
            TimelineItem::Group(v) => v,
            _ => unreachable!(),
        }),
        "Gruppe Gruppe1, 2 Schritte, aufgeklappt"
    );
}

#[test]
fn gruppe_mit_einem_schritt_sagt_1_schritt() {
    let (mut ws, ids) = boxes(2);
    let g = group(&mut ws, &[ids[0]]);
    let s = &mut ws.active_tab_mut().state;
    match &items(s)[0] {
        TimelineItem::Group(v) => assert_eq!(
            history_bar::group_label(v),
            "Gruppe Gruppe1, 1 Schritt, aufgeklappt"
        ),
        other => panic!("{other:?}"),
    }
    history_bar::request_group_delete(s, g);
    let mut win = Win::new();
    let texts = win.settle(s);
    assert!(texts.contains("mit ihrem 1 Schritt gelöscht"), "{texts}");
    assert!(!texts.contains("1 Schritten"), "{texts}");
}

#[test]
fn doppelklick_auf_den_namen_startet_das_umbenennen() {
    let (mut ws, ids) = boxes(3);
    let g = group(&mut ws, &[ids[0], ids[1]]);
    let label = ws.active_tab().undo_label();
    let s = &mut ws.active_tab_mut().state;
    let mut win = Win::new();
    win.settle(s);
    let head = win.rects().groups[0].head;
    let at = pos2(head.right() - 6.0, head.center().y);
    assert!(s.timeline_group_rename.is_none());
    win.click(s, at);
    win.click(s, at);
    assert_eq!(s.timeline_group_rename.as_ref().map(|r| r.0), Some(g));
    assert_eq!(
        ws.active_tab().undo_label(),
        label,
        "noch keine Spur im Verlauf"
    );
}

// ---------- Task 13: Marker, Abspielen und Unterdrücken mit Gruppen ----------

/// Vier Quader, b und c gruppiert und zugeklappt (Marker am Ende).
fn collapsed_bc() -> (Workspace, Vec<FeatureId>, TimelineGroupId) {
    let (mut ws, ids) = boxes(4);
    let g = group(&mut ws, &[ids[1], ids[2]]);
    set_expanded(&mut ws.active_tab_mut().state, g, false).unwrap();
    (ws, ids, g)
}

fn knopf(r: &history_bar::BarRects, name: &str) -> Pos2 {
    r.buttons
        .iter()
        .find(|b| b.0 == name)
        .unwrap_or_else(|| panic!("Knopf {name}"))
        .1
        .center()
}

#[test]
fn zugeklappte_gruppe_wird_beim_vor_und_zurueck_uebersprungen() {
    let (mut ws, _, g) = collapsed_bc();
    let s = &mut ws.active_tab_mut().state;
    history_bar::move_marker(s, 1).unwrap();
    // Modell (auch die belegbaren Befehle „Schritt vor/zurück“ laufen darüber).
    history_bar::step(s, true).unwrap();
    assert_eq!(history_bar::marker_position(s), 3, "über b und c hinweg");
    history_bar::step(s, false).unwrap();
    assert_eq!(history_bar::marker_position(s), 1, "zurück vor die Gruppe");
    // Die Knöpfe der Leiste.
    let mut win = Win::new();
    win.settle(s);
    let r = win.rects();
    win.click(s, knopf(&r, "Einen Schritt vor"));
    assert_eq!(history_bar::marker_position(s), 3);
    win.click(s, knopf(&r, "Einen Schritt zurück"));
    assert_eq!(history_bar::marker_position(s), 1);
    // Pfeiltasten am Marker (der Klick auf den Marker gibt ihm den Fokus).
    let m = win.rects().marker.center();
    win.click(s, m);
    win.key(s, Key::ArrowRight);
    assert_eq!(history_bar::marker_position(s), 3, "Pfeil rechts");
    win.key(s, Key::ArrowLeft);
    assert_eq!(history_bar::marker_position(s), 1, "Pfeil links");
    assert!(!s.timeline_expanded.contains(&g), "bleibt zugeklappt");
    // Aufgeklappt gilt wieder jeder Schritt.
    set_expanded(s, g, true).unwrap();
    history_bar::step(s, true).unwrap();
    assert_eq!(history_bar::marker_position(s), 2);
}

#[test]
fn abspielen_springt_ueber_die_gruppe() {
    let (mut ws, _, _) = collapsed_bc();
    let s = &mut ws.active_tab_mut().state;
    history_bar::to_start(s).unwrap();
    let mut win = Win::new();
    win.settle(s);
    let play = knopf(&win.rects(), "Abspielen");
    win.click(s, play);
    let mut seen = vec![history_bar::marker_position(s)];
    for _ in 0..400 {
        win.frame(s, vec![]);
        let p = history_bar::marker_position(s);
        if seen.last() != Some(&p) {
            seen.push(p);
        }
        if !history_bar::is_playing(&win.ctx) {
            break;
        }
    }
    assert!(!history_bar::is_playing(&win.ctx), "zu Ende: {seen:?}");
    assert_eq!(seen, [0, 1, 3, 4], "die Gruppe zählt als ein Schritt");
}

#[test]
fn marker_hierhin_fehlt_an_der_gruppe() {
    let (mut ws, ids, g) = collapsed_bc();
    let s = &mut ws.active_tab_mut().state;
    let marker_here = "Marker hierhin";
    assert!(
        !history_bar::group_menu_labels(s, g)
            .iter()
            .any(|l| l == marker_here),
        "nicht an der zugeklappten Gruppe"
    );
    set_expanded(s, g, true).unwrap();
    assert!(
        !history_bar::group_menu_labels(s, g)
            .iter()
            .any(|l| l == marker_here),
        "auch nicht an der aufgeklappten (dort steht er an den Mitgliedern)"
    );
    assert!(
        history_bar::step_menu_labels(s, ids[1])
            .iter()
            .any(|l| l == marker_here),
        "am Mitglied der aufgeklappten Gruppe"
    );
    // Der Marker steht nie in einer zugeklappten Gruppe: Kommt er von anderswo hinein (etwa
    // „Marker hierhin“ im Browser), klappt sie auf.
    set_expanded(s, g, false).unwrap();
    history_bar::marker_here(s, ids[1]).unwrap();
    assert_eq!(history_bar::marker_position(s), 2);
    assert!(s.timeline_expanded.contains(&g), "aufgeklappt");
}

#[test]
fn gruppe_unterdruecken_ein_schritt_aktivieren_ebenso() {
    let (mut ws, ids, g) = collapsed_bc();
    let members = [ids[1], ids[2]];
    let suppressed = |ws: &Workspace| -> Vec<bool> {
        members
            .iter()
            .map(|i| {
                ws.active_tab()
                    .state
                    .document
                    .feature(*i)
                    .unwrap()
                    .suppressed
            })
            .collect()
    };
    // Ein Mitglied schon unterdrückt: Die Gruppe unterdrückt alle (nicht umschalten je Schritt).
    browser::set_suppressed_many(&mut ws.active_tab_mut().state, &members[..1], true).unwrap();
    ws.active_tab_mut().observe_history(false);
    let undo = ws.active_tab().history().undo_len();
    history_bar::suppress_group(&mut ws.active_tab_mut().state, g).unwrap();
    ws.active_tab_mut().observe_history(false);
    assert_eq!(suppressed(&ws), [true, true], "alle unterdrückt");
    assert_eq!(
        ws.active_tab().history().undo_len(),
        undo + 1,
        "ein Schritt"
    );
    // Alle unterdrückt: Die Gruppe aktiviert alle, wieder ein Schritt.
    history_bar::suppress_group(&mut ws.active_tab_mut().state, g).unwrap();
    ws.active_tab_mut().observe_history(false);
    assert_eq!(suppressed(&ws), [false, false], "alle aktiv");
    assert_eq!(
        ws.active_tab().history().undo_len(),
        undo + 2,
        "ein Schritt"
    );
    // Ein Rückgängig nimmt das Aktivieren ganz zurück.
    ws.active_tab_mut().undo().unwrap();
    assert_eq!(suppressed(&ws), [true, true]);
    // Über das Kontextmenü der Leiste: derselbe Weg.
    assert_eq!(
        history_bar::group_menu_labels(&ws.active_tab().state, g)[2],
        "Aktivieren"
    );
}

#[test]
fn abzeichen_zeigt_schlimmstes_mitglied() {
    use history_bar::StepState;
    use planora_app::state::StandardPlane;
    use planora_feature::{FeatureKind, ProfileSel, SketchPlane};
    use planora_math::DVec2;
    let mut ws = Workspace::new(None, Config::default());
    let s = &mut ws.active_tab_mut().state;
    // Quader, Skizze mit Projektion (Warnung nach verlorenem Bezug), Skizze und Extrusion
    // (Fehler: Profil fehlt). Die Warnung steht vor dem Fehler.
    s.create_box(DVec3::new(10.0, 20.0, 5.0)).unwrap();
    let warn = s
        .add_sketch(SketchPlane::Standard(StandardPlane::XY))
        .unwrap();
    s.open_sketch(warn).unwrap();
    let solid = s.bodies[0].solid.clone();
    let projected = solid
        .edges
        .iter()
        .any(|(edge, _)| s.project_edge_into_sketch(0, edge).is_ok());
    assert!(projected, "eine Kante liegt in der Skizzenebene");
    s.close_sketch();
    s.document
        .update(warn, |k| {
            if let FeatureKind::Sketch(sf) = k {
                let m = sf.sketch.add_point(80.0, 80.0).unwrap();
                let circle = sf.sketch.add_circle(m, 3.0).unwrap();
                for copy in &mut sf.copies {
                    if copy.curve().is_some() {
                        copy.target = planora_feature::CopyTarget::Curve(circle);
                    }
                }
            }
        })
        .unwrap();
    let sk = s
        .add_sketch(SketchPlane::Standard(StandardPlane::XY))
        .unwrap();
    s.open_sketch(sk).unwrap();
    s.session_sketch_mut()
        .unwrap()
        .1
        .add_rectangle(DVec2::new(50.0, 50.0), DVec2::new(55.0, 55.0))
        .unwrap();
    s.close_sketch();
    let e = s.extrude_sketch(sk, 0, 2.0).unwrap();
    let set_profile = |s: &mut AppState, i: usize| {
        s.document
            .update(e, |k| {
                if let FeatureKind::Extrude { profiles, .. } = k {
                    *profiles = ProfileSel::Index(i);
                }
            })
            .unwrap();
        s.refresh();
    };
    set_profile(s, 7);
    ws.active_tab_mut().observe_history(false);
    let g = group(&mut ws, &[warn, sk, e]);
    let s = &mut ws.active_tab_mut().state;
    set_expanded(s, g, false).unwrap();
    let worst = |s: &AppState| match items(s).remove(1) {
        TimelineItem::Group(v) => v.worst,
        other => panic!("{other:?}"),
    };
    assert!(
        matches!(worst(s), StepState::Error(_)),
        "Fehler vor Warnung: {:?}",
        worst(s)
    );
    // Ohne Fehler bleibt die Warnung.
    set_profile(s, 0);
    assert!(matches!(worst(s), StepState::Warning(_)), "{:?}", worst(s));
}

// ---------- Task 13 Fix 1: der Marker steht nie in einer zugeklappten Gruppe ----------

#[test]
fn rueckgaengig_und_wiederholen_klappen_die_gruppe_des_markers_auf() {
    let (mut ws, ids) = boxes(4);
    let g = group(&mut ws, &[ids[1], ids[2]]);
    // Marker in die Gruppe (2), dann ans Ende, dann zuklappen.
    history_bar::move_marker(&mut ws.active_tab_mut().state, 2).unwrap();
    ws.active_tab_mut().observe_history(false);
    history_bar::to_end(&mut ws.active_tab_mut().state).unwrap();
    ws.active_tab_mut().observe_history(false);
    set_expanded(&mut ws.active_tab_mut().state, g, false).unwrap();
    // Strg+Z holt den Marker in die Gruppe zurück: Sie klappt auf.
    ws.active_tab_mut().undo().unwrap();
    let s = &ws.active_tab().state;
    assert_eq!(history_bar::marker_position(s), 2);
    assert!(
        s.timeline_expanded.contains(&g),
        "nach Rückgängig aufgeklappt"
    );
    // Wiederholen bringt ihn ans Ende; zuklappen; Rückgängig: wieder aufgeklappt.
    ws.active_tab_mut().redo().unwrap();
    set_expanded(&mut ws.active_tab_mut().state, g, false).unwrap();
    ws.active_tab_mut().undo().unwrap();
    assert!(ws.active_tab().state.timeline_expanded.contains(&g));
    // Wiederholen in die Gruppe hinein: vom Anfang in die Gruppe, Rückgängig, zuklappen,
    // Wiederholen.
    history_bar::to_start(&mut ws.active_tab_mut().state).unwrap();
    ws.active_tab_mut().observe_history(false);
    history_bar::move_marker(&mut ws.active_tab_mut().state, 2).unwrap();
    ws.active_tab_mut().observe_history(false);
    ws.active_tab_mut().undo().unwrap();
    set_expanded(&mut ws.active_tab_mut().state, g, false).unwrap();
    assert!(!ws.active_tab().state.timeline_expanded.contains(&g));
    ws.active_tab_mut().redo().unwrap();
    let s = &ws.active_tab().state;
    assert_eq!(history_bar::marker_position(s), 2);
    assert!(
        s.timeline_expanded.contains(&g),
        "nach Wiederholen aufgeklappt"
    );
}

#[test]
fn bearbeiten_eines_mitglieds_klappt_die_gruppe_auf() {
    let (mut ws, ids, g) = collapsed_bc();
    // Doppelklick auf das erste Mitglied: Der Marker springt dahinter (jump_marker, Spec §4.10),
    // also zwischen die Mitglieder.
    history_bar::open_step(&mut ws, ids[1]);
    let s = &ws.active_tab().state;
    assert_eq!(s.document.marker(), 2);
    assert!(s.timeline_expanded.contains(&g), "aufgeklappt");
}

#[test]
fn rueckgaengig_nach_nur_gruppe_loeschen_klappt_die_gruppe_des_markers_auf() {
    let (mut ws, ids) = boxes(4);
    let g = group(&mut ws, &[ids[1], ids[2]]);
    history_bar::move_marker(&mut ws.active_tab_mut().state, 2).unwrap();
    ws.active_tab_mut().observe_history(false);
    // „Nur Gruppe löschen“: Die Gruppe fällt weg, der Marker bleibt bei 2.
    history_bar::dissolve_group(&mut ws.active_tab_mut().state, g).unwrap();
    ws.active_tab_mut().observe_history(false);
    assert!(ws.active_tab().state.document.timeline_groups().is_empty());
    // Strg+Z holt nur die Gruppe zurück (ohne Neuberechnung): Sie ist aufgeklappt, weil der
    // Marker in ihr steht.
    ws.active_tab_mut().undo().unwrap();
    let s = &ws.active_tab().state;
    assert!(
        s.document.timeline_groups().group(g).is_some(),
        "Gruppe zurück"
    );
    assert_eq!(history_bar::marker_position(s), 2);
    assert!(s.timeline_expanded.contains(&g), "aufgeklappt");
}
