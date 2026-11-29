//! Die Hülle: macht aus einem [`Plugin`] den Guest der Komponente.
//!
//! [`crate::export!`] legt je Typ eine `static INSTANZ: Mutex<Option<T>>` an ([`Instanz`]);
//! [`Huelle`] reicht jeden Export von `wit-bindgen` an diese Instanz weiter. `init` legt die
//! Instanz neu an, jeder andere Export legt sie bei Bedarf an (ein Job läuft in einer frischen
//! Instanz ohne `init`).

use crate::Plugin;
use crate::raw;
use crate::types::{
    CanvasEvent, ClipTarget, CommandContext, DialogEvent, DocumentEvent, Environment, HostInfo,
    JobId, JobOutcome, MenuItem, Registration, RequestId, RequestResult, TreeEvent, TreeNode,
};
use std::marker::PhantomData;
use std::sync::{Mutex, MutexGuard};

/// Die Instanz eines Plug-ins; [`crate::export!`] setzt das Merkmal für den Typ des Plug-ins um.
pub trait Instanz: Plugin {
    /// Die eine Instanz des Typs.
    fn instanz() -> &'static Mutex<Option<Self>>;
}

/// Der Guest der Komponente für das Plug-in `T`.
pub struct Huelle<T>(PhantomData<fn() -> T>);

/// Sperrt die Instanz; nach einer Panik in einem früheren Aufruf geht es weiter.
fn sperren<T: Instanz>() -> MutexGuard<'static, Option<T>> {
    T::instanz().lock().unwrap_or_else(|e| e.into_inner())
}

/// Ruft `f` mit der Instanz (bei Bedarf neu angelegt).
fn mit<T: Instanz, R>(f: impl FnOnce(&mut T) -> R) -> R {
    let mut g = sperren::<T>();
    f(g.get_or_insert_with(T::default))
}

impl<T: Instanz> raw::Guest for Huelle<T> {
    fn init(info: HostInfo) -> Result<Registration, String> {
        let mut g = sperren::<T>();
        g.insert(T::default()).init(info)
    }

    fn handle_dialog(id: String, event: DialogEvent) -> Result<(), String> {
        mit::<T, _>(|p| p.handle_dialog(id, event))
    }

    fn on_result(id: RequestId, result: RequestResult) {
        mit::<T, _>(|p| p.on_result(id, result))
    }

    fn shutdown() {
        mit::<T, _>(|p| p.shutdown())
    }

    fn on_document(e: DocumentEvent) {
        mit::<T, _>(|p| p.on_document(e))
    }

    fn section_upgrade(old_schema: u32, bytes: Vec<u8>) -> Result<Vec<u8>, String> {
        mit::<T, _>(|p| p.section_upgrade(old_schema, bytes))
    }

    fn tree() -> Vec<TreeNode> {
        mit::<T, _>(|p| p.tree())
    }

    fn on_tree(node: String, e: TreeEvent) {
        mit::<T, _>(|p| p.on_tree(node, e))
    }

    fn on_model(changed: Vec<u64>) {
        mit::<T, _>(|p| p.on_model(changed))
    }

    fn on_canvas(workspace: String, e: CanvasEvent) -> Result<(), String> {
        mit::<T, _>(|p| p.on_canvas(workspace, e))
    }

    fn workspace_tree(workspace: String) -> Vec<TreeNode> {
        mit::<T, _>(|p| p.workspace_tree(workspace))
    }

    fn on_workspace_tree(workspace: String, node: String, e: TreeEvent) {
        mit::<T, _>(|p| p.on_workspace_tree(workspace, node, e))
    }

    fn run_command_in(id: String, ctx: CommandContext) -> Result<(), String> {
        mit::<T, _>(|p| p.run_command_in(id, ctx))
    }

    fn context_menu(workspace: String, at: (f64, f64), ids: Vec<u64>) -> Vec<MenuItem> {
        mit::<T, _>(|p| p.context_menu(workspace, at, ids))
    }

    fn tooltip(workspace: String, id: u64) -> Option<String> {
        mit::<T, _>(|p| p.tooltip(workspace, id))
    }

    fn on_settings(changed: Vec<String>) {
        mit::<T, _>(|p| p.on_settings(changed))
    }

    fn on_environment(e: Environment) {
        mit::<T, _>(|p| p.on_environment(e))
    }

    fn on_paste(target: ClipTarget, text: String) -> Result<(), String> {
        mit::<T, _>(|p| p.on_paste(target, text))
    }

    fn on_copy(target: ClipTarget) -> Result<(), String> {
        mit::<T, _>(|p| p.on_copy(target))
    }

    fn on_cut(target: ClipTarget) -> Result<(), String> {
        mit::<T, _>(|p| p.on_cut(target))
    }

    fn run_job(kind: String, input: Vec<u8>) -> Result<Vec<u8>, String> {
        mit::<T, _>(|p| p.run_job(kind, input))
    }

    fn on_job(id: JobId, outcome: JobOutcome) {
        mit::<T, _>(|p| p.on_job(id, outcome))
    }

    fn on_edit_body(body: u64, params: Vec<u8>) -> Result<(), String> {
        mit::<T, _>(|p| p.on_edit_body(body, params))
    }
}
