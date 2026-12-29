//! Liste des Markierungsmenüs (TP 8 E3, Spec §5.5): die Befehle, die in Fusion beim Rechtsklick
//! unter dem Rad stehen. Hier nur das Modell (welche Einträge in welcher Reihenfolge) und die
//! Wahl unter dem Zeiger (§5.1) und das Zeichnen der Zeilen ([`list_ui`]); Rad und Liste stellt
//! [`super::view`] in die Ansicht.
//!
//! Das Ziel ist das zuletzt gewählte Element. Sind mehrere Arten gewählt, bleiben nur Einträge,
//! die in der Zeile jeder gewählten Art stehen. Läuft ein Befehl, gelten nur OK und Abbrechen.
//! Einträge, für die es noch keine Aktion gibt (Orbitmittelpunkt, Gruppen,
//! Konfigurieren), fehlen; ihre Aktionen bringen spätere Aufgaben.

use crate::appearance_dialog::{AppearanceRemoval, any_override, face_ref_of};
use crate::command_box::{HitAction, pins};
use crate::keymap::{Action, Area};
use crate::material_dialog::{MaterialRemoval, any_assigned, keys_of};
use crate::sketch_state::Item;
use crate::state::{AppState, pick_body_of};
use crate::workspace::Workspace;
use planora_drawing::BodyKey;
use planora_feature::{BodyRef, FeatureId, FeatureKind};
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
    /// Diesen Schritt bearbeiten: Leinwand, Konstruktionselement oder die Profilskizze.
    Edit(FeatureId),
    /// „Umbenennen“ dieses Schritts.
    Rename(FeatureId),
    /// „Umbenennen“ des Körpers.
    RenameBody(BodyRef),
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
            CustomKind::Edit(id) => crate::browser::edit(state, *id),
            CustomKind::Rename(id) => {
                if let Some(f) = state.document.feature(*id) {
                    state.rename_draft = Some((*id, f.name.clone()));
                    state.rename_copy = None;
                }
            }
            CustomKind::RenameBody(r) => {
                state.rename_draft = Some((r.feature, state.body_ref_name(*r)));
                state.rename_copy = Some(*r);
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
    /// Benutzerkoordinatensystem (Dreibein): wie Achse und Punkt.
    Ucs,
    /// Kind eines BKS: Ebene (mit „Skizze erstellen“) oder Achse und Ursprung.
    UcsPlane,
    UcsPart,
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
        Pick::Ucs(_) => Kind::Ucs,
        Pick::UcsPart(_, planora_feature::UcsPart::Plane(_)) => Kind::UcsPlane,
        Pick::UcsPart(..) => Kind::UcsPart,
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

/// Der zuletzt gewählte Körper.
fn picked_body(state: &AppState) -> Option<BodyRef> {
    match state.selection.primary()? {
        Pick::Body(b) | Pick::Vertex { body: b, .. } => state.bodies.get(b).map(|b| b.source),
        _ => None,
    }
}

/// Die Skizze des Profils, aus dem die gewählte Fläche entstand.
fn profile_sketch(state: &AppState) -> Option<FeatureId> {
    let id = crate::browser::face_feature(state).ok()?;
    match &state.document.feature(id)?.kind {
        FeatureKind::Extrude { sketch, .. } | FeatureKind::Revolve { sketch, .. } => Some(*sketch),
        _ => None,
    }
}

/// Das gewählte Konstruktionselement, wenn es ein Schritt des Dokuments ist.
fn picked_construction(state: &AppState) -> Option<FeatureId> {
    match state.selection.primary()? {
        Pick::Plane(id) | Pick::Axis(id) | Pick::Point(id) => {
            state.document.feature(id).map(|f| f.id)
        }
        _ => None,
    }
}

fn edit_construction(state: &AppState, label: String) -> Vec<ListItem> {
    let item = |id| custom(state, CustomKind::Edit(id), label, None);
    picked_construction(state).map(item).into_iter().collect()
}

fn rename_construction(state: &AppState) -> Option<ListItem> {
    let id = picked_construction(state)?;
    Some(custom(
        state,
        CustomKind::Rename(id),
        tr!("tree-rename"),
        None,
    ))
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
            {
                let mut g = head();
                g.extend(find(&[A::MoveCopy]));
                g
            },
            material_group(state),
            {
                let mut g = find(&[A::DeleteSelection, A::RemoveBody]);
                if let Some(r) = picked_body(state) {
                    let kind = CustomKind::RenameBody(r);
                    g.push(custom(state, kind, tr!("tree-rename"), None));
                }
                g
            },
            find(&[A::ToggleVisibility, A::ToggleSelectable, A::Isolate]),
            search3(),
        ],
        Kind::Face => vec![
            {
                let mut g = head();
                g.extend(find(&[
                    A::CreateSketch,
                    A::ExtrudeSketch,
                    A::PlaneOffset,
                    A::Shell,
                ]));
                g
            },
            // Fusion: „Element bearbeiten“ (das Feature der Fläche) und die Skizze seines Profils.
            {
                let mut g = find(&[A::EditFeature]);
                if let Some(id) = profile_sketch(state) {
                    let label = tr!("list-edit-profile-sketch");
                    g.push(custom(state, CustomKind::Edit(id), label, None));
                }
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
                g.push(item(CustomKind::Edit(id), tr!("tree-canvas-edit")));
                g.push(act(A::CanvasCalibrate));
                g.push(item(CustomKind::Rename(id), tr!("tree-rename")));
                g.push(act(A::DeleteSelection));
            }
            vec![head(), g, find(&[A::ToggleSelectable]), search3()]
        }
        Kind::Plane => vec![
            head(),
            find(&[A::CreateSketch, A::PlaneOffset]),
            {
                let mut g = edit_construction(state, tr!("list-edit-plane"));
                g.push(act(A::DeleteSelection));
                g.extend(rename_construction(state));
                g
            },
            vis_sel(),
            search3(),
        ],
        // Gemessen in Fusion (G36): ohne „Auswählbar“, nur der Punkt mit „Umbenennen“.
        Kind::Axis => vec![
            head(),
            edit_construction(state, tr!("list-edit-axis")),
            find(&[A::ToggleVisibility]),
            search3(),
        ],
        Kind::Point => vec![
            head(),
            {
                let mut g = edit_construction(state, tr!("list-edit-point"));
                g.extend(rename_construction(state));
                g
            },
            find(&[A::ToggleVisibility]),
            search3(),
        ],
        // BKS (nicht gemessen): Die Browserzeile hat Bearbeiten, Umbenennen, Unterdrücken, Löschen.
        Kind::Ucs => vec![head(), vis_sel(), search3()],
        // Kinder eines BKS (Browserzeile: Auge, bei Ebenen „Skizze erstellen“): ohne eigenes
        // „Auswählbar“ (sie folgen dem BKS); die Suche findet das BKS.
        Kind::UcsPlane => vec![
            head(),
            find(&[A::CreateSketch]),
            find(&[A::ToggleVisibility]),
            search3(),
        ],
        Kind::UcsPart => vec![head(), find(&[A::ToggleVisibility]), search3()],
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
/// Zwischenablage), siehe [`list_with_pins`].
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
        // Mit gefüllter Zwischenablage bleibt „Einfügen“ (stand im bisherigen Rechtsklickmenü).
        let clip = state
            .sketch_session
            .as_ref()
            .is_some_and(|se| se.clip_filled);
        let mut items = nothing_selected(pinned);
        if clip {
            items = join(vec![items, find(&[Action::SketchPaste])]);
        }
        return items;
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
/// Isolierung aufheben und die angehefteten Befehle. „Orbitmittelpunkt festlegen/zurücksetzen“ fehlt, bis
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

// ---- Zeichnen der Liste ----------------------------------------------------------------------

/// Obergrenze der Listenbreite (Inhalt der Zeilen); längere Namen werden mit „…“ gekürzt, der
/// ganze Name steht dann im Hinweistext.
pub const LIST_W_MAX: f32 = 420.0;

/// Wird die Zeile in der verfügbaren Breite gekürzt (Name samt Kürzel länger als der Platz)?
fn row_cut(ui: &egui::Ui, label: &str, keys: &str) -> bool {
    let text = |t: &str, font: egui::FontId| {
        ui.fonts_mut(|f| {
            f.layout_no_wrap(t.to_string(), font, egui::Color32::PLACEHOLDER)
                .size()
                .x
        })
    };
    let l = text(label, egui::TextStyle::Button.resolve(ui.style()));
    let k = if keys.is_empty() {
        0.0
    } else {
        2.0 * ui.spacing().item_spacing.x + text(keys, crate::theme::kbd_font())
    };
    2.0 * crate::theme::SPACE_2 + l + k > ui.available_width() + 0.5
}

/// Text, Kürzel und Zusatzbreite (Haken) einer Zeile.
fn row_parts(km: &crate::keymap::Keymap, item: &ListItem) -> Option<(String, String, f32)> {
    match item {
        ListItem::Separator => None,
        ListItem::Action(a) => Some((plain_label(*a), crate::keymap::shortcut_hint(km, *a), 0.0)),
        ListItem::Plugin(id) => Some((id.as_str().to_string(), String::new(), 0.0)),
        ListItem::Custom(c) => Some((
            c.label.clone(),
            String::new(),
            if c.checked.is_some() { 24.0 } else { 0.0 },
        )),
    }
}

/// Breite des Inhalts der Liste: so breit wie die längste Zeile samt Kürzel (gemessen, ohne
/// Umbruch), höchstens [`LIST_W_MAX`] (wie `command_box::box_width`). Ohne Rahmen des Fensters.
pub fn list_width(ui: &egui::Ui, list: &[ListItem]) -> f32 {
    let km = crate::keymap::mouse::current(ui.ctx());
    let pad = crate::theme::SPACE_2;
    let gap = ui.spacing().item_spacing.x;
    let text = |t: &str, font: egui::FontId| {
        ui.fonts_mut(|f| {
            f.layout_no_wrap(t.to_string(), font, egui::Color32::PLACEHOLDER)
                .size()
                .x
        })
    };
    list.iter()
        .filter_map(|item| row_parts(&km, item))
        .map(|(label, keys, extra)| {
            let l = text(&label, egui::TextStyle::Button.resolve(ui.style()));
            let k = if keys.is_empty() {
                0.0
            } else {
                2.0 * gap + text(&keys, crate::theme::kbd_font())
            };
            2.0 * pad + extra + l + k
        })
        .fold(0.0, f32::max)
        .min(LIST_W_MAX)
        .ceil()
}

/// Zeichnet `list` als Menüzeilen in `ui` (unter dem Rad, Task 9): Befehle mit Name und Taste,
/// grau mit Grund als Hinweis (`grey`), Sondereinträge mit eigenem Text und Haken. Liefert den
/// angeklickten Eintrag; ausgeführt wird er mit [`apply`].
pub fn list_ui(
    ui: &mut egui::Ui,
    state: &AppState,
    list: &[ListItem],
    grey: impl Fn(&AppState, Action) -> Option<String>,
) -> Option<ListItem> {
    use crate::theme;
    let km = crate::keymap::mouse::current(ui.ctx());
    let mut chosen: Option<ListItem> = None;
    ui.scope(|ui| {
        theme::menu_style(ui.style_mut());
        for item in list {
            match item {
                ListItem::Separator => {
                    ui.separator();
                }
                ListItem::Action(a) => {
                    let keys = crate::keymap::shortcut_hint(&km, *a);
                    let label = plain_label(*a);
                    let mut b = egui::Button::new(label.clone()).truncate();
                    if !keys.is_empty() {
                        b = b.shortcut_text(egui::RichText::new(&keys).font(theme::kbd_font()));
                    }
                    let why = grey(state, *a);
                    let cut = row_cut(ui, &label, &keys);
                    let r = ui.add_enabled(why.is_none(), b);
                    if r.clicked() {
                        chosen = Some(item.clone());
                    } else if let Some(why) = why {
                        r.on_disabled_hover_text(why);
                    } else if cut {
                        r.on_hover_text(label);
                    }
                }
                ListItem::Plugin(id) => {
                    if ui.add(egui::Button::new(id.as_str()).truncate()).clicked() {
                        chosen = Some(item.clone());
                    }
                }
                ListItem::Custom(c) => {
                    let r = if let Some(mut on) = c.checked {
                        ui.add_enabled(c.enabled, egui::Checkbox::new(&mut on, c.label.as_str()))
                    } else {
                        ui.add_enabled(c.enabled, egui::Button::new(c.label.as_str()).truncate())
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
    chosen
}

/// Führt einen gewählten Eintrag aus: Befehle gehen an den Arbeitsbereich
/// ([`AppState::list_request`], noch im selben `update` abgearbeitet), Sondereinträge laufen
/// gleich.
pub fn apply(state: &mut AppState, item: ListItem) {
    match item {
        ListItem::Action(a) => state.list_request = Some(HitAction::App(a)),
        ListItem::Plugin(id) => state.list_request = Some(HitAction::Plugin(id)),
        ListItem::Custom(c) => c.run(state),
        ListItem::Separator => {}
    }
}

/// Der Name in der Liste: Wie in den Menüs der Fenster heißen „Physisches Material …“,
/// „Erscheinungsbild …“ und „Eigenschaften“; OK und Abbrechen kurz wie in Fusion (die langen
/// Namen gelten in der Tastenbelegung); sonst gilt der Name der Aktion.
pub fn plain_label(a: Action) -> String {
    match a {
        Action::MarkingOk => tr!("common-ok"),
        Action::MarkingCancel => tr!("common-cancel"),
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

/// Zusätzliche Sperren der Liste in der offenen Skizze (bisher im Rechtsklickmenü der Skizze):
/// Kopieren und Ausschneiden ohne gewählte Kurven oder Punkte, Einfügen bei leerer
/// Zwischenablage, Krümmungsanzeige, wenn keine passende Kurve gewählt ist.
pub fn sketch_grey(state: &AppState, a: Action) -> Option<String> {
    let se = state.sketch_session.as_ref()?;
    let has_selection = se
        .selection
        .iter()
        .any(|i| matches!(i, Item::Curve(_) | Item::Point(_)));
    match a {
        Action::SketchCopy | Action::SketchCut if !has_selection => {
            Some(tr!("list-need-selection"))
        }
        Action::SketchPaste if !se.clip_filled => Some(tr!("list-clip-empty")),
        Action::SketchToggleCurvature
            if !state
                .session_sketch()
                .is_some_and(|sk| se.can_toggle_curvature(sk)) =>
        {
            Some(tr!("sketch-comb-select-curve"))
        }
        _ => None,
    }
}

/// Alle Befehle, die die offene Liste zeigen kann (für die Katalogprüfung je Bild).
pub fn actions_of(list: &[ListItem]) -> Vec<Action> {
    list.iter()
        .filter_map(|i| match i {
            ListItem::Action(a) => Some(*a),
            _ => None,
        })
        .collect()
}
