//! Test-Host, Teil 1: Oberfläche, Texte, Rechte, Einstellungen, Daten und die Treiber, mit denen
//! der Test wie ein Nutzer steuert (Befehl, Dialog, Körper wählen, Baum, Netz, Ordner).
#![cfg(feature = "test-host")]

use planora_plugin::test_host::TestHost;
use planora_plugin::types::{
    Area, ClipTarget, Command, CommandContext, Dialog, DialogEvent, Environment, Field, FieldKind,
    FieldValue, HostInfo, HttpResponse, LengthUnit, Level, PickKind, Picked, Registration,
    RequestId, RequestResult, Right, Status, StatusLevel, Theme, TreeEvent, TreeNode,
};
use planora_plugin::{Plugin, Result, clipboard, data, folder, log, net, rights, tr, ui};

/// Ein kleines Plug-in, das auf jeden Befehl etwas Bestimmtes tut.
#[derive(Default)]
struct Probe {
    /// Was `on-settings` meldete.
    settings: Vec<String>,
    /// Was `rights.granted(net)` ergab.
    net_granted: Option<bool>,
    /// Ergebnisse von `data`, `folder` und `clipboard` als Text (`Ok` oder der Fehler).
    results: Vec<String>,
    /// Was `on-result` brachte.
    answers: Vec<(RequestId, String)>,
    /// Die gewählten Werte aus `changed`.
    picked: Vec<(String, String)>,
    /// Was `on-tree` meldete.
    tree_events: Vec<(String, String)>,
    /// Was `on-environment`, `on-paste`, `on-copy`, `on-cut` und `on-shutdown` meldeten.
    events: Vec<String>,
}

/// Ist `e` der eigene Text des Test-Hosts auf Deutsch oder Englisch (nach Systemsprache)?
fn text_ist(e: &str, de: &str, en: &str) -> bool {
    e == de || e == en
}

fn kurz<T>(r: Result<T>) -> String {
    match r {
        Ok(_) => "ok".to_string(),
        Err(e) => e,
    }
}

/// Die Befehle des Test-Plug-ins (im Menü des Plug-ins).
fn befehle(ids: &[&str]) -> Vec<Command> {
    ids.iter()
        .map(|id| Command {
            id: (*id).to_string(),
            label_key: (*id).to_string(),
            icon: None,
            shortcut: None,
            workspace: None,
            places: Vec::new(),
        })
        .collect()
}

impl Plugin for Probe {
    fn init(&mut self, _info: HostInfo) -> Result<Registration> {
        Ok(Registration {
            commands: befehle(&[
                "hallo",
                "gruss",
                "recht",
                "daten",
                "fragen",
                "netz",
                "ordner",
                "kopieren",
                "fortschritt",
                "liste",
            ]),
            workspaces: Vec::new(),
            settings: None,
        })
    }

    fn run_command_in(&mut self, id: String, _ctx: CommandContext) -> Result<()> {
        match id.as_str() {
            "hallo" => ui::open_dialog(&Dialog {
                id: "hallo".into(),
                title_key: "hallo-titel".into(),
                fields: vec![
                    Field {
                        id: "name".into(),
                        label_key: "name".into(),
                        kind: FieldKind::Text("Welt".into()),
                    },
                    Field {
                        id: "koerper".into(),
                        label_key: "koerper".into(),
                        kind: FieldKind::Pick(PickKind::Body),
                    },
                ],
            }),
            "gruss" => {
                log::write(Level::Info, &tr!("a", n = "Welt"));
                Ok(())
            }
            "recht" => {
                self.net_granted = Some(rights::granted(Right::Net));
                Ok(())
            }
            "daten" => {
                let r = data::write(Area::Data, "klein.bin", &[1, 2, 3]);
                self.results.push(kurz(r));
                let r = data::write(Area::Cache, "gross.bin", &vec![0u8; 2 << 20]);
                self.results.push(kurz(r));
                Ok(())
            }
            "fragen" => {
                rights::request(Right::Net);
                Ok(())
            }
            "netz" => {
                net::get("https://example.org/a").map(|_| ())?;
                Ok(())
            }
            "ordner" => {
                self.results.push(match folder::read("ein.txt") {
                    Ok(b) => String::from_utf8_lossy(&b).into_owned(),
                    Err(e) => e,
                });
                let r = folder::write("aus.txt", b"raus");
                self.results.push(kurz(r));
                Ok(())
            }
            "kopieren" => {
                let r = clipboard::write_text("kopiert");
                self.results.push(kurz(r));
                Ok(())
            }
            "fortschritt" => {
                ui::progress("lauf", "lauf", Some(0.5));
                ui::progress("offen", "offen", None);
                ui::progress("fertig", "fertig", Some(1.0));
                ui::progress_done("fertig");
                ui::message(Level::Warning, "Achtung");
                Ok(())
            }
            "liste" => {
                let r = data::list(Area::Data, "");
                self.results.push(r.map_or_else(|e| e, |n| n.join(",")));
                Ok(())
            }
            other => Err(format!("unbekannt: {other}")),
        }
    }

