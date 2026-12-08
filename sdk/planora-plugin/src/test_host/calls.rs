//! Die Importe des Vertrags als Merkmal: je WIT-Import eine Methode `<schnittstelle>_<funktion>`
//! mit denselben Typen wie die Bindungen (und wie die Module in [`crate::imports`]).
//!
//! Auf dem Host-Ziel leiten die Module jeden Aufruf über `imports::nativ` an das Merkmal weiter;
//! der Test-Host setzt es um. Das Merkmal steht auch ohne Feature `test-host` im Quelltext, damit
//! die Module auf jedem Ziel gleich gebaut werden.

use crate::Result;
use crate::types::{
    Area, BodyInfo, BodyProps, BodyRecipe, CompoundRecipe, Dialog, DocState, FileFilter, FileMode,
    JobId, LayerInfo, Level, Profile, RequestId, Right, Section, SketchInfo, Status, Watch,
};

/// Ein Host für die Importe des Plug-ins.
#[allow(clippy::too_many_arguments)]
pub(crate) trait Calls {
    // log
    fn log_write(&mut self, level: Level, text: &str);

    // i18n
    fn i18n_text(&mut self, key: &str, args: &[(String, String)]) -> String;

    // ui
    fn ui_message(&mut self, level: Level, text: &str);
    fn ui_open_dialog(&mut self, d: &Dialog) -> Result<()>;
    fn ui_close_dialog(&mut self, id: &str);
    fn ui_choose_file(
        &mut self,
        mode: FileMode,
        filters: &[FileFilter],
        suggested: &str,
    ) -> RequestId;
    fn ui_status(&mut self, s: &Status);
    fn ui_progress(&mut self, key: &str, label_key: &str, fraction: Option<f32>);
    fn ui_progress_done(&mut self, key: &str);

    // rights
    fn rights_request(&mut self, r: Right) -> RequestId;
    fn rights_granted(&mut self, r: Right) -> bool;

    // net
    fn net_get(&mut self, url: &str) -> Result<RequestId>;

    // document
    fn document_get(&mut self) -> Option<Section>;
    fn document_begin(&mut self, label_key: &str, args: &[(String, String)]) -> Result<()>;
    fn document_begin_long(&mut self, label_key: &str, args: &[(String, String)]) -> Result<()>;
    fn document_set(&mut self, s: &Section) -> Result<()>;
    fn document_remove(&mut self) -> Result<()>;
    fn document_commit(&mut self) -> Result<()>;
    fn document_rollback(&mut self);
    fn document_state(&mut self) -> Option<DocState>;

    // files
    fn files_read(&mut self, h: u64) -> Result<Vec<u8>>;
    fn files_write(&mut self, h: u64, bytes: &[u8]) -> Result<()>;
    fn files_size(&mut self, h: u64) -> Result<u64>;
    fn files_read_at(&mut self, h: u64, offset: u64, len: u32) -> Result<Vec<u8>>;
    fn files_append(&mut self, h: u64, bytes: &[u8]) -> Result<()>;
    fn files_finish(&mut self, h: u64) -> Result<()>;
    fn files_abort(&mut self, h: u64);

    // folder
    fn folder_list(&mut self, rel: &str) -> Result<Vec<String>>;
    fn folder_read(&mut self, rel: &str) -> Result<Vec<u8>>;
    fn folder_write(&mut self, rel: &str, bytes: &[u8]) -> Result<()>;
    fn folder_size(&mut self, rel: &str) -> Result<u64>;
    fn folder_read_at(&mut self, rel: &str, offset: u64, len: u32) -> Result<Vec<u8>>;
    fn folder_append(&mut self, rel: &str, bytes: &[u8]) -> Result<()>;
    fn folder_finish(&mut self, rel: &str) -> Result<()>;
    fn folder_abort(&mut self, rel: &str);

