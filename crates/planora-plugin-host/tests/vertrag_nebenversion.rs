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

// ---------------------------------------------------------------------------------------------
// Ein echtes 1.0-Plug-in im Programm 1.1.

/// Was der Fake-Host vom 1.0-Plug-in mitschreibt.
#[derive(Default)]
struct Mitschrift {
    dialoge: Vec<planora_plugin_host::runtime::Dialog>,
    /// `bodies.insert`: Name und ob die Anleitung eine Extrusion ist.
    eingefuegt: Vec<(String, bool)>,
    /// `bodies.insert-compound`: Schlüssel der Schritte, wie sie beim Programm ankommen.
    verbund: Vec<Vec<String>>,
    commits: usize,
}

#[derive(Clone, Default)]
struct Fake(std::sync::Arc<std::sync::Mutex<Mitschrift>>);

impl planora_plugin_host::runtime::HostCalls for Fake {
    fn log(&mut self, _level: planora_plugin_host::runtime::Level, _text: &str) {}
    fn message(&mut self, _level: planora_plugin_host::runtime::Level, _text: &str) {}
    fn open_dialog(&mut self, d: planora_plugin_host::runtime::Dialog) -> Result<(), String> {
        self.0.lock().unwrap().dialoge.push(d);
        Ok(())
    }
    fn close_dialog(&mut self, _id: &str) {}
    fn request_right(&mut self, _r: planora_plugin_host::runtime::Right) -> u64 {
        1
    }
    fn right_granted(&self, _r: planora_plugin_host::runtime::Right) -> bool {
        true
    }
    fn net_get(&mut self, _url: &str) -> Result<u64, String> {
        Err("nein".into())
    }
    fn document_begin(&mut self, _k: &str, _t: Option<String>, _long: bool) -> Result<(), String> {
        Ok(())
    }
    fn document_set(&mut self, _s: planora_plugin_host::runtime::Section) -> Result<(), String> {
        Ok(())
    }
    fn document_commit(&mut self) -> Result<(), String> {
        self.0.lock().unwrap().commits += 1;
        Ok(())
    }
    fn bodies_check(&mut self, _params: usize, _bytes: usize) -> Result<(), String> {
        Ok(())
    }
    fn bodies_insert(
        &mut self,
        recipe: planora_plugin_host::runtime::BodyRecipe,
        props: planora_plugin_host::runtime::BodyProps,
        _params: Vec<u8>,
    ) -> Result<u64, String> {
        let extrusion = matches!(recipe, planora_plugin_host::runtime::BodyRecipe::Extrude(_));
        self.0
            .lock()
            .unwrap()
            .eingefuegt
            .push((props.name, extrusion));
        Ok(41)
    }
    fn bodies_own(&mut self) -> Result<Vec<planora_plugin_host::runtime::BodyInfo>, String> {
        Ok(Vec::new())
    }
    fn bodies_insert_compound(
        &mut self,
        recipe: planora_plugin_host::runtime::CompoundRecipe,
        _props: planora_plugin_host::runtime::BodyProps,
        _params: Vec<u8>,
    ) -> Result<u64, String> {
        use planora_plugin_host::runtime::CompoundStep;
        let keys = recipe
            .steps
            .iter()
            .map(|s| match s {
                CompoundStep::Shape(s) => s.key.clone(),
                CompoundStep::Fillet(b) | CompoundStep::Chamfer(b) => b.key.clone(),
            })
            .collect();
        self.0.lock().unwrap().verbund.push(keys);
        Ok(42)
    }
}

/// Der Host hebt `bodies.insert-compound` aus `test-faelle` (Vertrag 1.1) vollständig; eine
/// Anleitung mit 10 001 Schritten lehnt er schon beim Heben ab (`invalid-recipe`, ohne
/// „Schritt n“): Das Programm bekommt sie nie zu sehen, gebaut wird nichts.
#[test]
fn verbund_wird_gehoben_und_zu_viele_schritte_vor_dem_bau_abgelehnt() {
    use planora_plugin_host::package::Package;
    use planora_plugin_host::runtime::{CommandContext, Engine as Programm, HostInfo, PluginError};
    planora_i18n::set_global(planora_i18n::german());
    let daten = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/data");
    let p = Package::read(&std::fs::read(daten.join("test-faelle.pcplugin")).unwrap()).unwrap();
    assert_eq!(p.manifest.api, "1.1");
    let host = Fake::default();
    let mut inst = Programm::new()
        .unwrap()
        .instantiate(&p.manifest, &p.wasm, &p.languages, Box::new(host.clone()))
        .unwrap();
    inst.init(HostInfo {
        api_version: planora_plugin_api::API_VERSION.into(),
        program_version: "0.0.0".into(),
        language: "de".into(),
        theme: planora_plugin_host::runtime::Theme::Light,
        unit: planora_plugin_host::runtime::LengthUnit::Mm,
        decimal: ",".into(),
        settings: vec![],
    })
    .unwrap();
    let fall = |inst: &mut planora_plugin_host::runtime::Instance, n: u64| {
        inst.run_command_in(
            "koerper",
            &CommandContext {
                workspace: None,
                target: Some(n),
            },
        )
    };
    // Fall 25 `verbund`: Block und Tasche kommen gehoben an.
    fall(&mut inst, 25).unwrap();
    assert_eq!(
        host.0.lock().unwrap().verbund,
        vec![vec!["block".to_string(), "tasche".to_string()]]
    );
    // Fall 29 `verbund-zu-viele`: 10 001 Schritte.
    let Err(PluginError::Plugin(text)) = fall(&mut inst, 29) else {
        panic!("Fehler des Plug-ins erwartet");
    };
    assert_eq!(
        text,
        "invalid-recipe: Die Anleitung hat mehr als 10000 Schritte."
    );
    assert_eq!(
        host.0.lock().unwrap().verbund.len(),
        1,
        "nichts weitergereicht"
    );
}

