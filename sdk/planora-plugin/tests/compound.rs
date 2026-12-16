//! Verbund-Anleitung: Bauer und Test-Host (`bodies::insert_compound`/`replace_compound`).
//!
//! Ohne das Merkmal `kern` prüft der Test-Host nur den Aufbau (wie das Programm vor dem Bau);
//! mit `--features kern` baut er den Körper und setzt Volumen und Hülle.
#![cfg(feature = "test-host")]

use planora_plugin::test_host::TestHost;
use planora_plugin::types::{
    BlendStep, BodyProps, Command, CommandContext, CompoundRecipe, CompoundStep, Copies, EdgePick,
    ExtrudeDirection, FaceKind, FacePick, GridCopies, HostInfo, Placement, Profile, Registration,
    Right, Segment, Shape, StepOp,
};
use planora_plugin::{Compound, Plugin, Result, bodies, document};

fn xy(z: f64) -> Placement {
    Placement {
        origin: (0.0, 0.0, z),
        x_dir: (1.0, 0.0, 0.0),
        normal: (0.0, 0.0, 1.0),
    }
}

fn rechteck(x0: f64, y0: f64, x1: f64, y1: f64) -> Profile {
    Profile {
        outer: vec![
            Segment::Line((x0, y0, x1, y0)),
            Segment::Line((x1, y0, x1, y1)),
            Segment::Line((x1, y1, x0, y1)),
            Segment::Line((x0, y1, x0, y0)),
        ],
        holes: vec![],
        key: String::new(),
    }
}

/// Block `breite` × `breite` × 20 mit einer Tasche 15 tief von oben, `rand` mm vom Rand (der Fall
/// `verbund` aus `plugins/test-faelle`): Volumen `breite² · 20 − (breite − 2 rand)² · 15`.
fn block(breite: f64, rand: f64) -> Compound {
    let mut c = Compound::new();
    c.shape(
        "block",
        StepOp::New,
        Shape::extrude(xy(0.0), rechteck(0.0, 0.0, breite, breite), 20.0),
    )
    .shape(
        "tasche",
        StepOp::Cut,
        Shape::extrude(
            xy(20.0),
            rechteck(rand, rand, breite - rand, breite - rand),
            15.0,
        )
        .direction(ExtrudeDirection::Reverse),
    );
    c
}

fn name(n: &str) -> BodyProps {
    BodyProps {
        name: n.to_string(),
        color: None,
        folder: None,
        note: None,
    }
}

fn befehl(id: &str) -> Command {
    Command {
        id: id.to_string(),
        label_key: id.to_string(),
        icon: None,
        shortcut: None,
        workspace: None,
        places: Vec::new(),
    }
}

fn kurz<T>(r: Result<T>) -> String {
    r.map_or_else(|e| e, |_| "ok".to_string())
}

/// Volumen, Hülle (min, max) eines eigenen Körpers.
type Werte = (Option<f64>, (f64, f64, f64), (f64, f64, f64));

/// Ein Plug-in, das die Anleitungen aus `rezepte` einfügt (je Befehl) und die Ergebnisse sammelt.
#[derive(Default)]
struct Verbund {
    rezepte: Vec<CompoundRecipe>,
    results: Vec<String>,
    eingefuegt: Option<u64>,
    info: Vec<Werte>,
}

impl Plugin for Verbund {
    fn init(&mut self, _info: HostInfo) -> Result<Registration> {
        Ok(Registration {
            commands: ["pruefen", "einfuegen", "ersetzen", "info"]
                .iter()
                .map(|c| befehl(c))
                .collect(),
            workspaces: vec![],
            settings: None,
        })
    }

