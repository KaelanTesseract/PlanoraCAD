//! Die Zahlen der Schnittstelle stehen in zwei SDK-Crates; dieser Test hält sie gleich.

use planora_plugin_package::{API_MAJOR, API_MINOR, api_supported};

#[test]
fn versionszahlen_stimmen_ueberein() {
    assert_eq!(
        planora_plugin::API_VERSION,
        format!("{API_MAJOR}.{API_MINOR}")
    );
    assert!(planora_plugin::CONTRACT_VERSION.starts_with(&format!("{API_MAJOR}.{API_MINOR}.")));
    assert!(api_supported(planora_plugin::API_VERSION));
}