/// Das eingefrorene Paket `beispiel-zahnrad-1-0.pcplugin` ist mit dem SDK 1.0 gebaut (Stand vor
/// Vertrag 1.1, Bytes an `beispiel-zahnrad-1-0.paket-sha256` gebunden). Es importiert nur
/// `@1.0.0` – auch `bodies`, das 1.1 um `insert-compound`/`replace-compound` erweitert – und
/// läuft im Programm 1.1 unverändert: laden, `init`, Befehl, Dialog, `bodies.insert` in einem
/// Schritt.
#[test]
fn plugin_1_0_laeuft_mit_programm_1_1() {
    use planora_plugin_host::package::Package;
    use planora_plugin_host::runtime::{CommandContext, DialogEvent, Engine as Programm, HostInfo};
    use sha2::{Digest, Sha256};
    let daten = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/data");
    let bytes = std::fs::read(daten.join("beispiel-zahnrad-1-0.pcplugin")).unwrap();
    let hash: String = Sha256::digest(&bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    let gespeichert =
        std::fs::read_to_string(daten.join("beispiel-zahnrad-1-0.paket-sha256")).unwrap();
    assert_eq!(hash, gespeichert.trim(), "das 1.0-Paket ist eingefroren");
    let p = Package::read(&bytes).unwrap();
    assert_eq!(p.manifest.api, "1.0");
    assert_eq!(planora_plugin_host::runtime::VERTRAG, "1.1.0");

    // Die Komponente importiert ausschließlich `planora:plugin/…@1.0.0`, darunter `bodies`.
    let mut config = Config::new();
    config.wasm_component_model(true);
    let engine = Engine::new(&config).unwrap();
    let component = Component::new(&engine, &p.wasm).unwrap();
    let importe: Vec<String> = component
        .component_type()
        .imports(&engine)
        .map(|(n, _)| n.to_string())
        .filter(|n| n.starts_with("planora:plugin/"))
        .collect();
    assert!(
        importe.contains(&"planora:plugin/bodies@1.0.0".to_string()),
        "{importe:?}"
    );
    assert!(importe.iter().all(|n| n.ends_with("@1.0.0")), "{importe:?}");

    let host = Fake::default();
    let mut inst = Programm::new()
        .unwrap()
        .instantiate(&p.manifest, &p.wasm, &p.languages, Box::new(host.clone()))
        .expect("1.0-Plug-in lädt im Programm 1.1");
    let reg = inst
        .init(HostInfo {
            api_version: planora_plugin_api::API_VERSION.into(),
            program_version: "0.0.0".into(),
            language: "de".into(),
            theme: planora_plugin_host::runtime::Theme::Light,
            unit: planora_plugin_host::runtime::LengthUnit::Mm,
            decimal: ",".into(),
            settings: vec![],
        })
        .unwrap();
    assert!(reg.commands.iter().any(|c| c.id == "zahnrad"));
    let ctx = CommandContext {
        workspace: None,
        target: None,
    };
    inst.run_command_in("zahnrad", &ctx).unwrap();
    let dialog = host.0.lock().unwrap().dialoge[0].clone();
    // OK ohne geänderte Felder: die Vorgaben (20 Zähne, Modul 2) in einem Schritt einfügen.
    inst.handle_dialog(&dialog.id, DialogEvent::Ok(vec![]))
        .unwrap();
    let m = host.0.lock().unwrap();
    assert_eq!(m.eingefuegt.len(), 1, "ein Körper über bodies.insert@1.0.0");
    assert!(m.eingefuegt[0].1, "als Extrusion");
    assert_eq!(m.commits, 1, "ein Schritt");
}
