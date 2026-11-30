//! Nebenversion 1.x: Ein Plug-in, dessen Komponente `planora:plugin/â€¦@1.0.0` importiert, muss in
//! einem Programm 1.1 laufen, das die Schnittstelle als `@1.1.0` bindet. Das hÃ¤ngt an der
//! semver-kompatiblen Namenssuche des wasmtime-Linkers; dieser Test hÃ¤lt das Verhalten fest.

use wasmtime::component::{Component, Linker};
use wasmtime::{Config, Engine, Store};

/// Eine kleine Komponente, die eine Funktion von `log@<version>` importiert.
fn komponente(engine: &Engine, version: &str) -> Component {
    use wasm_encoder::{
        Component as Bau, ComponentImportSection, ComponentTypeRef, ComponentTypeSection,
        InstanceType,
    };
    let mut instanz = InstanceType::new();
    instanz
        .ty()
        .function()
        .params([] as [(&str, wasm_encoder::ComponentValType); 0])
        .result(None);
    instanz.export("ping", ComponentTypeRef::Func(0));
    let mut typen = ComponentTypeSection::new();
    typen.instance(&instanz);
    let mut importe = ComponentImportSection::new();
    importe.import(
        format!("planora:plugin/log@{version}"),
        ComponentTypeRef::Instance(0),
    );
    let mut bau = Bau::new();
    bau.section(&typen).section(&importe);
    Component::new(engine, bau.finish()).unwrap()
}

/// Versucht, `import_version` gegen einen Linker zu binden, der `linker_version` definiert.
fn bindet(import_version: &str, linker_version: &str) -> bool {
    let mut config = Config::new();
    config.wasm_component_model(true);
    let engine = Engine::new(&config).unwrap();
    let component = komponente(&engine, import_version);
    let mut linker: Linker<()> = Linker::new(&engine);
    linker
        .instance(&format!("planora:plugin/log@{linker_version}"))
        .unwrap()
        .func_wrap("ping", |_, ()| Ok(()))
        .unwrap();
    let mut store = Store::new(&engine, ());
    linker.instantiate(&mut store, &component).is_ok()
}

#[test]
fn import_1_0_0_laeuft_gegen_linker_1_1_0() {
    assert!(bindet("1.0.0", "1.0.0"), "gleiche Fassung");
    assert!(bindet("1.0.0", "1.1.0"), "Programm 1.1 lÃ¤dt Plug-in 1.0");
}

#[test]
fn anderer_major_bindet_nicht() {
    assert!(!bindet("2.0.0", "1.1.0"), "anderer Major");
    assert!(!bindet("1.0.0", "2.0.0"), "Programm mit neuem Major");
}

#[test]
fn neuerer_minor_bindet_im_linker_trotzdem() {
    // wasmtime selbst sperrt "Plug-in neuer als Programm" nicht; das tut allein die Regel fÃ¼r
    // `api` im Manifest (`planora_plugin_package::api_supported`).
    assert!(bindet("1.1.0", "1.0.0"));
}
