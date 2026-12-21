//! Fenster „Physisches Material“ (Bearbeiten → Physisches Material, Material 10b, Task 4), wie
//! Fusions „Physical Material“: oben die Suche, darunter „In diesem Entwurf“ (die Kopien im
//! Dokument, ★ = Standardmaterial) und die Bibliothek nach Gruppen samt „Eigene“.
//!
//! Zuweisen geht wie in Fusion per Ziehen: Ein Eintrag wird auf einen Körper in der Ansicht oder
//! im Browser gezogen (der Körper unter dem Zeiger leuchtet), auf einen gewählten Körper für die
//! ganze Auswahl, auf den Dokumentknoten als Standardmaterial. Das Fenster ist kein Befehl: Es
//! beendet keine anderen Werkzeuge und sperrt Rückgängig nicht. In alten Versionen zeigt es nur
//! an (kein Ziehen, kein Bearbeiten).
//!
//! Eigene Materialien stehen in `config.json` (Abschnitt `materials`); „Kopieren und bearbeiten
//! …“ legt eines an, in der Bibliothek lassen sie sich ändern und löschen. Ein Dokument behält
//! immer seine Kopie, rechnet also gleich, auch wenn das eigene Material verschwindet.

use crate::dialog::{Dialog, DialogSize};
use crate::state::AppState;
use crate::theme;
use crate::view_panes::PaneView;
use crate::workspace::Workspace;
use egui::{Pos2, Rect, Sense, Shape, Stroke, pos2, vec2};
use planora_drawing::BodyKey;
use planora_i18n::tr;
use planora_material::{Material, MaterialGroup, library, parse_density};
use planora_project::config::{
    Config, CustomMaterial, MAX_CUSTOM_DENSITY, MAX_CUSTOM_MATERIALS, MAX_CUSTOM_TEXT_CHARS,
    MaterialConfig,
};

/// Nutzlast beim Ziehen eines Materials (egui `DragAndDrop`); während des Ziehens auch in
/// [`AppState::material_drag`].
#[derive(Clone, Debug, PartialEq)]
pub struct MaterialDrag {
    pub material: Material,
}

/// Gruppen der Bibliothek in der Reihenfolge des Fensters.
const GROUPS: [MaterialGroup; 5] = [
    MaterialGroup::Metals,
    MaterialGroup::Plastics,
    MaterialGroup::Wood,
    MaterialGroup::Other,
    MaterialGroup::Custom,
];

/// Höhe einer Materialzeile.
const ROW_H: f32 = 22.0;
/// Breite der Spalte für den Stern des Standardmaterials.
const STAR_W: f32 = 20.0;
/// Größe des Farbquadrats vor dem Namen.
const SWATCH: f32 = 10.0;
/// Größte Länge der Dichte-Eingabe.
const DENSITY_CHARS: usize = 40;

/// Was das Fenster „Material bearbeiten“ ändert.
#[derive(Clone, Debug, PartialEq)]
enum EditTarget {
    /// „Kopieren und bearbeiten …“: ein neues eigenes Material.
    Copy,
    /// Ein eigenes Material der Bibliothek (Kennung).
    Library(String),
    /// Die eigene Kopie im Entwurf (Kennung); die Bibliothek bleibt unverändert.
    Design(String),
}

/// Kleines Fenster mit Name, Dichte (g/cm³; auch mit Einheit, etwa `1250 kg/m^3`) und bei
/// eigenen Materialien Farbe und Glanz.
#[derive(Clone, Debug)]
struct EditWindow {
    target: EditTarget,
    name: String,
    density: String,
    /// Farbe und Glanz, vorbelegt vom Ausgangsmaterial (Spec §5); `hex` ist die Eingabe
    /// `#rrggbb`.
    color: [u8; 3],
    hex: String,
    gloss: planora_material::Gloss,
    error: Option<String>,
}

/// Wunsch aus einer Zeile, nach dem Zeichnen ausgeführt.
#[derive(Clone, Debug)]
enum Act {
    CopyEdit(Material),
    EditLibrary(Material),
    DeleteLibrary(String),
    EditDesign(Material),
    RemoveDesign(String),
    /// „Aus Bibliothek aktualisieren“: die Kopie im Entwurf bekommt die Werte dieses Materials
    /// der Bibliothek.
    RefreshDesign(Material),
}

/// Das Fenster „Physisches Material“ eines Tabs.
#[derive(Debug, Default)]
pub struct MaterialDialog {
    /// Suchtext (Teilwort, Groß/klein egal).
    pub search: String,
    edit: Option<EditWindow>,
    /// Alte Version: nur ansehen. Setzt [`show_in_ws`] je Bild.
    read_only: bool,
    /// Das letzte Schreiben der eigenen Materialien in `config.json` misslang: Sie gelten bis zum
    /// Beenden, das Fenster zeigt [`save_failed_text`].
    save_failed: bool,
}

impl MaterialDialog {
    pub fn new() -> MaterialDialog {
        MaterialDialog::default()
    }

    /// Ist das Fenster „Kopieren und bearbeiten“ bzw. „Material bearbeiten“ offen?
    pub fn editing(&self) -> bool {
        self.edit.is_some()
    }

