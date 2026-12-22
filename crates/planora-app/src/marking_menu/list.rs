//! Liste des Markierungsmenüs (TP 8 E3, Spec §5.5): die Befehle, die in Fusion beim Rechtsklick
//! unter dem Rad stehen. Hier nur das Modell (welche Einträge in welcher Reihenfolge) und die
//! Wahl unter dem Zeiger (§5.1); das Rad samt Liste zeichnet und schaltet Task 9. Bis dahin
//! zeichnen die heutigen Kontextmenüs diese Liste als schlichtes Menü ([`show_plain`]).
//!
//! Das Ziel ist das zuletzt gewählte Element. Sind mehrere Arten gewählt, bleiben nur Einträge,
//! die in der Zeile jeder gewählten Art stehen. Läuft ein Befehl, gelten nur OK und Abbrechen.
//! Einträge, für die es noch keine Aktion gibt (Drehpunkt, Umbenennen, Element bearbeiten,
//! Profilskizze bearbeiten), fehlen; ihre Aktionen bringen spätere Aufgaben.

use crate::appearance_dialog::{AppearanceRemoval, any_override, face_ref_of};
use crate::command_box::{HitAction, pins};
use crate::keymap::{Action, Area};
use crate::material_dialog::{MaterialRemoval, any_assigned, keys_of};
use crate::sketch_state::Item;
use crate::state::{AppState, pick_body_of};
use crate::workspace::Workspace;
use planora_drawing::BodyKey;
use planora_feature::FeatureId;
use planora_i18n::tr;
use planora_render::Pick;

/// Ein Eintrag der Liste.
#[derive(Clone, Debug, PartialEq)]
pub enum ListItem {
    /// Ein Befehl des Katalogs; Name, Kürzel, Grau und Grund liefern Katalog und Belegung.
    Action(Action),
    /// Ein angehefteter Plug-in-Befehl (nur am Ende von „nichts gewählt“).
    Plugin(String),
    /// Ein Sondereintrag mit eigenem Text und eigener Ausführung.
    Custom(CustomItem),
    /// Trennstrich zwischen zwei Gruppen.
    Separator,
}

/// Was ein Sondereintrag tut.
#[derive(Clone, Debug, PartialEq)]
pub enum CustomKind {
    /// „Auswahlsatz erstellen“ aus der Auswahl.
    CreateSelectionSet,
    /// „Material entfernen“ für die Körper der Auswahl.
    RemoveMaterial(Vec<BodyKey>),
    /// „Erscheinungsbild entfernen“ für die Körper der Auswahl.
    RemoveAppearance(Vec<BodyKey>),
    /// „Erscheinungsbild der Fläche entfernen“ (Fläche unter dem Rechtsklick).
    RemoveFaceAppearance(AppearanceRemoval),
    /// Haken „Maße anzeigen“ der fertigen Skizze.
    ShowDimensions(FeatureId),
    /// „Leinwand bearbeiten“ (Menü der Leinwand im Browser).
    CanvasEdit(FeatureId),
    /// „Umbenennen“ der Leinwand.
    CanvasRename(FeatureId),
}

/// Ein Sondereintrag: eigener Text, optional mit Haken, und eine Ausführung ([`CustomItem::run`]).
#[derive(Clone, Debug, PartialEq)]
pub struct CustomItem {
    pub kind: CustomKind,
    pub label: String,
    /// `Some(an)`: Eintrag mit Haken.
    pub checked: Option<bool>,
    /// Gesperrt (alte Version) heißt gedämpft und ohne Wirkung.
    pub enabled: bool,
    /// Warum der Eintrag gesperrt ist (Hinweistext), falls bekannt.
    pub reason: Option<String>,
}