    fn on_environment(&mut self, e: Environment) {
        self.events
            .push(format!("umgebung {} {}", e.language, tr!("a", n = "x")));
    }

    fn on_paste(&mut self, target: ClipTarget, text: String) -> Result<()> {
        let ziel = match target {
            ClipTarget::Canvas(w) | ClipTarget::Dialog(w) => w,
        };
        self.events.push(format!("einfuegen {ziel} {text}"));
        Ok(())
    }

    fn on_copy(&mut self, _target: ClipTarget) -> Result<()> {
        // Kopieren ist ein Aufruf des Nutzers: Die Zwischenablage geht.
        clipboard::write_text("kopie")?;
        self.events.push("kopieren".into());
        Ok(())
    }

    fn on_cut(&mut self, _target: ClipTarget) -> Result<()> {
        self.events.push("ausschneiden".into());
        Ok(())
    }

    fn on_shutdown(&mut self) {
        self.events.push("ende".into());
    }

    fn handle_dialog(&mut self, id: String, event: DialogEvent) -> Result<()> {
        match event {
            DialogEvent::Ok(_) if id == "hallo" => {
                ui::status(&Status {
                    level: StatusLevel::Success,
                    text_key: "status-fertig".into(),
                    args: Vec::new(),
                    expires: 0,
                    button: None,
                });
            }
            DialogEvent::Changed((field, FieldValue::Picked(Picked::Body(b)))) => {
                self.picked.push((field, b.to_string()));
            }
            _ => {}
        }
        Ok(())
    }

    fn on_result(&mut self, id: RequestId, result: RequestResult) {
        let text = match result {
            RequestResult::Granted => "granted".to_string(),
            RequestResult::Denied => "denied".to_string(),
            RequestResult::Http(r) => {
                format!("http {} {}", r.status, String::from_utf8_lossy(&r.body))
            }
            RequestResult::Failed(e) => format!("failed {e}"),
            RequestResult::File(h) => format!("file {h}"),
            RequestResult::Cancelled => "cancelled".to_string(),
        };
        self.answers.push((id, text));
    }

    fn on_settings(&mut self, changed: Vec<String>) {
        self.settings.extend(changed);
        // Einstellungen lesen nur: Die Zwischenablage gehört zu Aufrufen des Nutzers.
        let r = clipboard::write_text("nein");
        self.results.push(kurz(r));
        // Die Länge prüft das Programm vor dem Kopieren, also vor dem Aufruf des Nutzers.
        let r = clipboard::write_text(&"x".repeat((1 << 20) + 1));
        self.results.push(kurz(r));
    }

    fn tree(&mut self) -> Vec<TreeNode> {
        vec![TreeNode {
            id: "wurzel".into(),
            parent: None,
            label: "Wurzel".into(),
            icon: None,
            visible: Some(true),
            commands: vec!["zeigen".into()],
            tooltip: None,
        }]
    }

