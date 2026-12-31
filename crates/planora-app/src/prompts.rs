//! Fenster für Rückfragen des Arbeitsbereichs. Die Knöpfe rufen nur Methoden des
//! [`Workspace`] auf; Eingabefelder bleiben erhalten, indem der Prompt geklont, bearbeitet und
//! zurückgeschrieben wird.

use crate::dialog::{Dialog, DialogSize};
use crate::keymap::{self, Action, Keymap};
use crate::opening::{Loaded, What};
use crate::theme;
use crate::workspace::{After, Prompt, SaveOutcome, Workspace};
use planora_i18n::tr;
use planora_project::docstore::LockMode;
use planora_project::library::{NodeKind, NodePath, TreeNode};

/// Zeigt `ws.prompt` als Fenster und führt die Knöpfe aus. Vorher in jedem Bild
/// [`Workspace::refresh_prompts`] aufrufen, damit offene Autosicherungs-Angebote erscheinen.
pub fn show(ctx: &egui::Context, ws: &mut Workspace) {
    let Some(prompt) = ws.prompt.clone() else {
        return;
    };
    match prompt {
        Prompt::SaveChanges { tab, then } => save_changes(ctx, ws, tab, then),
        Prompt::SaveComment {
            tab,
            then,
            comment,
            branch,
        } => save_comment(ctx, ws, tab, then, comment, branch),
        Prompt::SaveAs {
            tab,
            then,
            parent,
            name,
            comment,
        } => save_as(ctx, ws, tab, then, parent, name, comment),
        Prompt::TakeOver { path, version } => take_over(ctx, ws, path, version),
        Prompt::AutosaveOffer { tab } => autosave_offer(ctx, ws, tab),
        Prompt::Notice(text) => notice(ctx, ws, &text),
        Prompt::RemovePlugin { id, name, dev_twin } => remove_plugin(ctx, ws, &id, &name, dev_twin),
        Prompt::RemovePluginData { tab, id, size } => remove_plugin_data(ctx, ws, tab, &id, size),
    }
}

/// Esc beantwortet die offene Rückfrage wie „Abbrechen“ (den Hinweis wie „OK“) und wird
/// verbraucht; vor Tasten, Werkzeugen und Fenstern aufrufen. Tippt ein Feld, nimmt Esc nur
/// das Feld. Das Angebot der Autosicherung hat kein „Abbrechen“: Esc lässt es stehen, erreicht
/// aber auch nichts dahinter.
pub fn take_escape(ctx: &egui::Context, ws: &mut Workspace) {
    let Some(prompt) = &ws.prompt else {
        return;
    };
    if crate::viewport::typing(ctx)
        || egui::Popup::is_any_open(ctx)
        || !ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
    {
        return;
    }
    if !matches!(prompt, Prompt::AutosaveOffer { .. }) {
        ws.prompt = None;
    }
}

/// Mittiges, festes Fenster für eine Rückfrage, immer über allen anderen.
fn window(ctx: &egui::Context, key: &str, title: &str, add_contents: impl FnMut(&mut egui::Ui)) {
    Dialog::new(title, DialogSize::Prompt)
        .id(egui::Id::unique(("planora_prompt", key)))
        .fixed()
        .on_top()
        .show(ctx, add_contents);
}

fn tab_name(ws: &Workspace, tab: u64) -> String {
    ws.tab_index(tab)
        .map(|i| ws.tabs[i].title())
        .unwrap_or_default()
}

/// Titel der Rückfrage, wenn PlanoraCAD für ein Update neu startet.
pub fn save_for_update_title() -> String {
    tr!("prompt-update-restart-title")
}

/// Text der Rückfrage beim Neustart für ein Update.
pub fn save_for_update_text(name: &str) -> String {
    tr!("prompt-update-restart-text", name = name)
}

