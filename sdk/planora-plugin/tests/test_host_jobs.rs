//! Test-Host, Teil 2: Jobs (`job.*`, `job-ctx.*`, `run-job`, `on-job`).
#![cfg(feature = "test-host")]

use planora_plugin::test_host::TestHost;
use planora_plugin::types::Workspace;
use planora_plugin::types::{
    Area, BodyProps, BodyRecipe, Command, CommandContext, DocumentEvent, HostInfo, JobId,
    JobOutcome, Level, MeshRecipe, Pose, Registration, Right, Section, Watch,
};
use planora_plugin::{
    Plugin, Result, bodies, canvas, clipboard, data, document, folder, job, job_ctx, log, model, ui,
};

/// Ein Plug-in, das je Befehl Jobs startet und ihr Ende notiert.
#[derive(Default)]
struct Jobs {
    /// Was `job.start` zurückgab (`ok <id>` oder der Fehler).
    starts: Vec<String>,
    /// Was `on-job` sah.
    outcomes: Vec<(JobId, String)>,
    /// Was `init` beim Start eines Jobs bekam.
    im_init: Option<String>,
    init_versuchen: bool,
}

fn kurz<T>(r: Result<T>) -> String {
    r.map_or_else(|e| e, |_| "ok".to_string())
}

fn ausgang(o: &JobOutcome) -> String {
    match o {
        JobOutcome::Done(b) => format!("done {b:?}"),
        JobOutcome::Failed(e) => format!("failed {e}"),
        JobOutcome::Cancelled => "cancelled".to_string(),
        JobOutcome::Crashed(e) => format!("crashed {e}"),
        JobOutcome::Stale => "stale".to_string(),
    }
}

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

fn netz() -> BodyRecipe {
    BodyRecipe::Mesh(MeshRecipe {
        points: Vec::new(),
        indices: Vec::new(),
        pose: Pose {
            r0: (1.0, 0.0, 0.0, 0.0),
            r1: (0.0, 1.0, 0.0, 0.0),
            r2: (0.0, 0.0, 1.0, 0.0),
        },
    })
}

impl Jobs {
    fn starten(&mut self, kind: &str, input: &[u8], watch: Watch) {
        let r = job::start(kind, input, "label", &[], watch);
        self.starts
            .push(r.map_or_else(|e| e, |id| format!("ok {id}")));
    }
}

impl Plugin for Jobs {
    fn init(&mut self, _info: HostInfo) -> Result<Registration> {
        if self.init_versuchen {
            self.im_init = Some(kurz(job::start("echo", &[], "x", &[], Watch::None)));
        }
        Ok(Registration {
            commands: befehle(&[
                "echo",
                "abbrechbar",
                "verboten",
                "daten",
                "vorher-abbrechen",
                "lang",
                "commit",
                "veraltet",
                "viele",
                "beobachten",
                "fertig",
                "schluessel",
                "laengen",
            ]),
            workspaces: Vec::new(),
            settings: None,
        })
    }

    fn run_command_in(&mut self, id: String, _ctx: CommandContext) -> Result<()> {
        match id.as_str() {
            "echo" => {
                self.starten("echo", &[1, 2, 3], Watch::None);
                // Der Job läuft erst nach diesem Aufruf.
                log::write(Level::Info, "befehl-ende");
            }
            "abbrechbar" => self.starten("schleife", &[], Watch::None),
            "verboten" => self.starten("verboten", &[], Watch::None),
            "daten" => self.starten("daten", &[], Watch::None),
            "vorher-abbrechen" => {
                let id = job::start("echo", &[9], "label", &[], Watch::None)?;
                job::cancel(id);
            }
            "lang" => {
                document::begin_long("lang", &[])?;
                self.starten("echo", &[4], Watch::None);
            }
            "commit" => document::commit()?,
            "veraltet" => {
                self.starten("echo", &[5], Watch::Section);
                // Nach dem Start ändert sich der Abschnitt: Das Ergebnis passt nicht mehr.
                document::begin("x", &[])?;
                document::set(&Section {
                    schema: 1,
                    bytes: vec![1],
                })?;
                document::commit()?;
            }
            "viele" => {
                for _ in 0..21 {
                    self.starten("echo", &[], Watch::None);
                }
            }
            "beobachten" => self.starten("echo", &[], Watch::Document),
            "schluessel" => {
                // Der Schlüssel des Statustexts hat höchstens 256 Bytes (wie im Programm).
                let r = job::start("echo", &[], &"k".repeat(257), &[], Watch::None);
                self.starts.push(kurz(r));
                let r = job::start("echo", &[], &"k".repeat(256), &[], Watch::None);
                self.starts.push(kurz(r));
            }
            "laengen" => self.starten("laengen", &[], Watch::None),
            "fertig" => {
                let r = kurz(data::finish(Area::Data, "halb.txt"));
                self.starts.push(r);
            }
            _ => {}
        }
        Ok(())
    }

