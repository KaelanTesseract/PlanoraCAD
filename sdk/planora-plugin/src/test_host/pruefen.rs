//! Prüfungen wie im Programm: Dialoge, Datei-Dialog und die Anmeldung aus `init`.
//!
//! Dieselben Regeln in derselben Reihenfolge wie der Host des Programms; die Grenzen kommen aus
//! [`crate::limits::LIMITS`], die Texte (ohne feste Kennung) aus der eigenen Tabelle.

use super::texte::t;
use super::{grenze_usize, max_befehlstext};
use crate::Result;
use crate::draw;
use crate::types::{Dialog, FieldKind, FileFilter, Registration};
use std::collections::BTreeSet;

/// Alle Zeichenketten in der Art eines Felds (Werte, Formeln, Einträge, Zellen, Gruppen).
fn feld_texte(kind: &FieldKind) -> Vec<&str> {
    match kind {
        FieldKind::Text(t) => vec![t.as_str()],
        FieldKind::Number(n) => vec![n.formula.as_str()],
        FieldKind::Choice((options, selected)) | FieldKind::Buttons((options, selected)) => options
            .iter()
            .flat_map(|o| [o.id.as_str(), o.label_key.as_str()])
            .chain([selected.as_str()])
            .collect(),
        FieldKind::Table((columns, rows, selected)) => columns
            .iter()
            .flat_map(|c| [c.id.as_str(), c.label_key.as_str()])
            .chain(rows.iter().flat_map(|r| {
                std::iter::once(r.id.as_str()).chain(r.cells.iter().map(String::as_str))
            }))
            .chain(selected.as_deref())
            .collect(),
        FieldKind::Group((title_key, _, members)) => std::iter::once(title_key.as_str())
            .chain(members.iter().map(String::as_str))
            .collect(),
        FieldKind::Label
        | FieldKind::Toggle(_)
        | FieldKind::Separator
        | FieldKind::Pick(_)
        | FieldKind::Preview(_) => Vec::new(),
    }
}

/// Tabellen (`max-table-rows`, `max-table-columns`, keine Zeile mit mehr Zellen als Spalten),
/// Auswahlen (`max-options`), Vorschauen (Höhe `1..=max-preview-height`, gültige Zeichenbefehle)
/// und Gruppen (nur vorhandene Felder, die keine Gruppen sind, jedes in höchstens einer Gruppe).
fn dialog_teile(d: &Dialog) -> Result<()> {
    let ids: BTreeSet<&str> = d.fields.iter().map(|f| f.id.as_str()).collect();
    let gruppen: BTreeSet<&str> = d
        .fields
        .iter()
        .filter(|f| matches!(f.kind, FieldKind::Group(_)))
        .map(|f| f.id.as_str())
        .collect();
    let mut eingeteilt = BTreeSet::new();
    for f in &d.fields {
        match &f.kind {
            FieldKind::Table((columns, rows, _)) => {
                let (max_zeilen, max_spalten) = (
                    grenze_usize("max-table-rows"),
                    grenze_usize("max-table-columns"),
                );
                if columns.len() > max_spalten
                    || rows.len() > max_zeilen
                    || rows.iter().any(|r| r.cells.len() > columns.len())
                {
                    let (z, s) = (max_zeilen.to_string(), max_spalten.to_string());
                    return Err(t("tabelle-gross", &[("rows", &z), ("columns", &s)]));
                }
            }
            FieldKind::Choice((options, _)) | FieldKind::Buttons((options, _)) => {
                let max = grenze_usize("max-options");
                if options.len() > max {
                    return Err(t("auswahl-viele", &[("max", &max.to_string())]));
                }
            }
            FieldKind::Preview((height, bytes)) => {
                let max = grenze_usize("max-preview-height");
                let ok = usize::try_from(*height).is_ok_and(|h| (1..=max).contains(&h))
                    && draw::read_elements(bytes, grenze_usize("max-preview-elements")).is_ok();
                if !ok {
                    let max = max.to_string();
                    return Err(t("vorschau-falsch", &[("id", &f.id), ("max", &max)]));
                }
            }
            FieldKind::Group((_, _, members)) => {
                for m in members {
                    let ok = ids.contains(m.as_str())
                        && !gruppen.contains(m.as_str())
                        && eingeteilt.insert(m.as_str());
                    if !ok {
                        return Err(t("gruppe-falsch", &[("id", m)]));
                    }
                }
            }
            _ => {}
        }
    }
    Ok(())
}

