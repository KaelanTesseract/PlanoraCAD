//! Nebenversion 1.x: Ein Plug-in, dessen Komponente `planora:plugin/…@1.0.0` importiert, muss in
//! einem Programm 1.1 laufen, das die Schnittstelle als `@1.1.0` bindet. Das hängt an der
//! semver-kompatiblen Namenssuche des wasmtime-Linkers; dieser Test hält das Verhalten fest.
//!
//! Dazu die Additionsregel (Ruling 41, `docs/plugins/entwickler.md`, Kopf von `plugin.wit`):
//! Ein neuer Fall in einem bestehenden Enum bindet nicht gegen eine 1.0-Komponente
//! (`neuer_enum_fall_bindet_nicht`). Ein Linker kann dieselbe Schnittstelle aber als `@1.0.0`
//! und als `@1.1.0` nebeneinander mit verschiedenen Signaturen definieren, und eine
//! 1.0.0-Komponente bindet dann an die 1.0.0-Fassung (`linker_kennt_beide_fassungen`): Der Host
//! kann 1.0-Plug-ins über eine eigene 1.0-Bindung weiter bedienen.

use wasmtime::component::{Component, Linker};
use wasmtime::{Config, Engine, Store};

/// Die Bytes einer kleinen Komponente, die eine Funktion von `log@<version>` importiert.
fn komponente_bytes(version: &str) -> Vec<u8> {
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
    bau.finish()
}

fn komponente(engine: &Engine, version: &str) -> Component {
    Component::new(engine, komponente_bytes(version)).unwrap()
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
    assert!(bindet("1.0.0", "1.1.0"), "Programm 1.1 lädt Plug-in 1.0");
}

#[test]
fn anderer_major_bindet_nicht() {
    assert!(!bindet("2.0.0", "1.1.0"), "anderer Major");
    assert!(!bindet("1.0.0", "2.0.0"), "Programm mit neuem Major");
}

#[test]
fn neuerer_minor_bindet_im_linker_trotzdem() {
    // wasmtime selbst sperrt "Plug-in neuer als Programm" nicht; das tut allein die Regel für
    // `api` im Manifest (`planora_plugin_package::api_supported`).
    assert!(bindet("1.1.0", "1.0.0"));
}

// ---------------------------------------------------------------------------------------------
// Additionsregel: geänderte Typen und zwei Fassungen in einem Linker (Ruling 41).

use wasmtime::component::{ComponentType, Lift, Lower};

/// `right` wie in 1.0: zwei Fälle.
// Die Fälle werden nur aus der Komponente gehoben, nie im Test gebaut.
#[allow(dead_code)]
#[derive(ComponentType, Lift, Lower, Clone, Copy, Debug)]
#[component(enum)]
#[repr(u8)]
enum Recht10 {
    #[component(name = "net")]
    Net,
    #[component(name = "fs-folder")]
    FsFolder,
}

/// `right` wie in einer gedachten 1.1 mit einem neuen Fall.
// Die Fälle werden nur aus der Komponente gehoben, nie im Test gebaut.
#[allow(dead_code)]
#[derive(ComponentType, Lift, Lower, Clone, Copy, Debug)]
#[component(enum)]
#[repr(u8)]
enum Recht11 {
    #[component(name = "net")]
    Net,
    #[component(name = "fs-folder")]
    FsFolder,
    #[component(name = "sidebar")]
    Sidebar,
}

/// Die Bytes einer Komponente, die `planora:plugin/rights@<version>` mit
/// `enum right { <faelle> }` und `ask: func(r: right)` importiert.
fn komponente_mit_enum(version: &str, faelle: &[&str]) -> Vec<u8> {
    use wasm_encoder::{
        Component as Bau, ComponentImportSection, ComponentTypeRef, ComponentTypeSection,
        ComponentValType, InstanceType, TypeBounds,
    };
    let mut instanz = InstanceType::new();
    // Typ 0: das Enum; Typ 1: sein Export `right`; Typ 2: die Funktion.
    instanz
        .ty()
        .defined_type()
        .enum_type(faelle.iter().copied());
    instanz.export("right", ComponentTypeRef::Type(TypeBounds::Eq(0)));
    instanz
        .ty()
        .function()
        .params([("r", ComponentValType::Type(1))])
        .result(None);
    instanz.export("ask", ComponentTypeRef::Func(2));
    let mut typen = ComponentTypeSection::new();
    typen.instance(&instanz);
    let mut importe = ComponentImportSection::new();
    importe.import(
        format!("planora:plugin/rights@{version}"),
        ComponentTypeRef::Instance(0),
    );
    let mut bau = Bau::new();
    bau.section(&typen).section(&importe);
    bau.finish()
}