/// „Änderungen speichern?“; beim Beenden für ein Update ([`Workspace::quit_for_update`]) mit
/// Titel und Text, die das Update nennen. Die Knöpfe sind dieselben.
fn save_changes(ctx: &egui::Context, ws: &mut Workspace, tab: u64, then: After) {
    let name = tab_name(ws, tab);
    let mut choice = None;
    let for_update = ws.quit_for_update && then == After::Quit;
    let (title, text) = if for_update {
        (save_for_update_title(), save_for_update_text(&name))
    } else {
        (
            tr!("prompt-save-changes-title"),
            tr!("prompt-save-changes-text", name = name),
        )
    };
    window(ctx, "save_changes", &title, |ui| {
        ui.add(egui::Label::new(text.as_str()).wrap());
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            if ui.button(tr!("common-save")).clicked() {
                choice = Some(0);
            }
            if ui.button(tr!("common-discard")).clicked() {
                choice = Some(1);
            }
            if ui.button(tr!("common-cancel")).clicked() {
                choice = Some(2);
            }
        });
    });
    match choice {
        Some(0) => ws.save_for_prompt(),
        Some(1) => ws.discard_and_continue(),
        Some(2) => ws.prompt = None,
        _ => {}
    }
}

fn save_comment(
    ctx: &egui::Context,
    ws: &mut Workspace,
    tab: u64,
    then: Option<After>,
    mut comment: String,
    mut branch: Option<String>,
) {
    let mut done = None;
    window(
        ctx,
        "save_comment",
        &tr!("prompt-save-version-title"),
        |ui| {
            if let Some(b) = branch.as_mut() {
                ui.label(tr!("prompt-save-version-branch-note"));
                ui.horizontal(|ui| {
                    ui.label(tr!("prompt-branch"));
                    theme::text_field(ui, egui::TextEdit::singleline(b));
                });
            }
            ui.horizontal(|ui| {
                ui.label(tr!("prompt-comment"));
                theme::text_field(ui, egui::TextEdit::singleline(&mut comment));
            });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                let ok = branch.as_ref().is_none_or(|b| !b.trim().is_empty());
                if ui
                    .add_enabled(ok, egui::Button::new(tr!("common-save")))
                    .clicked()
                {
                    done = Some(true);
                }
                if ui.button(tr!("common-cancel")).clicked() {
                    done = Some(false);
                }
            });
        },
    );
    match done {
        Some(true) => {
            ws.prompt = None;
            let Some(i) = ws.tab_index(tab) else { return };
            ws.activate(i);
            match ws.save_active(&comment, branch.as_deref().map(str::trim)) {
                Ok(SaveOutcome::Saved(_)) => ws.finish_after(tab, then),
                // Stand ist nicht die Spitze: Zweignamen nachfragen
                Ok(SaveOutcome::NeedsBranch) => {
                    ws.prompt = Some(Prompt::SaveComment {
                        tab,
                        then,
                        comment,
                        branch: Some(String::new()),
                    });
                }
                Ok(SaveOutcome::NeedsLocation) => {
                    let name = ws.tabs[i].name.clone();
                    ws.prompt = Some(Prompt::SaveAs {
                        tab,
                        then,
                        parent: Vec::new(),
                        name,
                        comment,
                    });
                }
                Err(e) => ws.prompt = Some(Prompt::Notice(e)),
            }
        }
        Some(false) => ws.prompt = None,
        None => {
            ws.prompt = Some(Prompt::SaveComment {
                tab,
                then,
                comment,
                branch,
            })
        }
    }
}

/// Aufklappbarer Baum der Projekte und Ordner; ein Klick wählt das Ziel.
fn container_tree(ui: &mut egui::Ui, nodes: &[TreeNode], selected: &mut NodePath) {
    for node in nodes {
        if node.kind == NodeKind::Document {
            continue;
        }
        let is_selected = *selected == node.path;
        let has_children = node.children.iter().any(|c| c.kind != NodeKind::Document);
        let label = node.name.clone();
        if has_children {
            let id = ui.make_persistent_id(("speichern_unter", &node.path));
            egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, true)
                .show_header(ui, |ui| {
                    if ui.selectable_label(is_selected, label).clicked() {
                        *selected = node.path.clone();
                    }
                })
                .body(|ui| container_tree(ui, &node.children, selected));
        } else {
            ui.horizontal(|ui| {
                // gleiche Einrückung wie Knoten mit Aufklapp-Pfeil
                ui.add_space(ui.spacing().indent);
                if ui.selectable_label(is_selected, label).clicked() {
                    *selected = node.path.clone();
                }
            });
        }
    }
}