/// Ein Dialog wie im Programm: höchstens `max-fields` Felder, jede Zeichenkette höchstens
/// `max-dialog-string` Bytes, Feldkennungen nicht leer und nicht doppelt, dann
/// [`dialog_teile`]. Die Gesamtgröße (`max-dialog-bytes`) prüft der Aufrufer vorher.
pub(crate) fn dialog(d: &Dialog) -> Result<()> {
    let max = grenze_usize("max-fields");
    if d.fields.len() > max {
        return Err(t("felder-viele", &[("max", &max.to_string())]));
    }
    let max = grenze_usize("max-dialog-string");
    let zu_lang = [d.id.as_str(), d.title_key.as_str()]
        .into_iter()
        .chain(d.fields.iter().flat_map(|f| {
            [f.id.as_str(), f.label_key.as_str()]
                .into_iter()
                .chain(feld_texte(&f.kind))
        }))
        .any(|s| s.len() > max);
    if zu_lang {
        return Err(t("dialogtext-lang", &[("max", &max.to_string())]));
    }
    let mut ids = BTreeSet::new();
    for f in &d.fields {
        if f.id.is_empty() {
            return Err(t("feld-ohne-kennung", &[]));
        }
        if !ids.insert(f.id.as_str()) {
            return Err(t("feld-doppelt", &[("id", &f.id)]));
        }
    }
    dialog_teile(d)
}

/// Die Filter des Datei-Dialogs: höchstens `max-file-filters` Filter und Endungen je Filter,
/// Texte höchstens `max-command-string` Bytes, der Vorschlag höchstens `max-dialog-string`.
pub(crate) fn datei_dialog(filters: &[FileFilter], suggested: &str) -> Result<()> {
    let max = grenze_usize("max-file-filters");
    let viele = filters.len() > max || filters.iter().any(|f| f.extensions.len() > max);
    let text = max_befehlstext();
    let lang = suggested.len() > grenze_usize("max-dialog-string")
        || filters
            .iter()
            .any(|f| f.label_key.len() > text || f.extensions.iter().any(|e| e.len() > text));
    if viele || lang {
        return Err(t("datei-dialog-falsch", &[("max", &max.to_string())]));
    }
    Ok(())
}