    /// Meldung des Bearbeiten-Fensters (ungültiger Name oder ungültige Dichte).
    pub fn edit_error(&self) -> Option<&str> {
        self.edit.as_ref().and_then(|e| e.error.as_deref())
    }

    /// Misslang das letzte Speichern der eigenen Materialien?
    pub fn save_failed(&self) -> bool {
        self.save_failed
    }

    /// Zeigt das Fenster; `true`, solange es offen bleibt. Geänderte eigene Materialien stehen
    /// danach in `cfg` (der Aufrufer speichert sie).
    pub fn show(
        &mut self,
        ctx: &egui::Context,
        state: &mut AppState,
        cfg: &mut MaterialConfig,
    ) -> bool {
        // Hervorhebung beim Ziehen gilt nur für dieses Bild; Browser und Ansicht setzen sie neu.
        state.material_drop = None;
        let read_only = self.read_only;
        let design = design_rows(state);
        let used: Vec<bool> = design.iter().map(|(m, _)| is_used(state, &m.id)).collect();
        let sources: Vec<Option<Material>> =
            design.iter().map(|(m, _)| library_source(m, cfg)).collect();
        let customs = cfg.custom_materials();
        let mut open = true;
        let (mut esc, mut close) = (false, false);
        let mut acts: Vec<Act> = Vec::new();
        let edit_open = self.edit.is_some();
        // Ein Kontextmenü des letzten Bilds: Esc gehört ihm.
        let popup_open = egui::Popup::is_any_open(ctx);
        let save_failed = self.save_failed;
        let search = &mut self.search;
        Dialog::new(tr!("material-title"), DialogSize::Normal)
            .dock_key("material")
            .id(egui::Id::unique("planora_material_dialog"))
            .open(&mut open)
            .show_with_footer(
                ctx,
                |ui| {
                    acts.clear();
                    theme::text_field(
                        ui,
                        egui::TextEdit::singleline(search)
                            .id(search_id())
                            .hint_text(tr!("material-search"))
                            .desired_width(f32::INFINITY),
                    );
                    if save_failed {
                        let dark = ui.visuals().dark_mode;
                        ui.colored_label(crate::browser::error_color(dark), save_failed_text());
                    }
                    ui.add_space(theme::SPACE_1);
                    let needle = search.trim().to_lowercase();
                    let hit = |m: &Material| {
                        needle.is_empty() || m.display_name().to_lowercase().contains(&needle)
                    };
                    let searching = !needle.is_empty();
                    section(ui, &tr!("material-in-design"), "design", searching, |ui| {
                        for (((m, default), used), source) in design.iter().zip(&used).zip(&sources)
                        {
                            if !hit(m) {
                                continue;
                            }
                            let resp = row(ui, m, *default, !read_only, false);
                            resp.context_menu(|ui| {
                                design_menu(ui, m, *used, source.as_ref(), read_only, &mut acts);
                            });
                        }
                    });
                    section(ui, &tr!("material-library"), "library", searching, |ui| {
                        for g in GROUPS {
                            let items: Vec<&Material> = if g == MaterialGroup::Custom {
                                customs.iter().filter(|m| hit(m)).collect()
                            } else {
                                library()
                                    .iter()
                                    .filter(|m| m.group == g && hit(m))
                                    .collect()
                            };
                            if searching && items.is_empty() {
                                continue;
                            }
                            section(ui, &g.display_name(), g.id(), searching, |ui| {
                                if items.is_empty() {
                                    ui.weak(tr!("material-no-custom"));
                                }
                                for m in items {
                                    let resp = row(ui, m, false, !read_only, true);
                                    resp.context_menu(|ui| {
                                        library_menu(ui, m, read_only, &mut acts);
                                    });
                                }
                            });
                        }
                    });
                    // Esc bei offenem Kontextmenü schließt nur das Menü.
                    if !edit_open && !popup_open && crate::dialog::escape_pressed(ui, true) {
                        esc = true;
                    }
                },
                |ui| {
                    if ui.button(crate::dialog::close_label()).clicked() {
                        close = true;
                    }
                },
            );
        for a in acts {
            self.act(a, state, cfg);
        }
        if self.edit.is_some() {
            self.edit_window(ctx, state, cfg);
        }
        // Beim Ziehen: Nutzlast für Ansicht und Browser, Vorschau am Zeiger.
        let payload = egui::DragAndDrop::payload::<MaterialDrag>(ctx);
        state.material_drag = payload.as_deref().filter(|_| !read_only).cloned();
        if let Some(d) = &state.material_drag {
            drag_preview(ctx, &d.material);
        }
        open && !close && !esc
    }

