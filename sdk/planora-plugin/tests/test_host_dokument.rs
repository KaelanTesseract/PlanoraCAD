//! Test-Host, Teil 1: der Abschnitt im Dokument, Schritte und Rückgängig.
#![cfg(feature = "test-host")]

use planora_plugin::test_host::TestHost;
use planora_plugin::types::{
    Command, CommandContext, DocumentEvent, HostInfo, Registration, Section,
};
use planora_plugin::{Plugin, Result, document};

/// Ein Plug-in, das je Befehl einen Schritt auf eine bestimmte Art führt.
#[derive(Default)]
struct Schritte {
    /// Fehler der Aufrufe (`ok` bei Erfolg).
    results: Vec<String>,
    /// Was `on-document` meldete.
    events: Vec<String>,
}

fn abschnitt(b: u8) -> Section {
    Section {
        schema: 1,
        bytes: vec![b],
    }
}

fn kurz(r: Result<()>) -> String {
    r.map_or_else(|e| e, |()| "ok".to_string())
}

/// Ist `e` der eigene Text des Test-Hosts auf Deutsch oder Englisch (nach Systemsprache)?
fn text_ist(e: &str, de: &str, en: &str) -> bool {
    e == de || e == en
}

fn kein_schritt(e: &str) -> bool {
    text_ist(e, "Kein Schritt offen", "No step is open")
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

impl Plugin for Schritte {
    fn init(&mut self, _info: HostInfo) -> Result<Registration> {
        Ok(Registration {
            commands: befehle(&[
                "voll",
                "ohne-commit",
                "zweimal",
                "ohne-aenderung",
                "lang",
                "lang-weiter",
                "set-ohne-begin",
                "schluessel",
            ]),
            workspaces: Vec::new(),
            settings: None,
        })
    }

    fn run_command_in(&mut self, id: String, _ctx: CommandContext) -> Result<()> {
        match id.as_str() {
            "voll" => {
                document::begin("lbl", &[])?;
                document::set(&abschnitt(1))?;
                // Im offenen Schritt liest `get` schon den neuen Stand.
                let n = document::get().map(|s| s.bytes);
                self.results.push(format!("{n:?}"));
                document::commit()
            }
            "ohne-commit" => {
                document::begin("lbl", &[])?;
                document::set(&abschnitt(2))
            }
            "zweimal" => {
                document::begin("lbl", &[])?;
                let r = document::begin("lbl", &[]);
                self.results.push(kurz(r));
                document::rollback();
                Ok(())
            }
            "ohne-aenderung" => {
                document::begin("lbl", &[])?;
                document::commit()
            }
            "lang" => document::begin_long("lang", &[]),
            "lang-weiter" => {
                document::set(&abschnitt(3))?;
                document::commit()
            }
            "set-ohne-begin" => {
                let r = document::set(&abschnitt(4));
                self.results.push(kurz(r));
                Ok(())
            }
            "schluessel" => {
                // Der Schlüssel eines Schritts hat höchstens 256 Bytes (wie im Programm).
                let r = document::begin(&"k".repeat(257), &[]);
                self.results.push(kurz(r));
                document::begin(&"k".repeat(256), &[])?;
                document::rollback();
                Ok(())
            }
            other => Err(format!("unbekannt: {other}")),
        }
    }

    fn on_document(&mut self, e: DocumentEvent) {
        self.events.push(format!("{e:?}"));
        // `on-document` liest nur.
        let r = document::begin("x", &[]);
        self.results.push(kurz(r));
    }
}

fn gestartet() -> TestHost {
    let mut host = TestHost::new();
    host.start(Schritte::default()).unwrap();
    host
}

fn ctx() -> CommandContext {
    CommandContext {
        workspace: None,
        target: None,
    }
}

fn plugin(host: &TestHost) -> &Schritte {
    host.plugin::<Schritte>().unwrap()
}

#[test]
fn schritt_mit_rueckgaengig() {
    let mut host = gestartet();
    let vorher = host.document_state().unwrap();
    host.run_command("voll", ctx()).unwrap();
    assert_eq!(plugin(&host).results, vec!["Some([1])".to_string()]);
    assert_eq!(host.section().unwrap().bytes, vec![1]);
    assert_eq!(host.undo_labels(), vec!["lbl".to_string()]);
    let nachher = host.document_state().unwrap();
    assert_eq!(nachher.section, vorher.section + 1);
    assert!(host.undo());
    assert!(host.section().is_none());
    assert!(host.undo_labels().is_empty());
    assert!(!host.undo());
    // Rückgängig meldet sich beim Plug-in.
    assert_eq!(
        plugin(&host).events,
        vec!["DocumentEvent::ChangedByUndo".to_string()]
    );
}

#[test]
fn begin_ohne_commit_hinterlaesst_nichts() {
    let mut host = gestartet();
    host.run_command("ohne-commit", ctx()).unwrap();
    assert!(host.section().is_none());
    assert!(host.undo_labels().is_empty());
}

#[test]
fn zweites_begin_ist_transaction_open() {
    let mut host = gestartet();
    host.run_command("zweimal", ctx()).unwrap();
    let r = &plugin(&host).results[0];
    assert!(r.starts_with("transaction-open"), "{r}");
}

#[test]
fn commit_ohne_aenderung_ist_kein_schritt() {
    let mut host = gestartet();
    host.run_command("ohne-aenderung", ctx()).unwrap();
    assert!(host.undo_labels().is_empty());
}

#[test]
fn langer_schritt_bleibt_offen() {
    let mut host = gestartet();
    host.run_command("lang", ctx()).unwrap();
    host.run_command("lang-weiter", ctx()).unwrap();
    assert_eq!(host.section().unwrap().bytes, vec![3]);
    assert_eq!(host.undo_labels(), vec!["lang".to_string()]);
}

#[test]
fn set_ohne_begin_ist_ein_fehler() {
    let mut host = gestartet();
    host.run_command("set-ohne-begin", ctx()).unwrap();
    assert!(
        kein_schritt(&plugin(&host).results[0]),
        "{:?}",
        plugin(&host).results
    );
}

#[test]
fn schluessel_hoechstens_256_bytes() {
    let mut host = gestartet();
    host.run_command("schluessel", ctx()).unwrap();
    let e = &plugin(&host).results[0];
    assert!(
        text_ist(
            e,
            "Ein Text eines Befehls ist zu lang (höchstens 256 Bytes)",
            "A text of a command is too long (at most 256 bytes)"
        ),
        "{e}"
    );
}

#[test]
fn lesende_aufrufe_schreiben_nicht_und_ohne_dokument_kein_schritt() {
    let mut host = gestartet();
    host.document_event(DocumentEvent::Closed);
    assert!(host.document_state().is_none());
    // `on-document` darf keinen Schritt beginnen.
    let e = &plugin(&host).results[0];
    assert!(
        text_ist(e, "Dieser Aufruf darf nur lesen", "This call may only read"),
        "{e}"
    );
    assert!(host.run_command("voll", ctx()).is_err());
    host.document_event(DocumentEvent::Opened);
    host.run_command("voll", ctx()).unwrap();
    assert_eq!(host.section().unwrap().bytes, vec![1]);
}

/// Ein Plug-in, das in `init` das Dokument anfasst (im Programm fehlen dort die Dienste).
#[derive(Default)]
struct DokumentImInit {
    begin: Option<String>,
    get_leer: bool,
    state_leer: bool,
    /// `set`, `remove` und `commit` ohne Schritt.
    ohne_schritt: Vec<String>,
}

impl Plugin for DokumentImInit {
    fn init(&mut self, _info: HostInfo) -> Result<Registration> {
        self.begin = Some(kurz(document::begin("x", &[])));
        self.ohne_schritt = vec![
            kurz(document::set(&abschnitt(1))),
            kurz(document::remove()),
            kurz(document::commit()),
        ];
        self.get_leer = document::get().is_none();
        self.state_leer = document::state().is_none();
        Ok(Registration {
            commands: Vec::new(),
            workspaces: Vec::new(),
            settings: None,
        })
    }
}

#[test]
fn dokument_in_init_wie_im_programm() {
    let mut host = TestHost::new();
    host.start(DokumentImInit::default()).unwrap();
    let p = host.plugin::<DokumentImInit>().unwrap();
    // Der Text von `plugin-service-unavailable` des Programms (de oder en nach Systemsprache).
    let begin = p.begin.as_deref().unwrap();
    assert!(
        begin == "service-unavailable: In dieser Programmversion nicht verfügbar."
            || begin == "service-unavailable: Not available in this version of the program.",
        "{begin}"
    );
    // `get` und `state` haben keinen Fehlerweg: Ohne Dienste melden sie wie im Programm `none`.
    assert!(p.get_leer);
    assert!(p.state_leer);
    // Ohne Schritt (`begin` ging nicht) scheitern `set`, `remove` und `commit` daran, noch vor
    // den fehlenden Diensten.
    assert!(
        p.ohne_schritt.iter().all(|e| kein_schritt(e)),
        "{:?}",
        p.ohne_schritt
    );
    // Nach dem Start gibt es das Dokument.
    assert!(host.document_state().is_some());
}