/// Ist `id` eine gültige Kennung eines Arbeitsbereichs: nicht leer, nur `[a-z0-9-]`?
fn arbeitsbereich_gueltig(id: &str) -> bool {
    !id.is_empty()
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// Der Fehler „Arbeitsbereich ungültig“ für `id` mit dem Grund `grund`.
fn arbeitsbereich_falsch(id: &str, grund: String) -> String {
    t("arbeitsbereich-falsch", &[("id", id), ("reason", &grund)])
}

/// Der Einstellungsdialog der Anmeldung (zusätzlich zu [`dialog`]): höchstens `max-settings`
/// Felder, Kennungen höchstens `max-command-string` Bytes, keine Vorschau und kein „Im Modell
/// wählen“.
fn einstellungsdialog(d: &Dialog) -> Result<()> {
    let (max, len) = (grenze_usize("max-settings"), max_befehlstext());
    let falsch = d.fields.len() > max
        || d.fields.iter().any(|f| {
            f.id.len() > len || matches!(f.kind, FieldKind::Pick(_) | FieldKind::Preview(_))
        });
    if falsch {
        let (max, len) = (max.to_string(), len.to_string());
        return Err(t(
            "einstellungsdialog-falsch",
            &[("max", &max), ("len", &len)],
        ));
    }
    Ok(())
}

/// Die Anmeldung aus `init` wie im Programm: höchstens `max-commands` Befehle und
/// `max-workspaces` Arbeitsbereiche, je Befehl höchstens `max-places` Plätze (`hidden` allein),
/// jede Zeichenkette höchstens `max-command-string` Bytes; Arbeitsbereiche mit gültiger,
/// eindeutiger Kennung, höchstens `max-toolbar-groups` Gruppen mit je höchstens
/// `max-group-buttons` Knöpfen, jeder Knopf ein angemeldeter Befehl dieses Arbeitsbereichs;
/// `command.workspace` nennt einen angemeldeten Arbeitsbereich; der Einstellungsdialog.
pub(crate) fn anmeldung(r: &Registration) -> Result<()> {
    let max = grenze_usize("max-commands");
    if r.commands.len() > max {
        return Err(t("befehle-viele", &[("max", &max.to_string())]));
    }
    let max = grenze_usize("max-workspaces");
    if r.workspaces.len() > max {
        return Err(t("arbeitsbereiche-viele", &[("max", &max.to_string())]));
    }
    let text = max_befehlstext();
    let zu_lang = |s: &String| s.len() > text;
    let max = grenze_usize("max-places");
    if r.commands
        .iter()
        .any(|c| c.places.len() > max || c.places.iter().any(zu_lang))
    {
        return Err(t("plaetze-viele", &[("max", &max.to_string())]));
    }
    // `hidden` steht für sich allein: sonst widerspräche er den anderen Plätzen.
    if r.commands
        .iter()
        .any(|c| c.places.iter().any(|p| p == "hidden") && c.places.iter().any(|p| p != "hidden"))
    {
        return Err(t("hidden-gemischt", &[]));
    }
    let befehle_lang = r.commands.iter().any(|c| {
        [
            Some(&c.id),
            Some(&c.label_key),
            c.icon.as_ref(),
            c.shortcut.as_ref(),
            c.workspace.as_ref(),
        ]
        .into_iter()
        .flatten()
        .any(zu_lang)
    });
    let bereiche_lang = r.workspaces.iter().any(|w| {
        [Some(&w.id), Some(&w.label_key), w.icon.as_ref()]
            .into_iter()
            .flatten()
            .any(zu_lang)
            || w.toolbar.iter().any(|g| {
                zu_lang(&g.id)
                    || zu_lang(&g.label_key)
                    || g.buttons.iter().chain(&g.more).any(zu_lang)
            })
    });
    if befehle_lang || bereiche_lang {
        return Err(t("befehlstext-lang", &[("max", &text.to_string())]));
    }
    let (max_gruppen, max_knoepfe) = (
        grenze_usize("max-toolbar-groups"),
        grenze_usize("max-group-buttons"),
    );
    let mut gesehen = BTreeSet::new();
    for w in &r.workspaces {
        if !arbeitsbereich_gueltig(&w.id) {
            return Err(arbeitsbereich_falsch(
                &w.id,
                t("arbeitsbereich-kennung", &[]),
            ));
        }
        if !gesehen.insert(w.id.as_str()) {
            return Err(arbeitsbereich_falsch(
                &w.id,
                t("arbeitsbereich-doppelt", &[]),
            ));
        }
        if w.toolbar.len() > max_gruppen {
            let max = max_gruppen.to_string();
            let grund = t("arbeitsbereich-gruppen", &[("max", &max)]);
            return Err(arbeitsbereich_falsch(&w.id, grund));
        }
        for g in &w.toolbar {
            if g.buttons.len() + g.more.len() > max_knoepfe {
                let max = max_knoepfe.to_string();
                let grund = t("arbeitsbereich-knoepfe", &[("max", &max)]);
                return Err(arbeitsbereich_falsch(&w.id, grund));
            }
            for b in g.buttons.iter().chain(&g.more) {
                match r.commands.iter().find(|c| &c.id == b) {
                    None => {
                        let grund = t("knopf-unbekannt", &[("command", b)]);
                        return Err(arbeitsbereich_falsch(&w.id, grund));
                    }
                    Some(c) if c.workspace.as_deref().is_some_and(|x| x != w.id) => {
                        let grund = t("knopf-fremd", &[("command", b)]);
                        return Err(arbeitsbereich_falsch(&w.id, grund));
                    }
                    Some(_) => {}
                }
            }
        }
    }
    for c in &r.commands {
        if let Some(w) = &c.workspace
            && !gesehen.contains(w.as_str())
        {
            let grund = t("befehl-bereich-unbekannt", &[("command", &c.id)]);
            return Err(arbeitsbereich_falsch(w, grund));
        }
    }
    if let Some(d) = &r.settings {
        dialog(d).and_then(|()| einstellungsdialog(d))?;
    }
    Ok(())
}
