//! Test-Host, Teil 2: Modell (`model.*`), Körper (`bodies.*`) und Zeichenfläche (`canvas.*`).
#![cfg(feature = "test-host")]

use planora_plugin::draw::{self, Color, ColorRole, Element, Geometry, Style, Units};
use planora_plugin::test_host::TestHost;
use planora_plugin::types::{
    BodyProps, BodyRecipe, CanvasEvent, Command, CommandContext, ExtrudeDirection, ExtrudeRecipe,
    HostInfo, MenuItem, MenuKind, Placement, Profile, Registration, RevolveRecipe, Right, Segment,
    ToolEnd, Workspace,
};
use planora_plugin::{Plugin, Result, bodies, canvas, document, model};

const FLAECHE: &str = "flaeche";

fn ebene() -> Placement {
    Placement {
        origin: (0.0, 0.0, 0.0),
        x_dir: (1.0, 0.0, 0.0),
        normal: (0.0, 0.0, 1.0),
    }
}

fn quadrat(key: &str) -> Profile {
    Profile {
        outer: vec![
            Segment::Line((0.0, 0.0, 10.0, 0.0)),
            Segment::Line((10.0, 0.0, 10.0, 10.0)),
            Segment::Line((10.0, 10.0, 0.0, 10.0)),
            Segment::Line((0.0, 10.0, 0.0, 0.0)),
        ],
        holes: Vec::new(),
        key: key.to_string(),
    }
}

fn quader(depth: f64) -> BodyRecipe {
    BodyRecipe::Extrude(ExtrudeRecipe {
        plane: ebene(),
        profile: quadrat("p"),
        depth,
        direction: ExtrudeDirection::OneSide,
    })
}

fn drehung(angle: f64) -> BodyRecipe {
    BodyRecipe::Revolve(RevolveRecipe {
        plane: ebene(),
        profile: quadrat("p"),
        axis: (-1.0, 0.0, -1.0, 10.0),
        angle,
    })
}

fn name(n: &str) -> BodyProps {
    BodyProps {
        name: n.to_string(),
        color: None,
        folder: None,
        note: None,
    }
}

fn kurz<T>(r: Result<T>) -> String {
    r.map_or_else(|e| e, |_| "ok".to_string())
}

fn befehl(id: &str, workspace: Option<&str>) -> Command {
    Command {
        id: id.to_string(),
        label_key: id.to_string(),
        icon: None,
        shortcut: None,
        workspace: workspace.map(str::to_string),
        places: Vec::new(),
    }
}

/// Ein Plug-in, das je Befehl das Modell liest, Körper schreibt oder zeichnet. Das Ziel eines
/// Befehls steht in `target`, die Werte in `params`.
#[derive(Default)]
struct Modell {
    results: Vec<String>,
    /// Was `on-edit-body` sah.
    edits: Vec<(u64, Vec<u8>)>,
    /// Was `on-model` und `on-canvas` meldeten.
    events: Vec<String>,
    /// Was in `init` geschah.
    im_init: Vec<String>,
    eingefuegt: Option<u64>,
}

impl Plugin for Modell {
    fn init(&mut self, _info: HostInfo) -> Result<Registration> {
        self.im_init = vec![
            kurz(model::sketches()),
            kurz(bodies::insert(&quader(1.0), &name("k"), &[])),
            kurz(bodies::own()),
            kurz(canvas::upsert(FLAECHE, "a", &draw::Writer::new().finish())),
        ];
        Ok(Registration {
            commands: vec![
                befehl("einfuegen", None),
                befehl("ohne-schritt", None),
                befehl("ersetzen", None),
                befehl("gross", None),
                befehl("viele", None),
                befehl("messen", None),
                befehl("rezepte", None),
                befehl("lesen", None),
                befehl("zeichnen", Some(FLAECHE)),
                befehl("werkzeug", Some(FLAECHE)),
                befehl("menue", Some(FLAECHE)),
            ],
            workspaces: vec![Workspace {
                id: FLAECHE.to_string(),
                label_key: FLAECHE.to_string(),
                icon: None,
                toolbar: Vec::new(),
            }],
            settings: None,
        })
    }

