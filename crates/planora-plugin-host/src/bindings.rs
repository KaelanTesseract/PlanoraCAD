//! Die Bindungen zum Vertrag `planora:plugin@1.1.0`, erzeugt aus
//! `sdk/planora-plugin/wit/plugin.wit` (die einzige Fassung). 1.1 nimmt nur Typen und Funktionen
//! dazu: Komponenten, die `@1.0.0` importieren, binden unverändert dagegen.

/// Vertrag 1.x (heute 1.1).
pub mod v1 {
    wasmtime::component::bindgen!({
        path: "../../sdk/planora-plugin/wit",
        world: "plugin",
        additional_derives: [PartialEq],
    });
}
