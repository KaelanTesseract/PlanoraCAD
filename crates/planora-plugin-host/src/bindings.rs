//! Die Bindungen zum Vertrag `planora:plugin@1.0.0`, erzeugt aus
//! `sdk/planora-plugin/wit/plugin.wit` (die einzige Fassung).

/// Vertrag 1.0.
pub mod v1 {
    wasmtime::component::bindgen!({
        path: "../../sdk/planora-plugin/wit",
        world: "plugin",
        additional_derives: [PartialEq],
    });
}
