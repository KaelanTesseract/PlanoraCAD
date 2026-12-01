//! Test-Host, Teil 3: die Grenzen aus `planora_plugin::limits`, die er seit dem Gleichheitstest
//! (Etappe 7, Task 6) wie das Programm anwendet – Anmeldung, Dialoge, Datei-Dialog, Netz, Griffe,
//! Texte, Ebenen, Budget eines Schritts –, dazu Jobs bei offenem langem Schritt, `watch` und die
//! getrennten Anhänge von Hauptinstanz und Job.
#![cfg(feature = "test-host")]

use planora_plugin::limits::LIMITS;
use planora_plugin::test_host::TestHost;
use planora_plugin::types::{
    Area, BodyProps, BodyRecipe, ColorRole, Column, Command, CommandContext, Dialog,
    ExtrudeDirection, ExtrudeRecipe, Field, FieldKind, FileFilter, FileMode, HostInfo,
    HttpResponse, JobId, JobOutcome, LayerColor, LayerInfo, Level, OptionItem, Placement, Pose,
    Profile, Registration, RequestId, RequestResult, Right, Row, Section, Segment, Status,
    StatusLevel, StepRecipe, Watch, Workspace,
};
use planora_plugin::{Plugin, Result, bodies, canvas, data, document, job, log, net, ui};

const FLAECHE: &str = "flaeche";

