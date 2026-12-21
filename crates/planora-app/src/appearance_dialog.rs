//! Fenster „Erscheinungsbild“ (Bearbeiten → Erscheinungsbild …, Taste A; Erscheinungsbild,
//! Task 5), wie Fusions „Appearance“: oben „Anwenden auf: Körper | Flächen“ und die Suche,
//! darunter „In diesem Entwurf“ (die Erscheinungsbilder der benutzten Materialien und die
//! Einträge des Dokuments) und die Bibliothek nach Gruppen samt „Eigene Farbe …“.
//!
//! Zuweisen geht wie beim Material per Ziehen: Ein Eintrag auf einen Körper in der Ansicht oder
//! im Browser (bei einem gewählten Körper für die ganze Auswahl) bzw. im Modus „Flächen“ auf die
//! Fläche unter dem Zeiger. Das ändert nur das Aussehen, nie die Masse. Ein Eintrag aus „In
//! diesem Entwurf“ (oder der Bibliothek) auf einen Eintrag in „In diesem Entwurf“ ersetzt
//! diesen überall (Fusion „austauschen“). Das Fenster ist kein Befehl; in alten Versionen
//! zeigt es nur an (R3).

use crate::dialog::{Dialog, DialogSize};
use crate::state::AppState;
use crate::theme;
use crate::view_panes::PaneView;
use crate::workspace::Workspace;
use egui::{Rect, Sense, Shape, Stroke, pos2, vec2};
use planora_drawing::BodyKey;
use planora_feature::{FaceRef, is_custom_appearance};
use planora_i18n::tr;
use planora_kernel::{Face, Id};
use planora_material::{
    Appearance, AppearanceGroup, DEFAULT_COLOR, DEFAULT_GLOSS, Gloss, Material, appearance_library,
    format_color, parse_color,
};

/// Nutzlast beim Ziehen eines Erscheinungsbilds (egui `DragAndDrop`); während des Ziehens auch
/// in [`AppState::appearance_drag`].
#[derive(Clone, Debug, PartialEq)]
pub struct AppearanceDrag {
    pub appearance: Appearance,
    /// Modus „Flächen“: Ziel ist die Fläche unter dem Zeiger (nur in der Ansicht).
    pub faces: bool,
}

/// Ziel unter dem Zeiger beim Ziehen (gilt nur für das laufende Bild).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AppearanceDrop {
    /// Körper (Index in `bodies`).
    Body(usize),
    /// Fläche eines Körpers.
    Face(usize, Id<Face>),
}

/// „Anwenden auf“.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ApplyTo {
    #[default]
    Bodies,
    Faces,
}

/// Was ein Rechtsklick-Eintrag wegnimmt (Spec §2 Ziel 5).
#[derive(Clone, Debug, PartialEq)]
pub enum AppearanceRemoval {
    /// „Erscheinungsbild entfernen“: Körper- und alle Flächen-Überschreibungen dieser Körper.
    Bodies(Vec<BodyKey>),
    /// „Erscheinungsbild der Fläche entfernen“.
    Face(BodyKey, FaceRef),
}

/// Gruppen der Bibliothek in der Reihenfolge des Fensters.
const GROUPS: [AppearanceGroup; 4] = [
    AppearanceGroup::Paint,
    AppearanceGroup::Plastic,
    AppearanceGroup::Metal,
    AppearanceGroup::Other,
];

/// Höhe einer Zeile.
const ROW_H: f32 = 22.0;
/// Größe des Farbfelds vor dem Namen.
const SWATCH: f32 = 12.0;
/// Breite der Eingabe `#rrggbb`.
const HEX_W: f32 = 90.0;
/// Größte Länge eines Namens (wie die Prüfung im Dokument).
const NAME_CHARS: usize = 200;

/// Kleines Fenster „Eigene Farbe“: anlegen (`edit == None`) oder bearbeiten (Kennung).
#[derive(Clone, Debug)]
struct CustomWindow {
    edit: Option<String>,
    name: String,
    color: [u8; 3],
    hex: String,
    gloss: Gloss,
    error: Option<String>,
}

