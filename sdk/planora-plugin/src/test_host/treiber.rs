//! Treiber des Tests für Dialoge, Baum und die übrigen Ereignisse des Programms (Umgebung,
//! Zwischenablage, Kontextmenü, Tooltip, Beenden), wie der Nutzer sie auslöst.

use super::{LESEN, MAX_COMMAND_STRING, NUTZER, SCHREIBEN, TestHost, grenze_usize, texte};
use crate::Result;
use crate::types::{
    ClipTarget, Dialog, DialogEvent, Environment, FieldKind, FieldValue, LengthUnit, Level,
    MenuItem, MenuKind, PickKind, Picked, Right, Theme, TreeEvent, TreeNode,
};

impl TestHost {
    /// Ein Ereignis des offenen Dialogs `dialog`, wie es das Programm schickt: `changed`
    /// übernimmt den Wert, `ok` und `cancel` schließen den Dialog vorher.
    pub fn dialog_event(&mut self, dialog: &str, ev: DialogEvent) -> Result<()> {
        self.gestartet_pruefen();
        let Some(i) = self.z().dialoge.iter().position(|d| d.id == dialog) else {
            return Err(texte::t("dialog-fehlt", &[("id", dialog)]));
        };
        match &ev {
            DialogEvent::Changed((feld, wert)) => {
                self.feld_pruefen(i, feld, wert)?;
                self.z_mut().dialog_werte[i]
                    .werte
                    .insert(feld.clone(), wert.clone());
            }
            DialogEvent::Ok(_) | DialogEvent::Cancel => {
                let z = self.z_mut();
                z.dialoge.remove(i);
                z.dialog_werte.remove(i);
            }
        }
        let dialog = dialog.to_string();
        let r = self.aufruf(NUTZER, |p| p.handle_dialog(dialog, ev));
        self.zustellen();
        r
    }

    /// Passt `wert` zum Feld `feld` des Dialogs `i`?
    fn feld_pruefen(&self, i: usize, feld: &str, wert: &FieldValue) -> Result<()> {
        let d = &self.z().dialoge[i];
        let Some(f) = d.fields.iter().find(|f| f.id == feld) else {
            return Err(texte::t(
                "feld-fehlt",
                &[("dialog", &d.id), ("field", feld)],
            ));
        };
        let passt = match (&f.kind, wert) {
            (FieldKind::Text(_), FieldValue::Text(_))
            | (FieldKind::Number(_), FieldValue::Number(_))
            | (FieldKind::Toggle(_), FieldValue::Toggle(_))
            | (FieldKind::Choice(_) | FieldKind::Buttons(_), FieldValue::Choice(_))
            | (FieldKind::Table(_), FieldValue::Table(_)) => true,
            (FieldKind::Pick(k), FieldValue::Picked(p)) => matches!(
                (k, p),
                (PickKind::Sketch, Picked::Sketch(_))
                    | (PickKind::Profile, Picked::Profile(_))
                    | (PickKind::Body, Picked::Body(_))
                    | (_, Picked::None)
            ),
            _ => false,
        };
        if !passt {
            return Err(texte::t("feld-art", &[("field", feld)]));
        }
        Ok(())
    }

    /// Der Nutzer setzt das Feld `field` des Dialogs `dialog` (`changed`).
    pub fn set_field(&mut self, dialog: &str, field: &str, value: FieldValue) -> Result<()> {
        if matches!(value, FieldValue::Picked(_)) {
            return self.pick_value(dialog, field, value);
        }
        self.dialog_event(dialog, DialogEvent::Changed((field.to_string(), value)))
    }

    /// Der Nutzer wählt im Modell für das Wahlfeld `field` (braucht `model-read` wie im
    /// Programm).
    pub fn pick(&mut self, dialog: &str, field: &str, picked: Picked) -> Result<()> {
        self.pick_value(dialog, field, FieldValue::Picked(picked))
    }

    /// Der Nutzer wählt den Körper `body` für das Wahlfeld `field` (Körper wählen).
    /// Der Körper muss im offenen Dokument stehen.
    pub fn pick_body(&mut self, dialog: &str, field: &str, body: u64) -> Result<()> {
        let da = self
            .z()
            .dokument
            .as_ref()
            .is_some_and(|d| d.modell.koerper(body).is_some());
        if !da {
            return Err(texte::t("koerper-fehlt", &[("id", &body.to_string())]));
        }
        self.pick(dialog, field, Picked::Body(body))
    }