    fn run_command_in(&mut self, id: String, ctx: CommandContext) -> Result<()> {
        match id.as_str() {
            // Jede Anleitung einzeln einfügen und den Schritt verwerfen.
            "pruefen" => {
                document::begin("pruefen", &[])?;
                for r in std::mem::take(&mut self.rezepte) {
                    self.results
                        .push(kurz(bodies::insert_compound(&r, &name("k"), &[])));
                }
                document::rollback();
            }
            "einfuegen" => {
                document::begin("einfuegen", &[])?;
                let r = self.rezepte.remove(0);
                match bodies::insert_compound(&r, &name("Verbund"), b"p") {
                    Ok(id) => {
                        self.eingefuegt = Some(id);
                        document::commit()?;
                    }
                    Err(e) => {
                        self.results.push(e);
                        document::rollback();
                    }
                }
            }
            "ersetzen" => {
                document::begin("ersetzen", &[])?;
                let r = self.rezepte.remove(0);
                match bodies::replace_compound(ctx.target.unwrap_or(0), &r, &name("Neu"), b"q") {
                    Ok(()) => document::commit()?,
                    Err(e) => {
                        self.results.push(e);
                        document::rollback();
                    }
                }
            }
            "info" => {
                self.info = bodies::own()?
                    .iter()
                    .map(|b| (b.volume, b.min, b.max))
                    .collect();
            }
            _ => {}
        }
        Ok(())
    }
}

fn ctx(target: Option<u64>) -> CommandContext {
    CommandContext {
        workspace: None,
        target,
    }
}

fn gestartet() -> TestHost {
    let mut host = TestHost::new();
    host.grant(Right::ModelWrite);
    host.start(Verbund::default()).unwrap();
    host
}

/// Die Fehler der Anleitungen, je eine Anleitung einzeln eingefügt.
fn pruefen(rezepte: Vec<CompoundRecipe>) -> Vec<String> {
    let mut host = gestartet();
    host.plugin_mut::<Verbund>().unwrap().rezepte = rezepte;
    host.run_command("pruefen", ctx(None)).unwrap();
    host.plugin::<Verbund>().unwrap().results.clone()
}

fn eines(r: CompoundRecipe) -> String {
    pruefen(vec![r]).remove(0)
}

/// Zerlegt `invalid-recipe: Schritt n (key): Grund` (oder englisch `Step n (key): …`) in Kennung,
/// Schritt und Schlüssel; ohne Schritt ist nur die Kennung belegt.
fn zerlegt(e: &str) -> (String, Option<(usize, String)>) {
    let (kennung, rest) = e.split_once(": ").unwrap_or((e, ""));
    for vorsatz in ["Schritt ", "Step "] {
        if let Some(r) = rest.strip_prefix(vorsatz) {
            let (n, r) = r.split_once(" (").expect("Schlüssel in Klammern");
            let (key, _) = r.split_once("): ").expect("Grund nach dem Schlüssel");
            return (
                kennung.to_string(),
                Some((n.parse().unwrap(), key.to_string())),
            );
        }
    }
    (kennung.to_string(), None)
}

fn fehler(r: CompoundRecipe) -> (String, Option<(usize, String)>) {
    zerlegt(&eines(r))
}

fn mit(n: usize, key: &str) -> (String, Option<(usize, String)>) {
    ("invalid-recipe".to_string(), Some((n, key.to_string())))
}

fn ohne() -> (String, Option<(usize, String)>) {
    ("invalid-recipe".to_string(), None)
}

fn flaeche(key: &str, face: FaceKind) -> FacePick {
    FacePick {
        key: key.into(),
        instance: None,
        face,
    }
}

// ---------------------------------------------------------------------------------------------
// Bauer

#[test]
fn bauer_baut_schritte_in_der_reihenfolge() {
    let kante = EdgePick {
        a: flaeche("block", FaceKind::Top),
        b: flaeche("block", FaceKind::Side(1)),
    };
    let r = block(40.0, 5.0)
        .copies(Copies::Grid(GridCopies {
            count_1: 2,
            count_2: 3,
            step_1: 10.0,
            step_2: 12.0,
        }))
        .fillet("rund", std::slice::from_ref(&kante), 1.5)
        .chamfer("fase", std::slice::from_ref(&kante), 0.5)
        .build();
    let keys: Vec<&str> = r
        .steps
        .iter()
        .map(|s| match s {
            CompoundStep::Shape(s) => s.key.as_str(),
            CompoundStep::Fillet(b) | CompoundStep::Chamfer(b) => b.key.as_str(),
        })
        .collect();
    assert_eq!(keys, ["block", "tasche", "rund", "fase"]);
    // `copies` gilt für das zuletzt hinzugefügte Formteil: die Tasche, nicht den Block.
    let CompoundStep::Shape(block) = &r.steps[0] else {
        panic!()
    };
    let CompoundStep::Shape(tasche) = &r.steps[1] else {
        panic!()
    };
    assert!(matches!(block.copies, Copies::Once));
    assert!(matches!(tasche.copies, Copies::Grid(_)));
    assert!(matches!(
        &r.steps[2],
        CompoundStep::Fillet(BlendStep { size, .. }) if *size == 1.5
    ));
    assert!(matches!(
        &r.steps[3],
        CompoundStep::Chamfer(BlendStep { size, .. }) if *size == 0.5
    ));
}

