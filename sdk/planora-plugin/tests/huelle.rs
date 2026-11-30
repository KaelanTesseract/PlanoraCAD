//! Die Hülle des SDK: der Vertrag in der WIT-Datei und die Vorgaben der Exporte.

use planora_plugin::raw::Guest;
use planora_plugin::types::{HostInfo, Registration};
use planora_plugin::{CONTRACT_VERSION, Huelle, Plugin, Result, WIT};

/// Eine Registrierung ohne Befehle, Arbeitsbereiche und Einstellungen.
fn leere_registrierung() -> Registration {
    Registration {
        commands: Vec::new(),
        workspaces: Vec::new(),
        settings: None,
    }
}

#[derive(Default)]
struct Leer;

impl Plugin for Leer {
    fn init(&mut self, _: HostInfo) -> Result<Registration> {
        Ok(leere_registrierung())
    }
}

planora_plugin::export!(Leer);

#[test]
fn wit_nennt_den_vertrag() {
    assert!(WIT.starts_with(&format!("package planora:plugin@{CONTRACT_VERSION};")));
}

#[test]
fn vorgaben_der_exporte() {
    let mut p = Leer;
    assert!(p.tree().is_empty());
    assert!(p.tooltip("w".into(), 1).is_none());
}

#[test]
fn huelle_reicht_exporte_an_die_instanz_weiter() {
    let reg = <Huelle<Leer> as Guest>::init(HostInfo {
        api_version: "1.0".into(),
        program_version: "x".into(),
        language: "de".into(),
        theme: planora_plugin::types::Theme::Light,
        unit: planora_plugin::types::LengthUnit::Mm,
        decimal: ",".into(),
        settings: Vec::new(),
    })
    .unwrap();
    assert!(reg.commands.is_empty());
    assert!(<Huelle<Leer> as Guest>::tree().is_empty());
    let fehler = <Huelle<Leer> as Guest>::run_job("x".into(), Vec::new()).unwrap_err();
    assert!(fehler.starts_with("unsupported: "));
    let fehler = <Huelle<Leer> as Guest>::section_upgrade(1, Vec::new()).unwrap_err();
    assert!(fehler.starts_with("unsupported: "));
}