    fn pick_value(&mut self, dialog: &str, field: &str, value: FieldValue) -> Result<()> {
        if self.z().recht(Right::ModelRead) != Some(true) {
            return Err(texte::t("wahl-recht", &[]));
        }
        self.dialog_event(dialog, DialogEvent::Changed((field.to_string(), value)))
    }

    /// Der Nutzer drückt „OK“: `ok` mit den Werten aller Felder.
    pub fn press_ok(&mut self, dialog: &str) -> Result<()> {
        let Some(i) = self.z().dialoge.iter().position(|d| d.id == dialog) else {
            return Err(texte::t("dialog-fehlt", &[("id", dialog)]));
        };
        let z = self.z();
        let werte = z.dialoge[i]
            .fields
            .iter()
            .filter_map(|f| {
                z.dialog_werte[i]
                    .werte
                    .get(&f.id)
                    .map(|v| (f.id.clone(), v.clone()))
            })
            .collect();
        self.dialog_event(dialog, DialogEvent::Ok(werte))
    }

    /// Der Nutzer drückt „Abbrechen“ (oder schließt den Dialog).
    pub fn press_cancel(&mut self, dialog: &str) -> Result<()> {
        self.dialog_event(dialog, DialogEvent::Cancel)
    }

    /// Die offenen Dialoge in der Reihenfolge des Öffnens.
    pub fn dialogs(&self) -> &[Dialog] {
        &self.z().dialoge
    }

    /// Der aktuelle Wert eines Felds eines offenen Dialogs.
    pub fn field(&self, dialog: &str, field: &str) -> Option<&FieldValue> {
        let z = self.z();
        let i = z.dialoge.iter().position(|d| d.id == dialog)?;
        z.dialog_werte[i].werte.get(field)
    }

    /// Der Baum des Plug-ins (`tree`), geprüft auf die Grenzen; über den Grenzen ein Eintrag im
    /// Protokoll und ein leerer Baum.
    pub fn tree(&mut self) -> Vec<TreeNode> {
        self.gestartet_pruefen();
        let nodes = self.aufruf(LESEN, |p| p.tree());
        self.zustellen();
        let nodes = self.baum_pruefen(nodes);
        self.baum = nodes.clone();
        nodes
    }

    /// Der Baum eines Arbeitsbereichs (`workspace-tree`).
    pub fn workspace_tree(&mut self, workspace: &str) -> Result<Vec<TreeNode>> {
        self.arbeitsbereich_pruefen(workspace)?;
        let w = workspace.to_string();
        let nodes = self.aufruf(LESEN, |p| p.workspace_tree(w));
        self.zustellen();
        Ok(self.baum_pruefen(nodes))
    }

    pub(crate) fn arbeitsbereich_pruefen(&self, workspace: &str) -> Result<()> {
        self.gestartet_pruefen();
        let bekannt = self
            .registrierung
            .as_ref()
            .is_some_and(|r| r.workspaces.iter().any(|w| w.id == workspace));
        if !bekannt {
            return Err(texte::t("arbeitsbereich-fehlt", &[("id", workspace)]));
        }
        Ok(())
    }

    fn baum_pruefen(&mut self, nodes: Vec<TreeNode>) -> Vec<TreeNode> {
        let max_knoten = grenze_usize("max-tree-nodes");
        let max_befehle = grenze_usize("max-tree-commands");
        let max_text = grenze_usize("max-tree-string");
        let zu_viel = nodes.len() > max_knoten
            || nodes.iter().any(|n| {
                n.commands.len() > max_befehle
                    || n.id.len() > max_text
                    || n.label.len() > max_text
                    || n.commands.iter().any(|c| c.len() > max_text)
            });
        if zu_viel {
            let text = texte::t("baum-grenze", &[]);
            self.z_mut().protokoll.push((Level::Warning, text));
            return Vec::new();
        }
        nodes
    }

    /// Ein Ereignis eines Baumknotens, wie der Nutzer es auslöst (der Knoten muss im Baum stehen,
    /// ein Befehl am Knoten). Auswählen liest nur, Sichtbarkeit und Befehle dürfen schreiben.
    pub fn tree_event(&mut self, node: &str, e: TreeEvent) -> Result<()> {
        let nodes = self.tree();
        knoten_pruefen(&nodes, node, &e)?;
        let art = if matches!(e, TreeEvent::Select) {
            LESEN
        } else {
            SCHREIBEN
        };
        let node = node.to_string();
        self.aufruf(art, |p| p.on_tree(node, e));
        self.zustellen();
        Ok(())
    }