/// Hinweis in „Speichern unter“, wenn es noch kein Projekt gibt: nennt die Taste für Projekte
/// aus der Tastenbelegung, ohne Taste den Weg über das Menü „Datei“.
pub fn no_project_hint(km: &Keymap) -> String {
    let keys = keymap::shortcut_hint(km, Action::Projects);
    let open = if keys.is_empty() {
        tr!(
            "prompt-no-project-via-menu",
            entry = crate::app::projects_entry()
        )
    } else {
        tr!("prompt-no-project-via-keys", keys = keys)
    };
    tr!("prompt-no-project", open = open)
}

fn save_as(
    ctx: &egui::Context,
    ws: &mut Workspace,
    tab: u64,
    then: Option<After>,
    mut parent: NodePath,
    mut name: String,
    mut comment: String,
) {
    let tree = ws.library.as_ref().map(|l| l.tree());
    let no_project_hint = no_project_hint(&ws.keymap);
    let mut done = None;
    window(ctx, "save_as", &tr!("prompt-save-as-title"), |ui| {
        match &tree {
            None => {
                // Bei offener Rückfrage sind Projekte und Einstellungen gesperrt: erst schließen.
                // (Kein „→“: das Zeichen fehlt in den Schriften.)
                ui.label(tr!("prompt-no-library"));
            }
            Some(Err(e)) => {
                ui.label(tr!("prompt-tree-error", error = e.to_string()));
            }
            Some(Ok(nodes)) => {
                ui.label(tr!("prompt-target"));
                egui::Frame::group(ui.style()).show(ui, |ui| {
                    let area = egui::ScrollArea::vertical()
                        .max_height(220.0)
                        .auto_shrink([false, true]);
                    theme::scroll_area(ui, area, |ui| {
                        if nodes.iter().all(|n| n.kind == NodeKind::Document) {
                            ui.weak(&no_project_hint);
                        }
                        container_tree(ui, nodes, &mut parent);
                    });
                });
            }
        }
        egui::Grid::new("speichern_unter_felder")
            .num_columns(2)
            .show(ui, |ui| {
                ui.label(tr!("prompt-name"));
                theme::text_field(ui, egui::TextEdit::singleline(&mut name));
                ui.end_row();
                ui.label(tr!("prompt-comment"));
                theme::text_field(ui, egui::TextEdit::singleline(&mut comment));
                ui.end_row();
            });
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            let ok = matches!(tree, Some(Ok(_))) && !parent.is_empty() && !name.trim().is_empty();
            if ui
                .add_enabled(ok, egui::Button::new(tr!("common-save")))
                .on_disabled_hover_text(tr!("prompt-save-as-disabled"))
                .clicked()
            {
                done = Some(true);
            }
            if ui.button(tr!("common-cancel")).clicked() {
                done = Some(false);
            }
        });
    });
    match done {
        Some(true) => {
            ws.prompt = None;
            let Some(i) = ws.tab_index(tab) else { return };
            ws.activate(i);
            match ws.save_as(&parent, name.trim(), &comment) {
                Ok(_) => ws.finish_after(tab, then),
                Err(e) => ws.prompt = Some(Prompt::Notice(e)),
            }
        }
        Some(false) => ws.prompt = None,
        None => {
            ws.prompt = Some(Prompt::SaveAs {
                tab,
                then,
                parent,
                name,
                comment,
            })
        }
    }
}

fn take_over(ctx: &egui::Context, ws: &mut Workspace, path: NodePath, version: Option<u32>) {
    let mut done = None;
    window(ctx, "take_over", &tr!("prompt-locked-title"), |ui| {
        ui.label(tr!("prompt-locked-text"));
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            if ui.button(tr!("prompt-take-over")).clicked() {
                done = Some(true);
            }
            if ui.button(tr!("common-cancel")).clicked() {
                done = Some(false);
            }
        });
    });
    match done {
        Some(true) => {
            ws.prompt = None;
            let what = What::TakeOver(version);
            if !ws.open_version_ahead(&path, what) {
                crate::opening::open(ws, &path, what, Vec::new());
            }
        }
        Some(false) => ws.prompt = None,
        None => {}
    }
}