    fn on_tree(&mut self, node: String, e: TreeEvent) {
        let e = match e {
            TreeEvent::Select => "select".to_string(),
            TreeEvent::SetVisible(v) => format!("visible {v}"),
            TreeEvent::Command(c) => format!("command {c}"),
        };
        self.tree_events.push((node, e));
    }
}

fn gestartet() -> TestHost {
    let mut host = TestHost::new();
    host.start(Probe::default()).unwrap();
    host
}

fn ctx() -> CommandContext {
    CommandContext {
        workspace: None,
        target: None,
    }
}

fn probe(host: &TestHost) -> &Probe {
    host.plugin::<Probe>().unwrap()
}

#[test]
fn befehl_oeffnet_dialog_und_meldet_status() {
    let mut host = gestartet();
    host.run_command("hallo", ctx()).unwrap();
    assert_eq!(host.dialogs()[0].id, "hallo");
    assert!(host.status().is_none());
    host.dialog_event("hallo", DialogEvent::Ok(Vec::new()))
        .unwrap();
    assert_eq!(host.status().unwrap().text_key, "status-fertig");
    // OK schließt den Dialog wie im Programm.
    assert!(host.dialogs().is_empty());
}

#[test]
fn ok_schickt_die_werte_des_dialogs() {
    let mut host = gestartet();
    host.run_command("hallo", ctx()).unwrap();
    host.set_field("hallo", "name", FieldValue::Text("Ann".into()))
        .unwrap();
    host.press_ok("hallo").unwrap();
    assert_eq!(host.status().unwrap().text_key, "status-fertig");
    // Ein Dialog, der nicht offen ist, ist ein Fehler des Tests.
    assert!(host.press_ok("hallo").is_err());
}

#[test]
fn koerper_waehlen_braucht_model_read() {
    let mut host = gestartet();
    let k = host.add_body(None, "Würfel");
    host.run_command("hallo", ctx()).unwrap();
    assert!(host.pick_body("hallo", "koerper", k).is_err());
    host.grant(Right::ModelRead);
    host.pick_body("hallo", "koerper", k).unwrap();
    assert_eq!(probe(&host).picked, vec![("koerper".into(), k.to_string())]);
    // Das Textfeld ist kein Wahlfeld; einen unbekannten Körper gibt es nicht zu wählen.
    assert!(host.pick_body("hallo", "name", k).is_err());
    assert!(host.pick_body("hallo", "koerper", k + 1).is_err());
}

#[test]
fn tr_nimmt_texte_der_sprache() {
    let mut host = TestHost::new()
        .with_texts("de", "a = Hallo { $n }")
        .with_texts("en", "a = Hello { $n }")
        .with_language("de");
    host.start(Probe::default()).unwrap();
    host.run_command("gruss", ctx()).unwrap();
    assert_eq!(host.log()[0].1, "Hallo Welt");
}

#[test]
fn tr_faellt_auf_englisch_und_schluessel_zurueck() {
    let mut host = TestHost::new()
        .with_texts("en", "a = Hello { $n }")
        .with_language("de-AT");
    host.start(Probe::default()).unwrap();
    host.run_command("gruss", ctx()).unwrap();
    assert_eq!(host.log()[0].1, "Hello Welt");
    let mut host = gestartet();
    host.run_command("gruss", ctx()).unwrap();
    assert_eq!(host.log()[0].1, "a");
}

#[test]
fn verweigertes_recht() {
    let mut host = gestartet();
    host.deny(Right::Net);
    host.run_command("recht", ctx()).unwrap();
    assert_eq!(probe(&host).net_granted, Some(false));
    host.grant(Right::Net);
    host.run_command("recht", ctx()).unwrap();
    assert_eq!(probe(&host).net_granted, Some(true));
}

