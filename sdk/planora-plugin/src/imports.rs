//! Die Importe des Vertrags: je WIT-Schnittstelle ein Modul mit denselben Namen und Typen wie die
//! Bindungen von `wit-bindgen` ([`crate::raw`]).
//!
//! Auf `wasm32` ruft jede Funktion die Bindung. Auf dem Host-Ziel ist die Stelle [`nativ`] der
//! Einhängepunkt für den Test-Host (Feature `test-host`, Task 4): Dort soll jeder Aufruf an den
//! Test-Host gehen; bis dahin und ohne das Feature endet er mit einer Panik und einem Hinweis. Die
//! Aufrufe der Bindung stehen in beiden Fällen im Quelltext, damit die Typen auf jedem Ziel
//! geprüft werden.

/// Der Einhängepunkt für das Host-Ziel: `schnittstelle.funktion` wurde auf dem Rechner des
/// Entwicklers gerufen. Task 4 ersetzt den Rumpf durch den Aufruf des Test-Hosts
/// (`test_host::with_current`).
#[cold]
#[track_caller]
pub(crate) fn nativ(schnittstelle: &str, funktion: &str) -> ! {
    if cfg!(feature = "test-host") {
        panic!(
            "planora_plugin::{schnittstelle}::{funktion}: der Test-Host ist noch nicht angeschlossen"
        );
    }
    panic!(
        "planora_plugin::{schnittstelle}::{funktion} läuft nur in PlanoraCAD (wasm32) oder mit dem Feature test-host"
    );
}

/// Ein Modul je Schnittstelle: Namen im Modul gleich denen der Bindung.
macro_rules! schnittstelle {
    (
        $(#[$meta:meta])*
        $modul:ident {
            $( fn $name:ident ( $($arg:ident : $typ:ty),* ) $(-> $ret:ty)? ; )*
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
                        super::nativ(stringify!($modul), stringify!($name))
                    }
                }
            )*
        }
    };
}

schnittstelle! {
    /// Meldungen ins Protokoll des Programms.
    log {
        fn write(level: Level, text: &str);
    }
}

schnittstelle! {
    /// Übersetzte Texte (siehe `tr!`).
    i18n {
        fn text(key: &str, args: &[(String, String)]) -> String;
    }
}

schnittstelle! {
    /// Meldungen, Dialoge, Datei-Dialog, Statuszeile und Fortschritt.
    ui {
        fn message(level: Level, text: &str);
        fn open_dialog(d: &Dialog) -> Result<()>;
        fn close_dialog(id: &str);
        fn choose_file(mode: FileMode, filters: &[FileFilter], suggested: &str) -> RequestId;
        fn status(s: &Status);
        fn progress(key: &str, label_key: &str, fraction: Option<f32>);
        fn progress_done(key: &str);
    }
}

schnittstelle! {
    /// Rechte anfragen.
    rights {
        fn request(r: Right) -> RequestId;
        fn granted(r: Right) -> bool;
    }
}

schnittstelle! {
    /// Adressen abrufen (Recht `net`).
    net {
        fn get(url: &str) -> Result<RequestId>;
    }
}

schnittstelle! {
    /// Der Abschnitt des Plug-ins im aktiven Dokument.
    document {
        fn get() -> Option<Section>;
        fn begin(label_key: &str, args: &[(String, String)]) -> Result<()>;
        fn begin_long(label_key: &str, args: &[(String, String)]) -> Result<()>;
        fn set(s: &Section) -> Result<()>;
        fn remove() -> Result<()>;
        fn commit() -> Result<()>;
        fn rollback();
        fn state() -> Option<DocState>;
    }
}

schnittstelle! {
    /// Dateien aus dem Datei-Dialog, stückweise lesen und anhängen.
    files {
        fn read(h: u64) -> Result<Vec<u8>>;
        fn write(h: u64, bytes: &[u8]) -> Result<()>;
        fn size(h: u64) -> Result<u64>;
        fn read_at(h: u64, offset: u64, len: u32) -> Result<Vec<u8>>;
        fn append(h: u64, bytes: &[u8]) -> Result<()>;
        fn finish(h: u64) -> Result<()>;
        fn abort(h: u64);
    }
}