    fn act(&mut self, a: Act, state: &mut AppState, cfg: &mut MaterialConfig) {
        if self.read_only {
            return;
        }
        match a {
            Act::CopyEdit(m) => {
                let name = copy_name(&m, state, cfg);
                self.edit = Some(EditWindow {
                    target: EditTarget::Copy,
                    name,
                    density: density_text(&m),
                    color: m.color,
                    hex: planora_material::format_color(m.color),
                    gloss: m.gloss,
                    error: None,
                });
            }
            Act::EditLibrary(m) => {
                self.edit = Some(EditWindow {
                    target: EditTarget::Library(m.id.clone()),
                    name: m.name.clone(),
                    density: density_text(&m),
                    color: m.color,
                    hex: planora_material::format_color(m.color),
                    gloss: m.gloss,
                    error: None,
                });
            }
            Act::EditDesign(m) => {
                self.edit = Some(EditWindow {
                    target: EditTarget::Design(m.id.clone()),
                    name: m.display_name(),
                    density: density_text(&m),
                    color: m.color,
                    hex: planora_material::format_color(m.color),
                    gloss: m.gloss,
                    error: None,
                });
            }
            Act::DeleteLibrary(id) => {
                cfg.custom.retain(|c| c.id != id);
                // Das gelöschte Standardmaterial der Einstellung wird „Kein Material“.
                if cfg.default.as_deref() == Some(id.as_str()) {
                    cfg.default = None;
                }
            }
            Act::RemoveDesign(id) => {
                state.document.remove_unused_design_material(&id);
            }
            Act::RefreshDesign(from) => {
                state.document.refresh_design_material(&from);
            }
        }
    }

    /// Fenster „Kopieren und bearbeiten“ bzw. „Material bearbeiten“: Name (Pflicht, eindeutig)
    /// und Dichte (> 0, über [`parse_density`]).
    fn edit_window(&mut self, ctx: &egui::Context, state: &mut AppState, cfg: &mut MaterialConfig) {
        let Some(mut edit) = self.edit.take() else {
            return;
        };
        let title = match edit.target {
            EditTarget::Copy => tr!("material-copy-title"),
            _ => tr!("material-edit-title"),
        };
        let (mut ok, mut cancel, mut open) = (false, false, true);
        let (mut ok_button, mut cancel_button) = (false, false);
        let dark = ctx.global_style().visuals.dark_mode;
        // Esc schließt zuerst den offenen Farbwähler, nicht dieses Fenster.
        let popup_open = egui::Popup::is_any_open(ctx);
        Dialog::new(title, DialogSize::Prompt)
            .dock_key("material_edit")
            .id(egui::Id::unique("planora_material_edit"))
            .open(&mut open)
            .show_with_footer(
                ctx,
                |ui| {
                    egui::Grid::new("material_edit_grid")
                        .num_columns(2)
                        .show(ui, |ui| {
                            ui.label(tr!("material-name"));
                            let r = theme::text_field(
                                ui,
                                egui::TextEdit::singleline(&mut edit.name)
                                    .id(egui::Id::unique("planora_material_edit_name"))
                                    .char_limit(MAX_CUSTOM_TEXT_CHARS)
                                    .desired_width(240.0),
                            );
                            ok |= crate::dialog::left_with_enter(ui, &r);
                            ui.end_row();
                            ui.label(tr!("material-density"));
                            ui.horizontal(|ui| {
                                let r = theme::text_field(
                                    ui,
                                    egui::TextEdit::singleline(&mut edit.density)
                                        .id(egui::Id::unique("planora_material_edit_density"))
                                        .char_limit(DENSITY_CHARS)
                                        .desired_width(140.0),
                                );
                                ok |= crate::dialog::left_with_enter(ui, &r);
                                ui.label("g/cm³");
                            });
                            ui.end_row();
                            // Farbe und Glanz eines eigenen Materials (Spec §5); die Kopie im
                            // Entwurf ändert ihr Aussehen im Fenster „Erscheinungsbild“.
                            if !matches!(edit.target, EditTarget::Design(_)) {
                                ui.label(tr!("material-color"));
                                let (_, enter) = crate::appearance_dialog::color_field(
                                    ui,
                                    &mut edit.color,
                                    &mut edit.hex,
                                    egui::Id::unique("planora_material_edit_color"),
                                );
                                ok |= enter;
                                ui.end_row();
                                ui.label(tr!("material-gloss"));
                                crate::appearance_dialog::gloss_field(ui, &mut edit.gloss);
                                ui.end_row();
                            }
                        });
                    if let Some(e) = &edit.error {
                        ui.colored_label(crate::browser::error_color(dark), e);
                    }
                    if !popup_open && crate::dialog::escape_pressed(ui, true) {
                        cancel = true;
                    }
                },
                |ui| {
                    ui.horizontal(|ui| {
                        if ui.button(tr!("common-ok")).clicked() {
                            ok_button = true;
                        }
                        if ui.button(tr!("common-cancel")).clicked() {
                            cancel_button = true;
                        }
                    });
                },
            );
        ok |= ok_button;
        if cancel || cancel_button || !open {
            return;
        }
        if !ok {
            self.edit = Some(edit);
            return;
        }
        match check_edit(&edit, state, cfg) {
            Err(e) => {
                edit.error = Some(e);
                self.edit = Some(edit);
            }
            Ok((name, density)) => match edit.target.clone() {
                EditTarget::Copy => cfg.custom.push(CustomMaterial {
                    id: format!("user-{}", planora_project::fsutil::new_id()),
                    name,
                    density,
                    color: edit.color,
                    gloss: edit.gloss,
                }),
                EditTarget::Library(id) => {
                    if let Some(c) = cfg.custom.iter_mut().find(|c| c.id == id) {
                        c.name = name;
                        c.density = density;
                        c.color = edit.color;
                        c.gloss = edit.gloss;
                    }
                }
                EditTarget::Design(id) => {
                    state.document.edit_design_material(&id, name, density);
                }
            },
        }
    }
}