impl CustomItem {
    /// Führt den Eintrag aus; je ein Befehl, ein Rückgängig-Schritt (er entsteht im
    /// jeweiligen Weg, den auch die Menüs der Fenster gehen).
    pub fn run(&self, state: &mut AppState) {
        if !self.enabled {
            return;
        }
        match &self.kind {
            CustomKind::CreateSelectionSet => {
                let _ = state.create_selection_set();
            }
            CustomKind::RemoveMaterial(keys) => {
                state.material_removal = Some(MaterialRemoval::Bodies(keys.clone()));
            }
            CustomKind::RemoveAppearance(keys) => {
                state.appearance_removal = Some(AppearanceRemoval::Bodies(keys.clone()));
            }
            CustomKind::RemoveFaceAppearance(r) => {
                state.appearance_removal = Some(r.clone());
            }
            CustomKind::ShowDimensions(id) => state.toggle_finished_dimensions(*id),
            CustomKind::CanvasEdit(id) => crate::browser::edit(state, *id),
            CustomKind::CanvasRename(id) => {
                if let Some(f) = state.document.feature(*id) {
                    state.rename_draft = Some((*id, f.name.clone()));
                }
            }
        }
    }
}

/// Die Art eines gewählten Elements; jede hat ihre Zeile in §5.5.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    /// Körper und Körperecke.
    Body,
    Face,
    Edge,
    /// Kurve oder Punkt einer fertigen Skizze.
    Sketch,
    Canvas,
    Plane,
    Axis,
    Point,
    OriginPlane,
}

fn kind_of(p: Pick) -> Kind {
    match p {
        Pick::Body(_) | Pick::Vertex { .. } => Kind::Body,
        Pick::Face(_) => Kind::Face,
        Pick::Edge(_) => Kind::Edge,
        Pick::SketchCurve { .. } | Pick::SketchPoint { .. } => Kind::Sketch,
        Pick::Canvas(_) => Kind::Canvas,
        Pick::Plane(_) => Kind::Plane,
        Pick::Axis(_) => Kind::Axis,
        Pick::Point(_) => Kind::Point,
        Pick::OriginPlane(_) => Kind::OriginPlane,
    }
}

fn act(a: Action) -> ListItem {
    ListItem::Action(a)
}

fn custom(state: &AppState, kind: CustomKind, label: String, checked: Option<bool>) -> ListItem {
    ListItem::Custom(CustomItem {
        kind,
        label,
        checked,
        enabled: !state.read_only_view,
        reason: state
            .read_only_view
            .then(|| tr!("shell-old-version-readonly")),
    })
}

fn ok_cancel() -> Vec<ListItem> {
    vec![act(Action::MarkingOk), act(Action::MarkingCancel)]
}

fn set_entry(state: &AppState) -> ListItem {
    custom(
        state,
        CustomKind::CreateSelectionSet,
        tr!("selection-set-create"),
        None,
    )
}

fn find(items: &[Action]) -> Vec<ListItem> {
    items.iter().copied().map(act).collect()
}

/// „Material entfernen“, wenn einer der gewählten Körper eigenes Material hat (in alten Versionen
/// gedämpft).
fn remove_material(state: &AppState) -> Option<ListItem> {
    let keys = keys_of(state, &state.body_selection());
    any_assigned(state, &keys).then(|| {
        custom(
            state,
            CustomKind::RemoveMaterial(keys),
            tr!("menu-remove-material"),
            None,
        )
    })
}

/// „Erscheinungsbild entfernen“, wenn einer der gewählten Körper eine Überschreibung hat.
fn remove_appearance(state: &AppState) -> Option<ListItem> {
    let keys = keys_of(state, &state.body_selection());
    any_override(state, &keys).then(|| {
        custom(
            state,
            CustomKind::RemoveAppearance(keys),
            tr!("menu-remove-appearance"),
            None,
        )
    })
}