/// Wunsch aus einer Zeile, nach dem Zeichnen ausgeführt.
#[derive(Clone, Debug)]
enum Act {
    Replace { target: String, source: Appearance },
    NewCustom,
    EditCustom(Appearance),
    RemoveUnused(String),
}

/// Ein Eintrag unter „In diesem Entwurf“.
#[derive(Clone, Debug, PartialEq)]
pub struct DesignEntry {
    pub appearance: Appearance,
    /// Erscheinungsbild eines benutzten Materials (`mat:<id>`, „aus Material“).
    pub from_material: bool,
    /// An einem Körper oder einer Fläche benutzt (dann nicht entfernbar).
    pub used: bool,
}

impl DesignEntry {
    /// Anzeigename; Material-Einträge mit „(aus Material)“.
    pub fn label(&self) -> String {
        if self.from_material {
            tr!(
                "appearance-from-material",
                name = self.appearance.display_name()
            )
        } else {
            self.appearance.display_name()
        }
    }
}

/// Das Fenster „Erscheinungsbild“ eines Tabs.
#[derive(Debug, Default)]
pub struct AppearanceDialog {
    pub apply_to: ApplyTo,
    /// Suchtext (Teilwort, Groß/klein egal).
    pub search: String,
    custom: Option<CustomWindow>,
    /// Alte Version: nur ansehen. Setzt [`show_in_ws`] je Bild.
    read_only: bool,
}

impl AppearanceDialog {
    pub fn new() -> AppearanceDialog {
        AppearanceDialog::default()
    }

    /// Ist das Fenster „Eigene Farbe“ offen?
    pub fn custom_open(&self) -> bool {
        self.custom.is_some()
    }

    /// Meldung des Fensters „Eigene Farbe“.
    pub fn custom_error(&self) -> Option<&str> {
        self.custom.as_ref().and_then(|c| c.error.as_deref())
    }

