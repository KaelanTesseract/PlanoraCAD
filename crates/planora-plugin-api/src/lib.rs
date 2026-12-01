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

    /// Die Regel und ihre Liste falscher Angaben gibt es nur einmal
    /// (`planora_plugin_package::api_supported` mit dem Test `versionsregel` dort, gemeinsam mit
    /// `cargo planora check`). Hier steht nur, dass die Zahlen dieses Programms dazu passen:
    /// die eigene Fassung lädt, der nächste Minor und der nächste Major nicht.
    #[test]
    fn api_negative_list_single_source() {
        use planora_plugin_package::api_supported;
        assert!(api_supported(API_VERSION));
        assert!(!api_supported(&format!("{API_MAJOR}.{}", API_MINOR + 1)));
        assert!(!api_supported(&format!("{}.0", API_MAJOR + 1)));
        // Keine eigene Liste mit festen Fassungen in dieser Datei: Sie liefe neben der des Pakets her.
        let fest = concat!("api_supported", "(\"");
        assert!(
            !include_str!("lib.rs").contains(fest),
            "feste Fassungen gehören in den Pakettest"
        );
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
