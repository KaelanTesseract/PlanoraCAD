//! Das Merkmal, das ein Plug-in umsetzt: je Export der WIT-Datei eine Methode mit einer Vorgabe.

use crate::types::{
    CanvasEvent, ClipTarget, CommandContext, DialogEvent, DocumentEvent, Environment, HostInfo,
    JobId, JobOutcome, MenuItem, Registration, RequestId, RequestResult, TreeEvent, TreeNode,
};
use crate::{Result, with_text};

/// Ein Plug-in. Nur [`Plugin::init`] ist Pflicht; alles andere hat eine Vorgabe (nichts tun,
/// leere Liste, `None`; `section_upgrade` und `run_job` melden `unsupported`).
///
/// Die Hülle ([`crate::export!`]) legt den Typ einmal an (`Default`); `init` ruft sie zuerst.
/// Ein Job (`run_job`) läuft in einer eigenen, frischen Instanz ohne `init`.
pub trait Plugin: Default + Send + 'static {
    /// Das Programm startet das Plug-in: Befehle, Arbeitsbereiche und Einstellungen melden.
    fn init(&mut self, info: HostInfo) -> Result<Registration>;

    /// Ein Ereignis eines Dialogs des Plug-ins.
    fn handle_dialog(&mut self, _id: String, _event: DialogEvent) -> Result<()> {
        Ok(())
    }

    /// Das Ergebnis einer Anfrage (Recht, Adresse, Datei).
    fn on_result(&mut self, _id: RequestId, _result: RequestResult) {}

    /// Das Plug-in wird beendet.
    fn on_shutdown(&mut self) {}

    /// Das aktive Dokument wurde geöffnet, gewechselt, geschlossen, …
    fn on_document(&mut self, _e: DocumentEvent) {}

    /// Der Abschnitt im Dokument hat ein älteres Schema und soll auf das aktuelle gebracht werden.
    fn section_upgrade(&mut self, _old_schema: u32, _bytes: Vec<u8>) -> Result<Vec<u8>> {
        Err(with_text("unsupported", "section-upgrade"))
    }

    /// Die Knoten des Plug-ins im Baum.
    fn tree(&mut self) -> Vec<TreeNode> {
        Vec::new()
    }

    /// Ein Ereignis eines Baumknotens.
    fn on_tree(&mut self, _node: String, _e: TreeEvent) {}

    /// Das Modell hat sich geändert (Kennungen der betroffenen Körper).
    fn on_model(&mut self, _changed: Vec<u64>) {}

    /// Ein Ereignis der Zeichenfläche eines Arbeitsbereichs.
    fn on_canvas(&mut self, _workspace: String, _e: CanvasEvent) -> Result<()> {
        Ok(())
    }

    /// Die Knoten eines Arbeitsbereichs im Baum.
    fn workspace_tree(&mut self, _workspace: String) -> Vec<TreeNode> {
        Vec::new()
    }

    /// Ein Ereignis eines Baumknotens im Arbeitsbereich.
    fn on_workspace_tree(&mut self, _workspace: String, _node: String, _e: TreeEvent) {}

    /// Ein Befehl wurde aufgerufen.
    fn run_command_in(&mut self, _id: String, _ctx: CommandContext) -> Result<()> {
        Ok(())
    }

    /// Einträge für das Kontextmenü der Zeichenfläche.
    fn context_menu(
        &mut self,
        _workspace: String,
        _at: (f64, f64),
        _ids: Vec<u64>,
    ) -> Vec<MenuItem> {
        Vec::new()
    }

    /// Der Tooltip eines Elements der Zeichenfläche.
    fn tooltip(&mut self, _workspace: String, _id: u64) -> Option<String> {
        None
    }

    /// Eigene Einstellungen haben sich geändert (Kennungen der Felder).
    fn on_settings(&mut self, _changed: Vec<String>) {}

    /// Design, Einheit, Dezimalzeichen oder Sprache haben sich geändert.
    fn on_environment(&mut self, _e: Environment) {}

    /// Der Nutzer fügt Text aus der Zwischenablage ein.
    fn on_paste(&mut self, _target: ClipTarget, _text: String) -> Result<()> {
        Ok(())
    }

    /// Der Nutzer kopiert.
    fn on_copy(&mut self, _target: ClipTarget) -> Result<()> {
        Ok(())
    }

    /// Der Nutzer schneidet aus.
    fn on_cut(&mut self, _target: ClipTarget) -> Result<()> {
        Ok(())
    }

    /// Eine Hintergrund-Aufgabe läuft (in einer eigenen Instanz).
    fn run_job(&mut self, kind: String, _input: Vec<u8>) -> Result<Vec<u8>> {
        Err(format!("unsupported: run-job {kind}"))
    }

    /// Das Ergebnis einer Hintergrund-Aufgabe.
    fn on_job(&mut self, _id: JobId, _outcome: JobOutcome) {}

    /// Ein Körper des Plug-ins wird bearbeitet.
    fn on_edit_body(&mut self, _body: u64, _params: Vec<u8>) -> Result<()> {
        Ok(())
    }
}
