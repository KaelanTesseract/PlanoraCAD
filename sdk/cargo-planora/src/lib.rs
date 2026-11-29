//! `cargo planora`: Plug-ins für PlanoraCAD anlegen (`new`) und bauen (`build`), packen (`pack`),
//! später prüfen. Die Crate braucht keinen Quellcode von PlanoraCAD; das Paketformat kommt aus
//! `planora-plugin-package`.

pub mod args;
pub mod build;
pub mod fehler;
pub mod lizenzen;
pub mod new;
pub mod pack;
pub mod texte;

pub use args::{Befehl, parse};
pub use build::{Gebaut, ZielStand, build, build_mit, ziel_pruefen};
pub use fehler::{Fehler, KENNUNGEN};
pub use lizenzen::{collect, lizenzliste};
pub use new::{SdkQuelle, new, new_mit};
pub use pack::pack;
pub use texte::{Sprache, sprache, text};