#[test]
fn nachfrage_wartet_auf_den_nutzer() {
    let mut host = gestartet();
    host.run_command("fragen", ctx()).unwrap();
    assert!(probe(&host).answers.is_empty());
    // Der Nutzer erlaubt: Das Ergebnis kommt über `on-result`.
    host.grant(Right::Net);
    assert_eq!(probe(&host).answers.len(), 1);
    assert_eq!(probe(&host).answers[0].1, "granted");
    // Schon entschieden: Die Antwort kommt nach dem Aufruf.
    host.run_command("fragen", ctx()).unwrap();
    assert_eq!(probe(&host).answers[1].1, "granted");
}

#[test]
fn einstellung_ruft_on_settings() {
    let mut host = gestartet();
    host.set_setting("modul", "2");
    assert_eq!(probe(&host).settings, vec!["modul".to_string()]);
    // Derselbe Wert ändert nichts.
    host.set_setting("modul", "2");
    assert_eq!(probe(&host).settings.len(), 1);
    // `on-settings` ist kein Aufruf des Nutzers: keine Zwischenablage.
    assert!(
        text_ist(
            &probe(&host).results[0],
            "Die Zwischenablage geht nur in Aufrufen, die der Nutzer auslöst",
            "The clipboard works only in calls the user triggers"
        ),
        "{:?}",
        probe(&host).results
    );
    assert!(
        text_ist(
            &probe(&host).results[1],
            "Der Text für die Zwischenablage ist zu groß (höchstens 1 MiB)",
            "The text for the clipboard is too large (1 MiB at most)"
        ),
        "{:?}",
        probe(&host).results
    );
}

#[test]
#[should_panic(expected = "TestHost")]
fn hoechstens_200_einstellungen() {
    let mut host = gestartet();
    for i in 0..=200 {
        host.set_setting(&format!("k{i}"), "1");
    }
}

#[test]
#[should_panic(expected = "TestHost")]
fn einstellungen_zusammen_hoechstens_64_kib() {
    let mut host = gestartet();
    let wert = "x".repeat(4 << 10);
    for i in 0..16 {
        host.set_setting(&format!("k{i}"), &wert);
    }
}

#[test]
fn datenliste_ohne_zwischendateien() {
    let mut host = gestartet();
    std::fs::write(host.data_dir().join("a.txt"), b"a").unwrap();
    std::fs::write(host.data_dir().join("b.txt.Planora-Part"), b"b").unwrap();
    std::fs::create_dir(host.data_dir().join("c")).unwrap();
    host.run_command("liste", ctx()).unwrap();
    assert_eq!(probe(&host).results, vec!["a.txt,c/".to_string()]);
}

#[test]
fn umgebung_zwischenablage_und_ende() {
    let mut host = gestartet().with_texts("de", "a = Hallo { $n }\n");
    // Dieselbe Umgebung meldet nichts.
    host.environment(Environment {
        theme: Theme::Light,
        unit: LengthUnit::Mm,
        decimal: ".".into(),
        language: "en".into(),
    });
    host.environment(Environment {
        theme: Theme::Dark,
        unit: LengthUnit::Mm,
        decimal: ",".into(),
        language: "de".into(),
    });
    host.paste(ClipTarget::Dialog("d".into()), "rein").unwrap();
    host.copy(ClipTarget::Canvas("w".into())).unwrap();
    host.cut(ClipTarget::Canvas("w".into())).unwrap();
    assert_eq!(host.clipboard(), Some("kopie"));
    assert!(
        host.paste(ClipTarget::Dialog("d".into()), &"x".repeat((1 << 20) + 1))
            .is_err()
    );
    host.shutdown();
    assert_eq!(
        probe(&host).events,
        vec![
            "umgebung de Hallo x".to_string(),
            "einfuegen d rein".to_string(),
            "kopieren".to_string(),
            "ausschneiden".to_string(),
            "ende".to_string(),
        ]
    );
}

#[test]
fn zwischenablage_nur_im_aufruf_des_nutzers() {
    let mut host = gestartet();
    host.run_command("kopieren", ctx()).unwrap();
    assert_eq!(probe(&host).results, vec!["ok".to_string()]);
    assert_eq!(host.clipboard(), Some("kopiert"));
}