    /// Zeigt das Fenster; `true`, solange es offen bleibt.
    pub fn show(&mut self, ctx: &egui::Context, state: &mut AppState) -> bool {
        // Hervorhebung beim Ziehen gilt nur für dieses Bild; Browser und Ansicht setzen sie neu.
        state.appearance_drop = None;
        let read_only = self.read_only;
        let design = design_entries(state);
        let mut open = true;
        let (mut esc, mut close) = (false, false);
        let mut acts: Vec<Act> = Vec::new();
        let custom_open = self.custom.is_some();
        let popup_open = egui::Popup::is_any_open(ctx);
        let faces = self.apply_to == ApplyTo::Faces;
        let (apply_to, search) = (&mut self.apply_to, &mut self.search);
        Dialog::new(tr!("appearance-title"), DialogSize::Normal)
            .dock_key("appearance")
            .id(egui::Id::unique("planora_appearance_dialog"))
            .open(&mut open)
            .show_with_footer(
                ctx,
                |ui| {
                    acts.clear();
                    ui.horizontal(|ui| {
                        ui.label(tr!("appearance-apply-to"));
                        ui.radio_value(apply_to, ApplyTo::Bodies, tr!("appearance-apply-bodies"));
                        ui.radio_value(apply_to, ApplyTo::Faces, tr!("appearance-apply-faces"));
                    });
                    theme::text_field(
                        ui,
                        egui::TextEdit::singleline(search)
                            .id(search_id())
                            .hint_text(tr!("appearance-search"))
                            .desired_width(f32::INFINITY),
                    );
                    ui.add_space(theme::SPACE_1);
                    let needle = search.trim().to_lowercase();
                    let hit =
                        |name: &str| needle.is_empty() || name.to_lowercase().contains(&needle);
                    let searching = !needle.is_empty();
                    let drag = !read_only;
                    section(
                        ui,
                        &tr!("appearance-in-design"),
                        "design",
                        searching,
                        |ui| {
                            let shown: Vec<&DesignEntry> =
                                design.iter().filter(|e| hit(&e.label())).collect();
                            if shown.is_empty() && !searching {
                                ui.weak(tr!("appearance-design-empty"));
                            }
                            for e in shown {
                                let resp = row(ui, &e.appearance, &e.label(), drag, faces);
                                // Ablegen auf einen Eintrag ersetzt ihn überall.
                                if drag
                                    && let Some(p) = resp.dnd_hover_payload::<AppearanceDrag>()
                                    && p.appearance.id != e.appearance.id
                                {
                                    ui.painter().rect_stroke(
                                        resp.rect,
                                        egui::CornerRadius::same(theme::RADIUS_XS),
                                        Stroke::new(1.5, theme::accent(ui.visuals().dark_mode)),
                                        egui::StrokeKind::Inside,
                                    );
                                }
                                // `dnd_release_payload` nähme auch eine fremde Nutzlast weg.
                                if drag
                                    && egui::DragAndDrop::has_payload_of_type::<AppearanceDrag>(
                                        ui.ctx(),
                                    )
                                    && let Some(p) = resp.dnd_release_payload::<AppearanceDrag>()
                                    && p.appearance.id != e.appearance.id
                                {
                                    acts.push(Act::Replace {
                                        target: e.appearance.id.clone(),
                                        source: p.appearance.clone(),
                                    });
                                }
                                resp.context_menu(|ui| design_menu(ui, e, read_only, &mut acts));
                            }
                        },
                    );
                    section(ui, &tr!("appearance-library"), "library", searching, |ui| {
                        for g in GROUPS {
                            let items: Vec<&Appearance> = appearance_library()
                                .iter()
                                .filter(|a| a.group == g && hit(&a.display_name()))
                                .collect();
                            if searching && items.is_empty() {
                                continue;
                            }
                            section(ui, &g.display_name(), g.id(), searching, |ui| {
                                for a in items {
                                    row(ui, a, &a.display_name(), drag, faces);
                                }
                            });
                        }
                        // „Eigene Farbe …“ legt einen Eintrag unter „In diesem Entwurf“ an (R6).
                        let b = crate::icons::button(
                            crate::icons::Icon::Material,
                            tr!("appearance-custom"),
                        )
                        .frame(false);
                        if ui.add_enabled(!read_only, b).clicked() {
                            acts.push(Act::NewCustom);
                        }
                    });
                    if !custom_open && !popup_open && crate::dialog::escape_pressed(ui, true) {
                        esc = true;
                    }
                },
                |ui| {
                    // Eigene Zeile: sonst belegt die Rechts-nach-links-Anordnung die ganze Höhe.
                    ui.horizontal(|ui| {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button(crate::dialog::close_label()).clicked() {
                                close = true;
                            }
                        });
                    });
                },
            );
        for a in acts {
            self.act(a, state);
        }
        if self.custom.is_some() {
            self.custom_window(ctx, state);
        }
        // Beim Ziehen: Nutzlast für Ansicht und Browser, Vorschau am Zeiger.
        let payload = egui::DragAndDrop::payload::<AppearanceDrag>(ctx);
        state.appearance_drag = payload.as_deref().filter(|_| !read_only).cloned();
        if let Some(d) = &state.appearance_drag {
            drag_preview(ctx, &d.appearance);
        }
        open && !close && !esc
    }

    fn act(&mut self, a: Act, state: &mut AppState) {
        if self.read_only {
            return;
        }
        match a {
            Act::Replace { target, source } => {
                state.document.replace_appearance(&target, &source);
            }
            Act::NewCustom => {
                self.custom = Some(CustomWindow {
                    edit: None,
                    name: default_name(DEFAULT_COLOR),
                    color: DEFAULT_COLOR,
                    hex: format_color(DEFAULT_COLOR),
                    gloss: DEFAULT_GLOSS,
                    error: None,
                });
            }
            Act::EditCustom(a) => {
                self.custom = Some(CustomWindow {
                    edit: Some(a.id.clone()),
                    name: a.display_name(),
                    color: a.color,
                    hex: format_color(a.color),
                    gloss: a.gloss,
                    error: None,
                });
            }
            Act::RemoveUnused(id) => {
                state.document.remove_unused_appearance(&id);
            }
        }
    }

    /// Fenster „Eigene Farbe“: Name (vorbelegt „Eigene Farbe #rrggbb“, folgt der Farbe, solange
    /// er nicht geändert wurde), Farbe und Glanzstufe.
    fn custom_window(&mut self, ctx: &egui::Context, state: &mut AppState) {
        let Some(mut w) = self.custom.take() else {
            return;
        };
        let title = if w.edit.is_some() {
            tr!("appearance-custom-edit-title")
        } else {
            tr!("appearance-custom-title")
        };
        let (mut ok, mut cancel, mut open) = (false, false, true);
        let (mut ok_button, mut cancel_button) = (false, false);
        let dark = ctx.global_style().visuals.dark_mode;
        // Esc schließt zuerst den offenen Farbwähler, nicht dieses Fenster.
        let popup_open = egui::Popup::is_any_open(ctx);
        Dialog::new(title, DialogSize::Prompt)
            .dock_key("appearance_custom")
            .id(egui::Id::unique("planora_appearance_custom"))
            .open(&mut open)
            .show_with_footer(
                ctx,
                |ui| {
                    egui::Grid::new("appearance_custom_grid")
                        .num_columns(2)
                        .show(ui, |ui| {
                            ui.label(tr!("appearance-name"));
                            let r = theme::text_field(
                                ui,
                                egui::TextEdit::singleline(&mut w.name)
                                    .id(egui::Id::unique("planora_appearance_custom_name"))
                                    .char_limit(NAME_CHARS)
                                    .desired_width(240.0),
                            );
                            ok |= crate::dialog::left_with_enter(ui, &r);
                            ui.end_row();
                            ui.label(tr!("appearance-color"));
                            let before = w.color;
                            let (changed, enter) = color_field(
                                ui,
                                &mut w.color,
                                &mut w.hex,
                                egui::Id::unique("planora_appearance_custom_hex"),
                            );
                            ok |= enter;
                            // Der vorbelegte Name folgt der Farbe, ein eigener bleibt.
                            if changed && w.edit.is_none() && w.name == default_name(before) {
                                w.name = default_name(w.color);
                            }
                            ui.end_row();
                            ui.label(tr!("appearance-gloss"));
                            gloss_field(ui, &mut w.gloss);
                            ui.end_row();
                        });
                    if let Some(e) = &w.error {
                        ui.colored_label(crate::browser::error_color(dark), e);
                    }
                    if !popup_open && crate::dialog::escape_pressed(ui, true) {
                        cancel = true;
                    }
                },
                |ui| {
                    ui.horizontal(|ui| {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button(tr!("common-cancel")).clicked() {
                                cancel_button = true;
                            }
                            if ui.button(tr!("common-ok")).clicked() {
                                ok_button = true;
                            }
                        });
                    });
                },
            );
        ok |= ok_button;
        if cancel || cancel_button || !open {
            return;
        }
        if !ok {
            self.custom = Some(w);
            return;
        }
        let name = w.name.trim().to_string();
        if name.is_empty() {
            w.error = Some(tr!("appearance-name-required"));
            self.custom = Some(w);
            return;
        }
        match &w.edit {
            Some(id) => state
                .document
                .edit_custom_appearance(id, name, w.color, w.gloss),
            None => {
                let id = state.document.add_custom_appearance(name, w.color, w.gloss);
                if id.is_empty() {
                    w.error = Some(tr!(
                        "appearance-custom-failed",
                        max = planora_feature::MAX_DESIGN_APPEARANCES.to_string()
                    ));
                    self.custom = Some(w);
                }
            }
        }
    }
}