/// „Erscheinungsbild der Fläche entfernen“, wenn die Fläche unter dem Rechtsklick eine eigene
/// Überschreibung hat.
fn remove_face_appearance(state: &AppState) -> Option<ListItem> {
    let (b, f) = state.body_pick_face?;
    let key = *keys_of(state, &[b]).first()?;
    state.document.face_appearance(key, f)?;
    let r = face_ref_of(state, b, f)?;
    Some(custom(
        state,
        CustomKind::RemoveFaceAppearance(AppearanceRemoval::Face(key, r)),
        tr!("menu-remove-face-appearance"),
        None,
    ))
}

/// „Physisches Material …“, „Erscheinungsbild …“ und „Eigenschaften“ samt den Entfernen-Einträgen,
/// wo sie gelten. Körper, Fläche, Kante und Ecke haben sie alle: Das heutige Menü bot sie bei jedem
/// Rechtsklick auf einen Körper (Spec §5.5: kein Eintrag fällt weg). Für Fläche und Kante weicht das
/// von der Zeile in Fusion ab (offene-punkte.md).
fn material_group(state: &AppState) -> Vec<ListItem> {
    let mut g = vec![act(Action::PhysicalMaterial)];
    g.extend(remove_material(state));
    g.push(act(Action::Appearance));
    g.extend(remove_appearance(state));
    g.extend(remove_face_appearance(state));
    g.push(act(Action::Properties));
    g
}

/// Die Gruppen der Zeile `kind` (Trennstriche stehen zwischen den Gruppen).
fn row(state: &AppState, kind: Kind) -> Vec<Vec<ListItem>> {
    use Action as A;
    let set = set_entry(state);
    let head = || {
        let mut v = ok_cancel();
        v.push(set.clone());
        v
    };
    let vis_sel = || find(&[A::ToggleVisibility, A::ToggleSelectable]);
    let search3 = || find(&[A::FindInBrowser, A::FindInWindow, A::FindInTimeline]);
    let search2 = || find(&[A::FindInBrowser, A::FindInWindow]);
    match kind {
        Kind::Body => vec![
            head(),
            material_group(state),
            find(&[A::DeleteSelection]),
            find(&[A::ToggleVisibility, A::ToggleSelectable, A::Isolate]),
            search3(),
        ],
        Kind::Face => vec![
            {
                let mut g = head();
                g.extend(find(&[A::CreateSketch, A::ExtrudeSketch, A::PlaneOffset]));
                g
            },
            material_group(state),
            vis_sel(),
            search2(),
        ],
        Kind::Edge => vec![
            {
                let mut g = head();
                g.extend(find(&[A::Fillet, A::Chamfer]));
                g
            },
            material_group(state),
            vis_sel(),
            search2(),
        ],
        Kind::Sketch => {
            let mut g = vec![act(A::SketchEditPicked)];
            if let Some(id) = state.picked_sketch()
                && let Some(on) = state.sketch_dimension_menu(id)
            {
                g.push(custom(
                    state,
                    CustomKind::ShowDimensions(id),
                    tr!("tree-sketch-show-dimension"),
                    Some(on),
                ));
            }
            vec![
                head(),
                find(&[A::ExtrudeSketch, A::RevolveSketch, A::PlaneOffset]),
                g,
                vis_sel(),
                search3(),
            ]
        }
        Kind::Canvas => {
            // Das vorhandene Menü der Leinwand (Browser): bearbeiten, kalibrieren, umbenennen,
            // löschen; gesperrt, solange eine Skizze offen ist.
            let id = match state.selection.primary() {
                Some(Pick::Canvas(id)) => Some(id),
                _ => None,
            };
            let mut g = Vec::new();
            if let Some(id) = id {
                let lock = state.canvas_lock();
                let item = |kind, label: String| {
                    ListItem::Custom(CustomItem {
                        kind,
                        label,
                        checked: None,
                        enabled: lock.is_none() && !state.read_only_view,
                        reason: lock.clone(),
                    })
                };
                g.push(item(CustomKind::CanvasEdit(id), tr!("tree-canvas-edit")));
                g.push(act(A::CanvasCalibrate));
                g.push(item(CustomKind::CanvasRename(id), tr!("tree-rename")));
                g.push(act(A::DeleteSelection));
            }
            vec![head(), g, find(&[A::ToggleSelectable]), search3()]
        }
        Kind::Plane => vec![
            head(),
            find(&[A::CreateSketch, A::PlaneOffset]),
            vis_sel(),
            search3(),
        ],
        Kind::Axis | Kind::Point => vec![head(), vis_sel(), search3()],
        // Grundebenen: ohne „Element bearbeiten“, „Auswählbar“ und „In Zeitachse suchen“.
        Kind::OriginPlane => vec![
            head(),
            find(&[A::CreateSketch, A::PlaneOffset]),
            find(&[A::ToggleVisibility]),
            search2(),
        ],
    }
}