#[test]
fn fortschritt_und_meldungen() {
    let mut host = gestartet();
    host.run_command("fortschritt", ctx()).unwrap();
    assert_eq!(host.progress("lauf"), Some(Some(0.5)));
    assert_eq!(host.progress("offen"), Some(None));
    assert_eq!(host.progress("fertig"), None);
    assert_eq!(host.messages()[0].1, "Achtung");
    assert!(matches!(host.messages()[0].0, Level::Warning));
}

#[test]
fn datenordner_ist_eigen_und_grenze_gilt() {
    let mut a = TestHost::new().with_data_mb(1);
    a.start(Probe::default()).unwrap();
    let b = TestHost::new();
    assert_ne!(a.data_dir(), b.data_dir());
    a.run_command("daten", ctx()).unwrap();
    let r = &probe(&a).results;
    assert_eq!(r[0], "ok");
    assert!(r[1].starts_with("data-full"), "{}", r[1]);
    assert_eq!(
        std::fs::read(a.data_dir().join("klein.bin")).unwrap(),
        [1, 2, 3]
    );
    let ordner = a.data_dir().to_path_buf();
    drop(a);
    assert!(!ordner.exists());
}

#[test]
fn netz_antwortet_wie_vorgegeben() {
    let mut host = gestartet();
    host.grant(Right::Net);
    host.answer_net(
        "https://example.org/a",
        Ok(HttpResponse {
            status: 200,
            body: b"hallo".to_vec(),
        }),
    );
    host.run_command("netz", ctx()).unwrap();
    assert_eq!(probe(&host).answers[0].1, "http 200 hallo");
}

#[test]
fn netz_wartet_auf_antwort_und_recht() {
    let mut host = gestartet();
    host.run_command("netz", ctx()).unwrap();
    assert!(probe(&host).answers.is_empty());
    host.grant(Right::Net);
    // Erlaubt, aber noch ohne Antwort: Die Anfrage wartet.
    assert!(probe(&host).answers.is_empty());
    host.answer_net("https://example.org/a", Err("weg".into()));
    assert_eq!(probe(&host).answers[0].1, "failed weg");
    // Verweigert: `denied`.
    let mut host = gestartet();
    host.deny(Right::Net);
    host.run_command("netz", ctx()).unwrap();
    assert_eq!(probe(&host).answers[0].1, "denied");
}

#[test]
fn freigegebener_ordner_braucht_recht() {
    let mut host = gestartet();
    host.run_command("ordner", ctx()).unwrap();
    // Lesen und Schreiben scheitern beide (die Schleife prüft nicht ins Leere).
    assert_eq!(probe(&host).results.len(), 2, "{:?}", probe(&host).results);
    for r in &probe(&host).results {
        assert!(
            text_ist(
                r,
                "Das Recht „fs-folder“ ist nicht erteilt",
                "The right “fs-folder” is not granted"
            ),
            "{r}"
        );
    }
    let mut host = gestartet();
    host.grant(Right::FsFolder);
    std::fs::write(host.folder_dir().join("ein.txt"), b"rein").unwrap();
    host.run_command("ordner", ctx()).unwrap();
    assert_eq!(
        probe(&host).results,
        vec!["rein".to_string(), "ok".to_string()]
    );
    assert_eq!(
        std::fs::read(host.folder_dir().join("aus.txt")).unwrap(),
        b"raus"
    );
}

#[test]
fn baum_ereignisse() {
    let mut host = gestartet();
    assert_eq!(host.tree().len(), 1);
    host.tree_event("wurzel", TreeEvent::Select).unwrap();
    host.tree_event("wurzel", TreeEvent::Command("zeigen".into()))
        .unwrap();
    // Unbekannter Knoten oder Befehl, den der Knoten nicht hat: Fehler des Tests.
    assert!(host.tree_event("fehlt", TreeEvent::Select).is_err());
    assert!(
        host.tree_event("wurzel", TreeEvent::Command("loeschen".into()))
            .is_err()
    );
    assert_eq!(
        probe(&host).tree_events,
        vec![
            ("wurzel".to_string(), "select".to_string()),
            ("wurzel".to_string(), "command zeigen".to_string()),
        ]
    );
}

