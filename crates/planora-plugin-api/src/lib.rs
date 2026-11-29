//! Der Vertrag zwischen PlanoraCAD und seinen Plug-ins (WebAssembly-Komponenten).
//!
//! Der Vertrag liegt als WIT-Datei in `sdk/planora-plugin/wit/plugin.wit` (Paket `planora:plugin@0.6.0`). Es gibt nur
//! diese eine Fassung: Das Programm (`planora-plugin-host`) bindet sie, die Plug-ins erzeugen ihre
//! Bindungen daraus. Ein Plug-in für eine andere Fassung lädt nicht.

/// Das Byteformat der Zeichenfläche (eigene freizügige Crate, auch im SDK).
pub use planora_plugin_draw as draw;

/// Die Fassung der Schnittstelle, die dieses Programm spricht (steht als `api` im Manifest).
pub const API_VERSION: &str = "0.6";

/// Alle Fassungen, die dieses Programm lädt: nur [`API_VERSION`].
pub const SUPPORTED_APIS: &[&str] = &["0.6"];

/// Der Text der WIT-Datei (0.6).
pub const WIT: &str = include_str!("../../../sdk/planora-plugin/wit/plugin.wit");

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wit_0_6_names_the_package() {
        assert!(WIT.starts_with("package planora:plugin@0.6.0;"));
        assert_eq!(SUPPORTED_APIS, &[API_VERSION]);
        assert!(WIT.contains("world plugin"));
    }

    #[test]
    fn wit_0_6_has_the_new_interfaces() {
        for teil in [
            "interface data",
            "interface job",
            "interface job-ctx",
            "export run-job",
            "export on-job",
            "begin-long: func",
            "state: func() -> option<doc-state>",
            "import data; import job; import job-ctx; import bodies;",
            "interface bodies",
            "export on-edit-body",
        ] {
            assert!(WIT.contains(teil), "{teil}");
        }
        // Befehle kommen nur noch über `run-command-in`.
        assert!(!WIT.contains("export run-command:"));
        assert!(WIT.contains("export run-command-in"));
    }
}