/// „Eigene Farbe #rrggbb“.
fn default_name(c: [u8; 3]) -> String {
    tr!("appearance-custom-name", color = format_color(c))
}

/// Farbe als Eingabe `#rrggbb` und egui-Farbwähler (auch im Fenster „Kopieren und bearbeiten“
/// des Materials). Gibt zurück, ob sich die Farbe geändert hat und ob Enter das Feld verließ.
pub(crate) fn color_field(
    ui: &mut egui::Ui,
    color: &mut [u8; 3],
    hex: &mut String,
    id: egui::Id,
) -> (bool, bool) {
    let mut changed = false;
    let mut enter = false;
    ui.horizontal(|ui| {
        let r = theme::text_field(
            ui,
            egui::TextEdit::singleline(hex)
                .id(id)
                .char_limit(7)
                .desired_width(HEX_W),
        );
        if r.changed()
            && let Some(c) = parse_color(hex)
            && c != *color
        {
            *color = c;
            changed = true;
        }
        enter = crate::dialog::left_with_enter(ui, &r);
        // Eine ungültige Eingabe fällt beim Verlassen auf die gültige Farbe zurück.
        if r.lost_focus() && parse_color(hex) != Some(*color) {
            *hex = format_color(*color);
        }
        let mut c = *color;
        if egui::color_picker::color_edit_button_srgb(ui, &mut c).changed() && c != *color {
            *color = c;
            *hex = format_color(c);
            changed = true;
        }
    });
    (changed, enter)
}

