//! Die Bindungen zu den Verträgen `planora:plugin@0.2.0`, `planora:plugin@0.3.0` und
//! `planora:plugin@0.4.0`, erzeugt aus `planora-plugin-api/wit/plugin.wit`,
//! `planora-plugin-api/wit-0.3/plugin.wit` bzw. `planora-plugin-api/wit-0.4/plugin.wit`.
//!
//! Jede Welt hat eigene Rust-Typen; die Laufzeit arbeitet mit den 0.4-Typen und wandelt die
//! 0.3-Werte über `compat_0_3`, die 0.2-Werte über `compat` (0.2 → 0.3) und dann `compat_0_3`.

/// Vertrag 0.2 (unverändert seit Plug-ins Etappe 2).
pub mod v0_2 {
    wasmtime::component::bindgen!({
        path: "../planora-plugin-api/wit",
        world: "plugin",
        additional_derives: [PartialEq],
    });
}

/// Vertrag 0.3 (0.2 plus Arbeitsbereiche, Zeichenfläche und Dialog-Vorschau; unverändert seit
/// Plug-ins Etappe 3).
pub mod v0_3 {
    wasmtime::component::bindgen!({
        path: "../planora-plugin-api/wit-0.3",
        world: "plugin",
        additional_derives: [PartialEq],
    });
}

/// Vertrag 0.4 (0.3 plus Plätze, Kontextmenü, Tooltips, Statuszeile, Einstellungen,
/// Zwischenablage und Umgebung).
pub mod v0_4 {
    wasmtime::component::bindgen!({
        path: "../planora-plugin-api/wit-0.4",
        world: "plugin",
        additional_derives: [PartialEq],
    });
}