/// Hinweis, wenn die eigenen Materialien nicht in `config.json` geschrieben werden konnten.
pub fn save_failed_text() -> String {
    tr!("material-not-saved")
}

/// Feld der Suche.
fn search_id() -> egui::Id {
    egui::Id::unique("planora_material_search")
}

/// Ein aufklappbarer Abschnitt; beim Suchen flach (nur Überschrift), damit jeder Treffer zu
/// sehen ist und das Auf- und Zuklappen danach unverändert bleibt.
fn section(
    ui: &mut egui::Ui,
    title: &str,
    salt: &str,
    searching: bool,
    add: impl FnOnce(&mut egui::Ui),
) {
    if searching {
        ui.strong(title);
        ui.indent(("material_flat", salt), add);
    } else {
        let default_open = matches!(salt, "design" | "library");
        egui::CollapsingHeader::new(title)
            .id_salt(("material_section", salt))
            .default_open(default_open)
            .show(ui, add);
    }
}

/// Eine Materialzeile: Farbquadrat, Name, Dichte in g/cm³, ★ beim Standardmaterial; Tooltip
/// mit Name, Dichte in g/cm³ und kg/m³ und (nur Bibliothek) der Quelle. `drag`: ziehbar.
fn row(ui: &mut egui::Ui, m: &Material, star: bool, drag: bool, source: bool) -> egui::Response {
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
    let ink = visuals.text_color();
    let weak = visuals.weak_text_color();
    let swatch = Rect::from_center_size(
        pos2(rect.left() + theme::SPACE_1 + SWATCH / 2.0, rect.center().y),
        vec2(SWATCH, SWATCH),
    );
    // Farbfeld in der Farbe des Materials (eine umgefärbte Kopie zeigt ihre neue Farbe).
    crate::appearance_dialog::paint_swatch(ui.painter(), swatch, m.color, m.gloss);
    ui.painter().text(
        pos2(swatch.right() + theme::SPACE_2, rect.center().y),
        egui::Align2::LEFT_CENTER,
        m.display_name(),
        theme::label_font(),
        ink,
    );
    ui.painter().text(
        pos2(rect.right() - STAR_W, rect.center().y),
        egui::Align2::RIGHT_CENTER,
        density_label(m),
        theme::label_font(),
        weak,
    );
    if star {
        ui.painter().text(
            pos2(rect.right() - STAR_W / 2.0, rect.center().y),
            egui::Align2::CENTER_CENTER,
            crate::icons::glyph(crate::icons::Icon::Favorite).to_string(),
            egui::FontId::new(14.0, crate::fonts::icons()),
            theme::accent(visuals.dark_mode),
        );
    }
    if resp.dragged() && drag {
        egui::DragAndDrop::set_payload(
            ui.ctx(),
            MaterialDrag {
                material: m.clone(),
            },
        );
    }
    let m = m.clone();
    resp.on_hover_ui(move |ui| {
        ui.strong(m.display_name());
        ui.label(format!(
            "{} · {}",
            density_label(&m),
            tr!(
                "material-density-kg",
                value = planora_i18n::fmt_num(m.density, 0)
            )
        ));
        if star {
            ui.label(tr!("material-is-default"));
        }
        if source && let Some(s) = &m.source {
            ui.weak(tr!("material-source", source = s.clone()));
        }
    })
}

/// Der Eintrag der Bibliothek zur Kopie `m` im Entwurf: das eingebaute Material gleicher
/// Kennung oder das eigene aus `config.json`; `None`, wenn es keinen gibt (etwa ein gelöschtes
/// eigenes Material). Nur dann bietet das Menü „Aus Bibliothek aktualisieren“ an (Spec 15).
pub fn library_source(m: &Material, cfg: &MaterialConfig) -> Option<Material> {
    planora_material::builtin(&m.id)
        .cloned()
        .or_else(|| cfg.custom_material(&m.id))
}

/// Rechtsklickmenü einer Zeile unter „In diesem Entwurf“; `source` ist ihr Eintrag der
/// Bibliothek ([`library_source`]).
fn design_menu(
    ui: &mut egui::Ui,
    m: &Material,
    used: bool,
    source: Option<&Material>,
    read_only: bool,
    acts: &mut Vec<Act>,
) {
    if !m.is_builtin()
        && ui
            .add_enabled(!read_only, egui::Button::new(tr!("material-edit")))
            .clicked()
    {
        acts.push(Act::EditDesign(m.clone()));
        ui.close();
    }
    if ui
        .add_enabled(!read_only, egui::Button::new(tr!("material-copy-edit")))
        .clicked()
    {
        acts.push(Act::CopyEdit(m.clone()));
        ui.close();
    }
    if let Some(src) = source
        && ui
            .add_enabled(
                !read_only,
                egui::Button::new(tr!("material-refresh-from-library")),
            )
            .clicked()
    {
        acts.push(Act::RefreshDesign(src.clone()));
        ui.close();
    }
    if ui
        .add_enabled(
            !read_only && !used,
            egui::Button::new(tr!("material-remove-from-design")),
        )
        .on_disabled_hover_text(tr!("material-remove-used"))
        .clicked()
    {
        acts.push(Act::RemoveDesign(m.id.clone()));
        ui.close();
    }
}