/// Fügt Gruppen mit Trennstrichen zusammen; leere Gruppen fallen weg.
fn join(groups: Vec<Vec<ListItem>>) -> Vec<ListItem> {
    let mut out: Vec<ListItem> = Vec::new();
    for g in groups.into_iter().filter(|g| !g.is_empty()) {
        if !out.is_empty() {
            out.push(ListItem::Separator);
        }
        out.extend(g);
    }
    out
}

/// Das Ziel der Auswahl in der offenen Skizze: Kurven oder Punkte gewählt?
fn sketch_curves_selected(state: &AppState) -> bool {
    state.sketch_session.as_ref().is_some_and(|se| {
        se.selection
            .iter()
            .any(|i| matches!(i, Item::Curve(_) | Item::Point(_)))
    })
}

/// Zeile „Skizzenkurve oder -punkt“ in der offenen Skizze: das vorhandene Rechtsklickmenü der
/// Skizze (Kopieren, Ausschneiden, Einfügen, Krümmungsanzeige), ergänzt um OK, Abbrechen und
/// „In Browser suchen“. Das Menü zeichnet diese Zeile auch ohne gewählte Kurve (mit voller
/// Zwischenablage), solange es das heutige schlichte Menü ist.
pub fn sketch_curve_list() -> Vec<ListItem> {
    use Action as A;
    join(vec![
        ok_cancel(),
        find(&[A::SketchCopy, A::SketchCut, A::SketchPaste]),
        find(&[A::SketchToggleCurvature]),
        find(&[A::FindInBrowser]),
    ])
}

/// Die Liste für das gewählte Ziel (Spec §5.5), ohne angeheftete Befehle (die stehen in
/// [`list_with_pins`] und [`list_for_ws`], weil sie in der Konfiguration des Arbeitsbereichs
/// liegen). `in_sketch`: das Menü der offenen Skizze.
pub fn list_for(state: &AppState, in_sketch: bool) -> Vec<ListItem> {
    list_with_pins(state, in_sketch, &[])
}

/// Wie [`list_for`], mit den angehefteten Befehlen `pinned` am Ende von „nichts gewählt“.
pub fn list_with_pins(state: &AppState, in_sketch: bool, pinned: &[HitAction]) -> Vec<ListItem> {
    // Läuft ein Befehl, gelten nur OK und Abbrechen.
    if state.running_command().is_some() {
        return ok_cancel();
    }
    if in_sketch {
        if sketch_curves_selected(state) {
            return sketch_curve_list();
        }
        return nothing_selected(pinned);
    }
    let items = state.selection.items();
    let Some(primary) = state.selection.primary() else {
        return nothing_selected(pinned);
    };
    // Arten in der Reihenfolge ihres ersten Auftretens, die des zuletzt gewählten zuerst.
    let first = kind_of(primary);
    let mut kinds = vec![first];
    for p in items {
        let k = kind_of(*p);
        if !kinds.contains(&k) {
            kinds.push(k);
        }
    }
    let mut groups = row(state, first);
    if kinds.len() > 1 {
        // Nur Einträge, die in der Zeile jeder gewählten Art stehen.
        let others: Vec<Vec<ListItem>> = kinds[1..]
            .iter()
            .map(|&k| row(state, k).into_iter().flatten().collect())
            .collect();
        for g in &mut groups {
            g.retain(|it| others.iter().all(|o| o.contains(it)));
        }
    }
    join(groups)
}

