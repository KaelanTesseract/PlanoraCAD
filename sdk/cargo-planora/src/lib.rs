//! `cargo planora`: Plug-ins für PlanoraCAD anlegen (`new`) und bauen (`build`), später packen
//! und prüfen. Die Crate braucht keinen Quellcode von PlanoraCAD; das Paketformat kommt aus
//! `planora-plugin-package`.

pub mod args;
pub mod build;
pub mod fehler;
pub mod new;
pub mod texte;

pub use args::{Befehl, parse};
pub use build::{Gebaut, build};
pub use fehler::{Fehler, KENNUNGEN};
pub use new::{SdkQuelle, new, new_mit};
pub use texte::{Sprache, sprache, text};