/// Glanzstufe als drei Knöpfe `Matt | Seidig | Glänzend`.
pub(crate) fn gloss_field(ui: &mut egui::Ui, gloss: &mut Gloss) {
    ui.horizontal(|ui| {
        for g in Gloss::ALL {
            ui.radio_value(gloss, g, g.display_name());
        }
    });
}

/// Feld der Suche.
fn search_id() -> egui::Id {
    egui::Id::unique("planora_appearance_search")
}

/// Ein aufklappbarer Abschnitt; beim Suchen flach (nur Überschrift).
fn section(
    ui: &mut egui::Ui,
    title: &str,
    salt: &str,
    searching: bool,
    add: impl FnOnce(&mut egui::Ui),
) {
    if searching {
        ui.strong(title);
        ui.indent(("appearance_flat", salt), add);
    } else {
        let default_open = matches!(salt, "design" | "library");
        egui::CollapsingHeader::new(title)
            .id_salt(("appearance_section", salt))
            .default_open(default_open)
            .show(ui, add);
    }
}

/// Farbfeld in der Farbe `color` mit angedeutetem Glanz (auch für Materialzeilen).
pub(crate) fn paint_swatch(painter: &egui::Painter, rect: Rect, color: [u8; 3], gloss: Gloss) {
    painter.rect_filled(
        rect,
        egui::CornerRadius::same(2),
        theme::color_from_rgba(color[0], color[1], color[2], 255),
    );
    let (radius, alpha) = match gloss {
        Gloss::Matte => return,
        Gloss::Satin => (rect.width() * 0.18, 70),
        Gloss::Glossy => (rect.width() * 0.2, 180),
    };
    let at = rect.left_top() + vec2(rect.width() * 0.32, rect.height() * 0.32);
    painter.circle_filled(at, radius, theme::shine(alpha));
}

/// Eine Zeile: Farbfeld, Name, Glanzstufe; Tooltip mit Name, Farbe (#rrggbb) und Glanzstufe.
/// `drag`: ziehbar (die Nutzlast trägt den Modus `faces`).
fn row(ui: &mut egui::Ui, a: &Appearance, label: &str, drag: bool, faces: bool) -> egui::Response {
    let sense = if drag {
        Sense::click_and_drag()
    } else {
        Sense::click()
    };
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), sense);
    let visuals = ui.visuals().clone();
    if resp.hovered() || resp.dragged() {
        ui.painter().rect_filled(
            rect,
            egui::CornerRadius::same(theme::RADIUS_XS),
            visuals.widgets.hovered.weak_bg_fill,
        );
    }
    let swatch = Rect::from_center_size(
        pos2(rect.left() + theme::SPACE_1 + SWATCH / 2.0, rect.center().y),
        vec2(SWATCH, SWATCH),
    );
    paint_swatch(ui.painter(), swatch, a.color, a.gloss);
    ui.painter().text(
        pos2(swatch.right() + theme::SPACE_2, rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        theme::label_font(),
        visuals.text_color(),
    );
    ui.painter().text(
        pos2(rect.right() - theme::SPACE_2, rect.center().y),
        egui::Align2::RIGHT_CENTER,
        a.gloss.display_name(),
        theme::label_font(),
        visuals.weak_text_color(),
    );
    if resp.dragged() && drag {
        egui::DragAndDrop::set_payload(
            ui.ctx(),
            AppearanceDrag {
                appearance: a.clone(),
                faces,
            },
        );
    }
    let (label, color, gloss) = (label.to_string(), format_color(a.color), a.gloss);
    resp.on_hover_ui(move |ui| {
        ui.strong(label);
        ui.label(color);
        ui.label(gloss.display_name());
    })
}

