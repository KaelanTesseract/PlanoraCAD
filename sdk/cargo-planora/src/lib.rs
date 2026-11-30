//! `cargo planora`: Plug-ins für PlanoraCAD anlegen (`new`), bauen (`build`), packen (`pack`) und
//! prüfen (`check`). Die Crate braucht keinen Quellcode von PlanoraCAD; das Paketformat kommt aus
//! `planora-plugin-package`.

pub mod args;
pub mod build;
pub mod check;
pub mod fehler;
pub mod lizenzen;
pub mod new;
pub mod pack;
pub mod texte;

pub use args::{Befehl, parse};
pub use build::{Gebaut, ZielStand, build, build_mit, ziel_pruefen};
pub use check::{Befund, check, check_component, check_component_api, check_dir, check_gebaut};
pub use fehler::{Fehler, KENNUNGEN};
pub use lizenzen::{HINWEIS_GEKUERZT, collect, kuerzen, lizenzliste};
pub use new::{SdkQuelle, new, new_mit};
pub use pack::pack;
pub use texte::{Sprache, sprache, text};
