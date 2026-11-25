//! Die Bindungen zu den Verträgen `planora:plugin@0.2.0` und `planora:plugin@0.3.0`, erzeugt aus
//! `planora-plugin-api/wit/plugin.wit` bzw. `planora-plugin-api/wit-0.3/plugin.wit`.
//!
//! Beide Welten haben eigene Rust-Typen; die Laufzeit arbeitet mit den 0.3-Typen und wandelt die
//! 0.2-Werte über `compat`.

/// Vertrag 0.2 (unverändert seit Plug-ins Etappe 2).
pub mod v0_2 {
    wasmtime::component::bindgen!({
        path: "../planora-plugin-api/wit",
        world: "plugin",
        additional_derives: [PartialEq],
    });
}

/// Vertrag 0.3 (0.2 plus Arbeitsbereiche, Zeichenfläche und Dialog-Vorschau).
pub mod v0_3 {
    wasmtime::component::bindgen!({
        path: "../planora-plugin-api/wit-0.3",
        world: "plugin",
        additional_derives: [PartialEq],
    });
}