/// Rechtsklickmenü einer Zeile unter „In diesem Entwurf“: eigene Farben bearbeiten, unbenutzte
/// Einträge entfernen (Material-Einträge gehören dem Fenster „Physisches Material“).
fn design_menu(ui: &mut egui::Ui, e: &DesignEntry, read_only: bool, acts: &mut Vec<Act>) {
    if e.from_material {
        ui.weak(tr!("appearance-from-material-note"));
        return;
    }
    if is_custom_appearance(&e.appearance.id)
        && ui
            .add_enabled(!read_only, egui::Button::new(tr!("appearance-edit")))
            .clicked()
    {
        acts.push(Act::EditCustom(e.appearance.clone()));
        ui.close();
    }
    if ui
        .add_enabled(
            !read_only && !e.used,
            egui::Button::new(tr!("appearance-remove-from-design")),
        )
        .on_disabled_hover_text(tr!("appearance-remove-used"))
        .clicked()
    {
        acts.push(Act::RemoveUnused(e.appearance.id.clone()));
        ui.close();
    }
}

/// Vorschau am Zeiger beim Ziehen.
fn drag_preview(ctx: &egui::Context, a: &Appearance) {
    let Some(p) = ctx.pointer_hover_pos() else {
        return;
    };
    egui::Area::new(egui::Id::unique("planora_appearance_drag_preview"))
        .order(egui::Order::Tooltip)
        .fixed_pos(p + vec2(14.0, 14.0))
        .interactable(false)
        .show(ctx, |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                ui.label(a.display_name());
            });
        });
}

/// Material des Dokuments zur Kennung: die Kopie im Entwurf, sonst die Bibliothek.
fn material_of(state: &AppState, id: &str) -> Option<Material> {
    state
        .document
        .materials()
        .in_design
        .iter()
        .find(|m| m.id == id)
        .cloned()
        .or_else(|| planora_material::builtin(id).cloned())
}

/// Die Einträge „In diesem Entwurf“: zuerst die Erscheinungsbilder der benutzten Materialien
/// (Standardmaterial, Zuweisungen, als Überschreibung benutzte Material-Einträge), dann die
/// Kopien und eigenen Farben des Dokuments.
pub fn design_entries(state: &AppState) -> Vec<DesignEntry> {
    let doc = &state.document;
    let looks = doc.appearances();
    let used = |id: &str| {
        looks.bodies.values().any(|a| a == id) || looks.faces.iter().any(|f| f.appearance == id)
    };
    let mut mat_ids: Vec<String> = Vec::new();
    let mut push = |id: &str| {
        if !mat_ids.iter().any(|m| m == id) {
            mat_ids.push(id.to_string());
        }
    };
    if let Some(d) = doc.materials().default.as_deref() {
        push(d);
    }
    for id in doc.materials().assigned.values() {
        push(id);
    }
    for id in looks
        .bodies
        .values()
        .chain(looks.faces.iter().map(|f| &f.appearance))
    {
        if let Some(m) = id.strip_prefix("mat:") {
            push(m);
        }
    }
    let mut out: Vec<DesignEntry> = mat_ids
        .iter()
        .filter_map(|id| material_of(state, id))
        .map(|m| DesignEntry {
            appearance: m.appearance(),
            from_material: true,
            used: true,
        })
        .collect();
    out.extend(looks.in_design.iter().map(|a| DesignEntry {
        appearance: a.clone(),
        from_material: false,
        used: used(&a.id),
    }));
    out
}

// ---- Ablegen ----------------------------------------------------------------------------------

/// Die Schlüssel der Körper `bodies` (Indizes in `state.bodies`).
fn keys_of(state: &AppState, bodies: &[usize]) -> Vec<BodyKey> {
    bodies
        .iter()
        .filter_map(|&i| state.bodies.get(i))
        .map(|b| state.document.body_key(b.source))
        .collect()
}

/// Weist `a` dem Körper `body` zu bzw. der ganzen Auswahl, wenn er dazugehört (R4,
/// [`crate::material_dialog::drop_targets`]): ein Rückgängig-Schritt.
pub fn assign_to_body(state: &mut AppState, body: usize, a: &Appearance) {
    let keys = keys_of(state, &crate::material_dialog::drop_targets(state, body));
    if !keys.is_empty() {
        state.document.assign_appearance(&keys, a);
    }
}

