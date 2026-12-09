//! SDK für PlanoraCAD-Plug-ins (WebAssembly-Komponenten, Vertrag `planora:plugin`).
//!
//! Ein Plug-in ist eine Crate mit `crate-type = ["cdylib"]` für `wasm32-wasip2`:
//!
//! ```no_run
//! use planora_plugin::{Plugin, Result, export, types::{HostInfo, Registration}};
//!
//! #[derive(Default)]
//! struct MeinPlugin;
//!
//! impl Plugin for MeinPlugin {
//!     fn init(&mut self, _info: HostInfo) -> Result<Registration> {
//!         Ok(Registration { commands: vec![], workspaces: vec![], settings: None })
//!     }
//! }
//!
//! export!(MeinPlugin);
//! ```
//!
//! Die Importe (Meldungen, Dokument, Modell, Zeichenfläche, …) stehen als Module mit den Namen der
//! WIT-Schnittstellen bereit ([`log`], [`ui`], [`document`], …). Auf `wasm32` rufen sie das
//! Programm; auf dem Rechner des Entwicklers gehen die Aufrufe an den Test-Host (Feature
//! `test-host`, siehe `test_host::TestHost`), ohne das Feature endet jeder Aufruf mit einer Panik
//! und einem Hinweis.
//!
//! Zusammengesetzte Körper (seit 1.1) beschreibt eine Verbund-Anleitung, die der Bauer
//! [`Compound`] zusammensetzt und [`bodies::insert_compound`] ans Programm gibt. Der Test-Host
//! prüft ihren Aufbau wie das Programm; mit dem Feature `kern` (nur im Repo, Pfad-Abhängigkeiten
//! auf den Kern des Programms) baut er den Körper auch und setzt Volumen und Hülle.

mod compound;
mod huelle;
mod imports;
pub mod limits;
mod plugin;
#[cfg(feature = "test-host")]
pub mod test_host;
/// Ohne Feature `test-host` bleibt vom Test-Host nur das Merkmal der Importe (für `imports`).
#[cfg(not(feature = "test-host"))]
mod test_host {
    pub(crate) mod calls;
}
mod text;

pub use compound::Compound;
pub use huelle::{Huelle, Instanz};
pub use imports::{
    bodies, canvas, clipboard, data, document, files, folder, i18n, job, job_ctx, log, model, net,
    rights, settings, ui,
};
pub use planora_plugin_draw as draw;
pub use plugin::Plugin;
pub use text::with_text;

/// Die Fassung der Schnittstelle (steht als `api` im Manifest).
pub const API_VERSION: &str = "1.1";

/// Die Fassung des WIT-Vertrags (Paket `planora:plugin@…`).
pub const CONTRACT_VERSION: &str = "1.1.0";

/// Der Text der WIT-Datei.
pub const WIT: &str = include_str!("../wit/plugin.wit");

/// Das Ergebnis der Aufrufe des Vertrags: Fehler sind Texte (`kennung` oder `kennung: Text`).
pub type Result<T, E = String> = std::result::Result<T, E>;

/// Die Typen des Vertrags (`planora:plugin/types`).
pub mod types {
    pub use crate::raw::planora::plugin::bodies::{
        BlendStep, CompoundRecipe, CompoundStep, Copies, EdgePick, FaceKind, FacePick, GridCopies,
        Shape, ShapeStep, StepOp, TaperedExtrude,
    };
    pub use crate::raw::planora::plugin::types::*;
}

/// Die unveränderten Bindungen von `wit-bindgen`. Sie werden auf allen Zielen erzeugt, damit die
/// Typen überall bestehen; aufrufen lassen sich die Importe nur auf `wasm32` (auf dem Host-Ziel
/// gehen die Aufrufe der SDK-Module an den Test-Host).
#[allow(
    clippy::all,
    clippy::too_many_arguments,
    dead_code,
    unused_imports,
    unused_macros,
    missing_docs
)]
pub mod raw {
    wit_bindgen::generate!({
        path: "wit",
        world: "plugin",
        generate_all,
        pub_export_macro: true,
        export_macro_name: "export_plugin_raw",
        default_bindings_module: "planora_plugin::raw",
    });
}

/// Meldet den Typ als Plug-in an: `planora_plugin::export!(MeinTyp);`. Auf `wasm32` wird
/// `Huelle<MeinTyp>` der Guest der Komponente; auf anderen Zielen legt das Makro nur die Instanz
/// an (für den Test-Host).
#[macro_export]
macro_rules! export {
    ($typ:ty) => {
        impl $crate::Instanz for $typ {
            fn instanz() -> &'static ::std::sync::Mutex<::std::option::Option<Self>> {
                static INSTANZ: ::std::sync::Mutex<::std::option::Option<$typ>> =
                    ::std::sync::Mutex::new(::std::option::Option::None);
                &INSTANZ
            }
        }
        #[cfg(target_arch = "wasm32")]
        const _: () = {
            // Das Makro von `wit-bindgen` nimmt nur einen Namen, keinen Typ mit Parametern.
            type PlanoraHuelle = $crate::Huelle<$typ>;
            $crate::raw::export_plugin_raw!(PlanoraHuelle);
        };
    };
}

/// Übersetzter Text: `tr!("schluessel", name = wert, …)` ruft `i18n::text` mit den Werten als
/// Text.
#[macro_export]
macro_rules! tr {
    ($key:expr $(, $name:ident = $wert:expr)* $(,)?) => {
        $crate::i18n::text(
            $key,
            &[$((
                ::std::string::String::from(::core::stringify!($name)),
                ::std::string::ToString::to_string(&$wert),
            )),*],
        )
    };
}