#[test]
fn copies_gilt_auch_nach_verrunden_fuer_das_letzte_formteil() {
    let kante = EdgePick {
        a: flaeche("block", FaceKind::Top),
        b: flaeche("block", FaceKind::Side(1)),
    };
    let r = block(40.0, 5.0)
        .fillet("rund", &[kante], 1.0)
        .copies(Copies::At(vec![(1.0, 2.0, 3.0)]))
        .build();
    let CompoundStep::Shape(tasche) = &r.steps[1] else {
        panic!()
    };
    assert!(matches!(&tasche.copies, Copies::At(l) if l.len() == 1));
}

#[test]
#[should_panic(expected = "zuletzt hinzugefügte Formteil")]
fn copies_ohne_formteil_ist_ein_fehler() {
    Compound::new().copies(Copies::Once);
}

#[test]
fn shape_helfer_setzen_verjuengung_und_richtung() {
    let Shape::Extrude(e) = Shape::extrude(xy(0.0), rechteck(0.0, 0.0, 1.0, 1.0), 2.0)
        .taper(7.5)
        .direction(ExtrudeDirection::Symmetric)
    else {
        panic!()
    };
    assert_eq!((e.base.depth, e.taper), (2.0, 7.5));
    assert!(matches!(e.base.direction, ExtrudeDirection::Symmetric));
    // Bei einer Drehung ohne Wirkung.
    let d = Shape::revolve(
        xy(0.0),
        rechteck(1.0, 0.0, 2.0, 1.0),
        (0.0, 0.0, 0.0, 1.0),
        360.0,
    );
    assert!(matches!(d.clone().taper(5.0), Shape::Revolve(r) if r.angle == 360.0));
}

// ---------------------------------------------------------------------------------------------
// Aufbau: dieselben Kennungen, Schritte und Schlüssel wie das Programm

fn formteil(key: &str, op: StepOp) -> Shape {
    let _ = (key, op);
    Shape::extrude(xy(0.0), rechteck(0.0, 0.0, 10.0, 10.0), 5.0)
}

fn ein(key: &str, op: StepOp) -> Compound {
    let mut c = Compound::new();
    c.shape(key, op, formteil(key, op));
    c
}

#[test]
fn gueltiger_aufbau_wird_angenommen() {
    assert_eq!(eines(block(40.0, 5.0).build()), "ok");
}