/// Rechtsklickmenü einer Zeile der Bibliothek.
fn library_menu(ui: &mut egui::Ui, m: &Material, read_only: bool, acts: &mut Vec<Act>) {
    if ui
        .add_enabled(!read_only, egui::Button::new(tr!("material-copy-edit")))
        .clicked()
    {
        acts.push(Act::CopyEdit(m.clone()));
        ui.close();
    }
    if m.is_builtin() {
        return;
    }
    if ui
        .add_enabled(!read_only, egui::Button::new(tr!("material-edit")))
        .clicked()
    {
        acts.push(Act::EditLibrary(m.clone()));
        ui.close();
    }
    if ui
        .add_enabled(!read_only, egui::Button::new(tr!("material-delete")))
        .clicked()
    {
        acts.push(Act::DeleteLibrary(m.id.clone()));
        ui.close();
    }
}

/// Vorschau am Zeiger beim Ziehen.
fn drag_preview(ctx: &egui::Context, m: &Material) {
    let Some(p) = ctx.pointer_hover_pos() else {
        return;
    };
    egui::Area::new(egui::Id::unique("planora_material_drag_preview"))
        .order(egui::Order::Tooltip)
        .fixed_pos(p + vec2(14.0, 14.0))
        .interactable(false)
        .show(ctx, |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                ui.label(m.display_name());
            });
        });
}

/// „7,850 g/cm³“ in der Schreibweise der Sprache.
pub fn density_label(m: &Material) -> String {
    format!("{} g/cm³", planora_i18n::fmt_num(m.density_g_cm3(), 3))
}

/// Dichte als Vorgabe der Eingabe (g/cm³, ohne Einheit).
fn density_text(m: &Material) -> String {
    planora_i18n::fmt_num(m.density_g_cm3(), 3)
}

/// Die Zeilen „In diesem Entwurf“: die Kopien im Dokument, das gesetzte Standardmaterial vorn,
/// wenn es keine Kopie hat; `true` beim Standardmaterial. Ohne Zuweisung und ohne Standard ist
/// die Liste leer (kein Material, Spec §6).
pub fn design_rows(state: &AppState) -> Vec<(Material, bool)> {
    let doc = &state.document;
    let def = doc.default_material();
    let def_id = def.as_ref().map(|m| m.id.clone());
    let mut list = doc.materials().in_design.clone();
    if let Some(def) = def
        && !list.iter().any(|m| m.id == def.id)
    {
        list.insert(0, def);
    }
    list.into_iter()
        .map(|m| {
            let d = def_id.as_deref() == Some(m.id.as_str());
            (m, d)
        })
        .collect()
}

/// Wird `id` im Dokument benutzt (gesetztes Standardmaterial oder an einem Körper)?
fn is_used(state: &AppState, id: &str) -> bool {
    let doc = &state.document;
    doc.materials().default.as_deref() == Some(id)
        || doc.materials().assigned.values().any(|a| a == id)
}

/// Alle Namen, mit denen ein neuer Name nicht übereinstimmen darf (klein geschrieben), ohne den
/// Eintrag `skip`.
fn taken_names(state: &AppState, cfg: &MaterialConfig, skip: Option<&str>) -> Vec<String> {
    let other = |id: &str| skip != Some(id);
    library()
        .iter()
        .chain(state.document.materials().in_design.iter())
        .filter(|m| other(&m.id))
        .map(Material::display_name)
        .chain(
            cfg.custom
                .iter()
                .filter(|c| other(&c.id))
                .map(|c| c.name.clone()),
        )
        .map(|n| n.trim().to_lowercase())
        .collect()
}

/// Vorschlag „<Name> (Kopie)“, bei Bedarf mit Nummer, damit er frei ist.
fn copy_name(m: &Material, state: &AppState, cfg: &MaterialConfig) -> String {
    let taken = taken_names(state, cfg, None);
    let base = tr!("material-copy-name", name = m.display_name());
    let mut name = base.clone();
    let mut n = 2;
    while taken.contains(&name.to_lowercase()) && n < 1000 {
        name = format!("{base} {n}");
        n += 1;
    }
    name
}

/// Prüft Name und Dichte des Bearbeiten-Fensters; gibt Name und Dichte in kg/m³ oder den Grund.
fn check_edit(
    edit: &EditWindow,
    state: &AppState,
    cfg: &MaterialConfig,
) -> Result<(String, f64), String> {
    let name = edit.name.trim().to_string();
    if name.is_empty() {
        return Err(tr!("material-name-required"));
    }
    let skip = match &edit.target {
        EditTarget::Copy => None,
        EditTarget::Library(id) | EditTarget::Design(id) => Some(id.as_str()),
    };
    if taken_names(state, cfg, skip).contains(&name.to_lowercase()) {
        return Err(tr!("material-name-taken", name = name));
    }
    let density = parse_density(&edit.density)
        .filter(|d| *d <= MAX_CUSTOM_DENSITY)
        .ok_or_else(|| tr!("material-density-invalid"))?;
    if edit.target == EditTarget::Copy && cfg.custom.len() >= MAX_CUSTOM_MATERIALS {
        return Err(tr!(
            "material-too-many",
            max = MAX_CUSTOM_MATERIALS.to_string()
        ));
    }
    Ok((name, density))
}