    // data
    fn data_list(&mut self, a: Area, rel: &str) -> Result<Vec<String>>;
    fn data_size(&mut self, a: Area, rel: &str) -> Result<u64>;
    fn data_read(&mut self, a: Area, rel: &str) -> Result<Vec<u8>>;
    fn data_read_at(&mut self, a: Area, rel: &str, offset: u64, len: u32) -> Result<Vec<u8>>;
    fn data_write(&mut self, a: Area, rel: &str, bytes: &[u8]) -> Result<()>;
    fn data_append(&mut self, a: Area, rel: &str, bytes: &[u8]) -> Result<()>;
    fn data_finish(&mut self, a: Area, rel: &str) -> Result<()>;
    fn data_abort(&mut self, a: Area, rel: &str);
    fn data_remove(&mut self, a: Area, rel: &str) -> Result<()>;
    fn data_usage(&mut self) -> u64;

    // job
    fn job_start(
        &mut self,
        kind: &str,
        input: &[u8],
        label_key: &str,
        label_args: &[(String, String)],
        watch: Watch,
    ) -> Result<JobId>;
    fn job_cancel(&mut self, id: JobId);

    // job-ctx
    fn job_ctx_progress(&mut self, fraction: Option<f32>);
    fn job_ctx_cancelled(&mut self) -> bool;

    // model
    fn model_sketches(&mut self) -> Result<Vec<SketchInfo>>;
    fn model_profiles(&mut self, sketch: u64) -> Result<Vec<Profile>>;
    fn model_bodies(&mut self) -> Result<Vec<BodyInfo>>;
    fn model_distance(&mut self, a: u64, b: u64) -> Result<f64>;
    fn model_interference(&mut self, a: u64, b: u64) -> Result<f64>;
    fn model_highlight(&mut self, bodies: &[u64]);
    fn model_profile(&mut self, sketch: u64, key: &str) -> Result<Option<Profile>>;

    // bodies
    fn bodies_insert(
        &mut self,
        recipe: &BodyRecipe,
        props: &BodyProps,
        params: &[u8],
    ) -> Result<u64>;
    fn bodies_replace(
        &mut self,
        body: u64,
        recipe: &BodyRecipe,
        props: &BodyProps,
        params: &[u8],
    ) -> Result<()>;
    fn bodies_insert_compound(
        &mut self,
        recipe: &CompoundRecipe,
        props: &BodyProps,
        params: &[u8],
    ) -> Result<u64>;
    fn bodies_replace_compound(
        &mut self,
        body: u64,
        recipe: &CompoundRecipe,
        props: &BodyProps,
        params: &[u8],
    ) -> Result<()>;
    fn bodies_remove(&mut self, body: u64) -> Result<()>;
    fn bodies_own(&mut self) -> Result<Vec<BodyInfo>>;

    // canvas
    fn canvas_upsert(&mut self, workspace: &str, layer: &str, elements: &[u8]) -> Result<()>;
    fn canvas_remove(&mut self, workspace: &str, layer: &str, ids: &[u8]) -> Result<()>;
    fn canvas_clear_layer(&mut self, workspace: &str, layer: &str) -> Result<()>;
    fn canvas_set_layers(&mut self, workspace: &str, layers: &[LayerInfo]) -> Result<()>;
    fn canvas_set_snap_points(&mut self, workspace: &str, layer: &str, points: &[u8])
    -> Result<()>;
    fn canvas_set_drag_layer(&mut self, workspace: &str, ids: &[u8]) -> Result<()>;
    fn canvas_set_selection(&mut self, workspace: &str, ids: &[u8]) -> Result<()>;
    fn canvas_set_cursor_hint(&mut self, text_key: &str);
    fn canvas_fit_view(&mut self, workspace: &str);
    fn canvas_set_grid(&mut self, workspace: &str, spacing: f64) -> Result<()>;
    fn canvas_want_hover(&mut self, workspace: &str, on: bool);
    fn canvas_begin_tool(&mut self, workspace: &str) -> Result<()>;
    fn canvas_end_tool(&mut self, workspace: &str);

    // settings
    fn settings_get(&mut self, key: &str) -> Option<String>;

    // clipboard
    fn clipboard_write_text(&mut self, text: &str) -> Result<()>;
}