#[test]
fn aufbaufehler_haben_die_kennung_des_programms() {
    // Jede Zeile: Anleitung → (Kennung, Schritt, Schlüssel) wie `check_structure`.
    assert_eq!(fehler(CompoundRecipe { steps: vec![] }), ohne());

    // Erster Schritt nicht „new“, später „new“, Verrunden zuerst.
    assert_eq!(fehler(ein("a", StepOp::Join).build()), mit(1, "a"));
    assert_eq!(
        fehler(
            ein("a", StepOp::New)
                .shape("b", StepOp::New, formteil("b", StepOp::New))
                .build()
        ),
        mit(2, "b")
    );
    let kante = EdgePick {
        a: flaeche("a", FaceKind::Top),
        b: flaeche("a", FaceKind::Bottom),
    };
    assert_eq!(
        fehler(Compound::new().fillet("r", &[kante], 1.0).build()),
        mit(1, "r")
    );
    // Schlüssel: leer, Großbuchstaben, 65 Zeichen, doppelt.
    assert_eq!(fehler(ein("", StepOp::New).build()), mit(1, ""));
    assert_eq!(fehler(ein("Block", StepOp::New).build()), mit(1, "Block"));
    let lang = "k".repeat(65);
    assert_eq!(fehler(ein(&lang, StepOp::New).build()), mit(1, &lang));
    assert_eq!(
        fehler(
            ein("a", StepOp::New)
                .shape("a", StepOp::Join, formteil("a", StepOp::Join))
                .build()
        ),
        mit(2, "a")
    );
    // Zahlen: Dicke, Verjüngung, Größe.
    let mut c = Compound::new();
    c.shape(
        "a",
        StepOp::New,
        Shape::extrude(xy(0.0), rechteck(0.0, 0.0, 1.0, 1.0), 0.0),
    );
    assert_eq!(fehler(c.build()), mit(1, "a"));
    let mut c = Compound::new();
    c.shape(
        "a",
        StepOp::New,
        Shape::extrude(xy(0.0), rechteck(0.0, 0.0, 1.0, 1.0), 1.0).taper(89.0),
    );
    assert_eq!(fehler(c.build()), mit(1, "a"));
    let kante = EdgePick {
        a: flaeche("a", FaceKind::Top),
        b: flaeche("a", FaceKind::Side(1)),
    };
    assert_eq!(
        fehler(
            ein("a", StepOp::New)
                .fillet("r", std::slice::from_ref(&kante), 0.0)
                .build()
        ),
        mit(2, "r")
    );
    assert_eq!(
        fehler(
            ein("a", StepOp::New)
                .chamfer("f", &[kante], f64::NAN)
                .build()
        ),
        // NaN liegt außerhalb des Zahlenbereichs: der Bereich kommt vor dem Aufbau.
        mit(2, "f")
    );
}

#[test]
fn kopien_aufbau_und_grenzen() {
    let gitter = |c1, c2, s1, s2| {
        Copies::Grid(GridCopies {
            count_1: c1,
            count_2: c2,
            step_1: s1,
            step_2: s2,
        })
    };
    for kopien in [
        gitter(0, 1, 1.0, 1.0),
        gitter(1, 1, 0.0, 1.0),
        gitter(1, 1, 1.0, -1.0),
        Copies::At(vec![]),
    ] {
        assert_eq!(
            fehler(ein("a", StepOp::New).copies(kopien).build()),
            mit(1, "a")
        );
    }
    // Zu viele Kopien über alle Schritte: ohne Schritt.
    assert_eq!(
        fehler(
            ein("a", StepOp::New)
                .copies(gitter(101, 100, 1.0, 1.0))
                .build()
        ),
        ohne()
    );
    // Zehntausend Kopien genau gehen durch (mit Kern würde der Test-Host sie auch bauen: zu
    // langsam für einen Test, darum nur im Aufbau).
    #[cfg(not(feature = "kern"))]
    assert_eq!(
        eines(
            ein("a", StepOp::New)
                .copies(gitter(100, 100, 1.0, 1.0))
                .build()
        ),
        "ok"
    );
}

#[test]
fn zu_viele_schritte_und_kanten_kommen_beim_heben() {
    let schritt = ein("a", StepOp::New).build().steps.remove(0);
    let r = CompoundRecipe {
        steps: vec![schritt; 10_001],
    };
    assert_eq!(fehler(r), ohne());
    let kante = EdgePick {
        a: flaeche("a", FaceKind::Top),
        b: flaeche("a", FaceKind::Bottom),
    };
    let kanten = vec![kante; 1001];
    let r = ein("a", StepOp::New).fillet("r", &kanten, 1.0).build();
    assert_eq!(fehler(r), mit(2, "r"));
}

#[test]
fn ebene_und_profil_kommen_vor_aufbaufehlern() {
    // Schritt 2 hat eine ungültige Ebene, Schritt 1 einen Aufbaufehler (Verknüpfung „join“).
    let mut schief = xy(0.0);
    schief.normal = (0.0, 0.0, 0.0);
    let mut c = Compound::new();
    c.shape("a", StepOp::Join, formteil("a", StepOp::Join))
        .shape(
            "b",
            StepOp::Join,
            Shape::extrude(schief, rechteck(0.0, 0.0, 1.0, 1.0), 1.0),
        );
    assert_eq!(fehler(c.build()), mit(2, "b"));
    // Lücke im Profil von Schritt 3 vor dem Aufbaufehler in Schritt 2.
    let mut luecke = rechteck(0.0, 0.0, 1.0, 1.0);
    luecke.outer[1] = Segment::Line((1.0, 5.0, 1.0, 1.0));
    let mut c = Compound::new();
    c.shape("a", StepOp::New, formteil("a", StepOp::New))
        .shape("b", StepOp::New, formteil("b", StepOp::New))
        .shape("c", StepOp::Join, Shape::extrude(xy(0.0), luecke, 1.0));
    assert_eq!(fehler(c.build()), mit(3, "c"));
}

