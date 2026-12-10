//! Die Importe des Vertrags: je WIT-Schnittstelle ein Modul mit denselben Namen und Typen wie die
//! Bindungen von `wit-bindgen` ([`crate::raw`]).
//!
//! Auf `wasm32` ruft jede Funktion die Bindung. Auf dem Host-Ziel geht jeder Aufruf über [`nativ`]
//! mit seinen Argumenten an den Test-Host (Feature `test-host`, Merkmal
//! `test_host::calls::Calls`, je Import eine Methode `<schnittstelle>_<funktion>`); ohne das
//! Feature endet er mit einer Panik und einem Hinweis. Die Aufrufe der Bindung stehen in beiden
//! Fällen im Quelltext, damit die Typen auf jedem Ziel geprüft werden.

use crate::test_host::calls::Calls;

/// Der Weg auf dem Host-Ziel: `schnittstelle.funktion` wurde auf dem Rechner des Entwicklers
/// gerufen; `call` ruft die Methode des Test-Hosts mit den Argumenten und gibt ihr Ergebnis
/// zurück.
#[track_caller]
pub(crate) fn nativ<R>(
    schnittstelle: &str,
    funktion: &str,
    call: impl FnOnce(&mut dyn Calls) -> R,
) -> R {
    #[cfg(feature = "test-host")]
    {
        crate::test_host::with_import(schnittstelle, funktion, call)
    }
    #[cfg(not(feature = "test-host"))]
    {
        let _ = call;
        panic!(
            "planora_plugin::{schnittstelle}::{funktion} läuft nur in PlanoraCAD (wasm32) oder mit dem Feature test-host"
        );
    }
}