/// „Nichts gewählt“ (Modell wie Skizze): OK, Abbrechen und die Ansichtswerkzeuge, Alle anzeigen,
/// Isolierung aufheben und die angehefteten Befehle. „Drehpunkt festlegen/zurücksetzen“ fehlt, bis
/// es die Aktionen gibt.
fn nothing_selected(pinned: &[HitAction]) -> Vec<ListItem> {
    use Action as A;
    let mut head = ok_cancel();
    head.extend(find(&[
        A::ViewPanTool,
        A::ViewZoomTool,
        A::ViewOrbitConstrained,
    ]));
    let pins: Vec<ListItem> = pinned
        .iter()
        .map(|p| match p {
            HitAction::App(a) => ListItem::Action(*a),
            HitAction::Plugin(id) => ListItem::Plugin(id.clone()),
        })
        .collect();
    join(vec![head, find(&[A::ShowAll]), find(&[A::Unisolate]), pins])
}

/// Wie [`list_for`], mit den angehefteten Befehlen des Arbeitsbereichs (Task 5).
pub fn list_for_ws(ws: &Workspace, in_sketch: bool) -> Vec<ListItem> {
    let area = if in_sketch { Area::Sketch } else { Area::Model };
    let pinned = pins(&ws.config, area);
    list_with_pins(&ws.active_tab().state, in_sketch, &pinned)
}

/// Rechtsklick (ohne Zug) auf `pick` in der Ansicht (Spec §5.1): Ein Ziel, das nicht gewählt
/// ist, ersetzt die Auswahl; ein gewähltes behält die ganze Auswahl (auch ein Element eines
/// Körpers der Mehrfachauswahl); leer behält sie. Läuft ein Befehl, bleiben Auswahl und
/// Wahlfelder, wie sie sind.
pub fn select_under_pointer(state: &mut AppState, pick: Option<Pick>) {
    if state.running_command().is_some() {
        return;
    }
    let Some(p) = pick else {
        return;
    };
    if state.selection.contains(&p) {
        return;
    }
    let multi = state.body_selection();
    if multi.len() > 1 && pick_body_of(p).is_some_and(|b| multi.contains(&b)) {
        return;
    }
    state.set_selection(Some(p));
}

// ---- Schlichtes Menü bis Task 9 ---------------------------------------------------------------