#[test]
fn zahlenbereich_kommt_vor_dem_aufbau() {
    // Schritt 1 mit „join“ (Aufbaufehler), Schritt 2 mit Tiefe außerhalb des Bereichs.
    let mut c = Compound::new();
    c.shape("a", StepOp::Join, formteil("a", StepOp::Join))
        .shape(
            "b",
            StepOp::Join,
            Shape::extrude(xy(0.0), rechteck(0.0, 0.0, 1.0, 1.0), 3e9),
        );
    assert_eq!(fehler(c.build()), mit(2, "b"));
}

#[test]
fn offene_kontur_kommt_nach_dem_aufbau() {
    let mut offen = rechteck(0.0, 0.0, 1.0, 1.0);
    offen.outer.pop();
    // Schritt 2 offen, Schritt 3 mit Aufbaufehler (doppelter Schlüssel): der Aufbau kommt zuerst.
    let mut c = Compound::new();
    c.shape("a", StepOp::New, formteil("a", StepOp::New))
        .shape(
            "b",
            StepOp::Join,
            Shape::extrude(xy(0.0), offen.clone(), 1.0),
        )
        .shape("a", StepOp::Join, formteil("a", StepOp::Join));
    assert_eq!(fehler(c.build()), mit(3, "a"));
    // Ohne Aufbaufehler meldet die Kontur den Schritt.
    let mut c = Compound::new();
    c.shape("a", StepOp::New, formteil("a", StepOp::New)).shape(
        "b",
        StepOp::Join,
        Shape::extrude(xy(0.0), offen, 1.0),
    );
    assert_eq!(fehler(c.build()), mit(2, "b"));
}

#[test]
fn zu_viele_profilpunkte_ueber_alle_schritte() {
    // Je Formteil eine Polylinie: 600 000 Punkte beim Heben (unter der Grenze von einer Million),
    // aber nach dem Umbau in Linien (n − 1 Linien zu je zwei Punkten) 1,2 Millionen.
    let punkte: Vec<(f64, f64)> = (0..600_000)
        .map(|i| (f64::from(i), f64::from(i % 2)))
        .collect();
    let profil = Profile {
        outer: vec![Segment::Polyline(punkte)],
        holes: vec![],
        key: String::new(),
    };
    let mut c = Compound::new();
    c.shape("a", StepOp::New, Shape::extrude(xy(0.0), profil, 1.0));
    // Die Kontur ist offen, die Punktegrenze kommt aber vor der Prüfung der Konturen.
    let (kennung, schritt) = fehler(c.build());
    assert_eq!((kennung.as_str(), schritt), ("invalid-recipe", None));
}

#[test]
fn unbekannte_ziele_und_rechte_wie_bei_insert() {
    let mut host = TestHost::new();
    host.start(Verbund::default()).unwrap();
    host.plugin_mut::<Verbund>().unwrap().rezepte = vec![block(40.0, 5.0).build()];
    host.run_command("pruefen", ctx(None)).unwrap();
    // Ohne `model-write` endet schon der Schritt mit dem fehlenden Recht (Text je Sprache).
    let e = host.plugin::<Verbund>().unwrap().results[0].clone();
    assert!(e.contains("model-write"), "{e}");
    host.grant(Right::ModelWrite);
    host.plugin_mut::<Verbund>().unwrap().rezepte = vec![block(40.0, 5.0).build()];
    host.run_command("ersetzen", ctx(Some(99))).unwrap();
    let e = host.plugin::<Verbund>().unwrap().results[1].clone();
    assert_eq!(e, "unknown-body");
}