/// Ein Modul je Schnittstelle: Namen im Modul gleich denen der Bindung; nach `=>` die Methode
/// des Test-Hosts ([`Calls`]).
macro_rules! schnittstelle {
    (
        $(#[$meta:meta])*
        $modul:ident {
            $( fn $name:ident ( $($arg:ident : $typ:ty),* ) $(-> $ret:ty)? => $methode:ident ; )*
        }
    ) => {
        $(#[$meta])*
        pub mod $modul {
            #[allow(unused_imports)]
            use crate::Result;
            #[allow(unused_imports)]
            use crate::types::*;

            $(
                #[doc = concat!("Import `", stringify!($modul), ".", stringify!($name), "` des Vertrags.")]
                #[allow(clippy::too_many_arguments)]
                pub fn $name($($arg: $typ),*) $(-> $ret)? {
                    if cfg!(target_arch = "wasm32") {
                        crate::raw::planora::plugin::$modul::$name($($arg),*)
                    } else {
                        super::nativ(stringify!($modul), stringify!($name), |c| c.$methode($($arg),*))
                    }
                }
            )*
        }
    };
}

schnittstelle! {
    /// Meldungen ins Protokoll des Programms.
    log {
        fn write(level: Level, text: &str) => log_write;
    }
}

schnittstelle! {
    /// Übersetzte Texte (siehe `tr!`).
    i18n {
        fn text(key: &str, args: &[(String, String)]) -> String => i18n_text;
    }
}

schnittstelle! {
    /// Meldungen, Dialoge, Datei-Dialog, Statuszeile und Fortschritt.
    ui {
        fn message(level: Level, text: &str) => ui_message;
        fn open_dialog(d: &Dialog) -> Result<()> => ui_open_dialog;
        fn close_dialog(id: &str) => ui_close_dialog;
        fn choose_file(mode: FileMode, filters: &[FileFilter], suggested: &str) -> RequestId => ui_choose_file;
        fn status(s: &Status) => ui_status;
        fn progress(key: &str, label_key: &str, fraction: Option<f32>) => ui_progress;
        fn progress_done(key: &str) => ui_progress_done;
    }
}

schnittstelle! {
    /// Rechte anfragen.
    rights {
        fn request(r: Right) -> RequestId => rights_request;
        fn granted(r: Right) -> bool => rights_granted;
    }
}

schnittstelle! {
    /// Adressen abrufen (Recht `net`).
    net {
        fn get(url: &str) -> Result<RequestId> => net_get;
    }
}

schnittstelle! {
    /// Der Abschnitt des Plug-ins im aktiven Dokument.
    document {
        fn get() -> Option<Section> => document_get;
        fn begin(label_key: &str, args: &[(String, String)]) -> Result<()> => document_begin;
        fn begin_long(label_key: &str, args: &[(String, String)]) -> Result<()> => document_begin_long;
        fn set(s: &Section) -> Result<()> => document_set;
        fn remove() -> Result<()> => document_remove;
        fn commit() -> Result<()> => document_commit;
        fn rollback() => document_rollback;
        fn state() -> Option<DocState> => document_state;
    }
}

schnittstelle! {
    /// Dateien aus dem Datei-Dialog, stückweise lesen und anhängen.
    files {
        fn read(h: u64) -> Result<Vec<u8>> => files_read;
        fn write(h: u64, bytes: &[u8]) -> Result<()> => files_write;
        fn size(h: u64) -> Result<u64> => files_size;
        fn read_at(h: u64, offset: u64, len: u32) -> Result<Vec<u8>> => files_read_at;
        fn append(h: u64, bytes: &[u8]) -> Result<()> => files_append;
        fn finish(h: u64) -> Result<()> => files_finish;
        fn abort(h: u64) => files_abort;
    }
}

schnittstelle! {
    /// Der freigegebene Ordner, stückweise lesen und anhängen.
    folder {
        fn list(rel: &str) -> Result<Vec<String>> => folder_list;
        fn read(rel: &str) -> Result<Vec<u8>> => folder_read;
        fn write(rel: &str, bytes: &[u8]) -> Result<()> => folder_write;
        fn size(rel: &str) -> Result<u64> => folder_size;
        fn read_at(rel: &str, offset: u64, len: u32) -> Result<Vec<u8>> => folder_read_at;
        fn append(rel: &str, bytes: &[u8]) -> Result<()> => folder_append;
        fn finish(rel: &str) -> Result<()> => folder_finish;
        fn abort(rel: &str) => folder_abort;
    }
}

schnittstelle! {
    /// Der eigene Datenordner des Plug-ins, ohne Recht.
    data {
        fn list(a: Area, rel: &str) -> Result<Vec<String>> => data_list;
        fn size(a: Area, rel: &str) -> Result<u64> => data_size;
        fn read(a: Area, rel: &str) -> Result<Vec<u8>> => data_read;
        fn read_at(a: Area, rel: &str, offset: u64, len: u32) -> Result<Vec<u8>> => data_read_at;
        fn write(a: Area, rel: &str, bytes: &[u8]) -> Result<()> => data_write;
        fn append(a: Area, rel: &str, bytes: &[u8]) -> Result<()> => data_append;
        fn finish(a: Area, rel: &str) -> Result<()> => data_finish;
        fn abort(a: Area, rel: &str) => data_abort;
        fn remove(a: Area, rel: &str) -> Result<()> => data_remove;
        fn usage() -> u64 => data_usage;
    }
}

schnittstelle! {
    /// Hintergrund-Aufgaben starten und abbrechen; das Ergebnis kommt über `on_job`.
    job {
        fn start(kind: &str, input: &[u8], label_key: &str, label_args: &[(String, String)], watch: Watch) -> Result<JobId> => job_start;
        fn cancel(id: JobId) => job_cancel;
    }
}

schnittstelle! {
    /// Innerhalb eines Jobs: Fortschritt melden und Abbruch erfragen.
    job_ctx {
        fn progress(fraction: Option<f32>) => job_ctx_progress;
        fn cancelled() -> bool => job_ctx_cancelled;
    }
}

schnittstelle! {
    /// Das Modell lesen (Recht `model-read`).
    model {
        fn sketches() -> Result<Vec<SketchInfo>> => model_sketches;
        fn profiles(sketch: u64) -> Result<Vec<Profile>> => model_profiles;
        fn bodies() -> Result<Vec<BodyInfo>> => model_bodies;
        fn distance(a: u64, b: u64) -> Result<f64> => model_distance;
        fn interference(a: u64, b: u64) -> Result<f64> => model_interference;
        fn highlight(bodies: &[u64]) => model_highlight;
        fn profile(sketch: u64, key: &str) -> Result<Option<Profile>> => model_profile;
    }
}

schnittstelle! {
    /// Körper des Plug-ins schreiben (innerhalb eines Schritts mit `document::begin`).
    bodies {
        fn insert(recipe: &BodyRecipe, props: &BodyProps, params: &[u8]) -> Result<u64> => bodies_insert;
        fn replace(body: u64, recipe: &BodyRecipe, props: &BodyProps, params: &[u8]) -> Result<()> => bodies_replace;
        fn insert_compound(recipe: &CompoundRecipe, props: &BodyProps, params: &[u8]) -> Result<u64> => bodies_insert_compound;
        fn replace_compound(body: u64, recipe: &CompoundRecipe, props: &BodyProps, params: &[u8]) -> Result<()> => bodies_replace_compound;
        fn remove(body: u64) -> Result<()> => bodies_remove;
        fn own() -> Result<Vec<BodyInfo>> => bodies_own;
    }
}

schnittstelle! {
    /// Die Zeichenfläche eines Arbeitsbereichs; Elemente, Fangpunkte und Kennungen als Bytes (Format in [`crate::draw`]).
    canvas {
        fn upsert(workspace: &str, layer: &str, elements: &[u8]) -> Result<()> => canvas_upsert;
        fn remove(workspace: &str, layer: &str, ids: &[u8]) -> Result<()> => canvas_remove;
        fn clear_layer(workspace: &str, layer: &str) -> Result<()> => canvas_clear_layer;
        fn set_layers(workspace: &str, layers: &[LayerInfo]) -> Result<()> => canvas_set_layers;
        fn set_snap_points(workspace: &str, layer: &str, points: &[u8]) -> Result<()> => canvas_set_snap_points;
        fn set_drag_layer(workspace: &str, ids: &[u8]) -> Result<()> => canvas_set_drag_layer;
        fn set_selection(workspace: &str, ids: &[u8]) -> Result<()> => canvas_set_selection;
        fn set_cursor_hint(text_key: &str) => canvas_set_cursor_hint;
        fn fit_view(workspace: &str) => canvas_fit_view;
        fn set_grid(workspace: &str, spacing: f64) -> Result<()> => canvas_set_grid;
        fn want_hover(workspace: &str, on: bool) => canvas_want_hover;
        fn begin_tool(workspace: &str) -> Result<()> => canvas_begin_tool;
        fn end_tool(workspace: &str) => canvas_end_tool;
    }
}

schnittstelle! {
    /// Die eigenen Einstellungen des Plug-ins.
    settings {
        fn get(key: &str) -> Option<String> => settings_get;
    }
}

schnittstelle! {
    /// Zwischenablage: nur schreiben, nur während eines Aufrufs, den der Nutzer ausgelöst hat.
    clipboard {
        fn write_text(text: &str) -> Result<()> => clipboard_write_text;
    }
}