    /// Ein Ereignis eines Knotens im Baum des Arbeitsbereichs `workspace`.
    pub fn workspace_tree_event(
        &mut self,
        workspace: &str,
        node: &str,
        e: TreeEvent,
    ) -> Result<()> {
        let nodes = self.workspace_tree(workspace)?;
        knoten_pruefen(&nodes, node, &e)?;
        let art = if matches!(e, TreeEvent::Select) {
            LESEN
        } else {
            SCHREIBEN
        };
        let (w, node) = (workspace.to_string(), node.to_string());
        self.aufruf(art, |p| p.on_workspace_tree(w, node, e));
        self.zustellen();
        Ok(())
    }
    /// Design, Einheit, Dezimalzeichen oder Sprache des Programms ändern sich: `on-environment`
    /// (lesend), nur wenn sich etwas ändert. Die Sprache gilt danach für `i18n.text`.
    pub fn environment(&mut self, e: Environment) {
        let z = self.z_mut();
        let gleich = matches!(
            (z.thema, e.theme),
            (Theme::Light, Theme::Light) | (Theme::Dark, Theme::Dark)
        ) && matches!(
            (z.einheit, e.unit),
            (LengthUnit::Mm, LengthUnit::Mm) | (LengthUnit::Inch, LengthUnit::Inch)
        ) && z.dezimal() == e.decimal
            && z.sprache == e.language;
        if gleich {
            return;
        }
        z.thema = e.theme;
        z.einheit = e.unit;
        z.dezimalzeichen = Some(e.decimal.clone());
        z.sprache = e.language.clone();
        if self.gestartet {
            self.aufruf(LESEN, |p| p.on_environment(e));
            self.zustellen();
        }
    }

    /// Der Nutzer fügt `text` aus der Zwischenablage in `target` ein (`on-paste`, ein Aufruf des
    /// Nutzers). Über `max-clipboard` schickt das Programm nichts (hier ein Fehler des Tests).
    pub fn paste(&mut self, target: ClipTarget, text: &str) -> Result<()> {
        self.gestartet_pruefen();
        let max = grenze_usize("max-clipboard");
        if text.len() > max {
            return Err(texte::t("einfuegen-gross", &[("max", &max.to_string())]));
        }
        let text = text.to_string();
        let r = self.aufruf(NUTZER, |p| p.on_paste(target, text));
        self.zustellen();
        r
    }

    /// Der Nutzer kopiert aus `target` (`on-copy`, ein Aufruf des Nutzers).
    pub fn copy(&mut self, target: ClipTarget) -> Result<()> {
        self.gestartet_pruefen();
        let r = self.aufruf(NUTZER, |p| p.on_copy(target));
        self.zustellen();
        r
    }

    /// Der Nutzer schneidet aus `target` aus (`on-cut`, ein Aufruf des Nutzers).
    pub fn cut(&mut self, target: ClipTarget) -> Result<()> {
        self.gestartet_pruefen();
        let r = self.aufruf(NUTZER, |p| p.on_cut(target));
        self.zustellen();
        r
    }

    /// Das Kontextmenü der Zeichenfläche an `at` für die Treffer `ids` (`context-menu`, lesend),
    /// geprüft wie im Programm: höchstens `max-menu-items` Einträge, Tiefe unter
    /// `max-menu-depth`, nur angemeldete Befehle, ohne leere Untermenüs und überzählige
    /// Trennlinien. Wurde gekürzt, steht einmal je Start ein Hinweis im Protokoll.
    pub fn context_menu(
        &mut self,
        workspace: &str,
        at: (f64, f64),
        ids: &[u64],
    ) -> Result<Vec<MenuItem>> {
        self.arbeitsbereich_pruefen(workspace)?;
        let (w, ids) = (workspace.to_string(), ids.to_vec());
        let items = self.aufruf(LESEN, |p| p.context_menu(w, at, ids));
        self.zustellen();
        let befehle: Vec<String> = self
            .registrierung
            .as_ref()
            .map(|r| r.commands.iter().map(|c| c.id.clone()).collect())
            .unwrap_or_default();
        let (items, gekuerzt) = menue_pruefen(items, &|c| befehle.iter().any(|b| b == c));
        if gekuerzt && !self.menue_gemeldet {
            self.menue_gemeldet = true;
            let (max, tiefe) = (
                grenze_usize("max-menu-items").to_string(),
                grenze_usize("max-menu-depth").to_string(),
            );
            let text = texte::t("menue-gekuerzt", &[("max", &max), ("depth", &tiefe)]);
            self.z_mut().protokoll.push((Level::Warning, text));
        }
        Ok(items)
    }