/// Übernimmt die Sperre von `path` und öffnet dazu Version `version`. Was `loaded` und `view`
/// enthalten, ist schon gerechnet ([`crate::opening`]).
pub(crate) fn taken_over(
    ws: &mut Workspace,
    path: &NodePath,
    version: Option<u32>,
    loaded: Option<Loaded>,
    view: Option<Loaded>,
) {
    match ws.open_document_with(path, LockMode::TakeOver, loaded) {
        Ok(r) => {
            ws.preview_opened(r.tab);
            let mut notes = r.notes;
            if let Some(n) = version
                && let Err(e) = ws.open_version_with(path, n, view)
            {
                notes.push(e.to_string());
            }
            // Ein Autosicherungs-Angebot hat Vorrang; die Hinweise stehen dann in der
            // Statuszeile des Tabs.
            if !notes.is_empty() {
                let text = notes.join("\n");
                if ws.prompt.is_none() {
                    ws.prompt = Some(Prompt::Notice(text));
                } else {
                    ws.active_tab_mut().state.message = Some(text);
                }
            }
        }
        Err(e) => ws.prompt = Some(Prompt::Notice(e.to_string())),
    }
}

fn autosave_offer(ctx: &egui::Context, ws: &mut Workspace, tab: u64) {
    let name = tab_name(ws, tab);
    let mut choice = None;
    window(ctx, "autosave_offer", &tr!("prompt-autosave-title"), |ui| {
        ui.strong(name.as_str());
        ui.label(tr!("prompt-autosave-text"));
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            if ui
                .button(tr!("prompt-restore"))
                .on_hover_text(tr!("prompt-restore-hint"))
                .clicked()
            {
                choice = Some(true);
            }
            if ui
                .button(tr!("common-discard"))
                .on_hover_text(tr!("prompt-discard-autosave-hint"))
                .clicked()
            {
                choice = Some(false);
            }
        });
    });
    match choice {
        Some(true) => ws.recover_autosave(tab),
        Some(false) => ws.discard_autosave(tab),
        None => {}
    }
}

fn notice(ctx: &egui::Context, ws: &mut Workspace, text: &str) {
    let mut ok = false;
    window(ctx, "notice", &tr!("prompt-notice-title"), |ui| {
        ui.label(text);
        ui.add_space(6.0);
        if ui.button(tr!("common-ok")).clicked() {
            ok = true;
        }
    });
    if ok {
        ws.prompt = None;
    }
}

/// Text der Rückfrage vor dem Entfernen eines Plug-ins.
pub fn remove_plugin_text(name: &str, dev_twin: bool) -> String {
    if dev_twin {
        tr!("plugin-remove-text-installed", plugin = name)
    } else {
        tr!("plugin-remove-text", plugin = name)
    }
}

/// „Plug-in X entfernen?“: „Entfernen“ entfernt es ([`crate::plugins::remove`]), „Abbrechen“
/// lässt es stehen.
fn remove_plugin(ctx: &egui::Context, ws: &mut Workspace, id: &str, name: &str, dev_twin: bool) {
    let mut choice = None;
    window(ctx, "remove_plugin", &tr!("plugin-remove-title"), |ui| {
        ui.label(remove_plugin_text(name, dev_twin));
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            if ui.button(tr!("plugin-settings-remove")).clicked() {
                choice = Some(true);
            }
            if ui.button(tr!("common-cancel")).clicked() {
                choice = Some(false);
            }
        });
    });
    if let Some(remove) = choice {
        ws.prompt = None;
        if remove {
            crate::plugins::remove(ws, id);
        }
    }
}

/// „Daten entfernen …“: „Entfernen“ nimmt die Daten des fehlenden Plug-ins aus dem Dokument
/// (ein Rückgängig-Schritt, [`crate::plugin_document::remove_data`]), „Abbrechen“ lässt sie.
fn remove_plugin_data(ctx: &egui::Context, ws: &mut Workspace, tab: u64, id: &str, size: u64) {
    let mut choice = None;
    window(
        ctx,
        "remove_plugin_data",
        &tr!("plugin-data-remove-title"),
        |ui| {
            ui.label(crate::plugin_document::remove_data_text(id, size));
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.button(tr!("plugin-settings-remove")).clicked() {
                    choice = Some(true);
                }
                if ui.button(tr!("common-cancel")).clicked() {
                    choice = Some(false);
                }
            });
        },
    );
    if let Some(remove) = choice {
        ws.prompt = None;
        if remove {
            crate::plugin_document::remove_data(ws, tab, id);
        }
    }
}