#[test]
fn nicht_nachgebildet_ist_aufgelistet() {
    assert!(!planora_plugin::test_host::NOT_EMULATED.is_empty());
}

#[test]
#[should_panic(expected = "TestHost")]
fn import_ausserhalb_eines_aufrufs_panikt() {
    let _host = gestartet();
    log::write(Level::Info, "draußen");
}

/// Ein Plug-in, das in `init` in den eigenen Datenordner schreibt (wie im Programm erlaubt).
#[derive(Default)]
struct SchreibtImInit {
    result: Option<String>,
}

impl Plugin for SchreibtImInit {
    fn init(&mut self, _info: HostInfo) -> Result<Registration> {
        self.result = Some(kurz(data::write(Area::Data, "start.bin", &[7, 8])));
        Ok(Registration {
            commands: Vec::new(),
            workspaces: Vec::new(),
            settings: None,
        })
    }
}

#[test]
fn init_darf_in_den_datenordner_schreiben() {
    let mut host = TestHost::new();
    host.start(SchreibtImInit::default()).unwrap();
    let p = host.plugin::<SchreibtImInit>().unwrap();
    assert_eq!(p.result.as_deref(), Some("ok"));
    assert_eq!(
        std::fs::read(host.data_dir().join("start.bin")).unwrap(),
        [7, 8]
    );
}

/// Ein Plug-in, das in `init` den freigegebenen Ordner anfasst (im Programm fehlen dort die
/// Dienste; Pfad, Recht und Größe prüft das Programm vorher).
#[derive(Default)]
struct OrdnerImInit {
    results: Vec<String>,
}

impl Plugin for OrdnerImInit {
    fn init(&mut self, _info: HostInfo) -> Result<Registration> {
        self.results = vec![
            kurz(folder::read("a.txt")),
            kurz(folder::list("../x")),
            kurz(folder::write("a.txt", &vec![0; (64 << 20) + 1])),
            kurz(folder::append("a.txt", b"x")),
            kurz(folder::read_at("a.txt", 0, (64 << 20) + 1)),
        ];
        Ok(Registration {
            commands: Vec::new(),
            workspaces: Vec::new(),
            settings: None,
        })
    }
}

#[test]
fn ordner_in_init_wie_im_programm() {
    // Feste Kennung `service-unavailable` mit dem Text des Programms dahinter.
    let dienst = |e: &str| {
        e.strip_prefix("service-unavailable: ").is_some_and(|t| {
            text_ist(
                t,
                "In dieser Programmversion nicht verfügbar.",
                "Not available in this version of the program.",
            )
        })
    };
    let zu_gross = |e: &str| text_ist(e, "Mehr als 67108864 Bytes", "More than 67108864 bytes");
    // Ohne Recht: das Recht fehlt.
    let mut host = TestHost::new();
    host.start(OrdnerImInit::default()).unwrap();
    let r = &host.plugin::<OrdnerImInit>().unwrap().results;
    assert!(
        text_ist(
            &r[0],
            "Das Recht „fs-folder“ ist nicht erteilt",
            "The right “fs-folder” is not granted"
        ),
        "{r:?}"
    );
    // Mit Recht: Pfad und Größe vor den fehlenden Diensten.
    let mut host = TestHost::new();
    host.grant(Right::FsFolder);
    host.start(OrdnerImInit::default()).unwrap();
    let r = &host.plugin::<OrdnerImInit>().unwrap().results;
    assert!(dienst(&r[0]), "{r:?}");
    assert!(
        text_ist(&r[1], "Ungültiger Pfad „../x“", "Invalid path “../x”"),
        "{r:?}"
    );
    assert!(zu_gross(&r[2]), "{r:?}");
    assert!(dienst(&r[3]), "{r:?}");
    assert!(zu_gross(&r[4]), "{r:?}");
}
