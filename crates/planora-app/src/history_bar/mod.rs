//! Zeitleiste (wie in Fusion): eine durchgehende Leiste über alle Features des Dokuments mit
//! einem Marker.
//!
//! - `model`: das Modell ohne Oberfläche (Schritte, Markerstelle, Bewegen, Farbe); es
//!   ist ohne Fenster testbar. Der Marker ist der globale Marker des Dokuments.
//! - `groups`: Zeitleistengruppen (Einträge, Erstellen, Auf-/Zuklappen, Umbenennen, Auflösen).
//! - `view`: die Oberfläche ([`show_with`]), ein schwebendes Feld zwischen den Spalten über dem
//!   Befehlsfeld (Lage aus [`crate::shell::layout_in_mode`]) mit Abspielknöpfen, einem Symbol je
//!   Schritt, dem Marker als senkrechter Linie mit Griff und rechts dem Stand.
//!
//! Position `p` heißt, die ersten `p` Schritte sind aktiv. Skizzen, Ebenen und Leinwände tragen
//! das neutrale Grau, Körperschritte die Farbe ihres Körpers.

mod drag;
mod groups;
mod model;
mod view;
pub use drag::{DRAG_THRESHOLD_PX, can_start_drag};
pub use groups::*;
pub use model::*;
pub use view::*;