// ---- Ablegen ----------------------------------------------------------------------------------

/// Die gewählten Körper (Indizes in `bodies`), mit der Mehrfachauswahl per Strg-Klick (R4).
pub fn selected_bodies(state: &AppState) -> Vec<usize> {
    state.body_selection()
}

/// Die Körper, die ein auf `body` abgelegtes Material bekommen: die ganze Auswahl, wenn `body`
/// dazugehört (Fusion: vorab markieren, dann zuweisen), sonst nur `body`.
pub fn drop_targets(state: &AppState, body: usize) -> Vec<usize> {
    let sel = selected_bodies(state);
    if sel.contains(&body) { sel } else { vec![body] }
}

/// Die Schlüssel der Körper, denen „Material entfernen“ auf `body` gilt: wie beim Zuweisen
/// die ganze Auswahl, wenn `body` dazugehört ([`drop_targets`]), sonst nur `body`.
pub fn removal_targets(state: &AppState, body: usize) -> Vec<BodyKey> {
    keys_of(state, &drop_targets(state, body))
}

/// Weist `m` dem Körper `body` (bzw. der Auswahl, [`drop_targets`]) zu: ein Rückgängig-Schritt.
pub fn assign_to_body(state: &mut AppState, body: usize, m: &Material) {
    let keys: Vec<BodyKey> = drop_targets(state, body)
        .into_iter()
        .filter_map(|i| state.bodies.get(i))
        .map(|b| state.document.body_key(b.source))
        .collect();
    if !keys.is_empty() {
        state.document.assign_material(&keys, m);
    }
}

/// Eingabe der Ansicht, während ein Material gezogen wird: der Körper unter dem Zeiger wird
/// hervorgehoben, Loslassen weist zu. `response` und `pv` gehören zum Ansichtsfenster unter dem
/// Zeiger (Spec §5.8), das dafür nicht aktiv sein muss.
pub fn view_drop(ui: &egui::Ui, response: &egui::Response, pv: &PaneView, state: &mut AppState) {
    let rect = pv.rect;
    let Some(drag) = state.material_drag.clone() else {
        return;
    };
    let pos = ui
        .input(|i| i.pointer.hover_pos())
        .filter(|_| response.contains_pointer());
    let hit = pos.and_then(|p| {
        let cursor = glam::Vec2::new(p.x - rect.left(), p.y - rect.top());
        let viewport = glam::Vec2::new(rect.width(), rect.height());
        match state.view_click_at_in(&pv.camera, cursor, viewport)? {
            crate::plane_dialog::PlaneClick::View(pick) => pick_body(pick).map(|b| (pick, b)),
            crate::plane_dialog::PlaneClick::Standard(_) => None,
        }
    });
    // Fläche unter dem Zeiger wie beim Zeigen; außerhalb der Ansicht keine (eine Körperzeile
    // des Browsers setzt `material_drop` selbst).
    state.set_hover(hit.map(|(p, _)| p));
    if pos.is_some() {
        state.material_drop = hit.map(|(_, b)| b);
    }
    if ui.input(|i| i.pointer.any_released())
        && let Some((_, b)) = hit
    {
        assign_to_body(state, b, &drag.material);
        egui::DragAndDrop::clear_payload(ui.ctx());
        state.material_drag = None;
        state.material_drop = None;
    }
}

/// Körper einer Auswahl in der Ansicht.
fn pick_body(p: planora_render::Pick) -> Option<usize> {
    use planora_render::{EdgeRef, FaceRef, Pick};
    match p {
        Pick::Face(FaceRef { body, .. })
        | Pick::Edge(EdgeRef { body, .. })
        | Pick::Vertex { body, .. } => Some(body),
        _ => None,
    }
}

/// Umriss des Körpers unter dem Zeiger beim Ziehen (obenauf, in der Farbe der Hervorhebung),
/// nur bei Netzkörpern: Körper mit Flächen leuchten ganz über die Szene
/// ([`AppState::scene_marks`], Z-10b-3).
pub fn drop_outline(state: &AppState, pv: &PaneView) -> Vec<Shape> {
    let Some(b) = state.material_drop.filter(|&b| !state.body_has_faces(b)) else {
        return Vec::new();
    };
    body_outline(state, pv, b, Stroke::new(2.0, theme::accent(state.dark)))
}

/// Umrisse der Netzkörper einer Mehrfachauswahl (R4); Körper mit Flächen färbt die Szene ganz
/// ([`AppState::scene_marks`], Z-10b-3). Ein einzelner gewählter Körper zeigt seine gewählte
/// Fläche wie bisher.
pub fn selection_outline(state: &AppState, pv: &PaneView) -> Vec<Shape> {
    let sel = state.body_selection();
    if sel.len() < 2 {
        return Vec::new();
    }
    let stroke = Stroke::new(1.5, theme::accent(state.dark));
    sel.into_iter()
        .filter(|&b| !state.is_body_hidden(b) && !state.body_has_faces(b))
        .flat_map(|b| body_outline(state, pv, b, stroke))
        .collect()
}