    /// Der Tooltip des Elements `id` der Zeichenfläche (`tooltip`, lesend): leer ist keiner,
    /// länger als `max-tooltip` Bytes wird mit „…“ gekürzt.
    pub fn tooltip(&mut self, workspace: &str, id: u64) -> Result<Option<String>> {
        self.arbeitsbereich_pruefen(workspace)?;
        let w = workspace.to_string();
        let text = self.aufruf(LESEN, |p| p.tooltip(w, id));
        self.zustellen();
        Ok(text
            .filter(|t| !t.is_empty())
            .map(|t| kuerzen(&t, grenze_usize("max-tooltip"))))
    }

    /// Das Programm beendet das Plug-in (`shutdown`): Ein offener langer Schritt und wartende
    /// Jobs verfallen. Danach ist das Plug-in nicht mehr gestartet; [`TestHost::plugin`] zeigt
    /// weiter seinen Zustand.
    pub fn shutdown(&mut self) {
        self.gestartet_pruefen();
        let z = self.z_mut();
        z.transaktion = None;
        z.jobs.clear();
        self.aufruf(LESEN, |p| p.shutdown());
        self.gestartet = false;
        self.z_mut().arbeitsbereiche.clear();
    }
}

/// Kürzt `text` auf höchstens `max` Bytes mit „…“ am Ende (wie das Programm).
fn kuerzen(text: &str, max: usize) -> String {
    if text.len() <= max {
        return text.to_string();
    }
    let punkte = '\u{2026}';
    let mut ende = max.saturating_sub(punkte.len_utf8());
    while !text.is_char_boundary(ende) {
        ende -= 1;
    }
    let mut out = text[..ende].to_string();
    out.push(punkte);
    out
}

/// Prüft ein Kontextmenü wie das Programm; das Ergebnis und ob etwas entfallen ist.
fn menue_pruefen(items: Vec<MenuItem>, bekannt: &dyn Fn(&str) -> bool) -> (Vec<MenuItem>, bool) {
    let gesamt = items.len();
    let tiefe = u8::try_from(grenze_usize("max-menu-depth")).unwrap_or(u8::MAX);
    let mut out: Vec<MenuItem> = Vec::new();
    for item in items.into_iter().take(grenze_usize("max-menu-items")) {
        if item.level >= tiefe {
            continue;
        }
        match &item.kind {
            MenuKind::Command(c) if !bekannt(c) => continue,
            MenuKind::Submenu(k) if k.len() > MAX_COMMAND_STRING => continue,
            _ => {}
        }
        // Die Ebene darf nur unter einem Untermenü um eins steigen.
        let ok = match out.last() {
            None => item.level == 0,
            Some(vor) if matches!(vor.kind, MenuKind::Submenu(_)) => {
                item.level <= vor.level.saturating_add(1)
            }
            Some(vor) => item.level <= vor.level,
        };
        if ok {
            out.push(item);
        }
    }
    // Leere Untermenüs und überzählige Trennlinien, bis nichts mehr wegfällt (das Entfernen
    // einer Trennlinie kann ein Untermenü leeren und umgekehrt).
    loop {
        let vorher = out.len();
        let mut next: Vec<MenuItem> = Vec::with_capacity(out.len());
        for (i, item) in out.iter().enumerate() {
            let danach = out.get(i + 1).map(|n| n.level);
            let behalten = match &item.kind {
                MenuKind::Command(_) => true,
                MenuKind::Submenu(_) => danach.is_some_and(|l| l > item.level),
                MenuKind::Separator => {
                    let erste = next.last().is_none_or(|p| p.level < item.level);
                    let doppelt = next.last().is_some_and(|p| {
                        p.level == item.level && matches!(p.kind, MenuKind::Separator)
                    });
                    let letzte = danach.is_none_or(|l| l < item.level);
                    !(erste || doppelt || letzte)
                }
            };
            if behalten {
                next.push(item.clone());
            }
        }
        out = next;
        if out.len() == vorher {
            break;
        }
    }
    let gekuerzt = out.len() < gesamt;
    (out, gekuerzt)
}

/// Steht der Knoten im Baum und hat er den Befehl des Ereignisses?
fn knoten_pruefen(nodes: &[TreeNode], node: &str, e: &TreeEvent) -> Result<()> {
    let Some(n) = nodes.iter().find(|n| n.id == node) else {
        return Err(texte::t("knoten-fehlt", &[("id", node)]));
    };
    if let TreeEvent::Command(c) = e
        && !n.commands.iter().any(|x| x == c)
    {
        return Err(texte::t("knoten-befehl", &[("id", node), ("command", c)]));
    }
    Ok(())
}