    fn run_job(&mut self, kind: String, input: Vec<u8>) -> Result<Vec<u8>> {
        log::write(Level::Info, &format!("run-job {kind}"));
        match kind.as_str() {
            "echo" => Ok(input),
            "schleife" => {
                for i in 0..5u8 {
                    job_ctx::progress(Some(f32::from(i) / 4.0));
                    if job_ctx::cancelled() {
                        return Ok(vec![i]);
                    }
                }
                Ok(vec![99])
            }
            "verboten" => {
                // Aufrufe ohne Ergebnis tun nichts (Protokoll), mit Ergebnis `not-in-job`.
                ui::message(Level::Info, "nie");
                let props = BodyProps {
                    name: "k".into(),
                    color: None,
                    folder: None,
                    note: None,
                };
                let r = [
                    kurz(model::sketches()),
                    kurz(model::bodies()),
                    kurz(bodies::insert(&netz(), &props, &[])),
                    kurz(document::begin("x", &[])),
                    kurz(folder::list("")),
                    kurz(job::start("echo", &[], "x", &[], Watch::None)),
                ];
                Err(r.join("|"))
            }
            "laengen" => {
                // Die Längen prüft das Programm vor dem Dienst, also noch vor `not-in-job`.
                let leer = planora_plugin::draw::Writer::new().finish();
                let r = [
                    kurz(canvas::upsert("w", &"e".repeat(257), &leer)),
                    kurz(canvas::upsert("w", &"e".repeat(256), &leer)),
                    kurz(clipboard::write_text(&"x".repeat((1 << 20) + 1))),
                    kurz(clipboard::write_text(&"x".repeat(1 << 20))),
                ];
                Err(r.join("|"))
            }
            "daten" => {
                data::write(Area::Data, "aus-dem-job.txt", b"job")?;
                data::append(Area::Data, "halb.txt", b"x")?;
                Ok(data::read(Area::Data, "aus-dem-job.txt")?)
            }
            _ => Err("unbekannt".into()),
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
    host.start(Jobs::default()).unwrap();
    host
}

fn p(host: &TestHost) -> &Jobs {
    host.plugin::<Jobs>().unwrap()
}

/// Die Texte des Protokolls ohne Stufe.
fn protokoll(host: &TestHost) -> Vec<String> {
    host.log().iter().map(|(_, t)| t.clone()).collect()
}

#[test]
fn job_laeuft_nach_dem_aufruf() {
    let mut host = gestartet();
    host.run_command("echo", ctx()).unwrap();
    assert_eq!(p(&host).starts, vec!["ok 1".to_string()]);
    assert_eq!(p(&host).outcomes, vec![(1, "done [1, 2, 3]".to_string())]);
    // Erst endet der Befehl, dann läuft der Job.
    assert_eq!(
        protokoll(&host),
        vec!["befehl-ende".to_string(), "run-job echo".to_string()]
    );
}

#[test]
fn job_abbrechen() {
    let mut host = gestartet();
    host.cancel_job_after(2);
    host.run_command("abbrechbar", ctx()).unwrap();
    // Die dritte Abfrage sieht den Abbruch; der Ausgang ist `cancelled`, gleich was `run-job`
    // zurückgab.
    assert_eq!(p(&host).outcomes, vec![(1, "cancelled".to_string())]);
    assert_eq!(host.job_progress(), &[Some(0.0), Some(0.25), Some(0.5)]);
    // Nur der nächste Job: der folgende läuft durch.
    host.run_command("abbrechbar", ctx()).unwrap();
    assert_eq!(p(&host).outcomes[1], (2, "done [99]".to_string()));
}

#[test]
fn modell_im_job_ist_not_in_job() {
    let mut host = gestartet();
    host.grant(Right::ModelRead);
    host.grant(Right::ModelWrite);
    host.grant(Right::FsFolder);
    host.run_command("verboten", ctx()).unwrap();
    let (_, o) = &p(&host).outcomes[0];
    let fehler = o.strip_prefix("failed ").unwrap();
    for teil in fehler.split('|') {
        assert!(teil.starts_with("not-in-job"), "{teil}");
    }
    assert!(
        protokoll(&host)
            .iter()
            .any(|z| z.starts_with("ui.message") && z.ends_with(": not-in-job")),
        "{:?}",
        host.log()
    );
}

#[test]
fn job_schreibt_in_den_datenordner_und_anhaenge_verfallen() {
    let mut host = gestartet();
    host.run_command("daten", ctx()).unwrap();
    assert_eq!(p(&host).outcomes[0].1, "done [106, 111, 98]");
    assert_eq!(
        std::fs::read(host.data_dir().join("aus-dem-job.txt")).unwrap(),
        b"job"
    );
    // Der offene Anhang des Jobs verfiel mit ihm.
    host.run_command("fertig", ctx()).unwrap();
    assert!(
        p(&host).starts[1].starts_with("not-appending"),
        "{:?}",
        p(&host).starts
    );
}

#[test]
fn job_start_in_init_darf_nur_lesen() {
    let mut host = TestHost::new();
    host.start(Jobs {
        init_versuchen: true,
        ..Jobs::default()
    })
    .unwrap();
    // Der Text von `plugin-call-read-only` des Test-Hosts (de oder en nach Systemsprache).
    let e = p(&host).im_init.clone().unwrap();
    assert!(
        e == "Dieser Aufruf darf nur lesen" || e == "This call may only read",
        "{e}"
    );
}

#[test]
fn abgebrochen_vor_dem_lauf() {
    let mut host = gestartet();
    host.run_command("vorher-abbrechen", ctx()).unwrap();
    assert_eq!(p(&host).outcomes, vec![(1, "cancelled".to_string())]);
    // `run-job` lief nie.
    assert!(protokoll(&host).is_empty());
}

#[test]
fn job_wartet_auf_den_langen_schritt() {
    let mut host = gestartet();
    host.run_command("lang", ctx()).unwrap();
    // Der Job lief schon (wie im Programm); nur `on-job` wartet auf das Ende des Schritts.
    assert_eq!(protokoll(&host), vec!["run-job echo".to_string()]);
    assert!(p(&host).outcomes.is_empty());
    host.run_command("commit", ctx()).unwrap();
    assert_eq!(p(&host).outcomes, vec![(1, "done [4]".to_string())]);
}

#[test]
fn geaenderter_abschnitt_macht_veraltet() {
    let mut host = gestartet();
    host.run_command("veraltet", ctx()).unwrap();
    assert_eq!(p(&host).outcomes, vec![(1, "stale".to_string())]);
}

#[test]
fn hoechstens_zwanzig_jobs_und_beobachten_braucht_dokument() {
    let mut host = gestartet();
    host.run_command("viele", ctx()).unwrap();
    // `max-running` + `max-queued` = 20.
    assert_eq!(p(&host).starts.len(), 21);
    assert_eq!(p(&host).starts[19], "ok 20");
    assert_eq!(p(&host).starts[20], "too-many-jobs");
    assert_eq!(p(&host).outcomes.len(), 20);
    host.document_event(DocumentEvent::Closed);
    host.run_command("beobachten", ctx()).unwrap();
    assert_eq!(p(&host).starts[21], "no-document");
}

fn text_ist(e: &str, de: &str, en: &str) -> bool {
    e == de || e == en
}

#[test]
fn statustext_hoechstens_256_bytes() {
    let mut host = gestartet();
    host.run_command("schluessel", ctx()).unwrap();
    let s = &p(&host).starts;
    assert!(
        text_ist(
            &s[0],
            "Ein Text eines Befehls ist zu lang (höchstens 256 Bytes)",
            "A text of a command is too long (at most 256 bytes)"
        ),
        "{s:?}"
    );
    assert_eq!(s[1], "ok");
}

#[test]
fn laengen_im_job_vor_not_in_job() {
    let mut host = gestartet();
    host.run_command("laengen", ctx()).unwrap();
    let (_, o) = &p(&host).outcomes[0];
    let teile: Vec<&str> = o.strip_prefix("failed ").unwrap().split('|').collect();
    assert!(
        text_ist(
            teile[0],
            "Ein Text eines Befehls ist zu lang (höchstens 256 Bytes)",
            "A text of a command is too long (at most 256 bytes)"
        ),
        "{teile:?}"
    );
    assert_eq!(teile[1], "not-in-job");
    assert!(
        text_ist(
            teile[2],
            "Der Text für die Zwischenablage ist zu groß (höchstens 1 MiB)",
            "The text for the clipboard is too large (1 MiB at most)"
        ),
        "{teile:?}"
    );
    assert_eq!(teile[3], "not-in-job");
}

/// Ein Plug-in, das im lesenden `tooltip` Jobs startet, die schon an Art, Eingabe oder Text
/// scheitern (wie Element 5 von `test-faelle`).
#[derive(Default)]
struct Reihenfolge;

impl Plugin for Reihenfolge {
    fn init(&mut self, _info: HostInfo) -> Result<Registration> {
        Ok(Registration {
            commands: Vec::new(),
            workspaces: vec![Workspace {
                id: "pruef".to_string(),
                label_key: "pruef".to_string(),
                icon: None,
                toolbar: Vec::new(),
            }],
            settings: None,
        })
    }

    fn tooltip(&mut self, _w: String, _id: u64) -> Option<String> {
        let gross = vec![0u8; (64 << 20) + 1];
        let lang = "k".repeat(257);
        Some(format!(
            "{} | {} | {}",
            kurz(job::start(&lang, &gross, "job-text", &[], Watch::None)),
            kurz(job::start("echo", &gross, &lang, &[], Watch::None)),
            kurz(job::start("echo", b"", &lang, &[], Watch::None))
        ))
    }
}

/// Final-Review M2: `job.start` prüft wie das Programm (rohe Bindung, dann `job_start`) erst Art,
/// Eingabe und Text, dann „darf nur lesen“. Gegenstück im Programm:
/// `crates/planora-plugin-host/tests/jobs.rs`, `job_start_check_order`.
#[test]
fn job_start_pruefreihenfolge_wie_programm() {
    let mut host = TestHost::new();
    host.start(Reihenfolge).unwrap();
    let text = host.tooltip("pruef", 5).unwrap().unwrap();
    let teile: Vec<&str> = text.split(" | ").collect();
    assert_eq!(teile.len(), 3, "{text}");
    let lang = |e: &str| {
        text_ist(
            e,
            "Ein Text eines Befehls ist zu lang (höchstens 256 Bytes)",
            "A text of a command is too long (at most 256 bytes)",
        )
    };
    assert!(lang(teile[0]), "{teile:?}");
    assert!(
        text_ist(
            teile[1],
            "Mehr als 67108864 Bytes",
            "More than 67108864 bytes"
        ),
        "{teile:?}"
    );
    assert!(lang(teile[2]), "{teile:?}");
}
