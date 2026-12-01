//! Das Beispiel läuft ohne PlanoraCAD gegen den Test-Host des SDK: `cargo test` genügt.

use beispiel_hallo::Hallo;
use planora_plugin::test_host::TestHost;
use planora_plugin::types::{CommandContext, FieldValue, Level};

fn befehl() -> CommandContext {
    CommandContext {
        workspace: None,
        target: None,
    }
}

fn host() -> TestHost {
    let mut host = TestHost::new()
        .with_language("en")
        .with_texts("en", include_str!("../languages/en.ftl"));
    host.start(Hallo::default()).unwrap();
    host
}

#[test]
fn hallo_sagt_hallo() {
    let mut host = host();
    host.run_command("hallo", befehl()).unwrap();
    host.set_field("gruss", "name", FieldValue::Text("Welt".into()))
        .unwrap();
    host.press_ok("gruss").unwrap();
    let meldungen = host.messages();
    assert_eq!(meldungen.len(), 1, "{meldungen:?}");
    assert_eq!(meldungen[0].0, Level::Info);
    assert!(meldungen[0].1.contains("Hello, "), "{meldungen:?}");
    assert!(meldungen[0].1.contains("Welt"), "{meldungen:?}");
}