/// Zeichnet `list` als schlichtes Menü am Zeiger `at`, bis Rad und Liste kommen (Task 9). Ein Klick
/// auf einen Befehl gibt ihn an den Arbeitsbereich ([`AppState::list_request`], je Bild
/// abgearbeitet); ein Sondereintrag läuft gleich. `grey` nennt für einen Befehl, ob er jetzt
/// gesperrt ist. Gibt `true` zurück, wenn das Menü zu ist: nach einem Klick auf einen Eintrag, bei
/// Klick daneben oder Esc.
pub fn show_plain(
    ui: &egui::Ui,
    state: &mut AppState,
    at: (f32, f32),
    list: &[ListItem],
    grey: impl Fn(&AppState, Action) -> Option<String>,
) -> bool {
    use crate::theme;
    let km = crate::keymap::mouse::current(ui.ctx());
    let mut chosen: Option<ListItem> = None;
    let response = theme::field_area(
        egui::Id::unique("planora-marking-list"),
        egui::pos2(at.0, at.1),
    )
    .order(egui::Order::Foreground)
    // An der Zeigerstelle: ins Fenster einpassen (`field_area` tut das nicht, siehe dort).
    .constrain(true)
    .show(ui.ctx(), |ui| {
        egui::Frame::popup(ui.style()).show(ui, |ui| {
            ui.scope(|ui| {
                theme::menu_style(ui.style_mut());
                for item in list {
                    match item {
                        ListItem::Separator => {
                            ui.separator();
                        }
                        ListItem::Action(a) => {
                            let keys = crate::keymap::shortcut_hint(&km, *a);
                            let mut b = egui::Button::new(plain_label(*a));
                            if !keys.is_empty() {
                                b = b.shortcut_text(
                                    egui::RichText::new(keys).font(theme::kbd_font()),
                                );
                            }
                            let why = grey(state, *a);
                            let r = ui.add_enabled(why.is_none(), b);
                            if r.clicked() {
                                chosen = Some(item.clone());
                            } else if let Some(why) = why {
                                r.on_disabled_hover_text(why);
                            }
                        }
                        ListItem::Plugin(id) => {
                            if ui.add(egui::Button::new(id.as_str())).clicked() {
                                chosen = Some(item.clone());
                            }
                        }
                        ListItem::Custom(c) => {
                            let r = if let Some(mut on) = c.checked {
                                ui.add_enabled(
                                    c.enabled,
                                    egui::Checkbox::new(&mut on, c.label.as_str()),
                                )
                            } else {
                                ui.add_enabled(c.enabled, egui::Button::new(c.label.as_str()))
                            };
                            let clicked = r.clicked();
                            if let Some(why) = c.reason.clone().filter(|_| !c.enabled) {
                                r.on_disabled_hover_text(why);
                            }
                            if clicked {
                                chosen = Some(item.clone());
                            }
                        }
                    }
                }
            });
        });
    });
    let outside = ui.input(|i| i.pointer.primary_pressed())
        && ui
            .input(|i| i.pointer.interact_pos())
            .is_some_and(|p| !response.response.rect.contains(p));
    let escape = ui.input(|i| i.key_pressed(egui::Key::Escape));
    match chosen {
        Some(ListItem::Action(a)) => {
            state.list_request = Some(HitAction::App(a));
            true
        }
        Some(ListItem::Plugin(id)) => {
            state.list_request = Some(HitAction::Plugin(id));
            true
        }
        Some(ListItem::Custom(c)) => {
            c.run(state);
            true
        }
        _ => outside || escape,
    }
}

/// Der Name im schlichten Menü: Wie in den Menüs der Fenster heißen „Physisches Material …“,
/// „Erscheinungsbild …“ und „Eigenschaften“; sonst gilt der Name der Aktion.
fn plain_label(a: Action) -> String {
    match a {
        Action::PhysicalMaterial => tr!("menu-edit-material"),
        Action::Appearance => tr!("menu-edit-appearance"),
        Action::Properties => tr!("menu-properties"),
        a => a.label(),
    }
}

/// Gesperrt nach dem Katalog: Das Ergebnis von `availability` hat der Arbeitsbereich vor dem Bild
/// in [`AppState::list_grey`] abgelegt ([`Workspace::refresh_list_grey`]).
pub fn grey_of_state(state: &AppState, a: Action) -> Option<String> {
    state
        .list_grey
        .iter()
        .find(|(x, _)| *x == a)
        .map(|(_, why)| why.clone())
}

/// Alle Befehle, die ein offenes schlichtes Menü zeigen kann (für die Katalogprüfung je Bild).
pub fn actions_of(list: &[ListItem]) -> Vec<Action> {
    list.iter()
        .filter_map(|i| match i {
            ListItem::Action(a) => Some(*a),
            _ => None,
        })
        .collect()
}

/// Das schlichte Menü der Ansicht: die Liste für die Auswahl ([`list_for`]), samt Grau nach dem
/// Stand des Dokuments. `true`, wenn es zu ist.
pub fn show_list(ui: &egui::Ui, state: &mut AppState, at: (f32, f32)) -> bool {
    let list = list_for(state, false);
    show_plain(ui, state, at, &list, grey_of_state)
}