/// Stabile Marke der Fläche `face` von Körper `body`; `None` ohne stabile Kennung (Netzkörper).
pub fn face_ref_of(state: &AppState, body: usize, face: Id<Face>) -> Option<FaceRef> {
    let b = state.bodies.get(body)?;
    FaceRef::from_face(&b.solid, face, &state.document.kernel().tolerance).ok()
}

/// Hinweis in der Statuszeile für eine Fläche ohne stabile Kennung.
pub fn untagged_hint() -> String {
    tr!("appearance-face-untagged")
}

/// Eingabe der Ansicht, während ein Erscheinungsbild gezogen wird: Körper bzw. Fläche unter dem
/// Zeiger wird hervorgehoben, Loslassen weist zu. Eine Fläche ohne stabile Kennung leuchtet
/// nicht und bekommt nichts; die Statuszeile sagt warum. `response` und `pv` gehören zum
/// Ansichtsfenster unter dem Zeiger (Spec §5.8), das dafür nicht aktiv sein muss.
pub fn view_drop(ui: &egui::Ui, response: &egui::Response, pv: &PaneView, state: &mut AppState) {
    let rect = pv.rect;
    let Some(drag) = state.appearance_drag.clone() else {
        return;
    };
    let pos = ui
        .input(|i| i.pointer.hover_pos())
        .filter(|_| response.contains_pointer());
    let viewport = glam::Vec2::new(rect.width(), rect.height());
    let mut target: Option<(AppearanceDrop, Option<FaceRef>)> = None;
    let mut hover = None;
    if let Some(p) = pos {
        let cursor = glam::Vec2::new(p.x - rect.left(), p.y - rect.top());
        if drag.faces {
            if let Some(f) = state.pick_face_under_in(&pv.camera, cursor, viewport) {
                match face_ref_of(state, f.body, f.face) {
                    Some(r) => {
                        hover = Some(planora_render::Pick::Face(f));
                        target = Some((AppearanceDrop::Face(f.body, f.face), Some(r)));
                    }
                    None => {
                        state.message = None;
                        state.info = Some(untagged_hint());
                    }
                }
            }
        } else if let Some(crate::plane_dialog::PlaneClick::View(pick)) =
            state.view_click_at_in(&pv.camera, cursor, viewport)
            && let Some(b) = crate::state::pick_body_of(pick)
        {
            hover = Some(pick);
            target = Some((AppearanceDrop::Body(b), None));
        }
    }
    state.set_hover(hover);
    if pos.is_some() {
        state.appearance_drop = target.as_ref().map(|t| t.0);
    }
    if ui.input(|i| i.pointer.any_released())
        && let Some((t, r)) = target
    {
        match (t, r) {
            (AppearanceDrop::Body(b), _) => assign_to_body(state, b, &drag.appearance),
            (AppearanceDrop::Face(b, _), Some(r)) => {
                let key = keys_of(state, &[b]);
                if let Some(k) = key.first() {
                    state
                        .document
                        .assign_face_appearance(&[(*k, r)], &drag.appearance);
                }
            }
            (AppearanceDrop::Face(..), None) => {}
        }
        egui::DragAndDrop::clear_payload(ui.ctx());
        state.appearance_drag = None;
        state.appearance_drop = None;
    }
}

/// Umriss des Körpers unter dem Zeiger beim Ziehen (Flächen leuchten über die Hervorhebung der
/// Ansicht).
pub fn drop_outline(state: &AppState, pv: &PaneView) -> Vec<Shape> {
    let Some(AppearanceDrop::Body(b)) = state.appearance_drop else {
        return Vec::new();
    };
    crate::material_dialog::body_outline(state, pv, b, Stroke::new(2.0, theme::accent(state.dark)))
}

// ---- Rechtsklickmenüs -------------------------------------------------------------------------