    fn run_command_in(&mut self, id: String, ctx: CommandContext) -> Result<()> {
        let ziel = ctx.target.unwrap_or(0);
        match id.as_str() {
            "einfuegen" => {
                document::begin("einfuegen", &[])?;
                let r = bodies::insert(&quader(5.0), &name("Quader"), &[1, 2]);
                self.eingefuegt = r.as_ref().ok().copied();
                self.results.push(kurz(r));
                document::commit()?;
            }
            "ohne-schritt" => {
                self.results
                    .push(kurz(bodies::insert(&quader(5.0), &name("k"), &[])));
            }
            "ersetzen" => {
                document::begin("ersetzen", &[])?;
                let r = bodies::replace(ziel, &quader(2.0), &name("neu"), &[]);
                self.results.push(kurz(r));
                document::commit()?;
            }
            "gross" => {
                document::begin("gross", &[])?;
                let params = vec![0; 1 << 20];
                self.results
                    .push(kurz(bodies::insert(&quader(1.0), &name("k"), &params)));
                let params = vec![0; (1 << 20) + 1];
                self.results
                    .push(kurz(bodies::insert(&quader(1.0), &name("k"), &params)));
                document::rollback();
            }
            "viele" => {
                document::begin("viele", &[])?;
                for _ in 0..1001 {
                    let r = bodies::insert(&quader(1.0), &name("k"), &[]);
                    if r.is_err() {
                        self.results.push(kurz(r));
                    }
                }
                document::rollback();
            }
            "messen" => {
                let andere = u64::from(ctx.workspace.is_some());
                self.results.push(
                    model::distance(ziel, ziel + 1 + andere).map_or_else(|e| e, |v| v.to_string()),
                );
                self.results.push(
                    model::interference(ziel, ziel + 1).map_or_else(|e| e, |v| v.to_string()),
                );
                model::highlight(&[ziel, 999]);
            }
            "rezepte" => {
                document::begin("rezepte", &[])?;
                let mut leer = name(" ");
                leer.note = None;
                for (r, p) in [
                    (quader(0.0), name("k")),
                    (quader(f64::NAN), name("k")),
                    (drehung(400.0), name("k")),
                    (drehung(180.0), name("k")), // Teilwinkel geht jetzt
                    (drehung(360.0), name("k")),
                    (quader(1.0), leer),
                    (quader(1.0), name(&"x".repeat(201))),
                ] {
                    self.results.push(kurz(bodies::insert(&r, &p, &[])));
                }
                document::rollback();
            }
            "lesen" => {
                let skizzen = model::sketches()?;
                self.results.push(format!("{}", skizzen.len()));
                let s = skizzen[0].id;
                self.results.push(format!("{}", model::profiles(s)?.len()));
                let p = model::profile(s, "zwei")?;
                self.results.push(format!("{:?}", p.map(|p| p.key)));
                self.results
                    .push(format!("{:?}", model::profile(s, "weg")?.map(|p| p.key)));
                self.results.push(kurz(model::profiles(999)));
                self.results.push(format!("{}", model::bodies()?.len()));
            }
            "zeichnen" => {
                let e = element(7);
                let mut w = draw::Writer::new();
                w.push(&e);
                canvas::upsert(FLAECHE, "a", &w.finish())?;
                // Dieselbe Kennung in einer anderen Ebene geht nicht.
                let mut w = draw::Writer::new();
                w.push(&e);
                self.results
                    .push(kurz(canvas::upsert(FLAECHE, "b", &w.finish())));
                self.results.push(kurz(canvas::upsert(
                    "fremd",
                    "a",
                    &draw::Writer::new().finish(),
                )));
                self.results
                    .push(kurz(canvas::upsert(FLAECHE, "a", &[1, 2, 3])));
                self.results.push(kurz(canvas::set_grid(FLAECHE, 0.0)));
                canvas::set_cursor_hint("hinweis");
            }
            "werkzeug" => canvas::begin_tool(FLAECHE)?,
            _ => {}
        }
        Ok(())
    }

