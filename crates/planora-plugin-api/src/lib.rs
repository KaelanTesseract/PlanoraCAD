//! Der Vertrag zwischen PlanoraCAD und seinen Plug-ins (WebAssembly-Komponenten).
//!
//! Der Vertrag liegt als WIT-Datei in `wit-0.3/plugin.wit` (Paket `planora:plugin@0.3.0`); die
//! Vorgängerfassung 0.2 bleibt unverändert in `wit/plugin.wit`. Das Programm
//! (`planora-plugin-host`) bindet beide, die Plug-ins erzeugen ihre Bindungen aus einer davon.
//!
//! Regel: Eine Nebenversion fügt nur hinzu; das Programm lädt jede ältere Nebenversion seiner Reihe
//! (0.1 bleibt ausgesperrt).

pub mod draw;

/// Die neueste Fassung der Schnittstelle, die dieses Programm spricht (steht als `api` im Manifest).
pub const API_VERSION: &str = "0.3";

/// Alle Fassungen, die dieses Programm lädt (älteste zuerst).
pub const SUPPORTED_APIS: &[&str] = &["0.2", "0.3"];

/// Der Text der WIT-Datei der neuesten Fassung (0.3).
pub const WIT: &str = include_str!("../wit-0.3/plugin.wit");

/// Der Text der WIT-Datei der Fassung 0.2.
pub const WIT_0_2: &str = include_str!("../wit/plugin.wit");

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wit_0_3_names_the_package() {
        assert!(WIT.starts_with("package planora:plugin@0.3.0;"));
        assert!(WIT_0_2.starts_with("package planora:plugin@0.2.0;"));
        assert!(WIT.contains("interface canvas") && WIT.contains("export on-canvas"));
        assert!(WIT.contains("world plugin") && WIT_0_2.contains("world plugin"));
        assert_eq!(SUPPORTED_APIS, &["0.2", "0.3"]);
    }
}