#[test]
fn einfuegen_legt_den_koerper_mit_nullhuelle_an() {
    let mut host = gestartet();
    host.plugin_mut::<Verbund>().unwrap().rezepte = vec![block(40.0, 5.0).build()];
    host.run_command("einfuegen", ctx(None)).unwrap();
    let id = host.plugin::<Verbund>().unwrap().eingefuegt.unwrap();
    let k = host.bodies();
    assert_eq!((k.len(), k[0].id), (1, id));
    assert_eq!(k[0].params, b"p");
    assert_eq!(k[0].compound.as_ref().unwrap().steps.len(), 2);
    // Rückgängig nimmt den Körper wieder heraus.
    assert!(host.undo());
    assert!(host.bodies().is_empty());
}

// ---------------------------------------------------------------------------------------------
// Ohne und mit Kern

#[cfg(not(feature = "kern"))]
mod ohne_kern {
    use super::*;

    #[test]
    fn nullhuelle_und_kein_volumen() {
        let mut host = gestartet();
        host.plugin_mut::<Verbund>().unwrap().rezepte = vec![block(40.0, 5.0).build()];
        host.run_command("einfuegen", ctx(None)).unwrap();
        host.run_command("info", ctx(None)).unwrap();
        assert_eq!(
            host.plugin::<Verbund>().unwrap().info,
            vec![(None, (0.0, 0.0, 0.0), (0.0, 0.0, 0.0))]
        );
    }

    #[test]
    fn bauerfehler_gibt_es_ohne_kern_nicht() {
        // Verrunden zwischen Deckel und Boden findet keine Kante; gebaut wird aber nicht.
        let kante = EdgePick {
            a: flaeche("block", FaceKind::Top),
            b: flaeche("block", FaceKind::Bottom),
        };
        let r = block(40.0, 5.0).fillet("rund", &[kante], 1.0).build();
        assert_eq!(eines(r), "ok");
    }
}

#[cfg(feature = "kern")]
mod mit_kern {
    use super::*;

    fn nahe(a: f64, b: f64) -> bool {
        (a - b).abs() <= 1e-6
    }

    fn info(host: &mut TestHost) -> Vec<Werte> {
        host.run_command("info", ctx(None)).unwrap();
        host.plugin::<Verbund>().unwrap().info.clone()
    }

    #[test]
    fn block_mit_tasche_hat_das_volumen_18500() {
        let mut host = gestartet();
        host.plugin_mut::<Verbund>().unwrap().rezepte = vec![block(40.0, 5.0).build()];
        host.run_command("einfuegen", ctx(None)).unwrap();
        let werte = info(&mut host);
        let (volumen, min, max) = werte[0];
        let v = volumen.expect("Volumen gesetzt");
        // 40 · 40 · 20 − 30 · 30 · 15.
        assert!(nahe(v, 18_500.0), "{v}");
        for (a, b) in [
            min.0,
            min.1,
            min.2,
            max.0 - 40.0,
            max.1 - 40.0,
            max.2 - 20.0,
        ]
        .iter()
        .zip([0.0; 6])
        {
            assert!(nahe(*a, b), "{min:?} {max:?}");
        }
    }

    #[test]
    fn ersetzen_setzt_volumen_und_huelle_neu() {
        let mut host = gestartet();
        host.plugin_mut::<Verbund>().unwrap().rezepte =
            vec![block(40.0, 5.0).build(), block(30.0, 5.0).build()];
        host.run_command("einfuegen", ctx(None)).unwrap();
        let id = host.plugin::<Verbund>().unwrap().eingefuegt.unwrap();
        host.run_command("ersetzen", ctx(Some(id))).unwrap();
        let werte = info(&mut host);
        // 30 · 30 · 20 − 20 · 20 · 15.
        assert!(nahe(werte[0].0.unwrap(), 12_000.0), "{werte:?}");
        assert!(nahe(werte[0].2.0, 30.0), "{werte:?}");
    }

