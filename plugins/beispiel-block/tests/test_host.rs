//! Die Tests des Beispiel-Plug-ins `beispiel-block` mit dem Test-Host des SDK. Das Merkmal `kern`
//! (nur als Entwicklungs-Abhängigkeit, siehe `Cargo.toml`) lässt den Test-Host den Körper wirklich
//! bauen: `body-info.volume` stimmt dann mit der Formel überein. Das Volumen liest ein Plug-in
//! nur über `bodies::own()` in einem Aufruf des Test-Hosts; darum umhüllt der Test `Block` mit
//! `Messbar`, das einen zusätzlichen Befehl `volumen` hat.

use beispiel_block::Block;
use planora_plugin::test_host::TestHost;
use planora_plugin::types::{
    CommandContext, DialogEvent, FieldValue, HostInfo, Registration, Right,
};
use planora_plugin::{Plugin, bodies};

/// `Block` plus der Befehl `volumen`, der die Volumen der eigenen Körper merkt.
#[derive(Default)]
struct Messbar {
    block: Block,
    volumen: Vec<Option<f64>>,
}

impl Plugin for Messbar {
    fn init(&mut self, info: HostInfo) -> Result<Registration, String> {
        let mut r = self.block.init(info)?;
        let mut befehl = r.commands[0].clone();
        befehl.id = "volumen".into();
        r.commands.push(befehl);
        Ok(r)
    }

    fn run_command_in(&mut self, id: String, ctx: CommandContext) -> Result<(), String> {
        if id == "volumen" {
            self.volumen = bodies::own()?.iter().map(|b| b.volume).collect();
            return Ok(());
        }
        self.block.run_command_in(id, ctx)
    }

    fn handle_dialog(&mut self, id: String, event: DialogEvent) -> Result<(), String> {
        self.block.handle_dialog(id, event)
    }

    fn on_edit_body(&mut self, body: u64, params: Vec<u8>) -> Result<(), String> {
        self.block.on_edit_body(body, params)
    }
}

/// Die Volumen der eigenen Körper (aus `bodies::own`).
fn volumen(host: &mut TestHost) -> Vec<Option<f64>> {
    host.run_command("volumen", ohne_ziel()).unwrap();
    host.plugin::<Messbar>().unwrap().volumen.clone()
}

fn gestartet() -> TestHost {
    let mut host = TestHost::new()
        .with_plugin_id("planora.beispiel-block")
        .with_language("en")
        .with_texts("de", include_str!("../languages/de.ftl"))
        .with_texts("en", include_str!("../languages/en.ftl"));
    host.start(Messbar::default()).unwrap();
    host.grant(Right::ModelWrite);
    host
}

fn ohne_ziel() -> CommandContext {
    CommandContext {
        workspace: None,
        target: None,
    }
}

fn zahl(x: f64) -> FieldValue {
    FieldValue::Number((x, String::new()))
}

/// Dialog „Block“ öffnen, Felder setzen, „OK“.
fn einfuegen(host: &mut TestHost, felder: &[(&str, f64)]) {
    host.run_command("block", ohne_ziel()).unwrap();
    for (id, x) in felder {
        host.set_field("block", id, zahl(*x)).unwrap();
    }
    host.press_ok("block").unwrap();
}

#[test]
fn block_hat_das_volumen_der_formel() {
    let mut host = gestartet();
    einfuegen(
        &mut host,
        &[
            ("breite", 40.0),
            ("tiefe", 30.0),
            ("hoehe", 20.0),
            ("tasche", 15.0),
            ("loecher", 0.0),
            ("rundung", 0.0),
        ],
    );
    assert_eq!(host.bodies().len(), 1);
    let v = volumen(&mut host)[0].expect("Volumen (Merkmal kern)");
    // 40 · 30 · 20 − 32 · 22 · 15
    assert!((v - 13_440.0).abs() < 1e-3, "{v}");
}

#[test]
fn doppelklick_ersetzt_die_anleitung() {
    let mut host = gestartet();
    einfuegen(&mut host, &[("loecher", 0.0), ("rundung", 0.0)]);
    let id = host.bodies()[0].id;
    host.edit_body(id).unwrap();
    host.set_field("block", "hoehe", zahl(30.0)).unwrap();
    host.press_ok("block").unwrap();
    assert_eq!(host.bodies().len(), 1, "ersetzt, nicht neu");
    // Standardwerte 42 × 42, Tasche 15 tief: 42 · 42 · 30 − 34 · 34 · 15
    let soll = 42.0 * 42.0 * 30.0 - 34.0 * 34.0 * 15.0;
    let v = volumen(&mut host)[0].unwrap();
    assert!((v - soll).abs() < 1e-3, "{v} statt {soll}");
}

#[test]
fn ungueltige_taschentiefe_meldet_und_fuegt_nichts_ein() {
    let mut host = gestartet();
    einfuegen(&mut host, &[("hoehe", 20.0), ("tasche", 20.0)]);
    assert!(host.bodies().is_empty());
    let meldungen = host.messages();
    assert!(
        meldungen.iter().any(|(_, t)| t.contains("pocket depth")),
        "{meldungen:?}"
    );
}

#[test]
fn loecher_und_rundung_nehmen_material_weg() {
    let mut host = gestartet();
    einfuegen(
        &mut host,
        &[
            ("breite", 40.0),
            ("tiefe", 30.0),
            ("hoehe", 20.0),
            ("tasche", 15.0),
            ("loecher", 2.0),
            ("rundung", 2.0),
        ],
    );
    let pi = std::f64::consts::PI;
    // Zwei Löcher Ø 3 durch den 5 mm dicken Boden, vier senkrechte Kanten mit Radius 2 (je (1 − π/4) · r² · Höhe).
    let soll = 13_440.0 - 2.0 * pi * 1.5 * 1.5 * 5.0 - (4.0 - pi) * 2.0 * 2.0 * 20.0;
    let v = volumen(&mut host)[0].unwrap();
    assert!((v - soll).abs() < 0.5, "{v} statt {soll}");
}
