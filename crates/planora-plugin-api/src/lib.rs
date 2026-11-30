//! Der Vertrag zwischen PlanoraCAD und seinen Plug-ins (WebAssembly-Komponenten).
//!
//! Der Vertrag liegt als WIT-Datei in `sdk/planora-plugin/wit/plugin.wit` (Paket `planora:plugin@1.0.0`). Es gibt nur
//! diese eine Fassung: Das Programm (`planora-plugin-host`) bindet sie, die Plug-ins erzeugen ihre
//! Bindungen daraus. Ein Plug-in für eine andere Fassung lädt nicht.

/// Das Byteformat der Zeichenfläche (eigene freizügige Crate, auch im SDK).
pub use planora_plugin_draw as draw;

/// Die Fassung der Schnittstelle, die dieses Programm spricht (steht als `api` im Manifest).
pub const API_VERSION: &str = "1.0";

/// Der Major der Schnittstelle: ein Plug-in lädt nur mit gleichem Major.
pub const API_MAJOR: u32 = 1;

/// Der Minor der Schnittstelle: ein Plug-in lädt mit `api = "<Major>.<x>"`, x ≤ [`API_MINOR`].
/// Die Regel selbst ist `planora_plugin_package::api_supported` (die einzige Stelle dafür).
pub const API_MINOR: u32 = 0;

/// Der Text der WIT-Datei (1.0).
pub const WIT: &str = include_str!("../../../sdk/planora-plugin/wit/plugin.wit");

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wit_1_0_nennt_das_paket() {
        assert!(WIT.starts_with("package planora:plugin@1.0.0;"));
        assert!(WIT.contains("world plugin"));
    }

    #[test]
    fn versionsregel() {
        // Die Regel gibt es nur einmal (`planora_plugin_package::api_supported`, gemeinsam mit
        // `cargo planora check`); hier steht ihr Verhalten gegen die Zahlen dieses Programms.
        assert!(planora_plugin_package::api_supported(API_VERSION));
        assert!(planora_plugin_package::api_supported("1.0"));
        for nein in ["0.6", "1.1", "2.0", "1", "1.0.0", " 1.0", "1.x", ""] {
            assert!(!planora_plugin_package::api_supported(nein), "{nein}");
        }
    }

    #[test]
    fn zahlen_haben_eine_quelle() {
        // Major und Minor stehen im Programm (hier) und in der SDK-Crate des Pakets, die ohne das
        // Programm auskommen muss: dieser Test hält beide gleich.
        assert_eq!(API_MAJOR, planora_plugin_package::API_MAJOR);
        assert_eq!(API_MINOR, planora_plugin_package::API_MINOR);
        assert_eq!(API_VERSION, format!("{API_MAJOR}.{API_MINOR}"));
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