    #[test]
    fn kopien_als_gitter_werden_mitgebaut() {
        let mut c = Compound::new();
        c.shape(
            "platte",
            StepOp::New,
            Shape::extrude(xy(0.0), rechteck(0.0, 0.0, 50.0, 50.0), 4.0),
        )
        .shape(
            "loch",
            StepOp::Cut,
            Shape::extrude(xy(4.0), rechteck(5.0, 5.0, 10.0, 10.0), 4.0)
                .direction(ExtrudeDirection::Reverse),
        )
        .copies(Copies::Grid(GridCopies {
            count_1: 3,
            count_2: 2,
            step_1: 15.0,
            step_2: 20.0,
        }));
        let mut host = gestartet();
        host.plugin_mut::<Verbund>().unwrap().rezepte = vec![c.build()];
        host.run_command("einfuegen", ctx(None)).unwrap();
        // 50 · 50 · 4 − 6 · 5 · 5 · 4.
        let v = info(&mut host)[0].0.unwrap();
        assert!(nahe(v, 10_000.0 - 600.0), "{v}");
    }

    /// Gesamtreview I1: Der Test-Host prüft Verrunden und Fase mit derselben Volumenprobe wie
    /// das Programm; eine gültige Rundung des Taschenbodens besteht sie und macht den Körper
    /// größer (Material in den konkaven Kanten).
    #[test]
    fn gueltige_rundung_besteht_die_volumenprobe() {
        let kante = EdgePick {
            a: flaeche("tasche", FaceKind::Bottom),
            b: flaeche("tasche", FaceKind::AllSides),
        };
        let r = block(40.0, 5.0).fillet("rund", &[kante], 2.0).build();
        let mut host = gestartet();
        host.plugin_mut::<Verbund>().unwrap().rezepte = vec![r];
        host.run_command("einfuegen", ctx(None)).unwrap();
        let v = info(&mut host)[0].0.expect("Volumen gesetzt");
        assert!(v > 18_500.0 && v < 18_700.0, "{v}");
    }

    #[test]
    fn baufehler_wie_im_programm() {
        // Verrunden zwischen Deckel und Boden: keine Kante, im Schritt 3.
        let kante = EdgePick {
            a: flaeche("block", FaceKind::Top),
            b: flaeche("block", FaceKind::Bottom),
        };
        let r = block(40.0, 5.0).fillet("rund", &[kante], 1.0).build();
        assert_eq!(fehler(r), mit(3, "rund"));
        // Verjüngung, die den Körper zum Punkt schrumpfen lässt: Fehler im Schritt 1.
        let mut c = Compound::new();
        c.shape(
            "spitze",
            StepOp::New,
            Shape::extrude(xy(0.0), rechteck(0.0, 0.0, 10.0, 10.0), 10.0).taper(-45.0),
        );
        let (kennung, schritt) = fehler(c.build());
        assert!(
            kennung == "invalid-recipe" || kennung == "unsupported",
            "{kennung}"
        );
        assert_eq!(schritt, Some((1, "spitze".to_string())));
        // Profil auf beiden Seiten der Achse lehnt der Kern ab: `unsupported` mit Schritt.
        let mut c = Compound::new();
        c.shape(
            "welle",
            StepOp::New,
            Shape::revolve(
                xy(0.0),
                rechteck(-1.0, 0.0, 2.0, 5.0),
                (0.0, 0.0, 0.0, 1.0),
                360.0,
            ),
        );
        assert_eq!(
            fehler(c.build()),
            ("unsupported".to_string(), Some((1, "welle".to_string())))
        );
    }

    #[test]
    fn grenzen_gleich_der_baufunktion() {
        let grenze = |n: &str| -> u64 {
            planora_plugin::limits::LIMITS
                .iter()
                .find(|(name, _)| *name == n)
                .map(|(_, v)| *v)
                .unwrap()
        };
        assert_eq!(grenze("compound-steps"), planora_compound::MAX_STEPS as u64);
        assert_eq!(
            grenze("compound-copies"),
            planora_compound::MAX_COPIES as u64
        );
        assert_eq!(
            grenze("compound-edge-picks"),
            planora_compound::MAX_EDGE_PICKS as u64
        );
        assert_eq!(
            grenze("compound-key-chars"),
            planora_compound::MAX_KEY_CHARS as u64
        );
        assert_eq!(grenze("taper-deg"), planora_compound::MAX_TAPER_DEG as u64);
    }
}
