//! Die Bindungen zum Vertrag `planora:plugin@0.5.0`, erzeugt aus
//! `planora-plugin-api/wit/plugin.wit` (die einzige Fassung).

/// Vertrag 0.5.
pub mod v0_5 {
    wasmtime::component::bindgen!({
        path: "../planora-plugin-api/wit",
        world: "plugin",
        additional_derives: [PartialEq],
    });
}