fn engine() -> Engine {
    let mut config = Config::new();
    config.wasm_component_model(true);
    Engine::new(&config).unwrap()
}

/// Ein Linker mit `rights@1.0.0` (zwei Fälle, wenn `mit_1_0`) und `rights@1.1.0` (drei Fälle,
/// wenn `mit_1_1`).
fn rechte_linker(engine: &Engine, mit_1_0: bool, mit_1_1: bool) -> Linker<()> {
    let mut linker: Linker<()> = Linker::new(engine);
    if mit_1_0 {
        linker
            .instance("planora:plugin/rights@1.0.0")
            .unwrap()
            .func_wrap("ask", |_, (_r,): (Recht10,)| Ok(()))
            .unwrap();
    }
    if mit_1_1 {
        linker
            .instance("planora:plugin/rights@1.1.0")
            .unwrap()
            .func_wrap("ask", |_, (_r,): (Recht11,)| Ok(()))
            .unwrap();
    }
    linker
}

fn bindet_an(linker: &Linker<()>, engine: &Engine, bytes: &[u8]) -> Result<(), String> {
    let component = Component::new(engine, bytes).unwrap();
    let mut store = Store::new(engine, ());
    linker
        .instantiate(&mut store, &component)
        .map(|_| ())
        .map_err(|e| format!("{e:?}"))
}

const FAELLE_1_0: &[&str] = &["net", "fs-folder"];
const FAELLE_1_1: &[&str] = &["net", "fs-folder", "sidebar"];

/// Ein neuer Fall in einem bestehenden Enum bricht 1.0-Komponenten: Gegen einen Linker, der nur
/// die erweiterte Fassung kennt, bindet die 1.0-Komponente nicht (keine Untertypen im
/// Komponentenmodell). Darum dürfen bestehende Typen in 1.x nicht wachsen, es sei denn, der Host
/// behält eine eigene 1.0-Bindung.
#[test]
fn neuer_enum_fall_bindet_nicht() {
    let engine = engine();
    let nur_neu = rechte_linker(&engine, false, true);
    let alt = komponente_mit_enum("1.0.0", FAELLE_1_0);
    assert!(
        bindet_an(&nur_neu, &engine, &alt).is_err(),
        "1.0-Komponente gegen erweitertes Enum"
    );
    // Gleiche Fälle: bindet (Gegenprobe, dass nur der neue Fall stört).
    let mut gleich = rechte_linker(&engine, false, false);
    gleich
        .instance("planora:plugin/rights@1.1.0")
        .unwrap()
        .func_wrap("ask", |_, (_r,): (Recht10,)| Ok(()))
        .unwrap();
    bindet_an(&gleich, &engine, &alt).unwrap();
}

/// Ein Linker definiert `rights@1.0.0` und `rights@1.1.0` nebeneinander mit verschiedenen
/// Signaturen. Die 1.0.0-Komponente bindet an die 1.0.0-Fassung (mit der 1.1.0-Fassung täte
/// sie es nicht, siehe oben), die 1.1.0-Komponente an die 1.1.0-Fassung.
#[test]
fn linker_kennt_beide_fassungen() {
    let engine = engine();
    let beide = rechte_linker(&engine, true, true);
    let alt = komponente_mit_enum("1.0.0", FAELLE_1_0);
    let neu = komponente_mit_enum("1.1.0", FAELLE_1_1);
    bindet_an(&beide, &engine, &alt).unwrap();
    bindet_an(&beide, &engine, &neu).unwrap();
    // Gegenprobe: Die 1.1.0-Komponente passt nicht zur 1.0.0-Fassung allein.
    let nur_alt = rechte_linker(&engine, true, false);
    assert!(bindet_an(&nur_alt, &engine, &neu).is_err());
    // Und die 1.0.0-Komponente passt allein zur 1.0.0-Fassung.
    bindet_an(&nur_alt, &engine, &alt).unwrap();
}