/// Menüeintrag „Erscheinungsbild …“ mit seiner Taste aus der Belegung.
pub fn appearance_entry(ui: &mut egui::Ui, km: &crate::keymap::Keymap) -> egui::Response {
    let keys = crate::keymap::shortcut_hint(km, crate::keymap::Action::Appearance);
    let mut b = crate::icons::button(crate::icons::Icon::Material, tr!("menu-edit-appearance"));
    if !keys.is_empty() {
        b = b.shortcut_text(egui::RichText::new(keys).font(theme::kbd_font()));
    }
    ui.add(b)
}

/// Hat einer der Körper `keys` eine Körper- oder Flächen-Überschreibung?
pub fn any_override(state: &AppState, keys: &[BodyKey]) -> bool {
    let looks = state.document.appearances();
    keys.iter()
        .any(|k| looks.bodies.contains_key(k) || looks.faces.iter().any(|f| f.body == *k))
}

/// Menüeintrag „Erscheinungsbild entfernen“ für die Körper `keys` (gesperrt ohne
/// Überschreibung und in alten Versionen); `true` beim Klick.
pub fn remove_entry(
    ui: &mut egui::Ui,
    state: &AppState,
    keys: &[BodyKey],
    read_only: bool,
) -> bool {
    ui.add_enabled(
        !read_only && any_override(state, keys),
        egui::Button::new(tr!("menu-remove-appearance")),
    )
    .clicked()
}

/// Menüeintrag „Erscheinungsbild der Fläche entfernen“, nur bei einer überschriebenen Fläche
/// (`face`: Körper und Fläche unter dem Rechtsklick); der Wunsch beim Klick. In alten Versionen
/// gesperrt.
pub fn face_remove_entry(
    ui: &mut egui::Ui,
    state: &AppState,
    face: Option<(usize, Id<Face>)>,
    read_only: bool,
) -> Option<AppearanceRemoval> {
    let (b, f) = face?;
    let key = *keys_of(state, &[b]).first()?;
    state.document.face_appearance(key, f)?;
    let r = face_ref_of(state, b, f)?;
    ui.add_enabled(
        !read_only,
        egui::Button::new(tr!("menu-remove-face-appearance")),
    )
    .clicked()
    .then_some(AppearanceRemoval::Face(key, r))
}

// ---- Arbeitsbereich ---------------------------------------------------------------------------

/// Öffnet das Fenster (Bearbeiten → Erscheinungsbild, Taste A, Rechtsklick auf einen Körper).
/// In der Zeichnung ohne Wirkung; ein offenes Fenster bleibt, wie es ist. Kein Befehl.
pub fn open(ws: &mut Workspace) {
    let tab = ws.active_tab_mut();
    if matches!(
        tab.state.drawing_ui.area,
        crate::drawing_state::WorkArea::Drawing(_)
    ) || tab.appearance_dialog.is_some()
    {
        return;
    }
    tab.appearance_dialog = Some(AppearanceDialog::new());
}

/// Zeigt das Fenster des aktiven Tabs (und öffnet es auf Wunsch aus einem Kontextmenü); setzt
/// Entfernen-Wünsche der Kontextmenüs um (nicht in alten Versionen).
pub fn show_in_ws(ctx: &egui::Context, ws: &mut Workspace) {
    if std::mem::take(&mut ws.active_tab_mut().state.appearance_request) {
        open(ws);
    }
    let read_only = ws.active_tab().read_only;
    if let Some(r) = ws.active_tab_mut().state.appearance_removal.take()
        && !read_only
    {
        let doc = &mut ws.active_tab_mut().state.document;
        match r {
            AppearanceRemoval::Bodies(keys) => doc.remove_appearance(&keys),
            AppearanceRemoval::Face(key, face) => doc.remove_face_appearance(key, &face),
        }
    }
    let tab = ws.active_tab_mut();
    let Some(mut dialog) = tab.appearance_dialog.take() else {
        tab.state.appearance_drag = None;
        tab.state.appearance_drop = None;
        return;
    };
    dialog.read_only = read_only;
    if read_only {
        dialog.custom = None;
    }
    let keep = dialog.show(ctx, &mut tab.state);
    if keep {
        tab.appearance_dialog = Some(dialog);
    } else {
        tab.state.appearance_drag = None;
        tab.state.appearance_drop = None;
    }
}