    fn on_edit_body(&mut self, body: u64, params: Vec<u8>) -> Result<()> {
        self.edits.push((body, params));
        Ok(())
    }

    fn on_model(&mut self, changed: Vec<u64>) {
        self.events.push(format!("model {changed:?}"));
    }

    fn on_canvas(&mut self, _workspace: String, e: CanvasEvent) -> Result<()> {
        let text = match e {
            CanvasEvent::ToolEnded(ToolEnd::Escape) => "tool-ended escape",
            CanvasEvent::ToolEnded(_) => "tool-ended",
            CanvasEvent::Escape => "escape",
            _ => "anderes",
        };
        self.events.push(text.to_string());
        Ok(())
    }

    fn context_menu(&mut self, _w: String, _at: (f64, f64), ids: Vec<u64>) -> Vec<MenuItem> {
        let item = |level, kind| MenuItem { level, kind };
        vec![
            item(0, MenuKind::Separator),
            item(0, MenuKind::Command("zeichnen".into())),
            item(0, MenuKind::Command("unbekannt".into())),
            item(0, MenuKind::Submenu("leer".into())),
            item(0, MenuKind::Separator),
            item(0, MenuKind::Command(format!("{}", ids.len()))),
        ]
    }

    fn tooltip(&mut self, _w: String, id: u64) -> Option<String> {
        match id {
            1 => Some(String::new()),
            2 => Some("ä".repeat(1000)),
            _ => Some("kurz".into()),
        }
    }
}

