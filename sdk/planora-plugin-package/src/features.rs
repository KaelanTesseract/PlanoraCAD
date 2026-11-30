//! Die Wasm-Erweiterungen, die das Programm beim Übersetzen eines Plug-ins annimmt, an einer
//! Stelle: `cargo planora check` prüft damit vor dem Packen, das Programm vergleicht sie in einem
//! Test mit dem, was `Component::new` seiner wasmtime-Engine wirklich nimmt (Etappe 7, Task 18,
//! `runtime::tests::host_features_gleich_wasmtime`).

pub use wasmparser::WasmFeatures;

/// Die Wasm-Erweiterungen, die der Host beim Übersetzen erlaubt: die Vorgabe von wasmtime
/// (`Config::features` mit Cranelift: WASM3 und wide-arithmetic) ohne die Teile, die der Host nicht
/// einbaut (Crate-Features `gc` und `threads` aus), mit Komponentenmodell, ohne dessen async-Teil.
pub const HOST_FEATURES: WasmFeatures = WasmFeatures::WASM3
    .union(WasmFeatures::WIDE_ARITHMETIC)
    .union(WasmFeatures::COMPONENT_MODEL)
    .difference(WasmFeatures::GC_TYPES)
    .difference(WasmFeatures::EXCEPTIONS)
    .difference(WasmFeatures::THREADS);

/// Prüft eine Komponente samt Kernmodulen mit den Erweiterungen `features` (für den Host
/// [`HOST_FEATURES`]); der Fehler ist die Meldung von `wasmparser` (englisch, nicht übersetzt).
pub fn validate(wasm: &[u8], features: WasmFeatures) -> Result<(), String> {
    wasmparser::Validator::new_with_features(features)
        .validate_all(wasm)
        .map(|_| ())
        .map_err(|e| e.message().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ohne_gc_threads_und_exceptions() {
        assert!(HOST_FEATURES.contains(WasmFeatures::COMPONENT_MODEL));
        assert!(HOST_FEATURES.contains(WasmFeatures::TAIL_CALL));
        assert!(!HOST_FEATURES.contains(WasmFeatures::GC_TYPES));
        assert!(!HOST_FEATURES.contains(WasmFeatures::THREADS));
        assert!(!HOST_FEATURES.contains(WasmFeatures::EXCEPTIONS));
        assert!(validate(b"kaputt", HOST_FEATURES).is_err());
    }
}