schnittstelle! {
    /// Der freigegebene Ordner, stückweise lesen und anhängen.
    folder {
        fn list(rel: &str) -> Result<Vec<String>>;
        fn read(rel: &str) -> Result<Vec<u8>>;
        fn write(rel: &str, bytes: &[u8]) -> Result<()>;
        fn size(rel: &str) -> Result<u64>;
        fn read_at(rel: &str, offset: u64, len: u32) -> Result<Vec<u8>>;
        fn append(rel: &str, bytes: &[u8]) -> Result<()>;
        fn finish(rel: &str) -> Result<()>;
        fn abort(rel: &str);
    }
}

schnittstelle! {
    /// Der eigene Datenordner des Plug-ins, ohne Recht.
    data {
        fn list(a: Area, rel: &str) -> Result<Vec<String>>;
        fn size(a: Area, rel: &str) -> Result<u64>;
        fn read(a: Area, rel: &str) -> Result<Vec<u8>>;
        fn read_at(a: Area, rel: &str, offset: u64, len: u32) -> Result<Vec<u8>>;
        fn write(a: Area, rel: &str, bytes: &[u8]) -> Result<()>;
        fn append(a: Area, rel: &str, bytes: &[u8]) -> Result<()>;
        fn finish(a: Area, rel: &str) -> Result<()>;
        fn abort(a: Area, rel: &str);
        fn remove(a: Area, rel: &str) -> Result<()>;
        fn usage() -> u64;
    }
}

schnittstelle! {
    /// Hintergrund-Aufgaben starten und abbrechen; das Ergebnis kommt über `on_job`.
    job {
        fn start(kind: &str, input: &[u8], label_key: &str, label_args: &[(String, String)], watch: Watch) -> Result<JobId>;
        fn cancel(id: JobId);
    }
}

schnittstelle! {
    /// Innerhalb eines Jobs: Fortschritt melden und Abbruch erfragen.
    job_ctx {
        fn progress(fraction: Option<f32>);
        fn cancelled() -> bool;
    }
}

schnittstelle! {
    /// Das Modell lesen (Recht `model-read`).
    model {
        fn sketches() -> Result<Vec<SketchInfo>>;
        fn profiles(sketch: u64) -> Result<Vec<Profile>>;
        fn bodies() -> Result<Vec<BodyInfo>>;
        fn distance(a: u64, b: u64) -> Result<f64>;
        fn interference(a: u64, b: u64) -> Result<f64>;
        fn highlight(bodies: &[u64]);
        fn profile(sketch: u64, key: &str) -> Result<Option<Profile>>;
    }
}

schnittstelle! {
    /// Körper des Plug-ins schreiben (innerhalb eines Schritts mit `document::begin`).
    bodies {
        fn insert(recipe: &BodyRecipe, props: &BodyProps, params: &[u8]) -> Result<u64>;
        fn replace(body: u64, recipe: &BodyRecipe, props: &BodyProps, params: &[u8]) -> Result<()>;
        fn remove(body: u64) -> Result<()>;
        fn own() -> Result<Vec<BodyInfo>>;
    }
}

schnittstelle! {
    /// Die Zeichenfläche eines Arbeitsbereichs; Elemente, Fangpunkte und Kennungen als Bytes (Format in [`crate::draw`]).
    canvas {
        fn upsert(workspace: &str, layer: &str, elements: &[u8]) -> Result<()>;
        fn remove(workspace: &str, layer: &str, ids: &[u8]) -> Result<()>;
        fn clear_layer(workspace: &str, layer: &str) -> Result<()>;
        fn set_layers(workspace: &str, layers: &[LayerInfo]) -> Result<()>;
        fn set_snap_points(workspace: &str, layer: &str, points: &[u8]) -> Result<()>;
        fn set_drag_layer(workspace: &str, ids: &[u8]) -> Result<()>;
        fn set_selection(workspace: &str, ids: &[u8]) -> Result<()>;
        fn set_cursor_hint(text_key: &str);
        fn fit_view(workspace: &str);
        fn set_grid(workspace: &str, spacing: f64) -> Result<()>;
        fn want_hover(workspace: &str, on: bool);
        fn begin_tool(workspace: &str) -> Result<()>;
        fn end_tool(workspace: &str);
    }
}

schnittstelle! {
    /// Die eigenen Einstellungen des Plug-ins.
    settings {
        fn get(key: &str) -> Option<String>;
    }
}

schnittstelle! {
    /// Zwischenablage: nur schreiben, nur während eines Aufrufs, den der Nutzer ausgelöst hat.
    clipboard {
        fn write_text(text: &str) -> Result<()>;
    }
}