/// Kantenzug des Körpers `b` als Linien im Bildrechteck `rect`.
pub(crate) fn body_outline(
    state: &AppState,
    pv: &PaneView,
    b: usize,
    stroke: Stroke,
) -> Vec<Shape> {
    target_outline(
        state,
        pv,
        &crate::measure_target::MeasureTarget::Body(b),
        stroke,
    )
}

/// Umriss des Ziels `target` (Körper, Fläche, Kante) als Linien im Bildrechteck `rect`.
pub(crate) fn target_outline(
    state: &AppState,
    pv: &PaneView,
    target: &crate::measure_target::MeasureTarget,
    stroke: Stroke,
) -> Vec<Shape> {
    let rect = pv.rect;
    let view = glam::Vec2::new(rect.width(), rect.height());
    let paths = crate::measure_overlay::target_paths(state, target);
    paths
        .iter()
        .filter_map(|path| {
            let pts: Vec<Pos2> = path
                .iter()
                .map(|p| {
                    pv.camera
                        .project(glam::Vec3::new(p.x as f32, p.y as f32, p.z as f32), view)
                        .map(|v| pos2(rect.left() + v.x, rect.top() + v.y))
                })
                .collect::<Option<Vec<_>>>()?;
            (pts.len() > 1).then(|| Shape::line(pts, stroke))
        })
        .collect()
}

/// Was „Material entfernen“ bzw. „Standardmaterial entfernen“ wegnimmt (Spec §6).
#[derive(Clone, Debug, PartialEq)]
pub enum MaterialRemoval {
    /// Die Zuweisung dieser Körper.
    Bodies(Vec<BodyKey>),
    /// Das Standardmaterial des Dokuments.
    Default,
}

/// Die Schlüssel der Körper `bodies` (Indizes in `state.bodies`).
fn keys_of(state: &AppState, bodies: &[usize]) -> Vec<BodyKey> {
    bodies
        .iter()
        .filter_map(|&i| state.bodies.get(i))
        .map(|b| state.document.body_key(b.source))
        .collect()
}

/// Hat einer der Körper `keys` eine eigene Zuweisung (sonst ist „Material entfernen“ gesperrt)?
pub fn any_assigned(state: &AppState, keys: &[BodyKey]) -> bool {
    keys.iter()
        .any(|k| state.document.materials().assigned.contains_key(k))
}

/// Menüeintrag „Material entfernen“ für die Körper `keys` (gesperrt ohne Zuweisung und in alten
/// Versionen); `true` beim Klick.
pub fn remove_entry(
    ui: &mut egui::Ui,
    state: &AppState,
    keys: &[BodyKey],
    read_only: bool,
) -> bool {
    ui.add_enabled(
        !read_only && any_assigned(state, keys),
        egui::Button::new(tr!("menu-remove-material")),
    )
    .clicked()
}

/// Rechtsklickmenü auf einem Körper in der Ansicht: „Physisches Material …“, „Material
/// entfernen“, „Erscheinungsbild …“, „Erscheinungsbild entfernen“, bei einer überschriebenen
/// Fläche „Erscheinungsbild der Fläche entfernen“ und „Eigenschaften“ (für die ganze Auswahl).
pub fn show_body_pick_menu(ui: &egui::Ui, state: &mut AppState) {
    let Some(at) = state.body_pick_menu else {
        return;
    };
    if state.selected_body.is_none() {
        state.body_pick_menu = None;
        return;
    }
    let km = crate::keymap::mouse::current(ui.ctx());
    let mut chosen = false;
    let mut properties = false;
    let mut remove = false;
    let mut appearance = false;
    let mut appearance_removal = None;
    let mut create_set = false;
    let keys = keys_of(state, &state.body_selection());
    let read_only = state.read_only_view;
    let response = theme::field_area(egui::Id::unique("planora-body-pick-menu"), pos2(at.0, at.1))
        .order(egui::Order::Foreground)
        .constrain(true)
        .show(ui.ctx(), |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                theme::menu_style(ui.style_mut());
                chosen = material_entry(ui, &km).clicked();
                remove = remove_entry(ui, state, &keys, read_only);
                // Erscheinungsbild (Task 5): Fenster, Entfernen am Körper, an der Fläche.
                appearance = crate::appearance_dialog::appearance_entry(ui, &km).clicked();
                if crate::appearance_dialog::remove_entry(ui, state, &keys, read_only) {
                    appearance_removal = Some(crate::appearance_dialog::AppearanceRemoval::Bodies(
                        keys.clone(),
                    ));
                }
                if let Some(r) = crate::appearance_dialog::face_remove_entry(
                    ui,
                    state,
                    state.body_pick_face,
                    read_only,
                ) {
                    appearance_removal = Some(r);
                }
                properties = crate::properties_dialog::properties_entry(ui, &km).clicked();
                // TP 8: „Auswahlsatz erstellen“ aus der Auswahl (wie Fusion).
                ui.separator();
                create_set = crate::browser::selection_set_create_entry(ui, !read_only);
            });
        });
    let outside = ui.input(|i| i.pointer.primary_pressed())
        && ui
            .input(|i| i.pointer.interact_pos())
            .is_some_and(|p| !response.response.rect.contains(p));
    let escape = ui.input(|i| i.key_pressed(egui::Key::Escape));
    if chosen {
        state.body_pick_menu = None;
        state.material_request = true;
    } else if remove {
        state.body_pick_menu = None;
        state.material_removal = Some(MaterialRemoval::Bodies(keys));
    } else if appearance {
        state.body_pick_menu = None;
        state.appearance_request = true;
    } else if let Some(r) = appearance_removal {
        state.body_pick_menu = None;
        state.appearance_removal = Some(r);
    } else if properties {
        state.body_pick_menu = None;
        state.properties_request = Some(state.body_selection());
    } else if create_set {
        state.body_pick_menu = None;
        let _ = state.create_selection_set();
    } else if outside || escape {
        state.body_pick_menu = None;
    }
}