/// Eine Grenze aus der Tabelle des SDK.
fn grenze(name: &str) -> usize {
    LIMITS
        .iter()
        .find(|(n, _)| *n == name)
        .map(|(_, v)| usize::try_from(*v).unwrap())
        .unwrap_or_else(|| panic!("{name}"))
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

/// Alle Befehle des Test-Plug-ins.
const BEFEHLE: &[&str] = &[
    "dialoge",
    "balken",
    "datei-filter",
    "datei",
    "netz",
    "texte",
    "ebenen",
    "budget",
    "verwerfen",
    "behalten",
    "lang-job",
    "commit",
    "beobachten",
    "anhang-haupt",
    "anhang-fertig",
];

fn anmeldung() -> Registration {
    let mut commands: Vec<Command> = BEFEHLE.iter().map(|b| befehl(b, None)).collect();
    commands.push(befehl("zeichnen", Some(FLAECHE)));
    Registration {
        commands,
        workspaces: vec![Workspace {
            id: FLAECHE.to_string(),
            label_key: FLAECHE.to_string(),
            icon: None,
            toolbar: Vec::new(),
        }],
        settings: None,
    }
}

fn kurz<T>(r: Result<T>) -> String {
    r.map_or_else(|e| e, |_| "ok".to_string())
}

fn ausgang(o: &JobOutcome) -> String {
    match o {
        JobOutcome::Done(b) => format!("done {b:?}"),
        JobOutcome::Failed(e) => format!("failed {e}"),
        JobOutcome::Cancelled => "cancelled".into(),
        JobOutcome::Crashed(e) => format!("crashed {e}"),
        JobOutcome::Stale => "stale".into(),
    }
}

fn feld(id: &str, kind: FieldKind) -> Field {
    Field {
        id: id.to_string(),
        label_key: id.to_string(),
        kind,
    }
}

fn dialog(fields: Vec<Field>) -> Dialog {
    Dialog {
        id: "d".into(),
        title_key: "d".into(),
        fields,
    }
}

fn ebene(id: &str) -> LayerInfo {
    LayerInfo {
        id: id.to_string(),
        label_key: id.to_string(),
        order: 0,
        visible: true,
        selectable: true,
        color: LayerColor::Role(ColorRole::Foreground),
    }
}

fn quader() -> BodyRecipe {
    BodyRecipe::Extrude(ExtrudeRecipe {
        plane: Placement {
            origin: (0.0, 0.0, 0.0),
            x_dir: (1.0, 0.0, 0.0),
            normal: (0.0, 0.0, 1.0),
        },
        profile: Profile {
            outer: vec![
                Segment::Line((0.0, 0.0, 10.0, 0.0)),
                Segment::Line((10.0, 0.0, 10.0, 10.0)),
                Segment::Line((10.0, 10.0, 0.0, 10.0)),
                Segment::Line((0.0, 10.0, 0.0, 0.0)),
            ],
            holes: Vec::new(),
            key: "p".into(),
        },
        depth: 5.0,
        direction: ExtrudeDirection::OneSide,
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

/// Ein Plug-in, das je Befehl eine Grenze anstößt und notiert, was zurückkam.
#[derive(Default)]
struct Grenzen {
    /// Die Anmeldung aus `init` (`None`: [`anmeldung`]).
    anmeldung: Option<Registration>,
    results: Vec<String>,
    answers: Vec<(RequestId, String)>,
    outcomes: Vec<(JobId, String)>,
    handles: Vec<u64>,
}

impl Plugin for Grenzen {
    fn init(&mut self, _info: HostInfo) -> Result<Registration> {
        Ok(self.anmeldung.clone().unwrap_or_else(anmeldung))
    }

    fn run_command_in(&mut self, id: String, _ctx: CommandContext) -> Result<()> {
        let r = &mut self.results;
        match id.as_str() {
            "dialoge" => {
                let felder = |n: usize| {
                    (0..n)
                        .map(|i| feld(&format!("f{i}"), FieldKind::Label))
                        .collect::<Vec<_>>()
                };
                let max = grenze("max-fields");
                r.push(kurz(ui::open_dialog(&dialog(felder(max)))));
                r.push(kurz(ui::open_dialog(&dialog(felder(max + 1)))));
                let lang = "x".repeat(grenze("max-dialog-string") + 1);
                r.push(kurz(ui::open_dialog(&dialog(vec![feld(
                    "t",
                    FieldKind::Text(lang),
                )]))));
                r.push(kurz(ui::open_dialog(&dialog(vec![
                    feld("a", FieldKind::Label),
                    feld("a", FieldKind::Label),
                ]))));
                let spalten = (0..=grenze("max-table-columns"))
                    .map(|i| Column {
                        id: format!("c{i}"),
                        label_key: "c".into(),
                    })
                    .collect();
                let tabelle = FieldKind::Table((spalten, Vec::<Row>::new(), None));
                r.push(kurz(ui::open_dialog(&dialog(vec![feld("t", tabelle)]))));
                let optionen = (0..=grenze("max-options"))
                    .map(|i| OptionItem {
                        id: format!("o{i}"),
                        label_key: "o".into(),
                    })
                    .collect();
                let auswahl = FieldKind::Choice((optionen, String::new()));
                r.push(kurz(ui::open_dialog(&dialog(vec![feld("c", auswahl)]))));
                let hoehe = u32::try_from(grenze("max-preview-height") + 1).unwrap();
                let vorschau = FieldKind::Preview((hoehe, Vec::new()));
                r.push(kurz(ui::open_dialog(&dialog(vec![feld("v", vorschau)]))));
                let gruppe = FieldKind::Group(("g".into(), false, vec!["fehlt".into()]));
                r.push(kurz(ui::open_dialog(&dialog(vec![feld("g", gruppe)]))));
            }
            "datei-filter" => {
                let filter = |n: usize| {
                    (0..n)
                        .map(|_| FileFilter {
                            label_key: "f".into(),
                            extensions: vec!["txt".into()],
                        })
                        .collect::<Vec<_>>()
                };
                ui::choose_file(FileMode::Open, &filter(grenze("max-file-filters") + 1), "");
                let lang = "x".repeat(grenze("max-dialog-string") + 1);
                ui::choose_file(FileMode::Open, &filter(1), &lang);
            }
            "datei" => {
                ui::choose_file(FileMode::Open, &[], "");
            }
            "netz" => {
                for _ in 0..=grenze("max-net") {
                    net::get("https://example.org/a")?;
                }
            }
            "texte" => {
                let lang = "ä".repeat(grenze("max-text"));
                log::write(Level::Info, &lang);
                ui::message(Level::Info, &lang);
                let key = "k".repeat(grenze("max-command-string") + 1);
                ui::status(&Status {
                    level: StatusLevel::Info,
                    text_key: key.clone(),
                    args: Vec::new(),
                    expires: 0,
                    button: None,
                });
                ui::progress(&key, "label", None);
            }
            "balken" => {
                // Ein Balken mehr als `max-bars`: der älteste (`b0`) fällt weg; ein bekannter
                // Schlüssel wird nur erneuert.
                for i in 0..=grenze("max-bars") {
                    ui::progress(&format!("b{i}"), "label", Some(0.5));
                }
                ui::progress("b1", "label", Some(0.75));
            }
            "ebenen" => {
                let max = grenze("max-layers");
                let viele: Vec<LayerInfo> = (0..=max).map(|i| ebene(&format!("e{i}"))).collect();
                r.push(kurz(canvas::set_layers(FLAECHE, &viele)));
                r.push(kurz(canvas::set_layers(FLAECHE, &viele[..max])));
            }
            "budget" => {
                // Je Einfügen 1 MiB `params` und 64 MiB STEP-Text: das vierte überschreitet
                // `max-step-body-bytes` (256 MiB) und kommt nicht an. Der Fall belegt dafür kurz
                // rund 260 MB; bei parallelem `cargo test` auf knappen Rechnern (etwa WSL) zählt das.
                document::begin("budget", &[])?;
                let step = BodyRecipe::Step(StepRecipe {
                    bytes: vec![b' '; grenze("max-bytes")],
                    pose: Pose {
                        r0: (1.0, 0.0, 0.0, 0.0),
                        r1: (0.0, 1.0, 0.0, 0.0),
                        r2: (0.0, 0.0, 1.0, 0.0),
                    },
                });
                let params = vec![0u8; grenze("max-body-params")];
                for _ in 0..4 {
                    r.push(kurz(bodies::insert(&step, &name("s"), &params)));
                }
                document::rollback();
            }
            "verwerfen" => {
                document::begin("verwerfen", &[])?;
                r.push(kurz(bodies::insert(&quader(), &name("q"), &[])));
                document::rollback();
                r.push(format!("{}", bodies::own()?.len()));
            }
            "behalten" => {
                document::begin("behalten", &[])?;
                r.push(kurz(bodies::insert(&quader(), &name("q"), &[])));
                document::commit()?;
            }
            "lang-job" => {
                // Der Job läuft sofort, nur `on-job` wartet auf das Ende des Schritts; dann gilt
                // der Stand jetzt: Der Abschnitt hat sich geändert.
                document::begin_long("lang", &[])?;
                r.push(kurz(job::start("echo", &[7], "l", &[], Watch::Section)));
                document::set(&Section {
                    schema: 1,
                    bytes: vec![1],
                })?;
            }
            "commit" => document::commit()?,
            "beobachten" => {
                // Ein Schritt nur mit Körpern: Das Modell ändert sich, der Abschnitt nicht.
                r.push(kurz(job::start("echo", &[1], "l", &[], Watch::Section)));
                r.push(kurz(job::start("echo", &[2], "l", &[], Watch::Document)));
                document::begin("k", &[])?;
                bodies::insert(&quader(), &name("q"), &[])?;
                document::commit()?;
            }
            "anhang-haupt" => {
                data::append(Area::Data, "geteilt.txt", b"haupt")?;
                r.push(kurz(job::start("anhang", &[], "l", &[], Watch::None)));
            }
            "anhang-fertig" => r.push(kurz(data::finish(Area::Data, "geteilt.txt"))),
            _ => {}
        }
        Ok(())
    }

    fn on_result(&mut self, id: RequestId, result: RequestResult) {
        let text = match result {
            RequestResult::File(h) => {
                self.handles.push(h);
                format!("file {h}")
            }
            RequestResult::Failed(e) => format!("failed {e}"),
            RequestResult::Http(h) => format!("http {}", h.status),
            other => format!("{other:?}"),
        };
        self.answers.push((id, text));
    }

    fn run_job(&mut self, kind: String, input: Vec<u8>) -> Result<Vec<u8>> {
        log::write(Level::Info, &format!("run-job {kind}"));
        match kind.as_str() {
            "anhang" => {
                // Der Anhang der Hauptinstanz ist belegt; ein eigener geht.
                let fremd = kurz(data::append(Area::Data, "geteilt.txt", b"job"));
                data::append(Area::Data, "job.txt", b"j")?;
                Err(fremd)
            }
            _ => Ok(input),
        }
    }

    fn on_job(&mut self, id: JobId, outcome: JobOutcome) {
        self.outcomes.push((id, ausgang(&outcome)));
    }
}

fn ctx() -> CommandContext {
    CommandContext {
        workspace: None,
        target: None,
    }
}

fn gestartet() -> TestHost {
    let mut host = TestHost::new();
    host.start(Grenzen::default()).unwrap();
    host
}

fn p(host: &TestHost) -> &Grenzen {
    host.plugin::<Grenzen>().unwrap()
}

fn text_ist(e: &str, de: &str, en: &str) -> bool {
    e == de || e == en
}

/// Startet ein Plug-in mit der Anmeldung `r` und gibt den Fehler von `start` zurück.
fn anmelden(r: Registration) -> Option<String> {
    let mut host = TestHost::new();
    host.start(Grenzen {
        anmeldung: Some(r),
        ..Grenzen::default()
    })
    .err()
}

#[test]
fn anmeldung_wie_im_programm() {
    assert_eq!(anmelden(anmeldung()), None);
    let mut viele = anmeldung();
    viele.commands = (0..=grenze("max-commands"))
        .map(|i| befehl(&format!("b{i}"), None))
        .collect();
    let e = anmelden(viele).expect("zu viele Befehle");
    assert!(
        text_ist(
            &e,
            "Das Plug-in meldet zu viele Befehle an (höchstens 100)",
            "The plug-in registers too many commands (at most 100)"
        ),
        "{e}"
    );
    let mut bereiche = anmeldung();
    bereiche.workspaces = (0..=grenze("max-workspaces"))
        .map(|i| Workspace {
            id: format!("w{i}"),
            label_key: "w".into(),
            icon: None,
            toolbar: Vec::new(),
        })
        .collect();
    assert!(anmelden(bereiche).is_some());
    let mut plaetze = anmeldung();
    plaetze.commands[0].places = vec!["hidden".into(), "toolbar".into()];
    assert!(anmelden(plaetze).is_some());
    let mut lang = anmeldung();
    lang.commands[0].label_key = "k".repeat(grenze("max-command-string") + 1);
    assert!(anmelden(lang).is_some());
    let mut kennung = anmeldung();
    kennung.workspaces[0].id = "Gross".into();
    assert!(anmelden(kennung).is_some());
    let mut fremd = anmeldung();
    fremd.commands[0].workspace = Some("gibt-es-nicht".into());
    assert!(anmelden(fremd).is_some());
    let mut einstellungen = anmeldung();
    einstellungen.settings = Some(dialog(vec![feld(
        "v",
        FieldKind::Preview((10, Vec::new())),
    )]));
    assert!(anmelden(einstellungen).is_some());
}

#[test]
fn dialoge_wie_im_programm() {
    let mut host = gestartet();
    host.run_command("dialoge", ctx()).unwrap();
    let r = &p(&host).results;
    assert_eq!(r[0], "ok", "{r:?}");
    assert!(
        text_ist(
            &r[1],
            "Der Dialog hat zu viele Felder (höchstens 200)",
            "The dialog has too many fields (at most 200)"
        ),
        "{r:?}"
    );
    // Zu langer Text, doppelte Kennung, Tabelle, Auswahl, Vorschau und Gruppe scheitern.
    assert_eq!(r.len(), 8, "{r:?}");
    for e in &r[2..] {
        assert_ne!(e, "ok", "{r:?}");
    }
    // Der Dialog aus dem ersten Aufruf blieb offen; kein abgewiesener ersetzte ihn.
    assert_eq!(host.dialogs().len(), 1);
    assert_eq!(host.dialogs()[0].fields.len(), grenze("max-fields"));
}

#[test]
fn datei_dialog_mit_zu_vielen_filtern_scheitert() {
    let mut host = gestartet();
    host.run_command("datei-filter", ctx()).unwrap();
    let a = &p(&host).answers;
    assert_eq!(a.len(), 2, "{a:?}");
    for (_, e) in a {
        assert!(
            text_ist(
                e,
                "failed Der Datei-Dialog hat zu viele oder zu lange Filter (höchstens 16)",
                "failed The file dialog has too many or too long filters (at most 16)"
            ),
            "{a:?}"
        );
    }
}

#[test]
fn der_aelteste_griff_faellt() {
    let mut host = gestartet();
    let max = grenze("max-file-handles");
    for _ in 0..=max {
        host.answer_file(Some(b"x".to_vec()));
        host.run_command("datei", ctx()).unwrap();
    }
    let h = p(&host).handles.clone();
    assert_eq!(h.len(), max + 1);
    assert_eq!(host.file(h[0]), None);
    assert_eq!(host.file(h[1]), Some(&b"x"[..]));
    assert_eq!(host.file(h[max]), Some(&b"x"[..]));
}

#[test]
fn hoechstens_vier_netzanfragen_gleichzeitig() {
    let mut host = gestartet();
    host.grant(Right::Net);
    host.run_command("netz", ctx()).unwrap();
    // Vier warten auf eine Antwort, die fünfte scheitert gleich.
    let a = p(&host).answers.clone();
    assert_eq!(a.len(), 1, "{a:?}");
    assert_eq!(a[0].0, 5);
    assert!(
        text_ist(
            &a[0].1,
            "failed Zu viele gleichzeitige Anfragen (höchstens 4)",
            "failed Too many simultaneous requests (at most 4)"
        ),
        "{a:?}"
    );
    host.answer_net(
        "https://example.org/a",
        Ok(HttpResponse {
            status: 200,
            body: Vec::new(),
        }),
    );
    let a = &p(&host).answers;
    assert_eq!(a.len(), 5, "{a:?}");
    assert!(a[1..].iter().all(|(_, t)| t == "http 200"), "{a:?}");
    // Mit gesetzter Antwort sind die Anfragen nach dem Aufruf beantwortet: Wieder vier gehen.
    host.run_command("netz", ctx()).unwrap();
    let a = &p(&host).answers;
    assert_eq!(a.len(), 10, "{a:?}");
    assert_eq!(
        a.iter().filter(|(_, t)| t == "http 200").count(),
        8,
        "{a:?}"
    );
}

#[test]
fn texte_gekuerzt_und_zu_lange_schluessel_verworfen() {
    let mut host = gestartet();
    host.run_command("texte", ctx()).unwrap();
    let max = grenze("max-text");
    for (_, t) in host.log().iter().take(1).chain(host.messages()) {
        assert!(t.len() <= max, "{}", t.len());
        assert!(t.ends_with('…'));
    }
    // Statuszeile und Fortschritt kommen nicht an; das Protokoll nennt den Grund zweimal.
    assert!(host.status().is_none());
    assert_eq!(host.progress(&"k".repeat(257)), None);
    assert_eq!(host.log().len(), 3, "{:?}", host.log());
    assert!(host.log()[1..].iter().all(|(l, t)| *l == Level::Warning
        && text_ist(
            t,
            "Ein Text eines Befehls ist zu lang (höchstens 256 Bytes)",
            "A text of a command is too long (at most 256 bytes)"
        )));
}

#[test]
fn hoechstens_max_layers_ebenen() {
    let mut host = gestartet();
    host.run_command("ebenen", ctx()).unwrap();
    let r = &p(&host).results;
    let max = grenze("max-layers");
    assert!(
        text_ist(
            &r[0],
            &format!("Zu viele Ebenen (höchstens {max})"),
            &format!("Too many layers (at most {max})")
        ),
        "{r:?}"
    );
    assert_eq!(r[1], "ok", "{r:?}");
}

/// Wie im Programm (`plugin_status::MAX_BARS`): höchstens `max-bars` Balken je Plug-in, der
/// älteste fällt weg.
#[test]
fn hoechstens_max_bars_balken() {
    let mut host = gestartet();
    host.run_command("balken", ctx()).unwrap();
    let max = grenze("max-bars");
    assert_eq!(host.progress("b0"), None, "der älteste ist weg");
    assert_eq!(host.progress("b1"), Some(Some(0.75)));
    assert_eq!(host.progress(&format!("b{max}")), Some(Some(0.5)));
    assert!(host.log().is_empty(), "{:?}", host.log());
}

#[test]
fn step_too_large_ueber_dem_budget_des_schritts() {
    let mut host = gestartet();
    host.grant(Right::ModelWrite);
    host.run_command("budget", ctx()).unwrap();
    let r = &p(&host).results;
    assert_eq!(r[..3], ["ok", "ok", "ok"], "{r:?}");
    assert_eq!(r[3], "step-too-large", "{r:?}");
    assert!(host.bodies().is_empty());
}

#[test]
fn verwerfen_und_rueckgaengig_mit_koerpern() {
    let mut host = gestartet();
    host.grant(Right::ModelWrite);
    host.run_command("verwerfen", ctx()).unwrap();
    // Nach `rollback` gibt es den Körper nicht: weder im Dokument noch im Verlauf.
    assert_eq!(p(&host).results, ["ok", "0"]);
    assert!(host.bodies().is_empty());
    assert!(host.undo_labels().is_empty());
    host.run_command("behalten", ctx()).unwrap();
    assert_eq!(host.bodies().len(), 1);
    assert!(host.undo());
    assert!(host.bodies().is_empty());
}

#[test]
fn job_laeuft_bei_langem_schritt_nur_on_job_wartet() {
    let mut host = gestartet();
    host.run_command("lang-job", ctx()).unwrap();
    // `run-job` lief schon (wie im Programm), `on-job` wartet auf das Ende des Schritts.
    assert_eq!(p(&host).results, ["ok"]);
    assert_eq!(host.log()[0].1, "run-job echo");
    assert!(p(&host).outcomes.is_empty());
    host.run_command("commit", ctx()).unwrap();
    // Geprüft wird der Stand bei der Zustellung: Der Schritt änderte den Abschnitt.
    assert_eq!(p(&host).outcomes, [(1, "stale".to_string())]);
}

#[test]
fn watch_document_wird_bei_geaendertem_modell_veraltet() {
    let mut host = gestartet();
    host.grant(Right::ModelWrite);
    host.run_command("beobachten", ctx()).unwrap();
    assert_eq!(p(&host).results, ["ok", "ok"]);
    // Nur das Modell änderte sich: `section` passt noch, `document` nicht.
    assert_eq!(
        p(&host).outcomes,
        [(1, "done [1]".to_string()), (2, "stale".to_string())]
    );
}

#[test]
fn anhaenge_von_job_und_hauptinstanz_getrennt() {
    let mut host = gestartet();
    host.run_command("anhang-haupt", ctx()).unwrap();
    let o = &p(&host).outcomes;
    assert_eq!(o.len(), 1, "{o:?}");
    assert!(
        text_ist(
            &o[0].1,
            "failed An diese Datei schreibt gerade ein anderer Teil des Plug-ins (Hauptinstanz oder ein anderer Job)",
            "failed Another part of the plug-in (the main instance or another job) is currently writing to this file"
        ),
        "{o:?}"
    );
    // Der Anhang der Hauptinstanz blieb unberührt; der des Jobs verfiel mit ihm.
    host.run_command("anhang-fertig", ctx()).unwrap();
    assert_eq!(p(&host).results, ["ok", "ok"]);
    assert_eq!(
        std::fs::read(host.data_dir().join("geteilt.txt")).unwrap(),
        b"haupt"
    );
    assert!(!host.data_dir().join("job.txt").exists());
}