fn element(id: u64) -> Element {
    Element {
        id,
        style: Style {
            color: Color::Role(ColorRole::Foreground),
            width: 1.0,
            width_units: Units::Screen,
            dashed: false,
            fill: None,
        },
        geometry: Geometry::Line {
            a: [0.0, 0.0],
            b: [1.0, 1.0],
        },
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
    host.start(Modell::default()).unwrap();
    host
}

fn p(host: &TestHost) -> &Modell {
    host.plugin::<Modell>().unwrap()
}

fn recht_fehlt(e: &str, recht: &str) -> bool {
    e == format!("Das Recht „{recht}“ ist nicht erteilt")
        || e == format!("The right “{recht}” is not granted")
}

#[test]
fn einfuegen_braucht_recht_und_schritt() {
    let mut host = gestartet();
    host.run_command("einfuegen", ctx(None)).unwrap();
    assert!(
        recht_fehlt(&p(&host).results[0], "model-write"),
        "{:?}",
        p(&host).results
    );
    host.grant(Right::ModelWrite);
    host.run_command("ohne-schritt", ctx(None)).unwrap();
    assert_eq!(p(&host).results[1], "no-transaction");
    host.run_command("einfuegen", ctx(None)).unwrap();
    assert_eq!(p(&host).results[2], "ok");
    let id = p(&host).eingefuegt.unwrap();
    // Mit `commit` steht der Körper im Modell, Rückgängig nimmt ihn wieder heraus.
    let k = host.bodies();
    assert_eq!(k.len(), 1);
    assert_eq!((k[0].id, k[0].owner.as_deref()), (id, Some("test.plugin")));
    assert_eq!(k[0].props.name, "Quader");
    assert_eq!(host.undo_labels(), vec!["einfuegen".to_string()]);
    assert!(host.undo());
    assert!(host.bodies().is_empty());
}

#[test]
fn fremder_koerper_ist_not_owner() {
    let mut host = gestartet();
    host.grant(Right::ModelWrite);
    let fremd = host.add_body(Some("x.y"), "fremd");
    let nutzer = host.add_body(None, "vom Nutzer");
    let eigen = host.add_body(Some("test.plugin"), "eigen");
    host.run_command("ersetzen", ctx(Some(fremd))).unwrap();
    host.run_command("ersetzen", ctx(Some(nutzer))).unwrap();
    host.run_command("ersetzen", ctx(Some(eigen))).unwrap();
    assert_eq!(
        p(&host).results,
        vec![
            "not-owner".to_string(),
            "unknown-body".to_string(),
            "ok".to_string()
        ]
    );
    let k = host.bodies();
    assert_eq!(k.iter().find(|b| b.id == eigen).unwrap().props.name, "neu");
}

#[test]
fn params_zu_gross() {
    let mut host = gestartet();
    host.grant(Right::ModelWrite);
    host.run_command("gross", ctx(None)).unwrap();
    assert_eq!(
        p(&host).results,
        vec!["ok".to_string(), "params-too-large".to_string()]
    );
}

#[test]
fn mehr_als_max_body_ops() {
    let mut host = gestartet();
    host.grant(Right::ModelWrite);
    host.run_command("viele", ctx(None)).unwrap();
    // 1000 Änderungen je Schritt; die 1001. scheitert.
    assert_eq!(p(&host).results, vec!["too-many-bodies".to_string()]);
}

#[test]
fn rezepte_wie_im_programm() {
    let mut host = gestartet();
    host.grant(Right::ModelWrite);
    host.run_command("rezepte", ctx(None)).unwrap();
    let r = &p(&host).results;
    let kennungen: Vec<&str> = r.iter().map(|e| e.split(':').next().unwrap()).collect();
    assert_eq!(
        kennungen,
        vec![
            "invalid-recipe",
            "invalid-recipe",
            "invalid-recipe",
            "ok",
            "ok",
            "invalid-recipe",
            "invalid-recipe"
        ],
        "{r:?}"
    );
}

#[test]
fn abstand_vom_test_gesetzt() {
    let mut host = gestartet();
    let a = host.add_body(None, "a");
    let b = host.add_body(None, "b");
    // Ein dritter Körper ohne gesetzte Werte.
    host.add_body(None, "c");
    // Ohne `model-read`: Fehler; `highlight` tut nichts.
    host.run_command("messen", ctx(Some(a))).unwrap();
    assert!(recht_fehlt(&p(&host).results[0], "model-read"));
    assert!(host.highlighted().is_empty());
    host.grant(Right::ModelRead);
    host.set_distance(b, a, 3.5);
    host.set_interference(a, b, 2.0);
    host.run_command("messen", ctx(Some(a))).unwrap();
    assert_eq!(p(&host).results[2], "3.5");
    assert_eq!(p(&host).results[3], "2");
    // Unbekannte Kennungen fallen beim Hervorheben weg.
    assert_eq!(host.highlighted(), &[a]);
    // Ungesetzt: `unsupported`.
    host.run_command(
        "messen",
        CommandContext {
            workspace: Some("andere".into()),
            target: Some(a),
        },
    )
    .unwrap();
    assert!(
        p(&host).results[4].starts_with("unsupported: "),
        "{:?}",
        p(&host).results
    );
}

/// Ein abgebrochener Aufruf von `distance` und `interference` trägt die feste Kennung
/// `cancelled` (wie im Programm bei der harten Frist).
#[test]
fn test_host_abbruch_ist_cancelled() {
    let mut host = gestartet();
    let a = host.add_body(None, "a");
    let b = host.add_body(None, "b");
    host.grant(Right::ModelRead);
    host.set_distance(a, b, 3.5);
    host.set_interference(a, b, 2.0);
    host.cancel_model_calls(true);
    host.run_command("messen", ctx(Some(a))).unwrap();
    let r = &p(&host).results;
    assert!(r[0].starts_with("cancelled: "), "{r:?}");
    assert!(r[1].starts_with("cancelled: "), "{r:?}");
    // Zurückgenommen: die gesetzten Werte gelten wieder.
    host.cancel_model_calls(false);
    host.run_command("messen", ctx(Some(a))).unwrap();
    assert_eq!(p(&host).results[2], "3.5");
}

#[test]
fn modell_lesen() {
    let mut host = gestartet();
    host.grant(Right::ModelRead);
    let s = host.add_sketch("Skizze", ebene());
    assert_eq!(host.add_profile(s, quadrat("eins")), 0);
    assert_eq!(host.add_profile(s, quadrat("zwei")), 1);
    host.add_body(None, "k");
    host.run_command("lesen", ctx(None)).unwrap();
    let r = &p(&host).results;
    assert_eq!(&r[..4], &["1", "2", "Some(\"zwei\")", "None"]);
    assert!(
        r[4] == "Keine Skizze mit der Kennung 999 im aktiven Dokument"
            || r[4] == "No sketch with id 999 in the active document",
        "{}",
        r[4]
    );
    assert_eq!(r[5], "1");
    host.model_changed(&[s]);
    assert_eq!(p(&host).events, vec![format!("model [{s}]")]);
}

#[test]
fn doppelklick_gibt_params_zurueck() {
    let mut host = gestartet();
    host.grant(Right::ModelWrite);
    host.run_command("einfuegen", ctx(None)).unwrap();
    let id = p(&host).eingefuegt.unwrap();
    host.edit_body(id).unwrap();
    assert_eq!(p(&host).edits, vec![(id, vec![1, 2])]);
    // Ein fremder Körper lässt sich nicht bearbeiten.
    let fremd = host.add_body(Some("x.y"), "fremd");
    assert!(host.edit_body(fremd).unwrap_err().starts_with("TestHost: "));
}

#[test]
fn modell_koerper_und_flaeche_in_init_wie_im_programm() {
    let mut host = TestHost::new();
    host.grant(Right::ModelRead);
    host.grant(Right::ModelWrite);
    host.start(Modell::default()).unwrap();
    let r = &p(&host).im_init;
    // Feste Kennung `service-unavailable` mit dem Text des Programms dahinter.
    let dienst = |e: &str| {
        e == "service-unavailable: In dieser Programmversion nicht verfügbar."
            || e == "service-unavailable: Not available in this version of the program."
    };
    // Lesen: nach dem Recht fehlen die Dienste; Schreiben: kein Schritt (`begin` geht in `init`
    // nicht); Zeichnen: der Arbeitsbereich ist noch nicht angemeldet.
    assert!(dienst(&r[0]), "{r:?}");
    assert_eq!(r[1], "no-transaction");
    assert!(dienst(&r[2]), "{r:?}");
    assert!(
        r[3] == "Der Arbeitsbereich „flaeche“ ist nicht angemeldet"
            || r[3] == "The workspace “flaeche” is not registered",
        "{r:?}"
    );
}

#[test]
fn zeichenflaeche_speichert_elemente() {
    let mut host = gestartet();
    host.run_command("zeichnen", ctx(None)).unwrap();
    assert_eq!(host.canvas_layer(FLAECHE, "a"), vec![element(7)]);
    assert!(host.canvas_layer(FLAECHE, "b").is_empty());
    let r = &p(&host).results;
    assert!(
        r[0] == "Die Kennung 7 gehört schon einem Element in einer anderen Ebene"
            || r[0] == "The id 7 already belongs to an element in another layer",
        "{r:?}"
    );
    assert!(r[1].contains("fremd"), "{r:?}");
    assert!(
        r[2].starts_with("Ungültige Zeichenbefehle: ")
            || r[2].starts_with("Invalid drawing commands: "),
        "{r:?}"
    );
    assert!(
        r[3] == "Die Rasterweite muss eine Zahl größer als 0 sein"
            || r[3] == "The grid spacing must be a number greater than 0",
        "{r:?}"
    );
    assert_eq!(host.cursor_hint(), Some("hinweis"));
}

#[test]
fn werkzeug_endet_mit_tool_ended() {
    let mut host = gestartet();
    host.canvas_event(FLAECHE, CanvasEvent::Escape).unwrap();
    host.run_command("werkzeug", ctx(None)).unwrap();
    // Mit Werkzeug wird Esc zu `tool-ended(escape)`; danach läuft keins mehr.
    host.canvas_event(FLAECHE, CanvasEvent::Escape).unwrap();
    host.canvas_event(FLAECHE, CanvasEvent::Escape).unwrap();
    assert_eq!(
        p(&host).events,
        vec![
            "escape".to_string(),
            "tool-ended escape".to_string(),
            "escape".to_string()
        ]
    );
    assert!(host.canvas_event("fremd", CanvasEvent::Escape).is_err());
}

#[test]
fn kontextmenue_und_tooltip_geprueft() {
    let mut host = gestartet();
    let m = host.context_menu(FLAECHE, (0.0, 0.0), &[1, 2]).unwrap();
    // Unbekannte Befehle, leere Untermenüs und überzählige Trennlinien fallen weg.
    let kinds: Vec<String> = m
        .iter()
        .map(|i| match &i.kind {
            MenuKind::Command(c) => c.clone(),
            MenuKind::Separator => "-".to_string(),
            MenuKind::Submenu(s) => format!("> {s}"),
        })
        .collect();
    assert_eq!(kinds, vec!["zeichnen".to_string()]);
    assert_eq!(host.log().len(), 1);
    host.context_menu(FLAECHE, (0.0, 0.0), &[]).unwrap();
    assert_eq!(host.log().len(), 1);
    assert_eq!(host.tooltip(FLAECHE, 1).unwrap(), None);
    assert_eq!(host.tooltip(FLAECHE, 3).unwrap().as_deref(), Some("kurz"));
    let lang = host.tooltip(FLAECHE, 2).unwrap().unwrap();
    assert!(lang.len() <= 1024 && lang.ends_with('…'), "{}", lang.len());
}

#[test]
fn koerper_waehlen_prueft_den_koerper() {
    let mut host = gestartet();
    host.grant(Right::ModelRead);
    let e = host.pick_body("dialog", "feld", 42).unwrap_err();
    assert!(e.starts_with("TestHost: "), "{e}");
}

/// Ein Plug-in, das die Bauanleitungen aus `rezepte` in einem Schritt einfügt (Fixrunde 1:
/// Prüfungen genau wie im Programm, Werte knapp an den Grenzen).
#[derive(Default)]
struct Rezepte {
    rezepte: Vec<BodyRecipe>,
    results: Vec<String>,
}

impl Plugin for Rezepte {
    fn init(&mut self, _info: HostInfo) -> Result<Registration> {
        Ok(Registration {
            commands: vec![befehl("los", None), befehl("zeichnen", Some(FLAECHE))],
            workspaces: vec![Workspace {
                id: FLAECHE.to_string(),
                label_key: FLAECHE.to_string(),
                icon: None,
                toolbar: Vec::new(),
            }],
            settings: None,
        })
    }

    fn run_command_in(&mut self, id: String, _ctx: CommandContext) -> Result<()> {
        if id == "zeichnen" {
            let leer = draw::Writer::new().finish();
            let lang = "e".repeat(257);
            self.results = vec![
                kurz(canvas::upsert(FLAECHE, &lang, &leer)),
                kurz(canvas::upsert(FLAECHE, &"e".repeat(256), &leer)),
                kurz(canvas::clear_layer(FLAECHE, &lang)),
                // Ein zu langer Arbeitsbereich ist unbekannt, noch vor den Bytes.
                kurz(canvas::upsert(&"w".repeat(257), "a", &[1, 2, 3])),
            ];
            return Ok(());
        }
        document::begin("los", &[])?;
        for r in std::mem::take(&mut self.rezepte) {
            self.results.push(kurz(bodies::insert(&r, &name("k"), &[])));
        }
        document::rollback();
        Ok(())
    }
}

/// `invalid-recipe: <Text>` mit dem Text auf Deutsch oder Englisch (nach Systemsprache).
fn rezept_text(e: &str, de: &str, en: &str) -> bool {
    e == format!("invalid-recipe: {de}") || e == format!("invalid-recipe: {en}")
}

fn rezepte_pruefen(rezepte: Vec<BodyRecipe>) -> Vec<String> {
    let mut host = TestHost::new();
    host.grant(Right::ModelWrite);
    host.start(Rezepte::default()).unwrap();
    host.plugin_mut::<Rezepte>().unwrap().rezepte = rezepte;
    host.run_command("los", ctx(None)).unwrap();
    host.plugin::<Rezepte>().unwrap().results.clone()
}

fn mit_profil(profile: Profile) -> BodyRecipe {
    BodyRecipe::Extrude(ExtrudeRecipe {
        plane: ebene(),
        profile,
        depth: 1.0,
        direction: ExtrudeDirection::OneSide,
    })
}

fn netz(points: Vec<(f32, f32, f32)>, indices: Vec<u32>, verschiebung: f64) -> BodyRecipe {
    BodyRecipe::Mesh(planora_plugin::types::MeshRecipe {
        points,
        indices,
        pose: planora_plugin::types::Pose {
            r0: (1.0, 0.0, 0.0, verschiebung),
            r1: (0.0, 1.0, 0.0, 0.0),
            r2: (0.0, 0.0, 1.0, 0.0),
        },
    })
}

#[test]
fn tiefe_und_achse_mit_der_toleranz_des_programms() {
    let achse = |laenge: f64| {
        BodyRecipe::Revolve(RevolveRecipe {
            plane: ebene(),
            profile: quadrat("p"),
            axis: (-1.0, 0.0, -1.0, laenge),
            angle: 360.0,
        })
    };
    let r = rezepte_pruefen(vec![quader(1e-6), quader(2e-6), achse(1e-6), achse(2e-6)]);
    assert!(
        rezept_text(
            &r[0],
            "Die Dicke 0.000001 ist ungültig, sie muss endlich und größer als null sein",
            "The thickness 0.000001 is invalid, it must be finite and greater than zero"
        ),
        "{r:?}"
    );
    assert_eq!(r[1], "ok");
    assert!(
        rezept_text(
            &r[2],
            "Die Drehachse ist zu kurz oder ungültig",
            "The revolve axis is too short or invalid"
        ),
        "{r:?}"
    );
    assert_eq!(r[3], "ok");
}

#[test]
fn wertebereich_hoechstens_2e9() {
    let mut weit = quadrat("p");
    weit.outer = vec![
        Segment::Line((0.0, 0.0, 2.1e9, 0.0)),
        Segment::Line((2.1e9, 0.0, 0.0, 0.0)),
    ];
    let mut versetzt = ebene();
    versetzt.origin = (2.0e9 + 1e3, 0.0, 0.0);
    let r = rezepte_pruefen(vec![
        quader(1.0e9 - 10.0),
        quader(2.0e9 + 1e3),
        mit_profil(weit),
        BodyRecipe::Extrude(ExtrudeRecipe {
            plane: versetzt,
            profile: quadrat("p"),
            depth: 1.0,
            direction: ExtrudeDirection::OneSide,
        }),
        netz(vec![(0.0, 0.0, 0.0); 3], vec![0, 1, 2], 2.0e9 + 1e3),
    ]);
    assert_eq!(r[0], "ok");
    for e in &r[1..] {
        assert!(
            rezept_text(
                e,
                "Eine Zahl der Bauanleitung liegt außerhalb des erlaubten Bereichs",
                "A number of the build recipe is outside the allowed range"
            ),
            "{r:?}"
        );
    }
}

#[test]
fn extrudierter_koerper_im_darstellbaren_bereich() {
    // Im Wertebereich der Anleitung (2e9), aber die Ecken lägen über 1e9.
    let r = rezepte_pruefen(vec![quader(1.0e9), quader(1.0e9 + 1.0)]);
    assert_eq!(r[0], "ok");
    assert!(
        rezept_text(
            &r[1],
            "Der Körper liegt außerhalb des darstellbaren Bereichs",
            "The body lies outside the representable range"
        ),
        "{r:?}"
    );
}

#[test]
fn profil_segmente_luecken_und_kontur() {
    let offen = |luecke: f64| {
        let mut p = quadrat("p");
        p.outer[1] = Segment::Line((10.0 + luecke, 0.0, 10.0, 10.0));
        p
    };
    let mut bogen = quadrat("p");
    bogen.outer[0] = Segment::Arc((5.0, 0.0, 0.0, 180.0, 0.0, true));
    let mut nicht_zu = quadrat("p");
    nicht_zu.outer.pop();
    let r = rezepte_pruefen(vec![
        mit_profil(offen(5e-7)),
        mit_profil(offen(2e-6)),
        mit_profil(bogen),
        mit_profil(nicht_zu),
        mit_profil(Profile {
            outer: Vec::new(),
            holes: Vec::new(),
            key: "p".into(),
        }),
    ]);
    assert_eq!(r[0], "ok");
    assert!(
        rezept_text(
            &r[1],
            "Zwischen zwei Segmenten des Profils ist eine Lücke",
            "There is a gap between two segments of the profile"
        ),
        "{r:?}"
    );
    let segment = |e: &str| {
        rezept_text(
            e,
            "Ein Segment des Profils ist ungültig (Radius, Punkte oder leere Schleife)",
            "A segment of the profile is invalid (radius, points or empty loop)",
        )
    };
    assert!(segment(&r[2]), "{r:?}");
    assert!(
        rezept_text(
            &r[3],
            "Die Kontur des Profils ist nicht geschlossen",
            "The contour of the profile is not closed"
        ),
        "{r:?}"
    );
    assert!(segment(&r[4]), "{r:?}");
}

#[test]
fn netz_wie_im_programm() {
    let dreieck = || vec![(0.0, 0.0, 0.0), (1.0, 0.0, 0.0), (0.0, 1.0, 0.0)];
    let r = rezepte_pruefen(vec![
        netz(dreieck(), vec![0, 1, 2], 0.0),
        netz(dreieck(), Vec::new(), 0.0),
        netz(dreieck(), vec![0, 1, 2, 0], 0.0),
        netz(dreieck(), vec![0, 1, 3], 0.0),
        // Im Wertebereich der Lage (2e9), aber ein Punkt landet über 1e9.
        netz(dreieck(), vec![0, 1, 2], 1e9),
        netz(dreieck(), vec![0, 1, 2], 1e9 - 1.0),
    ]);
    assert_eq!(r[0], "ok");
    assert!(
        rezept_text(
            &r[1],
            "Das Netz enthält keine Dreiecke",
            "The mesh contains no triangles"
        ),
        "{r:?}"
    );
    assert!(
        rezept_text(
            &r[2],
            "Die Zahl der Punktnummern ist kein Vielfaches von drei",
            "The number of point indices is not a multiple of three"
        ),
        "{r:?}"
    );
    assert!(
        rezept_text(
            &r[3],
            "Ein Dreieck verweist auf einen Punkt, den es nicht gibt",
            "A triangle refers to a point that does not exist"
        ),
        "{r:?}"
    );
    assert!(
        rezept_text(
            &r[4],
            "Der Netz-Körper liegt außerhalb des darstellbaren Bereichs",
            "The mesh body lies outside the representable range"
        ),
        "{r:?}"
    );
    assert_eq!(r[5], "ok");
}

#[test]
fn ebene_und_arbeitsbereich_hoechstens_256_bytes() {
    let mut host = TestHost::new();
    host.start(Rezepte::default()).unwrap();
    host.run_command("zeichnen", ctx(None)).unwrap();
    let r = &host.plugin::<Rezepte>().unwrap().results;
    let lang = |e: &str| {
        e == "Ein Text eines Befehls ist zu lang (höchstens 256 Bytes)"
            || e == "A text of a command is too long (at most 256 bytes)"
    };
    assert!(lang(&r[0]), "{r:?}");
    assert_eq!(r[1], "ok");
    assert!(lang(&r[2]), "{r:?}");
    assert!(
        r[3].starts_with("Der Arbeitsbereich „www") || r[3].starts_with("The workspace “www"),
        "{r:?}"
    );
}