/// Menüeintrag „Physisches Material …“ mit seiner Taste aus der Belegung.
pub fn material_entry(ui: &mut egui::Ui, km: &crate::keymap::Keymap) -> egui::Response {
    let keys = crate::keymap::shortcut_hint(km, crate::keymap::Action::PhysicalMaterial);
    let mut b = crate::icons::button(crate::icons::Icon::Material, tr!("menu-edit-material"));
    if !keys.is_empty() {
        b = b.shortcut_text(egui::RichText::new(keys).font(theme::kbd_font()));
    }
    ui.add(b)
}

// ---- Arbeitsbereich ---------------------------------------------------------------------------

/// Öffnet das Fenster (Bearbeiten → Physisches Material, Rechtsklick auf einen Körper). In der
/// Zeichnung ohne Wirkung; ein offenes Fenster bleibt, wie es ist. Andere Fenster und Werkzeuge
/// bleiben offen (kein Befehl).
pub fn open(ws: &mut Workspace) {
    let tab = ws.active_tab_mut();
    if matches!(
        tab.state.drawing_ui.area,
        crate::drawing_state::WorkArea::Drawing(_)
    ) || tab.material_dialog.is_some()
    {
        return;
    }
    tab.material_dialog = Some(MaterialDialog::new());
}

/// Zeigt das Fenster des aktiven Tabs (und öffnet es auf Wunsch aus einem Kontextmenü).
/// Geänderte eigene Materialien werden sofort in `config.json` geschrieben.
pub fn show_in_ws(ctx: &egui::Context, ws: &mut Workspace) {
    if std::mem::take(&mut ws.active_tab_mut().state.material_request) {
        open(ws);
    }
    let read_only = ws.active_tab().read_only;
    // „Material entfernen“, „Standardmaterial entfernen“: je ein Rückgängig-Schritt, nicht in
    // alten Versionen.
    if let Some(r) = ws.active_tab_mut().state.material_removal.take()
        && !read_only
    {
        let doc = &mut ws.active_tab_mut().state.document;
        match r {
            MaterialRemoval::Bodies(keys) => doc.remove_material(&keys),
            MaterialRemoval::Default => doc.clear_default_material(),
        }
    }
    let mut cfg = ws.config.materials.clone();
    let tab = ws.active_tab_mut();
    let Some(mut dialog) = tab.material_dialog.take() else {
        tab.state.material_drag = None;
        tab.state.material_drop = None;
        return;
    };
    dialog.read_only = read_only;
    let keep = dialog.show(ctx, &mut tab.state, &mut cfg);
    finish(ws, dialog, keep, cfg);
}

/// Schluss eines Bilds des Fensters: `cfg` sind die eigenen Materialien danach; weichen sie von
/// `ws.config.materials` ab, werden sie übernommen und sofort in `config.json` geschrieben.
/// `keep`: Das Fenster bleibt offen (sonst ist `dialog` danach weg).
pub fn finish(ws: &mut Workspace, mut dialog: MaterialDialog, keep: bool, cfg: MaterialConfig) {
    if !keep {
        let state = &mut ws.active_tab_mut().state;
        state.material_drag = None;
        state.material_drop = None;
    }
    if cfg != ws.config.materials {
        let (custom, default) = (cfg.custom.clone(), cfg.default.clone());
        ws.config.materials = cfg;
        // Misslingt das Schreiben, gelten die Materialien bis zum Beenden; das Fenster sagt es
        // (bis zum nächsten gelungenen Schreiben), statt sie still zu verlieren. Schließt das
        // Fenster im selben Bild, sagt es die Statuszeile (P1-35).
        let written = Config::update_at(&ws.config_path, |c| {
            c.materials.custom = custom;
            c.materials.default = default;
        })
        .is_ok();
        dialog.save_failed = !written;
        if !keep && !written {
            ws.active_tab_mut().state.message = Some(save_failed_text());
        }
    }
    if keep {
        ws.active_tab_mut().material_dialog = Some(dialog);
    }
}
