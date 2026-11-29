//! Die Bindungen zum Vertrag `planora:plugin@0.6.0`, erzeugt aus
//! `sdk/planora-plugin/wit/plugin.wit` (die einzige Fassung).

/// Vertrag 0.6.
pub mod v0_6 {
    wasmtime::component::bindgen!({
        path: "../../sdk/planora-plugin/wit",
        world: "plugin",
        additional_derives: [PartialEq],
    });
}
